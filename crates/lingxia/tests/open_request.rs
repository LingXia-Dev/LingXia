//! What is asked of an lxapp as it is opened: what `onOpen` hears of it, and where the page stack
//! ends up.

use lingxia_platform::fake::Call;
use lingxia_platform::traits::app_runtime::LxAppOpenMode;
use lxapp::{
    LxAppDelegate, LxAppStartupOptions, NavigationType, PageNamedBy, PageOwner, PageTarget,
};
use serde_json::json;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

const HOME: &str = "com.example.asked-home";
const CHAT: &str = "com.example.asked-chat";
const TABS: &str = "com.example.asked-tabs";
const FULL: &str = "com.example.asked-full";
/// Its `onOpen` answers what `params.answer` says; what it hears goes to `heard`.
const GATE: &str = "com.example.asked-gate";
/// The same with the tabs `home` and `list`.
const GATE_TABS: &str = "com.example.asked-gate-tabs";
/// [`GATE`] with a start page of its `onLaunch`, which takes its time in [`SLOW`].
const START: &str = "com.example.asked-start";
const SLOW: &str = "com.example.asked-slow";
const NEVER: &str = "com.example.asked-never";
/// [`GATE`] as a main the host configuration declares at `chat`.
const DECLARED: &str = "com.example.asked-declared";
/// Its `lxapp.ts` and `sign-in` page are the sign-in gate of the lifecycle guide.
const GATED: &str = "com.example.asked-gated";
/// Its tabs are `home` and `list`, and its pages tell what their hooks hear.
const PARAMS: &str = "com.example.asked-params";
const PARAMS_LOGIC: &str = r#"
    globalThis.heard = [];
    __registerApp({});
    for (const name of ["home", "list", "chat", "note"]) __registerDefinedPage(`pages/${name}/index`, { [Symbol.for("lingxia.page")]: true, data: {}, setup(page) {
        const hear = (hook, params) => {
            const { page: current, params: now } = lx.nav.current.get();
            const same = current === name && now.id === params.id && page.params.id === params.id;
            heard.push(`${name} ${hook} ${params.id}` + (same ? "" : ` in ${current} ${now.id}`));
        };
        return {
            onLoad(params) { hear("load", params); },
            onParams(params) { hear("params", params); },
            onShow(...args) { heard.push([name, "show", ...args].join(" ")); },
        };
    } });"#;

/// Host code moves it while it shows nowhere.
const MOVED: &str = "com.example.asked-moved";
/// Never opened as the shared window's stable main, unlike CHAT.
const PANEL: &str = "com.example.asked-panel";

fn gated_logic() -> String {
    let guide = include_str!("../../../docs/skill/lxapp/lifecycle.md").replace("\r\n", "\n");
    let (_, recipe) = guide.split_once("- **A gate for the whole lxapp").unwrap();
    let mut code = recipe.split("```").skip(1).step_by(2);
    let mut code = || code.next().unwrap().strip_prefix("ts\n").unwrap();
    let app = code().replace(" as const", "");
    let app = app.replace("export default defineApp(", "__registerApp(");
    let done = code();
    format!(
        r#"
    const user = {{}};
    const session = {{ ready: Promise.resolve(), get: () => user }};
    {app}
    __registerDefinedPage("pages/sign-in/index", {{ [Symbol.for("lingxia.page")]: true, data: {{}}, setup(page) {{
        globalThis.signIn = async () => {{ user.userId = "me"; {done} }};
        return {{}};
    }} }});"#
    )
}

const GATE_LOGIC: &str = r#"
    globalThis.heard = [];
    const wait = ms => new Promise(done => setTimeout(done, ms));
    __registerApp({
        async onLaunch() {
            heard.push("launch");
            if (launchMs) await wait(launchMs);
            return start;
        },
        async onOpen({ link, page, params }) {
            heard.push(`asked ${page} ${params.id}` + (link ? ` ${link.url}` : ""));
            const [answer, when] = (params.answer ?? "").split(" ").reverse();
            if (when) await wait(when === "soon" ? 400 : 2200);
            if (answer === "throws") throw new Error("no");
            return {
                handled: "handled",
                list: { page: "list" },
                home: { page: "home" },
                note: { page: "note" },
                reuses: { page: "note", reuse: true },
                nowhere: { page: "nowhere" },
                unwritable: { page: "list", params: { id: 10n } },
                back: { page: "chat", params: { id: "2" }, reuse: true },
            }[answer];
        },
        onShow({ reason }) { heard.push(`show ${reason}`); },
        onHide({ reason }) { heard.push(`hide ${reason}`); },
        onError({ source }) { heard.push(`failed ${source.hook}`); },
    });"#;

/// What only the host itself opens, here as bundles that are there to be opened.
const RESERVED: [&str; 3] = [
    "app.lingxia.browser",
    "app.lingxia.terminal-settings",
    lxapp::HOST_SURFACE_OWNER_APP_ID,
];

fn __lingxia_install_routes() {}

