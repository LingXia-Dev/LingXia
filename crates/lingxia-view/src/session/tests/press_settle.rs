//! A real press waits on the page: `settle` after the input seq read before it is done only
//! once the page took that input and committed what it did, and fails when no input came.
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

#[test]
fn a_settle_begun_before_the_press_lands_waits_for_its_click() {
    let worker = ViewWorker::spawn("test-press-settle").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    let seq = host
        .automation_request(&serde_json::json!({"op": "inputSeq"}))
        .unwrap()["seq"]
        .clone();
    let call = host
        .automation_request(&serde_json::json!({"op": "settle", "after": seq}))
        .unwrap()["call"]
        .clone();
    assert_eq!(result(&host, &call).unwrap()["done"], false, "no input yet");
    tap(&host, 40.0, 20.0);
    platform.settle(&[&host]);
    assert_eq!(result(&host, &call).unwrap()["done"], true);
    assert_eq!(count(&host), "1", "done means the click's effect shows");
}

#[test]
fn a_press_that_never_reaches_the_page_fails_its_settle() {
    let worker = ViewWorker::spawn("test-press-settle-lost").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    let seq = host
        .automation_request(&serde_json::json!({"op": "inputSeq"}))
        .unwrap()["seq"]
        .clone();
    let call = host
        .automation_request(&serde_json::json!({"op": "settle", "after": seq}))
        .unwrap()["call"]
        .clone();
    platform.advance_clocked(&[&host], Duration::from_millis(300));
    let error = result(&host, &call).unwrap_err();
    assert!(
        error.contains("the press never reached the page"),
        "{error}"
    );
    assert_eq!(count(&host), "0");
}
