//! The Android backend: an `app_process` running UiAutomation, started over
//! `adb shell` with its secret on stdin, reached through `adb forward` to an
//! abstract socket.

use super::frame::{self, Client};
use super::{
    Backend, Connection, DocumentRow, Documents, Handle, OperatorError, Placed, Preparation,
    Started,
};
use crate::platform::android::dialog_operator::{
    self as artifact, ArtifactSource, ArtifactState, MAIN_CLASS, output_within,
};
use lingxia_control_protocol::methods::session::operator::code;
use lingxia_control_protocol::system_dialog::{
    ANDROID_MIN_API, ANDROID_OPERATOR_PROTOCOL, ANDROID_VERIFIED_API,
};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

/// The `ready` or `error` line is short; more is not the operator speaking.
const READY_LINE_MAX: usize = 4096;
/// One adb call while starting or stopping.
const ADB_WITHIN: Duration = Duration::from_secs(5);
const CONNECT_WITHIN: Duration = Duration::from_secs(3);
/// From `adb shell` to the `ready` line: ART start plus UiAutomation connect.
const READY_WITHIN: Duration = Duration::from_secs(10);
/// After stdin EOF the operator exits within a second; past that it is killed.
const EXIT_WITHIN: Duration = Duration::from_secs(1);
/// The whole stop, forward removal included; the session's own stop waits 5 s
/// and the adb reverse removal runs beside this one.
pub(crate) const STOP_WITHIN: Duration = Duration::from_millis(2500);
const PRUNE_NEEDS: Duration = Duration::from_secs(25);

pub(crate) struct AndroidBackend {
    /// `None` for a phone reached only over Wi-Fi.
    serial: Option<String>,
    package: String,
    artifact: Arc<ArtifactSource>,
    /// Cached once read; a failed read is retried next time.
    api: OnceLock<u32>,
    usb: OnceLock<bool>,
    documents: Option<Downloads>,
}

impl AndroidBackend {
    /// Starts preparing the artifact at once, so the first verb finds it built.
    pub(crate) fn new(serial: Option<String>, package: String) -> Self {
        let artifact = ArtifactSource::new();
        if serial.is_some() {
            artifact.prepare();
        }
        Self {
            documents: serial.clone().map(|serial| Downloads {
                serial,
                #[cfg(test)]
                fake: None,
            }),
            serial,
            package,
            artifact,
            api: OnceLock::new(),
            usb: OnceLock::new(),
        }
    }

    fn adb(&self) -> Command {
        let mut command = Command::new("adb");
        if let Some(serial) = &self.serial {
            command.arg("-s").arg(serial);
        }
        command
    }

    fn is_usb(&self) -> Option<bool> {
        if let Some(usb) = self.usb.get() {
            return Some(*usb);
        }
        let usb = artifact::usb_transport(self.serial.as_ref()?)?;
        Some(*self.usb.get_or_init(|| usb))
    }
}

/// Why a phone at `api` cannot run the operator, if it cannot.
pub(crate) fn api_unavailable(api: Option<u32>) -> Option<String> {
    match api {
        None => Some("the phone's API level could not be read".to_string()),
        Some(api) if api < ANDROID_MIN_API => Some(format!(
            "API {api} is below the operator's minimum, {ANDROID_MIN_API}"
        )),
        Some(api) if !ANDROID_VERIFIED_API.contains(&api) => Some(format!(
            "the operator is not verified on API {api} (verified: {})",
            ANDROID_VERIFIED_API
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        )),
        Some(_) => None,
    }
}

