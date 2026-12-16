//! Path-backed `FileHandles` operations shared by desktop targets and booked dev answers.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

use lingxia_error::Error;

use crate::traits::file_handle::{FileHandleGrant, FileHandleStamp, OpenedFileHandle, SavePayload};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Failure touching the file itself: a refusal means the grant no longer reaches it.
fn map_io_error(err: io::Error, op: &str) -> Error {
    match err.kind() {
        io::ErrorKind::NotFound => Error::not_found(format!("{op}: file not found")),
        io::ErrorKind::PermissionDenied => {
            Error::permission_denied(format!("{op}: permission denied"))
                .with_reason("accessRevoked")
        }
        _ => Error::io(format!("{op} failed: {err}")),
    }
}

/// Failure writing beside or over the file: a refusal means the location is read-only.
fn map_write_error(err: io::Error, op: &str) -> Error {
    match err.kind() {
        io::ErrorKind::PermissionDenied => {
            Error::permission_denied(format!("{op}: permission denied")).with_reason("fileReadOnly")
        }
        _ => map_io_error(err, op),
    }
}

fn modified_ns(meta: &Metadata) -> Option<i128> {
    let time = meta.modified().ok()?;
    match time.duration_since(UNIX_EPOCH) {
        Ok(dur) => Some(dur.as_nanos() as i128),
        Err(err) => Some(-(err.duration().as_nanos() as i128)),
    }
}

fn file_id(meta: &Metadata) -> Option<String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some(format!("{}:{}", meta.dev(), meta.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        None
    }
}

#[cfg(unix)]
fn access_writable(path: &Path) -> bool {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    // Effective write permission, covering mode bits, owner and ACLs.
    CString::new(path.as_os_str().as_bytes())
        .is_ok_and(|c_path| unsafe { libc::access(c_path.as_ptr(), libc::W_OK) == 0 })
}

/// Replacing writes a sibling temp file and renames it over the target, so the folder must take
/// writes too.
fn is_path_writable(path: &Path, meta: &Metadata) -> bool {
    if meta.permissions().readonly() {
        return false;
    }
    #[cfg(unix)]
    {
        let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let parent = target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        access_writable(&target) && access_writable(parent)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        true
    }
}

fn file_name_of(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string()
}

fn location_of(path: &Path) -> Option<String> {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_string_lossy().into_owned())
}

fn stamp_from_metadata(path: &Path, meta: &Metadata) -> FileHandleStamp {
    FileHandleStamp {
        name: file_name_of(path),
        size: meta.len(),
        modified_ns: modified_ns(meta),
        file_id: file_id(meta),
        digest: None,
        writable: is_path_writable(path, meta),
        location: location_of(path),
        refreshed_grant: None,
    }
}

pub fn opened_from_path(path: &Path) -> OpenedFileHandle {
    OpenedFileHandle {
        grant: FileHandleGrant(path.to_string_lossy().into_owned()),
        name: file_name_of(path),
        mime_type: None,
        identity: None,
    }
}

pub fn stat_path(path: &Path) -> Result<FileHandleStamp, Error> {
    let meta = fs::metadata(path).map_err(|err| map_io_error(err, "stat"))?;
    Ok(stamp_from_metadata(path, &meta))
}

