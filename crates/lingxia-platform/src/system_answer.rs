//! Dev-only system dialog answers and normalized native request recording.
//!
//! Compiled only when the `dev` feature is enabled (development / test
//! runtime builds). Release builds omit this module entirely so no production
//! binary contains a bypass around OS dialogs.
//!
//! An answer is booked for one app and one owner: a test attempt, or a dev
//! session booking (`lxdev host system answer`) that expires. Each
//! `(appid, kind)` has one FIFO queue of booked and shown answers.
//! `crate::dialog_scope::presented` takes the head when the app presents a
//! dialog; the platform hooks below ([`take`], [`record`]) then read what that
//! scope took. A shown answer lets the real dialog appear and has the
//! registered [`Presenter`] answer it on screen.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, RwLock};
use std::time::{Duration, Instant};

/// A booked response for a system UI dialog (`pick.file`, `openFile`,
/// `pick.media`, `pick.capture`, `pick.code`, `share`, `openExternal`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SystemDialogAnswer {
    /// Paths (typically staged into the app's managed storage) returned by a picker.
    #[serde(default)]
    pub files: Vec<String>,
    /// User cancelled / dismissed the system UI.
    #[serde(default)]
    pub cancel: bool,
    /// OS permission was denied (`E_PERMISSION_DENIED`).
    #[serde(default)]
    pub denied: bool,
    /// Selection exceeded the caller's count/size limit (`E_INVALID_ARG`).
    #[serde(default)]
    pub over_limit: bool,
    /// Optional decoded/text payload (e.g. for `pick.code` when bypassing image decode).
    #[serde(default)]
    pub text: Option<String>,
    /// Inline test fixture payload for pickers (`"empty"` materializes a 0-byte temp file).
    #[serde(default)]
    pub data: Option<String>,
}

/// How long a dev session booking waits for its dialog.
pub const DEV_BOOKING_TTL: Duration = Duration::from_secs(600);

/// Who booked an answer. Every answer, recording and error belongs to one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner {
    pub appid: String,
    pub scope: OwnerScope,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OwnerScope {
    /// `lxdev host system answer`. Expires, is dropped by a dev `clear`, and
    /// when the runtime's dev connection drops. Never taken while a run holds
    /// the dialog operator.
    Dev { expires: Instant },
    /// A spec attempt of a host run; attempt `0` is the run outside any attempt.
    Attempt { run_id: String, attempt: u64 },
}

impl Owner {
    pub fn dev(appid: impl Into<String>) -> Self {
        Self {
            appid: appid.into(),
            scope: OwnerScope::Dev {
                expires: Instant::now() + DEV_BOOKING_TTL,
            },
        }
    }

    pub fn attempt(appid: impl Into<String>, run_id: impl Into<String>, attempt: u64) -> Self {
        Self {
            appid: appid.into(),
            scope: OwnerScope::Attempt {
                run_id: run_id.into(),
                attempt,
            },
        }
    }

    pub fn is_dev(&self) -> bool {
        matches!(self.scope, OwnerScope::Dev { .. })
    }

    /// Whether this owner is attempt `attempt` of `run_id`, for any app.
    pub fn of_attempt(&self, run_id: &str, attempt: u64) -> bool {
        matches!(&self.scope, OwnerScope::Attempt { run_id: r, attempt: a } if r == run_id && *a == attempt)
    }

    pub fn of_run(&self, run_id: &str) -> bool {
        matches!(&self.scope, OwnerScope::Attempt { run_id: r, .. } if r == run_id)
    }

    fn expired(&self, now: Instant) -> bool {
        matches!(self.scope, OwnerScope::Dev { expires } if expires <= now)
    }

    /// Same booker: dev bookings of one app are one owner whatever their expiry.
    fn same(&self, other: &Owner) -> bool {
        self.appid == other.appid
            && match (&self.scope, &other.scope) {
                (OwnerScope::Dev { .. }, OwnerScope::Dev { .. }) => true,
                (a, b) => a == b,
            }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Booking {
    /// Answered at the platform edge; no UI appears.
    Booked(SystemDialogAnswer),
    /// The real dialog appears and the [`Presenter`] answers it.
    Shown,
}

/// Where a shown answer stands at the platform edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryState {
    Queued,
    Arming,
    Presented,
    Revoked,
}

/// A normalized snapshot of the native request a platform constructed right
/// before presenting a system dialog.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordedSystemRequest {
    pub kind: String,
    pub platform: String,
    pub request: Value,
}

