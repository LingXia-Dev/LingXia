//! Editable external file handles (`FileHandle`): the durable per-app registry, version hashing,
//! `lx.pick.file({ mode: 'readwrite' })`, `lx.pick.saveFile`, `lx.fs.handle` and `lx.fs.handles`.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

use lingxia_error::Error;
use lingxia_platform::traits::UserChoice;
use lingxia_platform::traits::file::FileDialogFilter;
use lingxia_platform::traits::file_handle::{
    DialogStartIn, FileHandleGrant, FileHandleStamp, FileHandles, OpenFileHandle, OpenedFileHandle,
    SaveFileHandle, SavePayload,
};
use lxapp::LxApp;
use lxapp::file_handle_store::{self as store, StoredContent, StoredHandle, StoredRacy};
use rong::{
    Class, HostError, JSArrayBuffer, JSContext, JSObject, JSResult, JSTypedArray, JSValue,
    js_class, js_method,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::dialog_scope_kinds as kinds;
use crate::dismissal::canceled;
use crate::i18n::{js_error, js_internal_error, js_invalid_parameter_error};
use serde_json::json;

pub(crate) const FILE_HANDLE_MAX_BYTES: u64 = 16 * 1024 * 1024;
/// An observation this close to the file's mtime cannot rule out a later edit inside the same
/// timestamp tick (whole seconds on FAT, HFS+ and HarmonyOS). Measured on this device's clock: a
/// provider this far or more behind it makes no record, and a same-tick edit there goes unseen.
const RACY_WINDOW_NS: i128 = 2_000_000_000;
/// Stored handles per (app, plugin) and per host. On Android the SDK bounds read-only picks' grants
/// so both stay under the OS's 128 persisted URI grants.
const MAX_SCOPE_HANDLES: usize = 64;
const MAX_HOST_HANDLES: usize = 100;
/// A use moves `lastUsedMs` in memory at once, on disk at most this often.
const LAST_USED_WRITE_MS: u64 = 10 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum StoreId {
    /// The app's `file-handles.json`: one per app, channel and data profile.
    File(PathBuf),
    /// An app without storage: its handles last this launch.
    Memory(String),
}

/// Who a handle belongs to: an app's store, and the plugin inside it if any.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Scope {
    store: StoreId,
    plugin: Option<String>,
}

impl Scope {
    fn of(lxapp: &LxApp, plugin_id: Option<&str>) -> Self {
        let store = store::store_path(&lxapp.storage_file_path)
            .map(StoreId::File)
            .unwrap_or_else(|| StoreId::Memory(lxapp.appid.clone()));
        Self {
            store,
            plugin: plugin_id.map(str::to_string),
        }
    }
}

fn host_stores(lxapp: &LxApp) -> Vec<PathBuf> {
    store::host_store_paths(&lxapp.app_data_dir())
}

/// The first content seen under a racy mtime, kept so a later edit in its tick is told apart by
/// its bytes whatever its size.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RacyObservation {
    modified_ns: i128,
    digest: String,
}

#[derive(Debug)]
struct HandleState {
    grant: FileHandleGrant,
    /// The file's name as last picked or reported; a rename reaches it.
    name: String,
    /// The retained grant the store keeps naming until a re-pick's `grant` is retained.
    stored_grant: Option<FileHandleGrant>,
    identity: Option<String>,
    racy: Option<RacyObservation>,
    last_content: Option<StoredContent>,
    last_used_ms: u64,
    stored_used_ms: u64,
    /// Retained and meant for the store; otherwise it lasts this launch.
    durable: bool,
    /// Its record is in the store file as last written: what a restart finds.
    stored: bool,
    /// Used this launch: evicted only after every handle that was not.
    live: bool,
    /// Forgotten or evicted: a `FileHandle` still holding it rejects `E_NOT_FOUND`.
    gone: bool,
    /// A stored field other than `lastUsedMs` changed since the last store write.
    dirty: bool,
}

impl HandleState {
    fn set_name(&mut self, name: String) {
        if !name.is_empty() && self.name != name {
            self.name = name;
            self.dirty = true;
        }
    }
}

pub(crate) struct RegisteredHandle {
    id: String,
    scope: Scope,
    mime_type: String,
    state: Mutex<HandleState>,
    /// Whether the grant was retained in this process; async so concurrent first uses share one
    /// retain, set only once one succeeds.
    activated: futures::lock::Mutex<bool>,
}

impl RegisteredHandle {
    fn new(scope: Scope, opened: OpenedFileHandle, now_ms: u64) -> Self {
        let mime_type = opened
            .mime_type
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| mime_from_name(&opened.name));
        Self {
            id: Uuid::new_v4().to_string(),
            scope,
            mime_type,
            state: Mutex::new(HandleState {
                grant: opened.grant,
                name: opened.name,
                stored_grant: None,
                identity: opened.identity,
                racy: None,
                last_content: None,
                last_used_ms: now_ms,
                stored_used_ms: now_ms,
                durable: false,
                stored: false,
                live: true,
                gone: false,
                dirty: false,
            }),
            // A fresh pick's grant is live in this process.
            activated: futures::lock::Mutex::new(true),
        }
    }

    fn restored(store: &StoreId, record: StoredHandle) -> Self {
        let racy = record.racy.and_then(|r| {
            Some(RacyObservation {
                modified_ns: r.modified_ns.parse().ok()?,
                digest: r.digest,
            })
        });
        Self {
            id: record.id,
            scope: Scope {
                store: store.clone(),
                plugin: record.plugin,
            },
            mime_type: record.mime,
            state: Mutex::new(HandleState {
                grant: FileHandleGrant(record.grant),
                name: record.name,
                stored_grant: None,
                identity: record.identity,
                racy,
                last_content: record.last_content,
                last_used_ms: record.last_used_ms,
                stored_used_ms: record.last_used_ms,
                durable: true,
                stored: true,
                live: false,
                gone: false,
                dirty: false,
            }),
            activated: futures::lock::Mutex::new(false),
        }
    }

    fn state(&self) -> MutexGuard<'_, HandleState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn grant(&self) -> FileHandleGrant {
        self.state().grant.clone()
    }

    /// Its record is on disk: it survives a restart.
    fn persisted(&self) -> bool {
        let state = self.state();
        state.stored && !state.gone
    }

    /// Counted against the store's bounds: retained for the store, written or not yet.
    fn kept(&self) -> bool {
        let state = self.state();
        state.durable && !state.gone
    }

    /// Replaces `from` with `to`; false when a later pick replaced `from` first.
    fn swap_grant(&self, from: &FileHandleGrant, to: FileHandleGrant) -> bool {
        let mut state = self.state();
        if state.grant != *from {
            return false;
        }
        if state.grant != to {
            state.grant = to;
            state.dirty = true;
        }
        true
    }

    /// The platform retained `requested` as `got`, so the store may name it; false when a later
    /// pick replaced `requested` first.
    fn take_retained(&self, requested: &FileHandleGrant, got: FileHandleGrant) -> bool {
        if !self.swap_grant(requested, got) {
            return false;
        }
        let mut state = self.state();
        if state.stored_grant.take().is_some() {
            state.dirty = true;
        }
        true
    }

    /// Every grant this handle names: the one in use and the one its record keeps.
    fn names(&self, grant: &FileHandleGrant) -> bool {
        let state = self.state();
        state.grant == *grant || state.stored_grant.as_ref() == Some(grant)
    }

    /// The store record, marked written; [`write_store`] marks it unwritten again on failure.
    fn record(&self) -> Option<StoredHandle> {
        let mut state = self.state();
        if !state.durable || state.gone {
            return None;
        }
        state.stored_used_ms = state.last_used_ms;
        state.dirty = false;
        Some(StoredHandle {
            id: self.id.clone(),
            plugin: self.scope.plugin.clone(),
            grant: state
                .stored_grant
                .as_ref()
                .unwrap_or(&state.grant)
                .0
                .clone(),
            name: state.name.clone(),
            mime: self.mime_type.clone(),
            last_used_ms: state.last_used_ms,
            racy: state.racy.as_ref().map(|r| StoredRacy {
                modified_ns: r.modified_ns.to_string(),
                digest: r.digest.clone(),
            }),
            last_content: state.last_content.clone(),
            identity: state.identity.clone(),
        })
    }

    fn unwritten(&self) {
        let mut state = self.state();
        state.dirty = true;
        state.stored_used_ms = 0;
    }

    /// Marks a use this launch; true when the store is due a write.
    fn touch(&self, now_ms: u64) -> bool {
        let mut state = self.state();
        state.live = true;
        state.last_used_ms = state.last_used_ms.max(now_ms);
        state.durable
            && (state.dirty
                || state.last_used_ms.saturating_sub(state.stored_used_ms) >= LAST_USED_WRITE_MS)
    }

    fn ensure_present(&self) -> Result<(), Error> {
        if self.state().gone {
            return Err(Error::not_found("FileHandle was forgotten").with_reason("handleForgotten"));
        }
        Ok(())
    }

    /// Takes a re-pick's grant for I/O at once; the record keeps the retained one until the new
    /// grant is retained, so a refused retain leaves the store as it was.
    fn adopt(&self, grant: FileHandleGrant, name: String, identity: Option<String>) {
        let mut state = self.state();
        state.set_name(name);
        if identity.is_some() && state.identity != identity {
            state.identity = identity;
            state.dirty = true;
        }
        if state.grant == grant {
            return;
        }
        let old = std::mem::replace(&mut state.grant, grant);
        if state.durable && state.stored_grant.is_none() {
            state.stored_grant = Some(old);
        }
        state.dirty = true;
    }

    fn name(&self) -> String {
        self.state().name.clone()
    }

    /// Takes the stamp's name, and a grant the platform re-minted while resolving `used`.
    fn take_refreshed(&self, used: &FileHandleGrant, stamp: &FileHandleStamp) {
        self.state().set_name(stamp.name.clone());
        if let Some(grant) = &stamp.refreshed_grant {
            self.swap_grant(used, grant.clone());
        }
    }

    fn observe(
        &self,
        stamp: &FileHandleStamp,
        now_ns: i128,
        digest: impl FnOnce() -> Option<String>,
    ) -> String {
        let digest = digest();
        let mut state = self.state();
        let key = state.observe_stamp(stamp, now_ns, digest.as_deref());
        let Some(digest) = digest else {
            state.set_last_content(None);
            return key;
        };
        let version = match &state.last_content {
            // Some providers update the mtime again after closing a write.
            Some(last) if last.digest == digest => last.version.clone(),
            // A replacement can bring back the stamp that gave the old bytes their version.
            Some(last) if last.version == key => salted_version(stamp, &digest),
            _ => key.clone(),
        };
        state.set_last_content(Some(StoredContent {
            stamp_version: key,
            digest,
            version: version.clone(),
        }));
        version
    }
}

impl HandleState {
    fn set_last_content(&mut self, content: Option<StoredContent>) {
        if self.last_content != content {
            self.last_content = content;
            self.dirty = true;
        }
    }

    fn set_racy(&mut self, racy: Option<RacyObservation>) {
        if self.racy != racy {
            self.racy = racy;
            self.dirty = true;
        }
    }

    fn observe_stamp(
        &mut self,
        stamp: &FileHandleStamp,
        now_ns: i128,
        digest: Option<&str>,
    ) -> String {
        let first = self.recorded(stamp);
        let fresh = racy_mtime(stamp, now_ns);
        if first.is_none() && fresh.is_none() {
            self.set_racy(None);
            return stamp_version(stamp);
        }
        let Some(digest) = digest else {
            return stamp_version(stamp);
        };
        if first.is_some_and(|first| first != digest) {
            return salted_version(stamp, digest);
        }
        // Racy: remember the first content. Settled: a later edit must move the mtime.
        self.set_racy(fresh.map(|modified_ns| RacyObservation {
            modified_ns,
            digest: digest.to_owned(),
        }));
        stamp_version(stamp)
    }

    /// The first content recorded under `stamp`'s mtime.
    fn recorded(&self, stamp: &FileHandleStamp) -> Option<&str> {
        self.racy
            .as_ref()
            .filter(|r| Some(r.modified_ns) == stamp.modified_ns)
            .map(|r| r.digest.as_str())
    }
}

/// `stamp`'s mtime while too recent for a later edit in its tick to move it; one ahead of this
/// device's clock counts.
fn racy_mtime(stamp: &FileHandleStamp, now_ns: i128) -> Option<i128> {
    stamp
        .modified_ns
        .filter(|&mtime| now_ns - mtime < RACY_WINDOW_NS)
}

#[derive(Default)]
struct Bucket {
    entries: Vec<Arc<RegisteredHandle>>,
    /// Its file did not parse: nothing is written to it, and no grant is released while its
    /// records are unknown.
    unreadable: bool,
}

/// A store's records taken under the registry lock, written after it is dropped.
struct Snapshot {
    path: PathBuf,
    generation: u64,
    records: Vec<StoredHandle>,
    entries: Vec<Arc<RegisteredHandle>>,
}

/// Every handle this process knows, a cache over the stores: a store loads on first touch.
#[derive(Default)]
struct Registry {
    stores: HashMap<StoreId, Bucket>,
}

/// What [`Registry::make_room`] took: evicted handles whose grants may go, and stores to write.
#[derive(Default)]
struct Room {
    evicted: Vec<Arc<RegisteredHandle>>,
    touched: Vec<StoreId>,
}

impl Registry {
    fn bucket(&mut self, store: &StoreId) -> &mut Bucket {
        self.stores
            .entry(store.clone())
            .or_insert_with(|| match store {
                StoreId::File(path) => match store::load(path) {
                    Ok(records) => Bucket {
                        entries: records
                            .into_iter()
                            .map(|record| Arc::new(RegisteredHandle::restored(store, record)))
                            .collect(),
                        unreadable: false,
                    },
                    Err(err) => {
                        log::warn!("file handle store unreadable: {:?}", err.kind());
                        Bucket {
                            entries: Vec::new(),
                            unreadable: true,
                        }
                    }
                },
                StoreId::Memory(_) => Bucket::default(),
            })
    }

    fn load_host(&mut self, host_stores: &[PathBuf]) {
        for path in host_stores {
            self.bucket(&StoreId::File(path.clone()));
        }
    }

    fn any_unreadable(&self) -> bool {
        self.stores.values().any(|bucket| bucket.unreadable)
    }

