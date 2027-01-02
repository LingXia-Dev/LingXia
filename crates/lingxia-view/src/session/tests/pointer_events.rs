//! `onPointer`: an element hears a pointer over it in points of its own content box.
use super::*;

/// An 80 x 60 pad with 5 of padding, its content box at (15, 25), holding a 40 x 30 button;
/// `log` spells each event as `phase@x,y`.
fn pad(axis: &str, scroll: bool) -> String {
    let wrap = if scroll {
        "h('scroll',{style:{height:150}},"
    } else {
        "h('view',{},"
    };
    format!(
        "function render(){{const log=useLocal(''),hits=useLocal(0);const on=e=>log.set(log.value+e.phase+'@'+Math.round(e.x)+','+Math.round(e.y)+' ');return h('page',{{}},{wrap}h('view',{{onPointer:on,pointerAxis:'{axis}','data-testid':'pad',style:{{marginTop:20,marginLeft:10,width:80,height:60,padding:5}}}},h('button',{{'data-testid':'in',onClick(){{hits.set(hits.value+1)}},style:{{width:40,height:30}}}},'B')),h('view',{{style:{{height:900}}}})),h('text',{{'data-testid':'log'}},log.value||'-'),h('text',{{'data-testid':'hits'}},String(hits.value)))}}"
    )
}

fn page(platform: &Platform, worker: &Arc<ViewWorker>, render: &str, fine: bool) -> ViewHost<Fake> {
    let host = platform.host(worker, &source(render), false);
    if let Some(environment) = host.adapter().environment.lock().unwrap().as_mut() {
        environment.value.pointer = if fine {
            crate::protocol::env::Pointer::Fine
        } else {
            crate::protocol::env::Pointer::Coarse
        };
    }
    host.set_visible(true);
    platform.settle(&[&host]);
    host
}

fn text(host: &ViewHost<Fake>, id: &str) -> String {
    host.automation_request(
        &serde_json::json!({"op": "query", "css": format!("[data-testid=\"{id}\"]")}),
    )
    .unwrap()["text"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// A pointer at a logical point; the fake display is 100 x 200 points at 2x.
fn send(host: &ViewHost<Fake>, phase: PointerPhase, x: f32, y: f32) {
    host.pointer(Pointer {
        phase,
        x: x * 2.0,
        y: y * 2.0,
        slop: 8.0,
        velocity: [0.0; 2],
        min_fling: 50.0,
        ..Default::default()
    });
}

fn step(platform: &Platform, host: &ViewHost<Fake>, phase: PointerPhase, x: f32, y: f32) {
    send(host, phase, x, y);
    platform.settle(&[host]);
    run_frames(platform, host, 2);
}

#[test]
fn a_finger_reports_down_move_and_up_in_the_content_box_and_keeps_reporting_outside_it() {
    let worker = ViewWorker::spawn("test-pointer-events").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, &pad("both", false), false);
    step(&platform, &host, PointerPhase::Down, 45.0, 55.0);
    assert_eq!(
        text(&host, "log"),
        "down@30,30 ",
        "at once, from the content box's corner"
    );
    step(&platform, &host, PointerPhase::Move, 55.0, 60.0);
    step(&platform, &host, PointerPhase::Move, 5.0, 10.0);
    step(&platform, &host, PointerPhase::Up, 5.0, 10.0);
    assert_eq!(
        text(&host, "log"),
        "down@30,30 move@40,35 move@-10,-15 up@-10,-15 ",
        "raw, not clamped to the box"
    );
}

#[test]
fn page_coordinates_name_the_point_on_the_page_whatever_the_element() {
    let worker = ViewWorker::spawn("test-pointer-page").unwrap();
    let platform = Platform::new(&[&worker]);
    let render = pad("both", false).replace(
        "log.set(log.value+e.phase+'@'+Math.round(e.x)+','+Math.round(e.y)+' ')",
        "log.set(log.value+e.phase+'@'+Math.round(e.pageX)+','+Math.round(e.pageY)+' ')",
    );
    let host = page(&platform, &worker, &render, false);
    step(&platform, &host, PointerPhase::Down, 45.0, 55.0);
    step(&platform, &host, PointerPhase::Up, 5.0, 10.0);
    assert_eq!(text(&host, "log"), "down@45,55 up@5,10 ");
}

#[test]
fn a_button_inside_still_gets_its_click_and_the_element_hears_that_press() {
    let worker = ViewWorker::spawn("test-pointer-child").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, &pad("both", false), false);
    step(&platform, &host, PointerPhase::Down, 25.0, 35.0);
    step(&platform, &host, PointerPhase::Up, 25.0, 35.0);
    assert_eq!(text(&host, "hits"), "1", "the button clicked");
    assert_eq!(text(&host, "log"), "down@10,10 up@10,10 ");
    // Outside the pad nothing reports.
    step(&platform, &host, PointerPhase::Down, 95.0, 5.0);
    step(&platform, &host, PointerPhase::Up, 95.0, 5.0);
    assert_eq!(text(&host, "log"), "down@10,10 up@10,10 ");
}

