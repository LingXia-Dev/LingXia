//! One lxapp's Logic calls a function another kept, and a host addon runs Logic with no page.
//!
//! One test: the scenarios share the process's four Logic workers and its runtime manager, so
//! they run in order and each ends the sessions it started.

use lingxia::{
    CancellationToken, HostAddon, LogicCallError, LogicFunction, LogicLauncher, LogicLease,
};
use lxapp::LxAppDelegate;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const HOME: &str = "com.example.logic-home";
const SHORT: Duration = Duration::from_millis(300);
const LONG: Duration = Duration::from_secs(10);

static PROVIDED: Mutex<Option<HashMap<String, LogicFunction>>> = Mutex::new(None);
static LAUNCHER: OnceLock<LogicLauncher> = OnceLock::new();

fn provided(name: &str) -> Option<LogicFunction> {
    PROVIDED.lock().unwrap().as_ref()?.get(name).cloned()
}

#[lingxia::native("t.provide")]
async fn provide(name: String, run: lingxia::LogicFunction) {
    assert!(
        name.starts_with(run.provider()),
        "{name} from {}",
        run.provider()
    );
    PROVIDED
        .lock()
        .unwrap()
        .get_or_insert_default()
        .insert(name, run);
}

#[derive(serde::Deserialize)]
struct Call {
    name: String,
    args: Vec<Value>,
}

/// What a page's Logic gets back from calling another lxapp's function.
#[lingxia::native("t.call")]
async fn call_route(input: Call) -> Value {
    let Some(function) = provided(&input.name) else {
        return json!({ "error": "unknown" });
    };
    match function
        .call(input.args, CancellationToken::new(), LONG)
        .await
    {
        Ok(value) => json!({ "ok": value }),
        Err(error) => json!({ "error": error.code() }),
    }
}

fn __lingxia_install_routes() {
    use lingxia::host::{RouteAudience::*, register_host_entry};
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        register_host_entry(__lingxia_route_provide("t", "provide", AppSessionOnly));
        register_host_entry(__lingxia_route_call_route("t", "call", AppSessionOnly));
    });
}

struct Addon;

impl HostAddon for Addon {
    fn install_logic_launcher(&self, launcher: LogicLauncher) {
        let _ = LAUNCHER.set(launcher);
    }
}

const LOGIC: &str = r#"
const me = "__APPID__";
globalThis.launches = 0;
globalThis.asked = [];
globalThis.aborted = false;
globalThis.errors = [];
globalThis.kept = (x) => ({ kept: me, x });
const provide = (name, fn) => __lingxiaNative.invoke("t.provide", me + "." + name, undefined, fn);
globalThis.__registerApp({
  async onLaunch(options) {
    globalThis.launches += 1;
    globalThis.launchOptions = options;
    if (me.includes("slow")) await new Promise((resolve) => setTimeout(resolve, 1000));
    await provide("echo", async (...args) => { args.pop(); return { from: me, args }; });
    await provide("throws", () => { throw new Error("bad input"); });
    await provide("notJson", () => () => 1);
    await provide("slow", (ms, signal) => new Promise((resolve, reject) => {
      const timer = setTimeout(() => resolve("done"), ms);
      signal.addEventListener("abort", () => {
        clearTimeout(timer);
        globalThis.aborted = true;
        reject(signal.reason);
      });
    }));
    await provide("relay", async (target) => ({
      via: me,
      answer: await __lingxiaNative.invoke("t.call", { name: target, args: [] }),
    }));
    // Bounded, so the worker a quarantine withholds comes back for later runs.
    await provide("hang", () => { const end = Date.now() + 4500; while (Date.now() < end) {} });
  },
  onOpen(request) { globalThis.asked.push(request); },
  onError(failure) { globalThis.errors.push(String(failure.error && failure.error.message)); },
});
"#;

struct Packages(tempfile::TempDir);

impl Packages {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn package(&self, appid: &str) -> PathBuf {
        let dir = self.0.path().join(appid);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("logic.js"), LOGIC.replace("__APPID__", appid)).unwrap();
        let manifest = json!({
            "minRuntime": env!("CARGO_PKG_VERSION"),
            "appId": appid,
            "version": "1.0.0",
            "logic": true,
            "pages": [{ "name": "home", "path": "pages/home/index" }],
        });
        std::fs::write(dir.join("lxapp.json"), manifest.to_string()).unwrap();
        dir
    }
}

fn app(appid: &str) -> Arc<lingxia::LxApp> {
    lxapp::try_get(appid).unwrap_or_else(|| panic!("{appid} is not live"))
}

