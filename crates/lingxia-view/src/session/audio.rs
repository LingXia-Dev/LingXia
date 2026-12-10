//! A page's `AudioContext`s on the View worker: the host functions the runtime's Web Audio calls,
//! the graph mirror that answers `AudioParam.value`, and each context's state as the page's and
//! the lxapp's visibility and the host's interruptions decide it.
use crate::audio::param::{Event, Kind as Ev, Param};
use crate::audio::render::{self, BufferData, Kind, Node, Note, Play, QUANTUM, Samples};
use crate::audio::{Command, HostNote, PannerProps, ParamOp, Shared, engine};
use crate::engine::{JSArrayBuffer, JSContext, JSFunc, JSTypedArray, JSValue};
use rong::IntoJSValue as _;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Decoded PCM a page holds at once.
pub(crate) const DECODED_BYTES: usize = 128 << 20;
/// The largest file `decodeAudioData` takes, as `fetch` delivers.
const FILE_BYTES: usize = 64 << 20;
/// Node handles a context may hold at once.
const MAX_NODES: usize = 16384;
/// Within this many handles of [`MAX_NODES`], making one first asks the engine to collect, so
/// dropped handles release their slots.
const GC_MARGIN: usize = 1024;
/// Sources playing at once past which dev logs that the game outruns its mixer budget.
const CROWD: usize = 64;

static PAGES: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Suspended,
    Running,
    Interrupted,
    Closed,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            State::Suspended => "suspended",
            State::Running => "running",
            State::Interrupted => "interrupted",
            State::Closed => "closed",
        }
    }
}

/// A node as the worker sees it: the handle JS holds maps to a graph slot. Handles are never
/// reused, so an ended or released one stays inert even after its slot holds another node.
struct Mirror {
    params: Vec<Param>,
    slot: u32,
    source: bool,
    /// A compressor's reduction as the audio thread last left it.
    reduction: Option<Arc<std::sync::atomic::AtomicU32>>,
}

struct Context {
    shared: Arc<Shared>,
    /// Made inside a page call: follows the page; otherwise the lxapp.
    page_owned: bool,
    suspended: bool,
    closed: bool,
    /// The lxapp's visibility and the host's interruption, as last heard.
    app_visible: bool,
    interrupted: bool,
    state: State,
    /// Live handles.
    nodes: HashMap<u32, Mirror>,
    /// The handle each occupied slot belongs to, until the audio thread frees the slot.
    owners: HashMap<u32, u32>,
    listener: Vec<Param>,
    next: u32,
    next_slot: u32,
    /// Slots the audio thread emptied.
    free: Vec<u32>,
    capacity: usize,
    /// Handles of sources started and not yet ended.
    playing: std::collections::HashSet<u32>,
    crowded: bool,
    batch: Vec<Command>,
    first_sounds: u32,
}

impl Context {
    /// The graph slot `handle` addresses; the destination and listener are their own.
    fn slot(&self, handle: f64) -> Option<u32> {
        let handle = handle as u32;
        if handle <= render::LISTENER {
            return Some(handle);
        }
        self.nodes.get(&handle).map(|m| m.slot)
    }
}

struct Buffer {
    data: Arc<BufferData>,
}

type Decoded = (u32, Result<BufferData, String>);

#[derive(Default)]
pub(super) struct Audio {
    app: String,
    page: u64,
    visible: bool,
    contexts: HashMap<u32, Context>,
    buffers: HashMap<u32, Buffer>,
    next_context: u32,
    next_buffer: u32,
    next_job: u32,
    decoding: Arc<Mutex<Vec<Decoded>>>,
    /// Jobs still running, and the context each answers.
    jobs: HashMap<u32, u32>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
    second_warned: bool,
    /// State changes and endings the page has not heard yet.
    events: Vec<serde_json::Value>,
}

pub(super) type AudioState = Rc<RefCell<Audio>>;

impl Audio {
    pub(super) fn new() -> AudioState {
        let mut audio = Audio::default();
        audio.page = PAGES.fetch_add(1, Ordering::Relaxed);
        audio.visible = true;
        Rc::new(RefCell::new(audio))
    }

    fn bytes(&self) -> usize {
        self.buffers.values().map(|b| b.data.bytes()).sum()
    }

    /// Recomputes every context's state; the page hears those that changed.
    fn settle(&mut self) {
        let mut changed = false;
        for (id, context) in self.contexts.iter_mut() {
            let visible = if context.page_owned {
                self.visible
            } else {
                context.app_visible
            };
            let state = if context.closed {
                State::Closed
            } else if context.suspended {
                State::Suspended
            } else if context.interrupted || !visible {
                State::Interrupted
            } else {
                State::Running
            };
            if state != context.state {
                context.state = state;
                context.shared.set_running(state == State::Running);
                self.events
                    .push(serde_json::json!({ "context": id, "state": state.name() }));
                changed = true;
            }
        }
        if changed && !self.app.is_empty() {
            engine().report(&self.app);
        }
    }

