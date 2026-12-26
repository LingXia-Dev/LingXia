//! Compiled View scripts keyed by source hash, so opening a page skips the compile.
//! Kept in memory for the process and, once a host names a directory, on disk.
use crate::sealed::{seal, unseal};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

const MAGIC: &[u8; 8] = b"LXVBC\0\0\x03";
const LOWERED_MAGIC: &[u8; 8] = b"LXVLS\0\0\x02";
/// Larger lowered-style sets are not persisted: reading them back would cost what they save.
pub(crate) const LOWERED_BYTES: usize = 256 << 10;
const HEADER: usize = MAGIC.len() + 32 + 32;
const MEMORY_BYTES: usize = 24 << 20;
const DISK_BYTES: u64 = 32 << 20;
const STALE_STAGING: std::time::Duration = std::time::Duration::from_secs(60 * 60);

pub(crate) type Key = [u8; 32];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Memory,
    Disk,
    Miss,
}

static DIR: OnceLock<PathBuf> = OnceLock::new();

/// Persist compiled modules under `dir`; the first call wins. Without one they live in memory.
pub fn set_bytecode_dir(dir: PathBuf) {
    let _ = DIR.set(dir);
}

/// The source plus everything that decides whether bytecode compiled from it can be read back.
#[cfg(test)]
pub(crate) fn key(source: &str) -> Key {
    key_for("page.js", source)
}

/// Key including the script's specifier/filename, which QuickJS serializes inside bytecode.
pub(crate) fn key_for(specifier: &str, source: &str) -> Key {
    use rong::JSEngine;
    static ENGINE: LazyLock<String> = LazyLock::new(|| {
        format!(
            "{}|{}|{}|{}",
            env!("CARGO_PKG_VERSION"),
            crate::engine::RongJS::name(),
            crate::engine::RongJS::version(),
            crate::protocol::VIEW_ABI
        )
    });
    let mut hash = Sha256::new();
    hash.update(ENGINE.as_bytes());
    hash.update([0]);
    if specifier != "page.js" {
        hash.update(specifier.as_bytes());
        hash.update([0]);
    }
    hash.update(source.as_bytes());
    hash.finalize().into()
}

struct Memory {
    entries: HashMap<Key, (Arc<[u8]>, u64)>,
    bytes: usize,
    tick: u64,
}

static MEMORY: LazyLock<Mutex<Memory>> = LazyLock::new(|| {
    Mutex::new(Memory {
        entries: HashMap::new(),
        bytes: 0,
        tick: 0,
    })
});

fn memory() -> std::sync::MutexGuard<'static, Memory> {
    MEMORY
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn remember(key: Key, bytes: Arc<[u8]>) {
    let mut memory = memory();
    memory.tick += 1;
    let tick = memory.tick;
    if let Some((old, _)) = memory.entries.insert(key, (bytes.clone(), tick)) {
        memory.bytes -= old.len();
    }
    memory.bytes += bytes.len();
    while memory.bytes > MEMORY_BYTES && memory.entries.len() > 1 {
        let Some(oldest) = memory
            .entries
            .iter()
            .filter(|(k, _)| **k != key)
            .min_by_key(|(_, (_, used))| *used)
            .map(|(k, _)| *k)
        else {
            break;
        };
        if let Some((evicted, _)) = memory.entries.remove(&oldest) {
            memory.bytes -= evicted.len();
        }
    }
}

/// Bytecode for `key`, from memory or else disk.
pub(crate) fn load(key: &Key) -> Option<(Arc<[u8]>, Outcome)> {
    {
        let mut memory = memory();
        memory.tick += 1;
        let tick = memory.tick;
        if let Some((bytes, used)) = memory.entries.get_mut(key) {
            *used = tick;
            return Some((bytes.clone(), Outcome::Memory));
        }
    }
    let bytes: Arc<[u8]> = read_file(&path(DIR.get()?, key), MAGIC, key, None)?.into();
    remember(*key, bytes.clone());
    Some((bytes, Outcome::Disk))
}

