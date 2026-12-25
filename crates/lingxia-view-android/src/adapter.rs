//! `PlatformAdapter` over a Java `com.lingxia.view.GpuPlatform`. Calls made on
//! the main thread run Android mechanics; only `post` is called from the worker.
use jni::objects::{Global, JObject, JString};
use jni::{Env, JValue, JavaVM, jni_sig, jni_str};
use lingxia_view::DisplayList;
use lingxia_view::interaction::view::{AccessibilityEffect, Dispatch, Effect};
use lingxia_view::platform::*;
use lingxia_view::renderer::video::{LayerBox, LayerPlacement};
use lingxia_view::semantics::projection::Event;
use lingxia_view::session::host::{
    Failure, FrameSnapshot, FrameTiming, RecoveryAction, ViewHost, WeakViewHost,
};
use lingxia_view::session::lifecycle::{CommitTicket, ConnectionTicket, SurfaceTicket};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Loads image bytes for the page an owner token names. The embedding host
/// installs it; image bytes never cross JNI.
pub trait ImageLoader: Send + Sync + 'static {
    /// `done` runs once with the bytes, unless the returned handle is dropped first.
    fn load(
        &self,
        owner: i64,
        source: String,
        done: Box<dyn FnOnce(Result<Vec<u8>, String>) + Send>,
    ) -> Box<dyn Send>;
    /// The URL the platform player opens for the owner page's `<video src>`.
    fn video_url(&self, owner: i64, source: &str) -> Result<String, String> {
        let _ = owner;
        Ok(source.to_owned())
    }
    /// Writes `canvas.toImage`'s bytes as a temporary file of the page's app; answers its path.
    fn write_picture(&self, owner: i64, bytes: &[u8], extension: &str) -> Result<String, String> {
        let _ = (owner, bytes, extension);
        Err("VIEW_CANVAS: this host keeps no pictures".into())
    }
    /// Any thread: copies a pasted or dropped file, open as `file`, into the owner page's app
    /// temp storage; answers the frame contract's `HostFile` JSON.
    fn import_file(
        &self,
        owner: i64,
        file: &std::fs::File,
        name: &str,
        mime: &str,
    ) -> Result<String, String> {
        let _ = (owner, file, name, mime);
        Err("VIEW_INPUT: this host keeps no files".into())
    }
}

static IMAGE_LOADER: OnceLock<Arc<dyn ImageLoader>> = OnceLock::new();

/// See [`ImageLoader::import_file`].
pub(crate) fn import_file(
    owner: i64,
    file: &std::fs::File,
    name: &str,
    mime: &str,
) -> Result<String, String> {
    match IMAGE_LOADER.get().filter(|_| owner != 0) {
        Some(loader) => loader.import_file(owner, file, name, mime),
        None => Err("VIEW_INPUT: no file importer for this page".into()),
    }
}

/// Install the process image loader; the first call wins.
pub fn set_image_loader(loader: Arc<dyn ImageLoader>) {
    let _ = IMAGE_LOADER.set(loader);
}

/// Hears what became of Logic's typed state writes, and what the View sends Logic, for the page
/// an owner token names. The embedding host installs it; neither crosses JNI.
pub trait StateListener: Send + Sync + 'static {
    fn state(&self, owner: i64, connection: u64, signal: lingxia_view::session::state::StateSignal);
    /// The View worker thread: what the View sends Logic for `connection`, in order.
    fn logic(
        &self,
        owner: i64,
        connection: u64,
        messages: Vec<lingxia_view::session::logic::ToLogic>,
    );
    /// Main thread: a full-screen video asks the window for its orientation, or gives it back.
    fn video_orientation(
        &self,
        owner: i64,
        orientation: Option<lingxia_view::scene::video::Orientation>,
    );
    /// Main thread: page `owner`'s View failed and shows recovery.
    fn failed(&self, owner: i64, failure: &Failure) {
        let _ = (owner, failure);
    }
    /// Main thread: shown page `owner` owed a frame this long; see `HostEvents::frame_gap`.
    fn frame_gap(&self, owner: i64, owed_ms: u64) {
        let _ = (owner, owed_ms);
    }
    /// Main thread: page `owner` was shown blank this long; see `HostEvents::blank_shown`.
    fn blank_shown(&self, owner: i64, blank_ms: u64) {
        let _ = (owner, blank_ms);
    }
    /// The View worker thread: a line page `owner`'s `console` wrote.
    fn console(&self, owner: i64, level: log::Level, message: &str) {
        let _ = owner;
        log::log!(target: "lingxia_view::console", level, "{message}");
    }
    /// Main thread: reconcile embedded `<webview>` mounts for `owner`.
    fn sync_webviews(&self, owner: i64, mounts: &[lingxia_view::scene::webview::WebViewMount]) {
        let _ = (owner, mounts);
    }
    /// Main thread: exit web-initiated fullscreen on `web_id` for `owner`.
    fn exit_webview_fullscreen(&self, owner: i64, web_id: &str) {
        let _ = (owner, web_id);
    }
    /// Main thread: what the page asks of the document in `web_id`.
    fn command_webview(&self, owner: i64, web_id: &str, command: lingxia_view::WebViewCommand) {
        let _ = (owner, web_id, command);
    }
    /// Main thread: tear down all embedded `<webview>` mounts for `owner`.
    fn clear_webviews(&self, owner: i64) {
        let _ = owner;
    }
    /// Any thread: system high-contrast preference observed during environment sampling.
    fn high_contrast(&self, high_contrast: bool) {
        let _ = high_contrast;
    }
}

static STATE_LISTENER: OnceLock<Arc<dyn StateListener>> = OnceLock::new();

/// Install the process state listener; the first call wins.
pub fn set_state_listener(listener: Arc<dyn StateListener>) {
    let _ = STATE_LISTENER.set(listener);
}

/// Where this page's GPU target stands; see [`route`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Target {
    /// No presenter yet, or an attach is in flight.
    Waiting = 0,
    Ready = 1,
    /// Attach failed; frames use the CPU reference renderer.
    Unavailable = 2,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Route {
    Gpu(u64),
    Cpu,
    /// Not ready to take a frame; the host prepares again when the target is.
    Wait,
}

