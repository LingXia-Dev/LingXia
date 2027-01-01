//! A single device worker owns registrations. Motion, shake and compass share the accelerometer.
use super::*;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod os;
#[cfg(target_os = "android")]
#[path = "android.rs"]
mod os;
#[cfg(target_os = "ios")]
#[path = "ios.rs"]
mod os;
#[cfg(target_env = "ohos")]
#[path = "harmony.rs"]
mod os;
#[cfg(not(any(
    target_os = "windows",
    target_os = "android",
    target_os = "ios",
    target_env = "ohos"
)))]
#[path = "none.rs"]
mod os;

// No platform has all of them.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
enum Input {
    Force = 0,
    Rate = 1,
    Field = 2,
    Rotation = 3,
    /// The system's own fusion of field, force and rate.
    North = 4,
}
#[cfg(any(target_os = "android", target_env = "ohos"))]
const INPUTS: [Input; 5] = [
    Input::Force,
    Input::Rate,
    Input::Field,
    Input::Rotation,
    Input::North,
];
#[cfg(not(any(target_os = "android", target_env = "ohos")))]
const INPUTS: [Input; 4] = [Input::Force, Input::Rate, Input::Field, Input::Rotation];
// Without a backend nothing constructs one.
#[allow(dead_code)]
struct Event {
    input: Input,
    time: f64,
    data: [f64; 4],
    accuracy: Accuracy,
}

pub(super) fn start(
    send: tokio::sync::watch::Sender<Option<SensorHub>>,
    deadline: std::time::Instant,
) {
    let _ = std::thread::Builder::new()
        .name("lx-sensors".into())
        .spawn(move || {
            #[cfg(target_os = "windows")]
            let Ok(_apartment) = os::Apartment::enter() else {
                return;
            };
            #[cfg(target_os = "windows")]
            let (device, available, fast) = os::Device::probe();
            #[cfg(not(target_os = "windows"))]
            let (available, fast) = os::available();
            #[cfg(any(test, feature = "dev"))]
            let (available, fast) = if simulate::is_phone() {
                ([true; 4], true)
            } else {
                (available, fast)
            };
            let kinds = capabilities(available, fast);
            if kinds.is_empty() {
                return;
            }
            #[cfg(not(target_os = "windows"))]
            let device = os::Device::new();
            let (hub, commands) = SensorHub::with_sources(&kinds);
            hub.set_tracks(available[3]);
            if std::time::Instant::now() < deadline && send.send(Some(hub.clone())).is_ok() {
                run(hub, commands, available[3], device);
            }
        });
}

fn capabilities(available: [bool; 4], fast: bool) -> Vec<Kind> {
    let mut kinds = Vec::new();
    if available[0] {
        kinds.extend([Kind::Accelerometer, Kind::Motion]);
        if fast {
            kinds.push(Kind::Shake);
        }
    }
    if available[2] && (cfg!(target_os = "windows") || available[0]) {
        kinds.push(Kind::Compass);
    }
    if available[1] {
        kinds.push(Kind::Gyroscope);
    }
    kinds
}

fn needs(kind: Kind, input: Input, rotation: bool) -> bool {
    match input {
        Input::Force => {
            matches!(kind, Kind::Accelerometer | Kind::Motion)
                || (kind == Kind::Compass && !cfg!(target_os = "windows"))
        }
        Input::Rate => kind == Kind::Gyroscope,
        Input::Field | Input::North => kind == Kind::Compass,
        Input::Rotation => rotation && kind == Kind::Motion,
    }
}

/// The rate one consumer asks of an input. Fused inputs run unsynchronized, so a slow
/// consumer still needs them close together. Its lease throttles delivery.
fn period(kind: Kind, input: Input, ms: u16) -> u16 {
    match input {
        Input::Force | Input::Rotation if kind == Kind::Motion => ms.min(50),
        Input::North => ms.min(50),
        _ => ms,
    }
}

/// How long the worker may sleep: often enough to hand over a reading soon after it is taken,
/// and no oftener for a consumer that wants one a second, however fast its inputs run.
fn nap(active: &HashMap<Kind, Demand>) -> Duration {
    let fastest = active.values().filter_map(|d| d.interval_ms).min();
    let fastest = fastest.unwrap_or(1000);
    Duration::from_millis(u64::from(fastest / 4).clamp(8, 100))
}

