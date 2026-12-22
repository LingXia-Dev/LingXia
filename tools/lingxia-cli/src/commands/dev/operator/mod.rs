//! The dialog operator: the dev session's hand on the phone's OS dialogs.
//!
//! The session owns one [`DialogOperator`]. Its backend (an `app_process` on
//! an Android phone) starts on first use and runs while someone holds it: a
//! test run from `ensure` to the run's end, or `lxdev host system` until 60 s
//! after its last verb. The operator never starts from `doctor`, and never
//! builds inside a verb's own wait.
//!
//! Locks: `verbs` serializes every act from admission to publication of its
//! refs; `inner` is the lifecycle and is never held across a device call or a
//! backend stop. A stop goes through the start's [`Handle`], which ends the
//! transport without waiting for the verb in flight.

pub(crate) mod android;
pub(crate) mod drive;
pub(crate) mod frame;
pub(crate) mod harmony;
#[cfg(target_os = "macos")]
pub(crate) mod ios;
pub(crate) mod present;

use lingxia_control_protocol::methods::session::operator::code;
use lingxia_control_protocol::system_dialog::{OperatorDoctor, OperatorState};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

use drive::Primitives;

/// An lxdev holder lets go this long after its last verb, so `uiautomator`
/// and the GPU probes can run without stopping the session.
const LXDEV_IDLE_RELEASE: Duration = Duration::from_secs(60);
/// A start an lxdev verb waits for (the artifact is already built).
const LXDEV_START_WAIT: Duration = Duration::from_secs(20);
const SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(10);
/// HarmonyOS re-proves ownership with ~1.1 s layout dumps around each act.
const ACT_TIMEOUT: Duration = Duration::from_secs(10);
/// A document op: a few provider calls in the operator process.
const DOCUMENT_TIMEOUT: Duration = Duration::from_secs(10);
/// The longest `ensure` waits, whatever the caller asks.
pub(crate) const ENSURE_MAX: Duration = Duration::from_secs(60);

/// A failure with its wire code; rendered `(slug): message` for the CLI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OperatorError {
    pub code: String,
    pub message: String,
}

impl OperatorError {
    pub(crate) fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    /// The exit-code slug; a device code outside the vocabulary is `failed`.
    pub(crate) fn slug(&self) -> &str {
        match code::slug(&self.code) {
            slug @ ("usage" | "not_found" | "ambiguous" | "timeout" | "permission"
            | "unsupported" | "unavailable" | "stale" | "failed") => slug,
            _ => "failed",
        }
    }
}

impl std::fmt::Display for OperatorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "({}): {}", self.slug(), self.message)
    }
}

impl std::error::Error for OperatorError {}

/// The request side of a running backend; one verb at a time holds it.
pub(crate) trait Connection: Send {
    fn call(&mut self, op: &str, args: Value, timeout: Duration) -> Result<Value, OperatorError>;
}

/// The process side of a running backend, usable while a call is in flight.
pub(crate) trait Handle: Send + Sync {
    /// Why the backend is gone, once it is.
    fn exited(&self) -> Option<String>;
    /// End the backend and its transport; a blocked call fails at once. Idempotent.
    fn stop(&self);
}

pub(crate) struct Started {
    pub connection: Box<dyn Connection>,
    pub handle: Arc<dyn Handle>,
}

/// Whether the backend's artifact is there to start from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Preparation {
    Ready,
    Building,
    Failed(String),
}

/// A row of the phone's shared documents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DocumentRow {
    pub id: u64,
    pub name: String,
    pub owner: Option<String>,
}

/// The documents there were before a dialog: a save is a row not among them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Baseline {
    /// Ids are allotted in order: a newer row has a larger one.
    Below(u64),
    /// The rows there were; an id reused since reads as old.
    Rows(HashSet<u64>),
}

impl Baseline {
    pub(crate) fn is_new(&self, id: u64) -> bool {
        match self {
            Self::Below(newest) => id > *newest,
            Self::Rows(rows) => !rows.contains(&id),
        }
    }
}

/// The phone's shared documents (Android: MediaStore Downloads; HarmonyOS:
/// the Download folder), driven as the shell user. Every call is bounded.
pub(crate) trait Documents: Send + Sync {
    fn baseline(&self) -> Result<Baseline, OperatorError>;
    fn named(&self, name: &str) -> Result<Vec<DocumentRow>, OperatorError>;
    fn row(&self, id: u64) -> Result<Option<DocumentRow>, OperatorError>;
    /// Pending, written, then published: no reader sees it half written.
    fn create(&self, name: &str, text: &str) -> Result<DocumentRow, OperatorError>;
    fn write(&self, id: u64, text: &str) -> Result<(), OperatorError>;
    fn remove(&self, id: u64) -> Result<(), OperatorError>;
    /// What a pick of row `id` returns.
    fn grant(&self, id: u64) -> String;
    /// What a grant names among these documents.
    fn place(&self, grant: &str) -> Placed;
    /// The app cannot delete a document it saved (HarmonyOS grants read and
    /// write only): the operator removes a verified save at settle.
    fn removes_saves(&self) -> bool {
        false
    }
    /// Row `id`, named `name`, is the save the drive saw made: where saves are removed, the one
    /// row besides fixtures that `remove` may take.
    fn adopt(&self, _id: u64, _name: &str) {}
}

