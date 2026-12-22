//! An `AudioParam`'s automation timeline, computed as the Web Audio spec does. The same type runs
//! twice: on the View worker, so `value` answers at `currentTime`, and on the audio thread, which
//! renders it.
use super::render::QUANTUM;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Set,
    Linear,
    Exponential,
    /// `setTargetAtTime`'s time constant.
    Target(f64),
    /// `setValueCurveAtTime`'s values and duration.
    Curve(Arc<[f32]>, f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub kind: Kind,
    pub time: f64,
    pub value: f32,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub default: f32,
    pub min: f32,
    pub max: f32,
    /// The value with no event in effect: the default, or the last one an event left.
    intrinsic: f32,
    events: Vec<Event>,
    /// The audio-rate input `connect(param)` sums in this quantum, while `modulated`.
    pub input: Option<Box<[f32; QUANTUM]>>,
    pub modulated: bool,
}

/// Where a ramp after a `setTarget` starts: the target's value at the ramp's start.
fn target_value(v0: f32, target: f32, t0: f64, tc: f64, t: f64) -> f32 {
    if tc <= 0.0 {
        return target;
    }
    target + (v0 - target) * (-(t - t0) / tc).exp() as f32
}

fn curve_value(curve: &[f32], t0: f64, duration: f64, t: f64) -> f32 {
    let n = curve.len();
    if n == 0 {
        return 0.0;
    }
    if t >= t0 + duration || n == 1 {
        return curve[n - 1];
    }
    let k = ((n - 1) as f64) * (t - t0) / duration;
    let index = k.floor().max(0.0) as usize;
    if index + 1 >= n {
        return curve[n - 1];
    }
    let frac = (k - index as f64) as f32;
    curve[index] + (curve[index + 1] - curve[index]) * frac
}

impl Param {
    pub fn new(default: f32, min: f32, max: f32) -> Self {
        Self {
            default,
            min,
            max,
            intrinsic: default,
            events: Vec::with_capacity(8),
            input: None,
            modulated: false,
        }
    }

    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// Inserts after events at the same time, as the spec orders them. A curve overlapping
    /// another event is refused by the caller first.
    pub fn insert(&mut self, event: Event) {
        let at = self.events.partition_point(|e| e.time <= event.time);
        // Ramps of the same kind at the same time replace each other.
        if at > 0 {
            let same = &self.events[at - 1];
            if same.time == event.time
                && std::mem::discriminant(&same.kind) == std::mem::discriminant(&event.kind)
            {
                self.events[at - 1] = event;
                return;
            }
        }
        self.events.insert(at, event);
    }

    /// Whether a curve from `time` for `duration` overlaps an event, or an event at `time`
    /// falls inside a curve: both are `NotSupportedError` in the spec.
    pub fn overlaps_curve(&self, time: f64, duration: Option<f64>) -> bool {
        self.events.iter().any(|e| match (&e.kind, duration) {
            (Kind::Curve(_, d), _) if time > e.time && time < e.time + d => true,
            (_, Some(d)) => e.time > time && e.time < time + d,
            _ => false,
        })
    }

    pub fn cancel(&mut self, time: f64) {
        self.events.retain(|e| e.time < time);
    }

    /// `cancelAndHoldAtTime`: the value at `time` holds from then on.
    pub fn cancel_and_hold(&mut self, time: f64) {
        let held = self.value_at(time);
        let next = self.events.partition_point(|e| e.time <= time);
        // A ramp in progress ends at `time` with the value it had reached.
        if let Some(e) = self.events.get(next)
            && matches!(e.kind, Kind::Linear | Kind::Exponential)
        {
            let kind = e.kind.clone();
            self.events.truncate(next);
            self.events.push(Event {
                kind,
                time,
                value: held,
            });
            return;
        }
        self.events.truncate(next);
        if let Some(last) = self.events.last_mut() {
            match last.kind {
                Kind::Target(_) => {
                    self.events.push(Event {
                        kind: Kind::Set,
                        time,
                        value: held,
                    });
                }
                Kind::Curve(ref values, duration) if time < last.time + duration => {
                    // The curve shortens to end at `time` on the value it had reached.
                    let take = (((values.len() - 1) as f64) * (time - last.time) / duration).ceil()
                        as usize
                        + 1;
                    let mut kept: Vec<f32> = values[..take.min(values.len())].to_vec();
                    if let Some(end) = kept.last_mut() {
                        *end = held;
                    }
                    let start = last.time;
                    *last = Event {
                        kind: Kind::Curve(kept.into(), time - start),
                        time: start,
                        value: held,
                    };
                }
                _ => {}
            }
        }
    }

