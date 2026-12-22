//! A link button: a card that navigates, holding a button that does not.
use super::*;
use crate::interaction::view::Key;

fn page(platform: &Platform, worker: &Arc<ViewWorker>) -> ViewHost<Fake> {
    let host = platform.host(
        worker,
        &source(
            "function render(){const log=useLocal('');return h('page',{},h('button',{'data-testid':'card','aria-label':'Open card',to:{page:'post'},style:{padding:12,gap:8}},h('text',{'data-testid':'title'},'Title'),h('button',{'data-testid':'like',onClick(){log.set(log.value+'like ')}},'Like')),h('text',{'data-testid':'log'},log.value||'-'))}"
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

fn key(platform: &Platform, host: &ViewHost<Fake>, key: Key) -> bool {
    let taken = host.key(key, false, false);
    platform.settle(&[host]);
    run_frames(platform, host, 2);
    taken
}

#[test]
fn a_link_button_is_a_link_and_its_inner_button_takes_its_own_press() {
    let worker = ViewWorker::spawn("test-link-button").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    assert_eq!(query(&host, "card")["role"], "link");
    let found = host
        .automation_request(&serde_json::json!({"op": "query", "css": "a[data-testid=\"card\"]"}))
        .unwrap();
    assert_eq!(found["exists"], true, "automation types it as a link");
    host.automation_request(&serde_json::json!({"op": "act", "css": "[data-testid=\"like\"]", "action": {"kind": "click"}}))
        .unwrap();
    platform.settle(&[&host]);
    run_frames(&platform, &host, 2);
    assert_eq!(query(&host, "log")["text"], "like ");
}

#[test]
fn enter_follows_a_link_button_and_space_leaves_it_to_the_platform() {
    let worker = ViewWorker::spawn("test-link-button").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    key(&platform, &host, Key::Tab);
    assert_eq!(query(&host, "card")["focused"], true);
    assert!(
        !key(&platform, &host, Key::Space),
        "Space on a link is not consumed"
    );
    assert!(key(&platform, &host, Key::Activate));
    key(&platform, &host, Key::Tab);
    assert_eq!(query(&host, "like")["focused"], true);
    assert!(key(&platform, &host, Key::Space), "Space presses a button");
    assert_eq!(query(&host, "log")["text"], "like ");
}

#[test]
fn a_menu_item_that_navigates_still_presses_on_space() {
    let worker = ViewWorker::spawn("test-link-button-menuitem").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = platform.host(
        &worker,
        &source(
            "function render(){return h('page',{},h('popover',{id:'m',mode:'manual',open:true,role:'menu','aria-label':'More'},h('button',{'data-testid':'card',role:'menuitem',to:{page:'post'}},'Settings')))}",
        ),
        false,
    );
    host.set_visible(true);
    platform.settle(&[&host]);
    assert_eq!(query(&host, "card")["role"], "menuitem");
    key(&platform, &host, Key::Tab);
    assert_eq!(query(&host, "card")["focused"], true);
    assert!(
        key(&platform, &host, Key::Space),
        "its role is menuitem, so Space presses"
    );
}

#[test]
fn a_link_on_a_page_without_logic_asks_its_host_and_takes_its_answer() {
    let worker = ViewWorker::spawn("test-link-button-no-logic").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    key(&platform, &host, Key::Tab);
    assert!(
        key(&platform, &host, Key::Activate),
        "Enter follows the link"
    );
    let messages = host.adapter().log.lock().unwrap().messages.clone();
    assert_eq!(
        messages.len(),
        1,
        "the press reaches the host: {messages:?}"
    );
    let (connection, frame) = &messages[0];
    assert_eq!(*connection, 0, "a page without Logic never connects");
    let frame: serde_json::Value = serde_json::from_str(frame).unwrap();
    assert_eq!(frame["method"], "nav.go");
    assert_eq!(frame["params"], serde_json::json!({"page": "post"}));
    // The host's answer settles the press; a refusal is reported and the page stays up.
    deliver(
        &host,
        ConnectionTicket::new(0),
        serde_json::json!({"v": 2, "kind": "res", "id": frame["id"], "ok": false,
            "error": {"code": "E_NOT_SUPPORTED", "message": "no such page"}}),
    );
    platform.settle(&[&host]);
    run_frames(&platform, &host, 2);
    let warnings = host.adapter().log.lock().unwrap().warnings.clone();
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("no such page")),
        "{warnings:?}"
    );
    assert!(host.failure().is_none(), "{:?}", host.failure());
    // A second press asks again: the first is no longer pending.
    assert!(key(&platform, &host, Key::Activate));
    assert_eq!(host.adapter().log.lock().unwrap().messages.len(), 2);
}

/// Presses the card on a fresh focus and returns the id its `nav.go` reached the host with.
fn press_card(platform: &Platform, host: &ViewHost<Fake>) -> String {
    let before = host.adapter().log.lock().unwrap().messages.len();
    host.automation_request(&serde_json::json!({"op": "act", "css": "[data-testid=\"card\"]", "action": {"kind": "click"}}))
        .unwrap();
    platform.settle(&[host]);
    run_frames(platform, host, 2);
    let messages = host.adapter().log.lock().unwrap().messages.clone();
    assert_eq!(messages.len(), before + 1, "the press reaches the host");
    let (connection, frame) = messages.last().unwrap();
    assert_eq!(*connection, 0, "a page without Logic never connects");
    let frame: serde_json::Value = serde_json::from_str(frame).unwrap();
    assert_eq!(frame["method"], "nav.go");
    frame["id"].as_str().unwrap().to_owned()
}

/// A refusal for `id`; settling it is reported as a warning naming `text`.
fn refuse(platform: &Platform, host: &ViewHost<Fake>, id: &str, text: &str) {
    deliver(
        host,
        ConnectionTicket::new(0),
        serde_json::json!({"v": 2, "kind": "res", "id": id, "ok": false,
            "error": {"code": "E_NOT_SUPPORTED", "message": text}}),
    );
    platform.settle(&[host]);
    run_frames(platform, host, 2);
}

fn warned(host: &ViewHost<Fake>, text: &str) -> bool {
    let warnings = host.adapter().log.lock().unwrap().warnings.clone();
    warnings.iter().any(|warning| warning.contains(text))
}

/// The runtime that asked is gone and the next one numbers its requests from the start again:
/// the old answer must not settle the new request that reuses its number.
fn a_late_answer_settles_nothing_in_the_runtime_that_replaced_the_asker(
    name: &str,
    replace: impl FnOnce(&ViewHost<Fake>),
) {
    let worker = ViewWorker::spawn(name).unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(&platform, &worker);
    let old = press_card(&platform, &host);
    replace(&host);
    platform.settle(&[&host]);
    run_frames(&platform, &host, 2);
    let new = press_card(&platform, &host);
    // What the runtime itself numbered the request, under any stamp the host added.
    let own = |id: &str| id.rsplit_once('#').map_or(id, |(_, own)| own).to_owned();
    assert_eq!(own(&old), own(&new), "the new runtime reused the number");
    refuse(&platform, &host, &old, "late answer");
    assert!(
        !warned(&host, "late answer"),
        "the late answer settled nothing"
    );
    assert!(host.failure().is_none(), "{:?}", host.failure());
    // The new request is still pending: its own answer settles it.
    refuse(&platform, &host, &new, "own answer");
    assert!(warned(&host, "own answer"));
}

#[test]
fn a_late_answer_after_a_reload_settles_nothing() {
    a_late_answer_settles_nothing_in_the_runtime_that_replaced_the_asker(
        "test-link-button-late-reload",
        |host| host.reload(),
    );
}

#[cfg(feature = "hot-swap")]
#[test]
fn a_late_answer_after_a_hot_swap_to_a_new_isolate_settles_nothing() {
    a_late_answer_settles_nothing_in_the_runtime_that_replaced_the_asker(
        "test-link-button-late-swap",
        |host| {
            host.swap_module(source(
                "function render(){return h('page',{},h('button',{'data-testid':'card','aria-label':'Open card',to:{page:'post'}},'Card'))}",
            ))
        },
    );
}
