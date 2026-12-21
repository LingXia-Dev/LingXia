//! `PlatformAdapter` over a page's XComponent. Frames present through wgpu on the node's
//! native window on Vulkan, or rasterize on the CPU pool and are written into it (no Vulkan, or
//! a driver the crash sentinel blocks).
use crate::xcomponent::Tracked;
use crate::{Shell, accessibility, autofill, dispatch, ime, pages, surface::NativeWindow};
use lingxia_view::DisplayList;
use lingxia_view::interaction::view::{AccessibilityEffect, Dispatch, Effect};
use lingxia_view::platform::*;
#[cfg(feature = "gpu")]
use lingxia_view::renderer::gpu::{SURFACE_REFUSED, SurfaceSource};
use lingxia_view::renderer::pool::Mailbox;
#[cfg(feature = "gpu")]
use lingxia_view::renderer::surfaces::{self, Route, Target};
use lingxia_view::renderer::window_buffers::Kept;
use lingxia_view::session::host::{
    Failure, FrameSnapshot, FrameTiming, MenuTarget, TextMenu, WeakViewHost,
};
use lingxia_view::session::lifecycle::{CommitTicket, ConnectionTicket, SurfaceTicket};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// ArkUI's long-press delay.
const LONG_PRESS: Duration = Duration::from_millis(500);
/// Fling travel `LINEAR·v + QUADRATIC·v²` (vp, vp/s): fitted to ArkUI `List` under the same touches,
/// where a faster flick travels disproportionately further.
const FLING_LINEAR: f32 = 0.184;
const FLING_QUADRATIC: f32 = 1.49e-4;
/// A fling that would move less than this many device pixels in a frame stops.
const FLING_STOP: f32 = 0.5;
/// The shortest frame a fling step assumes, so a quick step does not end a fling early.
const FLING_FRAME: f32 = 1.0 / 120.0;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|p| p.into_inner())
}

struct Fling {
    region: String,
    velocity: f32,
    /// Exponential decay per second, chosen so the whole fling covers the fitted travel.
    decay: f32,
    last: Instant,
}

/// Display frames that have not ticked for this long have stopped.
#[cfg(feature = "gpu")]
const STALLED_MS: u64 = 250;

pub struct HarmonyAdapter {
    pub(crate) token: i64,
    pub(crate) shell: Arc<dyn Shell>,
    started: Instant,
    pub(crate) host: OnceLock<WeakViewHost<HarmonyAdapter>>,
    /// Display frames run for the videos of the kept frame.
    #[cfg(feature = "gpu")]
    ticking: Arc<AtomicBool>,
    /// When the last display tick ran, ms after `started`.
    #[cfg(feature = "gpu")]
    ticked: Arc<AtomicU64>,
    /// The page's latest measurement from ArkTS; the surface size overrides its extent.
    pub(crate) facts: Mutex<Option<DeviceFacts>>,
    /// The XComponent surface in device pixels, from its surface callbacks.
    size: Mutex<Option<(u32, u32)>>,
    /// A replacement node's window takes no presents until ArkUI sizes it, so it binds then.
    awaiting_size: AtomicBool,
    /// The node's top-left on screen, device pixels, for accessibility bounds.
    pub(crate) origin: Mutex<[f32; 2]>,
    /// What the next CPU frame reuses.
    pub(crate) scratch: Arc<lingxia_view::renderer::cpu::PageScratch>,
    window: Mutex<Option<Arc<NativeWindow>>>,
    /// Bumped when the window goes: an attach queued before then must not bind it.
    #[cfg(feature = "gpu")]
    windows: Arc<AtomicU64>,
    /// Bumped when the window's buffers may no longer hold the CPU frames written into them: a
    /// new window or size, a surface back on screen, a GPU presenter.
    buffers: AtomicU64,
    held: Mutex<Held>,
    raster: OnceLock<Arc<Mailbox<(DisplayList, CommitTicket)>>>,
    /// The attached GPU presenter, or 0.
    #[cfg(feature = "gpu")]
    pub(crate) gpu: AtomicU64,
    #[cfg(feature = "gpu")]
    landing: Mutex<surfaces::Landing>,
    #[cfg(feature = "gpu")]
    target: Mutex<Target>,
    images: Mutex<HashMap<u64, Box<dyn Send>>>,
    highlights: Mutex<[Option<usize>; 2]>,
    /// The text menu shown, and as ArkTS last got it.
    menu: Mutex<Option<(TextMenu, String)>>,
    modal: AtomicBool,
    fullscreen: AtomicBool,
    /// The bar-snapshot generation the last presented frame draws; 0 when none.
    chrome_snapshot: AtomicU64,
    /// The static-text selection the handles sit on: its identity, its node as frame JSON, and
    /// the handles last sent to ArkTS.
    selection: Mutex<Option<(String, String, String)>>,
    orientation: Mutex<Option<lingxia_view::scene::video::Orientation>>,
    texture: AtomicBool,
    /// A window overlay: frames are clear wherever the page draws nothing, on a texture node,
    /// which blends with what is under it.
    pub(crate) see_through: AtomicBool,
    vsync: AtomicBool,
    long_press: AtomicU64,
    claimed: AtomicBool,
    pointers: Mutex<Vec<Tracked>>,
    mouse: Mutex<crate::mouse::Mouse>,
    /// A touchpad pinch's cumulative scale at its last event; 0 when none runs.
    pinch: Mutex<f64>,
    fling: Mutex<Option<Fling>>,
}

/// The CPU frames in the window's buffers; the raster thread's.
#[derive(Default)]
struct Held {
    kept: Kept,
    /// The window shows the last CPU frame drawn as long as `HarmonyAdapter::buffers` is this.
    shown: Option<u64>,
}

