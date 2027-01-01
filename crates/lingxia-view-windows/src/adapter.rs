//! `PlatformAdapter` over a page's content window. Frames present through wgpu on the window,
//! or rasterize on the CPU pool and reach it as pixels for `WM_PAINT`.
use crate::Shell;
use crate::dispatch::Dispatcher;
use lingxia_view::DisplayList;
use lingxia_view::interaction::view::{AccessibilityEffect, Dispatch, Effect};
use lingxia_view::platform::*;
use lingxia_view::renderer::change::{Change, Following};
use lingxia_view::renderer::pool::Mailbox;
#[cfg(feature = "gpu")]
use lingxia_view::renderer::surfaces::{self, Route, Target};
use lingxia_view::scene::webview::WebViewMount;
use lingxia_view::session::host::{Failure, FrameSnapshot, FrameTiming, WeakViewHost};
use lingxia_view::session::lifecycle::{CommitTicket, ConnectionTicket, SurfaceTicket};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Windows' default long-press delay for a held mouse button.
const LONG_PRESS: Duration = Duration::from_millis(500);
/// Fling travel `LINEAR·v + QUADRATIC·v²` (logical px, px/s), the curve the HarmonyOS adapter
/// fitted: a faster flick travels disproportionately further.
const FLING_LINEAR: f32 = 0.184;
const FLING_QUADRATIC: f32 = 1.49e-4;
/// A fling that would move less than this many device pixels in a frame stops.
const FLING_STOP: f32 = 0.5;
/// The shortest frame a fling step assumes, so a quick step does not end a fling early.
const FLING_FRAME: f32 = 1.0 / 120.0;

struct Fling {
    region: String,
    velocity: f32,
    /// Exponential decay per second, chosen so the whole fling covers the fitted travel.
    decay: f32,
    last: Instant,
}

/// A CPU frame for `WM_PAINT`: BGRA rows, top-down.
pub(crate) struct CpuFrame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

pub struct WindowsAdapter {
    pub(crate) token: i64,
    pub(crate) shell: Arc<dyn Shell>,
    pub(crate) dispatcher: Dispatcher,
    /// The content window, once made.
    pub(crate) hwnd: AtomicIsize,
    started: Instant,
    pub(crate) host: OnceLock<WeakViewHost<WindowsAdapter>>,
    /// The window's latest measurement; `None` until it has a size.
    pub(crate) facts: Mutex<Option<DeviceFacts>>,
    /// Pixels per point the window shows the page at, when that is not the measured scale: a
    /// simulated device shown at the Runner's fit. See [`DisplayList::raster_at`].
    pub(crate) raster_scale: Mutex<Option<f32>>,
    raster: OnceLock<Arc<Mailbox<(DisplayList, CommitTicket)>>>,
    /// Incremental CPU rasterizer buffers and last frame, shared with readback/screenshots.
    pub(crate) scratch: Arc<lingxia_view::renderer::cpu::PageScratch>,
    /// The attached GPU presenter, or 0.
    #[cfg(feature = "gpu")]
    pub(crate) gpu: AtomicU64,
    /// Display frames keep coming for a playing video's new frames.
    #[cfg(feature = "gpu")]
    ticking: Arc<AtomicBool>,
    #[cfg(feature = "gpu")]
    pub(crate) target: Mutex<Target>,
    /// The window asked for a presenter.
    #[cfg(feature = "gpu")]
    pub(crate) asked_gpu: AtomicBool,
    pub(crate) cpu_frame: Mutex<Option<CpuFrame>>,
    /// The page waits for its first frame, and a host may keep its window hidden until then: a
    /// CPU frame kept for that window counts. Later ones do not, or an animation would draw on
    /// for a window nobody sees.
    first_due: AtomicBool,
    /// The web views the shell shows, to take away if the page can no longer draw over them.
    web_mounts: Mutex<Vec<WebViewMount>>,
    /// Whether `cpu_frame`, or the layered window's bitmap, is the last frame drawn.
    pub(crate) following: Following,
    images: Mutex<HashMap<u64, Box<dyn Send>>>,
    /// Bumped to disarm a pending long press.
    long_press: AtomicU64,
    /// A dialog of the top layer is open.
    pub(crate) modal: AtomicBool,
    /// Bumped for every text menu shown or closed: a popup returning for an older one is stale.
    pub(crate) menu: AtomicU64,
    pub(crate) ime: crate::ime::Ime,
    fling: Mutex<Option<Fling>>,
    /// The nodes showing press (0) and focus-ring (1) feedback, drawn into each frame: a
    /// window over the swap chain cannot blend with it.
    highlights: Mutex<[Option<usize>; 2]>,
    /// The presented frame's feedback colours.
    feedback: Mutex<Option<lingxia_view::interaction::chrome::FeedbackStyle>>,
    /// A window overlay: frames leave clear what the page does not draw.
    pub(crate) see_through: AtomicBool,
    /// The CPU frames go above the page's child windows, for its web views. Raster thread.
    cut_out: AtomicBool,
    /// A scheme-change picture waits for this page's next frame in the new scheme.
    pub(crate) scheme_cover: AtomicBool,
    /// Last DWM refresh period that dispatched an immediate resize present.
    resize_vblank: AtomicU64,
    /// The page palette's canvas as a GDI `COLORREF`, or `u32::MAX` before the palette is known.
    pub(crate) canvas: AtomicU32,
    /// The page's cursor as [`crate::view::cursor_code`]; 0 leaves it to the class arrow or a child window.
    pub(crate) cursor: AtomicU8,
}

