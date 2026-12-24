//! `PlatformAdapter` over the Swift page view. Frames present through Metal on the
//! view's layer, or rasterize on the CPU pool and reach the view as pixels.
use crate::Shell;
use lingxia_view::DisplayList;
use lingxia_view::interaction::view::{AccessibilityEffect, Dispatch, Effect};
use lingxia_view::platform::*;
use lingxia_view::renderer::pool::Mailbox;
use lingxia_view::session::host::{Failure, FrameSnapshot, FrameTiming, WeakViewHost};
use lingxia_view::session::lifecycle::{CommitTicket, ConnectionTicket, SurfaceTicket};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub struct AppleAdapter {
    pub(crate) token: i64,
    pub(crate) shell: Arc<dyn Shell>,
    started: Instant,
    pub(crate) host: OnceLock<WeakViewHost<AppleAdapter>>,
    /// The view's latest measurement; `None` until it has a size.
    pub(crate) facts: Mutex<Option<DeviceFacts>>,
    /// Pixels per point the view is shown at, when that is not the measured scale: a simulated
    /// device drawn for the screen it is on. See [`DisplayList::raster_at`].
    pub(crate) raster_scale: Mutex<Option<f32>>,
    raster: OnceLock<Arc<Mailbox<(DisplayList, CommitTicket)>>>,
    /// Incremental CPU rasterizer buffers and last frame, shared with readback/screenshots.
    pub(crate) scratch: Arc<lingxia_view::renderer::cpu::PageScratch>,
    /// Whether the view shows the last CPU frame drawn.
    following: lingxia_view::renderer::change::Following,
    /// The attached GPU presenter, or 0.
    #[cfg(feature = "gpu")]
    pub(crate) gpu: std::sync::atomic::AtomicU64,
    #[cfg(feature = "gpu")]
    pub(crate) landing: lingxia_view::renderer::surfaces::Landing,
    #[cfg(feature = "gpu")]
    pub(crate) target: Mutex<lingxia_view::renderer::surfaces::Target>,
    #[cfg(feature = "gpu")]
    pub(crate) cpu_fallback: AtomicBool,
    /// The display link runs for video frames, see [`FrameScheduler::tick`].
    #[cfg(feature = "gpu")]
    ticking: Arc<AtomicBool>,
    /// In-flight loads; dropping a handle cancels its transport.
    images: Mutex<HashMap<u64, Box<dyn Send>>>,
    /// The pressed and keyboard-focused nodes with feedback drawn, redrawn per frame.
    highlights: Mutex<[Option<usize>; 2]>,
    /// A dialog of the top layer is open: the view sits above the host's bars.
    modal: std::sync::atomic::AtomicBool,
    fullscreen: std::sync::atomic::AtomicBool,
    chrome_snapshot: std::sync::atomic::AtomicU64,
    orientation: std::sync::Mutex<Option<lingxia_view::scene::video::Orientation>>,
    /// A window overlay: frames leave clear what the page does not draw.
    pub(crate) see_through: AtomicBool,
    /// The view asked for a Metal presenter.
    pub(crate) asked_gpu: AtomicBool,
}

impl AppleAdapter {
    /// Whether the GPU draws the page: only then do web views and videos show in it.
    fn composes(&self) -> bool {
        #[cfg(feature = "gpu")]
        let composes = *self.target.lock().unwrap_or_else(|p| p.into_inner())
            != lingxia_view::renderer::surfaces::Target::Unavailable;
        #[cfg(not(feature = "gpu"))]
        let composes = false;
        composes
    }

    pub(crate) fn new(token: i64, shell: Arc<dyn Shell>) -> Self {
        Self {
            token,
            shell,
            started: Instant::now(),
            host: OnceLock::new(),
            facts: Mutex::new(None),
            raster_scale: Mutex::new(None),
            raster: OnceLock::new(),
            scratch: lingxia_view::renderer::cpu::PageScratch::registered(),
            following: Default::default(),
            #[cfg(feature = "gpu")]
            gpu: std::sync::atomic::AtomicU64::new(0),
            #[cfg(feature = "gpu")]
            landing: Default::default(),
            #[cfg(feature = "gpu")]
            // CPU frames until the view attaches a Metal presenter.
            target: Mutex::new(lingxia_view::renderer::surfaces::Target::Unavailable),
            #[cfg(feature = "gpu")]
            cpu_fallback: AtomicBool::new(false),
            #[cfg(feature = "gpu")]
            ticking: Default::default(),
            images: Mutex::new(HashMap::new()),
            highlights: Mutex::new([None; 2]),
            modal: Default::default(),
            fullscreen: Default::default(),
            chrome_snapshot: Default::default(),
            orientation: Default::default(),
            see_through: Default::default(),
            asked_gpu: Default::default(),
        }
    }

