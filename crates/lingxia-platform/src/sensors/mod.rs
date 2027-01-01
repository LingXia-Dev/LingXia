//! Shared device samples. No page handles or JS callbacks cross the producer boundary.
mod access;
mod math;
#[cfg(not(feature = "fake"))]
mod worker;
use math::*;
pub use math::{Quaternion, Vector};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum Kind {
    Motion,
    Accelerometer,
    Gyroscope,
    Compass,
    Shake,
}
impl Kind {
    fn source(self) -> Self {
        if self == Self::Shake {
            Self::Motion
        } else {
            self
        }
    }
}
#[derive(Clone, Copy, Debug, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Accuracy {
    Unknown,
    Unreliable,
    Low,
    Medium,
    High,
}

// Mobile magnetic fields are in µT. Allow margin around Earth's normal
// 25–65 µT range, but do not trust a nearby magnet or a vanishing horizontal field.
#[cfg(any(test, not(feature = "fake")))]
fn magnetic_quality(field: Vector, gravity: Vector, reported: Accuracy) -> Accuracy {
    let strength2 = dot(field, field);
    let horizontal2 = strength2 - dot(field, gravity).powi(2) / dot(gravity, gravity);
    if !(15_f64.powi(2)..=100_f64.powi(2)).contains(&strength2) || horizontal2 < 4. {
        Accuracy::Unreliable
    } else {
        reported
    }
}

#[cfg(any(test, not(feature = "fake")))]
fn compass_reading(
    time: f64,
    field: Vector,
    gravity: Vector,
    reported: Accuracy,
    fused: Option<(f64, Quaternion, Accuracy)>,
) -> Reading {
    let quality = magnetic_quality(field, gravity, reported);
    let Some((_, q @ [x, y, z, w], confidence)) =
        fused.filter(|(t, _, _)| (time - t).abs() <= 150.)
    else {
        return Reading::Compass {
            north: field,
            gravity,
            accuracy: quality,
        };
    };
    // Device-to-ENU rotation: its second row is north in device coordinates.
    // Keep the vector so each lease can project the requested screen frame.
    let north = [
        2. * (x * y + w * z),
        1. - 2. * (x * x + z * z),
        2. * (y * z - w * x),
    ];
    use Accuracy::*;
    let accuracy = match (quality, confidence) {
        (Unreliable, _) | (_, Unreliable) => Unreliable,
        (Low, _) | (_, Low) => Low,
        (Unknown, _) | (_, Unknown) => Unknown,
        (Medium, _) | (_, Medium) => Medium,
        _ => High,
    };
    Reading::Compass {
        north,
        gravity: down(q),
        accuracy,
    }
}

