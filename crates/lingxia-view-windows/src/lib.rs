//! The Windows adapter for the GPU View host: one [`Page`] per content window. A page lives on
//! the thread that made it, which must pump messages; every [`Page`] method runs there.
#![cfg(windows)]
use lingxia_view::platform::{ChromeShape, DeviceFacts};
#[cfg(feature = "gpu")]
use lingxia_view::renderer::render_thread as render;
use lingxia_view::session::host::{Failure, ViewHost, ViewWorker};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, HRGN, SetWindowRgn};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GA_ROOT, GetAncestor, GetParent, HWND_TOP, IsWindowVisible, SW_HIDE,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetParent,
    SetWindowPos, ShowWindow,
};

mod adapter;
mod audio;
mod clipboard;
mod composition;
mod cursors;
mod cut_out;
mod dispatch;
mod environment;
mod file_drop;
mod fonts;
mod ime;
mod keys;
mod late;
mod layered;
mod overlay;
#[cfg(test)]
mod page_tests;
mod pull;
mod recovery;
mod scheme_fade;
#[cfg(feature = "gpu")]
mod surface;
mod text_menu;
mod touch;
mod touchpad;
mod transfer;
mod uia;
#[cfg(feature = "gpu")]
mod video;
mod view;
mod vsync;
mod web_input;
pub use pull::Pull;
pub use web_input::adopt_web_surfaces;

pub use adapter::WindowsAdapter;
pub use dispatch::Dispatcher;
pub use late::in_callback;
pub use lingxia_view;
pub use overlay::{Overlay, Region, active_window, root_window};

thread_local! {
    /// The host thread whose input this page thread shares; 0 for none.
    static INPUT_SHARED_WITH: Cell<u32> = const { Cell::new(0) };
}

/// Shares input with the thread of the host `window` now shows in. A page made off its host
/// and moved into it keeps its own thread's input state, where its focus never becomes the
/// system's.
fn share_host_input(window: HWND) {
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    // SAFETY: window and thread queries, and input sharing between this thread and the thread
    // of the window this page is shown in.
    unsafe {
        let host = GetWindowThreadProcessId(GetAncestor(window, GA_ROOT), None);
        let mine = GetCurrentThreadId();
        let shared = INPUT_SHARED_WITH.get();
        let wanted = if host == mine { 0 } else { host };
        if wanted == shared {
            return;
        }
        if shared != 0 {
            let _ = AttachThreadInput(mine, shared, false);
        }
        let attached = wanted != 0 && AttachThreadInput(mine, wanted, true).as_bool();
        INPUT_SHARED_WITH.set(if attached { wanted } else { 0 });
    }
}

/// The embedding host's half: the lxapp page binding and the chrome around the page.
pub trait Shell: Send + Sync + 'static {
    /// A frame for `connection` reached the screen, or is kept for a window still hidden; 0 is a
    /// standalone page. False while the page waits for a frame of another connection.
    fn presented(&self, token: i64, connection: u64) -> bool;
    /// The View worker thread: what the View sends Logic for `connection`, in order.
    fn logic(
        &self,
        token: i64,
        connection: u64,
        messages: Vec<lingxia_view::session::logic::ToLogic>,
    );
    /// What became of Logic's typed state writes for `connection`.
    fn state(&self, token: i64, connection: u64, signal: lingxia_view::session::state::StateSignal);
    /// The View worker thread: a line the page's `console` wrote.
    fn console(&self, token: i64, level: log::Level, message: &str) {
        let _ = token;
        log::log!(target: "lingxia_view::console", level, "{message}");
    }
    /// Restart the Logic connection after a session failure; false when it cannot.
    fn restart(&self, token: i64, connection: u64) -> bool;
    fn recovery(&self, token: i64, failure: Option<&Failure>);
    /// A shown page owed a frame this long; see `HostEvents::frame_gap`.
    fn frame_gap(&self, token: i64, owed_ms: u64) {
        let _ = (token, owed_ms);
    }
    /// A page was shown blank this long; see `HostEvents::blank_shown`.
    fn blank_shown(&self, token: i64, blank_ms: u64) {
        let _ = (token, blank_ms);
    }
    /// Whether the recovery panel offers Back: the page has somewhere to go.
    fn can_go_back(&self, token: i64) -> bool {
        let _ = token;
        false
    }
    /// The recovery panel's Back; false when the page could not leave.
    fn go_back(&self, token: i64) -> bool {
        let _ = token;
        false
    }
    /// Host chrome text for a localizer `key`, else `fallback`.
    fn text(&self, key: &str, fallback: &str) -> String {
        let _ = key;
        fallback.to_owned()
    }
    /// The colours the host paints around this page while it is shown.
    fn host_chrome(&self, token: i64, chrome: &lingxia_view::platform::HostChrome);
    /// A top-layer dialog opened or closed.
    fn top_layer(&self, token: i64, modal: bool);
    /// Whether the host's navigation bar and tab bar show over this page on a simulated device.
    fn bars(&self, token: i64) -> [bool; 2] {
        let _ = token;
        [false, false]
    }
    /// The capsule that bar floats as on a simulated phone.
    fn tab_capsule(&self, token: i64) -> Option<TabCapsule> {
        let _ = token;
        None
    }
    /// Whether the user can get at the page in `window`; false behind a page that covers its
    /// whole window.
    fn within_reach(&self, window: isize) -> bool {
        let _ = window;
        true
    }
    /// Escape the page in `window` did not use; false when the host has no use for it either.
    fn unused_escape(&self, window: isize) -> bool {
        let _ = window;
        false
    }
    /// Alt+Left the page in `window` did not use; false when there is no page to go back to.
    fn unused_back(&self, window: isize) -> bool {
        let _ = window;
        false
    }
    /// Logical height of a `chrome: 'full'` window's top drag strip above this page on desktop.
    fn window_top_inset(&self, token: i64) -> f32 {
        let _ = token;
        0.0
    }
    /// Load authorized image bytes for the page; `done` runs once unless the
    /// returned handle is dropped first, which cancels the load.
    fn load_image(
        &self,
        token: i64,
        source: String,
        done: Box<dyn FnOnce(Result<Vec<u8>, String>) + Send>,
    ) -> Box<dyn Send>;
    /// The URL the player opens for the page's `<video src>`.
    fn video_url(&self, token: i64, source: &str) -> Result<String, String>;
    /// Writes `canvas.toImage`'s bytes as a temporary file of the page's app; answers its path.
    fn write_picture(&self, token: i64, bytes: &[u8], extension: &str) -> Result<String, String> {
        let _ = (token, bytes, extension);
        Err("VIEW_CANVAS: this host keeps no pictures".into())
    }
    /// Any thread: copies a pasted or dropped file into the page's app temp storage; answers
    /// the frame contract's `HostFile` JSON.
    fn import_file(
        &self,
        token: i64,
        source: FileSource<'_>,
        name: &str,
        mime: &str,
    ) -> Result<String, String> {
        let _ = (token, source, name, mime);
        Err("VIEW_INPUT: this host keeps no files".into())
    }
    /// Reconcile the page's embedded `<webview>` mounts; on the page's thread.
    fn sync_webviews(&self, token: i64, mounts: &[lingxia_view::scene::webview::WebViewMount]);
    /// Capture each web view for `ViewHost::webview_picture`.
    fn picture_webviews(&self, token: i64, web_ids: &[String], scale: f32);
    fn exit_webview_fullscreen(&self, token: i64, web_id: &str);
    /// What the page asks of the document in `web_id`.
    fn command_webview(&self, token: i64, web_id: &str, command: lingxia_view::WebViewCommand);
    /// Tear down every embedded `<webview>` of the page.
    fn clear_webviews(&self, token: i64);
    /// Whether a pull to refresh may begin: the page sets `pullToRefresh` in its config and is
    /// not refreshing.
    fn can_pull_refresh(&self, token: i64) -> bool;
    /// A step of a pull to refresh, for the host's indicator; a release refreshes the page.
    fn pull_refresh(&self, token: i64, pull: Pull);
}

/// A pasted or dropped file for [`Shell::import_file`]: a file on disk, or a picture's bytes.
pub enum FileSource<'a> {
    Path(&'a std::path::Path),
    Bytes(&'a [u8]),
}

/// Synchronously scales `hwnd`'s DirectComposition visual from any thread (such as the host UI
/// thread during `WM_SIZE`) before the page thread processes its queued bounds task.
pub fn sync_composition_size(hwnd: isize, width: u32, height: u32) {
    composition::set_window_size(hwnd, width, height);
}

/// Pump this thread's messages until [`quit_message_loop`] runs on it; tasks posted to the
/// thread afterwards are dropped, never run.
pub fn run_message_loop() {
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, MSG, TranslateMessage,
    };
    let mut msg = MSG::default();
    // SAFETY: the standard loop over this thread's queue; GetMessageW is 0 on WM_QUIT, -1 on
    // error.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    dispatch::Dispatcher::retire_current();
    scheme_fade::close_all();
}

