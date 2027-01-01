//! The Android adapter for the GPU View host: `com.lingxia.view.GpuView` natives
//! over a [`ViewHost`].
//! Java owns the host handle from `nativeHostCreate` to `nativeHostRelease` and
//! calls every native on the main thread.
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JByteBuffer, JCharArray, JClass, JObject, JString};
use jni::sys::{jboolean, jdouble, jfloat, jint, jlong};
use jni::{Env, EnvUnowned, JValue, jni_sig, jni_str};
use lingxia_view::interaction::view::{
    AccessibilityAction, HeldKey, Key, Magnify, Modifiers, Pointer, PointerButton, PointerKind,
    PointerPhase, Wheel, WheelPhase,
};
use lingxia_view::platform::{ClipboardDone, Clock, Task};
use lingxia_view::session::host::{
    CaretState, LogicPort, StaleMark, TransitionEvent, ViewHost, ViewWorker,
};
use lingxia_view::session::lifecycle::ConnectionTicket;
use lingxia_view::session::state::StateWrite;

mod adapter;
#[cfg(target_os = "android")]
mod audio;
#[cfg(target_os = "android")]
mod cpu_surface;
mod fonts;
#[cfg(all(feature = "gpu", target_os = "android"))]
mod gpu_surface;
#[cfg(target_os = "android")]
mod layer;
#[cfg(target_os = "android")]
mod player;
#[cfg(all(feature = "gpu", target_os = "android"))]
pub mod video;
#[cfg(all(feature = "gpu", target_os = "android"))]
use lingxia_view::renderer::render_thread as render;

use adapter::AndroidAdapter;
pub use adapter::{ImageLoader, StateListener, set_image_loader, set_state_listener};
pub use lingxia_view;

/// Memory pressure: pages drop memory kept only to speed up coming frames.
pub fn release_transient() {
    lingxia_view::renderer::cpu::PageScratch::release_all();
    #[cfg(all(feature = "gpu", target_os = "android"))]
    render::run(gpu_surface::release_transient_all);
}

type Host = ViewHost<AndroidAdapter>;

#[derive(Debug)]
struct Error(String);
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
impl From<jni::errors::Error> for Error {
    fn from(error: jni::errors::Error) -> Self {
        Self(error.to_string())
    }
}
impl From<String> for Error {
    fn from(error: String) -> Self {
        Self(error)
    }
}
impl From<&str> for Error {
    fn from(error: &str) -> Self {
        Self(error.into())
    }
}

fn run<'a, T: Default>(
    env: &mut EnvUnowned<'a>,
    work: impl FnOnce(&mut Env<'a>) -> Result<T, Error>,
) -> T {
    env.with_env(work).resolve::<ThrowRuntimeExAndDefault>()
}

/// The newest frame presenter `id` showed, for a window screenshot: the window capture leaves
/// SurfaceViews out. Read on the render thread; the caller encodes.
pub fn frame(id: i64) -> Option<(u32, u32, Vec<u8>)> {
    // A page drawn on the CPU is named by its negated scratch id: see `presenter`.
    if id < 0 {
        return lingxia_view::renderer::cpu::PageScratch::frame(id.unsigned_abs());
    }
    #[cfg(all(feature = "gpu", target_os = "android"))]
    {
        let id = u64::try_from(id).ok().filter(|id| *id != 0)?;
        render::run_now(move || gpu_surface::readback(id))?
            .inspect_err(|error| adapter::log(&format!("VIEW_SURFACE: screenshot: {error}")))
            .ok()
            .flatten()
    }
    // Without a GPU surface no presenter shows a frame.
    #[cfg(not(all(feature = "gpu", target_os = "android")))]
    {
        None
    }
}

fn host<'a>(handle: jlong) -> Result<&'a Host, Error> {
    // SAFETY: Java owns the box from create until release and calls nothing afterwards.
    unsafe { (handle as *const Host).as_ref() }.ok_or_else(|| "VIEW_HOST: released".into())
}

fn text(env: &mut Env, value: &JString) -> Result<String, Error> {
    Ok(value.try_to_string(env)?)
}

/// Opens the GPU device and builds the renderer ahead of the first GPU page, once per process.
pub fn warm() {
    #[cfg(all(feature = "gpu", target_os = "android"))]
    gpu_surface::warm();
}

/// Pages draw through the GPU when it is built in. A device without Vulkan, or whose driver
/// the crash sentinel blocks, fails its attach and draws on the CPU.
pub(crate) const fn gpu_enabled() -> bool {
    cfg!(all(feature = "gpu", target_os = "android"))
}

extern "system" fn gpu_enabled_jni(_: EnvUnowned<'_>, _: JClass<'_>) -> jboolean {
    gpu_enabled()
}

