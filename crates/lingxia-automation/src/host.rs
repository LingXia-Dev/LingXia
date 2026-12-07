//! Host-only cross-lxapp management, browser tabs, and app-window capture.
//! The `Automation` root checks the `host` privilege before exposing these
//! unforgeable drivers.
//! macOS is the reference platform where every capability is live.

use crate::browser::{self, resolve_tab_id};
use crate::page::png_dimensions;
use crate::resolve::{json_to_js, resolve_lxapp_by_id};
use crate::{auto_err, require_host_context};
use base64::{Engine as _, engine::general_purpose};
use lxapp::{LxApp, LxAppStartupOptions};
use rong::{
    Class, FromJSObject, HostError, IntoJSObject, JSContext, JSObject, JSResult, JSValue,
    function::Optional, js_class, js_method,
};
use serde_json::json;
use std::time::Duration;

fn illegal_ctor() -> rong::RongJSError {
    HostError::new(rong::error::E_ILLEGAL_CONSTRUCTOR, "Use lx.automation()").into()
}

fn to_js<T: serde::Serialize>(ctx: &JSContext, value: &T) -> JSResult<JSValue> {
    let json = serde_json::to_value(value).map_err(|err| auto_err(err.to_string()))?;
    json_to_js(ctx, &browser::camel_keys(json))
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
        return Err(auto_err(format!(
            "cannot {verb} the calling app from its own logic runtime; \
             target a different app (self-exit: lx.host.exit())"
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
    url: String,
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
        let url = options.url.trim();
        if url.is_empty() {
            return Err(auto_err("url must not be empty"));
        }
        match lingxia_service::applink::deliver(url) {
            1 => Ok(JSApplinkResult {
                accepted: true,
                code: 1,
            }),
            0 => Err(auto_err(
                "not an https URL, or host is not in appLinks.hosts",
            )),
            _ => Err(auto_err(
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

    /// Enumerate the host app's windows (`lxdev lxapp windows`).
    #[js_method]
    async fn windows(&self, ctx: JSContext) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        use lingxia_platform::traits::screenshot::AppScreenshot;
        let platform =
            lxapp::get_platform().ok_or_else(|| auto_err("platform is not initialized"))?;
        let windows = platform
            .list_app_windows()
            .await
            .map_err(|err| auto_err(err.to_string()))?;
        to_js(&ctx, &windows)
    }

    /// PNG screenshot of a host app window (`lxdev lxapp screenshot`);
    /// defaults to the session's focused/main window.
    #[js_method]
    async fn screenshot(
        &self,
        ctx: JSContext,
        options: Optional<WindowOpt>,
    ) -> JSResult<JSAppScreenshot> {
        require_host_context(&ctx)?;
        let options = options.0.unwrap_or_default();
        use lingxia_platform::traits::screenshot::AppScreenshot;
        let platform =
            lxapp::get_platform().ok_or_else(|| auto_err("platform is not initialized"))?;
        let bytes = platform
            .take_app_screenshot(options.window.as_deref())
            .await
            .map_err(|err| auto_err(err.to_string()))?;
        // These hosts run specs on QuickJS, where unfiltering a phone screenshot byte by byte takes seconds.
        #[cfg(any(target_os = "android", target_os = "windows"))]
        let bytes = lingxia_platform::traits::screenshot::unfiltered_png(bytes);
        let (width, height) = png_dimensions(&bytes).unwrap_or((0, 0));
        Ok(JSAppScreenshot {
            format: "png".to_string(),
            base64: general_purpose::STANDARD.encode(&bytes),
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
            return Err(auto_err(
                "set requires at least one of id, preset, posture, orientation, landscape, appearance, textScale, contrast",
            ));
        }
        let state = lxapp::device::device_set(change).await.map_err(auto_err)?;
        to_js(&ctx, &state)
    }
}

// ===================== BrowserDriver =====================

#[js_class(clone)]
pub(crate) struct JSBrowserDriver {}

impl JSBrowserDriver {
    pub(crate) fn new() -> Self {
        Self {}
    }
}

#[derive(FromJSObject)]
struct BrowserOpenOpt {
    url: String,
    tab: Option<String>,
}

#[derive(FromJSObject, Default)]
struct TabOpt {
    tab: Option<String>,
}

#[derive(FromJSObject)]
struct BrowserEvalOpt {
    js: String,
    tab: Option<String>,
    /// After the eval, wait for a navigation it triggers.
    #[js_name = "waitNavigation"]
    wait_navigation: Option<bool>,
    /// With `waitNavigation`, wait until the load completes.
    complete: Option<bool>,
    #[js_name = "timeoutMs"]
    timeout_ms: Option<u64>,
}

#[derive(FromJSObject)]
struct BrowserQueryOpt {
    css: String,
    tab: Option<String>,
    #[js_name = "maxText"]
    max_text: Option<usize>,
    /// Return untruncated text/value (ignores `maxText`).
    full: Option<bool>,
}

/// Exactly one condition field must be set.
#[derive(FromJSObject)]
struct BrowserWaitOpt {
    loaded: Option<bool>,
    exists: Option<String>,
    visible: Option<String>,
    hidden: Option<String>,
    editable: Option<String>,
    js: Option<String>,
    url: Option<String>,
    #[js_name = "urlContains"]
    url_contains: Option<String>,
    navigation: Option<bool>,
    /// With `navigation`: baseline URL to detect a change from (default: the
    /// current URL is not pinned, so any navigation satisfies it).
    #[js_name = "fromUrl"]
    from_url: Option<String>,
    complete: Option<bool>,
    tab: Option<String>,
    #[js_name = "timeoutMs"]
    timeout_ms: Option<u64>,
}

#[derive(FromJSObject)]
struct BrowserScrollOpt {
    dx: Option<f64>,
    dy: Option<f64>,
    tab: Option<String>,
}

#[derive(Debug, Clone, IntoJSObject)]
struct JSTabResult {
    tab: String,
}

const BROWSER_EVAL_DEFAULT_MS: u64 = 5_000;
const BROWSER_WAIT_DEFAULT_MS: u64 = 10_000;
const BROWSER_WAIT_MAX_MS: u64 = 60_000;

fn browser_wait_condition(o: &BrowserWaitOpt) -> JSResult<lingxia_browser::BrowserWaitCondition> {
    use lingxia_browser::BrowserWaitCondition as C;
    let mut conditions: Vec<C> = Vec::new();
    if o.loaded == Some(true) {
        conditions.push(C::Loaded);
    }
    if let Some(selector) = o.exists.clone() {
        conditions.push(C::SelectorExists { selector });
    }
    if let Some(selector) = o.visible.clone() {
        conditions.push(C::SelectorVisible { selector });
    }
    if let Some(selector) = o.hidden.clone() {
        conditions.push(C::SelectorHidden { selector });
    }
    if let Some(selector) = o.editable.clone() {
        conditions.push(C::SelectorEditable { selector });
    }
    if let Some(js) = o.js.clone() {
        conditions.push(C::JsTrue { js });
    }
    if let Some(url) = o.url.clone() {
        conditions.push(C::UrlEquals { url });
    }
    if let Some(text) = o.url_contains.clone() {
        conditions.push(C::UrlContains { text });
    }
    if o.navigation == Some(true) {
        conditions.push(C::Navigation {
            initial_url: o.from_url.clone(),
            wait_until_complete: o.complete.unwrap_or(false),
        });
    }
    match conditions.len() {
        1 => Ok(conditions.remove(0)),
        _ => Err(auto_err(
            "wait: pass exactly one condition (loaded | exists | visible | hidden | editable | js | url | urlContains | navigation)",
        )),
    }
}

/// Capture the pre-action URL when `wait_navigation` is set, so a following
/// [`browser_wait_after_action`] can detect the navigation the action triggers.
/// Mirrors the devtool browser handlers' arming order.
async fn browser_arm_navigation(
    tab: &str,
    wait_navigation: bool,
) -> JSResult<Option<Option<String>>> {
    if wait_navigation {
        Ok(Some(
            lingxia_browser::current_url(tab)
                .await
                .map_err(|err| auto_err(err.to_string()))?,
        ))
    } else {
        Ok(None)
    }
}

/// Wait for the armed navigation after the action ran. `None` armed value means
/// `wait_navigation` was off → returns `None` (no navigation payload).
async fn browser_wait_after_action(
    tab: &str,
    armed: Option<Option<String>>,
    complete: bool,
    timeout: Duration,
) -> JSResult<Option<serde_json::Value>> {
    let Some(initial_url) = armed else {
        return Ok(None);
    };
    let result = lingxia_browser::wait(
        tab,
        lingxia_browser::BrowserWaitCondition::Navigation {
            initial_url,
            wait_until_complete: complete,
        },
        timeout,
    )
    .await
    .map_err(|err| auto_err(err.to_string()))?;
    serde_json::to_value(&result)
        .map(Some)
        .map_err(|err| auto_err(err.to_string()))
}

#[js_class(rename = "BrowserDriver")]
impl JSBrowserDriver {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(illegal_ctor())
    }

    #[js_method]
    async fn open(&self, ctx: JSContext, options: BrowserOpenOpt) -> JSResult<JSTabResult> {
        require_host_context(&ctx)?;
        let tab = lingxia_browser::open_and_present(&options.url, options.tab.as_deref())
            .await
            .map_err(|err| auto_err(err.to_string()))?;
        Ok(JSTabResult { tab })
    }

    #[js_method]
    async fn tabs(&self, ctx: JSContext) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        to_js(&ctx, &lingxia_browser::tabs())
    }

    #[js_method]
    async fn current(&self, ctx: JSContext) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        to_js(&ctx, &lingxia_browser::automation_current_tab())
    }

    #[js_method]
    async fn activate(&self, ctx: JSContext, options: Optional<TabOpt>) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        let options = options.0.unwrap_or_default();
        let info = lingxia_browser::present(&resolve_tab_id(&options.tab)?)
            .map_err(|err| auto_err(err.to_string()))?;
        to_js(&ctx, &info)
    }

    #[js_method]
    async fn close(&self, ctx: JSContext, options: Optional<TabOpt>) -> JSResult<()> {
        require_host_context(&ctx)?;
        let options = options.0.unwrap_or_default();
        lingxia_browser::close(&resolve_tab_id(&options.tab)?)
            .map_err(|err| auto_err(err.to_string()))
    }

    #[js_method]
    async fn reload(&self, ctx: JSContext, options: Optional<TabOpt>) -> JSResult<()> {
        require_host_context(&ctx)?;
        let options = options.0.unwrap_or_default();
        lingxia_browser::reload(&resolve_tab_id(&options.tab)?)
            .map_err(|err| auto_err(err.to_string()))
    }

    #[js_method]
    async fn back(&self, ctx: JSContext, options: Optional<TabOpt>) -> JSResult<()> {
        require_host_context(&ctx)?;
        let options = options.0.unwrap_or_default();
        lingxia_browser::go_back(&resolve_tab_id(&options.tab)?)
            .map_err(|err| auto_err(err.to_string()))
    }

    #[js_method]
    async fn forward(&self, ctx: JSContext, options: Optional<TabOpt>) -> JSResult<()> {
        require_host_context(&ctx)?;
        let options = options.0.unwrap_or_default();
        lingxia_browser::go_forward(&resolve_tab_id(&options.tab)?)
            .map_err(|err| auto_err(err.to_string()))
    }

    /// Evaluate JavaScript in the tab's page. With `waitNavigation`, awaits a
    /// navigation the script triggers and resolves to `{ value, navigation }`.
    #[js_method]
    async fn eval(&self, ctx: JSContext, options: BrowserEvalOpt) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        let tab = resolve_tab_id(&options.tab)?;
        let wait_navigation = options.wait_navigation.unwrap_or(false);
        let timeout = Duration::from_millis(options.timeout_ms.unwrap_or(BROWSER_EVAL_DEFAULT_MS));
        let armed = browser_arm_navigation(&tab, wait_navigation).await?;
        let value = tokio::time::timeout(
            timeout,
            lingxia_browser::evaluate_javascript(&tab, &options.js),
        )
        .await
        .map_err(|_| crate::error::coded(crate::error::E_EVAL_TIMEOUT, "browser eval timed out"))?
        .map_err(|err| {
            let message = err.to_string();
            crate::error::coded(crate::error::eval_code_for(&message), message)
        })?;
        match browser_wait_after_action(&tab, armed, options.complete.unwrap_or(false), timeout)
            .await?
        {
            Some(navigation) => {
                let nav_json =
                    serde_json::to_value(&navigation).map_err(|err| auto_err(err.to_string()))?;
                json_to_js(
                    &ctx,
                    &json!({ "value": value, "navigation": browser::camel_keys(nav_json) }),
                )
            }
            None => json_to_js(&ctx, &value),
        }
    }

    /// Query element information in the tab's page. `full` returns untruncated
    /// text/value (ignoring `maxText`).
    #[js_method]
    async fn query(&self, ctx: JSContext, options: BrowserQueryOpt) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        let tab = resolve_tab_id(&options.tab)?;
        let max_text = if options.full.unwrap_or(false) {
            None
        } else {
            options.max_text
        };
        let info = lingxia_browser::query_with_max_text(&tab, &options.css, max_text)
            .await
            .map_err(|err| auto_err(err.to_string()))?;
        let value = serde_json::to_value(info).map_err(|err| auto_err(err.to_string()))?;
        json_to_js(&ctx, &crate::js_payload::page_query(value))
    }

    /// Wait for a condition: `{ visible: css }`, `{ exists: css }`,
    /// `{ hidden: css }`, `{ editable: css }`, `{ loaded: true }`,
    /// `{ js: expr }`, `{ url }`, `{ urlContains }`, or
    /// `{ navigation: true, complete? }`.
    #[js_method]
    async fn wait(&self, ctx: JSContext, options: BrowserWaitOpt) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        let tab = resolve_tab_id(&options.tab)?;
        let condition = browser_wait_condition(&options)?;
        let timeout = Duration::from_millis(
            options
                .timeout_ms
                .unwrap_or(BROWSER_WAIT_DEFAULT_MS)
                .min(BROWSER_WAIT_MAX_MS),
        );
        let result = lingxia_browser::wait(&tab, condition, timeout)
            .await
            .map_err(|err| auto_err(err.to_string()))?;
        let mut value = serde_json::to_value(result).map_err(|err| auto_err(err.to_string()))?;
        if let Some(obj) = value.as_object_mut() {
            if let Some(elapsed) = obj.remove("elapsed_ms") {
                obj.insert("elapsedMs".into(), elapsed);
            }
            if let Some(url) = obj.remove("current_url") {
                obj.insert("currentUrl".into(), url);
            }
            if let Some(element) = obj.get_mut("element") {
                *element = crate::js_payload::page_query(element.take());
            }
        }
        json_to_js(&ctx, &value)
    }

    /// Snapshot of the page's accessibility tree with element refs.
    #[js_method]
    async fn snapshot(&self, ctx: JSContext, options: Optional<JSObject>) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        browser::snapshot(&ctx, options.0).await
    }

    #[js_method]
    async fn click(&self, ctx: JSContext, options: JSObject) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        browser::act(&ctx, "click", Some(options)).await
    }

    #[js_method]
    async fn hover(&self, ctx: JSContext, options: JSObject) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        browser::act(&ctx, "hover", Some(options)).await
    }

    #[js_method]
    async fn drag(&self, ctx: JSContext, options: JSObject) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        browser::act(&ctx, "drag", Some(options)).await
    }

    #[js_method]
    async fn fill(&self, ctx: JSContext, options: JSObject) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        browser::act(&ctx, "fill", Some(options)).await
    }

    #[js_method(rename = "type")]
    async fn type_text(&self, ctx: JSContext, options: JSObject) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        browser::act(&ctx, "type", Some(options)).await
    }

    #[js_method]
    async fn press(&self, ctx: JSContext, options: JSObject) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        browser::act(&ctx, "press", Some(options)).await
    }

    #[js_method]
    async fn scroll(&self, ctx: JSContext, options: BrowserScrollOpt) -> JSResult<()> {
        require_host_context(&ctx)?;
        let tab = resolve_tab_id(&options.tab)?;
        lingxia_browser::scroll(&tab, options.dx.unwrap_or(0.0), options.dy.unwrap_or(0.0))
            .await
            .map_err(|err| auto_err(err.to_string()))
    }

    #[js_method(rename = "scrollTo")]
    async fn scroll_to(&self, ctx: JSContext, options: JSObject) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        browser::act(&ctx, "scrollTo", Some(options)).await
    }

    #[js_method(rename = "selectOption")]
    async fn select_option(&self, ctx: JSContext, options: JSObject) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        browser::act(&ctx, "selectOption", Some(options)).await
    }

    #[js_method]
    async fn check(&self, ctx: JSContext, options: JSObject) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        browser::act(&ctx, "check", Some(options)).await
    }

    #[js_method]
    async fn uncheck(&self, ctx: JSContext, options: JSObject) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        browser::act(&ctx, "uncheck", Some(options)).await
    }

    #[js_method(rename = "setInputFiles")]
    async fn set_input_files(&self, ctx: JSContext, options: JSObject) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        browser::act(&ctx, "setInputFiles", Some(options)).await
    }

    /// The page's (or an element's) readable content as Markdown.
    #[js_method]
    async fn text(&self, ctx: JSContext, options: Optional<JSObject>) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        browser::text(&ctx, options.0).await
    }

    #[js_method]
    async fn screenshot(&self, ctx: JSContext, options: Optional<JSObject>) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        browser::screenshot(&ctx, options.0).await
    }

    #[js_method(getter, enumerable)]
    fn console(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<JSBrowserConsole>(&ctx)?.instance(JSBrowserConsole::new()))
    }

    #[js_method(getter, enumerable)]
    fn cookies(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<JSBrowserCookies>(&ctx)?.instance(JSBrowserCookies::new()))
    }
}

