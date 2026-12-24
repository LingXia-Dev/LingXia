//! Drive production page creation and the production Logic message handler
//! against a native UI substitute with an adversarial, repeatable schedule.

use super::*;
use crate::appservice::LxAppWorkers;
use crate::lxapp::{
    AppSessionClass,
    config::{LxAppLogicEntry, LxAppPageEntry},
};
use crate::page::startup_test_host::{Registration, TestHost};
use crate::page::{PageInstance, PageWebViewAwait};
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

    /// The app is open on `PATH` and may open `OTHER` in a surface. It has no Logic, whose
    /// source a synthetic app cannot give a surface's page.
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
        let root = tempfile::tempdir().unwrap();
        let platform = Arc::new(
            lingxia_platform::Platform::new(
                root.path().join("data").display().to_string(),
                root.path().join("cache").display().to_string(),
                "en-US".to_string(),
            )
            .unwrap(),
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
                ctx.eval::<()>(Source::from_bytes(script)).unwrap();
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
                    if matches!(&message, ServiceMessage::CreatePage { .. }) {
                        worker_creates.fetch_add(1, Ordering::SeqCst);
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
            _registration: registration,
            _root: root,
        }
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
            isolated,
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
fn page_startup_failed_logic_cannot_reload_html_without_a_service() {
    let f = Fixture::new();
    // Real JS registration failure, not a synthesized setup error.
    let page = f.app.get_or_create_page("pages/missing.html");
    assert!(f.host.outcomes.lock().unwrap()[0].is_err());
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

#[test]
fn page_startup_isolated_failure_closes_its_hosting_surface() {
    use crate::lxapp::SurfaceRecord;
    use lingxia_platform::traits::ui::{SurfaceContentKind, SurfaceKind, WindowChrome};

    let f = Fixture::new();
    let page = f.pending_page(true);
    let surface = SurfaceRecord {
        chrome: WindowChrome::default(),
        owner_page_instance_id: Some("owner".to_string()),
        content_page_instance_id: Some(page.instance_id_string()),
        content: SurfaceContentKind::Page,
        target: PATH.to_string(),
        kind: SurfaceKind::Overlay,
        role: lingxia_surface::Role::Float,
        covers_window: false,
        url_callback: false,
        ephemeral_web_data: false,
        #[cfg(feature = "webview")]
        _document: None,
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

/// Tests that open floats share the process's one window layout.
static WINDOW: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn page_startup_a_float_enters_the_layout_once_the_platform_has_its_page() {
    use crate::{PageSurfaceRequest, PageSurfaceTarget, PageTarget};
    let _alone = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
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
    _alone: std::sync::MutexGuard<'static, ()>,
}

impl Desktop {
    fn new() -> Self {
        let alone = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
        let host = crate::lxapp::host_class::simulate(crate::lxapp::host_class::HostClass::Desktop);
        Self {
            home: Fixture::on_screen(),
            other: Fixture::on_screen(),
            host,
            _alone: alone,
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
        let opened = self.home.app.open_lxapp_owned_page_surface(request, chrome);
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
    let login = desktop
        .home
        .app
        .open_url_callback_surface(
            "https://app.example.com/callback",
            crate::PageSurfaceRequest::new(
                format!("login-{}", desktop.home.app.appid),
                crate::PageSurfaceTarget::Url("https://login.example.com/".into()),
            )
            .role(lingxia_surface::Role::Float),
        )
        .unwrap();
    let ids = [&draft, &cover, &confirm, &login.surface().id];
    assert_eq!(desktop.shows(&ids), [false, true, true, true]);
    desktop.close(&[&cover]);
    let ids = [&draft, &confirm, &login.surface().id];
    assert_eq!(desktop.shows(&ids), [false, false, false]);
    desktop.home.app.set_active_main();
    assert_eq!(desktop.shows(&ids), [true, true, true]);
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
    let _alone = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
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
        .open_lxapp_owned_page_surface(request("cover"), WindowChrome::Full)
        .unwrap();
    assert_eq!(cover.chrome, WindowChrome::Full);
    assert!(strip(&cover.id, HostClass::Desktop), "over the title bar");
    assert!(!strip(&cover.id, HostClass::Mobile), "a phone has none");
    for id in [&cover.id, &asked.id] {
        f.app.close_surface(id, "programmatic").unwrap();
    }
}