/// Single-pass read returning bytes and the stamp from the same open file descriptor.
/// Retries once if the descriptor's `(modified_ns, size)` changes mid-read.
pub fn read_path(path: &Path, max_bytes: u64) -> Result<(Vec<u8>, FileHandleStamp), Error> {
    for attempt in 0..2 {
        let mut file = File::open(path).map_err(|err| map_io_error(err, "read"))?;
        let pre = file.metadata().map_err(|err| map_io_error(err, "read"))?;
        if pre.len() > max_bytes {
            return Err(Error::new(
                lingxia_error::code::QUOTA,
                format!("file exceeds {max_bytes} byte limit"),
            )
            .with_reason("fileTooLarge"));
        }
        let mut buf = Vec::with_capacity(pre.len() as usize);
        let limit = max_bytes.saturating_add(1);
        Read::by_ref(&mut file)
            .take(limit)
            .read_to_end(&mut buf)
            .map_err(|err| map_io_error(err, "read"))?;
        if buf.len() as u64 > max_bytes {
            return Err(Error::new(
                lingxia_error::code::QUOTA,
                format!("file exceeds {max_bytes} byte limit"),
            )
            .with_reason("fileTooLarge"));
        }
        let post = file.metadata().map_err(|err| map_io_error(err, "read"))?;
        if modified_ns(&pre) == modified_ns(&post)
            && pre.len() == post.len()
            && buf.len() as u64 == post.len()
        {
            return Ok((buf, stamp_from_metadata(path, &post)));
        }
        if attempt == 1 {
            return Err(Error::io(
                "file changed while reading twice in a row".to_string(),
            ));
        }
    }
    unreachable!()
}

struct TempFileGuard(Option<PathBuf>);

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self(Some(path))
    }

    fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = fs::remove_file(path);
        }
    }
}

fn create_sibling_temp(target: &Path) -> Result<(File, PathBuf), Error> {
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let pid = std::process::id();
    for _ in 0..16 {
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".lx-tmp-{pid}-{seq}"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((file, candidate)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(map_write_error(err, "create temp file")),
        }
    }
    Err(Error::io(
        "failed to allocate sibling temp file".to_string(),
    ))
}

#[cfg(target_os = "macos")]
fn copy_apple_metadata_best_effort(src: &Path, dst: &Path) {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    const COPYFILE_ACL: u32 = 1 << 0;
    const COPYFILE_XATTR: u32 = 1 << 2;
    unsafe extern "C" {
        fn copyfile(
            from: *const libc::c_char,
            to: *const libc::c_char,
            state: *mut libc::c_void,
            flags: u32,
        ) -> libc::c_int;
    }
    if let (Ok(c_src), Ok(c_dst)) = (
        CString::new(src.as_os_str().as_bytes()),
        CString::new(dst.as_os_str().as_bytes()),
    ) {
        unsafe {
            let _ = copyfile(
                c_src.as_ptr(),
                c_dst.as_ptr(),
                std::ptr::null_mut(),
                COPYFILE_ACL | COPYFILE_XATTR,
            );
        }
    }
}

#[cfg(target_os = "windows")]
fn replace_file_windows(target: &Path, temp: &Path) -> Result<(), Error> {
    use std::thread;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION,
    };
    use windows::Win32::Storage::FileSystem::{REPLACE_FILE_FLAGS, ReplaceFileW};
    use windows::core::{HSTRING, PCWSTR};

    let target_w = HSTRING::from(target.as_os_str());
    let temp_w = HSTRING::from(temp.as_os_str());
    let deadline = Instant::now() + Duration::from_millis(300);
    loop {
        let res = unsafe {
            ReplaceFileW(
                PCWSTR(target_w.as_ptr()),
                PCWSTR(temp_w.as_ptr()),
                PCWSTR::null(),
                REPLACE_FILE_FLAGS(0),
                None,
                None,
            )
        };
        match res {
            Ok(()) => return Ok(()),
            Err(err) => {
                let code = err.code();
                let is_sharing = code == ERROR_SHARING_VIOLATION.to_hresult()
                    || code == ERROR_LOCK_VIOLATION.to_hresult();
                if is_sharing && Instant::now() < deadline {
                    thread::sleep(Duration::from_millis(25));
                    continue;
                }
                if code == ERROR_ACCESS_DENIED.to_hresult() {
                    return Err(Error::permission_denied("replace file: access denied")
                        .with_reason("fileReadOnly"));
                }
                return Err(Error::io(format!("replace file failed: {}", err.message())));
            }
        }
    }
}

