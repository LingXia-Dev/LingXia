//! The mixer against what the Web Platform Tests (`webaudio/the-audio-api`) check for the nodes
//! the View ships, rendered offline on a graph with no device.
use super::param::{Event, Kind as Ev, Param};
use super::render::*;
use std::sync::Arc;

const RATE: f64 = 48000.0;

fn graph() -> Graph {
    Graph::new(RATE, 64)
}

fn add(graph: &mut Graph, id: u32, kind: Kind) {
    graph.nodes[id as usize] = Some(Node::new(kind));
}

fn render(graph: &mut Graph, quanta: usize) -> (Vec<f32>, Vec<f32>, Vec<Note>) {
    let (mut left, mut right, mut notes) = (Vec::new(), Vec::new(), Vec::new());
    let mut bus = Bus::default();
    for _ in 0..quanta {
        graph.render(&mut bus);
        notes.extend(graph.notes.drain(..));
        left.extend_from_slice(&bus.data[0]);
        right.extend_from_slice(&bus.data[1]);
    }
    (left, right, notes)
}

fn constant(value: f32, frames: usize, channels: usize) -> Arc<BufferData> {
    Arc::new(BufferData {
        rate: RATE,
        length: frames,
        channels,
        samples: Samples::F32(
            (0..channels)
                .map(|_| vec![value; frames].into_boxed_slice())
                .collect(),
        ),
    })
}

fn ramp_buffer(frames: usize) -> Arc<BufferData> {
    Arc::new(BufferData {
        rate: RATE,
        length: frames,
        channels: 1,
        samples: Samples::F32(vec![
            (0..frames)
                .map(|i| i as f32)
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        ]),
    })
}

fn source(buffer: Arc<BufferData>, start: f64) -> Kind {
    let mut source = Source::new();
    source.buffer = Some(buffer);
    source.schedule = Schedule {
        play: Play::Scheduled,
        start,
        ..Default::default()
    };
    Kind::Source(Box::new(source))
}

fn event(kind: Ev, time: f64, value: f32) -> Event {
    Event { kind, time, value }
}

fn close(actual: f32, expected: f64, tolerance: f64) -> bool {
    (actual as f64 - expected).abs() <= tolerance.max(expected.abs() * tolerance)
}

// audioparam-linearRampToValueAtTime, -exponentialRampToValueAtTime, -setTargetAtTime,
// -setValueCurveAtTime: each frame equals the spec's formula.
#[test]
fn param_automation_follows_the_spec_formulas() {
    let mut p = Param::new(0.0, -1e9, 1e9);
    p.insert(event(Ev::Set, 0.1, 1.0));
    p.insert(event(Ev::Linear, 0.3, 3.0));
    p.insert(event(Ev::Exponential, 0.5, 0.5));
    p.insert(event(Ev::Target(0.05), 0.6, 2.0));
    for i in 0..30 {
        let t = 0.1 + 0.2 * i as f64 / 30.0;
        assert!(
            close(p.value_at(t), 1.0 + 2.0 * (t - 0.1) / 0.2, 1e-6),
            "linear at {t}"
        );
    }
    for i in 0..30 {
        let t = 0.3 + 0.2 * i as f64 / 30.0;
        assert!(
            close(
                p.value_at(t),
                3.0 * (0.5f64 / 3.0).powf((t - 0.3) / 0.2),
                1e-6
            ),
            "exponential at {t}"
        );
    }
    // The exponential ramp's end holds until the target begins, then decays toward 2.
    assert!(close(p.value_at(0.55), 0.5, 1e-6));
    for t in [0.6, 0.62, 0.7, 0.9] {
        assert!(
            close(
                p.value_at(t),
                2.0 + (0.5 - 2.0) * (-(t - 0.6) / 0.05f64).exp(),
                1e-6
            ),
            "target at {t}"
        );
    }
    let mut curve = Param::new(0.0, -1e9, 1e9);
    curve.insert(event(
        Ev::Curve(Arc::from([0.0f32, 1.0, -1.0, 4.0]), 0.3),
        0.0,
        0.0,
    ));
    assert!(close(curve.value_at(0.05), 0.5, 1e-6));
    assert!(close(curve.value_at(0.15), 0.0, 1e-6));
    assert!(close(curve.value_at(0.25), 1.5, 1e-6));
    assert!(
        close(curve.value_at(1.0), 4.0, 1e-6),
        "a curve's last value holds"
    );
}

