//! One isolated Rong worker per [`AutomationRuntime`] instance.

use super::context;
use super::profile::{Quarantine, SpawnFn, TeardownFn};
use super::protocol::*;
use super::run::RunShared;
use log::{error, info, warn};
use rong::{JSContextService as _, JSRuntime, JSValue, Rong, RongJS, Source};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak, mpsc};
use std::time::{Duration, Instant};

const TEARDOWN_GRACE: Duration = Duration::from_secs(10);
const COMPLETED_RETENTION: Duration = Duration::from_secs(300);
const COMPLETED_RETAINED: usize = 2;
/// A run nobody has polled for this long is cancelled: its controller is gone
/// and the run would otherwise hold the single automation slot until its whole
/// timeout. Must exceed the longest gap between two polls of a live client,
/// which is bounded by lxdev's max poll wait (the 120s dev-server forward
/// timeout minus a 5s buffer) plus its retry sleeps.
const CONTROLLER_LEASE: Duration = Duration::from_secs(180);

struct RunRequest {
    shared: Arc<RunShared>,
    source: String,
    source_name: String,
    args: HashMap<String, String>,
    control: HashMap<String, String>,
    /// `lxdev test --mock`: the run's own selection over the session's.
    mock: Option<crate::network::MockMode>,
}

struct RuntimeState {
    active: Option<Arc<RunShared>>,
    completed: Vec<Arc<RunShared>>,
    unhealthy: bool,
    interrupt: Option<rong::InterruptHandle>,
}

struct RuntimeInner {
    state: Mutex<RuntimeState>,
    sender: mpsc::Sender<RunRequest>,
    lease: Duration,
    teardown: TeardownFn,
    spawn: SpawnFn,
    /// Profiles a failed teardown kept aside; while any is held, no run starts.
    quarantine: Arc<Quarantine>,
}

/// Reusable host-owned automation executor.
///
/// One instance serializes its programs on one worker. Create separate
/// instances only when the host deliberately wants independent concurrency.
#[derive(Clone)]
pub struct AutomationRuntime {
    inner: Arc<RuntimeInner>,
}

impl AutomationRuntime {
    pub fn new() -> Result<Self, String> {
        Self::with_controller_lease(CONTROLLER_LEASE)
    }

    fn with_controller_lease(lease: Duration) -> Result<Self, String> {
        Self::with_options(
            lease,
            super::profile::DEFAULT_TEARDOWN,
            super::profile::DEFAULT_SPAWN,
        )
    }

    fn with_options(lease: Duration, teardown: TeardownFn, spawn: SpawnFn) -> Result<Self, String> {
        let (sender, receiver) = mpsc::channel::<RunRequest>();
        let inner = Arc::new(RuntimeInner {
            state: Mutex::new(RuntimeState {
                active: None,
                completed: Vec::new(),
                unhealthy: false,
                interrupt: None,
            }),
            sender,
            lease,
            teardown,
            spawn,
            quarantine: Arc::default(),
        });
        let runtime = Arc::downgrade(&inner);
        std::thread::Builder::new()
            .name("lingxia-automation-runtime".to_string())
            .spawn(move || executor_main(runtime, receiver))
            .map_err(|err| format!("failed to spawn automation runtime: {err}"))?;
        Ok(Self { inner })
    }

    pub fn start(&self, args: AutomationStartArgs) -> Result<AutomationStartResponse, String> {
        self.start_with_profile(args, || Ok(None), |_| {})
    }

    /// Admit a run before preparing its data profile. The slot stays held
    /// through preparation, submission and rollback, so a rejected start
    /// cannot switch the app or consume a staged seed.
    pub fn start_with_profile(
        &self,
        mut args: AutomationStartArgs,
        prepare: impl FnOnce() -> Result<Option<super::profile::AutomationProfile>, String>,
        rollback: impl FnOnce(super::profile::AutomationProfile),
    ) -> Result<AutomationStartResponse, String> {
        if args.source.is_empty() {
            return Err("automation source must not be empty".to_string());
        }
        if args.source.len() > MAX_SOURCE_BYTES {
            return Err(format!(
                "automation source is {} bytes; the limit is {MAX_SOURCE_BYTES}",
                args.source.len()
            ));
        }
        let timeout_ms = args.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS);
        if !(MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&timeout_ms) {
            return Err(format!(
                "timeout_ms {timeout_ms} out of range ({MIN_TIMEOUT_MS}-{MAX_TIMEOUT_MS})"
            ));
        }

        let mut state = self.inner.state.lock().unwrap();
        if state.unhealthy {
            return Err(
                "automation_runtime_unhealthy: a previous run pinned the worker; restart the host"
                    .to_string(),
            );
        }
        retire_completed(&mut state);
        if let Some(active) = &state.active {
            return Err(format!(
                "automation_run_in_progress: run {} is active",
                active.run_id
            ));
        }
        // An app a finished run could not return to its own data must be back
        // before another run may switch it.
        self.inner
            .quarantine
            .admit(self.inner.teardown, self.inner.spawn)?;

        let locale = args
            .control
            .get("locale")
            .map(|locale| crate::language::parse(locale))
            .transpose()?;
        let mock = args
            .control
            .get("mock")
            .map(|mode| {
                crate::network::MockMode::parse(mode)
                    .ok_or_else(|| format!("E_INVALID_ARG: mock '{mode}' is not all or none"))
            })
            .transpose()?;
        let profile = match args.profile.take() {
            Some(profile) => Some(profile),
            None => prepare()?,
        };

