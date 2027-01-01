//! Per-run shared state: the state machine, event buffer, and limits.
//!
//! A run is `running` until its program ends, then `finishing` while its
//! side effects run outside the state lock (network and clock scopes
//! cleared, the app returned to its own data), and only then terminal. Every
//! reader — `poll`, slot admission, retention, `export` of a retained
//! profile — sees the same state, so none can observe an ending whose
//! teardown has not run.

use super::authority::RunAuthority;
use super::profile::{AutomationProfile, Quarantine, RunProfileSlot, SpawnFn, TeardownFn};
use super::protocol::*;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;

const LOG_RING_CAP: usize = 200;

/// State shared between host callers and the run task on the automation
/// worker. All mutation happens under one mutex; JS-side callbacks
/// only take it for short, non-blocking sections.
pub(crate) struct RunShared {
    pub run_id: String,
    pub started_at: Instant,
    pub timeout: Duration,
    cancel_tx: watch::Sender<bool>,
    /// Set by the manager just before it fires the engine interrupt for this
    /// run (deadline watchdog or cancel). The worker task uses it to
    /// distinguish an interrupt-induced abort from a genuine thrown error,
    /// deterministically rather than by racing the clock.
    preemption_requested: AtomicBool,
    /// Last time the controller asked about this run (start, poll, cancel).
    last_contact: Mutex<Instant>,
    /// Terminal error recorded by a manager-initiated cancellation, so the
    /// cancelled result says why nobody asked for it.
    cancel_error: Mutex<Option<AutomationRunError>>,
    inner: Arc<Mutex<RunInner>>,
    log_ring: Mutex<VecDeque<String>>,
    /// The isolated profile this run owns, if any, and its teardown.
    profile: Arc<RunProfileSlot>,
    companion_owner_touched: AtomicBool,
    teardown: TeardownFn,
    spawn: SpawnFn,
    quarantine: Arc<Quarantine>,
    /// Spec attempts and revocation of the run's context.
    pub(crate) authority: Arc<RunAuthority>,
    /// Time the deadline stands or stood still: the spec waits on work that is not its own.
    paused: Mutex<Paused>,
}

#[derive(Default)]
struct Paused {
    /// Ended pauses.
    done: Duration,
    /// Start of the running pause, if one is.
    since: Option<Instant>,
    depth: u32,
}

impl Paused {
    fn total(&self) -> Duration {
        self.done + self.since.map_or(Duration::ZERO, |since| since.elapsed())
    }
}

/// A pause of the run's deadline; it resumes when this drops.
pub(crate) struct DeadlinePause {
    run: std::sync::Weak<RunShared>,
}

impl Drop for DeadlinePause {
    fn drop(&mut self) {
        let Some(run) = self.run.upgrade() else {
            return;
        };
        let mut paused = run.paused.lock().unwrap_or_else(|err| err.into_inner());
        paused.depth = paused.depth.saturating_sub(1);
        if paused.depth == 0
            && let Some(since) = paused.since.take()
        {
            paused.done += since.elapsed();
        }
    }
}

/// How the program ended, held while the run finishes.
struct Ending {
    state: AutomationRunState,
    error: Option<AutomationRunError>,
    output: Option<serde_json::Value>,
    duration_ms: u64,
}

struct RunInner {
    /// `Running` until the run is completely finished.
    state: AutomationRunState,
    /// Set once the program ended; the run is finishing until `state` turns
    /// terminal.
    ending: Option<Ending>,
    events: Vec<AutomationEvent>,
    next_seq: u64,
    /// Approximate bytes of retained, undelivered non-artifact events.
    retained_event_bytes: usize,
    truncation_warned: bool,
    /// Decoded bytes of artifacts the client has not acked yet, by event seq.
    unacked_attachments: HashMap<u64, usize>,
    unacked_attachment_bytes: usize,
    attachment_names: HashSet<String>,
    result: Option<AutomationRunResult>,
    completed_at: Option<Instant>,
    /// The page-event recording this run armed.
    page_events: u64,
    /// Last `poll`, so a caller can tell a run someone is still reading from
    /// one whose client is gone.
    last_poll_at: Option<Instant>,
}

