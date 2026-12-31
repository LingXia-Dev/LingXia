//! GPU presenters bound to platform windows, shared by the Apple and Harmony adapters. Every
//! call but `route`, `landed` and `describe` runs on the render thread; one registry shares the device
//! context between pages.
use super::gpu::{Presenter, SurfaceSource};
use super::render_thread::PresenterFn;
use image::ImageEncoder;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, Instant};

static NEXT: AtomicU64 = AtomicU64::new(1);
pub type Shared = Arc<Mutex<Presenter>>;
/// Held only to look up or insert; each presenter has its own lock, so one
/// page's encode or attach never blocks another page's present.
static SURFACES: LazyLock<Mutex<HashMap<u64, Shared>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// The device domain of the last presenter, kept once every presenter has gone: a page
/// replaced by another (a relaunch, going home) detaches before the next attaches, and a new
/// domain is a new device whose pipelines compile from scratch, hundreds of ms of a blank page.
static RETAINED: Mutex<Option<super::gpu::Context>> = Mutex::new(None);

fn retained() -> MutexGuard<'static, Option<super::gpu::Context>> {
    RETAINED.lock().unwrap_or_else(|p| p.into_inner())
}

/// Opens the GPU device and builds the renderer while the first page loads, once per process.
/// The first attach waits for it, and would otherwise do the same work itself.
pub fn warm() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        super::render_thread::run(|| {
            let _binding = gpu_binding();
            if retained().is_some() {
                return;
            }
            let context = super::gpu::Context::default();
            match context.warm() {
                Ok(true) => *retained() = Some(context),
                Ok(false) => {}
                Err(error) => {
                    log::warn!(target: "lingxia_view", "VIEW_SURFACE: warming the GPU: {error}")
                }
            }
        });
    });
}

fn registry() -> Result<MutexGuard<'static, HashMap<u64, Shared>>, String> {
    SURFACES
        .lock()
        .map_err(|_| "VIEW_SURFACE: poisoned presenters".into())
}

/// Presenters share one device: binding a surface (configure waits for the device to idle)
/// must not overlap another page's draw or present, which run side by side otherwise.
static GPU: RwLock<()> = RwLock::new(());

fn gpu_work() -> RwLockReadGuard<'static, ()> {
    GPU.read().unwrap_or_else(|p| p.into_inner())
}

fn gpu_binding() -> RwLockWriteGuard<'static, ()> {
    GPU.write().unwrap_or_else(|p| p.into_inner())
}

/// Starts the error of a device that could not be opened or was lost.
const LOST: &str = "VIEW_GPU_LOST";

/// A presenter on `context`. A driver that has lost its device panics inside wgpu instead of
/// answering; that is an error here, so the caller can move to another device or the CPU.
fn open(
    context: super::gpu::Context,
    source: SurfaceSource,
    width: u32,
    height: u32,
) -> Result<Presenter, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        Presenter::with_fallback(context, source, width, height)
    }))
    .unwrap_or_else(|panic| {
        super::sentinel::abandoned();
        let message = panic
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
            .unwrap_or("non-string panic");
        Err(format!("{LOST}: {message}"))
    })
}

/// No device could be opened: attaches are refused until the next attempt is due, so a page
/// goes to the CPU renderer at once instead of waiting on a driver that takes seconds to fail.
#[derive(Default)]
struct Down {
    until: Option<Instant>,
    failures: u32,
}

impl Down {
    const FIRST: Duration = Duration::from_secs(30);
    const LONGEST: Duration = Duration::from_secs(480);

    fn wait(&self, now: Instant) -> Option<Duration> {
        self.until
            .and_then(|until| until.checked_duration_since(now))
            .filter(|left| !left.is_zero())
    }

    fn failed(&mut self, now: Instant) {
        let wait = Self::FIRST
            .saturating_mul(1 << self.failures.min(8))
            .min(Self::LONGEST);
        self.failures += 1;
        self.until = Some(now + wait);
    }

    fn up(&mut self) {
        *self = Self::default();
    }
}

static DOWN: Mutex<Down> = Mutex::new(Down {
    until: None,
    failures: 0,
});

fn lock_down() -> MutexGuard<'static, Down> {
    DOWN.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn presenter(id: u64) -> Result<Option<Shared>, String> {
    Ok(registry()?.get(&id).cloned())
}

