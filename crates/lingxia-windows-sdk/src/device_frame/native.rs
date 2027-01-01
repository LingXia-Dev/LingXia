//! Native device-frame presentation mechanic for Windows host windows.
//!
//! Presents a host window as a fixed-size framed content surface:
//! the host window is restyled borderless at the content size, its screen
//! corners are rounded by anti-aliased companion overlays (see
//! [`corner_mask`]) painted over the WebView2 surface, and a per-pixel-alpha
//! layered companion window is kept glued behind it, painting the optional
//! toolbar, the bezel with anti-aliased outer corners, and a soft drop
//! shadow.
//!
//! Device sizes, radii, colors, toolbar labels, and toolbar command ids are
//! supplied by the host layer through [`WindowsDeviceFrame`]. Dragging the
//! toolbar or the bezel moves the assembly.

use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, OnceLock};

#[cfg(feature = "shell-chrome")]
use crate::shell::WindowsShellTabBarPosition;
use crate::window_host::{
    comes_forward, find_host_window_for_webview, launch_comes_forward, post_to_window_thread,
    request_host_window_layout_forced as request_sdk_host_window_layout,
};
use lingxia_webview::WebTag;
use lingxia_windows_contract::{WindowsHostWindow, add_host_window_created_handler};
use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, ClientToScreen,
    CombineRgn, CreateCompatibleDC, CreateDIBSection, CreateRectRgn, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDC, HDC, HGDIOBJ, RGN_OR, ReleaseDC, SelectObject, SetWindowRgn,
};
use windows::Win32::System::LibraryLoader;
use windows::Win32::UI::WindowsAndMessaging::{self, WNDCLASSW, WNDPROC};
use windows::core::{PCWSTR, w};

use super::{
    WindowsDeviceFrame, WindowsDeviceFrameHinge, WindowsDeviceFrameSelectorEntry,
    WindowsDeviceFrameStatusBar, WindowsDeviceFrameToolbar,
};

mod capsule;
mod corner_mask;
mod cutout;
mod frame_window;
mod hinge;
mod info_sheet;
mod paint;
mod status_bar;

/// Scheme overlays (capsule pill, info sheet) follow: the simulated host
/// appearance the runner pins, not the OS.
pub(super) fn overlay_is_dark() -> bool {
    lxapp::host_appearance_dark()
}

pub(crate) use capsule::CapsuleColors;
#[cfg_attr(not(feature = "shell-chrome"), allow(unused_imports))]
pub(super) use capsule::set_capsule_colors;
use capsule::{create_capsule_window, destroy_capsule, hide_capsule, reposition_capsule};
use corner_mask::{
    create_corner_mask, destroy_corner_mask, hide_corner_mask, reposition_corner_mask,
};
use cutout::{create_cutout_window, destroy_cutout, hide_cutout, reposition_cutout};
use frame_window::create_frame_window;
use hinge::{create_hinge_window, destroy_hinge, hide_hinge, repaint_hinge, reposition_hinge};
pub(super) use info_sheet::{DeviceFrameInfoSheet, InfoSheetBadge, SheetAction};
use paint::paint_frame_window;
use status_bar::{
    create_status_bar, destroy_status_bar, hide_status_bar, repaint_status_bar,
    reposition_status_bar,
};

pub(super) type WindowsDeviceFrameCommandHandler = Arc<dyn Fn(u32) + Send + Sync>;

static DEVICE_FRAME_COMMAND_HANDLER: OnceLock<Mutex<Option<WindowsDeviceFrameCommandHandler>>> =
    OnceLock::new();
static INITIAL_DEVICE_FRAME: OnceLock<Mutex<Option<WindowsDeviceFrame>>> = OnceLock::new();
static INITIAL_DEVICE_FRAME_HOOK: OnceLock<()> = OnceLock::new();

pub(super) fn set_device_frame_command_handler(handler: WindowsDeviceFrameCommandHandler) {
    let slot = DEVICE_FRAME_COMMAND_HANDLER.get_or_init(|| Mutex::new(None));
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(handler);
    }
}

pub(super) fn set_initial_device_frame(frame: WindowsDeviceFrame) {
    let slot = INITIAL_DEVICE_FRAME.get_or_init(|| Mutex::new(None));
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(frame);
    }
    INITIAL_DEVICE_FRAME_HOOK.get_or_init(|| {
        // Consume the armed frame on the next host window only — framing every
        // window the lxapp creates would leak a bezel + capsule per window. A
        // runner re-arms this slot before a restart so the recreated window
        // comes back framed.
        add_host_window_created_handler(Arc::new(|window| {
            let frame = INITIAL_DEVICE_FRAME
                .get()
                .and_then(|slot| slot.lock().ok())
                .and_then(|mut slot| slot.take());
            if let Some(frame) = frame {
                apply_device_frame(hwnd_from_handle(window), frame);
            }
        }));
    });
}

pub(super) fn show_info_sheet(window: isize, info: DeviceFrameInfoSheet) {
    info_sheet::show_info_sheet(hwnd_from_handle(window), info);
}

/// Timer used while the content or shell window is in an interactive
/// move/size loop. It mirrors the host window's live-layout cadence but is
/// owned here because the device-frame shell is Windows-host chrome.
const SIZEMOVE_TIMER_ID: usize = 0x4C58_4456; // "LXDV"

const SIZEMOVE_TIMER_INTERVAL_MS: u32 = 16;

/// Timer that ticks the simulated status-bar clock.
const CLOCK_TIMER_ID: usize = 0x4C58_434B; // "LXCK"
const CLOCK_TIMER_INTERVAL_MS: u32 = 20_000;

/// Screen radius clamped to geometry the content window can represent.
fn screen_corner_radius(spec: &WindowsDeviceFrame) -> i32 {
    spec.screen_corner_radius
        .clamp(0, spec.screen_width.min(spec.screen_height) / 2)
}

/// Display scale honoring the monitor DPI, limited by the available work
/// area. Device presets are logical pixels; the toolbar and shadow margins
/// are host chrome at `chrome_scale`, so only the bezel block shrinks to fit.
fn fit_scale_for(
    content: HWND,
    spec: &WindowsDeviceFrame,
    chrome_scale: f64,
    suggested: Option<RECT>,
) -> f64 {
    fit_scale_in(
        suggested
            .and_then(monitor_work_area_for_rect)
            .unwrap_or_else(|| monitor_work_area(content)),
        spec,
        chrome_scale,
    )
}

fn fit_scale_in(work: RECT, spec: &WindowsDeviceFrame, chrome_scale: f64) -> f64 {
    let (margin, toolbar_block) = chrome_extent(spec, chrome_scale);
    let avail_width = (work.right - work.left - 2 * margin).max(1) as f64;
    let avail_height = (work.bottom - work.top - toolbar_block - 2 * margin).max(1) as f64;
    let bezel_width = (spec.screen_width + 2 * spec.bezel_width).max(1) as f64;
    let bezel_height = (spec.screen_height + 2 * spec.bezel_width).max(1) as f64;
    fit_scale(
        chrome_scale,
        (bezel_width, bezel_height),
        (avail_width, avail_height),
    )
}

fn fit_scale(monitor_scale: f64, device: (f64, f64), available: (f64, f64)) -> f64 {
    monitor_scale
        .min(available.0 / device.0)
        .min(available.1 / device.1)
}

fn monitor_work_area_for_rect(rect: RECT) -> Option<RECT> {
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect,
    };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let monitor = MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info)
            .as_bool()
            .then_some(info.rcWork)
    }
}

fn monitor_work_area(hwnd: HWND) -> RECT {
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            return info.rcWork;
        }
    }
    RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    }
}

/// Uniformly scales every geometric spec field by `fit`.
fn scale_spec(spec: &mut WindowsDeviceFrame, fit: f64) {
    let scaled = |value: i32| ((value as f64) * fit).round() as i32;
    // WebView2 rounds its CSS viewport up. Rounding HWND bounds up as well
    // can turn a 430px preset into 431 CSS px at a fractional fit factor.
    spec.screen_width = (spec.screen_width as f64 * fit).floor().max(1.0) as i32;
    spec.screen_height = (spec.screen_height as f64 * fit).floor().max(1.0) as i32;
    spec.bezel_width = scaled(spec.bezel_width);
    spec.outer_corner_radius = scaled(spec.outer_corner_radius);
    spec.screen_corner_radius = scaled(spec.screen_corner_radius);
    if let Some(cutout) = spec.cutout.as_mut() {
        cutout.width = scaled(cutout.width).max(1);
        cutout.height = scaled(cutout.height).max(1);
        cutout.corner_radius = scaled(cutout.corner_radius);
    }
    if let Some(hinge) = spec.hinge.as_mut() {
        hinge.x = scaled(hinge.x);
        hinge.y = scaled(hinge.y);
        hinge.width = scaled(hinge.width);
        hinge.height = scaled(hinge.height);
    }
    if let Some(status_bar) = spec.status_bar.as_mut() {
        status_bar.height = scaled(status_bar.height).max(1);
    }
    // Its capsule stays in points: the shell lays that out and scales it.
    if let Some(tab_bar) = spec.tab_bar.as_mut() {
        tab_bar.height = scaled(tab_bar.height);
        tab_bar.growth = scaled(tab_bar.growth);
    }
}

/// Outer radius shared by the frame bitmap and the corner-mask overlay.
/// Expanding the screen by the bezel width also expands its corner radius;
/// otherwise the two arcs cross near each corner and leave a pointed wedge.
fn outer_corner_radius(spec: &WindowsDeviceFrame) -> i32 {
    let bezel = spec.bezel_width.max(0);
    let max_radius = (spec.screen_width.min(spec.screen_height) / 2 + bezel).max(1);
    spec.outer_corner_radius
        .max(screen_corner_radius(spec) + bezel)
        .clamp(1, max_radius)
}