fn store() -> &'static lingxia::testing::TestStore {
    static STORE: OnceLock<lingxia::testing::TestStore> = OnceLock::new();
    STORE.get_or_init(|| {
        let store = lingxia::testing::TestStore::__desktop(__lingxia_install_routes).home(HOME);
        let packages = tempfile::tempdir().unwrap();
        let ordinary = [
            HOME, CHAT, TABS, FULL, GATE, GATE_TABS, START, SLOW, NEVER, DECLARED, GATED, PARAMS,
            MOVED, PANEL,
        ];
        for appid in ordinary.into_iter().chain(RESERVED) {
            let dir = packages.path().join(appid);
            std::fs::create_dir_all(&dir).unwrap();
            let mut logic = match appid {
                GATE | GATE_TABS | DECLARED => {
                    format!("const start = null, launchMs = 0;{GATE_LOGIC}")
                }
                START | SLOW => {
                    let ms = if appid == SLOW { 2200 } else { 0 };
                    let start = "{ page: 'list', params: { id: 'start' } }";
                    format!("const start = {start}, launchMs = {ms};{GATE_LOGIC}")
                }
                NEVER => "__registerApp({ onLaunch() { return new Promise(() => {}); } });".into(),
                GATED => gated_logic(),
                PARAMS => PARAMS_LOGIC.to_string(),
                _ => "__registerApp({});".to_string(),
            };
            let mut pages = Vec::new();
            for name in ["home", "list", "chat", "note", "sign-in"] {
                let path = format!("pages/{name}/index");
                if appid != PARAMS && (appid, name) != (GATED, "sign-in") {
                    logic += &format!("__registerPage('{path}', {{ data: {{}} }});");
                }
                pages.push(json!({ "name": name, "path": path }));
            }
            std::fs::write(dir.join("logic.js"), logic).unwrap();
            let mut manifest = json!({
                "minRuntime": env!("CARGO_PKG_VERSION"),
                "appId": appid, "version": "1.0.0", "logic": true, "pages": pages,
            });
            if [TABS, GATE_TABS, PARAMS].contains(&appid) {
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
    if let Some(page) = tells_host(appid, options) {
        host_creates(appid, &page, PageNamedBy::Runtime);
    }
}

/// The runtime opens `appid`; the page it tells the host to show, if it is not in front.
fn tells_host(appid: &str, options: LxAppStartupOptions) -> Option<String> {
    let shows = || store().platform().calls_to("show_lxapp").len();
    let before = shows();
    lxapp::open_lxapp(appid, options).unwrap().set_active_main();
    (shows() > before).then(|| presented(appid))
}

/// Host code shows `appid` at `path`; phones and the Mac open home so, at no page.
fn host_shows(appid: &str, path: &str) {
    host_creates(appid, path, PageNamedBy::HostCode);
}

fn host_creates(appid: &str, path: &str, named_by: PageNamedBy) {
    let shown = lxapp::create_page_instance(lxapp::CreatePageInstanceRequest {
        owner: PageOwner::Scene(lxapp::SceneId("system".to_string())),
        appid: appid.to_string(),
        target: PageTarget::Path(path.to_string()),
        query: None,
        surface: lxapp::PresentationKind::Window,
        named_by,
    });
    shown.unwrap();
}

/// What a tap on a notification asks for.
fn tap(answer: &str) -> LxAppStartupOptions {
    let params = json!({ "id": "1", "answer": answer });
    LxAppStartupOptions::for_page(Some("chat"), Some(&params)).unwrap()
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

/// As an update does. The host shows the lxapp again where it is told to.
async fn restarts(appid: &str) {
    let shows = || store().platform().calls_to("show_lxapp").len();
    let (before, shown) = (app(appid).session_id(), shows());
    app(appid).restart().unwrap();
    app(appid).on_lxapp_closed(before);
    for _ in 0..200 {
        if shows() > shown {
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert_ne!(app(appid).session_id(), before);
    host_creates(appid, &presented(appid), PageNamedBy::Runtime);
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
    heard_by(GATE).await
}

async fn heard_by(appid: &str) -> Vec<String> {
    let heard = app(appid).eval_logic("heard.splice(0)".into()).await;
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

async fn installed_without_sessions() {
    for appid in RESERVED.into_iter().chain([CHAT]) {
        // Its first start installs it; an app with a session is not asked for again.
        store().make_live(appid).unwrap();
        ends(appid).await;
        assert!(lxapp::try_get(appid).is_none(), "{appid} is still live");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_opens_an_lxapp_but_none_that_only_the_host_opens() {
    let _alone = alone().await;
    installed_without_sessions().await;
    lxapp::host::register_builtin_routes();
    let host = lingxia::test_host!();
    let page = host.page();
    let asks = async |appid: &str| {
        let input = json!({ "appId": appid });
        page.call::<()>("navigator.navigateToApp", input).await
    };
    for appid in RESERVED {
        let answer = asks(appid).await;
        let class = lxapp::try_get(appid).map(|app| app.app_session_class());
        assert_eq!(class, None, "{appid} got a session: {answer:?}");
        let refusal = answer.unwrap_err();
        assert_eq!(refusal.code(), "E_NOT_SUPPORTED", "{appid}: {refusal}");
        assert!(refusal.message().contains("reserved"), "{appid}: {refusal}");
    }
    asks(CHAT).await.unwrap();
    let live = app(CHAT);
    let conflict = page
        .call::<()>(
            "navigator.navigateToApp",
            json!({"appId":CHAT,"targetVersion":"1.1.0"}),
        )
        .await
        .unwrap_err();
    assert!(
        conflict.message().contains("close the current session"),
        "{conflict}"
    );
    assert!(Arc::ptr_eq(&live, &app(CHAT)));
    ends(CHAT).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn logic_exact_open_rejects_a_conflicting_live_session() {
    let _turn = alone().await;
    opens(CHAT, None, json!({}));
    stands(CHAT, &["home"]).await;
    let live = app(CHAT);
    opens(PARAMS, None, json!({}));
    stands(PARAMS, &["home"]).await;
    let caller = app(PARAMS);
    let before = store().platform().calls_to("show_lxapp").len();
    caller
        .eval_logic(format!(
            r#"
        globalThis.result = "";
        void lx.nav.open({{app:"{CHAT}", version:"1.1.0"}}, {{placement:"sheet"}}).opened.then(
            () => result = "opened", e => result = e.message
        );
    "#
        ))
        .await
        .unwrap();
    let response = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let result = caller.eval_logic("globalThis.result".into()).await.unwrap();
            if result != json!("") {
                break result;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(
        response
            .as_str()
            .unwrap()
            .contains("close the current session"),
        "{response}"
    );
    assert_eq!(store().platform().calls_to("show_lxapp").len(), before);
    assert!(Arc::ptr_eq(&live, &app(CHAT)));
    ends(PARAMS).await;
    ends(CHAT).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_notification_route_opens_an_lxapp_but_none_that_only_the_host_opens() {
    use lingxia::navigation::{NavigationRoutes, NavigationTarget, lxapp_page_route};
    use lingxia_service::navigation::{self, NavigationRequest};

    let _alone = alone().await;
    installed_without_sessions().await;
    store().make_live(HOME).unwrap();
    let mut routes = NavigationRoutes::new();
    for appid in RESERVED.into_iter().chain([CHAT]) {
        routes.add(lxapp_page_route(appid, appid, "chat")).unwrap();
    }
    navigation::install(routes).unwrap();
    navigation::mark_ready();
    let (said, mut feedback) = tokio::sync::mpsc::unbounded_channel();
    navigation::install_feedback_handler(move |error| {
        let _ = said.send(error.clone());
    });
    let tap = |appid: &str| {
        let target = NavigationTarget::route(appid);
        navigation::dispatch(NavigationRequest::from_notification(target, "message")).unwrap();
    };
    for appid in RESERVED {
        tap(appid);
        let answer = tokio::time::timeout(Duration::from_secs(5), feedback.recv()).await;
        let class = lxapp::try_get(appid).map(|app| app.app_session_class());
        assert_eq!(class, None, "{appid} got a session: {answer:?}");
        let refusal = answer.unwrap().unwrap();
        assert!(refusal.message().contains(appid), "{refusal}");
        assert!(refusal.message().contains("reserved"), "{refusal}");
    }
    let shows = || store().platform().calls_to("show_lxapp").len();
    let before = shows();
    tap(CHAT);
    tokio::time::timeout(Duration::from_secs(5), async {
        while shows() == before {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(presented(CHAT), "pages/chat/index");
    ends(CHAT).await;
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

/// The host shows the start page, which is on top then, whatever its code opened before.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_opened_before_the_host_shows_the_lxapp_is_below_its_start_page() {
    let _turn = alone().await;
    opens(HOME, None, json!({}));
    opens(MOVED, None, json!({}));
    stands(MOVED, &["home"]).await;

    closes(MOVED);
    app(MOVED).relaunch("pages/note/index").unwrap();
    assert_eq!(stack(MOVED), ["note"]);
    opens(MOVED, None, json!({}));
    stands(MOVED, &["note", "home"]).await;

    // The start page with params of its own is another page, and keeps them.
    closes(MOVED);
    app(MOVED).relaunch("pages/home/index?id=1").unwrap();
    pushes(MOVED, "note", "");
    assert_eq!(stack(MOVED), ["home 1", "note"]);
    opens(MOVED, None, json!({}));
    stands(MOVED, &["home 1", "note", "home"]).await;
    ends(MOVED).await;
}

/// The host says that it shows an lxapp after the lxapp switched to another page.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_report_of_the_page_the_host_was_told_to_show_asks_for_nothing() {
    let _turn = alone().await;
    opens(TABS, Some("list"), json!({}));
    opens(HOME, None, json!({}));

    let told = tells_host(TABS, LxAppStartupOptions::for_page(None, None).unwrap()).unwrap();
    let current = app(TABS).current_page().unwrap();
    current
        .navigate_to_url("pages/home/index", NavigationType::SwitchTab)
        .unwrap();
    stands(TABS, &["home"]).await;
    host_creates(TABS, &told, PageNamedBy::Runtime);
    stands(TABS, &["home"]).await;

    // Host code that names the page asks for it.
    host_shows(TABS, &told);
    stands(TABS, &["list"]).await;
    ends(TABS).await;
}

/// The host shows the page in front of [`PARAMS`]; what its pages heard by then.
async fn shown() -> Vec<String> {
    for _ in 0..10 {
        store().make_views(PARAMS).await.unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    store().load_page(PARAMS).await.unwrap();
    let page = app(PARAMS).current_page().unwrap();
    app(PARAMS).on_page_show(format!("{}#{}", page.path(), page.instance_id_string()));
    tokio::time::sleep(Duration::from_millis(100)).await;
    heard_by(PARAMS).await
}

/// `lx.nav.go(…)` in [`PARAMS`]; what its pages heard by the time the page shows.
async fn goes(target: &str) -> Vec<String> {
    let go = format!("void lx.nav.go({target})");
    app(PARAMS).eval_logic(go).await.unwrap();
    shown().await
}

/// `onParams` and `onShow` are promised in no order.
fn in_any_order(mut heard: Vec<String>) -> Vec<String> {
    heard.sort();
    heard
}

/// Each time an open page is given params it hears them, and that it shows if it was hidden.
#[tokio::test(flavor = "multi_thread")]
async fn params_given_to_an_open_page_reach_its_on_params() {
    let _turn = alone().await;
    let none: [&str; 0] = [];
    opens(PARAMS, None, json!({}));
    shown().await;

    let chat = "{ page: 'chat', params: { id: '1' } }";
    assert_eq!(goes(chat).await, ["chat load 1", "chat show"]);
    // It moves on to another conversation by itself, and a notification brings the first again.
    opens(PARAMS, Some("chat"), json!({ "id": "1" }));
    assert_eq!(shown().await, ["chat params 1"]);
    goes("{ page: 'note' }").await;
    let again = "{ page: 'chat', params: { id: '2' } }, { reuse: true }";
    assert_eq!(
        in_any_order(goes(again).await),
        ["chat params 2", "chat show"]
    );
    assert_eq!(goes(again).await, ["chat params 2"]);
    assert_eq!(goes("{ page: 'chat' }, { reuse: true }").await, none);
    pushes(PARAMS, "chat", "");
    shown().await;
    opens(PARAMS, Some("chat"), json!({ "id": "2" }));
    assert_eq!(in_any_order(shown().await), ["chat params 2", "chat show"]);

    let list = "{ tab: 'list', params: { id: '1' } }";
    assert_eq!(goes(list).await, ["list load 1", "list show"]);
    assert_eq!(goes(list).await, ["list params 1"]);
    goes("{ tab: 'home' }").await;
    // A press on the tab, and a switch without params, give none; it keeps the ones it has.
    let press = lxapp::LxAppUiEventType::TabBarClick;
    assert!(app(PARAMS).on_lxapp_event(press, "1".into()));
    assert_eq!(shown().await, ["list show"]);
    goes("{ tab: 'home' }").await;
    assert_eq!(goes("{ tab: 'list' }").await, ["list show"]);
    goes("{ tab: 'home' }").await;
    let other = "{ tab: 'list', params: { id: '2' } }";
    assert_eq!(
        in_any_order(goes(other).await),
        ["list params 2", "list show"]
    );
    ends(PARAMS).await;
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
    let cases: [(&str, &[&str], &[&str]); 9] = [
        ("", &["chat 1"], &["chat 1"]),
        ("list", &["list"], &["list"]),
        ("handled", &["home"], &["home"]),
        ("throws", &["home"], &["home"]),
        ("unwritable", &["home"], &["home"]),
        ("nowhere", &["home"], &["home"]),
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
            if ["throws", "unwritable", "nowhere"].contains(&answer) {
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

/// `onLaunch` picks what shows when nothing asked for opens, and never stands in its way.
#[tokio::test(flavor = "multi_thread")]
async fn on_launch_picks_the_start_page_and_nothing_else() {
    let _turn = alone().await;
    opens(HOME, None, json!({}));
    let picked = ["list start"];
    let late = ["home", "list start"];
    let cases: [(&str, Option<&str>, &str, &[&str], &[&str]); 9] = [
        (START, None, "", &picked, &picked),
        (START, Some("chat"), "", &["chat 1"], &["chat 1"]),
        (START, Some("chat"), "handled", &picked, &picked),
        (START, Some("chat"), "throws", &picked, &picked),
        (
            START,
            Some("chat"),
            "late ",
            &picked,
            &["list start", "chat 1"],
        ),
        // It picks too late: what was asked goes before it.
        (SLOW, None, "", &["home"], &late),
        (SLOW, Some("chat"), "", &["home"], &["home", "chat 1"]),
        (SLOW, Some("chat"), "handled", &["home"], &late),
        (SLOW, Some("chat"), "list", &["home"], &["home", "list"]),
    ];
    for (appid, page, answer, first, then) in cases {
        let params = match page {
            Some(_) => json!({ "id": "1", "answer": answer }),
            None => json!({}),
        };
        opens(appid, page, params);
        assert_eq!(stack(appid), first, "{appid} {page:?} {answer:?}");
        if first != then {
            tokio::time::sleep(Duration::from_millis(1000)).await;
        }
        stands(appid, then).await;
        closes(appid);
        if page.is_none() {
            // It ran once: opened again, the lxapp starts at its own first page.
            opens(appid, None, json!({}));
            stands(appid, &["home"]).await;
            closes(appid);
        }
        ends(appid).await;
    }

    // Picked before the lxapp has a window, it waits for the first open.
    for (appid, first) in [(START, &picked[..]), (SLOW, &["home"])] {
        store().start_logic(appid).unwrap();
        app(appid).eval_logic("1".into()).await.unwrap();
        opens(appid, None, json!({}));
        assert_eq!(stack(appid), first, "{appid}");
        tokio::time::sleep(Duration::from_millis(1000)).await;
        stands(appid, if appid == START { &picked } else { &late }).await;
        ends(appid).await;
    }

    // A link that names no page starts there too.
    let link = "https://example.com/reset?id=8";
    let options = LxAppStartupOptions::new("?id=8").set_link_url(link.into());
    opens_by(START, options);
    stands(START, &picked).await;
    ends(START).await;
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

    for answer in ["handled", "throws", "unwritable", "nowhere", "late handled"] {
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
        "failed onOpen",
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
async fn the_first_host_presentation_is_the_runtime_choice() {
    let _turn = alone().await;
    opens(HOME, None, json!({}));
    for (appid, page, expected) in [
        (START, "list", "list start"),
        (GATE, "chat", "chat 1"),
        (CHAT, "chat", "chat 1"),
        (NEVER, "chat", "chat 1"),
    ] {
        let before = store().platform().calls_to("show_lxapp").len();
        let start = std::time::Instant::now();
        lxapp::open_lxapp(appid, tap("").start_only()).unwrap();
        let elapsed = start.elapsed();
        if appid == NEVER {
            assert!(elapsed >= Duration::from_millis(1500));
            assert!(elapsed < Duration::from_secs(3));
        } else {
            assert!(
                elapsed < Duration::from_millis(1500),
                "{appid}: {elapsed:?}"
            );
        }
        assert_eq!(store().platform().calls_to("show_lxapp").len(), before + 1);
        let path = presented(appid);
        assert_eq!(path, format!("pages/{page}/index"));
        app(appid).set_active_main();
        host_creates(appid, &path, PageNamedBy::Runtime);
        stands(appid, &[expected]).await;
        if matches!(appid, START | GATE) {
            assert_eq!(heard_by(appid).await, ["launch", "show open"], "{appid}");
        }
        ends(appid).await;
    }

    let link = tap("").set_link_url("https://example.com/chat?id=1".into());
    let path = tells_host(START, link).unwrap();
    assert_eq!(path, "pages/chat/index");
    host_creates(START, &path, PageNamedBy::Runtime);
    stands(START, &["chat 1"]).await;
    assert_eq!(
        heard_by(START).await,
        [
            "launch",
            "asked chat 1 https://example.com/chat?id=1",
            "show open",
        ]
    );
    ends(START).await;
}

/// A custom host can create a page directly, with its Logic started before or not.
#[tokio::test(flavor = "multi_thread")]
async fn home_opened_by_its_host_gets_the_start_page_of_on_launch() {
    let _turn = alone().await;
    opens(HOME, None, json!({}));
    let late = ["home", "list start"];
    for (appid, started, expected) in [
        (START, false, &late[..]),
        (START, true, &["list start"]),
        (SLOW, false, &late),
        (SLOW, true, &late),
    ] {
        store().make_live(appid).unwrap();
        if started {
            store().start_logic(appid).unwrap();
            app(appid).eval_logic("1".into()).await.unwrap();
        }
        host_shows(appid, "");
        host_shows(appid, "");
        if appid == SLOW {
            assert_eq!(stack(appid), ["home"]);
            tokio::time::sleep(Duration::from_millis(2200)).await;
        }
        stands(appid, expected).await;
        // Its pick is for the first open only.
        closes(appid);
        host_shows(appid, "");
        stands(appid, &["home"]).await;
        ends(appid).await;
    }
}

/// A tap that starts the app: the host opens home meanwhile, before or after it.
#[tokio::test(flavor = "multi_thread")]
async fn a_tap_is_asked_once_whenever_the_host_opens_home() {
    let _turn = alone().await;
    opens(HOME, None, json!({}));
    let cases: [(&str, &[&str], &[&str]); 4] = [
        ("soon ", &["chat 1"], &["home", "chat 1"]),
        ("soon list", &["list"], &["home", "list"]),
        ("soon handled", &["home"], &["home"]),
        ("late ", &["home", "chat 1"], &["home", "chat 1"]),
    ];
    for (answer, alone, with_home) in cases {
        for host_opens in ["before", "during", "after"] {
            store().make_live(GATE).unwrap();
            if host_opens == "before" {
                host_shows(GATE, "");
            }
            let options = tap(answer);
            let tap = tokio::task::spawn_blocking(|| lxapp::open_lxapp(GATE, options));
            if host_opens == "during" {
                tokio::time::sleep(Duration::from_millis(150)).await;
                host_shows(GATE, "");
            }
            tap.await.unwrap().unwrap();
            host_creates(GATE, &presented(GATE), PageNamedBy::Runtime);
            if host_opens == "after" {
                host_shows(GATE, "");
            }
            if answer.starts_with("late") {
                tokio::time::sleep(Duration::from_millis(2200)).await;
            }
            stands(
                GATE,
                if host_opens == "after" {
                    alone
                } else {
                    with_home
                },
            )
            .await;
            let mut asked = heard().await;
            asked.retain(|what| what.starts_with("asked"));
            assert_eq!(asked, ["asked chat 1"], "{answer:?} {host_opens}");
            closes(GATE);
            ends(GATE).await;
        }
    }

    // Nothing goes over the page `onLaunch` picked when the tap opens none.
    store().start_logic(START).unwrap();
    app(START).eval_logic("1".into()).await.unwrap();
    let handled = tokio::task::spawn_blocking(|| lxapp::open_lxapp(START, tap("soon handled")));
    tokio::time::sleep(Duration::from_millis(150)).await;
    host_shows(START, "");
    handled.await.unwrap().unwrap();
    host_creates(START, &presented(START), PageNamedBy::Runtime);
    stands(START, &["list start"]).await;
    ends(START).await;

    // What is asked before `onLaunch` picked goes before its page, as in an open that waits.
    for (answer, then) in [("", "chat 1"), ("handled", "list start")] {
        store().make_live(SLOW).unwrap();
        host_shows(SLOW, "");
        opens_by(SLOW, tap(answer));
        tokio::time::sleep(Duration::from_millis(2300)).await;
        stands(SLOW, &["home", then]).await;
        ends(SLOW).await;
    }

    // Both at the same moment, with a start page that must not show besides.
    for _ in 0..20 {
        store().make_live(START).unwrap();
        let both = Arc::new(std::sync::Barrier::new(2));
        let with = both.clone();
        let tap = tokio::task::spawn_blocking(move || {
            with.wait();
            lxapp::open_lxapp(START, tap("")).map(|_| ())
        });
        let home = tokio::task::spawn_blocking(move || {
            both.wait();
            host_shows(START, "");
        });
        tap.await.unwrap().unwrap();
        home.await.unwrap();
        host_creates(START, &presented(START), PageNamedBy::Runtime);
        for _ in 0..50 {
            store().make_views(START).await.unwrap();
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        // Home shows at its own first page, or at the picked one if `onLaunch` was done by then.
        let stack = stack(START);
        assert!(
            stack == ["home", "chat 1"] || stack == ["list start", "chat 1"],
            "{stack:?}"
        );
        closes(START);
        ends(START).await;
    }

    // Both at the same moment.
    for _ in 0..20 {
        store().make_live(GATE).unwrap();
        let both = Arc::new(std::sync::Barrier::new(2));
        let with = both.clone();
        let tap = tokio::task::spawn_blocking(move || {
            with.wait();
            lxapp::open_lxapp(GATE, tap(""))
        });
        let home = tokio::task::spawn_blocking(move || {
            both.wait();
            host_shows(GATE, "");
        });
        let began = std::time::Instant::now();
        tap.await.unwrap().unwrap();
        assert!(began.elapsed() < Duration::from_millis(1000), "it was lost");
        home.await.unwrap();
        host_creates(GATE, &presented(GATE), PageNamedBy::Runtime);
        stands(GATE, &["home", "chat 1"]).await;
        let mut asked = heard().await;
        asked.retain(|what| what.starts_with("asked"));
        assert_eq!(asked, ["asked chat 1"]);
        closes(GATE);
        ends(GATE).await;
    }
}

/// Host code that opens an lxapp at a page asks for it, whether the lxapp is open or not.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_host_code_opens_an_lxapp_at_is_asked_for() {
    let _turn = alone().await;
    opens(HOME, None, json!({}));
    for (answer, expected) in [("", &["home", "chat 1"][..]), ("handled", &["home"])] {
        store().make_live(GATE).unwrap();
        host_shows(GATE, &format!("pages/chat/index?id=1&answer={answer}"));
        stands(GATE, expected).await;
        let mut asked = heard().await;
        asked.retain(|what| what.starts_with("asked"));
        assert_eq!(asked, ["asked chat 1"]);
        ends(GATE).await;
    }
    // One that names no page only brings it up.
    opens(GATE, None, json!({}));
    pushes(GATE, "chat", "?id=2");
    stands(GATE, &["home", "chat 2"]).await;
    heard().await;
    host_shows(GATE, "");
    stands(GATE, &["home", "chat 2"]).await;
    let none: [&str; 0] = [];
    assert_eq!(heard().await, none);
    ends(GATE).await;
}

/// The page and params `lingxia.yaml` declares for a main or a popover are where it starts.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_asks_for_the_page_an_lxapp_is_declared_at() {
    let _turn = alone().await;
    opens(HOME, None, json!({}));
    let declared = "pages/chat/index?id=1";
    let none: [&str; 0] = [];
    let asked = async |appid| {
        let mut heard = heard_by(appid).await;
        heard.retain(|what| what.starts_with("asked"));
        heard
    };
    // On a Mac the layout shows a main as soon as it is registered, before its page is named.
    for nameless in [true, false] {
        store().make_live(DECLARED).unwrap();
        let main = json!({
            "id": "dashboard",
            "content": { "kind": "lxapp", "appId": DECLARED, "path": declared },
            "presentation": { "capabilities": { "close": false, "rename": false } },
        });
        let main = serde_json::from_value(main).unwrap();
        app(HOME).open_host_main(main).unwrap();
        if nameless {
            host_shows(DECLARED, "");
        }
        host_creates(DECLARED, declared, PageNamedBy::HostConfig);
        stands(DECLARED, &["chat 1"]).await;
        assert_eq!(asked(DECLARED).await, none, "{nameless}");
        // Host code still asks, and a declared open of an open lxapp moves nothing.
        host_shows(DECLARED, "pages/chat/index?id=2");
        stands(DECLARED, &["chat 1", "chat 2"]).await;
        assert_eq!(asked(DECLARED).await, ["asked chat 2"]);
        pushes(DECLARED, "list", "");
        host_creates(DECLARED, "pages/home/index", PageNamedBy::HostConfig);
        stands(DECLARED, &["chat 1", "chat 2", "list"]).await;
        // Host code may ask for a page below the top; a host that reports one says no params.
        host_shows(DECLARED, "pages/chat/index");
        stands(DECLARED, &["chat 1", "chat 2", "list"]).await;
        assert_eq!(asked(DECLARED).await, none);
        host_shows(DECLARED, "pages/chat/index?id=2");
        stands(DECLARED, &["chat 1", "chat 2"]).await;
        assert_eq!(asked(DECLARED).await, ["asked chat 2"]);
        closes(DECLARED);
        host_shows(DECLARED, "");
        stands(DECLARED, &["chat 1"]).await;
        assert_eq!(asked(DECLARED).await, none);
        restarts(DECLARED).await;
        stands(DECLARED, &["chat 1"]).await;
        assert_eq!(asked(DECLARED).await, none);

        // A tap that opened no page leaves it there.
        closes(DECLARED);
        opens_by(DECLARED, tap("handled"));
        host_creates(DECLARED, declared, PageNamedBy::HostConfig);
        stands(DECLARED, &["chat 1"]).await;
        assert_eq!(asked(DECLARED).await, ["asked chat 1"]);

        // The layout shows the main when the page of a tap is decided and not reported yet.
        closes(DECLARED);
        let week = LxAppStartupOptions::for_page(Some("chat"), Some(&json!({ "id": "7" })));
        lxapp::open_lxapp(DECLARED, week.unwrap()).unwrap();
        host_creates(DECLARED, declared, PageNamedBy::HostConfig);
        host_creates(DECLARED, &presented(DECLARED), PageNamedBy::Runtime);
        stands(DECLARED, &["chat 7"]).await;
        assert_eq!(asked(DECLARED).await, ["asked chat 7"]);
        app(HOME).close_main_surface("dashboard", "user");
        ends(DECLARED).await;
    }

    // A popover is no main: only the open itself says it.
    for (path, expected) in [
        (declared, ["chat 1"]),
        ("pages/home/index?id=1", ["home 1"]),
    ] {
        store().make_live(GATE).unwrap();
        host_creates(GATE, path, PageNamedBy::HostConfig);
        stands(GATE, &expected).await;
        // Twice: the restarted one knows its page as well.
        for _ in 0..2 {
            restarts(GATE).await;
            stands(GATE, &expected).await;
        }
        assert_eq!(asked(GATE).await, none);
        ends(GATE).await;
    }
    // A gate in `onLaunch` holds there too.
    store().start_logic(START).unwrap();
    app(START).eval_logic("1".into()).await.unwrap();
    host_creates(START, declared, PageNamedBy::HostConfig);
    stands(START, &["list start"]).await;
    ends(START).await;
}

/// The gate as the guide shows it, word by word.
#[tokio::test(flavor = "multi_thread")]
async fn a_sign_in_gate_leads_on_to_what_was_asked_last() {
    let _turn = alone().await;
    let chat =
        |id: &str| LxAppStartupOptions::for_page(Some("chat"), Some(&json!({ "id": id }))).unwrap();
    let link = || LxAppStartupOptions::new("?code=3").set_link_url("https://example.com/a".into());
    // The person signs in, once the page of it has loaded.
    let signs_in = async || {
        let tap = "globalThis.signIn ? (signIn(), signIn = null, true) : false";
        for _ in 0..100 {
            store().make_views(GATED).await.unwrap();
            if app(GATED).eval_logic(tap.into()).await.unwrap() == json!(true) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("no sign-in page loaded");
    };
    opens(HOME, None, json!({}));

    // Nothing asked: the sign-in, then the first page.
    opens(GATED, None, json!({}));
    stands(GATED, &["sign-in"]).await;
    signs_in().await;
    stands(GATED, &["home"]).await;

    // Closed and opened again with its Logic alive, no hook asks; what is asked for does.
    let signs_out = "delete user.userId".to_string();
    app(GATED).eval_logic(signs_out).await.unwrap();
    closes(GATED);
    opens(GATED, None, json!({}));
    stands(GATED, &["home"]).await;
    for asked in [chat("7"), chat("8"), link()] {
        opens_by(GATED, asked);
        stands(GATED, &["home", "sign-in"]).await;
    }
    signs_in().await;
    stands(GATED, &["chat 8"]).await;
    lxapp::open_lxapp(GATED, chat("9")).unwrap();
    host_shows(GATED, "");
    stands(GATED, &["chat 8", "chat 9"]).await;
    ends(GATED).await;

    // A tap starts it.
    opens_by(GATED, chat("7"));
    stands(GATED, &["sign-in"]).await;
    signs_in().await;
    stands(GATED, &["chat 7"]).await;
    ends(GATED).await;
}

/// `page` is `null` then, and nothing but the link and its params is asked.
#[tokio::test(flavor = "multi_thread")]
async fn a_link_to_a_page_that_is_none_of_its_own_opens_no_page() {
    let _turn = alone().await;
    opens(HOME, None, json!({}));
    let url = "https://example.com/lxapp/open?path=pages/old/index&id=8";
    for path in ["pages/old/index", "lxplugin/com.example.pay/pages/pay"] {
        let link = || LxAppStartupOptions::new(&format!("{path}?id=8")).set_link_url(url.into());
        let told = [format!("asked null 8 {url}")];
        opens_by(GATE, link());
        stands(GATE, &["home"]).await;
        let mut asked = heard().await;
        asked.retain(|what| what.starts_with("asked"));
        assert_eq!(asked, told);
        pushes(GATE, "chat", "?id=2");
        stands(GATE, &["home", "chat 2"]).await;
        opens_by(GATE, link());
        stands(GATE, &["home", "chat 2"]).await;
        assert_eq!(heard().await, told);
        ends(GATE).await;
        // Nor in one without an `onOpen`.
        opens_by(CHAT, link());
        stands(CHAT, &["home"]).await;
        ends(CHAT).await;
    }
}

/// Every request is asked, and an answer older than one followed already opens nothing.
#[tokio::test(flavor = "multi_thread")]
async fn of_two_requests_the_later_one_wins() {
    let _turn = alone().await;
    let chat = |id: &str, answer: &str| {
        let params = json!({ "id": id, "answer": answer });
        LxAppStartupOptions::for_page(Some("chat"), Some(&params)).unwrap()
    };
    opens(HOME, None, json!({}));
    for (newer, expected) in [
        ("", &["home", "chat 2"][..]),
        ("handled", &["home"]),
        ("throws", &["home"]),
    ] {
        opens(GATE, None, json!({}));
        opens_by(GATE, chat("1", "late "));
        opens_by(GATE, chat("2", newer));
        tokio::time::sleep(Duration::from_millis(2300)).await;
        stands(GATE, expected).await;
        ends(GATE).await;
    }
    // One that opens nothing by itself leaves the older one its page.
    opens(GATE, None, json!({}));
    opens_by(GATE, chat("1", "late "));
    opens_by(GATE, LxAppStartupOptions::new("?id=3"));
    tokio::time::sleep(Duration::from_millis(2300)).await;
    stands(GATE, &["home", "chat 1"]).await;

    // Both come before the host has shown the lxapp again.
    opens(HOME, None, json!({}));
    heard().await;
    let link = "https://example.com/reset?id=8";
    let options = LxAppStartupOptions::new("?id=8").set_link_url(link.into());
    lxapp::open_lxapp(GATE, options).unwrap();
    lxapp::open_lxapp(GATE, chat("4", "")).unwrap();
    host_creates(GATE, &presented(GATE), PageNamedBy::Runtime);
    stands(GATE, &["home", "chat 1", "chat 4"]).await;
    let mut asked = heard().await;
    asked.retain(|what| what.starts_with("asked"));
    assert_eq!(asked, [&format!("asked null 8 {link}"), "asked chat 4"]);

    // Closed while its `onOpen` thinks, and opened by its icon.
    opens_by(GATE, chat("5", "late list"));
    closes(GATE);
    opens(GATE, None, json!({}));
    tokio::time::sleep(Duration::from_millis(2300)).await;
    stands(GATE, &["home"]).await;
    ends(GATE).await;
}

/// An answer opens as a page asked for does: never refused for the tabs or a full stack.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_opens_by_the_way_of_a_page_asked_for() {
    let _turn = alone().await;
    opens(HOME, None, json!({}));
    opens(GATE_TABS, None, json!({}));
    pushes(GATE_TABS, "chat", "?id=2");
    stands(GATE_TABS, &["home", "chat 2"]).await;
    opens(
        GATE_TABS,
        Some("chat"),
        json!({ "id": "1", "answer": "home" }),
    );
    stands(GATE_TABS, &["home"]).await;
    let ids = ["2", "3", "4", "5", "6", "7", "8", "9", "10"];
    for answer in ["note", "reuses"] {
        for id in ids {
            pushes(GATE_TABS, "chat", &format!("?id={id}"));
        }
        opens(
            GATE_TABS,
            Some("chat"),
            json!({ "id": "1", "answer": answer }),
        );
        let mut expected = vec!["home"];
        let chats: Vec<_> = ids[..8].iter().map(|id| format!("chat {id}")).collect();
        expected.extend(chats.iter().map(String::as_str));
        expected.push("note");
        stands(GATE_TABS, &expected).await;
        opens(GATE_TABS, Some("home"), json!({ "answer": "home" }));
        stands(GATE_TABS, &["home"]).await;
    }
    let told = heard_by(GATE_TABS).await;
    assert!(
        !told.iter().any(|what| what.starts_with("failed")),
        "{told:?}"
    );
    ends(GATE_TABS).await;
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

#[tokio::test(flavor = "multi_thread")]
async fn workspace_moves_keep_a_live_lxapp_session_and_its_page_stack() {
    let _turn = alone().await;
    opens(HOME, None, json!({}));
    let aside = lxapp::LxAppOpenRegion::Aside;
    let main = lxapp::LxAppOpenRegion::Main;
    let options = LxAppStartupOptions::new("");
    lxapp::open_lxapp_in_region(Some(&app(HOME)), PANEL, aside, None, options).unwrap();
    assert_eq!(
        app(HOME).shell_surface_role(PANEL),
        Some(lxapp::SurfaceRole::Aside)
    );
    let session = app(PANEL).session_id();
    app(PANEL).on_lxapp_opened(String::new(), session);
    stands(PANEL, &["home"]).await;
    pushes(PANEL, "chat", "?id=7");
    stands(PANEL, &["home", "chat 7"]).await;

    for (role, region) in [
        (lxapp::SurfaceRole::Main, main),
        (lxapp::SurfaceRole::Aside, aside),
    ] {
        app(HOME).move_workspace_surface(PANEL, role).await.unwrap();
        assert_eq!(app(HOME).shell_surface_role(PANEL), Some(role));
        assert_eq!(lxapp::open_region(PANEL), Some(region));
        assert_eq!(app(PANEL).session_id(), session);
        stands(PANEL, &["home", "chat 7"]).await;
    }
    ends(PANEL).await;
}

/// The person left the side panel hidden; the link shows it again, with the page it asks for.
#[tokio::test(flavor = "multi_thread")]
async fn a_link_to_an_lxapp_in_the_side_panel_is_answered_there() {
    let _turn = alone().await;
    opens(HOME, None, json!({}));
    let link = || LxAppStartupOptions::for_page(Some("chat"), Some(&json!({ "id": "1" }))).unwrap();
    assert!(
        !lxapp::reopen_in_place(HOME, &link()).await.unwrap(),
        "a main"
    );

    let (aside, none) = (lxapp::LxAppOpenRegion::Aside, LxAppStartupOptions::new(""));
    lxapp::open_lxapp_in_region(Some(&app(HOME)), CHAT, aside, None, none).unwrap();
    app(CHAT).on_lxapp_opened(String::new(), app(CHAT).session_id());
    stands(CHAT, &["home"]).await;
    let home = app(HOME);
    let hidden = home.set_shell_surface_visible(CHAT, false, None, None);
    hidden.await.unwrap();
    let asked = || {
        store()
            .platform()
            .calls_to("ensure_managed_surface_provider")
            .len()
    };
    let before = asked();

    assert!(lxapp::reopen_in_place(CHAT, &link()).await.unwrap());
    assert_eq!(asked(), before + 1, "the host shows the panel");
    stands(CHAT, &["home", "chat 1"]).await;
    assert_eq!(lxapp::open_region(CHAT), Some(aside));
    stands(HOME, &["home"]).await;
    ends(CHAT).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_to_an_lxapp_in_a_sheet_is_answered_there() {
    let _turn = alone().await;
    opens(HOME, None, json!({}));
    let sheet = LxAppStartupOptions::new("").set_open_mode(LxAppOpenMode::Sheet);
    lxapp::open_lxapp(CHAT, sheet).unwrap();
    app(CHAT).on_lxapp_opened(presented(CHAT), app(CHAT).session_id());
    stands(CHAT, &["home"]).await;
    let session = app(CHAT).session_id();

    let link = LxAppStartupOptions::for_page(Some("chat"), Some(&json!({ "id": "1" }))).unwrap();
    assert!(lxapp::reopen_in_place(CHAT, &link).await.unwrap());
    stands(CHAT, &["home", "chat 1"]).await;
    assert_eq!(
        lxapp::open_region(CHAT),
        Some(lxapp::LxAppOpenRegion::Sheet)
    );
    assert_eq!(app(CHAT).session_id(), session);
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
    // The last burst can leave the window shared by these tests minimized.
    app(HOME).host_window_seen(true);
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