// Heading error grows with the inverse of the top edge's horizontal length, and the
// heading flips as the phone passes vertical: distrust it within 10°, doubt it within 20°.
fn upright_quality(horizontal: f64, reported: Accuracy) -> Accuracy {
    match reported {
        Accuracy::Unreliable => reported,
        _ if horizontal < 0.17 => Accuracy::Unreliable,
        _ if horizontal < 0.34 => Accuracy::Low,
        _ => reported,
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Reading {
    Accelerometer(Vector),
    Gyroscope(Vector),
    Motion {
        gravity: Vector,
        linear: Vector,
        attitude: Option<Quaternion>,
    },
    Heading {
        degrees: f64,
        accuracy: Accuracy,
    },
    /// Magnetic north expressed in device coordinates.
    Compass {
        north: Vector,
        gravity: Vector,
        accuracy: Accuracy,
    },
}
impl Reading {
    fn kind(self) -> Kind {
        match self {
            Self::Accelerometer(_) => Kind::Accelerometer,
            Self::Gyroscope(_) => Kind::Gyroscope,
            Self::Motion { .. } => Kind::Motion,
            Self::Heading { .. } | Self::Compass { .. } => Kind::Compass,
        }
    }
}
#[derive(Deserialize, Default, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Axes {
    Device,
    #[default]
    Screen,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    kind: Kind,
    #[serde(default)]
    axes: Axes,
    interval_ms: Option<u16>,
    #[serde(default)]
    buffered: bool,
    smoothing_ms: Option<u16>,
    cooldown_ms: Option<u16>,
    /// A single reading: the first good one.
    #[serde(default)]
    once: bool,
}
impl Request {
    fn interval(&self) -> u16 {
        if self.kind == Kind::Shake {
            20
        } else {
            self.interval_ms.unwrap_or(100)
        }
    }
    fn on_screen(&self) -> bool {
        self.kind != Kind::Shake && matches!(self.axes, Axes::Screen)
    }
    /// Whether each sample counts, not just the newest one.
    fn keeps_all(&self) -> bool {
        self.buffered || self.kind == Kind::Shake
    }
    fn valid(&self) -> bool {
        let shake = self.kind == Kind::Shake;
        !(shake && (self.buffered || self.once || self.interval_ms.is_some()))
            && !(self.once && (self.buffered || self.interval_ms.is_some()))
            && (10..=1000).contains(&self.interval())
            && self.smoothing_ms.unwrap_or(0) <= 2000
            && self.cooldown_ms.unwrap_or(0) <= 60000
            && (shake || self.cooldown_ms.is_none())
            && (matches!(self.kind, Kind::Motion | Kind::Compass) || self.smoothing_ms.is_none())
    }
}

fn id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}
fn vector([x, y, z]: Vector) -> Value {
    json!({"x":x,"y":y,"z":z})
}
#[derive(Default)]
struct Filter {
    time: Option<f64>,
    direction: Option<Vector>,
    attitude: Option<Quaternion>,
    heading: Option<f64>,
}
impl Filter {
    fn smooth_heading(&mut self, h: f64, weight: f64, accuracy: Accuracy) -> f64 {
        if matches!(accuracy, Accuracy::Unreliable) {
            self.heading = None;
            return h;
        }
        let h = self.heading.map_or(h, |old| heading(old, h, weight));
        self.heading = Some(h);
        h
    }
}
struct Lease {
    request: Request,
    reference: u64,
    turns: u8,
    filter: Filter,
    shake: Shake,
    due: f64,
    /// The newest reading nobody has taken yet.
    candidate: Option<Value>,
    /// What a consumer that needs every sample has yet to take.
    queue: VecDeque<Value>,
    failure: Option<&'static str>,
    start: f64,
    /// When the source last gave this lease something to go by.
    seen: Option<f64>,
    /// When a single read first saw only a provisional reading.
    held: Option<f64>,
}
/// How long a single read waits for a better reading before settling for a provisional one.
const SETTLE_MS: f64 = 1000.;
/// Samples a consumer may fall behind before the oldest ones go.
const BACKLOG: usize = 256;
/// A timer may fire this much early without losing its turn.
const TIMER_SLACK_MS: f64 = 2.;
/// Linear acceleration of a shake's stronger swing, in m/s²; the other needs half of it.
const SHAKE: f64 = 12.;
impl Lease {
    fn new(request: Request, turns: u8, shake: Shake, start: f64) -> Self {
        Self {
            request,
            reference: id(),
            turns,
            filter: Filter::default(),
            shake,
            due: 0.,
            candidate: None,
            queue: VecDeque::new(),
            failure: None,
            start,
            seen: None,
            held: None,
        }
    }
    fn take(&mut self, now: f64) -> Vec<Value> {
        if self.request.keeps_all() {
            return self.queue.drain(..).collect();
        }
        if now + TIMER_SLACK_MS < self.due || self.held.is_some_and(|since| now - since < SETTLE_MS)
        {
            return Vec::new();
        }
        let newest = self.candidate.take();
        if newest.is_some() {
            self.due = now + f64::from(self.request.interval());
        }
        newest.into_iter().collect()
    }
    /// No usable reading yet, or none for a while: whoever shows a value must stop showing it.
    fn stalled(&self, now: f64) -> bool {
        let patience = f64::from(self.request.interval() * 3).max(1000.);
        self.seen.is_none_or(|at| now - at >= patience)
    }
    /// The axes or the attitude's origin changed. What was accepted before stays as it was.
    fn restart(&mut self) {
        self.reference = id();
        self.filter = Filter::default();
    }
    fn fail(&mut self, code: &'static str) {
        self.restart();
        self.shake = self.shake.paused();
        self.candidate = None;
        self.queue.clear();
        self.failure = Some(code);
    }
    fn sample(&mut self, time: f64, raw: Reading, offset: f64) -> Option<Value> {
        let turns = self.turns;
        let smooth = f64::from(self.request.smoothing_ms.unwrap_or(0));
        let weight = match self.filter.time {
            Some(t) if time <= t => return None,
            Some(t) if smooth > 0. && time - t < 1000. => 1. - (-(time - t) / smooth).exp(),
            _ => 1.,
        };
        let mut result = match raw {
            Reading::Accelerometer(v) | Reading::Gyroscope(v) => vector(project(v, turns)),
            Reading::Heading { degrees, accuracy } => {
                let h = (degrees - 90. * f64::from(turns)).rem_euclid(360.);
                let h = self.filter.smooth_heading(h, weight, accuracy);
                json!({"headingDeg":h,"accuracy":accuracy})
            }
            Reading::Compass {
                north,
                gravity,
                accuracy,
            } => {
                let g = unit(project(gravity, turns))?;
                let n = project(north, turns);
                let n: Vector = unit(std::array::from_fn(|i| n[i] - g[i] * dot(n, g)))?;
                let east = cross(g, n);
                let level = n[1].hypot(east[1]);
                if level < 1e-6 {
                    return None;
                }
                let accuracy = upright_quality(level, accuracy);
                let h = east[1].atan2(n[1]).to_degrees().rem_euclid(360.);
                let h = self.filter.smooth_heading(h, weight, accuracy);
                json!({"headingDeg":h,"accuracy":accuracy})
            }
            Reading::Motion { linear, .. } if self.request.kind == Kind::Shake => {
                let cooldown = f64::from(self.request.cooldown_ms.unwrap_or(800));
                let peak = self.shake.sample(time, linear, SHAKE, cooldown)?;
                json!({"peakAcceleration":peak})
            }
            Reading::Motion {
                gravity,
                linear,
                attitude,
            } => {
                let dir = unit(project(gravity, turns))?;
                let q = attitude.and_then(unit).map(|q| rotate(q, turns));
                if self.filter.time.is_some() && self.filter.attitude.is_some() != q.is_some() {
                    self.restart();
                }
                let q = q.map(|v| self.filter.attitude.map_or(v, |old| slerp(old, v, weight)));
                let g = q.map(down).unwrap_or_else(|| {
                    self.filter
                        .direction
                        .map_or(dir, |old| slerp(old, dir, weight))
                });
                self.filter.direction = Some(g);
                self.filter.attitude = q;
                let magnitude = dot(gravity, gravity).sqrt();
                let (pitch, roll) = tilt(g);
                json!({"gravity":vector(g.map(|x|x*magnitude)),
                    "linearAcceleration":vector(project(linear,turns)),
                    "tilt":{"pitchDeg":pitch,"rollDeg":roll},
                    "attitude":q.map(|[x,y,z,w]|json!({"x":x,"y":y,"z":z,"w":w,"referenceId":self.reference}))})
            }
        };
        self.filter.time = Some(time);
        result["timeStamp"] = json!(offset + time);
        Some(result)
    }
    fn push(&mut self, time: f64, raw: Reading, now: f64, offset: f64, tracks: bool) {
        if self.failure.is_some() || time < self.start {
            return;
        }
        // A single read keeps the first good event even if its consumer is busy.
        if self.request.once && self.candidate.is_some() && self.held.is_none() {
            return;
        }
        if self.request.kind == Kind::Shake {
            self.seen = Some(now);
        }
        let Some(value) = self.sample(time, raw, offset) else {
            return;
        };
        self.seen = Some(now);
        if self.request.kind == Kind::Shake {
            return self.enqueue(value);
        }
        if self.request.buffered {
            // Every sample counts here, so go by the device's clock and a fixed grid: timing
            // jitter must not drop a sample or lower the average rate.
            let interval = f64::from(self.request.interval());
            if time < self.due - interval / 4. {
                return;
            }
            let missed_a_slot = time - self.due >= interval;
            self.due = if missed_a_slot { time } else { self.due } + interval;
            return self.enqueue(value);
        }
        if self.request.once {
            // The first event after a cold start can precede the attitude or a calibrated field.
            let provisional = value["accuracy"] == "unreliable"
                || (tracks && self.request.kind == Kind::Motion && value["attitude"].is_null());
            self.held = provisional.then(|| self.held.unwrap_or(now));
        }
        self.candidate = Some(value);
    }
    fn enqueue(&mut self, value: Value) {
        if self.queue.len() == BACKLOG {
            self.queue.pop_front();
        }
        self.queue.push_back(value);
    }
}

