//! Mocks, network scenarios and recordings driven by a dev session
//! (`lxdev mock …`, `lxdev network capture …`) while no test runs, and the
//! recording and call log a host automation run reads through its host
//! object.
//!
//! A dev scenario is impossible to miss: installing it, and every request it
//! answers, logs a warning to the session log, and it stands aside while a
//! host automation run is active so it never steers a test.

use super::capture::{self, REPORT_CALLS};
use super::mocks::Fresh;
use super::observer;
use super::registry::{
    self, DEV_SESSION_OWNER, DevClearReason, InstalledScenario, Registry, RouteAction, RuleSlot,
    now_ms,
};
use super::scenario;
use lingxia_control_protocol::mock::{MockEntry, MockMode, MockOwner, SourceLines};
use lingxia_log::{LogBuilder, LogLevel, LogTag};
use serde_json::{Value, json};
use std::collections::VecDeque;

/// Calls `status` lists.
const STATUS_CALLS: usize = 20;

pub(crate) fn warn(appid: &str, message: String) {
    log(appid, LogLevel::Warn, message);
}

/// What the developer just did, which needs no attention.
fn note(appid: &str, message: String) {
    log(appid, LogLevel::Info, message);
}

fn log(appid: &str, level: LogLevel, message: String) {
    LogBuilder::new(LogTag::Native, message)
        .with_appid(appid.to_string())
        .with_level(level);
}

/// `'name:variant' (file)` for log lines.
pub(crate) fn label(dev: &InstalledScenario) -> String {
    let name = dev.label();
    match &dev.source {
        Some(source) if dev.name.is_some() => format!("'{name}' ({source})"),
        _ => format!("'{name}'"),
    }
}

pub(crate) fn describe(action: &RouteAction) -> String {
    match action {
        RouteAction::Fulfill(fulfill) => format!("fulfill {}", fulfill.status),
        RouteAction::Sse(_) => "an sse stream".into(),
        RouteAction::Abort(kind) => format!("abort ({})", kind.as_str()),
        RouteAction::Continue => "continue".into(),
        RouteAction::Patch(_) => "continue + patchJson".into(),
        RouteAction::Hang { .. } => "hang".into(),
    }
}

/// An installed scenario before the table assigns its id and owner.
pub(crate) fn installed(parsed: &scenario::Scenario, source: Option<&str>) -> InstalledScenario {
    InstalledScenario {
        preview: parsed.resolved.preview.clone(),
        id: 0,
        owner: String::new(),
        appid: String::new(),
        name: parsed.resolved.name.clone(),
        variant: parsed.resolved.variant.clone(),
        source: source.map(str::to_string),
        file_id: None,
        rules: parsed
            .resolved
            .rules
            .iter()
            .enumerate()
            .map(|(i, rule)| RuleSlot {
                times: rule.value["times"].as_u64(),
                // Only an unconditional, unlimited predecessor proves a rule unreachable.
                shadowed_by: parsed.resolved.rules[..i]
                    .iter()
                    .find(|prior| {
                        prior.target == rule.target
                            && prior.value["match"].is_null()
                            && prior.value["times"].is_null()
                    })
                    .map(|prior| prior.index),
                index: rule.index,
                target: rule.target.label(),
                kind: rule.target.kind(),
                route_id: None,
                hits: 0,
            })
            .collect(),
        installed_ms: now_ms(),
        attempt: None,
        calls: VecDeque::new(),
        calls_total: 0,
        companion: false,
        native: parsed.native.clone(),
    }
}

/// Install the `http` rules of `scenario` (a whole scenario file, `variant`
/// applied) for `appid` until [`clear_scenario`] or the session ends,
/// replacing a scenario installed earlier. `function` rules are listed in
/// the status but served by the dev session's companion. With `dry_run`
/// the file is only validated. Returns [`status`].
pub fn use_scenario(
    appid: &str,
    scenario: &Value,
    variant: Option<&str>,
    source: Option<&str>,
    dry_run: bool,
) -> Result<Value, String> {
    use_scenario_generation(appid, scenario, variant, source, None, dry_run, None)
}

