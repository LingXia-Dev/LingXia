//! `lx.audio`: Logic-owned playback over the host audio coordinator.

mod player;
mod record;
mod sound;
mod source;

use lingxia_media::audio::{
    AudioError, AudioErrorCode, AudioRuntime, HostEvent, Interruption, OwnerId, Route,
};
use lingxia_platform::traits::audio::{AudioBackend, AudioDeviceCapabilities};
use lxapp::LxApp;
use rong::function::Optional;
use rong::{
    HostError, JSContext, JSContextService, JSFunc, JSObject, JSResult, JSValue, Promise,
    RongJSError,
};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

type Listeners = Rc<RefCell<Vec<Option<JSFunc>>>>;

/// A player or sound the context must release at shutdown: whatever JS it
/// roots from Rust would otherwise keep the retired context alive.
trait OwnedAudio {
    fn shut_down(&self);
}

/// One Logic context's registration with the coordinator. Shutting the
/// context down disposes everything it created.
struct AudioContextService {
    handles: AudioHandles,
    route_listeners: Listeners,
    host_pump: RefCell<Option<Promise>>,
    recording: RefCell<Weak<record::Control>>,
    owned: RefCell<Vec<Weak<dyn OwnedAudio>>>,
}

#[derive(Clone)]
struct AudioHandles {
    runtime: &'static AudioRuntime,
    owner: OwnerId,
    app: Arc<LxApp>,
}

fn unsupported_audio_error() -> RongJSError {
    crate::i18n::js_error_from_business_code_with_detail(
        6000,
        "lx.audio is not supported on this host",
    )
}

impl AudioContextService {
    fn get(ctx: &JSContext) -> JSResult<AudioHandles> {
        ctx.get_service::<AudioContextService>()
            .map(|service| service.handles.clone())
            .ok_or_else(unsupported_audio_error)
    }
}

impl JSContextService for AudioContextService {
    fn on_shutdown(&self) {
        self.handles.runtime.shutdown_owner(self.handles.owner);
        let owned = std::mem::take(&mut *self.owned.borrow_mut());
        for resource in owned.iter().filter_map(Weak::upgrade) {
            resource.shut_down();
        }
        let listeners = std::mem::take(&mut *self.route_listeners.borrow_mut());
        drop(listeners);
        self.host_pump.borrow_mut().take();
    }
}

/// Record a player or sound for release at context shutdown.
fn track(ctx: &JSContext, resource: &Rc<dyn OwnedAudio>) {
    if let Some(service) = ctx.get_service::<AudioContextService>() {
        let mut owned = service.owned.borrow_mut();
        owned.retain(|weak| weak.strong_count() > 0);
        owned.push(Rc::downgrade(resource));
    }
}

fn runtime_for(app: &Arc<LxApp>) -> Option<&'static AudioRuntime> {
    if !lingxia_media::audio::available() {
        return None;
    }
    let backend: Arc<dyn AudioBackend> = app.platform.clone();
    lingxia_media::audio::start(backend)
        .inspect_err(|error| log::warn!("lx.audio unavailable: {error}"))
        .ok()
}

/// Output hardware for `lx.supports`, or `None` without a backend.
pub(crate) fn device_capabilities(app: &Arc<LxApp>) -> Option<AudioDeviceCapabilities> {
    runtime_for(app).map(AudioRuntime::capabilities)
}

/// The lxapp's onShow/onHide: foreground players pause with it.
pub(crate) fn on_visibility(ctx: &JSContext, visible: bool) {
    if let Some(service) = ctx.get_service::<AudioContextService>() {
        if !visible {
            record::hide(service);
        }
        service
            .handles
            .runtime
            .set_owner_visible(service.handles.owner, visible);
    }
}

