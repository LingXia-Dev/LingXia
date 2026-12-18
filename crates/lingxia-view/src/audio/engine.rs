//! The process's one output stream and the mixer behind it. Each `AudioContext` is a graph the
//! mixer renders and sums; the View worker reaches a graph only through its command list, which the
//! audio thread takes with `try_lock`, so the audio thread never waits.
use super::render::{Bus, Graph, Node, Note, QUANTUM};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

pub use super::render::Schedule;

/// Interleaved stereo frames to fill.
pub type Render = Box<dyn FnMut(&mut [f32]) + Send>;

/// A platform output stream: it calls the render function on its own real-time thread.
pub trait Stream: Send {
    fn rate(&self) -> f64;
    /// Seconds from rendering a frame to hearing it.
    fn latency(&self) -> f64 {
        0.0
    }
    fn start(&mut self) -> Result<(), String>;
    fn stop(&mut self);
    /// The device went away: the stream reopens.
    fn failed(&self) -> bool {
        false
    }
}

pub type Opener = fn(Render) -> Result<Box<dyn Stream>, String>;

static OPENER: OnceLock<Opener> = OnceLock::new();

/// Installs the platform's output; without one contexts render into a silent clock.
pub fn install_output(opener: Opener) {
    let _ = OPENER.set(opener);
}

/// The coordinator hears whether an lxapp's View audio plays, and with which focus.
pub type FocusObserver = fn(key: &str, focus: &str, playing: bool);
static FOCUS: OnceLock<FocusObserver> = OnceLock::new();

pub fn set_focus_observer(observer: FocusObserver) {
    let _ = FOCUS.set(observer);
}

/// The coordinator's interruption of an lxapp's View audio (`key` as the observer heard it).
pub fn interrupt(key: &str, interrupted: bool) -> bool {
    let Some(app) = key.strip_prefix(KEY_PREFIX) else {
        return false;
    };
    let engine = engine();
    {
        let mut apps = engine.apps.lock().unwrap_or_else(|p| p.into_inner());
        let entry = apps.entry(app.to_owned()).or_default();
        if entry.interrupted == interrupted {
            return true;
        }
        entry.interrupted = interrupted;
    }
    engine.tell_app(app, HostNote::Interrupted(interrupted));
    true
}

const KEY_PREFIX: &str = "view:";

/// What reaches a context from outside its page: interruptions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HostNote {
    Interrupted(bool),
}

/// Built on the View worker, applied on the audio thread in order.
pub enum Command {
    Insert(u32, Box<Node>),
    /// A larger node table and its notes; the old ones come back empty.
    Grow(Vec<Option<Box<Node>>>, Vec<super::render::Note>),
    Connect(u32, u32),
    Disconnect(u32, Option<u32>),
    /// A node feeding a param, with the param's input buffer should it lack one.
    ConnectParam(u32, u32, u8, Box<[f32; super::render::QUANTUM]>),
    DisconnectParam(u32, u32, u8),
    Param(u32, u8, ParamOp),
    Buffer(u32, Option<Arc<super::render::BufferData>>),
    Loop(u32, bool, f64, f64),
    Wave(u32, super::render::Wave),
    Filter(u32, super::render::Filter),
    Panner(u32, PannerProps),
    Start(u32, Schedule),
    Stop(u32, f64),
    Release(u32),
}

#[derive(Clone, Debug)]
pub enum ParamOp {
    Event(super::param::Event),
    Cancel(f64),
    Hold(f64),
}

#[derive(Clone, Copy, Debug)]
pub struct PannerProps {
    pub distance: super::render::Distance,
    pub ref_distance: f64,
    pub max_distance: f64,
    pub rolloff: f64,
    pub cone_inner: f64,
    pub cone_outer: f64,
    pub cone_outer_gain: f64,
}