    fn flush(&mut self) {
        for context in self.contexts.values_mut() {
            context.shared.send(&mut context.batch);
        }
    }

    fn close_all(&mut self) {
        for context in self.contexts.values_mut() {
            context.closed = true;
            context.shared.close();
        }
        self.contexts.clear();
        if !self.app.is_empty() {
            engine().page_visible(&self.app, self.page, false);
            engine().report(&self.app);
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.close_all();
    }
}

fn param_defaults(kind: u8, rate: f64) -> Vec<Param> {
    let any = |v: f32| Param::new(v, -3.4028235e38, 3.4028235e38);
    let nyquist = (rate / 2.0) as f32;
    match kind {
        KIND_GAIN => vec![any(1.0)],
        KIND_STEREO_PANNER => vec![Param::new(0.0, -1.0, 1.0)],
        KIND_PANNER => vec![any(0.0), any(0.0), any(0.0), any(1.0), any(0.0), any(0.0)],
        KIND_BIQUAD => vec![
            Param::new(350.0, 0.0, nyquist),
            Param::new(0.0, -153600.0, 153600.0),
            any(1.0),
            Param::new(0.0, -3.4028235e38, 1541.0),
        ],
        KIND_SOURCE => vec![any(1.0), any(0.0)],
        KIND_OSCILLATOR => vec![
            Param::new(440.0, -nyquist, nyquist),
            Param::new(0.0, -153600.0, 153600.0),
        ],
        KIND_COMPRESSOR => render::compressor_params().into(),
        _ => Vec::new(),
    }
}

const KIND_GAIN: u8 = 1;
const KIND_STEREO_PANNER: u8 = 2;
const KIND_PANNER: u8 = 3;
const KIND_BIQUAD: u8 = 4;
const KIND_SOURCE: u8 = 5;
const KIND_OSCILLATOR: u8 = 6;
const KIND_COMPRESSOR: u8 = 7;
/// The `__lingxiaAudioValue` index that reads a compressor's reduction.
const REDUCTION: f64 = 255.0;

fn render_node(kind: u8, rate: f64) -> Option<Box<Node>> {
    Some(Node::new(match kind {
        KIND_GAIN => Kind::Gain(Param::new(1.0, -3.4028235e38, 3.4028235e38)),
        KIND_STEREO_PANNER => Kind::StereoPanner(Param::new(0.0, -1.0, 1.0)),
        KIND_PANNER => Kind::Panner(Box::default()),
        KIND_BIQUAD => Kind::Biquad(Box::new(render::Biquad::new(rate))),
        KIND_SOURCE => Kind::Source(Box::default()),
        KIND_OSCILLATOR => Kind::Oscillator(Box::new(render::Oscillator::new(rate))),
        KIND_COMPRESSOR => Kind::Compressor(Box::default()),
        _ => return None,
    }))
}

/// The bytes of a `Uint8Array` view, at most `limit`.
fn bytes_of(value: JSValue, limit: usize) -> Result<Vec<u8>, String> {
    let view = value
        .into_object()
        .and_then(JSTypedArray::<u8>::from_object)
        .ok_or("bytes cross as a Uint8Array")?;
    if view.len() > limit {
        return Err(format!("more than {} MiB", limit >> 20));
    }
    Ok(view
        .byte_view()
        .ok_or("the bytes' buffer is gone")?
        .to_vec())
}

fn f32_bytes(value: JSValue) -> Result<Vec<f32>, String> {
    let bytes = bytes_of(value, 512 << 20)?;
    Ok(bytes
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect())
}

impl super::ViewSession {
    /// The lxapp this page's audio belongs to, for focus and the lxapp's visibility.
    pub(crate) fn set_audio_app(&mut self, app: Option<&str>) {
        let mut audio = self.audio.borrow_mut();
        audio.app = app.unwrap_or("").to_owned();
        if !audio.app.is_empty() {
            engine().page_visible(&audio.app, audio.page, audio.visible);
        }
    }

    /// How the audio pump reaches this page's View worker.
    pub fn set_audio_wake(&self, wake: Arc<dyn Fn() + Send + Sync>) {
        let mut audio = self.audio.borrow_mut();
        for context in audio.contexts.values() {
            context.shared.set_wake(Some(wake.clone()));
        }
        audio.wake = Some(wake);
    }

    pub fn has_audio_wake(&self) -> bool {
        self.audio.borrow().wake.is_some()
    }

