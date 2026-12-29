//! The launcher's lifecycle rules reach only the sessions it started: home, warm closed apps and
//! a full pool of ordinary apps behave as without it.

use lingxia::{HostAddon, LogicLauncher};
use lxapp::LxAppDelegate;
use serde_json::json;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

const HOME: &str = "com.example.scope-home";
const WARM_WINDOW: Option<Duration> = Some(Duration::from_secs(1800));
const LONG: Duration = Duration::from_secs(10);

static LAUNCHER: OnceLock<LogicLauncher> = OnceLock::new();

fn __lingxia_install_routes() {}

struct Addon;

impl HostAddon for Addon {
    fn install_logic_launcher(&self, launcher: LogicLauncher) {
        let _ = LAUNCHER.set(launcher);
    }
}

struct Packages(tempfile::TempDir);

impl Packages {
    fn package(&self, appid: &str, logic: bool) -> PathBuf {
        let dir = self.0.path().join(appid);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("logic.js"),
            "globalThis.__registerApp({ onLaunch() { globalThis.launched = true; } });",
        )
        .unwrap();
        let manifest = json!({
            "minRuntime": env!("CARGO_PKG_VERSION"),
            "appId": appid,
            "version": "1.0.0",
            "logic": logic,
            "pages": [{ "name": "home", "path": "pages/home/index" }],
        });
        std::fs::write(dir.join("lxapp.json"), manifest.to_string()).unwrap();
        dir
    }
}

fn app(appid: &str) -> Arc<lingxia::LxApp> {
    lxapp::try_get(appid).unwrap_or_else(|| panic!("{appid} is not live"))
}

async fn logic_answers(appid: &str) -> bool {
    app(appid).eval_logic("1 + 1".into()).await.ok() == Some(json!(2))
}

fn user_opens(appid: &str) -> lingxia::Result<()> {
    let app = lxapp::open_lxapp(appid, lxapp::LxAppStartupOptions::new(""))?;
    let session = app.session_id();
    app.on_lxapp_opened(String::new(), session);
    Ok(())
}

fn user_closes(appid: &str) {
    let app = app(appid);
    let session = app.session_id();
    app.on_lxapp_closed(session);
}

fn launcher() -> &'static LogicLauncher {
    LAUNCHER.get().expect("the addon got its launcher")
}