/// End [`run_message_loop`] on the calling thread once the current message returns.
pub fn quit_message_loop() {
    // SAFETY: posts WM_QUIT to this thread.
    unsafe { windows::Win32::UI::WindowsAndMessaging::PostQuitMessage(0) };
}

/// The colour scheme the page's lxapp asks for; `Auto` follows the Windows app theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Auto,
    Light,
    Dark,
}

/// A simulated device (the Runner): what its pages measure, whatever size the window shows
/// them at. Lengths are the device's points.
#[derive(Clone, Debug, PartialEq)]
pub struct Simulation {
    /// The screen in its present orientation.
    pub viewport: [f32; 2],
    pub pixel_ratio: f32,
    /// System bars and cutouts: top, right, bottom, left.
    pub safe_area: [f32; 4],
    /// The host's navigation bar, below the safe area's top.
    pub navigation_bar: f32,
    /// The host's tab bar, from the screen's bottom edge to its top.
    pub tab_bar_reach: f32,
    /// System text size as a factor of the default.
    pub text_scale: f32,
    pub high_contrast: bool,
    /// Simulated physical display hinge/crease in device logical pixels, if any.
    pub hinge: Option<serde_json::Value>,
}

/// A tab bar floating over the page, centred on the simulated screen, in the device's points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabCapsule {
    pub size: [f32; 2],
    /// From the capsule to the screen's bottom edge.
    pub bottom_gap: f32,
    /// What the page pads by to clear it.
    pub reach: f32,
    /// The selected cell in the capsule: left, top, width, height.
    pub selected: Option<[f32; 4]>,
}

impl TabCapsule {
    /// What a page draws the material of, when it is `page_height` high, starts `left` points into
    /// the screen and ends at its bottom edge. Under a dialog the bar is off the page: without a
    /// shape it would draw a strip.
    fn shape(
        &self,
        screen_width: f32,
        left: f32,
        page_height: f32,
        under_dialog: bool,
        scale: f32,
    ) -> ChromeShape {
        let [width, height] = self.size;
        let top = if under_dialog {
            page_height + height
        } else {
            page_height - self.bottom_gap - height
        };
        let rect = [(screen_width - width) / 2.0 - left, top, width, height];
        ChromeShape {
            rect: rect.map(|v| v * scale),
            radius: height / 2.0 * scale,
            lens: self.selected.map(|cell| cell.map(|v| v * scale)),
            solid: false,
        }
    }
}

#[cfg(feature = "hot-swap")]
pub use lingxia_view::renderer::glass_gate::SimulatedDevice;

static SIMULATION: Mutex<Option<Simulation>> = Mutex::new(None);

/// Where a page's window sits on the simulated screen, in device points.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ScreenPlacement {
    origin: [f32; 2],
    size: [f32; 2],
    /// Edges (top, right, bottom, left) that reach the screen's own edge.
    edges: [bool; 4],
}

impl ScreenPlacement {
    /// `page` is `[left, top, width, height]` in the screen window's client pixels.
    fn new(screen: [f32; 2], page: [f32; 4], viewport: [f32; 2]) -> Option<Self> {
        let per_point = screen[0] / viewport[0];
        if !(per_point.is_finite() && per_point > 0.0) || page[2] <= 0.0 || page[3] <= 0.0 {
            return None;
        }
        // Mid device switch the window still has the old screen's shape; until it matches the
        // simulated viewport, the page measures the whole viewport.
        let near = |a: f32, b: f32| (a - b).abs() <= 1.0;
        if (screen[1] / per_point - viewport[1]).abs() > 2.0
            || page[0] < -1.0
            || page[1] < -1.0
            || page[0] + page[2] > screen[0] + 1.0
            || page[1] + page[3] > screen[1] + 1.0
        {
            return None;
        }
        Some(Self {
            origin: [page[0] / per_point, page[1] / per_point],
            size: [page[2] / per_point, page[3] / per_point],
            edges: [
                near(page[1], 0.0),
                near(page[0] + page[2], screen[0]),
                near(page[1] + page[3], screen[1]),
                near(page[0], 0.0),
            ],
        })
    }

    /// The screen's hinge in page coordinates, clipped to the page; `None` when it misses it.
    fn local_hinge(&self, hinge: &serde_json::Value) -> Option<serde_json::Value> {
        let number = |key: &str| hinge[key].as_f64().map(|v| v as f32);
        let x = number("x")? - self.origin[0];
        let y = number("y")? - self.origin[1];
        let (width, height) = (number("width")?, number("height")?);
        let [page_width, page_height] = self.size;
        let (left, top) = (x.max(0.0), y.max(0.0));
        let (right, bottom) = ((x + width).min(page_width), (y + height).min(page_height));
        // A zero-width crease crosses the page only strictly inside it, not along its edge.
        if left > right
            || top > bottom
            || left >= page_width
            || top >= page_height
            || right <= 0.0
            || bottom <= 0.0
        {
            return None;
        }
        let rounded = |v: f32| f64::from((v * 100.0).round() / 100.0);
        let mut local = hinge.clone();
        local["x"] = rounded(left).into();
        local["y"] = rounded(top).into();
        local["width"] = rounded(right - left).into();
        local["height"] = rounded(bottom - top).into();
        Some(local)
    }
}
/// Every live page, for a change that reaches them all.
static PAGES: Mutex<Vec<Live>> = Mutex::new(Vec::new());

#[derive(Clone, Copy)]
struct Live {
    token: i64,
    hwnd: isize,
    dispatcher: Dispatcher,
}

/// The window of live page `token`, on whatever thread it is.
fn window_of(token: i64) -> Option<isize> {
    let pages = PAGES.lock().unwrap_or_else(|p| p.into_inner());
    pages.iter().find(|p| p.token == token).map(|p| p.hwnd)
}

/// The thread of live page window `hwnd`.
fn dispatcher_of(hwnd: isize) -> Option<Dispatcher> {
    let pages = PAGES.lock().unwrap_or_else(|p| p.into_inner());
    (pages.iter().find(|p| p.hwnd == hwnd)).map(|p| p.dispatcher)
}

/// The last GPU attach failed. The next page still tries, unless the renderer's back-off refuses
/// it; an overlay's window is made for CPU frames, as `UpdateLayeredWindow` rejects a window
/// created with `WS_EX_NOREDIRECTIONBITMAP`.
#[cfg(feature = "gpu")]
static CPU_FALLBACK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(feature = "gpu")]
pub(crate) fn is_cpu_fallback() -> bool {
    CPU_FALLBACK.load(Ordering::Acquire)
}

