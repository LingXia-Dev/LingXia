//! A plugin's cover: a float over its host's whole window. The host keeps its caption buttons,
//! its edges and its place on the taskbar; the rest of it is out of reach until the cover closes.

mod rules;

use super::*;
use rules::{Edges, Float};
use std::time::Duration;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetActiveWindow, GetFocus, SetActiveWindow};

thread_local! {
    /// A caption drag runs its own message loop here; activating another window would end it.
    static MOVING: Cell<bool> = const { Cell::new(false) };
}

/// The left, right and bottom resize edges of each covered host, in windows over its cover.
static EDGES: Mutex<Vec<(isize, [isize; 3])>> = Mutex::new(Vec::new());

/// The float being placed by its host, whose request is nobody else's.
static PLACING: AtomicIsize = AtomicIsize::new(0);

/// Hosts hidden with their floats, which `ShowOwnedPopups` has to bring back.
static HIDDEN_WITH_POPUPS: Mutex<Vec<isize>> = Mutex::new(Vec::new());

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn floats(host: HWND) -> Vec<Float> {
    floating_overlays(host)
        .iter()
        .map(|overlay| Float {
            window: overlay.window,
            cover: overlay.layout.cover,
            // Where there is a ground, that is there before the panel.
            waiting: overlay.waiting
                || overlay.kept_back
                || overlay.undrawn && !overlay.layout.comes_in(),
            dismiss: dismisses_on_outside(&overlay.webtag_key),
            document: document_of(&overlay.webtag_key).is_some(),
            modal: is_modal(&overlay.webtag_key),
            before: overlay.before,
        })
        .collect()
}

/// The host at the end of `window`'s chain of parents and owners. `GA_ROOTOWNER` misses the owner
/// of a window that is not a popup, which a natively framed float is not.
pub(super) fn host_of(window: HWND) -> HWND {
    let mut host = root_of(window);
    while let Ok(owner) =
        unsafe { WindowsAndMessaging::GetWindow(host, WindowsAndMessaging::GW_OWNER) }
    {
        host = root_of(owner);
    }
    host
}

fn root_of(window: HWND) -> HWND {
    unsafe { WindowsAndMessaging::GetAncestor(window, WindowsAndMessaging::GA_ROOT) }
}

/// Only a desktop window has a sidebar and a title bar to cover; a phone frame shows one lxapp
/// area and nothing around it.
pub(super) fn takes_whole_window() -> bool {
    #[cfg(feature = "components")]
    return lxapp::host_class::host_class() == lxapp::host_class::HostClass::Desktop;
    #[cfg(not(feature = "components"))]
    true
}

/// Whether a cover is up on `host`.
pub(super) fn is_covered(host: HWND) -> bool {
    rules::is_covered(&floats(host))
}

/// Whether `window` belongs to a host with a cover up, on either side of the cover.
pub(super) fn has_cover_up(window: HWND) -> bool {
    is_covered(host_of(window))
}

/// Whether `window`, or the window it is in, lies behind a cover.
pub(super) fn lies_behind(window: HWND) -> bool {
    let host = host_of(window);
    rules::is_behind(
        &floats(host),
        hwnd_handle(host),
        hwnd_handle(root_of(window)),
    )
}

/// The host `window` covers, when it is a cover.
pub(super) fn covered_host(window: HWND) -> Option<HWND> {
    let host = host_of(window);
    floats(host)
        .iter()
        .any(|float| float.cover && float.window == hwnd_handle(window))
        .then_some(host)
}

pub(super) fn is_cover(window: HWND) -> bool {
    covered_host(window).is_some()
}

/// Whether `window` is a float of its host, put away or not.
pub(super) fn is_float(window: HWND) -> bool {
    floating_overlays(host_of(window))
        .iter()
        .any(|float| float.window == hwnd_handle(window))
}

/// Whether `window` is a float or lies in one.
#[cfg(feature = "shell-chrome")]
pub(super) fn is_in_float(window: HWND) -> bool {
    is_float(root_of(window))
}

/// Whether `window` is laid out over its host's whole window: a cover, or a float over one.
pub(super) fn spans_window(window: HWND) -> bool {
    rules::spans_window(&floats(host_of(window)), hwnd_handle(window))
}

pub(super) fn whole_window(host: HWND) -> Option<RECT> {
    let mut client = RECT::default();
    unsafe { WindowsAndMessaging::GetClientRect(host, &mut client) }.ok()?;
    if is_minimized(host) || client.right <= client.left || client.bottom <= client.top {
        return None;
    }
    client_rect_to_screen(host, client)
}