fn dispatch_device_frame_command(id: u32) -> bool {
    let handler = DEVICE_FRAME_COMMAND_HANDLER
        .get()
        .and_then(|slot| slot.lock().ok())
        .and_then(|slot| slot.clone());
    let Some(handler) = handler else {
        return false;
    };
    let _ = std::thread::Builder::new()
        .name(format!("lingxia-windows-device-frame-{id}"))
        .spawn(move || handler(id));
    true
}

/// Soft drop-shadow ring rendered around the bezel in the layered bitmap.
const FRAME_SHADOW_MARGIN: i32 = 24;

/// Vertical shadow offset (shadow biased downwards, like a light from
/// above).
const FRAME_SHADOW_OFFSET_Y: f32 = 5.0;

/// Peak shadow alpha at the bezel edge.
const FRAME_SHADOW_ALPHA: f32 = 0.38;

// Toolbar metrics and colors, mirroring the macOS `SimulatorToolbar`.
const TOOLBAR_HEIGHT: i32 = 32;
const TOOLBAR_GAP: i32 = 12;
const TOOLBAR_RADIUS: i32 = 8;
const TOOLBAR_COLOR: u32 = 0x2E2E2E;
const TOOLBAR_ALPHA: u32 = 250;
const TOOLBAR_DOT_RADIUS: f32 = 6.0;
const TOOLBAR_SIDE_MARGIN: i32 = 10;
const TOOLBAR_DOT_SPACING: i32 = 8;
const CLOSE_DOT_COLOR: u32 = 0xFF6159;
const MINIMIZE_DOT_COLOR: u32 = 0xFFBD38;

/// Scale of the toolbar and shadow ring: the monitor DPI. They are host
/// chrome around the device, so they keep their size when the bezel block
/// shrinks to fit the work area, like the macOS runner's point-sized toolbar.
fn chrome_scale_for(content: HWND) -> f64 {
    crate::dpi::window_scale(content)
}

fn chrome_px(value: i32, chrome_scale: f64) -> i32 {
    (f64::from(value) * chrome_scale).round() as i32
}

/// Shadow margin and toolbar block (toolbar plus gap; 0 without a toolbar)
/// at `chrome_scale`. The fit and the layout share it so the assembly that
/// was fitted is the one laid out.
fn chrome_extent(spec: &WindowsDeviceFrame, chrome_scale: f64) -> (i32, i32) {
    let margin = chrome_px(FRAME_SHADOW_MARGIN, chrome_scale);
    let toolbar_block = if spec.toolbar.is_some() {
        chrome_px(TOOLBAR_HEIGHT, chrome_scale) + chrome_px(TOOLBAR_GAP, chrome_scale)
    } else {
        0
    };
    (margin, toolbar_block)
}

/// Maximum number of foldable posture segments shown beside the device selector.
const MAX_POSTURE_SEGMENTS: usize = 6;

/// Pixel geometry of one presented frame, all in shell-window coordinates.
#[derive(Debug, Clone, Copy, Default)]
struct FrameLayout {
    /// Scale the toolbar and shadow were laid out at (see [`chrome_scale_for`]).
    chrome_scale: f64,
    /// Shell (layered) window size.
    width: i32,
    height: i32,
    /// Toolbar capsule rect; empty (all zero) without a toolbar.
    toolbar: RECT,
    /// Bezel rect (device silhouette).
    bezel: RECT,
    /// Content window offset from the shell window origin.
    content_offset: (i32, i32),
    /// Interactive toolbar rects (empty without a toolbar).
    close_rect: RECT,
    minimize_rect: RECT,
    selector_rect: RECT,
    posture_rects: [Option<(u32, RECT)>; MAX_POSTURE_SEGMENTS],
    action_rect: RECT,
    rotate_rect: RECT,
    appearance_rect: RECT,
}

impl FrameLayout {
    /// A toolbar or shadow metric at this layout's chrome scale.
    fn px(&self, value: i32) -> i32 {
        chrome_px(value, self.chrome_scale)
    }
}

fn compute_layout(spec: &WindowsDeviceFrame, chrome_scale: f64) -> FrameLayout {
    let (margin, toolbar_block) = chrome_extent(spec, chrome_scale);
    let bezel_width = spec.screen_width + 2 * spec.bezel_width;
    let bezel_height = spec.screen_height + 2 * spec.bezel_width;
    let has_toolbar = spec.toolbar.is_some();
    let bezel_top = margin + toolbar_block;
    let mut layout = FrameLayout {
        chrome_scale,
        width: bezel_width + 2 * margin,
        height: bezel_height + toolbar_block + 2 * margin,
        bezel: RECT {
            left: margin,
            top: bezel_top,
            right: margin + bezel_width,
            bottom: bezel_top + bezel_height,
        },
        content_offset: (margin + spec.bezel_width, bezel_top + spec.bezel_width),
        ..Default::default()
    };
    if has_toolbar {
        let toolbar_height = layout.px(TOOLBAR_HEIGHT);
        layout.toolbar = RECT {
            left: margin,
            top: margin,
            right: margin + bezel_width,
            bottom: margin + toolbar_height,
        };
        // The close/minimize dots exist only when the toolbar owns the window
        // controls; otherwise the shell chrome keeps its standard caption
        // buttons and the rects stay empty (never drawn, never hit).
        if spec
            .toolbar
            .as_ref()
            .is_some_and(|toolbar| toolbar.window_dots)
        {
            let dot = (TOOLBAR_DOT_RADIUS * 2.0 * chrome_scale as f32).round() as i32;
            let dot_top = layout.toolbar.top + (toolbar_height - dot) / 2;
            let side_margin = layout.px(TOOLBAR_SIDE_MARGIN);
            let spacing = layout.px(TOOLBAR_DOT_SPACING);
            layout.close_rect = RECT {
                left: layout.toolbar.left + side_margin,
                top: dot_top,
                right: layout.toolbar.left + side_margin + dot,
                bottom: dot_top + dot,
            };
            layout.minimize_rect = RECT {
                left: layout.close_rect.right + spacing,
                top: dot_top,
                right: layout.close_rect.right + spacing + dot,
                bottom: dot_top + dot,
            };
        }
        // selector_rect and action_rect depend on text metrics; they are
        // filled in during painting (see paint_frame_window).
    }
    layout
}

struct DeviceFrameState {
    /// The layered shell window glued behind the content window.
    frame: isize,
    /// The floating capsule overlay pinned over the content (0 when absent).
    capsule: isize,
    /// The active page's capsule colours; `None` until a page supplies them.
    capsule_colors: Option<capsule::CapsuleColors>,
    /// The top-centered phone screen cutout overlay (0 when absent).
    cutout: isize,
    /// The click-through fold hinge/crease overlay (0 when absent).
    hinge: isize,
    /// The overlay that rounds the screen corners over the WebView2
    /// surface (0 when the device keeps square corners).
    corner_mask: isize,
    /// The top status-bar overlay (time + signal/battery), 0 when absent.
    status_bar: isize,
    spec: WindowsDeviceFrame,
    /// Logical geometry, retained so monitor changes never rescale an
    /// already-scaled frame.
    logical_spec: WindowsDeviceFrame,
    /// Scale from `logical_spec` to `spec`: the monitor DPI, reduced when the
    /// device would overflow the work area. The webview mirrors it as its
    /// rasterization scale so pages keep the simulated device's logical
    /// viewport.
    fit_scale: f64,
    layout: FrameLayout,
    /// `GWL_STYLE` of the content window before the borderless restyle.
    saved_style: isize,
}

/// Active device-frame presentations, keyed by content window handle.
static DEVICE_FRAMES: OnceLock<Mutex<HashMap<isize, DeviceFrameState>>> = OnceLock::new();

thread_local! {
    // SetWindowPos re-enters sync_device_frame_for_content via WM_WINDOWPOSCHANGED.
    static ENFORCING_SPEC_SIZE: Cell<bool> = const { Cell::new(false) };
}

#[derive(Debug, Clone, Copy)]
struct DeviceFrameWindowState {
    original_proc: isize,
}

static WINDOW_STATES: OnceLock<Mutex<HashMap<isize, DeviceFrameWindowState>>> = OnceLock::new();

/// Last content-window screen rect a sync repositioned the frame + overlays to,
/// keyed by content window. A page switch (tab tap, device selector) fires
/// geometry/z-order changes that don't move the window; re-running the shell +
/// overlay `SetWindowPos` for an unchanged rect makes the bezel and corner
/// overlays visibly jitter. Skipping the no-op reposition removes that.
static LAST_SYNC_RECT: OnceLock<Mutex<HashMap<isize, RECT>>> = OnceLock::new();

fn rects_equal(a: &RECT, b: &RECT) -> bool {
    a.left == b.left && a.top == b.top && a.right == b.right && a.bottom == b.bottom
}

fn last_sync_rect(content: isize) -> Option<RECT> {
    LAST_SYNC_RECT
        .get()
        .and_then(|map| map.lock().ok())
        .and_then(|map| map.get(&content).copied())
}

fn set_last_sync_rect(content: isize, rect: RECT) {
    let map = LAST_SYNC_RECT.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut map) = map.lock() {
        map.insert(content, rect);
    }
}

fn clear_last_sync_rect(content: isize) {
    if let Some(map) = LAST_SYNC_RECT.get()
        && let Ok(mut map) = map.lock()
    {
        map.remove(&content);
    }
}

