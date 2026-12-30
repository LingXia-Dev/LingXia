//! Authenticated stdio connections scoped to a single run.

use super::io::{self, Output, Writer};
use super::routes::Event;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::oneshot;
use tokio::task::JoinSet;

const ENV_ENDPOINT: &str = "LINGXIA_PROGRAM_RELAY";
const ENV_TOKEN: &str = "LINGXIA_PROGRAM_RELAY_TOKEN";
const ENV_CHANNEL: &str = "LINGXIA_PROGRAM_RELAY_CHANNEL";
const AUTH_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_TOKEN_LINE: u64 = 256;
const MAX_CHANNEL_LEN: usize = 64;
const MAX_CONNECTIONS: usize = 32;
const COMMAND: &str = "program-relay";
static ARGS: OnceLock<Vec<String>> = OnceLock::new();

/// Call from the desktop host's `HostAddon::install_product_cli`.
pub fn install_relay(cli: &mut lingxia::product_cli::ProductCli) {
    cli.command(COMMAND, "Relay program lines", |_, _| run_relay());
    set_relay_command();
}

fn set_relay_command() {
    let _ = ARGS.set(vec!["--cli".into(), COMMAND.into()]);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RelayServer {
    command: String,
    args: Vec<String>,
    env: Vec<EnvVar>,
    channel_variable: String,
}

#[derive(Serialize)]
struct EnvVar {
    name: String,
    value: String,
}

fn token_matches(given: &[u8], token: &[u8]) -> bool {
    use subtle::ConstantTimeEq;
    bool::from(given.ct_eq(token))
}

fn random_hex(bytes: usize) -> std::io::Result<String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

async fn authenticate<R: AsyncRead + Unpin>(reader: &mut BufReader<R>, token: &str) -> bool {
    let mut line = Vec::new();
    let read = async {
        let mut limited = (&mut *reader).take(MAX_TOKEN_LINE);
        limited.read_until(b'\n', &mut line).await
    };
    match tokio::time::timeout(AUTH_TIMEOUT, read).await {
        Ok(Ok(_)) => {
            let Some(given) = line.strip_suffix(b"\n") else {
                return false;
            };
            let given = given.strip_suffix(b"\r").unwrap_or(given);
            token_matches(given, token.as_bytes())
        }
        _ => false,
    }
}

async fn read_channel<R: AsyncRead + Unpin>(reader: &mut BufReader<R>) -> Option<String> {
    let mut line = Vec::new();
    let read = async {
        let mut limited = (&mut *reader).take(MAX_CHANNEL_LEN as u64 + 2);
        limited.read_until(b'\n', &mut line).await
    };
    match tokio::time::timeout(AUTH_TIMEOUT, read).await {
        Ok(Ok(_)) if line.ends_with(b"\n") => {}
        _ => return None,
    }
    let text = line.strip_suffix(b"\n").unwrap_or(&line);
    let text = text.strip_suffix(b"\r").unwrap_or(text);
    valid_channel(text).then(|| String::from_utf8_lossy(text).into_owned())
}

pub(super) fn valid_channel(name: &[u8]) -> bool {
    name.len() <= MAX_CHANNEL_LEN
        && name
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

struct Connection {
    sequence: u64,
    writer: Writer,
    finished: oneshot::Receiver<()>,
    replaced: oneshot::Sender<()>,
}

type Connections = Arc<Mutex<HashMap<String, Connection>>>;
type Tasks = Arc<Mutex<JoinSet<()>>>;

#[cfg(unix)]
struct SocketDir(tempfile::TempDir);

#[cfg(unix)]
impl SocketDir {
    fn create(root: &std::path::Path) -> std::io::Result<(Self, PathBuf)> {
        use std::os::unix::fs::PermissionsExt;
        super::files::create_private_dir(root)?;
        let dir = Self(
            tempfile::Builder::new()
                .prefix("lx-relay-")
                .rand_bytes(24)
                .permissions(std::fs::Permissions::from_mode(0o700))
                .tempdir_in(root)?,
        );
        let mut path = dir.0.path().join("relay");
        // Keep the socket in the cleanup tree even if sun_path needs a short alias.
        if path.as_os_str().len() >= 104 {
            let alias = Self::alias(dir.0.path());
            std::os::unix::fs::symlink(dir.0.path(), &alias)?;
            path = alias.join("relay");
        }
        Ok((dir, path))
    }

    fn alias(dir: &std::path::Path) -> PathBuf {
        PathBuf::from("/tmp").join(dir.file_name().unwrap())
    }

    fn unlink_alias(dir: &std::path::Path) {
        let alias = Self::alias(dir);
        if std::fs::read_link(&alias).is_ok_and(|target| target == dir) {
            let _ = std::fs::remove_file(alias);
        }
    }
}

#[cfg(unix)]
impl Drop for SocketDir {
    fn drop(&mut self) {
        Self::unlink_alias(self.0.path());
    }
}

#[cfg(unix)]
pub(crate) fn clear_aliases(root: &std::path::Path) {
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with("lx-relay-") {
                SocketDir::unlink_alias(&entry.path());
            }
        }
    }
}

