//! The development and test network layer: interception of an lxapp's
//! Logic `fetch` and `Rong.SSE` and its GPU pages' `fetch` of http(s) URLs
//! (`NetworkDriver`, mocks, scenarios; the pages' in `view_fetch`), and the
//! traffic observer behind `lxdev network`. Development hosts and host
//! automation runs only; a shipped product never links it.
//!
//! `lingxia-automation` exposes the JS drivers through `lx.automation()`
//! and supplies their [`Policy`]; `lingxia-control-runtime` drives the dev
//! session half (`dev`).
//!
//! Routes live in a process table keyed by run and appid. Only a host
//! automation run can install them, and the run's finalization clears them,
//! so no route outlives the run that installed it; the one other owner is a
//! dev session's scenario (`dev`), which stands aside while a run is active.
//! Logic contexts get a thin `fetch` wrapper, and `Rong.SSE` a wrapper, whose
//! fast path is one atomic load while no route, run, mock or capture exists.
//! While a run is active the wrappers also log every call (`capture`) for
//! failure reports, and a contract capture (`captureResponses()`) keeps what
//! the app received for `lxdev test --openapi`. Recordings of real traffic
//! come from Rong's network observer (`observer`), which sees every request
//! that reaches the network whatever sent it; routes and mocks never do.

mod capture;
pub mod companion;
pub mod dev;
mod mocks;
mod native;
pub mod observer;
mod registry;
mod scenario;
mod test_scenario;
mod view_fetch;

pub use lingxia_control_protocol::mock::MockMode;
pub use native::{GrantWebDocument, NativeMocks, page_grants};
pub use test_scenario::{JSMockDriver, JSScenario};
pub use view_fetch::ViewFetches;

/// What the automation front-end decides for the JS drivers: how a message
/// becomes its coded error, and whether the calling context may drive an
/// lxapp. Installed once by `lingxia-automation`; until then every driver
/// call is refused.
pub struct Policy {
    pub error: fn(&str) -> rong::RongJSError,
    pub authorize: fn(&JSContext, &Arc<LxApp>) -> JSResult<()>,
}

static POLICY: std::sync::OnceLock<Policy> = std::sync::OnceLock::new();

/// Install the drivers' [`Policy`]; a second install is ignored.
pub fn set_policy(policy: Policy) {
    let _ = POLICY.set(policy);
}

pub(crate) fn auto_err(msg: impl AsRef<str>) -> rong::RongJSError {
    let msg = msg.as_ref();
    match POLICY.get() {
        Some(policy) => (policy.error)(msg),
        None => HostError::new(rong::error::E_INTERNAL, msg).into(),
    }
}

/// The driver's lxapp, once the caller may drive it.
pub(crate) fn upgrade_authorized(ctx: &JSContext, weak: &Weak<LxApp>) -> JSResult<Arc<LxApp>> {
    let app = weak
        .upgrade()
        .ok_or_else(|| auto_err("E_INVALID_STATE: automation owner LxApp has been released"))?;
    let policy = POLICY.get().ok_or_else(|| {
        auto_err("E_NOT_SUPPORTED: network automation is not installed in this host")
    })?;
    (policy.authorize)(ctx, &app)?;
    Ok(app)
}

/// A serde value as a JS value.
pub(crate) fn json_to_js(ctx: &JSContext, value: &Value) -> JSResult<JSValue> {
    use rong::{IntoJSValue, JSArray};
    Ok(match value {
        Value::Null => JSValue::null(ctx),
        Value::Bool(b) => (*b).into_js_value(ctx),
        Value::Number(n) => n.as_f64().unwrap_or(0.0).into_js_value(ctx),
        Value::String(s) => s.as_str().into_js_value(ctx),
        Value::Array(items) => {
            let arr = JSArray::new(ctx)?;
            for item in items {
                arr.push_value(json_to_js(ctx, item)?)?;
            }
            arr.into_js_value(ctx)
        }
        Value::Object(map) => {
            let obj = JSObject::new(ctx);
            for (k, v) in map {
                obj.set(k.as_str(), json_to_js(ctx, v)?)?;
            }
            obj.into_js_value()
        }
    })
}

/// Establish the test owner before its first line of JavaScript runs. An
/// empty owner keeps dev Function rules from answering during the run;
/// `mock` (`lxdev test --mock`) selects for the run over the session's
/// selection, on both halves. Without it the run sees the session's.
pub async fn prepare_test_owner(run_id: &str, mock: Option<MockMode>) -> Result<(), String> {
    use lingxia_control_protocol::mock::MockOwner;
    let owner = lingxia_control_protocol::scenario::test_owner(run_id);
    test_scenario::clear_functions_checked(&owner)
        .await
        .map_err(|err| format!("could not prepare the test Function owner: {err}"))?;
    if let Some(mode) = mock {
        registry::with_registry(|routes| {
            routes
                .mocks
                .select(MockOwner::Run(run_id.to_string()), mode, Vec::new())
        })?;
    }
    use lingxia_control_protocol::methods::session::companion as method;
    let unsupported = |err: companion::UpstreamError, what: &str| {
        if err.code == method::UNSUPPORTED {
            Ok(())
        } else {
            Err(format!("could not {what}: {}: {}", err.code, err.message))
        }
    };
    // `{ reset: false }` (a `shared` companion) still creates the owner.
    if let Err(err) =
        companion::request(method::MOCK_RESET, serde_json::json!({ "owner": owner })).await
    {
        return unsupported(err, "prepare the test Function mock owner");
    }
    let Some(mode) = mock else {
        return Ok(());
    };
    match companion::request(
        method::MOCK_SET,
        serde_json::json!({ "owner": owner, "mode": mode }),
    )
    .await
    {
        Ok(_) => Ok(()),
        Err(err) => unsupported(err, "select the test run's Function mocks"),
    }
}

/// Clear both companion overlays at run end. The host owns this transition;
/// CLI terminal observation is only an idempotent fallback.
pub async fn clear_test_owner(run_id: &str) -> Result<(), String> {
    use lingxia_control_protocol::methods::session::companion as method;
    let owner = lingxia_control_protocol::scenario::test_owner(run_id);
    let (scenario, mock) = tokio::join!(
        companion::request(
            method::SCENARIO_CLEAR,
            serde_json::json!({ "owner": owner.clone() }),
        ),
        companion::request(
            method::MOCK_SET,
            serde_json::json!({ "owner": owner, "mode": "default" }),
        ),
    );
    let confirmed = |phase: &str, result: Result<Value, companion::UpstreamError>| match result {
        Ok(_) => Ok(()),
        Err(err) if err.code == method::UNSUPPORTED && companion::upstream().is_some() => Ok(()),
        Err(err) => Err(format!("{phase}: {}: {}", err.code, err.message)),
    };
    confirmed("scenario clear", scenario)?;
    confirmed("mock owner drop", mock)
}

use lxapp::LxApp;
use mocks::MockDecision;
use registry::{
    AbortKind, Fulfill, MAX_DELAY_MS, ResponseBody, RouteAction, RouteSpec, SentRequest, SseAnswer,
    SseStep, UrlMatcher,
};
use rong::{
    AnyJSTypedArray, Class, HostError, JSArrayBuffer, JSContext, JSFunc, JSObject, JSResult,
    JSValue, Source, function::Optional, js_class, js_method,
};
use serde_json::Value;
use std::rc::Rc;
use std::sync::{Arc, Weak};

/// Admission of an install: the attempt it belongs to (`None`: the whole
/// run), or why it is refused.
pub(crate) type Admit = Arc<dyn Fn() -> Result<Option<u64>, String> + Send + Sync>;

/// Marks a host automation context with the run that owns its routes.
#[derive(Clone)]
pub(crate) struct NetworkRunScope {
    run_id: String,
    admit: Admit,
    live: Arc<dyn Fn() -> bool + Send + Sync>,
    revoke: Arc<dyn Fn(String) + Send + Sync>,
    scenario_lock: Arc<tokio::sync::Mutex<()>>,
}

/// Bind a host automation context to its run. Routes and scenarios
/// installed from this context belong to `run_id` and to the attempt `admit`
/// names, and are refused when it refuses; captures need `live`.
pub fn attach_run_scope(
    ctx: &JSContext,
    run_id: String,
    admit: impl Fn() -> Result<Option<u64>, String> + Send + Sync + 'static,
    live: impl Fn() -> bool + Send + Sync + 'static,
    revoke: impl Fn(String) + Send + Sync + 'static,
) {
    registry::with_registry(|routes| {
        routes.begin_run(&run_id);
        if let Some(dev) = &routes.dev {
            dev::warn(
                &dev.appid,
                format!(
                    "dev scenario {} stands aside while automation run {run_id} runs",
                    dev::label(dev)
                ),
            );
        }
    });
    ctx.set_state(NetworkRunScope {
        run_id,
        admit: Arc::new(admit),
        live: Arc::new(live),
        revoke: Arc::new(revoke),
        scenario_lock: Arc::new(tokio::sync::Mutex::new(())),
    });
}

/// Remove every route and request record a run owns. Called on every
/// terminal transition of the run.
pub fn clear_run(run_id: &str) {
    registry::with_registry(|routes| routes.clear_run(run_id));
    observer::drop_recording(run_id);
}

/// The run's scenario lock, when `ctx` is a host automation context.
pub fn scenario_lock(ctx: &JSContext) -> Option<Arc<tokio::sync::Mutex<()>>> {
    ctx.get_state::<NetworkRunScope>()
        .map(|scope| scope.scenario_lock.clone())
}

/// Remove the routes and scenarios attempt `attempt` of `run_id` installed,
/// including a scenario's `function` rules in the companion. Resolves how
/// many of each; a scenario the companion could not clear is an error.
/// `lock` is the run's scenario lock: a late install from the abandoned spec
/// settles before this touches the scenario or its admission.
pub async fn reclaim_attempt(
    lock: Option<Arc<tokio::sync::Mutex<()>>>,
    run_id: &str,
    attempt: u64,
) -> Result<(usize, usize), String> {
    let _guard = match &lock {
        Some(lock) => Some(lock.lock().await),
        None => None,
    };
    let (routes, scenarios, owns_pending) = registry::with_registry(|registry| {
        let (routes, scenarios) = registry.reclaim_attempt(run_id, attempt);
        // Pending set by a failed transition stays: only its clear reopens it.
        let owns_pending = scenarios.iter().any(|scenario| scenario.companion)
            && registry.scenario_pending.insert(run_id.to_string());
        (routes, scenarios, owns_pending)
    });
    let owner = lingxia_control_protocol::scenario::test_owner(run_id);
    for scenario in scenarios.iter().filter(|scenario| scenario.companion) {
        test_scenario::clear_functions_checked(&owner)
            .await
            .map_err(|err| {
                format!(
                    "the companion kept the function rules of {}: {err}",
                    scenario.label()
                )
            })?;
    }
    if owns_pending {
        registry::with_registry(|registry| {
            registry.scenario_pending.remove(run_id);
        });
    }
    Ok((routes, scenarios.len()))
}

/// Give a host run's `__LINGXIA_AUTOMATION_HOST__` the network plumbing the
/// test framework uses: `networkLog(sinceMs, limit?)` (the Logic `fetch`
/// calls a failed spec reports) and `networkRecord('start' | 'stop', name?)`
/// (`lxdev test --record-network`). `secrets` are masked in both.
pub fn attach_host_functions(
    ctx: &JSContext,
    host: &JSObject,
    run_id: &str,
    secrets: Vec<String>,
) -> JSResult<()> {
    let log_secrets = secrets.clone();
    host.set(
        "networkLog",
        JSFunc::new(
            ctx,
            move |ctx: JSContext, since: f64, limit: Option<f64>| -> JSResult<JSValue> {
                let since = if since.is_finite() && since > 0.0 {
                    since as u64
                } else {
                    0
                };
                let limit = limit
                    .filter(|limit| limit.is_finite() && *limit >= 0.0)
                    .map(|limit| limit as usize);
                json_to_js(&ctx, &dev::run_calls(since, limit, &log_secrets))
            },
        )?,
    )?;
    let run_id = run_id.to_string();
    host.set(
        "networkRecord",
        JSFunc::new(
            ctx,
            move |ctx: JSContext, command: String, name: Option<String>| -> JSResult<JSValue> {
                let value = dev::run_record(&run_id, &command, name.as_deref(), &secrets)
                    .map_err(auto_err)?;
                json_to_js(&ctx, &value)
            },
        )?,
    )?;
    Ok(())
}

fn run_scope(ctx: &JSContext) -> JSResult<NetworkRunScope> {
    ctx.get_state::<NetworkRunScope>().cloned().ok_or_else(|| {
        auto_err("network routes are available only inside a host automation run (lxdev test)")
    })
}

fn fetch_failed(kind: AbortKind) -> rong::RongJSError {
    fetch_failed_with(format!("aborted by test route: {}", kind.as_str()))
}

