use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const DOWNLOAD_STAGING_DIR: &str = ".download-staging";
/// Inside download staging: downloads bound for temp, the only staging that counts
/// toward the temp limit.
const TEMP_STAGING_DIR: &str = "temp";
/// Inside download staging: downloads bound for userdata, whose staging is room
/// already promised in userdata.
const USERDATA_STAGING_DIR: &str = "userdata";
/// Shared roots of per-app dirs: `<data>/lingxia/{userdata,usercache}/<app>`.
const USER_DATA_ROOT: &str = "userdata";
const USER_CACHE_ROOT: &str = "usercache";

const MIB: u64 = 1024 * 1024;
/// Temp files of one session.
pub const TEMP_MAX_BYTES: u64 = 1024 * MIB;
/// One lxapp's usercache at most; LRU-evicted from 80 % down to 50 %. On a small
/// volume it is a tenth of the volume instead, so eviction still starts before the
/// device fills (see `usercache_max_bytes`).
const USERCACHE_MAX_BYTES: u64 = 2048 * MIB;
const USERCACHE_MIN_BYTES: u64 = 256 * MIB;
/// One lxapp's userdata, so one lxapp cannot crowd out the others.
pub const USERDATA_MAX_BYTES: u64 = 4096 * MIB;
/// Userdata plus usercache of every lxapp in the host.
pub const APP_STORAGE_MAX_BYTES: u64 = 16384 * MIB;
/// Free space LingXia leaves on the volume: 5 % of it, at most 512 MiB, at least
/// 64 MiB. Close to the OS's own low-storage line, so LingXia gives up its caches
/// about when the system starts warning, not long before.
const RESERVE_MIN_BYTES: u64 = 64 * MIB;
const RESERVE_MAX_BYTES: u64 = 512 * MIB;
/// Usercache used this recently survives keeping the reserve; only a write that
/// needs the room takes it.
const RECENT_CACHE_GRACE: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// A limit LingXia keeps on an lxapp's files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quota {
    /// Temp files of one session.
    Temp,
    /// One lxapp's usercache.
    UserCache,
    /// One lxapp's userdata.
    UserData,
    /// Userdata plus usercache of every lxapp in the host.
    Host,
}

impl Quota {
    /// The name in error data.
    pub fn name(self) -> &'static str {
        match self {
            Self::Temp => "temp",
            Self::UserCache => "usercache",
            Self::UserData => "userdata",
            Self::Host => "host",
        }
    }

    pub fn limit_bytes(self) -> u64 {
        match self {
            Self::Temp => TEMP_MAX_BYTES,
            Self::UserCache => usercache_max_bytes(),
            Self::UserData => USERDATA_MAX_BYTES,
            Self::Host => APP_STORAGE_MAX_BYTES,
        }
    }
}

/// Why a write LingXia bounds cannot go ahead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageQuotaError {
    /// The write would pass `quota`. `used_bytes` is what counted toward it when
    /// the write was refused; the host-wide limit names none, since it is mostly
    /// other lxapps' bytes. `requested_bytes` is the size of the file being
    /// written, when known.
    Exceeded {
        quota: Quota,
        used_bytes: Option<u64>,
        requested_bytes: Option<u64>,
    },
    DestinationExists,
}

impl StorageQuotaError {
    pub fn exceeded(quota: Quota, used_bytes: Option<u64>, requested_bytes: Option<u64>) -> Self {
        Self::Exceeded {
            quota,
            used_bytes,
            requested_bytes,
        }
    }

    /// The same error, naming what the write adds when it did not yet.
    pub fn requesting(self, bytes: u64) -> Self {
        match self {
            Self::Exceeded {
                quota,
                used_bytes,
                requested_bytes: None,
            } => Self::exceeded(quota, used_bytes, Some(bytes)),
            other => other,
        }
    }

    /// A limit is `E_QUOTA` `storageQuotaExceeded`, naming it in `data`; an
    /// existing destination is `E_ALREADY_EXISTS`.
    pub fn to_error(self) -> lingxia_error::Error {
        match self {
            Self::Exceeded {
                quota,
                used_bytes,
                requested_bytes,
            } => {
                let mut data = serde_json::json!({
                    "quota": quota.name(),
                    "limitBytes": quota.limit_bytes(),
                });
                if let Some(used) = used_bytes {
                    data["usedBytes"] = used.into();
                }
                if let Some(requested) = requested_bytes {
                    data["requestedBytes"] = requested.into();
                }
                lingxia_error::Error::new(
                    lingxia_error::code::QUOTA,
                    format!("the {} storage limit is reached", quota.name()),
                )
                .with_reason("storageQuotaExceeded")
                .with_data(data)
            }
            Self::DestinationExists => lingxia_error::Error::new(
                lingxia_error::code::ALREADY_EXISTS,
                "the destination already exists",
            ),
        }
    }
}

/// The device cannot take a write even once LingXia gave up its caches.
/// `bytes_to_free` is what the user must still free, when known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageShort {
    pub bytes_to_free: Option<u64>,
}

impl std::fmt::Display for StorageShort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.bytes_to_free {
            Some(bytes) => write!(
                f,
                "the device storage is full; {bytes} more bytes must be freed"
            ),
            None => f.write_str("the device storage is full"),
        }
    }
}

impl std::error::Error for StorageShort {}

impl From<StorageShort> for lingxia_error::Error {
    /// `E_IO` `storageFull`: distinct from a LingXia limit because the user frees
    /// the device, not the app.
    fn from(short: StorageShort) -> Self {
        let error =
            lingxia_error::Error::io("the device storage is full").with_reason("storageFull");
        match short.bytes_to_free {
            Some(bytes) => error.with_data(serde_json::json!({ "bytesToFree": bytes })),
            None => error,
        }
    }
}

impl StorageShort {
    pub fn unknown() -> Self {
        Self {
            bytes_to_free: None,
        }
    }

    fn by(bytes: u64) -> Self {
        Self {
            bytes_to_free: Some(bytes),
        }
    }

    /// The shortfall a write that ran out of space carries, if making room found it.
    pub fn of(error: &std::io::Error) -> Option<Self> {
        error
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<Self>())
            .copied()
    }

    /// An `io::Error` carrying this shortfall, of kind `StorageFull` whatever the
    /// failure it replaces looked like, so it still reads as a full device.
    pub fn into_io(self) -> std::io::Error {
        std::io::Error::new(std::io::ErrorKind::StorageFull, self)
    }
}

/// A write refused for lack of space: a full device, or an OS quota on the app.
pub use lingxia_transfer::is_storage_full;

pub use lingxia_platform::{DiskSpace, disk_space, same_volume};

struct TempFileEntry {
    path: PathBuf,
    size: u64,
    modified: SystemTime,
}

struct CacheEntry {
    path: PathBuf,
    size: u64,
    last_access: SystemTime,
}

struct PressureCacheEntry {
    cache_root: PathBuf,
    path: PathBuf,
    size: u64,
    last_access: SystemTime,
}

pub fn dir_size(path: &Path) -> u64 {
    let mut total = 0u64;
    let mut pending_dirs = vec![path.to_path_buf()];

    while let Some(dir) = pending_dirs.pop() {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(metadata) = path.symlink_metadata() else {
                continue;
            };
            if metadata.is_dir() {
                pending_dirs.push(path);
            } else if metadata.is_file() {
                total = total.saturating_add(metadata.len());
            }
        }
    }

    total
}

pub fn existing_file_size(path: &Path) -> u64 {
    fs::symlink_metadata(path)
        .ok()
        .filter(|metadata| metadata.is_file())
        .map(|metadata| metadata.len())
        .unwrap_or(0)
}

pub fn path_size(path: &Path) -> u64 {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return 0;
    };
    if metadata.is_dir() {
        dir_size(path)
    } else if metadata.is_file() {
        metadata.len()
    } else {
        0
    }
}