#[test]
fn an_axis_the_element_keeps_stays_its_own_and_the_other_goes_to_the_scroll_with_a_cancel() {
    let worker = ViewWorker::spawn("test-pointer-axis").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, &pad("x", true), false);
    // Along x: the element's, wherever it goes next.
    step(&platform, &host, PointerPhase::Down, 45.0, 55.0);
    step(&platform, &host, PointerPhase::Move, 65.0, 56.0);
    step(&platform, &host, PointerPhase::Move, 68.0, 36.0);
    step(&platform, &host, PointerPhase::Up, 68.0, 36.0);
    assert_eq!(
        text(&host, "log"),
        "down@30,30 move@50,31 move@53,11 up@53,11 ",
        "once along x, later vertical movement scrolls nothing"
    );
    // Along y: the scroll takes it and the element hears cancel, then nothing.
    step(&platform, &host, PointerPhase::Down, 45.0, 55.0);
    step(&platform, &host, PointerPhase::Move, 46.0, 40.0);
    step(&platform, &host, PointerPhase::Move, 46.0, 30.0);
    step(&platform, &host, PointerPhase::Up, 46.0, 30.0);
    assert!(
        text(&host, "log").ends_with("up@53,11 down@30,30 cancel@31,15 "),
        "{}",
        text(&host, "log")
    );

    // Undecided movement is held: a drift under the slop reports nothing, and what follows is
    // either the element's moves or the scroll's one cancel.
    let host = page(&platform, &worker, &pad("x", true), false);
    step(&platform, &host, PointerPhase::Down, 45.0, 55.0);
    step(&platform, &host, PointerPhase::Move, 46.0, 53.0);
    step(&platform, &host, PointerPhase::Move, 47.0, 52.0);
    assert_eq!(
        text(&host, "log"),
        "down@30,30 ",
        "nothing until the axis is decided"
    );
    step(&platform, &host, PointerPhase::Move, 60.0, 53.0);
    step(&platform, &host, PointerPhase::Up, 60.0, 53.0);
    assert_eq!(
        text(&host, "log"),
        "down@30,30 move@45,28 up@45,28 ",
        "the held drift is not replayed"
    );
    step(&platform, &host, PointerPhase::Down, 45.0, 55.0);
    step(&platform, &host, PointerPhase::Move, 46.0, 53.0);
    step(&platform, &host, PointerPhase::Move, 47.0, 35.0);
    step(&platform, &host, PointerPhase::Up, 47.0, 35.0);
    assert!(
        text(&host, "log").ends_with("up@45,28 down@30,30 cancel@32,10 "),
        "no move came before the cancel: {}",
        text(&host, "log")
    );

    // `both` keeps a vertical drag too: the scroll under it stays put.
    let host = page(&platform, &worker, &pad("both", true), false);
    step(&platform, &host, PointerPhase::Down, 45.0, 55.0);
    step(&platform, &host, PointerPhase::Move, 46.0, 40.0);
    step(&platform, &host, PointerPhase::Up, 46.0, 40.0);
    assert_eq!(text(&host, "log"), "down@30,30 move@31,15 up@31,15 ");
}

#[test]
fn moves_faster_than_the_page_takes_them_arrive_as_the_latest_position() {
    let worker = ViewWorker::spawn("test-pointer-latest").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, &pad("both", false), false);
    step(&platform, &host, PointerPhase::Down, 45.0, 55.0);
    for x in [50.0, 55.0, 60.0, 65.0, 70.0] {
        send(&host, PointerPhase::Move, x, 55.0);
    }
    platform.settle(&[&host]);
    run_frames(&platform, &host, 2);
    assert_eq!(
        text(&host, "log"),
        "down@30,30 move@35,30 move@55,30 ",
        "the first, then the newest of those that waited"
    );
    // A release first sends the move waiting before it, so the order holds.
    send(&host, PointerPhase::Move, 72.0, 55.0);
    send(&host, PointerPhase::Move, 74.0, 55.0);
    send(&host, PointerPhase::Up, 76.0, 55.0);
    platform.settle(&[&host]);
    run_frames(&platform, &host, 2);
    assert_eq!(
        text(&host, "log"),
        "down@30,30 move@35,30 move@55,30 move@57,30 move@59,30 up@61,30 "
    );
}

#[test]
fn a_mouse_with_no_button_down_hovers_and_leaves() {
    let worker = ViewWorker::spawn("test-pointer-hover").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, &pad("both", false), true);
    let hover = |point: Option<[f32; 2]>| {
        host.hover(point.map(|[x, y]| [x * 2.0, y * 2.0]));
        platform.settle(&[&host]);
        run_frames(&platform, &host, 2);
    };
    hover(Some([45.0, 55.0]));
    hover(Some([50.0, 55.0]));
    assert_eq!(text(&host, "log"), "hover@30,30 hover@35,30 ");
    hover(Some([95.0, 55.0]));
    assert_eq!(text(&host, "log"), "hover@30,30 hover@35,30 leave@80,30 ");
    hover(Some([45.0, 55.0]));
    hover(None);
    assert!(
        text(&host, "log").ends_with("hover@30,30 leave@30,30 "),
        "{}",
        text(&host, "log")
    );
    // A press is down and up from the mouse; no hover while the button is held.
    step(&platform, &host, PointerPhase::Down, 45.0, 55.0);
    hover(Some([50.0, 55.0]));
    step(&platform, &host, PointerPhase::Up, 50.0, 55.0);
    assert!(
        text(&host, "log").ends_with("leave@30,30 down@30,30 up@35,30 "),
        "{}",
        text(&host, "log")
    );
}

/// A pad that reports a value 0..4 and steps it from its handler; `at` reads the value.
fn stepper(axis: &str) -> String {
    format!(
        "function render(){{const i=useLocal(2),log=useLocal('');const on=e=>{{if(e.direction==='increment')i.set(Math.min(4,i.value+1));if(e.direction==='decrement')i.set(Math.max(0,i.value-1));log.set(log.value+e.direction+':keyboard ')}};return h('page',{{}},h('view',{{onPointer(){{}},onAdjust:on,pointerAxis:'{axis}','data-testid':'pad','aria-label':'Sales','aria-valuenow':i.value,'aria-valuemin':0,'aria-valuemax':4,'aria-valuetext':'Month '+i.value,style:{{width:80,height:60}}}}),h('text',{{'data-testid':'at'}},String(i.value)),h('text',{{'data-testid':'log'}},log.value||'-'))}}"
    )
}

