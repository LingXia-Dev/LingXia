//! Host-only cross-lxapp management and app-window capture.
//! The `Automation` root checks the `host` privilege before exposing these
//! unforgeable drivers.
//! macOS is the reference platform where every capability is live.

use crate::page::png_dimensions;
use crate::resolve::{json_to_js, resolve_lxapp_by_id};
use crate::{auto_err, require_host_context};
use base64::{Engine as _, engine::general_purpose};
use lxapp::{LxApp, LxAppStartupOptions};
use rong::{
    FromJSObject, HostError, IntoJSObject, JSContext, JSResult, JSValue, function::Optional,
    js_class, js_method,
};
use serde_json::json;

pub(crate) fn illegal_ctor() -> rong::RongJSError {
    HostError::new(rong::error::E_ILLEGAL_CONSTRUCTOR, "Use lx.automation()").into()
}

pub(crate) fn to_js<T: serde::Serialize>(ctx: &JSContext, value: &T) -> JSResult<JSValue> {
    let json =
        serde_json::to_value(value).map_err(|err| crate::error::internal(err.to_string()))?;
    json_to_js(ctx, &crate::resolve::camel_keys(json))
}

fn parse_open_channel(raw: Option<&str>) -> JSResult<lxapp::Channel> {
    lxapp::parse_optional_channel(raw).map_err(auto_err)
}

/// Self-targeted lifecycle ops run teardown from inside the calling app's own
/// logic runtime (same re-entrancy hazard `eval` guards against). Reject them.
/// A host automation context has no self lxapp and runs on its own worker, so
/// nothing is re-entrant there.
pub(crate) fn reject_self(ctx: &JSContext, target: &LxApp, verb: &str) -> JSResult<()> {
    let caller = match LxApp::from_ctx(ctx) {
        Ok(caller) => caller,
        Err(_) if crate::host_automation_authority(ctx).is_some() => return Ok(()),
        Err(err) => return Err(err),
    };
    if target.appid == caller.appid {
        return Err(crate::error::invalid_arg(format!(
            "cannot {verb} the calling app from its own logic runtime; \
             target a different app (self-exit: lx.control.exit())"
        )));
    }
    Ok(())
}

// ===================== LxAppManager =====================

#[js_class(clone)]
pub(crate) struct JSLxAppManager {}

impl JSLxAppManager {
    pub(crate) fn new() -> Self {
        Self {}
    }
}

#[derive(FromJSObject, Default)]
struct AppOpt {
    app: Option<String>,
}

#[derive(FromJSObject)]
struct OpenOpt {
    #[js_name = "appId"]
    appid: String,
    path: Option<String>,
    channel: Option<String>,
}

#[derive(Debug, Clone, IntoJSObject)]
struct JSOpenResult {
    #[js_name = "appId"]
    appid: String,
    path: String,
}

#[derive(FromJSObject)]
struct ApplinkOpt {
    url: JSValue,
}

#[derive(Debug, Clone, IntoJSObject)]
struct JSApplinkResult {
    accepted: bool,
    code: i32,
}

fn app_ref(app: &Option<String>) -> &str {
    app.as_deref().unwrap_or("current")
}