// audioparam-exponentialRampToValueAtTime: a ramp between values of opposite sign or from 0
// holds its start value.
#[test]
fn an_exponential_ramp_across_zero_holds_its_start() {
    let mut p = Param::new(0.0, -1e9, 1e9);
    p.insert(event(Ev::Set, 0.0, -1.0));
    p.insert(event(Ev::Exponential, 1.0, 1.0));
    assert_eq!(p.value_at(0.5), -1.0);
    assert_eq!(p.value_at(1.0), 1.0);
}

// cancel-scheduled-values, cancelAndHoldAtTime: cancelling removes later events; holding keeps
// the value a ramp had reached.
#[test]
fn cancelling_drops_later_events_and_holding_keeps_the_reached_value() {
    let mut p = Param::new(0.0, -1e9, 1e9);
    p.insert(event(Ev::Set, 0.0, 0.0));
    p.insert(event(Ev::Linear, 1.0, 1.0));
    p.insert(event(Ev::Set, 2.0, 5.0));
    let mut cancelled = p.clone();
    cancelled.cancel(1.5);
    assert_eq!(cancelled.value_at(3.0), 1.0);
    p.cancel_and_hold(0.25);
    assert!(close(p.value_at(0.25), 0.25, 1e-6));
    assert!(
        close(p.value_at(2.5), 0.25, 1e-6),
        "held: {}",
        p.value_at(2.5)
    );
}

// Past events are pruned as time passes, without changing a value.
#[test]
fn pruning_keeps_values_and_drops_spent_events() {
    let mut p = Param::new(0.0, -1e9, 1e9);
    for i in 0..100 {
        p.insert(event(Ev::Set, i as f64 * 0.01, i as f32));
    }
    p.insert(event(Ev::Linear, 2.0, 0.0));
    let before: Vec<f32> = [0.995, 1.2, 1.5, 3.0]
        .iter()
        .map(|t| p.value_at(*t))
        .collect();
    p.prune(1.0);
    assert!(p.events().len() <= 3, "{} events left", p.events().len());
    let after: Vec<f32> = [0.995, 1.2, 1.5, 3.0]
        .iter()
        .skip(1)
        .map(|t| p.value_at(*t))
        .collect();
    assert_eq!(&before[1..], &after[..]);
}

// gain.html: a gain scales every frame, and automation applies per frame.
#[test]
fn gain_scales_its_input_per_frame() {
    let mut g = graph();
    add(&mut g, 2, source(constant(1.0, 4096, 1), 0.0));
    let mut gain = Param::new(1.0, -3.4e38, 3.4e38);
    gain.insert(event(Ev::Set, 0.0, 0.0));
    gain.insert(event(Ev::Linear, 128.0 / RATE, 1.0));
    add(&mut g, 3, Kind::Gain(gain));
    g.connect(2, 3);
    g.connect(3, DESTINATION);
    let (left, right, _) = render(&mut g, 2);
    for i in 0..128 {
        assert!(
            close(left[i], i as f64 / 128.0, 1e-5),
            "frame {i}: {}",
            left[i]
        );
    }
    assert_eq!(left[200], 1.0);
    assert_eq!(left, right, "a mono source reaches both speakers");
}