struct Queued {
    id: u64,
    owner: Owner,
    booking: Booking,
}

struct Active {
    owner: Owner,
    state: EntryState,
}

#[derive(Default)]
struct Registry {
    next_id: u64,
    /// Only `Queued` entries, FIFO per `(appid, kind)`.
    queues: HashMap<(String, String), VecDeque<Queued>>,
    /// Shown answers past their queue: `Arming`, `Presented`, `Revoked`.
    active: HashMap<u64, Active>,
    /// `None`: recorded outside any booking (a hook without a scope).
    recorded: Vec<(Option<Owner>, RecordedSystemRequest)>,
    /// Misuse a test cannot see in its own result, attached to its owner.
    errors: Vec<(Owner, String)>,
    temp_files: Vec<(Option<Owner>, TempFile)>,
    /// Runs that hold the dialog operator: dev bookings stand aside.
    held_runs: HashSet<String>,
    /// Attempts whose answers were reclaimed: they admit no booking, and nothing of theirs is
    /// taken, from then on.
    closed: HashSet<(String, u64)>,
    /// Runs that ended: every attempt of theirs is closed.
    ended: HashSet<String>,
}

impl Registry {
    fn purge_expired(&mut self) {
        let now = Instant::now();
        for queue in self.queues.values_mut() {
            queue.retain(|entry| !entry.owner.expired(now));
        }
        self.queues.retain(|_, queue| !queue.is_empty());
    }

    /// Take the head of `(appid, kind)` a scope may use.
    fn pop_head(&mut self, appid: &str, kind: &str) -> Option<Queued> {
        self.purge_expired();
        let key = (appid.to_string(), kind.to_string());
        let held = !self.held_runs.is_empty();
        let queue = self.queues.get(&key)?;
        let at = queue
            .iter()
            .position(|entry| !(held && entry.owner.is_dev()) && !is_closed(self, &entry.owner))?;
        let queue = self.queues.get_mut(&key)?;
        let entry = queue.remove(at);
        if queue.is_empty() {
            self.queues.remove(&key);
        }
        entry
    }

    fn error(&mut self, owner: &Owner, message: String) {
        log::error!("system dialog answer of {}: {message}", owner.appid);
        self.errors.push((owner.clone(), message));
    }
}

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(Mutex::default);

fn registry() -> MutexGuard<'static, Registry> {
    REGISTRY
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn is_closed(reg: &Registry, owner: &Owner) -> bool {
    matches!(&owner.scope, OwnerScope::Attempt { run_id, attempt }
        if reg.ended.contains(run_id) || reg.closed.contains(&(run_id.clone(), *attempt)))
}

/// Queue an answer for the next `kind` dialog `owner.appid` presents. Returns its entry id;
/// refused for an attempt whose answers were already reclaimed.
pub fn book(
    kind: impl Into<String>,
    owner: Owner,
    booking: Booking,
) -> Result<u64, lingxia_error::Error> {
    let mut reg = registry();
    if is_closed(&reg, &owner) {
        return Err(lingxia_error::Error::invalid_state(
            "the test that booked this answer has ended",
        ));
    }
    reg.next_id += 1;
    let id = reg.next_id;
    reg.queues
        .entry((owner.appid.clone(), kind.into()))
        .or_default()
        .push_back(Queued { id, owner, booking });
    Ok(id)
}

/// The answer the platform uses for a `kind` dialog it is about to present.
///
/// Only inside a dialog scope, which names the app: the answer the scope took.
pub fn take(kind: &str) -> Option<SystemDialogAnswer> {
    // An unscoped caller is no app's: it never consumes a booking.
    crate::dialog_scope::scoped_take(kind).flatten()
}

/// Record the normalized native request constructed by the platform
/// immediately before presenting the OS UI; it belongs to the booking the
/// scope took.
pub fn record(kind: impl Into<String>, request: Value) {
    let owner = crate::dialog_scope::scope_owner();
    registry().recorded.push((
        owner,
        RecordedSystemRequest {
            kind: kind.into(),
            platform: crate::os_id().to_string(),
            request,
        },
    ));
}

