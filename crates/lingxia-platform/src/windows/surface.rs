use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use lingxia_surface::{Edge, LayoutPresentationPlan, SurfaceInteraction};
use lingxia_webview::WebTag;
use lingxia_webview::platform::windows::{WindowsWebViewHandler, find_webview_handler};
use lingxia_webview::runtime as webview_runtime;
use lingxia_windows_contract::{
    ASIDE_PANEL_ID, WindowsAsidePanelEvent, WindowsAsidePanelTab, WindowsNavAnimation,
    WindowsPanelPosition, active_host_window_is_device_framed,
    configure_webview_surface_interaction, focus_active_main_webview, focus_webview_content,
    hide_host_panel, hide_webview_window, navigate_webview_window,
    present_webview_as_overlay_anchored, present_webview_in_active_group, refresh_aside_panel,
    release_webview_panel, set_aside_panel_tabs, set_webview_close_handler,
    set_windows_aside_panel_event_handler, show_webview_as_adaptive_panel,
    show_webview_as_overlay_panel, show_webview_as_panel, show_webview_window,
    show_webview_window_with_chrome,
};

use super::request_windows_app_exit;
use crate::traits::app_runtime::{AnimationType, LxAppOpenMode};
use crate::traits::ui::{
    ManagedSurfaceFuture, ManagedSurfaceProvider, ManagedSurfaceProviderDestroyRequest,
    ManagedSurfaceProviderRequest, SurfaceContent, SurfaceKind, SurfaceRequest, SurfaceRole,
    WindowChrome,
};
use lingxia_error::Error;

/// Waits until the page named by a webtag has its WebView ready, then calls
/// the callback once with whether it is (false: failed or gone). May call it
/// inline when it is ready already. Installed by the SDK, which owns the
/// runtime; without one the callback runs at once.
pub type PageWebViewAwaiter = Arc<dyn Fn(WebTag, Box<dyn FnOnce(bool) + Send>) + Send + Sync>;
static PAGE_WEBVIEW_AWAITER: Mutex<Option<PageWebViewAwaiter>> = Mutex::new(None);

pub fn set_windows_page_webview_awaiter(awaiter: PageWebViewAwaiter) {
    if let Ok(mut slot) = PAGE_WEBVIEW_AWAITER.lock() {
        *slot = Some(awaiter);
    }
}

fn await_page_webview(webtag: WebTag, done: Box<dyn FnOnce(bool) + Send>) {
    let awaiter = PAGE_WEBVIEW_AWAITER
        .lock()
        .ok()
        .and_then(|slot| slot.clone());
    match awaiter {
        Some(awaiter) => awaiter(webtag, done),
        None => done(true),
    }
}

static WINDOWS_SHOW_SEQUENCE: AtomicU64 = AtomicU64::new(1);
static WINDOWS_SHOW_REQUESTS: LazyLock<Mutex<HashMap<String, u64>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone)]
struct RuntimeLxappAside {
    webtag: WebTag,
    title: String,
}

/// Panel-mode lxapps are created by the lxapp runtime rather than
/// `SurfacePresenter::present_surface`, so retain the webtag here and let the
/// window-global slot plan decide which child is attached to the shared dock.
static RUNTIME_LXAPP_ASIDES: LazyLock<Mutex<HashMap<String, RuntimeLxappAside>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
#[derive(Default)]
struct LayoutPlanQueue {
    last: Option<LayoutPresentationPlan>,
    applying: bool,
    pending: Option<LayoutPresentationPlan>,
}

static LAYOUT_PLAN_QUEUE: LazyLock<Mutex<LayoutPlanQueue>> =
    LazyLock::new(|| Mutex::new(LayoutPlanQueue::default()));

pub type LayoutPlanHandler = Arc<dyn Fn(&LayoutPresentationPlan) + Send + Sync>;
static LAYOUT_PLAN_HANDLER: Mutex<Option<LayoutPlanHandler>> = Mutex::new(None);
pub type ManagedAsideEventHandler = Arc<dyn Fn(WindowsAsidePanelEvent) + Send + Sync>;
static MANAGED_ASIDE_EVENT_HANDLER: Mutex<Option<ManagedAsideEventHandler>> = Mutex::new(None);

/// Install the Windows shell consumer for host-managed panels. The platform
/// surface layer still reconciles page/webview surfaces itself; the SDK handler
/// consumes the same slot plan for declared lxapp/native panels.
pub fn set_windows_layout_plan_handler(handler: LayoutPlanHandler) {
    if let Ok(mut slot) = LAYOUT_PLAN_HANDLER.lock() {
        *slot = Some(handler);
    }
}