    /// Draw (or clear) press (`which` 0) or focus-ring (1) feedback for `node` of `frame`.
    fn highlight(&self, which: usize, node: Option<usize>, frame: Option<&FrameSnapshot>) {
        self.highlights.lock().unwrap_or_else(|p| p.into_inner())[which] = node;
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

    fn snapshot(&self) -> Option<Arc<FrameSnapshot>> {
        self.host.get()?.upgrade()?.snapshot()
    }

    fn images(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Box<dyn Send>>> {
        self.images.lock().unwrap_or_else(|p| p.into_inner())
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
        /// Shows a live `<webview>`: presented on the main thread, in the transaction that
        /// moves the web views, so the two never show a frame apart.
        on_main: bool,
    },
    /// Rasterized off the View worker when presented. Boxed: a display list dwarfs the GPU variant.
    Cpu(Box<DisplayList>, CommitTicket),
}

impl AppleAdapter {
    #[cfg(feature = "gpu")]
    fn route(&self) -> lingxia_view::renderer::surfaces::Route {
        let target = *self.target.lock().unwrap_or_else(|p| p.into_inner());
        lingxia_view::renderer::surfaces::route(self.gpu.load(Ordering::Acquire), target)
    }
}

impl Presenter for AppleAdapter {
    type Frame = Frame;

    fn prepare(
        &self,
        mut display: DisplayList,
        _: SurfaceTicket,
        generation: CommitTicket,
    ) -> Result<Option<Frame>, String> {
        if let Some(scale) = *self.raster_scale.lock().unwrap_or_else(|p| p.into_inner()) {
            display.raster_at(scale);
        }
        if self.see_through.load(Ordering::Relaxed) {
            #[cfg(feature = "gpu")]
            lingxia_view::renderer::beneath::see_through(
                &mut display,
                self.token,
                self.gpu.load(Ordering::Acquire),
                |id| {
                    lingxia_view::renderer::surfaces::presenter(id)
                        .ok()
                        .flatten()
                },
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
            use lingxia_view::renderer::surfaces::Route;
            match self.route() {
                Route::Wait => return Ok(None),
                Route::Gpu(surface) => {
                    let on_main = cfg!(target_os = "ios") && display.has_web_hole();
                    return Ok(Some(Frame::Gpu {
                        surface,
                        on_main,
                        revision: generation.get(),
                        drawn: render_thread::draw(
                            render_thread::SURFACES,
                            surface,
                            generation.get(),
                            display,
                        ),
                    }));
                }
                Route::Cpu => {}
            }
        }
        Ok(Some(Frame::Cpu(Box::new(display), generation)))
    }

    #[cfg(feature = "gpu")]
    fn on_cpu(&self) -> bool {
        self.route() == lingxia_view::renderer::surfaces::Route::Cpu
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
            Frame::Gpu {
                surface, revision, ..
            } => lingxia_view::renderer::surfaces::mark_held(surface, revision),
            Frame::Cpu(display, _) => self.scratch.hold(*display),
        }
    }

    fn present(&self, frame: Frame) -> Result<bool, String> {
        match frame {
            #[cfg(feature = "gpu")]
            Frame::Gpu {
                surface,
                revision,
                drawn,
                on_main,
            } => {
                let Some(host) = self.host.get().cloned() else {
                    return Ok(false);
                };
                let ticking = self.ticking.clone();
                lingxia_view::renderer::render_thread::present(
                    surface,
                    revision,
                    drawn,
                    !on_main,
                    move |shown, gpu| {
                        let Some(strong) = host.upgrade() else { return };
                        // The first frame that draws video starts the display link for its frames.
                        if lingxia_view::renderer::surfaces::keeps_video(surface)
                            && !ticking.swap(true, Ordering::AcqRel)
                        {
                            let host = host.clone();
                            crate::dispatch::post_after(
                                Duration::ZERO,
                                Box::new(move || {
                                    if let Some(host) = host.upgrade() {
                                        host.tick();
                                    }
                                }),
                            );
                        }
                        let host = strong;
                        match shown {
                            Ok(true) if on_main => host.deferred_drawn_then(
                                CommitTicket::new(revision),
                                gpu,
                                Box::new(move || {
                                    let turn = crate::mark_present_turn();
                                    let shown =
                                        lingxia_view::renderer::surfaces::present_in_transaction(
                                            surface, revision,
                                        )
                                        .map(|shown| shown.is_some());
                                    // Pairs with the `move` lines: one turn, one transaction.
                                    #[cfg(debug_assertions)]
                                    log::info!(target: "lingxia_view::websync", "present revision={revision} turn={turn} shown={shown:?}");
                                    #[cfg(not(debug_assertions))]
                                    let _ = turn;
                                    shown
                                }),
                            ),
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
    }
}

/// Raster thread; the pixels go to the view on the main thread. Every frame is
/// reported once, shown or dropped; the host re-prepares a dropped one.
fn rasterize(host: &WeakViewHost<AppleAdapter>, display: DisplayList, generation: CommitTicket) {
    let Some(strong) = host.upgrade() else {
        return;
    };
    let (epoch, mut scratch) = strong.adapter().scratch.take();
    let frame = match display.rasterize_with(&mut scratch) {
        Ok(frame) => frame,
        Err(error) => {
            strong.adapter().scratch.put(epoch, scratch);
            strong.deferred_presented(generation, false);
            return strong.fail(error);
        }
    };
    let following = &strong.adapter().following;
    let change = following.change(&frame.pixels, frame.damage);
    scratch.recycle(frame.pixels);
    strong.adapter().scratch.put(epoch, scratch);
    drop(strong);
    let host = host.clone();
    crate::dispatch::post_after(
        Duration::ZERO,
        Box::new(move || {
            let Some(host) = host.upgrade() else {
                return;
            };
            let adapter = host.adapter();
            let shown = adapter.following.show(change, |change| {
                adapter.shell.present_pixels(adapter.token, &change)
            });
            host.deferred_presented(generation, shown);
        }),
    );
}

impl FrameScheduler for AppleAdapter {
    #[cfg(feature = "gpu")]
    fn tick(&self) -> bool {
        let ticking = lingxia_view::renderer::surfaces::tick(self.gpu.load(Ordering::Acquire));
        self.ticking.store(ticking, Ordering::Release);
        ticking
    }

    fn request_vsync(&self) {
        if self.shell.request_vsync(self.token) {
            return;
        }
        let Some(host) = self.host.get().cloned() else {
            return;
        };
        crate::dispatch::post_after(
            Duration::ZERO,
            Box::new(move || {
                if let Some(host) = host.upgrade() {
                    host.vsync();
                }
            }),
        );
    }
}

impl MainThread for AppleAdapter {
    fn post(&self, task: Task) {
        crate::dispatch::post_after(Duration::ZERO, task);
    }
    fn post_after(&self, delay: Duration, task: Task) {
        crate::dispatch::post_after(delay, task);
    }
}

impl EnvironmentSource for AppleAdapter {
    fn environment(&self) -> Option<FrameEnvironment> {
        let environment = self
            .facts
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()?
            .environment()?;
        #[cfg(feature = "gpu")]
        let cpu = self.cpu_fallback.load(Ordering::Acquire);
        #[cfg(not(feature = "gpu"))]
        let cpu = true;
        if cpu {
            self.scratch.prepare(environment.width, environment.height);
        }
        Some(environment)
    }
}

impl ImageProvider for AppleAdapter {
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
                    host.adapter().images().remove(&id);
                    host.image_loaded(id, result);
                }
            })
        };
        let handle = self.shell.load_image(self.token, source.into(), done);
        // A loader may finish synchronously; then there is nothing left to cancel.
        if !finished.load(Ordering::Acquire) {
            self.images().insert(id, handle);
        }
    }
    fn cancel(&self, id: u64) {
        let handle = self.images().remove(&id);
        drop(handle);
    }
    fn picture_writer(&self) -> Option<lingxia_view::platform::PictureWriter> {
        let (shell, token) = (self.shell.clone(), self.token);
        Some(std::sync::Arc::new(move |bytes: &[u8], extension: &str| {
            shell.write_picture(token, bytes, extension)
        }))
    }
    fn video_resolver(&self) -> Option<lingxia_view::scene::video::VideoResolver> {
        let (shell, token) = (self.shell.clone(), self.token);
        Some(std::sync::Arc::new(move |source: &str| {
            shell.video_url(token, source)
        }))
    }
}

impl AccessibilitySink for AppleAdapter {
    fn announce(&self, events: &[AccessibilityEffect]) {
        use lingxia_view::semantics::projection::Event;
        for event in events {
            let (kind, id, text) = match event {
                AccessibilityEffect::Focused { id } => (0, *id, ""),
                AccessibilityEffect::FocusCleared { id } => (1, *id, ""),
                AccessibilityEffect::InputFocused { id } => (2, *id, ""),
                AccessibilityEffect::Change(Event::ValueChanged { id }) => (5, *id, ""),
                AccessibilityEffect::Change(Event::ContentChanged) => (6, u32::MAX, ""),
                AccessibilityEffect::Change(Event::Announce {
                    id,
                    text,
                    assertive,
                }) => (if *assertive { 8 } else { 7 }, *id, text.as_str()),
                // VoiceOver reads text and selection from the element itself; hovering is
                // the system's own exploration.
                _ => continue,
            };
            self.shell.accessibility_event(self.token, kind, id, text);
        }
    }
    // Apple plays no click sound for an activation.
    fn clicked(&self) {}
}

fn node_json(frame: &FrameSnapshot, index: usize) -> Option<String> {
    serde_json::to_string(frame.frame.nodes.get(index)?).ok()
}

impl InputMethod for AppleAdapter {
    fn reconcile(&self, frame: &FrameSnapshot) {
        let focused = frame.frame.nodes.iter().position(|node| {
            node.input
                .as_ref()
                .is_some_and(|input| input.enabled && input.edit_token.is_some_and(|t| t > 0))
        });
        let node = focused
            .and_then(|index| node_json(frame, index))
            .unwrap_or_default();
        self.shell
            .ime_presented(self.token, frame.generation.get(), &node);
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
        if let Some(json) = node_json(frame, *node) {
            self.shell
                .ime_focus(self.token, commit.get(), &json, *point, *word);
        }
    }
    fn autofill_ended(&self) {
        self.shell.autofill_ended(self.token);
    }
    fn activation(&self) {
        self.shell.ime_activation(self.token);
    }
    fn hold_input(&self, hold: Hold) {
        let state = match hold {
            Hold::Begin => 0,
            Hold::End => 1,
            Hold::Drop => 2,
        };
        self.shell.ime_hold(self.token, state);
    }
    fn editor_key_left(&self, _: lingxia_view::interaction::view::Key) {
        self.shell.ime_key_left(self.token);
    }
    fn reset(&self) {
        self.shell.ime_reset(self.token);
    }
    fn edit_text(&self, node: usize, text: Option<&str>, start: i32, end: i32) -> EditOutcome {
        let Some((frame, json)) = self
            .snapshot()
            .and_then(|frame| node_json(&frame, node).map(|json| (frame, json)))
        else {
            return EditOutcome::Failed;
        };
        self.shell
            .ime_edit(self.token, frame.generation.get(), &json, text, start, end)
    }
}

impl Feedback for AppleAdapter {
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
                Effect::ArmLongPress => self.shell.arm_long_press(self.token),
                Effect::CancelLongPress => self.shell.cancel_long_press(self.token),
                Effect::Fling {
                    region,
                    horizontal,
                    velocity,
                } => self.shell.fling(self.token, region, *horizontal, *velocity),
                Effect::StopFling => self.shell.stop_fling(self.token),
                Effect::Claim { exclusive } => self.shell.claim(self.token, *exclusive),
                _ => {}
            }
        }
    }
}