#[test]
fn an_element_with_a_value_is_a_keyboard_stop_that_arrows_and_assistive_input_step() {
    use crate::interaction::view::Key;
    let worker = ViewWorker::spawn("test-pointer-step").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, &stepper("x"), true);
    let key = |key: Key| {
        let taken = host.key(key, false, false);
        platform.settle(&[&host]);
        run_frames(&platform, &host, 2);
        taken
    };
    assert!(key(Key::Tab), "it takes keyboard focus");
    assert!(key(Key::Right));
    assert!(key(Key::Right));
    assert_eq!(text(&host, "at"), "4");
    assert!(key(Key::Left));
    assert_eq!(text(&host, "at"), "3");
    assert_eq!(
        text(&host, "log"),
        "increment:keyboard increment:keyboard decrement:keyboard "
    );
    // Assistive tech finds it as a slider at its value.
    let tree = host
        .automation_request(&serde_json::json!({"op": "tree"}))
        .unwrap()
        .to_string();
    assert!(
        tree.contains(r#""name":"Sales""#) && tree.contains(r#""role":"slider""#),
        "{tree}"
    );
    assert!(tree.contains(r#""value":3.0"#), "{tree}");
    // A screen reader's adjust, as automation performs it.
    let act = |name: &str| {
        host.automation_request(&serde_json::json!({"op":"act","css":"[data-testid=\"pad\"]","action":{"kind":"action","name":name}}))
            .unwrap();
        platform.settle(&[&host]);
        run_frames(&platform, &host, 2);
    };
    act("decrement");
    assert_eq!(text(&host, "at"), "2");
    act("increment");
    assert_eq!(text(&host, "at"), "3");

    // On the y axis Up is more.
    let host = page(&platform, &worker, &stepper("y"), true);
    let key = |key: Key| {
        let taken = host.key(key, false, false);
        platform.settle(&[&host]);
        run_frames(&platform, &host, 2);
        taken
    };
    assert!(key(Key::Tab));
    assert!(key(Key::Up));
    assert_eq!(text(&host, "at"), "3");
    assert!(key(Key::Down));
    assert_eq!(text(&host, "at"), "2");

    // Without a value the element observes pointers only: no stop.
    let host = page(&platform, &worker, &pad("both", false), true);
    host.key(Key::Tab, false, false);
    platform.settle(&[&host]);
    host.key(Key::Right, false, false);
    platform.settle(&[&host]);
    run_frames(&platform, &host, 2);
    assert_eq!(text(&host, "log"), "-", "its handler heard no step");
}

#[test]
fn middle_skips_the_field_and_cancels_through_the_innermost_removed_observer() {
    use crate::interaction::view::{PointerButton, PointerKind};
    let worker = ViewWorker::spawn("test-middle-field").unwrap();
    let platform = Platform::new(&[&worker]);
    let render = r#"function render() {
        const log=useLocal(''), show=useLocal(true), value=useLocal('');
        const unexpected=()=>log.set(log.value+'unexpected ');
        const report=e=>{ log.set(log.value+e.phase+':'+e.button+' '); show.set(false) };
        return h('page',{},h('view',{onPointer:unexpected,middleButton:true},
          show.value && h('view',{onPointer:report,middleButton:true},
            h('input',{bind:value,'aria-label':'Field',onFocus:unexpected,style:{width:80,height:40}}))),
          h('text',{'data-testid':'log'},log.value||'-'));
    }"#;
    let host = page(&platform, &worker, render, true);
    let mouse = |phase| Pointer {
        kind: PointerKind::Mouse,
        button: PointerButton::Middle,
        phase,
        x: 20.0,
        y: 20.0,
        ..Default::default()
    };
    assert!(host.pointer(mouse(PointerPhase::Down)));
    platform.settle(&[&host]);
    run_frames(&platform, &host, 3);
    host.pointer(mouse(PointerPhase::Up));
    platform.settle(&[&host]);
    assert!(host.adapter().log.lock().unwrap().editors.is_empty());
    assert_eq!(text(&host, "log"), "down:middle cancel:middle ");
}

#[test]
fn a_press_on_an_element_that_went_away_ends_after_two_more_commits() {
    let mut page = crate::session::ViewSession::new(&source(
        r#"globalThis.shown = true; globalThis.log = '';
        function render() {
          return h('page', {}, globalThis.shown && h('view', {'data-testid':'pad',
            style:{width:40,height:40}, onPointer:e=>{globalThis.log += e.phase + ' '}}));
        }"#,
    ))
    .unwrap();
    let frame = page.layout(240, 100, 1.0).unwrap();
    let node = frame
        .nodes
        .iter()
        .find(|node| node.on_pointer_event.is_some())
        .unwrap();
    let (identity, shown) = (node.identity.to_string(), page.generation());
    let handle = node.on_pointer_event.unwrap().0;
    let report = |page: &mut crate::session::ViewSession, phase: &str| {
        let payload = serde_json::json!({ "phase": phase, "pointerId": 0 }).to_string();
        page.input_report(
            crate::session::InputKind::Pointer,
            shown,
            handle,
            &identity,
            &payload,
        )
        .unwrap()
    };
    assert!(report(&mut page, "down"));
    page.eval("globalThis.shown = false").unwrap();
    for _ in 0..2 {
        page.layout(240, 100, 1.0).unwrap();
    }
    assert!(!report(&mut page, "move"));
    assert!(report(&mut page, "cancel"));
    assert!(!report(&mut page, "cancel"));
    page.eval("if(globalThis.log !== 'down cancel ') throw Error(globalThis.log)")
        .unwrap();
}

/// One finger of several, by its platform id, at a logical point.
fn finger(
    platform: &Platform,
    host: &ViewHost<Fake>,
    id: u64,
    phase: PointerPhase,
    x: f32,
    y: f32,
) {
    host.pointer(Pointer {
        phase,
        id,
        x: x * 2.0,
        y: y * 2.0,
        slop: 8.0,
        ..Default::default()
    });
    platform.settle(&[host]);
    run_frames(platform, host, 2);
}

#[test]
fn every_finger_on_a_multi_pointer_element_reports_with_its_own_id() {
    let worker = ViewWorker::spawn("test-multi-pointer").unwrap();
    let platform = Platform::new(&[&worker]);
    let render = "function render(){const log=useLocal('');return h('page',{},h('view',{multiPointer:true,onPointer:e=>log.set(log.value+e.phase+e.pointerId+' '),'data-testid':'pads',style:{width:100,height:100}}),h('text',{'data-testid':'log'},log.value||'-'))}";
    let host = page(&platform, &worker, render, false);
    finger(&platform, &host, 7, PointerPhase::Down, 10.0, 10.0);
    finger(&platform, &host, 9, PointerPhase::Down, 80.0, 10.0);
    finger(&platform, &host, 7, PointerPhase::Up, 10.0, 10.0);
    finger(&platform, &host, 3, PointerPhase::Down, 50.0, 50.0);
    finger(&platform, &host, 9, PointerPhase::Up, 80.0, 10.0);
    assert_eq!(
        text(&host, "log"),
        "down0 down1 up0 down0 up1 ",
        "page ids are the lowest free, whatever the platform's"
    );
}

#[test]
fn a_window_that_loses_the_keyboard_ends_the_mouse_press_and_leaves_the_finger_and_hover() {
    use crate::interaction::view::{PointerButton, PointerKind};
    let render = r#"function render() {
        const log=useLocal(''), over=useLocal('out');
        return h('page',{},h('view',{multiPointer:true,middleButton:true,style:{width:100,height:100},
            onPointer:e=>log.set(log.value+e.phase+':'+e.pointerType+' '),
            onPointerEnter:()=>over.set('over'),onPointerLeave:()=>over.set('out')}),
          h('text',{'data-testid':'log'},log.value||'-'),h('text',{'data-testid':'over'},over.value));
    }"#;
    for button in [PointerButton::Primary, PointerButton::Middle] {
        let worker = ViewWorker::spawn("test-keyboard-lost").unwrap();
        let platform = Platform::new(&[&worker]);
        let host = page(&platform, &worker, render, true);
        let settle = || {
            platform.settle(&[&host]);
            run_frames(&platform, &host, 2);
        };
        host.hover(Some([20.0, 20.0]));
        settle();
        host.keyboard_lost();
        settle();
        assert_eq!(text(&host, "over"), "over");
        let mouse = |phase| {
            host.pointer(Pointer {
                kind: PointerKind::Mouse,
                button,
                phase,
                id: 9,
                x: 20.0,
                y: 20.0,
                ..Default::default()
            });
            settle();
        };
        finger(&platform, &host, 1, PointerPhase::Down, 80.0, 50.0);
        mouse(PointerPhase::Down);
        host.keyboard_lost();
        settle();
        mouse(PointerPhase::Up);
        finger(&platform, &host, 1, PointerPhase::Move, 50.0, 50.0);
        finger(&platform, &host, 1, PointerPhase::Up, 50.0, 50.0);
        assert_eq!(
            text(&host, "log"),
            "hover:mouse down:touch down:mouse cancel:mouse move:touch up:touch ",
            "{button:?}"
        );
    }
}

