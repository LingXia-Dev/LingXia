//! The iOS backend: an XCUITest runner started by `xcodebuild`, listening on
//! the phone's loopback only and reached over the cable. It serves the app's
//! permission prompts: read them, and press the button a client names.

mod keys;
mod prompt;
mod usbmux;

use super::frame::{self, Client};
use super::{ACT_TIMEOUT, Backend, Connection, Handle, OperatorError, Preparation, Started};
use crate::platform::apple::devicectl::DeviceCtl;
use crate::platform::ios::dialog_operator::{self as artifact, Groups, Runner};
use keys::StartKey;
use lingxia_control_protocol::methods::session::operator::code;
use lingxia_control_protocol::system_dialog::{DialogClass, DialogInfo};
use prompt::{Alert, AppTexts, Entry, Reading, Seen};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::net::Shutdown;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Installing and starting the runner takes 13 to 20 s.
const START_WAIT: Duration = Duration::from_secs(60);
/// After its connection closes the runner ends its test, and `xcodebuild` with it.
const EXIT_WITHIN: Duration = Duration::from_millis(1500);
const TAIL: usize = 60;
const SPRINGBOARD: &str = "com.apple.springboard";

#[derive(Clone)]
enum Artifact {
    Idle,
    Building,
    Ready(Runner),
    /// Reported to a verb already: the next one builds again.
    Failed(String, bool),
}

pub(crate) struct IosBackend {
    /// The bundle as built, whose usage texts the phone shows.
    app: Option<PathBuf>,
    bundle_id: String,
    device: Option<String>,
    /// The team that signed the app; else the one iOS signing resolves to.
    team: Option<String>,
    udid: OnceLock<String>,
    texts: OnceLock<Arc<AppTexts>>,
    artifact: Arc<Mutex<Artifact>>,
    groups: Arc<Groups>,
}

impl IosBackend {
    pub(crate) fn new(
        app: Option<PathBuf>,
        bundle_id: String,
        device: Option<String>,
        team: Option<String>,
    ) -> Self {
        Self {
            app,
            bundle_id,
            device,
            team,
            udid: OnceLock::new(),
            texts: OnceLock::new(),
            artifact: Arc::new(Mutex::new(Artifact::Idle)),
            groups: Arc::default(),
        }
    }

    /// The hardware id `usbmuxd` and `xcodebuild` know the phone by.
    fn udid(&self) -> Option<String> {
        if let Some(udid) = self.udid.get() {
            return Some(udid.clone());
        }
        let device = match &self.device {
            Some(device) => DeviceCtl::get_device(device).ok()?,
            None => DeviceCtl::list_devices()
                .ok()?
                .into_iter()
                .find(|device| device.is_available())?,
        };
        let udid = device.udid()?.to_string();
        Some(self.udid.get_or_init(|| udid).clone())
    }

    fn texts(&self) -> anyhow::Result<Arc<AppTexts>> {
        if let Some(texts) = self.texts.get() {
            return Ok(texts.clone());
        }
        // The installed app may be another build's; its own id must match at least.
        let app = self.app.as_ref().filter(|app| {
            self.team.is_some()
                || crate::platform::ios::read_bundle_id(app).is_ok_and(|id| id == self.bundle_id)
        });
        let app = app.ok_or_else(|| {
            anyhow::anyhow!(
                "no iOS build of {} here to read its usage texts from; run \
                 `lingxia build --platform ios` once",
                self.bundle_id
            )
        })?;
        let texts = Arc::new(AppTexts::of_bundle(app)?);
        Ok(self.texts.get_or_init(|| texts).clone())
    }

    fn artifact(&self) -> std::sync::MutexGuard<'_, Artifact> {
        self.artifact.lock().unwrap_or_else(|p| p.into_inner())
    }
}

fn failed(message: impl std::fmt::Display) -> OperatorError {
    OperatorError::new(code::START_FAILED, format!("{message:#}"))
}

