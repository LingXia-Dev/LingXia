//! Vulkan presenters bound to Android `Surface`s. Everything but `describe` runs on the render
//! thread; one registry shares the device context.
use lingxia_view::renderer::gpu::{Presenter, SurfaceSource};
use raw_window_handle::{
    AndroidDisplayHandle, AndroidNdkWindowHandle, DisplayHandle, HandleError, HasDisplayHandle,
    HasWindowHandle, WindowHandle,
};
use std::{
    collections::HashMap,
    ffi::c_void,
    ptr::NonNull,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

#[link(name = "android")]
unsafe extern "C" {
    fn ANativeWindow_fromSurface(env: *mut c_void, surface: *mut c_void) -> *mut c_void;
    fn ANativeWindow_release(window: *mut c_void);
}

pub(super) struct NativeWindow(NonNull<c_void>);
// ANativeWindow is reference-counted by Android and supports use from render threads.
unsafe impl Send for NativeWindow {}
unsafe impl Sync for NativeWindow {}
impl Drop for NativeWindow {
    fn drop(&mut self) {
        unsafe {
            ANativeWindow_release(self.0.as_ptr());
        }
    }
}
impl HasWindowHandle for NativeWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // The acquired native reference outlives every borrowed handle and the wgpu surface.
        Ok(unsafe { WindowHandle::borrow_raw(AndroidNdkWindowHandle::new(self.0).into()) })
    }
}
impl HasDisplayHandle for NativeWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(unsafe { DisplayHandle::borrow_raw(AndroidDisplayHandle::new().into()) })
    }
}

impl NativeWindow {
    /// # Safety
    /// `env` must be this thread's JNI environment and `surface` a live `android.view.Surface`.
    pub(super) unsafe fn from_surface(
        env: *mut jni::sys::JNIEnv,
        surface: jni::sys::jobject,
    ) -> Result<Self, String> {
        let window = unsafe { ANativeWindow_fromSurface(env.cast(), surface.cast()) };
        NonNull::new(window)
            .map(Self)
            .ok_or_else(|| "VIEW_SURFACE: missing native window".into())
    }
}

static NEXT: AtomicU64 = AtomicU64::new(1);
pub(super) type Shared = Arc<Mutex<Presenter>>;
/// Held only to look up or insert; each presenter has its own lock, so one
/// page's encode or attach never blocks another page's present.
static SURFACES: LazyLock<Mutex<HashMap<u64, Shared>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// One device domain for the process: a page opened after every other page closed (a relaunch)
/// reuses its adapter and device instead of creating them again.
static CONTEXT: Mutex<Option<lingxia_view::renderer::gpu::Context>> = Mutex::new(None);

fn shared_context()
-> Result<std::sync::MutexGuard<'static, Option<lingxia_view::renderer::gpu::Context>>, String> {
    CONTEXT
        .lock()
        .map_err(|_| "VIEW_SURFACE: poisoned GPU context".into())
}

fn registry() -> Result<std::sync::MutexGuard<'static, HashMap<u64, Shared>>, String> {
    SURFACES
        .lock()
        .map_err(|_| "VIEW_SURFACE: poisoned presenters".into())
}

pub(super) fn presenter(id: u64) -> Result<Option<Shared>, String> {
    Ok(registry()?.get(&id).cloned())
}

/// Drop what `id`'s presenter keeps only to speed up coming frames.
pub(super) fn release_transient(id: u64) {
    if let Ok(Some(presenter)) = presenter(id)
        && let Ok(mut presenter) = lock(&presenter)
    {
        presenter.release_transient();
    }
}

/// Memory pressure: every presenter drops its transient memory.
pub fn release_transient_all() {
    let Ok(presenters) = registry().map(|r| r.values().cloned().collect::<Vec<_>>()) else {
        return;
    };
    let mut context = None;
    for presenter in presenters {
        if let Ok(mut presenter) = lock(&presenter) {
            presenter.release_transient();
            context = Some(presenter.context());
        }
    }
    // Pages share one device.
    if let Some(context) = context {
        context.reclaim();
    }
}

fn lock(presenter: &Shared) -> Result<std::sync::MutexGuard<'_, Presenter>, String> {
    presenter
        .lock()
        .map_err(|_| "VIEW_SURFACE: poisoned presenter".into())
}

/// Opens the device and builds the renderer while the first page loads, once per process; the
/// first attach then finds both, and its draw queues behind this one.
pub(super) fn warm() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        lingxia_view::renderer::render_thread::run(|| {
            let Ok(mut shared) = shared_context() else {
                return;
            };
            if shared.is_some() {
                return;
            }
            let context = lingxia_view::renderer::gpu::Context::default();
            match context.warm() {
                Ok(true) => *shared = Some(context),
                Ok(false) => {}
                Err(error) => {
                    super::adapter::log(&format!("VIEW_SURFACE: warming the GPU: {error}"))
                }
            }
        });
    });
}

/// The registry the render thread draws Android pages through.
pub(super) const BACKEND: lingxia_view::renderer::render_thread::Backend =
    lingxia_view::renderer::render_thread::Backend {
        prepare,
        present,
        presenter,
        reset,
    };

