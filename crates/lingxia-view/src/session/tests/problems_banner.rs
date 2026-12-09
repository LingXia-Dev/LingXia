//! A dev session's build-problems banner copies every diagnostic on a press, keeps that press
//! from the page beneath, and reads as a button whose text is the whole report.
use super::*;
use crate::interaction::view::AccessibilityAction;
use crate::semantics::projection::{PROBLEMS_ID, SemanticNode};

const REPORT: &str = "5 type errors\n\
    pages/a.tsx:1:1: TS2345: one\n  detail of one\n\
    pages/b.tsx:2:1: TS2345: two\npages/c.tsx:3:1: TS2345: three\n\
    pages/d.tsx:4:1: TS2345: four\npages/e.tsx:5:1: TS2345: five";

fn tap(platform: &Platform, host: &ViewHost<Fake>, [x, y]: [f32; 2]) {
    for phase in [PointerPhase::Down, PointerPhase::Up] {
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
    platform.settle(&[host]);
}

fn presses(host: &ViewHost<Fake>) -> String {
    host.automation_request(&serde_json::json!({"op": "query", "css": "[data-testid=\"n\"]"}))
        .unwrap()["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn banner(host: &ViewHost<Fake>) -> Option<SemanticNode> {
    host.semantics(|projection, _| {
        let projection = projection.unwrap();
        projection
            .roots()
            .first()
            .filter(|id| **id == PROBLEMS_ID)
            .and_then(|id| projection.node(*id))
    })
}

fn copies(host: &ViewHost<Fake>) -> Vec<String> {
    host.adapter().log.lock().unwrap().copied.clone()
}

#[test]
fn a_press_on_the_problems_banner_copies_every_diagnostic_and_never_reaches_the_page() {
    let worker = ViewWorker::spawn("test-problems-banner").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = platform.host(
        &worker,
        &source(
            "function render(){const n=useLocal(0);return h('page',{},h('button',{'data-testid':'b',onClick(){n.set(n.value+1)},style:{height:300}},'B'),h('text',{'data-testid':'n'},String(n.value)))}",
        ),
        false,
    );
    host.set_visible(true);
    platform.settle(&[&host]);
    assert!(banner(&host).is_none(), "a clean project shows no banner");

    host.update_environment(
        &serde_json::json!({"kind": "devProblems", "report": REPORT}).to_string(),
    )
    .unwrap();
    platform.settle(&[&host]);
    let node = banner(&host).expect("the banner reads first");
    assert_eq!(
        node.text, REPORT,
        "its text is the whole report, details and all"
    );
    assert_eq!(
        node.value.as_deref(),
        Some(REPORT),
        "native accessibility reads it as the value"
    );
    assert!(node.name.starts_with("5 type errors"), "{}", node.name);
    let dumped = host.semantics(|projection, _| crate::semantics::query::tree(projection.unwrap()));
    assert_eq!(
        dumped["nodes"][0]["value"], REPORT,
        "a tree dump carries it too"
    );
    let [x, y, w, h] = node.bounds;
    assert!(w > 0.0 && h > 0.0);

    tap(&platform, &host, [x + w / 2.0, y + h / 2.0]);
    assert_eq!(copies(&host), [REPORT]);
    assert_eq!(
        presses(&host),
        "0",
        "the button under the banner never heard the press"
    );

    assert!(host.accessibility(PROBLEMS_ID, AccessibilityAction::Click));
    assert_eq!(copies(&host).len(), 2, "activating it copies too");

    tap(&platform, &host, [x + w / 2.0, y + h + 40.0]);
    assert_eq!(
        presses(&host),
        "1",
        "below the banner the page takes the press"
    );

    host.update_environment(r#"{"kind":"devProblems","report":null}"#)
        .unwrap();
    platform.settle(&[&host]);
    assert!(banner(&host).is_none());
    tap(&platform, &host, [x + w / 2.0, y + h / 2.0]);
    assert_eq!(
        presses(&host),
        "2",
        "with the project clean the page takes it again"
    );
    assert!(!host.accessibility(PROBLEMS_ID, AccessibilityAction::Click));
}
