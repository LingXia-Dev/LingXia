use crate::authorization::{self, LogicRoute};
use crate::i18n::{
    js_internal_error, js_invalid_parameter_error, js_refused_error, js_service_unavailable_error,
};
use lingxia_platform::traits::prelude::*;
use lingxia_platform::traits::screenshot::ScreenshotQuality;
use lingxia_service::storage;
use lxapp::LxApp;
use rong::function::Optional;
use rong::{FromJSObject, IntoJSObject, JSContext, JSResult, JSValue};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Default, FromJSObject)]
#[ts_skip]
struct JSAppScreenshotOptions {
    /// Platform-specific window id (desktop only). Omitted: the platform
    /// captures the key/main window (desktop) or the sole window (mobile).
    #[js_name = "windowId"]
    window_id: Option<String>,
    /// Quality preset: `"low"` (default), `"medium"`, or `"high"`.
    quality: Option<String>,
}

#[derive(Debug, Clone, IntoJSObject)]
#[ts_skip]
struct JSAppScreenshotResult {
    #[js_name = "path"]
    temp_file_path: String,
    width: u32,
    height: u32,
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_api(ctx)
}

rong::js_api! {
    fn register_api(ctx) {
        namespace ControlApi = crate::namespace::control(ctx)?;
        fn screenshot(
            ts_params = "options?: ScreenshotOptions",
            ts_return = "Promise<ScreenshotResult>"
        ) = app_screenshot;
    }
}

fn parse_quality(options: Option<&JSAppScreenshotOptions>) -> JSResult<ScreenshotQuality> {
    let Some(raw) = options.and_then(|opts| opts.quality.as_deref()) else {
        return Ok(ScreenshotQuality::Low);
    };
    match raw {
        "low" => Ok(ScreenshotQuality::Low),
        "medium" => Ok(ScreenshotQuality::Medium),
        "high" => Ok(ScreenshotQuality::High),
        other => Err(js_invalid_parameter_error(format!(
            "screenshot options.quality must be 'low', 'medium', or 'high', got '{other}'"
        ))),
    }
}

/// Capture the host app's window as an image (`'low'` compact JPEG by default).
///
/// App-level semantics, one level above any page/WebView capture: the image
/// is what the user sees of the whole app — host-drawn navigation chrome,
/// native overlays, and every composited WebView, not just this lxapp's web
/// content, other lxapps' UI included.
///
/// @throws {E_PERMISSION_DENIED} From an lxapp other than the Control app.
/// @throws {E_QUOTA} The output would pass the temporary storage limit: `reason` `'storageQuotaExceeded'`, `data` a `StorageQuotaErrorData`.
/// @throws {E_IO} The window could not be captured, or the device is full: `reason` `'storageFull'`, `data` a `StorageFullErrorData`.
async fn app_screenshot(
    ctx: JSContext,
    options: Optional<JSValue>,
) -> JSResult<JSAppScreenshotResult> {
    let invocation = authorization::require(&ctx, LogicRoute::AppScreenshot)?;
    let lxapp = invocation.lxapp();

    let options = options
        .0
        .filter(|value| !value.is_undefined() && !value.is_null())
        .map(|value| value.to_rust::<JSAppScreenshotOptions>())
        .transpose()
        .map_err(|error| error.at_argument(1))?;
    let quality = parse_quality(options.as_ref())?;
    let window_id = options.and_then(|options| options.window_id);
    let platform = lxapp::get_platform()
        .ok_or_else(|| js_service_unavailable_error("platform is not initialized"))?;
    let shot = platform
        .take_app_screenshot_with_quality(window_id.as_deref(), quality)
        .await
        .map_err(|error| js_refused_error(lingxia_error::code::IO, error))?;

    let path = generate_output_path(&lxapp.temp_dir, shot.quality)?;
    let write_path = path.clone();
    let bytes = shot.bytes;
    tokio::task::spawn_blocking(move || fs::write(&write_path, &bytes))
        .await
        .map_err(|err| js_internal_error(format!("screenshot write worker failed: {err}")))?
        .map_err(|err| {
            let _ = fs::remove_file(&path);
            crate::fs::storage::write_error_to_js(
                err,
                &format!("screenshot failed to write {}", path.display()),
            )
        })?;
    ensure_temp_output_quota(&lxapp, &path)?;

    let uri = lxapp
        .to_uri(&path)
        .ok_or_else(|| js_internal_error("screenshot failed to convert path to lx:// uri"))?
        .into_string();

    Ok(JSAppScreenshotResult {
        temp_file_path: uri,
        width: shot.width,
        height: shot.height,
    })
}

fn generate_output_path(cache_root: &Path, quality: ScreenshotQuality) -> JSResult<PathBuf> {
    let base_dir = cache_root.join("app-screenshot");
    fs::create_dir_all(&base_dir).map_err(|err| {
        js_internal_error(format!(
            "Failed to prepare directory {}: {}",
            base_dir.display(),
            err
        ))
    })?;

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    Ok(base_dir.join(format!("lx_{timestamp}.{}", quality.extension())))
}

fn ensure_temp_output_quota(lxapp: &LxApp, path: &Path) -> JSResult<()> {
    let size = storage::path_size(path);
    storage::ensure_temp_quota(&lxapp.temp_dir, path, size)
        .map_err(crate::fs::storage::quota_error_to_js)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_quality_is_low() {
        assert_eq!(parse_quality(None).unwrap(), ScreenshotQuality::Low);
    }

    #[test]
    fn parses_all_quality_presets() {
        for (raw, expected) in [
            ("low", ScreenshotQuality::Low),
            ("medium", ScreenshotQuality::Medium),
            ("high", ScreenshotQuality::High),
        ] {
            let opts = JSAppScreenshotOptions {
                window_id: None,
                quality: Some(raw.to_string()),
            };
            assert_eq!(parse_quality(Some(&opts)).unwrap(), expected);
        }
    }

    #[test]
    fn rejects_invalid_quality() {
        let opts = JSAppScreenshotOptions {
            window_id: None,
            quality: Some("ultra".into()),
        };
        assert!(parse_quality(Some(&opts)).is_err());
    }
}