/// Bind the SDK component explicitly so static linking retains every JNI entrypoint.
pub fn register_natives(env: &mut Env, class: &JClass) -> jni::errors::Result<()> {
    static HOOK: std::sync::Once = std::sync::Once::new();
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let thread = std::thread::current();
            adapter::log(&format!(
                "panic on {}: {info}\n{}",
                thread.name().unwrap_or("?"),
                std::backtrace::Backtrace::force_capture()
            ));
            previous(info);
        }));
    });
    macro_rules! method {
        ($name:literal, $signature:literal, $function:path) => {
            // SAFETY: each function's Rust signature matches its JNI signature.
            unsafe {
                jni::NativeMethod::from_raw_parts(
                    jni_str!($name),
                    jni_str!($signature),
                    $function as *const () as *mut std::ffi::c_void,
                )
            }
        };
    }
    let methods = [
        method!(
            "nativeHostCreate",
            "(Lcom/lingxia/view/GpuPlatform;Ljava/lang/String;ZJ)J",
            host_create
        ),
        method!("nativeHostRelease", "(J)V", host_release),
        method!("nativeRunTask", "(J)V", run_task),
        method!("nativeCopied", "(JZ)V", copied),
        method!("nativeLoad", "(JLjava/lang/String;)V", load),
        method!("nativeReload", "(J)V", reload),
        method!("nativePark", "(J)V", park),
        method!("nativeSetVisible", "(JZ)V", set_visible),
        method!("nativeSetSeeThrough", "(J)V", set_see_through),
        method!("nativeSurfaceChanged", "(J)V", surface_changed),
        method!("nativeTimeChanged", "(J)V", time_changed),
        method!("nativeEnvironmentChanged", "(J)V", environment_changed),
        method!("nativeEnvironmentStale", "(J)V", environment_stale),
        method!("nativeSurfaceLost", "(J)V", surface_lost),
        method!("nativeRequestFrame", "(J)V", request_frame),
        method!("nativeRedraw", "(J)V", redraw),
        method!("nativeRedrawBehind", "(J)V", redraw_behind),
        method!("nativeFrameCurrent", "(J)Z", frame_current),
        method!("nativePresenter", "(J)J", presenter),
        method!("nativeCloseRequest", "(J)Z", close_request),
        method!("nativeVsync", "(J)V", vsync),
        method!("nativeVsyncAt", "(JJJ)V", vsync_at),
        method!("nativeInputAge", "(JJ)V", input_age),
        method!("nativeRetry", "(J)V", retry),
        method!("nativeConnect", "(JJ)V", connect),
        method!(
            "nativeRequestLeave",
            "(JJLjava/lang/String;)V",
            request_leave
        ),
        method!("nativeConnection", "(J)J", connection),
        method!("nativeInputBlocked", "(J)Z", input_blocked),
        method!("nativeWindowFocus", "(JZ)V", window_focus),
        method!("nativeReveal", "(JZ)V", reveal),
        method!("nativeCover", "(J)V", cover),
        method!("nativeTransition", "(JIF)V", transition),
        method!(
            "nativeChromeSnapshot",
            "(JILjava/nio/ByteBuffer;IIFFFF)J",
            chrome_snapshot
        ),
        method!(
            "nativeDeclineChromeSnapshot",
            "(J)V",
            decline_chrome_snapshot
        ),
        method!("nativeTextMenuAction", "(JI)Z", text_menu_action),
        method!("nativeTextMenuDismissed", "(J)V", text_menu_dismissed),
        method!("nativeTextHandleDrag", "(JZ)V", text_handle_drag),
        method!("nativeWindowVisible", "(JZ)V", window_visible),
        method!("nativeBridgeReady", "(J)Z", bridge_ready),
        method!("nativeFail", "(JLjava/lang/String;)V", fail),
        method!(
            "nativeUpdateEnvironment",
            "(JLjava/lang/String;)V",
            update_environment
        ),
        method!("nativePointer", "(JIIIZFFFIFFFFJ)Z", pointer),
        method!("nativeWheel", "(JFFFFZII)Z", wheel),
        method!("nativeMagnify", "(JFFFI)Z", magnify),
        method!("nativeLongPress", "(J)V", long_press),
        method!("nativeKey", "(JIZZ)Z", key),
        method!("nativeHeldSpace", "(JIZI)Z", held_space),
        method!("nativeEditorKey", "(JIZ)Z", editor_key),
        method!("nativeCaretMoves", "(IZZ)Ljava/lang/String;", caret_moves),
        method!("nativeCancel", "(J)V", cancel),
        method!("nativeFocusEntered", "(JZ)V", focus_entered),
        method!("nativeFocusLeft", "(J)V", focus_left),
        method!("nativeExplore", "(JZFF)Z", explore),
        method!("nativeHover", "(JZFF)V", hover),
        method!("nativeFileDrag", "(JZFF)Z", file_drag),
        method!("nativeFileDrop", "(JFFLjava/lang/String;)Z", file_drop),
        method!(
            "nativeImportFile",
            "(JILjava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            import_file
        ),
        method!(
            "nativeAccessibility",
            "(JIIDLjava/lang/String;)Z",
            accessibility
        ),
        method!("nativeScrollBy", "(JLjava/lang/String;F)Z", scroll_by),
        method!("nativeCanScrollVertically", "(JI)Z", can_scroll_vertically),
        method!("nativeWebViewAt", "(JFF)Ljava/lang/String;", webview_at),
        method!(
            "nativeWebViewPicture",
            "(JLjava/lang/String;Ljava/nio/ByteBuffer;III)V",
            webview_picture
        ),
        method!(
            "nativeSemanticRoots",
            "(J)Ljava/lang/String;",
            semantic_roots
        ),
        method!(
            "nativeSemanticNode",
            "(JI)Ljava/lang/String;",
            semantic_node
        ),
        method!("nativeFrame", "(J)Ljava/lang/String;", frame_json),
        method!(
            "nativeAutomate",
            "(JLjava/lang/String;)Ljava/lang/String;",
            automate
        ),
        method!(
            "nativeMoveTextSelection",
            "(JLjava/lang/String;IFF)V",
            move_text_selection
        ),
        method!(
            "nativeSetTextSelection",
            "(JLjava/lang/String;II)V",
            set_text_selection
        ),
        method!("nativeCopyTextSelection", "(JJ)V", copy_text_selection),
        method!("nativeClearTextSelection", "(J)V", clear_text_selection),
        method!("nativeInput", "(JLjava/lang/String;J)V", input),
        method!("nativeCaret", "(JZZLjava/lang/String;IIII)V", caret),
        method!("nativeGpuSentinel", "(Ljava/lang/String;)V", gpu_sentinel),
        method!("nativeGpuActive", "(Z)V", gpu_active),
        method!("nativeGpuEnabled", "()Z", gpu_enabled_jni),
        method!(
            "nativeChromeContains",
            "(Ljava/lang/String;FFZ)Z",
            chrome_contains
        ),
        method!(
            "nativeHandleEndpoint",
            "(Ljava/lang/String;I)[F",
            handle_endpoint
        ),
        method!("nativeHandleHit", "(Ljava/lang/String;FFZ)[F", handle_hit),
        method!("nativeHandleDrag", "(Ljava/lang/String;FF)[F", handle_drag),
        #[cfg(all(feature = "gpu", target_os = "android"))]
        method!("nativeAttach", "(JLandroid/view/Surface;II)V", attach),
        #[cfg(feature = "hot-swap")]
        method!("nativeSwapModule", "(JLjava/lang/String;)V", swap_module),
    ];
    #[cfg(target_os = "android")]
    install_players(env);
    // SAFETY: every entry above names a function with the matching signature.
    unsafe { env.register_native_methods(class, &methods) }
}

/// Pages on the GPU import video frames as textures; pages on the CPU show each player on its own
/// layer under the page.
#[cfg(target_os = "android")]
fn install_players(env: &mut Env) {
    lingxia_view::audio::install_output(audio::open);
    if !player::register(env) {
        adapter::log("GpuVideo is missing: <video> plays nothing");
        return;
    }
    #[cfg(feature = "gpu")]
    if gpu_enabled() {
        lingxia_view::renderer::video::install(open_player);
        lingxia_view::renderer::video::install_webview(video::open_webview);
        return;
    }
    lingxia_view::renderer::video::install(layer::open);
}

/// Whether the last page to bind fell back to the CPU renderer, which shows video only on layers.
#[cfg(all(feature = "gpu", target_os = "android"))]
static CPU_PAGES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether pages draw on the CPU for want of a GPU, in a build that has the GPU renderer.
#[cfg(all(feature = "gpu", target_os = "android"))]
pub fn draws_on_cpu() -> bool {
    CPU_PAGES.load(std::sync::atomic::Ordering::Acquire)
}