/// `TypeError: fetch failed` with `detail`: the shape of a transport
/// failure from Rong's `fetch`.
fn fetch_failed_with(detail: String) -> rong::RongJSError {
    HostError::new(rong::error::E_IO, "fetch failed")
        .with_name("TypeError")
        .with_data(rong::err_data!({ detail: (detail) }))
        .into()
}

// ----------------------------- driver side -----------------------------

#[js_class(clone)]
pub struct JSNetworkDriver {
    lxapp: Weak<LxApp>,
}

impl JSNetworkDriver {
    /// Authorization is checked per call, so reading `.network` never throws.
    pub fn new(lxapp: Weak<LxApp>) -> Self {
        Self { lxapp }
    }
}

#[js_class(rename = "NetworkDriver")]
impl JSNetworkDriver {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(HostError::new(
            rong::error::E_ILLEGAL_CONSTRUCTOR,
            "Use lx.automation().lxapp().network",
        )
        .into())
    }

    /// Install a route. The newest matching route handles a request.
    #[js_method]
    async fn route(
        &self,
        ctx: JSContext,
        pattern: JSValue,
        handler: JSObject,
    ) -> JSResult<JSObject> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let scope = run_scope(&ctx)?;
        let (matcher, method, times) = parse_pattern(pattern)?;
        let answers = parse_handler(&handler)?;
        let label = matcher.label();
        let spec = RouteSpec::new(matcher, method, times, answers);
        let appid = app.appid.clone();
        let id = registry::with_registry(|routes| {
            routes.install_admitted(&scope.run_id, &appid, spec, || (scope.admit)())
        })
        .map_err(auto_err)?;
        Ok(
            Class::lookup::<JSNetworkRoute>(&ctx)?.instance(JSNetworkRoute {
                id,
                run_id: scope.run_id,
                appid,
                pattern: label,
            }),
        )
    }

    /// Remove every route this run installed for the app.
    #[js_method(rename = "unrouteAll")]
    async fn unroute_all(&self, ctx: JSContext) -> JSResult<u32> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let scope = run_scope(&ctx)?;
        let removed =
            registry::with_registry(|routes| routes.remove_app(&scope.run_id, &app.appid));
        Ok(removed as u32)
    }

    /// Requests this run's routes matched for the app, oldest first. The log
    /// spans the whole run, across specs.
    #[js_method]
    async fn requests(&self, ctx: JSContext) -> JSResult<JSValue> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let scope = run_scope(&ctx)?;
        requests_js(&ctx, &scope.run_id, &app.appid, None)
    }

    /// Record the app's Logic `fetch` responses (status, content type, JSON
    /// body) until the run ends. `{ maxBodyBytes }` bounds each body.
    #[js_method(rename = "captureResponses")]
    async fn capture_responses(&self, ctx: JSContext, options: Optional<JSValue>) -> JSResult<()> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let scope = run_scope(&ctx)?;
        let limit = match options.0.and_then(JSValue::into_object) {
            None => capture::DEFAULT_CAPTURE_BODY_BYTES,
            Some(object) => match object.get_opt::<_, f64>("maxBodyBytes")? {
                None => capture::DEFAULT_CAPTURE_BODY_BYTES,
                Some(bytes) if bytes >= 1.0 && bytes.fract() == 0.0 => bytes as usize,
                Some(bytes) => {
                    return Err(auto_err(format!(
                        "E_INVALID_ARG: captureResponses maxBodyBytes must be a positive integer, got {bytes}"
                    )));
                }
            },
        };
        // Each call starts the spec's capture over: an unfinished call from before it no
        // longer counts as lost, nor does a loss not read yet.
        registry::with_registry(|routes| {
            routes
                .captures
                .enable(&scope.run_id, &app.appid, limit, || (scope.live)())?;
            routes.calls.begin_contract(&app.appid);
            Ok::<_, String>(())
        })
        .map_err(auto_err)
    }

    /// Wait (bounded) until the app has no `fetch` on the wire for `quietMs`
    /// running: work an app starts on its own (a relaunch reading its home) then
    /// lands before a spec installs routes it was never meant to meet. An open
    /// SSE connection does not count. Never fails on a busy app: resolves
    /// `{ idle: false, pending }` once `timeoutMs` runs out.
    #[js_method]
    async fn idle(&self, ctx: JSContext, options: Optional<JSValue>) -> JSResult<JSValue> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let (timeout_ms, quiet_ms) = match options.0.and_then(JSValue::into_object) {
            None => (3000, 200),
            Some(object) => {
                let read = |name: &str, default: f64, max: f64| -> JSResult<u64> {
                    let value = object.get_opt::<_, f64>(name)?.unwrap_or(default);
                    if !value.is_finite() || value.fract() != 0.0 || !(0.0..=max).contains(&value) {
                        return Err(auto_err(format!(
                            "E_INVALID_ARG: idle {name} must be an integer in 0..={max}"
                        )));
                    }
                    Ok(value as u64)
                };
                (
                    read("timeoutMs", 3000.0, 10000.0)?,
                    read("quietMs", 200.0, 1000.0)?,
                )
            }
        };
        let started = tokio::time::Instant::now();
        let deadline = started + std::time::Duration::from_millis(timeout_ms);
        let quiet = std::time::Duration::from_millis(quiet_ms);
        let mut quiet_since: Option<tokio::time::Instant> = None;
        let pending = loop {
            let pending =
                registry::with_registry(|routes| routes.calls.pending_fetches(&app.appid));
            let now = tokio::time::Instant::now();
            if pending.is_empty() {
                let since = *quiet_since.get_or_insert(now);
                if now.duration_since(since) >= quiet {
                    break pending;
                }
            } else {
                quiet_since = None;
            }
            if now >= deadline {
                break pending;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        };
        let idle = pending.is_empty();
        if !idle {
            let named: Vec<String> = pending
                .iter()
                .take(5)
                .map(|(method, url, age)| format!("{method} {url} ({age} ms)"))
                .collect();
            log::warn!(
                "{} network not idle after {timeout_ms} ms: {}",
                app.appid,
                named.join(", ")
            );
        }
        let list: Vec<Value> = pending
            .into_iter()
            .map(|(method, url, age)| serde_json::json!({ "method": method, "url": url, "ageMs": age }))
            .collect();
        json_to_js(
            &ctx,
            &serde_json::json!({
                "idle": idle,
                "waitedMs": started.elapsed().as_millis() as u64,
                "pending": list,
            }),
        )
    }

    /// Captured responses of the app in this run, oldest first; `{ since }`
    /// skips entries up to that `seq`. `{ waitMs }` first waits (bounded) for
    /// calls already in flight; one still unfinished is read next time.
    #[js_method]
    async fn responses(&self, ctx: JSContext, options: Optional<JSValue>) -> JSResult<JSValue> {
        let app = upgrade_authorized(&ctx, &self.lxapp)?;
        let scope = run_scope(&ctx)?;
        if !(scope.live)() {
            return Err(auto_err(
                "E_INVALID_STATE: the automation run that owns this driver has ended",
            ));
        }
        let (since, wait_ms) = match options.0.and_then(JSValue::into_object) {
            None => (0, 0),
            Some(object) => {
                let since = object
                    .get_opt::<_, f64>("since")?
                    .filter(|since| *since > 0.0)
                    .map_or(0, |since| since as u64);
                let wait = object.get_opt::<_, f64>("waitMs")?.unwrap_or(0.0);
                if !wait.is_finite() || wait.fract() != 0.0 || !(0.0..=3000.0).contains(&wait) {
                    return Err(auto_err(
                        "E_INVALID_ARG: responses waitMs must be an integer in 0..=3000",
                    ));
                }
                (since, wait as u64)
            }
        };
        if wait_ms > 0 {
            let pending =
                registry::with_registry(|routes| routes.calls.pending_contract_ids(&app.appid));
            let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(wait_ms);
            while tokio::time::Instant::now() < deadline
                && registry::with_registry(|routes| routes.calls.pending_contract_count(&pending))
                    > 0
            {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }
        // Each loss is reported once; later reads go on.
        let entries = registry::with_registry(|routes| {
            if routes.calls.take_incomplete_contract(&app.appid) {
                return Err(
                    "captured responses are incomplete: the call log evicted an unfinished response"
                        .to_string(),
                );
            }
            routes.captures.read(&scope.run_id, &app.appid, since)
        })
        .map_err(auto_err)?;
        let list: Vec<Value> = entries
            .into_iter()
            .map(|entry| {
                serde_json::json!({
                    "seq": entry.seq,
                    "method": entry.method,
                    "url": entry.url,
                    "source": entry.source.as_str(),
                    "pattern": entry.pattern,
                    "status": entry.status,
                    "contentType": entry.content_type,
                    "body": entry.body,
                    "bodyTruncated": entry.body_truncated,
                    "timestamp": entry.timestamp_ms,
                })
            })
            .collect();
        json_to_js(&ctx, &Value::Array(list))
    }
}

/// Handle returned by `route()`.
#[js_class(clone)]
pub struct JSNetworkRoute {
    id: u64,
    run_id: String,
    appid: String,
    pattern: String,
}

impl JSNetworkRoute {
    fn owned_scope(&self, ctx: &JSContext) -> JSResult<()> {
        let scope = run_scope(ctx)?;
        if scope.run_id == self.run_id {
            Ok(())
        } else {
            Err(auto_err(
                "E_INVALID_STATE: this route belongs to another automation run",
            ))
        }
    }
}

#[js_class(rename = "NetworkRoute")]
impl JSNetworkRoute {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(HostError::new(
            rong::error::E_ILLEGAL_CONSTRUCTOR,
            "Use lx.automation().lxapp().network.route()",
        )
        .into())
    }

    #[js_method(getter, enumerable)]
    fn id(&self) -> f64 {
        self.id as f64
    }

    #[js_method(getter, enumerable)]
    fn pattern(&self) -> String {
        self.pattern.clone()
    }

    /// Remove this route. Resolves `false` when it already expired
    /// (`times`) or was removed.
    #[js_method]
    async fn unroute(&self, ctx: JSContext) -> JSResult<bool> {
        self.owned_scope(&ctx)?;
        Ok(registry::with_registry(|routes| {
            routes.remove(&self.run_id, self.id)
        }))
    }

    /// Requests this route handled, oldest first.
    #[js_method]
    async fn requests(&self, ctx: JSContext) -> JSResult<JSValue> {
        self.owned_scope(&ctx)?;
        requests_js(&ctx, &self.run_id, &self.appid, Some(self.id))
    }

    /// `{ requests, droppedThrough }`: requests this route handled with a
    /// `seq` above `after`, oldest first, and the highest `seq` of its
    /// requests the bounded log dropped (0 when none).
    #[js_method(rename = "requestsAfter")]
    async fn requests_after(&self, ctx: JSContext, after: f64) -> JSResult<JSValue> {
        self.owned_scope(&ctx)?;
        let after = if after.is_finite() && after > 0.0 {
            after as u64
        } else {
            0
        };
        let window = registry::with_registry(|routes| {
            routes.requests_after(&self.run_id, &self.appid, Some(self.id), after)
        });
        let requests: Vec<Value> = window.entries.into_iter().map(request_json).collect();
        json_to_js(
            &ctx,
            &serde_json::json!({
                "requests": requests,
                "droppedThrough": window.dropped_through,
            }),
        )
    }
}

fn requests_js(
    ctx: &JSContext,
    run_id: &str,
    appid: &str,
    route: Option<u64>,
) -> JSResult<JSValue> {
    requests_js_filtered(ctx, run_id, appid, &|id| {
        route.is_none_or(|route| route == id)
    })
}

fn requests_js_filtered(
    ctx: &JSContext,
    run_id: &str,
    appid: &str,
    keep: &dyn Fn(u64) -> bool,
) -> JSResult<JSValue> {
    let entries = registry::with_registry(|routes| routes.requests(run_id, appid));
    let list: Vec<Value> = entries
        .into_iter()
        .filter(|entry| keep(entry.route_id))
        .map(request_json)
        .collect();
    json_to_js(ctx, &Value::Array(list))
}

fn request_json(entry: registry::RequestEntry) -> Value {
    serde_json::json!({
                "seq": entry.seq,
                "routeId": entry.route_id,
                "pattern": entry.pattern,
                "method": entry.method,
                "url": entry.url,
                "action": entry.action,
                "status": entry.status,
                "headers": entry
                    .request
                    .headers
                    .into_iter()
                    .map(|(name, value)| (name, Value::String(value)))
                    .collect::<serde_json::Map<_, _>>(),
                "body": entry.request.body,
                "bodyTruncated": entry.request.body_truncated,
                "timestamp": entry.timestamp_ms,
    })
}

type ParsedPattern = (UrlMatcher, Option<String>, Option<u32>);

