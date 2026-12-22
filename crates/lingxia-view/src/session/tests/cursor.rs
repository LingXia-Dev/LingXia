//! The cursor a mouse or pen shows: each element's own or its kind's, held by a press or drag,
//! found again when content moves under a still pointer, sent only when it changes.
use super::*;
use crate::interaction::cursor::Cursor;
use crate::interaction::view::PointerKind;

fn host_of(
    platform: &Platform,
    worker: &Arc<ViewWorker>,
    body: &str,
    classes: &str,
) -> ViewHost<Fake> {
    let page = source(&format!("function render(){{return {body}}}")).replace(
        "__lingxiaPublish(render);",
        &format!("configureClasses([{classes}]);__lingxiaPublish(render);"),
    );
    let host = platform.host(worker, &page, false);
    host.set_visible(true);
    platform.settle(&[&host]);
    host
}

/// The element's centre in device pixels (the fake surface's scale is 2).
fn centre(host: &ViewHost<Fake>, id: &str) -> [f32; 2] {
    let node = host
        .automation_request(
            &serde_json::json!({"op": "query", "css": format!("[data-testid=\"{id}\"]")}),
        )
        .unwrap();
    let r = |key: &str| node["rect"][key].as_f64().unwrap() as f32;
    [
        (r("left") + r("width") / 2.0) * 2.0,
        (r("top") + r("height") / 2.0) * 2.0,
    ]
}

fn cursors(host: &ViewHost<Fake>) -> Vec<Option<Cursor>> {
    host.adapter().log.lock().unwrap().cursors.clone()
}

fn shown(host: &ViewHost<Fake>) -> Option<Cursor> {
    cursors(host).last().copied().flatten()
}

fn hover(platform: &Platform, host: &ViewHost<Fake>, at: [f32; 2]) -> Option<Cursor> {
    host.hover(Some(at));
    run_frames(platform, host, 2);
    shown(host)
}

fn pointer(
    platform: &Platform,
    host: &ViewHost<Fake>,
    phase: PointerPhase,
    [x, y]: [f32; 2],
    kind: PointerKind,
) {
    host.pointer(Pointer {
        phase,
        kind,
        x,
        y,
        slop: 8.0,
        min_fling: 50.0,
        ..Default::default()
    });
    platform.settle(&[host]);
    run_frames(platform, host, 2);
}

#[test]
fn each_kind_shows_its_own_cursor_and_a_box_passes_its_own_to_its_children() {
    let worker = ViewWorker::spawn("test-cursor-kinds").unwrap();
    let platform = Platform::new(&[&worker]);
    let size = "width:80,height:20";
    let host = host_of(
        &platform,
        &worker,
        &format!(
            "h('page',{{}},\
             h('input',{{'data-testid':'input','aria-label':'Name',value:'x',style:{{{size}}}}}),\
             h('text',{{style:{{{size}}}}},h('link',{{'data-testid':'link',onClick(){{}}}},'Docs')),\
             h('text',{{style:{{{size}}}}},h('link',{{'data-testid':'off',onClick(){{}},disabled:true}},'Off')),\
             h('text',{{'data-testid':'copy',style:{{userSelect:'text',{size}}}}},'select me'),\
             h('button',{{'data-testid':'button',onClick(){{}},style:{{{size}}}}},'Go'),\
             h('view',{{'data-testid':'card',style:{{cursor:'pointer',padding:4}}}},h('view',{{'data-testid':'inner',style:{{{size}}}}}),h('input',{{'data-testid':'nested','aria-label':'Note',value:'y',style:{{{size}}}}})),\
             h('view',{{'data-testid':'reset',style:{{cursor:'crosshair'}}}},h('view',{{'data-testid':'auto',style:{{cursor:'auto',{size}}}}})))"
        ),
        "",
    );
    let expect = [
        ("input", Cursor::Text),
        ("link", Cursor::Pointer),
        ("off", Cursor::Default),
        ("copy", Cursor::Text),
        ("button", Cursor::Default),
        ("inner", Cursor::Pointer),
        ("nested", Cursor::Text),
        ("auto", Cursor::Default),
    ];
    for (id, cursor) in expect {
        assert_eq!(
            hover(&platform, &host, centre(&host, id)),
            Some(cursor),
            "over {id}"
        );
    }
    let sent = cursors(&host).len();
    hover(&platform, &host, centre(&host, "auto"));
    assert_eq!(
        cursors(&host).len(),
        sent,
        "an unchanged cursor is not sent again"
    );
    host.hover(None);
    run_frames(&platform, &host, 2);
    assert_eq!(
        cursors(&host).last(),
        Some(&None),
        "leaving the page lets go of it"
    );
}

