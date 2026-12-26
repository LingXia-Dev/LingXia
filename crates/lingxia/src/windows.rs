//! Windows platform bootstrap for pure Rust host apps.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};

pub use lingxia_platform::os::Platform;
use lingxia_platform::traits::links::{OpenUrlRequest, OpenUrlTarget};
use lingxia_platform::traits::prelude::HostEnv;
use lingxia_platform::traits::ui::{SurfaceContent, SurfaceRequest};
pub use lingxia_platform::windows::{
    WindowsAutomationProbe, WindowsManagedSurfaces, WindowsNativeComponents, WindowsShell,
    WindowsSwitcher, WindowsTray, install_windows_shell,
};
use lingxia_platform::windows::{WindowsRuntimeEvents, WindowsUrlSurfaceWebTag};
use lingxia_webview::{
    NavigationPolicy, NewWindowPolicy, WebTag, WebViewController, WebViewDataMode,
};
use lxapp::LxAppDelegate;

#[path = "ffi/windows/gpu_page.rs"]
mod gpu_page;
#[cfg(feature = "devtool")]
#[path = "ffi/windows/inspector.rs"]
mod inspector;
#[cfg(feature = "standard")]
#[path = "ffi/windows/overlay.rs"]
mod overlay;

/// Open or focus the standalone Runner Inspector window.
#[cfg(feature = "devtool")]
pub fn open_inspector() -> Result<(), String> {
    inspector::open()
}

type AppVisibilityKey = (String, Option<u64>);
static WINDOWS_APP_VISIBLE_WEBTAGS: LazyLock<Mutex<HashMap<AppVisibilityKey, HashSet<String>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub use lingxia_view_windows::Simulation as GpuSimulation;

/// Lay GPU pages out as the simulated device `simulation` (the Runner), or (`None`) as the
/// window they are shown in.
pub fn set_gpu_simulation(simulation: Option<GpuSimulation>) {
    lingxia_view_windows::set_simulation(simulation);
}

/// A GPU page has come on screen and not yet shown its first frame.
pub fn gpu_page_settling() -> bool {
    lingxia_view_windows::pages_settling()
}

/// Whether the GPU page in window `hwnd` shows a frame of its own; `None` for any other window.
pub fn gpu_page_shown(hwnd: isize) -> Option<bool> {
    lingxia_view_windows::page_shown(hwnd)
}

/// Sample Windows host region settings (`timeZone`, `hourCycle`, `firstWeekday`) and push them
/// to Logic and every live View session.
pub fn refresh_windows_device_region() {
    let (time_zone, hour_cycle, first_weekday) = lingxia_view_windows::device_region();
    lxapp::update_device_region(time_zone.as_deref(), Some(&hour_cycle), Some(first_weekday));
}

/// Tell every live Windows GPU page to re-sample system settings.
pub fn broadcast_gpu_settings_changed() {
    lingxia_view_windows::broadcast_settings_changed();
}

/// Tell every live Windows GPU page that the system clock or time zone changed.
pub fn broadcast_gpu_time_changed() {
    lingxia_view_windows::broadcast_time_changed();
}

/// Starts the configured home lxapp's Logic worker without opening a page.
///
/// Native and browser main surfaces keep the home lxapp as their control app,
/// so its lifecycle runs even when no lxapp WebView is mounted.
pub fn launch_home_control_logic() -> crate::Result<()> {
    crate::app::launch_home_control_logic()
}

/// The browser's start page, made for a browser main to show over its tabs at their start.
pub struct BrowserStartPage {
    pub appid: String,
    pub session_id: u64,
    pub page_instance_id: String,
    /// The view key its GPU page registers under.
    pub webtag: String,
    /// The declared icon as a file; empty when it could not be read.
    pub icon_path: String,
}

/// Starts the browser's web UI if it is not running and makes a new instance of its entry page;
/// None when that is not a GPU page. The caller disposes it with its main.
pub fn create_browser_start_page() -> crate::Result<Option<BrowserStartPage>> {
    Ok(
        crate::browser::create_start_page()?.map(|page| BrowserStartPage {
            appid: page.appid,
            session_id: page.session_id,
            page_instance_id: page.page_instance_id,
            webtag: page.webtag,
            icon_path: page.icon_path,
        }),
    )
}