fn lock(presenter: &Shared) -> Result<MutexGuard<'_, Presenter>, String> {
    // A panic mid-draw or mid-bind leaves a presenter its next bind or frame can start over from.
    Ok(presenter
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()))
}

/// Where a page's GPU target stands; see [`route`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// No presenter yet, or an attach is in flight.
    Waiting,
    Ready,
    /// Attach failed; frames use the CPU reference renderer.
    Unavailable,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Route {
    Gpu(u64),
    Cpu,
    /// Not ready to take a frame; the host prepares again when the target is.
    Wait,
}

/// A page whose GPU attach is pending must not rasterize on the CPU: that work
/// shares the View worker and would hold up its own attach and other pages.
pub fn route(surface: u64, target: Target) -> Route {
    match (surface, target) {
        (0, Target::Unavailable) => Route::Cpu,
        (0, _) => Route::Wait,
        (surface, _) => Route::Gpu(surface),
    }
}

/// Main thread, once an attach came back: `gpu` becomes the page's presenter from now on, and the
/// one it replaces is let go. After a failure that is none, or the page would go on drawing to a
/// presenter without a window.
pub fn landed(gpu: &AtomicU64, attached: &Result<u64, String>) -> Target {
    let id = attached.as_ref().copied().unwrap_or(0);
    let old = gpu.swap(id, Ordering::AcqRel);
    if old != 0 && old != id {
        super::render_thread::run(move || {
            suspend(old);
            detach(old);
        });
    }
    match attached {
        Ok(_) => Target::Ready,
        Err(_) => Target::Unavailable,
    }
}

/// Bind `source` to the presenter `existing`, or to a new one; returns its id.
pub fn attach(
    source: SurfaceSource,
    width: u32,
    height: u32,
    existing: u64,
) -> Result<u64, String> {
    let _binding = gpu_binding();
    let _layers = super::gpu::LayerTransaction::begin();
    if existing != 0
        && let Some(presenter) = presenter(existing)?
    {
        // Release the presenter lock before falling through to `rebuild()` on `LOST`.
        let resumed = lock(&presenter)?.resume(source.clone(), width, height);
        match resumed {
            Ok(()) => return Ok(existing),
            Err(error) if error.starts_with(LOST) => {
                log::warn!(target: "lingxia_view", "{error}; rebuilding lost presenter {existing}");
            }
            Err(error) => return Err(error),
        }
    }
    if let Some(wait) = lock_down().wait(Instant::now()) {
        return Err(format!(
            "{LOST}: no device; the next attempt is in {} s",
            wait.as_secs().max(1)
        ));
    }
    let shared = registry()?.values().next().cloned();
    let kept = retained().clone();
    let opened = match shared {
        Some(presenter) => {
            let context = lock(&presenter)?.context();
            match open(context, source.clone(), width, height) {
                // The shared device went away under every presenter (a driver reset): they all
                // move to a new one, and this surface binds there.
                Err(error) if error.starts_with(LOST) => {
                    log::warn!(target: "lingxia_view", "{error}; rebuilding every presenter");
                    rebuild().and_then(|()| {
                        let context = match registry()?.values().next().cloned() {
                            Some(presenter) => lock(&presenter)?.context(),
                            None => Default::default(),
                        };
                        open(context, source, width, height)
                    })
                }
                opened => opened,
            }
        }
        None => match kept {
            Some(context) => match open(context, source.clone(), width, height) {
                // The kept device was lost while no page used it: start on a new one.
                Err(error) if error.starts_with(LOST) => {
                    log::warn!(target: "lingxia_view", "{error}; opening a new device");
                    discard_lost_context()?;
                    open(Default::default(), source, width, height)
                }
                opened => opened,
            },
            None => open(Default::default(), source, width, height),
        },
    };
    match &opened {
        Ok(_) => lock_down().up(),
        Err(error) if error.starts_with(LOST) => lock_down().failed(Instant::now()),
        Err(_) => {}
    }
    // A window that refuses a surface for a moment says nothing about the GPU.
    if let Err(error) = &opened
        && !error.starts_with(super::gpu::SURFACE_REFUSED)
    {
        super::glass_gate::without_gpu();
    }
    let presenter = opened?;
    *retained() = Some(presenter.context());
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    registry()?.insert(id, Arc::new(Mutex::new(presenter)));
    Ok(id)
}

