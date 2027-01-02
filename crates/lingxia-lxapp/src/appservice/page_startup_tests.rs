//! Drive production page creation and the production Logic message handler
//! against a native UI substitute with an adversarial, repeatable schedule.

use super::*;
use crate::PageNamedBy;
use crate::appservice::LxAppWorkers;
use crate::lxapp::{
    AppSessionClass, LxAppSessionStatus,
    config::{LxAppLogicEntry, LxAppPageEntry},
};
use crate::page::startup_test_host::{Registration, TestHost};
use crate::page::{NavigationType, PageInstance, PageWebViewAwait};
use rong::{JSEngine, RongJS};
use serde_json::{Value, json};
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicUsize;
use std::thread::JoinHandle;

const PATH: &str = "pages/home/index.html";
const OTHER: &str = "pages/other/index.html";
const PROBE: &str = "__startup_test_observation__";

struct Fixture {
    app: Arc<LxApp>,
    host: Arc<TestHost>,
    observations: mpsc::Receiver<(HashMap<String, Value>, Value)>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    creates: Arc<AtomicUsize>,
    services: mpsc::Receiver<(&'static str, String)>,
    _registration: Registration,
    _root: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        Self::with_script(format!(
            "__registerPage({PATH:?}, {{ data: {{ startupMarker: 'logic-state-ready' }} }}); \
             __registerPage({OTHER:?}, {{ data: {{}} }});"
        ))
    }

    /// A view-only app open on `PATH`.
    fn on_screen() -> Self {
        let f = Self::new();
        f.app.config().logic = Some(LxAppLogicEntry::Enabled(false));
        f.app.config().pages = [("home", PATH), ("other", OTHER)]
            .map(|(name, path)| LxAppPageEntry {
                name: name.into(),
                path: path.into(),
            })
            .into();
        f.app.set_status(crate::lxapp::LxAppSessionStatus::Opened);
        f.app.create_page_for_entry(PATH);
        f
    }

    fn with_script(script: String) -> Self {
        Self::start(script, false)
    }

    fn start(script: String, throws: bool) -> Self {
        Self::start_on(script, throws, lingxia_platform::Platform::phone())
    }

    fn start_on(script: String, throws: bool, host: lingxia_platform::Platform) -> Self {
        use lingxia_platform::traits::prelude::*;
        let root = tempfile::tempdir().unwrap();
        let platform = Arc::new(
            lingxia_platform::Platform::new(
                root.path().join("data").display().to_string(),
                root.path().join("cache").display().to_string(),
                "en-US".to_string(),
            )
            .unwrap()
            .with_capabilities(host.capabilities()),
        );
        let (workers, messages) = LxAppWorkers::manual_for_test(Duration::from_secs(3));
        let appid = format!("app.lingxia.page-startup.{}", uuid::Uuid::new_v4());
        crate::lxapp::register_synthetic_lxapp(&appid);
        let app = Arc::new(
            LxApp::new_with_session_class_for_test(
                appid.clone(),
                platform,
                workers,
                AppSessionClass::StandardApp,
            )
            .unwrap(),
        );
        app.bind_arc();
        app.config().logic = Some(LxAppLogicEntry::Enabled(true));
        app.launch_settled.send_replace(true);
        let (host, registration) = TestHost::install(&appid);
        let (observation_tx, observations) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::sync_channel(0);
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let worker_app = app.clone();
        let creates = Arc::new(AtomicUsize::new(0));
        let worker_creates = creates.clone();
        let (service_tx, services) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let local = tokio::task::LocalSet::new();
            local.block_on(&rt, async move {
                let runtime = RongJS::runtime();
                let ctx = runtime.context();
                register_app_ctx(&ctx, &worker_app);
                app::init(&ctx).unwrap();
                page::init(&ctx).unwrap();
                rong_modules::init(&ctx, RONG_MODULES).unwrap();
                let result = eval_logic(&ctx, Source::from_bytes(script).with_name("logic.js"));
                assert_eq!(result.is_err(), throws, "{result:?}");
                let mut current = Some(ctx.clone());
                ready_tx.send(()).unwrap();
                while !worker_stop.load(Ordering::SeqCst) {
                    let message = match messages.recv_timeout(Duration::from_millis(10)) {
                        Ok(message) => message,
                        Err(mpsc::RecvTimeoutError::Timeout) => continue,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    };
                    let observe = matches!(&message, ServiceMessage::TerminatePage {
                        page_instance_id: Some(id), ..
                    } if id == PROBE);
                    match &message {
                        // This worker already owns the fixture's evaluated context.
                        ServiceMessage::CreateAppSvc { .. } => continue,
                        ServiceMessage::CreatePage {
                            page_instance_id, ..
                        } => {
                            worker_creates.fetch_add(1, Ordering::SeqCst);
                            if let Some(id) = page_instance_id {
                                service_tx.send(("create", id.clone())).unwrap();
                            }
                        }
                        ServiceMessage::TerminatePage {
                            page_instance_id: Some(id),
                            ..
                        } if !observe => {
                            service_tx.send(("terminate", id.clone())).unwrap();
                        }
                        _ => {}
                    }
                    lxapp_service_handler(0, runtime.clone(), message, &mut current).await;
                    if observe {
                        let pages =
                            with_page_svc_map(&ctx, |map| Ok(map.borrow().clone())).unwrap();
                        let mut snapshots = HashMap::new();
                        for (id, svc) in pages {
                            let snapshot =
                                svc.get_state_snapshot(Some("page"), false).await.unwrap();
                            snapshots
                                .insert(id, serde_json::from_str(&snapshot.into_json()).unwrap());
                        }
                        let log_json: String = ctx
                            .eval(Source::from_bytes(
                                "JSON.stringify(globalThis.__testLog || [])",
                            ))
                            .unwrap();
                        let log: Value = serde_json::from_str(&log_json).unwrap();
                        observation_tx.send((snapshots, log)).unwrap();
                    }
                    tokio::task::yield_now().await;
                }
                shutdown_js_context(&ctx).await;
            });
        });
        ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        Self {
            app,
            host,
            observations,
            stop,
            worker: Some(worker),
            creates,
            services,
            _registration: registration,
            _root: root,
        }
    }

    fn with_hooks() -> Self {
        Self::with_app("")
    }

    /// `hooks` are further ones of the app.
    fn with_app(hooks: &str) -> Self {
        Self::with_app_on(hooks, lingxia_platform::Platform::phone())
    }

    fn with_app_on(hooks: &str, host: lingxia_platform::Platform) -> Self {
        let f = Self::start_on(
            format!(
                r#"
            globalThis.__testLog = [];
            __registerApp({{ onOpen() {{ __testLog.push(["open"]); }}, {hooks} }});
            for (const [path, name] of [[{PATH:?}, "home"], [{OTHER:?}, "other"]]) {{
                __registerPage(path, {{
                    data: {{}},
                    onLoad(params) {{ __testLog.push([name, "load", params?.id]); }},
                    onUnload() {{ __testLog.push([name, "unload"]); }},
                }});
            }}
        "#
            ),
            false,
            host,
        );
        f.app.config().pages = [("home", PATH), ("other", OTHER)]
            .map(|(name, path)| LxAppPageEntry {
                name: name.into(),
                path: path.into(),
            })
            .into();
        f
    }

    /// `OTHER` is a tab, `PATH` is none.
    fn with_tabs() -> Self {
        let f = Fixture::with_hooks();
        let tabs = crate::lxapp::config::LxAppConfig::from_value(json!({
            "version": "1.0.0",
            "pages": [{"name": "home", "path": PATH}, {"name": "other", "path": OTHER},
                      {"name": "third", "path": "pages/third/index.html"}],
            "tabBar": {"items": [{"page": "other"}, {"page": "third"}]}
        }))
        .unwrap();
        f.app.state.lock().unwrap().tabbar = tabs.tabBar.clone();
        *f.app.config() = tabs;
        f
    }

    fn load_home(&self) -> PageInstance {
        let home = self.app.get_or_create_page(PATH);
        self.app.push_to_page_stack(&home).unwrap();
        home.dispatch_lifecycle_event(PageLifecycleEvent::OnLoad);
        home.complete_test_document_load();
        assert_eq!(self.observe().1, json!([["home", "load", null]]));
        home
    }

    fn report_over_home(&self, url: &str, named_by: PageNamedBy) {
        let (tx, navigated) = mpsc::channel();
        self.app
            .platform
            .before("navigate", move || tx.send(()).unwrap());
        let path = self
            .app
            .clone()
            .opened_by_host(url.into(), self.app.session_id(), named_by);
        assert_eq!(path, PATH);
        assert_eq!(self.app.status(), LxAppSessionStatus::Opened);
        navigated
            .recv_timeout(Duration::from_secs(5))
            .expect("the request did not navigate");
        assert_eq!(stack_paths(&self.app), [PATH, OTHER]);
        let other = self.app.current_page().unwrap();
        other.complete_test_document_load();
        let mut expected = vec![json!(["home", "load", null])];
        if named_by == PageNamedBy::HostCode {
            expected.push(json!(["open"]));
        }
        expected.push(json!(["other", "load", "asked"]));
        assert_eq!(self.observe().1, Value::Array(expected));
    }

    fn observe(&self) -> (HashMap<String, Value>, Value) {
        // A no-op termination is a FIFO barrier through the real worker queue.
        self.app
            .executor
            .terminate_page_svc(self.app.clone(), PATH.to_string(), Some(PROBE.to_string()))
            .unwrap();
        self.observations
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
    }

    fn snapshots(&self) -> HashMap<String, Value> {
        self.observe().0
    }

    fn pending_page(&self, isolated: bool) -> PageInstance {
        let page = PageInstance::new_with_isolation(
            self.app.appid.clone(),
            PATH.to_string(),
            &self.app,
            isolated.then_some(crate::lxapp::PageServiceCreator::Logic),
        );
        self.app
            .state
            .lock()
            .unwrap()
            .pages_by_id
            .lock()
            .unwrap()
            .insert(page.instance_id_string(), page.clone());
        page
    }
}

fn ready_outcome(page: &PageInstance) -> mpsc::Receiver<PageWebViewAwait> {
    let (tx, rx) = mpsc::channel();
    page.on_webview_ready(move |outcome| tx.send(outcome).unwrap());
    rx
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.worker.take().unwrap().join().unwrap();
    }
}

