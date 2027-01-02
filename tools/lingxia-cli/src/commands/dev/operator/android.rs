//! The Android backend: an `app_process` running UiAutomation, started over
//! `adb shell` with its secret on stdin, reached through `adb forward` to an
//! abstract socket.

use super::frame::{self, Client};
use super::{
    Backend, Baseline, Connection, DocumentRow, Documents, Handle, Miss, OperatorError, Pickers,
    Placed, Preparation, RouteStep, Started,
};
use crate::platform::android::dialog_operator::{
    self as artifact, ArtifactSource, ArtifactState, MAIN_CLASS, output_within,
};
use lingxia_control_protocol::methods::session::operator::code;
use lingxia_control_protocol::system_dialog::{
    ANDROID_MIN_API, ANDROID_OPERATOR_PROTOCOL, ANDROID_VERIFIED_API,
};
use serde_json::{Value, json};
use std::collections::HashSet;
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
    pickers: AndroidPickers,
}

impl AndroidBackend {
    /// Starts preparing the artifact at once, so the first verb finds it built.
    pub(crate) fn new(serial: Option<String>, package: String) -> Self {
        let artifact = ArtifactSource::new();
        if serial.is_some() {
            artifact.prepare();
        }
        Self {
            documents: serial.as_ref().map(|_| Downloads::for_app(package.clone())),
            serial,
            package,
            artifact,
            api: OnceLock::new(),
            usb: OnceLock::new(),
            pickers: AndroidPickers::default(),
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

    fn pickers(&self) -> Option<&dyn Pickers> {
        Some(&self.pickers)
    }

    fn attach(&self, operator: std::sync::Weak<super::DialogOperator>) {
        if let Some(documents) = &self.documents {
            documents.link(Arc::new(move |op, args| {
                let operator = operator.upgrade().ok_or_else(|| {
                    OperatorError::new(code::UNAVAILABLE, "the dev session is stopping")
                })?;
                operator.document_call(op, args)
            }));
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
        let labels = check_ready(&line, &built.build)?;
        *self
            .pickers
            .labels
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = labels;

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

/// The authority DocumentsUI hands out for a MediaStore download.
const DOWNLOADS_GRANT: &str = "content://com.android.providers.downloads.documents/document/";
/// The owner MediaStore records for a row the shell user inserts.
const SHELL: &str = "com.android.shell";

/// Sends one `document.*` op to the operator process.
pub(crate) type DocumentLink =
    Arc<dyn Fn(&str, Value) -> Result<Value, OperatorError> + Send + Sync>;

/// The phone's MediaStore Downloads, served by the operator process as the shell user: it
/// stages, publishes and removes rows; this side checks what it reports.
#[derive(Default)]
pub(crate) struct Downloads {
    link: OnceLock<DocumentLink>,
    /// The app under test: a late save it owns is the one row not of the shell's the operator
    /// may remove.
    app: String,
    /// Rows this session created, kept across operator restarts: the shell rows `remove` may take.
    made: Mutex<HashSet<u64>>,
}

/// The most of a body one frame carries, as escaped in JSON: a frame to the phone is 64 KiB.
const PIECE: usize = 32 * 1024;

/// `text` in pieces that each stay within `PIECE` once escaped; an empty text is one piece.
fn pieces(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut size) = (0, 0);
    for (at, c) in text.char_indices() {
        let escaped = match c {
            '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
            c if (c as u32) < 0x20 => 6,
            c => c.len_utf8(),
        };
        if size + escaped > PIECE {
            out.push(&text[start..at]);
            (start, size) = (at, 0);
        }
        size += escaped;
    }
    out.push(&text[start..]);
    out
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

/// A row as the operator reports it.
fn parse_row(row: &Value) -> Result<DocumentRow, OperatorError> {
    let bad = || OperatorError::new("failed", format!("the operator reported a row as {row}"));
    Ok(DocumentRow {
        id: row.get("id").and_then(Value::as_u64).ok_or_else(bad)?,
        name: row
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(bad)?
            .to_string(),
        owner: row.get("owner").and_then(Value::as_str).map(str::to_string),
    })
}

impl Downloads {
    pub(crate) fn link(&self, link: DocumentLink) {
        let _ = self.link.set(link);
    }

    fn call(&self, op: &str, args: Value) -> Result<Value, OperatorError> {
        let link = self.link.get().ok_or_else(|| {
            OperatorError::new(code::UNAVAILABLE, "the dialog operator is not attached")
        })?;
        link(op, args)
    }

    pub(crate) fn for_app(app: String) -> Self {
        Self {
            app,
            ..Self::default()
        }
    }

    /// Appends `rest` to row `id`, piece by piece.
    fn append(&self, id: u64, rest: &[&str]) -> Result<(), OperatorError> {
        for piece in rest {
            self.call(
                "document.write",
                json!({ "id": id, "text": piece, "append": true }),
            )?;
        }
        Ok(())
    }

    fn rows(&self, args: Value) -> Result<Vec<DocumentRow>, OperatorError> {
        let answer = self.call("document.rows", args)?;
        answer
            .get("rows")
            .and_then(Value::as_array)
            .ok_or_else(|| OperatorError::new("failed", "the operator answered no rows"))?
            .iter()
            .map(parse_row)
            .collect()
    }
}

impl Documents for Downloads {
    fn baseline(&self) -> Result<Baseline, OperatorError> {
        let newest = self.rows(json!({ "newest": true }))?;
        Ok(Baseline::Below(newest.first().map_or(0, |row| row.id)))
    }

    fn named(&self, name: &str) -> Result<Vec<DocumentRow>, OperatorError> {
        let rows = self.rows(json!({ "name": name }))?;
        // Only rows of that name are believed.
        Ok(rows.into_iter().filter(|row| row.name == name).collect())
    }

    fn row(&self, id: u64) -> Result<Option<DocumentRow>, OperatorError> {
        Ok(self
            .rows(json!({ "id": id }))?
            .into_iter()
            .find(|row| row.id == id))
    }

    fn create(&self, name: &str, text: &str) -> Result<DocumentRow, OperatorError> {
        let pieces = pieces(text);
        let whole = pieces.len() == 1;
        let staged = parse_row(&self.call(
            "document.create",
            json!({ "name": name, "text": pieces[0], "publish": whole }),
        )?)?;
        self.made
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(staged.id);
        // A longer body stays pending under its staging name until its last piece is in.
        let row = if whole {
            staged
        } else {
            let published = self.append(staged.id, &pieces[1..]).and_then(|()| {
                parse_row(&self.call("document.publish", json!({ "id": staged.id, "name": name }))?)
            });
            match published {
                Ok(row) if row.id == staged.id => row,
                Ok(row) => {
                    return Err(OperatorError::new(
                        "failed",
                        format!(
                            "the operator published row {} for row {}",
                            row.id, staged.id
                        ),
                    ));
                }
                Err(error) => {
                    let _ = self.remove(staged.id);
                    return Err(error);
                }
            }
        };
        // The operator published it; this side still refuses a row that is not that publish.
        if row.name != name || row.owner.as_deref().is_some_and(|owner| owner != SHELL) {
            return Err(OperatorError::new(
                "failed",
                format!(
                    "the operator made {:?} owned by {:?}, not {name:?} of the shell; it was left",
                    row.name, row.owner
                ),
            ));
        }
        Ok(row)
    }

    fn write(&self, id: u64, text: &str) -> Result<(), OperatorError> {
        let pieces = pieces(text);
        self.call(
            "document.write",
            json!({ "id": id, "text": pieces[0], "append": false }),
        )?;
        self.append(id, &pieces[1..])
    }

    fn remove(&self, id: u64) -> Result<(), OperatorError> {
        let made: Vec<u64> = {
            let made = self
                .made
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            made.contains(&id).then_some(id).into_iter().collect()
        };
        self.call(
            "document.remove",
            json!({ "id": id, "app": self.app, "made": made }),
        )?;
        self.made
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&id);
        Ok(())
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

/// The picker's words in the phone's language, as the operator read them from
/// DocumentsUI and the downloads provider; English when it could not.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Labels {
    pub show_roots: String,
    pub downloads: String,
}

impl Default for Labels {
    fn default() -> Self {
        Self {
            show_roots: "Show roots".into(),
            downloads: "Downloads".into(),
        }
    }
}

/// DocumentsUI's controls: AOSP ids, and the list titled by file name.
#[derive(Default)]
pub(crate) struct AndroidPickers {
    /// Set by each start, from that operator's `ready` line.
    pub labels: Mutex<Labels>,
}

fn text_field<'a>(node: &'a Value, name: &str) -> Option<&'a str> {
    node.get(name).and_then(Value::as_str)
}

impl Pickers for AndroidPickers {
    fn save_button(&self, snapshot: &Value) -> Option<String> {
        super::present::find(&snapshot["nodes"], &|node| {
            text_field(node, "role") == Some("button")
                && (text_field(node, "id") == Some("android:id/button1")
                    || text_field(node, "text")
                        .is_some_and(|text| text.eq_ignore_ascii_case("save")))
        })
        .map(super::present::reference)
    }

    // The list shows titles, not document ids: the fixture is told apart by
    // being the one row of its name in Downloads, the folder this opens.
    fn open_route(&self, name: &str) -> Vec<RouteStep> {
        let name = name.to_string();
        let Labels {
            show_roots,
            downloads,
        } = self
            .labels
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let shown = downloads.clone();
        vec![
            RouteStep {
                step: "navigate",
                locate: Box::new(move |snapshot| {
                    super::present::find(&snapshot["nodes"], &|node| {
                        text_field(node, "label") == Some(show_roots.as_str())
                    })
                    .map(super::present::reference)
                    .ok_or_else(|| Miss::absent("failed", "the picker has no roots button"))
                }),
                closes: false,
            },
            RouteStep {
                step: "navigate",
                locate: Box::new(move |snapshot| {
                    let roots = super::present::find_all(&snapshot["nodes"], &|node| {
                        text_field(node, "text") == Some(downloads.as_str())
                            && text_field(node, "id") == Some("android:id/title")
                    });
                    match roots.as_slice() {
                        [downloads] => Ok(super::present::reference(downloads)),
                        [] => Err(Miss::absent(
                            "failed",
                            "the roots list shows no Downloads root",
                        )),
                        many => Err(Miss::wrong(format!(
                            "the roots list shows {} Downloads roots",
                            many.len()
                        ))),
                    }
                }),
                closes: false,
            },
            RouteStep {
                step: "choose",
                locate: Box::new(move |snapshot| {
                    let folder = super::present::find(&snapshot["nodes"], &|node| {
                        text_field(node, "id").is_some_and(|id| id.ends_with(":id/breadcrumb_text"))
                    })
                    .and_then(|node| text_field(node, "text"))
                    // Android 10 has no breadcrumb at a root: the toolbar's title, without an id.
                    .or_else(|| {
                        super::present::find(&snapshot["nodes"], &|node| {
                            text_field(node, "id").is_none_or(str::is_empty)
                                && text_field(node, "text") == Some(shown.as_str())
                        })
                        .map(|_| shown.as_str())
                    });
                    if folder != Some(shown.as_str()) {
                        return Err(Miss::wrong(format!(
                            "the picker shows {folder:?}, not {shown:?}"
                        )));
                    }
                    let titled = super::present::find_all(&snapshot["nodes"], &|node| {
                        text_field(node, "text") == Some(name.as_str())
                            && text_field(node, "id") == Some("android:id/title")
                    });
                    match titled.as_slice() {
                        [pick] => Ok(super::present::reference(pick)),
                        rows => Err(Miss {
                            error: OperatorError::new(
                                "not_found",
                                format!("Downloads lists {} rows titled {name:?}", rows.len()),
                            ),
                            retry: false,
                        }),
                    }
                }),
                closes: true,
            },
        ]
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

/// The `ready` line's picker labels, or the `error` line's code mapped to the CLI's.
pub(crate) fn check_ready(line: &str, build: &str) -> Result<Labels, OperatorError> {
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
    let label = |key: &str, english: &str| {
        ready
            .pointer(&format!("/labels/{key}"))
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .unwrap_or(english)
            .to_string()
    };
    Ok(Labels {
        show_roots: label("showRoots", "Show roots"),
        downloads: label("downloads", "Downloads"),
    })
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
        assert_eq!(api_unavailable(Some(34)), None);
        assert!(
            api_unavailable(Some(33))
                .unwrap()
                .contains("not verified on API 33")
        );
        assert!(api_unavailable(None).is_some());
    }

    #[test]
    fn the_ready_line_must_name_this_protocol_and_build() {
        let ready = r#"{"ready":{"protocol":1,"build":"k1","sdk":31,"documentsUi":"com.google.android.documentsui","touchExploration":true}}"#;
        assert_eq!(check_ready(ready, "k1").unwrap(), Labels::default());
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

    /// A wedged adb and an operator that ignores stdin EOF still stop within the budget. Unix
    /// only: both are shell scripts.
    #[cfg(unix)]
    #[test]
    fn a_stop_fits_its_budget_when_adb_hangs() {
        let dir = std::env::temp_dir().join(format!("lingxia-op-stop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let adb = dir.join("adb");
        std::fs::write(&adb, "#!/bin/sh\nexec sleep 30\n").unwrap();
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
    fn grants_place_rows_by_their_media_id() {
        let downloads = Downloads::default();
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

    /// Each op the operator was asked, with its arguments.
    type OpLog = Arc<Mutex<Vec<(String, Value)>>>;

    /// Downloads over an operator that answers each op with `answer(op, args)`.
    fn served(
        answer: impl Fn(&str, &Value) -> Result<Value, OperatorError> + Send + Sync + 'static,
    ) -> (Downloads, OpLog) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&log);
        let downloads = Downloads::for_app("com.example.app".into());
        downloads.link(Arc::new(move |op: &str, args: Value| {
            let reply = answer(op, &args);
            seen.lock().unwrap().push((op.to_string(), args));
            reply
        }));
        (downloads, log)
    }

    #[test]
    fn documents_are_frames_to_the_operator_and_its_rows_are_checked() {
        let row = |id: u64, name: &str, owner: Option<&str>| json!({ "id": id, "name": name, "owner": owner });
        let (downloads, log) = served(move |op, args| {
            Ok(match op {
                "document.rows" if args.get("newest").is_some() => {
                    json!({ "rows": [row(41, "x.md", None)] })
                }
                // A provider match is not trusted beyond its name.
                "document.rows" if args.get("name").is_some() => {
                    json!({ "rows": [row(9, "note.md", Some(SHELL)), row(10, "Note.md", None)] })
                }
                "document.rows" => json!({ "rows": [row(9, "note.md", Some(SHELL))] }),
                "document.create" => row(9, args["name"].as_str().unwrap(), Some(SHELL)),
                _ => json!({}),
            })
        });
        assert!(downloads.baseline().unwrap().is_new(42));
        assert!(!downloads.baseline().unwrap().is_new(41));
        assert_eq!(downloads.named("note.md").unwrap().len(), 1);
        assert_eq!(downloads.row(9).unwrap().unwrap().name, "note.md");
        assert!(downloads.row(8).unwrap().is_none());
        assert_eq!(downloads.create("note.md", "# x").unwrap().id, 9);
        downloads.write(9, "y").unwrap();
        downloads.remove(9).unwrap();
        // A row this session did not make, or no longer holds, is never named as made.
        downloads.remove(9).unwrap();
        downloads.remove(77).unwrap();
        let log = log.lock().unwrap();
        for at in [log.len() - 2, log.len() - 1] {
            assert_eq!(log[at].1["made"], json!([]), "{:?}", log[at]);
        }
        let log = &log[..log.len() - 2];
        assert_eq!(
            log.iter().skip(5).cloned().collect::<Vec<_>>(),
            [
                (
                    "document.create".to_string(),
                    json!({ "name": "note.md", "text": "# x", "publish": true })
                ),
                (
                    "document.write".to_string(),
                    json!({ "id": 9, "text": "y", "append": false })
                ),
                (
                    "document.remove".to_string(),
                    json!({ "id": 9, "app": "com.example.app", "made": [9] })
                ),
            ]
        );

        // A publish under another name or owner is refused, and nothing is removed for it.
        for made in [
            row(5, "note (1).md", Some(SHELL)),
            row(5, "note.md", Some("com.other")),
        ] {
            let (downloads, log) = served(move |_, _| Ok(made.clone()));
            assert_eq!(downloads.create("note.md", "x").unwrap_err().code, "failed");
            assert_eq!(log.lock().unwrap().len(), 1, "no remove follows");
        }
        // A malformed row is an error, never a guess.
        let (downloads, _) = served(|_, _| Ok(json!({ "rows": [{ "id": "9", "name": "a" }] })));
        assert_eq!(downloads.named("a").unwrap_err().code, "failed");
        // Not attached: unavailable, not a panic.
        assert_eq!(
            Downloads::default().baseline().unwrap_err().code,
            code::UNAVAILABLE
        );
    }

    #[test]
    fn a_fixture_of_the_largest_body_goes_in_frames_the_phone_accepts() {
        use lingxia_control_protocol::presentation::MAX_DOCUMENT_BYTES;
        // Quotes and control bytes escape to more than they weigh; CJK is three bytes a char.
        let unit = "\"\\\u{1}\n夹具 ok ";
        let mut text = unit.repeat(MAX_DOCUMENT_BYTES / unit.len());
        while text.len() < MAX_DOCUMENT_BYTES {
            text.push('x');
        }
        let row = |id: u64, name: &str| json!({ "id": id, "name": name, "owner": SHELL });
        let operator = move |op: &str, args: &Value| match op {
            "document.create" if args["publish"] == true => {
                Ok(row(9, args["name"].as_str().unwrap()))
            }
            "document.create" => Ok(row(9, "lxop-0123.md")),
            "document.publish" => Ok(row(9, args["name"].as_str().unwrap())),
            _ => Ok(json!({})),
        };
        let (downloads, log) = served(operator);
        assert_eq!(downloads.create("big.md", &text).unwrap().name, "big.md");
        downloads.write(9, &text).unwrap();
        let log = log.lock().unwrap();
        for (op, args) in log.iter() {
            let frame = serde_json::to_vec(&json!({ "op": op, "args": args })).unwrap();
            assert!(
                frame.len() <= PIECE + 128,
                "{op} frame of {} bytes",
                frame.len()
            );
        }
        let body = |frames: &[(String, Value)]| -> String {
            frames
                .iter()
                .filter_map(|(_, args)| args["text"].as_str())
                .collect()
        };
        let ops = |frames: &[(String, Value)]| -> Vec<(String, Value)> {
            frames
                .iter()
                .map(|(op, args)| (op.clone(), args.get("append").cloned().unwrap_or_default()))
                .collect()
        };
        let rewrite = log
            .iter()
            .position(|(op, args)| op == "document.write" && args["append"] == false)
            .unwrap();
        let (created, written) = log.split_at(rewrite);
        let pieces = created.len() - 2;
        assert!(pieces > 32, "{pieces} pieces");
        // Staged pending, appended to, then published: no reader sees a part of it.
        assert_eq!(created[0].1["publish"], false);
        let mut wanted = vec![("document.create".to_string(), Value::Null)];
        wanted.extend((0..pieces).map(|_| ("document.write".to_string(), json!(true))));
        wanted.push(("document.publish".to_string(), Value::Null));
        assert_eq!(ops(created), wanted);
        assert_eq!(body(created), text);
        assert!(written[1..].iter().all(|(_, args)| args["append"] == true));
        assert_eq!(body(written), text);
        // A body that fits one frame is published at once.
        drop(log);
        let (downloads, log) = served(operator);
        downloads.create("small.md", "x").unwrap();
        assert_eq!(log.lock().unwrap()[0].1["publish"], true);

        // A piece that does not land takes the staged row with it, never published.
        let (downloads, log) = served(move |op, args| match op {
            "document.write" => Err(OperatorError::new("failed", "disk full")),
            other => operator(other, args),
        });
        assert_eq!(
            downloads.create("big.md", &text).unwrap_err().message,
            "disk full"
        );
        let log = log.lock().unwrap();
        assert_eq!(
            log.iter().map(|(op, _)| op.as_str()).collect::<Vec<_>>(),
            ["document.create", "document.write", "document.remove"]
        );
    }

    #[test]
    fn a_picker_in_another_language_is_driven_by_its_own_words() {
        let ready = r#"{"ready":{"protocol":1,"build":"k1","sdk":34,"documentsUi":"com.android.documentsui","touchExploration":false,"labels":{"showRoots":"显示根目录","downloads":"下载"}}}"#;
        let pickers = AndroidPickers::default();
        *pickers.labels.lock().unwrap() = check_ready(ready, "k1").unwrap();
        let route = pickers.open_route("a.md");
        let title = |r: &str, text: &str| json!({ "ref": r, "role": "text", "text": text, "id": "android:id/title" });

        let recent = json!({ "nodes": [{ "ref": "b1", "role": "button", "label": "显示根目录" }] });
        assert_eq!((route[0].locate)(&recent).ok().as_deref(), Some("b1"));
        let roots = json!({ "nodes": [title("r1", "最近"), title("r2", "下载"), title("r3", "Downloads")] });
        assert_eq!((route[1].locate)(&roots).ok().as_deref(), Some("r2"));

        let crumb = |folder: &str| json!({ "ref": "c1", "role": "text", "text": folder, "id": "com.android.documentsui:id/breadcrumb_text" });
        let downloads = json!({ "nodes": [crumb("下载"), title("f1", "a.md")] });
        assert_eq!((route[2].locate)(&downloads).ok().as_deref(), Some("f1"));
        let titled = json!({ "nodes": [json!({ "ref": "t1", "role": "text", "text": "下载" }), title("f1", "a.md")] });
        assert_eq!((route[2].locate)(&titled).ok().as_deref(), Some("f1"));
        // Recent lists the name too: not chosen there, and not retried into a wrong pick.
        let elsewhere = json!({ "nodes": [crumb("最近"), title("f1", "a.md")] });
        assert!(!(route[2].locate)(&elsewhere).err().unwrap().retry);
    }
}