/// A GPU build still draws on the CPU once the driver refuses: its players then go on layers.
#[cfg(all(feature = "gpu", target_os = "android"))]
fn open_player(source: &str) -> Result<Box<dyn lingxia_view::renderer::video::Player>, String> {
    if draws_on_cpu() {
        layer::open(source)
    } else {
        video::open(source)
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_view_GpuView_initializeNative<'a>(
    mut env: EnvUnowned<'a>,
    class: JClass<'a>,
) {
    run(&mut env, |env| Ok(register_natives(env, &class)?));
}

type PortEntry = (
    LogicPort,
    StaleMark,
    lingxia_view::session::host::WeakViewHost<AndroidAdapter>,
);

/// Hosts by owner token, for Logic state, messages and `<webview>` events that never cross JNI.
fn ports() -> std::sync::MutexGuard<'static, std::collections::HashMap<jlong, PortEntry>> {
    static PORTS: std::sync::LazyLock<
        std::sync::Mutex<std::collections::HashMap<jlong, PortEntry>>,
    > = std::sync::LazyLock::new(Default::default);
    PORTS.lock().unwrap_or_else(|p| p.into_inner())
}

/// Any thread: a park or reload of the page `owner` names is requested and posted to the main
/// thread; until it runs, the page's presented frame is not its own.
pub fn mark_stale(owner: i64) {
    if let Some((_, stale, _)) = ports().get(&owner) {
        stale.set();
    }
}

/// Any thread: a typed Logic state write for the page `owner` names; false when it has no host.
pub fn write_state(owner: i64, connection: u64, write: StateWrite) -> bool {
    let port = ports().get(&owner).map(|(port, ..)| port.clone());
    port.is_some_and(|port| port.write_state(ConnectionTicket::new(connection), write))
}

/// Any thread: a typed Logic message for the page `owner` names; false when it has no host.
pub fn deliver(owner: i64, connection: u64, message: lingxia_view::session::logic::ToView) -> bool {
    let port = ports().get(&owner).map(|(port, ..)| port.clone());
    port.is_some_and(|port| port.deliver(ConnectionTicket::new(connection), message))
}

/// Main thread: load `source` into the page `owner` names and connect it, for a host whose
/// module never crosses JNI; false when it has no host.
pub fn load_and_connect(owner: i64, source: String, connection: u64) -> bool {
    let weak = ports().get(&owner).map(|(_, _, weak)| weak.clone());
    let Some(host) = weak.and_then(|w| w.upgrade()) else {
        return false;
    };
    host.load(source);
    host.connect(ConnectionTicket::new(connection));
    true
}

/// Any thread: the page `owner` names was covered or left inside the app.
pub fn page_left(owner: i64) {
    let weak = ports().get(&owner).map(|(_, _, weak)| weak.clone());
    if let Some(host) = weak.and_then(|w| w.upgrade()) {
        host.page_left();
    }
}

/// Any thread: the page `owner` names is hidden and keeps its surface; its presenter drops the
/// targets a new frame draws with.
pub fn trim_surface(owner: i64) {
    let weak = ports().get(&owner).map(|(_, _, weak)| weak.clone());
    if let Some(host) = weak.and_then(|w| w.upgrade()) {
        host.adapter().trim_surface();
    }
}

/// Any thread: deliver an embedded `<webview>` event or readiness flag to `owner`'s host.
pub fn webview_event(owner: i64, web_id: String, event: lingxia_view::WebViewInbound) {
    let weak = ports().get(&owner).map(|(_, _, weak)| weak.clone());
    if let Some(host) = weak.and_then(|w| w.upgrade()) {
        host.webview_event(web_id, event);
    }
}

extern "system" fn host_create<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    platform: JObject<'a>,
    worker: JString<'a>,
    logic: jboolean,
    image_owner: jlong,
) -> jlong {
    run(&mut env, |env| {
        lingxia_view::text::fonts::set_system_fonts(system_fonts);
        let platform = env.new_global_ref(platform)?;
        let worker = ViewWorker::shared(&text(env, &worker)?)?;
        let host = ViewHost::new(AndroidAdapter::new(platform, image_owner), worker, logic);
        #[cfg(all(feature = "gpu", target_os = "android"))]
        if gpu_enabled() {
            gpu_surface::warm();
        }
        let _ = host.adapter().host.set(host.downgrade());
        if image_owner != 0 {
            ports().insert(
                image_owner,
                (host.logic_port(), host.stale_mark(), host.downgrade()),
            );
        }
        Ok(Box::into_raw(Box::new(host)) as jlong)
    })
}

fn system_fonts() -> lingxia_view::text::fonts::SystemFonts {
    let root = std::env::var("ANDROID_ROOT").unwrap_or_else(|_| "/system".into());
    fonts::load(std::path::Path::new(&root))
}

extern "system" fn host_release<'a>(mut env: EnvUnowned<'a>, _: JClass<'a>, handle: jlong) {
    run(&mut env, |_| {
        if handle == 0 {
            return Ok(());
        }
        // SAFETY: created by `host_create` and released exactly once by Java.
        let host = unsafe { Box::from_raw(handle as *mut Host) };
        ports().remove(&host.adapter().owner);
        lingxia_view::renderer::beneath::gone(host.adapter().owner);
        host.dispose();
        #[cfg(all(feature = "gpu", target_os = "android"))]
        {
            let surface = host
                .adapter()
                .gpu
                .swap(0, std::sync::atomic::Ordering::AcqRel);
            if surface != 0 {
                // Java destroys the Surface after this returns: the swapchain goes first, ahead of
                // frames still queued for it, or one of them presents to a window that is gone.
                render::run_now(move || {
                    gpu_surface::suspend(surface);
                    gpu_surface::detach(surface);
                });
            }
        }
        Ok(())
    })
}

/// Posted tasks always run exactly once, even after the view is disposed.
extern "system" fn run_task<'a>(mut env: EnvUnowned<'a>, _: JClass<'a>, task: jlong) {
    run(&mut env, |_| {
        if task != 0 {
            // SAFETY: boxed by `AndroidAdapter::post_after` and handed to Java once.
            let task = unsafe { Box::from_raw(task as *mut Task) };
            task();
        }
        Ok(())
    })
}

/// The clipboard took what it was given, or did not, even after the view is disposed.
extern "system" fn copied<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    done: jlong,
    written: jboolean,
) {
    run(&mut env, |_| {
        if done != 0 {
            // SAFETY: boxed by `AndroidAdapter::write_clipboard` and handed to Java once.
            let done = unsafe { Box::from_raw(done as *mut ClipboardDone) };
            done.tell(written);
        }
        Ok(())
    })
}

macro_rules! host_call {
    ($name:ident, $method:ident) => {
        extern "system" fn $name<'a>(mut env: EnvUnowned<'a>, _: JClass<'a>, handle: jlong) {
            run(&mut env, |_| {
                host(handle)?.$method();
                Ok(())
            })
        }
    };
}
host_call!(reload, reload);
host_call!(park, park);
host_call!(request_frame, request_frame);
host_call!(redraw, redraw);
host_call!(vsync, vsync);
host_call!(retry, retry);
host_call!(long_press, long_press);
host_call!(cancel, cancel);
host_call!(focus_left, focus_left);