pub fn use_scenario_generation(
    appid: &str,
    scenario: &Value,
    variant: Option<&str>,
    source: Option<&str>,
    file_id: Option<&str>,
    dry_run: bool,
    generation: Option<u64>,
) -> Result<Value, String> {
    let parsed = scenario::parse_scenario(scenario, variant)?;
    if dry_run {
        return Ok(json!({
            "valid": true,
            "rules": parsed.resolved.rules.len(),
            "http": parsed.http.len(),
        }));
    }
    let mut slot = installed(&parsed, source);
    slot.file_id = file_id.map(str::to_owned);
    let http = parsed.http.len();
    let native = parsed.native.len();
    let functions = parsed.resolved.function_rules().count();
    let (dev, replaced) = registry::with_registry(|routes| {
        if let Some(generation) = generation {
            if routes.dev_scenario_generation != generation
                || !routes.scenario_pending.contains(DEV_SESSION_OWNER)
            {
                return Err("scenario transaction expired or was cleared".to_string());
            }
        } else if routes.scenario_pending.contains(DEV_SESSION_OWNER) {
            return Err("scenario transaction requires its generation".to_string());
        }
        let replaced = routes.end_dev_scenario(DevClearReason::Replaced, now_ms());
        let dev = routes.install_scenario(DEV_SESSION_OWNER, appid, slot, parsed.http, || true)?;
        routes.dev = Some(dev.clone());
        Ok::<_, String>((dev, replaced))
    })?;
    if let Some(previous) = &replaced {
        warn(
            &previous.appid,
            format!(
                "dev scenario {} replaced by {}",
                label(previous),
                label(&dev)
            ),
        );
    }
    let companion = if functions > 0 {
        format!(
            " ({functions} function rule{} answered by the companion)",
            plural(functions)
        )
    } else {
        String::new()
    };
    warn(
        appid,
        format!(
            "dev scenario {} is ACTIVE: {http} http rule{} answer this app's Logic fetch, \
             {native} native rule{} its native calls{companion}, until `lxdev mock clear` or the \
             dev session ends",
            label(&dev),
            plural(http),
            plural(native)
        ),
    );
    Ok(status())
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// Close admission while the CLI coordinates the HTTP and companion halves.
pub fn pause_scenario(recover: bool) -> Result<u64, String> {
    registry::with_registry(|routes| {
        if !routes.scenario_pending.insert(DEV_SESSION_OWNER.into()) && !recover {
            return Err(
                "a scenario transition is pending; run lxdev mock clear before retrying".into(),
            );
        }
        routes.dev_scenario_generation += 1;
        Ok(routes.dev_scenario_generation)
    })
}

/// Abandon the paused transition `generation`: the active scenario stays and
/// Logic network calls are admitted again. A stale generation changes nothing.
pub fn resume_scenario(generation: u64) -> Result<(), String> {
    registry::with_registry(|routes| {
        if routes.dev_scenario_generation != generation
            || !routes.scenario_pending.remove(DEV_SESSION_OWNER)
        {
            return Err("scenario transaction expired or was cleared".to_string());
        }
        Ok(())
    })
}

/// Remove the dev scenario (`lxdev mock clear`). Returns whether one was
/// installed.
pub fn clear_scenario() -> bool {
    end_scenario(DevClearReason::Cleared)
}

fn end_scenario(reason: DevClearReason) -> bool {
    let cleared = registry::with_registry(|routes| routes.end_dev_scenario(reason, now_ms()));
    if let Some(dev) = &cleared {
        let why = match reason {
            DevClearReason::Cleared => "cleared",
            DevClearReason::Replaced => "replaced",
            DevClearReason::SessionEnded => "cleared: the dev session disconnected",
        };
        note(&dev.appid, format!("dev scenario {} {why}", label(dev)));
    }
    cleared.is_some()
}

/// The active dev scenario, mocks and recording, for `lxdev mock` and
/// `lxdev network status`.
pub fn status() -> Value {
    registry::with_registry(|routes| status_of(routes))
}

/// Per-rule status of an installed scenario.
pub(crate) fn rules_json(scenario: &InstalledScenario, routes: &Registry) -> Vec<Value> {
    scenario
        .rules
        .iter()
        .map(|rule| {
            let mut entry = json!({
                "index": rule.index,
                "target": rule.target,
                "kind": rule.kind,
            });
            if rule.kind == "function"
                && let Some(times) = rule.times
            {
                entry["times"] = json!(times);
            }
            if let Some(index) = rule.shadowed_by {
                entry["shadowedBy"] = json!(index);
            }
            if let Some(id) = rule.route_id {
                let remaining = routes.remaining(&scenario.owner, id);
                entry["hits"] = json!(rule.hits);
                entry["installed"] = json!(remaining.is_some());
                entry["timesLeft"] = json!(remaining.flatten());
            } else if rule.kind == "native" {
                let served = scenario
                    .native
                    .iter()
                    .find(|native| native.index == rule.index);
                entry["hits"] = json!(rule.hits);
                entry["installed"] = json!(served.is_some());
                entry["timesLeft"] = json!(served.and_then(|native| native.times));
            }
            entry
        })
        .collect()
}

/// A scenario's calls for a report: URL credentials redacted, no bodies.
pub(crate) fn scenario_calls_json(scenario: &InstalledScenario, limit: usize) -> Vec<Value> {
    let skip = scenario.calls.len().saturating_sub(limit);
    scenario
        .calls
        .iter()
        .skip(skip)
        .map(|call| {
            let mut entry = json!({
                "time": scenario::iso_utc(call.time_ms as i64),
                "kind": call.kind,
                "method": call.method,
                "url": capture::redact_url(&call.url, capture::REDACTED),
                "rule": call.rule,
                "action": call.action,
                "status": call.status,
            });
            if let Some(by) = &call.answered_by {
                entry["answeredBy"] = json!(by);
            }
            if let Some(no_match) = &call.no_match {
                entry["noMatch"] = json!(no_match);
            }
            entry
        })
        .collect()
}

pub(crate) fn status_of(routes: &Registry) -> Value {
    let scenario = routes.dev.as_ref().map(|dev| {
        json!({
            "name": dev.name,
            "variant": dev.variant,
            "label": dev.label(),
            "source": dev.source,
            "fileId": dev.file_id,
            "appid": dev.appid,
            "installedAt": scenario::iso_utc(dev.installed_ms as i64),
            "installedMs": dev.installed_ms,
            "preview": dev.preview,
            "rules": rules_json(dev, routes),
            "requests": dev.calls_total,
            "lastRequests": scenario_calls_json(dev, 10),
        })
    });
    let last_cleared = routes.dev_cleared.as_ref().map(|cleared| {
        json!({
            "name": cleared.scenario.name,
            "variant": cleared.scenario.variant,
            "label": cleared.scenario.label(),
            "source": cleared.scenario.source,
            "appid": cleared.scenario.appid,
            "reason": cleared.reason.as_str(),
            "clearedAt": scenario::iso_utc(cleared.cleared_ms as i64),
        })
    });
    let recording = observer::recording_status(routes.runs_active());
    let (observer, observed) = observer::status(STATUS_CALLS);
    json!({
        "scope": "session",
        "active": scenario.is_some(),
        "transitionPending": routes.scenario_pending.contains(DEV_SESSION_OWNER),
        // Dev routes stand aside while a test run is active, and answer
        // again when it ends.
        "suspended": scenario.is_some() && routes.runs_active(),
        "testRun": routes.runs_active(),
        "scenario": scenario,
        "lastCleared": last_cleared,
        "recording": recording,
        "mock": routes.mocks.status(),
        "calls": routes.calls.recent(0, STATUS_CALLS, &[]),
        // What reached the network, whoever sent it.
        "observer": observer,
        "observed": observed,
    })
}

fn start_recording(owner: &str, appid: Option<&str>, matcher: Option<&str>) -> Result<(), String> {
    let matcher = matcher
        .filter(|glob| !glob.trim().is_empty())
        .map(scenario::parse_url_string)
        .transpose()?;
    observer::start_recording(owner, appid.map(str::to_string), matcher)
}

/// Start capturing the real traffic of `appid` (every owner's, host
/// subsystems' included, when `None`), optionally only URLs matching a glob
/// or `/regex/`.
pub fn record_start(appid: Option<&str>, matcher: Option<&str>) -> Result<(), String> {
    start_recording(DEV_SESSION_OWNER, appid, matcher)?;
    warn(
        appid.unwrap_or("*"),
        "dev network capture started: real network traffic is being captured".into(),
    );
    Ok(())
}

/// Stop the dev capture: `{ dropped, requests }`, `requests` every captured
/// request in its report form and `dropped` those past the capture limit.
pub fn record_stop() -> Result<Value, String> {
    let stopped = observer::stop_recording(DEV_SESSION_OWNER)
        .ok_or_else(|| "no dev-session network capture is running".to_string())?;
    Ok(json!({
        "dropped": stopped.dropped,
        "requests": stopped.requests,
    }))
}

/// Start or renew the live feed `lxdev network devtools` shows.
pub fn watch(backlog: bool) -> Value {
    observer::watch(backlog)
}

/// Live events for the dev session bridge to stream.
pub fn drain_live() -> Vec<Value> {
    observer::drain_live()
}

/// A finished request the live feed showed, bodies included.
pub fn live_body(id: u64) -> Option<Value> {
    observer::live_body(id)
}

/// End the live feed. Returns whether one ran.
pub fn unwatch() -> bool {
    observer::unwatch()
}

/// The dev session that owned the scenario went away: its scenario,
/// recording and mocks go with it (the next session loads its own).
pub fn session_ended() {
    let had_scenario = end_scenario(DevClearReason::SessionEnded);
    let had_recording = observer::drop_recording(DEV_SESSION_OWNER);
    observer::unwatch();
    let had_mocks = registry::with_registry(|routes| {
        let had = !routes.mocks.sets.is_empty();
        routes.mocks.clear();
        routes.release_mock_holds(None);
        had
    });
    // Logic does not wait for a connection that is gone, and what it missed is still owed.
    mock_wait().ready = false;
    MOCK_BOOTSTRAP.send_replace(false);
    if had_scenario || had_recording || had_mocks {
        log::warn!("dev session ended: its network scenario, recording and mocks were removed");
    }
}

// The gate belongs to the live dev connection, not to the presence of any
// app's handlers. Offline launches and apps without mocks are immediately ready.
static MOCK_BOOTSTRAP: std::sync::LazyLock<tokio::sync::watch::Sender<bool>> =
    std::sync::LazyLock::new(|| {
        // Home Logic can start before HostAddon::start_services dials the bridge.
        // An unpaired mobile dev-pairing build must not wait for mocks at all.
        let initial = match lingxia_host_config::app_config() {
            Some(cfg) if cfg.dev_pairing.is_some() && cfg.dev_ws_url.is_none() => {
                matches!(
                    lingxia_host_config::dev_pairing_status(),
                    lingxia_host_config::DevPairingStatus::Connected
                        | lingxia_host_config::DevPairingStatus::Disconnected
                ) || cfg
                    .dev_pairing
                    .as_ref()
                    .is_some_and(|p| p.has_prepaired_bootstrap())
            }
            _ => lxapp::is_dev_session(),
        };
        tokio::sync::watch::channel(initial).0
    });

/// What Logic and the dev server know of each other's start.
struct MockWait {
    /// This process has looked for a dev server.
    sought: bool,
    /// The dev server has answered this process at least once.
    reached: bool,
    /// The connection has brought its mocks; one that is gone has not.
    ready: bool,
    /// Logic started without the mocks, or not at all because they took too
    /// long: the next readiness reloads it.
    reload: bool,
    /// The session's last `--mock`.
    baseline: Option<MockMode>,
}

static MOCK_WAIT: std::sync::Mutex<MockWait> = std::sync::Mutex::new(MockWait {
    sought: false,
    reached: false,
    ready: false,
    reload: false,
    baseline: None,
});

fn mock_wait() -> std::sync::MutexGuard<'static, MockWait> {
    MOCK_WAIT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn session_starting() {
    {
        let mut wait = mock_wait();
        wait.sought = true;
        wait.ready = false;
    }
    MOCK_BOOTSTRAP.send_replace(true);
}

/// Once after Logic started without the mocks or gave up, when a connected server's are ready:
/// the caller reloads Logic so it runs under them.
pub fn take_reload_when_ready() -> bool {
    let mut wait = mock_wait();
    wait.ready && std::mem::take(&mut wait.reload)
}

/// Whether Logic still waits for that reload.
pub fn reload_owed() -> bool {
    mock_wait().reload
}

/// The dev websocket connected; mocks follow from the server. Logic that is
/// running meets the last session's `--mock` until then, not the real services.
pub fn server_connected() {
    let baseline = {
        let mut wait = mock_wait();
        wait.reached = true;
        wait.baseline
    };
    if baseline.is_some() {
        mock_baseline(baseline);
    }
    session_starting();
}

pub fn mocks_ready() {
    mock_wait().ready = true;
    MOCK_BOOTSTRAP.send_replace(false);
}

/// The baseline is session-wide even when no app supplied a handlers file.
pub fn mock_baseline(mode: Option<MockMode>) {
    mock_wait().baseline = mode;
    registry::with_registry(|routes| match mode {
        Some(mode) => routes
            .mocks
            .selection
            .replace(MockOwner::Baseline, vec![MockEntry::Whole(mode)]),
        None => {
            routes.mocks.selection.drop_owner(&MockOwner::Baseline);
        }
    });
}

/// The dev server is still loading mocks: re-arm waiting Logic's deadline.
fn mock_bootstrap_progress() {
    MOCK_BOOTSTRAP.send_if_modified(|pending| *pending);
}

/// Longest silence from the dev server while mocks are pending. It bounds a
/// stalled server, not the number of apps it loads.
const MOCK_BOOTSTRAP_IDLE: std::time::Duration = std::time::Duration::from_secs(30);
/// How long a server that has not answered this process holds Logic: the paired
/// mobile prefetch's window, enough for a reachable LAN's handshake. The first later
/// connection reloads Logic under its mocks, so waiting longer only shows a blank page.
const MOCK_BOOTSTRAP_UNREACHED: std::time::Duration = std::time::Duration::from_secs(3);

pub(crate) async fn wait_for_mocks() -> Result<(), String> {
    let pending = *MOCK_BOOTSTRAP.borrow();
    let waited = wait_for_bootstrap(
        MOCK_BOOTSTRAP.subscribe(),
        MOCK_BOOTSTRAP_IDLE,
        MOCK_BOOTSTRAP_UNREACHED,
        || mock_wait().reached,
    )
    .await;
    // An attempt may have failed, and a connection ended, before Logic came to wait.
    let mut wait = mock_wait();
    if wait.ready {
        // They came as the wait ran out.
        return Ok(());
    }
    wait.reload |= pending || wait.sought;
    drop(wait);
    waited
}

/// A server that has not answered (unreachable, or iOS still asking for local network
/// access) leaves the launch offline after `unreached`: Logic starts without mocks
/// rather than late. Its connection wakes the wait, which then allows `idle`.
async fn wait_for_bootstrap(
    mut state: tokio::sync::watch::Receiver<bool>,
    idle: std::time::Duration,
    unreached: std::time::Duration,
    reached: impl Fn() -> bool,
) -> Result<(), String> {
    while *state.borrow_and_update() {
        let was_reached = reached();
        let window = if was_reached { idle } else { unreached };
        match tokio::time::timeout(window, state.changed()).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => break,
            // The server answered as the short window ran out: give it the idle window.
            Err(_) if !was_reached && reached() => {}
            Err(_) if !was_reached => {
                log::warn!("dev server not reached; Logic starts without dev mocks");
                break;
            }
            Err(_) => {
                return Err(
                    "dev mock initialization timed out; Logic starts when the mocks are loaded"
                        .to_string(),
                );
            }
        }
    }
    Ok(())
}

