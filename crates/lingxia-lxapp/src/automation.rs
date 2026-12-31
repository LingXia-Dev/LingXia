//! Shared lower half for lxapp automation.
//!
//! Both automation front-ends — the devtool (`lxdev`) handlers and the
//! in-process `lx.automation()` JS API — delegate here, so target resolution,
//! navigation semantics (tab-bar guard, query append), and the DOM query
//! script can never drift between them. Errors are plain strings; each
//! front-end maps them into its own error type.

use crate::debug;
use crate::lxapp::LxApp;
use crate::startup::split_path_query;
use crate::{NavigationType, PageInstance};
#[cfg(feature = "webview")]
use lingxia_webview::WebView;
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

#[path = "automation_gpu.rs"]
pub mod gpu;
#[path = "automation_page_events.rs"]
pub mod page_events;
#[cfg(feature = "webview")]
#[path = "automation_page_script.rs"]
pub mod page_script;
#[path = "automation_snapshot.rs"]
pub mod snapshot;

/// The window feedback layer over `app`'s window (its toast and dialogs), automated as a GPU
/// page is. Not a page: no page name reaches it.
pub fn feedback(app: &Arc<LxApp>) -> Result<Arc<dyn gpu::GpuPageAutomation>, String> {
    crate::feedback::feedback_layer()
        .and_then(|layer| layer.automation(&app.appid))
        .ok_or_else(|| "E_PAGE_NOT_READY: no feedback layer is open over the app's window".into())
}

/// Model state of the feedback layer over `app`'s window (`toast`, `dialog`, `blocksInput`, `focused`).
pub fn feedback_state(app: &Arc<LxApp>) -> Value {
    crate::feedback::feedback_layer()
        .map(|layer| layer.state(&app.appid))
        .unwrap_or_else(|| {
            serde_json::json!({
                "toast": Value::Null,
                "dialog": Value::Null,
                "blocksInput": false,
                "focused": false,
            })
        })
}

/// Dispatch a window-level keyboard action to the focused feedback layer over `app`'s window.
pub async fn feedback_keyboard(
    app: &Arc<LxApp>,
    action: &lingxia_platform::traits::keyboard::AppKeyboardAction,
) -> Result<(), String> {
    use lingxia_platform::traits::keyboard::AppKeyboardAction;
    let layer = feedback(app)?;
    match action {
        AppKeyboardAction::Press { key, modifiers } => {
            let key = gpu_key_name(key, modifiers)?;
            layer.act("", None, gpu::GpuAction::Press { key }).await
        }
        AppKeyboardAction::Down { key } | AppKeyboardAction::Up { key } => {
            if key != "space" {
                return Err("E_INVALID_ARG: key down and up take space".into());
            }
            let held = matches!(action, AppKeyboardAction::Down { .. });
            layer.act("", None, gpu::GpuAction::HeldSpace(held)).await
        }
        AppKeyboardAction::Type { text, .. } => {
            layer
                .act("", None, gpu::GpuAction::Type { text: text.clone() })
                .await
        }
    }
}

/// Query the feedback layer. With none open nothing matches, so absence reads as absence while
/// actions on it wait.
pub async fn feedback_query(
    app: &Arc<LxApp>,
    css: &str,
    index: Option<usize>,
    all: bool,
    max_text: Option<usize>,
) -> Result<Value, String> {
    feedback_query_within(app, css, None, index, all, max_text).await
}

/// [`feedback_query`], optionally restricted to descendants of `within`.
pub async fn feedback_query_within(
    app: &Arc<LxApp>,
    css: &str,
    within: Option<&gpu::QueryScope>,
    index: Option<usize>,
    all: bool,
    max_text: Option<usize>,
) -> Result<Value, String> {
    let Ok(layer) = feedback(app) else {
        return Ok(if all {
            serde_json::json!({ "count": 0, "renderer": "gpu", "items": [] })
        } else {
            serde_json::json!({
                "exists": false, "renderer": "gpu", "index": index.unwrap_or(0), "count": 0,
                "visible": false, "inViewport": false, "enabled": false, "editable": false,
            })
        });
    };
    layer.query_within(css, within, index, all, max_text).await
}

/// Default bound for [`wait_page_runtime_ready`].
pub const PAGE_READY_TIMEOUT: Duration = Duration::from_secs(15);

/// Snapshot of one page's runtime state, shared by both front-ends.
#[derive(Debug, Clone, serde::Serialize)]
pub struct PageStatus {
    /// App id that owns the page.
    pub appid: String,
    /// Declarative page name from the manifest, when available.
    pub name: Option<String>,
    /// Runtime page path.
    pub path: String,
    /// Whether this page is the current foreground page.
    pub current: bool,
    /// Whether this page is in the navigation stack.
    pub in_stack: bool,
    /// Whether the page has dispatched `onReady`.
    pub ready: bool,
    /// Whether the page currently has an attached WebView.
    pub webview_attached: bool,
}

/// Resolve a running lxapp by id; empty or "current" means the active app.
pub fn resolve_lxapp(raw: &str) -> Result<Arc<LxApp>, String> {
    let trimmed = raw.trim();
    let appid = if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("current") {
        let (current, _, _) = crate::lxapp::get_current_lxapp();
        current_or_home(current, lingxia_host_config::home_app_id())?
    } else {
        trimmed.to_string()
    };
    crate::lxapp::try_get(&appid).ok_or_else(|| format!("lxapp is not active: {appid}"))
}

/// The host's home lxapp id.
pub fn home_appid() -> Option<&'static str> {
    lingxia_host_config::home_app_id()
}

/// A native-opened plugin page over the window, the app hosting it and its instance id.
pub fn front_plugin_page() -> Option<(Arc<LxApp>, String)> {
    #[cfg(feature = "js-appservice")]
    let front = crate::plugin_page::front();
    #[cfg(not(feature = "js-appservice"))]
    let front = None;
    front
}

/// The app "current" names: the front of the navigation stack, or — while
/// the stack is empty (the host has not shown an app yet after starting or
/// reconnecting, or the front app closed) — the host's home app, so a caller
/// learns which app to open instead of that there is none.
fn current_or_home(current: String, home: Option<&str>) -> Result<String, String> {
    if !current.is_empty() {
        return Ok(current);
    }
    home.map(str::to_string)
        .ok_or_else(|| "no current lxapp".to_string())
}

/// Resolve a page by configured name; `None`/"current" means the current page.
/// Returns the page and its configured name (when it has one).
pub fn resolve_page(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
) -> Result<(PageInstance, Option<String>), String> {
    let name = page_name.map(str::trim).filter(|value| !value.is_empty());
    match name {
        None => {
            let page = resolve_current_page(app)?;
            let name = page_name_for_path(app, &page.path());
            Ok((page, name))
        }
        Some(n) if n.eq_ignore_ascii_case("current") => {
            let page = resolve_current_page(app)?;
            let name = page_name_for_path(app, &page.path());
            Ok((page, name))
        }
        Some(n) => {
            if let Some(page) = app.get_page_by_instance_id_str(n) {
                let name = page_name_for_path(app, &page.path());
                return Ok((page, name));
            }
            let path = app
                .find_page_path_by_name(n)
                .ok_or_else(|| unknown_page_name(app, n))?;
            let page = resolve_active_page_by_path(app, &path)
                .ok_or_else(|| format!("page is not active: {n}"))?;
            Ok((page, Some(n.to_string())))
        }
    }
}

/// Where a page-coordinate gesture lands: the page instance and, where the
/// platform cannot find its view by webtag, the native view itself.
pub fn gesture_target(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
) -> Result<lingxia_platform::traits::gesture::GestureTarget, String> {
    let (page, _) = resolve_page(app, page_name)?;
    #[cfg(all(feature = "webview", any(target_os = "ios", target_os = "macos")))]
    let view = page
        .webview()
        .map(|webview| webview.get_swift_webview_ptr());
    #[cfg(not(all(feature = "webview", any(target_os = "ios", target_os = "macos"))))]
    let view = None;
    Ok(lingxia_platform::traits::gesture::GestureTarget::Page {
        app_id: app.appid.clone(),
        webtag: page.webtag().key().to_owned(),
        view,
    })
}

/// Which view the system gives a press at `at` of `target` (page CSS pixels, or window points),
/// and what that view reaches there: `{windowPoint, receiver: {kind, appId?, pageInstanceId?,
/// label}, node?}`. `node` is the press's node in a GPU page's or the feedback layer's presented
/// frame; a WebView page has none. `app` names the asking app, for a host that cannot name a
/// feedback layer's owner. `E_NOT_SUPPORTED` where the host cannot tell.
pub async fn input_receiver(
    target: lingxia_platform::traits::gesture::GestureTarget,
    at: [f64; 2],
    app: Option<String>,
) -> Result<Value, lingxia_error::Error> {
    use lingxia_platform::traits::gesture::Receiver;
    use lingxia_platform::traits::prelude::*;
    let platform = crate::get_platform()
        .ok_or_else(|| lingxia_error::Error::invalid_state("platform is not initialized"))?;
    let target_app = match &target {
        lingxia_platform::traits::gesture::GestureTarget::Page { app_id, .. } => {
            Some(app_id.clone())
        }
        _ => app,
    };
    let found = platform.input_receiver(target, at).await?;
    let hit = |frame: Arc<dyn gpu::GpuPageAutomation>| async move {
        match found.local_point {
            Some(point) => frame.hit(None, None, point).await.ok().and_then(|hit| {
                let node = hit.get("node").cloned().unwrap_or(Value::Null);
                (!node.is_null()).then_some(node)
            }),
            None => None,
        }
    };
    let (receiver, node) = match found.receiver {
        Receiver::Page {
            app_id,
            page_instance_id,
            label,
        } => {
            let node = match crate::try_get(&app_id)
                .map(|app| gpu::backend(&app, Some(&page_instance_id)))
            {
                Some(Ok(Some(frame))) => hit(frame).await,
                _ => None,
            };
            (
                serde_json::json!({
                    "kind": "page",
                    "appId": app_id,
                    "pageInstanceId": page_instance_id,
                    "label": label,
                }),
                node,
            )
        }
        Receiver::Feedback { app_id, label } => {
            // A host that cannot name the layer's app answers for the window the page is in.
            let app_id = app_id.or(target_app);
            let frame = crate::feedback::feedback_layer()
                .and_then(|layer| app_id.as_deref().and_then(|app| layer.automation(app)));
            let node = match frame {
                Some(frame) => hit(frame).await,
                None => None,
            };
            let mut receiver = serde_json::json!({"kind": "feedback", "label": label});
            if let Some(app_id) = app_id {
                receiver["appId"] = app_id.into();
            }
            (receiver, node)
        }
        Receiver::Chrome { label } => (serde_json::json!({"kind": "chrome", "label": label}), None),
        Receiver::System { label } => (serde_json::json!({"kind": "system", "label": label}), None),
        Receiver::Other { label } => (serde_json::json!({"kind": "other", "label": label}), None),
    };
    let mut answer = serde_json::json!({ "windowPoint": found.window_point, "receiver": receiver });
    if let Some(node) = node {
        answer["node"] = node;
    }
    Ok(answer)
}