    /// Sends what the page's JS changed this job to the audio thread, all at once.
    pub fn flush_audio(&self) {
        self.audio.borrow_mut().flush();
    }

    /// The page showed or hid: page contexts follow it; a `playback` session asks for focus again.
    pub fn audio_visible(&mut self, visible: bool) -> Result<(), String> {
        let app = {
            let mut audio = self.audio.borrow_mut();
            if audio.visible == visible {
                return Ok(());
            }
            audio.visible = visible;
            if !audio.app.is_empty() {
                engine().page_visible(&audio.app, audio.page, visible);
            }
            if visible
                && !audio.app.is_empty()
                && engine().app_interrupted(&audio.app)
                && engine().exclusive(&audio.app)
            {
                // A permanent loss ends when the user comes back to the page.
                crate::audio::interrupt(&format!("view:{}", audio.app), false);
                for context in audio.contexts.values_mut() {
                    context.interrupted = false;
                }
            }
            audio.settle();
            if crate::engine::dev_globals() && !audio.contexts.is_empty() {
                let states: Vec<&str> = audio.contexts.values().map(|c| c.state.name()).collect();
                log::info!(target: "lingxia_view", "VIEW_AUDIO: page {}: contexts {}", if visible { "shown" } else { "hidden" }, states.join(", "));
            }
            audio.app.clone()
        };
        if visible && !app.is_empty() {
            engine().report_with(&app, true);
        }
        self.dispatch_audio()
    }

    /// Delivers endings, decodes, interruptions and state changes waiting for the page.
    pub fn dispatch_audio(&mut self) -> Result<(), String> {
        let events = {
            let mut audio = self.audio.borrow_mut();
            let decoded =
                std::mem::take(&mut *audio.decoding.lock().unwrap_or_else(|p| p.into_inner()));
            for (job, result) in decoded {
                let Some(context) = audio.jobs.remove(&job) else {
                    continue;
                };
                let _ = context;
                let event = match result {
                    Ok(data) if audio.bytes() + data.bytes() > DECODED_BYTES => serde_json::json!({
                        "decoded": job,
                        "error": format!("QuotaExceededError: the page's decoded audio would pass {} MiB; long or cross-page music plays through lx.audio in Logic", DECODED_BYTES >> 20),
                    }),
                    Ok(data) => {
                        audio.next_buffer += 1;
                        let id = audio.next_buffer;
                        let event = serde_json::json!({ "decoded": job, "buffer": id, "channels": data.channels, "length": data.length, "sampleRate": data.rate });
                        audio.buffers.insert(
                            id,
                            Buffer {
                                data: Arc::new(data),
                            },
                        );
                        event
                    }
                    Err(error) => {
                        serde_json::json!({ "decoded": job, "error": format!("EncodingError: {error}") })
                    }
                };
                audio.events.push(event);
            }
            let ids: Vec<u32> = audio.contexts.keys().copied().collect();
            for id in ids {
                let (notes, host) = audio.contexts[&id].shared.take();
                let context = audio.contexts.get_mut(&id).expect("listed");
                for note in host {
                    match note {
                        HostNote::Interrupted(on) => context.interrupted = on,
                        HostNote::AppVisible(on) => context.app_visible = on,
                    }
                }
                let mut ended = Vec::new();
                let mut freed = Vec::new();
                for note in notes {
                    match note {
                        Note::Ended(slot) => {
                            let Some(&handle) = context.owners.get(&slot) else {
                                continue;
                            };
                            context.playing.remove(&handle);
                            // Inert from here: the page hears the end, the slot is freed natively.
                            if context.nodes.remove(&handle).is_some() {
                                ended.push(handle);
                            }
                        }
                        Note::Freed(slot) => {
                            if let Some(handle) = context.owners.remove(&slot) {
                                context.nodes.remove(&handle);
                                context.playing.remove(&handle);
                            }
                            freed.push(slot);
                        }
                        Note::FirstSound(slot, micros) => {
                            let node = context.owners.get(&slot).copied().unwrap_or(slot);
                            if context.first_sounds < 32 {
                                context.first_sounds += 1;
                                log::info!(target: "lingxia_view", "VIEW_AUDIO: source {node} rendered {:.1} ms after start(), heard {:.1} ms later", micros as f64 / 1000.0, engine().output_latency() * 1000.0);
                            }
                        }
                    }
                }
                if context.playing.len() <= CROWD / 2 {
                    context.crowded = false;
                }
                // Handles are never reused, so a freed slot takes a new node at once.
                context.free.extend(freed);
                if !ended.is_empty() {
                    audio
                        .events
                        .push(serde_json::json!({ "context": id, "ended": ended }));
                }
            }
            audio.settle();
            std::mem::take(&mut audio.events)
        };
        if events.is_empty() {
            return Ok(());
        }
        let json = serde_json::Value::Array(events).to_string();
        self.eval(&format!(
            "typeof __lingxiaAudioEvents === 'function' && __lingxiaAudioEvents({json})"
        ))
    }

