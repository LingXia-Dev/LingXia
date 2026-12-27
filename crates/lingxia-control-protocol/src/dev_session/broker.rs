//! Per-user dev-session broker.
//!
//! `lingxia dev` registers each live session over a local IPC connection and
//! keeps that connection open; the broker drops the session when the
//! connection closes, so registration itself is the liveness signal. `lxdev`
//! (and `lingxia dev stop`) query the broker instead of scanning a
//! project-local sessions directory.
//!
//! Transport: Unix domain socket (macOS/Linux, `$LINGXIA_HOME` or `~/.lingxia` + `broker.sock`,
//! 0600) or a per-user named pipe (Windows). Wire format: one JSON value per
//! line, versioned; records are self-describing so older brokers pass through
//! fields they do not know.

use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[cfg(unix)]
use interprocess::local_socket::{GenericFilePath, ToFsName};
#[cfg(windows)]
use interprocess::local_socket::{GenericNamespaced, ToNsName};
use interprocess::local_socket::{ListenerOptions, Name, Stream, prelude::*};
use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;

/// Content mounted by a live dev-session container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SessionContent {
    Host { path: String },
    LxApp { path: String },
    Browser { url: String },
}

impl SessionContent {
    pub fn display(&self) -> &str {
        match self {
            Self::Host { path } | Self::LxApp { path } => path,
            Self::Browser { url } => url,
        }
    }
}

/// A standalone lxapp `lingxia dev listen` attached to a host session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachedLxApp {
    pub app_id: String,
    /// The lxapp's directory.
    pub path: String,
}

/// The file in a session's `output` where its host lists the lxapps attached to it.
const ATTACHED_FILE: &str = "attached.json";

/// Lists `attached` in the session output `output`, replacing the last list.
pub fn write_attached(output: &std::path::Path, attached: &[AttachedLxApp]) -> std::io::Result<()> {
    let file = output.join(ATTACHED_FILE);
    let partial = output.join(format!("{ATTACHED_FILE}.partial"));
    std::fs::write(&partial, serde_json::to_vec(attached)?)?;
    std::fs::rename(partial, file)
}

/// The lxapps attached to `session` now, from its output; none when it lists none.
fn read_attached(session: &SessionInfo) -> Vec<AttachedLxApp> {
    let Some(output) = &session.output else {
        return Vec::new();
    };
    std::fs::read(std::path::Path::new(output).join(ATTACHED_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// One live dev session, as registered with the broker.
///
/// `target` is `"lxapp"` for a standalone lxapp Runner session, otherwise the
/// platform name (`macos`, `android`, `ios`, `harmony`, `windows`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionInfo {
    pub session_id: String,
    /// Filesystem context that owns logs, generated state, and relative output.
    /// This is not necessarily project content (for example, a Browser session).
    pub project_root: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<SessionContent>,
    pub target: String,
    pub pid: u32,
    #[serde(default)]
    pub started_at: u64,
    /// Exact owner executable path, used to guard termination against PID reuse.
    #[serde(default)]
    pub executable: String,
    pub ws_url: String,
    pub log_file: String,
    /// Where the session builds and serves its lxapps; the project's `dist` is not it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// Stable alias given with `lingxia dev --name`; `--session` accepts it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Build of the `lingxia` that owns the session (`0.19.0 (abc1234 …)`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<String>,
    /// Lxapps attached to this session now. Not in the record: [`list_sessions`] reads them
    /// from the session's output, so a broker of any build serves them.
    #[serde(skip)]
    pub attached: Vec<AttachedLxApp>,
    /// Fields of a newer record this build does not know, kept so a broker
    /// passes them through to newer clients instead of dropping them.
    #[serde(flatten, default)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Which build a broker process runs. A per-user broker outlives the
/// `lingxia` that spawned it, so it can be a build from another checkout or
/// one since rebuilt in place; clients compare this with their own build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerBuild {
    pub version: String,
    /// Executable path of the broker process.
    pub executable: String,
    /// The executable's modification time when the process started, in ms
    /// since the Unix epoch; a rebuild in place changes it.
    #[serde(default)]
    pub modified_ms: u64,
}

impl BrokerBuild {
    /// This process's build, identified by `version` and its executable.
    pub fn current(version: &str) -> Self {
        let executable = std::env::current_exe().ok();
        let modified_ms = executable
            .as_ref()
            .and_then(|path| std::fs::metadata(path).ok())
            .and_then(|meta| meta.modified().ok())
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |elapsed| elapsed.as_millis() as u64);
        Self {
            version: version.to_string(),
            executable: executable
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            modified_ms,
        }
    }

    /// Why `self` (a running broker) is not `client`'s build, if it is not.
    pub fn mismatch(&self, client: &Self) -> Option<String> {
        if self.version != client.version {
            return Some(format!(
                "version {} (this CLI is {})",
                self.version, client.version
            ));
        }
        if self.executable != client.executable {
            return Some(format!("built at {}", self.executable));
        }
        if self.modified_ms != client.modified_ms {
            return Some("started before this CLI was rebuilt".to_string());
        }
        None
    }
}

/// A running broker, as it describes itself.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrokerInfo {
    /// `None` for a broker started without build identity.
    pub build: Option<BrokerBuild>,
    pub pid: u32,
    /// Live registered sessions.
    pub sessions: usize,
}