/// Whether a developer's pose stands in for the hardware.
fn posed() -> bool {
    #[cfg(any(test, feature = "dev"))]
    {
        simulate::active()
    }
    #[cfg(not(any(test, feature = "dev")))]
    {
        false
    }
}

/// Ask for an input. A pose does not need the hardware to agree.
fn register(device: &mut os::Device, input: Input, ms: Option<u16>) -> Result<(), &'static str> {
    device
        .set(input, ms)
        .or_else(|code| if posed() { Ok(()) } else { Err(code) })
}

fn run(hub: SensorHub, commands: Receiver<Demand>, rotation: bool, mut device: os::Device) {
    let mut active = HashMap::<Kind, Demand>::new();
    let mut rates = [None; INPUTS.len()];
    let mut fusion = Fusion::default();
    #[cfg(any(test, feature = "dev"))]
    let mut simulation = None::<Simulation>;
    loop {
        let command = if active.is_empty() {
            commands.recv().ok()
        } else {
            match commands.recv_timeout(nap(&active)) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        };
        if let Some(command) = command {
            let kind = command.source;
            active.remove(&kind);
            if command.interval_ms.is_some() {
                active.insert(kind, command);
            }
            for input in INPUTS {
                let slot = &mut rates[input as usize];
                let next = active
                    .values()
                    .filter(|c| needs(c.source, input, rotation))
                    .filter_map(|c| c.interval_ms.map(|ms| period(c.source, input, ms)))
                    .min();
                if next == *slot {
                    continue;
                }
                if input == Input::Force && next.is_none() {
                    fusion.gravity = None;
                }
                if input == Input::Rotation && (next.is_none() || cfg!(target_env = "ohos")) {
                    fusion.attitude = None;
                    // OH Sensor replaces the rotation subscription on a rate change.
                    if next.is_some() && slot.is_some() {
                        hub.attitude_restarted();
                    }
                }
                // Core Motion restarts with a different horizontal reference
                // when the first compass opens or the last one closes.
                if cfg!(target_os = "ios")
                    && input == Input::Field
                    && slot.is_some() != next.is_some()
                {
                    fusion.attitude = None;
                    hub.attitude_restarted();
                }
                if input == Input::North {
                    fusion.north = None;
                    fusion.wait_until = None;
                    // The field alone still gives a heading, so this one may fail.
                    *slot = register(&mut device, input, next).ok().and(next);
                    if slot.is_some() {
                        fusion.wait_until = Some(now_ms() + 150.);
                    }
                    continue;
                }
                *slot = None;
                if let Err(code) = register(&mut device, input, next) {
                    if input == Input::Rotation {
                        fusion.attitude = None;
                        continue;
                    }
                    if next.is_none() {
                        continue;
                    }
                    active.retain(|kind, c| {
                        if !needs(*kind, input, rotation) {
                            return true;
                        }
                        hub.fail(*kind, c.generation, code);
                        false
                    });
                } else {
                    *slot = next;
                }
            }
            if let Some(c) = active.get(&kind) {
                hub.registered(kind, c.generation);
            }
            #[cfg(any(test, feature = "dev"))]
            if let Some(simulation) = &mut simulation {
                simulation.next = now_ms();
            }
            continue;
        }
        if active.is_empty() {
            break;
        }
        #[cfg(any(test, feature = "dev"))]
        if posed() != simulation.is_some() {
            // Nothing measured in the one world says anything about the other.
            simulation = posed().then(|| Simulation { next: now_ms() });
            fusion = Fusion::default();
            hub.attitude_restarted();
        }
        #[cfg(any(test, feature = "dev"))]
        if let Some(simulation) = &mut simulation {
            device.pump(|_| {});
            let turns = display_turns().unwrap_or(0);
            simulation.pump(
                now_ms(),
                &rates,
                |time| simulate::frame(time, turns),
                |event| {
                    fusion.accept(event, |time, reading| {
                        if let Some(d) = active.get(&reading.kind()) {
                            hub.publish(d.generation, time, reading);
                        }
                    })
                },
            );
            continue;
        }
        #[cfg(target_os = "windows")]
        if let Some((input, code)) = device.failure.take() {
            for d in active.values().filter(|d| needs(d.source, input, rotation)) {
                hub.fail(d.source, d.generation, code);
            }
            continue;
        }
        device.pump(|event| {
            fusion.accept(event, |time, reading| {
                if let Some(d) = active.get(&reading.kind()) {
                    hub.publish(d.generation, time, reading);
                }
            })
        });
    }
}