#[derive(Default)]
struct Source {
    ready: bool,
    pending: Option<std::time::Instant>,
    interval: Option<u16>,
    generation: u64,
    last: Option<(f64, Reading)>,
}
#[derive(Default)]
struct Hub {
    /// Motion can report an attitude, so a tilt-only reading is provisional.
    tracks: bool,
    capabilities: std::collections::HashSet<Kind>,
    /// What the system refuses this app, whatever the host allows its pages.
    #[cfg(any(test, feature = "fake"))]
    denied: std::collections::HashSet<Kind>,
    /// The fake's display; `None` while it is not known.
    #[cfg(any(test, feature = "fake"))]
    turns: Option<Option<u8>>,
    sources: HashMap<Kind, Source>,
    /// What turns a reading's time into epoch ms.
    offset: f64,
    /// Stands for [`wall_offset`].
    #[cfg(test)]
    wall: f64,
    leases: HashMap<u64, Lease>,
    #[cfg(any(test, feature = "fake"))]
    changes: Vec<(Kind, Option<u16>, u64)>,
    #[cfg(any(test, feature = "fake"))]
    events: Vec<FakeEvent>,
    commands: Option<std::sync::mpsc::Sender<Demand>>,
}
impl Hub {
    /// Read the wall clock anew when the first source starts. One that runs on keeps its offset,
    /// so the distance between two samples is exact, until the clocks part by a second: the
    /// machine slept, or somebody set the time.
    fn align(&mut self) {
        #[cfg(test)]
        let offset = self.wall;
        #[cfg(not(test))]
        let offset = wall_offset();
        let at_rest = self.sources.values().all(|s| s.interval.is_none());
        if at_rest || (offset - self.offset).abs() >= 1000. {
            self.offset = offset;
        }
    }
    fn balance(&mut self, kind: Kind) {
        let interval = self
            .leases
            .values()
            .filter(|l| l.request.kind.source() == kind && l.failure.is_none())
            .map(|l| l.request.interval())
            .min();
        if interval.is_some() {
            self.align();
        }
        let Some(src) = self.sources.get_mut(&kind) else {
            return;
        };
        if src.interval == interval {
            return;
        }
        // A running source stays active for its other consumers while its rate changes.
        src.ready =
            self.commands.is_none() || (src.ready && src.interval.is_some() && interval.is_some());
        src.pending = (self.commands.is_some() && interval.is_some()).then(std::time::Instant::now);
        src.interval = interval;
        src.generation = id();
        // A rate change retires producer callbacks, not the other consumers'
        // accepted samples, calibration or shake history.
        if interval.is_none() {
            src.last = None;
        }
        let disconnected = self.commands.as_ref().is_some_and(|tx| {
            tx.send(Demand {
                source: kind,
                interval_ms: interval,
                generation: src.generation,
            })
            .is_err()
        });
        if disconnected {
            for lease in self
                .leases
                .values_mut()
                .filter(|l| l.request.kind.source() == kind)
            {
                lease.failure = Some("E_IO");
            }
        }
        #[cfg(any(test, feature = "fake"))]
        self.changes.push((kind, interval, src.generation));
    }
    fn remove(&mut self, key: u64) {
        if let Some(l) = self.leases.remove(&key) {
            self.balance(l.request.kind.source());
        }
    }
    fn publish(&mut self, generation: u64, time: f64, raw: Reading, now: f64) {
        let valid = match raw {
            Reading::Accelerometer(v) | Reading::Gyroscope(v) => dot(v, v).is_finite(),
            Reading::Motion {
                gravity, linear, ..
            } => unit(gravity).is_some() && dot(linear, linear).is_finite(),
            Reading::Heading { degrees, .. } => (0.0..360.).contains(&degrees),
            Reading::Compass { north, gravity, .. } => {
                unit(north).is_some() && unit(gravity).is_some()
            }
        };
        if !valid {
            return;
        }
        let kind = raw.kind();
        let Some(src) = self.sources.get_mut(&kind) else {
            return;
        };
        if src.generation != generation
            || src.interval.is_none()
            || !time.is_finite()
            || time > now
            || src.last.is_some_and(|(t, _)| t >= time)
        {
            return;
        }
        src.last = Some((time, raw));
        self.align();
        let (offset, tracks) = (self.offset, self.tracks);
        for l in self
            .leases
            .values_mut()
            .filter(|l| l.request.kind.source() == kind)
        {
            l.push(time, raw, now, offset, tracks);
        }
    }
}

