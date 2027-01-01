//! Pages of a plugin over every lxapp, and what becomes of them when the home lxapp's Logic
//! restarts under them: a page lives as long as whoever opened it still waits for it.

use lingxia::plugin_page::{
    self, PluginPage, PluginPagePlacement, PluginPageRequest, PluginPageResult,
};
use lingxia::web_flow::{WebFlow, WebFlowEnd, WebFlowRequest, embed};
use lxapp::web_flow::TestWebFlow;
use lxapp::{LeaveReason, LxAppDelegate, LxAppUiEventResult, LxAppUiEventType};
use serde_json::{Value, json};
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

mod plugin_views;
use plugin_views::{
    BROKEN, HELD, Views, calls, calls_with, opens_channel, plugin, until, view, write,
};

const HOME: &str = "com.example.restart-home";
const ACCOUNT: &str = "com.example.account";
/// Declared by home, and not on the device when home opens.
const LATE: &str = "com.example.late";

/// As a host does at start.
fn __lingxia_install_routes() {
    lxapp::host::register_builtin_routes();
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
            #[cfg(feature = "devtool")]
            lxapp::plugin_page::register_plugin(
                ACCOUNT,
                "^2.0.0",
                &[lingxia_update::public_key_base64url(&[7; 32])],
            )
            .unwrap();
            lxapp::register_gpu_page_view_factory(Arc::new(Views)).unwrap();
            store
        });
        let root = sources();
        let manifest = json!({
            "minRuntime": env!("CARGO_PKG_VERSION"),
            "appId": HOME, "version": "1.0.0", "logic": true, "renderer": "gpu",
            "pages": [{ "name": "home", "path": "pages/home/index.js" }],
            "plugins": {
                "account": { "lxPluginId": ACCOUNT, "version": "^1.0.0" },
                "late": { "lxPluginId": LATE, "version": "^1.0.0" },
            },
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
        write(
            &root.join("late"),
            &[
                ("lxplugin.json", &plugin(LATE)),
                ("pages/signin/index.js", "export {};"),
                (
                    "logic.js",
                    r#"__registerPage("lxplugin/com.example.late/pages/signin/index.js", { data: {} });"#,
                ),
            ],
        );
        write(
            &root.join("account"),
            &[
                ("lxplugin.json", &plugin(ACCOUNT)),
                ("pages/signin/index.js", "export {};"),
                (
                    "logic.js",
                    r#"
                    globalThis.heard = [];
                    const hear = what => { globalThis.heard.push(what); };
                    __registerPage("lxplugin/com.example.account/pages/signin/index.js", {
                        data: {},
                        onLoad(params) { hear(`load ${JSON.stringify(params)}`); },
                        onShow() { hear("show"); },
                        onHide() { hear("hide"); },
                        onReady() { hear("ready"); },
                        actions: {
                            greet() { return "hello"; },
                            finish() { lx.plugin.close({ signedIn: true }); },
                            finishBroken() { lx.plugin.close("\ud800"); },
                            talk(_, channel) {
                                hear("talks");
                                channel.closed.then(({ error }) => {
                                    hear(`closed ${error?.code}`);
                                });
                            },
                        },
                    });
                    registerPlugin({
                        confirm() {
                            const to = { page: "signin", params: { id: 8 } };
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

async fn opens(request: PluginPageRequest) -> lingxia::Result<PluginPage> {
    opens_as(PluginPagePlacement::Cover, request).await
}

async fn opens_as(
    placement: PluginPagePlacement,
    request: PluginPageRequest,
) -> lingxia::Result<PluginPage> {
    let opening = plugin_page::open(request, placement);
    let opened = tokio::time::timeout(Duration::from_secs(10), opening).await;
    opened.expect("it opens or fails")
}

/// Native code opens the sign-in page and the host shows it.
async fn opens_sign_in() -> PluginPage {
    let request = PluginPageRequest::new(ACCOUNT);
    let request = request.params(&json!({ "attempt": 2 })).unwrap();
    let page = opens(request).await.unwrap();
    let visible = lxapp::PageInstanceEvent::Visible;
    lxapp::notify_page_instance_by_id(page.page_instance_id(), visible).unwrap();
    page
}

/// The person dismisses the page, once it shows.
async fn dismisses(app: &lingxia::LxApp) {
    let shows = async || Some(app.runtime_surface_info().first()?.id.clone());
    let surface = until("a page shows", shows).await;
    app.close_surface(&surface, "user").unwrap();
}

async fn ends(page: &mut PluginPage) -> PluginPageResult {
    let ended = tokio::time::timeout(Duration::from_secs(10), page.wait()).await;
    ended.expect("it goes on")
}

/// The sign-in page hears that it opened, once: its hooks come in this order, and its params have
/// the types they were given.
async fn hears_its_open(app: &lingxia::LxApp) {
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
    let hooks = json!([r#"load {"attempt":2}"#, "show", "ready"]);
    assert_eq!(heard().await.unwrap(), hooks);
}

fn asks() -> WebFlowRequest {
    WebFlowRequest::new("https://login.example.com/", "example-app://signed-in")
}

async fn closed(flow: WebFlow) {
    let ended = tokio::time::timeout(Duration::from_secs(10), flow.wait()).await;
    assert_eq!(ended.expect("it goes on"), Err(WebFlowEnd::Closed));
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
async fn a_cover_hears_each_departure_and_return_once() {
    let app = home().await;
    let _sign_in = opens_sign_in().await;
    hears_its_open(&app).await;
    app.eval_logic("globalThis.heard = []".into())
        .await
        .unwrap();
    for desktop in [false, true] {
        for seen in [false, true] {
            for _ in 0..2 {
                if desktop {
                    app.host_window_seen(seen);
                } else {
                    lxapp::notify_host_seen(HOME, seen);
                }
            }
            let hooks = until("the cover hears the host", async || {
                let hooks = app
                    .eval_logic("globalThis.heard.splice(0)".into())
                    .await
                    .ok()?;
                (!hooks.as_array()?.is_empty()).then_some(hooks)
            })
            .await;
            let expected = if seen { "show" } else { "hide" };
            assert_eq!(hooks, json!([expected]));
        }
    }
}

/// A View that is gone closes nothing any more: Logic still hears, once, that its channel ended.
#[tokio::test(flavor = "multi_thread")]
async fn a_channel_ends_with_the_view_that_opened_it() {
    let app = home().await;
    let mut sign_in = opens_sign_in().await;
    let id = sign_in.page_instance_id().to_string();
    hears_its_open(&app).await;
    let heard = async || app.eval_logic("globalThis.heard".into()).await.unwrap();
    for closes_page in [false, true] {
        app.eval_logic("globalThis.heard = []".into())
            .await
            .unwrap();
        opens_channel(&id, "talk").await;
        until("the page has the channel", async || {
            (heard().await == json!(["talks"])).then_some(())
        })
        .await;
        if closes_page {
            dismisses(&app).await;
        } else {
            let view = view(&id).unwrap();
            let endpoint = view.clone() as Arc<dyn lxapp::GpuPageView>;
            view.page.reload_gpu_view(&endpoint).unwrap();
        }
        until("the channel ends", async || {
            let heard = heard().await;
            heard
                .as_array()?
                .iter()
                .any(|it| it.as_str().is_some_and(|it| it.starts_with("closed")))
                .then_some(())
        })
        .await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        let mut heard = heard().await;
        let heard = heard.as_array_mut().unwrap();
        heard.retain(|it| it.as_str().unwrap().starts_with("closed"));
        assert_eq!(*heard, [json!("closed E_ABORT")]);
    }
    ends(&mut sign_in).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_native_code_opened_goes_on_with_the_new_logic() {
    let app = home().await;
    let mut sign_in = opens_sign_in().await;
    assert_eq!(
        lxapp::plugin_page::owner_app_id(ACCOUNT).as_deref(),
        Some(HOME)
    );
    assert!(Arc::ptr_eq(sign_in.host(), &app));
    assert!(lxapp::try_get("com.example.unused").is_none());
    let id = sign_in.page_instance_id().to_string();
    hears_its_open(&app).await;
    let visit = sign_in.page();
    let instance = lxapp::find_page_by_instance_id(&id).unwrap();
    let shown = embed(&visit, asks()).unwrap();
    let _webview = TestWebFlow::show(&instance, shown.source()).unwrap();
    let unshown = embed(&visit, asks()).unwrap();

    app.cold_restart_and_wait().await.unwrap();
    closed(shown).await;
    closed(unshown).await;
    hears_its_open(&app).await;
    assert_eq!(calls(&id, "greet").await, Ok(json!("hello")));

    let again = embed(&visit, asks()).unwrap();
    assert!(TestWebFlow::show(&instance, again.source()).is_ok());

    calls(&id, "finish").await.unwrap();
    let signed_in = PluginPageResult::Ok(json!({ "signedIn": true }));
    assert_eq!(ends(&mut sign_in).await, signed_in);
    assert!(app.runtime_surface_info().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn restarting_with_two_flows_leaves_the_native_caller_its_result() {
    let app = home().await;
    let mut sign_in = opens_sign_in().await;
    app.eval_logic("void requirePlugin('account').then(account => account.confirm())".into())
        .await
        .unwrap();
    let confirm = until("the second flow opens", async || float(&app)).await;
    assert_eq!(calls(&confirm, "greet").await, Ok(json!("hello")));

    app.cold_restart_and_wait().await.unwrap();
    assert!(lxapp::find_page_by_instance_id(&confirm).is_none());
    calls(sign_in.page_instance_id(), "finish").await.unwrap();
    assert_eq!(
        ends(&mut sign_in).await,
        PluginPageResult::Ok(json!({"signedIn": true}))
    );
}

/// It hears of the restart by its flow, closes the page and opens it anew at once.
#[tokio::test(flavor = "multi_thread")]
async fn an_opener_that_starts_over_at_once_is_served_by_the_new_logic() {
    let app = home().await;
    let sign_in = opens_sign_in().await;
    let first = sign_in.page_instance_id().to_string();
    let flow = embed(&sign_in.page(), asks()).unwrap();
    let again = tokio::spawn(async move {
        closed(flow).await;
        drop(sign_in);
        opens_sign_in().await
    });
    app.cold_restart_and_wait().await.unwrap();
    let sign_in = again.await.unwrap();
    assert_ne!(sign_in.page_instance_id(), first);
    hears_its_open(&app).await;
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

/// An error says that the page never opened, a cancel that it was open.
#[tokio::test(flavor = "multi_thread")]
async fn what_never_opened_is_an_error_and_no_cancel() {
    let app = home().await;
    let code = async |request| opens(request).await.err().unwrap().code().to_string();
    let sign_in = || PluginPageRequest::new(ACCOUNT);
    let unknown = PluginPageRequest::new("com.example.unknown");
    assert_eq!(code(unknown).await, "E_NOT_FOUND");
    assert_eq!(code(sign_in().page("missing")).await, "E_NOT_FOUND");
    let refused = sign_in().params(&"text").unwrap_err();
    assert_eq!(refused.code(), "E_INVALID_ARG");

    BROKEN.store(true, Ordering::SeqCst);
    let broken = code(sign_in()).await;
    BROKEN.store(false, Ordering::SeqCst);
    assert_eq!(broken, "E_INTERNAL");

    HELD.store(true, Ordering::SeqCst);
    let opening = tokio::spawn(opens(sign_in()));
    dismisses(&app).await;
    HELD.store(false, Ordering::SeqCst);
    let closed = opening.await.unwrap().err().unwrap();
    assert_eq!(closed.code(), "E_ABORT", "dismissed on its way");

    let mut page = opens(sign_in().page("signin")).await.unwrap();
    assert_eq!(code(sign_in()).await, "E_INVALID_STATE", "it is open");

    let id = page.page_instance_id().to_string();
    assert!(calls(&id, "finishBroken").await.is_err());
    assert_eq!(app.runtime_surface_info().len(), 1, "it has not ended");

    dismisses(&app).await;
    assert_eq!(ends(&mut page).await, PluginPageResult::Canceled);
    assert!(app.runtime_surface_info().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_that_is_not_there_yet_is_installed_first() {
    let app = home().await;
    lxapp::register_dev_plugin_source(HOME, LATE, sources().join("late"));
    let page = opens(PluginPageRequest::new(LATE)).await.unwrap();
    assert_eq!(app.runtime_surface_info().len(), 1);
    drop(page);
}

/// Whether it is given up before its page is on screen or after, and by whom: nothing stays, and
/// the next one opens.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_that_is_given_up_leaves_nothing_on_screen() {
    let app = home().await;
    let gives_up: [(&str, fn() -> bool); 3] = [
        ("dropped", || true),
        ("closed", || lxapp::plugin_page::close(ACCOUNT)),
        ("all closed", || lxapp::plugin_page::close_all() == 1),
    ];
    for (how, give_up) in gives_up {
        for on_screen in [false, true] {
            let case = format!("{how}, on screen: {on_screen}");
            HELD.store(on_screen, Ordering::SeqCst);
            let busy = {
                let app = Arc::clone(&app);
                let millis = if on_screen { 0 } else { 800 };
                let busy =
                    format!("((end) => {{ while (Date.now() < end); }})(Date.now() + {millis}), 0");
                tokio::spawn(async move { app.eval_logic(busy).await })
            };
            tokio::time::sleep(Duration::from_millis(100)).await;
            let opening = tokio::spawn(opens(PluginPageRequest::new(ACCOUNT)));
            if on_screen {
                let shows = async || app.runtime_surface_info().first().map(|_| ());
                until("the page shows", shows).await;
            } else {
                tokio::time::sleep(Duration::from_millis(200)).await;
                assert!(app.runtime_surface_info().is_empty(), "{case}");
            }

            assert!(give_up(), "{case}");
            if how == "dropped" {
                opening.abort();
            }
            HELD.store(false, Ordering::SeqCst);
            if how == "dropped" {
                assert!(opening.await.err().unwrap().is_cancelled(), "{case}");
            } else {
                let error = opening.await.unwrap().err();
                assert_eq!(error.expect(&case).code(), "E_ABORT", "{case}");
            }
            busy.await.unwrap().unwrap();
            // What Logic had queued for the page has run.
            app.eval_logic("0".into()).await.unwrap();
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert!(app.runtime_surface_info().is_empty(), "{case}");

            drop(opens(PluginPageRequest::new(ACCOUNT)).await.expect(&case));
            assert!(app.runtime_surface_info().is_empty(), "{case}");
        }
    }
}

/// Back, or an iPhone's edge swipe, in the page's float.
fn back(app: &Arc<lingxia::LxApp>) -> LxAppUiEventResult {
    let float = app.runtime_surface_info().first().unwrap().id.clone();
    app.on_lxapp_event_result(LxAppUiEventType::BackPress, float)
}

#[tokio::test(flavor = "multi_thread")]
async fn back_asks_the_page_first_and_never_dismisses_a_cover() {
    let app = home().await;
    let cover = PluginPagePlacement::Cover;
    let sheet = PluginPagePlacement::Sheet { height_ratio: 0.8 };
    let drawer = PluginPagePlacement::Drawer { width: 320.0 };
    for placement in [cover, sheet, drawer] {
        let stays = placement == cover;
        let open = || opens_as(placement, PluginPageRequest::new(ACCOUNT));
        let guard = async |page: &PluginPage, guard: Value| {
            let route = "host.navigation.setLeaveGuard";
            let held = calls_with(page.page_instance_id(), route, Some(guard)).await;
            held.unwrap();
        };
        let asked = |page: &PluginPage| {
            let view = view(page.page_instance_id()).unwrap();
            std::mem::take(&mut *view.asked.lock().unwrap())
        };

        // `useBackHandler`: the page steps back in its document.
        let mut page = open().await.unwrap();
        guard(&page, json!({ "enabled": true, "back": true })).await;
        assert_eq!(back(&app), LxAppUiEventResult::Handled, "{placement:?}");
        assert_eq!(asked(&page), [(LeaveReason::Back, stays)], "{placement:?}");
        assert_eq!(app.runtime_surface_info().len(), 1, "{placement:?}");

        // `useConfirmLeave` alone, which has nothing to say where nothing leaves.
        guard(&page, json!({ "enabled": true })).await;
        let result = back(&app);
        if stays {
            assert_eq!(result, LxAppUiEventResult::BackgroundHost);
            assert_eq!(asked(&page), []);
        } else {
            assert_eq!(result, LxAppUiEventResult::Handled, "{placement:?}");
            assert_eq!(asked(&page), [(LeaveReason::Back, false)], "{placement:?}");
        }
        assert_eq!(app.runtime_surface_info().len(), 1, "{placement:?}");
        let leave = json!({ "reason": "back" });
        let route = "host.navigation.leave";
        let id = page.page_instance_id().to_string();
        let leaves = calls_with(&id, route, Some(leave));
        if stays {
            leaves.await.unwrap();
            assert_eq!(app.runtime_surface_info().len(), 1, "it is still there");
        } else {
            // Its page may be gone before the call is answered.
            tokio::select! {
                ended = ends(&mut page) => assert_eq!(ended, PluginPageResult::Canceled),
                _ = async { leaves.await.ok(); std::future::pending::<()>().await } => {}
            }
            assert!(app.runtime_surface_info().is_empty(), "{placement:?}");
        }
        drop(page);

        // A page that asks for nothing.
        let mut page = open().await.unwrap();
        if stays {
            assert_eq!(back(&app), LxAppUiEventResult::BackgroundHost);
            assert_eq!(app.runtime_surface_info().len(), 1, "it is still there");
        } else {
            assert_eq!(back(&app), LxAppUiEventResult::Handled, "{placement:?}");
            assert_eq!(ends(&mut page).await, PluginPageResult::Canceled);
            assert!(app.runtime_surface_info().is_empty(), "{placement:?}");
        }
    }
}
