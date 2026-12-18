//! The HarmonyOS backend: nothing runs on the phone. Every op is an `hdc
//! shell` call from here: `uitest dumpLayout` reads the screen, `uitest
//! uiInput` acts, and `aa dump -e` with the window dump proves, right before
//! each tap or key, that the picker on screen is the app's.
//!
//! The file pickers are a `FilePickerUIExtAbility` of the file manager drawn
//! inside the app's own window: their nodes sit under the app's root as
//! `ModalPage > UIExtensionComponent`. The operator never types: uitest
//! input goes through the user's clipboard.

use super::frame;
use super::{
    Backend, Baseline, Connection, DocumentRow, Documents, Handle, Miss, OperatorError, Pickers,
    Placed, Preparation, RouteStep, Started,
};
use crate::platform::android::dialog_operator::output_within;
use lingxia_control_protocol::methods::session::operator::code;
use serde_json::{Value, json};
use sha2::Digest;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const FILE_MANAGER: &str = "com.huawei.hmos.filemanager";
const PICKER_ABILITY: &str = "FilePickerUIExtAbility";
/// Where the shell user may place documents the pickers list.
const DOWNLOAD_DIR: &str = "/storage/media/100/local/files/Docs/Download";
/// How the pickers name that folder.
const DOWNLOAD_URI: &str = "file://docs/storage/Users/currentUser/Download";
/// One hdc call; a layout dump takes about 1.1 s.
const HDC_WITHIN: Duration = Duration::from_secs(5);
const SEND_WITHIN: Duration = Duration::from_secs(15);
/// After a tap, the picker changes or leaves within this.
const AFTER_WITHIN: Duration = Duration::from_secs(3);
/// After Back, the sheet animates away within this.
const BACK_WITHIN: Duration = Duration::from_secs(4);
const POLL: Duration = Duration::from_millis(100);
/// Printed last by every script: output without it is cut short.
const DONE: &str = "<<lxop-done>>";
pub(crate) const NO_TYPING: &str =
    "HarmonyOS text input goes through the clipboard; the operator does not overwrite yours";

/// One argument for the phone's `sh`.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// The phone's shell, bounded per call.
pub(crate) trait Hdc: Send + Sync {
    fn shell(&self, script: &str, within: Duration) -> Result<String, OperatorError>;
    fn send(&self, local: &Path, remote: &str, within: Duration) -> Result<(), OperatorError>;
}

struct Tool {
    program: PathBuf,
    serial: String,
}

impl Tool {
    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.arg("-t").arg(&self.serial);
        command
    }
}

impl Hdc for Tool {
    fn shell(&self, script: &str, within: Duration) -> Result<String, OperatorError> {
        let output = output_within(self.command().arg("shell").arg(script), within)
            .map_err(|err| OperatorError::new("failed", format!("hdc shell: {err}")))?;
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        // hdc exits 0 whatever the command did; the sentinel says it ran to the end.
        match stdout.rfind(DONE) {
            Some(at) if output.status.success() => Ok(stdout[..at].to_string()),
            _ => Err(OperatorError::new(
                "failed",
                format!(
                    "the phone's shell did not finish: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ),
            )),
        }
    }

    fn send(&self, local: &Path, remote: &str, within: Duration) -> Result<(), OperatorError> {
        let output = output_within(
            self.command()
                .arg("file")
                .arg("send")
                .arg(local)
                .arg(remote),
            within,
        )
        .map_err(|err| OperatorError::new("failed", format!("hdc file send: {err}")))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        if output.status.success() && stdout.contains("FileTransfer finish") {
            Ok(())
        } else {
            Err(OperatorError::new(
                "failed",
                format!("hdc file send failed: {}", stdout.trim()),
            ))
        }
    }
}

/// Runs `script` and the sentinel.
fn run(hdc: &dyn Hdc, script: &str, within: Duration) -> Result<String, OperatorError> {
    hdc.shell(&format!("{script}; echo {}", quote(DONE)), within)
}

/// The language the pickers' one unlabelled-by-id control reads in.
fn done_label(language: &str) -> Option<&'static str> {
    if language.starts_with("zh") {
        Some("完成")
    } else if language.starts_with("en") {
        Some("Done")
    } else {
        None
    }
}

/// `ohos.system.language` from `aa dump -a -c`.
pub(crate) fn parse_language(dump: &str) -> Option<String> {
    let key = "ohos.system.language\":\"";
    let at = dump.find(key)? + key.len();
    let rest = &dump[at..];
    let language = &rest[..rest.find('"')?];
    (!language.is_empty()).then(|| language.to_string())
}

pub(crate) struct HarmonyBackend {
    hdc: Option<Arc<dyn Hdc>>,
    serial: Option<String>,
    bundle: String,
    usb: OnceLock<bool>,
    pickers: HarmonyPickers,
    documents: Option<HarmonyDownloads>,
}

impl HarmonyBackend {
    /// `serial` is the phone hdc reaches; `None` without one on USB.
    pub(crate) fn new(serial: Option<String>, bundle: String) -> Self {
        let program = crate::platform::harmony::resolve_command_path("hdc");
        let hdc = match (program, serial.clone()) {
            (Some(program), Some(serial)) => {
                Some(Arc::new(Tool { program, serial }) as Arc<dyn Hdc>)
            }
            _ => None,
        };
        Self::with(hdc, serial, bundle)
    }

    fn with(hdc: Option<Arc<dyn Hdc>>, serial: Option<String>, bundle: String) -> Self {
        Self {
            documents: hdc.clone().map(HarmonyDownloads::new),
            hdc,
            serial,
            bundle,
            usb: OnceLock::new(),
            pickers: HarmonyPickers::default(),
        }
    }

    #[cfg(test)]
    fn fake(hdc: Arc<dyn Hdc>, bundle: &str) -> Self {
        let mut backend = Self::with(Some(hdc), Some("fake".into()), bundle.into());
        let _ = backend.usb.set(true);
        if let Some(documents) = backend.documents.as_mut() {
            documents.plain = true;
        }
        backend
    }