impl Backend for IosBackend {
    fn name(&self) -> &'static str {
        "xcuitest"
    }

    fn platform(&self) -> &'static str {
        "ios"
    }

    fn device(&self) -> Option<String> {
        self.udid()
    }

    fn build(&self) -> Option<String> {
        match &*self.artifact() {
            Artifact::Ready(runner) => Some(runner.build[..12].to_string()),
            _ => None,
        }
    }

    fn unavailable(&self) -> Option<String> {
        let Some(udid) = self.udid() else {
            return Some("the iPhone is not connected".into());
        };
        match usbmux::attached(&udid) {
            Ok(true) => None,
            Ok(false) => Some("the iPhone is not on USB; the operator needs the cable".into()),
            Err(err) => Some(format!("{err:#}")),
        }
    }

    fn prepare(&self) {
        let Some(udid) = self.udid() else {
            return;
        };
        let team = self.team.clone();
        let mut state = self.artifact();
        match &mut *state {
            Artifact::Idle | Artifact::Failed(_, true) => {}
            Artifact::Failed(_, reported) => {
                *reported = true;
                return;
            }
            Artifact::Building | Artifact::Ready(_) => return,
        }
        *state = Artifact::Building;
        drop(state);
        let (artifact, groups) = (self.artifact.clone(), self.groups.clone());
        let build = move || {
            let team = team.map_or_else(crate::resolver::ios_team, Ok);
            let built = match team.and_then(|team| artifact::prepare(&team, &udid, &groups)) {
                Ok(runner) => Artifact::Ready(runner),
                Err(err) => Artifact::Failed(
                    format!("building the dialog operator failed: {err:#}"),
                    false,
                ),
            };
            *artifact.lock().unwrap_or_else(|p| p.into_inner()) = built;
        };
        let thread = std::thread::spawn(build);
        // A cached runner is ready within a second; a build is not waited for.
        let deadline = Instant::now() + Duration::from_secs(2);
        while !thread.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn start_wait(&self) -> Duration {
        START_WAIT
    }

    /// Its prompts have no booked or shown answer.
    fn serves_runs(&self) -> bool {
        false
    }

    fn shutdown(&self) {
        self.groups.kill_all();
    }

    fn preparation(&self) -> Preparation {
        match &*self.artifact() {
            Artifact::Idle | Artifact::Ready(_) => Preparation::Ready,
            Artifact::Building => Preparation::Building,
            Artifact::Failed(message, _) => Preparation::Failed(message.clone()),
        }
    }

    fn start(&self, secret: &[u8; 32], deadline: Instant) -> Result<Started, OperatorError> {
        let Artifact::Ready(runner) = self.artifact().clone() else {
            return Err(OperatorError::new(
                code::UNAVAILABLE,
                "the operator is not built yet",
            ));
        };
        let udid = self
            .udid()
            .ok_or_else(|| failed("the iPhone is not connected"))?;
        let texts = self.texts().map_err(failed)?;
        // In the dynamic range; a port already taken fails the start.
        let key = Arc::new(StartKey::new(
            *secret,
            rand::RngExt::random_range(&mut rand::rng(), 49152..=65535),
        ));
        let work = tempfile::Builder::new()
            .prefix("lingxia-dialog-operator-")
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir()
            .map_err(failed)?;
        let mut child = self
            .groups
            .spawn(
                Command::new("xcodebuild")
                    .arg("test-without-building")
                    .arg("-xctestrun")
                    .arg(&runner.xctestrun)
                    .args(["-destination", &format!("id={udid}")])
                    .arg("-derivedDataPath")
                    .arg(work.path().join("data"))
                    .arg("-resultBundlePath")
                    .arg(work.path().join("run.xcresult"))
                    .args(["-collect-test-diagnostics", "never"])
                    .env("TEST_RUNNER_LX_OPERATOR_KEY", frame::hex(&key.public()))
                    .env("TEST_RUNNER_LX_OPERATOR_NONCE", &key.nonce)
                    .env("TEST_RUNNER_LX_OPERATOR_PORT", key.port.to_string())
                    .env("TEST_RUNNER_LX_OPERATOR_APP", &self.bundle_id)
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped()),
            )
            .map_err(failed)?;
        let output = Arc::new(Output::default());
        output.follow(child.stdout.take().expect("piped"), &key);
        output.follow(child.stderr.take().expect("piped"), &key);
        // From here a failed start ends the process: the handle does on drop.
        let handle = Arc::new(IosHandle {
            process: Mutex::new(Some((child, work))),
            output: output.clone(),
            stream: Mutex::new(None),
            groups: self.groups.clone(),
        });
        let peer = loop {
            match output.peer(Duration::from_millis(200)) {
                Ok(Some(peer)) => break peer,
                Ok(None) => {}
                Err(why) => return Err(failed(why)),
            }
            if handle.exited().is_some() {
                return Err(failed(start_failure(&output.tail())));
            }
            if Instant::now() >= deadline {
                return Err(OperatorError::new("timeout", start_failure(&output.tail())));
            }
        };
        let frames = key
            .frame_key(peer, &runner.build)
            .ok_or_else(|| failed("the operator sent a key that gives no secret"))?;
        let stream = usbmux::connect(&udid, key.port).map_err(failed)?;
        *handle.stream.lock().unwrap_or_else(|p| p.into_inner()) = stream.try_clone().ok();
        let client = Client::handshake(stream, frames).map_err(|err| failed(err.message))?;
        if client.build != runner.build {
            return Err(OperatorError::new(
                code::MISMATCH,
                "the operator on the iPhone is another build",
            ));
        }
        output.peer(Duration::ZERO).map_err(failed)?;
        Ok(Started {
            connection: Box::new(Prompts {
                runner: client,
                texts,
                latest: None,
                seen: None,
                generation: 0,
                snapshots: 0,
            }),
            handle,
        })
    }
}