#[test]
fn a_press_keeps_its_element_cursor_wherever_the_pointer_goes() {
    let worker = ViewWorker::spawn("test-cursor-press").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = host_of(
        &platform,
        &worker,
        "h('page',{},\
         h('view',{'data-testid':'edge',onPointer(){},pointerAxis:'x',style:{cursor:'col-resize',width:20,height:40}}),\
         h('view',{'data-testid':'pan',onPointer(){},pointerAxis:'both',className:'open active:closed',style:{width:80,height:60}}),\
         h('view',{'data-testid':'plain',style:{width:80,height:60}}))",
        "{name:'open',style:{cursor:'grab'}},{name:'active:closed',when:{state:'active'},style:{cursor:'grabbing'}}",
    );
    let plain = centre(&host, "plain");
    let edge = centre(&host, "edge");
    assert_eq!(hover(&platform, &host, edge), Some(Cursor::ColResize));
    pointer(
        &platform,
        &host,
        PointerPhase::Down,
        edge,
        PointerKind::Mouse,
    );
    pointer(
        &platform,
        &host,
        PointerPhase::Move,
        plain,
        PointerKind::Mouse,
    );
    assert_eq!(
        shown(&host),
        Some(Cursor::ColResize),
        "the resize cursor stays off the edge"
    );
    pointer(
        &platform,
        &host,
        PointerPhase::Up,
        plain,
        PointerKind::Mouse,
    );
    assert_eq!(
        shown(&host),
        Some(Cursor::Default),
        "released, the cursor is the spot's"
    );

    let pan = centre(&host, "pan");
    assert_eq!(hover(&platform, &host, pan), Some(Cursor::Grab));
    pointer(
        &platform,
        &host,
        PointerPhase::Down,
        pan,
        PointerKind::Mouse,
    );
    assert_eq!(
        shown(&host),
        Some(Cursor::Grabbing),
        "active:cursor-* while held"
    );
    pointer(
        &platform,
        &host,
        PointerPhase::Move,
        plain,
        PointerKind::Mouse,
    );
    assert_eq!(shown(&host), Some(Cursor::Grabbing));
    pointer(&platform, &host, PointerPhase::Up, pan, PointerKind::Mouse);
    assert_eq!(shown(&host), Some(Cursor::Grab));
}

#[test]
fn a_reorder_grip_shows_grab_and_grabbing_once_its_row_lifts() {
    let worker = ViewWorker::spawn("test-cursor-reorder").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = host_of(
        &platform,
        &worker,
        "h('page',{},h('view',{onReorder(){},style:{width:100}},['a','b','c'].map(k=>h('view',{key:k,style:{height:40,width:100,flexDirection:'row'}},\
         h('text',{style:{width:60}},k),h('view',{reorderHandle:true,'aria-label':'Reorder '+k,'data-testid':'grip-'+k,style:{width:20,height:20}})))))",
        "",
    );
    let grip = centre(&host, "grip-a");
    assert_eq!(hover(&platform, &host, grip), Some(Cursor::Grab));
    pointer(
        &platform,
        &host,
        PointerPhase::Down,
        grip,
        PointerKind::Mouse,
    );
    assert_eq!(
        shown(&host),
        Some(Cursor::Grab),
        "a press alone lifts nothing"
    );
    pointer(
        &platform,
        &host,
        PointerPhase::Move,
        [grip[0] - 100.0, grip[1] + 60.0],
        PointerKind::Mouse,
    );
    assert_eq!(shown(&host), Some(Cursor::Grabbing), "lifted");
    pointer(
        &platform,
        &host,
        PointerPhase::Move,
        [grip[0] - 100.0, grip[1] + 120.0],
        PointerKind::Mouse,
    );
    assert_eq!(
        shown(&host),
        Some(Cursor::Grabbing),
        "over plain text, still grabbing"
    );
}

#[test]
fn content_scrolling_under_a_still_pointer_changes_its_cursor() {
    use crate::interaction::view::{Wheel, WheelPhase};
    let worker = ViewWorker::spawn("test-cursor-scroll").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = host_of(
        &platform,
        &worker,
        "h('scroll',{style:{height:100}},h('view',{'data-testid':'edge',style:{cursor:'col-resize',height:40}}),...Array.from({length:10},(_,i)=>h('view',{key:String(i),style:{height:40}})))",
        "",
    );
    assert_eq!(
        hover(&platform, &host, [20.0, 20.0]),
        Some(Cursor::ColResize)
    );
    host.wheel(Wheel {
        x: 20.0,
        y: 20.0,
        dx: 0.0,
        dy: -160.0,
        precise: true,
        phase: WheelPhase::Changed,
        modifiers: Default::default(),
        touchpad_pinch: false,
    });
    platform.settle(&[&host]);
    run_frames(&platform, &host, 4);
    assert_eq!(
        shown(&host),
        Some(Cursor::Default),
        "the edge scrolled away"
    );
}

#[test]
fn touch_never_sets_a_cursor() {
    let worker = ViewWorker::spawn("test-cursor-touch").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = host_of(
        &platform,
        &worker,
        "h('page',{},h('view',{'data-testid':'edge',onPointer(){},style:{cursor:'col-resize',width:40,height:40}}))",
        "",
    );
    let edge = centre(&host, "edge");
    pointer(
        &platform,
        &host,
        PointerPhase::Down,
        edge,
        PointerKind::Touch,
    );
    pointer(&platform, &host, PointerPhase::Up, edge, PointerKind::Touch);
    assert!(cursors(&host).is_empty());
}