impl Backend for AndroidBackend {
    fn name(&self) -> &'static str {
        "uiautomation"
    }

    fn platform(&self) -> &'static str {
        "android"
    }

    fn device(&self) -> Option<String> {
        self.serial.clone()
    }

    fn api(&self) -> Option<u32> {
        if let Some(api) = self.api.get() {
            return Some(*api);
        }
        self.serial.as_ref()?;
        let output = output_within(
            self.adb()
                .args(["shell", "getprop", "ro.build.version.sdk"]),
            ADB_WITHIN,
        )
        .ok()
        .filter(|output| output.status.success())?;
        let api: u32 = String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse()
            .ok()?;
        Some(*self.api.get_or_init(|| api))
    }

    fn build(&self) -> Option<String> {
        match self.artifact.state() {
            ArtifactState::Ready(artifact) => Some(artifact.digest[..12].to_string()),
            _ => None,
        }
    }

    fn documents(&self) -> Option<&dyn Documents> {
        self.documents
            .as_ref()
            .map(|downloads| downloads as &dyn Documents)
    }

    fn unavailable(&self) -> Option<String> {
        let wifi = "the phone is reached over Wi-Fi only; the operator needs it on USB";
        if self.serial.is_none() {
            return Some(wifi.to_string());
        }
        match self.is_usb() {
            Some(true) => api_unavailable(self.api()),
            Some(false) => Some(wifi.to_string()),
            None => Some("adb could not say how the phone is attached".to_string()),
        }
    }

    fn preparation(&self) -> Preparation {
        match self.artifact.state() {
            ArtifactState::Ready(_) => Preparation::Ready,
            ArtifactState::Idle | ArtifactState::Building => Preparation::Building,
            ArtifactState::Failed(message) => Preparation::Failed(message),
        }
    }

    fn start(&self, secret: &[u8; 32], deadline: Instant) -> Result<Started, OperatorError> {
        let serial = self
            .serial
            .clone()
            .ok_or_else(|| OperatorError::new(code::UNAVAILABLE, "no USB serial"))?;
        let ArtifactState::Ready(built) = self.artifact.state() else {
            return Err(OperatorError::new(
                code::UNAVAILABLE,
                "the operator is not built yet",
            ));
        };
        let failed =
            |err: anyhow::Error| OperatorError::new(code::START_FAILED, format!("{err:#}"));
        let within = |cap: Duration| {
            artifact::left(deadline, cap)
                .map_err(|err| OperatorError::new("timeout", err.to_string()))
        };
        let path = artifact::ensure_on_device(&serial, &built, deadline).map_err(failed)?;
        // Best effort, and only with time to spare.
        if within(Duration::from_secs(60)).is_ok_and(|left| left > PRUNE_NEEDS) {
            artifact::prune_device(&serial, &path);
        }

        let mut nonce = [0u8; 8];
        rand::Rng::fill_bytes(&mut rand::rng(), &mut nonce);
        let socket = format!("lingxia-op-{}", frame::hex(&nonce));
        // The digest prefix in argv is what tells pruning this APK is in use.
        let mut child = Command::new("adb")
            .arg("-s")
            .arg(&serial)
            .arg("shell")
            .arg(format!(
                "CLASSPATH={path} app_process /system/bin {MAIN_CLASS} {}",
                &built.digest[..12]
            ))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| {
                OperatorError::new(code::START_FAILED, format!("running adb shell: {err}"))
            })?;
        let stdout = child.stdout.take().expect("piped");
        let process = Arc::new(AndroidHandle {
            process: Mutex::new(Process {
                stdin: child.stdin.take(),
                child,
                adb: "adb".into(),
                serial: serial.clone(),
                port: None,
            }),
            stream: Mutex::new(None),
        });
        let start = json!({
            "secret": frame::hex(secret),
            "socket": socket,
            "protocol": ANDROID_OPERATOR_PROTOCOL,
            "build": built.build,
            "package": self.package,
            "user": 0,
        });
        {
            let mut guard = process.process.lock().unwrap_or_else(|p| p.into_inner());
            let stdin = guard.stdin.as_mut().expect("piped");
            writeln!(stdin, "{start}")
                .and_then(|()| stdin.flush())
                .map_err(|err| {
                    OperatorError::new(code::START_FAILED, format!("writing the start line: {err}"))
                })?;
        }

        let (lines, ready) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = lines.send(read_line_bounded(stdout, READY_LINE_MAX));
        });
        let line = ready.recv_timeout(within(READY_WITHIN)?).map_err(|_| {
            OperatorError::new(
                code::START_FAILED,
                format!(
                    "the operator printed nothing within {}s",
                    READY_WITHIN.as_secs()
                ),
            )
        })?;
        let line = line.ok_or_else(|| {
            OperatorError::new(code::START_FAILED, "the operator's first line is too long")
        })?;
        check_ready(&line, &built.build)?;

        let forwarded = output_within(
            self.adb()
                .args(["forward", "tcp:0"])
                .arg(format!("localabstract:{socket}")),
            within(ADB_WITHIN)?,
        )
        .map_err(|err| OperatorError::new(code::START_FAILED, format!("adb forward: {err}")))?;
        let port: u16 = String::from_utf8_lossy(&forwarded.stdout)
            .trim()
            .parse()
            .map_err(|_| OperatorError::new(code::START_FAILED, "adb forward printed no port"))?;
        process
            .process
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .port = Some(port);
        let stream =
            TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), within(CONNECT_WITHIN)?)
                .map_err(|err| {
                    OperatorError::new(
                        code::START_FAILED,
                        format!("connecting to the forward: {err}"),
                    )
                })?;
        let _ = stream.set_nodelay(true);
        *process.stream.lock().unwrap_or_else(|p| p.into_inner()) = stream.try_clone().ok();
        let client = Client::handshake(stream, *secret)
            .map_err(|err| OperatorError::new(code::START_FAILED, err.message))?;
        if client.build != built.build {
            return Err(OperatorError::new(
                code::MISMATCH,
                format!(
                    "the operator's hello names build {}, expected {}",
                    client.build, built.build
                ),
            ));
        }
        Ok(Started {
            connection: Box::new(AndroidConnection { client }),
            handle: process,
        })
    }
}