pub(super) fn audio_error_meta(error: &AudioError) -> (&'static str, Option<&'static str>) {
    match error.code {
        AudioErrorCode::InvalidSource | AudioErrorCode::InvalidOptions => {
            (rong::error::E_INVALID_ARG, None)
        }
        AudioErrorCode::SourceTooLarge => (rong::error::E_INVALID_ARG, None),
        AudioErrorCode::StorageQuota { .. } => ("E_QUOTA", Some("storageQuotaExceeded")),
        AudioErrorCode::StorageFull => (rong::error::E_IO, Some("storageFull")),
        AudioErrorCode::SourceNotFound => (rong::error::E_NOT_FOUND, None),
        AudioErrorCode::NetworkDenied => (rong::error::E_PERMISSION_DENIED, None),
        AudioErrorCode::Network => (rong::error::E_NETWORK, None),
        AudioErrorCode::DecodeFailed => (rong::error::E_INVALID_DATA, None),
        AudioErrorCode::UnsupportedFormat => {
            (rong::error::E_NOT_SUPPORTED, Some("audioFormatUnsupported"))
        }
        AudioErrorCode::OutputUnsupported => {
            (rong::error::E_NOT_SUPPORTED, Some("audioOutputUnsupported"))
        }
        AudioErrorCode::Disposed => (rong::error::E_INVALID_STATE, Some("audioDisposed")),
        AudioErrorCode::Interrupted => (rong::error::E_INVALID_STATE, Some("audioInterrupted")),
        AudioErrorCode::Hidden => (rong::error::E_INVALID_STATE, Some("appHidden")),
        AudioErrorCode::NotLoaded => (rong::error::E_INVALID_STATE, Some("audioNotLoaded")),
        AudioErrorCode::Superseded => (rong::error::E_ABORT, None),
    }
}

pub(super) fn audio_js_error(error: &AudioError) -> RongJSError {
    match error.code {
        AudioErrorCode::InvalidSource | AudioErrorCode::InvalidOptions => {
            crate::i18n::js_invalid_parameter_error(&error.message)
        }
        AudioErrorCode::SourceTooLarge => {
            HostError::new(rong::error::E_INVALID_ARG, &error.message)
                .with_detail(&error.message)
                .into()
        }
        AudioErrorCode::StorageQuota {
            used_bytes,
            requested_bytes,
        } => crate::fs::storage::quota_error_to_js(
            lingxia_service::storage::StorageQuotaError::exceeded(
                lingxia_service::storage::Quota::Temp,
                used_bytes,
                requested_bytes,
            ),
        ),
        AudioErrorCode::StorageFull => {
            crate::fs::storage::storage_full_to_js(lingxia_service::storage::StorageShort::unknown())
        }
        AudioErrorCode::SourceNotFound => crate::i18n::js_resource_not_found_error(&error.message),
        AudioErrorCode::NetworkDenied => {
            crate::i18n::js_error_from_business_code_with_detail(3000, &error.message)
        }
        AudioErrorCode::Network => {
            crate::i18n::js_error_from_business_code_with_detail(5000, &error.message)
        }
        AudioErrorCode::DecodeFailed => HostError::new(rong::error::E_INVALID_DATA, &error.message)
            .with_detail(&error.message)
            .into(),
        AudioErrorCode::UnsupportedFormat => {
            crate::i18n::host_error_from_business_code_with_detail(6000, &error.message)
                .with_reason("audioFormatUnsupported")
                .into()
        }
        AudioErrorCode::OutputUnsupported => {
            crate::i18n::host_error_from_business_code_with_detail(6000, &error.message)
                .with_reason("audioOutputUnsupported")
                .into()
        }
        AudioErrorCode::Disposed => crate::i18n::js_state_error("audioDisposed", &error.message),
        AudioErrorCode::Interrupted => {
            crate::i18n::js_state_error("audioInterrupted", &error.message)
        }
        AudioErrorCode::Hidden => crate::i18n::js_state_error("appHidden", &error.message),
        AudioErrorCode::NotLoaded => crate::i18n::js_state_error("audioNotLoaded", &error.message),
        // A later command took over; the caller has nothing to handle.
        AudioErrorCode::Superseded => crate::task_object::abort_error(),
    }
}

