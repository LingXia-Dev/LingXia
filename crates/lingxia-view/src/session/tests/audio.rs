//! A page's Web Audio end to end: its JS reaches the mixer through the session's host functions.
use crate::ViewSession;
use crate::audio::engine;
use std::sync::{Mutex, MutexGuard};

/// Every page mixes into the one process-wide engine, so a test reading `render_now` would hear
/// the others: each holds this until its page is dropped.
fn alone() -> MutexGuard<'static, ()> {
    static MIXER: Mutex<()> = Mutex::new(());
    MIXER.lock().unwrap_or_else(|p| p.into_inner())
}

fn page() -> ViewSession {
    let module = super::source("function render(){return h('view',{})}");
    let mut page = ViewSession::new(&module).unwrap();
    page.layout(100, 100, 1.0).unwrap();
    page
}

#[test]
fn a_page_buffer_plays_through_the_mixer() {
    let _alone = alone();
    let page = page();
    page.eval(
        "const context = new AudioContext();
         if (context.state !== 'running') throw Error('state ' + context.state);
         const buffer = context.createBuffer(1, 4800, context.sampleRate);
         buffer.getChannelData(0).fill(0.5);
         const source = new AudioBufferSourceNode(context, { buffer, loop: true });
         const gain = context.createGain();
         gain.gain.value = 0.5;
         source.connect(gain).connect(context.destination);
         source.start();
         if (Math.abs(gain.gain.value - 0.5) > 1e-6) throw Error('gain ' + gain.gain.value);",
    )
    .unwrap();
    page.flush_audio();
    let heard = (0..20).any(|_| {
        engine()
            .render_now(512)
            .iter()
            .any(|s| (s - 0.25).abs() < 1e-3)
    });
    assert!(heard, "the looped buffer reaches the output at gain 0.5");
}

#[test]
fn decoding_garbage_rejects_naming_the_formats() {
    let _alone = alone();
    let mut page = page();
    page.eval(
        "globalThis.decoded = 'pending';
         new AudioContext().decodeAudioData(new Uint8Array([1, 2, 3, 4]).buffer)
           .then(() => { globalThis.decoded = 'decoded'; }, error => { globalThis.decoded = error.name + ': ' + error.message; });",
    )
    .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        page.dispatch_audio().unwrap();
        if page
            .eval("if (globalThis.decoded === 'pending') throw 0")
            .is_ok()
        {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "the decode settles");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    page.eval("if (!/EncodingError: .*wav, ogg \\(Vorbis\\), mp3 and flac/.test(globalThis.decoded)) throw Error(globalThis.decoded)")
        .unwrap();
}

/// Renders a few quanta and lets the page hear what ended.
fn settle(page: &mut ViewSession) {
    for _ in 0..4 {
        page.flush_audio();
        engine().render_now(512);
        page.dispatch_audio().unwrap();
    }
}

fn stats(page: &ViewSession) -> serde_json::Value {
    page.audio_stats().unwrap()["contexts"][0].clone()
}

#[test]
fn one_shot_sources_free_their_slots_natively_and_their_handles_go_inert() {
    let _alone = alone();
    let mut page = page();
    page.eval(
        "globalThis.ctx = new AudioContext();
         globalThis.blip = ctx.createBuffer(1, 16, ctx.sampleRate);
         globalThis.ended = 0;
         globalThis.kept = [];",
    )
    .unwrap();
    // Thousands of plays, each handle kept alive by the page: GC never runs, yet the graph holds
    // only what plays.
    for _ in 0..40 {
        page.eval(
            "for (let i = 0; i < 100; i++) {
               const s = new AudioBufferSourceNode(ctx, { buffer: blip });
               s.onended = () => { ended++; };
               s.connect(ctx.destination);
               s.start();
               kept.push(s);
             }",
        )
        .unwrap();
        settle(&mut page);
    }
    page.eval("if (ended !== 4000) throw Error('ended ' + ended)")
        .unwrap();
    let after = stats(&page);
    assert!(after["slots"].as_u64().unwrap() <= 100, "{after}");
    assert_eq!(after["playing"], 0, "{after}");
    // A new looping source likely takes an old slot; calls on ended handles never reach it.
    page.eval(
        "const tone = ctx.createBuffer(1, 4800, ctx.sampleRate);
         tone.getChannelData(0).fill(0.5);
         globalThis.loop = new AudioBufferSourceNode(ctx, { buffer: tone, loop: true });
         loop.connect(ctx.destination);
         loop.start();
         for (const s of kept) { s.disconnect(); try { s.stop(); } catch {} }",
    )
    .unwrap();
    page.flush_audio();
    let heard = (0..20).any(|_| {
        engine()
            .render_now(512)
            .iter()
            .any(|s| (s - 0.5).abs() < 1e-3)
    });
    assert!(heard, "the loop plays on");
}

