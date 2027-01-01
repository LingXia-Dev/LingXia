//! How the first window comes on screen: when the home page has drawn or, with a plugin's cover
//! on its way, when that has. It is on screen but cloaked before, so that everything in it is
//! laid out and drawn, and comes into sight with all of it at once. A page that does not draw
//! never keeps the app without a window.

mod rules;

use super::*;
#[cfg(feature = "runtime")]
use std::time::Duration;

/// The window waits for a page no longer than this, whatever that page does.
#[cfg(feature = "runtime")]
const WAIT_LIMIT: Duration = Duration::from_secs(6);

/// How long the window's own thread may take to end the wait.
#[cfg(feature = "runtime")]
const ANSWER_LIMIT: Duration = Duration::from_secs(1);

/// The wait is over: the page waited for has drawn, or the limit has passed.
#[cfg(feature = "runtime")]
static OVER: AtomicBool = AtomicBool::new(false);

/// The page waited for has drawn.
#[cfg(feature = "runtime")]
static DRAWN: AtomicBool = AtomicBool::new(false);

#[cfg(feature = "runtime")]
static AWAITED: Mutex<rules::Awaited> = Mutex::new(rules::Awaited::new());

#[cfg(feature = "runtime")]
fn awaited() -> std::sync::MutexGuard<'static, rules::Awaited> {
    AWAITED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Hosts that are shown but still cloaked.
static OUT_OF_SIGHT: Mutex<Vec<isize>> = Mutex::new(Vec::new());

fn hosts_out_of_sight() -> std::sync::MutexGuard<'static, Vec<isize>> {
    OUT_OF_SIGHT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(super) fn is_out_of_sight(host: HWND) -> bool {
    hosts_out_of_sight().contains(&hwnd_handle(host))
}

/// Whether `host` has yet to be shown for the first time, which it is by itself.
#[cfg(feature = "runtime")]
pub(super) fn is_to_come(host: HWND) -> bool {
    is_out_of_sight(host)
        || !OVER.load(Ordering::Acquire) && !is_window_visible(host) && !is_put_away(host)
}

pub(super) fn set_window_cloaked(hwnd: HWND, cloaked: bool) {
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
    let flag: i32 = i32::from(cloaked);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK,
            (&flag as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
    }
}

pub(super) const PAGE_TIMER: usize = 0x5A20;

thread_local! {
    static PAGE_WAITS: std::cell::RefCell<HashMap<isize, (Instant, bool)>> = Default::default();
}

/// A hidden parent cannot present a swap chain. Map it cloaked and leave the UI
/// thread free to deliver the page's first frame.
pub(super) fn show_page(
    handler: &WindowsWebViewHandler,
    title: &str,
    activate: bool,
) -> StdResult<()> {
    let view = handler.native_view();
    let hwnd = hwnd_from_handle(view.window);
    if is_window_visible(hwnd) || is_tray_popover(hwnd) {
        let waiting = PAGE_WAITS.with_borrow(|pages| pages.contains_key(&view.window));
        show_native_view(view, title, activate && !waiting)?;
        return handler.set_content_visible(true);
    }
    let activate = activate && shown_window_comes_forward(hwnd);
    PAGE_WAITS.with_borrow_mut(|pages| pages.insert(view.window, (Instant::now(), activate)));
    set_window_cloaked(hwnd, true);
    let result =
        show_native_view(view, title, false).and_then(|()| handler.set_content_visible(true));
    if let Err(error) = result {
        unsafe {
            let _ = WindowsAndMessaging::ShowWindow(hwnd, WindowsAndMessaging::SW_HIDE);
        }
        cancel_page(hwnd);
        return Err(error);
    }
    if PAGE_WAITS.with_borrow(|pages| pages.contains_key(&view.window))
        && unsafe { WindowsAndMessaging::SetTimer(Some(hwnd), PAGE_TIMER, 10, None) } == 0
    {
        finish_page(hwnd, true);
    }
    Ok(())
}