// --------------------------------- mocks ---------------------------------

/// Load an app's `mocks/` handlers (`session.network.mock.load`): `source`
/// is the bundled `mocks/index.ts` and `lines` where its lines come from,
/// `grants` a plugin playground's bundled `mocks/grants.ts`, `keys` the handler keys in order,
/// `config` the parsed `mocks/config.json` (`None`: no file). `baseline`
/// (`lingxia dev --mock`) replaces every app's config as a whole. Invalid
/// input keeps the previous load. Returns `{ handlers, generation }`.
pub fn mock_load(
    appid: &str,
    source: &str,
    lines: SourceLines,
    grants: Option<&str>,
    keys: &[String],
    config: Option<&Value>,
    baseline: Option<MockMode>,
) -> Result<Value, String> {
    mock_bootstrap_progress();
    // Before anything is refused: under `--mock all` an app whose mocks do not load must
    // not reach a real service.
    mock_baseline(baseline);
    let (generation, hidden) = registry::with_registry(|routes| {
        let generation = routes.mocks.load(appid, source, keys, config)?;
        routes.mocks.set_lines(appid, lines);
        routes.mocks.set_grants(appid, grants);
        routes.release_mock_holds(Some(appid));
        Ok::<_, String>((generation, routes.mocks.hidden_keys(appid)))
    })?;
    for (key, first) in hidden {
        warn(
            appid,
            format!(
                "mocks/index.ts: '{key}' never answers: '{first}' comes first and matches the same calls"
            ),
        );
    }
    Ok(json!({ "handlers": keys.len(), "generation": generation }))
}