/// Where a grant the app reports points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Placed {
    /// A row this operator can read and remove.
    Row(u64),
    /// A document of the store's own provider the operator cannot map to a
    /// row (Android: a save, which DocumentsUI hands out by download id).
    Opaque,
    /// Not one of these documents.
    Elsewhere,
}

/// Why a route step found no node to tap.
pub(crate) struct Miss {
    pub error: OperatorError,
    /// The screen may still be getting there: look again until the step's deadline.
    pub retry: bool,
}

impl Miss {
    pub(crate) fn absent(code: &str, message: impl Into<String>) -> Self {
        Self {
            error: OperatorError::new(code, message),
            retry: true,
        }
    }

    pub(crate) fn wrong(message: impl Into<String>) -> Self {
        Self {
            error: OperatorError::new("failed", message),
            retry: false,
        }
    }
}

/// Finds a step's node in a snapshot: its ref.
pub(crate) type Locate = Box<dyn Fn(&Value) -> Result<String, Miss> + Send>;

/// One tap on the open picker's way to a fixture.
pub(crate) struct RouteStep {
    /// `navigate` or `choose`; the fixture's uniqueness is proven before the first `choose`.
    pub step: &'static str,
    pub locate: Locate,
    /// The tap ends the picker.
    pub closes: bool,
}

/// Where a platform's pickers keep their controls.
pub(crate) trait Pickers: Send + Sync {
    /// The save picker's button that saves, as a ref of `snapshot`.
    fn save_button(&self, snapshot: &Value) -> Option<String>;
    /// The open picker's taps to the fixture document `name`, from its first screen.
    fn open_route(&self, name: &str) -> Vec<RouteStep>;
    /// The screen of `snapshot` is provably where step `step` of `open_route(name)` starts:
    /// the drive may skip the navigation before it. Without proof it navigates.
    fn proves_start(&self, _name: &str, _step: usize, _snapshot: &Value) -> bool {
        false
    }
}

/// One platform's operator.
pub(crate) trait Backend: Send + Sync {
    /// `uiautomation`, `uitest`.
    fn name(&self) -> &'static str;
    fn platform(&self) -> &'static str;
    fn device(&self) -> Option<String>;
    fn api(&self) -> Option<u32> {
        None
    }
    /// The first 12 hex digits of the artifact's digest, once there is one.
    fn build(&self) -> Option<String> {
        None
    }
    /// Why this session cannot run the backend at all. Cheap and silent:
    /// `doctor` asks it.
    fn unavailable(&self) -> Option<String>;
    /// A verb is about to need the artifact: start preparing it unless that began already.
    fn prepare(&self) {}
    /// How long an lxdev verb waits for a start.
    fn start_wait(&self) -> Duration {
        LXDEV_START_WAIT
    }
    /// A test run may hold it for its shown answers; otherwise it serves lxdev only.
    fn serves_runs(&self) -> bool {
        true
    }
    /// The session is ending: end whatever a build or a start in flight spawned.
    fn shutdown(&self) {}
    /// The artifact's state; its build runs on its own, never inside a wait.
    fn preparation(&self) -> Preparation;
    /// `Err` with [`code::BUSY`] when another client holds what the backend needs.
    /// The phone's shared documents, where fixtures and shown saves live.
    fn documents(&self) -> Option<&dyn Documents> {
        None
    }
    /// How shown answers find the pickers' controls.
    fn pickers(&self) -> Option<&dyn Pickers> {
        None
    }
    /// The phone's language, where the pickers' labels depend on it.
    fn language(&self) -> Option<String> {
        None
    }
    /// The operator this backend runs under, for documents served by its process.
    fn attach(&self, _operator: std::sync::Weak<DialogOperator>) {}
    /// Returns by `deadline`, started or not.
    fn start(&self, secret: &[u8; 32], deadline: Instant) -> Result<Started, OperatorError>;
}

#[derive(Clone)]
struct Live {
    connection: Arc<Mutex<Box<dyn Connection>>>,
    handle: Arc<dyn Handle>,
    /// The generation the start was made at: its identity for refs.
    start: u64,
}