/// Gives the inputs in use the readings of a pose, each at its time however late the worker is.
#[cfg(any(test, feature = "dev"))]
struct Simulation {
    next: f64,
}
#[cfg(any(test, feature = "dev"))]
impl Simulation {
    fn pump(
        &mut self,
        now: f64,
        rates: &[Option<u16>],
        frame: impl Fn(f64) -> Option<simulate::Frame>,
        mut emit: impl FnMut(Event),
    ) {
        let Some(step) = rates.iter().flatten().min().copied() else {
            return;
        };
        let used = |input: Input| rates[input as usize].is_some();
        self.next = self.next.max(now - 1000.);
        while self.next <= now {
            let time = self.next;
            self.next += f64::from(step);
            let Some(frame) = frame(time) else {
                return;
            };
            let mut send = |input, data| {
                emit(Event {
                    input,
                    time,
                    data,
                    accuracy: Accuracy::High,
                })
            };
            let vector = |[x, y, z]: Vector| [x, y, z, 0.];
            if used(Input::Rotation) {
                send(Input::Rotation, frame.attitude);
            }
            if used(Input::Force) {
                send(Input::Force, vector(frame.force));
            }
            if used(Input::Rate) {
                send(Input::Rate, vector(frame.rate));
            }
            if used(Input::Field) {
                send(Input::North, frame.attitude);
                let field = if cfg!(target_os = "windows") {
                    [frame.heading_deg, 0., 0.]
                } else {
                    frame.field
                };
                send(Input::Field, vector(field));
            }
        }
    }
}

#[derive(Default)]
struct Fusion {
    gravity: Option<(f64, Vector)>,
    attitude: Option<(f64, Quaternion)>,
    north: Option<(f64, Quaternion, Accuracy)>,
    /// Until then the field waits for the first north rather than start with a rough heading.
    wait_until: Option<f64>,
}
impl Fusion {
    fn accept(&mut self, event: Event, mut emit: impl FnMut(f64, Reading)) {
        let Event {
            time,
            data: [x, y, z, w],
            input,
            accuracy,
        } = event;
        let v = [x, y, z];
        if !dot(v, v).is_finite() {
            return;
        }
        match input {
            Input::North => {
                self.north = unit([x, y, z, w]).map(|q| (time, q, accuracy));
                self.wait_until = None;
            }
            Input::Rate => emit(time, Reading::Gyroscope(v)),
            Input::Rotation => self.attitude = unit([x, y, z, w]).map(|q| (time, q)),
            Input::Force => {
                emit(time, Reading::Accelerometer(v));
                let attitude = self
                    .attitude
                    .filter(|(t, _)| (time - t).abs() <= 150.)
                    .map(|(_, q)| q);
                let Some(direction) = attitude
                    .map(down)
                    .or_else(|| gravity_direction(self.gravity, time, v))
                else {
                    return;
                };
                let gravity = direction.map(|n| 9.80665 * n);
                self.gravity = Some((time, gravity));
                let linear = std::array::from_fn(|i| v[i] + gravity[i]);
                emit(
                    time,
                    Reading::Motion {
                        gravity,
                        linear,
                        attitude,
                    },
                );
            }
            // Windows works out the heading itself.
            Input::Field if cfg!(target_os = "windows") => emit(
                time,
                Reading::Heading {
                    degrees: x,
                    accuracy,
                },
            ),
            Input::Field => {
                let gravity = self.gravity.filter(|(t, _)| (t - time).abs() <= 1000.);
                if let Some((_, gravity)) = gravity
                    && self.wait_until.is_none_or(|until| time >= until)
                {
                    emit(
                        time,
                        compass_reading(time, v, gravity, accuracy, self.north),
                    );
                }
            }
        }
    }
}

