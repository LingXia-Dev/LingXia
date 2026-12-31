//! `PageDriver` — element-level automation of one selected lxapp's pages.
//! All page/DOM semantics come from the shared `lxapp::automation` lower half,
//! so results match the devtool (`lxdev page …`) exactly.

use crate::auto_err;
use crate::error::{
    E_PAGE_NOT_ACTIVE, E_PAGE_NOT_READY, E_TIMEOUT, code_for, eval_code_for, page_action_code,
    page_error, page_error_with,
};
use crate::resolve::{js_object_to_json, json_to_js, upgrade_authorized};
use base64::{Engine as _, engine::general_purpose};
use lxapp::{LxApp, automation as auto};
use rong::{
    Class, FromJSObject, HostError, IntoJSObject, JSContext, JSObject, JSResult, JSValue,
    RongJSError, function::Optional, js_class, js_method,
};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

const DEFAULT_MAX_TEXT: usize = 4096;
const EVAL_DEFAULT_MS: u64 = 5_000;
const WAIT_POLL_MS: u64 = 100;
// Loaded CI runners stall WebView2/WKWebView first render past 10s (observed
// 10.8-11.5s on Windows), so the default page-readiness budget is 30s.
const WAIT_DEFAULT_MS: u64 = 30_000;
const WAIT_MAX_MS: u64 = 60_000;
/// One page eval long-polls a pending action at most this long, well inside
/// every platform's WebView eval cap, so an action may outlast that cap.
const ACTION_POLL_MS: u64 = 2_000;
/// The page runtime's code for "this document has no action metadata yet".
const PAGE_ACTIONS_NOT_READY: &str = "PAGE_ACTIONS_NOT_READY";

fn is_transient_page_error(error: &str) -> bool {
    error.starts_with("page is not active:")
        || error == "page WebView is not ready"
        || error.starts_with("E_PAGE_NOT_READY:")
        // The query path surfaces the error's Display form, not the bare
        // lowercase string navigate() emits.
        || error.to_ascii_lowercase().contains("no current page")
        || error.to_ascii_lowercase().contains("0x8007139f")
}

#[js_class(clone)]
pub(crate) struct JSPageDriver {
    lxapp: Weak<LxApp>,
    appid: Arc<str>,
}

impl JSPageDriver {
    pub(crate) fn new(lxapp: Weak<LxApp>, appid: Arc<str>) -> Self {
        Self { lxapp, appid }
    }
}

/// Map a lower-half failure on `page` to its coded, page-annotated error.
fn fail<'a>(app: &'a Arc<LxApp>, page: Option<&'a str>) -> impl Fn(String) -> RongJSError + 'a {
    move |message| page_error(app, page, code_for(&message), message)
}

/// [`fail`] for an evaluation, which separates a throwing script and a
/// timeout from the other failures.
fn eval_fail<'a>(
    app: &'a Arc<LxApp>,
    page: Option<&'a str>,
) -> impl Fn(String) -> RongJSError + 'a {
    move |message| page_error(app, page, eval_code_for(&message), message)
}

#[derive(FromJSObject)]
struct JSEvalOptions {
    script: String,
    page: Option<String>,
    #[js_name = "timeoutMs"]
    timeout_ms: Option<u64>,
}

#[derive(FromJSObject)]
struct JSQueryScope {
    css: String,
    index: usize,
}

#[derive(FromJSObject)]
struct JSQueryOptions {
    css: String,
    within: Option<JSQueryScope>,
    index: Option<usize>,
    all: Option<bool>,
    #[js_name = "maxText"]
    max_text: Option<usize>,
    /// Return untruncated text/value (ignores `maxText`).
    full: Option<bool>,
    page: Option<String>,
}

#[derive(FromJSObject)]
struct JSSemanticOptions {
    css: String,
    index: Option<usize>,
    page: Option<String>,
    name: String,
}

#[derive(FromJSObject)]
struct JSClickOptions {
    css: String,
    index: Option<usize>,
    page: Option<String>,
    /// Skip the in-viewport and hit-test checks (attached + enabled only).
    force: Option<bool>,
}

#[derive(FromJSObject, Default)]
struct JSInputSeqOptions {
    page: Option<String>,
}

#[derive(FromJSObject)]
struct JSSettleOptions {
    page: Option<String>,
    after: u64,
}

#[derive(FromJSObject)]
struct JSHitOptions {
    css: String,
    index: Option<usize>,
    page: Option<String>,
    x: f64,
    y: f64,
}

#[derive(FromJSObject)]
struct JSTypeOptions {
    css: String,
    text: String,
    index: Option<usize>,
    page: Option<String>,
    /// `fill` only: skip the in-viewport check.
    force: Option<bool>,
}

#[derive(FromJSObject)]
struct JSPressOptions {
    held: Option<bool>,
    key: String,
    css: Option<String>,
    index: Option<usize>,
    page: Option<String>,
}

#[derive(FromJSObject)]
struct JSScrollToOptions {
    css: String,
    page: Option<String>,
    index: Option<usize>,
}

#[derive(FromJSObject)]
struct JSSelectOptionOptions {
    css: String,
    value: String,
    page: Option<String>,
    index: Option<usize>,
}

#[derive(FromJSObject, Default)]
struct JSScrollOptions {
    dx: Option<f64>,
    dy: Option<f64>,
    page: Option<String>,
}

#[derive(FromJSObject)]
struct JSWaitForOptions {
    css: String,
    state: Option<String>,
    #[js_name = "timeoutMs"]
    timeout_ms: Option<u64>,
    page: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActionOptions {
    page: Option<String>,
    name: String,
    payload: Option<serde_json::Value>,
    timeout_ms: Option<u64>,
}

/// One page eval of an automation action run. With `start`, it invokes the
/// action through the page runtime's `__lxInvokePageAction` and parks its
/// outcome under `token`; either way it then waits up to `wait_ms` for that
/// outcome. Answers `{state: "not-ready" | "pending" | "lost" | "settled", …}`.
fn action_script(
    token: &str,
    start: Option<(&str, Option<&serde_json::Value>)>,
    wait_ms: u64,
) -> String {
    let token = serde_json::to_string(token).expect("token serializes");
    let start = match start {
        Some((name, payload)) => {
            let name = serde_json::to_string(name).expect("name serializes");
            let payload = payload
                .map(|value| {
                    let json = value.to_string();
                    let encoded = serde_json::to_string(&json).expect("JSON serializes");
                    format!("JSON.parse({encoded})")
                })
                .unwrap_or_else(|| "undefined".to_string());
            format!(
                r#"{{
  const invoke = window.__lxInvokePageAction;
  if (typeof invoke !== "function") return {{ state: "not-ready" }};
  if (!window.__lxAutomationActionRuns) {{
    Object.defineProperty(window, "__lxAutomationActionRuns", {{ value: new Map(), configurable: true }});
  }}
  const run = {{}};
  const fail = (error) => ({{
    state: "settled", ok: false,
    error: {{
      code: error && typeof error.code === "string" ? error.code : "",
      message: error && error.message !== undefined ? String(error.message) : String(error),
      data: error && error.data !== undefined ? error.data : null,
    }},
  }});
  run.settled = Promise.resolve()
    .then(() => invoke({name}, {payload}))
    .then(
      (value) => {{ run.result = {{ state: "settled", ok: true, value: value === undefined ? null : value }}; }},
      (error) => {{ run.result = fail(error); }},
    );
  window.__lxAutomationActionRuns.set({token}, run);
  }}"#
            )
        }
        None => String::new(),
    };
    format!(
        r#"(async () => {{
  {start}
  const runs = window.__lxAutomationActionRuns;
  const run = runs && runs.get({token});
  if (!run) return {{ state: "lost" }};
  if (!run.result) await Promise.race([run.settled, new Promise((resolve) => setTimeout(resolve, {wait_ms}))]);
  if (!run.result) return {{ state: "pending" }};
  runs.delete({token});
  return run.result;
}})()"#
    )
}