        let shared = Arc::new(
            RunShared::new(
                uuid::Uuid::new_v4().to_string(),
                Duration::from_millis(timeout_ms),
            )
            .with_profile(
                profile.clone(),
                self.inner.teardown,
                self.inner.spawn,
                self.inner.quarantine.clone(),
            ),
        );
        let request = RunRequest {
            shared: shared.clone(),
            source: args.source,
            source_name: args
                .source_name
                .unwrap_or_else(|| "lingxia-automation".to_string()),
            args: args.args,
            control: args.control,
            mock,
        };
        if let Some(locale) = locale {
            crate::language::begin_run(&shared.run_id, locale);
        }
        if self.inner.sender.send(request).is_err() {
            crate::language::clear_run(&shared.run_id);
            if let Some(profile) = profile {
                rollback(profile);
            }
            return Err("automation runtime executor is unavailable".to_string());
        }
        state.active = Some(shared.clone());
        Ok(AutomationStartResponse {
            run_id: shared.run_id.clone(),
            state: AutomationRunState::Running,
        })
    }

    pub fn poll(&self, args: AutomationPollArgs) -> Result<AutomationPollResponse, String> {
        let run = self.find_run(&args.run_id)?;
        run.touch();
        Ok(run.poll(args.after_seq))
    }

    pub fn cancel(&self, args: AutomationCancelArgs) -> Result<AutomationCancelResponse, String> {
        let run = self.find_run(&args.run_id)?;
        run.touch();
        // A finishing run's program has ended: interrupting the worker now
        // would land on whatever it runs next.
        if run.accepting() {
            run.request_cancel();
            let state = self.inner.state.lock().unwrap();
            if let Some(active) = &state.active
                && active.run_id == run.run_id
                && let Some(interrupt) = &state.interrupt
            {
                run.request_preemption();
                interrupt.interrupt();
            }
        }
        Ok(AutomationCancelResponse {
            run_id: run.run_id.clone(),
            state: run.state(),
        })
    }

    fn find_run(&self, run_id: &str) -> Result<Arc<RunShared>, String> {
        let mut state = self.inner.state.lock().unwrap();
        retire_completed(&mut state);
        if let Some(active) = &state.active
            && active.run_id == run_id
        {
            return Ok(active.clone());
        }
        state
            .completed
            .iter()
            .find(|run| run.run_id == run_id)
            .cloned()
            .ok_or_else(|| format!("unknown automation run: {run_id}"))
    }

    /// The run holding the slot, if any. Read-only: a caller deciding whether
    /// to cancel it can see how long it has run and whether anyone still polls.
    pub fn active(&self) -> Option<AutomationActiveRun> {
        let mut state = self.inner.state.lock().unwrap();
        retire_completed(&mut state);
        let run = state.active.as_ref()?;
        Some(AutomationActiveRun {
            run_id: run.run_id.clone(),
            age_ms: duration_ms(run.started_at.elapsed()),
            since_last_poll_ms: run.since_last_poll().map(duration_ms),
        })
    }
}

fn duration_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

fn retire_completed(state: &mut RuntimeState) {
    // A run turns terminal only after its teardown: one still finishing keeps
    // the slot, so the next run never starts while the app is between data
    // roots.
    if let Some(active) = &state.active
        && active.state().is_terminal()
    {
        let run = state.active.take().unwrap();
        state.completed.push(run);
    }
    let now = Instant::now();
    state.completed.retain(|run| {
        run.completed_at()
            .is_none_or(|at| now.duration_since(at) < COMPLETED_RETENTION)
    });
    while state.completed.len() > COMPLETED_RETAINED {
        state.completed.remove(0);
    }
}

fn set_unhealthy(runtime: &RuntimeInner) {
    runtime.state.lock().unwrap().unhealthy = true;
}

fn note_worker_recovered(runtime: &RuntimeInner) {
    let mut state = runtime.state.lock().unwrap();
    if let Some(interrupt) = &state.interrupt {
        interrupt.clear();
    }
    if state.unhealthy {
        warn!("automation worker recovered after being declared wedged");
        state.unhealthy = false;
    }
}

fn executor_main(runtime: Weak<RuntimeInner>, receiver: mpsc::Receiver<RunRequest>) {
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            error!("failed to build automation runtime executor: {err}");
            while let Ok(request) = receiver.recv() {
                request.shared.finalize(
                    AutomationRunState::InternalError,
                    Some(internal_error("automation runtime executor unavailable")),
                    None,
                );
            }
            return;
        }
    };

    let mut rong: Option<Rong<RongJS>> = None;
    while let Ok(request) = receiver.recv() {
        let Some(runtime) = runtime.upgrade() else {
            request.shared.finalize(
                AutomationRunState::Cancelled,
                Some(internal_error("automation runtime was dropped")),
                None,
            );
            continue;
        };
        if runtime.state.lock().unwrap().unhealthy {
            request.shared.finalize(
                AutomationRunState::InternalError,
                Some(internal_error(
                    "automation runtime is unhealthy; restart the host",
                )),
                None,
            );
            continue;
        }
        rt.block_on(execute_run(runtime, &mut rong, request));
    }
}

/// GPU pages are driven through the in-process semantics tree and keep completing
/// frames while their window is covered, so a run of GPU lxapps leaves the window
/// where the user put it. WebKit pauses a covered page's animation frames and
/// timers: with a WebView lxapp open, a minimized or fully covered window is
/// ordered in front of other apps' windows, never activated or made key, and
/// the run says why.
async fn raise_app_window() {
    use lingxia_platform::traits::host::{RaiseMode, Raised};
    use lingxia_platform::traits::prelude::*;
    if !webview_lxapp_open() {
        return;
    }
    let Some(platform) = lxapp::get_platform() else {
        return;
    };
    let Some(desktop) = platform.desktop() else {
        return;
    };
    match desktop.raise_window(None, RaiseMode::IfHidden).await {
        Ok(Raised::FromHidden { was: reason }) => {
            info!("automation run: raised the app window for its WebView pages ({reason})")
        }
        Ok(_) => {}
        Err(err) if err.is(lingxia_error::code::NOT_SUPPORTED) => {
            match desktop.raise_window(None, RaiseMode::Front).await {
                Ok(_) => {}
                Err(err) if err.is(lingxia_error::code::NOT_SUPPORTED) => {}
                Err(err) => warn!("could not raise the app window for the run: {err}"),
            }
        }
        Err(err) => warn!("could not raise the app window for the run: {err}"),
    }
}