const STAGE: &str = "function render(){const zoom=useLocal(1),log=useLocal('');return h('page',{},h('view',{'aria-label':'Photo','data-testid':'stage',style:{width:100,height:100},onPinch:e=>{zoom.set(zoom.value*e.scale);log.set(log.value+e.phase+' ')},onPointer:e=>log.set(log.value+'p'+e.phase+(e.taps?'t':'')+' ')},h('view',{'data-testid':'knob',onPointer:e=>log.set(log.value+'k'+e.phase+' '),style:{width:30,height:30}})),h('text',{'data-testid':'zoom'},zoom.value.toFixed(2)),h('text',{'data-testid':'log'},log.value||'-'))}";

#[test]
fn a_pinch_loses_nothing_and_ends_when_one_finger_is_left_which_reports_on_its_own() {
    let worker = ViewWorker::spawn("test-pinch").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, STAGE, false);
    finger(&platform, &host, 1, PointerPhase::Down, 40.0, 60.0);
    finger(&platform, &host, 2, PointerPhase::Down, 60.0, 60.0);
    // 20 points apart, then 40: the slop inside the first move counts too.
    finger(&platform, &host, 1, PointerPhase::Move, 33.0, 60.0);
    finger(&platform, &host, 2, PointerPhase::Move, 70.0, 60.0);
    finger(&platform, &host, 1, PointerPhase::Move, 30.0, 60.0);
    assert_eq!(text(&host, "zoom"), "2.00");
    finger(&platform, &host, 2, PointerPhase::Up, 70.0, 60.0);
    finger(&platform, &host, 1, PointerPhase::Move, 20.0, 60.0);
    finger(&platform, &host, 1, PointerPhase::Up, 20.0, 60.0);
    let log = text(&host, "log");
    assert!(
        log.starts_with("pdown pcancel start move"),
        "the pinch overrides the element's own report: {log}"
    );
    assert!(
        log.ends_with("end pdown pmove pup "),
        "the finger left owns its gesture and its up is no tap: {log}"
    );
}