/// Presenters a page's attaches bound on the render thread and the main thread has not taken
/// yet. Whichever of the page's drop and the hand-over comes second detaches, so a page closed
/// mid-attach leaves no presenter behind.
#[derive(Clone, Default)]
pub struct Landing(Arc<Mutex<(Vec<u64>, bool)>>);

impl Landing {
    fn slot(&self) -> MutexGuard<'_, (Vec<u64>, bool)> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Render thread, after binding `id`: false when the page is already gone and `id` was
    /// detached here.
    pub fn bound(&self, id: u64) -> bool {
        let mut slot = self.slot();
        if slot.1 {
            drop(slot);
            suspend(id);
            detach(id);
            return false;
        }
        slot.0.push(id);
        true
    }

    /// Main thread: whether `id` is still this page's to keep; false once the page dropped.
    pub fn take(&self, id: u64) -> bool {
        let mut slot = self.slot();
        let index = slot.0.iter().position(|bound| *bound == id);
        index.map(|index| slot.0.remove(index)).is_some()
    }

    /// The page is gone: the presenters bound but not taken, for the caller to detach.
    pub fn release(&self) -> Vec<u64> {
        let mut slot = self.slot();
        slot.1 = true;
        std::mem::take(&mut slot.0)
    }
}

/// The adapter record and metrics label of presenter `id`.
pub fn describe(id: u64) -> Option<(String, &'static str)> {
    let presenter = presenter(id).ok()??;
    let presenter = lock(&presenter).ok()?;
    Some((presenter.adapter().to_owned(), presenter.backend()))
}

pub fn suspend(id: u64) {
    let _binding = gpu_binding();
    let _layers = super::gpu::LayerTransaction::begin();
    video_surfaces().remove(&id);
    let mut context = None;
    if let Ok(Some(presenter)) = presenter(id)
        && let Ok(mut presenter) = lock(&presenter)
    {
        presenter.suspend();
        context = Some(presenter.context());
    }
    // A surface given up to save memory: drop the write lock and layer transaction before polling.
    drop(_layers);
    drop(_binding);
    if let Some(context) = context {
        context.reclaim();
    }
}

/// Drop shared scratch allocations and transient caches without losing the last frame.
pub fn release_transient() {
    let _binding = gpu_binding();
    let presenters: Vec<Shared> = registry()
        .map(|surfaces| surfaces.values().cloned().collect())
        .unwrap_or_default();
    for presenter in presenters {
        if let Ok(mut presenter) = lock(&presenter) {
            presenter.release_transient();
        }
    }
    // Pages share the retained domain, which can also outlive the last presenter.
    let context = retained().clone();
    if let Some(context) = &context {
        context.shrink_renderers();
    }
    drop(_binding);
    if let Some(context) = context {
        context.reclaim();
        #[cfg(all(feature = "dev", target_env = "ohos"))]
        if let Ok(devices) = context.lock() {
            for handle in &devices.devices {
                if let Some(report) = handle.device.generate_allocator_report() {
                    log::info!(
                        target: "lingxia_view",
                        "VIEW_GPU_MEMORY live={} reserved={}",
                        report.total_allocated_bytes,
                        report.total_reserved_bytes,
                    );
                }
            }
        }
    }
}

/// A hidden page kept on screen-ready terms: its render targets go, its surface and last frame
/// stay.
pub fn trim(id: u64) {
    trim_with(id, false);
}

/// [`trim`] for a host that covers the surface with its snapshot of the last frame.
pub fn trim_covered(id: u64) {
    trim_with(id, true);
}

fn trim_with(id: u64, covered: bool) {
    let _binding = gpu_binding();
    let _layers = super::gpu::LayerTransaction::begin();
    let mut context = None;
    if let Ok(Some(presenter)) = presenter(id)
        && let Ok(mut presenter) = lock(&presenter)
    {
        if covered {
            presenter.trim_covered();
        } else {
            presenter.trim();
        }
        context = Some(presenter.context());
    }
    drop(_layers);
    drop(_binding);
    if let Some(context) = context {
        context.reclaim();
    }
}