fn projected_size(current: u64, incoming: u64, replaced: u64) -> u64 {
    current.saturating_sub(replaced).saturating_add(incoming)
}

fn projected_size_with_removed(current: u64, incoming: u64, replaced: u64, removed: u64) -> u64 {
    current
        .saturating_sub(replaced)
        .saturating_sub(removed)
        .saturating_add(incoming)
}

fn is_named(path: &Path, name: &str) -> bool {
    path.file_name().is_some_and(|file_name| file_name == name)
}

/// The root `dir` shares with other apps, or `dir` itself when it has none: an
/// isolated test profile keeps userdata and usercache side by side in one dir.
fn storage_class_root<'a>(dir: &'a Path, root_name: &str) -> &'a Path {
    match dir.parent() {
        Some(parent) if is_named(parent, root_name) => parent,
        _ => dir,
    }
}

/// Usercache dirs eviction may scan for `user_cache_dir`: every app's under the
/// shared root, else only its own. A dir not named as usercache yields nothing,
/// so eviction never walks a sibling data dir. The root `init_storage` registered
/// yields its app dirs, each its own cache root, so emptying one never removes it.
fn usercache_dirs(user_cache_dir: &Path) -> Vec<PathBuf> {
    if USERCACHE_ROOT
        .get()
        .is_some_and(|root| root == user_cache_dir)
    {
        return child_dirs(user_cache_dir);
    }
    let root = storage_class_root(user_cache_dir, USER_CACHE_ROOT);
    if root == user_cache_dir {
        return if is_named(user_cache_dir, USER_CACHE_ROOT) {
            vec![user_cache_dir.to_path_buf()]
        } else {
            Vec::new()
        };
    }
    if fs::read_dir(root).is_err() {
        return vec![user_cache_dir.to_path_buf()];
    }
    child_dirs(root)
}

fn child_dirs(root: &Path) -> Vec<PathBuf> {
    fs::read_dir(root)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                .map(|entry| entry.path())
                .collect()
        })
        .unwrap_or_default()
}

pub fn app_storage_usage_bytes(user_data_dir: &Path, user_cache_dir: &Path) -> u64 {
    dir_size(storage_class_root(user_data_dir, USER_DATA_ROOT)).saturating_add(dir_size(
        storage_class_root(user_cache_dir, USER_CACHE_ROOT),
    ))
}

fn app_storage_projected_size(
    user_data_dir: &Path,
    user_cache_dir: &Path,
    destination: &Path,
    incoming_bytes: u64,
) -> u64 {
    projected_size(
        app_storage_usage_bytes(user_data_dir, user_cache_dir),
        incoming_bytes,
        existing_file_size(destination),
    )
}

pub fn ensure_userdata_quota(
    user_data_dir: &Path,
    destination: &Path,
    incoming_bytes: u64,
) -> Result<(), StorageQuotaError> {
    ensure_userdata_quota_with_removed(user_data_dir, destination, incoming_bytes, None)
}

pub fn ensure_userdata_quota_with_removed(
    user_data_dir: &Path,
    destination: &Path,
    incoming_bytes: u64,
    removed_source: Option<&Path>,
) -> Result<(), StorageQuotaError> {
    let max = USERDATA_MAX_BYTES;
    let removed = removed_source
        .filter(|source| source.starts_with(user_data_dir) && *source != destination)
        .map(path_size)
        .unwrap_or(0);
    let used_bytes = dir_size(user_data_dir);
    if projected_size_with_removed(
        used_bytes,
        incoming_bytes,
        existing_file_size(destination),
        removed,
    ) > max
    {
        return Err(StorageQuotaError::exceeded(
            Quota::UserData,
            Some(used_bytes),
            Some(incoming_bytes),
        ));
    }
    Ok(())
}

pub fn ensure_usercache_quota(
    user_cache_dir: &Path,
    destination: &Path,
    incoming_bytes: u64,
    removed_source: Option<&Path>,
) -> Result<(), StorageQuotaError> {
    ensure_usercache_quota_preserving(
        user_cache_dir,
        destination,
        incoming_bytes,
        removed_source,
        &[],
    )
}

pub fn ensure_usercache_quota_preserving(
    user_cache_dir: &Path,
    destination: &Path,
    incoming_bytes: u64,
    removed_source: Option<&Path>,
    preserve: &[&Path],
) -> Result<(), StorageQuotaError> {
    let max = usercache_max_bytes();

    if incoming_bytes > max {
        return Err(StorageQuotaError::exceeded(
            Quota::UserCache,
            Some(dir_size(user_cache_dir)),
            Some(incoming_bytes),
        ));
    }

    let replaced = existing_file_size(destination);
    let removed = removed_source
        .filter(|source| source.starts_with(user_cache_dir) && *source != destination)
        .map(path_size)
        .unwrap_or(0);
    let net_incoming = incoming_bytes.saturating_sub(replaced.saturating_add(removed));
    let mut preserve_for_cleanup = Vec::with_capacity(preserve.len() + 2);
    preserve_for_cleanup.push(destination);
    preserve_for_cleanup.extend_from_slice(preserve);
    if let Some(source) = removed_source {
        preserve_for_cleanup.push(source);
    }
    cleanup_cache_dir_for_write(user_cache_dir, max, net_incoming, &preserve_for_cleanup);

    let used_bytes = dir_size(user_cache_dir);
    if projected_size_with_removed(used_bytes, incoming_bytes, replaced, removed) > max {
        return Err(StorageQuotaError::exceeded(
            Quota::UserCache,
            Some(used_bytes),
            Some(incoming_bytes),
        ));
    }
    Ok(())
}

pub fn ensure_app_storage_quota(
    user_data_dir: &Path,
    user_cache_dir: &Path,
    destination: &Path,
    incoming_bytes: u64,
) -> Result<(), StorageQuotaError> {
    ensure_app_storage_quota_preserving(
        user_data_dir,
        user_cache_dir,
        destination,
        incoming_bytes,
        None,
    )
}

pub fn ensure_app_storage_quota_preserving(
    user_data_dir: &Path,
    user_cache_dir: &Path,
    destination: &Path,
    incoming_bytes: u64,
    keep_cache_path: Option<&Path>,
) -> Result<(), StorageQuotaError> {
    match keep_cache_path {
        Some(path) => ensure_app_storage_quota_preserving_many(
            user_data_dir,
            user_cache_dir,
            destination,
            incoming_bytes,
            &[path],
        ),
        None => ensure_app_storage_quota_preserving_many(
            user_data_dir,
            user_cache_dir,
            destination,
            incoming_bytes,
            &[],
        ),
    }
}

pub fn ensure_app_storage_quota_preserving_many(
    user_data_dir: &Path,
    user_cache_dir: &Path,
    destination: &Path,
    incoming_bytes: u64,
    preserve_cache_paths: &[&Path],
) -> Result<(), StorageQuotaError> {
    let max = APP_STORAGE_MAX_BYTES;

    if app_storage_projected_size(user_data_dir, user_cache_dir, destination, incoming_bytes) <= max
    {
        return Ok(());
    }

    cleanup_all_cache_dirs_preserving_many(
        user_cache_dir,
        usercache_max_bytes(),
        preserve_cache_paths,
    );
    if app_storage_projected_size(user_data_dir, user_cache_dir, destination, incoming_bytes) <= max
    {
        return Ok(());
    }

    if cleanup_cache_for_storage_pressure_preserving_many(
        user_cache_dir,
        storage_class_root(user_data_dir, USER_DATA_ROOT),
        storage_class_root(user_cache_dir, USER_CACHE_ROOT),
        destination,
        incoming_bytes,
        max,
        preserve_cache_paths,
    ) {
        Ok(())
    } else {
        Err(StorageQuotaError::exceeded(
            Quota::Host,
            None,
            Some(incoming_bytes),
        ))
    }
}