/// Whether the host declared and the system granted what this kind needs.
pub(super) fn permitted(kind: Kind) -> bool {
    posed() || os::permitted(kind)
}
pub(super) fn display_turns() -> Option<u8> {
    os::display_turns().or_else(|| posed().then_some(0))
}

/// The age of a sensor's time stamp. Phones stamp events with the time since boot, some with
/// the clock that stops while they sleep, and the two drift apart by hours: a fresh event is
/// close to only one of them.
#[cfg(any(test, target_os = "android", target_env = "ohos"))]
fn stamp_age_ms(stamp_ns: i64, clocks_ns: [i64; 2]) -> f64 {
    let [boot, awake] = clocks_ns.map(|clock| clock.saturating_sub(stamp_ns));
    let age = if boot.abs() <= awake.abs() {
        boot
    } else {
        awake
    };
    age.max(0) as f64 / 1e6
}
#[cfg(any(target_os = "android", target_env = "ohos"))]
fn clocks_ns() -> [i64; 2] {
    [libc::CLOCK_BOOTTIME, libc::CLOCK_MONOTONIC].map(|clock| {
        let mut now = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        unsafe { libc::clock_gettime(clock, &mut now) };
        now.tv_sec as i64 * 1_000_000_000 + now.tv_nsec as i64
    })
}