/// A host call that also tells the adapter Java's facts may have moved.
macro_rules! facts_call {
    ($name:ident, $method:ident) => {
        extern "system" fn $name<'a>(mut env: EnvUnowned<'a>, _: JClass<'a>, handle: jlong) {
            run(&mut env, |_| {
                let host = host(handle)?;
                host.adapter().environment_stale();
                host.$method();
                Ok(())
            })
        }
    };
}
facts_call!(redraw_behind, redraw_behind);
facts_call!(surface_changed, surface_changed);
facts_call!(time_changed, time_changed);
facts_call!(environment_changed, environment_changed);

/// Java's facts moved without a frame of their own: the next frame samples them again.
extern "system" fn environment_stale<'a>(mut env: EnvUnowned<'a>, _: JClass<'a>, handle: jlong) {
    run(&mut env, |_| {
        host(handle)?.adapter().environment_stale();
        Ok(())
    })
}

/// A Choreographer frame: it shows `present_in_us` from now, refreshes come every `interval_us`.
extern "system" fn vsync_at<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    present_in_us: jlong,
    interval_us: jlong,
) {
    run(&mut env, |_| {
        host(handle)?.vsync_at(present_in_us, u64::try_from(interval_us).unwrap_or(0));
        Ok(())
    })
}

/// The input event about to be delivered happened `age_us` ago.
extern "system" fn input_age<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    age_us: jlong,
) {
    run(&mut env, |_| {
        host(handle)?.input_age(u64::try_from(age_us).unwrap_or(0));
        Ok(())
    })
}

extern "system" fn surface_lost<'a>(mut env: EnvUnowned<'a>, _: JClass<'a>, handle: jlong) {
    run(&mut env, |_| {
        let host = host(handle)?;
        host.adapter().environment_stale();
        // The next window holds none of the frames drawn into this one.
        host.adapter()
            .window_current
            .store(false, std::sync::atomic::Ordering::Release);
        host.surface_lost();
        #[cfg(all(feature = "gpu", target_os = "android"))]
        {
            // Java destroys the Surface once this returns, so the presenter lets go of it first.
            let surface = host
                .adapter()
                .gpu
                .load(std::sync::atomic::Ordering::Acquire);
            render::run_now(move || gpu_surface::suspend(surface));
        }
        Ok(())
    })
}

/// Dev builds: replace the module in place, keeping committed state.
#[cfg(feature = "hot-swap")]
extern "system" fn swap_module<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    source: JString<'a>,
) {
    run(&mut env, |env| {
        let source = text(env, &source)?;
        host(handle)?.swap_module(source);
        Ok(())
    })
}

extern "system" fn load<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    source: JString<'a>,
) {
    run(&mut env, |env| {
        let source = text(env, &source)?;
        host(handle)?.load(source);
        Ok(())
    })
}

extern "system" fn set_visible<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    visible: jboolean,
) {
    run(&mut env, |_| {
        let host = host(handle)?;
        // A kept page measures where it is placed, a shown one where it is laid out.
        host.adapter().environment_stale();
        host.adapter()
            .shown
            .store(visible, std::sync::atomic::Ordering::Release);
        lingxia_view::renderer::pool::reranked();
        host.set_visible(visible);
        Ok(())
    })
}

/// A window overlay: frames are clear wherever the page draws nothing. Before `nativeLoad`.
extern "system" fn set_see_through<'a>(mut env: EnvUnowned<'a>, _: JClass<'a>, handle: jlong) {
    run(&mut env, |_| {
        host(handle)?
            .adapter()
            .see_through
            .store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    })
}

fn connection_ticket(value: jlong) -> Result<ConnectionTicket, Error> {
    u64::try_from(value)
        .map(ConnectionTicket::new)
        .map_err(|_| "VIEW_BRIDGE: invalid connection".into())
}

extern "system" fn connect<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    connection: jlong,
) {
    run(&mut env, |_| {
        host(handle)?.connect(connection_ticket(connection)?);
        Ok(())
    })
}

extern "system" fn request_leave<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    connection: jlong,
    reason: JString<'a>,
) {
    run(&mut env, |env| {
        let reason = text(env, &reason)?;
        host(handle)?.request_leave(connection_ticket(connection)?, reason);
        Ok(())
    })
}

extern "system" fn connection<'a>(mut env: EnvUnowned<'a>, _: JClass<'a>, handle: jlong) -> jlong {
    run(&mut env, |_| {
        Ok(host(handle)?.lifecycle().connection().get() as jlong)
    })
}

/// The presenter showing this page, `0` before it has one: names the surface in a screenshot.
extern "system" fn presenter<'a>(mut env: EnvUnowned<'a>, _: JClass<'a>, handle: jlong) -> jlong {
    run(&mut env, |_| {
        let adapter = host(handle)?.adapter();
        let gpu = adapter.gpu.load(std::sync::atomic::Ordering::Acquire);
        // With no GPU presenter the page draws on the CPU; negated, its id never meets one.
        Ok(if gpu != 0 {
            gpu as jlong
        } else {
            -(adapter.scratch_id() as jlong)
        })
    })
}

extern "system" fn frame_current<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
) -> jboolean {
    run(&mut env, |_| Ok(host(handle)?.frame_is_current()))
}

/// `GpuTextMenu.ACTIONS` order.
extern "system" fn text_menu_action<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    action: jint,
) -> jboolean {
    use lingxia_view::session::host::MenuAction;
    run(&mut env, |_| {
        let action = match action {
            0 => MenuAction::Cut,
            1 => MenuAction::Copy,
            2 => MenuAction::Paste,
            3 => MenuAction::SelectAll,
            4 => MenuAction::Undo,
            5 => MenuAction::Redo,
            _ => return Err("VIEW_MENU: unknown action".into()),
        };
        Ok(host(handle)?.text_menu_action(action))
    })
}

extern "system" fn text_menu_dismissed<'a>(mut env: EnvUnowned<'a>, _: JClass<'a>, handle: jlong) {
    run(&mut env, |_| {
        host(handle)?.text_menu_dismissed();
        Ok(())
    })
}

extern "system" fn text_handle_drag<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    active: jboolean,
) {
    run(&mut env, |_| {
        host(handle)?.text_handle_drag(active);
        Ok(())
    })
}

extern "system" fn cover<'a>(mut env: EnvUnowned<'a>, _: JClass<'a>, handle: jlong) {
    run(&mut env, |_| {
        host(handle)?.cover();
        Ok(())
    })
}

extern "system" fn reveal<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    surface_holds_frame: jboolean,
) {
    run(&mut env, |_| {
        let host = host(handle)?;
        host.adapter().environment_stale();
        host.reveal(surface_holds_frame);
        Ok(())
    })
}