/// A GPU page action's `CODE: message` failure, coded like the WebView path's.
fn gpu_action_error(app: &Arc<LxApp>, page: Option<&str>, name: &str, error: &str) -> RongJSError {
    let (code, message) = split_action_error(error);
    match code {
        "E_TIMEOUT" => page_error(app, page, E_TIMEOUT, message.to_owned()),
        "E_PAGE_NOT_READY" => page_error(
            app,
            page,
            E_PAGE_NOT_READY,
            format!("page action '{name}' could not start: {message}"),
        ),
        _ => {
            let mut extra = serde_json::Map::new();
            extra.insert("action".into(), name.into());
            extra.insert(
                "cause".into(),
                serde_json::json!({ "code": code, "message": message, "data": null }),
            );
            page_error_with(app, page, page_action_code(code), message.to_owned(), extra)
        }
    }
}

/// `("CODE", "message")` from `CODE: message`; no code when the prefix is not one.
fn split_action_error(error: &str) -> (&str, &str) {
    match error.split_once(": ") {
        Some((code, message))
            if !code.is_empty()
                && code
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') =>
        {
            (code, message)
        }
        _ => ("", error),
    }
}

fn next_action_token() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("action-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

#[derive(FromJSObject, Default)]
struct JSScreenshotOptions {
    page: Option<String>,
    #[js_name = "allowNotReady"]
    allow_not_ready: Option<bool>,
}

#[derive(FromJSObject, Default)]
struct JSFrameOptions {
    page: Option<String>,
    #[js_name = "windowMs"]
    window_ms: Option<u64>,
}

#[derive(FromJSObject, Default)]
struct JSEnvironmentOptions {
    page: Option<String>,
    // Every host parses the pin; only a host built for automation runs applies it.
    #[cfg_attr(not(feature = "runtime"), allow(dead_code))]
    appearance: Option<String>,
    /// Refused: the pin is named `appearance`.
    #[cfg_attr(not(feature = "runtime"), allow(dead_code))]
    theme: Option<String>,
    #[cfg_attr(not(feature = "runtime"), allow(dead_code))]
    still: Option<bool>,
    #[cfg_attr(not(feature = "runtime"), allow(dead_code))]
    #[js_name = "textScale"]
    text_scale: Option<f64>,
    #[cfg_attr(not(feature = "runtime"), allow(dead_code))]
    contrast: Option<String>,
    #[cfg_attr(not(feature = "runtime"), allow(dead_code))]
    now: Option<f64>,
    #[cfg_attr(not(feature = "runtime"), allow(dead_code))]
    glass: Option<String>,
    #[cfg_attr(not(feature = "runtime"), allow(dead_code))]
    clear: Option<bool>,
    read: Option<bool>,
}

#[derive(FromJSObject)]
struct JSPinStateOptions {
    page: Option<String>,
    #[cfg_attr(not(feature = "runtime"), allow(dead_code))]
    css: String,
    #[cfg_attr(not(feature = "runtime"), allow(dead_code))]
    index: Option<f64>,
    #[cfg_attr(not(feature = "runtime"), allow(dead_code))]
    hover: bool,
}

#[cfg(feature = "runtime")]
async fn pin_state(
    ctx: &JSContext,
    app: &Arc<LxApp>,
    options: &JSPinStateOptions,
) -> Result<serde_json::Value, String> {
    let (instance, page) = auto::page_gpu(app, options.page.as_deref())
        .map_err(|_| "E_NOT_SUPPORTED: pinState holds a GPU page's pointer state".to_owned())?;
    let index = options.index.map(|index| index.max(0.0) as usize);
    crate::view_env::pin_hover_in_run(ctx, &instance, page, &options.css, index, options.hover)
        .await
}

#[cfg(not(feature = "runtime"))]
async fn pin_state(
    _: &JSContext,
    _: &Arc<LxApp>,
    _: &JSPinStateOptions,
) -> Result<serde_json::Value, String> {
    Err(
        "E_NOT_SUPPORTED: a page's hover is pinned only inside a host automation run \
         (lxdev test); this host is built without it"
            .into(),
    )
}

#[derive(FromJSObject)]
struct JSAdvanceFramesOptions {
    page: Option<String>,
    #[cfg_attr(not(feature = "runtime"), allow(dead_code))]
    #[js_name = "frames"]
    count: Option<f64>,
    #[cfg_attr(not(feature = "runtime"), allow(dead_code))]
    #[js_name = "deltaMs"]
    delta_ms: Option<f64>,
}

#[cfg(feature = "runtime")]
async fn advance_frames(
    ctx: &JSContext,
    app: &std::sync::Arc<lxapp::LxApp>,
    options: &JSAdvanceFramesOptions,
) -> Result<(), String> {
    let (_, page) = auto::page_gpu(app, options.page.as_deref())
        .map_err(|_| "E_NOT_SUPPORTED: advanceFrames steps a GPU page's canvases".to_owned())?;
    let count = options
        .count
        .filter(|n| n.fract() == 0.0 && (1.0..=600.0).contains(n))
        .ok_or("E_INVALID_ARG: advanceFrames takes frames of 1 to 600")?;
    let delta = options
        .delta_ms
        .filter(|ms| ms.is_finite() && (0.0..=1000.0).contains(ms))
        .ok_or("E_INVALID_ARG: advanceFrames takes deltaMs of 0 to 1000")?;
    crate::view_env::in_run(ctx, "canvas frames are stepped")?;
    page.advance_frames(count as u32, delta).await
}

#[cfg(not(feature = "runtime"))]
async fn advance_frames(
    _: &JSContext,
    _: &std::sync::Arc<lxapp::LxApp>,
    _: &JSAdvanceFramesOptions,
) -> Result<(), String> {
    Err(
        "E_NOT_SUPPORTED: canvas frames are stepped only inside a host automation run \
         (lxdev test); this host is built without it"
            .into(),
    )
}

#[derive(FromJSObject)]
struct JSAdvanceTimeOptions {
    page: Option<String>,
    #[cfg_attr(not(feature = "runtime"), allow(dead_code))]
    ms: Option<f64>,
}

#[cfg(feature = "runtime")]
async fn advance_time(
    ctx: &JSContext,
    app: &std::sync::Arc<lxapp::LxApp>,
    options: &JSAdvanceTimeOptions,
) -> Result<(), String> {
    let (_, page) = auto::page_gpu(app, options.page.as_deref())
        .map_err(|_| "E_NOT_SUPPORTED: advanceTime steps a GPU page's timers".to_owned())?;
    let ms = options
        .ms
        .filter(|ms| ms.is_finite() && (0.0..=600_000.0).contains(ms))
        .ok_or("E_INVALID_ARG: advanceTime takes ms of 0 to 600000")?;
    crate::view_env::in_run(ctx, "page time is stepped")?;
    page.advance_time(ms).await
}

#[cfg(not(feature = "runtime"))]
async fn advance_time(
    _: &JSContext,
    _: &std::sync::Arc<lxapp::LxApp>,
    _: &JSAdvanceTimeOptions,
) -> Result<(), String> {
    Err(
        "E_NOT_SUPPORTED: page time is stepped only inside a host automation run \
         (lxdev test); this host is built without it"
            .into(),
    )
}

#[derive(FromJSObject)]
struct JSAdvanceMotionOptions {
    page: Option<String>,
    #[cfg_attr(not(feature = "runtime"), allow(dead_code))]
    ms: Option<f64>,
    #[cfg_attr(not(feature = "runtime"), allow(dead_code))]
    clear: Option<bool>,
}

#[cfg(feature = "runtime")]
async fn advance_motion(
    ctx: &JSContext,
    app: &std::sync::Arc<lxapp::LxApp>,
    options: &JSAdvanceMotionOptions,
) -> Result<serde_json::Value, String> {
    let (instance, page) = auto::page_gpu(app, options.page.as_deref()).map_err(|_| {
        "E_NOT_SUPPORTED: advanceMotion controls a GPU page's motion clock".to_owned()
    })?;
    let ms = if options.clear == Some(true) {
        None
    } else {
        Some(
            options
                .ms
                .filter(|v| v.is_finite() && *v >= 0.0)
                .ok_or_else(|| {
                    "E_INVALID_ARG: advanceMotion takes non-negative finite `ms` or `clear: true`"
                        .to_owned()
                })?,
        )
    };
    crate::view_env::advance_motion_in_run(ctx, &instance, page, ms).await
}

#[cfg(not(feature = "runtime"))]
async fn advance_motion(
    _: &JSContext,
    _: &std::sync::Arc<lxapp::LxApp>,
    _: &JSAdvanceMotionOptions,
) -> Result<serde_json::Value, String> {
    Err(
        "E_NOT_SUPPORTED: a page's motion clock is controlled only inside a host automation run \
         (lxdev test); this host is built without it"
            .into(),
    )
}

#[derive(FromJSObject)]
struct JSHudOptions {
    page: Option<String>,
    on: bool,
}

#[derive(FromJSObject)]
struct JSLoseDeviceOptions {
    page: Option<String>,
    css: Option<String>,
    index: Option<f64>,
}

#[derive(FromJSObject)]
struct JSRefuseWebGpuOptions {
    /// `'adapter'`, `'device'`, or absent to lift the refusal.
    refuse: Option<String>,
}

#[cfg(feature = "runtime")]
fn refuse_webgpu_in_run(
    ctx: &JSContext,
    refusal: Option<crate::gpu::WebGpuRefusal>,
) -> Result<serde_json::Value, String> {
    crate::view_env::refuse_webgpu_in_run(ctx, refusal)
}

#[cfg(not(feature = "runtime"))]
fn refuse_webgpu_in_run(
    _: &JSContext,
    _: Option<crate::gpu::WebGpuRefusal>,
) -> Result<serde_json::Value, String> {
    Err(
        "E_NOT_SUPPORTED: WebGPU is refused only inside a host automation run (lxdev test); \
         this host is built without it"
            .into(),
    )
}

#[cfg(feature = "runtime")]
async fn set_environment(
    ctx: &JSContext,
    app: &Arc<LxApp>,
    options: &JSEnvironmentOptions,
) -> Result<serde_json::Value, String> {
    if options.theme.is_some() {
        return Err(
            "E_INVALID_ARG: environment takes `appearance` ('light' | 'dark'), not `theme`".into(),
        );
    }
    let pin = if options.clear == Some(true) {
        None
    } else {
        Some(crate::view_env::parse_pin(
            options.appearance.as_deref(),
            options.still,
            options.text_scale,
            options.contrast.as_deref(),
            options.now,
            options.glass.as_deref(),
        )?)
    };
    let (instance, page) = auto::page_gpu(app, options.page.as_deref())?;
    crate::view_env::set_in_run(ctx, &instance, page, pin).await
}

#[cfg(feature = "runtime")]
async fn read_environment(
    page: Arc<dyn lxapp::automation::gpu::GpuPageAutomation>,
) -> Result<serde_json::Value, String> {
    crate::view_env::read(page).await
}

#[cfg(not(feature = "runtime"))]
async fn read_environment(
    page: Arc<dyn lxapp::automation::gpu::GpuPageAutomation>,
) -> Result<serde_json::Value, String> {
    page.environment_facts().await
}

#[cfg(not(feature = "runtime"))]
async fn set_environment(
    _: &JSContext,
    _: &Arc<LxApp>,
    _: &JSEnvironmentOptions,
) -> Result<serde_json::Value, String> {
    Err(
        "E_NOT_SUPPORTED: a page's environment is pinned only inside a host automation run \
         (lxdev test); this host is built without it"
            .into(),
    )
}

/// The fields `waitFor` reads off the shared query payload.
#[derive(serde::Deserialize)]
struct WaitProbe {
    exists: bool,
    #[serde(default)]
    visible: bool,
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    editable: bool,
}

/// Raw `waitFor` states, evaluated on the first match (the `lxdev page wait`
/// contract). `visible` means rendered, wherever the match is scrolled.
/// `hidden` needs an existing, non-rendered match, so "no match"
/// satisfies only `detached`. `@lingxia/test` locators layer stricter,
/// uniqueness-aware states on top and treat "no match" as hidden.
fn wait_state_satisfied(state: &str, probe: &WaitProbe) -> bool {
    match state {
        "attached" => probe.exists,
        "detached" => !probe.exists,
        "visible" => probe.exists && probe.visible,
        "hidden" => probe.exists && !probe.visible,
        "enabled" => probe.exists && probe.enabled,
        "editable" => probe.exists && probe.editable,
        _ => false,
    }
}

#[derive(Debug, Clone, IntoJSObject)]
struct JSScreenshot {
    format: String,
    base64: String,
    width: u32,
    height: u32,
}

#[js_class(rename = "PageDriver")]
impl JSPageDriver {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(HostError::new(rong::error::E_ILLEGAL_CONSTRUCTOR, "Use lx.automation()").into())
    }

    /// Evaluate JavaScript in the page WebView.
    #[js_method]
    async fn eval(&self, ctx: JSContext, options: JSEvalOptions) -> JSResult<JSValue> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let timeout = Duration::from_millis(options.timeout_ms.unwrap_or(EVAL_DEFAULT_MS));
        let value = tokio::time::timeout(
            timeout,
            auto::page_eval(&app, options.page.as_deref(), &options.script),
        )
        .await
        .map_err(|_| {
            page_error(
                &app,
                options.page.as_deref(),
                E_TIMEOUT,
                "page eval timed out",
            )
        })?
        .map_err(eval_fail(&app, options.page.as_deref()))?;
        json_to_js(&ctx, &value)
    }

    /// Query element information with JavaScript field names.
    #[js_method]
    async fn query(&self, ctx: JSContext, options: JSQueryOptions) -> JSResult<JSValue> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let all = options.all.unwrap_or(false);
        if all && options.index.is_some() {
            return Err(crate::error::invalid_arg(
                "pass either all or index, not both",
            ));
        }
        let max_text = if options.full.unwrap_or(false) {
            None
        } else {
            Some(options.max_text.unwrap_or(DEFAULT_MAX_TEXT))
        };
        let within = options.within.map(|scope| auto::gpu::QueryScope {
            css: scope.css,
            index: scope.index,
        });
        let value = auto::page_query_within(
            &app,
            options.page.as_deref(),
            &options.css,
            within.as_ref(),
            options.index,
            all,
            max_text,
        )
        .await
        .map_err(fail(&app, options.page.as_deref()))?;
        json_to_js(&ctx, &crate::js_payload::page_query(value))
    }

    #[js_method]
    async fn click(&self, ctx: JSContext, options: JSClickOptions) -> JSResult<()> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        auto::page_click_with(
            &app,
            options.page.as_deref(),
            &options.css,
            options.index,
            options.force.unwrap_or(false),
        )
        .await
        .map_err(fail(&app, options.page.as_deref()))
    }

    /// What a press at page point `x`, `y` reaches on a GPU page: `{node, inside}`, where
    /// `inside` says the node is the match or within it.
    #[js_method]
    async fn hit(&self, ctx: JSContext, options: JSHitOptions) -> JSResult<JSValue> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let value = auto::page_hit(
            &app,
            options.page.as_deref(),
            &options.css,
            options.index,
            [options.x, options.y],
        )
        .await
        .map_err(fail(&app, options.page.as_deref()))?;
        json_to_js(&ctx, &value)
    }

    /// How many pointer inputs a GPU page has accepted; a real press reads it before it taps.
    #[js_method(rename = "inputSeq")]
    async fn input_seq(
        &self,
        ctx: JSContext,
        options: Optional<JSInputSeqOptions>,
    ) -> JSResult<f64> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let options = options.0.unwrap_or_default();
        let seq = auto::page_input_seq(&app, options.page.as_deref())
            .await
            .map_err(fail(&app, options.page.as_deref()))?;
        Ok(seq as f64)
    }

    /// Waits for the GPU page's press past `after` to end and its effects to commit.
    #[js_method]
    async fn settle(&self, ctx: JSContext, options: JSSettleOptions) -> JSResult<()> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        auto::page_settle(&app, options.page.as_deref(), options.after)
            .await
            .map_err(fail(&app, options.page.as_deref()))
    }

    /// Double-click: select the word at the match's center (text and editors).
    #[js_method]
    async fn dblclick(&self, ctx: JSContext, options: JSClickOptions) -> JSResult<()> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        auto::page_dblclick(&app, options.page.as_deref(), &options.css, options.index)
            .await
            .map_err(fail(&app, options.page.as_deref()))
    }

    /// Take keyboard focus from the match when it holds it.
    #[js_method]
    async fn blur(&self, ctx: JSContext, options: JSClickOptions) -> JSResult<()> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        auto::page_blur(&app, options.page.as_deref(), &options.css, options.index)
            .await
            .map_err(fail(&app, options.page.as_deref()))
    }

    /// A semantic action by name on the match, as assistive tech performs it.
    #[js_method(rename = "semanticAction")]
    async fn semantic_action(&self, ctx: JSContext, options: JSSemanticOptions) -> JSResult<()> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        auto::page_semantic_action(
            &app,
            options.page.as_deref(),
            &options.css,
            options.index,
            &options.name,
        )
        .await
        .map_err(fail(&app, options.page.as_deref()))
    }

    #[js_method(rename = "type")]
    async fn type_text(&self, ctx: JSContext, options: JSTypeOptions) -> JSResult<()> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        auto::page_type(
            &app,
            options.page.as_deref(),
            &options.css,
            options.index,
            &options.text,
        )
        .await
        .map_err(fail(&app, options.page.as_deref()))
    }

    #[js_method]
    async fn fill(&self, ctx: JSContext, options: JSTypeOptions) -> JSResult<()> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        auto::page_fill_with(
            &app,
            options.page.as_deref(),
            &options.css,
            options.index,
            &options.text,
            options.force.unwrap_or(false),
        )
        .await
        .map_err(fail(&app, options.page.as_deref()))
    }

    #[js_method]
    async fn press(&self, ctx: JSContext, options: JSPressOptions) -> JSResult<()> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        if let Some(held) = options.held {
            if options.key != "Space" {
                return Err(auto_err("E_INVALID_ARG: holdKey takes Space"));
            }
            let (_, page) = auto::page_gpu(&app, options.page.as_deref()).map_err(auto_err)?;
            return act_on(
                page,
                options.css.as_deref().unwrap_or(""),
                options.index,
                auto::gpu::GpuAction::HeldSpace(held),
            )
            .await;
        }
        auto::page_press(
            &app,
            options.page.as_deref(),
            &options.key,
            options.css.as_deref(),
            options.index,
        )
        .await
        .map_err(fail(&app, options.page.as_deref()))
    }

    /// Choose a `<select>` option by value, else by label.
    #[js_method(rename = "selectOption")]
    async fn select_option(&self, ctx: JSContext, options: JSSelectOptionOptions) -> JSResult<()> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        auto::page_select_option(
            &app,
            options.page.as_deref(),
            &options.css,
            options.index,
            &options.value,
        )
        .await
        .map_err(fail(&app, options.page.as_deref()))
    }

    #[js_method(rename = "scrollTo")]
    async fn scroll_to(&self, ctx: JSContext, options: JSScrollToOptions) -> JSResult<()> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        auto::page_scroll_to_index(&app, options.page.as_deref(), &options.css, options.index)
            .await
            .map_err(fail(&app, options.page.as_deref()))
    }

    #[js_method]
    async fn scroll(&self, ctx: JSContext, options: Optional<JSScrollOptions>) -> JSResult<()> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let options = options.0.unwrap_or_default();
        auto::page_scroll(
            &app,
            options.page.as_deref(),
            options.dx.unwrap_or(0.0),
            options.dy.unwrap_or(0.0),
        )
        .await
        .map_err(fail(&app, options.page.as_deref()))
    }

    /// App-window pointer input at page coordinates (`lxdev host pointer`).
    #[js_method(getter, enumerable)]
    fn pointer(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<crate::input::JSPagePointer>(&ctx)?
            .instance(crate::input::JSPagePointer::new(self.appid.clone())))
    }

    /// Real pointer gestures on this lxapp's pages or the host window.
    #[js_method(getter, enumerable)]
    fn gesture(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<crate::gesture::JSPageGesture>(&ctx)?
            .instance(crate::gesture::JSPageGesture::new(self.lxapp.clone())))
    }

    /// App-window keyboard input (`lxdev host key`); a GPU page takes presses in-process.
    #[js_method(getter, enumerable)]
    fn key(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<crate::input::JSPageKey>(&ctx)?
            .instance(crate::input::JSPageKey::new(self.lxapp.clone())))
    }

    #[js_method(rename = "waitFor")]
    async fn wait_for(&self, ctx: JSContext, options: JSWaitForOptions) -> JSResult<()> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let state = options.state.as_deref().unwrap_or("visible");
        if !matches!(
            state,
            "attached" | "detached" | "visible" | "hidden" | "enabled" | "editable"
        ) {
            return Err(crate::error::invalid_arg(format!(
                "waitFor: unknown state '{state}'"
            )));
        }
        // Reject a page name that isn't in the config up front, so a typo'd
        // `page` can't satisfy `detached` below.
        if !auto::page_name_known(&app, options.page.as_deref()) {
            return Err(auto_err(auto::unknown_page_name(
                &app,
                options.page.as_deref().unwrap_or_default(),
            )));
        }
        let timeout = Duration::from_millis(
            options
                .timeout_ms
                .unwrap_or(WAIT_DEFAULT_MS)
                .min(WAIT_MAX_MS),
        );
        let started = Instant::now();
        loop {
            // Navigation returns before the destination WebView is attached.
            // Treat that transient absence like an unsatisfied selector so a
            // targeted wait can also be the page-readiness barrier.
            let probe = match auto::page_query(
                &app,
                options.page.as_deref(),
                &options.css,
                None,
                false,
                Some(0),
            )
            .await
            {
                Ok(value) => serde_json::from_value::<WaitProbe>(value)
                    .map_err(|err| crate::error::internal(format!("waitFor decode: {err}")))?,
                Err(err) if is_transient_page_error(&err) => {
                    if state == "detached" {
                        return Ok(());
                    }
                    if started.elapsed() >= timeout {
                        return Err(fail(&app, options.page.as_deref())(format!(
                            "E_TIMEOUT: waitFor '{}' ({state}): {}",
                            options.css, err
                        )));
                    }
                    tokio::time::sleep(Duration::from_millis(WAIT_POLL_MS)).await;
                    continue;
                }
                Err(err) => return Err(fail(&app, options.page.as_deref())(err)),
            };
            let satisfied = wait_state_satisfied(state, &probe);
            if satisfied {
                return Ok(());
            }
            if started.elapsed() >= timeout {
                return Err(fail(&app, options.page.as_deref())(format!(
                    "E_TIMEOUT: waitFor '{}' ({state})",
                    options.css
                )));
            }
            tokio::time::sleep(Duration::from_millis(WAIT_POLL_MS)).await;
        }
    }

    /// Invoke a unary page action by name, as the View would, and resolve
    /// to its result. The action's own rejection keeps its code and message.
    #[js_method]
    async fn action(&self, ctx: JSContext, options: JSObject) -> JSResult<JSValue> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let options: ActionOptions = serde_json::from_value(js_object_to_json(&options)?)
            .map_err(|err| crate::error::invalid_arg(format!("action: invalid options: {err}")))?;
        let page = options.page.as_deref();
        let name = options.name.as_str();
        if name.trim().is_empty() {
            return Err(crate::error::invalid_arg(
                "action: name must be a non-empty string",
            ));
        }
        let timeout = Duration::from_millis(options.timeout_ms.unwrap_or(EVAL_DEFAULT_MS));
        match auto::page_gpu_action(&app, page, name, options.payload.clone(), timeout).await {
            Ok(None) => {}
            Ok(Some(value)) => return json_to_js(&ctx, &value),
            Err(error) => return Err(gpu_action_error(&app, page, name, &error)),
        }
        let started = Instant::now();
        let remaining = || timeout.saturating_sub(started.elapsed());
        let poll_ms = || (remaining().as_millis() as u64).clamp(1, ACTION_POLL_MS);
        let token = next_action_token();
        let mut started_run = false;
        loop {
            let script = if started_run {
                action_script(&token, None, poll_ms())
            } else {
                action_script(&token, Some((name, options.payload.as_ref())), poll_ms())
            };
            let answer = match auto::page_eval(&app, page, &script).await {
                Ok(answer) => answer,
                // The page is still attaching: like waitFor, readiness is part of the budget.
                Err(err) if !started_run && is_transient_page_error(&err) => {
                    if remaining().is_zero() {
                        return Err(page_error(
                            &app,
                            page,
                            E_PAGE_NOT_READY,
                            format!("page action '{name}' could not start: {err}"),
                        ));
                    }
                    tokio::time::sleep(Duration::from_millis(WAIT_POLL_MS).min(remaining())).await;
                    continue;
                }
                Err(err) => return Err(eval_fail(&app, page)(err)),
            };
            let state = answer.get("state").and_then(|state| state.as_str());
            let not_ready = state == Some("not-ready")
                || (state == Some("settled")
                    && answer.pointer("/error/code").and_then(|code| code.as_str())
                        == Some(PAGE_ACTIONS_NOT_READY));
            match state {
                _ if not_ready => {
                    started_run = false;
                    if remaining().is_zero() {
                        return Err(page_error(
                            &app,
                            page,
                            E_PAGE_NOT_READY,
                            format!(
                                "page action '{name}' could not start: the page's LingXia runtime \
                             and action metadata are not loaded"
                            ),
                        ));
                    }
                    tokio::time::sleep(Duration::from_millis(WAIT_POLL_MS).min(remaining())).await;
                }
                Some("pending") => {
                    started_run = true;
                    if remaining().is_zero() {
                        let _ = auto::page_eval(
                            &app,
                            page,
                            &format!(
                                "void window.__lxAutomationActionRuns?.delete({})",
                                serde_json::to_string(&token).expect("token serializes")
                            ),
                        )
                        .await;
                        return Err(page_error(
                            &app,
                            page,
                            E_TIMEOUT,
                            format!(
                                "page action '{name}' did not settle within {}ms",
                                timeout.as_millis()
                            ),
                        ));
                    }
                }
                Some("lost") => {
                    return Err(page_error(
                        &app,
                        page,
                        E_PAGE_NOT_ACTIVE,
                        format!(
                            "page action '{name}' was interrupted: the page document was replaced"
                        ),
                    ));
                }
                Some("settled") if answer.get("ok").and_then(|ok| ok.as_bool()) == Some(true) => {
                    return json_to_js(
                        &ctx,
                        answer.get("value").unwrap_or(&serde_json::Value::Null),
                    );
                }
                Some("settled") => {
                    let error = answer.get("error").cloned().unwrap_or_default();
                    let code = error
                        .get("code")
                        .and_then(|code| code.as_str())
                        .unwrap_or("");
                    let message = error
                        .get("message")
                        .and_then(|message| message.as_str())
                        .filter(|message| !message.is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("page action '{name}' failed"));
                    let mut extra = serde_json::Map::new();
                    extra.insert("action".into(), name.into());
                    extra.insert("cause".into(), error.clone());
                    return Err(page_error_with(
                        &app,
                        page,
                        page_action_code(code),
                        message,
                        extra,
                    ));
                }
                _ => {
                    return Err(crate::error::internal(format!(
                        "page action '{name}': unexpected page answer {answer}"
                    )));
                }
            }
        }
    }

    /// The page's accessibility tree (role, name, test id, state, bounds) in reading order.
    #[js_method]
    async fn tree(
        &self,
        ctx: JSContext,
        options: Optional<JSScreenshotOptions>,
    ) -> JSResult<JSValue> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let options = options.0.unwrap_or_default();
        let value = auto::page_tree(&app, options.page.as_deref())
            .await
            .map_err(fail(&app, options.page.as_deref()))?;
        json_to_js(&ctx, &value)
    }

    /// A GPU page's presentation counters (`ui.frame` and `ui.reveal`) and frame pacing over
    /// the last `windowMs`.
    #[js_method(rename = "uiFrame")]
    async fn ui_frame(
        &self,
        ctx: JSContext,
        options: Optional<JSFrameOptions>,
    ) -> JSResult<JSValue> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let options = options.0.unwrap_or_default();
        let value = auto::page_frame(&app, options.page.as_deref(), options.window_ms)
            .await
            .map_err(fail(&app, options.page.as_deref()))?;
        json_to_js(&ctx, &crate::js_payload::ui_frame(value))
    }

    /// Draw the renderer's frame-statistics HUD over a GPU page, or stop.
    #[js_method]
    async fn hud(&self, ctx: JSContext, options: JSHudOptions) -> JSResult<JSValue> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let value = auto::page_hud(&app, options.page.as_deref(), options.on)
            .await
            .map_err(fail(&app, options.page.as_deref()))?;
        json_to_js(&ctx, &value)
    }

    /// Lose a GPU page's WebGPU devices, or only the one the `css` canvas draws with:
    /// `{ devices, canvases }`.
    #[js_method(rename = "loseDevice")]
    async fn lose_device(&self, ctx: JSContext, options: JSLoseDeviceOptions) -> JSResult<JSValue> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let index = options.index.map(|index| index.max(0.0) as usize);
        let canvas = options.css.as_deref().map(|css| (css, index));
        let value = auto::page_lose_device(&app, options.page.as_deref(), canvas)
            .await
            .map_err(fail(&app, options.page.as_deref()))?;
        json_to_js(&ctx, &value)
    }

    /// Refuse WebGPU to every page for this test run: `'adapter'` makes `requestAdapter()`
    /// resolve null, `'device'` makes `requestDevice()` reject; absent lifts it. The attempt's
    /// end lifts it too.
    #[js_method(rename = "refuseWebGPU")]
    async fn refuse_webgpu(
        &self,
        ctx: JSContext,
        options: JSRefuseWebGpuOptions,
    ) -> JSResult<JSValue> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let refusal = match options.refuse.as_deref() {
            None => Ok(None),
            Some("adapter") => Ok(Some(crate::gpu::WebGpuRefusal::Adapter)),
            Some("device") => Ok(Some(crate::gpu::WebGpuRefusal::Device)),
            Some(other) => Err(format!(
                "E_INVALID_ARG: refuseWebGPU takes 'adapter' or 'device', not '{other}'"
            )),
        };
        let value = refusal
            .and_then(|refusal| refuse_webgpu_in_run(&ctx, refusal))
            .map_err(fail(&app, None))?;
        json_to_js(&ctx, &value)
    }

    /// Pin a GPU page's appearance and still its motion for this test run, or
    /// clear it (`{ clear: true }`); the attempt's end clears it too.
    /// `{ read: true }` answers the pin with the page's text scale and language.
    #[js_method]
    async fn environment(
        &self,
        ctx: JSContext,
        options: JSEnvironmentOptions,
    ) -> JSResult<JSValue> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let page_name = options.page.as_deref();
        let value = if options.read == Some(true) {
            // Reading changes nothing, so it needs no run.
            match auto::page_gpu(&app, page_name) {
                Ok((_, page)) => read_environment(page).await,
                Err(error) => Err(error),
            }
        } else {
            set_environment(&ctx, &app, &options).await
        }
        .map_err(fail(&app, page_name))?;
        json_to_js(&ctx, &value)
    }

    /// Hold an element of a GPU page hovered for this test run, or lift it
    /// (`hover: false`); the attempt's end lifts it too.
    #[js_method(rename = "pinState")]
    async fn pin_state(&self, ctx: JSContext, options: JSPinStateOptions) -> JSResult<()> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        pin_state(&ctx, &app, &options)
            .await
            .map_err(fail(&app, options.page.as_deref()))?;
        Ok(())
    }

    /// On a still GPU page, run `frames` canvas frames `deltaMs` apart.
    #[js_method(rename = "advanceFrames")]
    async fn advance_frames(
        &self,
        ctx: JSContext,
        options: JSAdvanceFramesOptions,
    ) -> JSResult<()> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        advance_frames(&ctx, &app, &options)
            .await
            .map_err(fail(&app, options.page.as_deref()))?;
        Ok(())
    }

    /// On a still GPU page, move its timers, clock and `closeAfterMs` countdowns by `ms`.
    #[js_method(rename = "advanceTime")]
    async fn advance_time(&self, ctx: JSContext, options: JSAdvanceTimeOptions) -> JSResult<()> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        advance_time(&ctx, &app, &options)
            .await
            .map_err(fail(&app, options.page.as_deref()))?;
        Ok(())
    }

    /// Freeze and advance a GPU page's animation clock by `ms` milliseconds, or clear (`clear: true`).
    #[js_method(rename = "advanceMotion")]
    async fn advance_motion(
        &self,
        ctx: JSContext,
        options: JSAdvanceMotionOptions,
    ) -> JSResult<()> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        advance_motion(&ctx, &app, &options)
            .await
            .map_err(fail(&app, options.page.as_deref()))?;
        Ok(())
    }

    #[js_method]
    async fn screenshot(
        &self,
        ctx: JSContext,
        options: Optional<JSScreenshotOptions>,
    ) -> JSResult<JSScreenshot> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let options = options.0.unwrap_or_default();
        let allow = options.allow_not_ready.unwrap_or(false);
        let bytes = auto::page_screenshot(&app, options.page.as_deref(), allow)
            .await
            .map_err(fail(&app, options.page.as_deref()))?;
        let (width, height) = png_dimensions(&bytes).unwrap_or((0, 0));
        Ok(JSScreenshot {
            format: "png".to_string(),
            base64: general_purpose::STANDARD.encode(&bytes),
            width,
            height,
        })
    }
}

