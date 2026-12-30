//! A child process group with a host-death watchdog, or a Windows job.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Stdio;

use super::locate::{Launcher, Resolved};
use super::routes::{Failure, StartCode};

fn failed(message: String) -> Failure {
    Failure(StartCode::SpawnFailed, message)
}

pub(crate) fn command(launcher: &Launcher, args: &[String]) -> tokio::process::Command {
    let mut cmd = match launcher {
        Launcher::Native { exe } => tokio::process::Command::new(exe),
        Launcher::Node { node, args, script } => {
            let mut c = tokio::process::Command::new(node);
            c.args(args).arg(script);
            c
        }
        // std runs `.cmd`/`.bat` through cmd.exe with batch-safe quoting.
        Launcher::Cmd { cmd } => tokio::process::Command::new(cmd),
    };
    cmd.args(args);
    cmd
}

pub(crate) struct Spawned {
    pub leader: Leader,
    pub stdin: tokio::process::ChildStdin,
    pub stdout: tokio::process::ChildStdout,
    pub stderr: tokio::process::ChildStderr,
    pub pid: u32,
}

pub(crate) fn spawn(
    resolved: &Resolved,
    args: &[String],
    cwd: &Path,
    slot: Slot,
    env: &BTreeMap<String, Option<String>>,
) -> Result<Spawned, Failure> {
    let mut cmd = command(&resolved.launcher, args);
    cmd.current_dir(cwd)
        .env("PATH", &resolved.child_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in &resolved.extra_env {
        cmd.env(key, value);
    }
    for (key, value) in env {
        match value {
            Some(value) => cmd.env(key, value),
            None => cmd.env_remove(key),
        };
    }
    let mut leader = Leader::start(cmd, Some(slot))?;
    let child = &mut leader.owned.as_mut().unwrap().0;
    let (Some(stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Err(failed("stdio pipes unavailable".into()));
    };
    #[cfg(unix)]
    let (stdin, stdout, stderr) = {
        let error = |_| failed("cannot register stdio pipes".into());
        (
            tokio::process::ChildStdin::from_std(stdin).map_err(error)?,
            tokio::process::ChildStdout::from_std(stdout).map_err(error)?,
            tokio::process::ChildStderr::from_std(stderr).map_err(error)?,
        )
    };
    Ok(Spawned {
        pid: leader.pid,
        leader,
        stdin,
        stdout,
        stderr,
    })
}

pub(crate) type Slot = (
    tokio::sync::OwnedSemaphorePermit,
    lingxia::Ext<super::state::Processes>,
);

#[cfg(unix)]
use std::process::Child;
#[cfg(windows)]
use tokio::process::Child;

fn reap(mut child: Child, slot: Option<Slot>) {
    #[cfg(unix)]
    drop(lingxia::task::spawn_blocking_handle(move || {
        let _ = child.wait();
        drop(slot);
    }));
    #[cfg(windows)]
    {
        let _ = child.start_kill();
        // A failed wait registration must not release the slot early.
        drop(lingxia::task::spawn_blocking_handle(move || {
            use windows_sys::Win32::System::Threading::{INFINITE, WaitForSingleObject};
            if let Some(handle) = child.raw_handle() {
                unsafe {
                    WaitForSingleObject(handle.cast(), INFINITE);
                }
            }
            drop(slot);
        }));
    }
}

pub(crate) struct Leader {
    pub tree: ProcessTree,
    pid: u32,
    #[cfg(unix)]
    changes: tokio::signal::unix::Signal,
    #[cfg(unix)]
    check_exit: bool,
    owned: Option<(Child, Option<Slot>)>,
}

impl Leader {
    fn start(mut cmd: tokio::process::Command, slot: Option<Slot>) -> Result<Self, Failure> {
        #[cfg(unix)]
        let changes = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::child())
            .map_err(|_| failed("cannot listen for child exit".into()))?;
        #[cfg(unix)]
        let child = {
            if slot.is_some() {
                cmd.process_group(0);
            } else {
                // An interactive login shell in a background group of the
                // host's terminal is stopped when it reaches for it.
                // SAFETY: setsid is async-signal-safe.
                unsafe {
                    cmd.pre_exec(|| match libc::setsid() {
                        -1 => Err(std::io::Error::last_os_error()),
                        _ => Ok(()),
                    });
                }
            }
            // Tokio's Unix spawn can lose the Child if pipe registration fails.
            cmd.as_std_mut().spawn()
        };
        #[cfg(windows)]
        let child = {
            use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};
            cmd.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED)
                .kill_on_drop(true)
                .spawn()
        };
        let child = child.map_err(|_| failed("cannot spawn program".into()))?;
        #[cfg(unix)]
        let pid = child.id();
        #[cfg(windows)]
        let pid = child.id().unwrap_or(0);
        #[cfg(unix)]
        let tree = if slot.is_some() {
            ProcessTree::adopt(pid)
        } else {
            Ok(ProcessTree::unwatched(pid))
        };
        #[cfg(windows)]
        let tree = ProcessTree::adopt(&child, pid);
        let tree = match tree {
            Ok(tree) => tree,
            Err(error) => {
                reap(child, slot);
                return Err(error);
            }
        };
        Ok(Self {
            tree,
            pid,
            owned: Some((child, slot)),
            #[cfg(unix)]
            changes,
            #[cfg(unix)]
            check_exit: true,
        })
    }

    pub(super) async fn capture(
        cmd: tokio::process::Command,
        limit: u64,
    ) -> Option<(Vec<u8>, bool)> {
        use tokio::io::AsyncReadExt;
        // Windows scans a large program inside the spawn call itself.
        let start = tokio::task::spawn_blocking(move || Self::start(cmd, None));
        let mut leader = start.await.ok()?.ok()?;
        let stdout = leader.owned.as_mut()?.0.stdout.take()?;
        #[cfg(unix)]
        let stdout = tokio::process::ChildStdout::from_std(stdout).ok()?;
        let mut bytes = Vec::new();
        let read = async {
            stdout.take(limit).read_to_end(&mut bytes).await?;
            Ok(())
        };
        // What it leaves running may hold the output open.
        let exit = async {
            leader.wait().await?;
            leader.tree.force_kill();
            Ok::<_, std::io::Error>(())
        };
        tokio::try_join!(read, exit).ok()?;
        if bytes.len() >= limit as usize {
            return None;
        }
        let status = leader.finish().ok()?;
        Some((bytes, status.success()))
    }

    pub async fn wait(&mut self) -> std::io::Result<()> {
        #[cfg(unix)]
        loop {
            // Signals can coalesce and cover unrelated children. Check once
            // before sleeping, then after each notification, even across select.
            if !self.check_exit && self.changes.recv().await.is_none() {
                return Err(std::io::Error::other("child signal stream closed"));
            }
            match self.tree.exited() {
                Ok(true) => return Ok(()),
                Ok(false) => self.check_exit = false,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => self.check_exit = true,
                Err(e) => return Err(e),
            }
        }
        #[cfg(windows)]
        {
            self.owned.as_mut().unwrap().0.wait().await?;
            self.tree.force_kill();
            Ok(())
        }
    }

    pub fn finish(mut self) -> std::io::Result<std::process::ExitStatus> {
        self.tree.retire();
        let (mut child, _slot) = self.owned.take().unwrap();
        // waitid observed exit without reaping, or Tokio already cached it.
        #[cfg(unix)]
        {
            child.wait()
        }
        #[cfg(windows)]
        {
            child
                .try_wait()?
                .ok_or_else(|| std::io::Error::other("missing exit status"))
        }
    }
}

