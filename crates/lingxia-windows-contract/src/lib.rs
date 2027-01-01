//! Windows host UI contract shared by the Rust Windows SDK pieces.
//!
//! This crate intentionally contains no Win32 window implementation. The
//! implementation belongs to `lingxia-windows-sdk`.
//!
//! The crate is Windows-only; off-Windows it compiles to nothing so a
//! `cargo *(--workspace)` on other hosts neither pulls the `windows` crate
//! nor lints Win32 contracts that can't exist there.
#![cfg(windows)]

use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use lingxia_webview::{WebTag, WebViewError};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::HDC;

type StdResult<T, E = WebViewError> = std::result::Result<T, E>;

pub type HostWindowCreatedHandler = Arc<dyn Fn(isize) + Send + Sync>;
pub type CloseHandler = Arc<dyn Fn() + Send + Sync>;
pub type ChromeEventHandler = Arc<dyn Fn(WindowsChromeCommand) + Send + Sync>;
pub type WebViewVisibilityHandler = Arc<dyn Fn(&WebTag, bool) + Send + Sync>;
pub type HostWindowSeenHandler = Arc<dyn Fn(bool) + Send + Sync>;
pub type WindowsHostPanelInputHandler = Arc<dyn Fn(WindowsHostPanelKeyEvent) -> bool + Send + Sync>;

static DEFAULT_WINDOW_SIZE: OnceLock<(i32, i32)> = OnceLock::new();
static BACKEND: OnceLock<Arc<dyn WindowsHostBackend>> = OnceLock::new();
static CLOSE_HANDLERS: OnceLock<Mutex<HashMap<String, CloseHandler>>> = OnceLock::new();
static CHROME_HANDLERS: OnceLock<Mutex<HashMap<String, ChromeEventHandler>>> = OnceLock::new();
static VISIBILITY_HANDLER: OnceLock<Mutex<Option<WebViewVisibilityHandler>>> = OnceLock::new();
static HOST_WINDOW_SEEN_HANDLER: OnceLock<HostWindowSeenHandler> = OnceLock::new();
static HOST_WINDOW_CREATED_HANDLERS: OnceLock<Mutex<Vec<HostWindowCreatedHandler>>> =
    OnceLock::new();
static HOST_PANEL_INPUT_HANDLERS: OnceLock<Mutex<HashMap<String, WindowsHostPanelInputHandler>>> =
    OnceLock::new();
static WINDOW_LAYOUTS: OnceLock<Mutex<HashMap<String, WindowsWindowLayout>>> = OnceLock::new();
static WINDOWS_CHROME_RENDERER: OnceLock<Mutex<Option<Arc<dyn WindowsChromeRenderer>>>> =
    OnceLock::new();
static ASIDE_PANEL_TABS: OnceLock<Mutex<HashMap<String, Vec<WindowsAsidePanelTab>>>> =
    OnceLock::new();
static ASIDE_PANEL_NAVIGATION: OnceLock<Mutex<HashMap<String, WindowsAsidePanelNavigation>>> =
    OnceLock::new();
static ASIDE_PANEL_TABBARS: OnceLock<Mutex<HashMap<String, WindowsAsidePanelTabBar>>> =
    OnceLock::new();
static ASIDE_PANEL_COLLAPSED: OnceLock<Mutex<HashMap<String, WindowsPanelPosition>>> =
    OnceLock::new();
static ASIDE_PANEL_MAXIMIZED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static ASIDE_PANEL_EVENT_HANDLER: OnceLock<Mutex<Option<WindowsAsidePanelEventHandler>>> =
    OnceLock::new();

/// One tab in a docked aside slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsAsidePanelTab {
    pub surface_id: String,
    pub title: String,
    pub active: bool,
    /// A URL tab of the side panel (navigation chrome, favicon); false for
    /// an lxapp child.
    pub browser: bool,
}

/// The navigation bar an lxapp aside slot shows under its tab strip, for the
/// page its active child shows. Absent when that page needs none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsAsidePanelNavigation {
    pub title: String,
    /// 0xRRGGBB.
    pub background_color: u32,
    /// 0xRRGGBB.
    pub text_color: u32,
    pub show_back_button: bool,
    pub show_home_button: bool,
    /// The page sets `pullToRefresh` in its config.
    pub show_refresh_button: bool,
}

/// The tabBar of the lxapp an aside slot shows, drawn as a row of page tabs
/// under its navigation bar: asides never enter the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsAsidePanelTabBar {
    /// `(index in lxapp.json, label)` of each item this host shows.
    pub items: Vec<(i32, String)>,
    pub selected_index: i32,
    /// Declared `tabBar.style` colours (`0xRRGGBB`); `None` keeps the shell
    /// palette's, as the sidebar maps them.
    pub color: Option<u32>,
    pub selected_color: Option<u32>,
}

/// Chrome events from a docked aside slot, routed back to the owner of the
/// addressed browser, lxapp, or native slot.
#[derive(Debug, Clone)]
pub enum WindowsAsidePanelEvent {
    TabClick {
        panel_id: String,
        surface_id: String,
    },
    TabClose {
        panel_id: String,
        surface_id: String,
    },
    /// Put the whole slot away without closing anything in it.
    Collapse {
        panel_id: String,
    },
    /// Cover the main area with the slot, or restore it. The role is unchanged.
    ToggleMaximize {
        panel_id: String,
    },
    /// The collapsed slot's edge handle: bring the region back.
    Restore {
        panel_id: String,
    },
    /// The lxapp slot's navigation bar Home button.
    NavHome {
        panel_id: String,
    },
    /// The lxapp slot's navigation bar Refresh button: the page's
    /// pull-down refresh, not a WebView reload.
    NavRefresh {
        panel_id: String,
    },
    /// A segment of the lxapp slot's tabBar row, by its `lxapp.json` index.
    TabBarClick {
        panel_id: String,
        index: i32,
    },
    NavBack {
        panel_id: String,
    },
    NavForward {
        panel_id: String,
    },
    NavReload {
        panel_id: String,
    },
}