/// The window feedback layer over one lxapp's window (its toast and dialogs), driven as a GPU
/// page is. It is no page: an option naming one is refused.
/// With no layer open a query matches nothing (absence asserts pass); other calls reject
/// `E_PAGE_NOT_READY`.
#[js_class(clone)]
pub(crate) struct JSFeedbackDriver {
    lxapp: Weak<LxApp>,
}

impl JSFeedbackDriver {
    pub(crate) fn new(lxapp: Weak<LxApp>) -> Self {
        Self { lxapp }
    }

    fn app(&self, ctx: &JSContext, page: &Option<String>) -> JSResult<Arc<LxApp>> {
        if page.is_some() {
            return Err(crate::error::invalid_arg(
                "the feedback layer is not a page: drop the page option",
            ));
        }
        upgrade_authorized(ctx, &self.lxapp)
    }

    /// The open layer, or `E_PAGE_NOT_READY` while none is.
    fn layer(
        &self,
        ctx: &JSContext,
        page: &Option<String>,
    ) -> JSResult<Arc<dyn lxapp::automation::gpu::GpuPageAutomation>> {
        auto::feedback(&self.app(ctx, page)?).map_err(auto_err)
    }
}

fn act_on(
    layer: Arc<dyn lxapp::automation::gpu::GpuPageAutomation>,
    css: &str,
    index: Option<usize>,
    action: auto::gpu::GpuAction,
) -> impl std::future::Future<Output = JSResult<()>> {
    let reply = layer.act(css, index, action);
    async move { reply.await.map_err(auto_err) }
}