#[tokio::test(flavor = "multi_thread")]
async fn the_launcher_leaves_ordinary_apps_alone() {
    lxapp::set_num_workers(4);
    lingxia::register_host_addon(Box::new(Addon));
    let store = lingxia::test_store!().home(HOME);
    let packages = Packages(tempfile::tempdir().unwrap());
    let platform = store.platform();
    let no_window = || lingxia::Error::internal("no window");

    // (a) Home's Logic, started at launch and never shown: an open that fails after it began
    // (the platform cannot show it) starts no timer, and the Logic lives on.
    store.stage(packages.package(HOME, true)).unwrap();
    store.start_logic(HOME).unwrap();
    tokio::time::timeout(LONG, app(HOME).wait_launch_settled())
        .await
        .unwrap();
    platform.fail("show_lxapp", no_window());
    let shows = platform.calls_to("show_lxapp").len();
    assert!(lxapp::open_lxapp(HOME, lxapp::LxAppStartupOptions::new("")).is_err());
    platform.succeed("show_lxapp");
    assert_eq!(
        platform.calls_to("show_lxapp").len(),
        shows + 1,
        "the open reached the show"
    );
    assert_eq!(store.pending_destroy(HOME), None);
    assert!(logic_answers(HOME).await);

    // (b) A warm closed app's destroy keeps its deadline through a refused open, an open the
    // platform fails, and a launch, which leases its running Logic and changes nothing else.
    store
        .stage(packages.package("com.example.w1", true))
        .unwrap();
    user_opens("com.example.w1").unwrap();
    user_closes("com.example.w1");
    assert_eq!(store.pending_destroy("com.example.w1"), WARM_WINDOW);
    let deadline = store.pending_destroy_deadline("com.example.w1");
    store.open_refused("com.example.w1");
    assert_eq!(store.pending_destroy_deadline("com.example.w1"), deadline);
    platform.fail("show_lxapp", no_window());
    assert!(lxapp::open_lxapp("com.example.w1", lxapp::LxAppStartupOptions::new("")).is_err());
    platform.succeed("show_lxapp");
    assert_eq!(store.pending_destroy_deadline("com.example.w1"), deadline);
    let lease = launcher().launch("com.example.w1", LONG).await.unwrap();
    assert!(lease.is_live());
    assert!(
        !store.preempt("com.example.w1"),
        "a launch does not make it launcher-started"
    );
    drop(lease);
    assert_eq!(store.pending_destroy_deadline("com.example.w1"), deadline);
    assert!(logic_answers("com.example.w1").await);

    // A launcher-started session the host shows directly (not through `open_lxapp`): its idle
    // timer is cancelled and it is an ordinary app from then on.
    store
        .stage(packages.package("com.example.t", true))
        .unwrap();
    drop(launcher().launch("com.example.t", LONG).await.unwrap());
    assert_eq!(
        store.pending_destroy("com.example.t"),
        Some(Duration::from_secs(60))
    );
    let shown = app("com.example.t");
    let session = shown.session_id();
    shown.on_lxapp_opened(String::new(), session);
    assert_eq!(store.pending_destroy("com.example.t"), None);
    assert!(!store.preempt("com.example.t"));
    user_closes("com.example.t");
    assert_eq!(store.pending_destroy("com.example.t"), WARM_WINDOW);

    // (c) A full pool: a user open ends the launcher-started session and no ordinary app.
    store
        .stage(packages.package("com.example.l", true))
        .unwrap();
    let l_lease = launcher().launch("com.example.l", LONG).await.unwrap();
    store
        .stage(packages.package("com.example.w3", true))
        .unwrap();
    user_opens("com.example.w3").unwrap();
    assert!(!l_lease.is_live());
    assert!(lxapp::try_get("com.example.l").is_none());
    for appid in [HOME, "com.example.w1", "com.example.t", "com.example.w3"] {
        assert!(logic_answers(appid).await, "{appid}");
    }
    assert_eq!(store.pending_destroy_deadline("com.example.w1"), deadline);
    user_closes("com.example.w3");

    // (c) With only ordinary apps left, the open fails E_QUOTA as before and ends none of them.
    store
        .stage(packages.package("com.example.w4", true))
        .unwrap();
    let full = user_opens("com.example.w4").unwrap_err();
    assert_eq!(full.code(), "E_QUOTA", "{full:?}");
    for appid in [HOME, "com.example.w1", "com.example.t", "com.example.w3"] {
        assert!(logic_answers(appid).await, "{appid}");
    }
    assert_eq!(store.pending_destroy_deadline("com.example.w1"), deadline);

    // (d) A launcher-started session an open reached first is not preempted.
    let _ = lxapp::terminate_lxapp("com.example.w3").unwrap().await;
    store
        .stage(packages.package("com.example.v", true))
        .unwrap();
    let v_lease = launcher().launch("com.example.v", LONG).await.unwrap();
    assert!(store.begin_open("com.example.v"));
    assert!(!store.preempt("com.example.v"));
    assert!(v_lease.is_live());
    assert!(logic_answers("com.example.v").await);

    // A launch whose Logic fails to start in its worker leaves no session, and its worker is
    // free: with the pool otherwise full, an ordinary open then succeeds.
    let _ = lxapp::terminate_lxapp("com.example.t").unwrap().await;
    store
        .stage(packages.package("com.example.broken", true))
        .unwrap();
    store.fail_next_logic_start("com.example.broken");
    let failed = launcher()
        .launch("com.example.broken", LONG)
        .await
        .unwrap_err();
    assert_eq!(failed.code(), "E_INVALID_STATE", "{failed:?}");
    assert!(lxapp::try_get("com.example.broken").is_none());
    store
        .stage(packages.package("com.example.w5", true))
        .unwrap();
    user_opens("com.example.w5").unwrap();
    assert!(logic_answers("com.example.w5").await);

    // A launch that cannot start Logic leaves no session behind.
    store
        .stage(packages.package("com.example.nologic", false))
        .unwrap();
    let refused = launcher()
        .launch("com.example.nologic", LONG)
        .await
        .unwrap_err();
    assert_eq!(refused.code(), "E_NOT_SUPPORTED", "{refused:?}");
    assert!(lxapp::try_get("com.example.nologic").is_none());

    // Low memory ends an unleased launcher-started session in addition to the usual eviction:
    // the least recent app on the stack goes too; a warm closed app and home stay.
    drop(v_lease);
    let _ = lxapp::terminate_lxapp("com.example.v").unwrap().await;
    store
        .stage(packages.package("com.example.u", true))
        .unwrap();
    drop(launcher().launch("com.example.u", LONG).await.unwrap());
    lxapp::on_low_memory();
    assert!(lxapp::try_get("com.example.u").is_none());
    assert!(lxapp::try_get("com.example.w5").is_none());
    for appid in [HOME, "com.example.w1"] {
        assert!(logic_answers(appid).await, "{appid}");
    }
    assert_eq!(store.pending_destroy_deadline("com.example.w1"), deadline);

    // A lease does not keep an app on the stack from low memory.
    store
        .stage(packages.package("com.example.w6", true))
        .unwrap();
    user_opens("com.example.w6").unwrap();
    let w6_lease = launcher().launch("com.example.w6", LONG).await.unwrap();
    lxapp::on_low_memory();
    assert!(!w6_lease.is_live());
    assert!(lxapp::try_get("com.example.w6").is_none());
    assert!(logic_answers("com.example.w1").await);

    // (b) Admission refuses the open before the session is ensured: the deadline stands.
    // Last, since only a drain lifts the barrier.
    lxapp::block_lxapp_admission(Vec::new()).unwrap();
    assert!(user_opens("com.example.w1").is_err());
    assert_eq!(store.pending_destroy_deadline("com.example.w1"), deadline);
}