/// The start page's title, read per call so a language change retitles start tabs.
pub fn browser_start_page_title(appid: &str, page_instance_id: &str) -> Option<String> {
    crate::browser::start_page_title(appid, page_instance_id)
}

/// Whether the start page instance lives; it is gone after the web UI's session restarted.
pub fn browser_start_page_alive(appid: &str, page_instance_id: &str) -> bool {
    crate::browser::start_page_alive(appid, page_instance_id)
}

/// The user's New Tab, owned by `owner` (an lxapp and its session) or the browser itself; the
/// start page over it takes focus.
pub fn open_user_browser_tab(owner: Option<(&str, u64)>) -> crate::Result<String> {
    crate::browser::open_user_new_tab(owner)
}

/// Whether `tab_id` is at its start, where the start page shows over it.
pub fn browser_tab_at_start(tab_id: &str) -> bool {
    crate::browser::tab_at_start(tab_id)
}

/// Whether the start page over `tab_id` takes focus now; the request is consumed.
pub fn take_browser_start_focus(tab_id: &str) -> bool {
    crate::browser::take_start_focus(tab_id)
}

/// The address field took focus: a start page that has not claimed it yet leaves it there.
pub fn browser_address_bar_focused() {
    crate::browser::address_bar_focused();
}

/// Initializes the LingXia runtime for a Windows host process.
///
/// Installs logging and the WebView2 user-data directory before running the
/// common platform bootstrap. Returns runtime information on success.
pub fn init(platform: Platform) -> crate::Result<crate::RuntimeInfo> {
    crate::logging::init();
    lingxia_webview::platform::windows::set_webview_user_data_dir(
        platform.app_cache_dir().join("webview2"),
    );
    install_lifecycle_bridge();
    install_runtime_events();
    install_aside_panel_bridge();
    gpu_page::install();
    #[cfg(feature = "standard")]
    overlay::install();
    refresh_windows_device_region();
    crate::init_with_platform(platform)
}

/// Opens the home lxapp identified by `appid` in the main window.
///
/// Call this after [`init`] returned the home app id.
pub fn open_home_app(appid: &str) -> Result<(), String> {
    lxapp::open_lxapp(appid, lxapp::LxAppStartupOptions::new(""))
        .map(|_| ())
        .map_err(|err| err.to_string())
}

/// Hide the exclusive-tray flyout if it is showing. No-op when it is already
/// hidden or this host is not a tray-only app.
pub fn hide_exclusive_tray_popover() -> bool {
    lingxia_windows_contract::hide_exclusive_tray_popover()
}

/// Show the exclusive-tray flyout next to the notify icon.
pub fn show_exclusive_tray_popover() -> bool {
    lingxia_windows_contract::show_exclusive_tray_popover()
}

/// Overrides the initial outer size, in pixels, of Windows host windows
/// created after this call, in particular the main window of the host app.
///
/// Call before [`init`] (the first window is created when the home lxapp
/// opens). The first call wins; later calls and non-positive dimensions are
/// ignored. Without an override windows open at the built-in 1024x768.
pub fn set_default_window_size(width: i32, height: i32) {
    lingxia_windows_contract::set_default_window_size(width, height);
}

/// Resizes the top-level window of `appid` so its content (client) area is
/// exactly `width` x `height` physical pixels, accounting for the caption,
/// borders, and any attached menu bar.
///
/// Resolves the lxapp's current page webview and resizes the window
/// presenting it (attached surfaces resolve to their group host window).
pub fn resize_app_window_content(appid: &str, width: i32, height: i32) -> Result<(), String> {
    let webview = current_page_webview(appid)?;
    lingxia_windows_contract::resize_host_window_content(&webview.webtag(), width, height)
        .map_err(|err| err.to_string())
}

/// Feed the host window's logical (DIP) width to `appid`'s adaptive surface
/// graph so the size class (and therefore the aside cap) tracks the real
/// window. Without this the graph stays at its seed width — permanently
/// `Medium` (max 1 aside) — so a second aside evicts the first even on a wide
/// window. Called on window create/resize. Returns `false` if the app is not
/// active (e.g. during teardown).
pub fn set_surface_width(appid: &str, width: f64) -> bool {
    lxapp::try_get(appid)
        .map(|app| app.set_surface_width(width))
        .unwrap_or(false)
}

pub fn set_surface_layout_metrics(appid: &str, width: f64, sidebar_width: f64) -> bool {
    lxapp::try_get(appid)
        .map(|app| app.set_surface_layout_metrics(width, sidebar_width))
        .unwrap_or(false)
}

