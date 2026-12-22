//! A mouse press on a menu's trigger opens it at once; sliding onto an item and releasing runs
//! it. A finger keeps open-on-release.
use super::*;
use crate::interaction::view::PointerKind;

fn page(platform: &Platform, worker: &Arc<ViewWorker>) -> ViewHost<Fake> {
    let page = source(
        "function render(){const log=useLocal('');const say=s=>()=>log.set(log.value+s);return h('page',{},h('button',{'data-testid':'more',popoverTarget:'m',style:{width:120,height:40}},'More'),h('popover',{id:'m',role:'menu','aria-label':'Actions'},h('button',{role:'menuitem','data-testid':'copy',onClick:say('C'),style:{width:120,height:40}},'Copy'),h('button',{role:'menuitem','data-testid':'paste',onClick:say('P'),style:{width:120,height:40}},'Paste')),h('text',{'data-testid':'log'},log.value||'-'))}",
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

/// The element's centre in device pixels.
fn centre(host: &ViewHost<Fake>, id: &str) -> [f32; 2] {
    let node = query(host, id);
    let r = |key: &str| node["rect"][key].as_f64().unwrap() as f32;
    [
        (r("left") + r("width") / 2.0) * 2.0,
        (r("top") + r("height") / 2.0) * 2.0,
    ]
}

fn pointer(platform: &Platform, host: &ViewHost<Fake>, phase: PointerPhase, at: [f32; 2]) {
    pointer_of(platform, host, phase, at, PointerKind::Mouse);
}

fn pointer_of(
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
        velocity: [0.0; 2],
        min_fling: 50.0,
        ..Default::default()
    });
    platform.settle(&[host]);
    run_frames(platform, host, 2);
}

fn open(host: &ViewHost<Fake>) -> bool {
    query(host, "copy")["exists"].as_bool().unwrap()
}

fn log(host: &ViewHost<Fake>) -> String {
    query(host, "log")["text"].as_str().unwrap().to_owned()
}

#[test]
fn a_press_opens_the_menu_and_a_release_on_an_item_after_sliding_runs_it() {
    let worker = ViewWorker::spawn("test-menu-drag").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    let trigger = centre(&host, "more");
    pointer(&platform, &host, PointerPhase::Down, trigger);
    assert!(open(&host), "open while still pressed");
    let paste = centre(&host, "paste");
    pointer(&platform, &host, PointerPhase::Move, paste);
    pointer(&platform, &host, PointerPhase::Up, paste);
    assert_eq!(log(&host), "P");
    assert!(!open(&host), "the item closes its menu");
}

#[test]
fn a_tap_on_the_trigger_leaves_the_menu_open_and_a_release_off_the_items_runs_nothing() {
    let worker = ViewWorker::spawn("test-menu-drag-tap").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    let trigger = centre(&host, "more");
    pointer(&platform, &host, PointerPhase::Down, trigger);
    pointer(&platform, &host, PointerPhase::Up, trigger);
    assert!(open(&host), "a tap opens it, as before");
    assert_eq!(log(&host), "-");
    // Pressed again it closes; pressed once more and slid off the items, nothing runs.
    pointer(&platform, &host, PointerPhase::Down, trigger);
    pointer(&platform, &host, PointerPhase::Up, trigger);
    assert!(!open(&host));
    pointer(&platform, &host, PointerPhase::Down, trigger);
    let away = [trigger[0] + 500.0, trigger[1]];
    pointer(&platform, &host, PointerPhase::Move, away);
    pointer(&platform, &host, PointerPhase::Up, away);
    assert!(open(&host));
    assert_eq!(log(&host), "-");
}

#[test]
fn a_finger_on_the_trigger_opens_the_menu_on_release_only() {
    let worker = ViewWorker::spawn("test-menu-drag-touch").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    let trigger = centre(&host, "more");
    pointer_of(
        &platform,
        &host,
        PointerPhase::Down,
        trigger,
        PointerKind::Touch,
    );
    assert!(!open(&host), "a scroll may still start here");
    pointer_of(
        &platform,
        &host,
        PointerPhase::Up,
        trigger,
        PointerKind::Touch,
    );
    assert!(open(&host));
}

#[test]
fn a_link_in_text_can_open_a_menu() {
    let worker = ViewWorker::spawn("test-menu-drag-link").unwrap();
    let platform = Platform::new(&[&worker]);
    let page = source(
        "function render(){return h('page',{},h('text',{style:{width:120,height:40}},h('link',{'data-testid':'more',popoverTarget:'m'},'More')),h('popover',{id:'m',role:'menu','aria-label':'Actions'},h('button',{role:'menuitem','data-testid':'copy',onClick(){}},'Copy')))}",
    );
    let host = platform.host(&worker, &page, false);
    host.set_visible(true);
    platform.settle(&[&host]);
    let trigger = centre(&host, "more");
    pointer(&platform, &host, PointerPhase::Down, trigger);
    assert!(open(&host));
}