    fn in_scope<'a>(
        &'a mut self,
        scope: &'a Scope,
    ) -> impl Iterator<Item = &'a Arc<RegisteredHandle>> + 'a {
        self.bucket(&scope.store)
            .entries
            .iter()
            .filter(move |entry| entry.scope.plugin == scope.plugin)
    }

    fn find(&mut self, scope: &Scope, id: &str) -> Option<Arc<RegisteredHandle>> {
        self.in_scope(scope).find(|entry| entry.id == id).cloned()
    }

    /// Whether `grant` may be given back: no other handle this process knows names it, and no store
    /// is unreadable.
    fn may_release(&self, grant: &FileHandleGrant, except: Option<&RegisteredHandle>) -> bool {
        !self.any_unreadable()
            && !self
                .stores
                .values()
                .flat_map(|bucket| bucket.entries.iter())
                .filter(|entry| except.is_none_or(|e| !std::ptr::eq(entry.as_ref(), e)))
                .any(|entry| !entry.state().gone && entry.names(grant))
    }

    /// Puts back a handle whose removal could not be written.
    fn reinstate(&mut self, entry: &Arc<RegisteredHandle>) {
        entry.state().gone = false;
        self.bucket(&entry.scope.store).entries.push(entry.clone());
    }

    fn remove(&mut self, entry: &RegisteredHandle) {
        entry.state().gone = true;
        if let Some(bucket) = self.stores.get_mut(&entry.scope.store) {
            bucket
                .entries
                .retain(|other| !std::ptr::eq(other.as_ref(), entry));
        }
    }

    fn snapshot(&mut self, store_id: &StoreId) -> Option<Snapshot> {
        let StoreId::File(path) = store_id else {
            return None;
        };
        let bucket = self.bucket(store_id);
        if bucket.unreadable {
            return None;
        }
        static GENERATION: AtomicU64 = AtomicU64::new(0);
        let entries = bucket.entries.clone();
        Some(Snapshot {
            path: path.clone(),
            generation: GENERATION.fetch_add(1, Ordering::Relaxed),
            records: entries.iter().filter_map(|entry| entry.record()).collect(),
            entries,
        })
    }

    /// Room for `entry` among stored handles. A full scope or host first evicts the least recently
    /// used handle not used this launch, then demotes the least recently used live one to this
    /// launch only; a demoted grant is released by the next launch's reconcile, since this one may
    /// still be reading through it.
    fn make_room(
        &mut self,
        entry: &Arc<RegisteredHandle>,
        host_stores: &[PathBuf],
    ) -> Option<Room> {
        self.load_host(host_stores);
        let durable = |other: &&Arc<RegisteredHandle>| !Arc::ptr_eq(other, entry) && other.kept();
        let by_age = |mut entries: Vec<Arc<RegisteredHandle>>| {
            entries.sort_by_key(|other| {
                let state = other.state();
                (state.live, state.last_used_ms)
            });
            entries
        };
        let mut victims: Vec<Arc<RegisteredHandle>> = Vec::new();
        let in_scope: Vec<_> = self
            .in_scope(&entry.scope)
            .filter(durable)
            .cloned()
            .collect();
        if in_scope.len() >= MAX_SCOPE_HANDLES {
            let need = in_scope.len() + 1 - MAX_SCOPE_HANDLES;
            victims.extend(by_age(in_scope).into_iter().take(need));
        }
        let on_host: Vec<_> = self
            .stores
            .iter()
            .filter(|(id, _)| matches!(id, StoreId::File(_)))
            .flat_map(|(_, bucket)| bucket.entries.iter())
            .filter(durable)
            .filter(|other| !victims.iter().any(|v| Arc::ptr_eq(v, other)))
            .cloned()
            .collect();
        if on_host.len() >= MAX_HOST_HANDLES {
            let need = on_host.len() + 1 - MAX_HOST_HANDLES;
            let candidates = by_age(on_host);
            if candidates.len() < need {
                return None;
            }
            victims.extend(candidates.into_iter().take(need));
        }
        let mut room = Room::default();
        for victim in victims {
            if !room.touched.contains(&victim.scope.store) {
                room.touched.push(victim.scope.store.clone());
            }
            if victim.state().live {
                victim.state().durable = false;
            } else {
                self.remove(&victim);
                room.evicted.push(victim);
            }
        }
        Some(room)
    }

    /// Drops a store whose file changed behind the cache.
    fn invalidate(&mut self, path: &Path) {
        if let Some(bucket) = self.stores.remove(&StoreId::File(path.to_path_buf())) {
            for entry in bucket.entries {
                entry.state().gone = true;
            }
        }
    }
}

fn lock(registry: &Mutex<Registry>) -> MutexGuard<'_, Registry> {
    registry.lock().unwrap_or_else(|e| e.into_inner())
}

fn registry() -> &'static Mutex<Registry> {
    static REGISTRY: OnceLock<Mutex<Registry>> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        store::set_invalidate_observer(|path| lock(registry()).invalidate(path));
        Mutex::new(Registry::default())
    })
}

/// Writes a snapshot outside the registry lock; a write older than one already on disk is dropped.
/// Every handle in it is then stored exactly when its record was written.
fn write_store(snapshot: Snapshot) -> Result<(), Error> {
    static WRITTEN: OnceLock<Mutex<HashMap<PathBuf, u64>>> = OnceLock::new();
    let mut written = WRITTEN
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if written
        .get(&snapshot.path)
        .is_some_and(|&last| last > snapshot.generation)
    {
        return Ok(());
    }
    match store::save(&snapshot.path, &snapshot.records) {
        Ok(()) => {
            written.insert(snapshot.path, snapshot.generation);
            for entry in &snapshot.entries {
                entry.state().stored = snapshot.records.iter().any(|record| record.id == entry.id);
            }
            Ok(())
        }
        Err(err) => {
            log::warn!("write file handle store failed: {:?}", err.kind());
            for entry in &snapshot.entries {
                entry.unwritten();
            }
            Err(Error::io(format!(
                "the file handle store was not written: {err}"
            )))
        }
    }
}

/// Writes the store; a failure is logged, and the next write retries what it missed.
fn persist(registry: &Mutex<Registry>, store_id: &StoreId) -> Result<(), Error> {
    let snapshot = lock(registry).snapshot(store_id);
    snapshot.map_or(Ok(()), write_store)
}

/// Gives back `grant` unless something else still names it; a failure only costs an OS grant slot.
async fn release_if_unused<P: FileHandles + ?Sized>(
    platform: &P,
    registry: &Mutex<Registry>,
    grant: &FileHandleGrant,
    except: Option<&RegisteredHandle>,
) {
    if !lock(registry).may_release(grant, except) {
        return;
    }
    if let Err(err) = platform.release_file_handle(grant).await {
        log::warn!("release file handle grant failed: {}", err.code());
    }
}

/// Gives back the grant of a pick the app never saw, under the same check as any release.
#[cfg(any(test, feature = "dev"))]
async fn release_refused<P: FileHandles + ?Sized>(
    platform: &P,
    registry: &Mutex<Registry>,
    host_stores: &[PathBuf],
    grant: &FileHandleGrant,
) {
    lock(registry).load_host(host_stores);
    release_if_unused(platform, registry, grant, None).await;
}

#[cfg(any(test, feature = "dev"))]
async fn release_refused_save<P: FileHandles + ?Sized>(
    platform: &P,
    registry: &Mutex<Registry>,
    host_stores: &[PathBuf],
    choice: UserChoice<(OpenedFileHandle, FileHandleStamp)>,
) {
    if let UserChoice::Chosen((opened, _)) = choice {
        release_refused(platform, registry, host_stores, &opened.grant).await;
    }
}

/// Releases retained grants no store names, e.g. a crash between retain and the store write, or a
/// handle demoted last launch. Only a grant listed before the registry is read can be released,
/// and every handle enters the registry before its grant is retained, so one being registered is
/// never caught.
async fn reconcile<P: FileHandles + ?Sized>(
    platform: &P,
    registry: &Mutex<Registry>,
    host_stores: &[PathBuf],
) {
    let Ok(retained) = platform.retained_file_handles().await else {
        return;
    };
    if retained.is_empty() {
        return;
    }
    let orphans: Vec<FileHandleGrant> = {
        let mut registry = lock(registry);
        registry.load_host(host_stores);
        retained
            .into_iter()
            .filter(|grant| registry.may_release(grant, None))
            .collect()
    };
    for grant in orphans {
        if let Err(err) = platform.release_file_handle(&grant).await {
            log::warn!("release orphaned file handle grant failed: {}", err.code());
        }
    }
}

static RECONCILED: AtomicBool = AtomicBool::new(false);

/// Retains `grant` for `entry` and stores it, making room first; a grant there is no room for is
/// given back and the handle lasts this launch. Already stored, it only takes the grant retained
/// anew. A grant a later pick replaced meanwhile is left to the next reconcile.
async fn retain_and_store<P: FileHandles + ?Sized>(
    platform: &P,
    registry: &Mutex<Registry>,
    entry: &Arc<RegisteredHandle>,
    grant: &FileHandleGrant,
    host_stores: &[PathBuf],
) {
    if lock(registry).bucket(&entry.scope.store).unreadable {
        return;
    }
    if !RECONCILED.swap(true, Ordering::SeqCst) {
        reconcile(platform, registry, host_stores).await;
    }
    let retained = match platform.retain_file_handle(grant).await {
        Ok(grant) => grant,
        Err(err) => {
            log::info!("file handle kept for this launch only: {}", err.code());
            return;
        }
    };
    enum Taken {
        Gone,
        Replaced,
        Room(Option<Room>),
    }
    let taken = {
        let mut reg = lock(registry);
        if entry.state().gone {
            Taken::Gone
        } else if !entry.take_retained(grant, retained.clone()) {
            Taken::Replaced
        } else if entry.state().durable {
            Taken::Room(Some(Room::default()))
        } else {
            let room = reg.make_room(entry, host_stores);
            if room.is_some() {
                let mut state = entry.state();
                state.durable = true;
                state.dirty = true;
            }
            Taken::Room(room)
        }
    };
    let room = match taken {
        Taken::Replaced => return,
        Taken::Gone => None,
        Taken::Room(room) => {
            *entry.activated.lock().await = true;
            room
        }
    };
    let Some(room) = room else {
        release_if_unused(platform, registry, &retained, Some(entry)).await;
        return;
    };
    for store_id in &room.touched {
        let _ = persist(registry, store_id);
    }
    // Unwritten, the handle reports not persisted until a later write records it.
    let _ = persist(registry, &entry.scope.store);
    for evicted in room.evicted {
        release_if_unused(platform, registry, &evicted.grant(), None).await;
    }
}

/// A file picked again in the same scope keeps its handle, so every opener edits one document: the
/// same grant or, where each pick mints a new grant (iOS), the same identity. The pick's grant is
/// used at once and retained, which promotes a handle kept for this launch only; a grant it
/// replaces may still serve an I/O call in flight, so the next reconcile gives it back. A handle is
/// stored once the platform retains its grant; otherwise it lasts this launch.
async fn register<P: FileHandles + ?Sized>(
    platform: &P,
    registry: &Mutex<Registry>,
    scope: &Scope,
    opened: OpenedFileHandle,
    host_stores: &[PathBuf],
    now_ms: u64,
) -> Arc<RegisteredHandle> {
    let (entry, grant) = {
        let mut reg = lock(registry);
        let same_grant = reg
            .in_scope(scope)
            .find(|entry| entry.state().grant == opened.grant)
            .cloned();
        let existing = same_grant.or_else(|| {
            let identity = opened.identity.as_ref()?;
            reg.in_scope(scope)
                .find(|entry| entry.state().identity.as_ref() == Some(identity))
                .cloned()
        });
        match existing {
            Some(existing) => {
                existing.touch(now_ms);
                let grant = opened.grant.clone();
                existing.adopt(opened.grant, opened.name, opened.identity);
                (existing, grant)
            }
            None => {
                let grant = opened.grant.clone();
                let entry = Arc::new(RegisteredHandle::new(scope.clone(), opened, now_ms));
                reg.bucket(&scope.store).entries.push(entry.clone());
                (entry, grant)
            }
        }
    };
    if let StoreId::File(_) = scope.store {
        retain_and_store(platform, registry, &entry, &grant, host_stores).await;
    }
    entry
}

fn lookup(scope: &Scope, id: &str, now_ms: u64) -> Option<Arc<RegisteredHandle>> {
    lookup_in(registry(), scope, id, now_ms)
}

fn lookup_in(
    registry: &Mutex<Registry>,
    scope: &Scope,
    id: &str,
    now_ms: u64,
) -> Option<Arc<RegisteredHandle>> {
    let entry = lock(registry).find(scope, id)?;
    if entry.touch(now_ms) {
        let _ = persist(registry, &scope.store);
    }
    Some(entry)
}

/// The scope's handles, most recently used first; listing is not a use.
fn list_in(registry: &Mutex<Registry>, scope: &Scope) -> Vec<Arc<RegisteredHandle>> {
    let mut entries: Vec<_> = lock(registry).in_scope(scope).cloned().collect();
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.state().last_used_ms));
    entries
}

/// Forgets `entry` once the store no longer names it: a store that cannot be written leaves the
/// handle as it was, so what forget reports is what a restart finds.
async fn forget<P: FileHandles + ?Sized>(
    platform: &P,
    registry: &Mutex<Registry>,
    entry: &Arc<RegisteredHandle>,
    host_stores: &[PathBuf],
) -> Result<(), Error> {
    let was_stored = {
        let mut reg = lock(registry);
        if entry.state().gone {
            return Ok(());
        }
        reg.load_host(host_stores);
        let (was_stored, on_disk) = {
            let state = entry.state();
            (state.durable, state.durable || state.stored)
        };
        reg.remove(entry);
        // Written under the lock, so no other write lands between the removal and its undoing.
        if on_disk
            && let Some(snapshot) = reg.snapshot(&entry.scope.store)
            && let Err(error) = write_store(snapshot)
        {
            reg.reinstate(entry);
            return Err(error);
        }
        was_stored
    };
    if was_stored {
        // A refused re-pick leaves the store naming the grant it retained before.
        let pending = entry.state().stored_grant.clone();
        release_if_unused(platform, registry, &entry.grant(), None).await;
        if let Some(stored) = pending {
            release_if_unused(platform, registry, &stored, None).await;
        }
    }
    Ok(())
}

#[cfg(feature = "dev")]
struct FreshSave {
    handle: String,
    #[cfg(target_os = "macos")]
    identity: Option<String>,
}

/// Dev builds: documents shown saves created, by `(appid, grant)`, with the handle each made. Only
/// these may be deleted at a test's end.
#[cfg(feature = "dev")]
static FRESH_SAVES: std::sync::LazyLock<Mutex<HashMap<(String, String), FreshSave>>> =
    std::sync::LazyLock::new(Default::default);

/// Whether any handle this process knows names `grant`; an unreadable store counts as yes.
#[cfg(feature = "dev")]
fn knows_grant(
    registry: &Mutex<Registry>,
    grant: &FileHandleGrant,
    host_stores: &[PathBuf],
) -> bool {
    let mut reg = lock(registry);
    reg.load_host(host_stores);
    reg.any_unreadable()
        || reg
            .stores
            .values()
            .any(|bucket| bucket.entries.iter().any(|entry| entry.names(grant)))
}

/// A save made a handle for a grant no handle named before: the document is the save's own.
#[cfg(feature = "dev")]
fn note_fresh_save(
    appid: &str,
    grant: &FileHandleGrant,
    handle: &RegisteredHandle,
    #[cfg(target_os = "macos")] identity: Option<String>,
) {
    FRESH_SAVES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(
            (appid.to_string(), grant.0.clone()),
            FreshSave {
                handle: handle.id.clone(),
                #[cfg(target_os = "macos")]
                identity,
            },
        );
}

/// A write replaces the file: a shown save's identity moves to the written file, but only for the
/// save's own handle and only if the file replaced was still the save's.
#[cfg(all(feature = "dev", target_os = "macos"))]
fn fresh_save_replaced(
    grant: &FileHandleGrant,
    handle: &str,
    before: Option<String>,
    after: Option<String>,
) {
    let (Some(before), Some(after)) = (before, after) else {
        return;
    };
    let mut saves = FRESH_SAVES.lock().unwrap_or_else(|e| e.into_inner());
    for ((_, saved), save) in saves.iter_mut() {
        if *saved == grant.0 && save.handle == handle && save.identity.as_ref() == Some(&before) {
            save.identity = Some(after.clone());
        }
    }
}