/// Whether an lxapp on the navigation stack renders with WebViews.
fn webview_lxapp_open() -> bool {
    lxapp::list_lxapps()
        .iter()
        .filter(|info| info.in_stack)
        .filter_map(|info| lxapp::try_get(&info.appid))
        .any(|app| app.renderer() == lxapp::PageRenderer::Webview)
}

async fn execute_run(
    runtime: Arc<RuntimeInner>,
    rong: &mut Option<Rong<RongJS>>,
    request: RunRequest,
) {
    let shared = request.shared.clone();
    // A sleeping display stops animation frames (macOS) and page building (HarmonyOS), so
    // the run wakes it and holds it on; `lxdev test` needs no `caffeinate -u`.
    let _display_awake =
        lingxia_platform::screen_session::keep_display_awake("LingXia automation run");
    let _looks_on = lxapp::someone_looks_on(None);
    raise_app_window().await;
    let pool = match rong {
        Some(pool) => pool,
        None => match Rong::<RongJS>::builder().shared().workers(1).build() {
            Ok(pool) => rong.insert(pool),
            Err(err) => {
                shared.finalize(
                    AutomationRunState::InternalError,
                    Some(internal_error(format!(
                        "failed to build automation worker: {err:?}"
                    ))),
                    None,
                );
                return;
            }
        },
    };
    let worker = match pool.worker(0) {
        Ok(worker) => worker,
        Err(err) => {
            shared.finalize(
                AutomationRunState::InternalError,
                Some(internal_error(format!(
                    "automation worker unavailable: {err}"
                ))),
                None,
            );
            return;
        }
    };

    {
        let mut state = runtime.state.lock().unwrap();
        if state.interrupt.is_none() {
            state.interrupt = Some(worker.interrupt_handle());
        }
    }

    let worker_runtime = runtime.clone();
    let handle = match worker
        .spawn(async move |js_runtime, _receiver| -> rong::JSResult<()> {
            run_on_worker(worker_runtime, js_runtime, request).await;
            Ok(())
        })
        .await
    {
        Ok(handle) => handle,
        Err(err) => {
            shared.finalize(
                AutomationRunState::InternalError,
                Some(internal_error(format!(
                    "failed to start automation task: {err}"
                ))),
                None,
            );
            return;
        }
    };

    let join = handle.join();
    tokio::pin!(join);
    // The watchdog runs here, off the JS worker, so the run deadline and the
    // controller lease still fire while the worker is stuck in native code.
    loop {
        let wait = shared
            .remaining()
            .min(runtime.lease.saturating_sub(shared.idle_for()));
        match tokio::time::timeout(wait, &mut join).await {
            Ok(Ok(_)) => return,
            Ok(Err(err)) => {
                finalize_worker_join_failure(&shared, format!("{err:?}"));
                note_worker_recovered(&runtime);
                return;
            }
            Err(_) => {}
        }
        if shared.remaining().is_zero() {
            break;
        }
        if let Some(error) = lease_expired_error(&shared, runtime.lease) {
            warn!("automation run {}: {}", shared.run_id, error.message);
            shared.request_cancel_with_error(error);
            break;
        }
    }

    shared.request_preemption();
    worker.interrupt_handle().interrupt();
    match tokio::time::timeout(TEARDOWN_GRACE, &mut join).await {
        Ok(Ok(_)) => {
            // The run may have ended on its own just before the interrupt, which would then hit the next run.
            note_worker_recovered(&runtime);
            return;
        }
        Ok(Err(err)) => {
            finalize_worker_join_failure(&shared, format!("{err:?}"));
            note_worker_recovered(&runtime);
            return;
        }
        Err(_) => {}
    }

    let state = if shared.cancel_requested() {
        AutomationRunState::Cancelled
    } else {
        AutomationRunState::TimedOut
    };
    if shared.finalize(
        state,
        Some(internal_error(
            "the automation program pinned its worker and could not be preempted",
        )),
        None,
    ) {
        error!(
            "automation run {} wedged its worker; rejecting new runs until the host restarts",
            shared.run_id
        );
        set_unhealthy(&runtime);
    }
}

fn lease_expired_error(shared: &RunShared, lease: Duration) -> Option<AutomationRunError> {
    let idle = shared.idle_for();
    (idle >= lease).then(|| AutomationRunError {
        name: "ControllerLost".to_string(),
        message: format!(
            "no controller polled this run for {}s (lease {}s); cancelling it",
            idle.as_secs(),
            lease.as_secs()
        ),
        stack: None,
        causes: Vec::new(),
    })
}

fn finalize_worker_join_failure(shared: &RunShared, detail: String) {
    shared.finalize(
        AutomationRunState::InternalError,
        Some(internal_error(format!(
            "automation worker task ended before finalizing the run: {detail}"
        ))),
        None,
    );
}