/// `pattern` is a URL glob string, a `RegExp`, or `{ url, method?, times? }`.
fn parse_pattern(pattern: JSValue) -> JSResult<ParsedPattern> {
    if pattern.is_string() {
        let glob: String = pattern.to_rust()?;
        return Ok((UrlMatcher::glob(&glob).map_err(auto_err)?, None, None));
    }
    let object = pattern.into_object().ok_or_else(|| {
        auto_err("E_INVALID_ARG: route pattern must be a URL glob, a RegExp, or { url, method?, times? }")
    })?;
    if !object.has_property("url")? {
        return Ok((parse_url_matcher(object.into_js_value())?, None, None));
    }
    let matcher = parse_url_matcher(object.get::<_, JSValue>("url")?)?;
    let method = match object.get_opt::<_, String>("method")? {
        Some(method) => scenario::parse_method(&method).map_err(auto_err)?,
        None => None,
    };
    let times = match object.get_opt::<_, f64>("times")? {
        None => None,
        Some(times) if times >= 1.0 && times.fract() == 0.0 && times <= u32::MAX as f64 => {
            Some(times as u32)
        }
        Some(times) => {
            return Err(auto_err(format!(
                "E_INVALID_ARG: route times must be a positive integer, got {times}"
            )));
        }
    };
    Ok((matcher, method, times))
}

fn parse_url_matcher(value: JSValue) -> JSResult<UrlMatcher> {
    if value.is_string() {
        let glob: String = value.to_rust()?;
        return UrlMatcher::glob(&glob).map_err(auto_err);
    }
    let Some(object) = value.into_object() else {
        return Err(auto_err(
            "E_INVALID_ARG: route url must be a glob string or a RegExp",
        ));
    };
    match (
        object.get_opt::<_, String>("source")?,
        object.get_opt::<_, String>("flags")?,
    ) {
        (Some(source), Some(flags)) => UrlMatcher::regex(&source, &flags).map_err(auto_err),
        _ => Err(auto_err(
            "E_INVALID_ARG: route url must be a glob string or a RegExp",
        )),
    }
}

/// `{ status?, statusText?, headers?, body? | json?, contentType?, delayMs? }`
/// fulfills; `{ abort: 'failed' }` rejects like a network error;
/// `{ continue: true, patchJson? }` passes the request through, optionally
/// merge-patching the real JSON response; `{ hang: true }` never answers;
/// `{ sse: [...] }` streams events. The five are exclusive.
/// `{ sequence: [...] }` lists such answers, served in call order.
fn parse_handler(handler: &JSObject) -> JSResult<Vec<RouteAction>> {
    let binary = binary_body(handler)?;
    let json = handler.to_json_string().map_err(|err| {
        auto_err(format!(
            "E_INVALID_ARG: route handler must be JSON-compatible: {err}"
        ))
    })?;
    let value: Value = serde_json::from_str(&json).map_err(|err| {
        auto_err(format!(
            "E_INVALID_ARG: route handler must be JSON-compatible: {err}"
        ))
    })?;
    parse_answers(&value, binary).map_err(auto_err)
}

/// A single answer or a `sequence`. A binary top-level `body` belongs to a
/// single answer; sequence items take text and JSON bodies.
fn parse_answers(value: &Value, binary: Option<Vec<u8>>) -> Result<Vec<RouteAction>, String> {
    scenario::parse_answers_with(value, &|item| {
        let bytes = if std::ptr::eq(item, value) {
            binary.clone()
        } else {
            None
        };
        parse_handler_value(item, bytes)
    })
}

/// Bytes of an `ArrayBuffer` or typed-array `body`, which JSON would mangle.
fn binary_body(handler: &JSObject) -> JSResult<Option<Vec<u8>>> {
    if !handler.has_property("body")? {
        return Ok(None);
    }
    let body = handler.get::<_, JSValue>("body")?;
    if body.is_array_buffer() {
        return Ok(Some(body.to_rust::<JSArrayBuffer>()?.as_bytes().to_vec()));
    }
    if let Some(object) = body.into_object()
        && let Some(view) = AnyJSTypedArray::from_object(object)
    {
        return view
            .as_bytes()
            .map(|bytes| Some(bytes.to_vec()))
            .ok_or_else(|| auto_err("E_INVALID_ARG: route body buffer is detached"));
    }
    Ok(None)
}

const FULFILL_KEYS: [&str; 7] = [
    "status",
    "statusText",
    "headers",
    "body",
    "json",
    "contentType",
    "delayMs",
];

fn parse_handler_value(value: &Value, binary: Option<Vec<u8>>) -> Result<RouteAction, String> {
    let Value::Object(fields) = value else {
        return Err("route handler must be an object".into());
    };
    if let Some(unknown) = fields.keys().find(|key| {
        !FULFILL_KEYS.contains(&key.as_str())
            && !["abort", "continue", "hang", "patchJson", "sse"].contains(&key.as_str())
    }) {
        return Err(format!("unknown route handler option '{unknown}'"));
    }
    if let Some(items) = fields.get("sse") {
        return parse_sse(fields, items).map(RouteAction::Sse);
    }
    let fulfill_key = FULFILL_KEYS.iter().find(|key| fields.contains_key(**key));
    let patch = fields.get("patchJson");
    match fields.get("hang") {
        None => {}
        Some(Value::Bool(true)) => {
            if let Some(other) = fulfill_key.copied().or_else(|| {
                ["abort", "continue", "patchJson"]
                    .into_iter()
                    .find(|key| fields.contains_key(*key))
            }) {
                return Err(format!(
                    "route handler cannot combine hang with '{other}'; \
                     choose one of fulfill, abort, continue, or hang"
                ));
            }
            return Ok(RouteAction::Hang { token: 0 });
        }
        Some(other) => return Err(format!("route hang must be true, got {other}")),
    }
    if patch.is_some() && !fields.contains_key("continue") {
        return Err(
            "route patchJson patches the real response; pass it with continue: true".into(),
        );
    }
    let abort = match fields.get("abort") {
        None => None,
        Some(Value::String(kind)) => Some(
            AbortKind::parse(kind)
                .ok_or_else(|| format!("route abort must be 'failed', got '{kind}'"))?,
        ),
        Some(other) => return Err(format!("route abort must be 'failed', got {other}")),
    };
    let pass = match fields.get("continue") {
        None => false,
        Some(Value::Bool(true)) => true,
        Some(other) => return Err(format!("route continue must be true, got {other}")),
    };
    let exclusive = |chosen: &str| match fulfill_key {
        Some(key) => Err(format!(
            "route handler cannot combine {chosen} with the fulfill option '{key}'; \
             choose one of fulfill, abort, continue, or hang"
        )),
        None => Ok(()),
    };
    match (abort, pass) {
        (Some(_), true) => {
            Err("route handler cannot combine abort with continue; choose one of fulfill, abort, continue, or hang".into())
        }
        (Some(kind), false) => exclusive("abort").map(|()| RouteAction::Abort(kind)),
        (None, true) => exclusive("continue").and_then(|()| match patch {
            None => Ok(RouteAction::Continue),
            Some(patch) if patch.to_string().len() > registry::MAX_BODY_BYTES => Err(format!(
                "route patchJson exceeds the {}-byte limit",
                registry::MAX_BODY_BYTES
            )),
            Some(patch) => Ok(RouteAction::Patch(patch.clone())),
        }),
        (None, false) => parse_fulfill(fields, binary).map(RouteAction::Fulfill),
    }
}

fn parse_fulfill(
    fields: &serde_json::Map<String, Value>,
    binary: Option<Vec<u8>>,
) -> Result<Fulfill, String> {
    let status = match fields.get("status") {
        None => 200,
        Some(Value::Number(n)) => n
            .as_u64()
            .filter(|s| (200..=599).contains(s))
            .map(|s| s as u16)
            .ok_or_else(|| format!("route status must be an integer in 200..=599, got {n}"))?,
        Some(other) => return Err(format!("route status must be a number, got {other}")),
    };
    let status_text = match fields.get("statusText") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) if !text.contains(['\r', '\n']) => Some(text.clone()),
        Some(_) => return Err("route statusText must be a single-line string".into()),
    };
    let mut headers = parse_headers(fields)?;
    let (body, implied_type) = match (fields.get("json"), fields.get("body"), binary) {
        (Some(_), Some(_), _) => {
            return Err("route handler takes either body or json, not both".into());
        }
        (Some(json), None, _) => (
            Some(ResponseBody::Text(json.to_string())),
            Some("application/json"),
        ),
        (None, Some(_), Some(bytes)) => (Some(ResponseBody::Binary(bytes)), None),
        (None, None, _) | (None, Some(Value::Null), None) => (None, None),
        (None, Some(Value::String(text)), None) => (Some(ResponseBody::Text(text.clone())), None),
        (None, Some(_), None) => {
            return Err(
                "route body must be a string, ArrayBuffer, or Uint8Array; pass JSON values as json"
                    .into(),
            );
        }
    };
    let content_type = match fields.get("contentType") {
        None | Some(Value::Null) => implied_type.map(str::to_string),
        Some(Value::String(value)) => Some(value.clone()),
        Some(_) => return Err("route contentType must be a string".into()),
    };
    if let Some(content_type) = content_type
        && !headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("content-type"))
    {
        http::HeaderValue::try_from(content_type.as_str())
            .map_err(|_| "invalid route contentType".to_string())?;
        headers.push(("content-type".into(), content_type));
    }
    if let Some(body) = &body {
        if body.len() > registry::MAX_BODY_BYTES {
            return Err(format!(
                "route body exceeds the {}-byte limit",
                registry::MAX_BODY_BYTES
            ));
        }
        if !body.is_empty() && matches!(status, 204 | 205 | 304) {
            return Err(format!("a {status} response cannot have a body"));
        }
    }
    let delay_ms = parse_delay(fields.get("delayMs"), "route delayMs")?;
    Ok(Fulfill {
        status,
        status_text,
        headers,
        body: body.filter(|body| !body.is_empty() || !matches!(status, 204 | 205 | 304)),
        delay_ms,
    })
}

fn parse_headers(fields: &serde_json::Map<String, Value>) -> Result<Vec<(String, String)>, String> {
    let mut headers = Vec::new();
    match fields.get("headers") {
        None | Some(Value::Null) => {}
        Some(Value::Object(map)) => {
            for (name, value) in map {
                let Value::String(value) = value else {
                    return Err(format!("route header '{name}' must be a string"));
                };
                http::HeaderName::try_from(name.as_str())
                    .map_err(|_| format!("invalid route header name '{name}'"))?;
                http::HeaderValue::try_from(value.as_str())
                    .map_err(|_| format!("invalid value for route header '{name}'"))?;
                headers.push((name.clone(), value.clone()));
            }
        }
        Some(_) => return Err("route headers must be an object of strings".into()),
    }
    Ok(headers)
}

fn parse_delay(value: Option<&Value>, what: &str) -> Result<u32, String> {
    match value {
        None | Some(Value::Null) => Ok(0),
        Some(Value::Number(n)) => n
            .as_u64()
            .filter(|delay| *delay <= u64::from(MAX_DELAY_MS))
            .map(|delay| delay as u32)
            .ok_or_else(|| format!("{what} must be an integer in 0..={MAX_DELAY_MS} ms, got {n}")),
        Some(other) => Err(format!("{what} must be a number, got {other}")),
    }
}

/// Items one SSE answer may list.
const MAX_SSE_ITEMS: usize = 1_000;