fn simulation() -> Option<Simulation> {
    SIMULATION.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

/// The simulated device's viewport in points, while one is simulated.
pub fn simulated_viewport() -> Option<[f32; 2]> {
    simulation().map(|s| s.viewport)
}

/// Simulate a device for every page, or (`None`) measure the window as a desktop page does.
pub fn set_simulation(simulation: Option<Simulation>) {
    let simulation = simulation.filter(|s| {
        s.viewport.iter().all(|v| v.is_finite() && *v > 0.0)
            && s.pixel_ratio.is_finite()
            && s.pixel_ratio > 0.0
    });
    {
        let mut current = SIMULATION.lock().unwrap_or_else(|p| p.into_inner());
        if *current == simulation {
            return;
        }
        *current = simulation;
    }
    report_simulated();
}

/// The hardware the simulated device has, which decides whether its pages show glass; `None` is
/// this computer. Only a dev build can be told.
#[cfg(feature = "hot-swap")]
static SIMULATED_DEVICE: Mutex<Option<SimulatedDevice>> = Mutex::new(None);

#[cfg(feature = "hot-swap")]
pub fn set_simulated_device(device: Option<SimulatedDevice>) {
    {
        let mut current = SIMULATED_DEVICE.lock().unwrap_or_else(|p| p.into_inner());
        if *current == device {
            return;
        }
        *current = device;
    }
    report_simulated();
}

fn report_simulated() {
    let pages = PAGES.lock().unwrap_or_else(|p| p.into_inner()).clone();
    for Live {
        hwnd, dispatcher, ..
    } in pages
    {
        dispatcher.post(Box::new(move || {
            if let Some(page) = view::page_for(hwnd)
                && !page.ignores_simulation.get()
            {
                page.report();
            }
        }));
    }
}

/// Tell every live GPU page to re-sample system settings (theme, locale, time zone, clock).
pub fn broadcast_settings_changed() {
    let pages = PAGES.lock().unwrap_or_else(|p| p.into_inner()).clone();
    for Live {
        hwnd, dispatcher, ..
    } in pages
    {
        dispatcher.post(Box::new(move || {
            if let Some(page) = view::page_for(hwnd) {
                page.settings_changed();
            }
        }));
    }
}

/// A native menu is about to open in a window of the host: it takes the keys, so no page would
/// hear Space let go. On the pages' own thread the holds have ended when this returns.
pub fn end_held_keys() {
    let pages = PAGES.lock().unwrap_or_else(|p| p.into_inner()).clone();
    for Live {
        hwnd, dispatcher, ..
    } in pages
    {
        if let Some(page) = view::page_for(hwnd) {
            page.end_held_keys();
            continue;
        }
        dispatcher.post(Box::new(move || {
            if let Some(page) = view::page_for(hwnd) {
                page.end_held_keys();
            }
        }));
    }
}

/// Tell every live Windows GPU page that the system clock or time zone changed.
pub fn broadcast_time_changed() {
    let pages = PAGES.lock().unwrap_or_else(|p| p.into_inner()).clone();
    for Live {
        hwnd, dispatcher, ..
    } in pages
    {
        dispatcher.post(Box::new(move || {
            if let Some(page) = view::page_for(hwnd) {
                page.time_changed();
            }
        }));
    }
}

/// Sample Windows region settings (`timeZone`, `hourCycle`, ISO `firstWeekday`).
pub fn device_region() -> (Option<String>, String, u8) {
    (
        environment::time_zone(),
        environment::hour_cycle(),
        environment::first_weekday(),
    )
}

/// Pages coming on screen over the pages they replace, clipped until they present. Each page
/// has its own thread, so these are shared and a page hides itself on its own.
static SETTLING: Mutex<Vec<isize>> = Mutex::new(Vec::new());
/// How long a page that never presented holds the outgoing page past the reveal watchdog:
/// longer than the core takes to raise its slow-load notice.
const OVERDUE_LIMIT: std::time::Duration = std::time::Duration::from_secs(6);
/// Hidden pages left on screen until no page is settling, with their threads.
static LEAVING: Mutex<Vec<(isize, Dispatcher)>> = Mutex::new(Vec::new());

fn settling() -> MutexGuard<'static, Vec<isize>> {
    SETTLING.lock().unwrap_or_else(|p| p.into_inner())
}

/// Some page has come on screen but not yet shown a frame: it is clipped to one pixel, so
/// whatever uncovers it shows the window behind.
pub fn pages_settling() -> bool {
    let mut queue = settling();
    // SAFETY: IsWindow only reads; a page whose window is gone never settles.
    queue.retain(|&page| {
        unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(HWND(page as *mut _))) }
            .as_bool()
    });
    !queue.is_empty()
}

/// Page windows showing a frame of their own: presented, and no longer settling.
static SHOWN: Mutex<Vec<isize>> = Mutex::new(Vec::new());

fn shown() -> MutexGuard<'static, Vec<isize>> {
    SHOWN.lock().unwrap_or_else(|p| p.into_inner())
}

/// Whether the GPU page in window `hwnd` shows a frame of its own or that it failed; `None` when `hwnd` is no
/// GPU page. Any thread.
pub fn page_shown(hwnd: isize) -> Option<bool> {
    let live = PAGES
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .any(|page| page.hwnd == hwnd);
    live.then(|| shown().contains(&hwnd))
}

fn leaving() -> MutexGuard<'static, Vec<(isize, Dispatcher)>> {
    LEAVING.lock().unwrap_or_else(|p| p.into_inner())
}

/// Hide the pages left on screen for a page that settled, each on its own thread, then run
/// `reveal`: at once when they are all on this one. A page on a busy thread leaves late, so the
/// settled page waits for it rather than show beside it; past [`REVEAL_WAIT`] it shows anyway.
fn release_left(reveal: impl FnOnce() + 'static, reveal_elsewhere: Box<dyn FnOnce() + Send>) {
    let left = std::mem::take(&mut *leaving());
    let mut last_foreign = None;
    for (page, dispatcher) in left {
        if dispatcher.is_current() {
            hide_left(page);
        } else {
            if let Some((page, dispatcher)) = last_foreign.replace((page, dispatcher)) {
                Dispatcher::post(dispatcher, Box::new(move || hide_left(page)));
            }
        }
    }
    match last_foreign {
        None => reveal(),
        Some((page, dispatcher)) => {
            dispatcher.post(Box::new(move || {
                hide_left(page);
                reveal_elsewhere();
            }));
        }
    }
}

/// How long a settled page waits for the page it replaces to leave from another thread.
const REVEAL_WAIT: std::time::Duration = std::time::Duration::from_millis(300);

/// On `hwnd`'s thread: off screen unless shown again meanwhile.
fn hide_left(hwnd: isize) {
    if let Some(page) = view::page_for(hwnd)
        && !page.visible.get()
    {
        page.show_window(false);
        if !page.visible.get() {
            page.release_cpu_buffers();
        }
    }
}

pub struct Page {
    host: ViewHost<WindowsAdapter>,
    hwnd: isize,
    pub(crate) input: RefCell<view::InputState>,
    /// Physical pixels per CSS pixel the host imposes (a fit-scaled simulated device).
    scale: Cell<Option<f32>>,
    /// Measure the window directly at its desktop DPI even while the Runner simulates a mobile device.
    ignores_simulation: Cell<bool>,
    scheme: Cell<Scheme>,
    /// A presenter is bound, or its attach is pending.
    attached: Cell<bool>,
    visible: Cell<bool>,
    /// Shown clipped to one pixel until a frame of its geometry reaches the screen.
    settling: Cell<bool>,
    /// Size and corner radii from the host, device pixels.
    shape: Cell<(i32, i32, [i32; 4])>,
    /// Top-left in the parent's client area, device pixels, as `set_bounds` last placed it.
    origin: Cell<(i32, i32)>,
    /// Bumped to revoke a pending settle deadline.
    settle_epoch: Cell<u64>,
    /// Frames presented while settling.
    settle_presents: Cell<u8>,
    presented_once: Cell<bool>,
    /// A first visit settles once the core reveals it too, which waits out a busy skeleton.
    revealing: Cell<bool>,
    /// The window shows one pixel: settling, or settled and waiting for its reveal.
    clipped: Cell<bool>,
    /// The parent a host moved this page to while it stayed on screen for its replacement.
    /// Last observed visibility of the root host window, so showing a deferred host refreshes
    /// frames that were presented while the root was hidden.
    root_visible: Cell<bool>,
    left_with_window: Cell<bool>,
    parked: Cell<Option<isize>>,
    /// The window is gone (its host destroyed it).
    destroyed: Cell<bool>,
    #[cfg(feature = "gpu")]
    presenter: Arc<Presenter>,
}

/// A presenter attach running on the render thread, which must never touch a destroyed window.
#[cfg(feature = "gpu")]
#[derive(Default)]
struct Presenter {
    /// Cleared before the window goes: an attach not yet started skips, one that finishes
    /// detaches what it made.
    alive: std::sync::atomic::AtomicBool,
    running: std::sync::atomic::AtomicBool,
    /// The surface the last attach made, for a teardown its completion never reached.
    surface: std::sync::atomic::AtomicU64,
}

impl Page {
    /// A content window filling `parent`, shown, as a new WebView2 controller is: hosts move
    /// and hide it from there. Pages with the same `worker` key share one View isolate.
    pub fn new(
        token: i64,
        shell: Arc<dyn Shell>,
        worker: &str,
        logic: bool,
        parent: isize,
        scheme: Scheme,
    ) -> Result<Rc<Self>, String> {
        let (width, height) = view::client_size(parent);
        let bounds = [0, 0, width as i32, height as i32];
        Self::with_window(token, shell, worker, logic, scheme, bounds, false, || {
            view::create(parent)
        })
    }