impl WindowsAdapter {
    /// Whether the page's last frame came from the CPU renderer, which keeps its pixels here.
    pub(crate) fn draws_on_cpu(&self) -> bool {
        #[cfg(feature = "gpu")]
        {
            *self.target.lock().unwrap_or_else(|p| p.into_inner()) == Target::Unavailable
        }
        #[cfg(not(feature = "gpu"))]
        {
            true
        }
    }

    /// Puts `change` into the frame `WM_PAINT` draws and paints the part it covers.
    fn present_opaque(&self, hwnd: isize, change: Change) -> bool {
        let mut kept = self.cpu_frame.lock().unwrap_or_else(|p| p.into_inner());
        let area = if change.is_whole() {
            *kept = Some(CpuFrame {
                width: change.width,
                height: change.height,
                bgra: change.bgra,
            });
            None
        } else if let Some(frame) = kept
            .as_mut()
            .filter(|frame| (frame.width, frame.height) == (change.width, change.height))
        {
            change.apply(&mut frame.bgra);
            Some(change.area)
        } else {
            return false;
        };
        // `WM_PAINT` runs inside the repaint and takes the lock itself.
        drop(kept);
        crate::view::repaint(hwnd, area, self.first_due.load(Ordering::Acquire))
    }

    pub(crate) fn new(token: i64, shell: Arc<dyn Shell>, dispatcher: Dispatcher) -> Self {
        Self {
            token,
            shell,
            dispatcher,
            hwnd: AtomicIsize::new(0),
            started: Instant::now(),
            host: OnceLock::new(),
            facts: Mutex::new(None),
            raster_scale: Mutex::new(None),
            raster: OnceLock::new(),
            scratch: lingxia_view::renderer::cpu::PageScratch::registered(),
            #[cfg(feature = "gpu")]
            gpu: AtomicU64::new(0),
            #[cfg(feature = "gpu")]
            ticking: Default::default(),
            // CPU frames until the window attaches a presenter.
            #[cfg(feature = "gpu")]
            target: Mutex::new(Target::Unavailable),
            #[cfg(feature = "gpu")]
            asked_gpu: AtomicBool::new(false),
            cpu_frame: Mutex::new(None),
            first_due: AtomicBool::new(true),
            web_mounts: Mutex::default(),
            following: Following::default(),
            images: Mutex::new(HashMap::new()),
            long_press: AtomicU64::new(0),
            modal: AtomicBool::new(false),
            menu: AtomicU64::new(0),
            ime: Default::default(),
            fling: Mutex::new(None),
            highlights: Mutex::new([None; 2]),
            feedback: Mutex::new(None),
            see_through: AtomicBool::new(false),
            cut_out: AtomicBool::new(false),
            scheme_cover: AtomicBool::new(false),
            resize_vblank: AtomicU64::new(0),
            canvas: AtomicU32::new(u32::MAX),
            cursor: AtomicU8::new(0),
        }
    }