/// `{ sse: [...], headers?, delayMs? }`: a `text/event-stream` answer.
fn parse_sse(fields: &serde_json::Map<String, Value>, items: &Value) -> Result<SseAnswer, String> {
    if let Some(other) = fields
        .keys()
        .find(|key| !["sse", "headers", "delayMs"].contains(&key.as_str()))
    {
        return Err(format!(
            "route handler cannot combine sse with '{other}'; an sse answer takes only headers and delayMs"
        ));
    }
    let Value::Array(items) = items else {
        return Err("route sse must be an array of events".into());
    };
    if items.len() > MAX_SSE_ITEMS {
        return Err(format!(
            "route sse may list at most {MAX_SSE_ITEMS} items, got {}",
            items.len()
        ));
    }
    let steps = items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            parse_sse_item(item, index + 1 == items.len())
                .map_err(|err| format!("sse[{index}]: {err}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut headers = parse_headers(fields)?;
    if !headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("content-type"))
    {
        headers.push(("content-type".into(), "text/event-stream".into()));
    }
    let size: usize = steps
        .iter()
        .filter_map(SseStep::frame)
        .map(|frame| frame.len())
        .sum();
    if size > registry::MAX_BODY_BYTES {
        return Err(format!(
            "route sse exceeds the {}-byte limit",
            registry::MAX_BODY_BYTES
        ));
    }
    Ok(SseAnswer {
        headers,
        steps,
        delay_ms: parse_delay(fields.get("delayMs"), "route delayMs")?,
        hold: 0,
    })
}

fn parse_sse_item(value: &Value, last: bool) -> Result<SseStep, String> {
    let Value::Object(fields) = value else {
        return Err("an sse item must be an object".into());
    };
    let only = |key: &str| -> Result<(), String> {
        match fields.keys().find(|other| other.as_str() != key) {
            Some(other) => Err(format!("'{key}' cannot be combined with '{other}'")),
            None => Ok(()),
        }
    };
    if let Some(comment) = fields.get("comment") {
        only("comment")?;
        let Value::String(comment) = comment else {
            return Err("comment must be a string".into());
        };
        return Ok(SseStep::Comment(comment.clone()));
    }
    if let Some(delay) = fields.get("delayMs") {
        only("delayMs")?;
        return parse_delay(Some(delay), "delayMs").map(SseStep::Delay);
    }
    if let Some(drop) = fields.get("drop") {
        only("drop")?;
        if drop != &Value::Bool(true) {
            return Err(format!("drop must be true, got {drop}"));
        }
        if !last {
            return Err("drop closes the stream, so it must be the last item".into());
        }
        return Ok(SseStep::Drop);
    }
    if let Some(unknown) = fields
        .keys()
        .find(|key| !["event", "data", "id", "retry"].contains(&key.as_str()))
    {
        return Err(format!(
            "unknown sse item field '{unknown}' (an item is an event {{ event?, data, id?, retry? }}, {{ comment }}, {{ delayMs }}, or {{ drop: true }})"
        ));
    }
    let data = match fields.get("data") {
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => return Err("an sse event needs data".into()),
    };
    let line = |key: &str| -> Result<Option<String>, String> {
        match fields.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) if !text.contains(['\r', '\n', '\0']) => {
                Ok(Some(text.clone()))
            }
            Some(_) => Err(format!("{key} must be a single-line string")),
        }
    };
    let retry = match fields.get("retry") {
        None | Some(Value::Null) => None,
        Some(Value::Number(n)) => Some(
            n.as_u64()
                .ok_or_else(|| format!("retry must be a non-negative integer, got {n}"))?,
        ),
        Some(other) => return Err(format!("retry must be a number, got {other}")),
    };
    Ok(SseStep::Event {
        event: line("event")?.filter(|event| !event.is_empty()),
        data,
        id: line("id")?,
        retry,
    })
}

// ------------------------------ Logic side ------------------------------

/// Wraps the global `fetch` of a context. `host` carries the Rust side:
///
/// - `active()` is the fast path: false while no route, run, mock or capture
///   watches Logic `fetch`.
/// - `observe(kind, method, url)` opens a call-log entry: `null`, or
///   `[id, contract]`: `contract` asks for the status and content type of
///   what the app receives and its body when JSON (a contract capture). A
///   buffered body is read from a clone; a streamed one is read once and the
///   app gets an equivalent buffered `Response`.
/// - `decide(method, url, headersJson, body, bodyOverflow, id)` returns
///   `undefined` to pass through, a fulfillment record, `{ sse }` (a
///   `text/event-stream` answer, held open while `holds(hold)`), `{ patch }`
///   (pass through, then `patchBody(patch, text)` rewrites the JSON body
///   host-side), `{ hang }` (held while `holds(hang)`), or throws the abort
///   error.
/// - `settle(id, status, error, contentType, body, note)` closes the entry;
///   a second settle of the same id is ignored.
///
/// Request bodies are read only when available synchronously (string,
/// `URLSearchParams`, `ArrayBuffer`, typed array); streams, `Blob`,
/// `FormData`, and a `Request` object's own body are recorded as `null`.
const FETCH_INTERCEPTOR: &str = r#"(function (originalFetch, host) {
  'use strict';
  // One wrapper per context: installing twice would observe every call twice.
  const WRAPPED = Symbol.for('lingxia.automation.network.wrapped');
  const ORIGINAL = Symbol.for('lingxia.automation.network.original');
  if (typeof originalFetch !== 'function' || originalFetch[WRAPPED] === true) return;
  const active = host.active;
  const mocks = host.mocks;
  const decide = host.decide;
  const observe = host.observe;
  const settle = host.settle;
  const holds = host.holds;
  const bodyLimit = host.bodyLimit;
  const contractLimit = host.contractLimit;
  const ResponseCtor = globalThis.Response;
  const RequestCtor = globalThis.Request;
  const HeadersCtor = globalThis.Headers;
  const StreamCtor = globalThis.ReadableStream;
  const Params = globalThis.URLSearchParams;
  const Decoder = globalThis.TextDecoder;
  const Encoder = globalThis.TextEncoder;
  const setTimer = globalThis.setTimeout;
  const clearTimer = globalThis.clearTimeout;
  const sentHeaders = function (request, init) {
    const source = init && init.headers != null ? init.headers : request ? request.headers : null;
    const pairs = [];
    if (source == null || typeof HeadersCtor !== 'function') return pairs;
    try {
      new HeadersCtor(source).forEach(function (value, name) { pairs.push([name, value]); });
    } catch (_) {}
    return pairs;
  };
  const cutText = function (text) {
    if (text.length <= bodyLimit) return [text, false];
    let end = bodyLimit;
    const last = text.charCodeAt(end - 1);
    if (last >= 0xd800 && last <= 0xdbff) end -= 1;
    return [text.slice(0, end), true];
  };
  const sentBody = function (init) {
    try {
      const body = init ? init.body : null;
      if (body == null) return [null, false];
      if (typeof body === 'string') return cutText(body);
      if (typeof Params === 'function' && body instanceof Params) return cutText(String(body));
      let bytes = null;
      if (body instanceof ArrayBuffer) bytes = new Uint8Array(body);
      else if (ArrayBuffer.isView(body)) bytes = new Uint8Array(body.buffer, body.byteOffset, body.byteLength);
      if (bytes === null || typeof Decoder !== 'function') return [null, false];
      const overflow = bytes.byteLength > bodyLimit;
      return [new Decoder().decode(overflow ? bytes.subarray(0, bodyLimit) : bytes), overflow];
    } catch (_) {
      return [null, false];
    }
  };
  const errorText = function (error) {
    try {
      if (error && typeof error === 'object' && 'message' in error) {
        return String(error.name || 'Error') + ': ' + String(error.message);
      }
      return String(error);
    } catch (_) {
      return 'Error';
    }
  };
  const withUrl = function (response, url) {
    try { Object.defineProperty(response, 'url', { value: url, enumerable: true }); } catch (_) {}
    return response;
  };
  // Must agree with `capture::is_json_type`: streaming JSON types are not
  // buffered for a contract capture, or an app reading them incrementally
  // would stall.
  const JSON_TYPE = /^\s*(application|text)\/([^;\s]*\+)?json\s*(;|$)/i;
  const typeOf = function (response) {
    try { return String(response.headers.get('content-type') || '').toLowerCase(); } catch (_) { return ''; }
  };
  // A buffered body is observed through a clone, so the app's fetch is not
  // delayed. Rong cannot clone a streamed body (no or a large Content-Length):
  // that one is read once and the app gets an equivalent buffered Response.
  // Bodies are read with text(), which undoes Content-Encoding.
  const consume = function (id, response, url) {
    const status = response.status;
    const type = typeOf(response);
    let read = JSON_TYPE.test(type);
    let note = null;
    if (read && Number(response.headers.get('content-length')) > contractLimit) {
      read = false;
      note = 'body exceeds capture limit';
    }
    if (!read) {
      try { settle(id, status, null, type, null, note); } catch (_) {}
      return response;
    }
    let copy = null;
    try { copy = response.clone(); } catch (_) {}
    if (copy !== null) {
      copy.text().then(function (body) {
        try { settle(id, status, null, type, body, null); } catch (_) {}
      }, function (error) {
        try { settle(id, status, null, type, null, 'body observation failed: ' + errorText(error)); } catch (_) {}
      });
      return response;
    }
    return response.text().then(function (body) {
      try { settle(id, status, null, type, body, null); } catch (_) {}
      const headers = new HeadersCtor(response.headers);
      headers.delete('content-length');
      headers.delete('content-encoding');
      return withUrl(new ResponseCtor(body.length === 0 ? null : body, {
        status: status,
        statusText: response.statusText,
        headers: headers,
      }), response.url || url);
    });
  };
  const track = function (promise, id, contract, url) {
    if (!id) return promise;
    return promise.then(function (response) {
      if (contract) return consume(id, response, url);
      try { settle(id, response.status, null, typeOf(response), null, null); } catch (_) {}
      return response;
    }, function (error) {
      try { settle(id, 0, errorText(error), null, null, null); } catch (_) {}
      throw error;
    });
  };
  const HANG_POLL_MS = 200;
  // A text/event-stream body that plays the route's items, honouring
  // delays; `drop` closes it, otherwise it stays open while the route holds.
  const sseBody = function (hit, signal, call) {
    const steps = hit.sse;
    let stop = null;
    return new StreamCtor({
      cancel: function () { if (stop !== null) stop(); },
      start: function (controller) {
        const encoder = new Encoder();
        const listens = signal && typeof signal.addEventListener === 'function';
        let index = 0;
        let timer = null;
        let done = false;
        const finish = function (error) {
          if (done) return;
          done = true;
          if (timer !== null && typeof clearTimer === 'function') clearTimer(timer);
          timer = null;
          if (listens) signal.removeEventListener('abort', onAbort);
          try {
            if (error !== undefined) controller.error(error);
            else controller.close();
          } catch (_) {}
          try { host.ended(call, error === undefined ? null : errorText(error)); } catch (_) {}
        };
        const onAbort = function () { finish(signal.reason); };
        stop = function () { finish(); };
        if (listens) signal.addEventListener('abort', onAbort);
        const pump = function () {
          timer = null;
          while (!done && index < steps.length) {
            const step = steps[index++];
            if (step.drop) return finish();
            if (step.delay > 0) { timer = setTimer(pump, step.delay); return; }
            if (typeof step.text === 'string') {
              try { controller.enqueue(encoder.encode(step.text)); } catch (_) { return finish(); }
            }
          }
          if (done) return;
          if (!(hit.hold > 0)) return finish();
          const check = function () {
            timer = null;
            if (done) return;
            if (holds(hit.hold)) { timer = setTimer(check, HANG_POLL_MS); return; }
            finish();
          };
          timer = setTimer(check, HANG_POLL_MS);
        };
        pump();
      },
    });
  };
  const failWith = function (detail) {
    try { host.fail(detail); } catch (error) { return error; }
    return new TypeError('fetch failed');
  };
  // The layer below a route that passed the call on: the mock selection
  // named a handler, found none, or left it to the real backend.
  const nextLayer = function (c, hit) {
    if (typeof hit.unhandled === 'string') return Promise.reject(failWith(hit.unhandled));
    if (typeof hit.mock !== 'string') return originalFetch.apply(c.self, c.args);
    return mocks.run(hit.mock, c.method, c.url, c.input, c.init, c.id).then(function (next) {
      if (next.real === true) return originalFetch.apply(c.self, c.args);
      return answer({ self: c.self, args: c.args, url: c.url, init: c.init, id: 0, call: c.call, contract: false, method: c.method, input: c.input }, next);
    });
  };
  const answer = function (c, hit) {
    const url = c.url;
    const init = c.init;
    const id = c.id;
    const signal = init && init.signal !== undefined ? init.signal : c.input && c.input.signal;
    if (typeof hit.patch === 'string') {
      // The patch reads the answer's body anyway: settle the call with the
      // patched text the app receives.
      return nextLayer(c, hit).then(function (response) {
        return response.text().then(function (text) {
          const headers = new HeadersCtor(response.headers);
          // The body is re-encoded text of a new length.
          headers.delete('content-length');
          headers.delete('content-encoding');
          const body = text === '' ? text : host.patchBody(hit.patch, text, response.url || url);
          if (id) {
            try { settle(id, response.status, null, typeOf(response), c.contract ? body : null, null); } catch (_) {}
          }
          const patched = new ResponseCtor(body, {
            status: response.status,
            statusText: response.statusText,
            headers: headers,
          });
          return withUrl(patched, response.url || url);
        });
      });
    }
    if (signal && signal.aborted) return Promise.reject(signal.reason);
    if (hit.hang > 0) {
      if (typeof setTimer !== 'function') {
        return Promise.reject(new Error('route hang needs setTimeout in this context'));
      }
      return new Promise(function (_resolve, reject) {
        let timer = null;
        const listens = signal && typeof signal.addEventListener === 'function';
        const onAbort = function () {
          if (timer !== null && typeof clearTimer === 'function') clearTimer(timer);
          reject(signal.reason);
        };
        if (listens) signal.addEventListener('abort', onAbort);
        const check = function () {
          if (holds(hit.hang)) { timer = setTimer(check, HANG_POLL_MS); return; }
          if (listens) signal.removeEventListener('abort', onAbort);
          try { host.released(); } catch (error) { reject(error); }
        };
        timer = setTimer(check, HANG_POLL_MS);
      });
    }
    const streams = Array.isArray(hit.sse);
    if (streams && (typeof setTimer !== 'function' || typeof StreamCtor !== 'function' || typeof Encoder !== 'function')) {
      return Promise.reject(new Error('route sse needs setTimeout, ReadableStream and TextEncoder in this context'));
    }
    const respond = function () {
      const response = new ResponseCtor(streams ? sseBody(hit, signal, c.call) : hit.body, {
        status: hit.status,
        statusText: hit.statusText,
        headers: hit.headers,
      });
      return withUrl(response, url);
    };
    if (!(hit.delay > 0)) {
      try { return Promise.resolve(respond()); } catch (error) { return Promise.reject(error); }
    }
    if (typeof setTimer !== 'function') {
      return Promise.reject(new Error('route delay needs setTimeout in this context'));
    }
    return new Promise(function (resolve, reject) {
      let timer = null;
      const listens = signal && typeof signal.addEventListener === 'function';
      const onAbort = function () {
        if (timer !== null && typeof clearTimer === 'function') clearTimer(timer);
        reject(signal.reason);
      };
      if (listens) signal.addEventListener('abort', onAbort);
      timer = setTimer(function () {
        if (listens) signal.removeEventListener('abort', onAbort);
        try { resolve(respond()); } catch (error) { reject(error); }
      }, hit.delay);
    });
  };
  // A routed or mocked failure rejects as the Web's `fetch` does: a `TypeError`, with the
  // `LxError` behind it as its `cause`.
  const webFailure = function (error) {
    return error instanceof Error && error.name === 'LxError' ? new TypeError(error.message, { cause: error }) : error;
  };
  const fetch = function fetch(input, init) {
    // Unwatched, the call is the native's own: its promise, untouched.
    if (!active()) return originalFetch.apply(this, arguments);
    return route.apply(this, arguments).then(undefined, function (error) { throw webFailure(error); });
  };
  const route = function (input, init) {
    const self = this;
    const args = arguments;
    let method, url, request;
    try {
      request = typeof RequestCtor === 'function' && input instanceof RequestCtor ? input : null;
      url = request ? request.url
        : (input !== null && typeof input === 'object' && typeof input.href === 'string') ? input.href
        : String(input);
      const raw = init && init.method != null ? init.method : request ? request.method : 'GET';
      method = String(raw).toUpperCase();
    } catch (_) {
      return originalFetch.apply(this, arguments);
    }
    let seen = null;
    try { seen = observe('fetch', method, url); } catch (_) {}
    const id = seen ? seen[0] : 0;
    const contract = seen ? Boolean(seen[1]) : false;
    let hit;
    try {
      const body = sentBody(init);
      hit = decide(method, url, JSON.stringify(sentHeaders(request, init)), body[0], body[1], id);
    } catch (error) {
      if (id) { try { settle(id, 0, errorText(error), null, null, null); } catch (_) {} }
      return Promise.reject(error);
    }
    if (hit === undefined || hit === null) {
      return track(originalFetch.apply(this, arguments), id, contract, url);
    }
    const c = { self: self, args: args, url: url, init: init, id: id, call: id, contract: contract, method: method, input: input };
    if (typeof hit.unhandled === 'string') {
      return track(Promise.reject(failWith(hit.unhandled)), id, false, url);
    }
    if (typeof hit.mock === 'string' && typeof hit.patch !== 'string') {
      // A mocks/ handler answers; `continue` from it reaches the network.
      return mocks.run(hit.mock, method, url, input, init, id).then(function (next) {
        if (next.real === true) return track(originalFetch.apply(self, args), id, contract, url);
        return track(answer(c, next), id, false, url);
      }, function (error) {
        if (id) { try { settle(id, 0, errorText(error), null, null, null); } catch (_) {} }
        throw error;
      });
    }
    // A fulfilled answer is captured when it is decided; a patch settles
    // with its own body.
    return track(answer(c, hit), id, false, url);
  };
  Object.defineProperty(fetch, WRAPPED, { value: true });
  Object.defineProperty(fetch, ORIGINAL, { value: originalFetch });
  globalThis.fetch = fetch;
})"#;