    /// A page whose window `create` makes, placed at `[left, top, width, height]`. `see_through`
    /// is a window overlay: its frames are clear wherever the page draws nothing.
    #[allow(clippy::too_many_arguments)]
    fn with_window(
        token: i64,
        shell: Arc<dyn Shell>,
        worker: &str,
        logic: bool,
        scheme: Scheme,
        [left, top, width, height]: [i32; 4],
        see_through: bool,
        create: impl FnOnce() -> Result<isize, String>,
    ) -> Result<Rc<Self>, String> {
        lingxia_view::scene::glass::set_reduce_transparency(environment::reduce_transparency());
        lingxia_view::text::fonts::set_system_fonts(fonts::system_fonts);
        let dispatcher = Dispatcher::current()?;
        let worker = ViewWorker::shared(worker)?;
        let hwnd = create()?;
        #[cfg(feature = "gpu")]
        video::install();
        lingxia_view::audio::install_output(audio::open);
        let host = ViewHost::new(WindowsAdapter::new(token, shell, dispatcher), worker, logic);
        let _ = host.adapter().host.set(host.downgrade());
        host.adapter().hwnd.store(hwnd, Ordering::Release);
        // Known before the bounds are: they attach the window to what draws it.
        host.adapter()
            .see_through
            .store(see_through, Ordering::Relaxed);
        #[cfg(feature = "gpu")]
        if see_through && overlay::composited(hwnd) {
            *(host.adapter().target.lock()).unwrap_or_else(|p| p.into_inner()) =
                lingxia_view::renderer::surfaces::Target::Waiting;
        }
        let page = Rc::new(Self {
            host,
            hwnd,
            input: Default::default(),
            scale: Cell::new(None),
            ignores_simulation: Cell::new(false),
            scheme: Cell::new(scheme),
            attached: Cell::new(false),
            visible: Cell::new(true),
            settling: Cell::new(false),
            shape: Cell::new((0, 0, [0; 4])),
            origin: Cell::new((0, 0)),
            settle_epoch: Cell::new(0),
            settle_presents: Cell::new(0),
            presented_once: Cell::new(false),
            revealing: Cell::new(false),
            clipped: Cell::new(false),
            root_visible: Cell::new(false),
            left_with_window: Cell::new(false),
            parked: Cell::new(None),
            destroyed: Cell::new(false),
            #[cfg(feature = "gpu")]
            presenter: Arc::new(Presenter {
                alive: true.into(),
                ..Default::default()
            }),
        });
        view::register(hwnd, &page);
        file_drop::register(hwnd);
        PAGES.lock().unwrap_or_else(|p| p.into_inner()).push(Live {
            token,
            hwnd,
            dispatcher,
        });
        page.host.set_visible(true);
        page.show_window(false);
        page.set_bounds(left, top, width, height, [0; 4]);
        page.arrive();
        Ok(page)
    }

    pub fn host(&self) -> &ViewHost<WindowsAdapter> {
        &self.host
    }

    pub fn hwnd(&self) -> isize {
        self.hwnd
    }

    /// Window pixels per point of the page.
    pub fn window_scale(&self) -> f32 {
        self.shown_scale()
    }

    fn window(&self) -> HWND {
        HWND(self.hwnd as *mut _)
    }