pub fn set_windows_managed_aside_event_handler(handler: ManagedAsideEventHandler) {
    if let Ok(mut slot) = MANAGED_ASIDE_EVENT_HANDLER.lock() {
        *slot = Some(handler);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowsCloseAction {
    ExitApp,
    HideWindow,
}

pub(super) fn show_webtag_window(
    webtag: WebTag,
    host_title: String,
    surface_title: String,
    activate: bool,
    open_mode: LxAppOpenMode,
    panel_id: String,
) {
    if open_mode == LxAppOpenMode::Panel {
        remember_runtime_lxapp_aside(&panel_id, webtag.clone(), surface_title.clone());
    }
    let request_key = show_request_key(&webtag, open_mode, &panel_id);
    let request_id = remember_show_request(&request_key);
    let tag = webtag.clone();
    await_page_webview(
        webtag,
        Box::new(move |_ready| {
            if !show_request_is_current(&request_key, request_id) {
                return;
            }
            // Not every webtag is a page instance the runtime can await
            // (a panel's surface, for one), so the handler decides.
            let Some(handler) = find_webview_handler(&tag) else {
                log::error!("No Windows WebView for {}", tag.key());
                return;
            };
            install_close_handler(&tag, close_action_for_mode(open_mode));
            show_webview_handler_for_mode(
                handler,
                &host_title,
                &surface_title,
                activate,
                open_mode,
                &panel_id,
            );
        }),
    );
}

pub(super) fn navigate_webtag_window(webtag: WebTag, title: String, animation: AnimationType) {
    // An lxapp presented as an aside keeps its page stack in that aside: the
    // destination replaces the aside's page instead of taking the main.
    let retargeted = RUNTIME_LXAPP_ASIDES
        .lock()
        .ok()
        .and_then(|mut entries| retarget_runtime_lxapp_aside(&mut entries, &webtag));
    if let Some(retargeted) = retargeted {
        navigate_runtime_lxapp_aside(retargeted, webtag, title);
        return;
    }
    let animation = nav_animation(animation);
    let request_key = show_request_key(&webtag, LxAppOpenMode::Normal, "");
    let request_id = remember_show_request(&request_key);
    let tag = webtag.clone();
    await_page_webview(
        webtag,
        Box::new(move |_ready| {
            if !show_request_is_current(&request_key, request_id) {
                return;
            }
            let Some(handler) = find_webview_handler(&tag) else {
                log::error!("No Windows WebView for navigation to {}", tag.key());
                return;
            };
            show_webview_handler_navigate(handler, &title, animation);
        }),
    );
}

/// A runtime lxapp aside whose page was switched by a navigation.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RetargetedLxappAside {
    panel_id: String,
    previous: WebTag,
    title: String,
}

/// The page WebView of the runtime aside hosting `webtag`'s lxapp session,
/// `None` when that session is not presented as an aside.
fn runtime_lxapp_aside_hosting(
    entries: &HashMap<String, RuntimeLxappAside>,
    webtag: &WebTag,
) -> Option<WebTag> {
    let appid = webtag.extract_appid();
    let session_id = webtag.session_id();
    entries
        .values()
        .find(|entry| {
            entry.webtag.extract_appid() == appid && entry.webtag.session_id() == session_id
        })
        .map(|entry| entry.webtag.clone())
}

/// Point the runtime aside hosting `webtag`'s lxapp session at `webtag`.
/// `None` when that session is not presented as an aside.
fn retarget_runtime_lxapp_aside(
    entries: &mut HashMap<String, RuntimeLxappAside>,
    webtag: &WebTag,
) -> Option<RetargetedLxappAside> {
    let appid = webtag.extract_appid();
    let session_id = webtag.session_id();
    let (panel_id, entry) = entries.iter_mut().find(|(_, entry)| {
        entry.webtag.extract_appid() == appid && entry.webtag.session_id() == session_id
    })?;
    let previous = std::mem::replace(&mut entry.webtag, webtag.clone());
    Some(RetargetedLxappAside {
        panel_id: panel_id.clone(),
        previous,
        title: entry.title.clone(),
    })
}

/// Present the aside's new page through the lxapp aside slot, then hide the
/// page it replaced (no longer an aside child, so the slot sync would not).
fn navigate_runtime_lxapp_aside(
    retargeted: RetargetedLxappAside,
    webtag: WebTag,
    host_title: String,
) {
    let RetargetedLxappAside {
        panel_id,
        previous,
        title,
    } = retargeted;
    let request_key = show_request_key(&webtag, LxAppOpenMode::Panel, &panel_id);
    let request_id = remember_show_request(&request_key);
    let tag = webtag.clone();
    await_page_webview(
        webtag,
        Box::new(move |_ready| {
            if !show_request_is_current(&request_key, request_id) {
                return;
            }
            let Some(handler) = find_webview_handler(&tag) else {
                log::error!("No Windows WebView for aside navigation to {}", tag.key());
                return;
            };
            install_close_handler(&tag, close_action_for_mode(LxAppOpenMode::Panel));
            show_webview_handler_for_mode(
                handler,
                &host_title,
                &title,
                false,
                LxAppOpenMode::Panel,
                &panel_id,
            );
            if previous != tag {
                let _ = hide_webview_window(&previous);
            }
        }),
    );
}

fn nav_animation(animation: AnimationType) -> WindowsNavAnimation {
    match animation {
        AnimationType::Forward => WindowsNavAnimation::Forward,
        AnimationType::Backward => WindowsNavAnimation::Backward,
        AnimationType::None => WindowsNavAnimation::None,
    }
}

pub(super) fn hide_lxapp_window(appid: &str, session_id: u64) {
    // Invalidate any pending show request first so a waiting request
    // cannot re-show the window after this hide.
    invalidate_show_request(&format!("main:{appid}#{session_id}"));
    let removed_panel_ids = RUNTIME_LXAPP_ASIDES
        .lock()
        .ok()
        .map(|mut entries| {
            let ids = entries
                .iter()
                .filter(|(_, entry)| {
                    entry.webtag.extract_appid() == appid
                        && entry.webtag.session_id() == Some(session_id)
                })
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>();
            for id in &ids {
                entries.remove(id);
            }
            ids
        })
        .unwrap_or_default();
    for panel_id in removed_panel_ids {
        invalidate_show_request(&format!("panel:{panel_id}"));
    }
    for webtag in lingxia_webview::platform::windows::list_content_webtags() {
        if webtag.extract_appid() == appid && webtag.session_id() == Some(session_id) {
            let _ = hide_webview_window(&webtag);
        }
    }
}

fn show_webview_handler_for_mode(
    handler: WindowsWebViewHandler,
    host_title: &str,
    surface_title: &str,
    activate: bool,
    open_mode: LxAppOpenMode,
    panel_id: &str,
) {
    let result = match open_mode {
        LxAppOpenMode::Panel => {
            if sync_runtime_lxapp_asides_from_last_plan(panel_id) {
                Ok(())
            } else if LAYOUT_PLAN_QUEUE
                .lock()
                .map(|queue| queue.last.is_some())
                .unwrap_or(false)
            {
                // The adaptive host publishes the graph immediately after the
                // lxapp open returns. Keep the new controller hidden until
                // that commit assigns it to the stable lxapp slot.
                Ok(())
            } else {
                // Hosts without an adaptive shell plan retain the legacy
                // single-panel presentation.
                show_webview_as_panel(&handler.webtag(), surface_title, panel_id)
            }
        }
        LxAppOpenMode::Normal if active_host_window_is_device_framed() => {
            present_webview_in_active_group(&handler.webtag())
        }
        LxAppOpenMode::Normal => show_webview_window(&handler.webtag(), host_title, activate),
        LxAppOpenMode::Sheet => Err(lingxia_webview::WebViewError::Unsupported(
            "presentation: 'sheet'".to_string(),
        )),
    };
    if let Err(err) = result {
        log::warn!(
            "Failed to show Windows WebView window {}: {}",
            handler.webtag().key(),
            err
        );
    }
}

/// Stop hosting the lxapp aside `panel_id` without hiding its page, which is
/// becoming a main. Later navigations of that lxapp then go to the main.
/// Returns the page webtag and tab title, for `restore_windows_lxapp_aside`.
pub fn release_windows_lxapp_aside(panel_id: &str) -> Option<(WebTag, String)> {
    let entry = RUNTIME_LXAPP_ASIDES.lock().ok()?.remove(panel_id)?;
    invalidate_show_request(&format!("panel:{panel_id}"));
    release_webview_panel(&entry.webtag);
    Some((entry.webtag, entry.title))
}

/// Start hosting a live lxapp main's current page as the runtime aside
/// `panel_id` (its app id), ahead of the core demotion: the next plan sync
/// then docks that page in the lxapp slot. `release_windows_lxapp_aside`
/// undoes it when the demotion is refused.
pub fn adopt_windows_lxapp_main_as_aside(panel_id: &str, webtag: WebTag, title: String) {
    remember_runtime_lxapp_aside(panel_id, webtag, title);
}

/// Undo `release_windows_lxapp_aside` when the promotion was refused.
pub fn restore_windows_lxapp_aside(panel_id: &str, webtag: WebTag, title: String) {
    remember_runtime_lxapp_aside(panel_id, webtag, title);
    let _ = sync_runtime_lxapp_asides_from_last_plan(panel_id);
}

fn remember_runtime_lxapp_aside(panel_id: &str, webtag: WebTag, title: String) {
    if panel_id.trim().is_empty() {
        return;
    }
    if let Ok(mut entries) = RUNTIME_LXAPP_ASIDES.lock() {
        entries.insert(panel_id.to_string(), RuntimeLxappAside { webtag, title });
    }
}

fn sync_runtime_lxapp_asides_from_last_plan(panel_id: &str) -> bool {
    let plan = LAYOUT_PLAN_QUEUE
        .lock()
        .ok()
        .and_then(|queue| queue.last.clone());
    plan.as_ref().is_some_and(|plan| {
        plan.aside_slots.iter().any(|slot| {
            slot.kind == lingxia_surface::SlotKind::Panel
                && slot.children.iter().any(|child| child == panel_id)
        }) && sync_runtime_lxapp_asides(plan)
    })
}

fn show_webview_handler_navigate(
    handler: WindowsWebViewHandler,
    title: &str,
    animation: WindowsNavAnimation,
) {
    let webtag = handler.webtag();
    if let Err(err) = navigate_webview_window(&webtag, title, false, animation) {
        log::warn!(
            "Failed to navigate Windows WebView window {}: {}",
            webtag.key(),
            err
        );
    }
}

fn show_request_key(webtag: &WebTag, open_mode: LxAppOpenMode, panel_id: &str) -> String {
    match open_mode {
        LxAppOpenMode::Normal => {
            format!(
                "main:{}#{}",
                webtag.extract_appid(),
                webtag
                    .session_id()
                    .map(|session| session.to_string())
                    .unwrap_or_else(|| "0".to_string())
            )
        }
        LxAppOpenMode::Panel => format!("panel:{panel_id}"),
        LxAppOpenMode::Sheet => format!("sheet:{}", webtag.extract_appid()),
    }
}

fn remember_show_request(key: &str) -> u64 {
    let request_id = WINDOWS_SHOW_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut requests) = WINDOWS_SHOW_REQUESTS.lock() {
        requests.insert(key.to_string(), request_id);
    }
    request_id
}

fn show_request_is_current(key: &str, request_id: u64) -> bool {
    WINDOWS_SHOW_REQUESTS
        .lock()
        .ok()
        .and_then(|requests| requests.get(key).copied())
        == Some(request_id)
}

fn invalidate_show_request(key: &str) {
    if let Ok(mut requests) = WINDOWS_SHOW_REQUESTS.lock() {
        requests.remove(key);
    }
}

fn close_action_for_mode(open_mode: LxAppOpenMode) -> WindowsCloseAction {
    match open_mode {
        LxAppOpenMode::Normal => WindowsCloseAction::ExitApp,
        LxAppOpenMode::Panel | LxAppOpenMode::Sheet => WindowsCloseAction::HideWindow,
    }
}

fn install_close_handler(webtag: &WebTag, action: WindowsCloseAction) {
    let webtag_for_close = webtag.clone();
    set_webview_close_handler(
        webtag,
        Arc::new(move || match action {
            WindowsCloseAction::ExitApp => request_windows_app_exit(),
            WindowsCloseAction::HideWindow => {
                let _ = hide_webview_window(&webtag_for_close);
            }
        }),
    );
}

// === surfaces (SurfacePresenter) ===
//
// A surface's content webview is created by lxapp (a page instance); the
// presenter shows it as a desktop window and reports closes back to the logic
// layer. The platform layer cannot depend on lingxia-logic, so the close
// notification is delivered through a callback the `lingxia` facade registers
// through the same inversion the apple/android/harmony FFI layers use to call
// `lingxia_logic::notify_surface_closed`.

type SurfaceClosedHandler = Arc<dyn Fn(&str, &str) + Send + Sync>;
static SURFACE_CLOSED_HANDLER: Mutex<Option<SurfaceClosedHandler>> = Mutex::new(None);

/// Registers the callback invoked when a surface closes (user-initiated window
/// close or programmatic). The `lingxia` facade wires this to
/// `lingxia_logic::notify_surface_closed` so the JS `onClose` event fires.
pub fn set_windows_surface_closed_handler(handler: SurfaceClosedHandler) {
    if let Ok(mut slot) = SURFACE_CLOSED_HANDLER.lock() {
        *slot = Some(handler);
    }
}

