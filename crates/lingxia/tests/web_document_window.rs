//! How long a web document lives on a desktop: the window of `web_document::open` shows, hides and
//! closes with the lxapp it was opened over, or with the page the host laid on the window; one
//! granted to a page ends when the page leaves the stack or the lxapp ends.

use lingxia::web_document::WebDocumentPlacement::Dialog;
use lingxia::web_document::{WebDocument, WebDocumentEnd, WebDocumentRequest, grant, open};
use lingxia_platform::fake::Call;
use lingxia_platform::traits::links::OpenUrlTarget;
use lxapp::web_document::TestDocument;
use lxapp::{LxAppDelegate, LxAppUiEventType};
use serde_json::json;
use std::sync::{Arc, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

const HOME: &str = "com.example.window-home";
const OTHER: &str = "com.example.window-other";
/// Its pages are GPU Views, which can show a document.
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
            (OTHER, "webview", &[PAGE]),
            (VIEW, "gpu", &[VIEW_PAGE, SECOND_PAGE]),
        ] {
            let dir = packages.path().join(appid);
            for view in [VIEW_PAGE, SECOND_PAGE] {
                let view = dir.join(view);
                std::fs::create_dir_all(view.parent().unwrap()).unwrap();
                std::fs::write(view, "export {};").unwrap();
            }
            let logic = r#"
                globalThis.heard = [];
                __registerApp({});
                __registerPage("pages/home/index", {
                    data: {},
                    onShow() { globalThis.heard.push("show"); },
                    onHide() { globalThis.heard.push("hide"); },
                });"#;
            std::fs::write(dir.join("logic.js"), logic).unwrap();
            let pages: Vec<_> = pages
                .iter()
                .map(|path| json!({ "name": path.split('/').nth(1), "path": path }))
                .collect();
            let manifest = json!({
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

/// The first page of `appid` hears `what` since the last call, and nothing more.
async fn page_hears(appid: &str, what: &[&str]) {
    let heard = async || {
        let heard = app(appid).eval_logic("globalThis.heard".into()).await;
        heard.unwrap()
    };
    for _ in 0..100 {
        if heard().await != json!([]) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(heard().await, json!(what), "{appid}");
    let cleared = app(appid).eval_logic("globalThis.heard = []".into()).await;
    cleared.unwrap();
}

/// The two lxapps in the one window, home in front.
struct Window(#[allow(dead_code)] MutexGuard<'static, ()>);

impl Window {
    fn new() -> Self {
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        store();
        // The first main of a window is its root, which cannot be closed.
        for appid in [HOME, OTHER, HOME] {
            opens(appid);
        }
        Self(one)
    }

    fn brings(&self, surface: &str) {
        assert!(app(HOME).set_active_main_surface(surface), "{surface}");
    }
}

struct SignIn {
    app: Arc<lingxia::LxApp>,
    id: String,
    ended: tokio::task::JoinHandle<Result<String, WebDocumentEnd>>,
}

impl SignIn {
    fn over(appid: &str) -> Self {
        let request =
            WebDocumentRequest::new("https://login.example.com/", "example-app://signed-in");
        let size = Dialog {
            width: 400.0,
            height: 500.0,
        };
        let app = app(appid);
        let open_before: Vec<_> = app
            .runtime_surface_info()
            .into_iter()
            .map(|it| it.id)
            .collect();
        let document: WebDocument = open(&app, request, size).unwrap();
        let mut opened = app.runtime_surface_info().into_iter().map(|it| it.id);
        let id = opened.find(|id| !open_before.contains(id)).unwrap();
        Self {
            app,
            id,
            ended: tokio::spawn(document.wait()),
        }
    }

    fn shows(&self) -> bool {
        let plan = self.app.surface_derived_layout().unwrap();
        plan.floats
            .iter()
            .find(|it| it.id == self.id)
            .unwrap()
            .visible
    }

    /// The site goes to `url`; whether it loads there.
    fn goes_to(&self, url: &str) -> bool {
        lxapp::url_surface_loads(&self.id, url, true, false)
    }

    async fn ends(self) -> Result<String, WebDocumentEnd> {
        let ended = tokio::time::timeout(Duration::from_secs(10), self.ended).await;
        let ended = ended.expect("it goes on").unwrap();
        assert!(!self.app.has_surface(&self.id), "its window is gone");
        ended
    }
}

fn closed(ended: Result<String, WebDocumentEnd>) -> bool {
    matches!(ended, Err(WebDocumentEnd::Closed))
}

#[tokio::test(flavor = "multi_thread")]
async fn it_leaves_with_its_lxapp_and_is_there_on_the_return() {
    let window = Window::new();
    let sign_in = SignIn::over(HOME);
    assert!(sign_in.shows());
    window.brings(OTHER);
    assert!(!sign_in.shows());
    assert!(sign_in.goes_to("https://login.example.com/password"));
    window.brings(HOME);
    assert!(sign_in.shows());

    window.brings(OTHER);
    assert!(
        !sign_in.goes_to(DONE),
        "the callback, while nobody sees the window"
    );
    assert_eq!(sign_in.ends().await.unwrap(), DONE);
    window.brings(HOME);
}

#[tokio::test(flavor = "multi_thread")]
async fn it_waits_behind_a_browser_tab_for_its_lxapp() {
    let window = Window::new();
    app(HOME)
        .add_browser_main("tab", "https://example.com/")
        .unwrap();
    let tab = lxapp::browser_main_surface_id("tab");
    window.brings(&tab);
    let sign_in = SignIn::over(OTHER);
    assert!(!sign_in.shows());
    let front = app(HOME).surface_switcher_snapshot().active_surface_id;
    assert_eq!(front, Some(tab), "the main is not switched for it");
    window.brings(HOME);
    assert!(!sign_in.shows());
    window.brings(OTHER);
    assert!(sign_in.shows());
    app(OTHER).close_surface(&sign_in.id, "user").unwrap();
    assert!(closed(sign_in.ends().await));
    app(HOME).remove_browser_main("tab");
}

#[tokio::test(flavor = "multi_thread")]
async fn over_a_cover_of_the_hosts_it_shows_and_closes_with_the_cover() {
    let window = Window::new();
    // `OTHER` has nothing to do with the cover, which shows a page of home.
    for appid in [HOME, OTHER] {
        window.brings(OTHER);
        let before = SignIn::over(HOME);
        let cover = store().cover(HOME, PAGE).unwrap();
        let sign_in = SignIn::over(appid);
        assert!(sign_in.shows(), "{appid}");
        assert!(
            !before.shows(),
            "opened before the cover, it stays with home"
        );
        let plan = app(HOME).surface_derived_layout().unwrap();
        assert_eq!(
            plan.floats.last().unwrap().id,
            sign_in.id,
            "above the cover"
        );
        window.brings(HOME);
        assert!(sign_in.shows(), "{appid}");

        app(HOME).close_surface(&cover, "user").unwrap();
        assert!(closed(sign_in.ends().await), "{appid}");
        assert!(before.shows() && !before.ended.is_finished());
        assert!(!before.goes_to(DONE));
        assert!(before.ends().await.is_ok());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn two_at_once_end_each_by_its_own_callback() {
    let _window = Window::new();
    let (first, second) = (SignIn::over(HOME), SignIn::over(HOME));
    assert!(!second.goes_to(DONE));
    assert_eq!(second.ends().await.unwrap(), DONE);
    assert!(!first.ended.is_finished());
    app(HOME).close_surface(&first.id, "user").unwrap();
    assert!(closed(first.ends().await));
}

/// A close is what a page need not show, so a window that never came is no close.
#[tokio::test(flavor = "multi_thread")]
async fn one_whose_view_never_came_says_so() {
    let _window = Window::new();
    // Android, Apple's systems and HarmonyOS say the first, Windows the second.
    for reason in ["failed", "unavailable"] {
        let sign_in = SignIn::over(HOME);
        assert!(app(HOME).forget_surface_with_reason(&sign_in.id, reason));
        let ended = sign_in.ends().await;
        assert_eq!(ended, Err(WebDocumentEnd::Unavailable), "{reason}");
    }
}

/// Windows reports a close to the lxapp in front, whoever opened the window.
#[tokio::test(flavor = "multi_thread")]
async fn over_a_cover_a_close_by_the_person_ends_it_whichever_lxapp_is_in_front() {
    let window = Window::new();
    window.brings(OTHER);
    let cover = store().cover(HOME, PAGE).unwrap();
    let sign_in = SignIn::over(HOME);
    assert!(sign_in.shows());
    assert!(app(OTHER).forget_surface_with_reason(&sign_in.id, "user"));
    assert!(closed(sign_in.ends().await));
    app(HOME).close_surface(&cover, "user").unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_closed_lxapp_ends_its_sign_in() {
    let window = Window::new();
    for by_capsule in [false, true] {
        opens(OTHER);
        window.brings(OTHER);
        // The page stays loaded over a close.
        if !by_capsule {
            store().load_page(OTHER).await.unwrap();
        }
        page_hears(OTHER, &["show"]).await;
        let sign_in = SignIn::over(OTHER);
        if by_capsule {
            app(OTHER).on_lxapp_event(LxAppUiEventType::CapsuleClick, "close".into());
        }
        closes(OTHER);
        assert!(closed(sign_in.ends().await), "by capsule: {by_capsule}");
        page_hears(OTHER, &["hide"]).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_opens_over_a_closed_lxapp() {
    let window = Window::new();
    window.brings(OTHER);
    closes(OTHER);
    let request = WebDocumentRequest::new("https://login.example.com/", "example-app://signed-in");
    let size = Dialog {
        width: 400.0,
        height: 500.0,
    };
    let refused = open(&app(OTHER), request, size).err().unwrap();
    assert_eq!(
        (refused.code(), refused.reason()),
        (lingxia_error::code::INVALID_STATE, Some("appClosed"))
    );
    // Its Logic runs on and hears the same of a page of its own.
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

/// A document `page` shows, and its end.
fn granted(
    page: &lxapp::PageInstance,
) -> (
    TestDocument,
    tokio::task::JoinHandle<Result<String, WebDocumentEnd>>,
) {
    let request = WebDocumentRequest::new("https://login.example.com/", "example-app://signed-in");
    let (source, document) = grant(&page.visit(), request).unwrap();
    let shown = TestDocument::show(page, &source).unwrap();
    (shown, tokio::spawn(document.wait()))
}

async fn ends(document: tokio::task::JoinHandle<Result<String, WebDocumentEnd>>) -> bool {
    let ended = tokio::time::timeout(Duration::from_secs(10), document).await;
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
async fn a_close_ends_the_document_of_a_pushed_page_and_not_of_the_first() {
    let _window = Window::new();
    for by_capsule in [false, true] {
        opens(VIEW);
        let view = app(VIEW);
        let first = view.current_page().unwrap();
        let (shown, waits) = granted(&first);
        // A link to a page of an open lxapp pushes it.
        view.clone()
            .on_lxapp_opened(SECOND_PAGE.into(), view.session_id());
        let second = comes_up(&view, SECOND_PAGE).await;
        let (_second_shown, second_waits) = granted(&second);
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
async fn a_document_of_the_first_page_ends_with_its_closed_lxapp() {
    let _window = Window::new();
    opens(VIEW);
    let (_shown, waits) = granted(&app(VIEW).current_page().unwrap());
    closes(VIEW);
    std::mem::drop(lxapp::terminate_lxapp(VIEW).unwrap());
    assert!(ends(waits).await);
}

/// The last act of the person in it was before it went out of sight.
#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_one_opens_no_other_app() {
    let window = Window::new();
    let sign_in = SignIn::over(HOME);
    let left = || store().platform().calls_to("open_url");
    window.brings(OTHER);
    assert!(!sign_in.goes_to("example-bank://confirm"));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(left().is_empty());
    window.brings(HOME);
    assert!(!sign_in.goes_to("example-bank://confirm"));
    tokio::time::sleep(Duration::from_millis(200)).await;
    let confirms = Call::OpenUrl {
        url: "example-bank://confirm".into(),
        target: OpenUrlTarget::External,
    };
    assert_eq!(left(), [confirms]);
    let next = "https://login.example.com/next";
    assert!(sign_in.goes_to(next), "the document stays");
    assert!(!sign_in.goes_to(DONE));
    assert!(sign_in.ends().await.is_ok());
}