/// What [`copy_into_temp`] copies: bytes, a file on disk, or an open descriptor, which may be a
/// pipe whose length is known only once it is read.
#[derive(Clone, Copy, Debug)]
pub enum TempFileSource<'a> {
    Bytes(&'a [u8]),
    Path(&'a Path),
    Open(&'a fs::File),
}

#[derive(Debug)]
pub enum TempCopyError {
    Quota(StorageQuotaError),
    NotAFile,
    Io(std::io::Error),
}

/// Copies `source` to `dest` under `temp_root`'s temp quota; answers the bytes copied. The copy
/// is staged beside `dest` and renamed into place: a partial copy is never left behind.
pub fn copy_into_temp(
    temp_root: &Path,
    dest: &Path,
    source: TempFileSource<'_>,
) -> Result<u64, TempCopyError> {
    use std::io::Read;
    // `None`: a stream.
    let size = match source {
        TempFileSource::Bytes(bytes) => Some(bytes.len() as u64),
        TempFileSource::Path(path) => {
            let metadata = fs::metadata(path).map_err(TempCopyError::Io)?;
            if !metadata.is_file() {
                return Err(TempCopyError::NotAFile);
            }
            Some(metadata.len())
        }
        TempFileSource::Open(file) => {
            let metadata = file.metadata().map_err(TempCopyError::Io)?;
            if metadata.is_dir() {
                return Err(TempCopyError::NotAFile);
            }
            metadata.is_file().then_some(metadata.len())
        }
    };
    if let Some(size) = size {
        ensure_temp_quota(temp_root, dest, size).map_err(TempCopyError::Quota)?;
    }
    let mut staging = std::ffi::OsString::from(".");
    staging.push(dest.file_name().ok_or(TempCopyError::NotAFile)?);
    staging.push(".part");
    let staging = dest.with_file_name(staging);
    let fail = |error: TempCopyError| {
        let _ = fs::remove_file(&staging);
        error
    };
    // A stream is read at most one byte past the quota: an endless one cannot fill the disk.
    let limit = TEMP_MAX_BYTES.saturating_add(1);
    let copied = match source {
        TempFileSource::Bytes(bytes) => fs::write(&staging, bytes).map(|()| bytes.len() as u64),
        // Bytes, not `fs::copy`: a copy keeps a read-only source's mode, and the reopen below fails.
        TempFileSource::Path(source) => fs::File::open(source)
            .and_then(|mut source| std::io::copy(&mut source, &mut fs::File::create(&staging)?)),
        TempFileSource::Open(mut source) => fs::File::create(&staging)
            .and_then(|mut out| std::io::copy(&mut (&mut source).take(limit), &mut out)),
    }
    // A copy keeps its source's time; a fresh one must not look oldest to the temp quota, or
    // the next file of the same paste evicts it.
    .and_then(|copied| {
        fs::File::options()
            .write(true)
            .open(&staging)?
            .set_modified(SystemTime::now())?;
        Ok(copied)
    })
    .map_err(|error| fail(TempCopyError::Io(error)))?;
    let size = match size {
        Some(size) => size,
        // The staged copy counts as already there, and is the one file the quota keeps.
        None => {
            // Files of the same paste or drop arrive one by one: the quota does not evict the
            // ones just copied, so the page never holds a grant to a file already gone.
            let sparing = SystemTime::now().checked_sub(TRANSFER_SPARED);
            temp_quota(temp_root, &staging, copied, None, sparing, TEMP_MAX_BYTES)
                .map_err(|error| fail(TempCopyError::Quota(error)))?;
            copied
        }
    };
    fs::rename(&staging, dest).map_err(|error| fail(TempCopyError::Io(error)))?;
    Ok(size)
}

/// How long a pasted or dropped file stays out of the temp quota's eviction.
const TRANSFER_SPARED: std::time::Duration = std::time::Duration::from_secs(60);

/// Where downloads bound for temp stage under `temp_root`.
pub fn temp_download_staging_dir(temp_root: &Path) -> PathBuf {
    temp_root.join(DOWNLOAD_STAGING_DIR).join(TEMP_STAGING_DIR)
}

/// Bytes downloads bound for temp hold in staging, active or paused.
pub fn temp_staging_bytes(temp_root: &Path) -> u64 {
    dir_size(&temp_download_staging_dir(temp_root))
}

/// Where downloads bound for userdata stage under `temp_root`.
pub fn userdata_download_staging_dir(temp_root: &Path) -> PathBuf {
    temp_root
        .join(DOWNLOAD_STAGING_DIR)
        .join(USERDATA_STAGING_DIR)
}

/// Bytes downloads bound for userdata hold in staging, active or paused: room in
/// userdata they will take when they finish.
pub fn userdata_staging_bytes(temp_root: &Path) -> u64 {
    dir_size(&userdata_download_staging_dir(temp_root))
}

/// Fit `incoming_bytes` at `keep` under the temp limit, evicting the oldest temp
/// files. Staging of downloads bound for temp counts toward the limit but is never
/// evicted; staging bound elsewhere does not count.
pub fn ensure_temp_quota(
    temp_root: &Path,
    keep: &Path,
    incoming_bytes: u64,
) -> Result<(), StorageQuotaError> {
    temp_quota(temp_root, keep, incoming_bytes, None, None, TEMP_MAX_BYTES)
}

/// `ensure_temp_quota` for a file moving out of download staging, which stops
/// counting as staging once it lands at `keep`.
pub fn ensure_temp_quota_from_staging(
    temp_root: &Path,
    keep: &Path,
    staged: &Path,
) -> Result<(), StorageQuotaError> {
    temp_quota(
        temp_root,
        keep,
        path_size(staged),
        Some(staged),
        None,
        TEMP_MAX_BYTES,
    )
}

/// What a session holds toward the temp limit: its files plus temp-bound staging.
pub fn temp_used_bytes(temp_root: &Path) -> u64 {
    let mut files = Vec::new();
    collect_temp_files(temp_root, &mut files);
    files
        .iter()
        .map(|entry| entry.size)
        .sum::<u64>()
        .saturating_add(temp_staging_bytes(temp_root))
}

/// Fit `incoming_bytes` at `keep` under `max_bytes`. `staged` stops counting as
/// staging once it lands at `keep`; files modified after `sparing` are never evicted.
fn temp_quota(
    temp_root: &Path,
    keep: &Path,
    incoming_bytes: u64,
    staged: Option<&Path>,
    sparing: Option<SystemTime>,
    max_bytes: u64,
) -> Result<(), StorageQuotaError> {
    let spared = |entry: &TempFileEntry| sparing.is_some_and(|since| entry.modified > since);
    let staging_root = temp_download_staging_dir(temp_root);
    let staging = dir_size(&staging_root).saturating_sub(
        staged
            .filter(|path| path.starts_with(&staging_root))
            .map_or(0, path_size),
    );
    let mut files = Vec::new();
    collect_temp_files(temp_root, &mut files);
    let mut total = files
        .iter()
        .map(|entry| entry.size)
        .sum::<u64>()
        .saturating_add(staging);
    let replaced = existing_file_size(keep);
    let mut projected = projected_size(total, incoming_bytes, replaced);
    if projected <= max_bytes {
        return Ok(());
    }
    // Evict nothing when even evicting everything evictable would not fit.
    let evictable = files
        .iter()
        .filter(|entry| entry.path != keep && !spared(entry))
        .map(|entry| entry.size)
        .sum::<u64>();
    if projected_size(total.saturating_sub(evictable), incoming_bytes, replaced) > max_bytes {
        let _ = fs::remove_file(keep);
        return Err(StorageQuotaError::exceeded(
            Quota::Temp,
            Some(total),
            Some(incoming_bytes),
        ));
    }

    files.sort_by_key(|entry| entry.modified);
    let low_water = max_bytes.saturating_mul(8) / 10;
    let desired_projected =
        if incoming_bytes.saturating_sub(replaced) > max_bytes.saturating_sub(low_water) {
            max_bytes
        } else {
            low_water
        };
    for entry in files {
        if projected <= desired_projected {
            break;
        }
        if entry.path == keep || spared(&entry) {
            continue;
        }
        if fs::remove_file(&entry.path).is_ok() {
            total = total.saturating_sub(entry.size);
            projected = projected_size(total, incoming_bytes, replaced);
        }
    }

    if projected > max_bytes {
        let _ = fs::remove_file(keep);
        Err(StorageQuotaError::exceeded(
            Quota::Temp,
            Some(total),
            Some(incoming_bytes),
        ))
    } else {
        Ok(())
    }
}

pub fn cleanup_cache_dir(cache_dir: &Path, max_bytes: u64) {
    cleanup_cache_dir_preserving(cache_dir, max_bytes, None)
}

pub fn cleanup_usercache_preserving(user_cache_dir: &Path, preserve: Option<&Path>) {
    cleanup_cache_dir_preserving(user_cache_dir, usercache_max_bytes(), preserve)
}

pub fn cleanup_cache_dir_preserving(cache_dir: &Path, max_bytes: u64, preserve: Option<&Path>) {
    if max_bytes == 0 {
        return;
    }
    match preserve {
        Some(preserve) => {
            let _ = enforce_cache_limits_preserving(cache_dir, max_bytes, 0, &[preserve]);
        }
        None => {
            let _ = enforce_cache_limits_preserving(cache_dir, max_bytes, 0, &[]);
        }
    }
}

/// Run cleanup before a write. `incoming_bytes` is the operation's net cache
/// growth after accounting for overwritten destination or removed source bytes.
/// Trigger and target use `current + incoming` so a write that would push usage
/// over the high water mark fires cleanup even if current usage alone is still
/// below it.
pub fn cleanup_cache_dir_for_write(
    cache_dir: &Path,
    max_bytes: u64,
    incoming_bytes: u64,
    preserve: &[&Path],
) {
    if max_bytes == 0 {
        return;
    }
    let _ = enforce_cache_limits_preserving(cache_dir, max_bytes, incoming_bytes, preserve);
}

pub fn cleanup_all_cache_dirs(cache_dir: &Path, max_bytes: u64) {
    cleanup_all_cache_dirs_preserving(cache_dir, max_bytes, None)
}

pub fn cleanup_all_cache_dirs_preserving(
    cache_dir: &Path,
    max_bytes: u64,
    preserve: Option<&Path>,
) {
    match preserve {
        Some(preserve) => cleanup_all_cache_dirs_preserving_many(cache_dir, max_bytes, &[preserve]),
        None => cleanup_all_cache_dirs_preserving_many(cache_dir, max_bytes, &[]),
    }
}

fn cleanup_all_cache_dirs_preserving_many(cache_dir: &Path, max_bytes: u64, preserve: &[&Path]) {
    for path in usercache_dirs(cache_dir) {
        let preserve_for_dir: Vec<&Path> = preserve
            .iter()
            .copied()
            .filter(|path_to_keep| path_to_keep.starts_with(&path))
            .collect();
        cleanup_cache_dir_for_write(&path, max_bytes, 0, &preserve_for_dir);
    }
}

/// Free space kept clear of LingXia's caches: 5 % of the volume, between the
/// reserve bounds.
fn reserve_bytes(space: DiskSpace) -> u64 {
    (space.total / 20).clamp(RESERVE_MIN_BYTES, RESERVE_MAX_BYTES)
}

/// What making room on a volume does, decided before anything is deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RoomPlan {
    /// The bytes already fit.
    Fits,
    /// Give up this many bytes of the HTTP store, then this many of usercache.
    Evict { store: u64, cache: u64 },
    /// Every cache on the volume together cannot make the room: delete nothing.
    /// `short` is what the user must free beyond them.
    CannotFit { short: u64 },
}

/// Room for `needed` bytes on a volume with `free` bytes and `store` and `cache`
/// bytes of HTTP store and usercache there to give up, the store first.
fn plan_room(free: u64, needed: u64, store: u64, cache: u64) -> RoomPlan {
    if free >= needed {
        return RoomPlan::Fits;
    }
    let short = needed - free;
    let reclaimable = store.saturating_add(cache);
    if reclaimable < short {
        return RoomPlan::CannotFit {
            short: short - reclaimable,
        };
    }
    let from_store = short.min(store);
    RoomPlan::Evict {
        store: from_store,
        cache: short - from_store,
    }
}

/// Frees what LingXia keeps but nothing uses (ended sessions' temp, orphaned
/// installs and archives); returns the bytes freed. Set by `init_storage`.
static GARBAGE_SWEEP: std::sync::OnceLock<fn() -> u64> = std::sync::OnceLock::new();
/// The root of every lxapp's usercache: what making room evicts from.
static USERCACHE_ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
/// The usercache limit for the volume usercache lives on, fixed by `init_storage`.
static USERCACHE_LIMIT: std::sync::OnceLock<u64> = std::sync::OnceLock::new();

/// One lxapp's usercache limit: a tenth of the volume, between 256 MiB and 2 GiB,
/// fixed by `init_storage`; 2 GiB before it or where the volume cannot be measured.
/// The limits that refuse writes stay fixed; on a small device the disk itself
/// is the truthful bound for them.
pub fn usercache_max_bytes() -> u64 {
    USERCACHE_LIMIT
        .get()
        .copied()
        .unwrap_or(USERCACHE_MAX_BYTES)
}

fn usercache_limit_for(volume_total: u64) -> u64 {
    (volume_total / 10).clamp(USERCACHE_MIN_BYTES, USERCACHE_MAX_BYTES)
}

/// Set up storage for the process, once, before any lxapp writes: the usercache
/// root that making room evicts from and whose volume sizes the usercache limit,
/// and the garbage sweep that runs before any cache is given up.
pub fn init_storage(usercache_root: PathBuf, sweep: fn() -> u64) {
    match disk_space(&usercache_root) {
        Some(space) => {
            let _ = USERCACHE_LIMIT.set(usercache_limit_for(space.total));
        }
        None => log::warn!(
            "storage: cannot measure the volume of {}; usercache keeps the {} MiB limit",
            usercache_root.display(),
            USERCACHE_MAX_BYTES / MIB
        ),
    }
    let _ = USERCACHE_ROOT.set(usercache_root);
    let _ = GARBAGE_SWEEP.set(sweep);
}

/// How much room a write asks `make_room` for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Room {
    /// Before a write of known size: its bytes, then best effort back up to the
    /// volume's reserve above them, sparing recently used usercache, so the write
    /// never fills the volume to its last byte.
    BeforeWrite,
    /// For a write that already hit a full device, to retry it: its bytes plus the
    /// reserve when the caches can give that, else plus metadata headroom. A nearly
    /// full volume cannot write all the free space it reports (APFS holds several
    /// MiB back), so the bytes alone are not enough.
    AfterFull,
}

