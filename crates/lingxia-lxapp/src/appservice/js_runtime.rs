use super::WorkerTermination;
use crate::bridge::{self, AppServiceCommand};
use crate::error::EvalError;
use crate::lx;
use crate::lxapp::LxApp;
use crate::lxapp::launch::{Answer, Taken};
use crate::{debug, error, info, warn};
use lingxia_error::code;

use rong::{
    JSContext, JSObject, JSResult, JSRuntime, JSValue, RongJSError, Source, error::HostError,
};
use rong_console as console;
use rong_http as http;

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use tokio::sync::oneshot;

#[path = "app.rs"]
mod app;
use crate::lifecycle::AppServiceEvent;

#[path = "context_lifecycle.rs"]
mod context_lifecycle;

#[path = "intl.rs"]
mod intl;
pub use intl::install_system as install_system_intl;

#[path = "event_bus.rs"]
pub(crate) mod event_bus;

#[path = "logic_call.rs"]
pub(crate) mod logic_call;

#[path = "lx_error.rs"]
mod lx_error;
pub use lx_error::lx_error_classes;

#[path = "page.rs"]
mod page;
use crate::lifecycle::PageLifecycleEvent;
pub use page::PageSvc;

#[path = "plugin.rs"]
mod plugin;

#[path = "runtime_ctx.rs"]
mod runtime_ctx;
pub(crate) use runtime_ctx::set_app_svc_for_ctx;
use runtime_ctx::{register_app_ctx, remove_app_ctx, with_app_svc, with_page_svc_map};

pub(crate) async fn shutdown_js_context(ctx: &JSContext) {
    context_lifecycle::shutdown(ctx).await;
    console::clear_trace_context(ctx);
    remove_app_ctx(ctx);
    // Drain VM-resident jobs while the context still owns its CTX_OPAQUE
    // entry: the pooled worker reuses this JS runtime for the next app, and a
    // leftover engine callback firing after the last owner drops panics in
    // `from_borrowed_raw_ptr` and aborts across the FFI boundary.
    let _ = ctx.runtime().run_pending_jobs();
    // Services (the storage database) close here, not when the last owner drops: an engine can
    // keep an owner until its collector finalizes it, and the next context reopens the same files.
    ctx.shutdown_services();
}

/// Prepares `ctx` as the worker does before the Logic extension runs: app context, Rong modules, `lx`.
#[cfg(feature = "test-utils")]
pub(crate) fn prepare_test_context(ctx: &JSContext, lxapp: &Arc<LxApp>) -> JSResult<()> {
    register_app_ctx(ctx, lxapp);
    rong_modules::init(ctx, RONG_MODULES)?;
    lx::init(ctx)
}

/// Rong modules initialized in every Logic worker. Every name must be backed
/// by an enabled `rong_modules` Cargo feature: resolution fail-fasts on an
/// uncompiled module and the worker aborts before `lx` exists (see the
/// `requested_rong_modules_resolve` test).
const RONG_MODULES: [&str; 14] = [
    "timer",
    "cron",
    "event",
    "exception",
    "abort",
    "encoding",
    "console",
    "url",
    "buffer",
    "stream",
    "http",
    "compression",
    "storage",
    "crypto",
];

#[cfg(test)]
#[path = "page_startup_tests.rs"]
mod page_startup_tests;

#[cfg(test)]
mod number_json_tests {
    use super::number_json;

    #[test]
    fn a_whole_number_is_written_as_an_integer() {
        let json = |value: f64| number_json(value).unwrap();
        assert_eq!(json(1.0), "1");
        assert_eq!(json(-0.0), "0");
        assert_eq!(json(1.5), "1.5");
        assert_eq!(json(9_007_199_254_740_992.0), "9007199254740992");
        assert_eq!(json(-1e20), "-100000000000000000000");
        assert_eq!(json(1e21), "1e+21");
        assert!(number_json(f64::NAN).is_err());
    }
}

#[cfg(test)]
mod rong_modules_tests {
    #[test]
    fn requested_rong_modules_resolve() {
        rong_modules::resolve_modules(super::RONG_MODULES)
            .expect("every requested Rong module must be compiled into this build");
    }

    #[test]
    fn command_is_neither_compiled_requested_nor_extension_installable() {
        assert!(!rong_modules::is_compiled("command"));
        assert!(!super::RONG_MODULES.contains(&"command"));
        let source = include_str!("js_runtime.rs");
        let seal = source
            .find("Object.defineProperty(globalThis, 'Rong'")
            .expect("reserved Rong namespace seal");
        let extensions = source
            .find("with_registered_extensions(")
            .expect("extension dispatch");
        assert!(
            seal < extensions,
            "Rong must be sealed before extensions run"
        );
    }

    #[test]
    fn set_data_timers_are_captured_after_the_timer_module_and_before_app_code() {
        // `rfind`: the worker code comes after this test in the file.
        let source = include_str!("js_runtime.rs");
        let modules = source
            .rfind("rong_modules::init(&ctx, RONG_MODULES)")
            .expect("Rong module init");
        let capture = source
            .rfind("page::capture_real_timers(&ctx)")
            .expect("setData timer capture");
        let extensions = source
            .rfind("with_registered_extensions(")
            .expect("extension dispatch");
        let logic = source
            .rfind("logic_entry_source(&ctx)")
            .expect("logic entry");
        assert!(modules < capture && capture < extensions && capture < logic);
    }
}

/// Message type for LxApp service system
pub(crate) enum ServiceMessage {
    // Create a new AppService (JS runtime) for this LxApp instance
    CreateAppSvc {
        lxapp: Arc<LxApp>,
        /// The runtime-wide number of the context this creates.
        context: u64,
    },
    // Terminate AppService for this LxApp instance. ACK returned when cleanup completes.
    TerminateAppSvc {
        lxapp: Arc<LxApp>,
        worker_id: usize,
        ack_tx: oneshot::Sender<()>,
    },
    // Create a new page service
    CreatePage {
        lxapp: Arc<LxApp>,
        path: String,
        page_instance_id: Option<String>,
        ack_tx: oneshot::Sender<Result<(), String>>,
    },
    // Delete a page service (object-identity safe)
    TerminatePage {
        lxapp: Arc<LxApp>,
        path: String,
        page_instance_id: Option<String>,
    },
    // Call predefined AppService event (typed)
    CallAppSvcEvent {
        lxapp: Arc<LxApp>,
        event: AppServiceEvent,
        args: Option<String>,
    },
    // Call function of PageInstance service with different sources
    CallPageSvc {
        lxapp: Arc<LxApp>,
        path: String,
        page_instance_id: Option<String>,
        source: PageSvcSource,
    },
    // Call typed page event
    CallPageSvcEvent {
        lxapp: Arc<LxApp>,
        path: String,
        page_instance_id: Option<String>,
        event: PageLifecycleEvent,
        args: Option<String>,
    },
    // Native -> JS event dispatch via event bus (e.g., video context)
    DispatchAppBusEvent {
        lxapp: Arc<LxApp>,
        event: event_bus::AppBusEvent,
    },
    Eval {
        /// Report which `lx.*` members the script reached, alongside its value.
        capture_calls: bool,
        lxapp: Arc<LxApp>,
        script: String,
        tx: oneshot::Sender<Result<String, EvalError>>,
    },
    /// Run `job` in the lxapp's Logic context.
    RunInLogic { lxapp: Arc<LxApp>, job: LogicJob },
    /// Spawn `task` in Logic context `context` of the lxapp; dropped when that context ended.
    CallInLogic {
        lxapp: Arc<LxApp>,
        context: u64,
        task: logic_call::LogicTask,
    },
}

/// Work for an lxapp's Logic context; it spawns whatever it awaits.
pub type LogicJob = Box<dyn FnOnce(JSContext) + Send>;

#[derive(Clone, Debug)]
pub(crate) enum WorkerAssignment {
    Active(usize),
    Terminating {
        worker_id: usize,
        token: u64,
        completion: WorkerTermination,
    },
}

impl WorkerAssignment {
    pub(crate) fn worker_id(&self) -> usize {
        match self {
            Self::Active(worker_id) | Self::Terminating { worker_id, .. } => *worker_id,
        }
    }
}

static NEXT_TERMINATION_TOKEN: AtomicU64 = AtomicU64::new(1);
static NEXT_LOGIC_CONTEXT: AtomicU64 = AtomicU64::new(1);

/// Numbers the context a queued `CreateAppSvc` starts and makes it `lxapp`'s current one,
/// which ends every older context's functions and leases at once.
fn begin_logic_context(lxapp: &LxApp) -> u64 {
    let context = NEXT_LOGIC_CONTEXT.fetch_add(1, Ordering::Relaxed);
    lxapp.logic_context.store(context, Ordering::SeqCst);
    lxapp.set_on_open(None);
    context
}

/// Enum representing different sources of PageInstance service calls
pub enum PageSvcSource {
    /// Call from view layer after the top-level bridge has parsed and routed it.
    Bridge {
        /// Boxed: a command is several times larger than the other service messages.
        message: Box<crate::bridge::AppServiceCommand>,
    },
    /// Call from native layer with explicit function name and args
    Native {
        name: String,
        args: Option<String>, // JSON string of arguments
    },
}

pub(crate) struct WorkerService {
    pub(crate) svc: ServiceMessage,
}

static LOGIC_VISIBILITY_OBSERVER: std::sync::OnceLock<fn(&JSContext, bool)> =
    std::sync::OnceLock::new();

/// Observe an lxapp's onShow/onHide on its Logic thread, before the App
/// handler runs, so Logic-owned resources can follow the app's visibility.
pub fn register_logic_visibility_observer(observer: fn(&JSContext, bool)) {
    let _ = LOGIC_VISIBILITY_OBSERVER.set(observer);
}