pub fn detach(id: u64) {
    let _binding = gpu_binding();
    let _layers = super::gpu::LayerTransaction::begin();
    video_surfaces().remove(&id);
    // The presenter's surface is destroyed with it, inside the binding.
    let removed = registry()
        .ok()
        .and_then(|mut surfaces| surfaces.remove(&id));
    let context = removed
        .as_ref()
        .and_then(|presenter| presenter.lock().ok().map(|presenter| presenter.context()));
    drop(removed);
    drop(_layers);
    drop(_binding);
    if let Some(context) = context {
        context.reclaim();
    }
}

/// The device was lost: every bound presenter moves to a new one under the same id; a
/// suspended one is dropped and its page attaches anew.
pub fn reset() -> Result<(), String> {
    let _binding = gpu_binding();
    rebuild()
}

// GPU.write() excludes imports. Every shared presenter uses the retained
// domain, even when its window is suspended. Context::lock recovers poison.
fn discard_lost_context() -> Result<(), String> {
    let lost = retained().take();
    if let Some(context) = lost {
        let devices: Vec<_> = context
            .lock()?
            .devices
            .iter()
            .map(|d| d.device.clone())
            .collect();
        for device in devices {
            super::video::discard_device(&device);
        }
    }
    Ok(())
}

/// [`reset`] for a caller that holds the binding.
fn rebuild() -> Result<(), String> {
    video_surfaces().clear();
    discard_lost_context()?;
    let presenters: Vec<(u64, Shared)> = registry()?
        .iter()
        .map(|(id, presenter)| (*id, presenter.clone()))
        .collect();
    let mut context: Option<super::gpu::Context> = None;
    let mut failed = None;
    for (id, presenter) in presenters {
        let binding = {
            // The panic that lost the device may have poisoned it; only its window is read.
            let mut old = presenter.lock().unwrap_or_else(|p| p.into_inner());
            let binding = old.binding();
            old.suspend();
            binding
        };
        let Some((source, width, height)) = binding else {
            registry()?.remove(&id);
            continue;
        };
        // One window that cannot move drops out like a suspended one; the rest still move,
        // so none is left on the lost device.
        let rebuilt = match open(context.clone().unwrap_or_default(), source, width, height) {
            Ok(rebuilt) => rebuilt,
            Err(error) => {
                log::error!(target: "lingxia_view", "GPU rebuild of surface {id} failed: {error}");
                registry()?.remove(&id);
                failed.get_or_insert(error);
                continue;
            }
        };
        context.get_or_insert_with(|| rebuilt.context());
        registry()?.insert(id, Arc::new(Mutex::new(rebuilt)));
    }
    // The lost domain is not kept for the next page.
    *retained() = context;
    failed.map_or(Ok(()), Err)
}

/// Encode `display`; `None` while the presenter is suspended or detached.
pub fn prepare(
    id: u64,
    display: &crate::DisplayList,
    revision: u64,
) -> Result<Option<serde_json::Value>, String> {
    let _layers = super::gpu::LayerTransaction::begin();
    let Some(presenter) = presenter(id)? else {
        return Ok(None);
    };
    let width = u32::from(display.width);
    let height = u32::from(display.height);
    let transparent = display.composites_with_alpha();
    // Draw without the presenter: the main thread presents the previous frame meanwhile. A
    // surface bound anew while the frame drew gets it drawn again, as the locked path would.
    let mut attempts = 0;
    let (_work, presenter) = loop {
        let work = gpu_work();
        let job = {
            let mut held = lock(&presenter)?;
            // Surface reconfiguration (`surface.configure()`) waits for the shared device to
            // idle and must run under `GPU.write()`, never concurrently with another page's
            // draw or `present_in_transaction`.
            if held.needs_configure(width, height, transparent) {
                drop(held);
                drop(work);
                let _binding = gpu_binding();
                lock(&presenter)?.configure_for_prepare(width, height, transparent)?;
                continue;
            }
            if held.redraw_frames(revision, display)? {
                break (work, held);
            }
            held.begin_prepare(
                display,
                width,
                height,
                revision,
                display.requires_composition(),
            )?
        };
        let Some(mut job) = job else {
            return Ok(None);
        };
        let result = job.run(display);
        let mut held = lock(&presenter)?;
        if held.finish_prepare(job, result)? {
            break (work, held);
        }
        attempts += 1;
        if attempts == 3 {
            return Ok(None);
        }
    };
    let [scene, images, encode, submit] = presenter.preparation_timings_us();
    let (filtered, cached, cached_bytes) = presenter.backdrop_cache_stats();
    Ok(Some(serde_json::json!({
        "backdropCache": {"filtered": filtered, "cached": cached, "cachedBytes": cached_bytes},
        "composite": presenter.composite_stats(),
        "backend": presenter.backend(),
        "renderer": "sparse-strips",
        "loadedImages": display.loaded_image_count(),
        "prepare": {"sceneUs": scene, "imagesUs": images, "encodeUs": encode, "submitUs": submit},
        "passes": if display.requires_composition() {
            serde_json::json!(presenter.composite_draws())
        } else {
            serde_json::json!(presenter.pass_timings_us())
        },
        "sceneCacheHit": presenter.scene_cache_hit(),
        "videoQuads": presenter.drew_quads(),
        "gpuDevices": presenter.context().device_count()?,
        "gpuRenderers": presenter.context().renderer_count()?,
    })))
}