/// `session.network.mock.unload`: the app's `mocks/` is gone. Returns
/// `{ unloaded }`.
pub fn mock_unload(appid: &str) -> Value {
    let unloaded = registry::with_registry(|routes| {
        let unloaded = routes.mocks.unload(appid);
        routes.release_mock_holds(Some(appid));
        unloaded
    });
    json!({ "unloaded": unloaded })
}

/// Whether [`mock_set`] would take these targets.
pub fn mock_check(targets: &[String]) -> Result<(), String> {
    super::mocks::runtime_targets(targets).map(|_| ())
}

/// `lxdev mock all|none [targets]` for the dev session's owner. Returns
/// `{ mode, entries }`.
pub fn mock_set(mode: MockMode, targets: Vec<String>) -> Result<Value, String> {
    let entries =
        registry::with_registry(|routes| routes.mocks.select(MockOwner::Dev, mode, targets))?;
    note(
        "*",
        format!(
            "dev mock selection: {}",
            entries
                .iter()
                .map(MockEntry::describe)
                .collect::<Vec<_>>()
                .join(", then ")
        ),
    );
    Ok(json!({
        "mode": mode,
        "entries": entries.iter().map(MockEntry::to_json).collect::<Vec<_>>(),
    }))
}

/// Start every app's handler state over; with `drop_dev` also drop the
/// dev session's selection. Returns `{ generation }` (the newest).
pub fn mock_reset(drop_dev: bool) -> Value {
    let generation = registry::with_registry(|routes| {
        if drop_dev {
            routes.mocks.selection.drop_owner(&MockOwner::Dev);
        }
        routes.release_mock_holds(None);
        routes
            .mocks
            .reset(None, Fresh::Reset)
            .into_iter()
            .map(|(_, generation)| generation)
            .max()
    });
    json!({ "generation": generation })
}

