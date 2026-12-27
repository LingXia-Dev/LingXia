//! Tells a fault in the GPU work of a starting process from every other end of it: a person who
//! quits or kills it, a debugger, a power loss, a fault of the app's own elsewhere. The process's
//! last fault handler leaves a mark when the thread on probation is the one that faulted.
use super::{FileStore, SentinelStore};
use std::fs::File;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The thread whose fault is the driver's, or 0.
static GUARDED: AtomicUsize = AtomicUsize::new(0);
/// Open before anything faults: the handler may only write.
static MARK: OnceLock<File> = OnceLock::new();

pub(super) struct FaultStore {
    file: FileStore,
    build: String,
    faulted: bool,
}

impl FaultStore {
    pub(super) fn open(path: PathBuf) -> std::io::Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mark = path.with_extension("fault");
        let faulted = std::fs::metadata(&mark).is_ok_and(|mark| mark.len() > 0);
        if MARK.set(File::create(&mark)?).is_ok() {
            os::watch();
        }
        Ok(Self {
            file: FileStore(path),
            build: build(),
            faulted,
        })
    }

    pub(super) fn path(&self) -> &std::path::Path {
        &self.file.0
    }
}

/// A record begins with the build of the app that made it, and on Apple with the system, which
/// brings the driver and gives it no version.
fn build() -> String {
    let app = std::env::current_exe()
        .and_then(std::fs::metadata)
        .and_then(|exe| Ok((exe.len(), exe.modified()?)))
        .ok()
        .and_then(|(size, at)| {
            let at = at.duration_since(std::time::UNIX_EPOCH).ok()?;
            Some(format!("{size}-{}", at.as_millis()))
        });
    format!("build {} {}", app.unwrap_or_default(), os::system())
}

impl SentinelStore for FaultStore {
    fn read(&self) -> Option<String> {
        let text = self.file.read()?;
        let (build, record) = text.split_once('\n')?;
        (build == self.build).then(|| record.to_owned())
    }
    fn write(&self, record: &str) -> Result<(), String> {
        // Not synced: a process that dies keeps what it wrote, and only a power loss, which is
        // no driver's crash, loses it. A full disk costs the record and not the GPU.
        let record = format!("{}\n{record}", self.build);
        if let Err(error) = super::replace(&self.file.0, &record, false) {
            log::warn!(target: "lingxia_view", "no GPU crash record: {error}");
        }
        Ok(())
    }
    fn clear(&self) {
        self.file.clear();
    }
    fn faulted(&self) -> Option<bool> {
        Some(self.faulted)
    }
    fn guard(&self, on: bool) {
        GUARDED.store(if on { os::thread() } else { 0 }, Ordering::SeqCst);
    }
}

#[cfg(target_vendor = "apple")]
mod os {
    use super::{GUARDED, MARK, OnceLock, Ordering};
    use std::os::fd::AsRawFd;

    const SIGNALS: [libc::c_int; 6] = [
        libc::SIGSEGV,
        libc::SIGBUS,
        libc::SIGILL,
        libc::SIGFPE,
        libc::SIGTRAP,
        libc::SIGABRT,
    ];
    static BEFORE: OnceLock<[libc::sigaction; 6]> = OnceLock::new();

    pub(super) fn thread() -> usize {
        // SAFETY: only reads the calling thread's handle.
        unsafe { libc::pthread_self() as usize }
    }