/// Keep freshly compiled bytecode; the disk copy is written off the calling thread.
pub(crate) fn store(key: Key, bytes: Vec<u8>) {
    let bytes: Arc<[u8]> = bytes.into();
    remember(key, bytes.clone());
    let Some(dir) = DIR.get() else {
        return;
    };
    let dir = dir.clone();
    let spawned = std::thread::Builder::new()
        .name("view-bytecode".into())
        .spawn(move || {
            if let Err(error) = write_file(&path(&dir, &key), MAGIC, &key, &bytes) {
                log::warn!(target: "lingxia_view", "BYTECODE_CACHE: cannot write cache: {error}");
            }
            trim(&dir, &path(&dir, &key));
        });
    if let Err(error) = spawned {
        log::warn!(target: "lingxia_view", "BYTECODE_CACHE: cannot write cache: {error}");
    }
}

/// Drop an entry the engine refused to read.
pub(crate) fn forget(key: &Key) {
    let mut memory = memory();
    if let Some((bytes, _)) = memory.entries.remove(key) {
        memory.bytes -= bytes.len();
    }
    drop(memory);
    if let Some(dir) = DIR.get() {
        let _ = std::fs::remove_file(path(dir, key));
    }
}

/// Style lowerings an earlier isolate of module `key` persisted, as `__lingxiaSeedLowered` takes them.
pub(crate) fn load_lowered(key: &Key) -> Option<String> {
    let path = lowered_path(DIR.get()?, key);
    let body = read_file(&path, LOWERED_MAGIC, key, Some(LOWERED_BYTES))?;
    String::from_utf8(body)
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&path);
        })
        .ok()
}

/// Persist the lowerings module `key` took, off the calling thread; oversized sets are dropped.
pub(crate) fn store_lowered(key: Key, text: String) {
    if text.len() > LOWERED_BYTES {
        log::debug!(target: "lingxia_view", "BYTECODE_CACHE: lowered styles not kept, {} KB", text.len() / 1024);
        return;
    }
    let Some(dir) = DIR.get() else {
        return;
    };
    let dir = dir.clone();
    let spawned = std::thread::Builder::new()
        .name("view-lowered".into())
        .spawn(move || {
            let written = std::fs::create_dir_all(&dir).and_then(|()| {
                write_file(&lowered_path(&dir, &key), LOWERED_MAGIC, &key, text.as_bytes())
            });
            if let Err(error) = written {
                log::warn!(target: "lingxia_view", "BYTECODE_CACHE: cannot write lowered styles: {error}");
            }
        });
    if let Err(error) = spawned {
        log::warn!(target: "lingxia_view", "BYTECODE_CACHE: cannot write lowered styles: {error}");
    }
}

/// Drop lowerings the runtime refused to seed from.
pub(crate) fn forget_lowered(key: &Key) {
    if let Some(dir) = DIR.get() {
        let _ = std::fs::remove_file(lowered_path(dir, key));
    }
}