const DOWNLOADS: &str = "content://media/external/downloads";
/// The authority DocumentsUI hands out for a MediaStore download.
const DOWNLOADS_GRANT: &str = "content://com.android.providers.downloads.documents/document/";
const CONTENT_WITHIN: Duration = Duration::from_secs(8);
/// The owner MediaStore records for a row `content` inserts as the shell user.
const SHELL: &str = "com.android.shell";

/// A display name no other row has: a random token, the real name's extension.
fn staging_name(name: &str) -> String {
    let mut bytes = [0u8; 8];
    rand::Rng::fill_bytes(&mut rand::rng(), &mut bytes);
    let token: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    match name.rsplit_once('.') {
        Some((_, ext)) if !ext.is_empty() && ext.len() <= 16 => format!("lxop-{token}.{ext}"),
        _ => format!("lxop-{token}"),
    }
}

/// The phone's MediaStore Downloads, written as the shell user.
pub(crate) struct Downloads {
    serial: String,
    #[cfg(test)]
    fake: Option<Box<dyn Fn(&str) -> String + Send + Sync>>,
}

/// One argument for the phone's `sh`.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn sql(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// `content query` rows projected as `_id:owner_package_name:_display_name`;
/// the name comes last because it may hold `, `.
pub(crate) fn parse_rows(output: &str) -> Vec<DocumentRow> {
    output
        .lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("Row: ")?;
            let rest = &rest[rest.find(' ')? + 1..];
            let rest = rest.strip_prefix("_id=")?;
            let (id, rest) = rest.split_once(", owner_package_name=")?;
            let (owner, name) = rest.split_once(", _display_name=")?;
            Some(DocumentRow {
                id: id.parse().ok()?,
                name: name.to_string(),
                owner: (owner != "NULL").then(|| owner.to_string()),
            })
        })
        .collect()
}

pub(crate) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[at] == b'%'
            && at + 2 < bytes.len()
            && let (Some(high), Some(low)) = (hex(bytes[at + 1]), hex(bytes[at + 2]))
        {
            out.push((high * 16 + low) as u8);
            at += 3;
            continue;
        }
        out.push(bytes[at]);
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Downloads {
    fn shell(&self, script: &str, input: Option<Vec<u8>>) -> Result<String, OperatorError> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return Ok(fake(script));
        }
        let output = crate::platform::android::dialog_operator::output_within_input(
            Command::new("adb")
                .arg("-s")
                .arg(&self.serial)
                .arg("shell")
                .arg(script),
            input,
            CONTENT_WITHIN,
        )
        .map_err(|err| OperatorError::new("failed", format!("adb shell content: {err}")))?;
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        if !output.status.success() || stdout.contains("Error while accessing provider") {
            return Err(OperatorError::new(
                "failed",
                format!(
                    "`content` failed on the phone: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ),
            ));
        }
        Ok(stdout)
    }

    fn query(&self, pending: bool, filter: &str) -> Result<Vec<DocumentRow>, OperatorError> {
        let uri = if pending {
            format!("{DOWNLOADS}?includePending=1")
        } else {
            DOWNLOADS.to_string()
        };
        let out = self.shell(
            &format!(
                "content query --uri {} --projection _id:owner_package_name:_display_name --where {}",
                quote(&uri),
                quote(filter)
            ),
            None,
        )?;
        Ok(parse_rows(&out))
    }
}