impl RunShared {
    pub fn new(run_id: String, timeout: Duration) -> Self {
        let (cancel_tx, _) = watch::channel(false);
        Self {
            run_id,
            started_at: Instant::now(),
            timeout,
            cancel_tx,
            preemption_requested: AtomicBool::new(false),
            last_contact: Mutex::new(Instant::now()),
            cancel_error: Mutex::new(None),
            log_ring: Mutex::new(VecDeque::new()),
            profile: Arc::new(RunProfileSlot::new(None)),
            companion_owner_touched: AtomicBool::new(false),
            teardown: super::profile::DEFAULT_TEARDOWN,
            spawn: super::profile::DEFAULT_SPAWN,
            quarantine: Arc::default(),
            authority: Arc::default(),
            paused: Mutex::new(Paused::default()),
            inner: Arc::new(Mutex::new(RunInner {
                state: AutomationRunState::Running,
                ending: None,
                events: Vec::new(),
                next_seq: 1,
                retained_event_bytes: 0,
                truncation_warned: false,
                unacked_attachments: HashMap::new(),
                unacked_attachment_bytes: 0,
                attachment_names: HashSet::new(),
                result: None,
                completed_at: None,
                page_events: lxapp::automation::page_events::arm(),
                last_poll_at: None,
            })),
        }
    }

    /// Give the run the isolated profile its target app runs on, how to
    /// return the app to its own data, and where a profile that could not be
    /// returned is kept aside.
    pub fn with_profile(
        mut self,
        profile: Option<AutomationProfile>,
        teardown: TeardownFn,
        spawn: SpawnFn,
        quarantine: Arc<Quarantine>,
    ) -> Self {
        self.profile = Arc::new(RunProfileSlot::new(profile));
        self.teardown = teardown;
        self.spawn = spawn;
        self.quarantine = quarantine;
        self
    }

    pub fn profile(&self) -> Option<&AutomationProfile> {
        self.profile.profile()
    }

    pub(crate) fn mark_companion_owner_touched(&self) {
        self.companion_owner_touched.store(true, Ordering::SeqCst);
    }

    fn profile_finish(&self) -> ProfileFinish {
        ProfileFinish {
            profile: self.profile.clone(),
            inner: self.inner.clone(),
            run_id: self.run_id.clone(),
            teardown: self.teardown,
            spawn: self.spawn,
            quarantine: self.quarantine.clone(),
        }
    }

    /// `Running` until the run completely finished, teardown included.
    pub fn state(&self) -> AutomationRunState {
        self.inner.lock().unwrap().state
    }

    /// The program still runs: it may emit, attach and install.
    pub fn accepting(&self) -> bool {
        let inner = self.inner.lock().unwrap();
        inner.ending.is_none() && !inner.state.is_terminal()
    }

    pub fn completed_at(&self) -> Option<Instant> {
        self.inner.lock().unwrap().completed_at
    }

    /// Deadline left for JS evaluation, measured from the slot claim, less
    /// the time it stood paused.
    pub fn remaining(&self) -> Duration {
        let paused = self
            .paused
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .total();
        (self.timeout + paused).saturating_sub(self.started_at.elapsed())
    }

    /// Stop the deadline until the returned guard drops. Pauses may overlap.
    #[cfg_attr(not(feature = "system-answer"), allow(dead_code))]
    pub(crate) fn pause_deadline(self: &Arc<Self>) -> DeadlinePause {
        let mut paused = self.paused.lock().unwrap_or_else(|err| err.into_inner());
        if paused.depth == 0 {
            paused.since = Some(Instant::now());
        }
        paused.depth += 1;
        DeadlinePause {
            run: Arc::downgrade(self),
        }
    }

    pub fn cancel_requested(&self) -> bool {
        *self.cancel_tx.borrow()
    }

    pub fn request_cancel(&self) {
        // `start` publishes the run before the worker subscribes. Preserve an
        // early cancellation even while the channel has no receivers yet.
        self.cancel_tx.send_replace(true);
    }

    /// Cancel on the manager's behalf, recording why for the terminal result.
    pub fn request_cancel_with_error(&self, error: AutomationRunError) {
        self.cancel_error.lock().unwrap().get_or_insert(error);
        self.request_cancel();
    }

