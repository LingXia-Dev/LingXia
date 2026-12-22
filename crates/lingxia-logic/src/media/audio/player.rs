//! `lx.audio.createPlayer`: a JS handle over one coordinator player.

use super::source::{invalid_options, optional_string, resolve_player_source, verify_remote_urls};
use super::{
    AbortBinding, AudioContextService, audio_error_meta, audio_js_error, bind_abort,
    interruption_object, parse_listener,
};
use futures::channel::oneshot;
use lingxia_media::audio::{
    AudioError, AudioRuntime, Focus, OutputRequest, PlayerCommand, PlayerEvent, PlayerOptions,
    PlayerSnapshot, QueueEntry, Repeat, Reply,
};
use lxapp::LxApp;
use rong::function::Optional;
use rong::{JSContext, JSFunc, JSObject, JSResult, JSValue, Promise};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Instant;

type Pending = oneshot::Sender<Result<Reply, AudioError>>;

/// A `load()`'s items as given, keyed by its `SetQueue` request. A snapshot
/// names the queue its index points into (`queue_req`), so an event racing a
/// `load()` still echoes the items it refers to.
type Queues = Vec<(u64, Vec<JSValue>)>;

struct PlayerCore {
    runtime: &'static AudioRuntime,
    app: Arc<LxApp>,
    id: u64,
    shared: Arc<Mutex<PlayerSnapshot>>,
    queues: RefCell<Queues>,
    /// The queue of the last dispatched `state`, for the events that follow it.
    dispatched_queue: Cell<u64>,
    listeners: RefCell<HashMap<&'static str, Vec<Option<JSFunc>>>>,
    pending: RefCell<HashMap<u64, Pending>>,
    next_req: Cell<u64>,
    load_gen: Cell<u64>,
    abort_binding: RefCell<Option<AbortBinding>>,
    disposed: Cell<bool>,
    /// Every JS value is dropped; nothing can be stored again.
    released: Cell<bool>,
}