// stereopannernode-panning: mono and stereo inputs pan with the spec's equal-power gains.
#[test]
fn stereo_panner_matches_the_spec() {
    for pan in [-1.0f32, -0.5, 0.0, 0.3, 1.0] {
        for channels in [1usize, 2] {
            let mut g = graph();
            let buffer = Arc::new(BufferData {
                rate: RATE,
                length: 256,
                channels,
                samples: Samples::F32(
                    (0..channels)
                        .map(|c| vec![if c == 0 { 1.0 } else { 0.5 }; 256].into_boxed_slice())
                        .collect(),
                ),
            });
            add(&mut g, 2, source(buffer, 0.0));
            let mut p = Param::new(0.0, -1.0, 1.0);
            p.set_intrinsic(pan);
            add(&mut g, 3, Kind::StereoPanner(p));
            g.connect(2, 3);
            g.connect(3, DESTINATION);
            let (left, right, _) = render(&mut g, 1);
            let p = pan as f64;
            let (l, r) = if channels == 1 {
                let x = (p + 1.0) / 2.0;
                (
                    (x * std::f64::consts::FRAC_PI_2).cos(),
                    (x * std::f64::consts::FRAC_PI_2).sin(),
                )
            } else if p <= 0.0 {
                let x = p + 1.0;
                (
                    1.0 + 0.5 * (x * std::f64::consts::FRAC_PI_2).cos(),
                    0.5 * (x * std::f64::consts::FRAC_PI_2).sin(),
                )
            } else {
                let x = p;
                (
                    (x * std::f64::consts::FRAC_PI_2).cos(),
                    0.5 + (x * std::f64::consts::FRAC_PI_2).sin(),
                )
            };
            assert!(
                close(left[64], l, 1e-6) && close(right[64], r, 1e-6),
                "pan {pan} channels {channels}: {} {}",
                left[64],
                right[64]
            );
        }
    }
}

// panner-azimuth, panner-equalpower: a source at the listener's right is all right, ahead is
// centred, behind-left mirrors to the left.
#[test]
fn panner_azimuth_follows_the_listener() {
    let listener = [0.0, 0.0, 0.0];
    let (forward, up) = ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0]);
    assert!((azimuth([1.0, 0.0, 0.0], listener, forward, up) - 90.0).abs() < 1e-9);
    assert!((azimuth([-1.0, 0.0, 0.0], listener, forward, up) + 90.0).abs() < 1e-9);
    assert!(azimuth([0.0, 0.0, -1.0], listener, forward, up).abs() < 1e-9);
    assert!((azimuth([0.0, 0.0, 1.0], listener, forward, up).abs() - 180.0).abs() < 1e-9);
    let mut g = graph();
    add(&mut g, 2, source(constant(1.0, 1024, 1), 0.0));
    let mut panner = Panner::new();
    panner.params[0].set_intrinsic(3.0);
    add(&mut g, 3, Kind::Panner(Box::new(panner)));
    g.connect(2, 3);
    g.connect(3, DESTINATION);
    let (left, right, _) = render(&mut g, 1);
    // Inverse distance at 3 m: 1 / (1 + 1 × 2).
    assert!(left[64].abs() < 1e-6, "left {}", left[64]);
    assert!(close(right[64], 1.0 / 3.0, 1e-6), "right {}", right[64]);
}

// distance-linear, distance-inverse, distance-exponential.
#[test]
fn distance_models_match_the_spec() {
    let mut panner = Panner::new();
    (panner.ref_distance, panner.max_distance, panner.rolloff) = (2.0, 20.0, 0.75);
    for d in [0.0, 1.0, 2.0, 5.0, 19.0, 50.0] {
        panner.distance = Distance::Linear;
        let c = f64::clamp(d, 2.0, 20.0);
        assert!((distance_gain(&panner, d) - (1.0 - 0.75 * (c - 2.0) / 18.0)).abs() < 1e-12);
        panner.distance = Distance::Inverse;
        let c = d.max(2.0);
        assert!((distance_gain(&panner, d) - 2.0 / (2.0 + 0.75 * (c - 2.0))).abs() < 1e-12);
        panner.distance = Distance::Exponential;
        assert!((distance_gain(&panner, d) - (c / 2.0).powf(-0.75)).abs() < 1e-12);
    }
}

