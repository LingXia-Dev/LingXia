//! The last embed build of each lxapp a host dev session builds, kept per project and
//! profile so a session whose inputs are unchanged seeds its build directory by copying.

use super::bundles::copy_dir_recursive;
use super::hash::{hash_tree, path_key, sha256_hex};
use crate::platform::BuildProfile;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const ENTRY: &str = "entry";
const RECORD: &str = "record.json";
const DIST: &str = "dist";
/// The build's records a seeded session plans hot swaps from: what its GPU pages compiled, and
/// what Logic bundled, which no swap brings.
const RECORDS: [&str; 2] = ["gpu", "logic"];
const LOCK: &str = "lock";
const RETIRED_PREFIX: &str = ".old-";

/// Renames a directory. On Windows a file just written or read in it can still be open for a
/// moment (the indexer, a virus scanner), which refuses the rename; it is retried briefly.
fn rename_settled(from: &Path, to: &Path) -> std::io::Result<()> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        match fs::rename(from, to) {
            Err(error)
                if cfg!(windows)
                    && error.kind() == std::io::ErrorKind::PermissionDenied
                    && std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            result => return result,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Record {
    inputs: String,
    dist: String,
}

/// `<project>/.lingxia/dev/embed/<profile>/<appId>/`: `entry/` holds `record.json`, `dist/` and
/// the build's `gpu-inputs.json` and `logic-inputs.json`.
/// An entry is replaced whole by a rename; readers hold the shared lock while they copy.
#[derive(Debug, Clone)]
pub(super) struct EmbedCache {
    dir: PathBuf,
}

impl EmbedCache {
    pub(super) fn new(project_root: &Path, profile: BuildProfile, app_id: &str) -> Self {
        let dir = project_root
            .join(".lingxia")
            .join("dev")
            .join("embed")
            .join(profile.as_str())
            .join(file_safe(app_id));
        Self { dir }
    }

    /// Copy the entry into `output`, with its inputs records beside it, when `bundle_dir` (whose
    /// tree hashes to `tree`) is still what it was built from. False when there is none, or
    /// the copy does not hash to what was recorded.
    pub(super) fn seed(&self, bundle_dir: &Path, tree: &str, output: &Path) -> Result<bool> {
        let lock = self.lock_file()?;
        lock.lock_shared()
            .with_context(|| format!("Failed to lock {}", self.dir.display()))?;
        let entry = self.dir.join(ENTRY);
        let Ok(text) = fs::read(entry.join(RECORD)) else {
            return Ok(false);
        };
        let Ok(record) = serde_json::from_slice::<Record>(&text) else {
            return Ok(false);
        };
        if record.inputs != embed_inputs(bundle_dir, tree, &entry.join(inputs_file("gpu"))) {
            return Ok(false);
        }
        let _ = fs::remove_dir_all(output);
        copy_dir_recursive(&entry.join(DIST), output)?;
        for kind in RECORDS {
            let beside = crate::lxapp::session_record(output, kind);
            match fs::copy(entry.join(inputs_file(kind)), &beside) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    let _ = fs::remove_file(&beside);
                }
                copied => {
                    copied?;
                }
            }
        }
        drop(lock);
        if hash_tree(output, &[])? == record.dist {
            return Ok(true);
        }
        let _ = fs::remove_dir_all(output);
        for kind in RECORDS {
            let _ = fs::remove_file(crate::lxapp::session_record(output, kind));
        }
        Ok(false)
    }

    /// Record `output`, built from `bundle_dir` (whose tree hashes to `tree`), and the inputs
    /// records beside it as this app's entry in place of the last one.
    pub(super) fn store(
        &self,
        bundle_dir: &Path,
        tree: &str,
        output: &Path,
        dist: &str,
    ) -> Result<()> {
        let inputs_record = crate::lxapp::session_inputs_record(output);
        let inputs = embed_inputs(bundle_dir, tree, &inputs_record);
        let inputs = inputs.as_str();
        fs::create_dir_all(&self.dir)
            .with_context(|| format!("Failed to create {}", self.dir.display()))?;
        let staging = self.dir.join(format!(".new-{}", unique()));
        let result = self.stage(&staging, inputs, output, dist).and_then(|()| {
            let lock = self.lock_file()?;
            lock.lock()
                .with_context(|| format!("Failed to lock {}", self.dir.display()))?;
            let entry = self.dir.join(ENTRY);
            if entry.exists() {
                rename_settled(
                    &entry,
                    &self.dir.join(format!("{RETIRED_PREFIX}{}", unique())),
                )?;
            }
            rename_settled(&staging, &entry)?;
            // No reader can reach a retired entry once the lock is ours.
            for retired in fs::read_dir(&self.dir)?.flatten() {
                if retired
                    .file_name()
                    .to_string_lossy()
                    .starts_with(RETIRED_PREFIX)
                {
                    let _ = fs::remove_dir_all(retired.path());
                }
            }
            Ok(())
        });
        let _ = fs::remove_dir_all(&staging);
        result.with_context(|| format!("Failed to record {}", self.dir.display()))
    }

    fn stage(&self, staging: &Path, inputs: &str, output: &Path, dist: &str) -> Result<()> {
        copy_dir_recursive(output, &staging.join(DIST))?;
        for kind in RECORDS {
            let beside = crate::lxapp::session_record(output, kind);
            if beside.is_file() {
                fs::copy(&beside, staging.join(inputs_file(kind)))?;
            }
        }
        let record = Record {
            inputs: inputs.to_string(),
            dist: dist.to_string(),
        };
        fs::write(staging.join(RECORD), serde_json::to_vec(&record)?)?;
        Ok(())
    }

    fn lock_file(&self) -> Result<fs::File> {
        fs::create_dir_all(&self.dir)
            .with_context(|| format!("Failed to create {}", self.dir.display()))?;
        let path = self.dir.join(LOCK);
        fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .with_context(|| format!("Failed to open {}", path.display()))
    }
}