    fn is_usb(&self) -> Option<bool> {
        if let Some(usb) = self.usb.get() {
            return Some(*usb);
        }
        let serial = self.serial.as_ref()?;
        let program = crate::platform::harmony::resolve_command_path("hdc")?;
        let output = output_within(
            Command::new(program).args(["list", "targets", "-v"]),
            HDC_WITHIN,
        )
        .ok()?;
        let usb = String::from_utf8_lossy(&output.stdout).lines().any(|line| {
            let mut words = line.split_whitespace();
            words.next() == Some(serial.as_str()) && words.next() == Some("USB")
        });
        Some(*self.usb.get_or_init(|| usb))
    }
}

/// The phone hdc reaches over USB: `device` if it is one, else the only one.
pub(crate) fn usb_serial(device: Option<&str>) -> Option<String> {
    let program = crate::platform::harmony::resolve_command_path("hdc")?;
    let output = output_within(
        Command::new(program).args(["list", "targets", "-v"]),
        HDC_WITHIN,
    )
    .ok()?;
    let usb: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let serial = words.next()?;
            (words.next() == Some("USB")).then(|| serial.to_string())
        })
        .collect();
    match device {
        Some(device) => usb.iter().find(|serial| *serial == device).cloned(),
        None if usb.len() == 1 => usb.into_iter().next(),
        None => None,
    }
}

impl Backend for HarmonyBackend {
    fn name(&self) -> &'static str {
        "uitest"
    }

    fn platform(&self) -> &'static str {
        "harmony"
    }

    fn device(&self) -> Option<String> {
        self.serial.clone()
    }

    fn language(&self) -> Option<String> {
        if let Some(language) = self.pickers.language.get() {
            return Some(language.clone());
        }
        let hdc = self.hdc.as_ref()?;
        let dump = run(hdc.as_ref(), "aa dump -a -c", HDC_WITHIN).ok()?;
        let language = parse_language(&dump)?;
        Some(self.pickers.language.get_or_init(|| language).clone())
    }

    fn unavailable(&self) -> Option<String> {
        let wifi = "the phone is reached over Wi-Fi only; the operator needs it on USB (hdc)";
        if self.serial.is_none() {
            return Some(wifi.to_string());
        }
        if self.hdc.is_none() {
            return Some("hdc was not found".to_string());
        }
        match self.is_usb() {
            Some(true) => {}
            Some(false) => return Some(wifi.to_string()),
            None => return Some("hdc could not say how the phone is attached".to_string()),
        }
        match self.language() {
            None => Some("the phone's language could not be read".to_string()),
            Some(language) if done_label(&language).is_none() => Some(format!(
                "the open picker's Done button has no label for {language} (zh and en are known)"
            )),
            Some(_) => None,
        }
    }

    fn preparation(&self) -> Preparation {
        Preparation::Ready
    }

    fn documents(&self) -> Option<&dyn Documents> {
        self.documents
            .as_ref()
            .map(|documents| documents as &dyn Documents)
    }

    fn pickers(&self) -> Option<&dyn Pickers> {
        Some(&self.pickers)
    }

    fn start(&self, _secret: &[u8; 32], deadline: Instant) -> Result<Started, OperatorError> {
        let hdc = self
            .hdc
            .clone()
            .ok_or_else(|| OperatorError::new(code::UNAVAILABLE, "no USB serial"))?;
        let within = deadline
            .saturating_duration_since(Instant::now())
            .min(HDC_WITHIN);
        let version = run(hdc.as_ref(), "uitest --version", within)
            .map_err(|error| OperatorError::new(code::START_FAILED, error.message))?;
        if version.trim().is_empty() {
            return Err(OperatorError::new(
                code::START_FAILED,
                "uitest is not on the phone",
            ));
        }
        let stopped = Arc::new(AtomicBool::new(false));
        let mut dump = [0u8; 8];
        rand::Rng::fill_bytes(&mut rand::rng(), &mut dump);
        let dump: String = dump.iter().map(|byte| format!("{byte:02x}")).collect();
        let connection = Uitest {
            hdc,
            bundle: self.bundle.clone(),
            layout: format!("/data/local/tmp/lingxia-op-{dump}.json"),
            stopped: Arc::clone(&stopped),
            state: Bindings::default(),
        };
        // A locked phone fails here, not on the first act.
        connection.screen(Instant::now() + HDC_WITHIN)?;
        Ok(Started {
            connection: Box::new(connection),
            handle: Arc::new(LocalHandle { stopped }),
        })
    }
}

/// Nothing runs on the phone: stopping only refuses later calls.
struct LocalHandle {
    stopped: Arc<AtomicBool>,
}

impl Handle for LocalHandle {
    fn exited(&self) -> Option<String> {
        None
    }

    fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
    }
}

// --------------------------------- parsing ---------------------------------

fn attr<'a>(node: &'a Value, key: &str) -> &'a str {
    node.pointer(&format!("/attributes/{key}"))
        .and_then(Value::as_str)
        .unwrap_or("")
}

fn children(node: &Value) -> &[Value] {
    node.get("children")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// `[x1,y1][x2,y2]` → `[x, y, width, height]`.
pub(crate) fn parse_bounds(raw: &str) -> Option<[i32; 4]> {
    let numbers: Vec<i32> = raw
        .split(|c: char| !c.is_ascii_digit() && c != '-')
        .filter(|part| !part.is_empty())
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    match numbers.as_slice() {
        [x1, y1, x2, y2] if x2 >= x1 && y2 >= y1 => Some([*x1, *y1, x2 - x1, y2 - y1]),
        _ => None,
    }
}

fn role_of(component: &str) -> &'static str {
    match component {
        "Button" => "button",
        "TextInput" | "TextArea" | "Search" | "SearchField" => "textField",
        "Text" | "Span" => "text",
        "ListItem" | "GridItem" => "cell",
        "List" | "Grid" | "Scroll" | "WaterFlow" => "list",
        "Image" | "SymbolGlyph" => "image",
        "Toggle" => "switch",
        "Checkbox" => "checkbox",
        _ => "other",
    }
}

fn editable(component: &str) -> bool {
    matches!(component, "TextInput" | "TextArea" | "Search")
}

/// What the window dump says about the screen.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Windows {
    /// Shown windows: (name, pid, window id).
    pub shown: Vec<(String, u32, u64)>,
    pub focus: Option<u64>,
}