#[test]
fn fingers_lifting_one_after_the_other_end_a_pinch_with_no_report() {
    let worker = ViewWorker::spawn("test-pinch-lift").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, STAGE, false);
    finger(&platform, &host, 1, PointerPhase::Down, 40.0, 60.0);
    finger(&platform, &host, 2, PointerPhase::Down, 60.0, 60.0);
    finger(&platform, &host, 1, PointerPhase::Move, 30.0, 60.0);
    finger(&platform, &host, 2, PointerPhase::Move, 70.0, 60.0);
    finger(&platform, &host, 2, PointerPhase::Up, 70.0, 60.0);
    finger(&platform, &host, 1, PointerPhase::Move, 31.0, 60.0);
    finger(&platform, &host, 1, PointerPhase::Up, 31.0, 60.0);
    let log = text(&host, "log");
    assert!(log.ends_with("move end "), "{log}");
}

#[test]
fn a_second_finger_leaves_a_report_that_owns_its_gesture_inside_the_pinch_element() {
    let worker = ViewWorker::spawn("test-pinch-nested").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, STAGE, false);
    finger(&platform, &host, 1, PointerPhase::Down, 10.0, 10.0);
    finger(&platform, &host, 1, PointerPhase::Move, 20.0, 10.0);
    finger(&platform, &host, 2, PointerPhase::Down, 80.0, 80.0);
    finger(&platform, &host, 2, PointerPhase::Move, 90.0, 90.0);
    finger(&platform, &host, 1, PointerPhase::Move, 25.0, 10.0);
    finger(&platform, &host, 2, PointerPhase::Up, 90.0, 90.0);
    finger(&platform, &host, 1, PointerPhase::Up, 25.0, 10.0);
    assert_eq!(text(&host, "zoom"), "1.00");
    assert_eq!(text(&host, "log"), "kdown kmove kmove kup ");
}

#[test]
fn a_scroll_yields_to_a_pinch_whose_second_finger_lands_soon_after_the_first() {
    let render = "function render(){const log=useLocal('');return h('page',{},h('scroll',{'data-testid':'s',style:{height:150}},h('view',{'aria-label':'Map','data-testid':'map',style:{height:120},onPinch:e=>log.set(log.value+e.phase+' ')}),h('view',{style:{height:900}})),h('text',{'data-testid':'log'},log.value||'-'))}";
    for (late, pinches) in [(60, true), (200, false)] {
        let worker = ViewWorker::spawn("test-pinch-grace").unwrap();
        let platform = Platform::new(&[&worker]);
        let host = page(&platform, &worker, render, false);
        let at = |ms: u64| {
            *host.adapter().clock.lock().unwrap() =
                Duration::from_secs(10) + Duration::from_millis(ms)
        };
        at(0);
        host.pointer(Pointer {
            phase: PointerPhase::Down,
            id: 1,
            x: 80.0,
            y: 120.0,
            slop: 8.0,
            ..Default::default()
        });
        at(late / 2);
        // 12 points of drift: past the slop, so the scroll has started.
        host.pointer(Pointer {
            phase: PointerPhase::Move,
            id: 1,
            x: 80.0,
            y: 96.0,
            slop: 8.0,
            ..Default::default()
        });
        at(late);
        host.pointer(Pointer {
            phase: PointerPhase::Down,
            id: 2,
            x: 120.0,
            y: 120.0,
            slop: 8.0,
            ..Default::default()
        });
        host.pointer(Pointer {
            phase: PointerPhase::Move,
            id: 2,
            x: 140.0,
            y: 140.0,
            slop: 8.0,
            ..Default::default()
        });
        platform.settle(&[&host]);
        run_frames(&platform, &host, 2);
        let log = text(&host, "log");
        assert_eq!(log.starts_with("start"), pinches, "{late} ms: {log}");
    }
}

/// `pad` with `pointerHold` in a 150-point scroll; `log` adds `#taps` to a tap's `up`.
fn hold_pad(axis: &str) -> String {
    "function render(){const log=useLocal(''),hits=useLocal(0);const on=e=>log.set(log.value+e.phase+'@'+Math.round(e.x)+','+Math.round(e.y)+(e.taps?'#'+e.taps:'')+' ');return h('page',{},h('scroll',{style:{height:150}},h('view',{onPointer:on,pointerHold:true,pointerAxis:'AXIS','data-testid':'pad',style:{marginTop:20,marginLeft:10,width:80,height:60,padding:5}},h('button',{'data-testid':'in',onClick(){hits.set(hits.value+1)},style:{width:40,height:30}},'B')),h('view',{style:{height:900}})),h('text',{'data-testid':'log'},log.value||'-'),h('text',{'data-testid':'hits'},String(hits.value)))}".replace("AXIS", axis)
}

fn effects(host: &ViewHost<Fake>) -> Vec<Effect> {
    std::mem::take(&mut host.adapter().log.lock().unwrap().effects)
}

#[test]
fn a_hold_fires_on_the_timer_cancels_the_click_and_keeps_the_gesture_from_the_scroll() {
    let worker = ViewWorker::spawn("test-pointer-hold").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, &hold_pad("x"), false);
    effects(&host);
    step(&platform, &host, PointerPhase::Down, 25.0, 35.0);
    assert!(effects(&host).contains(&Effect::ArmLongPress));
    host.long_press();
    platform.settle(&[&host]);
    run_frames(&platform, &host, 2);
    let fired = effects(&host);
    assert!(
        fired.contains(&Effect::Haptic {
            pulse: crate::interaction::view::HapticKind::Selection
        }) && fired.contains(&Effect::ClearPress)
    );
    assert_eq!(
        text(&host, "log"),
        "down@10,10 hold@10,10 ",
        "at the down point"
    );
    // Vertical is not a kept axis, yet after the hold the scroll does not take it.
    step(&platform, &host, PointerPhase::Move, 25.0, 80.0);
    step(&platform, &host, PointerPhase::Up, 25.0, 80.0);
    assert_eq!(
        text(&host, "log"),
        "down@10,10 hold@10,10 move@10,55 up@10,55 ",
        "moves and an up without taps, no cancel"
    );
    assert_eq!(text(&host, "hits"), "0", "the held button does not click");
    // A tap is still a tap.
    step(&platform, &host, PointerPhase::Down, 25.0, 35.0);
    step(&platform, &host, PointerPhase::Up, 25.0, 35.0);
    assert_eq!(text(&host, "hits"), "1");
    assert!(text(&host, "log").ends_with("down@10,10 up@10,10#1 "));
}