/// When to report the reading a sensor shows now. Windows renews it only once it changes, so a
/// tablet lying still must have the same one reported again or its page would take it for dead.
#[cfg(any(test, target_os = "windows"))]
struct Repeat {
    stamp: Option<i64>,
    reported: f64,
    interval: f64,
}
#[cfg(any(test, target_os = "windows"))]
impl Repeat {
    fn new(now: f64, interval: u16) -> Self {
        Self {
            stamp: None,
            reported: now,
            interval: f64::from(interval),
        }
    }
    fn time(&mut self, stamp: i64, age: f64, now: f64) -> Option<f64> {
        let taken = now - age.max(0.);
        // A reading from before this source was asked for waits its turn like an unchanged one.
        let time = if self.stamp.replace(stamp) != Some(stamp) && taken > self.reported {
            taken
        } else if now - self.reported >= self.interval {
            now
        } else {
            return None;
        };
        self.reported = time;
        Some(time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn readings(events: impl IntoIterator<Item = Event>) -> Vec<Reading> {
        let mut out = Vec::new();
        let mut fusion = Fusion::default();
        for event in events {
            fusion.accept(event, |_, reading| out.push(reading));
        }
        out
    }
    fn event(input: Input, time: f64, data: [f64; 4]) -> Event {
        Event {
            input,
            time,
            data,
            accuracy: Accuracy::High,
        }
    }

    // Windows reports a heading and needs no field.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn north_comes_from_the_systems_fusion_and_not_from_lagging_gravity() {
        // The phone was flat and is now rolled 60° to the right, its top edge still to the
        // north. The filtered gravity has not followed, so the bare field points elsewhere.
        let (s, c) = 30_f64.to_radians().sin_cos();
        let (sin, cos) = 60_f64.to_radians().sin_cos();
        let field = [35. * sin, 30., -35. * cos, 0.];
        let level = || event(Input::Force, 0., [0., 0., 9.81, 0.]);
        let north = |events: Vec<Reading>| {
            events.into_iter().find_map(|r| match r {
                Reading::Compass { north, .. } => Some(north),
                _ => None,
            })
        };
        // Either of the two may be the newer one.
        for time in [10., 21.] {
            let fused = north(readings([
                level(),
                event(Input::North, time, [0., s, 0., c]),
                event(Input::Field, 20., field),
            ]))
            .unwrap();
            assert!((fused[1] - 1.).abs() < 1e-9, "{time}: {fused:?}");
        }
        let bare = north(readings([level(), event(Input::Field, 20., field)])).unwrap();
        assert_eq!(bare, [field[0], field[1], field[2]]);
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn the_first_field_waits_for_north_but_not_for_long() {
        let mut fusion = Fusion {
            wait_until: Some(150.),
            ..Default::default()
        };
        let mut headings = 0;
        for (input, time) in [
            (Input::Force, 90.),
            (Input::Field, 100.),
            (Input::Field, 160.),
        ] {
            fusion.accept(event(input, time, [0., 30., 9.81, 0.]), |_, r| {
                headings += usize::from(r.kind() == Kind::Compass);
            });
        }
        assert_eq!(headings, 1);
    }

    #[test]
    fn a_slow_consumer_does_not_keep_the_worker_awake() {
        let nap_ms = |demands: &[(Kind, u16)]| {
            let demand = |&(source, ms): &(Kind, u16)| {
                let interval_ms = Some(ms);
                let generation = 1;
                (
                    source,
                    Demand {
                        source,
                        interval_ms,
                        generation,
                    },
                )
            };
            nap(&demands.iter().map(demand).collect()).as_millis()
        };
        // Motion and compass run their inputs at 50 ms whatever the consumer asks.
        assert_eq!(nap_ms(&[(Kind::Motion, 1000), (Kind::Compass, 1000)]), 100);
        assert_eq!(nap_ms(&[(Kind::Motion, 1000), (Kind::Gyroscope, 100)]), 25);
        assert_eq!(nap_ms(&[(Kind::Motion, 10)]), 8);
    }

    #[test]
    fn a_stamp_is_read_on_the_clock_it_was_taken_from() {
        let ms = 1_000_000;
        // Ten minutes asleep separate the two clocks.
        let clocks = [700_000 * ms, 100_000 * ms];
        assert_eq!(stamp_age_ms(699_995 * ms, clocks), 5.);
        assert_eq!(stamp_age_ms(99_995 * ms, clocks), 5.);
        assert_eq!(stamp_age_ms(700_001 * ms, clocks), 0.);
    }

    #[test]
    fn an_unchanged_reading_is_reported_again_once_an_interval() {
        let mut repeat = Repeat::new(1000., 100);
        // The tablet lay still before anyone asked.
        assert_eq!(repeat.time(1, 5000., 1008.), None);
        assert_eq!(repeat.time(1, 5092., 1100.), Some(1100.));
        assert_eq!(repeat.time(1, 5100., 1108.), None);
        // A new one comes at its own time.
        assert_eq!(repeat.time(2, 4., 1120.), Some(1116.));
        assert_eq!(repeat.time(2, 20., 1136.), None);
        assert_eq!(repeat.time(2, 104., 1220.), Some(1220.));
    }

    /// One input rate for all, from 0 ms on.
    fn simulated(state: &simulate::State, step: u16, until: f64, turns: u8) -> Vec<(f64, Reading)> {
        let mut out = Vec::new();
        let mut fusion = Fusion::default();
        Simulation { next: 0. }.pump(
            until,
            &[Some(step); INPUTS.len()],
            |time| state.frame(time, turns),
            |event| fusion.accept(event, |time, reading| out.push((time, reading))),
        );
        out
    }
    fn last(kind: &str, readings: &[(f64, Reading)], turns: u8) -> Value {
        let hub = SensorHub::default();
        for kind in [Kind::Motion, Kind::Compass, Kind::Accelerometer] {
            hub.enable(kind);
        }
        let mut page = hub.page();
        let options = json!({"kind":kind,"intervalMs":10}).to_string();
        let key = page.call("open", 0, &options, 0., turns)["key"]
            .as_u64()
            .unwrap();
        let generation = hub.changes()[0].2;
        for (time, reading) in readings {
            hub.inject(generation, *time, *reading);
        }
        let now = readings.last().unwrap().0;
        page.call("poll", key, "", now, turns)["samples"][0].clone()
    }

    #[test]
    fn every_kind_tells_of_the_same_pose_however_the_screen_is_turned() {
        for (pitch_deg, roll_deg, heading_deg) in [
            (0., 0., 0.),
            (30., 0., 90.),
            (-20., 0., 200.),
            (0., 40., 350.),
            (25., -35., 135.),
            (60., 10., 270.),
        ] {
            let mut state = simulate::State::new();
            let pose = simulate::Pose {
                pitch_deg,
                roll_deg,
                heading_deg,
            };
            state.pose(pose, 0.).unwrap();
            for turns in 0..4 {
                let readings = simulated(&state, 20, 300., turns);
                let close = |value: &Value, wanted: f64| {
                    let off = (value.as_f64().unwrap() - wanted + 180.).rem_euclid(360.) - 180.;
                    assert!(off.abs() < 1e-6, "{pose:?} {turns}: {value} for {wanted}");
                };
                let motion = last("motion", &readings, turns);
                close(&motion["tilt"]["pitchDeg"], pitch_deg);
                close(&motion["tilt"]["rollDeg"], roll_deg);
                close(&motion["linearAcceleration"]["z"], 0.);
                let compass = last("compass", &readings, turns);
                // WinRT's own heading is the device's, so it turns with the screen only when flat.
                if turns == 0 || !cfg!(target_os = "windows") {
                    close(&compass["headingDeg"], heading_deg);
                }
                assert_eq!(compass["accuracy"], "high");
                let force = last("accelerometer", &readings, turns);
                close(&force["x"], -9.80665 * roll_deg.to_radians().sin());
                close(&force["y"], 9.80665 * pitch_deg.to_radians().sin());
            }
        }
    }

    #[test]
    fn the_gyroscope_adds_up_to_the_turn_between_two_poses() {
        let quarter = std::f64::consts::FRAC_PI_2;
        for (pose, wanted) in [
            ((90., 0., 0.), [quarter, 0., 0.]),
            ((0., 90., 0.), [0., quarter, 0.]),
            // Clockwise from above is against the sense of z.
            ((0., 0., 90.), [0., 0., -quarter]),
        ] {
            let mut state = simulate::State::new();
            let (pitch_deg, roll_deg, heading_deg) = pose;
            state
                .pose(
                    simulate::Pose {
                        pitch_deg,
                        roll_deg,
                        heading_deg,
                    },
                    0.,
                )
                .unwrap();
            let mut sum = [0.; 3];
            for (_, reading) in simulated(&state, 10, 400., 0) {
                if let Reading::Gyroscope(rate) = reading {
                    sum = std::array::from_fn(|i| sum[i] + rate[i] * 0.01);
                }
            }
            for (sum, wanted) in sum.into_iter().zip(wanted) {
                assert!((sum - wanted).abs() < 1e-6, "{pose:?}: {sum} for {wanted}");
            }
        }
    }

    #[test]
    fn each_shake_is_one_shake_in_any_pose() {
        let tilted = simulate::Pose {
            pitch_deg: 40.,
            ..Default::default()
        };
        for turns in 0..4 {
            for cooldown in [0., 800.] {
                let mut state = simulate::State::new();
                state.pose(tilted, 0.).unwrap();
                let mut shake = Shake::default();
                let mut count = 0;
                // The second starts as soon as the first call resolves.
                let first = 500.;
                let second = first + state.shake(first).as_secs_f64() * 1000.;
                // A pump makes up for one second at most.
                for (from, until) in [(0., second), (second, second + 900.)] {
                    if from == second {
                        state.shake(second);
                    }
                    for (time, reading) in simulated(&state, 20, until, turns) {
                        if let Reading::Motion { linear, .. } = reading
                            && time >= from
                            && time < until
                            && shake.sample(time, linear, SHAKE, cooldown).is_some()
                        {
                            count += 1;
                        }
                    }
                }
                assert_eq!(count, 2, "{turns} {cooldown}");
            }
        }
    }

    #[test]
    fn a_pose_no_phone_can_take_is_refused() {
        for (pitch_deg, roll_deg) in [(60., 40.), (120., 0.), (f64::NAN, 0.)] {
            let pose = simulate::Pose {
                pitch_deg,
                roll_deg,
                heading_deg: 0.,
            };
            let refused = simulate::State::new().pose(pose, 0.).unwrap_err();
            assert!(refused.starts_with("E_INVALID_ARG: "));
        }
    }
}
