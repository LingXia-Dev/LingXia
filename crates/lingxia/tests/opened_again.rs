//! An lxapp the window shows already is nothing new to it when code opens it again, however it got
//! there: that keeps a desktop app behind the program the user is in.

use lingxia_platform::fake::Call;
use lxapp::LxAppOpenRegion::Main;
use lxapp::{LxAppDelegate, LxAppStartupOptions};
use serde_json::json;
use std::sync::Arc;

const HOME: &str = "com.example.again-home";
const OTHER: &str = "com.example.again-other";
const WARMED: &str = "com.example.again-warmed";
const PAGE: &str = "pages/home/index";

fn __lingxia_install_routes() {}

fn store() -> &'static lingxia::testing::TestStore {
    static STORE: std::sync::OnceLock<lingxia::testing::TestStore> = std::sync::OnceLock::new();
    STORE
        .get_or_init(|| lingxia::testing::TestStore::__desktop(__lingxia_install_routes).home(HOME))
}

fn package(root: &std::path::Path, appid: &str) -> std::path::PathBuf {
    let dir = root.join(appid);
    std::fs::create_dir_all(&dir).unwrap();
    let logic = r#"__registerApp({}); __registerPage("pages/home/index", { data: {} });"#;
    std::fs::write(dir.join("logic.js"), logic).unwrap();
    let manifest = json!({
        "minRuntime": env!("CARGO_PKG_VERSION"),
        "appId": appid,
        "version": "1.0.0",
        "logic": true,
        "pages": [{ "name": "home", "path": PAGE }],
    });
    std::fs::write(dir.join("lxapp.json"), manifest.to_string()).unwrap();
    dir
}

fn app(appid: &str) -> Arc<lingxia::LxApp> {
    lxapp::try_get(appid).unwrap_or_else(|| panic!("{appid} is not live"))
}

/// The host mounts the main and reports it.
fn mounted(appid: &str) {
    let app = app(appid);
    app.set_active_main();
    let session = app.session_id();
    app.on_lxapp_opened(String::new(), session);
}

/// The lxapps that asked for the front since the last call, and whether as newly shown.
fn asked() -> Vec<(String, bool)> {
    let calls = store().platform().take_calls().into_iter();
    calls
        .filter_map(|call| match call {
            Call::ActivateMain { app, newly_shown } => Some((app, newly_shown)),
            _ => None,
        })
        .collect()
}

/// `lx.nav.go({ app })` from another lxapp, or native code or a link that opens it.
fn goes_to(appid: &str) {
    lxapp::open_lxapp(appid, LxAppStartupOptions::new("")).unwrap();
}

/// `lx.control.workspace.open({ app }, { placement: 'main' })` of an lxapp that is open.
async fn places(appid: &str) {
    lxapp::show_lxapp_in_region(None, appid, Main, None)
        .await
        .unwrap();
}

/// The same of one that is not open yet, or by native code.
fn opens_as_main(appid: &str) {
    lxapp::open_lxapp_in_region(None, appid, Main, None, LxAppStartupOptions::new("")).unwrap();
}

/// `appid`, on screen by now, is opened again each way, more than once.
async fn is_nothing_new(way: &str, appid: &str) {
    asked();
    for _ in 0..2 {
        goes_to(appid);
        assert_eq!(asked(), [(appid.to_string(), false)], "{way}, nav.go");
        places(appid).await;
        assert_eq!(asked(), [(appid.to_string(), false)], "{way}, workspace");
        opens_as_main(appid);
        let asks = asked();
        let nothing_new = |ask: &(String, bool)| *ask == (appid.to_string(), false);
        assert!(
            !asks.is_empty() && asks.iter().all(nothing_new),
            "{way}, native: {asks:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_lxapp_on_screen_is_nothing_new_however_it_got_there() {
    let packages = tempfile::tempdir().unwrap();
    for appid in [HOME, OTHER, WARMED] {
        store().stage(package(packages.path(), appid)).unwrap();
    }

    // The host brings its home up at the start, without an open.
    store().start_logic(HOME).unwrap();
    mounted(HOME);
    is_nothing_new("home at the start", HOME).await;

    goes_to(OTHER);
    mounted(OTHER);
    is_nothing_new("opened", OTHER).await;

    store().start_logic(WARMED).unwrap();
    goes_to(WARMED);
    mounted(WARMED);
    is_nothing_new("warmed, then opened", WARMED).await;

    assert!(app(HOME).set_active_main_surface(OTHER));
    is_nothing_new("its row was pressed", OTHER).await;
    goes_to(WARMED);
    mounted(WARMED);
    is_nothing_new("opened from behind another", WARMED).await;

    let closed = app(HOME).close_main_surface(WARMED, "user");
    assert_eq!(closed.removed(), [WARMED]);
    app(WARMED).on_lxapp_closed(app(WARMED).session_id());
    let front = app(HOME).surface_switcher_snapshot().active_surface_id;
    let front = front.unwrap();
    is_nothing_new("the one in front was closed", &front).await;

    // This open shows the closed one and asks for the front behind that: it is new, once.
    asked();
    opens_as_main(WARMED);
    assert_eq!(asked(), [(WARMED.to_string(), true)]);
    mounted(WARMED);
    is_nothing_new("placed", WARMED).await;

    // So is one that comes back from behind another, or from under a browser tab.
    assert!(app(HOME).set_active_main_surface(HOME));
    places(WARMED).await;
    assert_eq!(asked(), [(WARMED.to_string(), true)]);
    let shell = app(HOME);
    shell
        .add_browser_main("t1", "https://example.com/")
        .unwrap();
    assert!(shell.set_active_main_surface(&lxapp::browser_main_surface_id("t1")));
    asked();
    places(WARMED).await;
    assert_eq!(asked(), [(WARMED.to_string(), true)]);
    is_nothing_new("from under a browser tab", WARMED).await;

    // Moved to the side it leaves the main area to one that nobody asked for.
    shell.remove_browser_main("t1");
    asked();
    app(WARMED).demote_main_to_aside("").unwrap();
    let left = shell.surface_switcher_snapshot().active_surface_id.unwrap();
    assert_ne!(left, WARMED);
    assert_eq!(asked(), [(left, false)]);
}