impl HostEvents for AppleAdapter {
    fn loaded(&self) {
        self.shell.loaded(self.token);
    }
    fn presented(&self, frame: &FrameSnapshot, timing: &FrameTiming) {
        let modal = frame.metrics.top_layer_open;
        if self.modal.swap(modal, std::sync::atomic::Ordering::Relaxed) != modal {
            self.shell.top_layer(self.token, modal);
        }
        let fullscreen = frame.metrics.video_fullscreen;
        if self
            .fullscreen
            .swap(fullscreen, std::sync::atomic::Ordering::Relaxed)
            != fullscreen
        {
            self.shell.video_fullscreen(self.token, fullscreen);
        }
        let chrome = frame.metrics.chrome_snapshot;
        if self
            .chrome_snapshot
            .swap(chrome, std::sync::atomic::Ordering::Relaxed)
            != chrome
        {
            self.shell.chrome_snapshot(self.token, chrome);
        }
        let orientation = frame.metrics.video_orientation;
        let mut held = self.orientation.lock().unwrap_or_else(|p| p.into_inner());
        if std::mem::replace(&mut *held, orientation) != orientation {
            drop(held);
            self.shell.video_orientation(self.token, orientation);
        }
        // Feedback follows its node as the page scrolls and changes.
        let highlights = *self.highlights.lock().unwrap_or_else(|p| p.into_inner());
        for (which, node) in highlights.into_iter().enumerate() {
            if node.is_some() {
                self.highlight(which, node, Some(frame));
            }
        }
        log::debug!(
            target: "lingxia_view",
            "{} token={} generation={} size={}x{} workerMs={} nodes={}",
            if timing.held { "held" } else { "present" },
            self.token,
            frame.generation.get(),
            frame.width,
            frame.height,
            timing.worker_us / 1000,
            frame.frame.nodes.len(),
        );
        let connection = self
            .host
            .get()
            .and_then(WeakViewHost::upgrade)
            .map_or(0, |host| host.lifecycle().connection().get());
        self.shell.presented(self.token, connection);
    }
    fn uncover(&self) {
        self.shell.uncover(self.token);
    }
    fn revealed(&self, hold_surface: bool) {
        self.shell.revealed(self.token, hold_surface);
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
        if let Some(failure) = failure {
            log(&format!("recovery token={}: {}", self.token, failure.error));
        }
        self.shell.recovery(self.token, failure);
    }
    fn frame_gap(&self, owed: std::time::Duration) {
        self.shell.frame_gap(self.token, owed.as_millis() as u64);
    }
    fn blank_shown(&self, blank: std::time::Duration) {
        self.shell.blank_shown(self.token, blank.as_millis() as u64);
    }
    fn write_clipboard(&self, content: &ClipboardContent, done: ClipboardDone) {
        done.tell(self.shell.copy(&content.text, content.html.as_deref()));
    }
    fn can_paste(&self) -> bool {
        self.shell.can_paste()
    }
    fn text_menu(&self, menu: Option<&lingxia_view::session::host::TextMenu>) {
        let json = menu
            .and_then(|menu| serde_json::to_string(menu).ok())
            .unwrap_or_default();
        self.shell.text_menu(self.token, &json);
    }
    fn host_chrome(&self, chrome: &lingxia_view::platform::HostChrome) {
        self.shell.host_chrome(self.token, chrome);
    }
    fn cursor(&self, cursor: Option<lingxia_view::interaction::cursor::Cursor>) {
        self.shell
            .cursor(self.token, cursor.map_or("", |cursor| cursor.name()));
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
    fn shows_video(&self) -> bool {
        // A frame before the view asked for the GPU says nothing about it.
        self.composes() || (cfg!(feature = "gpu") && !self.asked_gpu.load(Ordering::Acquire))
    }
    fn sync_webviews(&self, mounts: &[lingxia_view::scene::webview::WebViewMount]) {
        if !self.composes() {
            if let Some(host) = self.host.get().and_then(WeakViewHost::upgrade) {
                host.refuse_webviews(
                    mounts,
                    lingxia_view::WebViewFailure::Unsupported,
                    "GPU composition is unavailable on this device",
                );
            }
            return;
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
    fn clear_webviews(&self) {
        self.shell.clear_webviews(self.token);
    }
}

impl Clock for AppleAdapter {
    fn now(&self) -> Duration {
        self.started.elapsed()
    }
}