/// What answers on the broker socket.
#[derive(Debug, Clone)]
pub enum BrokerProbe {
    /// No broker is running.
    Absent,
    /// A broker with no readable `info` reply (another protocol version, or
    /// wedged). `pid` is the process serving this socket, when the OS reports it.
    Unanswered {
        pid: Option<u32>,
    },
    Running(BrokerInfo),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Request {
    Register {
        v: u32,
        // Boxed: the record dwarfs the other requests.
        session: Box<SessionInfo>,
    },
    List {
        v: u32,
    },
    Info {
        v: u32,
    },
    /// Exit, but only while no session is registered.
    Shutdown {
        v: u32,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "snake_case")]
enum Response {
    Registered { v: u32 },
    Sessions { v: u32, sessions: Vec<SessionInfo> },
    Error { v: u32, message: String },
    Info { v: u32, info: BrokerInfo },
    ShuttingDown { v: u32 },
}

/// The broker's answer to `shutdown` with `live` sessions registered, and
/// whether it then exits.
fn shutdown_reply(live: usize) -> (Response, bool) {
    if live == 0 {
        (
            Response::ShuttingDown {
                v: PROTOCOL_VERSION,
            },
            true,
        )
    } else {
        (
            Response::Error {
                v: PROTOCOL_VERSION,
                message: format!("{live} dev session(s) still registered"),
            },
            false,
        )
    }
}

/// Local IPC name for the current user's broker.
///
/// Unix uses a filesystem socket under `~/.lingxia` (user-owned, so the
/// socket inherits user-only access and we tighten it to 0600 after bind).
/// Windows uses a per-user named pipe; pipe names are machine-global, so the
/// user's security identifier is part of the pipe name. `%USERNAME%` is not
/// an identity: service and interactive tokens can expose the same value.
fn broker_name() -> std::io::Result<Name<'static>> {
    #[cfg(unix)]
    {
        socket_path()?.to_fs_name::<GenericFilePath>()
    }
    #[cfg(windows)]
    {
        windows_broker_name(&current_user_sid()?).to_ns_name::<GenericNamespaced>()
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(std::io::Error::other("unsupported platform"))
    }
}

#[cfg(windows)]
fn windows_broker_name(user_sid: &str) -> String {
    pipe_name(user_sid, lingxia_home().as_deref(), instance().as_deref())
}

#[cfg(any(windows, test))]
/// A pipe has no directory, so a `LINGXIA_HOME` is folded into its name.
fn pipe_name(user_sid: &str, home: Option<&std::path::Path>, instance: Option<&str>) -> String {
    let mut name = format!("lingxia-dev-broker-{user_sid}");
    if let Some(home) = home {
        // FNV-1a: stable across builds, so `lingxia` and `lxdev` agree.
        let hash = home
            .as_os_str()
            .as_encoded_bytes()
            .iter()
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
            });
        name.push_str(&format!("-h{hash:016x}"));
    }
    if let Some(instance) = instance {
        name.push('-');
        name.push_str(instance);
    }
    name
}

#[cfg(windows)]
fn current_user_sid() -> std::io::Result<String> {
    use windows::Win32::Foundation::{HANDLE, LocalFree};
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        let token = OwnedHandle(token);

        let mut needed = 0u32;
        let _ = GetTokenInformation(token.0, TokenUser, None, 0, &mut needed);
        if needed == 0 {
            return Err(std::io::Error::last_os_error());
        }

        let words = (needed as usize).div_ceil(std::mem::size_of::<u64>());
        let mut buffer = vec![0u64; words.max(1)];
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
        .map_err(|error| std::io::Error::other(error.to_string()))?;

        let user = &*(buffer.as_ptr() as *const TOKEN_USER);
        let mut text = windows::core::PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        let sid = text
            .to_string()
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        let _ = LocalFree(Some(windows::Win32::Foundation::HLOCAL(text.0.cast())));
        if sid.is_empty() {
            return Err(std::io::Error::other("empty user SID"));
        }
        Ok(sid)
    }
}