    /// Position in the parent's client area, device pixels, clipped to corner radii
    /// `[top-left, top-right, bottom-right, bottom-left]`.
    pub fn set_bounds(&self, left: i32, top: i32, width: i32, height: i32, radii: [i32; 4]) {
        let clamped_w = width.max(0);
        let clamped_h = height.max(0);
        self.shape.set((width, height, radii));
        self.origin.set((left, top));
        composition::set_window_size(self.hwnd, clamped_w as u32, clamped_h as u32);
        // SAFETY: this thread's window.
        unsafe {
            let _ = SetWindowPos(
                self.window(),
                None,
                left,
                top,
                clamped_w,
                clamped_h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        self.apply_region();
        self.report();
        overlay::page_moved(self.hwnd);
    }

    /// The window's corners, or a single interior pixel while it settles: a window nothing of
    /// which shows is occluded and never presents.
    fn apply_region(&self) {
        let (width, height, radii) = self.shape.get();
        let region = if self.settling.get() {
            let (x, y) = (width.max(1) / 2, height.max(1) / 2);
            // SAFETY: a plain rectangular region, owned by the window once set.
            Some(unsafe { CreateRectRgn(x, y, x + 1, y + 1) })
        } else {
            corner_region(width, height, radii)
        };
        // SAFETY: this thread's window, which owns a region it is given.
        let _ = unsafe { SetWindowRgn(self.window(), region, true) };
        self.clipped.set(self.settling.get());
        if !self.settling.get() && self.presented_once.get() {
            self.mark_shown(true);
        }
    }

    /// Hides the page with the window that is its own and comes back as it was. To the page
    /// that window is stopped, not taken by another page, so a field being edited stays so.
    pub fn leave_with_window(&self) {
        self.left_with_window.set(true);
        self.host.window_visible(false);
        self.set_visible(false);
    }

    pub fn set_visible(&self, visible: bool) {
        if self.visible.replace(visible) == visible {
            return;
        }
        if visible && self.left_with_window.take() {
            self.host.window_visible(true);
        }
        self.host.set_visible(visible);
        if visible {
            leaving().retain(|(page, _)| *page != self.hwnd);
            if let Some(parent) = self.parked.take() {
                self.set_parent(parent);
            }
            self.report();
            // A page shown again before it left the screen needs no settling.
            // SAFETY: this thread's window.
            if !unsafe { IsWindowVisible(self.window()) }.as_bool() {
                self.arrive();
            }
        } else {
            self.settled();
            self.leave();
        }
    }

    /// Drops cached CPU pixel buffers (GDI frame, layered DIB, and raster scratch) when hidden
    /// or destroyed so idle/background windows hold minimal RAM.
    pub(crate) fn release_cpu_buffers(&self) {
        let adapter = self.host.adapter();
        *adapter.cpu_frame.lock().unwrap_or_else(|p| p.into_inner()) = None;
        if adapter.draws_on_cpu() {
            // The window shows nothing until the next frame, as before the first.
            self.presented_once.set(false);
        }
        layered::release(self.hwnd);
        cut_out::release(self.hwnd);
        adapter.following.lose();
        adapter.scratch.release();
    }

    /// A hidden page still draws the frame it returns to, whose pixels nobody sees.
    pub(crate) fn release_hidden_frame(&self) {
        // SAFETY: a query on this thread's window.
        if !self.visible.get() && !unsafe { IsWindowVisible(self.window()) }.as_bool() {
            self.release_cpu_buffers();
        }
    }

    fn show_window(&self, shown: bool) {
        // SAFETY: this thread's window.
        unsafe {
            let _ = ShowWindow(
                self.window(),
                if shown { SW_SHOWNOACTIVATE } else { SW_HIDE },
            );
        }
        if !shown && let Some(parent) = self.parked.take() {
            self.set_parent(parent);
        }
    }

    /// Come on screen without a flash. A frame presented while hidden is lost on showing, so
    /// the page shows clipped to one pixel, over the page it replaces, until a frame of its
    /// present geometry reaches the screen.
    fn arrive(&self) {
        // Nothing shows in a hidden window, which never presents either.
        // SAFETY: this thread's window and its top-level ancestor.
        let root_visible =
            unsafe { IsWindowVisible(GetAncestor(self.window(), GA_ROOT)) }.as_bool();
        self.root_visible.set(root_visible);
        if !root_visible {
            self.show_window(true);
            return;
        }
        // A failed page presents nothing to wait for: its recovery panel shows at once, and
        // the page it replaces leaves now rather than over it.
        if recovery::covers(self.hwnd) {
            self.show_window(true);
            self.failure_shown();
            if settling().is_empty() {
                release_left(|| {}, Box::new(|| {}));
            }
            return;
        }
        let mut queue = settling();
        if !queue.contains(&self.hwnd) {
            queue.push(self.hwnd);
        }
        drop(queue);
        self.settle_epoch.set(self.settle_epoch.get() + 1);
        self.settle_presents.set(0);
        self.settling.set(true);
        self.mark_shown(false);
        self.apply_region();
        self.show_window(true);
        // The one-pixel clip stays until the core reveals, on the core's deadlines, so what
        // the core reports shown (a blank first visit included) is what the user sees.
        self.revealing.set(true);
        self.host.reveal(self.presented_once.get());
        self.host.redraw();
    }

    /// A `width`×`height` frame at `scale` reached the screen. While settling, only frames
    /// for the window's present geometry count, and the first of those may have been drawn
    /// hidden.
    pub(crate) fn presented(&self, width: u32, height: u32, scale: f32) {
        // A hidden page's CPU frame is let go of as soon as it is drawn.
        if self.visible.get() || !self.host.adapter().draws_on_cpu() {
            self.presented_once.set(true);
        }
        if !self.settling.get() || !self.visible.get() {
            if !self.clipped.get() {
                self.mark_shown(true);
            }
            return;
        }
        let current = self
            .host
            .adapter()
            .facts
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .map(|facts| (facts.width, facts.height, facts.scale));
        if current != Some((width, height, scale)) {
            return;
        }
        let presents = self.settle_presents.get().saturating_add(1);
        self.settle_presents.set(presents);
        if presents < 2 {
            self.host.redraw();
        } else if !self.revealing.get() {
            self.settled();
        }
    }

    /// The core revealed this page. On a frame it settles once its geometry has presented too;
    /// past the core's deadline (`hold`) it shows at once, stale or blank.
    pub(crate) fn revealed(&self, hold: bool) {
        if !self.revealing.replace(false) || !self.settling.get() || !self.visible.get() {
            return;
        }
        // A page that never presented keeps its one-pixel clip over the outgoing page: its
        // window would show a blank surface. Its first frame or its recovery panel settles it.
        if hold && !self.presented_once.get() {
            return self.overdue();
        }
        if hold || self.settle_presents.get() >= 2 {
            if hold {
                log::warn!(target: "lingxia_view", "page shown before a frame of its geometry presented");
            }
            return self.settled();
        }
        self.host.redraw();
        // A frame the core saw may not reach this window's geometry (a resize in flight).
        let epoch = self.settle_epoch.get();
        let hwnd = self.hwnd;
        self.host.adapter().dispatcher.post_after(
            lingxia_view::session::host::REVEAL_DEADLINE,
            Box::new(move || {
                if let Some(page) = view::page_for(hwnd)
                    && page.settle_epoch.get() == epoch
                {
                    if page.presented_once.get() {
                        page.settled();
                    } else {
                        page.overdue();
                    }
                }
            }),
        );
    }

    /// The page has nothing to show yet, and the outgoing one stays until it does.
    fn overdue(&self) {
        log::warn!(target: "lingxia_view", "first frame overdue: the outgoing page stays");
        // Past the host's slow-load notice, a page that shows nothing still comes forward.
        let (epoch, hwnd) = (self.settle_epoch.get(), self.hwnd);
        self.host.adapter().dispatcher.post_after(
            OVERDUE_LIMIT,
            Box::new(move || {
                if let Some(page) = view::page_for(hwnd)
                    && page.settle_epoch.get() == epoch
                {
                    log::warn!(target: "lingxia_view", "page shown with no frame after {OVERDUE_LIMIT:?}");
                    page.settled();
                }
            }),
        );
    }

    /// The recovery panel now covers this page: it shows at once rather than wait for a frame.
    pub(crate) fn recovery_shown(&self) {
        if self.settling.get() && self.visible.get() {
            self.settled();
        }
    }

    /// Settling ends: the whole page shows, and once no page settles, hidden pages leave.
    fn settled(&self) {
        self.settle_epoch.set(self.settle_epoch.get() + 1);
        let done = {
            let mut queue = settling();
            queue.retain(|page| *page != self.hwnd);
            queue.is_empty()
        };
        self.revealing.set(false);
        if !self.settling.replace(false) {
            return;
        }
        if !done {
            return self.apply_region();
        }
        // Revealed once, on this thread: as soon as the pages it replaces have left, or past
        // the wait.
        let pending = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let hwnd = self.hwnd;
        let dispatcher = self.host.adapter().dispatcher;
        let reveal = {
            let pending = pending.clone();
            move || {
                if pending.swap(false, Ordering::AcqRel)
                    && let Some(page) = view::page_for(hwnd)
                {
                    page.apply_region();
                }
            }
        };
        let elsewhere = reveal.clone();
        release_left(
            reveal,
            Box::new(move || dispatcher.post(Box::new(elsewhere))),
        );
        if pending.load(Ordering::Acquire) {
            self.host.adapter().dispatcher.post_after(
                REVEAL_WAIT,
                Box::new(move || {
                    if pending.swap(false, Ordering::AcqRel)
                        && let Some(page) = view::page_for(hwnd)
                    {
                        log::debug!(target: "lingxia_view", "the replaced page left late");
                        page.apply_region();
                    }
                }),
            );
        }
    }

    /// Its failure covers this page: nobody has to wait for a frame.
    pub(crate) fn failure_shown(&self) {
        if self.visible.get() {
            self.mark_shown(true);
        }
    }

    fn mark_shown(&self, shown_now: bool) {
        let mut pages = shown();
        let known = pages.contains(&self.hwnd);
        if shown_now && !known {
            pages.push(self.hwnd);
        } else if !shown_now && known {
            pages.retain(|page| *page != self.hwnd);
        }
    }

    /// Leave the screen once no page settles over the place this one keeps. Hosts show the
    /// page replacing this one before or shortly after hiding it, so a page that never comes
    /// is not waited for long.
    fn leave(&self) {
        let hwnd = self.hwnd;
        let dispatcher = self.host.adapter().dispatcher;
        leaving().push((hwnd, dispatcher));
        dispatcher.post_after(
            std::time::Duration::from_millis(150),
            Box::new(move || {
                if settling().is_empty() {
                    leaving().retain(|(page, _)| *page != hwnd);
                    hide_left(hwnd);
                }
            }),
        );
    }

    pub fn set_parent(&self, parent: isize) {
        // A hidden page still on screen for the page replacing it is parked once it leaves.
        // SAFETY: this thread's window.
        if !self.visible.get() && unsafe { IsWindowVisible(self.window()) }.as_bool() {
            self.parked.set(Some(parent));
            return;
        }
        self.parked.set(None);
        // SAFETY: this thread's window, and a live host window to move it into.
        let current = unsafe { GetParent(self.window()) };
        // Moving a window into the parent it has drops its focus, and layout passes repeat it.
        let previous = match current {
            Ok(current) if current.0 as isize == parent => Ok(current),
            _ => unsafe { SetParent(self.window(), Some(HWND(parent as *mut _))) },
        };
        share_host_input(self.window());
        self.report();
        // A page moved on screen shows what it drew for its old parent until it presents anew.
        let moved = previous.is_ok_and(|previous| previous.0 as isize != parent);
        // SAFETY: this thread's window.
        if moved && self.visible.get() && unsafe { IsWindowVisible(self.window()) }.as_bool() {
            self.arrive();
        }
    }

    /// The window this page sits in now.
    pub fn parent_window(&self) -> isize {
        // SAFETY: this thread's window.
        unsafe { GetParent(self.window()) }.map_or(0, |parent| parent.0 as isize)
    }

    /// Move to `parent` now, as a host does before destroying the current parent: a hidden page
    /// still on screen for its replacement leaves the screen first.
    pub fn park(&self, parent: isize) {
        if !self.visible.get() {
            leaving().retain(|(page, _)| *page != self.hwnd);
            self.parked.set(None);
            // SAFETY: this thread's window.
            let _ = unsafe { ShowWindow(self.window(), SW_HIDE) };
            self.release_cpu_buffers();
        }
        self.set_parent(parent);
    }

    /// The host window moved or changed visibility: when a deferred root window becomes
    /// visible, flush the child backdrop, commit DirectComposition, and present onto the live
    /// DWM target.
    pub fn parent_position_changed(&self) {
        if self.destroyed.get() || !self.visible.get() {
            return;
        }
        // SAFETY: this thread's window and its top-level ancestor.
        let root_visible =
            unsafe { IsWindowVisible(GetAncestor(self.window(), GA_ROOT)) }.as_bool();
        let was_visible = self.root_visible.replace(root_visible);
        if root_visible && !was_visible {
            let _ = view::repaint(self.hwnd, None, false);
            composition::commit(self.hwnd);
            self.host.redraw();
        }
        // A page whose window became the frame is told of its bars only here.
        self.report();
    }

    pub fn bring_to_front(&self) {
        // SAFETY: this thread's window.
        let _ = unsafe {
            SetWindowPos(
                self.window(),
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        };
    }

    pub fn focus(&self) {
        share_host_input(self.window());
        // SAFETY: this thread's window.
        let _ = unsafe { SetFocus(Some(self.window())) };
    }

    pub fn set_scale(&self, scale: Option<f32>) {
        let scale = scale.filter(|s| s.is_finite() && *s > 0.0);
        if self.scale.replace(scale) != scale {
            self.report();
        }
    }

    /// Measure the window directly at its desktop DPI even while the Runner simulates a mobile device.
    pub fn set_ignores_simulation(&self, ignores: bool) {
        if self.ignores_simulation.replace(ignores) != ignores {
            self.report();
        }
    }

    fn effective_simulation(&self) -> Option<Simulation> {
        if self.ignores_simulation.get() {
            None
        } else {
            simulation()
        }
    }

    pub fn set_scheme(&self, scheme: Scheme) {
        if self.scheme.replace(scheme) == scheme {
            return;
        }
        // The column holds this page's last frame until it presents in the new scheme.
        let adapter = self.host.adapter();
        // SAFETY: this thread's window.
        if self.visible.get()
            && unsafe { IsWindowVisible(self.window()) }.as_bool()
            && let Ok(Some(frame)) = self.readback()
            && scheme_fade::begin(self.hwnd, frame)
        {
            adapter.scheme_cover.store(true, Ordering::Release);
            self.host.cover();
        }
        self.report();
    }

    /// The system's appearance or settings changed.
    pub fn settings_changed(&self) {
        lingxia_view::scene::glass::set_reduce_transparency(environment::reduce_transparency());
        self.report();
        // The transparency switch alone does not alter the measured environment.
        self.host.redraw_behind();
    }

    pub(crate) fn end_held_keys(&self) {
        self.host.adapter().ime.end_space();
        self.host
            .held_key(lingxia_view::interaction::view::HeldKey::End);
    }

    /// The system clock or time zone changed.
    pub fn time_changed(&self) {
        self.host.time_changed();
    }

    pub(crate) fn dark(&self) -> bool {
        match self.scheme.get() {
            Scheme::Auto => environment::system_dark(),
            Scheme::Light => false,
            Scheme::Dark => true,
        }
    }

    /// Whether the page is told high contrast: the simulated device's, else the system's.
    pub(crate) fn high_contrast(&self) -> bool {
        self.effective_simulation()
            .map_or_else(environment::high_contrast, |s| s.high_contrast)
    }

    /// Measure the window and tell the host; binds a presenter once it can.
    pub fn report(&self) {
        let (window_width, window_height) = view::client_size(self.hwnd);
        if window_width == 0 || window_height == 0 {
            return;
        }
        composition::set_window_size(self.hwnd, window_width, window_height);
        #[cfg(feature = "hot-swap")]
        {
            let device = SIMULATED_DEVICE
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone();
            self.host
                .simulate_device(device.as_ref().filter(|_| !self.ignores_simulation.get()));
        }
        let simulated = self.effective_simulation();
        let placement = simulated.as_ref().and_then(|s| self.screen_placement(s));
        let shown = self.shown_scale();
        let scale = simulated.as_ref().map_or(shown, |s| s.pixel_ratio);
        let (width, height) = match &simulated {
            Some(s) => {
                let [w, h] = placement.map_or(s.viewport, |p| p.size);
                ((w * scale).round() as u32, (h * scale).round() as u32)
            }
            None => (window_width, window_height),
        };
        // Insets and bars belong to the screen's edges; an edge inside the screen has none.
        let edges = placement.map_or([true; 4], |p| p.edges);
        let on_edge = |insets: [f32; 4]| -> [f32; 4] {
            std::array::from_fn(|i| if edges[i] { insets[i] } else { 0.0 })
        };
        let capsule = simulated.as_ref().filter(|_| edges[2]).and_then(|s| {
            let adapter = self.host.adapter();
            Some((s, adapter.shell.tab_capsule(adapter.token)?))
        });
        let modal = self.host.adapter().modal.load(Ordering::Relaxed);
        let text_scale = simulated
            .as_ref()
            .filter(|s| s.text_scale != 1.0)
            .map(|s| vec![[0.0, 0.0], [16384.0, 16384.0 * s.text_scale]]);
        let facts = DeviceFacts {
            width,
            height,
            scale,
            os: "windows".into(),
            dark: self.dark(),
            system_insets: simulated
                .as_ref()
                .map_or([0.0; 4], |s| on_edge(s.safe_area).map(|v| v * scale)),
            chrome_insets: simulated.as_ref().map_or_else(
                || {
                    let top = self
                        .host
                        .adapter()
                        .shell
                        .window_top_inset(self.host.adapter().token);
                    on_edge([top, 0.0, 0.0, 0.0]).map(|v| v * scale)
                },
                |s| {
                    let [navigation, tabs] =
                        self.host.adapter().shell.bars(self.host.adapter().token);
                    on_edge([
                        if navigation {
                            s.safe_area[0] + s.navigation_bar
                        } else {
                            0.0
                        },
                        0.0,
                        match capsule {
                            Some((_, capsule)) => capsule.reach,
                            None if tabs => s.tab_bar_reach,
                            None => 0.0,
                        },
                        0.0,
                    ])
                    .map(|v| v * scale)
                },
            ),
            keyboard: 0.0,
            locale: environment::locale(),
            fine_pointer: true,
            animation_scale: 1.0,
            reduce_motion: environment::reduce_motion(),
            high_contrast: self.high_contrast(),
            text_scale,
            hour_cycle: Some(environment::hour_cycle()),
            first_weekday: Some(environment::first_weekday()),
            time_zone: environment::time_zone(),
            hinge: simulated.as_ref().and_then(|s| {
                let hinge = s.hinge.as_ref()?;
                match placement {
                    Some(placement) => placement.local_hinge(hinge),
                    None => Some(hinge.clone()),
                }
            }),
            tab_bar: capsule.map(|(s, capsule)| {
                let left = placement.map_or(0.0, |p| p.origin[0]);
                // The window's rounding makes the page up to two points taller than the device.
                let page_height = height as f32 / scale;
                capsule.shape(s.viewport[0], left, page_height, modal, scale)
            }),
        };
        // A simulated device lays out at its own pixels; frames draw at the window's.
        let raster = simulated
            .is_some()
            .then_some(shown)
            .filter(|shown| (shown - scale).abs() > f32::EPSILON);
        let changed = {
            let mut current = self
                .host
                .adapter()
                .raster_scale
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            std::mem::replace(&mut *current, raster) != raster
        };
        self.host
            .window_covered_watched(!vsync::display_composing());
        self.measured(facts);
        if changed {
            self.host.redraw();
        }
        if !self.attached.get() && self.visible.get() {
            self.attached.set(true);
            self.attach(window_width, window_height);
        }
    }

    pub(crate) fn within_reach(&self) -> bool {
        self.host.adapter().shell.within_reach(self.hwnd)
    }

    /// Pixels per point of the page: a simulated device's ratio, else the window's.
    pub(crate) fn scale(&self) -> f32 {
        self.effective_simulation()
            .map_or_else(|| self.shown_scale(), |s| s.pixel_ratio)
    }

    /// Where this page sits on the simulated screen: its parent's client area is the screen.
    fn screen_placement(&self, simulation: &Simulation) -> Option<ScreenPlacement> {
        let (screen_width, screen_height) = view::client_size(self.parent_window());
        let (width, height, _) = self.shape.get();
        let (left, top) = self.origin.get();
        ScreenPlacement::new(
            [screen_width as f32, screen_height as f32],
            [left as f32, top as f32, width as f32, height as f32],
            simulation.viewport,
        )
    }

    /// Window pixels per point of the page.
    pub(crate) fn shown_scale(&self) -> f32 {
        if let Some(s) = self.effective_simulation() {
            // The screen sets pixels per point; a page narrower than it is narrower in points.
            let (screen_width, _) = view::client_size(self.parent_window());
            let width = if screen_width > 0 {
                screen_width
            } else {
                view::client_size(self.hwnd).0
            };
            if width > 0 {
                return width as f32 / s.viewport[0];
            }
        }
        // SAFETY: this thread's window.
        let dpi = unsafe { GetDpiForWindow(self.window()) };
        self.scale
            .get()
            .unwrap_or(if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 })
    }

    /// A position in window pixels as the page's pixels.
    pub(crate) fn page_pixels(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let factor = self.scale() / self.shown_scale();
        (x * factor, y * factor)
    }

    fn measured(&self, facts: DeviceFacts) {
        let resized = {
            let mut current = self
                .host
                .adapter()
                .facts
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            if current.as_ref() == Some(&facts) {
                return;
            }
            let resized = current.as_ref().is_none_or(|old| {
                (old.width, old.height, old.scale) != (facts.width, facts.height, facts.scale)
            });
            *current = Some(facts);
            resized
        };
        if resized {
            // A settling page waits for frames of its new geometry.
            self.settle_presents.set(0);
            self.host.surface_changed();
        } else {
            self.host.request_frame();
        }
    }

    /// Bind the content window to a presenter on the render thread; frames wait for it, then
    /// use the CPU when it fails.
    #[cfg(feature = "gpu")]
    fn attach(&self, width: u32, height: u32) {
        use lingxia_view::renderer::gpu::SurfaceSource;
        use lingxia_view::renderer::surfaces::{self, Target};
        let adapter = self.host.adapter();
        // DirectComposition does not show in a window made for `UpdateLayeredWindow`.
        if adapter.see_through.load(Ordering::Relaxed) && !overlay::composited(self.hwnd) {
            *adapter.target.lock().unwrap_or_else(|p| p.into_inner()) = Target::Unavailable;
            self.host.surface_attached();
            return;
        }
        let Some(window) = surface::Hwnd::new(self.hwnd) else {
            return;
        };
        let hwnd = self.hwnd;
        let tree = composition::tree(self.hwnd);
        let existing = adapter.gpu.load(Ordering::Acquire);
        *adapter.target.lock().unwrap_or_else(|p| p.into_inner()) = Target::Waiting;
        adapter.asked_gpu.store(true, Ordering::Release);
        let host = self.host.downgrade();
        let dispatcher = adapter.dispatcher;
        let started = std::time::Instant::now();
        let presenter = self.presenter.clone();
        presenter.running.store(true, Ordering::Release);
        render::run(move || {
            if !presenter.alive.load(Ordering::Acquire) {
                presenter.running.store(false, Ordering::Release);
                return;
            }
            let source = match tree {
                Some(tree) => SurfaceSource::Visual(tree),
                None => SurfaceSource::window(Arc::new(window)),
            };
            let attached = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                surfaces::attach(source, width, height, existing)
            }));
            if let Ok(Ok(id)) = attached
                && !presenter.alive.load(Ordering::Acquire)
            {
                surfaces::detach(id);
                presenter.running.store(false, Ordering::Release);
                return;
            }
            if let Ok(Ok(id)) = attached {
                presenter.surface.store(id, Ordering::Release);
            }
            presenter.running.store(false, Ordering::Release);
            let attached = attached.unwrap_or_else(|panic| {
                Err(panic
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| panic.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "presenter setup panicked".into()))
            });
            let ms = started.elapsed().as_millis();
            dispatcher.post(Box::new(move || {
                let Some(host) = host.upgrade() else { return };
                let adapter = host.adapter();
                let target = surfaces::landed(&adapter.gpu, &attached);
                match attached {
                    Ok(id) => {
                        // Pixels `environment` prepared for CPU frames go unused.
                        if CPU_FALLBACK.swap(false, Ordering::AcqRel) {
                            adapter.scratch.release();
                        }
                        let (record, backend) = surfaces::describe(id).unwrap_or_default();
                        adapter::log(&format!(
                            "backend={backend} surface={id} attachMs={ms} adapter={record}"
                        ));
                    }
                    Err(error) => {
                        CPU_FALLBACK.store(true, Ordering::Release);
                        adapter::log(&format!("GPU unavailable; using CPU renderer: {error}"));
                        if adapter.see_through.load(Ordering::Relaxed) {
                            overlay::reset(hwnd);
                        }
                    }
                }
                *adapter.target.lock().unwrap_or_else(|p| p.into_inner()) = target;
                host.surface_attached();
            }));
        });
    }

    #[cfg(not(feature = "gpu"))]
    fn attach(&self, _width: u32, _height: u32) {
        adapter::log("GPU disabled at build time; using CPU renderer");
        self.host.surface_attached();
    }

    #[cfg(feature = "gpu")]
    fn gpu(&self) -> u64 {
        self.host.adapter().gpu.load(Ordering::Acquire)
    }

    /// The newest frame: width, height and straight RGBA rows, from GPU or CPU scratch.
    fn readback(&self) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
        #[cfg(feature = "gpu")]
        {
            let id = self.gpu();
            if id != 0 {
                return run_pumping(CAPTURE_LIMIT, move || {
                    lingxia_view::renderer::surfaces::readback(id)
                })
                .ok_or("VIEW_SURFACE: the render thread did not answer")?;
            }
        }
        Ok(lingxia_view::renderer::cpu::PageScratch::frame(
            self.host.adapter().scratch.id(),
        ))
    }

    /// The newest frame as straight RGBA rows, from GPU or CPU scratch.
    pub fn capture_rgba(&self) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
        #[cfg(feature = "gpu")]
        {
            let id = self.gpu();
            if id != 0 {
                return run_pumping(CAPTURE_LIMIT, move || {
                    lingxia_view::renderer::surfaces::capture(id)
                })
                .ok_or("VIEW_SURFACE: the render thread did not answer")?;
            }
        }
        Ok(lingxia_view::renderer::cpu::PageScratch::capture(
            self.host.adapter().scratch.id(),
        ))
    }

    /// The newest frame as a PNG, from GPU or CPU scratch.
    pub fn screenshot_png(&self) -> Result<Option<Vec<u8>>, String> {
        #[cfg(feature = "gpu")]
        {
            let id = self.gpu();
            if id != 0 {
                return run_pumping(CAPTURE_LIMIT, move || {
                    lingxia_view::renderer::surfaces::screenshot_png(id)
                })
                .ok_or("VIEW_SURFACE: the render thread did not answer")?;
            }
        }
        lingxia_view::renderer::cpu::PageScratch::screenshot_png(self.host.adapter().scratch.id())
    }

    /// Hidden: the presenter drops its render targets; the surface keeps its last frame.
    pub fn trim_surface(&self) {
        #[cfg(feature = "gpu")]
        {
            let id = self.gpu();
            if id != 0 {
                lingxia_view::renderer::beneath::trim(id, move || {
                    render::run(move || lingxia_view::renderer::surfaces::trim(id));
                });
            }
        }
    }

    /// No attach runs against the window from now on.
    #[cfg(feature = "gpu")]
    fn retire_presenter(&self) {
        self.presenter.alive.store(false, Ordering::Release);
        pump_until(
            || !self.presenter.running.load(Ordering::Acquire),
            std::time::Duration::from_secs(5),
        );
    }

    /// Release the presenter bound to the window; the window must still exist.
    #[cfg(feature = "gpu")]
    fn release_surface(&self) {
        let current = self.host.adapter().gpu.swap(0, Ordering::AcqRel);
        let last = self.presenter.surface.swap(0, Ordering::AcqRel);
        let stale = (last != current).then_some(last);
        for surface in [Some(current), stale].into_iter().flatten() {
            if surface != 0 {
                let detached = run_pumping(std::time::Duration::from_secs(10), move || {
                    lingxia_view::renderer::surfaces::detach(surface)
                });
                if detached.is_none() {
                    log::warn!(target: "lingxia_view", "surface {surface} detach still pending after 10s");
                }
            }
        }
    }

    /// The window is being destroyed under the page: frames wait from now on.
    pub(crate) fn window_destroyed(&self) {
        if self.destroyed.replace(true) {
            return;
        }
        log::warn!(target: "lingxia_view", "GPU page window destroyed by its host");
        self.settled();
        self.mark_shown(false);
        leaving().retain(|(page, _)| *page != self.hwnd);
        view::unregister(self.hwnd);
        self.release_cpu_buffers();
        #[cfg(feature = "gpu")]
        {
            self.retire_presenter();
            *self
                .host
                .adapter()
                .target
                .lock()
                .unwrap_or_else(|p| p.into_inner()) =
                lingxia_view::renderer::surfaces::Target::Waiting;
            self.release_surface();
        }
        self.host.surface_lost();
    }
}