/// The presenter's timings when the frame reached the screen, `None` when it did not.
pub fn present(id: u64, revision: u64) -> Result<Option<[u64; 4]>, String> {
    let _layers = super::gpu::LayerTransaction::begin();
    present_with_discipline(id, revision)
}

/// Main thread: presents `revision` in the thread's current layer transaction, so layer
/// changes made on the main thread in this turn show with it. The layer must present with
/// transactions (`CAMetalLayer.presentsWithTransaction`).
pub fn present_in_transaction(id: u64, revision: u64) -> Result<Option<[u64; 4]>, String> {
    present_with_discipline(id, revision)
}

fn present_with_discipline(id: u64, revision: u64) -> Result<Option<[u64; 4]>, String> {
    let work = gpu_work();
    let Some(presenter) = presenter(id)? else {
        log::debug!(target: "lingxia_view", "gpu present refused: no presenter, page removed");
        return Ok(None);
    };
    let outcome = {
        let mut held = lock(&presenter)?;
        match held.try_present(revision)? {
            super::gpu::PresentOutcome::Presented => {
                let timings = held.presentation_timings_us();
                drop(held);
                super::beneath::shown(id);
                return Ok(Some(timings));
            }
            super::gpu::PresentOutcome::Refused => return Ok(None),
            super::gpu::PresentOutcome::Outdated(width, height) => (width, height),
        }
    };
    drop(work);
    let _binding = gpu_binding();
    lock(&presenter)?.reconfigure_outdated(outcome.0, outcome.1)?;
    Ok(None)
}

/// Presenters keeping a frame that draws video; read on the main thread at every refresh, so
/// it never waits on a presenter.
static VIDEO: LazyLock<Mutex<HashMap<u64, PresenterFn>>> = LazyLock::new(Default::default);

fn video_surfaces() -> MutexGuard<'static, HashMap<u64, PresenterFn>> {
    VIDEO.lock().unwrap_or_else(|p| p.into_inner())
}

/// Keeps the frame just drawn for `revision` while it draws video, for [`rebind`].
pub(crate) fn retain(
    lookup: PresenterFn,
    id: u64,
    revision: u64,
    display: Box<crate::DisplayList>,
) {
    let Ok(Some(presenter)) = lookup(id) else {
        return;
    };
    let Ok(mut presenter) = lock(&presenter) else {
        return;
    };
    let mut surfaces = video_surfaces();
    if presenter.retain(revision, display) {
        surfaces.insert(id, lookup);
    } else {
        surfaces.remove(&id);
    }
}

/// Presenter `id` keeps a frame that draws video: its page should [`tick`] every refresh.
pub fn keeps_video(id: u64) -> bool {
    video_surfaces().contains_key(&id)
}

/// A player has its first frame: every page keeping video redraws now rather than at its next
/// display refresh, which a page that just presented may not have asked for yet.
pub(crate) fn wake_video() {
    let ids: Vec<u64> = video_surfaces().keys().copied().collect();
    for id in ids {
        super::render_thread::rebind(id);
    }
}

/// On a display refresh of the page presenting through `id`: queues a redraw of its kept frame
/// for new video frames. True while it keeps one, so the display link keeps running.
pub fn tick(id: u64) -> bool {
    if !keeps_video(id) {
        return false;
    }
    super::render_thread::rebind(id);
    true
}