enum Phase {
    Idle,
    Starting,
    Ready(Live),
    Busy(String),
    Failed(OperatorError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Holder {
    None,
    Lxdev(Instant),
    /// Reserved from the moment the first `ensure` is admitted. Each caller
    /// waits under its own ticket in `pending`; one giving up removes only its
    /// own. `held` once any caller succeeded; until then the last caller to
    /// give up restores `before`, the lxdev hold the reservation displaced.
    Run {
        run_id: String,
        runtime: u64,
        pending: Vec<u64>,
        held: bool,
        before: Option<Instant>,
    },
}

/// lxdev's refs. Public refs come from one counter for the whole session, so a
/// ref is never reused: one from an older snapshot or start can only be stale.
#[derive(Default)]
pub(crate) struct RefBook {
    next: u64,
    /// The first public number of the latest snapshot; `None` before any.
    first: Option<u64>,
    start: u64,
    /// The device's dialog binding for the latest snapshot.
    dialog: Value,
    /// Public number → the device's ref in the latest snapshot.
    refs: HashMap<u64, String>,
}

impl RefBook {
    /// Renumber the device's refs and make them the only live ones.
    fn publish(&mut self, start: u64, snapshot: &mut Value) {
        self.next = self.next.max(1);
        self.first = Some(self.next);
        self.start = start;
        self.refs.clear();
        self.dialog = snapshot.get("dialog").cloned().unwrap_or(Value::Null);
        fn walk(nodes: &mut [Value], book: &mut RefBook) {
            for node in nodes {
                if let Some(device) = node.get("ref").and_then(Value::as_str).map(str::to_string) {
                    let number = book.next;
                    book.next += 1;
                    book.refs.insert(number, device);
                    node["ref"] = json!(format!("e{number}"));
                }
                if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
                    walk(children, book);
                }
            }
        }
        if let Some(nodes) = snapshot.get_mut("nodes").and_then(Value::as_array_mut) {
            walk(nodes, self);
        }
    }

    /// No ref is live after the dialog it named was dismissed.
    fn retire(&mut self) {
        self.first = Some(self.next.max(1));
        self.refs.clear();
    }

    /// The device's binding and ref for a public ref, or why it is stale.
    fn resolve(&self, reference: &str, start: u64) -> Result<(Value, String), OperatorError> {
        let stale = |message: String| OperatorError::new("stale", message);
        let number: u64 = reference
            .strip_prefix('e')
            .and_then(|digits| digits.parse().ok())
            .ok_or_else(|| {
                OperatorError::new("usage", format!("`{reference}` is not a ref (eN)"))
            })?;
        let Some(first) = self.first else {
            return Err(stale(
                "no snapshot to take a ref from; run `lxdev host system snapshot` first".into(),
            ));
        };
        if number < first {
            return Err(stale(format!(
                "{reference} is from an older snapshot; take a new one"
            )));
        }
        if self.start != start {
            return Err(stale(
                "the dialog operator restarted since the last snapshot; take a new one".into(),
            ));
        }
        let device = self
            .refs
            .get(&number)
            .ok_or_else(|| stale(format!("the latest snapshot has no {reference}")))?;
        Ok((self.dialog.clone(), device.clone()))
    }
}

struct Inner {
    phase: Phase,
    holder: Holder,
    /// Bumped by every start and stop, so a stale start cannot mark a newer one ready.
    generation: u64,
    next_ticket: u64,
    /// Verbs running on the connection; the idle release waits for them.
    in_flight: usize,
    idle_watch: bool,
    /// The session is ending: nothing starts again.
    closed: bool,
}

pub(crate) struct DialogOperator {
    platform: String,
    backend: Option<Arc<dyn Backend>>,
    inner: Mutex<Inner>,
    changed: Condvar,
    verbs: Mutex<RefBook>,
    idle_release: Duration,
}

impl DialogOperator {
    pub(crate) fn new(platform: &str, backend: Option<Arc<dyn Backend>>) -> Self {
        Self {
            platform: platform.to_string(),
            backend,
            inner: Mutex::new(Inner {
                phase: Phase::Idle,
                holder: Holder::None,
                generation: 0,
                next_ticket: 0,
                in_flight: 0,
                idle_watch: false,
                closed: false,
            }),
            changed: Condvar::new(),
            verbs: Mutex::new(RefBook::default()),
            idle_release: LXDEV_IDLE_RELEASE,
        }
    }