/// Headroom for filesystem metadata beside a write's own bytes.
const WRITE_HEADROOM_BYTES: u64 = 1 << 20;

/// Free space on `target`'s volume for a write of `bytes`: first garbage, then the
/// HTTP store, then usercache LRU across lxapps; caches count only on the volume
/// they live on, and `preserve` is never evicted. All or nothing: a write that
/// cannot fit deletes no cache. `Ok` when the volume cannot be measured, leaving
/// the write to find out.
pub fn make_room(
    target: &Path,
    bytes: u64,
    room: Room,
    preserve: &[&Path],
) -> Result<(), StorageShort> {
    let cache_root = USERCACHE_ROOT.get().map(PathBuf::as_path);
    match room {
        Room::BeforeWrite => {
            make_room_in(target, cache_root, bytes, preserve).map_err(StorageShort::by)?;
            if let Some(space) = disk_space(target) {
                let wanted = bytes.saturating_add(reserve_bytes(space));
                if space.free < wanted {
                    free_best_effort(
                        target,
                        cache_root,
                        wanted - space.free,
                        preserve,
                        Some(RECENT_CACHE_GRACE),
                    );
                }
            }
            Ok(())
        }
        Room::AfterFull => {
            let reserve = disk_space(target).map_or(0, reserve_bytes);
            if reserve > 0
                && make_room_in(target, cache_root, bytes.saturating_add(reserve), preserve).is_ok()
            {
                return Ok(());
            }
            make_room_in(
                target,
                cache_root,
                bytes.saturating_add(WRITE_HEADROOM_BYTES),
                preserve,
            )
            .map_err(StorageShort::by)
        }
    }
}