impl Windows {
    pub(crate) fn locked(&self) -> bool {
        self.shown
            .iter()
            .any(|(name, ..)| name.starts_with("SCBScreenLock"))
    }
}

/// `hidumper -s WindowManagerService -a -a`: the shown windows come first, up to a rule.
pub(crate) fn parse_windows(dump: &str) -> Windows {
    let mut windows = Windows::default();
    let mut table = false;
    let mut shown = true;
    for line in dump.lines() {
        if let Some(focus) = line.strip_prefix("Focus window:") {
            windows.focus = focus.trim().parse().ok();
            continue;
        }
        if line.starts_with("WindowName") {
            table = true;
            continue;
        }
        if !table {
            continue;
        }
        if line.starts_with("---") {
            shown = false;
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        if shown
            && let [name, _display, pid, id, ..] = words.as_slice()
            && let (Ok(pid), Ok(id)) = (pid.parse(), id.parse())
        {
            windows.shown.push((name.to_string(), pid, id));
        }
    }
    windows
}

/// One UI extension ability record of `aa dump -e`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Extension {
    pub uri: String,
    pub main: String,
    pub bundle: String,
    pub foreground: bool,
    pub host: String,
}

pub(crate) fn parse_extensions(dump: &str) -> Vec<Extension> {
    let mut out: Vec<Extension> = Vec::new();
    let inside = |line: &str, key: &str| -> Option<String> {
        let rest = line.trim().strip_prefix(key)?.trim();
        Some(rest.strip_prefix('[')?.strip_suffix(']')?.to_string())
    };
    for line in dump.lines() {
        if let Some(uri) = inside(line, "uri") {
            out.push(Extension {
                uri,
                ..Extension::default()
            });
            continue;
        }
        let Some(last) = out.last_mut() else {
            continue;
        };
        let trimmed = line.trim();
        if trimmed.starts_with("AbilityRecord ID") {
            last.foreground = trimmed.contains("state #FOREGROUND");
        } else if let Some(main) = inside(line, "main name") {
            last.main = main;
        } else if let Some(bundle) = inside(line, "bundle name") {
            last.bundle = bundle;
        } else if let Some(host) = inside(line, "root host bundle name") {
            last.host = host;
        }
    }
    out
}

/// The picker on screen, proven the app's.
#[derive(Debug, Clone)]
pub(crate) struct Picker {
    pub instance: String,
    pub window: u64,
    pub class: &'static str,
    /// The `UIExtensionComponent` node.
    pub root: Value,
    pub focused: bool,
}

/// Separated sections of one probe script's output.
const LAYOUT_MARK: &str = "<<lxop-layout>>";
const PID_MARK: &str = "<<lxop-pid>>";
const WINDOWS_MARK: &str = "<<lxop-windows>>";
const ABILITIES_MARK: &str = "<<lxop-abilities>>";

fn section<'a>(output: &'a str, mark: &str) -> &'a str {
    let Some(at) = output.find(mark) else {
        return "";
    };
    let rest = &output[at + mark.len()..];
    let end = [LAYOUT_MARK, PID_MARK, WINDOWS_MARK, ABILITIES_MARK]
        .iter()
        .filter_map(|other| rest.find(other))
        .min()
        .unwrap_or(rest.len());
    &rest[..end]
}

fn not_owned(why: impl Into<String>) -> OperatorError {
    OperatorError::new(code::DIALOG_NOT_OWNED, why)
}

/// Every node of `node`'s subtree is drawn in `window`.
fn all_in(node: &Value, window: &str) -> bool {
    attr(node, "hostWindowId") == window && children(node).iter().all(|child| all_in(child, window))
}

fn has_id(node: &Value, wanted: &dyn Fn(&str) -> bool) -> bool {
    wanted(attr(node, "id")) || children(node).iter().any(|child| has_id(child, wanted))
}

/// One predicate per picker screen, used to await, revalidate and classify.
fn class_of(extension: &Value) -> Option<&'static str> {
    if has_id(extension, &|id| id == "SAFE_BOX_CLASSIFICATION_TITLE") {
        Some("savePicker")
    } else if has_id(extension, &|id| {
        matches!(id, "top_search" | "myPhone" | "myphone_page")
            || id.starts_with("file_item_picker")
    }) {
        Some("openPicker")
    } else {
        None
    }
}

/// Proves who draws the picker from one probe's three dumps; the caller asks for focus.
pub(crate) fn prove(
    bundle: &str,
    pid: &str,
    windows: &Windows,
    abilities: &[Extension],
    layout: &Value,
) -> Result<Picker, OperatorError> {
    if windows.locked() {
        return Err(OperatorError::new(
            code::UNAVAILABLE,
            "the phone is locked; unlock it (the operator never swipes the lock screen)",
        ));
    }
    let pids: Vec<u32> = pid
        .split_whitespace()
        .filter_map(|word| word.parse().ok())
        .collect();
    let [pid] = pids.as_slice() else {
        return Err(OperatorError::new(
            "not_found",
            format!("{bundle} runs as {} processes, not one", pids.len()),
        ));
    };
    let own: HashSet<u64> = windows
        .shown
        .iter()
        .filter(|(_, owner, _)| owner == pid)
        .map(|(_, _, id)| *id)
        .collect();
    if own.is_empty() {
        return Err(OperatorError::new(
            "not_found",
            format!("{bundle} shows no window"),
        ));
    }
    // The app may show more than one window; the picker's is the one holding it.
    let modal: Vec<(&Value, &Value)> = children(layout)
        .iter()
        .filter(|node| attr(node, "type") == "root" && attr(node, "bundleName") == bundle)
        .flat_map(|root| children(root).iter().map(move |page| (root, page)))
        .filter(|(_, page)| attr(page, "type") == "ModalPage")
        .flat_map(|(root, page)| children(page).iter().map(move |node| (root, node)))
        .filter(|(_, node)| attr(node, "type") == "UIExtensionComponent")
        .collect();
    let pickers: Vec<&Extension> = abilities
        .iter()
        .filter(|ext| ext.main == PICKER_ABILITY && ext.bundle == FILE_MANAGER && ext.foreground)
        .collect();
    if modal.is_empty() && pickers.iter().all(|ext| ext.host != bundle) {
        return Err(OperatorError::new(
            "not_found",
            format!("no dialog of {bundle} is on screen"),
        ));
    }
    let [(root, extension)] = modal.as_slice() else {
        return Err(not_owned(format!(
            "the app's windows hold {} extension pages, not one",
            modal.len()
        )));
    };
    let window: u64 = attr(root, "hostWindowId")
        .parse()
        .map_err(|_| not_owned("the app's layout names no window"))?;
    if !own.contains(&window) {
        return Err(not_owned(
            "the picker is drawn in a window the app's process does not show",
        ));
    }
    let window_text = window.to_string();
    let [ability] = pickers.as_slice() else {
        return Err(not_owned(format!(
            "{} file pickers are in the foreground, not one",
            pickers.len()
        )));
    };
    if ability.host != bundle {
        return Err(not_owned(format!(
            "the file picker in the foreground is {}'s",
            ability.host
        )));
    }
    if !all_in(extension, &window_text) {
        return Err(not_owned(
            "part of the extension page is drawn outside the app's window",
        ));
    }
    let class = class_of(extension)
        .ok_or_else(|| not_owned("the extension page is not a file picker screen"))?;
    Ok(Picker {
        instance: ability.uri.clone(),
        window,
        class,
        root: (*extension).clone(),
        focused: windows.focus == Some(window),
    })
}