pub(super) struct AbortBinding {
    signal: JSObject,
    callback: JSFunc,
}

impl AbortBinding {
    pub(super) fn detach(self) {
        if let Ok(remove) = self.signal.get::<_, JSFunc>("removeEventListener") {
            let _ = remove.call::<_, ()>(Some(self.signal.clone()), ("abort", self.callback));
        }
    }
}

/// Run `on_abort` once when `signal` aborts (now, if it already has).
/// Returns an [`AbortBinding`] that detaches the listener on early disposal.
fn bind_abort(
    ctx: &JSContext,
    signal: Option<JSObject>,
    on_abort: impl FnOnce() + 'static,
) -> JSResult<Option<AbortBinding>> {
    let Some(signal) = signal else {
        return Ok(None);
    };
    if signal.get::<_, bool>("aborted").unwrap_or(false) {
        on_abort();
        return Ok(None);
    }
    let callback = JSFunc::new_once(ctx, move || -> JSResult<()> {
        on_abort();
        Ok(())
    })?;
    let options = JSObject::new(ctx);
    options.set("once", true)?;
    let add: JSFunc = signal.get("addEventListener")?;
    add.call::<_, ()>(Some(signal.clone()), ("abort", callback.clone(), options))?;
    Ok(Some(AbortBinding { signal, callback }))
}

fn route_object(ctx: &JSContext, route: &Route) -> JSResult<JSObject> {
    let object = JSObject::new(ctx);
    object.set("output", route.output.as_str())?;
    if let Some(name) = &route.name {
        object.set("name", name.as_str())?;
    }
    Ok(object)
}

fn interruption_object(ctx: &JSContext, interruption: &Interruption) -> JSResult<JSObject> {
    let object = JSObject::new(ctx);
    object.set("phase", interruption.phase.as_str())?;
    object.set("reason", interruption.reason.as_str())?;
    object.set("shouldResume", interruption.should_resume)?;
    object.set("resumed", interruption.resumed)?;
    Ok(object)
}

pub(super) fn parse_listener(listener: JSValue) -> JSResult<JSFunc> {
    listener
        .to_rust::<JSFunc>()
        .map_err(|_| crate::i18n::js_invalid_parameter_error("listener must be a function"))
}

pub(super) fn insert_listener(
    ctx: &JSContext,
    listeners: &Listeners,
    listener: JSFunc,
) -> JSResult<(usize, JSFunc)> {
    let slot = {
        let mut slots = listeners.borrow_mut();
        if let Some(pos) = slots.iter().position(|entry| entry.is_none()) {
            slots[pos] = Some(listener);
            pos
        } else {
            slots.push(Some(listener));
            slots.len() - 1
        }
    };
    let listeners = listeners.clone();
    let unsubscribed = Cell::new(false);
    let off = JSFunc::new(ctx, move || -> JSResult<()> {
        if !unsubscribed.replace(true)
            && let Some(entry) = listeners.borrow_mut().get_mut(slot)
        {
            *entry = None;
        }
        Ok(())
    })?;
    Ok((slot, off))
}

fn notify(listeners: &Listeners, payload: &JSObject) {
    let snapshot: Vec<JSFunc> = listeners.borrow().iter().flatten().cloned().collect();
    for listener in snapshot {
        let _ = listener.call::<_, JSValue>(None, (payload.clone(),));
    }
}

fn service_listeners(ctx: &JSContext) -> JSResult<(Listeners, &'static AudioRuntime)> {
    let service = ctx
        .get_service::<AudioContextService>()
        .ok_or_else(unsupported_audio_error)?;
    Ok((service.route_listeners.clone(), service.handles.runtime))
}

/// Where audio plays right now.
fn route_get(ctx: JSContext) -> JSResult<JSObject> {
    let (_, runtime) = service_listeners(&ctx)?;
    route_object(&ctx, &runtime.route())
}

