//! What is asked of an lxapp as it is opened: what `onOpen` hears of it, and where the page stack
//! ends up.

use lingxia_platform::fake::Call;
use lxapp::{LxAppDelegate, LxAppStartupOptions, NavigationType};
use serde_json::json;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

const HOME: &str = "com.example.asked-home";
const CHAT: &str = "com.example.asked-chat";
const TABS: &str = "com.example.asked-tabs";
const FULL: &str = "com.example.asked-full";
/// Its `onOpen` answers what `params.answer` says; what it hears goes to `heard`.
const GATE: &str = "com.example.asked-gate";
const GATE_LOGIC: &str = r#"
    globalThis.heard = [];
    const wait = ms => new Promise(done => setTimeout(done, ms));
    __registerApp({
        onLaunch({ link }) { heard.push("launch" + (link ? ` ${link.url}` : "")); },
        async onOpen({ link, page, params }) {
            heard.push(`asked ${page} ${params.id}` + (link ? ` ${link.url}` : ""));
            const [answer, late] = (params.answer ?? "").split(" ").reverse();
            if (late) await wait(2200);
            if (answer === "throws") throw new Error("no");
            return {
                handled: "handled",
                list: { page: "list" },
                back: { page: "chat", params: { id: "2" }, reuse: true },
            }[answer];
        },
        onShow({ reason }) { heard.push(`show ${reason}`); },
        onHide({ reason }) { heard.push(`hide ${reason}`); },
        onError({ source }) { heard.push(`failed ${source.hook}`); },
    });"#;

fn __lingxia_install_routes() {}