/// `menu` as the frame contract's `TextMenu` JSON. The core points an editor's at the whole field;
/// the bar goes to what is selected.
fn at_selection(mut menu: TextMenu, frame: &FrameSnapshot) -> String {
    if let MenuTarget::Editor { identity } = &menu.target
        && let Some(geometry) = frame
            .frame
            .nodes
            .iter()
            .find(|node| *node.identity == **identity)
            .and_then(|node| node.input.as_ref()?.geometry.as_ref())
    {
        menu.anchor =
            crate::typing::bar_anchor(&geometry.selection, geometry.caret, geometry.content_bounds);
    }
    serde_json::to_string(&menu).unwrap_or_default()
}

impl HarmonyAdapter {
    /// The next CPU frame is written whole. Main thread, after what changed the buffers.
    fn buffers_changed(&self) {
        self.buffers.fetch_add(1, Ordering::AcqRel);
    }

    /// Handles follow a static-text selection in each presented frame, or go with it.
    fn place_handles(&self, frame: &FrameSnapshot) {
        use lingxia_view::interaction::chrome::{ChromeNode, endpoint};
        let next = frame
            .frame
            .nodes
            .iter()
            .find(|node| node.input.is_none() && node.text_selection.is_some())
            .and_then(|node| {
                let json = serde_json::to_string(node).ok()?;
                let chrome = ChromeNode::parse(&json).ok()?;
                let ends = [endpoint(&chrome, 0), endpoint(&chrome, 1)];
                let handles = serde_json::json!({
                    "identity": &*node.identity,
                    "color": frame.feedback.selection_handle,
                    "ends": ends,
                })
                .to_string();
                Some((node.identity.to_string(), json, handles))
            });
        let mut selection = lock(&self.selection);
        let sent = |s: &Option<(String, String, String)>| s.as_ref().map(|(.., h)| h.clone());
        if sent(&selection) != sent(&next) {
            let handles = sent(&next).unwrap_or_default();
            self.shell.selection_handles(self.token, &handles);
        }
        *selection = next;
    }

    /// The selection's identity and node JSON, for a handle drag.
    pub(crate) fn selection(&self) -> Option<(String, String)> {
        lock(&self.selection)
            .as_ref()
            .map(|(identity, json, _)| (identity.clone(), json.clone()))
    }

    pub(crate) fn new(token: i64, shell: Arc<dyn Shell>) -> Self {
        Self {
            token,
            shell,
            started: Instant::now(),
            host: OnceLock::new(),
            #[cfg(feature = "gpu")]
            ticking: Default::default(),
            #[cfg(feature = "gpu")]
            ticked: Default::default(),
            facts: Mutex::new(None),
            size: Mutex::new(None),
            awaiting_size: AtomicBool::new(false),
            origin: Mutex::new([0.0; 2]),
            scratch: lingxia_view::renderer::cpu::PageScratch::registered(),
            window: Mutex::new(None),
            #[cfg(feature = "gpu")]
            windows: Default::default(),
            buffers: Default::default(),
            held: Default::default(),
            raster: OnceLock::new(),
            #[cfg(feature = "gpu")]
            gpu: AtomicU64::new(0),
            #[cfg(feature = "gpu")]
            landing: Default::default(),
            // Frames wait for the first attach; a failed one falls back to the CPU.
            #[cfg(feature = "gpu")]
            target: Mutex::new(Target::Waiting),
            images: Mutex::new(HashMap::new()),
            highlights: Mutex::new([None; 2]),
            menu: Mutex::new(None),
            modal: AtomicBool::new(false),
            fullscreen: AtomicBool::new(false),
            chrome_snapshot: AtomicU64::new(0),
            selection: Mutex::new(None),
            orientation: Mutex::new(None),
            texture: AtomicBool::new(false),
            see_through: AtomicBool::new(false),
            vsync: AtomicBool::new(false),
            long_press: AtomicU64::new(0),
            claimed: AtomicBool::new(false),
            pointers: Mutex::new(Vec::new()),
            mouse: Default::default(),
            pinch: Mutex::new(0.0),
            fling: Mutex::new(None),
        }
    }

    /// Device pixels per virtual pixel, and the node's screen origin.
    pub(crate) fn placement(&self) -> (f32, [f32; 2]) {
        let scale = lock(&self.facts).as_ref().map_or(1.0, |f| f.scale);
        (scale, *lock(&self.origin))
    }

    /// The surface in device pixels, `(0, 0)` before it is measured.
    pub(crate) fn extent(&self) -> (f32, f32) {
        lock(&self.size).map_or((0.0, 0.0), |(w, h)| (w as f32, h as f32))
    }