/// Called with the current route before this returns, then on each change.
fn route_watch(ctx: JSContext, listener: JSValue, options: Optional<JSValue>) -> JSResult<JSFunc> {
    let callback =
        crate::callback::reported(&ctx, "lx.audio.route.watch", parse_listener(listener)?)?;
    let (routes, runtime) = service_listeners(&ctx)?;
    let scope = ctx.clone();
    lxapp::lx::subscribe(&scope, options.0, move || {
        let (slot, unsubscribe) = insert_listener(&ctx, &routes, callback.clone())?;
        let first = route_object(&ctx, &runtime.route())?;
        if let Err(error) = callback.call::<_, JSValue>(None, (first,)) {
            if let Some(entry) = routes.borrow_mut().get_mut(slot) {
                *entry = None;
            }
            return Err(error);
        }
        Ok(unsubscribe)
    })
}

/// A long-form player: one stream at a time over a native queue. Foreground
/// only: it pauses when the lxapp hides. Without a `signal` it lives until
/// the lxapp is destroyed, so pages can share it.
fn create_player(ctx: JSContext, options: Optional<JSObject>) -> JSResult<JSObject> {
    player::create_player(ctx, options)
}

/// Preload a short effect for low-latency, polyphonic playback.
fn load_sound(ctx: JSContext, source: JSValue, options: Optional<JSObject>) -> JSResult<Promise> {
    sound::load_sound(ctx, source, options)
}

fn audio_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    let lx = ctx.global().get::<_, JSObject>("lx")?;
    if let Ok(audio) = lx.get::<_, JSObject>("audio") {
        return Ok(audio);
    }
    let audio = JSObject::new(ctx);
    lx.set("audio", audio.clone())?;
    Ok(audio)
}

fn route_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    let audio = audio_namespace(ctx)?;
    if let Ok(route) = audio.get::<_, JSObject>("route") {
        return Ok(route);
    }
    let route = JSObject::new(ctx);
    audio.set("route", route.clone())?;
    Ok(route)
}

/// The namespace objects are plain; `AudioApi` / `AudioRouteApi` in the
/// public types are their only declaration.
fn register_api(ctx: &JSContext) -> JSResult<()> {
    let audio = audio_namespace(ctx)?;
    audio.set(
        "createPlayer",
        JSFunc::new(ctx, create_player)?.name("createPlayer")?,
    )?;
    audio.set(
        "loadSound",
        JSFunc::new(ctx, load_sound)?.name("loadSound")?,
    )?;
    record::install(ctx, &audio)?;
    let route = route_namespace(ctx)?;
    route.set("get", JSFunc::new(ctx, route_get)?.name("get")?)?;
    route.set("watch", JSFunc::new(ctx, route_watch)?.name("watch")?)?;
    Ok(())
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_api(ctx)?;
    if !crate::capability::exposes(ctx, "audio") {
        return Ok(());
    }
    let app = LxApp::from_ctx(ctx)?;
    let Some(runtime) = runtime_for(&app) else {
        return Ok(());
    };
    // A context started behind the user (preload, restart while hidden) registers hidden.
    let (owner, mut host_events) = runtime.register_owner(app.is_shown());
    let route_listeners: Listeners = Rc::new(RefCell::new(Vec::new()));

    let routes = route_listeners.clone();
    let pump_ctx = ctx.clone();
    let host_pump = Promise::from_future(ctx, None, async move {
        while let Some(HostEvent::Route(change)) = host_events.recv().await {
            let payload = route_object(&pump_ctx, &change.route)?;
            notify(&routes, &payload);
        }
        Ok::<(), RongJSError>(())
    })?;
    ctx.set_service(AudioContextService {
        handles: AudioHandles {
            runtime,
            owner,
            app,
        },
        route_listeners,
        host_pump: RefCell::new(Some(host_pump)),
        recording: RefCell::default(),
        owned: RefCell::new(Vec::new()),
    });
    Ok(())
}