fn frame_state<T>(content: isize, read: impl FnOnce(&DeviceFrameState) -> T) -> Option<T> {
    DEVICE_FRAMES
        .get()
        .and_then(|frames| frames.lock().ok())
        .and_then(|frames| frames.get(&content).map(read))
}

fn spec_wants_capsule(spec: &WindowsDeviceFrame) -> bool {
    spec.toolbar
        .as_ref()
        .is_some_and(|toolbar| !toolbar.capsule_items.is_empty())
}

fn capsule_handle_matches_spec(state: &DeviceFrameState) -> bool {
    let present = state.capsule != 0 && is_window_handle_valid(state.capsule);
    spec_wants_capsule(&state.spec) == present
}

/// Copy only the capsule toolbar fields so Page Chrome can observe a toggle
/// before the UI-thread HWND create/destroy runs. Appearance glyphs stay
/// unpatched so the toolbar-only paint path still sees a real delta.
fn adopt_capsule_toolbar(handle: isize, spec: &WindowsDeviceFrame) {
    let Some(frames) = DEVICE_FRAMES.get() else {
        return;
    };
    let Ok(mut frames) = frames.lock() else {
        return;
    };
    let Some(state) = frames.get_mut(&handle) else {
        return;
    };
    match (state.spec.toolbar.as_mut(), spec.toolbar.as_ref()) {
        (Some(dst), Some(src)) => {
            dst.capsule_items = src.capsule_items.clone();
            dst.capsule_close_command = src.capsule_close_command;
        }
        (None, Some(_)) => state.spec.toolbar = spec.toolbar.clone(),
        _ => {}
    }
}

fn sync_capsule_overlay(content: HWND, spec: &WindowsDeviceFrame, existing: isize) -> isize {
    if spec_wants_capsule(spec) {
        if existing != 0 && is_window_handle_valid(existing) {
            existing
        } else {
            create_capsule_window(
                content,
                spec,
                content_fit_scale(hwnd_handle(content)).unwrap_or(1.0),
            )
            .unwrap_or(0)
        }
    } else {
        destroy_capsule(existing);
        0
    }
}

/// True while `content` (a top-level host window handle) is wrapped in a
/// simulator device frame. The shell drops its own window caption on a framed
/// screen, since the frame's toolbar owns those controls.
#[cfg_attr(not(feature = "browser-runtime"), allow(dead_code))]
pub(super) fn window_has_frame(content: isize) -> bool {
    frame_state(content, |_| ()).is_some()
}

pub(super) fn window_has_capsule(content: isize) -> bool {
    frame_state(content, |state| {
        spec_wants_capsule(&state.spec)
            && state.capsule != 0
            && is_window_handle_valid(state.capsule)
    })
    .unwrap_or(false)
}

pub(super) fn frame_window(content: isize) -> Option<isize> {
    frame_state(content, |state| state.frame).filter(|frame| *frame != 0)
}

pub(super) fn frame_shown(content: isize) -> bool {
    frame_state(content, |state| state.frame).is_some_and(|frame| unsafe {
        WindowsAndMessaging::IsWindowVisible(hwnd_from_handle(frame)).as_bool()
    })
}

/// Hairline color for the frameless screen outline (`0xAARGB`; the partial
/// alpha selects the composition layer's outline mode).
const FRAMELESS_OUTLINE_COLOR: u32 = 0xE030_3030;

/// Screen-silhouette corner radius plus the corner style (`0xAARGB`) for a
/// framed content window, `None` when unframed. A bezeled device gets
/// opaque bezel-colored wedges; a frameless one gets the outline ring that
/// covers the window region's cut edge.
pub(super) fn content_screen_clip_style(content: isize) -> Option<(i32, u32)> {
    frame_state(content, |state| {
        let color = if state.spec.bezel_width > 0 {
            0xff00_0000 | state.spec.screen_corner_color
        } else {
            FRAMELESS_OUTLINE_COLOR
        };
        (screen_corner_radius(&state.spec), color)
    })
}

/// Display scale of the content window's device frame (monitor DPI limited
/// by the work area), `None` when unframed.
pub(super) fn content_fit_scale(content: isize) -> Option<f64> {
    frame_state(content, |state| state.fit_scale)
}

/// The first framed content window whose capsule is visible, answered as the
/// capsule's page-space rect. The Runner presents one simulated phone at a
/// time, so "first" is "the phone"; a host with no device frame answers None.
pub(super) fn visible_capsule_page_rect() -> Option<String> {
    let frames = DEVICE_FRAMES.get()?;
    let handles: Vec<isize> = frames
        .lock()
        .ok()?
        .iter()
        .filter(|(_, state)| spec_wants_capsule(&state.spec) && state.capsule != 0)
        .map(|(handle, _)| *handle)
        .collect();
    handles
        .into_iter()
        .find_map(|handle| capsule::capsule_page_rect(hwnd_from_handle(handle)))
}

pub(crate) fn visible_capsule_reserve_width() -> i32 {
    let Some(frames) = DEVICE_FRAMES.get() else {
        return capsule::capsule_reserve_width();
    };
    let Ok(frames) = frames.lock() else {
        return capsule::capsule_reserve_width();
    };
    if frames.is_empty() || frames.values().any(|state| spec_wants_capsule(&state.spec)) {
        capsule::capsule_reserve_width()
    } else {
        0
    }
}

/// True while `content`'s frame toolbar carries the close/minimize dots and
/// therefore owns the window controls. A framed simulated desktop returns
/// `false`: the shell keeps its standard caption buttons there.
#[cfg_attr(not(feature = "shell-chrome"), allow(dead_code))]
pub(super) fn frame_is_touch(window: isize) -> bool {
    frame_state(window, |state| state.spec.touch).unwrap_or(false)
}

pub(super) fn frame_owns_window_controls(content: isize) -> bool {
    frame_state(content, |state| {
        state
            .spec
            .toolbar
            .as_ref()
            .is_some_and(|toolbar| toolbar.window_dots)
    })
    .unwrap_or(false)
}

/// Updates the simulated status bar's foreground + background for `content` and
/// repaints it (on the window thread). The shell calls this per page so the bar
/// color extends the page's navigation-bar color and the text stays legible.
#[cfg_attr(not(feature = "shell-chrome"), allow(dead_code))]
pub(super) fn set_status_bar_style(
    content: isize,
    foreground: u32,
    background: u32,
    transparent: bool,
) {
    let changed = DEVICE_FRAMES
        .get()
        .and_then(|frames| frames.lock().ok())
        .map(|mut frames| {
            let Some(state) = frames.get_mut(&content) else {
                return false;
            };
            let Some(bar) = state.spec.status_bar.as_mut() else {
                return false;
            };
            if bar.foreground == foreground
                && bar.background == background
                && bar.transparent == transparent
            {
                return false;
            }
            bar.foreground = foreground;
            bar.background = background;
            bar.transparent = transparent;
            true
        })
        .unwrap_or(false);
    if changed && is_window_handle_valid(content) {
        repaint_status_bar(hwnd_from_handle(content));
    }
}

/// Height of the simulated status bar for the framed window `content`, or 0 when
/// it is not framed / has no status bar. The shell reserves this strip so its
/// nav bar + content sit below the status bar overlay.
#[cfg_attr(not(feature = "shell-chrome"), allow(dead_code))]
pub(super) fn status_bar_height(content: isize) -> i32 {
    frame_state(content, |state| {
        state
            .spec
            .status_bar
            .as_ref()
            .map(|bar| bar.height)
            .unwrap_or(0)
    })
    .unwrap_or(0)
}

pub(super) fn tab_bar(content: isize) -> Option<(super::WindowsDeviceFrameTabBar, f64)> {
    frame_state(content, |state| {
        Some((state.spec.tab_bar?, state.fit_scale))
    })
    .flatten()
}

pub(super) fn tab_capsule(
    content: isize,
) -> Option<(i32, f64, super::WindowsDeviceFrameTabCapsule)> {
    frame_state(content, |state| {
        let bar = state.spec.tab_bar?;
        Some((
            state.logical_spec.screen_width,
            state.fit_scale,
            bar.capsule,
        ))
    })
    .flatten()
}

pub(super) fn set_frame_overlays_visible(content: isize, visible: bool) {
    if !window_has_frame(content) || !is_window_handle_valid(content) {
        return;
    }
    let hwnd = hwnd_from_handle(content);
    // The overlays must never float over another app: a caller asking to show
    // them while the screen is actually minimized or hidden (a layout pass can
    // race a minimize) is treated as "hide". This mirrors the gate in
    // `sync_device_frame_for_content`.
    let truly_visible = visible
        && unsafe {
            WindowsAndMessaging::IsWindowVisible(hwnd).as_bool()
                && !WindowsAndMessaging::IsIconic(hwnd).as_bool()
        };
    if truly_visible {
        reposition_status_bar(hwnd);
        reposition_cutout(hwnd);
        reposition_hinge(hwnd);
        reposition_corner_mask(hwnd);
        reposition_capsule(hwnd);
    } else {
        info_sheet::dismiss_info_sheet_for_content(content);
        hide_capsule(hwnd);
        hide_cutout(hwnd);
        hide_hinge(hwnd);
        hide_corner_mask(hwnd);
        hide_status_bar(hwnd);
    }
}

pub(super) fn hide_device_frame_for_handle(handle: isize) {
    hide_device_frame_chrome(hwnd_from_handle(handle));
}