/// `kind`: 0 a push starts, 1 a pop starts, 2 a displayed frame at `x`, 3 the slide ended.
/// A host bar's premultiplied RGBA8 rows (top row first, a direct buffer) to draw under the open
/// top layer at `x, y, w, h` in surface pixels; `edge` 0 top, 1 bottom. Returns the generation a
/// presented frame reports once it shows the bar, or 0 when the rows do not match the size.
#[allow(clippy::too_many_arguments)]
extern "system" fn chrome_snapshot<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    edge: jint,
    rows: JObject<'a>,
    width: jint,
    height: jint,
    x: jfloat,
    y: jfloat,
    w: jfloat,
    h: jfloat,
) -> jlong {
    run(&mut env, |env| {
        let (Ok(width), Ok(height)) = (u32::try_from(width), u32::try_from(height)) else {
            return Ok(0);
        };
        let rows = env.cast_local::<JByteBuffer>(rows)?;
        let length = env.get_direct_buffer_capacity(&rows)?;
        let address = env.get_direct_buffer_address(&rows)?;
        if address.is_null() || length as u64 != u64::from(width) * u64::from(height) * 4 {
            return Ok(0);
        }
        // SAFETY: Java keeps the direct buffer alive and unchanged for this call.
        let rgba = unsafe { std::slice::from_raw_parts(address as *const u8, length) }.to_vec();
        let edge = if edge == 0 {
            lingxia_view::ChromeEdge::Top
        } else {
            lingxia_view::ChromeEdge::Bottom
        };
        let generation = host(handle)?.set_chrome_snapshot(edge, rgba, width, height, [x, y, w, h]);
        Ok(i64::try_from(generation).unwrap_or(i64::MAX))
    })
}

/// The bars show again before the top layer closed: the page drops their snapshots.
extern "system" fn decline_chrome_snapshot<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
) {
    run(&mut env, |_| {
        host(handle)?.decline_chrome_snapshot();
        Ok(())
    })
}

extern "system" fn transition<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    kind: jint,
    x: jfloat,
) {
    run(&mut env, |_| {
        let event = match kind {
            0 | 1 => TransitionEvent::Start { pop: kind == 1 },
            2 => TransitionEvent::Frame { at: x },
            _ => TransitionEvent::End,
        };
        host(handle)?.transition(event);
        Ok(())
    })
}

extern "system" fn window_visible<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    visible: jboolean,
) {
    run(&mut env, |_| {
        host(handle)?.window_visible(visible);
        Ok(())
    })
}

extern "system" fn window_focus<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    focused: jboolean,
) {
    run(&mut env, |_| {
        host(handle)?.window_focus(focused);
        Ok(())
    })
}

extern "system" fn close_request<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
) -> jboolean {
    run(&mut env, |_| Ok(host(handle)?.close_request()))
}

extern "system" fn input_blocked<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
) -> jboolean {
    run(&mut env, |_| Ok(host(handle)?.input_blocked()))
}

extern "system" fn bridge_ready<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
) -> jboolean {
    run(&mut env, |_| Ok(host(handle)?.lifecycle().bridge_ready()))
}

extern "system" fn fail<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    error: JString<'a>,
) {
    run(&mut env, |env| {
        let error = text(env, &error)?;
        host(handle)?.fail(error);
        Ok(())
    })
}

extern "system" fn update_environment<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    update: JString<'a>,
) {
    run(&mut env, |env| {
        let update = text(env, &update)?;
        if let Err(error) = host(handle)?.update_environment(&update) {
            adapter::log(&error);
        }
        Ok(())
    })
}

#[allow(clippy::too_many_arguments)]
extern "system" fn pointer<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    phase: jint,
    id: jint,
    kind: jint,
    middle: jboolean,
    x: jfloat,
    y: jfloat,
    pressure: jfloat,
    modifiers: jint,
    slop: jfloat,
    velocity_x: jfloat,
    velocity_y: jfloat,
    min_fling: jfloat,
    age_us: jlong,
) -> jboolean {
    run(&mut env, |_| {
        let host = host(handle)?;
        let phase = match phase {
            0 => PointerPhase::Down,
            1 => PointerPhase::Move,
            2 => PointerPhase::Up,
            _ => PointerPhase::Cancel,
        };
        // Java measures the age on the monotonic clock the adapter's own clock also runs on.
        let time = u64::try_from(age_us).ok().map(|age| {
            host.adapter()
                .now()
                .saturating_sub(std::time::Duration::from_micros(age))
        });
        Ok(host.pointer(Pointer {
            phase,
            button: if middle {
                PointerButton::Middle
            } else {
                PointerButton::Primary
            },
            id: id as u32 as u64,
            kind: PointerKind::from_code(kind as u8),
            x,
            y,
            // Negative from Java means no pressure (not a pen).
            pressure: (pressure >= 0.0).then(|| pressure.min(1.0)),
            modifiers: Modifiers::from_bits(modifiers as u8),
            slop,
            velocity: [velocity_x, velocity_y],
            min_fling,
            time,
        }))
    })
}

/// Java's phase codes: 0 a notch, 1 began, 2 changed, 3 ended.
fn wheel_phase(phase: jint) -> WheelPhase {
    match phase {
        1 => WheelPhase::Began,
        2 => WheelPhase::Changed,
        3 => WheelPhase::Ended,
        _ => WheelPhase::Discrete,
    }
}

/// Mouse notches, or a touchpad's two-finger scroll in pixels; already in the core's sign.
#[allow(clippy::too_many_arguments)]
extern "system" fn wheel<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    x: jfloat,
    y: jfloat,
    dx: jfloat,
    dy: jfloat,
    precise: jboolean,
    phase: jint,
    modifiers: jint,
) -> jboolean {
    run(&mut env, |_| {
        Ok(host(handle)?.wheel(Wheel {
            x,
            y,
            dx,
            dy,
            precise,
            phase: wheel_phase(phase),
            modifiers: Modifiers::from_bits(modifiers as u8),
            touchpad_pinch: false,
        }))
    })
}

/// A touchpad pinch; `scale` is the factor since the previous event.
extern "system" fn magnify<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    x: jfloat,
    y: jfloat,
    scale: jfloat,
    phase: jint,
) -> jboolean {
    run(&mut env, |_| {
        if !scale.is_finite() || scale <= 0.0 {
            return Ok(false);
        }
        Ok(host(handle)?.magnify(Magnify {
            x,
            y,
            scale,
            phase: wheel_phase(phase),
        }))
    })
}

extern "system" fn key<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    key: jint,
    shift: jboolean,
    repeat: jboolean,
) -> jboolean {
    run(&mut env, |_| {
        let Some(key) = Key::from_code(i64::from(key)) else {
            return Ok(false);
        };
        Ok(host(handle)?.key(key, shift, repeat))
    })
}

extern "system" fn held_space<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    phase: jint,
    repeat: jboolean,
    modifiers: jint,
) -> jboolean {
    run(&mut env, |_| {
        let event = match phase {
            0 => HeldKey::SpaceDown {
                repeat,
                modifiers: Modifiers::from_bits(modifiers as u8),
            },
            1 => HeldKey::SpaceUp,
            _ => HeldKey::End,
        };
        Ok(host(handle)?.held_key(event))
    })
}