/// `session.network.mock.status`.
pub fn mock_status() -> Value {
    registry::with_registry(|routes| routes.mocks.status())
}

// ------------------------------ host runs ------------------------------

/// `networkRecord('start' | 'stop', name?)` for the test framework's
/// `--record-network`: the scenario on stop, with every `secrets` value
/// (the run's `--secret-arg` values) masked; `null` when nothing recorded.
/// A dev-session recording does not block it: that one pauses during runs.
pub(crate) fn run_record(
    run_id: &str,
    command: &str,
    name: Option<&str>,
    secrets: &[String],
) -> Result<Value, String> {
    match command {
        "start" => start_recording(run_id, None, None).map(|()| Value::Null),
        "stop" => Ok(observer::stop_recording(run_id)
            .map(|stopped| run_scenario(&stopped.scenario, name.unwrap_or("recorded"), secrets))
            .unwrap_or(Value::Null)),
        other => Err(format!("unknown networkRecord command '{other}'")),
    }
}

/// The scenario a run recording amounts to, `secrets` masked everywhere.
pub(crate) fn run_scenario(
    recording: &capture::Recording,
    name: &str,
    secrets: &[String],
) -> Value {
    let mut scenario = recording.to_scenario(name);
    capture::mask_strings(&mut scenario, secrets);
    scenario
}

