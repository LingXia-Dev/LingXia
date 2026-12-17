//! The Android backend: an `app_process` running UiAutomation, started over
//! `adb shell` with its secret on stdin, reached through `adb forward` to an
//! abstract socket.

use super::frame::{self, Client};
use super::{Backend, Connection, Handle, OperatorError, Preparation, Started};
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
}

impl AndroidBackend {
    /// Starts preparing the artifact at once, so the first verb finds it built.
    pub(crate) fn new(serial: Option<String>, package: String) -> Self {
        let artifact = ArtifactSource::new();
        if serial.is_some() {
            artifact.prepare();
        }
        Self {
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
}