extern "system" fn editor_key<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    key: jint,
    repeat: jboolean,
) -> jboolean {
    run(&mut env, |_| {
        let Some(key) = Key::from_code(i64::from(key)) else {
            return Ok(false);
        };
        Ok(host(handle)?.editor_key_repeating(key, Some(repeat)))
    })
}

extern "system" fn caret_moves<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    key: jint,
    shift: jboolean,
    ctrl: jboolean,
) -> JString<'a> {
    use lingxia_view::text::caret::{CaretKey, motions};
    // In the order of `GpuInputConnection`'s `CARET_*`.
    const KEYS: [CaretKey; 8] = [
        CaretKey::Left,
        CaretKey::Right,
        CaretKey::Up,
        CaretKey::Down,
        CaretKey::Home,
        CaretKey::End,
        CaretKey::Backspace,
        CaretKey::Delete,
    ];
    run(&mut env, |env| {
        let moves: Vec<_> = KEYS
            .get(key as usize)
            .map(|key| motions(*key, shift, ctrl))
            .unwrap_or_default()
            .iter()
            .map(|motion| motion.edit())
            .collect();
        Ok(env.new_string(serde_json::Value::from(moves).to_string())?)
    })
}

extern "system" fn focus_entered<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    backward: jboolean,
) {
    run(&mut env, |_| {
        host(handle)?.focus_entered(backward);
        Ok(())
    })
}

extern "system" fn explore<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    active: jboolean,
    x: jfloat,
    y: jfloat,
) -> jboolean {
    run(&mut env, |_| {
        Ok(host(handle)?.explore(active.then_some([x, y])))
    })
}

/// A file drag at a surface-pixel point, or gone (`inside` false): true when an `onDrop`
/// element there takes a drop.
extern "system" fn file_drag<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    inside: jboolean,
    x: jfloat,
    y: jfloat,
) -> jboolean {
    run(&mut env, |_| {
        Ok(host(handle)?.file_drag(inside.then_some([x, y])))
    })
}

/// Files dropped at a surface-pixel point: `drop` is the frame contract's `FileDrop` of
/// `nativeImportFile` copies. True when an `onDrop` element took them.
extern "system" fn file_drop<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    x: jfloat,
    y: jfloat,
    drop: JString<'a>,
) -> jboolean {
    run(&mut env, |env| {
        let drop = text(env, &drop)?;
        Ok(match host(handle)?.file_drop([x, y], &drop) {
            Ok(taken) => taken,
            Err(error) => {
                adapter::log(&format!("file drop refused: {error}"));
                false
            }
        })
    })
}

/// Any thread: copies the file open as `fd`, which this call owns and closes, into the temp
/// storage of the page `owner` names; the frame contract's `HostFile` JSON, empty when it could
/// not.
extern "system" fn import_file<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    owner: jlong,
    fd: jint,
    name: JString<'a>,
    mime: JString<'a>,
) -> JString<'a> {
    #[cfg(unix)]
    // SAFETY: Java detached `fd` from its ParcelFileDescriptor and hands its ownership here.
    let file =
        (fd >= 0).then(|| unsafe { <std::fs::File as std::os::fd::FromRawFd>::from_raw_fd(fd) });
    #[cfg(not(unix))]
    let file: Option<std::fs::File> = {
        let _ = fd;
        None
    };
    run(&mut env, |env| {
        let (name, mime) = (text(env, &name)?, text(env, &mime)?);
        let json = file
            .ok_or_else(|| "VIEW_INPUT: no file".to_owned())
            .and_then(|file| adapter::import_file(owner, &file, &name, &mime))
            .unwrap_or_else(|error| {
                adapter::log(&format!("pasted or dropped file not copied: {error}"));
                String::new()
            });
        Ok(env.new_string(json)?)
    })
}

extern "system" fn hover<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    inside: jboolean,
    x: jfloat,
    y: jfloat,
) {
    run(&mut env, |_| {
        host(handle)?.hover(inside.then_some([x, y]));
        Ok(())
    })
}

extern "system" fn accessibility<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    id: jint,
    action: jint,
    number: jdouble,
    argument: JString<'a>,
) -> jboolean {
    run(&mut env, |env| {
        let action = match action {
            0 => AccessibilityAction::Focus,
            1 => AccessibilityAction::ClearFocus,
            2 => AccessibilityAction::Click,
            3 => AccessibilityAction::ShowOnScreen,
            4 => AccessibilityAction::ScrollForward,
            5 => AccessibilityAction::ScrollBackward,
            6 => AccessibilityAction::SetProgress(number),
            7 => AccessibilityAction::SetText(text(env, &argument)?),
            8 => AccessibilityAction::SetSelection(
                number as i32,
                text(env, &argument)?.parse().unwrap_or(-1),
            ),
            11 => AccessibilityAction::Copy,
            12 => AccessibilityAction::Cut,
            13 => AccessibilityAction::Paste(text(env, &argument)?),
            14 => AccessibilityAction::Custom(number as usize),
            15 => AccessibilityAction::Dismiss,
            16 => AccessibilityAction::ZoomIn,
            17 => AccessibilityAction::ZoomOut,
            18 => AccessibilityAction::MoveBackward,
            19 => AccessibilityAction::MoveForward,
            _ => return Err("VIEW_ACCESSIBILITY: unknown action".into()),
        };
        Ok(host(handle)?.accessibility(id as u32, action))
    })
}

extern "system" fn scroll_by<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    region: JString<'a>,
    delta: jfloat,
) -> jboolean {
    run(&mut env, |env| {
        let region = text(env, &region)?;
        Ok(host(handle)?.scroll_by(&region, delta))
    })
}

extern "system" fn can_scroll_vertically<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    direction: jint,
) -> jboolean {
    run(&mut env, |_| {
        Ok(host(handle)?.can_scroll_vertically(direction))
    })
}

/// A picture of web view `web_id`: premultiplied RGBA rows `stride` bytes apart in a direct
/// buffer.
extern "system" fn webview_picture<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    web_id: JString<'a>,
    rows: JObject<'a>,
    width: jint,
    height: jint,
    stride: jint,
) {
    run(&mut env, |env| {
        let (Ok(width), Ok(height), Ok(stride)) = (
            u16::try_from(width),
            u16::try_from(height),
            usize::try_from(stride),
        ) else {
            return Ok(());
        };
        let (row, count) = (usize::from(width) * 4, usize::from(height));
        let rows = env.cast_local::<JByteBuffer>(rows)?;
        let length = env.get_direct_buffer_capacity(&rows)?;
        let address = env.get_direct_buffer_address(&rows)?;
        if address.is_null() || count == 0 || stride < row || length < stride * (count - 1) + row {
            return Ok(());
        }
        // SAFETY: Java keeps the direct buffer alive and unchanged for this call.
        let source = unsafe { std::slice::from_raw_parts(address as *const u8, length) };
        let mut rgba = Vec::with_capacity(row * count);
        for y in 0..count {
            rgba.extend_from_slice(&source[y * stride..y * stride + row]);
        }
        host(handle)?.webview_picture_rows(text(env, &web_id)?, width, height, rgba);
        Ok(())
    })
}