    /// The touch pointers down on the node, in the order they went down.
    pub(crate) fn pointers(&self) -> MutexGuard<'_, Vec<Tracked>> {
        lock(&self.pointers)
    }

    pub(crate) fn mouse(&self) -> MutexGuard<'_, crate::mouse::Mouse> {
        lock(&self.mouse)
    }

    pub(crate) fn pinch(&self) -> MutexGuard<'_, f64> {
        lock(&self.pinch)
    }

    /// The core claimed the current gesture: ancestors (edge back, pull to refresh) lose it.
    pub(crate) fn claimed(&self) -> bool {
        self.claimed.load(Ordering::Relaxed)
    }

    /// A new touch sequence, its first finger down: no claim yet, no pointers tracked.
    pub(crate) fn begin_gesture(&self) {
        self.claimed.store(false, Ordering::Relaxed);
        lock(&self.pointers).clear();
    }

    /// The bar goes where the selection of `frame` is; ArkTS hears only of a change.
    fn move_menu(&self, frame: &FrameSnapshot) {
        let mut shown = lock(&self.menu);
        let Some((menu, sent)) = shown.as_mut() else {
            return;
        };
        let next = at_selection(menu.clone(), frame);
        if next != *sent {
            sent.clone_from(&next);
            drop(shown);
            self.shell.text_menu(self.token, &next);
        }
    }

    /// ArkTS closed the menu itself.
    pub(crate) fn menu_closed(&self) {
        *lock(&self.menu) = None;
    }

    fn snapshot(&self) -> Option<Arc<FrameSnapshot>> {
        self.host.get()?.upgrade()?.snapshot()
    }

    pub(crate) fn surface_created(&self, host: &pages::Host, window: NativeWindow) {
        log::debug!(target: "lingxia_view", "surface created token={}", self.token);
        let window = Arc::new(window);
        *lock(&self.window) = Some(window.clone());
        self.buffers_changed();
        if self.awaiting_size.load(Ordering::Acquire) {
            return;
        }
        // CPU attachment synchronously reads the size again through environment().
        let size = *lock(&self.size);
        if let Some((width, height)) = size {
            #[cfg(feature = "gpu")]
            attach(host, window, width, height);
            #[cfg(not(feature = "gpu"))]
            {
                window.set_geometry(width, height);
                host.surface_attached();
            }
        }
    }

    pub(crate) fn surface_resized(&self, host: &pages::Host, width: u32, height: u32) {
        log::debug!(target: "lingxia_view", "surface {width}x{height} token={}", self.token);
        *lock(&self.size) = Some((width, height));
        // A replaced node's window left its bind for this size: the presenter it suspended
        // has no surface until the new window is attached.
        #[cfg(not(feature = "gpu"))]
        self.awaiting_size.store(false, Ordering::Release);
        #[cfg(feature = "gpu")]
        let deferred = self.awaiting_size.swap(false, Ordering::AcqRel);
        if let Some(window) = lock(&self.window).clone() {
            window.set_geometry(width, height);
            self.buffers_changed();
            #[cfg(feature = "gpu")]
            {
                // A Vulkan swapchain follows the size at the next frame.
                if deferred || self.gpu.load(Ordering::Acquire) == 0 {
                    attach(host, window, width, height);
                }
                return host.surface_changed();
            }
            #[cfg(not(feature = "gpu"))]
            return host.surface_attached();
        }
        host.surface_changed();
    }

    #[cfg(feature = "gpu")]
    fn elapsed_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// The page is gone: no queued attach binds its window again; returns its presenters,
    /// including any bound but not yet handed over.
    #[cfg(feature = "gpu")]
    pub(crate) fn release_gpu(&self) -> Vec<u64> {
        self.windows.fetch_add(1, Ordering::AcqRel);
        let mut surfaces = lock(&self.landing).release();
        surfaces.push(self.gpu.swap(0, Ordering::AcqRel));
        surfaces.retain(|surface| *surface != 0);
        surfaces
    }

    /// The window goes away; its size is kept, a recreated surface usually has the same.
    pub(crate) fn surface_destroyed(&self, host: &pages::Host) {
        log::debug!(target: "lingxia_view", "surface destroyed token={}", self.token);
        if lock(&self.window).take().is_none() {
            return;
        }
        #[cfg(feature = "gpu")]
        {
            let gpu = self.gpu.load(Ordering::Acquire);
            self.windows.fetch_add(1, Ordering::AcqRel);
            // Retire this window's handovers on the render thread, after any bind
            // already configuring it. A new window can reuse the parked presenter.
            let landing = std::mem::take(&mut *lock(&self.landing));
            crate::render::run_now(move || {
                surfaces::suspend(gpu);
                for id in landing.release() {
                    if id != gpu {
                        surfaces::suspend(id);
                        surfaces::detach(id);
                    }
                }
            });
        }
        *self.mouse() = Default::default();
        host.surface_lost();
    }

    /// The page's XComponent is swapped for a new node: its window goes now, and the new one
    /// binds at the size the new node reports, not the size kept from the old one.
    pub(crate) fn node_replaced(&self, host: &pages::Host) {
        self.awaiting_size.store(true, Ordering::Release);
        self.surface_destroyed(host);
    }

    /// The node's surface came back on screen (window foregrounded, screen unlocked): its
    /// buffers may be gone, so the current frame is drawn again.
    pub(crate) fn surface_shown(&self, host: &pages::Host) {
        log::debug!(target: "lingxia_view", "surface shown token={}", self.token);
        lingxia_view::renderer::sentinel::resumed();
        host.window_visible(true);
        self.buffers_changed();
        host.redraw();
    }

    pub(crate) fn surface_hidden(&self, host: &pages::Host) {
        log::debug!(target: "lingxia_view", "surface hidden token={}", self.token);
        // A process killed while hidden did not crash in the driver.
        lingxia_view::renderer::sentinel::interrupted();
        self.keyboard_lost(host);
        host.window_visible(false);
    }

    /// The window lost the keyboard; fingers on it may go on.
    pub fn keyboard_lost(&self, host: &pages::Host) {
        *self.mouse() = Default::default();
        ime::end_space(self.token);
        host.keyboard_lost();
    }

    /// A display frame: step any fling, run the requested vsync. `display` is the refresh
    /// this frame shows on and the refresh period, in monotonic nanoseconds.
    pub(crate) fn display_frame(&self, host: &pages::Host, display: Option<(i64, i64)>) {
        if self.step_fling(host) {
            crate::xcomponent::request_frame(self.token);
        }
        if self.vsync.swap(false, Ordering::AcqRel) {
            match display {
                Some((present, period)) => host.vsync_at(
                    (present - crate::xcomponent::monotonic_ns()) / 1000,
                    (period / 1000) as u64,
                ),
                None => host.vsync(),
            }
        }
    }

    fn step_fling(&self, host: &pages::Host) -> bool {
        let mut fling = lock(&self.fling);
        let Some(state) = fling.as_mut() else {
            return false;
        };
        let now = Instant::now();
        let dt = now.duration_since(state.last).as_secs_f32();
        state.last = now;
        let delta = state.velocity * dt;
        state.velocity *= (-state.decay * dt).exp();
        let moved = host.scroll_by(&state.region, delta);
        if !moved || state.velocity.abs() * dt.max(FLING_FRAME) < FLING_STOP {
            *fling = None;
            return false;
        }
        true
    }

    fn highlight(&self, which: usize, node: Option<usize>, frame: Option<&FrameSnapshot>) {
        lock(&self.highlights)[which] = node;
        let shape = node
            .zip(frame)
            .and_then(|(index, frame)| {
                let node = serde_json::to_string(frame.frame.nodes.get(index)?).ok()?;
                lingxia_view::interaction::chrome::feedback_shape(
                    &lingxia_view::interaction::chrome::ChromeNode::parse(&node).ok()?,
                )
            })
            .unwrap_or_default();
        let style = frame.map(|f| f.feedback);
        let (color, width) = match (which, style) {
            (0, Some(style)) => (style.press_overlay, 0.0),
            (_, Some(style)) => (style.focus_ring, style.focus_ring_width),
            (_, None) => (0, 0.0),
        };
        let flat: Vec<f32> = shape.into_iter().flatten().collect();
        self.shell
            .feedback(self.token, which == 1, &flat, color, width);
    }

    #[cfg(feature = "gpu")]
    fn route(&self) -> Route {
        surfaces::route(self.gpu.load(Ordering::Acquire), *lock(&self.target))
    }

    pub(crate) fn wants_texture(&self) -> bool {
        self.texture.load(Ordering::Acquire) || self.see_through.load(Ordering::Relaxed)
    }
}