pub type WindowsAsidePanelEventHandler = Arc<dyn Fn(WindowsAsidePanelEvent) + Send + Sync>;

/// Stable panel id of the side panel slot (one per window): lxapp pages and
/// URL tabs share it, in open order, under one header strip.
pub const ASIDE_PANEL_ID: &str = "lx.aside-panel";

/// Publishes the tab strip of an aside browser panel; an empty list removes
/// it (the panel then falls back to non-tabbed chrome).
pub fn set_aside_panel_tabs(panel_id: &str, tabs: Vec<WindowsAsidePanelTab>) {
    let registry = ASIDE_PANEL_TABS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut registry) = registry.lock() {
        if tabs.is_empty() {
            registry.remove(panel_id);
        } else {
            registry.insert(panel_id.to_string(), tabs);
        }
    }
}

pub fn aside_panel_tabs(panel_id: &str) -> Vec<WindowsAsidePanelTab> {
    ASIDE_PANEL_TABS
        .get()
        .and_then(|registry| registry.lock().ok())
        .and_then(|registry| registry.get(panel_id).cloned())
        .unwrap_or_default()
}

/// Publishes the navigation bar of an lxapp aside panel; `None` removes it.
/// Returns whether anything changed, so callers re-layout only then.
pub fn set_aside_panel_navigation(
    panel_id: &str,
    navigation: Option<WindowsAsidePanelNavigation>,
) -> bool {
    let registry = ASIDE_PANEL_NAVIGATION.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut registry) = registry.lock() else {
        return false;
    };
    match navigation {
        Some(navigation) => {
            registry.insert(panel_id.to_string(), navigation.clone()) != Some(navigation)
        }
        None => registry.remove(panel_id).is_some(),
    }
}

/// Publishes the tabBar row of an lxapp aside panel; `None` removes it.
/// Returns whether anything changed.
pub fn set_aside_panel_tabbar(panel_id: &str, tabbar: Option<WindowsAsidePanelTabBar>) -> bool {
    let registry = ASIDE_PANEL_TABBARS.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut registry) = registry.lock() else {
        return false;
    };
    match tabbar {
        Some(tabbar) => registry.insert(panel_id.to_string(), tabbar.clone()) != Some(tabbar),
        None => registry.remove(panel_id).is_some(),
    }
}

pub fn aside_panel_tabbar(panel_id: &str) -> Option<WindowsAsidePanelTabBar> {
    ASIDE_PANEL_TABBARS
        .get()
        .and_then(|registry| registry.lock().ok())
        .and_then(|registry| registry.get(panel_id).cloned())
}

pub fn aside_panel_navigation(panel_id: &str) -> Option<WindowsAsidePanelNavigation> {
    ASIDE_PANEL_NAVIGATION
        .get()
        .and_then(|registry| registry.lock().ok())
        .and_then(|registry| registry.get(panel_id).cloned())
}

/// Mirrors the core's slot maximize onto the aside panel id, so its strip
/// draws the restore glyph.
pub fn set_aside_panel_maximized(panel_id: &str, maximized: bool) {
    let registry = ASIDE_PANEL_MAXIMIZED.get_or_init(|| Mutex::new(HashSet::new()));
    if let Ok(mut registry) = registry.lock() {
        if maximized {
            registry.insert(panel_id.to_string());
        } else {
            registry.remove(panel_id);
        }
    }
}

/// Records that an aside slot is collapsed with content still in it, at
/// `edge`, so the shell keeps a handle there to bring it back; `None` clears
/// it. Returns whether anything changed.
pub fn set_aside_panel_collapsed(panel_id: &str, edge: Option<WindowsPanelPosition>) -> bool {
    let registry = ASIDE_PANEL_COLLAPSED.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut registry) = registry.lock() else {
        return false;
    };
    match edge {
        Some(edge) => registry.insert(panel_id.to_string(), edge) != Some(edge),
        None => registry.remove(panel_id).is_some(),
    }
}

/// Collapsed aside slots with content, by panel id, in a stable order.
pub fn collapsed_aside_panels() -> Vec<(String, WindowsPanelPosition)> {
    let mut out: Vec<_> = ASIDE_PANEL_COLLAPSED
        .get()
        .and_then(|registry| registry.lock().ok())
        .map(|registry| {
            registry
                .iter()
                .map(|(id, edge)| (id.clone(), *edge))
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|left, right| left.0.cmp(&right.0));
    out
}

pub fn aside_panel_maximized(panel_id: &str) -> bool {
    ASIDE_PANEL_MAXIMIZED
        .get()
        .and_then(|registry| registry.lock().ok())
        .is_some_and(|registry| registry.contains(panel_id))
}

pub fn set_windows_aside_panel_event_handler(handler: WindowsAsidePanelEventHandler) {
    let slot = ASIDE_PANEL_EVENT_HANDLER.get_or_init(|| Mutex::new(None));
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(handler);
    }
}

/// Routes a chrome event to the aside-panel handler; `false` when none is
/// installed.
pub fn dispatch_windows_aside_panel_event(event: WindowsAsidePanelEvent) -> bool {
    let handler = ASIDE_PANEL_EVENT_HANDLER
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|slot| slot.clone());
    let Some(handler) = handler else {
        return false;
    };
    handler(event);
    true
}

fn unsupported_operation<T>(operation: &str) -> StdResult<T> {
    Err(WebViewError::WebView(format!(
        "Windows host backend does not support {operation}"
    )))
}

/// Where in its area a float lies and how large it is, in logical pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WindowsFloatPlacement {
    /// 0 when the opener named none; then the ratio counts, then `default_size`.
    pub width: f64,
    pub height: f64,
    /// Shares of the area, 0 for none.
    pub width_ratio: f64,
    pub height_ratio: f64,
    /// 0 center, 1 bottom, 2 left, 3 right, 4 top.
    pub position: u8,
    /// Width and height; a smaller area wins.
    pub min_size: [f64; 2],
    pub default_size: [f64; 2],
}