/// The screen area the float `window` is laid out in.
pub(super) fn reference_rect(host: HWND, window: HWND, anchor: Option<&str>) -> Option<RECT> {
    let floats = floats(host);
    let window = hwnd_handle(window);
    if rules::spans_window(&floats, window) {
        return rules::area(&floats, window, whole_window(host), None, None);
    }
    let panel = anchor.and_then(|anchor| overlay_reference_rect_for_panel(host, anchor));
    let content = match panel {
        Some(_) => None,
        None => overlay_reference_rect_for_host(host),
    };
    rules::area(&floats, window, None, panel, content)
}

pub(super) fn is_on_screen(host: HWND) -> bool {
    is_window_visible(host) && !is_minimized(host)
}

/// Whether a float that opens now over `host` waits for it.
pub(super) fn waits(cover: bool, host: HWND) -> bool {
    rules::waits(cover, is_on_screen(host), is_put_away(host))
}

fn has_float_up(host: HWND) -> bool {
    floats(host).iter().any(|float| !float.waiting)
}

pub(super) fn is_ours(window: HWND) -> bool {
    let mut process = 0;
    unsafe { WindowsAndMessaging::GetWindowThreadProcessId(window, Some(&mut process)) };
    process == unsafe { windows::Win32::System::Threading::GetCurrentProcessId() }
}

/// The window of this app that has the keyboard, or gets it when the app comes forward.
pub(super) fn keyboard_window(host: HWND) -> Option<isize> {
    let foreground = unsafe { WindowsAndMessaging::GetForegroundWindow() };
    if !foreground.is_invalid() && is_ours(foreground) {
        return Some(hwnd_handle(foreground));
    }
    let mut info = WindowsAndMessaging::GUITHREADINFO {
        cbSize: std::mem::size_of::<WindowsAndMessaging::GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let thread = WindowsAndMessaging::GetWindowThreadProcessId(host, None);
        WindowsAndMessaging::GetGUIThreadInfo(thread, &mut info).ok()?;
    }
    (!info.hwndActive.is_invalid()).then(|| hwnd_handle(info.hwndActive))
}

/// Whether `window`, or a window it owns, has the keyboard.
fn has_keyboard(window: HWND) -> bool {
    let mut active = keyboard_window(window).map(hwnd_from_handle);
    while let Some(at) = active.filter(|at| !at.is_invalid()) {
        if at == window {
            return true;
        }
        active = unsafe { WindowsAndMessaging::GetWindow(at, WindowsAndMessaging::GW_OWNER) }.ok();
    }
    false
}

/// The window that gets the keyboard as `host` comes to the front: it stays in a float, or in a
/// dialog of one, that has it.
pub(super) fn front_of(host: HWND) -> HWND {
    let in_float = floats(host)
        .iter()
        .any(|float| !float.waiting && has_keyboard(hwnd_from_handle(float.window)));
    keyboard_window(host)
        .filter(|_| in_float)
        .map_or(host, hwnd_from_handle)
}

/// What a window is placed after to lie on top of `host` and of all that `host` owns, which stay
/// where they are among the windows of other programs.
pub(super) fn over_windows_of(host: HWND) -> HWND {
    let above = |window: &HWND| {
        unsafe { WindowsAndMessaging::GetWindow(*window, WindowsAndMessaging::GW_HWNDPREV) }.ok()
    };
    std::iter::successors(Some(host), above)
        .filter(|window| host_of(*window) == host)
        .last()
        .and_then(|top| above(&top))
        .unwrap_or(WindowsAndMessaging::HWND_TOP)
}

/// Where a float of `host` goes to lie on top: over everything only in the app the user is in.
pub(super) fn top_for(host: HWND) -> HWND {
    if app_has_foreground() {
        WindowsAndMessaging::HWND_TOP
    } else {
        over_windows_of(host)
    }
}

pub(super) fn activate(window: HWND) {
    unsafe {
        let foreground = WindowsAndMessaging::GetForegroundWindow();
        if !foreground.is_invalid() && is_ours(foreground) {
            let _ = WindowsAndMessaging::SetForegroundWindow(window);
        } else {
            // In the background: the app comes back with this window, and stays behind until then.
            let _ = SetActiveWindow(window);
        }
    }
}

/// The page of a float that was just opened hears the keys without a click into it.
pub(super) fn give_page_the_keyboard(window: HWND, webtag_key: &str) {
    let window = hwnd_handle(window);
    let key = webtag_key.to_string();
    let _ = post_to_window_thread(
        window,
        Box::new(move || {
            let (foreground, focus) =
                unsafe { (WindowsAndMessaging::GetForegroundWindow(), GetFocus()) };
            let focus = (!focus.is_invalid()).then(|| hwnd_handle(focus));
            if rules::page_takes_keyboard(window, hwnd_handle(foreground), focus) {
                focus_webview_content(&key);
            }
        }),
    );
}