/// Delete the document a shown save created and forget the one handle it made. Anything that
/// cannot prove the document is the save's own leaves it in place and fails.
#[cfg(feature = "dev")]
async fn reclaim_saved<P: FileHandles + ?Sized>(
    platform: &P,
    registry: &Mutex<Registry>,
    appid: &str,
    grant: &FileHandleGrant,
    host_stores: &[PathBuf],
) -> Result<(), Error> {
    let uncertain =
        |why: &str| Error::invalid_state(format!("the saved document was left in place: {why}"));
    let Some(save) = FRESH_SAVES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&(appid.to_string(), grant.0.clone()))
    else {
        return Err(uncertain(
            "no handle of this save proves the test created it",
        ));
    };
    let entry = {
        let mut reg = lock(registry);
        reg.load_host(host_stores);
        if reg.any_unreadable() {
            return Err(uncertain("a handle store is unreadable"));
        }
        let naming: Vec<Arc<RegisteredHandle>> = reg
            .stores
            .values()
            .flat_map(|bucket| bucket.entries.iter())
            .filter(|entry| entry.names(grant))
            .cloned()
            .collect();
        match naming.as_slice() {
            [only] if only.id == save.handle => only.clone(),
            [] => return Err(uncertain("its handle is gone")),
            _ => return Err(uncertain("another handle names it")),
        }
    };
    #[cfg(target_os = "macos")]
    if Path::new(&grant.0).is_absolute() {
        let identity = save
            .identity
            .ok_or_else(|| uncertain("missing save identity"))?;
        lingxia_platform::path_file_handle::reclaim_shown_save(PathBuf::from(&grant.0), identity)
            .await?;
    } else {
        platform.delete_file_handle_document(grant).await?;
    }
    #[cfg(not(target_os = "macos"))]
    platform.delete_file_handle_document(grant).await?;
    forget(platform, registry, &entry, host_stores).await
}

/// Dev builds: the attempt finalizer removes a document a test's shown save
/// created, through the app's grant, then forgets its handle.
#[cfg(feature = "dev")]
pub(crate) fn register_document_reclaimer() {
    use lingxia_platform::system_answer::{BoxFuture, DocumentReclaimer, set_document_reclaimer};

    struct Reclaimer;
    impl DocumentReclaimer for Reclaimer {
        fn delete_and_forget(
            &self,
            appid: &str,
            grant: &str,
        ) -> BoxFuture<'static, Result<(), Error>> {
            let appid = appid.to_string();
            let grant = FileHandleGrant(grant.to_string());
            Box::pin(async move {
                let lxapp = ::lxapp::try_get(&appid)
                    .ok_or_else(|| Error::invalid_state(format!("{appid} is not running")))?;
                reclaim_saved(
                    &*lxapp.platform,
                    registry(),
                    &appid,
                    &grant,
                    &host_stores(&lxapp),
                )
                .await
            })
        }
    }
    set_document_reclaimer(Some(Arc::new(Reclaimer)));
}

/// Before the first I/O of a restored handle in this process: some platforms (HarmonyOS) reach a
/// persisted grant only once it is activated. A failure is retried on the next use.
async fn activate<P: FileHandles + ?Sized>(platform: &P, entry: &RegisteredHandle) {
    let mut activated = entry.activated.lock().await;
    if *activated || !entry.persisted() {
        return;
    }
    let grant = entry.grant();
    match platform.retain_file_handle(&grant).await {
        Ok(retained) => {
            // A pick that replaced the grant meanwhile activates its own.
            *activated = entry.take_retained(&grant, retained);
        }
        Err(err) => log::warn!("activate file handle grant failed: {}", err.code()),
    }
}

/// After an I/O call: marks the use and writes what changed.
fn commit(registry: &Mutex<Registry>, entry: &RegisteredHandle, now_ms: u64) {
    if entry.touch(now_ms) && !entry.state().gone {
        let _ = persist(registry, &entry.scope.store);
    }
}

fn wall_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
            let _ = write!(&mut out, "{b:02x}");
            out
        })
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn file_sha256_hex(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(hex(&hasher.finalize()))
}

fn wall_now_ns() -> i128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as i128)
}

fn version_hasher(stamp: &FileHandleStamp) -> Sha256 {
    let mut hasher = Sha256::new();
    hasher.update(b"lx-fh-v1\0");
    hasher.update(stamp.size.to_le_bytes());
    if let Some(ns) = stamp.modified_ns {
        hasher.update(b"m");
        hasher.update(ns.to_le_bytes());
    }
    if let Some(fid) = &stamp.file_id {
        hasher.update(b"i");
        hasher.update(fid.as_bytes());
    }
    if let Some(d) = &stamp.digest {
        hasher.update(b"d");
        hasher.update(d.as_bytes());
    }
    hasher
}

fn stamp_version(stamp: &FileHandleStamp) -> String {
    hex(&version_hasher(stamp).finalize()[..16])
}

fn salted_version(stamp: &FileHandleStamp, digest: &str) -> String {
    let mut hasher = version_hasher(stamp);
    hasher.update(b"c");
    hasher.update(digest.as_bytes());
    hex(&hasher.finalize()[..16])
}

/// Reads the whole file and records the observation; returns bytes, stamp and version.
async fn read_observed<P: FileHandles + ?Sized>(
    platform: &P,
    entry: &RegisteredHandle,
    now_ns: i128,
) -> Result<(Vec<u8>, FileHandleStamp, String), Error> {
    let grant = entry.grant();
    let (bytes, stamp) =
        lingxia_service::file::read_file_handle(platform, &grant, FILE_HANDLE_MAX_BYTES)
            .await
            .inspect_err(|err| {
                if err.is(lingxia_error::code::QUOTA) {
                    entry.state().set_last_content(None);
                }
            })?;
    entry.take_refreshed(&grant, &stamp);
    let version = entry.observe(&stamp, now_ns, || Some(sha256_hex(&bytes)));
    Ok((bytes, stamp, version))
}

/// Only a recorded racy mtime makes verification mandatory.
async fn current_version<P: FileHandles + ?Sized>(
    platform: &P,
    entry: &RegisteredHandle,
    now_ns: i128,
) -> Result<(FileHandleStamp, String), Error> {
    let grant = entry.grant();
    let stamp = lingxia_service::file::stat_file_handle(platform, &grant).await?;
    entry.take_refreshed(&grant, &stamp);
    let recorded = {
        let state = entry.state();
        let recorded = state.recorded(&stamp).is_some();
        if !recorded && racy_mtime(&stamp, now_ns).is_none() {
            let key = stamp_version(&stamp);
            match &state.last_content {
                None => return Ok((stamp, key)),
                Some(last) if last.stamp_version == key => {
                    return Ok((stamp, last.version.clone()));
                }
                _ => {}
            }
        }
        recorded
    };
    match read_observed(platform, entry, now_ns).await {
        Ok((_, stamp, version)) => Ok((stamp, version)),
        // Too large or changing mid-read; a file gone or revoked since the stat still surfaces.
        Err(err)
            if !recorded
                && (err.is(lingxia_error::code::QUOTA) || err.is(lingxia_error::code::IO)) =>
        {
            let version = stamp_version(&stamp);
            Ok((stamp, version))
        }
        Err(err) => Err(err),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum WriteOutcome {
    Saved(String),
    Conflict(String),
}

async fn write_checked<P: FileHandles + ?Sized>(
    platform: &P,
    entry: &RegisteredHandle,
    bytes: Vec<u8>,
    base_version: Option<&str>,
    now_ns: i128,
) -> Result<WriteOutcome, Error> {
    if let Some(expected) = base_version {
        let (_, current) = current_version(platform, entry, now_ns).await?;
        if current != expected {
            return Ok(WriteOutcome::Conflict(current));
        }
    }
    let digest = sha256_hex(&bytes);
    let grant = entry.grant();
    #[cfg(all(feature = "dev", target_os = "macos"))]
    let before = Path::new(&grant.0)
        .is_absolute()
        .then(|| lingxia_platform::path_file_handle::stat_path(Path::new(&grant.0)).ok())
        .flatten()
        .and_then(|stamp| stamp.file_id);
    let stamp = lingxia_service::file::replace_file_handle(platform, &grant, bytes).await?;
    #[cfg(all(feature = "dev", target_os = "macos"))]
    fresh_save_replaced(&grant, &entry.id, before, stamp.file_id.clone());
    entry.take_refreshed(&grant, &stamp);
    Ok(WriteOutcome::Saved(
        entry.observe(&stamp, now_ns, || Some(digest)),
    ))
}

fn mime_from_name(name: &str) -> String {
    let ext = std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    match ext.as_deref() {
        Some("md" | "markdown") => "text/markdown",
        Some("txt") => "text/plain",
        Some("json") => "application/json",
        Some("html" | "htm") => "text/html",
        Some("css") => "text/css",
        Some("js" | "mjs") => "text/javascript",
        Some("ts") => "text/typescript",
        Some("csv") => "text/csv",
        Some("xml") => "application/xml",
        Some("pdf") => "application/pdf",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("svg") => "image/svg+xml",
        Some("zip") => "application/zip",
        _ => "application/octet-stream",
    }
    .to_string()
}

/// A handle's grant as a dialog's initial location: a path grant opens its folder; a platform
/// grant goes to the platform picker, which opens the file's folder where it can.
fn start_in_for_grant(grant: FileHandleGrant) -> DialogStartIn {
    let path = Path::new(&grant.0);
    if path.is_absolute()
        && let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty())
    {
        return DialogStartIn::Path(parent.to_path_buf());
    }
    DialogStartIn::Grant(grant)
}

fn stamp_to_js(ctx: &JSContext, stamp: &FileHandleStamp, version: &str) -> JSResult<JSObject> {
    let obj = JSObject::new(ctx);
    obj.set("name", stamp.name.as_str())?;
    obj.set("size", stamp.size as f64)?;
    if let Some(ns) = stamp.modified_ns {
        obj.set("modifiedAt", (ns / 1_000_000) as f64)?;
    }
    obj.set("version", version)?;
    obj.set("writable", stamp.writable)?;
    if let Some(location) = &stamp.location {
        obj.set("location", location.as_str())?;
    }
    Ok(obj)
}

/// A person's file granted for in-place reading and writing, kept across launches until forgotten.
/// Holds no open descriptor between calls, and never caches a mutable `version` on the object itself.
#[js_class(clone)]
pub(crate) struct JSFileHandle {
    lxapp: Weak<LxApp>,
    id: String,
    entry: Arc<RegisteredHandle>,
}

impl JSFileHandle {
    fn new(lxapp: &Arc<LxApp>, id: String, entry: Arc<RegisteredHandle>) -> Self {
        Self {
            lxapp: Arc::downgrade(lxapp),
            id,
            entry,
        }
    }

    fn lxapp(&self) -> JSResult<Arc<LxApp>> {
        self.lxapp
            .upgrade()
            .ok_or_else(|| js_internal_error("FileHandle runtime no longer active"))
    }

    /// The live handle, activated for I/O in this process.
    async fn ready(&self) -> JSResult<Arc<LxApp>> {
        let lxapp = self.lxapp()?;
        self.entry.ensure_present().map_err(js_error)?;
        activate(&*lxapp.platform, &self.entry).await;
        Ok(lxapp)
    }

    fn done(&self) {
        commit(registry(), &self.entry, wall_now_ms());
    }
}

/// A person's file granted for in-place reading and writing, kept across launches until forgotten.
/// Holds no open descriptor between calls, and never caches a mutable `version` on the object itself.
#[js_class(rename = "FileHandle")]
impl JSFileHandle {
    #[js_method(constructor, private)]
    fn _ctor() -> JSResult<()> {
        Err(HostError::new(
            rong::error::E_NOT_SUPPORTED,
            "Use lx.pick.file({ mode: 'readwrite' }), lx.pick.saveFile, or lx.fs.handle",
        )
        .with_name("TypeError")
        .into())
    }

    /// Opaque handle id; never a path or URI. Stable across launches while `persisted`, until
    /// `forget()`, eviction (least recently used beyond 64 per app) or uninstall.
    #[js_method(getter)]
    fn id(&self) -> String {
        self.id.clone()
    }

    /// Whether the handle survives a restart. `false` when the OS would not keep the grant or the
    /// app has no room left: it lasts this launch, and picking the file again retries.
    #[js_method(getter)]
    fn persisted(&self) -> bool {
        self.entry.persisted()
    }

    /// The file's name as last picked, read or stat'd; a rename shows after the next of these.
    #[js_method(getter)]
    fn name(&self) -> String {
        self.entry.name()
    }

    /// MIME type reported by the provider or derived from `name`'s extension.
    #[js_method(getter, rename = "type")]
    fn mime_type(&self) -> String {
        self.entry.mime_type.clone()
    }

    /// Drop this handle and its OS grant; `lx.fs.handle(id)` no longer finds it. The file is
    /// untouched.
    ///
    /// @throws {E_IO} The handle store could not be written; the handle stays, here and after a restart.
    #[js_method(ts_return = "Promise<void>")]
    async fn forget(&self) -> JSResult<()> {
        // The runtime outlives every call made from its context.
        if let Ok(lxapp) = self.lxapp() {
            forget(
                &*lxapp.platform,
                registry(),
                &self.entry,
                &host_stores(&lxapp),
            )
            .await
            .map_err(js_error)?;
        }
        Ok(())
    }

    /// Check file metadata when the window regains focus. This may read the file to verify its
    /// version if the metadata has changed or the modification time is recent.
    ///
    /// @throws {E_NOT_FOUND} The file is gone, or `reason` `'handleForgotten'`: the handle was forgotten or evicted.
    /// @throws {E_PERMISSION_DENIED} `reason` `'accessRevoked'`: the OS revoked access.
    /// @throws {E_QUOTA} A file this handle read or wrote was replaced within the same timestamp tick by one over 16 MiB: `reason` `'fileTooLarge'`.
    /// @throws {E_IO} The provider failed.
    #[js_method(ts_return = "Promise<FileHandleStats>")]
    async fn stat(&self, ctx: JSContext) -> JSResult<JSObject> {
        let lxapp = self.ready().await?;
        let result = current_version(&*lxapp.platform, &self.entry, wall_now_ns()).await;
        self.done();
        let (stamp, version) = result.map_err(js_error)?;
        stamp_to_js(&ctx, &stamp, &version)
    }

    /// Read the whole file as strict UTF-8 text (up to 16 MiB), paired atomically with its version and writability.
    ///
    /// @throws {E_INVALID_DATA} The file is not UTF-8.
    /// @throws {E_QUOTA} The file exceeds 16 MiB: `reason` `'fileTooLarge'`.
    /// @throws {E_NOT_FOUND} The file is gone, or `reason` `'handleForgotten'`: the handle was forgotten or evicted.
    /// @throws {E_PERMISSION_DENIED} `reason` `'accessRevoked'`: the OS revoked access.
    /// @throws {E_IO} Reading failed, or another program modified the file mid-read twice in a row.
    #[js_method(rename = "readText", ts_return = "Promise<FileHandleTextResult>")]
    async fn read_text(&self, ctx: JSContext) -> JSResult<JSObject> {
        let lxapp = self.ready().await?;
        let result = read_observed(&*lxapp.platform, &self.entry, wall_now_ns()).await;
        self.done();
        let (bytes, stamp, version) = result.map_err(js_error)?;
        let text = String::from_utf8(bytes).map_err(|err| {
            js_error(Error::invalid_data(format!(
                "FileHandle.readText invalid utf8 data: {err}"
            )))
        })?;
        let obj = JSObject::new(&ctx);
        obj.set("text", text)?;
        obj.set("version", version)?;
        obj.set("writable", stamp.writable)?;
        Ok(obj)
    }

    /// Read the whole file as bytes (up to 16 MiB), paired atomically with its version and writability.
    ///
    /// @throws {E_QUOTA} The file exceeds 16 MiB: `reason` `'fileTooLarge'`.
    /// @throws {E_NOT_FOUND} The file is gone, or `reason` `'handleForgotten'`: the handle was forgotten or evicted.
    /// @throws {E_PERMISSION_DENIED} `reason` `'accessRevoked'`: the OS revoked access.
    /// @throws {E_IO} Reading failed, or another program modified the file mid-read twice in a row.
    #[js_method(rename = "readBytes", ts_return = "Promise<FileHandleBytesResult>")]
    async fn read_bytes(&self, ctx: JSContext) -> JSResult<JSObject> {
        let lxapp = self.ready().await?;
        let result = read_observed(&*lxapp.platform, &self.entry, wall_now_ns()).await;
        self.done();
        let (bytes, stamp, version) = result.map_err(js_error)?;
        let len = bytes.len();
        let buffer = JSArrayBuffer::from_bytes_owned(&ctx, bytes)?;
        let typed: JSTypedArray = JSTypedArray::from_array_buffer(&ctx, buffer, 0, Some(len))?;
        let obj = JSObject::new(&ctx);
        obj.set("bytes", typed)?;
        obj.set("version", version)?;
        obj.set("writable", stamp.writable)?;
        Ok(obj)
    }

    /// Replace the whole file. With `baseVersion`, a file whose current version differs from
    /// `baseVersion` is left untouched and the call resolves `{ outcome: 'conflict', version }`; with
    /// `{ overwrite: true }`, replaces unconditionally. Conflict protection is best-effort: checking
    /// the version and replacing the file are separate OS operations, not an atomic transaction.
    ///
    /// @throws {E_PERMISSION_DENIED} `reason` `'fileReadOnly'` or `'accessRevoked'`.
    /// @throws {E_NOT_FOUND} The file is gone, or `reason` `'handleForgotten'`: the handle was forgotten or evicted.
    /// @throws {E_QUOTA} `data` exceeds 16 MiB: `reason` `'fileTooLarge'`.
    /// @throws {E_IO} The write failed, another program locks the file, or the device is full (`reason` `'storageFull'`, `data` a `StorageFullErrorData`).
    #[js_method(
        ts_params = "data: string | BinaryFileData, options: FileHandleWriteOptions",
        ts_return = "Promise<FileHandleWriteResult>"
    )]
    async fn write(&self, ctx: JSContext, data: JSValue, options: JSObject) -> JSResult<JSObject> {
        let lxapp = self.ready().await?;
        let base_version = match options.get::<_, JSValue>("baseVersion") {
            Ok(v) if !v.is_undefined() => {
                if !v.is_string() {
                    return Err(js_invalid_parameter_error(
                        "FileHandle.write baseVersion must be a non-empty string",
                    ));
                }
                let s = v.to_rust::<String>().map_err(|_| {
                    js_invalid_parameter_error(
                        "FileHandle.write baseVersion must be a non-empty string",
                    )
                })?;
                if s.trim().is_empty() {
                    return Err(js_invalid_parameter_error(
                        "FileHandle.write baseVersion must be a non-empty string",
                    ));
                }
                Some(s)
            }
            _ => None,
        };
        let overwrite = match options.get::<_, JSValue>("overwrite") {
            Ok(v) if !v.is_undefined() => {
                if !v.is_boolean() || !v.to_rust::<bool>().unwrap_or(false) {
                    return Err(js_invalid_parameter_error(
                        "FileHandle.write overwrite must be true when provided",
                    ));
                }
                true
            }
            _ => false,
        };
        if base_version.is_some() == overwrite {
            return Err(js_invalid_parameter_error(
                "FileHandle.write requires either baseVersion or overwrite: true, not both",
            ));
        }

        let bytes = crate::fs::js_value_to_bytes(data, None, "FileHandle.write")?;
        if bytes.len() as u64 > FILE_HANDLE_MAX_BYTES {
            return Err(js_error(
                Error::new(
                    lingxia_error::code::QUOTA,
                    "FileHandle.write data exceeds 16 MiB limit",
                )
                .with_reason("fileTooLarge"),
            ));
        }
        let outcome = write_checked(
            &*lxapp.platform,
            &self.entry,
            bytes,
            base_version.as_deref(),
            wall_now_ns(),
        )
        .await;
        self.done();
        let outcome = outcome.map_err(js_error)?;
        let (outcome, version) = match outcome {
            WriteOutcome::Saved(version) => ("saved", version),
            WriteOutcome::Conflict(version) => ("conflict", version),
        };
        let obj = JSObject::new(&ctx);
        obj.set("outcome", outcome)?;
        obj.set("version", version)?;
        Ok(obj)
    }
}

