//! A context's node graph as the audio thread renders it: one 128-frame quantum at a time,
//! pulled from the destination. Nodes arrive built from the View worker; nothing here builds one.
use super::param::{Event, Param};
use std::f64::consts::PI;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

pub const QUANTUM: usize = 128;
pub const DESTINATION: u32 = 0;
/// The id `AudioListener`'s params answer to.
pub const LISTENER: u32 = 1;

/// One quantum of one or two channels.
#[derive(Clone)]
pub struct Bus {
    pub channels: usize,
    pub data: [[f32; QUANTUM]; 2],
}

impl Default for Bus {
    fn default() -> Self {
        Self {
            channels: 1,
            data: [[0.0; QUANTUM]; 2],
        }
    }
}

impl Bus {
    pub fn clear(&mut self, channels: usize) {
        self.channels = channels;
        self.data[0].fill(0.0);
        self.data[1].fill(0.0);
    }

    /// Adds `other` with the spec's speaker up- and down-mix.
    pub fn mix(&mut self, other: &Bus) {
        match (self.channels, other.channels) {
            (2, 1) => {
                for i in 0..QUANTUM {
                    self.data[0][i] += other.data[0][i];
                    self.data[1][i] += other.data[0][i];
                }
            }
            (1, 2) => {
                for i in 0..QUANTUM {
                    self.data[0][i] += 0.5 * (other.data[0][i] + other.data[1][i]);
                }
            }
            (n, _) => {
                for c in 0..n {
                    for i in 0..QUANTUM {
                        self.data[c][i] += other.data[c][i];
                    }
                }
            }
        }
    }
}

/// Decoded or written samples, behind the opaque `AudioBuffer`.
pub enum Samples {
    /// Decoded files: interleaved, half the bytes of float.
    I16(Box<[i16]>),
    /// Made with `createBuffer` / `new AudioBuffer` and written from JS: planar.
    F32(Vec<Box<[f32]>>),
}

pub struct BufferData {
    pub rate: f64,
    pub length: usize,
    pub channels: usize,
    pub samples: Samples,
}

impl BufferData {
    #[inline]
    pub fn sample(&self, channel: usize, frame: usize) -> f32 {
        match &self.samples {
            Samples::I16(data) => data[frame * self.channels + channel] as f32 / 32768.0,
            Samples::F32(planes) => planes[channel][frame],
        }
    }

    pub fn bytes(&self) -> usize {
        match &self.samples {
            Samples::I16(data) => data.len() * 2,
            Samples::F32(planes) => planes.iter().map(|p| p.len() * 4).sum(),
        }
    }