#[derive(Default, Clone)]
pub struct SensorHub(Arc<Mutex<Hub>>);
impl SensorHub {
    pub fn supports(&self, kind: Kind) -> bool {
        self.0.lock().unwrap().capabilities.contains(&kind)
    }
    pub fn page(&self) -> PageSensors {
        PageSensors {
            policy: None,
            paused_shakes: HashMap::new(),
            hub: self.clone(),
            keys: Vec::new(),
        }
    }
}

/// Registration changes are serialized off the hub lock. None stops the source.
pub struct Demand {
    pub source: Kind,
    pub interval_ms: Option<u16>,
    pub generation: u64,
}

/// Milliseconds since the process first asked. Never jumps, and stands still while a phone sleeps.
pub fn now_ms() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
        * 1000.
}
/// How far `Date.now()` is ahead of [`now_ms`].
fn wall_offset() -> f64 {
    let wall = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    wall.as_secs_f64() * 1000. - now_ms()
}

impl SensorHub {
    pub fn with_sources(kinds: &[Kind]) -> (Self, std::sync::mpsc::Receiver<Demand>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let hub = Hub {
            capabilities: kinds.iter().copied().collect(),
            commands: Some(tx),
            sources: kinds
                .iter()
                .map(|k| (k.source(), Source::default()))
                .collect(),
            ..Default::default()
        };
        (Self(Arc::new(Mutex::new(hub))), rx)
    }
    pub fn set_tracks(&self, tracks: bool) {
        self.0.lock().unwrap().tracks = tracks;
    }
    pub fn publish(&self, generation: u64, time: f64, sample: Reading) {
        self.0
            .lock()
            .unwrap()
            .publish(generation, time, sample, now_ms());
    }
    pub fn registered(&self, kind: Kind, generation: u64) {
        let mut hub = self.0.lock().unwrap();
        if let Some(source) = hub.sources.get_mut(&kind)
            && source.generation == generation
        {
            source.pending = None;
            source.ready = true;
        }
    }
    /// A new attitude origin affects future samples, leaving accepted readings intact.
    pub fn attitude_restarted(&self) {
        for lease in self.0.lock().unwrap().leases.values_mut() {
            if lease.filter.attitude.is_some() {
                lease.restart();
            }
        }
    }
    pub fn interrupted(&self, kind: Kind, generation: u64) {
        self.fail(kind, generation, "E_IO");
    }
    fn fail(&self, kind: Kind, generation: u64, code: &'static str) {
        let mut hub = self.0.lock().unwrap();
        if !hub
            .sources
            .get(&kind)
            .is_some_and(|s| s.generation == generation)
        {
            return;
        }
        for l in hub
            .leases
            .values_mut()
            .filter(|l| l.request.kind.source() == kind)
        {
            l.fail(code);
        }
        hub.balance(kind);
    }
}
pub trait Sensors {
    fn sensors(&self) -> SensorHub;
}