pub(crate) struct Relay {
    connections: Connections,
    listener: JoinSet<()>,
    tasks: Tasks,
    #[cfg(unix)]
    _directory: SocketDir,
}

impl Relay {
    pub fn open(root: &std::path::Path, output: Output) -> std::io::Result<(Self, RelayServer)> {
        let args = ARGS
            .get()
            .ok_or_else(|| std::io::Error::other("relay command unavailable"))?
            .clone();
        let command = std::env::current_exe()?.to_string_lossy().into_owned();
        let token = random_hex(32)?;
        let connections = Connections::default();
        let tasks = Tasks::default();
        let mut listener = JoinSet::new();
        #[cfg(unix)]
        let (endpoint, socket, directory) = {
            use std::os::unix::fs::PermissionsExt;
            let (directory, path) = SocketDir::create(root)?;
            let socket = tokio::net::UnixListener::bind(&path)?;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
            (path.to_string_lossy().into_owned(), socket, directory)
        };
        #[cfg(windows)]
        let (endpoint, mut socket) = {
            let _ = root;
            let name = format!(r"\\.\pipe\lingxia-program-{}", random_hex(8)?);
            let pipe = pipe::create(&name, true)?;
            (name, pipe)
        };
        let server = RelayServer {
            command,
            args,
            channel_variable: ENV_CHANNEL.into(),
            env: vec![
                EnvVar {
                    name: ENV_ENDPOINT.into(),
                    value: endpoint.clone(),
                },
                EnvVar {
                    name: ENV_TOKEN.into(),
                    value: token.clone(),
                },
            ],
        };
        let peers = connections.clone();
        let active = tasks.clone();
        listener.spawn(async move {
            for sequence in 0..u64::MAX {
                #[cfg(unix)]
                let stream = match socket.accept().await {
                    Ok((stream, _)) => stream,
                    Err(_) => break,
                };
                #[cfg(windows)]
                let stream = {
                    if socket.connect().await.is_err() {
                        break;
                    }
                    let Ok(next) = pipe::create(&endpoint, false) else {
                        break;
                    };
                    std::mem::replace(&mut socket, next)
                };
                let mut set = active.lock().unwrap();
                while set.try_join_next().is_some() {}
                // Bound unauthenticated clients too. Leave room for replacements.
                if set.len() < 2 * MAX_CONNECTIONS {
                    set.spawn(accept(
                        sequence,
                        stream,
                        token.clone(),
                        peers.clone(),
                        output.clone(),
                    ));
                }
            }
        });
        Ok((
            Self {
                connections,
                listener,
                tasks,
                #[cfg(unix)]
                _directory: directory,
            },
            server,
        ))
    }

    pub fn writer(&self, name: &str) -> Option<Writer> {
        self.connections
            .lock()
            .unwrap()
            .get(name)
            .map(|c| c.writer.clone())
    }

