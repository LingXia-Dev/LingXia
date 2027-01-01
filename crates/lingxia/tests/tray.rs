#![cfg(all(feature = "testing", feature = "standard"))]

use lxapp::{LxAppDelegate, LxAppStartupOptions, LxAppUiEventType, PageInstanceEvent};
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn the_tray_stays_open_below_other_apps() {
    const TRAY: &str = "com.example.tray";
    const OTHER: &str = "com.example.other";
    let store = lingxia::testing::TestStore::__desktop(|| {}).home(TRAY);
    let root = tempfile::tempdir().unwrap();
    for id in [TRAY, OTHER] {
        let dir = root.path().join(id);
        std::fs::create_dir(&dir).unwrap();
        let manifest = json!({
            "appId": id, "version": "1.0.0", "minRuntime": env!("CARGO_PKG_VERSION"),
            "logic": true, "pages": [
                {"name":"first", "path":"pages/first/index"},
                {"name":"second", "path":"pages/second/index"},
                {"name":"tray", "path":"pages/tray/index"}
            ],
            "tabBar": {"items":[{"page":"first"},{"page":"second"}]}
        });
        std::fs::write(dir.join("lxapp.json"), manifest.to_string()).unwrap();
        std::fs::write(
            dir.join("logic.js"),
            r#"
            globalThis.hidden = [];
            __registerApp({ onHide(e) { hidden.push(e.reason); } });
            __registerPage("pages/first/index", {data:{}});
            __registerPage("pages/second/index", {data:{}});
            __registerPage("pages/tray/index", {data:{}});
        "#,
        )
        .unwrap();
        store.stage(dir).unwrap();
    }

    store.make_live(TRAY).unwrap();
    let tray = lxapp::try_get(TRAY).unwrap();
    let start = LxAppStartupOptions::new("").start_only();
    let launch = LxAppStartupOptions::for_page(Some("tray"), None)
        .unwrap()
        .start_only();
    lxapp::__private::declare_home_start(&tray, &launch);
    let tray = lxapp::open_lxapp(TRAY, start).unwrap();
    let presented = || {
        tray.clone()
            .on_lxapp_opened(String::new(), tray.session_id())
    };
    presented();
    assert_eq!(lxapp::get_current_lxapp().0, TRAY);
    assert_eq!(tray.live_page_instances().len(), 1);
    assert_eq!(tray.current_page().unwrap().path(), "pages/tray/index");
    assert!(!lingxia_host_config::home_presented());
    store.load_page(TRAY).await.unwrap();
    assert!(lingxia_host_config::home_presented());
    assert!(!tray.is_shown());
    assert!(!tray.current_page().unwrap().automation_state().ready);
    assert!(tray.on_lxapp_event(LxAppUiEventType::TabBarClick, "0".into()));
    assert_eq!(lxapp::get_current_lxapp().1, "pages/first/index");
    store.load_page(TRAY).await.unwrap();
    assert!(tray.on_lxapp_event(LxAppUiEventType::TabBarClick, "1".into()));
    assert_eq!(lxapp::get_current_lxapp().1, "pages/second/index");
    assert!(tray.surface_switcher_snapshot().items.is_empty());
    store.load_page(TRAY).await.unwrap();
    let page = tray.current_page().unwrap();
    tray.notify_page_instance(&page.instance_id(), PageInstanceEvent::Mounted)
        .unwrap();
    tray.notify_page_instance(&page.instance_id(), PageInstanceEvent::Visible)
        .unwrap();
    assert!(tray.is_shown());

    let other = lxapp::open_lxapp(OTHER, LxAppStartupOptions::new("")).unwrap();
    other
        .clone()
        .on_lxapp_opened(String::new(), other.session_id());
    assert!(tray.is_shown());
    presented();
    assert_eq!(lxapp::get_current_lxapp().0, OTHER);
    lxapp::close_lxapp(OTHER).unwrap();
    assert_eq!(lxapp::get_current_lxapp().0, TRAY);
    assert_eq!(
        tray.eval_logic("globalThis.hidden".into()).await.unwrap(),
        json!([])
    );
    assert!(tray.is_shown());
}
