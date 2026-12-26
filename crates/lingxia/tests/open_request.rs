//! Opening an lxapp at a page while it is open already: where its page stack ends up.

use lxapp::{LxAppDelegate, LxAppStartupOptions, NavigationType};
use serde_json::json;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

const HOME: &str = "com.example.asked-home";
const CHAT: &str = "com.example.asked-chat";
const TABS: &str = "com.example.asked-tabs";
const FULL: &str = "com.example.asked-full";

fn __lingxia_install_routes() {}

fn store() -> &'static lingxia::testing::TestStore {
    static STORE: OnceLock<lingxia::testing::TestStore> = OnceLock::new();
    STORE.get_or_init(|| {
        let store = lingxia::testing::TestStore::__desktop(__lingxia_install_routes).home(HOME);
        let packages = tempfile::tempdir().unwrap();
        for appid in [HOME, CHAT, TABS, FULL] {
            let dir = packages.path().join(appid);
            std::fs::create_dir_all(&dir).unwrap();
            let mut logic = "__registerApp({});".to_string();
            let mut pages = Vec::new();
            for name in ["home", "list", "chat"] {
                let path = format!("pages/{name}/index");
                logic += &format!("__registerPage('{path}', {{ data: {{}} }});");
                pages.push(json!({ "name": name, "path": path }));
            }
            std::fs::write(dir.join("logic.js"), logic).unwrap();
            let mut manifest = json!({
                "appId": appid, "version": "1.0.0", "logic": true, "pages": pages,
            });
            if appid == TABS {
                manifest["tabBar"] = json!({ "items": [{ "page": "home" }, { "page": "list" }] });
            }
            std::fs::write(dir.join("lxapp.json"), manifest.to_string()).unwrap();
            store.stage(&dir).unwrap();
        }
        store
    })
}

fn app(appid: &str) -> Arc<lingxia::LxApp> {
    lxapp::try_get(appid).unwrap_or_else(|| panic!("{appid} is not live"))
}

/// `lx.nav.go({ app, page, params })`, a notification or a link: the runtime opens, the host
/// presents and reports it.
fn opens(appid: &str, page: Option<&str>, params: serde_json::Value) {
    store();
    let options = LxAppStartupOptions::for_page(page, Some(&params)).unwrap();
    let app = lxapp::open_lxapp(appid, options).unwrap();
    app.set_active_main();
    let session = app.session_id();
    app.on_lxapp_opened(String::new(), session);
}

/// `lx.nav.go({ page, params })` inside the lxapp.
fn pushes(appid: &str, page: &str, query: &str) {
    let url = format!("pages/{page}/index{query}");
    let current = app(appid).current_page().unwrap();
    current
        .navigate_to_url(&url, NavigationType::Forward)
        .unwrap();
}

/// The stack of `appid` as `page id`, oldest first.
fn stack(appid: &str) -> Vec<String> {
    let pages = app(appid).get_page_stack_pages();
    let name = |page: &lxapp::PageInstance| {
        let path = page.path();
        let name = path.split('/').nth(1).unwrap().to_string();
        match page.automation_state().query["id"].as_str() {
            Some(id) => format!("{name} {id}"),
            None => name,
        }
    };
    pages.iter().map(name).collect()
}

/// The stack of `appid` becomes `expected` and stays so, each entry an instance of its own.
#[track_caller]
fn stands<'a>(appid: &'a str, expected: &'a [&'a str]) -> impl Future<Output = ()> + 'a {
    let line = std::panic::Location::caller().line();
    async move {
        for _ in 0..100 {
            if stack(appid) == expected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(stack(appid), expected, "{appid}, asked in line {line}");
        let ids = app(appid).get_page_stack();
        let distinct: std::collections::BTreeSet<_> = ids.iter().collect();
        assert_eq!(
            distinct.len(),
            ids.len(),
            "{appid} has a page twice, line {line}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_asked_of_an_open_lxapp_goes_back_to_it_or_opens_on_top() {
    opens(CHAT, None, json!({}));
    stands(CHAT, &["home"]).await;
    pushes(CHAT, "chat", "?id=1");
    pushes(CHAT, "list", "");
    stands(CHAT, &["home", "chat 1", "list"]).await;

    let first = app(CHAT).get_page_stack()[1].clone();
    opens(CHAT, Some("chat"), json!({ "id": "1" }));
    stands(CHAT, &["home", "chat 1"]).await;
    assert_eq!(app(CHAT).get_page_stack()[1], first);
    // In front already.
    opens(CHAT, Some("chat"), json!({ "id": "1" }));
    stands(CHAT, &["home", "chat 1"]).await;
    // Another conversation is a page of its own.
    opens(CHAT, Some("chat"), json!({ "id": "2" }));
    stands(CHAT, &["home", "chat 1", "chat 2"]).await;
    assert_eq!(app(CHAT).get_page_stack()[1], first);
    // No page asked for: it stays where it is.
    opens(CHAT, None, json!({}));
    stands(CHAT, &["home", "chat 1", "chat 2"]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tab_asked_of_an_open_lxapp_is_switched_to() {
    opens(TABS, None, json!({}));
    pushes(TABS, "chat", "?id=1");
    opens(TABS, Some("list"), json!({}));
    stands(TABS, &["list"]).await;
    assert_eq!(app(TABS).get_tabbar().unwrap().get_selected_index(), 1);
    opens(TABS, Some("home"), json!({}));
    stands(TABS, &["home"]).await;
    assert_eq!(app(TABS).get_tabbar().unwrap().get_selected_index(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_asked_of_a_full_stack_takes_the_place_of_the_top_one() {
    opens(FULL, None, json!({}));
    for id in 1..10 {
        pushes(FULL, "chat", &format!("?id={id}"));
    }
    opens(FULL, Some("chat"), json!({ "id": "asked" }));
    let pages = [
        "home", "chat 1", "chat 2", "chat 3", "chat 4", "chat 5", "chat 6", "chat 7", "chat 8",
    ];
    let mut expected = pages.to_vec();
    expected.push("chat asked");
    stands(FULL, &expected).await;
}