/// Wraps `Rong.SSE`, the native SSE client of Logic, and returns the
/// wrapper, which lxapp installs before it freezes `Rong`. With nothing watching
/// the network it constructs the native client unchanged. Otherwise every
/// connection attempt goes through `host.decide` like a `fetch` (its method
/// and body, `accept: text/event-stream` unless the caller set one,
/// `last-event-id` on reconnects), and an answering route is played by a
/// client that follows the native one: events as `{ type, data, id, origin }`,
/// `retry` and `id` fields, reconnects with backoff when the stream ends
/// unless `reconnect.enabled` is false or `maxRetries` is spent, a `204` that
/// ends it, and the native errors (`code`, `reason`, and the refused response
/// as `data`). A pass-through (no route, `continue`) hands the connection to
/// the native client, carrying `Last-Event-ID`.
const SSE_INTERCEPTOR: &str = r#"(function (OriginalSSE, host) {
  'use strict';
  const WRAPPED = Symbol.for('lingxia.automation.network.wrapped');
  if (typeof OriginalSSE !== 'function' || OriginalSSE[WRAPPED] === true) return OriginalSSE;
  const active = host.active;
  const mocks = host.mocks;
  const decide = host.decide;
  const observe = host.observe;
  const settle = host.settle;
  const holds = host.holds;
  const URLCtor = globalThis.URL;
  const Decoder = globalThis.TextDecoder;
  const setTimer = globalThis.setTimeout;
  const clearTimer = globalThis.clearTimeout;
  const HOLD_POLL_MS = 200;
  const bodyLimit = host.bodyLimit;
  // The native client's errors are `LxError`s; a played one must cross the bridge the same way.
  const LxError = globalThis[Symbol.for('lingxia.LxError')] || Error;
  const failure = function (message, reason, data) {
    const error = new LxError(message);
    error.code = 'E_NETWORK';
    error.reason = reason;
    if (data !== undefined) error.data = data;
    return error;
  };
  // The refused answer, as the native client keeps it on `error.data`.
  const refused = function (hit) {
    const headers = {};
    (hit.headers || []).forEach(function (pair) {
      const name = String(pair[0]).toLowerCase();
      headers[name] = name in headers ? headers[name] + ', ' + String(pair[1]) : String(pair[1]);
    });
    let body = '';
    if (typeof hit.body === 'string') body = hit.body;
    else if (hit.body != null && typeof Decoder === 'function') body = new Decoder().decode(new Uint8Array(hit.body));
    const LIMIT = 64 * 1024;
    return { status: hit.status, statusText: hit.statusText || '', headers: headers, body: body.slice(0, LIMIT), bodyTruncated: body.length > LIMIT };
  };
  const errorText = function (error) {
    try { return error && typeof error === 'object' && 'message' in error ? String(error.message) : String(error); }
    catch (_) { return 'error'; }
  };
  const count = function (value, fallback, min) {
    return typeof value === 'number' && isFinite(value) && value >= min ? Math.floor(value) : fallback;
  };
  // A pass-through connection belongs to the native client; its call-log
  // entry settles when the first read opens the stream (200) or fails.
  const settleOnOpen = function (sse, call) {
    if (!call) return sse;
    const settleOnce = function (status, error) {
      try { settle(call, status, error, null, null, null); } catch (_) {}
    };
    const original = sse.next;
    if (typeof original !== 'function') { settleOnce(200, null); return sse; }
    let pending = true;
    try {
      Object.defineProperty(sse, 'next', {
        configurable: true,
        writable: true,
        value: function () {
          const result = original.apply(sse, arguments);
          if (pending) {
            pending = false;
            Promise.resolve(result).then(
              function () { settleOnce(200, null); },
              function (error) { settleOnce(0, errorText(error)); },
            );
          }
          return result;
        },
      });
    } catch (_) {
      settleOnce(200, null);
    }
    return sse;
  };
  const headerPairs = function (headers) {
    const pairs = [];
    if (headers && typeof headers === 'object') {
      Object.keys(headers).forEach(function (name) { pairs.push([String(name).toLowerCase(), String(headers[name])]); });
    }
    return pairs;
  };
  // A fulfilled text/event-stream body, as the native parser reads it.
  const parseBody = function (text) {
    const steps = [];
    let event = null, data = [], id = null, retry = null;
    const flush = function () {
      if (data.length > 0 || id !== null || retry !== null) {
        steps.push({ event: event, data: data.length > 0 ? data.join('\n') : null, id: id, retry: retry });
      }
      event = null; data = []; id = null; retry = null;
    };
    String(text).split(/\r\n|\r|\n/).forEach(function (line) {
      if (line === '') return flush();
      if (line.charAt(0) === ':') return;
      const colon = line.indexOf(':');
      const field = colon < 0 ? line : line.slice(0, colon);
      let value = colon < 0 ? '' : line.slice(colon + 1);
      if (value.charAt(0) === ' ') value = value.slice(1);
      if (field === 'event') event = value;
      else if (field === 'data') data.push(value);
      else if (field === 'id' && value.indexOf('\0') < 0) id = value;
      else if (field === 'retry' && /^[0-9]+$/.test(value)) retry = Number(value);
    });
    flush();
    // A fulfilled body ends: the server closed the stream.
    steps.push({ drop: true });
    return steps;
  };
  // The detail of a `fetch failed` error, else its message.
  const detailOf = function (error) {
    try {
      // Logic's own `fetch` gives the failure as its error's cause.
      const data = error && (error.data || (error.cause && error.cause.data));
      if (data && typeof data.detail === 'string') return data.detail;
    } catch (_) {}
    return errorText(error);
  };
  // The request body as text, as `fetch`'s observer records it.
  const sentBody = function (body) {
    if (body == null) return [null, false];
    let text = null;
    if (typeof body === 'string') text = body;
    else if (typeof Decoder === 'function') {
      try {
        if (body instanceof ArrayBuffer) text = new Decoder().decode(new Uint8Array(body));
        else if (ArrayBuffer.isView(body)) text = new Decoder().decode(new Uint8Array(body.buffer, body.byteOffset, body.byteLength));
      } catch (_) {}
    }
    if (text === null) return [null, false];
    return text.length > bodyLimit ? [text.slice(0, bodyLimit), true] : [text, false];
  };
  const attempt = function (request, lastId) {
    const href = request.href;
    const headers = request.pairs.filter(function (pair) { return lastId === null || pair[0] !== 'last-event-id'; });
    if (!headers.some(function (pair) { return pair[0] === 'accept'; })) headers.push(['accept', 'text/event-stream']);
    if (lastId !== null) headers.push(['last-event-id', lastId]);
    let seen = null;
    try { seen = observe('sse', request.method, href); } catch (_) {}
    const call = seen ? seen[0] : 0;
    let hit;
    try {
      const body = sentBody(request.body);
      hit = decide(request.method, href, JSON.stringify(headers), body[0], body[1], call);
    } catch (error) {
      return { kind: 'transport', message: 'sse request failed: ' + errorText(error), call: call, delay: 0 };
    }
    if (hit !== undefined && hit !== null && typeof hit.unhandled === 'string') {
      return { kind: 'fail', status: 0, message: hit.unhandled, reason: 'connection_failed', call: call, delay: 0 };
    }
    if (hit !== undefined && hit !== null && typeof hit.mock === 'string') {
      // A mocks/ handler answers the connection (a `patchJson` above it
      // does not apply to a stream): settle into one of the kinds below.
      const sent = {};
      headers.forEach(function (pair) { sent[pair[0]] = pair[1]; });
      const pending = mocks.run(hit.mock, request.method, href, null, { headers: sent, body: request.body }, call).then(
        function (next) { return fromHit(next, call); },
        function (error) { return { kind: 'fail', status: 0, message: detailOf(error), reason: 'connection_failed', call: call, delay: 0 }; },
      );
      return { kind: 'mock', pending: pending, call: call };
    }
    return fromHit(hit, call);
  };
  const fromHit = function (hit, call) {
    if (hit === undefined || hit === null || hit.real === true || typeof hit.patch === 'string') return { kind: 'real', call: call };
    if (hit.hang > 0) return { kind: 'hang', token: hit.hang, call: call, delay: 0 };
    if (Array.isArray(hit.sse)) {
      return { kind: 'stream', steps: hit.sse, hold: hit.hold || 0, delay: hit.delay || 0, call: call };
    }
    let type = '';
    (hit.headers || []).forEach(function (pair) {
      if (String(pair[0]).toLowerCase() === 'content-type') type = String(pair[1]).toLowerCase();
    });
    if (hit.status === 204) return { kind: 'end', call: call, delay: hit.delay || 0 };
    if (hit.status < 200 || hit.status >= 300) {
      return { kind: 'fail', status: hit.status, message: 'sse server returned status ' + hit.status, reason: 'http_status', data: refused(hit), call: call, delay: hit.delay || 0 };
    }
    if (type.indexOf('text/event-stream') !== 0) {
      return { kind: 'fail', status: hit.status, message: 'invalid sse content-type: ' + (type || '<empty>'), reason: 'content_type', data: refused(hit), call: call, delay: hit.delay || 0 };
    }
    let text = '';
    if (typeof hit.body === 'string') text = hit.body;
    else if (hit.body != null && typeof Decoder === 'function') text = new Decoder().decode(new Uint8Array(hit.body));
    return { kind: 'stream', steps: parseBody(text), hold: 0, delay: hit.delay || 0, call: call };
  };
  const fake = function (url, request, origin, opts, policy, first) {
    const self = Object.create(OriginalSSE.prototype);
    const signal = opts.signal;
    const wakers = [];
    let current = first;
    let steps = [];
    let index = 0;
    let hold = 0;
    let lastId = null;
    let retries = 0;
    let delay = policy.base;
    let closed = false;
    let delegate = null;
    let chain = Promise.resolve();
    // The call a played stream or hang belongs to, until it is over.
    let playing = 0;
    const ended = function (call) {
      if (call) { try { host.ended(call, null); } catch (_) {} }
    };
    const close = function () {
      if (closed) return;
      closed = true;
      ended(playing);
      // Closed unread: the answer was decided when the connection was attempted.
      if (current !== null) {
        const call = current.call;
        if (current.kind === 'mock') current.pending.then(function () { ended(call); });
        else ended(call);
      }
      if (delegate) { try { delegate.close(); } catch (_) {} }
      while (wakers.length > 0) wakers.shift()();
    };
    if (signal && typeof signal.addEventListener === 'function') {
      if (signal.aborted) close();
      else signal.addEventListener('abort', close);
    }
    const sleep = function (ms) {
      return new Promise(function (resolve) {
        if (closed) return resolve();
        let timer = null;
        const wake = function () {
          if (timer !== null) clearTimer(timer);
          timer = null;
          resolve();
        };
        wakers.push(wake);
        timer = setTimer(function () {
          timer = null;
          const at = wakers.indexOf(wake);
          if (at >= 0) wakers.splice(at, 1);
          resolve();
        }, ms);
      });
    };
    const held = function (token) {
      if (closed || !holds(token)) return Promise.resolve();
      return sleep(HOLD_POLL_MS).then(function () { return held(token); });
    };
    const done = function () { return { done: true, value: undefined }; };
    const backoff = function () {
      const wait = Math.min(delay, policy.max);
      delay = Math.min(wait * 2, policy.max);
      return wait;
    };
    const mayRetry = function () {
      return policy.enabled && (policy.maxRetries === null || retries < policy.maxRetries);
    };
    const note = function (call, status, error) {
      if (call) { try { settle(call, status, error, null, null, null); } catch (_) {} }
    };
    const advance = async function () {
      for (;;) {
        if (closed) return done();
        if (delegate) return delegate.next();
        if (current) {
          let opening = current;
          current = null;
          if (opening.kind === 'mock') {
            opening = await opening.pending;
            if (closed) { ended(opening.call); return done(); }
          }
          playing = opening.call;
          if (opening.kind === 'real') {
            const headers = {};
            request.pairs.forEach(function (pair) { headers[pair[0]] = pair[1]; });
            if (lastId !== null) headers['last-event-id'] = lastId;
            delegate = settleOnOpen(new OriginalSSE(url, Object.assign({}, opts, { headers: headers })), opening.call);
            continue;
          }
          if (opening.delay > 0) {
            await sleep(opening.delay);
            if (closed) return done();
          }
          let message = opening.message;
          if (opening.kind === 'hang') {
            await held(opening.token);
            if (closed) return done();
            message = 'sse request failed: released by test route: hang ended';
          }
          if (opening.kind === 'transport' || opening.kind === 'hang') {
            note(opening.call, 0, message);
            if (!mayRetry()) { close(); throw failure(message, 'connection_failed'); }
            retries += 1;
            await sleep(backoff());
            if (closed) return done();
            current = attempt(request, lastId);
            continue;
          }
          if (opening.kind === 'fail') {
            note(opening.call, opening.status, message);
            close();
            throw failure(message, opening.reason, opening.data);
          }
          if (opening.kind === 'end') {
            note(opening.call, 204, null);
            close();
            return done();
          }
          note(opening.call, 200, null);
          steps = opening.steps;
          index = 0;
          hold = opening.hold;
          retries = 0;
          delay = policy.base;
        }
        while (index < steps.length) {
          const step = steps[index++];
          if (step.delay > 0) {
            await sleep(step.delay);
            if (closed) return done();
            continue;
          }
          if (step.drop) { index = steps.length; hold = 0; break; }
          if (step.comment !== undefined) continue;
          if (typeof step.retry === 'number') delay = Math.min(Math.max(1, step.retry), policy.max);
          if (typeof step.id === 'string') lastId = step.id;
          if (step.data === null || step.data === undefined) continue;
          return {
            done: false,
            value: { type: step.event || 'message', data: String(step.data), id: lastId === null ? '' : lastId, origin: origin },
          };
        }
        if (hold > 0) {
          const token = hold;
          hold = 0;
          await held(token);
          if (closed) return done();
        }
        ended(playing);
        // The stream ended: reconnect as the native client does.
        if (!mayRetry()) { close(); return done(); }
        retries += 1;
        await sleep(backoff());
        if (closed) return done();
        current = attempt(request, lastId);
      }
    };
    const next = function () {
      const run = chain.then(advance);
      chain = run.then(function () {}, function () {});
      return run;
    };
    Object.defineProperty(self, 'next', { value: next });
    Object.defineProperty(self, 'close', { value: close });
    Object.defineProperty(self, 'return', { value: function () { close(); return Promise.resolve(done()); } });
    Object.defineProperty(self, 'url', { get: function () { return url; } });
    Object.defineProperty(self, Symbol.asyncIterator, { value: function () { return this; } });
    return self;
  };
  const SSE = function SSE(url, options) {
    if (new.target === undefined) throw new TypeError("Class constructor SSE cannot be invoked without 'new'");
    if (!active() || typeof setTimer !== 'function' || typeof URLCtor !== 'function') {
      return new OriginalSSE(url, options);
    }
    const href = String(url);
    let parsed;
    try { parsed = new URLCtor(href); } catch (_) { return new OriginalSSE(url, options); }
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return new OriginalSSE(url, options);
    const opts = options !== null && typeof options === 'object' ? options : {};
    const reconnect = opts.reconnect !== null && typeof opts.reconnect === 'object' ? opts.reconnect : {};
    const base = Math.max(1, count(reconnect.baseDelayMs, 1000, 0));
    const policy = {
      enabled: typeof reconnect.enabled === 'boolean' ? reconnect.enabled : true,
      base: base,
      max: Math.max(base, count(reconnect.maxDelayMs, 30000, 1)),
      maxRetries: count(reconnect.maxRetries, null, 0),
    };
    const request = {
      href: href,
      method: typeof opts.method === 'string' && opts.method !== '' ? opts.method.toUpperCase() : 'GET',
      pairs: headerPairs(opts.headers),
      body: opts.body,
    };
    const origin = parsed.protocol.slice(0, -1) + '://' + parsed.host;
    const first = attempt(request, null);
    if (first.kind === 'real') return settleOnOpen(new OriginalSSE(url, options), first.call);
    return fake(url, request, origin, opts, policy, first);
  };
  SSE.prototype = OriginalSSE.prototype;
  Object.defineProperty(SSE, WRAPPED, { value: true });
  return SSE;
})"#;