/// Runs `work` on the thread of `host`'s windows and waits for it; false when it has not
/// answered within `limit`.
pub(super) fn on_host_thread(
    host: HWND,
    limit: Duration,
    work: impl FnOnce(HWND) + Send + 'static,
) -> bool {
    let thread = unsafe { WindowsAndMessaging::GetWindowThreadProcessId(host, None) };
    if thread == 0 || thread == unsafe { GetCurrentThreadId() } {
        work(host);
        return true;
    }
    let handle = hwnd_handle(host);
    let (done, finished) = std::sync::mpsc::channel();
    let posted = post_to_window_thread(
        handle,
        Box::new(move || {
            work(hwnd_from_handle(handle));
            let _ = done.send(());
        }),
    );
    let answered = posted && finished.recv_timeout(limit).is_ok();
    if !answered {
        log::warn!("the host window did not answer in time");
    }
    answered
}

/// The float of `webtag_key` is about to close. The keyboard, and the area of the floats that
/// are left, are settled while it is still up, so nothing behind is seen or reached in between.
pub(super) fn before_close(webtag_key: &str) {
    leave(webtag_key, |float| {
        unregister_floating_overlay(&float.webtag_key)
    });
}

/// The float of `webtag_key` goes off the screen with its lxapp and stays as it is, for the
/// return. False when there is no such float.
pub(super) fn keep_back(webtag_key: &str) -> bool {
    let is_away = |host| {
        floating_overlays(host)
            .iter()
            .any(|float| float.webtag_key == webtag_key && float.kept_back)
    };
    floating_overlay_host(webtag_key).is_some_and(is_away)
        || leave(webtag_key, |float| {
            let had_keyboard = has_keyboard(hwnd_from_handle(float.window));
            update_floating_overlay(&float.webtag_key, |float| {
                float.kept_back = true;
                // One that never showed still gets it then.
                float.had_keyboard = had_keyboard || float.waiting && float.had_keyboard;
            });
        })
}

/// `WM_SHOWWINDOW`. A host that comes back brings the windows it hid with it; the float of an
/// lxapp that is no longer in front, and its ground, stay away.
pub(super) fn stays_with_its_lxapp(window: HWND, shown: WPARAM, why: LPARAM) -> bool {
    shown.0 != 0
        && why.0 == WindowsAndMessaging::SW_PARENTOPENING.0 as isize
        && floating_overlays(host_of(window))
            .iter()
            .any(|float| float.kept_back && float.window == hwnd_handle(window))
}

fn leave(webtag_key: &str, off: impl FnOnce(&FloatingOverlay) + Send + 'static) -> bool {
    let Some(host) = floating_overlay_host(webtag_key) else {
        return false;
    };
    let key = webtag_key.to_owned();
    on_host_thread(host, Duration::from_secs(5), move |host| {
        let Some(leaving) = floating_overlays(host)
            .into_iter()
            .find(|overlay| overlay.webtag_key == key)
        else {
            return;
        };
        let had_keyboard = !leaving.kept_back && has_keyboard(hwnd_from_handle(leaving.window));
        off(&leaving);
        sync_floating_overlays(host);
        sync_window_layout(host);
        if had_keyboard && is_on_screen(host) {
            let before = leaving
                .before
                .filter(|before| is_window_visible(hwnd_from_handle(*before)));
            activate(hwnd_from_handle(rules::after_closing(
                &floats(host),
                hwnd_handle(host),
                before,
            )));
        }
    });
    true
}

/// Puts a float where its host wants it.
pub(super) fn place(
    window: HWND,
    after: Option<HWND>,
    rect: RECT,
    flags: WindowsAndMessaging::SET_WINDOW_POS_FLAGS,
) -> windows::core::Result<()> {
    let outer = PLACING.swap(hwnd_handle(window), Ordering::AcqRel);
    let placed = unsafe {
        WindowsAndMessaging::SetWindowPos(
            window,
            after,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            flags,
        )
    };
    PLACING.store(outer, Ordering::Release);
    placed
}

/// Shows the floats that opened while `host` was minimized or in the tray.
fn show_waiting(host: HWND) {
    if !is_on_screen(host) {
        return;
    }
    for overlay in floating_overlays(host) {
        if !overlay.waiting || overlay.kept_back {
            continue;
        }
        let window = hwnd_from_handle(overlay.window);
        let Some(rect) = floating_overlay_rect(host, window, &overlay.layout) else {
            continue;
        };
        let before = keyboard_window(host);
        update_floating_overlay(&overlay.webtag_key, |overlay| {
            overlay.waiting = false;
            if overlay.layout.cover {
                overlay.before = before;
            }
        });
        dress_floating_overlay(window, Some(host), rect, overlay.layout.cover);
        first_window::set_window_cloaked(
            window,
            overlay.undrawn || first_window::is_out_of_sight(host),
        );
        let _ = place(
            window,
            Some(top_for(host)),
            rect,
            WindowsAndMessaging::SWP_SHOWWINDOW
                | WindowsAndMessaging::SWP_NOACTIVATE
                | WindowsAndMessaging::SWP_FRAMECHANGED,
        );
        sync_window_layout(window);
        sync_window_layout(host);
        notify_webtag_visibility(&overlay.webtag_key, true);
        // A cover takes the keyboard by itself, see `keep_in_front`.
        if !overlay.layout.cover
            && (overlay.had_keyboard || is_modal(&overlay.webtag_key))
            && before == Some(hwnd_handle(host))
            && !is_covered(host)
            && !first_window::is_out_of_sight(host)
        {
            activate(window);
            focus_webview_content(&overlay.webtag_key);
        }
    }
}