// Handles a typed AppService event
/// Runs an App hook; `onLaunch` and `onOpen` return what they answered as JSON.
async fn handle_app_service_event(
    worker_id: usize,
    ctx: &JSContext,
    appid: String,
    event: AppServiceEvent,
    args: Option<String>,
) -> Option<String> {
    // Before the App lookup: an lxapp without `App({})` still owns Logic resources.
    if event == AppServiceEvent::OnFocusChange {
        let focused = args.as_deref() != Some("false");
        if let Ok(setter) = ctx.global().get::<_, rong::JSFunc>("__lxSetHostFocus") {
            let _ = setter.call::<_, JSValue>(None, (focused,));
        }
        return None;
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    if matches!(event, AppServiceEvent::OnShow | AppServiceEvent::OnHide)
        && let Ok(setter) = ctx.global().get::<_, rong::JSFunc>("__lxSetHostFocus")
    {
        let focused = event == AppServiceEvent::OnShow;
        let _ = setter.call::<_, JSValue>(None, (focused,));
    }
    if let Some(observer) = LOGIC_VISIBILITY_OBSERVER.get() {
        match event {
            AppServiceEvent::OnShow => observer(ctx, true),
            AppServiceEvent::OnHide => observer(ctx, false),
            _ => {}
        }
    }
    // Resolve AppSvc from registry via JSContext and clone it for use in this async handler.
    let svc = match with_app_svc(ctx, |svc| Ok(svc.clone())) {
        Ok(svc) => svc,
        Err(e) => {
            info!(
                "[Worker {}] Dropping app service event '{}': {}",
                worker_id, event, e
            )
            .with_appid(appid);
            return None;
        }
    };

    if matches!(event, AppServiceEvent::OnLaunch | AppServiceEvent::OnOpen) {
        return match svc.call_answering(ctx, event, args).await {
            Ok(answer) => Some(answer),
            Err(e) => {
                let error = thrown_error(ctx, e);
                error!(
                    "[Worker {}] App service event '{}' failed, Error: {}",
                    worker_id, event, error
                )
                .with_appid(appid);
                (event == AppServiceEvent::OnOpen).then(|| r#""handled""#.to_string())
            }
        };
    }
    if matches!(
        event,
        AppServiceEvent::OnShow | AppServiceEvent::OnHide | AppServiceEvent::OnUserCaptureScreen
    ) && let Err(e) = svc.call_event(ctx, event, args.clone()).await
    {
        let error = thrown_error(ctx, e);
        if error.is(code::PERMISSION_DENIED) {
            warn!(
                "[Worker {}] App '{}' was refused: {}",
                worker_id, event, error
            )
            .with_appid(appid);
        } else {
            error!(
                "[Worker {}] App service event '{}' failed, Error: {}",
                worker_id, event, error
            )
            .with_appid(appid);
        }
    }
    None
}

/// Runs `onLaunch`, which picks the start page, then `onOpen` for what the open that started Logic
/// asks. Without an `onOpen` a page asked for opens at once.
async fn launch(ctx: &JSContext, lxapp: &Arc<LxApp>, worker_id: usize, question: Option<String>) {
    let run = |event, args| {
        let appid = lxapp.appid.clone();
        handle_app_service_event(worker_id, ctx, appid, event, args)
    };
    let asks = !question_of(&question)["request"].is_null();
    let listens = asks && lxapp.has_on_open() == Some(true);
    let opens = !listens && question_of(&question)["asked"].is_string();
    if opens {
        take_answer(ctx, lxapp, &question, Answer::Asked).await;
    }
    let start = run(AppServiceEvent::OnLaunch, None).await;
    let start = start.filter(|start| {
        start != "null" && names_page(ctx, lxapp, start, AppServiceEvent::OnLaunch)
    });
    lxapp.launch_gate.launched(start);
    // Its start-up work, and any navigation it awaited, is done.
    lxapp.launch_settled.send_replace(true);
    let answer = match listens {
        true => Answer::from_json(run(AppServiceEvent::OnOpen, question.clone()).await),
        false => Answer::Asked,
    };
    if !opens {
        take_answer(ctx, lxapp, &question, answer).await;
    }
}

fn question_of(json: &Option<String>) -> serde_json::Value {
    json.as_deref()
        .and_then(|json| serde_json::from_str(json).ok())
        .unwrap_or_default()
}

/// Gives the answer to the open that waits for it, else follows it.
async fn take_answer(
    ctx: &JSContext,
    lxapp: &Arc<LxApp>,
    question: &Option<String>,
    mut answer: Answer,
) {
    let question = question_of(question);
    let page = question["asked"].as_str();
    let local = answer.is_page();
    if let Answer::Target(target) = &answer
        && local
        && !names_page(ctx, lxapp, target, AppServiceEvent::OnOpen)
    {
        answer = Answer::Handled;
    }
    let decides = page.is_some() || answer != Answer::Asked;
    let number = question["number"].as_u64();
    let taken = match number {
        Some(number) => lxapp.launch_gate.record(number, &answer, decides),
        None => Taken::Late,
    };
    let number = number.unwrap_or_else(|| lxapp.launch_gate.settled());
    match (taken, answer) {
        (Taken::Yes, _) => return,
        (Taken::Late, Answer::Asked) if !question["request"].is_null() => {
            if page.is_some() {
                lxapp.launch_gate.opens_asked();
            }
            lxapp.open_asked(page.map(str::to_owned), number);
        }
        (Taken::Late, Answer::Target(target)) => {
            if local {
                lxapp.launch_gate.opens_asked();
            }
            follow(ctx, lxapp, &target, AppServiceEvent::OnOpen, number).await;
        }
        _ => {}
    }
    if let Some(start) = lxapp.launch_gate.late_start_page() {
        let settled = lxapp.launch_gate.settled();
        follow(ctx, lxapp, &start, AppServiceEvent::OnLaunch, settled).await;
    }
}

/// Whether the `{ page | tab }` target `hook` returned names one; `App.onError` hears when not.
fn names_page(ctx: &JSContext, lxapp: &LxApp, target: &str, hook: AppServiceEvent) -> bool {
    let page = lxapp.target_page(target);
    if let Err(reason) = &page {
        report_failure(ctx, hook, reason);
    }
    page.is_ok()
}

fn report_failure(ctx: &JSContext, hook: AppServiceEvent, error: &str) {
    let failure = serde_json::json!({
        "error": format!("App.{} target failed: {error}", hook.as_str()),
        "source": { "kind": "app", "hook": hook.as_str() },
    });
    if let Ok(report) = ctx.global().get::<_, rong::JSFunc>("__LX_REPORT_FAILURE__")
        && let Ok(failure) = JSObject::from_json_string(ctx, &failure.to_string())
    {
        let _ = report.call::<_, JSValue>(None, (failure, JSValue::null(ctx)));
    }
}

/// Opens the target of `hook` over what shows. A page goes by the way of one asked for, which is
/// not refused for the tabs or a full stack.
async fn follow(
    ctx: &JSContext,
    lxapp: &Arc<LxApp>,
    target: &str,
    hook: AppServiceEvent,
    number: u64,
) {
    if Answer::Target(target.to_string()).is_page() {
        let Ok((path, query)) = lxapp.target_page(target) else {
            return;
        };
        let url = match query.is_empty() {
            true => path,
            false => format!("{path}?{query}"),
        };
        let reuse = question_of(&Some(target.to_string()))["reuse"] == true;
        if let Err(error) = lxapp.go_when_open(&url, reuse, number).await {
            report_failure(ctx, hook, &error.to_string());
        }
        return;
    }
    if lxapp.takes_pages().await
        && let Ok(go) = ctx.global().get::<_, rong::JSFunc>("__lxFollow")
        && let Ok(target) = JSObject::from_json_string(ctx, target)
    {
        let _ = go.call::<_, JSValue>(None, (target, hook.as_str()));
    }
}

pub(crate) fn js_value_to_json_string(value: JSValue) -> Result<String, lingxia_error::Error> {
    if value.is_undefined() || value.is_null() {
        return Ok("null".to_string());
    }
    if value.is_boolean() {
        let value: bool = value.into_value().try_into().map_err(crate::rong_error)?;
        return Ok(if value { "true" } else { "false" }.to_string());
    }
    if value.is_number() {
        let value: f64 = value.into_value().try_into().map_err(crate::rong_error)?;
        return number_json(value);
    }
    if value.is_string() {
        let value: String = value.into_value().try_into().map_err(crate::rong_error)?;
        return serde_json::to_string(&value).map_err(lingxia_error::Error::from);
    }
    if let Some(object) = value.into_object() {
        return object.to_json_string().map_err(crate::rong_error);
    }
    Ok("null".to_string())
}

/// A number as `JSON.stringify` writes it: a whole number below 1e21 without a fraction, so it
/// reads back as an integer.
fn number_json(value: f64) -> Result<String, lingxia_error::Error> {
    if value.fract() == 0.0 && value.abs() < 1e21 {
        // Exact: every whole f64 below 1e21 fits an i128.
        return Ok((value as i128).to_string());
    }
    serde_json::Number::from_f64(value)
        .map(|number| number.to_string())
        .ok_or_else(|| lingxia_error::Error::internal("eval returned invalid number"))
}

/// What a Logic script threw: an `LxError` keeps its code, reason and data; anything else is
/// `E_INTERNAL`, so a stray `code` field (Node's `ENOENT`) never reads as a LingXia code.
pub(crate) fn thrown_error(ctx: &JSContext, error: RongJSError) -> lingxia_error::Error {
    if let Some(thrown) = error.thrown_value(ctx) {
        if thrown.is_string() {
            let value: Result<String, RongJSError> = thrown.into_value().try_into();
            if let Ok(value) = value {
                return lingxia_error::Error::internal(value);
            }
        } else if let Some(object) = thrown.into_object() {
            let name = object
                .get::<_, String>("name")
                .unwrap_or_else(|_| "Error".to_string());
            if let Ok(message) = object.get::<_, String>("message") {
                let code = object.get::<_, String>("code").ok();
                if let Some(code) = code.clone().filter(|_| is_lx_error(ctx, &object)) {
                    let data = object
                        .get::<_, JSValue>("data")
                        .ok()
                        .and_then(|value| js_value_to_json_string(value).ok())
                        .and_then(|json| serde_json::from_str::<serde_json::Value>(&json).ok())
                        .filter(|value| !value.is_null());
                    let error = crate::error::host_error(code, message, data);
                    return match object.get::<_, String>("reason") {
                        Ok(reason) if !reason.is_empty() => error.with_reason(reason),
                        _ => error,
                    };
                }
                // A rethrown Web abort (`fetch` with a signal) is still the caller's cancel or
                // deadline, not a framework bug.
                match name.as_str() {
                    "AbortError" => return lingxia_error::Error::aborted(message),
                    "TimeoutError" => return lingxia_error::Error::timeout(message),
                    _ => {}
                }
                return lingxia_error::Error::internal(match code {
                    Some(code) => format!("{name} ({code}): {message}"),
                    None => format!("{name}: {message}"),
                });
            }
        }
    }
    crate::rong_error(error)
}

/// `object instanceof LxError`, the class the Logic runtime registers under `Symbol.for`.
fn is_lx_error(ctx: &JSContext, object: &rong::JSObject) -> bool {
    const IS_LX_ERROR: &str = "(e) => { const LxError = globalThis[Symbol.for('lingxia.LxError')]; \
        return typeof LxError === 'function' && e instanceof LxError; }";
    ctx.eval::<rong::JSFunc>(Source::from_bytes(IS_LX_ERROR))
        .and_then(|check| check.call::<_, bool>(None, (object.clone(),)))
        .unwrap_or(false)
}

/// Wraps the caller's script so that `lx` inside it is a recording proxy.
///
/// The binding is **local**, which is the whole point: a direct `eval` inherits
/// the enclosing scope, so the evaluated script sees the proxy while the lxapp's
/// own concurrently running code still sees the real global `lx`. Swapping the
/// global instead would record every background call the app happened to make
/// and credit it to whatever spec was running.
///
/// Primitive members (`lx.fs.userData`) are published capabilities too;
/// recording only functions and objects would miss the get that reached them.
const RECORDER_PRELUDE: &str = r#"
const __lxCalls = new Set();
const __lxRecord = (target, path) => {
  if (target === null || (typeof target !== "object" && typeof target !== "function")) {
    return target;
  }
  return new Proxy(target, {
    get(obj, key, receiver) {
      const value = Reflect.get(obj, key, receiver);
      if (typeof key === "symbol") return value;
      const next = path + "." + String(key);
      __lxCalls.add(next);
      if (typeof value === "function") {
        return (...args) => Reflect.apply(value, obj, args);
      }
      if (value && typeof value === "object") {
        return __lxRecord(value, next);
      }
      return value;
    },
  });
};
const lx = __lxRecord(globalThis.lx, "lx");
"#;

async fn eval_logic_script_inner(
    ctx: &JSContext,
    script: &str,
    capture_calls: bool,
) -> Result<String, EvalError> {
    let expression_json =
        serde_json::to_string(script).map_err(|error| EvalError::Unavailable(error.into()))?;
    let (prelude, wrap_result) = if capture_calls {
        (RECORDER_PRELUDE, true)
    } else {
        ("", false)
    };
    let expression = if wrap_result {
        format!(
            r#"(async () => {{
{prelude}
  const __lxValue = await eval({expression_json});
  return {{ __lxEval: 1, value: __lxValue, calls: [...__lxCalls] }};
}})()"#
        )
    } else {
        format!(
            r#"(async () => {{
  return await eval({expression_json});
}})()"#
        )
    };
    match ctx
        .eval_async::<JSValue>(Source::from_bytes(expression))
        .await
    {
        Ok(value) => js_value_to_json_string(value).map_err(EvalError::Thrown),
        Err(expression_error) if script_may_be_function_body(ctx, script, &expression_error) => {
            let body = if wrap_result {
                format!(
                    r#"(async () => {{
{prelude}
  const __lxValue = await (async () => {{
{script}
  }})();
  return {{ __lxEval: 1, value: __lxValue, calls: [...__lxCalls] }};
}})()"#
                )
            } else {
                format!(
                    r#"(async () => {{
{script}
}})()"#
                )
            };
            let value = ctx
                .eval_async::<JSValue>(Source::from_bytes(body))
                .await
                .map_err(|body_error| EvalError::Thrown(thrown_error(ctx, body_error)))?;
            js_value_to_json_string(value).map_err(EvalError::Thrown)
        }
        Err(expression_error) => Err(EvalError::Thrown(thrown_error(ctx, expression_error))),
    }
}

fn script_may_be_function_body(
    ctx: &JSContext,
    script: &str,
    expression_error: &RongJSError,
) -> bool {
    let is_syntax_error = expression_error
        .thrown_value(ctx)
        .and_then(|value| value.into_object())
        .and_then(|object| object.get::<_, String>("name").ok())
        .is_some_and(|name| name == "SyntaxError");
    is_syntax_error && script_looks_like_function_body(script)
}