/// What `xcodebuild` printed: the ready line, and the end of the rest for a failure report.
#[derive(Default)]
struct Output {
    state: Mutex<Printed>,
    changed: Condvar,
}

#[derive(Default)]
struct Printed {
    peer: Option<[u8; 32]>,
    /// Two different keys were printed for one start.
    conflict: bool,
    tail: VecDeque<String>,
}

impl Output {
    fn follow(self: &Arc<Self>, stream: impl Read + Send + 'static, key: &Arc<StartKey>) {
        let (output, key) = (self.clone(), key.clone());
        std::thread::spawn(move || {
            let mut lines = BufReader::new(stream);
            let mut line = Vec::new();
            while lines
                .read_until(b'\n', &mut line)
                .is_ok_and(|read| read > 0)
            {
                output.line(&key, &String::from_utf8_lossy(&line));
                line.clear();
            }
        });
    }

    fn line(&self, key: &StartKey, line: &str) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(peer) = key.ready_line(line) {
            state.conflict |= state.peer.is_some_and(|first| first != peer);
            state.peer.get_or_insert(peer);
            self.changed.notify_all();
        }
        if state.tail.len() == TAIL {
            state.tail.pop_front();
        }
        state.tail.push_back(line.trim_end().to_string());
    }

    fn peer(&self, wait: Duration) -> Result<Option<[u8; 32]>, &'static str> {
        let state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        let state = self
            .changed
            .wait_timeout_while(state, wait, |state| state.peer.is_none())
            .unwrap_or_else(|p| p.into_inner())
            .0;
        if state.conflict {
            return Err("two operators answered one start");
        }
        Ok(state.peer)
    }

    fn tail(&self) -> String {
        let state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        state.tail.iter().cloned().collect::<Vec<_>>().join("\n")
    }
}

/// Why the runner did not start: the setting to change when `xcodebuild` names one.
fn start_failure(output: &str) -> String {
    let says = |texts: &[&str]| {
        let output = output.to_lowercase();
        texts.iter().any(|text| output.contains(text))
    };
    let fix = if says(&["enabling automation mode", "ui automation"]) {
        "turn on Settings > Developer > Enable UI Automation on the iPhone"
    } else if says(&["explicitly trusted", "not trusted", "untrusted"]) {
        "trust the developer on the iPhone: Settings > General > VPN & Device Management"
    } else if says(&["developer mode"]) {
        "turn on Settings > Privacy & Security > Developer Mode on the iPhone"
    } else if says(&["device is locked", "unlock", "passcode"]) {
        "unlock the iPhone, and keep it unlocked"
    } else {
        let errors: Vec<&str> = output
            .lines()
            .filter(|line| line.contains("rror") && !line.contains("IDERunDestination"))
            .collect();
        let last = errors[errors.len().saturating_sub(4)..].join("\n");
        return if last.is_empty() {
            "the operator did not start on the iPhone in time; is it unlocked?".to_string()
        } else {
            format!("the operator did not start on the iPhone:\n{last}")
        };
    };
    format!("the operator did not start: {fix}, then try again")
}