fn notify_surface_closed(id: &str, reason: &str) {
    let handler = SURFACE_CLOSED_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone());
    if let Some(handler) = handler {
        handler(id, reason);
    }
}

/// Reports a surface page-instance's visibility to the logic layer. The
/// callback returns whether the page instance accepted the transition; Windows
/// may present the WebView before lxapp has marked the page instance mounted.
type PageVisibilityHandler = Arc<dyn Fn(&str, bool) -> bool + Send + Sync>;
static PAGE_VISIBILITY_HANDLER: Mutex<Option<PageVisibilityHandler>> = Mutex::new(None);

pub fn set_windows_page_visibility_handler(handler: PageVisibilityHandler) {
    if let Ok(mut slot) = PAGE_VISIBILITY_HANDLER.lock() {
        *slot = Some(handler);
    }
}

fn notify_page_visibility(page_instance_id: &str, visible: bool) -> bool {
    let handler = PAGE_VISIBILITY_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone());
    if let Some(handler) = handler {
        return handler(page_instance_id, visible);
    }
    false
}

fn notify_page_visibility_when_ready(page_instance_id: String, visible: bool) {
    if notify_page_visibility(&page_instance_id, visible) {
        return;
    }

    let _ = thread::Builder::new()
        .name(format!("lingxia-surface-visible-{page_instance_id}"))
        .spawn(move || {
            for _ in 0..100 {
                thread::sleep(Duration::from_millis(50));
                if notify_page_visibility(&page_instance_id, visible) {
                    return;
                }
            }
        });
}

/// Disposes a surface's content page instance in the logic layer. Disposing
/// detaches and destroys the page's webview. Closing a window/overlay through
/// plain `destroy_webview` cannot, because the page instance still holds a
/// webview reference) and fires onClose. The `lingxia` facade wires this to
/// `lxapp::dispose_page_instance_by_id`.
type SurfaceDisposeHandler = Arc<dyn Fn(&str, &str) + Send + Sync>;
static SURFACE_DISPOSE_HANDLER: Mutex<Option<SurfaceDisposeHandler>> = Mutex::new(None);

pub fn set_windows_surface_dispose_handler(handler: SurfaceDisposeHandler) {
    if let Ok(mut slot) = SURFACE_DISPOSE_HANDLER.lock() {
        *slot = Some(handler);
    }
}

fn dispose_surface_page(page_instance_id: &str, reason: &str) {
    let handler = SURFACE_DISPOSE_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone());
    if let Some(handler) = handler {
        handler(page_instance_id, reason);
    }
}

type ManagedSurfaceVisibleHandler = Arc<
    dyn Fn(&str, bool, &str, &str, crate::traits::ui::ManagedSurfaceCompletion) -> bool
        + Send
        + Sync,
>;
static MANAGED_SURFACE_VISIBLE_HANDLER: Mutex<Option<ManagedSurfaceVisibleHandler>> =
    Mutex::new(None);

pub fn set_windows_managed_surface_visible_handler(handler: ManagedSurfaceVisibleHandler) {
    if let Ok(mut slot) = MANAGED_SURFACE_VISIBLE_HANDLER.lock() {
        *slot = Some(handler);
    }
}

type ManagedSurfaceCloseHandler = Arc<dyn Fn(&str, &str, &str) -> bool + Send + Sync>;
static MANAGED_SURFACE_CLOSE_HANDLER: Mutex<Option<ManagedSurfaceCloseHandler>> = Mutex::new(None);

pub fn set_windows_managed_surface_close_handler(handler: ManagedSurfaceCloseHandler) {
    if let Ok(mut slot) = MANAGED_SURFACE_CLOSE_HANDLER.lock() {
        *slot = Some(handler);
    }
}

pub(super) fn close_managed_surface(
    id: &str,
    provider: &ManagedSurfaceProvider,
    role: Option<SurfaceRole>,
) -> Result<(), Error> {
    let handler = MANAGED_SURFACE_CLOSE_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .ok_or_else(|| {
            Error::not_supported(
                "managed surface close is not supported on this Windows host".to_string(),
            )
        })?;
    let capability = match provider {
        ManagedSurfaceProvider::Declared => "",
        ManagedSurfaceProvider::Native { capability, .. } => capability,
    };
    if handler(id, capability, role.map_or("", SurfaceRole::as_str)) {
        Ok(())
    } else {
        Err(Error::not_found(format!("unknown managed surface: {id}")))
    }
}

type ManagedNativeSurfaceOpenHandler = Arc<
    dyn Fn(
            &str,
            &str,
            Option<&str>,
            &str,
            &str,
            crate::traits::ui::ManagedSurfaceCompletion,
        ) -> bool
        + Send
        + Sync,
>;
static MANAGED_NATIVE_SURFACE_OPEN_HANDLER: Mutex<Option<ManagedNativeSurfaceOpenHandler>> =
    Mutex::new(None);

pub fn set_windows_managed_native_surface_open_handler(handler: ManagedNativeSurfaceOpenHandler) {
    if let Ok(mut slot) = MANAGED_NATIVE_SURFACE_OPEN_HANDLER.lock() {
        *slot = Some(handler);
    }
}

pub(super) fn open_managed_native_surface(
    surface_id: &str,
    capability: &str,
    instance_key: Option<&str>,
    role: SurfaceRole,
    edge: Option<&str>,
    completion: crate::traits::ui::ManagedSurfaceCompletion,
) -> Result<(), Error> {
    let handler = MANAGED_NATIVE_SURFACE_OPEN_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .ok_or_else(|| {
            Error::not_supported(
                "managed native surfaces are not supported on this Windows host".to_string(),
            )
        })?;
    if handler(
        surface_id,
        capability,
        instance_key,
        role.as_str(),
        edge.unwrap_or_default(),
        completion,
    ) {
        Ok(())
    } else {
        Err(Error::not_found(format!(
            "unsupported managed native surface: {capability}"
        )))
    }
}

pub(super) fn set_managed_surface_visible(
    id: &str,
    visible: bool,
    role: Option<SurfaceRole>,
    edge: Option<&str>,
    completion: crate::traits::ui::ManagedSurfaceCompletion,
) -> Result<(), Error> {
    let handler = MANAGED_SURFACE_VISIBLE_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .ok_or_else(|| {
            Error::not_supported(
                "managed surfaces are not supported on this Windows host".to_string(),
            )
        })?;
    if handler(
        id,
        visible,
        role.map_or("", SurfaceRole::as_str),
        edge.unwrap_or_default(),
        completion,
    ) {
        Ok(())
    } else {
        Err(Error::not_found(format!("unknown managed surface: {id}")))
    }
}

pub(super) fn ensure_managed_surface_provider(
    request: ManagedSurfaceProviderRequest,
) -> ManagedSurfaceFuture {
    Box::pin(async move {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        let completion = Box::new(move |result| {
            let _ = sender.send(result);
        });
        match request.provider {
            ManagedSurfaceProvider::Declared => set_managed_surface_visible(
                &request.surface_id,
                true,
                request.role,
                request.edge.as_deref(),
                completion,
            )?,
            ManagedSurfaceProvider::Native {
                capability,
                instance_key,
            } => open_managed_native_surface(
                &request.surface_id,
                &capability,
                instance_key.as_deref(),
                request.role.unwrap_or_default(),
                request.edge.as_deref(),
                completion,
            )?,
        }
        receiver.await.map_err(|_| {
            Error::internal("managed surface provider completion dropped".to_string())
        })?
    })
}

pub(super) fn destroy_managed_surface_provider(
    request: ManagedSurfaceProviderDestroyRequest,
) -> ManagedSurfaceFuture {
    Box::pin(
        async move { close_managed_surface(&request.surface_id, &request.provider, request.role) },
    )
}

#[derive(Clone)]
pub struct WindowsUrlSurfaceWebTag {
    pub app_id: String,
    pub path: String,
    pub session_id: u64,
    pub cleanup: Option<Arc<dyn Fn() + Send + Sync>>,
    /// The browser tab hosting the URL, when the browser engine shows it; the
    /// surface closes with that tab.
    pub browser_tab_id: Option<String>,
}

/// Close the URL surface hosted in browser tab `tab_id`, after the browser
/// closed the tab (its chrome, automation, or the owner's handle): the
/// layout must not keep an aside whose tab is gone. Returns the surface id
/// that closed.
pub fn close_windows_url_surface_for_browser_tab(tab_id: &str) -> Option<String> {
    let id = SURFACES.lock().ok().and_then(|map| {
        map.iter()
            .find(|(_, entry)| entry.browser_tab_id.as_deref() == Some(tab_id))
            .map(|(id, _)| id.clone())
    })?;
    let _ = close_surface("", &id, "user");
    Some(id)
}

/// The browser tab a URL aside shows, if it can move into the main browser.
pub fn windows_aside_browser_tab_id(surface_id: &str) -> Option<String> {
    let entry = surface_entry(surface_id)?;
    (entry.is_web && matches!(entry.role, SurfaceRole::Aside))
        .then_some(entry.browser_tab_id)
        .flatten()
}