/// The Logic side of mocks, one per context and shared by the `fetch` and
/// `Rong.SSE` wrappers: it evaluates the app's `mocks/index.ts` bundle
/// lazily (again whenever the Rust side's generation moved: a save under
/// `mocks/`, a reset, a spec start), calls the handler under the key the
/// selection named with `(req, ctx)`, and hands its answer to
/// `host.mockAnswer`, which parses it like a route answer and returns the
/// hit to serve (`{ real: true }` for `continue`). A handler that throws,
/// returns `undefined` or an invalid answer fails the request through
/// `host.mockFailed`; nothing falls through to the real backend.
///
/// `req` is `{ method, url: URL, headers: Headers, text(), json() }`; the
/// body reads a string, bytes, `URLSearchParams` or a `Request`'s own body.
/// `ctx.fetch` is the original `fetch`, so a handler can proxy without
/// being intercepted again.
const MOCK_RUNNER: &str = r#"(function (host) {
  'use strict';
  const SLOT = Symbol.for('lingxia.automation.network.mocks');
  const ORIGINAL = Symbol.for('lingxia.automation.network.original');
  if (globalThis[SLOT]) return globalThis[SLOT];
  const HeadersCtor = globalThis.Headers;
  const RequestCtor = globalThis.Request;
  const URLCtor = globalThis.URL;
  const Params = globalThis.URLSearchParams;
  const Decoder = globalThis.TextDecoder;
  let generation = 0;
  let handlers = null;
  const message = function (error) {
    try {
      if (error && typeof error === 'object' && 'message' in error) return String(error.message);
      return String(error);
    } catch (_) {
      return 'error';
    }
  };
  // ` threw at mocks/devices.ts:12: why`, without the place when the stack does not tell.
  const threw = function (error) {
    let place;
    try { place = typeof error.stack === 'string' ? host.mockPlace(error.stack) : undefined; } catch (_) {}
    return ' threw' + (place ? ' at ' + place : '') + ': ' + message(error);
  };
  const decode = function (bytes) {
    if (typeof Decoder !== 'function') return Promise.reject(new TypeError('mock handler cannot decode a binary body here'));
    return Promise.resolve(new Decoder().decode(bytes));
  };
  const request = function (method, url, input, init, signal) {
    const sent = typeof RequestCtor === 'function' && input instanceof RequestCtor ? input : null;
    let headers = null;
    if (typeof HeadersCtor === 'function') {
      try { headers = new HeadersCtor(init && init.headers != null ? init.headers : sent ? sent.headers : undefined); }
      catch (_) { headers = new HeadersCtor(); }
    }
    let parsed = url;
    if (typeof URLCtor === 'function') { try { parsed = new URLCtor(url); } catch (_) {} }
    const text = function () {
      const body = init ? init.body : undefined;
      if (body == null) {
        if (sent && typeof sent.clone === 'function') return sent.clone().text();
        return Promise.resolve('');
      }
      if (typeof body === 'string') return Promise.resolve(body);
      if (typeof Params === 'function' && body instanceof Params) return Promise.resolve(String(body));
      if (body instanceof ArrayBuffer) return decode(new Uint8Array(body));
      if (ArrayBuffer.isView(body)) return decode(new Uint8Array(body.buffer, body.byteOffset, body.byteLength));
      return Promise.reject(new TypeError('mock handler cannot read a stream, Blob or FormData body'));
    };
    return {
      method: method,
      url: parsed,
      headers: headers,
      signal: signal,
      text: text,
      json: function () { return text().then(function (body) { return JSON.parse(body); }); },
    };
  };
  const context = Object.freeze({
    fetch: function fetch() {
      const current = globalThis.fetch;
      const original = current && current[ORIGINAL] ? current[ORIGINAL] : current;
      return original.apply(globalThis, arguments);
    },
  });
  const instance = function () {
    const fresh = host.mockInstance(generation);
    if (fresh !== undefined && fresh !== null) {
      generation = fresh.generation;
      handlers = fresh.map;
    }
    return handlers;
  };
  const run = function (key, method, url, input, init, call) {
    const sent = typeof RequestCtor === 'function' && input instanceof RequestCtor ? input : null;
    const signal = init && init.signal !== undefined ? init.signal : sent && sent.signal;
    if (signal && signal.aborted) return Promise.reject(signal.reason);
    let handler;
    try {
      const map = instance();
      handler = map !== null && typeof map === 'object' ? map[key] : undefined;
    } catch (error) {
      return Promise.reject(error);
    }
    if (handler === undefined) {
      return Promise.resolve().then(function () {
        return host.mockFailed(key, "mock handler '" + key + "' is missing from the default export of mocks/index.ts", call);
      });
    }
    // Aborting stops the fetch wait even when the handler never settles.
    // A late answer must not create holds, record a response, or reach real I/O.
    return new Promise(function (resolve, reject) {
      let done = false;
      const listens = signal && typeof signal.addEventListener === 'function';
      const cleanup = function () {
        done = true;
        if (listens) signal.removeEventListener('abort', onAbort);
      };
      const onAbort = function () { cleanup(); reject(signal.reason); };
      if (listens) signal.addEventListener('abort', onAbort);
      if (signal && signal.aborted) { onAbort(); return; }
      Promise.resolve().then(function () {
        if (done) return;
        return typeof handler === 'function' ? handler(request(method, url, input, init, signal || null), context) : handler;
      }).then(function (answer) {
        if (done) return;
        if (signal && signal.aborted) { onAbort(); return; }
        cleanup();
        try {
          resolve(answer === undefined
            ? host.mockFailed(key, "mock handler '" + key + "' returned undefined; return an answer or { continue: true }", call)
            : host.mockAnswer(key, answer, call));
        } catch (error) { reject(error); }
      }, function (error) {
        if (done) return;
        cleanup();
        try { resolve(host.mockFailed(key, "mock handler '" + key + "'" + threw(error), call)); }
        catch (failure) { reject(failure); }
      });
    });
  };
  // The handler under `key` in the current module instance, for the native mocks.
  const handler = function (key) {
    const map = instance();
    return map !== null && typeof map === 'object' ? map[key] : undefined;
  };
  const runner = Object.freeze({ run: run, handler: handler, threw: threw });
  Object.defineProperty(globalThis, SLOT, { value: runner });
  return runner;
})"#;

