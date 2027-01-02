//! On a desktop an lxapp's `onShow` and `onHide` follow whether its main is the one in front,
//! not who changed it.

use lxapp::LxAppDelegate;
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;

const HOME: &str = "com.example.visible-home";
const OTHER: &str = "com.example.visible-other";
const DECLARED: &str = "com.example.visible-declared";
const LATE: &str = "com.example.visible-late";
const TABS: &str = "com.example.visible-tabs";
const PAGE: &str = "pages/home/index";
const TAB: &str = "pages/tab/index";

fn __lingxia_install_routes() {}

fn package(root: &std::path::Path, appid: &str) -> std::path::PathBuf {
    let dir = root.join(appid);
    std::fs::create_dir_all(&dir).unwrap();
    let logic = r#"
        globalThis.heard = [];
        const hear = what => { globalThis.heard.push(what); };
        __registerApp({
            onLaunch() { globalThis.launches = (globalThis.launches ?? 0) + 1; },
            onOpen({ link, params }) {
                hear("asked " + (link ? link.url : params.id));
                return "handled";
            },
            onShow(e) { hear(`show ${e.reason}`); },
            onHide(e) { hear(`hide ${e.reason}`); },
        });
        __registerPage("pages/home/index", {
            data: {},
            onShow() { hear("page show"); },
            onHide() { hear("page hide"); },
        });
        __registerPage("pages/tab/index", {
            data: {},
            onShow() { hear("tab show"); },
            onHide() { hear("tab hide"); },
        });"#;
    std::fs::write(dir.join("logic.js"), logic).unwrap();
    let mut manifest = json!({
        "minRuntime": env!("CARGO_PKG_VERSION"),
        "appId": appid,
        "version": "1.0.0",
        "logic": true,
        "pages": [{ "name": "home", "path": PAGE }, { "name": "tab", "path": TAB }],
    });
    if appid == TABS {
        manifest["tabBar"] = json!({ "items": [{ "page": "home" }, { "page": "tab" }] });
    }
    std::fs::write(dir.join("lxapp.json"), manifest.to_string()).unwrap();
    dir
}

fn app(appid: &str) -> Arc<lingxia::LxApp> {
    lxapp::try_get(appid).unwrap_or_else(|| panic!("{appid} is not live"))
}

/// `lx.nav.go({ app })`, or a link: the runtime opens, the host brings the main to the front and
/// reports it.
fn opens(appid: &str, query: &str) {
    let app = lxapp::open_lxapp(appid, lxapp::LxAppStartupOptions::new(query));
    app.unwrap().set_active_main();
    presented(appid);
}

/// A host asks for the page once at layout and once when opening the main.
fn brings_up(appid: &str) {
    store().start_logic(appid).unwrap();
    app(appid).set_active_main();
    presented(appid);
    asks_again(appid);
}

/// The host asks once more for the page it has.
fn asks_again(appid: &str) {
    presented(appid);
}

/// The host answers an open, and reports the page when it mounts it: not again for one it kept.
fn presented(appid: &str) {
    let kept = app(appid).is_opened();
    let session = app(appid).session_id();
    app(appid).on_lxapp_opened(String::new(), session);
    if !kept {
        let _ = lxapp::notify_page_host_visibility(appid, PAGE, true);
    }
}

/// A press on the second tab of `appid`, whose page the host then mounts and reports.
fn presses_tab(appid: &str) {
    let press = lxapp::LxAppUiEventType::TabBarClick;
    assert!(app(appid).on_lxapp_event(press, "1".into()));
    app(appid).on_page_show(TAB.into());
}

fn store() -> &'static lingxia::testing::TestStore {
    static STORE: std::sync::OnceLock<lingxia::testing::TestStore> = std::sync::OnceLock::new();
    STORE
        .get_or_init(|| lingxia::testing::TestStore::__desktop(__lingxia_install_routes).home(HOME))
}