    pub fn take_cancel_error(&self) -> Option<AutomationRunError> {
        self.cancel_error.lock().unwrap().take()
    }

    /// Record controller contact; the run's lease restarts from now.
    pub fn touch(&self) {
        *self.last_contact.lock().unwrap() = Instant::now();
    }

    /// Time since the controller last asked about this run.
    pub fn idle_for(&self) -> Duration {
        self.last_contact.lock().unwrap().elapsed()
    }

    pub fn cancel_receiver(&self) -> watch::Receiver<bool> {
        self.cancel_tx.subscribe()
    }

    /// Mark that the manager is about to (or did) fire the engine interrupt
    /// for this run.
    pub fn request_preemption(&self) {
        self.preemption_requested.store(true, Ordering::SeqCst);
    }

    pub fn preemption_requested(&self) -> bool {
        self.preemption_requested.load(Ordering::SeqCst)
    }

    pub fn push_console(&self, level: &str, message: String) {
        let mut inner = self.inner.lock().unwrap();
        if !inner.accepting() {
            return;
        }
        let mut message = message;
        if message.len() > MAX_CONSOLE_EVENT_BYTES {
            truncate_utf8(&mut message, MAX_CONSOLE_EVENT_BYTES);
            message.push_str("… [truncated]");
        }
        let line = format!("[{level}] {message}");
        let payload = AutomationEventPayload::Console {
            level: level.to_string(),
            message,
        };
        inner.push_retained_event(payload);
        inner.evict_if_needed();
        drop(inner);
        let mut ring = self.log_ring.lock().unwrap();
        if ring.len() == LOG_RING_CAP {
            ring.pop_front();
        }
        ring.push_back(line);
    }