impl Drop for Leader {
    fn drop(&mut self) {
        if let Some((child, slot)) = self.owned.take() {
            self.tree.force_kill();
            self.tree.retire();
            reap(child, slot);
        }
    }
}

#[cfg(unix)]
pub(crate) use unix::ProcessTree;
#[cfg(windows)]
pub(crate) use windows::Job as ProcessTree;

#[cfg(unix)]
mod unix {
    use super::{Failure, failed};

    pub(crate) struct ProcessTree {
        pgid: libc::pid_t,
        watchdog: Option<(std::process::Child, std::process::ChildStdin)>,
    }

    impl ProcessTree {
        // A probe, which its caller's timeout ends. The watchdog cannot join a
        // group of another session.
        pub(crate) fn unwatched(pid: u32) -> Self {
            Self {
                pgid: pid as libc::pid_t,
                watchdog: None,
            }
        }

        pub(crate) fn adopt(pid: u32) -> Result<Self, Failure> {
            let pgid = pid as libc::pid_t;
            if pgid <= 0 {
                return Err(failed("child has no pid".into()));
            }
            let mut tree = Self {
                pgid,
                watchdog: None,
            };
            match spawn_watchdog(pgid) {
                Ok(watchdog) => tree.watchdog = Some(watchdog),
                // A fast child can exit before the watchdog joins its group.
                Err(_) if matches!(tree.exited(), Ok(true)) => {}
                Err(_) => {
                    tree.force_kill();
                    return Err(failed("cannot start process watchdog".into()));
                }
            }
            Ok(tree)
        }