fn resolve_current_page(app: &Arc<LxApp>) -> Result<PageInstance, String> {
    if let Some(page) = app
        .page_instance_runtime_info()
        .into_iter()
        .find(|page| page.current)
        .and_then(|page| app.get_page_by_instance_id_str(&page.instance_id))
    {
        return Ok(page);
    }
    app.current_page().map_err(|err| err.to_string())
}

/// What a WebView-only action answers in a build without WebView pages.
#[cfg(not(feature = "webview"))]
fn no_webview_page<T>(app: &Arc<LxApp>, page_name: Option<&str>) -> Result<T, String> {
    resolve_page(app, page_name)?;
    Err("E_NOT_SUPPORTED: this needs a WebView page; this build has no WebView support".into())
}

/// Evaluates `script` in the page's WebView; `None` when it has none (a GPU page, or a build
/// without WebView pages).
pub async fn eval_in_page_webview(
    page: &PageInstance,
    script: &str,
) -> Option<Result<Value, String>> {
    #[cfg(feature = "webview")]
    let evaluated = match page.webview() {
        Some(webview) => Some(
            webview
                .evaluate_javascript(script)
                .await
                .map_err(|err| err.to_string()),
        ),
        None => None,
    };
    #[cfg(not(feature = "webview"))]
    let evaluated = {
        let _ = (page, script);
        None
    };
    evaluated
}

#[cfg(feature = "webview")]
/// Resolve a page's attached WebView, erroring while it is not ready. A GPU page has none, which
/// is not a readiness problem: the caller asked for something only a WebView page does.
pub fn resolve_webview(app: &Arc<LxApp>, page_name: Option<&str>) -> Result<Arc<WebView>, String> {
    let (page, _) = resolve_page(app, page_name)?;
    attached_webview(page.renderer(), page.webview())
}

fn attached_webview<W>(renderer: crate::PageRenderer, webview: Option<W>) -> Result<W, String> {
    if renderer == crate::PageRenderer::Gpu {
        return Err(
            "E_NOT_SUPPORTED: this needs a WebView page; this page renders on the GPU".into(),
        );
    }
    webview.ok_or_else(|| "page WebView is not ready".to_string())
}

/// Whether the target page renders on the GPU: its input travels in-process, never via a key window.
pub fn page_is_gpu(app: &Arc<LxApp>, page_name: Option<&str>) -> bool {
    resolve_page(app, page_name).is_ok_and(|(page, _)| page.renderer() == crate::PageRenderer::Gpu)
}

/// A page name the session does not know, with the names it does know.
pub fn unknown_page_name(app: &Arc<LxApp>, page_name: &str) -> String {
    let configured: Vec<String> = app
        .page_entries()
        .into_iter()
        .map(|page| page.name)
        .collect();
    format!(
        "unknown page name: {page_name} (this session knows: {})",
        if configured.is_empty() {
            "none".to_string()
        } else {
            configured.join(", ")
        }
    )
}

/// Whether the configured page name exists in the app's manifest at all
/// (regardless of runtime state). `None`/"current" counts as known.
pub fn page_name_known(app: &Arc<LxApp>, page_name: Option<&str>) -> bool {
    match page_name.map(str::trim).filter(|value| !value.is_empty()) {
        None => true,
        Some(n) if n.eq_ignore_ascii_case("current") => true,
        Some(n) => {
            app.get_page_by_instance_id_str(n).is_some() || app.find_page_path_by_name(n).is_some()
        }
    }
}

fn resolve_active_page_by_path(app: &Arc<LxApp>, path: &str) -> Option<PageInstance> {
    let pages = app.page_instance_runtime_info();
    active_runtime_page_by_path(&pages, path)
        .and_then(|page| app.get_page_by_instance_id_str(&page.instance_id))
        .or_else(|| app.require_page(path).ok())
}

fn active_runtime_page_by_path<'a>(
    pages: &'a [crate::PageInstanceRuntimeInfo],
    path: &str,
) -> Option<&'a crate::PageInstanceRuntimeInfo> {
    pages
        .iter()
        .find(|page| page_paths_match(&page.path, path) && page.current)
        .or_else(|| {
            pages
                .iter()
                .filter(|page| page_paths_match(&page.path, path) && page.stack_index.is_some())
                .max_by_key(|page| page.stack_index)
        })
        // A window/float page is isolated: not on the nav stack and never
        // "current". Without this, `page: 'surface'` cannot drive a page that
        // `lx.nav.go({ page }, { placement: 'window' })` just opened. Only a
        // page-owned instance qualifies — that owner is what makes an instance
        // isolated — and only while it is mounted or visible, so a torn-down
        // or hidden instance can never stand in for a live one. Instance ids
        // are random, so they only break ties, after a visible page has won.
        .or_else(|| {
            pages
                .iter()
                .filter(|page| {
                    page_paths_match(&page.path, path)
                        && page.stack_index.is_none()
                        && page.state.webview_ready
                        && isolated_owner(&page.owner)
                        && matches!(page.lifecycle.as_str(), "visible" | "mounted")
                })
                .max_by_key(|page| (page.lifecycle == "visible", page.instance_id.as_str()))
        })
}

/// Owners whose instances are isolated: a page-owned surface, and a browser start page.
fn isolated_owner(owner: &crate::PageOwner) -> bool {
    match owner {
        crate::PageOwner::Page(_) => true,
        crate::PageOwner::Scene(scene) => scene.0 == crate::lxapp::BROWSER_START_SCENE,
        crate::PageOwner::Host => false,
    }
}

pub use crate::startup::page_paths_match;

/// The configured page name for a runtime path, when one exists.
pub fn page_name_for_path(app: &Arc<LxApp>, path: &str) -> Option<String> {
    app.runtime_info()
        .page_entries
        .into_iter()
        .find(|entry| page_paths_match(&entry.path, path))
        .map(|entry| entry.name)
        .filter(|name| !name.is_empty())
}

/// Build a [`PageStatus`] for one resolved page.
pub fn page_status(app: &Arc<LxApp>, page: &PageInstance, name: Option<&str>) -> PageStatus {
    let info = app.runtime_info();
    let path = page.path();
    let instance_id = page.instance_id_string();
    if let Some(runtime_page) = app
        .page_instance_runtime_info()
        .into_iter()
        .find(|runtime_page| runtime_page.instance_id == instance_id)
    {
        return PageStatus {
            appid: info.appid,
            name: name.map(str::to_string),
            path: runtime_page.path,
            current: runtime_page.current,
            in_stack: runtime_page.stack_index.is_some(),
            ready: runtime_page.state.ready,
            webview_attached: runtime_page.state.webview_attached,
        };
    }
    let state = page.automation_state();
    PageStatus {
        appid: info.appid,
        name: name.map(str::to_string),
        current: info
            .current_page
            .as_deref()
            .is_some_and(|current| page_paths_match(current, &path)),
        in_stack: info
            .page_stack
            .iter()
            .any(|stack_page| page_paths_match(stack_page, &path)),
        ready: state.ready,
        webview_attached: state.webview_attached,
        path,
    }
}

/// [`PageStatus`] for every configured page of the app.
pub fn list_page_statuses(app: &Arc<LxApp>) -> Vec<PageStatus> {
    let info = app.runtime_info();
    let runtime_pages = app.page_instance_runtime_info();
    info.page_entries
        .iter()
        .map(|entry| {
            let runtime_page = active_runtime_page_by_path(&runtime_pages, &entry.path);
            PageStatus {
                appid: info.appid.clone(),
                name: (!entry.name.is_empty()).then(|| entry.name.clone()),
                path: entry.path.clone(),
                current: runtime_page.is_some_and(|page| page.current),
                in_stack: runtime_page.is_some_and(|page| page.stack_index.is_some()),
                ready: runtime_page.is_some_and(|page| page.state.ready),
                webview_attached: runtime_page.is_some_and(|page| page.state.webview_attached),
            }
        })
        .collect()
}

// ===================== navigation =====================

fn normalize_tabbar_path(url: &str) -> String {
    let (path, _) = split_path_query(url);
    let mut trimmed = path.trim_start_matches('/').to_string();
    if let Some(dot_pos) = trimmed.rfind('.')
        && trimmed.rfind('/').is_none_or(|slash| dot_pos > slash)
    {
        trimmed.truncate(dot_pos);
    }
    trimmed
}

/// Pick the default destination for a page shortcut using the live app configuration.
pub fn shortcut_navigation(app: &LxApp, name: &str) -> NavigationType {
    if app
        .find_page_path_by_name(name)
        .is_some_and(|path| is_tabbar_page_url(app, &path))
    {
        NavigationType::SwitchTab
    } else {
        NavigationType::Forward
    }
}

fn is_tabbar_page_url(app: &LxApp, url: &str) -> bool {
    let Some(tabbar) = app.get_tabbar() else {
        return false;
    };
    let target = normalize_tabbar_path(url);
    tabbar
        .items
        .iter()
        .any(|item| normalize_tabbar_path(&item.page_path) == target)
}