struct Probe {
    result: tokio::sync::watch::Receiver<Option<SensorHub>>,
    deadline: std::time::Instant,
}

static PROBE: std::sync::OnceLock<Probe> = std::sync::OnceLock::new();

/// Look for the hardware, once, off the caller's thread. Early callers save later ones the wait.
pub fn start_probe() {
    #[cfg(not(feature = "fake"))]
    PROBE.get_or_init(|| {
        let (send, result) = tokio::sync::watch::channel(None);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        worker::start(send, deadline);
        Probe { result, deadline }
    });
}

pub fn probe_pending() -> bool {
    start_probe();
    PROBE.get().is_some_and(|probe| {
        std::time::Instant::now() < probe.deadline
            && matches!(probe.result.has_changed(), Ok(false))
    })
}

/// A dropped sender means no source. The initial wait must yield the Logic executor.
pub async fn wait_for_probe() {
    start_probe();
    if let Some(probe) = PROBE.get()
        && probe_pending()
    {
        let mut rx = probe.result.clone();
        let _ = tokio::time::timeout(
            probe
                .deadline
                .saturating_duration_since(std::time::Instant::now()),
            rx.changed(),
        )
        .await;
    }
}

#[cfg(not(feature = "fake"))]
impl Sensors for crate::Platform {
    fn sensors(&self) -> SensorHub {
        PROBE
            .get()
            .and_then(|probe| probe.result.borrow().clone())
            .unwrap_or_default()
    }
}
#[cfg(feature = "fake")]
impl Sensors for crate::fake::FakePlatform {
    fn sensors(&self) -> SensorHub {
        self.sensors.clone()
    }
}
#[cfg(any(test, feature = "fake"))]
#[derive(Clone, Debug)]
pub enum FakeEvent {
    Grant(Kind, bool),
    Inject(u64, f64, Reading),
}
#[cfg(any(test, feature = "fake"))]
impl SensorHub {
    pub fn events(&self) -> Vec<FakeEvent> {
        self.0.lock().unwrap().events.clone()
    }