    #[cfg(test)]
    fn with_idle_release(mut self, idle: Duration) -> Self {
        self.idle_release = idle;
        self
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn unavailable(&self) -> Option<OperatorError> {
        let Some(backend) = &self.backend else {
            return Some(OperatorError::new(
                code::UNAVAILABLE,
                format!(
                    "no dialog operator drives {} (one exists for Android and HarmonyOS phones on USB, and for an iPhone on USB this session installed its app on)",
                    self.platform
                ),
            ));
        };
        backend
            .unavailable()
            .map(|reason| OperatorError::new(code::UNAVAILABLE, reason))
    }

    /// `session.operator.doctor`: what runs, never starting anything.
    pub(crate) fn doctor(&self) -> OperatorDoctor {
        let unavailable = self.unavailable();
        let preparation = self.backend.as_ref().map(|backend| backend.preparation());
        let mut inner = self.lock();
        let ended = self.reap(&mut inner);
        let (state, detail) = match (&inner.phase, unavailable) {
            (_, Some(error)) => (OperatorState::Unavailable, Some(error.message)),
            (Phase::Busy(message), None) => (OperatorState::Busy, Some(message.clone())),
            (Phase::Failed(error), None) => (OperatorState::Failed, Some(error.message.clone())),
            (Phase::Starting, None) => (OperatorState::Starting, None),
            (Phase::Ready(_), None) => (OperatorState::Ready, None),
            (Phase::Idle, None) => match preparation {
                Some(Preparation::Building) => (
                    OperatorState::Building,
                    Some("first use on this checkout".to_string()),
                ),
                Some(Preparation::Failed(message)) => (OperatorState::Failed, Some(message)),
                _ => (
                    OperatorState::Stopped,
                    Some("starts on first use".to_string()),
                ),
            },
        };
        let holder = match &inner.holder {
            Holder::None => None,
            Holder::Lxdev(_) => Some("lxdev".to_string()),
            Holder::Run { run_id, .. } => Some(format!("run:{run_id}")),
        };
        drop(inner);
        stop_outside(ended);
        let backend = self.backend.as_ref();
        OperatorDoctor {
            platform: backend.map_or(self.platform.clone(), |backend| {
                backend.platform().to_string()
            }),
            backend: backend.map(|backend| backend.name().to_string()),
            state,
            holder,
            detail,
            device: backend.and_then(|backend| backend.device()),
            api: backend.and_then(|backend| backend.api()),
            language: backend.and_then(|backend| backend.language()),
            build: backend.and_then(|backend| backend.build()),
        }
    }

    /// A backend that died since its last use is failed; its handle is returned for stopping.
    fn reap(&self, inner: &mut Inner) -> Option<Arc<dyn Handle>> {
        let Phase::Ready(live) = &inner.phase else {
            return None;
        };
        let reason = live.handle.exited()?;
        self.fail(
            inner,
            OperatorError::new(code::START_FAILED, format!("the operator exited: {reason}")),
        )
    }

    /// Detach the running backend; the caller stops the returned handle after unlocking.
    fn clear_running(&self, inner: &mut Inner) -> Option<Arc<dyn Handle>> {
        inner.generation += 1;
        self.changed.notify_all();
        match std::mem::replace(&mut inner.phase, Phase::Idle) {
            Phase::Ready(live) => Some(live.handle),
            _ => None,
        }
    }

    fn fail(&self, inner: &mut Inner, error: OperatorError) -> Option<Arc<dyn Handle>> {
        let handle = self.clear_running(inner);
        inner.phase = Phase::Failed(error);
        handle
    }

    /// Start unless running, waiting until `deadline` for a start in flight.
    /// `wanted` is rechecked whenever the lock is retaken: a caller whose
    /// claim ended meanwhile gets `stale` and nothing it started survives.
    fn start_locked<'a>(
        &'a self,
        mut inner: MutexGuard<'a, Inner>,
        deadline: Instant,
        wanted: &dyn Fn(&Inner) -> bool,
    ) -> Result<(MutexGuard<'a, Inner>, Live), OperatorError> {
        loop {
            if inner.closed {
                return Err(OperatorError::new(
                    code::UNAVAILABLE,
                    "the dev session is stopping",
                ));
            }
            if !wanted(&inner) {
                return Err(OperatorError::new(
                    code::TOKEN_STALE,
                    "the hold on the dialog operator ended while it started",
                ));
            }
            if let Some(handle) = self.reap(&mut inner) {
                drop(inner);
                handle.stop();
                inner = self.lock();
                continue;
            }
            if let Phase::Ready(live) = &inner.phase {
                let live = live.clone();
                return Ok((inner, live));
            }
            if matches!(inner.phase, Phase::Starting) {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(OperatorError::new(
                        "timeout",
                        "the dialog operator is still starting",
                    ));
                }
                inner = self
                    .changed
                    .wait_timeout(inner, left.min(Duration::from_millis(500)))
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .0;
                continue;
            }
            // Idle, failed or busy: start again; the device may be back, the other client gone.
            let backend = self.backend.clone().expect("checked by unavailable()");
            inner.phase = Phase::Starting;
            inner.generation += 1;
            let generation = inner.generation;
            drop(inner);
            let started = backend.start(&mint_secret(), deadline);
            inner = self.lock();
            if inner.generation != generation || inner.closed || !wanted(&inner) {
                // Stopped or released meanwhile: what started must not outlive that.
                if inner.generation == generation {
                    inner.phase = Phase::Idle;
                }
                if let Ok(started) = started {
                    drop(inner);
                    started.handle.stop();
                    inner = self.lock();
                }
                self.changed.notify_all();
                continue;
            }
            match started {
                Ok(started) => {
                    inner.phase = Phase::Ready(Live {
                        connection: Arc::new(Mutex::new(started.connection)),
                        handle: started.handle,
                        start: generation,
                    });
                }
                Err(error) => {
                    inner.phase = if error.code == code::BUSY {
                        Phase::Busy(error.message.clone())
                    } else {
                        Phase::Failed(error.clone())
                    };
                    self.changed.notify_all();
                    return Err(error);
                }
            }
            self.changed.notify_all();
        }
    }