fn hide_device_frame_chrome(content: HWND) {
    let handle = hwnd_handle(content);
    info_sheet::dismiss_info_sheet_for_content(handle);
    if let Some(frame) = frame_state(handle, |state| state.frame).filter(|frame| *frame != 0)
        && is_window_handle_valid(frame)
    {
        unsafe {
            let _ = WindowsAndMessaging::ShowWindow(
                hwnd_from_handle(frame),
                WindowsAndMessaging::SW_HIDE,
            );
        }
    }
    hide_capsule(content);
    hide_cutout(content);
    hide_hinge(content);
    hide_corner_mask(content);
    hide_status_bar(content);
    // Force the next active sync to re-pin everything after a hide.
    clear_last_sync_rect(handle);
}

/// The framed screen `window` belongs to, as its content window or its bezel, with the
/// screen's corner radius in that window's pixels.
pub(super) fn framed_screen(window: isize) -> Option<(isize, i32)> {
    let frames = DEVICE_FRAMES.get()?.lock().ok()?;
    let (content, state) = frames
        .iter()
        .find(|(content, state)| **content == window || state.frame == window)?;
    let mut client = RECT::default();
    // SAFETY: reads a window's client size.
    unsafe { WindowsAndMessaging::GetClientRect(hwnd_from_handle(*content), &mut client) }.ok()?;
    let scale = client.right as f32 / state.spec.screen_width.max(1) as f32;
    Some((
        *content,
        (screen_corner_radius(&state.spec) as f32 * scale).round() as i32,
    ))
}

fn frame_state_by_frame<T>(
    frame: HWND,
    read: impl FnOnce(isize, &DeviceFrameState) -> T,
) -> Option<T> {
    let frame = hwnd_handle(frame);
    DEVICE_FRAMES
        .get()
        .and_then(|frames| frames.lock().ok())
        .and_then(|frames| {
            frames
                .iter()
                .find(|(_, state)| state.frame == frame)
                .map(|(content, state)| read(*content, state))
        })
}

/// Presents (or clears) a device frame around the top-level window showing
/// `webtag`. Attached surfaces resolve to their group host window. The
/// restyle runs on the window's UI thread; this call only fails when no
/// window exists for `webtag`. Safe to call from any thread.
pub(super) fn set_webview_device_frame(
    webtag: &WebTag,
    frame: Option<WindowsDeviceFrame>,
) -> Result<(), String> {
    let host_window = find_host_window_for_webview(webtag).map_err(|err| err.to_string())?;
    let handle = host_window.window;
    if let Some(spec) = frame.as_ref() {
        adopt_capsule_toolbar(handle, spec);
    }
    let posted = post_to_window_thread(
        handle,
        Box::new(move || match frame {
            Some(spec) => apply_device_frame(hwnd_from_handle(handle), spec),
            None => clear_device_frame(hwnd_from_handle(handle)),
        }),
    );
    if posted {
        Ok(())
    } else {
        Err("device frame target window is not accepting messages".to_string())
    }
}

#[cfg(feature = "shell-chrome")]
pub(super) fn set_webview_device_frame_and_tabbar_position(
    webtag: &WebTag,
    appid: String,
    frame: WindowsDeviceFrame,
    tabbar_position: WindowsShellTabBarPosition,
) -> Result<(), String> {
    let host_window = find_host_window_for_webview(webtag).map_err(|err| err.to_string())?;
    let handle = host_window.window;
    adopt_capsule_toolbar(handle, &frame);
    let posted = post_to_window_thread(
        handle,
        Box::new(move || {
            let content = hwnd_from_handle(handle);
            apply_device_frame_deferred_layout(content, frame);
            crate::shell::set_windows_shell_tabbar_position_on_window_thread(
                &appid,
                tabbar_position,
            );
            request_host_window_layout(content);
            // Overlay create/destroy has landed; republish so custom-nav
            // pages drop or restore capsuleRect without waiting for a nav.
            if let Some(app) = lxapp::try_get(&appid) {
                app.sync_host_ui();
            }
        }),
    );
    if posted {
        Ok(())
    } else {
        Err("device frame target window is not accepting messages".to_string())
    }
}

/// Applies `spec` to `content` (on its UI thread): restyles the window
/// borderless at screen size, rounds its corners, and creates/updates the
/// layered shell window behind it.
fn apply_device_frame(content: HWND, spec: WindowsDeviceFrame) {
    apply_device_frame_inner(content, spec, true, None);
}

fn apply_device_frame_on_dpi_change(
    content: HWND,
    spec: WindowsDeviceFrame,
    suggested: Option<RECT>,
) {
    apply_device_frame_inner(content, spec, true, suggested);
}

#[cfg(feature = "shell-chrome")]
fn apply_device_frame_deferred_layout(content: HWND, spec: WindowsDeviceFrame) {
    apply_device_frame_inner(content, spec, false, None);
}