/// Draws `display`, the kept frame `revision`, again into the target that holds it, with the
/// players' newest frames: whether one of them had a newer. Configuring the surface needs the
/// device alone, so `work` is let go for that and taken again.
fn redraw(
    presenter: &Shared,
    mut work: RwLockReadGuard<'static, ()>,
    revision: u64,
    display: &crate::DisplayList,
) -> (RwLockReadGuard<'static, ()>, Result<bool, String>) {
    let quads = lock(presenter).and_then(|mut held| held.redraw_video(revision, display, &[]));
    let drawn = match quads {
        Ok(Some(true)) => {
            super::gpu::video::note_quads();
            Ok(true)
        }
        Ok(Some(false)) => {
            super::gpu::video::note_rebind(None);
            Ok(false)
        }
        Ok(None) => {
            let width = u32::from(display.width);
            let height = u32::from(display.height);
            let transparent = display.composites_with_alpha();
            let job = loop {
                let mut held = match lock(presenter) {
                    Ok(held) => held,
                    Err(error) => break Err(error),
                };
                if held.needs_configure(width, height, transparent) {
                    drop(held);
                    drop(work);
                    let _binding = gpu_binding();
                    let configured = lock(presenter)
                        .and_then(|mut p| p.configure_for_prepare(width, height, transparent));
                    drop(_binding);
                    work = gpu_work();
                    if let Err(error) = configured {
                        break Err(error);
                    }
                    continue;
                }
                break held.begin_prepare(
                    display,
                    width,
                    height,
                    revision,
                    display.requires_composition(),
                );
            };
            match job {
                Ok(Some(mut job)) => {
                    let result = job.run(display);
                    lock(presenter).and_then(|mut held| held.finish_prepare(job, result))
                }
                Ok(None) => Ok(false),
                Err(error) => Err(error),
            }
        }
        Err(error) => Err(error),
    };
    (work, drawn)
}

/// Before a capture while presents are held: no refresh draws the frames a canvas or a player
/// got since the page last drew, so they are drawn into the kept frame here. Only then: a frame
/// changed while the page presents would never show.
pub fn refresh_held(id: u64) -> Result<(), String> {
    use super::gpu::video;
    let work = gpu_work();
    let _layers = super::gpu::LayerTransaction::begin();
    let Some(presenter) = presenter(id)? else {
        return Ok(());
    };
    let Some((revision, display)) = lock(&presenter)?.take_read() else {
        return Ok(());
    };
    video::finish_canvases(&display);
    let (_work, drawn) = if video::has_new(&display) {
        redraw(&presenter, work, revision, &display)
    } else {
        (work, Ok(false))
    };
    lock(&presenter)?.restore(revision, display);
    drawn.map(|_| ())
}

/// Draws the kept frame again with the players' newest frames and shows it, with no View
/// worker involved; nothing when no player has a new frame or a newer frame awaits its present.
pub(crate) fn rebind(id: u64) -> Result<(), String> {
    let mut work = gpu_work();
    let _layers = super::gpu::LayerTransaction::begin();
    let lookup = video_surfaces().get(&id).copied();
    let Some(presenter) = lookup.map_or(Ok(None), |lookup| lookup(id))? else {
        return Ok(());
    };
    let due = lock(&presenter)?.take_due();
    let Some((revision, display)) = due else {
        super::gpu::video::note_rebind(None);
        return Ok(());
    };
    let device = lock(&presenter)?.device_queue();
    let sampled = super::gpu::video::sample_due()
        && device
            .as_ref()
            .is_ok_and(|(device, _)| super::gpu::timing::start(device));
    let _abandon = sampled.then_some(super::gpu::timing::Abandon);
    let started = std::time::Instant::now();
    let (again, drawn) = redraw(&presenter, work, revision, &display);
    work = again;
    let render = crate::renderer::micros(started);
    let presenting = std::time::Instant::now();
    let (outcome, timings) = {
        let mut held = lock(&presenter)?;
        held.restore(revision, display);
        let outcome = match drawn {
            Ok(true) => held.try_present(revision),
            Ok(false) => Ok(super::gpu::PresentOutcome::Refused),
            Err(error) => Err(error),
        };
        let timings = held.preparation_timings_us();
        (outcome, timings)
    };
    if sampled && let Ok((device, queue)) = &device {
        super::gpu::timing::finish(device, queue);
    }
    match outcome? {
        super::gpu::PresentOutcome::Presented => {
            let [scene, images, encode, submit] = timings;
            let present = crate::renderer::micros(presenting);
            super::gpu::video::note_rebind(Some([render, present, scene, images, encode, submit]));
            super::beneath::shown(id);
        }
        super::gpu::PresentOutcome::Refused => {}
        super::gpu::PresentOutcome::Outdated(width, height) => {
            drop(work);
            let _binding = gpu_binding();
            lock(&presenter)?.reconfigure_outdated(width, height)?;
        }
    }
    Ok(())
}