enum Trash {
    Node(#[allow(dead_code)] Box<Node>),
    Graph(#[allow(dead_code)] Box<Graph>),
    Table(#[allow(dead_code)] Vec<Option<Box<Node>>>),
    Notes(#[allow(dead_code)] Vec<super::render::Note>),
    Buffer(#[allow(dead_code)] Arc<super::render::BufferData>),
    Input(#[allow(dead_code)] Box<[f32; super::render::QUANTUM]>),
}

/// A context as both sides share it.
pub struct Shared {
    pub id: u64,
    pub rate: f64,
    pub app: String,
    frame: AtomicU64,
    running: AtomicBool,
    closed: AtomicBool,
    commands: Mutex<Vec<Command>>,
    notes: Mutex<Vec<Note>>,
    host: Mutex<Vec<HostNote>>,
    pending: AtomicBool,
    wake: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

impl Shared {
    pub fn time(&self) -> f64 {
        self.frame.load(Ordering::Acquire) as f64 / self.rate
    }

    pub fn running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    /// Sends a batch the audio thread applies at its next quantum, all together.
    pub fn send(&self, batch: &mut Vec<Command>) {
        if batch.is_empty() {
            return;
        }
        self.commands
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .append(batch);
    }

    pub fn set_running(&self, running: bool) {
        if self.running.swap(running, Ordering::AcqRel) != running {
            engine().pump.unpark();
        }
    }

    pub fn close(&self) {
        self.running.store(false, Ordering::Release);
        self.closed.store(true, Ordering::Release);
        engine().pump.unpark();
    }

    /// What the audio thread and the host reported since the last call.
    pub fn take(&self) -> (Vec<Note>, Vec<HostNote>) {
        self.pending.store(false, Ordering::Release);
        let notes = {
            let mut notes = self.notes.lock().unwrap_or_else(|p| p.into_inner());
            // The audio thread appends without allocating: it finds the room already made.
            let room = notes.capacity().max(notes.len());
            std::mem::replace(&mut *notes, Vec::with_capacity(room))
        };
        let host = std::mem::take(&mut *self.host.lock().unwrap_or_else(|p| p.into_inner()));
        (notes, host)
    }

    /// How the page hears that something is waiting: a post to its View worker.
    pub fn set_wake(&self, wake: Option<Arc<dyn Fn() + Send + Sync>>) {
        *self.wake.lock().unwrap_or_else(|p| p.into_inner()) = wake;
    }

    fn tell(&self, note: HostNote) {
        self.host
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(note);
        self.pending.store(true, Ordering::Release);
        engine().pump.unpark();
    }
}

#[derive(Default)]
struct App {
    interrupted: bool,
    /// `navigator.audioSession.type`; empty is `auto`.
    session: String,
    reported: Option<(bool, bool)>,
}

/// The mixer state the audio thread owns.
struct Mixer {
    live: Vec<(Arc<Shared>, Box<Graph>)>,
    batch: Vec<Command>,
    // Boxes, so freeing a node on the audio thread moves a pointer and never deallocates there.
    #[allow(clippy::vec_box)]
    freed: Vec<Box<Node>>,
    trash: Vec<Trash>,
    out: Bus,
    sum: Bus,
    at: usize,
}

impl Mixer {
    fn new() -> Self {
        Self {
            live: Vec::with_capacity(64),
            batch: Vec::with_capacity(256),
            freed: Vec::with_capacity(256),
            trash: Vec::with_capacity(512),
            out: Bus::default(),
            sum: Bus::default(),
            at: QUANTUM,
        }
    }

    fn render(&mut self, frames: &mut [f32]) {
        for frame in frames.as_chunks_mut::<2>().0 {
            if self.at == QUANTUM {
                self.quantum();
                self.at = 0;
            }
            frame[0] = self.sum.data[0][self.at].clamp(-1.0, 1.0);
            frame[1] = self.sum.data[1][self.at].clamp(-1.0, 1.0);
            self.at += 1;
        }
    }

    fn quantum(&mut self) {
        let engine = engine();
        if let Ok(mut incoming) = engine.incoming.try_lock() {
            while let Some(entry) = incoming.pop() {
                if self.live.len() < self.live.capacity() {
                    self.live.push(entry);
                } else {
                    // Full: it waits for a slot rather than grow the list here.
                    incoming.push(entry);
                    break;
                }
            }
        }
        self.sum.clear(2);
        let mut woke = false;
        let mut index = 0;
        while index < self.live.len() {
            let (shared, graph) = &mut self.live[index];
            if shared.closed.load(Ordering::Acquire) {
                let (_, graph) = self.live.swap_remove(index);
                self.trash.push(Trash::Graph(graph));
                continue;
            }
            if let Ok(mut commands) = shared.commands.try_lock() {
                std::mem::swap(&mut *commands, &mut self.batch);
            }
            for command in self.batch.drain(..) {
                apply(graph, command, &mut self.trash);
            }
            if shared.running.load(Ordering::Acquire) {
                graph.render(&mut self.out);
                self.sum.mix(&self.out);
                shared.frame.store(graph.frame, Ordering::Release);
            }
            graph.collect(&mut self.freed);
            for node in self.freed.drain(..) {
                if self.trash.len() < self.trash.capacity() {
                    self.trash.push(Trash::Node(node));
                } else {
                    std::mem::forget(node);
                }
            }
            // A context's notes stay in its graph until its worker's list is free.
            if !graph.notes.is_empty()
                && let Ok(mut notes) = shared.notes.try_lock()
            {
                notes.extend(graph.notes.drain(..));
                shared.pending.store(true, Ordering::Release);
                woke = true;
            }
            index += 1;
        }
        if !self.trash.is_empty()
            && let Ok(mut trash) = engine.trash.try_lock()
        {
            trash.append(&mut self.trash);
        }
        if woke {
            engine.pump.unpark();
        }
    }
}

fn apply(graph: &mut Graph, command: Command, trash: &mut Vec<Trash>) {
    use super::render::Kind;
    match command {
        Command::Insert(id, node) => {
            if let Some(slot) = graph.nodes.get_mut(id as usize) {
                if let Some(old) = slot.replace(node) {
                    trash.push(Trash::Node(old));
                }
            } else {
                trash.push(Trash::Node(node));
            }
        }
        Command::Grow(mut table, mut notes) => {
            for (slot, node) in table.iter_mut().zip(graph.nodes.iter_mut()) {
                *slot = node.take();
            }
            let old = std::mem::replace(&mut graph.nodes, table);
            trash.push(Trash::Table(old));
            notes.append(&mut graph.notes);
            let old = std::mem::replace(&mut graph.notes, notes);
            trash.push(Trash::Notes(old));
        }
        Command::Connect(from, to) => graph.connect(from, to),
        Command::Disconnect(from, to) => graph.disconnect(from, to),
        Command::ConnectParam(from, to, index, input) => {
            if let Some(spare) = graph.connect_param(from, to, index, input) {
                trash.push(Trash::Input(spare));
            }
        }
        Command::DisconnectParam(from, to, index) => graph.disconnect_param(from, to, index),
        Command::Param(node, index, op) => {
            let now = graph.time();
            if let Some(param) = graph.param_mut(node, index) {
                match op {
                    ParamOp::Event(event) => param.insert(event),
                    ParamOp::Cancel(t) => param.cancel(t.max(0.0)),
                    ParamOp::Hold(t) => param.cancel_and_hold(t.max(now)),
                }
            }
        }
        Command::Buffer(id, buffer) => {
            if let Some(node) = graph.node_mut(id)
                && let Kind::Source(source) = &mut node.kind
            {
                if let Some(old) = std::mem::replace(&mut source.buffer, buffer) {
                    trash.push(Trash::Buffer(old));
                }
            } else if let Some(buffer) = buffer {
                trash.push(Trash::Buffer(buffer));
            }
        }
        Command::Loop(id, looping, start, end) => {
            if let Some(node) = graph.node_mut(id)
                && let Kind::Source(source) = &mut node.kind
            {
                (source.looping, source.loop_start, source.loop_end) = (looping, start, end);
            }
        }
        Command::Wave(id, wave) => {
            if let Some(node) = graph.node_mut(id)
                && let Kind::Oscillator(osc) = &mut node.kind
            {
                osc.wave = wave;
            }
        }
        Command::Filter(id, filter) => {
            if let Some(node) = graph.node_mut(id)
                && let Kind::Biquad(biquad) = &mut node.kind
            {
                biquad.filter = filter;
            }
        }
        Command::Panner(id, props) => {
            if let Some(node) = graph.node_mut(id)
                && let Kind::Panner(panner) = &mut node.kind
            {
                panner.distance = props.distance;
                panner.ref_distance = props.ref_distance;
                panner.max_distance = props.max_distance;
                panner.rolloff = props.rolloff;
                panner.cone_inner = props.cone_inner;
                panner.cone_outer = props.cone_outer;
                panner.cone_outer_gain = props.cone_outer_gain;
            }
        }
        Command::Start(id, schedule) => {
            if let Some(slot) = graph.node_mut(id).and_then(Node::schedule_mut) {
                *slot = schedule;
            }
        }
        Command::Stop(id, when) => {
            if let Some(slot) = graph.node_mut(id).and_then(Node::schedule_mut) {
                slot.stop = Some(slot.stop.map_or(when, |t| t.min(when)));
            }
        }
        Command::Release(id) => graph.release(id),
    }
}

struct Output {
    stream: Option<Box<dyn Stream>>,
    started: bool,
    /// When the last context stopped running; the stream stops a moment later.
    idle_since: Option<Instant>,
}

impl Output {
    fn reopen(&mut self, open: impl FnOnce() -> Box<dyn Stream>) {
        if let Some(mut stream) = self.stream.take() {
            stream.stop();
        }
        self.stream = Some(open());
        self.started = false;
    }

    fn ensure_started(&mut self, open: impl FnOnce() -> Box<dyn Stream>) {
        if self.started {
            return;
        }
        match self.stream.as_mut().map(|s| s.start()) {
            Some(Ok(())) => self.started = true,
            Some(Err(error)) => {
                // Android invalidates stopped AAudio streams across device sleep without firing
                // the active-stream error callback, so `start()` is the first notice it died.
                log::warn!(
                    target: "lingxia_view",
                    "VIEW_AUDIO: the audio output did not start ({error}); reopening it"
                );
                self.reopen(open);
                if let Some(stream) = self.stream.as_mut() {
                    match stream.start() {
                        Ok(()) => self.started = true,
                        Err(retry) => log::warn!(
                            target: "lingxia_view",
                            "VIEW_AUDIO: the reopened audio output did not start: {retry}"
                        ),
                    }
                }
            }
            None => {}
        }
    }
}

pub struct Engine {
    mixer: Arc<Mutex<Mixer>>,
    output: Mutex<Output>,
    rate: f64,
    latency: f64,
    incoming: Mutex<Vec<(Arc<Shared>, Box<Graph>)>>,
    trash: Mutex<Vec<Trash>>,
    contexts: Mutex<Vec<Weak<Shared>>>,
    apps: Mutex<HashMap<String, App>>,
    next: AtomicU64,
    pump: std::thread::Thread,
    /// No platform output: the null clock renders and discards.
    pub silent: bool,
}

static ENGINE: LazyLock<Engine> = LazyLock::new(Engine::start);

pub fn engine() -> &'static Engine {
    &ENGINE
}

/// How long the stream keeps running after the last context stops: a sound right after a pause
/// starts without reopening the device.
const IDLE_STOP: Duration = Duration::from_secs(3);

impl Engine {
    fn start() -> Self {
        let mixer = Arc::new(Mutex::new(Mixer::new()));
        let (stream, silent) = open(&mixer);
        let rate = stream.rate();
        let latency = stream.latency();
        let pump = std::thread::Builder::new()
            .name("lingxia-view-audio".into())
            .spawn(pump)
            .map(|handle| handle.thread().clone())
            .unwrap_or_else(|_| std::thread::current());
        Self {
            mixer,
            output: Mutex::new(Output {
                stream: Some(stream),
                started: false,
                idle_since: None,
            }),
            rate,
            latency,
            incoming: Mutex::new(Vec::new()),
            trash: Mutex::new(Vec::new()),
            contexts: Mutex::new(Vec::new()),
            apps: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
            pump,
            silent,
        }
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// Seconds from a frame rendered to it heard.
    pub fn output_latency(&self) -> f64 {
        self.latency
    }

    /// A new context of lxapp `app`, its graph handed to the audio thread.
    pub fn create(&self, app: &str, capacity: usize) -> Arc<Shared> {
        let shared = Arc::new(Shared {
            id: self.next.fetch_add(1, Ordering::Relaxed),
            rate: self.rate,
            app: app.to_owned(),
            frame: AtomicU64::new(0),
            running: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            commands: Mutex::new(Vec::with_capacity(64)),
            notes: Mutex::new(Vec::with_capacity(capacity * super::render::NOTES_PER_SLOT)),
            host: Mutex::new(Vec::new()),
            pending: AtomicBool::new(false),
            wake: Mutex::new(None),
        });
        let graph = Box::new(Graph::new(self.rate, capacity));
        self.incoming
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push((shared.clone(), graph));
        let mut contexts = self.contexts.lock().unwrap_or_else(|p| p.into_inner());
        contexts.retain(|c| c.strong_count() > 0);
        contexts.push(Arc::downgrade(&shared));
        shared
    }

    pub fn app_interrupted(&self, app: &str) -> bool {
        self.apps
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(app)
            .is_some_and(|a| a.interrupted)
    }

    /// `navigator.audioSession.type`, one for the lxapp: `playback` holds exclusive focus, the
    /// rest mix.
    pub fn set_session(&self, app: &str, kind: &str) {
        self.apps
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entry(app.to_owned())
            .or_default()
            .session = kind.to_owned();
        self.report(app);
    }

    pub fn session(&self, app: &str) -> String {
        let apps = self.apps.lock().unwrap_or_else(|p| p.into_inner());
        apps.get(app)
            .map(|a| a.session.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "auto".into())
    }

    pub fn exclusive(&self, app: &str) -> bool {
        self.session(app) == "playback"
    }

    /// Tells the coordinator whether `app` plays now. `force` re-sends a play, which asks for
    /// focus again (a page shown after a permanent loss).
    pub fn report_with(&self, app: &str, force: bool) {
        let running = self.contexts_of(app).iter().any(|c| c.running());
        // An app plays until the shared output stops: ending its session sooner halts the running
        // output under the engine (iOS stops I/O on deactivation), so a quick return is silent.
        let output = self
            .output
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .started;
        let report = {
            let mut apps = self.apps.lock().unwrap_or_else(|p| p.into_inner());
            let entry = apps.entry(app.to_owned()).or_default();
            let playing = running || (output && entry.reported.is_some_and(|(was, _)| was));
            let now = (playing, entry.session == "playback");
            let send = force && playing || entry.reported != Some(now);
            entry.reported = Some(now);
            send.then_some(now)
        };
        if let (Some((playing, exclusive)), Some(observer)) = (report, FOCUS.get()) {
            observer(
                &format!("{KEY_PREFIX}{app}"),
                if exclusive { "exclusive" } else { "mix" },
                playing,
            );
        }
    }

    #[cfg(test)]
    pub(crate) fn output_started(&self) -> bool {
        self.output
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .started
    }

    pub fn report(&self, app: &str) {
        self.report_with(app, false);
    }

    fn contexts_of(&self, app: &str) -> Vec<Arc<Shared>> {
        self.contexts
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|c| c.app == app && !c.closed.load(Ordering::Acquire))
            .collect()
    }

    fn tell_app(&self, app: &str, note: HostNote) {
        for context in self.contexts_of(app) {
            context.tell(note);
        }
    }

    /// Renders `frames` stereo frames now, as an output would: tests drive the null clock with it.
    pub fn render_now(&self, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0; frames * 2];
        self.mixer
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .render(&mut out);
        out
    }
}

fn open(mixer: &Arc<Mutex<Mixer>>) -> (Box<dyn Stream>, bool) {
    let render = |mixer: Arc<Mutex<Mixer>>| -> Render {
        Box::new(move |frames: &mut [f32]| match mixer.try_lock() {
            Ok(mut mixer) => mixer.render(frames),
            Err(_) => frames.fill(0.0),
        })
    };
    if let Some(opener) = OPENER.get() {
        match opener(render(mixer.clone())) {
            Ok(stream) => return (stream, false),
            Err(error) => {
                log::warn!(target: "lingxia_view", "VIEW_AUDIO: no audio output ({error}); AudioContext plays silently")
            }
        }
    }
    (Box::new(NullStream::new(render(mixer.clone()))), true)
}

/// Keeps time with no device: renders at the output's pace and discards it.
struct NullStream {
    render: Arc<Mutex<Render>>,
    running: Arc<AtomicBool>,
}

impl NullStream {
    fn new(render: Render) -> Self {
        Self {
            render: Arc::new(Mutex::new(render)),
            running: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Stream for NullStream {
    fn rate(&self) -> f64 {
        48000.0
    }
    fn start(&mut self) -> Result<(), String> {
        if self.running.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        let (render, running) = (self.render.clone(), self.running.clone());
        std::thread::Builder::new()
            .name("lingxia-view-audio-null".into())
            .spawn(move || {
                let mut frames = vec![0.0f32; QUANTUM * 2];
                let period = Duration::from_secs_f64(QUANTUM as f64 / 48000.0);
                let mut next = Instant::now();
                while running.load(Ordering::Acquire) {
                    (render.lock().unwrap_or_else(|p| p.into_inner()))(&mut frames);
                    next += period;
                    if let Some(wait) = next.checked_duration_since(Instant::now()) {
                        std::thread::sleep(wait);
                    } else {
                        next = Instant::now();
                    }
                }
            })
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    fn stop(&mut self) {
        self.running.store(false, Ordering::Release);
    }
}

/// Wakes pages with something waiting, drops what the audio thread let go, and starts, stops or
/// reopens the stream.
fn pump() {
    loop {
        std::thread::park_timeout(Duration::from_millis(250));
        let engine = engine();
        let contexts: Vec<Arc<Shared>> = engine
            .contexts
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for context in &contexts {
            if context.pending.load(Ordering::Acquire) {
                let wake = context
                    .wake
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .clone();
                if let Some(wake) = wake {
                    wake();
                }
            }
        }
        drop(std::mem::take(
            &mut *engine.trash.lock().unwrap_or_else(|p| p.into_inner()),
        ));
        let running = contexts.iter().any(|c| c.running());
        let mut output = engine.output.lock().unwrap_or_else(|p| p.into_inner());
        let failed = output.stream.as_ref().is_some_and(|s| s.failed());
        if failed {
            log::warn!(target: "lingxia_view", "VIEW_AUDIO: the audio output went away; reopening it");
            output.reopen(|| open(&engine.mixer).0);
        }
        if running {
            output.idle_since = None;
            output.ensure_started(|| open(&engine.mixer).0);
        } else if output.started {
            // Polled every 250 ms: the stream stops once the grace has passed.
            let since = *output.idle_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= IDLE_STOP {
                if let Some(stream) = output.stream.as_mut() {
                    stream.stop();
                }
                output.started = false;
                output.idle_since = None;
                drop(output);
                // Only now does an app whose contexts stopped stop playing.
                let apps: Vec<String> = engine
                    .apps
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .iter()
                    .filter(|(_, a)| a.reported.is_some_and(|(playing, _)| playing))
                    .map(|(app, _)| app.clone())
                    .collect();
                for app in apps {
                    engine.report(&app);
                }
            }
        }
    }
}

#[cfg(test)]
mod output_tests {
    use super::{Output, Stream};
    use std::sync::{Arc, Mutex};

    struct FakeStream {
        name: &'static str,
        start_ok: bool,
        events: Arc<Mutex<Vec<String>>>,
    }

    impl Stream for FakeStream {
        fn rate(&self) -> f64 {
            48_000.0
        }

        fn start(&mut self) -> Result<(), String> {
            self.events
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(format!("start:{}", self.name));
            if self.start_ok {
                Ok(())
            } else {
                Err("AAudio start: AAUDIO_ERROR_INVALID_STATE".into())
            }
        }

        fn stop(&mut self) {
            self.events
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(format!("stop:{}", self.name));
        }
    }

    impl Drop for FakeStream {
        fn drop(&mut self) {
            self.events
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(format!("drop:{}", self.name));
        }
    }

    #[test]
    fn a_stopped_stream_that_fails_to_restart_closes_before_reopening_and_starts() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let mut output = Output {
            stream: Some(Box::new(FakeStream {
                name: "stale",
                start_ok: false,
                events: events.clone(),
            })),
            started: false,
            idle_since: None,
        };
        let open_events = events.clone();
        output.ensure_started(|| {
            open_events
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push("open:fresh".into());
            Box::new(FakeStream {
                name: "fresh",
                start_ok: true,
                events: open_events,
            })
        });
        assert!(output.started);
        assert_eq!(
            *events.lock().unwrap_or_else(|p| p.into_inner()),
            vec![
                "start:stale",
                "stop:stale",
                "drop:stale",
                "open:fresh",
                "start:fresh",
            ]
        );
    }

    #[test]
    fn a_reopened_stream_that_still_cannot_start_retries_next_tick() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let mut output = Output {
            stream: Some(Box::new(FakeStream {
                name: "stale",
                start_ok: false,
                events: events.clone(),
            })),
            started: false,
            idle_since: None,
        };
        let blocked = events.clone();
        output.ensure_started(|| {
            Box::new(FakeStream {
                name: "still_blocked",
                start_ok: false,
                events: blocked,
            })
        });
        assert!(!output.started);
        let recovered = events.clone();
        output.ensure_started(|| {
            Box::new(FakeStream {
                name: "recovered",
                start_ok: true,
                events: recovered,
            })
        });
        assert!(output.started);
    }
}