pub fn set_surface_sidebar_width(appid: &str, width: f64) -> bool {
    lxapp::try_get(appid)
        .map(|app| app.set_surface_sidebar_width(width))
        .unwrap_or(false)
}

pub fn set_surface_viewport(appid: &str, width: f64, height: f64) -> bool {
    lxapp::try_get(appid)
        .map(|app| app.set_surface_viewport(width, height))
        .unwrap_or(false)
}

fn current_page_webview(appid: &str) -> Result<std::sync::Arc<lingxia_webview::WebView>, String> {
    let app = lxapp::try_get(appid).ok_or_else(|| format!("lxapp is not active: {appid}"))?;
    let page = app.current_page().map_err(|err| err.to_string())?;
    #[cfg(feature = "webview")]
    let webview = page.webview();
    #[cfg(not(feature = "webview"))]
    let webview = {
        let _ = page;
        None
    };
    webview.ok_or_else(|| "page WebView is not ready".to_string())
}

fn install_lifecycle_bridge() {
    lingxia_windows_contract::set_webview_visibility_handler(Arc::new(|webtag, visible| {
        on_webview_visibility_changed(webtag, visible);
    }));
    lingxia_windows_contract::set_host_window_seen_handler(Arc::new(|seen| {
        if let Some(app) = lingxia_host_config::home_app_id().and_then(lxapp::try_get) {
            app.front_main_seen(seen);
        }
    }));
}

fn install_aside_panel_bridge() {
    lingxia_platform::install_windows_aside_panel_bridge();
}

struct RuntimeEvents;

impl WindowsRuntimeEvents for RuntimeEvents {
    // Drop the graph node first (recommitting the layout plan), then resolve the
    // JS handle so onClose fires; a kept node makes the next open merge into it.
    fn surface_closed(&self, surface_id: &str, reason: &str) {
        let (appid, _, _) = lxapp::get_current_lxapp();
        if let Some(app) = lxapp::try_get(&appid) {
            let _ = app.forget_surface_with_reason(surface_id, reason);
        }
        #[cfg(feature = "standard")]
        lingxia_logic::notify_surface_closed(surface_id, reason);
        #[cfg(not(feature = "standard"))]
        let _ = reason;
    }

    fn surface_disposed(&self, page_instance_id: &str, reason: &str) {
        let reason = match reason.trim().to_ascii_lowercase().as_str() {
            "user" => lxapp::CloseReason::User,
            "owner_closed" => lxapp::CloseReason::OwnerClosed,
            "app_closed" => lxapp::CloseReason::AppClosed,
            "programmatic" => lxapp::CloseReason::Programmatic,
            "reclaimed" => lxapp::CloseReason::Reclaimed,
            _ => lxapp::CloseReason::Unknown,
        };
        let _ = lxapp::dispose_page_instance_by_id(page_instance_id, reason);
    }

    // A shown surface fires onShow and is not reclaimed by the dispose timer.
    fn page_visibility(&self, page_instance_id: &str, visible: bool) -> bool {
        let event = if visible {
            lxapp::PageInstanceEvent::Visible
        } else {
            lxapp::PageInstanceEvent::Hidden {
                reason: lxapp::CloseReason::Unknown,
            }
        };
        match lxapp::notify_page_instance_by_id(page_instance_id, event) {
            Ok(()) => true,
            Err(err) => {
                log::debug!(
                    "Windows surface page visibility deferred for {page_instance_id} visible={visible}: {err}"
                );
                false
            }
        }
    }

    // Without this ack, restart waits out the Closed timeout and forces a recreate.
    fn app_hidden(&self, appid: &str, session_id: u64) {
        if let Some(app) = lxapp::try_get(appid) {
            app.on_lxapp_closed(session_id);
        }
    }

    fn url_surface(&self, request: &SurfaceRequest) -> Option<WindowsUrlSurfaceWebTag> {
        resolve_url_surface(request)
    }

    fn toast_activated(&self, token: &str) {
        let _ = crate::navigation::activate_notification(token);
    }
}