        pub(crate) fn terminate(&self) {
            self.signal(libc::SIGTERM);
        }

        pub(crate) fn force_kill(&self) {
            self.signal(libc::SIGKILL);
        }

        fn signal(&self, sig: libc::c_int) {
            // SAFETY: plain syscall; ESRCH (group already gone) is fine.
            unsafe {
                libc::killpg(self.pgid, sig);
            }
        }

        // Keep the leader unreaped until the last group signal and watchdog
        // retirement. Otherwise a reused pid could name an unrelated group.
        pub fn exited(&self) -> std::io::Result<bool> {
            unsafe {
                let mut info: libc::siginfo_t = std::mem::zeroed();
                let rc = libc::waitid(
                    libc::P_PID,
                    self.pgid as libc::id_t,
                    &mut info,
                    libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
                );
                if rc == 0 {
                    Ok(info.si_pid() != 0)
                } else {
                    Err(std::io::Error::last_os_error())
                }
            }
        }

        pub fn retire(&mut self) {
            if let Some((mut child, stdin)) = self.watchdog.take() {
                let _ = child.kill();
                let _ = child.wait();
                drop(stdin);
            }
        }
    }

    fn spawn_watchdog(
        pgid: libc::pid_t,
    ) -> std::io::Result<(std::process::Child, std::process::ChildStdin)> {
        use std::os::unix::process::CommandExt;
        // Join the group to pin its id even after host death, through the
        // delay between TERM and KILL. Only the host holds the write end.
        let script = format!(
            "trap '' HUP INT QUIT TERM USR1 USR2; read _; kill -TERM -{pgid}; /bin/sleep 2; kill -KILL -{pgid}"
        );
        let mut child = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(script)
            .env_clear()
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .process_group(pgid)
            .spawn()?;
        let stdin = child.stdin.take().expect("piped watchdog stdin");
        Ok((child, stdin))
    }
}

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessIdOfThread, OpenThread, ResumeThread, THREAD_QUERY_LIMITED_INFORMATION,
        THREAD_SUSPEND_RESUME,
    };

    use super::{Failure, failed};

    struct OwnedHandle(HANDLE);
    // SAFETY: kernel handles may be used from any thread.
    unsafe impl Send for OwnedHandle {}
    unsafe impl Sync for OwnedHandle {}
    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
                // SAFETY: we own the handle.
                unsafe { CloseHandle(self.0) };
            }
        }
    }

    pub(crate) struct Job {
        job: OwnedHandle,
    }

    impl Job {
        pub(crate) fn adopt(child: &tokio::process::Child, pid: u32) -> Result<Self, Failure> {
            let raw = child
                .raw_handle()
                .ok_or_else(|| failed("child has no process handle".into()))?
                as HANDLE;
            let job = create_job().ok_or_else(|| failed("cannot create process job".into()))?;
            if unsafe { AssignProcessToJobObject(job.0, raw) } == 0 {
                return Err(failed("cannot assign process job".into()));
            }
            resume_process(pid)?;
            Ok(Self { job })
        }

        // Closing stdin is the graceful step for a windowless child.
        pub fn terminate(&self) {}

        pub fn force_kill(&self) {
            unsafe {
                TerminateJobObject(self.job.0, 1);
            }
        }

        pub fn retire(&mut self) {}
    }

    fn create_job() -> Option<OwnedHandle> {
        // SAFETY: anonymous, non-inheritable job.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return None;
        }
        let job = OwnedHandle(job);
        // SAFETY: zeroed POD struct is a valid starting point.
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: `info` matches the information class.
        let ok = unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        (ok != 0).then_some(job)
    }

    // std exposes no handle to the suspended primary thread.
    fn resume_process(pid: u32) -> Result<(), Failure> {
        // SAFETY: snapshot handle is closed by OwnedHandle.
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(failed(format!(
                "CreateToolhelp32Snapshot: {}",
                std::io::Error::last_os_error()
            )));
        }
        let snapshot = OwnedHandle(snapshot);
        // SAFETY: zeroed POD; dwSize set as the API requires.
        let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
        entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        let mut resumed = 0;
        // SAFETY: valid snapshot and entry.
        let mut more = unsafe { Thread32First(snapshot.0, &mut entry) } != 0;
        while more {
            if entry.th32OwnerProcessID == pid {
                // SAFETY: thread id from the snapshot.
                let thread = unsafe {
                    OpenThread(
                        THREAD_SUSPEND_RESUME | THREAD_QUERY_LIMITED_INFORMATION,
                        0,
                        entry.th32ThreadID,
                    )
                };
                if !thread.is_null() {
                    let thread = OwnedHandle(thread);
                    // A snapshot's thread id may have been reused before OpenThread.
                    if unsafe { GetProcessIdOfThread(thread.0) } == pid
                        && unsafe { ResumeThread(thread.0) } == 1
                    {
                        resumed += 1;
                    }
                }
            }
            more = unsafe { Thread32Next(snapshot.0, &mut entry) } != 0;
        }
        if resumed == 0 {
            return Err(failed("could not resume the suspended child".into()));
        }
        Ok(())
    }
}

