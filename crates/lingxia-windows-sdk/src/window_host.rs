//! Windows host-window implementation owned by the Windows SDK layer.

mod cover;
mod first_window;
#[cfg(feature = "runtime")]
pub(crate) use first_window::reveal as reveal_initial_home_window;
#[cfg(feature = "components")]
pub(crate) mod floor;
#[cfg(feature = "shell-chrome")]
mod full_chrome_caption;
mod ground;
#[cfg(feature = "components")]
mod relaunch_cover;
#[cfg(feature = "components")]
pub(crate) use relaunch_cover::{cover_relaunch, cover_swap, swap_presented};
#[cfg(feature = "shell-chrome")]
mod sidebar_material;
#[cfg(feature = "shell-chrome")]
mod sidebar_peek;
#[cfg(feature = "shell-chrome")]
mod tabbar_overflow;
mod workspace;
#[cfg(feature = "shell-chrome")]
pub(crate) use tabbar_overflow::{
    dismiss_tabbar_overflow_on_owner, tabbar_overflow_open, toggle_tabbar_overflow,
};

/// Closes the shell window's sidebar peek; true when one was open. Call on the
/// window's thread.
#[cfg(feature = "shell-chrome")]
pub(crate) fn close_sidebar_peek(window: isize) -> bool {
    sidebar_peek::close(hwnd_from_handle(window))
}

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
#[cfg(feature = "components")]
use std::sync::MutexGuard;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use lingxia_webview::platform::windows::{
    CornerOutside, ParentRetirement, ParkOutcome, WindowsWebViewHandler, WindowsWebViewNativeView,
    WindowsWebViewNativeViewHost, find_webview_handler, is_webview_ui_thread,
    run_on_webview_ui_thread, set_webview_native_view_host,
};
use lingxia_webview::{WebTag, WebViewError};
// Contract types/handlers are consumed straight from the contract crate. This
// module is the host-window *implementation*; it does not re-export the
// contract (so other SDK modules import contract symbols from
// `lingxia_windows_contract` directly, not via `crate::window_host`).
use lingxia_windows_contract::{
    WindowsChromeAttachedLayout, WindowsChromeAttachedState, WindowsChromeCommand,
    WindowsChromeHit, WindowsChromePanel, WindowsChromePanelLayoutInput, WindowsChromeState,
    WindowsContentRect, WindowsFloatPlacement, WindowsFrameButton, WindowsHostBackend,
    WindowsHostPanelContent, WindowsHostPanelKeyEvent, WindowsHostPanelTab, WindowsHostWindow,
    WindowsNavAnimation, WindowsPanelPosition, WindowsWebViewContentWindow,
    WindowsWebViewWindowSnapshot, WindowsWindowLayout, cleanup_webview_state,
    current_window_layout, default_window_size_override, host_panel_input_handler,
    host_window_created_handlers, host_window_seen_handler, set_webview_window_layout,
    set_windows_host_backend, webview_chrome_event_handler, webview_close_handler,
    webview_visibility_handler, windows_chrome_renderer,
};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint, ExcludeClipRect, GetDC, GetMonitorInfoW, HDC,
    HGDIOBJ, IntersectClipRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    PAINTSTRUCT, ReleaseDC, RestoreDC, SRCCOPY, SaveDC, ScreenToClient, SelectObject,
};
use windows::Win32::Graphics::Gdi::{
    HMONITOR, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint, MonitorFromRect,
};
use windows::Win32::System::LibraryLoader;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
// Only the shell-chrome transparent-tabbar overlay cleanup needs the PID.
#[cfg(feature = "shell-chrome")]
use windows::Win32::System::Threading::GetCurrentProcessId;
#[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
use windows::Win32::UI::Input::Ime::{
    CANDIDATEFORM, CFS_EXCLUDE, CFS_POINT, COMPOSITIONFORM, GCS_COMPSTR, GCS_CURSORPOS,
    GCS_RESULTSTR, ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext,
    ImmSetCandidateWindow, ImmSetCompositionWindow,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetAsyncKeyState, GetKeyState, IsWindowEnabled, MAPVK_VK_TO_CHAR,
    MAPVK_VSC_TO_VK_EX, MapVirtualKeyW, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE,
    TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent, VK_CONTROL, VK_ESCAPE, VK_F4, VK_F10,
    VK_LBUTTON, VK_LWIN, VK_MBUTTON, VK_MENU, VK_RBUTTON, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    self, WINDOW_EX_STYLE, WINDOW_STYLE, WNDCLASSW, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
    WS_OVERLAPPEDWINDOW, WS_POPUP, WS_SIZEBOX, WS_SYSMENU,
};
use windows::core::{PCWSTR, w};

type StdResult<T, E = WebViewError> = std::result::Result<T, E>;

static VISIBLE_PANELS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static PANEL_TABS: OnceLock<Mutex<HashMap<String, Vec<WindowsHostPanelTab>>>> = OnceLock::new();
static WEBVIEW_PANELS: OnceLock<Mutex<HashMap<String, WebViewPanelEntry>>> = OnceLock::new();
static HOST_PANELS: OnceLock<Mutex<HashMap<String, HostPanelEntry>>> = OnceLock::new();
#[cfg(feature = "shell-chrome")]
static PANEL_POSITION_OVERRIDES: OnceLock<Mutex<HashMap<String, WindowsPanelPosition>>> =
    OnceLock::new();
static ACTIVE_WEBTAG: OnceLock<Mutex<Option<WebTag>>> = OnceLock::new();
static WEBTAG_WINDOWS: OnceLock<Mutex<HashMap<String, isize>>> = OnceLock::new();
static WEBTAG_VISIBILITY: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
static WEBTAG_CONTENT_BOUNDS: OnceLock<Mutex<HashMap<String, ContentBounds>>> = OnceLock::new();
static HOST_ACTIVE_WEBTAG: OnceLock<Mutex<HashMap<isize, String>>> = OnceLock::new();
static PRESENTED_GROUP_MAIN: OnceLock<Mutex<HashMap<isize, PresentedGroupMain>>> = OnceLock::new();
static PRIMARY_HOST_WINDOW: OnceLock<Mutex<Option<isize>>> = OnceLock::new();
static NATIVE_MAIN_WINDOWS: OnceLock<Mutex<HashSet<isize>>> = OnceLock::new();
static RETIRING_HOST_WINDOWS: OnceLock<Mutex<HashSet<isize>>> = OnceLock::new();
static FOCUSED_HOST_PANEL: OnceLock<Mutex<Option<String>>> = OnceLock::new();
/// The sidebar was pressed after the terminal: Alt+Left is for the page again.
#[cfg(feature = "shell-chrome")]
static SIDEBAR_PRESSED_LAST: AtomicBool = AtomicBool::new(false);
thread_local! {
    static HOST_LAYOUT_BATCH_DEPTH: Cell<u32> = const { Cell::new(0) };
    static HOST_LAYOUT_BATCH_PENDING: Cell<bool> = const { Cell::new(false) };
    static HOST_LAYOUT_BATCH_FOCUS_PENDING: Cell<bool> = const { Cell::new(false) };
}
static NATIVE_FRAMED_WINDOWS: OnceLock<Mutex<HashSet<isize>>> = OnceLock::new();
static FULL_CHROME_WINDOWS: OnceLock<Mutex<HashSet<isize>>> = OnceLock::new();
#[cfg(feature = "shell-chrome")]
static HOST_CHROME_SNAPSHOTS: OnceLock<Mutex<HashMap<isize, HostChromeSnapshot>>> = OnceLock::new();
static CHROME_INTERACTIONS: OnceLock<Mutex<HashMap<isize, ChromeInteraction>>> = OnceLock::new();
static WINDOW_RESIZE_DRAGS: OnceLock<Mutex<HashMap<isize, WindowResizeDrag>>> = OnceLock::new();
static DEFAULT_HOST_HEADLESS: AtomicBool = AtomicBool::new(false);
static RESTORED_WINDOW_FRAME: AtomicBool = AtomicBool::new(false);
/// Primary HWND whose restored frame was maximized; maximized on first show.
static PENDING_RESTORE_MAXIMIZE: AtomicIsize = AtomicIsize::new(0);
static CHROME_BACK_BUFFERS: OnceLock<Mutex<HashMap<isize, ChromeBackBuffer>>> = OnceLock::new();
static ATTACHED_PANEL_RESIZE_DRAG: OnceLock<Mutex<Option<AttachedPanelResizeDrag>>> =
    OnceLock::new();

#[derive(Clone, Debug, PartialEq, Eq)]
struct PresentedGroupMain {
    covered_key: String,
    covering_key: String,
}
#[cfg(feature = "shell-chrome")]
static TRANSPARENT_TABBAR_OVERLAYS: OnceLock<Mutex<HashMap<isize, TransparentTabbarOverlay>>> =
    OnceLock::new();
#[cfg(feature = "shell-chrome")]
static SIDEBAR_TABBAR_POPUPS: OnceLock<Mutex<HashMap<isize, SidebarTabbarPopup>>> = OnceLock::new();
#[cfg(feature = "shell-chrome")]
static PENDING_SIDEBAR_TOOLTIPS: OnceLock<Mutex<HashMap<isize, PendingSidebarTooltip>>> =
    OnceLock::new();
#[cfg(feature = "shell-chrome")]
static SHELL_NOTICE_POPUPS: OnceLock<Mutex<HashMap<isize, ShellNoticePopup>>> = OnceLock::new();
#[cfg(feature = "shell-chrome")]
static TERMINAL_SELECTION_DRAGS: OnceLock<Mutex<HashMap<isize, TerminalSelectionDrag>>> =
    OnceLock::new();
#[cfg(feature = "components")]
static NAV_SNAPSHOT_SLIDES: OnceLock<Mutex<HashMap<isize, NavSnapshotSlide>>> = OnceLock::new();
/// True while the page a slide reveals cannot show yet; the slide holds still meanwhile.
#[cfg(feature = "components")]
static NAV_SLIDE_HOLD: OnceLock<fn() -> bool> = OnceLock::new();

/// Whether the GPU page in a content window shows a frame of its own; `None` for a WebView.
#[cfg(feature = "components")]
static PAGE_SHOWN: OnceLock<fn(isize) -> Option<bool>> = OnceLock::new();

/// What stands in for a main while it is shown, such as a browser tab's start page: that
/// content's webtag key, and whether it takes the focus now.
static MAIN_STAND_IN: OnceLock<StandIn> = OnceLock::new();
/// Each host's stand-in shown now, which is content of its main and not a competing main.
static SHOWN_STAND_INS: Mutex<Vec<(isize, String)>> = Mutex::new(Vec::new());

type StandIn = fn(&str) -> Option<(String, bool)>;

/// Each layout pass asks `stand_in` for the main it lays out; content it names fills the main's
/// card, raised, while the main's own content is hidden under it.
#[cfg_attr(not(feature = "browser-runtime"), allow(dead_code))]
pub(crate) fn set_main_stand_in(stand_in: StandIn) {
    let _ = MAIN_STAND_IN.set(stand_in);
}

/// Whether the keyboard focus is in `key`'s content.
fn focus_in_content(key: &str) -> bool {
    let Some(handler) = webtag_for_key(key).and_then(|webtag| find_webview_handler(&webtag)) else {
        return false;
    };
    let window = hwnd_from_handle(
        handler
            .content_window()
            .unwrap_or(handler.native_view().window),
    );
    // SAFETY: plain window queries on this thread.
    unsafe {
        let focus = windows::Win32::UI::Input::KeyboardAndMouse::GetFocus();
        !focus.is_invalid()
            && (focus == window || WindowsAndMessaging::IsChild(window, focus).as_bool())
    }
}

/// Each host window's focused child when it was deactivated. Activation's default focuses the
/// host itself, which leaves a field in a page (its own thread's window) without keys.
static DEACTIVATED_FOCUS: Mutex<Vec<(isize, isize)>> = Mutex::new(Vec::new());

/// Puts `host` in front, with the keyboard where [`cover::front_of`] leaves it, and answers that
/// window.
fn put_in_front(host: HWND) -> HWND {
    let front = cover::front_of(host);
    unsafe {
        let _ = WindowsAndMessaging::BringWindowToTop(front);
        let _ = WindowsAndMessaging::SetForegroundWindow(front);
    }
    front
}

/// Focuses the host window unless a child of it, such as a page's field, already has the focus.
fn focus_host_unless_inside(hwnd: HWND) {
    // SAFETY: focus queries and a focus change on this thread's window.
    unsafe {
        let focus = windows::Win32::UI::Input::KeyboardAndMouse::GetFocus();
        if focus.is_invalid() || !WindowsAndMessaging::IsChild(hwnd, focus).as_bool() {
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(hwnd));
        }
    }
}

fn remember_content_focus(hwnd: HWND) {
    // SAFETY: plain window queries on this thread.
    let focus = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() };
    let inside =
        !focus.is_invalid() && unsafe { WindowsAndMessaging::IsChild(hwnd, focus) }.as_bool();
    if !inside && (cover::lies_behind(hwnd) || ground::holds_pages_of(hwnd)) {
        // What had the focus before the float came still gets it back.
        return;
    }
    let mut saved = DEACTIVATED_FOCUS.lock().unwrap_or_else(|e| e.into_inner());
    saved.retain(|(host, _)| *host != hwnd.0 as isize);
    if inside {
        saved.push((hwnd.0 as isize, focus.0 as isize));
    }
}

/// Gives the focus back to the child that had it; false when there is none to restore.
fn restore_content_focus(hwnd: HWND) -> bool {
    let focus = {
        let mut saved = DEACTIVATED_FOCUS.lock().unwrap_or_else(|e| e.into_inner());
        let Some(index) = saved.iter().position(|(host, _)| *host == hwnd.0 as isize) else {
            return false;
        };
        if ground::holds(hwnd_from_handle(saved[index].1)) {
            return false;
        }
        HWND(saved.swap_remove(index).1 as *mut _)
    };
    // SAFETY: the child is checked to still be this window's and shown before it gets focus.
    unsafe {
        if !WindowsAndMessaging::IsChild(hwnd, focus).as_bool()
            || !WindowsAndMessaging::IsWindowVisible(focus).as_bool()
        {
            return false;
        }
        // SetFocus answers the previous focus, none on activation, so ask where it went.
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(focus));
        windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() == focus
    }
}

/// Hold navigation slides while `hold` says the destination has nothing on screen yet.
#[cfg(feature = "components")]
pub fn set_nav_slide_hold(hold: fn() -> bool, shown: fn(isize) -> Option<bool>) {
    let _ = NAV_SLIDE_HOLD.set(hold);
    let _ = PAGE_SHOWN.set(shown);
}

/// The content window of page `key` is on screen.
#[cfg(feature = "components")]
pub(crate) fn page_content_shown(key: &str) -> bool {
    webtag_for_key(key)
        .and_then(|tag| find_webview_handler(&tag))
        .and_then(|handler| handler.content_window())
        .is_some_and(|window| is_window_visible(hwnd_from_handle(window)))
}

/// The page `key` shows a frame of its own; a WebView page, or none, counts as shown.
#[cfg(feature = "components")]
pub(crate) fn page_shows_frame(key: &str) -> bool {
    let Some(window) = webtag_for_key(key)
        .and_then(|tag| find_webview_handler(&tag))
        .and_then(|handler| handler.content_window())
    else {
        return true;
    };
    PAGE_SHOWN
        .get()
        .and_then(|shown| shown(window))
        .unwrap_or(true)
}
const WM_LINGXIA_RUN_CALLBACK: u32 = WindowsAndMessaging::WM_APP + 0x158;
/// Navigation slide duration, matching the iOS/Android 300ms page transition.
#[cfg(feature = "components")]
const NAV_SLIDE_DURATION_MS: f64 = 300.0;
/// Longest a slide waits for the page it reveals before sliding anyway.
#[cfg(feature = "components")]
const NAV_SLIDE_MAX_HOLD_MS: u64 = 1000;
fn overlay_margin() -> i32 {
    crate::dpi::px(24)
}
#[cfg(feature = "shell-chrome")]
const SIDEBAR_TABBAR_POPUP_TIMER_ID: usize = 0x5A18;
#[cfg(feature = "shell-chrome")]
const SIDEBAR_TABBAR_POPUP_TIMER_MS: u32 = 80;
/// Owner timer: a pending control label's initial delay.
#[cfg(feature = "shell-chrome")]
const SIDEBAR_TOOLTIP_DELAY_TIMER_ID: usize = 0x5A1E;
#[cfg(feature = "shell-chrome")]
const SHELL_NOTICE_TIMER_ID: usize = 0x5A19;
#[cfg(feature = "shell-chrome")]
const SHELL_NOTICE_TIMER_MS: u32 = 3_000;
#[cfg(feature = "runtime")]
const SYSTEM_MENU_ABOUT_COMMAND: usize = 0x7100;
#[cfg(feature = "runtime")]
const SYSTEM_MENU_COMMAND_MASK: usize = 0xfff0;

/// `WM_DWMCOLORIZATIONCOLORCHANGED` (dwmapi.h) - sent on a system accent change.
/// Not surfaced by the `windows` crate's message constants, so define it here.
const WM_DWMCOLORIZATIONCOLORCHANGED: u32 = 0x0320;
/// `WM_MOUSELEAVE` (winuser.h) - not surfaced by the pinned `windows` rev.
const WM_MOUSELEAVE: u32 = 0x02a3;
fn resize_border() -> i32 {
    crate::dpi::px(8)
}
const MAIN_WINDOW_MIN_WIDTH: i32 = lingxia_shell::MIN_MAIN_WINDOW_SIZE.0 as i32;
const MAIN_WINDOW_MIN_HEIGHT: i32 = lingxia_shell::MIN_MAIN_WINDOW_SIZE.1 as i32;

#[cfg(feature = "shell-chrome")]
#[derive(Clone)]
struct TerminalSelectionDrag {
    panel_id: String,
    /// Pressed with Ctrl: releasing in the same cell opens its link.
    link_cell: Option<(u64, i64, u16)>,
    #[cfg(feature = "terminal-runtime")]
    start: (i32, i32),
    #[cfg(feature = "terminal-runtime")]
    pressed_image: Option<crate::shell::TerminalImageHit>,
}

pub(crate) fn set_default_host_headless(headless: bool) {
    DEFAULT_HOST_HEADLESS.store(headless, Ordering::Release);
}

fn default_host_parent_window(headless: bool) -> Option<HWND> {
    // WebView2 supports HWND_MESSAGE specifically for headless hosts: the
    // controller keeps rendering without requiring an interactive desktop.
    headless.then_some(WindowsAndMessaging::HWND_MESSAGE)
}

#[derive(Debug, Clone, Copy, Default)]
struct ChromeInteraction {
    frame_button_hover: Option<WindowsFrameButton>,
    frame_button_pressed: Option<WindowsFrameButton>,
    /// Client-space cursor position while it is over this window's chrome.
    cursor: Option<(i32, i32)>,
    /// Rect of the chrome element currently under the cursor (from the
    /// renderer's `hover_rect`); the previous/next rects are invalidated on
    /// change so hover feedback repaints exactly the affected element.
    hover_rect: Option<RECT>,
}

#[derive(Debug, Clone, Copy)]
enum WindowResizeEdge {
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Debug, Clone, Copy)]
struct WindowResizeDrag {
    edge: WindowResizeEdge,
    cursor: POINT,
    window: RECT,
}

/// Per-window offscreen surface chrome renders into; WM_PAINT blits the
/// update region to the screen in one step so DWM never composes a
/// mid-paint state (the direct fill-then-draw sequence read as flicker).
struct ChromeBackBuffer {
    #[cfg(feature = "shell-chrome")]
    bits: usize,
    dc: isize,
    bitmap: isize,
    previous_bitmap: isize,
    width: i32,
    height: i32,
}

impl ChromeBackBuffer {
    fn release(&self) -> bool {
        unsafe {
            let dc = HDC(self.dc as *mut c_void);
            let restored =
                !SelectObject(dc, HGDIOBJ(self.previous_bitmap as *mut c_void)).is_invalid();
            let bitmap_deleted = DeleteObject(HGDIOBJ(self.bitmap as *mut c_void)).as_bool();
            let dc_deleted = DeleteDC(dc).as_bool();
            restored && bitmap_deleted && dc_deleted
        }
    }
}

/// The chrome back buffer for `hwnd`, recreated on size change. `None` when
/// the surface cannot be created (callers fall back to direct painting).
fn chrome_back_buffer_dc(hwnd: HWND, width: i32, height: i32) -> Option<HDC> {
    if width <= 0 || height <= 0 {
        return None;
    }
    let buffers = CHROME_BACK_BUFFERS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut buffers = buffers.lock().ok()?;
    let key = hwnd_handle(hwnd);
    if let Some(existing) = buffers.get(&key) {
        if existing.width == width && existing.height == height {
            return Some(HDC(existing.dc as *mut c_void));
        }
        existing.release();
        buffers.remove(&key);
    }

    unsafe {
        let window_dc = GetDC(Some(hwnd));
        if window_dc.is_invalid() {
            return None;
        }
        let dc = CreateCompatibleDC(Some(window_dc));
        let _ = ReleaseDC(Some(hwnd), window_dc);
        if dc.is_invalid() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(dc);
            return None;
        };
        if bitmap.is_invalid() || bits.is_null() {
            if !bitmap.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
            }
            let _ = DeleteDC(dc);
            return None;
        }
        let previous = SelectObject(dc, HGDIOBJ(bitmap.0));
        if previous.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(dc);
            return None;
        }
        buffers.insert(
            key,
            ChromeBackBuffer {
                #[cfg(feature = "shell-chrome")]
                bits: bits as usize,
                dc: dc.0 as isize,
                bitmap: bitmap.0 as isize,
                previous_bitmap: previous.0 as isize,
                width,
                height,
            },
        );
        Some(dc)
    }
}

fn release_chrome_back_buffer(hwnd: HWND) {
    let Some(buffers) = CHROME_BACK_BUFFERS.get() else {
        return;
    };
    let Ok(mut buffers) = buffers.lock() else {
        return;
    };
    if let Some(buffer) = buffers.remove(&hwnd_handle(hwnd)) {
        buffer.release();
    }
}

#[cfg(feature = "shell-chrome")]
#[derive(Debug, Clone, Copy)]
struct TransparentTabbarOverlay {
    window: isize,
    rect: RECT,
}

/// Native (GPU) pages span the whole screen under the host's bars, which draw over them: set
/// while the Runner simulates a phone, whose pages pad by the bars themselves.
static NATIVE_PAGES_SPAN_SCREEN: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Lay native pages out across the whole screen, the host's bars drawn over them, as a phone's
/// host does; `false` restores the WebView layout below the navigation bar.
pub fn set_native_pages_span_screen(span: bool) {
    NATIVE_PAGES_SPAN_SCREEN.store(span, std::sync::atomic::Ordering::Release);
}

/// Pages whose top layer (an open dialog) is up: the tab bar goes under its backdrop and takes
/// no clicks, as on a phone.
static TOP_LAYERS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn under_top_layer(webtag_key: &str) -> bool {
    TOP_LAYERS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .any(|key| key == webtag_key)
}

fn set_top_layer(webtag_key: &str, modal: bool) {
    {
        let mut layers = TOP_LAYERS.lock().unwrap_or_else(|p| p.into_inner());
        layers.retain(|key| key != webtag_key);
        if modal {
            layers.push(webtag_key.to_owned());
        }
    }
    #[cfg(feature = "shell-chrome")]
    if let Some(host) = window_handle_for_key(webtag_key) {
        let handle = hwnd_handle(host);
        let _ = post_to_window_thread(
            handle,
            Box::new(move || {
                let host = hwnd_from_handle(handle);
                sync_chrome_overlays(host, active_webtag_key_for_window(host).as_deref());
            }),
        );
    }
}

fn spans_screen(webtag_key: &str) -> bool {
    NATIVE_PAGES_SPAN_SCREEN.load(std::sync::atomic::Ordering::Acquire)
        && webtag_for_key(webtag_key)
            .and_then(|tag| find_webview_handler(&tag))
            .is_some_and(|handler| handler.content_window().is_some())
}

#[cfg(feature = "shell-chrome")]
static NAVIGATION_BAR_OVERLAYS: OnceLock<Mutex<HashMap<isize, TransparentTabbarOverlay>>> =
    OnceLock::new();

#[cfg(feature = "shell-chrome")]
#[derive(Debug, Clone, PartialEq, Eq)]
enum SidebarPopupContent {
    Tabbar(Box<crate::shell::WindowsShellTabBarLayout>),
    Tooltip(String),
}

#[cfg(feature = "shell-chrome")]
#[derive(Debug, Clone)]
struct SidebarTabbarPopup {
    window: isize,
    owner: isize,
    anchor: RECT,
    rect: RECT,
    content: SidebarPopupContent,
    /// A control's label, which lets the next control label skip the delay.
    control: bool,
}

/// A control label waiting out the system tooltip delay.
#[cfg(feature = "shell-chrome")]
#[derive(Debug, Clone)]
struct PendingSidebarTooltip {
    popup: RECT,
    anchor: RECT,
    text: String,
}

#[derive(Debug, Clone)]
struct WebViewPanelEntry {
    webtag_key: String,
    title: String,
    position: WindowsPanelPosition,
    requested_size: Option<i32>,
    docked: bool,
    overlay: bool,
    maximized: bool,
}

#[derive(Debug, Clone)]
struct HostPanelEntry {
    title: String,
    body: String,
    position: WindowsPanelPosition,
    requested_size: Option<i32>,
    docked: bool,
    maximized: bool,
    show_maximize: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ContentBounds {
    hwnd: isize,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    /// Composition clip corners `[tl, tr, br, bl]`; part of the dedupe key so
    /// a radii-only layout change (aside open/close, dock/float, frame
    /// enter/exit) still reaches the webview.
    corner_radii: [i32; 4],
    /// Part of the dedupe key so theme flips repaint the corner wedges.
    corner_outside: CornerOutside,
    /// Device-frame fit factor ×1000; part of the dedupe key so a device
    /// switch re-applies the webview's rasterization scale.
    css_scale_milli: u32,
}

#[derive(Debug, Clone)]
struct AttachedPanelResizeDrag {
    panel_id: String,
    position: WindowsPanelPosition,
    origin: (i32, i32),
    origin_size: i32,
}

/// A drag of the sidebar column's inner edge (shell chrome only).
#[cfg(feature = "shell-chrome")]
#[derive(Clone, Copy)]
struct SidebarResizeDrag {
    origin_x: i32,
    origin_width: i32,
    /// The sidebar docks on the left, so dragging right widens it.
    left: bool,
    /// Past the drag threshold; until then the press changes nothing.
    moved: bool,
}

#[cfg(feature = "shell-chrome")]
static SIDEBAR_RESIZE_DRAG: Mutex<Option<SidebarResizeDrag>> = Mutex::new(None);

#[cfg(feature = "shell-chrome")]
#[derive(Clone)]
struct HostChromeSnapshot {
    layout: WindowsWindowLayout,
    attached: Option<WindowsChromeAttachedLayout>,
}

struct PlatformNativeViewHost;

/// Whether the user can get at `window`: it does not lie behind a cover or under a modal float,
/// and is not waiting to be seen for the first time.
fn within_reach(window: HWND) -> bool {
    !cover::lies_behind(window)
        && !ground::holds(window)
        && !cover::has_not_drawn(window)
        && !first_window::is_out_of_sight(cover::host_of(window))
}

impl WindowsWebViewNativeViewHost for PlatformNativeViewHost {
    fn handle_accelerator(&self, webtag: &WebTag, virtual_key: u32) -> bool {
        // Under a cover, and on it, a page has its own keys and the shell has none.
        let covered = window_handle_for_key(webtag.key()).is_some_and(cover::has_cover_up);
        #[cfg(feature = "shell-chrome")]
        if !covered
            && let Some(host) = window_handle_for_key(webtag.key()).map(|window| unsafe {
                WindowsAndMessaging::GetAncestor(window, WindowsAndMessaging::GA_ROOT)
            })
            && !host.0.is_null()
            && (sidebar_peek::handle_aside_key_deferred(host, virtual_key, webtag.key())
                || sidebar_peek::handle_key_deferred(host, virtual_key))
        {
            return true;
        }
        #[cfg(feature = "components")]
        if crate::pull_to_refresh::handle_refresh_key(webtag, virtual_key) {
            return true;
        }
        #[cfg(not(feature = "components"))]
        let _ = webtag;
        #[cfg(feature = "browser-runtime")]
        return !covered && crate::browser_shortcut_key(virtual_key);
        #[cfg(not(feature = "browser-runtime"))]
        {
            let _ = (covered, virtual_key);
            false
        }
    }

    fn within_reach(&self, window: isize) -> bool {
        within_reach(hwnd_from_handle(window))
    }

    fn unused_escape(&self, window: isize) {
        cover::close_front_float(cover::host_of(hwnd_from_handle(window)));
    }

    fn unused_back(&self, window: isize) {
        go_back(hwnd_from_handle(window));
    }

    fn create_webview_parent(&self, webtag: &WebTag) -> StdResult<WindowsWebViewNativeView> {
        create_webview_parent_window(webtag)
    }

    fn destroy_webview_parent(&self, webtag_key: &str, view: WindowsWebViewNativeView) {
        let hwnd = hwnd_from_handle(view.window);
        if outlives_page(hwnd) {
            return;
        }
        // DestroyWindow fails on any thread but the owner's, and a GPU page tears down on
        // its own thread while its parent belongs to the UI thread: the window stayed up.
        let owner = unsafe { WindowsAndMessaging::GetWindowThreadProcessId(hwnd, None) };
        if owner != 0 && owner != unsafe { GetCurrentThreadId() } {
            let window = view.window;
            let key = webtag_key.to_owned();
            let destroy = Box::new(move || destroy_parent_unless_hosting(&key, window));
            if post_to_window_thread(window, destroy) {
                return;
            }
        }
        destroy_parent_unless_hosting(webtag_key, view.window);
    }

    fn prepare_destroy_webview_parent(
        &self,
        view: WindowsWebViewNativeView,
    ) -> StdResult<ParentRetirement> {
        let hwnd = hwnd_from_handle(view.window);
        if outlives_page(hwnd) {
            return Ok(ParentRetirement::Ready);
        }
        RETIRING_HOST_WINDOWS
            .get_or_init(Default::default)
            .lock()
            .map_err(|_| WebViewError::WebView("Windows retirement registry poisoned".to_string()))?
            .insert(view.window);
        park_foreign_webview_controllers(hwnd)
    }

    fn can_present_in_parent(&self, window: isize) -> bool {
        !host_window_is_retiring(hwnd_from_handle(window))
    }

    fn webview_parent_bounds(&self, view: WindowsWebViewNativeView) -> StdResult<RECT> {
        let hwnd = hwnd_from_handle(view.window);
        let webtag_key = window_webtag_key(hwnd).ok_or_else(|| {
            WebViewError::WebView("Windows WebView parent has no webtag".to_string())
        })?;
        Ok(content_rect_for_window(hwnd, &webtag_key))
    }
}

pub fn install_default_webview_native_view_host() {
    set_webview_native_view_host(Arc::new(PlatformNativeViewHost));
}

pub fn install_default_windows_backend() {
    install_default_webview_native_view_host();
    set_windows_host_backend(Arc::new(WindowsHostBackendImpl));
}

/// Creates the SDK shell's top-level workspace without mounting a WebView.
/// Native mains use the webtag only as the host-window layout key.
#[cfg(feature = "terminal-runtime")]
pub(crate) fn show_native_main_window(
    webtag: &WebTag,
    layout: crate::shell::WindowsShellWindowLayout,
) -> Result<(), String> {
    let view = create_webview_parent_window(webtag).map_err(|error| error.to_string())?;
    let hwnd = hwnd_from_handle(view.window);
    prepare_shell_window_for_presentation(hwnd).map_err(|error| error.to_string())?;
    set_webview_window_layout(webtag, WindowsWindowLayout::new(layout))
        .map_err(|error| error.to_string())?;
    NATIVE_MAIN_WINDOWS
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .map_err(|error| error.to_string())?
        .insert(hwnd_handle(hwnd));
    set_host_active_webtag(hwnd, webtag.key());
    set_primary_host_window(hwnd);
    mark_active(webtag);
    show_native_view(view, &default_window_title(), true).map_err(|error| error.to_string())
}

struct WindowsHostBackendImpl;

impl WindowsHostBackend for WindowsHostBackendImpl {
    fn show_webview_as_panel(&self, webtag: &WebTag, title: &str, panel_id: &str) -> StdResult<()> {
        show_webview_as_panel(webtag, title, panel_id)
    }

    fn show_webview_as_adaptive_panel(
        &self,
        webtag: &WebTag,
        title: &str,
        panel_id: &str,
        position: WindowsPanelPosition,
        preferred_size: Option<i32>,
    ) -> StdResult<()> {
        show_webview_as_adaptive_panel(webtag, title, panel_id, position, preferred_size)
    }

    fn show_webview_as_overlay_panel(
        &self,
        webtag: &WebTag,
        title: &str,
        panel_id: &str,
        position: WindowsPanelPosition,
    ) -> StdResult<()> {
        show_webview_as_overlay_panel(webtag, title, panel_id, position)
    }

    fn present_webview_in_active_group(&self, webtag: &WebTag) -> StdResult<()> {
        present_webview_in_active_group(webtag)
    }

    fn active_host_window_is_device_framed(&self) -> bool {
        active_host_window().is_some_and(window_is_device_framed)
    }

    fn active_host_window_webtag_key(&self) -> Option<String> {
        active_host_window().and_then(active_webtag_key_for_window)
    }

    fn primary_host_window(&self) -> Option<isize> {
        primary_host_window_handle()
    }

    fn user_acted_outside(&self) {
        user_acted_outside();
    }

    fn presentation_region(&self, hwnd: isize) -> Option<([i32; 4], [i32; 4])> {
        presentation_region(HWND(hwnd as *mut _))
    }

    fn window_region(&self, hwnd: isize) -> Option<([i32; 4], [i32; 4])> {
        window_region(HWND(hwnd as *mut _))
    }

    fn within_reach(&self, window: isize) -> bool {
        within_reach(hwnd_from_handle(window))
    }

    fn close_front_float(&self, window: isize) -> bool {
        cover::close_front_float(cover::host_of(hwnd_from_handle(window)))
    }

    fn go_back(&self, window: isize) -> bool {
        go_back(hwnd_from_handle(window))
    }

    fn present_webview_as_group_main(&self, webtag: &WebTag, group_key: String) -> StdResult<()> {
        present_webview_as_group_main(webtag, group_key)
    }

    fn present_float(
        &self,
        webtag: &WebTag,
        placement: WindowsFloatPlacement,
        anchor: Option<&WebTag>,
    ) -> StdResult<()> {
        present_floating_overlay(
            webtag,
            FloatingOverlayLayout {
                placement,
                anchor_webtag_key: anchor.map(|anchor| anchor.key().to_string()),
                cover: false,
            },
        )
    }

    fn order_floats(&self, floats: &[WebTag]) {
        order_floats(floats);
    }

    fn present_over_window(
        &self,
        webtag: &WebTag,
        placement: WindowsFloatPlacement,
    ) -> StdResult<()> {
        present_over_window(
            webtag,
            FloatingOverlayLayout {
                placement,
                anchor_webtag_key: None,
                cover: cover::takes_whole_window(),
            },
        )
    }

    fn float_content_drawn(&self, webtag: &WebTag) {
        update_floating_overlay(webtag.key(), |float| float.content_drawn = true);
    }

    fn focus_webview_content(&self, webtag: &WebTag) {
        focus_webview_content(webtag.key());
    }

    fn focus_active_main_webview(&self) {
        focus_active_main_webview();
    }

    fn configure_webview_surface_interaction(
        &self,
        webtag: &WebTag,
        close_button: bool,
        dismiss_on_outside: bool,
        modal: bool,
    ) -> StdResult<()> {
        configure_webview_surface_interaction(webtag, close_button, dismiss_on_outside, modal)
    }

    fn resize_host_window_content(
        &self,
        webtag: &WebTag,
        width: i32,
        height: i32,
    ) -> StdResult<()> {
        resize_host_window_content(webtag, width, height)
    }

    fn restore_presented_group_main(&self) -> StdResult<()> {
        restore_presented_group_main()
    }

    fn show_interactive_host_panel(
        &self,
        panel_id: &str,
        title: &str,
        body: &str,
        position: WindowsPanelPosition,
    ) -> StdResult<()> {
        show_interactive_host_panel(panel_id, title, body, position)
    }

    fn hide_host_panel(&self, panel_id: &str) -> StdResult<()> {
        hide_host_panel(panel_id)
    }

    fn release_webview_panel(&self, webtag: &WebTag) -> bool {
        release_webview_panel(webtag)
    }

    fn hide_exclusive_tray_popover(&self) -> bool {
        let handle = TRAY_POPOVER_HWND.load(Ordering::Relaxed);
        if handle == 0 {
            return false;
        }
        hide_exclusive_tray_popover_hwnd(hwnd_from_handle(handle));
        true
    }

    #[cfg(feature = "runtime")]
    fn show_exclusive_tray_popover(&self) -> bool {
        crate::tray_icon::show_tray_popover()
    }

    fn update_host_panel_body(&self, panel_id: &str, body: &str) -> StdResult<()> {
        update_host_panel_body(panel_id, body)
    }

    fn set_host_panel_tabs(&self, panel_id: &str, tabs: Vec<WindowsHostPanelTab>) -> bool {
        set_host_panel_tabs(panel_id, tabs)
    }

    fn set_host_panel_maximized(&self, panel_id: &str, maximized: bool) -> bool {
        set_host_panel_maximized(panel_id, maximized)
    }

    fn invalidate_host_panel(&self, panel_id: &str) -> bool {
        invalidate_host_panel(panel_id)
    }

    fn is_panel_visible(&self, panel_id: &str) -> bool {
        is_panel_visible(panel_id)
    }

    fn find_webview_content_window(&self, webtag: &WebTag) -> Option<WindowsWebViewContentWindow> {
        find_webview_content_window(webtag)
    }

    fn set_webview_top_layer(&self, webtag: &WebTag, modal: bool) {
        set_top_layer(webtag.key(), modal);
    }

    fn webview_failed(&self, webtag: &WebTag) {
        first_window::page_failed(webtag);
    }

    fn webview_window_snapshot(&self, webtag: &WebTag) -> StdResult<WindowsWebViewWindowSnapshot> {
        webview_window_snapshot(webtag)
    }

    fn show_webview_window(&self, webtag: &WebTag, title: &str, activate: bool) -> StdResult<()> {
        show_webview_window(webtag, title, activate)
    }

    fn show_webview_window_with_content_size(
        &self,
        webtag: &WebTag,
        title: &str,
        activate: bool,
        width: Option<i32>,
        height: Option<i32>,
    ) -> StdResult<()> {
        show_webview_window_with_content_size(webtag, title, activate, width, height)
    }

    fn show_webview_window_with_chrome(
        &self,
        webtag: &WebTag,
        title: &str,
        activate: bool,
        width: Option<i32>,
        height: Option<i32>,
        full_chrome: bool,
    ) -> StdResult<()> {
        show_webview_window_with_chrome(webtag, title, activate, width, height, full_chrome)
    }

    fn navigate_webview_window(
        &self,
        webtag: &WebTag,
        title: &str,
        activate: bool,
        animation: WindowsNavAnimation,
        wanted: &dyn Fn() -> bool,
    ) -> StdResult<()> {
        navigate_webview_window(webtag, title, activate, animation, wanted)
    }

    fn hide_webview_window(&self, webtag: &WebTag) -> StdResult<()> {
        hide_webview_window(webtag)
    }

    fn request_host_window_layout(&self, window: WindowsHostWindow) -> bool {
        request_host_window_layout(window)
    }

    fn active_content_screen_rect(&self) -> Option<WindowsContentRect> {
        active_content_screen_rect()
    }

    fn post_to_window_thread(&self, window: isize, callback: Box<dyn FnOnce() + Send>) -> bool {
        post_to_window_thread(window, callback)
    }

    fn sync_webview_window_layout(&self, webtag: &WebTag) {
        if let Some(hwnd) = window_handle_for_key(webtag.key()) {
            if !should_sync_webview_layout_now(hwnd) {
                return;
            }
            let owner_thread = unsafe { WindowsAndMessaging::GetWindowThreadProcessId(hwnd, None) };
            if owner_thread != 0 && owner_thread != unsafe { GetCurrentThreadId() } {
                // Layout registry updates can originate in a Logic bridge
                // request while the WebView UI thread waits for that request's
                // reply. Waiting for the UI thread here deadlocks both sides.
                // Presentation paths perform their own synchronous layout pass;
                // ordinary state updates only need to enqueue one.
                request_host_layout_sync(hwnd);
            } else {
                sync_window_layout(hwnd);
                invalidate_window_chrome(hwnd);
            }
        }
    }

    fn refresh_aside_panel(&self, panel_id: &str) {
        refresh_aside_panel_chrome(panel_id);
    }
}

/// Repaints an aside panel's chrome: the top-band header strip plus the
/// panel rect.
fn refresh_aside_panel_chrome(panel_id: &str) {
    let Some(hwnd) = active_host_window() else {
        return;
    };
    let owner_thread = unsafe { WindowsAndMessaging::GetWindowThreadProcessId(hwnd, None) };
    if owner_thread != 0 && owner_thread != unsafe { GetCurrentThreadId() } {
        request_host_layout_sync(hwnd);
    } else {
        sync_window_layout(hwnd);
    }
    let mut client = RECT::default();
    unsafe {
        if WindowsAndMessaging::GetClientRect(hwnd, &mut client).is_err() {
            return;
        }
    }
    #[cfg(feature = "shell-chrome")]
    invalidate_rect_if_non_empty(
        hwnd,
        RECT {
            left: client.left,
            top: client.top,
            right: client.right,
            bottom: (client.top + crate::shell::shell_top_bar_height()).min(client.bottom),
        },
    );
    #[cfg(not(feature = "shell-chrome"))]
    let _ = client;
    let _ = invalidate_active_host_panel(panel_id);
}

fn should_sync_webview_layout_now(hwnd: HWND) -> bool {
    if chrome_renderer_for(hwnd).is_none() {
        return true;
    }
    match active_host_window() {
        Some(active) => active == hwnd,
        None => true,
    }
}

pub fn show_webview_as_panel(webtag: &WebTag, title: &str, panel_id: &str) -> StdResult<()> {
    show_webview_as_adaptive_panel(
        webtag,
        title,
        panel_id,
        panel_position_for_id(panel_id),
        None,
    )
}

pub fn show_webview_as_adaptive_panel(
    webtag: &WebTag,
    title: &str,
    panel_id: &str,
    position: WindowsPanelPosition,
    preferred_size: Option<i32>,
) -> StdResult<()> {
    show_webview_as_attached_panel(webtag, title, panel_id, position, preferred_size, false)
}

pub fn show_webview_as_overlay_panel(
    webtag: &WebTag,
    title: &str,
    panel_id: &str,
    position: WindowsPanelPosition,
) -> StdResult<()> {
    show_webview_as_attached_panel(webtag, title, panel_id, position, None, true)
}

fn show_webview_as_attached_panel(
    webtag: &WebTag,
    title: &str,
    panel_id: &str,
    position: WindowsPanelPosition,
    preferred_size: Option<i32>,
    overlay: bool,
) -> StdResult<()> {
    let handler = find_webview_handler(webtag).ok_or_else(|| handler_not_ready(webtag))?;
    // The caller's webtag may be the canonical (instance-less) form; every
    // registry below must use the live webview's own key, or the layout
    // pass's visibility reconcile never matches the panel and blinks it on
    // each sync.
    let webtag = &handler.webtag();
    let excluded = hwnd_from_handle(handler.native_view().window);
    let Some(host) = active_host_window_except(Some(excluded)) else {
        show_webview_window(webtag, title, true)?;
        mark_panel_visible(panel_id, true);
        return Ok(());
    };
    let was_group_main = active_webtag_key_for_window(host).as_deref() == Some(webtag.key());

    // Explicit adaptive overlays already describe the compact presentation
    // chosen by the shared surface graph. They must stay in the workspace's
    // attached-panel path: the legacy drill path shows the WebView's durable
    // parent as a separate owned popup, which can be dragged away from the
    // workspace and leaves the covered main physically exposed. Keep the
    // drill fallback only for older adaptive-panel callers that did not make
    // an overlay decision themselves.
    if !overlay {
        let mut client = RECT::default();
        unsafe {
            let _ = WindowsAndMessaging::GetClientRect(host, &mut client);
        }
        if client.right - client.left > 0 && client.right - client.left < phone_drill_max_width() {
            return present_webview_fullscreen_drill(webtag, &handler, excluded, host);
        }
    }

    // Re-presenting the panel already visible in this host with the same
    // registration (a layout-plan recommit, e.g. on a page switch) must not
    // blink the webview: skip the hide/show cycle and refresh the layout.
    let already_attached = webtag_is_visible(webtag.key())
        && is_panel_visible(panel_id)
        && window_handle_for_key(webtag.key()).is_some_and(|window| window == host)
        && WEBVIEW_PANELS
            .get()
            .and_then(|panels| panels.lock().ok())
            .and_then(|panels| {
                panels.get(panel_id).map(|panel| {
                    // Overlay or docked, and the requested size, may differ:
                    // a maximize and its restore re-present the same panel,
                    // and the layout pass below moves it without a hide/show
                    // blink.
                    panel.webtag_key == webtag.key() && panel.position == position
                })
            })
            .unwrap_or(false);
    if already_attached {
        register_webview_panel(panel_id, webtag, title, position, preferred_size, overlay);
        if was_group_main {
            restore_presented_group_main_for_host(host)?;
        }
        sync_window_layout(host);
        invalidate_window_chrome(host);
        return Ok(());
    }

    handler.set_content_visible(false)?;
    set_window_handle(webtag.key(), host);
    register_webview_panel(panel_id, webtag, title, position, preferred_size, overlay);
    mark_panel_visible(panel_id, true);
    if was_group_main {
        // An admitted aside may previously have covered the main through the
        // group-main slot. Reattach the saved main before laying out the now
        // attached controller, otherwise this webtag remains both the active
        // main and the panel child while the real main stays hidden.
        restore_presented_group_main_for_host(host)?;
    }
    sync_window_layout(host);
    if excluded != host && is_window_visible(excluded) {
        unsafe {
            let _ = WindowsAndMessaging::SetWindowPos(
                excluded,
                None,
                0,
                0,
                0,
                0,
                WindowsAndMessaging::SWP_NOMOVE
                    | WindowsAndMessaging::SWP_NOSIZE
                    | WindowsAndMessaging::SWP_NOZORDER
                    | WindowsAndMessaging::SWP_NOACTIVATE
                    | WindowsAndMessaging::SWP_HIDEWINDOW,
            );
        }
    }
    handler.set_content_visible(true)?;
    notify_webtag_visibility(webtag.key(), true);
    invalidate_window_chrome(host);
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GroupMainPresentation {
    Replace,
    Cover,
}

pub fn present_webview_in_active_group(webtag: &WebTag) -> StdResult<()> {
    present_webview_in_active_group_with_policy(webtag, GroupMainPresentation::Replace)
}

pub(crate) fn present_webview_over_active_group(webtag: &WebTag) -> StdResult<()> {
    present_webview_in_active_group_with_policy(webtag, GroupMainPresentation::Cover)
}

fn present_webview_in_active_group_with_policy(
    webtag: &WebTag,
    presentation: GroupMainPresentation,
) -> StdResult<()> {
    let handler = find_webview_handler(webtag).ok_or_else(|| handler_not_ready(webtag))?;
    // A device frame decorates a page-owned HWND; it does not keep that HWND
    // alive after reLaunch retires its owning WebView. Reusing it here lets
    // the outgoing UI thread destroy the replacement page's parent.
    let Some(host) = popover_for(webtag).or_else(preferred_workspace_host) else {
        let view = workspace_parent(webtag, None, handler.native_view())?;
        let hwnd = hwnd_from_handle(view.window);
        prepare_shell_window_for_presentation(hwnd)?;
        set_window_handle(webtag.key(), hwnd);
        set_host_active_webtag(hwnd, webtag.key());
        set_primary_host_window(hwnd);
        if view != handler.native_view() {
            sync_window_layout(hwnd);
        }
        handler.set_content_visible(true)?;
        if !first_window::show_host(webtag, hwnd, || show_native_view(view, "", true))? {
            sync_window_layout(hwnd);
        }
        mark_active(webtag);
        notify_webtag_visibility(webtag.key(), true);
        if presentation == GroupMainPresentation::Replace {
            clear_presented_group_main_for_host(hwnd);
        }
        return Ok(());
    };

    let previous = active_webtag_key_for_window(host);
    let already_active =
        previous.as_deref() == Some(webtag.key()) && webtag_is_visible(webtag.key());
    log::debug!(
        "Windows group-main present host={} target={} policy={presentation:?} previous={previous:?} already_active={already_active}",
        hwnd_handle(host),
        webtag.key()
    );
    if already_active {
        set_window_handle(webtag.key(), host);
        retire_other_group_main_controllers(host, webtag.key(), &[]);
        sync_window_layout(host);
        invalidate_window_chrome(host);
        // A re-present of the active page is still a present: surface the
        // host if something hid it and converge stray duplicates.
        show_presented_host(webtag, host)?;
        if abandon_outlived_present(webtag, host) {
            return Ok(());
        }
        handler.set_content_visible(!webtag_is_covered(webtag.key()))?;
        if !converge_on_group_main(webtag, host) {
            return Ok(());
        }
        hide_other_workspace_windows(host);
        if presentation == GroupMainPresentation::Replace {
            clear_presented_group_main_for_host(host);
        }
        return Ok(());
    }

    // A newly-created browser/surface WebView has no shell layout yet. Keep
    // the outgoing main surface's geometry until its owner installs the final
    // layout; otherwise this intermediate pass treats the target as a raw
    // full-client WebView, drops every attached panel from reconciliation,
    // and makes the asides disappear/reappear during a sidebar switch.
    let inherited_layout = previous
        .as_deref()
        .filter(|previous| !webtag_is_registered_panel(previous))
        .map(current_window_layout)
        .filter(|layout| !layout.is_empty());
    let target_has_layout = !current_window_layout(webtag.key()).is_empty();

    // Remember the lxapp page a browser tab covers so closing the last tab
    // restores it. Track the LATEST lxapp page (the user may have navigated
    // since the group first presented) but never a browser tab itself —
    // switching between tabs must not overwrite the restore target.
    if presentation == GroupMainPresentation::Cover {
        let presented = PRESENTED_GROUP_MAIN.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(mut presented) = presented.lock() {
            let host = hwnd_handle(host);
            if let Some(previous) = previous.as_ref().filter(|previous| {
                previous.as_str() != webtag.key()
                    && !webtag_is_registered_panel(previous)
                    && group_main_restore_candidate(previous)
            }) {
                presented.insert(
                    host,
                    PresentedGroupMain {
                        covered_key: previous.clone(),
                        covering_key: webtag.key().to_string(),
                    },
                );
            } else if let Some(entry) = presented.get_mut(&host) {
                // Switching between browser tabs (or between full-client
                // asides) keeps the original lxapp restore target, while the
                // newest covering controller becomes the only one allowed to
                // restore it.
                entry.covering_key = webtag.key().to_string();
            }
        }
    }

    let outgoing = previous
        .as_deref()
        .filter(|previous| *previous != webtag.key())
        .and_then(webtag_for_key)
        .into_iter()
        .collect::<Vec<_>>();
    // Retire the outgoing controller before the host-thread layout pass. If
    // the caller is that outgoing WebView's UI thread, letting the host thread
    // synchronously hide it during reconciliation creates a circular wait
    // (caller waits for host; host waits for caller) and destroys the shared
    // workspace when the five-second marshal timeout unwinds.
    retire_other_group_main_controllers(host, webtag.key(), &outgoing);

    if webtag_is_visible(webtag.key()) {
        handler.set_content_visible(false)?;
    }
    set_window_handle(webtag.key(), host);
    set_host_active_webtag(host, webtag.key());
    set_primary_host_window(host);
    let inherited = if target_has_layout {
        false
    } else if let Some(layout) = inherited_layout {
        set_webview_window_layout(webtag, layout).is_ok()
    } else {
        false
    };
    if !inherited {
        sync_window_layout(host);
    }
    // Paint the incoming webtag's chrome while the outgoing controller still
    // covers the content. Without this synchronous pass, switching from a
    // browser row to an already-selected lxapp tab can show the new page for
    // one frame under the old browser address bar.
    repaint_window_now(host);
    if abandon_outlived_present(webtag, host) {
        return Ok(());
    }
    // Show the host before the content so the controller's SetIsVisible(true)
    // lands on a visible parent chain and composition starts immediately.
    show_presented_host(webtag, host)?;
    if abandon_outlived_present(webtag, host) {
        return Ok(());
    }
    // A start page or a maximized slot keeps its main live but covers its
    // controller. Reassert the layout's choice even on a repeated present.
    handler.set_content_visible(!webtag_is_covered(webtag.key()))?;
    if !converge_on_group_main(webtag, host) {
        return Ok(());
    }

    mark_active(webtag);
    notify_webtag_visibility(webtag.key(), true);
    repaint_window_now(host);
    let parked_parent = hwnd_from_handle(handler.native_view().window);
    if parked_parent != host {
        hide_duplicate_workspace_window(parked_parent);
    }
    hide_other_workspace_windows(host);
    if presentation == GroupMainPresentation::Replace {
        clear_presented_group_main_for_host(host);
    }
    Ok(())
}

/// Shows a host the present of `webtag` needs on screen.
fn show_presented_host(webtag: &WebTag, host: HWND) -> StdResult<()> {
    let answers = take_act_outside();
    if answers || !is_window_visible(host) && !stays_away(host) {
        first_window::show_host(webtag, host, || {
            if answers {
                restore_and_focus_host_window(hwnd_handle(host));
            } else {
                show_host_window(host);
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// Like the macOS shell, only the launch's first window or one of an app already in front takes
/// the foreground in a dev session: a test run must not keep pulling the window over the user's
/// (and flashing its taskbar button when Windows refuses).
fn show_host_window(host: HWND) {
    let forward = shown_window_comes_forward(host);
    let activate = if forward && cover::front_of(host) == host {
        WindowsAndMessaging::SET_WINDOW_POS_FLAGS(0)
    } else {
        WindowsAndMessaging::SWP_NOACTIVATE
    };
    unsafe {
        let _ = WindowsAndMessaging::SetWindowPos(
            host,
            None,
            0,
            0,
            0,
            0,
            WindowsAndMessaging::SWP_NOMOVE
                | WindowsAndMessaging::SWP_NOSIZE
                | WindowsAndMessaging::SWP_SHOWWINDOW
                | activate,
        );
        if forward {
            put_in_front(host);
        }
    }
}

/// Whether a window the app itself raises may take the foreground.
pub(crate) fn comes_forward() -> bool {
    #[cfg(feature = "components")]
    let driven = lxapp::is_dev_session();
    #[cfg(not(feature = "components"))]
    let driven = false;
    !driven || app_has_foreground()
}

/// [`comes_forward`] for the launch's own first windows: a scripted launch shows them without
/// taking the foreground, any other brings the app up.
pub(crate) fn launch_comes_forward() -> bool {
    std::env::var_os("LINGXIA_LAUNCH_INACTIVE").is_none_or(|value| value != "1")
        || app_has_foreground()
}

/// Set once the launch has shown a window.
static LAUNCH_SHOWN: AtomicBool = AtomicBool::new(false);

/// Whether `window`, which shows something now, may take the foreground: the first of the launch
/// by [`launch_comes_forward`], one that comes on screen by [`comes_forward`]. One that is there
/// already by [`workspace::follows_the_user`]: only what asks for the front brings that.
fn shown_window_comes_forward(window: HWND) -> bool {
    if !LAUNCH_SHOWN.swap(true, Ordering::AcqRel) {
        launch_comes_forward()
    } else if is_window_visible(window) {
        workspace::follows_the_user(take_act_outside(), app_has_foreground())
    } else {
        comes_forward()
    }
}

fn app_has_foreground() -> bool {
    let front = unsafe { WindowsAndMessaging::GetForegroundWindow() };
    let mut pid = 0;
    unsafe {
        WindowsAndMessaging::GetWindowThreadProcessId(front, Some(&mut pid));
    }
    // With no other window to give it to, a window keeps the foreground as it is minimized.
    pid == std::process::id() && !is_minimized(front)
}

fn clear_presented_group_main_for_host(host: HWND) {
    if let Some(presented) = PRESENTED_GROUP_MAIN.get()
        && let Ok(mut presented) = presented.lock()
    {
        presented.remove(&hwnd_handle(host));
    }
}

pub fn present_webview_as_group_main(webtag: &WebTag, _group_key: String) -> StdResult<()> {
    present_webview_in_active_group(webtag)
}

/// Covers a first-time group-main swap with the outgoing WebView snapshot
/// until WebView2 has had a short window to submit the incoming controller's
/// first composed frame. DOM readiness alone is insufficient: an invisible
/// controller can be fully interactive while its first visible frame is still
/// blank white.
pub(crate) fn present_webview_over_active_group_with_snapshot_guard(
    webtag: &WebTag,
    hold_ms: u64,
) -> StdResult<()> {
    #[cfg(feature = "components")]
    {
        let host = active_host_window();
        let guard = host.and_then(|host| {
            active_webtag_key_for_window(host).and_then(|previous| {
                (!webtag_is_registered_panel(&previous)
                    && webtag_is_visible(&previous)
                    && prepare_nav_snapshot_slide(host, &previous, true))
                .then(|| nav_snapshot_overlay(host).map(|overlay| (host, overlay)))
                .flatten()
            })
        });
        let result =
            present_webview_in_active_group_with_policy(webtag, GroupMainPresentation::Cover);
        if let Some((host, overlay)) = guard {
            if result.is_ok() {
                schedule_nav_snapshot_guard_release(host, overlay, hold_ms);
            } else {
                finish_nav_snapshot_slide(host);
            }
        }
        result
    }
    #[cfg(not(feature = "components"))]
    {
        let _ = hold_ms;
        present_webview_in_active_group_with_policy(webtag, GroupMainPresentation::Cover)
    }
}

#[cfg(feature = "components")]
fn schedule_nav_snapshot_guard_release(host: HWND, overlay: isize, hold_ms: u64) {
    let host_handle = hwnd_handle(host);
    let _ = std::thread::Builder::new()
        .name("lingxia-first-frame-guard".to_string())
        .spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(hold_ms));
            if !post_to_window_thread(
                host_handle,
                Box::new(move || {
                    finish_nav_snapshot_slide_if_overlay(hwnd_from_handle(host_handle), overlay);
                }),
            ) {
                finish_nav_snapshot_slide_if_overlay(hwnd_from_handle(host_handle), overlay);
            }
        });
}

/// A plugin's cover or drawer, see [`cover`].
fn present_over_window(webtag: &WebTag, layout: FloatingOverlayLayout) -> StdResult<()> {
    if layout.cover && cover::wait_for_host(webtag, &layout) {
        return Ok(());
    }
    present_floating_overlay(webtag, layout)
}

fn present_floating_overlay(webtag: &WebTag, layout: FloatingOverlayLayout) -> StdResult<()> {
    let handler = find_webview_handler(webtag).ok_or_else(|| handler_not_ready(webtag))?;
    let hwnd = hwnd_from_handle(handler.native_view().window);
    // Own the overlay by the active host window so it tracks the host on
    // minimize/restore and stays above it in z-order — contained within the host
    // (e.g. the device frame) instead of floating as an independent top-level
    // window that lingers when the host is minimized. Applies to every overlay
    // surface (page or URL), mirroring the macOS surface sheet.
    // A cover belongs to the main window, also while that is minimized or in the tray.
    let owner = layout
        .cover
        .then(|| primary_host_window_except(Some(hwnd)))
        .flatten()
        .or_else(|| active_host_window_except(Some(hwnd)));
    let known = owner.and_then(|owner| {
        floating_overlays(owner)
            .into_iter()
            .find(|float| float.webtag_key == webtag.key() && float.window == hwnd_handle(hwnd))
    });
    // Every layout names the floats that show; one that is up, or waits for the host, stays as
    // it is.
    if let Some(up) = known.as_ref().filter(|float| !float.kept_back) {
        if up.layout != layout {
            update_floating_overlay(webtag.key(), |float| float.layout = layout);
            if let Some(owner) = owner {
                sync_window_layout(owner);
            }
        }
        return Ok(());
    }
    // One that is up needs no call: the float itself brings it, or leaves it where it is.
    #[cfg(feature = "components")]
    let brought = owner.is_some_and(|owner| {
        known.is_none() && is_put_away(owner) && come_forward_for_open(hwnd_handle(owner))
    });
    #[cfg(not(feature = "components"))]
    let brought = false;
    let waiting = owner.is_some_and(|owner| cover::waits(layout.cover, owner));
    // One that comes back takes the keyboard only from the host, and where it had it.
    let takes_keyboard = known.as_ref().is_some_and(|float| {
        (float.had_keyboard || is_modal(&float.webtag_key))
            && owner.is_some_and(|owner| {
                cover::keyboard_window(owner) == Some(hwnd_handle(owner))
                    && !cover::is_covered(owner)
            })
    });
    become_float_window(hwnd, owner);
    if let Some(owner) = owner {
        register_floating_overlay(owner, webtag.key(), hwnd, layout.clone(), waiting);
        #[cfg(feature = "components")]
        floor::refresh_one(webtag);
    }
    if !waiting {
        let bounds = owner
            .and_then(|owner| {
                cover::reference_rect(owner, hwnd, layout.anchor_webtag_key.as_deref())
            })
            .unwrap_or_else(|| overlay_reference_rect(hwnd));
        let rect = layout.rect_in(bounds, window_css_scale(owner.unwrap_or(hwnd)));
        dress_floating_overlay(hwnd, owner, rect, layout.cover);
        let unseen = owner.is_some_and(first_window::is_out_of_sight);
        first_window::set_window_cloaked(hwnd, unseen || cover::has_not_drawn(hwnd));
        // A window it brought may be up by now, and not yet in front.
        let answers = !unseen && known.is_none() && (brought || take_act_outside());
        let forward = !unseen && workspace::follows_the_user(answers, app_has_foreground());
        // From here on Windows keeps it over its host by itself.
        let above = owner
            .filter(|_| !unseen && !forward)
            .map(cover::over_windows_of);
        let mut flags = WindowsAndMessaging::SWP_SHOWWINDOW | WindowsAndMessaging::SWP_FRAMECHANGED;
        if !forward || known.is_some() {
            flags |= WindowsAndMessaging::SWP_NOACTIVATE;
        }
        cover::place(hwnd, above, rect, flags)
            .map_err(|err| WebViewError::WebView(format!("SetWindowPos failed: {err}")))?;
        if known.is_some() {
            if !unseen && takes_keyboard {
                cover::activate(hwnd);
            }
        } else if forward {
            unsafe {
                let _ = WindowsAndMessaging::BringWindowToTop(hwnd);
                let _ = WindowsAndMessaging::SetForegroundWindow(hwnd);
            }
        }
    }
    #[cfg(feature = "runtime")]
    if let Some(owner) = owner {
        crate::dev_service_mark::raise(owner);
    }
    handler.set_content_visible(true)?;
    set_window_handle(webtag.key(), hwnd);
    set_host_active_webtag(hwnd, webtag.key());
    sync_window_layout(hwnd);
    // A host that came back meanwhile shows what waits for it in this pass.
    if let Some(owner) =
        owner.filter(|owner| waiting || known.is_some() || cover::is_covered(*owner))
    {
        sync_window_layout(owner);
    }
    mark_active(webtag);
    // A cover has to have drawn by the time it shows.
    if !waiting || !layout.comes_in() {
        notify_webtag_visibility(webtag.key(), true);
    }
    if takes_keyboard && !waiting && !owner.is_some_and(first_window::is_out_of_sight) {
        // Its page was still hidden when the window was activated, and hidden it takes no focus.
        focus_webview_content(webtag.key());
    }
    if known.is_none() && !waiting {
        cover::give_page_the_keyboard(hwnd, webtag.key());
    }
    Ok(())
}

/// Makes `hwnd` a popup of `owner` without a frame: its page fills it, and Windows does not count
/// it among the app's windows. In a host without the shell it was made with a title bar. The
/// minimize and maximize bits stay, a cover hands what they do on to its host.
fn become_float_window(hwnd: HWND, owner: Option<HWND>) {
    unsafe {
        if let Some(owner) = owner {
            let _ = WindowsAndMessaging::SetWindowLongPtrW(
                hwnd,
                WindowsAndMessaging::GWLP_HWNDPARENT,
                hwnd_handle(owner),
            );
        }
        let style = WindowsAndMessaging::GetWindowLongPtrW(hwnd, WindowsAndMessaging::GWL_STYLE);
        let frame = (WS_SIZEBOX | WindowsAndMessaging::WS_CAPTION).0 as isize;
        let bare = style & !frame | WS_POPUP.0 as isize;
        if bare != style {
            WindowsAndMessaging::SetWindowLongPtrW(hwnd, WindowsAndMessaging::GWL_STYLE, bare);
        }
    }
}

/// Corners, outline and shadow of a float that is about to lie at `rect`.
fn dress_floating_overlay(hwnd: HWND, owner: Option<HWND>, rect: RECT, covers: bool) {
    #[cfg(all(feature = "shell-chrome", feature = "device-frame"))]
    let device_edge_clipped = apply_floating_overlay_device_region(hwnd, owner, rect);
    #[cfg(not(all(feature = "shell-chrome", feature = "device-frame")))]
    let device_edge_clipped = {
        let _ = rect;
        false
    };
    match owner.filter(|_| covers) {
        Some(owner) => cover::dress(hwnd, owner),
        None => apply_floating_card_dressing(hwnd, device_edge_clipped),
    }
}

/// A borderless overlay popup reads as a flat patch without window dressing.
/// Regular cards get DWM rounding and a drop shadow; a surface clipped to a
/// simulated screen edge must not get its own exterior shadow, which would
/// paint a second outline over the device bezel.
fn apply_floating_card_dressing(hwnd: HWND, device_edge_clipped: bool) {
    use windows::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
        DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
    };
    use windows::Win32::UI::Controls::MARGINS;
    unsafe {
        // SetWindowRgn owns the device-edge shape. Explicitly disabling DWM's
        // independent rounding also makes this reversible when a reused
        // overlay later returns to ordinary card presentation.
        let preference = if device_edge_clipped {
            DWMWCP_DONOTROUND
        } else {
            DWMWCP_ROUND
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &preference as *const _ as *const std::ffi::c_void,
            std::mem::size_of_val(&preference) as u32,
        );
        let margins = MARGINS {
            cxLeftWidth: 0,
            cxRightWidth: 0,
            cyTopHeight: 0,
            // A single invisible bottom pixel restores the shadow WS_POPUP
            // normally loses. Keep all margins zero for a device-edge sheet:
            // the simulated frame already owns its outline and shadow.
            cyBottomHeight: i32::from(!device_edge_clipped),
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
    }
}

/// Clips a floating overlay's actual HWND when it meets a simulated device
/// screen corner. Composition rounding alone only paints a bezel-colored mask;
/// the rectangular popup would still cover and hit-test over the frame.
#[cfg(all(feature = "shell-chrome", feature = "device-frame"))]
fn apply_floating_overlay_device_region(hwnd: HWND, owner: Option<HWND>, rect: RECT) -> bool {
    let radii = owner
        .and_then(|owner| {
            let (radius, _) =
                crate::device_frame::device_frame_screen_clip_style(hwnd_handle(owner))?;
            let mut screen = RECT::default();
            if unsafe { WindowsAndMessaging::GetClientRect(owner, &mut screen) }.is_err() {
                return None;
            }
            let screen = client_rect_to_screen(owner, screen)?;
            Some(device_frame_surface_corner_radii(rect, screen, radius))
        })
        .unwrap_or([0; 4]);
    apply_per_corner_window_region(
        hwnd,
        (rect.right - rect.left).max(0),
        (rect.bottom - rect.top).max(0),
        radii,
    );
    radii.iter().any(|radius| *radius > 0)
}

/// The corners of the card, or of the simulated screen, that the float area `area` on the screen
/// has in common with it.
#[cfg(feature = "shell-chrome")]
fn float_area_corner_radii(host: HWND, anchor: Option<&str>, area: RECT) -> [i32; 4] {
    let Some(key) = anchor
        .map(str::to_owned)
        .or_else(|| active_webtag_key_for_window(host))
    else {
        return [0; 4];
    };
    let mut origin = POINT {
        x: area.left,
        y: area.top,
    };
    unsafe {
        let _ = ScreenToClient(host, &mut origin);
    }
    let rect = RECT {
        left: origin.x,
        top: origin.y,
        right: origin.x + area.right - area.left,
        bottom: origin.y + area.bottom - area.top,
    };
    surface_clip_style(host, &key, rect).0
}

#[cfg(feature = "shell-chrome")]
fn apply_per_corner_window_region(hwnd: HWND, width: i32, height: i32, radii: [i32; 4]) {
    use windows::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, DeleteObject, HGDIOBJ, RGN_OR, SetWindowRgn,
    };

    if width <= 0 || height <= 0 || radii == [0; 4] {
        unsafe {
            let _ = SetWindowRgn(hwnd, None, true);
        }
        return;
    }

    unsafe {
        let region = CreateRectRgn(0, 0, 0, 0);
        for y in 0..height {
            let Some((left, right)) = per_corner_region_row_span(width, height, radii, y) else {
                continue;
            };
            let row = CreateRectRgn(left, y, right, y + 1);
            CombineRgn(Some(region), Some(region), Some(row), RGN_OR);
            let _ = DeleteObject(HGDIOBJ(row.0));
        }
        // Windows owns the region after a successful SetWindowRgn call.
        if SetWindowRgn(hwnd, Some(region), true) == 0 {
            let _ = DeleteObject(HGDIOBJ(region.0));
        }
    }
}

#[cfg(feature = "shell-chrome")]
fn per_corner_region_row_span(
    width: i32,
    height: i32,
    radii: [i32; 4],
    y: i32,
) -> Option<(i32, i32)> {
    if width <= 0 || height <= 0 || y < 0 || y >= height {
        return None;
    }
    let max_radius = (width / 2).min(height / 2).max(0);
    let [top_left, top_right, bottom_right, bottom_left] =
        radii.map(|radius| radius.clamp(0, max_radius));
    let top_edge_row = y;
    let bottom_edge_row = height - 1 - y;
    let left_inset = corner_row_inset(top_left, top_edge_row)
        .max(corner_row_inset(bottom_left, bottom_edge_row));
    let right_inset = corner_row_inset(top_right, top_edge_row)
        .max(corner_row_inset(bottom_right, bottom_edge_row));
    let right = width - right_inset;
    (right > left_inset).then_some((left_inset, right))
}

#[cfg(feature = "shell-chrome")]
fn corner_row_inset(radius: i32, edge_row: i32) -> i32 {
    if radius <= 0 || edge_row < 0 || edge_row >= radius {
        return 0;
    }
    let radius = radius as f32;
    let distance_from_center = radius - (edge_row as f32 + 0.5);
    let horizontal = (radius * radius - distance_from_center * distance_from_center)
        .max(0.0)
        .sqrt();
    (radius - horizontal - 0.5).ceil().max(0.0) as i32
}

#[derive(Debug, Clone, PartialEq)]
struct FloatingOverlayLayout {
    placement: WindowsFloatPlacement,
    /// The aside page this float anchors to, if it was opened from one.
    anchor_webtag_key: Option<String>,
    /// Lies over the host's whole window, and keeps the user from everything behind.
    cover: bool,
}

impl FloatingOverlayLayout {
    /// A panel on the left edge of the host's whole window, and not all over it.
    fn is_drawer(&self) -> bool {
        self.cover && self.placement.position == 2
    }

    /// Over a ground, see [`ground`]. A cover is there at once, with nothing of its host to come
    /// in over.
    fn comes_in(&self) -> bool {
        !self.cover || self.is_drawer()
    }

    fn rect_in(&self, bounds: RECT, scale: f64) -> RECT {
        overlay_rect(bounds, &self.placement, scale)
    }
}

#[derive(Debug, Clone)]
struct FloatingOverlay {
    webtag_key: String,
    window: isize,
    layout: FloatingOverlayLayout,
    /// Opened while its host was off screen; shown when that comes back.
    waiting: bool,
    /// Shown but still cloaked: its page has yet to draw, or it is a cover the launch did not
    /// wait for any longer.
    undrawn: bool,
    /// What it shows from an address has something to see.
    content_drawn: bool,
    /// Off the screen with its lxapp, or by its opener, until it is presented again.
    kept_back: bool,
    /// Had the keyboard when it went off the screen, or gets it once it shows for the first time.
    had_keyboard: bool,
    /// The window that had the keyboard when a cover opened, which gets it back.
    before: Option<isize>,
}

/// Floating overlay surfaces per host window (`owner -> surfaces`). Their
/// presentation layout is retained so an owned popup follows the host while
/// the simulated device frame is dragged or resized; Win32 ownership alone
/// tracks z-order/minimize, not screen position.
static FLOATING_OVERLAYS: OnceLock<Mutex<HashMap<isize, Vec<FloatingOverlay>>>> = OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq)]
struct SurfaceInteractionState {
    close_button: bool,
    dismiss_on_outside: bool,
    modal: bool,
}

static SURFACE_INTERACTIONS: OnceLock<Mutex<HashMap<String, SurfaceInteractionState>>> =
    OnceLock::new();
#[derive(Debug, Clone, Copy)]
struct SurfaceCloseButton {
    window: isize,
    surface: isize,
}

static SURFACE_CLOSE_BUTTONS: OnceLock<Mutex<HashMap<String, SurfaceCloseButton>>> =
    OnceLock::new();

/// Puts a float on top of `owner`'s others, or one that is known back in its place among them.
fn register_floating_overlay(
    owner: HWND,
    webtag_key: &str,
    window: HWND,
    layout: FloatingOverlayLayout,
    waiting: bool,
) {
    let window = hwnd_handle(window);
    let before = layout
        .cover
        .then(|| cover::keyboard_window(owner))
        .flatten()
        .filter(|before| *before != window);
    let Ok(mut floats) = FLOATING_OVERLAYS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    else {
        return;
    };
    let owner = hwnd_handle(owner);
    if let Some(known) = floats
        .get_mut(&owner)
        .and_then(|floats| floats.iter_mut().find(|it| it.webtag_key == webtag_key))
        .filter(|known| known.window == window)
    {
        known.layout = layout;
        known.waiting = waiting;
        known.kept_back = false;
        known.before = known.before.or(before);
        return;
    }
    for overlays in floats.values_mut() {
        overlays.retain(|overlay| overlay.webtag_key != webtag_key);
    }
    floats.retain(|_, overlays| !overlays.is_empty());
    floats.entry(owner).or_default().push(FloatingOverlay {
        webtag_key: webtag_key.to_string(),
        window,
        undrawn: layout.comes_in(),
        layout,
        waiting,
        content_drawn: false,
        kept_back: false,
        had_keyboard: waiting,
        before,
    });
}

/// Has the floats lie as the layout says; one it does not know yet has just opened, on top.
fn order_floats(lowest_first: &[WebTag]) {
    let place = |float: &FloatingOverlay| {
        lowest_first
            .iter()
            .position(|webtag| webtag.key() == float.webtag_key)
            .unwrap_or(usize::MAX)
    };
    let mut moved = Vec::new();
    if let Some(mut floats) = FLOATING_OVERLAYS.get().and_then(|f| f.lock().ok()) {
        for (owner, floats) in floats.iter_mut() {
            if !floats.is_sorted_by_key(place) {
                floats.sort_by_key(place);
                moved.push(*owner);
            }
        }
    }
    for owner in moved {
        let _ = post_to_window_thread(
            owner,
            Box::new(move || raise_floating_overlays(hwnd_from_handle(owner))),
        );
    }
}

/// The user pressed in `window`. Windows has put it over the other floats; the layout, which
/// keeps their order, has to know.
#[cfg(feature = "components")]
fn tell_press_on_float(window: HWND) {
    let floats = floating_overlays(cover::host_of(window));
    let pressed = hwnd_handle(window);
    if floats.last().is_none_or(|top| top.window == pressed) {
        return;
    }
    if let Some(surface) = floats
        .iter()
        .find(|float| float.window == pressed)
        .and_then(|float| lingxia_platform::windows::windows_float_surface_id(&float.webtag_key))
    {
        // The layout may be waiting for this window's thread.
        std::thread::spawn(move || {
            // The one window's layout is the same from every lxapp.
            if let Some(lxapp) = lxapp::try_get(&lxapp::get_current_lxapp().0) {
                lxapp.focus_shell_surface(&surface);
            }
        });
    }
}

/// The floats of `owner` in their z-order, the lowest first.
fn floating_overlays(owner: HWND) -> Vec<FloatingOverlay> {
    FLOATING_OVERLAYS
        .get()
        .and_then(|floats| floats.lock().ok())
        .and_then(|floats| floats.get(&hwnd_handle(owner)).cloned())
        .unwrap_or_default()
}

fn update_floating_overlay(webtag_key: &str, update: impl FnOnce(&mut FloatingOverlay)) {
    if let Some(mut floats) = FLOATING_OVERLAYS.get().and_then(|f| f.lock().ok())
        && let Some(overlay) = floats
            .values_mut()
            .flatten()
            .find(|overlay| overlay.webtag_key == webtag_key)
    {
        update(overlay);
    }
}

fn unregister_floating_overlay(webtag_key: &str) {
    if let Some(mut floats) = FLOATING_OVERLAYS.get().and_then(|f| f.lock().ok()) {
        for overlays in floats.values_mut() {
            overlays.retain(|overlay| overlay.webtag_key != webtag_key);
        }
        floats.retain(|_, overlays| !overlays.is_empty());
    }
    clear_surface_interaction(webtag_key);
}

pub fn configure_webview_surface_interaction(
    webtag: &WebTag,
    close_button: bool,
    dismiss_on_outside: bool,
    modal: bool,
) -> StdResult<()> {
    log::debug!(
        "configure surface interaction: webtag={} close_button={} dismiss_on_outside={} modal={}",
        webtag.key(),
        close_button,
        dismiss_on_outside,
        modal
    );
    let hwnd = window_handle_for_key(webtag.key())
        .or_else(|| {
            find_webview_handler(webtag)
                .map(|handler| hwnd_from_handle(handler.native_view().window))
        })
        .ok_or_else(|| handler_not_ready(webtag))?;
    let key = webtag.key().to_string();
    let interaction = SurfaceInteractionState {
        close_button,
        dismiss_on_outside,
        modal,
    };
    if surface_interaction(&key).as_ref() == Some(&interaction) {
        return Ok(());
    }

    clear_surface_interaction(&key);
    if let Ok(mut interactions) = SURFACE_INTERACTIONS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        interactions.insert(key.clone(), interaction);
    }
    // Its ground is what these make of it.
    if let Some(owner) = floating_overlay_owner(&key) {
        sync_window_layout(owner);
    }
    if !close_button {
        return Ok(());
    }
    let handle = hwnd_handle(hwnd);
    let key_for_button = key.clone();
    if !post_to_window_thread(
        handle,
        Box::new(move || {
            let hwnd = hwnd_from_handle(handle);
            show_surface_close_button(hwnd, key_for_button);
        }),
    ) {
        clear_surface_interaction(&key);
        return Err(WebViewError::WebView(
            "failed to configure surface interaction on the window thread".to_string(),
        ));
    }
    Ok(())
}

fn clear_surface_interaction(webtag_key: &str) {
    remove_surface_close_button(webtag_key);
    if let Some(mut interactions) = SURFACE_INTERACTIONS
        .get()
        .and_then(|interactions| interactions.lock().ok())
    {
        interactions.remove(webtag_key);
    }
}

fn surface_interaction(webtag_key: &str) -> Option<SurfaceInteractionState> {
    SURFACE_INTERACTIONS
        .get()
        .and_then(|interactions| interactions.lock().ok())
        .and_then(|interactions| interactions.get(webtag_key).cloned())
}

fn dismisses_on_outside(webtag_key: &str) -> bool {
    surface_interaction(webtag_key).is_some_and(|state| state.dismiss_on_outside)
}

/// Whether nothing under the ground of this float is reached.
fn is_modal(webtag_key: &str) -> bool {
    surface_interaction(webtag_key).is_some_and(|state| state.modal)
}

/// Whether the page of an address in the float `webtag_key` has something to see.
#[cfg(feature = "components")]
fn address_has_drawn(webtag_key: &str) -> bool {
    floating_overlay_host(webtag_key).is_none_or(|host| {
        floating_overlays(host)
            .iter()
            .any(|float| float.webtag_key == webtag_key && float.content_drawn)
    })
}

/// Exclusive-tray flyout: hide when the user clicks away, like Steam / Discord /
/// Clash. Skip the hide when the cursor is on the notify icon so the following
/// `NIN_SELECT` can toggle instead of hiding-then-showing (flicker).
#[cfg(feature = "runtime")]
fn dismiss_tray_popover_on_deactivate(hwnd: HWND, wparam: WPARAM) {
    if (wparam.0 & 0xffff) as u32 != WindowsAndMessaging::WA_INACTIVE {
        return;
    }
    if !is_tray_popover(hwnd) || !host_window_is_visible(hwnd_handle(hwnd)) {
        return;
    }
    if POPOVER_SHOWING.get() {
        return;
    }
    // The cover on it took the keyboard; the flyout would take the cover with it.
    if cover::is_covered(hwnd) {
        return;
    }
    if crate::tray_icon::cursor_over_icon() {
        return;
    }
    hide_exclusive_tray_popover_hwnd(hwnd);
}

fn hide_exclusive_tray_popover_hwnd(hwnd: HWND) {
    if !is_tray_popover(hwnd) {
        return;
    }
    unsafe {
        let _ = WindowsAndMessaging::ShowWindow(hwnd, WindowsAndMessaging::SW_HIDE);
    }
}

/// Hide the exclusive-tray flyout if it is up. Used when a workspace window
/// opens or the notify-icon context menu appears.
pub(crate) fn hide_exclusive_tray_popover() {
    let handle = TRAY_POPOVER_HWND.load(Ordering::Relaxed);
    if handle == 0 {
        return;
    }
    hide_exclusive_tray_popover_hwnd(hwnd_from_handle(handle));
}

#[cfg(feature = "runtime")]
pub(crate) fn tray_popover_window_handle() -> Option<isize> {
    let handle = TRAY_POPOVER_HWND.load(Ordering::Relaxed);
    if handle == 0 {
        return None;
    }
    let hwnd = hwnd_from_handle(handle);
    if !is_valid_host_window(hwnd) {
        return None;
    }
    Some(handle)
}

fn pointer_buttons_down() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
        .into_iter()
        .any(|key| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0)
}

fn floating_overlay_owner(webtag_key: &str) -> Option<HWND> {
    floating_overlay_host(webtag_key).filter(|owner| is_valid_host_window(*owner))
}

/// The host of a float, also while that is minimized.
fn floating_overlay_host(webtag_key: &str) -> Option<HWND> {
    FLOATING_OVERLAYS
        .get()
        .and_then(|floats| floats.lock().ok())
        .and_then(|floats| {
            floats
                .iter()
                .find(|(_, overlays)| {
                    overlays
                        .iter()
                        .any(|overlay| overlay.webtag_key == webtag_key)
                })
                .map(|(owner, _)| hwnd_from_handle(*owner))
        })
        .filter(|owner| is_window_handle_valid(hwnd_handle(*owner)))
}

/// Where the float `window` belongs in `owner`, when that has room for one.
fn floating_overlay_rect(
    owner: HWND,
    window: HWND,
    layout: &FloatingOverlayLayout,
) -> Option<RECT> {
    floating_overlay_place(owner, window, layout).map(|rect| ground::on_its_way(window, rect))
}

/// Where a float belongs. `None` while its host has no area, as a minimized one.
fn floating_overlay_place(
    owner: HWND,
    window: HWND,
    layout: &FloatingOverlayLayout,
) -> Option<RECT> {
    cover::reference_rect(owner, window, layout.anchor_webtag_key.as_deref())
        .map(|bounds| layout.rect_in(bounds, window_css_scale(owner)))
}

fn sync_floating_overlays(owner: HWND) {
    for overlay in floating_overlays(owner) {
        let Some(window) = window_handle_for_key(&overlay.webtag_key) else {
            continue;
        };
        // A restored host is laid out before its floats are back; a cover has to fit it then.
        if overlay.waiting
            || overlay.kept_back
            || !webtag_is_visible(&overlay.webtag_key) && !cover::spans_window(window)
        {
            continue;
        }
        if !is_window_handle_valid(hwnd_handle(window)) {
            continue;
        }
        let Some(rect) = floating_overlay_rect(owner, window, &overlay.layout) else {
            continue;
        };
        let mut current = RECT::default();
        if unsafe { WindowsAndMessaging::GetWindowRect(window, &mut current) }.is_err()
            || current == rect
        {
            continue;
        }
        let size_changed = current.right - current.left != rect.right - rect.left
            || current.bottom - current.top != rect.bottom - rect.top;
        if size_changed {
            dress_floating_overlay(window, Some(owner), rect, overlay.layout.cover);
        }
        let mut flags = WindowsAndMessaging::SWP_NOZORDER
            | WindowsAndMessaging::SWP_NOACTIVATE
            | WindowsAndMessaging::SWP_NOCOPYBITS;
        if size_changed {
            flags |= WindowsAndMessaging::SWP_FRAMECHANGED;
        }
        let _ = cover::place(window, None, rect, flags);
    }
}

/// Re-raises the owner's visible floating surfaces, then its device frame's overlays, above
/// its chrome popups: the tab and navigation bar overlays reposition with HWND_TOP on every
/// layout pass, which would otherwise stack them over an open float, the capsule and the
/// rounded screen corners.
fn raise_floating_overlays(owner: HWND) {
    let above = cover::top_for(owner);
    for overlay in floating_overlays(owner) {
        if !webtag_is_visible(&overlay.webtag_key) {
            continue;
        }
        if let Some(float) = window_handle_for_key(&overlay.webtag_key)
            && is_window_handle_valid(hwnd_handle(float))
        {
            for window in [ground::under(float), Some(float)].into_iter().flatten() {
                unsafe {
                    let _ = WindowsAndMessaging::SetWindowPos(
                        window,
                        Some(above),
                        0,
                        0,
                        0,
                        0,
                        WindowsAndMessaging::SWP_NOMOVE
                            | WindowsAndMessaging::SWP_NOSIZE
                            | WindowsAndMessaging::SWP_NOACTIVATE,
                    );
                }
            }
        }
    }
    #[cfg(feature = "device-frame")]
    crate::device_frame::raise_device_frame_overlays(hwnd_handle(owner));
    #[cfg(feature = "runtime")]
    crate::dev_service_mark::raise(owner);
}

/// Compact-width breakpoint below which page surfaces drill in full-screen.
fn phone_drill_max_width() -> i32 {
    crate::dpi::px(600)
}

/// Full-screen drill surfaces per host window (`owner -> surface webtag`),
/// so the transparent tab bar hides underneath them.
static FULLSCREEN_DRILLS: OnceLock<Mutex<HashMap<isize, String>>> = OnceLock::new();

#[cfg(feature = "shell-chrome")]
pub(crate) fn fullscreen_drill_visible(owner: HWND) -> bool {
    FULLSCREEN_DRILLS
        .get()
        .and_then(|drills| drills.lock().ok())
        .and_then(|drills| drills.get(&hwnd_handle(owner)).cloned())
        .is_some_and(|webtag_key| webtag_is_visible(&webtag_key))
}

/// Presents a page surface full-screen over the phone-sized host, mirroring
/// the macOS runner's drill-in: the surface covers the whole device screen
/// (tab bar included) with a floating back affordance to return.
fn present_webview_fullscreen_drill(
    webtag: &WebTag,
    handler: &WindowsWebViewHandler,
    hwnd: HWND,
    owner: HWND,
) -> StdResult<()> {
    unsafe {
        let _ = WindowsAndMessaging::SetWindowLongPtrW(
            hwnd,
            WindowsAndMessaging::GWLP_HWNDPARENT,
            owner.0 as isize,
        );
        let style = WindowsAndMessaging::GetWindowLongPtrW(hwnd, WindowsAndMessaging::GWL_STYLE);
        let borderless = (style
            & !(WS_SIZEBOX.0 as isize
                | WindowsAndMessaging::WS_CAPTION.0 as isize
                | WS_MAXIMIZEBOX.0 as isize
                | WS_MINIMIZEBOX.0 as isize))
            | WS_POPUP.0 as isize;
        if borderless != style {
            WindowsAndMessaging::SetWindowLongPtrW(
                hwnd,
                WindowsAndMessaging::GWL_STYLE,
                borderless,
            );
        }
    }
    let forward = comes_forward();
    let activate = if forward {
        WindowsAndMessaging::SET_WINDOW_POS_FLAGS(0)
    } else {
        WindowsAndMessaging::SWP_NOACTIVATE
    };
    let mut client = RECT::default();
    let mut origin = POINT { x: 0, y: 0 };
    unsafe {
        let _ = WindowsAndMessaging::GetClientRect(owner, &mut client);
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(owner, &mut origin);
        WindowsAndMessaging::SetWindowPos(
            hwnd,
            Some(WindowsAndMessaging::HWND_TOP),
            origin.x,
            origin.y,
            client.right - client.left,
            client.bottom - client.top,
            WindowsAndMessaging::SWP_SHOWWINDOW | WindowsAndMessaging::SWP_FRAMECHANGED | activate,
        )
        .map_err(|err| WebViewError::WebView(format!("SetWindowPos failed: {err}")))?;
        if forward {
            let _ = WindowsAndMessaging::BringWindowToTop(hwnd);
        }
    }
    #[cfg(feature = "runtime")]
    crate::dev_service_mark::raise(owner);
    handler.set_content_visible(true)?;
    set_window_handle(webtag.key(), hwnd);
    set_host_active_webtag(hwnd, webtag.key());
    sync_window_layout(hwnd);
    mark_active(webtag);
    notify_webtag_visibility(webtag.key(), true);
    if let Ok(mut drills) = FULLSCREEN_DRILLS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        drills.insert(hwnd_handle(owner), webtag.key().to_string());
    }
    // Hiding the tab bar under the drill; the next owner layout pass with
    // the drill gone restores it.
    sync_window_layout(owner);
    let drill = hwnd_handle(hwnd);
    let webtag_key = webtag.key().to_string();
    post_to_window_thread(
        drill,
        Box::new(move || show_drill_back_button(hwnd_from_handle(drill), webtag_key)),
    );
    Ok(())
}

fn drill_back_size() -> i32 {
    crate::dpi::px(28)
}
fn drill_back_margin() -> i32 {
    crate::dpi::px(12)
}

/// Floating drill-in back affordance pinned to the surface's top-left, the
/// phone gesture to dismiss a full-screen surface (macOS runner parity).
fn show_drill_back_button(drill: HWND, webtag_key: String) {
    let class = drill_back_class();
    let user_data = Box::into_raw(Box::new(webtag_key));
    let Ok(button) = (unsafe {
        WindowsAndMessaging::CreateWindowExW(
            WindowsAndMessaging::WS_EX_LAYERED
                | WindowsAndMessaging::WS_EX_TOOLWINDOW
                | WindowsAndMessaging::WS_EX_NOACTIVATE,
            class,
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            drill_back_size(),
            drill_back_size(),
            Some(drill),
            None,
            LibraryLoader::GetModuleHandleW(None)
                .ok()
                .map(|module| HINSTANCE(module.0)),
            Some(user_data.cast()),
        )
    }) else {
        let _ = unsafe { Box::from_raw(user_data) };
        return;
    };
    let mut rect = RECT::default();
    unsafe {
        let _ = WindowsAndMessaging::GetWindowRect(drill, &mut rect);
        let _ = WindowsAndMessaging::SetWindowPos(
            button,
            Some(WindowsAndMessaging::HWND_TOP),
            rect.left + drill_back_margin(),
            rect.top + drill_back_margin(),
            drill_back_size(),
            drill_back_size(),
            WindowsAndMessaging::SWP_NOACTIVATE | WindowsAndMessaging::SWP_SHOWWINDOW,
        );
    }
    upload_drill_back_button(button);
}

fn drill_back_class() -> PCWSTR {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(|| {
        let module = unsafe { LibraryLoader::GetModuleHandleW(None) }
            .map(|module| HINSTANCE(module.0))
            .unwrap_or_default();
        let cursor =
            unsafe { WindowsAndMessaging::LoadCursorW(None, WindowsAndMessaging::IDC_ARROW) }
                .unwrap_or_default();
        let class = WNDCLASSW {
            lpfnWndProc: Some(drill_back_proc),
            hInstance: module,
            hCursor: cursor,
            cbWndExtra: 0,
            lpszClassName: w!("LingXiaDrillBack"),
            ..Default::default()
        };
        if unsafe { WindowsAndMessaging::RegisterClassW(&class) } == 0 {
            log::error!(
                "drill back class registration failed: {}",
                windows::core::Error::from_thread()
            );
        }
    });
    w!("LingXiaDrillBack")
}

unsafe extern "system" fn drill_back_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WindowsAndMessaging::WM_NCCREATE => {
            let create = lparam.0 as *const WindowsAndMessaging::CREATESTRUCTW;
            if !create.is_null() {
                unsafe {
                    WindowsAndMessaging::SetWindowLongPtrW(
                        hwnd,
                        WindowsAndMessaging::GWLP_USERDATA,
                        (*create).lpCreateParams as isize,
                    );
                }
            }
            LRESULT(1)
        }
        WindowsAndMessaging::WM_SHOWWINDOW
            if unsafe { WindowsAndMessaging::GetWindow(hwnd, WindowsAndMessaging::GW_OWNER) }
                .is_ok_and(|surface| cover::stays_with_its_lxapp(surface, wparam, lparam)) =>
        {
            LRESULT(0)
        }
        WindowsAndMessaging::WM_MOUSEACTIVATE => {
            LRESULT(WindowsAndMessaging::MA_NOACTIVATE as isize)
        }
        WindowsAndMessaging::WM_LBUTTONUP => {
            let raw = unsafe {
                WindowsAndMessaging::GetWindowLongPtrW(hwnd, WindowsAndMessaging::GWLP_USERDATA)
            } as *const String;
            if !raw.is_null() {
                let webtag_key = unsafe { (*raw).clone() };
                invoke_button_close_handler(&webtag_key);
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_NCDESTROY => {
            let raw = unsafe {
                WindowsAndMessaging::GetWindowLongPtrW(hwnd, WindowsAndMessaging::GWLP_USERDATA)
            } as *mut String;
            if !raw.is_null() {
                let _ = unsafe { Box::from_raw(raw) };
            }
            unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        _ => unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Uploads the back button: a 35%-black circle with a white chevron.
fn upload_drill_back_button(hwnd: HWND) {
    let size = drill_back_size();
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return;
        }
        let dc = CreateCompatibleDC(Some(screen));
        if dc.is_invalid() {
            let _ = ReleaseDC(None, screen);
            return;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(dc);
            let _ = ReleaseDC(None, screen);
            return;
        };
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(dc);
            let _ = ReleaseDC(None, screen);
            return;
        }
        let old_bitmap = SelectObject(dc, HGDIOBJ(bitmap.0));
        let pixel_count = (size * size) as usize;
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), pixel_count);
        paint_round_glyph_button(pixels, size, 0x59, &[&DRILL_BACK_CHEVRON]);
        let dib_size = SIZE { cx: size, cy: size };
        let origin = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let _ = WindowsAndMessaging::UpdateLayeredWindow(
            hwnd,
            Some(screen),
            None,
            Some(&dib_size),
            Some(dc),
            Some(&origin),
            COLORREF(0),
            Some(&blend),
            WindowsAndMessaging::ULW_ALPHA,
        );
        if !old_bitmap.is_invalid() {
            let _ = SelectObject(dc, old_bitmap);
        }
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(dc);
        let _ = ReleaseDC(None, screen);
    }
}

/// Back chevron and close cross, as polylines in units of the button side.
/// Proportional coordinates keep the glyph centred at every DPI; fixed pixel
/// coordinates drew it into the top-left of a scaled button.
const DRILL_BACK_CHEVRON: [(f32, f32); 3] = [(0.607, 0.286), (0.393, 0.5), (0.607, 0.714)];
const SURFACE_CLOSE_CROSS: [[(f32, f32); 2]; 2] = [
    [(0.3125, 0.3125), (0.6875, 0.6875)],
    [(0.6875, 0.3125), (0.3125, 0.6875)],
];

/// A translucent black disc (`dim` alpha) with white, round-capped,
/// anti-aliased strokes, as premultiplied BGRA. Outside the disc is clear.
fn paint_round_glyph_button(pixels: &mut [u32], size: i32, dim: u32, strokes: &[&[(f32, f32)]]) {
    let side = size as f32;
    let radius = side / 2.0;
    let half_width = side / 32.0;
    let segments: Vec<((f32, f32), (f32, f32))> = strokes
        .iter()
        .flat_map(|stroke| stroke.windows(2))
        .map(|pair| {
            (
                (pair[0].0 * side, pair[0].1 * side),
                (pair[1].0 * side, pair[1].1 * side),
            )
        })
        .collect();
    for y in 0..size {
        for x in 0..size {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let (dx, dy) = (px - radius, py - radius);
            let disc = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            let distance = segments
                .iter()
                .map(|&(a, b)| segment_distance((px, py), a, b))
                .fold(f32::MAX, f32::min);
            let glyph = (half_width - distance + 0.5).clamp(0.0, 1.0) * disc;
            let backdrop = dim as f32 / 255.0 * disc;
            // White glyph over black backdrop: alpha composites, and the
            // premultiplied colour is the glyph's coverage alone.
            let alpha = glyph + backdrop * (1.0 - glyph);
            let a = (alpha * 255.0).round() as u32;
            let c = (glyph * 255.0).round() as u32;
            pixels[(y * size + x) as usize] = (a << 24) | (c << 16) | (c << 8) | c;
        }
    }
}

fn segment_distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (abx, aby) = (b.0 - a.0, b.1 - a.1);
    let length = abx * abx + aby * aby;
    let t = if length == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * abx + (p.1 - a.1) * aby) / length).clamp(0.0, 1.0)
    };
    let (cx, cy) = (a.0 + t * abx, a.1 + t * aby);
    ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt()
}

fn surface_close_size() -> i32 {
    crate::dpi::px(32)
}
fn surface_close_name() -> windows::core::HSTRING {
    #[cfg(feature = "shell-chrome")]
    let name = lingxia_logic::i18n::t(lingxia_logic::I18nKey::CommonClose);
    #[cfg(not(feature = "shell-chrome"))]
    let name = "Close";
    name.into()
}

/// The app's language changed, which no layout has to follow.
#[cfg(feature = "shell-chrome")]
pub(crate) fn rename_window_buttons() {
    full_chrome_caption::rename_caption_buttons();
    let buttons: Vec<SurfaceCloseButton> = SURFACE_CLOSE_BUTTONS
        .get()
        .and_then(|buttons| buttons.lock().ok())
        .map(|buttons| buttons.values().copied().collect())
        .unwrap_or_default();
    for button in buttons {
        let _ = post_to_window_thread(
            button.surface,
            Box::new(move || unsafe {
                let _ = WindowsAndMessaging::SetWindowTextW(
                    hwnd_from_handle(button.window),
                    &surface_close_name(),
                );
            }),
        );
    }
}

fn show_surface_close_button(surface: HWND, webtag_key: String) {
    if let Some(existing) = SURFACE_CLOSE_BUTTONS
        .get()
        .and_then(|buttons| buttons.lock().ok())
        .and_then(|buttons| buttons.get(&webtag_key).copied())
        .filter(|button| is_window_handle_valid(button.window))
    {
        sync_surface_close_button(surface, hwnd_from_handle(existing.window));
        return;
    }

    let class = surface_close_class();
    let user_data = Box::into_raw(Box::new(webtag_key.clone()));
    let name = surface_close_name();
    let Ok(button) = (unsafe {
        WindowsAndMessaging::CreateWindowExW(
            WindowsAndMessaging::WS_EX_LAYERED
                | WindowsAndMessaging::WS_EX_TOOLWINDOW
                | WindowsAndMessaging::WS_EX_NOACTIVATE,
            class,
            &name,
            WS_POPUP,
            0,
            0,
            surface_close_size(),
            surface_close_size(),
            Some(surface),
            None,
            LibraryLoader::GetModuleHandleW(None)
                .ok()
                .map(|module| HINSTANCE(module.0)),
            Some(user_data.cast()),
        )
    }) else {
        let _ = unsafe { Box::from_raw(user_data) };
        log::error!(
            "surface close button creation failed: {}",
            windows::core::Error::from_thread()
        );
        return;
    };
    if let Ok(mut buttons) = SURFACE_CLOSE_BUTTONS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        buttons.insert(
            webtag_key.clone(),
            SurfaceCloseButton {
                window: hwnd_handle(button),
                surface: hwnd_handle(surface),
            },
        );
    }
    sync_surface_close_button(surface, button);
    upload_surface_close_button(button);
    log::debug!("surface close button shown for {webtag_key}");
}

/// The button is a window of its own, and shows only while its surface does.
fn sync_surface_close_button(surface: HWND, button: HWND) {
    let mut rect = RECT::default();
    if unsafe { WindowsAndMessaging::GetWindowRect(surface, &mut rect) }.is_err() {
        return;
    }
    let margin = crate::dpi::px(12);
    let shows = if is_window_visible(surface) {
        WindowsAndMessaging::SWP_SHOWWINDOW
    } else {
        WindowsAndMessaging::SWP_HIDEWINDOW
    };
    unsafe {
        let _ = WindowsAndMessaging::SetWindowPos(
            button,
            Some(cover::top_for(cover::host_of(surface))),
            rect.right - margin - surface_close_size(),
            rect.top + margin,
            surface_close_size(),
            surface_close_size(),
            WindowsAndMessaging::SWP_NOACTIVATE | shows,
        );
    }
}

fn sync_surface_close_button_for_webtag(surface: HWND, webtag_key: &str) {
    let button = SURFACE_CLOSE_BUTTONS
        .get()
        .and_then(|buttons| buttons.lock().ok())
        .and_then(|buttons| buttons.get(webtag_key).copied());
    if let Some(button) = button.filter(|button| button.surface == hwnd_handle(surface)) {
        sync_surface_close_button(surface, hwnd_from_handle(button.window));
    }
}

fn remove_surface_close_button(webtag_key: &str) {
    let button = SURFACE_CLOSE_BUTTONS
        .get()
        .and_then(|buttons| buttons.lock().ok())
        .and_then(|mut buttons| buttons.remove(webtag_key));
    let Some(button) = button else {
        return;
    };
    let window = hwnd_from_handle(button.window);
    if !is_window_handle_valid(button.window) {
        return;
    }
    unsafe {
        let _ = WindowsAndMessaging::ShowWindow(window, WindowsAndMessaging::SW_HIDE);
    }
    let surface = button.surface;
    if !post_to_window_thread(
        surface,
        Box::new(move || unsafe {
            let _ = WindowsAndMessaging::DestroyWindow(hwnd_from_handle(button.window));
        }),
    ) {
        log::debug!("surface close button owner is already gone");
    }
}

fn surface_close_class() -> PCWSTR {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(|| {
        let module = unsafe { LibraryLoader::GetModuleHandleW(None) }
            .map(|module| HINSTANCE(module.0))
            .unwrap_or_default();
        let cursor =
            unsafe { WindowsAndMessaging::LoadCursorW(None, WindowsAndMessaging::IDC_ARROW) }
                .unwrap_or_default();
        let class = WNDCLASSW {
            lpfnWndProc: Some(drill_back_proc),
            hInstance: module,
            hCursor: cursor,
            lpszClassName: w!("LingXiaSurfaceClose"),
            ..Default::default()
        };
        if unsafe { WindowsAndMessaging::RegisterClassW(&class) } == 0 {
            log::error!(
                "surface close class registration failed: {}",
                windows::core::Error::from_thread()
            );
        }
    });
    w!("LingXiaSurfaceClose")
}

fn upload_surface_close_button(hwnd: HWND) {
    let size = surface_close_size();
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return;
        }
        let dc = CreateCompatibleDC(Some(screen));
        if dc.is_invalid() {
            let _ = ReleaseDC(None, screen);
            return;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(dc);
            let _ = ReleaseDC(None, screen);
            return;
        };
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(dc);
            let _ = ReleaseDC(None, screen);
            return;
        }
        let old_bitmap = SelectObject(dc, HGDIOBJ(bitmap.0));
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (size * size) as usize);
        paint_round_glyph_button(
            pixels,
            size,
            0x73,
            &[&SURFACE_CLOSE_CROSS[0], &SURFACE_CLOSE_CROSS[1]],
        );
        let dib_size = SIZE { cx: size, cy: size };
        let origin = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let _ = WindowsAndMessaging::UpdateLayeredWindow(
            hwnd,
            Some(screen),
            None,
            Some(&dib_size),
            Some(dc),
            Some(&origin),
            COLORREF(0),
            Some(&blend),
            WindowsAndMessaging::ULW_ALPHA,
        );
        if !old_bitmap.is_invalid() {
            let _ = SelectObject(dc, old_bitmap);
        }
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(dc);
        let _ = ReleaseDC(None, screen);
    }
}

fn overlay_reference_rect(hwnd: HWND) -> RECT {
    // Size/place the overlay against the HOST (the device-frame content window),
    // never the active webtag: once an overlay is presented it *becomes* the
    // active webtag, so referencing the active content here would measure the
    // overlay against itself and let its size drift on every hide/show. Excluding
    // the overlay (`hwnd`) pins it to the device-frame content instead.
    if let Some(host) = active_host_window_except(Some(hwnd))
        && let Some(rect) = overlay_reference_rect_for_host(host)
    {
        return rect;
    }

    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            return info.rcWork;
        }
    }

    RECT {
        left: 0,
        top: 0,
        right: 1024,
        bottom: 768,
    }
}

/// Screen rect of the webview area of the attached panel showing `webtag_key`,
/// if that panel is laid out in `host` with room for a float.
fn overlay_reference_rect_for_panel(host: HWND, webtag_key: &str) -> Option<RECT> {
    let host_key = active_webtag_key_for_window(host)?;
    let mut client = RECT::default();
    unsafe { WindowsAndMessaging::GetClientRect(host, &mut client) }.ok()?;
    let attached = attached_layout_for_window(host, &host_key, client)?;
    let panel = attached
        .panels
        .iter()
        .find(|panel| panel.webtag_key == webtag_key)?;
    let mut rect = panel.rect;
    rect.top = panel_webview_top(&panel.panel_id, panel.rect, panel.header_rect);
    let rect = normalize_rect(rect);
    if rect.right - rect.left <= 2 * overlay_margin()
        || rect.bottom - rect.top <= 2 * overlay_margin()
    {
        return None;
    }
    let mut origin = POINT {
        x: rect.left,
        y: rect.top,
    };
    unsafe {
        if !windows::Win32::Graphics::Gdi::ClientToScreen(host, &mut origin).as_bool() {
            return None;
        }
    }
    Some(RECT {
        left: origin.x,
        top: origin.y,
        right: origin.x + (rect.right - rect.left),
        bottom: origin.y + (rect.bottom - rect.top),
    })
}

fn overlay_reference_rect_for_host(host: HWND) -> Option<RECT> {
    let host_key = active_webtag_key_for_window(host)?;
    let client = content_rect_for_window(host, &host_key);
    #[cfg(feature = "shell-chrome")]
    let client = {
        let mut client = client;
        let mut host_client = RECT::default();
        if unsafe { WindowsAndMessaging::GetClientRect(host, &mut host_client) }.is_ok() {
            let layout = current_window_layout(&host_key);
            if let Some(navbar) = crate::shell::top_navbar_rect(host_client, &layout) {
                // Floating surfaces (drawers, sheets, popovers) sit above the
                // page's navigation bar while staying clear of the status bar /
                // window caption strip above it.
                client.top = client.top.min(navbar.top);
            }
            if let Some(tabbar) = crate::shell::bottom_tabbar_rect(host_client, &layout) {
                // Floating surfaces are presented above shell chrome. An opaque
                // bottom tab bar shortens the main content rect, but must not
                // shorten a bottom sheet or the bar remains exposed below it.
                client.bottom = client.bottom.max(tabbar.bottom);
            }
        }
        client
    };
    let width = client.right - client.left;
    let height = client.bottom - client.top;
    if width <= 2 * overlay_margin() || height <= 2 * overlay_margin() {
        return None;
    }
    let mut origin = POINT {
        x: client.left,
        y: client.top,
    };
    unsafe {
        if !windows::Win32::Graphics::Gdi::ClientToScreen(host, &mut origin).as_bool() {
            return None;
        }
    }
    Some(RECT {
        left: origin.x,
        top: origin.y,
        right: origin.x + width,
        bottom: origin.y + height,
    })
}

/// `width`/`height` are CSS px; `scale` maps them to the physical `bounds`.
fn overlay_rect(bounds: RECT, placement: &WindowsFloatPlacement, scale: f64) -> RECT {
    let position = placement.position;
    let pixels = |length: f64| (length * scale).round() as i32;
    let bounds_width = (bounds.right - bounds.left).max(1);
    let bounds_height = (bounds.bottom - bounds.top).max(1);
    // Honor the caller's extent — an absolute size, else a fraction of the host
    // content (`*_ratio`), else the floating-card default — always clamped to the
    // host content so the surface fits inside it (e.g. the device frame). A ratio
    // is a fraction of the content, so `width_ratio = 1.0` is a full-width sheet;
    // this matches the cross-platform surface contract honored on macOS/iOS.
    let overlay_width = resolve_overlay_extent(
        placement.width * scale,
        placement.width_ratio,
        bounds_width,
        pixels(placement.default_size[0]),
        pixels(placement.min_size[0]),
    );
    let overlay_height = resolve_overlay_extent(
        placement.height * scale,
        placement.height_ratio,
        bounds_height,
        pixels(placement.default_size[1]),
        pixels(placement.min_size[1]),
    );

    // A surface that fills the cross axis is a sheet: flush to its anchored edge
    // and the cross edges (no margin). A smaller one is a floating card: inset by
    // a margin and centered on the free axis.
    let full_w = overlay_width >= bounds_width;
    let full_h = overlay_height >= bounds_height;
    let center_x = bounds.left + (bounds_width - overlay_width) / 2;
    let center_y = bounds.top + (bounds_height - overlay_height) / 2;
    let (x, y) = match position {
        1 => (
            if full_w { bounds.left } else { center_x },
            bounds.bottom - overlay_height - if full_w { 0 } else { overlay_margin() },
        ),
        2 => (
            bounds.left + if full_h { 0 } else { overlay_margin() },
            if full_h { bounds.top } else { center_y },
        ),
        3 => (
            bounds.right - overlay_width - if full_h { 0 } else { overlay_margin() },
            if full_h { bounds.top } else { center_y },
        ),
        4 => (
            if full_w { bounds.left } else { center_x },
            bounds.top + if full_w { 0 } else { overlay_margin() },
        ),
        _ => (center_x, center_y),
    };

    let left = x.clamp(bounds.left, (bounds.right - overlay_width).max(bounds.left));
    let top = y.clamp(bounds.top, (bounds.bottom - overlay_height).max(bounds.top));
    RECT {
        left,
        top,
        right: left + overlay_width,
        bottom: top + overlay_height,
    }
}

fn resolve_overlay_extent(
    absolute: f64,
    ratio: f64,
    reference: i32,
    fallback: i32,
    min: i32,
) -> i32 {
    let value = if absolute.is_finite() && absolute > 0.0 {
        absolute.round() as i32
    } else if ratio.is_finite() && ratio > 0.0 {
        (reference as f64 * ratio.clamp(0.0, 1.0)).round() as i32
    } else {
        // The floating-card default never fills the host: keep a margin on a
        // phone-narrow host so the card still reads as floating.
        fallback.min(reference - 2 * overlay_margin())
    };
    // Never exceed the host content; floor at the min capped to the content so a
    // frame narrower than the min can still host a (full-bleed) surface.
    value.clamp(min.min(reference), reference)
}

pub fn resize_host_window_content(webtag: &WebTag, width: i32, height: i32) -> StdResult<()> {
    if width <= 0 || height <= 0 {
        return Err(WebViewError::WebView(format!(
            "invalid window content size {width}x{height}"
        )));
    }
    let snapshot = webview_window_snapshot(webtag)?;
    let hwnd = hwnd_from_handle(snapshot.window_id as isize);
    let (target_outer_width, target_outer_height) =
        window_size_for_content(&snapshot, Some(width), Some(height));
    unsafe {
        WindowsAndMessaging::SetWindowPos(
            hwnd,
            None,
            0,
            0,
            target_outer_width,
            target_outer_height,
            WindowsAndMessaging::SWP_NOMOVE
                | WindowsAndMessaging::SWP_NOZORDER
                | WindowsAndMessaging::SWP_NOACTIVATE,
        )
        .map_err(|err| WebViewError::WebView(format!("SetWindowPos failed: {err}")))?;
    }
    Ok(())
}

fn window_size_for_content(
    frame: &WindowsWebViewWindowSnapshot,
    width: Option<i32>,
    height: Option<i32>,
) -> (i32, i32) {
    let scale = window_css_scale(hwnd_from_handle(frame.window_id as isize));
    (
        workspace::outer_extent(width, scale, frame.window_width, frame.content_width),
        workspace::outer_extent(height, scale, frame.window_height, frame.content_height),
    )
}

/// Whether `webtag_key` can be a group-main restore target: any lxapp page
/// qualifies; a browser tab does not (closing the last tab must fall back to
/// the covered lxapp page, not another tab).
fn group_main_restore_candidate(webtag_key: &str) -> bool {
    #[cfg(feature = "components")]
    if webtag_for_key(webtag_key).is_some_and(|webtag| {
        lxapp::open_region(&webtag.extract_appid()) == Some(lxapp::LxAppOpenRegion::Aside)
    }) {
        // Switching between full-client aside overlays must retain the main
        // that was covered first, not replace it with the previous aside.
        return false;
    }
    #[cfg(feature = "browser-runtime")]
    {
        !webtag_key.starts_with(lingxia_browser::BUILTIN_BROWSER_APPID)
    }
    #[cfg(not(feature = "browser-runtime"))]
    {
        let _ = webtag_key;
        true
    }
}

pub fn restore_presented_group_main() -> StdResult<()> {
    try_restore_presented_group_main().map(|_| ())
}

pub(crate) fn try_restore_presented_group_main() -> StdResult<bool> {
    let Some(host) = active_host_window() else {
        return Ok(false);
    };
    restore_presented_group_main_for_host(host)
}

fn restore_presented_group_main_for_host(host: HWND) -> StdResult<bool> {
    let presented = PRESENTED_GROUP_MAIN
        .get()
        .and_then(|presented| presented.lock().ok())
        .and_then(|mut presented| presented.remove(&hwnd_handle(host)));
    let Some(presented) = presented else {
        log::debug!(
            "Windows group-main restore host={} skipped: no covered main",
            hwnd_handle(host)
        );
        return Ok(false);
    };

    let current = active_webtag_key_for_window(host);
    if current.as_deref().is_some_and(|current| {
        current != presented.covering_key && current != presented.covered_key
    }) {
        // A newer main won the race while a browser close notification was
        // debounced. Never let the stale covered page overwrite that explicit
        // navigation. The covering controller is still retired below by its
        // own destroy path.
        log::debug!(
            "Windows group-main restore host={} skipped: covering={} was replaced by current={current:?}",
            hwnd_handle(host),
            presented.covering_key
        );
        return Ok(false);
    }
    log::debug!(
        "Windows group-main restore host={} target={} current={current:?}",
        hwnd_handle(host),
        presented.covered_key
    );
    let Some(main_webtag) = webtag_for_key(&presented.covered_key) else {
        return Ok(false);
    };
    let Some(main_handler) = find_webview_handler(&main_webtag) else {
        return Ok(false);
    };

    if presented.covering_key != main_webtag.key()
        && !webtag_is_registered_panel(&presented.covering_key)
    {
        if let Some(covering_webtag) = webtag_for_key(&presented.covering_key)
            && let Some(covering_handler) = find_webview_handler(&covering_webtag)
        {
            let _ = covering_handler.set_content_visible(false);
        }
        notify_webtag_visibility(&presented.covering_key, false);
    }
    if webtag_is_visible(main_webtag.key()) {
        main_handler.set_content_visible(false)?;
    }
    set_window_handle(main_webtag.key(), host);
    set_host_active_webtag(host, main_webtag.key());
    sync_window_layout(host);
    main_handler.set_content_visible(true)?;

    mark_active(&main_webtag);
    notify_webtag_visibility(main_webtag.key(), true);
    repaint_window_now(host);
    Ok(true)
}

pub fn show_interactive_host_panel(
    panel_id: &str,
    title: &str,
    body: &str,
    position: WindowsPanelPosition,
) -> StdResult<()> {
    let panels = HOST_PANELS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut panels) = panels.lock() {
        panels.insert(
            panel_id.to_string(),
            HostPanelEntry {
                title: title.to_string(),
                body: body.to_string(),
                position,
                requested_size: None,
                docked: panel_position_is_flush_docked(position),
                maximized: false,
                show_maximize: true,
            },
        );
    }
    // Every layout shows the panel again; only as it comes up does it take the keyboard.
    if panel_comes_up(panel_id) {
        give_keyboard_to_host_panel(panel_id);
    }
    sync_active_host_layout();
    Ok(())
}

/// Marks the panel visible; false when it was already.
fn panel_comes_up(panel_id: &str) -> bool {
    let comes_up = !is_panel_visible(panel_id);
    mark_panel_visible(panel_id, true);
    comes_up
}

pub(crate) fn give_keyboard_to_host_panel(panel_id: &str) {
    focus_host_panel(panel_id);
    focus_active_host_window();
}

pub fn hide_host_panel(panel_id: &str) -> StdResult<()> {
    mark_panel_visible(panel_id, false);
    clear_focused_host_panel(panel_id);
    #[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
    {
        crate::shell::hide_terminal_surface(panel_id);
        crate::shell::close_terminal_search(panel_id);
    }
    sync_active_host_layout();
    Ok(())
}

pub fn release_webview_panel(webtag: &WebTag) -> bool {
    let key = find_webview_handler(webtag)
        .map(|handler| handler.webtag().key().to_string())
        .unwrap_or_else(|| webtag.key().to_string());
    let Some(panel_id) = panel_id_for_webtag(&key) else {
        return false;
    };
    clear_focused_host_panel(&panel_id);
    cleanup_webview_panel(&key)
}

#[cfg(feature = "terminal-runtime")]
pub(crate) fn remove_interactive_host_panel(panel_id: &str) {
    mark_panel_visible(panel_id, false);
    clear_focused_host_panel(panel_id);
    if let Some(panels) = HOST_PANELS.get()
        && let Ok(mut panels) = panels.lock()
    {
        panels.remove(panel_id);
    }
    if let Some(tabs) = PANEL_TABS.get()
        && let Ok(mut tabs) = tabs.lock()
    {
        tabs.remove(panel_id);
    }
    #[cfg(feature = "shell-chrome")]
    if let Some(overrides) = PANEL_POSITION_OVERRIDES.get()
        && let Ok(mut overrides) = overrides.lock()
    {
        overrides.remove(panel_id);
    }
    sync_active_host_layout();
}

pub fn update_host_panel_body(panel_id: &str, body: &str) -> StdResult<()> {
    if let Some(panels) = HOST_PANELS.get()
        && let Ok(mut panels) = panels.lock()
        && let Some(panel) = panels.get_mut(panel_id)
    {
        panel.body = body.to_string();
    }
    repaint_active_host();
    Ok(())
}

#[cfg(feature = "shell-chrome")]
pub(crate) fn set_panel_position_override(panel_id: &str, position: Option<WindowsPanelPosition>) {
    let overrides = PANEL_POSITION_OVERRIDES.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut overrides) = overrides.lock() {
        match position {
            Some(position) => {
                overrides.insert(panel_id.to_string(), position);
            }
            None => {
                overrides.remove(panel_id);
            }
        }
    }

    update_registered_panel_position(panel_id, panel_position_for_id(panel_id));
    sync_active_host_layout();
}

pub fn set_host_panel_tabs(panel_id: &str, tabs: Vec<WindowsHostPanelTab>) -> bool {
    let state = PANEL_TABS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut state) = state.lock() {
        state.insert(panel_id.to_string(), tabs);
        repaint_active_host();
        return true;
    }
    false
}

pub fn set_host_panel_maximized(panel_id: &str, maximized: bool) -> bool {
    let mut updated = false;
    if let Some(panels) = HOST_PANELS.get()
        && let Ok(mut panels) = panels.lock()
        && let Some(panel) = panels.get_mut(panel_id)
    {
        panel.maximized = maximized;
        updated = true;
    }
    if !updated
        && let Some(panels) = WEBVIEW_PANELS.get()
        && let Ok(mut panels) = panels.lock()
        && let Some(panel) = panels.get_mut(panel_id)
    {
        panel.maximized = maximized;
        updated = true;
    }
    if updated {
        sync_active_host_layout();
    }
    updated
}

#[cfg(feature = "terminal-runtime")]
pub(crate) fn set_host_panel_zoom_control_visible(panel_id: &str, visible: bool) -> bool {
    let updated = HOST_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .and_then(|mut panels| {
            let panel = panels.get_mut(panel_id)?;
            panel.show_maximize = visible;
            Some(())
        })
        .is_some();
    if updated {
        repaint_active_host();
    }
    updated
}

pub fn invalidate_host_panel(panel_id: &str) -> bool {
    invalidate_active_host_panel(panel_id)
}

pub fn is_panel_visible(panel_id: &str) -> bool {
    VISIBLE_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .is_some_and(|panels| panels.contains(panel_id))
}

pub fn find_host_window_for_webview(webtag: &WebTag) -> StdResult<WindowsHostWindow> {
    if let Some(content) = find_webview_content_window(webtag) {
        return Ok(WindowsHostWindow {
            window: content.window,
        });
    }
    // reLaunch can create a page whose controller is alive before the host
    // registry is written. Fall back to the WebView's native parent so the
    // runner can still wrap that window in a device frame.
    let handler = find_webview_handler(webtag).ok_or_else(|| {
        WebViewError::WebView(format!("no window registered for {}", webtag.key()))
    })?;
    let hwnd = hwnd_from_handle(handler.native_view().window);
    if !is_valid_host_window(hwnd) {
        return Err(WebViewError::WebView(format!(
            "no window registered for {}",
            webtag.key()
        )));
    }
    set_window_handle(webtag.key(), hwnd);
    Ok(WindowsHostWindow {
        window: hwnd_handle(hwnd),
    })
}

pub fn request_host_window_layout(window: WindowsHostWindow) -> bool {
    if window.window == 0 {
        return false;
    }
    request_host_layout_sync(hwnd_from_handle(window.window))
}

#[cfg(feature = "device-frame")]
pub(crate) fn request_host_window_layout_forced(window: WindowsHostWindow) -> bool {
    if window.window == 0 {
        return false;
    }
    request_host_layout_sync_forced(hwnd_from_handle(window.window))
}

pub fn active_content_screen_rect() -> Option<WindowsContentRect> {
    let webtag = ACTIVE_WEBTAG
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|slot| slot.clone())?;
    let content = find_webview_content_window(&webtag)?;
    let hwnd = hwnd_from_handle(content.window);
    let mut origin = windows::Win32::Foundation::POINT {
        x: content.content_left,
        y: content.content_top,
    };
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut origin);
    }
    let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) };
    Some(WindowsContentRect {
        host_window: content.window,
        left: origin.x,
        top: origin.y,
        width: content.content_width,
        height: content.content_height,
        dpi,
    })
}

fn content_rect_for_window(hwnd: HWND, webtag_key: &str) -> RECT {
    let mut client = RECT::default();
    unsafe {
        if WindowsAndMessaging::GetClientRect(hwnd, &mut client).is_err() {
            return RECT {
                left: 0,
                top: 0,
                right: 1024,
                bottom: 768,
            };
        }
    }
    let Some(renderer) = chrome_renderer_for(hwnd) else {
        return client;
    };
    if let Some(active_key) = active_webtag_key_for_window(hwnd)
        && let Some(attached) = attached_layout_for_window(hwnd, &active_key, client)
    {
        // Before the main: a page moved to an aside may still be the window's active one.
        if let Some(panel) = attached
            .panels
            .iter()
            .find(|panel| panel.webtag_key == webtag_key)
        {
            // The aside's toolbar (and an lxapp aside's navigation bar)
            // occupy the panel's top rows; the webview fills the rest.
            let mut rect = panel.rect;
            rect.top = panel_webview_top(&panel.panel_id, panel.rect, panel.header_rect);
            return normalize_rect(rect);
        }
        if webtag_key == active_key {
            return normalize_rect(attached.main);
        }
    }
    let content = normalize_rect(renderer.content_rect(client, &current_window_layout(webtag_key)));
    if spans_screen(webtag_key) {
        // Only the top and bottom bars draw over a spanning page; a side rail or sidebar
        // takes its own width, so the page's left edge (and its env.hinge origin) starts past it.
        return RECT {
            left: content.left,
            right: content.right,
            ..client
        };
    }
    content
}

/// Per-corner composition rounding for a surface — clip radii plus what its
/// corner wedges paint — derived from the same layout
/// pass that produced `rect`. Square whenever the surface is not part of a
/// rounded silhouette (fullscreen drill, no shell chrome, collapsed rect).
#[cfg(feature = "shell-chrome")]
fn surface_clip_style(hwnd: HWND, webtag_key: &str, rect: RECT) -> ([i32; 4], CornerOutside) {
    // A framed simulator screen rounds to the device silhouette, not the
    // shell workspace. Floating overlays live in their own top-level window,
    // so resolve their framed owner and compare both rectangles in screen
    // coordinates. A full-width bottom sheet then inherits only the device's
    // bottom corners instead of painting a square WebView over the bezel.
    #[cfg(feature = "device-frame")]
    if let Some(style) = device_frame_surface_clip_style(hwnd, webtag_key, rect) {
        return style;
    }
    if chrome_renderer_for(hwnd).is_none() || webtag_is_fullscreen_drill(webtag_key) {
        return ([0; 4], CornerOutside::default());
    }
    let outside = crate::shell::page_card_corner_outside();
    let mut client = RECT::default();
    if unsafe { WindowsAndMessaging::GetClientRect(hwnd, &mut client) }.is_err() {
        return ([0; 4], CornerOutside::default());
    }
    let Some(active_key) = active_webtag_key_for_window(hwnd) else {
        return ([0; 4], CornerOutside::default());
    };
    // Main and each attached panel are individual cards separated by
    // gutters — the macOS aside look. A surface rounds against its own card
    // rect (main region including its nav bar, or the panel including its
    // header), so the band above it owns the top arcs and the webview the
    // bottom ones.
    if let Some(attached) = attached_layout_for_window(hwnd, &active_key, client) {
        let card = attached
            .panels
            .iter()
            .find(|panel| panel.webtag_key == webtag_key)
            .map(|panel| panel.rect)
            .or_else(|| (webtag_key == active_key).then_some(attached.main_region));
        if let Some(card) = card {
            return (
                crate::shell::workspace_corner_radii(
                    rect,
                    card,
                    crate::shell::shell_content_radius(),
                ),
                outside,
            );
        }
    }
    // Panels outside the attached layout are free-standing cards.
    if let Some(panel_id) = panel_id_for_webtag(webtag_key)
        && !panel_is_docked(&panel_id)
    {
        return ([crate::shell::shell_panel_radius(); 4], outside);
    }
    let Some(silhouette) =
        crate::shell::workspace_silhouette_rect(client, &current_window_layout(&active_key))
    else {
        return ([0; 4], CornerOutside::default());
    };
    (
        crate::shell::workspace_corner_radii(
            rect,
            silhouette,
            crate::shell::shell_content_radius(),
        ),
        outside,
    )
}

/// The client area under the window's caption buttons (a full-chrome window's caption strip,
/// a shell window's drawn frame buttons), so they stay usable; the bottom corners round as
/// Windows 11 rounds the window's.
fn window_region(hwnd: HWND) -> Option<([i32; 4], [i32; 4])> {
    let mut client = RECT::default();
    unsafe { WindowsAndMessaging::GetClientRect(hwnd, &mut client) }.ok()?;
    let covered = cover::covered_host(hwnd);
    let caption = if is_full_chrome_window(hwnd) || covered.is_some() {
        full_chrome_drag_strip_pixels(hwnd)
    } else {
        frame_buttons_bottom(hwnd).map_or(0, |bottom| bottom - client.top)
    };
    let (width, height) = (
        client.right - client.left,
        client.bottom - client.top - caption,
    );
    if width <= 0 || height <= 0 {
        return None;
    }
    let framed = covered.unwrap_or(hwnd);
    let radius = if unsafe { WindowsAndMessaging::IsZoomed(framed).as_bool() } {
        0
    } else {
        let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) }.max(96) as i32;
        8 * dpi / 96
    };
    Some((
        [client.left, client.top + caption, width, height],
        [0, 0, radius, radius],
    ))
}

/// The main page card in client pixels, navigation bar included, and its corner radii.
#[cfg(feature = "shell-chrome")]
fn presentation_region(hwnd: HWND) -> Option<([i32; 4], [i32; 4])> {
    chrome_renderer_for(hwnd)?;
    // A dialog of a cover's page leaves the caption buttons over it free.
    if cover::is_cover(hwnd) {
        return window_region(hwnd);
    }
    let key = active_webtag_key_for_window(hwnd)?;
    if webtag_is_fullscreen_drill(&key) {
        return None;
    }
    let mut client = RECT::default();
    unsafe { WindowsAndMessaging::GetClientRect(hwnd, &mut client) }.ok()?;
    let card = match attached_layout_for_window(hwnd, &key, client) {
        Some(attached) => attached.main_region,
        None => crate::shell::workspace_silhouette_rect(client, &current_window_layout(&key))?,
    };
    let radii =
        crate::shell::workspace_corner_radii(card, card, crate::shell::shell_content_radius());
    Some((
        [
            card.left,
            card.top,
            card.right - card.left,
            card.bottom - card.top,
        ],
        radii,
    ))
}

#[cfg(all(feature = "shell-chrome", feature = "device-frame"))]
fn device_frame_surface_clip_style(
    hwnd: HWND,
    webtag_key: &str,
    rect: RECT,
) -> Option<([i32; 4], CornerOutside)> {
    let frame_owner = floating_overlay_owner(webtag_key).unwrap_or(hwnd);
    let (radius, corner_color) =
        crate::device_frame::device_frame_screen_clip_style(hwnd_handle(frame_owner))?;

    let mut screen = RECT::default();
    if unsafe { WindowsAndMessaging::GetClientRect(frame_owner, &mut screen) }.is_err() {
        return None;
    }
    let screen = client_rect_to_screen(frame_owner, screen)?;
    let surface = client_rect_to_screen(hwnd, rect)?;
    Some((
        device_frame_surface_corner_radii(surface, screen, radius),
        CornerOutside {
            backdrop: 0xff00_0000 | corner_color,
            edge: None,
        },
    ))
}

fn client_rect_to_screen(hwnd: HWND, rect: RECT) -> Option<RECT> {
    let mut top_left = POINT {
        x: rect.left,
        y: rect.top,
    };
    let mut bottom_right = POINT {
        x: rect.right,
        y: rect.bottom,
    };
    unsafe {
        if !windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut top_left).as_bool()
            || !windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut bottom_right).as_bool()
        {
            return None;
        }
    }
    Some(RECT {
        left: top_left.x,
        top: top_left.y,
        right: bottom_right.x,
        bottom: bottom_right.y,
    })
}

#[cfg(all(feature = "shell-chrome", feature = "device-frame"))]
fn device_frame_surface_corner_radii(surface: RECT, screen: RECT, radius: i32) -> [i32; 4] {
    crate::shell::workspace_corner_radii(surface, screen, radius)
}

#[cfg(not(feature = "shell-chrome"))]
fn presentation_region(_hwnd: HWND) -> Option<([i32; 4], [i32; 4])> {
    None
}

#[cfg(not(feature = "shell-chrome"))]
fn surface_clip_style(_hwnd: HWND, _webtag_key: &str, _rect: RECT) -> ([i32; 4], CornerOutside) {
    ([0; 4], CornerOutside::default())
}

#[cfg(feature = "shell-chrome")]
fn webtag_is_fullscreen_drill(webtag_key: &str) -> bool {
    FULLSCREEN_DRILLS
        .get()
        .and_then(|drills| drills.lock().ok())
        .is_some_and(|drills| drills.values().any(|key| key == webtag_key))
}

fn sync_window_layout(hwnd: HWND) {
    if host_window_is_retiring(hwnd) {
        return;
    }
    // The layout pass creates windows (overlays, panels) and moves them in the
    // z-order. Both must happen on the window's own thread: a helper window
    // created on a non-pumping thread (e.g. a tokio worker) permanently wedges
    // every later cross-thread SetWindowPos over the owner group.
    let owner_thread = unsafe { WindowsAndMessaging::GetWindowThreadProcessId(hwnd, None) };
    if owner_thread != 0 && owner_thread != unsafe { GetCurrentThreadId() } {
        let handle = hwnd_handle(hwnd);
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let posted = post_to_window_thread(
            handle,
            Box::new(move || {
                sync_window_layout(hwnd_from_handle(handle));
                let _ = done_tx.send(());
            }),
        );
        // Present flows sequence a content show after this call, so the
        // marshaled pass must complete before returning — a page shown with
        // its stale (full-client) bounds flashes over the docked panels.
        // The window thread pumps while we wait; time out defensively.
        if posted
            && done_rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .is_err()
        {
            log::warn!("marshaled window layout pass timed out");
        }
        return;
    }
    // A frame can have been created/re-scaled during this same window message.
    let _scale = crate::dpi::enter_window_message(hwnd);
    // A display change reaches the hidden window of a page shown in the workspace as well. The
    // workspace itself always has chrome and panels to lay out.
    let parked = stored_primary_host_window() != Some(hwnd) && window_is_parked_page_parent(hwnd);
    let Some(webtag_key) = active_webtag_key_for_window(hwnd).filter(|_| !parked) else {
        #[cfg(feature = "shell-chrome")]
        sync_chrome_overlays(hwnd, None);
        #[cfg(not(feature = "shell-chrome"))]
        let _ = cover::sync_chrome(hwnd);
        #[cfg(feature = "device-frame")]
        crate::device_frame::set_device_frame_overlays_visible(hwnd_handle(hwnd), false);
        return;
    };
    sync_webtag_content_bounds(hwnd, &webtag_key);

    let mut visible_webtags = HashSet::new();
    let mut client = RECT::default();
    unsafe {
        let _ = WindowsAndMessaging::GetClientRect(hwnd, &mut client);
    }
    let mut native_panel_takes_focus = focused_input_host_panel(hwnd).is_some();
    let mut overlay_webtags = Vec::new();
    // WebViews a maximized docked slot covers. They keep their frame and stay
    // visible to the lifecycle (nothing fires for the main or the covered
    // asides, as on macOS); only the controller is hidden under the overlay.
    let mut covered_webtags = HashSet::new();
    let mut docked_maximize = false;
    if let Some(attached) = attached_layout_for_window(hwnd, &webtag_key, client) {
        let mut laid_out_panels = HashSet::new();
        for panel in attached
            .panels
            .iter()
            .filter(|panel| !panel.webtag_key.is_empty())
        {
            laid_out_panels.insert(panel.webtag_key.clone());
            visible_webtags.insert(panel.webtag_key.clone());
            sync_webtag_content_bounds(hwnd, &panel.webtag_key);
            if panel_is_overlay(&panel.panel_id) {
                overlay_webtags.push(panel.webtag_key.clone());
                docked_maximize |= lingxia_windows_contract::aside_panel_maximized(&panel.panel_id);
            }
        }
        // A maximized slot covers the other docked slots as well as the main.
        // Their WebViews are hidden under it for the same reason the main's
        // is below: sibling z-order is not something WebView2 guarantees. A
        // compact overlay replaces them (lifecycle hide); a docked maximize
        // only covers them.
        if !overlay_webtags.is_empty() {
            for panel in attached
                .panels
                .iter()
                .filter(|panel| !panel.webtag_key.is_empty() && !panel_is_overlay(&panel.panel_id))
            {
                if docked_maximize {
                    covered_webtags.insert(panel.webtag_key.clone());
                } else {
                    visible_webtags.remove(&panel.webtag_key);
                }
            }
        }
        if attached_has_maximized_native_panel(&attached) {
            native_panel_takes_focus = true;
            collapse_obscured_webview_panels(hwnd, &laid_out_panels);
        }
    }
    // Adaptive overlays occupy the complete workspace card. Keeping the main
    // controller visible underneath is unsafe on windowed WebView2: its public
    // controller API cannot establish sibling HWND z-order, so the visually
    // covered main can still win hit-testing. Hide it while the overlay is
    // present; the next docked/no-overlay pass restores it through the same
    // visibility reconciliation.
    if overlay_webtags.is_empty() {
        visible_webtags.insert(webtag_key.clone());
    } else if docked_maximize {
        // The main keeps its frame and its lifecycle under a maximized slot.
        visible_webtags.insert(webtag_key.clone());
        covered_webtags.insert(webtag_key.clone());
    }
    // A stand-in takes the main's place and state; the main stays laid out, covered.
    let stand_in = visible_webtags
        .contains(&webtag_key)
        .then(|| {
            MAIN_STAND_IN
                .get()
                .and_then(|stand_in| stand_in(&webtag_key))
        })
        .flatten();
    let mut stand_in_focus = false;
    {
        let mut shown = SHOWN_STAND_INS.lock().unwrap_or_else(|e| e.into_inner());
        shown.retain(|(host, _)| *host != hwnd.0 as isize);
        if let Some((key, _)) = &stand_in {
            shown.push((hwnd.0 as isize, key.clone()));
        }
    }
    if let Some((key, focus)) = &stand_in {
        stand_in_focus = *focus || focus_in_content(&webtag_key);
        set_window_handle(key, hwnd);
        sync_content_bounds_in_card(
            hwnd,
            &webtag_key,
            key,
            content_rect_for_window(hwnd, &webtag_key),
        );
        visible_webtags.insert(key.clone());
        if covered_webtags.contains(&webtag_key) {
            covered_webtags.insert(key.clone());
        }
        covered_webtags.insert(webtag_key.clone());
    }
    reconcile_host_webview_visibility(hwnd, &visible_webtags, &covered_webtags);
    if let Some((key, _)) = &stand_in
        && let Some(handler) = webtag_for_key(key).and_then(|webtag| find_webview_handler(&webtag))
    {
        if let Err(err) = handler.bring_content_to_front() {
            log::debug!("failed to raise the stand-in for {webtag_key}: {err}");
        }
        if stand_in_focus && let Err(err) = handler.move_focus() {
            log::debug!("failed to focus the stand-in for {webtag_key}: {err}");
        }
    }
    for overlay_webtag in overlay_webtags {
        if let Some(webtag) = webtag_for_key(&overlay_webtag)
            && let Some(handler) = find_webview_handler(&webtag)
            && let Err(err) = handler.bring_content_to_front()
        {
            log::debug!("failed to raise Windows overlay WebView {overlay_webtag}: {err}");
        }
    }
    #[cfg(feature = "device-frame")]
    crate::device_frame::set_device_frame_overlays_visible(
        hwnd_handle(hwnd),
        visible_webtags.contains(&webtag_key)
            && !covered_webtags.contains(&webtag_key)
            && !native_panel_takes_focus,
    );
    #[cfg(not(feature = "device-frame"))]
    let _ = native_panel_takes_focus;
    #[cfg(feature = "shell-chrome")]
    sync_chrome_overlays(hwnd, Some(&webtag_key));
    #[cfg(not(feature = "shell-chrome"))]
    let _ = cover::sync_chrome(hwnd);
    // Raised pages and panels restack above the refresh bars; put them back.
    crate::refresh_bar::raise(hwnd);
}

#[cfg(feature = "shell-chrome")]
fn sync_chrome_overlays(hwnd: HWND, webtag_key: Option<&str>) {
    if cover::sync_chrome(hwnd) {
        return;
    }
    sidebar_peek::sync(hwnd);
    sync_transparent_tabbar_overlay(hwnd, webtag_key);
    sync_navigation_bar_overlay(hwnd, webtag_key);
    full_chrome_caption::sync_full_chrome_caption_overlay(hwnd);
    tabbar_overflow::reposition_tabbar_overflow(hwnd);
    raise_floating_overlays(hwnd);
}

/// The navigation bar over a page that spans the screen, in its own window above the page.
#[cfg(feature = "shell-chrome")]
fn sync_navigation_bar_overlay(hwnd: HWND, webtag_key: Option<&str>) {
    let placed = webtag_key
        .filter(|key| spans_screen(key))
        .filter(|_| is_window_visible(hwnd) && !is_minimized(hwnd))
        .and_then(|key| {
            let mut client = RECT::default();
            unsafe { WindowsAndMessaging::GetClientRect(hwnd, &mut client) }.ok()?;
            let layout = current_window_layout(key);
            crate::shell::navigation_bar_rect(client, &layout).map(|rect| (layout, rect))
        })
        .filter(|(_, rect)| rect.right > rect.left && rect.bottom > rect.top);
    let overlays = NAVIGATION_BAR_OVERLAYS.get_or_init(|| Mutex::new(HashMap::new()));
    let existing = overlays
        .lock()
        .ok()
        .and_then(|overlays| overlays.get(&hwnd_handle(hwnd)).copied())
        .filter(|overlay| is_window_handle_valid(overlay.window));
    let Some((layout, rect)) = placed else {
        if let Some(overlay) = existing {
            unsafe {
                let _ = WindowsAndMessaging::DestroyWindow(hwnd_from_handle(overlay.window));
            }
        }
        if let Ok(mut overlays) = overlays.lock() {
            overlays.remove(&hwnd_handle(hwnd));
        }
        return;
    };
    let window = match existing {
        Some(overlay) => overlay.window,
        None => create_chrome_overlay_window(hwnd, navigation_bar_overlay_class(), rect),
    };
    if window == 0 {
        return;
    }
    if let Ok(mut overlays) = overlays.lock() {
        overlays.insert(hwnd_handle(hwnd), TransparentTabbarOverlay { window, rect });
    }
    let mut origin = POINT {
        x: rect.left,
        y: rect.top,
    };
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut origin);
        let overlay_hwnd = hwnd_from_handle(window);
        // Upload the opaque bar bitmap before SWP_SHOWWINDOW so the popup never enters DWM blank.
        let _ = WindowsAndMessaging::SetWindowPos(
            overlay_hwnd,
            Some(WindowsAndMessaging::HWND_TOP),
            origin.x,
            origin.y,
            rect.right - rect.left,
            rect.bottom - rect.top,
            WindowsAndMessaging::SWP_NOACTIVATE,
        );
        upload_navigation_bar_overlay(overlay_hwnd, &layout);
        if !is_window_visible(overlay_hwnd) {
            let _ = WindowsAndMessaging::SetWindowPos(
                overlay_hwnd,
                Some(WindowsAndMessaging::HWND_TOP),
                0,
                0,
                0,
                0,
                WindowsAndMessaging::SWP_NOMOVE
                    | WindowsAndMessaging::SWP_NOSIZE
                    | WindowsAndMessaging::SWP_NOACTIVATE
                    | WindowsAndMessaging::SWP_SHOWWINDOW,
            );
        }
    }
}

#[cfg(feature = "shell-chrome")]
fn navigation_bar_overlay_class() -> PCWSTR {
    static CLASS: OnceLock<()> = OnceLock::new();
    CLASS.get_or_init(|| {
        let class = WNDCLASSW {
            style: WindowsAndMessaging::CS_DBLCLKS,
            lpfnWndProc: Some(navigation_bar_overlay_proc),
            hInstance: unsafe { LibraryLoader::GetModuleHandleW(None) }
                .map(|module| HINSTANCE(module.0))
                .unwrap_or_default(),
            hCursor: unsafe {
                WindowsAndMessaging::LoadCursorW(None, WindowsAndMessaging::IDC_ARROW)
            }
            .unwrap_or_default(),
            lpszClassName: w!("LingXiaNavigationBarOverlay"),
            ..Default::default()
        };
        unsafe {
            WindowsAndMessaging::RegisterClassW(&class);
        }
    });
    w!("LingXiaNavigationBarOverlay")
}

#[cfg(feature = "shell-chrome")]
fn navigation_bar_overlay_entry(hwnd: HWND) -> Option<(HWND, RECT)> {
    let overlay = hwnd_handle(hwnd);
    NAVIGATION_BAR_OVERLAYS
        .get()?
        .lock()
        .ok()?
        .iter()
        .find(|(_, entry)| entry.window == overlay)
        .map(|(host, entry)| (hwnd_from_handle(*host), entry.rect))
}

#[cfg(feature = "shell-chrome")]
unsafe extern "system" fn navigation_bar_overlay_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let _scale =
        navigation_bar_overlay_entry(hwnd).map(|(host, _)| crate::dpi::enter_window_message(host));
    let host_point = || {
        navigation_bar_overlay_entry(hwnd).map(|(host, rect)| {
            let local = lparam_client_point(lparam);
            (host, (rect.left + local.0, rect.top + local.1))
        })
    };
    match msg {
        WindowsAndMessaging::WM_PAINT => {
            validate_empty_paint(hwnd);
            if let Some((host, _)) = navigation_bar_overlay_entry(hwnd)
                && let Some(key) = active_webtag_key_for_window(host)
            {
                upload_navigation_bar_overlay(hwnd, &current_window_layout(&key));
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_ERASEBKGND => LRESULT(1),
        WindowsAndMessaging::WM_NCHITTEST => LRESULT(WindowsAndMessaging::HTCLIENT as isize),
        WindowsAndMessaging::WM_MOUSEMOVE => {
            if let Some((host, point)) = host_point() {
                let _ = handle_chrome_mouse_move(host, point, false);
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_LBUTTONDOWN => {
            if let Some((host, point)) = host_point() {
                unsafe {
                    let _ = SetFocus(Some(host));
                }
                let _ = handle_chrome_left_down(host, point);
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_LBUTTONUP => {
            if let Some((host, point)) = host_point() {
                let _ = handle_chrome_left_up(host, point);
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_LBUTTONDBLCLK => {
            if let Some((host, point)) = host_point() {
                let _ = handle_chrome_left_double_click(host, point);
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_RBUTTONUP => {
            if let Some((host, point)) = host_point() {
                let _ = handle_chrome_right_up(host, point);
            }
            LRESULT(0)
        }
        _ => unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// The bar is opaque: paint it, then make every pixel solid.
#[cfg(feature = "shell-chrome")]
fn upload_navigation_bar_overlay(hwnd: HWND, layout: &WindowsWindowLayout) {
    let (radii, edge) = navigation_bar_overlay_entry(hwnd)
        .map(|(host, rect)| overlay_screen_corners(host, rect))
        .unwrap_or(([0; 4], 0));
    let mut client = RECT::default();
    if unsafe { WindowsAndMessaging::GetClientRect(hwnd, &mut client) }.is_err() {
        return;
    }
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return;
        }
        let dc = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        if let Ok(bitmap) = bitmap
            && !dc.is_invalid()
            && !bits.is_null()
        {
            let old_bitmap = SelectObject(dc, HGDIOBJ(bitmap.0));
            crate::shell::paint_navigation_bar_overlay(dc, layout, width, height);
            let _ = windows::Win32::Graphics::Gdi::GdiFlush();
            let pixels =
                std::slice::from_raw_parts_mut(bits.cast::<u32>(), (width * height) as usize);
            for pixel in pixels.iter_mut() {
                *pixel |= 0xff00_0000;
            }
            clip_overlay_corners(pixels, width, height, radii, Some(edge));
            let size = SIZE {
                cx: width,
                cy: height,
            };
            let origin = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = WindowsAndMessaging::UpdateLayeredWindow(
                hwnd,
                Some(screen),
                None,
                Some(&size),
                Some(dc),
                Some(&origin),
                COLORREF(0),
                Some(&blend),
                WindowsAndMessaging::ULW_ALPHA,
            );
            if !old_bitmap.is_invalid() {
                let _ = SelectObject(dc, old_bitmap);
            }
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
        }
        if !dc.is_invalid() {
            let _ = DeleteDC(dc);
        }
        let _ = ReleaseDC(None, screen);
    }
}

/// Radii where an overlay at `rect` (in `owner` client pixels) meets a corner
/// of the simulated screen: the frame's rounding never reaches an overlay
/// window, so it has to cut those corners itself.
#[cfg(all(feature = "shell-chrome", feature = "device-frame"))]
fn overlay_screen_corners(owner: HWND, rect: RECT) -> ([i32; 4], u32) {
    (|| {
        let (_, radius) = crate::device_frame::device_frame_screen(hwnd_handle(owner))?;
        let (_, edge) = crate::device_frame::device_frame_screen_clip_style(hwnd_handle(owner))?;
        let mut client = RECT::default();
        unsafe { WindowsAndMessaging::GetClientRect(owner, &mut client) }.ok()?;
        Some((screen_corner_radii_for(rect, client, radius), edge))
    })()
    .unwrap_or(([0; 4], 0))
}

/// Like `workspace_corner_radii`, but a bar touching only one edge's corners
/// keeps the full screen radius: halving it to the bar's height would draw a
/// tighter arc than the screen's and cover the bezel ring.
#[cfg(all(feature = "shell-chrome", any(test, feature = "device-frame")))]
fn screen_corner_radii_for(surface: RECT, screen: RECT, radius: i32) -> [i32; 4] {
    let (left, top) = (surface.left == screen.left, surface.top == screen.top);
    let (right, bottom) = (
        surface.right == screen.right,
        surface.bottom == screen.bottom,
    );
    let corners = [left && top, right && top, right && bottom, left && bottom];
    let width = (surface.right - surface.left).max(0);
    let height = (surface.bottom - surface.top).max(0);
    let room_x = if (corners[0] || corners[3]) && (corners[1] || corners[2]) {
        width / 2
    } else {
        width
    };
    let room_y = if (corners[0] || corners[1]) && (corners[2] || corners[3]) {
        height / 2
    } else {
        height
    };
    let radius = radius.min(room_x).min(room_y).max(0);
    corners.map(|touches| if touches { radius } else { 0 })
}

#[cfg(all(feature = "shell-chrome", not(feature = "device-frame")))]
fn overlay_screen_corners(_owner: HWND, _rect: RECT) -> ([i32; 4], u32) {
    ([0; 4], 0)
}

/// Makes opaque pixels outside each rounded corner (top-left, top-right,
/// bottom-right, bottom-left) transparent. With an `edge` (`0xAARRGGBB`, the
/// bezel) the arc's edge pixels blend toward it rather than toward
/// transparency: what lies under the overlay there is lighter content, which
/// would show as a fringe.
#[cfg(feature = "shell-chrome")]
fn clip_overlay_corners(
    pixels: &mut [u32],
    width: i32,
    height: i32,
    radii: [i32; 4],
    edge: Option<u32>,
) {
    for (corner, radius) in radii.into_iter().enumerate() {
        let radius = radius.min(width).min(height);
        if radius <= 0 {
            continue;
        }
        let r = radius as f32;
        let left = matches!(corner, 0 | 3);
        let top = corner < 2;
        let center_x = if left { r } else { width as f32 - r };
        let center_y = if top { r } else { height as f32 - r };
        let xs = if left {
            0..radius
        } else {
            width - radius..width
        };
        let ys = if top {
            0..radius
        } else {
            height - radius..height
        };
        for y in ys {
            for x in xs.clone() {
                let distance = ((x as f32 + 0.5 - center_x).powi(2)
                    + (y as f32 + 0.5 - center_y).powi(2))
                .sqrt();
                let coverage = (r - distance + 0.5).clamp(0.0, 1.0);
                if coverage >= 1.0 {
                    continue;
                }
                let index = (y * width + x) as usize;
                if coverage <= 0.0 {
                    pixels[index] = 0;
                    continue;
                }
                let pixel = pixels[index];
                pixels[index] = match edge {
                    Some(edge) => {
                        let mix = |shift: u32| {
                            let ours = ((pixel >> shift) & 0xff) as f32;
                            let theirs = ((edge >> shift) & 0xff) as f32;
                            (ours * coverage + theirs * (1.0 - coverage)).round() as u32
                        };
                        0xff00_0000 | (mix(16) << 16) | (mix(8) << 8) | mix(0)
                    }
                    None => scale_premultiplied(pixel, coverage),
                };
            }
        }
    }
}

#[cfg(feature = "shell-chrome")]
fn scale_premultiplied(pixel: u32, factor: f32) -> u32 {
    let scale = |shift: u32| (((pixel >> shift) & 0xff) as f32 * factor).round() as u32;
    (scale(24) << 24) | (scale(16) << 16) | (scale(8) << 8) | scale(0)
}

#[cfg(feature = "shell-chrome")]
fn sync_transparent_tabbar_overlay(hwnd: HWND, webtag_key: Option<&str>) {
    let handle = hwnd_handle(hwnd);
    let overlay_layout = webtag_key.and_then(|webtag_key| {
        if !is_window_visible(hwnd) || is_minimized(hwnd) {
            return None;
        }
        // A full-screen drill surface covers the whole device screen, tab
        // bar included; so does an open dialog's backdrop.
        if fullscreen_drill_visible(hwnd) || under_top_layer(webtag_key) {
            return None;
        }
        let mut client = RECT::default();
        unsafe {
            if WindowsAndMessaging::GetClientRect(hwnd, &mut client).is_err() {
                return None;
            }
        }
        // An adaptive aside overlay owns the entire main content pane. Keeping
        // the main page's transparent tab bar above it steals pointer input
        // from controls near the overlay's bottom edge.
        if attached_layout_for_window(hwnd, webtag_key, client).is_some_and(|attached| {
            attached
                .panels
                .iter()
                .any(|panel| panel_is_overlay(&panel.panel_id))
        }) {
            return None;
        }
        let layout = current_window_layout(webtag_key);
        // A page that spans the screen covers an opaque bar too, so that one draws over it.
        crate::shell::floating_tabbar_overlay_rect(client, &layout)
            .or_else(|| crate::shell::transparent_tabbar_overlay_rect(client, &layout))
            .or_else(|| {
                spans_screen(webtag_key)
                    .then(|| crate::shell::bottom_tabbar_rect(client, &layout))
                    .flatten()
            })
            .map(|rect| (layout, rect))
    });
    let Some((layout, rect)) =
        overlay_layout.filter(|(_, rect)| rect.right > rect.left && rect.bottom > rect.top)
    else {
        destroy_transparent_tabbar_overlay(hwnd);
        return;
    };

    let overlay = ensure_transparent_tabbar_overlay(hwnd, rect);
    if overlay == 0 {
        return;
    }
    if let Ok(mut overlays) = TRANSPARENT_TABBAR_OVERLAYS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        overlays.insert(
            handle,
            TransparentTabbarOverlay {
                window: overlay,
                rect,
            },
        );
    }
    let mut origin = POINT {
        x: rect.left,
        y: rect.top,
    };
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut origin);
        let overlay_hwnd = hwnd_from_handle(overlay);
        let _ = WindowsAndMessaging::SetWindowPos(
            overlay_hwnd,
            Some(WindowsAndMessaging::HWND_TOP),
            origin.x,
            origin.y,
            rect.right - rect.left,
            rect.bottom - rect.top,
            WindowsAndMessaging::SWP_NOACTIVATE,
        );
        upload_transparent_tabbar_overlay(overlay_hwnd, &layout);
        if !is_window_visible(overlay_hwnd) {
            let _ = WindowsAndMessaging::SetWindowPos(
                overlay_hwnd,
                Some(WindowsAndMessaging::HWND_TOP),
                0,
                0,
                0,
                0,
                WindowsAndMessaging::SWP_NOMOVE
                    | WindowsAndMessaging::SWP_NOSIZE
                    | WindowsAndMessaging::SWP_NOACTIVATE
                    | WindowsAndMessaging::SWP_SHOWWINDOW,
            );
        }
    }

    cleanup_transparent_tabbar_overlays(hwnd, Some(overlay));
}

#[cfg(feature = "shell-chrome")]
fn transparent_tabbar_overlay_class() -> PCWSTR {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(|| {
        let module = unsafe { LibraryLoader::GetModuleHandleW(None) }
            .map(|module| HINSTANCE(module.0))
            .unwrap_or_default();
        let cursor =
            unsafe { WindowsAndMessaging::LoadCursorW(None, WindowsAndMessaging::IDC_ARROW) }
                .unwrap_or_default();
        let class = WNDCLASSW {
            lpfnWndProc: Some(transparent_tabbar_overlay_proc),
            hInstance: module,
            hCursor: cursor,
            lpszClassName: w!("LingXiaTransparentTabbarOverlay"),
            ..Default::default()
        };
        if unsafe { WindowsAndMessaging::RegisterClassW(&class) } == 0 {
            log::error!(
                "transparent tabbar overlay class registration failed: {}",
                windows::core::Error::from_thread()
            );
        }
    });
    w!("LingXiaTransparentTabbarOverlay")
}

#[cfg(feature = "shell-chrome")]
unsafe extern "system" fn transparent_tabbar_overlay_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let _scale = transparent_tabbar_overlay_entry(hwnd)
        .map(|(host, _)| crate::dpi::enter_window_message(host));
    match msg {
        WindowsAndMessaging::WM_PAINT => {
            paint_transparent_tabbar_overlay(hwnd);
            LRESULT(0)
        }
        WindowsAndMessaging::WM_ERASEBKGND => LRESULT(1),
        WindowsAndMessaging::WM_NCHITTEST => LRESULT(WindowsAndMessaging::HTCLIENT as isize),
        WindowsAndMessaging::WM_MOUSEMOVE => {
            if let Some((host, point)) = transparent_tabbar_overlay_host_point(hwnd, lparam) {
                let _ = handle_chrome_mouse_move(host, point, false);
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_LBUTTONDOWN => {
            if let Some((host, point)) = transparent_tabbar_overlay_host_point(hwnd, lparam) {
                unsafe {
                    let _ = SetFocus(Some(host));
                }
                let _ = handle_chrome_left_down(host, point);
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_LBUTTONUP => {
            if let Some((host, point)) = transparent_tabbar_overlay_host_point(hwnd, lparam) {
                let _ = handle_chrome_left_up(host, point);
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_LBUTTONDBLCLK => {
            if let Some((host, point)) = transparent_tabbar_overlay_host_point(hwnd, lparam) {
                let _ = handle_chrome_left_double_click(host, point);
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_RBUTTONUP => {
            if let Some((host, point)) = transparent_tabbar_overlay_host_point(hwnd, lparam) {
                let _ = handle_chrome_right_up(host, point);
            }
            LRESULT(0)
        }
        _ => unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(feature = "shell-chrome")]
fn transparent_tabbar_overlay_host_point(hwnd: HWND, lparam: LPARAM) -> Option<(HWND, (i32, i32))> {
    let (host, rect) = transparent_tabbar_overlay_entry(hwnd)?;
    let local = lparam_client_point(lparam);
    Some((host, (rect.left + local.0, rect.top + local.1)))
}

#[cfg(feature = "shell-chrome")]
fn transparent_tabbar_overlay_entry(hwnd: HWND) -> Option<(HWND, RECT)> {
    let overlay_handle = hwnd_handle(hwnd);
    TRANSPARENT_TABBAR_OVERLAYS
        .get()
        .and_then(|overlays| overlays.lock().ok())
        .and_then(|overlays| {
            overlays
                .iter()
                .find(|(_, overlay)| overlay.window == overlay_handle)
                .map(|(host, overlay)| (hwnd_from_handle(*host), overlay.rect))
        })
}

#[cfg(feature = "shell-chrome")]
fn paint_transparent_tabbar_overlay(hwnd: HWND) {
    let Some((host, _)) = transparent_tabbar_overlay_entry(hwnd) else {
        validate_empty_paint(hwnd);
        return;
    };
    let layout =
        active_webtag_key_for_window(host).map(|webtag_key| current_window_layout(&webtag_key));
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let _ = BeginPaint(hwnd, &mut ps);
        let _ = EndPaint(hwnd, &ps);
    }
    if let Some(layout) = layout.as_ref() {
        upload_transparent_tabbar_overlay(hwnd, layout);
    }
}

/// Paints the open bar of `host` again where it is.
#[cfg(feature = "shell-chrome")]
fn repaint_transparent_tabbar_overlay(host: HWND) {
    let window = TRANSPARENT_TABBAR_OVERLAYS
        .get()
        .and_then(|overlays| overlays.lock().ok())
        .and_then(|overlays| Some(overlays.get(&hwnd_handle(host))?.window));
    if let (Some(window), Some(webtag_key)) = (window, active_webtag_key_for_window(host)) {
        let _scale = crate::dpi::enter_window_message(host);
        let layout = current_window_layout(&webtag_key);
        upload_transparent_tabbar_overlay(hwnd_from_handle(window), &layout);
    }
}

#[cfg(feature = "shell-chrome")]
fn upload_transparent_tabbar_overlay(hwnd: HWND, layout: &WindowsWindowLayout) {
    let _painting = transparent_tabbar_overlay_entry(hwnd)
        .map(|(host, _)| crate::shell::painting(host, repaint_transparent_tabbar_overlay));
    let mut client = RECT::default();
    unsafe {
        if WindowsAndMessaging::GetClientRect(hwnd, &mut client).is_err() {
            return;
        }
    }
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return;
        }
        let dc = CreateCompatibleDC(Some(screen));
        if dc.is_invalid() {
            let _ = ReleaseDC(None, screen);
            return;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(dc);
            let _ = ReleaseDC(None, screen);
            return;
        };
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(dc);
            let _ = ReleaseDC(None, screen);
            return;
        }
        let old_bitmap = SelectObject(dc, HGDIOBJ(bitmap.0));
        let pixel_count = (width * height) as usize;
        std::ptr::write_bytes(
            bits.cast::<u8>(),
            0,
            pixel_count * std::mem::size_of::<u32>(),
        );
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), pixel_count);
        let plated = transparent_tabbar_overlay_entry(hwnd)
            .and_then(|(host, _)| active_webtag_key_for_window(host))
            .is_none_or(|key| !spans_screen(&key));
        let capsule =
            crate::shell::paint_tab_capsule_overlay(dc, pixels, layout, width, height, plated);
        let floating_alpha = crate::shell::paint_floating_tabbar_overlay(dc, layout, width, height);
        let floating = floating_alpha.is_some();
        if let Some(alpha) = floating_alpha {
            let _ = windows::Win32::Graphics::Gdi::GdiFlush();
            for pixel in pixels.iter_mut() {
                *pixel |= 0xff00_0000;
            }
            let radius = height / 2;
            clip_overlay_corners(pixels, width, height, [radius; 4], None);
            let alpha = alpha as f32 / 255.0;
            for pixel in pixels.iter_mut() {
                *pixel = scale_premultiplied(*pixel, alpha);
            }
        }
        let opaque =
            !floating && crate::shell::paint_opaque_tabbar_overlay(dc, layout, width, height);
        if opaque {
            let _ = windows::Win32::Graphics::Gdi::GdiFlush();
            for pixel in pixels.iter_mut() {
                *pixel |= 0xff00_0000;
            }
            // Over a device frame the bar spans the screen's bottom edge: round it with the screen.
            let (radii, edge) = transparent_tabbar_overlay_entry(hwnd)
                .map(|(host, rect)| overlay_screen_corners(host, rect))
                .unwrap_or(([0; 4], 0));
            clip_overlay_corners(pixels, width, height, radii, Some(edge));
        }
        let text_runs = if opaque || floating || capsule {
            Vec::new()
        } else {
            crate::shell::paint_transparent_tabbar_overlay(dc, layout, width, height)
        };
        for text_run in text_runs {
            crate::layered_text::draw_supersampled_text_mask(
                dc,
                pixels,
                width,
                height,
                &text_run.text,
                text_run.rect,
                text_run.color,
                text_run.font_height,
                text_run.font_weight,
                text_run.centered,
            );
        }
        for pixel in pixels.iter_mut().filter(|_| !floating && !capsule) {
            if (*pixel >> 24) == 0 && (*pixel & 0x00ff_ffff) != 0 {
                let r = (*pixel >> 16) & 0xff;
                let g = (*pixel >> 8) & 0xff;
                let b = *pixel & 0xff;
                let max = r.max(g).max(b);
                *pixel |= max << 24;
            } else if *pixel == 0 {
                // Per-pixel-alpha layered windows let fully transparent pixels
                // fall through to the WebView. Keep the visual transparent but
                // give the whole tabbar strip a 1/255 alpha hit surface so
                // clicks anywhere in a tab cell reach chrome hit-testing.
                *pixel = 0x0100_0000;
            }
        }
        let size = SIZE {
            cx: width,
            cy: height,
        };
        let origin = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let _ = WindowsAndMessaging::UpdateLayeredWindow(
            hwnd,
            Some(screen),
            None,
            Some(&size),
            Some(dc),
            Some(&origin),
            COLORREF(0),
            Some(&blend),
            WindowsAndMessaging::ULW_ALPHA,
        );
        if !old_bitmap.is_invalid() {
            let _ = SelectObject(dc, old_bitmap);
        }
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(dc);
        let _ = ReleaseDC(None, screen);
    }
}

#[cfg(feature = "shell-chrome")]
fn validate_empty_paint(hwnd: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let _ = BeginPaint(hwnd, &mut ps);
        let _ = EndPaint(hwnd, &ps);
    }
}

#[cfg(feature = "shell-chrome")]
fn ensure_transparent_tabbar_overlay(hwnd: HWND, rect: RECT) -> isize {
    let handle = hwnd_handle(hwnd);
    if let Some(existing) = TRANSPARENT_TABBAR_OVERLAYS
        .get()
        .and_then(|overlays| overlays.lock().ok())
        .and_then(|overlays| overlays.get(&handle).copied())
        && is_window_handle_valid(existing.window)
    {
        return existing.window;
    }

    create_chrome_overlay_window(hwnd, transparent_tabbar_overlay_class(), rect)
}

/// A layered popup owned by `hwnd`, for chrome drawn over its pages.
#[cfg(feature = "shell-chrome")]
fn create_chrome_overlay_window(hwnd: HWND, class: PCWSTR, rect: RECT) -> isize {
    let instance = unsafe { LibraryLoader::GetModuleHandleW(None) }
        .ok()
        .map(|module| HINSTANCE(module.0));
    let overlay = unsafe {
        WindowsAndMessaging::CreateWindowExW(
            WindowsAndMessaging::WS_EX_LAYERED
                | WindowsAndMessaging::WS_EX_TOOLWINDOW
                | WindowsAndMessaging::WS_EX_NOACTIVATE,
            class,
            PCWSTR::null(),
            WindowsAndMessaging::WS_POPUP,
            0,
            0,
            rect.right - rect.left,
            rect.bottom - rect.top,
            Some(hwnd),
            None,
            instance,
            None,
        )
    };
    let Ok(overlay) = overlay else {
        return 0;
    };
    hwnd_handle(overlay)
}

#[cfg(feature = "shell-chrome")]
fn destroy_transparent_tabbar_overlay(hwnd: HWND) {
    let overlay = TRANSPARENT_TABBAR_OVERLAYS
        .get()
        .and_then(|overlays| overlays.lock().ok())
        .and_then(|mut overlays| overlays.remove(&hwnd_handle(hwnd)));
    if let Some(overlay) = overlay
        && is_window_handle_valid(overlay.window)
    {
        unsafe {
            let _ = WindowsAndMessaging::DestroyWindow(hwnd_from_handle(overlay.window));
        }
    }
    cleanup_transparent_tabbar_overlays(hwnd, None);
}

#[cfg(feature = "shell-chrome")]
fn cleanup_transparent_tabbar_overlays(owner: HWND, keep: Option<isize>) {
    struct CleanupState {
        owner: isize,
        keep: Option<isize>,
        pid: u32,
        destroy: Vec<isize>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
        unsafe {
            let state = &mut *(lparam.0 as *mut CleanupState);
            let handle = hwnd_handle(hwnd);
            if state.keep == Some(handle) {
                return windows::core::BOOL(1);
            }

            let mut pid = 0u32;
            let _ = WindowsAndMessaging::GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid != state.pid || window_class_name(hwnd) != "LingXiaTransparentTabbarOverlay" {
                return windows::core::BOOL(1);
            }

            let overlay_owner = WindowsAndMessaging::GetWindow(hwnd, WindowsAndMessaging::GW_OWNER)
                .unwrap_or_default();
            let owner_handle = hwnd_handle(overlay_owner);
            let owner_invalid = owner_handle == 0 || !is_window_handle_valid(owner_handle);
            if owner_handle == state.owner || owner_invalid {
                state.destroy.push(handle);
            }
            windows::core::BOOL(1)
        }
    }

    let mut state = CleanupState {
        owner: hwnd_handle(owner),
        keep,
        pid: unsafe { GetCurrentProcessId() },
        destroy: Vec::new(),
    };
    let _ = unsafe {
        WindowsAndMessaging::EnumWindows(
            Some(enum_proc),
            LPARAM(&mut state as *mut CleanupState as isize),
        )
    };
    for handle in state.destroy {
        if is_window_handle_valid(handle) {
            unsafe {
                let _ = WindowsAndMessaging::DestroyWindow(hwnd_from_handle(handle));
            }
        }
    }
}

#[cfg(feature = "shell-chrome")]
fn sync_sidebar_tabbar_popup(hwnd: HWND, point: (i32, i32)) {
    let Some(webtag_key) = active_webtag_key_for_window(hwnd) else {
        destroy_sidebar_tabbar_popup(hwnd);
        return;
    };
    let mut client = RECT::default();
    unsafe {
        if WindowsAndMessaging::GetClientRect(hwnd, &mut client).is_err() {
            destroy_sidebar_tabbar_popup(hwnd);
            return;
        }
    }
    let layout = current_window_layout(&webtag_key);
    let (popup_bounds, anchor_bounds, content, control) =
        if let Some(popup) = crate::shell::collapsed_sidebar_tabbar_popup(client, &layout, point) {
            (
                popup.popup,
                popup.anchor,
                SidebarPopupContent::Tabbar(Box::new(popup.tabbar)),
                false,
            )
        } else if let Some(tooltip) = chrome_state_for_window(hwnd)
            .and_then(|state| crate::shell::sidebar_tooltip(&state, point))
        {
            (
                tooltip.popup,
                tooltip.anchor,
                SidebarPopupContent::Tooltip(tooltip.text),
                tooltip.delayed,
            )
        } else {
            cancel_sidebar_tooltip(hwnd);
            maybe_destroy_sidebar_tabbar_popup(hwnd);
            return;
        };

    let mut origin = POINT {
        x: popup_bounds.left,
        y: popup_bounds.top,
    };
    let mut anchor_left_top = POINT {
        x: anchor_bounds.left,
        y: anchor_bounds.top,
    };
    let mut anchor_right_bottom = POINT {
        x: anchor_bounds.right,
        y: anchor_bounds.bottom,
    };
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut origin);
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut anchor_left_top);
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut anchor_right_bottom);
    }
    let width = popup_bounds.right - popup_bounds.left;
    let height = popup_bounds.bottom - popup_bounds.top;
    let popup_rect = RECT {
        left: origin.x,
        top: origin.y,
        right: origin.x + width,
        bottom: origin.y + height,
    };
    let anchor = RECT {
        left: anchor_left_top.x,
        top: anchor_left_top.y,
        right: anchor_right_bottom.x,
        bottom: anchor_right_bottom.y,
    };
    match content {
        SidebarPopupContent::Tooltip(text) if control => {
            request_sidebar_control_tooltip(hwnd, popup_rect, anchor, text);
        }
        content => {
            cancel_sidebar_tooltip(hwnd);
            show_sidebar_popup(hwnd, popup_rect, anchor, content, false);
        }
    }
}

/// Shows a control's label after the system tooltip delay, or at once when a
/// control label is already up (tooltip "reshow"). Screen coordinates.
#[cfg(feature = "shell-chrome")]
fn request_sidebar_control_tooltip(owner: HWND, popup: RECT, anchor: RECT, text: String) {
    let showing_control = sidebar_tabbar_popup_for_owner(owner)
        .is_some_and(|popup| is_window_handle_valid(popup.window) && popup.control);
    if showing_control {
        cancel_sidebar_tooltip(owner);
        show_sidebar_popup(
            owner,
            popup,
            anchor,
            SidebarPopupContent::Tooltip(text),
            true,
        );
        return;
    }
    let mut pending = PENDING_SIDEBAR_TOOLTIPS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if pending
        .get(&hwnd_handle(owner))
        .is_some_and(|waiting| waiting.anchor == anchor && waiting.text == text)
    {
        return;
    }
    pending.insert(
        hwnd_handle(owner),
        PendingSidebarTooltip {
            popup,
            anchor,
            text,
        },
    );
    drop(pending);
    // A rail float from another anchor must not linger through the delay.
    destroy_sidebar_tabbar_popup(owner);
    unsafe {
        let _ = WindowsAndMessaging::SetTimer(
            Some(owner),
            SIDEBAR_TOOLTIP_DELAY_TIMER_ID,
            sidebar_tooltip_initial_delay_ms(),
            Some(sidebar_tooltip_delay_proc),
        );
    }
}

/// The system tooltip initial delay (`TTDT_INITIAL`'s default).
#[cfg(feature = "shell-chrome")]
fn sidebar_tooltip_initial_delay_ms() -> u32 {
    match unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime() } {
        0 => 500,
        delay => delay,
    }
}

#[cfg(feature = "shell-chrome")]
fn cancel_sidebar_tooltip(owner: HWND) {
    let removed = PENDING_SIDEBAR_TOOLTIPS
        .get()
        .and_then(|pending| pending.lock().ok())
        .and_then(|mut pending| pending.remove(&hwnd_handle(owner)));
    if removed.is_some() {
        unsafe {
            let _ = WindowsAndMessaging::KillTimer(Some(owner), SIDEBAR_TOOLTIP_DELAY_TIMER_ID);
        }
    }
}

#[cfg(feature = "shell-chrome")]
unsafe extern "system" fn sidebar_tooltip_delay_proc(
    owner: HWND,
    _msg: u32,
    _id: usize,
    _time: u32,
) {
    unsafe {
        let _ = WindowsAndMessaging::KillTimer(Some(owner), SIDEBAR_TOOLTIP_DELAY_TIMER_ID);
    }
    let Some(waiting) = PENDING_SIDEBAR_TOOLTIPS
        .get()
        .and_then(|pending| pending.lock().ok())
        .and_then(|mut pending| pending.remove(&hwnd_handle(owner)))
    else {
        return;
    };
    let mut cursor = POINT::default();
    if unsafe { WindowsAndMessaging::GetCursorPos(&mut cursor) }.is_ok()
        && point_in_screen_rect(cursor, waiting.anchor)
    {
        let _scale = crate::dpi::enter_window_message(owner);
        show_sidebar_popup(
            owner,
            waiting.popup,
            waiting.anchor,
            SidebarPopupContent::Tooltip(waiting.text),
            true,
        );
    }
}

/// Shows (or keeps) the owner's single rail float at screen `popup_rect`. It
/// dismisses itself once the cursor leaves both `anchor` and the float.
#[cfg(feature = "shell-chrome")]
fn show_sidebar_popup(
    hwnd: HWND,
    popup_rect: RECT,
    anchor: RECT,
    content: SidebarPopupContent,
    control: bool,
) {
    // The tooltip delay can end after the window was closed to the tray.
    if !unsafe { WindowsAndMessaging::IsWindowVisible(hwnd) }.as_bool() {
        return;
    }
    let width = popup_rect.right - popup_rect.left;
    let height = popup_rect.bottom - popup_rect.top;
    // Called per mouse move over the rail anchor; skip when the popup already
    // shows this content at this place, else it would repaint continuously.
    if let Some(existing) = sidebar_tabbar_popup_for_owner(hwnd)
        && is_window_handle_valid(existing.window)
        && existing.rect == popup_rect
        && existing.anchor == anchor
        && existing.content == content
    {
        return;
    }
    let window = ensure_sidebar_tabbar_popup(hwnd);
    if window == 0 {
        return;
    }
    if let Ok(mut popups) = SIDEBAR_TABBAR_POPUPS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        popups.insert(
            hwnd_handle(hwnd),
            SidebarTabbarPopup {
                window,
                owner: hwnd_handle(hwnd),
                anchor,
                rect: popup_rect,
                content: content.clone(),
                control,
            },
        );
    }
    let popup_window = hwnd_from_handle(window);
    unsafe {
        let _ = WindowsAndMessaging::SetWindowPos(
            popup_window,
            Some(WindowsAndMessaging::HWND_TOP),
            popup_rect.left,
            popup_rect.top,
            width,
            height,
            WindowsAndMessaging::SWP_NOACTIVATE | WindowsAndMessaging::SWP_SHOWWINDOW,
        );
        let _ = WindowsAndMessaging::SetTimer(
            Some(popup_window),
            SIDEBAR_TABBAR_POPUP_TIMER_ID,
            SIDEBAR_TABBAR_POPUP_TIMER_MS,
            None,
        );
    }
    upload_sidebar_tabbar_popup(popup_window, &content, width, height);
}

/// Uploads the collapsed-rail tabbar popup as a per-pixel-alpha layered
/// window. The rounded shape comes from an anti-aliased alpha mask -
/// `SetWindowRgn`'s aliased clip leaves stair-stepped corner edges.
#[cfg(feature = "shell-chrome")]
fn upload_sidebar_tabbar_popup(hwnd: HWND, content: &SidebarPopupContent, width: i32, height: i32) {
    if width <= 0 || height <= 0 {
        return;
    }
    let _painting = sidebar_tabbar_popup_for_window(hwnd).map(|popup| {
        crate::shell::painting(hwnd_from_handle(popup.owner), repaint_sidebar_tabbar_popup)
    });
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return;
        }
        let dc = CreateCompatibleDC(Some(screen));
        if dc.is_invalid() {
            let _ = ReleaseDC(None, screen);
            return;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(dc);
            let _ = ReleaseDC(None, screen);
            return;
        };
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(dc);
            let _ = ReleaseDC(None, screen);
            return;
        }
        let old_bitmap = SelectObject(dc, HGDIOBJ(bitmap.0));
        match content {
            SidebarPopupContent::Tabbar(tabbar) => {
                crate::shell::paint_collapsed_sidebar_tabbar_popup(dc, tabbar, width, height);
            }
            SidebarPopupContent::Tooltip(text) => {
                crate::shell::paint_sidebar_tooltip(dc, text, width, height);
            }
        }
        let pixel_count = (width * height) as usize;
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), pixel_count);
        apply_rounded_alpha_mask(
            pixels,
            width,
            height,
            match content {
                SidebarPopupContent::Tabbar(_) => crate::shell::sidebar_tabbar_popup_radius(),
                SidebarPopupContent::Tooltip(_) => crate::shell::sidebar_rail_tooltip_radius(),
            },
        );
        let size = SIZE {
            cx: width,
            cy: height,
        };
        let origin = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let _ = WindowsAndMessaging::UpdateLayeredWindow(
            hwnd,
            Some(screen),
            None,
            Some(&size),
            Some(dc),
            Some(&origin),
            COLORREF(0),
            Some(&blend),
            WindowsAndMessaging::ULW_ALPHA,
        );
        if !old_bitmap.is_invalid() {
            let _ = SelectObject(dc, old_bitmap);
        }
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(dc);
        let _ = ReleaseDC(None, screen);
    }
}

/// One non-activating, short-lived notice per shell window. It is an owned
/// layered popup so it remains visible above windowed WebView2 children while
/// keeping keyboard focus in the page or context menu that triggered it.
#[cfg(feature = "shell-chrome")]
#[derive(Debug, Clone)]
struct ShellNoticePopup {
    window: isize,
    owner: isize,
    title: String,
    message: String,
    width: i32,
    height: i32,
}

#[cfg(feature = "shell-chrome")]
pub fn show_shell_notice(owner: isize, title: String, message: String) {
    if title.trim().is_empty() && message.trim().is_empty() {
        return;
    }
    post_to_window_thread(
        owner,
        Box::new(move || show_shell_notice_on_thread(owner, title, message)),
    );
}

#[cfg(feature = "shell-chrome")]
fn show_shell_notice_on_thread(owner: isize, title: String, message: String) {
    const IDEAL_WIDTH: i32 = 380;
    const HEIGHT: i32 = 88;
    const WINDOW_MARGIN: i32 = 24;

    let owner_hwnd = hwnd_from_handle(owner);
    destroy_shell_notice(owner_hwnd);

    let mut client = RECT::default();
    unsafe {
        if WindowsAndMessaging::GetClientRect(owner_hwnd, &mut client).is_err() {
            return;
        }
    }
    let client_width = client.right - client.left;
    let client_height = client.bottom - client.top;
    let width = IDEAL_WIDTH.min(client_width - WINDOW_MARGIN * 2);
    if width < 220 || client_height < HEIGHT + WINDOW_MARGIN * 2 {
        return;
    }

    let mut origin = POINT::default();
    unsafe {
        if !windows::Win32::Graphics::Gdi::ClientToScreen(owner_hwnd, &mut origin).as_bool() {
            return;
        }
    }
    let left = origin.x + (client_width - width) / 2;
    let top_offset = (crate::shell::shell_top_bar_height() + 12)
        .clamp(WINDOW_MARGIN, client_height - HEIGHT - WINDOW_MARGIN);
    let top = origin.y + top_offset;

    let result = unsafe {
        WindowsAndMessaging::CreateWindowExW(
            WindowsAndMessaging::WS_EX_LAYERED
                | WindowsAndMessaging::WS_EX_TOOLWINDOW
                | WindowsAndMessaging::WS_EX_NOACTIVATE,
            shell_notice_class(),
            PCWSTR::null(),
            WS_POPUP,
            left,
            top,
            width,
            HEIGHT,
            Some(owner_hwnd),
            None,
            LibraryLoader::GetModuleHandleW(None)
                .ok()
                .map(|module| HINSTANCE(module.0)),
            None,
        )
    };
    let Ok(window) = result else {
        log::warn!(
            "shell notice creation failed: {}",
            windows::core::Error::from_thread()
        );
        return;
    };

    if let Ok(mut notices) = SHELL_NOTICE_POPUPS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        notices.insert(
            owner,
            ShellNoticePopup {
                window: hwnd_handle(window),
                owner,
                title: title.clone(),
                message: message.clone(),
                width,
                height: HEIGHT,
            },
        );
    }
    upload_shell_notice(window, &title, &message, width, HEIGHT);
    unsafe {
        let _ = WindowsAndMessaging::SetWindowPos(
            window,
            Some(WindowsAndMessaging::HWND_TOP),
            left,
            top,
            width,
            HEIGHT,
            WindowsAndMessaging::SWP_NOACTIVATE | WindowsAndMessaging::SWP_SHOWWINDOW,
        );
        let _ = WindowsAndMessaging::SetTimer(
            Some(window),
            SHELL_NOTICE_TIMER_ID,
            SHELL_NOTICE_TIMER_MS,
            None,
        );
    }
}

#[cfg(feature = "shell-chrome")]
fn destroy_shell_notice(owner: HWND) {
    let notice = SHELL_NOTICE_POPUPS
        .get()
        .and_then(|notices| notices.lock().ok())
        .and_then(|mut notices| notices.remove(&hwnd_handle(owner)));
    if let Some(notice) = notice
        && is_window_handle_valid(notice.window)
    {
        unsafe {
            let _ = WindowsAndMessaging::DestroyWindow(hwnd_from_handle(notice.window));
        }
    }
}

#[cfg(feature = "shell-chrome")]
fn shell_notice_owner_for_window(window: HWND) -> Option<HWND> {
    SHELL_NOTICE_POPUPS
        .get()
        .and_then(|notices| notices.lock().ok())
        .and_then(|notices| {
            notices
                .values()
                .find(|notice| notice.window == hwnd_handle(window))
                .map(|notice| hwnd_from_handle(notice.owner))
        })
}

#[cfg(feature = "shell-chrome")]
fn remove_shell_notice_window(window: HWND) {
    if let Some(notices) = SHELL_NOTICE_POPUPS.get()
        && let Ok(mut notices) = notices.lock()
    {
        notices.retain(|_, notice| notice.window != hwnd_handle(window));
    }
}

#[cfg(feature = "shell-chrome")]
fn shell_notice_class() -> PCWSTR {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(|| {
        let module = unsafe { LibraryLoader::GetModuleHandleW(None) }
            .map(|module| HINSTANCE(module.0))
            .unwrap_or_default();
        let cursor =
            unsafe { WindowsAndMessaging::LoadCursorW(None, WindowsAndMessaging::IDC_ARROW) }
                .unwrap_or_default();
        let class = WNDCLASSW {
            lpfnWndProc: Some(shell_notice_proc),
            hInstance: module,
            hCursor: cursor,
            lpszClassName: w!("LingXiaShellNotice"),
            ..Default::default()
        };
        if unsafe { WindowsAndMessaging::RegisterClassW(&class) } == 0 {
            log::error!(
                "shell notice class registration failed: {}",
                windows::core::Error::from_thread()
            );
        }
    });
    w!("LingXiaShellNotice")
}

#[cfg(feature = "shell-chrome")]
unsafe extern "system" fn shell_notice_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WindowsAndMessaging::WM_MOUSEACTIVATE => {
            return LRESULT(WindowsAndMessaging::MA_NOACTIVATE as isize);
        }
        WindowsAndMessaging::WM_TIMER if wparam.0 == SHELL_NOTICE_TIMER_ID => {
            if let Some(owner) = shell_notice_owner_for_window(hwnd) {
                destroy_shell_notice(owner);
            }
            return LRESULT(0);
        }
        WindowsAndMessaging::WM_LBUTTONUP => {
            if let Some(owner) = shell_notice_owner_for_window(hwnd) {
                destroy_shell_notice(owner);
            }
            return LRESULT(0);
        }
        WindowsAndMessaging::WM_ERASEBKGND => return LRESULT(1),
        WindowsAndMessaging::WM_NCDESTROY => remove_shell_notice_window(hwnd),
        _ => {}
    }
    unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(feature = "shell-chrome")]
fn upload_shell_notice(hwnd: HWND, title: &str, message: &str, width: i32, height: i32) {
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return;
        }
        let dc = CreateCompatibleDC(Some(screen));
        if dc.is_invalid() {
            let _ = ReleaseDC(None, screen);
            return;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(dc);
            let _ = ReleaseDC(None, screen);
            return;
        };
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(dc);
            let _ = ReleaseDC(None, screen);
            return;
        }
        let old_bitmap = SelectObject(dc, HGDIOBJ(bitmap.0));
        crate::shell::paint_shell_notice(dc, title, message, width, height);
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (width * height) as usize);
        apply_rounded_alpha_mask(pixels, width, height, 12);
        let size = SIZE {
            cx: width,
            cy: height,
        };
        let origin = POINT::default();
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let _ = WindowsAndMessaging::UpdateLayeredWindow(
            hwnd,
            Some(screen),
            None,
            Some(&size),
            Some(dc),
            Some(&origin),
            COLORREF(0),
            Some(&blend),
            WindowsAndMessaging::ULW_ALPHA,
        );
        if !old_bitmap.is_invalid() {
            let _ = SelectObject(dc, old_bitmap);
        }
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(dc);
        let _ = ReleaseDC(None, screen);
    }
}

/// One phone tab-switcher sheet per host window (the macOS runner's
/// in-frame bottom sheet), shown from the phone bar's tabs button.
#[cfg(feature = "shell-chrome")]
struct PhoneTabSwitcher {
    window: isize,
    owner: isize,
    layout: crate::shell::PhoneTabSwitcherLayout,
    screen_corner_radius: i32,
}

#[cfg(feature = "shell-chrome")]
static PHONE_TAB_SWITCHERS: OnceLock<Mutex<HashMap<isize, PhoneTabSwitcher>>> = OnceLock::new();

#[cfg(feature = "shell-chrome")]
fn phone_tab_switcher_for_owner(owner: HWND) -> Option<isize> {
    PHONE_TAB_SWITCHERS
        .get()
        .and_then(|switchers| switchers.lock().ok())
        .and_then(|switchers| {
            switchers
                .get(&hwnd_handle(owner))
                .map(|switcher| switcher.window)
        })
}

/// Toggles the tab-switcher sheet over `owner`'s client area. `tabs` are
/// `(tab_id, title, active)` in display order. Marshaled onto the window's
/// thread: the popup window must be owned by a pumping thread.
#[cfg(feature = "shell-chrome")]
pub fn toggle_phone_tab_switcher(owner: isize, tabs: Vec<(String, String, bool)>) {
    let tab_count = tabs.len();
    if !post_to_window_thread(
        owner,
        Box::new(move || toggle_phone_tab_switcher_on_thread(owner, tabs)),
    ) {
        log::warn!("failed to post compact browser tab switcher to owner={owner} tabs={tab_count}");
    }
}

#[cfg(feature = "shell-chrome")]
fn toggle_phone_tab_switcher_on_thread(owner: isize, tabs: Vec<(String, String, bool)>) {
    let owner_hwnd = hwnd_from_handle(owner);
    if phone_tab_switcher_for_owner(owner_hwnd).is_some() {
        log::debug!("closing existing compact browser tab switcher owner={owner}");
        destroy_phone_tab_switcher(owner_hwnd);
        return;
    }
    if tabs.is_empty() {
        return;
    }
    let mut client = RECT::default();
    unsafe {
        if WindowsAndMessaging::GetClientRect(owner_hwnd, &mut client).is_err() {
            return;
        }
    }
    let width = client.right - client.left;
    let height = client.bottom - client.top;
    let layout = crate::shell::phone_tab_switcher_layout(width, height, &tabs);
    #[cfg(feature = "device-frame")]
    let screen_corner_radius = crate::device_frame::device_frame_screen_clip_style(owner)
        .map(|(radius, _)| radius)
        .unwrap_or(0);
    #[cfg(not(feature = "device-frame"))]
    let screen_corner_radius = 0;

    let class = phone_tab_switcher_class();
    let Ok(window) = (unsafe {
        WindowsAndMessaging::CreateWindowExW(
            WindowsAndMessaging::WS_EX_LAYERED
                | WindowsAndMessaging::WS_EX_TOOLWINDOW
                | WindowsAndMessaging::WS_EX_NOACTIVATE,
            class,
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            width,
            height,
            Some(owner_hwnd),
            None,
            LibraryLoader::GetModuleHandleW(None)
                .ok()
                .map(|module| HINSTANCE(module.0)),
            None,
        )
    }) else {
        log::warn!(
            "phone tab switcher creation failed: {}",
            windows::core::Error::from_thread()
        );
        return;
    };
    let mut origin = POINT { x: 0, y: 0 };
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(owner_hwnd, &mut origin);
    }
    upload_phone_tab_switcher(window, &layout, screen_corner_radius);
    let registered = PHONE_TAB_SWITCHERS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .map(|mut switchers| {
            switchers.insert(
                hwnd_handle(owner_hwnd),
                PhoneTabSwitcher {
                    window: hwnd_handle(window),
                    owner: hwnd_handle(owner_hwnd),
                    layout,
                    screen_corner_radius,
                },
            );
        })
        .is_ok();
    if !registered {
        unsafe {
            let _ = WindowsAndMessaging::DestroyWindow(window);
        }
        return;
    }
    // Publish the pixels and hit-test state before making the popup visible.
    // A fast first click must never observe a window that cannot route input.
    unsafe {
        let _ = WindowsAndMessaging::SetWindowPos(
            window,
            Some(WindowsAndMessaging::HWND_TOP),
            origin.x,
            origin.y,
            width,
            height,
            WindowsAndMessaging::SWP_NOACTIVATE | WindowsAndMessaging::SWP_SHOWWINDOW,
        );
    }
    log::debug!(
        "created compact browser tab switcher owner={owner} window={} size={}x{} tabs={}",
        hwnd_handle(window),
        width,
        height,
        tabs.len()
    );
}

/// Draws an open switcher again in the colours now in effect.
#[cfg(feature = "shell-chrome")]
fn repaint_phone_tab_switcher(owner: isize) {
    let open = PHONE_TAB_SWITCHERS
        .get()
        .and_then(|switchers| switchers.lock().ok())
        .and_then(|switchers| {
            let open = switchers.get(&owner)?;
            Some((open.window, open.layout.clone(), open.screen_corner_radius))
        });
    if let Some((window, layout, radius)) = open
        && is_window_handle_valid(window)
    {
        upload_phone_tab_switcher(hwnd_from_handle(window), &layout, radius);
    }
}

#[cfg(feature = "shell-chrome")]
fn destroy_phone_tab_switcher(owner: HWND) {
    let switcher = PHONE_TAB_SWITCHERS
        .get()
        .and_then(|switchers| switchers.lock().ok())
        .and_then(|mut switchers| switchers.remove(&hwnd_handle(owner)));
    if let Some(switcher) = switcher
        && is_window_handle_valid(switcher.window)
    {
        unsafe {
            let _ = WindowsAndMessaging::DestroyWindow(hwnd_from_handle(switcher.window));
        }
    }
}

#[cfg(feature = "shell-chrome")]
fn phone_tab_switcher_class() -> PCWSTR {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(|| {
        let module = unsafe { LibraryLoader::GetModuleHandleW(None) }
            .map(|module| HINSTANCE(module.0))
            .unwrap_or_default();
        let cursor =
            unsafe { WindowsAndMessaging::LoadCursorW(None, WindowsAndMessaging::IDC_ARROW) }
                .unwrap_or_default();
        let class = WNDCLASSW {
            lpfnWndProc: Some(phone_tab_switcher_proc),
            hInstance: module,
            hCursor: cursor,
            lpszClassName: w!("LingXiaPhoneTabSwitcher"),
            ..Default::default()
        };
        if unsafe { WindowsAndMessaging::RegisterClassW(&class) } == 0 {
            log::error!(
                "phone tab switcher class registration failed: {}",
                windows::core::Error::from_thread()
            );
        }
    });
    w!("LingXiaPhoneTabSwitcher")
}

#[cfg(feature = "shell-chrome")]
unsafe extern "system" fn phone_tab_switcher_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WindowsAndMessaging::WM_MOUSEACTIVATE => {
            LRESULT(WindowsAndMessaging::MA_NOACTIVATE as isize)
        }
        WindowsAndMessaging::WM_ERASEBKGND => LRESULT(1),
        WindowsAndMessaging::WM_LBUTTONUP => {
            let point = lparam_client_point(lparam);
            let entry = PHONE_TAB_SWITCHERS
                .get()
                .and_then(|switchers| switchers.lock().ok())
                .and_then(|switchers| {
                    switchers
                        .values()
                        .find(|switcher| switcher.window == hwnd_handle(hwnd))
                        .map(|switcher| {
                            (
                                switcher.owner,
                                crate::shell::phone_tab_switcher_hit(&switcher.layout, point),
                            )
                        })
                });
            if let Some((owner, hit)) = entry {
                let owner_hwnd = hwnd_from_handle(owner);
                match hit {
                    crate::shell::PhoneTabSwitcherHit::Row(tab_id) => {
                        destroy_phone_tab_switcher(owner_hwnd);
                        dispatch_phone_switcher_command(
                            owner_hwnd,
                            crate::shell::phone_tab_click_command(&tab_id),
                        );
                    }
                    crate::shell::PhoneTabSwitcherHit::Close(tab_id) => {
                        destroy_phone_tab_switcher(owner_hwnd);
                        dispatch_phone_switcher_command(
                            owner_hwnd,
                            crate::shell::phone_tab_close_command(&tab_id),
                        );
                    }
                    crate::shell::PhoneTabSwitcherHit::Sheet => {}
                    crate::shell::PhoneTabSwitcherHit::Dismiss => {
                        destroy_phone_tab_switcher(owner_hwnd);
                    }
                }
            }
            LRESULT(0)
        }
        _ => unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(feature = "shell-chrome")]
fn dispatch_phone_switcher_command(owner: HWND, command: WindowsChromeCommand) {
    if let Some(webtag_key) = active_webtag_key_for_window(owner) {
        invoke_chrome_command(&webtag_key, owner, (0, 0), command);
    }
}

/// Uploads the switcher as a per-pixel-alpha layered window: the sheet is
/// opaque with anti-aliased top corners; everything above it is the dim.
#[cfg(feature = "shell-chrome")]
fn upload_phone_tab_switcher(
    hwnd: HWND,
    layout: &crate::shell::PhoneTabSwitcherLayout,
    screen_corner_radius: i32,
) {
    let width = layout.width;
    let height = layout.height;
    if width <= 0 || height <= 0 {
        return;
    }
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return;
        }
        let dc = CreateCompatibleDC(Some(screen));
        if dc.is_invalid() {
            let _ = ReleaseDC(None, screen);
            return;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(dc);
            let _ = ReleaseDC(None, screen);
            return;
        };
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(dc);
            let _ = ReleaseDC(None, screen);
            return;
        }
        let old_bitmap = SelectObject(dc, HGDIOBJ(bitmap.0));
        crate::shell::paint_phone_tab_switcher(dc, layout);
        let pixel_count = (width * height) as usize;
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), pixel_count);
        apply_phone_switcher_alpha(
            pixels,
            width,
            height,
            layout.sheet.top,
            screen_corner_radius,
        );
        let size = SIZE {
            cx: width,
            cy: height,
        };
        let origin = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let _ = WindowsAndMessaging::UpdateLayeredWindow(
            hwnd,
            Some(screen),
            None,
            Some(&size),
            Some(dc),
            Some(&origin),
            COLORREF(0),
            Some(&blend),
            WindowsAndMessaging::ULW_ALPHA,
        );
        if !old_bitmap.is_invalid() {
            let _ = SelectObject(dc, old_bitmap);
        }
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(dc);
        let _ = ReleaseDC(None, screen);
    }
}

/// Alpha for the switcher surface: a 35% dim above the sheet, opaque sheet
/// below with an anti-aliased falloff into the dim at its top corners. The
/// final alpha is also clipped to the simulated screen silhouette because an
/// owned layered popup does not inherit its owner's rounded window region.
#[cfg(feature = "shell-chrome")]
fn apply_phone_switcher_alpha(
    pixels: &mut [u32],
    width: i32,
    height: i32,
    sheet_top: i32,
    screen_corner_radius: i32,
) {
    const DIM: u32 = 0x59;
    let radius = crate::shell::PHONE_SWITCHER_SHEET_RADIUS;
    let sheet_coverage_at = |x: i32, y: i32| -> f32 {
        if y >= sheet_top + radius {
            return 1.0;
        }
        let corner_x = if x < radius {
            radius
        } else if x >= width - radius {
            width - radius
        } else {
            return 1.0;
        };
        let dx = x as f32 + 0.5 - corner_x as f32;
        let dy = y as f32 + 0.5 - (sheet_top + radius) as f32;
        let distance = (dx * dx + dy * dy).sqrt();
        (radius as f32 - distance + 0.5).clamp(0.0, 1.0)
    };
    let screen_radius = screen_corner_radius.clamp(0, width.min(height) / 2);
    let screen_coverage_at = |x: i32, y: i32| -> f32 {
        if screen_radius == 0 {
            return 1.0;
        }
        let corner_x = if x < screen_radius {
            screen_radius
        } else if x >= width - screen_radius {
            width - screen_radius
        } else {
            return 1.0;
        };
        let corner_y = if y < screen_radius {
            screen_radius
        } else if y >= height - screen_radius {
            height - screen_radius
        } else {
            return 1.0;
        };
        let dx = x as f32 + 0.5 - corner_x as f32;
        let dy = y as f32 + 0.5 - corner_y as f32;
        let distance = (dx * dx + dy * dy).sqrt();
        (screen_radius as f32 - distance + 0.5).clamp(0.0, 1.0)
    };
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) as usize;
            let pixel = pixels[index];
            let surface_alpha = if y < sheet_top {
                DIM
            } else {
                let coverage = sheet_coverage_at(x, y);
                DIM + ((255 - DIM) as f32 * coverage) as u32
            };
            let alpha = (surface_alpha as f32 * screen_coverage_at(x, y)).round() as u32;
            pixels[index] = match alpha {
                255 => 0xff00_0000 | (pixel & 0x00ff_ffff),
                alpha => {
                    let premultiply = |channel: u32| (channel * alpha + 127) / 255;
                    (alpha << 24)
                        | (premultiply((pixel >> 16) & 0xff) << 16)
                        | (premultiply((pixel >> 8) & 0xff) << 8)
                        | premultiply(pixel & 0xff)
                }
            };
        }
    }
}

/// Scales premultiplied pixels by per-corner rounded coverage `[tl, tr, br,
/// bl]`, so a snapshot of a composition-clipped surface keeps the corners the
/// live surface had (the nav slide otherwise ghosts square corners over the
/// rounded workspace).
#[cfg(feature = "components")]
fn apply_corner_alpha_mask(pixels: &mut [u32], width: i32, height: i32, radii: [i32; 4]) {
    if radii == [0; 4] {
        return;
    }
    let [tl, tr, br, bl] = radii;
    let coverage_at = |x: i32, y: i32| -> u32 {
        let (radius, corner_x, corner_y) = if x < tl && y < tl {
            (tl, tl, tl)
        } else if x >= width - tr && y < tr {
            (tr, width - tr, tr)
        } else if x >= width - br && y >= height - br {
            (br, width - br, height - br)
        } else if x < bl && y >= height - bl {
            (bl, bl, height - bl)
        } else {
            return 255;
        };
        let dx = x as f32 + 0.5 - corner_x as f32;
        let dy = y as f32 + 0.5 - corner_y as f32;
        let distance = (dx * dx + dy * dy).sqrt();
        ((radius as f32 - distance + 0.5).clamp(0.0, 1.0) * 255.0) as u32
    };
    let (top, bottom) = (tl.max(tr), height - br.max(bl));
    for y in (0..height).filter(|y| *y < top || *y >= bottom) {
        for x in 0..width {
            let coverage = coverage_at(x, y);
            if coverage == 255 {
                continue;
            }
            let index = (y * width + x) as usize;
            if coverage == 0 {
                pixels[index] = 0;
                continue;
            }
            let pixel = pixels[index];
            let scale = |channel: u32| (channel * coverage + 127) / 255;
            pixels[index] = (scale(pixel >> 24) << 24)
                | (scale((pixel >> 16) & 0xff) << 16)
                | (scale((pixel >> 8) & 0xff) << 8)
                | scale(pixel & 0xff);
        }
    }
}

/// Sets each pixel's alpha to its rounded-rect coverage (premultiplied, as
/// `UpdateLayeredWindow` expects), with a 1px anti-aliased corner falloff.
/// GDI-drawn content carries garbage alpha, so the mask is geometric.
#[cfg(feature = "shell-chrome")]
fn apply_rounded_alpha_mask(pixels: &mut [u32], width: i32, height: i32, radius: i32) {
    let coverage_at = |x: i32, y: i32| -> u32 {
        let corner_x = if x < radius {
            radius
        } else if x >= width - radius {
            width - radius
        } else {
            return 255;
        };
        let corner_y = if y < radius {
            radius
        } else if y >= height - radius {
            height - radius
        } else {
            return 255;
        };
        let dx = x as f32 + 0.5 - corner_x as f32;
        let dy = y as f32 + 0.5 - corner_y as f32;
        let distance = (dx * dx + dy * dy).sqrt();
        let coverage = (radius as f32 - distance + 0.5).clamp(0.0, 1.0);
        (coverage * 255.0) as u32
    };
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) as usize;
            let alpha = coverage_at(x, y);
            let pixel = pixels[index];
            pixels[index] = match alpha {
                255 => 0xff00_0000 | (pixel & 0x00ff_ffff),
                0 => 0,
                alpha => {
                    let premultiply = |channel: u32| (channel * alpha + 127) / 255;
                    (alpha << 24)
                        | (premultiply((pixel >> 16) & 0xff) << 16)
                        | (premultiply((pixel >> 8) & 0xff) << 8)
                        | premultiply(pixel & 0xff)
                }
            };
        }
    }
}

#[cfg(feature = "shell-chrome")]
fn maybe_destroy_sidebar_tabbar_popup(owner: HWND) {
    let Some(popup) = sidebar_tabbar_popup_for_owner(owner) else {
        return;
    };
    let mut cursor = POINT::default();
    unsafe {
        // Hiding a window leaves the popups it owns on screen.
        if !WindowsAndMessaging::IsWindowVisible(owner).as_bool()
            || WindowsAndMessaging::GetCursorPos(&mut cursor).is_err()
        {
            destroy_sidebar_tabbar_popup(owner);
            return;
        }
    }
    // The popup floats a few pixels off the rail, so the path from the
    // anchor into the popup crosses a dead gap; a mouse move sampled inside
    // that gap must not dismiss, or reaching the popup takes a lucky flick.
    // The bridge spans only the gap column (not the rail below the anchor,
    // so hovering other rail items still dismisses).
    let bridge = if popup.rect.left >= popup.anchor.right {
        RECT {
            left: popup.anchor.right,
            top: popup.anchor.top.min(popup.rect.top),
            right: popup.rect.left,
            bottom: popup.anchor.bottom.max(popup.rect.bottom),
        }
    } else {
        RECT {
            left: popup.rect.right,
            top: popup.anchor.top.min(popup.rect.top),
            right: popup.anchor.left,
            bottom: popup.anchor.bottom.max(popup.rect.bottom),
        }
    };
    if !point_in_screen_rect(cursor, popup.anchor)
        && !point_in_screen_rect(cursor, popup.rect)
        && !point_in_screen_rect(cursor, bridge)
    {
        destroy_sidebar_tabbar_popup(owner);
    }
}

#[cfg(feature = "shell-chrome")]
fn point_in_screen_rect(point: POINT, rect: RECT) -> bool {
    point.x >= rect.left && point.x < rect.right && point.y >= rect.top && point.y < rect.bottom
}

#[cfg(feature = "shell-chrome")]
fn ensure_sidebar_tabbar_popup(owner: HWND) -> isize {
    if let Some(existing) = sidebar_tabbar_popup_for_owner(owner)
        && is_window_handle_valid(existing.window)
    {
        return existing.window;
    }
    let result = unsafe {
        WindowsAndMessaging::CreateWindowExW(
            WindowsAndMessaging::WS_EX_LAYERED
                | WindowsAndMessaging::WS_EX_TOOLWINDOW
                | WindowsAndMessaging::WS_EX_NOACTIVATE,
            sidebar_tabbar_popup_class(),
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            Some(owner),
            None,
            LibraryLoader::GetModuleHandleW(None)
                .ok()
                .map(|module| HINSTANCE(module.0)),
            None,
        )
    };
    match result {
        Ok(window) => hwnd_handle(window),
        Err(err) => {
            log::warn!("collapsed sidebar tabbar popup creation failed: {err}");
            0
        }
    }
}

#[cfg(feature = "shell-chrome")]
fn sidebar_tabbar_popup_class() -> PCWSTR {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(|| {
        let module = unsafe { LibraryLoader::GetModuleHandleW(None) }
            .map(|module| HINSTANCE(module.0))
            .unwrap_or_default();
        let cursor =
            unsafe { WindowsAndMessaging::LoadCursorW(None, WindowsAndMessaging::IDC_ARROW) }
                .unwrap_or_default();
        let class = WNDCLASSW {
            lpfnWndProc: Some(sidebar_tabbar_popup_proc),
            hInstance: module,
            hCursor: cursor,
            lpszClassName: w!("LingXiaSidebarTabbarPopup"),
            ..Default::default()
        };
        if unsafe { WindowsAndMessaging::RegisterClassW(&class) } == 0 {
            log::error!(
                "sidebar tabbar popup class registration failed: {}",
                windows::core::Error::from_thread()
            );
        }
    });
    w!("LingXiaSidebarTabbarPopup")
}

#[cfg(feature = "shell-chrome")]
unsafe extern "system" fn sidebar_tabbar_popup_proc(
    hwnd: HWND,
    msg: u32,
    _wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WindowsAndMessaging::WM_MOUSEACTIVATE => {
            return LRESULT(WindowsAndMessaging::MA_NOACTIVATE as isize);
        }
        WindowsAndMessaging::WM_PAINT => {
            paint_sidebar_tabbar_popup(hwnd);
            return LRESULT(0);
        }
        WindowsAndMessaging::WM_ERASEBKGND => {
            return LRESULT(1);
        }
        WindowsAndMessaging::WM_LBUTTONUP => {
            if let Some(popup) = sidebar_tabbar_popup_for_window(hwnd) {
                if let SidebarPopupContent::Tabbar(tabbar) = &popup.content {
                    let point = lparam_client_point(lparam);
                    if let Some(index) =
                        crate::shell::collapsed_sidebar_tabbar_popup_hit(tabbar, point)
                        && let Some(webtag_key) =
                            active_webtag_key_for_window(hwnd_from_handle(popup.owner))
                    {
                        let command = crate::shell::collapsed_sidebar_tabbar_click_command(
                            &tabbar.group_id,
                            index,
                        );
                        invoke_chrome_command(
                            &webtag_key,
                            hwnd_from_handle(popup.owner),
                            (0, 0),
                            command,
                        );
                    }
                }
                destroy_sidebar_tabbar_popup(hwnd_from_handle(popup.owner));
            }
            return LRESULT(0);
        }
        WindowsAndMessaging::WM_TIMER if _wparam.0 == SIDEBAR_TABBAR_POPUP_TIMER_ID => {
            if let Some(popup) = sidebar_tabbar_popup_for_window(hwnd) {
                maybe_destroy_sidebar_tabbar_popup(hwnd_from_handle(popup.owner));
            }
            return LRESULT(0);
        }
        WindowsAndMessaging::WM_DESTROY | WindowsAndMessaging::WM_NCDESTROY => {
            remove_sidebar_tabbar_popup_window(hwnd);
        }
        _ => {}
    }
    unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, _wparam, lparam) }
}

#[cfg(feature = "shell-chrome")]
fn paint_sidebar_tabbar_popup(hwnd: HWND) {
    let Some(popup) = sidebar_tabbar_popup_for_window(hwnd) else {
        return;
    };
    // A per-pixel-alpha layered window paints via UpdateLayeredWindow, not
    // WM_PAINT; validate the region and refresh the uploaded surface.
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let _ = BeginPaint(hwnd, &mut ps);
        let _ = EndPaint(hwnd, &ps);
    }
    let width = popup.rect.right - popup.rect.left;
    let height = popup.rect.bottom - popup.rect.top;
    upload_sidebar_tabbar_popup(hwnd, &popup.content, width, height);
}

/// Paints the open popup of `owner` again where it is.
#[cfg(feature = "shell-chrome")]
fn repaint_sidebar_tabbar_popup(owner: HWND) {
    if let Some(popup) = sidebar_tabbar_popup_for_owner(owner) {
        let _scale = crate::dpi::enter_window_message(owner);
        let (width, height) = (
            popup.rect.right - popup.rect.left,
            popup.rect.bottom - popup.rect.top,
        );
        let window = hwnd_from_handle(popup.window);
        upload_sidebar_tabbar_popup(window, &popup.content, width, height);
    }
}

#[cfg(feature = "shell-chrome")]
fn sidebar_tabbar_popup_for_owner(owner: HWND) -> Option<SidebarTabbarPopup> {
    SIDEBAR_TABBAR_POPUPS
        .get()
        .and_then(|popups| popups.lock().ok())
        .and_then(|popups| popups.get(&hwnd_handle(owner)).cloned())
}

#[cfg(feature = "shell-chrome")]
fn sidebar_tabbar_popup_for_window(window: HWND) -> Option<SidebarTabbarPopup> {
    let handle = hwnd_handle(window);
    SIDEBAR_TABBAR_POPUPS
        .get()
        .and_then(|popups| popups.lock().ok())
        .and_then(|popups| {
            popups
                .values()
                .find(|popup| popup.window == handle)
                .cloned()
        })
}

#[cfg(feature = "shell-chrome")]
fn destroy_sidebar_tabbar_popup(owner: HWND) {
    let removed = SIDEBAR_TABBAR_POPUPS
        .get()
        .and_then(|popups| popups.lock().ok())
        .and_then(|mut popups| popups.remove(&hwnd_handle(owner)));
    if let Some(popup) = removed
        && is_window_handle_valid(popup.window)
    {
        unsafe {
            let _ = WindowsAndMessaging::KillTimer(
                Some(hwnd_from_handle(popup.window)),
                SIDEBAR_TABBAR_POPUP_TIMER_ID,
            );
            let _ = WindowsAndMessaging::DestroyWindow(hwnd_from_handle(popup.window));
        }
    }
}

#[cfg(feature = "shell-chrome")]
fn remove_sidebar_tabbar_popup_window(window: HWND) {
    let handle = hwnd_handle(window);
    if let Some(popups) = SIDEBAR_TABBAR_POPUPS.get()
        && let Ok(mut popups) = popups.lock()
        && let Some(owner) = popups
            .iter()
            .find(|(_, popup)| popup.window == handle)
            .map(|(owner, _)| *owner)
    {
        popups.remove(&owner);
    }
}

#[cfg(feature = "shell-chrome")]
fn window_class_name(hwnd: HWND) -> String {
    let mut buffer = [0u16; 96];
    let copied = unsafe { WindowsAndMessaging::GetClassNameW(hwnd, &mut buffer) };
    if copied <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buffer[..copied as usize])
    }
}

fn notify_window_position_changed(hwnd: HWND) {
    let Some(webtag_key) = active_webtag_key_for_window(hwnd) else {
        return;
    };
    let Some(webtag) = webtag_for_key(&webtag_key) else {
        return;
    };
    let Some(handler) = find_webview_handler(&webtag) else {
        return;
    };
    let _ = handler.notify_parent_position_changed();
}

fn sync_webtag_content_bounds(hwnd: HWND, webtag_key: &str) {
    let rect = content_rect_for_window(hwnd, webtag_key);
    sync_webtag_content_bounds_to_rect(hwnd, webtag_key, rect);
}

fn sync_webtag_content_bounds_to_rect(hwnd: HWND, webtag_key: &str, rect: RECT) {
    sync_content_bounds_in_card(hwnd, webtag_key, webtag_key, rect);
}

/// Places `webtag_key`'s content at `rect`, rounded as the card of `card_key` is.
fn sync_content_bounds_in_card(hwnd: HWND, card_key: &str, webtag_key: &str, rect: RECT) {
    if host_window_is_retiring(hwnd) {
        return;
    }
    let width = (rect.right - rect.left).max(0);
    let height = (rect.bottom - rect.top).max(0);
    let (corner_radii, corner_outside) = surface_clip_style(hwnd, card_key, rect);
    let css_scale = window_css_scale(hwnd);
    let host_bounds = ContentBounds {
        hwnd: hwnd_handle(hwnd),
        left: rect.left,
        top: rect.top,
        width,
        height,
        corner_radii,
        corner_outside,
        css_scale_milli: (css_scale * 1000.0).round() as u32,
    };
    let Some(webtag) = webtag_for_key(webtag_key) else {
        return;
    };
    let Some(handler) = find_webview_handler(&webtag) else {
        return;
    };
    let surface = hwnd_from_handle(handler.native_view().window);
    if surface != hwnd
        && let Err(err) = handler.set_parent_window(hwnd_handle(hwnd))
    {
        log::debug!("Failed to set Windows WebView parent for {webtag_key}: {err}");
    }
    place_refresh_bar(hwnd, webtag_key, rect, corner_radii);
    let controller_bounds = rect;
    let bounds_changed = webtag_content_bounds_changed(webtag_key, host_bounds);
    if bounds_changed {
        // Physical px per CSS px: the monitor scale for a shell window, so
        // the page renders at the display's DPI like the chrome around it;
        // the fit factor for a device frame, keeping the simulated device's
        // logical viewport.
        if let Err(err) = handler.set_rasterization_scale(css_scale) {
            log::debug!("Failed to set WebView rasterization scale: {err}");
        }
        #[cfg(feature = "runtime")]
        report_surface_viewport(hwnd, &webtag, width, height);
    }
    if bounds_changed
        && let Err(err) = handler.set_content_geometry(
            controller_bounds.left,
            controller_bounds.top,
            controller_bounds.right - controller_bounds.left,
            controller_bounds.bottom - controller_bounds.top,
            corner_radii,
            corner_outside,
        )
    {
        log::debug!("Failed to sync Windows WebView content bounds: {err}");
    }
    if bounds_changed {
        // WebView2 does not invalidate the parent pixels it just uncovered.
        // Without this repaint, a smaller incoming surface leaves the old
        // page's white right/bottom strips in the shell gutter until another
        // unrelated desktop activation happens.
        repaint_window_now(hwnd);
    }
    let _ = handler.notify_parent_position_changed();
}

/// Physical pixels per CSS pixel for the page in `hwnd`: the device-frame
/// display scale when simulated (monitor DPI limited by the work area),
/// else the monitor scale.
fn window_css_scale(hwnd: HWND) -> f64 {
    #[cfg(feature = "device-frame")]
    if let Some(fit) = crate::device_frame::device_frame_fit_scale(hwnd_handle(hwnd)) {
        return fit;
    }
    crate::dpi::window_scale(hwnd)
}

#[cfg(feature = "runtime")]
fn report_surface_viewport(hwnd: HWND, webtag: &WebTag, width: i32, height: i32) {
    if width <= 0 || height <= 0 {
        return;
    }
    let appid = webtag.extract_appid();
    if appid.is_empty() {
        return;
    }
    let scale = window_css_scale(hwnd);
    lingxia::windows::set_surface_viewport(&appid, width as f64 / scale, height as f64 / scale);
}

fn attached_has_maximized_native_panel(attached: &WindowsChromeAttachedLayout) -> bool {
    attached
        .panels
        .iter()
        .any(|panel| panel.webtag_key.is_empty() && host_panel_is_maximized(&panel.panel_id))
}

fn collapse_obscured_webview_panels(hwnd: HWND, laid_out: &HashSet<String>) {
    let Some(panels) = WEBVIEW_PANELS.get() else {
        return;
    };
    let visible = VISIBLE_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .map(|panels| panels.clone())
        .unwrap_or_default();
    let obscured = {
        let Ok(panels) = panels.lock() else {
            return;
        };
        panels
            .iter()
            .filter(|(panel_id, panel)| {
                visible.contains(*panel_id) && !laid_out.contains(&panel.webtag_key)
            })
            .map(|(_, panel)| panel.webtag_key.clone())
            .collect::<Vec<_>>()
    };
    // Bounds resolution reads the panel registry again through
    // `surface_clip_style`; never call it while holding that registry lock.
    for webtag_key in obscured {
        sync_webtag_content_bounds_to_rect(hwnd, &webtag_key, RECT::default());
    }
}

/// WebViews whose controller is hidden only because a maximized docked slot
/// covers them. Their lifecycle visibility stays `true`: the page is still
/// shown, under the overlay, and comes back with its frame untouched.
static COVERED_WEBTAGS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn webtag_is_covered(webtag_key: &str) -> bool {
    COVERED_WEBTAGS
        .get()
        .and_then(|covered| covered.lock().ok())
        .is_some_and(|covered| covered.contains(webtag_key))
}

fn set_webtag_covered(webtag_key: &str, covered: bool) {
    let registry = COVERED_WEBTAGS.get_or_init(|| Mutex::new(HashSet::new()));
    if let Ok(mut registry) = registry.lock() {
        if covered {
            registry.insert(webtag_key.to_string());
        } else {
            registry.remove(webtag_key);
        }
    }
}

/// Whether the WebView's content is on screen: visible to the lifecycle and
/// not covered by a maximized slot.
pub(crate) fn webtag_content_is_shown(webtag_key: &str) -> bool {
    webtag_is_visible(webtag_key) && !webtag_is_covered(webtag_key)
}

/// One WebView's visibility step: what its controller and its lifecycle
/// should become, and whether the controller is currently shown.
struct WebtagVisibilityStep {
    key: String,
    handler: WindowsWebViewHandler,
    lifecycle_visible: bool,
    covered: bool,
    content_visible: bool,
    content_was_visible: bool,
}

fn reconcile_host_webview_visibility(
    hwnd: HWND,
    visible_webtags: &HashSet<String>,
    covered_webtags: &HashSet<String>,
) {
    let host = hwnd_handle(hwnd);
    // A transiently invisible host (frame-style churn during a present, or a
    // minimize) must not strip its webviews: nothing is on screen anyway, and
    // hiding the docked panel here blinks it once the host is back. The next
    // layout pass on a visible host reconciles.
    if !is_window_visible(hwnd) || is_minimized(hwnd) {
        return;
    }
    let mut to_show = Vec::new();
    let mut to_hide = Vec::new();

    for webtag in lingxia_webview::platform::windows::list_content_webtags() {
        let key = webtag.key().to_string();
        let Some(window) = window_handle_for_key(&key) else {
            continue;
        };
        if hwnd_handle(window) != host {
            continue;
        }
        let Some(handler) = find_webview_handler(&webtag) else {
            continue;
        };
        let lifecycle_visible = visible_webtags.contains(&key);
        let covered = lifecycle_visible && covered_webtags.contains(&key);
        let content_visible = lifecycle_visible && !covered;
        let was_covered = webtag_is_covered(&key);
        let content_was_visible = webtag_is_visible(&key) && !was_covered;
        if lifecycle_visible == webtag_is_visible(&key)
            && covered == was_covered
            && content_visible == content_was_visible
        {
            continue;
        }
        let step = WebtagVisibilityStep {
            key,
            handler,
            lifecycle_visible,
            covered,
            content_visible,
            content_was_visible,
        };
        if content_visible && !content_was_visible {
            to_show.push(step);
        } else {
            to_hide.push(step);
        }
    }

    // WebView2 controller visibility changes are not atomic across
    // controllers. Retire outgoing content first: a short shell-background
    // frame is preferable to leaking stale page pixels through the incoming
    // controller's rounded edges or letting the outgoing HWND intercept input.
    for step in to_hide.into_iter().chain(to_show) {
        apply_reconciled_visibility(step);
    }
}

fn apply_reconciled_visibility(step: WebtagVisibilityStep) {
    let WebtagVisibilityStep {
        key,
        handler,
        lifecycle_visible,
        covered,
        content_visible,
        content_was_visible,
    } = step;
    if content_visible != content_was_visible {
        if let Err(err) = handler.set_content_visible(content_visible) {
            log::debug!(
                "failed to {} Windows WebView during visibility reconcile for {key}: {err}",
                if content_visible { "show" } else { "hide" }
            );
            return;
        }
        if content_visible {
            let _ = handler.notify_parent_position_changed();
        }
    }
    set_webtag_covered(&key, covered);
    // A covered WebView keeps its lifecycle visibility: nothing fires while a
    // maximized slot is over it, and nothing fires when the slot restores.
    notify_webtag_visibility(&key, lifecycle_visible);
}

fn webtag_content_bounds_changed(webtag_key: &str, bounds: ContentBounds) -> bool {
    let state = WEBTAG_CONTENT_BOUNDS.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut state) = state.lock() else {
        return true;
    };
    match state.get(webtag_key) {
        Some(previous) if *previous == bounds => false,
        _ => {
            state.insert(webtag_key.to_string(), bounds);
            true
        }
    }
}

fn handle_window_position_changed(hwnd: HWND, lparam: LPARAM) {
    let pos = lparam.0 as *const WindowsAndMessaging::WINDOWPOS;
    if pos.is_null() {
        sync_window_layout(hwnd);
        return;
    }
    let flags = unsafe { (*pos).flags };
    let moved = flags.0 & WindowsAndMessaging::SWP_NOMOVE.0 == 0;
    let sized = flags.0 & WindowsAndMessaging::SWP_NOSIZE.0 == 0;
    // A hidden host shown again (tray reopen) brings no WM_SIZE: the layout pass is what
    // marks its page visible again, and with it the lxapp's onShow.
    let shown = flags.0 & WindowsAndMessaging::SWP_SHOWWINDOW.0 != 0;
    if shown {
        cover::shown(hwnd);
    }
    if flags.0 & WindowsAndMessaging::SWP_NOZORDER.0 == 0 {
        cover::restacked(hwnd);
    }
    // First, so that the resized host is not seen beside its cover.
    if (moved || sized) && cover::is_covered(hwnd) {
        sync_floating_overlays(hwnd);
    }
    if shown && !sized {
        sync_window_layout(hwnd);
    }
    if sized {
        // This pass runs before `WM_SIZE`: laid out against the previous width's sidebar, the
        // page reports a viewport whose size class the hysteresis band then holds.
        #[cfg(feature = "shell-chrome")]
        report_shell_surface_width(hwnd);
        sync_window_layout(hwnd);
        if chrome_renderer_for(hwnd).is_some() {
            invalidate_window(hwnd);
        }
    } else if moved {
        notify_window_position_changed(hwnd);
    }
    if moved || sized {
        sync_floating_overlays(hwnd);
    }
    let hidden = flags.0 & WindowsAndMessaging::SWP_HIDEWINDOW.0 != 0;
    if hidden {
        first_window::cancel_page(hwnd);
    }
    if (moved || sized || shown || hidden)
        && let Some(webtag_key) = window_webtag_key(hwnd)
    {
        sync_surface_close_button_for_webtag(hwnd, &webtag_key);
    }
}

fn webtag_for_key(webtag_key: &str) -> Option<WebTag> {
    lingxia_webview::platform::windows::list_content_webtags()
        .into_iter()
        .find(|webtag| webtag.key() == webtag_key)
}

fn attached_layout_for_window(
    hwnd: HWND,
    active_webtag_key: &str,
    client: RECT,
) -> Option<WindowsChromeAttachedLayout> {
    let renderer = chrome_renderer_for(hwnd)?;
    let layout = current_window_layout(active_webtag_key);
    let panels = visible_panel_layout_inputs();
    // A collapsed aside with nothing else docked still has its restore handle
    // to lay out: the main gives up that strip.
    if panels.is_empty() && lingxia_windows_contract::collapsed_aside_panels().is_empty() {
        return None;
    }
    renderer
        .attached_layout(client, &layout, &panels)
        .map(|mut attached| {
            attached.main_region = normalize_rect(attached.main_region);
            attached.main = normalize_rect(attached.main);
            for panel in &mut attached.panels {
                panel.rect = normalize_rect(panel.rect);
            }
            let _ = hwnd;
            attached
        })
}

fn attached_state_for_window(
    hwnd: HWND,
    active_webtag_key: &str,
    client: RECT,
) -> Option<WindowsChromeAttachedState> {
    let layout = attached_layout_for_window(hwnd, active_webtag_key, client)?;
    let panels = layout
        .panels
        .into_iter()
        .map(|panel| {
            let panel_id = panel.panel_id.clone();
            WindowsChromePanel {
                panel_id: panel_id.clone(),
                webtag_key: panel.webtag_key.clone(),
                title: webview_panel_title(&panel_id),
                rect: panel.rect,
                header_rect: panel.header_rect,
                resize_handle: panel.resize_handle,
                host_content: host_panel_content(&panel_id),
                docked: panel_is_docked(&panel_id),
                overlay: panel.overlay,
            }
        })
        .collect();
    Some(WindowsChromeAttachedState {
        main_region: layout.main_region,
        main: layout.main,
        panels,
    })
}

fn webview_panel_title(panel_id: &str) -> String {
    WEBVIEW_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .and_then(|panels| panels.get(panel_id).map(|panel| panel.title.clone()))
        .unwrap_or_default()
}

fn visible_panel_layout_inputs() -> Vec<WindowsChromePanelLayoutInput> {
    let mut out = Vec::new();
    let visible = VISIBLE_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .map(|panels| panels.clone())
        .unwrap_or_default();

    if let Some(panels) = WEBVIEW_PANELS.get()
        && let Ok(panels) = panels.lock()
    {
        for (panel_id, panel) in panels.iter() {
            if visible.contains(panel_id) {
                out.push(WindowsChromePanelLayoutInput {
                    panel_id: panel_id.clone(),
                    webtag_key: panel.webtag_key.clone(),
                    position: panel.position,
                    requested_size: panel.requested_size,
                    docked: panel.docked,
                    overlay: panel.overlay,
                    // The core's slot maximize is mirrored per panel id; an
                    // overlay flagged so is a docked slot covering the main.
                    maximized: panel.maximized
                        || (panel.overlay
                            && lingxia_windows_contract::aside_panel_maximized(panel_id)),
                    main_surface: false,
                });
            }
        }
    }

    if let Some(panels) = HOST_PANELS.get()
        && let Ok(panels) = panels.lock()
    {
        for (panel_id, panel) in panels.iter() {
            if visible.contains(panel_id) {
                out.push(WindowsChromePanelLayoutInput {
                    panel_id: panel_id.clone(),
                    webtag_key: String::new(),
                    position: panel.position,
                    requested_size: panel.requested_size,
                    docked: panel.docked,
                    overlay: false,
                    maximized: panel.maximized && panel.show_maximize,
                    main_surface: panel.maximized && !panel.show_maximize,
                });
            }
        }
    }

    out
}

fn host_panel_content(panel_id: &str) -> Option<WindowsHostPanelContent> {
    let entry = HOST_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .and_then(|panels| panels.get(panel_id).cloned())?;
    let tabs = PANEL_TABS
        .get()
        .and_then(|tabs| tabs.lock().ok())
        .and_then(|tabs| tabs.get(panel_id).cloned())
        .unwrap_or_default();
    Some(WindowsHostPanelContent {
        title: Some(entry.title),
        body: Some(entry.body),
        tabs,
        maximized: entry.maximized,
        show_maximize: entry.show_maximize,
    })
}

fn paint_window_chrome(hwnd: HWND) {
    let Some(webtag_key) = active_webtag_key_for_window(hwnd) else {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let _ = EndPaint(hwnd, &ps);
            let _ = hdc;
        }
        return;
    };
    let Some(renderer) = chrome_renderer_for(hwnd) else {
        return;
    };
    let mut client = RECT::default();
    unsafe {
        let _ = WindowsAndMessaging::GetClientRect(hwnd, &mut client);
    }
    #[cfg(feature = "shell-chrome")]
    let _painting = crate::shell::painting(hwnd, invalidate_window);
    let interaction = chrome_interaction(hwnd);
    let state = WindowsChromeState {
        hwnd,
        client,
        layout: current_window_layout(&webtag_key),
        attached: attached_state_for_window(hwnd, &webtag_key, client),
        frame_button_hover: interaction.frame_button_hover,
        frame_button_pressed: interaction.frame_button_pressed,
        cursor: interaction.cursor,
    };
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let invalid = ps.rcPaint;
        if invalid.right > invalid.left && invalid.bottom > invalid.top {
            let width = client.right - client.left;
            let height = client.bottom - client.top;
            match chrome_back_buffer_dc(hwnd, width, height) {
                Some(buffer) => {
                    let saved = SaveDC(buffer);
                    let _ = IntersectClipRect(
                        buffer,
                        invalid.left,
                        invalid.top,
                        invalid.right,
                        invalid.bottom,
                    );
                    paint_chrome_into(
                        buffer,
                        hwnd,
                        &webtag_key,
                        renderer.as_ref(),
                        &state,
                        invalid,
                    );
                    let _ = RestoreDC(buffer, saved);
                    #[cfg(feature = "shell-chrome")]
                    if let Some(dock) = sidebar_material::dock(&state) {
                        sidebar_material::prepare_dib(hwnd, buffer, invalid, dock);
                    }
                    // No WS_CLIPCHILDREN: the blit needs the same webview
                    // exclusions as the render or it would stamp over live
                    // WebView2 children.
                    let saved = SaveDC(hdc);
                    exclude_host_webview_content_from_paint(hdc, hwnd, &webtag_key);
                    let _ = BitBlt(
                        hdc,
                        invalid.left,
                        invalid.top,
                        invalid.right - invalid.left,
                        invalid.bottom - invalid.top,
                        Some(buffer),
                        invalid.left,
                        invalid.top,
                        SRCCOPY,
                    );
                    let _ = RestoreDC(hdc, saved);
                    // The blit leaves out a shown page's rect; its floor goes there directly.
                    #[cfg(feature = "components")]
                    let _ = floor::paint(hdc, hwnd, &webtag_key);
                }
                None => {
                    #[cfg(feature = "shell-chrome")]
                    sidebar_material::reset_dock(hwnd);
                    paint_chrome_into(hdc, hwnd, &webtag_key, renderer.as_ref(), &state, invalid)
                }
            }
        }
        let _ = EndPaint(hwnd, &ps);
    }
}

fn paint_chrome_into(
    hdc: HDC,
    hwnd: HWND,
    webtag_key: &str,
    renderer: &dyn lingxia_windows_contract::WindowsChromeRenderer,
    state: &WindowsChromeState,
    invalid: RECT,
) {
    unsafe {
        let saved = SaveDC(hdc);
        exclude_host_webview_content_from_paint(hdc, hwnd, webtag_key);
        renderer.paint_region(hdc, state, invalid);
        let _ = RestoreDC(hdc, saved);
    }
    #[cfg(feature = "components")]
    let _ = floor::paint(hdc, hwnd, webtag_key);
}

/// Clips every visible webview surface hosted by `hwnd` (main content and
/// attached webview panels) out of `hdc`; without WS_CLIPCHILDREN, painting
/// over a live WebView2 child flashes it until the child repaints.
fn exclude_host_webview_content_from_paint(hdc: HDC, hwnd: HWND, webtag_key: &str) {
    // Content made in a parked parent and presented here is in this window too: left in the
    // blit, the chrome stamps over its GDI children, such as a failed GPU page's recovery panel.
    if let Some(webtag) = webtag_for_key(webtag_key)
        && let Some(handler) = find_webview_handler(&webtag)
        && (hwnd_from_handle(handler.native_view().window) == hwnd
            || handler.has_parent_window(hwnd_handle(hwnd)))
    {
        exclude_content_from_paint(
            hdc,
            hwnd,
            webtag_key,
            content_rect_for_window(hwnd, webtag_key),
        );
    }

    let mut client = RECT::default();
    unsafe {
        if WindowsAndMessaging::GetClientRect(hwnd, &mut client).is_err() {
            return;
        }
    }
    let Some(attached) = attached_layout_for_window(hwnd, webtag_key, client) else {
        return;
    };
    for panel in &attached.panels {
        // Native (chrome-drawn) panels have no webview; a not-yet-visible
        // webview panel still wants its placeholder card painted.
        if !panel.webtag_key.is_empty() && webtag_content_is_shown(&panel.webtag_key) {
            // The aside's toolbar and navigation rows are chrome; only the
            // webview area below them leaves the paint clip.
            let mut rect = panel.rect;
            rect.top = panel_webview_top(&panel.panel_id, panel.rect, panel.header_rect);
            exclude_content_from_paint(hdc, hwnd, &panel.webtag_key, rect);
        }
    }
}

/// Height of an lxapp aside's navigation bar, matching the main navbar.
pub(crate) fn aside_panel_navigation_height() -> i32 {
    crate::dpi::px(38)
}

/// The navigation bar row of an lxapp aside: directly under the slot
/// header, while the page its active child shows wants one.
pub(crate) fn aside_panel_navigation_rect(
    panel_id: &str,
    rect: RECT,
    header: Option<RECT>,
) -> Option<RECT> {
    let header = header?;
    lingxia_windows_contract::aside_panel_navigation(panel_id)?;
    Some(normalize_rect(RECT {
        left: header.left,
        top: header.bottom,
        right: header.right,
        bottom: (header.bottom + aside_panel_navigation_height()).min(rect.bottom),
    }))
}

/// Height of an lxapp aside's segmented tabBar row.
pub(crate) fn aside_panel_tabbar_height() -> i32 {
    crate::dpi::px(28)
}

/// The tabBar row of an lxapp aside: under its navigation bar (or its header
/// when the bar takes no height), while its page is a tab page.
pub(crate) fn aside_panel_tabbar_rect(
    panel_id: &str,
    rect: RECT,
    header: Option<RECT>,
) -> Option<RECT> {
    let above = aside_panel_navigation_rect(panel_id, rect, header).or(header)?;
    lingxia_windows_contract::aside_panel_tabbar(panel_id)?;
    Some(normalize_rect(RECT {
        left: above.left,
        top: above.bottom,
        right: above.right,
        bottom: (above.bottom + aside_panel_tabbar_height()).min(rect.bottom),
    }))
}

/// Top edge of a panel's webview: below its header, navigation and tabBar rows.
pub(crate) fn panel_webview_top(panel_id: &str, rect: RECT, header: Option<RECT>) -> i32 {
    aside_panel_tabbar_rect(panel_id, rect, header)
        .or_else(|| aside_panel_navigation_rect(panel_id, rect, header))
        .map(|row| row.bottom)
        .or(header.map(|header| header.bottom))
        .map_or(rect.top, |top| top.clamp(rect.top, rect.bottom))
}

/// Leaves the chrome to paint outside a rounded surface's arcs: the surface clips its corners,
/// and a pixel nobody paints shows through the window.
fn exclude_content_from_paint(hdc: HDC, hwnd: HWND, webtag_key: &str, rect: RECT) {
    let (radii, _) = surface_clip_style(hwnd, webtag_key, rect);
    let Some(region) = rounded_content_region(rect, radii) else {
        return exclude_clip_rect_if_non_empty(hdc, rect);
    };
    unsafe {
        windows::Win32::Graphics::Gdi::ExtSelectClipRgn(
            hdc,
            Some(region),
            windows::Win32::Graphics::Gdi::RGN_DIFF,
        );
        let _ = DeleteObject(region.into());
    }
}

/// The pixels of `rect` whose centres lie within its corner arcs, a region the caller owns;
/// `None` when nothing rounds. A surface's own clip reaches half a pixel further.
fn rounded_content_region(
    rect: RECT,
    radii: [i32; 4],
) -> Option<windows::Win32::Graphics::Gdi::HRGN> {
    use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, RGN_OR};
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if radii.iter().all(|r| *r <= 0) || width <= 0 || height <= 0 {
        return None;
    }
    let [tl, tr, br, bl] = radii.map(|r| r.clamp(0, (width / 2).min(height / 2)));
    // Row by row: GDI's elliptic regions fall short of their arcs on small radii.
    let inset = |r: i32, row: i32| -> i32 {
        if r <= 0 || row >= r {
            return 0;
        }
        let (r, dy) = (r as f32, r as f32 - row as f32 - 0.5);
        (r - 0.5 - (r * r - dy * dy).max(0.0).sqrt())
            .ceil()
            .max(0.0) as i32
    };
    unsafe {
        let top = tl.max(tr);
        let bottom = bl.max(br);
        let region = CreateRectRgn(rect.left, rect.top + top, rect.right, rect.bottom - bottom);
        for y in (0..top).chain(height - bottom..height) {
            let below = height - 1 - y;
            let left = inset(tl, y).max(inset(bl, below));
            let right = width - inset(tr, y).max(inset(br, below));
            if right > left {
                let row = CreateRectRgn(
                    rect.left + left,
                    rect.top + y,
                    rect.left + right,
                    rect.top + y + 1,
                );
                CombineRgn(Some(region), Some(region), Some(row), RGN_OR);
                let _ = DeleteObject(row.into());
            }
        }
        Some(region)
    }
}

fn exclude_clip_rect_if_non_empty(hdc: HDC, rect: RECT) {
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return;
    }
    unsafe {
        let _ = ExcludeClipRect(hdc, rect.left, rect.top, rect.right, rect.bottom);
    }
}

#[cfg(feature = "shell-chrome")]
fn rgb_to_colorref(rgb: u32) -> COLORREF {
    COLORREF(((rgb & 0xff) << 16) | (rgb & 0x00ff00) | ((rgb >> 16) & 0xff))
}

fn normalize_rect(mut rect: RECT) -> RECT {
    if rect.right < rect.left {
        rect.right = rect.left;
    }
    if rect.bottom < rect.top {
        rect.bottom = rect.top;
    }
    rect
}

fn handler_not_ready(webtag: &WebTag) -> WebViewError {
    WebViewError::WebView(format!("WebView handler not found for {}", webtag.key()))
}

fn mark_active(webtag: &WebTag) {
    let slot = ACTIVE_WEBTAG.get_or_init(|| Mutex::new(None));
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(webtag.clone());
    }
}

fn active_host_window() -> Option<HWND> {
    active_host_window_except(None)
}

fn active_host_window_except(excluded: Option<HWND>) -> Option<HWND> {
    // Prefer the host the active page is presented in, or the focused host, so
    // another workspace window keeps receiving its panels. A page's own native
    // parent can become the active webtag during navigation; ignore parked
    // parents and fall back to the primary workspace host.
    let usable = |hwnd: &HWND| {
        Some(*hwnd) != excluded
            && is_valid_host_window(*hwnd)
            && host_window_owner_is_live(*hwnd)
            && !window_is_parked_page_parent(*hwnd)
    };
    let mapped = ACTIVE_WEBTAG
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|slot| slot.as_ref().map(|webtag| webtag.key().to_string()))
        // A focused float/adaptive-aside overlay is a child presentation, not
        // the shell host that a new main tab should replace. Resolve it back
        // to its owner before considering the overlay's own HWND.
        .and_then(|key| floating_overlay_owner(&key).or_else(|| window_handle_for_key(&key)))
        .filter(|hwnd| usable(hwnd));
    mapped
        .or_else(|| focused_registered_host_window_except(excluded).filter(|hwnd| usable(hwnd)))
        .or_else(|| primary_host_window_except(excluded))
        .or_else(|| first_visible_registered_host_window_except(excluded))
}

fn set_primary_host_window(hwnd: HWND) {
    if is_tray_popover(hwnd) && stored_primary_host_window().is_some_and(|host| host != hwnd) {
        return;
    }
    // A restart may present the successor before the retiring host is
    // destroyed; hand its frame over now, WM_DESTROY is only the fallback.
    if let Some(previous) = stored_primary_host_window()
        && previous != hwnd
        && !is_window_visible(previous)
    {
        hand_over_primary_window_frame(previous);
    }
    restore_primary_window_frame(hwnd);
    let slot = PRIMARY_HOST_WINDOW.get_or_init(|| Mutex::new(None));
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(hwnd_handle(hwnd));
    }
    cover::host_arrived(hwnd);
    // The first WM_SIZE can run while the home lxapp is still opening, before
    // its surface graph can accept the width. Seed again once this HWND has
    // become the real shell host so the graph never stays at its Medium
    // default until the user manually resizes the window.
    #[cfg(feature = "shell-chrome")]
    report_shell_surface_width(hwnd);
}

fn primary_host_window_except(excluded: Option<HWND>) -> Option<HWND> {
    let hwnd = stored_primary_host_window()?;
    // stored_primary_host_window already proves it is a live top-level window;
    // its original page WebView may have been torn down after navigation.
    if Some(hwnd) == excluded || !host_window_owner_is_live(hwnd) {
        return None;
    }
    Some(hwnd)
}

fn stored_primary_host_window() -> Option<HWND> {
    let hwnd = PRIMARY_HOST_WINDOW
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|slot| slot.map(hwnd_from_handle))?;
    if !unsafe { WindowsAndMessaging::IsWindow(Some(hwnd)).as_bool() } || !is_top_level_window(hwnd)
    {
        return None;
    }
    Some(hwnd)
}

/// Role changes can arrive while a window waits for the caller.
#[cfg(feature = "components")]
pub(crate) fn repaint_all_host_chrome() {
    let mut windows: HashSet<_> = registered_host_windows()
        .into_iter()
        .map(hwnd_handle)
        .collect();
    // Owned popups have a parent, so they are absent from the top-level list.
    if let Some(floats) = FLOATING_OVERLAYS.get().and_then(|all| all.lock().ok()) {
        windows.extend(floats.values().flatten().map(|float| float.window));
    }
    for owner in windows {
        post_to_window_thread(
            owner,
            Box::new(move || {
                let host = hwnd_from_handle(owner);
                if host_window_is_retiring(host) {
                    return;
                }
                crate::refresh_bar::restyle(host, refresh_bar_color, &|key| {
                    page_on_screen(host, key)
                });
                #[cfg(feature = "shell-chrome")]
                if chrome_renderer_for(host).is_some() {
                    let _scale = crate::dpi::enter_window_message(host);
                    #[cfg(feature = "terminal-runtime")]
                    crate::shell::restyle_terminal_image_preview(host);
                    repaint_shell_chrome(host);
                } else if is_native_framed_window(host) {
                    apply_native_window_dressing(host);
                }
                #[cfg(not(feature = "shell-chrome"))]
                apply_native_window_dressing(host);
            }),
        );
    }
}

#[cfg(feature = "shell-chrome")]
fn repaint_shell_chrome(host: HWND) {
    let owner = hwnd_handle(host);
    invalidate_window(host);
    if window_is_device_framed(host)
        && let Some(key) = active_webtag_key_for_window(host)
        && let Some(tag) = webtag_for_key(&key)
        && let Some(layout) =
            current_window_layout(&key).downcast_ref::<crate::shell::WindowsShellWindowLayout>()
    {
        crate::shell::restyle_frame_bars(owner, &tag, layout);
    }
    repaint_card_corners(host);
    repaint_transparent_tabbar_overlay(host);
    if let Some(window) = NAVIGATION_BAR_OVERLAYS
        .get()
        .and_then(|entries| entries.lock().ok())
        .and_then(|entries| entries.get(&owner).map(|entry| entry.window))
        && let Some(key) = active_webtag_key_for_window(host)
    {
        upload_navigation_bar_overlay(hwnd_from_handle(window), &current_window_layout(&key));
    }
    if let Some(window) = full_chrome_caption::overlay_window(host) {
        full_chrome_caption::upload_overlay(hwnd_from_handle(window));
    }
    sidebar_peek::repaint(host);
    tabbar_overflow::restyle(host);
    repaint_sidebar_tabbar_popup(host);
    repaint_phone_tab_switcher(owner);
    let notice = SHELL_NOTICE_POPUPS
        .get()
        .and_then(|notices| notices.lock().ok())
        .and_then(|notices| notices.get(&owner).cloned());
    if let Some(notice) = notice {
        upload_shell_notice(
            hwnd_from_handle(notice.window),
            &notice.title,
            &notice.message,
            notice.width,
            notice.height,
        );
    }
}

// A full layout pass would also raise surfaces and move focus.
#[cfg(feature = "shell-chrome")]
fn repaint_card_corners(host: HWND) {
    let Some(cache) = WEBTAG_CONTENT_BOUNDS.get() else {
        return;
    };
    let entries: Vec<_> = match cache.lock() {
        Ok(bounds) => bounds
            .iter()
            .filter(|(_, b)| b.hwnd == hwnd_handle(host) && b.corner_radii != [0; 4])
            .map(|(key, b)| (key.clone(), *b))
            .collect(),
        Err(_) => return,
    };
    for (key, bounds) in entries {
        let rect = RECT {
            left: bounds.left,
            top: bounds.top,
            right: bounds.left + bounds.width,
            bottom: bounds.top + bounds.height,
        };
        let (_, outside) = surface_clip_style(host, &key, rect);
        if outside == bounds.corner_outside {
            continue;
        }
        let Some(tag) = webtag_for_key(&key) else {
            continue;
        };
        let Some(handler) = find_webview_handler(&tag) else {
            continue;
        };
        if handler
            .set_content_geometry(
                bounds.left,
                bounds.top,
                bounds.width,
                bounds.height,
                bounds.corner_radii,
                outside,
            )
            .is_ok()
            && let Ok(mut entries) = cache.lock()
            && let Some(current) = entries.get_mut(&key)
            && *current == bounds
        {
            current.corner_outside = outside;
        }
    }
}

fn registered_host_windows() -> Vec<HWND> {
    let Some(handles) = WEBTAG_WINDOWS.get().and_then(|handles| handles.lock().ok()) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    handles
        .values()
        .copied()
        .filter(|handle| seen.insert(*handle))
        .map(hwnd_from_handle)
        .filter(|hwnd| unsafe { WindowsAndMessaging::IsWindow(Some(*hwnd)).as_bool() })
        .filter(|hwnd| is_top_level_window(*hwnd))
        .collect()
}

/// A host window that has an area to lay out in, which a minimized one has not.
fn is_valid_host_window(hwnd: HWND) -> bool {
    (unsafe { WindowsAndMessaging::IsWindow(Some(hwnd)).as_bool() })
        && is_top_level_window(hwnd)
        && !is_minimized(hwnd)
}

/// A host window a page can be shown in, minimized or not.
fn is_live_host_window(hwnd: HWND) -> bool {
    (unsafe { WindowsAndMessaging::IsWindow(Some(hwnd)).as_bool() })
        && is_top_level_window(hwnd)
        && host_window_owner_is_live(hwnd)
}

/// The main window while it is hidden because the user closed it to the tray, or the app did.
static IN_TRAY: AtomicIsize = AtomicIsize::new(0);

fn hide_to_tray(hwnd: HWND) {
    // One that has yet to be shown for the first time still comes up by itself.
    if primary_host_window_except(None) == Some(hwnd)
        && is_window_visible(hwnd)
        && !is_tray_popover(hwnd)
    {
        IN_TRAY.store(hwnd_handle(hwnd), Ordering::Release);
    }
    unsafe {
        let _ = WindowsAndMessaging::ShowWindow(hwnd, WindowsAndMessaging::SW_HIDE);
    }
}

/// Minimized, or in the tray.
fn is_put_away(hwnd: HWND) -> bool {
    is_minimized(hwnd)
        || IN_TRAY.load(Ordering::Acquire) == hwnd_handle(hwnd) && !is_window_visible(hwnd)
}

/// What is shown in `hwnd` now leaves it where the user put it: see [`workspace::stays_away`].
fn stays_away(hwnd: HWND) -> bool {
    workspace::stays_away(is_put_away(hwnd), app_has_foreground())
}

/// The user's last act on the app outside its windows.
static ACTED_OUTSIDE: Mutex<Option<Instant>> = Mutex::new(None);

/// A press on the tray icon, an entry of its menu, a banner or a notification. The app's own code
/// answers it, and an open made after an `await` cannot be told from one of its own accord: so
/// the first open within [`workspace::is_fresh`] counts as the answer and comes in front.
pub(crate) fn user_acted_outside() {
    *ACTED_OUTSIDE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Instant::now());
}

fn take_act_outside() -> bool {
    ACTED_OUTSIDE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
        .is_some_and(|act| workspace::is_fresh(act.elapsed()))
}

/// Brings the app in front, its window back from the taskbar or the tray. `false` without a
/// window to bring.
#[cfg(feature = "runtime")]
pub(crate) fn come_forward() -> bool {
    if is_exclusive_tray_host() {
        return crate::tray_icon::show_tray_popover();
    }
    let Some(main) = primary_host_window_except(None) else {
        return false;
    };
    // The first window of a start comes up by itself, with its content.
    first_window::is_to_come(main) || restore_and_focus_host_window(hwnd_handle(main))
}

/// [`come_forward`] for a request that may be the app's own: one a dev session drives stays
/// behind the user's work, as in [`show_host_window`].
#[cfg(feature = "runtime")]
pub(crate) fn come_forward_if_free() {
    if take_act_outside() || comes_forward() {
        come_forward();
    }
}

/// The app opened something in `window`: that comes in front as the answer to the user, or by
/// [`workspace::open_comes_forward`]. Whether it does.
#[cfg(feature = "components")]
pub(crate) fn come_forward_for_open(window: isize) -> bool {
    if is_to_come(window) {
        return false;
    }
    let forward = take_act_outside()
        || workspace::open_comes_forward(
            is_put_away(hwnd_from_handle(window)),
            app_has_foreground(),
            lxapp::is_dev_session(),
        );
    forward && restore_and_focus_host_window(window)
}

/// Whether the main window shows a page of `appid`.
#[cfg(feature = "components")]
pub(crate) fn has_main_on_screen(appid: &str) -> bool {
    active_host_window()
        .filter(|host| !is_tray_popover(*host))
        .and_then(active_webtag_key_for_window)
        .is_some_and(|key| key.split_once(':').is_some_and(|(main, _)| main == appid))
}

/// The app opened something in the main area or the side panel: what is `newly_shown` there brings
/// the window in front, what it shows already by [`workspace::follows_the_user`].
#[cfg(feature = "components")]
pub(crate) fn come_forward_for_shown(newly_shown: bool) {
    let Some(window) = primary_host_window_handle() else {
        return;
    };
    if newly_shown {
        come_forward_for_open(window);
    } else if !is_to_come(window)
        && workspace::follows_the_user(take_act_outside(), app_has_foreground())
    {
        restore_and_focus_host_window(window);
    }
}

/// The first window of a start comes up by itself, with its content.
#[cfg(feature = "components")]
fn is_to_come(window: isize) -> bool {
    #[cfg(feature = "runtime")]
    return first_window::is_to_come(hwnd_from_handle(window));
    #[cfg(not(feature = "runtime"))]
    {
        let _ = window;
        false
    }
}

fn outlives_page(hwnd: HWND) -> bool {
    workspace::outlives_page(
        hwnd_handle(hwnd),
        stored_primary_host_window().map(hwnd_handle),
        TRAY_POPOVER_HWND.load(Ordering::Relaxed),
    )
}

fn host_window_owner_is_live(hwnd: HWND) -> bool {
    if host_window_is_retiring(hwnd) {
        return false;
    }
    if outlives_page(hwnd) {
        return true;
    }
    // Native mains own their HWND independently of any WebView controller.
    if NATIVE_MAIN_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .is_some_and(|windows| windows.contains(&hwnd_handle(hwnd)))
    {
        return true;
    }
    window_webtag_key(hwnd)
        .and_then(|owner_key| webtag_for_key(&owner_key))
        .and_then(|owner| find_webview_handler(&owner))
        .is_some_and(|owner| hwnd_from_handle(owner.native_view().window) == hwnd)
}

fn host_window_is_retiring(hwnd: HWND) -> bool {
    if outlives_page(hwnd) {
        return false;
    }
    RETIRING_HOST_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .is_some_and(|windows| windows.contains(&hwnd_handle(hwnd)))
}

/// True when `hwnd` claims a webtag whose content is now presented somewhere
/// else: the parent window a page's WebView was created under, left behind
/// when the controller moved into the workspace host. It keeps its chrome and
/// its device frame but has nothing to paint, so once visible it is an empty
/// duplicate of the app — a second taskbar button that stacks over the real
/// window and swallows its clicks. A window still hosting its own webtag
/// (a native-framed or `chrome: 'full'` page window, or one whose controller
/// has not been marshalled yet) is not parked.
fn window_is_parked_page_parent(hwnd: HWND) -> bool {
    active_webtag_key_for_window(hwnd)
        .and_then(|key| window_handle_for_key(&key))
        .is_some_and(|presented| presented != hwnd)
}

fn focused_registered_host_window_except(excluded: Option<HWND>) -> Option<HWND> {
    let focused = unsafe { WindowsAndMessaging::GetForegroundWindow() };
    if focused.0.is_null() {
        return None;
    }
    if Some(focused) == excluded {
        return None;
    }
    registered_host_windows()
        .into_iter()
        .find(|candidate| *candidate == focused && host_window_owner_is_live(*candidate))
}

fn first_visible_registered_host_window_except(excluded: Option<HWND>) -> Option<HWND> {
    registered_host_windows().into_iter().find(|hwnd| {
        Some(*hwnd) != excluded
            && is_window_visible(*hwnd)
            && !is_minimized(*hwnd)
            && host_window_owner_is_live(*hwnd)
    })
}

/// The shell owns exactly ONE workspace window, also while that is minimized or
/// in the tray: see [`workspace::host_for`].
fn the_workspace_or(candidate: Option<HWND>) -> Option<HWND> {
    let host = |window: HWND| workspace::Host {
        window,
        shown: is_window_visible(window),
        separate: is_separate_shell_window(window),
    };
    // Nobody sees a second window of a headless run, whose pages keep their own.
    let workspace = primary_host_window_except(None)
        .filter(|hwnd| !is_tray_popover(*hwnd) && !DEFAULT_HOST_HEADLESS.load(Ordering::Acquire));
    workspace::host_for(
        candidate
            .filter(|hwnd| is_live_host_window(*hwnd) && !is_tray_popover(*hwnd))
            .map(host),
        workspace.map(host),
        first_visible_registered_host_window_except(None).map(host),
    )
}

/// True for windows that are legitimately their own top-level presentation
/// (native-framed windows, `chrome: 'full'` page windows, device-framed
/// simulators) rather than the shared shell workspace.
fn is_separate_shell_window(hwnd: HWND) -> bool {
    #[cfg(feature = "device-frame")]
    let device_framed = crate::device_frame::window_has_device_frame(hwnd_handle(hwnd));
    #[cfg(not(feature = "device-frame"))]
    let device_framed = false;
    is_tray_popover(hwnd)
        || is_native_framed_window(hwnd)
        || is_full_chrome_window(hwnd)
        || device_framed
}

/// Convergence half of the single-workspace invariant: after presenting
/// into `host`, any other visible shell host window is a duplicate and is
/// hidden. Real separate windows (native-framed, `chrome: 'full'`) stay, as
/// does a device-framed simulator when `host` is a desktop shell; when `host`
/// itself is device-framed, another visible device-framed window is a
/// duplicate runner silhouette and is hidden along with its bezel/overlays.
fn hide_other_workspace_windows(host: HWND) {
    if is_tray_popover(host) {
        return;
    }
    let host_device_framed = window_is_device_framed(host);
    for hwnd in registered_host_windows() {
        if hwnd == host || !is_window_visible(hwnd) || cover::is_float(hwnd) {
            continue;
        }
        // A parked page parent is never a legitimate separate window, however
        // it is framed: whatever revealed it, converge it away here. An
        // orphaned parent (no live webtag of its own) is the same silhouette
        // leak — clicking a not-yet-created overflow tab used to leave it
        // visible beside the workspace.
        let duplicate_device_frame = host_device_framed && window_is_device_framed(hwnd);
        if !duplicate_device_frame
            && is_separate_shell_window(hwnd)
            && host_window_owner_is_live(hwnd)
            && !window_is_parked_page_parent(hwnd)
        {
            continue;
        }
        log::info!("hiding duplicate shell workspace window {:?}", hwnd.0);
        hide_duplicate_workspace_window(hwnd);
    }
}

fn hide_duplicate_workspace_window(hwnd: HWND) {
    if hwnd.0.is_null() || !is_window_handle_valid(hwnd_handle(hwnd)) {
        return;
    }
    #[cfg(feature = "device-frame")]
    crate::device_frame::hide_window_device_frame(hwnd_handle(hwnd));
    unsafe {
        let _ = WindowsAndMessaging::SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            WindowsAndMessaging::SWP_NOMOVE
                | WindowsAndMessaging::SWP_NOSIZE
                | WindowsAndMessaging::SWP_NOZORDER
                | WindowsAndMessaging::SWP_NOACTIVATE
                | WindowsAndMessaging::SWP_HIDEWINDOW,
        );
    }
}

pub(crate) fn with_host_layout_batch<T>(operation: impl FnOnce() -> T) -> T {
    struct BatchGuard;

    impl Drop for BatchGuard {
        fn drop(&mut self) {
            let (flush, focus) = HOST_LAYOUT_BATCH_DEPTH.with(|depth| {
                let next = depth.get().saturating_sub(1);
                depth.set(next);
                if next == 0 {
                    (
                        HOST_LAYOUT_BATCH_PENDING.with(|pending| pending.replace(false)),
                        HOST_LAYOUT_BATCH_FOCUS_PENDING.with(|pending| pending.replace(false)),
                    )
                } else {
                    (false, false)
                }
            });
            if flush {
                flush_active_host_layout_batch();
            }
            if focus {
                focus_active_host_window();
            }
        }
    }

    HOST_LAYOUT_BATCH_DEPTH.with(|depth| depth.set(depth.get().saturating_add(1)));
    let guard = BatchGuard;
    let result = operation();
    drop(guard);
    result
}

fn flush_active_host_layout_batch() {
    let Some(hwnd) = active_host_window() else {
        return;
    };
    let owner_thread = unsafe { WindowsAndMessaging::GetWindowThreadProcessId(hwnd, None) };
    if owner_thread != 0 && owner_thread == unsafe { GetCurrentThreadId() } {
        sync_window_layout(hwnd);
        invalidate_window_chrome(hwnd);
    } else {
        request_host_layout_sync(hwnd);
    }
}

pub(crate) fn sync_active_host_layout() {
    let deferred = HOST_LAYOUT_BATCH_DEPTH.with(|depth| {
        if depth.get() == 0 {
            false
        } else {
            HOST_LAYOUT_BATCH_PENDING.with(|pending| pending.set(true));
            true
        }
    });
    if !deferred {
        sync_active_host_layout_now();
    }
}

fn sync_active_host_layout_now() {
    if let Some(hwnd) = active_host_window() {
        request_host_layout_sync(hwnd);
    }
}

fn request_host_layout_sync(hwnd: HWND) -> bool {
    request_host_layout_sync_inner(hwnd, false)
}

#[cfg(feature = "device-frame")]
fn request_host_layout_sync_forced(hwnd: HWND) -> bool {
    request_host_layout_sync_inner(hwnd, true)
}

fn request_host_layout_sync_inner(hwnd: HWND, force_bounds: bool) -> bool {
    let window = hwnd_handle(hwnd);
    if post_to_window_thread(
        window,
        Box::new(move || {
            let hwnd = hwnd_from_handle(window);
            if force_bounds {
                clear_webtag_content_bounds_for_window(window);
            }
            sync_window_layout(hwnd);
            invalidate_window_chrome(hwnd);
        }),
    ) {
        return true;
    }
    if force_bounds {
        clear_webtag_content_bounds_for_window(window);
    }
    sync_window_layout(hwnd);
    invalidate_window_chrome(hwnd);
    true
}

fn clear_webtag_content_bounds_for_window(window: isize) {
    if let Some(bounds) = WEBTAG_CONTENT_BOUNDS.get()
        && let Ok(mut bounds) = bounds.lock()
    {
        bounds.retain(|_, cached| cached.hwnd != window);
    }
}

fn clear_webtag_content_bounds(webtag_key: &str) {
    if let Some(bounds) = WEBTAG_CONTENT_BOUNDS.get()
        && let Ok(mut bounds) = bounds.lock()
    {
        bounds.remove(webtag_key);
    }
}

fn repaint_active_host() {
    if let Some(hwnd) = active_host_window() {
        invalidate_window(hwnd);
    }
}

fn attached_panel_resize_hit(hwnd: HWND, point: (i32, i32)) -> Option<AttachedPanelResizeDrag> {
    let webtag_key = active_webtag_key_for_window(hwnd)?;
    let mut client = RECT::default();
    unsafe {
        let _ = WindowsAndMessaging::GetClientRect(hwnd, &mut client);
    }
    let attached = attached_layout_for_window(hwnd, &webtag_key, client)?;
    for panel in attached.panels {
        let Some(handle) = panel.resize_handle else {
            continue;
        };
        if !point_in_rect(&handle, point) {
            continue;
        }
        let position = panel_position_for_registered_panel(&panel.panel_id)?;
        let origin_size = panel_size_for_position(panel.rect, position);
        return Some(AttachedPanelResizeDrag {
            panel_id: panel.panel_id,
            position,
            origin: point,
            origin_size,
        });
    }
    None
}

#[cfg(feature = "shell-chrome")]
fn sidebar_resize_hit(hwnd: HWND, point: (i32, i32)) -> Option<SidebarResizeDrag> {
    let state = chrome_state_for_window(hwnd)?;
    let (width, left) = crate::shell::sidebar_resize_edge(&state, point)?;
    Some(SidebarResizeDrag {
        origin_x: point.0,
        origin_width: width,
        left,
        moved: false,
    })
}

/// The sidebar's resize cursor holds while the pointer is on its edge or dragging it:
/// otherwise each `WM_SETCURSOR` puts the class arrow back between moves.
#[cfg(feature = "shell-chrome")]
fn keep_sidebar_resize_cursor(hwnd: HWND) -> bool {
    let dragging = SIDEBAR_RESIZE_DRAG
        .lock()
        .is_ok_and(|active| active.is_some());
    let on_edge = || {
        let mut cursor = POINT::default();
        let read = unsafe {
            WindowsAndMessaging::GetCursorPos(&mut cursor).is_ok()
                && ScreenToClient(hwnd, &mut cursor).as_bool()
        };
        read && sidebar_resize_hit(hwnd, (cursor.x, cursor.y)).is_some()
    };
    if dragging || on_edge() {
        set_divider_cursor(true);
        return true;
    }
    false
}

#[cfg(feature = "shell-chrome")]
fn begin_sidebar_resize_drag(hwnd: HWND, point: (i32, i32)) -> bool {
    let Some(drag) = sidebar_resize_hit(hwnd, point) else {
        return false;
    };
    if let Ok(mut active) = SIDEBAR_RESIZE_DRAG.lock() {
        *active = Some(drag);
    }
    true
}

#[cfg(feature = "shell-chrome")]
fn sidebar_resize_drag_width(drag: SidebarResizeDrag, point: (i32, i32)) -> i32 {
    let delta = if drag.left {
        point.0 - drag.origin_x
    } else {
        drag.origin_x - point.0
    };
    (drag.origin_width + delta).max(0)
}

#[cfg(feature = "shell-chrome")]
fn update_sidebar_resize_drag(hwnd: HWND, point: (i32, i32)) -> bool {
    let drag = {
        let Ok(mut active) = SIDEBAR_RESIZE_DRAG.lock() else {
            return false;
        };
        let Some(drag) = active.as_mut() else {
            return false;
        };
        drag.moved |= (point.0 - drag.origin_x).abs() >= PANE_DRAG_THRESHOLD;
        *drag
    };
    if !drag.moved {
        return true;
    }
    crate::shell::set_sidebar_drag_width(sidebar_resize_drag_width(drag, point), false);
    sync_window_layout(hwnd);
    invalidate_window_chrome(hwnd);
    true
}

/// Capture was lost mid-drag: the column goes back to its width before the
/// drag, and nothing is persisted.
#[cfg(feature = "shell-chrome")]
fn cancel_sidebar_resize_drag(hwnd: HWND) {
    let Some(drag) = SIDEBAR_RESIZE_DRAG
        .lock()
        .ok()
        .and_then(|mut active| active.take())
        .filter(|drag| drag.moved)
    else {
        return;
    };
    crate::shell::cancel_sidebar_drag(drag.origin_width);
    sync_window_layout(hwnd);
    invalidate_window_chrome(hwnd);
}

#[cfg(feature = "shell-chrome")]
fn end_sidebar_resize_drag(hwnd: HWND, point: (i32, i32)) -> bool {
    let Some(drag) = SIDEBAR_RESIZE_DRAG
        .lock()
        .ok()
        .and_then(|mut active| active.take())
    else {
        return false;
    };
    // A click on the edge is not a choice of width: in a Medium window it
    // would persist the forced rail as the user's own.
    if !drag.moved {
        return true;
    }
    crate::shell::set_sidebar_drag_width(sidebar_resize_drag_width(drag, point), true);
    sync_window_layout(hwnd);
    invalidate_window_chrome(hwnd);
    true
}

fn begin_attached_panel_resize_drag(hwnd: HWND, point: (i32, i32)) -> Option<bool> {
    let drag = attached_panel_resize_hit(hwnd, point)?;
    let vertical = panel_resize_is_vertical(drag.position);
    let slot = ATTACHED_PANEL_RESIZE_DRAG.get_or_init(|| Mutex::new(None));
    if let Ok(mut active) = slot.lock() {
        *active = Some(drag);
    }
    Some(vertical)
}

fn update_attached_panel_resize_drag(hwnd: HWND, point: (i32, i32)) -> bool {
    let Some(drag) = ATTACHED_PANEL_RESIZE_DRAG
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|active| active.clone())
    else {
        return false;
    };
    let requested = resized_panel_size(&drag, point);
    set_registered_panel_requested_size(&drag.panel_id, requested);
    sync_window_layout(hwnd);
    invalidate_window_chrome(hwnd);
    true
}

fn end_attached_panel_resize_drag() -> bool {
    ATTACHED_PANEL_RESIZE_DRAG
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|mut active| active.take())
        .is_some()
}

fn attached_panel_resize_drag_vertical() -> Option<bool> {
    ATTACHED_PANEL_RESIZE_DRAG
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|active| {
            active
                .as_ref()
                .map(|drag| panel_resize_is_vertical(drag.position))
        })
}

fn resized_panel_size(drag: &AttachedPanelResizeDrag, point: (i32, i32)) -> i32 {
    let delta = match drag.position {
        WindowsPanelPosition::Left => point.0 - drag.origin.0,
        WindowsPanelPosition::Right => drag.origin.0 - point.0,
        WindowsPanelPosition::Top => point.1 - drag.origin.1,
        WindowsPanelPosition::Bottom => drag.origin.1 - point.1,
    };
    (drag.origin_size + delta).max(1)
}

fn set_registered_panel_requested_size(panel_id: &str, requested_size: i32) {
    let requested_size = Some(requested_size);
    if let Some(panels) = WEBVIEW_PANELS.get()
        && let Ok(mut panels) = panels.lock()
        && let Some(panel) = panels.get_mut(panel_id)
    {
        panel.requested_size = requested_size;
        return;
    }
    if let Some(panels) = HOST_PANELS.get()
        && let Ok(mut panels) = panels.lock()
        && let Some(panel) = panels.get_mut(panel_id)
    {
        panel.requested_size = requested_size;
    }
}

fn panel_position_for_registered_panel(panel_id: &str) -> Option<WindowsPanelPosition> {
    if let Some(position) = WEBVIEW_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .and_then(|panels| panels.get(panel_id).map(|panel| panel.position))
    {
        return Some(position);
    }
    HOST_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .and_then(|panels| panels.get(panel_id).map(|panel| panel.position))
}

fn panel_size_for_position(rect: RECT, position: WindowsPanelPosition) -> i32 {
    match position {
        WindowsPanelPosition::Left | WindowsPanelPosition::Right => (rect.right - rect.left).max(0),
        WindowsPanelPosition::Top | WindowsPanelPosition::Bottom => (rect.bottom - rect.top).max(0),
    }
}

fn panel_resize_is_vertical(position: WindowsPanelPosition) -> bool {
    matches!(
        position,
        WindowsPanelPosition::Left | WindowsPanelPosition::Right
    )
}

fn point_in_rect(rect: &RECT, point: (i32, i32)) -> bool {
    point.0 >= rect.left && point.0 < rect.right && point.1 >= rect.top && point.1 < rect.bottom
}

fn register_webview_panel(
    panel_id: &str,
    webtag: &WebTag,
    title: &str,
    position: WindowsPanelPosition,
    requested_size: Option<i32>,
    overlay: bool,
) {
    let panels = WEBVIEW_PANELS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut panels) = panels.lock() {
        panels.insert(
            panel_id.to_string(),
            WebViewPanelEntry {
                webtag_key: webtag.key().to_string(),
                title: title.to_string(),
                position,
                requested_size,
                docked: !overlay && panel_position_is_flush_docked(position),
                overlay,
                maximized: false,
            },
        );
    }
}

#[cfg(feature = "shell-chrome")]
fn update_registered_panel_position(panel_id: &str, position: WindowsPanelPosition) {
    if let Some(panels) = WEBVIEW_PANELS.get()
        && let Ok(mut panels) = panels.lock()
        && let Some(panel) = panels.get_mut(panel_id)
    {
        panel.position = position;
        panel.docked = !panel.overlay && panel_position_is_flush_docked(position);
    }
    if let Some(panels) = HOST_PANELS.get()
        && let Ok(mut panels) = panels.lock()
        && let Some(panel) = panels.get_mut(panel_id)
    {
        panel.position = position;
        panel.docked = panel_position_is_flush_docked(position);
    }
}

#[cfg(feature = "shell-chrome")]
pub(crate) fn close_webview_panel(panel_id: &str) {
    let Some(webtag_key) = WEBVIEW_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .and_then(|panels| panels.get(panel_id).map(|panel| panel.webtag_key.clone()))
    else {
        return;
    };
    if !invoke_close_handler(&webtag_key) {
        cleanup_webview_panel(&webtag_key);
    }
    if let Some(hwnd) = active_host_window() {
        sync_window_layout(hwnd);
        invalidate_window_chrome(hwnd);
    }
}

fn panel_id_for_webtag(webtag_key: &str) -> Option<String> {
    WEBVIEW_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .and_then(|panels| {
            panels
                .iter()
                .find(|(_, panel)| panel.webtag_key == webtag_key)
                .map(|(panel_id, _)| panel_id.clone())
        })
}

fn webtag_is_registered_panel(webtag_key: &str) -> bool {
    WEBVIEW_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .is_some_and(|panels| panels.values().any(|panel| panel.webtag_key == webtag_key))
}

fn panel_is_docked(panel_id: &str) -> bool {
    if let Some(docked) = WEBVIEW_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .and_then(|panels| panels.get(panel_id).map(|panel| panel.docked))
    {
        return docked;
    }
    HOST_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .and_then(|panels| panels.get(panel_id).map(|panel| panel.docked))
        .unwrap_or(false)
}

/// Move keyboard focus into the content of the WebView `webtag_key`, once its
/// window's thread gets to it (after the layout pass that shows it).
pub(crate) fn focus_webview_content(webtag_key: &str) {
    let Some(window) = window_handle_for_key(webtag_key) else {
        return;
    };
    if cover::lies_behind(window) || ground::lies_over(window, webtag_key) {
        return;
    }
    let key = webtag_key.to_string();
    let _ = post_to_window_thread(
        hwnd_handle(window),
        Box::new(move || {
            if !webtag_content_is_shown(&key) {
                return;
            }
            if let Some(webtag) = webtag_for_key(&key)
                && let Some(handler) = find_webview_handler(&webtag)
                && let Err(err) = handler.move_focus()
            {
                log::debug!("failed to focus Windows WebView {key}: {err}");
            }
        }),
    );
}

/// Move keyboard focus into the active host window's main page.
pub(crate) fn focus_active_main_webview() {
    if let Some(hwnd) = active_host_window()
        && let Some(key) = active_webtag_key_for_window(hwnd)
    {
        focus_webview_content(&key);
    }
}

/// Alt+Left in `window` that nothing there used: the side panel or the main area it lies in goes a
/// page back. A float has no page stack.
fn go_back(window: HWND) -> bool {
    #[cfg(feature = "shell-chrome")]
    {
        if cover::is_in_float(window) || cover::has_cover_up(window) {
            return false;
        }
        let pages: Vec<(String, String)> = WEBVIEW_PANELS
            .get()
            .and_then(|panels| panels.lock().ok())
            .map(|panels| {
                (panels.iter())
                    .map(|(id, panel)| (id.clone(), panel.webtag_key.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let side_panel = pages.into_iter().find(|(_, key)| {
            window_handle_for_key(key).is_some_and(|page| {
                page == window || unsafe { WindowsAndMessaging::IsChild(page, window) }.as_bool()
            })
        });
        let in_side_panel = match side_panel {
            // A browser in the side panel has only its own history.
            Some((id, _)) if id != lingxia_windows_contract::ASIDE_PANEL_ID => return false,
            panel => panel.is_some(),
        };
        crate::shell::go_back_from_keyboard(in_side_panel)
    }
    #[cfg(not(feature = "shell-chrome"))]
    {
        let _ = window;
        false
    }
}

/// Whether `webtag_key` is the page shown by a maximized aside slot.
pub(crate) fn webtag_is_maximized_aside(webtag_key: &str) -> bool {
    WEBVIEW_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .is_some_and(|panels| {
            panels.iter().any(|(panel_id, panel)| {
                panel.webtag_key == webtag_key
                    && panel.overlay
                    && lingxia_windows_contract::aside_panel_maximized(panel_id)
            })
        })
}

fn panel_is_overlay(panel_id: &str) -> bool {
    WEBVIEW_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .and_then(|panels| panels.get(panel_id).map(|panel| panel.overlay))
        .unwrap_or(false)
}

fn host_panel_is_maximized(panel_id: &str) -> bool {
    HOST_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .and_then(|panels| panels.get(panel_id).map(|panel| panel.maximized))
        .unwrap_or(false)
}

#[cfg(feature = "shell-chrome")]
fn panel_position_for_id(panel_id: &str) -> WindowsPanelPosition {
    if let Some(position) = panel_position_override(panel_id) {
        return position;
    }
    // A panel the config does not name docks where an aside does by default.
    let edge = lingxia_host_config::app_config()
        .and_then(|config| config.panels.as_ref().cloned())
        .and_then(|panels| panels.items.into_iter().find(|item| item.id == panel_id))
        .map_or(lingxia_host_config::PanelEdge::End, |item| item.edge);
    match edge.position(lxapp::display_right_to_left()) {
        lingxia_host_config::PanelPosition::Left => WindowsPanelPosition::Left,
        lingxia_host_config::PanelPosition::Right => WindowsPanelPosition::Right,
        lingxia_host_config::PanelPosition::Top => WindowsPanelPosition::Top,
        lingxia_host_config::PanelPosition::Bottom => WindowsPanelPosition::Bottom,
    }
}

#[cfg(not(feature = "shell-chrome"))]
fn panel_position_for_id(_panel_id: &str) -> WindowsPanelPosition {
    WindowsPanelPosition::Right
}

#[cfg(feature = "shell-chrome")]
fn panel_position_override(panel_id: &str) -> Option<WindowsPanelPosition> {
    PANEL_POSITION_OVERRIDES
        .get()
        .and_then(|overrides| overrides.lock().ok())
        .and_then(|overrides| overrides.get(panel_id).copied())
}

fn panel_position_is_flush_docked(position: WindowsPanelPosition) -> bool {
    matches!(
        position,
        WindowsPanelPosition::Top | WindowsPanelPosition::Bottom
    )
}

fn mark_panel_visible(panel_id: &str, visible: bool) {
    let panels = VISIBLE_PANELS.get_or_init(|| Mutex::new(HashSet::new()));
    if let Ok(mut panels) = panels.lock() {
        if visible {
            panels.insert(panel_id.to_string());
        } else {
            panels.remove(panel_id);
        }
    }
    if !visible {
        clear_focused_host_panel(panel_id);
    }
}

pub(crate) fn focus_host_panel(panel_id: &str) {
    #[cfg(feature = "shell-chrome")]
    SIDEBAR_PRESSED_LAST.store(false, Ordering::Relaxed);
    let focused = FOCUSED_HOST_PANEL.get_or_init(|| Mutex::new(None));
    if let Ok(mut focused) = focused.lock() {
        *focused = Some(panel_id.to_string());
    }
}

pub(crate) fn focus_active_host_window() {
    let deferred = HOST_LAYOUT_BATCH_DEPTH.with(|depth| {
        if depth.get() == 0 {
            false
        } else {
            HOST_LAYOUT_BATCH_FOCUS_PENDING.with(|pending| pending.set(true));
            true
        }
    });
    if deferred || !comes_forward() {
        return;
    }
    if let Some(hwnd) = active_host_window() {
        focus_host_window(hwnd);
    }
}

#[cfg(all(feature = "shell-chrome", feature = "browser-runtime"))]
pub(crate) fn dismiss_phone_tab_switcher(owner: isize) {
    let owner_hwnd = hwnd_from_handle(owner);
    let Some(expected) = phone_tab_switcher_for_owner(owner_hwnd) else {
        return;
    };
    let _ = post_to_window_thread(
        owner,
        Box::new(move || {
            let owner = hwnd_from_handle(owner);
            if phone_tab_switcher_for_owner(owner) == Some(expected) {
                destroy_phone_tab_switcher(owner);
            }
        }),
    );
}

/// Dismisses a switcher because a non-compact layout was observed, but only
/// if that layout is still current when the owner-thread callback runs. A
/// rapid medium -> compact resize can otherwise let the stale asynchronous
/// dismiss destroy a switcher the user opened after compact won.
#[cfg(all(feature = "shell-chrome", feature = "browser-runtime"))]
pub(crate) fn dismiss_phone_tab_switcher_if_not_compact(owner: isize) {
    let owner_hwnd = hwnd_from_handle(owner);
    let Some(expected) = phone_tab_switcher_for_owner(owner_hwnd) else {
        return;
    };
    let _ = post_to_window_thread(
        owner,
        Box::new(move || {
            let owner = hwnd_from_handle(owner);
            let compact = active_webtag_key_for_window(owner)
                .map(|key| current_window_layout(&key))
                .and_then(|layout| {
                    layout
                        .downcast_ref::<crate::shell::WindowsShellWindowLayout>()
                        .map(|layout| layout.compact_browser_chrome)
                })
                .unwrap_or(false);
            if !compact && phone_tab_switcher_for_owner(owner) == Some(expected) {
                destroy_phone_tab_switcher(owner);
            }
        }),
    );
}

pub fn restore_and_focus_host_window(window: isize) -> bool {
    #[cfg(feature = "runtime")]
    if is_tray_popover(hwnd_from_handle(window)) {
        return crate::tray_icon::popover_app_id().is_some_and(crate::tray_icon::restore_popover);
    }
    // In front now: nothing is left to answer.
    take_act_outside();
    post_to_window_thread(
        window,
        Box::new(move || unsafe {
            let hwnd = hwnd_from_handle(window);
            let show_command = if WindowsAndMessaging::IsIconic(hwnd).as_bool() {
                WindowsAndMessaging::SW_RESTORE
            } else {
                WindowsAndMessaging::SW_SHOW
            };
            let _ = WindowsAndMessaging::ShowWindow(hwnd, show_command);
            bring_to_foreground(hwnd);
        }),
    )
}

/// `SetForegroundWindow` is ignored unless the calling thread owns the
/// foreground, which it never does for a tray click, an update-helper launch,
/// or `lx.control.workspace.open({ app }, { placement })`. Attaching to the foreground thread's input queue
/// makes the call stick. Runs on the window's own UI thread.
unsafe fn bring_to_foreground(hwnd: HWND) {
    unsafe {
        let foreground = WindowsAndMessaging::GetForegroundWindow();
        let fg_thread = WindowsAndMessaging::GetWindowThreadProcessId(foreground, None);
        let this_thread = GetCurrentThreadId();
        let attached = fg_thread != 0
            && fg_thread != this_thread
            && AttachThreadInput(this_thread, fg_thread, true).as_bool();
        if put_in_front(hwnd) == hwnd {
            focus_host_unless_inside(hwnd);
        }
        if attached {
            let _ = AttachThreadInput(this_thread, fg_thread, false);
        }
    }
}

pub fn hide_host_window(window: isize) -> bool {
    // The user's act was to close it.
    take_act_outside();
    post_to_window_thread(
        window,
        Box::new(move || hide_to_tray(hwnd_from_handle(window))),
    )
}

pub fn host_window_is_visible(window: isize) -> bool {
    let hwnd = hwnd_from_handle(window);
    unsafe {
        WindowsAndMessaging::IsWindowVisible(hwnd).as_bool()
            && !WindowsAndMessaging::IsIconic(hwnd).as_bool()
            && !first_window::is_out_of_sight(hwnd)
    }
}

/// Gives the keyboard to the host window's own panels, also when a page's field has it.
pub(crate) fn focus_host_window(hwnd: HWND) {
    let window = hwnd_handle(hwnd);
    let _ = post_to_window_thread(
        window,
        Box::new(move || unsafe {
            let hwnd = hwnd_from_handle(window);
            let _ = WindowsAndMessaging::SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(hwnd));
        }),
    );
}

fn clear_focused_host_panel(panel_id: &str) {
    if let Some(focused) = FOCUSED_HOST_PANEL.get()
        && let Ok(mut focused) = focused.lock()
        && focused.as_deref() == Some(panel_id)
    {
        *focused = None;
    }
}

fn set_native_framed_window(hwnd: HWND, native: bool) {
    let windows = NATIVE_FRAMED_WINDOWS.get_or_init(|| Mutex::new(HashSet::new()));
    if let Ok(mut windows) = windows.lock() {
        if native {
            windows.insert(hwnd_handle(hwnd));
        } else {
            windows.remove(&hwnd_handle(hwnd));
        }
    }
}

fn is_native_framed_window(hwnd: HWND) -> bool {
    NATIVE_FRAMED_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .is_some_and(|windows| windows.contains(&hwnd_handle(hwnd)))
}

fn clear_native_framed_window(hwnd: HWND) {
    if let Some(windows) = NATIVE_FRAMED_WINDOWS.get()
        && let Ok(mut windows) = windows.lock()
    {
        windows.remove(&hwnd_handle(hwnd));
    }
    set_full_chrome_window(hwnd, false);
}

/// A `chrome: 'full'` window stays out of the native-framed set so the custom
/// caption renderer keeps answering its hit tests, but it is still its own
/// top-level presentation — this is what tells the workspace invariant apart
/// from "a duplicate shell host that should be hidden".
fn set_full_chrome_window(hwnd: HWND, full: bool) {
    let windows = FULL_CHROME_WINDOWS.get_or_init(|| Mutex::new(HashSet::new()));
    if let Ok(mut windows) = windows.lock() {
        if full {
            windows.insert(hwnd_handle(hwnd));
        } else {
            windows.remove(&hwnd_handle(hwnd));
        }
    }
}

fn is_full_chrome_window(hwnd: HWND) -> bool {
    FULL_CHROME_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .is_some_and(|windows| windows.contains(&hwnd_handle(hwnd)))
}

/// The shared drag-strip height in this window's physical pixels. The page is
/// told the logical value, so the two only agree once this is scaled.
fn full_chrome_drag_strip_pixels(hwnd: HWND) -> i32 {
    let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) }.max(96) as f64;
    (lingxia_platform::traits::ui::WindowChrome::FULL_DRAG_STRIP_HEIGHT * dpi / 96.0).round() as i32
}

fn apply_native_window_frame(hwnd: HWND) -> StdResult<()> {
    if is_tray_popover(hwnd) {
        apply_tray_popover_frame(hwnd);
        return Ok(());
    }
    apply_window_style(hwnd, WS_OVERLAPPEDWINDOW)?;
    apply_native_window_dressing(hwnd);
    Ok(())
}

fn apply_tray_popover_frame(hwnd: HWND) {
    let style = WINDOW_STYLE(WS_POPUP.0);
    let _ = apply_window_style(hwnd, style);
    #[cfg(feature = "runtime")]
    {
        use windows::Win32::Graphics::Dwm::{
            DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
        };
        let preference = DWMWCP_ROUND;
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &preference as *const _ as *const c_void,
                std::mem::size_of_val(&preference) as u32,
            );
        }
    }
}

/// `chrome: 'full'` — the page runs to the window edge while the system keeps
/// minimize, maximize, restore, and resize.
///
/// Same bits as a resizable shell window (`WS_POPUP`, no `WS_CAPTION`). The
/// window is *not* registered as native-framed, which is what lets the custom
/// chrome renderer answer `HTMAXBUTTON` from `WM_NCHITTEST` — that answer is
/// what keeps Windows 11 snap layouts on a caption we draw ourselves.
///
/// Do not add `WS_SIZEBOX`. The shell already documents why: DWM then owns an
/// 8px strip inside every edge, and `apply_window_style` would have to send
/// `SWP_FRAMECHANGED` after WebView2 has attached. That rebuilds the DComp
/// tree from a non-UI thread while custom `WM_NCCALCSIZE` runs, and the UI
/// thread never answers again — `openPage` hangs, the window stays
/// `about:blank`, later evals wedge.
///
/// `device_framed` is threaded through for the same reason: the HWND was born
/// with `shell_window_style(window_is_device_framed(hwnd))`, and any bit that
/// disagrees with it here is a restyle after attach.
fn full_chrome_window_style(device_framed: bool) -> WINDOW_STYLE {
    shell_window_style(device_framed)
}

fn apply_full_chrome_window_frame(hwnd: HWND) -> StdResult<()> {
    if is_tray_popover(hwnd) {
        apply_tray_popover_frame(hwnd);
        return Ok(());
    }
    apply_window_style(
        hwnd,
        full_chrome_window_style(window_is_device_framed(hwnd)),
    )?;
    apply_native_window_dressing(hwnd);
    Ok(())
}

#[cfg(feature = "shell-chrome")]
fn apply_native_window_dressing(hwnd: HWND) {
    sidebar_material::reset_dock(hwnd);
    use windows::Win32::Graphics::Dwm::{
        DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
    };

    let (background, foreground, dark) = crate::shell::windows_shell_frame_colors();
    let background = rgb_to_colorref(background).0;
    let foreground = rgb_to_colorref(foreground).0;
    let dark = u32::from(dark);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            &background as *const _ as *const c_void,
            std::mem::size_of_val(&background) as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TEXT_COLOR,
            &foreground as *const _ as *const c_void,
            std::mem::size_of_val(&foreground) as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as *const c_void,
            std::mem::size_of_val(&dark) as u32,
        );
    }
}

/// Without a shell the caption keeps the system's own colours, in the product's scheme.
#[cfg(all(feature = "components", not(feature = "shell-chrome")))]
fn apply_native_window_dressing(hwnd: HWND) {
    use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};

    let dark = u32::from(lxapp::host_appearance_dark());
    // SAFETY: the attribute is one BOOL, read during the call.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as *const c_void,
            std::mem::size_of_val(&dark) as u32,
        );
    }
}

#[cfg(not(feature = "components"))]
fn apply_native_window_dressing(_hwnd: HWND) {}

/// True when `hwnd` presents a fixed-size simulated device frame. Such a window
/// must never get a resize border or maximize box — dragging it would break the
/// device's fixed bezel/screen/tab-bar layout (the screen scales but the bezel
/// and corner overlays do not).
fn window_is_device_framed(hwnd: HWND) -> bool {
    #[cfg(feature = "device-frame")]
    {
        crate::device_frame::window_has_device_frame(hwnd_handle(hwnd))
    }
    #[cfg(not(feature = "device-frame"))]
    {
        let _ = hwnd;
        false
    }
}

fn device_framed_host_window() -> Option<HWND> {
    #[cfg(feature = "device-frame")]
    {
        crate::device_frame::framed_content_windows()
            .into_iter()
            .map(hwnd_from_handle)
            .filter(|hwnd| is_live_host_window(*hwnd))
            .min_by_key(|hwnd| (!is_window_visible(*hwnd), is_minimized(*hwnd)))
    }
    #[cfg(not(feature = "device-frame"))]
    {
        None
    }
}

/// Prefer a visible simulator silhouette. An unframed duplicate host (a
/// parked page parent, a relaunch native window) must not win over it —
/// presenting there escapes the device frame and leaves the toolbar on a
/// phone while the page stays desktop-sized.
fn preferred_workspace_host() -> Option<HWND> {
    let framed = device_framed_host_window();
    // Prefer every live framed host before considering unframed workspaces.
    // A retired first candidate must not suppress a later reusable host.
    framed
        .filter(|hwnd| is_window_visible(*hwnd) && !is_minimized(*hwnd))
        .or(framed)
        .or_else(|| the_workspace_or(active_host_window()))
}

fn apply_shell_window_frame(hwnd: HWND) -> StdResult<()> {
    if chrome_renderer_for(hwnd).is_none() {
        return Ok(());
    }
    // A device frame owns a fixed-size borderless silhouette: drop WS_SIZEBOX
    // and WS_MAXIMIZEBOX so it cannot be drag-resized or maximized. Otherwise a
    // normal shell window stays resizable.
    let device_framed = window_is_device_framed(hwnd);
    let style = shell_window_style(device_framed);
    apply_window_style(hwnd, style)?;
    if !device_framed {
        apply_shell_window_dressing(hwnd);
    }
    Ok(())
}

fn shell_window_style(device_framed: bool) -> WINDOW_STYLE {
    WINDOW_STYLE(if device_framed {
        WS_POPUP.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0
    } else {
        // WS_SIZEBOX reserves an 8px DWM-owned strip inside every edge even
        // after WM_NCCALCSIZE makes the client full-window. Edge resize and
        // snap are handled by the custom hit-test/drag path instead.
        WS_POPUP.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0
    })
}

fn prepare_shell_window_for_presentation(hwnd: HWND) -> StdResult<()> {
    if is_tray_popover(hwnd) {
        return Ok(());
    }
    set_native_framed_window(hwnd, false);
    apply_shell_window_frame(hwnd)
}

/// Last main shell host selected by a presentation. Unlike a page-derived
/// lookup this remains valid after WM_CLOSE hides the window, so tray activate
/// can restore the exact HWND the user closed.
pub(crate) fn primary_host_window_handle() -> Option<isize> {
    primary_host_window_except(None).map(hwnd_handle)
}

/// Ask DWM to round the outer window without extending its non-client frame
/// into the client. Extending even one pixel recreates the unpaintable system
/// strip this custom shell deliberately removes.
fn apply_shell_window_dressing(hwnd: HWND) {
    use windows::Win32::Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
        DwmSetWindowAttribute,
    };

    unsafe {
        let preference = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &preference as *const _ as *const c_void,
            std::mem::size_of_val(&preference) as u32,
        );
        // Win11 otherwise paints a light/dark activation-dependent stroke
        // around WS_SIZEBOX windows. With custom client chrome that becomes
        // the unwanted white/gray band around all four app edges.
        let border_color = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border_color as *const _ as *const c_void,
            std::mem::size_of_val(&border_color) as u32,
        );
    }
}

fn apply_window_style(hwnd: HWND, style: WINDOW_STYLE) -> StdResult<()> {
    unsafe {
        // Idempotence matters: SWP_FRAMECHANGED makes DWM rebuild the
        // window's composition tree, which drops the child surfaces'
        // DirectComposition content for a frame — a re-present with an
        // unchanged style (clicking the already-active tab) would flash
        // every webview to garbage for that frame. Runtime state bits stay
        // out of the rewrite: clearing WS_MAXIMIZE/WS_MINIMIZE would corrupt
        // maximize/restore and defeat this check on a maximized window.
        let current = WindowsAndMessaging::GetWindowLongPtrW(hwnd, WindowsAndMessaging::GWL_STYLE);
        let preserved = current
            & (WindowsAndMessaging::WS_VISIBLE.0
                | WindowsAndMessaging::WS_MAXIMIZE.0
                | WindowsAndMessaging::WS_MINIMIZE.0) as isize;
        let wanted = style.0 as isize | preserved;
        if current == wanted {
            return Ok(());
        }
        let _ =
            WindowsAndMessaging::SetWindowLongPtrW(hwnd, WindowsAndMessaging::GWL_STYLE, wanted);
        WindowsAndMessaging::SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            WindowsAndMessaging::SWP_NOMOVE
                | WindowsAndMessaging::SWP_NOSIZE
                | WindowsAndMessaging::SWP_NOZORDER
                | WindowsAndMessaging::SWP_NOACTIVATE
                | WindowsAndMessaging::SWP_FRAMECHANGED,
        )
        .map_err(|err| WebViewError::WebView(format!("SetWindowPos failed: {err}")))?;
    }
    Ok(())
}

/// Extend custom shell chrome through the whole top-level window. The custom
/// hit test and drag path own every resize edge, so no native frame is needed.
fn custom_shell_nc_calc_size(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    chrome_renderer_for(hwnd)?;
    if lparam.0 == 0 {
        return Some(LRESULT(0));
    }

    // A maximized WS_SIZEBOX window extends beyond the monitor bounds by its
    // resize frame. Once the non-client frame is removed, clamp the client to
    // the work area so the custom caption and edge pixels remain reachable.
    if unsafe { WindowsAndMessaging::IsZoomed(hwnd).as_bool() } {
        let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info).as_bool() } {
            if wparam.0 != 0 {
                let params = lparam.0 as *mut WindowsAndMessaging::NCCALCSIZE_PARAMS;
                if !params.is_null() {
                    unsafe { (*params).rgrc[0] = info.rcWork };
                }
            } else {
                let rect = lparam.0 as *mut RECT;
                if !rect.is_null() {
                    unsafe { *rect = info.rcWork };
                }
            }
        }
    }
    Some(LRESULT(0))
}

/// Bounds maximized custom-shell windows to the target monitor's work area and
/// allows multi-monitor expansion past the primary display's size.
fn custom_shell_minmax_info(
    mmi: &mut WindowsAndMessaging::MINMAXINFO,
    monitor: RECT,
    work: RECT,
    dpi: u32,
    enforce_min_track: bool,
) {
    let work_width = (work.right - work.left).max(1);
    let work_height = (work.bottom - work.top).max(1);
    mmi.ptMaxPosition.x = work.left - monitor.left;
    mmi.ptMaxPosition.y = work.top - monitor.top;
    mmi.ptMaxSize.x = work_width;
    mmi.ptMaxSize.y = work_height;
    mmi.ptMaxTrackSize.x = mmi.ptMaxTrackSize.x.max(work_width);
    mmi.ptMaxTrackSize.y = mmi.ptMaxTrackSize.y.max(work_height);
    if enforce_min_track {
        let dpi = dpi.max(96) as i32;
        let min_width = (MAIN_WINDOW_MIN_WIDTH * dpi / 96).min(work_width);
        let min_height = (MAIN_WINDOW_MIN_HEIGHT * dpi / 96).min(work_height);
        mmi.ptMinTrackSize.x = mmi.ptMinTrackSize.x.max(min_width);
        mmi.ptMinTrackSize.y = mmi.ptMinTrackSize.y.max(min_height);
    }
}

fn apply_custom_shell_minmax_info(hwnd: HWND, lparam: LPARAM) {
    let mmi = lparam.0 as *mut WindowsAndMessaging::MINMAXINFO;
    if mmi.is_null() {
        return;
    }
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let Some(info) = monitor_info(monitor) else {
        return;
    };
    let enforce_min_track =
        is_top_level_window(hwnd) && !window_is_device_framed(hwnd) && !is_tray_popover(hwnd);
    unsafe {
        custom_shell_minmax_info(
            &mut *mmi,
            info.rcMonitor,
            info.rcWork,
            monitor_dpi(monitor),
            enforce_min_track,
        );
    }
}

fn handle_display_change(hwnd: HWND) {
    if is_top_level_window(hwnd)
        && !is_native_framed_window(hwnd)
        && !window_is_device_framed(hwnd)
        && !is_tray_popover(hwnd)
        && is_window_visible(hwnd)
        && !is_minimized(hwnd)
    {
        let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        if let Some(info) = monitor_info(monitor) {
            let work = info.rcWork;
            if unsafe { WindowsAndMessaging::IsZoomed(hwnd).as_bool() } {
                let _ = unsafe {
                    WindowsAndMessaging::SetWindowPos(
                        hwnd,
                        None,
                        work.left,
                        work.top,
                        (work.right - work.left).max(1),
                        (work.bottom - work.top).max(1),
                        WindowsAndMessaging::SWP_NOZORDER
                            | WindowsAndMessaging::SWP_NOACTIVATE
                            | WindowsAndMessaging::SWP_FRAMECHANGED,
                    )
                };
            } else {
                let mut rect = RECT::default();
                if unsafe { WindowsAndMessaging::GetWindowRect(hwnd, &mut rect) }.is_ok()
                    && unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) }.is_invalid()
                {
                    let fitted = fit_rect_to_work_area(rect, work, monitor_dpi(monitor));
                    let _ = unsafe {
                        WindowsAndMessaging::SetWindowPos(
                            hwnd,
                            None,
                            fitted.left,
                            fitted.top,
                            fitted.right - fitted.left,
                            fitted.bottom - fitted.top,
                            WindowsAndMessaging::SWP_NOZORDER | WindowsAndMessaging::SWP_NOACTIVATE,
                        )
                    };
                }
            }
        }
    }
    #[cfg(feature = "shell-chrome")]
    report_shell_surface_width(hwnd);
    sync_window_layout(hwnd);
    invalidate_window(hwnd);
}

fn chrome_interaction(hwnd: HWND) -> ChromeInteraction {
    CHROME_INTERACTIONS
        .get()
        .and_then(|state| state.lock().ok())
        .and_then(|state| state.get(&hwnd_handle(hwnd)).copied())
        .unwrap_or_default()
}

fn update_chrome_interaction(hwnd: HWND, update: impl FnOnce(&mut ChromeInteraction)) {
    let state = CHROME_INTERACTIONS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut state) = state.lock() {
        update(state.entry(hwnd_handle(hwnd)).or_default());
    }
}

fn clear_chrome_interaction(hwnd: HWND) {
    if let Some(state) = CHROME_INTERACTIONS.get()
        && let Ok(mut state) = state.lock()
    {
        state.remove(&hwnd_handle(hwnd));
    }
}

fn chrome_state_for_window(hwnd: HWND) -> Option<WindowsChromeState> {
    let webtag_key = active_webtag_key_for_window(hwnd)?;
    let mut client = RECT::default();
    unsafe {
        let _ = WindowsAndMessaging::GetClientRect(hwnd, &mut client);
    }
    let interaction = chrome_interaction(hwnd);
    Some(WindowsChromeState {
        hwnd,
        client,
        layout: current_window_layout(&webtag_key),
        attached: attached_state_for_window(hwnd, &webtag_key, client),
        frame_button_hover: interaction.frame_button_hover,
        frame_button_pressed: interaction.frame_button_pressed,
        cursor: interaction.cursor,
    })
}

fn chrome_hit_for_window(hwnd: HWND, point: (i32, i32)) -> Option<WindowsChromeHit> {
    let renderer = chrome_renderer_for(hwnd)?;
    renderer.hit_test(&chrome_state_for_window(hwnd)?, point)
}

fn invalidate_window(hwnd: HWND) {
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(hwnd), None, false);
    }
}

/// Repaints exposed host pixels synchronously. WebView2 composition can keep
/// presenting an outgoing controller until `SetIsVisible(false)` completes;
/// a queued invalidation alone then leaves its last white frame in the newly
/// uncovered shell gutter until some unrelated desktop damage occurs.
fn repaint_window_now(hwnd: HWND) {
    invalidate_window(hwnd);
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::UpdateWindow(hwnd);
    }
}

/// Clears element hover state (cursor + hover rect) and repaints the rect
/// that was lit, e.g. when the cursor moves onto a resize handle.
fn clear_chrome_hover(hwnd: HWND) {
    let interaction = chrome_interaction(hwnd);
    if interaction.cursor.is_none() && interaction.hover_rect.is_none() {
        return;
    }
    update_chrome_interaction(hwnd, |state| {
        state.cursor = None;
        state.hover_rect = None;
    });
    if let Some(rect) = interaction.hover_rect {
        invalidate_rect_if_non_empty(hwnd, rect);
    }
}

fn sync_chrome_hover(
    hwnd: HWND,
    point: (i32, i32),
    hover_rect: Option<RECT>,
    from_host: bool,
) -> bool {
    let previous = chrome_interaction(hwnd);
    update_chrome_interaction(hwnd, |state| {
        state.cursor = Some(point);
        state.hover_rect = hover_rect;
    });
    if previous.hover_rect != hover_rect {
        for rect in [previous.hover_rect, hover_rect].into_iter().flatten() {
            invalidate_rect_if_non_empty(hwnd, rect);
        }
    }
    if from_host && hover_rect.is_some() {
        let mut track = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        unsafe {
            let _ = TrackMouseEvent(&mut track);
        }
    }
    previous.hover_rect != hover_rect
}

/// The lowest edge of the frame buttons the shell draws, in client pixels; `None` for a
/// window without drawn chrome.
fn frame_buttons_bottom(hwnd: HWND) -> Option<i32> {
    let renderer = chrome_renderer_for(hwnd)?;
    let state = chrome_state_for_window(hwnd)?;
    [
        WindowsFrameButton::Minimize,
        WindowsFrameButton::Maximize,
        WindowsFrameButton::Close,
    ]
    .into_iter()
    .filter_map(|button| renderer.frame_button_rect(&state, button))
    .map(|rect| rect.bottom)
    .max()
}

/// Invalidates only the caption-button rects; frame-button hover/press
/// feedback must not repaint the rest of the chrome.
fn invalidate_frame_buttons(hwnd: HWND) {
    let rects = chrome_renderer_for(hwnd)
        .and_then(|renderer| {
            let state = chrome_state_for_window(hwnd)?;
            Some(
                [
                    WindowsFrameButton::Minimize,
                    WindowsFrameButton::Maximize,
                    WindowsFrameButton::Close,
                ]
                .into_iter()
                .filter_map(|button| renderer.frame_button_rect(&state, button))
                .collect::<Vec<_>>(),
            )
        })
        .unwrap_or_default();
    if rects.is_empty() {
        invalidate_window(hwnd);
        return;
    }
    for rect in rects {
        invalidate_rect_if_non_empty(hwnd, rect);
    }
}

fn invalidate_window_chrome(hwnd: HWND) {
    #[cfg(feature = "shell-chrome")]
    sidebar_peek::sync(hwnd);
    let Some(renderer) = chrome_renderer_for(hwnd) else {
        invalidate_window(hwnd);
        return;
    };
    let Some(webtag_key) = active_webtag_key_for_window(hwnd) else {
        invalidate_window(hwnd);
        return;
    };

    let mut client = RECT::default();
    unsafe {
        if WindowsAndMessaging::GetClientRect(hwnd, &mut client).is_err() {
            invalidate_window(hwnd);
            return;
        }
    }

    let layout = current_window_layout(&webtag_key);
    let attached = attached_layout_for_window(hwnd, &webtag_key, client);
    if invalidate_precise_shell_chrome(hwnd, client, &layout, attached.as_ref()) {
        return;
    }

    let content = attached
        .as_ref()
        .map(|attached| attached.main)
        .unwrap_or_else(|| renderer.content_rect(client, &layout));

    invalidate_rect_if_non_empty(
        hwnd,
        RECT {
            left: client.left,
            top: client.top,
            right: client.right,
            bottom: content.top,
        },
    );
    invalidate_rect_if_non_empty(
        hwnd,
        RECT {
            left: client.left,
            top: content.top,
            right: content.left,
            bottom: content.bottom,
        },
    );
    invalidate_rect_if_non_empty(
        hwnd,
        RECT {
            left: content.right,
            top: content.top,
            right: client.right,
            bottom: content.bottom,
        },
    );
    invalidate_rect_if_non_empty(
        hwnd,
        RECT {
            left: client.left,
            top: content.bottom,
            right: client.right,
            bottom: client.bottom,
        },
    );

    if let Some(attached) = attached {
        for panel in attached.panels {
            if host_panel_content(&panel.panel_id).is_some() {
                invalidate_rect_if_non_empty(hwnd, panel.rect);
            }
        }
    }
}

#[cfg(feature = "shell-chrome")]
fn invalidate_precise_shell_chrome(
    hwnd: HWND,
    client: RECT,
    layout: &WindowsWindowLayout,
    attached: Option<&WindowsChromeAttachedLayout>,
) -> bool {
    let hwnd_key = hwnd_handle(hwnd);
    let snapshots = HOST_CHROME_SNAPSHOTS.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut snapshots) = snapshots.lock() else {
        return false;
    };
    let snapshot = HostChromeSnapshot {
        layout: layout.clone(),
        attached: attached.cloned(),
    };
    let Some(previous) = snapshots.insert(hwnd_key, snapshot) else {
        return false;
    };
    let attached_dirty = attached_chrome_dirty_rects(previous.attached.as_ref(), attached);
    for rect in attached_dirty {
        invalidate_rect_if_non_empty(hwnd, rect);
    }
    // The lxapp navbar belongs to the main region and therefore tracks both
    // axes when a panel opens, closes, or resizes.
    // `shell_chrome_dirty_rects` diffs only the lxapp layout (unchanged on those
    // events), so repaint the top strip here when the *main rect* changes.
    // Gating on the main rect (not on full attached equality) is deliberate: a
    // live aside's frequent re-syncs leave the main width unchanged, so the top
    // strip is not repainted on every tick - which would flicker the navbar,
    // sidebar header, and address bar.
    let previous_main = previous
        .attached
        .as_ref()
        .map(|attached| attached.main_region);
    let current_main = attached.map(|attached| attached.main_region);
    if previous_main != current_main {
        invalidate_rect_if_non_empty(
            hwnd,
            RECT {
                left: client.left,
                top: client.top,
                right: client.right,
                bottom: (client.top + crate::shell::shell_top_bar_height()).min(client.bottom),
            },
        );
    }
    let Some(dirty) = crate::shell::shell_chrome_dirty_rects(client, &previous.layout, layout)
    else {
        return false;
    };
    for rect in dirty {
        invalidate_rect_if_non_empty(hwnd, rect);
    }
    true
}

#[cfg(not(feature = "shell-chrome"))]
fn invalidate_precise_shell_chrome(
    _hwnd: HWND,
    _client: RECT,
    _layout: &WindowsWindowLayout,
    _attached: Option<&WindowsChromeAttachedLayout>,
) -> bool {
    false
}

#[cfg(feature = "shell-chrome")]
fn attached_chrome_dirty_rects(
    previous: Option<&WindowsChromeAttachedLayout>,
    current: Option<&WindowsChromeAttachedLayout>,
) -> Vec<RECT> {
    if previous == current {
        return Vec::new();
    }

    let mut dirty = Vec::new();
    if let Some(previous) = previous {
        push_attached_layout_dirty_rects(&mut dirty, previous);
    }
    if let Some(current) = current {
        push_attached_layout_dirty_rects(&mut dirty, current);
    }
    dirty
}

#[cfg(feature = "shell-chrome")]
fn push_attached_layout_dirty_rects(dirty: &mut Vec<RECT>, attached: &WindowsChromeAttachedLayout) {
    push_unique_dirty_rect(dirty, attached.main_region);
    for panel in &attached.panels {
        push_unique_dirty_rect(dirty, panel.rect);
        // A tab switch changes only the toolbar row; redraw it even when the
        // panel rect itself is unchanged.
        if let Some(header) = panel.header_rect {
            push_unique_dirty_rect(dirty, header);
        }
        if let Some(handle) = panel.resize_handle {
            push_unique_dirty_rect(dirty, handle);
        }
    }
}

#[cfg(feature = "shell-chrome")]
fn push_unique_dirty_rect(dirty: &mut Vec<RECT>, rect: RECT) {
    let rect = normalize_rect(RECT {
        left: rect.left.saturating_sub(2),
        top: rect.top.saturating_sub(2),
        right: rect.right.saturating_add(2),
        bottom: rect.bottom.saturating_add(2),
    });
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return;
    }
    if !dirty.contains(&rect) {
        dirty.push(rect);
    }
}

fn invalidate_rect_if_non_empty(hwnd: HWND, rect: RECT) {
    let rect = normalize_rect(rect);
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return;
    }
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(hwnd), Some(&rect), false);
    }
}

fn invalidate_active_host_panel(panel_id: &str) -> bool {
    let Some(hwnd) = active_host_window() else {
        return false;
    };
    let Some(webtag_key) = active_webtag_key_for_window(hwnd) else {
        return false;
    };
    let mut client = RECT::default();
    unsafe {
        let _ = WindowsAndMessaging::GetClientRect(hwnd, &mut client);
    }
    let rect = attached_layout_for_window(hwnd, &webtag_key, client).and_then(|attached| {
        attached
            .panels
            .into_iter()
            .find(|panel| panel.panel_id == panel_id)
            .map(|panel| panel.rect)
    });
    let Some(rect) = rect else {
        invalidate_window(hwnd);
        return true;
    };
    unsafe {
        windows::Win32::Graphics::Gdi::InvalidateRect(Some(hwnd), Some(&rect), false).as_bool()
    }
}

fn lparam_client_point(lparam: LPARAM) -> (i32, i32) {
    let value = lparam.0 as u32;
    let x = (value & 0xffff) as i16 as i32;
    let y = ((value >> 16) & 0xffff) as i16 as i32;
    (x, y)
}

fn lparam_screen_point(lparam: LPARAM) -> POINT {
    let value = lparam.0 as u32;
    POINT {
        x: (value & 0xffff) as i16 as i32,
        y: ((value >> 16) & 0xffff) as i16 as i32,
    }
}

fn context_menu_client_point(hwnd: HWND, lparam: LPARAM) -> Option<(i32, i32)> {
    let mut point = if lparam.0 == -1 {
        let mut cursor = POINT::default();
        unsafe { WindowsAndMessaging::GetCursorPos(&mut cursor).ok()? };
        cursor
    } else {
        lparam_screen_point(lparam)
    };
    unsafe {
        ScreenToClient(hwnd, &mut point)
            .as_bool()
            .then_some((point.x, point.y))
    }
}

fn hit_test_window(hwnd: HWND, lparam: LPARAM) -> LRESULT {
    let mut point = lparam_screen_point(lparam);
    unsafe {
        let _ = ScreenToClient(hwnd, &mut point);
    }
    let point_tuple = (point.x, point.y);
    if let Some(hit) = resize_hit_test(hwnd, point_tuple) {
        return hit;
    }

    // A `chrome: 'full'` page window has no shell layout, so the renderer below
    // answers nothing for it and the whole client area would read HTCLIENT —
    // an undraggable window. The runtime already reserves this strip and
    // publishes its height to the page as `topInset`; own the drag here.
    if is_full_chrome_window(hwnd) && point.y < full_chrome_drag_strip_pixels(hwnd) {
        return LRESULT(WindowsAndMessaging::HTCAPTION as isize);
    }

    match chrome_hit_for_window(hwnd, point_tuple) {
        // Windows 11 discovers custom-titlebar snap layouts through
        // HTMAXBUTTON. The other caption buttons stay client-owned because
        // the shell paints and invokes them itself.
        Some(WindowsChromeHit::FrameButton(button)) => frame_button_non_client_hit(button)
            .map(LRESULT)
            .unwrap_or(LRESULT(WindowsAndMessaging::HTCLIENT as isize)),
        Some(WindowsChromeHit::Caption) => LRESULT(WindowsAndMessaging::HTCAPTION as isize),
        Some(_) => LRESULT(WindowsAndMessaging::HTCLIENT as isize),
        None => LRESULT(WindowsAndMessaging::HTCLIENT as isize),
    }
}

fn resize_hit_test(hwnd: HWND, point: (i32, i32)) -> Option<LRESULT> {
    if unsafe { WindowsAndMessaging::IsZoomed(hwnd).as_bool() } {
        return None;
    }
    // A collapsed aside's handle sits flush with the window edge, inside the
    // resize border: a click there restores the panel, not a resize.
    #[cfg(feature = "shell-chrome")]
    if chrome_state_for_window(hwnd)
        .is_some_and(|state| crate::shell::collapsed_aside_handle_hit(&state, point))
    {
        return None;
    }
    let mut client = RECT::default();
    unsafe {
        if WindowsAndMessaging::GetClientRect(hwnd, &mut client).is_err() {
            return None;
        }
    }
    let left = point.0 < client.left + resize_border();
    let right = point.0 >= client.right - resize_border();
    let top = point.1 < client.top + resize_border();
    let bottom = point.1 >= client.bottom - resize_border();
    match (left, right, top, bottom) {
        (true, _, true, _) => Some(LRESULT(WindowsAndMessaging::HTTOPLEFT as isize)),
        (_, true, true, _) => Some(LRESULT(WindowsAndMessaging::HTTOPRIGHT as isize)),
        (true, _, _, true) => Some(LRESULT(WindowsAndMessaging::HTBOTTOMLEFT as isize)),
        (_, true, _, true) => Some(LRESULT(WindowsAndMessaging::HTBOTTOMRIGHT as isize)),
        (true, _, _, _) => Some(LRESULT(WindowsAndMessaging::HTLEFT as isize)),
        (_, true, _, _) => Some(LRESULT(WindowsAndMessaging::HTRIGHT as isize)),
        (_, _, true, _) => Some(LRESULT(WindowsAndMessaging::HTTOP as isize)),
        (_, _, _, true) => Some(LRESULT(WindowsAndMessaging::HTBOTTOM as isize)),
        _ => None,
    }
}

fn window_resize_edge(hit: usize) -> Option<WindowResizeEdge> {
    match hit as u32 {
        WindowsAndMessaging::HTLEFT => Some(WindowResizeEdge::Left),
        WindowsAndMessaging::HTRIGHT => Some(WindowResizeEdge::Right),
        WindowsAndMessaging::HTTOP => Some(WindowResizeEdge::Top),
        WindowsAndMessaging::HTBOTTOM => Some(WindowResizeEdge::Bottom),
        WindowsAndMessaging::HTTOPLEFT => Some(WindowResizeEdge::TopLeft),
        WindowsAndMessaging::HTTOPRIGHT => Some(WindowResizeEdge::TopRight),
        WindowsAndMessaging::HTBOTTOMLEFT => Some(WindowResizeEdge::BottomLeft),
        WindowsAndMessaging::HTBOTTOMRIGHT => Some(WindowResizeEdge::BottomRight),
        _ => None,
    }
}

/// `WS_SIZEBOX` gives Windows native resize/snap behavior but also reserves an
/// unpaintable, system-colored frame inside every edge of this custom client
/// window. Keep the HWND frame-free and run the same edge gesture from our
/// existing `WM_NCHITTEST` results.
fn begin_window_resize_drag(hwnd: HWND, hit: usize) -> bool {
    let Some(edge) = window_resize_edge(hit) else {
        return false;
    };
    if unsafe { WindowsAndMessaging::IsZoomed(hwnd).as_bool() } {
        return false;
    }
    let mut cursor = POINT::default();
    let mut window = RECT::default();
    unsafe {
        if WindowsAndMessaging::GetCursorPos(&mut cursor).is_err()
            || WindowsAndMessaging::GetWindowRect(hwnd, &mut window).is_err()
        {
            return false;
        }
        let _ = SetCapture(hwnd);
    }
    if let Ok(mut drags) = WINDOW_RESIZE_DRAGS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        drags.insert(
            hwnd_handle(hwnd),
            WindowResizeDrag {
                edge,
                cursor,
                window,
            },
        );
        true
    } else {
        unsafe {
            let _ = ReleaseCapture();
        }
        false
    }
}

fn window_resize_drag(hwnd: HWND) -> Option<WindowResizeDrag> {
    WINDOW_RESIZE_DRAGS
        .get()
        .and_then(|drags| drags.lock().ok())
        .and_then(|drags| drags.get(&hwnd_handle(hwnd)).copied())
}

fn update_window_resize_drag(hwnd: HWND) -> bool {
    let Some(drag) = window_resize_drag(hwnd) else {
        return false;
    };
    let mut cursor = POINT::default();
    if unsafe { WindowsAndMessaging::GetCursorPos(&mut cursor).is_err() } {
        return true;
    }
    let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) }.max(96) as i32;
    let rect = resized_window_rect(drag, cursor, dpi);
    unsafe {
        let _ = WindowsAndMessaging::SetWindowPos(
            hwnd,
            None,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            WindowsAndMessaging::SWP_NOACTIVATE | WindowsAndMessaging::SWP_NOZORDER,
        );
    }
    true
}

fn resized_window_rect(drag: WindowResizeDrag, cursor: POINT, dpi: i32) -> RECT {
    let dx = cursor.x - drag.cursor.x;
    let dy = cursor.y - drag.cursor.y;
    let mut rect = drag.window;
    let moves_left = matches!(
        drag.edge,
        WindowResizeEdge::Left | WindowResizeEdge::TopLeft | WindowResizeEdge::BottomLeft
    );
    let moves_right = matches!(
        drag.edge,
        WindowResizeEdge::Right | WindowResizeEdge::TopRight | WindowResizeEdge::BottomRight
    );
    let moves_top = matches!(
        drag.edge,
        WindowResizeEdge::Top | WindowResizeEdge::TopLeft | WindowResizeEdge::TopRight
    );
    let moves_bottom = matches!(
        drag.edge,
        WindowResizeEdge::Bottom | WindowResizeEdge::BottomLeft | WindowResizeEdge::BottomRight
    );
    if moves_left {
        rect.left += dx;
    }
    if moves_right {
        rect.right += dx;
    }
    if moves_top {
        rect.top += dy;
    }
    if moves_bottom {
        rect.bottom += dy;
    }

    let dpi = dpi.max(96);
    let min_width = MAIN_WINDOW_MIN_WIDTH * dpi / 96;
    let min_height = MAIN_WINDOW_MIN_HEIGHT * dpi / 96;
    if rect.right - rect.left < min_width {
        if moves_left {
            rect.left = rect.right - min_width;
        } else {
            rect.right = rect.left + min_width;
        }
    }
    if rect.bottom - rect.top < min_height {
        if moves_top {
            rect.top = rect.bottom - min_height;
        } else {
            rect.bottom = rect.top + min_height;
        }
    }

    rect
}

fn end_window_resize_drag(hwnd: HWND, release_capture: bool) -> bool {
    let removed = WINDOW_RESIZE_DRAGS
        .get()
        .and_then(|drags| drags.lock().ok())
        .and_then(|mut drags| drags.remove(&hwnd_handle(hwnd)))
        .is_some();
    if removed && release_capture {
        unsafe {
            let _ = ReleaseCapture();
        }
    }
    if removed {
        persist_primary_window_frame(hwnd);
    }
    removed
}

fn monitor_edge_is_outer(probe: POINT, work_edge: i32, monitor_edge: i32) -> bool {
    if work_edge != monitor_edge {
        return true;
    }
    unsafe { MonitorFromPoint(probe, MONITOR_DEFAULTTONULL) }.is_invalid()
}

fn snap_window_after_caption_drag(hwnd: HWND) {
    if unsafe { WindowsAndMessaging::IsZoomed(hwnd).as_bool() } {
        return;
    }
    let mut cursor = POINT::default();
    if unsafe { WindowsAndMessaging::GetCursorPos(&mut cursor).is_err() } {
        return;
    }
    let monitor = unsafe { MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST) };
    let Some(info) = monitor_info(monitor) else {
        return;
    };
    let work = info.rcWork;
    let mon = info.rcMonitor;
    let threshold = 2;
    unsafe {
        if cursor.y <= work.top + threshold
            && monitor_edge_is_outer(
                POINT {
                    x: cursor.x,
                    y: mon.top - 1,
                },
                work.top,
                mon.top,
            )
        {
            let _ = WindowsAndMessaging::ShowWindow(hwnd, WindowsAndMessaging::SW_MAXIMIZE);
        } else if cursor.x <= work.left + threshold
            && monitor_edge_is_outer(
                POINT {
                    x: mon.left - 1,
                    y: cursor.y,
                },
                work.left,
                mon.left,
            )
        {
            let _ = WindowsAndMessaging::SetWindowPos(
                hwnd,
                None,
                work.left,
                work.top,
                (work.right - work.left) / 2,
                work.bottom - work.top,
                WindowsAndMessaging::SWP_NOACTIVATE | WindowsAndMessaging::SWP_NOZORDER,
            );
        } else if cursor.x >= work.right - threshold
            && monitor_edge_is_outer(
                POINT {
                    x: mon.right,
                    y: cursor.y,
                },
                work.right,
                mon.right,
            )
        {
            let width = (work.right - work.left) / 2;
            let _ = WindowsAndMessaging::SetWindowPos(
                hwnd,
                None,
                work.right - width,
                work.top,
                width,
                work.bottom - work.top,
                WindowsAndMessaging::SWP_NOACTIVATE | WindowsAndMessaging::SWP_NOZORDER,
            );
        }
    }
}

fn screen_point_for_client(hwnd: HWND, point: (i32, i32)) -> POINT {
    let mut screen = POINT {
        x: point.0,
        y: point.1,
    };
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut screen);
    }
    screen
}

fn invoke_chrome_command(
    webtag_key: &str,
    hwnd: HWND,
    point: (i32, i32),
    mut command: WindowsChromeCommand,
) {
    if command.include_screen_position {
        let screen = screen_point_for_client(hwnd, point);
        let mut payload = match command.payload {
            serde_json::Value::Object(map) => map,
            _ => serde_json::Map::new(),
        };
        payload.insert("screen_x".to_string(), serde_json::json!(screen.x));
        payload.insert("screen_y".to_string(), serde_json::json!(screen.y));
        payload.insert(
            "source_window".to_string(),
            serde_json::json!(hwnd_handle(hwnd)),
        );
        command.payload = serde_json::Value::Object(payload);
    }
    if let Some(handler) = webview_chrome_event_handler(webtag_key) {
        // Chrome state and HWND ownership meet here. Queue the whole command
        // onto the parent window's existing message loop: a fresh thread per
        // click both violates Win32 affinity and lets adjacent clicks race.
        if !post_to_window_thread(hwnd_handle(hwnd), Box::new(move || handler(command))) {
            log::warn!("failed to dispatch Windows chrome command for {webtag_key}");
        }
    }
}

fn handle_frame_button(hwnd: HWND, button: WindowsFrameButton) {
    unsafe {
        match button {
            WindowsFrameButton::Minimize => {
                let _ = WindowsAndMessaging::ShowWindow(hwnd, WindowsAndMessaging::SW_MINIMIZE);
            }
            WindowsFrameButton::Maximize => {
                let command = if WindowsAndMessaging::IsZoomed(hwnd).as_bool() {
                    WindowsAndMessaging::SW_RESTORE
                } else {
                    WindowsAndMessaging::SW_MAXIMIZE
                };
                let _ = WindowsAndMessaging::ShowWindow(hwnd, command);
            }
            WindowsFrameButton::Close => {
                let _ = WindowsAndMessaging::PostMessageW(
                    Some(hwnd),
                    WindowsAndMessaging::WM_CLOSE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}

/// True while a terminal pane divider is being dragged (a capture loop owned
/// by the shell window proc). `DIVIDER_DRAG_VERTICAL` records its orientation
/// When set (tray-exclusive), host windows are created with
/// WS_EX_TOOLWINDOW so they have no taskbar button and are skipped in Alt-Tab —
/// the app lives only in the system tray. Mirrors macOS LSUIElement / accessory.
static HIDE_FROM_TASKBAR: AtomicBool = AtomicBool::new(false);
/// The exclusive-tray popover HWND. Later windows (More / workspace) must not
/// inherit its TOOLWINDOW / borderless style or they cannot be dragged.
static TRAY_POPOVER_HWND: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    /// Coming to the front can deactivate the popover before it activates it.
    static POPOVER_SHOWING: Cell<bool> = const { Cell::new(false) };
}

/// Set whether host windows should be hidden from the taskbar (tray-only app).
/// Read from `ui.json` `launch.hideDockIcon` at init.
pub fn set_hide_from_taskbar(hide: bool) {
    HIDE_FROM_TASKBAR.store(hide, Ordering::Relaxed);
}

#[cfg(feature = "runtime")]
pub(crate) fn is_exclusive_tray_host() -> bool {
    HIDE_FROM_TASKBAR.load(Ordering::Relaxed)
}

fn is_tray_popover(hwnd: HWND) -> bool {
    let marked = TRAY_POPOVER_HWND.load(Ordering::Relaxed);
    marked != 0 && marked == hwnd_handle(hwnd)
}

/// The system frame already excludes its caption from the client area.
fn chrome_renderer_for(
    hwnd: HWND,
) -> Option<Arc<dyn lingxia_windows_contract::WindowsChromeRenderer>> {
    if is_tray_popover(hwnd) || is_native_framed_window(hwnd) {
        return None;
    }
    windows_chrome_renderer()
}

/// Runs on the window thread after checking the pending click against the mounted page.
#[cfg(feature = "runtime")]
pub(crate) fn show_popover_at_icon(window: isize, (x, y, width, height): (i32, i32, i32, i32)) {
    let hwnd = hwnd_from_handle(window);
    if !is_tray_popover(hwnd) {
        return;
    }
    take_act_outside();
    unsafe {
        if WindowsAndMessaging::SetWindowPos(
            hwnd,
            Some(WindowsAndMessaging::HWND_TOPMOST),
            x,
            y,
            width,
            height,
            WindowsAndMessaging::SWP_NOACTIVATE,
        )
        .is_err()
        {
            return;
        }
        sync_window_layout(hwnd);
        POPOVER_SHOWING.set(true);
        let _ = WindowsAndMessaging::ShowWindow(hwnd, WindowsAndMessaging::SW_SHOW);
        if let Some(key) = active_webtag_key_for_window(hwnd) {
            notify_webtag_visibility(&key, true);
        }
        bring_to_foreground(hwnd);
        POPOVER_SHOWING.set(false);
    }
}

/// Anchor a host window next to `anchor` (tray icon), clamped to that monitor.
#[cfg(feature = "runtime")]
pub fn place_host_window_near_rect(window: isize, anchor: RECT) {
    post_to_window_thread(
        window,
        Box::new(move || unsafe {
            let hwnd = hwnd_from_handle(window);
            let mut current = RECT::default();
            if WindowsAndMessaging::GetWindowRect(hwnd, &mut current).is_err() {
                return;
            }
            let width = (current.right - current.left).max(1);
            let height = (current.bottom - current.top).max(1);
            let work = crate::tray_icon::work_area_for_rect(anchor).unwrap_or_else(|| {
                let mut area = RECT::default();
                let _ = WindowsAndMessaging::SystemParametersInfoW(
                    WindowsAndMessaging::SPI_GETWORKAREA,
                    0,
                    Some(&mut area as *mut _ as *mut c_void),
                    WindowsAndMessaging::SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                );
                area
            });
            let (width, height) = crate::tray_icon::fit_popover_size(work, width, height);
            let (x, y) = crate::tray_icon::popover_origin(anchor, work, width, height, 8);
            let sized =
                width != current.right - current.left || height != current.bottom - current.top;
            let _ = WindowsAndMessaging::SetWindowPos(
                hwnd,
                Some(WindowsAndMessaging::HWND_TOPMOST),
                x,
                y,
                width,
                height,
                if sized {
                    WindowsAndMessaging::SWP_NOACTIVATE
                } else {
                    WindowsAndMessaging::SWP_NOSIZE | WindowsAndMessaging::SWP_NOACTIVATE
                },
            );
            if sized {
                sync_window_layout(hwnd);
            }
        }),
    );
}

/// Center a workspace window on its monitor and keep it inside the work area.
pub fn center_host_window_on_work_area(window: isize) {
    post_to_window_thread(
        window,
        Box::new(move || unsafe {
            let hwnd = hwnd_from_handle(window);
            if is_tray_popover(hwnd) {
                return;
            }
            let mut current = RECT::default();
            if WindowsAndMessaging::GetWindowRect(hwnd, &mut current).is_err() {
                return;
            }
            let width = (current.right - current.left).max(1);
            let height = (current.bottom - current.top).max(1);
            let _ = place_window(hwnd, (width, height), None);
        }),
    );
}

fn place_window(hwnd: HWND, size: (i32, i32), origin: Option<(i32, i32)>) -> StdResult<()> {
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let Some(info) = monitor_info(monitor) else {
        return Err(WebViewError::WebView("no monitor work area".into()));
    };
    let work = info.rcWork;
    let work_size = (
        (work.right - work.left).max(1),
        (work.bottom - work.top).max(1),
    );
    let (width, height) =
        if origin.is_some() && unsafe { WindowsAndMessaging::IsZoomed(hwnd) }.as_bool() {
            work_size
        } else {
            workspace::fit_window(size, work_size)
        };
    let (x, y) = match origin {
        Some((x, y)) => (
            x.clamp(work.left, (work.right - width).max(work.left)),
            y.clamp(work.top, (work.bottom - height).max(work.top)),
        ),
        None => centered_origin(work, width, height),
    };
    unsafe {
        WindowsAndMessaging::SetWindowPos(
            hwnd,
            None,
            x,
            y,
            width,
            height,
            WindowsAndMessaging::SWP_NOZORDER | WindowsAndMessaging::SWP_NOACTIVATE,
        )
        .map_err(|err| WebViewError::WebView(format!("SetWindowPos failed: {err}")))
    }
}

/// for the resize cursor.
#[cfg(feature = "shell-chrome")]
static DIVIDER_DRAG: AtomicBool = AtomicBool::new(false);

#[cfg(feature = "shell-chrome")]
pub(crate) fn chrome_elements_for_window(
    window: isize,
    reveal_tabs: bool,
) -> (Vec<lingxia_platform::traits::gesture::ChromeElement>, bool) {
    let hwnd = HWND(window as *mut _);
    let Some(state) = chrome_state_for_window(hwnd) else {
        return (Vec::new(), false);
    };
    let mut items = crate::shell::chrome_items(&state);
    if active_webtag_key_for_window(hwnd).is_some_and(|key| under_top_layer(&key)) {
        items.retain(|item| item.scope != "tabBar");
    }
    let mut opening = false;
    // A rail shows no tabs; a `sidebar` query peeks it as a pointer would.
    if reveal_tabs && crate::shell::sidebar_peek_layout(state.client, &state.layout).is_some() {
        match sidebar_peek::rows(hwnd) {
            Some(rows) => {
                items.retain(|item| item.scope != "sidebar");
                items.extend(rows);
            }
            None => {
                opening = post_to_window_thread(
                    window,
                    Box::new(move || {
                        sidebar_peek::open_for_automation(hwnd_from_handle(window));
                    }),
                );
            }
        }
    }
    let elements = items
        .into_iter()
        .map(|item| lingxia_platform::traits::gesture::ChromeElement {
            role: if item.scope == "sidebar" || item.scope == "tabBar" {
                "tab"
            } else {
                "button"
            }
            .into(),
            label: item.label,
            scope: item.scope.into(),
            selected: item.selected,
            bounds: [
                item.rect.left,
                item.rect.top,
                item.rect.right - item.rect.left,
                item.rect.bottom - item.rect.top,
            ]
            .map(f64::from),
        })
        .collect();
    (elements, opening)
}

#[cfg(feature = "shell-chrome")]
static DIVIDER_DRAG_VERTICAL: AtomicBool = AtomicBool::new(false);
#[cfg(feature = "shell-chrome")]
static PANE_DRAG: AtomicBool = AtomicBool::new(false);
#[cfg(feature = "shell-chrome")]
#[derive(Clone)]
struct PendingPaneDrag {
    panel_id: String,
    start: (i32, i32),
}
#[cfg(feature = "shell-chrome")]
static PENDING_PANE_DRAGS: OnceLock<Mutex<HashMap<isize, PendingPaneDrag>>> = OnceLock::new();
#[cfg(feature = "shell-chrome")]
const PANE_DRAG_THRESHOLD: i32 = 4;
#[cfg(feature = "shell-chrome")]
static SUPPRESS_ESCAPE_CHAR: OnceLock<Mutex<HashSet<isize>>> = OnceLock::new();

/// A press on an aside tab. Past the threshold it drags the tab, and a drop
/// on the sidebar promotes it to a main; otherwise the release is a click.
#[cfg(feature = "shell-chrome")]
#[derive(Clone)]
struct AsideTabDrag {
    panel_id: String,
    surface_id: String,
    start: (i32, i32),
    dragging: bool,
}
#[cfg(feature = "shell-chrome")]
static ASIDE_TAB_DRAGS: OnceLock<Mutex<HashMap<isize, AsideTabDrag>>> = OnceLock::new();

#[cfg(feature = "shell-chrome")]
fn aside_tab_drags() -> std::sync::MutexGuard<'static, HashMap<isize, AsideTabDrag>> {
    ASIDE_TAB_DRAGS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(feature = "shell-chrome")]
fn point_over_sidebar(hwnd: HWND, point: (i32, i32)) -> bool {
    chrome_state_for_window(hwnd)
        .and_then(|state| crate::shell::sidebar_drop_rect(&state))
        .is_some_and(|rect| point_in_rect(&rect, point))
}

#[cfg(feature = "shell-chrome")]
fn set_aside_tab_drop_target(hwnd: HWND, targeted: bool) {
    if crate::shell::set_aside_tab_drop_targeted(targeted) {
        invalidate_window_chrome(hwnd);
    }
}

/// Track a pressed aside tab. Returns whether the move belongs to it.
#[cfg(feature = "shell-chrome")]
fn update_aside_tab_drag(hwnd: HWND, point: (i32, i32)) -> bool {
    let dragging = {
        let mut drags = aside_tab_drags();
        let Some(drag) = drags.get_mut(&hwnd_handle(hwnd)) else {
            return false;
        };
        if !drag.dragging
            && ((point.0 - drag.start.0).abs() >= PANE_DRAG_THRESHOLD
                || (point.1 - drag.start.1).abs() >= PANE_DRAG_THRESHOLD)
        {
            drag.dragging = true;
        }
        drag.dragging
    };
    if dragging {
        let over = point_over_sidebar(hwnd, point);
        set_aside_tab_drop_target(hwnd, over);
        set_shell_drop_cursor(over);
        let source = aside_tab_drags()
            .get(&hwnd_handle(hwnd))
            .map(|drag| (drag.panel_id.clone(), drag.surface_id.clone()));
        if let Some((panel_id, surface_id)) = source {
            track_drag_ghost(hwnd, point, || {
                crate::shell::aside_tab_drag_label(&panel_id, &surface_id)
            });
        }
    }
    true
}

/// End a pressed aside tab. `Some(true)` when it was dragged and handled
/// here; `Some(false)` when the press never moved and is still a click.
#[cfg(feature = "shell-chrome")]
fn finish_aside_tab_drag(hwnd: HWND, point: Option<(i32, i32)>) -> Option<bool> {
    let drag = aside_tab_drags().remove(&hwnd_handle(hwnd))?;
    set_aside_tab_drop_target(hwnd, false);
    end_drag_ghost();
    if !drag.dragging {
        return Some(false);
    }
    unsafe {
        let _ = ReleaseCapture();
    }
    if let Some(point) = point
        && point_over_sidebar(hwnd, point)
    {
        let _ = crate::shell::promote_aside_tab(&drag.panel_id, &drag.surface_id);
    }
    Some(true)
}

/// A pressed terminal tab, which may be dragged to another place in its strip.
#[cfg(feature = "shell-chrome")]
struct TerminalTabDrag {
    window: isize,
    panel_id: String,
    tab_id: u64,
    start: (i32, i32),
    dragging: bool,
}

/// There is one pointer.
#[cfg(feature = "shell-chrome")]
fn terminal_tab_drag() -> std::sync::MutexGuard<'static, Option<TerminalTabDrag>> {
    static DRAG: Mutex<Option<TerminalTabDrag>> = Mutex::new(None);
    DRAG.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(feature = "shell-chrome")]
fn update_terminal_tab_drag(hwnd: HWND, point: (i32, i32)) -> bool {
    let dragged = {
        let mut drag = terminal_tab_drag();
        let Some(drag) = drag
            .as_mut()
            .filter(|drag| drag.window == hwnd_handle(hwnd))
        else {
            return false;
        };
        drag.dragging |= (point.0 - drag.start.0).abs() >= PANE_DRAG_THRESHOLD;
        drag.dragging.then(|| (drag.panel_id.clone(), drag.tab_id))
    };
    if let Some((panel_id, tab_id)) = dragged {
        crate::shell::drag_terminal_tab(&panel_id, tab_id, point.0);
    }
    true
}

/// `true` when the tab was dragged, and the press is no click.
#[cfg(feature = "shell-chrome")]
fn finish_terminal_tab_drag(hwnd: HWND) -> bool {
    let drag = terminal_tab_drag().take_if(|drag| drag.window == hwnd_handle(hwnd));
    if !drag.is_some_and(|drag| drag.dragging) {
        return false;
    }
    unsafe {
        let _ = ReleaseCapture();
    }
    true
}

/// A pressed sidebar group header, which may become a drag toward the
/// main's edge that moves the lxapp into the side panel.
#[cfg(feature = "shell-chrome")]
struct MainAsideDrag {
    appid: String,
    start: (i32, i32),
    dragging: bool,
}
#[cfg(feature = "shell-chrome")]
static MAIN_ASIDE_DRAGS: OnceLock<Mutex<HashMap<isize, MainAsideDrag>>> = OnceLock::new();

#[cfg(feature = "shell-chrome")]
fn main_aside_drags() -> std::sync::MutexGuard<'static, HashMap<isize, MainAsideDrag>> {
    MAIN_ASIDE_DRAGS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(feature = "shell-chrome")]
fn point_over_main_aside_zone(hwnd: HWND, point: (i32, i32)) -> bool {
    chrome_state_for_window(hwnd)
        .and_then(|state| crate::shell::main_aside_drop_rect(&state))
        .is_some_and(|rect| point_in_rect(&rect, point))
}

/// Track a pressed sidebar group header. Returns whether the move belongs
/// to it.
#[cfg(feature = "shell-chrome")]
fn update_main_aside_drag(hwnd: HWND, point: (i32, i32)) -> bool {
    let dragging = {
        let mut drags = main_aside_drags();
        let Some(drag) = drags.get_mut(&hwnd_handle(hwnd)) else {
            return false;
        };
        if !drag.dragging
            && ((point.0 - drag.start.0).abs() >= PANE_DRAG_THRESHOLD
                || (point.1 - drag.start.1).abs() >= PANE_DRAG_THRESHOLD)
        {
            drag.dragging = true;
        }
        drag.dragging
    };
    if dragging {
        set_shell_drop_cursor(point_over_main_aside_zone(hwnd, point));
        let appid = main_aside_drags()
            .get(&hwnd_handle(hwnd))
            .map(|drag| drag.appid.clone());
        if let Some(appid) = appid {
            track_drag_ghost(hwnd, point, || {
                crate::shell::sidebar_main_drag_label(&appid)
            });
        }
    }
    true
}

/// End a pressed sidebar group header. `Some(true)` when it was dragged and
/// handled here; `Some(false)` when the press never moved and is a click.
#[cfg(feature = "shell-chrome")]
fn finish_main_aside_drag(hwnd: HWND, point: Option<(i32, i32)>) -> Option<bool> {
    let drag = main_aside_drags().remove(&hwnd_handle(hwnd))?;
    end_drag_ghost();
    if !drag.dragging {
        return Some(false);
    }
    unsafe {
        let _ = ReleaseCapture();
    }
    if let Some(point) = point
        && point_over_main_aside_zone(hwnd, point)
    {
        let _ = crate::shell::demote_lxapp_main(&drag.appid);
    }
    Some(true)
}

/// The cursor of a shell drag-and-drop (an aside tab, a sidebar group): the
/// plain arrow throughout, as on macOS. The drag chip under it says what is
/// moving, and the drop target lights up (the sidebar) or the chip does
/// (the main's edge); neither the four-way move cursor nor a "not allowed"
/// sign while crossing the window.
#[cfg(feature = "shell-chrome")]
fn set_shell_drop_cursor(_over_target: bool) {
    unsafe {
        if let Ok(cursor) = WindowsAndMessaging::LoadCursorW(None, WindowsAndMessaging::IDC_ARROW) {
            let _ = WindowsAndMessaging::SetCursor(Some(cursor));
        }
    }
}

/// Show or move the drag chip for a shell drag at client `point`.
#[cfg(feature = "shell-chrome")]
fn track_drag_ghost(hwnd: HWND, point: (i32, i32), label: impl FnOnce() -> String) {
    let mut screen = POINT {
        x: point.0,
        y: point.1,
    };
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut screen);
    }
    if DRAG_GHOST_SHOWN.swap(true, Ordering::AcqRel) {
        crate::drag_ghost::move_to(screen);
    } else {
        crate::drag_ghost::show(hwnd, &label(), crate::shell::drag_ghost_colors(), screen);
    }
}

#[cfg(feature = "shell-chrome")]
fn end_drag_ghost() {
    if DRAG_GHOST_SHOWN.swap(false, Ordering::AcqRel) {
        crate::drag_ghost::hide();
    }
}

#[cfg(feature = "shell-chrome")]
static DRAG_GHOST_SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Sets the east-west / north-south resize cursor for a divider.
fn set_divider_cursor(vertical: bool) {
    let id = if vertical {
        WindowsAndMessaging::IDC_SIZEWE
    } else {
        WindowsAndMessaging::IDC_SIZENS
    };
    unsafe {
        if let Ok(cursor) = WindowsAndMessaging::LoadCursorW(None, id) {
            let _ = WindowsAndMessaging::SetCursor(Some(cursor));
        }
    }
}

/// Whether Ctrl is held over this window in front. Read from the keyboard itself: while a page has
/// the focus, this thread's key state does not follow.
#[cfg(feature = "shell-chrome")]
fn link_key_is_down(hwnd: HWND) -> bool {
    unsafe {
        GetAsyncKeyState(i32::from(VK_CONTROL.0)) < 0
            && WindowsAndMessaging::GetForegroundWindow()
                == WindowsAndMessaging::GetAncestor(hwnd, WindowsAndMessaging::GA_ROOT)
    }
}

/// While Ctrl is held, marks the terminal link under `point` and shows where it goes. Returns
/// whether there is one.
#[cfg(feature = "shell-chrome")]
fn sync_terminal_link(hwnd: HWND, hit: Option<&WindowsChromeHit>, point: (i32, i32)) -> bool {
    // A captured mouse is dragging something.
    let dragging =
        !unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetCapture() }.is_invalid();
    let link = match hit {
        Some(WindowsChromeHit::Focusable { id, .. })
            if !dragging
                && link_key_is_down(hwnd)
                && crate::shell::is_terminal_panel(id)
                && !crate::shell::pane_drag_handle_at(id, point.0, point.1)
                && crate::shell::divider_orientation_at(id, point.0, point.1).is_none() =>
        {
            let handle = hwnd_handle(hwnd);
            let changed = move || post_terminal_link_refresh(handle);
            crate::shell::hover_terminal_link(id, point.0, point.1, changed)
        }
        _ => {
            forget_terminal_link(hwnd);
            return false;
        }
    };
    let Some(link) = link else {
        maybe_destroy_sidebar_tabbar_popup(hwnd);
        return false;
    };
    set_link_cursor();
    let mut track = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    unsafe {
        let _ = TrackMouseEvent(&mut track);
    }
    let mut client = RECT::default();
    if unsafe { WindowsAndMessaging::GetClientRect(hwnd, &mut client) }.is_ok() {
        let tooltip = crate::shell::terminal_link_tooltip(link.row, link.label, client);
        cancel_sidebar_tooltip(hwnd);
        if let (Some(popup), Some(anchor)) = (
            client_rect_to_screen(hwnd, tooltip.popup),
            client_rect_to_screen(hwnd, tooltip.anchor),
        ) {
            let content = SidebarPopupContent::Tooltip(tooltip.text);
            show_sidebar_popup(hwnd, popup, anchor, content, false);
        }
    }
    true
}

#[cfg(feature = "shell-chrome")]
fn forget_terminal_link(hwnd: HWND) {
    if crate::shell::clear_terminal_link() {
        destroy_sidebar_tabbar_popup(hwnd);
    }
}

/// Handles the link under a pointer at rest again: Ctrl went down or up, a search ended, or the
/// text changed.
#[cfg(feature = "shell-chrome")]
fn refresh_terminal_link(hwnd: HWND) {
    let mut point = POINT::default();
    let over_this_window = unsafe {
        let root = |window| WindowsAndMessaging::GetAncestor(window, WindowsAndMessaging::GA_ROOT);
        WindowsAndMessaging::GetCursorPos(&mut point).is_ok()
            && root(WindowsAndMessaging::WindowFromPoint(point)) == root(hwnd)
            && ScreenToClient(hwnd, &mut point).as_bool()
    };
    if !over_this_window {
        forget_terminal_link(hwnd);
        return;
    }
    let point = (point.x, point.y);
    let hit = chrome_hit_for_window(hwnd, point);
    if !sync_terminal_link(hwnd, hit.as_ref(), point)
        && let Some(WindowsChromeHit::Focusable { id, .. }) = &hit
        && crate::shell::is_terminal_panel(id)
    {
        set_shell_drop_cursor(false);
    }
}

#[cfg(feature = "shell-chrome")]
pub(crate) fn post_terminal_link_refresh(hwnd: isize) {
    lingxia_windows_contract::post_to_window_thread(
        hwnd,
        Box::new(move || {
            let hwnd = hwnd_from_handle(hwnd);
            let _scale = crate::dpi::enter_window_message(hwnd);
            refresh_terminal_link(hwnd);
        }),
    );
}

#[cfg(feature = "shell-chrome")]
fn set_link_cursor() {
    unsafe {
        if let Ok(cursor) = WindowsAndMessaging::LoadCursorW(None, WindowsAndMessaging::IDC_HAND) {
            let _ = WindowsAndMessaging::SetCursor(Some(cursor));
        }
    }
}

#[cfg(feature = "shell-chrome")]
fn set_pane_drag_cursor() {
    unsafe {
        if let Ok(cursor) = WindowsAndMessaging::LoadCursorW(None, WindowsAndMessaging::IDC_SIZEALL)
        {
            let _ = WindowsAndMessaging::SetCursor(Some(cursor));
        }
    }
}

#[cfg(feature = "shell-chrome")]
fn set_pane_handle_cursor() {
    unsafe {
        if let Ok(cursor) = WindowsAndMessaging::LoadCursorW(None, WindowsAndMessaging::IDC_HAND) {
            let _ = WindowsAndMessaging::SetCursor(Some(cursor));
        }
    }
}

#[cfg(feature = "shell-chrome")]
fn pending_pane_drag(hwnd: HWND) -> Option<PendingPaneDrag> {
    PENDING_PANE_DRAGS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&hwnd_handle(hwnd))
        .cloned()
}

#[cfg(feature = "shell-chrome")]
fn clear_pending_pane_drag(hwnd: HWND) -> bool {
    PENDING_PANE_DRAGS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&hwnd_handle(hwnd))
        .is_some()
}

#[cfg(feature = "shell-chrome")]
fn cancel_pane_drag(hwnd: HWND, release_capture: bool) -> bool {
    let pending = clear_pending_pane_drag(hwnd);
    let active = PANE_DRAG.swap(false, Ordering::AcqRel);
    if active {
        let _ = crate::shell::end_pane_drag(false);
    }
    if release_capture && (pending || active) {
        unsafe {
            let _ = ReleaseCapture();
        }
    }
    pending || active
}

#[cfg(feature = "shell-chrome")]
fn suppress_next_escape_char(hwnd: HWND) {
    SUPPRESS_ESCAPE_CHAR
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(hwnd_handle(hwnd));
}

#[cfg(feature = "shell-chrome")]
fn take_suppressed_escape_char(hwnd: HWND, character: usize) -> bool {
    let suppressed = SUPPRESS_ESCAPE_CHAR
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&hwnd_handle(hwnd));
    suppressed && character == usize::from(VK_ESCAPE.0)
}

#[cfg(feature = "shell-chrome")]
fn clear_suppressed_escape_char(hwnd: HWND) {
    SUPPRESS_ESCAPE_CHAR
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&hwnd_handle(hwnd));
}

/// `from_host` is false for moves forwarded from an overlay window; arming
/// WM_MOUSELEAVE tracking then would fire immediately (the cursor is over
/// the overlay, not the host) and fight the forwarded moves.
fn handle_chrome_mouse_move(hwnd: HWND, point: (i32, i32), from_host: bool) -> bool {
    let renderer = chrome_renderer_for(hwnd);
    let state = chrome_state_for_window(hwnd);
    let hit = match (renderer.as_ref(), state.as_ref()) {
        (Some(renderer), Some(state)) => renderer.hit_test(state, point),
        _ => None,
    };
    #[cfg(feature = "shell-chrome")]
    let over_link = sync_terminal_link(hwnd, hit.as_ref(), point);
    #[cfg(feature = "shell-chrome")]
    if PANE_DRAG.load(Ordering::Acquire) {
        crate::shell::update_pane_drag(point.0, point.1);
        set_pane_drag_cursor();
        return true;
    }
    #[cfg(feature = "shell-chrome")]
    if update_terminal_tab_drag(hwnd, point) {
        return true;
    }
    #[cfg(feature = "shell-chrome")]
    if update_aside_tab_drag(hwnd, point) {
        return true;
    }
    #[cfg(feature = "shell-chrome")]
    if update_main_aside_drag(hwnd, point) {
        return true;
    }
    #[cfg(feature = "shell-chrome")]
    if let Some(pending) = pending_pane_drag(hwnd) {
        let crossed_threshold = (point.0 - pending.start.0).abs() >= PANE_DRAG_THRESHOLD
            || (point.1 - pending.start.1).abs() >= PANE_DRAG_THRESHOLD;
        if crossed_threshold {
            clear_pending_pane_drag(hwnd);
            if crate::shell::begin_pane_drag(&pending.panel_id, pending.start.0, pending.start.1) {
                PANE_DRAG.store(true, Ordering::Release);
                crate::shell::update_pane_drag(point.0, point.1);
                set_pane_drag_cursor();
            } else {
                unsafe {
                    let _ = ReleaseCapture();
                }
            }
        } else {
            set_pane_handle_cursor();
        }
        return true;
    }
    #[cfg(feature = "shell-chrome")]
    if crate::shell::update_terminal_mouse(point.0, point.1) {
        return true;
    }
    #[cfg(feature = "shell-chrome")]
    if let Some(drag) = TERMINAL_SELECTION_DRAGS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .and_then(|drags| drags.get(&hwnd_handle(hwnd)).cloned())
    {
        #[cfg(feature = "terminal-runtime")]
        if point != drag.start
            && let Some(drags) = TERMINAL_SELECTION_DRAGS.get()
            && let Ok(mut drags) = drags.lock()
            && let Some(active) = drags.get_mut(&hwnd_handle(hwnd))
        {
            #[cfg(feature = "terminal-runtime")]
            {
                active.pressed_image = None;
            }
        }
        crate::shell::update_terminal_selection(&drag.panel_id, point.0, point.1);
        return true;
    }
    #[cfg(feature = "shell-chrome")]
    {
        if update_sidebar_resize_drag(hwnd, point) {
            set_divider_cursor(true);
            return true;
        }
        if sidebar_resize_hit(hwnd, point).is_some() {
            clear_chrome_hover(hwnd);
            set_divider_cursor(true);
            return true;
        }
    }
    if update_attached_panel_resize_drag(hwnd, point) {
        if let Some(vertical) = attached_panel_resize_drag_vertical() {
            set_divider_cursor(vertical);
        }
        return true;
    }
    if let Some(drag) = attached_panel_resize_hit(hwnd, point) {
        clear_chrome_hover(hwnd);
        set_divider_cursor(panel_resize_is_vertical(drag.position));
        return true;
    }
    #[cfg(feature = "shell-chrome")]
    {
        if DIVIDER_DRAG.load(Ordering::Acquire) {
            crate::shell::update_divider_drag(point.0, point.1);
            set_divider_cursor(DIVIDER_DRAG_VERTICAL.load(Ordering::Acquire));
            return true;
        }
        if let Some(WindowsChromeHit::Focusable { id, .. }) = &hit
            && crate::shell::pane_drag_handle_at(id, point.0, point.1)
        {
            if sync_chrome_hover(
                hwnd,
                point,
                crate::shell::pane_hover_rect(id, point.0, point.1),
                from_host,
            ) {
                unsafe {
                    let _ = windows::Win32::Graphics::Gdi::UpdateWindow(hwnd);
                }
            }
            set_pane_handle_cursor();
            return true;
        }
        if let Some(WindowsChromeHit::Focusable { id, .. }) = &hit
            && let Some(vertical) = crate::shell::divider_orientation_at(id, point.0, point.1)
        {
            clear_chrome_hover(hwnd);
            set_divider_cursor(vertical);
            return true;
        }
        if let Some(WindowsChromeHit::Focusable { id, .. }) = &hit
            && crate::shell::is_terminal_panel(id)
        {
            crate::shell::hover_terminal_mouse(id, point.0, point.1);
        }
        if over_link {
            return true;
        }
    }
    #[cfg(feature = "shell-chrome")]
    {
        sync_sidebar_tabbar_popup(hwnd, point);
        sidebar_peek::track_rail_hover(hwnd, point);
    }
    let hover = match hit {
        Some(WindowsChromeHit::FrameButton(button)) => Some(button),
        _ => None,
    };
    if chrome_interaction(hwnd).frame_button_hover != hover {
        update_chrome_interaction(hwnd, |state| state.frame_button_hover = hover);
        invalidate_frame_buttons(hwnd);
    }

    // Hover feedback: repaint only the rects the cursor left/entered, so
    // movement within one element does not repaint.
    let hover_rect = match (renderer.as_ref(), state.as_ref()) {
        (Some(renderer), Some(state)) => renderer.hover_rect(state, point),
        _ => None,
    };
    let hover_changed = sync_chrome_hover(hwnd, point, hover_rect, from_host);
    if hover_changed && matches!(&hit, Some(WindowsChromeHit::Focusable { .. })) {
        // Native terminal grids are DirectComposition children updated from
        // this paint pass, so flush their reveal boundary synchronously.
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::UpdateWindow(hwnd);
        }
    }

    if from_host && hover.is_some() && hover_rect.is_none() {
        // WM_MOUSELEAVE clears highlights when the cursor exits the window
        // or moves onto the webview child.
        let mut track = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        unsafe {
            let _ = TrackMouseEvent(&mut track);
        }
    }
    matches!(
        hit,
        Some(
            WindowsChromeHit::Chrome
                | WindowsChromeHit::FrameButton(_)
                | WindowsChromeHit::Command(_)
                | WindowsChromeHit::CommandWithContext { .. }
                | WindowsChromeHit::Focusable { .. }
        )
    )
}

fn frame_button_non_client_hit(button: WindowsFrameButton) -> Option<isize> {
    (button == WindowsFrameButton::Maximize).then_some(WindowsAndMessaging::HTMAXBUTTON as isize)
}

fn frame_button_from_non_client_hit(hit: usize) -> Option<WindowsFrameButton> {
    (hit == WindowsAndMessaging::HTMAXBUTTON as usize).then_some(WindowsFrameButton::Maximize)
}

fn non_client_lparam_client_point(hwnd: HWND, lparam: LPARAM) -> (i32, i32) {
    let mut point = lparam_screen_point(lparam);
    unsafe {
        let _ = ScreenToClient(hwnd, &mut point);
    }
    (point.x, point.y)
}

/// The wheel turned sideways, which only a terminal's program has a use for.
#[cfg(feature = "shell-chrome")]
fn handle_terminal_mouse_wheel(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> bool {
    let mut point = lparam_screen_point(lparam);
    if unsafe { !ScreenToClient(hwnd, &mut point).as_bool() } {
        return false;
    }
    let delta = i32::from((wparam.0 >> 16) as u16 as i16);
    match chrome_hit_for_window(hwnd, (point.x, point.y)) {
        Some(WindowsChromeHit::Focusable { id, .. }) if crate::shell::is_terminal_panel(&id) => {
            crate::shell::scroll_pane_at(&id, point.x, point.y, delta, true)
        }
        _ => false,
    }
}

fn handle_chrome_mouse_wheel(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> bool {
    let mut point = lparam_screen_point(lparam);
    if unsafe { !ScreenToClient(hwnd, &mut point).as_bool() } {
        return false;
    }
    let client_point = (point.x, point.y);

    let wheel_delta = ((wparam.0 >> 16) & 0xffff) as u16 as i16;
    #[cfg(feature = "shell-chrome")]
    if let Some(WindowsChromeHit::Focusable { id, .. }) = chrome_hit_for_window(hwnd, client_point)
        && crate::shell::is_terminal_panel(&id)
    {
        if wheel_delta != 0 {
            let _ = crate::shell::scroll_pane_at(
                &id,
                client_point.0,
                client_point.1,
                i32::from(wheel_delta),
                false,
            );
        }
        return true;
    }

    let Some(renderer) = chrome_renderer_for(hwnd) else {
        return false;
    };
    let Some(state) = chrome_state_for_window(hwnd) else {
        return false;
    };
    let Some(command) = renderer.mouse_wheel(&state, client_point, wheel_delta) else {
        return false;
    };
    let Some(webtag_key) = active_webtag_key_for_window(hwnd) else {
        return false;
    };
    invoke_chrome_command(&webtag_key, hwnd, client_point, command);
    true
}

/// The terminal under a point of a host window.
#[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
pub(crate) fn terminal_panel_at(hwnd: HWND, point: (i32, i32)) -> Option<String> {
    match chrome_hit_for_window(hwnd, point) {
        Some(WindowsChromeHit::Focusable { id, .. }) => {
            crate::shell::is_terminal_panel(&id).then_some(id)
        }
        _ => None,
    }
}

/// Follows the pointer until the button is up. `link_cell` is where a press may open a link.
#[cfg(feature = "shell-chrome")]
fn begin_terminal_selection_drag(
    hwnd: HWND,
    panel_id: &str,
    point: (i32, i32),
    link_cell: Option<(u64, i64, u16)>,
) {
    #[cfg(not(feature = "terminal-runtime"))]
    let _ = point;
    TERMINAL_SELECTION_DRAGS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(
            hwnd_handle(hwnd),
            TerminalSelectionDrag {
                panel_id: panel_id.to_string(),
                link_cell,
                #[cfg(feature = "terminal-runtime")]
                start: point,
                #[cfg(feature = "terminal-runtime")]
                pressed_image: crate::shell::terminal_image_hit_at(panel_id, point.0, point.1),
            },
        );
    unsafe {
        let _ = SetCapture(hwnd);
    }
}

#[cfg(feature = "shell-chrome")]
fn finish_terminal_selection_drag(hwnd: HWND, point: Option<(i32, i32)>) -> bool {
    let drag = TERMINAL_SELECTION_DRAGS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&hwnd_handle(hwnd));
    let Some(drag) = drag else {
        return false;
    };
    if let Some(point) = point {
        crate::shell::update_terminal_selection(&drag.panel_id, point.0, point.1);
    }
    crate::shell::end_terminal_selection(&drag.panel_id);
    if let (Some(point), Some(cell)) = (point, drag.link_cell)
        && crate::shell::terminal_cell_at(&drag.panel_id, point.0, point.1) == Some(cell)
        && crate::shell::open_terminal_link_in(cell)
    {
        // What opens may take the keyboard, and with it the release of Ctrl.
        forget_terminal_link(hwnd);
        return true;
    }
    #[cfg(feature = "terminal-runtime")]
    if let (Some(point), Some(pressed)) = (point, drag.pressed_image)
        && crate::shell::terminal_image_hit_at(&drag.panel_id, point.0, point.1) == Some(pressed)
        && let Some(image) = crate::shell::terminal_preview_image(pressed)
    {
        crate::shell::show_terminal_image_preview(hwnd, image);
    }
    true
}

fn handle_chrome_left_down(hwnd: HWND, point: (i32, i32)) -> bool {
    // The owner only sees presses outside the peek.
    #[cfg(feature = "shell-chrome")]
    sidebar_peek::close(hwnd);
    #[cfg(feature = "shell-chrome")]
    {
        if point_over_sidebar(hwnd, point) {
            SIDEBAR_PRESSED_LAST.store(true, Ordering::Relaxed);
        }
        if begin_sidebar_resize_drag(hwnd, point) {
            unsafe {
                let _ = SetCapture(hwnd);
            }
            set_divider_cursor(true);
            return true;
        }
    }
    if let Some(vertical) = begin_attached_panel_resize_drag(hwnd, point) {
        unsafe {
            let _ = SetCapture(hwnd);
        }
        set_divider_cursor(vertical);
        return true;
    }
    let Some(hit) = chrome_hit_for_window(hwnd, point) else {
        return false;
    };
    match hit {
        WindowsChromeHit::Caption => unsafe {
            let _ = ReleaseCapture();
            let _ = WindowsAndMessaging::SendMessageW(
                hwnd,
                WindowsAndMessaging::WM_NCLBUTTONDOWN,
                Some(WPARAM(WindowsAndMessaging::HTCAPTION as usize)),
                Some(LPARAM(0)),
            );
            true
        },
        WindowsChromeHit::FrameButton(button) => unsafe {
            let _ = SetCapture(hwnd);
            update_chrome_interaction(hwnd, |state| {
                state.frame_button_hover = Some(button);
                state.frame_button_pressed = Some(button);
            });
            invalidate_frame_buttons(hwnd);
            true
        },
        WindowsChromeHit::Focusable {
            id, click_command, ..
        } => {
            #[cfg(feature = "shell-chrome")]
            if crate::shell::close_pane_at(&id, point.0, point.1) {
                focus_host_panel(&id);
                focus_host_window(hwnd);
                return true;
            }
            #[cfg(feature = "shell-chrome")]
            if crate::shell::pane_drag_handle_at(&id, point.0, point.1) {
                PENDING_PANE_DRAGS
                    .get_or_init(|| Mutex::new(HashMap::new()))
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .insert(
                        hwnd_handle(hwnd),
                        PendingPaneDrag {
                            panel_id: id.clone(),
                            start: point,
                        },
                    );
                unsafe {
                    let _ = SetCapture(hwnd);
                }
                focus_host_panel(&id);
                focus_host_window(hwnd);
                set_pane_handle_cursor();
                return true;
            }
            // A press on a pane divider starts a resize drag instead of
            // focusing/clicking the pane.
            #[cfg(feature = "shell-chrome")]
            if let Some(vertical) = crate::shell::begin_divider_drag(&id, point.0, point.1) {
                DIVIDER_DRAG.store(true, Ordering::Release);
                DIVIDER_DRAG_VERTICAL.store(vertical, Ordering::Release);
                unsafe {
                    let _ = SetCapture(hwnd);
                }
                set_divider_cursor(vertical);
                return true;
            }
            // A link shown takes the click from a program that asked for the mouse.
            // A quick press may have released Ctrl by now, which only the message's own state shows.
            #[cfg(feature = "shell-chrome")]
            let ctrl = key_is_down(VK_CONTROL.0 as i32) || link_key_is_down(hwnd);
            #[cfg(feature = "shell-chrome")]
            let on_link = ctrl
                && crate::shell::is_terminal_panel(&id)
                && crate::shell::shows_terminal_link_at(&id, point.0, point.1);
            #[cfg(feature = "shell-chrome")]
            if !on_link
                && crate::shell::is_terminal_panel(&id)
                && crate::shell::begin_terminal_mouse(
                    &id,
                    point.0,
                    point.1,
                    crate::shell::MouseButton::Left,
                )
            {
                unsafe {
                    let _ = SetCapture(hwnd);
                }
            } else if !on_link
                && crate::shell::is_terminal_panel(&id)
                && crate::shell::select_terminal_row_on_triple_click(&id, point.0, point.1)
            {
                begin_terminal_selection_drag(hwnd, &id, point, None);
            } else if crate::shell::is_terminal_panel(&id)
                && crate::shell::begin_terminal_selection(
                    &id,
                    point.0,
                    point.1,
                    key_is_down(VK_SHIFT.0 as i32),
                    key_is_down(VK_MENU.0 as i32),
                )
            {
                let link_cell = ctrl
                    .then(|| crate::shell::terminal_cell_at(&id, point.0, point.1))
                    .flatten();
                begin_terminal_selection_drag(hwnd, &id, point, link_cell);
            }
            focus_host_panel(&id);
            focus_host_window(hwnd);
            if let (Some(command), Some(webtag_key)) =
                (click_command, active_webtag_key_for_window(hwnd))
            {
                invoke_chrome_command(&webtag_key, hwnd, point, command);
            }
            true
        }
        WindowsChromeHit::Command(command)
        | WindowsChromeHit::CommandWithContext { command, .. } => {
            if let Some(panel_id) = &command.focus {
                focus_host_panel(panel_id);
                focus_host_window(hwnd);
            }
            #[cfg(feature = "shell-chrome")]
            if let Some((panel_id, tab_id)) = crate::shell::terminal_tab_drag_source(&command) {
                *terminal_tab_drag() = Some(TerminalTabDrag {
                    window: hwnd_handle(hwnd),
                    panel_id,
                    tab_id,
                    start: point,
                    dragging: false,
                });
                unsafe {
                    let _ = SetCapture(hwnd);
                }
            }
            #[cfg(feature = "shell-chrome")]
            if let Some((panel_id, surface_id)) = crate::shell::aside_tab_drag_source(&command) {
                aside_tab_drags().insert(
                    hwnd_handle(hwnd),
                    AsideTabDrag {
                        panel_id,
                        surface_id,
                        start: point,
                        dragging: false,
                    },
                );
                unsafe {
                    let _ = SetCapture(hwnd);
                }
            }
            #[cfg(feature = "shell-chrome")]
            if let Some(appid) = crate::shell::sidebar_main_drag_source(&command) {
                main_aside_drags().insert(
                    hwnd_handle(hwnd),
                    MainAsideDrag {
                        appid,
                        start: point,
                        dragging: false,
                    },
                );
                unsafe {
                    let _ = SetCapture(hwnd);
                }
            }
            true
        }
        WindowsChromeHit::Chrome => true,
    }
}

fn handle_chrome_left_up(hwnd: HWND, point: (i32, i32)) -> bool {
    #[cfg(feature = "shell-chrome")]
    if finish_terminal_tab_drag(hwnd) {
        return true;
    }
    #[cfg(feature = "shell-chrome")]
    if finish_aside_tab_drag(hwnd, Some(point)) == Some(true) {
        return true;
    }
    #[cfg(feature = "shell-chrome")]
    if finish_main_aside_drag(hwnd, Some(point)) == Some(true) {
        return true;
    }
    #[cfg(feature = "shell-chrome")]
    if PANE_DRAG.swap(false, Ordering::AcqRel) {
        crate::shell::update_pane_drag(point.0, point.1);
        unsafe {
            let _ = ReleaseCapture();
        }
        crate::shell::end_pane_drag(true);
        return true;
    }
    #[cfg(feature = "shell-chrome")]
    if clear_pending_pane_drag(hwnd) {
        unsafe {
            let _ = ReleaseCapture();
        }
        return true;
    }
    #[cfg(feature = "shell-chrome")]
    if handle_terminal_button_up(crate::shell::MouseButton::Left) {
        return true;
    }
    #[cfg(feature = "shell-chrome")]
    if finish_terminal_selection_drag(hwnd, Some(point)) {
        unsafe {
            let _ = ReleaseCapture();
        }
        return true;
    }
    #[cfg(feature = "shell-chrome")]
    {
        if end_sidebar_resize_drag(hwnd, point) {
            unsafe {
                let _ = ReleaseCapture();
            }
            return true;
        }
    }
    if attached_panel_resize_drag_vertical().is_some() {
        update_attached_panel_resize_drag(hwnd, point);
        end_attached_panel_resize_drag();
        unsafe {
            let _ = ReleaseCapture();
        }
        return true;
    }
    #[cfg(feature = "shell-chrome")]
    if DIVIDER_DRAG.swap(false, Ordering::AcqRel) {
        unsafe {
            let _ = ReleaseCapture();
        }
        crate::shell::end_divider_drag();
        return true;
    }
    let webtag_key = active_webtag_key_for_window(hwnd);
    let pressed = chrome_interaction(hwnd).frame_button_pressed;
    unsafe {
        let _ = ReleaseCapture();
    }
    update_chrome_interaction(hwnd, |state| state.frame_button_pressed = None);
    let hit = chrome_hit_for_window(hwnd, point);
    if let Some(button) = pressed {
        let activate =
            matches!(hit, Some(WindowsChromeHit::FrameButton(candidate)) if candidate == button);
        update_chrome_interaction(hwnd, |state| {
            state.frame_button_hover = if activate { Some(button) } else { None };
        });
        invalidate_frame_buttons(hwnd);
        if activate {
            handle_frame_button(hwnd, button);
        }
        return true;
    }
    match hit {
        Some(WindowsChromeHit::Command(command))
        | Some(WindowsChromeHit::CommandWithContext {
            command,
            context_menu: _,
        }) => {
            #[cfg(feature = "shell-chrome")]
            if crate::shell::is_sidebar_peek_command(&command) {
                sidebar_peek::open(hwnd);
                return true;
            }
            if let Some(webtag_key) = webtag_key {
                invoke_chrome_command(&webtag_key, hwnd, point, command);
            }
            true
        }
        Some(WindowsChromeHit::Chrome) => true,
        Some(WindowsChromeHit::Focusable { .. }) => true,
        _ => false,
    }
}

fn handle_chrome_left_double_click(hwnd: HWND, point: (i32, i32)) -> bool {
    // Windows sends the second press of a pair as a double click; a program counts its own.
    #[cfg(feature = "shell-chrome")]
    if let Some(WindowsChromeHit::Focusable { id, .. }) = chrome_hit_for_window(hwnd, point)
        && crate::shell::is_terminal_panel(&id)
    {
        if crate::shell::close_pane_at(&id, point.0, point.1) {
            focus_host_panel(&id);
            focus_host_window(hwnd);
            return true;
        }
        if crate::shell::pane_drag_handle_at(&id, point.0, point.1)
            || crate::shell::divider_orientation_at(&id, point.0, point.1).is_some()
        {
            return handle_chrome_left_down(hwnd, point);
        }
        if handle_terminal_button_down(hwnd, point, crate::shell::MouseButton::Left) {
            return true;
        }
        if crate::shell::select_terminal_word(&id, point.0, point.1) {
            begin_terminal_selection_drag(hwnd, &id, point, None);
            return true;
        }
    }
    let Some(webtag_key) = active_webtag_key_for_window(hwnd) else {
        return false;
    };
    match chrome_hit_for_window(hwnd, point) {
        Some(WindowsChromeHit::Command(command))
        | Some(WindowsChromeHit::CommandWithContext {
            command,
            context_menu: _,
        }) => {
            let command = command.double_click.as_deref().cloned().unwrap_or(command);
            invoke_chrome_command(&webtag_key, hwnd, point, command);
            true
        }
        Some(WindowsChromeHit::Caption) => unsafe {
            let _ = WindowsAndMessaging::SendMessageW(
                hwnd,
                WindowsAndMessaging::WM_NCLBUTTONDBLCLK,
                Some(WPARAM(WindowsAndMessaging::HTCAPTION as usize)),
                Some(LPARAM(0)),
            );
            true
        },
        Some(
            WindowsChromeHit::Chrome
            | WindowsChromeHit::FrameButton(_)
            | WindowsChromeHit::Focusable { .. },
        ) => true,
        None => false,
    }
}

/// A middle or right press, which only a terminal program can want.
#[cfg(feature = "shell-chrome")]
fn handle_terminal_button_down(
    hwnd: HWND,
    point: (i32, i32),
    button: crate::shell::MouseButton,
) -> bool {
    let Some(WindowsChromeHit::Focusable {
        id, click_command, ..
    }) = chrome_hit_for_window(hwnd, point)
    else {
        return false;
    };
    if !crate::shell::is_terminal_panel(&id)
        || !crate::shell::begin_terminal_mouse(&id, point.0, point.1, button)
    {
        return false;
    }
    unsafe {
        let _ = SetCapture(hwnd);
    }
    focus_host_panel(&id);
    focus_host_window(hwnd);
    if let (Some(command), Some(webtag_key)) = (click_command, active_webtag_key_for_window(hwnd)) {
        invoke_chrome_command(&webtag_key, hwnd, point, command);
    }
    true
}

#[cfg(feature = "shell-chrome")]
fn handle_terminal_button_up(button: crate::shell::MouseButton) -> bool {
    if !crate::shell::end_terminal_mouse(Some(button)) {
        return false;
    }
    // Losing capture ends the gesture, so it is kept while another button is down.
    if !crate::shell::terminal_mouse_held() {
        unsafe {
            let _ = ReleaseCapture();
        }
    }
    true
}

fn handle_chrome_right_up(hwnd: HWND, point: (i32, i32)) -> bool {
    let Some(webtag_key) = active_webtag_key_for_window(hwnd) else {
        return false;
    };
    if let Some(WindowsChromeHit::Focusable {
        context_menu: Some(command),
        ..
    }) = chrome_hit_for_window(hwnd, point)
    {
        invoke_chrome_command(&webtag_key, hwnd, point, command);
        return true;
    }
    if let Some(WindowsChromeHit::CommandWithContext {
        command: _,
        context_menu,
    }) = chrome_hit_for_window(hwnd, point)
    {
        invoke_chrome_command(&webtag_key, hwnd, point, context_menu);
        return true;
    }
    false
}

/// The host window's client width in logical (DIP) units - the value the
/// adaptive surface graph's size class expects (DIP: Compact `<600`, Regular
/// `>=600`; the sidebar expands from 820).
#[cfg(feature = "shell-chrome")]
fn window_logical_client_width(hwnd: HWND) -> f64 {
    // The strip Windows keeps of a minimized window is no width to lay out for.
    if is_minimized(hwnd) {
        return 0.0;
    }
    let mut client = RECT::default();
    if unsafe { WindowsAndMessaging::GetClientRect(hwnd, &mut client) }.is_err() {
        return 0.0;
    }
    let physical = (client.right - client.left).max(0) as f64;
    // A simulated device is shown at its fit scale, so its width comes out in device points.
    #[cfg(feature = "device-frame")]
    if let Some(scale) =
        crate::device_frame::device_frame_fit_scale(hwnd_handle(hwnd)).filter(|scale| *scale > 0.0)
    {
        return physical / scale;
    }
    let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) };
    let scale = if dpi == 0 { 1.0 } else { dpi as f64 / 96.0 };
    physical / scale
}

/// Returns the primary shell host's current client width even while the host
/// is still completing its first show. Shell state can be published after the
/// initial `WM_SIZE`; callers use this snapshot to make that startup ordering
/// converge without waiting for a user resize.
#[cfg(feature = "shell-chrome")]
pub(crate) fn primary_shell_logical_client_width() -> Option<f64> {
    let hwnd = primary_host_window_except(None)?;
    if is_native_framed_window(hwnd) || is_tray_popover(hwnd) {
        return None;
    }
    let width = window_logical_client_width(hwnd);
    (width > 0.0).then_some(width)
}

/// Reports the adaptive container width only from the primary shell host.
/// Every WebView2 controller starts with its own 1024px top-level parent; an
/// aside or a new aside-browser tab must not overwrite the real workspace
/// width while that temporary parent is created.
#[cfg(feature = "shell-chrome")]
fn report_shell_surface_width(hwnd: HWND) {
    let primary = PRIMARY_HOST_WINDOW
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|slot| *slot)
        .is_some_and(|window| window == hwnd_handle(hwnd));
    if !primary
        || is_native_framed_window(hwnd)
        || is_tray_popover(hwnd)
        || active_webtag_key_for_window(hwnd).is_none()
    {
        return;
    }
    // A window that is not on screen has not reached the size it will be shown
    // at, and size classes carry hysteresis: one early narrow measurement locks
    // Medium in, so the sidebar paints as an icon rail and visibly expands once
    // a real resize clears the boundary. Leaving the graph unseeded until then
    // costs nothing — the class falls back to Expanded, which is where a
    // desktop window lands anyway.
    // A minimized window keeps its workspace size; its empty client area
    // would re-run the main reconcile against a host it cannot see.
    if !is_window_visible(hwnd) || is_minimized(hwnd) {
        return;
    }
    let mut client = RECT::default();
    if unsafe { WindowsAndMessaging::GetClientRect(hwnd, &mut client) }.is_ok() {
        crate::shell::update_surface_portrait(
            (client.bottom - client.top) * 5 >= (client.right - client.left) * 6,
        );
    }
    crate::shell::update_surface_width(window_logical_client_width(hwnd));
}

pub fn find_webview_content_window(webtag: &WebTag) -> Option<WindowsWebViewContentWindow> {
    let hwnd = window_handle_for_key(webtag.key())?;
    let client = content_rect_for_window(hwnd, webtag.key());
    Some(WindowsWebViewContentWindow {
        window: hwnd_handle(hwnd),
        content_left: client.left,
        content_top: client.top,
        content_width: (client.right - client.left).max(0),
        content_height: (client.bottom - client.top).max(0),
        // Native component overlays map document rects with the same factor
        // the controller rasterizes at (`sync_webtag_content_bounds_to_rect`).
        scale: window_css_scale(hwnd),
    })
}

pub fn webview_window_snapshot(webtag: &WebTag) -> StdResult<WindowsWebViewWindowSnapshot> {
    let hwnd = window_handle_for_key(webtag.key()).ok_or_else(|| {
        WebViewError::WebView(format!("no window registered for {}", webtag.key()))
    })?;
    let content = content_rect_for_window(hwnd, webtag.key());
    let mut window = RECT::default();
    unsafe {
        WindowsAndMessaging::GetWindowRect(hwnd, &mut window)
            .map_err(|err| WebViewError::WebView(format!("GetWindowRect failed: {err}")))?;
    }
    let content_corner_radii = find_webview_handler(webtag)
        .filter(|handler| handler.is_composition_hosted())
        .map(|_| surface_clip_style(hwnd, webtag.key(), content).0)
        .unwrap_or([0; 4]);
    Ok(WindowsWebViewWindowSnapshot {
        window_id: hwnd_handle(hwnd) as usize,
        webtag_key: webtag.key().to_string(),
        visible: webtag_is_visible(webtag.key())
            && unsafe { WindowsAndMessaging::IsWindowVisible(hwnd).as_bool() },
        on_screen: webtag_content_is_shown(webtag.key())
            && unsafe { WindowsAndMessaging::IsWindowVisible(hwnd).as_bool() },
        window_left: window.left,
        window_top: window.top,
        window_width: (window.right - window.left).max(0),
        window_height: (window.bottom - window.top).max(0),
        content_left: content.left,
        content_top: content.top,
        content_width: (content.right - content.left).max(0) as u32,
        content_height: (content.bottom - content.top).max(0) as u32,
        content_corner_radii,
    })
}

pub fn set_webview_pull_down_refreshing(webtag: &WebTag, refreshing: bool) -> bool {
    let Some(hwnd) = window_handle_for_key(webtag.key()) else {
        return false;
    };
    if unsafe { WindowsAndMessaging::GetWindowThreadProcessId(hwnd, None) }
        == unsafe { GetCurrentThreadId() }
    {
        // Already on the window thread (a refresh key, the context menu):
        // start now, so a repeat that follows sees the refresh running.
        set_webtag_pull_down_refreshing_on_window(webtag.key(), refreshing);
        return true;
    }
    let webtag_key = webtag.key().to_string();
    post_to_window_thread(
        hwnd_handle(hwnd),
        Box::new(move || set_webtag_pull_down_refreshing_on_window(&webtag_key, refreshing)),
    )
}

fn set_webtag_pull_down_refreshing_on_window(webtag_key: &str, refreshing: bool) {
    if !refreshing {
        crate::refresh_bar::stop(webtag_key);
        return;
    }
    let Some(hwnd) = window_handle_for_key(webtag_key) else {
        #[cfg(feature = "components")]
        crate::pull_to_refresh::pull_ended(webtag_key);
        return;
    };
    // The page never moves for a refresh: the bar is laid over its top edge.
    if crate::refresh_bar::start(
        hwnd,
        webtag_key,
        page_on_screen(hwnd, webtag_key),
        refresh_bar_color(webtag_key),
    ) {
        let rect = content_rect_for_window(hwnd, webtag_key);
        let (radii, _) = surface_clip_style(hwnd, webtag_key, rect);
        place_refresh_bar(hwnd, webtag_key, rect, radii);
    }
    #[cfg(feature = "components")]
    crate::pull_to_refresh::pull_ended(webtag_key);
}

/// Shows a pull `share` of the way to the trigger on the page's bar; `None` takes it down.
pub(crate) fn show_page_pull(webtag_key: &str, share: Option<f32>) {
    let Some(hwnd) = window_handle_for_key(webtag_key) else {
        return;
    };
    let webtag_key = webtag_key.to_string();
    let show = move || {
        let Some(share) = share else {
            crate::refresh_bar::cancel_pull(&webtag_key);
            return;
        };
        let Some(hwnd) = window_handle_for_key(&webtag_key) else {
            return;
        };
        if crate::refresh_bar::show_pull(hwnd, &webtag_key, share, refresh_bar_color(&webtag_key)) {
            let rect = content_rect_for_window(hwnd, &webtag_key);
            let (radii, _) = surface_clip_style(hwnd, &webtag_key, rect);
            place_refresh_bar(hwnd, &webtag_key, rect, radii);
        }
    };
    if unsafe { WindowsAndMessaging::GetWindowThreadProcessId(hwnd, None) }
        == unsafe { GetCurrentThreadId() }
    {
        show();
    } else {
        post_to_window_thread(hwnd_handle(hwnd), Box::new(show));
    }
}

/// A refresh is running on the page (started, not yet stopped).
#[cfg(feature = "components")]
pub(crate) fn is_pull_down_refreshing(webtag: &WebTag) -> bool {
    crate::refresh_bar::is_refreshing(webtag.key())
}

fn place_refresh_bar(hwnd: HWND, webtag_key: &str, rect: RECT, radii: [i32; 4]) {
    if !crate::refresh_bar::has_bar(webtag_key) {
        return;
    }
    // The bar is a child of `hwnd`, so only its thread may create or move it.
    if unsafe { WindowsAndMessaging::GetWindowThreadProcessId(hwnd, None) }
        != unsafe { GetCurrentThreadId() }
    {
        let handle = hwnd_handle(hwnd);
        let webtag_key = webtag_key.to_string();
        let _ = post_to_window_thread(
            handle,
            Box::new(move || place_refresh_bar(hwnd_from_handle(handle), &webtag_key, rect, radii)),
        );
        return;
    }
    crate::refresh_bar::place(
        hwnd,
        webtag_key,
        rect,
        window_css_scale(hwnd),
        [radii[0], radii[1]],
    );
}

fn page_on_screen(hwnd: HWND, webtag_key: &str) -> bool {
    webtag_is_visible(webtag_key)
        && is_window_visible(hwnd)
        && !is_minimized(hwnd)
        && window_handle_for_key(webtag_key) == Some(hwnd)
}

/// The host accent in the refreshing page's pinned scheme.
#[cfg(feature = "runtime")]
fn refresh_bar_color(webtag_key: &str) -> Option<u32> {
    let dark = webtag_for_key(webtag_key)
        .and_then(|tag| {
            let app = lxapp::try_get(&tag.extract_appid())?;
            let page = tag
                .page_instance_id()
                .and_then(|id| app.get_page_by_instance_id_str(id));
            Some(
                page.map_or_else(
                    || app.appearance_state().resolved,
                    |page| app.appearance_of(&page),
                )
                .is_dark(),
            )
        })
        .unwrap_or_else(lxapp::host_appearance_dark);
    let [r, g, b, _] = lxapp::theme::host_role(lingxia_theme::Role::Accent, dark)?.0;
    Some(u32::from_be_bytes([0, r, g, b]))
}

#[cfg(not(feature = "runtime"))]
fn refresh_bar_color(_webtag_key: &str) -> Option<u32> {
    None
}

pub fn show_webview_window(webtag: &WebTag, title: &str, activate: bool) -> StdResult<()> {
    // Route through the replacing variant's host pick (visible sibling →
    // registered window → primary host → own parent window): the shell owns
    // exactly one workspace window, and presenting straight onto the
    // webview's own parent here was how activating an lxapp whose open
    // region was already Main popped a duplicate shell window.
    show_webview_window_replacing(webtag, title, activate, Vec::new())
}

pub fn show_webview_window_with_content_size(
    webtag: &WebTag,
    title: &str,
    activate: bool,
    width: Option<i32>,
    height: Option<i32>,
) -> StdResult<()> {
    show_webview_window_with_chrome(webtag, title, activate, width, height, false)
}

/// `full_chrome` keeps the system window controls while the page runs to the
/// window edge; the runtime owns a drag strip across the top and publishes its
/// height to the page, so a page that does nothing still cannot leave the user
/// unable to move the window.
pub fn show_webview_window_with_chrome(
    webtag: &WebTag,
    title: &str,
    activate: bool,
    width: Option<i32>,
    height: Option<i32>,
    full_chrome: bool,
) -> StdResult<()> {
    if width.is_some_and(|w| w <= 0) || height.is_some_and(|h| h <= 0) {
        return Err(WebViewError::WebView("invalid window content size".into()));
    }
    let handler = find_webview_handler(webtag).ok_or_else(|| handler_not_ready(webtag))?;
    let window = handler.native_view().window;
    let webtag = webtag.clone();
    let title = title.to_owned();
    run_on_window_thread_sync(window, move || {
        let hwnd = hwnd_from_handle(window);
        let handler = find_webview_handler(&webtag)
            .filter(|handler| handler.native_view().window == window)
            .ok_or_else(|| handler_not_ready(&webtag))?;
        // A hidden page keeps its frame registration. A new page's hidden parent has none.
        let presented = is_native_framed_window(hwnd) || is_full_chrome_window(hwnd);
        set_native_framed_window(hwnd, !full_chrome);
        set_full_chrome_window(hwnd, full_chrome);
        if full_chrome {
            apply_full_chrome_window_frame(hwnd)?;
        } else {
            apply_native_window_frame(hwnd)?;
        }
        set_window_handle(webtag.key(), hwnd);
        set_host_active_webtag(hwnd, webtag.key());
        if !is_tray_popover(hwnd) {
            use workspace::PagePlacement;
            if presented && is_minimized(hwnd) {
                first_window::restore_page(hwnd);
            }
            let on_screen = !unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL) }.is_invalid();
            match workspace::page_placement(presented, on_screen, width, height) {
                PagePlacement::Open(width, height) => {
                    let frame = webview_window_snapshot(&webtag)?;
                    place_window(hwnd, window_size_for_content(&frame, width, height), None)?;
                }
                PagePlacement::Keep => {}
                PagePlacement::Recover => {
                    let frame = webview_window_snapshot(&webtag)?;
                    place_window(
                        hwnd,
                        (frame.window_width, frame.window_height),
                        Some((frame.window_left, frame.window_top)),
                    )?;
                }
            }
        }
        sync_window_layout(hwnd);
        first_window::show_page(&handler, &title, activate)?;
        mark_active(&webtag);
        notify_webtag_visibility(webtag.key(), true);
        Ok(())
    })
    .map_err(WebViewError::WebView)?
}

/// Laying out and retiring controllers wait on other threads, and the UI thread
/// handles sent messages meanwhile: a relaunch can destroy this page and present
/// its successor before the present resumes. Its tail must then not reshow the
/// old host or hide the successor's as a duplicate. Nor may it put away the page
/// another thread presented in `host` since; that page keeps the host, and this one goes.
fn abandon_outlived_present(webtag: &WebTag, host: HWND) -> bool {
    let closed = find_webview_handler(webtag).is_none();
    if !closed && active_webtag_key_for_window(host).as_deref() == Some(webtag.key()) {
        return false;
    }
    let why = if closed {
        "the page closed"
    } else {
        "another page took its place"
    };
    log::info!(
        "abandoning the present of {}: {why} meanwhile",
        webtag.key()
    );
    if !closed {
        put_away_overtaken_page(webtag, host);
    }
    true
}

/// Hides `webtag` again, which may have shown itself after its successor in `host` hid it.
fn put_away_overtaken_page(webtag: &WebTag, host: HWND) {
    let shown_elsewhere = window_handle_for_key(webtag.key())
        .is_some_and(|window| window != host && is_window_visible(window));
    if shown_elsewhere || webtag_is_registered_panel(webtag.key()) {
        return;
    }
    if let Some(handler) = find_webview_handler(webtag) {
        let _ = handler.set_content_visible(false);
        notify_webtag_visibility(webtag.key(), false);
    }
}

/// Retires a controller registered into `host` while its new main `webtag` was being laid out.
/// False when that present is outlived.
fn converge_on_group_main(webtag: &WebTag, host: HWND) -> bool {
    if abandon_outlived_present(webtag, host) {
        return false;
    }
    retire_other_group_main_controllers(host, webtag.key(), &[]);
    if abandon_outlived_present(webtag, host) {
        return false;
    }
    // A present that stopped meanwhile can have registered this page on its own window.
    set_window_handle(webtag.key(), host);
    true
}

fn popover_for(webtag: &WebTag) -> Option<HWND> {
    #[cfg(feature = "runtime")]
    if crate::tray_icon::owns_popover(&webtag.extract_appid()) {
        return tray_popover_window_handle().map(hwnd_from_handle);
    }
    let _ = webtag;
    None
}

fn workspace_parent(
    webtag: &WebTag,
    workspace: Option<HWND>,
    parent: WindowsWebViewNativeView,
) -> StdResult<WindowsWebViewNativeView> {
    match workspace::main_window(
        workspace.map(hwnd_handle),
        parent.window,
        TRAY_POPOVER_HWND.load(Ordering::Relaxed),
    ) {
        Some(window) => Ok(WindowsWebViewNativeView { window }),
        None => create_webview_parent_window(webtag),
    }
}

fn show_webview_window_replacing(
    webtag: &WebTag,
    title: &str,
    activate: bool,
    hide_webtags: Vec<WebTag>,
) -> StdResult<()> {
    let handler = find_webview_handler(webtag).ok_or_else(|| handler_not_ready(webtag))?;
    let target = if let Some(popover) = popover_for(webtag) {
        popover
    } else {
        let workspace = the_workspace_or(
            device_framed_host_window()
                .or_else(|| stable_host_for_replacement(webtag, &hide_webtags))
                .or_else(|| {
                    window_handle_for_key(webtag.key()).filter(|hwnd| is_live_host_window(*hwnd))
                })
                .or_else(|| primary_host_window_except(None)),
        );
        hwnd_from_handle(workspace_parent(webtag, workspace, handler.native_view())?.window)
    };
    prepare_shell_window_for_presentation(target)?;
    #[cfg(feature = "shell-chrome")]
    crate::shell::prime_lxapp_shell_layout(webtag, window_logical_client_width(target));
    let title = to_wide(title);
    unsafe {
        let _ = WindowsAndMessaging::SetWindowTextW(target, PCWSTR(title.as_ptr()));
    }

    let previous = active_webtag_key_for_window(target);
    let mut hide_webtags = hide_webtags;
    if let Some(previous) = previous.as_deref()
        && previous != webtag.key()
        && !webtag_is_registered_panel(previous)
        && !hide_webtags.iter().any(|hidden| hidden.key() == previous)
        && let Some(previous) = webtag_for_key(previous)
    {
        // A cold lxapp open reaches this replace path asynchronously. Its
        // caller cannot know which workspace main is still presented, so
        // always include the target host's outgoing controller explicitly.
        hide_webtags.push(previous);
    }
    let already_active =
        previous.as_deref() == Some(webtag.key()) && webtag_is_visible(webtag.key());
    log::debug!(
        "Windows replace present host={} target={} previous={previous:?} already_active={already_active}",
        hwnd_handle(target),
        webtag.key()
    );
    if already_active {
        // Logical visibility is accepted presentation state, not a native
        // controller query. A delayed WebView2/host transition can therefore
        // leave an old page exposed even while this page is still registered
        // active. Converge the physical group before returning from the fast
        // path, just as the full replacement path does.
        set_window_handle(webtag.key(), target);
        retire_other_group_main_controllers(target, webtag.key(), &hide_webtags);
        sync_window_layout(target);
        handler.set_content_visible(true)?;
        mark_active(webtag);
        notify_webtag_visibility(webtag.key(), true);
        // The deleted direct-show path unconditionally surfaced and (with
        // activate) foregrounded the window; a re-open of the already-active
        // page must still do both, and still converge stray duplicates.
        let _ = show_replaced_host(webtag, target, activate);
        hide_other_workspace_windows(target);
        #[cfg(feature = "shell-chrome")]
        crate::shell::uncover_lxapp_main(webtag);
        return Ok(());
    }

    let inherited_layout = previous
        .as_deref()
        .map(current_window_layout)
        .filter(|layout| !layout.is_empty());
    let target_has_layout = !current_window_layout(webtag.key()).is_empty();
    if webtag_is_visible(webtag.key()) {
        handler.set_content_visible(false)?;
    }
    // See the matching group-main path above: outgoing visibility must be
    // resolved by the caller before a cross-thread host layout can ask that
    // same caller's controller to hide synchronously.
    retire_other_group_main_controllers(target, webtag.key(), &hide_webtags);
    set_window_handle(webtag.key(), target);
    set_host_active_webtag(target, webtag.key());
    set_primary_host_window(target);
    let inherited = if target_has_layout {
        false
    } else if let Some(layout) = inherited_layout {
        set_webview_window_layout(webtag, layout).is_ok()
    } else {
        false
    };
    if !inherited {
        sync_window_layout(target);
    }
    // The incoming layout may have the same content bounds as the outgoing
    // one (browser address bar and lxapp navbar are both one row tall), so the
    // bounds cache does not trigger a repaint. Paint the final active chrome
    // before revealing the incoming controller; otherwise one desktop frame
    // combines new page content with the old tab/address chrome.
    repaint_window_now(target);
    handler.set_content_visible(true)?;
    if !converge_on_group_main(webtag, target) {
        return Ok(());
    }

    show_replaced_host(webtag, target, activate)?;

    mark_active(webtag);
    // Only the host stays hidden: the reveal waits on this page's `onReady`, which waits on its
    // `onShow`.
    notify_webtag_visibility(webtag.key(), true);
    hide_other_workspace_windows(target);
    #[cfg(feature = "shell-chrome")]
    crate::shell::uncover_lxapp_main(webtag);
    Ok(())
}

fn show_replaced_host(webtag: &WebTag, host: HWND, activate: bool) -> StdResult<()> {
    first_window::show_host(webtag, host, || {
        let answers = take_act_outside();
        let activate = activate && shown_window_comes_forward(host);
        if !answers && (is_window_visible(host) && !activate || stays_away(host)) {
            return Ok(());
        }
        if answers || is_minimized(host) {
            restore_and_focus_host_window(hwnd_handle(host));
            return Ok(());
        }
        let mut flags = WindowsAndMessaging::SWP_NOMOVE
            | WindowsAndMessaging::SWP_NOSIZE
            | WindowsAndMessaging::SWP_SHOWWINDOW;
        if !activate || cover::front_of(host) != host {
            flags |= WindowsAndMessaging::SWP_NOACTIVATE;
        }
        unsafe {
            WindowsAndMessaging::SetWindowPos(host, None, 0, 0, 0, 0, flags)
                .map_err(|err| WebViewError::WebView(format!("SetWindowPos failed: {err}")))?;
        }
        if activate {
            put_in_front(host);
        }
        Ok(())
    })
    .map(|_| ())
}

/// Enforces the physical half of the workspace invariant: a shared host has
/// exactly one non-panel WebView main. Registry state cannot prove controller
/// visibility, so presentation paths retire every competing controller
/// unconditionally. Attached asides are deliberately excluded.
fn retire_other_group_main_controllers(host: HWND, active_key: &str, explicitly_hidden: &[WebTag]) {
    let mut candidates = explicitly_hidden.to_vec();
    let stand_in = SHOWN_STAND_INS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(shown_in, _)| *shown_in == host.0 as isize)
        .map(|(_, key)| key.clone());
    for candidate in lingxia_webview::platform::windows::list_content_webtags() {
        if candidate.key() == active_key
            || stand_in.as_deref() == Some(candidate.key())
            || webtag_is_registered_panel(candidate.key())
            || window_handle_for_key(candidate.key()) != Some(host)
            || candidates
                .iter()
                .any(|existing| existing.key() == candidate.key())
        {
            continue;
        }
        candidates.push(candidate);
    }

    for hidden in candidates {
        if hidden.key() == active_key || webtag_is_registered_panel(hidden.key()) {
            continue;
        }
        log::debug!(
            "retiring competing Windows group-main controller host={} active={} hidden={}",
            hwnd_handle(host),
            active_key,
            hidden.key()
        );
        if let Some(hidden_handler) = find_webview_handler(&hidden) {
            let _ = hidden_handler.set_content_visible(false);
            let native = hwnd_from_handle(hidden_handler.native_view().window);
            if native != host {
                // Park hidden controllers under their durable parent before a
                // shared host can be destroyed. DestroyWindow recursively
                // tears down composition children, which WebView2 cannot bind
                // back to another root target afterward.
                if let Err(err) = hidden_handler.set_parent_window(hwnd_handle(native)) {
                    log::debug!(
                        "Failed to park hidden Windows WebView {}: {err}",
                        hidden.key()
                    );
                }
                set_window_handle(hidden.key(), native);
                if is_window_visible(native) {
                    unsafe {
                        let _ = WindowsAndMessaging::SetWindowPos(
                            native,
                            None,
                            0,
                            0,
                            0,
                            0,
                            WindowsAndMessaging::SWP_NOMOVE
                                | WindowsAndMessaging::SWP_NOSIZE
                                | WindowsAndMessaging::SWP_NOZORDER
                                | WindowsAndMessaging::SWP_NOACTIVATE
                                | WindowsAndMessaging::SWP_HIDEWINDOW,
                        );
                    }
                }
            }
        }
        notify_webtag_visibility(hidden.key(), false);
    }
}

pub fn navigate_webview_window(
    webtag: &WebTag,
    title: &str,
    activate: bool,
    animation: WindowsNavAnimation,
    wanted: &dyn Fn() -> bool,
) -> StdResult<()> {
    // A device-framed host presents its pages inside one fixed simulator
    // silhouette (`present_webview_in_active_group`) rather than as separate
    // top-level windows. Route navigation through that group present so it keeps
    // the frame, its corner overlays, and the group-main restore target — the
    // replace path below reparents the page into its own native window and
    // reasserts a plain shell frame, which escapes the device frame entirely
    // (the show path already branches this way; navigation must match).
    if let Some(host) = popover_for(webtag).or_else(preferred_workspace_host) {
        if window_is_device_framed(host) {
            set_primary_host_window(host);
            return navigate_with_snapshot_slide(host, animation, wanted, || {
                present_webview_in_active_group(webtag)
            });
        }
        // Desktop (non-framed) shell: same slide over the replace-path swap —
        // the content area animates while the sidebar/top-bar chrome stays put.
        return navigate_with_snapshot_slide(host, animation, wanted, || {
            show_webview_window_replacing(webtag, title, activate, normal_group_webtags(webtag))
        });
    }
    let _ = animation;
    if !wanted() {
        return Ok(());
    }
    show_webview_window_replacing(webtag, title, activate, normal_group_webtags(webtag))
}

/// Runs a navigation present under the page-transition animation when
/// `animation` asks for one. Forward/backward play the 300ms horizontal slide
/// iOS/Android have; everything else (redirect, switchTab, reLaunch) — and any
/// state the slide can't serve (host hidden, no outgoing page, capture failure)
/// — is the plain instant present.
///
/// WebView2 cannot be animated directly: a controller whose bounds move
/// off-screen stops compositing and shows blank white for the whole slide. So
/// the transition works iOS-snapshot style, inverted for that constraint: the
/// *outgoing* page is captured (`CapturePreview` — sees only the webview's own
/// composition, unoccluded), mounted as a layered overlay above the live
/// content, the destination is presented at rest underneath (where it paints
/// correctly), and the overlay slides off to reveal it. Because the overlay is
/// an image, this also covers the same-WebView case (re-navigating to the page
/// you are already on — pages are keyed by path, so the one live WebView is
/// reused; iOS handles it with `performSameWebViewAnimation`).
fn navigate_with_snapshot_slide(
    host: HWND,
    animation: WindowsNavAnimation,
    wanted: &dyn Fn() -> bool,
    present: impl FnOnce() -> StdResult<()>,
) -> StdResult<()> {
    #[cfg(feature = "components")]
    {
        let slide = matches!(
            animation,
            WindowsNavAnimation::Forward | WindowsNavAnimation::Backward
        ) && is_window_visible(host)
            && !is_minimized(host);
        // The swap happens under a capture of the window, so the new title and the new page
        // reach the screen together; a slide then starts from there.
        if is_window_visible(host) && !is_minimized(host) {
            cover_swap(std::time::Duration::ZERO);
        }
        if slide
            && let Some(prev_key) = active_webtag_key_for_window(host)
            && !webtag_is_registered_panel(&prev_key)
            && webtag_is_visible(&prev_key)
            && prepare_nav_snapshot_slide(
                host,
                &prev_key,
                matches!(animation, WindowsNavAnimation::Forward),
            )
        {
            // A back taken while this push captured the outgoing page has shown that page
            // already; swapping now would hide it under a page that is gone.
            if !wanted() {
                finish_nav_snapshot_slide(host);
                swap_presented();
                return Ok(());
            }
            // The snapshot overlay now covers the content region, so the swap
            // underneath is invisible; the slide reveals its result.
            let result = present();
            swap_presented();
            if result.is_ok() {
                start_nav_snapshot_slide(host);
            } else {
                finish_nav_snapshot_slide(host);
            }
            return result;
        }
        if !wanted() {
            swap_presented();
            return Ok(());
        }
        let result = present();
        swap_presented();
        result
    }
    #[cfg(not(feature = "components"))]
    {
        let _ = (host, animation);
        if !wanted() {
            return Ok(());
        }
        present()
    }
}

/// A navigation snapshot overlay mid-slide. The layered window stays FIXED
/// over the content rect — each frame shifts the image *inside* it, leaving
/// the vacated strip transparent — so the outgoing page stays clipped to the
/// device frame's screen area (moving the window itself would slide the image
/// out across the bezel and the desktop).
///
/// For smooth frames the source is a persistent double-width DIB (one half the
/// snapshot, the other fully transparent, ordered by direction); each tick just
/// re-presents the window from a shifted source offset — no per-frame pixel
/// copies or GDI object churn.
#[cfg(feature = "components")]
struct NavSnapshotSlide {
    overlay: isize,
    origin: POINT,
    width: i32,
    height: i32,
    /// Memory DC holding the double-width source bitmap, host-thread only.
    source_dc: isize,
    source_bitmap: isize,
    source_old_bitmap: isize,
    /// The overlay's own pixels, composed from the source each frame.
    frame: NavSlideFrame,
    /// The screen's corners, clipped out of every frame.
    radii: [i32; 4],
    forward: bool,
    started: Option<Instant>,
}

#[cfg(feature = "components")]
#[derive(Clone, Copy)]
struct NavSlideFrame {
    dc: isize,
    bitmap: isize,
    old_bitmap: isize,
    bits: usize,
}

#[cfg(feature = "components")]
fn nav_snapshot_slides() -> &'static Mutex<HashMap<isize, NavSnapshotSlide>> {
    NAV_SNAPSHOT_SLIDES.get_or_init(|| Mutex::new(HashMap::new()))
}

#[cfg(feature = "components")]
fn lock_nav_snapshot_slides() -> MutexGuard<'static, HashMap<isize, NavSnapshotSlide>> {
    let slides = nav_snapshot_slides();
    match slides.lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            log::error!("nav snapshot slide registry was poisoned; recovering lifecycle state");
            slides.clear_poison();
            poisoned.into_inner()
        }
    }
}

/// Captures the outgoing page and mounts it as a layered overlay covering its
/// on-screen rect. Returns `false` (no overlay, caller falls back to the
/// instant swap) when the capture or the overlay can't be produced.
#[cfg(feature = "components")]
fn prepare_nav_snapshot_slide(host: HWND, prev_key: &str, forward: bool) -> bool {
    // A slide still in flight (fast repeated taps): settle it first so its
    // overlay never lingers.
    finish_nav_snapshot_slide(host);

    let Some(handler) = webtag_for_key(prev_key).and_then(|tag| find_webview_handler(&tag)) else {
        return false;
    };
    // A GPU page hands its frame over as pixels; a WebView only as a PNG.
    let captured = handler.capture_rgba().map(|frame| {
        frame.and_then(|(width, height, pixels)| {
            image::RgbaImage::from_raw(width, height, pixels)
                .ok_or_else(|| WebViewError::WebView("capture size mismatch".into()))
        })
    });
    let captured = captured.unwrap_or_else(|| {
        handler.capture_png().and_then(|png| {
            image::load_from_memory(&png)
                .map(|decoded| decoded.into_rgba8())
                .map_err(|err| WebViewError::WebView(err.to_string()))
        })
    });
    let mut rgba = match captured {
        Ok(rgba) => rgba,
        Err(err) => {
            log::debug!("nav slide: capture failed, navigating without animation: {err}");
            return false;
        }
    };
    let rect = content_rect_for_window(host, prev_key);
    // A GPU page on a simulated device captures at the device's pixels, not the shown size.
    let (shown_width, shown_height) = (
        (rect.right - rect.left).max(0) as u32,
        (rect.bottom - rect.top).max(0) as u32,
    );
    if shown_width > 0
        && shown_height > 0
        && (rgba.width(), rgba.height()) != (shown_width, shown_height)
    {
        rgba = image::imageops::resize(
            &rgba,
            shown_width,
            shown_height,
            image::imageops::FilterType::Triangle,
        );
    }
    let (width, height) = (rgba.width() as i32, rgba.height() as i32);
    if width <= 0 || height <= 0 {
        return false;
    }
    // Premultiplied BGRA, as UpdateLayeredWindow's AC_SRC_ALPHA expects.
    let pixels: Vec<u32> = rgba
        .as_raw()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            let (r, g, b, a) = (p[0] as u32, p[1] as u32, p[2] as u32, p[3] as u32);
            if a == 255 {
                return 0xff00_0000 | (r << 16) | (g << 8) | b;
            }
            let pm = |c: u32| c * a / 255;
            (a << 24) | (pm(r) << 16) | (pm(g) << 8) | pm(b)
        })
        .collect();

    // A capture is unclipped and the overlay is its own window: each frame takes the live
    // surface's rounded corners, fixed to the screen while the image slides under them.
    let radii = surface_clip_style(host, prev_key, rect).0;
    let mut origin = POINT {
        x: rect.left,
        y: rect.top,
    };
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(host, &mut origin);
    }

    // Window creation must happen on the host's own thread — a helper window
    // created on a non-pumping thread wedges every later cross-thread
    // SetWindowPos over the owner group.
    let host_handle = hwnd_handle(host);
    let owner_thread = unsafe { WindowsAndMessaging::GetWindowThreadProcessId(host, None) };
    if owner_thread != 0 && owner_thread != unsafe { GetCurrentThreadId() } {
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let posted = post_to_window_thread(
            host_handle,
            Box::new(move || {
                let mounted = mount_nav_snapshot_overlay(
                    hwnd_from_handle(host_handle),
                    origin,
                    width,
                    height,
                    pixels,
                    forward,
                    radii,
                );
                let _ = done_tx.send(mounted);
            }),
        );
        return posted
            && done_rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap_or(false);
    }
    mount_nav_snapshot_overlay(host, origin, width, height, pixels, forward, radii)
}

/// Creates the layered overlay window on the host thread, uploads the snapshot
/// pixels, and registers the pending slide. The overlay sits directly above the
/// host in z-order — below the status-bar/tab-bar overlays, so persistent
/// chrome stays fixed while the page image slides beneath it.
#[cfg(feature = "components")]
fn mount_nav_snapshot_overlay(
    host: HWND,
    origin: POINT,
    width: i32,
    height: i32,
    pixels: Vec<u32>,
    forward: bool,
    radii: [i32; 4],
) -> bool {
    static NAV_OVERLAY_CLASS: OnceLock<()> = OnceLock::new();
    NAV_OVERLAY_CLASS.get_or_init(|| {
        let class = WNDCLASSW {
            lpfnWndProc: Some(nav_overlay_proc),
            lpszClassName: w!("LingXiaNavSlideOverlay"),
            ..Default::default()
        };
        unsafe {
            WindowsAndMessaging::RegisterClassW(&class);
        }
    });

    let overlay = unsafe {
        WindowsAndMessaging::CreateWindowExW(
            WindowsAndMessaging::WS_EX_LAYERED
                | WindowsAndMessaging::WS_EX_TRANSPARENT
                | WindowsAndMessaging::WS_EX_NOACTIVATE
                | WindowsAndMessaging::WS_EX_TOOLWINDOW,
            w!("LingXiaNavSlideOverlay"),
            PCWSTR::null(),
            WS_POPUP,
            origin.x,
            origin.y,
            width,
            height,
            Some(host),
            None,
            LibraryLoader::GetModuleHandleW(None)
                .ok()
                .map(|module| HINSTANCE(module.0)),
            None,
        )
    };
    let Ok(overlay) = overlay else {
        return false;
    };

    // Build the persistent double-width source: [snapshot | transparent] for a
    // forward slide (image exits left), [transparent | snapshot] for backward.
    // Frames then only move the UpdateLayeredWindow source offset within it.
    let Some((source_dc, source_bitmap, source_old_bitmap)) =
        create_nav_snapshot_source(width, height, &pixels, forward)
    else {
        unsafe {
            let _ = WindowsAndMessaging::DestroyWindow(overlay);
        }
        return false;
    };
    let Some(frame) = create_nav_slide_dib(width, height) else {
        release_nav_snapshot_source(source_dc, source_bitmap, source_old_bitmap);
        unsafe {
            let _ = WindowsAndMessaging::DestroyWindow(overlay);
        }
        return false;
    };
    let start_src_x = if forward { 0 } else { width };
    let presented = present_nav_snapshot_frame(
        overlay,
        origin,
        width,
        height,
        hdc_from_handle(source_dc),
        frame,
        radii,
        start_src_x,
    );
    if !presented {
        release_nav_snapshot_source(source_dc, source_bitmap, source_old_bitmap);
        release_nav_snapshot_source(frame.dc, frame.bitmap, frame.old_bitmap);
        unsafe {
            let _ = WindowsAndMessaging::DestroyWindow(overlay);
        }
        return false;
    }
    unsafe {
        // Directly above the host, below the windows already over it (the
        // status bar and tab bar overlays, which must stay fixed on top):
        // `SetWindowPos` inserts *below* the window it is given, so that is the
        // window above the host, not the host itself.
        let above = WindowsAndMessaging::GetWindow(host, WindowsAndMessaging::GW_HWNDPREV).ok();
        let mut flags = WindowsAndMessaging::SWP_NOMOVE
            | WindowsAndMessaging::SWP_NOSIZE
            | WindowsAndMessaging::SWP_NOACTIVATE
            | WindowsAndMessaging::SWP_SHOWWINDOW;
        if above == Some(overlay) {
            flags |= WindowsAndMessaging::SWP_NOZORDER;
        }
        let _ = WindowsAndMessaging::SetWindowPos(
            overlay,
            Some(above.unwrap_or(WindowsAndMessaging::HWND_TOP)),
            0,
            0,
            0,
            0,
            flags,
        );
        // The caller swaps pages next; a GPU page hides on its own thread at once, so the
        // overlay must be composed first or a blank frame shows between them.
        let _ = windows::Win32::Graphics::Dwm::DwmFlush();
    }

    let previous = lock_nav_snapshot_slides().insert(
        hwnd_handle(host),
        NavSnapshotSlide {
            overlay: hwnd_handle(overlay),
            origin,
            width,
            height,
            source_dc,
            source_bitmap,
            source_old_bitmap,
            frame,
            radii,
            forward,
            started: None,
        },
    );
    if let Some(previous) = previous {
        unsafe {
            let _ = WindowsAndMessaging::DestroyWindow(hwnd_from_handle(previous.overlay));
        }
        release_nav_snapshot_source(
            previous.source_dc,
            previous.source_bitmap,
            previous.source_old_bitmap,
        );
        let frame = previous.frame;
        release_nav_snapshot_source(frame.dc, frame.bitmap, frame.old_bitmap);
    }
    true
}

/// Builds the double-width (2w × h) source DIB + memory DC for a slide.
/// Returns `(dc, bitmap, old_bitmap)` as handles owned by the slide state.
#[cfg(feature = "components")]
fn create_nav_snapshot_source(
    width: i32,
    height: i32,
    pixels: &[u32],
    forward: bool,
) -> Option<(isize, isize, isize)> {
    let source = create_nav_slide_dib(width * 2, height)?;
    let (w, sw) = (width as usize, width as usize * 2);
    // SAFETY: the DIB holds `sw × height` pixels and lives until the slide releases it.
    let dst =
        unsafe { std::slice::from_raw_parts_mut(source.bits as *mut u32, sw * height as usize) };
    let image_col = if forward { 0 } else { w };
    for y in 0..height as usize {
        let src_row = y * w;
        if src_row + w <= pixels.len() {
            dst[y * sw + image_col..y * sw + image_col + w]
                .copy_from_slice(&pixels[src_row..src_row + w]);
        }
    }
    Some((source.dc, source.bitmap, source.old_bitmap))
}

/// A zeroed top-down 32-bit DIB selected into its own memory DC.
#[cfg(feature = "components")]
fn create_nav_slide_dib(width: i32, height: i32) -> Option<NavSlideFrame> {
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }
        let dc = CreateCompatibleDC(Some(screen));
        if dc.is_invalid() {
            let _ = ReleaseDC(None, screen);
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let _ = ReleaseDC(None, screen);
        let Ok(bitmap) = bitmap else {
            let _ = DeleteDC(dc);
            return None;
        };
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(dc);
            return None;
        }
        let old_bitmap = SelectObject(dc, HGDIOBJ(bitmap.0));
        std::slice::from_raw_parts_mut(bits.cast::<u32>(), (width * height) as usize).fill(0);
        Some(NavSlideFrame {
            dc: dc.0 as isize,
            bitmap: bitmap.0 as isize,
            old_bitmap: old_bitmap.0 as isize,
            bits: bits as usize,
        })
    }
}

#[cfg(feature = "components")]
fn hdc_from_handle(handle: isize) -> HDC {
    HDC(handle as *mut c_void)
}

/// Presents one slide frame: copies the source at horizontal offset `src_x` into the fixed
/// overlay's frame, clips the screen's corners out of it, and re-blends the overlay.
#[cfg(feature = "components")]
#[allow(clippy::too_many_arguments)]
fn present_nav_snapshot_frame(
    overlay: HWND,
    origin: POINT,
    width: i32,
    height: i32,
    source_dc: HDC,
    frame: NavSlideFrame,
    radii: [i32; 4],
    src_x: i32,
) -> bool {
    let frame_dc = hdc_from_handle(frame.dc);
    unsafe {
        if BitBlt(
            frame_dc,
            0,
            0,
            width,
            height,
            Some(source_dc),
            src_x,
            0,
            SRCCOPY,
        )
        .is_err()
        {
            return false;
        }
        let _ = windows::Win32::Graphics::Gdi::GdiFlush();
        // SAFETY: the frame DIB holds `width × height` pixels and outlives this call.
        let pixels =
            std::slice::from_raw_parts_mut(frame.bits as *mut u32, (width * height) as usize);
        apply_corner_alpha_mask(pixels, width, height, radii);
    }
    let size = SIZE {
        cx: width,
        cy: height,
    };
    let src_origin = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    unsafe {
        WindowsAndMessaging::UpdateLayeredWindow(
            overlay,
            None,
            Some(&origin),
            Some(&size),
            Some(frame_dc),
            Some(&src_origin),
            COLORREF(0),
            Some(&blend),
            WindowsAndMessaging::ULW_ALPHA,
        )
        .is_ok()
    }
}

/// Frees the slide's persistent source DC + DIB.
#[cfg(feature = "components")]
fn release_nav_snapshot_source(dc: isize, bitmap: isize, old_bitmap: isize) {
    unsafe {
        let dc = hdc_from_handle(dc);
        if old_bitmap != 0 {
            let _ = SelectObject(dc, HGDIOBJ(old_bitmap as *mut c_void));
        }
        let _ = DeleteObject(HGDIOBJ(bitmap as *mut c_void));
        let _ = DeleteDC(dc);
    }
}

#[cfg(feature = "components")]
unsafe extern "system" fn nav_overlay_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Starts the slide clock and its frame pacer.
///
/// Frames are paced by a short-lived thread that blocks on `DwmFlush` — the
/// compositor's vblank — and posts each frame to the host thread. `WM_TIMER`
/// is the wrong tool here: it coalesces to ~15.6ms and is the lowest-priority
/// message, so ticks are skipped whenever the host thread has any other work,
/// which reads as judder. Vblank pacing renders exactly one frame per display
/// refresh. Without DWM (rare) the pacer degrades to an 8ms sleep.
#[cfg(feature = "components")]
fn start_nav_snapshot_slide(host: HWND) {
    if !nav_snapshot_slide_active(hwnd_handle(host)) {
        return;
    }
    let host_handle = hwnd_handle(host);
    let _ = std::thread::Builder::new()
        .name("lingxia-nav-slide".to_string())
        .spawn(move || {
            use windows::Win32::Graphics::Dwm::DwmFlush;
            // The snapshot stays put until the page under it has a frame to show.
            let held = Instant::now();
            while NAV_SLIDE_HOLD.get().is_some_and(|hold| hold())
                && held.elapsed() < std::time::Duration::from_millis(NAV_SLIDE_MAX_HOLD_MS)
            {
                if unsafe { DwmFlush() }.is_err() {
                    std::thread::sleep(std::time::Duration::from_millis(8));
                }
            }
            // The page under the snapshot has not drawn: repaint so the slide uncovers its canvas.
            if NAV_SLIDE_HOLD.get().is_some_and(|hold| hold()) {
                let _ = post_to_window_thread(
                    host_handle,
                    Box::new(move || unsafe {
                        let _ = windows::Win32::Graphics::Gdi::InvalidateRect(
                            Some(hwnd_from_handle(host_handle)),
                            None,
                            false,
                        );
                    }),
                );
            }
            match lock_nav_snapshot_slides().get_mut(&host_handle) {
                Some(slide) => slide.started = Some(Instant::now()),
                None => return,
            }
            let deadline = Instant::now()
                + std::time::Duration::from_millis(NAV_SLIDE_DURATION_MS as u64 + 250);
            while nav_snapshot_slide_active(host_handle) {
                if unsafe { DwmFlush() }.is_err() {
                    std::thread::sleep(std::time::Duration::from_millis(8));
                }
                if !post_to_window_thread(
                    host_handle,
                    Box::new(move || {
                        advance_nav_snapshot_slide(hwnd_from_handle(host_handle));
                    }),
                ) {
                    break;
                }
                if Instant::now() > deadline {
                    // Host thread never advanced the slide to completion (e.g.
                    // stalled); tear it down so the overlay can't linger.
                    finish_nav_snapshot_slide(hwnd_from_handle(host_handle));
                    break;
                }
            }
        });
}

#[cfg(feature = "components")]
fn nav_snapshot_slide_active(host: isize) -> bool {
    lock_nav_snapshot_slides().contains_key(&host)
}

#[cfg(feature = "components")]
fn nav_snapshot_overlay(host: HWND) -> Option<isize> {
    lock_nav_snapshot_slides()
        .get(&hwnd_handle(host))
        .map(|slide| slide.overlay)
}

#[cfg(feature = "components")]
fn finish_nav_snapshot_slide_if_overlay(host: HWND, overlay: isize) {
    if nav_snapshot_overlay(host) == Some(overlay) {
        finish_nav_snapshot_slide(host);
    }
}

/// Advances one slide frame; runs on the host's `WM_TIMER`. Shifts the
/// snapshot image inside the fixed overlay (forward reveals leftward, backward
/// rightward) and tears the overlay down when the duration elapses.
#[cfg(feature = "components")]
fn advance_nav_snapshot_slide(host: HWND) {
    let slides_guard = lock_nav_snapshot_slides();
    let Some(state) = slides_guard.get(&hwnd_handle(host)) else {
        return;
    };
    let Some(started) = state.started else {
        return;
    };

    let elapsed = started.elapsed().as_micros() as f64 / 1000.0;
    let t = (elapsed / NAV_SLIDE_DURATION_MS).clamp(0.0, 1.0);
    let eased = t * t * (3.0 - 2.0 * t);
    // Forward: the old page slides off to the left; backward: to the right.
    // The double-width source is [image|transparent] (forward) or
    // [transparent|image] (backward), so both map to a plain source offset.
    let dx = (state.width as f64 * eased).round() as i32;
    let src_x = if state.forward { dx } else { state.width - dx };
    present_nav_snapshot_frame(
        hwnd_from_handle(state.overlay),
        state.origin,
        state.width,
        state.height,
        hdc_from_handle(state.source_dc),
        state.frame,
        state.radii,
        src_x,
    );
    drop(slides_guard);
    if t >= 1.0 {
        finish_nav_snapshot_slide(host);
    }
}

/// Tears down a pending or in-flight slide: stops the timer, destroys the
/// snapshot overlay, and frees its source DIB. The overlay and its DC live on
/// the host thread, so teardown marshals there when called from elsewhere
/// (`DestroyWindow` only works on the window's owning thread).
#[cfg(feature = "components")]
fn finish_nav_snapshot_slide(host: HWND) {
    let host_handle = hwnd_handle(host);
    let owner_thread = unsafe { WindowsAndMessaging::GetWindowThreadProcessId(host, None) };
    if owner_thread != 0 && owner_thread != unsafe { GetCurrentThreadId() } {
        // Keep the state registered until the owning thread can destroy the
        // HWND. Removing it here makes a dropped callback an immortal overlay.
        let _ = post_to_window_thread(
            host_handle,
            Box::new(move || finish_nav_snapshot_slide(hwnd_from_handle(host_handle))),
        );
        return;
    }
    let Some(state) = lock_nav_snapshot_slides().remove(&host_handle) else {
        return;
    };
    unsafe {
        let _ = WindowsAndMessaging::DestroyWindow(hwnd_from_handle(state.overlay));
    }
    release_nav_snapshot_source(
        state.source_dc,
        state.source_bitmap,
        state.source_old_bitmap,
    );
    release_nav_snapshot_source(state.frame.dc, state.frame.bitmap, state.frame.old_bitmap);
}

fn normal_group_webtags(active: &WebTag) -> Vec<WebTag> {
    let appid = active.extract_appid();
    let session_id = active.session_id();
    lingxia_webview::platform::windows::list_content_webtags()
        .into_iter()
        .filter(|webtag| {
            webtag.key() != active.key()
                && webtag.extract_appid() == appid
                && webtag.session_id() == session_id
                && !is_page_instance_webtag(webtag)
                && !webtag_is_registered_panel(webtag.key())
        })
        .collect()
}

fn is_page_instance_webtag(webtag: &WebTag) -> bool {
    webtag
        .key()
        .split_once(':')
        .map(|(_, path)| path.matches('#').count() > 1)
        .unwrap_or(false)
}

fn stable_host_for_replacement(webtag: &WebTag, candidates: &[WebTag]) -> Option<HWND> {
    candidates
        .iter()
        .filter(|candidate| {
            candidate.extract_appid() == webtag.extract_appid()
                && candidate.session_id() == webtag.session_id()
        })
        .filter_map(|candidate| {
            webview_window_snapshot(candidate)
                .ok()
                .filter(|snapshot| snapshot.visible)
                .map(|snapshot| hwnd_from_handle(snapshot.window_id as isize))
        })
        .find(|hwnd| host_window_owner_is_live(*hwnd))
}

pub fn hide_webview_window(webtag: &WebTag) -> StdResult<()> {
    let handler = find_webview_handler(webtag).ok_or_else(|| handler_not_ready(webtag))?;
    let current_host = window_handle_for_key(webtag.key());
    if let Some(panel_id) = panel_id_for_webtag(webtag.key()) {
        handler.set_content_visible(false)?;
        let native_parent = hwnd_from_handle(handler.native_view().window);
        handler.set_parent_window(hwnd_handle(native_parent))?;
        mark_panel_visible(&panel_id, false);
        set_window_handle(webtag.key(), native_parent);
        notify_webtag_visibility(webtag.key(), false);
        sync_active_host_layout();
        return Ok(());
    }
    let is_float = cover::keep_back(webtag.key());
    if is_float {
        handler.set_content_aside()?;
    } else {
        handler.set_content_visible(false)?;
    }
    let native_parent = hwnd_from_handle(handler.native_view().window);
    if current_host.is_some_and(|host| host != native_parent) {
        // A shared workspace outlives a dynamic lxapp main. Detach its
        // composition child before provider teardown; otherwise closing that
        // provider can strand a foreign-thread child under the live workspace
        // while the root layout is being restored.
        handler.set_parent_window(hwnd_handle(native_parent))?;
        set_window_handle(webtag.key(), native_parent);
    }
    unsafe {
        WindowsAndMessaging::SetWindowPos(
            native_parent,
            None,
            0,
            0,
            0,
            0,
            WindowsAndMessaging::SWP_NOMOVE
                | WindowsAndMessaging::SWP_NOSIZE
                | WindowsAndMessaging::SWP_NOZORDER
                | WindowsAndMessaging::SWP_NOACTIVATE
                | WindowsAndMessaging::SWP_HIDEWINDOW,
        )
        .map_err(|err| WebViewError::WebView(format!("SetWindowPos failed: {err}")))?;
    }
    notify_webtag_visibility(webtag.key(), false);
    release_fullscreen_drill(webtag.key());
    if !is_float {
        clear_surface_interaction(webtag.key());
    }
    #[cfg(feature = "components")]
    restore_previous_lxapp_after_hide(current_host, webtag);
    #[cfg(not(feature = "components"))]
    let _ = current_host;
    Ok(())
}

/// Needs the lxapp runtime (`components`) to know which app is current; a
/// bare host-api build has no lxapp stack to restore from.
#[cfg(feature = "components")]
fn restore_previous_lxapp_after_hide(host: Option<HWND>, hidden: &WebTag) {
    let Some(mut host) = host else {
        return;
    };
    if window_webtag_key(host).as_deref() == Some(hidden.key()) {
        let Some(durable_host) = primary_host_window_except(Some(host))
            .or_else(|| first_visible_registered_host_window_except(Some(host)))
        else {
            return;
        };
        host = durable_host;
    }
    if active_webtag_key_for_window(host).as_deref() != Some(hidden.key()) {
        return;
    }
    let (appid, _, session_id) = lxapp::get_current_lxapp();
    #[cfg(feature = "runtime")]
    if crate::tray_icon::owns_popover(&appid) {
        return;
    }
    if appid.is_empty() {
        return;
    }
    if appid == hidden.extract_appid() && session_id == hidden.session_id().unwrap_or_default() {
        return;
    }
    let Some(restore) = lxapp::try_get(&appid)
        .and_then(|app| app.current_page().ok())
        .map(|page| page.webtag())
    else {
        return;
    };
    give_host_main(host, &restore);
}

/// Puts `page` under the terminal that covers the main, in place of `moved`, which went to an
/// aside: a terminal is never a window's active page, so `moved` would be laid out as the main.
pub(crate) fn replace_covered_main(moved: &WebTag, page: &WebTag) {
    let host = HOST_ACTIVE_WEBTAG
        .get()
        .and_then(|hosts| hosts.lock().ok())
        .and_then(|hosts| {
            hosts
                .iter()
                .find(|(_, key)| key.as_str() == moved.key())
                .map(|(host, _)| *host)
        });
    if let Some(host) = host {
        give_host_main(hwnd_from_handle(host), page);
    }
}

fn give_host_main(host: HWND, restore: &WebTag) {
    let Some(restore_handler) = find_webview_handler(restore) else {
        return;
    };
    if webtag_is_visible(restore.key()) {
        let _ = restore_handler.set_content_visible(false);
    }
    set_window_handle(restore.key(), host);
    set_host_active_webtag(host, restore.key());
    set_primary_host_window(host);
    sync_window_layout(host);
    if restore_handler.set_content_visible(true).is_ok() {
        mark_active(restore);
        notify_webtag_visibility(restore.key(), true);
        invalidate_window_chrome(host);
    }
}

/// A hidden or destroyed full-screen drill hands the screen back: the owner
/// relayouts so its tab bar (hidden underneath the drill) returns.
fn release_fullscreen_drill(webtag_key: &str) {
    let owners: Vec<isize> = FULLSCREEN_DRILLS
        .get()
        .and_then(|drills| drills.lock().ok())
        .map(|mut drills| {
            let owners = drills
                .iter()
                .filter(|(_, key)| key.as_str() == webtag_key)
                .map(|(owner, _)| *owner)
                .collect::<Vec<_>>();
            for owner in &owners {
                drills.remove(owner);
            }
            owners
        })
        .unwrap_or_default();
    for owner in owners {
        if is_window_handle_valid(owner) {
            sync_window_layout(hwnd_from_handle(owner));
        }
    }
}

fn show_native_view(view: WindowsWebViewNativeView, title: &str, activate: bool) -> StdResult<()> {
    let hwnd = hwnd_from_handle(view.window);
    let activate = activate && shown_window_comes_forward(hwnd);
    let title = to_wide(title);
    unsafe {
        let _ = WindowsAndMessaging::SetWindowTextW(hwnd, PCWSTR(title.as_ptr()));
        let mut flags = WindowsAndMessaging::SWP_NOMOVE | WindowsAndMessaging::SWP_NOSIZE;
        if !activate {
            flags |= WindowsAndMessaging::SWP_NOACTIVATE;
        }
        WindowsAndMessaging::SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            flags | WindowsAndMessaging::SWP_SHOWWINDOW,
        )
        .map_err(|err| WebViewError::WebView(format!("SetWindowPos failed: {err}")))?;
        if activate {
            let _ = WindowsAndMessaging::BringWindowToTop(hwnd);
            let _ = WindowsAndMessaging::SetForegroundWindow(hwnd);
        }
    }
    sync_window_layout(hwnd);
    Ok(())
}

#[cfg(feature = "runtime")]
fn install_lingxia_system_menu(hwnd: HWND) {
    use windows::Win32::UI::WindowsAndMessaging::{
        DrawMenuBar, GetMenuItemCount, GetSystemMenu, InsertMenuW, MF_BYPOSITION, MF_SEPARATOR,
        MF_STRING,
    };

    unsafe {
        let menu = GetSystemMenu(hwnd, false);
        if menu.is_invalid() {
            return;
        }
        if GetMenuItemCount(Some(menu)) <= 0 {
            return;
        }

        let about = to_wide(&localized_system_menu_label("common.about", "About"));
        let _ = InsertMenuW(
            menu,
            0,
            MF_BYPOSITION | MF_STRING,
            SYSTEM_MENU_ABOUT_COMMAND,
            PCWSTR(about.as_ptr()),
        );
        let _ = InsertMenuW(menu, 1, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null());
        let _ = DrawMenuBar(hwnd);
    }
}

#[cfg(not(feature = "runtime"))]
fn install_lingxia_system_menu(_hwnd: HWND) {}

#[cfg(feature = "runtime")]
fn handle_lingxia_system_menu_command(hwnd: HWND, command: usize) -> bool {
    match command & SYSTEM_MENU_COMMAND_MASK {
        SYSTEM_MENU_ABOUT_COMMAND => {
            show_lingxia_system_about(hwnd);
            true
        }
        _ => false,
    }
}

#[cfg(not(feature = "runtime"))]
fn handle_lingxia_system_menu_command(_hwnd: HWND, _command: usize) -> bool {
    false
}

#[cfg(feature = "runtime")]
fn show_lingxia_system_about(hwnd: HWND) {
    let title = localized_system_menu_label("common.about", "About");
    let app_name = lingxia::app::product_name()
        .map(str::to_string)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "LingXia".to_string());
    let version = lingxia::app::product_version()
        .map(str::to_string)
        .unwrap_or_default();
    let version_label = localized_system_menu_label("common.version", "Version");
    let body = if version.trim().is_empty() {
        app_name.clone()
    } else {
        format!("{app_name}\n{version_label} {version}")
    };
    if show_lingxia_system_about_task_dialog(hwnd, &title, &app_name, &body) {
        return;
    }
    show_lingxia_system_about_message_box(hwnd, &title, &body);
}

#[cfg(feature = "runtime")]
fn show_lingxia_system_about_task_dialog(
    hwnd: HWND,
    title: &str,
    app_name: &str,
    body: &str,
) -> bool {
    use windows::Win32::UI::Controls::{
        TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TDCBF_OK_BUTTON, TDF_ALLOW_DIALOG_CANCELLATION,
        TDF_POSITION_RELATIVE_TO_WINDOW, TDF_USE_HICON_MAIN,
    };
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};

    let from_path = crate::app_icon::current_app_icon_path()
        .and_then(|path| crate::app_icon::create_icon_handle_from_path(&path, 64));
    let (icon_handle, owns_icon) = match from_path {
        Some(handle) => (handle, true),
        None => (
            crate::app_icon::current_large_icon_handle().unwrap_or(0),
            false,
        ),
    };

    let title = to_wide(title);
    let instruction = to_wide(app_name);
    let body = to_wide(body);
    let mut flags = TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW;
    let main_icon = if icon_handle != 0 {
        flags |= TDF_USE_HICON_MAIN;
        TASKDIALOGCONFIG_0 {
            hMainIcon: HICON(icon_handle as *mut core::ffi::c_void),
        }
    } else {
        TASKDIALOGCONFIG_0::default()
    };
    let config = TASKDIALOGCONFIG {
        cbSize: std::mem::size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: hwnd,
        dwFlags: flags,
        dwCommonButtons: TDCBF_OK_BUTTON,
        pszWindowTitle: PCWSTR(title.as_ptr()),
        pszMainInstruction: PCWSTR(instruction.as_ptr()),
        pszContent: PCWSTR(body.as_ptr()),
        Anonymous1: main_icon,
        ..Default::default()
    };

    let shown = show_task_dialog(&config);
    if owns_icon && icon_handle != 0 {
        unsafe {
            let _ = DestroyIcon(HICON(icon_handle as *mut core::ffi::c_void));
        }
    }
    shown
}

/// Only version 6 of comctl32 has it, which a host asks for in its manifest. A test program has
/// none and would not start.
#[cfg(feature = "runtime")]
pub(crate) fn show_task_dialog(config: &windows::Win32::UI::Controls::TASKDIALOGCONFIG) -> bool {
    #[cfg(not(test))]
    {
        use windows::Win32::UI::Controls::TaskDialogIndirect;
        unsafe { TaskDialogIndirect(config, None, None, None) }.is_ok()
    }
    #[cfg(test)]
    {
        let _ = config;
        false
    }
}

#[cfg(feature = "runtime")]
fn show_lingxia_system_about_message_box(hwnd: HWND, title: &str, body: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_OK, MessageBoxW};

    let body = to_wide(body);
    let title = to_wide(title);
    unsafe {
        let _ = MessageBoxW(
            Some(hwnd),
            PCWSTR(body.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK,
        );
    }
}

#[cfg(feature = "runtime")]
fn localized_system_menu_label(key: &str, fallback: &str) -> String {
    lingxia_platform::i18n::text(key, fallback)
}

fn create_webview_parent_window(webtag: &WebTag) -> StdResult<WindowsWebViewNativeView> {
    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // Child windows (drill back, surface close, popups) lay out at their
        // root's DPI.
        let root = unsafe { WindowsAndMessaging::GetAncestor(hwnd, WindowsAndMessaging::GA_ROOT) };
        let _scale = crate::dpi::enter_window_message(if root.0.is_null() { hwnd } else { root });
        // Under a cover no key reaches the shell, and the cover's own window has no use for one.
        if matches!(
            msg,
            WindowsAndMessaging::WM_KEYDOWN
                | WindowsAndMessaging::WM_SYSKEYDOWN
                | WindowsAndMessaging::WM_CHAR
                | WindowsAndMessaging::WM_SYSCHAR
        ) && cover::has_cover_up(hwnd)
        {
            if is_first_escape(msg, wparam, lparam)
                && cover::close_front_float(cover::host_of(hwnd))
            {
                return LRESULT(0);
            }
            return unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        match msg {
            WindowsAndMessaging::WM_DPICHANGED
                if is_tray_popover(hwnd) || cover::spans_window(hwnd) =>
            {
                // The cover follows its host. The popover takes its frame from the icon.
                sync_window_layout(hwnd);
                invalidate_window(hwnd);
                LRESULT(0)
            }
            WindowsAndMessaging::WM_DPICHANGED => {
                // The suggested rect keeps the window the same logical size on
                // the new monitor; chrome and page follow through WM_SIZE.
                let suggested = lparam.0 as *const RECT;
                if !suggested.is_null() {
                    let rect = unsafe { *suggested };
                    let _ = unsafe {
                        WindowsAndMessaging::SetWindowPos(
                            hwnd,
                            None,
                            rect.left,
                            rect.top,
                            rect.right - rect.left,
                            rect.bottom - rect.top,
                            WindowsAndMessaging::SWP_NOZORDER | WindowsAndMessaging::SWP_NOACTIVATE,
                        )
                    };
                }
                #[cfg(feature = "shell-chrome")]
                report_shell_surface_width(hwnd);
                // The new scale is part of each webtag's bounds key, so the
                // layout sync re-applies rasterization to every surface.
                sync_window_layout(hwnd);
                invalidate_window(hwnd);
                LRESULT(0)
            }
            WindowsAndMessaging::WM_GETMINMAXINFO if is_tray_popover(hwnd) => unsafe {
                WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam)
            },
            WindowsAndMessaging::WM_GETMINMAXINFO => {
                let result =
                    unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) };
                if chrome_renderer_for(hwnd).is_some() {
                    apply_custom_shell_minmax_info(hwnd, lparam);
                    return LRESULT(0);
                }
                result
            }
            WindowsAndMessaging::WM_DISPLAYCHANGE => {
                handle_display_change(hwnd);
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_NCCREATE => {
                let create = lparam.0 as *const WindowsAndMessaging::CREATESTRUCTW;
                if !create.is_null() {
                    let user_data = unsafe { (*create).lpCreateParams } as *mut String;
                    unsafe {
                        let _ = WindowsAndMessaging::SetWindowLongPtrW(
                            hwnd,
                            WindowsAndMessaging::GWLP_USERDATA,
                            user_data as isize,
                        );
                    }
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_CREATE => {
                install_lingxia_system_menu(hwnd);
                watch_host_lifecycle(hwnd);
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            // The system menu; the others announce themselves before they open.
            WindowsAndMessaging::WM_ENTERMENULOOP => {
                crate::menu_opening();
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_SYSCOMMAND => {
                if handle_lingxia_system_menu_command(hwnd, wparam.0)
                    || cover::host_takes_command(hwnd, wparam, lparam)
                {
                    return LRESULT(0);
                }
                // A lone Alt opens the window menu, which would take the next key from a terminal.
                // Alt+Space comes with its character.
                if wparam.0 as u32 & 0xfff0 == WindowsAndMessaging::SC_KEYMENU
                    && lparam.0 == 0
                    && focused_input_host_panel(hwnd).is_some()
                {
                    return LRESULT(0);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_CLOSE => {
                if cover::host_takes_close(hwnd) {
                    return LRESULT(0);
                }
                persist_primary_window_frame(hwnd);
                // Exclusive tray: X never quits. The popover and More/workspace
                // windows hide; Quit in the tray is what ends the process.
                #[cfg(feature = "runtime")]
                if should_hide_window_on_close(hwnd) {
                    hide_to_tray(hwnd);
                    return LRESULT(0);
                }
                let closes_primary_host = primary_host_window_except(None) == Some(hwnd);
                let closes_last_top_level =
                    is_top_level_window(hwnd) && !has_visible_top_level_host_window_except(hwnd);
                #[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
                if (closes_primary_host || closes_last_top_level) && asks_before_quit(hwnd) {
                    return LRESULT(0);
                }
                if (is_native_framed_window(hwnd) || is_full_chrome_window(hwnd))
                    && invoke_window_close_handler(hwnd)
                {
                    return LRESULT(0);
                }
                // A browser tab can install a page-level close handler on the
                // same HWND as the application window. Letting that handler
                // consume the last top-level WM_CLOSE removes the page but
                // leaves an empty host and its message loop alive.
                if !closes_primary_host
                    && !closes_last_top_level
                    && invoke_window_close_handler(hwnd)
                {
                    return LRESULT(0);
                }
                #[cfg(feature = "shell-chrome")]
                if closes_primary_host || closes_last_top_level {
                    crate::shell::terminal_panel::save_for_next_start();
                }
                unsafe {
                    let _ = WindowsAndMessaging::DestroyWindow(hwnd);
                }
                if closes_primary_host || closes_last_top_level {
                    crate::request_host_message_loop_exit();
                }
                LRESULT(0)
            }
            WindowsAndMessaging::WM_SHOWWINDOW => {
                if cover::stays_with_its_lxapp(hwnd, wparam, lparam) {
                    return LRESULT(0);
                }
                // Host messages can invalidate a visible controller when its
                // parent disappears, but cannot prove a controller was shown.
                // Presentation/reconciliation publishes `true` only after its
                // SetIsVisible call; otherwise resizing beneath an adaptive
                // overlay resurrects the covered main in the registry while
                // its controller remains hidden.
                if wparam.0 == 0
                    && let Some(webtag_key) = active_webtag_key_for_visibility(hwnd)
                {
                    notify_webtag_visibility(&webtag_key, false);
                }
                #[cfg(feature = "shell-chrome")]
                sync_chrome_overlays(hwnd, active_webtag_key_for_window(hwnd).as_deref());
                #[cfg(feature = "runtime")]
                crate::dev_service_mark::sync(hwnd);
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_ACTIVATE => {
                let state = (wparam.0 & 0xffff) as u32;
                let active = state != WindowsAndMessaging::WA_INACTIVE;
                if active && cover::takes_activation(hwnd) {
                    return LRESULT(0);
                }
                #[cfg(feature = "shell-chrome")]
                {
                    if !active {
                        sidebar_peek::close(hwnd);
                    }
                    if chrome_renderer_for(hwnd).is_some() {
                        invalidate_window_chrome(hwnd);
                    }
                }
                #[cfg(feature = "components")]
                if state == WindowsAndMessaging::WA_CLICKACTIVE {
                    tell_press_on_float(hwnd);
                }
                #[cfg(feature = "runtime")]
                dismiss_tray_popover_on_deactivate(hwnd, wparam);
                #[cfg(feature = "components")]
                dispatch_host_focus(hwnd, active);
                let minimized = (wparam.0 >> 16) & 0xffff != 0;
                if !active {
                    remember_content_focus(hwnd);
                } else if !minimized && restore_content_focus(hwnd) {
                    return LRESULT(0);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_ACTIVATEAPP => {
                #[cfg(feature = "runtime")]
                if wparam.0 == 0 {
                    dismiss_tray_popover_on_deactivate(
                        hwnd,
                        WPARAM(WindowsAndMessaging::WA_INACTIVE as usize),
                    );
                }
                // Losing activation is not hiding: an inactive window is still
                // on screen, so the lxapp stays shown.
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_WTSSESSION_CHANGE => {
                let locked = match wparam.0 as u32 {
                    WindowsAndMessaging::WTS_SESSION_LOCK => Some(true),
                    WindowsAndMessaging::WTS_SESSION_UNLOCK => Some(false),
                    _ => None,
                };
                if let Some(locked) = locked {
                    SESSION_LOCKED.store(locked, std::sync::atomic::Ordering::Release);
                    dispatch_host_lifecycle_visibility(hwnd);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_SIZE => {
                if cover::host_takes_state(hwnd, wparam.0 as u32) {
                    return LRESULT(0);
                }
                if wparam.0 as u32 == WindowsAndMessaging::SIZE_MINIMIZED
                    || !is_window_visible(hwnd)
                {
                    for webtag_key in shown_webtag_keys_in_host(hwnd) {
                        notify_webtag_visibility(&webtag_key, false);
                    }
                }
                // Keep the adaptive surface graph's size class tracking the
                // real window width (see `update_surface_width`).
                #[cfg(feature = "shell-chrome")]
                report_shell_surface_width(hwnd);
                sync_window_layout(hwnd);
                if chrome_renderer_for(hwnd).is_some() {
                    invalidate_window(hwnd);
                    // Flush buffered chrome + attached native panels synchronously during
                    // live resize instead of letting low-priority WM_PAINT lag behind
                    // WM_MOUSEMOVE/WM_SIZE bursts (which left trailing border ghosts).
                    let _ = unsafe { windows::Win32::Graphics::Gdi::UpdateWindow(hwnd) };
                }
                // Maximize/restore never reaches WM_EXITSIZEMOVE; persist only on
                // that transition so a live resize does not write every step.
                let size_kind = wparam.0 as u32;
                let maximized = size_kind == WindowsAndMessaging::SIZE_MAXIMIZED;
                if (maximized || size_kind == WindowsAndMessaging::SIZE_RESTORED)
                    && lingxia_shell::window_frame()
                        .map_or(maximized, |frame| frame.maximized != maximized)
                {
                    persist_primary_window_frame(hwnd);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_WINDOWPOSCHANGING => {
                let result =
                    unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) };
                cover::position_changing(hwnd, lparam);
                result
            }
            WindowsAndMessaging::WM_WINDOWPOSCHANGED => {
                if (!is_window_visible(hwnd) || is_minimized(hwnd))
                    && let Some(webtag_key) = active_webtag_key_for_visibility(hwnd)
                {
                    notify_webtag_visibility(&webtag_key, false);
                }
                report_main_window_seen(hwnd);
                handle_window_position_changed(hwnd, lparam);
                // First time a main window becomes visible after a post-update
                // relaunch, (re-)center it and force it to the foreground, then
                // end the promote. The app is started by a detached helper (no
                // granted focus); it is shown via SetWindowPos/SWP_SHOWWINDOW
                // which never sends WM_SHOWWINDOW, so this is the reliable hook.
                if relaunch_promote_active()
                    && !is_tray_popover(hwnd)
                    && is_window_visible(hwnd)
                    && !is_minimized(hwnd)
                    && is_top_level_window(hwnd)
                {
                    center_relaunched_window(hwnd);
                    // Out of sight still: it comes forward as it is seen.
                    if !first_window::is_out_of_sight(hwnd) {
                        deactivate_relaunch_promote();
                        unsafe { bring_to_foreground(hwnd) };
                    }
                }
                #[cfg(feature = "shell-chrome")]
                sync_chrome_overlays(hwnd, active_webtag_key_for_window(hwnd).as_deref());
                #[cfg(feature = "runtime")]
                crate::dev_service_mark::sync(hwnd);
                let result =
                    unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) };
                // After DefWindowProc, so its WM_SIZE for this show cannot land
                // after the maximize with the pre-maximize size.
                if is_window_visible(hwnd) && !is_minimized(hwnd) {
                    apply_pending_restore_maximize(hwnd);
                }
                // Last, so a surface webview brought to the top in this
                // position change cannot stay above the dev mark.
                #[cfg(feature = "runtime")]
                crate::dev_service_mark::raise_owner(hwnd);
                result
            }
            WindowsAndMessaging::WM_ERASEBKGND => {
                if chrome_renderer_for(hwnd).is_some() {
                    return LRESULT(1);
                }
                #[cfg(feature = "components")]
                if active_webtag_key_for_window(hwnd)
                    .is_some_and(|key| floor::paint(HDC(wparam.0 as *mut _), hwnd, &key))
                {
                    return LRESULT(1);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            #[cfg(feature = "shell-chrome")]
            WindowsAndMessaging::WM_POWERBROADCAST => {
                if crate::shell::refresh_system_theme() {
                    repaint_all_host_chrome();
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            // A Win11 light/dark toggle broadcasts WM_SETTINGCHANGE (lParam
            // "ImmersiveColorSet"); an accent change sends
            // WM_DWMCOLORIZATIONCOLORCHANGED. Re-read the system theme and, only
            // when it actually changed, repaint the whole shell in the new palette.
            WindowsAndMessaging::WM_SETTINGCHANGE
            | WindowsAndMessaging::WM_TIMECHANGE
            | WindowsAndMessaging::WM_SYSCOLORCHANGE
            | WindowsAndMessaging::WM_THEMECHANGED
            | WM_DWMCOLORIZATIONCOLORCHANGED => {
                #[cfg(feature = "components")]
                {
                    let languages = lingxia_platform::windows::current_languages();
                    let list = lingxia_platform::traits::app_runtime::split_languages(&languages);
                    if let Err(error) = lxapp::refresh_display_language_system(&list) {
                        log::warn!(
                            "Ignoring invalid Windows host languages '{languages}': {error}"
                        );
                    }
                }
                #[cfg(feature = "runtime")]
                {
                    lingxia::windows::refresh_windows_device_region();
                    lingxia::windows::broadcast_gpu_settings_changed();
                    if msg == WindowsAndMessaging::WM_TIMECHANGE {
                        lingxia::windows::broadcast_gpu_time_changed();
                    }
                }
                #[cfg(feature = "components")]
                {
                    let _scheme_changed = crate::system_appearance::refresh();
                    #[cfg(not(feature = "shell-chrome"))]
                    if _scheme_changed {
                        repaint_all_host_chrome();
                    }
                }
                // A parked parent can be the first to observe the change.
                #[cfg(feature = "shell-chrome")]
                if crate::shell::refresh_system_theme() {
                    repaint_all_host_chrome();
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_PAINT => {
                if chrome_renderer_for(hwnd).is_some() {
                    paint_window_chrome(hwnd);
                    #[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
                    let _ = sync_terminal_ime_position(hwnd);
                    return LRESULT(0);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_CTLCOLOREDIT => {
                #[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
                if let Some(result) = crate::shell::text_input::control_color(
                    HWND(lparam.0 as *mut _),
                    HDC(wparam.0 as *mut _),
                ) {
                    return result;
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_NCCALCSIZE => {
                if let Some(result) = custom_shell_nc_calc_size(hwnd, wparam, lparam) {
                    return result;
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_TIMER if wparam.0 == first_window::PAGE_TIMER => {
                first_window::check_page(hwnd);
                LRESULT(0)
            }
            WindowsAndMessaging::WM_TIMER if wparam.0 == crate::refresh_bar::TIMER_ID => {
                crate::refresh_bar::tick(hwnd, &|webtag_key| page_on_screen(hwnd, webtag_key));
                LRESULT(0)
            }
            WindowsAndMessaging::WM_NCHITTEST => {
                if cover::is_cover(hwnd) {
                    return LRESULT(WindowsAndMessaging::HTCLIENT as isize);
                }
                if chrome_renderer_for(hwnd).is_some() {
                    return hit_test_window(hwnd, lparam);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            #[cfg(feature = "shell-chrome")]
            WindowsAndMessaging::WM_SETCURSOR
                if (lparam.0 & 0xffff) == WindowsAndMessaging::HTCLIENT as isize
                    && chrome_renderer_for(hwnd).is_some()
                    && keep_sidebar_resize_cursor(hwnd) =>
            {
                LRESULT(1)
            }
            WindowsAndMessaging::WM_NCMOUSEMOVE => {
                if chrome_renderer_for(hwnd).is_some() {
                    let _ = handle_chrome_mouse_move(
                        hwnd,
                        non_client_lparam_client_point(hwnd, lparam),
                        false,
                    );
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE | TME_NONCLIENT,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        let _ = TrackMouseEvent(&mut track);
                    }
                }
                // DefWindowProc owns the Win11 Snap Layout hover timer for
                // HTMAXBUTTON; custom painting only mirrors the hover state.
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_NCLBUTTONDOWN => {
                if chrome_renderer_for(hwnd).is_some() {
                    if frame_button_from_non_client_hit(wparam.0).is_some()
                        && handle_chrome_left_down(
                            hwnd,
                            non_client_lparam_client_point(hwnd, lparam),
                        )
                    {
                        return LRESULT(0);
                    }
                    if begin_window_resize_drag(hwnd, wparam.0) {
                        return LRESULT(0);
                    }
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_NCLBUTTONUP => {
                if end_window_resize_drag(hwnd, true) {
                    return LRESULT(0);
                }
                if chrome_renderer_for(hwnd).is_some()
                    && !is_native_framed_window(hwnd)
                    && frame_button_from_non_client_hit(wparam.0).is_some()
                    && handle_chrome_left_up(hwnd, non_client_lparam_client_point(hwnd, lparam))
                {
                    return LRESULT(0);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_CAPTURECHANGED | WindowsAndMessaging::WM_CANCELMODE => {
                let _ = end_window_resize_drag(hwnd, false);
                #[cfg(feature = "shell-chrome")]
                {
                    let _ = crate::shell::end_terminal_mouse(None);
                    let _ = finish_terminal_selection_drag(hwnd, None);
                    let _ = cancel_pane_drag(hwnd, false);
                    let _ = finish_terminal_tab_drag(hwnd);
                    let _ = finish_aside_tab_drag(hwnd, None);
                    let _ = finish_main_aside_drag(hwnd, None);
                    cancel_sidebar_resize_drag(hwnd);
                    if DIVIDER_DRAG.swap(false, Ordering::AcqRel) {
                        crate::shell::end_divider_drag();
                    }
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_ENTERSIZEMOVE => {
                cover::set_moving(hwnd, true);
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_EXITSIZEMOVE => {
                cover::set_moving(hwnd, false);
                snap_window_after_caption_drag(hwnd);
                persist_primary_window_frame(hwnd);
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_MOUSEMOVE => {
                if update_window_resize_drag(hwnd) {
                    return LRESULT(0);
                }
                if chrome_renderer_for(hwnd).is_some()
                    && !is_native_framed_window(hwnd)
                    && handle_chrome_mouse_move(hwnd, lparam_client_point(lparam), true)
                {
                    return LRESULT(0);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_MOUSEWHEEL => {
                if chrome_renderer_for(hwnd).is_some()
                    && !is_native_framed_window(hwnd)
                    && handle_chrome_mouse_wheel(hwnd, wparam, lparam)
                {
                    return LRESULT(0);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            #[cfg(feature = "shell-chrome")]
            WindowsAndMessaging::WM_MOUSEHWHEEL => {
                if windows_chrome_renderer().is_some()
                    && !is_native_framed_window(hwnd)
                    && handle_terminal_mouse_wheel(hwnd, wparam, lparam)
                {
                    return LRESULT(0);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WM_MOUSELEAVE | WindowsAndMessaging::WM_NCMOUSELEAVE => {
                clear_chrome_hover(hwnd);
                #[cfg(feature = "shell-chrome")]
                forget_terminal_link(hwnd);
                #[cfg(feature = "shell-chrome")]
                sidebar_peek::cancel_hover(hwnd);
                if chrome_interaction(hwnd).frame_button_hover.is_some() {
                    update_chrome_interaction(hwnd, |state| state.frame_button_hover = None);
                    invalidate_frame_buttons(hwnd);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_LBUTTONDOWN => {
                if chrome_renderer_for(hwnd).is_some()
                    && !is_native_framed_window(hwnd)
                    && handle_chrome_left_down(hwnd, lparam_client_point(lparam))
                {
                    return LRESULT(0);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_LBUTTONUP => {
                if end_window_resize_drag(hwnd, true) {
                    return LRESULT(0);
                }
                if chrome_renderer_for(hwnd).is_some()
                    && !is_native_framed_window(hwnd)
                    && handle_chrome_left_up(hwnd, lparam_client_point(lparam))
                {
                    return LRESULT(0);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_LBUTTONDBLCLK => {
                if chrome_renderer_for(hwnd).is_some()
                    && !is_native_framed_window(hwnd)
                    && handle_chrome_left_double_click(hwnd, lparam_client_point(lparam))
                {
                    return LRESULT(0);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            #[cfg(feature = "shell-chrome")]
            WindowsAndMessaging::WM_RBUTTONDOWN
            | WindowsAndMessaging::WM_RBUTTONDBLCLK
            | WindowsAndMessaging::WM_MBUTTONDOWN
            | WindowsAndMessaging::WM_MBUTTONDBLCLK => {
                let button = match msg {
                    WindowsAndMessaging::WM_RBUTTONDOWN | WindowsAndMessaging::WM_RBUTTONDBLCLK => {
                        crate::shell::MouseButton::Right
                    }
                    _ => crate::shell::MouseButton::Middle,
                };
                if windows_chrome_renderer().is_some()
                    && !is_native_framed_window(hwnd)
                    && handle_terminal_button_down(hwnd, lparam_client_point(lparam), button)
                {
                    return LRESULT(0);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            #[cfg(feature = "shell-chrome")]
            WindowsAndMessaging::WM_MBUTTONUP
                if handle_terminal_button_up(crate::shell::MouseButton::Middle) =>
            {
                LRESULT(0)
            }
            #[cfg(feature = "shell-chrome")]
            WindowsAndMessaging::WM_RBUTTONUP
                if handle_terminal_button_up(crate::shell::MouseButton::Right) =>
            {
                LRESULT(0)
            }
            WindowsAndMessaging::WM_RBUTTONUP => {
                if chrome_renderer_for(hwnd).is_some()
                    && !is_native_framed_window(hwnd)
                    && handle_chrome_right_up(hwnd, lparam_client_point(lparam))
                {
                    return LRESULT(0);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_CONTEXTMENU => {
                if chrome_renderer_for(hwnd).is_some()
                    && !is_native_framed_window(hwnd)
                    && context_menu_client_point(hwnd, lparam)
                        .is_some_and(|point| handle_chrome_right_up(hwnd, point))
                {
                    return LRESULT(0);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            #[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
            WindowsAndMessaging::WM_GETOBJECT => {
                crate::shell::terminal_uia::get_object(hwnd, wparam, lparam).unwrap_or_else(
                    || unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) },
                )
            }
            WindowsAndMessaging::WM_DESTROY => {
                first_window::cancel_page(hwnd);
                hand_over_primary_window_frame(hwnd);
                let _ = TRAY_POPOVER_HWND.compare_exchange(
                    hwnd_handle(hwnd),
                    0,
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                );
                #[cfg(feature = "shell-chrome")]
                unwatch_energy_saver(hwnd);
                #[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
                {
                    crate::shell::terminal_uia::window_destroyed(hwnd);
                    crate::shell::terminal_drop::window_destroyed(hwnd);
                }
                unsafe {
                    let _ = windows::Win32::System::RemoteDesktop::WTSUnRegisterSessionNotification(
                        hwnd,
                    );
                }
                #[cfg(feature = "runtime")]
                crate::dev_service_mark::destroy(hwnd);
                #[cfg(feature = "shell-chrome")]
                destroy_transparent_tabbar_overlay(hwnd);
                cover::remove_edges(hwnd);
                ground::forget(hwnd);
                #[cfg(feature = "shell-chrome")]
                full_chrome_caption::destroy_full_chrome_caption_overlay(hwnd);
                #[cfg(feature = "shell-chrome")]
                {
                    cancel_sidebar_tooltip(hwnd);
                    destroy_sidebar_tabbar_popup(hwnd);
                }
                #[cfg(feature = "shell-chrome")]
                sidebar_peek::close(hwnd);
                #[cfg(feature = "shell-chrome")]
                destroy_phone_tab_switcher(hwnd);
                #[cfg(feature = "shell-chrome")]
                tabbar_overflow::destroy_tabbar_overflow(hwnd);
                LRESULT(0)
            }
            WindowsAndMessaging::WM_NCDESTROY => {
                if let Some(windows) = RETIRING_HOST_WINDOWS.get()
                    && let Ok(mut windows) = windows.lock()
                {
                    windows.remove(&hwnd_handle(hwnd));
                }
                if let Some(windows) = NATIVE_MAIN_WINDOWS.get()
                    && let Ok(mut windows) = windows.lock()
                {
                    windows.remove(&hwnd_handle(hwnd));
                }
                let _ = end_window_resize_drag(hwnd, false);
                #[cfg(feature = "runtime")]
                crate::dev_service_mark::destroy(hwnd);
                #[cfg(feature = "shell-chrome")]
                destroy_transparent_tabbar_overlay(hwnd);
                #[cfg(feature = "shell-chrome")]
                full_chrome_caption::destroy_full_chrome_caption_overlay(hwnd);
                #[cfg(feature = "shell-chrome")]
                {
                    cancel_sidebar_tooltip(hwnd);
                    destroy_sidebar_tabbar_popup(hwnd);
                }
                #[cfg(feature = "shell-chrome")]
                tabbar_overflow::destroy_tabbar_overflow(hwnd);
                #[cfg(feature = "shell-chrome")]
                let _ = finish_terminal_selection_drag(hwnd, None);
                #[cfg(feature = "shell-chrome")]
                sidebar_material::forget(hwnd);
                release_chrome_back_buffer(hwnd);
                let webtag_key = window_webtag_key(hwnd);
                if let Some(key) = webtag_key.as_deref() {
                    release_fullscreen_drill(key);
                    unregister_floating_overlay(key);
                }
                let raw = unsafe {
                    WindowsAndMessaging::GetWindowLongPtrW(hwnd, WindowsAndMessaging::GWLP_USERDATA)
                } as *mut String;
                if !raw.is_null() {
                    unsafe {
                        let _ = Box::from_raw(raw);
                        let _ = WindowsAndMessaging::SetWindowLongPtrW(
                            hwnd,
                            WindowsAndMessaging::GWLP_USERDATA,
                            0,
                        );
                    }
                }
                clear_native_framed_window(hwnd);
                if let Some(webtag_key) = webtag_key {
                    cleanup_window_state(&webtag_key, hwnd);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_IME_STARTCOMPOSITION
            | WindowsAndMessaging::WM_IME_COMPOSITION
            | WindowsAndMessaging::WM_IME_ENDCOMPOSITION => {
                #[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
                if show_terminal_composition(hwnd, msg, lparam) {
                    return LRESULT(0);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_GETDLGCODE
                if !cover::has_cover_up(hwnd) && focused_input_host_panel(hwnd).is_some() =>
            {
                LRESULT(WindowsAndMessaging::DLGC_WANTCHARS as isize)
            }
            WindowsAndMessaging::WM_CHAR | WindowsAndMessaging::WM_SYSCHAR => {
                #[cfg(feature = "shell-chrome")]
                if msg == WindowsAndMessaging::WM_CHAR
                    && take_suppressed_escape_char(hwnd, wparam.0)
                {
                    return LRESULT(0);
                }
                if handle_host_panel_key_message(hwnd, msg, wparam, lparam) {
                    return LRESULT(0);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_KEYUP | WindowsAndMessaging::WM_SYSKEYUP => {
                #[cfg(feature = "shell-chrome")]
                if wparam.0 == usize::from(VK_CONTROL.0) {
                    refresh_terminal_link(hwnd);
                }
                handle_host_panel_key_message(hwnd, msg, wparam, lparam);
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WindowsAndMessaging::WM_KEYDOWN => {
                #[cfg(feature = "shell-chrome")]
                if wparam.0 == usize::from(VK_CONTROL.0) && lparam.0 & (1 << 30) == 0 {
                    refresh_terminal_link(hwnd);
                }
                if is_tray_popover(hwnd) && wparam.0 == usize::from(VK_ESCAPE.0) {
                    hide_exclusive_tray_popover_hwnd(hwnd);
                    return LRESULT(0);
                }
                #[cfg(feature = "shell-chrome")]
                if wparam.0 == usize::from(VK_ESCAPE.0)
                    && tabbar_overflow::dismiss_tabbar_overflow(hwnd)
                {
                    suppress_next_escape_char(hwnd);
                    return LRESULT(0);
                }
                #[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
                if wparam.0 == usize::from(VK_ESCAPE.0)
                    && crate::shell::text_input::close_search_edit(hwnd, true)
                {
                    suppress_next_escape_char(hwnd);
                    return LRESULT(0);
                }
                #[cfg(feature = "shell-chrome")]
                if wparam.0 == usize::from(VK_ESCAPE.0) && cancel_pane_drag(hwnd, true) {
                    suppress_next_escape_char(hwnd);
                    return LRESULT(0);
                }
                #[cfg(feature = "shell-chrome")]
                if (wparam.0 == usize::from(VK_ESCAPE.0)
                    || focused_input_host_panel(hwnd).is_none())
                    && sidebar_peek::handle_key(hwnd, wparam.0 as u32, lparam.0 & (1 << 30) != 0)
                {
                    if wparam.0 == usize::from(VK_ESCAPE.0) {
                        suppress_next_escape_char(hwnd);
                    }
                    return LRESULT(0);
                }
                if is_first_escape(msg, wparam, lparam)
                    && focused_input_host_panel(hwnd).is_none()
                    && cover::close_front_float(cover::host_of(hwnd))
                {
                    #[cfg(feature = "shell-chrome")]
                    suppress_next_escape_char(hwnd);
                    return LRESULT(0);
                }
                // With focus in the shell's own chrome (or a native panel),
                // Ctrl+Alt+\ and Escape still reach the aside slot. After the
                // peek: an open peek closes before a maximized aside restores.
                #[cfg(feature = "shell-chrome")]
                if sidebar_peek::handle_aside_key(hwnd, wparam.0 as u32, lparam.0 & (1 << 30) != 0)
                {
                    if wparam.0 == usize::from(VK_ESCAPE.0) {
                        suppress_next_escape_char(hwnd);
                    }
                    return LRESULT(0);
                }
                #[cfg(feature = "shell-chrome")]
                clear_suppressed_escape_char(hwnd);
                // A page's own window passes these keys through the accelerator callback. A
                // terminal keeps its control keys, and a held key counts once.
                #[cfg(feature = "browser-runtime")]
                if lparam.0 & (1 << 30) == 0
                    && focused_input_host_panel(hwnd).is_none()
                    && crate::browser_shortcut_key(wparam.0 as u32)
                {
                    return LRESULT(0);
                }
                if handle_host_panel_key_message(hwnd, msg, wparam, lparam) {
                    return LRESULT(0);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            // Alt is down for Ctrl+Alt+\, so the shell sees it as a system
            // key when its own chrome has focus; the WebView path above sees
            // the same chord through the accelerator callback.
            WindowsAndMessaging::WM_SYSKEYDOWN => {
                #[cfg(feature = "shell-chrome")]
                if sidebar_peek::handle_aside_key(hwnd, wparam.0 as u32, lparam.0 & (1 << 30) != 0)
                {
                    return LRESULT(0);
                }
                #[cfg(feature = "shell-chrome")]
                if is_first_alt_left(wparam, lparam)
                    && !host_panel_keeps_back(hwnd)
                    && go_back(hwnd)
                {
                    return LRESULT(0);
                }
                // Alt+F4 stays the system's. F10 alone opens the window menu, so a terminal that
                // took it ends here; any other Alt chord still reaches DefWindowProc, which
                // otherwise takes the release of Alt for a lone press and opens the menu.
                let vk = wparam.0;
                if vk != usize::from(VK_F4.0)
                    && handle_host_panel_key_message(hwnd, msg, wparam, lparam)
                    && vk == usize::from(VK_F10.0)
                {
                    return LRESULT(0);
                }
                unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WM_LINGXIA_RUN_CALLBACK => {
                run_posted_window_callback(wparam);
                LRESULT(0)
            }
            _ if lingxia_platform::windows::taskbar_button_created(hwnd_handle(hwnd), msg) => {
                LRESULT(0)
            }
            _ => unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    // Host windows live on the thread that owns every WebView controller, so
    // host layout never waits on another UI thread.
    if !is_webview_ui_thread() {
        let webtag = webtag.clone();
        return run_on_webview_ui_thread(move || create_webview_parent_window(&webtag))
            .unwrap_or_else(|| {
                Err(WebViewError::WebView(
                    "WebView UI thread dropped host window creation".to_string(),
                ))
            });
    }

    // No CS_HREDRAW/CS_VREDRAW: they invalidate the whole window on every
    // resize step. WM_SIZE already invalidates chrome windows explicitly, and
    // the buffered WM_PAINT keeps that repaint tear-free. CS_DBLCLKS is
    // required for the client-area WM_LBUTTONDBLCLK the chrome double-click
    // path (e.g. terminal tab rename) relies on.
    let class = WNDCLASSW {
        style: WindowsAndMessaging::CS_DBLCLKS,
        lpfnWndProc: Some(window_proc),
        hCursor: unsafe { WindowsAndMessaging::LoadCursorW(None, WindowsAndMessaging::IDC_ARROW) }
            .unwrap_or_default(),
        lpszClassName: w!("LingXiaWebViewParent"),
        ..Default::default()
    };

    unsafe {
        WindowsAndMessaging::RegisterClassW(&class);
        let user_data = Box::new(webtag.key().to_string());
        let user_data_ptr = Box::into_raw(user_data);
        #[cfg(not(feature = "runtime"))]
        let assign_tray_popover = false;
        // An isolated window can be the first view created by control Logic.
        #[cfg(feature = "runtime")]
        let assign_tray_popover = TRAY_POPOVER_HWND.load(Ordering::Relaxed) == 0 && {
            let (appid, path) = webtag.extract_parts();
            crate::tray_icon::owns_popover(&appid)
                && lxapp::try_get(&appid)
                    .and_then(|app| app.get_page(&path))
                    .is_some_and(|page| page.webtag() == *webtag)
        };
        #[cfg(feature = "runtime")]
        let frame = assign_tray_popover
            .then(crate::tray_icon::popover_frame_at_icon)
            .flatten();
        #[cfg(not(feature = "runtime"))]
        let frame = None;
        let (origin_x, origin_y, width, height) = frame.unwrap_or_else(initial_window_frame);
        let style = if assign_tray_popover {
            // Exclusive tray popover: no caption, no close box. Dismiss is
            // click-outside, tray-toggle, Esc, or Quit — like Steam / Discord / Clash.
            WINDOW_STYLE(WS_POPUP.0)
        } else if windows_chrome_renderer().is_some() {
            WINDOW_STYLE(
                WS_POPUP.0 | WS_SIZEBOX.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0,
            )
        } else {
            WS_OVERLAPPEDWINDOW
        };
        // First launches are centered instead of accepting the WS_POPUP
        // default of (0, 0). A saved frame is applied if this window becomes
        // the primary host.
        // Only the tray popover is TOOLWINDOW. More/workspace must stay on
        // the taskbar and keep a real caption so the user can drag them.
        let ex_style = if assign_tray_popover {
            WindowsAndMessaging::WS_EX_TOOLWINDOW | WindowsAndMessaging::WS_EX_TOPMOST
        } else {
            WINDOW_EX_STYLE::default()
        };
        // Title the window with the app's product name so taskbar tooltips and
        // Alt+Tab distinguish apps sharing this exe (e.g. two dev runners).
        // Show paths that pass an explicit title re-title later; this covers
        // paths that never do (the device-framed group present).
        let title = to_wide(&default_window_title());
        let result = WindowsAndMessaging::CreateWindowExW(
            ex_style,
            w!("LingXiaWebViewParent"),
            PCWSTR(title.as_ptr()),
            style,
            origin_x,
            origin_y,
            width,
            height,
            default_host_parent_window(DEFAULT_HOST_HEADLESS.load(Ordering::Acquire)),
            None,
            LibraryLoader::GetModuleHandleW(None)
                .ok()
                .map(|module| HINSTANCE(module.0)),
            Some(user_data_ptr.cast()),
        );
        match result {
            Ok(hwnd) => {
                if assign_tray_popover {
                    TRAY_POPOVER_HWND.store(hwnd_handle(hwnd), Ordering::Relaxed);
                    apply_tray_popover_frame(hwnd);
                }
                // Give DWM the final non-client shape while the HWND is still
                // hidden. WebView2 may attach its composition target before
                // the presentation path gets a chance to apply this frame.
                if !assign_tray_popover {
                    if windows_chrome_renderer().is_some() {
                        prepare_shell_window_for_presentation(hwnd)?;
                    } else {
                        apply_native_window_dressing(hwnd);
                    }
                }
                register_window_handle(webtag.key(), hwnd);
                invoke_host_window_created_handler(hwnd);
                Ok(WindowsWebViewNativeView {
                    window: hwnd_handle(hwnd),
                })
            }
            Err(err) => {
                let _ = Box::from_raw(user_data_ptr);
                Err(WebViewError::WebView(format!(
                    "CreateWindowExW failed: {err}"
                )))
            }
        }
    }
}

/// Initial title for webview host windows: the app's product name when the
/// runtime is up (per-app in the dev runner), else the generic fallback.
fn default_window_title() -> String {
    #[cfg(feature = "runtime")]
    if let Some(name) = lingxia::app::product_name()
        .map(str::to_string)
        .filter(|value| !value.trim().is_empty())
    {
        return name;
    }
    "LingXia WebView".to_string()
}

pub fn post_to_window_thread(window: isize, callback: Box<dyn FnOnce() + Send>) -> bool {
    if window == 0 {
        return false;
    }
    let raw = Box::into_raw(Box::new(callback));
    let posted = unsafe {
        WindowsAndMessaging::PostMessageW(
            Some(hwnd_from_handle(window)),
            WM_LINGXIA_RUN_CALLBACK,
            WPARAM(raw as usize),
            LPARAM(0),
        )
        .is_ok()
    };
    if !posted {
        drop(unsafe { Box::from_raw(raw) });
    }
    posted
}

/// Runs one state transition on the owner thread of `window` and waits for it
/// to finish. Keeping multi-step host mutations inside one window callback
/// prevents `WM_PAINT` from observing their intermediate registry state.
pub(crate) fn run_on_window_thread_sync<T: Send + 'static>(
    window: isize,
    callback: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    if window == 0 {
        return Err("window handle is unavailable".to_string());
    }
    let hwnd = hwnd_from_handle(window);
    let owner_thread = unsafe { WindowsAndMessaging::GetWindowThreadProcessId(hwnd, None) };
    if owner_thread == 0 {
        return Err("window owner thread is unavailable".to_string());
    }
    if owner_thread == unsafe { GetCurrentThreadId() } {
        return Ok(callback());
    }

    const PENDING: u8 = 0;
    const RUNNING: u8 = 1;
    const CANCELLED: u8 = 2;

    let state = Arc::new(AtomicU8::new(PENDING));
    let callback_state = state.clone();
    let (done_tx, done_rx) = std::sync::mpsc::sync_channel(1);
    if !post_to_window_thread(
        window,
        Box::new(move || {
            if callback_state
                .compare_exchange(PENDING, RUNNING, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                return;
            }
            let _ = done_tx.send(callback());
        }),
    ) {
        return Err("failed to dispatch to the window thread".to_string());
    }
    match done_rx.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(result) => Ok(result),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            Err("window-thread callback was dropped".to_string())
        }
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            if state
                .compare_exchange(PENDING, CANCELLED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                return Err("window-thread callback timed out before starting".to_string());
            }
            // Once the callback has begun mutating host state, returning an
            // error would let the caller reject while a ghost surface opens.
            done_rx
                .recv()
                .map_err(|_| "running window-thread callback was dropped".to_string())
        }
    }
}

fn run_posted_window_callback(wparam: WPARAM) {
    let raw = wparam.0 as *mut Box<dyn FnOnce() + Send>;
    if raw.is_null() {
        return;
    }
    let callback = unsafe { Box::from_raw(raw) };
    callback();
}

/// Escape by itself. A key held down closes one float, not the next as well.
fn is_first_escape(msg: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    msg == WindowsAndMessaging::WM_KEYDOWN
        && wparam.0 == usize::from(VK_ESCAPE.0)
        && lparam.0 & (1 << 30) == 0
        && [VK_SHIFT, VK_CONTROL].map(|key| key_is_down(key.0 as i32)) == [false; 2]
}

/// Alt+Left by itself. A key held down goes back one page, not to the first.
#[cfg(feature = "shell-chrome")]
fn is_first_alt_left(wparam: WPARAM, lparam: LPARAM) -> bool {
    wparam.0 == usize::from(windows::Win32::UI::Input::KeyboardAndMouse::VK_LEFT.0)
        && lparam.0 & (1 << 30) == 0
        && [VK_MENU, VK_SHIFT, VK_CONTROL].map(|key| key_is_down(key.0 as i32))
            == [true, false, false]
}

fn invoke_close_handler(webtag_key: &str) -> bool {
    let handler = webview_close_handler(webtag_key);
    if let Some(handler) = handler {
        let _ = std::thread::Builder::new()
            .name(format!("lingxia-windows-close-{webtag_key}"))
            .spawn(move || handler());
        true
    } else {
        false
    }
}

fn invoke_button_close_handler(webtag_key: &str) -> bool {
    let handler = webview_close_handler(webtag_key);
    // Focus goes back to an owner the user can still see; keep a minimized
    // one (SW_RESTORE brings it back). A hidden owner must stay hidden:
    // SW_SHOW would flash a parked page parent — an empty device-framed
    // duplicate at its stale position — until the next present converges it.
    let owner = floating_overlay_owner(webtag_key)
        .filter(|owner| is_window_visible(*owner))
        .map(hwnd_handle);
    if let Some(handler) = handler {
        let key = webtag_key.to_string();
        let _ = std::thread::Builder::new()
            .name(format!("lingxia-windows-close-{key}"))
            .spawn(move || {
                handler();
                if let Some(owner) = owner {
                    restore_and_focus_host_window(owner);
                }
            });
        true
    } else {
        false
    }
}

#[cfg(feature = "runtime")]
fn should_hide_window_on_close(hwnd: HWND) -> bool {
    // Runner windows end their dev session even when a tray is installed.
    if std::env::var_os("LINGXIA_RUNNER").is_some() {
        return false;
    }
    crate::tray_icon::is_installed()
        && (is_exclusive_tray_host() || primary_host_window_except(None) == Some(hwnd))
}

/// Whether closing `hwnd`, which ends the app, waits for the user's answer about the programs
/// still running in terminals.
#[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
fn asks_before_quit(hwnd: HWND) -> bool {
    static AGREED: AtomicBool = AtomicBool::new(false);
    if AGREED.swap(false, Ordering::AcqRel) {
        return false;
    }
    let window = hwnd_handle(hwnd);
    crate::shell::terminal_panel::ask_to_quit(Some(window), move || {
        AGREED.store(true, Ordering::Release);
        unsafe {
            let _ = WindowsAndMessaging::PostMessageW(
                Some(hwnd_from_handle(window)),
                WindowsAndMessaging::WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            );
        }
    })
}

fn invoke_window_close_handler(hwnd: HWND) -> bool {
    let mut candidates = Vec::new();
    if let Some(main_key) = PRESENTED_GROUP_MAIN
        .get()
        .and_then(|presented| presented.lock().ok())
        .and_then(|presented| {
            presented
                .get(&hwnd_handle(hwnd))
                .map(|entry| entry.covered_key.clone())
        })
    {
        candidates.push(main_key);
    }
    if let Some(active_key) = active_webtag_key_for_window(hwnd) {
        candidates.push(active_key);
    }
    if let Some(owner_key) = window_webtag_key(hwnd) {
        candidates.push(owner_key);
    }
    let mut seen = HashSet::new();
    candidates
        .into_iter()
        .filter(|key| seen.insert(key.clone()))
        .any(|key| invoke_close_handler(&key))
}

enum Utf16Unit {
    Character(char),
    Pending,
    Invalid,
}

/// Decodes one `WM_CHAR` unit. A character outside the BMP arrives as two messages.
fn utf16_character(unit: u16) -> Utf16Unit {
    thread_local! {
        static HIGH_SURROGATE: std::cell::Cell<Option<u16>> = const { std::cell::Cell::new(None) };
    }
    let high = HIGH_SURROGATE.take();
    if (0xD800..0xDC00).contains(&unit) {
        HIGH_SURROGATE.set(Some(unit));
        return Utf16Unit::Pending;
    }
    char::decode_utf16(
        high.into_iter()
            .filter(|_| (0xDC00..0xE000).contains(&unit))
            .chain([unit]),
    )
    .next()
    .and_then(Result::ok)
    .map_or(Utf16Unit::Invalid, Utf16Unit::Character)
}

/// The key behind the next `WM_CHAR`, which only carries what it typed.
#[derive(Clone, Copy, Default)]
struct PressedKey {
    base: Option<char>,
    repeat: bool,
}

/// What a key types without modifiers.
fn unmodified_character(vk: u32) -> Option<char> {
    let code = unsafe { MapVirtualKeyW(vk, MAPVK_VK_TO_CHAR) };
    // The top bit marks a dead key.
    char::from_u32(code & 0x7fff_ffff)
        .filter(|ch| *ch != '\0')
        .and_then(|ch| ch.to_lowercase().next())
}

/// Shift, Control and Alt arrive without their side.
fn sided_key(vk: u32, lparam: LPARAM) -> u32 {
    let extended = lparam.0 & (1 << 24) != 0;
    match vk {
        0x10 => {
            let scan_code = (lparam.0 >> 16) as u32 & 0xff;
            unsafe { MapVirtualKeyW(scan_code, MAPVK_VSC_TO_VK_EX) }
        }
        0x11 => 0xa2 + u32::from(extended),
        0x12 => 0xa4 + u32::from(extended),
        _ => vk,
    }
}

fn handle_host_panel_key_message(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    thread_local! {
        static PRESSED: std::cell::Cell<PressedKey> = const {
            std::cell::Cell::new(PressedKey { base: None, repeat: false })
        };
    }
    let Some(panel_id) = focused_input_host_panel(hwnd) else {
        return false;
    };
    let Some(handler) = host_panel_input_handler(&panel_id) else {
        return false;
    };
    let character = if matches!(
        msg,
        WindowsAndMessaging::WM_CHAR | WindowsAndMessaging::WM_SYSCHAR
    ) {
        match utf16_character(wparam.0 as u16) {
            Utf16Unit::Character(character) => Some(character),
            // The pair completes with the next message.
            Utf16Unit::Pending => return true,
            Utf16Unit::Invalid => None,
        }
    } else {
        None
    };
    let release = matches!(
        msg,
        WindowsAndMessaging::WM_KEYUP | WindowsAndMessaging::WM_SYSKEYUP
    );
    let pressed = matches!(
        msg,
        WindowsAndMessaging::WM_KEYDOWN | WindowsAndMessaging::WM_SYSKEYDOWN
    );
    let vk = if pressed || release {
        sided_key(wparam.0 as u32, lparam)
    } else {
        0
    };
    let key = if pressed || release {
        PressedKey {
            base: unmodified_character(vk),
            repeat: pressed && lparam.0 & (1 << 30) != 0,
        }
    } else {
        PRESSED.get()
    };
    if pressed {
        PRESSED.set(key);
    }
    let event = WindowsHostPanelKeyEvent {
        vk,
        ctrl: key_is_down(VK_CONTROL.0 as i32),
        shift: key_is_down(VK_SHIFT.0 as i32),
        alt: key_is_down(VK_MENU.0 as i32),
        meta: key_is_down(VK_LWIN.0 as i32) || key_is_down(VK_RWIN.0 as i32),
        character,
        base: key.base,
        repeat: key.repeat,
        release,
    };
    let used = handler(event);
    #[cfg(feature = "shell-chrome")]
    if used {
        SIDEBAR_PRESSED_LAST.store(false, Ordering::Relaxed);
    }
    used
}

fn key_is_down(vk: i32) -> bool {
    unsafe { GetKeyState(vk) < 0 }
}

/// Draws what an input method composes in the focused terminal, which then needs no window of the
/// system for it. Returns whether the message has been dealt with.
#[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
fn show_terminal_composition(hwnd: HWND, msg: u32, lparam: LPARAM) -> bool {
    let Some(panel_id) =
        focused_input_host_panel(hwnd).filter(|panel_id| crate::shell::is_terminal_panel(panel_id))
    else {
        return false;
    };
    if msg == WindowsAndMessaging::WM_IME_ENDCOMPOSITION {
        crate::shell::terminal_grid::set_composition(&panel_id, None);
        return false;
    }
    let _ = sync_terminal_ime_position(hwnd);
    if msg == WindowsAndMessaging::WM_IME_STARTCOMPOSITION {
        return true;
    }
    let composed = unsafe {
        let context = ImmGetContext(hwnd);
        if context.is_invalid() {
            return false;
        }
        let bytes = ImmGetCompositionStringW(context, GCS_COMPSTR, None, 0).max(0) as usize;
        let mut text = vec![0u16; bytes / 2];
        ImmGetCompositionStringW(
            context,
            GCS_COMPSTR,
            Some(text.as_mut_ptr().cast()),
            bytes as u32,
        );
        let caret = ImmGetCompositionStringW(context, GCS_CURSORPOS, None, 0).max(0) as usize;
        let _ = ImmReleaseContext(hwnd, context);
        let before = String::from_utf16_lossy(&text[..caret.min(text.len())]);
        (String::from_utf16_lossy(&text), before.chars().count())
    };
    let composed = Some(composed).filter(|(text, _)| !text.is_empty());
    crate::shell::terminal_grid::set_composition(&panel_id, composed);
    // The system turns what was chosen into characters typed.
    lparam.0 as u32 & GCS_RESULTSTR.0 == 0
}

/// Positions Windows IME UI at the focused terminal's painted cursor. The
/// terminal is a custom-drawn host panel, so Windows has no native edit caret
/// from which it could infer these coordinates.
#[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
fn sync_terminal_ime_position(hwnd: HWND) -> bool {
    let Some(panel_id) =
        focused_input_host_panel(hwnd).filter(|panel_id| crate::shell::is_terminal_panel(panel_id))
    else {
        return false;
    };
    let Some(cursor) = crate::shell::terminal_grid::focused_cursor_rect(&panel_id) else {
        return false;
    };

    unsafe {
        let context = ImmGetContext(hwnd);
        if context.is_invalid() {
            return false;
        }
        let point = POINT {
            x: cursor.left,
            y: cursor.top,
        };
        let composition = COMPOSITIONFORM {
            dwStyle: CFS_POINT,
            ptCurrentPos: point,
            rcArea: cursor,
        };
        let candidate = CANDIDATEFORM {
            dwIndex: 0,
            dwStyle: CFS_EXCLUDE,
            ptCurrentPos: point,
            rcArea: cursor,
        };
        let composition_set = ImmSetCompositionWindow(context, &composition).as_bool();
        let candidate_set = ImmSetCandidateWindow(context, &candidate).as_bool();
        let _ = ImmReleaseContext(hwnd, context);
        composition_set || candidate_set
    }
}

/// The native panel that gets what is typed into the host window `hwnd`.
pub(crate) fn focused_input_host_panel(hwnd: HWND) -> Option<String> {
    if let Some(panel_id) = FOCUSED_HOST_PANEL
        .get()
        .and_then(|focused| focused.lock().ok())
        .and_then(|focused| focused.clone())
        && visible_host_panel_accepts_input(&panel_id)
        && host_panel_is_in(&panel_id, hwnd)
    {
        return Some(panel_id);
    }
    visible_input_host_panels()
        .into_iter()
        .find(|panel_id| host_panel_is_in(panel_id, hwnd))
}

/// Whether the panel is in the host window `hwnd`, or in none yet.
fn host_panel_is_in(panel_id: &str, hwnd: HWND) -> bool {
    #[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
    return crate::shell::terminal_grid::panel_window(panel_id)
        .is_none_or(|window| window == hwnd_handle(hwnd));
    #[cfg(not(all(feature = "shell-chrome", feature = "terminal-runtime")))]
    {
        let _ = (panel_id, hwnd);
        true
    }
}

/// Typing reaches a visible terminal from anywhere in the window. Back does so only until the
/// sidebar is pressed.
#[cfg(feature = "shell-chrome")]
fn host_panel_keeps_back(hwnd: HWND) -> bool {
    !SIDEBAR_PRESSED_LAST.load(Ordering::Relaxed) && focused_input_host_panel(hwnd).is_some()
}

fn visible_input_host_panels() -> Vec<String> {
    let visible = VISIBLE_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .map(|panels| panels.clone())
        .unwrap_or_default();
    let Some(panels) = HOST_PANELS.get().and_then(|panels| panels.lock().ok()) else {
        return Vec::new();
    };
    panels
        .keys()
        .filter(|panel_id| {
            visible.contains(*panel_id) && host_panel_input_handler(panel_id).is_some()
        })
        .cloned()
        .collect()
}

fn visible_host_panel_accepts_input(panel_id: &str) -> bool {
    VISIBLE_PANELS
        .get()
        .and_then(|panels| panels.lock().ok())
        .is_some_and(|panels| panels.contains(panel_id))
        && HOST_PANELS
            .get()
            .and_then(|panels| panels.lock().ok())
            .is_some_and(|panels| panels.contains_key(panel_id))
        && host_panel_input_handler(panel_id).is_some()
}

fn is_top_level_window(hwnd: HWND) -> bool {
    unsafe {
        WindowsAndMessaging::GetParent(hwnd)
            .map(|parent| parent.0.is_null())
            .unwrap_or(true)
    }
}

static RELAUNCH_PROMOTE: OnceLock<AtomicBool> = OnceLock::new();

/// True for the duration of a post-update relaunch's startup. The update helper
/// drops a `.lx-update-relaunch` marker next to the exe; we read and delete it
/// once (so normal launches are unaffected) and keep the flag set until the
/// first main window has been centered + foregrounded. While set, every
/// preloaded host window is created already centered, so whichever one becomes
/// visible lands centered regardless of the show order - no window race.
fn relaunch_promote_active() -> bool {
    RELAUNCH_PROMOTE
        .get_or_init(|| AtomicBool::new(consume_update_relaunch_marker()))
        .load(Ordering::SeqCst)
}

fn deactivate_relaunch_promote() {
    if let Some(flag) = RELAUNCH_PROMOTE.get() {
        flag.store(false, Ordering::SeqCst);
    }
}

fn consume_update_relaunch_marker() -> bool {
    let Some(marker) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(".lx-update-relaunch")))
    else {
        return false;
    };
    if marker.exists() {
        let _ = std::fs::remove_file(&marker);
        true
    } else {
        false
    }
}

/// Frame (`x`, `y`, `width`, `height`, physical px) a new host window is
/// created at: centered on the work area of the monitor under the cursor.
fn initial_window_frame() -> (i32, i32, i32, i32) {
    let explicit = default_window_size_override();
    if let Some((work, dpi)) = cursor_monitor_work_area_and_dpi() {
        let (width, height) = physical_initial_window_size(work, dpi, explicit);
        let (x, y) = centered_origin(work, width, height);
        return (x, y, width, height);
    }
    let (width, height) = explicit.unwrap_or((
        lingxia_shell::DEFAULT_MAIN_WINDOW_SIZE.0 as i32,
        lingxia_shell::DEFAULT_MAIN_WINDOW_SIZE.1 as i32,
    ));
    (
        WindowsAndMessaging::CW_USEDEFAULT,
        WindowsAndMessaging::CW_USEDEFAULT,
        width,
        height,
    )
}

/// Physical size for a first window on `work` at `dpi`. Sizes are logical — an
/// unscaled 1024 on a 150% display is 683 logical px, inside the Medium
/// breakpoint where the sidebar collapses to a rail — so both an explicit size
/// and the shared default scale by the monitor DPI, then fit the work area.
fn physical_initial_window_size(work: RECT, dpi: u32, explicit: Option<(i32, i32)>) -> (i32, i32) {
    let scale = f64::from(if dpi == 0 { 96 } else { dpi }) / 96.0;
    let work_width = (work.right - work.left).max(1);
    let work_height = (work.bottom - work.top).max(1);
    let (width, height) = explicit
        .map(|(width, height)| (f64::from(width), f64::from(height)))
        .unwrap_or_else(|| {
            lingxia_shell::initial_main_window_size(
                f64::from(work_width) / scale,
                f64::from(work_height) / scale,
            )
        });
    let physical = |value: f64, max: i32| ((value * scale).round() as i32).clamp(1, max);
    (physical(width, work_width), physical(height, work_height))
}

fn centered_origin(work: RECT, width: i32, height: i32) -> (i32, i32) {
    (
        work.left + ((work.right - work.left) - width).max(0) / 2,
        work.top + ((work.bottom - work.top) - height).max(0) / 2,
    )
}

/// The app opens where the user is looking: the monitor under the cursor.
fn cursor_monitor_work_area_and_dpi() -> Option<(RECT, u32)> {
    let mut cursor = POINT::default();
    // A failed read leaves (0, 0), which is on the primary monitor.
    let _ = unsafe { WindowsAndMessaging::GetCursorPos(&mut cursor) };
    let monitor = unsafe { MonitorFromPoint(cursor, MONITOR_DEFAULTTOPRIMARY) };
    let info = monitor_info(monitor)?;
    Some((info.rcWork, monitor_dpi(monitor)))
}

fn monitor_info(monitor: HMONITOR) -> Option<MONITORINFO> {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(monitor, &mut info) }
        .as_bool()
        .then_some(info)
}

pub(crate) fn monitor_dpi(monitor: HMONITOR) -> u32 {
    use windows::Win32::UI::HiDpi;
    let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
    let dpi = unsafe {
        if HiDpi::GetDpiForMonitor(monitor, HiDpi::MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y)
            .is_ok()
            && dpi_x != 0
        {
            dpi_x
        } else {
            HiDpi::GetDpiForSystem()
        }
    };
    if dpi == 0 { 96 } else { dpi }
}

/// `GetWindowPlacement` reports the normal rect in workspace coordinates,
/// which exclude a top/left taskbar; screen coordinates add it back.
fn workspace_to_screen(rect: RECT, monitor: RECT, work: RECT) -> RECT {
    let dx = work.left - monitor.left;
    let dy = work.top - monitor.top;
    RECT {
        left: rect.left + dx,
        top: rect.top + dy,
        right: rect.right + dx,
        bottom: rect.bottom + dy,
    }
}

/// A window minimized out of the maximized state still reopens maximized.
fn placement_is_maximized(placement: &WindowsAndMessaging::WINDOWPLACEMENT) -> bool {
    let show = placement.showCmd as i32;
    show == WindowsAndMessaging::SW_SHOWMAXIMIZED.0
        || (show == WindowsAndMessaging::SW_SHOWMINIMIZED.0
            && placement
                .flags
                .contains(WindowsAndMessaging::WPF_RESTORETOMAXIMIZED))
}

fn persisted_window_rect(frame: lingxia_shell::WindowFrame) -> Option<RECT> {
    let left = rounded_i32(frame.x)?;
    let top = rounded_i32(frame.y)?;
    let right = rounded_i32(frame.x + frame.width)?;
    let bottom = rounded_i32(frame.y + frame.height)?;
    let raw_width = i64::from(right) - i64::from(left);
    let raw_height = i64::from(bottom) - i64::from(top);
    if !(1..=i64::from(i32::MAX)).contains(&raw_width)
        || !(1..=i64::from(i32::MAX)).contains(&raw_height)
    {
        return None;
    }
    let rect = RECT {
        left,
        top,
        right,
        bottom,
    };
    let monitor = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST) };
    let work = monitor_info(monitor)?.rcWork;
    Some(fit_rect_to_work_area(rect, work, monitor_dpi(monitor)))
}

/// Clamp a saved rect onto `work`, keeping the logical minimum size at `dpi`.
fn fit_rect_to_work_area(mut rect: RECT, work: RECT, dpi: u32) -> RECT {
    let dpi = dpi.max(96) as i32;
    let max_width = (work.right - work.left).max(1);
    let max_height = (work.bottom - work.top).max(1);
    let min_width = (MAIN_WINDOW_MIN_WIDTH * dpi / 96).min(max_width);
    let min_height = (MAIN_WINDOW_MIN_HEIGHT * dpi / 96).min(max_height);
    let width = (rect.right - rect.left).clamp(min_width, max_width);
    let height = (rect.bottom - rect.top).clamp(min_height, max_height);
    rect.left = rect.left.clamp(work.left, work.right - width);
    rect.top = rect.top.clamp(work.top, work.bottom - height);
    rect.right = rect.left + width;
    rect.bottom = rect.top + height;
    rect
}

fn rounded_i32(value: f64) -> Option<i32> {
    let value = value.round();
    (value.is_finite() && value >= f64::from(i32::MIN) && value <= f64::from(i32::MAX))
        .then_some(value as i32)
}

fn restore_primary_window_frame(hwnd: HWND) {
    if is_tray_popover(hwnd) || DEFAULT_HOST_HEADLESS.load(Ordering::Acquire) {
        return;
    }
    // A simulated device's window is sized by its frame spec, not by the
    // user. Restoring a persisted shell frame here — min-clamped to
    // MAIN_WINDOW_MIN_WIDTH — stretches the screen past the bezel and
    // strands the capsule chrome outside the device.
    #[cfg(feature = "device-frame")]
    if crate::device_frame::window_has_device_frame(hwnd_handle(hwnd)) {
        return;
    }
    let Some(frame) = lingxia_shell::window_frame() else {
        return;
    };
    let Some(rect) = persisted_window_rect(frame) else {
        return;
    };
    if RESTORED_WINDOW_FRAME
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    let restored = unsafe {
        WindowsAndMessaging::SetWindowPos(
            hwnd,
            None,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            WindowsAndMessaging::SWP_NOZORDER | WindowsAndMessaging::SWP_NOACTIVATE,
        )
        .is_ok()
    };
    if !restored {
        RESTORED_WINDOW_FRAME.store(false, Ordering::Release);
        return;
    }
    // The window is usually still hidden here, and SetWindowPlacement with
    // SW_SHOWMAXIMIZED would show it before its content is ready; maximize on
    // the first show instead. The rect above stays the restore-down frame.
    if frame.maximized {
        PENDING_RESTORE_MAXIMIZE.store(hwnd_handle(hwnd), Ordering::Release);
        if is_window_visible(hwnd) && !is_minimized(hwnd) {
            apply_pending_restore_maximize(hwnd);
        }
    }
}

fn apply_pending_restore_maximize(hwnd: HWND) {
    if PENDING_RESTORE_MAXIMIZE
        .compare_exchange(hwnd_handle(hwnd), 0, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        unsafe {
            let _ = WindowsAndMessaging::ShowWindow(hwnd, WindowsAndMessaging::SW_MAXIMIZE);
        }
    }
}

fn persist_primary_window_frame(hwnd: HWND) {
    if !is_window_visible(hwnd) {
        return;
    }
    persist_window_frame_if_primary(hwnd);
}

/// An lxapp restart destroys the primary host and presents its successor in a
/// new one. Save the outgoing frame (already hidden by then) and re-arm the
/// restore, or the successor opens at the centered default size.
fn hand_over_primary_window_frame(hwnd: HWND) {
    if DEFAULT_HOST_HEADLESS.load(Ordering::Acquire)
        || stored_primary_host_window() != Some(hwnd)
        || TRAY_POPOVER_HWND.load(Ordering::Relaxed) == hwnd_handle(hwnd)
    {
        return;
    }
    if persist_window_frame_if_primary(hwnd) {
        RESTORED_WINDOW_FRAME.store(false, Ordering::Release);
    }
    let _ = PENDING_RESTORE_MAXIMIZE.compare_exchange(
        hwnd_handle(hwnd),
        0,
        Ordering::AcqRel,
        Ordering::Acquire,
    );
}

fn persist_window_frame_if_primary(hwnd: HWND) -> bool {
    if is_tray_popover(hwnd)
        || !is_top_level_window(hwnd)
        || stored_primary_host_window().is_some_and(|primary| primary != hwnd)
    {
        return false;
    }
    // The simulator's frame-spec size is not a user-chosen shell size; saving
    // it would feed the min-width clamp a phone-sized rect on the next
    // restore.
    #[cfg(feature = "device-frame")]
    if crate::device_frame::window_has_device_frame(hwnd_handle(hwnd)) {
        return false;
    }

    let mut placement = WindowsAndMessaging::WINDOWPLACEMENT {
        length: std::mem::size_of::<WindowsAndMessaging::WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    if unsafe { WindowsAndMessaging::GetWindowPlacement(hwnd, &mut placement) }.is_err() {
        return false;
    }
    let mut rect = placement.rcNormalPosition;
    // Tool windows already report screen coordinates.
    let ex_style =
        unsafe { WindowsAndMessaging::GetWindowLongPtrW(hwnd, WindowsAndMessaging::GWL_EXSTYLE) }
            as u32;
    if ex_style & WindowsAndMessaging::WS_EX_TOOLWINDOW.0 == 0
        && let Some(info) =
            monitor_info(unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST) })
    {
        rect = workspace_to_screen(rect, info.rcMonitor, info.rcWork);
    }
    let Some(frame) = lingxia_shell::WindowFrame::new(
        f64::from(rect.left),
        f64::from(rect.top),
        f64::from(rect.right - rect.left),
        f64::from(rect.bottom - rect.top),
        // A restored-maximized window maximizes on first show; one retired
        // before that is still the user's maximized window.
        placement_is_maximized(&placement)
            || PENDING_RESTORE_MAXIMIZE.load(Ordering::Acquire) == hwnd_handle(hwnd),
    ) else {
        return false;
    };
    match lingxia_shell::set_window_frame(frame) {
        Ok(()) => true,
        // A host-api-only build never opens the shell store.
        Err(lingxia_shell::ShellError::NotInitialized) => false,
        Err(error) => {
            log::warn!("could not persist the app window frame: {error}");
            false
        }
    }
}

/// Center `hwnd` on its monitor's work area. Runs on the window's own UI thread
/// (from `WM_WINDOWPOSCHANGED`), so it doesn't race the app's own layout.
fn center_relaunched_window(hwnd: HWND) {
    unsafe {
        if !RESTORED_WINDOW_FRAME.load(Ordering::Acquire) {
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let mut rc = RECT::default();
            if GetMonitorInfoW(monitor, &mut mi).as_bool()
                && WindowsAndMessaging::GetWindowRect(hwnd, &mut rc).is_ok()
            {
                let work = mi.rcWork;
                let w = rc.right - rc.left;
                let h = rc.bottom - rc.top;
                let x = work.left + (((work.right - work.left) - w) / 2).max(0);
                let y = work.top + (((work.bottom - work.top) - h) / 2).max(0);
                let _ = WindowsAndMessaging::SetWindowPos(
                    hwnd,
                    None,
                    x,
                    y,
                    0,
                    0,
                    WindowsAndMessaging::SWP_NOSIZE
                        | WindowsAndMessaging::SWP_NOZORDER
                        | WindowsAndMessaging::SWP_NOACTIVATE,
                );
            }
        }
    }
}

/// Hidden top-level windows are parked WebView parents, not open app windows.
/// Counting them keeps the message loop alive after the user closes the last
/// real host window, leaving a headless Runner and its dev session behind.
fn has_visible_top_level_host_window_except(excluded: HWND) -> bool {
    let Some(handles) = WEBTAG_WINDOWS.get().and_then(|handles| handles.lock().ok()) else {
        return false;
    };
    let mut seen = HashSet::new();
    handles.values().copied().any(|handle| {
        if !seen.insert(handle) {
            return false;
        }
        let hwnd = hwnd_from_handle(handle);
        registered_host_keeps_message_loop(
            hwnd_handle(excluded),
            handle,
            unsafe { WindowsAndMessaging::IsWindow(Some(hwnd)).as_bool() },
            is_top_level_window(hwnd),
            is_window_visible(hwnd),
        )
    })
}

fn registered_host_keeps_message_loop(
    excluded: isize,
    candidate: isize,
    exists: bool,
    top_level: bool,
    visible: bool,
) -> bool {
    candidate != excluded && exists && top_level && visible
}

fn invoke_host_window_created_handler(hwnd: HWND) {
    for handler in host_window_created_handlers() {
        handler(hwnd_handle(hwnd));
    }
}

fn register_window_handle(webtag_key: &str, hwnd: HWND) {
    // LxApp shutdown/reopen can reuse the same session-scoped WebTag key for a
    // new WebView2 controller. Its initial bounds belong to the new helper
    // HWND, so a cache hit from the retired controller must not suppress the
    // first geometry write after it joins the workspace.
    clear_webtag_content_bounds(webtag_key);
    set_window_handle(webtag_key, hwnd);
    let visibility = WEBTAG_VISIBILITY.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut visibility) = visibility.lock() {
        visibility.insert(webtag_key.to_string(), false);
    }
}

fn set_window_handle(webtag_key: &str, hwnd: HWND) {
    let handles = WEBTAG_WINDOWS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut handles) = handles.lock() {
        handles.insert(webtag_key.to_string(), hwnd_handle(hwnd));
    }
}

fn remove_window_handle(webtag_key: &str) {
    if let Some(handles) = WEBTAG_WINDOWS.get()
        && let Ok(mut handles) = handles.lock()
    {
        handles.remove(webtag_key);
    }
}

fn cleanup_window_state(webtag_key: &str, destroyed_window: HWND) {
    if !same_window_generation(
        window_handle_for_key(webtag_key).map(hwnd_handle),
        hwnd_handle(destroyed_window),
    ) {
        log::debug!(
            "Skipping stale window cleanup for {webtag_key}; a newer WebView generation is registered"
        );
        return;
    }
    notify_webtag_visibility(webtag_key, false);
    clear_surface_interaction(webtag_key);
    crate::refresh_bar::abort(webtag_key);
    #[cfg(feature = "components")]
    crate::pull_to_refresh::pull_ended(webtag_key);
    let removed_panel = cleanup_webview_panel(webtag_key);
    if let Some(hwnd) = window_handle_for_key(webtag_key) {
        clear_chrome_interaction(hwnd);
    }
    remove_window_handle(webtag_key);
    clear_host_active_webtag(webtag_key);
    if let Some(visibility) = WEBTAG_VISIBILITY.get()
        && let Ok(mut visibility) = visibility.lock()
    {
        visibility.remove(webtag_key);
    }
    clear_webtag_content_bounds(webtag_key);
    cleanup_webview_state(webtag_key);
    if let Some(active) = ACTIVE_WEBTAG.get()
        && let Ok(mut active) = active.lock()
        && active
            .as_ref()
            .is_some_and(|webtag| webtag.key() == webtag_key)
    {
        *active = None;
    }
    if removed_panel {
        sync_active_host_layout();
    }
}

fn same_window_generation(registered: Option<isize>, destroyed: isize) -> bool {
    registered == Some(destroyed)
}

fn cleanup_webview_panel(webtag_key: &str) -> bool {
    let panel_id = WEBVIEW_PANELS.get().and_then(|panels| {
        let mut panels = panels.lock().ok()?;
        let panel_id = panels
            .iter()
            .find(|(_, panel)| panel.webtag_key == webtag_key)
            .map(|(panel_id, _)| panel_id.clone())?;
        panels.remove(&panel_id);
        Some(panel_id)
    });
    let Some(panel_id) = panel_id else {
        return false;
    };
    mark_panel_visible(&panel_id, false);
    if let Some(tabs) = PANEL_TABS.get()
        && let Ok(mut tabs) = tabs.lock()
    {
        tabs.remove(&panel_id);
    }
    true
}

pub(crate) fn webtag_is_visible(webtag_key: &str) -> bool {
    WEBTAG_VISIBILITY
        .get()
        .and_then(|visibility| visibility.lock().ok())
        .and_then(|visibility| visibility.get(webtag_key).copied())
        .unwrap_or(false)
}

fn park_foreign_webview_controllers(host: HWND) -> StdResult<ParentRetirement> {
    // Snapshot before parking controllers. Never hold a registry lock across
    // those calls, and include panels as well as parked group mains.
    let children = lingxia_webview::platform::windows::list_content_webtags();
    let mut retirement = ParentRetirement::Ready;
    for tag in children {
        let Some(handler) = find_webview_handler(&tag) else {
            continue;
        };
        let native = hwnd_from_handle(handler.native_view().window);
        if native == host || !handler.has_parent_window(hwnd_handle(host)) {
            continue;
        }
        // The physical parent is rechecked when the park runs; presentation
        // may have moved it since this snapshot was captured.
        match handler.park_from_parent(hwnd_handle(host), hwnd_handle(native))? {
            ParkOutcome::Parked => {
                if let Some(windows) = WEBTAG_WINDOWS.get()
                    && let Ok(mut windows) = windows.lock()
                    && windows.get(tag.key()).copied() == Some(hwnd_handle(host))
                {
                    windows.insert(tag.key().to_string(), hwnd_handle(native));
                    // Keep this transition ahead of a newer presentation mapping.
                    notify_webtag_visibility(tag.key(), false);
                }
            }
            ParkOutcome::NotInParent => {}
            // Its parking window retires too, so it leaves with that owner.
            ParkOutcome::Deferred => retirement = ParentRetirement::Deferred,
        }
    }
    Ok(retirement)
}

enum VisibilityEvent {
    Webview(WebTag, bool),
    MainWindow(bool),
}

fn enqueue_visibility(event: VisibilityEvent) {
    static EVENTS: OnceLock<std::sync::mpsc::Sender<VisibilityEvent>> = OnceLock::new();
    let events = EVENTS.get_or_init(|| {
        let (sender, receiver) = std::sync::mpsc::channel::<VisibilityEvent>();
        std::thread::Builder::new()
            .name("lingxia-windows-visibility".to_string())
            .spawn(move || {
                for event in receiver {
                    match event {
                        VisibilityEvent::Webview(webtag, visible) => {
                            if let Some(handler) = webview_visibility_handler() {
                                handler(&webtag, visible);
                            }
                        }
                        VisibilityEvent::MainWindow(seen) => {
                            if let Some(handler) = host_window_seen_handler() {
                                handler(seen);
                            }
                        }
                    }
                }
            })
            .expect("Windows visibility worker");
        sender
    });
    let _ = events.send(event);
}

fn enqueue_webtag_lifecycle_visibility(webtag_key: &str, visible: bool) {
    // Final Hidden can arrive after the WebView registry entry is removed.
    enqueue_visibility(VisibilityEvent::Webview(WebTag::from(webtag_key), visible));
}

/// Tells the runtime when the user begins or ceases to see the main window. A window that has
/// not been shown yet says nothing.
fn report_main_window_seen(hwnd: HWND) {
    static SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
    static SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    use std::sync::atomic::Ordering;
    if is_tray_popover(hwnd)
        || stored_primary_host_window() != Some(hwnd)
        || first_window::is_out_of_sight(hwnd)
    {
        return;
    }
    let seen = is_window_visible(hwnd) && is_in_sight(hwnd);
    if seen {
        SHOWN.store(true, Ordering::Release);
    }
    if SHOWN.load(Ordering::Acquire) && SEEN.swap(seen, Ordering::AcqRel) != seen {
        enqueue_visibility(VisibilityEvent::MainWindow(seen));
    }
}

/// Not minimized, on another desktop or behind the lock screen.
fn is_in_sight(hwnd: HWND) -> bool {
    lock_leaves_seen(
        SESSION_LOCKED.load(std::sync::atomic::Ordering::Acquire),
        lingxia_platform::windows::automation_holds_screen(),
    ) && !first_window::is_hidden_by_cloak(hwnd)
        && !is_minimized(hwnd)
}

fn notify_webtag_visibility(webtag_key: &str, visible: bool) {
    // The layout pass that follows the window's return tells it.
    if visible
        && window_handle_for_key(webtag_key).is_some_and(|host| {
            is_put_away(host) || is_tray_popover(host) && !is_window_visible(host)
        })
    {
        return;
    }
    let visibility = WEBTAG_VISIBILITY.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut visibility) = visibility.lock()
        && visibility.get(webtag_key).copied() != Some(visible)
    {
        visibility.insert(webtag_key.to_string(), visible);
        // Enqueue while holding the state lock so concurrent OS callbacks
        // cannot reverse the order in which transitions were accepted.
        enqueue_webtag_lifecycle_visibility(webtag_key, visible);
    }
}

/// The session's screen is locked, from the lock and unlock notifications.
static SESSION_LOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(feature = "shell-chrome")]
thread_local! {
    static ENERGY_SAVER_WATCHES: std::cell::RefCell<
        HashMap<isize, windows::Win32::System::Power::HPOWERNOTIFY>,
    > = std::cell::RefCell::new(HashMap::new());
}

/// Toggling Energy Saver sends `WM_POWERBROADCAST` only to windows registered for it.
#[cfg(feature = "shell-chrome")]
fn watch_energy_saver(hwnd: HWND) {
    // GUID_POWER_SAVING_STATUS
    const POWER_SAVING_STATUS: windows::core::GUID =
        windows::core::GUID::from_u128(0xe00958c0_c213_4ace_ac77_fecced2eeea5);
    // SAFETY: a live window on its own thread; WM_DESTROY unregisters it.
    let watch = unsafe {
        windows::Win32::System::Power::RegisterPowerSettingNotification(
            windows::Win32::Foundation::HANDLE(hwnd.0),
            &POWER_SAVING_STATUS,
            WindowsAndMessaging::DEVICE_NOTIFY_WINDOW_HANDLE,
        )
    };
    match watch {
        Ok(watch) => ENERGY_SAVER_WATCHES.with_borrow_mut(|watches| {
            watches.insert(hwnd_handle(hwnd), watch);
        }),
        Err(error) => log::warn!("Energy Saver changes will not reach the shell: {error}"),
    }
}

#[cfg(feature = "shell-chrome")]
fn unwatch_energy_saver(hwnd: HWND) {
    let watch = ENERGY_SAVER_WATCHES.with_borrow_mut(|watches| watches.remove(&hwnd_handle(hwnd)));
    if let Some(watch) = watch {
        // SAFETY: registered by `watch_energy_saver` and removed above, so released once.
        let _ = unsafe { windows::Win32::System::Power::UnregisterPowerSettingNotification(watch) };
    }
}

/// A host hides its lxapp while it is minimized, hidden, cloaked (on another
/// virtual desktop) or behind a locked screen. Minimize and hide arrive as window
/// messages; lock and cloak are watched here.
fn watch_host_lifecycle(hwnd: HWND) {
    unsafe {
        let _ = windows::Win32::System::RemoteDesktop::WTSRegisterSessionNotification(
            hwnd,
            windows::Win32::System::RemoteDesktop::NOTIFY_FOR_THIS_SESSION,
        );
    }
    #[cfg(feature = "shell-chrome")]
    watch_energy_saver(hwnd);
    thread_local! {
        static CLOAK_HOOK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if CLOAK_HOOK.with(|hooked| hooked.replace(true)) {
        return;
    }
    // Out of context, so it calls back on this thread's message loop.
    unsafe {
        windows::Win32::UI::Accessibility::SetWinEventHook(
            WindowsAndMessaging::EVENT_OBJECT_CLOAKED,
            WindowsAndMessaging::EVENT_OBJECT_UNCLOAKED,
            None,
            Some(host_cloak_event),
            windows::Win32::System::Threading::GetCurrentProcessId(),
            0,
            WindowsAndMessaging::WINEVENT_OUTOFCONTEXT,
        );
    }
}

unsafe extern "system" fn host_cloak_event(
    _hook: windows::Win32::UI::Accessibility::HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if object == WindowsAndMessaging::OBJID_WINDOW.0 && !hwnd.is_invalid() {
        dispatch_host_lifecycle_visibility(hwnd);
    }
}

/// An automation run began or ended: behind a locked screen its pages show or hide.
pub(crate) fn automation_hold_changed() {
    for hwnd in registered_host_windows() {
        // On the window's thread, in turn with its lock and unlock messages.
        let window = hwnd_handle(hwnd);
        post_to_window_thread(
            window,
            Box::new(move || {
                if SESSION_LOCKED.load(std::sync::atomic::Ordering::Acquire) {
                    dispatch_host_lifecycle_visibility(hwnd_from_handle(window));
                }
            }),
        );
    }
}

/// An automation run counts as someone looking at a locked screen.
fn lock_leaves_seen(locked: bool, automation: bool) -> bool {
    !locked || automation
}

/// Tell the lxapp shown in `hwnd` whether the user can see it after a lock or cloak change.
fn dispatch_host_lifecycle_visibility(hwnd: HWND) {
    report_main_window_seen(hwnd);
    let seen = is_in_sight(hwnd);
    for webtag_key in shown_webtag_keys_in_host(hwnd) {
        dispatch_webtag_lifecycle_visibility(&webtag_key, seen);
    }
}

/// Input focus belongs to the lxapps whose pages `hwnd` shows, not to whichever lxapp is current.
#[cfg(feature = "components")]
fn dispatch_host_focus(hwnd: HWND, focused: bool) {
    let mut appids: Vec<String> = shown_webtag_keys_in_host(hwnd)
        .iter()
        .map(|key| WebTag::from(key.as_str()).extract_appid())
        .collect();
    appids.sort();
    appids.dedup();
    for appid in appids {
        if let Some(app) = lxapp::try_get(&appid) {
            app.set_host_window_focused(focused);
        }
    }
}

/// Every page shown in `hwnd`: its main, and the asides, panels and overlays it
/// owns. A page presented in another host, even from a parent parked here, is
/// not among them.
fn shown_webtag_keys_in_host(hwnd: HWND) -> Vec<String> {
    let mut keys: Vec<String> = WEBTAG_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .map(|windows| {
            windows
                .iter()
                .filter(|(_, window)| {
                    let window = hwnd_from_handle(**window);
                    window == hwnd
                        || unsafe {
                            WindowsAndMessaging::GetAncestor(
                                window,
                                WindowsAndMessaging::GA_ROOTOWNER,
                            )
                        } == hwnd
                })
                .map(|(key, _)| key.clone())
                .collect()
        })
        .unwrap_or_default();
    if let Some(active) = active_webtag_key_for_visibility(hwnd)
        && !keys.contains(&active)
    {
        keys.push(active);
    }
    keys.retain(|key| webtag_is_visible(key));
    keys
}

fn dispatch_webtag_lifecycle_visibility(webtag_key: &str, visible: bool) {
    let visibility = WEBTAG_VISIBILITY.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(visibility) = visibility.lock()
        && visibility.get(webtag_key).copied() == Some(true)
    {
        enqueue_webtag_lifecycle_visibility(webtag_key, visible);
    }
}

fn set_host_active_webtag(hwnd: HWND, webtag_key: &str) {
    let hosts = HOST_ACTIVE_WEBTAG.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut hosts) = hosts.lock() {
        hosts.insert(hwnd_handle(hwnd), webtag_key.to_string());
    }
    sync_active_webtag_host_ui(webtag_key);
}

fn sync_active_webtag_host_ui(webtag_key: &str) {
    let Some(webtag) = webtag_for_key(webtag_key) else {
        return;
    };
    let appid = webtag.extract_appid();
    if appid.is_empty() {
        return;
    }
    lingxia_platform::sync_windows_ui(&appid);
}

fn clear_host_active_webtag(webtag_key: &str) {
    if let Some(hosts) = HOST_ACTIVE_WEBTAG.get()
        && let Ok(mut hosts) = hosts.lock()
    {
        hosts.retain(|_, active_key| active_key != webtag_key);
    }
}

fn active_webtag_key_for_window(hwnd: HWND) -> Option<String> {
    HOST_ACTIVE_WEBTAG
        .get()
        .and_then(|hosts| hosts.lock().ok())
        .and_then(|hosts| hosts.get(&hwnd_handle(hwnd)).cloned())
        .or_else(|| window_webtag_key(hwnd))
}

fn active_webtag_key_for_visibility(hwnd: HWND) -> Option<String> {
    let key = active_webtag_key_for_window(hwnd)?;
    let presented_on = WEBTAG_WINDOWS
        .get()
        .and_then(|handles| handles.lock().ok())
        .and_then(|handles| handles.get(&key).copied());
    // A controller can be presented in a shared host while its original
    // parent is parked. Hiding that parent must not hide the presented page.
    same_window_generation(presented_on, hwnd_handle(hwnd)).then_some(key)
}

fn is_window_visible(hwnd: HWND) -> bool {
    unsafe { WindowsAndMessaging::IsWindowVisible(hwnd).as_bool() }
}

fn is_minimized(hwnd: HWND) -> bool {
    unsafe { WindowsAndMessaging::IsIconic(hwnd).as_bool() }
}

fn window_handle_for_key(webtag_key: &str) -> Option<HWND> {
    WEBTAG_WINDOWS
        .get()
        .and_then(|handles| handles.lock().ok())
        .and_then(|handles| handles.get(webtag_key).copied())
        .filter(|handle| unsafe {
            WindowsAndMessaging::IsWindow(Some(hwnd_from_handle(*handle))).as_bool()
        })
        .map(hwnd_from_handle)
}

fn window_webtag_key(hwnd: HWND) -> Option<String> {
    let raw =
        unsafe { WindowsAndMessaging::GetWindowLongPtrW(hwnd, WindowsAndMessaging::GWLP_USERDATA) }
            as *const String;
    if raw.is_null() {
        None
    } else {
        Some(unsafe { (*raw).clone() })
    }
}

/// Destroy a retired page's parent, unless the host has since presented another page in it:
/// that page's own windows are its children and would go with it.
fn destroy_parent_unless_hosting(webtag_key: &str, window: isize) {
    let hosting = WEBTAG_WINDOWS
        .get()
        .and_then(|windows| windows.lock().ok())
        .is_some_and(|windows| {
            windows
                .iter()
                .any(|(key, host)| *host == window && key != webtag_key)
        });
    if hosting || outlives_page(hwnd_from_handle(window)) {
        return;
    }
    cover::before_close(webtag_key);
    unsafe {
        let _ = WindowsAndMessaging::DestroyWindow(hwnd_from_handle(window));
    }
}

fn hwnd_from_handle(handle: isize) -> HWND {
    HWND(handle as *mut c_void)
}

fn is_window_handle_valid(handle: isize) -> bool {
    unsafe { WindowsAndMessaging::IsWindow(Some(hwnd_from_handle(handle))).as_bool() }
}

fn hwnd_handle(hwnd: HWND) -> isize {
    hwnd.0 as isize
}

fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod corner_paint_tests {
    use super::rounded_content_region;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{DeleteObject, PtInRegion};

    /// The chrome paints every pixel lying over half a pixel past a surface's arc; the
    /// surface's own clip holds the rest, so no corner pixel shows through the window.
    #[test]
    fn the_chrome_paints_every_pixel_beyond_a_rounded_surface_arc() {
        let rect = RECT {
            left: 30,
            top: 20,
            right: 150,
            bottom: 90,
        };
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        for r in [4, 6, 8, 13] {
            let region = rounded_content_region(rect, [r; 4]).unwrap();
            let centres = [
                (r, r),
                (width - r, r),
                (width - r, height - r),
                (r, height - r),
            ];
            for y in 0..height {
                for x in 0..width {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let beyond = centres.iter().any(|&(cx, cy)| {
                        let (dx, dy) = (px - cx as f32, py - cy as f32);
                        let in_corner = (dx < 0.0) == (cx == r) && (dy < 0.0) == (cy == r);
                        in_corner && (dx * dx + dy * dy).sqrt() > r as f32 + 0.5
                    });
                    // SAFETY: a region this test owns.
                    let excluded =
                        unsafe { PtInRegion(region, rect.left + x, rect.top + y) }.as_bool();
                    if beyond {
                        assert!(!excluded, "r={r} ({x},{y}) is painted by nobody");
                    }
                }
            }
            // SAFETY: the region this test made.
            let _ = unsafe { DeleteObject(region.into()) };
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "shell-chrome")]
    #[test]
    fn a_press_in_the_sidebar_takes_back_from_the_terminal() {
        use super::*;
        let panel = "back-key-test";
        let taken = std::sync::Arc::new(AtomicBool::new(false));
        let takes = taken.clone();
        lingxia_windows_contract::set_host_panel_input_handler(
            panel,
            std::sync::Arc::new(move |_| takes.load(Ordering::Relaxed)),
        );
        (HOST_PANELS.get_or_init(Default::default).lock().unwrap()).insert(
            panel.into(),
            HostPanelEntry {
                title: String::new(),
                body: String::new(),
                position: WindowsPanelPosition::Bottom,
                requested_size: None,
                docked: true,
                maximized: false,
                show_maximize: false,
            },
        );
        mark_panel_visible(panel, true);
        focus_host_panel(panel);
        assert!(host_panel_keeps_back(HWND::default()));
        SIDEBAR_PRESSED_LAST.store(true, Ordering::Relaxed);
        assert!(!host_panel_keeps_back(HWND::default()));
        let typed = || {
            handle_host_panel_key_message(
                HWND::default(),
                WindowsAndMessaging::WM_CHAR,
                WPARAM('a' as usize),
                LPARAM(0),
            )
        };
        assert!(!typed());
        assert!(!host_panel_keeps_back(HWND::default()));
        taken.store(true, Ordering::Relaxed);
        assert!(typed());
        assert!(host_panel_keeps_back(HWND::default()));
        mark_panel_visible(panel, false);
        assert!(!host_panel_keeps_back(HWND::default()));
        HOST_PANELS.get().unwrap().lock().unwrap().remove(panel);
        lingxia_windows_contract::clear_host_panel_input_handler(panel);
    }

    #[cfg(feature = "runtime")]
    #[test]
    fn a_tray_popover_hides_when_left_but_not_while_it_comes_up() {
        use super::*;
        let popover = unsafe {
            WindowsAndMessaging::CreateWindowExW(
                WindowsAndMessaging::WS_EX_TOOLWINDOW | WindowsAndMessaging::WS_EX_NOACTIVATE,
                w!("STATIC"),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        let marked = TRAY_POPOVER_HWND.swap(hwnd_handle(popover), Ordering::Relaxed);
        let _ = unsafe { WindowsAndMessaging::ShowWindow(popover, WindowsAndMessaging::SW_SHOWNA) };
        let left = WPARAM(WindowsAndMessaging::WA_INACTIVE as usize);
        let stays = [true, false].map(|showing| {
            POPOVER_SHOWING.set(showing);
            dismiss_tray_popover_on_deactivate(popover, left);
            is_window_visible(popover)
        });
        TRAY_POPOVER_HWND.store(marked, Ordering::Relaxed);
        let _ = unsafe { WindowsAndMessaging::DestroyWindow(popover) };
        assert_eq!(stays, [true, false]);
    }

    #[cfg(feature = "shell-chrome")]
    #[test]
    fn a_rail_popup_goes_with_the_window_that_hides() {
        use super::*;
        let owner = unsafe {
            WindowsAndMessaging::CreateWindowExW(
                WindowsAndMessaging::WS_EX_TOOLWINDOW | WindowsAndMessaging::WS_EX_NOACTIVATE,
                w!("STATIC"),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        // The pointer rests on the rail wherever it is.
        let everywhere = RECT {
            left: i32::MIN / 2,
            top: i32::MIN / 2,
            right: i32::MAX / 2,
            bottom: i32::MAX / 2,
        };
        let place = RECT {
            left: 0,
            top: 0,
            right: 20,
            bottom: 10,
        };
        let show = || {
            let text = SidebarPopupContent::Tooltip("Files".into());
            show_sidebar_popup(owner, place, everywhere, text, true);
        };
        show();
        assert!(sidebar_tabbar_popup_for_owner(owner).is_none());

        unsafe {
            let _ = WindowsAndMessaging::ShowWindow(owner, WindowsAndMessaging::SW_SHOWNA);
        }
        show();
        let popup = sidebar_tabbar_popup_for_owner(owner).unwrap().window;
        unsafe {
            let _ = WindowsAndMessaging::ShowWindow(owner, WindowsAndMessaging::SW_HIDE);
        }
        maybe_destroy_sidebar_tabbar_popup(owner);
        assert!(!is_window_handle_valid(popup));
        assert!(sidebar_tabbar_popup_for_owner(owner).is_none());
        unsafe {
            let _ = WindowsAndMessaging::DestroyWindow(owner);
        }
    }

    /// Neither the mouse nor a new list makes an open popup paint again: its icon does.
    #[cfg(feature = "shell-chrome")]
    #[test]
    fn a_popup_shown_before_its_icon_is_drawn_paints_again_once_it_is() {
        use super::*;
        let icon = std::env::temp_dir().join(format!("lx-popup-{}.svg", std::process::id()));
        std::fs::write(
            &icon,
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M0 0h24v24H0z"/></svg>{}"#,
                crate::svg_icon::HOLDABLE
            ),
        )
        .unwrap();
        let mut bar = crate::shell::bottom_tabbar(true, false);
        bar.items[0].icon_path = icon.to_string_lossy().into_owned();
        let owner = unsafe {
            WindowsAndMessaging::CreateWindowExW(
                WindowsAndMessaging::WS_EX_TOOLWINDOW | WindowsAndMessaging::WS_EX_NOACTIVATE,
                w!("STATIC"),
                PCWSTR::null(),
                WS_POPUP | WindowsAndMessaging::WS_VISIBLE,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        let place = RECT {
            left: 0,
            top: 0,
            right: 200,
            bottom: 60,
        };
        let content = SidebarPopupContent::Tabbar(Box::new(bar));
        let held = crate::svg_icon::hold();
        show_sidebar_popup(owner, place, place, content, true);
        drop(held);
        let asked = std::time::Instant::now();
        let mut message = WindowsAndMessaging::MSG::default();
        let mut painted = false;
        while !painted && asked.elapsed() < std::time::Duration::from_secs(20) {
            painted = unsafe {
                WindowsAndMessaging::PeekMessageW(
                    &mut message,
                    Some(owner),
                    WM_LINGXIA_RUN_CALLBACK,
                    WM_LINGXIA_RUN_CALLBACK,
                    WindowsAndMessaging::PM_REMOVE,
                )
            }
            .as_bool();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(painted, "nobody told the popup");
        run_posted_window_callback(message.wParam);
        maybe_destroy_sidebar_tabbar_popup(owner);
        unsafe {
            let _ = WindowsAndMessaging::DestroyWindow(owner);
        }
        let _ = std::fs::remove_file(icon);
    }

    /// The app brings its window to the front for what it opens, also where that brought the
    /// float back a moment before.
    #[test]
    fn the_window_that_comes_to_the_front_leaves_the_keyboard_in_its_float() {
        use super::*;
        use windows::Win32::UI::Input::KeyboardAndMouse::SetActiveWindow;
        use windows::Win32::UI::WindowsAndMessaging::WS_VISIBLE;
        let window = |owner: Option<HWND>| {
            unsafe {
                WindowsAndMessaging::CreateWindowExW(
                    WindowsAndMessaging::WS_EX_TOOLWINDOW | WindowsAndMessaging::WS_EX_NOACTIVATE,
                    w!("STATIC"),
                    PCWSTR::null(),
                    WS_POPUP | WS_VISIBLE,
                    0,
                    0,
                    1,
                    1,
                    owner,
                    None,
                    None,
                    None,
                )
            }
            .unwrap()
        };
        let host = window(None);
        let float = window(Some(host));
        let dialog = window(Some(float));
        let key = "front-of-test";
        let layout = FloatingOverlayLayout {
            placement: WindowsFloatPlacement::default(),
            anchor_webtag_key: None,
            cover: false,
        };
        register_floating_overlay(host, key, float, layout, false);
        for (active, front) in [(float, float), (dialog, dialog), (host, host)] {
            let _ = unsafe { SetActiveWindow(active) };
            put_in_front(host);
            assert_eq!(cover::keyboard_window(host), Some(hwnd_handle(front)));
        }
        let _ = unsafe { SetActiveWindow(float) };
        update_floating_overlay(key, |float| float.kept_back = true);
        assert_eq!(cover::front_of(host), host, "gone with its lxapp");
        unregister_floating_overlay(key);
        unsafe {
            let _ = WindowsAndMessaging::DestroyWindow(host);
        }
    }

    #[test]
    fn a_panel_takes_the_keyboard_only_as_it_comes_up() {
        let panel = "keyboard-test";
        assert!(super::panel_comes_up(panel));
        assert!(!super::panel_comes_up(panel), "a layout shows it again");
        super::mark_panel_visible(panel, false);
        assert!(super::panel_comes_up(panel), "hidden in between");
        super::mark_panel_visible(panel, false);
    }

    #[test]
    fn parked_parent_cannot_report_presented_page_visibility() {
        let parked = super::hwnd_from_handle(901_001);
        let presented = super::hwnd_from_handle(901_002);
        let key = "visibility-owner-test";
        let hosts = super::HOST_ACTIVE_WEBTAG
            .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
        {
            let mut hosts = hosts.lock().unwrap();
            hosts.insert(super::hwnd_handle(parked), key.to_string());
            hosts.insert(super::hwnd_handle(presented), key.to_string());
        }
        super::set_window_handle(key, presented);

        assert_eq!(super::active_webtag_key_for_visibility(parked), None);
        assert_eq!(
            super::active_webtag_key_for_visibility(presented).as_deref(),
            Some(key)
        );
        let visibility = super::WEBTAG_VISIBILITY.get_or_init(Default::default);
        visibility.lock().unwrap().insert(key.to_string(), false);
        assert!(super::shown_webtag_keys_in_host(presented).is_empty());
        visibility.lock().unwrap().insert(key.to_string(), true);
        assert!(super::shown_webtag_keys_in_host(parked).is_empty());
        assert_eq!(
            super::shown_webtag_keys_in_host(presented),
            vec![key.to_string()]
        );
        visibility.lock().unwrap().remove(key);

        super::remove_window_handle(key);
        super::clear_host_active_webtag(key);
    }

    /// Runs `check` on the thread of the host windows, with a host and the window of a float.
    fn with_host_and_float(
        name: &str,
        check: impl FnOnce(super::HWND, super::HWND, &str) + Send + 'static,
    ) {
        use super::*;
        let tag = |what: &str| WebTag::from(format!("{name}:{what}").as_str());
        let (host_tag, float_tag) = (tag("host"), tag("float"));
        let outcome = run_on_webview_ui_thread(move || {
            let window =
                |tag: &WebTag| hwnd_from_handle(create_webview_parent_window(tag).unwrap().window);
            let (host, float) = (window(&host_tag), window(&float_tag));
            become_float_window(float, Some(host));
            let layout = FloatingOverlayLayout {
                placement: WindowsFloatPlacement::default(),
                anchor_webtag_key: None,
                cover: false,
            };
            register_floating_overlay(host, float_tag.key(), float, layout, false);
            for window in [host, float] {
                let _ = unsafe {
                    WindowsAndMessaging::ShowWindow(window, WindowsAndMessaging::SW_SHOWNOACTIVATE)
                };
            }
            // The thread serves the next test as well.
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                check(host, float, float_tag.key())
            }));
            unregister_floating_overlay(float_tag.key());
            for window in [float, host] {
                let _ = unsafe { WindowsAndMessaging::DestroyWindow(window) };
            }
            for tag in [&host_tag, &float_tag] {
                remove_window_handle(tag.key());
            }
            outcome.map_err(|why| match why.downcast::<String>() {
                Ok(why) => *why,
                Err(why) => why
                    .downcast::<&str>()
                    .map_or_else(|_| String::new(), |why| why.to_string()),
            })
        });
        if let Err(why) = outcome.expect("the thread of the host windows is gone") {
            panic!("{why}");
        }
    }

    use lingxia_webview::platform::windows::{
        WindowsNativeContent, WindowsPreferredColorScheme, register_native_content,
        unregister_native_content,
    };

    /// A page as the host left it: in which window, and how large.
    struct PlacedPage {
        own: isize,
        parent: std::sync::atomic::AtomicIsize,
        size: std::sync::Mutex<(i32, i32)>,
        visible: std::sync::atomic::AtomicBool,
        /// What runs as the page is made visible, one for each time.
        as_it_shows: std::sync::Mutex<std::collections::VecDeque<Box<dyn FnOnce() + Send>>>,
    }

    impl PlacedPage {
        fn place(&self) -> (isize, (i32, i32)) {
            let parent = self.parent.load(std::sync::atomic::Ordering::Acquire);
            (parent, *self.size.lock().unwrap())
        }
        fn is_visible(&self) -> bool {
            self.visible.load(std::sync::atomic::Ordering::Acquire)
        }
    }

    impl WindowsNativeContent for PlacedPage {
        fn native_view(&self) -> super::WindowsWebViewNativeView {
            super::WindowsWebViewNativeView { window: self.own }
        }
        fn has_parent_window(&self, window: isize) -> bool {
            self.place().0 == window
        }
        fn set_content_geometry(
            &self,
            _left: i32,
            _top: i32,
            width: i32,
            height: i32,
            _corner_radii: [i32; 4],
        ) -> super::StdResult<()> {
            *self.size.lock().unwrap() = (width, height);
            Ok(())
        }
        fn set_content_visible(&self, visible: bool) -> super::StdResult<()> {
            let shows = visible
                .then(|| self.as_it_shows.lock().unwrap().pop_front())
                .flatten();
            if let Some(shows) = shows {
                shows();
            }
            self.visible
                .store(visible, std::sync::atomic::Ordering::Release);
            Ok(())
        }
        fn bring_content_to_front(&self) -> super::StdResult<()> {
            Ok(())
        }
        fn move_focus(&self) -> super::StdResult<()> {
            Ok(())
        }
        fn set_parent_window(&self, window: isize) -> super::StdResult<()> {
            self.parent
                .store(window, std::sync::atomic::Ordering::Release);
            Ok(())
        }
        fn park_from_parent(
            &self,
            _expected: isize,
            window: isize,
        ) -> super::StdResult<super::ParkOutcome> {
            self.set_parent_window(window)?;
            Ok(super::ParkOutcome::Parked)
        }
        fn set_rasterization_scale(&self, _scale: f64) -> super::StdResult<()> {
            Ok(())
        }
        fn set_preferred_color_scheme(&self, _scheme: WindowsPreferredColorScheme) {}
        fn capture_png(&self) -> super::StdResult<Vec<u8>> {
            Ok(Vec::new())
        }
    }

    /// Runs `check` on the thread of the host windows, with the main window and two pages, each
    /// with a larger window of its own.
    fn with_main_window_and_pages(
        name: &str,
        check: impl FnOnce(super::HWND, [(&super::WebTag, &std::sync::Arc<PlacedPage>); 2])
        + Send
        + 'static,
    ) {
        use super::*;
        let tags = ["host", "page", "tab"].map(|it| WebTag::from(format!("{name}:{it}").as_str()));
        let outcome = run_on_webview_ui_thread(move || {
            let windows = tags
                .each_ref()
                .map(|tag| create_webview_parent_window(tag).unwrap().window);
            let host = hwnd_from_handle(windows[0]);
            let page = |window: isize| {
                Arc::new(PlacedPage {
                    own: window,
                    parent: AtomicIsize::new(window),
                    size: Mutex::new((0, 0)),
                    visible: AtomicBool::new(false),
                    as_it_shows: Mutex::default(),
                })
            };
            let pages = [page(windows[1]), page(windows[2])];
            for (tag, page) in tags[1..].iter().zip(&pages) {
                register_native_content(tag, page.clone());
            }
            let sizes = [(480, 600), (900, 700), (900, 700)];
            for (window, (width, height)) in windows.into_iter().zip(sizes) {
                let mut flags =
                    WindowsAndMessaging::SWP_NOZORDER | WindowsAndMessaging::SWP_NOACTIVATE;
                if window == windows[0] {
                    flags |= WindowsAndMessaging::SWP_SHOWWINDOW;
                }
                let window = hwnd_from_handle(window);
                unsafe {
                    WindowsAndMessaging::SetWindowPos(window, None, 0, 0, width, height, flags)
                }
                .unwrap();
            }
            let primary = PRIMARY_HOST_WINDOW.get_or_init(|| Mutex::new(None));
            let before = primary.lock().unwrap().replace(hwnd_handle(host));
            // The thread serves the next test as well.
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                check(host, [(&tags[1], &pages[0]), (&tags[2], &pages[1])])
            }));
            *primary.lock().unwrap() = before;
            clear_presented_group_main_for_host(host);
            for (tag, page) in tags[1..].iter().zip(&pages) {
                let page: Arc<dyn WindowsNativeContent> = page.clone();
                unregister_native_content(tag, &page);
                clear_host_active_webtag(tag.key());
                clear_webtag_content_bounds(tag.key());
                if let Some(visibility) = WEBTAG_VISIBILITY.get() {
                    visibility.lock().unwrap().remove(tag.key());
                }
            }
            if let Some(active) = ACTIVE_WEBTAG.get() {
                active.lock().unwrap().take();
            }
            for window in windows {
                let _ = unsafe { WindowsAndMessaging::DestroyWindow(hwnd_from_handle(window)) };
            }
            for tag in &tags {
                remove_window_handle(tag.key());
            }
            outcome.map_err(|why| match why.downcast::<String>() {
                Ok(why) => *why,
                Err(why) => why
                    .downcast::<&str>()
                    .map_or_else(|_| String::new(), |why| why.to_string()),
            })
        });
        if let Err(why) = outcome.expect("the thread of the host windows is gone") {
            panic!("{why}");
        }
    }

    /// What the host tells a page that fills `host`.
    fn filling(host: super::HWND, tag: &super::WebTag) -> (isize, (i32, i32)) {
        let rect = super::content_rect_for_window(host, tag.key());
        let size = (rect.right - rect.left, rect.bottom - rect.top);
        (super::hwnd_handle(host), size)
    }

    #[test]
    fn a_page_window_has_its_final_bounds_when_the_content_first_shows() {
        with_main_window_and_pages("first-bounds", |_, pages| {
            use super::*;
            for ((tag, page), size) in pages.into_iter().zip([400, 10000]) {
                let hwnd = hwnd_from_handle(page.own);
                let work =
                    monitor_info(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) })
                        .unwrap()
                        .rcWork;
                let first = Arc::new(Mutex::new(None));
                let seen = first.clone();
                let showing = page.clone();
                page.as_it_shows
                    .lock()
                    .unwrap()
                    .push_back(Box::new(move || {
                        *seen.lock().unwrap() = Some(showing.place());
                    }));
                show_webview_window_with_content_size(tag, "", false, Some(size), Some(size))
                    .unwrap();
                assert_eq!(*first.lock().unwrap(), Some(filling(hwnd, tag)));
                let frame = webview_window_snapshot(tag).unwrap();
                assert!(frame.window_width <= work.right - work.left);
                assert!(frame.window_height <= work.bottom - work.top);
                unsafe {
                    let _ = WindowsAndMessaging::ShowWindow(hwnd, WindowsAndMessaging::SW_HIDE);
                }
            }
        });
    }

    #[test]
    fn showing_a_page_again_keeps_its_moved_and_resized_frame() {
        with_main_window_and_pages("page-frame", |_, pages| {
            use super::*;
            for ((tag, page), full) in pages.into_iter().zip([false, true]) {
                let hwnd = hwnd_from_handle(page.own);
                let show = || {
                    show_webview_window_with_chrome(tag, "", false, Some(1000), Some(620), full)
                        .unwrap()
                };
                let frame = || {
                    let mut rect = RECT::default();
                    unsafe { WindowsAndMessaging::GetWindowRect(hwnd, &mut rect) }.unwrap();
                    rect
                };
                show();
                let flags = WindowsAndMessaging::SWP_NOZORDER | WindowsAndMessaging::SWP_NOACTIVATE;
                unsafe { WindowsAndMessaging::SetWindowPos(hwnd, None, 30, 40, 560, 390, flags) }
                    .unwrap();
                let moved = frame();
                show();
                assert_eq!(frame(), moved);
                unsafe {
                    let _ = WindowsAndMessaging::ShowWindow(hwnd, WindowsAndMessaging::SW_HIDE);
                }
                show();
                assert_eq!(frame(), moved);
            }
        });
    }

    #[test]
    fn a_page_shown_again_after_it_was_put_away_keeps_the_size_of_the_main_window() {
        with_main_window_and_pages("page-size-test", |host, [(tag, page), (tab, _)]| {
            use super::*;
            present_webview_in_active_group(tag).unwrap();
            assert_eq!(page.place(), filling(host, tag));

            // A tab closed over the page puts it away, while the page is being shown.
            retire_other_group_main_controllers(host, tab.key(), &[]);
            assert_eq!(page.place().0, page.own);
            notify_webtag_visibility(tag.key(), true);
            present_webview_in_active_group(tag).unwrap();
            // Its bars change, and the window it belongs to is laid out.
            sync_window_layout(window_handle_for_key(tag.key()).unwrap());
            assert_eq!(page.place(), filling(host, tag));
        });
    }

    #[test]
    fn a_display_change_leaves_a_page_shown_in_the_main_window_its_size() {
        with_main_window_and_pages("display-change-test", |host, [(tag, page), _]| {
            use super::*;
            present_webview_in_active_group(tag).unwrap();
            assert_eq!(page.place(), filling(host, tag));

            let own = hwnd_from_handle(page.own);
            let flags = WindowsAndMessaging::SWP_NOZORDER | WindowsAndMessaging::SWP_NOACTIVATE;
            unsafe { WindowsAndMessaging::SetWindowPos(own, None, 0, 0, 1000, 800, flags) }
                .unwrap();
            assert_eq!(page.place(), filling(host, tag));

            // Shown in that window by itself, the page takes its size.
            show_webview_window_with_chrome(tag, "", false, None, None, false).unwrap();
            assert_eq!(page.place().1, filling(own, tag).1);
        });
    }

    /// Shows the tab by `present`, and the page over it as the tab becomes visible: the first
    /// time, or as the present itself makes it so, after its layout pass.
    fn a_page_overtakes_a_tab(
        name: &str,
        after_layout: bool,
        present: fn(&super::WebTag) -> super::StdResult<()>,
    ) {
        with_main_window_and_pages(name, move |host, [(tag, page), (tab, late)]| {
            use super::*;
            let next = tag.clone();
            {
                let mut shows = late.as_it_shows.lock().unwrap();
                // Without a desktop the window is not visible, and its layout shows no page.
                if after_layout && is_window_visible(host) {
                    shows.push_back(Box::new(|| {}));
                }
                shows.push_back(Box::new(move || {
                    present_webview_in_active_group(&next).unwrap();
                }));
            }
            present(tab).unwrap();

            assert!(late.as_it_shows.lock().unwrap().is_empty());
            assert_eq!(page.place(), filling(host, tag));
            assert!(page.is_visible() && webtag_is_visible(tag.key()));
            assert!(!late.is_visible() && !webtag_is_visible(tab.key()));
        });
    }

    #[test]
    fn a_tab_that_shows_late_leaves_the_page_that_took_its_place() {
        a_page_overtakes_a_tab(
            "late-tab-test",
            false,
            super::present_webview_over_active_group,
        );
    }

    #[test]
    fn a_tab_overtaken_as_it_shows_itself_goes_again() {
        a_page_overtakes_a_tab(
            "overtaken-tab-test",
            true,
            super::present_webview_over_active_group,
        );
    }

    #[test]
    fn a_page_overtaken_as_it_replaces_another_goes_again() {
        a_page_overtakes_a_tab("overtaken-replace-test", true, |tab| {
            super::show_webview_window_replacing(tab, "", false, Vec::new())
        });
    }

    /// The windows here have the frame of a host without the shell.
    #[test]
    fn a_float_stays_across_pages_and_has_no_title_bar() {
        with_host_and_float("float-stays-test", |host, float, _| {
            use super::*;
            let stray_tag = WebTag::from("float-stays-test:stray");
            let stray = create_webview_parent_window(&stray_tag).unwrap().window;
            let stray = hwnd_from_handle(stray);
            let place = RECT {
                left: 20,
                top: 20,
                right: 320,
                bottom: 220,
            };
            let mut page = RECT::default();
            unsafe {
                let _ =
                    WindowsAndMessaging::ShowWindow(stray, WindowsAndMessaging::SW_SHOWNOACTIVATE);
                let flags = WindowsAndMessaging::SWP_NOACTIVATE
                    | WindowsAndMessaging::SWP_NOZORDER
                    | WindowsAndMessaging::SWP_FRAMECHANGED;
                cover::place(float, None, place, flags).unwrap();
                WindowsAndMessaging::GetClientRect(float, &mut page).unwrap();
            }
            assert_eq!(
                (page.right, page.bottom),
                (300, 200),
                "all of it is its page"
            );

            // What every page shown in the main window ends with.
            hide_other_workspace_windows(host);
            assert!(is_window_visible(float));
            assert!(
                !is_window_visible(stray),
                "a second window of the workspace"
            );
            assert!(cover::is_float(float) && !cover::is_float(host));

            let _ = unsafe { WindowsAndMessaging::DestroyWindow(stray) };
            remove_window_handle(stray_tag.key());
        });
    }

    /// A switch while the window is minimized or in the tray puts the float away with its lxapp.
    #[test]
    fn a_window_that_comes_back_leaves_the_float_of_another_lxapp_away() {
        with_host_and_float("float-away-test", |host, float, key| {
            use super::*;
            use WindowsAndMessaging::{SW_HIDE, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE};
            let show = |window, how| {
                let _ = unsafe { WindowsAndMessaging::ShowWindow(window, how) };
            };
            for away in [SW_SHOWMINNOACTIVE, SW_HIDE] {
                show(host, away);
                assert!(!is_window_visible(float), "it goes with its window");
                show(host, SW_SHOWNOACTIVATE);
                assert!(is_window_visible(float), "and comes back with it");

                show(host, away);
                assert!(cover::keep_back(key));
                show(float, SW_HIDE);
                show(host, SW_SHOWNOACTIVATE);
                assert!(is_window_visible(host));
                assert!(!is_window_visible(float), "its lxapp is not in front");

                update_floating_overlay(key, |float| float.kept_back = false);
                show(float, SW_SHOWNOACTIVATE);
            }
        });
    }

    #[test]
    fn the_close_button_of_a_float_goes_and_comes_with_it() {
        with_host_and_float("float-button-test", |host, float, key| {
            use super::*;
            use WindowsAndMessaging::{SW_HIDE, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE};
            let show = |window, how| {
                let _ = unsafe { WindowsAndMessaging::ShowWindow(window, how) };
            };
            show_surface_close_button(float, key.to_string());
            let button = SURFACE_CLOSE_BUTTONS.get().unwrap().lock().unwrap()[key].window;
            let is_shown = || is_window_visible(hwnd_from_handle(button));
            assert!(is_shown());

            // Another lxapp comes in front, and its own again.
            assert!(cover::keep_back(key));
            show(float, SW_HIDE);
            assert!(!is_shown(), "its float is away");
            update_floating_overlay(key, |float| float.kept_back = false);
            show(float, SW_SHOWNOACTIVATE);
            assert!(is_shown());

            for away in [SW_SHOWMINNOACTIVE, SW_HIDE] {
                show(host, away);
                assert!(!is_shown(), "it goes with the window");
                show(host, SW_SHOWNOACTIVATE);
                assert!(is_shown(), "and comes back with it");

                // The other lxapp comes in front meanwhile.
                show(host, away);
                assert!(cover::keep_back(key));
                show(float, SW_HIDE);
                show(host, SW_SHOWNOACTIVATE);
                assert!(!is_shown(), "its float stays away");
                update_floating_overlay(key, |float| float.kept_back = false);
                show(float, SW_SHOWNOACTIVATE);
                assert!(is_shown());
            }
            remove_surface_close_button(key);
        });
    }

    #[test]
    fn a_float_opened_behind_another_program_leaves_the_order_of_the_windows() {
        with_host_and_float("float-order-test", |host, float, key| {
            use super::*;
            let editor_tag = WebTag::from("float-order-test:editor");
            let editor = create_webview_parent_window(&editor_tag).unwrap().window;
            let editor = hwnd_from_handle(editor);
            let show = |window, above| unsafe {
                let flags = WindowsAndMessaging::SWP_NOMOVE
                    | WindowsAndMessaging::SWP_NOSIZE
                    | WindowsAndMessaging::SWP_NOACTIVATE
                    | WindowsAndMessaging::SWP_SHOWWINDOW;
                WindowsAndMessaging::SetWindowPos(window, Some(above), 0, 0, 0, 0, flags).unwrap();
            };
            let is_over = |upper: HWND, lower: HWND| {
                let mut at = Some(lower);
                while let Some(window) = at {
                    at = unsafe {
                        WindowsAndMessaging::GetWindow(window, WindowsAndMessaging::GW_HWNDPREV)
                    }
                    .ok();
                    if at == Some(upper) {
                        return true;
                    }
                }
                false
            };
            show(editor, WindowsAndMessaging::HWND_TOP);
            assert!(is_over(editor, float));

            show(float, cover::over_windows_of(host));
            assert!(is_over(editor, float) && is_over(float, host));
            // What every layout after it does.
            let visibility = WEBTAG_VISIBILITY.get_or_init(Default::default);
            visibility.lock().unwrap().insert(key.to_string(), true);
            raise_floating_overlays(host);
            assert!(is_over(editor, float) && is_over(float, host));

            // Right under a pinned window or the taskbar it does not become a pinned one.
            show(editor, WindowsAndMessaging::HWND_TOPMOST);
            show(host, WindowsAndMessaging::HWND_TOP);
            show(float, cover::over_windows_of(host));
            raise_floating_overlays(host);
            let is_pinned = |window| {
                let style = unsafe {
                    WindowsAndMessaging::GetWindowLongPtrW(window, WindowsAndMessaging::GWL_EXSTYLE)
                };
                style & WindowsAndMessaging::WS_EX_TOPMOST.0 as isize != 0
            };
            assert!(is_pinned(editor) && !is_pinned(float) && !is_pinned(host));
            assert!(is_over(editor, float) && is_over(float, host));
            visibility.lock().unwrap().remove(key);

            let _ = unsafe { WindowsAndMessaging::DestroyWindow(editor) };
            remove_window_handle(editor_tag.key());
        });
    }

    #[test]
    fn native_main_owner_does_not_require_a_webview_handler() {
        let host = super::hwnd_from_handle(901_003);
        let windows = super::NATIVE_MAIN_WINDOWS.get_or_init(Default::default);
        assert!(!super::host_window_owner_is_live(host));
        windows.lock().unwrap().insert(super::hwnd_handle(host));
        assert!(super::host_window_owner_is_live(host));
        windows.lock().unwrap().remove(&super::hwnd_handle(host));
        assert!(!super::host_window_owner_is_live(host));
    }

    #[cfg(feature = "shell-chrome")]
    use super::apply_phone_switcher_alpha;
    use super::{
        ChromeBackBuffer, ContentBounds, CornerOutside, MAIN_WINDOW_MIN_HEIGHT,
        MAIN_WINDOW_MIN_WIDTH, WindowResizeDrag, WindowResizeEdge, WindowsFrameButton,
        clear_webtag_content_bounds, default_host_parent_window, frame_button_from_non_client_hit,
        frame_button_non_client_hit, full_chrome_window_style, lock_leaves_seen,
        registered_host_keeps_message_loop, resized_window_rect, same_window_generation,
        shell_window_style, webtag_content_bounds_changed,
    };
    use super::{
        centered_origin, custom_shell_minmax_info, fit_rect_to_work_area, monitor_edge_is_outer,
        physical_initial_window_size, placement_is_maximized, workspace_to_screen,
    };
    #[cfg(all(feature = "shell-chrome", feature = "device-frame"))]
    use super::{device_frame_surface_corner_radii, per_corner_region_row_span};
    use std::ffi::c_void;
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
        HGDIOBJ, SelectObject,
    };
    use windows::Win32::UI::WindowsAndMessaging;

    #[test]
    fn chrome_back_buffer_restores_bitmap_before_release() {
        unsafe {
            let dc = CreateCompatibleDC(None);
            assert!(!dc.is_invalid());
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: 1,
                    biHeight: -1,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)
                .expect("test DIB should be created");
            let previous = SelectObject(dc, HGDIOBJ(bitmap.0));
            assert!(!previous.is_invalid());

            let buffer = ChromeBackBuffer {
                #[cfg(feature = "shell-chrome")]
                bits: bits as usize,
                dc: dc.0 as isize,
                bitmap: bitmap.0 as isize,
                previous_bitmap: previous.0 as isize,
                width: 1,
                height: 1,
            };
            assert!(buffer.release());
        }
    }

    #[test]
    fn full_chrome_frame_matches_shell_so_present_does_not_restyle() {
        for device_framed in [false, true] {
            assert_eq!(
                full_chrome_window_style(device_framed).0,
                shell_window_style(device_framed).0,
                "a restyle after WebView2 attach sends FRAMECHANGED and deadlocks the UI thread"
            );
            assert_eq!(
                full_chrome_window_style(device_framed).0 & WindowsAndMessaging::WS_SIZEBOX.0,
                0,
                "WS_SIZEBOX is what made chrome:full a style change on a shell-created HWND"
            );
        }
        assert_eq!(
            full_chrome_window_style(true).0 & WindowsAndMessaging::WS_MAXIMIZEBOX.0,
            0,
            "a device frame is fixed-size: full chrome must not hand it a maximize box"
        );
    }

    #[test]
    fn maximize_exposes_the_native_snap_hit_target() {
        assert_eq!(
            frame_button_non_client_hit(WindowsFrameButton::Maximize),
            Some(WindowsAndMessaging::HTMAXBUTTON as isize)
        );
        assert_eq!(
            frame_button_from_non_client_hit(WindowsAndMessaging::HTMAXBUTTON as usize),
            Some(WindowsFrameButton::Maximize)
        );
        assert_eq!(
            frame_button_non_client_hit(WindowsFrameButton::Minimize),
            None
        );
        assert_eq!(frame_button_non_client_hit(WindowsFrameButton::Close), None);
        assert_eq!(
            frame_button_from_non_client_hit(WindowsAndMessaging::HTMINBUTTON as usize),
            None
        );
        assert_eq!(
            frame_button_from_non_client_hit(WindowsAndMessaging::HTCLOSE as usize),
            None
        );
    }

    #[test]
    fn shell_presentation_style_leaves_no_system_resize_border() {
        let regular = shell_window_style(false);
        assert_eq!(regular.0 & WindowsAndMessaging::WS_SIZEBOX.0, 0);
        assert_ne!(regular.0 & WindowsAndMessaging::WS_MAXIMIZEBOX.0, 0);

        let device_framed = shell_window_style(true);
        assert_eq!(device_framed.0 & WindowsAndMessaging::WS_SIZEBOX.0, 0);
        assert_eq!(device_framed.0 & WindowsAndMessaging::WS_MAXIMIZEBOX.0, 0);
    }

    #[test]
    fn frame_free_resize_tracks_edges_and_dpi_minimums() {
        let base = RECT {
            left: 100,
            top: 100,
            right: 1124,
            bottom: 868,
        };
        let grown = resized_window_rect(
            WindowResizeDrag {
                edge: WindowResizeEdge::Right,
                cursor: POINT { x: 1124, y: 400 },
                window: base,
            },
            POINT { x: 1244, y: 400 },
            144,
        );
        assert_eq!(grown.right, 1244);
        assert_eq!(grown.left, base.left);

        let clamped = resized_window_rect(
            WindowResizeDrag {
                edge: WindowResizeEdge::TopLeft,
                cursor: POINT { x: 100, y: 100 },
                window: base,
            },
            POINT { x: 500, y: 500 },
            144,
        );
        assert_eq!(
            clamped.right - clamped.left,
            MAIN_WINDOW_MIN_WIDTH * 144 / 96
        );
        assert_eq!(
            clamped.bottom - clamped.top,
            MAIN_WINDOW_MIN_HEIGHT * 144 / 96
        );
        assert_eq!(clamped.right, base.right);
        assert_eq!(clamped.bottom, base.bottom);

        let clamped_at_100_percent = resized_window_rect(
            WindowResizeDrag {
                edge: WindowResizeEdge::TopLeft,
                cursor: POINT { x: 100, y: 100 },
                window: base,
            },
            POINT { x: 800, y: 700 },
            96,
        );
        assert_eq!(
            clamped_at_100_percent.right - clamped_at_100_percent.left,
            MAIN_WINDOW_MIN_WIDTH
        );
        assert_eq!(
            clamped_at_100_percent.bottom - clamped_at_100_percent.top,
            MAIN_WINDOW_MIN_HEIGHT
        );
        assert_eq!(clamped_at_100_percent.right, base.right);
        assert_eq!(clamped_at_100_percent.bottom, base.bottom);
    }

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn first_window_scales_to_the_monitor_and_fits_its_work_area() {
        // 1920x1040 work area at 150%: 1280x693 logical, so 85% of each axis.
        let work = rect(0, 0, 1920, 1040);
        assert_eq!(physical_initial_window_size(work, 144, None), (1632, 884));
        // 4K at 150%: the 1200x800 default fits whole.
        let work = rect(0, 0, 3840, 2080);
        assert_eq!(physical_initial_window_size(work, 144, None), (1800, 1200));
        // An explicit size is logical and capped to the work area even at 96.
        let work = rect(0, 0, 1366, 728);
        assert_eq!(
            physical_initial_window_size(work, 96, Some((1024, 768))),
            (1024, 728)
        );
        assert_eq!(
            physical_initial_window_size(work, 0, Some((400, 300))),
            (400, 300)
        );
    }

    #[test]
    fn first_window_centers_in_the_work_area_of_its_monitor() {
        let work = rect(1920, 40, 3840, 1080);
        assert_eq!(centered_origin(work, 1200, 800), (2280, 160));
        assert_eq!(centered_origin(work, 4000, 800), (1920, 160));
    }

    #[test]
    fn workspace_rect_moves_past_a_top_or_left_taskbar() {
        let normal = rect(100, 100, 900, 700);
        // Taskbar on the left of a secondary monitor.
        let screen =
            workspace_to_screen(normal, rect(1920, 0, 3840, 1080), rect(1968, 0, 3840, 1080));
        assert_eq!(screen, rect(148, 100, 948, 700));
        // Bottom taskbar: workspace and screen coordinates agree.
        let screen = workspace_to_screen(normal, rect(0, 0, 1920, 1080), rect(0, 0, 1920, 1040));
        assert_eq!(screen, normal);
    }

    #[test]
    fn custom_shell_minmax_tracks_larger_secondary_monitor_and_taskbar() {
        let mut mmi = WindowsAndMessaging::MINMAXINFO::default();
        // Secondary monitor 2560x1440 to the left of primary with a 48px top taskbar.
        custom_shell_minmax_info(
            &mut mmi,
            rect(-2560, 0, 0, 1440),
            rect(-2560, 48, 0, 1440),
            144,
            true,
        );
        assert_eq!(mmi.ptMaxPosition.x, 0);
        assert_eq!(mmi.ptMaxPosition.y, 48);
        assert_eq!(mmi.ptMaxSize.x, 2560);
        assert_eq!(mmi.ptMaxSize.y, 1392);
        assert!(mmi.ptMaxTrackSize.x >= 2560);
        assert!(mmi.ptMaxTrackSize.y >= 1392);
        assert_eq!(mmi.ptMinTrackSize.x, MAIN_WINDOW_MIN_WIDTH * 144 / 96);
        assert_eq!(mmi.ptMinTrackSize.y, MAIN_WINDOW_MIN_HEIGHT * 144 / 96);

        let mut small_mmi = WindowsAndMessaging::MINMAXINFO::default();
        custom_shell_minmax_info(
            &mut small_mmi,
            rect(0, 0, 800, 600),
            rect(0, 0, 800, 560),
            192,
            true,
        );
        assert_eq!(small_mmi.ptMaxSize.x, 800);
        assert_eq!(small_mmi.ptMaxSize.y, 560);
        assert_eq!(small_mmi.ptMinTrackSize.x, 800);
        assert_eq!(small_mmi.ptMinTrackSize.y, 560);

        // An edge separated from the monitor boundary by a taskbar is outer even on multi-monitor.
        assert!(monitor_edge_is_outer(POINT { x: 100, y: -1 }, 48, 0));
    }

    #[test]
    fn restored_rect_keeps_the_logical_minimum_at_the_monitor_dpi() {
        let work = rect(0, 0, 2560, 1400);
        let fitted = fit_rect_to_work_area(rect(10, 10, 110, 110), work, 144);
        assert_eq!(fitted, rect(10, 10, 730, 730));
        let fitted = fit_rect_to_work_area(rect(2000, -50, 3000, 550), work, 96);
        assert_eq!(fitted, rect(1560, 0, 2560, 600));
    }

    #[test]
    fn a_lock_hides_the_lxapp_unless_a_run_drives_it() {
        assert!(!lock_leaves_seen(true, false));
        assert!(lock_leaves_seen(true, true));
        assert!(lock_leaves_seen(false, false));
    }

    #[test]
    fn minimized_from_maximized_still_counts_as_maximized() {
        let placement = |show: WindowsAndMessaging::SHOW_WINDOW_CMD, flags| {
            WindowsAndMessaging::WINDOWPLACEMENT {
                showCmd: show.0 as u32,
                flags,
                ..Default::default()
            }
        };
        let none = WindowsAndMessaging::WINDOWPLACEMENT_FLAGS(0);
        assert!(placement_is_maximized(&placement(
            WindowsAndMessaging::SW_SHOWMAXIMIZED,
            none
        )));
        assert!(!placement_is_maximized(&placement(
            WindowsAndMessaging::SW_SHOWNORMAL,
            none
        )));
        assert!(!placement_is_maximized(&placement(
            WindowsAndMessaging::SW_SHOWMINIMIZED,
            none
        )));
        assert!(placement_is_maximized(&placement(
            WindowsAndMessaging::SW_SHOWMINIMIZED,
            WindowsAndMessaging::WPF_RESTORETOMAXIMIZED
        )));
    }

    #[test]
    fn stale_window_cleanup_cannot_remove_a_new_generation() {
        assert!(same_window_generation(Some(42), 42));
        assert!(!same_window_generation(Some(43), 42));
        assert!(!same_window_generation(None, 42));
    }

    #[test]
    fn new_controller_generation_reapplies_cached_geometry() {
        let key = "__window_host_controller_generation_test__";
        let bounds = ContentBounds {
            hwnd: 42,
            left: 184,
            top: 32,
            width: 840,
            height: 736,
            corner_radii: [0; 4],
            corner_outside: CornerOutside::default(),
            css_scale_milli: 1_000,
        };
        clear_webtag_content_bounds(key);
        assert!(webtag_content_bounds_changed(key, bounds));
        assert!(!webtag_content_bounds_changed(key, bounds));

        clear_webtag_content_bounds(key);
        assert!(webtag_content_bounds_changed(key, bounds));
        clear_webtag_content_bounds(key);
    }

    #[test]
    fn hidden_parked_hosts_do_not_keep_the_message_loop_alive() {
        assert!(!registered_host_keeps_message_loop(1, 2, true, true, false));
        assert!(registered_host_keeps_message_loop(1, 2, true, true, true));
        assert!(!registered_host_keeps_message_loop(1, 1, true, true, true));
    }

    #[test]
    fn headless_hosts_use_a_message_only_parent() {
        assert_eq!(
            default_host_parent_window(true),
            Some(WindowsAndMessaging::HWND_MESSAGE)
        );
        assert_eq!(default_host_parent_window(false), None);
    }

    #[cfg(all(feature = "shell-chrome", feature = "device-frame"))]
    #[test]
    fn bottom_sheet_inherits_only_device_screen_bottom_corners() {
        let screen = RECT {
            left: 1083,
            top: 270,
            right: 1476,
            bottom: 1122,
        };
        let bottom_sheet = RECT {
            left: 1083,
            top: 590,
            right: 1476,
            bottom: 1122,
        };
        let inset_card = RECT {
            left: 1107,
            top: 430,
            right: 1452,
            bottom: 930,
        };

        assert_eq!(
            device_frame_surface_corner_radii(bottom_sheet, screen, 54),
            [0, 0, 54, 54]
        );
        assert_eq!(
            device_frame_surface_corner_radii(inset_card, screen, 54),
            [0; 4]
        );

        let radii = [0, 0, 54, 54];
        assert_eq!(
            per_corner_region_row_span(393, 532, radii, 0),
            Some((0, 393))
        );
        assert_eq!(
            per_corner_region_row_span(393, 532, radii, 531),
            Some((47, 346))
        );
        assert_eq!(
            per_corner_region_row_span(393, 532, radii, 300),
            Some((0, 393))
        );
    }

    #[test]
    #[cfg(feature = "shell-chrome")]
    fn a_landscape_navigation_bar_cuts_only_the_screen_corner_it_meets() {
        let (width, height) = (40, 20);
        let mut pixels = vec![0xff3b_82f6_u32; (width * height) as usize];
        super::clip_overlay_corners(&mut pixels, width, height, [0, 10, 0, 0], Some(0xff14_1414));
        let at = |x: i32, y: i32| pixels[(y * width + x) as usize];
        assert_eq!(at(width - 1, 0) >> 24, 0);
        assert_eq!(at(0, 0), 0xff3b_82f6);
        assert_eq!(at(width - 1, height - 1), 0xff3b_82f6);
        assert_eq!(at(width - 11, 0), 0xff3b_82f6);

        let rect = |left, top, right, bottom| windows::Win32::Foundation::RECT {
            left,
            top,
            right,
            bottom,
        };
        let screen = rect(0, 0, 678, 466);
        // A 38 px bar keeps the 32 px screen radius instead of half its height.
        assert_eq!(
            super::screen_corner_radii_for(rect(80, 0, 678, 38), screen, 32),
            [0, 32, 0, 0]
        );
        assert_eq!(
            super::screen_corner_radii_for(rect(0, 0, 678, 38), screen, 32),
            [32, 32, 0, 0]
        );
    }

    #[test]
    #[cfg(feature = "shell-chrome")]
    fn phone_switcher_alpha_clips_to_the_device_screen_corners() {
        let width = 100;
        let height = 100;
        let mut pixels = vec![0x00ff_ffff; (width * height) as usize];

        apply_phone_switcher_alpha(&mut pixels, width, height, 50, 20);

        let alpha_at = |x: i32, y: i32| pixels[(y * width + x) as usize] >> 24;
        assert_eq!(alpha_at(0, 0), 0);
        assert_eq!(alpha_at(50, 0), 0x59);
        assert_eq!(alpha_at(0, 99), 0);
        assert_eq!(alpha_at(50, 99), 0xff);
    }
}