/// The user closes `appid`'s row.
fn closes(appid: &str) {
    let closed = app(HOME).close_main_surface(appid, "user");
    assert_eq!(closed.removed(), [appid]);
    reports_closed(appid);
}

/// Closes `appid` and ends its Logic.
async fn ends(appid: &str) {
    // Seen by `launches` if that Logic should live on.
    let marked = app(appid)
        .eval_logic("globalThis.launches = 5".into())
        .await;
    marked.unwrap();
    lxapp::close_lxapp(appid).unwrap();
}

/// How often `appid`'s Logic launched.
async fn launches(appid: &str) -> serde_json::Value {
    let launches = app(appid).eval_logic("globalThis.launches".into()).await;
    launches.unwrap()
}

/// The `id` among the params of the page `appid` shows.
fn page_id(appid: &str) -> serde_json::Value {
    let page = app(appid).current_page().unwrap();
    page.automation_state().query["id"].clone()
}

/// The host's report that `appid` left the screen; its row stays when it restarts.
fn reports_closed(appid: &str) {
    let session = app(appid).session_id();
    app(appid).on_lxapp_closed(session);
}

/// `appid` hears of a press on its row and of the press that takes it away again.
#[track_caller]
fn follows_its_row(appid: &str) -> impl Future<Output = ()> + '_ {
    let line = std::panic::Location::caller().line();
    async move {
        presses_row(HOME);
        heard(HOME).await;
        heard(appid).await;
        presses_row(appid);
        hears_from(line, appid, &BACK).await;
        hears_from(line, HOME, &LEFT).await;
        presses_row(HOME);
        hears_from(line, appid, &LEFT).await;
        hears_from(line, HOME, &BACK).await;
    }
}

/// A press on the row of `surface` in the sidebar.
fn presses_row(surface: &str) {
    assert!(app(HOME).set_active_main_surface(surface), "{surface}");
}

async fn heard_so_far(appid: &str) -> Vec<String> {
    let heard = app(appid).eval_logic("globalThis.heard".into()).await;
    serde_json::from_value(heard.unwrap()).unwrap()
}

/// `appid`'s Logic hears `what` since the last call, and nothing more.
#[track_caller]
fn hears<'a>(appid: &'a str, what: &'a [&'a str]) -> impl Future<Output = ()> + 'a {
    hears_from(std::panic::Location::caller().line(), appid, what)
}

async fn hears_from(line: u32, appid: &str, what: &[&str]) {
    for _ in 0..100 {
        if heard_so_far(appid).await.len() >= what.len() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert_eq!(heard(appid).await, what, "{appid}, asked in line {line}");
}

/// What `appid`'s Logic heard since the last call, once nothing new comes. Its page is shown
/// exactly while the lxapp is.
async fn heard(appid: &str) -> Vec<String> {
    let mut last = heard_so_far(appid).await;
    let mut quiet = 0;
    while quiet < 5 {
        tokio::time::sleep(Duration::from_millis(30)).await;
        let now = heard_so_far(appid).await;
        quiet = if now == last { quiet + 1 } else { 0 };
        last = now;
    }
    let cleared = app(appid).eval_logic("globalThis.heard = []".into()).await;
    cleared.unwrap();
    // A close takes the page away.
    let shown = app(appid).is_opened().then(|| app(appid).is_shown());
    assert_eq!(store().page_shown(appid), shown, "{appid}");
    last
}

async fn nothing_opens_over_a_closed_lxapp() {
    let float = r#"(async () => {
        const float = lx.nav.open({ page: "home" }, { placement: "float" });
        const error = await float.opened.catch(error => error);
        return [error?.code, error?.reason, (await float.closed).reason];
    })()"#;
    assert_eq!(
        app(OTHER).eval_logic(float.into()).await.unwrap(),
        json!(["E_INVALID_STATE", "appClosed", "appClosed"])
    );
}