/// Recorded requests of `owner` (every one with `None`), optionally of one
/// `kind`; `clear` removes what is returned.
pub fn requests(
    owner: Option<&Owner>,
    kind: Option<&str>,
    clear: bool,
) -> Vec<RecordedSystemRequest> {
    let mut reg = registry();
    let matches = |entry: &(Option<Owner>, RecordedSystemRequest)| {
        owner.is_none_or(|owner| entry.0.as_ref().is_some_and(|o| o.same(owner)))
            && kind.is_none_or(|k| entry.1.kind == k)
    };
    let out = reg
        .recorded
        .iter()
        .filter(|entry| matches(entry))
        .map(|entry| entry.1.clone())
        .collect();
    if clear {
        reg.recorded.retain(|entry| !matches(entry));
    }
    out
}

/// Drop `owner`'s queued answers, recordings and fixture files, and revoke
/// its shown answers still arming. A presented one runs on.
pub fn clear(owner: &Owner) {
    let removed = reclaim(|other| other.same(owner));
    drop(removed);
    for left in forget(|other| other.same(owner)) {
        log::warn!("{left}");
    }
}

/// What [`reclaim`] took from the queues and the shown answers in flight.
#[derive(Debug, Default)]
pub struct Reclaim {
    /// Answers nothing used: `(id, kind, shown)`.
    pub unused: Vec<(u64, String, bool)>,
    /// Shown answers revoked while arming; their presentation is refused.
    pub revoked: Vec<u64>,
    /// Shown answers whose dialog was presented and may still be up.
    pub presented: Vec<u64>,
    /// Misuse reported against the owners.
    pub errors: Vec<String>,
}

/// Close attempt `attempt` of `run_id` and reclaim its answers in one step: a booking that
/// arrives later is refused rather than left for a later attempt to take.
pub fn close_attempt(run_id: &str, attempt: u64) -> Reclaim {
    let mut reg = registry();
    reg.closed.insert((run_id.to_string(), attempt));
    reclaim_in(&mut reg, |owner| owner.of_attempt(run_id, attempt))
}

/// End the answers of every owner `pred` selects: queued ones are removed,
/// arming ones revoked (their final check fails), presented ones released.
pub fn reclaim(pred: impl Fn(&Owner) -> bool) -> Reclaim {
    reclaim_in(&mut registry(), pred)
}

fn reclaim_in(reg: &mut Registry, pred: impl Fn(&Owner) -> bool) -> Reclaim {
    let mut out = Reclaim::default();
    for ((_, kind), queue) in reg.queues.iter_mut() {
        queue.retain(|entry| {
            if !pred(&entry.owner) {
                return true;
            }
            out.unused
                .push((entry.id, kind.clone(), entry.booking == Booking::Shown));
            false
        });
    }
    reg.queues.retain(|_, queue| !queue.is_empty());
    out.unused.sort_by_key(|(id, _, _)| *id);
    let mut presented = Vec::new();
    for (id, active) in reg.active.iter_mut() {
        if !pred(&active.owner) {
            continue;
        }
        match active.state {
            EntryState::Arming => {
                active.state = EntryState::Revoked;
                out.revoked.push(*id);
            }
            EntryState::Presented => presented.push(*id),
            EntryState::Queued | EntryState::Revoked => {}
        }
    }
    for id in &presented {
        reg.active.remove(id);
    }
    presented.sort_unstable();
    out.presented = presented;
    out.revoked.sort_unstable();
    let (mine, others): (Vec<_>, Vec<_>) = std::mem::take(&mut reg.errors)
        .into_iter()
        .partition(|(owner, _)| pred(owner));
    reg.errors = others;
    out.errors = mine.into_iter().map(|(_, message)| message).collect();
    out
}

/// Drop the recordings and fixture files of every owner `pred` selects.
/// Returns the files it left in place.
pub fn forget(pred: impl Fn(&Owner) -> bool) -> Vec<String> {
    let paths: Vec<TempFile> = {
        let mut reg = registry();
        reg.recorded
            .retain(|(owner, _)| !owner.as_ref().is_some_and(&pred));
        let (mine, others): (Vec<_>, Vec<_>) = std::mem::take(&mut reg.temp_files)
            .into_iter()
            .partition(|(owner, _)| owner.as_ref().is_some_and(&pred));
        reg.temp_files = others;
        mine.into_iter().map(|(_, path)| path).collect()
    };
    paths.into_iter().filter_map(TempFile::remove).collect()
}