fn script_looks_like_function_body(script: &str) -> bool {
    let trimmed = script.trim_start();
    trimmed.starts_with("return")
        || trimmed.starts_with("const ")
        || trimmed.starts_with("let ")
        || trimmed.starts_with("var ")
        || trimmed.starts_with("if ")
        || trimmed.starts_with("for ")
        || trimmed.starts_with("while ")
        || trimmed.starts_with("try ")
        || trimmed.starts_with("await ")
        || trimmed.starts_with("await(")
        || trimmed.contains(';')
}

fn reply_to_view_req(
    page_svc: &PageSvc,
    work_id: Option<bridge::SessionWorkId>,
    outbound: Option<&bridge::OutboundContext>,
    id: String,
    result: Result<bridge::Payload, bridge::RpcError>,
) {
    let bridge = page_svc.bridge();
    let (sent, canceled) = match result {
        Ok(result) => (
            bridge.send_res_ok_for_context(page_svc, work_id, outbound, id, result),
            false,
        ),
        Err(err) => {
            let canceled = err.code == code::ABORT;
            (
                bridge.send_res_err_for_context(page_svc, work_id, outbound, id, err),
                canceled,
            )
        }
    };
    let Err(e) = sent else {
        return;
    };
    let page = page_svc.get_page();
    // Cancellation is teardown control flow; a concurrent WebView detach is expected.
    if canceled || page.document_is_departing() || !page.has_webview() {
        debug!("Dropping bridge response for departed page: {}", e)
            .with_appid(page.appid())
            .with_path(page.path());
    } else {
        error!("Bridge response failed: {}", e)
            .with_appid(page.appid())
            .with_path(page.path());
    }
}

// Handles a bridge-routed message that must enter the JS runtime worker.
async fn handle_bridge_source(
    page_svc: &PageSvc,
    message: AppServiceCommand,
) -> Result<(), lingxia_error::Error> {
    match message {
        AppServiceCommand::BeginSessionWork { work_id } => {
            page_svc.begin_session_work(work_id).await;
            Ok(())
        }
        AppServiceCommand::CancelSessionWork { work_id } => {
            page_svc.cancel_session_work(work_id).await;
            Ok(())
        }
        AppServiceCommand::Ready { work_id, outbound } => {
            page_svc.handle_bridge_ready(work_id, outbound).await;
            Ok(())
        }
        AppServiceCommand::StateSnapshot {
            work_id,
            outbound,
            id,
            scope,
        } => {
            if !page_svc.session_work_is_active(work_id).await {
                return Ok(());
            }
            let bridge = page_svc.bridge();
            let gpu = outbound
                .as_ref()
                .is_some_and(bridge::OutboundContext::is_gpu);
            match page_svc.get_state_snapshot(scope.as_deref(), gpu).await {
                Ok(snapshot) => bridge.send_res_ok_for_context(
                    page_svc,
                    work_id,
                    outbound.as_ref(),
                    id,
                    snapshot,
                )?,
                Err(err) => bridge.send_res_err_for_context(
                    page_svc,
                    work_id,
                    outbound.as_ref(),
                    id,
                    bridge::RpcError::new(code::INTERNAL, Some(err.to_string())),
                )?,
            }
            Ok(())
        }
        AppServiceCommand::Req {
            work_id,
            outbound,
            id,
            method,
            params,
            cancel_rx,
            pending_request,
            sent_us,
        } => {
            if !page_svc.session_work_is_active(work_id).await {
                return Ok(());
            }
            let Some(ctx) = page_svc.get_ctx() else {
                drop(pending_request);
                let _ = page_svc.bridge().send_res_err_for_context(
                    page_svc,
                    work_id,
                    outbound.as_ref(),
                    id,
                    bridge::RpcError::new(code::ABORT, None),
                );
                return Ok(());
            };
            // Off the message pump, like notify: an action may await work that
            // only later messages (evals, clock ticks, other actions) can drive.
            let page_svc = page_svc.clone();
            context_lifecycle::spawn(&ctx, move |_ctx| async move {
                bridge::probe::record(
                    bridge::probe::Probe::EventHandler,
                    outbound
                        .as_ref()
                        .is_some_and(bridge::OutboundContext::is_gpu),
                    sent_us,
                );
                let result = page::with_document_callback_work(
                    work_id,
                    outbound.clone(),
                    page_svc.handle_req(work_id, outbound.clone(), &id, &method, params, cancel_rx),
                )
                .await;
                drop(pending_request);
                reply_to_view_req(&page_svc, work_id, outbound.as_ref(), id, result);
            });
            Ok(())
        }
        AppServiceCommand::Notify {
            work_id,
            outbound,
            method,
            params_json,
        } => {
            if !page_svc.session_work_is_active(work_id).await {
                return Ok(());
            }
            page_svc
                .handle_notify(work_id, outbound, &method, params_json.as_deref())
                .await;
            Ok(())
        }
        AppServiceCommand::ChOpen {
            work_id,
            outbound,
            id,
            topic,
            params,
        } => {
            if !page_svc.session_work_is_active(work_id).await {
                return Ok(());
            }
            let bridge = page_svc.bridge();
            match page_svc
                .handle_ch_open(work_id, outbound.clone(), &id, &topic, params)
                .await
            {
                Ok(result_rx) => {
                    let Some(ctx) = page_svc.get_ctx() else {
                        return Ok(());
                    };
                    let page_svc = page_svc.clone();
                    context_lifecycle::spawn(&ctx, move |_ctx| async move {
                        let result = result_rx
                            .await
                            .unwrap_or_else(|_| Err(bridge::RpcError::new(code::ABORT, None)));
                        match result {
                            Ok(()) => {
                                let _ = bridge.send_ch_ack_ok_for_context(
                                    &page_svc,
                                    work_id,
                                    outbound.as_ref(),
                                    id,
                                );
                            }
                            Err(err) => {
                                let _ = bridge.send_ch_ack_err_for_context(
                                    &page_svc,
                                    work_id,
                                    outbound.as_ref(),
                                    id,
                                    err,
                                );
                            }
                        }
                    });
                }
                Err(err) => bridge.send_ch_ack_err_for_context(
                    page_svc,
                    work_id,
                    outbound.as_ref(),
                    id,
                    err,
                )?,
            }
            Ok(())
        }
        AppServiceCommand::ChData {
            work_id,
            id,
            payload,
        } => {
            if !page_svc.session_work_is_active(work_id).await {
                return Ok(());
            }
            if let Err(err) = page_svc.handle_ch_data(work_id, &id, payload).await {
                error!("channel '{}' data handler failed: {}", id, err.code)
                    .with_appid(page_svc.page.appid())
                    .with_path(page_svc.page.path());
            }
            Ok(())
        }
        AppServiceCommand::ChClose { work_id, id, error } => {
            if !page_svc.session_work_is_active(work_id).await {
                return Ok(());
            }
            page_svc.handle_ch_close(work_id, &id, error).await;
            Ok(())
        }
        AppServiceCommand::StateAck {
            work_id,
            scope,
            rev,
        } => {
            page_svc.handle_state_ack(work_id, scope, rev).await;
            Ok(())
        }
        AppServiceCommand::HandlerFailure { work_id, failure } => {
            if page_svc.session_work_is_active(work_id).await {
                page_svc.report_view_failure(&failure);
            }
            Ok(())
        }
        AppServiceCommand::StateResync { work_id, outbound } => {
            if !page_svc.session_work_is_active(work_id).await {
                return Ok(());
            }
            let gpu = outbound
                .as_ref()
                .is_some_and(bridge::OutboundContext::is_gpu);
            let (rev, state) = page_svc.state_snapshot_parts(gpu).await?;
            page_svc.bridge().send_state_snapshot_for_context(
                page_svc,
                work_id,
                outbound.as_ref(),
                None,
                rev,
                state,
            )?;
            Ok(())
        }
    }
}

// Handles a call from native code to a PageInstance service function
fn handle_native_source(page_svc: &PageSvc, appid: String, name: String, args: Option<String>) {
    let Some(ctx) = page_svc.get_ctx() else {
        return;
    };
    let page_svc_clone = page_svc.clone();
    let name_clone = name.clone();

    context_lifecycle::spawn(&ctx, move |ctx| async move {
        if let Err(e) = page_svc_clone
            .call_or_event_from_native(&ctx, &name, args.as_deref())
            .await
        {
            crate::error!("PageInstance service call '{}' failed: {}", name_clone, e)
                .with_appid(appid)
                .with_path(page_svc_clone.page.path());
        }
    });
}

/// The core logic for a persistent worker task.
/// This function is a handler for messages received by the worker.
pub(crate) async fn lxapp_service_handler(
    worker_id: usize,
    runtime: JSRuntime,
    message: ServiceMessage,
    current_ctx: &mut Option<JSContext>,
) {
    handle_service_message(worker_id, runtime.clone(), message, current_ctx).await;
    // A JS function called inline by a message (the setData ack) only queues
    // its promise continuations; Rong drains those on a 50 ms interval
    // otherwise, which capped `await this.flush()` loops at 20 per second.
    let _ = runtime.run_pending_jobs();
}

/// App ids whose next Logic context fails to start in its worker, as a failed init does.
#[cfg(feature = "testing")]
static LOGIC_START_FAILURES: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[cfg(feature = "testing")]
pub(crate) fn fail_next_logic_start(appid: &str) {
    LOGIC_START_FAILURES
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .push(appid.to_string());
}

#[cfg(feature = "testing")]
fn take_logic_start_failure(appid: &str) -> bool {
    let mut failures = LOGIC_START_FAILURES
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let found = failures.iter().position(|id| id == appid);
    found.map(|index| failures.remove(index)).is_some()
}

/// A Logic context being created; one that never started is not the app's live context, so
/// its handles and leases are dead.
struct StartingContext {
    lxapp: Arc<LxApp>,
    context: u64,
    started: bool,
}

impl Drop for StartingContext {
    fn drop(&mut self) {
        if !self.started {
            let _ = self.lxapp.logic_context.compare_exchange(
                self.context,
                0,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
            );
        }
    }
}

struct LogicFailure(String);

fn eval_logic(ctx: &JSContext, source: Source) -> Result<(), String> {
    let name = source.name().unwrap_or("logic.js").to_owned();
    ctx.eval::<()>(source).map_err(|error| {
        let thrown = error
            .thrown_value(ctx)
            .and_then(|value| value.into_object());
        let stack = thrown
            .as_ref()
            .and_then(|object| object.get::<_, String>("stack").ok());
        let message = thrown
            .and_then(|object| object.get::<_, String>("message").ok())
            .unwrap_or_else(|| error.to_string());
        let mut failure = match stack.filter(|stack| !stack.is_empty()) {
            Some(stack) if stack.contains(&message) => stack,
            Some(stack) => format!("{message}\n{stack}"),
            None => message,
        };
        if !failure.contains(&name) {
            failure = format!("{name}: {failure}");
        }
        ctx.set_state(LogicFailure(failure.clone()));
        failure
    })
}

