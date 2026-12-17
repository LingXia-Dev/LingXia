//! Page orientation locks and screen change notifications.

use crate::i18n::{js_error, js_invalid_parameter_error};
use lingxia_platform::traits::prelude::*;
use lxapp::{LxApp, OrientationConfig, publish_app_event};
use rong::JSResult;

pub(crate) const DEVICE_ORIENTATION_CHANGE_EVENT: &str = "DeviceOrientationChange";
const ORIENTATION_PORTRAIT: &str = "portrait";
const ORIENTATION_LANDSCAPE: &str = "landscape";

fn normalize_orientation_value(value: &str) -> Option<&'static str> {
    match value {
        "portrait" | "reverse-portrait" => Some(ORIENTATION_PORTRAIT),
        "landscape" | "reverse-landscape" => Some(ORIENTATION_LANDSCAPE),
        _ => None,
    }
}

fn emit_orientation_change_event(appid: &str, value: &str) {
    let payload = format!(r#"{{"value":"{}"}}"#, value);
    let _ = publish_app_event(appid, DEVICE_ORIENTATION_CHANGE_EVENT, Some(payload));
}

#[inline]
fn should_emit_orientation_event_after_set() -> bool {
    // iOS/Harmony may not deliver a host orientation callback immediately after
    // page.orientation.lock, so notify screen watchers to reread the geometry.
    // Android already emits orientation events from Activity callbacks; emitting
    // again here would create duplicate events.
    cfg!(target_os = "ios") || cfg!(target_os = "macos") || cfg!(target_env = "ohos")
}

/// The lock or declared orientation the current page resolves to; `None` when
/// it follows the screen.
fn resolved_orientation(lxapp: &LxApp) -> Option<&'static str> {
    let current_path = lxapp.peek_current_page_path().unwrap_or_default();
    let current = if current_path.is_empty() {
        lxapp.get_app_orientation()
    } else {
        lxapp.get_page_orientation(&current_path)
    };
    normalize_orientation_value(current.to_label())
}

/// Place or remove (`None`) `page`'s orientation lock: `portrait` or
/// `landscape`. It applies while the page is current and ends at its unload.
pub(crate) fn apply_page_orientation_lock(
    lxapp: &LxApp,
    page: &lxapp::PageInstance,
    orientation: Option<String>,
) -> JSResult<()> {
    let lock = match orientation.as_deref() {
        None => None,
        Some(value @ ("portrait" | "landscape")) => OrientationConfig::from_label(value),
        Some(other) => {
            return Err(js_invalid_parameter_error(format!(
                "Invalid orientation value: {other} (expected portrait or landscape)"
            )));
        }
    };
    page.set_orientation_lock(lock);

    lxapp
        .platform
        .update_orientation_ui(lxapp.appid.clone())
        .map_err(js_error)?;

    // A page that follows the screen waits for the host's report: the screen
    // size read here predates the window turning.
    if should_emit_orientation_event_after_set()
        && let Some(value) = resolved_orientation(lxapp)
    {
        emit_orientation_change_event(&lxapp.appid, value);
    }

    Ok(())
}
