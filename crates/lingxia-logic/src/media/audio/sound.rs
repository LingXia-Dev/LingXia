//! `lx.audio.loadSound`: preloaded, polyphonic effects.

use super::player::{method, parse_focus};
use super::source::{
    MAX_SOUND_BYTES, SoundSource, ensure_temp_quota, invalid_options, invalid_source,
    optional_string, resolve_sound_source,
};
use super::{AbortBinding, AudioContextService, audio_js_error, bind_abort};
use futures::channel::oneshot;
use futures::future::{Either, select};
use lingxia_media::audio::{
    AudioError, AudioErrorCode, AudioRuntime, Focus, SoundEvent, SoundOptions, VoiceParams,
};
use lingxia_transfer::store::{FetchError, FetchErrorKind, FetchRequest};
use lxapp::LxApp;
use rong::function::Optional;
use rong::{JSContext, JSFunc, JSObject, JSResult, JSValue, Promise};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

const DEFAULT_VOICES: usize = 4;
const MAX_VOICES: usize = 16;

struct SoundCore {
    runtime: &'static AudioRuntime,
    id: u64,
    disposed: Cell<bool>,
    temp_path: RefCell<Option<PathBuf>>,
    abort_binding: RefCell<Option<AbortBinding>>,
    voices: RefCell<HashMap<u64, oneshot::Sender<()>>>,
}

impl SoundCore {
    fn detach_abort(&self) {
        if let Some(binding) = self.abort_binding.borrow_mut().take() {
            binding.detach();
        }
    }

    fn clean_temp(&self) {
        if let Some(path) = self.temp_path.borrow_mut().take() {
            remove_staged(path);
        }
    }

    /// The staged copy stays until the pump sees the coordinator drop the
    /// sound: the backend may still hold it open until then.
    fn dispose(&self) {
        if !self.disposed.replace(true) {
            self.detach_abort();
            self.runtime.dispose_sound(self.id);
        }
    }

    /// The coordinator is done with this sound (or the context is closing).
    fn finish(&self) {
        self.disposed.set(true);
        self.detach_abort();
        for (_, done) in self.voices.borrow_mut().drain() {
            let _ = done.send(());
        }
        self.clean_temp();
    }
}

impl super::OwnedAudio for SoundCore {
    fn shut_down(&self) {
        self.finish();
    }
}

impl Drop for SoundCore {
    fn drop(&mut self) {
        self.clean_temp();
    }
}

/// A backend can release its file a little after the coordinator lets go
/// (Windows closes players on its own worker), so retry briefly off-thread;
/// session temp cleanup takes whatever is still left.
fn remove_staged(path: PathBuf) {
    fn gone(path: &Path) -> bool {
        match std::fs::remove_file(path) {
            Ok(()) => true,
            Err(error) => error.kind() == std::io::ErrorKind::NotFound,
        }
    }
    if gone(&path) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("lx-audio-temp".into())
        .spawn(move || {
            for _ in 0..20 {
                std::thread::sleep(Duration::from_millis(250));
                if gone(&path) {
                    return;
                }
            }
        });
}

fn number(
    object: &JSObject,
    key: &str,
    default: f64,
    range: (f64, f64),
) -> Result<f64, AudioError> {
    match object.get::<_, JSValue>(key) {
        Ok(value) if value.is_undefined() || value.is_null() => Ok(default),
        Ok(value) => value
            .to_rust::<f64>()
            .ok()
            .filter(|n| n.is_finite() && *n >= range.0 && *n <= range.1)
            .ok_or_else(|| {
                invalid_options(format!("{key} must be between {} and {}", range.0, range.1))
            }),
        Err(_) => Ok(default),
    }
}