    /// Wait for the artifact; `Building` past `deadline` is a timeout.
    fn await_preparation(
        &self,
        deadline: Instant,
        wanted: &dyn Fn(&Inner) -> bool,
    ) -> Result<(), OperatorError> {
        let backend = self.backend.as_ref().expect("checked by unavailable()");
        loop {
            {
                let inner = self.lock();
                if inner.closed {
                    return Err(OperatorError::new(
                        code::UNAVAILABLE,
                        "the dev session is stopping",
                    ));
                }
                if !wanted(&inner) {
                    return Err(OperatorError::new(
                        code::TOKEN_STALE,
                        "the hold on the dialog operator ended while it was built",
                    ));
                }
            }
            match backend.preparation() {
                Preparation::Ready => return Ok(()),
                Preparation::Failed(message) => {
                    return Err(OperatorError::new(code::START_FAILED, message));
                }
                Preparation::Building if Instant::now() >= deadline => {
                    return Err(OperatorError::new(
                        "timeout",
                        "the dialog operator is still building; it keeps building",
                    ));
                }
                Preparation::Building => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    }

    /// `session.operator.ensure`: hold the operator for `run_id` of `runtime`
    /// until [`Self::release_run`]. The hold is reserved before anything waits,
    /// so a second run is `busy` at once and a terminal during the start wins.
    pub(crate) fn ensure(
        self: &Arc<Self>,
        run_id: &str,
        runtime: u64,
        timeout: Duration,
    ) -> Result<OperatorDoctor, OperatorError> {
        if let Some(error) = self.unavailable() {
            return Err(error);
        }
        if self
            .backend
            .as_ref()
            .is_some_and(|backend| !backend.serves_runs())
        {
            return Err(OperatorError::new(
                code::UNAVAILABLE,
                format!(
                    "the {} dialog operator answers `lxdev host system` only, not a test run",
                    self.platform
                ),
            ));
        }
        let deadline = Instant::now() + timeout.min(ENSURE_MAX);
        let ticket = {
            let mut inner = self.lock();
            if inner.closed {
                return Err(OperatorError::new(
                    code::UNAVAILABLE,
                    "the dev session is stopping",
                ));
            }
            inner.next_ticket += 1;
            let ticket = inner.next_ticket;
            match &mut inner.holder {
                Holder::Run {
                    run_id: held,
                    runtime: held_runtime,
                    pending,
                    ..
                } if held == run_id && *held_runtime == runtime => pending.push(ticket),
                Holder::Run { run_id: other, .. } => {
                    return Err(OperatorError::new(
                        code::BUSY,
                        format!("run {other} holds the dialog operator"),
                    ));
                }
                holder @ (Holder::None | Holder::Lxdev(_)) => {
                    let before = match holder {
                        Holder::Lxdev(last) => Some(*last),
                        _ => None,
                    };
                    *holder = Holder::Run {
                        run_id: run_id.to_string(),
                        runtime,
                        pending: vec![ticket],
                        held: false,
                        before,
                    };
                }
            }
            ticket
        };
        let wanted = move |inner: &Inner| matches!(&inner.holder, Holder::Run { pending, .. } if pending.contains(&ticket));
        let result = (|| {
            self.await_preparation(deadline, &wanted)?;
            // lxdev verbs admitted before the reservation finish first.
            let book = loop {
                match self.verbs.try_lock() {
                    Ok(book) => break book,
                    Err(TryLockError::Poisoned(poisoned)) => break poisoned.into_inner(),
                    Err(TryLockError::WouldBlock) if Instant::now() >= deadline => {
                        return Err(OperatorError::new(
                            "timeout",
                            "the dialog operator is still busy with an earlier request",
                        ));
                    }
                    Err(TryLockError::WouldBlock) => {
                        if !wanted(&self.lock()) {
                            return Err(OperatorError::new(
                                code::TOKEN_STALE,
                                "the hold on the dialog operator ended while it waited",
                            ));
                        }
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
            };
            let started = self.start_locked(self.lock(), deadline, &wanted).map(drop);
            drop(book);
            started
        })();
        let handle = {
            let mut inner = self.lock();
            let mut restore = None;
            if let Holder::Run {
                pending,
                held,
                before,
                ..
            } = &mut inner.holder
                && let Some(at) = pending.iter().position(|held| *held == ticket)
            {
                pending.remove(at);
                if result.is_ok() {
                    *held = true;
                } else if pending.is_empty() && !*held {
                    restore = Some(*before);
                }
            }
            match restore {
                Some(before) => self.unhold(&mut inner, before),
                None => None,
            }
        };
        stop_outside(handle);
        result?;
        Ok(self.doctor())
    }

    /// The reservation is gone: back to the lxdev hold it displaced, whose idle
    /// release is re-armed, or to nobody, and then nothing keeps the backend.
    fn unhold(
        self: &Arc<Self>,
        inner: &mut Inner,
        before: Option<Instant>,
    ) -> Option<Arc<dyn Handle>> {
        match before {
            Some(last) if matches!(inner.phase, Phase::Ready(_)) => {
                inner.holder = Holder::Lxdev(last);
                if !std::mem::replace(&mut inner.idle_watch, true) {
                    self.spawn_idle_watch();
                }
                None
            }
            _ => {
                inner.holder = Holder::None;
                // A failed or busy start keeps its report for doctor.
                if matches!(inner.phase, Phase::Ready(_)) {
                    self.clear_running(inner)
                } else {
                    None
                }
            }
        }
    }

    /// The run's end: its hold (or pending reservation) ends and the backend
    /// stops. With `runtime`, only that connection's hold of the run.
    pub(crate) fn release_run(&self, run_id: &str, runtime: Option<u64>) {
        let handle = {
            let mut inner = self.lock();
            let matches = matches!(&inner.holder, Holder::Run { run_id: held, runtime: held_runtime, .. }
                if held == run_id && runtime.is_none_or(|runtime| runtime == *held_runtime));
            if !matches {
                return;
            }
            inner.holder = Holder::None;
            self.clear_running(&mut inner)
        };
        stop_outside(handle);
    }

    /// `runtime` went away: none of its runs holds the operator any more.
    pub(crate) fn release_runtime(&self, runtime: u64) {
        let handle = {
            let mut inner = self.lock();
            if !matches!(&inner.holder, Holder::Run { runtime: held, .. } if *held == runtime) {
                return;
            }
            inner.holder = Holder::None;
            self.clear_running(&mut inner)
        };
        stop_outside(handle);
    }

    pub(crate) fn run_holds(&self) -> Option<String> {
        match &self.lock().holder {
            Holder::Run { run_id, .. } => Some(run_id.clone()),
            _ => None,
        }
    }

    /// Refuses a client while a run holds the operator.
    pub(crate) fn check_not_reserved(&self) -> Result<(), OperatorError> {
        match self.run_holds() {
            Some(run_id) => Err(reserved(&run_id)),
            None => Ok(()),
        }
    }

    /// Run `act` for an lxdev verb: admitted, executed and its refs published
    /// under `verbs`, starting the backend on demand.
    fn lxdev<T>(
        self: &Arc<Self>,
        act: impl FnOnce(&mut dyn Connection, &mut RefBook, u64) -> Result<T, OperatorError>,
    ) -> Result<T, OperatorError> {
        self.check_not_reserved()?;
        if let Some(error) = self.unavailable() {
            return Err(error);
        }
        let backend = self.backend.as_ref().expect("checked by unavailable()");
        backend.prepare();
        let start_wait = backend.start_wait();
        match backend.preparation() {
            Preparation::Building => {
                return Err(OperatorError::new(
                    code::UNAVAILABLE,
                    "the dialog operator is still building (first use on this checkout); \
                     `lxdev host doctor` shows when it is ready",
                ));
            }
            Preparation::Failed(message) => {
                return Err(OperatorError::new(code::START_FAILED, message));
            }
            Preparation::Ready => {}
        }
        let mut book = self
            .verbs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let not_reserved = |inner: &Inner| !matches!(inner.holder, Holder::Run { .. });
        let (mut inner, live) =
            match self.start_locked(self.lock(), Instant::now() + start_wait, &not_reserved) {
                Ok(started) => started,
                Err(error) if error.code == code::TOKEN_STALE => {
                    return Err(self.check_not_reserved().err().unwrap_or(error));
                }
                Err(error) => return Err(error),
            };
        inner.holder = Holder::Lxdev(Instant::now());
        inner.in_flight += 1;
        let watch = !std::mem::replace(&mut inner.idle_watch, true);
        drop(inner);
        if watch {
            self.spawn_idle_watch();
        }
        let result = {
            let mut connection = live
                .connection
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            act(connection.as_mut(), &mut book, live.start)
        };
        let handle = {
            let mut inner = self.lock();
            inner.in_flight -= 1;
            if matches!(inner.holder, Holder::Lxdev(_)) {
                inner.holder = Holder::Lxdev(Instant::now());
            }
            let current = matches!(&inner.phase, Phase::Ready(now) if now.start == live.start);
            match &result {
                Err(error) if error.code == frame::LOST && current => self.fail(
                    &mut inner,
                    OperatorError::new(
                        code::START_FAILED,
                        format!("the operator connection was lost: {}", error.message),
                    ),
                ),
                _ => None,
            }
        };
        stop_outside(handle);
        drop(book);
        result.map_err(|error| {
            if error.code == frame::LOST {
                let stopping = self.lock().closed;
                if stopping {
                    OperatorError::new(code::UNAVAILABLE, "the dev session is stopping")
                } else {
                    OperatorError::new(code::START_FAILED, error.message)
                }
            } else {
                error
            }
        })
    }

    /// Whether `run_id` of `runtime` holds the operator (its `ensure` succeeded).
    pub(crate) fn run_holds_for(&self, run_id: &str, runtime: u64) -> bool {
        matches!(&self.lock().holder, Holder::Run { run_id: held, runtime: held_runtime, held: true, .. }
            if held == run_id && *held_runtime == runtime)
    }

    /// Run `act` for the run that holds the operator, restarting a backend
    /// that died; serialized with every other act. lxdev's refs are retired:
    /// the device's latest snapshot is no longer theirs.
    pub(crate) fn run_act<T>(
        self: &Arc<Self>,
        run_id: &str,
        runtime: u64,
        within: Duration,
        act: impl FnOnce(&mut dyn Connection) -> Result<T, OperatorError>,
    ) -> Result<T, OperatorError> {
        if let Some(error) = self.unavailable() {
            return Err(error);
        }
        let holds = |inner: &Inner| {
            matches!(&inner.holder, Holder::Run { run_id: held, runtime: held_runtime, held: true, .. }
                if held == run_id && *held_runtime == runtime)
        };
        if !holds(&self.lock()) {
            return Err(OperatorError::new(
                code::TOKEN_STALE,
                format!("run {run_id} no longer holds the dialog operator"),
            ));
        }
        let mut book = self
            .verbs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        book.retire();
        let (mut inner, live) = self.start_locked(self.lock(), Instant::now() + within, &holds)?;
        inner.in_flight += 1;
        drop(inner);
        let result = {
            let mut connection = live
                .connection
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            act(connection.as_mut())
        };
        let handle = {
            let mut inner = self.lock();
            inner.in_flight -= 1;
            let current = matches!(&inner.phase, Phase::Ready(now) if now.start == live.start);
            match &result {
                Err(error) if error.code == frame::LOST && current => self.fail(
                    &mut inner,
                    OperatorError::new(
                        code::START_FAILED,
                        format!("the operator connection was lost: {}", error.message),
                    ),
                ),
                _ => None,
            }
        };
        stop_outside(handle);
        drop(book);
        result.map_err(|error| {
            if error.code == frame::LOST {
                OperatorError::new(code::START_FAILED, error.message)
            } else {
                error
            }
        })
    }

    /// Hands the backend its operator; once, when the operator is shared.
    pub(crate) fn attach(self: &Arc<Self>) {
        if let Some(backend) = &self.backend {
            backend.attach(Arc::downgrade(self));
        }
    }

    /// One document op in the operator process, serialized with every act. No hold is
    /// needed: it touches no dialog, and the run's own cleanup may come after its hold.
    pub(crate) fn document_call(
        self: &Arc<Self>,
        op: &str,
        args: Value,
    ) -> Result<Value, OperatorError> {
        if let Some(error) = self.unavailable() {
            return Err(error);
        }
        let book = self
            .verbs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (mut inner, live) =
            self.start_locked(self.lock(), Instant::now() + LXDEV_START_WAIT, &|_| true)?;
        // Outside a run, a document op holds the operator as lxdev does, so it idles out.
        if matches!(inner.holder, Holder::None | Holder::Lxdev(_)) {
            inner.holder = Holder::Lxdev(Instant::now());
        }
        inner.in_flight += 1;
        let watch = matches!(inner.holder, Holder::Lxdev(_))
            && !std::mem::replace(&mut inner.idle_watch, true);
        drop(inner);
        if watch {
            self.spawn_idle_watch();
        }
        let result = live
            .connection
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .call(op, args, DOCUMENT_TIMEOUT);
        let handle = {
            let mut inner = self.lock();
            inner.in_flight -= 1;
            if matches!(inner.holder, Holder::Lxdev(_)) {
                inner.holder = Holder::Lxdev(Instant::now());
            }
            let current = matches!(&inner.phase, Phase::Ready(now) if now.start == live.start);
            match &result {
                Err(error) if error.code == frame::LOST && current => self.fail(
                    &mut inner,
                    OperatorError::new(
                        code::START_FAILED,
                        format!("the operator connection was lost: {}", error.message),
                    ),
                ),
                _ => None,
            }
        };
        stop_outside(handle);
        drop(book);
        result.map_err(|error| match error.code.as_str() {
            frame::LOST => OperatorError::new(code::START_FAILED, error.message),
            // The phone's provider API is not the one the operator knows: no documents there.
            "unsupported_api" => OperatorError::new("unsupported", error.message),
            _ => error,
        })
    }

    /// The backend's fixture documents, if it has them.
    pub(crate) fn documents(&self) -> Option<&dyn Documents> {
        self.backend
            .as_ref()
            .and_then(|backend| backend.documents())
    }

    pub(crate) fn pickers(&self) -> Option<&dyn Pickers> {
        self.backend.as_ref().and_then(|backend| backend.pickers())
    }

    pub(crate) fn platform_id(&self) -> &str {
        self.backend
            .as_ref()
            .map_or(self.platform.as_str(), |backend| backend.platform())
    }

    fn spawn_idle_watch(self: &Arc<Self>) {
        let operator = Arc::downgrade(self);
        let tick =
            (self.idle_release / 10).clamp(Duration::from_millis(10), Duration::from_secs(1));
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(tick);
                let Some(operator) = operator.upgrade() else {
                    return;
                };
                let mut inner = operator.lock();
                match inner.holder {
                    Holder::Lxdev(last)
                        if inner.in_flight == 0 && last.elapsed() >= operator.idle_release =>
                    {
                        inner.holder = Holder::None;
                        inner.idle_watch = false;
                        let handle = operator.clear_running(&mut inner);
                        drop(inner);
                        stop_outside(handle);
                        return;
                    }
                    Holder::Lxdev(_) => {}
                    Holder::None | Holder::Run { .. } => {
                        inner.idle_watch = false;
                        return;
                    }
                }
            }
        });
    }

    /// `session.operator.snapshot`.
    pub(crate) fn snapshot(self: &Arc<Self>) -> Result<Value, OperatorError> {
        self.lxdev(|connection, book, start| {
            let mut snapshot = drive::Ops(connection).snapshot()?;
            book.publish(start, &mut snapshot);
            if let Some(dialog) = snapshot.get_mut("dialog") {
                drive::public_dialog(dialog);
            }
            Ok(snapshot)
        })
    }

    /// `session.operator.click`.
    pub(crate) fn click(self: &Arc<Self>, reference: &str) -> Result<Value, OperatorError> {
        self.lxdev(|connection, book, start| {
            let (dialog, device) = book.resolve(reference, start)?;
            let mut after = drive::Ops(connection).click(&dialog, &device)?;
            if let Some(Value::String(pressed)) = after
                .as_object_mut()
                .and_then(|after| after.remove("pressed"))
            {
                println!("  system prompt: clicked {reference}, {pressed}");
            }
            // Device refs are the drive's; lxdev takes a snapshot of its own.
            if let Some(after) = after.as_object_mut() {
                after.remove("nodes");
            }
            if let Some(dialog) = after.get_mut("dialog").filter(|dialog| !dialog.is_null()) {
                drive::public_dialog(dialog);
            }
            Ok(after)
        })
    }

    /// `session.operator.fill`.
    pub(crate) fn fill(
        self: &Arc<Self>,
        reference: &str,
        text: &str,
    ) -> Result<Value, OperatorError> {
        self.lxdev(|connection, book, start| {
            let (dialog, device) = book.resolve(reference, start)?;
            drive::Ops(connection).set_text(&dialog, &device, text)
        })
    }

    /// `session.operator.dismiss`.
    pub(crate) fn dismiss(self: &Arc<Self>) -> Result<Value, OperatorError> {
        self.lxdev(|connection, book, _| {
            let dismissed = drive::dismiss(&mut drive::Ops(connection));
            book.retire();
            Ok(json!({ "dismissed": dismissed? }))
        })
    }

    /// Stop the backend with the session; nothing starts after this. Never
    /// waits for a verb: the handle ends the transport under it.
    pub(crate) fn stop(&self) {
        let handle = {
            let mut inner = self.lock();
            inner.closed = true;
            inner.holder = Holder::None;
            self.clear_running(&mut inner)
        };
        if let Some(backend) = &self.backend {
            backend.shutdown();
        }
        stop_outside(handle);
    }
}

fn stop_outside(handle: Option<Arc<dyn Handle>>) {
    if let Some(handle) = handle {
        handle.stop();
    }
}

fn reserved(run_id: &str) -> OperatorError {
    OperatorError::new(
        code::RESERVED,
        format!("test run {run_id} holds the dialog operator; lxdev waits until it ends"),
    )
}

impl Drop for DialogOperator {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 32 random bytes per start: the key the start's frames are MAC'd with.
pub(crate) fn mint_secret() -> [u8; 32] {
    let mut bytes = [0u8; 32];
    rand::Rng::fill_bytes(&mut rand::rng(), &mut bytes);
    bytes
}

#[cfg(test)]
mod tests;