#[test]
fn page_startup_eager_worker_delivers_initial_state() {
    let mut missing = 0;
    let mut skipped_creation = 0;
    let trials = 100;
    for _ in 0..trials {
        let f = Fixture::new();
        let page = f.app.get_or_create_page(PATH);
        let first = f.host.outcomes.lock().unwrap()[0].clone();
        if first
            .as_ref()
            .is_err_and(|e| e.contains("page instance disposed"))
        {
            skipped_creation += 1;
        }
        // Reload after startup must retain a PageSvc and its initial state.
        page.ensure_live_webview();
        let snapshots = f.snapshots();
        let initial = snapshots.get(&page.instance_id_string());
        assert_eq!(f.host.html_loads.load(Ordering::SeqCst), 1);
        if let Some(initial) = initial {
            assert_eq!(
                initial["state"],
                json!({"startupMarker": "logic-state-ready"})
            );
        } else {
            missing += 1;
        }
    }
    eprintln!(
        "page_startup: trials={trials}, skipped_creation={skipped_creation}, HTML_without_PageSvc={missing}"
    );
    assert_eq!(
        missing, 0,
        "HTML loaded but the actual Logic registry has no PageSvc or initial snapshot"
    );
}

#[test]
fn page_startup_navigation_entry_registers_before_worker_runs() {
    let f = Fixture::new();
    let page = f.app.create_page_for_entry(PATH);
    assert_eq!(&*f.host.outcomes.lock().unwrap(), &[Ok(())]);
    assert_eq!(
        f.snapshots()[&page.instance_id_string()]["state"],
        json!({"startupMarker": "logic-state-ready"})
    );
}

#[test]
fn a_missing_definition_reports_the_throw_that_stopped_registration() {
    let f = Fixture::start(
        format!("__registerPage({PATH:?}, {{ data: {{}} }});\nthrow new Error('bad pattern');"),
        true,
    );
    f.app.get_or_create_page(PATH);
    f.app.get_or_create_page(OTHER);
    let outcomes = f.host.outcomes.lock().unwrap();
    assert_eq!(outcomes[0], Ok(()));
    let error = outcomes[1].as_ref().unwrap_err();
    assert!(
        error.contains("bad pattern") && error.contains("logic.js:2"),
        "{error}"
    );
    assert!(!error.contains("PageInstance not found"), "{error}");
}

#[test]
fn page_startup_failed_logic_cannot_reload_html_without_a_service() {
    let f = Fixture::new();
    // Real JS registration failure, not a synthesized setup error.
    let page = f.app.get_or_create_page("pages/missing.html");
    let error = f.host.outcomes.lock().unwrap()[0].clone().unwrap_err();
    assert!(
        error.contains("PageInstance not found: pages/missing.html"),
        "{error}"
    );
    assert!(f.app.get_page_by_instance_id(&page.instance_id()).is_none());
    assert!(
        !page.is_discarded(),
        "failed startup is not a reclaimed live page"
    );
    page.ensure_live_webview();
    assert_eq!(f.host.outcomes.lock().unwrap().len(), 1);
    assert_eq!(f.host.html_loads.load(Ordering::SeqCst), 0);
    assert!(f.snapshots().is_empty());
}

#[test]
fn page_startup_reclaimed_webview_preserves_its_logic_service() {
    let f = Fixture::new();
    let page = f.app.get_or_create_page(PATH);
    let original = f.snapshots();
    assert_eq!(original.len(), 1);
    f.app.mark_hidden();
    page.discard_webview().unwrap();
    assert!(page.is_discarded());
    page.ensure_live_webview();
    assert_eq!(f.snapshots(), original);
    assert_eq!(f.creates.load(Ordering::SeqCst), 1);
    assert_eq!(f.host.html_loads.load(Ordering::SeqCst), 2);
}

#[test]
fn page_startup_concurrent_route_candidates_start_only_the_winner() {
    let f = Fixture::new();
    *f.host.allocation_barrier.lock().unwrap() = Some(Arc::new(std::sync::Barrier::new(2)));
    let a = f.app.clone();
    let b = f.app.clone();
    let a = std::thread::spawn(move || a.get_or_create_page(PATH));
    let b = std::thread::spawn(move || b.get_or_create_page(PATH));
    let a = a.join().unwrap();
    let b = b.join().unwrap();
    assert_eq!(a.instance_id(), b.instance_id());
    assert_eq!(f.host.outcomes.lock().unwrap().len(), 1);
    assert_eq!(f.creates.load(Ordering::SeqCst), 1);
    assert_eq!(f.snapshots().len(), 1);
}

#[test]
fn page_startup_native_failure_reports_failed_after_removal() {
    let f = Fixture::new();
    let page = f.pending_page(false);
    let outcome = ready_outcome(&page);
    *f.host.native_create_error.lock().unwrap() = Some("native creation failed".to_string());
    page.start_webview(|_| async { panic!("native failure must skip setup") });
    assert!(f.app.get_page_by_instance_id(&page.instance_id()).is_none());
    let late_outcome = ready_outcome(&page);
    drop(page);
    for outcome in [outcome, late_outcome] {
        assert!(matches!(
            outcome.recv_timeout(Duration::from_secs(5)).unwrap(),
            PageWebViewAwait::Failed(error) if error == "native creation failed"
        ));
    }
    assert_eq!(f.creates.load(Ordering::SeqCst), 0);
}

#[test]
fn page_startup_disposed_before_native_failure_reports_gone() {
    let f = Fixture::new();
    let page = f.pending_page(false);
    let outcome = ready_outcome(&page);
    f.app
        .dispose_page_instance(&page.instance_id(), crate::CloseReason::Programmatic)
        .unwrap();
    *f.host.native_create_error.lock().unwrap() = Some("native creation cancelled".to_string());
    page.start_webview(|_| async { panic!("native failure must skip setup") });
    assert!(matches!(
        outcome.recv_timeout(Duration::from_secs(5)).unwrap(),
        PageWebViewAwait::Gone
    ));
}

fn surface_request(app: &LxApp, kind: crate::SurfaceKind) -> crate::PageSurfaceRequest {
    crate::PageSurfaceRequest::new(
        format!("window-{}", app.appid),
        crate::PageSurfaceTarget::Page(crate::PageTarget::Name("other".into())),
    )
    .kind(kind)
    .role(crate::SurfaceRole::Main)
    .query(crate::PageQueryInput::Raw("id=window".into()))
}

#[test]
fn page_startup_rust_surface_has_one_service_before_load_and_stays_off_stack() {
    use crate::lxapp::host_class::{HostClass, simulate};
    let _window = simulate(HostClass::Desktop);
    for kind in [crate::SurfaceKind::Window, crate::SurfaceKind::Overlay] {
        let f = Fixture::with_script(format!(
            r#"
            globalThis.__testLog = [];
            __registerPage({PATH:?}, {{ data: {{}} }});
            __registerPage({OTHER:?}, {{
                data: {{}},
                onLoad(params) {{ __testLog.push(["load", params.id]); }},
                onShow() {{ __testLog.push("show"); }},
                onReady() {{ __testLog.push("ready"); }}
            }});
        "#
        ));
        f.app.config().pages = [("home", PATH), ("other", OTHER)]
            .map(|(name, path)| LxAppPageEntry {
                name: name.into(),
                path: path.into(),
            })
            .into();
        f.app.set_status(LxAppSessionStatus::Opened);
        let home = f.app.get_or_create_page(PATH);
        f.app.push_to_page_stack(&home).unwrap();
        f.app.set_active_main();
        let request = surface_request(&f.app, kind);
        let opened = if kind == crate::SurfaceKind::Window {
            f.app
                .open_surface_with_chrome(request, crate::WindowChrome::Full)
        } else {
            f.app.open_surface(request)
        }
        .unwrap();
        assert_eq!(
            f.app
                .surface_switcher_snapshot()
                .items
                .iter()
                .any(|item| item.surface_id == opened.id),
            kind == crate::SurfaceKind::Overlay
        );
        let id = opened.page_instance_id.as_deref().unwrap();
        let page = f.app.get_page_by_instance_id_str(id).unwrap();
        assert!(page.is_isolated());
        assert!(f.app.get_page(OTHER).is_none());
        assert_eq!(stack_paths(&f.app), [PATH]);
        assert_eq!(f.creates.load(Ordering::SeqCst), 2);
        assert!(f.snapshots().contains_key(id));
        f.app
            .notify_page_instance(&page.instance_id(), crate::PageInstanceEvent::Visible)
            .unwrap();
        page.complete_test_document_load();
        assert_eq!(f.observe().1, json!([["load", "window"], "show", "ready"]));
        f.app.close_surface(&opened.id, "programmatic").unwrap();
    }
}

#[test]
fn page_startup_rust_surface_without_logic_loads_without_queueing() {
    let f = Fixture::on_screen();
    let opened = f
        .app
        .open_surface(surface_request(&f.app, crate::SurfaceKind::Window))
        .unwrap();
    assert_eq!(f.host.html_loads.load(Ordering::SeqCst), 2);
    assert_eq!(f.creates.load(Ordering::SeqCst), 0);
    f.app.close_pages_opened_by_logic();
    assert!(f.host.closed_surfaces.lock().unwrap().is_empty());
    f.app.close_surface(&opened.id, "programmatic").unwrap();
}

#[test]
fn page_startup_worker_failure_after_presentation_closes_the_window() {
    use crate::lxapp::host_class::{HostClass, simulate};
    let _window = simulate(HostClass::Desktop);
    let f = Fixture::with_hooks();
    f.app.replace_host_mains(vec![]).unwrap();
    f.app.set_status(LxAppSessionStatus::Opened);
    let logs = lingxia_log::LogManager::init(|_| {});
    f.app.config().pages[1].path = "pages/missing.html".into();
    let setup = f.host.defer_next_setup();
    let opened = f
        .app
        .open_surface(surface_request(&f.app, crate::SurfaceKind::Overlay))
        .unwrap();
    assert!(f.app.surface_switcher_snapshot().items.is_empty());
    let page = f.app.surface_page(&opened.id).unwrap();
    let ready = ready_outcome(&page);
    setup.try_recv().unwrap()();
    let PageWebViewAwait::Failed(reason) = ready.recv_timeout(Duration::from_secs(5)).unwrap()
    else {
        panic!("missing page did not fail");
    };
    assert!(reason.contains("pages/missing.html"));
    assert_eq!(f.host.html_loads.load(Ordering::SeqCst), 0);
    assert_eq!(
        *f.host.closed_surfaces.lock().unwrap(),
        [(opened.id.clone(), "programmatic".into())]
    );
    assert!(logs.snapshot_recent(256).iter().any(|line| {
        line.message.contains(&opened.id)
            && line.message.contains(&f.app.appid)
            && line.message.contains("page=pages/missing.html:")
            && line.message.contains(&reason)
    }));
    f.app.close_surface(&opened.id, "programmatic").unwrap();
}