/// Takes a page's window out of the taskbar. One that was hidden there stays out of sight, so
/// that [`show_page`] waits for its frame. Who comes forward is for that to say too.
pub(super) fn restore_page(hwnd: HWND) {
    let hidden = !is_window_visible(hwnd);
    let mut placement = WindowsAndMessaging::WINDOWPLACEMENT {
        length: std::mem::size_of::<WindowsAndMessaging::WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    let maximized = unsafe { WindowsAndMessaging::GetWindowPlacement(hwnd, &mut placement) }
        .is_ok()
        && placement_is_maximized(&placement);
    if hidden {
        set_window_cloaked(hwnd, true);
    }
    unsafe {
        let _ = WindowsAndMessaging::ShowWindow(
            hwnd,
            if maximized {
                WindowsAndMessaging::SW_SHOWMAXIMIZED
            } else {
                WindowsAndMessaging::SW_SHOWNOACTIVATE
            },
        );
        if hidden {
            let _ = WindowsAndMessaging::ShowWindow(hwnd, WindowsAndMessaging::SW_HIDE);
        }
    }
    if hidden {
        set_window_cloaked(hwnd, false);
    }
}

pub(super) fn check_page(hwnd: HWND) {
    let wait = PAGE_WAITS.with_borrow(|pages| pages.get(&hwnd_handle(hwnd)).copied());
    let Some((started, _)) = wait else { return };
    let Some(key) = active_webtag_key_for_visibility(hwnd) else {
        return cancel_page(hwnd);
    };
    if workspace::reveal_page(ground::has_drawn(&key), started.elapsed()) {
        finish_page(hwnd, true);
    }
}

pub(super) fn cancel_page(hwnd: HWND) {
    finish_page(hwnd, false);
}

fn finish_page(hwnd: HWND, reveal: bool) {
    let wait = PAGE_WAITS.with_borrow_mut(|pages| pages.remove(&hwnd_handle(hwnd)));
    let Some((_, activate)) = wait else { return };
    unsafe {
        let _ = WindowsAndMessaging::KillTimer(Some(hwnd), PAGE_TIMER);
    }
    set_window_cloaked(hwnd, false);
    if reveal && activate && is_window_visible(hwnd) && !is_minimized(hwnd) {
        put_in_front(hwnd);
    }
}

/// Before `window` is shown over `host`: it is out of sight as long as that is.
pub(super) fn match_host(window: HWND, host: HWND) {
    set_window_cloaked(window, is_out_of_sight(host));
}

/// Whether a cloak keeps the user from `hwnd`, see [`rules::cloak_hides`].
pub(super) fn is_hidden_by_cloak(hwnd: HWND) -> bool {
    let owners = std::iter::successors(Some(hwnd), |window| {
        unsafe { WindowsAndMessaging::GetWindow(*window, WindowsAndMessaging::GW_OWNER) }.ok()
    });
    rules::cloak_hides(&owners.map(cloak_reason).collect::<Vec<_>>())
}

fn cloak_reason(hwnd: HWND) -> u32 {
    let mut reason = 0u32;
    let read = unsafe {
        windows::Win32::Graphics::Dwm::DwmGetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWA_CLOAKED,
            &mut reason as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        )
    };
    if read.is_ok() { reason } else { 0 }
}

/// The one way a present shows the host of `webtag`: the open and the layout both present home,
/// and whichever is first, its window waits. Returns whether `show` ran.
pub(super) fn show_host(
    webtag: &WebTag,
    host: HWND,
    show: impl FnOnce() -> StdResult<()>,
) -> StdResult<bool> {
    #[cfg(feature = "runtime")]
    if is_tray_popover(host) {
        crate::tray_icon::popover_ready(hwnd_handle(host), webtag.key());
        return Ok(false);
    }
    if waits(webtag, host) {
        return Ok(false);
    }
    show().map(|()| true)
}