impl PlayerCore {
    fn snapshot(&self) -> PlayerSnapshot {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn send(&self, command: PlayerCommand) -> oneshot::Receiver<Result<Reply, AudioError>> {
        self.send_req(command).1
    }

    /// `send`, also returning the request id (0 when nothing was sent).
    fn send_req(
        &self,
        command: PlayerCommand,
    ) -> (u64, oneshot::Receiver<Result<Reply, AudioError>>) {
        let (tx, rx) = oneshot::channel();
        if self.disposed.get() {
            let _ = tx.send(Err(AudioError::disposed()));
            return (0, rx);
        }
        let req = self.next_req.get();
        self.next_req.set(req + 1);
        self.pending.borrow_mut().insert(req, tx);
        self.runtime.player_command(self.id, req, command);
        (req, rx)
    }

    /// A synchronous setting: written to the snapshot at once, applied
    /// natively after; the coordinator then emits `state`.
    fn apply(&self, write: impl FnOnce(&mut PlayerSnapshot)) -> JSResult<()> {
        if self.disposed.get() {
            return Err(audio_js_error(&AudioError::disposed()));
        }
        write(&mut self.shared.lock().unwrap_or_else(|e| e.into_inner()));
        self.runtime
            .player_command(self.id, 0, PlayerCommand::ApplySettings);
        Ok(())
    }

    fn emit(&self, event: &'static str, payload: JSValue) {
        let listeners: Vec<JSFunc> = self
            .listeners
            .borrow()
            .get(event)
            .map(|slots| slots.iter().flatten().cloned().collect())
            .unwrap_or_default();
        for listener in listeners {
            // A throwing listener must not starve the others.
            let _ = listener.call::<_, JSValue>(None, (payload.clone(),));
        }
    }

    fn add_listener(
        self: &Rc<Self>,
        ctx: &JSContext,
        event: &'static str,
        listener: JSFunc,
    ) -> JSResult<(usize, JSFunc)> {
        // A released core never fires again; storing would only re-root JS.
        if self.released.get() {
            return Ok((usize::MAX, JSFunc::new(ctx, || {})?));
        }
        let slot = {
            let mut listeners = self.listeners.borrow_mut();
            let slots = listeners.entry(event).or_default();
            if let Some(pos) = slots.iter().position(|entry| entry.is_none()) {
                slots[pos] = Some(listener);
                pos
            } else {
                slots.push(Some(listener));
                slots.len() - 1
            }
        };
        let core = self.clone();
        let unsubscribed = Cell::new(false);
        let off = JSFunc::new(ctx, move || -> JSResult<()> {
            if !unsubscribed.replace(true)
                && let Some(entry) = core
                    .listeners
                    .borrow_mut()
                    .get_mut(event)
                    .and_then(|slots| slots.get_mut(slot))
            {
                *entry = None;
            }
            Ok(())
        })?;
        Ok((slot, off))
    }

    fn queue(&self, queue_req: u64) -> Vec<JSValue> {
        self.queues
            .borrow()
            .iter()
            .find(|(req, _)| *req == queue_req)
            .map(|(_, items)| items.clone())
            .unwrap_or_default()
    }

    fn item(&self, queue_req: u64, index: Option<usize>) -> Option<JSValue> {
        let queues = self.queues.borrow();
        let (_, items) = queues.iter().find(|(req, _)| *req == queue_req)?;
        items.get(index?).cloned()
    }

    /// A dispatched snapshot's queue is current: earlier ones are unreachable.
    fn dispatched(&self, queue_req: u64) {
        self.dispatched_queue.set(queue_req);
        let stale: Queues = {
            let mut queues = self.queues.borrow_mut();
            let (stale, kept) = std::mem::take(&mut *queues)
                .into_iter()
                .partition(|(req, _)| *req < queue_req);
            *queues = kept;
            stale
        };
        drop(stale);
    }

    fn detach_abort(&self) {
        if let Some(binding) = self.abort_binding.borrow_mut().take() {
            binding.detach();
        }
    }

    fn bump_load_gen(&self) -> u64 {
        let next = self.load_gen.get().wrapping_add(1);
        self.load_gen.set(next);
        next
    }

    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        self.bump_load_gen();
        self.detach_abort();
        self.runtime
            .player_command(self.id, 0, PlayerCommand::Dispose);
    }

    /// Drop every JS value the core roots. A listener that closes over its
    /// player would otherwise hold player, core and context in a cycle.
    fn release(&self) {
        self.disposed.set(true);
        self.released.set(true);
        self.bump_load_gen();
        self.detach_abort();
        let listeners = std::mem::take(&mut *self.listeners.borrow_mut());
        let queues = std::mem::take(&mut *self.queues.borrow_mut());
        let pending: Vec<Pending> = self
            .pending
            .borrow_mut()
            .drain()
            .map(|(_, tx)| tx)
            .collect();
        drop((listeners, queues));
        for tx in pending {
            let _ = tx.send(Err(AudioError::disposed()));
        }
    }
}

impl super::OwnedAudio for PlayerCore {
    fn shut_down(&self) {
        self.release();
    }
}

/// Change the rate without a jump in the extrapolated position: what played at
/// the old rate is folded into the anchor first.
fn set_rate(snap: &mut PlayerSnapshot, rate: f64) {
    snap.position_ms = snap.position_now();
    snap.position_at = Instant::now();
    snap.rate = rate;
}

fn error_object(ctx: &JSContext, error: &AudioError, index: Option<usize>) -> JSResult<JSObject> {
    let (code, reason) = audio_error_meta(error);
    let value = JSObject::new(ctx);
    value.set("code", code)?;
    if let Some(reason) = reason {
        value.set("reason", reason)?;
    }
    value.set("message", error.message.as_str())?;
    match index {
        Some(i) => value.set("index", i as f64)?,
        None => value.set("index", JSValue::null(ctx))?,
    };
    Ok(value)
}