#[test]
fn a_move_past_the_slop_before_the_timer_cancels_the_hold() {
    let worker = ViewWorker::spawn("test-pointer-hold-moved").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, &hold_pad("x"), false);
    step(&platform, &host, PointerPhase::Down, 25.0, 35.0);
    effects(&host);
    step(&platform, &host, PointerPhase::Move, 45.0, 36.0);
    assert!(effects(&host).contains(&Effect::CancelLongPress));
    // A timer that fires anyway asks for nothing.
    host.long_press();
    platform.settle(&[&host]);
    assert!(!effects(&host).contains(&Effect::Haptic {
        pulse: crate::interaction::view::HapticKind::Selection
    }));
    step(&platform, &host, PointerPhase::Up, 45.0, 36.0);
    assert_eq!(text(&host, "log"), "down@10,10 move@30,11 up@30,11 ");
}

#[test]
fn pointer_axis_none_keeps_no_axis_from_the_scroll_until_a_hold() {
    let worker = ViewWorker::spawn("test-pointer-axis-none").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, &hold_pad("none"), false);
    assert!(
        [1, -1]
            .iter()
            .all(|&direction| !host.can_scroll_horizontally_at([90.0, 110.0], direction)),
        "nothing kept from the host's back swipe"
    );
    // Sideways, with no scroll to take it: no moves, then an up.
    step(&platform, &host, PointerPhase::Down, 45.0, 55.0);
    step(&platform, &host, PointerPhase::Move, 60.0, 56.0);
    step(&platform, &host, PointerPhase::Up, 60.0, 56.0);
    assert_eq!(text(&host, "log"), "down@30,30 up@45,31 ");
    // Vertically the scroll takes it.
    step(&platform, &host, PointerPhase::Down, 45.0, 55.0);
    step(&platform, &host, PointerPhase::Move, 46.0, 40.0);
    step(&platform, &host, PointerPhase::Up, 46.0, 40.0);
    assert!(
        text(&host, "log").ends_with("up@45,31 down@30,30 cancel@31,15 "),
        "{}",
        text(&host, "log")
    );
    // After a hold the gesture is the element's.
    let host = page(&platform, &worker, &hold_pad("none"), false);
    step(&platform, &host, PointerPhase::Down, 45.0, 55.0);
    host.long_press();
    platform.settle(&[&host]);
    step(&platform, &host, PointerPhase::Move, 46.0, 30.0);
    step(&platform, &host, PointerPhase::Up, 46.0, 30.0);
    assert_eq!(
        text(&host, "log"),
        "down@30,30 hold@30,30 move@31,5 up@31,5 "
    );
}

#[test]
fn a_long_press_for_a_menu_ends_the_report_with_cancel() {
    let worker = ViewWorker::spawn("test-pointer-menu").unwrap();
    let platform = Platform::new(&[&worker]);
    let render = "function render(){const log=useLocal('');return h('page',{},h('scroll',{style:{height:150}},h('view',{onPointer:e=>log.set(log.value+e.phase+' '),'data-testid':'pad',style:{width:80,height:60}},h('view',{onContextMenu(){log.set(log.value+'menu ')},style:{width:40,height:30}})),h('view',{style:{height:900}})),h('text',{'data-testid':'log'},log.value||'-'))}";
    let host = page(&platform, &worker, render, false);
    step(&platform, &host, PointerPhase::Down, 20.0, 15.0);
    host.long_press();
    platform.settle(&[&host]);
    run_frames(&platform, &host, 2);
    step(&platform, &host, PointerPhase::Move, 20.0, 50.0);
    step(&platform, &host, PointerPhase::Up, 20.0, 50.0);
    assert_eq!(
        text(&host, "log"),
        "down menu cancel ",
        "nothing after the cancel"
    );
}

#[test]
fn a_hold_on_a_page_of_a_snapping_pager_survives_the_render_its_down_causes_and_keeps_the_slide() {
    let worker = ViewWorker::spawn("test-pointer-hold-pager").unwrap();
    let platform = Platform::new(&[&worker]);
    let render = "function render(){const at=useLocal(0),log=useLocal('');const on=e=>log.set(log.value+e.phase+' ');return h('page',{},h('scroll',{snapBind:at,style:{width:100,height:50,overflowX:'auto',scrollSnapType:'x',scrollSnapStop:'always'}},h('view',{style:{flexDirection:'row'}},['a','b'].map(k=>h('view',{key:k,onPointer:on,pointerAxis:'none',pointerHold:true,style:{width:100,height:50,flexShrink:0,scrollSnapAlign:'start'}})))),h('text',{'data-testid':'log'},log.value||'-'),h('text',{'data-testid':'page'},String(at.value)))}";
    let host = page(&platform, &worker, render, false);
    effects(&host);
    step(&platform, &host, PointerPhase::Down, 50.0, 25.0);
    let fired = effects(&host);
    let armed = fired
        .iter()
        .rposition(|effect| *effect == Effect::ArmLongPress)
        .expect("the hold arms the timer");
    assert!(
        !fired[armed..].contains(&Effect::CancelLongPress),
        "the render the down caused keeps the timer: {fired:?}"
    );
    host.long_press();
    platform.settle(&[&host]);
    run_frames(&platform, &host, 2);
    step(&platform, &host, PointerPhase::Move, 10.0, 25.0);
    step(&platform, &host, PointerPhase::Up, 10.0, 25.0);
    assert_eq!(text(&host, "log"), "down hold move up ");
    assert_eq!(
        text(&host, "page"),
        "0",
        "the slide after the hold does not page"
    );
}