fn install_runtime_events() {
    if let Err(err) = lingxia_platform::install_windows_runtime_events(Arc::new(RuntimeEvents)) {
        log::warn!("{err}");
    }
    // A URL aside's tab can be closed by the browser (its chrome, `lxdev
    // browser close`, the owner's handle): the surface it was shown in
    // closes with it, so the layout does not keep an aside with nothing in
    // it. Mirrors `LxAppSurface.closeSurfacesWhoseBrowserTabIsGone` on macOS.
    #[cfg(feature = "browser-runtime")]
    lingxia_browser::set_tab_closed_handler(Arc::new(|tab_id| {
        let _ = lingxia_platform::close_windows_url_surface_for_browser_tab(tab_id);
    }));
}

fn resolve_url_surface(request: &SurfaceRequest) -> Option<WindowsUrlSurfaceWebTag> {
    let SurfaceContent::Url { url } = &request.content else {
        return None;
    };
    // The data mode is orthogonal to browser behavior, so ephemeral (auth
    // handoff) and ordinary URL surfaces share the same tab delegate and
    // error UI.
    let data_mode = if request.ephemeral_web_data {
        WebViewDataMode::Ephemeral
    } else {
        WebViewDataMode::ProfileDefault
    };
    // With the browser engine compiled in, a URL surface is a
    // standalone managed browser tab (downloads, new-window policy:
    // a URL-callback / login tab opens the OS browser; a docked aside
    // opens a sibling aside tab) — macOS DockedBrowser parity. Without
    // it (plain builds), a browser-profile WebView2 renders the URL
    // directly.
    #[cfg(feature = "browser-runtime")]
    if let Some(resolved) = resolve_url_surface_as_browser_tab(request, url) {
        return Some(resolved);
    }
    // `teardown_surface` destroys this webview by its webtag, so no cleanup hook.
    let webtag = WebTag::new(&request.app_id, url, Some(request.owner_session_id));
    let load_url = url.clone();
    let url_callback = request.url_callback;
    let app_id = request.app_id.clone();
    let session_id = request.owner_session_id;
    let session = lingxia_webview::WebViewBuilder::browser_tab(webtag)
        .data_mode(data_mode)
        .on_navigation(move |request| url_surface_navigation_policy(url_callback, &request.url))
        .on_new_window(move |url| {
            url_surface_new_window_policy(url_callback, url, |url| {
                if let Some(app) = lxapp::try_get(&app_id) {
                    lingxia_platform::traits::links::open_url_detached(
                        app.platform.clone(),
                        OpenUrlRequest {
                            owner_appid: app_id.clone(),
                            owner_session_id: session_id,
                            url: url.to_string(),
                            target: OpenUrlTarget::External,
                        },
                    );
                }
            })
        })
        .create();
    std::mem::drop(crate::task::spawn(async move {
        match session.wait_ready().await {
            Ok(webview) => {
                if let Err(err) = webview.load_url(&load_url) {
                    log::error!("URL surface failed to load {load_url}: {err}");
                }
            }
            Err(err) => log::error!("URL surface webview create failed for {load_url}: {err}"),
        }
    }));
    Some(WindowsUrlSurfaceWebTag {
        app_id: request.app_id.clone(),
        path: url.clone(),
        session_id: request.owner_session_id,
        cleanup: None,
        browser_tab_id: None,
    })
}

fn url_uses_scheme(url: &str, expected: &str) -> bool {
    url.trim()
        .split_once(':')
        .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case(expected))
}

fn url_surface_navigation_policy(url_callback: bool, url: &str) -> NavigationPolicy {
    if url_callback && url_uses_scheme(url, "file") {
        NavigationPolicy::Cancel
    } else {
        NavigationPolicy::Allow
    }
}

fn url_surface_new_window_policy(
    url_callback: bool,
    url: &str,
    open_external: impl FnOnce(&str),
) -> NewWindowPolicy {
    // NewWindowRequested does not pass through the navigation handler.
    if url_callback && url_surface_navigation_policy(url_callback, url) == NavigationPolicy::Allow {
        open_external(url);
    }
    NewWindowPolicy::Cancel
}