/// Drop every dev session booking: the dev connection is gone, or `lxdev`
/// cleared them.
pub fn drop_dev() {
    clear_where(Owner::is_dev);
}

fn clear_where(pred: impl Fn(&Owner) -> bool) {
    let _ = reclaim(&pred);
    forget(&pred);
}

/// A run holds the dialog operator: dev bookings stand aside until it ends.
pub fn hold_run(run_id: &str) {
    registry().held_runs.insert(run_id.to_string());
}

/// The run ended: its answers, recordings and hold go.
pub fn end_run(run_id: &str) {
    {
        let mut reg = registry();
        reg.held_runs.remove(run_id);
        reg.closed.retain(|(run, _)| run != run_id);
        reg.ended.insert(run_id.to_string());
    }
    clear_where(|owner| owner.of_run(run_id));
}

/// Where a shown answer stands; `None` once it left the registry.
pub fn state(id: u64) -> Option<EntryState> {
    let reg = registry();
    if reg
        .queues
        .values()
        .any(|queue| queue.iter().any(|entry| entry.id == id))
    {
        return Some(EntryState::Queued);
    }
    reg.active.get(&id).map(|active| active.state)
}

/// Misuse attached to `owner` outside the queue (a booked answer the platform
/// never read, a second read in one scope).
pub(crate) fn report(owner: &Owner, message: String) {
    registry().error(owner, message);
}

/// What a scope found at the head of its queues.
pub(crate) enum Head {
    Empty,
    Booked(Owner, SystemDialogAnswer),
    Shown(u64, Owner),
}

/// Take the head for a scope presenting a dialog that reads `kinds`; later
/// kinds are read only when the earlier queues are empty. A shown head turns
/// `Arming`.
pub(crate) fn take_head(appid: &str, kinds: &[&'static str]) -> Head {
    let mut reg = registry();
    for queue_kind in kinds {
        let Some(entry) = reg.pop_head(appid, queue_kind) else {
            continue;
        };
        return match entry.booking {
            Booking::Booked(answer) => Head::Booked(entry.owner, answer),
            Booking::Shown => {
                reg.active.insert(
                    entry.id,
                    Active {
                        owner: entry.owner.clone(),
                        state: EntryState::Arming,
                    },
                );
                Head::Shown(entry.id, entry.owner)
            }
        };
    }
    Head::Empty
}

/// The final authority check: `id` is still arming and `authorize` agrees.
/// Under the registry lock, so a reclaim either revoked it before or sees it presented.
pub(crate) fn confirm_presented(id: u64, authorize: impl FnOnce() -> bool) -> bool {
    let mut reg = registry();
    let Some(active) = reg.active.get_mut(&id) else {
        return false;
    };
    if active.state != EntryState::Arming || !authorize() {
        reg.active.remove(&id);
        return false;
    }
    active.state = EntryState::Presented;
    true
}

/// A shown answer is done at the platform edge.
pub(crate) fn finish(id: u64) {
    registry().active.remove(&id);
}

// ------------------------------- presenter -------------------------------

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What a shown answer's dialog is about to present.
#[derive(Clone, Debug)]
pub struct Presentation {
    pub kind: &'static str,
    pub appid: String,
    /// The request as the app made it (`suggestedName`, `filters`).
    pub request: Value,
}

/// A shown answer the dev session armed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Armed {
    pub entry: u64,
    pub request_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelReason {
    /// Arming failed or timed out; nothing was presented.
    ArmFailed,
    /// The final authority check failed; nothing was presented.
    Revoked,
    /// The presenting future was dropped before it settled.
    Dropped,
    /// `complete` did not finish in its bound.
    CompletionLost,
}

impl CancelReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ArmFailed => "armFailed",
            Self::Revoked => "revoked",
            Self::Dropped => "dropped",
            Self::CompletionLost => "completionLost",
        }
    }
}