/// Bind `window` to a GPU presenter on the render thread; frames wait for it, then use
/// the CPU when it fails.
#[cfg(feature = "gpu")]
fn attach(host: &pages::Host, window: Arc<NativeWindow>, width: u32, height: u32) {
    attach_after(host, window, width, height, 0);
}

/// Binds a window refused (still rotating, or its previous surface not yet let go) again this
/// many times, waiting longer each time, on a timer thread rather than the main or render one.
#[cfg(feature = "gpu")]
const SURFACE_RETRIES: u32 = 6;

#[cfg(feature = "gpu")]
fn attach_after(
    host: &pages::Host,
    window: Arc<NativeWindow>,
    width: u32,
    height: u32,
    refused: u32,
) {
    let adapter = host.adapter();
    let existing = adapter.gpu.load(Ordering::Acquire);
    let transparent = adapter.wants_texture();
    *lock(&adapter.target) = Target::Waiting;
    let windows = adapter.windows.clone();
    let seen = windows.load(Ordering::Acquire);
    let landing = lock(&adapter.landing).clone();
    let host = host.downgrade();
    crate::render::run(move || {
        // The window went while this waited; binding it would swap into a dead window.
        if windows.load(Ordering::Acquire) != seen {
            return;
        }
        let attached = surfaces::attach(
            SurfaceSource::window(Arc::new(SharedWindow(window.clone())))
                .with_transparent(transparent),
            width,
            height,
            existing,
        );
        if let Err(error) = &attached
            && error.starts_with(SURFACE_REFUSED)
        {
            if refused < SURFACE_RETRIES {
                log::debug!(target: "lingxia_view", "{error}; binding again (attempt {})", refused + 1);
                retry(host, window, refused + 1);
            } else {
                // The CPU path does not present on every device: the page keeps its last
                // frame and binds again at the window's next size or surface callback.
                log::warn!(target: "lingxia_view", "{error}; refused {} times over {} ms, waiting for the window to change", refused + 1, refusal_ms(refused));
            }
            return;
        }
        if let Ok(id) = attached
            && !landing.bound(id)
        {
            return;
        }
        dispatch::post_main(Box::new(move || {
            // A destroyed window already retired its pending bindings. A late
            // result must never suspend or replace the next window's presenter.
            if windows.load(Ordering::Acquire) != seen {
                return;
            }
            if let Ok(id) = attached
                && !landing.take(id)
            {
                return;
            }
            let Some(host) = host.upgrade() else { return };
            let adapter = host.adapter();
            // A resize's attach can overtake the first one: the newer presenter wins.
            *lock(&adapter.target) = surfaces::landed(&adapter.gpu, &attached);
            adapter.buffers_changed();
            match &attached {
                Ok(id) => {
                    let (record, backend) = surfaces::describe(*id).unwrap_or_default();
                    if refused > 0 {
                        log::warn!(target: "lingxia_view", "VIEW_SURFACE: the window took a surface after {refused} refusals over {} ms", refusal_ms(refused));
                    }
                    log::info!(target: "lingxia_view", "backend={backend} surface={id} adapter={record}");
                }
                Err(error) => {
                    log::warn!(target: "lingxia_view", "GPU unavailable; using CPU renderer: {error}");
                }
            }
            host.surface_attached();
        }));
    });
}

/// The pause before bind attempt `refused` (1-based): 32 ms doubling to about a second.
#[cfg(feature = "gpu")]
fn pause_ms(refused: u32) -> u64 {
    16 << refused
}

/// The time paused across the first `refused` retries.
#[cfg(feature = "gpu")]
fn refusal_ms(refused: u32) -> u64 {
    (1..=refused).map(pause_ms).sum()
}

/// Binds `window` again after a pause, at the page's size then, unless the page or its window
/// went meanwhile. The last presented frame stays up until then.
#[cfg(feature = "gpu")]
fn retry(host: WeakViewHost<HarmonyAdapter>, window: Arc<NativeWindow>, refused: u32) {
    let pause = Duration::from_millis(pause_ms(refused));
    std::thread::spawn(move || {
        std::thread::sleep(pause);
        dispatch::post_main(Box::new(move || {
            let Some(host) = host.upgrade() else { return };
            let adapter = host.adapter();
            let current = lock(&adapter.window)
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, &window));
            if let (true, Some((width, height))) = (current, *lock(&adapter.size)) {
                attach_after(&host, window, width, height, refused);
            }
        }));
    });
}