/// `make_room` for exactly `needed` free bytes; `Err` is what the user must free.
fn make_room_in(
    target: &Path,
    cache_root: Option<&Path>,
    needed: u64,
    preserve: &[&Path],
) -> Result<(), u64> {
    let Some(mut space) = disk_space(target) else {
        return Ok(());
    };
    if space.free >= needed {
        return Ok(());
    }
    let local_cache = cache_root.filter(|root| same_volume(target, root));
    if local_cache.is_some()
        && GARBAGE_SWEEP.get().is_some_and(|sweep| sweep() > 0)
        && let Some(after) = disk_space(target)
    {
        space = after;
    }
    let store = store_on_volume(target);
    let store_bytes = store
        .as_ref()
        .and_then(|store| store.size().ok())
        .unwrap_or(0);
    let cache_bytes = local_cache.map_or(0, |root| reclaimable_cache_bytes(root, preserve, None));
    match plan_room(space.free, needed, store_bytes, cache_bytes) {
        RoomPlan::Fits => Ok(()),
        RoomPlan::CannotFit { short } => Err(short),
        RoomPlan::Evict {
            store: from_store,
            cache: from_cache,
        } => {
            // What the store could not give comes from usercache instead.
            let left = trim_store(store.as_deref(), from_store);
            let from_cache = from_cache.saturating_add(left);
            if let Some(root) = local_cache
                && from_cache > 0
            {
                evict_cache(root, from_cache, preserve, None);
            }
            forget_cache_bytes();
            match disk_space(target) {
                Some(after) if after.free < needed => Err(needed - after.free),
                _ => Ok(()),
            }
        }
    }
}

/// Best effort, for a write of unknown size: free up to `wanted` bytes on
/// `target`'s volume the same way, or up to the volume's reserve when `None`.
/// Returns the bytes it freed there.
pub fn reclaim(target: &Path, wanted: Option<u64>, preserve: &[&Path]) -> u64 {
    let Some(before) = disk_space(target) else {
        return 0;
    };
    let wanted = wanted.unwrap_or_else(|| reserve_bytes(before));
    free_best_effort(
        target,
        USERCACHE_ROOT.get().map(PathBuf::as_path),
        wanted,
        preserve,
        None,
    );
    disk_space(target).map_or(0, |after| after.free.saturating_sub(before.free))
}

/// Garbage, then up to `short` bytes of HTTP store and usercache on `target`'s
/// volume; usercache used within `grace` survives.
fn free_best_effort(
    target: &Path,
    cache_root: Option<&Path>,
    short: u64,
    preserve: &[&Path],
    grace: Option<std::time::Duration>,
) {
    let local_cache = cache_root.filter(|root| same_volume(target, root));
    let swept = match local_cache {
        Some(_) => GARBAGE_SWEEP.get().map_or(0, |sweep| sweep()),
        None => 0,
    };
    let short = trim_store(
        store_on_volume(target).as_deref(),
        short.saturating_sub(swept),
    );
    if let Some(root) = local_cache
        && short > 0
    {
        let untouched_since = grace.and_then(|grace| SystemTime::now().checked_sub(grace));
        evict_cache(root, short, preserve, untouched_since);
    }
    forget_cache_bytes();
}

/// How long `keep_reserve` stays quiet after a pass that could not reach the
/// reserve, so a nearly full device is not rescanned again and again.
const RESERVE_BACKOFF: std::time::Duration = std::time::Duration::from_secs(10 * 60);
static RESERVE_SHORT_SINCE: std::sync::Mutex<Option<std::time::Instant>> =
    std::sync::Mutex::new(None);
static RESERVE_PASS_RUNNING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// What `keep_reserve` found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reserve {
    /// The reserve is free, or the volume cannot be measured.
    Met,
    /// No pass ran: `init_storage` has not, another pass is running, or one fell
    /// short within the backoff.
    Skipped,
    /// A pass ran and the volume is still short of the reserve: only what lies
    /// outside LingXia's accounting (the WebView's own cache) is left to give up.
    StillShort,
}

/// Keep the reserve free on the usercache volume, best effort, outside any write:
/// at startup, after `init_storage`. Garbage goes first, then what is needed of the
/// HTTP store and usercache not used in the last few minutes; userdata never. One
/// pass at a time; after a pass that falls short it waits `RESERVE_BACKOFF`.
pub fn keep_reserve() -> Reserve {
    use std::sync::atomic::Ordering;
    let Some(root) = USERCACHE_ROOT.get() else {
        return Reserve::Skipped;
    };
    let Some(space) = disk_space(root) else {
        return Reserve::Met;
    };
    let reserve = reserve_bytes(space);
    if space.free >= reserve {
        return Reserve::Met;
    }
    if RESERVE_SHORT_SINCE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some_and(|at| at.elapsed() < RESERVE_BACKOFF)
    {
        return Reserve::Skipped;
    }
    if RESERVE_PASS_RUNNING.swap(true, Ordering::AcqRel) {
        return Reserve::Skipped;
    }
    free_best_effort(
        root,
        Some(root),
        reserve - space.free,
        &[],
        Some(RECENT_CACHE_GRACE),
    );
    let short = disk_space(root).is_some_and(|space| space.free < reserve);
    *RESERVE_SHORT_SINCE
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = short.then(std::time::Instant::now);
    RESERVE_PASS_RUNNING.store(false, Ordering::Release);
    if short {
        Reserve::StillShort
    } else {
        Reserve::Met
    }
}

/// The HTTP store, when it shares `path`'s volume: only then does trimming it free
/// room there.
fn store_on_volume(path: &Path) -> Option<std::sync::Arc<lingxia_transfer::store::Store>> {
    lingxia_transfer::store::shared().filter(|store| same_volume(store.dir(), path))
}

/// Trim the store by up to `short` bytes; returns what is still short.
fn trim_store(store: Option<&lingxia_transfer::store::Store>, short: u64) -> u64 {
    let Some(store) = store else {
        return short;
    };
    let Ok(size) = store.size() else {
        return short;
    };
    if size == 0 {
        return short;
    }
    let freed = store.trim(size.saturating_sub(short)).unwrap_or(0);
    short.saturating_sub(freed)
}

/// Bytes userdata can still take before its limit.
pub fn userdata_room(user_data_dir: &Path) -> u64 {
    USERDATA_MAX_BYTES.saturating_sub(dir_size(user_data_dir))
}

/// Bytes the host can still keep before the app-wide limit; usercache counts as
/// room, since that limit evicts it.
pub fn app_storage_room(user_data_dir: &Path) -> u64 {
    APP_STORAGE_MAX_BYTES
        .saturating_sub(dir_size(storage_class_root(user_data_dir, USER_DATA_ROOT)))
}

/// Bytes a write can take on `path`'s volume once LingXia gives up its caches there:
/// the HTTP store and usercache count only when they share that volume. The
/// usercache figure is reused for a short while, since every download asks for it.
/// `None` where the volume cannot be measured.
pub fn disk_room(path: &Path) -> Option<u64> {
    let space = disk_space(path)?;
    let store = store_on_volume(path)
        .and_then(|store| store.size().ok())
        .unwrap_or(0);
    let cache = USERCACHE_ROOT
        .get()
        .filter(|root| same_volume(path, root))
        .map_or(0, |root| cache_bytes_recently_measured(root));
    Some(space.writable.saturating_add(store).saturating_add(cache))
}