#[js_class(rename = "FeedbackDriver")]
impl JSFeedbackDriver {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(HostError::new(rong::error::E_ILLEGAL_CONSTRUCTOR, "Use lx.automation()").into())
    }

    /// What a press at layer point `x`, `y` reaches: `{node, inside}`.
    #[js_method]
    async fn hit(&self, ctx: JSContext, options: JSHitOptions) -> JSResult<JSValue> {
        let app = self.app(&ctx, &options.page)?;
        let value = auto::feedback_hit(&app, &options.css, options.index, [options.x, options.y])
            .await
            .map_err(auto_err)?;
        json_to_js(&ctx, &value)
    }

    /// How many pointer inputs the layer has accepted.
    #[js_method(rename = "inputSeq")]
    async fn input_seq(
        &self,
        ctx: JSContext,
        options: Optional<JSInputSeqOptions>,
    ) -> JSResult<f64> {
        let options = options.0.unwrap_or_default();
        let app = self.app(&ctx, &options.page)?;
        Ok(auto::feedback_input_seq(&app).await.map_err(auto_err)? as f64)
    }

    /// Waits for the layer's press past `after` to end and its effects to commit.
    #[js_method]
    async fn settle(&self, ctx: JSContext, options: JSSettleOptions) -> JSResult<()> {
        let app = self.app(&ctx, &options.page)?;
        auto::feedback_settle(&app, options.after)
            .await
            .map_err(auto_err)
    }

    /// Model state of the feedback overlay (`toast`, `dialog`, `blocksInput`, `focused`).
    #[js_method]
    async fn state(&self, ctx: JSContext) -> JSResult<JSValue> {
        let app = self.app(&ctx, &None)?;
        let value = auto::feedback_state(&app);
        json_to_js(&ctx, &value)
    }

    #[js_method]
    async fn query(&self, ctx: JSContext, options: JSQueryOptions) -> JSResult<JSValue> {
        let app = self.app(&ctx, &options.page)?;
        let all = options.all.unwrap_or(false);
        if all && options.index.is_some() {
            return Err(crate::error::invalid_arg(
                "pass either all or index, not both",
            ));
        }
        let max_text = if options.full.unwrap_or(false) {
            None
        } else {
            Some(options.max_text.unwrap_or(DEFAULT_MAX_TEXT))
        };
        let within = options.within.map(|scope| auto::gpu::QueryScope {
            css: scope.css,
            index: scope.index,
        });
        let value = auto::feedback_query_within(
            &app,
            &options.css,
            within.as_ref(),
            options.index,
            all,
            max_text,
        )
        .await
        .map_err(auto_err)?;
        json_to_js(&ctx, &crate::js_payload::page_query(value))
    }

    #[js_method]
    async fn click(&self, ctx: JSContext, options: JSClickOptions) -> JSResult<()> {
        let layer = self.layer(&ctx, &options.page)?;
        let force = options.force.unwrap_or(false);
        act_on(
            layer,
            &options.css,
            options.index,
            auto::gpu::GpuAction::Click { force },
        )
        .await
    }

    #[js_method]
    async fn dblclick(&self, ctx: JSContext, options: JSClickOptions) -> JSResult<()> {
        let layer = self.layer(&ctx, &options.page)?;
        act_on(
            layer,
            &options.css,
            options.index,
            auto::gpu::GpuAction::DoubleClick,
        )
        .await
    }

    #[js_method]
    async fn blur(&self, ctx: JSContext, options: JSClickOptions) -> JSResult<()> {
        let layer = self.layer(&ctx, &options.page)?;
        act_on(
            layer,
            &options.css,
            options.index,
            auto::gpu::GpuAction::Blur,
        )
        .await
    }

    #[js_method(rename = "semanticAction")]
    async fn semantic_action(&self, ctx: JSContext, options: JSSemanticOptions) -> JSResult<()> {
        let layer = self.layer(&ctx, &options.page)?;
        let action = auto::gpu::GpuAction::Action { name: options.name };
        act_on(layer, &options.css, options.index, action).await
    }

    #[js_method(rename = "type")]
    async fn type_text(&self, ctx: JSContext, options: JSTypeOptions) -> JSResult<()> {
        let layer = self.layer(&ctx, &options.page)?;
        let action = auto::gpu::GpuAction::Type { text: options.text };
        act_on(layer, &options.css, options.index, action).await
    }

    #[js_method]
    async fn fill(&self, ctx: JSContext, options: JSTypeOptions) -> JSResult<()> {
        let layer = self.layer(&ctx, &options.page)?;
        let action = auto::gpu::GpuAction::Fill {
            text: options.text,
            force: options.force.unwrap_or(false),
        };
        act_on(layer, &options.css, options.index, action).await
    }

    #[js_method]
    async fn press(&self, ctx: JSContext, options: JSPressOptions) -> JSResult<()> {
        let layer = self.layer(&ctx, &options.page)?;
        let action = match options.held {
            Some(held) if options.key == "Space" => auto::gpu::GpuAction::HeldSpace(held),
            Some(_) => return Err(auto_err("E_INVALID_ARG: holdKey takes Space")),
            None => auto::gpu::GpuAction::Press { key: options.key },
        };
        act_on(
            layer,
            options.css.as_deref().unwrap_or(""),
            options.index,
            action,
        )
        .await
    }

    #[js_method(rename = "selectOption")]
    async fn select_option(&self, ctx: JSContext, options: JSSelectOptionOptions) -> JSResult<()> {
        let layer = self.layer(&ctx, &options.page)?;
        let action = auto::gpu::GpuAction::SelectOption {
            value: options.value,
        };
        act_on(layer, &options.css, options.index, action).await
    }

    #[js_method(rename = "scrollTo")]
    async fn scroll_to(&self, ctx: JSContext, options: JSScrollToOptions) -> JSResult<()> {
        let layer = self.layer(&ctx, &options.page)?;
        auto::gpu_reveal(layer.as_ref(), &options.css, options.index)
            .await
            .map_err(auto_err)
    }

    #[js_method]
    async fn tree(
        &self,
        ctx: JSContext,
        options: Optional<JSScreenshotOptions>,
    ) -> JSResult<JSValue> {
        let options = options.0.unwrap_or_default();
        let layer = self.layer(&ctx, &options.page)?;
        let value = layer.tree().await.map_err(auto_err)?;
        json_to_js(&ctx, &value)
    }

    #[js_method(rename = "uiFrame")]
    async fn ui_frame(
        &self,
        ctx: JSContext,
        options: Optional<JSFrameOptions>,
    ) -> JSResult<JSValue> {
        let options = options.0.unwrap_or_default();
        let layer = self.layer(&ctx, &options.page)?;
        let value = layer.metrics(options.window_ms).await.map_err(auto_err)?;
        json_to_js(&ctx, &crate::js_payload::ui_frame(value))
    }

    #[js_method]
    async fn screenshot(
        &self,
        ctx: JSContext,
        options: Optional<JSScreenshotOptions>,
    ) -> JSResult<JSScreenshot> {
        let options = options.0.unwrap_or_default();
        let layer = self.layer(&ctx, &options.page)?;
        let allow = options.allow_not_ready.unwrap_or(false);
        let bytes = layer.screenshot(allow).await.map_err(auto_err)?;
        let (width, height) = png_dimensions(&bytes).unwrap_or((0, 0));
        Ok(JSScreenshot {
            format: "png".to_string(),
            base64: general_purpose::STANDARD.encode(&bytes),
            width,
            height,
        })
    }
}