/// Navigate the app's page stack to a configured page by name and return the
/// landed page (+ configured name).
///
/// Enforces the same rules as the runtime navigation APIs: `Replace`
/// (redirect) may not target a tab-bar page, and `query` is appended to the
/// resolved page path.
///
/// `wait_ready` awaits the destination WebView before returning — correct for
/// an off-thread caller (the devtool) that wants a settled page. An in-process
/// caller (`lx.automation()` from an lxapp's own Logic) **must** pass `false`:
/// awaiting readiness there deadlocks, since the single logic thread that would
/// signal readiness is the one blocked on this call. That matches the
/// fire-and-forget semantics of `lx.nav.go`.
pub async fn navigate(
    app: &Arc<LxApp>,
    page_name: &str,
    query: Option<&Value>,
    kind: NavigationType,
    wait_ready: bool,
) -> Result<(PageInstance, Option<String>), String> {
    let page_name = page_name.trim();
    if page_name.is_empty() {
        return Err("page name is required".to_string());
    }
    let path = app
        .find_page_path_by_name(page_name)
        .ok_or_else(|| unknown_page_name(app, page_name))?;
    let target_url = match query {
        Some(query) => crate::append_page_query(path, query)?,
        None => path,
    };

    if kind == NavigationType::Replace && is_tabbar_page_url(app, &target_url) {
        return Err("a tab page cannot replace a page".to_string());
    }

    app.ensure_page_exists(&target_url)
        .map_err(|err| err.to_string())?;
    let target_page = if kind == NavigationType::Launch {
        app.relaunch(&target_url)
    } else {
        let current_path = app
            .peek_current_page_path()
            .ok_or_else(|| "no current page".to_string())?;
        app.get_page(&current_path)
            .ok_or_else(|| "current page not found".to_string())?
            .navigate_to_url(&target_url, kind)
    }
    .map_err(|err| err.to_string())?;
    if wait_ready {
        target_page
            .wait_webview_ready()
            .await
            .map_err(|err| err.to_string())?;
    }

    // The instance the navigation landed on, not whatever the platform last
    // reported as current: that report lags a fresh page by a frame or more.
    let name = page_name_for_path(app, &target_page.path());
    Ok((target_page, name))
}

/// Press a navigation bar button as the user would (see
/// [`LxApp::user_leave`]): a page holding the leave guard stays and is asked.
/// Returns the page the app is on afterwards. See [`navigate`] for the
/// `wait_ready` contract.
pub async fn user_leave(
    app: &Arc<LxApp>,
    reason: crate::page::LeaveReason,
    wait_ready: bool,
) -> Result<(PageInstance, Option<String>), String> {
    app.user_leave(reason).map_err(|err| err.to_string())?;
    let (page, name) = resolve_page(app, None)?;
    if wait_ready {
        page.wait_webview_ready()
            .await
            .map_err(|err| err.to_string())?;
    }
    Ok((page, name))
}

/// Navigate back `delta` pages and return the app and page it landed on (+
/// configured name). At the root of an lxapp other than the home one, back
/// leaves it through the user's back path (iOS closes it) and lands on the
/// lxapp it reveals.
/// See [`navigate`] for the `wait_ready` contract.
pub async fn navigate_back(
    app: &Arc<LxApp>,
    delta: u32,
    wait_ready: bool,
) -> Result<(Arc<LxApp>, PageInstance, Option<String>), String> {
    let landed = if app.get_page_stack_size() <= 1 {
        if app.is_home_lxapp {
            return Err("already at the root of the home lxapp".to_string());
        }
        app.handle_back_press();
        resolve_lxapp("current")?
    } else {
        app.current_page()
            .map_err(|err| err.to_string())?
            .navigate_back(delta)
            .map_err(|err| err.to_string())?;
        app.clone()
    };
    let (page, name) = resolve_page(&landed, None)?;
    if wait_ready {
        page.wait_webview_ready()
            .await
            .map_err(|err| err.to_string())?;
    }
    Ok((landed, page, name))
}

/// The lxapp in front of `app` while `app` is covered: another lxapp tops the
/// navigation stack. `None` when `app` is in front or nothing is.
pub fn covering_lxapp(app: &LxApp) -> Option<String> {
    let (front, _, _) = crate::lxapp::get_current_lxapp();
    (!front.is_empty() && front != app.appid).then_some(front)
}

/// Bring `app` in front when another lxapp covers it, as reopening it from a
/// link does. Returns the lxapp it was brought over.
pub fn bring_forward(app: &Arc<LxApp>) -> Result<Option<String>, String> {
    let Some(front) = covering_lxapp(app) else {
        return Ok(None);
    };
    crate::lxapp::open_lxapp(&app.appid, crate::LxAppStartupOptions::new(""))
        .map_err(|err| format!("failed to bring {} forward: {err}", app.appid))?;
    Ok(Some(front))
}

/// How long a page may sit unshown under another lxapp before the wait gives
/// up: a recall that just ran shows the page a few frames later.
const COVERED_GRACE: Duration = Duration::from_millis(1000);

/// Wait until `page` has dispatched `onReady`, bounded by `timeout`.
///
/// Fails when the page WebView reports an error, or when the instance is
/// disposed first — e.g. the app's own pending `lx.nav.reset` replaced it. Only
/// an off-Logic-thread caller may await this; see [`navigate`].
pub async fn wait_page_runtime_ready(
    app: &Arc<LxApp>,
    page: &PageInstance,
    timeout: Duration,
) -> Result<(), String> {
    let deadline = tokio::time::Instant::now() + timeout;
    let instance_id = page.instance_id_string();
    let mut covered_since = None;
    loop {
        let state = page.automation_state();
        if let Some(error) = state.webview_error {
            return Err(format!(
                "page WebView failed before runtime became ready: {error}"
            ));
        }
        if state.ready {
            return Ok(());
        }
        if let Some(error) = gpu::first_frame_failure(&instance_id).await {
            return Err(error);
        }
        // A page under another lxapp is never shown, so it never becomes ready.
        match covering_lxapp(app).filter(|_| state.lifecycle != "visible") {
            Some(front) => {
                let since = *covered_since.get_or_insert_with(tokio::time::Instant::now);
                if since.elapsed() >= COVERED_GRACE {
                    return Err(format!(
                        "another lxapp ({front}) is in front of {}; pass --app {} to bring it forward, or close {front}",
                        app.appid, app.appid
                    ));
                }
            }
            None => covered_since = None,
        }
        if app.get_page_by_instance_id_str(&instance_id).is_none() {
            let current = app
                .peek_current_page_path()
                .unwrap_or_else(|| "none".to_string());
            return Err(format!(
                "page instance {instance_id} ({}) was disposed before runtime became ready; \
                 current page is {current}",
                page.path()
            ));
        }
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return Err(format!(
                "timed out after {}ms waiting for page {instance_id} to become ready",
                timeout.as_millis()
            ));
        }
        tokio::time::sleep(std::cmp::min(
            Duration::from_millis(50),
            deadline.saturating_duration_since(now),
        ))
        .await;
    }
}

// ===================== page WebView actions =====================

/// Evaluate JavaScript in the target page WebView.
#[cfg_attr(not(feature = "webview"), allow(unused_variables))]
pub async fn page_eval(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    js: &str,
) -> Result<Value, String> {
    #[cfg(feature = "webview")]
    let result = resolve_webview(app, page_name)?
        .evaluate_javascript(js)
        .await
        .map_err(|err| err.to_string());
    #[cfg(not(feature = "webview"))]
    let result = no_webview_page(app, page_name);
    result
}

/// Query DOM nodes in the target page; returns the query-script payload.
pub async fn page_query(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    selector: &str,
    index: Option<usize>,
    all: bool,
    max_text: Option<usize>,
) -> Result<Value, String> {
    page_query_within(app, page_name, selector, None, index, all, max_text).await
}

/// [`page_query`], optionally restricted to descendants of `within`.
pub async fn page_query_within(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    selector: &str,
    within: Option<&gpu::QueryScope>,
    index: Option<usize>,
    all: bool,
    max_text: Option<usize>,
) -> Result<Value, String> {
    if let Some(page) = gpu::backend(app, page_name)? {
        return page
            .query_within(selector, within, index, all, max_text)
            .await;
    }
    let script = build_query_script_within(selector, within, index, all, max_text)?;
    page_eval(app, page_name, &script).await
}

/// Run page action `name` on a GPU page within `timeout`, polling its result once per
/// frame; `Ok(None)` for a WebView page. Failures read `CODE: message`.
pub async fn page_gpu_action(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    name: &str,
    args: Option<Value>,
    timeout: Duration,
) -> Result<Option<Value>, String> {
    let started = std::time::Instant::now();
    let page = loop {
        match gpu::backend(app, page_name) {
            Ok(None) => return Ok(None),
            Ok(Some(page)) => break page,
            // Not presented yet: readiness is part of the budget, as for a WebView page.
            Err(error) if started.elapsed() < timeout => {
                debug!("page action '{name}' waits for the GPU page: {error}");
                tokio::time::sleep(ACTION_POLL).await;
            }
            Err(error) => return Err(error),
        }
    };
    gpu_action(page.as_ref(), name, args, started + timeout)
        .await
        .map(Some)
}

/// Start `name` and poll its result about once per frame until `deadline`.
async fn gpu_action(
    page: &dyn gpu::GpuPageAutomation,
    name: &str,
    args: Option<Value>,
    deadline: std::time::Instant,
) -> Result<Value, String> {
    let started = std::time::Instant::now();
    let call = page.action(name, args).await?;
    loop {
        if let Some(value) = page.result(call).await? {
            return Ok(value);
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!(
                "E_TIMEOUT: page action '{name}' did not settle within {}ms",
                started.elapsed().as_millis()
            ));
        }
        tokio::time::sleep(ACTION_POLL).await;
    }
}

/// How often a GPU page action is polled: about once per frame.
const ACTION_POLL: Duration = Duration::from_millis(16);

/// Click the matching DOM node.
pub async fn page_click(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    selector: &str,
    index: Option<usize>,
) -> Result<(), String> {
    page_click_with(app, page_name, selector, index, false).await
}