/// End the URL aside `surface_id` while leaving its browser tab and WebView
/// alive: the tab has moved into the main browser.
pub fn release_windows_aside_browser_surface(surface_id: &str) -> bool {
    let Some(entry) = SURFACES
        .lock()
        .ok()
        .and_then(|mut map| map.remove(surface_id))
    else {
        return false;
    };
    release_webview_panel(&entry.webtag);
    {
        let mut group = aside_browser_group();
        group.order.retain(|existing| existing != surface_id);
        if group.active.as_deref() == Some(surface_id) {
            group.active = group.order.last().cloned();
        }
    }
    notify_surface_closed(surface_id, "user");
    sync_aside_browser_group();
    true
}

type UrlSurfaceHandler =
    Arc<dyn Fn(&SurfaceRequest) -> Option<WindowsUrlSurfaceWebTag> + Send + Sync>;
static URL_SURFACE_HANDLER: Mutex<Option<UrlSurfaceHandler>> = Mutex::new(None);

pub fn set_windows_url_surface_handler(handler: UrlSurfaceHandler) {
    if let Ok(mut slot) = URL_SURFACE_HANDLER.lock() {
        *slot = Some(handler);
    }
}

fn resolve_url_surface(request: &SurfaceRequest) -> Option<WindowsUrlSurfaceWebTag> {
    let handler = URL_SURFACE_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone())?;
    handler(request)
}

/// Tears down a surface: clears window-mode flags, fires onClose, and disposes
/// the content page instance (which closes the window/overlay). Used by both
/// programmatic close and the native close button.
fn teardown_surface(entry: &SurfaceEntry, id: &str, reason: &str) {
    notify_surface_closed(id, reason);
    match &entry.page_instance_id {
        // Disposing the page instance detaches + destroys its webview (closing
        // the window; a presented overlay is restored by cleanup_window_state).
        Some(page_instance_id) => dispose_surface_page(page_instance_id, reason),
        // A Url-content surface has no page instance. The host owns this
        // tag-scoped lifecycle, so it intentionally destroys the current view.
        None => {
            if let Some(cleanup) = &entry.cleanup {
                cleanup();
            }
            webview_runtime::destroy_current_webview(&entry.webtag);
        }
    }
}

/// Geometry for an `overlay`-kind popup. `width`/`height` are logical pixels
/// (0 = derive from the ratio or a default); `width_ratio`/`height_ratio` are
/// fractions of the monitor work area (0 = none); `position` mirrors the
/// `SurfacePosition` discriminants (0 center, 1 bottom, 2 left, 3 right, 4 top).
#[derive(Debug, Clone, Copy, Default)]
struct OverlayPlacement {
    width: f64,
    height: f64,
    width_ratio: f64,
    height_ratio: f64,
    position: u8,
}

#[derive(Clone)]
struct SurfaceEntry {
    webtag: WebTag,
    kind: SurfaceKind,
    role: SurfaceRole,
    title: String,
    page_instance_id: Option<String>,
    cleanup: Option<Arc<dyn Fn() + Send + Sync>>,
    placement: OverlayPlacement,
    /// URL-content surface (`{ url } with placement: 'aside'`); web asides group into the
    /// shared multi-tab aside browser panel instead of docking one panel each.
    is_web: bool,
    interaction: SurfaceInteraction,
    /// Window decoration; only `SurfaceKind::Window` reads it.
    chrome: WindowChrome,
    /// The browser tab a URL surface shows, if the browser engine hosts it.
    browser_tab_id: Option<String>,
}

#[derive(Clone, Copy)]
enum PresentationTarget {
    Stored,
    Overlay {
        edge: Option<Edge>,
        /// Reuse the shared browser panel id so its tabs and close lifecycle
        /// stay attached while the slot covers the workspace.
        grouped: bool,
    },
    Aside {
        edge: Option<Edge>,
        preferred_size: Option<f64>,
        /// Dock into the shared aside browser panel instead of a panel keyed
        /// by the surface id.
        grouped: bool,
    },
}

static SURFACES: LazyLock<Mutex<HashMap<String, SurfaceEntry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn surface_entry(id: &str) -> Option<SurfaceEntry> {
    SURFACES.lock().ok().and_then(|map| map.get(id).cloned())
}

/// A finite, positive dimension, else 0 (meaning "unset"; the host derives a
/// default). The logic layer passes NaN for unset surface dimensions.
fn finite_or_zero(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

/// Shows a surface's webview according to the core-arbitrated role.
fn present_entry(id: &str, entry: &SurfaceEntry, target: PresentationTarget) -> Result<(), String> {
    let result = match (entry.role, target) {
        // An adaptive overlay remains an aside in the active workspace. It
        // must not take the host's group-main slot or create another shell
        // window: either would break main switching and close restoration.
        (SurfaceRole::Aside, PresentationTarget::Overlay { edge, grouped }) => {
            show_webview_as_overlay_panel(
                &entry.webtag,
                &entry.title,
                if grouped { ASIDE_PANEL_ID } else { id },
                panel_position_for(edge, entry.placement.position),
            )
        }
        (
            SurfaceRole::Aside,
            PresentationTarget::Aside {
                edge,
                preferred_size,
                grouped,
            },
        ) => show_webview_as_adaptive_panel(
            &entry.webtag,
            &entry.title,
            if grouped { ASIDE_PANEL_ID } else { id },
            panel_position_for(edge, entry.placement.position),
            preferred_panel_size(preferred_size),
        ),
        (SurfaceRole::Aside, PresentationTarget::Stored) => show_webview_as_adaptive_panel(
            &entry.webtag,
            &entry.title,
            id,
            panel_position_for(None, entry.placement.position),
            None,
        ),
        (SurfaceRole::Float, _) => {
            let p = &entry.placement;
            // A float an aside lxapp opens anchors to that aside, as on
            // macOS; any other float anchors to the main.
            let anchor = RUNTIME_LXAPP_ASIDES
                .lock()
                .ok()
                .and_then(|entries| runtime_lxapp_aside_hosting(&entries, &entry.webtag));
            present_webview_as_overlay_anchored(
                &entry.webtag,
                p.width,
                p.height,
                p.width_ratio,
                p.height_ratio,
                p.position,
                anchor.as_ref(),
            )
        }
        (SurfaceRole::Main, _) => match entry.kind {
            SurfaceKind::Overlay => present_webview_in_active_group(&entry.webtag),
            SurfaceKind::Window => show_webview_window_with_chrome(
                &entry.webtag,
                &entry.title,
                true,
                window_dimension(entry.placement.width),
                window_dimension(entry.placement.height),
                entry.chrome == WindowChrome::Full,
            ),
        },
    };
    result.map_err(|err| err.to_string())?;
    configure_webview_surface_interaction(
        &entry.webtag,
        entry.interaction.close_button,
        entry.interaction.dismiss == lingxia_surface::FloatDismiss::TapOutside,
        entry.interaction.modal,
    )
    .map_err(|err| err.to_string())
}

fn window_dimension(value: f64) -> Option<i32> {
    (value.is_finite() && value > 0.0).then(|| value.round().clamp(1.0, i32::MAX as f64) as i32)
}

fn panel_position_for(edge: Option<Edge>, fallback_position: u8) -> WindowsPanelPosition {
    match overlay_position_for(edge, fallback_position) {
        2 => WindowsPanelPosition::Left,
        4 => WindowsPanelPosition::Top,
        1 => WindowsPanelPosition::Bottom,
        _ => WindowsPanelPosition::Right,
    }
}

fn overlay_position_for(edge: Option<Edge>, fallback_position: u8) -> u8 {
    match edge {
        Some(Edge::Left) => 2,
        Some(Edge::Right) => 3,
        Some(Edge::Top) => 4,
        Some(Edge::Bottom) => 1,
        None => fallback_position,
    }
}

fn preferred_panel_size(value: Option<f64>) -> Option<i32> {
    value
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| value.round().clamp(1.0, i32::MAX as f64) as i32)
}

fn hide_entry(entry: &SurfaceEntry) {
    let _ = hide_webview_window(&entry.webtag);
    if let Some(page_instance_id) = &entry.page_instance_id {
        notify_page_visibility_when_ready(page_instance_id.clone(), false);
    };
}