fn store() -> &'static lingxia::testing::TestStore {
    static STORE: OnceLock<lingxia::testing::TestStore> = OnceLock::new();
    STORE.get_or_init(|| {
        let store = lingxia::testing::TestStore::__desktop(__lingxia_install_routes).home(HOME);
        let packages = tempfile::tempdir().unwrap();
        for appid in [HOME, CHAT, TABS, FULL, GATE] {
            let dir = packages.path().join(appid);
            std::fs::create_dir_all(&dir).unwrap();
            let mut logic = match appid {
                GATE => GATE_LOGIC.to_string(),
                _ => "__registerApp({});".to_string(),
            };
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
    opens_by(
        appid,
        LxAppStartupOptions::for_page(page, Some(&params)).unwrap(),
    );
}

fn opens_by(appid: &str, options: LxAppStartupOptions) {
    store();
    let app = lxapp::open_lxapp(appid, options).unwrap();
    app.set_active_main();
    let (session, page) = (app.session_id(), presented(appid));
    app.on_lxapp_opened(page, session);
}

/// The path of the page the host was last told to show of `appid`.
fn presented(appid: &str) -> String {
    let shows = store().platform().calls_to("show_lxapp");
    let page = shows.iter().rev().find_map(|call| match call {
        Call::ShowApp { app, page, .. } if app == appid => Some(page.clone()),
        _ => None,
    });
    let page = page.unwrap();
    let (_, page) = page.split_once(':').unwrap();
    page.split('#').next().unwrap().to_string()
}

/// The user closes `appid`; its Logic lives on.
fn closes(appid: &str) {
    app(HOME).close_main_surface(appid, "user");
    app(appid).on_lxapp_closed(app(appid).session_id());
}

async fn ends(appid: &str) {
    lxapp::terminate_lxapp(appid).unwrap().await.unwrap();
}

/// One lxapp at a time: they share a window, and the store has few Logic workers.
async fn alone() -> tokio::sync::MutexGuard<'static, ()> {
    static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    TURN.lock().await
}

/// What [`GATE`]'s hooks heard since the last call.
async fn heard() -> Vec<String> {
    let heard = app(GATE).eval_logic("heard.splice(0)".into()).await;
    serde_json::from_value(heard.unwrap()).unwrap()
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
            store().make_views(appid).await.unwrap();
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
    let _turn = alone().await;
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
    // Nor by a host that says where the lxapp starts.
    let chat = LxAppStartupOptions::for_page(Some("chat"), None).unwrap();
    opens_by(CHAT, chat.start_only());
    stands(CHAT, &["home", "chat 1", "chat 2"]).await;
    ends(CHAT).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tab_asked_of_an_open_lxapp_is_switched_to() {
    let _turn = alone().await;
    opens(TABS, None, json!({}));
    pushes(TABS, "chat", "?id=1");
    opens(TABS, Some("list"), json!({}));
    stands(TABS, &["list"]).await;
    assert_eq!(app(TABS).get_tabbar().unwrap().get_selected_index(), 1);
    opens(TABS, Some("home"), json!({}));
    stands(TABS, &["home"]).await;
    assert_eq!(app(TABS).get_tabbar().unwrap().get_selected_index(), 0);
    ends(TABS).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_asked_of_a_full_stack_takes_the_place_of_the_top_one() {
    let _turn = alone().await;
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
    ends(FULL).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn on_open_answers_before_the_first_page() {
    let _turn = alone().await;
    opens(HOME, None, json!({}));
    let cases: [(&str, &[&str], &[&str]); 7] = [
        ("", &["chat 1"], &["chat 1"]),
        ("list", &["list"], &["list"]),
        ("handled", &["home"], &["home"]),
        ("throws", &["home"], &["home"]),
        // Too late for the first page.
        ("late ", &["home"], &["home", "chat 1"]),
        ("late list", &["home"], &["home", "list"]),
        ("late handled", &["home"], &["home"]),
    ];
    // Its Logic starts with the open, or lived on after a close.
    for alive in [false, true] {
        for (answer, first, then) in cases {
            if alive {
                opens(GATE, None, json!({}));
                closes(GATE);
                heard().await;
            }
            opens(GATE, Some("chat"), json!({ "id": "1", "answer": answer }));
            assert_eq!(stack(GATE), first, "{answer:?}, {alive}");
            if answer.starts_with("late") {
                tokio::time::sleep(Duration::from_millis(1000)).await;
            }
            stands(GATE, then).await;
            let heard = heard().await;
            let mut expected = match alive {
                false => vec!["launch", "asked chat 1"],
                true => vec!["asked chat 1"],
            };
            if answer == "throws" {
                expected.push("failed onOpen");
            }
            expected.push("show open");
            assert_eq!(heard, expected, "{answer:?}, {alive}");
            closes(GATE);
            ends(GATE).await;
        }
    }

    // A declared start page asks nothing.
    let chat = LxAppStartupOptions::for_page(Some("chat"), None).unwrap();
    opens_by(GATE, chat.start_only());
    stands(GATE, &["chat"]).await;
    assert_eq!(heard().await, ["launch", "show open"]);
    ends(GATE).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn on_open_answers_what_is_asked_of_an_open_lxapp() {
    let _turn = alone().await;
    opens(GATE, None, json!({}));
    stands(GATE, &["home"]).await;
    pushes(GATE, "chat", "?id=2");
    pushes(GATE, "list", "?id=3");
    let before = ["home", "chat 2", "list 3"];
    stands(GATE, &before).await;
    heard().await;

    for answer in ["handled", "throws", "late handled"] {
        opens(GATE, Some("chat"), json!({ "id": "1", "answer": answer }));
        stands(GATE, &before).await;
    }
    // Bringing it up asks nothing, and params alone open nothing.
    opens(GATE, None, json!({}));
    opens(GATE, None, json!({ "id": "7" }));
    let link = "https://example.com/reset?id=8";
    let options = LxAppStartupOptions::new("?id=8").set_link_url(link.into());
    opens_by(GATE, options);
    stands(GATE, &before).await;
    let told = [
        "asked chat 1",
        "asked chat 1",
        "failed onOpen",
        "asked chat 1",
        "asked null 7",
        "asked null 8 https://example.com/reset?id=8",
    ];
    assert_eq!(heard().await, told);

    // It comes forward as it is, and the answer is followed when it comes.
    opens(
        GATE,
        Some("chat"),
        json!({ "id": "1", "answer": "late list" }),
    );
    stands(GATE, &before).await;
    tokio::time::sleep(Duration::from_millis(2000)).await;
    stands(GATE, &["home", "chat 2", "list 3", "list"]).await;
    opens(GATE, Some("chat"), json!({ "id": "1", "answer": "back" }));
    stands(GATE, &["home", "chat 2"]).await;
    opens(GATE, Some("chat"), json!({ "id": "1" }));
    stands(GATE, &["home", "chat 2", "chat 1"]).await;
    ends(GATE).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_asked_of_an_aside_opens_in_that_aside() {
    let _turn = alone().await;
    opens(HOME, None, json!({}));
    let (aside, none) = (lxapp::LxAppOpenRegion::Aside, LxAppStartupOptions::new(""));
    lxapp::open_lxapp_in_region(Some(&app(HOME)), CHAT, aside, None, none).unwrap();
    app(CHAT).on_lxapp_opened(String::new(), app(CHAT).session_id());
    stands(CHAT, &["home"]).await;
    let session = app(CHAT).session_id();
    let mains = app(HOME).surface_switcher_snapshot().items.len();

    let chat = LxAppStartupOptions::for_page(Some("chat"), Some(&json!({ "id": "1" }))).unwrap();
    app(CHAT).deliver_reopen(chat).unwrap();
    stands(CHAT, &["home", "chat 1"]).await;
    assert_eq!(lxapp::open_region(CHAT), Some(aside));
    assert_eq!(app(CHAT).session_id(), session);
    assert_eq!(app(HOME).surface_switcher_snapshot().items.len(), mains);
    stands(HOME, &["home"]).await;
    ends(CHAT).await;
}

/// Whatever happens to it, its Logic hears a show, then a hide, then a show.
#[tokio::test(flavor = "multi_thread")]
async fn shows_and_hides_take_turns_in_any_order_of_events() {
    let _turn = alone().await;
    opens(HOME, None, json!({}));
    opens(GATE, None, json!({}));
    assert_eq!(heard().await, ["launch", "show open"]);
    let (mut shown, mut turns) = (true, 0);
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    // Events one by one, then in bursts its Logic lags behind.
    for burst in [1; 200].into_iter().chain([25; 24]) {
        let mut done = Vec::new();
        for _ in 0..burst {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            done.push(seed % 10);
            happens(seed % 10);
        }
        let told = heard().await;
        for what in told.iter().filter(|what| !what.starts_with("asked")) {
            shown = !shown;
            let turn = if shown { "show" } else { "hide" };
            assert!(what.starts_with(turn), "{what} of {told:?} by {done:?}");
            turns += 1;
        }
    }
    assert!(turns > 100, "{turns}");
    ends(GATE).await;
}

fn happens(event: u64) {
    match event {
        0 => opens(GATE, None, json!({})),
        1 => opens(GATE, None, json!({ "answer": "handled" })),
        2 => opens(HOME, None, json!({})),
        3 if app(GATE).is_opened() => closes(GATE),
        4 => app(HOME).host_window_seen(false),
        5 => app(HOME).host_window_seen(true),
        6 if app(GATE).is_opened() => {
            app(HOME).set_active_main_surface(GATE);
        }
        7 => {
            app(HOME).set_active_main_surface(HOME);
        }
        8 | 9 => {
            let _ = lxapp::notify_lxapp_host_visibility(GATE, event == 9);
        }
        _ => {}
    }
}