fn mime_of(name: &str) -> &'static str {
    match name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
    {
        Some(ext) if ext == "md" => "text/markdown",
        Some(ext) if ext == "json" => "application/json",
        Some(ext) if ext == "html" => "text/html",
        _ => "text/plain",
    }
}

impl Documents for Downloads {
    fn latest(&self) -> Result<u64, OperatorError> {
        let out = self.shell(
            &format!(
                "content query --uri {} --projection _id:owner_package_name:_display_name --sort {}",
                quote(&format!("{DOWNLOADS}?includePending=1")),
                quote("_id DESC LIMIT 1")
            ),
            None,
        )?;
        Ok(parse_rows(&out).first().map_or(0, |row| row.id))
    }

    fn named(&self, name: &str) -> Result<Vec<DocumentRow>, OperatorError> {
        self.query(true, &format!("_display_name={}", sql(name)))
    }

    fn row(&self, id: u64) -> Result<Option<DocumentRow>, OperatorError> {
        Ok(self.query(true, &format!("_id={id}"))?.into_iter().next())
    }

    fn create(&self, name: &str, text: &str) -> Result<DocumentRow, OperatorError> {
        if !self.named(name)?.is_empty() {
            return Err(OperatorError::new(
                "usage",
                format!("Downloads already holds a file named {name:?}; a picker would show two"),
            ));
        }
        // `content insert` prints no id: the row is found again by a name only
        // this insert uses, and renamed when it is published.
        let staged = staging_name(name);
        self.shell(
            &format!(
                "content insert --uri {DOWNLOADS} --bind {} --bind {} --bind is_pending:i:1",
                quote(&format!("_display_name:s:{staged}")),
                quote(&format!("mime_type:s:{}", mime_of(name)))
            ),
            None,
        )?;
        let rows = self.named(&staged)?;
        let id = match rows.as_slice() {
            [row] if row.owner.as_deref().is_none_or(|owner| owner == SHELL) => row.id,
            // Not provably this insert's row: nothing is written or removed.
            _ => {
                return Err(OperatorError::new(
                    "failed",
                    format!(
                        "the staged document {staged:?} is not one row of this session's ({} found)",
                        rows.len()
                    ),
                ));
            }
        };
        let published = self.write(id, text).and_then(|()| {
            if !self.named(name)?.is_empty() {
                return Err(OperatorError::new(
                    "failed",
                    format!("a file named {name:?} appeared in Downloads meanwhile"),
                ));
            }
            self.shell(
                &format!(
                    "content update --uri {} --bind is_pending:i:0 --bind {}",
                    quote(&format!("{DOWNLOADS}/{id}?includePending=1")),
                    quote(&format!("_display_name:s:{name}"))
                ),
                None,
            )?;
            match self.row(id)? {
                Some(row) if row.name == name => Ok(row),
                other => Err(OperatorError::new(
                    "failed",
                    format!(
                        "the published document is named {:?}, not {name:?}",
                        other.map(|row| row.name)
                    ),
                )),
            }
        });
        published.inspect_err(|_| {
            let _ = self.remove(id);
        })
    }

    fn write(&self, id: u64, text: &str) -> Result<(), OperatorError> {
        self.shell(
            &format!(
                "content write --uri {}",
                quote(&format!("{DOWNLOADS}/{id}"))
            ),
            Some(text.as_bytes().to_vec()),
        )
        .map(drop)
    }