    pub(super) fn system() -> String {
        let mut build = [0u8; 64];
        let mut size = build.len();
        // SAFETY: a NUL-terminated name and a sized buffer.
        let read = unsafe {
            libc::sysctlbyname(
                c"kern.osversion".as_ptr(),
                build.as_mut_ptr().cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        let end = if read == 0 { size.saturating_sub(1) } else { 0 };
        String::from_utf8_lossy(&build[..end]).into_owned()
    }

    pub(super) fn watch() {
        // SAFETY: zeroed is a valid `sigaction`, and the calls only fill or read them.
        unsafe {
            let mut before: [libc::sigaction; 6] = std::mem::zeroed();
            for (signal, before) in SIGNALS.into_iter().zip(&mut before) {
                libc::sigaction(signal, std::ptr::null(), before);
            }
            let _ = BEFORE.set(before);
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = faulted as *const () as usize;
            action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
            for signal in SIGNALS {
                libc::sigaction(signal, &action, std::ptr::null_mut());
            }
        }
    }

    /// Async-signal-safe: it only writes, and gives the signal back to who had it before.
    extern "C" fn faulted(signal: libc::c_int, _: *mut libc::siginfo_t, _: *mut libc::c_void) {
        // SAFETY: `write`, `sigaction` and `raise` are async-signal-safe.
        unsafe {
            if GUARDED.load(Ordering::SeqCst) == thread()
                && let Some(mark) = MARK.get()
            {
                libc::write(mark.as_raw_fd(), b"!".as_ptr().cast(), 1);
            }
            let at = SIGNALS.iter().position(|each| *each == signal);
            if let Some((before, at)) = BEFORE.get().zip(at) {
                libc::sigaction(signal, &before[at], std::ptr::null_mut());
            }
            // A fault comes again where it happened. An abort does not, and neither does an
            // Intel trap, which has already been stepped over.
            if signal == libc::SIGABRT || (cfg!(target_arch = "x86_64") && signal == libc::SIGTRAP)
            {
                libc::raise(signal);
            }
        }
    }
}

#[cfg(windows)]
mod os {
    use super::{GUARDED, MARK, OnceLock, Ordering};
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::WriteFile;
    use windows::Win32::System::Diagnostics::Debug::{
        EXCEPTION_POINTERS, LPTOP_LEVEL_EXCEPTION_FILTER, SetUnhandledExceptionFilter,
    };
    use windows::Win32::System::Threading::GetCurrentThreadId;

    static BEFORE: OnceLock<LPTOP_LEVEL_EXCEPTION_FILTER> = OnceLock::new();

    pub(super) fn thread() -> usize {
        // SAFETY: no arguments.
        unsafe { GetCurrentThreadId() as usize }
    }

    /// Windows names the driver's version itself.
    pub(super) fn system() -> &'static str {
        ""
    }

    pub(super) fn watch() {
        // SAFETY: the filter lives as long as the process.
        let _ = BEFORE.set(unsafe { SetUnhandledExceptionFilter(Some(faulted)) });
    }

    /// Never called under a debugger, which takes the exception first.
    unsafe extern "system" fn faulted(info: *const EXCEPTION_POINTERS) -> i32 {
        const CONTINUE_SEARCH: i32 = 0;
        if GUARDED.load(Ordering::SeqCst) == thread()
            && let Some(mark) = MARK.get()
        {
            let mut written = 0;
            // SAFETY: an open file, a buffer of one byte and a count that lives for the call.
            let _ = unsafe {
                WriteFile(
                    HANDLE(mark.as_raw_handle()),
                    Some(b"!".as_slice()),
                    Some(&mut written),
                    None,
                )
            };
        }
        match BEFORE.get().copied().flatten() {
            // SAFETY: the filter that was installed before, with what the system gave this one.
            Some(before) => unsafe { before(info) },
            None => CONTINUE_SEARCH,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Sentinel, arm, install_for_faults, presented};
    use super::*;
    use std::process::{Command, Stdio};

    const ADAPTER: &str = "Metal|0000:0000|GPU|1.0";
    const ROLE: &str = "LINGXIA_TEST_FAULT";
    const DIR: &str = "LINGXIA_TEST_FAULT_DIR";

    fn fault() {
        #[cfg(windows)]
        // SAFETY: only turns the system's own report of this process off.
        unsafe {
            use windows::Win32::System::Diagnostics::Debug::{SEM_NOGPFAULTERRORBOX, SetErrorMode};
            SetErrorMode(SEM_NOGPFAULTERRORBOX);
        }
        // SAFETY: none; it is meant to fault.
        unsafe { std::ptr::without_provenance_mut::<u8>(0x10).write_volatile(1) };
    }

    /// The code the app's own crash reporter ends the process with.
    const REPORTED: i32 = 77;

    #[cfg(target_vendor = "apple")]
    fn trap() {
        // SAFETY: none; it is meant to trap.
        unsafe {
            #[cfg(target_arch = "x86_64")]
            std::arch::asm!("int3");
            #[cfg(target_arch = "aarch64")]
            std::arch::asm!("brk #1");
        }
    }

    /// The app's own crash reporter, started before LingXia.
    #[cfg(target_vendor = "apple")]
    fn start_reporter() {
        extern "C" fn report(_: libc::c_int) {
            // SAFETY: async-signal-safe.
            unsafe { libc::_exit(REPORTED) }
        }
        // SAFETY: zeroed is a valid `sigaction`, and the handler lives as long as the process.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = report as *const () as usize;
            for signal in [libc::SIGSEGV, libc::SIGBUS, libc::SIGTRAP, libc::SIGABRT] {
                libc::sigaction(signal, &action, std::ptr::null_mut());
            }
        }
    }

    #[cfg(windows)]
    fn start_reporter() {
        unsafe extern "system" fn report(
            _: *const windows::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS,
        ) -> i32 {
            std::process::exit(REPORTED)
        }
        // SAFETY: the filter lives as long as the process.
        unsafe {
            windows::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter(Some(report))
        };
    }

    /// A process that starts its GPU work and ends as `role` says.
    fn child(role: &str) {
        let role = match role.strip_prefix("reported-") {
            Some(role) => {
                start_reporter();
                role
            }
            None => role,
        };
        install_for_faults(std::path::Path::new(&std::env::var_os(DIR).unwrap()));
        assert!(arm(ADAPTER));
        match role {
            "fault" => fault(),
            "shown" => {
                presented(ADAPTER);
                fault();
            }
            "elsewhere" => std::thread::spawn(fault).join().unwrap(),
            #[cfg(target_vendor = "apple")]
            "trap" => trap(),
            #[cfg(target_vendor = "apple")]
            "abort" => std::process::abort(),
            "exit" => std::process::exit(0),
            "wait" => {
                println!("armed");
                std::thread::sleep(std::time::Duration::from_secs(60));
            }
            _ => unreachable!(),
        }
    }

    /// Whether the GPU is refused after two starts in a row that end as `role` says. A child that
    /// runs on after its fault ends well, which fails here.
    fn refused_after(role: &str) -> bool {
        let dir = std::env::temp_dir().join(format!("lingxia-fault-{}-{role}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let start = || {
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "--nocapture"])
                .arg("renderer::sentinel::fault::tests::only_a_fault_of_the_gpu_thread_costs_the_gpu")
                .env(ROLE, role)
                .env(DIR, &dir)
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        };
        for _ in 0..2 {
            let mut process = start();
            if role == "wait" {
                use std::io::BufRead;
                let out = std::io::BufReader::new(process.stdout.take().unwrap());
                assert!(out.lines().any(|line| line.unwrap().ends_with("armed")));
                process.kill().unwrap();
            }
            let status = process.wait().unwrap();
            assert_eq!(status.success(), role == "exit", "{role}");
            assert_eq!(
                status.code() == Some(REPORTED),
                role.starts_with("reported-"),
                "{role}: {status}"
            );
        }
        let store = FaultStore::open(dir.join("lingxia-gpu-sentinel")).unwrap();
        let refused = Sentinel::new(Box::new(store)).blocked(ADAPTER);
        let _ = std::fs::remove_dir_all(&dir);
        refused
    }