#[cfg(unix)]
pub(crate) fn signal_name(sig: i32) -> String {
    let name = match sig {
        libc::SIGHUP => "SIGHUP",
        libc::SIGINT => "SIGINT",
        libc::SIGQUIT => "SIGQUIT",
        libc::SIGILL => "SIGILL",
        libc::SIGTRAP => "SIGTRAP",
        libc::SIGABRT => "SIGABRT",
        libc::SIGBUS => "SIGBUS",
        libc::SIGFPE => "SIGFPE",
        libc::SIGKILL => "SIGKILL",
        libc::SIGUSR1 => "SIGUSR1",
        libc::SIGSEGV => "SIGSEGV",
        libc::SIGUSR2 => "SIGUSR2",
        libc::SIGPIPE => "SIGPIPE",
        libc::SIGALRM => "SIGALRM",
        libc::SIGTERM => "SIGTERM",
        _ => return format!("SIG{sig}"),
    };
    name.to_string()
}

pub(crate) fn exit_parts(status: &std::process::ExitStatus) -> (Option<i32>, Option<String>) {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = status.signal() {
            return (None, Some(signal_name(sig)));
        }
    }
    (status.code(), None)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_probe_leaves_the_hosts_terminal() {
        let mut cmd = tokio::process::Command::new("/bin/sleep");
        cmd.arg("30");
        let leader = Leader::start(cmd, None).ok().unwrap();
        // SAFETY: plain syscall on a child that is not reaped yet.
        let session = unsafe { libc::getsid(leader.pid as libc::pid_t) };
        assert_eq!(session, leader.pid as libc::pid_t);
    }
}