/// Pumps this thread's messages until `done`, at most `limit`: GPU work on the render thread
/// (creating a swap chain, presenting) can wait on the window's thread. Whether `done` held.
#[cfg(any(feature = "gpu", test))]
fn pump_until(mut done: impl FnMut() -> bool, limit: std::time::Duration) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, PostQuitMessage, TranslateMessage, WM_QUIT,
    };
    let deadline = std::time::Instant::now() + limit;
    let mut quit = None;
    while !done() && std::time::Instant::now() < deadline {
        let mut msg = MSG::default();
        // SAFETY: drains this thread's queue; a WM_QUIT seen here is posted again after.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    quit = Some(msg.wParam.0 as i32);
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    if let Some(code) = quit {
        // SAFETY: re-posts the quit this loop took.
        unsafe { PostQuitMessage(code) };
    }
    done()
}

/// How long a page's thread waits for a frame capture on the render thread.
#[cfg(feature = "gpu")]
const CAPTURE_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

/// Runs `task` on the render thread ahead of queued work, pumping this thread's messages while
/// it waits: `None` past `limit`, the task still queued or running.
#[cfg(feature = "gpu")]
fn run_pumping<T: Send + 'static>(
    limit: std::time::Duration,
    task: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let slot = Arc::new(Mutex::new(None));
    let filled = slot.clone();
    render::run_ahead(move || {
        let value = task();
        *filled.lock().unwrap_or_else(|p| p.into_inner()) = Some(value);
    });
    let taken = || slot.lock().unwrap_or_else(|p| p.into_inner()).take();
    let mut value = None;
    pump_until(
        || {
            value = value.take().or_else(taken);
            value.is_some()
        },
        limit,
    );
    value
}

