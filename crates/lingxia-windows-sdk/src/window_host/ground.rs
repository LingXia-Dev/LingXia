//! The ground a float lies on: its lxapp's card, or for a plugin's drawer the host's whole window.
//! It comes at once, dimmed under a modal float, and takes every press beside the panel; the
//! panel comes in with its page's first frame.

mod rules;
mod spinner;

use super::*;
use std::time::Instant;
use windows::Win32::Graphics::Gdi::{
    BLACK_BRUSH, CreateRectRgn, CreateRoundRectRgn, GetStockObject, HBRUSH, SetWindowRgn,
};

const TICK_TIMER_ID: usize = 1;
const TICK_MS: u32 = 10;
/// What the ground of a modal float takes away of the light behind it.
const DIM: f32 = 0.45;

#[derive(Clone)]
struct Ground {
    webtag_key: String,
    host: isize,
    panel: isize,
    ground: isize,
    opened: Instant,
    entrance: rules::Entrance,
    /// How far the panel still is beside its place, to the right and down, in pixels.
    beside: (i32, i32),
    /// Turns in the panel of a page that has not drawn yet.
    spinner: Option<isize>,
    /// The size and the corners it was cut to last.
    shape: ([i32; 2], [i32; 4]),
}

static GROUNDS: Mutex<Vec<Ground>> = Mutex::new(Vec::new());

/// The pages under the grounds of modal floats, each with its host, disabled as long.
static HELD: Mutex<Vec<(isize, isize)>> = Mutex::new(Vec::new());

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn known(window: HWND) -> Option<Ground> {
    let window = hwnd_handle(window);
    locked(&GROUNDS)
        .iter()
        .find(|known| known.ground == window)
        .cloned()
}

/// Where a float that belongs at `rect` lies now: it may still be coming in.
pub(super) fn on_its_way(window: HWND, rect: RECT) -> RECT {
    let window = hwnd_handle(window);
    let (right, down) = locked(&GROUNDS)
        .iter()
        .find(|known| known.panel == window)
        .map_or((0, 0), |known| known.beside);
    RECT {
        left: rect.left + right,
        top: rect.top + down,
        right: rect.right + right,
        bottom: rect.bottom + down,
    }
}

/// The window right under the float `window`, when that has one to be seen or pressed.
pub(super) fn under(window: HWND) -> Option<HWND> {
    let window = hwnd_handle(window);
    locked(&GROUNDS)
        .iter()
        .find(|known| known.panel == window)
        .map(|known| hwnd_from_handle(known.ground))
        .filter(|ground| is_window_visible(*ground))
}

/// The grounds of `host`'s floats, for a layout pass on the thread of its windows.
pub(super) fn sync(host: HWND) {
    let handle = hwnd_handle(host);
    let floats: Vec<_> = floating_overlays(host)
        .into_iter()
        .filter(|float| float.layout.comes_in() && !float.waiting)
        .collect();
    remove(|known| {
        known.host == handle
            && !floats
                .iter()
                .any(|float| float.webtag_key == known.webtag_key && float.window == known.panel)
    });
    if is_window_visible(host) {
        for float in &floats {
            place(host, float);
        }
    }
    hold_pages(host);
}

fn place(host: HWND, float: &FloatingOverlay) {
    let existing = locked(&GROUNDS)
        .iter()
        .find(|known| known.webtag_key == float.webtag_key)
        .map(|known| hwnd_from_handle(known.ground));
    if float.kept_back {
        if let Some(ground) = existing {
            unsafe {
                let _ = WindowsAndMessaging::ShowWindow(ground, WindowsAndMessaging::SW_HIDE);
            }
        }
        return;
    }
    let panel = hwnd_from_handle(float.window);
    let Some(area) = area_of(host, float) else {
        return;
    };
    let Some(ground) = existing.or_else(|| open(host, float)) else {
        return;
    };
    shape(ground, host, float, area);
    let takes_presses = is_modal(&float.webtag_key) || dismisses_on_outside(&float.webtag_key);
    unsafe {
        let _ = WindowsAndMessaging::SetWindowPos(
            ground,
            Some(panel),
            area.left,
            area.top,
            area.right - area.left,
            area.bottom - area.top,
            WindowsAndMessaging::SWP_NOACTIVATE
                | if takes_presses {
                    WindowsAndMessaging::SWP_SHOWWINDOW
                } else {
                    WindowsAndMessaging::SWP_HIDEWINDOW
                },
        );
    }
    if known(ground).is_some_and(|it| it.entrance.needs_layout()) {
        tick(ground);
    }
}