    /// For `lxdev page frame`: each context's owner, state and time.
    pub(crate) fn audio_stats(&self) -> Option<serde_json::Value> {
        let audio = self.audio.borrow();
        if audio.contexts.is_empty() {
            return None;
        }
        let contexts: Vec<_> = audio
            .contexts
            .values()
            .map(|c| {
                serde_json::json!({
                    "owner": if c.page_owned { "page" } else { "lxapp" },
                    "state": c.state.name(),
                    "currentTime": c.shared.time(),
                    "sampleRate": c.shared.rate,
                    "nodes": c.nodes.len(),
                    "slots": c.next_slot as usize - c.free.len() - 2,
                    "playing": c.playing.len(),
                })
            })
            .collect();
        Some(
            serde_json::json!({ "contexts": contexts, "decodedBytes": audio.bytes(), "outputLatency": engine().output_latency(), "silent": engine().silent }),
        )
    }
}

/// Installs the `__lingxiaAudio*` functions the runtime's Web Audio calls.
pub(super) fn install(context: &JSContext, audio: &AudioState) -> Result<(), String> {
    let global = context.global();
    let set = |name: &str, function: Result<JSFunc, rong::RongJSError>| {
        global
            .set(name, function.map_err(|e| e.to_string())?)
            .map(|_| ())
            .map_err(|e| e.to_string())
    };
    let with = |audio: &AudioState| Rc::clone(audio);

    let state = with(audio);
    set(
        "__lingxiaAudioOpen",
        JSFunc::new(context, move |latency: f64, page_owned: f64| -> String {
            let _ = latency;
            let page_owned = page_owned != 0.0;
            let mut audio = state.borrow_mut();
            let engine = engine();
            let app = audio.app.clone();
            let shared = engine.create(&app, 256);
            if let Some(wake) = &audio.wake {
                shared.set_wake(Some(wake.clone()));
            }
            audio.next_context += 1;
            let id = audio.next_context;
            let live_page = audio
                .contexts
                .values()
                .filter(|c| c.page_owned && !c.closed)
                .count();
            if page_owned && live_page >= 1 && !audio.second_warned {
                audio.second_warned = true;
                log::warn!(target: "lingxia_view", "VIEW_AUDIO: this page opened a second AudioContext while one is live; a `useRef(new X())` builds a new X (and its AudioContext) on every render. Make it once, in a handler or effect, and keep it in the ref");
            }
            let app_visible = app.is_empty() || engine.app_visible(&app);
            audio.contexts.insert(
                id,
                Context {
                    shared,
                    page_owned,
                    suspended: false,
                    closed: false,
                    app_visible,
                    interrupted: !app.is_empty() && engine.app_interrupted(&app),
                    state: State::Suspended,
                    nodes: HashMap::new(),
                    owners: HashMap::new(),
                    listener: render::listener_params().to_vec(),
                    next: render::LISTENER + 1,
                    next_slot: render::LISTENER + 1,
                    free: Vec::new(),
                    capacity: 256,
                    playing: Default::default(),
                    crowded: false,
                    batch: Vec::new(),
                    first_sounds: 0,
                },
            );
            audio.settle();
            // The constructor reports the state itself; no event for it.
            audio
                .events
                .retain(|e| e.get("context").and_then(|v| v.as_u64()) != Some(id as u64));
            let context = &audio.contexts[&id];
            serde_json::json!({
                "id": id,
                "sampleRate": context.shared.rate,
                "baseLatency": render::QUANTUM as f64 / context.shared.rate,
                "outputLatency": engine.output_latency(),
                "state": context.state.name(),
            })
            .to_string()
        }),
    )?;

    let state = with(audio);
    set(
        "__lingxiaAudioNode",
        JSFunc::new(context, move |js: JSContext, ctx: f64, kind: f64| -> f64 {
            let near = state
                .borrow()
                .contexts
                .get(&(ctx as u32))
                .is_some_and(|c| c.nodes.len() >= MAX_NODES - GC_MARGIN);
            if near {
                // Handles the page dropped give their slots back once collected.
                js.runtime().run_gc();
            }
            let mut audio = state.borrow_mut();
            let Some(context) = audio.contexts.get_mut(&(ctx as u32)) else {
                return 0.0;
            };
            let rate = context.shared.rate;
            if context.nodes.len() >= MAX_NODES {
                return 0.0;
            }
            let Some(node) = render_node(kind as u8, rate) else {
                return 0.0;
            };
            let slot = context.free.pop().unwrap_or_else(|| {
                let slot = context.next_slot;
                context.next_slot += 1;
                if slot as usize >= context.capacity {
                    context.capacity *= 2;
                    context.batch.push(Command::Grow(
                        (0..context.capacity).map(|_| None).collect(),
                        Vec::with_capacity(context.capacity * render::NOTES_PER_SLOT),
                    ));
                }
                slot
            });
            let id = context.next;
            context.next += 1;
            let reduction = match &node.kind {
                Kind::Compressor(c) => Some(c.reduction.clone()),
                _ => None,
            };
            context.nodes.insert(
                id,
                Mirror {
                    params: param_defaults(kind as u8, rate),
                    slot,
                    source: matches!(kind as u8, KIND_SOURCE | KIND_OSCILLATOR),
                    reduction,
                },
            );
            context.owners.insert(slot, id);
            context.batch.push(Command::Insert(slot, node));
            f64::from(id)
        }),
    )?;

    let state = with(audio);
    set(
        "__lingxiaAudioConnect",
        // `param`: the destination param's index, or -1 for the node itself.
        JSFunc::new(context, move |ctx: f64, from: f64, to: f64, param: f64| {
            if let Some(context) = state.borrow_mut().contexts.get_mut(&(ctx as u32))
                && let (Some(from), Some(to)) = (context.slot(from), context.slot(to))
            {
                context.batch.push(if param >= 0.0 {
                    Command::ConnectParam(from, to, param as u8, Box::new([0.0; QUANTUM]))
                } else {
                    Command::Connect(from, to)
                });
            }
        }),
    )?;

    let state = with(audio);
    set(
        "__lingxiaAudioDisconnect",
        JSFunc::new(context, move |ctx: f64, from: f64, to: f64, param: f64| {
            if let Some(context) = state.borrow_mut().contexts.get_mut(&(ctx as u32))
                && let Some(from) = context.slot(from)
            {
                if param >= 0.0 {
                    if let Some(to) = context.slot(to) {
                        context.batch.push(Command::DisconnectParam(from, to, param as u8));
                    }
                    return;
                }
                let to = if to >= 0.0 {
                    match context.slot(to) {
                        Some(to) => Some(to),
                        None => return,
                    }
                } else {
                    None
                };
                context.batch.push(Command::Disconnect(from, to));
            }
        }),
    )?;

    // `op`: 0 set, 1 linear, 2 exponential, 3 target (`extra` = time constant), 5 cancel,
    // 6 cancel and hold, 7 the `value` setter. Returns "" or the error the call throws.
    let state = with(audio);
    set(
        "__lingxiaAudioParam",
        JSFunc::new(
            context,
            move |ctx: f64,
                  node: f64,
                  index: f64,
                  op: f64,
                  time: f64,
                  value: f64,
                  extra: f64|
                  -> String {
                let mut audio = state.borrow_mut();
                let Some(context) = audio.contexts.get_mut(&(ctx as u32)) else {
                    return String::new();
                };
                let (node, index) = (node as u32, index as u8);
                let Some(slot) = context.slot(f64::from(node)) else {
                    return String::new();
                };
                let now = context.shared.time();
                let param = if node == render::LISTENER {
                    context.listener.get_mut(index as usize)
                } else {
                    context
                        .nodes
                        .get_mut(&node)
                        .and_then(|n| n.params.get_mut(index as usize))
                };
                let Some(param) = param else {
                    return String::new();
                };
                let event = |kind: Ev, time: f64| Event {
                    kind,
                    time,
                    value: value as f32,
                };
                let op = match op as u8 {
                    0 => ParamOp::Event(event(Ev::Set, time)),
                    1 => ParamOp::Event(event(Ev::Linear, time)),
                    2 => ParamOp::Event(event(Ev::Exponential, time)),
                    3 => ParamOp::Event(event(Ev::Target(extra), time)),
                    5 => ParamOp::Cancel(time),
                    6 => ParamOp::Hold(time),
                    7 => {
                        param.set_intrinsic(value as f32);
                        ParamOp::Event(event(Ev::Set, now))
                    }
                    _ => return String::new(),
                };
                if let ParamOp::Event(e) = &op
                    && param.overlaps_curve(e.time, None)
                {
                    return "NotSupportedError: the event falls inside a setValueCurveAtTime curve"
                        .into();
                }
                match &op {
                    ParamOp::Event(e) => param.insert(e.clone()),
                    ParamOp::Cancel(t) => param.cancel(*t),
                    ParamOp::Hold(t) => param.cancel_and_hold(t.max(now)),
                }
                context.batch.push(Command::Param(slot, index, op));
                String::new()
            },
        ),
    )?;

    let state = with(audio);
    set(
        "__lingxiaAudioCurve",
        JSFunc::new(
            context,
            move |ctx: f64,
                  node: f64,
                  index: f64,
                  time: f64,
                  duration: f64,
                  values: JSValue|
                  -> String {
                let Ok(values) = f32_bytes(values) else {
                    return "TypeError: setValueCurveAtTime takes a Float32Array or an array of numbers".into();
                };
                let mut audio = state.borrow_mut();
                let Some(context) = audio.contexts.get_mut(&(ctx as u32)) else {
                    return String::new();
                };
                let (node, index) = (node as u32, index as u8);
                let Some(slot) = context.slot(f64::from(node)) else {
                    return String::new();
                };
                let param = if node == render::LISTENER {
                    context.listener.get_mut(index as usize)
                } else {
                    context
                        .nodes
                        .get_mut(&node)
                        .and_then(|n| n.params.get_mut(index as usize))
                };
                let Some(param) = param else {
                    return String::new();
                };
                if param.overlaps_curve(time, Some(duration)) {
                    return "NotSupportedError: setValueCurveAtTime overlaps another automation event".into();
                }
                let event = Event {
                    kind: Ev::Curve(values.into(), duration),
                    time,
                    value: 0.0,
                };
                param.insert(event.clone());
                context
                    .batch
                    .push(Command::Param(slot, index, ParamOp::Event(event)));
                String::new()
            },
        ),
    )?;

    let state = with(audio);
    set(
        "__lingxiaAudioValue",
        JSFunc::new(context, move |ctx: f64, node: f64, index: f64| -> f64 {
            let audio = state.borrow();
            let Some(context) = audio.contexts.get(&(ctx as u32)) else {
                return f64::NAN;
            };
            let now = context.shared.time();
            if index == REDUCTION {
                return context
                    .nodes
                    .get(&(node as u32))
                    .and_then(|n| n.reduction.as_ref())
                    .map_or(0.0, |r| {
                        f64::from(f32::from_bits(r.load(std::sync::atomic::Ordering::Relaxed)))
                    });
            }
            let param = if node as u32 == render::LISTENER {
                context.listener.get(index as usize)
            } else {
                context
                    .nodes
                    .get(&(node as u32))
                    .and_then(|n| n.params.get(index as usize))
            };
            param.map_or(f64::NAN, |p| f64::from(p.value_at(now)))
        }),
    )?;

    // `prop`: 1 buffer (`a` = buffer id, 0 for none), 2 loop (`a` on, `b` start, `c` end),
    // 3 oscillator type, 4 filter type.
    let state = with(audio);
    set(
        "__lingxiaAudioSet",
        JSFunc::new(
            context,
            move |ctx: f64, node: f64, prop: f64, a: f64, b: f64, c: f64| {
                let mut audio = state.borrow_mut();
                let buffer = (prop as u8 == 1 && a > 0.0)
                    .then(|| audio.buffers.get(&(a as u32)).map(|b| b.data.clone()))
                    .flatten();
                let Some(context) = audio.contexts.get_mut(&(ctx as u32)) else {
                    return;
                };
                let Some(node) = context.slot(node) else {
                    return;
                };
                let command = match prop as u8 {
                    1 => Command::Buffer(node, buffer),
                    2 => Command::Loop(node, a != 0.0, b, c),
                    3 => Command::Wave(
                        node,
                        match a as u8 {
                            1 => render::Wave::Square,
                            2 => render::Wave::Sawtooth,
                            3 => render::Wave::Triangle,
                            _ => render::Wave::Sine,
                        },
                    ),
                    4 => Command::Filter(
                        node,
                        match a as u8 {
                            1 => render::Filter::Highpass,
                            2 => render::Filter::Bandpass,
                            3 => render::Filter::Lowshelf,
                            4 => render::Filter::Highshelf,
                            5 => render::Filter::Peaking,
                            6 => render::Filter::Notch,
                            7 => render::Filter::Allpass,
                            _ => render::Filter::Lowpass,
                        },
                    ),
                    _ => return,
                };
                context.batch.push(command);
            },
        ),
    )?;

    let state = with(audio);
    // `props`: `[distanceModel (0 linear, 1 inverse, 2 exponential), refDistance, maxDistance,
    // rolloffFactor, coneInnerAngle, coneOuterAngle, coneOuterGain]` as JSON.
    set(
        "__lingxiaAudioPanner",
        JSFunc::new(context, move |ctx: f64, node: f64, props: String| {
            let Ok(p) = serde_json::from_str::<[f64; 7]>(&props) else {
                return;
            };
            if let Some(context) = state.borrow_mut().contexts.get_mut(&(ctx as u32))
                && let Some(node) = context.slot(node)
            {
                let distance = match p[0] as u8 {
                    0 => render::Distance::Linear,
                    2 => render::Distance::Exponential,
                    _ => render::Distance::Inverse,
                };
                context.batch.push(Command::Panner(
                    node,
                    PannerProps {
                        distance,
                        ref_distance: p[1],
                        max_distance: p[2],
                        rolloff: p[3],
                        cone_inner: p[4],
                        cone_outer: p[5],
                        cone_outer_gain: p[6],
                    },
                ));
            }
        }),
    )?;

    let state = with(audio);
    set(
        "__lingxiaAudioStart",
        JSFunc::new(
            context,
            move |ctx: f64, node: f64, when: f64, offset: f64, duration: f64| {
                if let Some(context) = state.borrow_mut().contexts.get_mut(&(ctx as u32))
                    && let Some(slot) = context.slot(node)
                {
                    let handle = node as u32;
                    if context.nodes.get(&handle).is_some_and(|m| m.source)
                        && context.playing.insert(handle)
                        && context.playing.len() > CROWD
                        && !context.crowded
                    {
                        context.crowded = true;
                        log::warn!(target: "lingxia_view", "VIEW_AUDIO: {} sources play at once; past {CROWD} the mixer may fall behind on a phone. Reuse looping sources, or skip a sound when too many of the same play", context.playing.len());
                    }
                    let schedule = render::Schedule {
                        play: Play::Scheduled,
                        start: when.max(0.0),
                        offset: offset.max(0.0),
                        duration: (duration >= 0.0).then_some(duration),
                        stop: None,
                        issued: Some(Instant::now()),
                    };
                    context.batch.push(Command::Start(slot, schedule));
                }
            },
        ),
    )?;

    let state = with(audio);
    set(
        "__lingxiaAudioStop",
        JSFunc::new(context, move |ctx: f64, node: f64, when: f64| {
            if let Some(context) = state.borrow_mut().contexts.get_mut(&(ctx as u32))
                && let Some(slot) = context.slot(node)
            {
                context.batch.push(Command::Stop(slot, when.max(0.0)));
            }
        }),
    )?;

    let state = with(audio);
    set(
        "__lingxiaAudioRelease",
        JSFunc::new(context, move |ctx: f64, node: f64| {
            if let Some(context) = state.borrow_mut().contexts.get_mut(&(ctx as u32))
                && let Some(mirror) = context.nodes.remove(&(node as u32))
            {
                // The slot stays the handle's until the audio thread frees it.
                context.batch.push(Command::Release(mirror.slot));
            }
        }),
    )?;

    let state = with(audio);
    set(
        "__lingxiaAudioTime",
        JSFunc::new(context, move |ctx: f64| -> f64 {
            state
                .borrow()
                .contexts
                .get(&(ctx as u32))
                .map_or(0.0, |c| c.shared.time())
        }),
    )?;

    // `op`: 1 resume, 2 suspend, 3 close; answers the state it leaves.
    let state = with(audio);
    set(
        "__lingxiaAudioState",
        JSFunc::new(context, move |ctx: f64, op: f64| -> String {
            let mut audio = state.borrow_mut();
            let id = ctx as u32;
            let Some(context) = audio.contexts.get_mut(&id) else {
                return "closed".into();
            };
            match op as u8 {
                1 => context.suspended = false,
                2 => context.suspended = true,
                3 => {
                    context.closed = true;
                    context.shared.close();
                }
                _ => {}
            }
            audio.flush();
            audio.settle();
            audio.events.retain(|e| {
                e.get("context").and_then(|v| v.as_u64()) != Some(id as u64)
                    || e.get("state").is_none()
            });
            let name = audio.contexts.get(&id).map_or("closed", |c| c.state.name());
            if op as u8 == 3 {
                audio.contexts.remove(&id);
                if !audio.app.is_empty() {
                    let app = audio.app.clone();
                    engine().report(&app);
                }
            }
            name.into()
        }),
    )?;

    let state = with(audio);
    set(
        "__lingxiaAudioDecode",
        JSFunc::new(context, move |ctx: f64, bytes: JSValue| -> f64 {
            let mut audio = state.borrow_mut();
            let Some(rate) = audio.contexts.get(&(ctx as u32)).map(|c| c.shared.rate) else {
                return 0.0;
            };
            audio.next_job += 1;
            let job = audio.next_job;
            audio.jobs.insert(job, ctx as u32);
            let done = audio.decoding.clone();
            let wake = audio.wake.clone();
            let bytes = bytes_of(bytes, FILE_BYTES);
            std::thread::Builder::new()
                .name("lingxia-view-audio-decode".into())
                .spawn(move || {
                    let result = bytes.and_then(|bytes| crate::audio::decode::decode(bytes, rate));
                    done.lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .push((job, result));
                    if let Some(wake) = wake {
                        wake();
                    }
                })
                .map(|_| f64::from(job))
                .unwrap_or(0.0)
        }),
    )?;

    let state = with(audio);
    set(
        "__lingxiaAudioBuffer",
        JSFunc::new(
            context,
            move |channels: f64, length: f64, rate: f64| -> f64 {
                let (channels, length) = (channels as usize, length as usize);
                let mut audio = state.borrow_mut();
                if !(1..=2).contains(&channels)
                    || length == 0
                    || audio.bytes() + channels * length * 4 > DECODED_BYTES
                {
                    return 0.0;
                }
                audio.next_buffer += 1;
                let id = audio.next_buffer;
                let planes = (0..channels)
                    .map(|_| vec![0.0f32; length].into_boxed_slice())
                    .collect();
                audio.buffers.insert(
                    id,
                    Buffer {
                        data: Arc::new(BufferData {
                            rate,
                            length,
                            channels,
                            samples: Samples::F32(planes),
                        }),
                    },
                );
                f64::from(id)
            },
        ),
    )?;

    let state = with(audio);
    set(
        "__lingxiaAudioBufferWrite",
        JSFunc::new(
            context,
            move |buffer: f64, channel: f64, values: JSValue| {
                let Ok(values) = f32_bytes(values) else {
                    return;
                };
                let mut audio = state.borrow_mut();
                let Some(entry) = audio.buffers.get_mut(&(buffer as u32)) else {
                    return;
                };
                let data = &entry.data;
                let channel = channel as usize;
                if channel >= data.channels {
                    return;
                }
                // Writes reach sources the next time one takes the buffer, as the spec's "acquire".
                let mut planes: Vec<Box<[f32]>> = (0..data.channels)
                    .map(|c| data.channel(c).into_boxed_slice())
                    .collect();
                let n = values.len().min(data.length);
                planes[channel][..n].copy_from_slice(&values[..n]);
                entry.data = Arc::new(BufferData {
                    rate: data.rate,
                    length: data.length,
                    channels: data.channels,
                    samples: Samples::F32(planes),
                });
            },
        ),
    )?;

    let state = with(audio);
    set(
        "__lingxiaAudioBufferRead",
        JSFunc::new(context, move |cx: JSContext, buffer: f64, channel: f64| {
            let audio = state.borrow();
            let Some(entry) = audio.buffers.get(&(buffer as u32)) else {
                return Ok(JSValue::null(&cx));
            };
            let samples = entry
                .data
                .channel((channel as usize).min(entry.data.channels - 1));
            let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
            Ok(JSArrayBuffer::from_bytes(&cx, &bytes)?.into_js_value(&cx))
        }),
    )?;

    let state = with(audio);
    set(
        "__lingxiaAudioBufferFree",
        JSFunc::new(context, move |buffer: f64| {
            state.borrow_mut().buffers.remove(&(buffer as u32));
        }),
    )?;

    // `navigator.audioSession`: `op` 0 reads `type`, 1 sets it, 2 reads `state`.
    let state = with(audio);
    set(
        "__lingxiaAudioSession",
        JSFunc::new(context, move |op: f64, value: String| -> String {
            let audio = state.borrow();
            let engine = engine();
            match op as u8 {
                1 => {
                    if !audio.app.is_empty() {
                        engine.set_session(&audio.app, &value);
                    }
                    String::new()
                }
                2 => {
                    if !audio.app.is_empty() && engine.app_interrupted(&audio.app) {
                        "interrupted".into()
                    } else if audio.contexts.values().any(|c| c.state == State::Running) {
                        "active".into()
                    } else {
                        "inactive".into()
                    }
                }
                _ if audio.app.is_empty() => "auto".into(),
                _ => engine.session(&audio.app),
            }
        }),
    )?;
    Ok(())
}

#[cfg_attr(not(feature = "hot-swap"), allow(dead_code))]
/// After a hot swap: the fresh isolate's audio takes over the page's lxapp, visibility and wake;
/// the old one, closing its contexts, no longer speaks for the page.
pub(super) fn carry(from: &AudioState, to: &AudioState) {
    let mut from = from.borrow_mut();
    let mut to = to.borrow_mut();
    to.app = std::mem::take(&mut from.app);
    to.page = from.page;
    to.visible = from.visible;
    to.wake = from.wake.clone();
}