async fn handle_service_message(
    worker_id: usize,
    runtime: JSRuntime,
    message: ServiceMessage,
    current_ctx: &mut Option<JSContext>,
) {
    match message {
        ServiceMessage::CreateAppSvc { lxapp, context } => {
            let mut starting = StartingContext {
                lxapp: lxapp.clone(),
                context,
                started: false,
            };
            #[cfg(feature = "testing")]
            if take_logic_start_failure(&lxapp.appid) {
                return;
            }
            if lxapp
                .session
                .while_alive(async {
                    tokio::join!(
                        lxapp.wait_permissions_ready(),
                        lingxia_platform::sensors::wait_for_probe()
                    );
                })
                .await
                .is_none()
            {
                return;
            }
            let ctx = runtime.context();

            // Register LxApp runtime context and bind identity to JSContext
            register_app_ctx(&ctx, &lxapp);
            logic_call::install(&ctx, context);

            // register PageInstance and App
            if let Err(e) = app::init(&ctx) {
                error!(
                    "[Worker {}] Failed to initialize App runtime: {}",
                    worker_id, e
                )
                .with_appid(lxapp.appid.clone());
                return;
            }
            if let Err(e) = intl::install(&ctx, &lxapp) {
                error!("[Worker {}] Failed to initialize Intl: {}", worker_id, e)
                    .with_appid(lxapp.appid.clone());
                return;
            }
            if let Err(e) = page::init(&ctx) {
                error!(
                    "[Worker {}] Failed to initialize PageInstance runtime: {}",
                    worker_id, e
                )
                .with_appid(lxapp.appid.clone());
                return;
            }
            if let Err(e) = plugin::init(&ctx) {
                error!(
                    "[Worker {}] Failed to initialize Plugin runtime: {}",
                    worker_id, e
                )
                .with_appid(lxapp.appid.clone());
                return;
            }
            event_bus::init(&ctx);

            let app_ctx = LxAppCtx::new(lxapp.clone());

            console::set_trace_context(
                &ctx,
                console::ConsoleTraceContext {
                    namespace: Some(lxapp.appid.clone()),
                    scope: Some("appservice".to_string()),
                },
            );

            // Set network access guard to prevent unauthorized domain access
            http::set_network_access_guard(Box::new(app_ctx));

            if let Err(e) = rong_modules::init(&ctx, RONG_MODULES) {
                error!(
                    "[Worker {}] Failed to initialize Rong modules: {}",
                    worker_id, e
                )
                .with_appid(lxapp.appid.clone());
                return;
            }
            // Capture the real timers for setData batching now, before any
            // app code (and so any test clock) can replace them.
            if let Err(e) = page::capture_real_timers(&ctx) {
                error!(
                    "[Worker {}] Failed to capture timers for setData: {}",
                    worker_id, e
                )
                .with_appid(lxapp.appid.clone());
                return;
            }
            let _ = lx::init(&ctx);
            for (member, err) in crate::lx::extension::apply_rong_member_wrappers(&ctx) {
                error!(
                    "[Worker {}] Failed to wrap Rong.{}: {}",
                    worker_id, member, err
                )
                .with_appid(lxapp.appid.clone());
            }
            if let Err(e) = ctx.eval::<()>(Source::from_bytes(
                "Object.defineProperty(globalThis, 'Rong', { value: globalThis.Rong, writable: false, configurable: false }); Object.freeze(globalThis.Rong)",
            )) {
                error!(
                    "[Worker {}] Failed to seal reserved Rong namespace: {}",
                    worker_id, e
                )
                .with_appid(lxapp.appid.clone());
                return;
            }

            // Execute a closure with access to the list of registered extensions.
            crate::lx::extension::with_registered_extensions(
                lxapp.app_session_class(),
                |user_extensions| {
                    info!(
                        "[Worker {}] Initializing {} user-registered extensions",
                        worker_id,
                        user_extensions.len()
                    )
                    .with_appid(lxapp.appid.clone());

                    // Iterate through the list and initialize each extension.
                    for (index, user_extension) in user_extensions.iter().enumerate() {
                        if let Err(e) = user_extension.init(&ctx) {
                            // Closed while starting: the extension's abort is not a fault.
                            if lxapp.session.is_cancelled() {
                                break;
                            }
                            error!(
                                "[Worker {}] Failed to initialize user extension #{}: {}",
                                worker_id, index, e
                            )
                            .with_appid(lxapp.appid.clone());
                        }
                    }
                },
            );

            info!("[Worker {}] Created JS context", worker_id).with_appid(lxapp.appid.clone());

            let Some(source) = lxapp
                .session
                .while_alive(lxapp.logic_entry_source(&ctx))
                .await
            else {
                shutdown_js_context(&ctx).await;
                return;
            };
            match source {
                Ok(Some(js)) => {
                    // A dev session's mocks must be loaded before user code can
                    // reach real I/O; a context whose gate failed never runs it.
                    let gate = Source::from_bytes(
                        "(() => { const wait = globalThis.__lxWaitForDevMocks; \
                         delete globalThis.__lxWaitForDevMocks; return wait?.(); })()",
                    );
                    match lxapp
                        .session
                        .while_alive(ctx.eval_async::<JSValue>(gate))
                        .await
                    {
                        None => {
                            shutdown_js_context(&ctx).await;
                            return;
                        }
                        Some(Err(e)) => {
                            error!("[Worker {}] Logic was not started: {}", worker_id, e)
                                .with_appid(lxapp.appid.clone());
                            shutdown_js_context(&ctx).await;
                            return;
                        }
                        Some(Ok(_)) => {}
                    }
                    // A throwing module breaks only what it registers; the
                    // context stays usable for the rest.
                    match eval_logic(&ctx, js) {
                        Ok(_) => {
                            info!("[Worker {}] Successfully loaded logic JS", worker_id)
                                .with_appid(lxapp.appid.clone());
                        }
                        Err(e) => {
                            error!("[Worker {}] eval logic JS failed: {}", worker_id, e)
                                .with_appid(lxapp.appid.clone());
                        }
                    }
                }
                Ok(None) => {
                    info!(
                        "[Worker {}] Logic disabled; skipping JS bootstrap",
                        worker_id
                    )
                    .with_appid(lxapp.appid.clone());
                }
                Err(e) => {
                    error!("[Worker {}] Failed to load logic source: {}", worker_id, e)
                        .with_appid(lxapp.appid.clone());
                }
            }

            *current_ctx = Some(ctx.clone());
            starting.started = true;
        }
        ServiceMessage::TerminateAppSvc { lxapp, ack_tx, .. } => {
            if let Some(ctx) = current_ctx.as_ref() {
                shutdown_js_context(ctx).await;
                *current_ctx = None;
                info!("[Worker {}] Removed LxApp context ", worker_id)
                    .with_appid(lxapp.appid.clone());
            }
            // Clear guards on app terminate so the previous LxAppCtx is dropped immediately.
            http::set_network_access_guard(Box::new(DenyAllNetworkAccessGuard));
            lxapp
                .logic_contexts
                .send_modify(|count| *count = count.saturating_sub(1));
            // ACK back to the caller that cleanup is complete
            let _ = ack_tx.send(());
        }
        ServiceMessage::CreatePage {
            lxapp,
            path,
            page_instance_id,
            ack_tx,
        } => {
            let result = if let Some(ctx) = current_ctx.as_ref() {
                // A CreatePage for an older session can land on the recycled
                // worker after its app context was replaced; like TerminatePage,
                // drop it quietly instead of failing against the new context.
                let same_app = LxApp::from_ctx(ctx)
                    .map(|ctx_app| ctx_app.session.id == lxapp.session.id)
                    .unwrap_or(false);
                if !same_app {
                    info!(
                        "[Worker {}] Ignored CreatePage for different LxApp instance",
                        worker_id
                    )
                    .with_appid(lxapp.appid.clone())
                    .with_path(path.clone());
                    let _ = ack_tx.send(Ok(()));
                    return;
                }
                debug!(
                    "[Worker {}] Creating page svc (instance {:?})",
                    worker_id, page_instance_id
                )
                .with_appid(lxapp.appid.clone())
                .with_path(path.clone());
                // The instance can be disposed between queueing and execution
                // (a relaunch tearing the stack down races a queued rebuild);
                // that is churn, not a failure.
                if let Some(id) = page_instance_id.as_deref()
                    && lxapp.get_page_by_instance_id_str(id).is_none()
                {
                    info!(
                        "[Worker {}] Skipped CreatePage for disposed instance {}",
                        worker_id, id
                    )
                    .with_appid(lxapp.appid.clone())
                    .with_path(path.clone());
                    let _ = ack_tx.send(Err("page instance disposed".to_string()));
                    return;
                }
                match PageSvc::create_in_ctx(ctx, &path, page_instance_id.as_deref()).await {
                    Ok(()) => Ok(()),
                    Err(e) => {
                        let msg = e.to_string();
                        // The instance can also be disposed DURING creation
                        // (the preflight raced the disposal) — still churn.
                        let disposed_during_create = page_instance_id
                            .as_deref()
                            .is_some_and(|id| lxapp.get_page_by_instance_id_str(id).is_none());
                        if disposed_during_create {
                            info!(
                                "[Worker {}] Dropped CreatePage for instance disposed mid-create: {}",
                                worker_id, msg
                            )
                            .with_appid(lxapp.appid.clone())
                            .with_path(&path);
                        } else {
                            error!("[Worker {}] create_in_ctx failed: {}", worker_id, e)
                                .with_appid(lxapp.appid.clone())
                                .with_path(&path);
                        }
                        Err(msg)
                    }
                }
            } else {
                let msg = "JS context not available".to_string();
                error!("[Worker {}] create_in_ctx: {}", worker_id, msg)
                    .with_appid(lxapp.appid.clone())
                    .with_path(&path);
                Err(msg)
            };
            let _ = ack_tx.send(result);
        }
        ServiceMessage::TerminatePage {
            lxapp,
            path,
            page_instance_id,
        } => {
            if let Some(ctx) = current_ctx.as_ref() {
                // Ensure this TerminatePage belongs to the same LxApp
                let same_app = LxApp::from_ctx(ctx)
                    .map(|ctx_app| ctx_app.session.id == lxapp.session.id)
                    .unwrap_or(false);
                if !same_app {
                    info!(
                        "[Worker {}] Ignored TerminatePage for different LxApp instance",
                        worker_id
                    )
                    .with_appid(lxapp.appid.clone())
                    .with_path(path.clone());
                    return;
                }

                // Services register under their instance id alone; a path can
                // have several live instances.
                let page_svc = with_page_svc_map(ctx, |page_svc_map| {
                    Ok(page_instance_id
                        .as_deref()
                        .and_then(|id| page_svc_map.borrow_mut().remove(id)))
                })
                .unwrap_or(None);

                if let Some(page_svc) = page_svc {
                    page_svc.mark_terminated();
                    page_svc
                        .close_channels(bridge::RpcError::new(
                            code::ABORT,
                            Some("Page terminated".to_string()),
                        ))
                        .await;
                    // Instance-scoped: terminating one instance must not clear
                    // a same-path sibling's subscriptions.
                    event_bus::clear_page(ctx, &page_svc.get_page().instance_id_string());
                    if page_svc.lifecycle_pending() {
                        runtime_ctx::retire_page_svc(ctx, page_svc.clone());
                    } else {
                        // No owed `onUnload` will settle the opener's result.
                        page_svc.settle_result(ctx);
                        page_svc.release_js();
                    }

                    info!("[Worker {}] Removed page", worker_id)
                        .with_appid(lxapp.appid.clone())
                        .with_path(path);
                }
            }
        }
        ServiceMessage::CallAppSvcEvent { lxapp, event, args } => {
            if let Some(ctx) = current_ctx.as_ref() {
                // Ensure this event targets the same LxApp bound to ctx
                let same_app = LxApp::from_ctx(ctx)
                    .map(|ctx_app| ctx_app.session.id == lxapp.session.id)
                    .unwrap_or(false);
                if same_app {
                    // Don't block the worker message pump on user JS lifecycle handlers.
                    // If an app handler awaits network/IO, blocking here can starve bridge handshake
                    // and other view messages, causing "Handshake timeout" even when transport is OK.
                    context_lifecycle::spawn(ctx, move |ctx| async move {
                        match event {
                            AppServiceEvent::OnLaunch => {
                                launch(&ctx, &lxapp, worker_id, args).await;
                            }
                            AppServiceEvent::OnOpen => {
                                lxapp.wait_launch_settled().await;
                                let appid = lxapp.appid.clone();
                                let question = args.clone();
                                // An open that asks nothing only waits for `onLaunch`.
                                let answer = match question_of(&question)["request"].is_null() {
                                    true => None,
                                    false => {
                                        handle_app_service_event(
                                            worker_id, &ctx, appid, event, args,
                                        )
                                        .await
                                    }
                                };
                                let answer = Answer::from_json(answer);
                                take_answer(&ctx, &lxapp, &question, answer).await;
                            }
                            _ => {
                                let appid = lxapp.appid.clone();
                                handle_app_service_event(worker_id, &ctx, appid, event, args).await;
                            }
                        }
                    });
                }
            }
        }
        ServiceMessage::CallPageSvc {
            lxapp,
            path,
            page_instance_id,
            source,
        } => {
            if let Some(ctx) = current_ctx.as_ref() {
                match source {
                    PageSvcSource::Bridge { message } => {
                        let page_svc = with_page_svc_map(ctx, |page_svc_map| {
                            Ok(page_instance_id
                                .as_deref()
                                .and_then(|id| page_svc_map.borrow().get(id).cloned()))
                        })
                        .unwrap_or(None);

                        if let Some(page_svc) = page_svc {
                            if let Err(e) = handle_bridge_source(&page_svc, *message).await {
                                let page = page_svc.get_page();
                                if page.document_is_departing() || !page.has_webview() {
                                    debug!(
                                        "[Worker {}] Dropping bridge response for departed page: {}",
                                        worker_id, e
                                    )
                                    .with_appid(lxapp.appid.clone())
                                    .with_path(path.clone());
                                } else {
                                    error!(
                                        "[Worker {}] Handle bridge message error: {}",
                                        worker_id, e
                                    )
                                    .with_appid(lxapp.appid.clone())
                                    .with_path(path.clone());
                                }
                            }
                        } else {
                            info!(
                                "[Worker {}] Refusing bridge message: page service not loaded",
                                worker_id
                            )
                            .with_appid(lxapp.appid.clone())
                            .with_path(path);
                            // A View connects once its service is there, so none is on its way.
                            if let Some(page) = page_instance_id
                                .and_then(|id| lxapp.get_page_by_instance_id_str(&id))
                            {
                                let _ = page.bridge().refuse(&page, *message);
                            }
                        }
                    }
                    PageSvcSource::Native { name, args } => {
                        let page_svc = with_page_svc_map(ctx, |page_svc_map| {
                            Ok(page_instance_id
                                .as_deref()
                                .and_then(|id| page_svc_map.borrow().get(id).cloned()))
                        })
                        .unwrap_or(None);

                        if let Some(page_svc) = page_svc {
                            handle_native_source(&page_svc, lxapp.appid.clone(), name, args);
                        } else {
                            info!(
                                "[Worker {}] Dropping native call: page service not loaded",
                                worker_id
                            )
                            .with_appid(lxapp.appid.clone())
                            .with_path(path);
                        }
                    }
                }
            }
        }
        ServiceMessage::CallPageSvcEvent {
            lxapp,
            path,
            page_instance_id,
            event,
            args,
        } => {
            if let Some(ctx) = current_ctx.as_ref() {
                // Resolve PageSvc from registry
                let page_svc = with_page_svc_map(ctx, |page_svc_map| {
                    let page_svc_map = page_svc_map.borrow();
                    Ok(page_instance_id
                        .as_deref()
                        .and_then(|id| page_svc_map.get(id).cloned()))
                })
                .unwrap_or(None);

                if let Some(page_svc) = page_svc {
                    debug!(
                        "[Worker {}] page event '{}' → instance {}",
                        worker_id,
                        event,
                        page_svc.get_page().instance_id_string()
                    )
                    .with_appid(lxapp.appid.clone())
                    .with_path(path.clone());
                    // Keeps user lifecycle handlers off the worker pump while
                    // preserving per-page dispatch order.
                    page_svc.enqueue_lifecycle_event(ctx, event, args);
                } else {
                    info!(
                        "[Worker {}] Dropping page event: page service not loaded",
                        worker_id
                    )
                    .with_appid(lxapp.appid.clone())
                    .with_path(path);
                }
            }
        }
        ServiceMessage::DispatchAppBusEvent { lxapp, event } => {
            if let Some(ctx) = current_ctx.as_ref() {
                let same_app = LxApp::from_ctx(ctx)
                    .map(|ctx_app| ctx_app.session.id == lxapp.session.id)
                    .unwrap_or(false);
                if same_app {
                    // Don't block the worker message pump on user JS event handlers. Like app/page
                    // lifecycle events, event bus handlers can await network/IO and would
                    // otherwise starve view messages (including handshake retries).
                    let appid = lxapp.appid.clone();
                    context_lifecycle::spawn(ctx, move |ctx| async move {
                        if let Err(e) = event_bus::dispatch_app_bus_event(&ctx, &event).await {
                            error!(
                                "[Worker {}] Dispatch app bus event failed: {}",
                                worker_id, e
                            )
                            .with_appid(appid);
                        }
                    });
                }
            }
        }
        ServiceMessage::Eval {
            capture_calls,
            lxapp,
            script,
            tx,
        } => {
            let Some(ctx) = current_ctx.as_ref() else {
                let _ = tx.send(Err(EvalError::Unavailable(lingxia_error::Error::internal(
                    format!("logic runtime is not ready for {}", lxapp.appid),
                ))));
                return;
            };
            let same_app = LxApp::from_ctx(ctx)
                .map(|ctx_app| ctx_app.session.id == lxapp.session.id)
                .unwrap_or(false);
            if !same_app {
                let _ = tx.send(Err(EvalError::Unavailable(lingxia_error::Error::internal(
                    format!(
                        "logic runtime is bound to a different lxapp than {}",
                        lxapp.appid
                    ),
                ))));
                return;
            }
            // Off the message pump, like event handlers: a script that awaits
            // a View round trip (`page.flush()` after `setData`) needs the
            // pump to deliver the View's answer, and awaiting the eval here
            // would hold that answer behind it until the caller timed out.
            context_lifecycle::spawn(ctx, move |ctx| async move {
                let mut tx = tx;
                tokio::select! {
                    _ = tx.closed() => {},
                    result = eval_logic_script_inner(&ctx, &script, capture_calls) => {
                        let _ = tx.send(result);
                    }
                }
            });
        }
        ServiceMessage::RunInLogic { lxapp, job } => {
            let Some(ctx) = current_ctx.as_ref() else {
                return;
            };
            let same_app = LxApp::from_ctx(ctx)
                .map(|ctx_app| ctx_app.session.id == lxapp.session.id)
                .unwrap_or(false);
            // Dropping `job` unanswered tells its caller the Logic is gone.
            if same_app {
                job(ctx.clone());
            }
        }
        ServiceMessage::CallInLogic {
            lxapp,
            context,
            task,
        } => {
            let Some(ctx) = current_ctx.as_ref() else {
                return;
            };
            let same_app = LxApp::from_ctx(ctx)
                .map(|ctx_app| ctx_app.session.id == lxapp.session.id)
                .unwrap_or(false);
            // Off the pump, ungated: a dropped `task` tells its caller the context ended.
            if same_app {
                logic_call::spawn_in(ctx, context, task);
            }
        }
    }
}