/// Reconcile the lxapp slot as one stable dock region. All child webviews stay
/// alive; only `activeChild` is attached and the rest have their controllers
/// hidden. Returns whether the plan owns at least one lxapp child.
fn sync_runtime_lxapp_asides(plan: &LayoutPresentationPlan) -> bool {
    let Some(slot) = plan
        .aside_slots
        .iter()
        .find(|slot| slot.kind == lingxia_surface::SlotKind::Panel)
    else {
        set_aside_panel_tabs(ASIDE_PANEL_ID, Vec::new());
        lingxia_windows_contract::set_aside_panel_maximized(ASIDE_PANEL_ID, false);
        lingxia_windows_contract::set_aside_panel_collapsed(ASIDE_PANEL_ID, None);
        forget_lxapp_aside_focus_state();
        hide_all_runtime_lxapp_asides();
        return false;
    };
    lingxia_windows_contract::set_aside_panel_maximized(
        ASIDE_PANEL_ID,
        slot.visible && slot.maximized,
    );
    if slot.children.is_empty() {
        lingxia_windows_contract::set_aside_panel_collapsed(ASIDE_PANEL_ID, None);
        set_aside_panel_tabs(ASIDE_PANEL_ID, Vec::new());
        forget_lxapp_aside_focus_state();
        hide_all_runtime_lxapp_asides();
        return false;
    }

    let entries = RUNTIME_LXAPP_ASIDES
        .lock()
        .ok()
        .map(|entries| entries.clone())
        .unwrap_or_default();
    let active_id = slot
        .active_child
        .as_deref()
        .filter(|id| slot.children.iter().any(|child| child == *id))
        .or_else(|| slot.children.last().map(String::as_str));
    let aside = plan
        .asides
        .iter()
        .find(|aside| Some(aside.id.as_str()) == active_id);
    // The same edge the panel docks at below, so a collapsed slot's handle
    // sits where the panel was.
    let edge = slot.edge.or_else(|| aside.and_then(|aside| aside.edge));
    // A collapsed slot, or one hidden because it has no room to dock beside
    // the main, keeps its edge handle: its content stays one click away. A
    // slot whose children were all hidden by their app has nothing to show.
    lingxia_windows_contract::set_aside_panel_collapsed(
        ASIDE_PANEL_ID,
        (slot.active_child.is_some() && (slot.collapsed || !slot.visible))
            .then(|| panel_position_for(edge, 3)),
    );
    // The one strip of the side panel: lxapp children by their app title,
    // URL children by their page host, in open order.
    let tabs = slot
        .children
        .iter()
        .map(|id| {
            let web = surface_entry(id).filter(|entry| entry.is_web);
            WindowsAsidePanelTab {
                surface_id: id.clone(),
                title: entries
                    .get(id)
                    .map(|entry| entry.title.clone())
                    .or_else(|| web.as_ref().map(|entry| aside_tab_title(&entry.title)))
                    .filter(|title| !title.trim().is_empty())
                    .unwrap_or_else(|| id.clone()),
                active: Some(id.as_str()) == active_id,
                browser: web.is_some(),
            }
        })
        .collect();
    set_aside_panel_tabs(ASIDE_PANEL_ID, tabs);

    // A URL child is presented by the browser group sync; the lxapp pages
    // just step aside for it.
    let active_is_web = active_id
        .and_then(surface_entry)
        .is_some_and(|entry| entry.is_web);
    let mut active_presented = false;
    let mut presented_webtag = None;
    if slot.visible
        && let Some(active_id) = active_id
        && let Some(entry) = entries.get(active_id)
        && find_webview_handler(&entry.webtag).is_some()
    {
        presented_webtag = Some(entry.webtag.clone());
        let preferred_size = aside.and_then(|aside| aside.preferred_size);
        let result = if slot.overlay {
            show_webview_as_overlay_panel(
                &entry.webtag,
                &entry.title,
                ASIDE_PANEL_ID,
                panel_position_for(edge, 3),
            )
        } else {
            show_webview_as_adaptive_panel(
                &entry.webtag,
                &entry.title,
                ASIDE_PANEL_ID,
                panel_position_for(edge, 3),
                preferred_panel_size(preferred_size),
            )
        };
        active_presented = result.is_ok();
        if let Err(err) = result {
            log::warn!(
                "Failed to present lxapp aside {}: {}",
                entry.webtag.key(),
                err
            );
        }
    }
    for (id, entry) in entries {
        if should_hide_runtime_lxapp_aside(
            slot.visible,
            active_presented || active_is_web,
            id.as_str(),
            active_id,
        ) {
            let _ = hide_webview_window(&entry.webtag);
        }
    }
    // A slot that is not admitted (or that the user collapsed) must not leave
    // its dock behind: the children stay alive, the region goes away.
    if !slot.visible {
        let _ = hide_host_panel(ASIDE_PANEL_ID);
    }
    refresh_aside_panel(ASIDE_PANEL_ID);
    match lxapp_aside_focus_transition(LxappAsideFocusState {
        collapsed: slot.collapsed,
        maximized: slot.visible && slot.maximized,
    }) {
        Some(LxappAsideFocus::Aside) => {
            if let Some(webtag) = presented_webtag.filter(|_| active_presented) {
                focus_webview_content(&webtag);
            }
        }
        Some(LxappAsideFocus::Main) => focus_active_main_webview(),
        None => {}
    }
    true
}

/// The lxapp aside slot's collapse and maximize state at the last plan, for
/// the focus moves below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LxappAsideFocusState {
    collapsed: bool,
    maximized: bool,
}

static LXAPP_ASIDE_FOCUS_STATE: Mutex<Option<LxappAsideFocusState>> = Mutex::new(None);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LxappAsideFocus {
    /// Into the aside's page: it was maximized, or restored from a collapse.
    Aside,
    /// Back to the main page: the aside left (collapsed) or went back to its
    /// dock from a maximize.
    Main,
}

/// Where keyboard focus goes after the lxapp aside slot changed state, so
/// Escape and Backspace act on the region the user is looking at (spec §4.6).
/// Opening the slot, or the first plan, moves nothing.
fn lxapp_aside_focus_transition(next: LxappAsideFocusState) -> Option<LxappAsideFocus> {
    let mut state = LXAPP_ASIDE_FOCUS_STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let previous = state.replace(next);
    lxapp_aside_focus_for(previous, next)
}

fn lxapp_aside_focus_for(
    previous: Option<LxappAsideFocusState>,
    next: LxappAsideFocusState,
) -> Option<LxappAsideFocus> {
    let previous = previous?;
    if next.collapsed && !previous.collapsed {
        return Some(LxappAsideFocus::Main);
    }
    if !next.collapsed && previous.collapsed {
        return Some(LxappAsideFocus::Aside);
    }
    if next.maximized && !previous.maximized {
        return Some(LxappAsideFocus::Aside);
    }
    if !next.maximized && previous.maximized {
        return Some(LxappAsideFocus::Main);
    }
    None
}

fn forget_lxapp_aside_focus_state() {
    *LXAPP_ASIDE_FOCUS_STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
}

fn should_hide_runtime_lxapp_aside(
    slot_visible: bool,
    active_presented: bool,
    candidate_id: &str,
    active_id: Option<&str>,
) -> bool {
    !slot_visible || (active_presented && Some(candidate_id) != active_id)
}

fn hide_all_runtime_lxapp_asides() {
    let _ = hide_host_panel(ASIDE_PANEL_ID);
    let entries = RUNTIME_LXAPP_ASIDES
        .lock()
        .ok()
        .map(|entries| entries.values().cloned().collect::<Vec<_>>())
        .unwrap_or_default();
    for entry in entries {
        let _ = hide_webview_window(&entry.webtag);
    }
}

/// Panel id of the shared multi-tab aside browser (grouped web asides). A
/// stable id decoupled from the surface nodes, so tabs come and go without
/// re-anchoring the docked panel.

#[derive(Default)]
struct AsideBrowserGroup {
    /// Grouped surface ids in plan order.
    order: Vec<String>,
    active: Option<String>,
    /// Last planned dock geometry per surface id.
    placement: HashMap<String, (Option<Edge>, Option<f64>)>,
    overlay: bool,
}

static ASIDE_BROWSER_GROUP: LazyLock<Mutex<AsideBrowserGroup>> =
    LazyLock::new(|| Mutex::new(AsideBrowserGroup::default()));

fn aside_browser_group() -> std::sync::MutexGuard<'static, AsideBrowserGroup> {
    ASIDE_BROWSER_GROUP
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn store_aside_browser_plan(
    tabs: Vec<(String, Option<Edge>, Option<f64>)>,
    active: Option<&str>,
    overlay: bool,
) {
    let mut group = aside_browser_group();
    group.placement = tabs
        .iter()
        .map(|(id, edge, size)| (id.clone(), (*edge, *size)))
        .collect();
    group.order = tabs.into_iter().map(|(id, _, _)| id).collect();
    // Only a URL tab that IS the side panel's active child docks; with an
    // lxapp child active no browser page may claim the shared panel.
    group.active = active
        .filter(|id| group.order.iter().any(|child| child == *id))
        .map(str::to_string);
    group.overlay = overlay;
}