fn state_object(ctx: &JSContext, core: &PlayerCore, snap: &PlayerSnapshot) -> JSResult<JSObject> {
    let state = JSObject::new(ctx);
    state.set("playback", snap.status.as_str())?;
    state.set("buffering", snap.buffering)?;
    state.set("seeking", snap.seeking)?;
    state.set("positionMs", snap.position_now() as f64)?;
    match snap.duration_ms {
        Some(duration) => state.set("durationMs", duration as f64)?,
        None => state.set("durationMs", JSValue::null(ctx))?,
    };
    state.set("bufferedMs", snap.buffered_ms as f64)?;
    match snap.index {
        Some(index) => state.set("index", index as f64)?,
        None => state.set("index", JSValue::null(ctx))?,
    };
    match core.item(snap.queue_req, snap.index) {
        Some(item) => state.set("item", item)?,
        None => state.set("item", JSValue::null(ctx))?,
    };
    let queue = rong::JSArray::new(ctx)?;
    for item in core.queue(snap.queue_req) {
        queue.push(item)?;
    }
    state.set("queue", queue)?;
    state.set("volume", snap.volume)?;
    state.set("muted", snap.muted)?;
    state.set("playbackRate", snap.rate)?;
    state.set("repeat", snap.repeat.as_str())?;
    state.set("output", snap.output.as_str())?;
    match &snap.error {
        Some(error) => state.set("error", error_object(ctx, error, snap.index)?)?,
        None => state.set("error", JSValue::null(ctx))?,
    };
    Ok(state)
}

fn read_bool(options: &JSObject, key: &str) -> Result<Option<bool>, AudioError> {
    match options.get::<_, JSValue>(key) {
        Ok(value) if value.is_undefined() || value.is_null() => Ok(None),
        Ok(value) if value.is_boolean() => Ok(value.to_rust::<bool>().ok()),
        Ok(_) => Err(invalid_options(format!("{key} must be a boolean"))),
        Err(_) => Ok(None),
    }
}

fn read_number(options: &JSObject, key: &str) -> Result<Option<f64>, AudioError> {
    match options.get::<_, JSValue>(key) {
        Ok(value) if value.is_undefined() || value.is_null() => Ok(None),
        Ok(value) if value.is_number() => value
            .to_rust::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .map(Some)
            .ok_or_else(|| invalid_options(format!("{key} must be a finite number"))),
        Ok(_) => Err(invalid_options(format!("{key} must be a number"))),
        Err(_) => Ok(None),
    }
}

pub(super) fn parse_focus(value: Option<String>, default: Focus) -> Result<Focus, AudioError> {
    match value.as_deref() {
        None => Ok(default),
        Some("exclusive") => Ok(Focus::Exclusive),
        Some("duck") => Ok(Focus::Duck),
        Some("mix") => Ok(Focus::Mix),
        Some(other) => Err(invalid_options(format!(
            "focus must be 'exclusive', 'duck', or 'mix', got '{other}'"
        ))),
    }
}

fn parse_output(value: &str) -> Result<OutputRequest, AudioError> {
    match value {
        "auto" => Ok(OutputRequest::Auto),
        "speaker" => Ok(OutputRequest::Speaker),
        "earpiece" => Ok(OutputRequest::Earpiece),
        other => Err(invalid_options(format!(
            "output must be 'auto', 'speaker', or 'earpiece', got '{other}'"
        ))),
    }
}

fn parse_repeat(value: &str) -> Result<Repeat, AudioError> {
    match value {
        "off" => Ok(Repeat::Off),
        "one" => Ok(Repeat::One),
        "all" => Ok(Repeat::All),
        other => Err(invalid_options(format!(
            "repeat must be 'off', 'one', or 'all', got '{other}'"
        ))),
    }
}

