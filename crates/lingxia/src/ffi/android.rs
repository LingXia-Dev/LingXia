use jni::objects::{JClass, JObject, JString};
use jni::strings::JNIString;
use jni::sys::{jboolean, jdouble, jint, jlong};
use jni::{
    Env, EnvUnowned, JavaVM,
    errors::{LogErrorAndDefault, ThrowRuntimeExAndDefault},
    jni_sig, jni_str,
};
use lingxia_messaging::invoke_callback;
use lingxia_platform::CachedClass;
use log::{error, info, warn};
use lxapp::{
    CloseReason, CreatePageInstanceRequest, LxAppDelegate, LxAppUiEventType, OrientationConfig,
    PageInstanceEvent, PageNamedBy, PageOrientation, PageOwner, PageTarget, PresentationKind,
    SceneId,
};
use std::sync::OnceLock;

static JAVA_VM: OnceLock<JavaVM> = OnceLock::new();
#[path = "android/gpu_page.rs"]
mod gpu_page;
#[cfg(feature = "standard")]
#[path = "android/overlay.rs"]
mod overlay;

fn initialize_jni(vm: JavaVM) {
    let _ = JAVA_VM.set(vm);
}

/// Run closure with a JNI `Env`, attaching current thread when needed.
///
/// This is the public helper for app-side native routes that need to call Java/Kotlin
/// from non-JNI threads.
pub fn with_env<T, E>(f: impl FnOnce(&mut Env) -> Result<T, E>) -> Result<T, E>
where
    E: From<jni::errors::Error>,
{
    let vm = JAVA_VM
        .get()
        .ok_or_else(|| E::from(jni::errors::Error::UninitializedJavaVM))?;
    vm.attach_current_thread(f)
}

fn parse_close_reason(reason: &str) -> CloseReason {
    match reason.trim().to_ascii_lowercase().as_str() {
        "user" => CloseReason::User,
        "owner_closed" => CloseReason::OwnerClosed,
        "app_closed" | "appclose" | "close" => CloseReason::AppClosed,
        "programmatic" => CloseReason::Programmatic,
        "failed" | "presentation_failed" => CloseReason::Unknown,
        _ => CloseReason::Unknown,
    }
}

fn notify_page_instance_event(
    env: &mut EnvUnowned,
    page_instance_id: JString,
    event: PageInstanceEvent,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let page_instance_id: String = page_instance_id.try_to_string(env)?;
        Ok(lxapp::notify_page_instance_by_id(&page_instance_id, event).is_ok() as jboolean)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

fn init_cached_java_class(env: &mut Env<'_>, class: CachedClass) {
    match env.find_class(JNIString::new(class.class_path())) {
        Ok(local_class) => match env.new_global_ref(local_class) {
            Ok(global_class) => lingxia_platform::init_cached_class(class, global_class),
            Err(e) => warn!(
                "Failed to create global ref for cached class {}: {:?}",
                class.class_path(),
                e
            ),
        },
        Err(e) => {
            // `FindClass` leaves a pending exception. We treat this as best-effort caching,
            // so clear it to keep JNI usable.
            env.exception_clear();
            warn!(
                "Failed to find cached class {} (will retry later): {:?}",
                class.class_path(),
                e
            );
        }
    }
}

fn init_cached_java_classes(env: &mut Env<'_>) {
    // Keep this in sync with `lingxia_platform::CachedClass`.
    let classes = [
        CachedClass::Lingxia,
        CachedClass::LxApp,
        CachedClass::PreviewMediaPayload,
        CachedClass::LxAppMedia,
        CachedClass::LxAppDevice,
        CachedClass::LxAppLocation,
        CachedClass::LxAppSurface,
        CachedClass::LxAppFile,
        CachedClass::LxAppPullToRefresh,
        CachedClass::UpdateManager,
        CachedClass::LxAppCapsule,
        CachedClass::LxAppWifi,
        CachedClass::LxAppNetwork,
        CachedClass::AppScreenshot,
        CachedClass::LxAppShare,
        CachedClass::LxAppClipboard,
        CachedClass::LxAppNotification,
        CachedClass::LxAppAudio,
        CachedClass::NativeExtensions,
    ];

    for class in classes {
        init_cached_java_class(env, class);
    }
}

#[unsafe(no_mangle)]
#[allow(improper_ctypes_definitions)]
pub extern "system" fn JNI_OnLoad(vm: JavaVM, _: *mut std::os::raw::c_void) -> jint {
    crate::logging::init();
    initialize_jni(vm.clone());
    lingxia_platform::initialize_jni(vm.clone());
    #[cfg(feature = "webview")]
    lingxia_webview::platform::android::initialize_jni(vm);

    info!("Rust library loaded successfully");
    jni::sys::JNI_VERSION_1_6
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_lingxiaInit<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    data_dir: JString<'a>,
    cache_dir: JString<'a>,
    asset_manager: JObject<'a>,
    application_context: JObject<'a>,
    languages: JString<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        // Cache app/library classes here (Java -> native entrypoint) so `FindClass` resolves via
        // the app classloader. Doing this in `JNI_OnLoad` can fail on Android.
        init_cached_java_classes(env);

        let gpu_class = env.find_class(jni_str!("com/lingxia/view/GpuView"))?;
        if let Err(error) = lingxia_view_android::register_natives(env, &gpu_class) {
            error!("Failed to register Android GPU renderer: {error}");
            return Err(jni::errors::Error::JniCall(jni::errors::JniError::Unknown));
        }
        lingxia_platform::traits::screenshot::set_surface_frames(lingxia_view_android::frame);

        let data_dir_str: String = data_dir.try_to_string(env)?;
        // Before `init` warms the GPU for the home page: a driver that crashes compiling must be
        // on record. `noBackupFilesDir` is the sibling of `filesDir`, which `data_dir` is.
        if let Some(app_dir) = std::path::Path::new(&data_dir_str).parent() {
            lingxia_view_android::install_sentinel(&app_dir.join("no_backup"));
        }
        gpu_page::initialize(env)?;
        lxapp::add_display_language_effective_listener(Box::new(|_| {
            lingxia_platform::display_language_changed();
        }));
        #[cfg(feature = "standard")]
        overlay::initialize(env)?;
        let cache_dir_str: String = cache_dir.try_to_string(env)?;
        let languages_str: String = languages.try_to_string(env)?;

        log::info!(
            "Initializing Lingxia SDK with data_dir: {}, cache_dir: {}, languages: {}",
            data_dir_str,
            cache_dir_str,
            languages_str
        );

        let platform = unsafe {
            lingxia_platform::os::Platform::from_java(
                env,
                asset_manager.as_raw(),
                application_context.as_raw(),
                data_dir_str,
                cache_dir_str,
                languages_str,
            )
        }
        .map_err(|_| jni::errors::Error::JniCall(jni::errors::JniError::Unknown))?;

        let home_app_id = match crate::init_with_platform(platform) {
            Ok(home_app_id) => home_app_id,
            Err(error) => {
                error!("Failed to initialize LingXia runtime: {error}");
                return Ok(JString::null());
            }
        };

        // Return the home appid
        match home_app_id.into_lxapp_id() {
            Some(appid) => {
                let java_string = env.new_string(&appid)?;
                Ok(java_string)
            }
            None => {
                error!("Failed to obtain LxApp home app details during initialization.");
                Ok(JString::null())
            }
        }
    })
    .resolve::<LogErrorAndDefault>()
}