impl Drop for Page {
    fn drop(&mut self) {
        lingxia_view::renderer::beneath::gone(self.host.adapter().token);
        PAGES
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .retain(|page| page.hwnd != self.hwnd);
        self.settled();
        self.mark_shown(false);
        leaving().retain(|(page, _)| *page != self.hwnd);
        view::unregister(self.hwnd);
        vsync::cancel(self.host.adapter().token);
        vsync::cancel(self.host.adapter().fling_key());
        self.host.dispose();
        // The presenter's swap chain is bound to the window: release it first.
        #[cfg(feature = "gpu")]
        {
            self.retire_presenter();
            self.release_surface();
        }
        if !self.destroyed.get() {
            // Unregistered above, the window reaches no page with its `WM_DESTROY`.
            self.release_cpu_buffers();
            view::release_window(self.window());
            // SAFETY: this thread's window, destroyed once.
            let _ = unsafe { DestroyWindow(self.window()) };
        }
    }
}

/// `width`×`height` with each corner cut to its radius; `None` when no corner is round. A
/// pixel up to half a pixel past an arc stays: the host's anti-aliased arc blends over it, and
/// the host paints everything beyond.
fn corner_region(width: i32, height: i32, radii: [i32; 4]) -> Option<HRGN> {
    use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, RGN_OR};
    if radii.iter().all(|r| *r <= 0) || width <= 0 || height <= 0 {
        return None;
    }
    let [tl, tr, br, bl] = radii.map(|r| r.clamp(0, (width / 2).min(height / 2)));
    // SAFETY: GDI regions this function owns until it hands the result back.
    unsafe {
        let top = tl.max(tr);
        let bottom = bl.max(br);
        let region = CreateRectRgn(0, top, width, height - bottom);
        // Row by row: GDI's elliptic regions fall short of their arcs on small radii.
        for y in (0..top).chain(height - bottom..height) {
            let below = height - 1 - y;
            let left = arc_inset(tl, y).max(arc_inset(bl, below));
            let right = width - arc_inset(tr, y).max(arc_inset(br, below));
            if right > left {
                let row = CreateRectRgn(left, y, right, y + 1);
                CombineRgn(Some(region), Some(region), Some(row), RGN_OR);
                let _ = DeleteObject(row.into());
            }
        }
        Some(region)
    }
}