#[cfg(feature = "browser-runtime")]
fn resolve_url_surface_as_browser_tab(
    request: &SurfaceRequest,
    url: &str,
) -> Option<WindowsUrlSurfaceWebTag> {
    // A tab moved in from the main area is shown as it is, looked up by its
    // runtime id: the core already docked it, so nothing opens or loads.
    let tab_id = match request.browser_tab_id.as_deref() {
        Some(adopted) => {
            if !(lingxia_browser::tab_exists(adopted)
                && lingxia_browser::tab_is_standalone(adopted))
            {
                log::warn!("URL surface cannot adopt browser tab {adopted}: not docked");
                return None;
            }
            adopted.to_string()
        }
        None => crate::browser::open_standalone_for_app(
            &request.app_id,
            request.owner_session_id,
            url,
            None,
            request.ephemeral_web_data,
            request.url_callback,
        )
        .inspect_err(|err| log::warn!("URL surface browser tab failed for {url}: {err}"))
        .ok()?,
    };
    let tab = crate::browser::tab_summary(&tab_id)?;
    let close_tab_id = tab_id.clone();
    Some(WindowsUrlSurfaceWebTag {
        app_id: crate::browser::APP_ID.to_string(),
        path: tab.path,
        session_id: tab.session_id,
        cleanup: Some(Arc::new(move || {
            let _ = crate::browser::close(&close_tab_id);
        })),
        browser_tab_id: Some(tab_id),
    })
}

fn on_webview_visibility_changed(webtag: &WebTag, visible: bool) {
    let (appid, path) = webtag.extract_parts();
    if appid.is_empty() || path.is_empty() {
        return;
    }

    // A departing WebView can report Hidden after another instance of the
    // same route is presented. Resolve the full tag (instance + session),
    // otherwise that late event pauses the new page's Logic.
    let has_page_instance = webtag.page_instance_id().is_some();
    let page_visibility = if has_page_instance {
        lxapp::notify_page_host_visibility_by_webtag(&appid, webtag.key(), visible)
    } else {
        lxapp::notify_page_host_visibility(&appid, &path, visible)
    };
    if let Err(ref err) = page_visibility {
        log::debug!(
            "Windows page visibility event ignored for {} visible={}: {}",
            webtag,
            visible,
            err
        );
    }
    // Only an accepted instance event can add an app-visible key. Hidden
    // always clears its own session's key, even after its page was removed.
    if visible && has_page_instance && !matches!(page_visibility, Ok(true)) {
        return;
    }

    if update_app_visible_webtags(&appid, webtag.key(), visible).is_some() {
        settle_app_visibility((appid, webtag.session_id()));
    }
}

/// A page switch hides the outgoing page before showing the incoming one, and
/// a minimize can bounce through hide, show, hide; Logic sees one transition.
const APP_VISIBILITY_SETTLE: std::time::Duration = std::time::Duration::from_millis(250);

/// The (app, session) pairs Logic was last told are visible.
static WINDOWS_APP_REPORTED_VISIBLE: LazyLock<Mutex<HashSet<AppVisibilityKey>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

fn settle_app_visibility(key: AppVisibilityKey) {
    static DIRTY: std::sync::OnceLock<std::sync::mpsc::Sender<AppVisibilityKey>> =
        std::sync::OnceLock::new();
    let sender = DIRTY.get_or_init(|| {
        let (sender, receiver) = std::sync::mpsc::channel::<AppVisibilityKey>();
        std::thread::Builder::new()
            .name("lingxia-app-visibility".to_string())
            .spawn(move || {
                while let Ok(first) = receiver.recv() {
                    let mut dirty = HashSet::from([first]);
                    while let Ok(key) = receiver.recv_timeout(APP_VISIBILITY_SETTLE) {
                        dirty.insert(key);
                    }
                    for ((appid, session), visible) in settled_app_visibility(dirty) {
                        let result = match session {
                            Some(session) => lxapp::notify_lxapp_host_visibility_by_session(
                                &appid, session, visible,
                            ),
                            None => lxapp::notify_lxapp_host_visibility(&appid, visible),
                        };
                        if let Err(err) = result {
                            log::debug!(
                                "Windows app visibility event ignored for {appid} visible={visible}: {err}"
                            );
                        }
                    }
                }
            })
            .expect("Windows app visibility worker");
        sender
    });
    let _ = sender.send(key);
}

/// The transitions between what Logic was last told and what is on screen now.
fn settled_app_visibility(dirty: HashSet<AppVisibilityKey>) -> Vec<(AppVisibilityKey, bool)> {
    let (Ok(visible_webtags), Ok(mut reported)) = (
        WINDOWS_APP_VISIBLE_WEBTAGS.lock(),
        WINDOWS_APP_REPORTED_VISIBLE.lock(),
    ) else {
        return Vec::new();
    };
    dirty
        .into_iter()
        .filter_map(|key| {
            let visible = visible_webtags.contains_key(&key);
            let changed = if visible {
                reported.insert(key.clone())
            } else {
                reported.remove(&key)
            };
            changed.then_some((key, visible))
        })
        .collect()
}