/// [`page_click`], optionally forced: see `ClickOptions::force`.
#[cfg_attr(not(feature = "webview"), allow(unused_variables))]
pub async fn page_click_with(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    selector: &str,
    index: Option<usize>,
    force: bool,
) -> Result<(), String> {
    if let Some(page) = gpu::backend(app, page_name)? {
        return page
            .act(selector, index, gpu::GpuAction::Click { force })
            .await;
    }
    #[cfg(feature = "webview")]
    let result = resolve_webview(app, page_name)?
        .click(selector, lingxia_webview::ClickOptions { index, force })
        .await
        .map_err(|err| err.to_string());
    #[cfg(not(feature = "webview"))]
    let result = no_webview_page(app, page_name);
    result
}

/// Hover the match as a resting pointer would; it stays hovered until the next hover. A
/// WebView page gets the pointer events a hover sends.
pub async fn page_hover(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    selector: &str,
    index: Option<usize>,
) -> Result<(), String> {
    if let Some(page) = gpu::backend(app, page_name)? {
        return page.pin_state(selector, index, true).await.map(|_| ());
    }
    #[cfg(feature = "webview")]
    let result = async {
        let (page, _) = resolve_page(app, page_name)?;
        let instance = page.instance_id_string();
        let webview = resolve_webview(app, Some(&instance))?;
        let target = page_script::target(selector, index);
        let args = serde_json::json!({ "target": target, "action": "hover" });
        page_script::call(&webview, &instance, "probe", args).await?;
        let args = serde_json::json!({ "target": target });
        page_script::call(&webview, &instance, "hover", args).await
    }
    .await
    .map(|_| ());
    #[cfg(not(feature = "webview"))]
    let result = no_webview_page(app, page_name);
    result
}

/// A query payload's checked state; `None` where the element has none.
fn checked_state(found: &Value) -> Option<bool> {
    match &found["checked"] {
        Value::Bool(checked) => Some(*checked),
        Value::String(text) if text == "true" => Some(true),
        Value::String(text) if text == "false" => Some(false),
        _ => None,
    }
}

/// Click the match unless it is already `checked` (or unchecked), then wait for the frame that
/// shows the new state. Answers whether it clicked.
pub async fn page_set_checked(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    selector: &str,
    index: Option<usize>,
    checked: bool,
) -> Result<bool, String> {
    let found = page_query(app, page_name, selector, index, false, Some(0)).await?;
    if found["exists"] == false {
        return Err(format!("E_NOT_FOUND: no element matches {selector}"));
    }
    let current = checked_state(&found).ok_or_else(|| {
        format!("E_NOT_CHECKABLE: {selector} has no checked state (checkbox, switch, radio)")
    })?;
    if current == checked {
        return Ok(false);
    }
    if found["enabled"] == false {
        return Err(format!("E_DISABLED: {selector} is disabled"));
    }
    page_click(app, page_name, selector, index).await?;
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        let now = page_query(app, page_name, selector, index, false, Some(0)).await?;
        if checked_state(&now) == Some(checked) {
            return Ok(true);
        }
        if std::time::Instant::now() >= deadline {
            let state = if current { "checked" } else { "unchecked" };
            return Err(format!(
                "E_CHECK_FAILED: {selector} stayed {state} after the click"
            ));
        }
        tokio::time::sleep(ACTION_POLL).await;
    }
}

/// Type text into the matching editable node without clearing it.
#[cfg_attr(not(feature = "webview"), allow(unused_variables))]
pub async fn page_type(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    selector: &str,
    index: Option<usize>,
    text: &str,
) -> Result<(), String> {
    if let Some(page) = gpu::backend(app, page_name)? {
        let text = text.to_owned();
        return page
            .act(selector, index, gpu::GpuAction::Type { text })
            .await;
    }
    #[cfg(feature = "webview")]
    let result = resolve_webview(app, page_name)?
        .type_text(
            selector,
            text,
            lingxia_webview::TypeOptions {
                index,
                replace: false,
            },
        )
        .await
        .map_err(|err| err.to_string());
    #[cfg(not(feature = "webview"))]
    let result = no_webview_page(app, page_name);
    result
}

/// Replace the matching editable node's content with `text`.
pub async fn page_fill(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    selector: &str,
    index: Option<usize>,
    text: &str,
) -> Result<(), String> {
    page_fill_with(app, page_name, selector, index, text, false).await
}

/// [`page_fill`], optionally forced: see `FillOptions::force`.
#[cfg_attr(not(feature = "webview"), allow(unused_variables))]
pub async fn page_fill_with(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    selector: &str,
    index: Option<usize>,
    text: &str,
    force: bool,
) -> Result<(), String> {
    if let Some(page) = gpu::backend(app, page_name)? {
        let text = text.to_owned();
        return page
            .act(selector, index, gpu::GpuAction::Fill { text, force })
            .await;
    }
    #[cfg(feature = "webview")]
    let result = resolve_webview(app, page_name)?
        .fill(
            selector,
            text,
            lingxia_webview::FillOptions { index, force },
        )
        .await
        .map_err(|err| err.to_string());
    #[cfg(not(feature = "webview"))]
    let result = no_webview_page(app, page_name);
    result
}

/// Send a key press to the target page WebView.
#[cfg_attr(not(feature = "webview"), allow(unused_variables))]
pub async fn page_press(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    key: &str,
    selector: Option<&str>,
    index: Option<usize>,
) -> Result<(), String> {
    if let Some(page) = gpu::backend(app, page_name)? {
        let key = key.to_owned();
        return page
            .act(selector.unwrap_or(""), index, gpu::GpuAction::Press { key })
            .await;
    }
    #[cfg(feature = "webview")]
    let result = resolve_webview(app, page_name)?
        .press(
            key,
            lingxia_webview::PressOptions {
                selector: selector.map(ToOwned::to_owned),
                index,
            },
        )
        .await
        .map_err(|err| err.to_string());
    #[cfg(not(feature = "webview"))]
    let result = no_webview_page(app, page_name);
    result
}

/// A window-level key request on the current GPU page, run in-process: its window is never
/// made key or brought forward. Text goes to the editor that has focus.
pub async fn gpu_page_keyboard(
    app: &Arc<LxApp>,
    action: &lingxia_platform::traits::keyboard::AppKeyboardAction,
) -> Result<(), String> {
    use lingxia_platform::traits::keyboard::AppKeyboardAction;
    match action {
        AppKeyboardAction::Press { key, modifiers } => {
            let key = gpu_key_name(key, modifiers)?;
            page_press(app, None, &key, None, None).await
        }
        AppKeyboardAction::Down { key } | AppKeyboardAction::Up { key } => {
            if key != "space" {
                return Err("E_INVALID_ARG: key down and up take space".into());
            }
            let held = matches!(action, AppKeyboardAction::Down { .. });
            gpu::backend(app, None)?
                .ok_or("E_NOT_SUPPORTED: held keys need a GPU page")?
                .act("", None, gpu::GpuAction::HeldSpace(held))
                .await
        }
        AppKeyboardAction::Type { text, .. } => page_type(app, None, "", None, text).await,
    }
}

/// A window key press as the DOM key name a GPU page's focused element takes. A GPU page
/// is driven in-process so a covered window is never activated; only Shift chords exist there.
pub fn gpu_key_name(
    key: &str,
    modifiers: &[lingxia_platform::traits::keyboard::AppKeyboardModifier],
) -> Result<String, String> {
    let mut shift = false;
    for modifier in modifiers {
        match modifier {
            lingxia_platform::traits::keyboard::AppKeyboardModifier::Shift => shift = true,
            other => {
                return Err(format!(
                    "E_NOT_SUPPORTED: modifier {other:?} on a GPU page; press the control's key directly"
                ));
            }
        }
    }
    let key = key.trim();
    let name = match key.to_ascii_lowercase().as_str() {
        "return" | "enter" => "Enter",
        "tab" => "Tab",
        "escape" | "esc" => "Escape",
        "space" => "Space",
        "left" | "arrowleft" => "ArrowLeft",
        "right" | "arrowright" => "ArrowRight",
        "up" | "arrowup" => "ArrowUp",
        "down" | "arrowdown" => "ArrowDown",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        _ if key.chars().count() == 1 => key,
        _ => return Err(format!("E_NOT_SUPPORTED: key {key:?} on a GPU page")),
    };
    Ok(if shift {
        format!("Shift+{name}")
    } else {
        name.to_owned()
    })
}

#[cfg(test)]
mod gpu_key_tests {
    use super::gpu_key_name;
    use lingxia_platform::traits::keyboard::AppKeyboardModifier;

    /// A GPU page has no WebView by design; saying "not ready" sent authors after a readiness bug.
    #[test]
    fn a_webview_only_call_on_a_gpu_page_is_unsupported_not_unready() {
        let gpu = super::attached_webview::<()>(crate::PageRenderer::Gpu, None).unwrap_err();
        assert!(gpu.starts_with("E_NOT_SUPPORTED:"), "{gpu}");
        let web = super::attached_webview::<()>(crate::PageRenderer::Webview, None).unwrap_err();
        assert_eq!(web, "page WebView is not ready");
        assert_eq!(
            super::attached_webview(crate::PageRenderer::Webview, Some(7)),
            Ok(7)
        );
    }

    #[test]
    fn window_key_names_map_to_the_gpu_page_vocabulary() {
        assert_eq!(gpu_key_name("return", &[]).unwrap(), "Enter");
        assert_eq!(gpu_key_name("down", &[]).unwrap(), "ArrowDown");
        assert_eq!(gpu_key_name("ArrowLeft", &[]).unwrap(), "ArrowLeft");
        assert_eq!(gpu_key_name("End", &[]).unwrap(), "End");
        assert_eq!(gpu_key_name("s", &[]).unwrap(), "s");
        assert_eq!(
            gpu_key_name("tab", &[AppKeyboardModifier::Shift]).unwrap(),
            "Shift+Tab"
        );
    }