/// The newest frame presenter `id` holds as a PNG at the device's pixels, whatever scale the
/// surface shows it at; `None` when it holds none.
pub fn screenshot_png(id: u64) -> Result<Option<Vec<u8>>, String> {
    let Some((width, height, pixels)) = capture(id)? else {
        return Ok(None);
    };
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(&pixels, width, height, image::ExtendedColorType::Rgba8)
        .map_err(|e| format!("VIEW_SURFACE: screenshot: {e}"))?;
    Ok(Some(png))
}

/// [`super::gpu::Presenter::capture`] of presenter `id`; an offscreen draw runs after the
/// presenter is released.
pub fn capture(id: u64) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
    let _work = gpu_work();
    let _layers = super::gpu::LayerTransaction::begin();
    let Some(presenter) = presenter(id)? else {
        return Ok(None);
    };
    let capture = lock(&presenter)?.capture()?;
    match capture {
        super::gpu::Capture::Pixels(pixels) => Ok(pixels),
        super::gpu::Capture::Offscreen(offscreen) => offscreen.draw().map(Some),
    }
}

/// Records a frame completed while presents are held so [`readback`] returns it.
pub fn mark_held(id: u64, revision: u64) {
    let _work = gpu_work();
    if let Ok(Some(presenter)) = presenter(id)
        && let Ok(mut presenter) = lock(&presenter)
    {
        presenter.mark_held(revision);
    }
}

/// The newest frame presenter `id` holds as the surface shows it: width, height and
/// straight-alpha RGBA rows.
pub fn readback(id: u64) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
    let _work = gpu_work();
    let Some(presenter) = presenter(id)? else {
        return Ok(None);
    };
    lock(&presenter)?.readback()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A device that cannot be opened is asked again later and later, and at once after it
    /// opens.
    #[test]
    fn failed_device_opens_back_off_until_one_succeeds() {
        let now = Instant::now();
        let mut down = Down::default();
        assert_eq!(down.wait(now), None);
        down.failed(now);
        assert_eq!(down.wait(now), Some(Down::FIRST));
        assert_eq!(down.wait(now + Down::FIRST), None);
        down.failed(now);
        assert_eq!(down.wait(now), Some(Down::FIRST * 2));
        for _ in 0..40 {
            down.failed(now);
        }
        assert_eq!(down.wait(now), Some(Down::LONGEST));
        down.up();
        assert_eq!(down.wait(now), None);
        down.failed(now);
        assert_eq!(down.wait(now), Some(Down::FIRST));
    }

    #[test]
    fn pending_gpu_targets_wait_instead_of_rasterizing() {
        assert_eq!(route(0, Target::Waiting), Route::Wait);
        assert_eq!(route(0, Target::Ready), Route::Wait);
        assert_eq!(
            route(7, Target::Waiting),
            Route::Gpu(7),
            "re-attach keeps its presenter"
        );
        assert_eq!(route(7, Target::Ready), Route::Gpu(7));
        assert_eq!(route(0, Target::Unavailable), Route::Cpu);
    }

    #[test]
    fn a_page_whose_window_fails_to_bind_again_draws_on_the_cpu_until_one_binds() {
        let gpu = AtomicU64::new(u64::MAX);
        let mut target = landed(&gpu, &Err("VIEW_GPU_LOST: driver reset".into()));
        assert_eq!(route(gpu.load(Ordering::Acquire), target), Route::Cpu);
        target = landed(&gpu, &Ok(u64::MAX - 1));
        assert_eq!(
            route(gpu.load(Ordering::Acquire), target),
            Route::Gpu(u64::MAX - 1)
        );
    }
}