/// Re-presents the grouped panel from the stored plan: publishes the tab
/// strip, docks the active tab's webview, hides the rest.
fn sync_aside_browser_group() {
    let (order, active, placement, overlay) = {
        let group = aside_browser_group();
        (
            group.order.clone(),
            group.active.clone(),
            group.placement.clone(),
            group.overlay,
        )
    };
    let tabs: Vec<(String, SurfaceEntry)> = order
        .iter()
        .filter_map(|id| surface_entry(id).map(|entry| (id.clone(), entry)))
        .collect();
    // The strip and the panel's visibility belong to the side panel sync
    // (`sync_runtime_lxapp_asides`), which lists URL tabs beside lxapps;
    // here only the active URL tab docks and the other pages hide.
    // The active tab docks first so switching never exposes the bare panel.
    if let Some((id, entry)) = tabs.iter().find(|(id, _)| Some(id) == active.as_ref()) {
        let (edge, preferred_size) = placement.get(id).copied().unwrap_or((None, None));
        let target = if overlay {
            let _ = hide_host_panel(ASIDE_PANEL_ID);
            PresentationTarget::Overlay {
                edge,
                grouped: true,
            }
        } else {
            PresentationTarget::Aside {
                edge,
                preferred_size,
                grouped: true,
            }
        };
        present_surface_when_ready(entry.webtag.clone(), id.clone(), target);
    }
    for (id, entry) in &tabs {
        if Some(id) != active.as_ref() {
            let _ = hide_webview_window(&entry.webtag);
        }
    }
    // Repaint the header strip even when the attached layout is unchanged
    // (title updates, an inactive tab closing).
    refresh_aside_panel(ASIDE_PANEL_ID);
}

