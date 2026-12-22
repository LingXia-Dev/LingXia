use crate::i18n::{js_error, js_internal_error};
pub(crate) use lingxia_service::storage::{
    Quota, StorageQuotaError, StorageShort, TEMP_MAX_BYTES, app_storage_room, disk_room,
    ensure_app_storage_quota, ensure_app_storage_quota_preserving_many,
    ensure_temp_quota_from_staging, ensure_usercache_quota, ensure_usercache_quota_preserving,
    ensure_userdata_quota, ensure_userdata_quota_with_removed, path_size, same_volume,
    userdata_room,
};
use lingxia_service::storage::{Room, is_storage_full, make_room};
use lingxia_transfer::fs::rename_no_replace;
use rong::RongJSError;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static ATOMIC_WRITE_SEQ: AtomicU64 = AtomicU64::new(1);

pub(crate) fn quota_error_to_js(err: StorageQuotaError) -> RongJSError {
    js_error(err.to_error())
}

pub(crate) fn storage_full_to_js(short: StorageShort) -> RongJSError {
    js_error(lingxia_error::Error::from(short))
}

/// A failed write: a full disk is `storageFull` (with `bytesToFree` when making
/// room measured it), anything else internal.
pub(crate) fn write_error_to_js(err: io::Error, context: &str) -> RongJSError {
    if is_storage_full(&err) {
        storage_full_to_js(StorageShort::of(&err).unwrap_or_else(StorageShort::unknown))
    } else {
        js_internal_error(format!("{context}: {err}"))
    }
}

/// Run a write operation; if the device is full, make room for it on `target`'s
/// volume and retry once. Room comes from caches only when they can supply all of
/// it, so a write that cannot fit deletes nothing and fails carrying what the user
/// must free. `preserve` lists usercache paths that must survive: typically the
/// source (so a read-in-flight op can complete) and the destination (so the prior
/// version of an overwrite isn't wiped before the retry succeeds).
pub(crate) fn with_disk_pressure_recovery<T, F>(
    target: &Path,
    incoming_bytes: u64,
    preserve: &[&Path],
    mut op: F,
) -> io::Result<T>
where
    F: FnMut() -> io::Result<T>,
{
    match op() {
        Err(err) if is_storage_full(&err) => {
            match make_room(target, incoming_bytes, Room::AfterFull, preserve) {
                Ok(()) => op(),
                Err(short) => Err(short.into_io()),
            }
        }
        other => other,
    }
}

fn path_exists_no_follow(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

fn is_dir_no_follow(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|metadata| metadata.file_type().is_dir())
        .unwrap_or(false)
}

pub(crate) fn copy_file_atomic_with_overwrite(
    source: &Path,
    destination: &Path,
    overwrite: bool,
) -> io::Result<u64> {
    if is_dir_no_follow(destination) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "destination is a directory",
        ));
    }
    if path_exists_no_follow(destination) && !overwrite {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "destination already exists",
        ));
    }
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let source_size = std::fs::symlink_metadata(source)?.len();
    let temp_path = sibling_temp_path(destination);
    let cleanup = TempCleanup::new(temp_path.clone());
    std::fs::copy(source, &temp_path)?;
    replace_with_temp(&temp_path, destination, overwrite)?;
    cleanup.disarm();
    Ok(source_size)
}

pub(crate) fn move_file_atomic(source: &Path, destination: &Path) -> io::Result<()> {
    move_file_atomic_with_overwrite(source, destination, false)
}

pub(crate) fn move_file_atomic_with_overwrite(
    source: &Path,
    destination: &Path,
    overwrite: bool,
) -> io::Result<()> {
    if source == destination {
        return Ok(());
    }
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if is_dir_no_follow(destination) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "destination is a directory",
        ));
    }
    if path_exists_no_follow(destination) && !overwrite {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "destination already exists",
        ));
    }
    let renamed = if overwrite {
        std::fs::rename(source, destination)
    } else {
        rename_no_replace(source, destination)
    };
    match renamed {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => Err(already_exists()),
        Err(rename_err) => {
            let temp_path = sibling_temp_path(destination);
            let cleanup = TempCleanup::new(temp_path.clone());
            match std::fs::copy(source, &temp_path)
                .and_then(|_| replace_with_temp(&temp_path, destination, overwrite))
            {
                Ok(()) => {
                    cleanup.disarm();
                    let _ = std::fs::remove_file(source);
                    Ok(())
                }
                Err(copy_err) => {
                    if copy_err.kind() == io::ErrorKind::CrossesDevices {
                        Err(rename_err)
                    } else {
                        Err(copy_err)
                    }
                }
            }
        }
    }
}

pub(crate) fn write_file_atomic(
    data: &[u8],
    destination: &Path,
    overwrite: bool,
) -> io::Result<u64> {
    if is_dir_no_follow(destination) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "destination is a directory",
        ));
    }
    if path_exists_no_follow(destination) && !overwrite {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "destination already exists",
        ));
    }
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temp_path = sibling_temp_path(destination);
    let cleanup = TempCleanup::new(temp_path.clone());
    std::fs::write(&temp_path, data)?;
    replace_with_temp(&temp_path, destination, overwrite)?;
    cleanup.disarm();
    Ok(data.len() as u64)
}

struct TempCleanup {
    path: PathBuf,
    armed: bool,
}

impl TempCleanup {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    fn disarm(mut self) {
        self.armed = false;
    }
}

impl Drop for TempCleanup {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

fn sibling_temp_path(destination: &Path) -> PathBuf {
    let parent = destination.parent().unwrap_or_else(|| Path::new("."));
    let file_name = destination
        .file_name()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .unwrap_or("file");
    let seq = ATOMIC_WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    parent.join(format!(".{file_name}.lingxia-tmp-{nonce}-{seq}"))
}

fn replace_with_temp(temp_path: &Path, destination: &Path, overwrite: bool) -> io::Result<()> {
    if is_dir_no_follow(destination) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "destination is a directory",
        ));
    }
    if overwrite {
        // rename replaces an existing file atomically on every platform we ship.
        return std::fs::rename(temp_path, destination);
    }
    rename_no_replace(temp_path, destination).map_err(|err| {
        if err.kind() == io::ErrorKind::AlreadyExists {
            already_exists()
        } else {
            err
        }
    })
}

fn already_exists() -> io::Error {
    io::Error::new(io::ErrorKind::AlreadyExists, "destination already exists")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn test_dir(name: &str) -> PathBuf {
        let seq = ATOMIC_WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "lingxia-storage-{name}-{}-{seq}",
            std::process::id()
        ))
    }

    #[test]
    fn move_same_path_is_noop() {
        let dir = test_dir("same-path");
        fs::create_dir_all(&dir).expect("create test dir");
        let file = dir.join("data.txt");
        fs::write(&file, b"keep").expect("write source");

        move_file_atomic_with_overwrite(&file, &file, false).expect("same path move");

        assert_eq!(fs::read(&file).expect("read source"), b"keep");
        let _ = fs::remove_dir_all(&dir);
    }
}