struct IosHandle {
    /// The `xcodebuild` and its private directory.
    process: Mutex<Option<(Child, tempfile::TempDir)>>,
    output: Arc<Output>,
    stream: Mutex<Option<UnixStream>>,
    groups: Arc<Groups>,
}

impl Handle for IosHandle {
    fn exited(&self) -> Option<String> {
        if let Err(why) = self.output.peer(Duration::ZERO) {
            return Some(why.to_string());
        }
        let mut process = self.process.lock().unwrap_or_else(|p| p.into_inner());
        match process.as_mut() {
            None => Some("stopped".into()),
            Some((child, _)) => match child.try_wait() {
                Ok(None) => None,
                Ok(Some(status)) => Some(format!("xcodebuild ended ({status})")),
                Err(err) => Some(err.to_string()),
            },
        }
    }

    fn stop(&self) {
        let stream = self.stream.lock().unwrap_or_else(|p| p.into_inner()).take();
        let connected = stream.is_some();
        if let Some(stream) = stream {
            let _ = stream.shutdown(Shutdown::Both);
        }
        let process = self
            .process
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        if let Some((mut child, work)) = process {
            // Only a connected runner ends by itself in time.
            let grace = if connected {
                EXIT_WITHIN
            } else {
                Duration::ZERO
            };
            self.groups.end(&mut child, grace);
            drop(work);
        }
    }
}

impl Drop for IosHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The runner's side of a call; the phone, or a test's script.
trait Reader: Send {
    fn call(&mut self, op: &str, args: Value, timeout: Duration) -> Result<Value, OperatorError>;
}

impl Reader for Client<UnixStream> {
    fn call(&mut self, op: &str, args: Value, timeout: Duration) -> Result<Value, OperatorError> {
        Client::call(self, op, args, timeout)
    }
}

/// The operator's primitives over the runner's two: read the prompt, tap a button of it.
struct Prompts<R: Reader> {
    runner: R,
    texts: Arc<AppTexts>,
    /// The snapshot refs are taken from, by its number.
    latest: Option<(u64, Alert)>,
    /// The prompt last seen; another one is a new generation.
    seen: Option<Alert>,
    generation: u64,
    snapshots: u64,
}

fn refused(code: &str, message: impl Into<String>) -> OperatorError {
    OperatorError::new(code, message)
}

fn parsed(reading: Value) -> Result<Reading, OperatorError> {
    serde_json::from_value(reading)
        .map_err(|err| refused("failed", format!("the operator's reading: {err}")))
}

fn nodes(alert: &Alert) -> Vec<Value> {
    let node = |prefix: char, role: &'static str| {
        move |(at, entry): (usize, &Entry)| {
            json!({
                "ref": format!("{prefix}{at}"), "role": role, "text": entry.text,
                "editable": false, "enabled": true, "bounds": entry.frame,
            })
        }
    };
    let texts = alert.texts.iter().enumerate().map(node('t', "text"));
    texts
        .chain(alert.buttons.iter().enumerate().map(node('b', "button")))
        .collect()
}

impl<R: Reader> Prompts<R> {
    fn read(&mut self, timeout: Duration) -> Result<Reading, OperatorError> {
        parsed(self.runner.call("prompt.read", json!({}), timeout)?)
    }