fn parse_options(
    options: Option<&JSObject>,
) -> Result<(SoundOptions, Option<JSObject>), AudioError> {
    let mut parsed = SoundOptions {
        focus: Focus::Mix,
        obey_silent_switch: true,
        max_voices: DEFAULT_VOICES,
    };
    let Some(options) = options else {
        return Ok((parsed, None));
    };
    parsed.focus = parse_focus(optional_string(options, "focus")?, Focus::Mix)?;
    if parsed.focus == Focus::Exclusive {
        return Err(invalid_options(
            "a sound mixes or ducks; it cannot take exclusive focus",
        ));
    }
    parsed.obey_silent_switch = match options.get::<_, JSValue>("obeySilentSwitch") {
        Ok(value) if value.is_boolean() => value.to_rust::<bool>().unwrap_or(true),
        Ok(value) if value.is_undefined() || value.is_null() => parsed.focus == Focus::Mix,
        Ok(_) => return Err(invalid_options("obeySilentSwitch must be a boolean")),
        Err(_) => parsed.focus == Focus::Mix,
    };
    let voices = number(
        options,
        "maxVoices",
        DEFAULT_VOICES as f64,
        (1.0, MAX_VOICES as f64),
    )?;
    if voices.fract() != 0.0 {
        return Err(invalid_options("maxVoices must be an integer"));
    }
    parsed.max_voices = voices as usize;
    let signal = match options.get::<_, JSValue>("signal") {
        Ok(value) if !value.is_undefined() && !value.is_null() => Some(
            value
                .into_object()
                .ok_or_else(|| invalid_options("signal must be an AbortSignal"))?,
        ),
        _ => None,
    };
    Ok((parsed, signal))
}

async fn wait_abort(rx: Option<oneshot::Receiver<()>>) {
    match rx {
        Some(rx) => {
            if rx.await.is_err() {
                std::future::pending::<()>().await;
            }
        }
        None => std::future::pending::<()>().await,
    }
}

