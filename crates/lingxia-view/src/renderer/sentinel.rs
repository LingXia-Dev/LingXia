//! GPU-initialization crash sentinel. A vendor shader compiler that segfaults
//! cannot be caught, so the first pipeline compilation of a process is
//! recorded in a persistent store and cleared once a GPU frame reaches the
//! screen. A probation left by a process that died there is a strike; a second
//! strike in a row for the same adapter blocks it, so one bad cold start does
//! not cost the GPU route. A platform supplies the store, and tells a driver's
//! crash from any other end where it can.
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

#[cfg(any(target_vendor = "apple", windows))]
mod fault;

/// Persists one record across processes, e.g. a file in app-private storage.
pub trait SentinelStore: Send + Sync {
    fn read(&self) -> Option<String>;
    fn write(&self, record: &str) -> Result<(), String>;
    fn clear(&self);
    /// Whether the process that left a probation died in its GPU work, where the platform can
    /// tell. Elsewhere every death counts, and a strike only for a day.
    fn faulted(&self) -> Option<bool> {
        None
    }
    /// The calling thread starts GPU work on probation, or has ended it.
    fn guard(&self, on: bool) {
        let _ = on;
    }
}

/// Why a page renders on the CPU, if it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fallback {
    /// A previous process died while this adapter's driver compiled our pipelines.
    Driver,
}

/// Two kills far apart are not a crashing driver.
const STRIKE_TTL_SECS: u64 = 24 * 60 * 60;

/// Persisted as lines: `probation <adapter>` at most once, `strike <unix secs> <adapter>`,
/// then `blocked <adapter>`.
#[derive(Default)]
struct Record {
    probation: Option<String>,
    /// Probation of a process stopped normally before its first present.
    paused: bool,
    strikes: Vec<(u64, String)>,
    blocked: Vec<String>,
}

impl Record {
    fn parse(text: &str) -> Self {
        let mut record = Self::default();
        for line in text.lines() {
            match line.split_once(' ') {
                Some(("probation", adapter)) => record.probation = Some(adapter.into()),
                Some(("paused", adapter)) => {
                    record.probation = Some(adapter.into());
                    record.paused = true;
                }
                Some(("blocked", adapter)) => record.blocked.push(adapter.into()),
                Some(("strike", rest)) => {
                    if let Some((at, adapter)) = rest.split_once(' ')
                        && let Ok(at) = at.parse()
                    {
                        record.strikes.push((at, adapter.into()));
                    }
                }
                _ => {}
            }
        }
        record
    }

    fn encode(&self) -> String {
        let mut text = String::new();
        if let Some(adapter) = &self.probation {
            let state = if self.paused { "paused" } else { "probation" };
            text.push_str(&format!("{state} {adapter}\n"));
        }
        for (at, adapter) in &self.strikes {
            text.push_str(&format!("strike {at} {adapter}\n"));
        }
        for adapter in &self.blocked {
            text.push_str(&format!("blocked {adapter}\n"));
        }
        text
    }

    fn is_empty(&self) -> bool {
        self.probation.is_none() && self.strikes.is_empty() && self.blocked.is_empty()
    }
}

#[derive(Default)]
struct State {
    record: Record,
    /// Adapters that presented a GPU frame in this process.
    proven: HashSet<String>,
    /// A previous process died during GPU initialization twice in a row.
    inherited: bool,
    /// A known-crashing driver was refused in this process.
    refused: bool,
}

pub struct Sentinel {
    store: Box<dyn SentinelStore>,
    state: Mutex<State>,
    /// Lock-free fast path for the primary adapter once its first GPU frame has presented.
    first_proven: OnceLock<String>,
}

impl Sentinel {
    pub fn new(store: Box<dyn SentinelStore>) -> Self {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        Self::at(store, now)
    }