fn apply_device_frame_inner(
    content: HWND,
    mut spec: WindowsDeviceFrame,
    sync_host_layout: bool,
    suggested: Option<RECT>,
) {
    if spec.screen_width <= 0 || spec.screen_height <= 0 {
        log::warn!("ignoring device frame with empty screen: {spec:?}");
        return;
    }
    // One runner silhouette. Overflow tabs spawn a temporary top-level parent
    // before present; wrapping an unframed window here would flash a second
    // empty bezel. An already-framed window still proceeds so capsule/device
    // updates are never blocked.
    let handle = hwnd_handle(content);
    if !window_has_frame(handle)
        && framed_content_windows().into_iter().any(|existing| {
            existing != handle
                && unsafe {
                    WindowsAndMessaging::IsWindowVisible(hwnd_from_handle(existing)).as_bool()
                }
        })
    {
        return;
    }
    // Scale the logical preset to the monitor DPI, shrunk to the work area
    // when it would not fit (the macOS runner's fitScale): every geometric
    // spec field scales together, so the frame, overlays, and corner visuals
    // stay proportionate. The factor is kept on the frame state; the shell
    // mirrors it into the webview's rasterization scale so the page keeps the
    // device's logical viewport.
    let logical_spec = spec.clone();
    let chrome_scale = chrome_scale_for(content);
    let fit = fit_scale_for(content, &spec, chrome_scale, suggested);
    scale_spec(&mut spec, fit);
    install_device_frame_subclass(content);
    // The status bar's transparent/foreground/background are page-driven — the
    // shell sets them per active page (e.g. an immersive `custom` page floats a
    // transparent strip). The device frame only owns the bar's geometry, so
    // carry the live style across a re-apply. Otherwise re-framing (a device
    // switch, or the window-created hook re-firing) rebuilds with the opaque
    // `frame_spec` default and clobbers the immersive page's transparent strip.
    // Merging before the equality check also makes a same-device re-apply
    // compare equal, downgrading it to a reposition-only sync (no rebuild).
    if let (Some(old_sb), Some(new_sb)) = (
        frame_state(handle, |state| state.spec.status_bar.clone()).flatten(),
        spec.status_bar.as_mut(),
    ) {
        new_sb.transparent = old_sb.transparent;
        new_sb.foreground = old_sb.foreground;
        new_sb.background = old_sb.background;
    }
    // A DPI change can leave the fitted spec as it was (e.g. a device fitted
    // to the work area on both monitors) while the toolbar must still resize.
    let chrome_changed =
        frame_state(handle, |state| state.layout.chrome_scale != chrome_scale).unwrap_or(false);
    if !chrome_changed && !device_frame_needs_rebuild(content, &spec) {
        if sync_host_layout {
            sync_device_frame_for_content(content);
        }
        return;
    }
    // Same device geometry, different toolbar model (appearance glyph or
    // capsule presence): repaint the existing layered shell in place instead of
    // rebuilding every companion window, which visibly flashes the bezel.
    // Never take this path when the content window no longer matches the
    // spec screen — that is how the selector can say "iPhone 15 Pro" while
    // the WebView is still a desktop-sized expanded surface. Capsule items
    // live on the toolbar spec, so this path must still create or destroy
    // the floating overlay — a paint-only update leaves the pill on screen
    // when the spec drops the capsule.
    let toolbar_only = frame_state(handle, |state| {
        let mut probe = state.spec.clone();
        probe.toolbar = spec.toolbar.clone();
        // The shell draws the tab bar: the frame has nothing of it to rebuild.
        probe.tab_bar = spec.tab_bar;
        probe == spec
    })
    .unwrap_or(false);
    if toolbar_only
        && !chrome_changed
        && content_matches_spec_screen(content, &spec)
        && let Some((frame, mut layout, old_capsule)) =
            frame_state(handle, |state| (state.frame, state.layout, state.capsule))
        && is_window_handle_valid(frame)
    {
        paint_frame_window(hwnd_from_handle(frame), &spec, &mut layout);
        let capsule = sync_capsule_overlay(content, &spec, old_capsule);
        if let Some(frames) = DEVICE_FRAMES.get()
            && let Ok(mut frames) = frames.lock()
            && let Some(state) = frames.get_mut(&handle)
        {
            state.spec = spec;
            state.logical_spec = logical_spec;
            state.layout = layout;
            state.capsule = capsule;
        }
        if capsule != 0 {
            reposition_capsule(content);
        }
        repaint_hinge(content);
        info_sheet::restyle_info_sheets();
        return;
    }
    let first = frame_state(handle, |_| ()).is_none();
    // A different device: rebuild the shell window, but keep the originally
    // saved style so repeated device switches don't save the borderless
    // style as the restore target.
    let saved_style = match frame_state(handle, |state| {
        (
            state.saved_style,
            state.frame,
            state.capsule,
            state.cutout,
            state.hinge,
            state.corner_mask,
            state.status_bar,
        )
    }) {
        Some((
            saved,
            old_frame,
            old_capsule,
            old_cutout,
            old_hinge,
            old_corner_mask,
            old_status_bar,
        )) => {
            // Destroy only the old bezel window; keep the registry entry so the
            // window stays "framed" across the rebuild and the shell never
            // briefly un-suppresses its caption (the entry is overwritten with
            // the new frame below). A sync racing the stale frame handle is
            // guarded by `is_window_handle_valid`.
            info_sheet::dismiss_info_sheet_for_content(handle);
            unsafe {
                let _ = WindowsAndMessaging::DestroyWindow(hwnd_from_handle(old_frame));
            }
            destroy_capsule(old_capsule);
            destroy_cutout(old_cutout);
            destroy_hinge(old_hinge);
            destroy_corner_mask(old_corner_mask);
            destroy_status_bar(old_status_bar);
            saved
        }
        None => unsafe {
            WindowsAndMessaging::GetWindowLongPtrW(content, WindowsAndMessaging::GWL_STYLE)
        },
    };

    // Borderless screen window. WS_SYSMENU and WS_MINIMIZEBOX stay so
    // Alt+F4 and the taskbar minimize/close actions keep working without a
    // visible caption.
    let kept = saved_style as u32
        & (WindowsAndMessaging::WS_VISIBLE.0
            | WindowsAndMessaging::WS_CLIPCHILDREN.0
            | WindowsAndMessaging::WS_CLIPSIBLINGS.0);
    let borderless = kept
        | WindowsAndMessaging::WS_POPUP.0
        | WindowsAndMessaging::WS_SYSMENU.0
        | WindowsAndMessaging::WS_MINIMIZEBOX.0;
    unsafe {
        WindowsAndMessaging::SetWindowLongPtrW(
            content,
            WindowsAndMessaging::GWL_STYLE,
            borderless as isize,
        );
        // The menu bar cannot live on the device screen. Higher host layers
        // own any alternate menu presentation for simulator chrome.
        let menu = WindowsAndMessaging::GetMenu(content);
        if !menu.is_invalid() {
            let _ = WindowsAndMessaging::SetMenu(content, None);
            let _ = WindowsAndMessaging::DestroyMenu(menu);
        }
        // The window region below replaces DWM rounding (a region disables
        // it anyway); state it explicitly.
        let preference = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            content,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&preference as *const _) as *const c_void,
            std::mem::size_of_val(&preference) as u32,
        );
    }

    // Keep the assembly on screen: the shell extends past the content by
    // the content offset (shadow + toolbar + bezel).
    let layout = compute_layout(&spec, chrome_scale);
    let mut rect = RECT::default();
    unsafe {
        let _ = WindowsAndMessaging::GetWindowRect(content, &mut rect);
    }
    let work = suggested
        .and_then(monitor_work_area_for_rect)
        .unwrap_or_else(|| monitor_work_area(content));
    let target = suggested.unwrap_or(rect);
    let min_x = work.left + layout.content_offset.0;
    let min_y = work.top + layout.content_offset.1;
    let x = target.left.clamp(
        min_x,
        (work.right - layout.width + layout.content_offset.0).max(min_x),
    );
    let y = target.top.clamp(
        min_y,
        (work.bottom - layout.height + layout.content_offset.1).max(min_y),
    );
    // A maximized desktop window ignores a smaller SetWindowPos, and
    // SW_SHOWNORMAL restores the last 1440-class rectangle — leaving the
    // toolbar on the new device while the page stays expanded.
    // Hold the re-entry flag: WM_WINDOWPOSCHANGED sync still sees the
    // previous spec in DEVICE_FRAMES and would snap the window back.
    ENFORCING_SPEC_SIZE.with(|flag| flag.set(true));
    size_content_window_to_spec(content, &spec, Some((x, y)));
    ENFORCING_SPEC_SIZE.with(|flag| flag.set(false));
    // Composition-hosted webviews clip their own corners, but the host window
    // also paints native shell chrome (notably the phone tab bar). Keep the
    // whole host clipped to the simulated screen or that chrome leaks through
    // the device's rounded outer corners. Composition wedges still smooth the
    // WebView edge inside this authoritative window cut.
    let composition_corners =
        lingxia_webview::platform::windows::webview_composition_hosting_enabled();

    let Some((frame, layout)) = create_frame_window(content, &spec, layout) else {
        return;
    };
    let capsule = create_capsule_window(content, &spec, fit).unwrap_or(0);
    let cutout = create_cutout_window(content, &spec).unwrap_or(0);
    let hinge = create_hinge_window(content, &spec).unwrap_or(0);
    let corner_mask = if composition_corners {
        0
    } else {
        create_corner_mask(content, &spec)
    };
    let status_bar = create_status_bar(content, &spec, fit);
    let frames = DEVICE_FRAMES.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut frames) = frames.lock() {
        frames.insert(
            handle,
            DeviceFrameState {
                frame: hwnd_handle(frame),
                capsule,
                capsule_colors: None,
                cutout,
                hinge,
                corner_mask,
                status_bar,
                spec,
                logical_spec,
                fit_scale: fit,
                layout,
                saved_style,
            },
        );
    }
    // Tick the status-bar clock while the frame is up.
    if status_bar != 0 {
        unsafe {
            let _ = WindowsAndMessaging::SetTimer(
                Some(content),
                CLOCK_TIMER_ID,
                CLOCK_TIMER_INTERVAL_MS,
                None,
            );
        }
    }
    // A device switch or rotation changed the screen size; keep the content
    // window visible/active before revealing the companion frame. Otherwise the
    // layered frame can appear first, leaving a transparent phone shell until
    // the user clicks the taskbar icon and Windows activates the content window.
    if comes_forward() {
        foreground_framed_content_window(content);
    }
    // The new bezel is placed even where the screen has not moved.
    clear_last_sync_rect(handle);
    if sync_host_layout {
        request_host_window_layout(content);
    }
    sync_device_frame_for_content(content);
    // The host layout pass resizes the WebView2 surface asynchronously, and a
    // freshly-activated screen can re-composite it above the capsule; re-pin it
    // once that work lands (same-thread FIFO).
    post_to_window_thread(
        handle,
        Box::new(move || reposition_status_bar(hwnd_from_handle(handle))),
    );
    post_to_window_thread(
        handle,
        Box::new(move || reposition_cutout(hwnd_from_handle(handle))),
    );
    post_to_window_thread(
        handle,
        Box::new(move || reposition_hinge(hwnd_from_handle(handle))),
    );
    post_to_window_thread(
        handle,
        Box::new(move || reposition_corner_mask(hwnd_from_handle(handle))),
    );
    post_to_window_thread(
        handle,
        Box::new(move || reposition_capsule(hwnd_from_handle(handle))),
    );
    schedule_frame_resync(handle, first);
}

/// Removes the device frame from `content` (on its UI thread) and restores
/// the standard window: original styles and DWM rounded corners.
fn clear_device_frame(content: HWND) {
    let handle = hwnd_handle(content);
    let removed = DEVICE_FRAMES
        .get()
        .and_then(|frames| frames.lock().ok())
        .and_then(|mut frames| frames.remove(&handle));
    let Some(state) = removed else {
        return;
    };
    info_sheet::dismiss_info_sheet_for_content(handle);
    clear_last_sync_rect(handle);
    unsafe {
        let _ = WindowsAndMessaging::KillTimer(Some(content), CLOCK_TIMER_ID);
        let _ = WindowsAndMessaging::DestroyWindow(hwnd_from_handle(state.frame));
    }
    destroy_capsule(state.capsule);
    destroy_cutout(state.cutout);
    destroy_hinge(state.hinge);
    destroy_corner_mask(state.corner_mask);
    destroy_status_bar(state.status_bar);
    unsafe {
        let _ = SetWindowRgn(content, None, true);
        WindowsAndMessaging::SetWindowLongPtrW(
            content,
            WindowsAndMessaging::GWL_STYLE,
            state.saved_style,
        );
        let _ = WindowsAndMessaging::SetWindowPos(
            content,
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
        );
    }
    apply_round_corner_preference(content);
    request_host_window_layout(content);
}

/// Drops the registry entry of a content window that is going away and
/// destroys its shell window.
fn forget_device_frame(content: HWND) {
    remove_frame_window(hwnd_handle(content));
}

fn remove_frame_window(content: isize) {
    let removed = DEVICE_FRAMES
        .get()
        .and_then(|frames| frames.lock().ok())
        .and_then(|mut frames| frames.remove(&content));
    if let Some(state) = removed {
        info_sheet::dismiss_info_sheet_for_content(content);
        clear_last_sync_rect(content);
        unsafe {
            let _ = WindowsAndMessaging::DestroyWindow(hwnd_from_handle(state.frame));
        }
        destroy_capsule(state.capsule);
        destroy_cutout(state.cutout);
        destroy_hinge(state.hinge);
        destroy_corner_mask(state.corner_mask);
        destroy_status_bar(state.status_bar);
    }
}