/// A page whose GPU attach is pending must not rasterize on the CPU: that work
/// shares the View worker and would hold up its own attach and other pages.
pub(super) fn route(gpu_built: bool, surface: u64, target: Target) -> Route {
    match (gpu_built, surface, target) {
        (false, _, _) | (true, 0, Target::Unavailable) => Route::Cpu,
        (true, 0, _) => Route::Wait,
        (true, surface, _) => Route::Gpu(surface),
    }
}

pub(super) struct AndroidAdapter {
    platform: Global<JObject<'static>>,
    /// The attached GPU presenter, or 0.
    pub(super) gpu: AtomicU64,
    target: AtomicU8,
    started: Instant,
    /// Names this page to the image loader and the state listener; 0 has neither.
    pub(super) owner: i64,
    pub(super) host: OnceLock<WeakViewHost<AndroidAdapter>>,
    /// In-flight loads; dropping a handle cancels its transport.
    images: Mutex<HashMap<u64, Box<dyn Send>>>,
    /// CPU frames waiting for the raster pool.
    raster: OnceLock<Arc<lingxia_view::renderer::pool::Mailbox<(DisplayList, CommitTicket)>>>,
    /// What the next CPU frame reuses.
    scratch: Arc<lingxia_view::renderer::cpu::PageScratch>,
    /// UI-thread time of the last frame handoff to Java, for the present log.
    reconcile_us: AtomicU64,
    /// A dialog of the top layer is open: the page sits above the host's bars.
    modal: std::sync::atomic::AtomicBool,
    fullscreen: std::sync::atomic::AtomicBool,
    /// The bar-snapshot generation the last presented frame draws; 0 when none.
    chrome_snapshot: AtomicU64,
    orientation: Mutex<Option<lingxia_view::scene::video::Orientation>>,
    /// A window overlay: frames are clear wherever the page draws nothing.
    pub(super) see_through: AtomicBool,
    /// Display frames keep coming for a playing video's new frames, or its layer's place.
    ticking: Arc<AtomicBool>,
    /// The page's surface shows the last CPU frame drawn, so the next copies only its damage.
    pub(crate) window_current: AtomicBool,
    /// The page is the one shown: its CPU frames go ahead of hidden pages' catch-up frames.
    pub(crate) shown: Arc<AtomicBool>,
    /// What each of the page surface's buffers holds, for CPU presents.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    kept: Mutex<lingxia_view::renderer::window_buffers::Kept>,
    /// The video boxes of the last CPU frame shown, and the layer places Java last took.
    layers: Mutex<(Vec<LayerBox>, Vec<LayerPlacement>)>,
    /// Java's facts, sampled again only once it reports a change.
    environment: lingxia_view::platform::EnvironmentCache,
}

pub(super) enum Frame {
    /// Drawn on the render thread while the worker goes on; presented there too.
    #[cfg(all(feature = "gpu", target_os = "android"))]
    Gpu {
        surface: u64,
        revision: u64,
        drawn: Arc<super::render::Drawn>,
    },
    /// Rasterized off the View worker when presented.
    Cpu(DisplayList, CommitTicket),
}

/// Android log priorities: 3 debug, 4 info, 5 warn.
fn write(priority: i32, message: &str) {
    #[cfg(target_os = "android")]
    {
        unsafe extern "C" {
            fn __android_log_write(priority: i32, tag: *const u8, text: *const u8) -> i32;
        }
        if let Ok(text) = std::ffi::CString::new(message) {
            unsafe {
                __android_log_write(
                    priority,
                    c"LingXia.UI".as_ptr().cast(),
                    text.as_ptr().cast(),
                )
            };
        }
    }
    #[cfg(not(target_os = "android"))]
    if priority >= 5 {
        eprintln!("LingXia.UI: {message}");
    }
}

pub(super) fn log(message: &str) {
    write(5, message);
}

#[cfg(all(feature = "gpu", target_os = "android"))]
pub(super) fn info(message: &str) {
    write(4, message);
}

impl AndroidAdapter {
    /// Names this page's CPU frames to a window screenshot.
    pub(super) fn scratch_id(&self) -> u64 {
        self.scratch.id()
    }

    pub(super) fn trim_surface(&self) {
        #[cfg(all(feature = "gpu", target_os = "android"))]
        {
            let surface = self.gpu.load(Ordering::Acquire);
            lingxia_view::renderer::beneath::trim(surface, move || {
                super::render::run(move || super::gpu_surface::trim(surface));
            });
        }
    }

    pub(super) fn new(platform: Global<JObject<'static>>, owner: i64) -> Self {
        Self {
            platform,
            gpu: AtomicU64::new(0),
            // A page that will never attach a GPU surface is on the CPU from its first frame.
            target: AtomicU8::new(if super::gpu_enabled() {
                Target::Waiting
            } else {
                Target::Unavailable
            } as u8),
            started: Instant::now(),
            owner,
            host: OnceLock::new(),
            images: Mutex::new(HashMap::new()),
            raster: OnceLock::new(),
            scratch: lingxia_view::renderer::cpu::PageScratch::registered(),
            reconcile_us: AtomicU64::new(0),
            modal: Default::default(),
            fullscreen: Default::default(),
            chrome_snapshot: AtomicU64::new(0),
            orientation: Default::default(),
            see_through: Default::default(),
            ticking: Default::default(),
            window_current: Default::default(),
            shown: Default::default(),
            kept: Default::default(),
            layers: Default::default(),
            environment: Default::default(),
        }
    }

    /// Something Java's facts read changed: the next frame samples them again.
    pub(super) fn environment_stale(&self) {
        self.environment.invalidate();
    }

    #[cfg_attr(not(all(feature = "gpu", target_os = "android")), allow(dead_code))]
    pub(super) fn set_target(&self, target: Target) {
        self.target.store(target as u8, Ordering::Release);
    }

    fn route(&self) -> Route {
        route(
            super::gpu_enabled(),
            self.gpu.load(Ordering::Acquire),
            self.target(),
        )
    }

    fn target(&self) -> Target {
        match self.target.load(Ordering::Acquire) {
            1 => Target::Ready,
            2 => Target::Unavailable,
            _ => Target::Waiting,
        }
    }