async fn run_on_worker(runtime: Arc<RuntimeInner>, js_runtime: JSRuntime, request: RunRequest) {
    let shared = request.shared;
    let mut cancel_rx = shared.cancel_receiver();
    let ctx = js_runtime.context();

    if crate::network::companion::upstream().is_some() {
        shared.mark_companion_owner_touched();
    }

    let prepared = tokio::select! {
        biased;
        _ = cancel_rx.wait_for(|cancelled| *cancelled) => {
            shared.finalize(AutomationRunState::Cancelled, shared.take_cancel_error(), None);
            teardown(&ctx).await;
            note_worker_recovered(&runtime);
            return;
        }
        result = tokio::time::timeout(
            shared.remaining(),
            crate::network::prepare_test_owner(&shared.run_id, request.mock),
        ) => result,
    };
    match prepared {
        Ok(Ok(())) => {}
        Ok(Err(message)) => {
            shared.finalize(
                AutomationRunState::InternalError,
                Some(internal_error(message)),
                None,
            );
            teardown(&ctx).await;
            note_worker_recovered(&runtime);
            return;
        }
        Err(_) => {
            shared.finalize(AutomationRunState::TimedOut, None, None);
            teardown(&ctx).await;
            note_worker_recovered(&runtime);
            return;
        }
    }

    if let Err(err) =
        context::init_automation_context(&ctx, &shared, &request.args, &request.control)
    {
        // Interrupted by a cancel (a lost controller among them): the cancel is the outcome.
        if shared.cancel_requested() {
            shared.finalize(
                AutomationRunState::Cancelled,
                shared.take_cancel_error(),
                None,
            );
            teardown(&ctx).await;
            note_worker_recovered(&runtime);
            return;
        }
        shared.finalize(
            AutomationRunState::InternalError,
            Some(internal_error(format!(
                "automation context initialization failed: {err}"
            ))),
            None,
        );
        teardown(&ctx).await;
        note_worker_recovered(&runtime);
        return;
    }

    let source = Source::from_bytes(&request.source).with_name(&request.source_name);
    let outcome = tokio::select! {
        biased;
        _ = cancel_rx.wait_for(|cancelled| *cancelled) => {
            (AutomationRunState::Cancelled, shared.take_cancel_error(), None)
        },
        () = deadline_passed(&shared) => (AutomationRunState::TimedOut, None, None),
        result = ctx.eval_async::<JSValue>(source) => {
            match result {
                Ok(value) => match js_value_to_json(value) {
                    Ok(output) => (AutomationRunState::Succeeded, None, output),
                    Err(message) => (
                        AutomationRunState::Failed,
                        Some(AutomationRunError {
                            name: "SerializationError".to_string(),
                            message,
                            stack: None,
                            causes: Vec::new(),
                        }),
                        None,
                    ),
                },
                Err(err) => {
                    if shared.preemption_requested() {
                        if shared.cancel_requested() {
                            (AutomationRunState::Cancelled, shared.take_cancel_error(), None)
                        } else {
                            (AutomationRunState::TimedOut, None, None)
                        }
                    } else {
                        (
                            AutomationRunState::Failed,
                            Some(context::map_js_error(&ctx, err)),
                            None,
                        )
                    }
                }
            }
        }
    };

    teardown(&ctx).await;
    drop(ctx);
    shared.finalize(outcome.0, outcome.1, outcome.2);
    note_worker_recovered(&runtime);
}

/// Resolves once the run's deadline passed. The deadline is read again each
/// time it falls due: a paused run moved it out meanwhile.
async fn deadline_passed(shared: &RunShared) {
    while !shared.remaining().is_zero() {
        tokio::time::sleep(shared.remaining()).await;
    }
}

fn js_value_to_json(value: JSValue) -> Result<Option<serde_json::Value>, String> {
    if value.is_undefined() {
        return Ok(None);
    }
    if value.is_null() {
        return Ok(Some(serde_json::Value::Null));
    }
    if value.is_boolean() {
        let value: bool = value
            .into_value()
            .try_into()
            .map_err(|err: rong::RongJSError| err.to_string())?;
        return Ok(Some(value.into()));
    }
    if value.is_number() {
        let value: f64 = value
            .into_value()
            .try_into()
            .map_err(|err: rong::RongJSError| err.to_string())?;
        let value = serde_json::Number::from_f64(value)
            .ok_or_else(|| "automation result contains a non-finite number".to_string())?;
        return Ok(Some(value.into()));
    }
    if value.is_string() {
        let value: String = value
            .into_value()
            .try_into()
            .map_err(|err: rong::RongJSError| err.to_string())?;
        ensure_result_size(value.len())?;
        return Ok(Some(value.into()));
    }
    if let Some(object) = value.into_object() {
        let json = object
            .to_json_string()
            .map_err(|err| format!("automation result is not JSON-compatible: {err}"))?;
        ensure_result_size(json.len())?;
        return serde_json::from_str(&json)
            .map(Some)
            .map_err(|err| format!("failed to decode automation result: {err}"));
    }
    Err("automation result is not JSON-compatible".to_string())
}

fn ensure_result_size(bytes: usize) -> Result<(), String> {
    if bytes > MAX_RESULT_BYTES {
        return Err(format!(
            "automation result is {bytes} bytes; the limit is {MAX_RESULT_BYTES}"
        ));
    }
    Ok(())
}

async fn teardown(ctx: &rong::JSContext) {
    if let Some(timers) = ctx.get_service::<rong_timer::TimerRegistry>() {
        timers.on_shutdown();
    }
    if tokio::time::timeout(Duration::from_secs(3), ctx.shutdown_tasks())
        .await
        .is_err()
    {
        warn!("automation context task drain exceeded its grace period");
    }
}

