//! Caption overlay for `chrome: 'full'` page windows, and for a host under a cover.
//!
//! The page WebView fills the client (edge-to-edge), so host-painted caption
//! buttons would sit *under* the composition surface and its child HWND would
//! swallow every mouse event — no close box, no drag. This owned layered
//! popup sits above that surface: a 1/255-alpha drag strip plus
//! min/max/close controls, forwarding `HTCAPTION` to the host
//! so the window still moves.

use super::*;
use crate::shell::window_frame_button_rects;
use lingxia_logic::{I18nKey, i18n};
use lingxia_windows_contract::WindowsFrameButton;
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BeginPaint,
    CreateCompatibleDC, CreateDIBSection, CreateRectRgn, DIB_RGB_COLORS, DeleteDC, DeleteObject,
    EndPaint, GdiFlush, GetDC, HGDIOBJ, PAINTSTRUCT, ReleaseDC, SelectObject, SetWindowRgn,
    ValidateRect,
};
use windows::Win32::System::LibraryLoader;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{self, GW_OWNER, WNDCLASSW, WS_CHILD, WS_POPUP};
use windows::core::{PCWSTR, w};

#[derive(Clone, Copy)]
struct CaptionOverlay {
    window: isize,
    ax_minimize: isize,
    ax_maximize: isize,
    ax_close: isize,
}

/// What each caption control is called for a screen reader.
fn ax_caption_name(button: WindowsFrameButton, maximized: bool) -> I18nKey {
    match button {
        WindowsFrameButton::Minimize => I18nKey::WindowMinimize,
        WindowsFrameButton::Maximize if maximized => I18nKey::AsideRestore,
        WindowsFrameButton::Maximize => I18nKey::AsideMaximize,
        WindowsFrameButton::Close => I18nKey::CommonClose,
    }
}

fn ax_button_id(button: WindowsFrameButton) -> isize {
    match button {
        WindowsFrameButton::Minimize => 1,
        WindowsFrameButton::Maximize => 2,
        WindowsFrameButton::Close => 3,
    }
}