/// Pixels cut from row `row` (counted from the corner's edge) of a corner of radius `r`: those
/// whose centres lie over half a pixel past the arc.
fn arc_inset(r: i32, row: i32) -> i32 {
    if r <= 0 || row >= r {
        return 0;
    }
    let (r, dy) = (r as f32, r as f32 - row as f32 - 0.5);
    let reach = (r + 0.5).powi(2) - dy * dy;
    (r - 0.5 - reach.max(0.0).sqrt()).ceil().max(0.0) as i32
}

#[cfg(test)]
mod corner_tests {
    use super::corner_region;
    use windows::Win32::Graphics::Gdi::{DeleteObject, PtInRegion};

    /// Every pixel whose centre lies within half a pixel past a corner's arc belongs to the
    /// page: the host paints only beyond that, so no corner pixel is left to the desktop.
    #[test]
    fn the_page_region_holds_every_pixel_up_to_half_a_pixel_past_each_arc() {
        let (width, height) = (120, 70);
        for r in [4, 6, 8, 13] {
            let region = corner_region(width, height, [r; 4]).unwrap();
            let centres = [
                (r, r),
                (width - r, r),
                (width - r, height - r),
                (r, height - r),
            ];
            for y in 0..height {
                for x in 0..width {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let near = centres.iter().any(|&(cx, cy)| {
                        let (dx, dy) = (px - cx as f32, py - cy as f32);
                        let in_corner = (dx < 0.0) == (cx == r) && (dy < 0.0) == (cy == r);
                        in_corner && (dx * dx + dy * dy).sqrt() > r as f32 + 0.5
                    });
                    // SAFETY: a region this test owns.
                    let inside = unsafe { PtInRegion(region, x, y) }.as_bool();
                    if !near {
                        assert!(inside, "r={r} ({x},{y}) left out of the page");
                    }
                }
            }
            // SAFETY: the region this test made.
            let _ = unsafe { DeleteObject(region.into()) };
        }
    }
}

#[cfg(test)]
mod placement_tests {
    use super::{ScreenPlacement, TabCapsule};
    use serde_json::json;

    // An unfolded 784 x 868 pt fold shown at 1.5 px per point.
    const SCREEN: [f32; 2] = [1176.0, 1302.0];
    const VIEWPORT: [f32; 2] = [784.0, 868.0];

    fn crease() -> serde_json::Value {
        json!({"x": 392, "y": 0, "width": 0, "height": 868, "orientation": "vertical", "posture": "flat"})
    }

    #[test]
    fn a_page_past_the_rail_sees_the_crease_at_its_own_x() {
        let main = ScreenPlacement::new(SCREEN, [84.0, 0.0, 1092.0, 1302.0], VIEWPORT).unwrap();
        assert_eq!(main.size, [728.0, 868.0]);
        assert_eq!(main.edges, [true, true, true, false]);
        let hinge = main.local_hinge(&crease()).unwrap();
        assert_eq!(
            (hinge["x"].as_f64(), hinge["height"].as_f64()),
            (Some(336.0), Some(868.0))
        );
    }

    #[test]
    fn a_window_still_shaped_like_the_previous_device_is_not_placed() {
        // A 393 x 852 phone window at 3 px/pt while the viewport is already the fold's.
        assert_eq!(
            ScreenPlacement::new([1179.0, 2556.0], [0.0, 0.0, 1179.0, 2556.0], VIEWPORT),
            None
        );
    }

    #[test]
    fn a_page_learns_a_floating_tab_bar_in_its_own_pixels() {
        let capsule = TabCapsule {
            size: [360.0, 64.0],
            bottom_gap: 21.0,
            reach: 85.0,
            selected: Some([92.0, 4.0, 88.0, 56.0]),
        };
        let shape = capsule.shape(393.0, 0.0, 842.0, false, 2.0);
        assert_eq!(shape.rect, [33.0, 1514.0, 720.0, 128.0]);
        assert_eq!(shape.radius, 64.0);
        assert_eq!(shape.lens, Some([184.0, 8.0, 176.0, 112.0]));
    }

    #[test]
    fn a_floating_tab_bar_is_off_a_page_under_a_dialog_whatever_the_window_rounds_to() {
        let capsule = TabCapsule {
            size: [360.0, 64.0],
            bottom_gap: 21.0,
            reach: 85.0,
            selected: None,
        };
        // An iPhone 15 Pro at 1.5 px per point: the page comes out taller than its 852 points.
        let page = ScreenPlacement::new([589.0, 1278.0], [0.0, 0.0, 589.0, 1278.0], [393.0, 852.0])
            .unwrap();
        let height = page.size[1];
        assert!(height > 852.0);
        let bottom = |under_dialog| {
            let [_, top, _, tall] = capsule.shape(393.0, 0.0, height, under_dialog, 1.0).rect;
            (top, top + tall)
        };
        assert_eq!(bottom(false).1, height - 21.0);
        assert!(bottom(true).0 > height);
    }

    #[test]
    fn a_crease_along_a_page_edge_does_not_cross_it() {
        let main = ScreenPlacement::new(SCREEN, [84.0, 0.0, 504.0, 1302.0], VIEWPORT).unwrap();
        let aside = ScreenPlacement::new(SCREEN, [588.0, 0.0, 588.0, 1302.0], VIEWPORT).unwrap();
        assert_eq!(main.local_hinge(&crease()), None);
        assert_eq!(aside.local_hinge(&crease()), None);
    }
}
