//! `session.mock.*`: who answers the app's calls, changed on both sides of
//! the session as one operation for `lxdev mock` and the Runner's Inspector.
//! The host answers for HTTP and native targets, the companion for Functions.
//!
//! One change runs at a time. It belongs to the runtime connection it began
//! on, never overlaps a test run, and a disconnect's cleanup waits its turn.

use super::*;
use lingxia_control_protocol::dev_session::capabilities::{MOCK, SCENARIO_FUNCTION};
use lingxia_control_protocol::methods::session::companion as companion_method;
use lingxia_control_protocol::methods::session::mock as method;
use lingxia_control_protocol::methods::session::{network, test};
use lingxia_control_protocol::mock::{self, MockMode, companion as mock_protocol};
use lingxia_control_protocol::scenario::{
    self as format, DEV_OWNER, Resolved, companion,
    files::{self, Loaded},
};
use lingxia_control_protocol::{ControlError, ControlResponse, methods};
use serde_json::{Value, json};
use std::cell::OnceCell;

type Answer = std::result::Result<Value, ControlError>;

/// What `lxapp.restart` takes for the lxapp in front.
const CURRENT_APP: &str = "current";
/// The host answers a change at once, unless its Logic thread is busy.
const HOST_TIMEOUT: Duration = Duration::from_secs(20);
/// How long a test start waits for a change in progress.
const TEST_START_WAIT: Duration = Duration::from_millis(method::TEST_START_WAIT_MS);
/// How long a change waits for an app that has just connected.
const STARTUP_WAIT: Duration = Duration::from_secs(30);
/// How often a status is read again when a change passed under it.
const STATUS_READS: usize = 3;

fn error(code: &str, message: impl Into<String>) -> ControlError {
    ControlError {
        code: code.into(),
        message: message.into(),
        data: None,
    }
}

/// Whether a host request that failed this way may still have applied.
fn unconfirmed(error: &ControlError) -> bool {
    matches!(
        error.code.as_str(),
        companion_method::TIMEOUT | RUNTIME_DISCONNECTED | APP_IN_BACKGROUND
    )
}

/// Whether `method` changes one side of what `session.mock.*` changes on both.
/// The dev server and a test run send these; a client's would go around the
/// one change at a time and a test run's answers.
pub(super) fn changes_one_side(method: &str) -> bool {
    matches!(
        method,
        companion_method::SCENARIO_USE
            | companion_method::SCENARIO_CLEAR
            | companion_method::MOCK_SET
            | companion_method::MOCK_RESET
            | network::SCENARIO_USE
            | network::SCENARIO_CLEAR
            | network::SCENARIO_PAUSE
            | network::SCENARIO_RESUME
            | network::MOCK_LOAD
            | network::MOCK_READY
            | network::MOCK_UNLOAD
            | network::MOCK_SET
            | network::MOCK_RESET
    )
}

impl DevServerState {
    /// Answer one `session.mock.*` request for the runtime connection
    /// `runtime`, or without one for the connection there is once it is this
    /// request's turn.
    pub(super) fn mock_reply(
        &self,
        runtime: Option<(u64, Sender<DevSessionMessage>)>,
        id: String,
        method: &str,
        params: Option<Value>,
    ) -> DevSessionMessage {
        let live = Live {
            state: self,
            runtime: runtime.map(Some).map_or_else(OnceCell::new, OnceCell::from),
        };
        let (result, error) = match self.mock_request(&live, method, params.unwrap_or_default()) {
            Ok(result) => (Some(result), None),
            Err(error) => (None, Some(error)),
        };
        DevSessionMessage::Response(ControlResponse { id, result, error })
    }

    fn mock_request(&self, session: &dyn Session, name: &str, params: Value) -> Answer {
        match name {
            method::STATUS => {
                // The two sides are read one after the other: a change in between shows half of
                // each.
                let mut reads = 1;
                loop {
                    let turn = self.mock_turn();
                    let mut status = status(session)?;
                    let now = self.mock_turn();
                    // One that is still at work outlasts the next read as well.
                    let changing = turn.is_none() || now.is_none();
                    let whole = status["changing"] != true && (changing || turn == now);
                    if whole || reads == STATUS_READS {
                        status["changing"] = json!(changing || !whole);
                        status["loadErrors"] = (self.mock_load_errors().iter())
                            .map(|(appid, error)| json!({ "appid": appid, "error": error }))
                            .collect();
                        return Ok(status);
                    }
                    reads += 1;
                }
            }
            method::SCENARIOS => return Ok(scenarios(&self.scenario_roots())),
            method::SELECT
            | method::USE
            | method::CLEAR
            | method::RESET
            | method::RELOAD
            | method::OPEN_ENTRY => {}
            _ => {
                return Err(error(
                    "unknown_method",
                    format!("unknown mock method {name}"),
                ));
            }
        }
        let _change = self.begin_mock_change()?;
        if test_run(session)?.is_some() {
            return Err(error(
                method::TEST_RUN_ACTIVE,
                "a test run is active; its answers must not change under it. Try again when it ends",
            ));
        }
        if !self.drop_ended_runs(None)
            && let Some(reason) = self.companion_cleanup_error()
        {
            return Err(error(
                "companion_cleanup_unconfirmed",
                format!("nothing changed: {reason}"),
            ));
        }
        if name == method::RELOAD {
            return session.host(methods::lxapp::RESTART, Some(json!({"appid":CURRENT_APP})));
        }
        // Check inside the change lock. Another client may have replaced the scenario
        // between the Inspector snapshot and its click.
        let checked = if params["installedMs"].is_u64() {
            let mut status = session.host(network::STATUS, None)?;
            if status["scenario"]["installedMs"] != params["installedMs"]
                || status["suspended"] == true
                || status["transitionPending"] == true
            {
                return Err(error(
                    "invalid_scenario",
                    "the active scenario changed or is unavailable",
                ));
            }
            Some(status["scenario"].take())
        } else {
            None
        };
        if name == method::OPEN_ENTRY {
            let active =
                checked.ok_or_else(|| error("invalid_params", "missing scenario installation"))?;
            let page = params["page"]
                .as_str()
                .ok_or_else(|| error("invalid_params", "missing page"))?;
            let entries = active["preview"]["entries"].as_array();
            if !entries.is_some_and(|list| list.iter().any(|e| e["page"] == page)) {
                return Err(error(
                    "invalid_params",
                    "page is not an entry for this scenario",
                ));
            }
            return session.host(methods::lxapp_nav::TO, Some(json!({
                "appid":active["appid"].as_str().unwrap_or(CURRENT_APP), "page":page, "shortcut":true
            })));
        }
        let mut restarts = checked
            .as_ref()
            .and_then(|active| active["appid"].as_str())
            .unwrap_or(CURRENT_APP)
            .to_string();
        let mut result = match name {
            method::SELECT => {
                let mode = params["mode"]
                    .as_str()
                    .and_then(MockMode::parse)
                    .ok_or_else(|| error("invalid_params", "mode is \"all\" or \"none\""))?;
                let targets: Vec<String> = match params.get("targets") {
                    None | Some(Value::Null) => Vec::new(),
                    Some(targets) => serde_json::from_value(targets.clone())
                        .map_err(|_| error("invalid_params", "targets is a list of targets"))?,
                };
                select(session, mode, &targets, &self.mocks_root())?
            }
            method::USE => {
                let scenario = Scenario::from_params(&params, &self.scenario_roots())?;
                let mut appid = params["appid"].as_str().map(str::to_owned);
                if let Some(active) = checked {
                    if active["fileId"].as_str() != scenario.file_id.as_deref()
                        || active["source"] != scenario.source
                        || active["variant"].as_str() != scenario.variant.as_deref()
                    {
                        return Err(error(
                            "invalid_scenario",
                            "the active scenario changed, refresh and try again",
                        ));
                    }
                    if params["resetState"] == true {
                        let resolved = scenario
                            .loaded
                            .file
                            .resolve(scenario.variant.as_deref())
                            .map_err(|err| error("invalid_scenario", err))?;
                        if resolved.preview != active["preview"] {
                            return Err(error(
                                "invalid_scenario",
                                "the file changed, apply changes before resetting state",
                            ));
                        }
                    }
                    appid = active["appid"].as_str().map(str::to_owned);
                }
                let status = install(session, &scenario, appid.as_deref())?;
                if let Some(appid) = status["target"]["appid"].as_str() {
                    restarts = appid.to_string();
                }
                json!({ "scope": "session", "status": status })
            }
            method::CLEAR => clear(session)?,
            _ => reset(session)?,
        };
        if params["restart"] == true {
            restart_app(session, &restarts, &mut result)?;
        }
        Ok(result)
    }

    /// The lxapps of this session, as projects on disk.
    fn lxapp_projects(&self) -> Vec<PathBuf> {
        super::super::lxapp_watch::discover_watch_roots(&self.project_root)
            .unwrap_or_default()
            .into_iter()
            .map(|root| root.path)
            .chain(self.lock_attached().iter().map(|app| app.source.clone()))
            .collect()
    }

    /// The session's project first, as `lxdev` looks in it first.
    fn scenario_roots(&self) -> Vec<PathBuf> {
        let mut projects = vec![self.project_root.clone()];
        projects.extend(self.lxapp_projects());
        files::roots(projects)
    }

    /// Where the session's `mocks/index.ts` is, or belongs.
    fn mocks_root(&self) -> PathBuf {
        let mut roots: Vec<PathBuf> = self
            .lxapp_projects()
            .iter()
            .map(|app| super::super::mocks::root_for(app))
            .collect();
        if roots.is_empty() {
            roots.push(super::super::mocks::root_for(&self.project_root));
        }
        let first = roots.iter().position(|root| has_handlers(root));
        roots.swap_remove(first.unwrap_or(0))
    }

    /// From before a connection is there until its app has the mocks: a
    /// status shows none before, and a change would be made without them.
    pub(super) fn begin_mock_startup(self: &Arc<Self>) -> MockStartup {
        self.mock_startups.fetch_add(1, Ordering::SeqCst);
        MockStartup(Arc::clone(self))
    }