/// The dev session's side of a shown answer.
pub trait Presenter: Send + Sync {
    /// Ask the dev session to answer the dialog about to appear.
    fn arm(
        &self,
        entry: u64,
        presentation: Presentation,
    ) -> BoxFuture<'static, Result<Armed, lingxia_error::Error>>;
    /// The booking's attempt still holds the operator. Called under the
    /// registry lock: it must not call into this module.
    fn authorize(&self, entry: u64) -> bool;
    /// The final check passed; the platform presents now.
    fn presented(&self, entry: u64);
    /// Fire-and-forget and idempotent.
    fn cancel(&self, entry: u64, armed: Option<&Armed>, why: CancelReason);
    /// A drive that never completed may still be running in the dev session: make sure it is
    /// gone before the next dialog may present. Awaited with the presentation gate held.
    fn abandon(&self, entry: u64, why: CancelReason) -> BoxFuture<'static, ()> {
        let _ = (entry, why);
        Box::pin(async {})
    }
    /// The platform's call settled with `outcome`. `Ok` only when the outcome is affirmatively
    /// the one the test arranged; a caller that can give its result back accepts nothing else.
    fn complete(
        &self,
        armed: Armed,
        outcome: crate::dialog_scope::DialogOutcome,
    ) -> BoxFuture<'static, Result<(), lingxia_error::Error>>;
}

static PRESENTER: RwLock<Option<Arc<dyn Presenter>>> = RwLock::new(None);

pub fn set_presenter(presenter: Option<Arc<dyn Presenter>>) {
    *PRESENTER.write().unwrap_or_else(|p| p.into_inner()) = presenter;
}

pub(crate) fn presenter() -> Option<Arc<dyn Presenter>> {
    PRESENTER.read().unwrap_or_else(|p| p.into_inner()).clone()
}

/// Deletes the exact document a shown save created, through the app's own
/// grant, then forgets its handle.
pub trait DocumentReclaimer: Send + Sync {
    fn delete_and_forget(
        &self,
        appid: &str,
        grant: &str,
    ) -> BoxFuture<'static, Result<(), lingxia_error::Error>>;
}

static RECLAIMER: RwLock<Option<Arc<dyn DocumentReclaimer>>> = RwLock::new(None);

pub fn set_document_reclaimer(reclaimer: Option<Arc<dyn DocumentReclaimer>>) {
    *RECLAIMER.write().unwrap_or_else(|p| p.into_inner()) = reclaimer;
}

pub fn document_reclaimer() -> Option<Arc<dyn DocumentReclaimer>> {
    RECLAIMER.read().unwrap_or_else(|p| p.into_inner()).clone()
}

// ------------------------------ platform edge -----------------------------

fn resolve_booked_files(
    mut files: Vec<String>,
    data: Option<&str>,
    ext: &str,
) -> Result<Vec<String>, lingxia_error::Error> {
    if let Some(kind) = data {
        if kind != "empty" {
            return Err(lingxia_error::Error::invalid_arg(format!(
                "unknown system dialog fixture data '{kind}' (expected 'empty')"
            )));
        }
        if files.is_empty() {
            static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
            let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let name = format!(
                "lingxia-system-answer-empty-{}-{n}.{ext}",
                std::process::id()
            );
            let path = std::env::temp_dir().join(name);
            std::fs::write(&path, []).map_err(|err| {
                lingxia_error::Error::internal(format!(
                    "failed to materialize empty fixture file {}: {err}",
                    path.display()
                ))
            })?;
            remember_temp(path.clone());
            files.push(path.to_string_lossy().into_owned());
        }
    }
    Ok(files)
}

/// A file a booked answer staged, and the private directory it sits in when the booking made one.
#[derive(Debug, Clone)]
enum TempFile {
    Path(std::path::PathBuf),
    Created {
        file: crate::path_file_handle::CreatedFile,
        dir: Option<std::path::PathBuf>,
    },
}

impl TempFile {
    /// What was left in place, when the file at its path is not provably this booking's.
    fn remove(self) -> Option<String> {
        match self {
            TempFile::Path(path) => {
                let _ = std::fs::remove_file(path);
                None
            }
            TempFile::Created { file, dir } => {
                // Only the file this booking created; anything else at the path stays.
                let left = match file.remove() {
                    Ok(()) => None,
                    Err(left) => Some(format!("the booked save {left}")),
                };
                if let Some(dir) = dir {
                    let _ = std::fs::remove_dir(dir);
                }
                left
            }
        }
    }
}