    pub fn log_ring_text(&self) -> String {
        self.log_ring
            .lock()
            .unwrap()
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn push_event(&self, value: serde_json::Value) {
        let mut inner = self.inner.lock().unwrap();
        if !inner.accepting() {
            return;
        }
        inner.push_retained_event(AutomationEventPayload::Event { value });
        inner.evict_if_needed();
    }

    /// Validate and store one artifact. `Err` carries a JS-facing message.
    pub fn push_artifact(
        &self,
        name: &str,
        mime_type: &str,
        base64: String,
        decoded_len: usize,
    ) -> Result<(), String> {
        let name = validate_attachment_name(name)?;
        if mime_type.is_empty() || mime_type.len() > 255 {
            return Err("attachment mimeType must be 1-255 characters".to_string());
        }
        let mut inner = self.inner.lock().unwrap();
        if !inner.accepting() {
            return Err("automation run is no longer active".to_string());
        }
        if decoded_len > MAX_ATTACHMENT_BYTES {
            return Err(format!(
                "attachment '{name}' is {decoded_len} bytes; the limit is {MAX_ATTACHMENT_BYTES}"
            ));
        }
        let unacked = inner
            .unacked_attachment_bytes
            .checked_add(decoded_len)
            .ok_or_else(|| "attachment size overflow".to_string())?;
        if unacked > MAX_UNACKED_ATTACHMENT_BYTES {
            return Err(format!(
                "attachment '{name}' would hold more than {MAX_UNACKED_ATTACHMENT_BYTES} bytes \
                 the client has not collected yet"
            ));
        }
        if !inner.attachment_names.insert(name.clone()) {
            return Err(format!("duplicate attachment name '{name}'"));
        }
        inner.unacked_attachment_bytes = unacked;
        let seq = inner.next_seq;
        inner.unacked_attachments.insert(seq, decoded_len);
        inner.push_event(AutomationEventPayload::Artifact {
            name,
            mime_type: mime_type.to_string(),
            base64,
        });
        Ok(())
    }

    /// Record how the program ended and finish the run, exactly once; later
    /// calls are ignored so a watchdog and the worker task can race safely.
    /// The run turns terminal only once its teardown completed: a teardown
    /// that failed makes it a failure.
    pub fn finalize(
        &self,
        state: AutomationRunState,
        error: Option<AutomationRunError>,
        output: Option<serde_json::Value>,
    ) -> bool {
        debug_assert!(state.is_terminal());
        {
            let mut inner = self.inner.lock().unwrap();
            if !inner.accepting() {
                return false;
            }
            inner.ending = Some(Ending {
                state,
                error,
                output,
                duration_ms: self.started_at.elapsed().as_millis() as u64,
            });
        }
        // Outside the state lock: route installation takes the route table
        // lock before reading run state.
        crate::network::clear_run(&self.run_id);
        crate::clock::clear_run(&self.run_id);
        crate::dialogs::clear_run(&self.run_id);
        crate::view_env::clear_run(&self.run_id);
        crate::language::clear_run(&self.run_id);
        #[cfg(feature = "system-answer")]
        crate::sensors::clear_run(&self.run_id);
        #[cfg(feature = "system-answer")]
        crate::system::shown::clear_run(&self.run_id);
        if !self.companion_owner_touched.load(Ordering::SeqCst) {
            self.profile_finish().run(Ok(()));
            return true;
        }
        let job = self.profile_finish();
        let started = std::thread::Builder::new()
            .name("lingxia-test-companion-clear".to_string())
            .spawn(move || {
                let cleanup = clear_companion_owner(&job.run_id);
                job.run(cleanup);
            });
        if started.is_err() {
            self.profile_finish()
                .run(Err("companion cleanup could not start".into()));
        }
        true
    }

    /// Events after `after_seq`; delivering also releases everything at or
    /// below it (the client acknowledged them by asking for later ones).
    /// Time since the last `poll`; `None` when nobody has polled.
    pub fn since_last_poll(&self) -> Option<Duration> {
        self.inner
            .lock()
            .unwrap()
            .last_poll_at
            .map(|at| at.elapsed())
    }

    pub fn poll(&self, after_seq: u64) -> AutomationPollResponse {
        // A finishing run polls as running: its ending is reported only once
        // the app is back on its own data, so a client that exports or starts
        // the next run never races the teardown.
        let mut inner = self.inner.lock().unwrap();
        inner.last_poll_at = Some(Instant::now());
        let mut released = 0usize;
        let mut acked = Vec::new();
        inner.events.retain(|event| {
            let keep = event.seq > after_seq;
            if !keep {
                released += retained_event_size(&event.payload);
                if matches!(event.payload, AutomationEventPayload::Artifact { .. }) {
                    acked.push(event.seq);
                }
            }
            keep
        });
        inner.retained_event_bytes = inner.retained_event_bytes.saturating_sub(released);
        for seq in acked {
            let len = inner.unacked_attachments.remove(&seq).unwrap_or(0);
            inner.unacked_attachment_bytes = inner.unacked_attachment_bytes.saturating_sub(len);
        }

        let mut event_bytes = 0usize;
        let events = inner
            .events
            .iter()
            .take_while(|event| {
                let size = serialized_event_size(event);
                if event_bytes > 0 && event_bytes.saturating_add(size) > MAX_POLL_EVENT_BYTES {
                    return false;
                }
                event_bytes = event_bytes.saturating_add(size);
                true
            })
            .cloned()
            .collect();

        let state = inner.state;
        AutomationPollResponse {
            run_id: self.run_id.clone(),
            state,
            next_seq: inner.next_seq,
            events,
            result: if state.is_terminal() {
                inner.result.clone()
            } else {
                None
            },
        }
    }
}

/// Profile teardown, detached from the run so it can start once the
/// companion cleanup outcome is known.
struct ProfileFinish {
    profile: Arc<RunProfileSlot>,
    inner: Arc<Mutex<RunInner>>,
    run_id: String,
    teardown: TeardownFn,
    spawn: SpawnFn,
    quarantine: Arc<Quarantine>,
}

impl ProfileFinish {
    fn run(self, cleanup: Result<(), String>) {
        let inner = self.inner;
        self.profile.begin_teardown(
            &self.run_id,
            self.teardown,
            self.spawn,
            &self.quarantine,
            Box::new(move |teardown| complete(&inner, teardown, cleanup)),
        );
    }
}

fn clear_companion_owner(run_id: &str) -> Result<(), String> {
    if crate::network::companion::upstream().is_none() {
        return Err("the dev session connection ended before cleanup was confirmed".to_string());
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| format!("companion cleanup runtime: {err}"))?;
    // The timer must be created inside the runtime it runs on.
    runtime
        .block_on(async {
            tokio::time::timeout(
                Duration::from_secs(20),
                crate::network::clear_test_owner(run_id),
            )
            .await
        })
        .map_err(|_| "companion owner cleanup timed out".to_string())?
}

/// The teardown finished: publish the ending, made a failure when the
/// companion or the app's own data could not be restored.
fn complete(inner: &Mutex<RunInner>, teardown: Result<(), String>, cleanup: Result<(), String>) {
    let mut inner = inner.lock().unwrap_or_else(|err| err.into_inner());
    let Some(ending) = inner.ending.take() else {
        return;
    };
    let mut state = ending.state;
    let mut error = ending.error;
    if let Err(message) = cleanup {
        let cleanup_error = AutomationRunError {
            name: "CompanionCleanupError".to_string(),
            message: format!("the test companion owner was not confirmed clear: {message}"),
            stack: None,
            causes: Vec::new(),
        };
        match &mut error {
            Some(error) => error.causes.push(cleanup_error),
            None => error = Some(cleanup_error),
        }
        if state == AutomationRunState::Succeeded {
            state = AutomationRunState::InternalError;
        }
    }
    if let Err(message) = teardown {
        let teardown_error = AutomationRunError {
            name: "ProfileTeardownError".to_string(),
            message: format!(
                "the run's app could not be returned to its own data: {message}; its test profile \
                 is kept aside and new runs wait until returning it succeeds"
            ),
            stack: None,
            causes: Vec::new(),
        };
        match &mut error {
            Some(error) => error.causes.push(teardown_error),
            None => error = Some(teardown_error),
        }
        if state == AutomationRunState::Succeeded {
            state = AutomationRunState::InternalError;
        }
    }
    inner.state = state;
    inner.completed_at = Some(Instant::now());
    lxapp::automation::page_events::disarm(inner.page_events);
    inner.result = Some(AutomationRunResult {
        duration_ms: ending.duration_ms,
        error,
        output: ending.output,
    });
}

impl RunInner {
    fn accepting(&self) -> bool {
        self.ending.is_none() && !self.state.is_terminal()
    }