fn internal_error(message: impl Into<String>) -> AutomationRunError {
    AutomationRunError {
        name: "InternalError".to_string(),
        message: message.into(),
        stack: None,
        causes: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(
        runtime: &AutomationRuntime,
        source: &str,
        timeout_ms: u64,
    ) -> AutomationStartResponse {
        runtime
            .start(AutomationStartArgs {
                source: source.to_string(),
                source_name: Some("fixture.ts".to_string()),
                timeout_ms: Some(timeout_ms),
                args: HashMap::new(),
                control: HashMap::new(),
                profile: None,
            })
            .expect("start automation run")
    }

    fn wait_for_terminal(runtime: &AutomationRuntime, run_id: &str) -> AutomationPollResponse {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let response = runtime
                .poll(AutomationPollArgs {
                    run_id: run_id.to_string(),
                    after_seq: 0,
                })
                .expect("poll automation run");
            if response.state.is_terminal() {
                return response;
            }
            assert!(Instant::now() < deadline, "automation run did not finish");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn rejects_oversized_result() {
        assert!(ensure_result_size(MAX_RESULT_BYTES + 1).is_err());
    }

    #[test]
    fn runs_program_and_collects_host_output() {
        let runtime = AutomationRuntime::new().expect("automation runtime");
        let source = r#"
(async () => {
  const host = globalThis.__LINGXIA_AUTOMATION_HOST__;
  await host.attach("result.txt", { mimeType: "text/plain", base64: "aGk=" });
  host.emit({ type: "checkpoint", value: 1 });
  return { ok: true };
})()
"#;
        let started = start(&runtime, source, 5_000);
        let response = wait_for_terminal(&runtime, &started.run_id);

        assert_eq!(response.state, AutomationRunState::Succeeded);
        assert!(matches!(
            &response.events[0].payload,
            AutomationEventPayload::Artifact { name, .. } if name == "result.txt"
        ));
        assert!(matches!(
            &response.events[1].payload,
            AutomationEventPayload::Event { value }
                if value["type"] == "checkpoint"
        ));
        assert_eq!(
            response.result.expect("terminal result").output,
            Some(serde_json::json!({ "ok": true }))
        );
    }

    #[test]
    fn the_host_says_whether_the_screen_is_locked_where_it_can_tell() {
        let runtime = AutomationRuntime::new().expect("automation runtime");
        let source = r#"
(async () => {
  const host = globalThis.__LINGXIA_AUTOMATION_HOST__;
  const locked = host.screenLocked();
  return [locked === null ? "unknown" : typeof locked, host.runsWhileLocked];
})()
"#;
        let started = start(&runtime, source, 5_000);
        let response = wait_for_terminal(&runtime, &started.run_id);
        assert_eq!(response.state, AutomationRunState::Succeeded);
        let answer = response.result.expect("terminal result").output;
        let answer = answer.expect("an answer");
        if cfg!(any(target_os = "macos", target_os = "windows")) {
            // A test process may have no window-server session to ask.
            assert!(
                matches!(answer[0].as_str(), Some("boolean" | "unknown")),
                "{answer:?}"
            );
            assert_eq!(answer[1], true);
        } else {
            assert_eq!(answer, serde_json::json!(["unknown", false]));
        }
    }

    #[test]
    fn a_run_formats_with_intl_on_every_engine() {
        let runtime = AutomationRuntime::new().expect("automation runtime");
        let source = r#"
(async () => new Intl.DateTimeFormat('en-US', { timeZone: 'UTC', hour: 'numeric', hourCycle: 'h23' })
  .format(new Date(Date.UTC(2026, 0, 2, 15))))()
"#;
        let started = start(&runtime, source, 5_000);
        let response = wait_for_terminal(&runtime, &started.run_id);
        assert_eq!(
            response.state,
            AutomationRunState::Succeeded,
            "{response:?}"
        );
        assert_eq!(
            response.result.expect("terminal result").output,
            Some(serde_json::json!("15"))
        );
    }

    #[test]
    fn rejects_a_second_concurrent_run() {
        let runtime = AutomationRuntime::new().expect("automation runtime");
        let first = start(
            &runtime,
            "(async () => { await new Promise(resolve => setTimeout(resolve, 5000)); return true; })()",
            10_000,
        );
        let error = runtime
            .start(AutomationStartArgs {
                source: "true".to_string(),
                source_name: None,
                timeout_ms: Some(5_000),
                args: HashMap::new(),
                control: HashMap::new(),
                profile: None,
            })
            .expect_err("concurrent run must be rejected");
        assert!(error.contains("automation_run_in_progress"));
        let active = runtime.active().expect("an active run");
        assert_eq!(active.run_id, first.run_id);
        assert_eq!(active.since_last_poll_ms, None);
        runtime
            .poll(AutomationPollArgs {
                run_id: first.run_id.clone(),
                after_seq: 0,
            })
            .expect("poll first run");
        let polled = runtime.active().expect("still active");
        assert!(polled.since_last_poll_ms.is_some_and(|ms| ms < 5_000));
        runtime
            .cancel(AutomationCancelArgs {
                run_id: first.run_id.clone(),
                reason: Some("test cleanup".to_string()),
            })
            .expect("cancel first run");
        assert_eq!(
            wait_for_terminal(&runtime, &first.run_id).state,
            AutomationRunState::Cancelled
        );
        assert!(runtime.active().is_none(), "a finished run frees the slot");
    }

    #[test]
    fn times_out_and_accepts_a_subsequent_run() {
        let runtime = AutomationRuntime::new().expect("automation runtime");
        let timed_out = start(
            &runtime,
            "(async () => { await new Promise(resolve => setTimeout(resolve, 10000)); })()",
            MIN_TIMEOUT_MS,
        );
        assert_eq!(
            wait_for_terminal(&runtime, &timed_out.run_id).state,
            AutomationRunState::TimedOut
        );

        let next = start(&runtime, "({ recovered: true })", 5_000);
        let response = wait_for_terminal(&runtime, &next.run_id);
        assert_eq!(response.state, AutomationRunState::Succeeded);
        assert_eq!(
            response.result.expect("result").output,
            Some(serde_json::json!({ "recovered": true }))
        );
    }

    #[test]
    fn interrupts_non_yielding_javascript_at_the_deadline() {
        let runtime = AutomationRuntime::new().expect("automation runtime");
        // Bind the worker, then ask whether its engine can preempt at all:
        // JavaScriptCore has no public API for it.
        let warmup = start(&runtime, "true", 5_000);
        wait_for_terminal(&runtime, &warmup.run_id);
        let preemptive = runtime
            .inner
            .state
            .lock()
            .unwrap()
            .interrupt
            .as_ref()
            .is_some_and(|handle| handle.mode().is_preemptive());
        if !preemptive {
            eprintln!("skipping: the engine cannot preempt running JavaScript");
            return;
        }
        let started_at = Instant::now();
        let timed_out = start(&runtime, "while (true) {}", MIN_TIMEOUT_MS);
        assert_eq!(
            wait_for_terminal(&runtime, &timed_out.run_id).state,
            AutomationRunState::TimedOut
        );
        assert!(
            started_at.elapsed() < Duration::from_secs(5),
            "hard timeout exceeded its deadline: {:?}",
            started_at.elapsed()
        );

        let next = start(&runtime, "true", 5_000);
        assert_eq!(
            wait_for_terminal(&runtime, &next.run_id).state,
            AutomationRunState::Succeeded
        );
    }

    /// A run's state outlives its retention in nothing its JS context can
    /// reach (console, attach, emit, logs): that context lingers until the
    /// engine collects it, which can be long after the run.
    #[test]
    fn a_finished_run_is_freed_once_it_leaves_retention() {
        let runtime = AutomationRuntime::new().expect("automation runtime");
        // Native objects that hold JS values keep a context alive until a
        // full, swept collection finalizes them.
        let program = r#"
(async () => {
  const controller = new AbortController();
  controller.signal.addEventListener("abort", () => {});
  const response = new Response("body");
  await response.text();
  console.log("run", controller.signal.aborted);
  await globalThis.__LINGXIA_AUTOMATION_HOST__.attach("a.txt", { mimeType: "text/plain", base64: "aGk=" });
  return true;
})()
"#;
        let first = start(&runtime, program, 5_000);
        let first_run = {
            let state = runtime.inner.state.lock().unwrap();
            Arc::downgrade(state.active.as_ref().expect("an active run"))
        };
        assert_eq!(
            wait_for_terminal(&runtime, &first.run_id).state,
            AutomationRunState::Succeeded
        );
        // Push the first run out of the finished runs kept for polling.
        for _ in 0..=COMPLETED_RETAINED {
            let next = start(&runtime, program, 5_000);
            assert_eq!(
                wait_for_terminal(&runtime, &next.run_id).state,
                AutomationRunState::Succeeded
            );
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while first_run.upgrade().is_some() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            first_run.upgrade().is_none(),
            "a run past its retention is still referenced ({} strong refs)",
            first_run.strong_count()
        );
    }

    #[test]
    fn worker_join_failure_is_terminal() {
        let shared = RunShared::new("join-failure".to_string(), Duration::from_secs(1));

        finalize_worker_join_failure(&shared, "worker aborted".to_string());

        assert_eq!(shared.state(), AutomationRunState::InternalError);
        let result = shared.poll(0).result.expect("terminal result");
        assert!(
            result
                .error
                .expect("internal error")
                .message
                .contains("worker aborted")
        );
    }

    #[test]
    fn cancellation_is_terminal_and_idempotent() {
        let runtime = AutomationRuntime::new().expect("automation runtime");
        let started = start(
            &runtime,
            "(async () => { await new Promise(resolve => setTimeout(resolve, 10000)); })()",
            30_000,
        );
        runtime
            .cancel(AutomationCancelArgs {
                run_id: started.run_id.clone(),
                reason: Some("requested by test".to_string()),
            })
            .expect("cancel run");
        assert_eq!(
            wait_for_terminal(&runtime, &started.run_id).state,
            AutomationRunState::Cancelled
        );
        assert_eq!(
            runtime
                .cancel(AutomationCancelArgs {
                    run_id: started.run_id,
                    reason: Some("duplicate cancel".to_string()),
                })
                .expect("repeat terminal cancellation")
                .state,
            AutomationRunState::Cancelled
        );
    }

    fn poll_once(runtime: &AutomationRuntime, run_id: &str) -> AutomationPollResponse {
        runtime
            .poll(AutomationPollArgs {
                run_id: run_id.to_string(),
                after_seq: 0,
            })
            .expect("poll automation run")
    }

    const SLOW_PROGRAM: &str =
        "(async () => { await new Promise(resolve => setTimeout(resolve, 20000)); })()";

    #[test]
    fn unpolled_run_is_cancelled_when_its_lease_expires() {
        let runtime =
            AutomationRuntime::with_controller_lease(Duration::from_millis(500)).expect("runtime");
        let started = start(&runtime, SLOW_PROGRAM, 30_000);

        std::thread::sleep(Duration::from_millis(1_500));
        let response = poll_once(&runtime, &started.run_id);
        assert_eq!(response.state, AutomationRunState::Cancelled);
        let error = response
            .result
            .expect("terminal result")
            .error
            .expect("lease error");
        assert_eq!(error.name, "ControllerLost");

        // The slot is free again.
        let next = start(&runtime, "true", 5_000);
        assert_eq!(
            wait_for_terminal(&runtime, &next.run_id).state,
            AutomationRunState::Succeeded
        );
    }

    #[test]
    fn polling_keeps_the_lease_alive() {
        let runtime =
            AutomationRuntime::with_controller_lease(Duration::from_millis(500)).expect("runtime");
        let started = start(&runtime, SLOW_PROGRAM, 30_000);

        let until = Instant::now() + Duration::from_millis(1_500);
        while Instant::now() < until {
            assert_eq!(
                poll_once(&runtime, &started.run_id).state,
                AutomationRunState::Running
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        runtime
            .cancel(AutomationCancelArgs {
                run_id: started.run_id.clone(),
                reason: None,
            })
            .expect("cancel run");
        let response = wait_for_terminal(&runtime, &started.run_id);
        assert_eq!(response.state, AutomationRunState::Cancelled);
        assert!(response.result.expect("result").error.is_none());
    }

    #[test]
    fn profile_teardown_holds_the_slot_until_the_app_is_back() {
        use super::super::profile::AutomationProfile;
        static RELEASE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        fn slow_teardown(_: &AutomationProfile) -> Result<(), String> {
            while !RELEASE.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(())
        }
        let runtime = AutomationRuntime::with_options(
            CONTROLLER_LEASE,
            slow_teardown,
            super::super::profile::DEFAULT_SPAWN,
        )
        .expect("runtime");
        let base = std::env::temp_dir().join(format!(
            "lingxia-automation-barrier-{}",
            uuid::Uuid::new_v4()
        ));
        let profile = lxapp::data_profile::RunProfile::create(&base).expect("profile");
        let profile_dir = profile.dir().to_path_buf();
        let started = runtime
            .start(AutomationStartArgs {
                source: "true".to_string(),
                source_name: None,
                timeout_ms: Some(5_000),
                args: HashMap::new(),
                control: HashMap::new(),
                profile: Some(AutomationProfile {
                    appid: "app.lingxia.barrier".to_string(),
                    profile,
                    retain: false,
                }),
            })
            .expect("start isolated run");

        // The program finishes at once; its teardown does not.
        let deadline = Instant::now() + Duration::from_secs(5);
        while runtime
            .find_run(&started.run_id)
            .is_ok_and(|run| run.accepting())
        {
            assert!(Instant::now() < deadline, "program did not finish");
            std::thread::sleep(Duration::from_millis(10));
        }
        let finishing = poll_once(&runtime, &started.run_id);
        assert_eq!(
            finishing.state,
            AutomationRunState::Running,
            "the ending is reported only after the teardown"
        );
        assert!(finishing.result.is_none());
        let refused = runtime
            .start(AutomationStartArgs {
                source: "true".to_string(),
                source_name: None,
                timeout_ms: Some(5_000),
                args: HashMap::new(),
                control: HashMap::new(),
                profile: None,
            })
            .expect_err("the slot is held during teardown");
        assert!(refused.contains("automation_run_in_progress"));
        assert_eq!(
            runtime.active().expect("still active").run_id,
            started.run_id
        );

        RELEASE.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(
            wait_for_terminal(&runtime, &started.run_id).state,
            AutomationRunState::Succeeded
        );
        assert!(!profile_dir.exists(), "an unretained profile is deleted");
        let next = start(&runtime, "true", 5_000);
        assert_eq!(
            wait_for_terminal(&runtime, &next.run_id).state,
            AutomationRunState::Succeeded
        );
        let _ = std::fs::remove_dir_all(base);
    }

    fn isolated_start(runtime: &AutomationRuntime, appid: &str) -> (std::path::PathBuf, String) {
        use super::super::profile::AutomationProfile;
        let base = std::env::temp_dir().join(format!(
            "lingxia-automation-teardown-{}",
            uuid::Uuid::new_v4()
        ));
        let profile = lxapp::data_profile::RunProfile::create(&base).expect("profile");
        let started = runtime
            .start(AutomationStartArgs {
                source: "true".to_string(),
                source_name: None,
                timeout_ms: Some(5_000),
                args: HashMap::new(),
                control: HashMap::new(),
                profile: Some(AutomationProfile {
                    appid: appid.to_string(),
                    profile,
                    retain: false,
                }),
            })
            .expect("start isolated run");
        (base, started.run_id)
    }

    #[test]
    fn a_failed_teardown_fails_the_run_and_admits_no_run_until_the_app_is_back() {
        use super::super::profile::AutomationProfile;
        static RECOVERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        fn teardown(_: &AutomationProfile) -> Result<(), String> {
            if RECOVERED.load(std::sync::atomic::Ordering::SeqCst) {
                Ok(())
            } else {
                Err("timed out waiting for app.lingxia.teardown to close".to_string())
            }
        }
        let runtime = AutomationRuntime::with_options(
            CONTROLLER_LEASE,
            teardown,
            super::super::profile::DEFAULT_SPAWN,
        )
        .expect("runtime");
        let (base, run_id) = isolated_start(&runtime, "app.lingxia.teardown");
        let finished = wait_for_terminal(&runtime, &run_id);
        assert_eq!(finished.state, AutomationRunState::InternalError);
        let error = finished
            .result
            .expect("result")
            .error
            .expect("teardown error");
        assert_eq!(error.name, "ProfileTeardownError");
        assert!(error.message.contains("to close"), "{}", error.message);
        assert!(runtime.active().is_none(), "the slot itself is free");

        let refused = runtime
            .start_with_profile(
                AutomationStartArgs {
                    source: "true".to_string(),
                    source_name: None,
                    timeout_ms: Some(5_000),
                    args: HashMap::new(),
                    control: HashMap::new(),
                    profile: None,
                },
                || panic!("a refused run must not prepare a profile"),
                |_| {},
            )
            .expect_err("no run while the app may still use the profile");
        assert!(
            refused.starts_with("automation_profile_unrecovered"),
            "{refused}"
        );

        RECOVERED.store(true, std::sync::atomic::Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(5);
        let next = loop {
            match runtime.start(AutomationStartArgs {
                source: "true".to_string(),
                source_name: None,
                timeout_ms: Some(5_000),
                args: HashMap::new(),
                control: HashMap::new(),
                profile: None,
            }) {
                Ok(next) => break next,
                Err(err) => {
                    assert!(err.starts_with("automation_profile_unrecovered"), "{err}");
                    assert!(
                        Instant::now() < deadline,
                        "a successful retry readmits runs"
                    );
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        };
        assert_eq!(
            wait_for_terminal(&runtime, &next.run_id).state,
            AutomationRunState::Succeeded
        );
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn a_teardown_that_cannot_start_fails_the_run() {
        fn no_threads(_: Box<dyn FnOnce() + Send>) -> std::io::Result<()> {
            Err(std::io::Error::other("no threads left"))
        }
        let runtime = AutomationRuntime::with_options(
            CONTROLLER_LEASE,
            super::super::profile::DEFAULT_TEARDOWN,
            no_threads,
        )
        .expect("runtime");
        let (base, run_id) = isolated_start(&runtime, "app.lingxia.no-threads");
        let finished = wait_for_terminal(&runtime, &run_id);
        assert_eq!(finished.state, AutomationRunState::InternalError);
        let error = finished
            .result
            .expect("result")
            .error
            .expect("teardown error");
        assert!(
            error.message.contains("could not start: no threads left"),
            "{}",
            error.message
        );
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn the_host_opens_closes_and_revokes_attempts() {
        let runtime = AutomationRuntime::new().expect("automation runtime");
        let source = r#"
(async () => {
  const host = globalThis.__LINGXIA_AUTOMATION_HOST__;
  const message = (fn) => { try { fn(); return "ok"; } catch (error) { return String(error.message); } };
  await host.owedFramesPresented();
  const first = host.beginAttempt();
  const twice = message(() => host.beginAttempt());
  const swept = await host.endAttempt(first);
  let again = "ok";
  try { await host.endAttempt(first); } catch (error) { again = String(error.message); }
  const second = host.beginAttempt();
  const revoked = await host.revoke("abandoned");
  const after = message(() => host.beginAttempt());
  return { first, second, twice, swept, again, revoked, after, now: host.pageEventsNow() };
})()
"#;
        let started = start(&runtime, source, 5_000);
        let response = wait_for_terminal(&runtime, &started.run_id);
        assert_eq!(
            response.state,
            AutomationRunState::Succeeded,
            "{response:?}"
        );
        let output = response.result.expect("result").output.expect("output");
        assert_eq!(output["first"], 1);
        assert_eq!(output["second"], 2);
        assert!(output["now"].is_number(), "{output}");
        assert!(output["twice"].as_str().unwrap().contains("still open"));
        let none = serde_json::json!({ "routes": 0, "scenarios": 0, "clocks": 0, "droppedTimers": 0, "dialogs": 0, "environments": 0, "sensors": 0, "systemAnswers": 0 });
        assert_eq!(output["swept"], none);
        assert!(output["again"].as_str().unwrap().contains("is not open"));
        assert_eq!(output["revoked"], none);
        assert!(
            output["after"]
                .as_str()
                .unwrap()
                .contains("revoked: abandoned")
        );
    }

    #[test]
    fn an_attempt_end_clears_the_page_environment_it_pinned() {
        use crate::view_env::tests::{DARK, pin, sent, serial};
        let _serial = serial();
        let runtime = AutomationRuntime::new().expect("automation runtime");
        let source = r#"
(async () => {
  const host = globalThis.__LINGXIA_AUTOMATION_HOST__;
  const attempt = host.beginAttempt();
  await new Promise((resolve) => setTimeout(resolve, 500));
  return await host.endAttempt(attempt);
})()
"#;
        let started = start(&runtime, source, 5_000);
        let page = pin(&started.run_id, Some(1), "env-manager-attempt");
        let response = wait_for_terminal(&runtime, &started.run_id);
        let swept = response.result.expect("result").output.expect("output");
        assert_eq!(swept["environments"], 1, "{swept}");
        assert_eq!(sent(&page), vec![Some(DARK), None]);
    }

    #[test]
    fn a_mock_control_other_than_all_or_none_is_refused() {
        let runtime = AutomationRuntime::new().expect("automation runtime");
        let refused = runtime
            .start(AutomationStartArgs {
                source: SLOW_PROGRAM.to_string(),
                source_name: Some("fixture.ts".to_string()),
                timeout_ms: Some(30_000),
                args: HashMap::new(),
                control: HashMap::from([("mock".to_string(), "some".to_string())]),
                profile: None,
            })
            .expect_err("an unknown mock mode is refused");
        assert_eq!(refused, "E_INVALID_ARG: mock 'some' is not all or none");
    }

    #[test]
    fn a_run_shows_its_locale_and_a_cancelled_run_puts_the_saved_preference_back() {
        let runtime = AutomationRuntime::new().expect("automation runtime");
        let saved = lxapp::display_language_state().preference;
        let mut args = AutomationStartArgs {
            source: SLOW_PROGRAM.to_string(),
            source_name: Some("fixture.ts".to_string()),
            timeout_ms: Some(30_000),
            args: HashMap::new(),
            control: HashMap::from([("locale".to_string(), "not a tag!".to_string())]),
            profile: None,
        };
        let refused = runtime
            .start(args.clone())
            .expect_err("a bad locale is refused");
        assert!(refused.starts_with("E_INVALID_ARG: locale"), "{refused}");

        args.control
            .insert("locale".to_string(), "ja-JP".to_string());
        let started = runtime.start(args).expect("start automation run");
        let during = lxapp::display_language_state();
        assert_eq!(during.preference.as_str(), "ja-JP");
        assert_eq!(during.effective.as_str(), "ja-JP");
        runtime
            .cancel(AutomationCancelArgs {
                run_id: started.run_id.clone(),
                reason: Some("interrupted by test".to_string()),
            })
            .expect("cancel run");
        assert_eq!(
            wait_for_terminal(&runtime, &started.run_id).state,
            AutomationRunState::Cancelled
        );
        assert_eq!(lxapp::display_language_state().preference, saved);
    }

    #[test]
    fn an_aborted_run_clears_the_page_environments_it_pinned() {
        use crate::view_env::tests::{pin, serial, wait_cleared};
        let _serial = serial();
        let runtime = AutomationRuntime::new().expect("automation runtime");
        let started = start(&runtime, SLOW_PROGRAM, 30_000);
        let page = pin(&started.run_id, None, "env-manager-abort");
        runtime
            .cancel(AutomationCancelArgs {
                run_id: started.run_id.clone(),
                reason: Some("aborted by test".to_string()),
            })
            .expect("cancel run");
        assert_eq!(
            wait_for_terminal(&runtime, &started.run_id).state,
            AutomationRunState::Cancelled
        );
        wait_cleared(&page);
    }

    #[test]
    fn a_lost_controller_clears_the_page_environments_its_run_pinned() {
        use crate::view_env::tests::{DARK, pin, sent, serial, wait_cleared};
        let _serial = serial();
        let runtime =
            AutomationRuntime::with_controller_lease(Duration::from_millis(500)).expect("runtime");
        let started = start(&runtime, SLOW_PROGRAM, 30_000);
        let page = pin(&started.run_id, Some(3), "env-manager-lost");
        assert_eq!(sent(&page), vec![Some(DARK)]);
        std::thread::sleep(Duration::from_millis(1_500));
        let error = poll_once(&runtime, &started.run_id)
            .result
            .expect("terminal result")
            .error
            .expect("lease error");
        assert_eq!(error.name, "ControllerLost");
        wait_cleared(&page);
    }

    #[test]
    fn retains_only_the_latest_completed_runs() {
        let runtime = AutomationRuntime::new().expect("automation runtime");
        let mut run_ids = Vec::new();
        for value in 0..=COMPLETED_RETAINED {
            let started = start(&runtime, &value.to_string(), 5_000);
            wait_for_terminal(&runtime, &started.run_id);
            run_ids.push(started.run_id);
        }

        let final_run = start(&runtime, "true", 5_000);
        wait_for_terminal(&runtime, &final_run.run_id);
        let error = runtime
            .poll(AutomationPollArgs {
                run_id: run_ids[0].clone(),
                after_seq: 0,
            })
            .expect_err("oldest completed run must be evicted");
        assert!(error.contains("unknown automation run"));
    }
}