    /// Reserve the session's mock state, or refuse: a change never queues
    /// behind another, which may take a minute. It waits for an app that has
    /// just connected or gone, as a script starts one and goes on.
    fn begin_mock_change(&self) -> std::result::Result<MockChange<'_>, ControlError> {
        let deadline = Instant::now() + STARTUP_WAIT;
        while self.mocks_unsettled() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
        }
        self.try_mock_change().ok_or_else(|| {
            error(
                method::BUSY,
                "another mock change is in progress; retry after it finishes",
            )
        })
    }

    /// Which change was the last, or `None` while one runs, a disconnect's
    /// cleanup is owed or an app still gets its mocks.
    fn mock_turn(&self) -> Option<u64> {
        let turn = self.mock_turns.load(Ordering::SeqCst);
        (turn.is_multiple_of(2) && !self.mocks_unsettled()).then_some(turn)
    }

    fn mocks_unsettled(&self) -> bool {
        self.mock_cleanups.load(Ordering::SeqCst) > 0
            || self.mock_startups.load(Ordering::SeqCst) > 0
    }

    fn try_mock_change(&self) -> Option<MockChange<'_>> {
        let lock = match self.mock_change.try_lock() {
            Ok(lock) => lock,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return None,
        };
        // Asked under the lock: a disconnect counts its cleanup before it waits for it.
        if self.mocks_unsettled() {
            return None;
        }
        Some(MockChange::new(self, lock))
    }

    /// Let a disconnect's cleanup finish before a new connection's app starts:
    /// its first Function calls must not meet the old selection. Not longer
    /// than `wait`, as the app would start without its mocks.
    pub(super) fn await_mock_cleanup(&self, wait: Duration) -> bool {
        let deadline = Instant::now() + wait;
        while self.mock_cleanups.load(Ordering::SeqCst) > 0 {
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(20));
        }
        true
    }

    /// Hold changes back while a test run starts: from then on the host
    /// reports the run. `None` when one is still going after a minute.
    pub(super) fn hold_mock_changes(&self) -> Option<MockChange<'_>> {
        let deadline = Instant::now() + TEST_START_WAIT;
        loop {
            if let Some(change) = self.try_mock_change() {
                return Some(change);
            }
            if Instant::now() >= deadline {
                return None;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// The runtime connection dropped: what the developer switched goes with
    /// it, in the companion too. A change in progress finishes first, and none
    /// starts before this is through. Whoever took the connection out counted
    /// this in `mock_cleanups`, before a new one could be there.
    pub(super) fn drop_dev_mocks(state: &Arc<Self>) {
        let state = Arc::clone(state);
        thread::spawn(move || {
            let lock = state
                .mock_change
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let change = MockChange::new(&state, lock);
            state.clear_companion_owner(DEV_OWNER.to_string());
            state.drop_companion_mock_owner(mock::DEV_OWNER.to_string());
            // Free for whoever waits for the count.
            drop(change);
            state.mock_cleanups.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

/// A connection whose app does not have the session's mocks yet.
pub(super) struct MockStartup(Arc<DevServerState>);

impl Drop for MockStartup {
    fn drop(&mut self) {
        self.0.mock_startups.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The session's mock state, reserved.
pub(super) struct MockChange<'a> {
    state: &'a DevServerState,
    _lock: std::sync::MutexGuard<'a, ()>,
}

impl<'a> MockChange<'a> {
    fn new(state: &'a DevServerState, lock: std::sync::MutexGuard<'a, ()>) -> Self {
        state.mock_turns.fetch_add(1, Ordering::SeqCst);
        Self { state, _lock: lock }
    }
}

impl Drop for MockChange<'_> {
    fn drop(&mut self) {
        self.state.mock_turns.fetch_add(1, Ordering::SeqCst);
    }
}

/// The two sides of a session.
trait Session {
    /// A request to the app host.
    fn host(&self, method: &str, params: Option<Value>) -> Answer;
    /// A `session.companion.*` request.
    fn companion(&self, method: &str, params: Option<Value>) -> Answer;
    /// Whether the companion took a scenario it has not confirmed to be gone.
    fn companion_has_scenario(&self) -> bool;
}

struct Live<'a> {
    state: &'a DevServerState,
    runtime: OnceCell<Option<(u64, Sender<DevSessionMessage>)>>,
}

impl Live<'_> {
    /// The connection the whole request is for.
    fn runtime_id(&self) -> Option<u64> {
        self.runtime
            .get_or_init(|| self.state.runtime_entry())
            .as_ref()
            .map(|(id, _)| *id)
    }
}

impl Session for Live<'_> {
    fn companion_has_scenario(&self) -> bool {
        self.state.companion_has_scenario()
    }

    fn host(&self, method: &str, params: Option<Value>) -> Answer {
        let unavailable = |message: &str| error(RUNTIME_UNAVAILABLE, message);
        let Some(id) = self.runtime_id() else {
            return Err(unavailable(self.state.not_connected()));
        };
        // Behind another client's command, as the host would keep it.
        let _relay = self.state.lock_for_relay(method);
        // A new connection starts from the startup selection: half a change is not its.
        if self.state.current_runtime_id() != Some(id) {
            return Err(unavailable(
                "the app disconnected meanwhile; nothing more was sent to it",
            ));
        }
        let timeout = if method == methods::lxapp::RESTART {
            DEFAULT_COMMAND_TIMEOUT
        } else {
            HOST_TIMEOUT
        };
        let params = params.unwrap_or_else(|| json!({}));
        match self.state.exchange(id, method, params, timeout) {
            None => Err(unavailable("the app disconnected")),
            Some(RelayWait::Answered(message)) => match *message {
                DevSessionMessage::Response(response) => match response.error {
                    Some(error) => Err(error),
                    None => Ok(response.result.unwrap_or_default()),
                },
                _ => Err(error("internal", format!("unexpected answer to {method}"))),
            },
            Some(RelayWait::TimedOut) => Err(error(
                companion_method::TIMEOUT,
                format!("the app did not answer within {}s", timeout.as_secs()),
            )),
            Some(RelayWait::Background) => Err(error(
                APP_IN_BACKGROUND,
                "the app is in the background and did not answer",
            )),
            Some(RelayWait::Disconnected) => Err(error(
                RUNTIME_DISCONNECTED,
                "the app disconnected before it answered",
            )),
        }
    }

    fn companion(&self, method: &str, params: Option<Value>) -> Answer {
        // The new connection's Functions are not this change's either.
        if changes_one_side(method) && self.state.current_runtime_id() != self.runtime_id() {
            return Err(error(
                RUNTIME_UNAVAILABLE,
                "the app disconnected meanwhile; nothing more was sent to the companion",
            ));
        }
        let reply = self
            .state
            .companion_reply("session-mock".into(), method, params);
        match reply {
            DevSessionMessage::Response(ControlResponse {
                error: Some(error), ..
            }) => Err(error),
            DevSessionMessage::Response(response) => Ok(response.result.unwrap_or_default()),
            _ => Err(error("internal", format!("unexpected answer to {method}"))),
        }
    }
}

// ------------------------------- scenarios -------------------------------

/// A scenario to install, under the name the host logs it by.
struct Scenario {
    loaded: Loaded,
    file_id: Option<String>,
    source: String,
    variant: Option<String>,
}

// Compare file identity across discovery, use and apply without forwarding
// a developer's absolute path to the app. Client-provided paths are never opened.
fn file_id(path: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(path.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn local_file_id(path: &Path) -> Option<String> {
    path.canonicalize().ok()?.to_str().map(file_id)
}

impl Scenario {
    /// `{ name }`, one of the session's own, or `{ scenario, source, variant? }`,
    /// a file the client read.
    fn from_params(params: &Value, roots: &[PathBuf]) -> std::result::Result<Self, ControlError> {
        let invalid = |message: String| error("invalid_scenario", message);
        if let Some(name) = params["name"].as_str() {
            if !params["variant"].is_null() {
                return Err(error(
                    "invalid_params",
                    "a name takes its variant as name:variant",
                ));
            }
            let target = files::resolve_name(name, roots).map_err(invalid)?;
            return Ok(Self {
                loaded: files::read_file(&target.path).map_err(invalid)?,
                file_id: local_file_id(&target.path),
                source: target.source,
                variant: target.variant,
            });
        }
        let source = params["source"].as_str().unwrap_or("scenario").to_string();
        let value = params["scenario"].clone();
        let file = format::parse_file(&value).map_err(|err| invalid(format!("{source}: {err}")))?;
        Ok(Self {
            loaded: Loaded { value, file },
            file_id: params["sourcePath"].as_str().map(file_id),
            source,
            variant: params["variant"].as_str().map(str::to_string),
        })
    }
}

/// The session's scenarios, as `lxdev mock list --json` prints them.
fn scenarios(roots: &[PathBuf]) -> Value {
    let found = files::discover(roots);
    json!({
        "roots": roots.iter().map(|root| root.to_string_lossy()).collect::<Vec<_>>(),
        "scenarios": found.iter().map(|entry| {
            let mut value = entry.to_json();
            value["fileId"] = json!(local_file_id(&entry.path));
            value
        }).collect::<Vec<_>>(),
    })
}

fn scenario_support(caps: &Value) -> std::result::Result<(), &'static str> {
    if caps["capabilities"]
        .as_array()
        .is_some_and(|list| list.iter().any(|cap| cap == SCENARIO_FUNCTION))
    {
        Ok(())
    } else if caps["companion"] == true {
        Err(companion_relay::NOT_DECLARED)
    } else {
        Err(companion_relay::NO_COMPANION)
    }
}

/// The host's `session.network.scenario.use` arguments.
fn host_args(scenario: &Scenario, appid: Option<&str>, dry_run: bool) -> Value {
    json!({
        "scenario": scenario.loaded.value,
        "variant": scenario.variant,
        "source": scenario.source,
        "fileId": scenario.file_id,
        "appid": appid,
        "dryRun": dry_run,
    })
}

/// Install `scenario` as the dev scenario, replacing
/// the active one. Everything is validated first; `function` rules are
/// installed before `http` rules while new Logic network calls are blocked.
/// A failed commit leaves admission closed until an explicit clear. Returns
/// the committed status.
fn install(session: &dyn Session, scenario: &Scenario, appid: Option<&str>) -> Answer {
    let source = &scenario.source;
    let invalid = |message: String| error("invalid_scenario", format!("{source}: {message}"));
    let resolved = scenario
        .loaded
        .file
        .resolve(scenario.variant.as_deref())
        .map_err(|err| invalid(err.to_string()))?;
    let checked = session
        .host(
            network::SCENARIO_USE,
            Some(host_args(scenario, appid, true)),
        )
        .map_err(|err| {
            if unconfirmed(&err) || err.code == RUNTIME_UNAVAILABLE {
                ControlError {
                    message: format!("{source} was not installed: {}", err.message),
                    ..err
                }
            } else {
                // Dry-run rejection precedes pause and cannot have replaced the active rules.
                ControlError {
                    code: "invalid_scenario".into(),
                    message: format!("{source} is not a valid scenario: {}", err.message),
                    ..err
                }
            }
        })?;
    let appid = Some(
        checked["target"]["appid"]
            .as_str()
            .ok_or_else(|| error("no_target", "no home or current lxapp to answer for"))?,
    );
    let functions = resolved.function_rules().count();
    // A failed discovery is not evidence that no companion participates.
    let caps = session
        .companion(companion_method::CAPABILITIES, None)
        .map_err(|err| undiscovered("scenario", err))?;
    let support = scenario_support(&caps);
    if functions > 0
        && let Err(reason) = &support
    {
        return Err(invalid(resolved.functions_unsupported(reason)));
    }
    let paused = pause(session, source, None)?;
    let generation = paused["generation"]
        .as_u64()
        .ok_or_else(|| error("internal", "the app did not return a scenario generation"))?;
    let companion_change = if functions > 0 {
        let params = serde_json::to_value(resolved.companion_use(DEV_OWNER, Some(source)))
            .unwrap_or_default();
        session
            .companion(companion_method::SCENARIO_USE, Some(params))
            .map_err(|err| ("functions", companion_failure(&resolved, &err), err.code))
    } else if support.is_ok() {
        // The previous scenario's function rules must not outlive it.
        session
            .companion(
                companion_method::SCENARIO_CLEAR,
                Some(json!({ "owner": DEV_OWNER })),
            )
            .map_err(|err| ("functionClear", err.message, err.code))
    } else {
        Ok(Value::Null)
    };
    if let Err((phase, detail, code)) = companion_change {
        // The companion kept its previous rules and the host has not changed:
        // the previous scenario stays whole, so admission can reopen.
        let resumed = companion::left_previous_rules(&code).then(|| {
            session.host(
                network::SCENARIO_RESUME,
                Some(json!({ "generation": generation })),
            )
        });
        if let Some(Ok(_)) = resumed {
            return Err(ControlError {
                code: "scenario_rejected".into(),
                message: format!(
                    "{source} was not installed ({phase}): {detail}; the previous scenario stays active"
                ),
                data: Some(json!({ "scope": "session", "phase": phase, "networkBlocked": false })),
            });
        }
        let admission = match resumed {
            Some(Err(err)) => Admission::after(&err),
            _ if code == RUNTIME_UNAVAILABLE => Admission::Reconnected,
            _ => Admission::Blocked,
        };
        return Err(transition_failed(source, phase, &detail, admission));
    }
    let mut commit = host_args(scenario, appid, false);
    commit["generation"] = json!(generation);
    let mut status = session
        .host(network::SCENARIO_USE, Some(commit))
        .map_err(|err| {
            transition_failed(source, "httpCommit", &err.message, Admission::after(&err))
        })?;
    // The host does not count these; the companion has only just taken them.
    let rules = status
        .pointer_mut("/scenario/rules")
        .and_then(Value::as_array_mut);
    for rule in rules.into_iter().flatten() {
        if rule["kind"] == "function" {
            rule["hits"] = json!(0);
        }
    }
    Ok(status)
}

fn undiscovered(what: &str, err: ControlError) -> ControlError {
    ControlError {
        message: format!("cannot discover {what} participants: {}", err.message),
        ..err
    }
}

/// Refuse new Logic network calls until the transition ends.
fn pause(session: &dyn Session, source: &str, params: Option<Value>) -> Answer {
    session
        .host(network::SCENARIO_PAUSE, params)
        .map_err(|err| {
            if unconfirmed(&err) {
                transition_failed(source, "pause", &err.message, Admission::after(&err))
            } else {
                err
            }
        })
}

/// Whether the app's Logic network calls are admitted after a transition that
/// did not finish.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Admission {
    /// The host kept them closed.
    Blocked,
    /// The host did not say: the transition may have finished.
    Unknown,
    /// The connection is gone, and its transition with it.
    Reconnected,
}

impl Admission {
    /// After the host's last step of a transition failed.
    fn after(err: &ControlError) -> Self {
        match err.code.as_str() {
            RUNTIME_UNAVAILABLE | RUNTIME_DISCONNECTED => Self::Reconnected,
            _ if unconfirmed(err) => Self::Unknown,
            _ => Self::Blocked,
        }
    }
}

fn transition_failed(
    source: &str,
    phase: &str,
    detail: &str,
    admission: Admission,
) -> ControlError {
    let (message, blocked) = match admission {
        Admission::Blocked => (
            format!(
                "{source} did not commit ({phase}): {detail}; new Logic network calls stay \
                 blocked until the scenario is cleared"
            ),
            json!(true),
        ),
        Admission::Unknown => (
            format!(
                "whether {source} committed is unknown ({phase}): {detail}; if new Logic network \
                 calls stay blocked, clear the scenario"
            ),
            Value::Null,
        ),
        Admission::Reconnected => (
            format!(
                "{source} did not commit ({phase}): {detail}; the next connection starts without \
                 a scenario"
            ),
            json!(false),
        ),
    };
    ControlError {
        code: "scenario_state_unknown".into(),
        message,
        data: Some(json!({ "scope": "session", "phase": phase, "networkBlocked": blocked })),
    }
}

fn companion_failure(resolved: &Resolved, err: &ControlError) -> String {
    if err.code == companion_method::UNSUPPORTED {
        resolved.functions_unsupported(&err.message)
    } else {
        resolved.companion_error(&err.code, &err.message, err.data.as_ref())
    }
}

/// The test run that holds the app, from its start until its teardown is
/// through: the runtime's own answer covers neither end.
fn test_run(session: &dyn Session) -> std::result::Result<Option<String>, ControlError> {
    let active = session.host(test::ACTIVE, None)?;
    let run = &active["run"];
    Ok(run.is_object().then(|| run["run_id"].to_string()))
}

/// The host's status with what the companion adds: its hits on `function`
/// rules, and its own mocks. A companion that does not answer says so there.
fn status(session: &dyn Session) -> Answer {
    let run = test_run(session)?;
    let mut status = session.host(network::STATUS, None)?;
    status["testRun"] = json!(run.is_some());
    let caps = session.companion(companion_method::CAPABILITIES, None)?;
    // After a transition that did not finish, the companion's rules may be another scenario's.
    let mut silent = None;
    if scenario_support(&caps).is_ok() && status["transitionPending"] != true {
        match session.companion(companion_method::SCENARIO_STATUS, Some(json!({}))) {
            Ok(hits) => {
                if let Ok(hits) = serde_json::from_value::<companion::StatusResult>(hits) {
                    merge_function_hits(&mut status, &hits);
                }
            }
            Err(err) => {
                if status["scenario"].is_null() && session.companion_has_scenario() {
                    status["functionRulesLeft"] = json!("unknown");
                }
                silent = (err.code == companion_method::TIMEOUT).then_some(err);
            }
        }
    }
    let timed_out = silent.is_some();
    status["functions"] = match (&caps["companion"], mock_gap(&caps)) {
        (Value::Bool(true), None) => silent
            // It would keep the caller for as long again.
            .map_or_else(
                || session.companion(companion_method::MOCK_STATUS, Some(json!({}))),
                Err,
            )
            // It takes part, but what it answers from is not known now.
            .unwrap_or_else(|err| {
                json!({
                    "unavailable": err.message,
                    "unknown": true,
                    "timedOut": timed_out,
                })
            }),
        (Value::Bool(true), Some(reason)) => json!({ "unavailable": reason }),
        _ => Value::Null,
    };
    if test_run(session)? != run {
        // One side may be from before the run's start or end, the other from after.
        status["changing"] = json!(true);
    }
    Ok(status)
}

/// Put the dev owner's per-rule hits on the `function` rules, in order, or
/// say that the host has no scenario for them: a clear the companion did not
/// confirm.
fn merge_function_hits(status: &mut Value, companion: &companion::StatusResult) {
    let Some(dev) = companion
        .owners
        .iter()
        .find(|owner| owner.owner == DEV_OWNER)
    else {
        return;
    };
    let Some(rules) = status
        .pointer_mut("/scenario/rules")
        .and_then(Value::as_array_mut)
    else {
        if !dev.rules.is_empty() {
            status["functionRulesLeft"] = json!(true);
        }
        return;
    };
    for (rule, hits) in rules
        .iter_mut()
        .filter(|rule| rule["kind"] == "function")
        .zip(&dev.rules)
    {
        rule["hits"] = json!(hits.hits);
        if let Some(times) = rule["times"].as_u64() {
            let left = times.saturating_sub(hits.hits);
            rule["timesLeft"] = json!(left);
            rule["installed"] = json!(left > 0);
        }
    }
    status["scenario"]["companionActive"] = json!(dev.active);
}

/// Clear both halves while admission stays closed. The host side is always
/// cleared, reopening admission; a companion that did not confirm makes the
/// clear partial (an error naming its phases).
fn clear(session: &dyn Session) -> Answer {
    pause(session, "the clear", Some(json!({ "recover": true })))?;
    let companion = session
        .companion(companion_method::CAPABILITIES, None)
        .map_err(|err| undiscovered("scenario", err))
        .and_then(|caps| match scenario_support(&caps) {
            Ok(()) => session
                .companion(
                    companion_method::SCENARIO_CLEAR,
                    Some(json!({ "owner": DEV_OWNER })),
                )
                .map(|result| Some(result["cleared"] == true)),
            Err(_) => Ok(None),
        });
    let host = session.host(network::SCENARIO_CLEAR, None).map_err(|err| {
        transition_failed(
            "the clear",
            "httpClear",
            &err.message,
            Admission::after(&err),
        )
    })?;
    let companion_cleared = match companion {
        Ok(cleared) => cleared.unwrap_or(false),
        Err(err) => {
            let message = err.message.clone();
            return Err(ControlError {
                code: "partial_clear".into(),
                message: format!(
                    "the companion did not confirm that its function rules are gone ({message}); \
                     the HTTP rules were cleared and Logic network calls are admitted again"
                ),
                data: Some(json!({
                    "scope": "session",
                    "phases": {
                        "http": { "state": "applied", "result": host },
                        "functionClear": {
                            "state": if unconfirmed(&err) { "unknown" } else { "failed" },
                            "message": message,
                        },
                    },
                })),
            });
        }
    };
    Ok(json!({
        "scope": "session",
        "cleared": host["cleared"] == true || companion_cleared,
        "http": host["cleared"],
        "function": companion_cleared,
    }))
}

/// Why the session's companion does not switch mocks; `None` when it does.
fn mock_gap(caps: &Value) -> Option<&'static str> {
    if caps["capabilities"]
        .as_array()
        .is_some_and(|list| list.iter().any(|cap| cap == MOCK))
    {
        None
    } else if caps["companion"] == true {
        Some(companion_relay::MOCK_NOT_DECLARED)
    } else {
        Some(companion_relay::NO_MOCK_COMPANION)
    }
}

/// A Function switch the companion did not confirm.
#[derive(Debug, Clone, PartialEq)]
struct FunctionFailure {
    message: String,
    /// It may still have applied: no answer came, or one that does not say.
    unknown: bool,
}

/// Switch the companion's Functions: every one, or `names`.
fn switch_functions(
    session: &dyn Session,
    mode: MockMode,
    names: &[String],
) -> std::result::Result<mock_protocol::SetResult, FunctionFailure> {
    let params = mock_protocol::SetParams {
        owner: mock::DEV_OWNER.into(),
        mode: match mode {
            MockMode::All => mock_protocol::SetMode::All,
            MockMode::None => mock_protocol::SetMode::None,
        },
        targets: (!names.is_empty()).then(|| names.to_vec()),
    };
    let params = serde_json::to_value(params).unwrap_or_default();
    let result = session
        .companion(companion_method::MOCK_SET, Some(params))
        .map_err(|err| FunctionFailure {
            unknown: [companion_method::TIMEOUT, companion_method::INVALID_ANSWER]
                .contains(&err.code.as_str()),
            message: unknown_functions(&err)
                .map_or(err.message, |names| format!("unknown Function {names}")),
        })?;
    serde_json::from_value(result.clone()).map_err(|err| FunctionFailure {
        message: format!("the companion answered {result}: {err}"),
        unknown: true,
    })
}

/// The names an `invalid_targets` refusal lists.
fn unknown_functions(err: &ControlError) -> Option<String> {
    if err.code != mock_protocol::INVALID_TARGETS {
        return None;
    }
    let invalid: mock_protocol::InvalidTargets = serde_json::from_value(err.data.clone()?).ok()?;
    Some(invalid.unknown.join(", "))
}

/// Split targets into the host's (HTTP and native) and Function names; an invalid one
/// fails the whole command.
fn split_targets(
    targets: &[String],
) -> std::result::Result<(Vec<String>, Vec<String>), ControlError> {
    let mut http = Vec::new();
    let mut functions = Vec::new();
    for target in targets {
        match mock::parse_target(target).map_err(|err| error("invalid_target", err))? {
            mock::MockTarget::Http { .. } | mock::MockTarget::Native { .. } => {
                http.push(target.trim().to_string())
            }
            mock::MockTarget::Function { name } => functions.push(name),
        }
    }
    Ok((http, functions))
}

/// Answer with mocks or for real, everything or `targets`: the Function half through the companion,
/// then the HTTP half through the host. `Ok` means everything asked for
/// applied. Without a companion that switches mocks a whole selection (no
/// targets) is HTTP's alone, and the result says so; any other failure of the
/// Function half leaves HTTP as it was.
fn select(
    session: &dyn Session,
    mode: MockMode,
    targets: &[String],
    content_root: &Path,
) -> Answer {
    let (http, functions) = split_targets(targets)?;
    let whole = targets.is_empty();
    let switches_http = whole || !http.is_empty();
    // Refuse before either half changes.
    let gap = if whole || !functions.is_empty() {
        mock_gap(&session.companion(companion_method::CAPABILITIES, None)?)
    } else {
        None
    };
    if let (Some(reason), false) = (&gap, functions.is_empty()) {
        return Err(error(
            "nothing_switched",
            format!("nothing switched: {reason}"),
        ));
    }
    if switches_http && mode == MockMode::All {
        let status = session.host(network::MOCK_STATUS, None)?;
        // Functions alone are enough, unless there are handlers that did not load.
        if status["apps"].as_array().is_none_or(Vec::is_empty)
            && (has_handlers(content_root) || !(whole && gap.is_none() && has_functions(session)?))
        {
            let root = content_root.display();
            return Err(error(
                "no_mocks",
                if has_handlers(content_root) {
                    format!(
                        "the mocks in {root} are not loaded; `lingxia dev` prints why, and \
                         saving the fix loads them"
                    )
                } else {
                    format!("no mocks/index.ts in {root}; nothing can answer with mocks")
                },
            ));
        }
    }
    if !http.is_empty() && !functions.is_empty() {
        // Only the host compiles its targets: a bad one must not leave the Functions switched.
        session.host(
            network::MOCK_SET,
            Some(json!({
                "owner": mock::DEV_OWNER, "mode": mode, "targets": http, "dryRun": true,
            })),
        )?;
    }
    let mut out = json!({ "scope": "session" });
    if let Some(reason) = gap {
        out["functions"] = json!({ "applied": false, "reason": reason });
    } else if whole || !functions.is_empty() {
        match switch_functions(session, mode, &functions) {
            Ok(set) => {
                out["functions"] =
                    json!({ "applied": true, "mocked": set.mocked, "total": set.total });
            }
            Err(failure) => return Err(functions_failed(&failure)),
        }
    }
    if switches_http {
        match session.host(
            network::MOCK_SET,
            Some(json!({ "owner": mock::DEV_OWNER, "mode": mode, "targets": http })),
        ) {
            Ok(set) => out["http"] = set,
            Err(err) if out["functions"]["applied"] == true => {
                return Err(http_failed(&out["functions"], &err));
            }
            Err(err) => return Err(err),
        }
        // Both halves applied; a status that cannot be read takes nothing back.
        match session.host(network::MOCK_STATUS, None) {
            Ok(status) => out["status"] = status,
            Err(err) => out["statusError"] = json!(err.message),
        }
    }
    Ok(out)
}

fn has_handlers(content_root: &Path) -> bool {
    let dir = content_root.join(mock::MOCKS_DIR);
    mock::HANDLERS_FILES
        .iter()
        .any(|name| dir.join(name).is_file())
}

/// Whether the companion's project defines any Function.
fn has_functions(session: &dyn Session) -> std::result::Result<bool, ControlError> {
    let status = session
        .companion(companion_method::MOCK_STATUS, Some(json!({})))
        .map_err(|err| ControlError {
            message: format!(
                "nothing switched: cannot read the companion's mocks: {}",
                err.message
            ),
            ..err
        })?;
    Ok(status["total"].as_u64().unwrap_or(0) > 0)
}

fn functions_failed(failure: &FunctionFailure) -> ControlError {
    let (code, message, state) = if failure.unknown {
        (
            "function_state_unknown",
            format!(
                "whether the Functions switched is unknown: {}. HTTP was not switched",
                failure.message
            ),
            "unknown",
        )
    } else {
        (
            "nothing_switched",
            format!("nothing switched: {}", failure.message),
            "failed",
        )
    };
    ControlError {
        code: code.into(),
        message,
        data: Some(json!({
            "scope": "session",
            "phases": {
                "functions": { "state": state, "message": failure.message },
                "http": { "state": "unchanged" },
            },
        })),
    }
}

/// HTTP failed after the Functions switched.
fn http_failed(functions: &Value, err: &ControlError) -> ControlError {
    let unknown = unconfirmed(err);
    let message = &err.message;
    ControlError {
        code: "partial_select".into(),
        message: format!(
            "the Functions switched ({}/{} mocked); {}: {message}. Switch again, or reset to the \
             startup selection",
            functions["mocked"],
            functions["total"],
            if unknown {
                "whether HTTP did is unknown"
            } else {
                "HTTP did not"
            }
        ),
        data: Some(json!({
            "scope": "session",
            "phases": {
                "functions": { "state": "applied", "result": functions },
                "http": {
                    "state": if unknown { "unknown" } else { "failed" },
                    "message": message,
                },
            },
        })),
    }
}

/// The startup selection on both halves, no scenario, and fresh handler state.
fn reset(session: &dyn Session) -> Answer {
    // Capability discovery must succeed before modifying either side.
    let caps = session
        .companion(companion_method::CAPABILITIES, None)
        .map_err(|err| undiscovered("reset", err))?;
    let participates = mock_gap(&caps).is_none();
    let mut phases = serde_json::Map::new();
    let mut failed = false;
    let mut record = |name: &str, result: Answer| {
        let value = match result {
            Ok(value) => json!({ "state": "applied", "result": value }),
            Err(err) => {
                failed = true;
                let unknown = unconfirmed(&err)
                    || err.data.as_ref().is_some_and(|data| {
                        data.get("networkBlocked") == Some(&Value::Null)
                            || data["phases"]["functionClear"]["state"] == "unknown"
                    });
                let mut phase = json!({
                    "state": if unknown { "unknown" } else { "failed" },
                    "message": err.message,
                });
                if let Some(data) = err.data {
                    phase["data"] = data;
                }
                phase
            }
        };
        phases.insert(name.to_string(), value);
    };
    record(
        "http",
        session.host(
            network::MOCK_RESET,
            Some(json!({ "owner": mock::DEV_OWNER })),
        ),
    );
    record("scenario", clear(session));
    if participates {
        record(
            "functionSelection",
            session.companion(
                companion_method::MOCK_SET,
                Some(json!({ "owner": mock::DEV_OWNER, "mode": "default" })),
            ),
        );
        record(
            "functionState",
            session
                .companion(
                    companion_method::MOCK_RESET,
                    Some(json!({ "owner": mock::DEV_OWNER })),
                )
                .and_then(|value| {
                    if value["reset"] == true {
                        Ok(value)
                    } else {
                        Err(error(
                            "not_reset",
                            value["reason"]
                                .as_str()
                                .unwrap_or("handler state was not reset"),
                        ))
                    }
                }),
        );
    }
    if !participates {
        phases.insert("functions".into(), json!({ "state": "not_applicable" }));
    }
    if failed {
        let failures = failures(&phases);
        return Err(ControlError {
            code: "partial_reset".into(),
            message: format!("the reset did not complete ({failures}); it can be run again"),
            data: Some(json!({ "scope": "session", "phases": phases })),
        });
    }
    let mut out = json!({ "scope": "session", "phases": phases });
    match session.host(network::MOCK_STATUS, None) {
        Ok(status) => out["status"] = status,
        Err(err) => out["statusError"] = json!(err.message),
    }
    Ok(out)
}

/// `scenario: the companion exited; …` of the phases that did not apply.
fn failures(phases: &serde_json::Map<String, Value>) -> String {
    phases
        .iter()
        .filter_map(|(name, phase)| Some(format!("{name}: {}", phase["message"].as_str()?)))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Restart `appid` after a change that applied, noting it in `result`.
fn restart_app(
    session: &dyn Session,
    appid: &str,
    result: &mut Value,
) -> std::result::Result<(), ControlError> {
    let restarted = session
        .host(methods::lxapp::RESTART, Some(json!({ "appid": appid })))
        .map_err(|err| ControlError {
            code: "restart_failed".into(),
            message: format!(
                "the mock change applied, but the lxapp did not restart: {}",
                err.message
            ),
            data: Some(json!({ "applied": result })),
        })?;
    // The answer names the lxapp `current` stood for.
    result["restarted"] = json!(restarted["appid"].as_str().unwrap_or(appid));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A session that records what it was asked. The host validates with
    /// the shared format only; `companion` is `None` for no companion, or
    /// its capabilities.
    struct Fake {
        log: RefCell<Vec<String>>,
        companion: Option<Vec<&'static str>>,
        host_fails: bool,
        target_appid: Option<&'static str>,
        companion_error: Option<ControlError>,
        clear_error: Option<ControlError>,
        capabilities_error: Option<ControlError>,
        status: Value,
        mock_status: Value,
        mock_status_fails: bool,
        restart_fails: bool,
        test_run: bool,
        mock_set_answer: Value,
        /// Functions the companion's project defines.
        functions: u64,
        host_clear_error: Option<&'static str>,
        pause_error: Option<&'static str>,
        scenario_status_error: Option<ControlError>,
        companion_has_scenario: bool,
        /// What happens while the host's status is read.
        during_status: Option<Box<dyn Fn()>>,
    }

    impl Fake {
        fn new(companion: Option<Vec<&'static str>>) -> Self {
            Self {
                log: RefCell::new(Vec::new()),
                companion,
                host_fails: false,
                target_appid: Some("app"),
                companion_error: None,
                clear_error: None,
                capabilities_error: None,
                mock_status_fails: false,
                restart_fails: false,
                test_run: false,
                mock_set_answer: json!({ "mocked": 7, "total": 12 }),
                functions: 12,
                host_clear_error: None,
                pause_error: None,
                scenario_status_error: None,
                companion_has_scenario: false,
                during_status: None,
                status: json!({ "active": true, "scenario": { "rules": [] } }),
                mock_status: json!({ "apps": [{
                    "appid": "app", "handlers": 2,
                    "selection": "all — from mocks/config.json",
                    "keys": [], "unhandled": [], "errors": [],
                    "fresh": { "reason": "load", "at": "2026-09-26T12:00:00.000Z" }
                }] }),
            }
        }

        fn log(&self) -> Vec<String> {
            self.log.borrow().clone()
        }
    }

    impl Session for Fake {
        fn companion_has_scenario(&self) -> bool {
            self.companion_has_scenario
        }

        fn host(&self, method: &str, params: Option<Value>) -> Answer {
            let params = params.unwrap_or_default();
            if method == network::SCENARIO_USE {
                let dry = params["dryRun"] == true;
                self.log
                    .borrow_mut()
                    .push(format!("host use{}", if dry { " (dry run)" } else { "" }));
                format::parse_file(&params["scenario"])
                    .and_then(|file| file.resolve(params["variant"].as_str()))
                    .map_err(|err| error("invalid_params", format!("invalid scenario: {err}")))?;
                if !dry && self.host_fails {
                    return Err(error("refused", "host refused"));
                }
                return Ok(
                    json!({ "active": !dry, "target": self.target_appid.map(|appid| json!({ "appid": appid })) }),
                );
            }
            if method == network::SCENARIO_PAUSE {
                self.log.borrow_mut().push("host pause".into());
                if let Some(code) = self.pause_error {
                    return Err(error(code, format!("{code} happened")));
                }
                return Ok(json!({ "generation": 1 }));
            }
            if method == network::MOCK_SET {
                let dry = params["dryRun"] == true;
                self.log.borrow_mut().push(if dry {
                    format!("host checks {}", params["targets"])
                } else {
                    format!("host {method} {}", params["targets"])
                });
                if dry {
                    return if params["targets"].to_string().contains("{broken") {
                        Err(error("usage", "unclosed '{'"))
                    } else {
                        Ok(json!({ "valid": true }))
                    };
                }
                if self.host_fails {
                    return Err(error("refused", "host refused"));
                }
                return Ok(json!({ "mode": params["mode"], "entries": [] }));
            }
            if method == methods::lxapp::RESTART {
                self.log
                    .borrow_mut()
                    .push(format!("host {method} {}", params["appid"]));
                if self.restart_fails {
                    return Err(error("no_lxapp", "no lxapp is open"));
                }
                return Ok(json!({ "ok": true, "appid": "app" }));
            }
            if method == test::ACTIVE {
                return Ok(json!({ "run": self.test_run.then(|| json!({ "run_id": "r" })) }));
            }
            self.log.borrow_mut().push(format!("host {method}"));
            if method == network::SCENARIO_CLEAR
                && let Some(code) = self.host_clear_error
            {
                return Err(error(code, format!("{code} happened")));
            }
            if method == network::STATUS {
                if let Some(meanwhile) = &self.during_status {
                    meanwhile();
                }
                return Ok(self.status.clone());
            }
            if method == network::MOCK_STATUS {
                if self.mock_status_fails {
                    return Err(error("refused", "no status"));
                }
                return Ok(self.mock_status.clone());
            }
            Ok(json!({ "cleared": true }))
        }

        fn companion(&self, method: &str, params: Option<Value>) -> Answer {
            if method == companion_method::CAPABILITIES {
                if let Some(err) = &self.capabilities_error {
                    return Err(err.clone());
                }
                return Ok(json!({
                    "companion": self.companion.is_some(),
                    "capabilities": self.companion.clone().unwrap_or_default(),
                }));
            }
            let owner = params
                .as_ref()
                .map(|p| p["owner"].clone())
                .unwrap_or_default();
            if method == companion_method::MOCK_SET {
                let params = params.clone().unwrap_or_default();
                self.log.borrow_mut().push(format!(
                    "companion {method} {} {}",
                    params["mode"], params["targets"]
                ));
                if let Some(err) = &self.companion_error {
                    return Err(err.clone());
                }
                return Ok(self.mock_set_answer.clone());
            }
            self.log
                .borrow_mut()
                .push(format!("companion {method} {owner}"));
            if method == companion_method::SCENARIO_USE
                && let Some(err) = &self.companion_error
            {
                return Err(err.clone());
            }
            if method == companion_method::SCENARIO_CLEAR
                && let Some(err) = &self.clear_error
            {
                return Err(err.clone());
            }
            if method == companion_method::MOCK_STATUS {
                return Ok(json!({ "mocked": 0, "total": self.functions, "owners": [] }));
            }
            if method == companion_method::MOCK_RESET {
                return Ok(json!({ "reset": false, "reason": "handlers rebuild" }));
            }
            if method == companion_method::SCENARIO_STATUS {
                if let Some(err) = &self.scenario_status_error {
                    return Err(err.clone());
                }
                return Ok(
                    json!({ "owners": [{ "owner": "dev", "active": true, "rules": [{ "hits": 3 }] }] }),
                );
            }
            Ok(json!({ "installed": 1, "cleared": true }))
        }
    }

    fn scenario(text: &str, variant: Option<&str>) -> Scenario {
        Scenario {
            loaded: files::parse_text(Path::new("s.json"), text).unwrap(),
            source: "checkout".into(),
            file_id: None,
            variant: variant.map(str::to_string),
        }
    }

    const WIFI: &str = r#"{
        "name": "Wi-Fi",
        "rules": [{ "http": "GET **/wifi/clients", "json": [] }],
        "variants": {
            "a": { "rules": [{ "http": "GET **/wifi/main", "json": { "ssid": "A" } }] },
            "b": { "rules": [{ "http": "GET **/wifi/main", "json": { "ssid": "B" } }] }
        }
    }"#;

    const CHECKOUT: &str = r#"{
        "name": "Checkout",
        "rules": [
            { "http": "GET **/cart", "json": { "items": 1 } },
            { "function": "orders.submit", "fault": "unknown" }
        ]
    }"#;

    #[test]
    fn a_missing_apply_target_never_pauses_or_changes_the_companion() {
        let mut session = Fake::new(Some(vec![SCENARIO_FUNCTION]));
        session.target_appid = None;
        for selector in [None, Some("home"), Some("current")] {
            session.log.borrow_mut().clear();
            let error = install(&session, &scenario(CHECKOUT, None), selector).unwrap_err();
            assert!(error.message.contains("no home or current lxapp"));
            assert_eq!(session.log(), ["host use (dry run)"]);
        }
    }

    #[test]
    fn function_rules_need_a_companion_that_declared_them_and_nothing_installs_otherwise() {
        for (companion, reason) in [
            (None, "this dev session has no companion"),
            (
                Some(vec!["requests"]),
                "did not declare the `scenario.function` capability",
            ),
        ] {
            let session = Fake::new(companion);
            let err = install(&session, &scenario(CHECKOUT, None), None)
                .unwrap_err()
                .message;
            assert!(
                err.contains("1 function rule (rule 2 function orders.submit) cannot be installed"),
                "{err}"
            );
            assert!(err.contains(reason), "{err}");
            assert!(err.contains("Nothing was installed"), "{err}");
            // Only the dry run happened.
            assert_eq!(session.log(), ["host use (dry run)"]);
        }
    }

    #[test]
    fn a_failed_commit_keeps_network_admission_closed() {
        let session = Fake::new(Some(vec!["requests", SCENARIO_FUNCTION]));
        install(&session, &scenario(CHECKOUT, None), None).unwrap();
        assert_eq!(
            session.log(),
            [
                "host use (dry run)",
                "host pause",
                "companion session.companion.scenario.use \"dev\"",
                "host use"
            ]
        );

        let mut failing = Fake::new(Some(vec![SCENARIO_FUNCTION]));
        failing.host_fails = true;
        let err = install(&failing, &scenario(CHECKOUT, None), None).unwrap_err();
        assert!(
            err.message.contains("network calls stay blocked"),
            "{err:?}"
        );
        assert_eq!(
            failing.log(),
            [
                "host use (dry run)",
                "host pause",
                "companion session.companion.scenario.use \"dev\"",
                "host use"
            ]
        );

        // Companion validation errors name the rule in the file.
        let mut refusing = Fake::new(Some(vec![SCENARIO_FUNCTION]));
        refusing.companion_error = Some(ControlError {
            code: companion::INVALID_RULES.into(),
            message: "invalid".into(),
            data: Some(json!({ "errors": [{ "rule": 0, "message": "unknown Function" }] })),
        });
        let err = install(&refusing, &scenario(CHECKOUT, None), None)
            .unwrap_err()
            .message;
        assert!(
            err.contains("rule 2 (rules[1]) function orders.submit: unknown Function"),
            "{err}"
        );
        assert!(err.contains("the previous scenario stays active"), "{err}");
        assert!(!refusing.log().contains(&"host use".to_string()));
    }

    #[test]
    fn a_rejection_that_left_the_companion_unchanged_reopens_admission() {
        for (code, file, phase) in [
            (companion::INVALID_RULES, CHECKOUT, "scenario.use"),
            (companion_method::NOT_SENT, CHECKOUT, "scenario.use"),
            (companion_method::NOT_SENT, WIFI, "scenario.clear"),
        ] {
            let mut refusing = Fake::new(Some(vec![SCENARIO_FUNCTION]));
            let error = ControlError {
                code: code.into(),
                message: "refused".into(),
                data: None,
            };
            if file == WIFI {
                refusing.clear_error = Some(error);
            } else {
                refusing.companion_error = Some(error);
            }
            let variant = (file == WIFI).then_some("b");
            let err = install(&refusing, &scenario(file, variant), None).unwrap_err();
            let err = err.message;
            assert!(
                err.contains("the previous scenario stays active"),
                "{code}: {err}"
            );
            let log = refusing.log();
            assert!(
                log.contains(&format!("companion session.companion.{phase} \"dev\"")),
                "{log:?}"
            );
            assert_eq!(
                log.last().unwrap(),
                "host session.network.scenario.resume",
                "{code}"
            );
            assert!(!log.contains(&"host use".to_string()), "{code}");
        }

        // An outcome the companion may have applied keeps admission closed.
        let mut lost = Fake::new(Some(vec![SCENARIO_FUNCTION]));
        lost.companion_error = Some(ControlError {
            code: "connection_lost".into(),
            message: "gone".into(),
            data: None,
        });
        let err = install(&lost, &scenario(CHECKOUT, None), None).unwrap_err();
        assert!(err.message.contains("network calls stay blocked"));
        assert!(!lost.log().iter().any(|line| line.contains("resume")));
    }

    #[test]
    fn an_http_only_scenario_clears_the_previous_function_rules() {
        let session = Fake::new(Some(vec![SCENARIO_FUNCTION]));
        install(&session, &scenario(WIFI, Some("b")), None).unwrap();
        assert_eq!(
            session.log(),
            [
                "host use (dry run)",
                "host pause",
                "companion session.companion.scenario.clear \"dev\"",
                "host use"
            ]
        );
        // Without a companion there is nothing to clear.
        let plain = Fake::new(None);
        install(&plain, &scenario(WIFI, Some("b")), None).unwrap();
        assert_eq!(
            plain.log(),
            ["host use (dry run)", "host pause", "host use"]
        );
        // An unknown variant fails before anything is sent.
        let err = install(&plain, &scenario(WIFI, Some("c")), None)
            .unwrap_err()
            .message;
        assert!(err.contains("no variant 'c' (variants: a, b)"), "{err}");
    }

    #[test]
    fn status_adds_what_the_companion_knows() {
        let mut session = Fake::new(Some(vec![SCENARIO_FUNCTION]));
        session.status = json!({
            "active": true,
            "suspended": false,
            "scenario": {
                "label": "Checkout", "requests": 0,
                "rules": [
                    { "index": 1, "target": "GET **/cart", "kind": "http", "hits": 0, "installed": true },
                    { "index": 2, "target": "function orders.submit", "kind": "function", "times":3 }
                ]
            }
        });
        let status = status(&session).unwrap();
        assert_eq!(status["scenario"]["rules"][1]["hits"], 3);
        assert_eq!(status["scenario"]["rules"][1]["timesLeft"], 0);
        assert_eq!(status["scenario"]["rules"][1]["installed"], false);
        assert_eq!(status["scenario"]["rules"][0]["hits"], 0);
        assert!(status["functionRulesLeft"].is_null());
        assert_eq!(
            status["functions"]["unavailable"],
            "the companion does not switch mocks (no 'mock' capability)"
        );
        // The companion's own words, or nothing without one.
        let mut session = Fake::new(Some(vec![MOCK]));
        assert_eq!(super::status(&session).unwrap()["functions"]["total"], 12);
        session.companion = None;
        assert!(super::status(&session).unwrap()["functions"].is_null());
        // The host's scenario is gone, the companion's rules are not.
        let mut session = Fake::new(Some(vec![SCENARIO_FUNCTION]));
        session.status = json!({ "active": false, "scenario": null });
        let status = super::status(&session).unwrap();
        assert_eq!(status["functionRulesLeft"], true);
        assert!(status["scenario"].is_null());
        // It does not say: only a scenario it once took can be there still.
        for code in [companion_method::TIMEOUT, "internal"] {
            session.scenario_status_error = Some(call_error(code));
            for (took, left) in [(false, Value::Null), (true, json!("unknown"))] {
                session.companion_has_scenario = took;
                let status = super::status(&session).unwrap();
                assert_eq!(status["functionRulesLeft"], left, "{code} {took}");
            }
        }
        // Half a transition: whose rules those are is not known.
        session.scenario_status_error = None;
        session.status = json!({
            "transitionPending": true,
            "scenario": { "rules": [{ "kind": "function", "target": "function a" }] },
        });
        let status = super::status(&session).unwrap();
        assert!(status["scenario"]["rules"][0]["hits"].is_null());
    }

    #[test]
    fn a_status_a_change_passed_under_is_read_again() {
        let dir = tempfile::tempdir().unwrap();
        let state = dev_state(dir.path());
        for (changes, reads, changing) in [(1, 2, false), (9, 3, true)] {
            let mut session = Fake::new(None);
            let left = std::cell::Cell::new(changes);
            let changed = Arc::clone(&state);
            session.during_status = Some(Box::new(move || {
                if left.get() > 0 {
                    left.set(left.get() - 1);
                    drop(changed.try_mock_change().unwrap());
                }
            }));
            let status = state
                .mock_request(&session, method::STATUS, json!({}))
                .unwrap();
            assert_eq!(status["changing"], changing);
            assert_eq!(session.log().len(), reads);
        }
    }

    #[test]
    fn clear_asks_both_sides() {
        let session = Fake::new(Some(vec![SCENARIO_FUNCTION]));
        let result = clear(&session).unwrap();
        assert_eq!(result["cleared"], true);
        assert_eq!(
            session.log(),
            [
                "host pause",
                "companion session.companion.scenario.clear \"dev\"",
                "host session.network.scenario.clear"
            ]
        );
        let plain = Fake::new(None);
        clear(&plain).unwrap();
        assert_eq!(
            plain.log(),
            ["host pause", "host session.network.scenario.clear"]
        );
    }

    #[test]
    fn clear_reopens_the_host_even_when_the_companion_is_gone() {
        let mut dead = Fake::new(Some(vec![SCENARIO_FUNCTION]));
        dead.clear_error = Some(ControlError {
            code: "unavailable".into(),
            message: "the companion exited".into(),
            data: None,
        });
        let err = clear(&dead).unwrap_err();
        assert_eq!(err.code, "partial_clear");
        let phases = &err.data.as_ref().unwrap()["phases"];
        assert_eq!(phases["http"]["state"], "applied");
        assert_eq!(phases["functionClear"]["state"], "failed");
        assert_eq!(
            dead.log(),
            [
                "host pause",
                "companion session.companion.scenario.clear \"dev\"",
                "host session.network.scenario.clear"
            ]
        );
    }

    #[test]
    fn targets_split_into_host_and_function_names() {
        let (host, functions) = split_targets(&[
            "GET **/qoe/*".to_string(),
            "orders.submit".to_string(),
            "native notes.*".to_string(),
            "* **/x".to_string(),
        ])
        .unwrap();
        assert_eq!(host, ["GET **/qoe/*", "native notes.*", "* **/x"]);
        assert_eq!(functions, ["orders.submit"]);
        let err = split_targets(&["**/qoe/*".to_string()])
            .unwrap_err()
            .message;
        assert_eq!(
            err,
            "'**/qoe/*' is not a target: an HTTP target is 'METHOD url-glob' (use '*' for any \
             method), a native target is 'native notes.list', a Function target is a name like \
             orders.submit"
        );
    }

    const ROOT: &str = "/p/app";
    const SET_ALL_FUNCTIONS: &str = "companion session.companion.mock.set \"all\" null";
    const HTTP_SET: &str = "host session.network.mock.set []";
    const HTTP_STATUS: &str = "host session.network.mock.status";

    #[test]
    fn a_whole_selection_switches_functions_first_and_then_http() {
        let root = Path::new(ROOT);
        let session = Fake::new(Some(vec![MOCK]));
        let result = select(&session, MockMode::All, &[], root).unwrap();
        assert_eq!(
            session.log(),
            [HTTP_STATUS, SET_ALL_FUNCTIONS, HTTP_SET, HTTP_STATUS]
        );
        assert_eq!(
            result["functions"],
            json!({ "applied": true, "mocked": 7, "total": 12 })
        );
        assert_eq!(result["status"]["apps"][0]["handlers"], 2);

        // Without a companion, or one that does not switch mocks, HTTP is all there is.
        for (companion, reason) in [
            (None, "this dev session has no companion"),
            (
                Some(vec![SCENARIO_FUNCTION]),
                "the companion does not switch mocks (no 'mock' capability)",
            ),
        ] {
            let plain = Fake::new(companion);
            let result = select(&plain, MockMode::All, &[], root).unwrap();
            assert_eq!(plain.log(), [HTTP_STATUS, HTTP_SET, HTTP_STATUS]);
            assert_eq!(
                result["functions"],
                json!({ "applied": false, "reason": reason })
            );
        }

        // Both applied; only the status cannot be read.
        let mut blind = Fake::new(Some(vec![MOCK]));
        blind.mock_status_fails = true;
        let result = select(&blind, MockMode::None, &[], root).unwrap();
        assert_eq!(result["statusError"], "no status");
        assert_eq!(result["http"]["mode"], "none");
    }

    #[test]
    fn targets_switch_only_the_half_they_name() {
        let root = Path::new(ROOT);
        let mixed = Fake::new(Some(vec![MOCK]));
        let targets = ["GET **/qoe/*".to_string(), "orders.submit".to_string()];
        select(&mixed, MockMode::None, &targets, root).unwrap();
        assert_eq!(
            mixed.log(),
            [
                "host checks [\"GET **/qoe/*\"]",
                "companion session.companion.mock.set \"none\" [\"orders.submit\"]",
                "host session.network.mock.set [\"GET **/qoe/*\"]",
                HTTP_STATUS,
            ]
        );

        // A target the host refuses leaves the Functions as they were.
        let broken = Fake::new(Some(vec![MOCK]));
        let targets_with = |http: &str| [http.to_string(), "orders.submit".to_string()];
        let err = select(
            &broken,
            MockMode::None,
            &targets_with("GET **/{broken"),
            root,
        );
        assert_eq!(err.unwrap_err().code, "usage");
        assert_eq!(broken.log(), ["host checks [\"GET **/{broken\"]"]);

        let functions = Fake::new(Some(vec![MOCK]));
        let result = select(&functions, MockMode::All, &targets[1..], root).unwrap();
        assert_eq!(
            functions.log(),
            ["companion session.companion.mock.set \"all\" [\"orders.submit\"]"]
        );
        assert!(result.get("http").is_none());

        // HTTP targets never ask about the companion.
        let mut http = Fake::new(Some(vec![MOCK]));
        http.capabilities_error = Some(call_error("gone"));
        let result = select(&http, MockMode::None, &targets[..1], root).unwrap();
        assert!(result.get("functions").is_none());
    }

    fn call_error(code: &str) -> ControlError {
        ControlError {
            code: code.into(),
            message: format!("{code} happened"),
            data: None,
        }
    }

    #[test]
    fn a_failed_function_half_leaves_http_as_it_was() {
        let root = Path::new(ROOT);
        let targets = ["GET **/qoe/*".to_string(), "orders.submitt".to_string()];
        let no_http = |session: &Fake| {
            let log = session.log();
            assert!(
                !log.iter().any(|line| line.contains("network.mock.set")),
                "{log:?}"
            );
        };
        // Refused: the companion kept its selection.
        for (error, message) in [
            (
                ControlError {
                    data: Some(json!({ "unknown": ["orders.submitt"] })),
                    ..call_error(mock_protocol::INVALID_TARGETS)
                },
                "nothing switched: unknown Function orders.submitt",
            ),
            (
                call_error("build_failed"),
                "nothing switched: build_failed happened",
            ),
        ] {
            let mut session = Fake::new(Some(vec![MOCK]));
            session.companion_error = Some(error);
            for targets in [&targets[..], &[][..]] {
                let err = select(&session, MockMode::All, targets, root).unwrap_err();
                assert_eq!(
                    (err.code.as_str(), &*err.message),
                    ("nothing_switched", message)
                );
                no_http(&session);
            }
        }
        // Not answered, or not understood: it may have switched.
        for error in [Some(call_error(companion_method::TIMEOUT)), None] {
            let mut session = Fake::new(Some(vec![MOCK]));
            session.companion_error = error;
            session.mock_set_answer = json!({ "ok": true });
            let err = select(&session, MockMode::All, &[], root).unwrap_err();
            assert_eq!(err.code, "function_state_unknown");
            let phases = &err.data.unwrap()["phases"];
            assert_eq!(phases["functions"]["state"], "unknown");
            assert_eq!(phases["http"]["state"], "unchanged");
            no_http(&session);
        }
        // Nobody to switch the Function it names.
        let session = Fake::new(Some(vec![SCENARIO_FUNCTION]));
        let err = select(&session, MockMode::None, &targets, root).unwrap_err();
        assert_eq!(
            err.message,
            "nothing switched: the companion does not switch mocks (no 'mock' capability)"
        );
        assert!(session.log().is_empty(), "{:?}", session.log());
    }

    #[test]
    fn http_failing_after_the_functions_is_a_partial_switch() {
        let mut session = Fake::new(Some(vec![MOCK]));
        session.host_fails = true;
        let err = select(&session, MockMode::None, &[], Path::new(ROOT)).unwrap_err();
        assert_eq!(err.code, "partial_select");
        assert!(
            err.message
                .contains("the Functions switched (7/12 mocked); HTTP did not: host refused"),
            "{}",
            err.message
        );
        let phases = &err.data.unwrap()["phases"];
        assert_eq!(phases["functions"]["state"], "applied");
        assert_eq!(phases["http"]["state"], "failed");
        // It is not undone: the command can be run again.
        assert_eq!(
            session.log(),
            [
                "companion session.companion.mock.set \"none\" null",
                HTTP_SET
            ]
        );
    }

    #[test]
    fn http_without_an_answer_is_unknown_not_failed() {
        let functions = json!({ "applied": true, "mocked": 7, "total": 12 });
        for (code, expected) in [
            (companion_method::TIMEOUT, "unknown"),
            (RUNTIME_DISCONNECTED, "unknown"),
            (APP_IN_BACKGROUND, "unknown"),
            // Refused, or never sent.
            ("invalid_params", "failed"),
            (RUNTIME_UNAVAILABLE, "failed"),
        ] {
            let err = http_failed(&functions, &call_error(code));
            assert_eq!(
                err.data.unwrap()["phases"]["http"]["state"],
                expected,
                "{code}"
            );
        }
    }

    #[test]
    fn all_needs_something_that_can_answer() {
        let root = Path::new(ROOT);
        let bare = |companion, total| {
            let mut session = Fake::new(companion);
            session.mock_status =
                json!({ "apps": [], "baseline": null, "live": [{ "mode": "all" }] });
            session.functions = total;
            session
        };
        let http = ["GET **/qoe/*".to_string()];
        for (session, targets) in [
            (bare(None, 0), &[][..]),
            (bare(Some(vec![MOCK]), 0), &[][..]),
            (bare(Some(vec![MOCK]), 12), &http[..]),
        ] {
            let err = select(&session, MockMode::All, targets, root).unwrap_err();
            assert_eq!(
                err.message,
                "no mocks/index.ts in /p/app; nothing can answer with mocks"
            );
            assert!(!session.log().iter().any(|line| line.contains("mock.set")));
        }
        // `none` needs no mocks.
        select(&bare(None, 0), MockMode::None, &[], root).unwrap();

        // Functions alone are something.
        let functions = bare(Some(vec![MOCK]), 12);
        let result = select(&functions, MockMode::All, &[], root).unwrap();
        assert_eq!(result["functions"]["applied"], true);

        // But not when there are handlers the app does not have.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("mocks")).unwrap();
        std::fs::write(dir.path().join("mocks/index.ts"), "export default {").unwrap();
        let session = bare(Some(vec![MOCK]), 12);
        let err = select(&session, MockMode::All, &[], dir.path()).unwrap_err();
        assert!(err.message.contains("are not loaded"), "{}", err.message);
        assert!(!session.log().iter().any(|line| line.contains("mock.set")));
    }

    #[test]
    fn a_restart_names_its_app_and_its_failure_keeps_the_change() {
        let mut session = Fake::new(None);
        let mut result = json!({ "http": { "mode": "all" } });
        restart_app(&session, CURRENT_APP, &mut result).unwrap();
        assert_eq!(session.log(), ["host lxapp.restart \"current\""]);
        assert_eq!(result["restarted"], "app");

        session.restart_fails = true;
        let mut result = json!({ "http": { "mode": "all" } });
        let err = restart_app(&session, CURRENT_APP, &mut result).unwrap_err();
        assert_eq!(err.code, "restart_failed");
        assert!(
            err.message.starts_with("the mock change applied, but"),
            "{}",
            err.message
        );
        assert_eq!(err.data.unwrap()["applied"], result);
        assert!(result.get("restarted").is_none());
    }

    #[test]
    fn reset_reports_partial_failure_instead_of_claiming_success() {
        let session = Fake::new(Some(vec![MOCK, SCENARIO_FUNCTION]));
        let error = reset(&session).unwrap_err();
        assert_eq!(error.code, "partial_reset");
        let phases = &error.data.as_ref().unwrap()["phases"];
        assert_eq!(phases["http"]["state"], "applied");
        assert_eq!(phases["functionState"]["state"], "failed");
        assert_eq!(phases["functionState"]["message"], "handlers rebuild");
    }

    #[test]
    fn a_clear_says_whether_calls_stay_blocked() {
        for (code, blocked, says, state) in [
            ("refused", json!(true), "stay blocked until", "failed"),
            (
                companion_method::TIMEOUT,
                Value::Null,
                "whether the clear committed is unknown",
                "unknown",
            ),
            (
                RUNTIME_DISCONNECTED,
                json!(false),
                "the next connection starts without a scenario",
                "failed",
            ),
        ] {
            let mut session = Fake::new(Some(vec![SCENARIO_FUNCTION]));
            session.host_clear_error = Some(code);
            let err = clear(&session).unwrap_err();
            assert!(err.message.contains(says), "{}", err.message);
            assert_eq!(err.data.unwrap()["networkBlocked"], blocked, "{code}");
            // A reset keeps it.
            let phase = &reset(&session).unwrap_err().data.unwrap()["phases"]["scenario"];
            assert_eq!(phase["state"], state, "{code}");
            assert_eq!(phase["data"]["networkBlocked"], blocked, "{code}");
        }
        // The pause itself may have applied, or did not.
        let mut session = Fake::new(None);
        session.pause_error = Some(companion_method::TIMEOUT);
        for err in [
            clear(&session).unwrap_err(),
            install(&session, &scenario(WIFI, Some("b")), None).unwrap_err(),
        ] {
            let data = err.data.unwrap();
            assert_eq!(data["phase"], "pause");
            assert!(data["networkBlocked"].is_null());
        }
        session.pause_error = Some("refused");
        assert_eq!(clear(&session).unwrap_err().code, "refused");
    }

    fn dev_state(root: &Path) -> Arc<DevServerState> {
        Arc::new(DevServerState::new(
            root.to_path_buf(),
            crate::commands::dev::session_output::SessionOutput::at(root.join("unused-session")),
            Arc::new(AtomicBool::new(false)),
            None,
            false,
        ))
    }

    fn code(result: Answer) -> String {
        result.unwrap_err().code
    }

    #[test]
    fn a_change_is_refused_during_a_test_run_and_while_another_runs() {
        let dir = tempfile::tempdir().unwrap();
        let state = dev_state(dir.path());
        let mut session = Fake::new(None);
        let all = json!({ "mode": "all" });

        let held = state.try_mock_change().unwrap();
        for name in [
            method::SELECT,
            method::USE,
            method::CLEAR,
            method::RESET,
            method::RELOAD,
            method::OPEN_ENTRY,
        ] {
            assert_eq!(
                code(state.mock_request(&session, name, all.clone())),
                method::BUSY
            );
        }
        assert!(session.log().is_empty(), "{:?}", session.log());
        // Reading is not a change.
        let status = state
            .mock_request(&session, method::STATUS, json!({}))
            .unwrap();
        assert_eq!(status["changing"], true);
        drop(held);

        session.test_run = true;
        assert_eq!(
            code(state.mock_request(&session, method::SELECT, all.clone())),
            method::TEST_RUN_ACTIVE
        );
        session.test_run = false;
        let result = state.mock_request(&session, method::SELECT, all).unwrap();
        assert_eq!(result["http"]["mode"], "all");
        let status = state
            .mock_request(&session, method::STATUS, json!({}))
            .unwrap();
        assert_eq!(status["changing"], false);
    }

    #[test]
    fn a_disconnect_owes_its_cleanup_before_the_next_change() {
        let dir = tempfile::tempdir().unwrap();
        let state = dev_state(dir.path());
        let (tx, _rx) = mpsc::channel();
        let (id, _) = state.claim_runtime_sender(tx.clone());
        let change = state.try_mock_change().unwrap();
        // Owed as soon as the connection is out, so the next one cannot be changed first.
        state.clear_runtime_sender(id).unwrap();
        drop(change);
        assert!(state.try_mock_change().is_none());
        assert!(!state.await_mock_cleanup(Duration::ZERO));
        DevServerState::drop_dev_mocks(&state);
        assert!(state.await_mock_cleanup(Duration::from_secs(20)));
        assert!(state.hold_mock_changes().is_some());
        // One connection taking the other's place owes the same.
        state.claim_runtime_sender(tx.clone());
        assert!(state.try_mock_change().is_some());
        state.claim_runtime_sender(tx);
        assert!(state.try_mock_change().is_none());
    }

    #[test]
    fn a_change_waits_for_an_app_that_gets_its_mocks() {
        let dir = tempfile::tempdir().unwrap();
        let state = dev_state(dir.path());
        let session = Fake::new(None);
        let startup = state.begin_mock_startup();
        let status = state
            .mock_request(&session, method::STATUS, json!({}))
            .unwrap();
        assert_eq!(status["changing"], true);
        assert!(state.try_mock_change().is_none());
        let started = Instant::now();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(200));
            drop(startup);
        });
        state
            .mock_request(&session, method::CLEAR, json!({}))
            .unwrap();
        assert!(started.elapsed() >= Duration::from_millis(200));
    }

    #[test]
    fn opening_a_shortcut_requires_an_active_scenario_and_an_explicit_page() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join(files::SCENARIO_DIR);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("wifi.json"), r#"{"entries":[{"label":"Map","page":"map"}],"rules":[{"http":"GET **/a","status":200}]}"#).unwrap();
        let state = dev_state(dir.path());
        let mut session = Fake::new(None);
        let params = json!({"installedMs":1,"page":"map","restart":true});
        assert!(
            state
                .mock_request(&session, method::OPEN_ENTRY, params.clone())
                .is_err()
        );
        session.status = json!({"scenario":{"source":"wifi","appid":"app","installedMs":1,"preview":{"entries":[{"page":"map"}]}}});
        assert!(
            state
                .mock_request(
                    &session,
                    method::OPEN_ENTRY,
                    json!({"installedMs":1,"page":"other"})
                )
                .is_err()
        );
        assert!(
            state
                .mock_request(
                    &session,
                    method::USE,
                    json!({"installedMs":1,"name":"wifi","resetState":true})
                )
                .is_err()
        );
        assert!(
            state
                .mock_request(
                    &session,
                    method::OPEN_ENTRY,
                    json!({"installedMs":2,"page":"map"})
                )
                .is_err()
        );
        assert!(
            state
                .mock_request(&session, method::CLEAR, json!({"installedMs":2}))
                .is_err()
        );
        session.status["transitionPending"] = json!(true);
        assert!(
            state
                .mock_request(&session, method::OPEN_ENTRY, params.clone())
                .is_err()
        );
        session.status["transitionPending"] = json!(false);
        state
            .mock_request(&session, method::OPEN_ENTRY, params)
            .unwrap();
        assert_eq!(
            session.log().last().unwrap(),
            &format!("host {}", methods::lxapp_nav::TO)
        );
        state
            .mock_request(&session, method::RELOAD, json!({}))
            .unwrap();
        assert_eq!(
            session.log().last().unwrap(),
            &format!("host lxapp.restart \"{CURRENT_APP}\"")
        );
    }

    #[test]
    fn apply_cannot_replace_a_sibling_apps_same_named_file() {
        let dir = tempfile::tempdir().unwrap();
        let roots = files::roots(vec![dir.path().to_owned(), dir.path().join("other")]);
        for root in &roots {
            std::fs::create_dir_all(root).unwrap();
            std::fs::write(root.join("wifi.json"), WIFI).unwrap();
        }
        let state = dev_state(dir.path());
        let mut session = Fake::new(None);
        let client = Scenario::from_params(
            &json!({
                "scenario": serde_json::from_str::<Value>(WIFI).unwrap(),
                "source":"wifi", "sourcePath":roots[1].join("wifi.json").canonicalize().unwrap()
            }),
            &roots,
        )
        .unwrap();
        let id = host_args(&client, Some("other"), false)["fileId"].clone();
        assert!(id.is_string());
        assert_ne!(id, scenarios(&roots)["scenarios"][0]["fileId"]);
        session.status =
            json!({"scenario":{"source":"wifi","fileId":id,"appid":"other","installedMs":1}});
        let err = state
            .mock_request(
                &session,
                method::USE,
                json!({"installedMs":1,"name":"wifi"}),
            )
            .unwrap_err();
        assert_eq!(err.code, "invalid_scenario");
    }

    #[test]
    fn a_scenario_is_used_by_name_or_as_the_client_read_it() {
        let dir = tempfile::tempdir().unwrap();
        let scenarios = dir.path().join(files::SCENARIO_DIR);
        std::fs::create_dir_all(&scenarios).unwrap();
        std::fs::write(scenarios.join("wifi.json"), WIFI).unwrap();
        std::fs::write(scenarios.join("broken.json"), "{").unwrap();
        let state = dev_state(dir.path());
        let session = Fake::new(None);

        let listed = state
            .mock_request(&session, method::SCENARIOS, json!({}))
            .unwrap();
        assert_eq!(listed["scenarios"][0]["name"], "broken");
        assert!(listed["scenarios"][0]["error"].is_string());
        assert_eq!(
            listed["scenarios"][1]["use"],
            json!(["wifi", "wifi:a", "wifi:b"])
        );
        assert!(session.log().is_empty(), "{:?}", session.log());

        for params in [
            json!({ "name": "wifi:b", "restart": true }),
            json!({
                "scenario": serde_json::from_str::<Value>(WIFI).unwrap(),
                "source": "elsewhere/wifi.json", "variant": "b", "restart": true,
            }),
        ] {
            session.log.borrow_mut().clear();
            let used = state.mock_request(&session, method::USE, params).unwrap();
            assert_eq!(used["status"]["target"]["appid"], "app");
            // The lxapp it answers for, not the one in front.
            assert_eq!(session.log().last().unwrap(), "host lxapp.restart \"app\"");
        }
        for params in [
            json!({ "name": "../wifi" }),
            json!({ "name": "broken" }),
            json!({ "name": "wifi:c" }),
            json!({ "scenario": { "http": {} }, "source": "s.json" }),
        ] {
            assert_eq!(
                code(state.mock_request(&session, method::USE, params)),
                "invalid_scenario"
            );
        }
    }

    #[test]
    fn a_change_stays_with_the_connection_it_began_on() {
        let dir = tempfile::tempdir().unwrap();
        let state = dev_state(dir.path());
        let (old, old_rx) = mpsc::channel();
        state.claim_runtime_sender(old);
        let live = Live {
            state: &state,
            runtime: OnceCell::from(state.runtime_entry()),
        };
        let (new, new_rx) = mpsc::channel();
        state.claim_runtime_sender(new);
        assert_eq!(code(live.host(network::STATUS, None)), RUNTIME_UNAVAILABLE);
        assert_eq!(
            code(live.companion(companion_method::MOCK_SET, None)),
            RUNTIME_UNAVAILABLE
        );
        assert!(old_rx.try_recv().is_err() && new_rx.try_recv().is_err());
    }
}