/// The first window waited long enough for its covers: they stay cloaked, and in nobody's way,
/// until they have drawn.
#[cfg(feature = "runtime")]
pub(super) fn leave_out_of_sight(host: HWND) {
    for overlay in floating_overlays(host) {
        if !overlay.layout.comes_in() && !overlay.waiting {
            update_floating_overlay(&overlay.webtag_key, |overlay| overlay.undrawn = true);
        }
    }
    sync_window_layout(host);
    repaint_window_now(host);
}

/// The cover that [`leave_out_of_sight`] left has drawn.
#[cfg(feature = "runtime")]
pub(super) fn come_into_sight(host: HWND) {
    let before = keyboard_window(host);
    let covers: Vec<_> = floating_overlays(host)
        .into_iter()
        .filter(|overlay| overlay.undrawn && !overlay.layout.comes_in())
        .collect();
    for overlay in &covers {
        let window = hwnd_from_handle(overlay.window);
        let rect = is_on_screen(host)
            .then(|| floating_overlay_rect(host, window, &overlay.layout))
            .flatten();
        update_floating_overlay(&overlay.webtag_key, |overlay| {
            overlay.undrawn = false;
            overlay.waiting = rect.is_none();
            overlay.before = before;
        });
        match rect {
            Some(rect) => {
                let flags = WindowsAndMessaging::SWP_NOACTIVATE;
                let _ = place(window, Some(top_for(host)), rect, flags);
            }
            None => unsafe {
                let _ = WindowsAndMessaging::ShowWindow(window, WindowsAndMessaging::SW_HIDE);
            },
        }
        first_window::set_window_cloaked(window, false);
    }
    if !covers.is_empty() {
        sync_window_layout(host);
    }
}

/// Whether `window` is a cover, or in one, that the user does not see yet.
pub(super) fn has_not_drawn(window: HWND) -> bool {
    let window = hwnd_handle(root_of(window));
    floating_overlays(host_of(hwnd_from_handle(window)))
        .iter()
        .any(|overlay| overlay.undrawn && overlay.window == window)
}

/// Covers asked for before the app had a window to cover.
static WITHOUT_HOST: Mutex<Vec<(WebTag, FloatingOverlayLayout)>> = Mutex::new(Vec::new());

/// Keeps the cover `webtag` for the first host; false when there is one already.
pub(super) fn wait_for_host(webtag: &WebTag, layout: &FloatingOverlayLayout) -> bool {
    let mut covers = locked(&WITHOUT_HOST);
    if active_host_window().is_some() || primary_host_window_except(None).is_some() {
        return false;
    }
    covers.retain(|(cover, _)| cover.key() != webtag.key());
    covers.push((webtag.clone(), layout.clone()));
    true
}

/// `host` is there for the covers that waited for one.
pub(super) fn host_arrived(host: HWND) {
    for (webtag, layout) in std::mem::take(&mut *locked(&WITHOUT_HOST)) {
        let present = Box::new(move || {
            if let Err(err) = present_over_window(&webtag, layout) {
                log::warn!("a cover asked for early did not open: {err}");
            }
        });
        let _ = post_to_window_thread(hwnd_handle(host), present);
    }
}

/// The windows around `host`'s pages, for a layout pass; false when it has no cover and draws
/// its own.
pub(super) fn sync_chrome(host: HWND) -> bool {
    if is_on_screen(host)
        && floating_overlays(host)
            .iter()
            .any(|float| float.waiting && !float.kept_back)
    {
        let handle = hwnd_handle(host);
        let show = Box::new(move || show_waiting(hwnd_from_handle(handle)));
        let _ = post_to_window_thread(handle, show);
    }
    ground::sync(host);
    if !is_covered(host) {
        remove_edges(host);
        return false;
    }
    #[cfg(feature = "shell-chrome")]
    {
        sidebar_peek::close(host);
        let _ = tabbar_overflow::dismiss_tabbar_overflow(host);
        cancel_sidebar_tooltip(host);
        destroy_sidebar_tabbar_popup(host);
        destroy_phone_tab_switcher(host);
        sync_transparent_tabbar_overlay(host, None);
        sync_navigation_bar_overlay(host, None);
        full_chrome_caption::sync_full_chrome_caption_overlay(host);
    }
    sync_edges(host);
    #[cfg(all(feature = "shell-chrome", feature = "device-frame"))]
    if window_is_device_framed(host) {
        crate::device_frame::raise_device_frame_overlays(hwnd_handle(host));
    }
    keep_in_front(host);
    true
}