// A source moving across a quantum changes its gains smoothly: no step between frames.
#[test]
fn a_moving_panner_does_not_step_at_quantum_edges() {
    let mut g = graph();
    add(&mut g, 2, source(constant(1.0, 48000, 1), 0.0));
    let mut panner = Panner::new();
    panner.params[0].insert(event(Ev::Set, 0.0, -5.0));
    panner.params[0].insert(event(Ev::Linear, 0.02, 5.0));
    panner.params[2].set_intrinsic(-1.0);
    add(&mut g, 3, Kind::Panner(Box::new(panner)));
    g.connect(2, 3);
    g.connect(3, DESTINATION);
    let (left, _, _) = render(&mut g, 6);
    let worst = left
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0f32, f32::max);
    assert!(worst < 0.02, "largest step {worst}");
}

// biquad-*: each type's response at DC, the cutoff and Nyquist is the cookbook's.
#[test]
fn biquad_responses_match_the_cookbook() {
    let response = |c: [f64; 5], w: f64| {
        let z = |k: f64| (f64::cos(k * w), -f64::sin(k * w));
        let (n_re, n_im) = (
            c[0] + c[1] * z(1.0).0 + c[2] * z(2.0).0,
            c[1] * z(1.0).1 + c[2] * z(2.0).1,
        );
        let (d_re, d_im) = (
            1.0 + c[3] * z(1.0).0 + c[4] * z(2.0).0,
            c[3] * z(1.0).1 + c[4] * z(2.0).1,
        );
        ((n_re * n_re + n_im * n_im) / (d_re * d_re + d_im * d_im)).sqrt()
    };
    let pi = std::f64::consts::PI;
    let lp = coefficients(Filter::Lowpass, 0.1, 0.0, 0.0);
    assert!((response(lp, 0.0) - 1.0).abs() < 1e-9 && response(lp, pi) < 1e-9);
    let hp = coefficients(Filter::Highpass, 0.1, 0.0, 0.0);
    assert!(response(hp, 0.0) < 1e-9 && (response(hp, pi) - 1.0).abs() < 1e-9);
    // Q is in dB for low- and highpass: 0 dB is a resonance of 1 at the cutoff.
    assert!((response(lp, 0.1 * pi) - 1.0).abs() < 1e-9);
    let peak = coefficients(Filter::Peaking, 0.25, 1.0, 6.0);
    assert!((20.0 * response(peak, 0.25 * pi).log10() - 6.0).abs() < 1e-9);
    let notch = coefficients(Filter::Notch, 0.25, 1.0, 0.0);
    assert!(response(notch, 0.25 * pi) < 1e-9);
    let allpass = coefficients(Filter::Allpass, 0.25, 1.0, 0.0);
    assert!((response(allpass, 0.7) - 1.0).abs() < 1e-9);
    let shelf = coefficients(Filter::Lowshelf, 0.25, 1.0, 12.0);
    assert!((20.0 * response(shelf, 0.0).log10() - 12.0).abs() < 1e-9);
    let shelf = coefficients(Filter::Highshelf, 0.25, 1.0, -9.0);
    assert!((20.0 * response(shelf, pi).log10() + 9.0).abs() < 1e-9);
}