async fn eval(appid: &str, script: &str) -> Value {
    app(appid).eval_logic(script.to_string()).await.unwrap()
}

/// Waits for `appid`'s onLaunch, which provides its functions.
async fn launched(appid: &str) {
    tokio::time::timeout(LONG, app(appid).wait_launch_settled())
        .await
        .unwrap();
}

async fn call(name: &str, args: Vec<Value>) -> Result<Value, LogicCallError> {
    let function = provided(name).unwrap_or_else(|| panic!("{name} was not provided"));
    function.call(args, CancellationToken::new(), LONG).await
}

async fn launch(appid: &str) -> lingxia::Result<LogicLease> {
    LAUNCHER
        .get()
        .expect("the addon got its launcher")
        .launch(appid, LONG)
        .await
}

/// The (index, generation) of the context slot a handle names.
fn slot(function: &LogicFunction) -> (usize, u32) {
    let debug = format!("{function:?}");
    let inner = debug
        .split("slot: (")
        .nth(1)
        .and_then(|rest| rest.split(')').next())
        .expect("slot in Debug");
    let (index, generation) = inner.split_once(", ").unwrap();
    (index.parse().unwrap(), generation.parse().unwrap())
}

/// Holds `kept` of `appid`'s Logic, as a first-party extension does.
async fn hold_kept(appid: &str) -> LogicFunction {
    let (held_tx, held_rx) = tokio::sync::oneshot::channel();
    app(appid)
        .run_in_logic(Box::new(move |ctx: rong::JSContext| {
            let kept: rong::JSFunc = ctx.global().get("kept").unwrap();
            let _ = held_tx.send(LogicFunction::hold(&ctx, kept).unwrap());
        }))
        .unwrap();
    held_rx.await.unwrap()
}