    pub fn stop_accepting(&mut self) {
        self.listener.abort_all();
    }

    pub async fn shutdown(&mut self) {
        self.listener.shutdown().await;
        let mut tasks = std::mem::take(&mut *self.tasks.lock().unwrap());
        tasks.shutdown().await;
        self.connections.lock().unwrap().clear();
    }
}

async fn accept<S: AsyncRead + AsyncWrite + Unpin>(
    sequence: u64,
    stream: S,
    token: String,
    peers: Connections,
    output: Output,
) {
    let (read, write) = tokio::io::split(stream);
    let mut reader = BufReader::new(read);
    let channel = tokio::select! {
        _ = output.stopped() => return,
        name = async {
            if !authenticate(&mut reader, &token).await {
                return None;
            }
            read_channel(&mut reader).await
        } => match name { Some(name) => name, None => return },
    };
    let (writer, rx) = io::queue();
    let (replaced, cancel) = oneshot::channel();
    let (_done, finished) = oneshot::channel();
    let old = {
        let mut map = peers.lock().unwrap();
        match map.get(&channel) {
            None if map.len() >= MAX_CONNECTIONS => return,
            Some(peer) if peer.sequence > sequence => return,
            _ => {}
        }
        map.insert(
            channel.clone(),
            Connection {
                sequence,
                writer,
                replaced,
                finished,
            },
        )
    };
    if let Some(old) = old {
        // Finish forwarding the previous reader's last batch before announcing
        // its replacement, even if both are waiting for an acknowledgement.
        let _ = old.replaced.send(());
        let _ = old.finished.await;
    }
    if peers
        .lock()
        .unwrap()
        .get(&channel)
        .is_none_or(|peer| peer.sequence != sequence)
    {
        return;
    }
    {
        let read = async {
            if output
                .tx
                .send(vec![Event::RelayConnection {
                    channel: channel.clone(),
                    connected: true,
                }])
                .await
                .is_ok()
            {
                io::lines(reader, Some(&channel), output.clone(), async move {
                    let _ = cancel.await;
                })
                .await;
            }
        };
        tokio::pin!(read);
        tokio::select! {
            _ = &mut read => {}
            _ = io::write_lines(write, rx) => read.await,
        }
    }
    let Ok(slot) = output.tx.reserve().await else {
        return;
    };
    let mut map = peers.lock().unwrap();
    if map
        .get(&channel)
        .is_some_and(|peer| peer.sequence == sequence)
    {
        map.remove(&channel);
        slot.send(vec![Event::RelayConnection {
            channel,
            connected: false,
        }]);
    }
}

#[cfg(windows)]
mod pipe {
    use tokio::net::windows::named_pipe::{NamedPipeServer, PipeMode, ServerOptions};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
        TokenUser,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// `D:P(A;;GA;;;<current user SID>)`: only this user, nothing inherited.
    fn user_only_sddl() -> std::io::Result<Vec<u16>> {
        let err = std::io::Error::last_os_error;
        // SAFETY: standard token query; every handle/buffer is released.
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return Err(err());
            }
            let mut len = 0u32;
            GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len);
            let mut buf = vec![0u64; (len as usize).div_ceil(std::mem::size_of::<u64>())];
            let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len);
            CloseHandle(token);
            if ok == 0 {
                return Err(err());
            }
            let user = &*(buf.as_ptr() as *const TOKEN_USER);
            let mut sid_text: *mut u16 = std::ptr::null_mut();
            if ConvertSidToStringSidW(user.User.Sid, &mut sid_text) == 0 {
                return Err(err());
            }
            let mut n = 0;
            while *sid_text.add(n) != 0 {
                n += 1;
            }
            let sid = String::from_utf16_lossy(std::slice::from_raw_parts(sid_text, n));
            LocalFree(sid_text.cast());
            Ok(format!("D:P(A;;GA;;;{sid})")
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect())
        }
    }

    pub(super) fn create(name: &str, first: bool) -> std::io::Result<NamedPipeServer> {
        let sddl = user_only_sddl()?;
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: valid NUL-terminated SDDL; the descriptor is freed below.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut attrs = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let mut options = ServerOptions::new();
        options
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .pipe_mode(PipeMode::Byte);
        // SAFETY: `attrs` outlives the call; the kernel copies the descriptor.
        let server = unsafe {
            options.create_with_security_attributes_raw(
                name,
                (&mut attrs as *mut SECURITY_ATTRIBUTES).cast(),
            )
        };
        // SAFETY: allocated by ConvertStringSecurityDescriptor….
        unsafe { LocalFree(descriptor) };
        server
    }
}