/// Create a new mini-app service - enforces 1:1 appid->worker mapping
pub(crate) fn create_app_svc(
    lxapp: Arc<crate::lxapp::LxApp>,
    sender: &mpsc::Sender<ServiceMessage>,
    instance_assignments: &Arc<Mutex<HashMap<usize, WorkerAssignment>>>,
    free_workers: &Arc<Mutex<VecDeque<usize>>>,
) -> Result<(), lingxia_error::Error> {
    let _creation = crate::device::logic_creation_guard()?;
    let appid = lxapp.appid.clone();

    let key = lxapp.as_ref() as *const _ as usize;
    if reactivate_or_reuse_assignment(&lxapp, sender, instance_assignments, key)? {
        return Ok(());
    }

    // Check if we have free workers available
    let worker_id = {
        let mut free_workers_guard = free_workers.lock().unwrap();
        if free_workers_guard.is_empty() {
            return Err(lingxia_error::Error::new(
                lingxia_error::code::QUOTA,
                "No available workers for new mini-app",
            ));
        }
        free_workers_guard.pop_front().unwrap()
    };

    // Publish the worker mapping only after the CreateAppSvc message has been
    // enqueued. A concurrent page creation treats the mapping as readiness to
    // route CreatePage, so exposing it before this send can let CreatePage reach
    // the worker before Page.js and the app logic have registered page definitions.
    {
        let mut assignments = instance_assignments.lock().unwrap();
        if reactivate_or_reuse_locked(&lxapp, sender, &mut assignments, key)? {
            free_workers.lock().unwrap().push_front(worker_id);
            return Ok(());
        }
        lxapp.logic_contexts.send_modify(|count| *count += 1);
        if let Err(e) = sender.send(ServiceMessage::CreateAppSvc {
            lxapp: lxapp.clone(),
            context: begin_logic_context(&lxapp),
        }) {
            release_logic_context(&lxapp);
            free_workers.lock().unwrap().push_front(worker_id);
            return Err(e.into());
        }
        assignments.insert(key, WorkerAssignment::Active(worker_id));
    }

    info!("Assigned dedicated worker {} to app {}", worker_id, appid);
    Ok(())
}

fn reactivate_or_reuse_assignment(
    lxapp: &Arc<LxApp>,
    sender: &mpsc::Sender<ServiceMessage>,
    instance_assignments: &Arc<Mutex<HashMap<usize, WorkerAssignment>>>,
    key: usize,
) -> Result<bool, lingxia_error::Error> {
    let mut assignments = instance_assignments.lock().unwrap();
    reactivate_or_reuse_locked(lxapp, sender, &mut assignments, key)
}

fn reactivate_or_reuse_locked(
    lxapp: &Arc<LxApp>,
    sender: &mpsc::Sender<ServiceMessage>,
    assignments: &mut HashMap<usize, WorkerAssignment>,
    key: usize,
) -> Result<bool, lingxia_error::Error> {
    if lxapp.session.is_cancelled() {
        return Err(lingxia_error::Error::internal(
            "Cannot start a terminated LxApp session",
        ));
    }
    let Some(assignment) = assignments.get(&key).cloned() else {
        return Ok(false);
    };

    if matches!(assignment, WorkerAssignment::Terminating { .. }) {
        // The terminate message is already ahead of this create in the same
        // queue. Marking the assignment active also prevents its old ACK task
        // from releasing the worker after the new context has been requested.
        lxapp.logic_contexts.send_modify(|count| *count += 1);
        if let Err(e) = sender.send(ServiceMessage::CreateAppSvc {
            lxapp: lxapp.clone(),
            context: begin_logic_context(lxapp),
        }) {
            release_logic_context(lxapp);
            return Err(e.into());
        }
        assignments.insert(key, WorkerAssignment::Active(assignment.worker_id()));
        info!("Reactivating worker for app {}", lxapp.appid);
    } else {
        info!("Reusing existing worker for app {}", lxapp.appid);
    }
    Ok(true)
}

/// Terminate a mini-app service - breaks 1:1 mapping and returns worker to pool
pub(crate) fn terminate_app_svc(
    lxapp_arc: Arc<LxApp>,
    sender: &mpsc::Sender<ServiceMessage>,
    instance_assignments: &Arc<Mutex<HashMap<usize, WorkerAssignment>>>,
    free_workers: &Arc<Mutex<VecDeque<usize>>>,
    ack_timeout: Duration,
) -> Result<WorkerTermination, lingxia_error::Error> {
    let appid = lxapp_arc.appid.clone();
    let key = lxapp_arc.as_ref() as *const _ as usize;
    let (worker_id, token, rx, done_tx, completion) = {
        let mut assignments = instance_assignments.lock().unwrap();
        let Some(assignment) = assignments.get(&key).cloned() else {
            info!(
                "No active worker mapping for app {}; skipping terminate",
                appid
            );
            return Ok(WorkerTermination::completed());
        };
        if let WorkerAssignment::Terminating { completion, .. } = assignment {
            info!("Worker termination already pending for app {}", appid);
            return Ok(completion);
        }

        let worker_id = assignment.worker_id();
        let token = NEXT_TERMINATION_TOKEN.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        lxapp_arc.logic_context.store(0, Ordering::SeqCst);
        // Enqueue and publish Terminating under one lock so a concurrent reopen
        // cannot put CreateAppSvc ahead of this termination.
        sender.send(ServiceMessage::TerminateAppSvc {
            lxapp: lxapp_arc.clone(),
            worker_id,
            ack_tx: tx,
        })?;
        let (done_tx, completion) = WorkerTermination::pending();
        assignments.insert(
            key,
            WorkerAssignment::Terminating {
                worker_id,
                token,
                completion: completion.clone(),
            },
        );
        (worker_id, token, rx, done_tx, completion)
    };

    let assignments = instance_assignments.clone();
    let free_workers = free_workers.clone();
    crate::executor::spawn(await_termination_ack(
        appid,
        key,
        worker_id,
        token,
        rx,
        done_tx,
        assignments,
        free_workers,
        ack_timeout,
    ));

    Ok(completion)
}