    fn push_event(&mut self, payload: AutomationEventPayload) {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.events.push(AutomationEvent { seq, payload });
    }

    fn push_retained_event(&mut self, payload: AutomationEventPayload) {
        self.retained_event_bytes = self
            .retained_event_bytes
            .saturating_add(retained_event_size(&payload));
        self.push_event(payload);
    }

    /// Drop the oldest undelivered non-artifact events once the retained cap
    /// is exceeded; warn once per run. Attachments have separate limits.
    fn evict_if_needed(&mut self) {
        if self.retained_event_bytes <= MAX_RETAINED_EVENT_BYTES {
            return;
        }
        let mut to_release = self.retained_event_bytes - MAX_RETAINED_EVENT_BYTES;
        self.events.retain(|event| {
            if to_release == 0 {
                return true;
            }
            let size = retained_event_size(&event.payload);
            if size == 0 {
                true
            } else {
                to_release = to_release.saturating_sub(size);
                self.retained_event_bytes = self.retained_event_bytes.saturating_sub(size);
                false
            }
        });
        if !self.truncation_warned {
            self.truncation_warned = true;
            self.push_retained_event(AutomationEventPayload::Console {
                level: "warn".to_string(),
                message: "automation output outpaced the client; oldest events were dropped"
                    .to_string(),
            });
        }
    }
}

fn retained_event_size(payload: &AutomationEventPayload) -> usize {
    match payload {
        AutomationEventPayload::Artifact { .. } => 0,
        AutomationEventPayload::Console { level, message } => level.len() + message.len() + 32,
        AutomationEventPayload::Event { value } => value.to_string().len() + 32,
    }
}

fn serialized_event_size(event: &AutomationEvent) -> usize {
    serde_json::to_vec(event).map_or(0, |encoded| encoded.len())
}

fn truncate_utf8(value: &mut String, max_len: usize) {
    let mut cut = max_len;
    while cut > 0 && !value.is_char_boundary(cut) {
        cut -= 1;
    }
    value.truncate(cut);
}

/// Attachment names must be normalized relative paths that stay below the
/// output directory: no absolute paths, no `..`, no platform prefixes.
fn validate_attachment_name(name: &str) -> Result<String, String> {
    if name.is_empty() || name.len() > 512 {
        return Err("attachment name must be 1-512 characters".to_string());
    }
    let normalized = name.replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains(':') {
        return Err(format!("attachment name '{name}' must be a relative path"));
    }
    for segment in normalized.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(format!(
                "attachment name '{name}' must not contain empty, '.' or '..' segments"
            ));
        }
    }
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs on a plain thread, as at run end: no ambient Tokio runtime.
    #[test]
    fn companion_cleanup_runs_without_an_ambient_runtime() {
        use crate::network::companion::{Upstream, set_upstream};
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let upstream: Upstream = Arc::new(move |method: &str, _| {
            log.lock().unwrap().push(method.to_string());
            Box::pin(async { Ok(serde_json::json!({})) })
        });
        set_upstream(Some(upstream));
        let result = std::thread::spawn(|| clear_companion_owner("run-cleanup"))
            .join()
            .expect("cleanup must not panic");
        set_upstream(None);
        assert_eq!(result, Ok(()));
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    fn shared() -> RunShared {
        RunShared::new("run".into(), Duration::from_secs(60))
    }

    fn temp_profile(retain: bool) -> (std::path::PathBuf, AutomationProfile) {
        let base =
            std::env::temp_dir().join(format!("lingxia-automation-run-{}", uuid::Uuid::new_v4()));
        let profile = lxapp::data_profile::RunProfile::create(&base).unwrap();
        (
            base,
            AutomationProfile {
                appid: "app.lingxia.finishing".to_string(),
                profile,
                retain,
            },
        )
    }

    fn wait_terminal(run: &RunShared) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !run.state().is_terminal() {
            assert!(Instant::now() < deadline, "the run did not finish");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_finishing_run_polls_as_running_until_its_teardown_completed() {
        use super::super::profile::{DEFAULT_SPAWN, discard_retained, export_retained};
        use std::sync::atomic::{AtomicBool, Ordering};
        static RELEASE: AtomicBool = AtomicBool::new(false);
        fn gated(_: &AutomationProfile) -> Result<(), String> {
            while !RELEASE.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(())
        }
        let (base, profile) = temp_profile(true);
        let run = RunShared::new("run-finishing".into(), Duration::from_secs(60)).with_profile(
            Some(profile),
            gated,
            DEFAULT_SPAWN,
            Arc::default(),
        );
        run.push_console("info", "before".into());
        assert!(run.finalize(
            AutomationRunState::Succeeded,
            None,
            Some(serde_json::json!({ "ok": true }))
        ));

        // The program ended: nothing more is taken, but the ending is not
        // published while the teardown runs.
        assert!(!run.accepting());
        run.push_console("info", "after".into());
        let finishing = run.poll(0);
        assert_eq!(finishing.state, AutomationRunState::Running);
        assert!(finishing.result.is_none());
        assert_eq!(finishing.events.len(), 1);
        assert_eq!(run.state(), AutomationRunState::Running);
        assert!(run.completed_at().is_none(), "retention starts at the end");
        assert!(
            export_retained("run-finishing").is_err(),
            "nothing retained yet"
        );
        assert!(
            !run.finalize(AutomationRunState::Failed, None, None),
            "one ending"
        );

        RELEASE.store(true, Ordering::SeqCst);
        wait_terminal(&run);
        let done = run.poll(1);
        assert_eq!(done.state, AutomationRunState::Succeeded);
        assert_eq!(
            done.result.expect("result").output,
            Some(serde_json::json!({ "ok": true }))
        );
        assert!(
            export_retained("run-finishing").is_ok(),
            "retained before the end"
        );
        assert!(discard_retained("run-finishing"));
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn a_failed_teardown_ends_the_run_as_a_failure() {
        use super::super::profile::DEFAULT_SPAWN;
        fn failing(_: &AutomationProfile) -> Result<(), String> {
            Err("reopen failed".to_string())
        }
        for (state, error) in [
            (AutomationRunState::Succeeded, None),
            (
                AutomationRunState::Failed,
                Some(AutomationRunError {
                    name: "Error".into(),
                    message: "spec failed".into(),
                    stack: None,
                    causes: Vec::new(),
                }),
            ),
        ] {
            let (base, profile) = temp_profile(false);
            let run = RunShared::new("run-teardown-failed".into(), Duration::from_secs(60))
                .with_profile(Some(profile), failing, DEFAULT_SPAWN, Arc::default());
            let had_error = error.is_some();
            run.finalize(state, error, None);
            wait_terminal(&run);
            let result = run.poll(0).result.expect("result");
            let error = result.error.expect("an error");
            if had_error {
                assert_eq!(
                    run.state(),
                    AutomationRunState::Failed,
                    "the program's verdict stays"
                );
                assert_eq!(error.message, "spec failed");
                assert_eq!(error.causes[0].name, "ProfileTeardownError");
            } else {
                assert_eq!(run.state(), AutomationRunState::InternalError);
                assert_eq!(error.name, "ProfileTeardownError");
                assert!(error.message.contains("reopen failed"));
            }
            assert!(
                base.read_dir().unwrap().next().is_some(),
                "the profile is kept"
            );
            let _ = std::fs::remove_dir_all(base);
        }
    }

    #[test]
    fn the_deadline_stands_still_while_paused_and_runs_on_after() {
        let run = Arc::new(RunShared::new(
            "run-paused".into(),
            Duration::from_millis(80),
        ));
        let pause = run.pause_deadline();
        std::thread::sleep(Duration::from_millis(120));
        assert!(
            !run.remaining().is_zero(),
            "a wait longer than the deadline does not end the run"
        );
        drop(pause);
        let left = run.remaining();
        assert!(left > Duration::ZERO && left <= Duration::from_millis(80));
        std::thread::sleep(Duration::from_millis(100));
        assert!(
            run.remaining().is_zero(),
            "the deadline runs on once the pause ends"
        );
    }

    #[test]
    fn finalize_is_single_shot() {
        let run = shared();
        assert!(run.finalize(AutomationRunState::Succeeded, None, None));
        assert!(!run.finalize(AutomationRunState::Failed, None, None));
        assert_eq!(run.state(), AutomationRunState::Succeeded);
    }

    #[test]
    fn poll_acks_and_releases_delivered_events() {
        let run = shared();
        run.push_console("info", "one".into());
        run.push_console("info", "two".into());
        let first = run.poll(0);
        assert_eq!(first.events.len(), 2);
        assert_eq!(first.next_seq, 3);
        let second = run.poll(2);
        assert!(second.events.is_empty());
        assert_eq!(run.inner.lock().unwrap().retained_event_bytes, 0);
    }

    #[test]
    fn structured_events_are_ordered_and_acknowledged() {
        let run = shared();
        run.push_event(serde_json::json!({ "type": "started" }));
        run.push_event(serde_json::json!({ "type": "finished" }));

        let first = run.poll(0);
        assert!(matches!(
            &first.events[0].payload,
            AutomationEventPayload::Event { value } if value["type"] == "started"
        ));
        assert!(matches!(
            &first.events[1].payload,
            AutomationEventPayload::Event { value } if value["type"] == "finished"
        ));
        assert!(run.poll(2).events.is_empty());
    }

    #[test]
    fn console_events_are_capped_per_event() {
        let run = shared();
        run.push_console("info", "x".repeat(MAX_CONSOLE_EVENT_BYTES + 10));
        let poll = run.poll(0);
        let AutomationEventPayload::Console { message, .. } = &poll.events[0].payload else {
            panic!("expected console event");
        };
        assert!(message.len() <= MAX_CONSOLE_EVENT_BYTES + "… [truncated]".len());
    }

    #[test]
    fn eviction_drops_oldest_and_warns_once() {
        let run = shared();
        let chunk = "y".repeat(MAX_CONSOLE_EVENT_BYTES);
        for _ in 0..((MAX_RETAINED_EVENT_BYTES / MAX_CONSOLE_EVENT_BYTES) + 4) {
            run.push_console("info", chunk.clone());
        }
        let inner = run.inner.lock().unwrap();
        assert!(inner.retained_event_bytes <= MAX_RETAINED_EVENT_BYTES);
        assert!(inner.truncation_warned);
        let warnings = inner
            .events
            .iter()
            .filter(|event| {
                matches!(&event.payload, AutomationEventPayload::Console { message, .. }
                    if message.contains("outpaced"))
            })
            .count();
        assert_eq!(warnings, 1);
        // The oldest event was evicted; the newest survives.
        assert!(inner.events.first().unwrap().seq > 1);
    }

    #[test]
    fn attachment_limits_and_names() {
        let run = shared();
        assert!(
            run.push_artifact("a.png", "image/png", "AAAA".into(), 3)
                .is_ok()
        );
        assert!(
            run.push_artifact("a.png", "image/png", "AAAA".into(), 3)
                .unwrap_err()
                .contains("duplicate")
        );
        for bad in ["/abs.png", "../up.png", "a/../b.png", "C:\\x.png", ""] {
            assert!(
                run.push_artifact(bad, "image/png", "AAAA".into(), 3)
                    .is_err()
            );
        }
        assert!(
            run.push_artifact(
                "big.bin",
                "application/octet-stream",
                String::new(),
                MAX_ATTACHMENT_BYTES + 1
            )
            .is_err()
        );
        assert!(run.push_artifact("bad", "", "AAAA".into(), 3).is_err());
        // Backslashes normalize to forward slashes.
        assert!(
            run.push_artifact("dir\\nested.png", "image/png", "AAAA".into(), 3)
                .is_ok()
        );
        let poll = run.poll(0);
        assert!(poll.events.iter().any(|event| {
            matches!(&event.payload, AutomationEventPayload::Artifact { name, .. } if name == "dir/nested.png")
        }));
    }

    #[test]
    fn poll_chunks_large_artifacts() {
        let run = shared();
        let base64 = "A".repeat(13 * 1024 * 1024);
        run.push_artifact(
            "one.bin",
            "application/octet-stream",
            base64.clone(),
            9 * 1024 * 1024,
        )
        .unwrap();
        run.push_artifact(
            "two.bin",
            "application/octet-stream",
            base64,
            9 * 1024 * 1024,
        )
        .unwrap();

        let first = run.poll(0);
        assert_eq!(first.events.len(), 1);
        let second = run.poll(first.events[0].seq);
        assert_eq!(second.events.len(), 1);
    }

    #[test]
    fn acked_attachments_stop_counting_toward_the_cap() {
        let run = shared();
        let mib: usize = 1024 * 1024;
        let base64 = "A".repeat(mib.div_ceil(3) * 4);
        let mut after = 0;
        // Far past the cap in total, collected as it goes: never refused, never retained.
        for i in 0..100 {
            run.push_artifact(&format!("shot-{i}.png"), "image/png", base64.clone(), mib)
                .unwrap();
            let poll = run.poll(after);
            after = poll.events.last().map_or(after, |event| event.seq);
        }
        run.poll(after);
        let inner = run.inner.lock().unwrap();
        assert!(inner.events.is_empty());
        assert_eq!(inner.unacked_attachment_bytes, 0);
        assert!(inner.unacked_attachments.is_empty());
    }

    #[test]
    fn uncollected_attachments_are_capped() {
        let run = shared();
        let mib = 1024 * 1024;
        let fits = MAX_UNACKED_ATTACHMENT_BYTES / mib;
        for i in 0..fits {
            run.push_artifact(&format!("shot-{i}.png"), "image/png", String::new(), mib)
                .unwrap();
        }
        let error = run
            .push_artifact("over.png", "image/png", String::new(), mib)
            .unwrap_err();
        assert!(error.contains("not collected"), "{error}");
        // Collecting what is held makes room again.
        let poll = run.poll(0);
        run.poll(poll.events.last().unwrap().seq);
        run.push_artifact("over.png", "image/png", String::new(), mib)
            .unwrap();
    }

    #[test]
    fn terminal_run_rejects_new_output() {
        let run = shared();
        run.finalize(AutomationRunState::Cancelled, None, None);
        run.push_console("info", "late".into());
        assert!(
            run.push_artifact("x.png", "image/png", "AAAA".into(), 3)
                .is_err()
        );
        assert!(run.poll(0).events.is_empty());
    }
}