fn run_relay() -> i32 {
    let channel = match std::env::var(ENV_CHANNEL) {
        Ok(name) if valid_channel(name.as_bytes()) => name,
        Err(std::env::VarError::NotPresent) => String::new(),
        _ => return 2,
    };
    let (Some(endpoint), Some(token)) = (
        std::env::var_os(ENV_ENDPOINT),
        std::env::var(ENV_TOKEN).ok(),
    ) else {
        return 2;
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(_) => return 1,
    };
    let code = runtime.block_on(async move {
        match relay(
            PathBuf::from(endpoint),
            &token,
            &channel,
            tokio::io::stdin(),
            tokio::io::stdout(),
        )
        .await
        {
            Ok(()) => 0,
            Err(_) => 1,
        }
    });
    // stdin may still be blocked in its reader thread; do not wait for it.
    runtime.shutdown_background();
    code
}

#[cfg(unix)]
async fn dial(endpoint: &std::path::Path) -> std::io::Result<tokio::net::UnixStream> {
    tokio::net::UnixStream::connect(endpoint).await
}

#[cfg(windows)]
async fn dial(
    endpoint: &std::path::Path,
) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    use tokio::net::windows::named_pipe::ClientOptions;
    let mut attempts = 0;
    loop {
        match ClientOptions::new().open(endpoint) {
            Err(e) if e.raw_os_error() == Some(231) && attempts < 50 => {
                // ERROR_PIPE_BUSY: the next instance is being created.
                attempts += 1;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            opened => return opened,
        }
    }
}

pub(crate) async fn relay<I, O>(
    endpoint: PathBuf,
    token: &str,
    channel: &str,
    mut input: I,
    mut output: O,
) -> std::io::Result<()>
where
    I: AsyncRead + Unpin,
    O: AsyncWrite + Unpin,
{
    let stream = dial(&endpoint).await?;
    let (mut from_host, mut to_host) = tokio::io::split(stream);
    to_host.write_all(token.as_bytes()).await?;
    to_host.write_all(b"\n").await?;
    to_host.write_all(channel.as_bytes()).await?;
    to_host.write_all(b"\n").await?;
    to_host.flush().await?;
    let up = async {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = input.read(&mut buf).await?;
            if n == 0 {
                let _ = to_host.shutdown().await;
                return Ok::<(), std::io::Error>(());
            }
            to_host.write_all(&buf[..n]).await?;
            to_host.flush().await?;
        }
    };
    let down = async {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = from_host.read(&mut buf).await?;
            if n == 0 {
                return Ok::<(), std::io::Error>(());
            }
            output.write_all(&buf[..n]).await?;
            output.flush().await?;
        }
    };
    tokio::select! {
        r = up => r,
        r = down => r,
    }
}

#[cfg(test)]
mod tests {
    use super::super::io::Writes;
    use super::*;
    use std::path::Path;
    #[cfg(unix)]
    use tokio::net::UnixStream as Peer;
    #[cfg(windows)]
    use tokio::net::windows::named_pipe::NamedPipeClient as Peer;
    use tokio::sync::mpsc;
    use tokio::time::timeout;

    fn open() -> (
        tempfile::TempDir,
        Relay,
        RelayServer,
        mpsc::Receiver<Vec<Event>>,
        tokio::sync::watch::Sender<io::Gate>,
    ) {
        set_relay_command();
        let (tx, rx) = mpsc::channel(1);
        let root = tempfile::tempdir().unwrap();
        let long = root.path().join("x".repeat(100)).join("files");
        let (control, gate) = tokio::sync::watch::channel(io::Gate::Open);
        let (host, server) = Relay::open(&long, Output { tx, gate }).unwrap();
        (root, host, server, rx, control)
    }

