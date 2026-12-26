//! Pages of a plugin over every lxapp, and what becomes of them when the home lxapp's Logic
//! restarts under them: a page lives as long as whoever opened it still waits for it.

use lingxia::web_document::{WebDocument, WebDocumentEnd, WebDocumentRequest, grant};
use lxapp::web_document::TestDocument;
use lxapp::{
    GpuPageView, GpuStateWrite, GpuViewEvent, GpuViewGeneration, GpuViewMessage, LxAppDelegate,
    NativePagePresentation, NativePluginPage, NativePluginPageRequest, PageInstance,
    PluginFlowResolution,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

const HOME: &str = "com.example.restart-home";
const ACCOUNT: &str = "com.example.account";

fn __lingxia_install_routes() {}

/// A View that connects and draws at once, as a page's does once its module ran.
struct View {
    page: PageInstance,
    this: Weak<View>,
    connection: Mutex<Option<GpuViewGeneration>>,
    replies: Mutex<HashMap<String, Result<Value, String>>>,
}

static VIEWS: Mutex<Vec<Weak<View>>> = Mutex::new(Vec::new());
/// Views stay in the making, so that whoever opens a page goes on waiting for it.
static HELD: AtomicBool = AtomicBool::new(false);

struct Views;

impl lxapp::GpuPageViewFactory for Views {
    fn create(&self, page: PageInstance) -> lxapp::GpuViewCreation {
        let view = Arc::new_cyclic(|this| View {
            page,
            this: this.clone(),
            connection: Mutex::default(),
            replies: Mutex::default(),
        });
        VIEWS.lock().unwrap().push(Arc::downgrade(&view));
        Box::pin(async move {
            while HELD.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Ok(view as Arc<dyn GpuPageView>)
        })
    }
}

impl GpuPageView for View {
    fn deliver(&self, _: GpuViewGeneration, message: GpuViewMessage) -> lingxia::Result<()> {
        if let GpuViewMessage::Reply { id, outcome } = message {
            let outcome = outcome.map_err(|error| error.code);
            self.replies.lock().unwrap().insert(id, outcome);
        }
        Ok(())
    }
    fn write_state(&self, _: GpuViewGeneration, _: GpuStateWrite) -> lingxia::Result<()> {
        Ok(())
    }
    fn connect(&self, generation: GpuViewGeneration) -> lingxia::Result<()> {
        let view = self.this.upgrade().unwrap();
        std::thread::spawn(move || {
            let endpoint = view.clone() as Arc<dyn GpuPageView>;
            let connected = GpuViewEvent::Connected;
            // Refused when the page closed meanwhile.
            if view
                .page
                .gpu_view_event(&endpoint, generation, connected)
                .is_ok()
            {
                *view.connection.lock().unwrap() = Some(generation);
                view.page.gpu_frame_presented(&endpoint);
            }
        });
        Ok(())
    }
    fn request_leave(&self, _: lxapp::LeaveReason, _: bool) -> lingxia::Result<()> {
        Ok(())
    }
    fn update_environment(&self, _: lxapp::PageViewEnvironment) -> lingxia::Result<()> {
        Ok(())
    }
    fn reload(&self) -> lingxia::Result<()> {
        *self.connection.lock().unwrap() = None;
        Ok(())
    }
    fn park(&self) -> lingxia::Result<()> {
        Ok(())
    }
    fn retain_surface(&self, _: bool) -> lingxia::Result<()> {
        Ok(())
    }
    fn dispose(&self) {}
}

/// The View calls `action` of page `id`; what it answers.
async fn calls(id: &str, action: &str) -> Result<Value, String> {
    let view = || {
        let views = VIEWS.lock().unwrap();
        let view = views.iter().filter_map(Weak::upgrade);
        view.into_iter()
            .find(|view| view.page.instance_id_string() == id)
    };
    let (view, generation) = until("the page connects", async || {
        let view = view()?;
        let generation = (*view.connection.lock().unwrap())?;
        Some((view, generation))
    })
    .await;
    static CALLS: AtomicU64 = AtomicU64::new(0);
    let call = format!("{action}-{}", CALLS.fetch_add(1, Ordering::Relaxed));
    let event = GpuViewEvent::Call {
        id: call.clone(),
        method: action.into(),
        params: None,
        sent_us: 0,
    };
    let endpoint = view.clone() as Arc<dyn GpuPageView>;
    view.page
        .gpu_view_event(&endpoint, generation, event)
        .unwrap();
    until("the action answers", async || {
        view.replies.lock().unwrap().remove(&call)
    })
    .await
}

#[track_caller]
fn until<T>(what: &str, mut is: impl AsyncFnMut() -> Option<T>) -> impl Future<Output = T> {
    let line = std::panic::Location::caller().line();
    async move {
        for _ in 0..300 {
            if let Some(value) = is().await {
                return value;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("never: {what}, asked in line {line}");
    }
}

fn write(dir: &std::path::Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let file = dir.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
}

fn sources() -> &'static std::path::Path {
    static SOURCES: OnceLock<tempfile::TempDir> = OnceLock::new();
    SOURCES.get_or_init(|| tempfile::tempdir().unwrap()).path()
}

/// Home is open with its page on screen. One test at a time has it.
async fn home() -> tokio::sync::MutexGuard<'static, Arc<lingxia::LxApp>> {
    static STORE: OnceLock<lingxia::testing::TestStore> = OnceLock::new();
    static OPEN: tokio::sync::OnceCell<tokio::sync::Mutex<Arc<lingxia::LxApp>>> =
        tokio::sync::OnceCell::const_new();
    let open = OPEN.get_or_init(async || {
        let store = STORE.get_or_init(|| {
            let store = lingxia::testing::TestStore::__desktop(__lingxia_install_routes).home(HOME);
            lxapp::register_gpu_page_view_factory(Arc::new(Views)).unwrap();
            store
        });
        let root = sources();
        let manifest = json!({
            "appId": HOME, "version": "1.0.0", "logic": true, "renderer": "gpu",
            "pages": [{ "name": "home", "path": "pages/home/index.js" }],
            "plugins": { "account": { "lxPluginId": ACCOUNT, "version": "^1.0.0" } },
        });
        write(
            &root.join("home"),
            &[
                ("lxapp.json", &manifest.to_string()),
                ("pages/home/index.js", "export {};"),
                (
                    "logic.js",
                    r#"__registerApp({}); __registerPage("pages/home/index.js", { data: {} });"#,
                ),
            ],
        );
        let manifest = json!({
            "lxPluginId": ACCOUNT, "version": "1.0.0", "logic": true, "renderer": "gpu",
            "pages": [{ "name": "signin", "path": "pages/signin/index.js" }],
        });
        write(
            &root.join("account"),
            &[
                ("lxplugin.json", &manifest.to_string()),
                ("pages/signin/index.js", "export {};"),
                (
                    "logic.js",
                    r#"
                    globalThis.heard = [];
                    const hear = what => { globalThis.heard.push(what); };
                    __registerPage("lxplugin/com.example.account/pages/signin/index.js", {
                        data: {},
                        onLoad(params) { hear(`load ${params.id}`); },
                        onShow() { hear("show"); },
                        onReady() { hear("ready"); },
                        actions: {
                            greet() { return "hello"; },
                            finish() { lx.plugin.close({ signedIn: true }); },
                        },
                    });
                    registerPlugin({
                        confirm() {
                            const to = { page: "signin", params: { id: "8" } };
                            lx.plugin.open(to, { placement: "float" })
                                .catch(error => { globalThis.refused = String(error); });
                        },
                    });"#,
                ),
            ],
        );
        lxapp::register_dev_plugin_source(HOME, ACCOUNT, root.join("account"));
        store.stage(root.join("home")).unwrap();
        let app = lxapp::open_lxapp(HOME, lxapp::LxAppStartupOptions::new("")).unwrap();
        app.set_active_main();
        app.clone().on_lxapp_opened(String::new(), app.session_id());
        let page = app.current_page().unwrap().path();
        let _ = lxapp::notify_page_host_visibility(HOME, &page, true);
        tokio::sync::Mutex::new(app)
    });
    let app = open.await.lock().await;
    let nothing_yet = "globalThis.heard = []";
    app.eval_logic(nothing_yet.into()).await.unwrap();
    app
}

/// Native code opens the sign-in page and the host shows it.
async fn opens_sign_in() -> NativePluginPage {
    let opening = lxapp::open_home_plugin_page(NativePluginPageRequest {
        plugin_id: ACCOUNT.into(),
        page: None,
        query: Some("id=7".into()),
        presentation: NativePagePresentation::Cover,
    });
    let opened = tokio::time::timeout(Duration::from_secs(10), opening).await;
    let page = opened.expect("it opens").unwrap();
    let visible = lxapp::PageInstanceEvent::Visible;
    lxapp::notify_page_instance_by_id(page.page_instance_id(), visible).unwrap();
    page
}

/// The sign-in page hears that it opened with `id`, once: its hooks come in this order.
async fn hears_its_open(app: &lingxia::LxApp, id: &str) {
    let heard = async || app.eval_logic("globalThis.heard ?? []".into()).await.ok();
    until("the page is ready", async || {
        heard()
            .await?
            .as_array()?
            .contains(&json!("ready"))
            .then_some(())
    })
    .await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let hooks = json!([format!("load {id}"), "show", "ready"]);
    assert_eq!(heard().await.unwrap(), hooks);
}

fn asks() -> WebDocumentRequest {
    WebDocumentRequest::new("https://login.example.com/", "example-app://signed-in")
}

async fn closed(document: WebDocument) {
    let ended = tokio::time::timeout(Duration::from_secs(10), document.wait()).await;
    assert_eq!(ended.expect("it goes on"), Err(WebDocumentEnd::Closed));
}

/// The page of the plugin's float, once there is one.
fn float(app: &lingxia::LxApp) -> Option<String> {
    let surfaces = app.runtime_surface_info().into_iter();
    let mut floats = surfaces.filter(|it| it.id.starts_with("plugin-flow:"));
    floats
        .next()
        .map(|float| float.content_page_instance_id.unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_native_code_opened_goes_on_with_the_new_logic() {
    let app = home().await;
    let mut sign_in = opens_sign_in().await;
    let id = sign_in.page_instance_id().to_string();
    hears_its_open(&app, "7").await;
    let handle = sign_in.page();
    let instance = lxapp::find_page_by_instance_id(&id).unwrap();
    let (source, shown) = grant(&handle, asks()).unwrap();
    let _webview = TestDocument::show(&instance, &source).unwrap();
    let (_, unshown) = grant(&handle, asks()).unwrap();

    app.cold_restart_and_wait().await.unwrap();
    closed(shown).await;
    closed(unshown).await;
    hears_its_open(&app, "7").await;
    assert_eq!(calls(&id, "greet").await, Ok(json!("hello")));

    let (source, _again) = grant(&handle, asks()).unwrap();
    assert!(TestDocument::show(&instance, &source).is_ok());

    calls(&id, "finish").await.unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(10), sign_in.wait()).await;
    let signed_in = PluginFlowResolution::Closed(r#"{"signedIn":true}"#.into());
    assert_eq!(ended.expect("it goes on"), signed_in);
    assert!(app.runtime_surface_info().is_empty());
}

/// It hears of the restart by its document, closes the page and opens it anew at once.
#[tokio::test(flavor = "multi_thread")]
async fn an_opener_that_starts_over_at_once_is_served_by_the_new_logic() {
    let app = home().await;
    let sign_in = opens_sign_in().await;
    let first = sign_in.page_instance_id().to_string();
    let (_, document) = grant(&sign_in.page(), asks()).unwrap();
    let again = tokio::spawn(async move {
        closed(document).await;
        drop(sign_in);
        opens_sign_in().await
    });
    app.cold_restart_and_wait().await.unwrap();
    let sign_in = again.await.unwrap();
    assert_ne!(sign_in.page_instance_id(), first);
    hears_its_open(&app, "7").await;
    let answer = calls(sign_in.page_instance_id(), "greet").await;
    assert_eq!(answer, Ok(json!("hello")));
    drop(sign_in);
    assert!(app.runtime_surface_info().is_empty());
}

/// Nobody waits for its result any more, and it does not stand in the way of the next one.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_logic_opened_closes_with_that_logic() {
    let app = home().await;
    let confirm = "void requirePlugin('account').then(account => account.confirm())";
    for on_its_way in [false, true] {
        HELD.store(on_its_way, Ordering::SeqCst);
        app.eval_logic(confirm.into()).await.unwrap();
        let first = until("the float opens", async || float(&app)).await;
        if !on_its_way {
            assert_eq!(calls(&first, "greet").await, Ok(json!("hello")));
        }

        app.cold_restart_and_wait().await.unwrap();
        assert_eq!(float(&app), None, "on its way: {on_its_way}");
        assert!(lxapp::find_page_by_instance_id(&first).is_none());
        HELD.store(false, Ordering::SeqCst);

        app.eval_logic(confirm.into()).await.unwrap();
        let next = until("the next one opens", async || {
            let refused = app.eval_logic("globalThis.refused ?? null".into()).await;
            assert_eq!(refused.unwrap(), Value::Null);
            float(&app)
        })
        .await;
        calls(&next, "finish").await.unwrap();
        until("it closes", async || float(&app).is_none().then_some(())).await;
    }
}