/// What a float lies over; the whole window where that has no card for it. `None` while the host
/// has no area.
fn area_of(host: HWND, float: &FloatingOverlay) -> Option<RECT> {
    let anchor = float.layout.anchor_webtag_key.as_deref();
    cover::reference_rect(host, hwnd_from_handle(float.window), anchor)
        .or_else(|| cover::whole_window(host))
}

/// Cuts the ground to the corners of what it covers.
fn shape(ground: HWND, host: HWND, float: &FloatingOverlay, area: RECT) {
    let whole = cover::spans_window(hwnd_from_handle(float.window));
    if whole {
        cover::dress(ground, host);
    } else {
        cover::set_corners(ground, false);
    }
    #[cfg(feature = "shell-chrome")]
    {
        let radii = if whole {
            [0; 4]
        } else {
            float_area_corner_radii(host, float.layout.anchor_webtag_key.as_deref(), area)
        };
        let shape = ([area.right - area.left, area.bottom - area.top], radii);
        if known(ground).is_some_and(|known| known.shape != shape) {
            update(ground, |known| known.shape = shape);
            apply_per_corner_window_region(ground, shape.0[0], shape.0[1], radii);
        }
    }
    #[cfg(not(feature = "shell-chrome"))]
    let _ = area;
}

/// `host` is about to go.
pub(super) fn forget(host: HWND) {
    let host = hwnd_handle(host);
    remove(|known| known.host == host);
    // A page may have moved to another host.
    for page in take_held(host) {
        enable(page, true);
    }
}

fn take_held(host: isize) -> Vec<isize> {
    let mut held = locked(&HELD);
    let (taken, kept): (Vec<_>, Vec<_>) = held.drain(..).partition(|(held_in, _)| *held_in == host);
    *held = kept;
    taken.into_iter().map(|(_, page)| page).collect()
}

fn enable(page: isize, enabled: bool) {
    if is_window_handle_valid(page) {
        unsafe {
            let _ = EnableWindow(hwnd_from_handle(page), enabled);
        }
    }
}

fn remove(gone: impl Fn(&Ground) -> bool) {
    let removed: Vec<_> = {
        let mut grounds = locked(&GROUNDS);
        let (removed, kept) = grounds.drain(..).partition(|known| gone(known));
        *grounds = kept;
        removed
    };
    for known in removed {
        if known.spinner.is_some() {
            show_floor(&known.webtag_key, false);
        }
        if is_window_handle_valid(known.ground) {
            unsafe {
                let _ = WindowsAndMessaging::DestroyWindow(hwnd_from_handle(known.ground));
            }
        }
    }
}

/// Whether `window` is, or is in, a page under the ground of a modal float.
pub(super) fn holds(window: HWND) -> bool {
    let held = locked(&HELD);
    let mut at = window;
    while !held.is_empty() && !at.is_invalid() {
        if held.iter().any(|(_, page)| *page == hwnd_handle(at)) {
            return true;
        }
        let parent =
            unsafe { WindowsAndMessaging::GetAncestor(at, WindowsAndMessaging::GA_PARENT) };
        if parent == at {
            break;
        }
        at = parent;
    }
    false
}

/// Whether a modal float lies over the page `webtag_key` in `host`.
pub(super) fn lies_over(host: HWND, webtag_key: &str) -> bool {
    floating_overlays(host).iter().any(|float| {
        let page = match &float.layout.anchor_webtag_key {
            Some(anchor) => Some(anchor.clone()),
            None => active_webtag_key_for_window(host),
        };
        float.layout.comes_in()
            && !float.waiting
            && !float.kept_back
            && is_modal(&float.webtag_key)
            && page.as_deref() == Some(webtag_key)
    })
}