fn check_volume(volume: f64) -> Result<f64, AudioError> {
    if (0.0..=1.0).contains(&volume) {
        Ok(volume)
    } else {
        Err(invalid_options("volume must be between 0 and 1"))
    }
}

fn check_rate(rate: f64) -> Result<f64, AudioError> {
    if (0.5..=2.0).contains(&rate) {
        Ok(rate)
    } else {
        Err(invalid_options("playbackRate must be between 0.5 and 2"))
    }
}

fn parse_options(
    options: Option<&JSObject>,
) -> Result<(PlayerOptions, Option<JSObject>), AudioError> {
    let mut parsed = PlayerOptions::default();
    let Some(options) = options else {
        return Ok((parsed, None));
    };
    parsed.focus = parse_focus(optional_string(options, "focus")?, Focus::Exclusive)?;
    parsed.obey_silent_switch =
        read_bool(options, "obeySilentSwitch")?.unwrap_or(parsed.focus == Focus::Mix);
    if let Some(output) = optional_string(options, "output")? {
        parsed.output = parse_output(&output)?;
    }
    if parsed.output == OutputRequest::Earpiece && parsed.focus == Focus::Mix {
        return Err(invalid_options("a mix player cannot use the earpiece"));
    }
    parsed.proximity = read_bool(options, "proximity")?.unwrap_or(false);
    parsed.resume_after_interruption =
        read_bool(options, "resumeAfterInterruption")?.unwrap_or(false);
    if let Some(volume) = read_number(options, "volume")? {
        parsed.volume = check_volume(volume)?;
    }
    if let Some(rate) = read_number(options, "playbackRate")? {
        parsed.rate = check_rate(rate)?;
    }
    if let Some(repeat) = optional_string(options, "repeat")? {
        parsed.repeat = parse_repeat(&repeat)?;
    }
    if let Some(interval) = read_number(options, "timeUpdateIntervalMs")? {
        if interval < 0.0 {
            return Err(invalid_options("timeUpdateIntervalMs must be >= 0"));
        }
        parsed.time_update_interval_ms = interval as u32;
    }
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

pub(super) fn create_player(ctx: JSContext, options: Optional<JSObject>) -> JSResult<JSObject> {
    let service = AudioContextService::get(&ctx)?;
    let (options, signal) = parse_options(options.0.as_ref()).map_err(|e| audio_js_error(&e))?;
    crate::task_object::validate_abort_signal(signal.as_ref())?;
    let handle = service.runtime.create_player(service.owner, options);
    let core = Rc::new(PlayerCore {
        runtime: service.runtime,
        app: service.app.clone(),
        id: handle.id,
        shared: handle.shared,
        queues: RefCell::new(vec![(0, Vec::new())]),
        dispatched_queue: Cell::new(0),
        listeners: RefCell::new(HashMap::new()),
        pending: RefCell::new(HashMap::new()),
        next_req: Cell::new(1),
        load_gen: Cell::new(0),
        abort_binding: RefCell::new(None),
        disposed: Cell::new(false),
        released: Cell::new(false),
    });
    super::track(&ctx, &(core.clone() as Rc<dyn super::OwnedAudio>));

    let player = JSObject::new(&ctx);
    install_members(&ctx, &player, &core)?;

    let mut events = handle.events;
    let pump_core = core.clone();
    let pump_ctx = ctx.clone();
    // The context's task registry owns the pump, referenced or not: it runs
    // until the coordinator drops the player, or is aborted at context shutdown.
    Promise::from_future(&ctx, None, async move {
        while let Some(event) = events.recv().await {
            if let Err(error) = dispatch(&pump_ctx, &pump_core, event) {
                log::warn!("lx.audio player event not delivered: {error}");
            }
        }
        // After the final `disposed` state: nothing is left to answer or fire.
        pump_core.release();
        Ok::<(), rong::RongJSError>(())
    })?;

    let abort_core = core.clone();
    let binding = bind_abort(&ctx, signal, move || abort_core.dispose())?;
    *core.abort_binding.borrow_mut() = binding;
    Ok(player)
}

fn dispatch(ctx: &JSContext, core: &PlayerCore, event: PlayerEvent) -> JSResult<()> {
    match event {
        PlayerEvent::State(snap) => {
            core.dispatched(snap.queue_req);
            let state = state_object(ctx, core, &snap)?;
            core.emit("state", state.into_js_value());
        }
        PlayerEvent::Item { index, reason } => {
            let payload = JSObject::new(ctx);
            payload.set("index", index as f64)?;
            match core.item(core.dispatched_queue.get(), Some(index)) {
                Some(item) => payload.set("item", item)?,
                None => payload.set("item", JSValue::null(ctx))?,
            };
            payload.set("reason", reason.as_str())?;
            core.emit("item", payload.into_js_value());
        }
        PlayerEvent::Error { error, index } => {
            let payload = error_object(ctx, &error, index)?;
            core.emit("error", payload.into_js_value());
        }
        PlayerEvent::Interruption(interruption) => {
            let payload = interruption_object(ctx, &interruption)?;
            core.emit("interruption", payload.into_js_value());
        }
        PlayerEvent::Reply { req, result } => {
            if let Some(tx) = core.pending.borrow_mut().remove(&req) {
                let _ = tx.send(result);
            }
        }
    }
    Ok(())
}

fn unit_promise(
    ctx: &JSContext,
    rx: oneshot::Receiver<Result<Reply, AudioError>>,
) -> JSResult<Promise> {
    Promise::from_future(ctx, None, async move {
        match rx.await {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(error)) => Err(audio_js_error(&error)),
            Err(_) => Err(audio_js_error(&AudioError::disposed())),
        }
    })
}