/// `networkLog(sinceMs, limit?)`: Logic `fetch` calls since a spec started,
/// newest `limit` (default 20), with `secrets` masked.
pub(crate) fn run_calls(since_ms: u64, limit: Option<usize>, secrets: &[String]) -> Value {
    let limit = limit.unwrap_or(REPORT_CALLS).min(capture::MAX_CALLS);
    Value::Array(registry::with_registry(|routes| {
        routes.calls.recent(since_ms, limit, secrets)
    }))
}

#[cfg(test)]
mod bootstrap_tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    const IDLE: Duration = MOCK_BOOTSTRAP_IDLE;
    const UNREACHED: Duration = MOCK_BOOTSTRAP_UNREACHED;

    fn wait(
        state: &tokio::sync::watch::Receiver<bool>,
        reached: &Arc<AtomicBool>,
    ) -> tokio::task::JoinHandle<Result<(), String>> {
        let reached = reached.clone();
        tokio::spawn(wait_for_bootstrap(
            state.clone(),
            IDLE,
            UNREACHED,
            move || reached.load(Ordering::Acquire),
        ))
    }

    async fn after(handle: &tokio::task::JoinHandle<Result<(), String>>, time: Duration) -> bool {
        tokio::time::sleep(time).await;
        tokio::task::yield_now().await;
        handle.is_finished()
    }

    #[tokio::test(start_paused = true)]
    async fn a_server_that_answered_and_is_ready_holds_nothing() {
        let (signal, state) = tokio::sync::watch::channel(false);
        let reached = Arc::new(AtomicBool::new(true));
        wait(&state, &reached).await.unwrap().unwrap();
        for _ in 0..2 {
            // Both mocks ready (even zero handlers) and a disconnect release Logic;
            // a reconnect opens a fresh gate.
            signal.send_replace(true);
            let waiting = wait(&state, &reached);
            assert!(!after(&waiting, Duration::from_secs(5)).await);
            signal.send_replace(false);
            waiting.await.unwrap().unwrap();
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_unreached_server_lets_logic_start_offline_after_the_short_window() {
        let (_signal, state) = tokio::sync::watch::channel(true);
        let reached = Arc::new(AtomicBool::new(false));
        let started = tokio::time::Instant::now();
        // Unreachable, or an unanswered iOS network prompt: no error, and no 30 s blank page.
        wait(&state, &reached).await.unwrap().unwrap();
        assert_eq!(started.elapsed(), UNREACHED);
    }

    #[tokio::test(start_paused = true)]
    async fn a_server_that_answered_and_stalls_refuses_logic_at_the_idle_deadline() {
        let (signal, state) = tokio::sync::watch::channel(true);
        let reached = Arc::new(AtomicBool::new(false));
        let waiting = wait(&state, &reached);
        // It connects within the short window: from then on the idle deadline applies.
        tokio::time::sleep(UNREACHED / 2).await;
        reached.store(true, Ordering::Release);
        signal.send_replace(true);
        assert!(!after(&waiting, IDLE - Duration::from_millis(1)).await);
        assert!(after(&waiting, Duration::from_millis(2)).await);
        let error = waiting.await.unwrap().unwrap_err();
        assert!(error.contains("timed out"), "{error}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_server_answering_as_the_short_window_ends_gets_the_idle_window() {
        let (signal, state) = tokio::sync::watch::channel(true);
        let reached = Arc::new(AtomicBool::new(false));
        let waiting = wait(&state, &reached);
        // Reached is stored, but the short window runs out before its wake-up arrives.
        tokio::time::sleep(UNREACHED - Duration::from_millis(1)).await;
        reached.store(true, Ordering::Release);
        assert!(!after(&waiting, Duration::from_secs(1)).await);
        signal.send_replace(false);
        waiting.await.unwrap().unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn mock_loads_rearm_the_idle_deadline() {
        let (signal, state) = tokio::sync::watch::channel(true);
        let reached = Arc::new(AtomicBool::new(true));
        let waiting = wait(&state, &reached);
        // Loads together longer than one idle window keep it waiting.
        for _ in 0..4 {
            tokio::time::sleep(IDLE / 2).await;
            signal.send_if_modified(|pending| *pending);
        }
        assert!(!after(&waiting, Duration::ZERO).await);
        signal.send_replace(false);
        waiting.await.unwrap().unwrap();
    }

    #[tokio::test(start_paused = true)]
    #[allow(clippy::await_holding_lock)]
    async fn an_offline_start_recovers_once_the_server_connects_and_mocks_are_ready() {
        let _serial = crate::tests::interceptor::serial();
        let unreached = || mock_wait().reached = false;
        mock_wait().reload = false;
        unreached();
        session_starting();
        let started = tokio::time::Instant::now();
        wait_for_mocks().await.unwrap();
        assert_eq!(
            started.elapsed(),
            UNREACHED,
            "offline after the short window"
        );
        assert!(
            !take_reload_when_ready(),
            "nothing to recover before a connection"
        );
        // The late connection (a just-answered local network prompt).
        server_connected();
        assert!(!take_reload_when_ready(), "mocks are still loading");
        mocks_ready();
        assert!(
            take_reload_when_ready(),
            "the connected session reloads Logic"
        );
        assert!(!take_reload_when_ready(), "once");

        // Every dial failed at once and the round ended before any server answered.
        unreached();
        session_starting();
        let waiting = tokio::spawn(wait_for_mocks());
        tokio::task::yield_now().await;
        session_ended();
        waiting.await.unwrap().unwrap();
        server_connected();
        mocks_ready();
        assert!(
            take_reload_when_ready(),
            "a gate released early still recovers"
        );

        // They had failed before Logic came to wait.
        unreached();
        session_starting();
        session_ended();
        wait_for_mocks().await.unwrap();
        server_connected();
        mocks_ready();
        assert!(take_reload_when_ready(), "it did not wait, and owes it");

        // The connection dropped before it brought them.
        server_connected();
        let waiting = tokio::spawn(wait_for_mocks());
        tokio::task::yield_now().await;
        session_ended();
        waiting.await.unwrap().unwrap();
        server_connected();
        assert!(!take_reload_when_ready(), "mocks are still loading");
        mocks_ready();
        assert!(take_reload_when_ready(), "the next connection makes up");

        // It came and went before Logic was there.
        server_connected();
        session_ended();
        wait_for_mocks().await.unwrap();
        server_connected();
        mocks_ready();
        assert!(take_reload_when_ready(), "it had none to start under");

        // With them in time there is nothing to make up for.
        server_connected();
        let waiting = tokio::spawn(wait_for_mocks());
        tokio::task::yield_now().await;
        mocks_ready();
        waiting.await.unwrap().unwrap();
        assert!(!take_reload_when_ready(), "it started under them");

        // `--mock all` with a `mocks/` that takes longer to mend than Logic waits.
        session_starting();
        assert!(wait_for_mocks().await.is_err());
        assert!(!take_reload_when_ready(), "still broken");
        mocks_ready();
        assert!(
            take_reload_when_ready(),
            "the save that mends it starts Logic"
        );
    }
}