/// Glues the shell window to the content window: hidden while the content
/// is minimized or hidden, otherwise offset around it and kept directly
/// below it in z-order. Runs on every content geometry change (see
/// `handle_window_geometry_change`) and after shell-initiated moves.
fn sync_device_frame_for_content(content: HWND) {
    let handle = hwnd_handle(content);
    let Some((frame, offset)) =
        frame_state(handle, |state| (state.frame, state.layout.content_offset))
    else {
        return;
    };
    if !is_window_handle_valid(frame) {
        return;
    }
    let frame = hwnd_from_handle(frame);
    let visible = unsafe {
        WindowsAndMessaging::IsWindowVisible(content).as_bool()
            && !WindowsAndMessaging::IsIconic(content).as_bool()
    };
    if !visible {
        hide_device_frame_chrome(content);
        return;
    }
    // Something (SW_SHOWNORMAL restore-rect, a persisted shell frame, a
    // maximize) can stretch the content window after a successful apply.
    // The bezel bitmap is spec-sized; if we only glue it to a 1440-class
    // window the selector still says "iPhone 15 Pro" while the page stays
    // Expanded. Snap back before gluing.
    if !ENFORCING_SPEC_SIZE.with(Cell::get)
        && let Some(spec) = frame_state(handle, |state| state.spec.clone())
        && !content_matches_spec_screen(content, &spec)
    {
        ENFORCING_SPEC_SIZE.with(|flag| flag.set(true));
        size_content_window_to_spec(content, &spec, None);
        ENFORCING_SPEC_SIZE.with(|flag| flag.set(false));
    }
    let mut content_rect = RECT::default();
    unsafe {
        let _ = WindowsAndMessaging::GetWindowRect(content, &mut content_rect);
    }
    // A page switch / z-order change fires this with the window in the same
    // place. The frame + overlays are already pinned there, so re-running
    // their SetWindowPos only makes them flicker — skip the no-op.
    if last_sync_rect(handle).is_some_and(|last| rects_equal(&last, &content_rect)) {
        return;
    }
    unsafe {
        // hWndInsertAfter = content: the shell sits directly below the
        // screen window. The layered bitmap never resizes, so only move.
        let _ = WindowsAndMessaging::SetWindowPos(
            frame,
            Some(content),
            content_rect.left - offset.0,
            content_rect.top - offset.1,
            0,
            0,
            WindowsAndMessaging::SWP_NOSIZE
                | WindowsAndMessaging::SWP_NOACTIVATE
                | WindowsAndMessaging::SWP_SHOWWINDOW,
        );
    }
    // Overlay z-order (back to front): the opaque status bar sits behind, then
    // the cutout + corner mask, then the capsule on top (it's interactive and
    // may sit slightly over the status bar's lower edge). Re-pinning in this
    // order keeps the capsule from being clipped by the status bar.
    reposition_status_bar(content);
    reposition_cutout(content);
    reposition_hinge(content);
    reposition_corner_mask(content);
    reposition_capsule(content);
    info_sheet::reposition_info_sheet(content);
    set_last_sync_rect(handle, content_rect);
}