    fn images(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Box<dyn Send>>> {
        self.images.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Places the layer players of the last CPU frame's video boxes (`boxes`, when a frame was
    /// just shown) and hands Java the places that changed; true while that frame draws video.
    fn sync_layers(&self, boxes: Option<Vec<LayerBox>>) -> bool {
        // Held across the call so Java takes places in the order they were made.
        let mut layers = self.layers.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(boxes) = boxes {
            layers.0 = boxes;
        }
        if layers.0.is_empty() && layers.1.is_empty() {
            return false;
        }
        let drawing = !layers.0.is_empty();
        let placed = lingxia_view::renderer::video::place_layers(&layers.0);
        if placed == layers.1 {
            return drawing;
        }
        let ids: Vec<i64> = placed.iter().map(|p| p.layer as i64).collect();
        // Rounded outward: the layer fills the edge pixels the cleared box blends.
        let rects: Vec<i32> = placed
            .iter()
            .flat_map(|p| {
                let [x, y, w, h] = p.rect;
                let (left, top) = (x.floor(), y.floor());
                [
                    left as i32,
                    top as i32,
                    ((x + w).ceil() - left) as i32,
                    ((y + h).ceil() - top) as i32,
                ]
            })
            .collect();
        layers.1 = placed;
        self.java(|env, platform| {
            let id_array = env.new_long_array(ids.len())?;
            id_array.set_region(env, 0, &ids)?;
            let rect_array = env.new_int_array(rects.len())?;
            rect_array.set_region(env, 0, &rects)?;
            env.call_method(
                platform,
                jni_str!("videoLayers"),
                jni_sig!("([J[I)V"),
                &[JValue::Object(&id_array), JValue::Object(&rect_array)],
            )?;
            Ok(())
        });
        drawing
    }

    /// Run `work` with this thread's JNI environment; a thrown Java exception
    /// is logged and cleared.
    /// Whether Java has a surface a CPU frame can be shown on now.
    fn cpu_drawable(&self) -> bool {
        if cfg!(not(target_os = "android")) {
            return true;
        }
        self.java(|env, platform| {
            let surface = env
                .call_method(
                    platform,
                    jni_str!("cpuSurface"),
                    jni_sig!("()Landroid/view/Surface;"),
                    &[],
                )?
                .l()?;
            Ok(!surface.is_null())
        })
    }

    pub(super) fn java<T: Default>(
        &self,
        work: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>,
    ) -> T {
        let result = JavaVM::singleton().and_then(|vm| {
            vm.attach_current_thread(|env| -> jni::errors::Result<T> {
                let platform = env.new_local_ref(&self.platform)?;
                work(env, &platform)
            })
        });
        result.unwrap_or_else(|error| {
            log(&format!("GpuPlatform call failed: {error}"));
            T::default()
        })
    }

    fn void(&self, name: &'static jni::strings::JNIStr) {
        self.java(|env, platform| {
            env.call_method(platform, name, jni_sig!("()V"), &[])?;
            Ok(())
        })
    }

    fn int(&self, name: &'static jni::strings::JNIStr, value: i32) {
        self.java(|env, platform| {
            env.call_method(platform, name, jni_sig!("(I)V"), &[JValue::Int(value)])?;
            Ok(())
        })
    }

    fn flag(&self, name: &'static jni::strings::JNIStr, value: bool) {
        self.java(|env, platform| {
            env.call_method(platform, name, jni_sig!("(Z)V"), &[JValue::Bool(value)])?;
            Ok(())
        })
    }
}

fn node(index: usize) -> i32 {
    i32::try_from(index).unwrap_or(-1)
}

impl Presenter for AndroidAdapter {
    type Frame = Frame;

    fn prepare(
        &self,
        mut display: DisplayList,
        _: SurfaceTicket,
        generation: CommitTicket,
    ) -> Result<Option<Frame>, String> {
        if self.see_through.load(Ordering::Relaxed) {
            #[cfg(all(feature = "gpu", target_os = "android"))]
            lingxia_view::renderer::beneath::see_through(
                &mut display,
                self.owner,
                self.gpu.load(Ordering::Acquire),
                |id| super::gpu_surface::presenter(id).ok().flatten(),
            );
            #[cfg(not(all(feature = "gpu", target_os = "android")))]
            display.set_see_through();
        } else {
            lingxia_view::renderer::beneath::presents(self.owner, self.gpu.load(Ordering::Acquire));
        }
        match self.route() {
            Route::Wait => return Ok(None),
            #[cfg(all(feature = "gpu", target_os = "android"))]
            Route::Gpu(surface) => {
                // Players on this route draw as textures: no layer stays placed.
                self.layers
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .0
                    .clear();
                return Ok(Some(Frame::Gpu {
                    surface,
                    revision: generation.get(),
                    drawn: super::render::draw(
                        super::gpu_surface::BACKEND,
                        surface,
                        generation.get(),
                        display,
                    ),
                }));
            }
            #[cfg(not(all(feature = "gpu", target_os = "android")))]
            Route::Gpu(_) => return Ok(None),
            // A frame Java cannot take would be refused and prepared again at once: a hidden
            // page would rasterize without end. Java asks for a frame when it can take one.
            Route::Cpu if !self.cpu_drawable() => return Ok(None),
            Route::Cpu => {}
        }
        Ok(Some(Frame::Cpu(display, generation)))
    }

    fn on_cpu(&self) -> bool {
        self.route() == Route::Cpu
    }

    fn overlay(&self) -> Option<i64> {
        self.see_through
            .load(Ordering::Relaxed)
            .then_some(self.owner)
    }

    fn metrics(&self, frame: &Frame) -> Option<serde_json::Value> {
        Some(match frame {
            #[cfg(all(feature = "gpu", target_os = "android"))]
            Frame::Gpu { .. } => {
                serde_json::json!({"renderer": "sparse-strips", "renderThread": true})
            }
            Frame::Cpu(..) => serde_json::json!({"backend": "vello-cpu"}),
        })
    }

    fn present(&self, frame: Frame) -> Result<bool, String> {
        match frame {
            #[cfg(all(feature = "gpu", target_os = "android"))]
            Frame::Gpu {
                surface,
                revision,
                drawn,
            } => {
                let Some(host) = self.host.get().cloned() else {
                    return Ok(false);
                };
                let ticking = self.ticking.clone();
                super::render::present(surface, revision, drawn, true, move |shown, gpu| {
                    let Some(strong) = host.upgrade() else { return };
                    // The first frame that draws video starts display frames for its frames.
                    if lingxia_view::renderer::surfaces::keeps_video(surface)
                        && !ticking.swap(true, Ordering::AcqRel)
                    {
                        let host = host.clone();
                        strong.adapter().post(Box::new(move || {
                            if let Some(host) = host.upgrade() {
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
                let shown = self.shown.clone();
                self.raster
                    .get_or_init(|| {
                        lingxia_view::renderer::pool::Mailbox::ranked(
                            move |(display, generation)| {
                                host.draw_deferred(generation, |host| {
                                    rasterize(host, display, generation)
                                })
                            },
                            move || shown.load(Ordering::Acquire),
                        )
                    })
                    .submit((display, generation));
                Ok(true)
            }
        }
    }

    fn deferred(&self, _: &Frame) -> bool {
        true
    }

    fn release_transient(&self) {
        self.scratch.release();
        #[cfg(all(feature = "gpu", target_os = "android"))]
        {
            let surface = self.gpu.load(Ordering::Acquire);
            super::render::run(move || super::gpu_surface::release_transient(surface));
        }
    }
}

/// Raster thread. Every frame is reported once, shown or dropped; the host re-prepares
/// a dropped one.
fn rasterize(host: &WeakViewHost<AndroidAdapter>, display: DisplayList, generation: CommitTicket) {
    let Some(host) = host.upgrade() else {
        return;
    };
    let (epoch, mut scratch) = host.adapter().scratch.take();
    let boxes = lingxia_view::renderer::video::layer_boxes(&display);
    // A page shown again with nothing new: its window still shows this frame.
    if host.adapter().window_current.load(Ordering::Acquire)
        && scratch.unchanged_since_release(&display)
    {
        host.adapter().scratch.put(epoch, scratch);
        return finish(&host, generation, true, boxes);
    }
    scratch.set_hidden(!host.adapter().shown.load(Ordering::Acquire));
    let started = Instant::now();
    let frame = match display.rasterize_with(&mut scratch) {
        Ok(frame) => frame,
        Err(error) => {
            host.deferred_presented(generation, false);
            return host.fail(error);
        }
    };
    let raster_us = started.elapsed().as_micros();
    let started = Instant::now();
    let (width, height) = (frame.pixels.width(), frame.pixels.height());
    let damage = frame.damage;
    let mut pixels = frame.pixels;
    let bytes = pixels.data_as_u8_slice_mut();
    let presented = host.adapter().java(|env, platform| {
        #[cfg(target_os = "android")]
        {
            let surface = env
                .call_method(
                    platform,
                    jni_str!("cpuSurface"),
                    jni_sig!("()Landroid/view/Surface;"),
                    &[],
                )?
                .l()?;
            // Only a window that showed the previous frame can keep what did not change; one
            // this frame never reaches does not show it.
            let shown_before = host.adapter().window_current.swap(false, Ordering::AcqRel);
            if surface.is_null() {
                return Ok(false);
            }
            let change = damage.filter(|_| shown_before);
            // Nothing changed: the window already shows this frame.
            if change.is_some_and(|[x0, y0, x1, y1]| x0 >= x1 || y0 >= y1) {
                host.adapter().window_current.store(true, Ordering::Release);
                return Ok(true);
            }
            let mut kept = host
                .adapter()
                .kept
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            if !shown_before {
                kept.forget();
            }
            kept.begin(change);
            // SAFETY: `env` is this thread's and `surface` a live Surface Java just returned.
            match unsafe {
                super::cpu_surface::present(
                    env.get_raw(),
                    surface.as_raw(),
                    bytes,
                    width,
                    height,
                    &mut kept,
                )
            } {
                super::cpu_surface::Present::Shown => {
                    host.adapter().window_current.store(true, Ordering::Release);
                    return Ok(true);
                }
                super::cpu_surface::Present::Refused => return Ok(false),
                // Java draws it, into buffers this no longer follows.
                super::cpu_surface::Present::Unsupported => kept.forget(),
            }
        }
        // Java copies the premultiplied RGBA bytes into its kept bitmap during the call.
        // SAFETY: `bytes` outlives the call, and Java reads the buffer only inside it.
        let buffer = unsafe { env.new_direct_byte_buffer(bytes.as_mut_ptr(), bytes.len())? };
        env.call_method(
            platform,
            jni_str!("presentPixels"),
            jni_sig!("(Ljava/nio/ByteBuffer;II)Z"),
            &[
                JValue::Object(&buffer),
                JValue::Int(i32::from(width)),
                JValue::Int(i32::from(height)),
            ],
        )?
        .z()
    });
    write(
        3,
        &format!(
            "CPU_PRESENT generation={} rasterUs={raster_us} presentUs={} shown={presented} damage={damage:?}",
            generation.get(),
            started.elapsed().as_micros(),
        ),
    );
    scratch.recycle(pixels);
    host.adapter().scratch.put(epoch, scratch);
    finish(&host, generation, presented, boxes);
}

fn finish(
    host: &ViewHost<AndroidAdapter>,
    generation: CommitTicket,
    presented: bool,
    boxes: Vec<LayerBox>,
) {
    // The first frame that draws video starts display frames, which keep its layers placed.
    if presented
        && host.adapter().sync_layers(Some(boxes))
        && !host.adapter().ticking.swap(true, Ordering::AcqRel)
    {
        let weak = host.downgrade();
        host.adapter().post(Box::new(move || {
            if let Some(host) = weak.upgrade() {
                host.tick();
            }
        }));
    }
    host.deferred_presented(generation, presented);
}

impl FrameScheduler for AndroidAdapter {
    fn tick(&self) -> bool {
        #[cfg(all(feature = "gpu", target_os = "android"))]
        let gpu = lingxia_view::renderer::surfaces::tick(self.gpu.load(Ordering::Acquire));
        #[cfg(not(all(feature = "gpu", target_os = "android")))]
        let gpu = false;
        let ticking = self.sync_layers(None) || gpu;
        self.ticking.store(ticking, Ordering::Release);
        ticking
    }

    fn request_vsync(&self) {
        self.void(jni_str!("requestVsync"));
    }
}

impl MainThread for AndroidAdapter {
    fn post(&self, task: Task) {
        self.post_after(Duration::ZERO, task);
    }
    fn post_after(&self, delay: Duration, task: Task) {
        let task = Box::into_raw(Box::new(task)) as i64;
        let delay = i64::try_from(delay.as_millis()).unwrap_or(i64::MAX);
        let posted = self.java(|env, platform| {
            env.call_method(
                platform,
                jni_str!("post"),
                jni_sig!("(JJ)V"),
                &[JValue::Long(task), JValue::Long(delay)],
            )?;
            Ok(true)
        });
        if !posted {
            // SAFETY: Java never received the pointer.
            drop(unsafe { Box::from_raw(task as *mut Task) });
        }
    }
}

impl EnvironmentSource for AndroidAdapter {
    fn reading_time(&self) -> Option<Duration> {
        let ms = self.java(|env, platform| {
            env.call_method(platform, jni_str!("readingTimeMs"), jni_sig!("()I"), &[])?
                .i()
        });
        u64::try_from(ms)
            .ok()
            .filter(|ms| *ms > 0)
            .map(Duration::from_millis)
    }

    fn environment(&self) -> Option<FrameEnvironment> {
        let environment = self.environment.get(|| self.sample_environment())?;
        if self.target() == Target::Unavailable {
            self.scratch.prepare(environment.width, environment.height);
        }
        Some(environment)
    }
}

impl AndroidAdapter {
    fn sample_environment(&self) -> Option<FrameEnvironment> {
        let encoded = self.java(|env, platform| {
            let value = env
                .call_method(
                    platform,
                    jni_str!("environment"),
                    jni_sig!("()Ljava/lang/String;"),
                    &[],
                )?
                .l()?;
            if value.is_null() {
                return Ok(None);
            }
            Ok(Some(env.cast_local::<JString>(value)?.try_to_string(env)?))
        })?;
        let facts: serde_json::Value = serde_json::from_str(&encoded)
            .map_err(|error| log(&format!("VIEW_ENVIRONMENT: {error}")))
            .ok()?;
        let number = |key: &str| facts[key].as_f64().unwrap_or(0.0) as f32;
        let edges = |key: &str| {
            let mut edges = [0.0; 4];
            for (edge, value) in edges.iter_mut().zip(facts[key].as_array()?) {
                *edge = value.as_f64()? as f32;
            }
            Some(edges)
        };
        let text_scale = facts["text_scale"].as_array().map(|rows| {
            rows.iter()
                .filter_map(|row| Some([row[0].as_f64()? as f32, row[1].as_f64()? as f32]))
                .collect()
        });
        let (width, height) = (
            u32::try_from(facts["width"].as_u64()?).ok()?,
            u32::try_from(facts["height"].as_u64()?).ok()?,
        );
        let high_contrast = facts["high_contrast"].as_bool().unwrap_or(false);
        if let Some(listener) = STATE_LISTENER.get() {
            listener.high_contrast(high_contrast);
        }
        DeviceFacts {
            width,
            height,
            scale: number("scale"),
            os: "android".into(),
            dark: facts["dark"].as_bool().unwrap_or(false),
            system_insets: edges("system_insets")?,
            chrome_insets: edges("chrome_insets")?,
            keyboard: number("keyboard"),
            locale: facts["locale"].as_str().unwrap_or_default().to_owned(),
            fine_pointer: facts["fine_pointer"].as_bool().unwrap_or(false),
            animation_scale: facts["animation_scale"].as_f64().map_or(1.0, |v| v as f32),
            reduce_motion: facts["reduce_motion"].as_bool().unwrap_or(false),
            high_contrast,
            text_scale,
            hour_cycle: facts["hour_cycle"].as_str().map(str::to_owned),
            // java.util.Calendar counts 1 = Sunday.
            first_weekday: facts["first_weekday"]
                .as_u64()
                .and_then(DeviceFacts::weekday_from_sunday_first),
            time_zone: facts["time_zone"].as_str().map(str::to_owned),
            hinge: facts.get("hinge").filter(|h| !h.is_null()).cloned(),
            // Bar and optional bar-local selection rect in device pixels.
            tab_bar: facts["tab_bar"].as_array().and_then(|shape| {
                let n = |i: usize| shape.get(i)?.as_f64().map(|v| v as f32);
                Some(lingxia_view::platform::ChromeShape {
                    rect: [n(0)?, n(1)?, n(2)?, n(3)?],
                    radius: n(4)?,
                    lens: match (n(5), n(6), n(7), n(8)) {
                        (Some(x), Some(y), Some(w), Some(h)) => Some([x, y, w, h]),
                        _ => None,
                    },
                })
            }),
        }
        .environment()
    }
}

impl ImageProvider for AndroidAdapter {
    fn fetch(&self, id: u64, source: &str) {
        let Some(host) = self.host.get().cloned() else {
            return;
        };
        let Some(loader) = IMAGE_LOADER.get().filter(|_| self.owner != 0) else {
            if let Some(host) = host.upgrade() {
                host.image_loaded(
                    id,
                    Err("E_INVALID_ARG: no image loader for this page".into()),
                );
            }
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
        let handle = loader.load(self.owner, source.into(), done);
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
        let (loader, owner) = (IMAGE_LOADER.get()?.clone(), self.owner);
        (owner != 0).then(|| {
            Arc::new(move |bytes: &[u8], extension: &str| {
                loader.write_picture(owner, bytes, extension)
            }) as lingxia_view::platform::PictureWriter
        })
    }
    fn video_resolver(&self) -> Option<lingxia_view::scene::video::VideoResolver> {
        let (loader, owner) = (IMAGE_LOADER.get()?.clone(), self.owner);
        (owner != 0).then(|| {
            Arc::new(move |source: &str| loader.video_url(owner, source))
                as lingxia_view::scene::video::VideoResolver
        })
    }
}

/// `GpuPlatform.announce` event codes.
fn event_code(event: &AccessibilityEffect) -> Option<(i32, u32)> {
    Some(match event {
        AccessibilityEffect::Focused { id } => (0, *id),
        AccessibilityEffect::FocusCleared { id } => (1, *id),
        AccessibilityEffect::InputFocused { id } => (2, *id),
        AccessibilityEffect::HoverEnter { id } => (3, *id),
        AccessibilityEffect::HoverExit { id } => (4, *id),
        AccessibilityEffect::Change(Event::ValueChanged { id }) => (5, *id),
        AccessibilityEffect::Change(Event::ContentChanged) => (6, u32::MAX),
        AccessibilityEffect::Change(_) => return None,
    })
}

impl AccessibilitySink for AndroidAdapter {
    fn announce(&self, events: &[AccessibilityEffect]) {
        for event in events {
            self.java(|env, platform| {
                if let Some((code, id)) = event_code(event) {
                    env.call_method(
                        platform,
                        jni_str!("announce"),
                        jni_sig!("(II)V"),
                        &[JValue::Int(code), JValue::Int(id as i32)],
                    )?;
                    return Ok(());
                }
                match event {
                    AccessibilityEffect::Change(Event::TextChanged {
                        id,
                        before,
                        after,
                        secure,
                    }) => {
                        let (before, after) = (env.new_string(before)?, env.new_string(after)?);
                        env.call_method(
                            platform,
                            jni_str!("announceText"),
                            jni_sig!("(IZLjava/lang/String;Ljava/lang/String;)V"),
                            &[
                                JValue::Int(*id as i32),
                                JValue::Bool(*secure),
                                JValue::Object(&before),
                                JValue::Object(&after),
                            ],
                        )?;
                    }
                    AccessibilityEffect::Change(Event::SelectionChanged {
                        id,
                        text,
                        start,
                        end,
                        secure,
                    }) => {
                        let text = env.new_string(text)?;
                        env.call_method(
                            platform,
                            jni_str!("announceSelection"),
                            jni_sig!("(IZLjava/lang/String;II)V"),
                            &[
                                JValue::Int(*id as i32),
                                JValue::Bool(*secure),
                                JValue::Object(&text),
                                JValue::Int(*start as i32),
                                JValue::Int(*end as i32),
                            ],
                        )?;
                    }
                    AccessibilityEffect::Change(Event::Announce {
                        id,
                        text,
                        assertive,
                    }) => {
                        let text = env.new_string(text)?;
                        env.call_method(
                            platform,
                            jni_str!("announceLive"),
                            jni_sig!("(ILjava/lang/String;Z)V"),
                            &[
                                JValue::Int(*id as i32),
                                JValue::Object(&text),
                                JValue::Bool(*assertive),
                            ],
                        )?;
                    }
                    _ => {}
                }
                Ok(())
            });
        }
    }
    fn clicked(&self) {
        self.void(jni_str!("announceClicked"));
    }
}

impl InputMethod for AndroidAdapter {
    fn reconcile(&self, frame: &FrameSnapshot) {
        let started = Instant::now();
        // Only the focused editor crosses every frame; the rest is pulled when read.
        let nodes = &frame.frame.nodes;
        let editor = nodes
            .iter()
            .find(|node| {
                node.input
                    .as_ref()
                    .is_some_and(|input| input.enabled && input.edit_token.is_some_and(|t| t > 0))
            })
            .and_then(|node| serde_json::to_string(node).ok());
        let selection = nodes
            .iter()
            .any(|node| node.input.is_none() && node.text_selection.is_some());
        self.java(|env, platform| {
            let editor = match &editor {
                Some(editor) => JObject::from(env.new_string(editor)?),
                None => JObject::null(),
            };
            env.call_method(
                platform,
                jni_str!("frame"),
                jni_sig!("(JLjava/lang/String;ZF)V"),
                &[
                    JValue::Long(frame.generation.get() as i64),
                    JValue::Object(&editor),
                    JValue::Bool(selection),
                    JValue::Float(frame.scale),
                ],
            )?;
            Ok(())
        });
        self.reconcile_us
            .store(started.elapsed().as_micros() as u64, Ordering::Relaxed);
    }
    fn focus(&self, editor: &Dispatch, _: &FrameSnapshot) {
        let Dispatch::Editor {
            node: index,
            commit,
            point,
            word,
            ..
        } = editor
        else {
            return;
        };
        let [x, y] = point.unwrap_or([f32::NAN; 2]);
        self.java(|env, platform| {
            env.call_method(
                platform,
                jni_str!("imeFocus"),
                jni_sig!("(IJZFFZ)V"),
                &[
                    JValue::Int(node(*index)),
                    JValue::Long(commit.get() as i64),
                    JValue::Bool(point.is_some()),
                    JValue::Float(x),
                    JValue::Float(y),
                    JValue::Bool(*word),
                ],
            )?;
            Ok(())
        })
    }
    fn autofill_ended(&self) {
        self.void(jni_str!("autofillEnded"));
    }
    fn activation(&self) {
        self.void(jni_str!("imeActivation"));
    }
    fn hold_input(&self, hold: Hold) {
        let state = match hold {
            Hold::Begin => 0,
            Hold::End => 1,
            Hold::Drop => 2,
        };
        self.java(|env, platform| {
            env.call_method(
                platform,
                jni_str!("imeHold"),
                jni_sig!("(I)V"),
                &[JValue::Int(state)],
            )?;
            Ok(())
        });
    }
    fn editor_key_left(&self, _: lingxia_view::interaction::view::Key) {
        self.void(jni_str!("imeKeyLeft"));
    }
    fn reset(&self) {
        self.void(jni_str!("imeReset"));
    }
    fn edit_text(&self, index: usize, text: Option<&str>, start: i32, end: i32) -> EditOutcome {
        let code = self.java(|env, platform| {
            let text = match text {
                Some(text) => JObject::from(env.new_string(text)?),
                None => JObject::null(),
            };
            env.call_method(
                platform,
                jni_str!("editText"),
                jni_sig!("(ILjava/lang/String;II)I"),
                &[
                    JValue::Int(node(index)),
                    JValue::Object(&text),
                    JValue::Int(start),
                    JValue::Int(end),
                ],
            )?
            .i()
            .map(Some)
        });
        // `GpuPlatform.editText`: 0 applied, 1 not ready, anything else failed.
        match code {
            Some(0) => EditOutcome::Applied,
            Some(1) => EditOutcome::NotReady,
            _ => EditOutcome::Failed,
        }
    }
}

impl Feedback for AndroidAdapter {
    fn apply(&self, effects: &[Effect]) {
        for effect in effects {
            match effect {
                Effect::Press { node: index, .. } => self.int(jni_str!("press"), node(*index)),
                Effect::ClearPress => self.void(jni_str!("clearPress")),
                Effect::FocusRing { node: index, .. } => {
                    self.int(jni_str!("focusRing"), node(*index))
                }
                Effect::ClearFocusRing => self.void(jni_str!("clearFocusRing")),
                Effect::Claim { exclusive } => self.flag(jni_str!("claim"), *exclusive),
                Effect::ArmLongPress => self.void(jni_str!("armLongPress")),
                Effect::CancelLongPress => self.void(jni_str!("cancelLongPress")),
                Effect::Fling {
                    region,
                    horizontal,
                    velocity,
                } => self.java(|env, platform| {
                    let region = env.new_string(region)?;
                    env.call_method(
                        platform,
                        jni_str!("fling"),
                        jni_sig!("(Ljava/lang/String;ZF)V"),
                        &[
                            JValue::Object(&region),
                            JValue::Bool(*horizontal),
                            JValue::Float(*velocity),
                        ],
                    )?;
                    Ok(())
                }),
                Effect::StopFling => self.void(jni_str!("stopFling")),
                Effect::Clicked => self.void(jni_str!("clicked")),
                Effect::Haptic { pulse } => self.java(|env, platform| {
                    let pulse = env.new_string(pulse.as_str())?;
                    env.call_method(
                        platform,
                        jni_str!("haptic"),
                        jni_sig!("(Ljava/lang/String;)V"),
                        &[JValue::Object(&pulse)],
                    )?;
                    Ok(())
                }),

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

/// `GpuPlatform.recovery` codes; -1 clears.
fn recovery_codes(failure: &Failure) -> (i32, i32) {
    (failure.message.code(), RecoveryAction::code(failure.action))
}

impl HostEvents for AndroidAdapter {
    fn loaded(&self) {
        self.void(jni_str!("loaded"));
    }
    fn presented(&self, frame: &FrameSnapshot, timing: &FrameTiming) {
        let modal = frame.metrics.top_layer_open;
        if self.modal.swap(modal, Ordering::Relaxed) != modal {
            self.flag(jni_str!("topLayer"), modal);
        }
        let fullscreen = frame.metrics.video_fullscreen;
        if self.fullscreen.swap(fullscreen, Ordering::Relaxed) != fullscreen {
            self.flag(jni_str!("videoFullscreen"), fullscreen);
        }
        // The host hides a bar only once a frame on screen draws its snapshot.
        let chrome = frame.metrics.chrome_snapshot;
        if self.chrome_snapshot.swap(chrome, Ordering::Relaxed) != chrome {
            let generation = i64::try_from(chrome).unwrap_or(i64::MAX);
            self.java(|env, platform| {
                env.call_method(
                    platform,
                    jni_str!("chromeSnapshot"),
                    jni_sig!("(J)V"),
                    &[JValue::Long(generation)],
                )?;
                Ok(())
            });
        }
        let orientation = frame.metrics.video_orientation;
        let changed = {
            let mut held = self.orientation.lock().unwrap_or_else(|p| p.into_inner());
            std::mem::replace(&mut *held, orientation) != orientation
        };
        if changed && let Some(listener) = STATE_LISTENER.get().filter(|_| self.owner != 0) {
            listener.video_orientation(self.owner, orientation);
        }
        let started = Instant::now();
        self.void(jni_str!("presented"));
        if log::log_enabled!(target: "lingxia_view", log::Level::Debug) {
            let metrics = serde_json::to_string(&frame.metrics).unwrap_or_default();
            write(
                3,
                &format!(
                    "present generation={} surface={} size={}x{} workerMs={} workerQueueUs={} uiWaitUs={} uiUs={} reconcileUs={} presentedUs={} rebuild={} caretVisible={} nodes={} images={} metrics={metrics}",
                    frame.generation.get(),
                    self.gpu.load(Ordering::Acquire),
                    frame.width,
                    frame.height,
                    timing.worker_us / 1000,
                    timing.queue_us,
                    timing.wait_us,
                    timing.main_us,
                    self.reconcile_us.load(Ordering::Relaxed),
                    started.elapsed().as_micros(),
                    timing.rebuild,
                    timing.caret_visible,
                    frame.frame.nodes.len(),
                    frame.loaded_images,
                ),
            );
        }
    }
    fn state(
        &self,
        connection: ConnectionTicket,
        signal: lingxia_view::session::state::StateSignal,
    ) {
        if let Some(listener) = STATE_LISTENER.get().filter(|_| self.owner != 0) {
            listener.state(self.owner, connection.get(), signal);
        }
    }
    fn logic(
        &self,
        connection: ConnectionTicket,
        messages: Vec<lingxia_view::session::logic::ToLogic>,
    ) {
        if let Some(listener) = STATE_LISTENER.get().filter(|_| self.owner != 0) {
            listener.logic(self.owner, connection.get(), messages);
        }
    }
    fn restart(&self, connection: ConnectionTicket) -> bool {
        self.java(|env, platform| {
            env.call_method(
                platform,
                jni_str!("restart"),
                jni_sig!("(J)Z"),
                &[JValue::Long(connection.get() as i64)],
            )?
            .z()
        })
    }
    fn frame_gap(&self, owed: std::time::Duration) {
        if let Some(listener) = STATE_LISTENER.get().filter(|_| self.owner != 0) {
            listener.frame_gap(self.owner, owed.as_millis() as u64);
        }
    }
    fn blank_shown(&self, blank: std::time::Duration) {
        if let Some(listener) = STATE_LISTENER.get().filter(|_| self.owner != 0) {
            listener.blank_shown(self.owner, blank.as_millis() as u64);
        }
    }
    fn recovery(&self, failure: Option<&Failure>) {
        if let (Some(failure), Some(listener)) =
            (failure, STATE_LISTENER.get().filter(|_| self.owner != 0))
        {
            listener.failed(self.owner, failure);
        }
        let (message, action) = failure.map_or((-1, -1), recovery_codes);
        let retained = failure.is_some_and(|f| !f.covers_page());
        let error = failure.map(|f| f.error.as_str()).unwrap_or_default();
        let detail = failure
            .and_then(|f| f.detail.as_deref())
            .unwrap_or_default();
        self.java(|env, platform| {
            let error = env.new_string(error)?;
            let detail = env.new_string(detail)?;
            env.call_method(
                platform,
                jni_str!("recovery"),
                jni_sig!("(IIZLjava/lang/String;Ljava/lang/String;)V"),
                &[
                    JValue::Int(message),
                    JValue::Int(action),
                    JValue::Bool(retained),
                    JValue::Object(&error),
                    JValue::Object(&detail),
                ],
            )?;
            Ok(())
        })
    }
    fn can_paste(&self) -> bool {
        self.java(|env, platform| {
            env.call_method(platform, jni_str!("canPaste"), jni_sig!("()Z"), &[])?
                .z()
        })
    }
    fn text_menu(&self, menu: Option<&lingxia_view::session::host::TextMenu>) {
        let encoded = menu.and_then(|menu| serde_json::to_string(menu).ok());
        self.java(|env, platform| {
            let menu = match &encoded {
                Some(menu) => JObject::from(env.new_string(menu)?),
                None => JObject::null(),
            };
            env.call_method(
                platform,
                jni_str!("textMenu"),
                jni_sig!("(Ljava/lang/String;)V"),
                &[JValue::Object(&menu)],
            )?;
            Ok(())
        })
    }
    fn cursor(&self, cursor: Option<lingxia_view::interaction::cursor::Cursor>) {
        self.java(|env, platform| {
            let name = match cursor {
                Some(cursor) => JObject::from(env.new_string(cursor.name())?),
                None => JObject::null(),
            };
            env.call_method(
                platform,
                jni_str!("cursor"),
                jni_sig!("(Ljava/lang/String;)V"),
                &[JValue::Object(&name)],
            )?;
            Ok(())
        })
    }
    fn revealed(&self, hold_surface: bool) {
        self.flag(jni_str!("revealed"), hold_surface);
    }
    fn uncover(&self) {
        self.void(jni_str!("uncover"));
    }
    fn host_chrome(&self, chrome: &lingxia_view::platform::HostChrome) {
        let argb = |[r, g, b, a]: [u8; 4]| JValue::Int(i32::from_be_bytes([a, r, g, b]));
        self.java(|env, platform| {
            env.call_method(
                platform,
                jni_str!("hostChrome"),
                jni_sig!("(IIIIIIZ)V"),
                &[
                    argb(chrome.canvas),
                    argb(chrome.bar),
                    argb(chrome.bar_line),
                    argb(chrome.content),
                    argb(chrome.content_muted),
                    argb(chrome.accent),
                    JValue::Bool(chrome.dark),
                ],
            )?;
            Ok(())
        })
    }
    fn write_clipboard(&self, content: &ClipboardContent, done: ClipboardDone) {
        // Java hands it back once, through `nativeCopied`.
        let done = Box::into_raw(Box::new(done));
        let handed = self.java(|env, platform| {
            let text = env.new_string(&content.text)?;
            let html = match &content.html {
                Some(html) => JObject::from(env.new_string(html)?),
                None => JObject::null(),
            };
            env.call_method(
                platform,
                jni_str!("copy"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;J)V"),
                &[
                    JValue::Object(&text),
                    JValue::Object(&html),
                    JValue::Long(done as i64),
                ],
            )?;
            Ok(true)
        });
        if !handed {
            // SAFETY: the call never reached Java, so the box is still ours.
            drop(unsafe { Box::from_raw(done) });
        }
    }
    fn warn(&self, message: &str) {
        log(message);
    }

    fn console(&self, level: log::Level, message: &str) {
        match STATE_LISTENER.get().filter(|_| self.owner != 0) {
            Some(listener) => listener.console(self.owner, level, message),
            None => log::log!(target: "lingxia_view::console", level, "{message}"),
        }
    }

    fn debug(&self, message: &str) {
        write(3, message);
    }

    fn sync_webviews(&self, mounts: &[lingxia_view::scene::webview::WebViewMount]) {
        // A page on the CPU by design draws its web views from pictures Java captures; one
        // whose GPU attach failed has no such capture.
        if self.target() == Target::Unavailable
            && super::gpu_enabled()
            && let Some(host) = self.host.get().and_then(WeakViewHost::upgrade)
        {
            host.refuse_webviews(
                mounts,
                lingxia_view::WebViewFailure::Unsupported,
                "GPU composition is unavailable on this device",
            );
            return;
        }
        if let Some(listener) = STATE_LISTENER.get().filter(|_| self.owner != 0) {
            listener.sync_webviews(self.owner, mounts);
        }
    }

    fn picture_webviews(&self, web_ids: &[String], scale: f32) {
        // A GPU page draws its web views from their capture textures instead.
        if super::gpu_enabled() || web_ids.is_empty() {
            return;
        }
        let ids = web_ids.join("\n");
        self.java(|env, platform| {
            let ids = env.new_string(ids)?;
            env.call_method(
                platform,
                jni_str!("pictureWebViews"),
                jni_sig!("(Ljava/lang/String;F)V"),
                &[JValue::Object(&ids), JValue::Float(scale)],
            )?;
            Ok(())
        })
    }

    fn exit_webview_fullscreen(&self, web_id: &str) {
        if let Some(listener) = STATE_LISTENER.get().filter(|_| self.owner != 0) {
            listener.exit_webview_fullscreen(self.owner, web_id);
        }
    }

    fn command_webview(&self, web_id: &str, command: lingxia_view::WebViewCommand) {
        if let Some(listener) = STATE_LISTENER.get().filter(|_| self.owner != 0) {
            listener.command_webview(self.owner, web_id, command);
        }
    }

    fn clear_webviews(&self) {
        if let Some(listener) = STATE_LISTENER.get().filter(|_| self.owner != 0) {
            listener.clear_webviews(self.owner);
        }
    }
}

impl Clock for AndroidAdapter {
    fn now(&self) -> Duration {
        self.started.elapsed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_gpu_targets_wait_instead_of_rasterizing() {
        assert_eq!(route(true, 0, Target::Waiting), Route::Wait);
        assert_eq!(route(true, 0, Target::Ready), Route::Wait);
        assert_eq!(
            route(true, 7, Target::Waiting),
            Route::Gpu(7),
            "re-attach keeps its presenter"
        );
        assert_eq!(route(true, 7, Target::Ready), Route::Gpu(7));
        assert_eq!(route(true, 0, Target::Unavailable), Route::Cpu);
        assert_eq!(
            route(false, 0, Target::Waiting),
            Route::Cpu,
            "CPU-only builds never wait"
        );
    }
}