fn remember_temp(path: std::path::PathBuf) {
    remember(TempFile::Path(path));
}

fn remember(file: TempFile) {
    let owner = crate::dialog_scope::scope_owner();
    registry().temp_files.push((owner, file));
}

/// Exactly one normal path component on every platform: no separator, drive prefix, UNC
/// root, alternate stream (`:`), or name Windows reserves or trims.
fn safe_file_name(name: &str) -> bool {
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let mut components = std::path::Path::new(name).components();
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('.')
        && !name.ends_with(['.', ' '])
        && !name.chars().any(|c| {
            matches!(c, '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*') || c.is_control()
        })
        && !RESERVED
            .iter()
            .any(|reserved| stem.eq_ignore_ascii_case(reserved))
        && matches!(
            (components.next(), components.next()),
            (Some(std::path::Component::Normal(part)), None) if part == name
        )
}

/// A new private directory for one booked save.
fn booking_dir() -> Result<std::path::PathBuf, lingxia_error::Error> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!(
        "lingxia-booked-save-{}-{}-{nanos}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    #[cfg(unix)]
    let builder = {
        let mut builder = std::fs::DirBuilder::new();
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder
    };
    #[cfg(not(unix))]
    let builder = std::fs::DirBuilder::new();
    // `create`, not `create_all`: an existing directory is someone else's.
    builder
        .create(&dir)
        .map_err(|err| lingxia_error::Error::io(format!("booked save directory: {err}")))?;
    Ok(dir)
}

/// The booked save's file: `target` as the answer named it, or the app's suggested name in a new
/// private directory. Either is created, never replaced.
fn save_booked(
    target: Option<std::path::PathBuf>,
    suggested_name: &str,
    payload: crate::traits::file_handle::SavePayload,
) -> Result<
    (
        crate::traits::file_handle::OpenedFileHandle,
        crate::traits::file_handle::FileHandleStamp,
    ),
    lingxia_error::Error,
> {
    if let Some(target) = target {
        let (opened, stamp, _) = crate::path_file_handle::save_exclusive_path(&target, payload)?;
        return Ok((opened, stamp));
    }
    let name = suggested_name.trim();
    if !safe_file_name(name) {
        return Err(lingxia_error::Error::invalid_arg(format!(
            "pick.saveFile: {name:?} is not one safe file name"
        )));
    }
    let dir = booking_dir()?;
    match crate::path_file_handle::save_exclusive_path(&dir.join(name), payload) {
        Ok((opened, stamp, file)) => {
            remember(TempFile::Created {
                file,
                dir: Some(dir),
            });
            Ok((opened, stamp))
        }
        Err(error) => {
            let _ = std::fs::remove_dir(&dir);
            Err(error)
        }
    }
}

/// Platform-edge hook for `pick_file`.
pub fn try_pick_file(
    request: &crate::traits::file::PickFiles,
) -> Option<Result<crate::traits::file::PickedFiles, lingxia_error::Error>> {
    let answer = take("pick.file")?;
    record(
        "pick.file",
        serde_json::json!({
            "title": request.title,
            "multiple": request.multiple,
            "startIn": request.start_in,
            "filters": request.filters.iter().map(|f| serde_json::json!({
                "name": f.name,
                "extensions": f.extensions,
            })).collect::<Vec<_>>(),
        }),
    );
    if answer.denied {
        return Some(Err(lingxia_error::Error::new(
            lingxia_error::code::PERMISSION_DENIED,
            "pick.file permission denied",
        )));
    }
    if answer.over_limit {
        return Some(Err(lingxia_error::Error::invalid_arg(
            "selected files exceed limit",
        )));
    }
    if answer.cancel {
        return Some(Ok(crate::traits::file::PickedFiles::Dismissed));
    }
    let files = match resolve_booked_files(answer.files, answer.data.as_deref(), "bin") {
        Ok(files) => files,
        Err(err) => return Some(Err(err)),
    };
    Some(Ok(crate::traits::file::PickedFiles::Chosen(
        files
            .into_iter()
            .map(|path| crate::traits::file::PickedPath {
                name: std::path::Path::new(&path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_owned),
                path,
                size: None,
            })
            .collect(),
    )))
}