/// Whether pages of `host` lie under a modal float.
pub(super) fn holds_pages_of(host: HWND) -> bool {
    let host = hwnd_handle(host);
    locked(&HELD).iter().any(|(held_in, _)| *held_in == host)
}

/// Disables the pages of `host` that lie under a modal float: no key, no focus and no screen
/// reader gets there, and the shell around them stays as it is.
fn hold_pages(host: HWND) {
    let handle = hwnd_handle(host);
    let grounds: Vec<RECT> = locked(&GROUNDS)
        .iter()
        .filter(|known| known.host == handle && is_modal(&known.webtag_key))
        .filter(|known| !cover::spans_window(hwnd_from_handle(known.panel)))
        .map(|known| hwnd_from_handle(known.ground))
        .filter(|ground| is_window_visible(*ground))
        .filter_map(window_rect)
        .collect();
    let under: Vec<isize> = if grounds.is_empty() {
        Vec::new()
    } else {
        child_windows(host)
            .into_iter()
            .filter(|child| is_window_visible(*child))
            .filter(|child| {
                window_rect(*child).is_some_and(|rect| {
                    let (x, y) = ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
                    grounds.iter().any(|ground| {
                        x >= ground.left && x < ground.right && y >= ground.top && y < ground.bottom
                    })
                })
            })
            .map(hwnd_handle)
            .collect()
    };
    let before = take_held(handle);
    locked(&HELD).extend(under.iter().map(|page| (handle, *page)));
    let focus = || unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() };
    for page in under.iter().filter(|page| !before.contains(page)) {
        let window = hwnd_from_handle(*page);
        let had_focus =
            focus() == window || unsafe { WindowsAndMessaging::IsChild(window, focus()) }.as_bool();
        if had_focus {
            remember_content_focus(host);
        }
        enable(*page, false);
        if had_focus {
            focus_host_unless_inside(host);
        }
    }
    let let_go: Vec<_> = before
        .into_iter()
        .filter(|page| !under.contains(page))
        .collect();
    for page in &let_go {
        enable(*page, true);
    }
    if !let_go.is_empty() && focus() == host {
        let _ = restore_content_focus(host);
    }
}

fn child_windows(host: HWND) -> Vec<HWND> {
    let next = |from, way| unsafe { WindowsAndMessaging::GetWindow(from, way) }.ok();
    std::iter::successors(next(host, WindowsAndMessaging::GW_CHILD), |child| {
        next(*child, WindowsAndMessaging::GW_HWNDNEXT)
    })
    .collect()
}

fn window_rect(window: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe { WindowsAndMessaging::GetWindowRect(window, &mut rect) }
        .is_ok()
        .then_some(rect)
}

fn open(host: HWND, float: &FloatingOverlay) -> Option<HWND> {
    let ground = create(host)?;
    first_window::match_host(ground, host);
    locked(&GROUNDS).push(Ground {
        webtag_key: float.webtag_key.clone(),
        host: hwnd_handle(host),
        panel: float.window,
        ground: hwnd_handle(ground),
        opened: Instant::now(),
        entrance: rules::Entrance::new(),
        beside: (0, 0),
        spinner: None,
        shape: Default::default(),
    });
    unsafe {
        let _ = WindowsAndMessaging::SetTimer(Some(ground), TICK_TIMER_ID, TICK_MS, None);
    }
    tick(ground);
    Some(ground)
}