/// What a ref stands for: re-found by path, and only while it reads the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NodeRecord {
    path: Vec<usize>,
    component: String,
    id: String,
    text: String,
    bounds: [i32; 4],
}

fn record_of(node: &Value, path: Vec<usize>) -> Option<NodeRecord> {
    let component = attr(node, "type");
    Some(NodeRecord {
        path,
        component: component.to_string(),
        id: attr(node, "id").to_string(),
        // A field's own text may change under a ref without changing what it is.
        text: if editable(component) {
            String::new()
        } else {
            attr(node, "text").to_string()
        },
        bounds: parse_bounds(attr(node, "bounds"))?,
    })
}

/// The picker's nodes in `lxdev page snapshot`'s vocabulary, with their records.
pub(crate) fn outline(extension: &Value) -> (Vec<Value>, Vec<(String, NodeRecord)>) {
    let mut refs = Vec::new();
    let nodes = walk(extension, &mut Vec::new(), &mut refs);
    (nodes, refs)
}

fn walk(node: &Value, path: &mut Vec<usize>, refs: &mut Vec<(String, NodeRecord)>) -> Vec<Value> {
    let mut out = Vec::new();
    for (index, child) in children(node).iter().enumerate() {
        path.push(index);
        if attr(child, "visible") != "false" {
            let component = attr(child, "type");
            let role = role_of(component);
            let text = attr(child, "text");
            let label = attr(child, "description").trim();
            let id = attr(child, "id");
            let shown = !text.is_empty()
                || !label.is_empty()
                || !id.is_empty()
                || attr(child, "clickable") == "true"
                || matches!(
                    role,
                    "button" | "textField" | "cell" | "checkbox" | "switch"
                );
            let inner = walk(child, path, refs);
            match (shown, record_of(child, path.clone())) {
                (true, Some(record)) => {
                    let reference = format!("e{}", refs.len() + 1);
                    let mut entry = json!({
                        "ref": reference,
                        "role": role,
                        "editable": editable(component),
                        "enabled": attr(child, "enabled") != "false",
                        "bounds": record.bounds,
                    });
                    if !text.is_empty() {
                        entry["text"] = json!(text);
                    }
                    if !label.is_empty() {
                        entry["label"] = json!(label);
                    }
                    if !id.is_empty() {
                        entry["id"] = json!(id);
                    }
                    if attr(child, "selected") == "true" {
                        entry["selected"] = json!(true);
                    }
                    if !inner.is_empty() {
                        entry["children"] = Value::Array(inner);
                    }
                    refs.push((reference, record));
                    out.push(entry);
                }
                // A node with nothing to say is skipped; its children take its place.
                _ => out.extend(inner),
            }
        }
        path.pop();
    }
    out
}

fn node_at<'a>(root: &'a Value, path: &[usize]) -> Option<&'a Value> {
    path.iter()
        .try_fold(root, |node, index| children(node).get(*index))
}

/// Everything an act could change, ids and selection included.
fn fingerprint(node: &Value) -> String {
    let mut digest = sha2::Sha256::new();
    fn visit(node: &Value, depth: usize, digest: &mut sha2::Sha256) {
        for key in [
            "type", "id", "text", "bounds", "enabled", "selected", "visible",
        ] {
            digest.update(attr(node, key).as_bytes());
            digest.update(b"|");
        }
        digest.update(depth.to_string().as_bytes());
        digest.update(b"\n");
        for child in children(node) {
            visit(child, depth + 1, digest);
        }
    }
    visit(node, 0, &mut digest);
    digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// `uiInput` prints `No Error` when it acted; hdc exits 0 either way.
pub(crate) fn input_ok(output: &str) -> bool {
    output.contains("No Error")
}

// --------------------------------- executor --------------------------------

struct Snapshot {
    seq: u64,
    generation: u64,
    instance: String,
    window: u64,
    class: &'static str,
    refs: HashMap<String, NodeRecord>,
}

#[derive(Default)]
struct Bindings {
    signature: Option<(String, u64)>,
    generation: u64,
    seq: u64,
    last: Option<Snapshot>,
}

struct Uitest {
    hdc: Arc<dyn Hdc>,
    bundle: String,
    /// This start's dump on the phone; removed by the script that writes it.
    layout: String,
    stopped: Arc<AtomicBool>,
    state: Bindings,
}

fn left(deadline: Instant) -> Result<Duration, OperatorError> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        Err(OperatorError::new("timeout", "the act ran out of time"))
    } else {
        Ok(left.min(HDC_WITHIN))
    }
}

impl Uitest {
    fn live(&self) -> Result<(), OperatorError> {
        if self.stopped.load(Ordering::SeqCst) {
            Err(OperatorError::new(frame::LOST, "the operator was stopped"))
        } else {
            Ok(())
        }
    }