    pub fn enable(&self, kind: Kind) {
        let mut hub = self.0.lock().unwrap();
        hub.events.push(FakeEvent::Grant(kind, true));
        hub.capabilities.insert(kind);
        hub.denied.remove(&kind);
        hub.sources.entry(kind.source()).or_default();
    }
    /// The fake display, in the turns of [`access::display_turns`]; `None` while it is not known.
    pub fn set_turns(&self, turns: Option<u8>) {
        self.0.lock().unwrap().turns = Some(turns);
    }
    pub fn changes(&self) -> Vec<(Kind, Option<u16>, u64)> {
        self.0.lock().unwrap().changes.clone()
    }
    pub fn inject(&self, generation: u64, time: f64, raw: Reading) {
        let mut hub = self.0.lock().unwrap();
        hub.events.push(FakeEvent::Inject(generation, time, raw));
        hub.publish(generation, time, raw, time);
    }
    pub fn revoke(&self, kind: Kind) {
        let mut hub = self.0.lock().unwrap();
        hub.events.push(FakeEvent::Grant(kind, false));
        hub.denied.insert(kind);
        for l in hub.leases.values_mut().filter(|l| l.request.kind == kind) {
            l.fail("E_PERMISSION_DENIED");
        }
        hub.balance(kind.source());
    }
}