fn hex(key: &Key) -> String {
    key.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn path(dir: &Path, key: &Key) -> PathBuf {
    dir.join(format!("{}.qbc", hex(key)))
}

fn lowered_path(dir: &Path, key: &Key) -> PathBuf {
    dir.join(format!("{}.lowered", hex(key)))
}

/// The head names the key, so a renamed file reads as a miss; so does a damaged one, as QuickJS
/// runs whatever bytecode it is given.
fn read_file(path: &Path, magic: &[u8; 8], key: &Key, max: Option<usize>) -> Option<Vec<u8>> {
    if let Some(max) = max
        && std::fs::metadata(path).ok()?.len() > (HEADER + max) as u64
    {
        let _ = std::fs::remove_file(path);
        return None;
    }
    let data = std::fs::read(path).ok()?;
    let Some(body) = unseal(&[magic, key], &data) else {
        log::warn!(target: "lingxia_view", "BYTECODE_CACHE: a damaged cache file was dropped");
        let _ = std::fs::remove_file(path);
        return None;
    };
    // Recently read entries survive trimming.
    if let Ok(file) = std::fs::File::options().append(true).open(path) {
        let _ = file.set_modified(std::time::SystemTime::now());
    }
    Some(body.to_vec())
}

fn write_file(target: &Path, magic: &[u8; 8], key: &Key, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Unique per write: concurrent compiles of one module each publish their own complete file.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let extension = target.extension().unwrap_or_default().to_string_lossy();
    let staging = target.with_extension(format!(
        "{extension}.{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&staging, seal(&[magic, key], bytes))?;
    std::fs::rename(&staging, target).inspect_err(|_| {
        let _ = std::fs::remove_file(&staging);
    })
}

/// Evict least recently used entries past the disk budget, never the one just written.
fn trim(dir: &Path, keep: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "qbc"))
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            Some((meta.modified().ok()?, meta.len(), entry.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|(_, len, _)| len).sum();
    files.sort();
    for (_, len, path) in files {
        if total <= DISK_BYTES {
            break;
        }
        if path != keep && std::fs::remove_file(&path).is_ok() {
            total -= len;
        }
    }
    // Lowered styles belong to a module; they go when its bytecode does.
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let file = entry.path();
        let orphan = match file.extension() {
            Some(ext) if ext == "lowered" => !file.with_extension("qbc").exists(),
            // A staging file this old was left by a crashed writer; live writes take moments.
            Some(ext) if ext == "tmp" => entry
                .metadata()
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|modified| modified.elapsed().ok())
                .is_some_and(|age| age > STALE_STAGING),
            _ => false,
        };
        if orphan {
            let _ = std::fs::remove_file(&file);
        }
    }
}

