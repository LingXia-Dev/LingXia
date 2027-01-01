use super::*;
fn open(p: &mut PageSensors, interval: u16) -> u64 {
    start(
        p,
        json!({"kind":"accelerometer","intervalMs":interval}),
        0.,
        0,
    )
}
fn start(p: &mut PageSensors, options: Value, now: f64, turns: u8) -> u64 {
    let result = p.call("open", 0, &options.to_string(), now, turns);
    result["key"].as_u64().unwrap()
}
/// The newest sample a poll hands over, or null.
fn poll(p: &mut PageSensors, key: u64, now: f64) -> Value {
    poll_turned(p, key, now, 0)
}
fn poll_turned(p: &mut PageSensors, key: u64, now: f64, turns: u8) -> Value {
    let mut result = p.call("poll", key, "", now, turns);
    assert!(result["error"].is_null(), "{result}");
    let samples = result["samples"].as_array_mut().unwrap();
    assert!(samples.len() < 2);
    samples.pop().unwrap_or(Value::Null)
}
/// A sample's time, as injected: the tests' wall clock starts with the hub's own.
fn taken(sample: &Value) -> f64 {
    sample["timeStamp"].as_f64().unwrap()
}
/// Gravity in the axes of a phone held with its top edge raised by `pitch` degrees and its
/// right edge lowered by `roll`.
fn gravity(pitch: f64, roll: f64) -> Vector {
    let (p, r) = (pitch.to_radians().sin(), roll.to_radians().sin());
    [9.81 * r, -9.81 * p, -9.81 * (1. - p * p - r * r).sqrt()]
}
fn motion(gravity: Vector, attitude: Option<Quaternion>) -> Reading {
    Reading::Motion {
        gravity,
        linear: [0.; 3],
        attitude,
    }
}
const FLAT: Vector = [0., 0., -9.81];