// ---- browser.console.* ----

#[js_class(clone)]
pub(crate) struct JSBrowserConsole {}

impl JSBrowserConsole {
    pub(crate) fn new() -> Self {
        Self {}
    }
}

#[js_class(rename = "BrowserConsole")]
impl JSBrowserConsole {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(illegal_ctor())
    }

    /// What the page logged, kept across navigations.
    #[js_method]
    async fn list(&self, ctx: JSContext, options: Optional<JSObject>) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        browser::console_list(&ctx, options.0).await
    }

    #[js_method]
    async fn clear(&self, ctx: JSContext, options: Optional<JSObject>) -> JSResult<()> {
        require_host_context(&ctx)?;
        browser::console_clear(options.0)
    }
}

// ---- browser.cookies.* ----

#[js_class(clone)]
pub(crate) struct JSBrowserCookies {}

impl JSBrowserCookies {
    pub(crate) fn new() -> Self {
        Self {}
    }
}

#[derive(FromJSObject, Default)]
struct CookiesListOpt {
    tab: Option<String>,
    all: Option<bool>,
}

#[derive(FromJSObject)]
struct CookieSetOpt {
    name: String,
    value: String,
    url: Option<String>,
    domain: Option<String>,
    path: Option<String>,
    secure: Option<bool>,
    #[js_name = "httpOnly"]
    http_only: Option<bool>,
    #[js_name = "expiresUnixMs"]
    expires_unix_ms: Option<i64>,
    #[js_name = "sameSite"]
    same_site: Option<String>,
    tab: Option<String>,
}