/// Dev sessions: pull the home lxapp's dev bundle before `lingxiaInit`. Called
/// on a background thread; init must not wait on the network on the UI thread.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_prepareDevBundles<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    data_dir: JString<'a>,
    cache_dir: JString<'a>,
    asset_manager: JObject<'a>,
    application_context: JObject<'a>,
    languages: JString<'a>,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        #[cfg(feature = "devtool")]
        {
            let platform = unsafe {
                lingxia_platform::os::Platform::from_java(
                    env,
                    asset_manager.as_raw(),
                    application_context.as_raw(),
                    data_dir.try_to_string(env)?,
                    cache_dir.try_to_string(env)?,
                    languages.try_to_string(env)?,
                )
            }
            .map_err(|_| jni::errors::Error::JniCall(jni::errors::JniError::Unknown))?;
            crate::devtool::prepare_dev_bundles(platform);
        }
        #[cfg(not(feature = "devtool"))]
        let _ = (
            env,
            data_dir,
            cache_dir,
            asset_manager,
            application_context,
            languages,
        );
        Ok(())
    })
    .resolve::<LogErrorAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_getDisplayLanguage<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
) -> JString<'a> {
    env.with_env(|env| env.new_string(crate::app::display_language().as_str()))
        .resolve::<LogErrorAndDefault>()
}

/// Widen the compact tab strip to the declaration cap. Tablets stay mobile
/// for `showOn`; this only changes how many strip slots fit.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_setPad(
    _env: EnvUnowned,
    _class: JClass,
    pad: jboolean,
) {
    lxapp::host_class::set_pad(pad);
}

/// The launch face is on screen, in this appearance — the one the system
/// splash resolved. Runs before runtime initialization; the launch face must
/// never wait on the runtime.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_splashMarkLaunchFace<'a>(
    _env: EnvUnowned<'a>,
    _class: JClass<'a>,
    dark: jboolean,
) {
    crate::splash::mark_launch_face(dark)
}

/// A theme role as `#rrggbb` or `#aarrggbb`: `appid`'s theme, or the host's for an empty `appid`.
/// Empty when there is no host theme or the role is unknown.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_themeRole<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
    role: JString<'a>,
    dark: jboolean,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let appid = appid.try_to_string(env)?;
        let role = role.try_to_string(env)?;
        let color = lxapp::theme::theme_role(&appid, &role, dark);
        env.new_string(color.map(lingxia_theme::Rgba::argb_hex).unwrap_or_default())
    })
    .resolve::<LogErrorAndDefault>()
}

/// What lies under a page (`shown` is its instance id or webtag, empty for the page the lxapp
/// shows) or a float (its surface id), as `#rrggbb`; empty once it is gone.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_floorOf<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
    shown: JString<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let appid = appid.try_to_string(env)?;
        let shown = shown.try_to_string(env)?;
        let color = lxapp::theme::floor_of(&appid, &shown);
        env.new_string(color.map(lingxia_theme::Rgba::argb_hex).unwrap_or_default())
    })
    .resolve::<LogErrorAndDefault>()
}

/// The look a page (`shown` is its instance id or webtag) pins, `light` or `dark`; empty where it
/// follows its lxapp.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_pinOf<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
    shown: JString<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let appid = appid.try_to_string(env)?;
        let shown = shown.try_to_string(env)?;
        env.new_string(match lxapp::theme::pin_of(&appid, &shown) {
            Some(look) if look.is_dark() => "dark",
            Some(_) => "light",
            None => "",
        })
    })
    .resolve::<LogErrorAndDefault>()
}

/// The configured minimum hold, in milliseconds.
///
/// Read at dismissal rather than at attach: this resolves from `app.json`,
/// which the runtime loads well after the bootstrap activity has already put
/// the cover on screen.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_splashMinDurationMs(
    _env: EnvUnowned,
    _class: JClass,
) -> jlong {
    jlong::try_from(lingxia_host_config::splash_min_duration().as_millis()).unwrap_or(jlong::MAX)
}

/// Dev mark state: 0=hidden, 1=DEV, 2=PAIR, 3=disconnected, 4=connected.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_devMark(
    _env: EnvUnowned,
    _class: JClass,
) -> jint {
    lingxia_host_config::dev_mark() as jint
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_forwardHostLog(
    mut env: EnvUnowned,
    _class: JClass,
    level: jint,
    category: JString,
    appid: JString,
    path: JString,
    message: JString,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let category: String = category.try_to_string(env)?;
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        let message: String = message.try_to_string(env)?;
        Ok(crate::logging::forward_host_log(
            level, &category, &appid, &path, &message,
        ))
    })
    .resolve::<LogErrorAndDefault>()
}

/// Set the runtime log threshold (0=verbose … 4=error). See
/// [`crate::logging::set_log_level`].
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_setLogLevel(
    _env: EnvUnowned,
    _class: JClass,
    level: jint,
) {
    crate::logging::set_log_level(level);
}

/// Whether a host log at `level` would be recorded. See
/// [`crate::logging::host_log_enabled`].
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_hostLogEnabled(
    _env: EnvUnowned,
    _class: JClass,
    level: jint,
) -> jboolean {
    crate::logging::host_log_enabled(level) as jboolean
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onPageShow(
    mut env: EnvUnowned,
    _class: JClass,
    appid: JString,
    path: JString,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;

        if let Some(lxapp) = lxapp::try_get(&appid) {
            lxapp.on_page_show(path);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[cfg(feature = "webview")]
/// The WebView object of `page`, ready to hand to a container. A cached page
/// re-enters the transition immediately, so its live scheme is stamped before
/// it becomes visible, not after the show animation.
fn java_webview_of<'l>(
    env: &mut Env<'l>,
    page: &lxapp::PageInstance,
) -> Result<JObject<'l>, jni::errors::Error> {
    let Some(webview) = page.webview() else {
        return Ok(JObject::null());
    };
    if let Some(app) = lxapp::try_get(&page.appid()) {
        app.republish_page_scheme(page);
    }
    let local_ref = env.new_local_ref(webview.get_java_webview())?;
    Ok(unsafe { JObject::from_raw(env, local_ref.into_raw()) })
}

fn java_page_view_of<'l>(
    env: &mut Env<'l>,
    page: &lxapp::PageInstance,
) -> Result<JObject<'l>, jni::errors::Error> {
    if page.renderer() == lxapp::PageRenderer::Gpu {
        return gpu_page::java_view(env, page);
    }
    #[cfg(feature = "webview")]
    let view = java_webview_of(env, page);
    // Such a page never got a view: it failed to open as not supported.
    #[cfg(not(feature = "webview"))]
    let view = Ok(JObject::null());
    view
}

