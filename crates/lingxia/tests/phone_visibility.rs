//! On a phone the host names one lxapp as the app leaves the screen and returns; every lxapp that
//! was on it hears so.

use lingxia_platform::traits::app_runtime::LxAppOpenMode;
use lxapp::{LxAppDelegate, LxAppStartupOptions};
use serde_json::json;
use std::sync::Arc;

const HOME: &str = "com.example.phone-home";
const SHOP: &str = "com.example.phone-shop";
const SHEET: &str = "com.example.phone-sheet";
const PAGE: &str = "pages/home/index";

fn __lingxia_install_routes() {}

fn app(appid: &str) -> Arc<lingxia::LxApp> {
    lxapp::try_get(appid).unwrap_or_else(|| panic!("{appid} is not live"))
}

/// The runtime opens `appid`, and the host shows it with its page.
fn opens(appid: &str, options: LxAppStartupOptions) {
    let app = lxapp::open_lxapp(appid, options).unwrap();
    let session = app.session_id();
    app.on_lxapp_opened(PAGE.into(), session);
    let _ = lxapp::notify_page_host_visibility(appid, PAGE, true);
}

async fn heard(appid: &str) -> Vec<String> {
    let heard = app(appid).eval_logic("heard.splice(0)".into()).await;
    serde_json::from_value(heard.unwrap()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn every_lxapp_on_the_screen_leaves_and_returns_with_it() {
    let store = lingxia::test_store!().home(HOME);
    let packages = tempfile::tempdir().unwrap();
    for appid in [HOME, SHOP, SHEET] {
        let dir = packages.path().join(appid);
        std::fs::create_dir_all(&dir).unwrap();
        let logic = r#"
            globalThis.heard = [];
            __registerApp({
                onShow({ reason }) { heard.push(`show ${reason}`); },
                onHide({ reason }) { heard.push(`hide ${reason}`); },
            });
            __registerPage("pages/home/index", { data: {} });"#;
        std::fs::write(dir.join("logic.js"), logic).unwrap();
        let manifest = json!({
            "minRuntime": env!("CARGO_PKG_VERSION"),
            "appId": appid, "version": "1.0.0", "logic": true,
            "pages": [{ "name": "home", "path": PAGE }],
        });
        std::fs::write(dir.join("lxapp.json"), manifest.to_string()).unwrap();
        store.stage(&dir).unwrap();
    }
    let none: [&str; 0] = [];

    let home = lxapp::open_lxapp(HOME, LxAppStartupOptions::new("")).unwrap();
    home.clone().on_lxapp_opened(PAGE.into(), home.session_id());
    let first = home.current_page().unwrap();
    assert!(store.platform().calls_to("lift_launch_face").is_empty());
    #[cfg(all(feature = "webview", not(windows)))]
    {
        use lingxia_webview::{
            LoadError, LoadErrorKind, NavigationEvent, NavigationId, WebViewDelegate,
        };
        let id = NavigationId::from_raw(1);
        first.on_navigation_event(NavigationEvent::Started {
            id,
            requested_url: PAGE.into(),
        });
        first.on_navigation_event(NavigationEvent::Failed {
            id,
            error: LoadError {
                failing_url: Some(PAGE.into()),
                kind: LoadErrorKind::Network,
                description: "offline".into(),
            },
        });
    }
    #[cfg(any(not(feature = "webview"), windows))]
    lxapp::home_failed_to_render(&first);
    assert_eq!(store.platform().calls_to("lift_launch_face").len(), 1);
    let _ = lxapp::notify_page_host_visibility(HOME, PAGE, true);
    opens(SHOP, LxAppStartupOptions::new(""));
    let sheet = LxAppStartupOptions::new("").set_open_mode(LxAppOpenMode::Sheet);
    opens(SHEET, sheet);
    assert_eq!(heard(HOME).await, ["show open", "hide switchAway"]);
    for appid in [SHOP, SHEET] {
        assert_eq!(heard(appid).await, ["show open"]);
    }

    // One host names the lxapp below the sheet, another the sheet.
    for named in [SHOP, SHEET] {
        for seen in [false, true] {
            lxapp::notify_host_seen(named, seen);
            let told = ["hide background", "show foreground"][usize::from(seen)];
            for appid in [SHOP, SHEET] {
                assert_eq!(heard(appid).await, [told], "{appid}, {named} named");
                assert_eq!(store.page_shown(appid), Some(seen), "{appid}");
            }
            assert_eq!(heard(HOME).await, none);
        }
    }

    // A tap brings the app back with home in front: the one it left behind stays hidden.
    lxapp::notify_host_seen(SHOP, false);
    opens(HOME, LxAppStartupOptions::new(""));
    lxapp::notify_host_seen(HOME, true);
    assert_eq!(heard(HOME).await, ["show switchBack"]);
    assert_eq!(heard(SHOP).await, ["hide background"]);
}