#[test]
fn page_startup_closed_window_never_starts_its_service_or_document() {
    let f = Fixture::with_hooks();
    f.app.set_status(LxAppSessionStatus::Opened);
    let setup = f.host.defer_next_setup();
    let opened = f
        .app
        .open_surface(surface_request(&f.app, crate::SurfaceKind::Window))
        .unwrap();
    let page = f.app.surface_page(&opened.id).unwrap();
    f.app
        .dispose_page_instance(&page.instance_id(), crate::CloseReason::User)
        .unwrap();
    f.app.close_surface(&opened.id, "user").unwrap();
    setup.try_recv().unwrap()();
    assert_eq!(f.creates.load(Ordering::SeqCst), 0);
    assert_eq!(f.host.html_loads.load(Ordering::SeqCst), 0);
    assert!(f.snapshots().is_empty());
}

#[test]
fn page_startup_missing_surface_logic_fails_before_presentation() {
    let f = Fixture::with_hooks();
    f.app.set_status(LxAppSessionStatus::Opened);
    f.app.config().pages[1].path = "pages/missing.html".into();
    let request = surface_request(&f.app, crate::SurfaceKind::Window);
    let id = request.id.clone();
    let error = f.app.open_surface(request).err().unwrap();
    assert!(error.to_string().contains("pages/missing.html"), "{error}");
    assert!(!f.app.has_surface(&id));
    assert!(f.app.live_page_instances().is_empty());
    assert_eq!(f.host.html_loads.load(Ordering::SeqCst), 0);
}

#[test]
fn page_startup_inline_service_never_queues_behind_its_opener() {
    let f = Fixture::with_hooks();
    f.app.set_status(LxAppSessionStatus::Opened);
    let setup = f.host.defer_next_setup();
    let opened = f
        .app
        .open_surface_from_logic(
            surface_request(&f.app, crate::SurfaceKind::Window),
            crate::WindowChrome::System,
        )
        .unwrap();
    let page = f.app.surface_page(&opened.id).unwrap();
    let app = f.app.clone();
    let id = page.instance_id_string();
    let instance = id.clone();
    f.app
        .executor
        .run_in_logic(
            f.app.clone(),
            Box::new(move |ctx| {
                tokio::task::spawn_local(async move {
                    app.prepare_isolated_page_svc(&ctx, OTHER, &instance)
                        .await
                        .unwrap();
                });
            }),
        )
        .unwrap();
    setup.try_recv().unwrap()();
    assert_eq!(*f.host.outcomes.lock().unwrap(), [Ok(())]);
    assert!(f.snapshots().contains_key(&id));
    assert_eq!(f.creates.load(Ordering::SeqCst), 0);
    f.app.close_pages_opened_by_logic();
    assert_eq!(
        *f.host.closed_surfaces.lock().unwrap(),
        [(opened.id.clone(), "owner_closed".into())]
    );
    f.app.close_surface(&opened.id, "programmatic").unwrap();
}

#[tokio::test(start_paused = true)]
async fn page_startup_slow_inline_service_still_has_a_deadline() {
    let f = Fixture::new();
    let page = f.pending_page(true);
    let start = tokio::time::Instant::now();
    let error = page.wait_page_svc_ready().await.unwrap_err();
    assert!(error.contains("timed out"));
    assert_eq!(start.elapsed(), Duration::from_secs(10));
}

#[tokio::test]
async fn page_startup_isolated_wait_ends_on_disposal_or_session_close() {
    for close_session in [false, true] {
        let f = Fixture::new();
        let page = f.pending_page(true);
        let waiting = page.wait_page_svc_ready();
        tokio::pin!(waiting);
        assert!(futures::poll!(&mut waiting).is_pending());
        if close_session {
            f.app.session.cancel();
            f.app.session.revive();
        } else {
            f.app
                .dispose_page_instance(&page.instance_id(), crate::CloseReason::User)
                .unwrap();
        }
        assert!(
            tokio::time::timeout(Duration::from_secs(1), waiting)
                .await
                .unwrap()
                .is_err()
        );
        assert_eq!(f.host.html_loads.load(Ordering::SeqCst), 0);
    }
}

#[test]
fn page_startup_isolated_failure_closes_its_hosting_surface() {
    use crate::lxapp::SurfaceRecord;
    use lingxia_platform::traits::ui::{SurfaceContentKind, SurfaceKind, WindowChrome};

    let f = Fixture::new();
    let page = f.pending_page(true);
    let surface = SurfaceRecord {
        opener: crate::lxapp::SurfaceOpener::Native(crate::lxapp::PageServiceCreator::Runtime),
        chrome: WindowChrome::default(),
        owner_page_instance_id: Some("owner".to_string()),
        content_page_instance_id: Some(page.instance_id_string()),
        content: SurfaceContentKind::Page,
        target: PATH.to_string(),
        kind: SurfaceKind::Overlay,
        role: lingxia_surface::Role::Float,
        covers_window: false,
        #[cfg(feature = "webview")]
        _url_surface: None,
    };
    {
        let state = f.app.state.lock().unwrap();
        let mut surfaces = state.surfaces.lock().unwrap();
        surfaces.insert("hosting".to_string(), surface.clone());
        surfaces.insert(
            "unrelated".to_string(),
            SurfaceRecord {
                content_page_instance_id: Some("another-page".to_string()),
                ..surface
            },
        );
    }
    page.start_webview(|_| async { Err("initial setup failed".to_string()) });
    assert!(f.app.get_page_by_instance_id(&page.instance_id()).is_none());
    assert_eq!(
        *f.host.closed_surfaces.lock().unwrap(),
        [("hosting".to_string(), "programmatic".to_string())]
    );
}

#[test]
fn page_startup_headless_failed_reload_retains_service_and_pin() {
    let f = Fixture::new();
    let page = f.app.ensure_headless_page_service(PATH).unwrap();
    assert!(matches!(
        ready_outcome(&page)
            .recv_timeout(Duration::from_secs(5))
            .unwrap(),
        PageWebViewAwait::Ready(_)
    ));
    let original = f.snapshots();
    assert_eq!(original.len(), 1);
    f.app.mark_hidden();
    page.discard_webview().unwrap();
    *f.host.html_error.lock().unwrap() = Some("document reload failed".to_string());
    page.ensure_live_webview();
    assert!(f.host.outcomes.lock().unwrap()[0].is_err());
    assert!(f.app.get_page_by_instance_id(&page.instance_id()).is_some());
    assert!(page.is_discarded());
    assert_eq!(f.snapshots(), original);
    assert_eq!(
        f.app
            .state
            .lock()
            .unwrap()
            .path_pins
            .lock()
            .unwrap()
            .get(PATH),
        Some(&page.instance_id_string())
    );
    *f.host.html_error.lock().unwrap() = None;
    page.ensure_live_webview();
    assert_eq!(f.snapshots(), original);
    assert_eq!(f.creates.load(Ordering::SeqCst), 1);
}

#[test]
fn page_startup_relaunch_builds_exactly_one_page() {
    let _host = crate::headless_views();
    let f = Fixture::new();
    // Waits for an HTML load past `loads`, then drains the Logic queue behind it.
    let settle = |loads: usize| {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while f.host.html_loads.load(Ordering::SeqCst) <= loads
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        f.snapshots();
        f.host.html_loads.load(Ordering::SeqCst)
    };
    let mut page = f.app.create_page_for_entry(PATH);
    let mut loads = settle(0);
    for round in 1..=6 {
        let creates = f.creates.load(Ordering::SeqCst);
        // Alternate the shared entry every caller uses with the page's own, and the
        // current route with another one: a pre-created target only shows on the latter.
        let target = match round {
            1 | 2 => PATH,
            _ if round % 2 == 1 => OTHER,
            _ => PATH,
        };
        let next = if round % 2 == 1 {
            f.app.relaunch(target)
        } else {
            page.navigate_to_url(target, crate::page::NavigationType::Launch)
        }
        .unwrap();
        let after = settle(loads);
        assert_ne!(next.instance_id_string(), page.instance_id_string());
        assert_eq!(after, loads + 1, "HTML loads, round {round}");
        assert_eq!(
            f.creates.load(Ordering::SeqCst),
            creates + 1,
            "CreatePage, round {round}"
        );
        let pages = f
            .app
            .state
            .lock()
            .unwrap()
            .pages_by_id
            .lock()
            .unwrap()
            .len();
        assert_eq!(pages, 1, "live instances, round {round}");
        (page, loads) = (next, after);
    }
}

/// The stack as paths, bottom first.
fn stack_paths(app: &LxApp) -> Vec<String> {
    app.get_page_stack_pages()
        .iter()
        .map(|page| page.path())
        .collect()
}

#[test]
fn page_startup_a_late_first_page_does_not_pop_a_newer_one() {
    let f = Fixture::with_hooks();
    f.load_home();
    f.app.set_status(LxAppSessionStatus::Opened);
    f.app.open_shown.store(true, Ordering::SeqCst);
    let gate = &f.app.launch_gate;
    let earlier = gate.begin();
    gate.record(earlier, &Answer::Asked, true);
    let later = gate.number();
    gate.record(later, &Answer::Asked, true);
    // A newer link was answered before the opening thread woke.
    let first = f
        .app
        .await_first_page((PATH.into(), String::new()), true, true, Some(earlier));
    assert_eq!(first.number, earlier);
    gate.record(gate.number(), &Answer::Handled, true);

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        f.app.go_when_open(OTHER, false, later).await.unwrap();
        f.app
            .go_when_open(&first.url(), false, first.number)
            .await
            .unwrap();
    });
    assert_eq!(stack_paths(&f.app), [PATH, OTHER]);
    assert_eq!(f.app.platform.calls_to("navigate").len(), 1);
}

#[test]
fn page_startup_first_open_follows_the_presented_page_over_a_filled_stack() {
    let f = Fixture::with_hooks();
    f.app.set_status(LxAppSessionStatus::Opening);
    let first = f
        .app
        .await_first_page((OTHER.into(), "id=asked".into()), true, true, None);
    f.app.get_or_create_page(&first.url());
    f.app.state.lock().unwrap().presents = Some(first);
    f.load_home();
    f.report_over_home(OTHER, PageNamedBy::Runtime);
}