const CACHE_BYTES_TTL: std::time::Duration = std::time::Duration::from_secs(30);
type MeasuredCacheBytes = Option<(PathBuf, std::time::Instant, u64)>;
static CACHE_BYTES: std::sync::Mutex<MeasuredCacheBytes> = std::sync::Mutex::new(None);

fn cache_bytes_recently_measured(user_cache_dir: &Path) -> u64 {
    let mut measured = CACHE_BYTES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((dir, at, bytes)) = measured.as_ref()
        && dir == user_cache_dir
        && at.elapsed() < CACHE_BYTES_TTL
    {
        return *bytes;
    }
    let bytes = reclaimable_cache_bytes(user_cache_dir, &[], None);
    *measured = Some((
        user_cache_dir.to_path_buf(),
        std::time::Instant::now(),
        bytes,
    ));
    bytes
}

fn forget_cache_bytes() {
    *CACHE_BYTES.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn reclaimable_cache_bytes(
    user_cache_dir: &Path,
    preserve: &[&Path],
    untouched_since: Option<SystemTime>,
) -> u64 {
    let mut entries = Vec::new();
    collect_all_cache_entries(&usercache_dirs(user_cache_dir), &mut entries);
    let preserve = canonicalize_preserve_paths(preserve);
    entries
        .iter()
        .filter(|entry| untouched_since.is_none_or(|since| entry.last_access <= since))
        .filter(|entry| !matches_preserve(&entry.path, &preserve))
        .map(|entry| entry.size)
        .sum()
}

/// Evict LRU files from the usercache dirs `user_cache_dir` shares a root with
/// until `target_bytes` are freed, sparing entries used after `untouched_since`.
fn evict_cache(
    user_cache_dir: &Path,
    target_bytes: u64,
    preserve: &[&Path],
    untouched_since: Option<SystemTime>,
) -> u64 {
    if target_bytes == 0 {
        return 0;
    }
    let mut entries = Vec::new();
    collect_all_cache_entries(&usercache_dirs(user_cache_dir), &mut entries);
    entries.sort_by_key(|entry| entry.last_access);
    let preserve = canonicalize_preserve_paths(preserve);
    let mut freed = 0u64;
    for entry in entries {
        if freed >= target_bytes {
            break;
        }
        if untouched_since.is_some_and(|since| entry.last_access > since)
            || matches_preserve(&entry.path, &preserve)
        {
            continue;
        }
        let cache_root = entry
            .cache_root
            .canonicalize()
            .unwrap_or_else(|_| entry.cache_root.clone());
        if try_remove_cache_entry(&entry.cache_root, &cache_root, &entry.path) {
            freed = freed.saturating_add(entry.size);
        }
    }
    freed
}

fn canonicalize_preserve_paths(paths: &[&Path]) -> Vec<PathBuf> {
    paths
        .iter()
        .filter_map(|path| path.canonicalize().ok())
        .collect()
}

fn matches_preserve(path: &Path, preserve: &[PathBuf]) -> bool {
    if preserve.is_empty() {
        return false;
    }
    let Ok(canon) = path.canonicalize() else {
        return false;
    };
    preserve.iter().any(|p| p == &canon)
}

fn cleanup_cache_for_storage_pressure_preserving_many(
    cache_dir: &Path,
    user_data_root: &Path,
    user_cache_root: &Path,
    destination: &Path,
    incoming_bytes: u64,
    max_bytes: u64,
    preserve: &[&Path],
) -> bool {
    let mut files = Vec::new();
    collect_all_cache_entries(&usercache_dirs(cache_dir), &mut files);
    files.sort_by_key(|entry| entry.last_access);
    let preserve = canonicalize_preserve_paths(preserve);

    for entry in files {
        if app_storage_fits(
            user_data_root,
            user_cache_root,
            destination,
            incoming_bytes,
            max_bytes,
        ) {
            return true;
        }
        if matches_preserve(&entry.path, &preserve) {
            continue;
        }
        let cache_root = entry
            .cache_root
            .canonicalize()
            .unwrap_or_else(|_| entry.cache_root.clone());
        let _ = try_remove_cache_entry(&entry.cache_root, &cache_root, &entry.path);
    }

    app_storage_fits(
        user_data_root,
        user_cache_root,
        destination,
        incoming_bytes,
        max_bytes,
    )
}

fn enforce_cache_limits_preserving(
    cache_dir: &Path,
    max_bytes: u64,
    incoming_bytes: u64,
    preserve: &[&Path],
) -> (u32, u64) {
    if max_bytes == 0 {
        return (0, 0);
    }
    let cache_root = cache_dir
        .canonicalize()
        .unwrap_or_else(|_| cache_dir.to_path_buf());
    let mut total_bytes = 0u64;
    let mut entries = collect_cache_entries(cache_dir, &mut total_bytes);

    // High-water trigger / low-water target — both computed against projected
    // size (current + net incoming), not just current. This way a write that
    // would push usage over the high water mark fires cleanup even if current
    // usage alone is still below it.
    //
    // Trigger: projected (current + net incoming) >= 80% of `max_bytes`.
    // Below that, do nothing — keep assets intact even if their atime has
    // gone stale (e.g. a WebView served the file from its own resource cache
    // for days without re-hitting the scheme handler).
    //
    // Target: evict LRU until current <= (50% of `max_bytes` - net incoming)
    // so that after the pending write the cache settles around 50%. Going
    // deeper than just-under-cap prevents thrash: the next round of writes
    // can fill back to 80% before another cleanup fires.
    let high_water = max_bytes.saturating_mul(8) / 10;
    if total_bytes.saturating_add(incoming_bytes) < high_water {
        return (0, 0);
    }
    let low_water = max_bytes / 2;
    let target_total = low_water.saturating_sub(incoming_bytes);

    let preserve = canonicalize_preserve_paths(preserve);
    let mut files_removed = 0u32;
    let mut bytes_freed = 0u64;

    {
        entries.sort_by_key(|entry| entry.last_access);
        for entry in entries {
            if total_bytes <= target_total {
                break;
            }
            if matches_preserve(&entry.path, &preserve) {
                continue;
            }
            if try_remove_cache_entry(cache_dir, &cache_root, &entry.path) {
                total_bytes = total_bytes.saturating_sub(entry.size);
                files_removed += 1;
                bytes_freed = bytes_freed.saturating_add(entry.size);
            }
        }
    }

    (files_removed, bytes_freed)
}

fn collect_temp_files(root: &Path, out: &mut Vec<TempFileEntry>) {
    let mut pending_dirs = vec![root.to_path_buf()];

    while let Some(dir) = pending_dirs.pop() {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(metadata) = path.symlink_metadata() else {
                continue;
            };
            if metadata.is_dir() {
                if path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name == DOWNLOAD_STAGING_DIR)
                {
                    continue;
                }
                pending_dirs.push(path);
            } else if metadata.is_file() {
                out.push(TempFileEntry {
                    path,
                    size: metadata.len(),
                    modified: metadata.modified().unwrap_or(UNIX_EPOCH),
                });
            }
        }
    }
}

fn collect_all_cache_entries(cache_dirs: &[PathBuf], out: &mut Vec<PressureCacheEntry>) {
    for cache_dir in cache_dirs {
        let mut total_bytes = 0;
        for entry in collect_cache_entries(cache_dir, &mut total_bytes) {
            out.push(PressureCacheEntry {
                cache_root: cache_dir.clone(),
                path: entry.path,
                size: entry.size,
                last_access: entry.last_access,
            });
        }
    }
}

