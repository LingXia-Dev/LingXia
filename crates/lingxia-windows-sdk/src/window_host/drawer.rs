//! A plugin's drawer: a panel on the left edge of its host's whole window, and a dimmed ground
//! over the rest. The ground comes at once and keeps the user from everything behind, as a
//! [`cover`] does; the panel comes in with its page's first frame.

mod rules;
mod spinner;

use super::*;
use std::time::Instant;
use windows::Win32::Graphics::Gdi::{
    BLACK_BRUSH, CreateRectRgn, CreateRoundRectRgn, GetStockObject, HBRUSH, SetWindowRgn,
};

const TICK_TIMER_ID: usize = 1;
const TICK_MS: u32 = 10;
/// What the ground takes away of the light behind it.
const DIM: f32 = 0.45;

#[derive(Clone)]
struct Drawer {
    webtag_key: String,
    host: isize,
    panel: isize,
    ground: isize,
    opened: Instant,
    entrance: rules::Entrance,
    /// How much of the panel is still past the window's edge, in pixels.
    outside: i32,
    /// Turns in the panel of a page that has not drawn yet.
    spinner: Option<isize>,
}

static DRAWERS: Mutex<Vec<Drawer>> = Mutex::new(Vec::new());

fn drawers() -> std::sync::MutexGuard<'static, Vec<Drawer>> {
    DRAWERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn drawer_with_ground(ground: HWND) -> Option<Drawer> {
    let ground = hwnd_handle(ground);
    drawers()
        .iter()
        .find(|drawer| drawer.ground == ground)
        .cloned()
}

/// Where a float that belongs at `rect` lies now: a drawer's panel may still be coming in.
pub(super) fn on_its_way(window: HWND, rect: RECT) -> RECT {
    let window = hwnd_handle(window);
    let outside = drawers()
        .iter()
        .find(|drawer| drawer.panel == window)
        .map_or(0, |drawer| drawer.outside);
    RECT {
        left: rect.left - outside,
        right: rect.right - outside,
        ..rect
    }
}

/// The grounds of `host`'s drawers, for a layout pass on the thread of its windows.
pub(super) fn sync(host: HWND) {
    let handle = hwnd_handle(host);
    let open: Vec<_> = floating_overlays(host)
        .into_iter()
        .filter(|float| float.layout.is_drawer() && !float.waiting)
        .collect();
    remove(|drawer| {
        drawer.host == handle
            && !open
                .iter()
                .any(|float| float.webtag_key == drawer.webtag_key)
    });
    let Some(area) = cover::whole_window(host).filter(|_| is_window_visible(host)) else {
        return;
    };
    for float in open {
        let known = drawers()
            .iter()
            .find(|drawer| drawer.webtag_key == float.webtag_key)
            .map(|drawer| drawer.ground);
        let Some(ground) = known.or_else(|| open_ground(host, &float)) else {
            continue;
        };
        let ground = hwnd_from_handle(ground);
        cover::dress(ground, host);
        unsafe {
            let _ = WindowsAndMessaging::SetWindowPos(
                ground,
                Some(hwnd_from_handle(float.window)),
                area.left,
                area.top,
                area.right - area.left,
                area.bottom - area.top,
                WindowsAndMessaging::SWP_NOACTIVATE | WindowsAndMessaging::SWP_SHOWWINDOW,
            );
        }
        if drawer_with_ground(ground).is_some_and(|it| it.entrance.needs_layout()) {
            tick(ground);
        }
    }
}

/// `host` is about to go.
pub(super) fn forget(host: HWND) {
    let host = hwnd_handle(host);
    remove(|drawer| drawer.host == host);
}

fn remove(gone: impl Fn(&Drawer) -> bool) {
    let removed: Vec<_> = {
        let mut drawers = drawers();
        let (removed, kept) = drawers.drain(..).partition(|drawer| gone(drawer));
        *drawers = kept;
        removed
    };
    for drawer in removed {
        if is_window_handle_valid(drawer.ground) {
            unsafe {
                let _ = WindowsAndMessaging::DestroyWindow(hwnd_from_handle(drawer.ground));
            }
        }
    }
}