pub(crate) fn instantiate_handle(
    ctx: &JSContext,
    lxapp: &Arc<LxApp>,
    entry: Arc<RegisteredHandle>,
) -> JSResult<JSObject> {
    let class = Class::lookup::<JSFileHandle>(ctx)?;
    Ok(class.instance(JSFileHandle::new(lxapp, entry.id.clone(), entry)))
}

/// Return the `FileHandle` kept under `id`, in this launch or an earlier one, without accessing
/// the file; its `stat()` tells whether the file is still there.
///
/// @throws {E_INVALID_ARG} An empty `id`.
/// @throws {E_NOT_FOUND} `reason` `'handleForgotten'`: no handle with `id`, never picked here, forgotten, evicted, or the app was reinstalled.
pub(crate) async fn fs_handle(ctx: JSContext, id: String) -> JSResult<JSObject> {
    fs_handle_scoped(ctx, None, id).await
}

pub(crate) async fn fs_handle_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    id: String,
) -> JSResult<JSObject> {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return Err(js_invalid_parameter_error(
            "fs.handle requires a non-empty id",
        ));
    }
    let lxapp = LxApp::from_ctx(&ctx)?;
    let scope = Scope::of(&lxapp, plugin_id.as_deref());
    let entry = lookup(&scope, trimmed, wall_now_ms()).ok_or_else(|| {
        js_error(
            Error::not_found(format!("no FileHandle registered for id '{trimmed}'"))
                .with_reason("handleForgotten"),
        )
    })?;
    instantiate_handle(&ctx, &lxapp, entry)
}

/// The `FileHandle`s this lxapp keeps, most recently used first, without accessing any file.
/// Never rejects.
pub(crate) async fn fs_handles(ctx: JSContext) -> JSResult<rong::JSArray> {
    fs_handles_scoped(ctx, None).await
}

pub(crate) async fn fs_handles_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
) -> JSResult<rong::JSArray> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    let list = rong::JSArray::new(&ctx)?;
    for entry in list_in(registry(), &Scope::of(&lxapp, plugin_id.as_deref())) {
        list.push(instantiate_handle(&ctx, &lxapp, entry)?)?;
    }
    Ok(list)
}

fn present(value: Option<JSValue>) -> Option<JSValue> {
    value.filter(|v| !v.is_undefined() && !v.is_null())
}

fn start_in_path(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    value: &JSValue,
    api_name: &str,
) -> JSResult<Option<String>> {
    let raw = value.clone().to_rust::<String>().unwrap_or_default();
    let resolved = crate::fs::resolve_dialog_start_in(lxapp, plugin_id, &raw, api_name)?;
    Ok(Some(resolved).filter(|p| !p.is_empty()))
}

/// `startIn` of the read-only pickers: a `ManagedPath` only.
pub(crate) fn resolve_start_in_path(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    value: Option<JSValue>,
    api_name: &str,
) -> JSResult<Option<String>> {
    match present(value) {
        None => Ok(None),
        Some(val) if val.is_string() => start_in_path(lxapp, plugin_id, &val, api_name),
        Some(_) => Err(js_invalid_parameter_error(format!(
            "{api_name} startIn must be a ManagedPath"
        ))),
    }
}

/// `startIn` of the editable picker and `saveFile`: a `ManagedPath`, or a `FileHandle` whose
/// folder the dialog opens in.
pub(crate) fn resolve_start_in(
    lxapp: &LxApp,
    plugin_id: Option<&str>,
    value: Option<JSValue>,
    api_name: &str,
) -> JSResult<Option<DialogStartIn>> {
    let Some(val) = present(value) else {
        return Ok(None);
    };
    if val.is_string() {
        return Ok(start_in_path(lxapp, plugin_id, &val, api_name)?
            .map(|p| DialogStartIn::Path(PathBuf::from(p))));
    }
    if let Some(obj) = val.into_object()
        && let Ok(id_val) = obj.get::<_, JSValue>("id")
        && id_val.is_string()
        && let Ok(id) = id_val.to_rust::<String>()
        && let Some(entry) = lookup(&Scope::of(lxapp, plugin_id), &id, wall_now_ms())
    {
        return Ok(Some(start_in_for_grant(entry.grant())));
    }
    Err(js_invalid_parameter_error(format!(
        "{api_name} startIn must be a ManagedPath or a registered FileHandle"
    )))
}

pub(crate) async fn pick_editable_file_scoped(
    ctx: &JSContext,
    plugin_id: Option<&str>,
    filters: Vec<FileDialogFilter>,
    start_in: Option<DialogStartIn>,
    signal: Option<JSObject>,
) -> JSResult<JSObject> {
    let lxapp = LxApp::from_ctx(ctx)?;
    crate::ui::wait_for_prompt(ctx, &lxapp, "pick.file", signal.as_ref()).await?;
    let request = OpenFileHandle {
        filters,
        start_in,
        owner: lxapp.dialog_owner(),
    };
    let app = lxapp.clone();
    let described =
        kinds::described(|| json!({ "filters": kinds::filters_json(&request.filters) }));
    let work = async move {
        // The picker's own future holds the gate: after an abort it runs on until the person
        // closes the picker.
        let _picker = app.begin_modal_picker().map_err(crate::i18n::js_error)?;
        let call = || lingxia_service::file::open_file_handle(&*app.platform, request);
        // A shown answer the dev session refuses gives its grant back, unseen by the app, unless
        // a live handle still names it: grants are per document, not per pick.
        #[cfg(feature = "dev")]
        let release = |choice: UserChoice<OpenedFileHandle>| async {
            if let UserChoice::Chosen(opened) = choice {
                release_refused(
                    &*app.platform,
                    registry(),
                    &host_stores(&app),
                    &opened.grant,
                )
                .await;
            }
        };
        #[cfg(not(feature = "dev"))]
        let release = |_: UserChoice<OpenedFileHandle>| async {};
        lingxia_platform::dialog_scope::presented_refusable(
            &app.appid,
            kinds::PICK_FILE_READWRITE,
            move || described,
            |result| {
                kinds::choice(result, |opened| {
                    (opened.name.clone(), opened.grant.0.clone())
                })
            },
            call,
            release,
        )
        .await
        .map_err(|error| crate::i18n::js_refused_error(lingxia_error::code::IO, error))
    };
    let owner = crate::ui::owner_end(&lxapp);
    let result =
        crate::pick::abortable(ctx, signal, owner, work, || UserChoice::Dismissed, |_| {}).await?;

    let UserChoice::Chosen(opened) = result else {
        return canceled(ctx);
    };
    let entry = register(
        &*lxapp.platform,
        registry(),
        &Scope::of(&lxapp, plugin_id),
        opened,
        &host_stores(&lxapp),
        wall_now_ms(),
    )
    .await;
    let handle = instantiate_handle(ctx, &lxapp, entry)?;
    let out = JSObject::new(ctx);
    out.set("status", "ok")?;
    out.set("file", handle)?;
    Ok(out)
}

/// Ask the person where to save a file, write its initial content there, and return a handle to
/// the saved file with the written `version`. The OS prompts before replacing an existing file.
///
/// @example
/// ```ts
/// const saved = await lx.pick.saveFile({
///   suggestedName: 'notes.md',
///   data: '# Notes\n',
/// });
/// ```
///
/// @throws {E_INVALID_ARG} An empty `suggestedName`, an unreadable `from` path, a `startIn` that is neither a path in lxapp storage nor a directory picked this session, an unknown `startIn` handle, or a filter without `extensions`.
/// @throws {E_NOT_FOUND} `from` does not exist.
/// @throws {E_QUOTA} `data` exceeds 16 MiB: `reason` `'fileTooLarge'`.
/// @throws {E_INVALID_STATE} Another system picker is open: `reason` `'pickerOpen'`.
/// @throws {E_ABORT} `signal` aborted.
/// @throws {E_TIMEOUT} `signal` came from `AbortSignal.timeout` and its time ran out.
/// @throws {E_IO} The picker or write failed, or the device is full (`reason` `'storageFull'`, `data` a `StorageFullErrorData`).
pub(crate) async fn pick_save_file(ctx: JSContext, options: JSObject) -> JSResult<JSObject> {
    pick_save_file_scoped(ctx, None, options).await
}