/// Raises `content`'s visible overlays above its other popups without moving them, back to
/// front as [`sync_device_frame_for_content`] stacks them.
pub(super) fn raise_frame_overlays(content: isize) {
    let Some(overlays) = frame_state(content, |state| {
        [
            state.status_bar,
            state.cutout,
            state.hinge,
            state.corner_mask,
            state.capsule,
        ]
    }) else {
        return;
    };
    for overlay in overlays {
        if overlay == 0 || !is_window_handle_valid(overlay) {
            continue;
        }
        let overlay = hwnd_from_handle(overlay);
        if !unsafe { WindowsAndMessaging::IsWindowVisible(overlay).as_bool() } {
            continue;
        }
        unsafe {
            let _ = WindowsAndMessaging::SetWindowPos(
                overlay,
                Some(WindowsAndMessaging::HWND_TOP),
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

/// Restacks only the frame window directly below `content`. A z-order-only
/// raise of the content does not change its cached rectangle, but the frame
/// must still follow it or the desktop shows through the rounded window region.
/// Avoid moving the companion overlays here; doing so on every page switch
/// causes the visible jitter that the geometry cache prevents.
fn restack_frame_below_content(content: HWND) {
    let Some(frame) = frame_state(hwnd_handle(content), |state| state.frame) else {
        return;
    };
    if !is_window_handle_valid(frame) {
        return;
    }
    // A hidden content window still receives z-order-only SetWindowPos calls
    // (presentation restacks parked page parents while converging a group).
    // Its bezel is hidden with it; SWP_SHOWWINDOW here would flash the black
    // frame at the parked window's stale position until the next full sync.
    let content_shown = unsafe {
        WindowsAndMessaging::IsWindowVisible(content).as_bool()
            && !WindowsAndMessaging::IsIconic(content).as_bool()
    };
    if !content_shown {
        return;
    }
    unsafe {
        let _ = WindowsAndMessaging::SetWindowPos(
            hwnd_from_handle(frame),
            Some(content),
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

fn install_device_frame_subclass(hwnd: HWND) {
    let states = WINDOW_STATES.get_or_init(|| Mutex::new(HashMap::new()));
    if states
        .lock()
        .map(|states| states.contains_key(&hwnd_handle(hwnd)))
        .unwrap_or(true)
    {
        return;
    }
    let original = unsafe {
        WindowsAndMessaging::SetWindowLongPtrW(
            hwnd,
            WindowsAndMessaging::GWLP_WNDPROC,
            device_frame_host_proc as *const () as usize as isize,
        )
    };
    if original == 0 {
        log::warn!("failed to subclass device-frame host window {hwnd:?}");
        return;
    }
    if let Ok(mut states) = states.lock() {
        states.insert(
            hwnd_handle(hwnd),
            DeviceFrameWindowState {
                original_proc: original,
            },
        );
    }
}

unsafe extern "system" fn device_frame_host_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let original = device_frame_window_state(hwnd).map(|state| state.original_proc);
    if msg == WindowsAndMessaging::WM_DPICHANGED
        && !unsafe { WindowsAndMessaging::IsIconic(hwnd) }.as_bool()
        && let Some(spec) = frame_state(hwnd_handle(hwnd), |state| state.logical_spec.clone())
    {
        let suggested = unsafe { (lparam.0 as *const RECT).as_ref().copied() };
        apply_device_frame_on_dpi_change(hwnd, spec, suggested);
        request_host_window_layout(hwnd);
        return LRESULT(0);
    }
    if msg == WindowsAndMessaging::WM_WINDOWPOSCHANGED {
        let pos = lparam.0 as *const WindowsAndMessaging::WINDOWPOS;
        if !pos.is_null() {
            let flags = unsafe { (*pos).flags };
            let sized = !flags.contains(WindowsAndMessaging::SWP_NOSIZE)
                || flags.contains(WindowsAndMessaging::SWP_FRAMECHANGED);
            let moved = !flags.contains(WindowsAndMessaging::SWP_NOMOVE);
            let z_order_only =
                !sized && !moved && !flags.contains(WindowsAndMessaging::SWP_NOZORDER);
            // A page switch can hide then re-show the content window (e.g. when
            // a tab brings up a page hosting native component overlays). The
            // glued bezel must track that visibility, or it stays hidden after
            // the screen comes back.
            let shown_or_hidden = flags.contains(WindowsAndMessaging::SWP_SHOWWINDOW)
                || flags.contains(WindowsAndMessaging::SWP_HIDEWINDOW);
            if z_order_only {
                restack_frame_below_content(hwnd);
            } else if sized || moved || shown_or_hidden {
                sync_device_frame_for_content(hwnd);
            }
        }
    } else if msg == WindowsAndMessaging::WM_SIZE
        && wparam.0 == WindowsAndMessaging::SIZE_MINIMIZED as usize
    {
        hide_device_frame_chrome(hwnd);
    } else if msg == WindowsAndMessaging::WM_SHOWWINDOW {
        // `ShowWindow` reports visibility changes through `WM_SHOWWINDOW`, not
        // always `WM_WINDOWPOSCHANGED`; re-glue (or hide) the bezel to match.
        let result = original
            .map(|original| unsafe { call_original(original, hwnd, msg, wparam, lparam) })
            .unwrap_or_else(|| unsafe {
                WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam)
            });
        sync_device_frame_for_content(hwnd);
        return result;
    } else if msg == WindowsAndMessaging::WM_ACTIVATE {
        // Re-pin the companion windows when the content returns to the
        // foreground; deactivation alone should not hide them because Windows
        // may briefly report inactive during startup or no-activate sheet
        // interactions.
        if (wparam.0 & 0xffff) != 0 {
            // On return, re-pin everything — *including* the bezel frame, which
            // is z-glued directly below the content window (not topmost) and so
            // gets stranded behind whatever was in front while we were in the
            // background. Reactivation doesn't move the window, so the rect cache
            // would short-circuit the sync; clear it to force a full re-pin
            // (frame SetWindowPos + every overlay), otherwise the device-frame
            // toolbar stays hidden until the next move/resize.
            clear_last_sync_rect(hwnd_handle(hwnd));
            sync_device_frame_for_content(hwnd);
        }
    } else if msg == WindowsAndMessaging::WM_ENTERSIZEMOVE {
        unsafe {
            let _ = WindowsAndMessaging::SetTimer(
                Some(hwnd),
                SIZEMOVE_TIMER_ID,
                SIZEMOVE_TIMER_INTERVAL_MS,
                None,
            );
        }
    } else if msg == WindowsAndMessaging::WM_EXITSIZEMOVE {
        unsafe {
            let _ = WindowsAndMessaging::KillTimer(Some(hwnd), SIZEMOVE_TIMER_ID);
        }
        sync_device_frame_for_content(hwnd);
    } else if msg == WindowsAndMessaging::WM_TIMER {
        if wparam.0 == SIZEMOVE_TIMER_ID {
            sync_device_frame_for_content(hwnd);
            return LRESULT(0);
        } else if wparam.0 == CLOCK_TIMER_ID {
            repaint_status_bar(hwnd);
            return LRESULT(0);
        }
    } else if msg == WindowsAndMessaging::WM_DESTROY {
        unsafe {
            let _ = WindowsAndMessaging::KillTimer(Some(hwnd), CLOCK_TIMER_ID);
        }
        // The host's WM_DESTROY must still see the frame, or it saves the
        // device-sized window as the user's shell frame.
        let result = original
            .map(|original| unsafe { call_original(original, hwnd, msg, wparam, lparam) })
            .unwrap_or_else(|| unsafe {
                WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam)
            });
        forget_device_frame(hwnd);
        return result;
    } else if msg == WindowsAndMessaging::WM_NCDESTROY {
        forget_device_frame(hwnd);
        let result = original
            .map(|original| unsafe { call_original(original, hwnd, msg, wparam, lparam) })
            .unwrap_or_else(|| unsafe {
                WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam)
            });
        remove_device_frame_window_state(hwnd);
        return result;
    }
    original
        .map(|original| unsafe { call_original(original, hwnd, msg, wparam, lparam) })
        .unwrap_or_else(|| unsafe {
            WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam)
        })
}

fn device_frame_window_state(hwnd: HWND) -> Option<DeviceFrameWindowState> {
    WINDOW_STATES
        .get()
        .and_then(|states| states.lock().ok())
        .and_then(|states| states.get(&hwnd_handle(hwnd)).copied())
}

fn remove_device_frame_window_state(hwnd: HWND) -> Option<DeviceFrameWindowState> {
    WINDOW_STATES
        .get()
        .and_then(|states| states.lock().ok())
        .and_then(|mut states| states.remove(&hwnd_handle(hwnd)))
}

unsafe fn call_original(
    original: isize,
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let proc: WNDPROC = unsafe { std::mem::transmute(original) };
    unsafe { WindowsAndMessaging::CallWindowProcW(proc, hwnd, msg, wparam, lparam) }
}

fn request_host_window_layout(hwnd: HWND) {
    let _ = request_sdk_host_window_layout(WindowsHostWindow {
        window: hwnd_handle(hwnd),
    });
}

/// Framing a window must never be what puts it on screen. Every page's WebView
/// is created under its own parent window, and that window is left hidden once
/// the controller moves into the workspace host — revealing it here surfaces an
/// empty duplicate of the app, with its own taskbar button, that stacks over
/// the real window and swallows its clicks. Presenting is what shows a window;
/// this only raises one the user can already see (the device-switch case), and
/// `sync_device_frame_for_content` reveals the bezel once the content shows.
///
/// The check stays on Win32 state: this runs on the window thread, which
/// callers wait on while holding the host registries, so reading them here
/// would stall every WebView command behind a five-second marshal timeout.
fn foreground_framed_content_window(hwnd: HWND) {
    if unsafe { WindowsAndMessaging::IsWindowVisible(hwnd).as_bool() } {
        foreground_content_window(hwnd);
    }
}

fn restore_zoomed_content_window(hwnd: HWND) {
    if unsafe { WindowsAndMessaging::IsZoomed(hwnd).as_bool() } {
        unsafe {
            let _ = WindowsAndMessaging::ShowWindow(hwnd, WindowsAndMessaging::SW_RESTORE);
        }
    }
}

/// Un-maximize, set the content HWND to the spec screen, and pin
/// `WINDOWPLACEMENT.rcNormalPosition` so a later SW_SHOWNORMAL / restore
/// cannot revive the previous desktop rectangle.
fn size_content_window_to_spec(
    content: HWND,
    spec: &WindowsDeviceFrame,
    origin: Option<(i32, i32)>,
) {
    restore_zoomed_content_window(content);
    let mut flags = WindowsAndMessaging::SWP_NOZORDER
        | WindowsAndMessaging::SWP_NOACTIVATE
        | WindowsAndMessaging::SWP_NOCOPYBITS
        | WindowsAndMessaging::SWP_FRAMECHANGED;
    let (x, y) = match origin {
        Some(origin) => origin,
        None => {
            flags |= WindowsAndMessaging::SWP_NOMOVE;
            (0, 0)
        }
    };
    unsafe {
        let _ = WindowsAndMessaging::SetWindowPos(
            content,
            None,
            x,
            y,
            spec.screen_width,
            spec.screen_height,
            flags,
        );
    }
    pin_content_window_restore_rect(content, spec);
    apply_content_screen_region(content, spec);
}

fn pin_content_window_restore_rect(hwnd: HWND, spec: &WindowsDeviceFrame) {
    let mut placement = WindowsAndMessaging::WINDOWPLACEMENT {
        length: std::mem::size_of::<WindowsAndMessaging::WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    let mut rect = RECT::default();
    unsafe {
        if WindowsAndMessaging::GetWindowPlacement(hwnd, &mut placement).is_err() {
            return;
        }
        if WindowsAndMessaging::GetWindowRect(hwnd, &mut rect).is_err() {
            return;
        }
        placement.rcNormalPosition = RECT {
            left: rect.left,
            top: rect.top,
            right: rect.left + spec.screen_width,
            bottom: rect.top + spec.screen_height,
        };
        // A leftover SW_SHOWMAXIMIZED would ignore the new restore rect and
        // grow the screen back to the monitor. Apply the spec as the normal
        // rectangle instead.
        placement.showCmd = WindowsAndMessaging::SW_SHOWNORMAL.0 as u32;
        let _ = WindowsAndMessaging::SetWindowPlacement(hwnd, &placement);
    }
}

fn content_window_size(hwnd: HWND) -> Option<(i32, i32)> {
    let mut rect = RECT::default();
    unsafe {
        WindowsAndMessaging::GetWindowRect(hwnd, &mut rect).ok()?;
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    (width > 0 && height > 0).then_some((width, height))
}

fn content_matches_spec_screen(hwnd: HWND, spec: &WindowsDeviceFrame) -> bool {
    content_window_size(hwnd)
        .is_some_and(|(width, height)| width == spec.screen_width && height == spec.screen_height)
}

fn device_frame_needs_rebuild(content: HWND, spec: &WindowsDeviceFrame) -> bool {
    if spec_and_window_require_rebuild(
        frame_state(hwnd_handle(content), |state| state.spec.clone()).as_ref(),
        spec,
        content_window_size(content),
    ) {
        return true;
    }
    // `adopt_capsule_toolbar` copies capsule fields onto the live spec before
    // this runs, so spec equality alone would skip overlay create/destroy.
    !frame_state(hwnd_handle(content), |state| {
        capsule_handle_matches_spec(state)
    })
    .unwrap_or(true)
}

fn spec_and_window_require_rebuild(
    current: Option<&WindowsDeviceFrame>,
    next: &WindowsDeviceFrame,
    window: Option<(i32, i32)>,
) -> bool {
    let Some(current) = current else {
        return true;
    };
    if current.screen_width != next.screen_width || current.screen_height != next.screen_height {
        return true;
    }
    if window != Some((next.screen_width, next.screen_height)) {
        return true;
    }
    current != next
}

pub(super) fn framed_content_windows() -> Vec<isize> {
    DEVICE_FRAMES
        .get()
        .and_then(|frames| frames.lock().ok())
        .map(|frames| {
            let mut handles: Vec<isize> = frames
                .keys()
                .copied()
                .filter(|handle| is_window_handle_valid(*handle))
                .collect();
            handles.sort_by_key(|handle| {
                let hwnd = hwnd_from_handle(*handle);
                let visible = unsafe { WindowsAndMessaging::IsWindowVisible(hwnd).as_bool() };
                let iconic = unsafe { WindowsAndMessaging::IsIconic(hwnd).as_bool() };
                if visible && !iconic { 0 } else { 1 }
            });
            handles
        })
        .unwrap_or_default()
}

fn foreground_content_window(hwnd: HWND) {
    clear_last_sync_rect(hwnd_handle(hwnd));
    let iconic = unsafe { WindowsAndMessaging::IsIconic(hwnd).as_bool() };
    let visible = unsafe { WindowsAndMessaging::IsWindowVisible(hwnd).as_bool() };
    unsafe {
        // SW_SHOWNORMAL restores the last "normal" rectangle. After a
        // programmatic shrink (desktop → phone) that is the previous desktop
        // size, so it would undo the device switch. Only restore when the
        // window is actually minimized.
        if iconic {
            let _ = WindowsAndMessaging::ShowWindow(hwnd, WindowsAndMessaging::SW_RESTORE);
        } else if !visible {
            let _ = WindowsAndMessaging::ShowWindow(hwnd, WindowsAndMessaging::SW_SHOWNA);
        }
        let _ = WindowsAndMessaging::BringWindowToTop(hwnd);
        let _ = WindowsAndMessaging::SetForegroundWindow(hwnd);
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(hwnd));
    }
}

/// `first` is the launch's own frame, any other a device switch.
fn schedule_frame_resync(handle: isize, first: bool) {
    let _ = std::thread::Builder::new()
        .name("lingxia-device-frame-sync".to_string())
        .spawn(move || {
            for delay_ms in [80_u64, 220] {
                std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                let _ = post_to_window_thread(
                    handle,
                    Box::new(move || {
                        let hwnd = hwnd_from_handle(handle);
                        if !is_window_handle_valid(handle) {
                            return;
                        }
                        let forward = if first {
                            launch_comes_forward()
                        } else {
                            comes_forward()
                        };
                        if forward {
                            foreground_framed_content_window(hwnd);
                        }
                        request_host_window_layout(hwnd);
                        sync_device_frame_for_content(hwnd);
                    }),
                );
            }
        });
}

fn apply_round_corner_preference(hwnd: HWND) {
    let preference = DWMWCP_ROUND;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&preference as *const _) as *const c_void,
            std::mem::size_of_val(&preference) as u32,
        );
    }
}