async fn await_termination_ack(
    appid: String,
    key: usize,
    worker_id: usize,
    token: u64,
    mut rx: oneshot::Receiver<()>,
    done_tx: tokio::sync::watch::Sender<Option<Result<(), lingxia_error::Error>>>,
    assignments: Arc<Mutex<HashMap<usize, WorkerAssignment>>>,
    free_workers: Arc<Mutex<VecDeque<usize>>>,
    ack_timeout: Duration,
) {
    match tokio::time::timeout(ack_timeout, &mut rx).await {
        Ok(Ok(())) => {
            info!("Terminate ACK received").with_appid(appid.clone());
            let mut assignments = assignments.lock().unwrap();
            let released = take_terminated_assignment(&mut assignments, key, worker_id, token);
            if let Some(worker_id) = released {
                free_workers.lock().unwrap().push_back(worker_id);
                info!("Released dedicated worker {} from app {}", worker_id, appid);
                // Wake restart only after the worker can be assigned again. Keep
                // the mapping lock until then, including for repeated shutdowns.
                done_tx.send_replace(Some(Ok(())));
            } else {
                done_tx.send_replace(Some(Err(lingxia_error::Error::internal(
                    "Worker termination was superseded",
                ))));
            }
        }
        Ok(Err(_)) => {
            let quarantined =
                take_terminated_assignment(&mut assignments.lock().unwrap(), key, worker_id, token);
            if quarantined.is_some() {
                error!("Terminate ACK channel closed; quarantining worker {worker_id}")
                    .with_appid(appid);
            }
            done_tx.send_replace(Some(Err(lingxia_error::Error::internal(
                "Worker termination ACK channel closed",
            ))));
        }
        Err(_) => {
            let quarantined =
                take_terminated_assignment(&mut assignments.lock().unwrap(), key, worker_id, token);
            done_tx.send_replace(Some(Err(lingxia_error::Error::internal(
                "Worker termination ACK timed out",
            ))));
            if quarantined.is_none() {
                return;
            }

            error!("Terminate ACK timeout; quarantining worker {worker_id}")
                .with_appid(appid.clone());
            // The terminate message carries its original worker id, so it still
            // reaches the quarantined worker after this assignment is removed.
            // A late ACK proves cleanup completed and makes reuse safe again.
            match rx.await {
                Ok(()) => {
                    free_workers.lock().unwrap().push_back(worker_id);
                    info!(
                        "Released quarantined worker {} after late ACK for app {}",
                        worker_id, appid
                    );
                }
                Err(_) => {
                    error!("Quarantined worker {worker_id} never acknowledged termination")
                        .with_appid(appid);
                }
            }
        }
    }
}

fn take_terminated_assignment(
    assignments: &mut HashMap<usize, WorkerAssignment>,
    key: usize,
    worker_id: usize,
    token: u64,
) -> Option<usize> {
    if matches!(assignments.get(&key), Some(WorkerAssignment::Terminating {
        worker_id: assigned_worker, token: assigned_token, ..
    }) if *assigned_worker == worker_id && *assigned_token == token)
    {
        assignments
            .remove(&key)
            .map(|assignment| assignment.worker_id())
    } else {
        None
    }
}

pub(crate) fn restart_app_svc(
    lxapp: Arc<LxApp>,
    sender: &mpsc::Sender<ServiceMessage>,
    instance_assignments: &Arc<Mutex<HashMap<usize, WorkerAssignment>>>,
) -> Result<(), lingxia_error::Error> {
    let _creation = crate::device::logic_creation_guard()?;
    let key = lxapp.as_ref() as *const _ as usize;
    let mut assignments = instance_assignments.lock().unwrap();
    let Some(assignment) = assignments.get(&key).cloned() else {
        return Err(lingxia_error::Error::internal(format!(
            "No active worker mapping for app {}",
            lxapp.appid
        )));
    };

    if lxapp.session.is_cancelled() {
        return Err(lingxia_error::Error::internal(
            "Cannot restart a terminated LxApp session",
        ));
    }
    // Reserve the replacement before the old termination can acknowledge.
    lxapp.logic_contexts.send_modify(|count| *count += 1);
    let queued = if matches!(assignment, WorkerAssignment::Terminating { .. }) {
        sender
            .send(ServiceMessage::CreateAppSvc {
                lxapp: lxapp.clone(),
                context: begin_logic_context(&lxapp),
            })
            .map(|()| {
                assignments.insert(key, WorkerAssignment::Active(assignment.worker_id()));
            })
    } else {
        let (ack_tx, _ack_rx) = oneshot::channel();
        match sender.send(ServiceMessage::TerminateAppSvc {
            lxapp: lxapp.clone(),
            worker_id: assignment.worker_id(),
            ack_tx,
        }) {
            Ok(()) => sender.send(ServiceMessage::CreateAppSvc {
                lxapp: lxapp.clone(),
                context: begin_logic_context(&lxapp),
            }),
            Err(e) => Err(e),
        }
    };
    if let Err(e) = queued {
        release_logic_context(&lxapp);
        return Err(e.into());
    }
    Ok(())
}

/// Give back a Logic context reserved for a message that never reached the worker.
fn release_logic_context(lxapp: &LxApp) {
    lxapp
        .logic_contexts
        .send_modify(|count| *count = count.saturating_sub(1));
}

#[cfg(test)]
mod worker_assignment_tests {
    use super::{
        WorkerAssignment, WorkerTermination, await_termination_ack, take_terminated_assignment,
    };
    use std::collections::{HashMap, VecDeque};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    #[tokio::test(flavor = "current_thread")]
    async fn termination_ack_follows_context_task_cancellation() {
        use rong::{JSEngine, RongJS};
        use std::sync::atomic::{AtomicBool, Ordering};
        tokio::task::LocalSet::new()
            .run_until(async {
                let root = tempfile::tempdir().unwrap();
                let platform = Arc::new(
                    lingxia_platform::Platform::new(
                        root.path().join("data").display().to_string(),
                        root.path().join("cache").display().to_string(),
                        "en-US".to_string(),
                    )
                    .unwrap(),
                );
                let appid = format!("app.lingxia.logic-termination.{}", uuid::Uuid::new_v4());
                crate::lxapp::register_synthetic_lxapp(appid.clone());
                let app = Arc::new(
                    crate::LxApp::new_with_session_class_for_test(
                        appid,
                        platform,
                        crate::appservice::LxAppWorkers::init(1).unwrap(),
                        crate::lxapp::AppSessionClass::StandardApp,
                    )
                    .unwrap(),
                );
                app.bind_arc();
                let runtime = RongJS::runtime();
                let ctx = runtime.context();
                super::register_app_ctx(&ctx, &app);
                assert!(crate::LxApp::from_ctx(&ctx).is_ok());
                let dropped = Arc::new(AtomicBool::new(false));
                struct Pending(Arc<AtomicBool>);
                impl Drop for Pending {
                    fn drop(&mut self) {
                        self.0.store(true, Ordering::SeqCst);
                    }
                }
                let pending = Pending(dropped.clone());
                ctx.spawn_task(async move {
                    let _pending = pending;
                    std::future::pending::<()>().await;
                });
                tokio::task::yield_now().await;
                app.logic_contexts.send_replace(1);
                app.session.cancel();
                assert!(
                    crate::LxApp::from_ctx(&ctx).is_err(),
                    "native access must stop before worker teardown"
                );
                let (ack_tx, ack_rx) = tokio::sync::oneshot::channel();
                let mut current = Some(ctx);
                super::lxapp_service_handler(
                    0,
                    runtime,
                    super::ServiceMessage::TerminateAppSvc {
                        lxapp: app.clone(),
                        worker_id: 0,
                        ack_tx,
                    },
                    &mut current,
                )
                .await;
                ack_rx.await.unwrap();
                assert!(current.is_none());
                assert!(dropped.load(Ordering::SeqCst));
                assert_eq!(*app.logic_contexts.borrow(), 0);
            })
            .await;
    }

    /// An eval must not hold the worker's message pump: a script that waits
    /// for something only a later message delivers (a View answer to
    /// `page.flush()`, here a second eval) would otherwise wait until its
    /// caller gave up, and every message behind it with it.
    #[tokio::test(flavor = "current_thread")]
    async fn an_awaiting_eval_leaves_the_message_pump_free() {
        use rong::{JSEngine, RongJS};
        tokio::task::LocalSet::new()
            .run_until(async {
                let root = tempfile::tempdir().unwrap();
                let platform = Arc::new(
                    lingxia_platform::Platform::new(
                        root.path().join("data").display().to_string(),
                        root.path().join("cache").display().to_string(),
                        "en-US".to_string(),
                    )
                    .unwrap(),
                );
                let appid = format!("app.lingxia.logic-eval.{}", uuid::Uuid::new_v4());
                crate::lxapp::register_synthetic_lxapp(appid.clone());
                let app = Arc::new(
                    crate::LxApp::new_with_session_class_for_test(
                        appid,
                        platform,
                        crate::appservice::LxAppWorkers::init(1).unwrap(),
                        crate::lxapp::AppSessionClass::StandardApp,
                    )
                    .unwrap(),
                );
                app.bind_arc();
                let runtime = RongJS::runtime();
                let ctx = runtime.context();
                super::register_app_ctx(&ctx, &app);
                let mut current = Some(ctx);
                let eval = |script: &str| {
                    let (tx, rx) = tokio::sync::oneshot::channel();
                    let message = super::ServiceMessage::Eval {
                        capture_calls: false,
                        lxapp: app.clone(),
                        script: script.to_string(),
                        tx,
                    };
                    (message, rx)
                };

                let (waiting, waiting_rx) =
                    eval("new Promise((resolve) => { globalThis.__release = resolve; })");
                tokio::time::timeout(
                    Duration::from_secs(5),
                    super::lxapp_service_handler(0, runtime.clone(), waiting, &mut current),
                )
                .await
                .expect("the pump took the next message while the eval waited");

                let (release, release_rx) = eval("(globalThis.__release('seven'), 'released')");
                super::lxapp_service_handler(0, runtime.clone(), release, &mut current).await;
                assert_eq!(
                    tokio::time::timeout(Duration::from_secs(5), release_rx)
                        .await
                        .unwrap()
                        .unwrap()
                        .unwrap(),
                    "\"released\""
                );
                assert_eq!(
                    tokio::time::timeout(Duration::from_secs(5), waiting_rx)
                        .await
                        .unwrap()
                        .unwrap()
                        .unwrap(),
                    "\"seven\""
                );
            })
            .await;
    }

    /// A JS function native calls (a setData ack resolving `page.flush()`)
    /// only queues its promise continuations, and Rong's own fallback drains
    /// them every 50 ms. The pump must run them before taking the next message.
    /// An engine that drains on its own when the outermost call returns passes as well.
    #[tokio::test(flavor = "current_thread")]
    async fn the_pump_runs_continuations_queued_by_native_js_calls() {
        use rong::{JSEngine, JSFunc, RongJS, Source};
        tokio::task::LocalSet::new()
            .run_until(async {
                let root = tempfile::tempdir().unwrap();
                let platform = Arc::new(
                    lingxia_platform::Platform::new(
                        root.path().join("data").display().to_string(),
                        root.path().join("cache").display().to_string(),
                        "en-US".to_string(),
                    )
                    .unwrap(),
                );
                let appid = format!("app.lingxia.logic-drain.{}", uuid::Uuid::new_v4());
                crate::lxapp::register_synthetic_lxapp(appid.clone());
                let app = Arc::new(
                    crate::LxApp::new_with_session_class_for_test(
                        appid,
                        platform,
                        crate::appservice::LxAppWorkers::init(1).unwrap(),
                        crate::lxapp::AppSessionClass::StandardApp,
                    )
                    .unwrap(),
                );
                app.bind_arc();
                let runtime = RongJS::runtime();
                let ctx = runtime.context();
                super::register_app_ctx(&ctx, &app);
                ctx.eval::<()>(Source::from_bytes(
                    "globalThis.__done = false; \
                     new Promise((resolve) => { globalThis.__resolve = resolve; }) \
                         .then(() => { globalThis.__done = true; });",
                ))
                .unwrap();
                let done = || ctx.global().get::<_, bool>("__done").unwrap();

                // An engine that drains when the outermost native call returns
                // may already have run it; the pump must cover the one that
                // does not.
                let resolve = ctx.global().get::<_, JSFunc>("__resolve").unwrap();
                resolve.call::<_, ()>(None, ()).unwrap();

                let (tx, _rx) = tokio::sync::oneshot::channel();
                let message = super::ServiceMessage::Eval {
                    capture_calls: false,
                    lxapp: app.clone(),
                    script: "0".to_string(),
                    tx,
                };
                let mut current = Some(ctx.clone());
                super::lxapp_service_handler(0, runtime.clone(), message, &mut current).await;
                assert!(done());
            })
            .await;
    }