fn open_ground(host: HWND, float: &FloatingOverlay) -> Option<isize> {
    let ground = create_ground(host)?;
    first_window::match_host(ground, host);
    drawers().push(Drawer {
        webtag_key: float.webtag_key.clone(),
        host: hwnd_handle(host),
        panel: float.window,
        ground: hwnd_handle(ground),
        opened: Instant::now(),
        entrance: rules::Entrance::new(),
        outside: 0,
        spinner: None,
    });
    unsafe {
        let _ = WindowsAndMessaging::SetTimer(Some(ground), TICK_TIMER_ID, TICK_MS, None);
    }
    tick(ground);
    Some(hwnd_handle(ground))
}

/// The next step of the ground's fade and of the panel's way in.
fn tick(ground: HWND) {
    let Some(mut drawer) = drawer_with_ground(ground) else {
        return;
    };
    let waited = drawer.entrance.waits_for_page();
    let place = panel_place(&drawer);
    let step = drawer.entrance.step(rules::Now {
        time: drawer.opened.elapsed(),
        drawn: !drawer.entrance.has_drawn() && has_drawn(&drawer.webtag_key),
        laid_out: place.is_some(),
        animated: crate::refresh_bar::animations_enabled(),
    });
    update(ground, |known| known.entrance = drawer.entrance);
    unsafe {
        let _ = WindowsAndMessaging::SetLayeredWindowAttributes(
            ground,
            COLORREF(0),
            // Never wholly transparent: the mouse would go through it.
            ((1.0 - step.dim) * DIM * 255.0).max(1.0) as u8,
            WindowsAndMessaging::LWA_ALPHA,
        );
        if !drawer.entrance.moves() {
            let _ = WindowsAndMessaging::KillTimer(Some(ground), TICK_TIMER_ID);
        }
    }
    let Some(left) = step.panel else {
        return;
    };
    if let Some(rect) = place {
        move_panel(&drawer, rect, left);
    }
    if waited {
        update_floating_overlay(&drawer.webtag_key, |float| float.undrawn = false);
        first_window::match_host(
            hwnd_from_handle(drawer.panel),
            hwnd_from_handle(drawer.host),
        );
        if step.spins {
            drawer.spinner = crate::refresh_bar::create_window(hwnd_from_handle(drawer.panel));
            update(ground, |known| known.spinner = drawer.spinner);
        }
    }
    let Some(spinner) = drawer.spinner else {
        return;
    };
    if step.spins {
        spinner::turn(
            spinner,
            hwnd_from_handle(drawer.panel),
            drawer.opened.elapsed(),
        );
    } else {
        update(ground, |known| known.spinner = None);
        crate::refresh_bar::destroy_window(spinner);
    }
}

fn update(ground: HWND, update: impl FnOnce(&mut Drawer)) {
    let ground = hwnd_handle(ground);
    if let Some(drawer) = drawers().iter_mut().find(|drawer| drawer.ground == ground) {
        update(drawer);
    }
}

/// Where the panel lies once it is in, as long as its host has an area.
fn panel_place(drawer: &Drawer) -> Option<RECT> {
    let (host, panel) = (
        hwnd_from_handle(drawer.host),
        hwnd_from_handle(drawer.panel),
    );
    let layout = floating_overlays(host)
        .into_iter()
        .find(|float| float.window == drawer.panel)?
        .layout;
    floating_overlay_place(host, panel, &layout)
}