/// Logic opened `OTHER`, over home or alone, before the host shows home, where the lxapp starts.
fn first_open_at_home_under(home_below: bool) -> Fixture {
    let f = Fixture::with_hooks();
    f.app.set_status(LxAppSessionStatus::Opening);
    if home_below {
        f.load_home();
    }
    let other = f.app.get_or_create_page(OTHER);
    f.app.push_to_page_stack(&other).unwrap();
    other.dispatch_lifecycle_event(PageLifecycleEvent::OnLoad);
    other.complete_test_document_load();
    let first = f
        .app
        .await_first_page((PATH.into(), String::new()), false, false, None);
    assert!(!first.chosen);
    f.app.get_or_create_page(&first.url());
    f.app.state.lock().unwrap().presents = Some(first);
    let (tx, navigated) = mpsc::channel();
    f.app
        .platform
        .before("navigate", move || tx.send(()).unwrap());
    let path = f
        .app
        .clone()
        .opened_by_host(PATH.into(), f.app.session_id(), PageNamedBy::Runtime);
    assert_eq!(path, OTHER);
    navigated
        .recv_timeout(Duration::from_secs(5))
        .expect("home did not open");
    f.app.current_page().unwrap().complete_test_document_load();
    f
}

#[test]
fn page_startup_runtime_creates_the_tray_and_honours_the_launch_choice() {
    use crate::lxapp::host_class::{HostClass, simulate};
    use lingxia_platform::traits::prelude::*;
    let _window = simulate(HostClass::Desktop);
    let host = lingxia_platform::Platform::desktop();
    let mut caps = host.capabilities();
    caps.presentation.runtime_creates_first_page = true;
    caps.presentation.runtime_activates_main =
        lingxia_platform::traits::capabilities::MainActivation::Always;
    let f = Fixture::start_on(
        format!(
            r#"
        globalThis.__testLog = [];
        __registerApp({{onLaunch() {{ return {{page: "other"}}; }} }});
        __registerPage({PATH:?}, {{ data: {{}} }});
        __registerPage({OTHER:?}, {{
            data: {{}},
            onLoad() {{ __testLog.push("load"); }},
            onShow() {{ __testLog.push("show"); }},
            onReady() {{ __testLog.push("ready"); }}
        }});
    "#
        ),
        false,
        host.with_capabilities(caps),
    );
    let app = &f.app;
    app.config().pages = [("home", PATH), ("other", OTHER)]
        .map(|(name, path)| LxAppPageEntry {
            name: name.into(),
            path: path.into(),
        })
        .into();
    crate::__private::declare_home_start(app, &crate::LxAppStartupOptions::new(PATH).start_only());
    app.replace_host_mains(vec![]).unwrap();
    assert!(!app.is_opened());
    app.open(crate::LxAppStartupOptions::new("").start_only())
        .unwrap();
    assert!(app.is_opened());
    assert!(app.surface_switcher_snapshot().items.is_empty());
    let page = app.current_page().unwrap();
    assert_eq!(page.path(), OTHER);
    assert!(app.get_page(PATH).is_none());
    page.complete_test_document_load();
    assert_eq!(f.observe().1, json!(["load"]));
    app.notify_page_instance(&page.instance_id(), crate::PageInstanceEvent::Mounted)
        .unwrap();
    app.notify_page_instance(&page.instance_id(), crate::PageInstanceEvent::Visible)
        .unwrap();
    assert_eq!(f.observe().1, json!(["load", "show", "ready"]));
}

#[test]
fn page_startup_tray_opens_before_the_first_click_and_only_shows_on_visibility() {
    use crate::lxapp::host_class::{HostClass, simulate};
    let _window = simulate(HostClass::Desktop);
    let f = Fixture::with_app_on(
        "onShow() { __testLog.push('app show'); }, onHide() { __testLog.push('app hide'); }",
        lingxia_platform::Platform::desktop(),
    );
    let app = &f.app;
    app.replace_host_mains(vec![]).unwrap();
    let start = crate::LxAppStartupOptions::for_page(Some("other"), None)
        .unwrap()
        .start_only();
    crate::__private::declare_home_start(app, &start);
    app.ensure_app_service_running().unwrap();
    app.ensure_app_launch_dispatched().unwrap();
    assert!(!app.is_opened());
    app.open(crate::LxAppStartupOptions::new("").start_only())
        .unwrap();
    let created = app
        .create_page_instance(
            crate::PageOwner::Scene(crate::SceneId("tray".into())),
            crate::PageTarget::Path(OTHER.into()),
            None,
            crate::PresentationKind::Window,
        )
        .unwrap();
    assert_eq!(created.resolved_path, OTHER);
    let tray = app.current_page().unwrap();
    tray.complete_test_document_load();
    assert!(app.is_opened() && app.may_show());
    assert_eq!(
        futures::FutureExt::now_or_never(app.takes_pages()),
        Some(true)
    );
    assert!(!app.is_shown() && !tray.is_visible());
    assert_eq!(f.observe().1, json!([["other", "load", null]]));
    assert!(
        app.platform
            .calls_to("request_lxapp_main_activation")
            .is_empty()
    );

    let overlay = surface_request(app, crate::SurfaceKind::Overlay);
    assert!(
        app.open_surface(overlay.interaction(lingxia_surface::SurfaceInteraction::standard()))
            .is_err()
    );
    let window = app
        .open_surface(surface_request(app, crate::SurfaceKind::Overlay))
        .unwrap();
    app.close_surface(&window.id, "programmatic").unwrap();
    let setup = f.host.defer_next_setup();
    let window = app
        .open_surface_from_logic(
            surface_request(app, crate::SurfaceKind::Window),
            crate::WindowChrome::System,
        )
        .unwrap();
    app.close_pages_opened_by_logic();
    assert_eq!(
        *f.host.closed_surfaces.lock().unwrap(),
        [(window.id.clone(), "owner_closed".into())]
    );
    let page = app.surface_page(&window.id).unwrap();
    app.dispose_page_instance(&page.instance_id(), crate::CloseReason::OwnerClosed)
        .unwrap();
    app.close_surface(&window.id, "programmatic").unwrap();
    setup.try_recv().unwrap()();
    assert!(!app.is_shown());
    let before = f.observe().1;
    app.open(crate::LxAppStartupOptions::new("").set_link_url("https://example.com/".into()))
        .unwrap();
    assert_eq!(
        app.platform.calls_to("request_lxapp_main_activation").len(),
        1
    );
    assert!(app.surface_switcher_snapshot().items.is_empty());
    assert!(!app.is_shown());
    app.notify_page_instance(&tray.instance_id(), crate::PageInstanceEvent::Mounted)
        .unwrap();
    app.notify_page_instance(&tray.instance_id(), crate::PageInstanceEvent::Visible)
        .unwrap();
    assert!(app.is_shown() && tray.is_visible());
    app.notify_page_instance(
        &tray.instance_id(),
        crate::PageInstanceEvent::Hidden {
            reason: crate::CloseReason::Programmatic,
        },
    )
    .unwrap();
    assert!(!app.is_shown() && !tray.is_visible());
    let after = f.observe().1;
    assert_eq!(
        &after.as_array().unwrap()[before.as_array().unwrap().len()..],
        &[json!(["open"]), json!("app show"), json!("app hide")]
    );
}