#[test]
fn tilt_does_not_imply_shake_and_denial_does_not_remove_support() {
    let hub = SensorHub::default();
    let mut page = hub.page();
    hub.enable(Kind::Motion);
    assert!(hub.supports(Kind::Motion));
    assert!(!hub.supports(Kind::Shake));
    let shake = r#"{"kind":"shake"}"#;
    assert_eq!(
        page.call("open", 0, shake, 0., 0)["error"],
        "E_NOT_SUPPORTED"
    );
    hub.enable(Kind::Shake);
    hub.revoke(Kind::Shake);
    assert!(hub.supports(Kind::Shake));
    assert_eq!(
        page.call("open", 0, shake, 0., 0)["error"],
        "E_PERMISSION_DENIED"
    );
    assert!(page.call("open", 0, r#"{"kind":"motion"}"#, 0., 0)["key"].is_number());
}

#[test]
fn disconnected_worker_never_leaves_an_open_stream_pending() {
    let (hub, commands) = SensorHub::with_sources(&[Kind::Accelerometer]);
    drop(commands);
    let mut page = hub.page();
    let key = open(&mut page, 100);
    assert_eq!(page.call("poll", key, "", 0., 0)["error"], "E_IO");
}

#[test]
fn registration_acknowledgement_belongs_to_one_generation() {
    let (hub, commands) = SensorHub::with_sources(&[Kind::Accelerometer]);
    let mut page = hub.page();
    let key = open(&mut page, 100);
    let first = commands.try_recv().unwrap();
    open(&mut page, 16);
    let second = commands.try_recv().unwrap();
    hub.registered(first.source, first.generation);
    assert_eq!(page.call("poll", key, "", 0., 0)["pending"], true);
    hub.registered(second.source, second.generation);
    hub.inject(second.generation, 1., Reading::Accelerometer([1.; 3]));
    assert_eq!(page.call("poll", key, "", 1., 0)["pending"], false);
}

#[test]
fn fastest_active_demand_and_stale_generation() {
    let hub = SensorHub::default();
    hub.enable(Kind::Accelerometer);
    let (mut a, mut b) = (hub.page(), hub.page());
    let key = open(&mut a, 200);
    let old = hub.changes()[0].2;
    open(&mut b, 16);
    hub.inject(old, 10., Reading::Accelerometer([1.; 3]));
    assert!(poll(&mut a, key, 10.).is_null());
    drop(b);
    drop(a);
    assert_eq!(
        hub.changes().iter().map(|x| x.1).collect::<Vec<_>>(),
        vec![Some(200), Some(16), Some(200), None]
    );
}
#[test]
fn an_upright_phone_never_claims_a_confident_heading() {
    for (pitch, expected) in [
        (0., "high"),
        (60., "high"),
        (75., "low"),
        (85., "unreliable"),
    ] {
        let (s, c) = f64::to_radians(pitch).sin_cos();
        let hub = SensorHub::default();
        hub.enable(Kind::Compass);
        let mut page = hub.page();
        let key = page.call("open", 0, r#"{"kind":"compass"}"#, 0., 0)["key"]
            .as_u64()
            .unwrap();
        // The top edge points north and is raised by `pitch`.
        hub.inject(
            hub.changes()[0].2,
            10.,
            Reading::Compass {
                north: [0., c, -s],
                gravity: [0., -s, -c],
                accuracy: Accuracy::High,
            },
        );
        let sample = poll(&mut page, key, 10.);
        assert_eq!(sample["accuracy"], expected, "{pitch}");
        let h = sample["headingDeg"].as_f64().unwrap();
        assert!(h.min(360. - h) < 1e-6);
    }
}

#[test]
fn pause_keeps_shake_cooldown_but_discards_pending_events() {
    let hub = SensorHub::default();
    hub.enable(Kind::Shake);
    let mut page = hub.page();
    let key = page.call("open", 0, r#"{"kind":"shake"}"#, 0., 0)["key"]
        .as_u64()
        .unwrap();
    let feed = |time, x| {
        let generation = hub.changes().last().unwrap().2;
        hub.inject(
            generation,
            time,
            Reading::Motion {
                gravity: FLAT,
                linear: [x, 0., 0.],
                attitude: None,
            },
        );
    };
    feed(10., 14.);
    feed(50., -14.);
    page.pause();
    let resumed = page.call("open", key, r#"{"kind":"shake"}"#, 60., 0)["key"]
        .as_u64()
        .unwrap();
    feed(70., 14.);
    feed(110., -14.);
    assert!(poll(&mut page, resumed, 115.).is_null());
    for t in [800., 850., 900.] {
        feed(t, 0.)
    }
    feed(920., 12.);
    feed(960., -14.);
    assert_eq!(poll(&mut page, resumed, 960.)["peakAcceleration"], 14.);
}

#[test]
fn core_motion_magnetic_frame_matches_iphone_heading() {
    // iPhone 11 sample with a 196° system heading. Its local field alone
    // points near 273°, so a relative attitude cannot stand in for north.
    let q = magnetic_enu([0.021681, -0.022017, 0.601334, 0.798400]).unwrap();
    let reading = compass_reading(
        100.,
        [28.58, 1.44, -26.14],
        [-0.60, -0.09, -9.79],
        Accuracy::High,
        Some((100., q, Accuracy::High)),
    );
    let hub = SensorHub::default();
    hub.enable(Kind::Compass);
    let mut page = hub.page();
    let key = page.call("open", 0, r#"{"kind":"compass"}"#, 0., 0)["key"]
        .as_u64()
        .unwrap();
    hub.inject(hub.changes()[0].2, 100., reading);
    let sample = poll(&mut page, key, 100.);
    assert!((sample["headingDeg"].as_f64().unwrap() - 196.).abs() < 0.3);
    assert_eq!(sample["accuracy"], "high");
}

#[test]
fn harmony_north_uses_fused_orientation_without_masking_magnetic_interference() {
    // Simultaneous samples from a BLK-AL80 in a disturbed field.
    let q = unit([0.00665, 0.013838, 0.814731, 0.579635]).unwrap();
    let reading = compass_reading(
        100.,
        [-20.75, 42.0625, -191.0625],
        [0.053, -0.286, -9.41],
        Accuracy::High,
        Some((95., q, Accuracy::High)),
    );
    for turns in 0..4 {
        let hub = SensorHub::default();
        hub.enable(Kind::Compass);
        let mut page = hub.page();
        let key = page.call("open", 0, r#"{"kind":"compass"}"#, 0., turns)["key"]
            .as_u64()
            .unwrap();
        hub.inject(hub.changes()[0].2, 100., reading);
        let sample = poll_turned(&mut page, key, 100., turns);
        let expected = (251. - 90. * f64::from(turns)).rem_euclid(360.);
        assert!((sample["headingDeg"].as_f64().unwrap() - expected).abs() < 0.3);
        assert_eq!(sample["accuracy"], "unreliable");
    }
}

#[test]
fn north_falls_back_when_stale_and_respects_weaker_confidence() {
    let field = [35., 0., -20.];
    let gravity = [0., 0., -9.81];
    let q = [0., 0., 0., 1.];
    for fused in [
        None,
        Some((49., q, Accuracy::Low)),
        Some((351., q, Accuracy::Low)),
    ] {
        let Reading::Compass {
            north, accuracy, ..
        } = compass_reading(200., field, gravity, Accuracy::High, fused)
        else {
            panic!()
        };
        assert_eq!(north, field);
        assert!(matches!(accuracy, Accuracy::High));
    }
    // Nothing orders the two sensors, so either reading may be the newer one.
    for time in [190., 201.] {
        let Reading::Compass {
            north, accuracy, ..
        } = compass_reading(
            200.,
            field,
            gravity,
            Accuracy::High,
            Some((time, q, Accuracy::Low)),
        )
        else {
            panic!()
        };
        assert_eq!(north, [0., 1., 0.]);
        assert!(matches!(accuracy, Accuracy::Low));
    }
}

#[test]
fn magnetic_interference_overrides_driver_confidence_and_resets_smoothing() {
    let g = [0., 0., -9.81];
    for field in [[394., 0., 0.], [0., 1., 45.], [0., 10., 0.]] {
        assert!(matches!(
            magnetic_quality(field, g, Accuracy::High),
            Accuracy::Unreliable
        ));
    }
    assert!(matches!(
        magnetic_quality([30., 0., 40.], g, Accuracy::Low),
        Accuracy::Low
    ));
    let mut filter = Filter::default();
    filter.smooth_heading(35., 1., Accuracy::High);
    filter.smooth_heading(180., 0.1, Accuracy::Unreliable);
    assert_eq!(filter.smooth_heading(90., 0.1, Accuracy::High), 90.);
}

#[test]
fn pitch_rises_with_the_top_edge_and_roll_with_the_left_one() {
    for (pitch, roll) in [(30., 0.), (-30., 0.), (0., 30.), (0., -30.), (20., -40.)] {
        // Motion with a tracked attitude and without one must agree.
        for tracked in [false, true] {
            let down = gravity(pitch, roll);
            // The rotation from straight down in the phone's axes to straight down in the world.
            let attitude = tracked.then(|| {
                let [x, y, z] = unit(down).unwrap();
                unit([-y, x, 0., 1. - z]).unwrap()
            });
            for turns in 0..4 {
                let hub = SensorHub::default();
                hub.enable(Kind::Motion);
                let mut page = hub.page();
                let key = start(&mut page, json!({"kind":"motion"}), 0., turns);
                hub.inject(hub.changes()[0].2, 10., motion(down, attitude));
                let sample = poll_turned(&mut page, key, 10., turns);
                // Turned with the phone, the page's edges trade places.
                let (p, r) = match turns {
                    0 => (pitch, roll),
                    1 => (roll, -pitch),
                    2 => (-pitch, -roll),
                    _ => (-roll, pitch),
                };
                let tilt = &sample["tilt"];
                let at = format!("{pitch} {roll} {tracked} {turns}: {sample}");
                assert!(
                    (tilt["pitchDeg"].as_f64().unwrap() - p).abs() < 1e-6,
                    "{at}"
                );
                assert!((tilt["rollDeg"].as_f64().unwrap() - r).abs() < 1e-6, "{at}");
                assert_eq!(sample["attitude"].is_null(), !tracked);
            }
        }
    }
}

#[test]
fn raising_the_top_edge_turns_the_gyroscopes_way() {
    // A positive turn about x carries y toward z, so the top edge rises and gravity leans to -y.
    let (s, c) = 15_f64.to_radians().sin_cos();
    let (pitch, roll) = tilt(down([s, 0., 0., c]));
    assert!((pitch - 30.).abs() < 1e-9 && roll.abs() < 1e-9);
    // A positive turn about y carries z toward x, so the right edge sinks.
    let (pitch, roll) = tilt(down([0., s, 0., c]));
    assert!(pitch.abs() < 1e-9 && (roll - 30.).abs() < 1e-9);
}

#[test]
fn time_stamps_are_epoch_milliseconds_also_after_a_sleep() {
    const NIGHT: f64 = 8. * 3_600_000.;
    let hub = SensorHub::default();
    hub.enable(Kind::Accelerometer);
    hub.enable(Kind::Gyroscope);
    let set_wall = |offset| hub.0.lock().unwrap().wall = offset;
    let mut page = hub.page();
    let stamp = |page: &mut PageSensors, key, time| {
        let generation = hub.changes().last().unwrap().2;
        let reading = Reading::Accelerometer([1.; 3]);
        hub.inject(generation, time, reading);
        poll(page, key, time)["timeStamp"].as_f64().unwrap()
    };
    let wall = wall_offset();
    set_wall(wall);
    let key = open(&mut page, 10);
    assert_eq!(stamp(&mut page, key, 10.), wall + 10.);
    let date_now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    assert!((date_now.as_secs_f64() * 1000. - wall - now_ms()).abs() < 10_000.);

    // The page hid and the phone slept, with our own clock standing still.
    page.pause();
    set_wall(wall + NIGHT);
    let key = open(&mut page, 10);
    assert_eq!(stamp(&mut page, key, 30.), wall + NIGHT + 30.);

    // The wall clock drifts, or a second source starts: the distances stay exact.
    set_wall(wall + NIGHT + 20.);
    let accelerometer = hub.changes().last().unwrap().2;
    start(&mut page, json!({"kind":"gyroscope"}), 40., 0);
    hub.inject(accelerometer, 50., Reading::Accelerometer([1.; 3]));
    assert_eq!(poll(&mut page, key, 50.)["timeStamp"], wall + NIGHT + 50.);

    // A desktop can sleep with its page on screen.
    set_wall(wall + 2. * NIGHT);
    hub.inject(accelerometer, 70., Reading::Accelerometer([1.; 3]));
    assert_eq!(
        poll(&mut page, key, 70.)["timeStamp"],
        wall + 2. * NIGHT + 70.
    );
}

#[test]
fn a_poll_hands_over_the_newest_reading_and_no_faster_than_asked() {
    let hub = SensorHub::default();
    hub.enable(Kind::Accelerometer);
    let mut page = hub.page();
    let key = open(&mut page, 100);
    let generation = hub.changes()[0].2;
    let send = |t| hub.inject(generation, t, Reading::Accelerometer([t, 0., 0.]));
    send(10.);
    send(30.);
    assert_eq!(poll(&mut page, key, 40.)["x"], 30.);
    send(60.);
    assert!(poll(&mut page, key, 90.).is_null());
    send(130.);
    // A timer that fires a hair early must not wait for the next round.
    assert_eq!(poll(&mut page, key, 139.)["x"], 130.);
}

#[test]
fn a_stream_is_pending_until_it_has_a_value_and_again_once_the_source_falls_silent() {
    let hub = SensorHub::default();
    hub.enable(Kind::Compass);
    let mut page = hub.page();
    let key = start(&mut page, json!({"kind":"compass"}), 0., 0);
    let pending =
        |page: &mut PageSensors, now| page.call("poll", key, "", now, 0)["pending"] == true;
    let generation = hub.changes()[0].2;
    let compass = |north| Reading::Compass {
        north,
        gravity: FLAT,
        accuracy: Accuracy::High,
    };
    assert!(pending(&mut page, 5.));
    // No direction can be read from a field that points straight down.
    hub.inject(generation, 10., compass([0., 0., -40.]));
    assert!(pending(&mut page, 20.));
    hub.inject(generation, 30., compass([0., 40., 0.]));
    assert!(!pending(&mut page, 40.));
    assert!(!pending(&mut page, 1000.));
    assert!(pending(&mut page, 1040.));
    hub.inject(generation, 1100., compass([0., 40., 0.]));
    assert!(!pending(&mut page, 1100.));
}

#[test]
fn a_waiting_shake_stream_is_active_while_the_phone_lies_still() {
    let hub = SensorHub::default();
    hub.enable(Kind::Shake);
    let mut page = hub.page();
    let key = start(&mut page, json!({"kind":"shake"}), 0., 0);
    assert_eq!(page.call("poll", key, "", 1., 0)["pending"], true);
    hub.inject(hub.changes()[0].2, 10., motion(FLAT, None));
    let result = page.call("poll", key, "", 20., 0);
    assert_eq!(result["pending"], false);
    assert_eq!(result["samples"], json!([]));
}

#[test]
fn a_record_keeps_its_newest_samples_when_its_consumer_stalls() {
    let hub = SensorHub::default();
    hub.enable(Kind::Gyroscope);
    let mut page = hub.page();
    let options = json!({"kind":"gyroscope","intervalMs":10,"buffered":true});
    let key = start(&mut page, options, 0., 0);
    let generation = hub.changes()[0].2;
    // The second reading arrives between two slots.
    for t in [10., 12., 20., 30.] {
        hub.inject(generation, t, Reading::Gyroscope([t, 0., 0.]));
    }
    let taken = |page: &mut PageSensors, now, turns| {
        let result = page.call("poll", key, "", now, turns);
        let samples = result["samples"].as_array().unwrap();
        samples
            .iter()
            .map(|s| s["x"].as_f64().unwrap() - s["y"].as_f64().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(taken(&mut page, 31., 0), [10., 20., 30.]);
    for i in 4..=303 {
        let t = f64::from(i) * 10.;
        hub.inject(generation, t, Reading::Gyroscope([t, 0., 0.]));
    }
    // Turning the phone ends no record, and adds no sample twice.
    let kept = taken(&mut page, 3030., 1);
    assert_eq!(kept.len(), BACKLOG);
    assert_eq!((kept[0], kept[BACKLOG - 1]), (480., 3030.));
}

#[test]
fn buffered_cadence_survives_jitter_and_uneven_sensor_rates() {
    let count = |interval: u16, times: &[f64]| {
        let hub = SensorHub::default();
        hub.enable(Kind::Gyroscope);
        let mut page = hub.page();
        let options = json!({"kind":"gyroscope","intervalMs":interval,"buffered":true});
        let key = start(&mut page, options, 0., 0);
        let generation = hub.changes()[0].2;
        for t in times {
            hub.inject(generation, *t, Reading::Gyroscope([1., 0., 0.]));
        }
        let result = page.call("poll", key, "", 1000., 0);
        result["samples"].as_array().unwrap().len()
    };
    let every = |ms: f64, n: u32| (1..=n).map(|i| f64::from(i) * ms).collect::<Vec<_>>();
    // One second at 52 Hz and 104 Hz still yields the requested 50 and 100 Hz.
    assert!((49..=52).contains(&count(20, &every(1000. / 52., 52))));
    assert!((98..=104).contains(&count(10, &every(1000. / 104., 104))));
    assert!((49..=51).contains(&count(20, &every(10., 100))));
    let jittered = (1..=50)
        .map(|i| f64::from(i) * 20. + if i % 2 == 0 { -2. } else { 2. })
        .collect::<Vec<_>>();
    assert_eq!(count(20, &jittered), 50);
}

#[test]
fn a_single_read_keeps_the_first_good_event() {
    let hub = SensorHub::default();
    hub.enable(Kind::Gyroscope);
    let mut page = hub.page();
    let key = start(&mut page, json!({"kind":"gyroscope","once":true}), 100., 0);
    let generation = hub.changes()[0].2;
    for t in [99., 101., 240.] {
        hub.inject(generation, t, Reading::Gyroscope([t, 0., 0.]));
    }
    assert_eq!(taken(&poll(&mut page, key, 300.)), 101.);
}

#[test]
fn a_single_read_waits_for_attitude_and_a_trusted_heading_then_settles() {
    let compass = |accuracy| Reading::Compass {
        north: [0., 1., 0.],
        gravity: FLAT,
        accuracy,
    };
    let untracked = motion(FLAT, None);
    for (kind, name, rough, good) in [
        (
            Kind::Motion,
            "motion",
            untracked,
            motion(FLAT, Some([0., 0., 0., 1.])),
        ),
        (
            Kind::Compass,
            "compass",
            compass(Accuracy::Unreliable),
            compass(Accuracy::High),
        ),
    ] {
        let hub = SensorHub::default();
        hub.enable(kind);
        hub.set_tracks(true);
        let mut page = hub.page();
        let options = json!({"kind":name,"once":true});
        let key = start(&mut page, options.clone(), 0., 0);
        let generation = hub.changes()[0].2;
        hub.inject(generation, 10., rough);
        assert!(poll(&mut page, key, 20.).is_null());
        hub.inject(generation, 30., good);
        assert_eq!(taken(&poll(&mut page, key, 30.)), 30.);
        // With nothing better, the latest provisional reading beats a timeout.
        let key = start(&mut page, options, 100., 0);
        hub.inject(generation, 110., rough);
        hub.inject(generation, 1100., rough);
        assert!(poll(&mut page, key, 1100.).is_null());
        assert_eq!(taken(&poll(&mut page, key, 1110.)), 1100.);
    }
    // A device without an attitude source settles at once.
    let hub = SensorHub::default();
    hub.enable(Kind::Motion);
    let mut page = hub.page();
    let key = start(&mut page, json!({"kind":"motion","once":true}), 0., 0);
    hub.inject(hub.changes()[0].2, 10., untracked);
    assert_eq!(taken(&poll(&mut page, key, 10.)), 10.);
}

#[test]
fn a_new_attitude_origin_is_told_by_the_attitude_and_leaves_the_tilt_alone() {
    let hub = SensorHub::default();
    hub.enable(Kind::Motion);
    let mut page = hub.page();
    let key = start(&mut page, json!({"kind":"motion","smoothingMs":100}), 0., 0);
    let generation = hub.changes()[0].2;
    let raw = motion(gravity(30., 0.), None);
    let (s, c) = 15_f64.to_radians().sin_cos();
    let tracked = motion(gravity(30., 0.), Some([s, 0., 0., c]));
    let mut read = |time, raw| {
        hub.inject(generation, time, raw);
        poll(&mut page, key, time)
    };
    let (first, same) = (read(1., tracked), read(101., tracked));
    hub.attitude_restarted();
    let (second, lost) = (read(201., tracked), read(301., raw));
    let origin = |sample: &Value| sample["attitude"]["referenceId"].clone();
    assert_eq!(origin(&first), origin(&same));
    assert_ne!(origin(&first), origin(&second));
    assert!(lost["attitude"].is_null());
    for sample in [first, same, second, lost] {
        let pitch = sample["tilt"]["pitchDeg"].as_f64().unwrap();
        assert!((pitch - 30.).abs() < 1e-6);
    }
}

#[test]
fn another_pages_rate_leaves_a_shake_in_progress_and_the_attitude_origin_alone() {
    let hub = SensorHub::default();
    hub.enable(Kind::Motion);
    hub.enable(Kind::Shake);
    let mut page = hub.page();
    let key = start(&mut page, json!({"kind":"motion"}), 0., 0);
    let send = |time, x| {
        let reading = Reading::Motion {
            gravity: FLAT,
            linear: [x, 0., 0.],
            attitude: Some([0., 0., 0., 1.]),
        };
        hub.inject(hub.changes().last().unwrap().2, time, reading);
    };
    send(1., 0.);
    let first = poll(&mut page, key, 1.);
    let shake = start(&mut page, json!({"kind":"shake"}), 2., 0);
    send(10., 14.);
    let mut other = hub.page();
    start(&mut other, json!({"kind":"motion","intervalMs":10}), 12., 0);
    send(50., -16.);
    drop(other);
    assert_eq!(poll(&mut page, shake, 60.)["peakAcceleration"], 16.);
    let next = poll(&mut page, key, 101.);
    assert_eq!(
        first["attitude"]["referenceId"],
        next["attitude"]["referenceId"]
    );
}

#[test]
fn a_running_source_stays_ready_while_its_rate_changes() {
    let (hub, rx) = SensorHub::with_sources(&[Kind::Accelerometer]);
    let mut page = hub.page();
    let key = open(&mut page, 100);
    let demand = rx.try_recv().unwrap();
    hub.registered(demand.source, demand.generation);
    hub.publish(demand.generation, now_ms(), Reading::Accelerometer([1.; 3]));
    let mut other = hub.page();
    open(&mut other, 10);
    assert_eq!(poll(&mut page, key, now_ms())["x"], 1.);
    // Only the last close stops the source.
    page.pause();
    other.pause();
    let again = open(&mut page, 100);
    assert!(!hub.0.lock().unwrap().sources[&Kind::Accelerometer].ready);
    assert_eq!(page.call("poll", again, "", now_ms(), 0)["pending"], true);
}

#[test]
fn a_hidden_pages_old_key_is_dead_and_its_hardware_off() {
    let hub = SensorHub::default();
    hub.enable(Kind::Accelerometer);
    hub.set_turns(Some(0));
    let mut page = hub.page();
    let key = open(&mut page, 100);
    page.pause();
    assert_eq!(hub.changes().last().unwrap().1, None);
    let fresh = open(&mut page, 100);
    assert_ne!(key, fresh);
    assert_eq!(page.dispatch("poll", key, "")["error"], "E_ABORT");
    assert!(page.dispatch("poll", fresh, "")["error"].is_null());
}

#[test]
fn the_host_may_narrow_what_a_page_reads_at_any_time() {
    use std::sync::atomic::AtomicBool;
    let hub = SensorHub::default();
    hub.enable(Kind::Accelerometer);
    hub.enable(Kind::Compass);
    hub.set_turns(Some(0));
    let refused = Arc::new(AtomicBool::new(false));
    let asked = refused.clone();
    let mut page = hub
        .page()
        .with_policy(move |kind| kind != Kind::Compass && !asked.load(Ordering::Relaxed));
    let open =
        |page: &mut PageSensors, kind| page.dispatch("open", 0, &json!({"kind":kind}).to_string());
    assert_eq!(open(&mut page, "compass")["error"], "E_PERMISSION_DENIED");
    let key = open(&mut page, "accelerometer")["key"].as_u64().unwrap();
    assert!(page.dispatch("poll", key, "")["error"].is_null());
    refused.store(true, Ordering::Relaxed);
    assert_eq!(
        page.dispatch("poll", key, "")["error"],
        "E_PERMISSION_DENIED"
    );
    assert_eq!(hub.changes().last().unwrap().1, None);
}

#[test]
fn an_unknown_display_delays_screen_axes_without_ending_them() {
    let hub = SensorHub::default();
    hub.enable(Kind::Accelerometer);
    let mut page = hub.page();
    let screen = r#"{"kind":"accelerometer"}"#;
    hub.set_turns(None);
    assert_eq!(page.dispatch("open", 0, screen)["error"], "E_ABORT");
    let device = r#"{"kind":"accelerometer","axes":"device"}"#;
    assert!(page.dispatch("open", 0, device)["key"].is_number());
    hub.set_turns(Some(1));
    let key = page.dispatch("open", 0, screen)["key"].as_u64().unwrap();
    hub.set_turns(None);
    assert!(page.dispatch("poll", key, "")["error"].is_null());
    assert_eq!(hub.0.lock().unwrap().leases[&key].turns, 1);
}

#[test]
fn turning_the_page_gives_the_reading_at_hand_in_the_new_axes() {
    let hub = SensorHub::default();
    hub.enable(Kind::Accelerometer);
    let mut page = hub.page();
    let key = open(&mut page, 1000);
    hub.inject(
        hub.changes()[0].2,
        10.,
        Reading::Accelerometer([1., 2., 3.]),
    );
    assert_eq!(poll(&mut page, key, 10.)["x"], 1.);
    let turned = poll_turned(&mut page, key, 20., 1);
    assert_eq!((&turned["x"], &turned["y"]), (&json!(2.), &json!(-1.)));
}

#[test]
fn a_refused_permission_ends_running_streams_and_new_ones() {
    let hub = SensorHub::default();
    hub.enable(Kind::Accelerometer);
    let mut page = hub.page();
    let key = open(&mut page, 100);
    hub.inject(hub.changes()[0].2, 10., Reading::Accelerometer([1.; 3]));
    hub.revoke(Kind::Accelerometer);
    for (op, key) in [("poll", key), ("open", 0)] {
        let result = page.call(op, key, r#"{"kind":"accelerometer"}"#, 20., 0);
        assert_eq!(result["error"], "E_PERMISSION_DENIED");
    }
}