    #[test]
    fn a_chord_a_gpu_page_cannot_take_is_refused_not_sent_to_the_window() {
        let err = gpu_key_name("a", &[AppKeyboardModifier::Command]).unwrap_err();
        assert!(err.starts_with("E_NOT_SUPPORTED"), "{err}");
        let err = gpu_key_name("backspace", &[]).unwrap_err();
        assert!(err.starts_with("E_NOT_SUPPORTED"), "{err}");
    }
}

/// Capture a PNG screenshot of the target page; see [`gpu::GpuPageAutomation::screenshot`]
/// for `allow_not_ready`.
#[cfg_attr(not(feature = "webview"), allow(unused_variables))]
pub async fn page_screenshot(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    allow_not_ready: bool,
) -> Result<Vec<u8>, String> {
    if let Some(page) = gpu::backend(app, page_name)? {
        return page.screenshot(allow_not_ready).await;
    }
    #[cfg(feature = "webview")]
    let result = resolve_webview(app, page_name)?
        .take_screenshot()
        .await
        .map_err(|err| err.to_string());
    #[cfg(not(feature = "webview"))]
    let result = no_webview_page(app, page_name);
    result
}

/// The page's accessibility tree, in reading order: `{ renderer?, nodes: [{ role,
/// name, testId?, bounds, states…, children? }] }`. A GPU page answers from its
/// semantic projection, a WebView page from roles and names in its DOM.
pub async fn page_tree(app: &Arc<LxApp>, page_name: Option<&str>) -> Result<Value, String> {
    if let Some(page) = gpu::backend(app, page_name)? {
        return page.tree().await;
    }
    page_eval(app, page_name, DOM_TREE_SCRIPT).await
}

/// The page's outline in the browser snapshot's grammar, from `root` (a selector, or a ref
/// as `aria-ref=eN`) when given. Refs name nodes of this page instance only.
pub async fn page_snapshot(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    root: Option<(&str, Option<usize>)>,
    options: &snapshot::SnapshotOptions,
) -> Result<Value, String> {
    if let Some((instance, page)) = gpu::instance_backend(app, page_name)? {
        return snapshot::gpu_snapshot(page.as_ref(), &instance, root, options).await;
    }
    #[cfg(feature = "webview")]
    let result = web_snapshot(app, page_name, root, options).await;
    #[cfg(not(feature = "webview"))]
    let result = no_webview_page(app, page_name);
    result
}

/// A WebView page's snapshot from the page script; `role`/`name` filter its JSON here.
#[cfg(feature = "webview")]
async fn web_snapshot(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    root: Option<(&str, Option<usize>)>,
    options: &snapshot::SnapshotOptions,
) -> Result<Value, String> {
    options.validate()?;
    let (page, _) = resolve_page(app, page_name)?;
    let instance = page.instance_id_string();
    let webview = resolve_webview(app, Some(&instance))?;
    let filtered = options.filtered();
    let mut args = serde_json::json!({
        "format": if filtered { "json" } else { options.format.as_deref().unwrap_or("text") },
        "max_nodes": options.max_nodes,
        "max_chars": options.max_chars,
        "since": if filtered { None } else { options.since.as_deref() },
        "full": options.full,
    });
    if let Some((css, index)) = root {
        args["root"] = page_script::target(css, index);
    }
    let mut value = page_script::call(&webview, &instance, "snapshot", args).await?;
    if filtered && let Some(object) = value.as_object_mut() {
        let nodes = object
            .remove("nodes")
            .and_then(|nodes| nodes.as_array().cloned())
            .unwrap_or_default();
        let scope = format!("{instance}\u{0}filter");
        object.extend(snapshot::render(&nodes, options, &scope));
    }
    value["renderer"] = serde_json::json!("webview");
    Ok(value)
}

/// A selector naming exactly the element of a WebView page's snapshot ref.
#[cfg_attr(not(feature = "webview"), allow(unused_variables))]
pub async fn web_ref_selector(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    reference: &str,
) -> Result<String, String> {
    #[cfg(feature = "webview")]
    let result = async {
        let (page, _) = resolve_page(app, page_name)?;
        let instance = page.instance_id_string();
        let webview = resolve_webview(app, Some(&instance))?;
        page_script::ref_selector(&webview, &instance, reference).await
    }
    .await;
    #[cfg(not(feature = "webview"))]
    let result = no_webview_page(app, page_name);
    result
}

/// A GPU page's presentation counters: `{ renderer, page, commit, firstPresentAt,
/// lastPresentAt, frames, workerQueueUs, evalMs, imageCacheBytes, imageCacheEntries,
/// imageBitmapBytes, animationFrames, frameCallbacks, wakeups, reveal: { deadlines, watchdogs, windowCovered,
/// covers, snapshotShown, lastCoverMs, lastReveal }, hud, pacing }`, `pacing` over the last
/// `window_ms`. A WebView page has none.
pub async fn page_frame(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    window_ms: Option<u64>,
) -> Result<Value, String> {
    // An app still opening has no page yet, which is not a WebView page.
    resolve_page(app, page_name)?;
    match gpu::backend(app, page_name)? {
        Some(page) => page.metrics(window_ms).await,
        None => Err("E_NOT_SUPPORTED: frame counters are for GPU pages".into()),
    }
}

/// Draw the frame-statistics HUD over a GPU page, or stop: `{ hud }`.
pub async fn page_hud(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    on: bool,
) -> Result<Value, String> {
    match gpu::backend(app, page_name)? {
        Some(page) => page.hud(on).await,
        None => Err("E_NOT_SUPPORTED: the frame HUD is for GPU pages".into()),
    }
}

/// Lose a GPU page's WebGPU devices, or only the one the `canvas` match draws with:
/// `{ devices, canvases }`.
pub async fn page_lose_device(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    canvas: Option<(&str, Option<usize>)>,
) -> Result<Value, String> {
    match gpu::backend(app, page_name)? {
        Some(page) => page.lose_device(canvas).await,
        None => Err("E_NOT_SUPPORTED: WebGPU canvases are on GPU pages".into()),
    }
}

/// The GPU page `page_name` resolves to, with its page instance id; for a
/// test-run override that must outlive the call.
pub fn page_gpu(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
) -> Result<(String, Arc<dyn gpu::GpuPageAutomation>), String> {
    gpu::instance_backend(app, page_name)?
        .ok_or_else(|| "E_NOT_SUPPORTED: a test environment is for GPU pages".into())
}

/// Roles and names a WebView page exposes, nested like the GPU projection.
const DOM_TREE_SCRIPT: &str = r#"(() => {
  const roles = { A: "link", BUTTON: "button", TEXTAREA: "textbox", IMG: "img", UL: "list", OL: "list", LI: "listitem", DIALOG: "dialog",
    H1: "heading", H2: "heading", H3: "heading", H4: "heading", H5: "heading", H6: "heading" };
  const inputs = { checkbox: "checkbox", radio: "radio", range: "slider", button: "button", submit: "button" };
  const roleOf = el => el.getAttribute("role") || (el.tagName === "INPUT" ? inputs[el.type] || "textbox" : el.tagName === "A" && !el.hasAttribute("href") ? null : roles[el.tagName]) || null;
  const shown = el => { const s = getComputedStyle(el), r = el.getBoundingClientRect(); return s.display !== "none" && s.visibility !== "hidden" && r.width > 0 && r.height > 0; };
  const walk = (el, depth) => {
    const out = [];
    for (const child of el.children) {
      if (child.getAttribute("aria-hidden") === "true" || !shown(child)) continue;
      const role = roleOf(child), testId = child.getAttribute("data-testid");
      const nested = depth < 64 ? walk(child, depth + 1) : [];
      if (!role && !testId) { out.push(...nested); continue; }
      const r = child.getBoundingClientRect();
      const node = { role: role || "generic", name: (child.getAttribute("aria-label") || child.innerText || child.getAttribute("alt") || "").trim().replace(/\s+/g, " ").slice(0, 256),
        bounds: [r.left, r.top, r.width, r.height] };
      if (testId) node.testId = testId;
      if (child.disabled || child.getAttribute("aria-disabled") === "true") node.disabled = true;
      if (document.activeElement === child) node.focused = true;
      for (const key of ["checked", "pressed", "selected", "expanded", "busy"]) {
        const aria = child.getAttribute("aria-" + key);
        if (aria === "true" || aria === "false") node[key] = aria === "true";
      }
      if (child.type === "checkbox" || child.type === "radio") node.checked = child.checked;
      if (/^H[1-6]$/.test(child.tagName)) node.level = Number(child.tagName[1]);
      if ("value" in child && typeof child.value === "string" && role !== "button") node.value = child.value;
      if (nested.length) node.children = nested;
      out.push(node);
    }
    return out;
  };
  return { nodes: walk(document.body, 0) };
})()"#;

/// Perform a semantic action on the match by name (a swipe row's `aria-actions` control,
/// `increment`, `decrement`, `dismiss`), as assistive tech does; GPU pages only.
pub async fn page_semantic_action(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    selector: &str,
    index: Option<usize>,
    name: &str,
) -> Result<(), String> {
    match gpu::backend(app, page_name)? {
        Some(page) => {
            page.act(
                selector,
                index,
                gpu::GpuAction::Action {
                    name: name.to_owned(),
                },
            )
            .await
        }
        None => Err("E_NOT_SUPPORTED: semantic actions run on GPU pages".into()),
    }
}

/// Double-click the match: GPU pages select the word at its center (text and editors), as a
/// long press does; WebView pages get `dblclick` and the word under its center selected.
/// What a press at page point `point` of a GPU page reaches, checked against `selector`:
/// `{node, inside}`. A WebView page answers `E_NOT_SUPPORTED`; its check is a DOM hit test.
pub async fn page_hit(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    selector: &str,
    index: Option<usize>,
    point: [f64; 2],
) -> Result<Value, String> {
    match gpu::backend(app, page_name)? {
        Some(page) => page.hit(Some(selector), index, point).await,
        None => Err("E_NOT_SUPPORTED: a WebView page has no frame hit test".into()),
    }
}

/// The GPU page's count of accepted pointer inputs, read before a real press.
pub async fn page_input_seq(app: &Arc<LxApp>, page_name: Option<&str>) -> Result<u64, String> {
    match gpu::backend(app, page_name)? {
        Some(page) => page.input_seq().await,
        None => Err("E_NOT_SUPPORTED: a WebView page counts no input".into()),
    }
}