#[js_class(rename = "LxAppManager")]
impl JSLxAppManager {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(illegal_ctor())
    }

    #[js_method]
    async fn list(&self, ctx: JSContext) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        let apps = lxapp::list_lxapps()
            .into_iter()
            .map(|info| serde_json::to_value(info).map(crate::js_payload::runtime_info))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| auto_err(err.to_string()))?;
        // `runtime_info` already renamed fixed struct fields while preserving `logicFeatures` dictionary keys.
        json_to_js(&ctx, &serde_json::Value::Array(apps))
    }

    #[js_method]
    async fn current(&self, ctx: JSContext) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        let (appid, path, _) = lxapp::get_current_lxapp();
        to_js(&ctx, &json!({ "appId": appid, "currentPage": path }))
    }

    /// Inject an App Link (`lxdev host applink`). Resolves when accepted, not
    /// when navigation finishes.
    #[js_method]
    async fn applink(&self, ctx: JSContext, options: ApplinkOpt) -> JSResult<JSApplinkResult> {
        require_host_context(&ctx)?;
        let url = crate::resolve::url_text(options.url, "url")?;
        let url = url.trim();
        if url.is_empty() {
            return Err(crate::error::invalid_arg("url must not be empty"));
        }
        match lingxia_service::applink::deliver(url) {
            1 => Ok(JSApplinkResult {
                accepted: true,
                code: 1,
            }),
            0 => Err(crate::error::invalid_arg(
                "not an https URL, or host is not in appLinks.hosts",
            )),
            _ => Err(crate::error::invalid_arg(
                "malformed /lxapp/* URL (or no handler registered)",
            )),
        }
    }

    #[js_method]
    async fn open(&self, ctx: JSContext, options: OpenOpt) -> JSResult<JSOpenResult> {
        require_host_context(&ctx)?;
        let channel = parse_open_channel(options.channel.as_deref())?;
        let app = lxapp::open_lxapp(
            &options.appid,
            LxAppStartupOptions::new(options.path.as_deref().unwrap_or(""))
                .set_release_type(channel),
        )
        .map_err(|err| auto_err(err.to_string()))?;
        Ok(JSOpenResult {
            appid: app.appid.clone(),
            path: app.initial_route(),
        })
    }

    #[js_method]
    async fn close(&self, ctx: JSContext, options: Optional<AppOpt>) -> JSResult<()> {
        require_host_context(&ctx)?;
        let options = options.0.unwrap_or_default();
        let app = resolve_lxapp_by_id(app_ref(&options.app))?;
        reject_self(&ctx, &app, "close")?;
        lxapp::close_lxapp(&app.appid).map_err(|err| auto_err(err.to_string()))
    }

    #[js_method]
    async fn restart(&self, ctx: JSContext, options: Optional<AppOpt>) -> JSResult<()> {
        require_host_context(&ctx)?;
        let options = options.0.unwrap_or_default();
        let app = resolve_lxapp_by_id(app_ref(&options.app))?;
        reject_self(&ctx, &app, "restart")?;
        lxapp::restart_lxapp(&app.appid).map_err(|err| auto_err(err.to_string()))
    }

    #[js_method]
    async fn uninstall(&self, ctx: JSContext, options: Optional<AppOpt>) -> JSResult<()> {
        require_host_context(&ctx)?;
        let options = options.0.unwrap_or_default();
        let app = resolve_lxapp_by_id(app_ref(&options.app))?;
        reject_self(&ctx, &app, "uninstall")?;
        lxapp::uninstall_lxapp(&app.appid).map_err(|err| auto_err(err.to_string()))
    }

    /// Enumerate the host app's windows (`lxdev host windows`).
    #[js_method]
    async fn windows(&self, ctx: JSContext) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        use lingxia_platform::traits::prelude::*;
        let platform = lxapp::get_platform()
            .ok_or_else(|| crate::error::invalid_state("platform is not initialized"))?;
        let windows = platform
            .list_app_windows()
            .await
            .map_err(|err| auto_err(err.to_string()))?;
        to_js(&ctx, &windows)
    }

    /// PNG screenshot of a host app window (`lxdev host screenshot`);
    /// defaults to the session's focused/main window.
    #[js_method]
    async fn screenshot(
        &self,
        ctx: JSContext,
        options: Optional<WindowOpt>,
    ) -> JSResult<JSAppScreenshot> {
        require_host_context(&ctx)?;
        let options = options.0.unwrap_or_default();
        use lingxia_platform::traits::prelude::*;
        let platform = lxapp::get_platform()
            .ok_or_else(|| crate::error::invalid_state("platform is not initialized"))?;
        let bytes = platform
            .take_app_screenshot(options.window.as_deref())
            .await
            .map_err(|err| auto_err(err.to_string()))?;
        let (width, height, base64) = tokio::task::spawn_blocking(move || {
            // These hosts run specs on QuickJS, where unfiltering a phone screenshot byte by byte takes seconds.
            #[cfg(any(target_os = "android", target_os = "windows"))]
            let bytes = lingxia_platform::traits::screenshot::unfiltered_png(bytes);
            let (width, height) = png_dimensions(&bytes).unwrap_or((0, 0));
            let base64 = general_purpose::STANDARD.encode(&bytes);
            (width, height, base64)
        })
        .await
        .map_err(|err| auto_err(format!("screenshot encode worker failed: {err}")))?;
        Ok(JSAppScreenshot {
            format: "png".to_string(),
            base64,
            width,
            height,
        })
    }
}