fn collect_cache_entries(cache_dir: &Path, total_bytes: &mut u64) -> Vec<CacheEntry> {
    let mut out = Vec::new();
    let mut pending_dirs = vec![cache_dir.to_path_buf()];

    while let Some(dir) = pending_dirs.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                pending_dirs.push(path);
                continue;
            }
            if !file_type.is_file() {
                continue;
            }

            let Some(filename) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let protected_name = should_skip_cleanup(filename);
            let Ok(metadata) = path.metadata() else {
                continue;
            };
            let size = metadata.len();
            *total_bytes = total_bytes.saturating_add(size);

            if protected_name || filename.ends_with(".ok") || has_active_lock_for(&path) {
                continue;
            }

            let last_access = metadata
                .accessed()
                .or_else(|_| metadata.modified())
                .unwrap_or(UNIX_EPOCH);
            out.push(CacheEntry {
                path,
                size,
                last_access,
            });
        }
    }

    out
}

fn app_storage_fits(
    user_data_root: &Path,
    user_cache_root: &Path,
    destination: &Path,
    incoming_bytes: u64,
    max_bytes: u64,
) -> bool {
    projected_size(
        dir_size(user_data_root).saturating_add(dir_size(user_cache_root)),
        incoming_bytes,
        existing_file_size(destination),
    ) <= max_bytes
}

fn try_remove_cache_entry(cache_dir: &Path, cache_root: &Path, data_path: &Path) -> bool {
    if !is_path_within_root(cache_root, data_path) {
        return false;
    }
    if fs::remove_file(data_path).is_err() {
        return false;
    }
    remove_ok_marker_for(data_path);
    remove_empty_parent_dirs(cache_dir, data_path);
    true
}

fn remove_ok_marker_for(data_path: &Path) {
    let Some(parent) = data_path.parent() else {
        return;
    };
    if let Some(stem) = data_path.file_stem().and_then(|s| s.to_str()) {
        let _ = fs::remove_file(parent.join(format!("{}.ok", stem)));
    }
}

fn is_path_within_root(cache_root: &Path, data_path: &Path) -> bool {
    data_path
        .canonicalize()
        .map(|p| p.starts_with(cache_root))
        .unwrap_or(false)
}

fn has_active_lock_for(data_path: &Path) -> bool {
    let Some(stem) = data_path.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    let dir = data_path.parent().unwrap_or_else(|| Path::new("."));
    dir.join(format!("{}.lock", stem)).exists()
}

fn remove_empty_parent_dirs(cache_root: &Path, data_path: &Path) {
    let mut current = data_path.parent();
    while let Some(dir) = current {
        if dir == cache_root {
            break;
        }
        if !dir.starts_with(cache_root) {
            break;
        }
        if fs::remove_dir(dir).is_ok() {
            current = dir.parent();
        } else {
            break;
        }
    }
}