/// Wait for the GPU page's press past `after` to end and its effects to commit.
pub async fn page_settle(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    after: u64,
) -> Result<(), String> {
    match gpu::backend(app, page_name)? {
        Some(page) => page.settle(after).await,
        None => Err("E_NOT_SUPPORTED: a WebView page counts no input".into()),
    }
}

/// [`page_input_seq`] on the feedback layer over `app`'s window.
pub async fn feedback_input_seq(app: &Arc<LxApp>) -> Result<u64, String> {
    feedback(app)?.input_seq().await
}

/// [`page_settle`] on the feedback layer over `app`'s window.
pub async fn feedback_settle(app: &Arc<LxApp>, after: u64) -> Result<(), String> {
    feedback(app)?.settle(after).await
}

/// [`page_hit`] on the feedback layer over `app`'s window.
pub async fn feedback_hit(
    app: &Arc<LxApp>,
    selector: &str,
    index: Option<usize>,
    point: [f64; 2],
) -> Result<Value, String> {
    feedback(app)?.hit(Some(selector), index, point).await
}

pub async fn page_dblclick(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    selector: &str,
    index: Option<usize>,
) -> Result<(), String> {
    if let Some(page) = gpu::backend(app, page_name)? {
        return page.act(selector, index, gpu::GpuAction::DoubleClick).await;
    }
    let script = format!(
        r#"(() => {{
  const el = document.querySelectorAll({selector})[{index}];
  if (!el) return "Element not found: " + {selector};
  const r = el.getBoundingClientRect();
  const x = r.left + r.width / 2, y = r.top + r.height / 2;
  for (const type of ["mousedown", "mouseup", "click", "mousedown", "mouseup", "click", "dblclick"])
    el.dispatchEvent(new MouseEvent(type, {{ bubbles: true, cancelable: true, clientX: x, clientY: y, detail: type === "dblclick" ? 2 : 1 }}));
  const range = document.caretRangeFromPoint ? document.caretRangeFromPoint(x, y) : null;
  if (range) {{
    const selection = getSelection();
    selection.removeAllRanges();
    selection.addRange(range);
    selection.modify("move", "backward", "word");
    selection.modify("extend", "forward", "word");
  }}
  return true;
}})()"#,
        selector = serde_json::to_string(selector).map_err(|e| e.to_string())?,
        index = index.unwrap_or(0),
    );
    match page_eval(app, page_name, &script).await? {
        Value::Bool(true) => Ok(()),
        Value::String(error) => Err(error),
        other => Err(format!("page dblclick: unexpected answer {other}")),
    }
}

/// Take keyboard focus from the match when it holds it, as the DOM's `blur()` does: an editor
/// hears its blur and the keyboard goes. A match without focus is left alone.
pub async fn page_blur(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    selector: &str,
    index: Option<usize>,
) -> Result<(), String> {
    if let Some(page) = gpu::backend(app, page_name)? {
        return page.act(selector, index, gpu::GpuAction::Blur).await;
    }
    let script = format!(
        r#"(() => {{
  const el = document.querySelectorAll({selector})[{index}];
  if (!el) return "Element not found: " + {selector};
  el.blur();
  return true;
}})()"#,
        selector = serde_json::to_string(selector).map_err(|e| e.to_string())?,
        index = index.unwrap_or(0),
    );
    match page_eval(app, page_name, &script).await? {
        Value::Bool(true) => Ok(()),
        Value::String(error) => Err(error),
        other => Err(format!("page blur: unexpected answer {other}")),
    }
}

/// Choose an option of the matching `<select>` by value, else by label, firing its change.
pub async fn page_select_option(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    selector: &str,
    index: Option<usize>,
    value: &str,
) -> Result<(), String> {
    if let Some(page) = gpu::backend(app, page_name)? {
        let value = value.to_owned();
        return page
            .act(selector, index, gpu::GpuAction::SelectOption { value })
            .await;
    }
    let script = format!(
        r#"(() => {{
  const el = document.querySelectorAll({selector})[{index}];
  if (!el) return "Element not found: " + {selector};
  if (el.tagName !== "SELECT") return "Element not interactable: " + {selector} + " is not a select";
  if (el.disabled) return "Element not interactable: " + {selector} + " is not enabled";
  const option = [...el.options].find(o => o.value === {value}) || [...el.options].find(o => o.label === {value});
  if (!option) return "Element not interactable: " + {selector} + " has no option " + {value};
  if (option.disabled) return "option " + {value} + " of " + {selector} + " is disabled";
  el.value = option.value;
  el.dispatchEvent(new Event("input", {{ bubbles: true }}));
  el.dispatchEvent(new Event("change", {{ bubbles: true }}));
  return true;
}})()"#,
        selector = serde_json::to_string(selector).map_err(|e| e.to_string())?,
        index = index.unwrap_or(0),
        value = serde_json::to_string(value).map_err(|e| e.to_string())?,
    );
    match page_eval(app, page_name, &script).await? {
        Value::Bool(true) => Ok(()),
        Value::String(error) => Err(error),
        other => Err(format!("page selectOption: unexpected answer {other}")),
    }
}

/// Scroll the target page WebView by a pixel delta. A GPU page has no one page scroller: reveal
/// an element, or scroll as a person does.
#[cfg_attr(not(feature = "webview"), allow(unused_variables))]
pub async fn page_scroll(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    dx: f64,
    dy: f64,
) -> Result<(), String> {
    if page_is_gpu(app, page_name) {
        return Err(
            "E_NOT_SUPPORTED: page scroll is WebView only. On a GPU page, use \
                    `page scroll-to SELECTOR` or `host gesture swipe` over the scroll region. \
                    In tests, use locator.scrollIntoView(), view.swipe() or view.fling()."
                .into(),
        );
    }
    #[cfg(feature = "webview")]
    let result = resolve_webview(app, page_name)?
        .scroll(dx, dy, lingxia_webview::ScrollOptions)
        .await
        .map_err(|err| err.to_string());
    #[cfg(not(feature = "webview"))]
    let result = no_webview_page(app, page_name);
    result
}

/// Scroll the first element matching `selector` into view.
pub async fn page_scroll_to(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    selector: &str,
) -> Result<(), String> {
    page_scroll_to_index(app, page_name, selector, None).await
}

/// Scroll a match of `selector` (default the first) into view.
#[cfg_attr(not(feature = "webview"), allow(unused_variables))]
pub async fn page_scroll_to_index(
    app: &Arc<LxApp>,
    page_name: Option<&str>,
    selector: &str,
    index: Option<usize>,
) -> Result<(), String> {
    if let Some(page) = gpu::backend(app, page_name)? {
        return gpu_reveal(page.as_ref(), selector, index).await;
    }
    if index.is_some_and(|index| index > 0) {
        return Err(
            "E_NOT_SUPPORTED: page scrollTo: a WebView page reveals only the first match".into(),
        );
    }
    #[cfg(feature = "webview")]
    let result = resolve_webview(app, page_name)?
        .scroll_to(selector, lingxia_webview::ScrollOptions)
        .await
        .map_err(|err| err.to_string());
    #[cfg(not(feature = "webview"))]
    let result = no_webview_page(app, page_name);
    result
}

/// How long a GPU reveal keeps trying on new frames before it fails: an entering dialog's
/// transition, not a count of frames, which pipelined pages present several times faster.
const REVEAL_WAIT: std::time::Duration = std::time::Duration::from_millis(600);

/// The longest a reveal follows a page that keeps presenting frames: a slow device runs one
/// sheet's exit and the next one's entrance well past `REVEAL_WAIT`.
const REVEAL_MOTION_CAP: std::time::Duration = std::time::Duration::from_secs(3);

/// Reveal on a GPU page. A match the newest View just added (an expanded section) can still
/// lie beyond the presented frame's scroll extent; the frames that follow carry it, so a
/// failed reveal waits for the next presented frame and tries again before giving up. The
/// feedback layer reveals the same way: its sheet slides in after it is first matched.
pub async fn gpu_reveal(
    page: &dyn gpu::GpuPageAutomation,
    selector: &str,
    index: Option<usize>,
) -> Result<(), String> {
    let started = std::time::Instant::now();
    let mut attempt = 0;
    let mut moving = true;
    loop {
        match page
            .act(selector, index, gpu::GpuAction::ScrollIntoView)
            .await
        {
            Err(error)
                if error.contains("no scroll brings")
                    && (started.elapsed() < REVEAL_WAIT
                        || (moving && started.elapsed() < REVEAL_MOTION_CAP)) =>
            {
                attempt += 1;
                debug!("page reveal retry {attempt} on the next frame: {error}");
                moving = next_presented_frame(page).await;
            }
            done => return done,
        }
    }
}

/// Wait until the page presents another frame, at most ~100 ms; false when none came.
async fn next_presented_frame(page: &dyn gpu::GpuPageAutomation) -> bool {
    let frames = |value: Value| value["frames"].as_u64();
    let before = page.frame().await.ok().and_then(frames);
    for _ in 0..12 {
        tokio::time::sleep(std::time::Duration::from_millis(8)).await;
        let now = page.frame().await.ok().and_then(frames);
        if before.is_none() || now != before {
            return true;
        }
    }
    false
}

// ===================== DOM query script =====================

/// Build the DOM query IIFE shared by every automation front-end.
///
/// Single-node mode returns the `describe` payload below (`{ exists, index,
/// count, tag, visible, inViewport, enabled, editable, text, value, rect, … }`);
/// `all` mode returns `{ count, items: [...] }`. `visible` means rendered — a
/// non-empty box that is not `display:none` or `visibility:hidden`, at any
/// opacity as in Playwright and on GPU pages — wherever it is scrolled;
/// `inViewport` says whether that box also intersects the viewport; `opacity`
/// is the product of its own and its ancestors'.
pub fn build_query_script(
    selector: &str,
    index: Option<usize>,
    all: bool,
    max_text_chars: Option<usize>,
) -> Result<String, String> {
    build_query_script_within(selector, None, index, all, max_text_chars)
}