    #[cfg(feature = "gpu")]
    fn route(&self) -> Route {
        let target = *self.target.lock().unwrap_or_else(|p| p.into_inner());
        surfaces::route(self.gpu.load(Ordering::Acquire), target)
    }

    fn images(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Box<dyn Send>>> {
        self.images.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn scale(&self) -> f32 {
        self.facts
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .map_or(1.0, |facts| facts.scale)
    }

    /// Window pixels per point: native chrome over the page is placed at it.
    pub(crate) fn shown_scale(&self) -> f32 {
        let raster = *self.raster_scale.lock().unwrap_or_else(|p| p.into_inner());
        raster.unwrap_or_else(|| self.scale())
    }

    /// The vsync key fling steps use, apart from the host's own frame requests.
    pub(crate) fn fling_key(&self) -> i64 {
        !self.token
    }

    /// Step the fling at the next display refresh.
    fn fling_frame(&self) {
        let Some(host) = self.weak() else {
            return;
        };
        crate::vsync::request(
            self.fling_key(),
            self.dispatcher,
            Box::new(move |_, _| {
                if let Some(host) = host.upgrade()
                    && host.adapter().step_fling(&host)
                {
                    host.adapter().fling_frame();
                }
            }),
        );
    }

    /// Move the flung region by one frame of its decaying velocity; false once it stops.
    fn step_fling(&self, host: &lingxia_view::session::host::ViewHost<WindowsAdapter>) -> bool {
        let (region, delta) = {
            let mut fling = self.fling.lock().unwrap_or_else(|p| p.into_inner());
            let Some(state) = fling.as_mut() else {
                return false;
            };
            let now = Instant::now();
            let dt = now.duration_since(state.last).as_secs_f32();
            state.last = now;
            let delta = state.velocity * dt;
            state.velocity *= (-state.decay * dt).exp();
            let region = state.region.clone();
            if state.velocity.abs() * dt.max(FLING_FRAME) < FLING_STOP {
                *fling = None;
            }
            (region, delta)
        };
        let moved = host.scroll_by(&region, delta);
        let mut fling = self.fling.lock().unwrap_or_else(|p| p.into_inner());
        if !moved {
            *fling = None;
        }
        fling.is_some()
    }

    fn weak(&self) -> Option<WeakViewHost<WindowsAdapter>> {
        self.host.get().cloned()
    }

    pub(crate) fn web_mounts(&self) -> std::sync::MutexGuard<'_, Vec<WebViewMount>> {
        self.web_mounts.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The page's frames no longer compose over its web views: the same ones are asked for again,
    /// and refused.
    pub(crate) fn leave_webviews(&self) {
        if let Some(host) = self.weak().filter(|_| !self.web_mounts().is_empty()) {
            self.post(Box::new(move || {
                if let Some(host) = host.upgrade() {
                    // The frame may have asked for others, and heard already.
                    let mounts = std::mem::take(&mut *host.adapter().web_mounts());
                    if !mounts.is_empty() {
                        host.adapter().sync_webviews(&mounts);
                    }
                }
            }));
        }
    }
}

pub(crate) fn log(message: &str) {
    log::info!(target: "lingxia_view", "{message}");
}

pub enum Frame {
    /// Drawn on the render thread while the worker goes on; presented there too.
    #[cfg(feature = "gpu")]
    Gpu {
        surface: u64,
        revision: u64,
        drawn: Arc<lingxia_view::renderer::render_thread::Drawn>,
    },
    /// Rasterized off the View worker when presented; boxed, as a display list is large.
    Cpu(Box<DisplayList>, CommitTicket),
}

impl WindowsAdapter {
    fn highlight(&self, which: usize, node: Option<usize>) {
        let changed = {
            let mut highlights = self.highlights.lock().unwrap_or_else(|p| p.into_inner());
            std::mem::replace(&mut highlights[which], node) != node
        };
        if changed && let Some(host) = self.weak() {
            // Effects arrive while the core delivers them; redraw once it is done.
            self.dispatcher.post(Box::new(move || {
                if let Some(host) = host.upgrade() {
                    host.redraw();
                }
            }));
        }
    }

    /// Press and focus-ring feedback over the page, following its node into this frame.
    fn decorate(&self, display: &mut DisplayList) {
        use lingxia_view::interaction::chrome::{ChromeNode, feedback_shape};
        let highlights = *self.highlights.lock().unwrap_or_else(|p| p.into_inner());
        if highlights.iter().all(Option::is_none) {
            return;
        }
        let Some(style) = *self.feedback.lock().unwrap_or_else(|p| p.into_inner()) else {
            return;
        };
        for (which, node) in highlights.into_iter().enumerate() {
            let shape = node
                .and_then(|index| display.nodes.get(index))
                .and_then(|node| feedback_shape(&ChromeNode::from_snapshot(node)));
            let Some(shape) = shape else { continue };
            let (color, ring) = if which == 0 {
                (style.press_overlay, 0.0)
            } else {
                (style.focus_ring, style.focus_ring_width)
            };
            display.push_feedback(
                if which == 0 {
                    "lingxia:press"
                } else {
                    "lingxia:focus"
                },
                &shape,
                color,
                ring,
            );
        }
    }
}

impl Presenter for WindowsAdapter {
    type Frame = Frame;

    fn prepare(
        &self,
        mut display: DisplayList,
        _: SurfaceTicket,
        generation: CommitTicket,
    ) -> Result<Option<Frame>, String> {
        self.decorate(&mut display);
        if let Some(scale) = *self.raster_scale.lock().unwrap_or_else(|p| p.into_inner()) {
            display.raster_at(scale);
        }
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
            use lingxia_view::renderer::render_thread;
            Ok(match self.route() {
                Route::Wait => None,
                Route::Gpu(surface) => Some(Frame::Gpu {
                    surface,
                    revision: generation.get(),
                    drawn: render_thread::draw(
                        render_thread::SURFACES,
                        surface,
                        generation.get(),
                        display,
                    ),
                }),
                Route::Cpu => Some(Frame::Cpu(Box::new(display), generation)),
            })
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

    fn hold(&self, frame: Frame) {
        match frame {
            #[cfg(feature = "gpu")]
            Frame::Gpu { .. } => {}
            Frame::Cpu(display, _) => self.scratch.hold(*display),
        }
    }

    fn present(&self, frame: Frame) -> Result<bool, String> {
        let Some(host) = self.weak() else {
            return Ok(false);
        };
        match frame {
            #[cfg(feature = "gpu")]
            Frame::Gpu {
                surface,
                revision,
                drawn,
            } => {
                let ticking = self.ticking.clone();
                lingxia_view::renderer::render_thread::present(
                    surface,
                    revision,
                    drawn,
                    true,
                    move |shown, gpu| {
                        let Some(strong) = host.upgrade() else { return };
                        // The first frame that draws video starts display frames for its frames.
                        if lingxia_view::renderer::surfaces::keeps_video(surface)
                            && !ticking.swap(true, Ordering::AcqRel)
                        {
                            let host = host.clone();
                            strong.adapter().dispatcher.post(Box::new(move || {
                                if let Some(host) = host.upgrade() {
                                    host.tick();
                                }
                            }));
                        }
                        let host = strong;
                        match shown {
                            Ok(shown) => {
                                host.deferred_drawn(CommitTicket::new(revision), shown, gpu)
                            }
                            Err(error) => {
                                host.deferred_presented(CommitTicket::new(revision), false);
                                host.fail(error);
                            }
                        }
                    },
                );
            }
            Frame::Cpu(display, generation) => {
                self.raster
                    .get_or_init(|| {
                        Mailbox::new(move |(display, generation)| {
                            host.draw_deferred(generation, |host| {
                                rasterize(host, display, generation)
                            })
                        })
                    })
                    .submit((*display, generation));
            }
        }
        Ok(true)
    }

    fn deferred(&self, _: &Frame) -> bool {
        true
    }

    fn on_screen(&self) -> bool {
        crate::view::on_screen(self.hwnd.load(Ordering::Acquire))
    }

    fn release_transient(&self) {
        // The outgoing HWND still needs its GDI frame for WM_PAINT until hide_left.
        self.scratch.release();
    }
}

/// Raster thread; the pixels reach the window on its thread. Every frame is reported once,
/// shown or dropped; the host re-prepares a dropped one.
fn rasterize(host: &WeakViewHost<WindowsAdapter>, display: DisplayList, generation: CommitTicket) {
    let Some(strong) = host.upgrade() else {
        return;
    };
    let (epoch, mut scratch) = strong.adapter().scratch.take();
    let holds_webview = display.draws_webview();
    let frame = match display.rasterize_with(&mut scratch) {
        Ok(frame) => frame,
        Err(error) => {
            strong.adapter().scratch.put(epoch, scratch);
            strong.deferred_presented(generation, false);
            return strong.fail(error);
        }
    };
    // The place a page's frames move to with its first web view, and back from, holds none yet.
    let moved = (strong.adapter().cut_out).swap(holds_webview, Ordering::AcqRel) != holds_webview;
    let following = &strong.adapter().following;
    let change = following.change(&frame.pixels, frame.damage.filter(|_| !moved));
    scratch.recycle(frame.pixels);
    strong.adapter().scratch.put(epoch, scratch);
    let host = host.clone();
    // One main-thread turn shows the frame and moves its web views.
    let present = move || {
        let Some(host) = host.upgrade() else {
            return Ok(false);
        };
        let adapter = host.adapter();
        let hwnd = adapter.hwnd.load(Ordering::Acquire);
        let shown = adapter.following.show(change, |change| {
            if adapter.see_through.load(Ordering::Relaxed) {
                return crate::layered::present(hwnd, &change);
            }
            let due = adapter.first_due.load(Ordering::Acquire);
            if holds_webview {
                if let Some(shown) = crate::cut_out::present(hwnd, &change, due) {
                    // GDI has only the page's canvas to paint beneath.
                    if shown {
                        *(adapter.cpu_frame.lock()).unwrap_or_else(|p| p.into_inner()) = None;
                    }
                    return shown;
                }
                adapter.leave_webviews();
            }
            let shown = adapter.present_opaque(hwnd, change);
            crate::cut_out::release(hwnd);
            shown
        });
        if let Some(page) = crate::view::page_for(hwnd) {
            page.release_hidden_frame();
        }
        Ok(shown)
    };
    strong.deferred_drawn_then(generation, Default::default(), Box::new(present));
}

impl FrameScheduler for WindowsAdapter {
    fn tick(&self) -> bool {
        #[cfg(feature = "gpu")]
        {
            let ticking = lingxia_view::renderer::surfaces::tick(self.gpu.load(Ordering::Acquire));
            self.ticking.store(ticking, Ordering::Release);
            ticking
        }
        #[cfg(not(feature = "gpu"))]
        false
    }

    fn request_vsync(&self) {
        let Some(host) = self.weak() else {
            return;
        };
        // After a resize (`!frame_is_current`), present the first prepared frame of each DWM
        // refresh period immediately so it lands in the same composition pass as the resized
        // outer window chrome; further resizes within the same period coalesce on `DwmFlush`.
        if host
            .upgrade()
            .is_some_and(|strong| !strong.frame_is_current())
        {
            let (present_in, interval, vblank) = crate::vsync::timing_with_vblank();
            if self.resize_vblank.swap(vblank, Ordering::AcqRel) != vblank {
                crate::vsync::cancel(self.token);
                self.dispatcher.post(Box::new(move || {
                    if let Some(host) = host.upgrade() {
                        host.vsync_at(present_in, interval);
                    }
                }));
                return;
            }
        }
        crate::vsync::request(
            self.token,
            self.dispatcher,
            Box::new(move |present_in, interval| {
                if let Some(host) = host.upgrade() {
                    host.vsync_at(present_in, interval);
                }
            }),
        );
    }
}

impl MainThread for WindowsAdapter {
    fn post(&self, task: Task) {
        self.dispatcher.post(task);
    }
    fn post_after(&self, delay: Duration, task: Task) {
        self.dispatcher.post_after(delay, task);
    }

    /// A 16 ms wait ends on the 15.6 ms system clock, up to two refreshes later.
    fn post_step(&self, _: Duration, task: Task) {
        crate::vsync::step(self.dispatcher, task);
    }
}

impl EnvironmentSource for WindowsAdapter {
    fn reading_time(&self) -> Option<Duration> {
        crate::environment::message_duration()
    }

    fn environment(&self) -> Option<FrameEnvironment> {
        let environment = self
            .facts
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()?
            .environment()?;
        // A page yet to attach likely fails as the last one did.
        #[cfg(feature = "gpu")]
        let cpu = crate::is_cpu_fallback() && self.route() == Route::Cpu;
        #[cfg(not(feature = "gpu"))]
        let cpu = true;
        if cpu {
            self.scratch.prepare(environment.width, environment.height);
        }
        Some(environment)
    }
}

impl ImageProvider for WindowsAdapter {
    fn fetch(&self, id: u64, source: &str) {
        let Some(host) = self.weak() else {
            return;
        };
        let finished = Arc::new(AtomicBool::new(false));
        let done = {
            let finished = finished.clone();
            Box::new(move |result: Result<Vec<u8>, String>| {
                let Some(host) = host.upgrade() else {
                    finished.store(true, Ordering::Release);
                    return;
                };
                {
                    // Under the lock `fetch` stores the handle with, so it is never stored late.
                    let mut images = host.adapter().images();
                    finished.store(true, Ordering::Release);
                    images.remove(&id);
                }
                host.image_loaded(id, result);
            })
        };
        let handle = self.shell.load_image(self.token, source.into(), done);
        // A loader may finish at once, on any thread; then there is nothing left to cancel.
        let mut images = self.images();
        if !finished.load(Ordering::Acquire) {
            images.insert(id, handle);
        }
    }
    fn cancel(&self, id: u64) {
        let handle = self.images().remove(&id);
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

#[cfg(feature = "gpu")]
fn manifest_reads() -> std::sync::MutexGuard<'static, HashMap<String, Box<dyn Send>>> {
    MANIFEST_READS.lock().unwrap_or_else(|p| p.into_inner())
}

/// Reads `url`'s master playlist under the page's authority, so its player can list and pin
/// renditions. A failed read is retried at the next resolve.
#[cfg(feature = "gpu")]
fn read_manifest(shell: &dyn Shell, token: i64, url: &str) {
    if manifest_reads().contains_key(url) {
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
            let handle = manifest_reads().remove(&url);
            drop(handle);
        })
    };
    let handle = shell.load_image(token, url.to_owned(), done);
    if !finished.load(Ordering::Acquire) {
        manifest_reads().insert(url.to_owned(), handle);
        // The read may have finished between the check and the insert.
        if finished.load(Ordering::Acquire) {
            let handle = manifest_reads().remove(url);
            drop(handle);
        }
    }
}

impl AccessibilitySink for WindowsAdapter {
    fn announce(&self, events: &[AccessibilityEffect]) {
        let (hwnd, events) = (self.hwnd.load(Ordering::Acquire), events.to_vec());
        self.dispatcher
            .post(Box::new(move || crate::uia::announce(hwnd, &events)));
    }
    fn clicked(&self) {}
}

impl InputMethod for WindowsAdapter {
    fn reconcile(&self, frame: &FrameSnapshot) {
        crate::ime::reconcile(self, frame);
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
            crate::ime::focus(
                self,
                &node.identity,
                commit.get(),
                point.map(|p| (p, *word)),
                None,
            );
        }
    }
    fn activation(&self) {
        crate::ime::disconnect(self);
    }
    fn reset(&self) {
        crate::ime::reset(self);
    }
    fn hold_input(&self, hold: Hold) {
        crate::ime::hold(self, hold);
    }
    fn editor_key_left(&self, _: lingxia_view::interaction::view::Key) {
        crate::ime::key_left(self);
    }
    fn edit_text(&self, node: usize, text: Option<&str>, start: i32, end: i32) -> EditOutcome {
        let Some(frame) = self
            .host
            .get()
            .and_then(|h| h.upgrade())
            .and_then(|h| h.snapshot())
        else {
            return EditOutcome::NotReady;
        };
        crate::ime::edit_text(self, &frame, node, text, start, end)
    }
}

impl Feedback for WindowsAdapter {
    fn apply(&self, effects: &[Effect]) {
        for effect in effects {
            match effect {
                Effect::ArmLongPress => {
                    let armed = self.long_press.fetch_add(1, Ordering::AcqRel) + 1;
                    let Some(host) = self.weak() else { continue };
                    self.dispatcher.post_after(
                        LONG_PRESS,
                        Box::new(move || {
                            let Some(host) = host.upgrade() else { return };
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
                    let scale = self.scale();
                    let speed = velocity.abs() / scale;
                    *self.fling.lock().unwrap_or_else(|p| p.into_inner()) = Some(Fling {
                        region: region.clone(),
                        velocity: *velocity,
                        decay: 1.0 / (FLING_LINEAR + FLING_QUADRATIC * speed),
                        last: Instant::now(),
                    });
                    self.fling_frame();
                }
                Effect::StopFling => {
                    *self.fling.lock().unwrap_or_else(|p| p.into_inner()) = None;
                }
                // A node with a pressed style repaints itself.
                Effect::Press {
                    node,
                    styled: false,
                    ..
                } => self.highlight(0, Some(*node)),
                Effect::Press { .. } | Effect::ClearPress => self.highlight(0, None),
                Effect::FocusRing { node, visible } => self.highlight(1, visible.then_some(*node)),
                Effect::ClearFocusRing => self.highlight(1, None),
                _ => {}
            }
        }
    }
}

impl HostEvents for WindowsAdapter {
    fn sensor_owner(&self) -> Option<i64> {
        Some(self.token)
    }

    fn loaded(&self) {}
    fn uncover(&self) {
        if self.scheme_cover.swap(false, Ordering::AcqRel) {
            crate::scheme_fade::shown(self.hwnd.load(Ordering::Acquire));
        }
    }
    /// A held first visit keeps the outgoing page until its first frame or recovery panel.
    fn holds_outgoing(&self) -> bool {
        true
    }
    fn revealed(&self, hold_surface: bool) {
        let page = self.hwnd.load(Ordering::Acquire);
        self.dispatcher.post(Box::new(move || {
            if let Some(page) = crate::view::page_for(page) {
                page.revealed(hold_surface);
            }
        }));
    }
    fn presented(&self, frame: &FrameSnapshot, timing: &FrameTiming) {
        *self.feedback.lock().unwrap_or_else(|p| p.into_inner()) = Some(frame.feedback);
        // An exiting dialog still covers the page until its exit ends.
        let open = frame
            .frame
            .nodes
            .iter()
            .any(|node| node.modal && lingxia_view::interaction::frame::visible(node));
        let modal = open || (self.modal.load(Ordering::Relaxed) && frame.metrics.ghosts > 0);
        if self.modal.swap(modal, Ordering::Relaxed) != modal {
            self.shell.top_layer(self.token, modal);
            let page = self.hwnd.load(Ordering::Acquire);
            self.dispatcher.post(Box::new(move || {
                if let Some(page) = crate::view::page_for(page) {
                    page.report();
                }
            }));
        }
        log::debug!(
            target: "lingxia_view",
            "present token={} generation={} size={}x{} workerMs={} nodes={}",
            self.token,
            frame.generation.get(),
            frame.width,
            frame.height,
            timing.worker_us / 1000,
            frame.frame.nodes.len(),
        );
        let connection = self
            .weak()
            .and_then(|host| host.upgrade())
            .map_or(0, |host| host.lifecycle().connection().get());
        let taken = self.shell.presented(self.token, connection);
        self.first_due.store(!taken, Ordering::Release);
        let page = self.hwnd.load(Ordering::Acquire);
        let (width, height, scale) = (u32::from(frame.width), u32::from(frame.height), frame.scale);
        self.dispatcher.post(Box::new(move || {
            if let Some(page) = crate::view::page_for(page) {
                page.presented(width, height, scale);
            }
        }));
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
    fn console(&self, level: log::Level, message: &str) {
        self.shell.console(self.token, level, message);
    }
    fn restart(&self, connection: ConnectionTicket) -> bool {
        self.shell.restart(self.token, connection.get())
    }
    fn frame_gap(&self, owed: std::time::Duration) {
        self.shell.frame_gap(self.token, owed.as_millis() as u64);
    }
    fn blank_shown(&self, blank: std::time::Duration) {
        self.shell.blank_shown(self.token, blank.as_millis() as u64);
    }
    fn recovery(&self, failure: Option<&Failure>) {
        if let Some(failure) = failure {
            log(&format!("recovery token={}: {}", self.token, failure.error));
        }
        self.shell.recovery(self.token, failure);
        let page = self.hwnd.load(Ordering::Acquire);
        if page == 0 {
            return;
        }
        let dark = self
            .facts
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .is_some_and(|facts| facts.dark);
        let (shell, failure, token) = (self.shell.clone(), failure.cloned(), self.token);
        self.dispatcher.post(Box::new(move || {
            let back = failure.is_some() && shell.can_go_back(token);
            let leave = shell.clone();
            let back = back.then(|| -> crate::recovery::Back {
                std::sync::Arc::new(move || leave.go_back(token))
            });
            crate::recovery::show(page, failure.as_ref(), dark, back, &|key, fallback| {
                shell.text(key, fallback)
            });
            if failure.is_some()
                && let Some(page) = crate::view::page_for(page)
            {
                page.recovery_shown();
            }
        }));
    }
    fn write_clipboard(&self, content: &ClipboardContent, done: ClipboardDone) {
        let written = crate::clipboard::write(content);
        if let Err(error) = &written {
            log::warn!(target: "lingxia_view", "copy failed: {error}");
        }
        done.tell(written.is_ok());
    }
    fn text_menu(&self, menu: Option<&lingxia_view::session::host::TextMenu>) {
        crate::text_menu::show(self, menu);
    }
    fn cursor(&self, cursor: Option<lingxia_view::interaction::cursor::Cursor>) {
        let code = crate::view::cursor_code(cursor);
        self.cursor.store(code, Ordering::Relaxed);
        if code != 0 {
            crate::view::show_cursor(code);
        }
    }
    fn host_chrome(&self, chrome: &HostChrome) {
        let [r, g, b, a] = chrome.canvas;
        // The window shows its GDI fill until a first frame: fill it with the page's canvas.
        let canvas = if a == 255 {
            u32::from_le_bytes([r, g, b, 0])
        } else {
            u32::MAX
        };
        if self.canvas.swap(canvas, Ordering::Relaxed) != canvas {
            let hwnd = self.hwnd.load(Ordering::Acquire);
            if hwnd != 0 {
                // SAFETY: only queues a repaint of this page's window.
                let _ = unsafe {
                    windows::Win32::Graphics::Gdi::InvalidateRect(
                        Some(windows::Win32::Foundation::HWND(hwnd as *mut _)),
                        None,
                        false,
                    )
                };
            }
        }
        self.shell.host_chrome(self.token, chrome);
    }
    fn warn(&self, message: &str) {
        log::warn!(target: "lingxia_view", "{message}");
    }
    fn debug(&self, message: &str) {
        log::debug!(target: "lingxia_view", "{message}");
    }
    fn shows_video(&self) -> bool {
        #[cfg(not(feature = "gpu"))]
        {
            false
        }
        // A frame before the window asked for the GPU says nothing about it.
        #[cfg(feature = "gpu")]
        {
            *self.target.lock().unwrap_or_else(|p| p.into_inner()) != Target::Unavailable
                || !self.asked_gpu.load(Ordering::Acquire)
        }
    }
    fn sync_webviews(&self, mounts: &[WebViewMount]) {
        // A web view shows through the page's frames only where they compose over it.
        let hwnd = self.hwnd.load(Ordering::Acquire);
        #[cfg(feature = "gpu")]
        let composed =
            if *self.target.lock().unwrap_or_else(|p| p.into_inner()) == Target::Unavailable {
                crate::cut_out::available(hwnd)
            } else {
                crate::composition::existing(hwnd).is_some()
            };
        #[cfg(not(feature = "gpu"))]
        let composed = crate::cut_out::available(hwnd);
        if !composed {
            if let Some(host) = self.host.get().and_then(WeakViewHost::upgrade) {
                host.refuse_webviews(
                    mounts,
                    lingxia_view::WebViewFailure::Unsupported,
                    "window composition is unavailable on this device",
                );
            }
            // Those shown before would lie over the page's own frames.
            self.web_mounts().clear();
            self.shell.sync_webviews(self.token, &[]);
            return;
        }
        *self.web_mounts() = mounts.to_vec();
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
    fn clear_webviews(&self) {
        self.shell.clear_webviews(self.token);
    }
}

impl Clock for WindowsAdapter {
    fn now(&self) -> Duration {
        self.started.elapsed()
    }
}