/// Polls `check` for up to 5 s.
async fn eventually(mut check: impl AsyncFnMut() -> bool) -> bool {
    for _ in 0..250 {
        if check().await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    false
}

fn user_opens(appid: &str, query: &str) {
    let app = lxapp::open_lxapp(appid, lxapp::LxAppStartupOptions::new(query)).unwrap();
    let session = app.session_id();
    app.on_lxapp_opened(String::new(), session);
}

fn user_closes(appid: &str) {
    let app = app(appid);
    let session = app.session_id();
    app.on_lxapp_closed(session);
}

#[tokio::test(flavor = "multi_thread")]
async fn logic_calls_and_windowless_logic() {
    lxapp::set_num_workers(4);
    lingxia::register_host_addon(Box::new(Addon));
    let store = lingxia::test_store!().home(HOME);
    let packages = Packages::new();

    // 1. B provides in onLaunch; A calls it with B open, and with B never opened.
    let a = store.install(packages.package("com.example.a")).unwrap();
    let b = store.install(packages.package("com.example.b")).unwrap();
    launched("com.example.a").await;
    launched("com.example.b").await;
    let answer = eval(
        "com.example.a",
        r#"__lingxiaNative.invoke("t.call", { name: "com.example.b.echo", args: [1, "two"] })"#,
    )
    .await;
    assert_eq!(
        answer,
        json!({ "ok": { "from": "com.example.b", "args": [1, "two"] } })
    );
    assert_eq!(
        call("com.example.b.throws", vec![]).await,
        Err(LogicCallError::Threw {
            code: "E_INTERNAL".into(),
            message: "Error: bad input".into()
        })
    );
    assert_eq!(
        call("com.example.b.notJson", vec![]).await,
        Err(LogicCallError::NotJson)
    );

    store.stage(packages.package("com.example.c")).unwrap();
    let c_lease = launch("com.example.c").await.unwrap();
    assert!(c_lease.is_live());
    assert_eq!(eval("com.example.c", "globalThis.launches").await, json!(1));
    assert_eq!(
        call("com.example.c.echo", vec![json!("x")]).await.unwrap(),
        json!({ "from": "com.example.c", "args": ["x"] })
    );

    // 3. A calls itself, and A→B→A.
    assert_eq!(
        eval(
            "com.example.a",
            r#"__lingxiaNative.invoke("t.call", { name: "com.example.a.echo", args: [] })"#,
        )
        .await,
        json!({ "ok": { "from": "com.example.a", "args": [] } })
    );
    assert_eq!(
        call("com.example.b.relay", vec![json!("com.example.a.echo")])
            .await
            .unwrap(),
        json!({
            "via": "com.example.b",
            "answer": { "ok": { "from": "com.example.a", "args": [] } },
        })
    );

    // 5. Cancel and timeout each abort the signal; the call returns at once either way, and
    // the aborted call's rejection never reaches App.onError.
    let slow = provided("com.example.b.slow").unwrap();
    let cancel = CancellationToken::new();
    let canceling = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        canceling.cancel();
    });
    let started = Instant::now();
    assert_eq!(
        slow.call(vec![json!(60_000)], cancel, LONG).await,
        Err(LogicCallError::Canceled)
    );
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(
        eventually(async || eval("com.example.b", "globalThis.aborted").await == json!(true)).await
    );
    eval("com.example.b", "globalThis.aborted = false").await;
    assert_eq!(
        slow.call(vec![json!(60_000)], CancellationToken::new(), SHORT)
            .await,
        Err(LogicCallError::Timeout)
    );
    assert!(
        eventually(async || eval("com.example.b", "globalThis.aborted").await == json!(true)).await
    );
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(eval("com.example.b", "globalThis.errors").await, json!([]));

    // 6. A handle dropped on another thread while its provider lives frees its slot for reuse.
    let first = hold_kept("com.example.b").await;
    let (index, generation) = slot(&first);
    std::thread::spawn(move || drop(first)).join().unwrap();
    let mut extra = Vec::new();
    let reused = eventually(async || {
        let next = hold_kept("com.example.b").await;
        let reused = slot(&next) == (index, generation.wrapping_add(1));
        extra.push(next);
        reused
    })
    .await;
    assert!(reused, "slot {index} was not freed");
    drop(extra);

    // A first-party extension holds a function of its own context; another lxapp calls it.
    let held = hold_kept("com.example.a").await;
    assert_eq!(held.provider(), "com.example.a");
    PROVIDED
        .lock()
        .unwrap()
        .get_or_insert_default()
        .insert("com.example.a.kept".into(), held);
    assert_eq!(
        eval(
            "com.example.c",
            r#"__lingxiaNative.invoke("t.call", { name: "com.example.a.kept", args: [7] })"#,
        )
        .await,
        json!({ "ok": { "kept": "com.example.a", "x": 7 } })
    );

    // 2. A cold restart on the same instance ends the old functions; the new onLaunch's work.
    let before = provided("com.example.a.echo").unwrap();
    let before_lease = before.lease();
    assert!(before_lease.is_live());
    app("com.example.a").cold_restart_app_service().unwrap();
    assert!(!before_lease.is_live());
    assert_eq!(
        before.call(vec![], CancellationToken::new(), LONG).await,
        Err(LogicCallError::Gone)
    );
    launched("com.example.a").await;
    assert_eq!(
        call("com.example.a.echo", vec![]).await.unwrap(),
        json!({ "from": "com.example.a", "args": [] })
    );

    // 2. A plain restart replaces the session: the old functions are Gone, new ones answer.
    let before = provided("com.example.a.echo").unwrap();
    let before_lease = before.lease();
    let old_session = app("com.example.a").session_id();
    lxapp::restart_lxapp("com.example.a").unwrap();
    assert!(eventually(async || !before_lease.is_live()).await);
    assert_eq!(
        before.call(vec![], CancellationToken::new(), LONG).await,
        Err(LogicCallError::Gone)
    );
    assert!(
        eventually(async || {
            lxapp::try_get("com.example.a").is_some_and(|app| app.session_id() != old_session)
                && call("com.example.a.echo", vec![]).await.is_ok()
        })
        .await
    );

    // 6. A session's end makes its handles Gone; dropping them after, and on another thread,
    // is quiet.
    let b_echo = provided("com.example.b.echo").unwrap();
    let elsewhere = b_echo.clone();
    store.close(b).unwrap();
    assert_eq!(
        b_echo.call(vec![], CancellationToken::new(), LONG).await,
        Err(LogicCallError::Gone)
    );
    assert!(!b_echo.lease().is_live());
    std::thread::spawn(move || drop(elsewhere)).join().unwrap();
    drop(b_echo);
    PROVIDED
        .lock()
        .unwrap()
        .as_mut()
        .unwrap()
        .retain(|name, _| !name.starts_with("com.example.b."));

    // 8. Never opened: the last lease's drop destroys it 60 s later.
    assert_eq!(store.pending_destroy("com.example.c"), None);
    drop(c_lease);
    assert_eq!(
        store.pending_destroy("com.example.c"),
        Some(Duration::from_secs(60))
    );

    // 7. An open after a windowless launch runs no second onLaunch; what it asks reaches onOpen.
    store.stage(packages.package("com.example.d")).unwrap();
    let d_lease = launch("com.example.d").await.unwrap();
    user_opens("com.example.d", "?from=open");
    assert_eq!(eval("com.example.d", "globalThis.launches").await, json!(1));
    let asked = eval("com.example.d", "globalThis.asked").await;
    assert_eq!(asked[0]["params"], json!({ "from": "open" }), "{asked}");

    // 7. An open while a windowless onLaunch is still running: still one onLaunch, and
    // what the open asks reaches onOpen.
    store.stage(packages.package("com.example.slow")).unwrap();
    let launching = tokio::spawn(async { launch("com.example.slow").await });
    assert!(
        eventually(async || {
            match lxapp::try_get("com.example.slow") {
                Some(app) => {
                    app.eval_logic("globalThis.launches".into()).await.ok() == Some(json!(1))
                }
                None => false,
            }
        })
        .await
    );
    assert!(!launching.is_finished(), "onLaunch is still running");
    user_opens("com.example.slow", "?from=mid");
    let slow_lease = launching.await.unwrap().unwrap();
    assert_eq!(
        eval("com.example.slow", "globalThis.launches").await,
        json!(1)
    );
    let asked = eval("com.example.slow", "globalThis.asked").await;
    assert_eq!(asked[0]["params"], json!({ "from": "mid" }), "{asked}");
    drop(slow_lease);
    user_closes("com.example.slow");
    let _ = lxapp::terminate_lxapp("com.example.slow").unwrap().await;

    // 8. Opened, then closed with a lease held: the warm window stands; the drop keeps it.
    user_closes("com.example.d");
    assert_eq!(
        store.pending_destroy("com.example.d"),
        Some(Duration::from_secs(1800))
    );
    drop(d_lease);
    assert_eq!(
        store.pending_destroy("com.example.d"),
        Some(Duration::from_secs(1800))
    );

    // 9. Low memory ends launcher-started Logic, unleased first and leased last; a warm closed
    // app it once showed is not its to end.
    store.stage(packages.package("com.example.e")).unwrap();
    let e_lease = launch("com.example.e").await.unwrap();
    lxapp::on_low_memory();
    assert!(lxapp::try_get("com.example.c").is_none());
    assert!(e_lease.is_live());
    lxapp::on_low_memory();
    assert!(!e_lease.is_live());
    assert!(lxapp::try_get("com.example.d").is_some());
    drop(e_lease);
    let _ = lxapp::terminate_lxapp("com.example.d").unwrap().await;

    // 9. Never-opened sessions share a cap; a user open that finds no free worker ends the
    // leased one started first.
    let mut leases = Vec::new();
    for appid in ["com.example.f", "com.example.g", "com.example.h"] {
        store.stage(packages.package(appid)).unwrap();
        leases.push(launch(appid).await.unwrap());
    }
    store.stage(packages.package("com.example.i")).unwrap();
    let refused = launch("com.example.i").await.unwrap_err();
    assert_eq!(refused.code(), "E_QUOTA", "{refused:?}");
    store.stage(packages.package("com.example.j")).unwrap();
    user_opens("com.example.j", "");
    assert!(!leases[0].is_live());
    assert!(leases[1].is_live() && leases[2].is_live());
    launched("com.example.j").await;

    // 4. A synchronous hang blocks its own Logic only: the caller times out, others answer,
    // and teardown quarantines the worker.
    let hang = provided("com.example.h.hang").unwrap();
    assert_eq!(
        hang.call(vec![], CancellationToken::new(), SHORT).await,
        Err(LogicCallError::Timeout)
    );
    assert_eq!(
        call("com.example.a.echo", vec![]).await.unwrap(),
        json!({ "from": "com.example.a", "args": [] })
    );
    let h_echo = provided("com.example.h.echo").unwrap();
    assert_eq!(
        h_echo.call(vec![], CancellationToken::new(), SHORT).await,
        Err(LogicCallError::Timeout)
    );
    let stopped = lxapp::terminate_lxapp("com.example.h").unwrap();
    assert!(!leases[2].is_live());
    let _ = stopped.await;

    // 10. The home app and control sessions are the host's own.
    let refused = launch(HOME).await.unwrap_err();
    assert_eq!(refused.code(), "E_PERMISSION_DENIED", "{refused:?}");
    let surface = store
        .control_surface(packages.package("com.example.surface"))
        .unwrap();
    let refused = launch(&surface).await.unwrap_err();
    assert_eq!(refused.code(), "E_PERMISSION_DENIED", "{refused:?}");

    drop(leases);
    let _ = a;
}