// audiobuffersource-start, -playbackrate-zero/-one-sample-loop, -ended: the playhead starts on its
// frame, moves at the rate asked, loops its region, and ends once.
#[test]
fn buffer_source_starts_on_its_frame_loops_and_ends_once() {
    let mut g = graph();
    add(&mut g, 2, source(ramp_buffer(1000), 100.0 / RATE));
    g.connect(2, DESTINATION);
    let (left, _, notes) = render(&mut g, 10);
    assert!(left[..100].iter().all(|v| *v == 0.0));
    assert_eq!(left[100], 0.0);
    assert_eq!(left[101], 1.0);
    assert_eq!(left[1099], 999.0);
    assert_eq!(left[1100], 0.0, "ends after its last frame");
    assert_eq!(notes, vec![Note::Ended(2)]);

    let mut g = graph();
    let mut s = Source::new();
    s.buffer = Some(ramp_buffer(100));
    s.rate.set_intrinsic(2.0);
    s.looping = true;
    (s.loop_start, s.loop_end) = (10.0 / RATE, 20.0 / RATE);
    s.schedule = Schedule {
        play: Play::Scheduled,
        start: 0.0,
        offset: 12.0 / RATE,
        ..Default::default()
    };
    add(&mut g, 2, Kind::Source(Box::new(s)));
    g.connect(2, DESTINATION);
    let (left, _, notes) = render(&mut g, 2);
    assert_eq!(&left[..6], &[12.0, 14.0, 16.0, 18.0, 10.0, 12.0]);
    assert!(notes.is_empty(), "a loop plays until stopped");
}

// audiobuffersource-duration-loop, audioscheduledsourcenode stop: duration counts buffer time,
// stop() ends at its frame.
#[test]
fn duration_and_stop_end_a_source() {
    let mut g = graph();
    let mut s = Source::new();
    s.buffer = Some(ramp_buffer(1000));
    s.schedule = Schedule {
        play: Play::Scheduled,
        start: 0.0,
        duration: Some(50.0 / RATE),
        ..Default::default()
    };
    add(&mut g, 2, Kind::Source(Box::new(s)));
    g.connect(2, DESTINATION);
    let (left, _, notes) = render(&mut g, 1);
    assert_eq!(left[49], 49.0);
    assert_eq!(left[50], 0.0);
    assert_eq!(notes, vec![Note::Ended(2)]);

    let mut g = graph();
    let mut s = Source::new();
    s.buffer = Some(ramp_buffer(1000));
    s.schedule = Schedule {
        play: Play::Scheduled,
        start: 0.0,
        stop: Some(300.0 / RATE),
        ..Default::default()
    };
    add(&mut g, 2, Kind::Source(Box::new(s)));
    g.connect(2, DESTINATION);
    let (left, _, notes) = render(&mut g, 4);
    assert_eq!(left[299], 299.0);
    assert_eq!(left[300], 0.0);
    assert_eq!(notes, vec![Note::Ended(2)]);
}

// A source nothing connects still ends on time.
#[test]
fn an_unconnected_source_still_ends() {
    let mut g = graph();
    add(&mut g, 2, source(ramp_buffer(200), 0.0));
    let (_, _, notes) = render(&mut g, 3);
    assert_eq!(notes, vec![Note::Ended(2)]);
}

// osc-basic-waveform: a sine at 375 Hz repeats every 128 frames.
#[test]
fn oscillator_sine_has_its_frequency() {
    let mut g = graph();
    let mut osc = Oscillator::new(RATE);
    osc.frequency.set_intrinsic(375.0);
    osc.schedule = Schedule {
        play: Play::Scheduled,
        ..Default::default()
    };
    add(&mut g, 2, Kind::Oscillator(Box::new(osc)));
    g.connect(2, DESTINATION);
    let (left, _, _) = render(&mut g, 2);
    for i in 0..128 {
        let expected = (2.0 * std::f64::consts::PI * 375.0 * i as f64 / RATE).sin();
        assert!(close(left[i], expected, 1e-5), "{i}");
        assert!((left[i] - left[i + 128]).abs() < 1e-4);
    }
}