pub(super) fn load_sound(
    ctx: JSContext,
    source: JSValue,
    options: Optional<JSObject>,
) -> JSResult<Promise> {
    let service = match AudioContextService::get(&ctx) {
        Ok(service) => service,
        Err(error) => {
            return Promise::from_future(&ctx, None, async move { Err::<(), _>(error) });
        }
    };
    let (options, signal) = match parse_options(options.0.as_ref()) {
        Ok(parsed) => parsed,
        Err(error) => {
            return Promise::from_future(&ctx, None, async move {
                Err::<(), _>(audio_js_error(&error))
            });
        }
    };
    if let Err(error) = crate::task_object::validate_abort_signal(signal.as_ref()) {
        return Promise::from_future(&ctx, None, async move { Err::<(), _>(error) });
    }
    if let Some(signal) = signal
        .as_ref()
        .filter(|s| s.get::<_, bool>("aborted").unwrap_or(false))
    {
        let error = crate::task_object::signal_abort_error(&ctx, signal);
        return Promise::from_future(&ctx, None, async move { Err::<(), _>(error) });
    }
    let source = match resolve_sound_source(&service.app, &source) {
        Ok(resolved) => resolved,
        Err(error) => {
            return Promise::from_future(&ctx, None, async move {
                Err::<(), _>(audio_js_error(&error))
            });
        }
    };
    // The signal can fire during the fetch, before a sound exists to dispose.
    let aborted = Rc::new(Cell::new(false));
    let loaded_core: Rc<RefCell<Option<Rc<SoundCore>>>> = Rc::new(RefCell::new(None));
    let (abort_tx, abort_rx) = oneshot::channel::<()>();
    let abort_tx = RefCell::new(Some(abort_tx));
    let abort_signal = signal.clone();
    let abort_binding = {
        let aborted = aborted.clone();
        let loaded_core = loaded_core.clone();
        match bind_abort(&ctx, signal, move || {
            aborted.set(true);
            if let Some(tx) = abort_tx.borrow_mut().take() {
                let _ = tx.send(());
            }
            if let Some(core) = loaded_core.borrow().as_ref() {
                core.dispose();
            }
        }) {
            Ok(binding) => binding,
            Err(error) => {
                return Promise::from_future(&ctx, None, async move { Err::<(), _>(error) });
            }
        }
    };
    let abort_rx = abort_binding.is_some().then_some(abort_rx);
    let app = service.app.clone();
    let runtime = service.runtime;
    let owner = service.owner;
    let ctx_for_sound = ctx.clone();
    let ctx_for_abort = ctx.clone();
    Promise::from_future(&ctx, None, async move {
        let abort = || -> rong::RongJSError {
            match &abort_signal {
                Some(signal) => crate::task_object::signal_abort_error(&ctx_for_abort, signal),
                None => crate::task_object::abort_error(),
            }
        };
        let mut abort_binding = abort_binding;
        let (path, staged) = match source {
            SoundSource::Local { path } => (path, false),
            SoundSource::Bytes { data, extension } => {
                let stage_app = app.clone();
                let staged = tokio::task::spawn_blocking(move || -> Result<PathBuf, AudioError> {
                    let path = stage_app
                        .temp_output_path("audio", Some(&extension))
                        .map_err(|e| invalid_source(e.to_string()))?;
                    ensure_temp_quota(&stage_app, &path, data.len() as u64)?;
                    if let Err(error) = std::fs::write(&path, data) {
                        let _ = std::fs::remove_file(&path);
                        if lingxia_service::storage::is_storage_full(&error) {
                            return Err(AudioError::new(
                                AudioErrorCode::StorageFull,
                                error.to_string(),
                            ));
                        }
                        return Err(invalid_source(error.to_string()));
                    }
                    Ok(path)
                });
                let path = match select(pin!(staged), pin!(wait_abort(abort_rx))).await {
                    Either::Left((joined, _)) => match joined {
                        Ok(Ok(path)) => path,
                        Ok(Err(error)) => {
                            if let Some(binding) = abort_binding.take() {
                                binding.detach();
                            }
                            return Err(audio_js_error(&error));
                        }
                        Err(error) => {
                            if let Some(binding) = abort_binding.take() {
                                binding.detach();
                            }
                            return Err(audio_js_error(&invalid_source(error.to_string())));
                        }
                    },
                    Either::Right((_, _)) => return Err(abort()),
                };
                if aborted.get() {
                    let _ = std::fs::remove_file(&path);
                    return Err(abort());
                }
                (path, true)
            }
            SoundSource::Remote {
                url,
                headers,
                extension,
            } => {
                let fetched = match select(
                    pin!(fetch_remote(app, url, headers, &extension)),
                    pin!(wait_abort(abort_rx)),
                )
                .await
                {
                    Either::Left((result, _)) => result,
                    Either::Right((_, _)) => return Err(abort()),
                };
                if aborted.get() {
                    if let Ok(path) = fetched {
                        let _ = std::fs::remove_file(path);
                    }
                    return Err(abort());
                }
                match fetched {
                    Ok(path) => (path, true),
                    Err(error) => {
                        if let Some(binding) = abort_binding.take() {
                            binding.detach();
                        }
                        return Err(audio_js_error(&error));
                    }
                }
            }
        };
        if aborted.get() {
            if staged {
                let _ = std::fs::remove_file(&path);
            }
            return Err(abort());
        }
        let handle = runtime.load_sound(owner, options, path.to_string_lossy().into_owned());
        let core = Rc::new(SoundCore {
            runtime,
            id: handle.id,
            disposed: Cell::new(false),
            temp_path: RefCell::new(staged.then_some(path)),
            abort_binding: RefCell::new(abort_binding.take()),
            voices: RefCell::new(HashMap::new()),
        });
        *loaded_core.borrow_mut() = Some(core.clone());

        let ctx = ctx_for_sound;
        super::track(&ctx, &(core.clone() as Rc<dyn super::OwnedAudio>));
        let mut events = handle.events;
        let pump_core = core.clone();
        // The context's task registry owns the pump: it runs until the
        // coordinator drops the sound, or is aborted at context shutdown.
        Promise::from_future(&ctx, None, async move {
            while let Some(SoundEvent::VoiceEnded(voice)) = events.recv().await {
                if let Some(done) = pump_core.voices.borrow_mut().remove(&voice) {
                    let _ = done.send(());
                }
            }
            pump_core.finish();
            Ok::<(), rong::RongJSError>(())
        })?;

        let duration = match handle.loaded.await {
            Ok(Ok(duration)) => {
                if aborted.get() {
                    core.dispose();
                    return Err(abort());
                }
                duration
            }
            Ok(Err(error)) => {
                core.clean_temp();
                if aborted.get() {
                    return Err(abort());
                }
                return Err(audio_js_error(&error));
            }
            Err(_) => {
                core.clean_temp();
                if aborted.get() {
                    return Err(abort());
                }
                return Err(audio_js_error(&AudioError::disposed()));
            }
        };
        let sound = JSObject::new(&ctx);
        sound.set("durationMs", duration as f64)?;
        let c = core.clone();
        method!(&ctx, sound, "play", move |ctx: JSContext,
                                           options: Optional<JSObject>|
              -> JSResult<JSObject> {
            play_voice(&ctx, &c, options.0.as_ref())
        });
        let c = core.clone();
        method!(&ctx, sound, "stopAll", move || -> JSResult<()> {
            if !c.disposed.get() {
                c.runtime.stop_all_voices(c.id);
            }
            Ok(())
        });
        let c = core.clone();
        method!(&ctx, sound, "dispose", move || -> JSResult<()> {
            c.dispose();
            Ok(())
        });
        Ok(sound)
    })
}