    async fn connected(rx: &mut mpsc::Receiver<Vec<Event>>, name: &str, expected: bool) {
        let events = rx.recv().await.unwrap();
        assert!(
            matches!(&events[..], [Event::RelayConnection { channel, connected }]
                if channel == name && *connected == expected)
        );
    }

    async fn ended(peer: &mut Peer) {
        match peer.read(&mut [0]).await {
            Ok(n) => assert_eq!(n, 0),
            Err(e) => assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe),
        }
    }

    async fn connect(server: &RelayServer, name: &str) -> Peer {
        let mut peer = dial(Path::new(&server.env[0].value)).await.unwrap();
        let token = &server.env[1].value;
        peer.write_all(format!("{token}\n{name}\n").as_bytes())
            .await
            .unwrap();
        peer
    }

    #[tokio::test]
    async fn round_trip_and_replacement() {
        timeout(Duration::from_secs(10), async {
            let (_root, mut host, server, mut rx, _control) = open();
            assert_eq!(server.args, ["--cli", COMMAND]);
            assert_eq!(server.env[1].value.len(), 64);
            let path = Path::new(&server.env[0].value);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
                assert_eq!(mode(path), 0o600);
                assert_eq!(mode(path.parent().unwrap()), 0o700);
            }

            let mut bad = dial(path).await.unwrap();
            bad.write_all(b"wrong\n").await.unwrap();
            ended(&mut bad).await;
            let mut odd = connect(&server, "a b").await;
            ended(&mut odd).await;

            let (input, mut send) = tokio::io::duplex(1024);
            let (mut recv, output) = tokio::io::duplex(1024);
            let endpoint = path.to_owned();
            let token = server.env[1].value.clone();
            let client =
                tokio::spawn(async move { relay(endpoint, &token, "one", input, output).await });
            connected(&mut rx, "one", true).await;
            send.write_all(b"hello\n").await.unwrap();
            let events = rx.recv().await.unwrap();
            assert!(matches!(&events[..], [Event::RelayLine { channel, line }]
                if channel == "one" && line == "hello"));
            let mut writes = Writes::new();
            let write = writes
                .admit(Some("one".into()), None, "answer".into())
                .unwrap();
            assert!(host.writer("one").unwrap().try_send(write).is_ok());
            let mut buf = [0; 7];
            recv.read_exact(&mut buf).await.unwrap();
            assert_eq!(&buf, b"answer\n");
            writes.complete().await.unwrap();

            let mut newer = connect(&server, "one").await;
            connected(&mut rx, "one", true).await;
            client.await.unwrap().unwrap();
            let write = writes
                .admit(Some("one".into()), Some(2.), "second".into())
                .unwrap();
            assert!(host.writer("one").unwrap().try_send(write).is_ok());
            newer.read_exact(&mut buf).await.unwrap();
            assert_eq!(&buf, b"second\n");
            drop(newer);
            connected(&mut rx, "one", false).await;
            assert!(host.writer("one").is_none());
            host.shutdown().await;
            drop(host);
            assert!(dial(path).await.is_err());
            #[cfg(unix)]
            assert!(!path.exists());
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn full_relay_accepts_a_replacement_only() {
        timeout(Duration::from_secs(10), async {
            let (_root, mut host, server, mut rx, _control) = open();
            let mut clients = Vec::new();
            for i in 0..32 {
                let name = i.to_string();
                clients.push(connect(&server, &name).await);
                connected(&mut rx, &name, true).await;
            }
            let mut extra = connect(&server, "extra").await;
            ended(&mut extra).await;
            let _replacement = connect(&server, "0").await;
            connected(&mut rx, "0", true).await;
            ended(&mut clients[0]).await;
            host.shutdown().await;
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn a_stalled_peer_does_not_block_another_writer_or_accept() {
        timeout(Duration::from_secs(10), async {
            let (_root, mut host, server, mut rx, _control) = open();
            let _slow = connect(&server, "slow").await;
            connected(&mut rx, "slow", true).await;
            let mut writes = Writes::new();
            let large = writes
                .admit(
                    Some("slow".into()),
                    Some(1.),
                    "x".repeat(crate::MAX_LINE_BYTES),
                )
                .unwrap();
            assert!(host.writer("slow").unwrap().try_send(large).is_ok());
            assert!(
                writes
                    .admit(Some("slow".into()), None, "busy".into())
                    .is_err()
            );
            let mut fast = connect(&server, "fast").await;
            connected(&mut rx, "fast", true).await;
            let write = writes
                .admit(Some("fast".into()), None, "ok".into())
                .unwrap();
            assert!(host.writer("fast").unwrap().try_send(write).is_ok());
            let mut buf = [0; 3];
            fast.read_exact(&mut buf).await.unwrap();
            assert_eq!(&buf, b"ok\n");
            fast.write_all(&vec![b'x'; io::BATCH + 1]).await.unwrap();
            fast.write_all(b"\n").await.unwrap();
            let events = rx.recv().await.unwrap();
            assert!(matches!(&events[..], [Event::RelayLine { channel, line }]
                if channel == "fast" && line.len() == io::BATCH + 1));
            host.shutdown().await;
            writes.complete().await.unwrap();
            assert_eq!(writes.complete().await, Err(Some(1.)));
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn replacement_follows_the_blocked_batch_without_a_disconnect() {
        timeout(Duration::from_secs(5), async {
            let (tx, mut rx) = mpsc::channel(1);
            let (_control, gate) = tokio::sync::watch::channel(io::Gate::Open);
            let peers = Connections::default();
            let peer = |sequence| {
                let (client, stream) = tokio::io::duplex(5);
                let task = tokio::spawn(accept(
                    sequence,
                    stream,
                    "a".into(),
                    peers.clone(),
                    Output {
                        tx: tx.clone(),
                        gate: gate.clone(),
                    },
                ));
                (client, task)
            };
            let (mut first, old) = peer(1);
            first.write_all(b"a\nx\n").await.unwrap();
            while rx.is_empty() {
                tokio::task::yield_now().await;
            }
            first.write_all(b"kept\n").await.unwrap();
            first.write_all(b"x").await.unwrap();
            let (mut second, new) = peer(2);
            second.write_all(b"a\nx\n").await.unwrap();
            while peers.lock().unwrap()["x"].sequence != 2 {
                tokio::task::yield_now().await;
            }
            connected(&mut rx, "x", true).await;
            assert!(matches!(&rx.recv().await.unwrap()[..],
                [Event::RelayLine { line, .. }] if line == "kept"));
            connected(&mut rx, "x", true).await;
            old.await.unwrap();
            drop(second);
            connected(&mut rx, "x", false).await;
            new.await.unwrap();
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn unused_endpoint_is_removed() {
        timeout(Duration::from_secs(5), async {
            let (_root, mut host, server, _, _control) = open();
            host.shutdown().await;
            drop(host);
            assert!(dial(Path::new(&server.env[0].value)).await.is_err());
        })
        .await
        .unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn activation_clears_only_our_short_aliases() {
        let root = tempfile::tempdir().unwrap();
        let files = root.path().join("x".repeat(100)).join("files");
        let (dir, path) = SocketDir::create(&files).unwrap();
        let alias = path.parent().unwrap();
        assert_eq!(std::fs::read_link(alias).unwrap(), dir.0.path());
        assert!(dir.0.path().starts_with(&files));
        clear_aliases(&files);
        assert!(std::fs::read_link(alias).is_err());
    }

    #[test]
    fn token_compare() {
        assert!(token_matches(b"abc", b"abc"));
        assert!(!token_matches(b"abd", b"abc"));
        assert!(!token_matches(b"ab", b"abc"));
    }
}