// A released chain goes once its source ends; a node JS still holds stays.
#[test]
fn released_nodes_go_once_nothing_feeds_them() {
    let mut g = graph();
    add(&mut g, 2, source(ramp_buffer(64), 0.0));
    add(&mut g, 3, Kind::Gain(Param::new(1.0, -1.0, 1.0)));
    add(&mut g, 4, Kind::Gain(Param::new(1.0, -1.0, 1.0)));
    g.connect(2, 3);
    g.connect(3, 4);
    g.connect(4, DESTINATION);
    for id in [2, 3] {
        g.release(id);
    }
    let mut freed = Vec::with_capacity(8);
    render(&mut g, 1);
    g.collect(&mut freed);
    assert_eq!(freed.len(), 2);
    assert!(g.nodes[2].is_none() && g.nodes[3].is_none());
    assert!(g.nodes[4].is_some(), "the master JS holds stays");
    assert!(g.node_mut(4).unwrap().inputs.is_empty());
}

// decodeAudioData resamples to the context's rate and keeps the signal.
#[test]
fn decoding_a_wav_resamples_to_the_context_rate() {
    let (rate, frames) = (44100u32, 4410usize);
    let mut wav = Vec::new();
    let data: Vec<i16> = (0..frames)
        .map(|i| {
            ((2.0 * std::f64::consts::PI * 441.0 * i as f64 / rate as f64).sin() * 16000.0) as i16
        })
        .collect();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + frames as u32 * 2).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&rate.to_le_bytes());
    wav.extend_from_slice(&(rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(frames as u32 * 2).to_le_bytes());
    for s in &data {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    let buffer = super::decode::decode(wav, RATE).unwrap();
    assert_eq!(buffer.channels, 1);
    assert_eq!(buffer.length, 4800);
    let peak = (100..4700)
        .map(|i| buffer.sample(0, i).abs())
        .fold(0.0f32, f32::max);
    assert!((peak - 16000.0 / 32768.0).abs() < 0.01, "peak {peak}");
    let Err(err) = super::decode::decode(b"not audio".to_vec(), RATE) else {
        panic!("text decoded as audio");
    };
    assert!(err.contains(super::decode::FORMATS), "{err}");
}

// An ended one-shot source goes at once though JS still holds it, and its slot is noted free;
// the gain it fed is parked: silent and kept.
#[test]
fn an_ended_source_is_freed_natively_and_what_it_fed_parks() {
    let mut g = graph();
    add(&mut g, 2, source(ramp_buffer(64), 0.0));
    add(&mut g, 3, Kind::Gain(Param::new(1.0, -1.0, 1.0)));
    g.connect(2, 3);
    g.connect(3, DESTINATION);
    let mut freed = Vec::with_capacity(8);
    let (_, _, notes) = render(&mut g, 1);
    assert_eq!(notes, [Note::Ended(2)]);
    g.collect(&mut freed);
    assert_eq!(freed.len(), 1);
    assert!(g.nodes[2].is_none(), "freed without a release");
    assert_eq!(g.notes, [Note::Freed(2)]);
    g.notes.clear();
    assert!(g.node_mut(3).unwrap().inputs.is_empty());
    g.node_mut(3).unwrap().out.data[0].fill(1.0);
    let (left, _, _) = render(&mut g, 1);
    assert!(left.iter().all(|s| *s == 0.0));
    assert_eq!(g.node_mut(3).unwrap().out.data[0][0], 0.0, "parked: silent");
    // Nothing changed since: collecting again frees nothing and notes nothing.
    g.collect(&mut freed);
    assert!(g.nodes[3].is_some() && g.notes.is_empty());
}

fn running_oscillator(frequency: f32) -> Kind {
    let mut osc = Oscillator::new(RATE);
    osc.frequency.set_intrinsic(frequency);
    osc.schedule = Schedule {
        play: Play::Scheduled,
        ..Default::default()
    };
    Kind::Oscillator(Box::new(osc))
}

fn looped(value: f32) -> Kind {
    let Kind::Source(mut s) = source(constant(value, 128, 1), 0.0) else {
        unreachable!()
    };
    s.looping = true;
    Kind::Source(s)
}

fn lfo_input() -> Box<[f32; QUANTUM]> {
    Box::new([0.0; QUANTUM])
}

// audioparam-connect-audioratesignal: a gain at 0 fed by a 375 Hz sine passes the sine itself,
// sample by sample; disconnecting the param leaves the timeline's 0.
#[test]
fn an_lfo_modulates_a_gain_per_sample_until_disconnected() {
    let mut g = graph();
    add(&mut g, 2, looped(1.0));
    add(&mut g, 3, Kind::Gain(Param::new(0.0, -10.0, 10.0)));
    add(&mut g, 4, running_oscillator(375.0));
    g.connect(2, 3);
    g.connect(3, DESTINATION);
    assert!(g.connect_param(4, 3, 0, lfo_input()).is_none());
    // A second edge to the same param keeps its buffer and hands the spare back.
    assert!(g.connect_param(4, 3, 0, lfo_input()).is_some());
    let (left, _, _) = render(&mut g, 2);
    for (i, sample) in left.iter().enumerate() {
        let expected = (2.0 * std::f64::consts::PI * 375.0 * i as f64 / RATE).sin();
        assert!(
            close(*sample, expected, 1e-5),
            "{i}: {sample} vs {expected}"
        );
    }
    g.disconnect_param(4, 3, 0);
    let (left, _, _) = render(&mut g, 1);
    assert!(left.iter().all(|s| *s == 0.0));
}

// A constant 4800 fed to an oscillator at 0 Hz plays 4800 Hz: one period every 10 frames.
#[test]
fn a_signal_drives_an_oscillator_frequency() {
    let mut g = graph();
    add(&mut g, 2, looped(4800.0));
    add(&mut g, 3, running_oscillator(0.0));
    g.connect(3, DESTINATION);
    g.connect_param(2, 3, 0, lfo_input());
    let (left, _, _) = render(&mut g, 1);
    for (i, sample) in left.iter().enumerate() {
        let expected = (2.0 * std::f64::consts::PI * 4800.0 * i as f64 / RATE).sin();
        assert!(close(*sample, expected, 1e-4), "{i}");
    }
}

// A k-rate read (filter, panner, playback rate) takes the input's mean over the quantum.
#[test]
fn a_param_read_once_a_quantum_adds_its_input_mean() {
    let mut p = Param::new(1.0, -10.0, 10.0);
    let mut input = lfo_input();
    for (i, s) in input.iter_mut().enumerate() {
        *s = if i < QUANTUM / 2 { 1.0 } else { 3.0 };
    }
    p.input = Some(input);
    assert_eq!(p.value_at(0.0), 1.0, "an unconnected buffer adds nothing");
    p.modulated = true;
    assert_eq!(p.value_at(0.0), 3.0);
}

// Once nothing reaches it, a never-stopped LFO keeps only its schedule: no samples, no phase;
// a stop still ends it on time.
#[test]
fn an_unreachable_lfo_renders_nothing_and_still_ends_on_time() {
    let mut g = graph();
    add(&mut g, 2, looped(1.0));
    add(&mut g, 3, Kind::Gain(Param::new(0.0, -10.0, 10.0)));
    add(&mut g, 4, running_oscillator(375.0));
    g.connect(2, 3);
    g.connect(3, DESTINATION);
    g.connect_param(4, 3, 0, lfo_input());
    render(&mut g, 1);
    g.disconnect(3, None);
    let phase = |g: &mut Graph| match &g.node_mut(4).unwrap().kind {
        Kind::Oscillator(o) => o.phase,
        _ => unreachable!(),
    };
    let before = phase(&mut g);
    render(&mut g, 4);
    assert_eq!(phase(&mut g), before);
    let stop = g.time() + 0.001;
    if let Some(schedule) = g.node_mut(4).unwrap().schedule_mut() {
        schedule.stop = Some(stop);
    }
    let (_, _, notes) = render(&mut g, 1);
    assert_eq!(notes, [Note::Ended(4)]);
    // Its end drops it from the param it fed.
    let mut freed = Vec::with_capacity(8);
    g.collect(&mut freed);
    assert!(g.node_mut(3).unwrap().param_inputs.is_empty());
}

fn compressor(threshold: f32, knee: f32, ratio: f32, attack: f32) -> Kind {
    let mut c = Compressor::new();
    for (param, value) in c
        .params
        .iter_mut()
        .zip([threshold, knee, ratio, attack, 0.25])
    {
        param.set_intrinsic(value);
    }
    Kind::Compressor(Box::new(c))
}

fn reduction(g: &mut Graph, id: u32) -> f32 {
    match &g.node_mut(id).unwrap().kind {
        Kind::Compressor(c) => {
            f32::from_bits(c.reduction.load(std::sync::atomic::Ordering::Relaxed))
        }
        _ => unreachable!(),
    }
}

// The spec's curve: linear below the knee, 1/ratio above it, quadratic and continuous within.
#[test]
fn the_compression_curve_bends_through_its_knee() {
    assert_eq!(compression_curve(-40.0, -24.0, 0.0, 4.0), -40.0);
    assert_eq!(compression_curve(-8.0, -24.0, 0.0, 4.0), -20.0);
    let (t, k, r) = (-24.0, 30.0, 12.0);
    let edge = |x: f64| compression_curve(x, t, k, r);
    assert!((edge(t - k / 2.0 - 1e-9) - edge(t - k / 2.0 + 1e-9)).abs() < 1e-6);
    assert!((edge(t + k / 2.0 - 1e-9) - edge(t + k / 2.0 + 1e-9)).abs() < 1e-6);
    assert!(edge(t) < t, "the knee already compresses at the threshold");
}

// A full-scale signal at threshold -24, ratio 4, hard knee, instant attack: reduced 18 dB, made
// up 0.6 × 18 dB; a quiet one passes with only the makeup.
#[test]
fn a_compressor_reduces_loud_input_and_makes_up_gain() {
    let mut g = graph();
    add(&mut g, 2, looped(1.0));
    add(&mut g, 3, compressor(-24.0, 0.0, 4.0, 0.0));
    g.connect(2, 3);
    g.connect(3, DESTINATION);
    let (left, _, _) = render(&mut g, 2);
    let expected = 10f64.powf((-18.0 + 10.8) / 20.0);
    assert!(
        left[QUANTUM..].iter().all(|s| close(*s, expected, 1e-4)),
        "{}",
        left[200]
    );
    assert!(close(reduction(&mut g, 3), -18.0, 1e-4));

    let mut g = graph();
    add(&mut g, 2, looped(0.01));
    add(&mut g, 3, compressor(-24.0, 0.0, 4.0, 0.0));
    g.connect(2, 3);
    g.connect(3, DESTINATION);
    let (left, _, _) = render(&mut g, 1);
    assert!(close(left[100], 0.01 * 10f64.powf(10.8 / 20.0), 1e-4));
    assert_eq!(reduction(&mut g, 3), 0.0);
}

// With the default 3 ms attack the reduction grows over the first frames, not at once.
#[test]
fn a_compressor_attack_eases_the_reduction_in() {
    let mut g = graph();
    add(&mut g, 2, looped(1.0));
    add(&mut g, 3, compressor(-24.0, 0.0, 4.0, 0.003));
    g.connect(2, 3);
    g.connect(3, DESTINATION);
    let (left, _, _) = render(&mut g, 4);
    assert!(
        left.windows(2).all(|w| w[1] <= w[0] + 1e-7),
        "falls monotonically"
    );
    assert!(left[0] > 2.0 * left[511], "{} vs {}", left[0], left[511]);
}