pub(crate) async fn pick_save_file_scoped(
    ctx: JSContext,
    plugin_id: Option<String>,
    options: JSObject,
) -> JSResult<JSObject> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    let suggested_name = options
        .get::<_, JSValue>("suggestedName")
        .ok()
        .filter(|v| v.is_string())
        .and_then(|v| v.to_rust::<String>().ok())
        .unwrap_or_default();
    if suggested_name.trim().is_empty() {
        return Err(js_invalid_parameter_error(
            "pick.saveFile requires a non-empty suggestedName",
        ));
    }

    let filters = crate::fs::parse_filters_from_object(&options, "pick.saveFile")?;
    let start_in = resolve_start_in(
        &lxapp,
        plugin_id.as_deref(),
        options.get::<_, JSValue>("startIn").ok(),
        "pick.saveFile",
    )?;
    let signal = present(options.get::<_, JSValue>("signal").ok()).and_then(|v| v.into_object());

    let data_val = options
        .get::<_, JSValue>("data")
        .ok()
        .filter(|v| !v.is_undefined());
    let from_val = options
        .get::<_, JSValue>("from")
        .ok()
        .filter(|v| !v.is_undefined());

    if data_val.is_some() && from_val.is_some() {
        return Err(js_invalid_parameter_error(
            "pick.saveFile accepts either data or from, not both",
        ));
    }

    crate::ui::wait_for_prompt(&ctx, &lxapp, "pick.saveFile", signal.as_ref()).await?;
    let mut staged_guard: Option<PathBuf> = None;
    let payload_digest: Box<dyn FnOnce() -> Option<String>>;
    let payload = if let Some(from_v) = from_val {
        if !from_v.is_string() {
            return Err(js_invalid_parameter_error(
                "pick.saveFile from must be a ManagedPath string",
            ));
        }
        let from_str = from_v.to_rust::<String>().map_err(|_| {
            js_invalid_parameter_error("pick.saveFile from must be a ManagedPath string")
        })?;
        let (path, temp_guard) =
            crate::fs::resolve_save_from_path(&lxapp, plugin_id.as_deref(), &from_str).await?;
        staged_guard = temp_guard;
        let source = path.clone();
        payload_digest = Box::new(move || file_sha256_hex(&source));
        SavePayload::StreamFrom(path)
    } else if let Some(data_v) = data_val {
        let bytes = crate::fs::js_value_to_bytes(data_v, None, "pick.saveFile")?;
        if bytes.len() as u64 > FILE_HANDLE_MAX_BYTES {
            return Err(js_error(
                Error::new(
                    lingxia_error::code::QUOTA,
                    "pick.saveFile data exceeds 16 MiB limit",
                )
                .with_reason("fileTooLarge"),
            ));
        }
        let digest = sha256_hex(&bytes);
        payload_digest = Box::new(move || Some(digest));
        SavePayload::Bytes(bytes)
    } else {
        payload_digest = Box::new(|| Some(sha256_hex(&[])));
        SavePayload::Bytes(Vec::new())
    };

    let request = SaveFileHandle {
        suggested_name,
        filters,
        start_in,
        payload,
        owner: lxapp.dialog_owner(),
    };
    let app = lxapp.clone();
    let described = kinds::described(|| {
        json!({
            "suggestedName": request.suggested_name,
            "filters": kinds::filters_json(&request.filters),
        })
    });
    let work = async move {
        // The picker's own future holds the gate: after an abort it runs on until the person
        // closes the picker.
        let call = || lingxia_service::file::save_file_handle(&*app.platform, request);
        // As for an open: a shown save the dev session refuses gives its grant back unseen.
        #[cfg(feature = "dev")]
        let release = |choice| async {
            release_refused_save(&*app.platform, registry(), &host_stores(&app), choice).await;
        };
        #[cfg(not(feature = "dev"))]
        let release = |_: UserChoice<(OpenedFileHandle, FileHandleStamp)>| async {};
        let saved = match app.begin_modal_picker() {
            Ok(_picker) => lingxia_platform::dialog_scope::presented_refusable(
                &app.appid,
                kinds::PICK_SAVE_FILE,
                move || described,
                |result| {
                    kinds::choice(result, |(opened, _)| {
                        (opened.name.clone(), opened.grant.0.clone())
                    })
                },
                call,
                release,
            )
            .await
            .map_err(|error| crate::i18n::js_refused_error(lingxia_error::code::IO, error)),
            Err(error) => Err(crate::i18n::js_error(error)),
        };
        // The save streams from the staged `from` copy and the digest reads it, so both finish
        // before the copy goes, even when an abort returned to the caller long before.
        let chosen = saved.map(|choice| match choice {
            UserChoice::Chosen((opened, stamp)) => Some((opened, stamp, payload_digest())),
            UserChoice::Dismissed => None,
        });
        if let Some(temp_path) = staged_guard {
            let _ = std::fs::remove_file(temp_path);
        }
        chosen
    };
    let owner = crate::ui::owner_end(&lxapp);
    let now_ns = wall_now_ns();
    let chosen = crate::pick::abortable(&ctx, signal, owner, work, || None, |_| {}).await;
    let Some((opened, stamp, digest)) = chosen? else {
        return canceled(&ctx);
    };
    #[cfg(feature = "dev")]
    let saved_grant = (!knows_grant(registry(), &opened.grant, &host_stores(&lxapp)))
        .then(|| opened.grant.clone());
    let entry = register(
        &*lxapp.platform,
        registry(),
        &Scope::of(&lxapp, plugin_id.as_deref()),
        opened,
        &host_stores(&lxapp),
        wall_now_ms(),
    )
    .await;
    #[cfg(feature = "dev")]
    if let Some(grant) = saved_grant {
        note_fresh_save(
            &lxapp.appid,
            &grant,
            &entry,
            #[cfg(target_os = "macos")]
            stamp.file_id.clone(),
        );
    }
    let version = entry.observe(&stamp, now_ns, || digest);
    commit(registry(), &entry, wall_now_ms());
    let handle = instantiate_handle(&ctx, &lxapp, entry)?;
    let out = JSObject::new(&ctx);
    out.set("status", "ok")?;
    out.set("file", handle)?;
    out.set("version", version)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::executor::block_on;
    use lingxia_platform::fake::{FakeFileHandleEntry, FakePlatform};

    const SECOND: i128 = 1_000_000_000;
    /// A whole-second mtime, as HarmonyOS and FAT report.
    const T: i128 = 1_800_000_000 * SECOND;

    fn put(platform: &FakePlatform, grant: &str, name: &str, bytes: &[u8], mtime: i128) {
        let mut entry = FakeFileHandleEntry::new(name, bytes.to_vec());
        entry.modified_ns = Some(mtime);
        platform.insert_file_handle(grant, entry);
    }

    fn opened(grant: &str) -> OpenedFileHandle {
        OpenedFileHandle {
            grant: FileHandleGrant(grant.to_string()),
            name: "notes.md".to_string(),
            mime_type: None,
            identity: None,
        }
    }

    fn memory() -> Scope {
        Scope {
            store: StoreId::Memory("mem.app".to_string()),
            plugin: None,
        }
    }

    fn handle(
        platform: &FakePlatform,
        grant: &str,
        bytes: &[u8],
        mtime: i128,
    ) -> Arc<RegisteredHandle> {
        put(platform, grant, "notes.md", bytes, mtime);
        Arc::new(RegisteredHandle::new(memory(), opened(grant), 0))
    }

    fn read(platform: &FakePlatform, entry: &RegisteredHandle, now: i128) -> String {
        block_on(read_observed(platform, entry, now)).unwrap().2
    }

    fn stat(platform: &FakePlatform, entry: &RegisteredHandle, now: i128) -> String {
        block_on(current_version(platform, entry, now)).unwrap().1
    }

    fn write(
        platform: &FakePlatform,
        entry: &RegisteredHandle,
        bytes: &[u8],
        base: Option<&str>,
        now: i128,
    ) -> WriteOutcome {
        block_on(write_checked(platform, entry, bytes.to_vec(), base, now)).unwrap()
    }

    fn content(platform: &FakePlatform, entry: &RegisteredHandle) -> Vec<u8> {
        block_on(platform.read_file_handle(&entry.grant(), FILE_HANDLE_MAX_BYTES))
            .unwrap()
            .0
    }

    /// One app's store in `dir`, as one data profile sees it.
    fn app(dir: &Path, plugin: Option<&str>) -> Scope {
        Scope {
            store: StoreId::File(dir.join("app.file-handles.json")),
            plugin: plugin.map(str::to_string),
        }
    }

    fn reg(
        platform: &FakePlatform,
        registry: &Mutex<Registry>,
        scope: &Scope,
        grant: &str,
        now_ms: u64,
    ) -> Arc<RegisteredHandle> {
        let host = match &scope.store {
            StoreId::File(path) => vec![path.clone()],
            StoreId::Memory(_) => Vec::new(),
        };
        block_on(register(
            platform,
            registry,
            scope,
            opened(grant),
            &host,
            now_ms,
        ))
    }

    #[test]
    fn whole_second_version_holds_long_after_a_racy_read() {
        let platform = FakePlatform::default();
        let entry = handle(&platform, "/docs/a.md", b"hello", T);
        let loaded = read(&platform, &entry, T + SECOND / 2);

        assert_eq!(stat(&platform, &entry, T + SECOND / 2 + 1), loaded);
        assert_eq!(stat(&platform, &entry, T + 10 * SECOND), loaded);
        // Verified past the window: later checks trust the stamp without re-reading.
        let reads = platform.file_handle_read_count();
        assert_eq!(stat(&platform, &entry, T + 60 * SECOND), loaded);
        assert_eq!(platform.file_handle_read_count(), reads);
        assert!(matches!(
            write(
                &platform,
                &entry,
                b"edited",
                Some(&loaded),
                T + 120 * SECOND
            ),
            WriteOutcome::Saved(_)
        ));
    }

    #[test]
    fn settled_read_never_rereads_and_ignores_renames() {
        let platform = FakePlatform::default();
        let entry = handle(&platform, "/docs/b.md", b"hello", T);
        let loaded = read(&platform, &entry, T + 5 * SECOND);
        put(&platform, "/docs/b.md", "renamed.md", b"hello", T);

        assert_eq!(stat(&platform, &entry, T + 6 * SECOND), loaded);
        assert_eq!(platform.file_handle_read_count(), 1);
    }

    #[test]
    fn a_late_mtime_after_a_read_or_save_costs_one_read_each() {
        let platform = FakePlatform::default();
        let h = handle(&platform, "g", b"one", T);
        let now = T + 10 * SECOND;
        let base = read(&platform, &h, now);
        put(&platform, "g", "notes.md", b"one", T + SECOND);
        assert_eq!(stat(&platform, &h, now), base);
        assert_eq!(stat(&platform, &h, now), base);
        let next = saved(write(&platform, &h, b"two", Some(&base), now));
        assert_ne!(next, base);
        assert_eq!(platform.file_handle_read_count(), 2);

        put(&platform, "g", "notes.md", b"two", T + 2 * SECOND);
        assert_eq!(stat(&platform, &h, now), next);
        saved(write(&platform, &h, b"three", Some(&next), now));
        assert_eq!(platform.file_handle_read_count(), 3);
        assert_eq!(content(&platform, &h), b"three");
    }

    #[test]
    fn the_version_holds_across_two_mtime_changes() {
        let platform = FakePlatform::default();
        let h = handle(&platform, "g", b"one", T);
        let now = T + 10 * SECOND;
        let base = read(&platform, &h, now);
        put(&platform, "g", "notes.md", b"one", T + SECOND);
        assert_eq!(read(&platform, &h, now), base);
        assert_eq!(stat(&platform, &h, now), base);
        put(&platform, "g", "notes.md", b"one", T + 2 * SECOND);
        saved(write(&platform, &h, b"two", Some(&base), now));
        assert_eq!(platform.file_handle_read_count(), 3);
    }

    #[test]
    fn a_late_mtime_still_protects_against_an_edit_in_its_tick() {
        let platform = FakePlatform::default();
        let h = handle(&platform, "g", b"one", T - 10 * SECOND);
        let base = read(&platform, &h, T);
        put(&platform, "g", "notes.md", b"one", T);
        assert_eq!(stat(&platform, &h, T), base);
        put(&platform, "g", "notes.md", b"two", T);
        let stamp = block_on(platform.stat_file_handle(&h.grant())).unwrap();
        assert_eq!(
            write(&platform, &h, b"mine", Some(&base), T),
            WriteOutcome::Conflict(salted_version(&stamp, &sha256_hex(b"two")))
        );
    }

    #[test]
    fn a_same_size_edit_at_a_new_mtime_requires_the_new_version() {
        let platform = FakePlatform::default();
        let h = handle(&platform, "g", b"one", T);
        let now = T + 10 * SECOND;
        let base = read(&platform, &h, now);
        put(&platform, "g", "notes.md", b"two", T + SECOND);
        let stamp = block_on(platform.stat_file_handle(&h.grant())).unwrap();
        let current = stamp_version(&stamp);
        assert_eq!(
            write(&platform, &h, b"mine", Some(&base), now),
            WriteOutcome::Conflict(current.clone())
        );
        assert_eq!(stat(&platform, &h, now), current);
        saved(write(&platform, &h, b"mine", Some(&current), now));
        assert_eq!(platform.file_handle_read_count(), 2);
    }

    #[test]
    fn a_file_changed_mid_read_falls_back_to_the_stamp_then_retries() {
        let platform = FakePlatform::default();
        let h = handle(&platform, "g", b"one", T);
        let now = T + 10 * SECOND;
        let base = read(&platform, &h, now);
        put(&platform, "g", "notes.md", b"one", T + SECOND);
        let stamp = block_on(platform.stat_file_handle(&h.grant())).unwrap();
        platform.fail("read_file_handle", Error::io("modified mid-read"));
        assert_eq!(
            write(&platform, &h, b"mine", Some(&base), now),
            WriteOutcome::Conflict(stamp_version(&stamp))
        );
        platform.succeed("read_file_handle");
        assert_eq!(stat(&platform, &h, now), base);
    }

    #[test]
    fn a_read_version_survives_a_late_mtime_and_restart() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let first = Mutex::new(Registry::default());
        put(&platform, "g", "notes.md", b"one", T);
        let h = reg(&platform, &first, &scope, "g", 1);
        let now = T + 10 * SECOND;
        let base = stat(&platform, &h, now);
        assert_eq!(read(&platform, &h, now), base);
        commit(&first, &h, 2);
        put(&platform, "g", "notes.md", b"one", T + SECOND);
        assert_eq!(stat(&platform, &h, now), base);
        commit(&first, &h, 3);
        drop(first);

        let relaunched = Mutex::new(Registry::default());
        let restored = lookup_in(&relaunched, &scope, &h.id, 4).unwrap();
        assert_eq!(stat(&platform, &restored, now), base);
        saved(write(&platform, &restored, b"two", Some(&base), now));
        assert_eq!(platform.file_handle_read_count(), 2);
    }

    #[test]
    fn a_saved_version_survives_a_late_mtime_and_restart() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let first = Mutex::new(Registry::default());
        put(&platform, "g", "notes.md", b"one", T);
        let h = reg(&platform, &first, &scope, "g", 1);
        let now = T + 10 * SECOND;
        let base = read(&platform, &h, now);
        commit(&first, &h, 2);
        let next = saved(write(&platform, &h, b"two", Some(&base), now));
        commit(&first, &h, 3);
        put(&platform, "g", "notes.md", b"two", T + SECOND);
        drop(first);

        let relaunched = Mutex::new(Registry::default());
        let restored = lookup_in(&relaunched, &scope, &h.id, 4).unwrap();
        saved(write(&platform, &restored, b"three", Some(&next), now));
        assert_eq!(content(&platform, &restored), b"three");
    }

    #[test]
    fn a_same_size_edit_that_restores_the_old_mtime_keeps_its_salted_version() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let first = Mutex::new(Registry::default());
        put(&platform, "g", "notes.md", b"one", T);
        let h = reg(&platform, &first, &scope, "g", 1);
        let now = T + 10 * SECOND;
        let base = read(&platform, &h, now);
        put(&platform, "g", "notes.md", b"one", T + SECOND);
        assert_eq!(stat(&platform, &h, now), base);
        commit(&first, &h, 2);

        put(&platform, "g", "notes.md", b"two", T);
        let stamp = block_on(platform.stat_file_handle(&h.grant())).unwrap();
        let current = salted_version(&stamp, &sha256_hex(b"two"));
        assert_eq!(
            write(&platform, &h, b"mine", Some(&base), now),
            WriteOutcome::Conflict(current.clone())
        );
        commit(&first, &h, 3);
        assert_eq!(stat(&platform, &h, now), current);
        drop(first);

        let relaunched = Mutex::new(Registry::default());
        let restored = lookup_in(&relaunched, &scope, &h.id, 4).unwrap();
        assert_eq!(stat(&platform, &restored, now), current);
        assert_eq!(platform.file_handle_read_count(), 3);
        assert_eq!(read(&platform, &restored, now), current);
        assert!(!restored.touch(5), "unchanged content needs no store write");
        assert_eq!(content(&platform, &restored), b"two");
    }

    #[test]
    fn a_late_mtime_on_an_oversized_save_costs_at_most_one_read() {
        let platform = FakePlatform::default();
        let big = vec![b'x'; FILE_HANDLE_MAX_BYTES as usize + 1];
        let h = handle(&platform, "g", &big, T);
        let stamp = block_on(platform.stat_file_handle(&h.grant())).unwrap();
        h.observe(&stamp, T, || Some(sha256_hex(&big)));
        put(&platform, "g", "notes.md", &big, T + SECOND);
        let stamp = block_on(platform.stat_file_handle(&h.grant())).unwrap();
        let current = stamp_version(&stamp);
        for _ in 0..3 {
            assert_eq!(stat(&platform, &h, T + 10 * SECOND), current);
        }
        assert!(platform.file_handle_read_count() <= 1);
    }

    #[test]
    fn same_second_same_size_edit_changes_the_version() {
        let platform = FakePlatform::default();
        let entry = handle(&platform, "/docs/c.md", b"aaaa", T);
        let loaded = read(&platform, &entry, T + SECOND / 2);
        put(&platform, "/docs/c.md", "notes.md", b"bbbb", T);

        let changed = stat(&platform, &entry, T + SECOND / 2 + 1);
        assert_ne!(changed, loaded);
        assert_eq!(stat(&platform, &entry, T + 10 * SECOND), changed);
        assert_eq!(
            write(&platform, &entry, b"mine", Some(&loaded), T + 11 * SECOND),
            WriteOutcome::Conflict(changed)
        );
        assert_eq!(content(&platform, &entry), b"bbbb");

        let reloaded = read(&platform, &entry, T + 12 * SECOND);
        assert!(matches!(
            write(&platform, &entry, b"mine", Some(&reloaded), T + 13 * SECOND),
            WriteOutcome::Saved(_)
        ));
        assert_eq!(content(&platform, &entry), b"mine");
    }

    #[test]
    fn compare_and_write_takes_only_the_current_version() {
        let platform = FakePlatform::default();
        let entry = handle(&platform, "/docs/d.md", b"v1", T);
        let v1 = read(&platform, &entry, T + 10 * SECOND);

        assert_eq!(
            write(&platform, &entry, b"lost", Some("stale"), T + 11 * SECOND),
            WriteOutcome::Conflict(v1.clone())
        );
        assert_eq!(content(&platform, &entry), b"v1");

        let WriteOutcome::Saved(v2) = write(&platform, &entry, b"v2", Some(&v1), T + 12 * SECOND)
        else {
            panic!("current baseVersion must save");
        };
        assert_ne!(v2, v1);
        assert_eq!(content(&platform, &entry), b"v2");
        assert_eq!(
            write(&platform, &entry, b"lost", Some(&v1), T + 13 * SECOND),
            WriteOutcome::Conflict(v2.clone())
        );
        assert_eq!(stat(&platform, &entry, T + 14 * SECOND), v2);
    }

    #[test]
    fn a_handle_keeps_its_id_and_grant_across_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let first = Mutex::new(Registry::default());
        let picked = reg(&platform, &first, &scope, "content://docs/1", 1);
        assert_eq!(platform.retained_file_handle_grants(), ["content://docs/1"]);
        drop(first);

        let relaunched = Mutex::new(Registry::default());
        let restored = lookup_in(&relaunched, &scope, &picked.id, 2).expect("id survives");
        assert_eq!(restored.grant(), picked.grant());
        assert_eq!(restored.name(), "notes.md");
        assert!(lookup_in(&relaunched, &scope, "unknown", 2).is_none());
    }

    #[test]
    fn a_version_read_before_a_restart_conflicts_after_an_offline_edit() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        put(&platform, "/docs/off.md", "notes.md", b"v1", T);
        let first = Mutex::new(Registry::default());
        let picked = reg(&platform, &first, &scope, "/docs/off.md", 1);
        let base = read(&platform, &picked, T + 10 * SECOND);
        drop(first);

        put(
            &platform,
            "/docs/off.md",
            "notes.md",
            b"v2",
            T + 60 * SECOND,
        );
        let relaunched = Mutex::new(Registry::default());
        let restored = lookup_in(&relaunched, &scope, &picked.id, 2).unwrap();
        assert!(matches!(
            write(&platform, &restored, b"mine", Some(&base), T + 70 * SECOND),
            WriteOutcome::Conflict(_)
        ));
        assert_eq!(content(&platform, &restored), b"v2");
    }

    #[test]
    fn a_stored_racy_read_still_catches_a_same_stamp_edit_made_while_the_app_was_dead() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        put(&platform, "/docs/tick.md", "notes.md", b"aaaa", T);
        let first = Mutex::new(Registry::default());
        let picked = reg(&platform, &first, &scope, "/docs/tick.md", 1);
        let base = read(&platform, &picked, T + SECOND / 2);
        commit(&first, &picked, 2);
        drop(first);

        put(&platform, "/docs/tick.md", "notes.md", b"bbbb", T);
        let relaunched = Mutex::new(Registry::default());
        let restored = lookup_in(&relaunched, &scope, &picked.id, 3).unwrap();
        assert!(matches!(
            write(&platform, &restored, b"mine", Some(&base), T + 30 * SECOND),
            WriteOutcome::Conflict(_)
        ));
        assert_eq!(content(&platform, &restored), b"bbbb");
    }

    #[test]
    fn a_racy_write_keeps_its_version_across_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        put(
            &platform,
            "content://docs/w",
            "notes.md",
            b"# Untitled\n",
            T,
        );
        let first = Mutex::new(Registry::default());
        let picked = reg(&platform, &first, &scope, "content://docs/w", 1);
        let base = read(&platform, &picked, T + SECOND / 4);
        // The write lands inside the file's own timestamp tick.
        let WriteOutcome::Saved(saved) = write(
            &platform,
            &picked,
            b"# Untitled\n\nbefore-restart\n",
            Some(&base),
            T + SECOND / 2,
        ) else {
            panic!("the base is current");
        };
        commit(&first, &picked, 2);
        drop(first);

        let relaunched = Mutex::new(Registry::default());
        let restored = lookup_in(&relaunched, &scope, &picked.id, 3).unwrap();
        let reads = platform.file_handle_read_count();
        assert_eq!(stat(&platform, &restored, T + SECOND), saved, "still racy");
        assert!(
            platform.file_handle_read_count() > reads,
            "verified by content"
        );
        assert_eq!(
            stat(&platform, &restored, T + 30 * SECOND),
            saved,
            "settled"
        );
        assert_eq!(read(&platform, &restored, T + 31 * SECOND), saved);
    }

    #[test]
    fn handles_resolve_only_in_their_own_store_and_plugin() {
        let dir = tempfile::tempdir().unwrap();
        let profile = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let registry = Mutex::new(Registry::default());
        let host = reg(
            &platform,
            &registry,
            &app(dir.path(), None),
            "/docs/e.md",
            1,
        );
        let plugin = reg(
            &platform,
            &registry,
            &app(dir.path(), Some("pl")),
            "/docs/f.md",
            1,
        );

        for registry in [registry, Mutex::new(Registry::default())] {
            let find = |scope: &Scope, id: &str| lookup_in(&registry, scope, id, 2).is_some();
            assert!(find(&app(dir.path(), None), &host.id));
            assert!(!find(&app(dir.path(), Some("pl")), &host.id));
            assert!(!find(&app(profile.path(), None), &host.id));
            assert!(find(&app(dir.path(), Some("pl")), &plugin.id));
            assert!(!find(&app(dir.path(), None), &plugin.id));
        }
    }

    #[test]
    fn picking_an_open_file_again_returns_its_handle_in_that_scope_only() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let registry = Mutex::new(Registry::default());
        let scope = app(dir.path(), None);
        let first = reg(&platform, &registry, &scope, "/docs/same.md", 1);
        let again = reg(&platform, &registry, &scope, "/docs/same.md", 2);
        assert!(
            Arc::ptr_eq(&first, &again),
            "one entry keeps one version history"
        );

        let other_file = reg(&platform, &registry, &scope, "/docs/other.md", 3);
        let plugin = reg(
            &platform,
            &registry,
            &app(dir.path(), Some("pl")),
            "/docs/same.md",
            4,
        );
        assert_ne!(other_file.id, first.id);
        assert_ne!(
            plugin.id, first.id,
            "a plugin never shares the host app's handle"
        );

        let relaunched = Mutex::new(Registry::default());
        assert_eq!(
            reg(&platform, &relaunched, &scope, "/docs/same.md", 5).id,
            first.id
        );
    }

    #[test]
    fn a_save_over_an_open_file_in_the_same_tick_still_conflicts_with_its_reader() {
        let platform = FakePlatform::default();
        let registry = Mutex::new(Registry::default());
        put(&platform, "/docs/same-tick.md", "notes.md", b"old", T);
        let entry = reg(&platform, &registry, &memory(), "/docs/same-tick.md", 1);
        let loaded = read(&platform, &entry, T + SECOND / 2);

        // The save picker overwrites it within the same whole-second tick, same size.
        put(&platform, "/docs/same-tick.md", "notes.md", b"new", T);
        let again = reg(&platform, &registry, &memory(), "/docs/same-tick.md", 2);
        let stamp = block_on(lingxia_service::file::stat_file_handle(
            &platform,
            &again.grant(),
        ))
        .unwrap();
        let saved = again.observe(&stamp, T + SECOND / 2, || Some(sha256_hex(b"new")));

        assert_ne!(saved, loaded, "the reader's base version no longer matches");
        assert_eq!(
            stat(&platform, &entry, T + SECOND),
            saved,
            "the file reports the saver's version"
        );
    }

    #[test]
    fn forget_drops_the_handle_for_good_and_releases_its_grant() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let registry = Mutex::new(Registry::default());
        let scope = app(dir.path(), None);
        let kept = reg(&platform, &registry, &scope, "content://docs/kept", 1);
        let picked = reg(&platform, &registry, &scope, "content://docs/gone", 2);
        let host = vec![dir.path().join("app.file-handles.json")];

        block_on(forget(&platform, &registry, &picked, &host)).unwrap();

        assert!(lookup_in(&registry, &scope, &picked.id, 3).is_none());
        assert_eq!(
            picked.ensure_present().unwrap_err().code(),
            lingxia_error::code::NOT_FOUND
        );
        assert_eq!(
            platform.retained_file_handle_grants(),
            ["content://docs/kept"]
        );
        let relaunched = Mutex::new(Registry::default());
        assert!(lookup_in(&relaunched, &scope, &picked.id, 3).is_none());
        let listed: Vec<_> = list_in(&relaunched, &scope)
            .iter()
            .map(|e| e.id.clone())
            .collect();
        assert_eq!(listed, std::slice::from_ref(&kept.id));
    }

    #[test]
    fn a_refused_pick_never_releases_a_grant_a_live_handle_still_names() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let registry = Mutex::new(Registry::default());
        let scope = app(dir.path(), None);
        let host = vec![dir.path().join("app.file-handles.json")];
        let grant = |g: &str| FileHandleGrant(g.into());
        for g in ["content://docs/held", "content://docs/new"] {
            put(&platform, g, "a.md", b"x", T);
            block_on(platform.retain_file_handle(&grant(g))).unwrap();
        }
        // The app already holds this document; a refused pick of it must leave the grant.
        let held = reg(&platform, &registry, &scope, "content://docs/held", 1);
        block_on(release_refused(
            &platform,
            &registry,
            &host,
            &grant("content://docs/held"),
        ));
        block_on(release_refused(
            &platform,
            &registry,
            &host,
            &grant("content://docs/new"),
        ));
        assert_eq!(
            platform.retained_file_handle_grants(),
            ["content://docs/held"]
        );
        assert!(lookup_in(&registry, &scope, &held.id, 2).is_some());
    }

    #[test]
    fn a_refused_save_releases_only_an_unshared_grant() {
        let platform = FakePlatform::default();
        let registry = Mutex::new(Registry::default());
        let scope = memory();
        for g in ["held", "new"] {
            put(&platform, g, "notes.md", b"x", T);
            let opened = opened(g);
            block_on(platform.retain_file_handle(&opened.grant)).unwrap();
            if g == "held" {
                reg(&platform, &registry, &scope, g, 1);
            }
            let stamp = block_on(platform.stat_file_handle(&opened.grant)).unwrap();
            block_on(release_refused_save(
                &platform,
                &registry,
                &[],
                UserChoice::Chosen((opened, stamp)),
            ));
        }
        assert_eq!(platform.retained_file_handle_grants(), ["held"]);
    }

    #[cfg(all(feature = "dev", target_os = "macos"))]
    #[test]
    fn macos_reclaims_a_shown_save_once_and_preserves_a_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let registry = Mutex::new(Registry::default());
        let scope = app(dir.path(), None);
        for replace in [false, true] {
            let path = dir.path().join(if replace { "swapped" } else { "saved" });
            let (opened, stamp) = lingxia_platform::path_file_handle::save_new_path(
                &path,
                SavePayload::Bytes(vec![1]),
            )
            .unwrap();
            let grant = opened.grant;
            put(&platform, &grant.0, "notes.md", &[1], T);
            let handle = reg(&platform, &registry, &scope, &grant.0, 1);
            note_fresh_save("app.mac", &grant, &handle, stamp.file_id);
            if replace {
                std::fs::rename(&path, dir.path().join("original")).unwrap();
                std::fs::write(&path, [2]).unwrap();
            }
            let reclaim = || block_on(reclaim_saved(&platform, &registry, "app.mac", &grant, &[]));
            if replace {
                assert!(reclaim().is_err());
            } else {
                reclaim().unwrap();
                assert!(!path.exists());
                std::fs::write(&path, [2]).unwrap();
            }
            assert!(reclaim().is_err());
            assert_eq!(std::fs::read(&path).unwrap(), [2]);
        }
    }

    #[cfg(all(feature = "dev", target_os = "macos"))]
    #[test]
    fn macos_reclaims_a_shown_save_its_handle_rewrote_but_not_a_file_put_in_its_place() {
        use lingxia_platform::path_file_handle::{replace_path, save_new_path, stat_path};
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let registry = Mutex::new(Registry::default());
        let scope = app(dir.path(), None);
        for case in ["own", "foreign", "other handle"] {
            let path = dir.path().join(case);
            let (opened, stamp) = save_new_path(&path, SavePayload::Bytes(vec![1])).unwrap();
            let grant = opened.grant;
            put(&platform, &grant.0, "notes.md", &[1], T);
            let handle = reg(&platform, &registry, &scope, &grant.0, 1);
            note_fresh_save("app.mac", &grant, &handle, stamp.file_id);
            if case == "foreign" {
                std::fs::remove_file(&path).unwrap();
                std::fs::write(&path, [9]).unwrap();
            }
            let before = stat_path(&path).unwrap().file_id;
            let after = replace_path(&path, &[2]).unwrap().file_id;
            assert!(after.is_some() && after != before);
            let writer = if case == "other handle" {
                "h-other"
            } else {
                handle.id.as_str()
            };
            fresh_save_replaced(&grant, writer, before, after);
            let reclaimed = block_on(reclaim_saved(&platform, &registry, "app.mac", &grant, &[]));
            if case == "own" {
                reclaimed.unwrap();
                assert!(!path.exists());
            } else {
                assert!(reclaimed.is_err());
                assert_eq!(std::fs::read(&path).unwrap(), [2]);
            }
        }
    }

    #[cfg(feature = "dev")]
    #[test]
    fn only_a_document_a_save_proved_its_own_is_deleted_and_only_its_handle_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let registry = Mutex::new(Registry::default());
        let scope = app(dir.path(), None);
        let plugin = app(dir.path(), Some("plugin"));
        let host = vec![dir.path().join("app.file-handles.json")];
        let grant = |g: &str| FileHandleGrant(g.into());
        let gone =
            |p: &FakePlatform, g: &str| block_on(p.read_file_handle(&grant(g), 1024)).is_err();

        // A fresh save: no handle named its grant before.
        put(&platform, "content://docs/new", "new.md", b"x", T);
        assert!(!knows_grant(&registry, &grant("content://docs/new"), &host));
        let fresh = reg(&platform, &registry, &scope, "content://docs/new", 1);
        note_fresh_save(
            "app.reclaim",
            &grant("content://docs/new"),
            &fresh,
            #[cfg(target_os = "macos")]
            None,
        );
        block_on(reclaim_saved(
            &platform,
            &registry,
            "app.reclaim",
            &grant("content://docs/new"),
            &host,
        ))
        .unwrap();
        assert!(gone(&platform, "content://docs/new"));
        assert!(lookup_in(&registry, &scope, &fresh.id, 2).is_none());

        // A save onto a document a plugin already had a handle for proves nothing.
        put(&platform, "content://docs/old", "old.md", b"x", T);
        let kept = reg(&platform, &registry, &plugin, "content://docs/old", 3);
        assert!(knows_grant(&registry, &grant("content://docs/old"), &host));
        let error = block_on(reclaim_saved(
            &platform,
            &registry,
            "app.reclaim",
            &grant("content://docs/old"),
            &host,
        ))
        .unwrap_err();
        assert_eq!(error.code(), lingxia_error::code::INVALID_STATE);
        assert!(!gone(&platform, "content://docs/old"));
        assert!(lookup_in(&registry, &plugin, &kept.id, 4).is_some());

        // A handle that appeared for the document after the save makes it uncertain too.
        put(&platform, "content://docs/shared", "s.md", b"x", T);
        let saved = reg(&platform, &registry, &scope, "content://docs/shared", 5);
        note_fresh_save(
            "app.reclaim",
            &grant("content://docs/shared"),
            &saved,
            #[cfg(target_os = "macos")]
            None,
        );
        let later = reg(&platform, &registry, &plugin, "content://docs/shared", 6);
        assert!(
            block_on(reclaim_saved(
                &platform,
                &registry,
                "app.reclaim",
                &grant("content://docs/shared"),
                &host
            ))
            .is_err()
        );
        assert!(!gone(&platform, "content://docs/shared"));
        assert!(lookup_in(&registry, &plugin, &later.id, 7).is_some());
        assert!(lookup_in(&registry, &scope, &saved.id, 7).is_some());
    }

    #[test]
    fn a_full_app_evicts_its_least_recently_used_handle_never_one_used_this_launch() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let first = Mutex::new(Registry::default());
        let ids: Vec<String> = (0..MAX_SCOPE_HANDLES)
            .map(|i| {
                reg(&platform, &first, &scope, &format!("g{i}"), i as u64 + 1)
                    .id
                    .clone()
            })
            .collect();
        // Every handle is live this launch: the least recently used one gives up its place.
        let extra = reg(&platform, &first, &scope, "extra", 1_000);
        assert!(extra.persisted());
        let demoted = lookup_in(&first, &scope, &ids[0], 1_001).expect("still usable this launch");
        assert!(!demoted.persisted());
        assert!(
            platform
                .retained_file_handle_grants()
                .contains(&"g0".to_string()),
            "a demoted grant may still be in use"
        );
        drop(first);

        let relaunched = Mutex::new(Registry::default());
        assert!(lookup_in(&relaunched, &scope, &ids[0], 2_000).is_none());
        lookup_in(&relaunched, &scope, &ids[1], 2_000).expect("oldest stored, now used");
        let newest = reg(&platform, &relaunched, &scope, "new", 2_001);
        assert!(newest.persisted());

        assert!(lookup_in(&relaunched, &scope, &ids[1], 2_002).is_some());
        assert!(lookup_in(&relaunched, &scope, &ids[2], 2_002).is_none());
        let host = vec![dir.path().join("app.file-handles.json")];
        block_on(reconcile(&platform, &relaunched, &host));
        let retained = platform.retained_file_handle_grants();
        assert!(!retained.contains(&"g2".to_string()));
        assert!(
            !retained.contains(&"g0".to_string()),
            "reconcile takes the demoted grant"
        );
        let listed = list_in(&relaunched, &scope);
        assert_eq!(listed.len(), MAX_SCOPE_HANDLES);
        assert_eq!(listed[0].id, ids[1], "most recently used first");
    }

    #[test]
    fn the_host_cap_evicts_the_oldest_handle_of_any_app() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let host = vec![
            a.path().join("app.file-handles.json"),
            b.path().join("app.file-handles.json"),
        ];
        let first = Mutex::new(Registry::default());
        let mut now = 0;
        let mut fill = |registry: &Mutex<Registry>, scope: &Scope, count: usize, tag: &str| {
            (0..count)
                .map(|i| {
                    now += 1;
                    let opened = opened(&format!("{tag}{i}"));
                    block_on(register(&platform, registry, scope, opened, &host, now))
                        .id
                        .clone()
                })
                .collect::<Vec<_>>()
        };
        let in_a = fill(&first, &app(a.path(), None), 60, "a");
        fill(&first, &app(b.path(), None), MAX_HOST_HANDLES - 60, "b");
        drop(first);

        let relaunched = Mutex::new(Registry::default());
        let newest = block_on(register(
            &platform,
            &relaunched,
            &app(b.path(), None),
            opened("b-new"),
            &host,
            10_000,
        ));
        assert!(newest.state().durable);
        assert!(lookup_in(&relaunched, &app(a.path(), None), &in_a[0], 10_001).is_none());
        assert!(lookup_in(&relaunched, &app(a.path(), None), &in_a[1], 10_001).is_some());
    }

    #[test]
    fn a_grant_the_platform_will_not_retain_lasts_this_launch_only() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        platform.fail(
            "retain_file_handle",
            Error::not_supported("not persistable"),
        );
        let scope = app(dir.path(), None);
        let registry = Mutex::new(Registry::default());
        let picked = reg(&platform, &registry, &scope, "content://docs/x", 1);

        assert!(lookup_in(&registry, &scope, &picked.id, 2).is_some());
        let relaunched = Mutex::new(Registry::default());
        assert!(lookup_in(&relaunched, &scope, &picked.id, 2).is_none());
    }

    #[test]
    fn an_uninstalled_store_drops_every_cached_handle() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let registry = Mutex::new(Registry::default());
        let picked = reg(&platform, &registry, &scope, "content://docs/u", 1);

        let path = dir.path().join("app.file-handles.json");
        std::fs::remove_file(&path).unwrap();
        lock(&registry).invalidate(&path);

        assert!(picked.ensure_present().is_err());
        assert!(lookup_in(&registry, &scope, &picked.id, 2).is_none());
    }

    #[test]
    fn reconcile_releases_only_grants_no_handle_names() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        block_on(platform.retain_file_handle(&FileHandleGrant("content://orphan".into()))).unwrap();
        let scope = app(dir.path(), None);
        let registry = Mutex::new(Registry::default());
        reg(&platform, &registry, &scope, "content://kept", 1);

        let relaunched = Mutex::new(Registry::default());
        let host = vec![dir.path().join("app.file-handles.json")];
        block_on(reconcile(&platform, &relaunched, &host));

        assert_eq!(platform.retained_file_handle_grants(), ["content://kept"]);
    }

    #[test]
    fn a_restored_handle_retains_its_grant_once_before_its_first_io_and_again_after_a_failure() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        put(&platform, "content://docs/act", "notes.md", b"x", T);
        let picked = reg(
            &platform,
            &Mutex::new(Registry::default()),
            &scope,
            "content://docs/act",
            1,
        );
        let retains = || platform.calls_to("retain_file_handle").len();

        let relaunched = Mutex::new(Registry::default());
        let restored = lookup_in(&relaunched, &scope, &picked.id, 2).unwrap();
        let before = retains();
        platform.fail("retain_file_handle", Error::io("not now"));
        block_on(activate(&platform, &restored));
        platform.succeed("retain_file_handle");
        block_on(futures::future::join(
            activate(&platform, &restored),
            activate(&platform, &restored),
        ));
        block_on(activate(&platform, &restored));
        assert_eq!(
            retains() - before,
            2,
            "one failed try, then one shared retain"
        );
    }

    /// A file last changed long ago whose writes all land in tick `T`, as on a whole-second clock.
    fn whole_second_file(platform: &FakePlatform, grant: &str) -> Arc<RegisteredHandle> {
        let mut entry = FakeFileHandleEntry::new("notes.md", b"# c0\n".to_vec());
        entry.modified_ns = Some(T - 60 * SECOND);
        entry.write_mtime = Some(T);
        platform.insert_file_handle(grant, entry);
        Arc::new(RegisteredHandle::new(memory(), opened(grant), 0))
    }

    fn saved(outcome: WriteOutcome) -> String {
        match outcome {
            WriteOutcome::Saved(version) => version,
            WriteOutcome::Conflict(current) => panic!("conflict at {current}"),
        }
    }

    #[test]
    fn back_to_back_writes_in_one_tick_get_their_own_versions() {
        let platform = FakePlatform::default();
        let h = whole_second_file(&platform, "g");
        let now = T + SECOND / 2;
        let s0 = stat(&platform, &h, now);
        let w1 = saved(write(&platform, &h, b"# c1\n", Some(&s0), now));
        let w2 = saved(write(&platform, &h, b"# c2\n", Some(&w1), now));
        assert_ne!(w2, w1);

        assert_eq!(
            write(&platform, &h, b"# c3\n", Some(&w1), now),
            WriteOutcome::Conflict(w2.clone())
        );
        assert_eq!(content(&platform, &h), b"# c2\n");
        assert_eq!(stat(&platform, &h, now), w2, "a stat between writes agrees");
        assert_eq!(read(&platform, &h, now), w2, "so does a read");
        assert_eq!(
            write(&platform, &h, b"# c3\n", Some(&w1), now),
            WriteOutcome::Conflict(w2.clone()),
            "a read does not forget the first content"
        );
        // Long after the tick the versions still tell the two contents apart.
        assert_eq!(stat(&platform, &h, T + 60 * SECOND), w2);
        saved(write(&platform, &h, b"# c4\n", Some(&w2), now));
    }

    #[test]
    fn writes_of_other_sizes_in_one_tick_do_not_reset_its_first_content() {
        let platform = FakePlatform::default();
        let h = whole_second_file(&platform, "g");
        let now = T + SECOND / 2;
        let w1 = saved(write(&platform, &h, b"# c1\n", None, now));
        let w2 = saved(write(&platform, &h, b"# c22\n", Some(&w1), now));
        let w3 = saved(write(&platform, &h, b"# c3\n", Some(&w2), now));
        assert_ne!(w3, w1, "same size as w1, other content");
        assert_eq!(
            write(&platform, &h, b"# c4\n", Some(&w1), now),
            WriteOutcome::Conflict(w3)
        );
    }

    #[test]
    fn a_tick_s_first_content_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let mut file = FakeFileHandleEntry::new("notes.md", b"# c0\n".to_vec());
        file.modified_ns = Some(T - 60 * SECOND);
        file.write_mtime = Some(T);
        platform.insert_file_handle("g", file);
        let first = Mutex::new(Registry::default());
        let h = reg(&platform, &first, &scope, "g", 1);
        let now = T + SECOND / 2;
        let w1 = saved(write(&platform, &h, b"# c1\n", None, now));
        let w2 = saved(write(&platform, &h, b"# c2\n", Some(&w1), now));
        commit(&first, &h, 2);
        drop(first);

        let relaunched = Mutex::new(Registry::default());
        let restored = lookup_in(&relaunched, &scope, &h.id, 3).unwrap();
        assert_eq!(stat(&platform, &restored, T + 60 * SECOND), w2);
        assert_eq!(
            write(&platform, &restored, b"# c3\n", Some(&w1), T + 60 * SECOND),
            WriteOutcome::Conflict(w2)
        );
    }

    #[test]
    fn a_save_of_unknown_content_keeps_the_tick_s_first_content() {
        let platform = FakePlatform::default();
        let h = whole_second_file(&platform, "g");
        let now = T + SECOND / 2;
        let w1 = saved(write(&platform, &h, b"# c1\n", None, now));
        // A picker save streamed from a file: its bytes land in the same tick, digest unknown.
        let mut streamed = FakeFileHandleEntry::new("notes.md", b"# c9\n".to_vec());
        streamed.modified_ns = Some(T);
        platform.insert_file_handle("g", streamed);
        let stamp = block_on(platform.stat_file_handle(&h.grant())).unwrap();
        h.observe(&stamp, now, || None);
        assert!(matches!(
            write(&platform, &h, b"# c3\n", Some(&w1), now),
            WriteOutcome::Conflict(_)
        ));
    }

    #[test]
    fn a_recent_file_too_large_to_verify_answers_by_its_stamp() {
        let platform = FakePlatform::default();
        let big = vec![b'x'; FILE_HANDLE_MAX_BYTES as usize + 1];
        let h = handle(&platform, "g", &big, T);
        let stamp = block_on(platform.stat_file_handle(&h.grant())).unwrap();
        assert_eq!(stat(&platform, &h, T + SECOND / 2), stamp_version(&stamp));
    }

    #[test]
    fn a_recent_file_gone_before_its_verify_read_surfaces() {
        let platform = FakePlatform::default();
        let h = handle(&platform, "g", b"# c1\n", T);
        let stamp = block_on(platform.stat_file_handle(&h.grant())).unwrap();
        platform.fail("read_file_handle", Error::io("modified mid-read"));
        assert_eq!(stat(&platform, &h, T), stamp_version(&stamp));
        platform.fail("read_file_handle", Error::not_found("file not found"));
        let gone = block_on(current_version(&platform, &h, T)).unwrap_err();
        assert!(gone.is(lingxia_error::code::NOT_FOUND));
    }

    #[test]
    fn an_mtime_ahead_of_this_clock_is_verified_by_content() {
        let platform = FakePlatform::default();
        let h = handle(&platform, "g", b"# c1\n", T + 10 * SECOND);
        let before = stat(&platform, &h, T);
        put(&platform, "g", "notes.md", b"# c2\n", T + 10 * SECOND);
        let after = stat(&platform, &h, T);
        assert_ne!(after, before);
        assert_eq!(
            write(&platform, &h, b"# c3\n", Some(&before), T),
            WriteOutcome::Conflict(after)
        );
    }

    #[test]
    fn a_read_then_writes_in_its_tick_conflict_with_the_read() {
        let platform = FakePlatform::default();
        let h = whole_second_file(&platform, "g");
        let now = T + SECOND / 2;
        let w1 = saved(write(&platform, &h, b"# c1\n", None, now));
        let r = read(&platform, &h, now);
        assert_eq!(r, w1);
        let w2 = saved(write(&platform, &h, b"# c2\n", Some(&r), now));
        assert_ne!(w2, r);
        assert_eq!(
            write(&platform, &h, b"# c3\n", Some(&r), now),
            WriteOutcome::Conflict(w2)
        );
    }

    #[test]
    fn a_foreign_edit_in_the_tick_of_a_stat_changes_the_version() {
        let platform = FakePlatform::default();
        let h = handle(&platform, "g", b"# c1\n", T);
        let now = T + SECOND / 2;
        let before = stat(&platform, &h, now);
        put(&platform, "g", "notes.md", b"# c2\n", T);
        let after = stat(&platform, &h, now);
        assert_ne!(after, before);
        assert_eq!(
            write(&platform, &h, b"# c3\n", Some(&before), now),
            WriteOutcome::Conflict(after)
        );
    }

    /// A pick of `grant` whose platform names the file `identity`, as iOS does: every pick of one
    /// file mints a new bookmark.
    fn repick(
        platform: &FakePlatform,
        registry: &Mutex<Registry>,
        scope: &Scope,
        grant: &str,
        identity: &str,
        now_ms: u64,
    ) -> Arc<RegisteredHandle> {
        let opened = OpenedFileHandle {
            identity: Some(identity.to_string()),
            ..opened(grant)
        };
        block_on(register(
            platform,
            registry,
            scope,
            opened,
            &host_of(scope),
            now_ms,
        ))
    }

    fn host_of(scope: &Scope) -> Vec<PathBuf> {
        match &scope.store {
            StoreId::File(path) => vec![path.clone()],
            StoreId::Memory(_) => Vec::new(),
        }
    }

    fn stored_grant(scope: &Scope, id: &str) -> FileHandleGrant {
        let reloaded = Mutex::new(Registry::default());
        lookup_in(&reloaded, scope, id, 0).unwrap().grant()
    }

    fn bookmark(name: &str) -> FileHandleGrant {
        FileHandleGrant(format!("bookmark:{name}"))
    }

    /// The store file cannot be replaced while its staging path is taken.
    fn break_store(scope: &Scope, broken: bool) {
        let StoreId::File(path) = &scope.store else {
            unreachable!()
        };
        let staging = path.with_extension("json.tmp");
        if broken {
            std::fs::create_dir_all(&staging).unwrap();
        } else {
            std::fs::remove_dir_all(&staging).unwrap();
        }
    }

    fn on_disk(scope: &Scope, id: &str) -> bool {
        lookup_in(&Mutex::new(Registry::default()), scope, id, 0).is_some()
    }

    #[test]
    fn a_forget_the_store_cannot_record_rejects_and_the_handle_stays() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let registry = Mutex::new(Registry::default());
        let kept = reg(&platform, &registry, &scope, "bookmark:a", 1);
        let other = reg(&platform, &registry, &scope, "bookmark:b", 2);
        assert!(kept.persisted() && other.persisted());

        break_store(&scope, true);
        let error = block_on(forget(&platform, &registry, &kept, &host_of(&scope))).unwrap_err();
        assert_eq!(error.code(), lingxia_error::code::IO);
        // Here and after a restart alike: the handle, its grant and its record stay.
        assert!(kept.persisted());
        assert!(lookup_in(&registry, &scope, &kept.id, 3).is_some());
        assert!(on_disk(&scope, &kept.id));
        assert!(
            platform
                .retained_file_handle_grants()
                .contains(&"bookmark:a".to_string())
        );

        break_store(&scope, false);
        block_on(forget(&platform, &registry, &kept, &host_of(&scope))).unwrap();
        assert!(lookup_in(&registry, &scope, &kept.id, 4).is_none());
        assert!(!on_disk(&scope, &kept.id));
        assert!(on_disk(&scope, &other.id));
    }

    #[test]
    fn a_handle_is_persisted_only_once_its_record_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let registry = Mutex::new(Registry::default());
        reg(&platform, &registry, &scope, "bookmark:a", 1);
        break_store(&scope, true);
        let picked = reg(&platform, &registry, &scope, "bookmark:b", 2);
        assert!(!picked.persisted(), "nothing on disk names it");
        assert!(!on_disk(&scope, &picked.id));

        // The store recovers: the next write records it.
        break_store(&scope, false);
        commit(&registry, &picked, 3);
        assert!(picked.persisted());
        assert!(on_disk(&scope, &picked.id));
    }

    #[test]
    fn a_rename_reaches_the_handle_by_stat_and_by_a_repick() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let registry = Mutex::new(Registry::default());
        let h = repick(&platform, &registry, &scope, "bookmark:a", "doc:7", 1);
        put(&platform, "bookmark:a", "renamed.md", b"x", T - 60 * SECOND);
        stat(&platform, &h, T);
        commit(&registry, &h, 2);
        assert_eq!(h.name(), "renamed.md");
        let reloaded = Mutex::new(Registry::default());
        assert_eq!(
            lookup_in(&reloaded, &scope, &h.id, 3).unwrap().name(),
            "renamed.md"
        );

        let picked = OpenedFileHandle {
            name: "again.md".to_string(),
            identity: Some("doc:7".to_string()),
            ..opened("bookmark:b")
        };
        let again = block_on(register(
            &platform,
            &registry,
            &scope,
            picked,
            &host_of(&scope),
            4,
        ));
        assert_eq!(again.id, h.id);
        assert_eq!(again.name(), "again.md");
    }

    #[test]
    fn a_saved_file_picked_again_under_a_new_bookmark_keeps_its_handle() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let registry = Mutex::new(Registry::default());
        let run = |opened: OpenedFileHandle, now| {
            block_on(register(
                &platform,
                &registry,
                &scope,
                opened,
                &host_of(&scope),
                now,
            ))
        };
        let file = || {
            let mut entry = FakeFileHandleEntry::new("notes.md", b"x".to_vec());
            entry.identity = Some("doc:7".to_string());
            entry
        };
        // Saving over an existing file reports its identity, as a fresh open does.
        platform.insert_file_handle("bookmark:a", file());
        platform.set_next_save_file_handle(Some("bookmark:a".to_string()));
        let save = SaveFileHandle {
            suggested_name: "notes.md".to_string(),
            filters: Vec::new(),
            start_in: None,
            payload: SavePayload::Bytes(b"y".to_vec()),
            owner: None,
        };
        let UserChoice::Chosen((saved, _)) = block_on(platform.save_file_handle(save)).unwrap()
        else {
            panic!("save dismissed");
        };
        let saved = run(saved, 1);

        platform.insert_file_handle("bookmark:b", file());
        platform.set_next_open_file_handle(Some("bookmark:b".to_string()));
        let open = OpenFileHandle {
            filters: Vec::new(),
            start_in: None,
            owner: None,
        };
        let UserChoice::Chosen(picked) = block_on(platform.open_file_handle(open)).unwrap() else {
            panic!("open dismissed");
        };
        let picked = run(picked, 2);

        assert_eq!(picked.id, saved.id);
        assert_eq!(list_in(&registry, &scope).len(), 1);
        assert_eq!(picked.grant(), bookmark("b"));
        assert_eq!(stored_grant(&scope, &saved.id), bookmark("b"));
    }

    #[test]
    fn another_file_or_another_scope_is_another_handle() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let app_scope = app(dir.path(), None);
        let plugin_scope = app(dir.path(), Some("p"));
        let registry = Mutex::new(Registry::default());
        let first = repick(&platform, &registry, &app_scope, "bookmark:a", "doc:7", 1);

        let other = repick(&platform, &registry, &app_scope, "bookmark:b", "doc:8", 2);
        assert_ne!(other.id, first.id);
        let plugin = repick(
            &platform,
            &registry,
            &plugin_scope,
            "bookmark:c",
            "doc:7",
            3,
        );
        assert_ne!(plugin.id, first.id);
        assert_eq!(
            first.grant(),
            bookmark("a"),
            "a pick elsewhere leaves it alone"
        );
    }

    #[test]
    fn a_repick_after_a_restart_finds_the_stored_handle() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let first = Mutex::new(Registry::default());
        let id = repick(&platform, &first, &scope, "bookmark:a", "doc:7", 1)
            .id
            .clone();
        drop(first);

        let relaunched = Mutex::new(Registry::default());
        let again = repick(&platform, &relaunched, &scope, "bookmark:b", "doc:7", 2);
        assert_eq!(again.id, id);
        assert_eq!(list_in(&relaunched, &scope).len(), 1);
        assert_eq!(stored_grant(&scope, &id), bookmark("b"));
    }

    #[test]
    fn a_replaced_grant_waits_for_the_next_reconcile_and_another_scope_keeps_it() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let plugin_scope = app(dir.path(), Some("p"));
        let registry = Mutex::new(Registry::default());
        repick(&platform, &registry, &scope, "bookmark:a", "doc:7", 1);
        repick(
            &platform,
            &registry,
            &plugin_scope,
            "bookmark:a",
            "doc:7",
            2,
        );
        repick(&platform, &registry, &scope, "bookmark:b", "doc:7", 3);
        // An I/O call may still be using it.
        assert!(
            platform
                .retained_file_handle_grants()
                .contains(&"bookmark:a".to_string())
        );

        let host = host_of(&scope);
        block_on(reconcile(
            &platform,
            &Mutex::new(Registry::default()),
            &host,
        ));
        assert!(
            platform
                .retained_file_handle_grants()
                .contains(&"bookmark:a".to_string()),
            "the plugin's handle still names it"
        );

        repick(
            &platform,
            &registry,
            &plugin_scope,
            "bookmark:c",
            "doc:7",
            4,
        );
        block_on(reconcile(
            &platform,
            &Mutex::new(Registry::default()),
            &host,
        ));
        let mut retained = platform.retained_file_handle_grants();
        retained.sort();
        assert_eq!(retained, ["bookmark:b", "bookmark:c"]);
    }

    #[test]
    fn a_repick_whose_retain_is_refused_uses_the_new_grant_and_stores_the_old() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        put(&platform, "bookmark:b", "notes.md", b"x", T);
        let registry = Mutex::new(Registry::default());
        let first = repick(&platform, &registry, &scope, "bookmark:a", "doc:7", 1);
        platform.fail(
            "retain_file_handle",
            Error::not_supported("not persistable"),
        );
        let again = repick(&platform, &registry, &scope, "bookmark:b", "doc:7", 2);

        assert_eq!(again.id, first.id);
        assert_eq!(
            again.grant(),
            bookmark("b"),
            "re-picking regains access now"
        );
        stat(&platform, &again, T + 10 * SECOND);
        commit(&registry, &again, LAST_USED_WRITE_MS * 2);
        assert_eq!(stored_grant(&scope, &first.id), bookmark("a"));

        block_on(forget(&platform, &registry, &again, &host_of(&scope))).unwrap();
        assert!(
            platform.retained_file_handle_grants().is_empty(),
            "forget releases the grant the store named"
        );
    }

    #[test]
    fn a_launch_only_handle_picked_under_a_new_grant_is_stored() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let registry = Mutex::new(Registry::default());
        platform.fail(
            "retain_file_handle",
            Error::not_supported("not persistable"),
        );
        let first = repick(&platform, &registry, &scope, "bookmark:a", "doc:7", 1);
        assert!(!first.persisted());
        platform.succeed("retain_file_handle");

        let again = repick(&platform, &registry, &scope, "bookmark:b", "doc:7", 2);
        assert_eq!(again.id, first.id);
        assert!(again.persisted());
        assert_eq!(stored_grant(&scope, &first.id), bookmark("b"));
    }

    #[test]
    fn a_late_retain_or_refresh_leaves_a_newer_grant_alone() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let registry = Mutex::new(Registry::default());
        let host = host_of(&scope);
        let entry = repick(&platform, &registry, &scope, "bookmark:a", "doc:7", 1);
        // Two overlapping pickers: b's retain resumes after c was adopted and stored.
        entry.adopt(bookmark("b"), "notes.md".to_string(), None);
        entry.adopt(bookmark("c"), "notes.md".to_string(), None);
        block_on(retain_and_store(
            &platform,
            &registry,
            &entry,
            &bookmark("c"),
            &host,
        ));
        block_on(retain_and_store(
            &platform,
            &registry,
            &entry,
            &bookmark("b"),
            &host,
        ));
        assert_eq!(entry.grant(), bookmark("c"));
        assert_eq!(stored_grant(&scope, &entry.id), bookmark("c"));

        let stamp = FileHandleStamp {
            name: "notes.md".to_string(),
            size: 1,
            modified_ns: Some(T),
            file_id: None,
            digest: None,
            writable: true,
            location: None,
            refreshed_grant: Some(bookmark("b2")),
        };
        entry.take_refreshed(&bookmark("b"), &stamp);
        assert_eq!(
            entry.grant(),
            bookmark("c"),
            "a refresh of a replaced grant is dropped"
        );
        entry.take_refreshed(&bookmark("c"), &stamp);
        assert_eq!(entry.grant(), bookmark("b2"));
    }

    #[test]
    fn a_refreshed_grant_reaches_the_store() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        put(&platform, "bookmark:old", "notes.md", b"x", T);
        let registry = Mutex::new(Registry::default());
        let picked = reg(&platform, &registry, &scope, "bookmark:old", 1);

        let mut stale = FakeFileHandleEntry::new("notes.md", b"x".to_vec());
        stale.refreshed_grant = Some("bookmark:new".to_string());
        platform.insert_file_handle("bookmark:old", stale);
        stat(&platform, &picked, T + 10 * SECOND);
        commit(&registry, &picked, 2);

        let relaunched = Mutex::new(Registry::default());
        let restored = lookup_in(&relaunched, &scope, &picked.id, 3).unwrap();
        assert_eq!(
            restored.grant(),
            FileHandleGrant("bookmark:new".to_string())
        );
    }

    #[test]
    fn a_refused_retain_at_the_cap_evicts_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let first = Mutex::new(Registry::default());
        for i in 0..MAX_SCOPE_HANDLES {
            reg(&platform, &first, &scope, &format!("c{i}"), i as u64 + 1);
        }
        drop(first);

        let relaunched = Mutex::new(Registry::default());
        platform.fail(
            "retain_file_handle",
            Error::not_supported("not persistable"),
        );
        let refused = reg(&platform, &relaunched, &scope, "refused", 1_000);
        assert!(!refused.persisted());
        let stored = list_in(&relaunched, &scope)
            .iter()
            .filter(|entry| entry.persisted())
            .count();
        assert_eq!(stored, MAX_SCOPE_HANDLES);
        assert!(
            platform
                .retained_file_handle_grants()
                .contains(&"c0".to_string())
        );
    }

    #[test]
    fn picking_a_launch_only_file_again_retains_and_stores_it() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let registry = Mutex::new(Registry::default());
        platform.fail(
            "retain_file_handle",
            Error::not_supported("not persistable"),
        );
        let first = reg(&platform, &registry, &scope, "content://docs/re", 1);
        assert!(!first.persisted());

        platform.succeed("retain_file_handle");
        let again = reg(&platform, &registry, &scope, "content://docs/re", 2);
        assert!(Arc::ptr_eq(&first, &again));
        assert!(again.persisted());
        let relaunched = Mutex::new(Registry::default());
        assert!(lookup_in(&relaunched, &scope, &first.id, 3).is_some());
    }

    #[test]
    fn picking_a_revoked_file_again_retains_its_grant_anew() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        let scope = app(dir.path(), None);
        let registry = Mutex::new(Registry::default());
        let first = reg(&platform, &registry, &scope, "content://docs/rv", 1);
        block_on(platform.release_file_handle(&first.grant())).unwrap();

        let again = reg(&platform, &registry, &scope, "content://docs/rv", 2);
        assert_eq!(again.id, first.id);
        assert!(again.persisted());
        assert!(
            platform
                .retained_file_handle_grants()
                .contains(&"content://docs/rv".to_string())
        );
    }

    #[test]
    fn an_unreadable_store_is_neither_written_nor_reconciled() {
        let dir = tempfile::tempdir().unwrap();
        let platform = FakePlatform::default();
        block_on(platform.retain_file_handle(&FileHandleGrant("content://maybe-theirs".into())))
            .unwrap();
        let path = dir.path().join("app.file-handles.json");
        std::fs::write(&path, b"{oops").unwrap();
        let scope = app(dir.path(), None);
        let registry = Mutex::new(Registry::default());

        let picked = reg(&platform, &registry, &scope, "content://docs/new", 1);
        assert!(!picked.persisted());
        block_on(reconcile(&platform, &registry, std::slice::from_ref(&path)));
        assert!(
            platform
                .retained_file_handle_grants()
                .contains(&"content://maybe-theirs".to_string())
        );
        assert!(dir.path().join("app.file-handles.json.unreadable").exists());
    }

    #[test]
    fn a_missing_file_and_a_revoked_grant_fail_apart() {
        let platform = FakePlatform::default();
        let entry = handle(&platform, "/docs/r.md", b"x", T);
        let mut revoked = FakeFileHandleEntry::new("notes.md", b"x".to_vec());
        revoked.revoked = true;
        platform.insert_file_handle("/docs/r.md", revoked);
        let err = block_on(current_version(&platform, &entry, T)).unwrap_err();
        assert_eq!(err.code(), lingxia_error::code::PERMISSION_DENIED);
        assert_eq!(err.reason(), Some("accessRevoked"));

        platform.remove_file_handle("/docs/r.md");
        let err = block_on(current_version(&platform, &entry, T)).unwrap_err();
        assert_eq!(err.code(), lingxia_error::code::NOT_FOUND);
    }

    #[test]
    fn a_path_handle_starts_dialogs_in_its_folder() {
        let file = std::env::temp_dir().join("notes.md");
        assert_eq!(
            start_in_for_grant(FileHandleGrant(file.to_string_lossy().into_owned())),
            DialogStartIn::Path(std::env::temp_dir())
        );
        let uri = FileHandleGrant("content://docs/document/1".to_string());
        assert_eq!(start_in_for_grant(uri.clone()), DialogStartIn::Grant(uri));
    }
}
