//! A pose in place of the phone's own sensors, for tests and for a desk without a phone. It
//! makes the signals hardware would give, so every kind goes through the same math as on a phone.
//! Development hosts only.
#![cfg_attr(feature = "fake", allow(dead_code))]
use super::*;
use std::time::Duration;

/// How the phone is held, by the edges of its screen as shown now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Pose {
    /// Positive with the top edge raised.
    pub pitch_deg: f64,
    /// Positive with the right edge lowered.
    pub roll_deg: f64,
    /// Where the top edge points, clockwise from magnetic north.
    pub heading_deg: f64,
}

/// A turn takes this long, so the gyroscope sees it.
const TURN_MS: f64 = 200.;
const SHAKE_MS: f64 = 320.;
/// Still after a shake, until the default cooldown is over and the next one counts again.
const REST_MS: f64 = 680.;
/// Each swing of a shake: its strength in m/s² and its length.
const SWING: (f64, f64) = (16., 80.);
const GRAVITY: f64 = 9.80665;

impl Pose {
    fn attitude(self) -> Result<Quaternion, &'static str> {
        let Self {
            pitch_deg,
            roll_deg,
            heading_deg,
        } = self;
        if ![pitch_deg, roll_deg, heading_deg]
            .iter()
            .all(|v| v.is_finite())
            || pitch_deg.abs() + roll_deg.abs() > 90.
        {
            return Err(
                "E_INVALID_ARG: a pose takes finite degrees, pitchDeg and rollDeg together at most 90",
            );
        }
        let (x, y) = (-roll_deg.to_radians().sin(), pitch_deg.to_radians().sin());
        let up = [x, y, (1. - x * x - y * y).max(0.).sqrt()];
        // The top edge along the ground. Upright it has no length there, so take its limit.
        let ahead = unit([-y * x, 1. - y * y, -y * up[2]]).unwrap_or([0., 0., -pitch_deg.signum()]);
        let right = cross(ahead, up);
        let (s, c) = heading_deg.to_radians().sin_cos();
        let north = std::array::from_fn(|i| c * ahead[i] - s * right[i]);
        let east = std::array::from_fn(|i| s * ahead[i] + c * right[i]);
        Ok(from_axes(east, north, up))
    }
}

/// The signals at one instant, in the phone's own axes.
pub(super) struct Frame {
    pub(super) attitude: Quaternion,
    pub(super) rate: Vector,
    pub(super) force: Vector,
    pub(super) field: Vector,
    pub(super) heading_deg: f64,
}

struct Turn {
    from: Quaternion,
    to: Quaternion,
    start: f64,
}
impl Turn {
    fn at(&self, time: f64) -> (Quaternion, Vector) {
        let part = (time - self.start) / TURN_MS;
        if part >= 1. {
            return (self.to, [0.; 3]);
        }
        let [x, y, z, w] = self.from;
        let mut by = product([-x, -y, -z, w], self.to);
        if by[3] < 0. {
            by = by.map(|v| -v);
        }
        let axis = [by[0], by[1], by[2]];
        let sine = dot(axis, axis).sqrt();
        let speed = 2. * sine.atan2(by[3]) / (TURN_MS / 1000.);
        let rate = unit(axis).map_or([0.; 3], |axis| axis.map(|v| v * speed));
        (slerp(self.from, self.to, part.max(0.)), rate)
    }
}

pub(super) struct State {
    /// This host has no sensors and stands for a phone that has all of them.
    phone: bool,
    turn: Option<Turn>,
    shake: Option<f64>,
}
impl State {
    pub(super) const fn new() -> Self {
        Self {
            phone: false,
            turn: None,
            shake: None,
        }
    }
    /// Turn there from the pose at hand, or from lying flat with the top edge to the north.
    pub(super) fn pose(&mut self, pose: Pose, now: f64) -> Result<Duration, &'static str> {
        let to = pose.attitude()?;
        let from = self.turn.as_ref().map_or(FLAT, |turn| turn.at(now).0);
        self.turn = Some(Turn {
            from,
            to,
            start: now,
        });
        Ok(Duration::from_millis(TURN_MS as u64))
    }
    pub(super) fn shake(&mut self, now: f64) -> Duration {
        self.turn.get_or_insert_with(Turn::resting);
        self.shake = Some(now);
        Duration::from_millis((SHAKE_MS + REST_MS) as u64)
    }
    fn reset(&mut self) {
        self.turn = self.phone.then(Turn::resting);
        self.shake = None;
    }
    /// `turns` is how far the screen is turned from the phone's own axes.
    pub(super) fn frame(&self, time: f64, turns: u8) -> Option<Frame> {
        let back = (4 - turns % 4) % 4;
        let (attitude, rate) = self.turn.as_ref()?.at(time);
        let swing = self.shake.map(|start| time - start);
        let swing = match swing.filter(|t| (0. ..SHAKE_MS).contains(t)) {
            Some(t) if ((t / SWING.1) as u32).is_multiple_of(2) => SWING.0,
            Some(_) => -SWING.0,
            None => 0.,
        };
        let attitude = rotate(attitude, back);
        let (north, down) = (north(attitude), down(attitude));
        let swing = project([swing, 0., 0.], back);
        Some(Frame {
            attitude,
            rate: project(rate, back),
            force: std::array::from_fn(|i| swing[i] - GRAVITY * down[i]),
            // About what Central Europe has, in µT.
            field: std::array::from_fn(|i| 30. * north[i] + 35. * down[i]),
            heading_deg: cross(down, north)[1]
                .atan2(north[1])
                .to_degrees()
                .rem_euclid(360.),
        })
    }
}
const FLAT: Quaternion = [0., 0., 0., 1.];
impl Turn {
    fn resting() -> Self {
        Self {
            from: FLAT,
            to: FLAT,
            start: 0.,
        }
    }
}

static STATE: Mutex<State> = Mutex::new(State::new());

fn with_source<T>(f: impl FnOnce(&mut State, f64) -> T) -> Result<T, &'static str> {
    let source = cfg!(feature = "fake")
        || PROBE
            .get()
            .is_some_and(|probe| probe.result.borrow().is_some());
    if !source {
        return Err("E_NOT_SUPPORTED: this host has no sensors to pose; use the Runner or a phone");
    }
    Ok(f(&mut STATE.lock().unwrap(), now_ms()))
}

/// Stand for a phone with every sensor, flat and facing north until posed. Call it before the
/// runtime starts.
pub fn stand_for_phone() {
    let mut state = STATE.lock().unwrap();
    state.phone = true;
    state.reset();
}
/// Hold the phone so until [`reset`]. Returns how long it takes to get there.
pub fn pose(pose: Pose) -> Result<Duration, &'static str> {
    with_source(|state, now| state.pose(pose, now))?
}
/// One shake in the pose at hand. Returns how long it takes, with the rest after it.
pub fn shake() -> Result<Duration, &'static str> {
    with_source(State::shake)
}
/// Back to the phone's own sensors, or to lying flat on a host without any.
pub fn reset() {
    STATE.lock().unwrap().reset();
}

pub(super) fn is_phone() -> bool {
    STATE.lock().unwrap().phone
}
pub(super) fn active() -> bool {
    STATE.lock().unwrap().turn.is_some()
}
pub(super) fn frame(time: f64, turns: u8) -> Option<Frame> {
    STATE.lock().unwrap().frame(time, turns)
}