fn apply_content_screen_region(content: HWND, spec: &WindowsDeviceFrame) {
    let radius = screen_corner_radius(spec);
    if radius <= 0 {
        unsafe {
            let _ = SetWindowRgn(content, None, true);
        }
        return;
    }
    // Build the corner spans from the same circular-arc coverage the frame
    // outline, status-bar clip and webview corner rings rasterize with
    // (keep a pixel while its center's coverage is >= 0.5, i.e. distance to
    // the corner center <= radius). `CreateRoundRectRgn`'s elliptical
    // corners diverge from that arc by up to a pixel, exposing jagged
    // content specks between the inner and outer hairlines.
    let (width, height) = (spec.screen_width, spec.screen_height);
    let radius_f = radius as f32;
    unsafe {
        let region = CreateRectRgn(0, radius, width, height - radius);
        for y in (0..radius).chain(height - radius..height) {
            let py = y as f32 + 0.5;
            let dy = if y < radius {
                radius_f - py
            } else {
                py - (height as f32 - radius_f)
            };
            let dx = (radius_f * radius_f - dy * dy).max(0.0).sqrt();
            let left = (radius_f - dx - 0.5).ceil().max(0.0) as i32;
            let right = width - left;
            if right <= left {
                continue;
            }
            let row = CreateRectRgn(left, y, right, y + 1);
            CombineRgn(Some(region), Some(region), Some(row), RGN_OR);
            let _ = DeleteObject(HGDIOBJ(row.0));
        }
        let applied = SetWindowRgn(content, Some(region), true);
        if applied == 0 {
            let _ = DeleteObject(HGDIOBJ(region.0));
        }
    }
}

fn hwnd_handle(hwnd: HWND) -> isize {
    hwnd.0 as isize
}

fn hwnd_from_handle(handle: isize) -> HWND {
    HWND(handle as *mut c_void)
}

fn is_window_handle_valid(handle: isize) -> bool {
    unsafe { WindowsAndMessaging::IsWindow(Some(hwnd_from_handle(handle))).as_bool() }
}

fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phone_frame() -> WindowsDeviceFrame {
        WindowsDeviceFrame {
            screen_width: 393,
            screen_height: 852,
            bezel_width: 10,
            outer_corner_radius: 58,
            screen_corner_radius: 54,
            cutout: None,
            hinge: None,
            status_bar: None,
            tab_bar: None,
            bezel_color: 0x141414,
            screen_corner_color: 0x141414,
            toolbar: None,
            touch: true,
        }
    }

    #[test]
    fn content_region_uses_full_screen_radius() {
        assert_eq!(screen_corner_radius(&phone_frame()), 54);
    }

    #[test]
    fn outer_radius_expands_with_visual_bezel() {
        assert_eq!(outer_corner_radius(&phone_frame()), 64);
    }

    #[test]
    fn matching_spec_and_window_skips_rebuild() {
        let spec = phone_frame();
        assert!(!spec_and_window_require_rebuild(
            Some(&spec),
            &spec,
            Some((spec.screen_width, spec.screen_height)),
        ));
    }

    #[test]
    fn stretched_window_rebuilds_even_when_spec_matches() {
        let spec = phone_frame();
        assert!(spec_and_window_require_rebuild(
            Some(&spec),
            &spec,
            Some((1440, 900)),
        ));
    }

    #[test]
    fn switching_screen_size_rebuilds() {
        let current = phone_frame();
        let mut next = phone_frame();
        next.screen_width = 1440;
        next.screen_height = 900;
        assert!(spec_and_window_require_rebuild(
            Some(&current),
            &next,
            Some((1440, 900)),
        ));
    }

    #[test]
    fn missing_current_spec_rebuilds() {
        let spec = phone_frame();
        assert!(spec_and_window_require_rebuild(
            None,
            &spec,
            Some((spec.screen_width, spec.screen_height)),
        ));
    }

    #[test]
    fn unknown_window_size_rebuilds() {
        let spec = phone_frame();
        assert!(spec_and_window_require_rebuild(Some(&spec), &spec, None));
    }
}

#[cfg(test)]
mod scale_tests {
    use super::{
        FRAME_SHADOW_MARGIN, RECT, TOOLBAR_GAP, TOOLBAR_HEIGHT, WindowsDeviceFrame,
        WindowsDeviceFrameToolbar, compute_layout, fit_scale, fit_scale_in, scale_spec,
    };
    use crate::device_frame::{WindowsDeviceFrameTabBar, WindowsDeviceFrameTabCapsule};

    fn pro_max_with_toolbar() -> WindowsDeviceFrame {
        WindowsDeviceFrame {
            screen_width: 430,
            screen_height: 932,
            bezel_width: 4,
            outer_corner_radius: 60,
            screen_corner_radius: 56,
            cutout: None,
            hinge: None,
            status_bar: None,
            tab_bar: None,
            bezel_color: 0,
            screen_corner_color: 0,
            toolbar: Some(WindowsDeviceFrameToolbar {
                selector_label: "iPhone 15 Pro Max".to_string(),
                selector_items: Vec::new(),
                posture_items: Vec::new(),
                action_command: None,
                rotate_command: None,
                appearance_command: None,
                appearance_dark: false,
                capsule_items: Vec::new(),
                capsule_close_command: None,
                window_dots: true,
            }),
            touch: true,
        }
    }

    #[test]
    fn toolbar_and_shadow_follow_the_monitor_scale() {
        let mut frame = pro_max_with_toolbar();
        let standard = compute_layout(&frame, 1.0);
        assert_eq!(
            standard.toolbar.bottom - standard.toolbar.top,
            TOOLBAR_HEIGHT
        );
        assert_eq!(
            standard.bezel.top,
            FRAME_SHADOW_MARGIN + TOOLBAR_HEIGHT + TOOLBAR_GAP
        );

        // The bezel block fits at 2.0 while the chrome stays at 225%.
        scale_spec(&mut frame, 2.0);
        let layout = compute_layout(&frame, 2.25);
        assert_eq!(layout.toolbar.bottom - layout.toolbar.top, 72);
        assert_eq!(layout.bezel.top, 54 + 72 + 27);
        assert_eq!(layout.close_rect.right - layout.close_rect.left, 27);
        assert_eq!(
            layout.bezel.right - layout.bezel.left,
            frame.screen_width + 2 * frame.bezel_width
        );
    }

    #[test]
    fn the_tab_bar_follows_the_screen_and_its_capsule_stays_in_points() {
        let capsule = WindowsDeviceFrameTabCapsule {
            bottom_gap: 21,
            top_margin: 0,
            text_percent: 100,
        };
        let mut frame = pro_max_with_toolbar();
        frame.tab_bar = Some(WindowsDeviceFrameTabBar {
            height: 64,
            growth: 21,
            capsule,
        });
        scale_spec(&mut frame, 1.5);
        let bar = frame.tab_bar.unwrap();
        assert_eq!((bar.height, bar.growth), (96, 32));
        assert_eq!(bar.capsule, capsule);
    }

    #[test]
    fn fit_leaves_room_for_the_scaled_toolbar_and_shadow() {
        // 225% monitor too short for a full-size Pro Max plus its toolbar.
        let work = RECT {
            left: 0,
            top: 0,
            right: 3840,
            bottom: 2088,
        };
        let mut frame = pro_max_with_toolbar();
        let fit = fit_scale_in(work, &frame, 2.25);
        assert!(fit < 2.25, "{fit}");
        scale_spec(&mut frame, fit);
        let layout = compute_layout(&frame, 2.25);
        assert!(layout.height <= work.bottom - work.top, "{}", layout.height);
        assert!(layout.width <= work.right - work.left, "{}", layout.width);
    }

    #[test]
    fn high_dpi_enlarges_phone() {
        let scale = fit_scale(2.25, (440.0, 942.0), (3792.0, 2260.0));
        assert_eq!(scale, 2.25);
    }

    #[test]
    fn frame_geometry_uses_the_same_scale_as_the_page() {
        for scale in [0.75, 1.0, 1.5, 2.0851063829787235, 2.25] {
            let mut frame = WindowsDeviceFrame {
                screen_width: 430,
                screen_height: 932,
                bezel_width: 4,
                outer_corner_radius: 60,
                screen_corner_radius: 56,
                cutout: None,
                hinge: None,
                status_bar: None,
                tab_bar: None,
                bezel_color: 0,
                screen_corner_color: 0,
                toolbar: None,
                touch: true,
            };
            scale_spec(&mut frame, scale);
            assert_eq!((frame.screen_width as f64 / scale).ceil(), 430.0);
            assert_eq!((frame.screen_height as f64 / scale).ceil(), 932.0);
            assert_eq!(frame.bezel_width, (4.0 * scale).round() as i32);
            assert_eq!(frame.screen_corner_radius, (56.0 * scale).round() as i32);
        }
    }

    #[test]
    fn small_work_area_limits_portrait_and_landscape() {
        let portrait = fit_scale(2.25, (440.0, 942.0), (1872.0, 900.0));
        assert_eq!(portrait, 900.0 / 942.0);
        let landscape = fit_scale(2.25, (942.0, 440.0), (1200.0, 900.0));
        assert_eq!(landscape, 1200.0 / 942.0);
    }

    #[test]
    fn standard_dpi_does_not_fill_a_large_monitor() {
        assert_eq!(fit_scale(1.0, (440.0, 942.0), (3792.0, 2260.0)), 1.0);
    }
}