/// The retained window, shared between the CPU blit and the GPU surface.
#[cfg(feature = "gpu")]
struct SharedWindow(Arc<NativeWindow>);

#[cfg(feature = "gpu")]
impl raw_window_handle::HasWindowHandle for SharedWindow {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        self.0.window_handle()
    }
}

#[cfg(feature = "gpu")]
impl raw_window_handle::HasDisplayHandle for SharedWindow {
    fn display_handle(
        &self,
    ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        self.0.display_handle()
    }
}

pub enum Frame {
    /// Drawn on the render thread while the worker goes on; presented there too.
    #[cfg(feature = "gpu")]
    Gpu {
        surface: u64,
        revision: u64,
        drawn: Arc<crate::render::Drawn>,
    },
    /// Rasterized off the View worker when presented.
    Cpu(Box<DisplayList>, CommitTicket),
}

impl Presenter for HarmonyAdapter {
    type Frame = Frame;

    fn prepare(
        &self,
        mut display: DisplayList,
        _: SurfaceTicket,
        generation: CommitTicket,
    ) -> Result<Option<Frame>, String> {
        if self.see_through.load(Ordering::Relaxed) {
            #[cfg(feature = "gpu")]
            lingxia_view::renderer::beneath::see_through(
                &mut display,
                self.token,
                self.gpu.load(Ordering::Acquire),
                |id| surfaces::presenter(id).ok().flatten(),
            );
            #[cfg(not(feature = "gpu"))]
            display.set_see_through();
        } else {
            #[cfg(feature = "gpu")]
            lingxia_view::renderer::beneath::presents(self.token, self.gpu.load(Ordering::Acquire));
        }
        #[cfg(feature = "gpu")]
        {
            match self.route() {
                Route::Wait => Ok(None),
                Route::Gpu(surface) => Ok(Some(Frame::Gpu {
                    surface,
                    revision: generation.get(),
                    drawn: crate::render::draw(
                        crate::render::SURFACES,
                        surface,
                        generation.get(),
                        display,
                    ),
                })),
                Route::Cpu => Ok(Some(Frame::Cpu(Box::new(display), generation))),
            }
        }
        #[cfg(not(feature = "gpu"))]
        {
            Ok(Some(Frame::Cpu(Box::new(display), generation)))
        }
    }

    #[cfg(feature = "gpu")]
    fn on_cpu(&self) -> bool {
        self.route() == Route::Cpu
    }

    fn overlay(&self) -> Option<i64> {
        self.see_through
            .load(Ordering::Relaxed)
            .then_some(self.token)
    }

    fn metrics(&self, frame: &Frame) -> Option<serde_json::Value> {
        Some(match frame {
            #[cfg(feature = "gpu")]
            Frame::Gpu { .. } => {
                serde_json::json!({"renderer": "sparse-strips", "renderThread": true})
            }
            Frame::Cpu(..) => serde_json::json!({"backend": "vello-cpu"}),
        })
    }

    fn present(&self, frame: Frame) -> Result<bool, String> {
        match frame {
            #[cfg(feature = "gpu")]
            Frame::Gpu {
                surface,
                revision,
                drawn,
            } => {
                let Some(host) = self.host.get().cloned() else {
                    return Ok(false);
                };
                let ticking = self.ticking.clone();
                // A tick on a hidden window runs nothing and leaves `ticking` set: frames that
                // stopped that way restart on the next present.
                let stalled = self
                    .elapsed_ms()
                    .saturating_sub(self.ticked.load(Ordering::Acquire))
                    > STALLED_MS;
                crate::render::present(surface, revision, drawn, true, move |shown, gpu| {
                    let Some(strong) = host.upgrade() else { return };
                    // The first frame that draws video starts display frames for its players.
                    if surfaces::keeps_video(surface)
                        && (!ticking.swap(true, Ordering::AcqRel) || stalled)
                    {
                        let weak = host.clone();
                        strong.adapter().post(Box::new(move || {
                            if let Some(host) = weak.upgrade() {
                                host.tick();
                            }
                        }));
                    }
                    let host = strong;
                    match shown {
                        Ok(shown) => host.deferred_drawn(CommitTicket::new(revision), shown, gpu),
                        Err(error) => {
                            host.deferred_presented(CommitTicket::new(revision), false);
                            host.fail(error);
                        }
                    }
                });
                Ok(true)
            }
            Frame::Cpu(display, generation) => {
                let Some(host) = self.host.get().cloned() else {
                    return Ok(false);
                };
                self.raster
                    .get_or_init(|| {
                        Mailbox::new(move |(display, generation)| {
                            host.draw_deferred(generation, |host| {
                                rasterize(host, display, generation)
                            })
                        })
                    })
                    .submit((*display, generation));
                Ok(true)
            }
        }
    }

    fn deferred(&self, _: &Frame) -> bool {
        true
    }

    fn release_transient(&self) {
        self.scratch.release();
        #[cfg(feature = "gpu")]
        {
            let surface = self.gpu.load(Ordering::Acquire);
            if surface != 0 {
                // A late draw can refill caches after the page hides. Look up the presenter
                // after queued draws: teardown can overtake this job and detach it first.
                crate::render::run(move || {
                    if let Ok(Some(presenter)) = surfaces::presenter(surface) {
                        lock(&presenter).release_transient();
                    }
                });
            }
        }
    }
}