/// Atomically replaces an existing file at `path` (following symlinks so the symlink itself is
/// preserved). Fails `E_NOT_FOUND` if `path` is missing and `fileReadOnly` if read-only.
pub fn replace_path(path: &Path, data: &[u8]) -> Result<FileHandleStamp, Error> {
    if let Err(err) = fs::symlink_metadata(path) {
        return Err(map_io_error(err, "replace"));
    }
    let target = fs::canonicalize(path).map_err(|err| map_io_error(err, "replace"))?;
    let orig_meta = fs::metadata(&target).map_err(|err| map_io_error(err, "replace"))?;
    if !is_path_writable(&target, &orig_meta) {
        return Err(Error::permission_denied("file is read-only").with_reason("fileReadOnly"));
    }

    let (mut temp_file, temp_path) = create_sibling_temp(&target)?;
    let mut guard = TempFileGuard::new(temp_path.clone());
    temp_file
        .write_all(data)
        .map_err(|err| map_write_error(err, "write temp file"))?;
    temp_file
        .sync_all()
        .map_err(|err| map_write_error(err, "sync temp file"))?;
    drop(temp_file);

    #[cfg(unix)]
    {
        let _ = fs::set_permissions(&temp_path, orig_meta.permissions());
    }
    #[cfg(target_os = "macos")]
    {
        copy_apple_metadata_best_effort(&target, &temp_path);
    }

    #[cfg(target_os = "windows")]
    {
        replace_file_windows(&target, &temp_path)?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        fs::rename(&temp_path, &target).map_err(|err| map_write_error(err, "rename temp file"))?;
    }
    guard.disarm();

    let new_meta = fs::metadata(&target).map_err(|err| map_io_error(err, "stat after replace"))?;
    Ok(stamp_from_metadata(path, &new_meta))
}