/// A `repeat` button that counts its presses and disables itself at 9; `log` spells each count.
fn repeat_page() -> &'static str {
    "function render(){const n=useLocal(0);return h('page',{},h('button',{'data-testid':'plus',repeat:true,disabled:n.value>=9,onClick(){n.set(n.value+1)},style:{width:60,height:40}},'+'),h('text',{'data-testid':'n'},String(n.value)))}"
}

#[test]
fn a_held_repeat_button_presses_every_100_ms_until_it_lifts_slides_off_or_is_disabled() {
    let worker = ViewWorker::spawn("test-repeat").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, repeat_page(), false);
    effects(&host);
    step(&platform, &host, PointerPhase::Down, 20.0, 15.0);
    assert!(effects(&host).contains(&Effect::ArmLongPress));
    host.long_press();
    platform.settle(&[&host]);
    assert_eq!(text(&host, "n"), "1", "the long press presses once");
    // About 350 ms of frames: three more.
    run_frames(&platform, &host, 21);
    assert_eq!(text(&host, "n"), "4");
    step(&platform, &host, PointerPhase::Up, 20.0, 15.0);
    run_frames(&platform, &host, 21);
    assert_eq!(
        text(&host, "n"),
        "4",
        "the release adds no press and ends the repetition"
    );
    // A tap is one press.
    step(&platform, &host, PointerPhase::Down, 20.0, 15.0);
    step(&platform, &host, PointerPhase::Up, 20.0, 15.0);
    assert_eq!(text(&host, "n"), "5");
    // Held again and slid off, it stops.
    step(&platform, &host, PointerPhase::Down, 20.0, 15.0);
    host.long_press();
    platform.settle(&[&host]);
    assert_eq!(text(&host, "n"), "6");
    step(&platform, &host, PointerPhase::Move, 90.0, 150.0);
    run_frames(&platform, &host, 21);
    assert_eq!(text(&host, "n"), "6", "slid off, no more presses");
    step(&platform, &host, PointerPhase::Up, 90.0, 150.0);
    // Held to its limit, it stops where it is disabled.
    step(&platform, &host, PointerPhase::Down, 20.0, 15.0);
    host.long_press();
    platform.settle(&[&host]);
    run_frames(&platform, &host, 60);
    assert_eq!(text(&host, "n"), "9", "disabled at 9, the repetition ends");
    step(&platform, &host, PointerPhase::Up, 20.0, 15.0);
}

#[test]
fn a_pen_stops_a_repeating_button_before_the_finger_lifts() {
    let worker = ViewWorker::spawn("test-pen-repeat").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, repeat_page(), false);
    step(&platform, &host, PointerPhase::Down, 20.0, 15.0);
    host.long_press();
    platform.settle(&[&host]);
    run_frames(&platform, &host, 21);
    assert_eq!(text(&host, "n"), "4");
    host.pointer(Pointer {
        id: 2,
        kind: crate::interaction::view::PointerKind::Pen,
        x: 160.0,
        y: 200.0,
        ..Default::default()
    });
    run_frames(&platform, &host, 21);
    step(&platform, &host, PointerPhase::Up, 20.0, 15.0);
    assert_eq!(text(&host, "n"), "4");
}

#[test]
fn a_repetition_ends_when_the_host_cancels_and_the_next_tap_still_presses() {
    let worker = ViewWorker::spawn("test-repeat-cancel").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker, repeat_page(), false);
    step(&platform, &host, PointerPhase::Down, 20.0, 15.0);
    host.long_press();
    platform.settle(&[&host]);
    assert_eq!(text(&host, "n"), "1");
    // The window lost focus: no release will come.
    host.cancel();
    platform.settle(&[&host]);
    run_frames(&platform, &host, 21);
    assert_eq!(text(&host, "n"), "1", "cancelled, no more presses");
    step(&platform, &host, PointerPhase::Down, 20.0, 15.0);
    step(&platform, &host, PointerPhase::Up, 20.0, 15.0);
    assert_eq!(text(&host, "n"), "2", "a tap after it is one press");
}