/// Platform-edge hook for `open_file_handle` (`pick.file({ mode: 'readwrite' })`).
pub fn try_open_file_handle(
    request: &crate::traits::file_handle::OpenFileHandle,
) -> Option<
    Result<
        crate::traits::UserChoice<crate::traits::file_handle::OpenedFileHandle>,
        lingxia_error::Error,
    >,
> {
    let answer = take("pick.file.readwrite")?;
    record(
        "pick.file.readwrite",
        serde_json::json!({
            "filters": request.filters.iter().map(|f| serde_json::json!({
                "name": f.name,
                "extensions": f.extensions,
            })).collect::<Vec<_>>(),
        }),
    );
    if answer.denied {
        return Some(Err(lingxia_error::Error::new(
            lingxia_error::code::PERMISSION_DENIED,
            "pick.file.readwrite permission denied",
        )));
    }
    if answer.cancel {
        return Some(Ok(crate::traits::UserChoice::Dismissed));
    }
    let files = match resolve_booked_files(answer.files, answer.data.as_deref(), "md") {
        Ok(files) => files,
        Err(err) => return Some(Err(err)),
    };
    let Some(first) = files.into_iter().next() else {
        return Some(Ok(crate::traits::UserChoice::Dismissed));
    };
    Some(Ok(crate::traits::UserChoice::Chosen(
        crate::path_file_handle::opened_from_path(std::path::Path::new(&first)),
    )))
}

/// Platform-edge hook for `save_file_handle` (`pick.saveFile`).
pub fn try_save_file_handle(
    request: &crate::traits::file_handle::SaveFileHandle,
) -> Option<
    Result<
        crate::traits::UserChoice<(
            crate::traits::file_handle::OpenedFileHandle,
            crate::traits::file_handle::FileHandleStamp,
        )>,
        lingxia_error::Error,
    >,
> {
    let answer = take("pick.saveFile")?;
    record(
        "pick.saveFile",
        serde_json::json!({
            "suggestedName": request.suggested_name,
            "filters": request.filters.iter().map(|f| serde_json::json!({
                "name": f.name,
                "extensions": f.extensions,
            })).collect::<Vec<_>>(),
        }),
    );
    if answer.denied {
        return Some(Err(lingxia_error::Error::new(
            lingxia_error::code::PERMISSION_DENIED,
            "pick.saveFile permission denied",
        )));
    }
    if answer.cancel {
        return Some(Ok(crate::traits::UserChoice::Dismissed));
    }
    let target = answer
        .files
        .into_iter()
        .next()
        .map(std::path::PathBuf::from);
    Some(
        save_booked(target, &request.suggested_name, request.payload.clone())
            .map(crate::traits::UserChoice::Chosen),
    )
}

/// Platform-edge hook for `openFile` (`Files::open_in_other_app`).
pub fn try_open_file(
    request: &crate::traits::file::OpenFile,
) -> Option<Result<(), lingxia_error::Error>> {
    let answer = take("openFile")?;
    record(
        "openFile",
        serde_json::json!({
            "path": request.path,
            "mimeType": request.mime_type,
        }),
    );
    if answer.denied {
        return Some(Err(lingxia_error::Error::new(
            lingxia_error::code::PERMISSION_DENIED,
            "openFile permission denied",
        )));
    }
    Some(Ok(()))
}

/// Platform-edge hook for `share` (`Share::share`).
pub fn try_share(
    request: &crate::traits::share::ShareRequest,
) -> Option<Result<crate::traits::share::ShareOutcome, lingxia_error::Error>> {
    let answer = take("share")?;
    record(
        "share",
        serde_json::json!({
            "title": request.title,
            "text": request.text,
            "url": request.url,
            "files": request.files,
        }),
    );
    if answer.denied {
        return Some(Err(lingxia_error::Error::new(
            lingxia_error::code::PERMISSION_DENIED,
            "share permission denied",
        )));
    }
    Some(Ok(crate::traits::share::ShareOutcome::from_completed(
        Some(!answer.cancel),
    )))
}