fn deliver_page_view(
    callback: &jni::objects::Global<JObject<'static>>,
    outcome: lxapp::PageWebViewAwait,
) {
    let _ = with_env(|env| -> Result<(), jni::errors::Error> {
        let (view, status): (JObject, jint) = match outcome {
            lxapp::PageWebViewAwait::Ready(page) => {
                let view = java_page_view_of(env, &page)?;
                let status = if view.is_null() { 1 } else { 0 };
                (view, status)
            }
            lxapp::PageWebViewAwait::Failed(reason) => {
                warn!("page View is not available: {reason}");
                (JObject::null(), 1)
            }
            lxapp::PageWebViewAwait::Gone => (JObject::null(), 2),
        };
        env.call_method(
            callback,
            jni_str!("onResult"),
            jni_sig!("(Landroid/view/View;I)V"),
            &[(&view).into(), status.into()],
        )?;
        Ok(())
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_awaitPageView<'a>(
    mut env: EnvUnowned<'a>,
    _: JClass<'a>,
    appid: JString<'a>,
    session_id: jlong,
    webtag: JString<'a>,
    callback: JObject<'a>,
) -> JObject<'a> {
    env.with_env(|env| -> Result<JObject, jni::errors::Error> {
        let appid = appid.try_to_string(env)?;
        let webtag = if webtag.is_null() {
            None
        } else {
            Some(webtag.try_to_string(env)?)
        };
        let callback = std::sync::Arc::new(env.new_global_ref(callback)?);
        let done = || {
            let callback = callback.clone();
            move |outcome| deliver_page_view(&callback, outcome)
        };
        match lxapp::await_page_webview(&appid, session_id as u64, webtag.as_deref(), done()) {
            lxapp::PageWebView::Ready(page) => {
                let view = java_page_view_of(env, &page)?;
                if view.is_null() {
                    page.on_webview_ready(done());
                }
                Ok(view)
            }
            lxapp::PageWebView::Pending => Ok(JObject::null()),
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[cfg(feature = "webview")]
/// Tell `callback` how waiting for a page's WebView ended:
/// status 0 ready, 1 failed, 2 the page is gone.
fn deliver_page_webview(
    callback: &jni::objects::Global<JObject<'static>>,
    outcome: lxapp::PageWebViewAwait,
) {
    let _ = with_env(|env| -> Result<(), jni::errors::Error> {
        let (webview, status): (JObject, jint) = match &outcome {
            lxapp::PageWebViewAwait::Ready(page) => {
                let webview = java_webview_of(env, page)?;
                let status = if webview.is_null() { 1 } else { 0 };
                (webview, status)
            }
            lxapp::PageWebViewAwait::Failed(reason) => {
                warn!("page WebView is not available: {reason}");
                (JObject::null(), 1)
            }
            lxapp::PageWebViewAwait::Gone => (JObject::null(), 2),
        };
        env.call_method(
            callback,
            jni_str!("onResult"),
            jni_sig!("(Lcom/lingxia/lxapp/WebView;I)V"),
            &[(&webview).into(), status.into()],
        )?;
        Ok(())
    });
}

#[cfg(feature = "webview")]
/// The WebView of the page a container must present, or a callback when it
/// is ready. `webtag` names one page instance exactly; null means the app's
/// current page. Returns the WebView when it is ready now (`callback` is then
/// not called); otherwise returns null and calls
/// `callback.onResult(webView, status)` once, later, on a runtime thread.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_awaitPageWebView<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
    session_id: jlong,
    webtag: JString<'a>,
    callback: JObject<'a>,
) -> JObject<'a> {
    env.with_env(|env| -> Result<JObject, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let webtag: Option<String> = if webtag.is_null() {
            None
        } else {
            Some(webtag.try_to_string(env)?)
        };
        let callback = std::sync::Arc::new(env.new_global_ref(&callback)?);
        let done = || {
            let callback = callback.clone();
            move |outcome| deliver_page_webview(&callback, outcome)
        };
        match lxapp::await_page_webview(&appid, session_id as u64, webtag.as_deref(), done()) {
            lxapp::PageWebView::Ready(page) => {
                let webview = java_webview_of(env, &page)?;
                if webview.is_null() {
                    // Discarded between the readiness check and here: wait for
                    // it to be recreated rather than leave the caller waiting
                    // for a callback that would never come.
                    page.on_webview_ready(done());
                }
                Ok(webview)
            }
            lxapp::PageWebView::Pending => Ok(JObject::null()),
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[cfg(feature = "webview")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_findWebViewByPageInstanceId<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    page_instance_id: JString<'a>,
) -> JObject<'a> {
    env.with_env(|env| -> Result<JObject, jni::errors::Error> {
        let page_instance_id: String = page_instance_id.try_to_string(env)?;
        let page_instance_id = page_instance_id.trim();
        if page_instance_id.is_empty() {
            return Ok(JObject::null());
        }
        let Some(page) = lxapp::find_page_by_instance_id(page_instance_id) else {
            return Ok(JObject::null());
        };
        java_webview_of(env, &page)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_findPageViewByPageInstanceId<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    page_instance_id: JString<'a>,
) -> JObject<'a> {
    env.with_env(|env| -> Result<JObject, jni::errors::Error> {
        let page_instance_id: String = page_instance_id.try_to_string(env)?;
        let page_instance_id = page_instance_id.trim();
        if page_instance_id.is_empty() {
            return Ok(JObject::null());
        }
        let Some(page) = lxapp::find_page_by_instance_id(page_instance_id) else {
            return Ok(JObject::null());
        };
        java_page_view_of(env, &page)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_notifyPageInstanceMounted(
    mut env: EnvUnowned,
    _class: JClass,
    page_instance_id: JString,
) -> jboolean {
    notify_page_instance_event(&mut env, page_instance_id, PageInstanceEvent::Mounted)
}

/// Process-level foreground state: whether any activity is started.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onHostForegroundChanged(
    _env: EnvUnowned,
    _class: JClass,
    foreground: jboolean,
) {
    crate::app::set_foreground(foreground);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onMemoryPressure(
    _env: EnvUnowned,
    _class: JClass,
) {
    lxapp::release_retained_surfaces();
    lingxia_view_android::release_transient();
    lingxia_view_android::lingxia_view::ViewWorker::release_spares();
    lingxia_view_android::lingxia_view::memory_pressure();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onHostAppearanceChanged(
    _env: EnvUnowned,
    _class: JClass,
) {
    lxapp::refresh_auto_appearances();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onHostHighContrastChanged(
    _env: EnvUnowned,
    _class: JClass,
    high_contrast: jboolean,
) {
    lxapp::set_system_high_contrast(high_contrast);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onHostLocaleChanged(
    mut env: EnvUnowned,
    _class: JClass,
    languages: JString,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let languages: String = languages.try_to_string(env)?;
        let list = lingxia_platform::traits::app_runtime::split_languages(&languages);
        if let Err(error) = lxapp::refresh_display_language_system(&list) {
            log::warn!("Ignoring invalid Android host languages '{languages}': {error}");
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onHostRegionChanged(
    mut env: EnvUnowned,
    _class: JClass,
    time_zone: JString,
    hour_cycle: JString,
    first_weekday: jint,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let time_zone: String = time_zone.try_to_string(env)?;
        let hour_cycle: String = hour_cycle.try_to_string(env)?;
        lxapp::update_device_region(
            Some(&time_zone),
            Some(&hour_cycle),
            lxapp::weekday_from_sunday_first(first_weekday),
        );
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_notifyPageInstanceVisible(
    mut env: EnvUnowned,
    _class: JClass,
    page_instance_id: JString,
) -> jboolean {
    notify_page_instance_event(&mut env, page_instance_id, PageInstanceEvent::Visible)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_notifyPageInstanceHidden(
    mut env: EnvUnowned,
    _class: JClass,
    page_instance_id: JString,
    reason: JString,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let page_instance_id: String = page_instance_id.try_to_string(env)?;
        let reason: String = reason.try_to_string(env)?;
        Ok(lxapp::notify_page_instance_by_id(
            &page_instance_id,
            PageInstanceEvent::Hidden {
                reason: parse_close_reason(&reason),
            },
        )
        .is_ok() as jboolean)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_disposePageInstance(
    mut env: EnvUnowned,
    _class: JClass,
    page_instance_id: JString,
    reason: JString,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let page_instance_id: String = page_instance_id.try_to_string(env)?;
        let reason: String = reason.try_to_string(env)?;
        Ok(
            lxapp::dispose_page_instance_by_id(&page_instance_id, parse_close_reason(&reason))
                .is_ok() as jboolean,
        )
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onSurfaceClosed(
    mut env: EnvUnowned,
    _class: JClass,
    appid: JString,
    id: JString,
    reason: JString,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let id: String = id.try_to_string(env)?;
        let reason: String = reason.try_to_string(env)?;
        if let Some(lxapp) = lxapp::try_get(&appid) {
            let _ = lxapp.forget_surface_with_reason(&id, &reason);
        }
        #[cfg(feature = "standard")]
        {
            Ok(lingxia_logic::notify_surface_closed(&id, &reason) as jboolean)
        }
        #[cfg(not(feature = "standard"))]
        {
            Ok(false as jboolean)
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

// Function for LxAppActivity class to handle the LxApp close event
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onLxAppClosed(
    mut env: EnvUnowned,
    _class: JClass,
    appid: JString,
    session_id: jlong,
) -> jint {
    env.with_env(|env| -> Result<jint, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        Ok(crate::close::report(&appid, session_id) as jint)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// The app sheet of `session_id` is laid out and done rising: its `opened` settles.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onLxAppSheetPresented(
    mut env: EnvUnowned,
    _class: JClass,
    appid: JString,
    session_id: jlong,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        if session_id > 0
            && let Some(lxapp) = lxapp::try_get(&appid)
        {
            lxapp.on_sheet_presented(session_id as u64);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Get navigation bar configuration for a specific page
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_getNavigationBarState<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
    path: JString<'a>,
) -> JObject<'a> {
    env.with_env(|env| -> Result<JObject, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;

        // Get the lxapp instance
        let Some(lxapp) = lxapp::try_get(&appid) else {
            return Ok(JObject::null());
        };

        // Get navigation bar state from page
        let nav_state = lxapp.get_navbar_state(&path);

        // Find the NavigationBarState class
        let nav_bar_class =
            env.find_class(jni_str!("com/lingxia/lxapp/chrome/NavigationBarState"))?;

        let style = lxapp.resolved_navigation_bar_style(&path);
        let capsule = lxapp.resolved_capsule_style(&path);
        let bg_color_int = style.background_color.argb() as i32;
        let foreground_color_int = style.foreground_color.argb() as i32;
        let divider_color_int = style.divider_color.argb() as i32;
        let text_style_value = style.foreground_text_style();

        // Create Java strings
        let title_text = env.new_string(nav_state.title())?;
        let text_style = env.new_string(text_style_value)?;

        let obj = env.new_object(
            nav_bar_class,
            jni_sig!("(IIILjava/lang/String;Ljava/lang/String;ZZZIIII)V"),
            &[
                (bg_color_int as jint).into(),
                (foreground_color_int as jint).into(),
                (divider_color_int as jint).into(),
                (&text_style).into(),
                (&title_text).into(),
                (nav_state.show_navbar as jboolean).into(),
                (nav_state.show_back_button as jboolean).into(),
                (nav_state.home_button_visible() as jboolean).into(),
                (capsule.background_color.argb() as jint).into(),
                (capsule.foreground_color.argb() as jint).into(),
                (capsule.divider_color.argb() as jint).into(),
                (capsule.interaction_color.argb() as jint).into(),
            ],
        )?;
        Ok(obj)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Check if pull-to-refresh is enabled for a specific page
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_isPullDownRefreshEnabled<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
    path: JString<'a>,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;

        if lxapp::is_pull_down_refresh_enabled(&appid, &path) {
            Ok(true)
        } else {
            Ok(false)
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Get page orientation for a specific page
/// Returns: 0=auto, 1=portrait, 2=landscape, 3=reverse-portrait, 4=reverse-landscape
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_getPageOrientation<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
    path: JString<'a>,
) -> jint {
    env.with_env(|env| -> Result<jint, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;

        let Some(lxapp_instance) = lxapp::try_get(&appid) else {
            return Ok(0);
        };

        let orientation = lxapp_instance.get_page_orientation(&path);
        Ok(orientation_to_android_value(orientation))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

fn orientation_to_android_value(orientation: OrientationConfig) -> jint {
    match (orientation.mode, orientation.rotation) {
        (PageOrientation::Auto, _) => 0,
        (PageOrientation::Portrait, 180) => 3,
        (PageOrientation::Portrait, _) => 1,
        (PageOrientation::Landscape, 180) => 4,
        (PageOrientation::Landscape, _) => 2,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_lingxia_app_NativeApi_onLxappEvent(
    mut env: EnvUnowned,
    _class: JClass,
    appid: JString,
    event_type: jint,
    data: JString,
) -> jint {
    env.with_env(|env| -> Result<jint, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let data_str: String = data.try_to_string(env)?;

        let ui_event_type = match event_type {
            0 => LxAppUiEventType::TabBarClick,
            1 => LxAppUiEventType::CapsuleClick,
            2 => LxAppUiEventType::NavigationClick,
            3 => LxAppUiEventType::BackPress,
            4 => LxAppUiEventType::PullDownRefresh,
            _ => {
                error!("Unknown UI event type: {}", event_type);
                return Ok(0);
            }
        };

        let Some(lxapp) = lxapp::try_get(&appid) else {
            return Ok(0);
        };
        Ok(lxapp.on_lxapp_event_result(ui_event_type, data_str) as jint)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_lingxia_app_NativeApi_onDeviceOrientationChanged(
    mut env: EnvUnowned,
    _class: JClass,
    appid: JString,
    session_id: jlong,
    value: JString,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let value: String = value.try_to_string(env)?;

        let Some(lxapp) = lxapp::try_get(&appid) else {
            return Ok(false);
        };

        if session_id <= 0 {
            return Ok(false);
        }
        if lxapp.session_id() != session_id as u64 {
            return Ok(false);
        }

        let normalized = match value.as_str() {
            "portrait" => "portrait",
            "landscape" => "landscape",
            _ => return Ok(false),
        };

        let payload = format!(r#"{{"value":"{}"}}"#, normalized);
        if lxapp::publish_app_event(&appid, "DeviceOrientationChange", Some(payload)) {
            Ok(true)
        } else {
            Ok(false)
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

// Function to notify the Rust layer that an LxApp has been opened
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onLxAppOpened<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
    path: JString<'a>,
    session_id: jlong,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        if session_id <= 0 {
            warn!(
                "onLxAppOpened called without valid session_id for {}",
                appid
            );
            return env.new_string("");
        }
        let Some(lxapp_instance) = lxapp::try_get(&appid) else {
            return env.new_string("");
        };
        if lxapp_instance.session_id() != session_id as u64 {
            return env.new_string("");
        }

        let resolved_path = lxapp::create_page_instance(CreatePageInstanceRequest {
            owner: PageOwner::Scene(SceneId("system".to_string())),
            appid: appid.clone(),
            target: PageTarget::Path(path),
            query: None,
            surface: PresentationKind::Window,
            named_by: PageNamedBy::HostCode,
        })
        .map(|created| created.resolved_path)
        .unwrap_or_default();

        match env.new_string(&resolved_path) {
            Ok(jstring) => Ok(jstring),
            Err(_) => {
                // Return empty string as fallback
                env.new_string("").or_else(|_| {
                    // If even empty string fails, return null
                    Ok(JString::null())
                })
            }
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Like `onLxAppOpened`, for an open the runtime asked for: `webtag` names
/// the page instance to present and the route comes from it. When that
/// instance is already gone the app's current page stands in.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onLxAppPageOpened<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
    webtag: JString<'a>,
    session_id: jlong,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let webtag: String = webtag.try_to_string(env)?;
        let Some(app) = lxapp::try_get(&appid)
            .filter(|app| session_id > 0 && app.session_id() == session_id as u64)
        else {
            return env.new_string("");
        };
        let route = lxapp::find_page_by_webtag(&appid, &webtag)
            .map(|page| page.path())
            .or_else(|| app.peek_current_page_path())
            .unwrap_or_default();

        let resolved_path = lxapp::create_page_instance(CreatePageInstanceRequest {
            owner: PageOwner::Scene(SceneId("system".to_string())),
            appid,
            target: PageTarget::Path(route),
            query: None,
            surface: PresentationKind::Window,
            named_by: PageNamedBy::Runtime,
        })
        .map(|created| created.resolved_path)
        .unwrap_or_default();
        env.new_string(&resolved_path)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Get LxApp information using new typed API
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_getLxAppInfo<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
) -> JObject<'a> {
    env.with_env(|env| -> Result<JObject, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let Some(lxapp) = lxapp::try_get(&appid) else {
            return Ok(JObject::null());
        };

        let lxapp_info = lxapp.get_lxapp_info();

        // Find the LxAppInfo class
        let lxapp_info_class = env.find_class(jni_str!("com/lingxia/lxapp/LxAppInfo"))?;

        // Create Java strings. The name resolves through the registry first, so
        // a renamed app reads the same here as it does on every other host.
        let app_name =
            lxapp::lxapp_display_name(&appid).unwrap_or_else(|| lxapp_info.app_name.clone());
        let app_name_str = env.new_string(&app_name)?;
        let version_str = env.new_string(&lxapp_info.version)?;
        let release_type_str = env.new_string(&lxapp_info.release_type)?;
        let cache_dir_str = env.new_string(lxapp.user_cache_dir.to_string_lossy())?;

        // Create LxAppInfo object (appName, version, releaseType, cacheDir)
        let obj = env.new_object(
            lxapp_info_class,
            jni_sig!("(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V"),
            &[
                (&app_name_str).into(),
                (&version_str).into(),
                (&release_type_str).into(),
                (&cache_dir_str).into(),
            ],
        )?;
        Ok(obj)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_getLxAppMoreActions<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let json = lxapp::try_get(&appid)
            .map(|app| app.more_actions_json())
            .unwrap_or_else(|| r#"{"generation":0,"items":[]}"#.to_string());
        env.new_string(json)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Whether the tab bar shows over the page at `path`, whichever page is current.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_tabBarVisibleOn<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
    path: JString<'a>,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let path: String = path.try_to_string(env)?;
        Ok(lxapp::try_get(&appid)
            .and_then(|lxapp| lxapp.get_tabbar())
            .is_some_and(|tabbar| tabbar.is_visible_on(&path)))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

// Get TabBar configuration using new typed API
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_getTabBarState<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
) -> JObject<'a> {
    env.with_env(|env| -> Result<JObject, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;

        let Some(lxapp) = lxapp::try_get(&appid) else {
            return Ok(JObject::null());
        };
        let Some(tab_bar_config) = lxapp.get_tabbar() else {
            return Ok(JObject::null());
        };
        let Some(resolved_style) = lxapp.resolved_tabbar_style() else {
            return Ok(JObject::null());
        };

        // Find the TabBarState class
        let tab_bar_class = env.find_class(jni_str!("com/lingxia/lxapp/chrome/TabBarState"))?;

        let background_color = resolved_style
            .background_color
            .map(|color| color.argb() as i32)
            .unwrap_or(0);

        let selected_color = resolved_style.selected_foreground_color.argb() as i32;

        let color = resolved_style.foreground_color.argb() as i32;

        let border_style = resolved_style
            .divider_color
            .map(|color| color.argb() as i32)
            .unwrap_or(0);

        let dimension = 64;

        // Create TabBarItem list
        let array_list_class = env.find_class(jni_str!("java/util/ArrayList"))?;

        let tab_items_list = env.new_object(array_list_class, jni_sig!("()V"), &[])?;

        for (index, item) in tab_bar_config.visible_items() {
            if let Some(tab_item) = create_tab_bar_item(
                env,
                index as i32,
                item,
                tab_bar_config.selected_index == index as i32,
            ) {
                let _ = env.call_method(
                    &tab_items_list,
                    jni_str!("add"),
                    jni_sig!("(Ljava/lang/Object;)Z"),
                    &[(&tab_item).into()],
                );
            } else {
                log::warn!(
                    "[Android] Failed to create TabBar item in getTabBarState for {}",
                    item.page_path
                );
            }
        }

        // Create Position enum
        let position_class =
            env.find_class(jni_str!("com/lingxia/lxapp/chrome/TabBarState$Position"))?;

        let position_enum = env.get_static_field(
            position_class,
            jni_str!("BOTTOM"),
            jni_sig!("Lcom/lingxia/lxapp/chrome/TabBarState$Position;"),
        )?;

        // Create TabBarState object (all parameters non-nullable)
        let obj = env.new_object(
            tab_bar_class,
            jni_sig!("(IIIIILcom/lingxia/lxapp/chrome/TabBarState$Position;Ljava/util/List;ZII)V"),
            &[
                background_color.into(),
                selected_color.into(),
                color.into(),
                border_style.into(),
                dimension.into(),
                (&position_enum).into(),
                (&tab_items_list).into(),
                lxapp.tabbar_visible_now().into(),
                tab_bar_config.selected_index.into(),
                tab_bar_config.compact_overflow_slot_index().into(),
            ],
        )?;
        Ok(obj)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Create TabBarItem with actual badge and red dot data from Rust
fn create_tab_bar_item<'a>(
    env: &mut Env<'a>,
    index: i32,
    item: &lxapp::tabbar::TabBarItem,
    selected: bool,
) -> Option<JObject<'a>> {
    // Find TabBarItem class
    let tab_item_class = match env.find_class(jni_str!("com/lingxia/lxapp/chrome/TabBarItem")) {
        Ok(c) => c,
        Err(_) => return None,
    };

    // Create strings
    let page_path = match env.new_string(&item.page_path) {
        Ok(s) => s,
        Err(_) => return None,
    };
    let text = match env.new_string(item.text.as_deref().unwrap_or("")) {
        Ok(s) => s,
        Err(_) => return None,
    };
    let icon_path = match env.new_string(item.icon_path.as_deref().unwrap_or("")) {
        Ok(s) => s,
        Err(_) => return None,
    };

    // Create badge string from actual Rust data (nullable)
    let badge_jstring = match &item.badge {
        Some(badge) => match env.new_string(badge) {
            Ok(s) => s.into(),
            Err(_) => JObject::null(),
        },
        None => JObject::null(),
    };

    // Create TabBarItem object with actual data
    env.new_object(
        tab_item_class,
        jni_sig!("(ILjava/lang/String;Ljava/lang/String;Ljava/lang/String;ZLjava/lang/String;Z)V"),
        &[
            index.into(),
            (&page_path).into(),
            (&text).into(),
            (&icon_path).into(),
            selected.into(),
            (&badge_jstring).into(),
            item.has_red_dot.into(), // Use actual red dot data from Rust
        ],
    )
    .ok()
}

/// Handle DeepLink URL by processing the path without host
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onAppLinkReceived(
    mut env: EnvUnowned,
    _class: JClass,
    applink_url: JString,
) -> jint {
    env.with_env(|env| -> Result<jint, jni::errors::Error> {
        let url: String = applink_url.try_to_string(env)?;
        Ok(lingxia_service::applink::deliver(&url) as jint)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// A local notification was tapped. The token is opaque to the SDK; the host
/// resolves it to the target it staged when the notification was published.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onNotificationActivated(
    mut env: EnvUnowned,
    _class: JClass,
    activation_token: JString,
) -> jint {
    env.with_env(|env| -> Result<jint, jni::errors::Error> {
        let token: String = activation_token.try_to_string(env)?;
        Ok(crate::navigation::activate_notification(&token) as jint)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Get current active LxApp ID and path from Rust stack
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_getCurrentLxApp<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
) -> JObject<'a> {
    env.with_env(|env| -> Result<JObject, jni::errors::Error> {
        let (current_appid, current_path, current_session_id) = lxapp::get_current_lxapp();

        let current_lxapp_class = env.find_class(jni_str!("com/lingxia/app/CurrentLxApp"))?;

        // Create Java strings
        let appid_str = env.new_string(&current_appid)?;
        let path_str = env.new_string(&current_path)?;

        // Create CurrentLxApp object
        let obj = env.new_object(
            current_lxapp_class,
            jni_sig!("(Ljava/lang/String;Ljava/lang/String;J)V"),
            &[
                (&appid_str).into(),
                (&path_str).into(),
                (current_session_id as jlong).into(),
            ],
        )?;
        Ok(obj)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_openInitialHome(
    _env: EnvUnowned,
    _class: JClass,
) -> jboolean {
    crate::bootstrap::open_initial_home(false) as jboolean
}

/// Get runtime session id for a specific LxApp.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_getLxAppSessionId<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
) -> jlong {
    env.with_env(|env| -> Result<jlong, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let session_id = lxapp::try_get(&appid)
            .map(|lxapp| lxapp.session_id() as jlong)
            .unwrap_or(0);
        Ok(session_id)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Re-measure host chrome and publish the Page Chrome View snapshot.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_syncLxAppHostUI<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let Some(lxapp) = lxapp::try_get(&appid) else {
            return Ok(false);
        };
        lxapp.sync_host_ui();
        Ok(true)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeExtensions_nativeResolve(
    mut env: EnvUnowned,
    _class: JClass,
    call_id: jlong,
    json: JString,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let json = json.try_to_string(env)?;
        Ok(lingxia_platform::extension_channel::resolve(call_id as u64, json) as jboolean)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeExtensions_nativeReject(
    mut env: EnvUnowned,
    _class: JClass,
    call_id: jlong,
    code: JString,
    message: JString,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let failure = lingxia_platform::extension_channel::PlatformFailure::new(
            code.try_to_string(env)?,
            message.try_to_string(env)?,
        );
        Ok(lingxia_platform::extension_channel::reject(call_id as u64, failure) as jboolean)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Callback from platform (called from Kotlin via NativeAPI)
///
/// # Parameters
/// - `id`: Callback ID for correlating with pending operation
/// - `success`: Whether the operation completed successfully
/// - `data`: When `success=true`, contains JSON payload; when `success=false`, contains error code string (see i18n/err_code)
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onCallback(
    mut env: EnvUnowned,
    _class: JClass,
    id: jlong,
    success: jboolean,
    data: JString,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let id = id as u64;

        let data_str: String = match data.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(e) => {
                error!("[Android] Failed to get data string: {}", e);
                let _ = invoke_callback(id, Err(1000));
                return Ok(false);
            }
        };

        let result = if success {
            Ok(data_str)
        } else {
            Err(data_str.parse::<u32>().unwrap_or(1000))
        };

        if invoke_callback(id, result) {
            Ok(true)
        } else {
            warn!("[Android] Callback not found for id={}", id);
            Ok(false)
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onAudioPcm(
    mut env: EnvUnowned,
    _class: JClass,
    id: jlong,
    rate: jint,
    bytes: jni::objects::JByteArray,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        Ok(lingxia_platform::traits::audio::deliver_pcm(
            id as u64,
            rate as u32,
            1,
            env.convert_byte_array(&bytes)?,
        ))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Binary callback for `AppScreenshot.captureWindow`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onAppScreenshotResult(
    mut env: EnvUnowned,
    _class: JClass,
    callback_id: jlong,
    ok: jboolean,
    format: jint,
    width: jint,
    height: jint,
    bytes: jni::objects::JByteArray,
    surfaces_json: JString,
    error: JString,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let id = callback_id as u64;
        let data = if bytes.is_null() {
            Vec::new()
        } else {
            env.convert_byte_array(&bytes)?
        };
        let surfaces = if surfaces_json.is_null() {
            String::new()
        } else {
            surfaces_json.try_to_string(env)?
        };
        let err_str = if error.is_null() {
            String::new()
        } else {
            error.try_to_string(env)?
        };
        if !lingxia_platform::deliver_app_screenshot_result(
            id, ok, format, width, height, data, surfaces, err_str,
        ) {
            warn!("[Android] AppScreenshot callback not found for id={}", id);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Notify native layer that app entered foreground
/// This should be called from LxAppActivity.onStart
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onAppShow(
    mut env: EnvUnowned,
    _class: JClass,
    lxappid: JString,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let lxappid: String = match lxappid.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(e) => {
                error!(
                    "[Android] Failed to get lxappid string for onAppShow: {}",
                    e
                );
                return Err(e);
            }
        };

        lxapp::notify_host_seen(&lxappid, true);
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Notify native layer that app entered background
/// This should be called from LxAppActivity.onStop
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_onAppHide(
    mut env: EnvUnowned,
    _class: JClass,
    lxappid: JString,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let lxappid: String = match lxappid.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(e) => {
                error!(
                    "[Android] Failed to get lxappid string for onAppHide: {}",
                    e
                );
                return Err(e);
            }
        };

        lxapp::notify_host_seen(&lxappid, false);
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Resolve a lx:// URI or sandbox path to a native-consumable URL/path.
///
/// - Accepts `lx://usercache/...`, `lx://userdata/...`, relative paths like `images/1.png`,
///   and absolute paths.
/// - Returns `null` if the path is not accessible inside the app sandbox.
/// - Passes through `http(s)://...` unchanged.
/// - Returns `file://...` for local filesystem paths.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_resolveLxUri<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
    input: JString<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let appid: String = match appid.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(_) => return Ok(JString::null()),
        };

        let input: String = match input.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(_) => return Ok(JString::null()),
        };

        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Ok(JString::null());
        }

        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            return env.new_string(trimmed).or_else(|_| Ok(JString::null()));
        }

        let Some(lxapp) = lxapp::try_get(&appid) else {
            return Ok(JString::null());
        };

        let resolved = if let Some(path) = trimmed.strip_prefix("file://") {
            lxapp.resolve_accessible_path(path).ok()
        } else {
            lxapp.resolve_accessible_path(trimmed).ok()
        };

        let Some(resolved) = resolved else {
            return Ok(JString::null());
        };

        let resolved_str = resolved.to_string_lossy();
        env.new_string(format!("file://{}", resolved_str))
            .or_else(|_| Ok(JString::null()))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_openBrowserTab<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
    session_id: jlong,
    url: JString<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let appid: String = match appid.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(_) => return Ok(JString::null()),
        };
        let url: String = match url.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(_) => return Ok(JString::null()),
        };
        if session_id <= 0 {
            return Ok(JString::null());
        }

        let tab_id = match crate::browser::open_for_app(&appid, session_id as u64, &url, None) {
            Ok(tab_id) => tab_id,
            Err(e) => {
                error!("[Android] openBrowserTab failed: {}", e);
                return Ok(JString::null());
            }
        };

        env.new_string(tab_id).or_else(|_| Ok(JString::null()))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Browser chrome shows its system-page entries only when the host bundles them.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_browserSystemPagesEnabled(
    _env: EnvUnowned,
    _class: JClass,
) -> jboolean {
    lingxia_host_config::browser_system_pages_enabled()
}

/// Native browser chrome only: the authority remains sealed in Rust.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_openBrowserSystemPage<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    page: JString<'a>,
    query_json: JString<'a>,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let page: String = page.try_to_string(env)?;
        let query_json: String = query_json.try_to_string(env)?;
        Ok(crate::browser::open_system_page_json(&page, &query_json) as jboolean)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_openStandaloneBrowserTab<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
    session_id: jlong,
    url: JString<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let appid = match appid.try_to_string(env) {
            Ok(value) => value.to_string(),
            Err(_) => return Ok(JString::null()),
        };
        let url = match url.try_to_string(env) {
            Ok(value) => value.to_string(),
            Err(_) => return Ok(JString::null()),
        };
        if session_id <= 0 {
            return Ok(JString::null());
        }
        let tab_id =
            match crate::browser::open_standalone_for_app(&appid, session_id as u64, &url, None) {
                Ok(tab_id) => tab_id,
                Err(error) => {
                    error!("[Android] openStandaloneBrowserTab failed: {}", error);
                    return Ok(JString::null());
                }
            };
        env.new_string(tab_id).or_else(|_| Ok(JString::null()))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Open an aside tab in the shared in-app browser: self chrome minus the
/// address bar (compact `{ url } with placement: 'aside'`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_openAsideBrowserTab<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
    session_id: jlong,
    url: JString<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let appid: String = match appid.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(_) => return Ok(JString::null()),
        };
        let url: String = match url.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(_) => return Ok(JString::null()),
        };
        if session_id <= 0 {
            return Ok(JString::null());
        }

        let tab_id = match crate::browser::open_aside_for_app(&appid, session_id as u64, &url, None)
        {
            Ok(tab_id) => tab_id,
            Err(e) => {
                error!("[Android] openAsideBrowserTab failed: {}", e);
                return Ok(JString::null());
            }
        };

        env.new_string(tab_id).or_else(|_| Ok(JString::null()))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Whether the tab belongs to the API-managed aside browser group.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_browserTabIsAside(
    mut env: EnvUnowned,
    _class: JClass,
    tab_id: JString,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let tab_id: String = match tab_id.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(_) => return Ok(false),
        };
        Ok(crate::browser::tab_is_aside(&tab_id))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// The user's New Tab: like `openBrowserTab` at `about:blank`, and the start page over it is
/// owed focus.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_openUserNewBrowserTab<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
    session_id: jlong,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let appid: String = match appid.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(_) => return Ok(JString::null()),
        };
        let owner =
            (!appid.is_empty() && session_id > 0).then_some((appid.as_str(), session_id as u64));
        match crate::browser::open_user_new_tab(owner) {
            Ok(tab_id) => env.new_string(tab_id).or_else(|_| Ok(JString::null())),
            Err(e) => {
                error!("[Android] openUserNewBrowserTab failed: {}", e);
                Ok(JString::null())
            }
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Whether the tab is at its start, where the start page shows over it.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_browserTabAtStart(
    mut env: EnvUnowned,
    _class: JClass,
    tab_id: JString,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let tab_id: String = match tab_id.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(_) => return Ok(false),
        };
        Ok(crate::browser::tab_at_start(&tab_id))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// The address that failed or crashed, while the error page stands for it; null otherwise.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_browserTabFailedUrl<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    tab_id: JString<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let Ok(tab_id) = tab_id.try_to_string(env) else {
            return Ok(JString::null());
        };
        match crate::browser::tab_failed_url(&tab_id.to_string()) {
            Some(url) => env.new_string(url),
            None => Ok(JString::null()),
        }
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// One-shot: true once after the user's New Tab, when the start page should take focus.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_browserTakeStartFocus(
    mut env: EnvUnowned,
    _class: JClass,
    tab_id: JString,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let tab_id: String = match tab_id.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(_) => return Ok(false),
        };
        Ok(crate::browser::take_start_focus(&tab_id))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// The address field took focus: a later start-page focus claim is refused.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_browserAddressBarFocused(
    _env: EnvUnowned,
    _class: JClass,
) {
    crate::browser::address_bar_focused();
}

/// A new start page as JSON `{appId, sessionId, pageInstanceId, iconPath}`; null when none is
/// declared or it could not be made.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_createBrowserStartPage<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let page = match crate::browser::create_start_page() {
            Ok(Some(page)) => page,
            Ok(None) => return Ok(JString::null()),
            Err(e) => {
                error!("[Android] createBrowserStartPage failed: {}", e);
                return Ok(JString::null());
            }
        };
        let json = serde_json::json!({
            "appId": page.appid,
            "sessionId": page.session_id,
            "pageInstanceId": page.page_instance_id,
            "iconPath": page.icon_path,
        });
        env.new_string(json.to_string())
            .or_else(|_| Ok(JString::null()))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Whether the start page instance still lives; untitled is still alive.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_browserStartPageAlive(
    mut env: EnvUnowned,
    _class: JClass,
    appid: JString,
    page_instance_id: JString,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let (Ok(appid), Ok(id)) = (
            appid.try_to_string(env),
            page_instance_id.try_to_string(env),
        ) else {
            return Ok(false);
        };
        Ok(crate::browser::start_page_alive(
            &appid.to_string(),
            &id.to_string(),
        ))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// The start page's title in the current language; empty once the instance is gone.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_browserStartPageTitle<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
    page_instance_id: JString<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let (Ok(appid), Ok(id)) = (
            appid.try_to_string(env),
            page_instance_id.try_to_string(env),
        ) else {
            return env.new_string("");
        };
        let title = crate::browser::start_page_title(&appid.to_string(), &id.to_string())
            .unwrap_or_default();
        env.new_string(title)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// The address bar's submit as JSON `{action, url?}`; empty when the host resolves it itself.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_browserSubmitAddress<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    raw: JString<'a>,
    current_url: JString<'a>,
    tab_id: JString<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let (Ok(raw), Ok(current_url), Ok(tab_id)) = (
            raw.try_to_string(env),
            current_url.try_to_string(env),
            tab_id.try_to_string(env),
        ) else {
            return env.new_string("");
        };
        let reply = crate::browser::submit_address(&raw, &current_url, &tab_id).unwrap_or_default();
        env.new_string(reply)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_browserTabClose(
    mut env: EnvUnowned,
    _class: JClass,
    tab_id: JString,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let tab_id: String = match tab_id.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(_) => return Ok(false),
        };
        Ok(crate::browser::close(&tab_id).is_ok())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_browserTabNavigate(
    mut env: EnvUnowned,
    _class: JClass,
    tab_id: JString,
    url: JString,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let tab_id: String = match tab_id.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(_) => return Ok(false),
        };
        let url: String = match url.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(_) => return Ok(false),
        };
        Ok(crate::browser::navigate(&tab_id, &url).is_ok())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_browserTabReload(
    mut env: EnvUnowned,
    _class: JClass,
    tab_id: JString,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let tab_id: String = tab_id.try_to_string(env)?.to_string();
        Ok(crate::browser::reload(&tab_id))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Puts an image of the tab's page on the clipboard. It is fetched on the way.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_browserCopyImage(
    mut env: EnvUnowned,
    _class: JClass,
    tab_id: JString,
    url: JString,
    user_agent: JString,
    cookie: JString,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let tab_id: String = tab_id.try_to_string(env)?.to_string();
        let url: String = url.try_to_string(env)?.to_string();
        let user_agent: String = user_agent.try_to_string(env)?.to_string();
        let cookie: String = cookie.try_to_string(env)?.to_string();
        let given = |text: String| (!text.is_empty()).then_some(text);
        if let Err(e) = crate::browser::copy_image(&tab_id, &url, given(user_agent), given(cookie))
        {
            error!("[Android] browserCopyImage failed: {}", e);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_browserTabActivate(
    mut env: EnvUnowned,
    _class: JClass,
    tab_id: JString,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let tab_id: String = tab_id.try_to_string(env)?.to_string();
        crate::browser::mark_active(&tab_id);
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_getBuiltinBrowserAppId<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        env.new_string(crate::browser::APP_ID)
            .or_else(|_| Ok(JString::null()))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[cfg(feature = "webview")]
/// The WebView a browser tab shows. A tab on an internal page has a page
/// instance keyed by the tab's path; one on an external document has only
/// the tab's own WebView.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_findBrowserTabWebView<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    tab_id: JString<'a>,
) -> JObject<'a> {
    env.with_env(|env| -> Result<JObject, jni::errors::Error> {
        let tab_id: String = tab_id.try_to_string(env)?;
        let path = crate::browser::tab_path(&tab_id);
        let Some(app) = lxapp::try_get(crate::browser::APP_ID).filter(|_| !path.is_empty()) else {
            return Ok(JObject::null());
        };
        if let Some(page) = app.get_page(&path) {
            let webview = java_webview_of(env, &page)?;
            if !webview.is_null() {
                return Ok(webview);
            }
        }
        let webtag =
            lingxia_webview::WebTag::new(crate::browser::APP_ID, &path, Some(app.session_id()));
        let Some(webview) = lingxia_webview::runtime::find_webview(&webtag) else {
            return Ok(JObject::null());
        };
        let local_ref = env.new_local_ref(webview.get_java_webview())?;
        Ok(unsafe { JObject::from_raw(env, local_ref.into_raw()) })
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_setSurfaceWidth(
    mut env: EnvUnowned,
    _class: JClass,
    appid: JString,
    width: jdouble,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let appid: String = match appid.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(_) => return Ok(false),
        };
        Ok(lxapp::try_get(&appid)
            .map(|lxapp| lxapp.set_surface_width(width))
            .unwrap_or(false) as jboolean)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_setSurfaceViewport(
    mut env: EnvUnowned,
    _class: JClass,
    appid: JString,
    width: jdouble,
    height: jdouble,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let appid: String = match appid.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(_) => return Ok(false),
        };
        Ok(lxapp::try_get(&appid)
            .map(|lxapp| lxapp.set_surface_viewport(width, height))
            .unwrap_or(false) as jboolean)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_surfaceDerivedLayout<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let appid: String = match appid.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(_) => return Ok(JString::null()),
        };
        let json = lxapp::try_get(&appid)
            .and_then(|lxapp| lxapp.surface_derived_layout())
            .and_then(|layout| serde_json::to_string(&layout).ok())
            .unwrap_or_else(|| "null".to_string());
        env.new_string(json).or_else(|_| Ok(JString::null()))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Show `lingxia.yaml` panel `surface_id` (lxapp content) in the window graph and open
/// its lxapp as that panel. False when it is not such a panel.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_openDeclaredPanel<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    surface_id: JString<'a>,
    edge: JString<'a>,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let surface_id: String = surface_id.try_to_string(env)?;
        let edge: String = edge.try_to_string(env)?;
        Ok(crate::app::declared_panel::open(&surface_id, &edge) as jboolean)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// End the lxapp a declared panel showed.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_closeDeclaredPanel<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        Ok(crate::app::declared_panel::close(&appid) as jboolean)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// The aside slot's controls and the moves between main and aside, on the
/// window graph `appid` reaches. `arg` is the surface id, slot kind or edge
/// the command takes.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_asideCommand<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    appid: JString<'a>,
    command: JString<'a>,
    arg: JString<'a>,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let appid: String = appid.try_to_string(env)?;
        let command: String = command.try_to_string(env)?;
        let arg: String = arg.try_to_string(env)?;
        let Some(app) = lxapp::try_get(&appid) else {
            return Ok(false as jboolean);
        };
        let done = match command.as_str() {
            "focus" => app.focus_shell_surface(&arg),
            "collapse" => app.set_shell_slot_collapsed(&arg, true),
            "restore" => app.set_shell_slot_collapsed(&arg, false),
            "maximize" => app.set_shell_slot_maximized(&arg, true),
            "unmaximize" => app.set_shell_slot_maximized(&arg, false),
            "unregister" => {
                app.unregister_host_aside(&arg);
                true
            }
            "promote" => app
                .promote_aside_to_main()
                .inspect_err(|err| warn!("aside promotion refused for {appid}: {err}"))
                .is_ok(),
            "demote" => app
                .demote_main_to_aside(&arg)
                .inspect_err(|err| warn!("main demotion refused for {appid}: {err}"))
                .is_ok(),
            _ => false,
        };
        Ok(done as jboolean)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[cfg(feature = "webview")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_urlSurfaceLoads<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    surface_id: JString<'a>,
    url: JString<'a>,
    main_frame: jboolean,
    new_window: jboolean,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, jni::errors::Error> {
        let surface_id: String = surface_id.try_to_string(env)?;
        let url: String = url.try_to_string(env)?;
        Ok(lxapp::url_surface_loads(&surface_id, &url, main_frame, new_window) as jboolean)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[cfg(feature = "webview")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_urlSurfacePersonActed<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    surface_id: JString<'a>,
    by_engine: jboolean,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let surface_id: String = surface_id.try_to_string(env)?;
        lxapp::url_surface_person_acted(&surface_id, by_engine);
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[cfg(feature = "webview")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_webviewLoadErrorDocument<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    url: JString<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let url: String = url.try_to_string(env)?;
        env.new_string(crate::webview_error::load_error_document(&url))
            .or_else(|_| Ok(JString::null()))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_handleBrowserNavigationPolicy<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    request_json: JString<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<JString, jni::errors::Error> {
        let request_json: String = match request_json.try_to_string(env) {
            Ok(s) => s.to_string(),
            Err(_) => return Ok(JString::null()),
        };

        let Some(response_json) = crate::browser::classify_navigation_json(&request_json) else {
            return Ok(JString::null());
        };

        env.new_string(response_json)
            .or_else(|_| Ok(JString::null()))
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_getAppCapabilities(
    _env: EnvUnowned,
    _class: JClass,
) -> jint {
    crate::capabilities::app_capabilities() as jint
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_app_NativeApi_shouldEnableWebViewDebugging(
    _env: EnvUnowned,
    _class: JClass,
) -> jboolean {
    crate::should_enable_webview_debugging()
}