    /// The window dump alone: lock and focus, no picker needed.
    fn screen(&self, deadline: Instant) -> Result<Windows, OperatorError> {
        let windows = parse_windows(&run(
            self.hdc.as_ref(),
            "hidumper -s WindowManagerService -a '-a'",
            left(deadline)?,
        )?);
        if windows.locked() {
            return Err(OperatorError::new(
                code::UNAVAILABLE,
                "the phone is locked; unlock it (the operator never swipes the lock screen)",
            ));
        }
        Ok(windows)
    }

    /// One probe: the layout, then the process, windows and abilities, so the
    /// ability check is the last thing read before an act.
    fn probe(&self, deadline: Instant) -> Result<Picker, OperatorError> {
        self.live()?;
        let layout = quote(&self.layout);
        let script = format!(
            "echo {lm}; uitest dumpLayout -p {layout} >/dev/null && cat {layout}; rm -f {layout}; \
             echo {pm}; pidof {bundle}; echo {wm}; hidumper -s WindowManagerService -a '-a'; \
             echo {am}; aa dump -e",
            lm = quote(LAYOUT_MARK),
            pm = quote(PID_MARK),
            wm = quote(WINDOWS_MARK),
            am = quote(ABILITIES_MARK),
            bundle = quote(&self.bundle),
        );
        let output = run(self.hdc.as_ref(), &script, left(deadline)?)?;
        self.live()?;
        let layout: Value = serde_json::from_str(section(&output, LAYOUT_MARK).trim())
            .map_err(|err| OperatorError::new("failed", format!("uitest gave no layout: {err}")))?;
        prove(
            &self.bundle,
            section(&output, PID_MARK),
            &parse_windows(section(&output, WINDOWS_MARK)),
            &parse_extensions(section(&output, ABILITIES_MARK)),
            &layout,
        )
    }

    fn generation(&mut self, picker: &Picker) -> u64 {
        let now = (picker.instance.clone(), picker.window);
        if self.state.signature.as_ref() != Some(&now) {
            self.state.signature = Some(now);
            self.state.generation += 1;
        }
        self.state.generation
    }

    fn info(&mut self, picker: &Picker, seq: u64) -> Value {
        let generation = self.generation(picker);
        let mut info = json!({
            "class": picker.class,
            "package": FILE_MANAGER,
            "generation": generation,
            "snapshot": seq,
            "record": picker.instance,
            "window": picker.window,
        });
        if picker.class == "savePicker" {
            info["kind"] = json!("pick.saveFile");
        }
        info
    }

    fn expect_class(args: &Value) -> Option<String> {
        args.pointer("/expect/class")
            .and_then(Value::as_str)
            .map(str::to_string)
    }

    fn snapshot(&mut self, args: &Value, deadline: Instant) -> Result<Value, OperatorError> {
        let picker = self.probe(deadline)?;
        if let Some(class) = Self::expect_class(args)
            && class != picker.class
        {
            return Err(not_owned(format!(
                "a {} is up, not a {class}",
                picker.class
            )));
        }
        Ok(self.issue(&picker))
    }

    /// A snapshot of `picker`: the refs of every earlier one go stale.
    fn issue(&mut self, picker: &Picker) -> Value {
        let (nodes, refs) = outline(&picker.root);
        self.state.seq += 1;
        let seq = self.state.seq;
        let info = self.info(picker, seq);
        self.state.last = Some(Snapshot {
            seq,
            generation: self.state.generation,
            instance: picker.instance.clone(),
            window: picker.window,
            class: picker.class,
            refs: refs.into_iter().collect(),
        });
        json!({ "dialog": info, "nodes": nodes })
    }

    /// The ref's node now, its centre, and the picker it was found in.
    fn resolve(
        &mut self,
        args: &Value,
        deadline: Instant,
    ) -> Result<(Picker, (i32, i32)), OperatorError> {
        let stale = |message: String| OperatorError::new("stale", message);
        let last =
            self.state.last.as_ref().ok_or_else(|| {
                stale("no snapshot of this operator start; take one first".into())
            })?;
        let dialog = args
            .get("dialog")
            .ok_or_else(|| OperatorError::new("usage", "`dialog` is required"))?;
        let seq = dialog.get("snapshot").and_then(Value::as_u64).unwrap_or(0);
        if seq != last.seq
            || dialog.get("generation").and_then(Value::as_u64) != Some(last.generation)
        {
            return Err(stale(format!(
                "the ref is from snapshot {seq}; the latest is {}",
                last.seq
            )));
        }
        let reference = args
            .pointer("/node/ref")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let record = last
            .refs
            .get(reference)
            .cloned()
            .ok_or_else(|| stale(format!("snapshot {seq} has no ref `{reference}`")))?;
        let (instance, window, class) = (last.instance.clone(), last.window, last.class);
        let picker = self.probe(deadline)?;
        if picker.instance != instance || picker.window != window || picker.class != class {
            return Err(stale(format!("the dialog of snapshot {seq} is gone")));
        }
        let node = node_at(&picker.root, &record.path)
            .filter(|node| record_of(node, record.path.clone()).as_ref() == Some(&record))
            .ok_or_else(|| {
                stale(format!(
                    "`{reference}` is no longer the node snapshot {seq} saw"
                ))
            })?;
        if attr(node, "visible") == "false" {
            return Err(stale(format!("`{reference}` is hidden now")));
        }
        let [x, y, w, h] = record.bounds;
        let centre = (x + w / 2, y + h / 2);
        let [px, py, pw, ph] = parse_bounds(attr(&picker.root, "bounds")).unwrap_or_default();
        if w <= 0
            || h <= 0
            || centre.0 < px
            || centre.0 >= px + pw
            || centre.1 < py
            || centre.1 >= py + ph
        {
            return Err(OperatorError::new(
                "failed",
                "the node's centre is outside the picker",
            ));
        }
        if !picker.focused {
            return Err(OperatorError::new(
                "failed",
                "the app's window is not the focused one; the operator does not send it input",
            ));
        }
        Ok((picker, centre))
    }

    fn input(&self, args: &str, deadline: Instant) -> Result<(), OperatorError> {
        self.live()?;
        let output = run(
            self.hdc.as_ref(),
            &format!("uitest uiInput {args}"),
            left(deadline)?,
        )?;
        if input_ok(&output) {
            Ok(())
        } else {
            Err(OperatorError::new(
                "failed",
                format!("uitest uiInput {args}: {}", output.trim()),
            ))
        }
    }