/// Bind `window` to the presenter `existing`, or to a new one; returns its id.
pub(super) fn attach(
    window: NativeWindow,
    width: u32,
    height: u32,
    existing: u64,
) -> Result<u64, String> {
    if existing != 0
        && let Some(presenter) = presenter(existing)?
    {
        lock(&presenter)?.resume(SurfaceSource::window(Arc::new(window)), width, height)?;
        return Ok(existing);
    }
    let context = shared_context()?.clone().unwrap_or_default();
    let presenter = Presenter::with_fallback(
        context,
        SurfaceSource::window(Arc::new(window)),
        width,
        height,
    )?;
    // The context the first presenter opened; later pages share its device.
    shared_context()?.get_or_insert_with(|| presenter.context());
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    registry()?.insert(id, Arc::new(Mutex::new(presenter)));
    Ok(id)
}

/// The adapter record and metrics label of presenter `id`.
pub(super) fn describe(id: u64) -> Option<(String, &'static str)> {
    let presenter = presenter(id).ok()??;
    let presenter = lock(&presenter).ok()?;
    Some((presenter.adapter().to_owned(), presenter.backend()))
}

/// The device was lost: every bound presenter moves to a new one under the same id; a
/// suspended one is dropped and its page attaches anew.
fn reset() -> Result<(), String> {
    let presenters: Vec<(u64, Shared)> = registry()?
        .iter()
        .map(|(id, presenter)| (*id, presenter.clone()))
        .collect();
    *CONTEXT.lock().unwrap_or_else(|p| p.into_inner()) = None;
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
        let mut context = CONTEXT.lock().unwrap_or_else(|p| p.into_inner());
        let rebuilt =
            Presenter::with_fallback(context.clone().unwrap_or_default(), source, width, height)?;
        context.get_or_insert_with(|| rebuilt.context());
        drop(context);
        registry()?.insert(id, Arc::new(Mutex::new(rebuilt)));
    }
    Ok(())
}

pub(super) fn suspend(id: u64) {
    if let Ok(Some(presenter)) = presenter(id)
        && let Ok(mut presenter) = lock(&presenter)
    {
        presenter.suspend();
    }
}

/// The page is hidden: only its surface, with the last frame, stays.
pub(super) fn trim(id: u64) {
    let mut context = None;
    if let Ok(Some(presenter)) = presenter(id)
        && let Ok(mut presenter) = lock(&presenter)
    {
        presenter.trim();
        context = Some(presenter.context());
    }
    if let Some(context) = context {
        context.reclaim();
    }
}

pub(super) fn detach(id: u64) {
    if let Ok(mut surfaces) = registry() {
        surfaces.remove(&id);
    }
}

/// Encode `display`; `None` while the presenter is suspended or detached.
pub(super) fn prepare(
    id: u64,
    display: &lingxia_view::DisplayList,
    revision: u64,
) -> Result<Option<serde_json::Value>, String> {
    let Some(presenter) = presenter(id)? else {
        return Ok(None);
    };
    let mut presenter = lock(&presenter)?;
    if !presenter.prepare(
        display,
        u32::from(display.width),
        u32::from(display.height),
        revision,
    )? {
        return Ok(None);
    }
    let [scene, images, encode, submit] = presenter.preparation_timings_us();
    let (filtered, cached, cached_bytes) = presenter.backdrop_cache_stats();
    Ok(Some(serde_json::json!({
        "backdropCache": {"filtered": filtered, "cached": cached, "cachedBytes": cached_bytes},
        "backend": presenter.backend(),
        "renderer": "sparse-strips",
        "loadedImages": display.loaded_image_count(),
        "prepare": {"sceneUs": scene, "imagesUs": images, "encodeUs": encode, "submitUs": submit},
        "passes": presenter.pass_timings_us(),
        "transientBytes": presenter.transient_bytes(),
        "compositeBytes": presenter.composite_bytes(),
        "composite": presenter.composite_stats(),
        "sceneCacheHit": presenter.scene_cache_hit(),
        "videoQuads": presenter.drew_quads(),
        "gpuDevices": presenter.context().device_count()?,
        "gpuRenderers": presenter.context().renderer_count()?,
    })))
}

/// The newest frame presenter `id` holds: width, height and straight-alpha RGBA rows.
pub(super) fn readback(id: u64) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
    let Some(presenter) = presenter(id)? else {
        return Ok(None);
    };
    lock(&presenter)?.readback()
}

/// Returns the presenter's timings for diagnostics when the frame reached the screen.
pub(super) fn present(id: u64, revision: u64) -> Result<Option<[u64; 4]>, String> {
    let Some(presenter) = presenter(id)? else {
        return Ok(None);
    };
    let timings = {
        let mut presenter = lock(&presenter)?;
        presenter
            .present(revision)?
            .then(|| presenter.presentation_timings_us())
    };
    if timings.is_some() {
        lingxia_view::renderer::beneath::shown(id);
    }
    Ok(timings)
}