#[cfg(windows)]
struct OwnedHandle(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

/// Names a private broker beside the user's default one, so a second CLI build (an export,
/// another checkout) neither replaces nor joins the default broker.
pub const INSTANCE_ENV: &str = "LINGXIA_RUNNER_INSTANCE";

fn instance() -> Option<String> {
    std::env::var(INSTANCE_ENV)
        .ok()
        .and_then(|value| instance_suffix(&value))
}

/// `value` reduced to a file- and pipe-safe suffix; `None` when empty.
fn instance_suffix(value: &str) -> Option<String> {
    let suffix: String = value
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(64)
        .collect();
    (!suffix.is_empty()).then_some(suffix)
}

#[cfg(any(unix, test))]
fn socket_file(instance: Option<&str>) -> String {
    match instance {
        Some(instance) => format!("broker-{instance}.sock"),
        None => "broker.sock".into(),
    }
}

/// The CLI's identity/state root, so a `LINGXIA_HOME` keeps its broker with the rest of its state.
pub const HOME_ENV: &str = "LINGXIA_HOME";
/// Optional disposable state root (`LINGXIA_STATE_HOME`), overriding `LINGXIA_HOME` for broker and caches.
pub const STATE_HOME_ENV: &str = "LINGXIA_STATE_HOME";

fn lingxia_home() -> Option<std::path::PathBuf> {
    std::env::var_os(STATE_HOME_ENV)
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var_os(HOME_ENV).filter(|value| !value.is_empty()))
        .map(std::path::PathBuf::from)
}

/// The effective disposable state home (`LINGXIA_STATE_HOME` -> `LINGXIA_HOME` -> `~/.lingxia`).
pub fn state_home_display() -> Option<String> {
    if let Some(dir) = lingxia_home() {
        return Some(dir.display().to_string());
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|home| {
            std::path::PathBuf::from(home)
                .join(".lingxia")
                .display()
                .to_string()
        })
}

/// Human-readable broker endpoint (Unix socket path or Windows named pipe).
pub fn broker_endpoint_display() -> Option<String> {
    #[cfg(unix)]
    {
        let dir = match lingxia_home() {
            Some(home) => home,
            None => std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".lingxia"))?,
        };
        Some(
            dir.join(socket_file(instance().as_deref()))
                .display()
                .to_string(),
        )
    }
    #[cfg(windows)]
    {
        current_user_sid()
            .ok()
            .map(|sid| format!(r"\\.\pipe\{}", windows_broker_name(&sid)))
    }
    #[cfg(not(any(unix, windows)))]
    {
        None
    }
}

#[cfg(unix)]
fn socket_path() -> std::io::Result<PathBuf> {
    let dir = match lingxia_home() {
        Some(home) => home,
        None => std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join(".lingxia"))
            .ok_or_else(|| std::io::Error::other("HOME not set"))?,
    };
    let path = dir.join(socket_file(instance().as_deref()));
    fits_socket_path(&path)?;
    std::fs::create_dir_all(&dir)?;
    Ok(path)
}

#[cfg(any(unix, test))]
/// `sun_path` holds the path and its NUL: 104 bytes on macOS and the BSDs, 108 on Linux.
const SOCKET_PATH_MAX: usize = if cfg!(any(target_os = "linux", target_os = "android")) {
    108
} else {
    104
};

#[cfg(any(unix, test))]
/// A path too long to bind is an error naming it, never a silent move elsewhere.
fn fits_socket_path(path: &std::path::Path) -> std::io::Result<()> {
    let len = path.as_os_str().len();
    if len < SOCKET_PATH_MAX {
        return Ok(());
    }
    Err(std::io::Error::other(format!(
        "the dev broker socket path {} is {len} bytes; this platform allows {}. Use a shorter {HOME_ENV}.",
        path.display(),
        SOCKET_PATH_MAX - 1
    )))
}

fn write_json<W: Write, T: Serialize>(w: &mut W, value: &T) -> std::io::Result<()> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    w.write_all(&line)?;
    w.flush()
}

fn read_json<R: BufRead, T: for<'de> Deserialize<'de>>(r: &mut R) -> std::io::Result<Option<T>> {
    let mut line = String::new();
    if r.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    Ok(Some(serde_json::from_str(line.trim())?))
}

// ---------------------------------------------------------------------------
// Broker server (the hidden `lingxia dev-broker` process)
// ---------------------------------------------------------------------------

/// Run the broker accept loop. Returns `Ok(false)` without serving when
/// another live broker already owns the socket (the normal lost-race exit).
pub fn run_broker() -> std::io::Result<bool> {
    run_broker_as(None)
}

/// [`run_broker`], reporting `build` to clients that ask which build it is.
pub fn run_broker_as(build: Option<BrokerBuild>) -> std::io::Result<bool> {
    let name = broker_name()?;
    let listener = match ListenerOptions::new().name(name.clone()).create_sync() {
        Ok(listener) => listener,
        Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => {
            // Either a live broker owns the name, or (unix) a stale socket
            // file survived a crash. Probing with a connect distinguishes.
            if connection(Stream::connect(name.clone()))?.is_some() {
                return Ok(false);
            }
            #[cfg(unix)]
            {
                let _ = std::fs::remove_file(socket_path()?);
                ListenerOptions::new().name(name).create_sync()?
            }
            #[cfg(not(unix))]
            return Err(err);
        }
        Err(err) => return Err(err),
    };

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // The ws_url in a session record grants full automation control:
        // the socket must be readable by this user only.
        std::fs::set_permissions(socket_path()?, std::fs::Permissions::from_mode(0o600))?;
    }

    let sessions: Arc<Mutex<Vec<SessionInfo>>> = Arc::new(Mutex::new(Vec::new()));
    let build = Arc::new(build);
    for conn in listener.incoming() {
        let Ok(conn) = conn else { continue };
        let sessions = Arc::clone(&sessions);
        let build = Arc::clone(&build);
        std::thread::spawn(move || serve_connection(conn, sessions, build));
    }
    Ok(true)
}