/// Whether the caption buttons of `host` are drawn over its cover: they are its own there, not
/// those of a native title bar or of a device frame.
#[cfg(feature = "shell-chrome")]
pub(super) fn wants_caption(host: HWND) -> bool {
    #[cfg(feature = "device-frame")]
    if crate::device_frame::device_frame_owns_window_controls(hwnd_handle(host)) {
        return false;
    }
    is_covered(host) && draws_own_frame(host)
}

fn draws_own_frame(host: HWND) -> bool {
    windows_chrome_renderer().is_some() && !is_native_framed_window(host) && !is_tray_popover(host)
}

/// The window `control`, a caption or an edge of `host`, is placed right below: over the
/// topmost float of a covered host, and under a dialog that opened later.
pub(super) fn control_order(host: HWND) -> HWND {
    let Some(front) = rules::front(&floats(host)) else {
        return WindowsAndMessaging::HWND_TOP;
    };
    #[cfg(feature = "shell-chrome")]
    let caption = full_chrome_caption::overlay_window(host);
    #[cfg(not(feature = "shell-chrome"))]
    let caption: Option<isize> = None;
    let controls: Vec<isize> = locked(&EDGES)
        .iter()
        .filter(|(edges_of, _)| *edges_of == hwnd_handle(host))
        .flat_map(|(_, edges)| *edges)
        .chain(caption)
        .collect();
    let mut above = hwnd_from_handle(front);
    loop {
        above = unsafe { WindowsAndMessaging::GetWindow(above, WindowsAndMessaging::GW_HWNDPREV) }
            .unwrap_or_default();
        if above.is_invalid() {
            return WindowsAndMessaging::HWND_TOP;
        }
        if !controls.contains(&hwnd_handle(above)) {
            return above;
        }
    }
}

fn edge_rects(host: HWND) -> Option<[RECT; 3]> {
    if !is_on_screen(host)
        || !draws_own_frame(host)
        || window_is_device_framed(host)
        || unsafe { WindowsAndMessaging::IsZoomed(host) }.as_bool()
    {
        return None;
    }
    let window = whole_window(host)?;
    let border = resize_border();
    // The caption strip has the top edge and the upper corners.
    let top = window.top + full_chrome_drag_strip_pixels(host);
    let bottom = window.bottom - border;
    let side = |left: i32| RECT {
        left,
        top,
        right: left + border,
        bottom,
    };
    Some([
        side(window.left),
        side(window.right - border),
        RECT {
            top: bottom,
            ..window
        },
    ])
}

fn sync_edges(host: HWND) {
    let Some(rects) = edge_rects(host) else {
        remove_edges(host);
        return;
    };
    let handle = hwnd_handle(host);
    let existing = locked(&EDGES)
        .iter()
        .find(|(edges_of, _)| *edges_of == handle)
        .map(|(_, edges)| *edges);
    let edges = match existing {
        Some(edges) => edges,
        None => {
            let edges: [isize; 3] =
                std::array::from_fn(|_| create_edge(host).map_or(0, hwnd_handle));
            for edge in edges {
                first_window::match_host(hwnd_from_handle(edge), host);
            }
            locked(&EDGES).push((handle, edges));
            edges
        }
    };
    let above = control_order(host);
    for (edge, rect) in edges.into_iter().zip(rects) {
        if edge == 0 {
            continue;
        }
        unsafe {
            let _ = WindowsAndMessaging::SetWindowPos(
                hwnd_from_handle(edge),
                Some(above),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                WindowsAndMessaging::SWP_NOACTIVATE | WindowsAndMessaging::SWP_SHOWWINDOW,
            );
        }
    }
}

pub(super) fn remove_edges(host: HWND) {
    let removed: Vec<isize> = {
        let mut edges = locked(&EDGES);
        let handle = hwnd_handle(host);
        let removed = edges
            .iter()
            .filter(|(edges_of, _)| *edges_of == handle)
            .flat_map(|(_, windows)| *windows)
            .collect();
        edges.retain(|(edges_of, _)| *edges_of != handle);
        removed
    };
    for edge in removed {
        if is_window_handle_valid(edge) {
            unsafe {
                let _ = WindowsAndMessaging::DestroyWindow(hwnd_from_handle(edge));
            }
        }
    }
}