/// The next step of the ground's fade and of the panel's way in.
fn tick(ground: HWND) {
    let Some(mut now) = known(ground) else {
        return;
    };
    let (host, panel) = (hwnd_from_handle(now.host), hwnd_from_handle(now.panel));
    let waited = now.entrance.waits_for_page();
    let place = panel_place(&now);
    let step = now.entrance.step(rules::Now {
        time: now.opened.elapsed(),
        drawn: !now.entrance.has_drawn() && has_drawn(&now.webtag_key),
        laid_out: place.is_some(),
        // The screen of a simulated phone is no place to slide in from.
        animated: crate::refresh_bar::animations_enabled() && !window_is_device_framed(host),
    });
    update(ground, |known| known.entrance = now.entrance);
    let dim = if is_modal(&now.webtag_key) { DIM } else { 0.0 };
    unsafe {
        let _ = WindowsAndMessaging::SetLayeredWindowAttributes(
            ground,
            COLORREF(0),
            // Never wholly transparent: the mouse would go through it.
            ((1.0 - step.dim) * dim * 255.0).max(1.0) as u8,
            WindowsAndMessaging::LWA_ALPHA,
        );
        if !now.entrance.moves() {
            let _ = WindowsAndMessaging::KillTimer(Some(ground), TICK_TIMER_ID);
        }
    }
    let Some(left) = step.panel else {
        return;
    };
    if let Some(place) = place {
        move_panel(&now, &place, left);
    }
    if waited {
        update_floating_overlay(&now.webtag_key, |float| float.undrawn = false);
        first_window::match_host(panel, host);
        if step.spins {
            now.spinner = crate::refresh_bar::create_window(panel);
            update(ground, |known| known.spinner = now.spinner);
            show_floor(&now.webtag_key, now.spinner.is_some());
        }
    }
    let Some(spinner) = now.spinner else {
        return;
    };
    if step.spins {
        spinner::turn(spinner, panel, now.opened.elapsed());
    } else {
        update(ground, |known| known.spinner = None);
        show_floor(&now.webtag_key, false);
        crate::refresh_bar::destroy_window(spinner);
    }
}

/// Under the spinner the panel shows its floor, not what a page has before it draws.
fn show_floor(webtag_key: &str, shown: bool) {
    if let Some(handler) = webtag_for_key(webtag_key).and_then(|tag| find_webview_handler(&tag)) {
        handler.hold_back_picture(shown);
    }
}

fn update(ground: HWND, update: impl FnOnce(&mut Ground)) {
    let ground = hwnd_handle(ground);
    if let Some(known) = locked(&GROUNDS)
        .iter_mut()
        .find(|known| known.ground == ground)
    {
        update(known);
    }
}

/// Where the panel lies once it is in, and the area it comes in over.
struct Place {
    layout: FloatingOverlayLayout,
    panel: RECT,
    area: RECT,
}

/// `None` while the host has no area.
fn panel_place(ground: &Ground) -> Option<Place> {
    let host = hwnd_from_handle(ground.host);
    let float = floating_overlays(host)
        .into_iter()
        .find(|float| float.window == ground.panel)?;
    let area = area_of(host, &float)?;
    Some(Place {
        panel: float.layout.rect_in(area, window_css_scale(host)),
        layout: float.layout,
        area,
    })
}

/// Puts the panel where `left` of its way in is still to come, cut off at the area's edge.
fn move_panel(ground: &Ground, place: &Place, left: f32) {
    let (host, panel) = (
        hwnd_from_handle(ground.host),
        hwnd_from_handle(ground.panel),
    );
    let edges = |rect: RECT| [rect.left, rect.top, rect.right, rect.bottom];
    let way = rules::Way::new(
        place.layout.placement.position,
        edges(place.panel),
        edges(place.area),
    );
    update(hwnd_from_handle(ground.ground), |known| {
        known.beside = way.offset(left);
    });
    let rect = on_its_way(panel, place.panel);
    let _ = cover::place(
        panel,
        None,
        rect,
        WindowsAndMessaging::SWP_NOZORDER
            | WindowsAndMessaging::SWP_NOACTIVATE
            | WindowsAndMessaging::SWP_NOCOPYBITS,
    );
    if way == rules::Way::Fade {
        set_opacity(panel, 1.0 - left);
    }
    // The window owns the region once it is set.
    unsafe {
        if left == 0.0 {
            let _ = SetWindowRgn(panel, None, true);
            dress_floating_overlay(panel, Some(host), rect, place.layout.cover);
        } else if way != rules::Way::Fade {
            let [left, top, right, bottom] = rules::seen(edges(rect), edges(place.area));
            let region = if place.layout.cover && cover::has_square_corners(host) {
                CreateRectRgn(left, top, right, bottom)
            } else {
                let round = 2 * crate::dpi::px(8);
                CreateRoundRectRgn(left, top, right + 1, bottom + 1, round, round)
            };
            let _ = SetWindowRgn(panel, Some(region), true);
        }
    }
}