/// Host callbacks implemented by the window owner.
///
/// Every hook has a conservative default so a custom host can opt into only the
/// capabilities it actually orchestrates. For example, a host that wants the
/// SDK-managed native view components usually starts with
/// `find_webview_content_window` and `post_to_window_thread`, then adds panel or
/// shell integration as needed.
pub trait WindowsHostBackend: Send + Sync {
    fn show_webview_as_panel(
        &self,
        _webtag: &WebTag,
        _title: &str,
        _panel_id: &str,
    ) -> StdResult<()> {
        unsupported_operation("show_webview_as_panel")
    }

    fn show_webview_as_adaptive_panel(
        &self,
        _webtag: &WebTag,
        _title: &str,
        _panel_id: &str,
        _position: WindowsPanelPosition,
        _preferred_size: Option<i32>,
    ) -> StdResult<()> {
        unsupported_operation("show_webview_as_adaptive_panel")
    }

    fn show_webview_as_overlay_panel(
        &self,
        _webtag: &WebTag,
        _title: &str,
        _panel_id: &str,
        _position: WindowsPanelPosition,
    ) -> StdResult<()> {
        unsupported_operation("show_webview_as_overlay_panel")
    }

    fn present_webview_in_active_group(&self, _webtag: &WebTag) -> StdResult<()> {
        unsupported_operation("present_webview_in_active_group")
    }

    fn active_host_window_is_device_framed(&self) -> bool {
        false
    }

    fn active_host_window_webtag_key(&self) -> Option<String> {
        None
    }

    /// The main shell window: the one a user sees as the app, not a parked page parent.
    fn primary_host_window(&self) -> Option<isize> {
        None
    }

    /// The user acted on something of the app outside its windows, such as a notification: what
    /// the app shows next may bring its window back and in front.
    fn user_acted_outside(&self) {}

    /// The main page card of host window `hwnd` in client pixels as `[left, top, width,
    /// height]`, navigation bar included, with its corner radii: what a window overlay covers.
    fn presentation_region(&self, _hwnd: isize) -> Option<([i32; 4], [i32; 4])> {
        None
    }

    /// Host window `hwnd`'s client area under its title bar's controls, in the same form: what
    /// a window-wide overlay (the media preview) covers.
    fn window_region(&self, _hwnd: isize) -> Option<([i32; 4], [i32; 4])> {
        None
    }

    /// Whether the user can get at `window`, a host window or one inside or over it. False
    /// behind a cover, where the mouse and the keyboard do not go either.
    fn within_reach(&self, _window: isize) -> bool {
        true
    }

    /// Escape in `window`, a host window or one inside or over it, that nothing there used: it
    /// closes the front float if a press beside it would.
    fn close_front_float(&self, _window: isize) -> bool {
        false
    }

    /// Alt+Left in `window`, a host window or a page in it, that nothing there used: the page's
    /// own lxapp goes a page back. False when that page offers no Back.
    fn go_back(&self, _window: isize) -> bool {
        false
    }

    fn present_webview_as_group_main(&self, _webtag: &WebTag, _group_key: String) -> StdResult<()> {
        unsupported_operation("present_webview_as_group_main")
    }

    /// Present a float over the main content, or over the region `anchor` is shown in (an aside
    /// panel). One that is up only takes the placement; one that was hidden comes back.
    fn present_float(
        &self,
        _webtag: &WebTag,
        _placement: WindowsFloatPlacement,
        _anchor: Option<&WebTag>,
    ) -> StdResult<()> {
        unsupported_operation("present_float")
    }

    /// Present a plugin's cover or drawer: a float over the host's whole window, sidebar and
    /// title bar included, that keeps the user from everything behind it.
    fn present_over_window(
        &self,
        webtag: &WebTag,
        placement: WindowsFloatPlacement,
    ) -> StdResult<()> {
        self.present_float(webtag, placement, None)
    }

    /// The address a float shows has something to see. A page tells this by itself.
    fn float_content_drawn(&self, _webtag: &WebTag) {}

    /// The floats as they lie over each other, the lowest first.
    fn order_floats(&self, _floats: &[WebTag]) {}

    /// Move keyboard focus into a shown WebView's content.
    fn focus_webview_content(&self, _webtag: &WebTag) {}

    /// Move keyboard focus into the active host window's main page.
    fn focus_active_main_webview(&self) {}

    fn configure_webview_surface_interaction(
        &self,
        _webtag: &WebTag,
        _close_button: bool,
        _dismiss_on_outside: bool,
        _modal: bool,
    ) -> StdResult<()> {
        unsupported_operation("configure_webview_surface_interaction")
    }

    fn resize_host_window_content(
        &self,
        _webtag: &WebTag,
        _width: i32,
        _height: i32,
    ) -> StdResult<()> {
        unsupported_operation("resize_host_window_content")
    }

    fn restore_presented_group_main(&self) -> StdResult<()> {
        unsupported_operation("restore_presented_group_main")
    }

    fn show_interactive_host_panel(
        &self,
        _panel_id: &str,
        _title: &str,
        _body: &str,
        _position: WindowsPanelPosition,
    ) -> StdResult<()> {
        unsupported_operation("show_interactive_host_panel")
    }

    fn hide_host_panel(&self, _panel_id: &str) -> StdResult<()> {
        unsupported_operation("hide_host_panel")
    }

    /// Drop the panel registration of `webtag` without hiding or destroying
    /// its WebView, which is about to be presented as a main.
    fn release_webview_panel(&self, _webtag: &WebTag) -> bool {
        false
    }

    /// Hide the exclusive-tray flyout if it is showing.
    fn hide_exclusive_tray_popover(&self) -> bool {
        false
    }

    /// Show the exclusive-tray flyout next to the notify icon.
    fn show_exclusive_tray_popover(&self) -> bool {
        false
    }

    fn update_host_panel_body(&self, _panel_id: &str, _body: &str) -> StdResult<()> {
        unsupported_operation("update_host_panel_body")
    }

    fn set_host_panel_tabs(&self, _panel_id: &str, _tabs: Vec<WindowsHostPanelTab>) -> bool {
        false
    }

