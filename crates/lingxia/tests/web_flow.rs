//! A web flow follows its page across desktop app closes and reopens.

use lingxia::web_flow::{WebFlowEnd, WebFlowRequest, embed};
use lxapp::web_flow::TestWebFlow;
use lxapp::{LxAppDelegate, LxAppUiEventType};
use serde_json::json;
use std::sync::{Arc, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

const HOME: &str = "com.example.window-home";
/// Its pages are GPU Views, which can show a web flow.
const VIEW: &str = "com.example.window-view";
const PAGE: &str = "pages/home/index";
const VIEW_PAGE: &str = "pages/home/index.js";
const SECOND_PAGE: &str = "pages/second/index.js";
const DONE: &str = "example-app://signed-in?code=c&state=s";

fn __lingxia_install_routes() {}

/// Keeps a GPU View page in the making, which is a page like any other to native code.
struct NoView;

impl lxapp::GpuPageViewFactory for NoView {
    fn create(&self, _page: lxapp::PageInstance) -> lxapp::GpuViewCreation {
        Box::pin(std::future::pending())
    }
}

fn store() -> &'static lingxia::testing::TestStore {
    static STORE: OnceLock<lingxia::testing::TestStore> = OnceLock::new();
    STORE.get_or_init(|| {
        let store = lingxia::testing::TestStore::__desktop(__lingxia_install_routes).home(HOME);
        lxapp::register_gpu_page_view_factory(Arc::new(NoView)).unwrap();
        let packages = tempfile::tempdir().unwrap();
        for (appid, renderer, pages) in [
            (HOME, "webview", &[PAGE][..]),
            (VIEW, "gpu", &[VIEW_PAGE, SECOND_PAGE]),
        ] {
            let dir = packages.path().join(appid);
            for view in [VIEW_PAGE, SECOND_PAGE] {
                let view = dir.join(view);
                std::fs::create_dir_all(view.parent().unwrap()).unwrap();
                std::fs::write(view, "export {};").unwrap();
            }
            let logic = r#"
                __registerApp({});
                __registerPage("pages/home/index", { data: {} });"#;
            std::fs::write(dir.join("logic.js"), logic).unwrap();
            let pages: Vec<_> = pages
                .iter()
                .map(|path| json!({ "name": path.split('/').nth(1), "path": path }))
                .collect();
            let manifest = json!({
                "minRuntime": env!("CARGO_PKG_VERSION"),
                "appId": appid,
                "version": "1.0.0",
                "logic": true,
                "renderer": renderer,
                "pages": pages,
            });
            std::fs::write(dir.join("lxapp.json"), manifest.to_string()).unwrap();
            store.stage(dir).unwrap();
        }
        store
    })
}

fn app(appid: &str) -> Arc<lingxia::LxApp> {
    lxapp::try_get(appid).unwrap_or_else(|| panic!("{appid} is not live"))
}

fn opens(appid: &str) {
    let opened = lxapp::open_lxapp(appid, lxapp::LxAppStartupOptions::new("")).unwrap();
    opened.set_active_main();
    opened
        .clone()
        .on_lxapp_opened(String::new(), opened.session_id());
    let page = app(appid).current_page().unwrap().path();
    let _ = lxapp::notify_page_host_visibility(appid, &page, true);
}

/// The person closes `appid`'s row.
fn closes(appid: &str) {
    let closed = app(HOME).close_main_surface(appid, "user");
    assert_eq!(closed.removed(), [appid]);
    app(appid).on_lxapp_closed(app(appid).session_id());
}

/// The desktop window shared by these tests.
struct Window(#[allow(dead_code)] MutexGuard<'static, ()>);

impl Window {
    fn new() -> Self {
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        store();
        // The first main of a window is its root, which cannot be closed.
        opens(HOME);
        Self(one)
    }
}

fn closed(ended: Result<String, WebFlowEnd>) -> bool {
    matches!(ended, Err(WebFlowEnd::Closed))
}

/// A web flow `page` shows, and its end.
fn embedded(
    page: &lxapp::PageInstance,
) -> (
    TestWebFlow,
    tokio::task::JoinHandle<Result<String, WebFlowEnd>>,
) {
    let request = WebFlowRequest::new("https://login.example.com/", "example-app://signed-in");
    let flow = embed(&page.visit(), request).unwrap();
    let shown = TestWebFlow::show(page, flow.source()).unwrap();
    (shown, tokio::spawn(flow.wait()))
}

async fn ends(flow: tokio::task::JoinHandle<Result<String, WebFlowEnd>>) -> bool {
    let ended = tokio::time::timeout(Duration::from_secs(10), flow).await;
    closed(ended.expect("it goes on").unwrap())
}

/// The page at `path` once it is the current one.
async fn comes_up(app: &lingxia::LxApp, path: &str) -> lxapp::PageInstance {
    for _ in 0..200 {
        if let Some(page) = app.current_page().ok().filter(|page| page.path() == path) {
            return page;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{path} did not open");
}

/// A return after a close starts at the first page, as it was; nobody is sure to see the others.
#[tokio::test(flavor = "multi_thread")]
async fn a_close_ends_the_flow_of_a_pushed_page_and_not_of_the_first() {
    let _window = Window::new();
    for by_capsule in [false, true] {
        opens(VIEW);
        let view = app(VIEW);
        let first = view.current_page().unwrap();
        let (shown, waits) = embedded(&first);
        // A link to a page of an open lxapp pushes it.
        view.clone()
            .on_lxapp_opened(SECOND_PAGE.into(), view.session_id());
        let second = comes_up(&view, SECOND_PAGE).await;
        let (_second_shown, second_waits) = embedded(&second);
        assert!(!waits.is_finished());

        if by_capsule {
            view.on_lxapp_event(LxAppUiEventType::CapsuleClick, "close".into());
        }
        closes(VIEW);
        assert!(ends(second_waits).await, "by capsule: {by_capsule}");
        assert!(!waits.is_finished());

        opens(VIEW);
        let returned = view.current_page().unwrap();
        assert_eq!(returned.instance_id_string(), first.instance_id_string());
        assert!(!shown.goes_to("https://login.example.com/next"));
        assert!(shown.goes_to(DONE));
        assert_eq!(waits.await.unwrap().unwrap(), DONE);
        closes(VIEW);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_flow_of_the_first_page_ends_with_its_closed_lxapp() {
    let _window = Window::new();
    opens(VIEW);
    let (_shown, waits) = embedded(&app(VIEW).current_page().unwrap());
    closes(VIEW);
    std::mem::drop(lxapp::terminate_lxapp(VIEW).unwrap());
    assert!(ends(waits).await);
}
