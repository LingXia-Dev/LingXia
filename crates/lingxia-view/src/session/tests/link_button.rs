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