/// Dev sessions log where each module came from.
pub(crate) fn report(outcome: Outcome, bytes: usize, elapsed: std::time::Duration) {
    if !super::dev_globals() {
        return;
    }
    let source = match outcome {
        Outcome::Memory => "hit (memory)",
        Outcome::Disk => "hit (disk)",
        Outcome::Miss => "miss (compiled)",
    };
    log::info!(
        target: "lingxia_view",
        "BYTECODE_CACHE: {source}, {} KB in {:.1} ms",
        bytes / 1024,
        elapsed.as_secs_f64() * 1000.0
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disk_entry_reads_back_only_whole_and_under_its_own_key() {
        let dir = tempfile_dir();
        let key = key("export const a = 1;");
        let other = super::key("export const a = 2;");
        assert_ne!(key, other);
        write_file(&path(&dir, &key), MAGIC, &key, b"bytecode").unwrap();
        assert_eq!(
            read_file(&path(&dir, &key), MAGIC, &key, None).unwrap(),
            b"bytecode"
        );
        std::fs::copy(path(&dir, &key), path(&dir, &other)).unwrap();
        assert!(read_file(&path(&dir, &other), MAGIC, &other, None).is_none());
        assert!(
            !path(&dir, &other).exists(),
            "a mismatched entry is removed"
        );
        let file = path(&dir, &key);
        let data = std::fs::read(&file).unwrap();
        std::fs::write(&file, &data[..data.len() - 1]).unwrap();
        assert!(
            read_file(&file, MAGIC, &key, None).is_none(),
            "a truncated entry is a miss"
        );
        assert!(!file.exists(), "a truncated entry is removed");
        std::fs::write(&file, &data[..HEADER - 1]).unwrap();
        assert!(read_file(&file, MAGIC, &key, None).is_none());
        assert!(!file.exists(), "a file shorter than the header is removed");
        // The body, and the format number of an older release.
        for at in [HEADER, data.len() - 1, MAGIC.len() - 1] {
            let mut damaged = data.clone();
            damaged[at] ^= 1;
            std::fs::write(&file, &damaged).unwrap();
            assert!(read_file(&file, MAGIC, &key, None).is_none());
            assert!(
                !file.exists(),
                "a damaged entry of the right length is removed"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn concurrent_writes_of_one_entry_each_publish_a_whole_file() {
        let dir = tempfile_dir();
        let key = key("export const a = 1;");
        let body = vec![7u8; 1 << 20];
        let writers: Vec<_> = (0..8)
            .map(|_| {
                let (target, body) = (path(&dir, &key), body.clone());
                std::thread::spawn(move || write_file(&target, MAGIC, &key, &body))
            })
            .collect();
        for writer in writers {
            writer.join().unwrap().unwrap();
        }
        assert_eq!(
            read_file(&path(&dir, &key), MAGIC, &key, None).unwrap(),
            body
        );
        let left = std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(left, 1, "no staging file is left behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A virus scanner or a second instance of the app has the file open.
    #[cfg(windows)]
    #[test]
    fn an_entry_somebody_holds_open_is_left_as_it_is() {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        let dir = tempfile_dir();
        let key = key("export const a = 1;");
        let file = path(&dir, &key);
        write_file(&file, MAGIC, &key, b"bytecode").unwrap();
        let held = |share| {
            std::fs::File::options()
                .read(true)
                .share_mode(share)
                .open(&file)
        };

        let readable = held(FILE_SHARE_READ).unwrap();
        assert!(write_file(&file, MAGIC, &key, b"newer").is_err());
        assert_eq!(read_file(&file, MAGIC, &key, None).unwrap(), b"bytecode");
        drop(readable);
        let locked = held(0).unwrap();
        assert!(read_file(&file, MAGIC, &key, None).is_none());
        drop(locked);
        assert_eq!(read_file(&file, MAGIC, &key, None).unwrap(), b"bytecode");
        let left = std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(left, 1, "no staging file is left behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trimming_keeps_the_entry_just_written() {
        let dir = tempfile_dir();
        let big = vec![0u8; (DISK_BYTES / 2) as usize + 1];
        let keys = [key("one"), key("two"), key("three")];
        for key in &keys {
            write_file(&path(&dir, key), MAGIC, key, &big).unwrap();
        }
        trim(&dir, &path(&dir, &keys[2]));
        assert!(path(&dir, &keys[2]).exists());
        let left = std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(
            left, 1,
            "two half-budget entries do not fit beside the newest"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lowered_styles_read_back_only_as_their_own_kind_and_size() {
        let dir = tempfile_dir();
        let key = key("export const a = 1;");
        let lowered = lowered_path(&dir, &key);
        write_file(&lowered, LOWERED_MAGIC, &key, b"{}").unwrap();
        let read = |path: &Path, magic| read_file(path, magic, &key, Some(LOWERED_BYTES));
        assert_eq!(read(&lowered, LOWERED_MAGIC).unwrap(), b"{}");
        assert!(
            read(&lowered, MAGIC).is_none(),
            "bytecode never reads as lowered styles"
        );
        let big = vec![b' '; LOWERED_BYTES + 1];
        write_file(&lowered, LOWERED_MAGIC, &key, &big).unwrap();
        assert!(read(&lowered, LOWERED_MAGIC).is_none());
        assert!(!lowered.exists(), "an oversized entry is removed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trimming_drops_lowered_styles_whose_bytecode_is_gone() {
        let dir = tempfile_dir();
        let (kept, gone) = (key("kept"), key("gone"));
        write_file(&path(&dir, &kept), MAGIC, &kept, b"bytecode").unwrap();
        for key in [&kept, &gone] {
            write_file(&lowered_path(&dir, key), LOWERED_MAGIC, key, b"{}").unwrap();
        }
        trim(&dir, &path(&dir, &kept));
        assert!(lowered_path(&dir, &kept).exists());
        assert!(!lowered_path(&dir, &gone).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trimming_drops_only_stale_staging_files() {
        let dir = tempfile_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let (fresh, stale) = (dir.join("a.qbc.1-0.tmp"), dir.join("b.qbc.1-1.tmp"));
        std::fs::write(&fresh, b"x").unwrap();
        std::fs::write(&stale, b"x").unwrap();
        let old = std::time::SystemTime::now() - STALE_STAGING * 2;
        let file = std::fs::File::options().append(true).open(&stale).unwrap();
        file.set_modified(old).unwrap();
        drop(file);
        trim(&dir, &dir.join("none.qbc"));
        assert!(fresh.exists(), "a live write keeps its staging file");
        assert!(!stale.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn tempfile_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lingxia-view-bytecode-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }
}