/// Platform-edge hook for `pick.media` and `pick.capture` (`MediaService::pick_media`).
pub fn try_pick_media(
    request: &crate::traits::media_interaction::PickMediaRequest,
) -> Option<Result<String, lingxia_error::Error>> {
    use crate::traits::media_interaction::{CameraFacing, MediaSource, PickMediaMode};
    let is_capture = request.source_types.as_slice() == [MediaSource::Camera];
    let kind = if is_capture {
        "pick.capture"
    } else {
        "pick.media"
    };
    let answer = take(kind).or_else(|| if is_capture { take("pick.media") } else { None })?;
    let mode = match request.mode {
        PickMediaMode::Images => "images",
        PickMediaMode::Videos => "videos",
        PickMediaMode::Mix => "mix",
    };
    let sources: Vec<&str> = request
        .source_types
        .iter()
        .map(|s| match s {
            MediaSource::Album => "album",
            MediaSource::Camera => "camera",
        })
        .collect();
    let camera = request.camera_facing.map(|c| match c {
        CameraFacing::Front => "front",
        CameraFacing::Back => "back",
    });
    record(
        kind,
        serde_json::json!({
            "maxCount": request.max_count,
            "mode": mode,
            "sourceTypes": sources,
            "maxDurationSeconds": request.max_duration_seconds,
            "cameraFacing": camera,
        }),
    );
    if answer.denied {
        return Some(Err(lingxia_error::Error::new(
            lingxia_error::code::PERMISSION_DENIED,
            format!("{kind} permission denied"),
        )));
    }
    if answer.over_limit {
        return Some(Err(lingxia_error::Error::invalid_arg(
            "selected media exceeds maxCount",
        )));
    }
    if answer.cancel {
        return Some(Err(crate::error::user_dismissed(format!(
            "{kind} canceled"
        ))));
    }
    let media_ext = if request.mode == PickMediaMode::Videos {
        "mp4"
    } else {
        "png"
    };
    let booked_files = match resolve_booked_files(answer.files, answer.data.as_deref(), media_ext) {
        Ok(files) => files,
        Err(err) => return Some(Err(err)),
    };
    let files: Vec<Value> = booked_files
        .into_iter()
        .map(|path| {
            let ext = std::path::Path::new(&path)
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase());
            let file_type = match ext.as_deref() {
                Some("mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v") => "video",
                _ => "image",
            };
            let file_name = std::path::Path::new(&path)
                .file_name()
                .and_then(|n| n.to_str())
                .map(ToString::to_string);
            serde_json::json!({
                "uri": path,
                "fileType": file_type,
                "isOriginal": true,
                "fileExt": ext,
                "fileName": file_name,
            })
        })
        .collect();
    Some(Ok(Value::Array(files).to_string()))
}

/// Platform-edge hook for `pick.code` (`MediaService::scan_code`).
pub fn try_scan_code(
    request: &crate::traits::media_interaction::ScanCodeRequest,
) -> Option<Result<String, lingxia_error::Error>> {
    let answer = take("pick.code")?;
    let scan_types: Vec<&str> = request.scan_types.iter().map(|t| t.as_str()).collect();
    record(
        "pick.code",
        serde_json::json!({
            "onlyFromCamera": request.only_from_camera,
            "scanTypes": scan_types,
        }),
    );
    if answer.denied {
        return Some(Err(lingxia_error::Error::new(
            lingxia_error::code::PERMISSION_DENIED,
            "pick.code permission denied",
        )));
    }
    if answer.cancel {
        return Some(Err(crate::error::user_dismissed("pick.code canceled")));
    }
    let result = answer.text.unwrap_or_default();
    Some(Ok(serde_json::json!({
        "scanResult": result,
        "scanType": "qr_code",
    })
    .to_string()))
}

/// Platform-edge hook for `openExternal` (`Links::open_url` with an external target).
pub fn try_open_external(
    req: &crate::traits::app_runtime::OpenUrlRequest,
) -> Option<Result<(), lingxia_error::Error>> {
    let answer = take("openExternal")?;
    record(
        "openExternal",
        serde_json::json!({
            "url": req.url,
        }),
    );
    if answer.denied {
        return Some(Err(lingxia_error::Error::new(
            lingxia_error::code::PERMISSION_DENIED,
            "openExternal permission denied",
        )));
    }
    // `openExternal` settles once the system has taken the URL; no host reports a dismissal.
    if answer.cancel {
        return Some(Err(lingxia_error::Error::invalid_arg(
            "openExternal has no prompt to cancel; book {} or { denied: true }",
        )));
    }
    Some(Ok(()))
}