// ===================== DeviceDriver =====================

#[js_class(clone)]
pub(crate) struct JSDeviceDriver {}

impl JSDeviceDriver {
    pub(crate) fn new() -> Self {
        Self {}
    }
}

#[derive(FromJSObject)]
struct DeviceSetOpt {
    /// Device preset id (see `list()`); omit to keep the current device.
    id: Option<String>,
    /// Adaptive preset instead of an id: "phone" | "fold" | "trifold" | "pad" | "desktop".
    preset: Option<String>,
    /// Posture of a folding device: "outer" | "open" | "dual" | "tabletop".
    posture: Option<String>,
    /// "portrait" | "landscape"; the same as `landscape`.
    orientation: Option<String>,
    /// Force landscape (`true`) or portrait (`false`); omit to use the
    /// runner's normal device-selection behavior.
    landscape: Option<bool>,
    /// Simulated appearance: "auto" | "light" | "dark"; omit to keep.
    appearance: Option<String>,
    /// Simulated system text size as a factor of the default (1.3, 2); omit to keep.
    #[js_name = "textScale"]
    text_scale: Option<f64>,
    /// Simulated contrast: "standard" | "high"; omit to keep.
    contrast: Option<String>,
}

#[js_class(rename = "DeviceDriver")]
impl JSDeviceDriver {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(illegal_ctor())
    }

    /// The device presets the host runner offers.
    #[js_method]
    async fn list(&self, ctx: JSContext) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        let entries = lxapp::device::device_list().map_err(auto_err)?;
        to_js(&ctx, &entries)
    }

    /// The currently selected device and orientation.
    #[js_method]
    async fn get(&self, ctx: JSContext) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        let state = lxapp::device::device_get().map_err(auto_err)?;
        to_js(&ctx, &state)
    }

    /// Update the simulated environment; only provided fields change.
    #[js_method]
    async fn set(&self, ctx: JSContext, options: DeviceSetOpt) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        let (id, posture, landscape) = lxapp::device::adaptive_device_target(
            options.id,
            options.preset.as_deref(),
            options.posture,
            options.orientation.as_deref(),
            options.landscape,
        )
        .map_err(auto_err)?;
        let change = lxapp::device::DeviceChange {
            id,
            landscape,
            appearance: options
                .appearance
                .as_deref()
                .map(str::parse)
                .transpose()
                .map_err(auto_err)?,
            text_scale: options.text_scale,
            contrast: options
                .contrast
                .as_deref()
                .map(str::parse)
                .transpose()
                .map_err(auto_err)?,
            posture,
        };
        if change.is_empty() {
            return Err(crate::error::invalid_arg(
                "set requires at least one of id, preset, posture, orientation, landscape, appearance, textScale, contrast",
            ));
        }
        let state = lxapp::device::device_set(change).await.map_err(auto_err)?;
        to_js(&ctx, &state)
    }
}

// ===================== shared window option / screenshot payload =====================

#[derive(FromJSObject, Default)]
struct WindowOpt {
    window: Option<String>,
}

#[derive(Debug, Clone, IntoJSObject)]
struct JSAppScreenshot {
    format: String,
    base64: String,
    width: u32,
    height: u32,
}