const NOTHING: [&str; 0] = [];
const LEFT: [&str; 1] = ["hide switchAway"];
const BACK: [&str; 1] = ["show switchBack"];

#[tokio::test(flavor = "multi_thread")]
async fn an_lxapp_hears_whether_its_main_is_in_front() {
    let packages = tempfile::tempdir().unwrap();
    for appid in [HOME, OTHER, DECLARED, LATE, TABS] {
        store().stage(package(packages.path(), appid)).unwrap();
    }

    brings_up(HOME);
    hears(HOME, &["show open"]).await;
    opens(OTHER, "");
    hears(HOME, &LEFT).await;
    hears(OTHER, &["show open"]).await;

    // By the sidebar, there and back; the row in front says nothing.
    presses_row(HOME);
    hears(HOME, &BACK).await;
    hears(OTHER, &LEFT).await;
    assert!(app(HOME).is_shown() && !app(OTHER).is_shown());
    presses_row(HOME);
    hears(HOME, &NOTHING).await;
    hears(OTHER, &NOTHING).await;

    // Opened again, the lxapp hears what is asked of it, and then that it is seen.
    opens(OTHER, "?id=7");
    hears(HOME, &LEFT).await;
    hears(OTHER, &["asked 7", "show switchBack"]).await;
    presses_row(HOME);
    presses_row(OTHER);
    presses_row(HOME);
    assert_eq!(heard(OTHER).await.last().unwrap(), "hide switchAway");
    assert!(app(HOME).is_shown() && !app(OTHER).is_shown());
    heard(HOME).await;

    // A host that asks again for the page in front says nothing new. A link is told once, and
    // where the lxapp is in front already it hears nothing else.
    asks_again(HOME);
    hears(HOME, &NOTHING).await;
    let link = || {
        lxapp::LxAppStartupOptions::new(&format!("{PAGE}?id=9"))
            .set_link_url("https://example.com/9".into())
    };
    let by_link = "asked https://example.com/9";
    let platform = store().platform();
    presses_row(OTHER);
    heard(OTHER).await;
    platform.fail("show_lxapp", lingxia::Error::internal("no window"));
    assert!(lxapp::open_lxapp(HOME, link()).is_err());
    platform.succeed("show_lxapp");
    opens(HOME, "");
    let told = heard(HOME).await;
    assert!(!told.iter().any(|what| what == by_link), "{told:?}");
    heard(OTHER).await;
    lxapp::open_lxapp(HOME, link()).unwrap();
    presented(HOME);
    asks_again(HOME);
    hears(HOME, &[by_link]).await;

    // With a browser tab in front no lxapp can be seen, whatever the host says of the last one.
    app(HOME)
        .add_browser_main("t1", "https://example.com/")
        .unwrap();
    presses_row(&lxapp::browser_main_surface_id("t1"));
    hears(HOME, &LEFT).await;
    lxapp::notify_lxapp_host_visibility(HOME, false).unwrap();
    lxapp::notify_lxapp_host_visibility(HOME, true).unwrap();
    hears(HOME, &NOTHING).await;
    presses_row(HOME);
    hears(HOME, &BACK).await;
    presses_row(&lxapp::browser_main_surface_id("t1"));
    hears(HOME, &LEFT).await;
    app(HOME).remove_browser_main("t1");
    let front = app(HOME).surface_switcher_snapshot().active_surface_id;
    assert_eq!(heard(&front.unwrap()).await, BACK);
    presses_row(HOME);
    heard(HOME).await;
    heard(OTHER).await;

    // Minimized and back: the lxapp in front hears it, whichever the host names.
    app(OTHER).host_window_seen(false);
    hears(HOME, &["hide background"]).await;
    app(OTHER).host_window_seen(true);
    hears(HOME, &["show foreground"]).await;
    hears(OTHER, &NOTHING).await;

    // A switch behind the minimized window is heard when the window comes back.
    app(HOME).host_window_seen(false);
    heard(HOME).await;
    presses_row(OTHER);
    lxapp::notify_lxapp_host_visibility(OTHER, true).unwrap();
    hears(OTHER, &NOTHING).await;
    app(HOME).host_window_seen(true);
    hears(OTHER, &BACK).await;
    hears(HOME, &NOTHING).await;

    // So is an open, a first one too. What is asked meanwhile is heard at once, in order.
    presses_row(HOME);
    heard(HOME).await;
    heard(OTHER).await;
    app(HOME).host_window_seen(false);
    hears(HOME, &["hide background"]).await;
    opens(OTHER, "?id=2");
    opens(OTHER, "?id=3");
    asks_again(OTHER);
    hears(OTHER, &["asked 2", "asked 3"]).await;
    app(HOME).host_window_seen(true);
    hears(OTHER, &BACK).await;
    app(HOME).host_window_seen(false);
    heard(OTHER).await;
    opens(LATE, "");
    asks_again(LATE);
    hears(LATE, &NOTHING).await;
    assert!(!app(LATE).is_on_screen(), "opened in a window nobody sees");
    app(HOME).host_window_seen(true);
    hears(LATE, &["show open"]).await;
    assert!(app(LATE).is_on_screen());
    lxapp::set_app_in_front(false);
    assert!(!app(LATE).is_on_screen(), "the host app is in the back");
    lxapp::set_app_in_front(true);
    presses_row(HOME);
    app(HOME).host_window_seen(false);
    heard(HOME).await;
    heard(LATE).await;
    lxapp::open_lxapp(LATE, link()).unwrap();
    app(LATE).set_active_main();
    presented(LATE);
    opens(LATE, "?id=4");
    hears(LATE, &[by_link, "asked 4"]).await;
    app(HOME).host_window_seen(true);
    hears(LATE, &BACK).await;

    // The one a close leaves in front hears of it when it can be seen, too.
    app(HOME).host_window_seen(false);
    closes(LATE);
    let front = app(HOME).surface_switcher_snapshot().active_surface_id;
    let front = front.unwrap();
    hears(&front, &NOTHING).await;
    app(HOME).host_window_seen(true);
    hears(&front, &BACK).await;

    // A test run counts as someone looking.
    presses_row(HOME);
    app(HOME).host_window_seen(false);
    heard(HOME).await;
    heard(OTHER).await;
    let run = lxapp::someone_looks_on(None);
    opens(OTHER, "");
    hears(OTHER, &BACK).await;
    drop(run);
    app(HOME).host_window_seen(true);
    heard(OTHER).await;

    // So does whoever asks for an lxapp from a terminal, even one that waits already, but not for
    // another that comes in front by itself then.
    app(HOME).host_window_seen(false);
    heard(OTHER).await;
    presses_row(HOME);
    hears(HOME, &NOTHING).await;
    let asked = lxapp::someone_looks_on(Some(HOME));
    let main = lxapp::LxAppOpenRegion::Main;
    lxapp::show_lxapp_in_region(None, HOME, main, None)
        .await
        .unwrap();
    hears(HOME, &BACK).await;
    opens(OTHER, "");
    hears(HOME, &LEFT).await;
    hears(OTHER, &NOTHING).await;
    drop(asked);
    let asked = lxapp::someone_looks_on(Some(LATE));
    // What it heard as it closed above.
    let cleared = app(LATE).eval_logic("globalThis.heard = []".into()).await;
    cleared.unwrap();
    opens(LATE, "");
    hears(LATE, &["show open"]).await;
    drop(asked);
    app(HOME).host_window_seen(true);
    hears(LATE, &NOTHING).await;
    closes(LATE);
    hears(LATE, &["hide close"]).await;
    opens(LATE, "?id=8");
    hears(LATE, &["asked 8", "show open"]).await;
    // By a link, which leaves nothing behind for the open after it.
    let opens_link = || {
        lxapp::open_lxapp(LATE, link()).unwrap();
        app(LATE).set_active_main();
        presented(LATE);
    };
    closes(LATE);
    hears(LATE, &["hide close"]).await;
    opens_link();
    hears(LATE, &[by_link, "show open"]).await;
    closes(LATE);
    hears(LATE, &["hide close"]).await;
    opens(LATE, "");
    hears(LATE, &["show open"]).await;
    assert_eq!(launches(LATE).await, 1);
    assert_eq!(page_id(LATE), serde_json::Value::Null);

    // Closed together with its Logic it launches again, and is asked the same way.
    ends(LATE).await;
    opens(LATE, "?id=8");
    hears(LATE, &["asked 8", "show open"]).await;
    assert_eq!(launches(LATE).await, 1);
    ends(LATE).await;
    opens_link();
    hears(LATE, &[by_link, "show open"]).await;
    assert_eq!(launches(LATE).await, 1);
    closes(LATE);
    presses_row(OTHER);
    heard(OTHER).await;
    heard(HOME).await;

    // So is one away from a browser tab, which no lxapp was told to leave.
    app(HOME)
        .add_browser_main("t2", "https://example.com/")
        .unwrap();
    presses_row(&lxapp::browser_main_surface_id("t2"));
    hears(OTHER, &LEFT).await;
    app(HOME).host_window_seen(false);
    presses_row(HOME);
    hears(HOME, &NOTHING).await;
    app(OTHER).host_window_seen(true);
    hears(HOME, &BACK).await;
    hears(OTHER, &NOTHING).await;
    app(HOME).remove_browser_main("t2");

    // A switch under a cover is heard when the cover is gone, and nobody sees that in a
    // minimized window.
    let cover = store().cover(HOME, PAGE).unwrap();
    hears(HOME, &NOTHING).await;
    presses_row(OTHER);
    hears(HOME, &LEFT).await;
    hears(OTHER, &NOTHING).await;
    app(HOME).host_window_seen(false);
    app(HOME).close_surface(&cover, "programmatic").unwrap();
    hears(OTHER, &NOTHING).await;
    app(HOME).host_window_seen(true);
    hears(OTHER, &BACK).await;
    presses_row(HOME);
    hears(HOME, &BACK).await;
    hears(OTHER, &LEFT).await;

    // An open under it as well, or later, where another came in front meanwhile.
    for returns in [false, true] {
        let cover = store().cover(HOME, PAGE).unwrap();
        opens(OTHER, "?id=5");
        hears(HOME, &LEFT).await;
        if returns {
            opens(HOME, "");
        }
        hears(HOME, &NOTHING).await;
        hears(OTHER, &["asked 5"]).await;
        app(HOME).close_surface(&cover, "programmatic").unwrap();
        if returns {
            hears(HOME, &BACK).await;
            hears(OTHER, &NOTHING).await;
            presses_row(OTHER);
            hears(HOME, &LEFT).await;
        }
        hears(OTHER, &BACK).await;
        presses_row(HOME);
        hears(HOME, &BACK).await;
        hears(OTHER, &LEFT).await;
    }

    // Ten quick switches end where the last one went, one hide for every show.
    for _ in 0..10 {
        presses_row(OTHER);
        presses_row(HOME);
    }
    let (home, other) = (heard(HOME).await, heard(OTHER).await);
    let count = |of: &[String], what: &str| of.iter().filter(|it| it.starts_with(what)).count();
    for (heard, last) in [(&home, "show switchBack"), (&other, "hide switchAway")] {
        assert_eq!(count(heard, "show"), count(heard, "hide"), "{heard:?}");
        assert!(heard.last().is_none_or(|it| it == last), "{heard:?}");
    }
    assert!(app(HOME).is_shown() && !app(OTHER).is_shown());

    // A row pressed while another layout is on its way to the screen: that layout, there last,
    // does not say who is in front.
    platform.before("present_layout", || presses_row(OTHER));
    let tab = app(HOME).add_browser_main("t3", "https://example.com/");
    tab.unwrap();
    hears(HOME, &LEFT).await;
    hears(OTHER, &BACK).await;
    assert!(app(OTHER).is_shown() && !app(HOME).is_shown());
    app(HOME).remove_browser_main("t3");
    presses_row(HOME);
    hears(HOME, &BACK).await;
    hears(OTHER, &LEFT).await;

    // A page of its own as a second main leaves its lxapp in front.
    let target = lxapp::PageSurfaceTarget::Page(lxapp::PageTarget::Path(PAGE.into()));
    let request = lxapp::PageSurfaceRequest::new("second", target).role(lxapp::SurfaceRole::Main);
    let second = app(HOME).open_surface(request).unwrap().id;
    presses_row(OTHER);
    hears(HOME, &LEFT).await;
    presses_row(&second);
    hears(HOME, &BACK).await;
    presses_row(HOME);
    lxapp::notify_lxapp_host_visibility(HOME, true).unwrap();
    hears(HOME, &NOTHING).await;
    app(HOME).close_surface(&second, "programmatic").unwrap();
    heard(HOME).await;
    heard(OTHER).await;

    // A closed main leaves the one it uncovers in front.
    opens(OTHER, "");
    heard(HOME).await;
    closes(OTHER);
    hears(HOME, &BACK).await;
    nothing_opens_over_a_closed_lxapp().await;

    // An open whose own show never comes does not keep the lxapp silent: overtaken by a close,
    // never presented by the host, or presented as an aside.
    opens(OTHER, "");
    lxapp::open_lxapp(OTHER, lxapp::LxAppStartupOptions::new("")).unwrap();
    closes(OTHER);
    opens(OTHER, "");
    follows_its_row(OTHER).await;
    lxapp::open_lxapp(OTHER, lxapp::LxAppStartupOptions::new("?id=8")).unwrap();
    follows_its_row(OTHER).await;
    closes(OTHER);
    let (aside, main) = (lxapp::LxAppOpenRegion::Aside, lxapp::LxAppOpenRegion::Main);
    let options = lxapp::LxAppStartupOptions::new("");
    lxapp::open_lxapp_in_region(Some(&app(HOME)), OTHER, aside, None, options).unwrap();
    presented(OTHER);
    assert!(app(HOME).is_shown() && app(OTHER).is_shown());
    // An aside leaves the screen and returns with the window, page and all; a main behind
    // another hears nothing of it.
    heard(HOME).await;
    heard(OTHER).await;
    for named in [HOME, OTHER] {
        app(named).host_window_seen(false);
        hears(HOME, &["hide background"]).await;
        hears(OTHER, &["hide background"]).await;
        assert!(!app(HOME).is_on_screen() && !app(OTHER).is_on_screen());
        app(named).host_window_seen(true);
        hears(HOME, &["show foreground"]).await;
        hears(OTHER, &["show foreground"]).await;
        assert!(app(HOME).is_on_screen() && app(OTHER).is_on_screen());
    }
    app(OTHER).move_to_region(main, None).unwrap();
    follows_its_row(OTHER).await;

    // Restarted, in a new session.
    presses_row(OTHER);
    let before = app(OTHER).session_id();
    let platform = store().platform();
    let presents = || platform.calls_to("show_lxapp").len();
    let asked = presents();
    app(OTHER).restart().unwrap();
    reports_closed(OTHER);
    for _ in 0..200 {
        tokio::time::sleep(Duration::from_millis(30)).await;
        if presents() > asked {
            break;
        }
    }
    assert_ne!(app(OTHER).session_id(), before);
    app(OTHER).set_active_main();
    presented(OTHER);
    follows_its_row(OTHER).await;

    // A second main the host brings up itself.
    brings_up(DECLARED);
    follows_its_row(DECLARED).await;

    // The hooks of a page that has loaded go inside those of its App, whoever switches.
    presses_row(HOME);
    store().load_page(HOME).await.unwrap();
    hears(HOME, &["page show"]).await;
    store().load_page(OTHER).await.unwrap();
    hears(OTHER, &NOTHING).await;
    let left = ["page hide", "hide switchAway"];
    let back = ["show switchBack", "page show"];
    presses_row(OTHER);
    hears(HOME, &left).await;
    hears(OTHER, &back).await;
    opens(HOME, "");
    hears(HOME, &back).await;
    hears(OTHER, &left).await;
    let unseen = ["page hide", "hide background"];
    app(HOME).host_window_seen(false);
    hears(HOME, &unseen).await;
    // The host reports the page before the lxapp.
    let _ = lxapp::notify_page_host_visibility(HOME, PAGE, true);
    hears(HOME, &NOTHING).await;
    app(HOME).host_window_seen(true);
    let seen = ["show foreground", "page show"];
    hears(HOME, &seen).await;

    // Logic that restarts in place out of sight, as after a save, hears of the return.
    presses_row(OTHER);
    hears(HOME, &left).await;
    app(HOME).cold_restart_and_wait().await.unwrap();
    store().load_page(HOME).await.unwrap();
    hears(HOME, &NOTHING).await;
    presses_row(HOME);
    hears(HOME, &back).await;
    app(HOME).host_window_seen(false);
    hears(HOME, &unseen).await;
    app(HOME).cold_restart_and_wait().await.unwrap();
    store().load_page(HOME).await.unwrap();
    hears(HOME, &NOTHING).await;
    app(HOME).host_window_seen(true);
    hears(HOME, &seen).await;

    // One nobody has seen yet still hears of its open.
    opens(LATE, "");
    ends(LATE).await;
    presses_row(HOME);
    heard(HOME).await;
    app(HOME).host_window_seen(false);
    heard(HOME).await;
    opens(LATE, "?id=6");
    app(LATE).cold_restart_and_wait().await.unwrap();
    store().load_page(LATE).await.unwrap();
    hears(LATE, &NOTHING).await;
    app(HOME).host_window_seen(true);
    hears(LATE, &["show open", "page show"]).await;

    // A close takes the page with it, so a reopen nobody sees yet is heard once it is seen.
    closes(LATE);
    hears(LATE, &["page hide", "hide close"]).await;
    app(HOME).host_window_seen(false);
    opens(LATE, "");
    hears(LATE, &NOTHING).await;
    // One that was not shown is not hidden either, nor is one twice.
    closes(LATE);
    hears(LATE, &NOTHING).await;
    opens(LATE, "");
    app(HOME).host_window_seen(true);
    hears(LATE, &["show open", "page show"]).await;
    // One an uninstall ends hears no close, and its reopen is held back all the same.
    app(LATE).shutdown().unwrap();
    closes(LATE);
    app(HOME).host_window_seen(false);
    opens(LATE, "");
    store().load_page(LATE).await.unwrap();
    hears(LATE, &NOTHING).await;
    app(HOME).host_window_seen(true);
    hears(LATE, &["show open", "page show"]).await;
    presses_row(HOME);
    hears(LATE, &left).await;
    closes(LATE);
    hears(LATE, &NOTHING).await;
    // Only an open one takes its Logic with it, which makes room for the next.
    opens(LATE, "");
    ends(LATE).await;

    // Closed on its second tab and opened on its first, it shows the second again.
    opens(TABS, "");
    store().load_page(TABS).await.unwrap();
    hears(TABS, &["show open", "page show"]).await;
    presses_tab(TABS);
    store().load_page(TABS).await.unwrap();
    hears(TABS, &["page hide", "tab show"]).await;
    closes(TABS);
    hears(TABS, &["tab hide", "hide close"]).await;
    opens(TABS, "");
    hears(TABS, &["show open", "page show"]).await;
    presses_tab(TABS);
    hears(TABS, &["page hide", "tab show"]).await;
}