/// Raster thread: native window buffers take writes from any thread, so the frame goes
/// straight in. Every frame is reported once, shown or dropped.
fn rasterize(host: &WeakViewHost<HarmonyAdapter>, display: DisplayList, generation: CommitTicket) {
    let Some(host) = host.upgrade() else {
        return;
    };
    let adapter = host.adapter();
    let (epoch, mut scratch) = adapter.scratch.take();
    let mut held = lock(&adapter.held);
    // Read before drawing: buffers that change meanwhile make the next frame whole again.
    let buffers = adapter.buffers.load(Ordering::Acquire);
    let shown_before = held.shown.take() == Some(buffers);
    // A page shown again with nothing new: its window still shows this frame.
    if shown_before && scratch.unchanged(&display) {
        held.shown = Some(buffers);
        adapter.scratch.put(epoch, scratch);
        return host.deferred_presented(generation, true);
    }
    let started = Instant::now();
    let frame = match display.rasterize_with(&mut scratch) {
        Ok(frame) => frame,
        Err(error) => {
            host.adapter().scratch.put(epoch, scratch);
            host.deferred_presented(generation, false);
            return host.fail(error);
        }
    };
    let raster_us = started.elapsed().as_micros();
    let started = Instant::now();
    // Only a window that showed the previous frame can keep what did not change.
    let change = frame.damage.filter(|_| shown_before);
    let written = if change.is_some_and(|[x0, y0, x1, y1]| x0 >= x1 || y0 >= y1) {
        Some(0)
    } else {
        if !shown_before {
            held.kept.forget();
        }
        held.kept.begin(change);
        let window = lock(&adapter.window).clone();
        window.and_then(|window| {
            crate::surface::blit(
                &window,
                frame.pixels.data_as_u8_slice(),
                u32::from(frame.pixels.width()),
                u32::from(frame.pixels.height()),
                &mut held.kept,
            )
        })
    };
    if written.is_some() {
        held.shown = Some(buffers);
    }
    log::debug!(
        target: "lingxia_view",
        "CPU_PRESENT generation={} rasterUs={raster_us} presentUs={} bytes={written:?} damage={:?}",
        generation.get(),
        started.elapsed().as_micros(),
        frame.damage,
    );
    host.deferred_presented(generation, written.is_some());
    scratch.recycle(frame.pixels);
    adapter.scratch.put(epoch, scratch);
}

impl FrameScheduler for HarmonyAdapter {
    fn request_vsync(&self) {
        self.vsync.store(true, Ordering::Release);
        crate::xcomponent::request_frame(self.token);
    }

    fn tick(&self) -> bool {
        #[cfg(feature = "gpu")]
        {
            self.ticked.store(self.elapsed_ms(), Ordering::Release);
            let ticking = surfaces::tick(self.gpu.load(Ordering::Acquire));
            self.ticking.store(ticking, Ordering::Release);
            ticking
        }
        #[cfg(not(feature = "gpu"))]
        {
            false
        }
    }
}

impl MainThread for HarmonyAdapter {
    fn post(&self, task: Task) {
        dispatch::post_main(task);
    }
    fn post_after(&self, delay: Duration, task: Task) {
        dispatch::post_after(delay, task);
    }
}

impl EnvironmentSource for HarmonyAdapter {
    fn environment(&self) -> Option<FrameEnvironment> {
        let mut facts = lock(&self.facts).clone()?;
        if let Some((width, height)) = *lock(&self.size) {
            (facts.width, facts.height) = (width, height);
        }
        let environment = facts.environment()?;
        #[cfg(feature = "gpu")]
        let cpu = *lock(&self.target) == Target::Unavailable;
        #[cfg(not(feature = "gpu"))]
        let cpu = true;
        if cpu {
            self.scratch.prepare(environment.width, environment.height);
        }
        Some(environment)
    }
}

impl ImageProvider for HarmonyAdapter {
    fn fetch(&self, id: u64, source: &str) {
        let Some(host) = self.host.get().cloned() else {
            return;
        };
        let finished = Arc::new(AtomicBool::new(false));
        let done = {
            let finished = finished.clone();
            Box::new(move |result: Result<Vec<u8>, String>| {
                finished.store(true, Ordering::Release);
                if let Some(host) = host.upgrade() {
                    lock(&host.adapter().images).remove(&id);
                    host.image_loaded(id, result);
                }
            })
        };
        let handle = self.shell.load_image(self.token, source.into(), done);
        // A loader may finish synchronously; then there is nothing left to cancel.
        if !finished.load(Ordering::Acquire) {
            lock(&self.images).insert(id, handle);
        }
    }
    fn cancel(&self, id: u64) {
        let handle = lock(&self.images).remove(&id);
        drop(handle);
    }
    fn picture_writer(&self) -> Option<lingxia_view::platform::PictureWriter> {
        let (shell, token) = (self.shell.clone(), self.token);
        Some(Arc::new(move |bytes: &[u8], extension: &str| {
            shell.write_picture(token, bytes, extension)
        }))
    }
    fn video_resolver(&self) -> Option<lingxia_view::scene::video::VideoResolver> {
        let (shell, token) = (self.shell.clone(), self.token);
        Some(Arc::new(move |source: &str| {
            let url = shell.video_url(token, source)?;
            #[cfg(feature = "gpu")]
            if lingxia_view::hls::is_playlist(&url) && !crate::video::has_manifest(&url) {
                read_manifest(&*shell, token, &url);
            }
            Ok(url)
        }))
    }
}

/// Playlist reads in flight by URL; dropping a handle cancels its read.
#[cfg(feature = "gpu")]
static MANIFEST_READS: std::sync::LazyLock<Mutex<HashMap<String, Box<dyn Send>>>> =
    std::sync::LazyLock::new(Default::default);