    fn set_host_panel_maximized(&self, _panel_id: &str, _maximized: bool) -> bool {
        false
    }

    fn invalidate_host_panel(&self, _panel_id: &str) -> bool {
        false
    }

    fn is_panel_visible(&self, _panel_id: &str) -> bool {
        false
    }

    fn find_webview_content_window(&self, _webtag: &WebTag) -> Option<WindowsWebViewContentWindow> {
        None
    }

    /// A page's top layer (an open dialog) opened or closed: the host's bars go under it.
    fn set_webview_top_layer(&self, _webtag: &WebTag, _modal: bool) {}

    /// A page failed and shows its recovery panel, which nothing drawn will follow by itself.
    fn webview_failed(&self, _webtag: &WebTag) {}

    fn webview_window_snapshot(&self, _webtag: &WebTag) -> StdResult<WindowsWebViewWindowSnapshot> {
        unsupported_operation("webview_window_snapshot")
    }

    fn show_webview_window(
        &self,
        _webtag: &WebTag,
        _title: &str,
        _activate: bool,
    ) -> StdResult<()> {
        unsupported_operation("show_webview_window")
    }

    fn show_webview_window_with_content_size(
        &self,
        _webtag: &WebTag,
        _title: &str,
        _activate: bool,
        _width: Option<i32>,
        _height: Option<i32>,
    ) -> StdResult<()> {
        unsupported_operation("show_webview_window_with_content_size")
    }

    /// `full_chrome` runs the page to the window edge while the system keeps
    /// minimize, maximize, resize, and drag.
    fn show_webview_window_with_chrome(
        &self,
        _webtag: &WebTag,
        _title: &str,
        _activate: bool,
        _width: Option<i32>,
        _height: Option<i32>,
        _full_chrome: bool,
    ) -> StdResult<()> {
        unsupported_operation("show_webview_window_with_chrome")
    }

    /// `wanted` is asked again just before the swap: a navigation a newer one in the same
    /// session superseded while it waited (on the outgoing page's snapshot) presents nothing.
    fn navigate_webview_window(
        &self,
        _webtag: &WebTag,
        _title: &str,
        _activate: bool,
        _animation: WindowsNavAnimation,
        _wanted: &dyn Fn() -> bool,
    ) -> StdResult<()> {
        unsupported_operation("navigate_webview_window")
    }

    fn hide_webview_window(&self, _webtag: &WebTag) -> StdResult<()> {
        unsupported_operation("hide_webview_window")
    }

    fn request_host_window_layout(&self, _window: WindowsHostWindow) -> bool {
        false
    }

    fn active_content_screen_rect(&self) -> Option<WindowsContentRect> {
        None
    }

    fn post_to_window_thread(&self, _window: isize, _callback: Box<dyn FnOnce() + Send>) -> bool {
        false
    }

    fn sync_webview_window_layout(&self, _webtag: &WebTag) {}

    /// Repaints an aside panel's chrome after a tab-strip change that leaves
    /// the attached layout untouched (e.g. an inactive tab closed).
    fn refresh_aside_panel(&self, _panel_id: &str) {}
}

pub fn refresh_aside_panel(panel_id: &str) {
    if let Ok(backend) = backend() {
        backend.refresh_aside_panel(panel_id);
    }
}

pub fn set_windows_host_backend(backend: Arc<dyn WindowsHostBackend>) {
    if BACKEND.set(backend).is_err() {
        log::warn!("Windows host backend is already installed; ignoring replacement");
    }
}

/// See [`WindowsHostBackend::presentation_region`]; `None` without a shell.
pub fn presentation_region(hwnd: isize) -> Option<([i32; 4], [i32; 4])> {
    BACKEND.get()?.presentation_region(hwnd)
}

/// See [`WindowsHostBackend::window_region`]; `None` without a shell, which covers the window.
pub fn window_region(hwnd: isize) -> Option<([i32; 4], [i32; 4])> {
    BACKEND.get()?.window_region(hwnd)
}

/// See [`WindowsHostBackend::within_reach`].
pub fn within_reach(window: isize) -> bool {
    BACKEND
        .get()
        .is_none_or(|backend| backend.within_reach(window))
}

/// See [`WindowsHostBackend::close_front_float`].
pub fn close_front_float(window: isize) -> bool {
    BACKEND
        .get()
        .is_some_and(|backend| backend.close_front_float(window))
}

/// See [`WindowsHostBackend::go_back`].
pub fn go_back(window: isize) -> bool {
    BACKEND.get().is_some_and(|backend| backend.go_back(window))
}