    /// `new` with the launch time given, in unix seconds.
    pub fn at(store: Box<dyn SentinelStore>, now: u64) -> Self {
        let read = store.read().unwrap_or_default();
        let mut record = Record::parse(&read);
        let faulted = store.faulted();
        if faulted.is_none() {
            record
                .strikes
                .retain(|(at, _)| now.saturating_sub(*at) < STRIKE_TTL_SECS);
        }
        // A record still on probation means its process died before presenting.
        let mut inherited = false;
        let paused = std::mem::take(&mut record.paused);
        if let Some(adapter) = record
            .probation
            .take()
            .filter(|_| !paused && faulted.unwrap_or(true))
        {
            if record.strikes.iter().any(|(_, struck)| *struck == adapter) {
                record.strikes.retain(|(_, struck)| *struck != adapter);
                if !record.blocked.contains(&adapter) {
                    record.blocked.push(adapter);
                }
                inherited = true;
            } else {
                log::warn!(target: "lingxia_view", "the last start ended before {adapter} had drawn a frame (1 of 2)");
                record.strikes.push((now, adapter));
            }
        }
        for adapter in &record.blocked {
            log::warn!(target: "lingxia_view", "two starts in a row ended before {adapter} had drawn a frame: drawing without it until the driver, the app or LingXia is updated");
        }
        if record.encode() != read {
            if record.is_empty() {
                store.clear();
            } else {
                let _ = store.write(&record.encode());
            }
        }
        Self {
            store,
            state: Mutex::new(State {
                record,
                proven: HashSet::new(),
                inherited,
                refused: false,
            }),
            first_proven: OnceLock::new(),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Before compiling pipelines on `adapter`; false when it must not be used.
    pub fn arm(&self, adapter: &str) -> bool {
        let adapter = &one_line(adapter);
        let mut state = self.state();
        if known_crashing(adapter) {
            state.refused = true;
            return false;
        }
        if state.proven.contains(adapter) || state.record.probation.as_deref() == Some(adapter) {
            return true;
        }
        if state
            .record
            .blocked
            .iter()
            .any(|blocked| blocked == adapter)
        {
            return false;
        }
        // One adapter at a time; a second waits for the first to prove itself.
        if state.record.probation.is_some() {
            return false;
        }
        state.record.probation = Some(adapter.into());
        if self.store.write(&state.record.encode()).is_err() {
            // Without a record a crash would loop; stay off this adapter.
            state.record.probation = None;
            return false;
        }
        self.store.guard(true);
        true
    }

    /// Whether `adapter` is refused: a known-crashing driver or one blocked on record.
    pub fn blocked(&self, adapter: &str) -> bool {
        let adapter = one_line(adapter);
        known_crashing(&adapter) || self.state().record.blocked.contains(&adapter)
    }

    /// A GPU frame from `adapter` reached the screen; its strikes are forgiven.
    pub fn presented(&self, adapter: &str) {
        if self.first_proven.get().is_some_and(|a| a == adapter) {
            return;
        }
        let adapter_line = one_line(adapter);
        if self
            .first_proven
            .get()
            .is_some_and(|a| a == adapter_line.as_str())
        {
            return;
        }
        let mut state = self.state();
        if !state.proven.insert(adapter_line.clone()) {
            return;
        }
        state
            .record
            .strikes
            .retain(|(_, struck)| struck != adapter_line.as_str());
        if state.record.probation.as_deref() == Some(adapter_line.as_str()) {
            self.end(&mut state, &adapter_line);
        } else {
            self.persist(&state);
        }
        let _ = self.first_proven.set(adapter_line);
    }

    /// The platform stopped GPU work on a normal path before a first present: a
    /// process that dies while stopped did not crash in the driver.
    pub fn interrupted(&self) {
        self.set_paused(true);
    }

    /// GPU work resumes; an open probation guards it again.
    pub fn resumed(&self) {
        self.set_paused(false);
    }

    fn set_paused(&self, paused: bool) {
        let mut state = self.state();
        if state.record.probation.is_some() && state.record.paused != paused {
            state.record.paused = paused;
            self.persist(&state);
        }
    }

    /// The adapter's GPU attach failed without crashing; release its probation.
    pub fn released(&self, adapter: &str) {
        let adapter = &one_line(adapter);
        let mut state = self.state();
        self.end(&mut state, adapter);
    }

    /// GPU work gave up on a panic: whatever was on probation did not crash.
    pub fn abandoned(&self) {
        let mut state = self.state();
        if let Some(adapter) = state.record.probation.clone() {
            self.end(&mut state, &adapter);
        }
    }

    fn end(&self, state: &mut State, adapter: &str) {
        if state.record.probation.as_deref() != Some(adapter) {
            return;
        }
        self.store.guard(false);
        state.record.probation = None;
        state.record.paused = false;
        self.persist(state);
    }

    fn persist(&self, state: &State) {
        if state.record.is_empty() {
            self.store.clear();
        } else {
            let _ = self.store.write(&state.record.encode());
        }
    }

    /// Set when some adapter is blocked, whichever backend now renders.
    pub fn fallback(&self) -> Option<Fallback> {
        let state = self.state();
        (state.inherited || state.refused || !state.record.blocked.is_empty())
            .then_some(Fallback::Driver)
    }
}

/// The record is line-based, and some drivers report multi-line build info (Adreno).
fn one_line(adapter: &str) -> String {
    adapter.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) const MALEOON_910: &str = "Vulkan|19e5:10001000|Maleoon 910|Maleoon 910|V100R001C10B221";

/// The tested Maleoon 910 driver build, including builds that carry a hash suffix
/// after the build number (for example `V100R001C10B221.5cd68d...`).
pub(crate) fn is_maleoon_910(adapter: &str) -> bool {
    adapter
        .strip_prefix(MALEOON_910)
        .is_some_and(|rest| rest.starts_with('|') || rest.starts_with('.'))
}

/// The Maleoon 910 driver build tested on HarmonyOS.
pub(crate) fn is_harmony_maleoon(adapter: &str) -> bool {
    adapter.starts_with("Vulkan|19e5:10001000|Maleoon 910|Maleoon 910|B312|")
}

/// Drivers whose shader compiler or descriptor-layout path crashes on stock wgpu: every Huawei
/// Maleoon (vendor 0x19e5) but the two tested on a device, each with the workarounds it needs
/// linked. On Android those are the constant-lod0 and flattened-atomics shaders and the layout
/// without empty binding flags; HarmonyOS's build 312 needs only the last.
fn known_crashing(adapter: &str) -> bool {
    adapter.starts_with("Vulkan|19e5:")
        && adapter.contains("|Maleoon")
        && !(is_maleoon_910(adapter) && adapter.ends_with("|lod0+bflags+flatac")
            || is_harmony_maleoon(adapter) && adapter.ends_with("|bflags"))
}

static INSTALLED: OnceLock<Sentinel> = OnceLock::new();

/// Install the process sentinel once; later calls keep the first store.
pub fn install(store: Box<dyn SentinelStore>) {
    let _ = INSTALLED.set(Sentinel::new(store));
}

/// Installs a store in `dir` for a desktop or iPhone process, which ends on probation for many
/// reasons besides the driver: only a fault of the thread that does the GPU work is a strike.
#[cfg(any(target_vendor = "apple", windows))]
pub fn install_for_faults(dir: &std::path::Path) {
    match fault::FaultStore::open(dir.join("lingxia-gpu-sentinel")) {
        Ok(store) => {
            let record = store.path().display().to_string();
            install(Box::new(store));
            if fallback().is_some() {
                log::warn!(target: "lingxia_view", "the GPU crash record is {record}");
            }
        }
        Err(error) => log::warn!(target: "lingxia_view", "no GPU crash record: {error}"),
    }
}

/// Whether a store is installed, so a crash while compiling would be on record.
pub fn installed() -> bool {
    INSTALLED.get().is_some()
}

/// Without an installed store only known-crashing drivers are refused.
pub fn arm(adapter: &str) -> bool {
    match INSTALLED.get() {
        Some(sentinel) => sentinel.arm(adapter),
        None => !known_crashing(adapter),
    }
}

/// Whether `adapter` would be refused, without arming anything.
pub fn blocked(adapter: &str) -> bool {
    match INSTALLED.get() {
        Some(sentinel) => sentinel.blocked(adapter),
        None => known_crashing(adapter),
    }
}

pub fn presented(adapter: &str) {
    if let Some(sentinel) = INSTALLED.get() {
        sentinel.presented(adapter);
    }
}

pub fn released(adapter: &str) {
    if let Some(sentinel) = INSTALLED.get() {
        sentinel.released(adapter);
    }
}

/// GPU work gave up on a panic, which is no crash.
pub fn abandoned() {
    if let Some(sentinel) = INSTALLED.get() {
        sentinel.abandoned();
    }
}

pub fn interrupted() {
    if let Some(sentinel) = INSTALLED.get() {
        sentinel.interrupted();
    }
}

pub fn resumed() {
    if let Some(sentinel) = INSTALLED.get() {
        sentinel.resumed();
    }
}

pub fn fallback() -> Option<Fallback> {
    INSTALLED.get().and_then(Sentinel::fallback)
}

/// Written beside and renamed over: a process killed mid-write keeps the old record, blocked
/// drivers included.
fn replace(path: &std::path::Path, record: &str, sync: bool) -> std::io::Result<()> {
    use std::io::Write;
    let mut staged = path.as_os_str().to_owned();
    staged.push(".new");
    let staged = std::path::PathBuf::from(staged);
    let mut file = std::fs::File::create(&staged)?;
    file.write_all(record.as_bytes())?;
    if sync {
        file.sync_all()?;
    }
    drop(file);
    std::fs::rename(&staged, path)
}

/// A store backed by one file.
pub struct FileStore(pub std::path::PathBuf);

impl SentinelStore for FileStore {
    fn read(&self) -> Option<String> {
        std::fs::read_to_string(&self.0).ok()
    }
    fn write(&self, record: &str) -> Result<(), String> {
        replace(&self.0, record, true).map_err(|e| e.to_string())
    }
    fn clear(&self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(test)]
#[path = "tests/sentinel.rs"]
mod tests;