/// Read width/height from a PNG's IHDR chunk (bytes 16..24, big-endian).
pub(crate) fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((width, height))
}

#[cfg(test)]
mod tests {
    use super::{WaitProbe, is_transient_page_error, wait_state_satisfied};

    #[test]
    fn wait_retries_only_page_readiness_errors() {
        assert!(is_transient_page_error("page is not active: todo"));
        assert!(is_transient_page_error("page WebView is not ready"));
        assert!(is_transient_page_error(
            "The group or resource is not in the correct state (0x8007139F)"
        ));
        assert!(!is_transient_page_error("SyntaxError: invalid selector"));
    }

    #[test]
    fn wait_states_match_the_devtool_element_contract() {
        let visible = WaitProbe {
            exists: true,
            visible: true,
            enabled: true,
            editable: false,
        };
        assert!(wait_state_satisfied("attached", &visible));
        assert!(!wait_state_satisfied("exists", &visible), "not a state");
        assert!(wait_state_satisfied("visible", &visible));
        assert!(wait_state_satisfied("enabled", &visible));
        assert!(!wait_state_satisfied("editable", &visible));
        assert!(!wait_state_satisfied("hidden", &visible));

        let hidden = WaitProbe {
            exists: true,
            visible: false,
            enabled: false,
            editable: false,
        };
        assert!(wait_state_satisfied("hidden", &hidden));
        assert!(!wait_state_satisfied("detached", &hidden));

        let missing = WaitProbe {
            exists: false,
            visible: false,
            enabled: false,
            editable: false,
        };
        assert!(wait_state_satisfied("detached", &missing));
        assert!(!wait_state_satisfied("gone", &missing), "not a state");
        assert!(!wait_state_satisfied("hidden", &missing));
    }
}

