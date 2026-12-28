//! Built-in LingXia Runner Inspector (shared GPU page + in-process telemetry hub).
//!
//! Only compiled when the `devtool` feature is enabled.

mod controller;
mod hub;
mod mocks;

pub use controller::InspectorSession;
pub use hub::{
    INSPECTOR_APPID, InspectorHub, LogEntry, LogFilter, NetFilter, NetworkEntry, UiPrefs,
};
pub use mocks::{MockClient, set_mock_client};

#[cfg(target_os = "android")]
pub(crate) use lingxia_view_android::lingxia_view;
#[cfg(any(target_os = "ios", target_os = "macos"))]
pub(crate) use lingxia_view_apple::lingxia_view;
#[cfg(target_env = "ohos")]
pub(crate) use lingxia_view_harmony::lingxia_view;
#[cfg(windows)]
pub(crate) use lingxia_view_windows::lingxia_view;

use lingxia_view::session::logic::ToView;
use lingxia_view::session::state::StateWrite;
use serde_json::Value;
use std::sync::{Arc, Mutex};

/// Compiled GPU page bundle for the Inspector (`crates/lingxia/inspector/build.mjs`).
pub const MODULE: &str = include_str!("page.js");

/// Platform clipboard writer invoked by Inspector copy actions (URL, cURL, JSON, log).
pub type ClipboardWriter = Arc<dyn Fn(&str) + Send + Sync>;

static CLIPBOARD_WRITER: Mutex<Option<ClipboardWriter>> = Mutex::new(None);

/// Register the host clipboard writer (called by macOS/Windows runner hosts).
pub fn set_clipboard_writer(writer: ClipboardWriter) {
    *CLIPBOARD_WRITER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(writer);
}

fn clipboard_writer() -> Option<ClipboardWriter> {
    CLIPBOARD_WRITER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

/// Host surface hosting the Inspector GPU page.
pub trait InspectorSurface: Send + Sync {
    fn write_state(&self, write: StateWrite);
    fn send(&self, message: ToView);
}

/// Start background log and View-fetch telemetry capture. Idempotent.
/// Ensures `LogManager` is initialized first so early startup `Info`/`Debug` logs are never missed.
pub fn start() {
    crate::logging::init();
    InspectorHub::global().start_ingestion();
}

/// Forward a live network event (from `lingxia_network_dev::observer`) into the Inspector hub.
pub fn ingest_network_event(event: Value) {
    InspectorHub::global().ingest_network_event(event);
}

/// Attach a new Inspector GPU page session to the shared hub.
pub fn attach_session(surface: Arc<dyn InspectorSurface>) -> Arc<InspectorSession> {
    crate::logging::init();
    let hub = InspectorHub::global();
    hub.start_ingestion();
    InspectorSession::attach(hub, clipboard_writer(), surface)
}

/// Resolve an inline `inspector://image/<request_id>` preview byte buffer for `<image>` rendering.
pub fn load_inspector_image(source: &str) -> Result<Vec<u8>, String> {
    let Some(rest) = source
        .strip_prefix("inspector:")
        .and_then(|s| s.strip_prefix("//image/"))
    else {
        return Err("E_INVALID_ARG: unsupported inspector image source".into());
    };
    let id = rest.split(['?', '#']).next().unwrap_or(rest);
    if id.is_empty() {
        return Err("E_INVALID_ARG: missing inspector image id".into());
    }
    InspectorHub::global()
        .get_response_image(id)
        .map(|bytes| (*bytes).clone())
        .ok_or_else(|| "E_NOT_FOUND: image preview is no longer in buffer".into())
}