    pub fn channel(&self, channel: usize) -> Vec<f32> {
        (0..self.length).map(|i| self.sample(channel, i)).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wave {
    Sine,
    Square,
    Sawtooth,
    Triangle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    Lowpass,
    Highpass,
    Bandpass,
    Lowshelf,
    Highshelf,
    Peaking,
    Notch,
    Allpass,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distance {
    Linear,
    Inverse,
    Exponential,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Play {
    #[default]
    Unstarted,
    Scheduled,
    Ended,
}

/// When a scheduled source plays, in context seconds and buffer seconds.
#[derive(Clone, Debug, Default)]
pub struct Schedule {
    pub play: Play,
    pub start: f64,
    pub offset: f64,
    pub duration: Option<f64>,
    pub stop: Option<f64>,
    /// Set by `start()`: when JS asked, for the first-sound latency a dev session logs.
    pub issued: Option<Instant>,
}

pub struct Source {
    pub schedule: Schedule,
    pub buffer: Option<Arc<BufferData>>,
    pub looping: bool,
    pub loop_start: f64,
    pub loop_end: f64,
    pub rate: Param,
    pub detune: Param,
    /// Playhead in buffer frames, and buffer seconds played (for `duration`).
    position: f64,
    played: f64,
    begun: bool,
}

impl Source {
    pub fn new() -> Self {
        Self {
            schedule: Schedule::default(),
            buffer: None,
            looping: false,
            loop_start: 0.0,
            loop_end: 0.0,
            rate: Param::new(1.0, -3.4028235e38, 3.4028235e38),
            detune: Param::new(0.0, -3.4028235e38, 3.4028235e38),
            position: 0.0,
            played: 0.0,
            begun: false,
        }
    }
}

pub struct Oscillator {
    pub schedule: Schedule,
    pub wave: Wave,
    pub frequency: Param,
    pub detune: Param,
    pub(super) phase: f64,
}

impl Default for Source {
    fn default() -> Self {
        Self::new()
    }
}

impl Oscillator {
    pub fn new(rate: f64) -> Self {
        let nyquist = (rate / 2.0) as f32;
        Self {
            schedule: Schedule::default(),
            wave: Wave::Sine,
            frequency: Param::new(440.0, -nyquist, nyquist),
            detune: Param::new(0.0, -153600.0, 153600.0),
            phase: 0.0,
        }
    }
}

pub struct Biquad {
    pub filter: Filter,
    pub frequency: Param,
    pub detune: Param,
    pub q: Param,
    pub gain: Param,
    state: [[f64; 4]; 2],
}

impl Biquad {
    pub fn new(rate: f64) -> Self {
        let nyquist = (rate / 2.0) as f32;
        Self {
            filter: Filter::Lowpass,
            frequency: Param::new(350.0, 0.0, nyquist),
            detune: Param::new(0.0, -153600.0, 153600.0),
            q: Param::new(1.0, -3.4028235e38, 3.4028235e38),
            gain: Param::new(0.0, -3.4028235e38, 1541.0),
            state: [[0.0; 4]; 2],
        }
    }

    /// `[b0, b1, b2, a1, a2]` normalised by `a0`, from the spec's formulas.
    pub fn coefficients(&self, t: f64, rate: f64) -> [f64; 5] {
        let nyquist = rate / 2.0;
        let f0 = (self.frequency.value_at(t) as f64
            * 2f64.powf(self.detune.value_at(t) as f64 / 1200.0))
        .clamp(0.0, nyquist);
        let q = self.q.value_at(t) as f64;
        let g = self.gain.value_at(t) as f64;
        coefficients(self.filter, f0 / nyquist, q, g)
    }
}

/// Coefficients for a normalised frequency (`f0 / nyquist`, 0..=1), with the spec's edge cases.
pub fn coefficients(filter: Filter, f: f64, q: f64, g: f64) -> [f64; 5] {
    let a = 10f64.powf(g / 40.0);
    let pass = [1.0, 0.0, 0.0, 0.0, 0.0];
    let zero = [0.0, 0.0, 0.0, 0.0, 0.0];
    let gain = |k: f64| [k, 0.0, 0.0, 0.0, 0.0];
    match filter {
        Filter::Lowpass if f >= 1.0 => return pass,
        Filter::Lowpass if f <= 0.0 => return zero,
        Filter::Highpass if f >= 1.0 => return zero,
        Filter::Highpass if f <= 0.0 => return pass,
        Filter::Bandpass | Filter::Notch | Filter::Allpass | Filter::Peaking
            if f <= 0.0 || f >= 1.0 =>
        {
            return match filter {
                Filter::Bandpass => zero,
                _ => pass,
            };
        }
        Filter::Bandpass | Filter::Notch | Filter::Allpass | Filter::Peaking if q <= 0.0 => {
            return match filter {
                Filter::Bandpass => pass,
                Filter::Notch => zero,
                Filter::Allpass => gain(-1.0),
                _ => gain(a * a),
            };
        }
        Filter::Lowshelf if f >= 1.0 => return gain(a * a),
        Filter::Lowshelf if f <= 0.0 => return pass,
        Filter::Highshelf if f >= 1.0 => return pass,
        Filter::Highshelf if f <= 0.0 => return gain(a * a),
        _ => {}
    }
    let w0 = PI * f;
    let (sin, cos) = w0.sin_cos();
    let alpha_q = sin / (2.0 * q);
    let alpha_q_db = sin / (2.0 * 10f64.powf(q / 20.0));
    // The shelf slope S is 1: sqrt((A + 1/A)(1/S - 1) + 2) is sqrt(2).
    let alpha_s = sin / 2.0 * std::f64::consts::SQRT_2;
    let sa = 2.0 * alpha_s * a.sqrt();
    let (b0, b1, b2, a0, a1, a2) = match filter {
        Filter::Lowpass => (
            (1.0 - cos) / 2.0,
            1.0 - cos,
            (1.0 - cos) / 2.0,
            1.0 + alpha_q_db,
            -2.0 * cos,
            1.0 - alpha_q_db,
        ),
        Filter::Highpass => (
            (1.0 + cos) / 2.0,
            -(1.0 + cos),
            (1.0 + cos) / 2.0,
            1.0 + alpha_q_db,
            -2.0 * cos,
            1.0 - alpha_q_db,
        ),
        Filter::Bandpass => (
            alpha_q,
            0.0,
            -alpha_q,
            1.0 + alpha_q,
            -2.0 * cos,
            1.0 - alpha_q,
        ),
        Filter::Notch => (
            1.0,
            -2.0 * cos,
            1.0,
            1.0 + alpha_q,
            -2.0 * cos,
            1.0 - alpha_q,
        ),
        Filter::Allpass => (
            1.0 - alpha_q,
            -2.0 * cos,
            1.0 + alpha_q,
            1.0 + alpha_q,
            -2.0 * cos,
            1.0 - alpha_q,
        ),
        Filter::Peaking => (
            1.0 + alpha_q * a,
            -2.0 * cos,
            1.0 - alpha_q * a,
            1.0 + alpha_q / a,
            -2.0 * cos,
            1.0 - alpha_q / a,
        ),
        Filter::Lowshelf => (
            a * ((a + 1.0) - (a - 1.0) * cos + sa),
            2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
            a * ((a + 1.0) - (a - 1.0) * cos - sa),
            (a + 1.0) + (a - 1.0) * cos + sa,
            -2.0 * ((a - 1.0) + (a + 1.0) * cos),
            (a + 1.0) + (a - 1.0) * cos - sa,
        ),
        Filter::Highshelf => (
            a * ((a + 1.0) + (a - 1.0) * cos + sa),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
            a * ((a + 1.0) + (a - 1.0) * cos - sa),
            (a + 1.0) - (a - 1.0) * cos + sa,
            2.0 * ((a - 1.0) - (a + 1.0) * cos),
            (a + 1.0) - (a - 1.0) * cos - sa,
        ),
    };
    [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0]
}

pub struct Panner {
    pub distance: Distance,
    pub ref_distance: f64,
    pub max_distance: f64,
    pub rolloff: f64,
    pub cone_inner: f64,
    pub cone_outer: f64,
    pub cone_outer_gain: f64,
    /// positionX/Y/Z, orientationX/Y/Z.
    pub params: [Param; 6],
}

impl Default for Panner {
    fn default() -> Self {
        Self::new()
    }
}

impl Panner {
    pub fn new() -> Self {
        let any = || Param::new(0.0, -3.4028235e38, 3.4028235e38);
        Self {
            distance: Distance::Inverse,
            ref_distance: 1.0,
            max_distance: 10000.0,
            rolloff: 1.0,
            cone_inner: 360.0,
            cone_outer: 360.0,
            cone_outer_gain: 0.0,
            params: [
                any(),
                any(),
                any(),
                Param::new(1.0, -3.4028235e38, 3.4028235e38),
                any(),
                any(),
            ],
        }
    }
}

/// positionX/Y/Z, forwardX/Y/Z, upX/Y/Z.
pub fn listener_params() -> [Param; 9] {
    let at = |v: f32| Param::new(v, -3.4028235e38, 3.4028235e38);
    [
        at(0.0),
        at(0.0),
        at(0.0),
        at(0.0),
        at(0.0),
        at(-1.0),
        at(0.0),
        at(1.0),
        at(0.0),
    ]
}

/// A dynamics compressor: a peak detector, the spec's soft-knee curve, attack and release on the
/// reduction, and the spec's makeup gain. No lookahead, so no added latency.
pub struct Compressor {
    /// Threshold (dB), knee (dB), ratio, attack (s), release (s); k-rate.
    pub params: [Param; 5],
    /// The smoothed gain reduction, in dB (0 or less).
    envelope: f64,
    /// The reduction as JS reads it, the bits of an `f32`.
    pub reduction: Arc<AtomicU32>,
}

impl Compressor {
    pub fn new() -> Self {
        Self {
            params: compressor_params(),
            envelope: 0.0,
            reduction: Arc::new(AtomicU32::new(0)),
        }
    }
}

impl Default for Compressor {
    fn default() -> Self {
        Self::new()
    }
}

/// The compressor's params with their defaults and ranges.
pub fn compressor_params() -> [Param; 5] {
    [
        Param::new(-24.0, -100.0, 0.0),
        Param::new(30.0, 0.0, 40.0),
        Param::new(12.0, 1.0, 20.0),
        Param::new(0.003, 0.0, 1.0),
        Param::new(0.25, 0.0, 1.0),
    ]
}

/// The compression curve: the output level, in dB, for an input level.
pub fn compression_curve(x: f64, threshold: f64, knee: f64, ratio: f64) -> f64 {
    let half = knee / 2.0;
    if x <= threshold - half {
        x
    } else if knee > 0.0 && x < threshold + half {
        x + (1.0 / ratio - 1.0) * (x - threshold + half).powi(2) / (2.0 * knee)
    } else {
        threshold + (x - threshold) / ratio
    }
}

pub enum Kind {
    Destination,
    Compressor(Box<Compressor>),
    Gain(Param),
    StereoPanner(Param),
    Panner(Box<Panner>),
    Biquad(Box<Biquad>),
    Source(Box<Source>),
    Oscillator(Box<Oscillator>),
}

pub struct Node {
    pub kind: Kind,
    pub inputs: Vec<u32>,
    /// Nodes feeding a param: (param index, node).
    pub param_inputs: Vec<(u8, u32)>,
    pub out: Bus,
    stamp: u64,
    /// JS dropped its handle: the node goes once nothing feeds it.
    pub released: bool,
}

impl Node {
    pub fn new(kind: Kind) -> Box<Self> {
        Box::new(Self {
            kind,
            inputs: Vec::with_capacity(8),
            param_inputs: Vec::with_capacity(4),
            out: Bus::default(),
            stamp: 0,
            released: false,
        })
    }

    pub fn param_mut(&mut self, index: u8) -> Option<&mut Param> {
        match (&mut self.kind, index) {
            (Kind::Gain(p) | Kind::StereoPanner(p), 0) => Some(p),
            (Kind::Panner(p), i) if (i as usize) < 6 => Some(&mut p.params[i as usize]),
            (Kind::Biquad(b), 0) => Some(&mut b.frequency),
            (Kind::Biquad(b), 1) => Some(&mut b.detune),
            (Kind::Biquad(b), 2) => Some(&mut b.q),
            (Kind::Biquad(b), 3) => Some(&mut b.gain),
            (Kind::Source(s), 0) => Some(&mut s.rate),
            (Kind::Source(s), 1) => Some(&mut s.detune),
            (Kind::Oscillator(o), 0) => Some(&mut o.frequency),
            (Kind::Oscillator(o), 1) => Some(&mut o.detune),
            (Kind::Compressor(c), i) if (i as usize) < 5 => Some(&mut c.params[i as usize]),
            _ => None,
        }
    }

    pub fn schedule_mut(&mut self) -> Option<&mut Schedule> {
        match &mut self.kind {
            Kind::Source(s) => Some(&mut s.schedule),
            Kind::Oscillator(o) => Some(&mut o.schedule),
            _ => None,
        }
    }

    /// Marks each param modulated while some node feeds it.
    fn sync_modulation(&mut self) {
        for index in 0..6u8 {
            let fed = self.param_inputs.iter().any(|(i, _)| *i == index);
            if let Some(param) = self.param_mut(index) {
                param.modulated = fed && param.input.is_some();
            }
        }
    }

    /// A one-shot source that played out: it goes at once, whatever JS still holds.
    fn ended(&self) -> bool {
        match &self.kind {
            Kind::Source(s) => s.schedule.play == Play::Ended,
            Kind::Oscillator(o) => o.schedule.play == Play::Ended,
            _ => false,
        }
    }

    /// Parked: a node fed by nothing renders nothing; its params keep their timelines.
    fn parked(&self) -> bool {
        self.inputs.is_empty()
            && !matches!(
                self.kind,
                Kind::Destination | Kind::Source(_) | Kind::Oscillator(_)
            )
    }

    /// A source that may still make sound, which keeps it alive without a JS handle.
    fn active(&self) -> bool {
        match &self.kind {
            Kind::Source(s) => s.schedule.play == Play::Scheduled,
            Kind::Oscillator(o) => o.schedule.play == Play::Scheduled,
            _ => false,
        }
    }

    fn params_mut(&mut self) -> impl Iterator<Item = &mut Param> {
        let list: [Option<&mut Param>; 6] = match &mut self.kind {
            Kind::Gain(p) | Kind::StereoPanner(p) => [Some(p), None, None, None, None, None],
            Kind::Panner(p) => {
                let [a, b, c, d, e, f] = &mut p.params;
                [Some(a), Some(b), Some(c), Some(d), Some(e), Some(f)]
            }
            Kind::Biquad(b) => [
                Some(&mut b.frequency),
                Some(&mut b.detune),
                Some(&mut b.q),
                Some(&mut b.gain),
                None,
                None,
            ],
            Kind::Source(s) => [
                Some(&mut s.rate),
                Some(&mut s.detune),
                None,
                None,
                None,
                None,
            ],
            Kind::Oscillator(o) => [
                Some(&mut o.frequency),
                Some(&mut o.detune),
                None,
                None,
                None,
                None,
            ],
            Kind::Compressor(c) => {
                let [a, b, d, e, f] = &mut c.params;
                [Some(a), Some(b), Some(d), Some(e), Some(f), None]
            }
            Kind::Destination => [None, None, None, None, None, None],
        };
        list.into_iter().flatten()
    }
}

/// What the audio thread tells the View worker.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Note {
    Ended(u32),
    /// A source's first sound, so long after JS asked (microseconds).
    FirstSound(u32, u64),
    /// The slot is empty again: the worker may give it to a new node.
    Freed(u32),
}

/// Notes a graph can hold per slot between drains: an end, a first sound and a free.
pub const NOTES_PER_SLOT: usize = 3;

/// A context's graph on the audio thread.
pub struct Graph {
    pub rate: f64,
    pub frame: u64,
    pub nodes: Vec<Option<Box<Node>>>,
    pub listener: [Param; 9],
    /// Reported and not yet handed to the worker; sized so a note is never dropped.
    pub notes: Vec<Note>,
    /// A release, disconnect or end since the last collect.
    dirty: bool,
    stamp: u64,
    scratch: Bus,
}

impl Graph {
    pub fn new(rate: f64, capacity: usize) -> Self {
        let mut nodes: Vec<Option<Box<Node>>> = (0..capacity.max(2)).map(|_| None).collect();
        nodes[DESTINATION as usize] = Some(Node::new(Kind::Destination));
        Self {
            rate,
            frame: 0,
            notes: Vec::with_capacity(nodes.len() * NOTES_PER_SLOT),
            nodes,
            listener: listener_params(),
            dirty: false,
            stamp: 0,
            scratch: Bus::default(),
        }
    }

    pub fn time(&self) -> f64 {
        self.frame as f64 / self.rate
    }

    pub fn node_mut(&mut self, id: u32) -> Option<&mut Node> {
        self.nodes
            .get_mut(id as usize)
            .and_then(|n| n.as_deref_mut())
    }

    pub fn param_mut(&mut self, node: u32, index: u8) -> Option<&mut Param> {
        if node == LISTENER {
            return self.listener.get_mut(index as usize);
        }
        self.node_mut(node)?.param_mut(index)
    }

    pub fn connect(&mut self, from: u32, to: u32) {
        if self.nodes.get(from as usize).is_none_or(Option::is_none) {
            return;
        }
        if let Some(node) = self.node_mut(to)
            && !node.inputs.contains(&from)
        {
            node.inputs.push(from);
        }
    }

    /// `from` feeds param `index` of `to`, summed into `input` (allocated off the audio thread);
    /// returns the buffer when the param already has one or the connection is void.
    pub fn connect_param(
        &mut self,
        from: u32,
        to: u32,
        index: u8,
        input: Box<[f32; QUANTUM]>,
    ) -> Option<Box<[f32; QUANTUM]>> {
        if self.nodes.get(from as usize).is_none_or(Option::is_none) {
            return Some(input);
        }
        let Some(node) = self.node_mut(to) else {
            return Some(input);
        };
        let Some(param) = node.param_mut(index) else {
            return Some(input);
        };
        let spare = match param.input {
            None => {
                param.input = Some(input);
                None
            }
            Some(_) => Some(input),
        };
        if !node.param_inputs.contains(&(index, from)) {
            node.param_inputs.push((index, from));
        }
        node.sync_modulation();
        spare
    }

    pub fn disconnect_param(&mut self, from: u32, to: u32, index: u8) {
        if let Some(node) = self.node_mut(to) {
            node.param_inputs.retain(|edge| *edge != (index, from));
            node.sync_modulation();
        }
    }

    /// Disconnects `from` from `to`, or from every node and param.
    pub fn disconnect(&mut self, from: u32, to: Option<u32>) {
        self.dirty = true;
        for (id, node) in self.nodes.iter_mut().enumerate() {
            if let Some(node) = node {
                if to.is_none_or(|to| to as usize == id) {
                    node.inputs.retain(|input| *input != from);
                }
                if to.is_none() && node.param_inputs.iter().any(|(_, f)| *f == from) {
                    node.param_inputs.retain(|(_, f)| *f != from);
                    node.sync_modulation();
                }
            }
        }
    }

    /// A release: the node may now be collectable.
    pub fn release(&mut self, id: u32) {
        if let Some(node) = self.node_mut(id) {
            node.released = true;
            self.dirty = true;
        }
    }

    /// Renders one quantum into `out` (stereo); what happened in it waits in `notes`.
    pub fn render(&mut self, out: &mut Bus) {
        let mut held = std::mem::take(&mut self.notes);
        let mut ended = false;
        self.render_into(out, &mut |note| {
            ended |= matches!(note, Note::Ended(_));
            if held.len() < held.capacity() {
                held.push(note);
            }
        });
        self.notes = held;
        self.dirty |= ended;
    }

    fn render_into(&mut self, out: &mut Bus, notes: &mut impl FnMut(Note)) {
        self.stamp += 1;
        let t0 = self.time();
        self.pull(DESTINATION, t0, notes);
        let dest = self.nodes[DESTINATION as usize].as_ref().map(|n| &n.out);
        out.clear(2);
        if let Some(dest) = dest {
            out.mix(dest);
        }
        // A source no path reaches still plays, unheard, and ends on time; an oscillator only
        // keeps its schedule, so an unreachable LFO costs nothing.
        let rate = self.rate;
        for id in 0..self.nodes.len() {
            let Some(node) = self.nodes[id].as_deref_mut() else {
                continue;
            };
            if node.stamp == self.stamp || !node.active() {
                continue;
            }
            if let Kind::Oscillator(osc) = &mut node.kind {
                node.stamp = self.stamp;
                tick(&mut osc.schedule, t0, rate, id as u32, notes);
            } else {
                self.pull(id as u32, t0, notes);
            }
        }
        self.frame += QUANTUM as u64;
        let now = self.time();
        for param in self.listener.iter_mut() {
            param.prune(now);
        }
        for node in self.nodes.iter_mut().flatten() {
            for param in node.params_mut() {
                param.prune(now);
            }
        }
    }

    /// Frees ended sources, disconnecting them, and released nodes nothing feeds, then what fed
    /// only them; each freed slot is noted. Returns the nodes freed, for the caller to drop off
    /// the audio thread.
    pub fn collect(&mut self, freed: &mut Vec<Box<Node>>) {
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        loop {
            let mut any = false;
            for id in 2..self.nodes.len() {
                let gone = self.nodes[id].as_ref().is_some_and(|n| {
                    n.ended() || (n.released && !n.active() && n.inputs.is_empty())
                });
                if gone {
                    if freed.len() == freed.capacity() || self.notes.len() == self.notes.capacity()
                    {
                        // Never grows on the audio thread: the slot keeps it until there is room.
                        self.dirty = true;
                        continue;
                    }
                    if let Some(node) = self.nodes[id].take() {
                        freed.push(node);
                        self.notes.push(Note::Freed(id as u32));
                    }
                    for node in self.nodes.iter_mut().flatten() {
                        node.inputs.retain(|input| *input as usize != id);
                        if node.param_inputs.iter().any(|(_, f)| *f as usize == id) {
                            node.param_inputs.retain(|(_, f)| *f as usize != id);
                            node.sync_modulation();
                        }
                    }
                    any = true;
                }
            }
            if !any {
                break;
            }
        }
    }

    fn pull(&mut self, id: u32, t0: f64, notes: &mut impl FnMut(Note)) {
        // Taken while it renders: a cycle reaching it again hears silence.
        let Some(mut node) = self.nodes.get_mut(id as usize).and_then(Option::take) else {
            return;
        };
        if node.stamp == self.stamp {
            self.nodes[id as usize] = Some(node);
            return;
        }
        node.stamp = self.stamp;
        if node.parked() {
            node.out.clear(1);
            self.nodes[id as usize] = Some(node);
            return;
        }
        // Inputs, summed with the channel count the node computes from them.
        let mut channels = 0;
        for &input in node.inputs.iter() {
            self.pull(input, t0, notes);
            if let Some(Some(n)) = self.nodes.get(input as usize) {
                channels = channels.max(n.out.channels);
            }
        }
        // Param inputs, each mixed down to mono and summed into its param; before the scratch bus
        // is filled, as pulling a node reuses it.
        if !node.param_inputs.is_empty() {
            for &(_, from) in &node.param_inputs {
                self.pull(from, t0, notes);
            }
            for param in node.params_mut() {
                if let (true, Some(input)) = (param.modulated, &mut param.input) {
                    input.fill(0.0);
                }
            }
            for k in 0..node.param_inputs.len() {
                let (index, from) = node.param_inputs[k];
                let (Some(Some(source)), Some(param)) =
                    (self.nodes.get(from as usize), node.param_mut(index))
                else {
                    continue;
                };
                let Some(input) = &mut param.input else {
                    continue;
                };
                let bus = &source.out;
                if bus.channels >= 2 {
                    for ((o, l), r) in input.iter_mut().zip(&bus.data[0]).zip(&bus.data[1]) {
                        *o += (l + r) * 0.5;
                    }
                } else {
                    for (o, m) in input.iter_mut().zip(&bus.data[0]) {
                        *o += m;
                    }
                }
            }
        }
        let forced = match node.kind {
            Kind::Destination | Kind::StereoPanner(_) | Kind::Panner(_) => Some(2),
            _ => None,
        };
        let input_channels = match node.kind {
            // Panners take one or two channels in and always put two out.
            Kind::StereoPanner(_) | Kind::Panner(_) => channels.clamp(1, 2),
            Kind::Destination => 2,
            _ => channels.max(1),
        };
        self.scratch.clear(input_channels);
        for &input in node.inputs.iter() {
            if let Some(Some(n)) = self.nodes.get(input as usize) {
                self.scratch.mix(&n.out);
            }
        }
        let rate = self.rate;
        let listener = &self.listener;
        let input = &self.scratch;
        let out = &mut node.out;
        match &mut node.kind {
            Kind::Destination => {
                out.clone_from(input);
            }
            Kind::Gain(gain) => {
                let mut values = [0.0f32; QUANTUM];
                gain.fill(t0, rate, &mut values);
                out.channels = input.channels;
                for c in 0..input.channels {
                    for ((o, s), v) in out.data[c].iter_mut().zip(&input.data[c]).zip(&values) {
                        *o = s * v;
                    }
                }
            }
            Kind::StereoPanner(pan) => {
                let mut values = [0.0f32; QUANTUM];
                pan.fill(t0, rate, &mut values);
                out.channels = 2;
                for (i, value) in values.iter().enumerate() {
                    let p = value.clamp(-1.0, 1.0) as f64;
                    let (l, r) = stereo_pan(input, i, p);
                    out.data[0][i] = l;
                    out.data[1][i] = r;
                }
            }
            Kind::Panner(panner) => {
                let start = panner_gains(panner, listener, t0, input.channels);
                let end =
                    panner_gains(panner, listener, t0 + QUANTUM as f64 / rate, input.channels);
                out.channels = 2;
                for i in 0..QUANTUM {
                    // Gains move across the quantum, so a moving source does not step.
                    let x = i as f64 / QUANTUM as f64;
                    let az = start.0 + (end.0 - start.0) * x;
                    let g = start.1 + (end.1 - start.1) * x;
                    let (l, r) = equal_power(input, i, az, input.channels);
                    out.data[0][i] = (l as f64 * g) as f32;
                    out.data[1][i] = (r as f64 * g) as f32;
                }
            }
            Kind::Biquad(biquad) => {
                let [b0, b1, b2, a1, a2] = biquad.coefficients(t0, rate);
                out.channels = input.channels;
                for c in 0..input.channels {
                    let [x1, x2, y1, y2] = &mut biquad.state[c];
                    for i in 0..QUANTUM {
                        let x = input.data[c][i] as f64;
                        let y = b0 * x + b1 * *x1 + b2 * *x2 - a1 * *y1 - a2 * *y2;
                        *x2 = *x1;
                        *x1 = x;
                        *y2 = *y1;
                        // Flush denormals.
                        *y1 = if y.abs() < 1e-30 { 0.0 } else { y };
                        out.data[c][i] = y as f32;
                    }
                }
            }
            Kind::Compressor(compressor) => compress(compressor, input, out, t0, rate),
            Kind::Source(source) => render_source(source, out, t0, rate, id, notes),
            Kind::Oscillator(osc) => render_oscillator(osc, out, t0, rate, id, notes),
        }
        let _ = forced;
        self.nodes[id as usize] = Some(node);
    }
}

fn stereo_pan(input: &Bus, i: usize, pan: f64) -> (f32, f32) {
    if input.channels == 1 {
        let x = (pan + 1.0) / 2.0;
        let (gl, gr) = ((x * PI / 2.0).cos(), (x * PI / 2.0).sin());
        let m = input.data[0][i] as f64;
        return ((m * gl) as f32, (m * gr) as f32);
    }
    let (l, r) = (input.data[0][i] as f64, input.data[1][i] as f64);
    if pan <= 0.0 {
        let x = pan + 1.0;
        let (gl, gr) = ((x * PI / 2.0).cos(), (x * PI / 2.0).sin());
        ((l + r * gl) as f32, (r * gr) as f32)
    } else {
        let x = pan;
        let (gl, gr) = ((x * PI / 2.0).cos(), (x * PI / 2.0).sin());
        ((l * gl) as f32, (r + l * gr) as f32)
    }
}

/// The spec's equal-power panning at `azimuth` degrees.
fn equal_power(input: &Bus, i: usize, azimuth: f64, channels: usize) -> (f32, f32) {
    let mut az = azimuth.clamp(-180.0, 180.0);
    if az < -90.0 {
        az = -180.0 - az;
    } else if az > 90.0 {
        az = 180.0 - az;
    }
    if channels == 1 {
        let x = (az + 90.0) / 180.0;
        let m = input.data[0][i] as f64;
        return (
            (m * (x * PI / 2.0).cos()) as f32,
            (m * (x * PI / 2.0).sin()) as f32,
        );
    }
    let (l, r) = (input.data[0][i] as f64, input.data[1][i] as f64);
    if az <= 0.0 {
        let x = (az + 90.0) / 90.0;
        let (gl, gr) = ((x * PI / 2.0).cos(), (x * PI / 2.0).sin());
        ((l + r * gl) as f32, (r * gr) as f32)
    } else {
        let x = az / 90.0;
        let (gl, gr) = ((x * PI / 2.0).cos(), (x * PI / 2.0).sin());
        ((l * gl) as f32, (r + l * gr) as f32)
    }
}

type V3 = [f64; 3];
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: V3) -> V3 {
    let n = norm(a);
    if n == 0.0 {
        a
    } else {
        [a[0] / n, a[1] / n, a[2] / n]
    }
}

/// `(azimuth, distance gain × cone gain)` at `t`.
pub fn panner_gains(
    panner: &Panner,
    listener: &[Param; 9],
    t: f64,
    _channels: usize,
) -> (f64, f64) {
    let at = |p: &Param| p.value_at(t) as f64;
    let source = [
        at(&panner.params[0]),
        at(&panner.params[1]),
        at(&panner.params[2]),
    ];
    let orientation = [
        at(&panner.params[3]),
        at(&panner.params[4]),
        at(&panner.params[5]),
    ];
    let position = [at(&listener[0]), at(&listener[1]), at(&listener[2])];
    let forward = [at(&listener[3]), at(&listener[4]), at(&listener[5])];
    let up = [at(&listener[6]), at(&listener[7]), at(&listener[8])];
    let azimuth = azimuth(source, position, forward, up);
    let distance = norm(sub(source, position));
    (
        azimuth,
        distance_gain(panner, distance) * cone_gain(panner, source, orientation, position),
    )
}

pub fn azimuth(source: V3, listener: V3, forward: V3, up: V3) -> f64 {
    let to_source = sub(source, listener);
    if norm(to_source) == 0.0 {
        return 0.0;
    }
    let to_source = unit(to_source);
    let right = unit(cross(forward, up));
    let forward = unit(forward);
    let up = cross(right, forward);
    let projection = dot(to_source, up);
    let projected = unit(sub(
        to_source,
        [up[0] * projection, up[1] * projection, up[2] * projection],
    ));
    let mut az = dot(projected, right).clamp(-1.0, 1.0).acos().to_degrees();
    if dot(projected, forward) < 0.0 {
        az = 360.0 - az;
    }
    if (0.0..=270.0).contains(&az) {
        90.0 - az
    } else {
        450.0 - az
    }
}

pub fn distance_gain(panner: &Panner, distance: f64) -> f64 {
    let reference = panner.ref_distance;
    let rolloff = panner.rolloff;
    match panner.distance {
        Distance::Linear => {
            let max = panner.max_distance;
            let d = distance.clamp(reference.min(max), reference.max(max));
            if max == reference {
                return 1.0 - rolloff.min(1.0);
            }
            1.0 - rolloff.min(1.0) * (d - reference) / (max - reference)
        }
        Distance::Inverse => {
            let d = distance.max(reference);
            if reference == 0.0 && rolloff == 0.0 {
                return 1.0;
            }
            reference / (reference + rolloff * (d - reference))
        }
        Distance::Exponential => {
            let d = distance.max(reference);
            if reference == 0.0 {
                return 0.0;
            }
            (d / reference).powf(-rolloff)
        }
    }
}

fn cone_gain(panner: &Panner, source: V3, orientation: V3, listener: V3) -> f64 {
    if norm(orientation) == 0.0 || (panner.cone_inner == 360.0 && panner.cone_outer == 360.0) {
        return 1.0;
    }
    let to_listener = unit(sub(listener, source));
    let angle = dot(to_listener, unit(orientation))
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees()
        .abs();
    let (inner, outer) = (panner.cone_inner.abs() / 2.0, panner.cone_outer.abs() / 2.0);
    if angle <= inner {
        1.0
    } else if angle >= outer {
        panner.cone_outer_gain
    } else {
        let x = (angle - inner) / (outer - inner);
        1.0 + (panner.cone_outer_gain - 1.0) * x
    }
}

/// The frame within this quantum a time falls at, if it does.
fn frame_of(t: f64, t0: f64, rate: f64) -> f64 {
    // Within a millionth of a frame is on the frame: times arrive as seconds.
    ((t - t0) * rate - 1e-6).ceil()
}

fn render_source(
    source: &mut Source,
    out: &mut Bus,
    t0: f64,
    rate: f64,
    id: u32,
    notes: &mut impl FnMut(Note),
) {
    let channels = source.buffer.as_ref().map_or(1, |b| b.channels.clamp(1, 2));
    out.clear(channels);
    let schedule = &mut source.schedule;
    if schedule.play != Play::Scheduled {
        return;
    }
    let first = frame_of(schedule.start, t0, rate).max(0.0);
    if first >= QUANTUM as f64 {
        return;
    }
    let stop = schedule
        .stop
        .map_or(f64::INFINITY, |t| frame_of(t, t0, rate));
    let Some(buffer) = source.buffer.clone() else {
        // Playing nothing until stopped.
        if stop <= QUANTUM as f64 {
            schedule.play = Play::Ended;
            notes(Note::Ended(id));
        }
        return;
    };
    // k-rate, as the spec has them on this node.
    let speed =
        source.rate.value_at(t0) as f64 * 2f64.powf(source.detune.value_at(t0) as f64 / 1200.0);
    let step = speed * buffer.rate / rate;
    let length = buffer.length as f64;
    let (mut loop_start, mut loop_end) = (0.0, length);
    if source.looping
        && source.loop_start >= 0.0
        && source.loop_end > 0.0
        && source.loop_start < source.loop_end
    {
        loop_start = (source.loop_start * buffer.rate).min(length);
        loop_end = (source.loop_end * buffer.rate).min(length);
    }
    if !source.begun {
        source.begun = true;
        source.position = (schedule.offset * buffer.rate).clamp(0.0, length);
        if source.looping && source.position >= loop_end {
            source.position = loop_start;
        }
        if let Some(issued) = schedule.issued.take() {
            notes(Note::FirstSound(id, issued.elapsed().as_micros() as u64));
        }
    }
    let limit = schedule.duration.map(|d| d * buffer.rate);
    let mut ended = false;
    for i in first as usize..QUANTUM {
        if i as f64 >= stop || limit.is_some_and(|l| source.played >= l) {
            ended = true;
            break;
        }
        let mut position = source.position;
        if source.looping && loop_end > loop_start {
            if position >= loop_end {
                position = loop_start + (position - loop_start) % (loop_end - loop_start);
            }
        } else if position >= length || position < 0.0 {
            ended = true;
            break;
        }
        let index = position.floor() as usize;
        let frac = (position - index as f64) as f32;
        let next = if source.looping && index + 1 >= loop_end as usize && loop_end > loop_start {
            loop_start as usize
        } else {
            index + 1
        };
        for (c, data) in out.data.iter_mut().take(channels).enumerate() {
            let a = buffer.sample(c.min(buffer.channels - 1), index.min(buffer.length - 1));
            let b = if next < buffer.length {
                buffer.sample(c.min(buffer.channels - 1), next)
            } else {
                0.0
            };
            data[i] = a + (b - a) * frac;
        }
        source.position = position + step;
        source.played += step.abs();
    }
    if ended {
        schedule.play = Play::Ended;
        notes(Note::Ended(id));
    }
}

fn render_oscillator(
    osc: &mut Oscillator,
    out: &mut Bus,
    t0: f64,
    rate: f64,
    id: u32,
    notes: &mut impl FnMut(Note),
) {
    out.clear(1);
    let schedule = &mut osc.schedule;
    if schedule.play != Play::Scheduled {
        return;
    }
    let first = frame_of(schedule.start, t0, rate).max(0.0);
    if first >= QUANTUM as f64 {
        return;
    }
    if let Some(issued) = schedule.issued.take() {
        notes(Note::FirstSound(id, issued.elapsed().as_micros() as u64));
    }
    let stop = schedule
        .stop
        .map_or(f64::INFINITY, |t| frame_of(t, t0, rate));
    let mut freq = [0.0f32; QUANTUM];
    let mut detune = [0.0f32; QUANTUM];
    osc.frequency.fill(t0, rate, &mut freq);
    osc.detune.fill(t0, rate, &mut detune);
    for i in first as usize..QUANTUM {
        if i as f64 >= stop {
            schedule.play = Play::Ended;
            notes(Note::Ended(id));
            return;
        }
        let f = freq[i] as f64 * 2f64.powf(detune[i] as f64 / 1200.0);
        let dt = (f / rate).clamp(-0.5, 0.5);
        let p = osc.phase;
        let value = match osc.wave {
            Wave::Sine => (2.0 * PI * p).sin(),
            // PolyBLEP keeps the edges from aliasing loudly.
            Wave::Square => {
                let v = if p < 0.5 { 1.0 } else { -1.0 };
                v + blep(p, dt.abs()) - blep((p + 0.5).fract(), dt.abs())
            }
            Wave::Sawtooth => 2.0 * ((p + 0.5).fract()) - 1.0 - blep((p + 0.5).fract(), dt.abs()),
            Wave::Triangle => {
                if p < 0.25 {
                    4.0 * p
                } else if p < 0.75 {
                    2.0 - 4.0 * p
                } else {
                    4.0 * p - 4.0
                }
            }
        };
        out.data[0][i] = value as f32;
        osc.phase = (p + dt).rem_euclid(1.0);
    }
}

fn compress(c: &mut Compressor, input: &Bus, out: &mut Bus, t0: f64, rate: f64) {
    let [threshold, knee, ratio, attack, release] =
        c.params.each_ref().map(|p| p.value_at(t0) as f64);
    let coefficient = |time: f64| {
        if time <= 0.0 {
            0.0
        } else {
            (-1.0 / (time * rate)).exp()
        }
    };
    let (attack, release) = (coefficient(attack), coefficient(release));
    // The spec's makeup: (1 / the curve's gain at 0 dBFS) ^ 0.6.
    let makeup = -0.6 * compression_curve(0.0, threshold, knee, ratio);
    out.channels = input.channels;
    for i in 0..QUANTUM {
        let peak = (0..input.channels)
            .map(|ch| input.data[ch][i].abs())
            .fold(0.0f32, f32::max) as f64;
        let level = if peak > 1e-9 {
            20.0 * peak.log10()
        } else {
            -180.0
        };
        let target = compression_curve(level, threshold, knee, ratio) - level;
        let k = if target < c.envelope { attack } else { release };
        c.envelope = target + (c.envelope - target) * k;
        if c.envelope.abs() < 1e-12 {
            c.envelope = 0.0;
        }
        let gain = 10f64.powf((c.envelope + makeup) / 20.0) as f32;
        for ch in 0..input.channels {
            out.data[ch][i] = input.data[ch][i] * gain;
        }
    }
    c.reduction
        .store((c.envelope as f32).to_bits(), Ordering::Relaxed);
}

/// An unheard oscillator's schedule: its first sound and its end, without rendering.
fn tick(schedule: &mut Schedule, t0: f64, rate: f64, id: u32, notes: &mut impl FnMut(Note)) {
    if schedule.play != Play::Scheduled || frame_of(schedule.start, t0, rate) >= QUANTUM as f64 {
        return;
    }
    if let Some(issued) = schedule.issued.take() {
        notes(Note::FirstSound(id, issued.elapsed().as_micros() as u64));
    }
    if schedule
        .stop
        .is_some_and(|t| frame_of(t, t0, rate) < QUANTUM as f64)
    {
        schedule.play = Play::Ended;
        notes(Note::Ended(id));
    }
}

fn blep(t: f64, dt: f64) -> f64 {
    if dt <= 0.0 {
        0.0
    } else if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

/// Inserts `event` into the param of `node` (or the listener).
pub fn param_event(graph: &mut Graph, node: u32, index: u8, event: Event) {
    if let Some(param) = graph.param_mut(node, index) {
        param.insert(event);
    }
}