    fn remove(&self, id: u64) -> Result<(), OperatorError> {
        self.shell(
            &format!(
                "content delete --uri {}",
                quote(&format!("{DOWNLOADS}/{id}"))
            ),
            None,
        )?;
        match self.row(id)? {
            None => Ok(()),
            Some(row) => Err(OperatorError::new(
                "failed",
                format!("{:?} is still in Downloads after its delete", row.name),
            )),
        }
    }

    fn grant(&self, id: u64) -> String {
        format!("{DOWNLOADS_GRANT}msf:{id}")
    }

    fn place(&self, grant: &str) -> Placed {
        let decoded = percent_decode(grant);
        let Some(id) = decoded.strip_prefix(DOWNLOADS_GRANT) else {
            return Placed::Elsewhere;
        };
        match id.strip_prefix("msf:") {
            Some(row) => row.parse().map_or(Placed::Elsewhere, Placed::Row),
            // A save comes back under its download id, which only the
            // downloads provider (not the shell) can map to a row.
            None if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => Placed::Opaque,
            None => Placed::Elsewhere,
        }
    }
}

/// One line of at most `max` bytes, or `None` past that.
fn read_line_bounded(mut from: impl Read, max: usize) -> Option<String> {
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    while line.len() <= max {
        match from.read(&mut byte) {
            Ok(1) if byte[0] == b'\n' => break,
            Ok(1) => line.push(byte[0]),
            _ => break,
        }
    }
    (line.len() <= max).then(|| String::from_utf8_lossy(&line).into_owned())
}

/// The `ready` line, or the `error` line's code mapped to the CLI's.
pub(crate) fn check_ready(line: &str, build: &str) -> Result<(), OperatorError> {
    // Never quote the line: whatever the phone printed stays out of logs.
    let line: Value = serde_json::from_str(line.trim()).map_err(|_| {
        OperatorError::new(code::START_FAILED, "the operator's first line is not JSON")
    })?;
    if let Some(error) = line.get("error") {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        return Err(match error.get("code").and_then(Value::as_str) {
            Some("uiautomation_busy") => OperatorError::new(
                code::BUSY,
                "another UiAutomation client holds the phone (uiautomator, a GPU probe or an \
                 instrumentation test); stop it and retry",
            ),
            Some("protocol_mismatch") => OperatorError::new(code::MISMATCH, message),
            Some(code) => OperatorError::new(code::START_FAILED, format!("{code}: {message}")),
            None => OperatorError::new(code::START_FAILED, message),
        });
    }
    let ready = line.get("ready").ok_or_else(|| {
        OperatorError::new(
            code::START_FAILED,
            "the operator's first line is neither ready nor error",
        )
    })?;
    let protocol = ready.get("protocol").and_then(Value::as_u64);
    if protocol != Some(u64::from(ANDROID_OPERATOR_PROTOCOL)) {
        return Err(OperatorError::new(
            code::MISMATCH,
            format!(
                "the operator speaks protocol {protocol:?}, this CLI {ANDROID_OPERATOR_PROTOCOL}"
            ),
        ));
    }
    let named = ready.get("build").and_then(Value::as_str).unwrap_or("");
    if named != build {
        return Err(OperatorError::new(
            code::MISMATCH,
            format!("the phone runs operator build {named}, expected {build}"),
        ));
    }
    Ok(())
}

/// The `adb shell` child and its forward.
struct Process {
    child: Child,
    stdin: Option<ChildStdin>,
    /// The adb that removes the forward.
    adb: std::path::PathBuf,
    serial: String,
    port: Option<u16>,
}

/// Ends a start without the verb mutex: shutting the socket fails a blocked
/// call at once, closing stdin ends the device process.
struct AndroidHandle {
    process: Mutex<Process>,
    stream: Mutex<Option<TcpStream>>,
}

impl Handle for AndroidHandle {
    fn exited(&self) -> Option<String> {
        let mut process = self.process.lock().unwrap_or_else(|p| p.into_inner());
        match process.child.try_wait() {
            Ok(Some(status)) => Some(status.to_string()),
            Ok(None) => None,
            Err(err) => Some(err.to_string()),
        }
    }