fn update_app_visible_webtags(appid: &str, webtag_key: &str, visible: bool) -> Option<bool> {
    let Ok(mut visible_webtags) = WINDOWS_APP_VISIBLE_WEBTAGS.lock() else {
        return None;
    };
    let key = (appid.to_string(), WebTag::from(webtag_key).session_id());
    let webtags = visible_webtags.entry(key.clone()).or_default();
    let was_visible = !webtags.is_empty();
    if visible {
        webtags.insert(webtag_key.to_string());
    } else {
        webtags.remove(webtag_key);
    }
    let is_visible = !webtags.is_empty();
    if !is_visible {
        visible_webtags.remove(&key);
    }
    (was_visible != is_visible).then_some(is_visible)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_surface_new_windows_enforce_file_policy_before_os_handoff() {
        for (callback, url, expected) in [
            (true, "file:///C:/Temp/report.html", false),
            (true, " FILE:/C:/Temp/report.html", false),
            (true, "https://example.com/terms", true),
            (true, "feishu://authorize", true),
            (false, "https://example.com/terms", false),
        ] {
            let mut opened = None;
            let policy = url_surface_new_window_policy(callback, url, |target| {
                opened = Some(target.to_string());
            });
            assert_eq!(policy, NewWindowPolicy::Cancel);
            assert_eq!(opened.as_deref(), expected.then_some(url));
        }
    }

    #[test]
    fn app_visibility_is_aggregated_across_webtags() {
        assert_eq!(
            update_app_visible_webtags("app", "app:main", true),
            Some(true)
        );
        assert_eq!(update_app_visible_webtags("app", "app:panel", true), None);
        assert_eq!(update_app_visible_webtags("app", "app:panel", false), None);
        assert_eq!(
            update_app_visible_webtags("app", "app:main", false),
            Some(false)
        );
    }

    #[test]
    fn a_hide_undone_before_it_settles_reaches_no_one() {
        let key = ("settle-test".to_string(), Some(1));
        update_app_visible_webtags("settle-test", "settle-test:a#1", true);
        assert_eq!(
            settled_app_visibility(HashSet::from([key.clone()])),
            vec![(key.clone(), true)]
        );
        // A page switch: the outgoing page hides before the incoming one shows.
        update_app_visible_webtags("settle-test", "settle-test:a#1", false);
        update_app_visible_webtags("settle-test", "settle-test:b#1", true);
        assert_eq!(settled_app_visibility(HashSet::from([key.clone()])), vec![]);
        update_app_visible_webtags("settle-test", "settle-test:b#1", false);
        assert_eq!(
            settled_app_visibility(HashSet::from([key.clone()])),
            vec![(key, false)]
        );
    }

    #[test]
    fn app_visibility_is_scoped_to_the_originating_session() {
        let app = "session-visibility-test";
        assert_eq!(
            update_app_visible_webtags(app, "session-visibility-test:main#1", true),
            Some(true)
        );
        assert_eq!(
            update_app_visible_webtags(app, "session-visibility-test:main#2", true),
            Some(true)
        );
        assert_eq!(
            update_app_visible_webtags(app, "session-visibility-test:main#1", false),
            Some(false)
        );
        assert_eq!(
            update_app_visible_webtags(app, "session-visibility-test:panel#2", true),
            None
        );
        assert_eq!(
            update_app_visible_webtags(app, "session-visibility-test:main#2", false),
            None
        );
        assert_eq!(
            update_app_visible_webtags(app, "session-visibility-test:panel#2", false),
            Some(false)
        );
    }

    #[test]
    fn standard_url_surface_policy_keeps_file_for_browsers_only() {
        assert_eq!(
            url_surface_navigation_policy(false, "file:///C:/Temp/report.html"),
            NavigationPolicy::Allow
        );
        assert_eq!(
            url_surface_navigation_policy(true, "FILE:/C:/Temp/report.html"),
            NavigationPolicy::Cancel
        );
        assert_eq!(
            url_surface_navigation_policy(true, "http://127.0.0.1:18080/authorize"),
            NavigationPolicy::Allow
        );
    }
}