/// Whether routes, scenarios, mocks, recordings and the live list pass `appid` by.
pub(crate) fn left_alone(appid: &str) -> bool {
    lxapp::plugin_page::is_registered_owner(appid)
}

/// Which app a Logic context belongs to and whether its network policy
/// admits a host.
pub(crate) struct LogicTarget {
    pub appid: String,
    pub allowed: Box<dyn Fn(&str) -> bool>,
}

type Resolve = Rc<dyn Fn(&JSContext) -> Option<LogicTarget>>;

/// The route and the mock selection for one request of `appid`, warning the dev session as a
/// scenario answers or misses: the decision Logic's and GPU pages' `fetch` both follow.
pub(crate) fn decide_request(
    appid: &str,
    allowed: impl Fn(&str) -> bool,
    method: &str,
    url: &str,
    sent: impl FnOnce() -> SentRequest,
    call: u64,
) -> (Option<RouteAction>, MockDecision) {
    let host = url
        .parse::<http::Uri>()
        .ok()
        .and_then(|uri| uri.host().map(str::to_string));
    let allowed = || host.as_deref().is_some_and(&allowed);
    let (decision, dev_label, dev_no_match, next) = registry::with_registry(|routes| {
        let (decision, no_match, next) =
            routes.decide_call(appid, method, url, sent, allowed, call);
        let dev_label = decision
            .as_ref()
            .filter(|decision| decision.owner == registry::DEV_SESSION_OWNER)
            .and_then(|_| routes.dev.as_ref().map(dev::label));
        let dev_no_match = no_match
            .filter(|no_match| {
                no_match
                    .owners
                    .iter()
                    .any(|owner| owner == registry::DEV_SESSION_OWNER)
            })
            .and_then(|no_match| {
                routes
                    .dev
                    .as_ref()
                    .map(|dev| format!("dev scenario {}: {}", dev::label(dev), no_match.message))
            });
        (decision, dev_label, dev_no_match, next)
    });
    if let Some(message) = dev_no_match {
        dev::warn(appid, message);
    }
    if let MockDecision::Unhandled {
        detail,
        first: true,
    } = &next
    {
        dev::warn(appid, detail.clone());
    }
    let action = decision.map(|decision| decision.action);
    if let (Some(label), Some(action)) = (dev_label, &action) {
        dev::warn(
            appid,
            format!(
                "dev scenario {label} answered {method} {} with {}",
                capture::redact_url(url, capture::REDACTED),
                dev::describe(action)
            ),
        );
    }
    (action, next)
}

/// One Logic context's share of the call log: the calls it made carry its id,
/// and are settled as abandoned when the context shuts down.
struct ContextCalls(u64);

impl ContextCalls {
    /// The context's id, assigned on first use.
    fn of(ctx: &JSContext) -> u64 {
        if let Some(calls) = ctx.get_service::<ContextCalls>() {
            return calls.0;
        }
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        ctx.set_service(ContextCalls(id));
        id
    }
}

impl rong::JSContextService for ContextCalls {
    fn on_shutdown(&self) {
        let context = self.0;
        registry::with_registry(|routes| routes.calls.abandon_context(context));
        observer::mocks_abandoned(context);
    }
}

/// The Rust half of the Logic interceptors, as one JS object.
fn interceptor_host(ctx: &JSContext, resolve: Resolve) -> JSResult<JSObject> {
    let host = JSObject::new(ctx);
    let context = ContextCalls::of(ctx);
    host.set("active", JSFunc::new(ctx, registry::any_active)?)?;
    host.set("bodyLimit", registry::MAX_REQUEST_BODY_BYTES as f64)?;
    host.set("contractLimit", capture::MAX_CAPTURE_BODY_BYTES as f64)?;
    let decide_target = resolve.clone();
    host.set(
        "decide",
        JSFunc::new(
            ctx,
            move |ctx: JSContext,
                  method: String,
                  url: String,
                  headers: String,
                  body: Option<String>,
                  overflow: bool,
                  call: f64|
                  -> JSResult<JSValue> {
                let Some(target) = decide_target(&ctx) else {
                    return Ok(JSValue::undefined(&ctx));
                };
                let call_id = call as u64;
                let inspector_on = observer::inspector_active();
                let mut inspector_sent = inspector_on.then(|| {
                    let parsed = serde_json::from_str(&headers).unwrap_or_default();
                    SentRequest::new(parsed, body.clone(), overflow)
                });
                let (action, next) = decide_request(
                    &target.appid,
                    |host| (target.allowed)(host),
                    &method,
                    &url,
                    || {
                        inspector_sent.clone().unwrap_or_else(|| {
                            let parsed = serde_json::from_str(&headers).unwrap_or_default();
                            SentRequest::new(parsed, body, overflow)
                        })
                    },
                    call_id,
                );
                if let Some(sent) = inspector_sent.take() {
                    registry::with_registry(|routes| {
                        if let Some(call) = routes.calls.find(call_id) {
                            call.sent = Some(sent);
                        }
                    });
                    match (&action, &next) {
                        (
                            None | Some(RouteAction::Continue),
                            MockDecision::Unhandled { detail, .. },
                        ) => {
                            report_mocked(call_id, Err(detail));
                        }
                        (Some(action), _) => report_mocked(call_id, Ok(action)),
                        (None, _) => {}
                    }
                }
                match action {
                    None | Some(RouteAction::Continue) => next_js(&ctx, next, None),
                    Some(RouteAction::Abort(kind)) => Err(fetch_failed(kind)),
                    Some(RouteAction::Fulfill(fulfill)) => fulfillment_js(&ctx, fulfill),
                    Some(RouteAction::Sse(sse)) => sse_js(&ctx, sse),
                    Some(RouteAction::Patch(patch)) => {
                        let object = JSObject::new(&ctx);
                        object.set("patch", patch.to_string())?;
                        next_js(&ctx, next, Some(object))
                    }
                    Some(RouteAction::Hang { token }) => {
                        let object = JSObject::new(&ctx);
                        object.set("hang", token as f64)?;
                        Ok(object.into_js_value())
                    }
                }
            },
        )?,
    )?;
    let observe_target = resolve.clone();
    host.set(
        "observe",
        JSFunc::new(
            ctx,
            move |ctx: JSContext, kind: String, method: String, url: String| -> JSResult<JSValue> {
                let Some(target) = observe_target(&ctx) else {
                    return Ok(JSValue::null(&ctx));
                };
                let kind = if kind == "sse" { "sse" } else { "fetch" };
                match registry::with_registry(|routes| {
                    let observed = routes.observe(&target.appid, kind, &method, &url);
                    if let Some((id, _)) = observed {
                        routes.calls.set_context(id, context);
                    }
                    observed
                }) {
                    Some((id, contract)) => json_to_js(&ctx, &serde_json::json!([id, contract])),
                    None => Ok(JSValue::null(&ctx)),
                }
            },
        )?,
    )?;
    host.set(
        "settle",
        JSFunc::new(
            ctx,
            |id: f64,
             status: f64,
             error: Option<String>,
             content_type: Option<String>,
             body: JSValue,
             note: Option<String>|
             -> JSResult<()> {
                let body = if let Some(note) = note {
                    Some(capture::RecordedBody::Omitted(note))
                } else if body.is_string() {
                    Some(capture::RecordedBody::Text(body.to_rust::<String>()?))
                } else {
                    None
                };
                let status = (100.0..=999.0).contains(&status).then_some(status as u16);
                observer::mock_settled(id as u64, error.as_deref());
                registry::with_registry(|routes| {
                    routes.settle(
                        id as u64,
                        capture::Settled {
                            status,
                            error,
                            content_type: content_type.filter(|kind| !kind.is_empty()),
                            body,
                        },
                    )
                });
                Ok(())
            },
        )?,
    )?;
    host.set(
        "ended",
        JSFunc::new(ctx, |call: f64, error: Option<String>| {
            observer::mock_ended(call as u64, error.as_deref());
        })?,
    )?;
    host.set(
        "patchBody",
        JSFunc::new(
            ctx,
            |patch: String, text: String, url: String| -> JSResult<String> {
                apply_patch_json(&patch, &text).map_err(|message| {
                    HostError::new(
                        rong::error::E_IO,
                        format!("test route patchJson: {message} ({url})"),
                    )
                    .with_name("TypeError")
                    .into()
                })
            },
        )?,
    )?;
    host.set(
        "holds",
        JSFunc::new(ctx, |token: f64| -> bool {
            registry::with_registry(|routes| routes.holds(token as u64))
        })?,
    )?;
    host.set(
        "released",
        JSFunc::new(ctx, || -> JSResult<()> {
            Err(HostError::new(rong::error::E_IO, "fetch failed")
                .with_name("TypeError")
                .with_data(rong::err_data!({ detail: ("released by test route: hang ended") }))
                .into())
        })?,
    )?;
    host.set(
        "fail",
        JSFunc::new(ctx, |detail: String| -> JSResult<()> {
            Err(fetch_failed_with(detail))
        })?,
    )?;
    let instance_target = resolve.clone();
    host.set(
        "mockInstance",
        JSFunc::new(
            ctx,
            move |ctx: JSContext, known: f64| -> JSResult<JSValue> {
                let Some(target) = instance_target(&ctx) else {
                    return Err(fetch_failed_with("this context belongs to no lxapp".into()));
                };
                mock_instance(&ctx, &target.appid, known as u64)
            },
        )?,
    )?;
    let answer_target = resolve.clone();
    host.set(
        "mockAnswer",
        JSFunc::new(
            ctx,
            move |ctx: JSContext, key: String, answer: JSValue, call: f64| -> JSResult<JSValue> {
                let Some(target) = answer_target(&ctx) else {
                    return Err(fetch_failed_with("this context belongs to no lxapp".into()));
                };
                mock_answer(&ctx, &target.appid, &key, answer, call as u64)
            },
        )?,
    )?;
    let place_target = resolve.clone();
    host.set(
        "mockPlace",
        JSFunc::new(
            ctx,
            move |ctx: JSContext, stack: String| -> Option<String> {
                let target = place_target(&ctx)?;
                registry::with_registry(|routes| routes.mocks.locate(&target.appid, &stack))
            },
        )?,
    )?;
    let failed_target = resolve.clone();
    host.set(
        "mockFailed",
        JSFunc::new(
            ctx,
            move |ctx: JSContext, key: String, detail: String, call: f64| -> JSResult<JSValue> {
                let appid = failed_target(&ctx).map(|target| target.appid);
                report_mocked(call as u64, Err(&detail));
                Err(mock_failure(appid.as_deref(), &key, detail))
            },
        )?,
    )?;
    let runner = ctx.eval::<JSFunc>(Source::from_bytes(MOCK_RUNNER))?;
    host.set("mocks", runner.call::<_, JSValue>(None, (host.clone(),))?)?;
    Ok(host)
}

/// The decision for the layer below a route: the object to return
/// (`{ patch }` or a new one) marked `{ mock: key }` or `{ unhandled }`;
/// `undefined` when the real backend answers and nothing else is set.
fn next_js(ctx: &JSContext, next: MockDecision, object: Option<JSObject>) -> JSResult<JSValue> {
    let (key, value) = match next {
        MockDecision::Real => {
            return Ok(object.map_or_else(|| JSValue::undefined(ctx), JSObject::into_js_value));
        }
        MockDecision::Mock { key } => ("mock", key),
        MockDecision::Unhandled { detail, .. } => ("unhandled", detail),
    };
    let object = object.unwrap_or_else(|| JSObject::new(ctx));
    object.set(key, value)?;
    Ok(object.into_js_value())
}