extern "system" fn webview_at<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    x: jfloat,
    y: jfloat,
) -> JString<'a> {
    run(&mut env, |env| {
        let host = host(handle)?;
        let Some(mount) = host.webview_at([x, y]) else {
            return Ok(JString::null());
        };
        let scale = host
            .snapshot()
            .map(|s| s.scale)
            .unwrap_or(1.0)
            .max(f32::MIN_POSITIVE);
        let encoded = format!(
            "{}\n{}\n{}",
            mount.web_id,
            mount.bounds[0] * scale,
            mount.bounds[1] * scale
        );
        Ok(env.new_string(encoded)?)
    })
}

extern "system" fn semantic_roots<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
) -> JString<'a> {
    run(&mut env, |env| {
        let roots = host(handle)?.semantics(|projection, focus| match projection {
            Some(projection) => serde_json::json!({
                "roots": projection.roots(),
                "inputFocus": projection.input_focus(),
                "accessibilityFocus": focus,
            }),
            None => serde_json::Value::Null,
        });
        Ok(env.new_string(roots.to_string())?)
    })
}

extern "system" fn semantic_node<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    id: jint,
) -> JString<'a> {
    run(&mut env, |env| {
        let node = host(handle)?.semantics(|projection, _| {
            projection
                .and_then(|projection| projection.node(id as u32))
                .map(|node| serde_json::to_value(node).unwrap_or_default())
                .unwrap_or_default()
        });
        Ok(env.new_string(node.to_string())?)
    })
}

/// The presented frame as JSON, serialized once however many readers ask; null before one.
extern "system" fn frame_json<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
) -> JString<'a> {
    run(&mut env, |env| match host(handle)?.snapshot() {
        Some(snapshot) => Ok(env.new_string(snapshot.json())?),
        None => Ok(JString::null()),
    })
}

/// One automation request (`op` query or act) on the presented frame; answers
/// `{"value": ...}` or `{"error": "..."}` with the core's message verbatim.
extern "system" fn automate<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    request: JString<'a>,
) -> JString<'a> {
    run(&mut env, |env| {
        let request: serde_json::Value =
            serde_json::from_str(&request.try_to_string(env)?).map_err(|e| e.to_string())?;
        let reply = match host(handle)?.automation_request(&request) {
            Ok(value) => serde_json::json!({ "value": value }),
            Err(error) => serde_json::json!({ "error": error }),
        };
        Ok(env.new_string(reply.to_string())?)
    })
}

/// Drag a static-text selection end (0 anchor, 1 focus) to a logical point.
extern "system" fn move_text_selection<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    identity: JString<'a>,
    which: jint,
    x: jfloat,
    y: jfloat,
) {
    run(&mut env, |env| {
        let identity = text(env, &identity)?;
        host(handle)?.move_text_selection(identity, which.clamp(0, 1) as u8, [x, y]);
        Ok(())
    })
}

extern "system" fn set_text_selection<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    identity: JString<'a>,
    start: jint,
    end: jint,
) {
    run(&mut env, |env| {
        let identity = text(env, &identity)?;
        host(handle)?.set_text_selection(identity, start.max(0) as u32, end.max(0) as u32);
        Ok(())
    })
}

/// The selected text arrives through `inputReply(callback, {"text": ...})`; the selection clears.
extern "system" fn copy_text_selection<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    callback: jlong,
) {
    run(&mut env, |_| {
        let host = host(handle)?;
        let replier = host.clone();
        host.copy_text_selection(move |selected| {
            replier.adapter().java(|env, platform| {
                let reply = env.new_string(serde_json::json!({ "text": selected }).to_string())?;
                env.call_method(
                    platform,
                    jni_str!("inputReply"),
                    jni_sig!("(JLjava/lang/String;)V"),
                    &[JValue::Long(callback), JValue::Object(&reply)],
                )?;
                Ok(())
            })
        });
        Ok(())
    })
}

extern "system" fn clear_text_selection<'a>(mut env: EnvUnowned<'a>, _: JClass<'a>, handle: jlong) {
    run(&mut env, |_| {
        host(handle)?.clear_text_selection();
        Ok(())
    })
}

/// Unpaired surrogates must reach the session as an error, not as replacement characters.
fn utf16(env: &mut Env, value: &JString, limit: usize) -> Result<String, Error> {
    let chars = env
        .call_method(value, jni_str!("toCharArray"), jni_sig!("()[C"), &[])?
        .l()?;
    let chars = env.cast_local::<JCharArray>(chars)?;
    let length = chars.len(env)?;
    if length > limit {
        return Err("VIEW_INPUT: request budget exceeded".into());
    }
    let mut units = vec![0; length];
    chars.get_region(env, 0, &mut units)?;
    String::from_utf16(&units).map_err(|_| "VIEW_INPUT: invalid Unicode".into())
}

extern "system" fn input<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    request: JString<'a>,
    callback: jlong,
) {
    run(&mut env, |env| {
        let request = utf16(
            env,
            &request,
            lingxia_view::session::host::MAX_PASTE_REQUEST_BYTES,
        )?;
        let host = host(handle)?;
        let replier = host.clone();
        host.input(request, move |reply| {
            replier.adapter().java(|env, platform| {
                let reply = match reply {
                    Some(reply) => JObject::from(env.new_string(reply)?),
                    None => JObject::null(),
                };
                env.call_method(
                    platform,
                    jni_str!("inputReply"),
                    jni_sig!("(JLjava/lang/String;)V"),
                    &[JValue::Long(callback), JValue::Object(&reply)],
                )?;
                Ok(())
            })
        });
        Ok(())
    })
}

#[allow(clippy::too_many_arguments)]
extern "system" fn caret<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    eligible: jboolean,
    connected: jboolean,
    value: JString<'a>,
    anchor: jint,
    focus: jint,
    composition_start: jint,
    composition_end: jint,
) {
    run(&mut env, |env| {
        let state = if connected {
            Some(CaretState {
                text: text(env, &value)?,
                anchor,
                focus,
                composition: (composition_start, composition_end),
            })
        } else {
            None
        };
        host(handle)?.caret(eligible, state);
        Ok(())
    })
}

use lingxia_view::interaction::chrome::{self, ChromeNode};

fn chrome_node(env: &mut Env, node: &JString) -> Result<ChromeNode, Error> {
    Ok(ChromeNode::parse(&text(env, node)?)?)
}

/// A float array, or null for `None`.
fn floats<'a>(
    env: &mut Env<'a>,
    values: Option<&[f32]>,
) -> Result<jni::objects::JFloatArray<'a>, Error> {
    let Some(values) = values else {
        return Ok(jni::objects::JFloatArray::null());
    };
    let array = env.new_float_array(values.len())?;
    array.set_region(env, 0, values)?;
    Ok(array)
}