fn should_skip_cleanup(filename: &str) -> bool {
    filename.ends_with(".lock") || filename.ends_with(".part")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_walkers_handle_nested_directories_without_recursion() {
        let root = tempfile::tempdir().unwrap();
        let mut nested = root.path().to_path_buf();
        for _ in 0..32 {
            nested.push("d");
            fs::create_dir(&nested).unwrap();
        }
        let payload = nested.join("payload.bin");
        fs::write(&payload, b"payload").unwrap();

        let staging = root.path().join(DOWNLOAD_STAGING_DIR);
        fs::create_dir(&staging).unwrap();
        fs::write(staging.join("partial.bin"), b"partial").unwrap();

        assert_eq!(dir_size(root.path()), 14);

        let mut files = Vec::new();
        collect_temp_files(root.path(), &mut files);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, payload);
        assert_eq!(files[0].size, 7);
    }

    #[test]
    fn eviction_in_a_profile_never_reaches_userdata() {
        // `<profile>/live/{userdata,usercache,temp}`: the class dirs share a parent.
        let live = tempfile::tempdir().unwrap();
        let user_data = live.path().join(USER_DATA_ROOT);
        let user_cache = live.path().join(USER_CACHE_ROOT);
        fs::create_dir_all(&user_data).unwrap();
        fs::create_dir_all(&user_cache).unwrap();
        fs::write(user_data.join("keep.bin"), [0u8; 64]).unwrap();
        fs::write(user_cache.join("evict.bin"), [0u8; 32]).unwrap();

        assert_eq!(app_storage_usage_bytes(&user_data, &user_cache), 96);
        assert_eq!(usercache_dirs(&user_cache), vec![user_cache.clone()]);
        assert!(usercache_dirs(live.path()).is_empty());

        assert_eq!(evict_cache(live.path(), u64::MAX, &[], None), 0);
        assert_eq!(evict_cache(&user_cache, u64::MAX, &[], None), 32);
        assert!(user_data.join("keep.bin").exists());
        assert!(!user_cache.join("evict.bin").exists());
    }

    #[test]
    fn eviction_in_the_shared_layout_spans_every_app() {
        let data = tempfile::tempdir().unwrap();
        let root = data.path().join("lingxia");
        let user_data = root.join(USER_DATA_ROOT).join("app-a");
        let cache_a = root.join(USER_CACHE_ROOT).join("app-a");
        let cache_b = root.join(USER_CACHE_ROOT).join("app-b");
        for dir in [&user_data, &cache_a, &cache_b] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(user_data.join("keep.bin"), [0u8; 64]).unwrap();
        fs::write(cache_a.join("a.bin"), [0u8; 16]).unwrap();
        fs::write(cache_b.join("b.bin"), [0u8; 16]).unwrap();

        assert_eq!(app_storage_usage_bytes(&user_data, &cache_a), 96);
        let mut dirs = usercache_dirs(&cache_a);
        dirs.sort();
        assert_eq!(dirs, vec![cache_a.clone(), cache_b.clone()]);

        assert_eq!(evict_cache(&cache_a, u64::MAX, &[], None), 32);
        assert!(user_data.join("keep.bin").exists());
    }

    fn temp_files(root: &Path) -> Vec<PathBuf> {
        let mut files = Vec::new();
        collect_temp_files(root, &mut files);
        files.into_iter().map(|entry| entry.path).collect()
    }

    #[test]
    fn an_open_regular_file_is_copied_into_temp() {
        let root = tempfile::tempdir().unwrap();
        let source = tempfile::NamedTempFile::new().unwrap();
        fs::write(source.path(), b"picture bytes").unwrap();
        let open = fs::File::open(source.path()).unwrap();
        let dest = root.path().join("transfer.jpeg");
        assert_eq!(
            copy_into_temp(root.path(), &dest, TempFileSource::Open(&open)).unwrap(),
            13
        );
        assert_eq!(fs::read(&dest).unwrap(), b"picture bytes");
        assert_eq!(temp_files(root.path()), vec![dest]);
    }

    #[test]
    fn the_quota_spares_files_of_the_same_paste_and_refuses_the_one_that_does_not_fit() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("old.bin");
        let first = root.path().join("first.bin");
        let second = root.path().join("second.bin");
        fs::write(&old, [0u8; 40]).unwrap();
        fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(SystemTime::now() - std::time::Duration::from_secs(3600))
            .unwrap();
        fs::write(&first, [0u8; 40]).unwrap();
        let sparing = SystemTime::now().checked_sub(TRANSFER_SPARED);
        // The second file of the paste fits once the old file goes, and only it.
        fs::write(&second, [0u8; 40]).unwrap();
        temp_quota(root.path(), &second, 40, None, sparing, 100).unwrap();
        assert!(!old.exists() && first.exists() && second.exists());
        // A third does not fit without the first two: it is refused, they stay.
        let third = root.path().join("third.bin");
        fs::write(&third, [0u8; 40]).unwrap();
        assert!(temp_quota(root.path(), &third, 40, None, sparing, 100).is_err());
        assert!(first.exists() && second.exists() && !third.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_file_is_copied_into_temp_and_stays_removable() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let source = tempfile::NamedTempFile::new().unwrap();
        fs::write(source.path(), b"locked").unwrap();
        fs::set_permissions(source.path(), fs::Permissions::from_mode(0o444)).unwrap();
        let dest = root.path().join("locked.txt");
        assert_eq!(
            copy_into_temp(root.path(), &dest, TempFileSource::Path(source.path())).unwrap(),
            6
        );
        assert_eq!(fs::read(&dest).unwrap(), b"locked");
        assert_ne!(fs::metadata(&dest).unwrap().permissions().mode() & 0o200, 0);
    }

    #[cfg(unix)]
    #[test]
    fn an_open_pipe_is_read_to_its_end_and_leaves_no_staging_file() {
        use std::io::Write;
        let root = tempfile::tempdir().unwrap();
        let (reader, mut writer) = std::io::pipe().unwrap();
        let writing = std::thread::spawn(move || writer.write_all(&[7u8; 300_000]).unwrap());
        let open = fs::File::from(std::os::fd::OwnedFd::from(reader));
        let dest = root.path().join("clip.png");
        assert_eq!(
            copy_into_temp(root.path(), &dest, TempFileSource::Open(&open)).unwrap(),
            300_000
        );
        writing.join().unwrap();
        assert_eq!(fs::read(&dest).unwrap().len(), 300_000);
        assert_eq!(temp_files(root.path()), vec![dest]);
    }

    // Windows cannot open a folder as a file at all.
    #[cfg(unix)]
    #[test]
    fn an_open_folder_is_not_a_file() {
        let root = tempfile::tempdir().unwrap();
        let open = fs::File::open(root.path()).unwrap();
        let dest = root.path().join("x");
        assert!(matches!(
            copy_into_temp(root.path(), &dest, TempFileSource::Open(&open)),
            Err(TempCopyError::NotAFile)
        ));
    }

    #[test]
    fn temp_bound_staging_counts_toward_the_temp_limit_but_is_never_evicted() {
        const LIMIT: u64 = 100;
        let root = tempfile::tempdir().unwrap();
        let elsewhere = root.path().join(DOWNLOAD_STAGING_DIR).join("ab12");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::write(elsewhere.join("to-userdata"), [0u8; 200]).unwrap();
        let staging = temp_download_staging_dir(root.path())
            .join("ab12")
            .join("task");
        fs::create_dir_all(staging.parent().unwrap()).unwrap();
        fs::write(&staging, [0u8; 90]).unwrap();
        let older = root.path().join("older.png");
        fs::write(&older, b"older").unwrap();

        let keep = root.path().join("shot.png");
        let quota =
            |incoming, staged| temp_quota(root.path(), &keep, incoming, staged, None, LIMIT);
        // The failing check names what the session holds, staging plus files, and
        // what the write adds.
        assert_eq!(
            quota(11, None),
            Err(StorageQuotaError::exceeded(Quota::Temp, Some(95), Some(11)))
        );
        assert!(staging.exists(), "staging is never evicted");
        assert!(older.exists(), "a write that cannot fit evicts nothing");
        assert_eq!(quota(10, None), Ok(()));
        // The staged file itself moves to `keep`: it is counted once.
        assert_eq!(quota(90, Some(staging.as_path())), Ok(()));
    }

    #[test]
    fn a_passed_limit_and_a_full_device_carry_the_data_an_lxapp_acts_on() {
        let error = StorageQuotaError::exceeded(Quota::UserData, Some(3 * MIB), None)
            .requesting(2 * MIB)
            .to_error();
        assert_eq!(error.code(), lingxia_error::code::QUOTA);
        assert_eq!(error.reason(), Some("storageQuotaExceeded"));
        assert_eq!(
            error.data(),
            Some(&serde_json::json!({
                "quota": "userdata",
                "limitBytes": USERDATA_MAX_BYTES,
                "usedBytes": 3 * MIB,
                "requestedBytes": 2 * MIB,
            }))
        );
        // The host-wide limit is mostly other lxapps' bytes: no usage to report.
        let host = StorageQuotaError::exceeded(Quota::Host, None, Some(1)).to_error();
        assert_eq!(
            host.data(),
            Some(&serde_json::json!({
                "quota": "host",
                "limitBytes": APP_STORAGE_MAX_BYTES,
                "requestedBytes": 1,
            }))
        );

        let full = lingxia_error::Error::from(StorageShort::by(42));
        assert_eq!(full.code(), lingxia_error::code::IO);
        assert_eq!(full.reason(), Some("storageFull"));
        assert_eq!(full.data(), Some(&serde_json::json!({ "bytesToFree": 42 })));
        assert_eq!(
            lingxia_error::Error::from(StorageShort::unknown()).data(),
            None
        );
        // A shortfall survives the `io::Error` a failed write returns.
        // Recognised by errno alone, the replaced failure still reads as full.
        let io = StorageShort::by(7).into_io();
        assert!(is_storage_full(&io));
        assert_eq!(StorageShort::of(&io), Some(StorageShort::by(7)));
    }

    #[test]
    fn the_usercache_limit_is_a_tenth_of_the_volume_between_256_mib_and_2_gib() {
        assert_eq!(usercache_limit_for(1024 * MIB), USERCACHE_MIN_BYTES);
        // A 4.9 GiB TV box: eviction starts near 400 MiB, not past the free space.
        assert_eq!(usercache_limit_for(5000 * MIB), 500 * MIB);
        assert_eq!(usercache_limit_for(64 * 1024 * MIB), USERCACHE_MAX_BYTES);
    }

    #[test]
    fn the_reserve_is_five_percent_between_64_and_512_mib() {
        let volume = |total| DiskSpace {
            total,
            free: 0,
            writable: 0,
        };
        assert_eq!(reserve_bytes(volume(512 * MIB)), RESERVE_MIN_BYTES);
        // A 4.9 GiB TV box: about the OS's own 5 % low-storage line.
        assert_eq!(reserve_bytes(volume(5000 * MIB)), 250 * MIB);
        assert_eq!(reserve_bytes(volume(64 * 1024 * MIB)), RESERVE_MAX_BYTES);
    }

    #[test]
    fn room_comes_from_the_store_first_and_nothing_goes_when_it_cannot_fit() {
        assert_eq!(plan_room(100, 80, 50, 50), RoomPlan::Fits);
        assert_eq!(
            plan_room(100, 130, 50, 50),
            RoomPlan::Evict {
                store: 30,
                cache: 0
            }
        );
        assert_eq!(
            plan_room(100, 180, 50, 50),
            RoomPlan::Evict {
                store: 50,
                cache: 30
            }
        );
        assert_eq!(
            plan_room(100, 250, 50, 50),
            RoomPlan::CannotFit { short: 50 }
        );
    }

    #[test]
    fn eviction_for_the_reserve_spares_recently_used_cache() {
        let root = tempfile::tempdir().unwrap();
        let cache = root.path().join(USER_CACHE_ROOT).join("app");
        fs::create_dir_all(&cache).unwrap();
        let old = cache.join("old.bin");
        let fresh = cache.join("fresh.bin");
        fs::write(&old, [0u8; 32]).unwrap();
        fs::write(&fresh, [0u8; 32]).unwrap();
        let now = SystemTime::now();
        let hour_ago = now - std::time::Duration::from_secs(3600);
        fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_times(
                fs::FileTimes::new()
                    .set_accessed(hour_ago)
                    .set_modified(hour_ago),
            )
            .unwrap();
        let since = now - RECENT_CACHE_GRACE;

        assert_eq!(reclaimable_cache_bytes(&cache, &[], Some(since)), 32);
        assert_eq!(evict_cache(&cache, u64::MAX, &[], Some(since)), 32);
        assert!(!old.exists());
        assert!(fresh.exists(), "recently used cache survives");
    }
}
