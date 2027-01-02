//! The one HTTP fetch path LingXia uses for its own bytes, behind a
//! content-addressed on-disk cache.
//!
//! Only `fetch_bytes` and `fetch_into` with [`CacheMode::Default`] or
//! [`CacheMode::Revalidate`] populate the store; `fetch_to_path` writes nothing
//! to it under [`CacheMode::Bypass`], so large transfers never churn the LRU.
//! The store does not authorize: callers check their domain grants before a
//! lookup and pass the same policy as `guard` for the network request.
use crate::redirect;
use bytes::Bytes;
use dashmap::DashMap;
use http::{HeaderMap, Request as HttpRequest, StatusCode, header};
use http_body_util::{BodyExt, Empty};
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};
use ring::digest::{SHA256, digest};
use rong_rt::http::{
    self as host_http, HttpBody, HttpResponse, NetworkAccessGuard, RequestOptions,
};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::sync::watch;

/// Bytes a store keeps before evicting least recently used entries.
pub const STORE_BUDGET_BYTES: u64 = 256 * 1024 * 1024;
/// Freshness inferred from `Last-Modified` alone never exceeds this.
const HEURISTIC_FRESHNESS_CAP: Duration = Duration::from_secs(24 * 60 * 60);
const ENTRIES: TableDefinition<&str, &[u8]> = TableDefinition::new("entries");
const LAYOUT: &str = "v1";

/// How a request uses the store.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CacheMode {
    /// Serve a fresh entry without a request; revalidate a stale one.
    #[default]
    Default,
    /// Always ask the origin, conditionally when the entry has validators.
    Revalidate,
    /// Neither read nor write the store.
    Bypass,
}

/// One fetch. `partition` keeps callers' bytes apart: an appid for an lxapp,
/// `host:<subsystem>` for bytes shared on purpose (registry icons).
#[derive(Clone)]
pub struct FetchRequest {
    pub url: String,
    pub partition: String,
    /// Optional network observer owner tag when distinct from `partition`
    /// (for example `host:view-fetch:<appid>` so Inspector does not double-count View `fetch()`).
    pub network_owner: Option<String>,
    pub headers: Vec<(String, String)>,
    pub max_bytes: u64,
    /// Bounds the whole request, body included.
    pub timeout: Duration,
    pub allow_http: bool,
    /// Bounds the socket connect phase alone.
    pub connect_timeout: Option<Duration>,
    pub cache: CacheMode,
    /// Serve a stale entry when the origin cannot be reached.
    pub stale_on_error: bool,
    /// The caller's network policy, applied to the request itself.
    pub guard: Option<Arc<dyn NetworkAccessGuard>>,
}

impl fmt::Debug for FetchRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FetchRequest")
            .field("url", &self.url)
            .field("partition", &self.partition)
            .field("network_owner", &self.network_owner)
            .field("max_bytes", &self.max_bytes)
            .field("timeout", &self.timeout)
            .field("cache", &self.cache)
            .finish_non_exhaustive()
    }
}

impl FetchRequest {
    pub fn new(url: impl Into<String>, partition: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            partition: partition.into(),
            network_owner: None,
            headers: Vec::new(),
            max_bytes: 32 * 1024 * 1024,
            timeout: Duration::from_secs(30),
            allow_http: false,
            connect_timeout: None,
            cache: CacheMode::Default,
            stale_on_error: false,
            guard: None,
        }
    }
}