extern "system" fn chrome_contains<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    node: JString<'a>,
    x: jfloat,
    y: jfloat,
    own_radius: jboolean,
) -> jboolean {
    run(&mut env, |env| {
        Ok(chrome::contains(
            &chrome_node(env, &node)?,
            f64::from(x),
            f64::from(y),
            own_radius,
        ))
    })
}

/// `[center x, line bottom, line middle]` of the anchor (0) or caret (1) handle, or null.
extern "system" fn handle_endpoint<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    node: JString<'a>,
    which: jint,
) -> jni::objects::JFloatArray<'a> {
    run(&mut env, |env| {
        let end = chrome::endpoint(&chrome_node(env, &node)?, usize::from(which != 0));
        floats(
            env,
            end.map(|e| e.map(|v| v as f32))
                .as_ref()
                .map(|e| e.as_slice()),
        )
    })
}

/// `[which, center x, line bottom, line middle]` of the grabbed handle, or null.
extern "system" fn handle_hit<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    node: JString<'a>,
    x: jfloat,
    y: jfloat,
    collapsed: jboolean,
) -> jni::objects::JFloatArray<'a> {
    run(&mut env, |env| {
        let hit = chrome::handle_hit(
            &chrome_node(env, &node)?,
            f64::from(x),
            f64::from(y),
            collapsed,
        )
        .map(|(which, [cx, bottom, middle])| {
            [which as f32, cx as f32, bottom as f32, middle as f32]
        });
        floats(env, hit.as_ref().map(|h| h.as_slice()))
    })
}

/// `[x, y, edge x, edge y, visible]` for a handle drag query, or null to end the drag.
extern "system" fn handle_drag<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    node: JString<'a>,
    x: jfloat,
    y: jfloat,
) -> jni::objects::JFloatArray<'a> {
    run(&mut env, |env| {
        let drag =
            chrome::drag_point(&chrome_node(env, &node)?, f64::from(x), f64::from(y)).map(|d| {
                [
                    d.point[0] as f32,
                    d.point[1] as f32,
                    d.edge[0] as f32,
                    d.edge[1] as f32,
                    f32::from(u8::from(d.visible)),
                ]
            });
        floats(env, drag.as_ref().map(|d| d.as_slice()))
    })
}

/// Backs the GPU crash sentinel and the glass record with files in `directory`, app-private
/// storage that is not backed up; the first call in a process wins.
pub fn install_sentinel(directory: &std::path::Path) {
    lingxia_view::renderer::sentinel::install(Box::new(
        lingxia_view::renderer::sentinel::FileStore(directory.join("lingxia-gpu-sentinel")),
    ));
    lingxia_view::renderer::glass_gate::install(Box::new(
        lingxia_view::renderer::sentinel::FileStore(directory.join("lingxia-glass")),
    ));
}

extern "system" fn gpu_sentinel<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    directory: JString<'a>,
) {
    run(&mut env, |env| {
        install_sentinel(std::path::Path::new(&text(env, &directory)?));
        Ok(())
    })
}

/// A page stopped or resumed on the platform's normal path; a process killed while
/// stopped did not crash in the driver.
extern "system" fn gpu_active(_: EnvUnowned<'_>, _: JClass<'_>, active: jboolean) {
    if active {
        lingxia_view::renderer::sentinel::resumed();
    } else {
        lingxia_view::renderer::sentinel::interrupted();
    }
}

/// Bind the Surface to a GPU presenter on the render thread; Java hears back
/// through `GpuPlatform.gpuAttached` and renders on the CPU until then.
#[cfg(all(feature = "gpu", target_os = "android"))]
extern "system" fn attach<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    handle: jlong,
    surface: JObject<'a>,
    width: jint,
    height: jint,
) {
    run(&mut env, |env| {
        // SAFETY: `env` is this thread's environment and `surface` a live Surface argument.
        let window =
            unsafe { gpu_surface::NativeWindow::from_surface(env.get_raw(), surface.as_raw())? };
        let host = host(handle)?.clone();
        let adapter = host.adapter();
        let existing = adapter.gpu.load(std::sync::atomic::Ordering::Acquire);
        adapter.set_target(adapter::Target::Waiting);
        let (width, height) = (width as u32, height as u32);
        render::run(move || {
            // A driver that panics while binding leaves the page on the CPU renderer, not blank.
            let attached = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                gpu_surface::attach(window, width, height, existing)
            }))
            .unwrap_or_else(|_| Err("VIEW_GPU_LOST: binding the surface panicked".into()));
            if let Err(error) = &attached
                && !error.starts_with(lingxia_view::renderer::gpu::SURFACE_REFUSED)
            {
                lingxia_view::renderer::glass_gate::without_gpu();
            }
            let main = host.clone();
            lingxia_view::platform::MainThread::post(
                host.adapter(),
                Box::new(move || {
                    let adapter = main.adapter();
                    // A window still bound to the page's previous surface refuses a new one for a
                    // moment: the page waits and binds again rather than drawing on the CPU.
                    if let Err(error) = &attached
                        && error.starts_with(lingxia_view::renderer::gpu::SURFACE_REFUSED)
                    {
                        adapter::log(error);
                        adapter.java(|env, platform| {
                            env.call_method(
                                platform,
                                jni_str!("gpuRefused"),
                                jni_sig!("()V"),
                                &[],
                            )?;
                            Ok(())
                        });
                        return;
                    }
                    let ok = match attached {
                        Ok(id) => {
                            adapter.gpu.store(id, std::sync::atomic::Ordering::Release);
                            adapter.set_target(adapter::Target::Ready);
                            CPU_PAGES.store(false, std::sync::atomic::Ordering::Release);
                            true
                        }
                        Err(error) => {
                            // Its presenter has no window any more: frames would still go to it.
                            let old = adapter.gpu.swap(0, std::sync::atomic::Ordering::AcqRel);
                            if old != 0 {
                                render::run(move || {
                                    gpu_surface::suspend(old);
                                    gpu_surface::detach(old);
                                });
                            }
                            adapter.set_target(adapter::Target::Unavailable);
                            CPU_PAGES.store(true, std::sync::atomic::Ordering::Release);
                            adapter::log(&format!(
                                "GPU unavailable; using CPU reference renderer: {error}"
                            ));
                            false
                        }
                    };
                    let surface = adapter.gpu.load(std::sync::atomic::Ordering::Acquire);
                    let (record, backend) = match gpu_surface::describe(surface) {
                        Some(described) if ok => described,
                        _ => (String::new(), "vello-cpu"),
                    };
                    let reason = match lingxia_view::renderer::sentinel::fallback() {
                        Some(_) => " fallback=driver (refused by the GPU crash sentinel)",
                        None => "",
                    };
                    adapter::info(&format!(
                        "backend={backend} surface={surface} adapter={record}{reason}"
                    ));
                    adapter.java(|env, platform| {
                        env.call_method(
                            platform,
                            jni_str!("gpuAttached"),
                            jni_sig!("(Z)V"),
                            &[JValue::Bool(ok)],
                        )?;
                        Ok(())
                    });
                }),
            );
        });
        Ok(())
    })
}