/// Fetch a remote sound through the host HTTP store, partitioned by appid: a
/// repeat load is a cache hit, and the store's budget and `lx.control.cache.clear()`
/// manage the bytes. The decoder gets a private copy in this session's temp.
async fn fetch_remote(
    app: Arc<LxApp>,
    url: String,
    headers: BTreeMap<String, String>,
    extension: &str,
) -> Result<PathBuf, AudioError> {
    let store = lingxia_transfer::store::shared()
        .ok_or_else(|| AudioError::new(AudioErrorCode::Network, "the HTTP store is unavailable"))?;
    let path = app
        .temp_output_path("audio", Some(extension))
        .map_err(|e| invalid_source(e.to_string()))?;
    let mut request = FetchRequest::new(url, app.appid.clone());
    request.headers = headers.into_iter().collect();
    request.max_bytes = MAX_SOUND_BYTES as u64;
    request.timeout = Duration::from_secs(30);
    // The app's guard decides plain http, as for every other request it makes.
    request.allow_http = true;
    request.stale_on_error = true;
    request.guard = Some(lxapp::network_access::guard(app.clone()));
    store
        .fetch_to_path(request, &path)
        .await
        .map_err(sound_fetch_error)?;
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    ensure_temp_quota(&app, &path, size)?;
    Ok(path)
}

fn sound_fetch_error(error: FetchError) -> AudioError {
    let code = match error.kind {
        FetchErrorKind::Denied => AudioErrorCode::NetworkDenied,
        FetchErrorKind::TooLarge => {
            return AudioError::new(
                AudioErrorCode::SourceTooLarge,
                format!(
                    "a sound holds at most {MAX_SOUND_BYTES} bytes; use a player for long audio"
                ),
            );
        }
        FetchErrorKind::InvalidUrl | FetchErrorKind::InsecureScheme => {
            AudioErrorCode::InvalidSource
        }
        FetchErrorKind::Status(404 | 410) => AudioErrorCode::SourceNotFound,
        FetchErrorKind::Status(_)
        | FetchErrorKind::Timeout
        | FetchErrorKind::Network
        | FetchErrorKind::Redirect
        | FetchErrorKind::Io
        | FetchErrorKind::Canceled => AudioErrorCode::Network,
        FetchErrorKind::StorageFull => AudioErrorCode::StorageFull,
    };
    AudioError::new(code, error.message)
}

#[test]
fn a_refused_sound_load_reports_permission_denied() {
    let error = sound_fetch_error(FetchError {
        kind: FetchErrorKind::Denied,
        message: "refused".into(),
    });
    assert_eq!(super::audio_error_meta(&error).0, "E_PERMISSION_DENIED");
}

fn play_voice(
    ctx: &JSContext,
    core: &Rc<SoundCore>,
    options: Option<&JSObject>,
) -> JSResult<JSObject> {
    let params = match options {
        Some(options) => (|| -> Result<VoiceParams, AudioError> {
            Ok(VoiceParams {
                volume: number(options, "volume", 1.0, (0.0, 1.0))?,
                rate: number(options, "playbackRate", 1.0, (0.5, 2.0))?,
                pan: number(options, "pan", 0.0, (-1.0, 1.0))?,
                looping: match options.get::<_, JSValue>("loop") {
                    Ok(value) if value.is_boolean() => value.to_rust::<bool>().unwrap_or(false),
                    Ok(value) if value.is_undefined() || value.is_null() => false,
                    Ok(_) => return Err(invalid_options("loop must be a boolean")),
                    Err(_) => false,
                },
            })
        })()
        .map_err(|e| audio_js_error(&e))?,
        None => VoiceParams {
            volume: 1.0,
            rate: 1.0,
            pan: 0.0,
            looping: false,
        },
    };
    if core.disposed.get() {
        return Err(audio_js_error(&AudioError::disposed()));
    }
    let voice = core.runtime.play_voice(core.id, params);
    let (done, ended) = oneshot::channel::<()>();
    core.voices.borrow_mut().insert(voice, done);
    let object = JSObject::new(ctx);
    object.set(
        "ended",
        Promise::from_future(ctx, None, async move {
            let _ = ended.await;
            Ok::<(), rong::RongJSError>(())
        })?,
    )?;
    let c = core.clone();
    method!(ctx, object, "stop", move || -> JSResult<()> {
        if !c.disposed.get() {
            c.runtime.stop_voice(c.id, voice);
        }
        Ok(())
    });
    Ok(object)
}