    fn click(&mut self, args: &Value, deadline: Instant) -> Result<Value, OperatorError> {
        let (picker, (x, y)) = self.resolve(args, deadline)?;
        let before = fingerprint(&picker.root);
        self.input(&format!("click {x} {y}"), deadline)?;
        let until = Instant::now() + AFTER_WITHIN;
        loop {
            let settled = Instant::now() >= until;
            match self.probe(deadline) {
                // Another picker: reported by its record, never a snapshot to act on.
                Ok(now) if now.instance != picker.instance => {
                    let seq = self.state.seq;
                    return Ok(json!({ "dialog": self.info(&now, seq) }));
                }
                Ok(now) if settled || fingerprint(&now.root) != before => {
                    // The probe that saw the change is the next snapshot: one dump fewer per step.
                    return Ok(self.issue(&now));
                }
                Ok(_) => {}
                Err(error) if error.code == "not_found" => return Ok(json!({ "dialog": null })),
                Err(error) if error.code == code::DIALOG_NOT_OWNED && settled => {
                    return Err(OperatorError::new(
                        "ambiguous",
                        format!("after the act: {}", error.message),
                    ));
                }
                Err(error) if error.code == code::DIALOG_NOT_OWNED => {}
                Err(error) => return Err(error),
            }
            std::thread::sleep(POLL);
        }
    }

    /// One Back after a fresh check, bound to `dialog.record` once a Back went to it.
    fn back(&mut self, args: &Value, deadline: Instant) -> Result<Value, OperatorError> {
        let wanted = args
            .pointer("/dialog/record")
            .and_then(Value::as_str)
            .map(str::to_string);
        let picker = match self.probe(deadline) {
            Ok(picker) => picker,
            Err(error) if error.code == "not_found" => {
                return Ok(json!({ "gone": true, "acted": false }));
            }
            Err(error) => return Err(error),
        };
        if wanted
            .as_ref()
            .is_some_and(|wanted| *wanted != picker.instance)
        {
            return Ok(json!({ "gone": true, "acted": false }));
        }
        if !picker.focused {
            return Err(OperatorError::new(
                "failed",
                "the app's window is not the focused one; the operator does not send it Back",
            ));
        }
        self.input("keyEvent Back", deadline)?;
        let until = Instant::now() + BACK_WITHIN;
        let mut unclear = None;
        while Instant::now() < until {
            match self.probe(deadline) {
                Err(error) if error.code == "not_found" => {
                    return Ok(json!({ "gone": true, "acted": true, "record": picker.instance }));
                }
                Ok(now) if now.instance != picker.instance => {
                    return Ok(json!({ "gone": true, "acted": true, "record": picker.instance }));
                }
                Ok(_) => unclear = None,
                Err(error) if error.code == code::DIALOG_NOT_OWNED => unclear = Some(error.message),
                Err(error) => return Err(error),
            }
            std::thread::sleep(POLL);
        }
        if let Some(unclear) = unclear {
            return Err(OperatorError::new(
                "ambiguous",
                format!("after Back, whether the dialog left is unclear: {unclear}"),
            ));
        }
        Ok(json!({ "gone": false, "acted": true, "record": picker.instance }))
    }
}

impl Connection for Uitest {
    fn call(&mut self, op: &str, args: Value, timeout: Duration) -> Result<Value, OperatorError> {
        self.live()?;
        let deadline = Instant::now() + timeout;
        match op {
            "dialog.snapshot" => self.snapshot(&args, deadline),
            "node.click" => self.click(&args, deadline),
            "dialog.back" => self.back(&args, deadline),
            "node.setText" => Err(OperatorError::new("unsupported", NO_TYPING)),
            other => Err(OperatorError::new("usage", format!("unknown op {other}"))),
        }
    }
}

// --------------------------------- pickers ---------------------------------

/// The file manager's picker controls: ids, except the open picker's Done.
#[derive(Default)]
pub(crate) struct HarmonyPickers {
    language: OnceLock<String>,
}

fn node_field<'a>(node: &'a Value, name: &str) -> &'a str {
    node.get(name).and_then(Value::as_str).unwrap_or("")
}

fn holds(node: &Value, wanted: &dyn Fn(&Value) -> bool) -> bool {
    node.get("children")
        .and_then(Value::as_array)
        .is_some_and(|nodes| {
            nodes
                .iter()
                .any(|child| wanted(child) || holds(child, wanted))
        })
}

/// The picker's row of a document under Download, by its decoded id.
fn item_id(uri: &str) -> String {
    format!("file_item_picker{uri}MyPhone")
}

/// The folder the picker's file rows sit in, when the list is the My phone page and every
/// `file://` row shares one parent; with whether other (virtual) rows are listed too.
fn listed_folder(snapshot: &Value) -> Option<(String, bool)> {
    let decode = super::android::percent_decode;
    super::present::find(&snapshot["nodes"], &|node| {
        node_field(node, "id") == "myphone_page"
    })?;
    let rows = super::present::find_all(&snapshot["nodes"], &|node| {
        node_field(node, "role") == "cell" && node_field(node, "id").starts_with("file_item_picker")
    });
    let uris: Vec<String> = rows
        .iter()
        .filter_map(|row| {
            let id = decode(node_field(row, "id"));
            id.strip_prefix("file_item_picker")
                .and_then(|rest| rest.strip_suffix("MyPhone"))
                .map(str::to_string)
        })
        .collect();
    let mut parents = uris
        .iter()
        .filter(|uri| uri.starts_with("file://"))
        .map(|uri| uri.rsplit_once('/').map(|(parent, _)| parent));
    let first = parents.next()??;
    let others = uris.iter().any(|uri| !uri.starts_with("file://"));
    parents
        .all(|parent| parent == Some(first))
        .then(|| (first.to_string(), others))
}

/// Exactly one node `wanted` accepts; none is retried, several are refused.
fn only(snapshot: &Value, what: &str, wanted: &dyn Fn(&Value) -> bool) -> Result<String, Miss> {
    match super::present::find_all(&snapshot["nodes"], wanted).as_slice() {
        [node] => Ok(super::present::reference(node)),
        [] => Err(Miss::absent(
            "failed",
            format!("the picker shows no {what}"),
        )),
        many => Err(Miss::wrong(format!(
            "the picker shows {} {what}s, not one",
            many.len()
        ))),
    }
}