#[test]
fn a_gain_fed_by_nothing_is_parked_and_kept() {
    let _alone = alone();
    let mut page = page();
    page.eval(
        "globalThis.ctx = new AudioContext();
         const blip = ctx.createBuffer(1, 16, ctx.sampleRate);
         globalThis.bus = ctx.createGain();
         bus.connect(ctx.destination);
         const s = new AudioBufferSourceNode(ctx, { buffer: blip });
         s.connect(bus);
         s.start();",
    )
    .unwrap();
    settle(&mut page);
    // The source went natively; the bus JS holds stays, and takes a new source.
    assert_eq!(stats(&page)["slots"], 1);
    page.eval(
        "const tone = ctx.createBuffer(1, 4800, ctx.sampleRate);
         tone.getChannelData(0).fill(0.5);
         bus.gain.value = 0.5;
         const fed = new AudioBufferSourceNode(ctx, { buffer: tone, loop: true });
         fed.connect(bus);
         fed.start();",
    )
    .unwrap();
    page.flush_audio();
    let heard = (0..20).any(|_| {
        engine()
            .render_now(512)
            .iter()
            .any(|s| (s - 0.25).abs() < 1e-3)
    });
    assert!(heard, "the parked bus renders again once fed");
}

#[test]
fn a_page_lfo_modulates_a_gain_and_lets_go_of_it() {
    let _alone = alone();
    let mut page = page();
    page.eval(
        "globalThis.ctx = new AudioContext();
         const one = ctx.createBuffer(1, 128, ctx.sampleRate);
         one.getChannelData(0).fill(1);
         const carrier = new AudioBufferSourceNode(ctx, { buffer: one, loop: true });
         globalThis.tremolo = ctx.createGain();
         tremolo.gain.value = 0;
         globalThis.lfo = new OscillatorNode(ctx, { frequency: 375 });
         if (lfo.connect(tremolo.gain) !== undefined) throw Error('connect(param) returns undefined');
         carrier.connect(tremolo).connect(ctx.destination);
         carrier.start();
         lfo.start();",
    )
    .unwrap();
    page.flush_audio();
    let swings = || (0..20).any(|_| engine().render_now(512).iter().any(|s| *s < -0.9));
    assert!(swings(), "the sine passes through the gain");
    page.eval("lfo.disconnect(tremolo.gain)").unwrap();
    settle(&mut page);
    assert!(!swings(), "the gain is back at 0");
}

#[test]
fn a_page_compressor_reports_its_reduction() {
    let _alone = alone();
    let mut page = page();
    page.eval(
        "globalThis.ctx = new AudioContext();
         const one = ctx.createBuffer(1, 128, ctx.sampleRate);
         one.getChannelData(0).fill(1);
         const loud = new AudioBufferSourceNode(ctx, { buffer: one, loop: true });
         globalThis.squash = ctx.createDynamicsCompressor();
         squash.knee.value = 0;
         squash.attack.value = 0;
         loud.connect(squash).connect(ctx.destination);
         loud.start();
         if (squash.reduction !== 0) throw Error('reduction before any sound ' + squash.reduction);",
    )
    .unwrap();
    settle(&mut page);
    // Threshold -24, ratio 12, hard knee: a full-scale signal comes down 22 dB.
    page.eval(
        "if (Math.abs(squash.reduction + 22) > 1e-3) throw Error('reduction ' + squash.reduction)",
    )
    .unwrap();
}

/// An app plays until the shared output stops, not when its last context stops: ending its
/// session sooner would halt the running output under the engine, and a page shown again in
/// that moment would play into a stopped output.
#[test]
fn an_app_stops_playing_when_the_output_stops() {
    static HEARD: Mutex<Vec<bool>> = Mutex::new(Vec::new());
    fn observer(key: &str, _focus: &str, playing: bool) {
        if key == "view:report-test" {
            HEARD
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(playing);
        }
    }
    let _alone = alone();
    crate::audio::set_focus_observer(observer);
    let heard = || HEARD.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let wait = |what: &str, done: &dyn Fn() -> bool| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !done() {
            assert!(std::time::Instant::now() < deadline, "{what}");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    let mut page = page();
    page.set_audio_app(Some("report-test"));
    page.eval("globalThis.context = new AudioContext()")
        .unwrap();
    page.flush_audio();
    wait("the app plays", &|| heard().last() == Some(&true));
    wait("the output starts", &|| engine().output_started());
    page.audio_visible(false).unwrap();
    assert_eq!(
        heard().last(),
        Some(&true),
        "hidden, the app still plays while the output runs"
    );
    wait("the output stops", &|| !engine().output_started());
    wait("then the app stops playing", &|| {
        heard().last() == Some(&false)
    });
    page.audio_visible(true).unwrap();
    wait("shown again, it plays", &|| heard().last() == Some(&true));
}
