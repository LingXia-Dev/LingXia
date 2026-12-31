//! A slider with two values: two sliders over one track. A press goes to the nearer thumb, the
//! thumbs stop at each other, keys move the focused one, and assistive tech meets two sliders.
use super::*;
use crate::interaction::view::Key;
use crate::semantics::projection::Role;

/// A price range of 20 to 60 in steps of 10, with its values and its finished changes as text.
/// The test surface is 100 wide.
fn page(platform: &Platform, worker: &Arc<ViewWorker>) -> ViewHost<Fake> {
    let host = platform.host(
        worker,
        &source(
            "function render(){const r=useLocal([20,60]);const log=useLocal('');return h('page',{},h('slider',{'data-testid':'price','aria-label':'Price',thumbLabels:['From','To'],values:r.value,step:10,style:{width:96,minWidth:0,height:40},onChange(v){r.set(v)},onChangeEnd(v){log.set(log.value+v.join('-')+' ')}}),h('text',{'data-testid':'now'},r.value.join('-')),h('text',{'data-testid':'log'},log.value||'-'))}",
        ),
        false,
    );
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

fn text(host: &ViewHost<Fake>, id: &str) -> String {
    query(host, id)["text"].as_str().unwrap().to_owned()
}

fn values(host: &ViewHost<Fake>) -> [u32; 2] {
    let now = text(host, "now");
    let (lower, upper) = now.split_once('-').unwrap();
    [lower.parse().unwrap(), upper.parse().unwrap()]
}

/// A pointer event `share` of the way along the slider's box.
fn send_pointer(host: &ViewHost<Fake>, phase: PointerPhase, share: f32) {
    let node = query(host, "price");
    let at = |key: &str| node["rect"][key].as_f64().unwrap() as f32;
    host.pointer(Pointer {
        phase,
        x: (at("left") + at("width") * share) * 2.0,
        y: (at("top") + at("height") / 2.0) * 2.0,
        slop: 8.0,
        velocity: [0.0; 2],
        min_fling: 50.0,
        ..Default::default()
    });
}

fn pointer(platform: &Platform, host: &ViewHost<Fake>, phase: PointerPhase, share: f32) {
    send_pointer(host, phase, share);
    run_frames(platform, host, 6);
}

fn tap(platform: &Platform, host: &ViewHost<Fake>, share: f32) {
    pointer(platform, host, PointerPhase::Down, share);
    pointer(platform, host, PointerPhase::Up, share);
}

fn key(platform: &Platform, host: &ViewHost<Fake>, key: Key) {
    host.key(key, false, false);
    platform.settle(&[host]);
    run_frames(platform, host, 2);
}

#[test]
fn a_press_takes_the_nearer_thumb_and_a_drag_stops_at_the_other() {
    let worker = ViewWorker::spawn("test-range-press").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    tap(&platform, &host, 0.02);
    assert_eq!(
        values(&host),
        [0, 60],
        "a press at the start moves the lower"
    );
    tap(&platform, &host, 0.98);
    assert_eq!(
        values(&host),
        [0, 100],
        "a press at the end moves the upper"
    );
    tap(&platform, &host, 0.4);
    let [lower, upper] = values(&host);
    assert!(
        lower > 0 && upper == 100,
        "below the middle the lower is nearer"
    );
    tap(&platform, &host, 0.7);
    let [still, upper] = values(&host);
    assert!(
        still == lower && upper < 100,
        "above it the upper is nearer"
    );
    // The lower thumb, dragged past the upper, stops there; one finished change at the release.
    let before = text(&host, "log");
    pointer(&platform, &host, PointerPhase::Down, 0.4);
    for share in [0.5, 0.7, 0.9, 0.99] {
        pointer(&platform, &host, PointerPhase::Move, share);
    }
    assert_eq!(values(&host), [upper, upper], "they meet and do not cross");
    assert_eq!(
        text(&host, "log"),
        before,
        "held, the change is not finished"
    );
    pointer(&platform, &host, PointerPhase::Up, 0.99);
    assert_eq!(values(&host), [upper, upper]);
    assert_eq!(
        text(&host, "log"),
        format!("{before}{upper}-{upper} "),
        "the release finishes it once"
    );
    // Met, the side of the press picks the thumb, so neither is stuck.
    tap(&platform, &host, 0.3);
    let [lower, kept] = values(&host);
    assert!(lower < upper && kept == upper);
}

#[test]
fn release_at_a_new_step_finishes_only_that_step() {
    let worker = ViewWorker::spawn("test-range-release").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    pointer(&platform, &host, PointerPhase::Down, 0.2);
    // The move rendered new handlers, but the lift still targets the old frame.
    send_pointer(&host, PointerPhase::Move, 0.5);
    drain_without_frames(&platform);
    let before = host.adapter().log.lock().unwrap().rect_history.len();
    send_pointer(&host, PointerPhase::Up, 0.02);
    drain_without_frames(&platform);
    assert_eq!(values(&host), [20, 60]);
    let palette = crate::theme::Palette::builtin(false);
    let line = palette.role(lingxia_theme::Role::Line);
    let accent = palette.role(lingxia_theme::Role::AccentSolid);
    {
        let log = host.adapter().log.lock().unwrap();
        let frames = &log.rect_history[before..];
        assert!(!frames.is_empty(), "the release prepared a frame");
        for rects in frames {
            let (_, track) = rects.iter().find(|(color, _)| *color == line).unwrap();
            let (_, thumb) = rects
                .iter()
                .find(|(color, b)| *color == accent && b[2] == b[3])
                .unwrap();
            assert_eq!(thumb[0] + thumb[2] / 2.0, track[0], "lower thumb at min");
        }
    }
    run_frames(&platform, &host, 6);
    assert_eq!(values(&host), [0, 60]);
    assert_eq!(text(&host, "log"), "0-60 ");

    // Cancellation has no lift value. It closes the last change before the next press.
    pointer(&platform, &host, PointerPhase::Down, 0.02);
    pointer(&platform, &host, PointerPhase::Move, 0.5);
    pointer(&platform, &host, PointerPhase::Cancel, 0.02);
    tap(&platform, &host, 0.98);
    assert_eq!(text(&host, "log"), "0-60 50-60 50-100 ");
}

#[test]
fn a_failed_final_change_still_releases_the_press() {
    log::set_max_level(log::LevelFilter::Trace);
    let worker = ViewWorker::spawn("test-slider-release-error").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = platform.host(&worker, &source(
        "function render(){return h('page',{},h('slider',{'data-testid':'price','aria-label':'Price',\
          value:20,style:{width:96,height:40},onPressChange:e=>console.log(e.pressed?'down':'up'),\
          onChange(){throw Error('change failed')}}))}",
    ), false);
    host.set_visible(true);
    platform.settle(&[&host]);
    pointer(&platform, &host, PointerPhase::Down, 0.2);
    pointer(&platform, &host, PointerPhase::Up, 0.98);
    assert!(host.failure().unwrap().error.contains("change failed"));
    assert_eq!(host.adapter().log.lock().unwrap().console, ["down", "up"]);
}

#[test]
fn keys_move_the_focused_thumb_and_assistive_tech_meets_two_sliders_in_a_group() {
    let worker = ViewWorker::spawn("test-range-keys").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    let focused = |id: &str| query(&host, id)["focused"].as_bool().unwrap_or(false);
    key(&platform, &host, Key::Tab);
    assert!(focused("price-lower"), "the lower thumb is the first stop");
    key(&platform, &host, Key::Right);
    assert_eq!(values(&host), [30, 60]);
    assert_eq!(
        text(&host, "log"),
        "30-60 ",
        "a key step is finished at once"
    );
    for _ in 0..6 {
        key(&platform, &host, Key::Right);
    }
    assert_eq!(values(&host), [60, 60], "it stops at the upper thumb");
    key(&platform, &host, Key::Tab);
    assert!(focused("price-upper"), "the upper thumb is the next stop");
    key(&platform, &host, Key::Left);
    assert_eq!(values(&host), [60, 60], "which cannot go below the lower");
    key(&platform, &host, Key::Right);
    assert_eq!(values(&host), [60, 70]);
    let nodes = host.semantics(|projection, _| {
        let projection = projection.unwrap();
        (0..projection.frame.nodes.len())
            .filter_map(|index| projection.ids.id(index).and_then(|id| projection.node(id)))
            .map(|node| (node.role, node.name.clone(), node.range.clone()))
            .collect::<Vec<_>>()
    });
    assert!(
        nodes
            .iter()
            .any(|(role, name, _)| *role == Role::Group && name == "Price"),
        "{nodes:?}"
    );
    let sliders: Vec<_> = nodes
        .iter()
        .filter(|(role, ..)| *role == Role::Slider)
        .map(|(_, name, range)| {
            let range = range.as_ref().unwrap();
            (name.as_str(), range.min, range.value, range.max)
        })
        .collect();
    assert_eq!(
        sliders,
        [("From", 0.0, 60.0, 70.0), ("To", 60.0, 70.0, 100.0)],
        "each reports the values it can reach"
    );
}

#[test]
fn a_narrow_pair_reads_the_same_place_on_the_track_for_both_thumbs() {
    let worker = ViewWorker::spawn("test-range-narrow").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    let width = |id: &str| query(&host, id)["rect"]["width"].as_f64().unwrap();
    assert_eq!(
        [width("price"), width("price-lower"), width("price-upper")],
        [96.0; 3]
    );
    pointer(&platform, &host, PointerPhase::Down, 0.2);
    pointer(&platform, &host, PointerPhase::Move, 0.5);
    pointer(&platform, &host, PointerPhase::Up, 0.5);
    assert_eq!(values(&host), [50, 60]);
}

#[test]
fn the_two_thumbs_share_one_track_and_the_range_lies_between_them() {
    use crate::scene::paint::Paint;
    let module = source(
        "function render(){return h('page',{},h('slider',{'aria-label':'Price',thumbLabels:['From','To'],values:[20,60],style:{width:224,height:40}}))}",
    );
    let display = crate::ViewSession::new(&module)
        .unwrap()
        .layout(400, 200, 1.0)
        .unwrap();
    let palette = crate::theme::Palette::builtin(false);
    let (line, accent) = (
        palette.role(lingxia_theme::Role::Line),
        palette.role(lingxia_theme::Role::AccentSolid),
    );
    let rects: Vec<_> = display
        .commands
        .iter()
        .filter_map(|paint| match paint {
            Paint::Rect { color, bounds, .. } => Some((*color, *bounds)),
            _ => None,
        })
        .collect();
    let tracks: Vec<_> = rects.iter().filter(|(color, _)| *color == line).collect();
    assert_eq!(tracks.len(), 1, "one track");
    let [left, _, width, _] = tracks[0].1;
    // Thumbs are as tall as wide; the range is a thin line.
    let thumbs: Vec<f32> = rects
        .iter()
        .filter(|(color, bounds)| *color == accent && bounds[2] == bounds[3])
        .map(|(_, bounds)| bounds[0] + bounds[2] / 2.0)
        .collect();
    let ranges: Vec<_> = rects
        .iter()
        .filter(|(color, bounds)| *color == accent && bounds[2] != bounds[3])
        .map(|(_, bounds)| [bounds[0], bounds[0] + bounds[2]])
        .collect();
    let near = |a: f32, b: f32| (a - b).abs() < 0.01;
    let lines: Vec<f32> = rects
        .iter()
        .filter(|(color, bounds)| *color == accent && bounds[2] == bounds[3])
        .map(|(_, bounds)| bounds[1] + bounds[3] / 2.0)
        .collect();
    assert_eq!(thumbs.len(), 2);
    assert!(
        near(lines[0], lines[1]),
        "the thumbs ride one line: {lines:?}"
    );
    assert!(near(thumbs[0], left + width * 0.2) && near(thumbs[1], left + width * 0.6));
    assert_eq!(ranges.len(), 1, "one range");
    assert!(
        near(ranges[0][0], thumbs[0]) && near(ranges[0][1], thumbs[1]),
        "{ranges:?} {thumbs:?}"
    );
}

#[test]
fn every_native_filled_mark_takes_the_solid_accent_roles() {
    use crate::scene::paint::Paint;
    use lingxia_theme::Role;
    let palette = crate::theme::Palette::builtin(false);
    let (fill, ink) = (
        palette.role(Role::AccentSolid),
        palette.role(Role::OnAccentSolid),
    );
    // Each unstyled control with the roles its filled parts must take.
    for (control, roles) in [
        (
            "h('switch',{value:true,onChange(){},'aria-label':'On'})",
            vec![fill],
        ),
        (
            "h('checkbox',{value:true,onChange(){},'aria-label':'On'})",
            vec![fill, ink],
        ),
        (
            "h('checkbox',{value:false,indeterminate:true,onChange(){},'aria-label':'Some'})",
            vec![fill, ink],
        ),
        (
            "h('slider',{'aria-label':'Level',value:40,style:{width:200,height:40}})",
            vec![fill],
        ),
        (
            "h('slider',{'aria-label':'Price',thumbLabels:['From','To'],values:[20,60],style:{width:200,height:40}})",
            vec![fill],
        ),
    ] {
        let module = source(&format!(
            "function render(){{return h('page',{{}},{control})}}"
        ));
        let display = crate::ViewSession::new(&module)
            .unwrap()
            .layout(400, 200, 1.0)
            .unwrap();
        let colors: Vec<[u8; 4]> = display
            .commands
            .iter()
            .filter_map(|paint| match paint {
                Paint::Rect { color, .. } | Paint::Stroke { color, .. } => Some(*color),
                _ => None,
            })
            .collect();
        for role in roles {
            assert!(
                colors.contains(&role),
                "{control} paints {role:?}: {colors:?}"
            );
        }
    }
}

/// The price range upright, 200 tall, its thumbs at 20 and 60.
fn upright(platform: &Platform, worker: &Arc<ViewWorker>) -> ViewHost<Fake> {
    let host = platform.host(
        worker,
        &source(
            "function render(){const r=useLocal([20,60]);return h('page',{},h('slider',{'data-testid':'price','aria-label':'Price',thumbLabels:['From','To'],values:r.value,step:10,orientation:'vertical',style:{height:200},onChange(v){r.set(v)}}),h('text',{'data-testid':'now'},r.value.join('-')))}",
        ),
        false,
    );
    host.set_visible(true);
    platform.settle(&[&host]);
    host
}

/// A pointer `up` of the way up the slider's box and `across` of the way over it.
fn upright_pointer(
    platform: &Platform,
    host: &ViewHost<Fake>,
    phase: PointerPhase,
    across: f32,
    up: f32,
) {
    let node = query(host, "price");
    let at = |key: &str| node["rect"][key].as_f64().unwrap() as f32;
    host.pointer(Pointer {
        phase,
        x: (at("left") + at("width") * across) * 2.0,
        y: (at("top") + at("height") * (1.0 - up)) * 2.0,
        slop: 8.0,
        velocity: [0.0; 2],
        min_fling: 50.0,
        ..Default::default()
    });
    run_frames(platform, host, 6);
}

fn upright_tap(platform: &Platform, host: &ViewHost<Fake>, up: f32) {
    upright_pointer(platform, host, PointerPhase::Down, 0.5, up);
    upright_pointer(platform, host, PointerPhase::Up, 0.5, up);
}

#[test]
fn an_upright_pair_runs_up_from_min_and_keeps_every_rule_of_the_pair() {
    let worker = ViewWorker::spawn("test-range-upright").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = upright(&platform, &worker);
    let box_of = |id: &str| {
        let node = query(&host, id);
        ["left", "top", "width", "height"].map(|key| node["rect"][key].as_f64().unwrap())
    };
    assert_eq!(box_of("price")[2..], [48.0, 200.0], "unsized, a thumb wide");
    assert_eq!(
        box_of("price-lower"),
        box_of("price"),
        "the thumbs share one box"
    );
    assert_eq!(box_of("price-upper"), box_of("price"));
    upright_tap(&platform, &host, 0.02);
    assert_eq!(values(&host), [0, 60], "the bottom is min, the lower's");
    upright_tap(&platform, &host, 0.98);
    assert_eq!(values(&host), [0, 100], "the top is max, the upper's");
    upright_tap(&platform, &host, 0.4);
    let [lower, upper] = values(&host);
    assert!(
        lower > 0 && upper == 100,
        "below the middle the lower is nearer"
    );
    // Dragged up past the upper, the lower stops there.
    upright_pointer(&platform, &host, PointerPhase::Down, 0.5, 0.4);
    for up in [0.5, 0.7, 0.9, 0.99] {
        upright_pointer(&platform, &host, PointerPhase::Move, 0.5, up);
    }
    upright_pointer(&platform, &host, PointerPhase::Up, 0.5, 0.99);
    assert_eq!(values(&host), [100, 100], "they meet and do not cross");
    upright_tap(&platform, &host, 0.3);
    assert_eq!(values(&host)[1], 100);
    let before = values(&host);
    // Across the track, a drag is the page's.
    upright_pointer(&platform, &host, PointerPhase::Down, 0.5, 0.5);
    upright_pointer(&platform, &host, PointerPhase::Move, 0.9, 0.505);
    upright_pointer(&platform, &host, PointerPhase::Move, 1.4, 0.51);
    upright_pointer(&platform, &host, PointerPhase::Up, 1.4, 0.51);
    assert_eq!(values(&host), before, "a sideways drag leaves both values");
}

#[test]
fn on_an_upright_pair_up_and_right_raise_the_focused_thumb_and_each_reads_upright() {
    let worker = ViewWorker::spawn("test-range-upright-keys").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = upright(&platform, &worker);
    let focused = |id: &str| query(&host, id)["focused"].as_bool().unwrap_or(false);
    key(&platform, &host, Key::Tab);
    assert!(focused("price-lower"), "the bottom thumb is the first stop");
    key(&platform, &host, Key::Up);
    assert_eq!(values(&host), [30, 60], "up raises");
    key(&platform, &host, Key::Right);
    assert_eq!(values(&host), [40, 60], "right raises");
    key(&platform, &host, Key::Down);
    assert_eq!(values(&host), [30, 60]);
    key(&platform, &host, Key::Tab);
    assert!(focused("price-upper"), "the top thumb is the next stop");
    key(&platform, &host, Key::Up);
    assert_eq!(values(&host), [30, 70]);
    key(&platform, &host, Key::End);
    assert_eq!(values(&host), [30, 100]);
    let nodes = host.semantics(|projection, _| {
        let projection = projection.unwrap();
        (0..projection.frame.nodes.len())
            .filter_map(|index| projection.ids.id(index).and_then(|id| projection.node(id)))
            .map(|node| {
                (
                    node.role,
                    node.name.clone(),
                    node.range.clone(),
                    node.vertical,
                )
            })
            .collect::<Vec<_>>()
    });
    assert!(
        nodes
            .iter()
            .any(|(role, name, _, vertical)| *role == Role::Group && name == "Price" && !vertical),
        "{nodes:?}"
    );
    let sliders: Vec<_> = nodes
        .iter()
        .filter(|(role, ..)| *role == Role::Slider)
        .map(|(_, name, range, vertical)| (name.as_str(), range.as_ref().unwrap().value, *vertical))
        .collect();
    assert_eq!(
        sliders,
        [("From", 30.0, true), ("To", 100.0, true)],
        "each thumb is upright, with its own name and value, bottom first"
    );
    assert_eq!(
        query(&host, "price-upper")["attributes"]["aria-orientation"],
        "vertical",
        "{}",
        query(&host, "price-upper")
    );
}
