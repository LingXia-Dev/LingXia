//! `orientation="vertical"`: the track runs up the box, `min` at the bottom, drawn as the
//! horizontal slider turned a quarter.
use super::*;

/// A 0..100 level in steps of 10, 200 tall, with a track 3 thick that is 6 while held.
fn page(platform: &Platform, worker: &Arc<ViewWorker>) -> ViewHost<Fake> {
    let page = source(
        "function render(){const v=useLocal(30);return h('page',{},h('slider',{'data-testid':'level','aria-label':'Level',orientation:'vertical',bind:v,step:10,className:'thin active:track:thick',style:{height:200}}),h('text',{'data-testid':'now'},String(v.value)))}",
    )
    .replace(
        "__lingxiaPublish(render);",
        "configureClasses([{name:'thin',when:{part:'track'},style:{height:3}},{name:'active:track:thick',when:{state:'active',part:'track'},style:{height:6}}]);__lingxiaPublish(render);",
    );
    let host = platform.host(worker, &page, false);
    host.set_visible(true);
    platform.settle(&[&host]);
    host
}

fn query(host: &ViewHost<Fake>, id: &str) -> serde_json::Value {
    host.automation_request(
        &serde_json::json!({"op": "query", "css": format!("[data-testid=\"{id}\"]")}),
    )
    .unwrap()
}

/// The slider's box: left, top, width, height.
fn rect(host: &ViewHost<Fake>) -> [f32; 4] {
    let node = query(host, "level");
    ["left", "top", "width", "height"].map(|key| node["rect"][key].as_f64().unwrap() as f32)
}

fn now(host: &ViewHost<Fake>) -> String {
    query(host, "now")["text"].as_str().unwrap().to_owned()
}

/// A pointer at `x` and `y` points into the slider's box.
fn pointer(platform: &Platform, host: &ViewHost<Fake>, phase: PointerPhase, x: f32, y: f32) {
    let [left, top, ..] = rect(host);
    host.pointer(Pointer {
        phase,
        x: (left + x) * 2.0,
        y: (top + y) * 2.0,
        slop: 8.0,
        velocity: [0.0; 2],
        min_fling: 50.0,
        ..Default::default()
    });
    run_frames(platform, host, 20);
}

/// The track: the rect in the line colour.
fn track(host: &ViewHost<Fake>) -> Option<[f32; 4]> {
    let line = crate::theme::Palette::builtin(false).role(lingxia_theme::Role::Line);
    host.adapter()
        .log
        .lock()
        .unwrap()
        .rects
        .iter()
        .rev()
        .find(|(color, _)| *color == line)
        .map(|(_, bounds)| *bounds)
}

#[test]
fn a_vertical_slider_is_48_wide_with_its_track_running_up_the_middle() {
    let worker = ViewWorker::spawn("test-vertical-slider").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    let [left, top, width, height] = rect(&host);
    assert_eq!([width, height], [48.0, 200.0], "unsized, a thumb wide");
    let [x, y, w, h] = track(&host).unwrap();
    assert_eq!(w, 3.0, "a line part's height is its thickness");
    // At 30 the range fills the lowest 30 % of the track, from its bottom end.
    let accent = crate::theme::Palette::builtin(false).role(lingxia_theme::Role::AccentSolid);
    let range = host
        .adapter()
        .log
        .lock()
        .unwrap()
        .rects
        .iter()
        .rev()
        .find(|(color, bounds)| *color == accent && bounds[2] == 3.0)
        .map(|(_, bounds)| *bounds)
        .unwrap();
    assert_eq!(range[1] + range[3], top + 176.0, "it starts at the bottom");
    assert!((range[3] - 152.0 * 0.3).abs() < 0.01, "{range:?}");
    assert_eq!(x, left + 24.0 - 1.5, "centred across");
    assert_eq!(
        [y, h],
        [top + 24.0, 152.0],
        "inset by the padding and the thumb's half at each end"
    );
}

#[test]
fn a_press_low_is_low_a_drag_up_raises_it_and_a_sideways_drag_scrolls() {
    let worker = ViewWorker::spawn("test-vertical-slider-press").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    // The track runs from 176 (0) up to 24 (100).
    pointer(&platform, &host, PointerPhase::Down, 24.0, 176.0);
    pointer(&platform, &host, PointerPhase::Up, 24.0, 176.0);
    assert_eq!(now(&host), "0", "the bottom is min");
    pointer(&platform, &host, PointerPhase::Down, 24.0, 176.0);
    let held = track(&host).unwrap();
    assert_eq!(held[2], 6.0, "held, the track thickens across, not along");
    assert_eq!(held[3], 152.0);
    for y in [150.0, 100.0] {
        pointer(&platform, &host, PointerPhase::Move, 24.0, y);
    }
    assert_eq!(now(&host), "50", "dragged to the middle");
    pointer(&platform, &host, PointerPhase::Up, 24.0, 100.0);
    pointer(&platform, &host, PointerPhase::Down, 24.0, 24.0);
    pointer(&platform, &host, PointerPhase::Up, 24.0, 24.0);
    assert_eq!(now(&host), "100", "the top is max");
    // Across the track, a drag is the page's.
    pointer(&platform, &host, PointerPhase::Down, 24.0, 100.0);
    pointer(&platform, &host, PointerPhase::Move, 44.0, 101.0);
    pointer(&platform, &host, PointerPhase::Move, 64.0, 102.0);
    pointer(&platform, &host, PointerPhase::Up, 64.0, 102.0);
    assert_eq!(now(&host), "100", "a sideways drag leaves the value");
}