/// Whether `host` is not to be shown for the home page `webtag` now: it comes up by itself.
#[cfg(feature = "runtime")]
fn waits(webtag: &WebTag, host: HWND) -> bool {
    let held = is_out_of_sight(host);
    if !held && (OVER.load(Ordering::Acquire) || is_window_visible(host)) {
        return false;
    }
    let home = is_home(webtag);
    // A tray popover comes up when the user asks for it, and a headless host never does.
    if home && !is_tray_popover(host) && !DEFAULT_HOST_HEADLESS.load(Ordering::Acquire) {
        let limited = limit_wait();
        if !held && lxapp::hold_launch_window() {
            if limited {
                hold(host);
            } else {
                lxapp::release_launch_hold();
            }
        }
        let failed = awaited().start(webtag.key());
        if failed {
            stop_waiting_for(webtag);
        }
    }
    held || home
}

#[cfg(feature = "runtime")]
fn is_home(webtag: &WebTag) -> bool {
    lingxia::home_app_id().is_some_and(|home| home == webtag.extract_appid())
}

/// `webtag` shows its recovery panel: the window comes up with that, unless it waits for a cover.
#[cfg(feature = "runtime")]
pub(super) fn page_failed(webtag: &WebTag) {
    if !OVER.load(Ordering::Acquire) && is_home(webtag) && awaited().fail(webtag.key()) {
        stop_waiting_for(webtag);
    }
}

#[cfg(not(feature = "runtime"))]
pub(super) fn page_failed(_webtag: &WebTag) {}

#[cfg(feature = "runtime")]
fn stop_waiting_for(webtag: &WebTag) {
    if let Some(page) = lxapp::find_page_by_webtag(&webtag.extract_appid(), webtag.key()) {
        lxapp::home_failed_to_render(&page);
    }
}

#[cfg(not(feature = "runtime"))]
fn waits(_webtag: &WebTag, _host: HWND) -> bool {
    false
}

/// Shows `host` out of sight, for the cover that is about to open over it.
#[cfg(feature = "runtime")]
fn hold(host: HWND) {
    let _ = cover::on_host_thread(host, Duration::from_secs(5), |host| {
        if !is_window_visible(host) {
            show_out_of_sight(host, true);
        }
    });
}

/// Starts the last net under a window that waits, which no page can cut.
#[cfg(feature = "runtime")]
fn limit_wait() -> bool {
    static LIMITED: OnceLock<bool> = OnceLock::new();
    *LIMITED.get_or_init(|| {
        std::thread::Builder::new()
            .name("lingxia-windows-launch-limit".into())
            .spawn(end_wait_at_limit)
            .is_ok()
    })
}

#[cfg(feature = "runtime")]
fn end_wait_at_limit() {
    std::thread::sleep(WAIT_LIMIT);
    if !OVER.swap(true, Ordering::AcqRel) {
        let page = if hosts_out_of_sight().is_empty() {
            "home page"
        } else {
            "cover"
        };
        log::warn!(
            "the {page} did not draw in {WAIT_LIMIT:?}; the app's window is shown without it"
        );
        come_up();
    }
    std::thread::sleep(ANSWER_LIMIT);
    // Its own thread does not answer; the attribute can be set from any.
    let hosts = hosts_out_of_sight().clone();
    for host in hosts {
        set_window_cloaked(hwnd_from_handle(host), false);
    }
}

/// The page the first window waits for has drawn: home, or the cover over it.
#[cfg(feature = "runtime")]
pub(crate) fn reveal() {
    DRAWN.store(true, Ordering::Release);
    if !OVER.swap(true, Ordering::AcqRel) {
        come_up();
    } else if let Some(host) = primary_host_window_except(None)
        .filter(|hwnd| !is_tray_popover(*hwnd))
        .map(hwnd_handle)
    {
        // The limit came first and left the cover out of sight.
        let _ = post_to_window_thread(
            host,
            Box::new(move || cover::come_into_sight(hwnd_from_handle(host))),
        );
    }
}

#[cfg(feature = "runtime")]
fn come_up() {
    let held = hosts_out_of_sight().clone();
    let hosts = rules::launch_hosts(
        held,
        || primary_host_window_except(None).map(hwnd_handle),
        TRAY_POPOVER_HWND.load(Ordering::Relaxed),
    );
    for host in hosts {
        let _ = post_to_window_thread(
            host,
            Box::new(move || {
                let hwnd = hwnd_from_handle(host);
                if !is_out_of_sight(hwnd) {
                    if !is_valid_host_window(hwnd) || is_window_visible(hwnd) {
                        return;
                    }
                    show_out_of_sight(hwnd, !launch_comes_forward());
                }
                if !DRAWN.load(Ordering::Acquire) {
                    cover::leave_out_of_sight(hwnd);
                }
                come_into_sight_when_composed(host);
            }),
        );
    }
}