fn backend() -> StdResult<&'static Arc<dyn WindowsHostBackend>> {
    BACKEND
        .get()
        .ok_or_else(|| WebViewError::WebView("Windows host backend is not installed".to_string()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
/// A rectangle of a host window whose pixels the compositor owns, not GDI.
///
/// `BitBlt` cannot see DirectComposition content, so anything drawn that way —
/// WebView2 surfaces, the terminal grid — has to hand its pixels to the
/// screenshot path or it is simply missing from every capture.
pub struct WindowsSurfaceCapture {
    /// Top-left in the host window's client coordinates.
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Row-major BGRA, `width * height * 4` bytes.
    pub pixels: Vec<u8>,
}

type SurfaceCaptureProvider = fn(usize) -> Vec<WindowsSurfaceCapture>;

static SURFACE_CAPTURE_PROVIDERS: OnceLock<Mutex<Vec<SurfaceCaptureProvider>>> = OnceLock::new();

fn surface_capture_providers() -> &'static Mutex<Vec<SurfaceCaptureProvider>> {
    SURFACE_CAPTURE_PROVIDERS.get_or_init(|| Mutex::new(Vec::new()))
}

/// Offer composited pixels to screenshots. Called once per renderer.
pub fn register_surface_capture_provider(provider: SurfaceCaptureProvider) {
    if let Ok(mut providers) = surface_capture_providers().lock() {
        providers.push(provider);
    }
}

/// Every composited rectangle in `window_id`, for the screenshot path.
pub fn surface_captures(window_id: usize) -> Vec<WindowsSurfaceCapture> {
    let providers = match surface_capture_providers().lock() {
        Ok(providers) => providers.clone(),
        Err(_) => return Vec::new(),
    };
    providers
        .into_iter()
        .flat_map(|provider| provider(window_id))
        .collect()
}

pub struct WindowsWebViewWindowSnapshot {
    pub window_id: usize,
    pub webtag_key: String,
    pub visible: bool,
    /// The controller is painted. False when a maximized slot covers this
    /// WebView: the page stays lifecycle-visible, but a screenshot must not
    /// paste its CapturePreview over the overlay.
    pub on_screen: bool,
    pub window_left: i32,
    pub window_top: i32,
    pub window_width: i32,
    pub window_height: i32,
    pub content_left: i32,
    pub content_top: i32,
    pub content_width: u32,
    pub content_height: u32,
    /// Composition-clip corner radii `[tl, tr, br, bl]` of the live surface
    /// (zeros for windowed hosting), so screenshot compositing can reproduce
    /// the on-screen rounding.
    pub content_corner_radii: [i32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowsWebViewContentWindow {
    pub window: isize,
    pub content_left: i32,
    pub content_top: i32,
    pub content_width: i32,
    pub content_height: i32,
    pub scale: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindowsPanelPosition {
    Left,
    #[default]
    Right,
    Top,
    Bottom,
}

/// The page-transition animation a `navigate` should play, mirroring the
/// `AnimationType` the core computes from the JS navigation verb (forward slide
/// for `navigateTo`, backward slide for `navigateBack`, none for
/// `redirectTo`/`switchTab`/`reLaunch`). Kept as a contract-local enum so this
/// crate needs no dependency on `lingxia-platform`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindowsNavAnimation {
    #[default]
    None,
    Forward,
    Backward,
}

#[derive(Clone, Default)]
pub struct WindowsWindowLayout {
    payload: Option<Arc<dyn Any + Send + Sync>>,
}

impl std::fmt::Debug for WindowsWindowLayout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WindowsWindowLayout")
            .field("has_payload", &self.payload.is_some())
            .finish()
    }
}

impl WindowsWindowLayout {
    pub fn new<T>(payload: T) -> Self
    where
        T: Any + Send + Sync + 'static,
    {
        Self {
            payload: Some(Arc::new(payload)),
        }
    }

    pub fn empty() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.payload.is_none()
    }

    pub fn downcast_ref<T>(&self) -> Option<&T>
    where
        T: Any + 'static,
    {
        self.payload.as_deref()?.downcast_ref::<T>()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsHostPanelTab {
    pub id: u64,
    pub title: String,
    pub active: bool,
    /// Drawn before the title.
    pub status: Option<WindowsHostPanelTabStatus>,
    /// In percent, drawn in place of the status.
    pub progress: Option<u8>,
}

/// What a tab says of the programs in it, in the order they matter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WindowsHostPanelTabStatus {
    Working,
    Attention,
    Done,
    Error,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsHostPanelContent {
    pub title: Option<String>,
    pub body: Option<String>,
    pub tabs: Vec<WindowsHostPanelTab>,
    pub maximized: bool,
    /// Whether the panel header exposes its expand/restore control. Native
    /// main workspaces fill the workspace by definition, so only asides show
    /// this affordance.
    pub show_maximize: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowsChromePanel {
    pub panel_id: String,
    pub webtag_key: String,
    pub title: String,
    pub rect: RECT,
    /// Top-band slice (aligned with the main navbar baseline) where a browser
    /// aside paints its address bar; `None` for panels with no band header.
    pub header_rect: Option<RECT>,
    /// Gutter between this panel and the neighboring workspace region. It is
    /// both the resize hit target and the exposed first-layer shell surface.
    pub resize_handle: Option<RECT>,
    pub host_content: Option<WindowsHostPanelContent>,
    pub docked: bool,
    /// Covers the main workspace without reserving split space.
    pub overlay: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsChromePanelLayoutInput {
    pub panel_id: String,
    pub webtag_key: String,
    pub position: WindowsPanelPosition,
    pub requested_size: Option<i32>,
    pub docked: bool,
    /// Cover the host workspace without consuming main layout space.
    pub overlay: bool,
    pub maximized: bool,
    /// Occupies the active main workspace (after docked asides carve their slots)
    /// rather than covering the entire window workspace as a maximized aside.
    pub main_surface: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowsChromePanelLayout {
    pub panel_id: String,
    pub webtag_key: String,
    pub rect: RECT,
    /// Top-band slice for a browser aside's address bar (see
    /// [`WindowsChromePanel::header_rect`]); `None` when the panel has none.
    pub header_rect: Option<RECT>,
    pub resize_handle: Option<RECT>,
    /// Covers the main workspace without reserving split space.
    pub overlay: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowsChromeAttachedLayout {
    /// Full main region after aside arbitration, including main-owned chrome.
    pub main_region: RECT,
    /// Main WebView viewport after reserving its navigation bar.
    pub main: RECT,
    pub panels: Vec<WindowsChromePanelLayout>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowsChromeAttachedState {
    pub main_region: RECT,
    pub main: RECT,
    pub panels: Vec<WindowsChromePanel>,
}

#[derive(Debug, Clone)]
pub struct WindowsChromeState {
    pub hwnd: HWND,
    pub client: RECT,
    pub layout: WindowsWindowLayout,
    pub attached: Option<WindowsChromeAttachedState>,
    pub frame_button_hover: Option<WindowsFrameButton>,
    pub frame_button_pressed: Option<WindowsFrameButton>,
    /// Client-space cursor position while over this window's chrome; drives
    /// hover feedback (frame buttons keep their dedicated state above).
    pub cursor: Option<(i32, i32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowsFrameButton {
    Minimize,
    Maximize,
    Close,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowsChromeCommand {
    pub id: String,
    pub payload: serde_json::Value,
    pub focus: Option<String>,
    pub double_click: Option<Box<WindowsChromeCommand>>,
    pub include_screen_position: bool,
}

impl WindowsChromeCommand {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            payload: serde_json::Value::Null,
            focus: None,
            double_click: None,
            include_screen_position: false,
        }
    }

    pub fn with_payload(mut self, payload: serde_json::Value) -> Self {
        self.payload = payload;
        self
    }

    pub fn with_focus(mut self, surface_id: impl Into<String>) -> Self {
        self.focus = Some(surface_id.into());
        self
    }

    pub fn with_double_click(mut self, command: WindowsChromeCommand) -> Self {
        self.double_click = Some(Box::new(command));
        self
    }

    pub fn with_screen_position(mut self) -> Self {
        self.include_screen_position = true;
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum WindowsChromeHit {
    Caption,
    FrameButton(WindowsFrameButton),
    Focusable {
        id: String,
        context_menu: Option<WindowsChromeCommand>,
        /// Optional command invoked on left-button-down in addition to
        /// focusing the surface (e.g. focusing the terminal pane under the
        /// cursor). Carries the click's screen position when requested.
        click_command: Option<WindowsChromeCommand>,
    },
    Command(WindowsChromeCommand),
    CommandWithContext {
        command: WindowsChromeCommand,
        context_menu: WindowsChromeCommand,
    },
    Chrome,
}

/// A bottom tab bar floating over the page as a capsule, in points of the simulated screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowsTabCapsule {
    pub size: [f32; 2],
    /// From the capsule to the screen's bottom edge.
    pub bottom_gap: f32,
    /// What the page pads by to clear it.
    pub reach: f32,
    /// The selected cell in the capsule: left, top, width, height.
    pub selected: Option<[f32; 4]>,
}

pub trait WindowsChromeRenderer: Send + Sync {
    fn content_rect(&self, client: RECT, layout: &WindowsWindowLayout) -> RECT;

    /// Whether `layout` draws a tab bar along the bottom; a regular shell carries the
    /// tabs in its sidebar instead, so the page keeps no room for them.
    fn bottom_tab_bar(&self, layout: &WindowsWindowLayout) -> bool {
        let _ = layout;
        true
    }

    /// The capsule `layout` draws for that bar, whose material the page draws.
    fn tab_capsule(&self, layout: &WindowsWindowLayout) -> Option<WindowsTabCapsule> {
        let _ = layout;
        None
    }

    fn attached_layout(
        &self,
        client: RECT,
        layout: &WindowsWindowLayout,
        panels: &[WindowsChromePanelLayoutInput],
    ) -> Option<WindowsChromeAttachedLayout> {
        let _ = (client, layout, panels);
        None
    }

    fn paint(&self, hdc: HDC, state: &WindowsChromeState);

    fn paint_region(&self, hdc: HDC, state: &WindowsChromeState, invalid: RECT) {
        let _ = invalid;
        self.paint(hdc, state);
    }

    fn hit_test(&self, state: &WindowsChromeState, point: (i32, i32)) -> Option<WindowsChromeHit>;

    fn frame_button_rect(
        &self,
        state: &WindowsChromeState,
        button: WindowsFrameButton,
    ) -> Option<RECT> {
        let _ = (state, button);
        None
    }

    /// Bounding rect of the hover-highlightable element under `point`; the
    /// host invalidates the rects the cursor enters/leaves so hover feedback
    /// repaints exactly the affected element.
    fn hover_rect(&self, state: &WindowsChromeState, point: (i32, i32)) -> Option<RECT> {
        let _ = (state, point);
        None
    }

    /// Translate a wheel gesture over owner-drawn chrome into a runtime
    /// command. Returning `None` lets the host forward the gesture normally.
    fn mouse_wheel(
        &self,
        state: &WindowsChromeState,
        point: (i32, i32),
        delta: i16,
    ) -> Option<WindowsChromeCommand> {
        let _ = (state, point, delta);
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowsHostPanelKeyEvent {
    pub vk: u32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// The Windows key.
    pub meta: bool,
    pub character: Option<char>,
    /// What the key types without modifiers.
    pub base: Option<char>,
    pub repeat: bool,
    pub release: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowsHostWindow {
    pub window: isize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowsContentRect {
    pub host_window: isize,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub dpi: u32,
}

pub fn set_default_window_size(width: i32, height: i32) {
    if width > 0 && height > 0 {
        let _ = DEFAULT_WINDOW_SIZE.set((width, height));
    }
}

pub fn default_window_size() -> (i32, i32) {
    default_window_size_override().unwrap_or((1024, 768))
}

/// The logical size a host set explicitly, if any; without one the host
/// window fits its first-launch size to the monitor it opens on.
pub fn default_window_size_override() -> Option<(i32, i32)> {
    DEFAULT_WINDOW_SIZE.get().copied()
}

pub fn set_windows_chrome_renderer(renderer: Arc<dyn WindowsChromeRenderer>) {
    let slot = WINDOWS_CHROME_RENDERER.get_or_init(|| Mutex::new(None));
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(renderer);
    }
}

pub fn windows_chrome_renderer() -> Option<Arc<dyn WindowsChromeRenderer>> {
    WINDOWS_CHROME_RENDERER
        .get()
        .and_then(|renderer| renderer.lock().ok())
        .and_then(|renderer| renderer.clone())
}

pub fn set_webview_close_handler(webtag: &WebTag, handler: CloseHandler) {
    let handlers = CLOSE_HANDLERS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut handlers) = handlers.lock() {
        handlers.insert(webtag.key().to_string(), handler);
    }
}

pub fn webview_close_handler(webtag_key: &str) -> Option<CloseHandler> {
    CLOSE_HANDLERS
        .get()
        .and_then(|handlers| handlers.lock().ok())
        .and_then(|handlers| handlers.get(webtag_key).cloned())
}

pub fn set_webview_visibility_handler(handler: WebViewVisibilityHandler) {
    let slot = VISIBILITY_HANDLER.get_or_init(|| Mutex::new(None));
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(handler);
    }
}

pub fn webview_visibility_handler() -> Option<WebViewVisibilityHandler> {
    VISIBILITY_HANDLER
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|slot| slot.clone())
}

/// Hears when the main window comes into sight or leaves it: minimized, hidden, on another desktop
/// or behind the lock screen. Set once, at startup.
pub fn set_host_window_seen_handler(handler: HostWindowSeenHandler) {
    let _ = HOST_WINDOW_SEEN_HANDLER.set(handler);
}

pub fn host_window_seen_handler() -> Option<HostWindowSeenHandler> {
    HOST_WINDOW_SEEN_HANDLER.get().cloned()
}

pub fn set_webview_chrome_event_handler(webtag: &WebTag, handler: ChromeEventHandler) {
    let handlers = CHROME_HANDLERS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut handlers) = handlers.lock() {
        handlers.insert(webtag.key().to_string(), handler);
    }
}

pub fn webview_chrome_event_handler(webtag_key: &str) -> Option<ChromeEventHandler> {
    CHROME_HANDLERS
        .get()
        .and_then(|handlers| handlers.lock().ok())
        .and_then(|handlers| handlers.get(webtag_key).cloned())
}

pub fn add_host_window_created_handler(handler: HostWindowCreatedHandler) {
    let handlers = HOST_WINDOW_CREATED_HANDLERS.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(mut handlers) = handlers.lock() {
        handlers.push(handler);
    }
}

pub fn host_window_created_handlers() -> Vec<HostWindowCreatedHandler> {
    HOST_WINDOW_CREATED_HANDLERS
        .get()
        .and_then(|state| state.lock().ok())
        .map(|state| state.clone())
        .unwrap_or_default()
}

pub fn set_host_panel_input_handler(panel_id: &str, handler: WindowsHostPanelInputHandler) {
    let handlers = HOST_PANEL_INPUT_HANDLERS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut handlers) = handlers.lock() {
        handlers.insert(panel_id.to_string(), handler);
    }
}

pub fn clear_host_panel_input_handler(panel_id: &str) {
    if let Some(handlers) = HOST_PANEL_INPUT_HANDLERS.get()
        && let Ok(mut handlers) = handlers.lock()
    {
        handlers.remove(panel_id);
    }
}

pub fn host_panel_input_handler(panel_id: &str) -> Option<WindowsHostPanelInputHandler> {
    HOST_PANEL_INPUT_HANDLERS
        .get()
        .and_then(|handlers| handlers.lock().ok())
        .and_then(|handlers| handlers.get(panel_id).cloned())
}

pub fn set_webview_window_layout(webtag: &WebTag, layout: WindowsWindowLayout) -> StdResult<()> {
    let layouts = WINDOW_LAYOUTS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut layouts) = layouts.lock() {
        layouts.insert(webtag.key().to_string(), layout);
    }
    if let Ok(backend) = backend() {
        backend.sync_webview_window_layout(webtag);
    }
    Ok(())
}

pub fn current_window_layout(webtag_key: &str) -> WindowsWindowLayout {
    WINDOW_LAYOUTS
        .get()
        .and_then(|layouts| layouts.lock().ok())
        .and_then(|layouts| layouts.get(webtag_key).cloned())
        .unwrap_or_default()
}

pub fn cleanup_webview_state(webtag_key: &str) {
    if let Some(handlers) = CLOSE_HANDLERS.get()
        && let Ok(mut handlers) = handlers.lock()
    {
        handlers.remove(webtag_key);
    }
    if let Some(handlers) = CHROME_HANDLERS.get()
        && let Ok(mut handlers) = handlers.lock()
    {
        handlers.remove(webtag_key);
    }
    if let Some(layouts) = WINDOW_LAYOUTS.get()
        && let Ok(mut layouts) = layouts.lock()
    {
        layouts.remove(webtag_key);
    }
}

pub fn show_webview_as_panel(webtag: &WebTag, title: &str, panel_id: &str) -> StdResult<()> {
    backend()?.show_webview_as_panel(webtag, title, panel_id)
}

pub fn show_webview_as_adaptive_panel(
    webtag: &WebTag,
    title: &str,
    panel_id: &str,
    position: WindowsPanelPosition,
    preferred_size: Option<i32>,
) -> StdResult<()> {
    backend()?.show_webview_as_adaptive_panel(webtag, title, panel_id, position, preferred_size)
}

pub fn show_webview_as_overlay_panel(
    webtag: &WebTag,
    title: &str,
    panel_id: &str,
    position: WindowsPanelPosition,
) -> StdResult<()> {
    backend()?.show_webview_as_overlay_panel(webtag, title, panel_id, position)
}

pub fn present_webview_in_active_group(webtag: &WebTag) -> StdResult<()> {
    backend()?.present_webview_in_active_group(webtag)
}

pub fn active_host_window_is_device_framed() -> bool {
    backend()
        .map(|backend| backend.active_host_window_is_device_framed())
        .unwrap_or(false)
}

pub fn active_host_window_webtag_key() -> Option<String> {
    backend()
        .ok()
        .and_then(|backend| backend.active_host_window_webtag_key())
}

pub fn primary_host_window() -> Option<isize> {
    backend()
        .ok()
        .and_then(|backend| backend.primary_host_window())
}

pub fn user_acted_outside() {
    if let Ok(backend) = backend() {
        backend.user_acted_outside();
    }
}

pub fn present_webview_as_group_main(webtag: &WebTag, group_key: String) -> StdResult<()> {
    backend()?.present_webview_as_group_main(webtag, group_key)
}

/// See [`WindowsHostBackend::present_float`].
pub fn present_float(
    webtag: &WebTag,
    placement: WindowsFloatPlacement,
    anchor: Option<&WebTag>,
) -> StdResult<()> {
    backend()?.present_float(webtag, placement, anchor)
}

/// See [`WindowsHostBackend::present_over_window`].
pub fn present_over_window(webtag: &WebTag, placement: WindowsFloatPlacement) -> StdResult<()> {
    backend()?.present_over_window(webtag, placement)
}

/// See [`WindowsHostBackend::float_content_drawn`].
pub fn float_content_drawn(webtag: &WebTag) {
    if let Ok(backend) = backend() {
        backend.float_content_drawn(webtag);
    }
}

/// See [`WindowsHostBackend::order_floats`].
pub fn order_floats(floats: &[WebTag]) {
    if let Ok(backend) = backend() {
        backend.order_floats(floats);
    }
}

pub fn focus_webview_content(webtag: &WebTag) {
    if let Ok(backend) = backend() {
        backend.focus_webview_content(webtag);
    }
}

pub fn focus_active_main_webview() {
    if let Ok(backend) = backend() {
        backend.focus_active_main_webview();
    }
}

pub fn configure_webview_surface_interaction(
    webtag: &WebTag,
    close_button: bool,
    dismiss_on_outside: bool,
    modal: bool,
) -> StdResult<()> {
    backend()?.configure_webview_surface_interaction(
        webtag,
        close_button,
        dismiss_on_outside,
        modal,
    )
}

pub fn resize_host_window_content(webtag: &WebTag, width: i32, height: i32) -> StdResult<()> {
    backend()?.resize_host_window_content(webtag, width, height)
}

pub fn restore_presented_group_main() -> StdResult<()> {
    backend()?.restore_presented_group_main()
}

pub fn show_interactive_host_panel(
    panel_id: &str,
    title: &str,
    body: &str,
    position: WindowsPanelPosition,
) -> StdResult<()> {
    backend()?.show_interactive_host_panel(panel_id, title, body, position)
}

pub fn hide_host_panel(panel_id: &str) -> StdResult<()> {
    backend()?.hide_host_panel(panel_id)
}

pub fn release_webview_panel(webtag: &WebTag) -> bool {
    backend()
        .map(|backend| backend.release_webview_panel(webtag))
        .unwrap_or(false)
}

pub fn hide_exclusive_tray_popover() -> bool {
    backend()
        .map(|backend| backend.hide_exclusive_tray_popover())
        .unwrap_or(false)
}

pub fn show_exclusive_tray_popover() -> bool {
    backend()
        .map(|backend| backend.show_exclusive_tray_popover())
        .unwrap_or(false)
}

pub fn update_host_panel_body(panel_id: &str, body: &str) -> StdResult<()> {
    backend()?.update_host_panel_body(panel_id, body)
}

pub fn set_host_panel_tabs(panel_id: &str, tabs: Vec<WindowsHostPanelTab>) -> bool {
    backend()
        .map(|backend| backend.set_host_panel_tabs(panel_id, tabs))
        .unwrap_or(false)
}

pub fn set_host_panel_maximized(panel_id: &str, maximized: bool) -> bool {
    backend()
        .map(|backend| backend.set_host_panel_maximized(panel_id, maximized))
        .unwrap_or(false)
}

pub fn invalidate_host_panel(panel_id: &str) -> bool {
    backend()
        .map(|backend| backend.invalidate_host_panel(panel_id))
        .unwrap_or(false)
}

pub fn is_panel_visible(panel_id: &str) -> bool {
    backend()
        .map(|backend| backend.is_panel_visible(panel_id))
        .unwrap_or(false)
}

pub fn find_host_window_for_webview(webtag: &WebTag) -> StdResult<WindowsHostWindow> {
    let content = find_webview_content_window(webtag).ok_or_else(|| {
        WebViewError::WebView(format!("no window registered for {}", webtag.key()))
    })?;
    Ok(WindowsHostWindow {
        window: content.window,
    })
}

pub fn request_host_window_layout(window: WindowsHostWindow) -> bool {
    backend()
        .map(|backend| backend.request_host_window_layout(window))
        .unwrap_or(false)
}

pub fn active_content_screen_rect() -> Option<WindowsContentRect> {
    backend()
        .ok()
        .and_then(|backend| backend.active_content_screen_rect())
}

pub fn set_webview_top_layer(webtag: &WebTag, modal: bool) {
    if let Ok(backend) = backend() {
        backend.set_webview_top_layer(webtag, modal);
    }
}

pub fn webview_failed(webtag: &WebTag) {
    if let Ok(backend) = backend() {
        backend.webview_failed(webtag);
    }
}

pub fn find_webview_content_window(webtag: &WebTag) -> Option<WindowsWebViewContentWindow> {
    backend()
        .ok()
        .and_then(|backend| backend.find_webview_content_window(webtag))
}

pub fn webview_window_snapshot(webtag: &WebTag) -> StdResult<WindowsWebViewWindowSnapshot> {
    backend()?.webview_window_snapshot(webtag)
}

pub fn show_webview_window(webtag: &WebTag, title: &str, activate: bool) -> StdResult<()> {
    backend()?.show_webview_window(webtag, title, activate)
}

pub fn show_webview_window_with_content_size(
    webtag: &WebTag,
    title: &str,
    activate: bool,
    width: Option<i32>,
    height: Option<i32>,
) -> StdResult<()> {
    backend()?.show_webview_window_with_content_size(webtag, title, activate, width, height)
}

pub fn show_webview_window_with_chrome(
    webtag: &WebTag,
    title: &str,
    activate: bool,
    width: Option<i32>,
    height: Option<i32>,
    full_chrome: bool,
) -> StdResult<()> {
    backend()?.show_webview_window_with_chrome(webtag, title, activate, width, height, full_chrome)
}

pub fn navigate_webview_window(
    webtag: &WebTag,
    title: &str,
    activate: bool,
    animation: WindowsNavAnimation,
    wanted: &dyn Fn() -> bool,
) -> StdResult<()> {
    backend()?.navigate_webview_window(webtag, title, activate, animation, wanted)
}

pub fn hide_webview_window(webtag: &WebTag) -> StdResult<()> {
    backend()?.hide_webview_window(webtag)
}

pub fn post_to_window_thread(window: isize, callback: Box<dyn FnOnce() + Send>) -> bool {
    backend()
        .map(|backend| backend.post_to_window_thread(window, callback))
        .unwrap_or(false)
}