    fn stop(&self) {
        let started = Instant::now();
        if let Some(stream) = self.stream.lock().unwrap_or_else(|p| p.into_inner()).take() {
            let _ = stream.shutdown(Shutdown::Both);
        }
        let mut process = self.process.lock().unwrap_or_else(|p| p.into_inner());
        // Stdin EOF is the operator's signal to exit.
        process.stdin.take();
        // The forward goes while the process exits: one budget for both.
        let removing = process.port.take().map(|port| {
            let mut command = Command::new(&process.adb);
            command
                .arg("-s")
                .arg(&process.serial)
                .args(["forward", "--remove"])
                .arg(format!("tcp:{port}"));
            std::thread::spawn(move || {
                let _ = output_within(&mut command, STOP_WITHIN);
            })
        });
        let exit_by = started + EXIT_WITHIN;
        while Instant::now() < exit_by {
            if matches!(process.child.try_wait(), Ok(Some(_))) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if !matches!(process.child.try_wait(), Ok(Some(_))) {
            let _ = process.child.kill();
            let _ = process.child.wait();
        }
        if let Some(removing) = removing {
            let _ = removing.join();
        }
    }
}

impl Drop for AndroidHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

struct AndroidConnection {
    client: Client<TcpStream>,
}

impl Connection for AndroidConnection {
    fn call(&mut self, op: &str, args: Value, timeout: Duration) -> Result<Value, OperatorError> {
        self.client.call(op, args, timeout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn only_verified_api_levels_run_the_operator() {
        assert_eq!(api_unavailable(Some(31)), None);
        assert!(api_unavailable(Some(28)).unwrap().contains("below"));
        assert!(
            api_unavailable(Some(34))
                .unwrap()
                .contains("not verified on API 34")
        );
        assert!(api_unavailable(None).is_some());
    }

    #[test]
    fn the_ready_line_must_name_this_protocol_and_build() {
        let ready = r#"{"ready":{"protocol":1,"build":"k1","sdk":31,"documentsUi":"com.google.android.documentsui","touchExploration":true}}"#;
        check_ready(ready, "k1").unwrap();
        assert_eq!(check_ready(ready, "k2").unwrap_err().code, code::MISMATCH);
        let other = ready.replace("\"protocol\":1", "\"protocol\":2");
        assert_eq!(check_ready(&other, "k1").unwrap_err().code, code::MISMATCH);
        let busy = r#"{"error":{"code":"uiautomation_busy","message":"already registered"}}"#;
        let error = check_ready(busy, "k1").unwrap_err();
        assert_eq!(error.code, code::BUSY);
        assert_eq!(error.slug(), "unavailable");
        let echoed = r#"{"secret":"aaaa"#;
        let error = check_ready(echoed, "k1").unwrap_err();
        assert_eq!(error.code, code::START_FAILED);
        assert!(!error.message.contains("aaaa"), "{}", error.message);
        assert_eq!(
            read_line_bounded(&b"short\nrest"[..], 16).as_deref(),
            Some("short")
        );
        assert_eq!(read_line_bounded(&[b'x'; 64][..], 16), None);
    }

    /// The device's protocol constant is the one the CLI speaks.
    #[test]
    fn the_operator_apk_speaks_this_protocol() {
        let kotlin = include_str!(
            "../../../../../../lingxia-sdk/android/dialog-operator/src/main/kotlin/com/lingxia/dialogoperator/Protocol.kt"
        );
        let line = kotlin
            .lines()
            .find(|line| line.contains("const val PROTOCOL"))
            .expect("Protocol.kt declares PROTOCOL");
        let value: u32 = line.rsplit('=').next().unwrap().trim().parse().unwrap();
        assert_eq!(value, ANDROID_OPERATOR_PROTOCOL);
    }

    /// A wedged adb and an operator that ignores stdin EOF still stop within the budget.
    #[test]
    fn a_stop_fits_its_budget_when_adb_hangs() {
        let dir = std::env::temp_dir().join(format!("lingxia-op-stop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let adb = dir.join("adb");
        std::fs::write(&adb, "#!/bin/sh\nexec sleep 30\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mut child = Command::new("sh")
            .args(["-c", "trap '' HUP; exec sleep 30"])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let handle = AndroidHandle {
            process: Mutex::new(Process {
                stdin: child.stdin.take(),
                child,
                adb: adb.clone(),
                serial: "SERIAL".into(),
                port: Some(5555),
            }),
            stream: Mutex::new(None),
        };
        let started = Instant::now();
        handle.stop();
        let took = started.elapsed();
        assert!(took < STOP_WITHIN + Duration::from_millis(500), "{took:?}");
        assert!(handle.exited().is_some());
        // A second stop has nothing left to do.
        let again = Instant::now();
        handle.stop();
        assert!(again.elapsed() < Duration::from_millis(100));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn content_rows_parse_with_names_that_hold_separators() {
        let out = "Row: 0 _id=1000001080, owner_package_name=NULL, _display_name=a, b=c.md\n\
                   Row: 1 _id=7, owner_package_name=com.x, _display_name=灵霞.md\nNo result found.\n";
        let rows = parse_rows(out);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "a, b=c.md");
        assert_eq!(rows[0].owner, None);
        assert_eq!(rows[1].owner.as_deref(), Some("com.x"));
        assert_eq!(quote("it's"), "'it'\\''s'");
        let downloads = Downloads {
            serial: "S".into(),
            fake: None,
        };
        let grant = downloads.grant(1000001080);
        assert_eq!(downloads.place(&grant), Placed::Row(1000001080));
        let base = "content://com.android.providers.downloads.documents/document/";
        assert_eq!(downloads.place(&format!("{base}msf%3A42")), Placed::Row(42));
        assert_eq!(downloads.place(&format!("{base}51")), Placed::Opaque);
        assert_eq!(
            downloads.place(&format!("{base}raw%3A%2Fx")),
            Placed::Elsewhere
        );
        assert_eq!(
            downloads.place("content://com.android.externalstorage.documents/document/primary%3AA"),
            Placed::Elsewhere
        );
    }

    /// A phone whose Downloads answers every query for the staged name with `rows`.
    fn phone(rows: &'static str) -> (Downloads, Arc<Mutex<Vec<String>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&log);
        let downloads = Downloads {
            serial: "S".into(),
            fake: Some(Box::new(move |script: &str| {
                seen.lock().unwrap().push(script.to_string());
                if script.starts_with("content query") && script.contains("lxop-") {
                    rows.to_string()
                } else if script.starts_with("content query") && script.contains("_id=") {
                    "Row: 0 _id=9, owner_package_name=NULL, _display_name=note.md\n".into()
                } else {
                    "No result found.\n".into()
                }
            })),
        };
        (downloads, log)
    }

    #[test]
    fn a_fixture_is_created_only_on_the_row_this_insert_staged() {
        let wrote = |log: &Mutex<Vec<String>>| {
            log.lock().unwrap().iter().any(|cmd| {
                cmd.starts_with("content write")
                    || cmd.starts_with("content delete")
                    || cmd.starts_with("content update")
            })
        };
        // Another app's pending row under the staged name, or two rows: never touched.
        for rows in [
            "Row: 0 _id=5, owner_package_name=com.other, _display_name=x\n",
            "Row: 0 _id=5, owner_package_name=NULL, _display_name=x\nRow: 1 _id=6, owner_package_name=NULL, _display_name=x\n",
            "No result found.\n",
        ] {
            let (downloads, log) = phone(rows);
            assert!(downloads.create("note.md", "x").is_err());
            assert!(!wrote(&log), "{rows}: {:?}", log.lock().unwrap());
        }
        let (downloads, log) = phone("Row: 0 _id=9, owner_package_name=NULL, _display_name=x\n");
        let row = downloads.create("note.md", "x").unwrap();
        assert_eq!(row.id, 9);
        let log = log.lock().unwrap();
        let insert = log
            .iter()
            .find(|cmd| cmd.starts_with("content insert"))
            .unwrap();
        assert!(
            insert.contains("_display_name:s:lxop-") && insert.contains(".md'"),
            "{insert}"
        );
        let publish = log
            .iter()
            .find(|cmd| cmd.starts_with("content update"))
            .unwrap();
        assert!(
            publish.contains("/9?includePending=1") && publish.contains("_display_name:s:note.md"),
            "{publish}"
        );
        assert_ne!(staging_name("a.md"), staging_name("a.md"));
    }
}