#[derive(FromJSObject)]
struct CookieDeleteOpt {
    name: String,
    domain: String,
    path: Option<String>,
    tab: Option<String>,
}

#[js_class(rename = "BrowserCookies")]
impl JSBrowserCookies {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(illegal_ctor())
    }

    #[js_method]
    async fn list(&self, ctx: JSContext, options: Optional<CookiesListOpt>) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        let options = options.0.unwrap_or_default();
        let tab = resolve_tab_id(&options.tab)?;
        let cookies = if options.all.unwrap_or(false) {
            lingxia_browser::list_all_cookies(&tab).await
        } else {
            lingxia_browser::list_cookies(&tab).await
        }
        .map_err(|err| auto_err(err.to_string()))?;
        to_js(&ctx, &cookies)
    }

    #[js_method]
    async fn set(&self, ctx: JSContext, options: CookieSetOpt) -> JSResult<()> {
        require_host_context(&ctx)?;
        use lingxia_webview::{WebViewCookieSameSite, WebViewCookieSetRequest};
        let tab = resolve_tab_id(&options.tab)?;
        let same_site = options
            .same_site
            .as_deref()
            .map(|raw| {
                serde_json::from_value::<WebViewCookieSameSite>(json!(raw))
                    .map_err(|_| auto_err(format!("unknown sameSite '{raw}'")))
            })
            .transpose()?;
        let request = WebViewCookieSetRequest {
            url: options.url.unwrap_or_default(),
            name: options.name,
            value: options.value,
            domain: options.domain,
            path: options.path.unwrap_or_else(|| "/".to_string()),
            secure: options.secure.unwrap_or(false),
            http_only: options.http_only.unwrap_or(false),
            expires_unix_ms: options.expires_unix_ms,
            same_site,
        };
        lingxia_browser::set_cookie(&tab, request)
            .await
            .map_err(|err| auto_err(err.to_string()))
    }

    #[js_method]
    async fn delete(&self, ctx: JSContext, options: CookieDeleteOpt) -> JSResult<()> {
        require_host_context(&ctx)?;
        let tab = resolve_tab_id(&options.tab)?;
        lingxia_browser::delete_cookie(
            &tab,
            &options.name,
            &options.domain,
            options.path.as_deref().unwrap_or("/"),
        )
        .await
        .map_err(|err| auto_err(err.to_string()))
    }

    #[js_method]
    async fn clear(&self, ctx: JSContext, options: Optional<TabOpt>) -> JSResult<()> {
        require_host_context(&ctx)?;
        let options = options.0.unwrap_or_default();
        let tab = resolve_tab_id(&options.tab)?;
        lingxia_browser::clear_cookies(&tab)
            .await
            .map_err(|err| auto_err(err.to_string()))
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