/// Cloaks the host in DWM, and with it every window over it, then flips WS_VISIBLE so GDI
/// UpdateWindow, owned chrome popups, WebView2, and child DirectComposition surfaces all map and
/// paint into a live target without flashing separate layers onto the monitor. With `keep_front`
/// the app the user is in stays in front of it.
#[cfg(feature = "runtime")]
fn show_out_of_sight(host: HWND, keep_front: bool) {
    let front = unsafe { WindowsAndMessaging::GetForegroundWindow() };
    hosts_out_of_sight().push(hwnd_handle(host));
    set_window_cloaked(host, true);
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
                | WindowsAndMessaging::SWP_NOACTIVATE
                | WindowsAndMessaging::SWP_SHOWWINDOW,
        );
    }
    sync_window_layout(host);
    repaint_window_now(host);
    for webtag in lingxia_webview::platform::windows::list_content_webtags() {
        if window_handle_for_key(webtag.key()) == Some(host)
            && let Some(handler) = find_webview_handler(&webtag)
        {
            let _ = handler.notify_parent_position_changed();
        }
    }
    // A window that comes back maximized is activated by that. What the user types must not go
    // to a window they cannot see, and the app keeps its right to come forward later.
    unsafe {
        if keep_front
            && !front.is_invalid()
            && !cover::is_ours(front)
            && cover::is_ours(WindowsAndMessaging::GetForegroundWindow())
        {
            let this_process = windows::Win32::System::Threading::GetCurrentProcessId();
            let _ = WindowsAndMessaging::AllowSetForegroundWindow(this_process);
            let _ = WindowsAndMessaging::SetForegroundWindow(front);
        }
    }
}

/// Waits two DWM composition passes while cloaked so the painted host chrome, uploaded layered
/// popups, and child GPU/WebView2 swapchain are all committed, then uncloaks the window family.
#[cfg(feature = "runtime")]
fn come_into_sight_when_composed(host: isize) {
    let composed = std::thread::Builder::new()
        .name("lingxia-windows-first-frame".into())
        .spawn(move || {
            for _ in 0..2 {
                if unsafe { windows::Win32::Graphics::Dwm::DwmFlush() }.is_err() {
                    std::thread::sleep(Duration::from_millis(16));
                }
            }
            let _ = post_to_window_thread(
                host,
                Box::new(move || come_into_sight(hwnd_from_handle(host))),
            );
        });
    if composed.is_err() {
        come_into_sight(hwnd_from_handle(host));
    }
}

#[cfg(feature = "runtime")]
fn come_into_sight(host: HWND) {
    let handle = hwnd_handle(host);
    {
        let mut hosts = hosts_out_of_sight();
        if !hosts.contains(&handle) {
            return;
        }
        hosts.retain(|cloaked| *cloaked != handle);
    }
    LAUNCH_SHOWN.store(true, Ordering::Release);
    // Every window over the host comes into sight with it, in one step.
    set_window_cloaked(host, false);
    for cover in floating_overlays(host).iter().filter(|cover| cover.undrawn) {
        set_window_cloaked(hwnd_from_handle(cover.window), true);
    }
    if !cover::is_on_screen(host) {
        return;
    }
    let front = cover::front_window(host).unwrap_or(host);
    unsafe {
        if relaunch_promote_active() {
            deactivate_relaunch_promote();
            bring_to_foreground(front);
        } else if launch_comes_forward() {
            // Refused, and the taskbar button flashes, when the user went on to another app.
            let _ = WindowsAndMessaging::BringWindowToTop(front);
            let _ = WindowsAndMessaging::SetForegroundWindow(front);
        }
    }
    if let Some(webtag_key) = active_webtag_key_for_window(host) {
        notify_webtag_visibility(&webtag_key, true);
    }
}