fn inputs_file(kind: &str) -> String {
    format!("{kind}-inputs.json")
}

/// `tree` (the bundle tree and its linked packages) plus the files outside the bundle that the
/// build's GPU pages compiled from (`record`), the list the dev watcher follows.
fn embed_inputs(bundle_dir: &Path, tree: &str, record: &Path) -> String {
    let mut hasher = sha2::Sha256::new();
    hasher.update(tree.as_bytes());
    for file in external_inputs(bundle_dir, record) {
        hasher.update(path_key(&file).as_bytes());
        hasher.update([0]);
        match fs::read(&file) {
            Ok(data) => {
                hasher.update((data.len() as u64).to_le_bytes());
                hasher.update(&data);
            }
            Err(_) => hasher.update(b"missing"),
        }
        hasher.update([0]);
    }
    sha256_hex(&hasher.finalize())
}

fn external_inputs(bundle_dir: &Path, record: &Path) -> BTreeSet<PathBuf> {
    let root = bundle_dir
        .canonicalize()
        .unwrap_or_else(|_| bundle_dir.to_path_buf());
    let Ok(text) = fs::read(record) else {
        return BTreeSet::new();
    };
    let Ok(pages) = serde_json::from_slice::<BTreeMap<String, Vec<String>>>(&text) else {
        return BTreeSet::new();
    };
    pages
        .into_values()
        .flatten()
        .map(|file| {
            let path = bundle_dir.join(file);
            path.canonicalize().unwrap_or(path)
        })
        .filter(|path| !path.starts_with(&root))
        .collect()
}

fn unique() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!(
        "{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

fn file_safe(value: &str) -> String {
    value
        .chars()
        .map(|ch| match ch {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '.' | '_' | '-' => ch,
            _ => '_',
        })
        .collect()
}