    #[test]
    fn only_a_fault_of_the_gpu_thread_costs_the_gpu() {
        if let Ok(role) = std::env::var(ROLE) {
            return child(&role);
        }
        for role in ["fault", "reported-fault"] {
            assert!(refused_after(role), "{role}");
        }
        #[cfg(target_vendor = "apple")]
        for role in ["trap", "abort", "reported-trap", "reported-abort"] {
            assert!(refused_after(role), "{role}");
        }
        for role in ["exit", "wait", "elsewhere", "shown"] {
            assert!(!refused_after(role), "{role}");
        }
    }

    #[test]
    fn a_crash_at_every_start_counts_however_far_apart_the_starts_are() {
        const DAY: u64 = 24 * 60 * 60;
        let path = std::env::temp_dir().join(format!("lingxia-daily-{}", std::process::id()));
        let start = |day: u64| {
            let store = FaultStore {
                file: FileStore(path.clone()),
                build: String::new(),
                faulted: true,
            };
            Sentinel::at(Box::new(store), day * DAY + day).arm(ADAPTER)
        };
        assert_eq!([start(1), start(2), start(9)], [true, true, false]);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_record_that_cannot_be_written_does_not_cost_the_gpu() {
        let store = FaultStore {
            file: FileStore(std::env::temp_dir().join("lingxia-no-such-folder/record")),
            build: String::new(),
            faulted: false,
        };
        assert!(Sentinel::new(Box::new(store)).arm(ADAPTER));
    }

    #[test]
    fn a_new_build_of_the_app_tries_the_gpu_again() {
        let path = std::env::temp_dir().join(format!("lingxia-build-{}", std::process::id()));
        let store = |build: &str| FaultStore {
            file: FileStore(path.clone()),
            build: build.into(),
            faulted: false,
        };
        store("build 1").write("blocked GPU\n").unwrap();
        assert_eq!(store("build 1").read().as_deref(), Some("blocked GPU\n"));
        assert_eq!(store("build 2").read(), None);
        store("build 1").clear();
    }
}