pub struct PageSensors {
    policy: Option<access::Policy>,
    paused_shakes: HashMap<u64, Shake>,
    hub: SensorHub,
    keys: Vec<u64>,
}
impl Drop for PageSensors {
    fn drop(&mut self) {
        self.pause();
    }
}
impl PageSensors {
    pub fn pause(&mut self) {
        let mut hub = self.hub.0.lock().unwrap();
        for key in self.keys.drain(..) {
            if let Some(l) = hub.leases.get(&key)
                && l.request.kind == Kind::Shake
            {
                self.paused_shakes.insert(key, l.shake.paused());
            }
            hub.remove(key);
        }
    }
    fn call(&mut self, op: &str, key: u64, options: &str, now: f64, turns: u8) -> Value {
        let mut hub = self.hub.0.lock().unwrap();
        if op == "close" && self.paused_shakes.remove(&key).is_some() {
            return Value::Null;
        }
        if op == "open" {
            let Some(request) = serde_json::from_str::<Request>(options)
                .ok()
                .filter(Request::valid)
            else {
                return json!({"error":"E_INVALID_ARG"});
            };
            let shake = if request.kind == Kind::Shake {
                self.paused_shakes.remove(&key).unwrap_or_default()
            } else {
                Shake::default()
            };
            if self.keys.len() + self.paused_shakes.len() >= 32 {
                return json!({"error":"E_QUOTA"});
            }
            let kind = request.kind.source();
            if !hub.sources.contains_key(&kind) || !hub.capabilities.contains(&request.kind) {
                return json!({"error":"E_NOT_SUPPORTED"});
            }
            #[cfg(any(test, feature = "fake"))]
            if hub.denied.contains(&request.kind) {
                return json!({"error":"E_PERMISSION_DENIED"});
            }
            let turns = if request.on_screen() { turns } else { 0 };
            let key = id();
            hub.leases
                .insert(key, Lease::new(request, turns, shake, now));
            self.keys.push(key);
            hub.balance(kind);
            return json!({"key":key,"pending":true});
        }
        let Some(at) = self.keys.iter().position(|k| *k == key) else {
            return json!({"error":"E_INVALID_STATE"});
        };
        if op == "suspend" || op == "close" {
            if op == "suspend" && hub.leases[&key].request.kind == Kind::Shake {
                self.paused_shakes
                    .insert(key, hub.leases[&key].shake.paused());
            }
            self.keys.swap_remove(at);
            hub.remove(key);
            return Value::Null;
        }
        if op != "poll" {
            return json!({"error":"E_INVALID_ARG"});
        }
        let l = &hub.leases[&key];
        if let Some(code) = l.failure {
            return json!({"error":code});
        }
        let source = &hub.sources[&l.request.kind.source()];
        if source
            .pending
            .is_some_and(|t| t.elapsed() >= std::time::Duration::from_secs(5))
        {
            return json!({"error":"E_IO"});
        }
        if !source.ready {
            return json!({"pending":true});
        }
        let (last, offset, tracks) = (source.last, hub.offset, hub.tracks);
        let l = hub.leases.get_mut(&key).unwrap();
        if l.request.on_screen() && l.turns != turns {
            l.restart();
            l.turns = turns;
            // A reading in the old axes would be wrong now. A record of the past is not.
            if !l.request.buffered {
                l.candidate = None;
                l.seen = None;
                l.due = 0.;
                if let Some((time, raw)) = last {
                    l.push(time, raw, now, offset, tracks);
                }
            }
        }
        let samples = l.take(now);
        json!({"samples":samples,"pending":samples.is_empty() && l.stalled(now)})
    }
}

#[cfg(test)]
mod tests;