    /// Drops events wholly in the past at `now`, keeping the one in effect and the one a ramp
    /// still needs. Keeps the timeline short on a long-lived param.
    pub fn prune(&mut self, now: f64) {
        let mut drop = 0;
        // `current` stops mattering once the next event has begun: the value just before the next
        // one becomes the intrinsic value a target or a later ramp starts from.
        while drop + 1 < self.events.len() && self.events[drop + 1].time <= now {
            drop += 1;
        }
        if drop > 0 {
            self.intrinsic = self.value_at_inner(self.events[drop].time, drop);
            self.events.drain(..drop);
        }
    }

    /// The value and time an event at `index` starts the next one from.
    fn start_of(&self, index: usize, until: f64) -> (f64, f32) {
        let e = &self.events[index];
        match &e.kind {
            Kind::Target(tc) => {
                let v0 = if index == 0 {
                    self.intrinsic
                } else {
                    self.value_before(index)
                };
                (until, target_value(v0, e.value, e.time, *tc, until))
            }
            Kind::Curve(values, duration) => {
                (e.time + duration, values.last().copied().unwrap_or(e.value))
            }
            _ => (e.time, e.value),
        }
    }

    /// The value just before event `index` began.
    fn value_before(&self, index: usize) -> f32 {
        if index == 0 {
            return self.intrinsic;
        }
        self.value_at_inner(self.events[index].time, index)
    }

    /// The value at `t`. A connected input adds its mean over the quantum: params read once a
    /// quantum follow it per quantum.
    pub fn value_at(&self, t: f64) -> f32 {
        let offset = match (&self.input, self.modulated) {
            (Some(input), true) => input.iter().sum::<f32>() / QUANTUM as f32,
            _ => 0.0,
        };
        self.clamp(self.timeline_at(t) + offset)
    }

    fn timeline_at(&self, t: f64) -> f32 {
        let next = self.events.partition_point(|e| e.time <= t);
        self.value_at_inner(t, next)
    }

    fn clamp(&self, value: f32) -> f32 {
        if value.is_nan() {
            self.default
        } else {
            value.clamp(self.min, self.max)
        }
    }

    /// The value at `t`, where `next` is the first event after `t`.
    fn value_at_inner(&self, t: f64, next: usize) -> f32 {
        // A ramp toward the next event is in progress.
        if let Some(e2) = self.events.get(next)
            && matches!(e2.kind, Kind::Linear | Kind::Exponential)
        {
            let (t0, v0) = if next == 0 {
                (f64::NEG_INFINITY, self.intrinsic)
            } else {
                self.start_of(next - 1, t)
            };
            if next == 0 || t0 >= e2.time {
                // A ramp with nothing before it starts from the intrinsic value at once.
                return if next == 0 { self.intrinsic } else { v0 };
            }
            let span = e2.time - t0;
            let x = ((t - t0) / span).clamp(0.0, 1.0);
            return match e2.kind {
                Kind::Linear => v0 + (e2.value - v0) * x as f32,
                _ => {
                    if v0 == 0.0 || (v0 > 0.0) != (e2.value > 0.0) {
                        v0
                    } else {
                        v0 * ((e2.value / v0) as f64).powf(x) as f32
                    }
                }
            };
        }
        if next == 0 {
            return self.intrinsic;
        }
        let e = &self.events[next - 1];
        match &e.kind {
            Kind::Set | Kind::Linear | Kind::Exponential => e.value,
            Kind::Target(tc) => target_value(self.value_before(next - 1), e.value, e.time, *tc, t),
            Kind::Curve(values, duration) => curve_value(values, e.time, *duration, t),
        }
    }

    /// One value per frame of a quantum starting at `t0`, `rate` frames a second; a connected
    /// input adds sample by sample.
    pub fn fill(&self, t0: f64, rate: f64, out: &mut [f32]) {
        if self.is_constant_after(t0) {
            out.fill(self.timeline_at(t0));
        } else {
            for (i, slot) in out.iter_mut().enumerate() {
                *slot = self.timeline_at(t0 + i as f64 / rate);
            }
        }
        if let (Some(input), true) = (&self.input, self.modulated) {
            for (slot, add) in out.iter_mut().zip(input.iter()) {
                *slot += add;
            }
        }
        for slot in out.iter_mut() {
            *slot = self.clamp(*slot);
        }
    }

    /// Sets the value now: what assigning `value` does.
    pub fn set_intrinsic(&mut self, value: f32) {
        self.intrinsic = value;
    }

    /// No event changes the value from `t` on.
    pub fn is_constant_after(&self, t: f64) -> bool {
        match self.events.last() {
            None => true,
            Some(last) => match &last.kind {
                Kind::Target(_) => false,
                Kind::Curve(_, duration) => last.time + duration <= t,
                _ => last.time <= t,
            },
        }
    }
}