#[cfg(all(test, feature = "runtime"))]
mod action_script_tests {
    use super::{action_script, split_action_error};
    use rong::{JSResult, Rong, RongJS, Source};
    use serde_json::{Value, json};

    /// Runs `setup`, then each script in order against one fake page whose
    /// `window` is the global, and returns every answer.
    fn run(setup: &str, scripts: Vec<String>) -> Vec<Value> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let setup = format!("globalThis.window = globalThis; {setup}");
        let answers = rt.block_on(async move {
            let pool = Rong::<RongJS>::builder()
                .shared()
                .workers(1)
                .build()
                .unwrap();
            let worker = pool.worker(0).unwrap();
            let handle = worker
                .spawn(
                    async move |js_runtime, _receiver| -> JSResult<Vec<String>> {
                        let ctx = js_runtime.context();
                        rong_modules::init(&ctx, ["timer"])?;
                        ctx.eval::<()>(Source::from_bytes(setup))?;
                        let mut answers = Vec::new();
                        for script in scripts {
                            let script =
                                format!("({script}).then((value) => JSON.stringify(value))");
                            answers
                                .push(ctx.eval_async::<String>(Source::from_bytes(script)).await?);
                        }
                        Ok(answers)
                    },
                )
                .await
                .unwrap();
            handle.join().await.unwrap()
        });
        answers
            .iter()
            .map(|answer| serde_json::from_str(answer).unwrap())
            .collect()
    }

    #[test]
    fn a_missing_runtime_is_not_ready() {
        let answers = run("", vec![action_script("t", Some(("save", None)), 5)]);
        assert_eq!(answers, vec![json!({ "state": "not-ready" })]);
    }

    #[test]
    fn a_slow_action_is_polled_until_it_settles() {
        let payload = json!({ "title": "Draft" });
        let answers = run(
            "window.__lxInvokePageAction = (name, payload) => \
               new Promise((resolve) => { globalThis.finish = () => resolve({ name, payload }); });",
            vec![
                action_script("t", Some(("save", Some(&payload))), 5),
                action_script("t", None, 5),
                "Promise.resolve((globalThis.finish(), true))".to_string(),
                action_script("t", None, 1000),
                action_script("t", None, 5),
            ],
        );
        assert_eq!(answers[0], json!({ "state": "pending" }));
        assert_eq!(answers[1], json!({ "state": "pending" }));
        assert_eq!(
            answers[3],
            json!({ "state": "settled", "ok": true, "value": { "name": "save", "payload": payload } })
        );
        assert_eq!(
            answers[4],
            json!({ "state": "lost" }),
            "a read outcome is released"
        );
    }

    #[test]
    fn gpu_action_errors_split_their_code() {
        assert_eq!(
            split_action_error("E_QUOTA: over quota"),
            ("E_QUOTA", "over quota")
        );
        assert_eq!(
            split_action_error("VIEW_ACTION: unknown action 'x': try y"),
            ("VIEW_ACTION", "unknown action 'x': try y")
        );
        assert_eq!(split_action_error("boom: it broke"), ("", "boom: it broke"));
        assert_eq!(split_action_error("no code"), ("", "no code"));
    }

    #[test]
    fn action_payload_preserves_own_proto_keys() {
        let payload: Value = serde_json::from_str(
            r#"{"__proto__":{"role":"admin"},"nested":{"__proto__":"value"}}"#,
        )
        .unwrap();
        let answers = run(
            "window.__lxInvokePageAction = (_name, payload) => ({ \
                own: Object.prototype.hasOwnProperty.call(payload, '__proto__'), \
                role: payload.__proto__.role, \
                nestedOwn: Object.prototype.hasOwnProperty.call(payload.nested, '__proto__'), \
                nestedValue: payload.nested.__proto__ \
            });",
            vec![action_script("t", Some(("save", Some(&payload))), 1000)],
        );
        assert_eq!(
            answers[0],
            json!({ "state": "settled", "ok": true, "value": {
                "own": true, "role": "admin", "nestedOwn": true, "nestedValue": "value"
            } })
        );
    }

    #[test]
    fn a_rejection_keeps_its_code_message_and_data() {
        let answers = run(
            "window.__lxInvokePageAction = () => \
               Promise.reject({ code: 'E_QUOTA', message: 'over quota', data: { limit: 3 } });",
            vec![action_script("t", Some(("save", None)), 1000)],
        );
        assert_eq!(
            answers[0],
            json!({
                "state": "settled",
                "ok": false,
                "error": { "code": "E_QUOTA", "message": "over quota", "data": { "limit": 3 } },
            })
        );
    }
}