fn rejected(ctx: &JSContext, error: AudioError) -> JSResult<Promise> {
    Promise::from_future(
        ctx,
        None,
        async move { Err::<(), _>(audio_js_error(&error)) },
    )
}

/// `QueueItem` → (`item` kept verbatim for echoes, resolved entry, is_remote).
fn queue_item(
    app: &LxApp,
    value: JSValue,
    is_item: bool,
    checked: &mut HashSet<String>,
) -> Result<(JSValue, QueueEntry, bool), AudioError> {
    if !is_item {
        let (entry, is_remote) = resolve_player_source(app, &value, 0, checked)?;
        let ctx = value.context();
        let item = JSObject::new(&ctx);
        item.set("source", value)
            .map_err(|_| invalid_options("source could not be stored"))?;
        return Ok((item.into_js_value(), entry, is_remote));
    }
    let object = value
        .clone()
        .into_object()
        .ok_or_else(|| invalid_options("queue items must be objects with a source"))?;
    let source = object
        .get::<_, JSValue>("source")
        .map_err(|_| invalid_options("queue item needs a source"))?;
    for key in ["id", "title", "artist", "album", "artwork"] {
        optional_string(&object, key)?;
    }
    let start_ms = match read_number(&object, "startMs")? {
        Some(ms) if ms < 0.0 => return Err(invalid_options("startMs must be >= 0")),
        Some(ms) => ms as u64,
        None => 0,
    };
    let (entry, is_remote) = resolve_player_source(app, &source, start_ms, checked)?;
    Ok((value, entry, is_remote))
}

fn looks_like_item(value: &JSValue) -> bool {
    value
        .clone()
        .into_object()
        .is_some_and(|object| object.has_property("source").unwrap_or(false))
}

struct LoadRequest {
    kept: Vec<JSValue>,
    entries: Vec<QueueEntry>,
    remote_urls: Vec<String>,
    start_index: usize,
    autoplay: bool,
}