    /// A pending page action must not hold the pump either: the action may
    /// wait on work only a later message drives (an eval, a test clock tick,
    /// another action), which would otherwise queue behind it forever.
    #[tokio::test(flavor = "current_thread")]
    async fn a_pending_page_action_leaves_the_message_pump_free() {
        use crate::bridge::{AppServiceCommand, PendingRequestGuard, SessionWorkId};
        use rong::{JSEngine, RongJS, Source};
        tokio::task::LocalSet::new()
            .run_until(async {
                let root = tempfile::tempdir().unwrap();
                let platform = Arc::new(
                    lingxia_platform::Platform::new(
                        root.path().join("data").display().to_string(),
                        root.path().join("cache").display().to_string(),
                        "en-US".to_string(),
                    )
                    .unwrap(),
                );
                let appid = format!("app.lingxia.logic-action.{}", uuid::Uuid::new_v4());
                crate::lxapp::register_synthetic_lxapp(appid.clone());
                let app = crate::lxapp::TestApp(Arc::new(
                    crate::LxApp::new_with_session_class_for_test(
                        appid.clone(),
                        platform,
                        crate::appservice::LxAppWorkers::init(1).unwrap(),
                        crate::lxapp::AppSessionClass::StandardApp,
                    )
                    .unwrap(),
                ));
                app.bind_arc();
                let runtime = RongJS::runtime();
                let ctx = runtime.context();
                super::register_app_ctx(&ctx, &app);
                super::app::init(&ctx).unwrap();
                super::page::init(&ctx).unwrap();
                rong_modules::init(&ctx, super::RONG_MODULES).unwrap();
                let page = crate::page::PageInstance::new_headless(
                    appid.clone(),
                    "pages/home/index".to_string(),
                    &app,
                );
                let instance = page.instance_id_string();
                app.state
                    .lock()
                    .unwrap()
                    .pages_by_id
                    .lock()
                    .unwrap()
                    .insert(instance.clone(), page);
                let script = format!(
                    "__registerApp({{ onLaunch() {{}} }}); \
                     __registerPage('pages/home/index', {{ data: {{}}, actions: {{ \
                       async start() {{ \
                         await new Promise((resolve) => {{ globalThis.__release = resolve; }}); \
                         globalThis.__settled = true; \
                       }} }} }}); \
                     __LX_CREATE_PAGE__('pages/home/index', null, {instance:?});"
                );
                ctx.eval::<()>(Source::from_bytes(script)).unwrap();
                let mut current = Some(ctx);
                let bridge_message = |message| super::ServiceMessage::CallPageSvc {
                    lxapp: app.clone(),
                    path: "pages/home/index".to_string(),
                    page_instance_id: Some(instance.clone()),
                    source: super::PageSvcSource::Bridge {
                        message: Box::new(message),
                    },
                };
                let eval = |script: &str| {
                    let (tx, rx) = tokio::sync::oneshot::channel();
                    let message = super::ServiceMessage::Eval {
                        capture_calls: false,
                        lxapp: app.clone(),
                        script: script.to_string(),
                        tx,
                    };
                    (message, rx)
                };

                let work_id = SessionWorkId::for_test(1);
                super::lxapp_service_handler(
                    0,
                    runtime.clone(),
                    bridge_message(AppServiceCommand::BeginSessionWork { work_id }),
                    &mut current,
                )
                .await;
                let (cancel_rx, pending_request) =
                    PendingRequestGuard::detached_for_test("c1", work_id);
                tokio::time::timeout(
                    Duration::from_secs(5),
                    super::lxapp_service_handler(
                        0,
                        runtime.clone(),
                        bridge_message(AppServiceCommand::Req {
                            work_id: Some(work_id),
                            outbound: None,
                            id: "c1".to_string(),
                            method: "start".to_string(),
                            params: None,
                            cancel_rx,
                            pending_request,
                            sent_us: 0,
                        }),
                        &mut current,
                    ),
                )
                .await
                .expect("the pump took the next message while the action waited");

                let (release, release_rx) = eval(
                    "(async () => { \
                       while (!globalThis.__release) await Promise.resolve(); \
                       globalThis.__release(); \
                       return 'released'; \
                     })()",
                );
                super::lxapp_service_handler(0, runtime.clone(), release, &mut current).await;
                assert_eq!(
                    tokio::time::timeout(Duration::from_secs(5), release_rx)
                        .await
                        .expect("an eval ran while the action was pending")
                        .unwrap()
                        .unwrap(),
                    "\"released\""
                );
                let (settled, settled_rx) = eval(
                    "(async () => { \
                       while (!globalThis.__settled) await new Promise((r) => setTimeout(r, 1)); \
                       return globalThis.__settled; \
                     })()",
                );
                super::lxapp_service_handler(0, runtime.clone(), settled, &mut current).await;
                assert_eq!(
                    tokio::time::timeout(Duration::from_secs(5), settled_rx)
                        .await
                        .expect("the released action settled")
                        .unwrap()
                        .unwrap(),
                    "true"
                );
            })
            .await;
    }

    /// The View canceling a unary action aborts the `signal` the action takes second, so Logic
    /// stops the work rather than finishing into a call nobody awaits.
    #[tokio::test(flavor = "current_thread")]
    async fn a_canceled_action_aborts_its_signal() {
        use crate::bridge::{AppServiceCommand, PendingRequestGuard, SessionWorkId};
        use rong::{JSEngine, RongJS, Source};
        tokio::task::LocalSet::new()
            .run_until(async {
                let root = tempfile::tempdir().unwrap();
                let platform = Arc::new(
                    lingxia_platform::Platform::new(
                        root.path().join("data").display().to_string(),
                        root.path().join("cache").display().to_string(),
                        "en-US".to_string(),
                    )
                    .unwrap(),
                );
                let appid = format!("app.lingxia.action-signal.{}", uuid::Uuid::new_v4());
                crate::lxapp::register_synthetic_lxapp(appid.clone());
                let app = crate::lxapp::TestApp(Arc::new(
                    crate::LxApp::new_with_session_class_for_test(
                        appid.clone(),
                        platform,
                        crate::appservice::LxAppWorkers::init(1).unwrap(),
                        crate::lxapp::AppSessionClass::StandardApp,
                    )
                    .unwrap(),
                ));
                app.bind_arc();
                let runtime = RongJS::runtime();
                let ctx = runtime.context();
                super::register_app_ctx(&ctx, &app);
                super::app::init(&ctx).unwrap();
                super::page::init(&ctx).unwrap();
                rong_modules::init(&ctx, super::RONG_MODULES).unwrap();
                let page = crate::page::PageInstance::new_headless(
                    appid.clone(),
                    "pages/home/index".to_string(),
                    &app,
                );
                let instance = page.instance_id_string();
                app.state
                    .lock()
                    .unwrap()
                    .pages_by_id
                    .lock()
                    .unwrap()
                    .insert(instance.clone(), page);
                let script = format!(
                    "__registerApp({{ onLaunch() {{}} }}); \
                     __registerPage('pages/home/index', {{ data: {{}}, actions: {{ \
                       search(query, {{ signal }}) {{ \
                         globalThis.__query = query; \
                         return new Promise((resolve) => {{ \
                           signal.addEventListener('abort', () => {{ globalThis.__aborted = signal.reason.name; resolve(); }}); \
                         }}); \
                       }} }} }}); \
                     __LX_CREATE_PAGE__('pages/home/index', null, {instance:?});"
                );
                ctx.eval::<()>(Source::from_bytes(script)).unwrap();
                let mut current = Some(ctx);
                let bridge_message = |message| super::ServiceMessage::CallPageSvc {
                    lxapp: app.clone(),
                    path: "pages/home/index".to_string(),
                    page_instance_id: Some(instance.clone()),
                    source: super::PageSvcSource::Bridge {
                        message: Box::new(message),
                    },
                };
                let work_id = SessionWorkId::for_test(1);
                super::lxapp_service_handler(
                    0,
                    runtime.clone(),
                    bridge_message(AppServiceCommand::BeginSessionWork { work_id }),
                    &mut current,
                )
                .await;
                let (cancel_rx, pending_request, cancel) =
                    PendingRequestGuard::cancelable_for_test("s1", work_id);
                super::lxapp_service_handler(
                    0,
                    runtime.clone(),
                    bridge_message(AppServiceCommand::Req {
                        work_id: Some(work_id),
                        outbound: None,
                        id: "s1".to_string(),
                        method: "search".to_string(),
                        params: Some(crate::bridge::Payload::Json("\"tea\"".to_string())),
                        cancel_rx,
                        pending_request,
                        sent_us: 0,
                    }),
                    &mut current,
                )
                .await;
                // Cancel only once the action runs: a cancel before it starts never calls it.
                let (tx, rx) = tokio::sync::oneshot::channel();
                let started = super::ServiceMessage::Eval {
                    capture_calls: false,
                    lxapp: app.clone(),
                    script: "(async () => { \
                       while (globalThis.__query === undefined) await new Promise((r) => setTimeout(r, 1)); \
                       return true; \
                     })()"
                        .to_string(),
                    tx,
                };
                super::lxapp_service_handler(0, runtime.clone(), started, &mut current).await;
                tokio::time::timeout(Duration::from_secs(5), rx)
                    .await
                    .expect("the action started")
                    .unwrap()
                    .unwrap();
                cancel();
                let (tx, rx) = tokio::sync::oneshot::channel();
                let wait = super::ServiceMessage::Eval {
                    capture_calls: false,
                    lxapp: app.clone(),
                    script: "(async () => { \
                       while (globalThis.__aborted === undefined) await new Promise((r) => setTimeout(r, 1)); \
                       return [globalThis.__query, globalThis.__aborted]; \
                     })()"
                        .to_string(),
                    tx,
                };
                super::lxapp_service_handler(0, runtime.clone(), wait, &mut current).await;
                assert_eq!(
                    tokio::time::timeout(Duration::from_secs(5), rx)
                        .await
                        .expect("the action heard the cancel")
                        .unwrap()
                        .unwrap(),
                    "[\"tea\",\"AbortError\"]"
                );
            })
            .await;
    }

    /// Counts the Logic contexts whose last Rust owner let go.
    #[derive(Clone)]
    struct ReleaseProbe(Arc<std::sync::atomic::AtomicUsize>);