/// Tells the Inspector how the mock layers answered a Logic call. A page's `fetch` logs no sent
/// request: the page reports that one itself.
fn report_mocked(call: u64, outcome: Result<&RouteAction, &str>) {
    if !observer::inspector_active() {
        return;
    }
    let Some(call) = registry::with_registry(|routes| routes.calls.find(call).cloned()) else {
        return;
    };
    if let Some(sent) = &call.sent {
        observer::emit_mocked(&call, sent, outcome);
    }
}

/// Record a handler failure, warn the session, and build the error the
/// request rejects with.
fn mock_failure(appid: Option<&str>, key: &str, detail: String) -> rong::RongJSError {
    if let Some(appid) = appid {
        registry::with_registry(|routes| routes.mocks.failed(appid, key, &detail));
        dev::warn(appid, detail.clone());
    }
    fetch_failed_with(detail)
}

/// `{ generation, map }` when the app's mocks changed since `known` (the
/// bundle evaluated again: fresh handler state), else `undefined`.
fn mock_instance(ctx: &JSContext, appid: &str, known: u64) -> JSResult<JSValue> {
    let Some((generation, source, script)) = registry::with_registry(|routes| {
        routes
            .mocks
            .set(appid)
            .map(|set| (set.generation, set.source.clone(), set.script.clone()))
    }) else {
        return Err(fetch_failed_with(format!(
            "no mocks are loaded for lxapp '{appid}'"
        )));
    };
    if generation == known {
        return Ok(JSValue::undefined(ctx));
    }
    let map = ctx
        .eval::<JSValue>(Source::from_bytes(source.to_string()).with_name(script))
        .map_err(|err| {
            mock_failure(
                Some(appid),
                "mocks/index.ts",
                format!("mocks/index.ts failed to load: {err}"),
            )
        })?;
    if map.clone().into_object().is_none() {
        return Err(mock_failure(
            Some(appid),
            "mocks/index.ts",
            "mocks/index.ts: the default export must be an object of handlers".into(),
        ));
    }
    let object = JSObject::new(ctx);
    object.set("generation", generation as f64)?;
    object.set("map", map)?;
    Ok(object.into_js_value())
}

/// A fresh evaluation of the app's `mocks/grants.ts` when the mocks' generation moved past
/// `known`: grants are a mock, so they start over whenever the handlers do.
fn mock_grants(ctx: &JSContext, appid: &str, known: u64) -> JSResult<JSValue> {
    let loaded = registry::with_registry(|routes| {
        routes
            .mocks
            .set(appid)
            .and_then(|set| set.grants.clone().map(|source| (set.generation, source)))
    });
    let Some((generation, source)) = loaded else {
        return Ok(JSValue::null(ctx));
    };
    if generation == known {
        return Ok(JSValue::undefined(ctx));
    }
    let value = ctx
        .eval::<JSValue>(Source::from_bytes(source.to_string()))
        .map_err(|err| auto_err(format!("mocks/grants.ts failed to load: {err}")))?;
    let object = JSObject::new(ctx);
    object.set("generation", generation as f64)?;
    object.set("value", value)?;
    Ok(object.into_js_value())
}

/// Parse what a handler returned as one route answer and turn it into the
/// hit the wrapper serves.
fn mock_answer(
    ctx: &JSContext,
    appid: &str,
    key: &str,
    answer: JSValue,
    call: u64,
) -> JSResult<JSValue> {
    let invalid = |reason: String| {
        let detail = format!("mock handler '{key}' returned an invalid answer: {reason}");
        report_mocked(call, Err(&detail));
        mock_failure(Some(appid), key, detail)
    };
    let Some(object) = answer.into_object() else {
        return Err(invalid(
            "an answer is an object like { json }, { status }, { sse }, { abort }, { hang } or              { continue: true }"
                .into(),
        ));
    };
    for field in lingxia_control_protocol::mock::SCENARIO_ONLY_FIELDS {
        if object.has_property(field)? {
            return Err(invalid(format!(
                "'{field}' is a scenario field; a handler returns one answer per call"
            )));
        }
    }
    let action = match parse_handler(&object) {
        Ok(mut answers) if answers.len() == 1 => answers.remove(0),
        Ok(_) => return Err(invalid("a handler returns one answer per call".into())),
        Err(err) => return Err(invalid(err.to_string())),
    };
    let mut action = scenario::render_action(&action, registry::now_ms());
    registry::with_registry(|routes| {
        let hold = match &mut action {
            RouteAction::Hang { token } => Some(token),
            RouteAction::Sse(sse) if sse.stays_open() => Some(&mut sse.hold),
            _ => None,
        };
        if let Some(token) = hold {
            *token = routes.hold_for_mock(appid);
        }
        routes.mock_answered(call, key, &action);
    });
    report_mocked(call, Ok(&action));
    match action {
        RouteAction::Continue => {
            let object = JSObject::new(ctx);
            object.set("real", true)?;
            Ok(object.into_js_value())
        }
        RouteAction::Abort(kind) => Err(fetch_failed_with(format!(
            "aborted by mock handler '{key}': {}",
            kind.as_str()
        ))),
        RouteAction::Fulfill(fulfill) => fulfillment_js(ctx, fulfill),
        RouteAction::Sse(sse) => sse_js(ctx, sse),
        RouteAction::Patch(patch) => {
            let object = JSObject::new(ctx);
            object.set("patch", patch.to_string())?;
            Ok(object.into_js_value())
        }
        RouteAction::Hang { token } => {
            let object = JSObject::new(ctx);
            object.set("hang", token as f64)?;
            Ok(object.into_js_value())
        }
    }
}

/// Install the route-aware `fetch` wrapper in a context whose `fetch` is
/// already registered. A context without `fetch` is left untouched.
pub(crate) fn install_fetch_interceptor(
    ctx: &JSContext,
    resolve: impl Fn(&JSContext) -> Option<LogicTarget> + 'static,
) -> JSResult<()> {
    let original = ctx.global().get::<_, JSValue>("fetch")?;
    if original.is_undefined() {
        return Ok(());
    }
    let resolve: Resolve = Rc::new(resolve);
    let grants_target = resolve.clone();
    // A plugin playground's grants: `{ generation, value }` when they started over since
    // `known`, `undefined` when not, `null` when this lxapp has none loaded.
    ctx.global().set(
        "__lxDevGrants",
        JSFunc::new(
            ctx,
            move |ctx: JSContext, known: f64| -> JSResult<JSValue> {
                let Some(target) = grants_target(&ctx) else {
                    return Ok(JSValue::null(&ctx));
                };
                mock_grants(&ctx, &target.appid, known as u64)
            },
        )?,
    )?;
    let host = interceptor_host(ctx, resolve)?;
    let installer = ctx.eval::<JSFunc>(Source::from_bytes(FETCH_INTERCEPTOR))?;
    installer.call::<_, ()>(None, (original, host))
}

/// The route-aware wrapper of a `Rong.SSE` class.
pub(crate) fn wrap_sse(
    ctx: &JSContext,
    original: JSValue,
    resolve: impl Fn(&JSContext) -> Option<LogicTarget> + 'static,
) -> JSResult<JSValue> {
    let host = interceptor_host(ctx, Rc::new(resolve))?;
    let installer = ctx.eval::<JSFunc>(Source::from_bytes(SSE_INTERCEPTOR))?;
    installer.call::<_, JSValue>(None, (original, host))
}

/// Replace `Rong.SSE` in a context whose `Rong` is not frozen (tests).
#[cfg(test)]
pub(crate) fn install_sse_interceptor(
    ctx: &JSContext,
    resolve: impl Fn(&JSContext) -> Option<LogicTarget> + 'static,
) -> JSResult<()> {
    let Some(rong) = ctx.global().get::<_, JSValue>("Rong")?.into_object() else {
        return Ok(());
    };
    let original = rong.get::<_, JSValue>("SSE")?;
    if original.is_undefined() {
        return Ok(());
    }
    rong.set("SSE", wrap_sse(ctx, original, resolve)?)
        .map(|_| ())
}

/// Apply a route's merge patch to a real response body.
pub(crate) fn apply_patch_json(patch: &str, body: &str) -> Result<String, String> {
    let patch: Value =
        serde_json::from_str(patch).map_err(|err| format!("invalid patch: {err}"))?;
    let mut target: Value = serde_json::from_str(body)
        .map_err(|_| "the response body is not JSON, so it cannot be patched".to_string())?;
    registry::merge_patch(&mut target, &patch);
    Ok(target.to_string())
}

fn fulfillment_js(ctx: &JSContext, fulfill: Fulfill) -> JSResult<JSValue> {
    let object = JSObject::new(ctx);
    object.set("status", fulfill.status as f64)?;
    if let Some(text) = fulfill.status_text {
        object.set("statusText", text)?;
    }
    object.set("headers", headers_js(ctx, fulfill.headers)?)?;
    match fulfill.body {
        Some(ResponseBody::Text(text)) => object.set("body", text)?,
        Some(ResponseBody::Binary(bytes)) => {
            object.set("body", JSArrayBuffer::from_bytes_owned(ctx, bytes)?)?
        }
        None => object.set("body", JSValue::null(ctx))?,
    };
    object.set("delay", f64::from(fulfill.delay_ms))?;
    Ok(object.into_js_value())
}

fn headers_js(ctx: &JSContext, headers: Vec<(String, String)>) -> JSResult<JSValue> {
    let headers = headers
        .into_iter()
        .map(|(name, value)| Value::Array(vec![Value::String(name), Value::String(value)]))
        .collect();
    json_to_js(ctx, &Value::Array(headers))
}

/// `{ status: 200, headers, delay, hold, sse: [step] }`. A step carries its
/// wire `text` for `fetch` and its fields for `Rong.SSE`.
fn sse_js(ctx: &JSContext, sse: SseAnswer) -> JSResult<JSValue> {
    let steps: Vec<Value> = sse
        .steps
        .iter()
        .map(|step| match step {
            SseStep::Event {
                event,
                data,
                id,
                retry,
            } => serde_json::json!({
                "text": step.frame(),
                "event": event,
                "data": data,
                "id": id,
                "retry": retry,
            }),
            SseStep::Comment(comment) => {
                serde_json::json!({ "text": step.frame(), "comment": comment })
            }
            SseStep::Delay(ms) => serde_json::json!({ "delay": ms }),
            SseStep::Drop => serde_json::json!({ "drop": true }),
        })
        .collect();
    let object = JSObject::new(ctx);
    object.set("status", 200.0)?;
    object.set("headers", headers_js(ctx, sse.headers)?)?;
    object.set("delay", f64::from(sse.delay_ms))?;
    object.set("hold", sse.hold as f64)?;
    object.set("sse", json_to_js(ctx, &Value::Array(steps))?)?;
    Ok(object.into_js_value())
}

fn logic_target(ctx: &JSContext) -> Option<LogicTarget> {
    let app = LxApp::from_ctx(ctx).ok()?;
    let appid = app.appid.clone();
    let weak = Arc::downgrade(&app);
    Some(LogicTarget {
        appid,
        allowed: Box::new(move |host| {
            weak.upgrade()
                .is_some_and(|app| app.is_domain_allowed(host))
        }),
    })
}

/// Logic-context hook: route an lxapp's `fetch` by its appid and policy.
pub fn install_logic_fetch_interceptor(ctx: &JSContext) -> JSResult<()> {
    // Read-only bootstrap gate, bound to this context's app. It grants no
    // authority to install handlers or alter another app's selection.
    ctx.global().set(
        "__lxWaitForDevMocks",
        JSFunc::new(ctx, |ctx: JSContext| {
            let target = logic_target(&ctx).map(|target| target.appid);
            async move {
                let appid = target.ok_or_else(|| {
                    auto_err("E_INVALID_STATE: dev mocks require an lxapp context")
                })?;
                if left_alone(&appid) {
                    return Ok(());
                }
                registry::with_registry(|routes| routes.mocks.logic_starts(&appid));
                dev::wait_for_mocks().await.map_err(auto_err)
            }
        })?,
    )?;
    install_fetch_interceptor(ctx, logic_target)
}

/// Logic-context hook: the half of native mocks that runs this lxapp's `'native …'`
/// handlers, in the module instance its `fetch` handlers use.
pub fn install_logic_native_mocks(ctx: &JSContext) -> JSResult<()> {
    let host = interceptor_host(ctx, Rc::new(logic_target))?;
    native::install(ctx, host.get::<_, JSValue>("mocks")?)
}

/// `Rong.SSE` wrapper registered with lxapp, applied to every Logic context
/// before `Rong` is frozen: route an lxapp's SSE connections like its
/// `fetch`.
pub fn wrap_logic_sse(ctx: &JSContext, original: JSValue) -> JSResult<JSValue> {
    wrap_sse(ctx, original, logic_target)
}

#[cfg(test)]
mod tests;