/// Puts the panel where `left` of its way to `rect` is still to come, cut off at the window's edge.
fn move_panel(drawer: &Drawer, rect: RECT, left: f32) {
    let (host, panel) = (
        hwnd_from_handle(drawer.host),
        hwnd_from_handle(drawer.panel),
    );
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    let outside = (width as f32 * left).round() as i32;
    update(hwnd_from_handle(drawer.ground), |drawer| {
        drawer.outside = outside;
    });
    let _ = cover::place(
        panel,
        None,
        on_its_way(panel, rect),
        WindowsAndMessaging::SWP_NOZORDER
            | WindowsAndMessaging::SWP_NOACTIVATE
            | WindowsAndMessaging::SWP_NOCOPYBITS,
    );
    // The window owns the region once it is set.
    unsafe {
        if left == 0.0 {
            let _ = SetWindowRgn(panel, None, true);
            dress_floating_overlay(panel, Some(host), rect, true);
        } else if cover::has_square_corners(host) {
            let region = CreateRectRgn(outside, 0, width, height);
            let _ = SetWindowRgn(panel, Some(region), true);
        } else {
            let round = 2 * crate::dpi::px(8);
            let region = CreateRoundRectRgn(outside, 0, width + 1, height + 1, round, round);
            let _ = SetWindowRgn(panel, Some(region), true);
        }
    }
}

/// Whether the page of `webtag_key` has something to show.
#[cfg(feature = "components")]
fn has_drawn(webtag_key: &str) -> bool {
    let Some(webtag) = webtag_for_key(webtag_key) else {
        return false;
    };
    let gpu_page = find_webview_handler(&webtag)
        .and_then(|handler| handler.content_window())
        .and_then(|window| PAGE_SHOWN.get()?(window));
    gpu_page.unwrap_or_else(|| {
        lxapp::find_page_by_webtag(&webtag.extract_appid(), webtag.key())
            .is_none_or(|page| page.automation_state().ready)
    })
}

#[cfg(not(feature = "components"))]
fn has_drawn(_webtag_key: &str) -> bool {
    true
}

fn create_ground(host: HWND) -> Option<HWND> {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    let module = unsafe { LibraryLoader::GetModuleHandleW(None) }
        .map(|module| HINSTANCE(module.0))
        .unwrap_or_default();
    REGISTERED.get_or_init(|| unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(ground_proc),
            hInstance: module,
            hCursor: WindowsAndMessaging::LoadCursorW(None, WindowsAndMessaging::IDC_ARROW)
                .unwrap_or_default(),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: w!("LingXiaDrawerGround"),
            ..Default::default()
        };
        if WindowsAndMessaging::RegisterClassW(&class) == 0 {
            log::error!(
                "drawer ground class registration failed: {}",
                windows::core::Error::from_thread()
            );
        }
    });
    unsafe {
        WindowsAndMessaging::CreateWindowExW(
            WindowsAndMessaging::WS_EX_LAYERED
                | WindowsAndMessaging::WS_EX_TOOLWINDOW
                | WindowsAndMessaging::WS_EX_NOACTIVATE,
            w!("LingXiaDrawerGround"),
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            Some(host),
            None,
            Some(module),
            None,
        )
    }
    .ok()
}

unsafe extern "system" fn ground_proc(
    ground: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let host = cover::host_of(ground);
    let _scale = crate::dpi::enter_window_message(host);
    match msg {
        WindowsAndMessaging::WM_MOUSEACTIVATE => {
            // An app in the background comes forward by a press here as anywhere in its window.
            if let Some(front) = cover::front_window(host) {
                unsafe {
                    let _ = WindowsAndMessaging::SetForegroundWindow(front);
                }
            }
            LRESULT(WindowsAndMessaging::MA_NOACTIVATE as isize)
        }
        WindowsAndMessaging::WM_LBUTTONDOWN
        | WindowsAndMessaging::WM_RBUTTONDOWN
        | WindowsAndMessaging::WM_MBUTTONDOWN => {
            cover::close_front_float(host);
            LRESULT(0)
        }
        // Not on to the host, which is this window's owner.
        WindowsAndMessaging::WM_MOUSEWHEEL | WindowsAndMessaging::WM_MOUSEHWHEEL => LRESULT(0),
        WindowsAndMessaging::WM_TIMER if wparam.0 == TICK_TIMER_ID => {
            tick(ground);
            LRESULT(0)
        }
        _ => unsafe { WindowsAndMessaging::DefWindowProcW(ground, msg, wparam, lparam) },
    }
}