    /// The dialog and nodes of a reading, which become the ones refs are taken from.
    fn show(&mut self, reading: &Reading) -> Result<Value, OperatorError> {
        let texts = self.texts.clone();
        match texts.judge(reading) {
            Seen::Nothing => {
                (self.latest, self.seen) = (None, None);
                Ok(json!({ "dialog": null }))
            }
            Seen::Foreign(why) => {
                self.latest = None;
                Err(refused(code::DIALOG_NOT_OWNED, why))
            }
            Seen::Prompt { alert, clickable } => {
                self.snapshots += 1;
                if self.seen.as_ref() != Some(alert) {
                    self.generation += 1;
                    self.seen = Some(alert.clone());
                }
                self.latest = Some((self.snapshots, alert.clone()));
                let mut dialog = serde_json::to_value(DialogInfo {
                    class: DialogClass::Permission,
                    kind: clickable.ok().map(|kinds| kinds.join("+")),
                    package: SPRINGBOARD.into(),
                    generation: self.generation,
                    snapshot: self.snapshots,
                })
                .unwrap_or_default();
                dialog["record"] = json!(self.snapshots);
                Ok(json!({ "dialog": dialog, "nodes": nodes(alert) }))
            }
        }
    }

    fn click(&mut self, args: &Value, timeout: Duration) -> Result<Value, OperatorError> {
        let record = args.pointer("/dialog/record").and_then(Value::as_u64);
        let alert = match &self.latest {
            Some((snapshot, alert)) if Some(*snapshot) == record => alert.clone(),
            _ => {
                return Err(refused(
                    "stale",
                    "the ref is from an older snapshot; take a new one",
                ));
            }
        };
        let reference = args
            .pointer("/node/ref")
            .and_then(Value::as_str)
            .unwrap_or("");
        let button = reference
            .strip_prefix('b')
            .and_then(|at| at.parse::<usize>().ok())
            .filter(|at| *at < alert.buttons.len())
            .ok_or_else(|| refused("usage", "only a button of the prompt can be clicked"))?;
        // The runner taps only while the screen still shows exactly this prompt, in front of
        // the app, so what is judged here is what is tapped.
        let shown = Reading {
            foreground: true,
            alerts: 1,
            alert: Some(alert.clone()),
        };
        let kinds = match self.texts.judge(&shown) {
            Seen::Prompt {
                clickable: Ok(kinds),
                ..
            } => kinds,
            Seen::Prompt {
                clickable: Err(why),
                ..
            }
            | Seen::Foreign(why) => return Err(refused(code::DIALOG_NOT_OWNED, why)),
            Seen::Nothing => unreachable!("the reading holds a prompt"),
        };
        let after = self.runner.call(
            "prompt.tap",
            json!({ "alert": alert, "button": button }),
            timeout,
        );
        // Whatever came of it, the next click needs a snapshot of its own.
        self.latest = None;
        let after = parsed(after?)?;
        if after.alert.as_ref() == Some(&alert) {
            return Err(refused(
                "ambiguous",
                "the button was tapped once and the prompt is still up; take a new snapshot",
            ));
        }
        let mut result = match self.show(&after) {
            Ok(shown) => shown,
            // The click was made; what came up next is not this app's to describe.
            Err(_) => json!({ "dialog": null }),
        };
        self.latest = None;
        result["pressed"] = json!(format!(
            "{:?} on the {} prompt",
            alert.buttons[button].text,
            kinds.join("+")
        ));
        Ok(result)
    }
}

impl<R: Reader> Connection for Prompts<R> {
    fn call(&mut self, op: &str, args: Value, timeout: Duration) -> Result<Value, OperatorError> {
        match op {
            "dialog.snapshot" => {
                let reading = self.read(timeout)?;
                let shown = self.show(&reading)?;
                if shown["dialog"].is_null() {
                    return Err(refused(
                        "not_found",
                        "no system prompt of the app is on screen",
                    ));
                }
                Ok(shown)
            }
            "node.click" => self.click(&args, timeout),
            "dialog.back" => match self.read(ACT_TIMEOUT)?.alerts {
                0 => Ok(json!({ "gone": true, "acted": false })),
                _ => Err(refused(
                    "unsupported",
                    "an iOS prompt cannot be backed out of; `snapshot` it and `click` the button \
                     you choose",
                )),
            },
            "node.setText" => Err(refused(
                "unsupported",
                "an iOS permission prompt has no text to fill",
            )),
            _ => Err(refused(
                "unsupported",
                format!("the iOS dialog operator has no {op}"),
            )),
        }
    }
}

#[cfg(test)]
mod tests;
