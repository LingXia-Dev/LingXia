//! Dev-only system dialog answer booking and normalized native request recording.
//!
//! Compiled only when the `system-answer` feature is enabled (development / test
//! runtime builds). Release builds omit this module entirely so no production
//! binary contains a bypass around OS dialogs.
//!
//! Platform implementations construct their real native request (Android Intent
//! extras, iOS `PHPickerConfiguration`, macOS `NSOpenPanel`, `rfd::AsyncFileDialog`,
//! Harmony picker options) first, call [`record`] with the normalized view of
//! what would be sent to the OS, and then call [`take`] immediately before
//! presenting the OS UI.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::{LazyLock, Mutex};

/// A booked response for a system UI dialog (`pick.file`, `openFile`,
/// `pick.media`, `pick.capture`, `pick.code`, `share`, `openExternal`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemDialogAnswer {
    /// Paths (typically staged into the app's managed storage) returned by a picker.
    #[serde(default)]
    pub files: Vec<String>,
    /// User cancelled / dismissed the system UI.
    #[serde(default)]
    pub cancel: bool,
    /// OS permission was denied (`E_PERMISSION_DENIED`).
    #[serde(default)]
    pub denied: bool,
    /// Selection exceeded the caller's count/size limit (`E_INVALID_ARG`).
    #[serde(default)]
    pub over_limit: bool,
    /// Optional decoded/text payload (e.g. for `pick.code` when bypassing image decode).
    #[serde(default)]
    pub text: Option<String>,
}

/// A normalized snapshot of the native request a platform constructed right
/// before presenting a system dialog.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedSystemRequest {
    pub kind: String,
    pub platform: String,
    pub request: Value,
}

#[derive(Default)]
struct Registry {
    booked: HashMap<String, VecDeque<SystemDialogAnswer>>,
    recorded: Vec<RecordedSystemRequest>,
}

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(Mutex::default);

/// Queue `answer` for the next system dialog of `kind`.
pub fn book(kind: impl Into<String>, answer: SystemDialogAnswer) {
    let mut reg = REGISTRY.lock().unwrap();
    reg.booked.entry(kind.into()).or_default().push_back(answer);
}

/// Pop the next booked answer for `kind`, if any.
pub fn take(kind: &str) -> Option<SystemDialogAnswer> {
    let mut reg = REGISTRY.lock().unwrap();
    let queue = reg.booked.get_mut(kind)?;
    let answer = queue.pop_front();
    if queue.is_empty() {
        reg.booked.remove(kind);
    }
    answer
}

/// Record the normalized native request constructed by the platform immediately
/// before presenting the OS UI.
pub fn record(kind: impl Into<String>, request: Value) {
    let mut reg = REGISTRY.lock().unwrap();
    reg.recorded.push(RecordedSystemRequest {
        kind: kind.into(),
        platform: crate::os_id().to_string(),
        request,
    });
}

/// Read recorded requests (optionally filtered by `kind`), optionally clearing them.
pub fn requests(kind: Option<&str>, clear: bool) -> Vec<RecordedSystemRequest> {
    let mut reg = REGISTRY.lock().unwrap();
    let out: Vec<RecordedSystemRequest> = reg
        .recorded
        .iter()
        .filter(|entry| kind.is_none_or(|k| entry.kind == k))
        .cloned()
        .collect();
    if clear {
        if let Some(k) = kind {
            reg.recorded.retain(|entry| entry.kind != k);
        } else {
            reg.recorded.clear();
        }
    }
    out
}

/// Clear all booked answers and recorded requests.
pub fn clear() {
    let mut reg = REGISTRY.lock().unwrap();
    reg.booked.clear();
    reg.recorded.clear();
}