/// Stages `payload` into a sibling temp file and moves it into `path` (creating or replacing).
pub fn save_new_path(
    path: &Path,
    payload: SavePayload,
) -> Result<(OpenedFileHandle, FileHandleStamp), Error> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|err| map_write_error(err, "create save dir"))?;
    }
    let target = if fs::symlink_metadata(path).is_ok() {
        fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    } else {
        path.to_path_buf()
    };

    let (mut temp_file, temp_path) = create_sibling_temp(&target)?;
    let mut guard = TempFileGuard::new(temp_path.clone());
    match payload {
        SavePayload::Bytes(bytes) => {
            temp_file
                .write_all(&bytes)
                .map_err(|err| map_write_error(err, "write save payload"))?;
        }
        SavePayload::StreamFrom(src) => {
            let mut reader =
                File::open(&src).map_err(|err| map_io_error(err, "open save source"))?;
            io::copy(&mut reader, &mut temp_file)
                .map_err(|err| map_write_error(err, "stream save payload"))?;
        }
    }
    temp_file
        .sync_all()
        .map_err(|err| map_write_error(err, "sync save file"))?;
    drop(temp_file);

    #[cfg(target_os = "windows")]
    {
        if fs::symlink_metadata(&target).is_ok() {
            replace_file_windows(&target, &temp_path)?;
        } else {
            fs::rename(&temp_path, &target)
                .map_err(|err| map_write_error(err, "rename save file"))?;
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        fs::rename(&temp_path, &target).map_err(|err| map_write_error(err, "rename save file"))?;
    }
    guard.disarm();

    let stamp = stat_path(path)?;
    Ok((opened_from_path(path), stamp))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    static DIR_SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let seq = DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "lx-path-file-handle-{label}-{}-{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn count_tmp_files(dir: &Path) -> usize {
        fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with(".lx-tmp-"))
            .count()
    }

    #[test]
    fn atomic_replace_writes_bytes_and_leaves_no_temp_files() {
        let dir = temp_dir("replace");
        let file = dir.join("note.md");
        fs::write(&file, b"hello").unwrap();

        let stamp = replace_path(&file, b"updated").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"updated");
        assert_eq!(stamp.size, 7);
        assert_eq!(count_tmp_files(&dir), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_target_fails_not_found_on_stat_read_replace() {
        let dir = temp_dir("missing");
        let missing = dir.join("gone.md");

        assert!(
            stat_path(&missing)
                .unwrap_err()
                .is(lingxia_error::code::NOT_FOUND)
        );
        assert!(
            read_path(&missing, 1024)
                .unwrap_err()
                .is(lingxia_error::code::NOT_FOUND)
        );
        assert!(
            replace_path(&missing, b"new")
                .unwrap_err()
                .is(lingxia_error::code::NOT_FOUND)
        );
        assert!(
            !missing.exists(),
            "replace must never recreate a deleted file"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_over_max_bytes_fails_quota_file_too_large() {
        let dir = temp_dir("quota");
        let file = dir.join("big.bin");
        fs::write(&file, vec![b'x'; 64]).unwrap();

        let err = read_path(&file, 32).unwrap_err();
        assert!(err.is(lingxia_error::code::QUOTA));
        assert_eq!(err.reason(), Some("fileTooLarge"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_readonly_file_and_leaves_untouched() {
        let dir = temp_dir("readonly");
        let file = dir.join("locked.md");
        fs::write(&file, b"keep").unwrap();
        let mut perms = fs::metadata(&file).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&file, perms).unwrap();

        let err = replace_path(&file, b"overwrite").unwrap_err();
        assert!(err.is(lingxia_error::code::PERMISSION_DENIED));
        assert_eq!(err.reason(), Some("fileReadOnly"));
        assert_eq!(fs::read(&file).unwrap(), b"keep");
        assert_eq!(count_tmp_files(&dir), 0);

        let mut perms = fs::metadata(&file).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        let _ = fs::set_permissions(&file, perms);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn read_only_folder_reports_unwritable_and_refuses_as_read_only() {
        use std::os::unix::fs::PermissionsExt;

        // Root bypasses mode bits.
        if unsafe { libc::geteuid() } == 0 {
            return;
        }
        let dir = temp_dir("rodir");
        let file = dir.join("note.md");
        fs::write(&file, b"keep").unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();

        let stamp = stat_path(&file).unwrap();
        let err = replace_path(&file, b"overwrite").unwrap_err();
        let read = read_path(&file, 1024);
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();

        assert!(
            !stamp.writable,
            "a file in a read-only folder cannot be replaced atomically"
        );
        assert!(err.is(lingxia_error::code::PERMISSION_DENIED));
        assert_eq!(err.reason(), Some("fileReadOnly"));
        assert_eq!(read.unwrap().0, b"keep");
        assert_eq!(fs::read(&file).unwrap(), b"keep");
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_file_is_access_revoked() {
        use std::os::unix::fs::PermissionsExt;

        if unsafe { libc::geteuid() } == 0 {
            return;
        }
        let dir = temp_dir("noread");
        let file = dir.join("secret.md");
        fs::write(&file, b"x").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
        let err = read_path(&file, 1024).unwrap_err();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();

        assert!(err.is(lingxia_error::code::PERMISSION_DENIED));
        assert_eq!(err.reason(), Some("accessRevoked"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn preserves_symlink_and_file_mode() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let dir = temp_dir("symlink");
        let target = dir.join("real.md");
        let link = dir.join("link.md");
        fs::write(&target, b"v1").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
        symlink(&target, &link).unwrap();

        replace_path(&link, b"v2").unwrap();
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read(&target).unwrap(), b"v2");
        assert_eq!(
            fs::metadata(&target).unwrap().permissions().mode() & 0o777,
            0o640
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_stream_from_copies_source_without_temp_leak() {
        let dir = temp_dir("stream");
        let src = dir.join("source.bin");
        let dst = dir.join("dest.bin");
        let payload = vec![0xABu8; 128 * 1024];
        fs::write(&src, &payload).unwrap();

        let (opened, stamp) = save_new_path(&dst, SavePayload::StreamFrom(src)).unwrap();
        assert_eq!(opened.name, "dest.bin");
        assert_eq!(stamp.size, payload.len() as u64);
        assert_eq!(fs::read(&dst).unwrap(), payload);
        assert_eq!(count_tmp_files(&dir), 0);
        let _ = fs::remove_dir_all(&dir);
    }
}