impl Pickers for HarmonyPickers {
    fn save_button(&self, snapshot: &Value) -> Option<String> {
        only(snapshot, "save button", &|node| {
            node_field(node, "role") == "button"
                && holds(node, &|child| node_field(child, "id") == "dialog_confirm")
        })
        .ok()
    }

    fn proves_start(&self, _name: &str, step: usize, snapshot: &Value) -> bool {
        let listed = listed_folder(snapshot);
        let download_parent = DOWNLOAD_URI.rsplit_once('/').map(|(parent, _)| parent);
        match (step, listed) {
            // The My phone page: its folders are the user's, Download among them.
            (1, Some((folder, _))) => Some(folder.as_str()) == download_parent,
            // Inside Download: every listed row is a file of it.
            (2, Some((folder, others))) => folder == DOWNLOAD_URI && !others,
            _ => false,
        }
    }

    fn open_route(&self, name: &str) -> Vec<RouteStep> {
        let decode = super::android::percent_decode;
        let folder = item_id(DOWNLOAD_URI);
        let file = item_id(&format!("{DOWNLOAD_URI}/{name}"));
        let file_again = file.clone();
        let done = self
            .language
            .get()
            .and_then(|language| done_label(language));
        vec![
            RouteStep {
                step: "navigate",
                locate: Box::new(|snapshot| {
                    only(snapshot, "My phone location", &|node| {
                        node_field(node, "id") == "myPhone"
                    })
                }),
                closes: false,
            },
            RouteStep {
                step: "navigate",
                locate: Box::new(move |snapshot| {
                    only(snapshot, "Download folder", &|node| {
                        node_field(node, "id") == folder
                    })
                }),
                closes: false,
            },
            RouteStep {
                step: "choose",
                locate: Box::new(move |snapshot| {
                    only(snapshot, "row of the fixture", &|node| {
                        decode(node_field(node, "id")) == file
                    })
                }),
                closes: false,
            },
            RouteStep {
                step: "choose",
                locate: Box::new(move |snapshot| {
                    let Some(done) = done else {
                        return Err(Miss::wrong("the phone's language has no Done label"));
                    };
                    let picked: Vec<&Value> =
                        super::present::find_all(&snapshot["nodes"], &|node| {
                            node.get("selected").and_then(Value::as_bool) == Some(true)
                                && node_field(node, "role") == "cell"
                        });
                    match picked.as_slice() {
                        [one] if decode(node_field(one, "id")) == file_again => {}
                        [] => return Err(Miss::absent("failed", "no row is picked yet")),
                        _ => {
                            return Err(Miss::wrong(
                                "the picker has picked other rows than the fixture",
                            ));
                        }
                    }
                    only(snapshot, "enabled Done button", &|node| {
                        node_field(node, "role") == "button"
                            && node.get("enabled").and_then(Value::as_bool) == Some(true)
                            && holds(node, &|child| node_field(child, "text") == done)
                    })
                }),
                closes: true,
            },
        ]
    }
}

// -------------------------------- documents --------------------------------

/// The Download folder the pickers list, written as the shell user. A row id
/// is the file's inode, which `hdc file send` over it keeps.
pub(crate) struct HarmonyDownloads {
    hdc: Arc<dyn Hdc>,
    /// Fixtures this session made: inode → name.
    names: Mutex<HashMap<u64, String>>,
    /// Tests drive pickers recorded with the plain names.
    #[cfg(test)]
    plain: bool,
}

fn sha256_hex(bytes: &[u8]) -> String {
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// `stat -c '%i %n'` lines of files directly in the Download folder.
pub(crate) fn parse_listing(output: &str) -> Vec<DocumentRow> {
    let prefix = format!("{DOWNLOAD_DIR}/");
    output
        .lines()
        .filter_map(|line| {
            let (inode, path) = line.split_once(' ')?;
            let name = path.strip_prefix(&prefix)?;
            if name.is_empty() || name.contains('/') {
                return None;
            }
            Some(DocumentRow {
                id: inode.parse().ok()?,
                name: name.to_string(),
                owner: None,
            })
        })
        .collect()
}

/// `name` with a random token before its extension: `notes.md` → `notes-lxop-<16 hex>.md`.
fn disk_name(name: &str) -> String {
    let mut bytes = [0u8; 8];
    rand::Rng::fill_bytes(&mut rand::rng(), &mut bytes);
    let token: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => {
            format!("{stem}-lxop-{token}.{ext}")
        }
        _ => format!("{name}-lxop-{token}"),
    }
}

impl HarmonyDownloads {
    fn new(hdc: Arc<dyn Hdc>) -> Self {
        Self {
            hdc,
            names: Mutex::new(HashMap::new()),
            #[cfg(test)]
            plain: false,
        }
    }

    fn list(&self) -> Result<Vec<DocumentRow>, OperatorError> {
        let dir = quote(DOWNLOAD_DIR);
        let out = run(
            self.hdc.as_ref(),
            &format!("for f in {dir}/* {dir}/.*; do [ -f \"$f\" ] && stat -c '%i %n' \"$f\"; done"),
            HDC_WITHIN,
        )?;
        Ok(parse_listing(&out))
    }

    /// The path's inode and sha256, or `None` where nothing is.
    fn stat(&self, name: &str) -> Result<Option<(u64, String)>, OperatorError> {
        let path = quote(&format!("{DOWNLOAD_DIR}/{name}"));
        let out = run(
            self.hdc.as_ref(),
            &format!(
                "if [ -f {path} ]; then stat -c '%i' {path}; sha256sum {path}; \
                 elif [ -e {path} ]; then echo other; else echo absent; fi"
            ),
            HDC_WITHIN,
        )?;
        let mut lines = out.lines();
        match lines.next().map(str::trim) {
            Some("absent") => Ok(None),
            Some("other") => Err(OperatorError::new(
                "failed",
                format!("{name:?} in Download is not a file"),
            )),
            Some(inode) => {
                let inode = inode
                    .parse()
                    .map_err(|_| OperatorError::new("failed", format!("stat said {inode:?}")))?;
                let digest = lines
                    .next()
                    .and_then(|line| line.split_whitespace().next())
                    .unwrap_or_default()
                    .to_string();
                Ok(Some((inode, digest)))
            }
            None => Err(OperatorError::new("failed", "stat said nothing")),
        }
    }