/// `load(source | item | items, { autoplay, startIndex })`: one source or
/// item is a queue of one.
fn read_load(
    app: &LxApp,
    target: JSValue,
    options: Option<&JSObject>,
) -> Result<LoadRequest, AudioError> {
    let (autoplay, start) = match options {
        Some(options) => (
            read_bool(options, "autoplay")?.unwrap_or(false),
            read_number(options, "startIndex")?,
        ),
        None => (false, None),
    };
    let values = match target.clone().into_object().filter(|o| o.is_array()) {
        Some(array) => {
            let length = array.get::<_, f64>("length").unwrap_or(0.0) as usize;
            if length == 0 {
                return Err(invalid_options("the queue cannot be empty"));
            }
            (0..length)
                .map(|index| {
                    array
                        .get::<_, JSValue>(index as u32)
                        .map_err(|_| invalid_options("queue item is missing"))
                        .map(|value| (value, true))
                })
                .collect::<Result<Vec<_>, _>>()?
        }
        None => {
            let is_item = looks_like_item(&target);
            vec![(target, is_item)]
        }
    };
    let start_index = match start {
        Some(start) if start < 0.0 || start.fract() != 0.0 || start as usize >= values.len() => {
            return Err(invalid_options("startIndex is outside the queue"));
        }
        Some(start) => start as usize,
        None => 0,
    };
    let mut kept = Vec::with_capacity(values.len());
    let mut entries = Vec::with_capacity(values.len());
    let mut remote_urls = Vec::new();
    let mut checked = HashSet::new();
    for (value, is_item) in values {
        let (item, entry, is_remote) = queue_item(app, value, is_item, &mut checked)?;
        if is_remote {
            remote_urls.push(entry.uri.clone());
        }
        kept.push(item);
        entries.push(entry);
    }
    Ok(LoadRequest {
        kept,
        entries,
        remote_urls,
        start_index,
        autoplay,
    })
}

macro_rules! method {
    ($ctx:expr, $object:expr, $name:expr, $f:expr) => {
        $object.set($name, JSFunc::new($ctx, $f)?.name($name)?)?
    };
}
pub(super) use method;