pub fn build_query_script_within(
    selector: &str,
    within: Option<&gpu::QueryScope>,
    index: Option<usize>,
    all: bool,
    max_text_chars: Option<usize>,
) -> Result<String, String> {
    let selector_json =
        serde_json::to_string(selector).map_err(|err| format!("invalid selector: {err}"))?;
    let within_json = match within {
        Some(scope) => serde_json::to_string(&serde_json::json!({
            "css": scope.css,
            "index": scope.index,
        }))
        .map_err(|err| format!("invalid within scope: {err}"))?,
        None => "null".to_owned(),
    };
    let index_json =
        serde_json::to_string(&index).map_err(|err| format!("invalid index: {err}"))?;
    let max_text_json = serde_json::to_string(&max_text_chars)
        .map_err(|err| format!("invalid query limit: {err}"))?;
    Ok(format!(
        r#"
(() => {{
  const selector = {selector_json};
  const within = {within_json};
  const requestedIndex = {index_json};
  const all = {all};
  const maxText = {max_text_json};
  const truncate = (value) => {{
    const text = String(value ?? "");
    if (typeof maxText === "number" && maxText >= 0 && text.length > maxText) {{
      return {{ value: text.slice(0, maxText), truncated: true }};
    }}
    return {{ value: text, truncated: false }};
  }};
  if (typeof selector !== "string" || selector.trim() === "") {{
    throw new Error("selector must not be empty");
  }}
  let allNodes;
  try {{
    allNodes = Array.from(document.querySelectorAll(selector));
  }} catch (err) {{
    throw new Error("invalid selector: " + String(err && err.message ? err.message : err));
  }}
  let pairs = allNodes.map((el, i) => [el, i]);
  if (within) {{
    let scopeNodes;
    try {{
      scopeNodes = Array.from(document.querySelectorAll(within.css));
    }} catch (err) {{
      throw new Error("invalid scope selector: " + String(err && err.message ? err.message : err));
    }}
    const scope = scopeNodes[within.index];
    pairs = scope ? pairs.filter(([el]) => el !== scope && scope.contains(el)) : [];
  }}
  const describe = (el, index, count) => {{
    const rect = el.getBoundingClientRect();
    const style = window.getComputedStyle(el);
    const disabled = !!el.disabled || el.getAttribute("aria-disabled") === "true";
    const tag = (el.tagName || "").toLowerCase();
    const inputType = tag === "input" ? String(el.type || "text").toLowerCase() : "";
    const blockedInputTypes = new Set([
      "button", "checkbox", "color", "file", "hidden", "image", "radio",
      "range", "reset", "submit"
    ]);
    const editable = !!el.isContentEditable ||
      (tag === "textarea" && !disabled && !el.readOnly) ||
      (tag === "input" && !disabled && !el.readOnly && !blockedInputTypes.has(inputType));
    const visible = rect.width > 0 &&
      rect.height > 0 &&
      style.visibility !== "hidden" &&
      style.display !== "none";
    let opacity = 1;
    for (let node = el; node && node.nodeType === 1; node = node.parentElement) {{
      opacity *= Number(window.getComputedStyle(node).opacity || "1");
    }}
    const inViewport = visible &&
      rect.bottom > 0 &&
      rect.right > 0 &&
      rect.top < window.innerHeight &&
      rect.left < window.innerWidth;
    const hasValue = "value" in el;
    const text = truncate(String(el.innerText || el.textContent || "").replace(/\s+/g, " ").trim());
    const value = hasValue ? truncate(el.value ?? "") : null;
    // `aria-*` states as the GPU renderer reports them; null where the element has none, "mixed" reads false.
    const aria = (name) => {{
      const state = el.getAttribute(name);
      return state === "true" ? true : state === "false" || state === "mixed" ? false : null;
    }};
    // What `aria-describedby` names, in order, as the GPU renderer reads it; ids resolve in
    // the element's own root first, so a shadow root's ids are its own. No `?.`/`??`: old
    // WebViews run this script too.
    const root = el.getRootNode ? el.getRootNode() : document;
    const description = truncate(String(el.getAttribute("aria-describedby") || "").split(/\s+/)
      .map((id) => id && ((root.getElementById && root.getElementById(id)) || document.getElementById(id)))
      .filter(Boolean)
      .map((node) => String(node.innerText || node.textContent || "").replace(/\s+/g, " ").trim())
      .filter(Boolean)
      .join(" "));
    const checkable = tag === "input" && (inputType === "checkbox" || inputType === "radio");
    const details = tag === "summary" ? el.parentElement : null;
    return {{
      exists: true,
      index,
      count,
      tag,
      type: inputType || null,
      id: el.id || null,
      name: el.getAttribute("name"),
      role: el.getAttribute("role"),
      ariaLabel: el.getAttribute("aria-label"),
      description: description.value || null,
      placeholder: el.getAttribute("placeholder"),
      visible,
      inViewport,
      opacity,
      enabled: !disabled,
      editable,
      focused: document.activeElement === el,
      checked: checkable ? el.checked : aria("aria-checked"),
      pressed: aria("aria-pressed"),
      selected: tag === "option" ? el.selected : aria("aria-selected"),
      expanded: details && details.tagName.toLowerCase() === "details" ? details.open : aria("aria-expanded"),
      busy: aria("aria-busy"),
      text: text.value,
      textTruncated: text.truncated,
      value: value ? value.value : null,
      valueTruncated: value ? value.truncated : false,
      rect: {{
        left: rect.left,
        top: rect.top,
        width: rect.width,
        height: rect.height,
        right: rect.right,
        bottom: rect.bottom,
        centerX: rect.left + (rect.width / 2),
        centerY: rect.top + (rect.height / 2),
        viewportWidth: window.innerWidth,
        viewportHeight: window.innerHeight
      }}
    }};
  }};
  const count = pairs.length;
  if (all) {{
    return {{ count, items: pairs.map(([el, globalIndex]) => describe(el, globalIndex, count)) }};
  }}
  const index = typeof requestedIndex === "number" ? requestedIndex : 0;
  const pair = pairs[index];
  if (!pair) {{
    return {{
      exists: false,
      index,
      count,
      visible: false,
      inViewport: false,
      enabled: false,
      editable: false
    }};
  }}
  return describe(pair[0], pair[1], count);
}})()
"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

    /// A page whose first reveals miss and whose frame counter moves on every read, or never.
    struct Revealing {
        misses: AtomicUsize,
        attempts: AtomicUsize,
        frames: AtomicU64,
        moving: bool,
    }

    impl gpu::GpuPageAutomation for Revealing {
        fn query(
            &self,
            _: &str,
            _: Option<usize>,
            _: bool,
            _: Option<usize>,
        ) -> gpu::GpuFuture<Value> {
            Box::pin(async { Err("unused".to_owned()) })
        }
        fn act(&self, css: &str, _: Option<usize>, _: gpu::GpuAction) -> gpu::GpuFuture<()> {
            self.attempts.fetch_add(1, Ordering::SeqCst);
            let missed = self
                .misses
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                .is_ok();
            let css = css.to_owned();
            Box::pin(async move {
                if missed {
                    Err(format!(
                        "Element not interactable: no scroll brings {css} on screen"
                    ))
                } else {
                    Ok(())
                }
            })
        }
        fn screenshot(&self, _: bool) -> gpu::GpuFuture<Vec<u8>> {
            Box::pin(async { Err("unused".to_owned()) })
        }
        fn frame(&self) -> gpu::GpuFuture<Value> {
            let frames = self
                .frames
                .fetch_add(u64::from(self.moving), Ordering::SeqCst);
            Box::pin(async move { Ok(serde_json::json!({ "frames": frames })) })
        }
    }

    /// A page whose action settles after `pending` polls, or fails.
    struct Acting {
        pending: AtomicUsize,
        fails: bool,
        started: std::sync::Mutex<Vec<(String, Option<Value>)>>,
    }

    impl gpu::GpuPageAutomation for Acting {
        fn query(
            &self,
            _: &str,
            _: Option<usize>,
            _: bool,
            _: Option<usize>,
        ) -> gpu::GpuFuture<Value> {
            Box::pin(async { Err("unused".to_owned()) })
        }
        fn act(&self, _: &str, _: Option<usize>, _: gpu::GpuAction) -> gpu::GpuFuture<()> {
            Box::pin(async { Err("unused".to_owned()) })
        }
        fn screenshot(&self, _: bool) -> gpu::GpuFuture<Vec<u8>> {
            Box::pin(async { Err("unused".to_owned()) })
        }
        fn action(&self, name: &str, args: Option<Value>) -> gpu::GpuFuture<u64> {
            self.started.lock().unwrap().push((name.to_owned(), args));
            Box::pin(async { Ok(7) })
        }
        fn result(&self, call: u64) -> gpu::GpuFuture<Option<Value>> {
            assert_eq!(call, 7);
            let pending = self
                .pending
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                .is_ok();
            let fails = self.fails;
            Box::pin(async move {
                match (pending, fails) {
                    (true, _) => Ok(None),
                    (false, true) => Err("E_QUOTA: over quota".to_owned()),
                    (false, false) => Ok(Some(serde_json::json!({ "count": 2 }))),
                }
            })
        }
    }

    fn acting(pending: usize, fails: bool) -> Acting {
        Acting {
            pending: AtomicUsize::new(pending),
            fails,
            started: Default::default(),
        }
    }

    fn deadline(ms: u64) -> std::time::Instant {
        std::time::Instant::now() + Duration::from_millis(ms)
    }

    #[tokio::test]
    async fn a_gpu_action_starts_once_and_answers_its_settled_value() {
        let page = acting(3, false);
        let args = Some(serde_json::json!({ "title": "milk" }));
        let value = gpu_action(&page, "addTodo", args.clone(), deadline(5_000)).await;
        assert_eq!(value, Ok(serde_json::json!({ "count": 2 })));
        assert_eq!(
            *page.started.lock().unwrap(),
            vec![("addTodo".to_owned(), args)]
        );
        assert_eq!(page.pending.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_gpu_action_keeps_its_failure_and_times_out_while_pending() {
        let failed = gpu_action(&acting(0, true), "save", None, deadline(5_000)).await;
        assert_eq!(failed, Err("E_QUOTA: over quota".to_owned()));
        let pending = gpu_action(&acting(usize::MAX, false), "save", None, deadline(40)).await;
        assert!(
            pending
                .unwrap_err()
                .starts_with("E_TIMEOUT: page action 'save'")
        );
    }

    fn page(misses: usize) -> Revealing {
        Revealing {
            misses: AtomicUsize::new(misses),
            attempts: AtomicUsize::new(0),
            frames: AtomicU64::new(0),
            moving: true,
        }
    }

    /// A page that answers every query as `answer` says.
    struct Answering(Result<Value, String>);

    impl gpu::GpuPageAutomation for Answering {
        fn query(
            &self,
            _: &str,
            _: Option<usize>,
            _: bool,
            _: Option<usize>,
        ) -> gpu::GpuFuture<Value> {
            let answer = self.0.clone();
            Box::pin(async move { answer })
        }
        fn act(&self, _: &str, _: Option<usize>, _: gpu::GpuAction) -> gpu::GpuFuture<()> {
            Box::pin(async { Err("unused".to_owned()) })
        }
        fn screenshot(&self, _: bool) -> gpu::GpuFuture<Vec<u8>> {
            Box::pin(async { Err("unused".to_owned()) })
        }
    }

    #[tokio::test]
    async fn only_a_page_whose_first_render_failed_ends_the_ready_wait_early() {
        let failure =
            "E_PAGE_FAILED: the page failed before its first frame: VIEW_KEY: duplicate sibling";
        for (id, answer, expected) in [
            (
                "ready-failed",
                Err(failure.to_owned()),
                Some(failure.to_owned()),
            ),
            (
                "ready-loading",
                Err("E_PAGE_NOT_READY: no presented frame".to_owned()),
                None,
            ),
            (
                "ready-drawn",
                Ok(serde_json::json!({ "exists": false })),
                None,
            ),
        ] {
            let page: Arc<dyn gpu::GpuPageAutomation> = Arc::new(Answering(answer));
            gpu::register(id, Arc::downgrade(&page));
            assert_eq!(gpu::first_frame_failure(id).await, expected, "{id}");
        }
        assert_eq!(gpu::first_frame_failure("ready-not-a-gpu-page").await, None);
    }

    #[tokio::test]
    async fn a_reveal_missed_right_after_an_expansion_succeeds_on_a_following_frame() {
        let page = page(2);
        assert_eq!(gpu_reveal(&page, "[data-testid=row]", None).await, Ok(()));
        assert_eq!(page.attempts.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn a_reveal_on_a_still_page_fails_once_its_wait_is_over() {
        let page = Revealing {
            moving: false,
            ..page(usize::MAX)
        };
        let started = std::time::Instant::now();
        let error = gpu_reveal(&page, "[data-testid=row]", None)
            .await
            .unwrap_err();
        assert!(error.contains("no scroll brings"));
        let waited = started.elapsed();
        assert!(waited >= REVEAL_WAIT && waited < REVEAL_MOTION_CAP);
        assert!(page.attempts.load(Ordering::SeqCst) > 1);
    }

    #[tokio::test]
    async fn a_reveal_follows_a_moving_page_up_to_its_cap() {
        let page = page(usize::MAX);
        let started = std::time::Instant::now();
        let error = gpu_reveal(&page, "[data-testid=row]", None)
            .await
            .unwrap_err();
        assert!(error.contains("no scroll brings"));
        assert!(started.elapsed() >= REVEAL_MOTION_CAP);
    }

    #[test]
    fn current_falls_back_to_the_home_app_while_no_app_is_in_front() {
        assert_eq!(
            current_or_home("front".into(), Some("home")),
            Ok("front".into())
        );
        assert_eq!(
            current_or_home(String::new(), Some("home")),
            Ok("home".into())
        );
        assert_eq!(
            current_or_home(String::new(), None),
            Err("no current lxapp".to_string())
        );
    }

    #[test]
    fn query_visibility_is_rendered_and_viewport_is_separate() {
        let script = build_query_script("[data-testid=x]", None, true, None).unwrap();
        let visible = script
            .split("const visible =")
            .nth(1)
            .and_then(|rest| rest.split(';').next())
            .expect("visible expression");
        assert!(visible.contains("display"), "{visible}");
        assert!(
            !visible.contains("opacity"),
            "a transparent element stays visible, as on GPU pages: {visible}"
        );
        assert!(
            script.contains("      opacity,\n"),
            "opacity is its own read"
        );
        assert!(
            !visible.contains("innerHeight") && !visible.contains("innerWidth"),
            "rendered-ness must not depend on the viewport: {visible}"
        );
        let in_viewport = script
            .split("const inViewport =")
            .nth(1)
            .and_then(|rest| rest.split(';').next())
            .expect("inViewport expression");
        assert!(in_viewport.starts_with(" visible &&"), "{in_viewport}");
        assert!(in_viewport.contains("window.innerHeight"), "{in_viewport}");
        assert!(script.contains("      inViewport,\n"));
        assert!(script.contains("inViewport: false"));
        assert!(!script.contains("in_viewport"), "the field is camelCase");
    }

    #[test]
    fn query_text_is_whitespace_normalised() {
        // WebKit's innerText of a flex row ends in "\n": matchers must see
        // the words, not the engine's layout-dependent line breaks.
        let script = build_query_script("[data-testid=x]", None, true, None).unwrap();
        assert!(
            script.contains(r#".replace(/\s+/g, " ").trim())"#),
            "text must collapse whitespace and trim"
        );
    }

    fn runtime_page(
        instance_id: &str,
        path: &str,
        current: bool,
        stack_index: Option<usize>,
    ) -> crate::PageInstanceRuntimeInfo {
        crate::PageInstanceRuntimeInfo {
            instance_id: instance_id.to_string(),
            name: None,
            path: path.to_string(),
            query: Value::Null,
            owner: crate::PageOwner::Host,
            presentation: crate::PresentationKind::Window,
            lifecycle: if current { "visible" } else { "hidden" }.to_string(),
            stack_index,
            current,
            state: crate::PageAutomationState {
                webview_attached: true,
                webview_ready: true,
                webview_error: None,
                bridge_ready: true,
                render_state: "finished",
                lifecycle: if current { "onShow" } else { "onHide" },
                ready: true,
                query: Value::Null,
            },
        }
    }

    #[test]
    fn active_page_resolution_ignores_stale_same_path_instances() {
        let pages = vec![
            runtime_page("disposed", "pages/device/index.tsx", false, None),
            runtime_page(
                "current",
                "pages/device/index.tsx?type=screen",
                true,
                Some(0),
            ),
        ];

        let selected = active_runtime_page_by_path(&pages, "pages/device/index.tsx").unwrap();

        assert_eq!(selected.instance_id, "current");
    }

    #[test]
    fn active_page_resolution_prefers_topmost_stack_instance() {
        let pages = vec![
            runtime_page("lower", "pages/device/index.tsx", false, Some(1)),
            runtime_page("upper", "pages/device/index.tsx", false, Some(3)),
        ];

        let selected = active_runtime_page_by_path(&pages, "pages/device/index.tsx").unwrap();

        assert_eq!(selected.instance_id, "upper");
    }

    /// An isolated surface instance: page-owned, off the nav stack, never
    /// "current" — what `lx.nav.go({ page }, { placement: 'window' })` leaves
    /// behind.
    fn surface_runtime_page(
        instance_id: &str,
        path: &str,
        lifecycle: &str,
    ) -> crate::PageInstanceRuntimeInfo {
        let mut page = runtime_page(instance_id, path, false, None);
        page.owner = crate::PageOwner::Page(crate::PageInstanceId::new());
        page.lifecycle = lifecycle.to_string();
        page
    }

    #[test]
    fn active_page_resolution_finds_an_off_stack_window_instance() {
        let pages = vec![surface_runtime_page(
            "window-surface",
            "pages/surface/index.tsx",
            "visible",
        )];

        let selected = active_runtime_page_by_path(&pages, "pages/surface/index.tsx").unwrap();

        assert_eq!(selected.instance_id, "window-surface");
    }

    #[test]
    fn active_page_resolution_prefers_the_visible_window_instance() {
        let pages = vec![
            surface_runtime_page("mounted-window", "pages/surface/index.tsx", "mounted"),
            surface_runtime_page("visible-window", "pages/surface/index.tsx", "visible"),
        ];

        let selected = active_runtime_page_by_path(&pages, "pages/surface/index.tsx").unwrap();

        assert_eq!(selected.instance_id, "visible-window");
    }

    #[test]
    fn active_page_resolution_finds_a_shown_browser_start_page_but_not_a_parked_one() {
        let start = |lifecycle: &str| {
            let mut page = runtime_page("start", "pages/start/index.tsx", false, None);
            page.owner = crate::PageOwner::Scene(crate::SceneId(
                crate::lxapp::BROWSER_START_SCENE.to_string(),
            ));
            page.lifecycle = lifecycle.to_string();
            page
        };

        let shown = vec![start("visible")];
        let selected = active_runtime_page_by_path(&shown, "pages/start/index.tsx").unwrap();
        assert_eq!(selected.instance_id, "start");
        assert!(active_runtime_page_by_path(&[start("hidden")], "pages/start/index.tsx").is_none());
    }

    #[test]
    fn active_page_resolution_skips_off_stack_instances_that_cannot_be_driven() {
        let pages = vec![
            // Closed surface: still recorded, no longer presentable.
            surface_runtime_page("disposed-window", "pages/surface/index.tsx", "disposed"),
            // Hidden float: alive, but not the active page at this path.
            surface_runtime_page("hidden-window", "pages/surface/index.tsx", "hidden"),
            // Off-stack main instance, e.g. mid navigation reset.
            runtime_page("host-owned", "pages/surface/index.tsx", false, None),
        ];

        assert!(active_runtime_page_by_path(&pages, "pages/surface/index.tsx").is_none());
    }
}