    /// Sends `text` to `name` and returns what landed there.
    fn send(&self, name: &str, text: &str) -> Result<(u64, bool), OperatorError> {
        let local = tempfile::NamedTempFile::new()
            .map_err(|err| OperatorError::new("failed", format!("temp file: {err}")))?;
        std::fs::write(local.path(), text.as_bytes())
            .map_err(|err| OperatorError::new("failed", format!("temp file: {err}")))?;
        self.hdc
            .send(local.path(), &format!("{DOWNLOAD_DIR}/{name}"), SEND_WITHIN)?;
        match self.stat(name)? {
            Some((inode, digest)) => Ok((inode, digest == sha256_hex(text.as_bytes()))),
            None => Err(OperatorError::new(
                "failed",
                format!("{name:?} is not in Download after sending it"),
            )),
        }
    }

    /// The name fixture `id` was made as.
    fn recorded(&self, id: u64) -> Result<String, OperatorError> {
        self.names
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&id)
            .cloned()
            .ok_or_else(|| OperatorError::new("not_found", "no document of this session"))
    }
}

impl Documents for HarmonyDownloads {
    fn baseline(&self) -> Result<Baseline, OperatorError> {
        Ok(Baseline::Rows(
            self.list()?
                .into_iter()
                .map(|row| row.id)
                .collect::<HashSet<_>>(),
        ))
    }

    fn named(&self, name: &str) -> Result<Vec<DocumentRow>, OperatorError> {
        Ok(self
            .stat(name)?
            .map(|(id, _)| DocumentRow {
                id,
                name: name.to_string(),
                owner: None,
            })
            .into_iter()
            .collect())
    }

    fn row(&self, id: u64) -> Result<Option<DocumentRow>, OperatorError> {
        Ok(self.list()?.into_iter().find(|row| row.id == id))
    }

    fn create(&self, name: &str, text: &str) -> Result<DocumentRow, OperatorError> {
        if name.is_empty() || name.contains('/') {
            return Err(OperatorError::new(
                "usage",
                "a document name is one path segment",
            ));
        }
        // The shell can neither create exclusively nor rename in Download, so the path is one
        // no one else can know: a file another writer made there in the moment between the
        // check and the send is the only one a send could replace.
        #[cfg(test)]
        let name = if self.plain {
            name.to_string()
        } else {
            disk_name(name)
        };
        #[cfg(not(test))]
        let name = disk_name(name);
        if self.stat(&name)?.is_some() {
            return Err(OperatorError::new(
                "failed",
                format!("{name:?} is already in Download"),
            ));
        }
        let before: HashSet<u64> = self.list()?.into_iter().map(|row| row.id).collect();
        let (id, landed) = self.send(&name, text)?;
        // Anything but a fresh file of what was sent is reported and left, never removed.
        if !landed || before.contains(&id) {
            return Err(OperatorError::new(
                "failed",
                format!("{name:?} in Download is not the file that was sent; it was left in place"),
            ));
        }
        self.names
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(id, name.clone());
        Ok(DocumentRow {
            id,
            name,
            owner: None,
        })
    }

    fn write(&self, id: u64, text: &str) -> Result<(), OperatorError> {
        let name = self.recorded(id)?;
        // Re-proved right before the send, which replaces whatever holds the path.
        match self.stat(&name)? {
            Some((now, _)) if now == id => {}
            None => {
                return Err(OperatorError::new(
                    "not_found",
                    "the document is no longer in Download",
                ));
            }
            Some(_) => {
                return Err(OperatorError::new(
                    "failed",
                    format!("{name:?} is another file now; it was not written"),
                ));
            }
        }
        match self.send(&name, text)? {
            (now, true) if now == id => Ok(()),
            (now, _) if now != id => Err(OperatorError::new(
                "failed",
                format!("{name:?} was replaced while it was written"),
            )),
            _ => Err(OperatorError::new(
                "failed",
                format!("{name:?} does not read what was written"),
            )),
        }
    }

    fn remove(&self, id: u64) -> Result<(), OperatorError> {
        let Ok(name) = self.recorded(id) else {
            return Ok(());
        };
        let path = quote(&format!("{DOWNLOAD_DIR}/{name}"));
        // The inode check and the unlink in one shell call: the narrowest window hdc allows.
        let out = run(
            self.hdc.as_ref(),
            &format!(
                "if ! i=$(stat -c '%i' {path} 2>/dev/null); then echo absent; \
                 elif [ \"$i\" = {id} ]; then rm -f {path} && echo removed; else echo kept; fi"
            ),
            HDC_WITHIN,
        )?;
        let forget = || {
            self.names
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .remove(&id);
        };
        match out.lines().next().map(str::trim) {
            Some("absent") => {
                forget();
                Ok(())
            }
            Some("removed") if self.stat(&name)?.is_none() => {
                forget();
                Ok(())
            }
            Some("kept") => {
                forget();
                Err(OperatorError::new(
                    "failed",
                    format!("{name:?} is another file now; it was left in place"),
                ))
            }
            _ => Err(OperatorError::new(
                "failed",
                format!("{name:?} is still in Download after its delete"),
            )),
        }
    }

    fn grant(&self, id: u64) -> String {
        let names = self
            .names
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        names
            .get(&id)
            .map(|name| format!("{DOWNLOAD_URI}/{name}"))
            .unwrap_or_default()
    }

    fn removes_saves(&self) -> bool {
        true
    }

    fn place(&self, grant: &str) -> Placed {
        let decoded = super::android::percent_decode(grant);
        let Some(name) = decoded.strip_prefix(&format!("{DOWNLOAD_URI}/")) else {
            return Placed::Elsewhere;
        };
        if name.is_empty() || name.contains('/') {
            return Placed::Elsewhere;
        }
        match self.stat(name) {
            Ok(Some((id, _))) => Placed::Row(id),
            _ => Placed::Elsewhere,
        }
    }

    fn adopt(&self, id: u64, name: &str) {
        self.names
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .entry(id)
            .or_insert_with(|| name.to_string());
    }
}

#[cfg(test)]
#[path = "harmony_tests.rs"]
mod tests;
