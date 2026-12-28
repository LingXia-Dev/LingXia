//! A real press waits for the end of the press and the frame its effects produced.
//! `owedFrame` names the frame a shown page still owes, whoever asked for it.
use super::*;

fn count(host: &ViewHost<Fake>) -> String {
    host.automation_request(&serde_json::json!({"op": "query", "css": "[data-testid=\"n\"]"}))
        .unwrap()["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn result(host: &ViewHost<Fake>, call: &serde_json::Value) -> Result<serde_json::Value, String> {
    host.automation_request(&serde_json::json!({"op": "result", "call": call}))
}

fn page(platform: &Platform, worker: &Arc<ViewWorker>) -> ViewHost<Fake> {
    let host = platform.host(
        worker,
        &source(
            "function render(){const n=useLocal(0);return h('page',{},h('button',{'data-testid':'n',onClick:()=>n.set(n.value+1),style:{width:100,height:40}},String(n.value)))}",
        ),
        false,
    );
    host.set_visible(true);
    platform.settle(&[&host]);
    host
}

fn begin_settle(host: &ViewHost<Fake>) -> serde_json::Value {
    let seq = host
        .automation_request(&serde_json::json!({"op": "inputSeq"}))
        .unwrap()["seq"]
        .clone();
    host.automation_request(&serde_json::json!({"op": "settle", "after": seq}))
        .unwrap()["call"]
        .clone()
}

fn mouse(host: &ViewHost<Fake>, phase: PointerPhase) {
    host.pointer(Pointer {
        phase,
        kind: crate::interaction::view::PointerKind::Mouse,
        x: 40.0,
        y: 20.0,
        ..Default::default()
    });
}

#[test]
fn a_settle_begun_before_the_press_lands_waits_for_its_click() {
    let worker = ViewWorker::spawn("test-press-settle").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    let call = begin_settle(&host);
    assert_eq!(result(&host, &call).unwrap()["done"], false, "no input yet");
    mouse(&host, PointerPhase::Down);
    platform.settle(&[&host]);
    assert_eq!(result(&host, &call).unwrap()["done"], false, "still down");
    assert_eq!(count(&host), "0");
    mouse(&host, PointerPhase::Up);
    platform.settle(&[&host]);
    assert_eq!(result(&host, &call).unwrap()["done"], true);
    assert_eq!(count(&host), "1", "done means the click's effect shows");

    let call = begin_settle(&host);
    pointer(&host, PointerPhase::Down);
    pointer(&host, PointerPhase::Cancel);
    platform.settle(&[&host]);
    assert_eq!(result(&host, &call).unwrap()["done"], true);
    assert_eq!(count(&host), "1", "cancel ends the press without a click");
}

#[test]
fn a_release_taken_by_another_view_does_not_lose_the_press() {
    let worker = ViewWorker::spawn("test-press-taken").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    let call = begin_settle(&host);
    pointer(&host, PointerPhase::Down);
    platform.settle(&[&host]);
    assert_eq!(result(&host, &call).unwrap()["done"], false);
    platform.advance_clocked(&[&host], Duration::from_millis(300));
    platform.settle(&[&host]);
    assert_eq!(result(&host, &call).unwrap()["done"], true);
    assert_eq!(count(&host), "0");

    let call = begin_settle(&host);
    pointer(&host, PointerPhase::Down);
    host.window_focus(false);
    platform.settle(&[&host]);
    assert_eq!(result(&host, &call).unwrap()["done"], true);

    let call = begin_settle(&host);
    pointer(&host, PointerPhase::Down);
    platform.settle(&[&host]);
    host.park();
    platform.settle(&[&host]);
    assert_eq!(result(&host, &call).unwrap()["done"], true);
}

#[test]
fn a_press_that_never_reaches_the_page_fails_its_settle() {
    let worker = ViewWorker::spawn("test-press-settle-lost").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    let call = begin_settle(&host);
    platform.advance_clocked(&[&host], Duration::from_millis(300));
    let error = result(&host, &call).unwrap_err();
    assert!(
        error.contains("the press never reached the page"),
        "{error}"
    );
    assert_eq!(count(&host), "0");
}

#[test]
fn a_shown_page_owes_a_frame_only_until_it_presents() {
    let worker = ViewWorker::spawn("test-owed-frame").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    let owed = |flight: &serde_json::Value| {
        host.automation_request(&serde_json::json!({"op": "owedFrame", "flight": flight}))
            .unwrap()["flight"]
            .take()
    };
    let none = serde_json::Value::Null;
    assert_eq!(owed(&none), none, "an idle page owes nothing");
    tap(&host, 40.0, 20.0);
    let flight = owed(&none);
    assert!(flight.is_u64(), "{flight}");
    assert_eq!(owed(&flight), flight, "not presented yet");
    platform.settle(&[&host]);
    assert_eq!(count(&host), "1");
    assert_eq!(owed(&flight), none);
    tap(&host, 40.0, 20.0);
    host.set_visible(false);
    assert_eq!(owed(&none), none, "a hidden page owes nobody a frame");
}

#[test]
fn a_page_that_can_draw_nothing_owes_nothing_until_it_can() {
    let worker = ViewWorker::spawn("test-owed-no-size").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    let owed = || {
        host.automation_request(&serde_json::json!({"op": "owedFrame"}))
            .unwrap()["flight"]
            .take()
    };
    tap(&host, 40.0, 20.0);
    assert!(owed().is_u64());
    host.adapter()
        .environment
        .lock()
        .unwrap()
        .as_mut()
        .unwrap()
        .width = 0;
    assert!(owed().is_null(), "a target without a size");
}