#[test]
fn page_startup_tray_metrics_do_not_open_a_main_or_erase_the_declared_start() {
    use crate::lxapp::host_class::{HostClass, simulate};
    let _window = simulate(HostClass::Desktop);
    for pick in [false, true] {
        let f = Fixture::with_app_on("", lingxia_platform::Platform::desktop());
        let app = &f.app;
        let options =
            crate::LxAppStartupOptions::for_page(Some("other"), Some(&json!({"id":"tray"})))
                .unwrap()
                .start_only();
        crate::__private::declare_home_start(app, &options);
        app.replace_host_mains(vec![]).unwrap();
        app.set_surface_layout_metrics(1024., 0.);
        app.set_surface_layout_metrics(360., 0.);
        assert!(app.surface_switcher_snapshot().items.is_empty());
        assert!(app.live_page_instances().is_empty());
        assert_eq!(app.start_page().0, OTHER);
        app.launch_gate
            .launched(pick.then(|| r#"{"page":"home","params":{"id":"picked"}}"#.into()));
        let show = || {
            app.clone()
                .opened_by_host(String::new(), app.session_id(), PageNamedBy::HostConfig)
        };
        let first = show();
        assert_eq!(first, if pick { PATH } else { OTHER });
        let page = app.current_page().unwrap();
        page.complete_test_document_load();
        let expected = if pick {
            json!(["home", "load", "picked"])
        } else {
            json!(["other", "load", "tray"])
        };
        assert_eq!(f.observe().1, json!([expected]));
        let next = app.create_page_for_entry(if pick { OTHER } else { PATH });
        app.push_to_page_stack(&next).unwrap();
        assert_eq!(show(), next.path());
        assert_eq!(
            app.current_page().unwrap().instance_id(),
            next.instance_id()
        );
        assert_eq!(app.get_page_stack_size(), 2);
        assert!(app.in_tray());
        app.set_active_main();
        assert!(!app.in_tray());
        assert_eq!(app.surface_switcher_snapshot().items.len(), 1);
        assert_eq!(show(), next.path());
        assert_eq!(
            app.current_page().unwrap().instance_id(),
            next.instance_id()
        );
        assert_eq!(f.observe().1, json!([expected]));
    }
}

#[test]
fn page_startup_phone_width_still_seeds_the_main() {
    use crate::lxapp::host_class::{HostClass, simulate};
    let _window = simulate(HostClass::Mobile);
    let f = Fixture::on_screen();
    f.app.replace_host_mains(vec![]).unwrap();
    f.app.set_surface_width(360.);
    let snapshot = f.app.surface_switcher_snapshot();
    assert_eq!(snapshot.items.len(), 1);
    assert_eq!(snapshot.items[0].surface_id, f.app.appid);
}

#[test]
fn page_startup_tray_start_resolves_the_name_again_after_a_manifest_change() {
    let f = Fixture::with_hooks();
    let options = crate::LxAppStartupOptions::for_page(Some("other"), None)
        .unwrap()
        .start_only();
    crate::__private::declare_home_start(&f.app, &options);
    assert_eq!(f.app.start_url(), OTHER);
    f.app.config().pages[1].path = "pages/moved/index.html".into();
    assert_eq!(f.app.start_url(), "pages/moved/index.html");
}

#[test]
fn page_startup_first_open_shows_the_start_page_over_the_one_logic_opened() {
    let f = first_open_at_home_under(false);
    assert_eq!(stack_paths(&f.app), [OTHER, PATH]);
    assert_eq!(
        f.observe().1,
        json!([["other", "load", null], ["home", "load", null]])
    );
}

#[test]
fn page_startup_first_open_goes_back_to_the_start_page_below() {
    let f = first_open_at_home_under(true);
    assert_eq!(stack_paths(&f.app), [PATH]);
    assert_eq!(
        f.observe().1,
        json!([
            ["home", "load", null],
            ["other", "load", null],
            ["other", "unload"]
        ])
    );
}

#[test]
fn page_startup_a_late_pick_of_on_launch_gives_way_to_the_host_request() {
    let f = Fixture::with_hooks();
    let (tx, late) = mpsc::channel();
    let app = f.app.clone();
    // `onLaunch` settles while the start page is being made.
    *f.host.after_setup.lock().unwrap() = Some(Box::new(move || {
        app.launch_gate
            .launched(Some(r#"{"page":"other","params":{"id":"picked"}}"#.into()));
        tx.send(app.launch_gate.late_start_page()).unwrap();
    }));
    let (opened, navigated) = mpsc::channel();
    f.app
        .platform
        .before("navigate", move || opened.send(()).unwrap());
    let url = format!("{OTHER}?id=asked");
    let path = f
        .app
        .clone()
        .opened_by_host(url, f.app.session_id(), PageNamedBy::HostCode);
    assert_eq!(path, PATH);
    assert_eq!(late.recv().unwrap(), None);
    // The worker goes on with `onOpen` only as further messages come.
    let opened = (0..200).any(|_| {
        f.observe();
        navigated.recv_timeout(Duration::from_millis(20)).is_ok()
    });
    assert!(opened, "the request did not open");
    assert_eq!(stack_paths(&f.app), [PATH, OTHER]);
    let other = f.app.current_page().unwrap();
    assert_eq!(other.automation_state().query["id"], "asked");
}

#[test]
fn page_startup_first_open_skips_the_host_request_already_in_front() {
    let f = Fixture::with_app(r#"onLaunch() { return { page: "home" }; }"#);
    f.app.set_status(LxAppSessionStatus::Opening);
    let url = format!("{OTHER}?id=asked");
    let other = f.app.get_or_create_page(&url);
    f.app.push_to_page_stack(&other).unwrap();
    other.dispatch_lifecycle_event(PageLifecycleEvent::OnLoad);
    other.complete_test_document_load();
    let (tx, navigated) = mpsc::channel();
    f.app
        .platform
        .before("navigate", move || tx.send(()).unwrap());
    let path = f
        .app
        .clone()
        .opened_by_host(url, f.app.session_id(), PageNamedBy::HostCode);
    assert_eq!(path, OTHER);
    assert!(f.app.state.lock().unwrap().asked.is_empty());
    assert_eq!(
        f.app.live_page_instances().len(),
        1,
        "a page nobody shows was made"
    );
    // `onLaunch` picks home only now, and nothing goes there.
    let stays = (0..20).all(|_| {
        f.observe();
        navigated.recv_timeout(Duration::from_millis(20)).is_err()
    });
    assert!(stays, "the late pick opened over the page asked for");
    assert_eq!(f.observe().1, json!([["other", "load", "asked"]]));
}

#[test]
fn page_startup_reopen_follows_the_host_request_when_another_page_wins() {
    let f = Fixture::with_hooks();
    f.app.set_status(LxAppSessionStatus::Opened);
    let home = f.app.get_or_create_page(PATH);
    let app = f.app.clone();
    *f.host.after_setup.lock().unwrap() = Some(Box::new(move || {
        app.push_to_page_stack(&home).unwrap();
        home.dispatch_lifecycle_event(PageLifecycleEvent::OnLoad);
        home.complete_test_document_load();
    }));
    f.report_over_home(&format!("{OTHER}?id=asked"), PageNamedBy::HostCode);
}

#[test]
fn page_startup_reopen_with_no_page_replaces_the_cached_params() {
    let f = Fixture::with_hooks();
    let warm = f.app.get_or_create_page(&format!("{OTHER}?id=old"));
    f.app.push_to_page_stack(&warm).unwrap();
    f.app.leave_page_stack();
    assert_eq!(warm.automation_state().query["id"], "old");
    f.app.set_status(LxAppSessionStatus::Opened);
    let path =
        f.app
            .clone()
            .opened_by_host(OTHER.into(), f.app.session_id(), PageNamedBy::HostCode);
    assert_eq!(path, OTHER);
    assert_eq!(f.app.get_page_stack(), [warm.instance_id_string()]);
    warm.complete_test_document_load();
    assert_eq!(f.observe().1, json!([["other", "load", null]]));
}

#[test]
fn page_startup_first_page_removed_during_setup_is_retried_once() {
    let f = Fixture::with_hooks();
    *f.host.native_create_error.lock().unwrap() = Some("creation failed".into());
    let host = f.host.clone();
    *f.host.after_setup.lock().unwrap() = Some(Box::new(move || {
        host.native_create_error.lock().unwrap().take();
    }));
    let path = f
        .app
        .clone()
        .opened_by_host(PATH.into(), f.app.session_id(), PageNamedBy::HostCode);
    assert_eq!(path, PATH);
    assert_eq!(stack_paths(&f.app), [PATH]);
    assert_eq!(f.host.outcomes.lock().unwrap().len(), 2);
    f.app.current_page().unwrap().complete_test_document_load();
    assert_eq!(f.observe().1, json!([["home", "load", null]]));
}

#[test]
fn page_startup_switch_overtaken_before_exchange_leaves_the_new_root_loaded() {
    let f = Fixture::with_tabs();
    let home = f.load_home();
    let app = f.app.clone();
    *f.host.after_setup.lock().unwrap() = Some(Box::new(move || {
        let root = app.relaunch(&format!("{PATH}?id=new")).unwrap();
        root.complete_test_document_load();
    }));
    let switched = home.navigate_to_url(OTHER, NavigationType::SwitchTab);
    assert_ends_at_the_new_root(&f, switched);
}

/// The one page left is the one a reLaunch opened with `id=new`, loaded once.
#[track_caller]
fn assert_ends_at_the_new_root(f: &Fixture, landed: Result<PageInstance, lingxia_error::Error>) {
    let root = f.app.current_page().unwrap();
    assert_eq!(stack_paths(&f.app), [PATH]);
    assert_eq!(
        f.observe().1,
        json!([
            ["home", "load", null],
            ["home", "unload"],
            ["home", "load", "new"]
        ])
    );
    assert!(!root.document_is_departing());
    assert_eq!(landed.unwrap().instance_id(), root.instance_id());
    let live = f.app.live_page_instances();
    assert_eq!(live.len(), 1, "a page nobody shows was left");
}

fn relaunch_home(app: Arc<LxApp>) -> Box<dyn FnOnce() + Send> {
    Box::new(move || {
        let root = app.relaunch(&format!("{PATH}?id=new")).unwrap();
        root.complete_test_document_load();
    })
}

#[test]
fn page_startup_switch_that_makes_its_page_after_a_relaunch_ends_where_that_one_went() {
    let f = Fixture::with_tabs();
    let home = f.load_home();
    *f.host.on_allocation.lock().unwrap() = Some(relaunch_home(f.app.clone()));
    let switched = home.navigate_to_url(OTHER, NavigationType::SwitchTab);
    assert_ends_at_the_new_root(&f, switched);
}

fn pages_at(app: &LxApp, path: &str) -> usize {
    let state = app.state.lock().unwrap();
    let pages = state.pages_by_id.lock().unwrap();
    pages.values().filter(|page| page.path() == path).count()
}

#[test]
fn page_startup_a_switch_lands_on_the_page_a_warm_up_made_first() {
    let f = Fixture::with_tabs();
    f.load_home();
    let (app, warmup) = (f.app.clone(), f.app.begin_tab_warmup());
    let (tx, warmed) = mpsc::channel();
    *f.host.on_allocation.lock().unwrap() = Some(Box::new(move || {
        tx.send(app.warm_page(OTHER, &warmup)).unwrap();
    }));
    let page = f.app.create_page_for_entry(&format!("{OTHER}?id=5"));
    let warmed = warmed.recv().unwrap().expect("no page was there yet");
    assert_eq!(page.instance_id(), warmed.instance_id());
    assert_eq!(pages_at(&f.app, OTHER), 1);
    assert_eq!(page.automation_state().query, json!({"id": "5"}));
}

#[test]
fn page_startup_a_warm_up_leaves_the_page_a_switch_made_first() {
    let f = Fixture::with_tabs();
    f.load_home();
    let warmup = f.app.begin_tab_warmup();
    let app = f.app.clone();
    let (tx, entered) = mpsc::channel();
    *f.host.on_allocation.lock().unwrap() = Some(Box::new(move || {
        tx.send(app.create_page_for_entry(&format!("{OTHER}?id=5")))
            .unwrap();
    }));
    assert!(f.app.warm_page(OTHER, &warmup).is_none());
    let entered = entered.recv().unwrap();
    assert_eq!(pages_at(&f.app, OTHER), 1);
    assert_eq!(
        f.app.pinned_page(OTHER).unwrap().instance_id(),
        entered.instance_id()
    );
    assert_eq!(entered.automation_state().query, json!({"id": "5"}));
}

#[test]
fn page_startup_of_two_relaunches_the_later_one_keeps_its_root() {
    let f = Fixture::with_hooks();
    f.load_home();
    // The first has listed what it retires, and has yet to put its own page up.
    *f.host.on_allocation.lock().unwrap() = Some(relaunch_home(f.app.clone()));
    let landed = f.app.relaunch(OTHER);
    assert_ends_at_the_new_root(&f, landed);
}

#[test]
fn page_startup_overtaken_switch_without_a_view_ends_where_the_relaunch_went() {
    let f = Fixture::with_tabs();
    let home = f.load_home();
    *f.host.native_create_error.lock().unwrap() = Some("creation failed".into());
    let (host, relaunch) = (f.host.clone(), relaunch_home(f.app.clone()));
    *f.host.after_setup.lock().unwrap() = Some(Box::new(move || {
        host.native_create_error.lock().unwrap().take();
        relaunch();
    }));
    let switched = home.navigate_to_url(OTHER, NavigationType::SwitchTab);
    assert_ends_at_the_new_root(&f, switched);
}

/// Logic goes on to `url` from the root of a reLaunch while that one's view is being made. Only
/// `url` is shown, and the reLaunch ends there.
fn goes_on_from_a_relaunch_root(
    f: &Fixture,
    root: &str,
    url: &'static str,
    way: NavigationType,
) -> PageInstance {
    f.load_home();
    let shows = || f.app.platform.calls_to("navigate").len();
    let before = shows();
    let app = f.app.clone();
    *f.host.after_setup.lock().unwrap() = Some(Box::new(move || {
        let root = app.current_page().unwrap();
        root.navigate_to_url(url, way).unwrap();
    }));
    let landed = f.app.relaunch(root).unwrap();
    assert_eq!(landed.path(), url);
    assert_eq!(shows() - before, 1, "only the page gone to is shown");
    landed
}

#[test]
fn page_startup_relaunch_does_not_show_a_root_a_later_navigation_left() {
    for (f, way) in [
        (Fixture::with_tabs(), NavigationType::SwitchTab),
        (Fixture::with_hooks(), NavigationType::Replace),
    ] {
        let landed = goes_on_from_a_relaunch_root(&f, PATH, OTHER, way);
        assert_eq!(stack_paths(&f.app), [OTHER]);
        landed.complete_test_document_load();
        // The root never loaded, so it does not unload either.
        assert_eq!(
            f.observe().1,
            json!([
                ["home", "load", null],
                ["home", "unload"],
                ["other", "load", null]
            ])
        );
    }
}

#[test]
fn page_startup_relaunch_stays_below_a_page_pushed_over_its_root() {
    let f = Fixture::with_tabs();
    let landed = goes_on_from_a_relaunch_root(&f, OTHER, PATH, NavigationType::Forward);
    assert_eq!(stack_paths(&f.app), [OTHER, PATH]);
    assert_eq!(f.app.with_tabbar_mut(|t| t.selected_index), Some(-1));
    landed.complete_test_document_load();
    f.app.get_page_stack_pages()[0].complete_test_document_load();
    assert_eq!(
        f.observe().1,
        json!([
            ["home", "load", null],
            ["home", "unload"],
            ["home", "load", null],
            ["other", "load", null]
        ])
    );
}

#[test]
fn page_startup_replace_unloads_the_page_it_takes_the_place_of() {
    let f = Fixture::with_hooks();
    let home = f.load_home();
    let other = home
        .navigate_to_url(OTHER, NavigationType::Forward)
        .unwrap();
    other.complete_test_document_load();
    // As one that started before `other` was pushed.
    home.navigate_to_url(PATH, NavigationType::Replace).unwrap();
    assert_eq!(stack_paths(&f.app), [PATH, PATH]);
    assert_eq!(
        f.observe().1,
        json!([
            ["home", "load", null],
            ["other", "load", null],
            ["other", "unload"]
        ])
    );
}

#[test]
fn page_startup_back_during_a_push_leaves_the_returned_page_in_front() {
    let f = Fixture::with_hooks();
    let home = f.load_home();
    let app = f.app.clone();
    f.app.platform.before("update_navbar_ui", move || {
        assert_eq!(stack_paths(&app), [PATH, OTHER]);
        app.current_page().unwrap().navigate_back(1).unwrap();
    });
    let landed = home
        .navigate_to_url(OTHER, NavigationType::Forward)
        .unwrap();
    assert_eq!(landed.instance_id(), home.instance_id());
    assert_eq!(stack_paths(&f.app), [PATH]);
    assert_eq!(f.app.platform.calls_to("navigate").len(), 1);
    assert!(f.app.get_page(OTHER).unwrap().document_is_departing());
}

#[test]
fn page_startup_back_during_replace_restores_the_tab_without_loading_the_popped_page() {
    let f = Fixture::with_tabs();
    let tab = f.app.get_or_create_page(OTHER);
    f.app.push_to_page_stack(&tab).unwrap();
    let detail = f.load_home();
    let app = f.app.clone();
    let (tx, popped) = mpsc::channel();
    f.app.platform.before("update_navbar_ui", move || {
        // Back has popped the replacement but has yet to update the tab bar.
        tx.send(app.pop_from_page_stack().unwrap()).unwrap();
    });
    let landed = detail
        .navigate_to_url(PATH, NavigationType::Replace)
        .unwrap();
    assert_eq!(landed.instance_id(), tab.instance_id());
    assert!(!popped.try_recv().unwrap().owes_on_unload());
    assert_eq!(f.app.with_tabbar_mut(|t| t.selected_index), Some(0));
    assert!(f.app.platform.calls_to("navigate").is_empty());
}

#[test]
fn page_startup_a_navigation_overtaken_on_its_way_to_the_platform_is_not_shown() {
    for way in [NavigationType::Replace, NavigationType::SwitchTab] {
        let f = Fixture::new();
        let home = f.app.get_or_create_page(PATH);
        f.app.push_to_page_stack(&home).unwrap();
        // The stack is written by then.
        let _flow = relaunch_as_the_stack_shrinks(&f.app);
        let landed = home.navigate_to_url(OTHER, way);
        let root = f.app.current_page().unwrap();
        assert_eq!(stack_paths(&f.app), [PATH]);
        assert_eq!(f.app.platform.calls_to("navigate").len(), 1);
        match landed {
            Ok(landed) => {
                assert_eq!(way, NavigationType::SwitchTab);
                assert_eq!(landed.instance_id(), root.instance_id());
            }
            Err(error) => {
                assert_eq!(way, NavigationType::Replace);
                assert_eq!(error.code(), lingxia_error::code::ABORT);
            }
        }
    }
}

#[test]
fn page_startup_an_overtaken_switch_with_nowhere_to_land_is_cancelled() {
    let f = Fixture::with_tabs();
    let home = f.load_home();
    *f.host.native_create_error.lock().unwrap() = Some("creation failed".into());
    let app = f.app.clone();
    *f.host.on_allocation.lock().unwrap() = Some(Box::new(move || {
        assert!(app.relaunch(PATH).is_err());
    }));
    let Err(error) = home.navigate_to_url(OTHER, NavigationType::SwitchTab) else {
        panic!("no page is left to wait for")
    };
    assert_eq!(error.code(), lingxia_error::code::ABORT, "{error}");
    assert!(f.app.get_page_stack().is_empty());
}

#[test]
fn page_startup_push_and_replace_overtaken_before_entry_are_cancelled() {
    for way in [NavigationType::Forward, NavigationType::Replace] {
        let f = Fixture::new();
        let home = f.app.get_or_create_page(PATH);
        f.app.push_to_page_stack(&home).unwrap();
        let app = f.app.clone();
        *f.host.after_setup.lock().unwrap() = Some(Box::new(move || {
            app.relaunch(PATH).unwrap();
        }));
        let Err(error) = home.navigate_to_url(OTHER, way) else {
            panic!("an overtaken entry never opened");
        };
        assert_eq!(error.code(), lingxia_error::code::ABORT);
        assert!(error.to_string().contains("overtaken"), "{error}");
        assert_eq!(stack_paths(&f.app), [PATH]);
    }
}

#[test]
fn page_startup_relaunch_unloads_and_terminates_before_the_new_entry() {
    let f = Fixture::with_hooks();
    let home = f.load_home();
    let other = f.app.relaunch(OTHER).unwrap();
    other.complete_test_document_load();
    assert_eq!(
        f.observe().1,
        json!([
            ["home", "load", null],
            ["home", "unload"],
            ["other", "load", null]
        ])
    );
    assert_eq!(
        f.services.try_iter().collect::<Vec<_>>(),
        [
            ("create", home.instance_id_string()),
            ("terminate", home.instance_id_string()),
            ("create", other.instance_id_string()),
        ]
    );
}

/// Settling a plugin flow that ends with the stack wakes its waiter, which relaunches to `PATH`:
/// after the stack was written and before anything else.
fn relaunch_as_the_stack_shrinks(
    app: &Arc<LxApp>,
) -> oneshot::Receiver<crate::lxapp::PluginFlowResult> {
    use crate::lxapp::{ActivePluginFlow, PluginFlowCarrier};
    use std::task::{Context, Wake, Waker};

    struct Relaunch(Arc<LxApp>);
    impl Wake for Relaunch {
        fn wake(self: Arc<Self>) {
            self.0.relaunch(PATH).unwrap();
        }
    }

    let (tx, mut rx) = oneshot::channel();
    *app.active_plugin_flow.lock().unwrap() = Some(ActivePluginFlow {
        flow_id: 1,
        plugin_id: "test".into(),
        carrier: PluginFlowCarrier::Stack { base_stack_len: 1 },
        opening: false,
        settle_tx: Some(tx),
    });
    let waker = Waker::from(Arc::new(Relaunch(app.clone())));
    assert!(
        std::pin::Pin::new(&mut rx)
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );
    rx
}

#[test]
fn page_startup_relaunch_skips_a_root_retired_before_setup() {
    let f = Fixture::new();
    let home = f.app.get_or_create_page(PATH);
    f.app.push_to_page_stack(&home).unwrap();
    let _flow = relaunch_as_the_stack_shrinks(&f.app);

    let landed = f.app.relaunch(OTHER).unwrap();
    assert_eq!(stack_paths(&f.app), [PATH]);
    assert_eq!(
        landed.instance_id(),
        f.app.current_page().unwrap().instance_id()
    );
    assert_eq!(f.creates.load(Ordering::SeqCst), 2);
}

#[test]
fn page_startup_push_reports_the_view_setup_error() {
    let f = Fixture::new();
    let home = f.app.get_or_create_page(PATH);
    f.app.push_to_page_stack(&home).unwrap();
    *f.host.native_create_error.lock().unwrap() = Some("cannot create the requested view".into());
    let Err(error) = home.navigate_to_url(OTHER, NavigationType::Forward) else {
        panic!("a failed view cannot open");
    };
    assert_eq!(error.code(), lingxia_error::code::INTERNAL);
    assert!(
        error
            .to_string()
            .contains("cannot create the requested view"),
        "{error}"
    );
    assert_eq!(stack_paths(&f.app), [PATH]);
}

#[test]
fn page_startup_a_relaunch_another_overtakes_settles_where_that_one_went() {
    let f = Fixture::new();
    f.app.create_page_for_entry(PATH);
    let (app, platform) = (f.app.clone(), f.app.platform.clone());
    f.app.platform.before("navigate", move || {
        // A second reLaunch arrives while the first is on its way to the platform; when the
        // first gets there, the page it would show is gone.
        app.relaunch(OTHER).unwrap();
        platform.fail(
            "navigate",
            lingxia_error::Error::internal("no page for that webtag"),
        );
    });
    let landed = f.app.relaunch(PATH);
    f.app.platform.succeed("navigate");
    let Ok(landed) = landed else {
        panic!("an overtaken reLaunch is not a failure")
    };
    assert_eq!(landed.path(), OTHER, "it lands where the later one went");
    assert_eq!(stack_paths(&f.app), [OTHER]);
}

#[test]
fn page_startup_a_push_a_relaunch_overtakes_is_cancelled_and_leaves_no_dead_page() {
    let f = Fixture::new();
    let home = f.app.create_page_for_entry(PATH);
    let app = f.app.clone();
    f.app.platform.before("navigate", move || {
        // The reLaunch retired the pushed page; the platform still says yes to the push it
        // retired. Then the push's own answer comes back refused.
        app.relaunch(PATH).unwrap();
        app.platform.fail(
            "navigate",
            lingxia_error::Error::internal("no page for that webtag"),
        );
    });
    let pushed = home.navigate_to_url(OTHER, crate::page::NavigationType::Forward);
    f.app.platform.succeed("navigate");
    let Err(cancelled) = pushed else {
        panic!("a push a reLaunch overtook never showed, so it did not open")
    };
    assert_eq!(cancelled.code(), lingxia_error::code::ABORT, "{cancelled}");
    assert_eq!(
        stack_paths(&f.app),
        [PATH],
        "the retired push is off the stack"
    );
}

#[test]
fn page_startup_two_resets_to_one_page_leave_the_later_ones_page_up() {
    let f = Fixture::new();
    f.app.create_page_for_entry(OTHER);
    let (app, platform) = (f.app.clone(), f.app.platform.clone());
    f.app.platform.before("navigate", move || {
        app.relaunch(PATH).unwrap();
        platform.fail(
            "navigate",
            lingxia_error::Error::internal("no page for that webtag"),
        );
    });
    let landed = f.app.relaunch(PATH);
    f.app.platform.succeed("navigate");
    let Ok(landed) = landed else {
        panic!("an overtaken reLaunch is not a failure")
    };
    let current = f
        .app
        .current_page()
        .expect("the later reset's page stays up");
    assert_eq!(landed.instance_id_string(), current.instance_id_string());
    assert_eq!(stack_paths(&f.app), [PATH]);
}

#[test]
fn page_startup_a_navigation_the_platform_refuses_still_fails() {
    let f = Fixture::new();
    f.app.create_page_for_entry(PATH);
    f.app.platform.fail(
        "navigate",
        lingxia_error::Error::internal("the platform refused"),
    );
    let refused = f.app.relaunch(OTHER);
    f.app.platform.succeed("navigate");
    assert!(
        refused.is_err(),
        "nothing overtook it, so the refusal stands"
    );
}

#[test]
fn page_startup_same_page_replace_creates_fresh_instance_and_unloads_old() {
    let _host = crate::headless_views();
    let f = Fixture::with_script(format!(
        "globalThis.__seq = 0; \
         globalThis.__testLog = []; \
         __registerPage({PATH:?}, {{ \
           data: {{ count: 0, label: 'initial' }}, \
           onLoad(params) {{ \
             if (!this.__inst) this.__inst = ++globalThis.__seq; \
             globalThis.__testLog.push({{ \
               event: 'load', \
               inst: this.__inst, \
               initialCount: this.data.count, \
               initialLabel: this.data.label, \
               step: params && params.step \
             }}); \
             this.setData({{ count: 42, label: 'mutated-' + (params && params.step) }}); \
           }}, \
           onUnload() {{ \
             globalThis.__testLog.push({{ event: 'unload', inst: this.__inst }}); \
           }} \
         }}); \
         __registerPage({OTHER:?}, {{ data: {{}} }});"
    ));

    let settle_loads = |after: usize| {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while f.host.html_loads.load(Ordering::SeqCst) <= after
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        f.host.html_loads.load(Ordering::SeqCst)
    };

    let first = f.app.create_page_for_entry(&format!("{PATH}?step=1"));
    let loads = settle_loads(0);
    f.app.push_to_page_stack(&first).unwrap();
    first.dispatch_lifecycle_event(crate::PageLifecycleEvent::OnLoad);
    first.complete_test_document_load();

    let (snaps, log) = f.observe();
    assert_eq!(
        snaps[&first.instance_id_string()]["state"],
        json!({ "count": 42, "label": "mutated-1" })
    );
    assert_eq!(
        log,
        json!([
            { "event": "load", "inst": 1, "initialCount": 0, "initialLabel": "initial", "step": "1" }
        ])
    );
    assert!(first.accepts_view_state_patches());
    assert!(!first.document_is_departing());

    // First same-page replace: mints a new instance, unloads the old one, and
    // marks the retired document departing so nothing can patch it.
    let second = first
        .navigate_to_url(
            &format!("{PATH}?step=2"),
            crate::page::NavigationType::Replace,
        )
        .unwrap();
    let loads = settle_loads(loads);
    assert_ne!(second.instance_id(), first.instance_id());
    assert_eq!(f.app.get_page_stack(), vec![second.instance_id_string()]);
    assert!(
        !first.accepts_view_state_patches(),
        "retired WebView document must reject view state patches"
    );
    assert!(first.document_is_departing());

    second.complete_test_document_load();
    let (snaps, log) = f.observe();
    assert_eq!(
        snaps[&second.instance_id_string()]["state"],
        json!({ "count": 42, "label": "mutated-2" })
    );
    assert_eq!(
        log,
        json!([
            { "event": "load", "inst": 1, "initialCount": 0, "initialLabel": "initial", "step": "1" },
            { "event": "unload", "inst": 1 },
            { "event": "load", "inst": 2, "initialCount": 0, "initialLabel": "initial", "step": "2" }
        ])
    );

    // Second consecutive same-page replace inside the 500ms reset window:
    // even if the off-stack instance is adopted, flush_page_reset rebuilds its
    // Logic service and document fresh before the new onLoad runs.
    let third = second
        .navigate_to_url(
            &format!("{PATH}?step=3"),
            crate::page::NavigationType::Replace,
        )
        .unwrap();
    let _loads = settle_loads(loads);
    assert_ne!(third.instance_id(), second.instance_id());
    assert_eq!(f.app.get_page_stack(), vec![third.instance_id_string()]);
    assert!(!second.accepts_view_state_patches());
    assert!(second.document_is_departing());

    third.complete_test_document_load();
    let (snaps, log) = f.observe();
    assert_eq!(
        snaps[&third.instance_id_string()]["state"],
        json!({ "count": 42, "label": "mutated-3" })
    );
    assert_eq!(
        log,
        json!([
            { "event": "load", "inst": 1, "initialCount": 0, "initialLabel": "initial", "step": "1" },
            { "event": "unload", "inst": 1 },
            { "event": "load", "inst": 2, "initialCount": 0, "initialLabel": "initial", "step": "2" },
            { "event": "unload", "inst": 2 },
            { "event": "load", "inst": 3, "initialCount": 0, "initialLabel": "initial", "step": "3" }
        ])
    );
}

#[test]
fn page_startup_same_page_replace_respects_nav_queue_order() {
    let _host = crate::headless_views();
    let f = Fixture::new();
    let first = f.app.create_page_for_entry(PATH);
    f.app.push_to_page_stack(&first).unwrap();

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let queue = &f.app.nav_queue;
    let crate::nav_queue::Admission::Run(mut push_ticket) = queue.admit("push:other") else {
        panic!("expected push ticket");
    };
    let crate::nav_queue::Admission::Run(mut replace_ticket) = queue.admit("replace:other?step=2")
    else {
        panic!("expected replace ticket");
    };

    rt.block_on(async {
        push_ticket.turn().await;
        assert!(
            tokio::time::timeout(Duration::from_millis(20), replace_ticket.turn())
                .await
                .is_err(),
            "same-page replace must wait while an earlier move is pending"
        );
    });

    let pushed = first
        .navigate_to_url(OTHER, crate::page::NavigationType::Forward)
        .unwrap();
    let pushed_id = pushed.instance_id_string();
    assert_eq!(
        f.app.get_page_stack(),
        vec![first.instance_id_string(), pushed_id.clone()]
    );
    drop(push_ticket);

    rt.block_on(async {
        tokio::time::timeout(Duration::from_secs(1), replace_ticket.turn())
            .await
            .expect("replace runs once the pending move finishes");
    });
    let replaced = pushed
        .navigate_to_url(
            &format!("{OTHER}?step=2"),
            crate::page::NavigationType::Replace,
        )
        .unwrap();
    assert_ne!(replaced.instance_id_string(), pushed_id);
    assert_eq!(
        f.app.get_page_stack(),
        vec![first.instance_id_string(), replaced.instance_id_string()]
    );
    drop(replace_ticket);
}

/// `lxdev test` reaches pages through `__lxPageStack`/`__lxGetPage` and calls their actions
/// through `svc.actions`; a product build has none of them.
#[test]
fn page_test_hooks_exist_only_in_dev_builds() {
    let _host = crate::headless_views();
    let f = Fixture::with_script(format!(
        "globalThis.__testLog = []; \
         __registerPage({PATH:?}, {{ \
           data: {{}}, \
           actions: {{ ping() {{ return 'pong'; }} }}, \
           onLoad() {{ \
             const actions = this.actions; \
             globalThis.__testLog.push([typeof globalThis.__lxPageStack, typeof globalThis.__lxGetPage]); \
             globalThis.__testLog.push(actions === undefined ? 'none' : {{ \
               ping: actions.ping(), \
               frozen: Object.isFrozen(actions), \
               enumerable: Object.keys(this).includes('actions') \
             }}); \
           }} \
         }}); \
         __registerPage({OTHER:?}, {{ data: {{}} }});"
    ));
    let page = f.app.create_page_for_entry(PATH);
    f.app.push_to_page_stack(&page).unwrap();
    page.dispatch_lifecycle_event(crate::PageLifecycleEvent::OnLoad);
    page.complete_test_document_load();
    let (_, log) = f.observe();
    let expected = if cfg!(feature = "dev") {
        json!([
            ["function", "function"],
            { "ping": "pong", "frozen": true, "enumerable": false }
        ])
    } else {
        json!([["undefined", "undefined"], "none"])
    };
    assert_eq!(log, expected);
    assert!(!include_str!("scripts/Page.js").contains(r#"(pageSvc, "actions""#));
}

#[test]
fn page_startup_a_float_enters_the_layout_once_the_platform_has_its_page() {
    use crate::{PageSurfaceRequest, PageSurfaceTarget, PageTarget};
    let _window = crate::lxapp::host_class::simulate(crate::lxapp::host_class::HostClass::Desktop);
    let f = Fixture::on_screen();
    let float = |id: &str| {
        PageSurfaceRequest::new(id, PageSurfaceTarget::Page(PageTarget::Path(OTHER.into())))
            .role(lingxia_surface::Role::Float)
    };
    let (seen_tx, seen) = mpsc::channel();
    let app = f.app.clone();
    f.app.platform.before("present_surface", move || {
        // A window resize commits the layout while the float's page is being built.
        app.commit_shell_surface_layout();
        seen_tx.send(app.presented_floats()).unwrap();
    });
    let id = format!("float-{}", f.app.appid);
    f.app.open_surface(float(&id)).unwrap();
    let meanwhile = seen.recv().unwrap();
    assert!(
        !meanwhile.contains(&id),
        "no window shows it yet: {meanwhile:?}"
    );
    assert!(f.app.presented_floats().contains(&id), "then it is shown");

    let failed = format!("failed-{}", f.app.appid);
    let app = f.app.clone();
    f.app.platform.before("present_surface", move || {
        app.commit_shell_surface_layout();
    });
    f.app.platform.fail(
        "present_surface",
        lingxia_error::Error::internal("no window"),
    );
    assert!(f.app.open_surface(float(&failed)).is_err());
    assert_eq!(f.app.presented_floats(), std::slice::from_ref(&id));
    f.app.close_surface(&id, "programmatic").unwrap();
    assert!(f.app.presented_floats().is_empty(), "the layout moves on");
}

/// Two lxapps on one desktop, and the floats `home` opens there.
struct Desktop {
    home: Fixture,
    other: Fixture,
    host: crate::lxapp::host_class::Simulated,
}

impl Desktop {
    fn new() -> Self {
        let host = crate::lxapp::host_class::simulate(crate::lxapp::host_class::HostClass::Desktop);
        Self {
            home: Fixture::on_screen(),
            other: Fixture::on_screen(),
            host,
        }
    }

    fn request(&self, name: &str) -> crate::PageSurfaceRequest {
        let page = crate::PageSurfaceTarget::Page(crate::PageTarget::Path(OTHER.into()));
        crate::PageSurfaceRequest::new(format!("{name}-{}", self.home.app.appid), page)
            .role(lingxia_surface::Role::Float)
    }

    fn float(&self, name: &str) -> String {
        self.home.app.open_surface(self.request(name)).unwrap().id
    }

    fn cover(&self) -> String {
        let (request, chrome) = (self.request("cover"), crate::WindowChrome::Full);
        let opened = self.home.app.open_host_page_surface(
            request,
            chrome,
            crate::lxapp::PageServiceCreator::Runtime,
        );
        opened.unwrap().id
    }

    fn shows(&self, ids: &[&String]) -> Vec<bool> {
        let plan = self.home.app.surface_derived_layout().unwrap();
        let visible = |id: &&String| plan.floats.iter().find(|it| it.id == **id).unwrap().visible;
        ids.iter().map(visible).collect()
    }

    fn close(&self, ids: &[&String]) {
        for id in ids {
            self.home.app.close_surface(id, "programmatic").unwrap();
        }
    }
}

#[test]
fn page_startup_only_the_surfaces_that_left_with_the_host_return() {
    use crate::{CloseReason, PageInstanceEvent};
    let desktop = Desktop::new();
    let app = &desktop.home.app;
    app.push_to_page_stack(&app.get_page(PATH).unwrap())
        .unwrap();
    app.set_active_main();
    let float = desktop.float("page");
    let hidden = desktop.float("hidden");
    let cover = desktop.cover();
    let show = |id: &str| {
        let page = app.surface_page(id).unwrap();
        app.notify_page_instance(&page.instance_id(), PageInstanceEvent::Mounted)
            .unwrap();
        app.notify_page_instance(&page.instance_id(), PageInstanceEvent::Visible)
            .unwrap();
        page
    };
    let hide = |page: &PageInstance| {
        let event = PageInstanceEvent::Hidden {
            reason: CloseReason::Programmatic,
        };
        app.notify_page_instance(&page.instance_id(), event)
            .unwrap();
    };
    let (first, second, top) = (show(&float), show(&hidden), show(&cover));
    hide(&second);
    app.move_pages_with_host(false, true);
    app.move_pages_with_host(false, true);
    assert!(!first.is_visible() && !second.is_visible() && !top.is_visible());
    hide(&first);
    app.move_pages_with_host(true, true);
    assert!(!first.is_visible() && !second.is_visible() && top.is_visible());

    show(&float);
    app.move_pages_with_host(false, true);
    desktop.other.app.set_active_main();
    app.move_pages_with_host(true, false);
    assert!(!first.is_visible() && top.is_visible());
    app.move_pages_with_host(false, false);
    assert!(!top.is_visible());
    app.set_active_main();
    app.move_pages_with_host(true, true);
    assert!(!first.is_visible() && top.is_visible());
    desktop.close(&[&float, &hidden, &cover]);
}

#[test]
fn page_startup_another_lxapp_in_front_hides_a_page_s_float_and_not_the_hosts() {
    use crate::lxapp::host_class::HostClass;
    let desktop = Desktop::new();
    desktop.home.app.set_active_main();
    let (float, cover) = (desktop.float("page"), desktop.cover());
    let ids = [&float, &cover];
    assert_eq!(desktop.shows(&ids), [true, true]);
    desktop.other.app.set_active_main();
    assert_eq!(desktop.shows(&ids), [false, true]);

    // The Runner shows a phone now, whose graph need not follow the lxapp in front.
    desktop.host.becomes(HostClass::Mobile);
    desktop.home.app.commit_shell_surface_layout();
    assert_eq!(desktop.shows(&ids), [true, true]);
    desktop.host.becomes(HostClass::Desktop);
    desktop.home.app.commit_shell_surface_layout();
    assert_eq!(desktop.shows(&ids), [false, true]);

    desktop.home.app.set_active_main();
    assert_eq!(desktop.shows(&ids), [true, true]);
    desktop.close(&ids);
}

#[test]
fn page_startup_what_a_cover_of_home_opens_shows_over_another_lxapp() {
    let desktop = Desktop::new();
    desktop.home.app.set_active_main();
    let draft = desktop.float("draft");
    desktop.other.app.set_active_main();
    let cover = desktop.cover();
    let confirm = desktop.float("confirm");
    let ids = [&draft, &cover, &confirm];
    assert_eq!(desktop.shows(&ids), [false, true, true]);
    desktop.close(&[&cover]);
    let ids = [&draft, &confirm];
    assert_eq!(desktop.shows(&ids), [false, false]);
    desktop.home.app.set_active_main();
    assert_eq!(desktop.shows(&ids), [true, true]);
    desktop.close(&[&draft, &confirm]);
}

#[test]
fn page_startup_a_float_shows_while_its_lxapp_has_a_window_of_its_own() {
    let desktop = Desktop::new();
    desktop.other.app.set_active_main();
    let mut request = desktop.request("window").role(lingxia_surface::Role::Main);
    request.kind = crate::SurfaceKind::Window;
    let app = &desktop.home.app;
    let window = app.open_surface(request).unwrap().id;
    let float = desktop.float("confirm");
    let shows = || desktop.shows(&[&float]) == [true];
    assert!(shows());
    app.hide_surface(&window).unwrap();
    assert!(!shows());
    app.show_surface(&window).unwrap();
    assert!(shows());
    desktop.close(&[&window]);
    assert!(!shows());
    desktop.close(&[&float]);
}

#[test]
fn page_startup_only_the_runtimes_own_float_covers_the_whole_window() {
    use crate::lxapp::host_class::HostClass;
    use crate::{PageSurfaceRequest, PageSurfaceTarget, PageTarget, WindowChrome};
    let _window = crate::lxapp::host_class::simulate(crate::lxapp::host_class::HostClass::Desktop);
    let f = Fixture::on_screen();
    let request = |name: &str| {
        PageSurfaceRequest::new(
            format!("{name}-{}", f.app.appid),
            PageSurfaceTarget::Page(PageTarget::Path(OTHER.into())),
        )
        .role(lingxia_surface::Role::Float)
    };
    let strip = |id: &str, host| {
        let state = f.app.state.lock().unwrap();
        let surfaces = state.surfaces.lock().unwrap();
        surfaces[id].keeps_drag_strip(host)
    };

    let asked = f
        .app
        .open_surface_with_chrome(request("page"), WindowChrome::Full)
        .unwrap();
    assert_eq!(asked.chrome, WindowChrome::System);
    assert!(!strip(&asked.id, HostClass::Desktop));

    let cover = f
        .app
        .open_host_page_surface(
            request("cover"),
            WindowChrome::Full,
            crate::lxapp::PageServiceCreator::Runtime,
        )
        .unwrap();
    assert_eq!(cover.chrome, WindowChrome::Full);
    assert!(strip(&cover.id, HostClass::Desktop), "over the title bar");
    assert!(!strip(&cover.id, HostClass::Mobile), "a phone has none");
    for id in [&cover.id, &asked.id] {
        f.app.close_surface(id, "programmatic").unwrap();
    }
}

#[test]
fn page_startup_a_window_keeps_its_caption_where_the_host_draws_no_full_chrome() {
    use crate::WindowChrome;
    use lingxia_platform::traits::prelude::*;
    let _window = crate::lxapp::host_class::simulate(crate::lxapp::host_class::HostClass::Desktop);
    for (full_chrome, expected) in [(true, WindowChrome::Full), (false, WindowChrome::System)] {
        let host = lingxia_platform::Platform::desktop();
        let mut caps = host.capabilities();
        caps.desktop.as_mut().unwrap().full_chrome = full_chrome;
        let f = Fixture::start_on(
            format!(
                "__registerApp({{}}); __registerPage({PATH:?}, {{}}); __registerPage({OTHER:?}, {{}});"
            ),
            false,
            host.with_capabilities(caps),
        );
        f.app.config().logic = Some(LxAppLogicEntry::Enabled(false));
        f.app.config().pages = [("home", PATH), ("other", OTHER)]
            .map(|(name, path)| LxAppPageEntry {
                name: name.into(),
                path: path.into(),
            })
            .into();
        f.app.set_status(LxAppSessionStatus::Opened);
        f.app.create_page_for_entry(PATH);
        let request = surface_request(&f.app, crate::SurfaceKind::Window);
        let window = f
            .app
            .open_surface_with_chrome(request, WindowChrome::Full)
            .unwrap();
        assert_eq!(window.chrome, expected);
        f.app.close_surface(&window.id, "programmatic").unwrap();
    }
}