/// Tab label for a URL aside: the host, falling back to the raw URL.
fn aside_tab_title(url: &str) -> String {
    let host = url
        .split_once("://")
        .map(|(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or(rest))
        .map(|authority| authority.rsplit('@').next().unwrap_or(authority))
        .unwrap_or("")
        .trim();
    if host.is_empty() {
        url.to_string()
    } else {
        host.to_string()
    }
}

/// Installs the chrome-to-surface bridge for the aside browser panel.
/// Called once from the Windows runtime setup.
pub fn install_windows_aside_panel_bridge() {
    set_windows_aside_panel_event_handler(Arc::new(handle_aside_panel_event));
}

fn handle_aside_panel_event(event: WindowsAsidePanelEvent) {
    let panel_id = match &event {
        WindowsAsidePanelEvent::TabClick { panel_id, .. }
        | WindowsAsidePanelEvent::TabClose { panel_id, .. }
        | WindowsAsidePanelEvent::Collapse { panel_id }
        | WindowsAsidePanelEvent::ToggleMaximize { panel_id }
        | WindowsAsidePanelEvent::Restore { panel_id }
        | WindowsAsidePanelEvent::NavHome { panel_id }
        | WindowsAsidePanelEvent::NavRefresh { panel_id }
        | WindowsAsidePanelEvent::TabBarClick { panel_id, .. }
        | WindowsAsidePanelEvent::NavBack { panel_id }
        | WindowsAsidePanelEvent::NavForward { panel_id }
        | WindowsAsidePanelEvent::NavReload { panel_id } => panel_id,
    };
    // The side panel hosts lxapp pages and URL tabs. Slot states (collapse,
    // maximize, restore), tab selection and everything about an lxapp child
    // go to the shared graph; only a URL tab's own close and the browser
    // navigation of an active URL tab are handled here.
    let active_is_web = {
        let group = aside_browser_group();
        group
            .active
            .as_ref()
            .is_some_and(|active| group.order.contains(active))
    };
    let local = match &event {
        WindowsAsidePanelEvent::TabClose { surface_id, .. } => {
            panel_id == ASIDE_PANEL_ID && aside_browser_group().order.contains(surface_id)
        }
        WindowsAsidePanelEvent::NavBack { .. }
        | WindowsAsidePanelEvent::NavForward { .. }
        | WindowsAsidePanelEvent::NavReload { .. } => panel_id == ASIDE_PANEL_ID && active_is_web,
        _ => false,
    };
    if !local {
        if let Some(handler) = MANAGED_ASIDE_EVENT_HANDLER
            .lock()
            .ok()
            .and_then(|slot| slot.clone())
        {
            handler(event);
        }
        return;
    }
    match event {
        WindowsAsidePanelEvent::TabClose { surface_id, .. } => close_aside_tab(&surface_id),
        WindowsAsidePanelEvent::NavBack { .. } => {
            with_active_aside_webview(|webview| webview.go_back())
        }
        WindowsAsidePanelEvent::NavForward { .. } => {
            with_active_aside_webview(|webview| webview.go_forward())
        }
        WindowsAsidePanelEvent::NavReload { .. } => {
            with_active_aside_webview(|webview| webview.reload())
        }
        _ => {}
    }
}

fn close_aside_tab(id: &str) {
    // Local removal keeps the strip honest even if the logic-side plan commit
    // lags; the plan recompute then reconciles the rest.
    {
        let mut group = aside_browser_group();
        group.order.retain(|existing| existing != id);
        // The successor may be an lxapp child (the graph's MRU), so no URL
        // tab docks until the plan names it.
        if group.active.as_deref() == Some(id) {
            group.active = None;
        }
    }
    if let Some(entry) = SURFACES.lock().ok().and_then(|mut map| map.remove(id)) {
        teardown_surface(&entry, id, "user");
    } else {
        notify_surface_closed(id, "user");
    }
    sync_aside_browser_group();
}

fn with_active_aside_webview(
    action: impl FnOnce(&lingxia_webview::WebView) -> Result<(), lingxia_webview::WebViewError>,
) {
    let active = aside_browser_group().active.clone();
    let Some(entry) = active.as_deref().and_then(surface_entry) else {
        return;
    };
    let Some(webview) = webview_runtime::find_webview(&entry.webtag) else {
        return;
    };
    if let Err(err) = action(&webview) {
        log::warn!("aside browser navigation failed: {err}");
    }
}

pub(super) fn present_surface(request: SurfaceRequest, product_name: &str) -> Result<(), Error> {
    let mut cleanup = None;
    let mut browser_tab_id = None;
    let (webtag, title, is_web) = match &request.content {
        SurfaceContent::Page { webtag } => (
            WebTag::from(webtag.as_str()),
            product_name.to_string(),
            false,
        ),
        SurfaceContent::Url { url } => {
            // The host names the WebView it opens for the URL; without one the
            // URL itself is the tag's path.
            let webtag = if let Some(resolved) = resolve_url_surface(&request) {
                cleanup = resolved.cleanup;
                browser_tab_id = resolved.browser_tab_id;
                WebTag::new(&resolved.app_id, &resolved.path, Some(resolved.session_id))
            } else {
                WebTag::new(&request.app_id, url, Some(request.owner_session_id))
            };
            (webtag, url.clone(), true)
        }
    };
    let id = request.id.clone();
    let kind = request.kind;
    // The page lifecycle reports (visible, hidden, dispose) take the instance id.
    let page_instance_id = webtag
        .page_instance_id()
        .filter(|_| !is_web)
        .map(str::to_string);
    let placement = OverlayPlacement {
        width: finite_or_zero(request.width),
        height: finite_or_zero(request.height),
        width_ratio: finite_or_zero(request.width_ratio),
        height_ratio: finite_or_zero(request.height_ratio),
        position: request.position as u8,
    };
    log::info!(
        "windows surface present: id={} role={:?} kind={:?} web={} close_button={} dismiss={:?} modal={} webtag={}",
        request.id,
        request.role,
        request.kind,
        is_web,
        request.interaction.close_button,
        request.interaction.dismiss,
        request.interaction.modal,
        webtag
    );
    // A surface page instance has its own WebView parent. `Window` presents
    // that parent as a standalone top-level window; `Overlay` positions it
    // relative to the active app content.
    if let Ok(mut map) = SURFACES.lock() {
        map.insert(
            id.clone(),
            SurfaceEntry {
                webtag: webtag.clone(),
                kind,
                role: request.role,
                title: title.clone(),
                page_instance_id,
                cleanup,
                placement,
                is_web,
                interaction: request.interaction,
                chrome: request.chrome,
                browser_tab_id,
            },
        );
    }
    // An opened (or re-opened/merged) web aside becomes the group's active tab.
    if request.role == SurfaceRole::Aside && is_web {
        aside_browser_group().active = Some(id.clone());
    }
    // A float's or page aside's host affordances (the phone drill-in back
    // button) close the surface through the graph, like a window's close box.
    if request.role == SurfaceRole::Float || (request.role == SurfaceRole::Aside && !is_web) {
        let close_id = id.clone();
        set_webview_close_handler(
            &webtag,
            Arc::new(move || {
                let _ = close_surface("", &close_id, "user");
            }),
        );
    }
    // Asides are placed by the window-global LayoutPresentationPlan. Presenting
    // them immediately here races the later `present_layout` commit and can
    // show the page-instance parent as a standalone window before it is docked.
    // Store the entry now; the layout reconciler is the first presenter.
    if request.role != SurfaceRole::Aside {
        present_surface_when_ready(webtag, id, PresentationTarget::Stored);
    }
    Ok(())
}

pub(super) fn present_layout(
    _window_id: &str,
    plan: &LayoutPresentationPlan,
    _product_name: &str,
) -> Result<(), Error> {
    {
        let mut queue = LAYOUT_PLAN_QUEUE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // A commit from another thread that lost the race to a newer one
        // must not put the newer state back.
        if queue
            .last
            .as_ref()
            .is_some_and(|last| !plan.supersedes(last.sequence))
        {
            return Ok(());
        }
        queue.last = Some(plan.clone());
        if queue.applying {
            // Re-entrant commit during an active pass: defer until the current
            // pass finishes so the newest plan always applies last.
            queue.pending = Some(plan.clone());
            return Ok(());
        }
        queue.applying = true;
    }

    struct ApplyingGuard(bool);
    impl Drop for ApplyingGuard {
        fn drop(&mut self) {
            if self.0 {
                let mut queue = LAYOUT_PLAN_QUEUE
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                queue.applying = false;
            }
        }
    }
    let mut guard = ApplyingGuard(true);

    let mut current = plan.clone();
    loop {
        // A failed pass still hands over to a newer queued plan: its caller was already told
        // `Ok`, and leaving it pending would replay it over a later plan.
        let result = apply_layout_plan(&current);
        let mut queue = LAYOUT_PLAN_QUEUE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match queue.pending.take() {
            Some(next_plan) => current = next_plan,
            None => {
                queue.applying = false;
                guard.0 = false;
                return result;
            }
        }
    }
}

fn apply_layout_plan(plan: &LayoutPresentationPlan) -> Result<(), Error> {
    let known = SURFACES
        .lock()
        .ok()
        .map(|map| map.clone())
        .unwrap_or_default();
    log::info!(
        "windows surface layout: main={:?} asides={:?} floats={}",
        plan.active_main_id,
        plan.asides
            .iter()
            .map(|aside| &aside.id)
            .collect::<Vec<_>>(),
        plan.floats.len()
    );

    if let Some(active_main_id) = plan.active_main_id.as_deref()
        && let Some(entry) = known.get(active_main_id)
    {
        present_surface_when_ready(
            entry.webtag.clone(),
            active_main_id.to_string(),
            PresentationTarget::Stored,
        );
    }

    let aside_by_id: HashMap<_, _> = plan
        .asides
        .iter()
        .map(|aside| (aside.id.as_str(), aside))
        .collect();
    let desired_aside_ids: Vec<&str> = if plan.aside_slots.is_empty() {
        plan.asides.iter().map(|aside| aside.id.as_str()).collect()
    } else {
        plan.aside_slots
            .iter()
            .filter(|slot| slot.visible)
            .flat_map(|slot| {
                let active = slot
                    .active_child
                    .as_deref()
                    .or_else(|| slot.children.last().map(String::as_str));
                // Every URL child stays planned (the browser group keeps its
                // placement); any other content presents only as the active
                // child of its slot.
                slot.children
                    .iter()
                    .map(String::as_str)
                    .filter(|id| {
                        Some(*id) == active || known.get(*id).is_some_and(|entry| entry.is_web)
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    };

    let overlay_ids: HashSet<&str> = plan
        .aside_slots
        .iter()
        .filter(|slot| slot.visible && slot.overlay)
        .filter_map(|slot| {
            slot.active_child
                .as_deref()
                .or_else(|| slot.children.last().map(String::as_str))
        })
        .collect();
    let mut planned_asides = HashSet::new();
    let mut planned_web_asides = Vec::new();
    for id in desired_aside_ids {
        let Some(aside) = aside_by_id.get(id).copied() else {
            continue;
        };
        planned_asides.insert(aside.id.clone());
        let Some(entry) = known.get(&aside.id) else {
            continue;
        };
        // Web asides coexist as tabs of one docked browser panel; everything
        // else keeps its own panel.
        if entry.is_web {
            planned_web_asides.push((aside.id.clone(), aside.edge, aside.preferred_size));
            continue;
        }
        let target = if overlay_ids.contains(aside.id.as_str()) {
            let _ = hide_host_panel(&aside.id);
            PresentationTarget::Overlay {
                edge: aside.edge,
                grouped: false,
            }
        } else {
            PresentationTarget::Aside {
                edge: aside.edge,
                preferred_size: aside.preferred_size,
                grouped: false,
            }
        };
        present_surface_when_ready(entry.webtag.clone(), aside.id.clone(), target);
    }
    let active_browser = plan
        .aside_slots
        .iter()
        .find(|slot| slot.kind == lingxia_surface::SlotKind::Panel && slot.visible)
        .and_then(|slot| slot.active_child.as_deref());
    let browser_overlay = plan
        .aside_slots
        .iter()
        .find(|slot| slot.kind == lingxia_surface::SlotKind::Panel && slot.visible)
        .is_some_and(|slot| slot.overlay);
    // Collapsed/maximized state of the side panel is published by
    // `sync_runtime_lxapp_asides`, which owns the shared panel's chrome.
    store_aside_browser_plan(planned_web_asides, active_browser, browser_overlay);
    sync_aside_browser_group();
    sync_runtime_lxapp_asides(plan);

    let planned_floats: HashSet<_> = plan.floats.iter().map(|float| float.id.clone()).collect();
    for float_id in &planned_floats {
        if let Some(entry) = known.get(float_id) {
            present_surface_when_ready(
                entry.webtag.clone(),
                float_id.clone(),
                PresentationTarget::Stored,
            );
        }
    }

    for (id, entry) in known {
        let still_planned = match entry.role {
            SurfaceRole::Aside => planned_asides.contains(&id),
            SurfaceRole::Float => planned_floats.contains(&id),
            SurfaceRole::Main => true,
        };
        if !still_planned {
            hide_entry(&entry);
        }
    }

    if let Some(handler) = LAYOUT_PLAN_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
    {
        handler(plan);
    }

    Ok(())
}

pub(super) fn close_surface(_app_id: &str, id: &str, reason: &str) -> Result<(), Error> {
    PENDING_PRESENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .cancel(id);
    if let Some(entry) = SURFACES.lock().ok().and_then(|mut map| map.remove(id)) {
        teardown_surface(&entry, id, reason);
    } else {
        // The webview is already gone; just resolve the JS handle. The logic
        // notifier is idempotent, so a later user-close no-ops.
        notify_surface_closed(id, reason);
    }
    Ok(())
}

pub(super) fn show_surface(_app_id: &str, id: &str) -> Result<(), Error> {
    let Some(entry) = surface_entry(id) else {
        return Err(Error::invalid_arg(format!("unknown surface: {id}")));
    };
    if find_webview_handler(&entry.webtag).is_none() {
        present_surface_when_ready(entry.webtag, id.to_string(), PresentationTarget::Stored);
        return Ok(());
    }
    let result = present_entry(id, &entry, PresentationTarget::Stored);
    if result.is_ok()
        && let Some(page_instance_id) = &entry.page_instance_id
    {
        notify_page_visibility_when_ready(page_instance_id.clone(), true);
    }
    result.map_err(|err| Error::internal(format!("failed to show surface {id}: {err}")))
}

pub(super) fn hide_surface(_app_id: &str, id: &str) -> Result<(), Error> {
    let Some(entry) = surface_entry(id) else {
        return Err(Error::invalid_arg(format!("unknown surface: {id}")));
    };
    // Both kinds own their host window; hiding it keeps the webview alive so a
    // later show re-presents it.
    hide_entry(&entry);
    Ok(())
}

/// Surfaces whose WebView is still being created, with the placement the
/// latest plan asked for. One poll per surface, however many plans commit
/// meanwhile.
static PENDING_PRESENTS: LazyLock<
    Mutex<crate::surface_wait::SurfaceWaitRegistry<(WebTag, PresentationTarget)>>,
> = LazyLock::new(|| Mutex::new(crate::surface_wait::SurfaceWaitRegistry::new()));

/// How long a surface's WebView may take to appear before the surface is
/// given up on.
const SURFACE_WEBVIEW_TIMEOUT: Duration = Duration::from_secs(5);

fn present_surface_when_ready(webtag: WebTag, id: String, target: PresentationTarget) {
    if find_webview_handler(&webtag).is_some() {
        present_surface_when_painted(webtag, id, target);
        return;
    }
    // The surface's page-instance webview is created asynchronously; poll for
    // it like the lxapp window show path, bailing if the surface is closed
    // before it appears. A plan committed while the poll runs only updates
    // the placement; it does not start a second poll.
    let fresh = PENDING_PRESENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .request(&id, (webtag.clone(), target));
    if !fresh {
        return;
    }
    let _ = thread::Builder::new()
        .name(format!("lingxia-surface-{}", webtag.key()))
        .spawn(move || {
            let deadline = Instant::now() + SURFACE_WEBVIEW_TIMEOUT;
            while Instant::now() < deadline {
                if surface_entry(&id).is_none() {
                    PENDING_PRESENTS
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .cancel(&id);
                    return;
                }
                if find_webview_handler(&webtag).is_some() {
                    let latest = PENDING_PRESENTS
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .take(&id);
                    if let Some((webtag, target)) = latest {
                        present_surface_when_painted(webtag, id, target);
                    }
                    return;
                }
                thread::sleep(Duration::from_millis(50));
            }
            PENDING_PRESENTS
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .cancel(&id);
            // A WebView that never came must not leave the record behind:
            // every later plan would wait on it again, and the owner's handle
            // would report a surface nobody can see or close.
            match crate::surface_wait::surface_wait_timeout(surface_entry(&id).is_some()) {
                crate::surface_wait::SurfaceWaitTimeout::CloseSurface => {
                    log::error!(
                        "Timed out waiting for surface WebView {}; closing surface {id}",
                        webtag.key()
                    );
                    let _ = close_surface("", &id, "unavailable");
                }
                crate::surface_wait::SurfaceWaitTimeout::AlreadyGone => {}
            }
        });
}

/// Reveal budget for a float whose document is still loading.
const FLOAT_FIRST_CONTENT_TIMEOUT: Duration = Duration::from_secs(3);
const FLOAT_FIRST_CONTENT_POLL: Duration = Duration::from_millis(50);

/// A float owns a window that was created hidden, and presenting it is what
/// reveals it — so a WebView2 controller that exists but has not painted yet
/// puts the bare (black) window on screen for as long as the document takes
/// to load, which for remote content is hundreds of milliseconds. Every other
/// role presents into a host window that already shows content.
///
/// Only URL floats wait: a page float's instance is reclaimed unless the
/// present marks it visible, so holding one back could close the surface
/// instead of revealing it. Local page content also paints in the same frame.
fn present_surface_when_painted(webtag: WebTag, id: String, target: PresentationTarget) {
    let waits_for_content =
        surface_entry(&id).is_some_and(|entry| entry.role == SurfaceRole::Float && entry.is_web);
    if !waits_for_content {
        present_surface_with_handler(&webtag, &id, target);
        return;
    }
    let waited_webtag = webtag.clone();
    let waited_id = id.clone();
    let task = crate::rt::spawn(async move {
        let deadline = Instant::now() + FLOAT_FIRST_CONTENT_TIMEOUT;
        while !float_first_content_ready(&waited_webtag).await {
            if surface_entry(&waited_id).is_none() {
                return;
            }
            if Instant::now() >= deadline {
                // Never strand a slow document invisible: show its loading
                // state instead, matching the browser presentation policy.
                log::warn!(
                    "float surface {waited_id} had no first-content signal before presentation; \
                     revealing it anyway"
                );
                break;
            }
            tokio::time::sleep(FLOAT_FIRST_CONTENT_POLL).await;
        }
        present_surface_with_handler(&waited_webtag, &waited_id, target);
    });
    if task.is_none() {
        present_surface_with_handler(&webtag, &id, target);
    }
}

async fn float_first_content_ready(webtag: &WebTag) -> bool {
    const FIRST_CONTENT_SCRIPT: &str = r#"
        (() => document.readyState !== "loading"
            && !!document.body
            && document.body.childElementCount > 0)()
    "#;
    let Some(webview) = webview_runtime::find_webview(webtag) else {
        return false;
    };
    webview
        .evaluate_javascript(FIRST_CONTENT_SCRIPT)
        .await
        .ok()
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

fn present_surface_with_handler(webtag: &WebTag, id: &str, target: PresentationTarget) {
    let id_for_close = id.to_string();
    set_webview_close_handler(
        webtag,
        // The native close button (or the WM_CLOSE that the OS frame sends)
        // must actually close the surface: the WM_CLOSE handler suppresses the
        // default DestroyWindow once a close handler is registered, so we tear
        // the surface down ourselves (fire onClose + dispose the page, which
        // destroys the webview and its window).
        Arc::new(move || {
            if let Some(entry) = SURFACES
                .lock()
                .ok()
                .and_then(|mut map| map.remove(&id_for_close))
            {
                teardown_surface(&entry, &id_for_close, "user");
            } else {
                notify_surface_closed(&id_for_close, "user");
            }
        }),
    );
    let Some(entry) = surface_entry(id) else {
        return;
    };
    if let Err(err) = present_entry(id, &entry, target) {
        log::warn!("Failed to present surface {}: {}", webtag.key(), err);
        return;
    }
    // Mark the surface page visible: cancels the page-instance dispose timer
    // (which would otherwise reclaim the surface and close its window) and
    // fires the page's onShow.
    if let Some(page_instance_id) = surface_entry(id).and_then(|entry| entry.page_instance_id) {
        notify_page_visibility_when_ready(page_instance_id, true);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn navigation_in_an_aside_lxapp_retargets_its_aside() {
        let mut entries = HashMap::new();
        entries.insert(
            "agent".to_string(),
            RuntimeLxappAside {
                webtag: WebTag::from("agent:pages/chat/index.tsx#7"),
                title: "Agent".to_string(),
            },
        );
        let engines = WebTag::from("agent:pages/engines/index.tsx#7");

        let retargeted = retarget_runtime_lxapp_aside(&mut entries, &engines);

        assert_eq!(
            retargeted,
            Some(RetargetedLxappAside {
                panel_id: "agent".to_string(),
                previous: WebTag::from("agent:pages/chat/index.tsx#7"),
                title: "Agent".to_string(),
            })
        );
        assert_eq!(entries["agent"].webtag, engines);

        // navigateBack names the chat page again; the aside follows it.
        let chat = WebTag::from("agent:pages/chat/index.tsx#7");
        let back = retarget_runtime_lxapp_aside(&mut entries, &chat).expect("aside");
        assert_eq!(back.previous, engines);
        assert_eq!(entries["agent"].webtag, chat);
    }

    #[test]
    fn navigation_outside_an_aside_session_leaves_asides_alone() {
        let mut entries = HashMap::new();
        let chat = WebTag::from("agent:pages/chat/index.tsx#7");
        entries.insert(
            "agent".to_string(),
            RuntimeLxappAside {
                webtag: chat.clone(),
                title: "Agent".to_string(),
            },
        );

        // A main lxapp, and a later session of the aside's lxapp, both
        // navigate in their own region.
        for webtag in [
            WebTag::from("home:pages/index.tsx#3"),
            WebTag::from("agent:pages/engines/index.tsx#8"),
        ] {
            assert_eq!(retarget_runtime_lxapp_aside(&mut entries, &webtag), None);
        }
        assert_eq!(entries["agent"].webtag, chat);
    }

    use super::{
        HashMap, LxappAsideFocus, LxappAsideFocusState, RetargetedLxappAside, RuntimeLxappAside,
        WebTag, lxapp_aside_focus_for, retarget_runtime_lxapp_aside, runtime_lxapp_aside_hosting,
        should_hide_runtime_lxapp_aside,
    };

    #[test]
    fn a_float_from_an_aside_session_anchors_to_that_aside_page() {
        let mut entries = HashMap::new();
        let chat = WebTag::from("agent:pages/chat/index.tsx#7");
        entries.insert(
            "agent".to_string(),
            RuntimeLxappAside {
                webtag: chat.clone(),
                title: "Agent".to_string(),
            },
        );
        let float = WebTag::from("agent:pages/picker/index.tsx#7");
        assert_eq!(runtime_lxapp_aside_hosting(&entries, &float), Some(chat));
        // Another session of the same lxapp, or another lxapp: the main.
        for webtag in [
            WebTag::from("agent:pages/picker/index.tsx#8"),
            WebTag::from("home:pages/picker/index.tsx#7"),
        ] {
            assert_eq!(runtime_lxapp_aside_hosting(&entries, &webtag), None);
        }
    }

    #[test]
    fn aside_focus_follows_maximize_and_collapse_transitions() {
        let docked = LxappAsideFocusState {
            collapsed: false,
            maximized: false,
        };
        let maximized = LxappAsideFocusState {
            collapsed: false,
            maximized: true,
        };
        let collapsed = LxappAsideFocusState {
            collapsed: true,
            maximized: false,
        };
        // The first plan, and an unchanged one, move nothing.
        assert_eq!(lxapp_aside_focus_for(None, docked), None);
        assert_eq!(lxapp_aside_focus_for(Some(docked), docked), None);
        assert_eq!(
            lxapp_aside_focus_for(Some(docked), maximized),
            Some(LxappAsideFocus::Aside)
        );
        assert_eq!(
            lxapp_aside_focus_for(Some(maximized), docked),
            Some(LxappAsideFocus::Main)
        );
        assert_eq!(
            lxapp_aside_focus_for(Some(docked), collapsed),
            Some(LxappAsideFocus::Main)
        );
        // Collapsing ends a maximize too: one move, to main.
        assert_eq!(
            lxapp_aside_focus_for(Some(maximized), collapsed),
            Some(LxappAsideFocus::Main)
        );
        assert_eq!(
            lxapp_aside_focus_for(Some(collapsed), docked),
            Some(LxappAsideFocus::Aside)
        );
    }

    #[test]
    fn cold_lxapp_tab_swap_keeps_the_previous_aside_until_the_target_is_presented() {
        assert!(!should_hide_runtime_lxapp_aside(
            true,
            false,
            "terminal-settings",
            Some("lingxia-chat"),
        ));
        assert!(should_hide_runtime_lxapp_aside(
            true,
            true,
            "terminal-settings",
            Some("lingxia-chat"),
        ));
        assert!(!should_hide_runtime_lxapp_aside(
            true,
            true,
            "lingxia-chat",
            Some("lingxia-chat"),
        ));
    }
}