fn serve_connection(
    conn: Stream,
    sessions: Arc<Mutex<Vec<SessionInfo>>>,
    build: Arc<Option<BrokerBuild>>,
) {
    let mut reader = BufReader::new(conn);
    loop {
        let request: Option<Request> = match read_json(&mut reader) {
            Ok(request) => request,
            Err(_) => return,
        };
        let Some(request) = request else { return };
        match request {
            Request::Info { .. } => {
                let live = sessions.lock().map(|s| s.len()).unwrap_or_default();
                let _ = write_json(
                    reader.get_mut(),
                    &Response::Info {
                        v: PROTOCOL_VERSION,
                        info: BrokerInfo {
                            build: (*build).clone(),
                            pid: std::process::id(),
                            sessions: live,
                        },
                    },
                );
            }
            Request::Shutdown { .. } => {
                // Held across the reply so no registration slips in between.
                let Ok(live) = sessions.lock() else {
                    return;
                };
                let (reply, exit) = shutdown_reply(live.len());
                let _ = write_json(reader.get_mut(), &reply);
                if exit {
                    #[cfg(unix)]
                    {
                        if let Ok(path) = socket_path() {
                            let _ = std::fs::remove_file(path);
                        }
                    }
                    std::process::exit(0);
                }
            }
            Request::List { .. } => {
                let snapshot = sessions.lock().map(|s| s.clone()).unwrap_or_default();
                let _ = write_json(
                    reader.get_mut(),
                    &Response::Sessions {
                        v: PROTOCOL_VERSION,
                        sessions: snapshot,
                    },
                );
            }
            Request::Register { session, .. } => {
                let session_id = session.session_id.clone();
                {
                    let Ok(mut live) = sessions.lock() else {
                        return;
                    };
                    if live.iter().any(|s| s.session_id == session_id) {
                        let _ = write_json(
                            reader.get_mut(),
                            &Response::Error {
                                v: PROTOCOL_VERSION,
                                message: format!("session id {session_id} already registered"),
                            },
                        );
                        return;
                    }
                    live.push(*session);
                }
                let _ = write_json(
                    reader.get_mut(),
                    &Response::Registered {
                        v: PROTOCOL_VERSION,
                    },
                );
                // The connection is the liveness signal: block until it
                // closes (session exit, crash, or explicit teardown), then
                // drop the registration.
                let mut sink = String::new();
                loop {
                    sink.clear();
                    match reader.read_line(&mut sink) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                }
                if let Ok(mut live) = sessions.lock() {
                    live.retain(|s| s.session_id != session_id);
                }
                return;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Client side
// ---------------------------------------------------------------------------

fn connect() -> std::io::Result<Option<Stream>> {
    connection(Stream::connect(broker_name()?))
}

fn connection(result: std::io::Result<Stream>) -> std::io::Result<Option<Stream>> {
    use std::io::ErrorKind::{ConnectionRefused, NotFound, PermissionDenied};
    match result {
        Ok(stream) => Ok(Some(stream)),
        Err(err) if matches!(err.kind(), NotFound | ConnectionRefused) => Ok(None),
        Err(err) if err.kind() == PermissionDenied => Err(std::io::Error::new(
            PermissionDenied,
            "The dev session broker belongs to a process with different privileges, so run the CLI \
             with the same privileges or stop that `lingxia dev-broker` process and retry.",
        )),
        Err(err) => Err(err),
    }
}

/// Connect to the broker, spawning it via `spawn_broker` when unreachable.
/// `spawn_broker` must start a detached `<binary> dev-broker` process and is
/// allowed to fail (e.g. `lxdev` without a `lingxia` binary on PATH).
fn connect_or_spawn(
    mut connect: impl FnMut() -> std::io::Result<Option<Stream>>,
    spawn_broker: &dyn Fn() -> std::io::Result<()>,
) -> std::io::Result<Option<Stream>> {
    if let Some(stream) = connect()? {
        return Ok(Some(stream));
    }
    if let Err(err) = spawn_broker() {
        return match err.kind() {
            std::io::ErrorKind::NotFound => Ok(None),
            _ => Err(err),
        };
    }
    for _ in 0..20 {
        if let Some(stream) = connect()? {
            return Ok(Some(stream));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(None)
}

/// List live sessions. Never spawns a broker: with no broker there are no
/// registered sessions, which reads as an empty list.
pub fn list_sessions() -> std::io::Result<Vec<SessionInfo>> {
    let Some(stream) = connect()? else {
        return Ok(Vec::new());
    };
    list_on(stream)
}

fn list_on(stream: Stream) -> std::io::Result<Vec<SessionInfo>> {
    let mut reader = BufReader::new(stream);
    write_json(
        reader.get_mut(),
        &Request::List {
            v: PROTOCOL_VERSION,
        },
    )?;
    match read_json(&mut reader)? {
        Some(Response::Sessions { mut sessions, .. }) => {
            for session in &mut sessions {
                session.attached = read_attached(session);
            }
            Ok(sessions)
        }
        Some(Response::Error { message, .. }) => Err(std::io::Error::other(message)),
        _ => Err(std::io::Error::other("unexpected broker reply")),
    }
}

/// Ask the running broker which build it is.
pub fn probe_broker() -> std::io::Result<BrokerProbe> {
    let Some(stream) = connect()? else {
        return Ok(BrokerProbe::Absent);
    };
    let pid = serving_pid(&stream);
    let mut reader = BufReader::new(stream);
    if write_json(
        reader.get_mut(),
        &Request::Info {
            v: PROTOCOL_VERSION,
        },
    )
    .is_err()
    {
        return Ok(BrokerProbe::Unanswered { pid });
    }
    Ok(match read_json::<_, Response>(&mut reader) {
        Ok(Some(Response::Info { info, .. })) => BrokerProbe::Running(info),
        _ => BrokerProbe::Unanswered { pid },
    })
}

/// The process on the other end of `stream`: the broker serving this socket,
/// never another instance's.
fn serving_pid(stream: &Stream) -> Option<u32> {
    #[cfg(target_vendor = "apple")]
    {
        use std::os::fd::AsRawFd;
        // Darwin's peer credentials carry no pid; LOCAL_PEERPID does.
        let Stream::UdSocket(socket) = stream;
        let mut pid: libc::pid_t = 0;
        let mut len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
        // SAFETY: a live socket fd and an out buffer of the size passed.
        let rc = unsafe {
            libc::getsockopt(
                socket.inner().as_raw_fd(),
                libc::SOL_LOCAL,
                libc::LOCAL_PEERPID,
                (&mut pid as *mut libc::pid_t).cast(),
                &mut len,
            )
        };
        (rc == 0)
            .then_some(pid)
            .and_then(|pid| u32::try_from(pid).ok())
    }
    #[cfg(windows)]
    {
        stream.peer_creds().ok()?.pid()
    }
    #[cfg(all(unix, not(target_vendor = "apple")))]
    {
        stream
            .peer_creds()
            .ok()?
            .pid()
            .and_then(|pid| u32::try_from(pid).ok())
    }
}

/// Stop the broker if no session is registered with it. `Ok(false)` when it
/// refused because sessions are live.
pub fn shutdown_idle_broker() -> std::io::Result<bool> {
    let Some(stream) = connect()? else {
        return Ok(true);
    };
    let mut reader = BufReader::new(stream);
    write_json(
        reader.get_mut(),
        &Request::Shutdown {
            v: PROTOCOL_VERSION,
        },
    )?;
    match read_json::<_, Response>(&mut reader)? {
        Some(Response::ShuttingDown { .. }) => Ok(true),
        Some(Response::Error { .. }) => Ok(false),
        _ => Err(std::io::Error::other("unexpected broker reply")),
    }
}

/// List live sessions, spawning the broker first when unreachable. Useful
/// after a broker crash: a fresh broker lets surviving sessions re-register.
pub fn list_sessions_spawning(
    spawn_broker: &dyn Fn() -> std::io::Result<()>,
) -> std::io::Result<Vec<SessionInfo>> {
    if let Some(stream) = connect()? {
        return list_on(stream);
    }
    let Some(stream) = connect_or_spawn(connect, spawn_broker)? else {
        return Ok(Vec::new());
    };
    // Sessions need a moment to notice and re-register.
    std::thread::sleep(Duration::from_millis(300));
    list_on(stream)
}

/// Keeps a session registered for as long as the value lives. The owning
/// thread re-registers after a broker restart; dropping the guard (or process
/// exit) ends the registration.
pub struct Registration {
    shutdown: Arc<AtomicBool>,
}

impl Drop for Registration {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
    }
}

/// Register `session` with the broker and keep it registered. The background
/// thread holds the registration connection open and, when the broker goes
/// away, reconnects and re-registers so a broker restart does not strand the
/// session. `spawn_broker` starts a detached broker process.
pub fn register_session(
    session: SessionInfo,
    spawn_broker: impl Fn() -> std::io::Result<()> + Send + 'static,
) -> Registration {
    let shutdown = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&shutdown);
    std::thread::spawn(move || {
        let mut reported_denial = false;
        while !flag.load(Ordering::SeqCst) {
            let stream = match connect_or_spawn(connect, &spawn_broker) {
                Ok(Some(stream)) => stream,
                result => {
                    if let Err(err) = result
                        && err.kind() == std::io::ErrorKind::PermissionDenied
                        && !reported_denial
                    {
                        eprintln!("{err}");
                        reported_denial = true;
                    }
                    std::thread::sleep(Duration::from_secs(1));
                    continue;
                }
            };
            reported_denial = false;
            let mut reader = BufReader::new(stream);
            let registered = write_json(
                reader.get_mut(),
                &Request::Register {
                    v: PROTOCOL_VERSION,
                    session: Box::new(session.clone()),
                },
            )
            .is_ok()
                && matches!(
                    read_json::<_, Response>(&mut reader),
                    Ok(Some(Response::Registered { .. }))
                );
            if registered {
                // Park on the connection; EOF/error means the broker died.
                let mut sink = String::new();
                loop {
                    sink.clear();
                    match reader.read_line(&mut sink) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                }
            }
            if !flag.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    });
    Registration { shutdown }
}

/// Starts `command` so that it outlives this process, its terminal and its SSH connection.
#[cfg(unix)]
pub fn spawn_detached(command: &mut std::process::Command) -> std::io::Result<std::process::Child> {
    use std::os::unix::process::CommandExt;
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command.spawn()
}

/// Starts `command` so that it outlives this process, its terminal and its SSH connection.
#[cfg(windows)]
pub fn spawn_detached(command: &mut std::process::Command) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    use windows::Win32::Foundation::ERROR_ACCESS_DENIED;
    use windows::Win32::System::Threading::{
        CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW,
    };

    // DETACHED_PROCESS can still flash a console when this child launches console tools.
    let flags = CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW;
    // OpenSSH runs a connection's processes in a job and ends them all with it.
    match command
        .creation_flags((flags | CREATE_BREAKAWAY_FROM_JOB).0)
        .spawn()
    {
        // The job does not let a process leave.
        Err(err) if err.raw_os_error() == Some(ERROR_ACCESS_DENIED.0 as i32) => {
            command.creation_flags(flags.0).spawn()
        }
        spawned => spawned,
    }
}

/// Keeps the handles this process inherited from reaching its own children, which Windows would
/// otherwise hand them all: a child that outlives this process would hold a caller's pipe open,
/// and the caller, a shell pipeline or an SSH connection, would wait for its end. Standard
/// streams still reach a child that asks for them, as copies. Call it first in `main`, while no
/// other thread starts a process.
#[cfg(windows)]
pub fn keep_inherited_handles() {
    use windows::Win32::Foundation::{
        GetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAGS, SetHandleInformation,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

    // Handle values are multiples of four, and an inherited one keeps its parent's value.
    const LAST: usize = 1 << 20;
    // The count is a snapshot: handles opened since use it up, so the scan goes on this far.
    const BEYOND: usize = 1 << 14;
    let mut left = 0;
    let mut end = LAST;
    // SAFETY: reads this process's own handle table; a value that is no handle only fails.
    unsafe {
        if GetProcessHandleCount(GetCurrentProcess(), &mut left).is_err() {
            return;
        }
        for value in (4..LAST).step_by(4) {
            if value > end {
                break;
            }
            let handle = HANDLE(value as *mut _);
            let mut flags = 0;
            if GetHandleInformation(handle, &mut flags).is_ok() {
                left = left.saturating_sub(1);
                if left == 0 {
                    end = value + BEYOND;
                }
                if flags & HANDLE_FLAG_INHERIT.0 != 0 {
                    let _ = SetHandleInformation(handle, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0));
                }
            }
        }
    }
}

/// Unix children get only the descriptors they are given.
#[cfg(not(windows))]
pub fn keep_inherited_handles() {}

/// The name an update gives an executable it replaces while it runs, `at` Unix seconds.
pub fn set_aside_name(name: &str, at: u64) -> String {
    format!(".{name}-old-{at}")
}

/// When [`set_aside_name`] made `file_name` for `name`.
pub fn set_aside_at(file_name: &str, name: &str) -> Option<u64> {
    file_name
        .strip_prefix(&format!(".{name}-old-"))?
        .parse()
        .ok()
}

/// Whether a process running `running` was started from `recorded`. Windows reports a process
/// by its executable's present name, and an update may have set that one aside.
pub fn same_executable(running: &std::path::Path, recorded: &std::path::Path) -> bool {
    let real = |path: &std::path::Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let (running, recorded) = (real(running), real(recorded));
    let set_aside = || {
        let name = recorded.file_stem()?.to_str()?;
        set_aside_at(running.file_name()?.to_str()?, name)
    };
    running == recorded || (running.parent() == recorded.parent() && set_aside().is_some())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_broker_with_other_privileges_is_neither_absent_nor_retried() {
        use std::io::ErrorKind::{ConnectionRefused, NotFound, PermissionDenied};
        let denied = || connection(Err(PermissionDenied.into()));
        let err = connect_or_spawn(denied, &|| panic!("broker already exists")).unwrap_err();
        assert_eq!(err.kind(), PermissionDenied);
        assert!(err.to_string().contains("lingxia dev-broker"));

        let mut attempts = [NotFound, PermissionDenied].into_iter();
        let err = connect_or_spawn(
            || connection(Err(attempts.next().expect("retried access denied").into())),
            &|| Ok(()),
        )
        .unwrap_err();
        assert_eq!(err.kind(), PermissionDenied);
        for absent in [NotFound, ConnectionRefused] {
            let result =
                connect_or_spawn(|| connection(Err(absent.into())), &|| Err(NotFound.into()));
            assert!(result.unwrap().is_none());
        }
    }

    #[test]
    fn an_over_long_socket_path_is_an_error_naming_it() {
        let short = std::path::Path::new("/tmp/lx/broker.sock");
        assert!(fits_socket_path(short).is_ok());
        let long = std::path::PathBuf::from(format!("/{}/broker.sock", "h".repeat(120)));
        let error = fits_socket_path(&long).unwrap_err().to_string();
        assert!(error.contains(&long.display().to_string()), "{error}");
        assert!(
            error.contains(&format!("{} bytes", long.as_os_str().len())),
            "{error}"
        );
        assert!(error.contains("shorter LINGXIA_HOME"), "{error}");
    }

    #[test]
    fn a_lingxia_home_gets_its_own_pipe() {
        let sid = "S-1-5-21-1-2-3-1001";
        assert_eq!(
            pipe_name(sid, None, None),
            "lingxia-dev-broker-S-1-5-21-1-2-3-1001"
        );
        let a = pipe_name(sid, Some(std::path::Path::new("C:/lanes/a")), Some("x"));
        let b = pipe_name(sid, Some(std::path::Path::new("C:/lanes/b")), Some("x"));
        assert_ne!(a, b);
        assert!(a.ends_with("-x"), "{a}");
        assert_eq!(
            a,
            pipe_name(sid, Some(std::path::Path::new("C:/lanes/a")), Some("x"))
        );
    }

    #[test]
    fn an_instance_gets_its_own_broker_and_none_keeps_the_default() {
        assert_eq!(socket_file(None), "broker.sock");
        assert_eq!(instance_suffix("  "), None);
        assert_eq!(instance_suffix("gpu-agent_2"), Some("gpu-agent_2".into()));
        assert_eq!(instance_suffix("a/b c.d"), Some("a-b-c-d".into()));
        assert_eq!(instance_suffix(&"x".repeat(100)).unwrap().len(), 64);
        assert_eq!(socket_file(Some("gpu")), "broker-gpu.sock");
    }

    use super::*;

    #[cfg(unix)]
    #[test]
    fn the_serving_pid_is_the_listener_on_this_socket() {
        let dir = tempfile::tempdir().unwrap();
        let name = dir
            .path()
            .join("probe.sock")
            .to_fs_name::<GenericFilePath>()
            .unwrap();
        let listener = ListenerOptions::new()
            .name(name.clone())
            .create_sync()
            .unwrap();
        let stream = Stream::connect(name).unwrap();
        let _accepted = listener.accept().unwrap();
        assert_eq!(serving_pid(&stream), Some(std::process::id()));
    }

    fn session(id: &str) -> SessionInfo {
        SessionInfo {
            session_id: id.to_string(),
            project_root: "/tmp/p".to_string(),
            content: Some(SessionContent::Host {
                path: "/tmp/p".to_string(),
            }),
            target: "macos".to_string(),
            pid: 42,
            started_at: 1,
            executable: "/usr/local/bin/lingxia".to_string(),
            ws_url: "ws://127.0.0.1:1".to_string(),
            log_file: "/tmp/p/.lingxia/logs/x.jsonl".to_string(),
            output: None,
            name: None,
            build: None,
            attached: Vec::new(),
            extra: Default::default(),
        }
    }

    #[test]
    fn a_listed_session_carries_the_lxapps_its_host_lists_in_its_output() {
        let dir = tempfile::tempdir().unwrap();
        let mut host = session("host");
        assert!(read_attached(&host).is_empty(), "no output");
        host.output = Some(dir.path().display().to_string());
        assert!(read_attached(&host).is_empty(), "nothing attached yet");
        let lumen = AttachedLxApp {
            app_id: "lumen".into(),
            path: "/work/lumen".into(),
        };
        write_attached(dir.path(), std::slice::from_ref(&lumen)).unwrap();
        assert_eq!(read_attached(&host), std::slice::from_ref(&lumen));
        // The list stays out of the record, so a broker of any build serves it.
        host.attached = vec![lumen];
        let wire = serde_json::to_value(&host).unwrap();
        assert!(wire.get("attached").is_none(), "{wire}");
        write_attached(dir.path(), &[]).unwrap();
        assert!(read_attached(&host).is_empty(), "detached");
    }

    #[test]
    fn wire_roundtrip() {
        let req = Request::Register {
            v: PROTOCOL_VERSION,
            session: Box::new(session("abc123")),
        };
        let json = serde_json::to_string(&req).unwrap();
        let back: Request = serde_json::from_str(&json).unwrap();
        match back {
            Request::Register { session, .. } => assert_eq!(session.session_id, "abc123"),
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn a_broker_shuts_down_only_when_idle() {
        let (reply, exit) = shutdown_reply(0);
        assert!(exit);
        assert!(matches!(reply, Response::ShuttingDown { .. }));
        let (reply, exit) = shutdown_reply(2);
        assert!(!exit);
        match reply {
            Response::Error { message, .. } => assert!(message.contains("2 dev session")),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn build_mismatch_names_what_differs() {
        let client = BrokerBuild {
            version: "0.18.0".into(),
            executable: "/a/target/debug/lingxia".into(),
            modified_ms: 10,
        };
        assert_eq!(client.mismatch(&client), None);
        let other_checkout = BrokerBuild {
            executable: "/b/target/debug/lingxia".into(),
            ..client.clone()
        };
        assert!(
            other_checkout
                .mismatch(&client)
                .unwrap()
                .contains("/b/target")
        );
        let older = BrokerBuild {
            version: "0.17.0".into(),
            ..client.clone()
        };
        assert!(older.mismatch(&client).unwrap().contains("0.17.0"));
        let rebuilt = BrokerBuild {
            modified_ms: 5,
            ..client.clone()
        };
        assert!(rebuilt.mismatch(&client).unwrap().contains("rebuilt"));
    }

    #[test]
    fn an_older_broker_cannot_parse_info() {
        // What a pre-`info` broker's `Request` accepted.
        #[derive(Deserialize)]
        #[serde(tag = "op", rename_all = "snake_case")]
        #[allow(dead_code)]
        enum OldRequest {
            Register { v: u32, session: Box<SessionInfo> },
            List { v: u32 },
        }
        let info = serde_json::to_string(&Request::Info {
            v: PROTOCOL_VERSION,
        })
        .unwrap();
        assert!(serde_json::from_str::<OldRequest>(&info).is_err());
        let reply = serde_json::to_string(&Response::Info {
            v: PROTOCOL_VERSION,
            info: BrokerInfo {
                build: None,
                pid: 1,
                sessions: 0,
            },
        })
        .unwrap();
        assert!(matches!(
            serde_json::from_str::<Response>(&reply).unwrap(),
            Response::Info { .. }
        ));
    }

    #[test]
    fn session_record_tolerates_unknown_fields() {
        let json = r#"{
            "session_id": "a1b2c3", "project_root": "/p", "target": "lxapp",
            "pid": 7, "started_at": 5, "ws_url": "ws://x", "log_file": "/l",
            "from_the_future": true
        }"#;
        let info: SessionInfo = serde_json::from_str(json).unwrap();
        assert_eq!(info.target, "lxapp");
        assert!(info.content.is_none());
        assert!(info.executable.is_empty());
        // Passed through, so a broker of this build keeps what a newer
        // client registered for newer clients to read.
        let back = serde_json::to_value(&info).unwrap();
        assert_eq!(back["from_the_future"], true);
        assert!(back.get("extra").is_none());
    }

    #[cfg(windows)]
    #[test]
    fn windows_broker_names_are_scoped_by_sid() {
        assert_eq!(
            windows_broker_name("S-1-5-21-1-2-3-1001"),
            "lingxia-dev-broker-S-1-5-21-1-2-3-1001"
        );
        assert_ne!(
            windows_broker_name("S-1-5-18"),
            windows_broker_name("S-1-5-21-1-2-3-1001")
        );
    }

    #[test]
    fn an_executable_set_aside_by_an_update_is_still_the_recorded_one() {
        let dir = tempfile::tempdir().unwrap();
        let recorded = dir.path().join("lingxia.exe");
        let same = |name: &str| same_executable(&dir.path().join(name), &recorded);
        assert!(same("lingxia.exe"));
        assert!(same(&set_aside_name("lingxia", 1_700_000_000)));
        assert!(!same(&set_aside_name("lxdev", 1_700_000_000)));
        assert!(!same(".lingxia-old-copy"));
        let elsewhere = dir.path().join("other").join(set_aside_name("lingxia", 1));
        assert!(!same_executable(&elsewhere, &recorded));
    }

    /// Run as a process of its own by the test below: starts a long child, then ends.
    #[test]
    #[ignore]
    #[allow(clippy::zombie_processes)] // The child outlives this process: that is the test.
    fn starts_a_detached_child_and_ends() {
        keep_inherited_handles();
        let mut command = if cfg!(windows) {
            let mut ping = std::process::Command::new("ping");
            ping.args(["-n", "20", "127.0.0.1"]);
            ping
        } else {
            let mut sleep = std::process::Command::new("sleep");
            sleep.arg("20");
            sleep
        };
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        spawn_detached(&mut command).unwrap();
    }

    #[test]
    fn a_detached_child_does_not_hold_the_callers_output() {
        let started = std::time::Instant::now();
        // `output` returns when nobody holds the pipes any more.
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "starts_a_detached_child_and_ends",
                "--ignored",
                "--nocapture",
            ])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