/// Layered for the fade only.
fn set_opacity(panel: HWND, opacity: f32) {
    unsafe {
        let style = WindowsAndMessaging::GetWindowLongPtrW(panel, WindowsAndMessaging::GWL_EXSTYLE);
        let layered = WindowsAndMessaging::WS_EX_LAYERED.0 as isize;
        let wanted = if opacity < 1.0 {
            style | layered
        } else {
            style & !layered
        };
        if wanted != style {
            WindowsAndMessaging::SetWindowLongPtrW(panel, WindowsAndMessaging::GWL_EXSTYLE, wanted);
        }
        if opacity < 1.0 {
            let _ = WindowsAndMessaging::SetLayeredWindowAttributes(
                panel,
                COLORREF(0),
                (opacity * 255.0) as u8,
                WindowsAndMessaging::LWA_ALPHA,
            );
        }
    }
}

/// Whether the page of `webtag_key` has something to show.
#[cfg(feature = "components")]
pub(super) fn has_drawn(webtag_key: &str) -> bool {
    let Some(webtag) = webtag_for_key(webtag_key) else {
        return false;
    };
    let gpu_page = find_webview_handler(&webtag)
        .and_then(|handler| handler.content_window())
        .and_then(|window| PAGE_SHOWN.get()?(window));
    gpu_page.unwrap_or_else(|| {
        match lxapp::find_page_by_webtag(&webtag.extract_appid(), webtag.key()) {
            Some(page) => page.automation_state().ready,
            None => address_has_drawn(webtag_key),
        }
    })
}

#[cfg(not(feature = "components"))]
pub(super) fn has_drawn(_webtag_key: &str) -> bool {
    true
}

fn create(host: HWND) -> Option<HWND> {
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
            lpszClassName: w!("LingXiaFloatGround"),
            ..Default::default()
        };
        if WindowsAndMessaging::RegisterClassW(&class) == 0 {
            log::error!(
                "float ground class registration failed: {}",
                windows::core::Error::from_thread()
            );
        }
    });
    unsafe {
        WindowsAndMessaging::CreateWindowExW(
            WindowsAndMessaging::WS_EX_LAYERED
                | WindowsAndMessaging::WS_EX_TOOLWINDOW
                | WindowsAndMessaging::WS_EX_NOACTIVATE,
            w!("LingXiaFloatGround"),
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
        WindowsAndMessaging::WM_SHOWWINDOW
            if known(ground).is_some_and(|known| {
                cover::stays_with_its_lxapp(hwnd_from_handle(known.panel), wparam, lparam)
            }) =>
        {
            LRESULT(0)
        }
        WindowsAndMessaging::WM_MOUSEACTIVATE => {
            // A press here is one in the float's window: it brings the app forward, and the
            // keyboard back from the sidebar.
            let front =
                cover::front_window(host).or_else(|| Some(hwnd_from_handle(known(ground)?.panel)));
            if let Some(front) = front {
                unsafe {
                    let _ = WindowsAndMessaging::SetForegroundWindow(front);
                }
            }
            LRESULT(WindowsAndMessaging::MA_NOACTIVATE as isize)
        }
        WindowsAndMessaging::WM_LBUTTONDOWN
        | WindowsAndMessaging::WM_RBUTTONDOWN
        | WindowsAndMessaging::WM_MBUTTONDOWN => {
            if let Some(known) = known(ground).filter(|it| dismisses_on_outside(&it.webtag_key)) {
                invoke_close_handler(&known.webtag_key);
            }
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