/// Reads `url`'s master playlist under the page's authority, so its player can list and pin
/// renditions. A failed read is retried at the next resolve.
#[cfg(feature = "gpu")]
fn read_manifest(shell: &dyn Shell, token: i64, url: &str) {
    if lock(&MANIFEST_READS).contains_key(url) {
        return;
    }
    let finished = Arc::new(AtomicBool::new(false));
    let done = {
        let (url, finished) = (url.to_owned(), finished.clone());
        Box::new(move |result: Result<Vec<u8>, String>| {
            finished.store(true, Ordering::Release);
            match result {
                Ok(bytes) => crate::video::store_manifest(&url, &String::from_utf8_lossy(&bytes)),
                // The error may repeat the address, which often carries a token.
                Err(_) => log::debug!(target: "lingxia_view", "a video playlist could not be read"),
            }
            let handle = lock(&MANIFEST_READS).remove(&url);
            drop(handle);
        })
    };
    let handle = shell.load_image(token, url.to_owned(), done);
    if !finished.load(Ordering::Acquire) {
        lock(&MANIFEST_READS).insert(url.to_owned(), handle);
        // The read may have finished between the check and the insert.
        if finished.load(Ordering::Acquire) {
            let handle = lock(&MANIFEST_READS).remove(url);
            drop(handle);
        }
    }
}

impl AccessibilitySink for HarmonyAdapter {
    fn announce(&self, events: &[AccessibilityEffect]) {
        if let Some(provider) = pages::provider(self.token) {
            accessibility::announce(provider, events);
        }
    }
    fn clicked(&self) {}
}

impl InputMethod for HarmonyAdapter {
    fn reconcile(&self, frame: &FrameSnapshot) {
        ime::reconcile(self.token, frame, *lock(&self.origin));
        autofill::reconcile(self.token, frame, &*self.shell);
    }
    fn focus(&self, editor: &Dispatch, frame: &FrameSnapshot) {
        let Dispatch::Editor {
            node,
            commit,
            point,
            word,
            ..
        } = editor
        else {
            return;
        };
        if let Some(node) = frame.frame.nodes.get(*node) {
            ime::focus_editor(self.token, &node.identity, commit.get(), *point, *word);
        }
    }
    fn autofill_ended(&self) {
        self.shell.autofill_ended(self.token);
    }
    fn activation(&self) {
        ime::disconnect(self.token);
    }
    fn reset(&self) {
        ime::reset(self.token);
        autofill::reset(self.token);
    }
    fn hold_input(&self, hold: Hold) {
        ime::hold(self.token, hold);
    }
    fn editor_key_left(&self, _: lingxia_view::interaction::view::Key) {
        ime::key_left(self.token);
    }
    fn edit_text(&self, node: usize, text: Option<&str>, start: i32, end: i32) -> EditOutcome {
        let Some(frame) = self.snapshot() else {
            return EditOutcome::NotReady;
        };
        ime::edit_text(self.token, &frame, node, text, start, end)
    }
}

impl Feedback for HarmonyAdapter {
    fn apply(&self, effects: &[Effect]) {
        for effect in effects {
            match effect {
                // A node with a pressed style repaints itself.
                Effect::Press {
                    node,
                    styled: false,
                    ..
                } => self.highlight(0, Some(*node), self.snapshot().as_deref()),
                Effect::Press { .. } | Effect::ClearPress => self.highlight(0, None, None),
                Effect::FocusRing { node, .. } => {
                    self.highlight(1, Some(*node), self.snapshot().as_deref())
                }
                Effect::ClearFocusRing => self.highlight(1, None, None),
                Effect::Haptic { pulse } => self.shell.haptic(self.token, *pulse),
                Effect::Claim { .. } => self.claimed.store(true, Ordering::Relaxed),
                Effect::ArmLongPress => {
                    let armed = self.long_press.fetch_add(1, Ordering::AcqRel) + 1;
                    let host = self.host.get().cloned();
                    dispatch::post_after(
                        LONG_PRESS,
                        Box::new(move || {
                            let Some(host) = host.and_then(|h| h.upgrade()) else {
                                return;
                            };
                            if host.adapter().long_press.load(Ordering::Acquire) == armed {
                                host.long_press();
                            }
                        }),
                    );
                }
                Effect::CancelLongPress => {
                    self.long_press.fetch_add(1, Ordering::AcqRel);
                }
                Effect::Fling {
                    region, velocity, ..
                } => {
                    let speed = velocity.abs() / self.placement().0;
                    *lock(&self.fling) = Some(Fling {
                        region: region.clone(),
                        velocity: *velocity,
                        decay: 1.0 / (FLING_LINEAR + FLING_QUADRATIC * speed),
                        last: Instant::now(),
                    });
                    crate::xcomponent::request_frame(self.token);
                }
                Effect::StopFling => *lock(&self.fling) = None,
                Effect::Clicked => {}
                // The host runs these itself.
                Effect::Redraw
                | Effect::Dispatch
                | Effect::Number
                | Effect::Accessibility(_)
                | Effect::EditText { .. } => {}
            }
        }
    }
}