fn create_edge(host: HWND) -> Option<HWND> {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    let module = unsafe { LibraryLoader::GetModuleHandleW(None) }
        .map(|module| HINSTANCE(module.0))
        .unwrap_or_default();
    REGISTERED.get_or_init(|| {
        let class = WNDCLASSW {
            lpfnWndProc: Some(edge_proc),
            hInstance: module,
            lpszClassName: w!("LingXiaCoverEdge"),
            ..Default::default()
        };
        if unsafe { WindowsAndMessaging::RegisterClassW(&class) } == 0 {
            log::error!(
                "cover edge class registration failed: {}",
                windows::core::Error::from_thread()
            );
        }
    });
    let edge = unsafe {
        WindowsAndMessaging::CreateWindowExW(
            WindowsAndMessaging::WS_EX_LAYERED
                | WindowsAndMessaging::WS_EX_TOOLWINDOW
                | WindowsAndMessaging::WS_EX_NOACTIVATE,
            w!("LingXiaCoverEdge"),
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
    .ok()?;
    // Nothing to see, and still hit by the mouse, which a wholly transparent window is not.
    unsafe {
        let _ = WindowsAndMessaging::SetLayeredWindowAttributes(
            edge,
            COLORREF(0),
            1,
            WindowsAndMessaging::LWA_ALPHA,
        );
    }
    Some(edge)
}

unsafe extern "system" fn edge_proc(
    edge: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let host = host_of(edge);
    let _scale = crate::dpi::enter_window_message(host);
    match msg {
        WindowsAndMessaging::WM_NCHITTEST => {
            let mut point = lparam_screen_point(lparam);
            unsafe {
                let _ = ScreenToClient(host, &mut point);
            }
            resize_hit_test(host, (point.x, point.y))
                .unwrap_or(LRESULT(WindowsAndMessaging::HTTRANSPARENT as isize))
        }
        WindowsAndMessaging::WM_NCLBUTTONDOWN => {
            unsafe {
                let _ = WindowsAndMessaging::SendMessageW(host, msg, Some(wparam), Some(lparam));
            }
            LRESULT(0)
        }
        _ => unsafe { WindowsAndMessaging::DefWindowProcW(edge, msg, wparam, lparam) },
    }
}

/// Whether the host's window, or the part of it that a cover takes, is not rounded.
pub(super) fn has_square_corners(host: HWND) -> bool {
    unsafe { WindowsAndMessaging::IsZoomed(host) }.as_bool()
        || window_is_device_framed(host)
        || is_native_framed_window(host)
        || windows_chrome_renderer().is_none() && !is_tray_popover(host)
}

/// Rounds the cover as the host's window is rounded, without the outline and the shadow of a
/// card.
pub(super) fn dress(window: HWND, host: HWND) {
    set_corners(window, !has_square_corners(host));
}

pub(super) fn set_corners(window: HWND, round: bool) {
    use windows::Win32::Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
        DWMWCP_ROUND, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
    };
    use windows::Win32::UI::Controls::MARGINS;
    let corners = if round {
        DWMWCP_ROUND
    } else {
        DWMWCP_DONOTROUND
    };
    let border = DWMWA_COLOR_NONE;
    unsafe {
        let _ = DwmSetWindowAttribute(
            window,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corners as *const _ as *const c_void,
            std::mem::size_of_val(&corners) as u32,
        );
        let _ = DwmSetWindowAttribute(
            window,
            DWMWA_BORDER_COLOR,
            &border as *const _ as *const c_void,
            std::mem::size_of_val(&border) as u32,
        );
        let _ = DwmExtendFrameIntoClientArea(window, &MARGINS::default());
    }
}

/// `window` was activated: true when it lies behind a cover, whose host gives the keyboard to
/// the window in front.
pub(super) fn takes_activation(window: HWND) -> bool {
    if !lies_behind(window) {
        return false;
    }
    keep_in_front_later(host_of(window));
    true
}

fn keep_in_front_later(host: HWND) {
    let handle = hwnd_handle(host);
    // Not from inside the activation, which would then finish on the wrong window.
    let _ = post_to_window_thread(
        handle,
        Box::new(move || keep_in_front(hwnd_from_handle(handle))),
    );
}

fn keep_in_front(host: HWND) {
    let active = unsafe { GetActiveWindow() };
    if active.is_invalid()
        || host_of(active) != host
        || !lies_behind(active)
        || MOVING.with(Cell::get)
        || !is_on_screen(host)
    {
        return;
    }
    if let Some(front) = front_window(host) {
        activate(front);
    }
}

/// The window of a covered `host` that has the keyboard.
pub(super) fn front_window(host: HWND) -> Option<HWND> {
    let front = rules::front(&floats(host))
        .map(hwnd_from_handle)
        .filter(|front| is_window_visible(*front))?;
    // A dialog of the cover's page has the keyboard before the page.
    let popup = unsafe { WindowsAndMessaging::GetLastActivePopup(front) };
    let popup_is_up = !popup.is_invalid()
        && is_window_visible(popup)
        && unsafe { IsWindowEnabled(popup) }.as_bool();
    Some(if popup_is_up { popup } else { front })
}

/// Closes the float in front over `host` when a press beside it would. False when there is none.
pub(super) fn close_front_float(host: HWND) -> bool {
    let front = rules::closed_by_escape(&floats(host));
    floating_overlays(host)
        .iter()
        .find(|float| Some(float.window) == front)
        .is_some_and(|float| invoke_close_handler(&float.webtag_key))
}

/// Whether the caption `host` draws itself shows behind its cover: a drawer only dims it.
#[cfg(feature = "shell-chrome")]
pub(super) fn leaves_caption_in_sight(host: HWND) -> bool {
    draws_own_frame(host) && drawer_in_front(host).is_some()
}

/// Whether the page of a cover lies where `host` draws its caption.
#[cfg(feature = "shell-chrome")]
pub(super) fn hides_caption(host: HWND) -> bool {
    wants_caption(host) && drawer_in_front(host).is_none()
}

#[cfg(feature = "shell-chrome")]
fn drawer_in_front(host: HWND) -> Option<FloatingOverlay> {
    floating_overlays(host)
        .into_iter()
        .rfind(|float| float.layout.cover && !float.waiting)
        .filter(|float| float.layout.is_drawer())
}

/// Whether the caption strip of `host` moves the window at `x`, in screen pixels. Beside the
/// panel of a drawer it is the drawer's ground that is there to press.
#[cfg(feature = "shell-chrome")]
pub(super) fn strip_moves_host(host: HWND, x: i32) -> bool {
    let Some(drawer) = drawer_in_front(host) else {
        return true;
    };
    let mut panel = RECT::default();
    !drawer.undrawn
        && unsafe {
            WindowsAndMessaging::GetWindowRect(hwnd_from_handle(drawer.window), &mut panel)
        }
        .is_ok()
        && x < panel.right
}

/// `host` entered or left the message loop of a caption drag.
pub(super) fn set_moving(host: HWND, moving: bool) {
    MOVING.with(|state| state.set(moving));
    if !moving && is_covered(host) {
        keep_in_front_later(host);
    }
}

/// `WM_SYSCOMMAND` for a cover, or for a float over one: what a user does to a window, they do
/// to the host. True when the host has it.
pub(super) fn host_takes_command(window: HWND, wparam: WPARAM, lparam: LPARAM) -> bool {
    use WindowsAndMessaging::{
        SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE, SC_MOVE, SC_RESTORE, SC_SIZE, WM_SYSCOMMAND,
    };
    let command = (wparam.0 & 0xfff0) as u32;
    let for_host = match command {
        SC_MINIMIZE | SC_MAXIMIZE | SC_RESTORE | SC_MOVE | SC_SIZE => spans_window(window),
        SC_CLOSE => is_cover(window),
        _ => false,
    };
    if for_host {
        unsafe {
            let _ = WindowsAndMessaging::PostMessageW(
                Some(host_of(window)),
                WM_SYSCOMMAND,
                wparam,
                lparam,
            );
        }
    }
    for_host
}

/// `WM_CLOSE` for a cover closes the host: only the cover's own page ends the cover.
pub(super) fn host_takes_close(window: HWND) -> bool {
    if !is_cover(window) {
        return false;
    }
    unsafe {
        let _ = WindowsAndMessaging::PostMessageW(
            Some(host_of(window)),
            WindowsAndMessaging::WM_CLOSE,
            WPARAM(0),
            LPARAM(0),
        );
    }
    true
}

/// `WM_SIZE` for a cover, or for a float over one, that was itself minimized or maximized: it
/// is put back and the host takes the state. True when that is under way.
pub(super) fn host_takes_state(window: HWND, kind: u32) -> bool {
    let command = match kind {
        WindowsAndMessaging::SIZE_MINIMIZED => WindowsAndMessaging::SW_MINIMIZE,
        WindowsAndMessaging::SIZE_MAXIMIZED => WindowsAndMessaging::SW_MAXIMIZE,
        _ => return false,
    };
    if !spans_window(window) {
        return false;
    }
    let (window, host) = (hwnd_handle(window), hwnd_handle(host_of(window)));
    post_to_window_thread(
        host,
        Box::new(move || {
            let host = hwnd_from_handle(host);
            unsafe {
                let _ = WindowsAndMessaging::ShowWindow(
                    hwnd_from_handle(window),
                    WindowsAndMessaging::SW_SHOWNOACTIVATE,
                );
                let _ = WindowsAndMessaging::ShowWindow(host, command);
            }
            sync_floating_overlays(host);
        }),
    )
}

/// `WM_WINDOWPOSCHANGING`. A window manager that moves or sizes a cover, or a float over one,
/// means the app's window: the float stays and the host goes there. A host hidden with a
/// float up takes its popups along, which Windows does for a minimized one only.
pub(super) fn position_changing(window: HWND, lparam: LPARAM) {
    let position = lparam.0 as *mut WindowsAndMessaging::WINDOWPOS;
    if position.is_null() {
        return;
    }
    let position = unsafe { &mut *position };
    if position.flags.contains(WindowsAndMessaging::SWP_HIDEWINDOW) {
        if is_covered(window) || has_float_up(window) && !is_tray_popover(window) {
            locked(&HIDDEN_WITH_POPUPS).push(hwnd_handle(window));
            unsafe {
                let _ = WindowsAndMessaging::ShowOwnedPopups(window, false);
            }
        }
        return;
    }
    let moves = !position.flags.contains(WindowsAndMessaging::SWP_NOMOVE);
    let sizes = !position.flags.contains(WindowsAndMessaging::SWP_NOSIZE);
    if !(moves || sizes)
        || PLACING.load(Ordering::Acquire) == hwnd_handle(window)
        || !is_on_screen(window)
        || unsafe { WindowsAndMessaging::IsZoomed(window) }.as_bool()
        || !spans_window(window)
    {
        return;
    }
    let host = host_of(window);
    let mut current = RECT::default();
    let Some((area, placed)) = whole_window(host).zip(placed_rect(host, window)) else {
        return;
    };
    if unsafe { WindowsAndMessaging::GetWindowRect(window, &mut current) }.is_err() {
        return;
    }
    let (left, top) = if moves {
        (position.x, position.y)
    } else {
        (current.left, current.top)
    };
    let (width, height) = if sizes {
        (position.cx, position.cy)
    } else {
        (current.right - current.left, current.bottom - current.top)
    };
    let asked = [left, top, left + width, top + height];
    if asked == edges_of(placed) || asked == edges_of(current) {
        return;
    }
    position.flags |= WindowsAndMessaging::SWP_NOMOVE | WindowsAndMessaging::SWP_NOSIZE;
    if window_is_device_framed(host) {
        return;
    }
    let wanted = rules::moved_area(edges_of(area), edges_of(placed), asked);
    let host = hwnd_handle(host);
    let place = Box::new(move || place_host(hwnd_from_handle(host), wanted));
    let _ = post_to_window_thread(host, place);
}

fn place_host(host: HWND, wanted: Edges) {
    unsafe {
        if WindowsAndMessaging::IsZoomed(host).as_bool() {
            let _ = WindowsAndMessaging::ShowWindow(host, WindowsAndMessaging::SW_RESTORE);
        }
        let mut frame = RECT::default();
        let Some(area) = whole_window(host) else {
            return;
        };
        if WindowsAndMessaging::GetWindowRect(host, &mut frame).is_err() {
            return;
        }
        let [left, top, right, bottom] =
            rules::host_for_area(edges_of(frame), edges_of(area), wanted);
        let _ = WindowsAndMessaging::SetWindowPos(
            host,
            None,
            left,
            top,
            right - left,
            bottom - top,
            WindowsAndMessaging::SWP_NOZORDER | WindowsAndMessaging::SWP_NOACTIVATE,
        );
    }
}

/// Where the float `window` belongs now.
fn placed_rect(host: HWND, window: HWND) -> Option<RECT> {
    let _scale = crate::dpi::enter_window_message(host);
    let overlay = floating_overlays(host)
        .into_iter()
        .find(|overlay| overlay.window == hwnd_handle(window))?;
    floating_overlay_rect(host, window, &overlay.layout)
}

fn edges_of(rect: RECT) -> Edges {
    [rect.left, rect.top, rect.right, rect.bottom]
}

/// `window` has another place in the z-order. Windows puts a cover on top when it is activated,
/// also over the caption and the edges of its host.
pub(super) fn restacked(window: HWND) {
    if !spans_window(window) {
        return;
    }
    let host = host_of(window);
    let thread = unsafe { WindowsAndMessaging::GetWindowThreadProcessId(host, None) };
    if thread == unsafe { GetCurrentThreadId() } {
        raise_controls(host);
        return;
    }
    let host = hwnd_handle(host);
    let raise = Box::new(move || raise_controls(hwnd_from_handle(host)));
    let _ = post_to_window_thread(host, raise);
}

fn raise_controls(host: HWND) {
    if !is_on_screen(host) || !is_covered(host) {
        return;
    }
    #[cfg(feature = "shell-chrome")]
    full_chrome_caption::sync_full_chrome_caption_overlay(host);
    sync_edges(host);
}

/// `window` came on screen: a host whose popups [`position_changing`] hid brings them back, and
/// a cover that comes back after its host takes the keyboard from it.
pub(super) fn shown(window: HWND) {
    let hidden = {
        let mut hosts = locked(&HIDDEN_WITH_POPUPS);
        let before = hosts.len();
        hosts.retain(|hidden| *hidden != hwnd_handle(window));
        hosts.len() != before
    };
    if hidden {
        unsafe {
            let _ = WindowsAndMessaging::ShowOwnedPopups(window, true);
        }
    }
    if has_cover_up(window) {
        keep_in_front_later(host_of(window));
    }
}