    impl rong::JSContextService for ReleaseProbe {
        fn on_shutdown(&self) {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// Every Logic context an app replaces (a relaunch, a dev reload, a
    /// profile rollback per spec) must be released with it: no page service,
    /// registry or task may keep a Rust handle to it. A page service used to
    /// hold its own JS object natively — a GC root on some engines — so the
    /// context stayed alive forever. Whether and when the engine then frees
    /// the context's heap is the engine's business; this checks our part.
    #[tokio::test(flavor = "current_thread")]
    async fn a_retired_logic_context_is_released() {
        use rong::{JSEngine, RongJS, Source};
        use std::sync::atomic::Ordering;
        const ROUNDS: usize = 16;
        tokio::task::LocalSet::new()
            .run_until(async {
                let root = tempfile::tempdir().unwrap();
                let platform = Arc::new(
                    lingxia_platform::Platform::new(
                        root.path().join("data").display().to_string(),
                        root.path().join("cache").display().to_string(),
                        "en-US".to_string(),
                    )
                    .unwrap(),
                );
                let appid = format!("app.lingxia.logic-release.{}", uuid::Uuid::new_v4());
                crate::lxapp::register_synthetic_lxapp(appid.clone());
                let app = crate::lxapp::TestApp(Arc::new(
                    crate::LxApp::new_with_session_class_for_test(
                        appid.clone(),
                        platform,
                        crate::appservice::LxAppWorkers::init(1).unwrap(),
                        crate::lxapp::AppSessionClass::StandardApp,
                    )
                    .unwrap(),
                ));
                app.bind_arc();
                let runtime = RongJS::runtime();
                let released = Arc::new(std::sync::atomic::AtomicUsize::new(0));
                for _ in 0..ROUNDS {
                    let ctx = runtime.context();
                    super::register_app_ctx(&ctx, &app);
                    super::app::init(&ctx).unwrap();
                    super::page::init(&ctx).unwrap();
                    super::plugin::init(&ctx).unwrap();
                    super::event_bus::init(&ctx);
                    rong_modules::init(&ctx, super::RONG_MODULES).unwrap();
                    // Bound first: a source-order test looks for the call text.
                    let capture_timers = super::page::capture_real_timers;
                    capture_timers(&ctx).unwrap();
                    ctx.set_service(ReleaseProbe(released.clone()));
                    let page = crate::page::PageInstance::new_headless(
                        appid.clone(),
                        "pages/home/index".to_string(),
                        &app,
                    );
                    let id = page.instance_id_string();
                    {
                        let state = app.state.lock().unwrap();
                        state.pages_by_id.lock().unwrap().insert(id.clone(), page);
                    }
                    let script = format!(
                        "__registerApp({{ onLaunch() {{}} }}); \
                         __registerPage('pages/home/index', {{ data: {{}}, onLoad() {{}} }}); \
                         (() => {{ \
                           const svc = __LX_CREATE_PAGE__('pages/home/index', null, {id:?}); \
                           svc.controller = new AbortController(); \
                           svc.ballast = Array.from({{ length: 20000 }}, (_, i) => ({{ i, s: 'x' + i }})); \
                           new Response('done'); \
                         }})();"
                    );
                    ctx.eval::<()>(Source::from_bytes(script)).unwrap();
                    // The registry's shared native root must survive a GC
                    // even when JavaScript itself holds no page reference.
                    runtime.run_gc();
                    let svc = super::with_page_svc_map(&ctx, |pages| {
                        Ok(pages.borrow().get(&id).and_then(|page| page.js_object()).unwrap())
                    }).unwrap();
                    let ballast: usize = ctx
                        .eval::<rong::JSFunc>(Source::from_bytes("(svc) => svc.ballast.length"))
                        .and_then(|read| read.call(None, (svc,)))
                        .unwrap();
                    assert_eq!(ballast, 20000, "GC must not collect a live page service");
                    let replaced = super::with_page_svc_map(&ctx, |pages| {
                        Ok(pages.borrow().get(&id).unwrap().clone())
                    }).unwrap();
                    ctx.eval::<()>(Source::from_bytes(format!(
                        "__LX_CREATE_PAGE__('pages/home/index', null, {id:?});"
                    ))).unwrap();
                    assert!(!replaced.holds_js(), "duplicate creation must release the old JS root");
                    drop(replaced);
                    runtime.run_gc();
                    app.logic_contexts.send_replace(1);
                    let (ack_tx, ack_rx) = tokio::sync::oneshot::channel();
                    let mut current = Some(ctx);
                    super::lxapp_service_handler(
                        0,
                        runtime.clone(),
                        super::ServiceMessage::TerminateAppSvc {
                            lxapp: app.clone(),
                            worker_id: 0,
                            ack_tx,
                        },
                        &mut current,
                    )
                    .await;
                    ack_rx.await.unwrap();
                    app.state.lock().unwrap().pages_by_id.lock().unwrap().remove(&id);
                }
                assert_eq!(
                    released.load(Ordering::SeqCst),
                    ROUNDS,
                    "every retired Logic context must lose its last Rust owner"
                );
            })
            .await;
    }

    #[test]
    fn reactivated_assignment_is_not_released_by_old_termination() {
        let mut assignments = HashMap::from([(7, WorkerAssignment::Active(3))]);

        assert_eq!(take_terminated_assignment(&mut assignments, 7, 3, 11), None);
        assert!(matches!(
            assignments.get(&7),
            Some(WorkerAssignment::Active(3))
        ));
    }

    #[test]
    fn only_matching_termination_releases_worker() {
        let mut assignments = HashMap::from([(
            7,
            WorkerAssignment::Terminating {
                worker_id: 3,
                token: 12,
                completion: WorkerTermination::completed(),
            },
        )]);

        assert_eq!(take_terminated_assignment(&mut assignments, 7, 3, 11), None);
        assert_eq!(
            take_terminated_assignment(&mut assignments, 7, 3, 12),
            Some(3)
        );
        assert!(!assignments.contains_key(&7));
    }

    #[tokio::test]
    async fn timeout_quarantines_worker_until_late_ack() {
        let (done_tx, completion) = WorkerTermination::pending();
        let assignments = Arc::new(Mutex::new(HashMap::from([(
            7,
            WorkerAssignment::Terminating {
                worker_id: 3,
                token: 12,
                completion: completion.clone(),
            },
        )])));
        let free_workers = Arc::new(Mutex::new(VecDeque::new()));
        let (tx, rx) = tokio::sync::oneshot::channel();

        let wait = tokio::spawn(await_termination_ack(
            "test.app".to_string(),
            7,
            3,
            12,
            rx,
            done_tx,
            assignments.clone(),
            free_workers.clone(),
            Duration::from_millis(1),
        ));
        tokio::time::timeout(Duration::from_secs(1), async {
            loop {
                let quarantined = !assignments.lock().unwrap().contains_key(&7);
                if quarantined {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("worker assignment should be quarantined after the ACK timeout");

        assert!(!assignments.lock().unwrap().contains_key(&7));
        assert!(free_workers.lock().unwrap().is_empty());
        assert!(completion.clone().wait().await.is_err());

        tx.send(()).unwrap();
        wait.await.unwrap();
        assert!(
            completion.wait().await.is_err(),
            "late ACK must not revive a timed-out restart"
        );
        assert_eq!(free_workers.lock().unwrap().pop_front(), Some(3));
    }

    #[tokio::test]
    async fn closed_ack_fails_restart_without_releasing_worker() {
        let (done_tx, completion) = WorkerTermination::pending();
        let assignments = Arc::new(Mutex::new(HashMap::from([(
            7,
            WorkerAssignment::Terminating {
                worker_id: 3,
                token: 12,
                completion: completion.clone(),
            },
        )])));
        let free_workers = Arc::new(Mutex::new(VecDeque::new()));
        let (tx, rx) = tokio::sync::oneshot::channel();
        drop(tx);
        await_termination_ack(
            "test.app".into(),
            7,
            3,
            12,
            rx,
            done_tx,
            assignments,
            free_workers.clone(),
            Duration::from_secs(1),
        )
        .await;
        assert!(completion.wait().await.is_err());
        assert!(free_workers.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn acknowledged_termination_releases_worker_immediately() {
        let (done_tx, completion) = WorkerTermination::pending();
        let assignments = Arc::new(Mutex::new(HashMap::from([(
            7,
            WorkerAssignment::Terminating {
                worker_id: 3,
                token: 12,
                completion: completion.clone(),
            },
        )])));
        let free_workers = Arc::new(Mutex::new(VecDeque::new()));
        let (tx, rx) = tokio::sync::oneshot::channel();
        tx.send(()).unwrap();

        await_termination_ack(
            "test.app".to_string(),
            7,
            3,
            12,
            rx,
            done_tx,
            assignments.clone(),
            free_workers.clone(),
            Duration::from_secs(1),
        )
        .await;

        completion.wait().await.unwrap();
        assert!(!assignments.lock().unwrap().contains_key(&7));
        assert_eq!(free_workers.lock().unwrap().pop_front(), Some(3));
    }
}

#[cfg(test)]
mod eval_script_shape_tests {
    use super::script_looks_like_function_body;

    #[test]
    fn await_without_semicolon_is_a_function_body() {
        assert!(script_looks_like_function_body(
            r#"await lx.control.preferences.language.set("zh-CN")"#
        ));
        assert!(script_looks_like_function_body(
            "await(lx.control.cache.clear())"
        ));
    }

    #[test]
    fn return_and_declarations_are_function_bodies() {
        assert!(script_looks_like_function_body(
            "return lx.control.preferences.language.get()"
        ));
        assert!(script_looks_like_function_body("const x = 1; return x"));
    }

    #[test]
    fn a_plain_expression_is_not_a_function_body() {
        assert!(!script_looks_like_function_body("lx.host.info"));
    }

    /// The runtime's `LxError` class, as the Logic runtime registers it.
    const LX_ERROR_CLASS: &str =
        "globalThis[Symbol.for('lingxia.LxError')] = class LxError extends Error {};";

    /// An `LxError` reaches the eval caller with its code and data; another object with a `code`
    /// is `E_INTERNAL`.
    #[test]
    fn a_coded_rejection_keeps_its_code_and_data() {
        use rong::{Rong, RongJS};
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let thrown = rt.block_on(async {
            let pool = Rong::<RongJS>::builder()
                .shared()
                .workers(1)
                .build()
                .unwrap();
            let worker = pool.worker(0).unwrap();
            let handle = worker
                .spawn(
                    async move |js_runtime, _receiver| -> rong::JSResult<Vec<lingxia_error::Error>> {
                        let ctx = js_runtime.context();
                        ctx.eval::<()>(rong::Source::from_bytes(LX_ERROR_CLASS))?;
                        let mut thrown = Vec::new();
                        for class in ["globalThis[Symbol.for('lingxia.LxError')]", "Error"] {
                            let script = format!(
                                "(async () => {{ const e = new ({class})('Wi-Fi is off'); \
                                 e.code = 'E_INVALID_STATE'; e.data = {{ ssid: 'home' }}; throw e; }})()"
                            );
                            let super::EvalError::Thrown(error) =
                                super::eval_logic_script_inner(&ctx, &script, false)
                                    .await
                                    .unwrap_err()
                            else {
                                panic!("the script's throw must be reported as thrown");
                            };
                            thrown.push(error);
                        }
                        Ok(thrown)
                    },
                )
                .await
                .unwrap();
            let thrown = handle.join().await.unwrap();
            pool.shutdown().unwrap();
            thrown
        });
        let [lx, plain] = &thrown[..] else {
            panic!("two throws: {thrown:?}");
        };
        assert_eq!(lx.code(), "E_INVALID_STATE");
        assert_eq!(lx.message(), "Wi-Fi is off");
        assert_eq!(lx.data(), Some(&serde_json::json!({ "ssid": "home" })));
        assert_eq!(plain.code(), "E_INTERNAL");
    }

    /// A rethrown Web `AbortError` or `TimeoutError` keeps its meaning; another Web error is
    /// `E_INTERNAL`.
    #[test]
    fn a_rethrown_web_abort_keeps_its_meaning() {
        use rong::{Rong, RongJS};
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let codes = rt.block_on(async {
            let pool = Rong::<RongJS>::builder()
                .shared()
                .workers(1)
                .build()
                .unwrap();
            let worker = pool.worker(0).unwrap();
            let handle = worker
                .spawn(
                    async move |js_runtime, _receiver| -> rong::JSResult<Vec<String>> {
                        let ctx = js_runtime.context();
                        ctx.eval::<()>(rong::Source::from_bytes(LX_ERROR_CLASS))?;
                        let mut codes = Vec::new();
                        for name in ["AbortError", "TimeoutError", "TypeError"] {
                            let script = format!(
                                "(async () => {{ const e = new Error('fetch ended'); \
                                 e.name = '{name}'; throw e; }})()"
                            );
                            let super::EvalError::Thrown(error) =
                                super::eval_logic_script_inner(&ctx, &script, false)
                                    .await
                                    .unwrap_err()
                            else {
                                panic!("the script's throw must be reported as thrown");
                            };
                            codes.push(error.code().to_string());
                        }
                        Ok(codes)
                    },
                )
                .await
                .unwrap();
            let codes = handle.join().await.unwrap();
            pool.shutdown().unwrap();
            codes
        });
        assert_eq!(codes, ["E_ABORT", "E_TIMEOUT", "E_INTERNAL"]);
    }
}

/// Wrapper for LxApp to implement external traits
#[derive(Clone)]
struct LxAppCtx {
    lxapp: Arc<LxApp>,
}

#[derive(Debug)]
struct DenyAllNetworkAccessGuard;

impl http::NetworkAccessGuard for DenyAllNetworkAccessGuard {
    fn check_access(&self, _domain: &str) -> JSResult<()> {
        Err(network_access_denied_error("network access is denied"))
    }
}

impl LxAppCtx {
    pub fn new(lxapp: Arc<LxApp>) -> Self {
        Self { lxapp }
    }
}

impl std::fmt::Debug for LxAppCtx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LxAppCtx")
            .field("appid", &self.lxapp.appid)
            .finish()
    }
}

impl http::NetworkAccessGuard for LxAppCtx {
    /// Check if the mini app has access to the specified domain
    /// Returns Ok(()) if access is granted, Err with error message if denied
    fn check_access(&self, domain: &str) -> JSResult<()> {
        if !self.lxapp.session.is_cancelled() && self.lxapp.is_domain_allowed(domain) {
            Ok(())
        } else {
            Err(network_access_denied_error(format!(
                "domain '{domain}' is not allowed by lxapp security policy"
            )))
        }
    }
}

fn network_access_denied_error(detail: impl AsRef<str>) -> RongJSError {
    HostError::new(rong::error::E_PERMISSION_DENIED, detail.as_ref()).into()
}
