//! A table scrolling sideways around a vertical list, its first column sticky: how a finger, a
//! wheel and the focus move it.
use super::*;
use crate::interaction::view::{Key, Wheel, WheelPhase};

/// 200×200 logical; each row is a 100-wide sticky name, then five 100-wide buttons.
const PAGE: &str = "function render(){return h('page',{},h('scroll',{'data-testid':'x',style:{overflowX:'auto',width:200,height:200}},h('view',{style:{width:600}},h(listTag,{'data-testid':'y',count:20,height:()=>40,style:{height:200},row:(i)=>h('view',{style:{flexDirection:'row',height:40,width:600}},h('text',{'data-testid':'lead'+i,style:{position:'sticky',insetInlineStart:0,width:100,height:40,backgroundColor:'#ffffff'}},'Name '+i),...[0,1,2,3,4].map(k=>h('button',{key:String(k),'data-testid':'b'+i+'-'+k,onClick(){},style:{width:100,height:40}},'Cell '+k)))}))))}";

fn shown(platform: &Platform, worker: &Arc<ViewWorker>) -> ViewHost<Fake> {
    let host = platform.host(worker, &source(PAGE), false);
    if let Some(environment) = host.adapter().environment.lock().unwrap().as_mut() {
        (environment.width, environment.height) = (400, 400);
    }
    host.set_visible(true);
    platform.settle(&[&host]);
    run_frames(platform, &host, 2);
    host
}

fn rect(host: &ViewHost<Fake>, id: &str) -> [f32; 2] {
    let found = host
        .automation_request(
            &serde_json::json!({"op": "query", "css": format!("[data-testid=\"{id}\"]")}),
        )
        .unwrap();
    let rect = &found["rect"];
    [
        rect["left"].as_f64().unwrap() as f32,
        rect["top"].as_f64().unwrap() as f32,
    ]
}

fn settle(platform: &Platform, host: &ViewHost<Fake>) {
    platform.settle(&[host]);
    run_frames(platform, host, 4);
}

/// Device pixels at the fake surface's scale of 2.
fn finger(platform: &Platform, host: &ViewHost<Fake>, phase: PointerPhase, x: f32, y: f32) {
    host.pointer(Pointer {
        phase,
        x: x * 2.0,
        y: y * 2.0,
        slop: 8.0,
        velocity: [0.0; 2],
        min_fling: 50_000.0,
        ..Default::default()
    });
    settle(platform, host);
}

fn wheel(platform: &Platform, host: &ViewHost<Fake>, dx: f32, dy: f32) {
    host.wheel(Wheel {
        x: 300.0,
        y: 100.0,
        dx: dx * 2.0,
        dy: dy * 2.0,
        precise: true,
        phase: WheelPhase::Changed,
        modifiers: Default::default(),
        touchpad_pinch: false,
    });
    settle(platform, host);
}

#[test]
fn a_diagonal_drag_over_the_rows_moves_one_axis_only() {
    let worker = ViewWorker::spawn("test-sticky-table-drag").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = shown(&platform, &worker);
    // Mostly sideways: the table moves, the rows stay.
    finger(&platform, &host, PointerPhase::Down, 150.0, 60.0);
    finger(&platform, &host, PointerPhase::Move, 120.0, 50.0);
    finger(&platform, &host, PointerPhase::Move, 90.0, 40.0);
    finger(&platform, &host, PointerPhase::Up, 90.0, 40.0);
    let [x, y] = rect(&host, "b1-0");
    assert!(x < 100.0, "sideways moved: {x}");
    assert_eq!(y, 40.0, "the rows did not move");
    assert_eq!(rect(&host, "lead1"), [0.0, 40.0], "the name holds the edge");
    // Mostly down: the rows move, the table stays where it was.
    finger(&platform, &host, PointerPhase::Down, 150.0, 150.0);
    finger(&platform, &host, PointerPhase::Move, 140.0, 120.0);
    finger(&platform, &host, PointerPhase::Move, 130.0, 90.0);
    finger(&platform, &host, PointerPhase::Up, 130.0, 90.0);
    let [after, down] = rect(&host, "b1-0");
    assert_eq!(after, x, "the table did not move");
    assert!(down < 40.0, "the rows moved: {down}");
}

#[test]
fn a_sideways_wheel_over_the_rows_scrolls_the_table() {
    let worker = ViewWorker::spawn("test-sticky-table-wheel").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = shown(&platform, &worker);
    wheel(&platform, &host, -150.0, 0.0);
    assert_eq!(rect(&host, "b0-0"), [-50.0, 0.0]);
    assert_eq!(rect(&host, "lead0"), [0.0, 0.0]);
    // Inspect names the scroll it holds to sideways, and nothing down: it moves with its row.
    let lead = host
        .automation_request(&serde_json::json!({"op": "query", "css": "[data-testid=\"lead0\"]"}))
        .unwrap();
    assert_eq!(
        lead["sticky"]["x"], "x",
        "named by its scroll's data-testid"
    );
    assert!(lead["sticky"]["y"].is_null(), "{}", lead["sticky"]);
}

#[test]
fn a_cell_focused_under_the_sticky_column_scrolls_clear_of_it() {
    let worker = ViewWorker::spawn("test-sticky-table-reveal").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = shown(&platform, &worker);
    // Scrolled so the first cell sits under the name.
    wheel(&platform, &host, -150.0, 0.0);
    assert_eq!(rect(&host, "b0-0"), [-50.0, 0.0]);
    host.key(Key::Tab, false, false);
    settle(&platform, &host);
    let [x, _] = rect(&host, "b0-0");
    assert!(
        x >= 100.0,
        "the focused cell is clear of the 100-wide name: {x}"
    );
}

#[test]
fn a_focus_reveal_stops_clear_of_a_header_stuck_at_its_inset() {
    let worker = ViewWorker::spawn("test-sticky-inset-reveal").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = platform.host(
        &worker,
        &source(
            "function render(){return h('page',{},h('scroll',{'data-testid':'s',style:{height:200}},h('view',{},\
             h('text',{style:{height:40}},'Title'),\
             h('text',{'data-testid':'head',style:{position:'sticky',top:8,height:30,backgroundColor:'#ffffff'}},'Head'),\
             ...Array.from({length:10},(_,i)=>h('button',{key:String(i),'data-testid':'b'+i,onClick(){},style:{height:40}},'Row '+i)))))}",
        ),
        false,
    );
    if let Some(environment) = host.adapter().environment.lock().unwrap().as_mut() {
        (environment.width, environment.height) = (400, 400);
    }
    host.set_visible(true);
    platform.settle(&[&host]);
    run_frames(&platform, &host, 2);
    wheel(&platform, &host, 0.0, -300.0);
    assert_eq!(rect(&host, "head"), [0.0, 8.0], "stuck 8 below the top");
    assert!(rect(&host, "b0")[1] < 0.0, "{:?}", rect(&host, "b0"));
    host.key(Key::Tab, false, false);
    settle(&platform, &host);
    let [_, y] = rect(&host, "b0");
    assert!(
        y >= 38.0,
        "the focused row is clear of the heading stuck at 8..38: {y}"
    );
}