#[test]
fn a_handler_s_haptics_play_once_with_or_without_a_state_change() {
    use crate::interaction::view::HapticKind;
    let worker = ViewWorker::spawn("test-handler-haptic").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(
        &platform,
        &worker,
        "function render(){const n=useLocal(0);const b=(id,run)=>h('button',{'data-testid':id,onClick:run,style:{width:100,height:40}},id);return h('page',{},b('plain',()=>{}),b('idle',()=>haptics('long')),b('step',()=>{haptics();n.set(n.value+1)}),h('text',{'data-testid':'n'},String(n.value)))}",
        false,
    );
    let taps = |y: f32| {
        effects(&host);
        step(&platform, &host, PointerPhase::Down, 20.0, y);
        step(&platform, &host, PointerPhase::Up, 20.0, y);
        effects(&host)
            .into_iter()
            .filter_map(|effect| match effect {
                Effect::Haptic { pulse } => Some(pulse),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(taps(20.0).is_empty(), "a press alone plays none");
    assert_eq!(
        taps(60.0),
        [HapticKind::Long],
        "no change, no frame: it plays after the handler"
    );
    assert_eq!(
        taps(100.0),
        [HapticKind::Selection],
        "with the frame its change causes"
    );
    assert_eq!(text(&host, "n"), "1");
}

#[test]
fn plain_content_claims_both_axes_only_from_overlap_until_the_last_lift() {
    use crate::interaction::view::PointerKind;
    let worker = ViewWorker::spawn("test-pen-claim").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(
        &platform,
        &worker,
        "function render(){return h('view',{})}",
        false,
    );
    let pen = Pointer {
        id: 1,
        kind: PointerKind::Pen,
        ..Default::default()
    };
    let finger = Pointer {
        id: 2,
        ..Default::default()
    };
    let claim = Effect::Claim { exclusive: true };
    let release = Effect::Claim { exclusive: false };
    for (first, second) in [(pen, finger), (finger, pen)] {
        effects(&host);
        host.pointer(first);
        assert!(!effects(&host).contains(&claim));
        assert!(!host.can_scroll_horizontally_at([10.0, 10.0], -1));
        assert!(!host.can_scroll_vertically_at([10.0, 10.0], -1));
        assert!(!host.holds_touches());
        host.pointer(second);
        let overlap = effects(&host);
        assert!(overlap.contains(&claim) && !overlap.contains(&release));
        assert!(host.can_scroll_horizontally_at([10.0, 10.0], -1));
        assert!(host.holds_touches());
        host.pointer(Pointer {
            phase: PointerPhase::Up,
            ..first
        });
        assert!(!effects(&host).contains(&release));
        assert!(host.can_scroll_vertically_at([10.0, 10.0], -1));
        host.pointer(Pointer {
            phase: PointerPhase::Cancel,
            ..second
        });
        assert!(effects(&host).contains(&release));
        assert!(!host.can_scroll_horizontally_at([10.0, 10.0], -1));
        assert!(!host.can_scroll_vertically_at([10.0, 10.0], -1));
        assert!(!host.holds_touches());
    }
}

#[test]
fn a_pen_pauses_a_snap_only_when_taking_over_a_touch() {
    use crate::interaction::view::PointerKind;
    let worker = ViewWorker::spawn("test-pen-scroll").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(
        &platform,
        &worker,
        "function render(){return h('scroll',{style:{height:100,scrollSnapType:'y'}},...Array.from({length:10},(_,i)=>h('view',{key:String(i),'data-testid':'r'+i,style:{height:40,scrollSnapAlign:'start'}})))}",
        false,
    );
    let top = || {
        host.automation_request(&serde_json::json!({"op":"query","css":"[data-testid=\"r1\"]"}))
            .unwrap()["rect"]["top"]
            .as_f64()
            .unwrap()
    };
    let pen = Pointer {
        id: 2,
        kind: PointerKind::Pen,
        x: 50.0,
        y: 100.0,
        ..Default::default()
    };
    let lift = Pointer {
        phase: PointerPhase::Up,
        ..pen
    };
    let drag = || {
        let before = top();
        send(&host, PointerPhase::Down, 30.0, 80.0);
        send(&host, PointerPhase::Move, 30.0, 24.0);
        platform.settle(&[&host]);
        let held = top();
        assert_eq!(held, before - 52.0);
        held
    };
    for pen_first in [true, false] {
        let held = drag();
        effects(&host);
        host.pointer(pen);
        if pen_first {
            host.pointer(lift);
        }
        send(&host, PointerPhase::Move, 30.0, 10.0);
        run_frames(&platform, &host, 60);
        assert_eq!(top(), held);
        host.pointer(Pointer {
            phase: PointerPhase::Up,
            x: 60.0,
            y: 20.0,
            velocity: [0.0, -900.0],
            ..Default::default()
        });
        if !pen_first {
            run_frames(&platform, &host, 60);
            assert_eq!(top(), held);
            host.pointer(lift);
        }
        run_frames(&platform, &host, 60);
        let sent = effects(&host);
        assert!(sent.contains(&Effect::StopFling));
        assert!(!sent.iter().any(|e| matches!(e, Effect::Fling { .. })));
        assert_eq!(top(), held + 12.0);
    }

    for takeover in [false, true] {
        let held = drag();
        send(&host, PointerPhase::Up, 30.0, 24.0);
        run_frames(&platform, &host, 11);
        platform.settle(&[&host]);
        let moving = top();
        assert!(moving > held && moving < held + 12.0, "spring in progress");
        if takeover {
            send(&host, PointerPhase::Down, 30.0, 80.0);
        }
        host.pointer(pen);
        if takeover {
            send(&host, PointerPhase::Up, 30.0, 80.0);
        }
        run_frames(&platform, &host, 60);
        assert_eq!(top(), if takeover { moving } else { held + 12.0 });
        if takeover {
            host.pointer(lift);
        } else {
            let moved = Pointer {
                phase: PointerPhase::Move,
                y: 60.0,
                ..pen
            };
            host.pointer(moved);
            platform.settle(&[&host]);
            assert_eq!(top(), held + 12.0 - 16.0);
            host.pointer(Pointer {
                phase: PointerPhase::Cancel,
                ..moved
            });
        }
        run_frames(&platform, &host, 60);
        assert_eq!(top(), held + 12.0);
    }
}

#[test]
fn a_touch_handle_cannot_move_the_selection_after_pen_takeover() {
    use crate::interaction::view::PointerKind;
    let worker = ViewWorker::spawn("test-pen-handle").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(
        &platform,
        &worker,
        "function render(){return h('text',{style:{userSelect:'text'}},'hello world')}",
        false,
    );
    let identity = host.snapshot().unwrap().frame.nodes[0].identity.to_string();
    host.set_text_selection(identity.clone(), 0, 5);
    platform.settle(&[&host]);
    host.text_handle_drag(true);
    let pen = Pointer {
        id: 7,
        kind: PointerKind::Pen,
        x: 60.0,
        y: 200.0,
        ..Default::default()
    };
    host.pointer(pen);
    host.move_text_selection(identity.clone(), 1, [2.0, 5.0]);
    host.pointer(Pointer {
        phase: PointerPhase::Cancel,
        ..pen
    });
    host.move_text_selection(identity, 1, [2.0, 5.0]);
    platform.settle(&[&host]);
    assert_eq!(
        host.snapshot().unwrap().frame.nodes[0].selection_range,
        Some([0, 5])
    );
}