fn ax_button_kind(id: isize) -> Option<WindowsFrameButton> {
    match id {
        1 => Some(WindowsFrameButton::Minimize),
        2 => Some(WindowsFrameButton::Maximize),
        3 => Some(WindowsFrameButton::Close),
        _ => None,
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

static AX_BUTTON_PREV: AtomicIsize = AtomicIsize::new(0);
const BM_CLICK: u32 = 0x00F5;

#[derive(Clone, Copy, Default)]
struct OverlayInteraction {
    hover: Option<WindowsFrameButton>,
    pressed: Option<WindowsFrameButton>,
}

static OVERLAYS: OnceLock<Mutex<HashMap<isize, CaptionOverlay>>> = OnceLock::new();
static INTERACTIONS: OnceLock<Mutex<HashMap<isize, OverlayInteraction>>> = OnceLock::new();

/// The caption overlay of `host`, if it has one.
pub(super) fn overlay_window(host: HWND) -> Option<isize> {
    OVERLAYS
        .get()
        .and_then(|overlays| overlays.lock().ok())
        .and_then(|overlays| {
            overlays
                .get(&hwnd_handle(host))
                .map(|overlay| overlay.window)
        })
}

pub(super) fn sync_full_chrome_caption_overlay(hwnd: HWND) {
    let served = is_full_chrome_window(hwnd) || cover::wants_caption(hwnd);
    if !served || !is_window_visible(hwnd) || is_minimized(hwnd) {
        destroy_full_chrome_caption_overlay(hwnd);
        return;
    }
    let mut client = RECT::default();
    unsafe {
        if WindowsAndMessaging::GetClientRect(hwnd, &mut client).is_err() {
            destroy_full_chrome_caption_overlay(hwnd);
            return;
        }
    }
    let _scale = crate::dpi::enter_window_message(hwnd);
    let rect = caption_overlay_rect(hwnd, client);
    if rect.right <= rect.left || rect.bottom <= rect.top {
        destroy_full_chrome_caption_overlay(hwnd);
        return;
    }

    let overlay = ensure_overlay(hwnd, rect);
    if overlay == 0 {
        return;
    }
    let ax = sync_ax_buttons(hwnd, rect);
    // Positioning can synchronously reenter the owner's layout handler.
    if let Ok(mut overlays) = OVERLAYS.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        overlays.insert(
            hwnd_handle(hwnd),
            CaptionOverlay {
                window: overlay,
                ax_minimize: ax[0],
                ax_maximize: ax[1],
                ax_close: ax[2],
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
        let above = cover::control_order(hwnd);
        // Size and upload the layered bitmap before SWP_SHOWWINDOW so DWM never composites
        // an empty popup frame ahead of its controls.
        let _ = WindowsAndMessaging::SetWindowPos(
            overlay_hwnd,
            Some(above),
            origin.x,
            origin.y,
            rect.right - rect.left,
            rect.bottom - rect.top,
            WindowsAndMessaging::SWP_NOACTIVATE,
        );
        upload_overlay(overlay_hwnd);
        if !is_window_visible(overlay_hwnd) {
            let _ = WindowsAndMessaging::SetWindowPos(
                overlay_hwnd,
                Some(above),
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

pub(super) fn destroy_full_chrome_caption_overlay(hwnd: HWND) {
    let overlay = OVERLAYS
        .get()
        .and_then(|overlays| overlays.lock().ok())
        .and_then(|mut overlays| overlays.remove(&hwnd_handle(hwnd)));
    if let Some(overlay) = overlay {
        for handle in [
            overlay.window,
            overlay.ax_minimize,
            overlay.ax_maximize,
            overlay.ax_close,
        ] {
            if is_window_handle_valid(handle) {
                unsafe {
                    let _ = WindowsAndMessaging::DestroyWindow(hwnd_from_handle(handle));
                }
            }
        }
    }
    if let Some(interactions) = INTERACTIONS.get()
        && let Ok(mut interactions) = interactions.lock()
    {
        interactions.remove(&hwnd_handle(hwnd));
    }
}

/// The drag strip a page is told of. Beside a drawer the host's own caption is in sight, and
/// its buttons reach lower.
fn caption_overlay_rect(host: HWND, client: RECT) -> RECT {
    let strip = full_chrome_drag_strip_pixels(host);
    let height = overlay_height(strip, cover::leaves_caption_in_sight(host));
    RECT {
        bottom: (client.top + height).min(client.bottom),
        ..client
    }
}

fn overlay_height(strip: i32, over_caption: bool) -> i32 {
    if over_caption {
        strip.max(crate::shell::shell_top_bar_height())
    } else {
        strip
    }
}

fn overlay_class() -> PCWSTR {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(|| {
        let module = unsafe { LibraryLoader::GetModuleHandleW(None) }
            .map(|module| HINSTANCE(module.0))
            .unwrap_or_default();
        let cursor =
            unsafe { WindowsAndMessaging::LoadCursorW(None, WindowsAndMessaging::IDC_ARROW) }
                .unwrap_or_default();
        let class = WNDCLASSW {
            style: WindowsAndMessaging::CS_DBLCLKS,
            lpfnWndProc: Some(overlay_proc),
            hInstance: module,
            hCursor: cursor,
            lpszClassName: w!("LingXiaFullChromeCaption"),
            ..Default::default()
        };
        if unsafe { WindowsAndMessaging::RegisterClassW(&class) } == 0 {
            log::error!(
                "full-chrome caption overlay class registration failed: {}",
                windows::core::Error::from_thread()
            );
        }
    });
    w!("LingXiaFullChromeCaption")
}

fn ensure_overlay(host: HWND, rect: RECT) -> isize {
    if let Some(existing) = OVERLAYS
        .get()
        .and_then(|overlays| overlays.lock().ok())
        .and_then(|overlays| overlays.get(&hwnd_handle(host)).copied())
        && is_window_handle_valid(existing.window)
    {
        return existing.window;
    }

    let class = overlay_class();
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
            WS_POPUP,
            0,
            0,
            (rect.right - rect.left).max(1),
            (rect.bottom - rect.top).max(1),
            Some(host),
            None,
            instance,
            None,
        )
    };
    match overlay {
        Ok(hwnd) => {
            first_window::match_host(hwnd, host);
            hwnd_handle(hwnd)
        }
        Err(_) => 0,
    }
}

fn sync_ax_buttons(host: HWND, strip: RECT) -> [isize; 3] {
    let maximized = unsafe { WindowsAndMessaging::IsZoomed(host).as_bool() };
    let existing = OVERLAYS
        .get()
        .and_then(|overlays| overlays.lock().ok())
        .and_then(|overlays| overlays.get(&hwnd_handle(host)).copied());
    let buttons = [
        WindowsFrameButton::Minimize,
        WindowsFrameButton::Maximize,
        WindowsFrameButton::Close,
    ];
    let rects = window_frame_button_rects(strip);
    let mut handles = [0isize; 3];
    for (index, button) in buttons.into_iter().enumerate() {
        let existing_handle = existing
            .map(|overlay| match button {
                WindowsFrameButton::Minimize => overlay.ax_minimize,
                WindowsFrameButton::Maximize => overlay.ax_maximize,
                WindowsFrameButton::Close => overlay.ax_close,
            })
            .unwrap_or(0);
        let hwnd = if existing_handle != 0 && is_window_handle_valid(existing_handle) {
            hwnd_from_handle(existing_handle)
        } else {
            create_ax_button(host, button)
        };
        handles[index] = hwnd_handle(hwnd);
        if hwnd.0.is_null() {
            continue;
        }
        let (_, rect) = rects[index];
        name_ax_button(hwnd, button, maximized, i18n::t);
        unsafe {
            let _ = WindowsAndMessaging::SetWindowPos(
                hwnd,
                Some(WindowsAndMessaging::HWND_BOTTOM),
                rect.left,
                rect.top,
                (rect.right - rect.left).max(1),
                (rect.bottom - rect.top).max(1),
                WindowsAndMessaging::SWP_NOACTIVATE | WindowsAndMessaging::SWP_SHOWWINDOW,
            );
        }
    }
    handles
}

fn name_ax_button(
    hwnd: HWND,
    button: WindowsFrameButton,
    maximized: bool,
    word: impl Fn(I18nKey) -> String,
) {
    let name = wide(&word(ax_caption_name(button, maximized)));
    unsafe {
        let _ = WindowsAndMessaging::SetWindowTextW(hwnd, PCWSTR(name.as_ptr()));
    }
}

/// The app's language changed, which no layout has to follow.
pub(crate) fn rename_caption_buttons() {
    let hosts: Vec<isize> = OVERLAYS
        .get()
        .and_then(|overlays| overlays.lock().ok())
        .map(|overlays| overlays.keys().copied().collect())
        .unwrap_or_default();
    for host in hosts {
        let _ = post_to_window_thread(host, Box::new(move || name_ax_buttons(host, i18n::t)));
    }
}

fn name_ax_buttons(host: isize, word: impl Fn(I18nKey) -> String) {
    let Some(overlay) = OVERLAYS
        .get()
        .and_then(|overlays| overlays.lock().ok())
        .and_then(|overlays| overlays.get(&host).copied())
    else {
        return;
    };
    let maximized = unsafe { WindowsAndMessaging::IsZoomed(hwnd_from_handle(host)).as_bool() };
    for (handle, button) in [
        (overlay.ax_minimize, WindowsFrameButton::Minimize),
        (overlay.ax_maximize, WindowsFrameButton::Maximize),
        (overlay.ax_close, WindowsFrameButton::Close),
    ] {
        name_ax_button(hwnd_from_handle(handle), button, maximized, &word);
    }
}

fn create_ax_button(host: HWND, button: WindowsFrameButton) -> HWND {
    let instance = unsafe { LibraryLoader::GetModuleHandleW(None) }
        .ok()
        .map(|module| HINSTANCE(module.0));
    let name = wide(&i18n::t(ax_caption_name(button, false)));
    let created = unsafe {
        WindowsAndMessaging::CreateWindowExW(
            WindowsAndMessaging::WS_EX_NOACTIVATE | WindowsAndMessaging::WS_EX_TRANSPARENT,
            w!("BUTTON"),
            PCWSTR(name.as_ptr()),
            WS_CHILD,
            0,
            0,
            1,
            1,
            Some(host),
            None,
            instance,
            None,
        )
    };
    let Ok(hwnd) = created else {
        return HWND::default();
    };
    unsafe {
        WindowsAndMessaging::SetWindowLongPtrW(
            hwnd,
            WindowsAndMessaging::GWLP_USERDATA,
            ax_button_id(button),
        );
        let prev = WindowsAndMessaging::SetWindowLongPtrW(
            hwnd,
            WindowsAndMessaging::GWLP_WNDPROC,
            ax_button_proc as *const () as usize as isize,
        );
        let _ = AX_BUTTON_PREV.compare_exchange(0, prev, Ordering::Relaxed, Ordering::Relaxed);
        // For a screen reader only: beside a drawer the strip it lies in is in sight.
        let _ = SetWindowRgn(hwnd, Some(CreateRectRgn(0, 0, 0, 0)), false);
    }
    hwnd
}

unsafe extern "system" fn ax_button_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == BM_CLICK {
        let kind = unsafe {
            WindowsAndMessaging::GetWindowLongPtrW(hwnd, WindowsAndMessaging::GWLP_USERDATA)
        };
        if let Some(button) = ax_button_kind(kind) {
            let host = unsafe { WindowsAndMessaging::GetParent(hwnd) }.ok();
            if let Some(host) = host.filter(|host| !host.0.is_null()) {
                handle_frame_button(host, button);
            }
        }
        return LRESULT(0);
    }
    // The class paints a new text, a focus or a state at once, into the parent and past the empty
    // region. It answers what makes this a button, and is never asked to paint.
    match msg {
        WindowsAndMessaging::WM_ERASEBKGND => return LRESULT(1),
        WindowsAndMessaging::WM_PAINT => {
            unsafe {
                let _ = ValidateRect(Some(hwnd), None);
            }
            return LRESULT(0);
        }
        WindowsAndMessaging::WM_GETOBJECT
        | WindowsAndMessaging::WM_GETDLGCODE
        | WindowsAndMessaging::BM_GETSTATE
        | WindowsAndMessaging::WM_NCDESTROY => {}
        _ => return unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    let prev = AX_BUTTON_PREV.load(Ordering::Relaxed);
    if prev != 0 {
        let previous: WindowsAndMessaging::WNDPROC = unsafe { std::mem::transmute(prev) };
        return unsafe {
            WindowsAndMessaging::CallWindowProcW(previous, hwnd, msg, wparam, lparam)
        };
    }
    unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn overlay_host(hwnd: HWND) -> Option<HWND> {
    let owner = unsafe { WindowsAndMessaging::GetWindow(hwnd, GW_OWNER) }.ok()?;
    (!owner.0.is_null()).then_some(owner)
}

fn overlay_client(hwnd: HWND) -> RECT {
    let mut client = RECT::default();
    unsafe {
        let _ = WindowsAndMessaging::GetClientRect(hwnd, &mut client);
    }
    client
}

fn overlay_interaction(host: HWND) -> OverlayInteraction {
    INTERACTIONS
        .get()
        .and_then(|state| state.lock().ok())
        .and_then(|state| state.get(&hwnd_handle(host)).copied())
        .unwrap_or_default()
}

fn update_overlay_interaction(host: HWND, update: impl FnOnce(&mut OverlayInteraction)) {
    let state = INTERACTIONS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut state) = state.lock() {
        update(state.entry(hwnd_handle(host)).or_default());
    }
}

fn button_at(client: RECT, point: (i32, i32)) -> Option<WindowsFrameButton> {
    window_frame_button_rects(client)
        .into_iter()
        .find(|(_, rect)| {
            point.0 >= rect.left
                && point.0 < rect.right
                && point.1 >= rect.top
                && point.1 < rect.bottom
        })
        .map(|(button, _)| button)
}

unsafe extern "system" fn overlay_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let _scale = overlay_host(hwnd).map(crate::dpi::enter_window_message);
    match msg {
        WindowsAndMessaging::WM_PAINT => {
            unsafe {
                let mut ps = PAINTSTRUCT::default();
                let _ = BeginPaint(hwnd, &mut ps);
                let _ = EndPaint(hwnd, &ps);
            }
            upload_overlay(hwnd);
            LRESULT(0)
        }
        WindowsAndMessaging::WM_ERASEBKGND => LRESULT(1),
        WindowsAndMessaging::WM_NCHITTEST => {
            if let Some(host) = overlay_host(hwnd) {
                let mut point = lparam_screen_point(lparam);
                unsafe {
                    let _ = ScreenToClient(host, &mut point);
                }
                if let Some(hit) = resize_hit_test(host, (point.x, point.y)) {
                    return hit;
                }
                let on_screen = lparam_screen_point(lparam);
                let mut point = on_screen;
                unsafe {
                    let _ = ScreenToClient(hwnd, &mut point);
                }
                match button_at(overlay_client(hwnd), (point.x, point.y)) {
                    // Windows 11 opens its snap layouts over this answer only.
                    Some(WindowsFrameButton::Maximize) => {
                        return LRESULT(WindowsAndMessaging::HTMAXBUTTON as isize);
                    }
                    None if !cover::strip_moves_host(host, on_screen.x) => {
                        return LRESULT(WindowsAndMessaging::HTTRANSPARENT as isize);
                    }
                    _ => {}
                }
            }
            LRESULT(WindowsAndMessaging::HTCLIENT as isize)
        }
        WindowsAndMessaging::WM_NCMOUSEMOVE => {
            let Some(host) = overlay_host(hwnd) else {
                return LRESULT(0);
            };
            let hover = (wparam.0 == WindowsAndMessaging::HTMAXBUTTON as usize)
                .then_some(WindowsFrameButton::Maximize);
            if overlay_interaction(host).hover != hover {
                update_overlay_interaction(host, |state| state.hover = hover);
                upload_overlay(hwnd);
            }
            let mut track = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE | TME_NONCLIENT,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            unsafe {
                let _ = TrackMouseEvent(&mut track);
                // The layouts are the host's: it is the window they place.
                WindowsAndMessaging::DefWindowProcW(host, msg, wparam, lparam)
            }
        }
        WindowsAndMessaging::WM_NCLBUTTONDOWN | WindowsAndMessaging::WM_NCLBUTTONDBLCLK
            if wparam.0 == WindowsAndMessaging::HTMAXBUTTON as usize =>
        {
            if let Some(host) = overlay_host(hwnd) {
                update_overlay_interaction(host, |state| {
                    state.hover = Some(WindowsFrameButton::Maximize);
                    state.pressed = Some(WindowsFrameButton::Maximize);
                });
                upload_overlay(hwnd);
                // The release comes as a client message then, wherever the pointer is.
                unsafe {
                    let _ = SetCapture(hwnd);
                }
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_NCLBUTTONDOWN => {
            if let Some(host) = overlay_host(hwnd) {
                // Resize the owner, never the caption popup itself.
                unsafe {
                    let _ =
                        WindowsAndMessaging::SendMessageW(host, msg, Some(wparam), Some(lparam));
                }
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_MOUSEMOVE => {
            if let Some(host) = overlay_host(hwnd) {
                let point = lparam_client_point(lparam);
                let hover = button_at(overlay_client(hwnd), point);
                if overlay_interaction(host).hover != hover {
                    update_overlay_interaction(host, |state| state.hover = hover);
                    upload_overlay(hwnd);
                }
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
            LRESULT(0)
        }
        WM_MOUSELEAVE | WindowsAndMessaging::WM_NCMOUSELEAVE => {
            if let Some(host) = overlay_host(hwnd) {
                // Between maximize and its neighbours this comes after the move that set the
                // new hover.
                let from_maximize = msg == WindowsAndMessaging::WM_NCMOUSELEAVE;
                update_overlay_interaction(host, |state| {
                    let on_maximize = state.hover == Some(WindowsFrameButton::Maximize);
                    if on_maximize == from_maximize || state.pressed.is_some() {
                        state.hover = None;
                    }
                });
                upload_overlay(hwnd);
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_LBUTTONDOWN | WindowsAndMessaging::WM_LBUTTONDBLCLK => {
            if let Some(host) = overlay_host(hwnd) {
                let point = lparam_client_point(lparam);
                if let Some(button) = button_at(overlay_client(hwnd), point) {
                    update_overlay_interaction(host, |state| {
                        state.hover = Some(button);
                        state.pressed = Some(button);
                    });
                    upload_overlay(hwnd);
                    unsafe {
                        let _ = SetCapture(hwnd);
                    }
                } else if msg == WindowsAndMessaging::WM_LBUTTONDBLCLK {
                    handle_frame_button(host, WindowsFrameButton::Maximize);
                } else {
                    begin_host_caption_drag(host, hwnd, lparam);
                }
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_LBUTTONUP => {
            if let Some(host) = overlay_host(hwnd) {
                // ReleaseCapture synchronously sends WM_CAPTURECHANGED, which
                // clears the interaction state before it returns.
                let pressed = overlay_interaction(host).pressed;
                unsafe {
                    let _ = ReleaseCapture();
                }
                let point = lparam_client_point(lparam);
                update_overlay_interaction(host, |state| state.pressed = None);
                upload_overlay(hwnd);
                if let Some(button) = pressed
                    && Some(button) == button_at(overlay_client(hwnd), point)
                {
                    handle_frame_button(host, button);
                }
            }
            LRESULT(0)
        }
        WindowsAndMessaging::WM_CAPTURECHANGED | WindowsAndMessaging::WM_CANCELMODE => {
            if let Some(host) = overlay_host(hwnd) {
                update_overlay_interaction(host, |state| state.pressed = None);
                upload_overlay(hwnd);
            }
            LRESULT(0)
        }
        _ => unsafe { WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn begin_host_caption_drag(host: HWND, overlay: HWND, lparam: LPARAM) {
    let (x, y) = lparam_client_point(lparam);
    let mut screen = POINT { x, y };
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(overlay, &mut screen);
        let _ = ReleaseCapture();
        let packed = ((screen.y as u32) << 16) | (screen.x as u32 & 0xffff);
        let _ = WindowsAndMessaging::SendMessageW(
            host,
            WindowsAndMessaging::WM_NCLBUTTONDOWN,
            Some(WPARAM(WindowsAndMessaging::HTCAPTION as usize)),
            Some(LPARAM(packed as isize)),
        );
    }
}

/// The overlay's pixels, premultiplied BGRA from the top. `glyphs` is how much of each pixel
/// the glyphs take, drawn in white on black. `plate` puts the window's own ground under the
/// buttons: what a cover shows there may be a picture of any colour.
fn compose_caption(
    client: RECT,
    strip: i32,
    plate: bool,
    interaction: OverlayInteraction,
    glyphs: &[u32],
) -> Vec<u32> {
    let width = (client.right - client.left).max(0) as usize;
    let (background, icon, dark) = crate::shell::windows_shell_frame_colors();
    // Nonzero alpha keeps the otherwise transparent drag strip and buttons hit-testable; what
    // lies lower beside the buttons is the page's.
    const TOUCHABLE: u32 = 0x0100_0000;
    // The glyphs stay readable on it over black as over white.
    const PLATE_ALPHA: u32 = 204;
    let mut pixels: Vec<u32> = (0..glyphs.len())
        .map(|index| {
            if index < strip.max(0) as usize * width {
                TOUCHABLE
            } else {
                0
            }
        })
        .collect();
    for (button, rect) in window_frame_button_rects(client) {
        let hovered = interaction.hover == Some(button)
            && (interaction.pressed.is_none() || interaction.pressed == Some(button));
        let pressed = hovered && interaction.pressed == Some(button);
        let close_hover = hovered && button == WindowsFrameButton::Close;
        let (ground, ground_alpha) = match (hovered, close_hover) {
            (false, _) => (0, 1),
            (true, true) if pressed => (0xc42b2b, 255),
            (true, true) => (0xe82b2b, 255),
            (true, false) => (
                if dark { 0xffffff } else { 0 },
                if pressed { 32 } else { 18 },
            ),
        };
        let glyph = if close_hover { 0xffffff } else { icon };
        let round = plate && button == WindowsFrameButton::Minimize;
        for y in rect.top.max(0)..rect.bottom {
            for x in rect.left.max(0)..rect.right {
                let index = y as usize * width + x as usize;
                let Some(taken) = glyphs.get(index).map(|pixel| (pixel >> 8) & 0xff) else {
                    continue;
                };
                let inside = if round {
                    lower_left_coverage(rect, x, y)
                } else {
                    255
                };
                let layers = [
                    (
                        background,
                        if plate { PLATE_ALPHA * inside / 255 } else { 0 },
                    ),
                    (ground, (ground_alpha * inside / 255).max(1)),
                    (glyph, taken),
                ];
                let channel = |of: &dyn Fn(u32) -> u32| {
                    layers.iter().fold(0, |under, &(color, alpha)| {
                        (of(color) * alpha + under * (255 - alpha) + 127) / 255
                    })
                };
                pixels[index] = [16, 8, 0]
                    .into_iter()
                    .fold(channel(&|_| 255) << 24, |pixel, shift| {
                        pixel | channel(&|color| (color >> shift) & 0xff) << shift
                    });
            }
        }
    }
    pixels
}

/// How much of the pixel lies inside `rect` with its lower left corner rounded, of 255.
fn lower_left_coverage(rect: RECT, x: i32, y: i32) -> u32 {
    let radius = crate::dpi::px(8) as f32;
    let right = radius - ((x - rect.left) as f32 + 0.5);
    let up = radius - ((rect.bottom - y) as f32 - 0.5);
    if right <= 0.0 || up <= 0.0 {
        return 255;
    }
    ((radius - right.hypot(up) + 0.5).clamp(0.0, 1.0) * 255.0) as u32
}

pub(super) fn upload_overlay(hwnd: HWND) {
    let Some(host) = overlay_host(hwnd) else {
        return;
    };
    let client = overlay_client(hwnd);
    let width = (client.right - client.left).max(1);
    let height = (client.bottom - client.top).max(1);
    let interaction = overlay_interaction(host);
    let _scale = crate::dpi::enter_window_message(host);
    let strip = full_chrome_drag_strip_pixels(host);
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
        crate::shell::draw_frame_button_glyphs(
            dc,
            client,
            WindowsAndMessaging::IsZoomed(host).as_bool(),
        );
        let _ = GdiFlush();
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (width * height) as usize);
        let drawn = compose_caption(
            client,
            strip,
            cover::hides_caption(host),
            interaction,
            pixels,
        );
        pixels.copy_from_slice(&drawn);
        let size = windows::Win32::Foundation::SIZE {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_buttons_do_not_extend_below_the_page_inset() {
        let _scale = crate::dpi::enter_test_scale(1.0);
        let client = RECT {
            left: 0,
            top: 0,
            right: 480,
            bottom: 28,
        };
        assert_eq!(
            button_at(client, (460, 16)),
            Some(WindowsFrameButton::Close)
        );
        assert_eq!(button_at(client, (460, 28)), None);
        assert_eq!(button_at(client, (80, 12)), None);
    }

    /// Beside a drawer both are in sight, one over the other.
    #[test]
    fn beside_a_drawer_the_buttons_lie_on_those_of_the_window() {
        for scale in [1.0, 1.25, 1.5, 1.75] {
            let _scale = crate::dpi::enter_test_scale(scale);
            let window = RECT {
                left: 0,
                top: 0,
                right: (901.0 * scale) as i32,
                bottom: (620.0 * scale) as i32,
            };
            let strip = (28.0 * scale).round() as i32;
            let overlay = |over_caption| RECT {
                bottom: overlay_height(strip, over_caption),
                ..window
            };
            assert_eq!(
                window_frame_button_rects(overlay(true)),
                window_frame_button_rects(window),
                "at {scale}"
            );
            for (_, rect) in window_frame_button_rects(overlay(false)) {
                assert_eq!(rect.bottom, strip, "over a page at {scale}");
            }
        }
    }

    #[test]
    fn below_the_strip_only_the_buttons_take_a_press() {
        let _scale = crate::dpi::enter_test_scale(1.5);
        let client = RECT {
            left: 0,
            top: 0,
            right: 600,
            bottom: overlay_height(42, true),
        };
        let mut glyphs = vec![0; 600 * client.bottom as usize];
        let at = |x: usize, y: usize| y * 600 + x;
        let [_, (_, maximize), (_, close)] = window_frame_button_rects(client);
        let middle = |rect: RECT| {
            at(
                ((rect.left + rect.right) / 2) as usize,
                ((rect.top + rect.bottom) / 2) as usize,
            )
        };
        glyphs[middle(maximize)] = 0x00ff_ffff;
        glyphs[middle(close)] = 0x00ff_ffff;
        let hover = OverlayInteraction {
            hover: Some(WindowsFrameButton::Close),
            pressed: None,
        };
        let pixels = compose_caption(client, 42, false, hover, &glyphs);
        let alpha = |index: usize| pixels[index] >> 24;
        assert_eq!([alpha(at(100, 41)), alpha(at(100, 42))], [1, 0]);
        assert_eq!(alpha(at(maximize.left as usize, 47)), 1);
        let (_, icon, _) = crate::shell::windows_shell_frame_colors();
        assert_eq!(pixels[middle(maximize)], 0xff00_0000 | icon);
        assert_eq!(pixels[middle(close)], 0xffff_ffff);
        assert_eq!(pixels[at(599, 0)], 0xffe8_2b2b);
    }

    #[test]
    fn over_a_cover_the_buttons_can_be_told_from_any_picture() {
        let _scale = crate::dpi::enter_test_scale(1.0);
        let client = RECT {
            left: 0,
            top: 0,
            right: 400,
            bottom: 28,
        };
        let glyphs = vec![0; 400 * 28];
        let pixels = compose_caption(client, 28, true, OverlayInteraction::default(), &glyphs);
        let [(_, minimize), (_, maximize), _] = window_frame_button_rects(client);
        let light = |rgb: u32| {
            [(16, 0.2126), (8, 0.7152), (0, 0.0722)]
                .into_iter()
                .map(|(shift, share)| share * (f64::from((rgb >> shift) & 0xff) / 255.0).powf(2.2))
                .sum::<f64>()
        };
        let (_, icon, _) = crate::shell::windows_shell_frame_colors();
        let plate = pixels[(10 * 400 + maximize.left + 2) as usize];
        for picture in [0x00_0000, 0xff_ffff, 0x80_8080] {
            let through = 255 - (plate >> 24);
            let seen = [16, 8, 0].into_iter().fold(0, |rgb, shift| {
                let channel = |of: u32| (of >> shift) & 0xff;
                rgb | (channel(plate) + channel(picture) * through / 255).min(255) << shift
            });
            let (a, b) = (light(seen), light(icon));
            let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
            assert!(contrast >= 3.0, "{contrast} over {picture:06x}");
        }
        // The rounded corner and the strip beside it stay the picture's, and take a press.
        let corner = pixels[(27 * 400 + minimize.left) as usize];
        assert_eq!([corner >> 24, pixels[0] >> 24], [1, 1]);
    }

    #[test]
    fn the_buttons_take_the_names_of_the_language_the_app_switches_to() {
        let strip = RECT {
            left: 0,
            top: 0,
            right: 420,
            bottom: 42,
        };
        let host = unsafe {
            WindowsAndMessaging::CreateWindowExW(
                WindowsAndMessaging::WS_EX_NOACTIVATE | WindowsAndMessaging::WS_EX_TOOLWINDOW,
                w!("STATIC"),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                420,
                42,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        let [minimize, maximize, close] = sync_ax_buttons(host, strip);
        OVERLAYS
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap()
            .insert(
                hwnd_handle(host),
                CaptionOverlay {
                    window: 0,
                    ax_minimize: minimize,
                    ax_maximize: maximize,
                    ax_close: close,
                },
            );
        let names = || {
            [minimize, maximize, close].map(|button| {
                let mut text = [0u16; 32];
                let button = hwnd_from_handle(button);
                let read = unsafe { WindowsAndMessaging::GetWindowTextW(button, &mut text) };
                String::from_utf16_lossy(&text[..read as usize])
            })
        };
        for (language, planned) in [
            ("zh-CN", ["最小化", "最大化", "关闭"]),
            ("en-US", ["Minimize", "Maximize", "Close"]),
        ] {
            name_ax_buttons(hwnd_handle(host), |key| i18n::t_in(key, language));
            assert_eq!(names(), planned);
        }
        destroy_full_chrome_caption_overlay(host);
        unsafe {
            let _ = WindowsAndMessaging::DestroyWindow(host);
        }
    }

    /// They lie in the strip that shows beside a drawer, and get their names again at every layout.
    #[test]
    fn the_buttons_of_a_screen_reader_leave_the_window_as_it_is() {
        use windows::Win32::Graphics::Gdi::{BLACKNESS, CLR_INVALID, GetPixel, PatBlt};
        let (width, height) = (420, 42);
        let strip = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        unsafe {
            let host = WindowsAndMessaging::CreateWindowExW(
                WindowsAndMessaging::WS_EX_NOACTIVATE | WindowsAndMessaging::WS_EX_TOOLWINDOW,
                w!("STATIC"),
                PCWSTR::null(),
                WS_POPUP | WindowsAndMessaging::WS_VISIBLE,
                0,
                0,
                width,
                height,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let pump = || {
                let mut msg = WindowsAndMessaging::MSG::default();
                while WindowsAndMessaging::PeekMessageW(
                    &mut msg,
                    None,
                    0,
                    0,
                    WindowsAndMessaging::PM_REMOVE,
                )
                .as_bool()
                {
                    WindowsAndMessaging::DispatchMessageW(&msg);
                }
            };
            pump();
            let dc = GetDC(Some(host));
            assert!(PatBlt(dc, 0, 0, width, height, BLACKNESS).as_bool());
            if GetPixel(dc, 9, 9).0 == CLR_INVALID {
                eprintln!("no screen to look at");
                return;
            }
            let buttons = sync_ax_buttons(host, strip);
            for handle in buttons {
                let button = hwnd_from_handle(handle);
                assert!(WindowsAndMessaging::SetWindowTextW(button, w!("Restore")).is_ok());
                let mut name = [0u16; 16];
                let length = WindowsAndMessaging::GetWindowTextW(button, &mut name);
                assert_eq!(
                    String::from_utf16_lossy(&name[..length as usize]),
                    "Restore"
                );
            }
            pump();
            let seen = (0..width)
                .step_by(3)
                .find(|x| GetPixel(dc, *x, height / 2).0 != 0);
            ReleaseDC(Some(host), dc);
            let _ = WindowsAndMessaging::DestroyWindow(host);
            assert_eq!(seen, None, "a button painted into its window");
        }
    }

    #[test]
    fn a_maximized_window_has_a_button_to_restore_it() {
        let name = |maximized| {
            i18n::t_in(
                ax_caption_name(WindowsFrameButton::Maximize, maximized),
                "en",
            )
        };
        assert_eq!([name(false), name(true)], ["Maximize", "Restore"]);
    }
}