/// Where a response came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Fresh,
    Revalidated,
    Network,
    StaleOnError,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchMeta {
    pub status: u16,
    pub content_type: Option<String>,
    pub size: u64,
    pub source: Source,
    /// Both empty outside a development host (`network-observer`).
    pub request_headers: Vec<(String, String)>,
    pub response_headers: Vec<(String, String)>,
    /// Time from sending the HTTP request until the response headers arrived.
    /// `None` for pure cache hits served without a network round-trip.
    pub ttfb: Option<Duration>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchErrorKind {
    InvalidUrl,
    InsecureScheme,
    Status(u16),
    TooLarge,
    Timeout,
    Denied,
    Network,
    Io,
    /// A malformed redirect or one of too many.
    Redirect,
    /// The device ran out of space, or the app its OS quota.
    StorageFull,
    Canceled,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{kind:?}: {message}")]
pub struct FetchError {
    pub kind: FetchErrorKind,
    pub message: String,
}

impl FetchError {
    fn new(kind: FetchErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
    fn io(error: std::io::Error) -> Self {
        let kind = if crate::download::manager::is_storage_full(&error) {
            FetchErrorKind::StorageFull
        } else {
            FetchErrorKind::Io
        };
        Self::new(kind, error.to_string())
    }
}

/// Index row for one cached body.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Entry {
    url: String,
    etag: Option<String>,
    last_modified: Option<String>,
    /// Unix seconds until which the body is served without a request.
    fresh_until: u64,
    no_cache: bool,
    must_revalidate: bool,
    size: u64,
    content_type: Option<String>,
    last_access: u64,
    /// The body's file name; every write takes a new one, so a reader never meets a body being
    /// replaced. Rows from before carry none and use `<key>.body`.
    #[serde(default)]
    file: Option<String>,
    /// What the server answered with, for the Runner Inspector. Only a development host keeps
    /// it: headers may carry credentials, and nothing in a shipped app reads them.
    #[cfg(feature = "network-observer")]
    #[serde(default)]
    response_headers: Vec<(String, String)>,
}

impl Entry {
    /// A row from before bodies had their own names, for the path it used.
    fn legacy() -> Self {
        Self {
            url: String::new(),
            etag: None,
            last_modified: None,
            fresh_until: 0,
            no_cache: false,
            must_revalidate: false,
            size: 0,
            content_type: None,
            last_access: 0,
            file: None,
            #[cfg(feature = "network-observer")]
            response_headers: Vec::new(),
        }
    }
}

/// A staging or unstored body file, removed on drop (a canceled transfer
/// included) unless [`Self::persist`] moved it into place.
#[derive(Debug)]
struct TempFile(PathBuf);

impl TempFile {
    async fn persist(mut self, target: &Path) -> std::io::Result<()> {
        tokio::fs::rename(&self.0, target).await?;
        self.0 = PathBuf::new();
        Ok(())
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

type Outcome = Result<(Option<Arc<TempFile>>, FetchMeta), FetchError>;

/// A content-addressed HTTP cache in a caller-supplied directory. The OS may
/// clear the directory at any time: a row without its body is a miss, and an
/// unreadable index is rebuilt empty.
pub struct Store {
    dir: PathBuf,
    budget: u64,
    db: Database,
    inflight: DashMap<String, Arc<watch::Sender<Option<Outcome>>>>,
}

impl Store {
    /// The directory the store keeps its bytes in.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn open(dir: impl Into<PathBuf>, budget: u64) -> Result<Arc<Self>, FetchError> {
        let dir = dir.into();
        std::fs::create_dir_all(dir.join(LAYOUT)).map_err(FetchError::io)?;
        let index = dir.join("index.redb");
        let db = match Database::create(&index) {
            Ok(db) => db,
            // Another live store owns this directory; wiping it would pull files from under it.
            Err(error @ redb::DatabaseError::DatabaseAlreadyOpen) => return Err(db_error(error)),
            Err(error) => {
                log::warn!("http store index unreadable, starting empty: {error}");
                let _ = std::fs::remove_file(&index);
                let _ = std::fs::remove_dir_all(dir.join(LAYOUT));
                std::fs::create_dir_all(dir.join(LAYOUT)).map_err(FetchError::io)?;
                Database::create(&index)
                    .map_err(|e| FetchError::new(FetchErrorKind::Io, e.to_string()))?
            }
        };
        let tx = db.begin_write().map_err(db_error)?;
        tx.open_table(ENTRIES).map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        let store = Self {
            dir,
            budget,
            db,
            inflight: DashMap::new(),
        };
        // The index lock makes this the only live store here: every staging file is a crash leftover.
        store.sweep_staging(|_| true);
        store.sweep_orphan_bodies();
        Ok(Arc::new(store))
    }

    /// The response body, at most `max_bytes`.
    pub async fn fetch_bytes(self: &Arc<Self>, request: FetchRequest) -> Result<Bytes, FetchError> {
        let (body, _) = self.fetch_body(request).await?;
        let mut bytes = Vec::new();
        tokio::io::AsyncReadExt::read_to_end(&mut body.open().await?, &mut bytes)
            .await
            .map_err(FetchError::io)?;
        Ok(Bytes::from(bytes))
    }

    /// [`Self::fetch_bytes`] for a plain OS thread (a native image loader): runs on
    /// the runtime executor and waits. Never call it from an async task.
    pub fn fetch_bytes_blocking(
        self: &Arc<Self>,
        request: FetchRequest,
    ) -> Result<Bytes, FetchError> {
        let (sender, receiver) = std::sync::mpsc::channel();
        let store = self.clone();
        std::mem::drop(rong_rt::RongExecutor::global().spawn(async move {
            let _ = sender.send(store.fetch_bytes(request).await);
        }));
        receiver
            .recv()
            .unwrap_or_else(|_| Err(FetchError::new(FetchErrorKind::Canceled, "runtime stopped")))
    }

    /// Copy the response body into `writer`.
    pub async fn fetch_into<W: AsyncWrite + Unpin>(
        self: &Arc<Self>,
        request: FetchRequest,
        writer: &mut W,
    ) -> Result<FetchMeta, FetchError> {
        let (body, meta) = self.fetch_body(request).await?;
        let mut file = body.open().await?;
        tokio::io::copy(&mut file, writer)
            .await
            .map_err(FetchError::io)?;
        writer.flush().await.map_err(FetchError::io)?;
        Ok(meta)
    }

    /// Write the response body to `path`, atomically: a failed fetch leaves no file.
    /// With [`CacheMode::Bypass`] the body streams straight there and the store is untouched.
    pub async fn fetch_to_path(
        self: &Arc<Self>,
        request: FetchRequest,
        path: &Path,
    ) -> Result<FetchMeta, FetchError> {
        if request.cache == CacheMode::Bypass {
            return download_to_path(&request, path, false, None).await;
        }
        let staging = TempFile(staging_path(path));
        let (body, meta) = self.fetch_body(request).await?;
        let mut file = body.open().await?;
        let mut out = tokio::fs::File::create(&staging.0)
            .await
            .map_err(FetchError::io)?;
        tokio::io::copy(&mut file, &mut out)
            .await
            .map_err(FetchError::io)?;
        out.sync_all().await.map_err(FetchError::io)?;
        drop(out);
        staging.persist(path).await.map_err(FetchError::io)?;
        Ok(meta)
    }

    /// Evict down to `budget` bytes, least recently used first.
    pub fn trim(&self, budget: u64) -> Result<u64, FetchError> {
        self.evict(budget, None)
    }

    /// Remove every entry and stray staging files; returns the bytes removed.
    pub fn clear(&self) -> Result<u64, FetchError> {
        let pid = std::process::id();
        let stray = self.sweep_staging(|owner| owner != pid);
        Ok(self.evict(0, None)? + stray)
    }

    /// Bytes the index accounts for.
    pub fn size(&self) -> Result<u64, FetchError> {
        Ok(self.entries()?.iter().map(|(_, entry)| entry.size).sum())
    }

    async fn fetch_body(
        self: &Arc<Self>,
        request: FetchRequest,
    ) -> Result<(Body, FetchMeta), FetchError> {
        check_url(&request)?;
        if request.cache == CacheMode::Bypass || !cacheable_request(&request.headers) {
            let temp = TempFile(self.dir.join(format!("bypass-{}.part", unique())));
            let (_, meta, _) = network(&request, None, Target::fresh(&temp.0)).await?;
            return Ok((Body::Temp(temp), meta));
        }
        let key = key(&request.partition, &request.url);
        if request.cache == CacheMode::Default
            && let Some(entry) = self.lookup(&key)?
            && !entry.no_cache
            && entry.fresh_until > now()
        {
            within_limit(&entry, &request)?;
            if let Some(body) = self.open_body(&key, &entry) {
                self.touch(&key);
                return Ok((
                    body,
                    meta_of(&entry, request.headers.clone(), Source::Fresh, None),
                ));
            }
        }
        // Waiters on one key share a transfer; it stops when the last one leaves.
        let flight = format!("{key}:{}", request.max_bytes);
        let mut receiver = match self.inflight.entry(flight.clone()) {
            dashmap::Entry::Occupied(pending) => pending.get().subscribe(),
            dashmap::Entry::Vacant(slot) => {
                let (sender, receiver) = watch::channel(None);
                let sender = Arc::new(sender);
                slot.insert(sender.clone());
                let store = self.clone();
                let request = request.clone();
                let key = key.clone();
                tokio::spawn(async move {
                    let outcome = tokio::select! {
                        outcome = store.refresh(&key, &request) => outcome,
                        _ = sender.closed() => Err(FetchError::new(FetchErrorKind::Canceled, "no waiters")),
                    };
                    store.inflight.remove(&flight);
                    let _ = sender.send(Some(outcome));
                });
                receiver
            }
        };
        let outcome = loop {
            if let Some(outcome) = receiver.borrow_and_update().clone() {
                break outcome;
            }
            if receiver.changed().await.is_err() {
                break Err(FetchError::new(FetchErrorKind::Canceled, "transfer ended"));
            }
        };
        let (temp, meta) = outcome?;
        if let Some(temp) = temp {
            return Ok((Body::Shared(temp), meta));
        }
        // Stored (or revalidated) under its own name: open that before anything replaces it.
        let entry = self.lookup(&key)?.ok_or_else(|| {
            FetchError::new(
                FetchErrorKind::Io,
                "the stored body went away before it was read",
            )
        })?;
        within_limit(&entry, &request)?;
        let body = self.open_body(&key, &entry).ok_or_else(|| {
            FetchError::new(
                FetchErrorKind::Io,
                "the stored body went away before it was read",
            )
        })?;
        Ok((body, meta))
    }

    /// The entry's body, opened: a reader keeps it whatever is written or evicted after.
    fn open_body(&self, key: &str, entry: &Entry) -> Option<Body> {
        std::fs::File::open(self.body_path(key, entry))
            .ok()
            .map(Body::Cached)
    }

    /// Fetch or revalidate `key`; a stored body lands under its path, an unstorable one in a temp file.
    async fn refresh(self: &Arc<Self>, key: &str, request: &FetchRequest) -> Outcome {
        let cached = self.lookup(key)?;
        let temp = TempFile(self.dir.join(format!("{key}-{}.part", unique())));
        let result = network(request, cached.as_ref(), Target::fresh(&temp.0)).await;
        match result {
            Ok((StatusCode::NOT_MODIFIED, meta_304, headers)) => {
                let Some(mut entry) = cached else {
                    return Err(FetchError::new(
                        FetchErrorKind::Status(304),
                        "304 without a cached body",
                    ));
                };
                apply_freshness(&mut entry, &headers);
                entry.etag = header_string(&headers, header::ETAG).or(entry.etag);
                entry.last_modified =
                    header_string(&headers, header::LAST_MODIFIED).or(entry.last_modified);
                #[cfg(feature = "network-observer")]
                merge_revalidated_headers(&mut entry, &headers);
                entry.last_access = now();
                self.put(key, &entry)?;
                Ok((
                    None,
                    meta_of(
                        &entry,
                        meta_304.request_headers,
                        Source::Revalidated,
                        meta_304.ttfb,
                    ),
                ))
            }
            Ok((status, meta, headers)) => {
                if !storable(status, &headers, request.partition.starts_with("host:")) {
                    return Ok((Some(Arc::new(temp)), meta));
                }
                let mut entry = Entry {
                    url: request.url.clone(),
                    etag: header_string(&headers, header::ETAG),
                    last_modified: header_string(&headers, header::LAST_MODIFIED),
                    fresh_until: 0,
                    no_cache: false,
                    must_revalidate: false,
                    size: meta.size,
                    content_type: meta.content_type.clone(),
                    last_access: now(),
                    file: Some(format!("{key}-{}.body", unique())),
                    #[cfg(feature = "network-observer")]
                    response_headers: header_pairs(&headers),
                };
                apply_freshness(&mut entry, &headers);
                let body = self.body_path(key, &entry);
                if let Some(parent) = body.parent() {
                    tokio::fs::create_dir_all(parent)
                        .await
                        .map_err(FetchError::io)?;
                }
                // The new body lands under its own name, the row moves to it, then the old body
                // goes: a reader of either sees a whole one.
                temp.persist(&body).await.map_err(FetchError::io)?;
                self.put(key, &entry)?;
                if let Some(old) = &cached
                    && old.file != entry.file
                {
                    let _ = std::fs::remove_file(self.body_path(key, old));
                }
                let store = self.clone();
                let keep = key.to_string();
                tokio::task::spawn_blocking(move || store.evict(store.budget, Some(&keep)))
                    .await
                    .map_err(|e| FetchError::io(std::io::Error::other(e)))??;
                Ok((None, meta))
            }
            Err(error) => {
                drop(temp);
                match cached {
                    Some(entry)
                        if request.stale_on_error
                            && !entry.must_revalidate
                            && !entry.no_cache
                            && matches!(
                                error.kind,
                                // A captive portal answers with an address of its own.
                                FetchErrorKind::Network
                                    | FetchErrorKind::Timeout
                                    | FetchErrorKind::Denied
                            )
                            && self.body_path(key, &entry).exists() =>
                    {
                        self.touch(key);
                        Ok((
                            None,
                            meta_of(&entry, request.headers.clone(), Source::StaleOnError, None),
                        ))
                    }
                    _ => Err(error),
                }
            }
        }
    }

    fn body_path(&self, key: &str, entry: &Entry) -> PathBuf {
        let name = entry.file.clone().unwrap_or_else(|| format!("{key}.body"));
        self.dir.join(LAYOUT).join(&key[..2]).join(name)
    }

    /// The row for `key`, if its body is still on disk.
    fn lookup(&self, key: &str) -> Result<Option<Entry>, FetchError> {
        let entry = {
            let tx = self.db.begin_read().map_err(db_error)?;
            let table = tx.open_table(ENTRIES).map_err(db_error)?;
            let Some(value) = table.get(key).map_err(db_error)? else {
                return Ok(None);
            };
            serde_json::from_slice::<Entry>(value.value()).ok()
        };
        match entry {
            Some(entry)
                if std::fs::metadata(self.body_path(key, &entry))
                    .is_ok_and(|m| m.len() == entry.size) =>
            {
                Ok(Some(entry))
            }
            entry => {
                self.remove_rows(&[(key.to_string(), entry)])?;
                Ok(None)
            }
        }
    }

    fn put(&self, key: &str, entry: &Entry) -> Result<(), FetchError> {
        let value = serde_json::to_vec(entry)
            .map_err(|e| FetchError::new(FetchErrorKind::Io, e.to_string()))?;
        let tx = self.db.begin_write().map_err(db_error)?;
        tx.open_table(ENTRIES)
            .map_err(db_error)?
            .insert(key, value.as_slice())
            .map_err(db_error)?;
        tx.commit().map_err(db_error)
    }

    fn touch(&self, key: &str) {
        if let Ok(Some(mut entry)) = self.lookup(key) {
            entry.last_access = now();
            let _ = self.put(key, &entry);
        }
    }

    /// Drops `rows` in one index transaction, then their bodies.
    fn remove_rows(&self, rows: &[(String, Option<Entry>)]) -> Result<(), FetchError> {
        if rows.is_empty() {
            return Ok(());
        }
        let tx = self.db.begin_write().map_err(db_error)?;
        {
            let mut table = tx.open_table(ENTRIES).map_err(db_error)?;
            for (key, _) in rows {
                table.remove(key.as_str()).map_err(db_error)?;
            }
        }
        tx.commit().map_err(db_error)?;
        for (key, entry) in rows {
            let legacy = Entry::legacy();
            let _ = std::fs::remove_file(self.body_path(key, entry.as_ref().unwrap_or(&legacy)));
        }
        Ok(())
    }

    /// Remove this store's own staging files (`<key|bypass>-<pid>-<seq>.part`)
    /// whose writer pid passes `stray`; returns the bytes removed.
    fn sweep_staging(&self, stray: impl Fn(u32) -> bool) -> u64 {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return 0;
        };
        let mut freed = 0;
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(owner) = name.to_str().and_then(staging_owner) else {
                continue;
            };
            if !stray(owner) {
                continue;
            }
            let len = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            if std::fs::remove_file(entry.path()).is_ok() {
                freed += len;
            }
        }
        freed
    }

    /// Bodies no row names: one a reader held open when it was replaced or evicted (Windows
    /// cannot remove an open file), or one a crash left between writing it and its row.
    fn sweep_orphan_bodies(&self) {
        let Ok(entries) = self.entries() else {
            return;
        };
        let named: std::collections::HashSet<PathBuf> = entries
            .iter()
            .map(|(key, entry)| self.body_path(key, entry))
            .collect();
        let Ok(shards) = std::fs::read_dir(self.dir.join(LAYOUT)) else {
            return;
        };
        for file in shards
            .flatten()
            .filter_map(|shard| std::fs::read_dir(shard.path()).ok())
            .flatten()
            .flatten()
        {
            let path = file.path();
            if path.extension().is_some_and(|ext| ext == "body") && !named.contains(&path) {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    fn entries(&self) -> Result<Vec<(String, Entry)>, FetchError> {
        let tx = self.db.begin_read().map_err(db_error)?;
        let table = tx.open_table(ENTRIES).map_err(db_error)?;
        let mut entries = Vec::new();
        for row in table.iter().map_err(db_error)? {
            let (key, value) = row.map_err(db_error)?;
            if let Ok(entry) = serde_json::from_slice::<Entry>(value.value()) {
                entries.push((key.value().to_string(), entry));
            }
        }
        Ok(entries)
    }

    /// Remove least recently used entries until at most `budget` bytes remain;
    /// `keep` (the entry just written) is never removed by its own write.
    fn evict(&self, budget: u64, keep: Option<&str>) -> Result<u64, FetchError> {
        let mut entries = self.entries()?;
        let mut total: u64 = entries.iter().map(|(_, entry)| entry.size).sum();
        entries.sort_by_key(|(_, entry)| entry.last_access);
        let mut freed = 0;
        let mut gone = Vec::new();
        for (key, entry) in entries {
            if total <= budget {
                break;
            }
            if Some(key.as_str()) == keep {
                continue;
            }
            total -= entry.size;
            freed += entry.size;
            gone.push((key, Some(entry)));
        }
        self.remove_rows(&gone)?;
        Ok(freed)
    }
}

/// A body to read once: cached bodies stay, private ones go when read.
enum Body {
    /// Opened when found, so eviction or a newer write cannot take it from the reader.
    Cached(std::fs::File),
    Shared(Arc<TempFile>),
    Temp(TempFile),
}

impl Body {
    /// The body to read from; a private one is removed once `self` drops after reading.
    async fn open(&self) -> Result<tokio::fs::File, FetchError> {
        match self {
            Self::Cached(file) => Ok(tokio::fs::File::from_std(
                file.try_clone().map_err(FetchError::io)?,
            )),
            Self::Shared(temp) => tokio::fs::File::open(&temp.0).await.map_err(FetchError::io),
            Self::Temp(temp) => tokio::fs::File::open(&temp.0).await.map_err(FetchError::io),
        }
    }
}

/// Only a request whose headers cannot change the answer shares a stored one: credentials,
/// ranges and anything bespoke go to the origin every time.
fn cacheable_request(headers: &[(String, String)]) -> bool {
    headers.iter().all(|(name, _)| {
        name.eq_ignore_ascii_case("accept") || name.eq_ignore_ascii_case("accept-language")
    })
}

/// Whether a response may be stored: a whole `200` the origin allows storing, that sets no
/// cookie and varies on nothing a request here changes; `private` only in an app's own partition.
fn storable(status: StatusCode, headers: &HeaderMap, shared_partition: bool) -> bool {
    let directives = CacheControl::parse(headers);
    let varies = headers
        .get_all(header::VARY)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .any(|name| !name.is_empty() && !name.eq_ignore_ascii_case("accept-encoding"));
    status == StatusCode::OK
        && !directives.no_store
        && !(directives.private && shared_partition)
        && !headers.contains_key(header::SET_COOKIE)
        && !varies
}

/// A stored body is still bounded by the asker's own limit, whoever stored it.
fn within_limit(entry: &Entry, request: &FetchRequest) -> Result<(), FetchError> {
    if entry.size > request.max_bytes {
        return Err(FetchError::new(
            FetchErrorKind::TooLarge,
            "stored body over the limit",
        ));
    }
    Ok(())
}

fn check_url(request: &FetchRequest) -> Result<(), FetchError> {
    let uri: http::Uri = request
        .url
        .parse()
        .map_err(|_| FetchError::new(FetchErrorKind::InvalidUrl, request.url.clone()))?;
    check_uri(&uri, request)
}

fn check_uri(uri: &http::Uri, request: &FetchRequest) -> Result<(), FetchError> {
    match uri.scheme_str() {
        Some("https") if uri.host().is_some() => Ok(()),
        Some("http") if uri.host().is_some() && request.allow_http => Ok(()),
        Some("http") => Err(FetchError::new(
            FetchErrorKind::InsecureScheme,
            uri.to_string(),
        )),
        _ => Err(FetchError::new(FetchErrorKind::InvalidUrl, uri.to_string())),
    }
}

/// Sends `first` and follows redirects, each hop under the request's own rules: `allow_http`
/// and the guard. Dropping the sender aborts the body still arriving. The flag tells an answer
/// that came by a redirect.
async fn send(
    request: &FetchRequest,
    first: HttpRequest<()>,
) -> Result<(HttpResponse, tokio::sync::oneshot::Sender<()>, bool), FetchError> {
    let bad_redirect = |error: String| FetchError::new(FetchErrorKind::Redirect, error);
    let (first, ()) = first.into_parts();
    let (mut uri, mut headers) = (first.uri, first.headers);
    for hop_index in 0..=redirect::MAX_REDIRECTS {
        let mut hop = HttpRequest::new(
            Empty::<Bytes>::new()
                .map_err(|never| match never {})
                .boxed(),
        );
        *hop.method_mut() = first.method.clone();
        *hop.uri_mut() = uri.clone();
        *hop.headers_mut() = headers.clone();
        crate::tag_network_kind(&mut hop, crate::TransferKind::Download);
        let (abort_tx, abort_rx) = tokio::sync::oneshot::channel::<()>();
        // Past the caller's own deadline, which ends the exchange as a timeout, not a network error.
        let mut options = RequestOptions::new()
            .with_abort(abort_rx)
            .with_request_timeout(request.timeout + Duration::from_secs(5));
        if let Some(connect) = request.connect_timeout {
            options = options.with_connect_timeout(connect);
        }
        if let Some(guard) = &request.guard {
            options = options.with_network_access_guard(guard.clone());
        }
        let response = host_http::send_stream(hop, options)
            .await
            .map_err(|e| match e.kind() {
                host_http::HttpErrorKind::AccessDenied => {
                    FetchError::new(FetchErrorKind::Denied, e.message())
                }
                _ => FetchError::new(FetchErrorKind::Network, e.to_string()),
            })?;
        let Some((from, next)) =
            redirect::target(&uri, response.status, &response.headers).map_err(bad_redirect)?
        else {
            return Ok((response, abort_tx, hop_index > 0));
        };
        uri = next
            .as_str()
            .parse()
            .map_err(|_| FetchError::new(FetchErrorKind::InvalidUrl, next.to_string()))?;
        check_uri(&uri, request)?;
        if next.origin() != from.origin() {
            redirect::drop_secrets(&mut headers);
        }
        // They describe the body this URL itself once answered.
        headers.remove(header::IF_NONE_MATCH);
        headers.remove(header::IF_MODIFIED_SINCE);
    }
    Err(bad_redirect("too many redirects".into()))
}

/// Bytes so far (resumed ones included) and the total when known.
pub type Progress<'a> = &'a (dyn Fn(u64, Option<u64>) + Send + Sync);

/// Where a response body goes.
struct Target<'a> {
    path: &'a Path,
    /// Bytes already in `path` to continue from with a `Range` request.
    resume_from: u64,
    /// Leave a partial body for a later resume instead of removing it.
    keep_partial: bool,
    progress: Option<Progress<'a>>,
}

impl<'a> Target<'a> {
    fn fresh(path: &'a Path) -> Self {
        Self {
            path,
            resume_from: 0,
            keep_partial: false,
            progress: None,
        }
    }
}

/// One GET into `target`, conditional on `cached`. A 304 writes nothing.
async fn network(
    request: &FetchRequest,
    cached: Option<&Entry>,
    target: Target<'_>,
) -> Result<(StatusCode, FetchMeta, HeaderMap), FetchError> {
    let mut builder = HttpRequest::builder()
        .uri(&request.url)
        .header(header::USER_AGENT, rong_rt::get_user_agent());
    for (name, value) in &request.headers {
        builder = builder.header(name, value);
    }
    if target.resume_from > 0 {
        builder = builder.header(header::RANGE, format!("bytes={}-", target.resume_from));
    }
    if let Some(entry) = cached {
        if let Some(etag) = &entry.etag {
            builder = builder.header(header::IF_NONE_MATCH, etag);
        }
        if let Some(modified) = &entry.last_modified {
            builder = builder.header(header::IF_MODIFIED_SINCE, modified);
        }
    }
    let http_request = builder
        .body(())
        .map_err(|e| FetchError::new(FetchErrorKind::InvalidUrl, e.to_string()))?;
    let sent_headers = header_pairs(http_request.headers());
    // `timeout` below bounds the whole exchange, redirects and body included.
    let transfer = async {
        let started = std::time::Instant::now();
        let (mut response, _abort, redirected) = send(request, http_request).await?;
        let ttfb = started.elapsed();
        let mut recv_headers = header_pairs(&response.headers);
        if redirected {
            // The URL may lead elsewhere next time, so this answer is not its own to keep.
            response.headers.insert(
                header::CACHE_CONTROL,
                header::HeaderValue::from_static("no-store"),
            );
        }
        let status = response.status;
        if status == StatusCode::NOT_MODIFIED && cached.is_some() {
            append_cache_header(&mut recv_headers, Source::Revalidated);
            let meta = FetchMeta {
                status: 304,
                content_type: None,
                size: 0,
                source: Source::Revalidated,
                request_headers: sent_headers,
                response_headers: recv_headers,
                ttfb: Some(ttfb),
            };
            return Ok((status, meta, response.headers));
        }
        if !status.is_success() {
            return Err(FetchError::new(
                FetchErrorKind::Status(status.as_u16()),
                format!("HTTP {status}"),
            ));
        }
        // A 206 continues the partial body; a 200 to a range request starts over.
        let mut size = if status == StatusCode::PARTIAL_CONTENT {
            let start = header_string(&response.headers, header::CONTENT_RANGE).and_then(|range| {
                range
                    .strip_prefix("bytes ")?
                    .split('-')
                    .next()?
                    .parse::<u64>()
                    .ok()
            });
            if start != Some(target.resume_from) {
                return Err(FetchError::new(
                    FetchErrorKind::Status(206),
                    format!(
                        "resume range starts at {start:?}, expected {}",
                        target.resume_from
                    ),
                ));
            }
            target.resume_from
        } else {
            0
        };
        let declared = response
            .headers
            .get(header::CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok()?.parse::<u64>().ok())
            .map(|length| size + length);
        if declared.is_some_and(|length| length > request.max_bytes) {
            return Err(FetchError::new(
                FetchErrorKind::TooLarge,
                "declared length over the limit",
            ));
        }
        // Written in place, not through tokio's background writes: however this future
        // ends (done, failed, timed out or dropped), every byte written is in the file.
        let mut file = if size > 0 {
            std::fs::OpenOptions::new().append(true).open(target.path)
        } else {
            std::fs::File::create(target.path)
        }
        .map_err(FetchError::io)?;
        let mut chunks = match response.body {
            HttpBody::Empty => None,
            HttpBody::Small(bytes) => Some(Err(bytes)),
            HttpBody::Stream(chunks) => Some(Ok(chunks)),
        };
        loop {
            let chunk = match &mut chunks {
                None => break,
                Some(Err(bytes)) => {
                    let bytes = std::mem::take(bytes);
                    chunks = None;
                    bytes
                }
                Some(Ok(stream)) => match stream.recv().await {
                    Some(chunk) => {
                        chunk.map_err(|e| FetchError::new(FetchErrorKind::Network, e))?
                    }
                    None => break,
                },
            };
            size += chunk.len() as u64;
            if size > request.max_bytes {
                return Err(FetchError::new(
                    FetchErrorKind::TooLarge,
                    "body over the limit",
                ));
            }
            std::io::Write::write_all(&mut file, &chunk).map_err(FetchError::io)?;
            if let Some(progress) = target.progress {
                progress(size, declared);
            }
        }
        tokio::task::spawn_blocking(move || file.sync_all())
            .await
            .map_err(|e| FetchError::io(std::io::Error::other(e)))?
            .map_err(FetchError::io)?;
        append_cache_header(&mut recv_headers, Source::Network);
        let meta = FetchMeta {
            status: status.as_u16(),
            content_type: header_string(&response.headers, header::CONTENT_TYPE),
            size,
            source: Source::Network,
            request_headers: sent_headers,
            response_headers: recv_headers,
            ttfb: Some(ttfb),
        };
        Ok((status, meta, response.headers))
    };
    let owner = request
        .network_owner
        .as_deref()
        .unwrap_or(&request.partition);
    let result = crate::scope_network_owner(owner, async {
        tokio::time::timeout(request.timeout, transfer)
            .await
            .unwrap_or_else(|_| {
                Err(FetchError::new(
                    FetchErrorKind::Timeout,
                    "request timed out",
                ))
            })
    })
    .await;
    if result.is_err() && !target.keep_partial {
        let _ = tokio::fs::remove_file(target.path).await;
    }
    result
}

/// A `HEAD` request: the status, type and declared length of what a GET would bring, through
/// the request's guard, never the store.
pub async fn head(request: &FetchRequest) -> Result<FetchMeta, FetchError> {
    check_url(request)?;
    let mut builder = HttpRequest::builder()
        .method(http::Method::HEAD)
        .uri(&request.url)
        .header(header::USER_AGENT, rong_rt::get_user_agent());
    for (name, value) in &request.headers {
        builder = builder.header(name, value);
    }
    let http_request = builder
        .body(())
        .map_err(|e| FetchError::new(FetchErrorKind::InvalidUrl, e.to_string()))?;
    let sent_headers = header_pairs(http_request.headers());
    let exchange = async {
        let started = std::time::Instant::now();
        let (response, _abort, _) = send(request, http_request).await?;
        let ttfb = started.elapsed();
        if !response.status.is_success() {
            return Err(FetchError::new(
                FetchErrorKind::Status(response.status.as_u16()),
                format!("HTTP {}", response.status),
            ));
        }
        Ok(FetchMeta {
            status: response.status.as_u16(),
            content_type: header_string(&response.headers, header::CONTENT_TYPE),
            size: response
                .headers
                .get(header::CONTENT_LENGTH)
                .and_then(|value| value.to_str().ok()?.parse().ok())
                .unwrap_or(0),
            source: Source::Network,
            request_headers: sent_headers,
            response_headers: header_pairs(&response.headers),
            ttfb: Some(ttfb),
        })
    };
    let owner = request
        .network_owner
        .as_deref()
        .unwrap_or(&request.partition);
    crate::scope_network_owner(owner, async {
        tokio::time::timeout(request.timeout, exchange)
            .await
            .unwrap_or_else(|_| {
                Err(FetchError::new(
                    FetchErrorKind::Timeout,
                    "request timed out",
                ))
            })
    })
    .await
}

/// The staging file a resumable download of `path` continues from.
pub fn partial_path(path: &Path) -> PathBuf {
    path.with_extension("part")
}

/// Bytes already staged for `path`.
pub fn partial_len(path: &Path) -> u64 {
    std::fs::metadata(partial_path(path))
        .ok()
        .filter(|meta| meta.is_file())
        .map(|meta| meta.len())
        .unwrap_or(0)
}

/// Download straight to `path`, never through a store. With `resume` it stages in
/// [`partial_path`]: a staged partial body continues with a `Range` request and a
/// failure keeps it for the next call. Otherwise each call stages privately, so
/// concurrent downloads never share a staging file. `path` appears only complete.
pub async fn download_to_path(
    request: &FetchRequest,
    path: &Path,
    resume: bool,
    progress: Option<Progress<'_>>,
) -> Result<FetchMeta, FetchError> {
    check_url(request)?;
    let staging = if resume {
        partial_path(path)
    } else {
        staging_path(path)
    };
    // A resumable download keeps its partial body for the next call; any other goes if dropped.
    let guard = (!resume).then(|| TempFile(staging.clone()));
    let resume_from = if resume { partial_len(path) } else { 0 };
    let target = Target {
        path: &staging,
        resume_from,
        keep_partial: resume,
        progress,
    };
    let (_, meta, _) = network(request, None, target).await?;
    match guard {
        Some(guard) => guard.persist(path).await,
        None => tokio::fs::rename(&staging, path).await,
    }
    .map_err(FetchError::io)?;
    Ok(meta)
}

#[derive(Default)]
struct CacheControl {
    no_store: bool,
    private: bool,
    no_cache: bool,
    must_revalidate: bool,
    max_age: Option<u64>,
}

impl CacheControl {
    fn parse(headers: &HeaderMap) -> Self {
        let mut directives = Self::default();
        for value in headers.get_all(header::CACHE_CONTROL) {
            let Ok(value) = value.to_str() else { continue };
            for directive in value.split(',').map(|d| d.trim().to_ascii_lowercase()) {
                match directive.split_once('=') {
                    Some(("max-age", seconds)) => {
                        directives.max_age = seconds.trim_matches('"').parse().ok();
                    }
                    _ if directive == "no-store" => directives.no_store = true,
                    _ if directive == "private" || directive.starts_with("private=") => {
                        directives.private = true
                    }
                    _ if directive == "no-cache" || directive.starts_with("no-cache=") => {
                        directives.no_cache = true
                    }
                    _ if directive == "must-revalidate" => directives.must_revalidate = true,
                    _ => {}
                }
            }
        }
        directives
    }
}

/// `max-age`, else `Expires`, else a tenth of the time since `Last-Modified` (capped).
fn apply_freshness(entry: &mut Entry, headers: &HeaderMap) {
    let directives = CacheControl::parse(headers);
    let date = header_time(headers, header::DATE).unwrap_or_else(SystemTime::now);
    let lifetime = if let Some(seconds) = directives.max_age {
        Duration::from_secs(seconds)
    } else if let Some(expires) = header_time(headers, header::EXPIRES) {
        expires.duration_since(date).unwrap_or_default()
    } else if let Some(modified) = header_time(headers, header::LAST_MODIFIED).or_else(|| {
        entry
            .last_modified
            .as_deref()
            .and_then(|v| httpdate::parse_http_date(v).ok())
    }) {
        (date.duration_since(modified).unwrap_or_default() / 10).min(HEURISTIC_FRESHNESS_CAP)
    } else {
        Duration::ZERO
    };
    // Time the response already spent in caches on the way counts against its lifetime.
    let age = headers
        .get(header::AGE)
        .and_then(|value| value.to_str().ok()?.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let lifetime = lifetime.saturating_sub(Duration::from_secs(age));
    entry.no_cache = directives.no_cache;
    entry.must_revalidate = directives.must_revalidate;
    entry.fresh_until = now() + lifetime.as_secs();
}

fn header_string(headers: &HeaderMap, name: header::HeaderName) -> Option<String> {
    headers.get(name)?.to_str().ok().map(str::to_string)
}

fn header_time(headers: &HeaderMap, name: header::HeaderName) -> Option<SystemTime> {
    httpdate::parse_http_date(headers.get(name)?.to_str().ok()?).ok()
}

/// Empty outside a development host, where nothing reads them.
fn header_pairs(headers: &HeaderMap) -> Vec<(String, String)> {
    if !cfg!(feature = "network-observer") {
        return Vec::new();
    }
    headers
        .iter()
        .map(|(name, value)| {
            (
                name.as_str().to_string(),
                String::from_utf8_lossy(value.as_bytes()).into_owned(),
            )
        })
        .collect()
}

#[cfg(feature = "network-observer")]
fn seed_legacy_entry_headers(entry: &Entry, out: &mut Vec<(String, String)>) {
    if !out.is_empty() {
        return;
    }
    if let Some(ct) = &entry.content_type {
        out.push(("content-type".to_string(), ct.clone()));
    }
    if let Some(etag) = &entry.etag {
        out.push(("etag".to_string(), etag.clone()));
    }
    if let Some(lm) = &entry.last_modified {
        out.push(("last-modified".to_string(), lm.clone()));
    }
}

/// RFC 9111 §3.2: update stored headers with fields provided in a `304 Not Modified` response
/// while preserving representation headers (such as `content-type` and cached `content-length`).
#[cfg(feature = "network-observer")]
fn merge_revalidated_headers(entry: &mut Entry, fresh: &HeaderMap) {
    let mut merged = std::mem::take(&mut entry.response_headers);
    seed_legacy_entry_headers(entry, &mut merged);
    merged.retain(|(name, _)| {
        name.eq_ignore_ascii_case("content-length") || !fresh.contains_key(name.as_str())
    });
    for (name, value) in fresh {
        // A 200 with `Set-Cookie` is never stored; nor may a 304 leave one on disk.
        if name == header::CONTENT_LENGTH
            || name == header::SET_COOKIE
            || name == header::CONNECTION
            || name == header::TRANSFER_ENCODING
            || name == "keep-alive"
        {
            continue;
        }
        merged.push((
            name.as_str().to_string(),
            String::from_utf8_lossy(value.as_bytes()).into_owned(),
        ));
    }
    entry.response_headers = merged;
}

fn append_cache_header(headers: &mut Vec<(String, String)>, source: Source) {
    if !cfg!(feature = "network-observer") {
        return;
    }
    let label = match source {
        Source::Network => "MISS",
        Source::Fresh => "HIT (fresh)",
        Source::Revalidated => "HIT (304 revalidated)",
        Source::StaleOnError => "HIT (stale-on-error)",
    };
    headers.push(("x-lingxia-cache".to_string(), label.to_string()));
}

fn meta_of(
    entry: &Entry,
    request_headers: Vec<(String, String)>,
    source: Source,
    ttfb: Option<Duration>,
) -> FetchMeta {
    #[cfg(feature = "network-observer")]
    let response_headers = {
        let mut headers = entry.response_headers.clone();
        seed_legacy_entry_headers(entry, &mut headers);
        append_cache_header(&mut headers, source);
        headers
    };
    #[cfg(not(feature = "network-observer"))]
    let response_headers = Vec::new();
    FetchMeta {
        status: 200,
        content_type: entry.content_type.clone(),
        size: entry.size,
        source,
        request_headers: if cfg!(feature = "network-observer") {
            request_headers
        } else {
            Vec::new()
        },
        response_headers,
        ttfb,
    }
}

/// Partitions never share keys: `partition` and the URL are hashed together.
fn key(partition: &str, url: &str) -> String {
    let input = format!("{partition}\0{url}");
    digest(&SHA256, input.as_bytes())
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn staging_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.part", unique()));
    path.with_file_name(name)
}

/// The writer pid of a store staging file name, as [`unique`] spells it.
fn staging_owner(name: &str) -> Option<u32> {
    let mut parts = name.strip_suffix(".part")?.rsplitn(3, '-');
    parts.next()?.parse::<u64>().ok()?;
    let pid = parts.next()?.parse().ok()?;
    parts
        .next()
        .filter(|prefix| *prefix == "bypass" || prefix.len() == 64)?;
    Some(pid)
}

fn unique() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!(
        "{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn db_error(error: impl fmt::Display) -> FetchError {
    FetchError::new(FetchErrorKind::Io, format!("http store index: {error}"))
}

static SHARED: std::sync::OnceLock<Arc<Store>> = std::sync::OnceLock::new();

/// Install the host's store; the first call wins.
pub fn install(store: Arc<Store>) {
    let _ = SHARED.set(store);
}

/// The host's store, once installed.
pub fn shared() -> Option<Arc<Store>> {
    SHARED.get().cloned()
}

#[cfg(test)]
#[path = "store/tests.rs"]
mod tests;