fn install_members(ctx: &JSContext, player: &JSObject, core: &Rc<PlayerCore>) -> JSResult<()> {
    let state_live = JSObject::new(ctx);
    let c = core.clone();
    method!(
        ctx,
        state_live,
        "get",
        move |ctx: JSContext| -> JSResult<JSObject> { state_object(&ctx, &c, &c.snapshot()) }
    );
    let c = core.clone();
    method!(ctx, state_live, "watch", move |ctx: JSContext,
                                            listener: JSValue,
                                            options: Optional<
        JSValue,
    >|
          -> JSResult<JSFunc> {
        let callback = crate::callback::reported(
            &ctx,
            "lx.audio.createPlayer().state.watch",
            parse_listener(listener)?,
        )?;
        let scope = ctx.clone();
        let c = c.clone();
        lxapp::lx::subscribe(&scope, options.0, move || {
            let (slot, off) = c.add_listener(&ctx, "state", callback.clone())?;
            let first = state_object(&ctx, &c, &c.snapshot())?;
            if let Err(error) = callback.call::<_, JSValue>(None, (first,)) {
                if let Some(entry) = c
                    .listeners
                    .borrow_mut()
                    .get_mut("state")
                    .and_then(|slots| slots.get_mut(slot))
                {
                    *entry = None;
                }
                return Err(error);
            }
            Ok(off)
        })
    });
    player.set("state", state_live)?;

    let c = core.clone();
    method!(ctx, player, "load", move |ctx: JSContext,
                                       target: JSValue,
                                       options: Optional<JSObject>|
          -> JSResult<Promise> {
        let request = match read_load(&c.app, target, options.0.as_ref()) {
            Ok(request) => request,
            Err(error) => return rejected(&ctx, error),
        };
        if c.disposed.get() {
            return rejected(&ctx, AudioError::disposed());
        }
        let generation = c.bump_load_gen();
        if request.remote_urls.is_empty() {
            let (req, rx) = c.send_req(PlayerCommand::SetQueue {
                items: request.entries,
                start_index: request.start_index,
                autoplay: request.autoplay,
            });
            // Echoed once the coordinator installs it and a snapshot says so.
            c.queues.borrow_mut().push((req, request.kept));
            return unit_promise(&ctx, rx);
        }
        let core = c.clone();
        let app = c.app.clone();
        let remote_urls = request.remote_urls;
        Promise::from_future(&ctx, None, async move {
            let verified =
                tokio::task::spawn_blocking(move || verify_remote_urls(&app, &remote_urls))
                    .await
                    .map_err(|error| {
                        audio_js_error(&AudioError::new(
                            lingxia_media::audio::AudioErrorCode::Network,
                            format!("network check cancelled: {error}"),
                        ))
                    })?;
            verified.map_err(|error| audio_js_error(&error))?;
            if core.disposed.get() {
                return Err(audio_js_error(&AudioError::disposed()));
            }
            if core.load_gen.get() != generation {
                return Err(audio_js_error(&AudioError::superseded(
                    "superseded by a new load",
                )));
            }
            let (req, rx) = core.send_req(PlayerCommand::SetQueue {
                items: request.entries,
                start_index: request.start_index,
                autoplay: request.autoplay,
            });
            core.queues.borrow_mut().push((req, request.kept));
            match rx.await {
                Ok(Ok(_)) => Ok(()),
                Ok(Err(error)) => Err(audio_js_error(&error)),
                Err(_) => Err(audio_js_error(&AudioError::disposed())),
            }
        })
    });

    for (name, command) in [
        ("play", PlayerCommand::Play),
        ("pause", PlayerCommand::Pause),
        ("stop", PlayerCommand::Stop),
        ("next", PlayerCommand::Next),
        ("previous", PlayerCommand::Previous),
    ] {
        let c = core.clone();
        method!(
            ctx,
            player,
            name,
            move |ctx: JSContext| -> JSResult<Promise> {
                if matches!(command, PlayerCommand::Stop) {
                    c.bump_load_gen();
                }
                unit_promise(&ctx, c.send(command.clone()))
            }
        );
    }

    let c = core.clone();
    method!(ctx, player, "seek", move |ctx: JSContext,
                                       position: JSValue|
          -> JSResult<Promise> {
        let position = position
            .to_rust::<f64>()
            .ok()
            .filter(|p| p.is_finite() && *p >= 0.0);
        match position {
            Some(position) => unit_promise(&ctx, c.send(PlayerCommand::Seek(position as u64))),
            None => rejected(&ctx, invalid_options("seek takes a position in ms >= 0")),
        }
    });

    let c = core.clone();
    method!(ctx, player, "skipTo", move |ctx: JSContext,
                                         index: JSValue|
          -> JSResult<Promise> {
        let index = index
            .to_rust::<f64>()
            .ok()
            .filter(|i| i.is_finite() && *i >= 0.0 && i.fract() == 0.0);
        match index {
            Some(index) => unit_promise(&ctx, c.send(PlayerCommand::SkipTo(index as usize))),
            None => rejected(&ctx, invalid_options("skipTo takes a queue index")),
        }
    });

    let c = core.clone();
    method!(
        ctx,
        player,
        "setVolume",
        move |volume: JSValue| -> JSResult<()> {
            let volume = volume
                .to_rust::<f64>()
                .ok()
                .ok_or_else(|| invalid_options("volume must be a number"))
                .and_then(check_volume)
                .map_err(|e| audio_js_error(&e))?;
            c.apply(|snap| snap.volume = volume)
        }
    );

    let c = core.clone();
    method!(
        ctx,
        player,
        "setMuted",
        move |muted: JSValue| -> JSResult<()> {
            let muted = muted
                .is_boolean()
                .then(|| muted.to_rust::<bool>().ok())
                .flatten()
                .ok_or_else(|| audio_js_error(&invalid_options("muted must be a boolean")))?;
            c.apply(|snap| snap.muted = muted)
        }
    );

    let c = core.clone();
    method!(
        ctx,
        player,
        "setPlaybackRate",
        move |rate: JSValue| -> JSResult<()> {
            let rate = rate
                .to_rust::<f64>()
                .ok()
                .ok_or_else(|| invalid_options("playbackRate must be a number"))
                .and_then(check_rate)
                .map_err(|e| audio_js_error(&e))?;
            c.apply(|snap| set_rate(snap, rate))
        }
    );

    let c = core.clone();
    method!(
        ctx,
        player,
        "setRepeat",
        move |repeat: JSValue| -> JSResult<()> {
            let repeat = repeat
                .to_rust::<String>()
                .ok()
                .ok_or_else(|| invalid_options("repeat must be a string"))
                .and_then(|r| parse_repeat(&r))
                .map_err(|e| audio_js_error(&e))?;
            c.apply(|snap| snap.repeat = repeat)
        }
    );

    let c = core.clone();
    method!(ctx, player, "setOutput", move |ctx: JSContext,
                                            output: JSValue|
          -> JSResult<Promise> {
        let output = output
            .to_rust::<String>()
            .ok()
            .ok_or_else(|| invalid_options("output must be a string"))
            .and_then(|o| parse_output(&o));
        match output {
            Ok(output) => unit_promise(&ctx, c.send(PlayerCommand::SetOutput(output))),
            Err(error) => rejected(&ctx, error),
        }
    });

    for (name, event, api) in [
        (
            "onItemChange",
            "item",
            "lx.audio.createPlayer().onItemChange",
        ),
        ("onError", "error", "lx.audio.createPlayer().onError"),
        (
            "onInterruption",
            "interruption",
            "lx.audio.createPlayer().onInterruption",
        ),
    ] {
        let c = core.clone();
        method!(ctx, player, name, move |ctx: JSContext,
                                         listener: JSValue,
                                         options: Optional<JSValue>|
              -> JSResult<JSFunc> {
            let callback = parse_listener(listener)?;
            let scope = ctx.clone();
            let c = c.clone();
            lxapp::lx::subscribe(&scope, options.0, move || {
                let callback = crate::callback::reported(&ctx, api, callback)?;
                let (_, off) = c.add_listener(&ctx, event, callback)?;
                Ok(off)
            })
        });
    }

    let c = core.clone();
    method!(
        ctx,
        player,
        "dispose",
        move |ctx: JSContext| -> JSResult<()> {
            if !c.disposed.get() {
                let snap = {
                    let mut guard = c.shared.lock().unwrap_or_else(|e| e.into_inner());
                    guard.status = lingxia_media::audio::PlayerStatus::Disposed;
                    guard.buffering = false;
                    guard.seeking = false;
                    guard.clone()
                };
                let state = state_object(&ctx, &c, &snap)?;
                c.emit("state", state.into_js_value());
                c.dispose();
                c.listeners.borrow_mut().remove("state");
            }
            Ok(())
        }
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::set_rate;
    use lingxia_media::audio::{PlayerOptions, PlayerSnapshot, PlayerStatus, Route};
    use std::time::{Duration, Instant};

    #[test]
    fn a_rate_change_keeps_the_position_continuous() {
        let mut snap = PlayerSnapshot::new(&PlayerOptions::default(), Route::default());
        snap.status = PlayerStatus::Playing;
        snap.position_ms = 1_000;
        snap.position_at = Instant::now() - Duration::from_secs(2);
        let before = snap.position_now();
        set_rate(&mut snap, 2.0);
        let after = snap.position_now();
        assert!(before >= 3_000, "{before}");
        assert!(
            after >= before && after < before + 100,
            "{before} -> {after}"
        );
    }
}