impl HostEvents for HarmonyAdapter {
    fn loaded(&self) {
        self.shell.loaded(self.token);
    }
    fn presented(&self, frame: &FrameSnapshot, timing: &FrameTiming) {
        let modal = frame.metrics.top_layer_open;
        if self.modal.swap(modal, Ordering::Relaxed) != modal {
            self.shell.top_layer(self.token, modal);
        }
        let fullscreen = frame.metrics.video_fullscreen;
        if self.fullscreen.swap(fullscreen, Ordering::Relaxed) != fullscreen {
            self.shell.video_fullscreen(self.token, fullscreen);
        }
        // The host hides a bar only once a frame on screen draws its snapshot.
        let chrome = frame.metrics.chrome_snapshot;
        if self.chrome_snapshot.swap(chrome, Ordering::Relaxed) != chrome {
            self.shell.chrome_snapshot(self.token, chrome);
        }
        self.place_handles(frame);
        self.move_menu(frame);
        let orientation = frame.metrics.video_orientation;
        if std::mem::replace(&mut *lock(&self.orientation), orientation) != orientation {
            self.shell.video_orientation(self.token, orientation);
        }
        let highlights = *lock(&self.highlights);
        for (which, node) in highlights.into_iter().enumerate() {
            if node.is_some() {
                self.highlight(which, node, Some(frame));
            }
        }
        if log::log_enabled!(target: "lingxia_view", log::Level::Debug) {
            let metrics = frame.reported();
            log::debug!(
                target: "lingxia_view",
                "present token={} generation={} size={}x{} workerMs={} nodes={} metrics={metrics}",
                self.token,
                frame.generation.get(),
                frame.width,
                frame.height,
                timing.worker_us / 1000,
                frame.frame.nodes.len(),
            );
        }
        let connection = self
            .host
            .get()
            .and_then(WeakViewHost::upgrade)
            .map_or(0, |host| host.lifecycle().connection().get());
        self.shell.presented(self.token, connection);
    }
    fn logic(
        &self,
        connection: ConnectionTicket,
        messages: Vec<lingxia_view::session::logic::ToLogic>,
    ) {
        self.shell.logic(self.token, connection.get(), messages);
    }
    fn state(
        &self,
        connection: ConnectionTicket,
        signal: lingxia_view::session::state::StateSignal,
    ) {
        self.shell.state(self.token, connection.get(), signal);
    }
    fn restart(&self, connection: ConnectionTicket) -> bool {
        self.shell.restart(self.token, connection.get())
    }
    fn recovery(&self, failure: Option<&Failure>) {
        self.shell.recovery(self.token, failure);
    }
    fn frame_gap(&self, owed: std::time::Duration) {
        self.shell.frame_gap(self.token, owed.as_millis() as u64);
    }
    fn blank_shown(&self, blank: std::time::Duration) {
        self.shell.blank_shown(self.token, blank.as_millis() as u64);
    }
    fn write_clipboard(&self, content: &ClipboardContent, done: ClipboardDone) {
        // What is typed waits behind a cut.
        let [done, late] = done.split();
        dispatch::post_after(crate::ime::CLIPBOARD, Box::new(move || late.tell(false)));
        self.shell.copy(
            &content.text,
            content.html.as_deref(),
            Box::new(|written| done.tell(written)),
        );
    }
    fn text_menu(&self, menu: Option<&TextMenu>) {
        let shown = menu.cloned().zip(self.snapshot());
        let shown = shown.map(|(menu, frame)| (menu.clone(), at_selection(menu, &frame)));
        let json = shown.as_ref().map_or("", |(_, json)| json).to_owned();
        if shown.is_some() && lock(&self.menu).is_none() {
            ime::end_space(self.token);
        }
        *lock(&self.menu) = shown;
        self.shell.text_menu(self.token, &json);
    }
    fn cursor(&self, cursor: Option<lingxia_view::interaction::cursor::Cursor>) {
        self.shell
            .cursor(self.token, cursor.map_or("", |cursor| cursor.name()));
    }
    fn revealed(&self, hold_surface: bool) {
        self.shell.revealed(self.token, hold_surface);
    }
    fn uncover(&self) {
        self.shell.uncover(self.token);
    }
    fn host_chrome(&self, chrome: &HostChrome) {
        self.shell.host_chrome(self.token, chrome);
    }
    fn warn(&self, message: &str) {
        log::warn!(target: "lingxia_view", "{message}");
    }
    fn console(&self, level: log::Level, message: &str) {
        self.shell.console(self.token, level, message);
    }
    fn debug(&self, message: &str) {
        log::debug!(target: "lingxia_view", "{message}");
    }
    fn sync_webviews(&self, mounts: &[lingxia_view::scene::webview::WebViewMount]) {
        #[cfg(feature = "gpu")]
        let gpu_unavailable = *lock(&self.target) == Target::Unavailable;
        #[cfg(not(feature = "gpu"))]
        let gpu_unavailable = true;
        if gpu_unavailable && let Some(host) = self.host.get().and_then(WeakViewHost::upgrade) {
            host.refuse_webviews(
                mounts,
                lingxia_view::WebViewFailure::Unsupported,
                "GPU composition is unavailable on this device",
            );
            return;
        }
        let want_texture = !mounts.is_empty();
        if self.texture.swap(want_texture, Ordering::AcqRel) != want_texture {
            let token = self.token;
            dispatch::post_main(Box::new(move || pages::rebind_node(token)));
        }
        self.shell.sync_webviews(self.token, mounts);
    }
    fn picture_webviews(&self, web_ids: &[String], scale: f32) {
        self.shell.picture_webviews(self.token, web_ids, scale);
    }
    fn exit_webview_fullscreen(&self, web_id: &str) {
        self.shell.exit_webview_fullscreen(self.token, web_id);
    }
    fn command_webview(&self, web_id: &str, command: lingxia_view::WebViewCommand) {
        self.shell.command_webview(self.token, web_id, command);
    }
    fn shows_video(&self) -> bool {
        #[cfg(not(feature = "gpu"))]
        {
            false
        }
        #[cfg(feature = "gpu")]
        {
            *lock(&self.target) != Target::Unavailable
        }
    }
    fn clear_webviews(&self) {
        if self.texture.swap(false, Ordering::AcqRel) {
            let token = self.token;
            dispatch::post_main(Box::new(move || pages::rebind_node(token)));
        }
        self.shell.clear_webviews(self.token);
    }
}

impl Clock for HarmonyAdapter {
    fn now(&self) -> Duration {
        self.started.elapsed()
    }
}
