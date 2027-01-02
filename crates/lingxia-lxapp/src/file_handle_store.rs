//! Durable `FileHandle` records: one JSON file beside each lxapp's KV store, outside it so
//! `lx.storage.clear()` and its quota never reach them.

use std::collections::HashSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use lingxia_platform::Platform;
use lingxia_platform::traits::file_handle::FileHandleGrant;
use lingxia_platform::traits::prelude::*;
use serde::{Deserialize, Serialize};

use crate::lxapp::{LINGXIA_DIR, STORAGE_DIR, data_profile};
use crate::warn;

const STORE_EXTENSION: &str = "file-handles.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredRacy {
    /// Nanoseconds as a string: an `i128` does not survive a JSON number.
    pub modified_ns: String,
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredContent {
    pub stamp_version: String,
    pub digest: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredHandle {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
    pub grant: String,
    pub name: String,
    pub mime: String,
    pub last_used_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub racy: Option<StoredRacy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_content: Option<StoredContent>,
    /// The platform's name for the file, kept so a pick after a restart finds this handle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<String>,
}

#[derive(Deserialize)]
struct StoreFile {
    handles: Vec<StoredHandle>,
}

#[derive(Serialize)]
struct StoreFileRef<'a> {
    handles: &'a [StoredHandle],
}

/// The store of the app whose KV store is `storage_file`; `None` for an app without storage.
pub fn store_path(storage_file: &Path) -> Option<PathBuf> {
    (!storage_file.as_os_str().is_empty()).then(|| storage_file.with_extension(STORE_EXTENSION))
}

/// Records in `path`; a missing store is empty. One that does not parse is moved aside and fails
/// `InvalidData`: its grants are unknown, so nothing may be released on its account.
pub fn load(path: &Path) -> io::Result<Vec<StoredHandle>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    serde_json::from_slice::<StoreFile>(&bytes)
        .map(|file| file.handles)
        .map_err(|err| {
            let mut aside = path.as_os_str().to_owned();
            aside.push(".unreadable");
            let _ = fs::rename(path, PathBuf::from(aside));
            warn!(
                "file handle store {} unreadable, set aside: {}",
                path.display(),
                err
            );
            io::Error::new(io::ErrorKind::InvalidData, err)
        })
}

/// Replaces the store atomically; an empty list removes it.
pub fn save(path: &Path, handles: &[StoredHandle]) -> io::Result<()> {
    if handles.is_empty() {
        return match fs::remove_file(path) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        };
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let bytes = serde_json::to_vec(&StoreFileRef { handles })?;
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
    }
    fs::rename(&tmp, path)
}

/// Every store on this host: the default storage dir and the live test profiles.
pub fn host_store_paths(app_data_dir: &Path) -> Vec<PathBuf> {
    let dir = app_data_dir.join(LINGXIA_DIR).join(STORAGE_DIR);
    let suffix = format!(".{STORE_EXTENSION}");
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(&suffix))
        })
        .collect();
    for storage_file in data_profile::live_storage_files() {
        if let Some(path) = store_path(&storage_file).filter(|p| p.exists())
            && !paths.contains(&path)
        {
            paths.push(path);
        }
    }
    paths
}

static INVALIDATE_OBSERVER: OnceLock<fn(&Path)> = OnceLock::new();

/// Called with a store path whose file changed behind the in-memory cache (uninstall, a data
/// profile entered, left, restored or removed).
pub fn set_invalidate_observer(observer: fn(&Path)) {
    let _ = INVALIDATE_OBSERVER.set(observer);
}

pub(crate) fn invalidate(path: &Path) {
    if let Some(observer) = INVALIDATE_OBSERVER.get() {
        observer(path);
    }
}

/// Forgets every handle of the app whose KV store is `storage_file`, then releases the grants no
/// other store names: the OS grant belongs to the host, not to one lxapp.
pub(crate) fn forget_all(platform: &Arc<Platform>, storage_file: &Path) {
    let Some(path) = store_path(storage_file) else {
        return;
    };
    let orphaned = forget_store(&path, &host_store_paths(&platform.app_data_dir()));
    if orphaned.is_empty() {
        return;
    }
    let platform = platform.clone();
    crate::executor::spawn(async move {
        for grant in orphaned {
            if let Err(err) = platform.release_file_handle(&grant).await {
                warn!("release file handle grant failed: {}", err.code());
            }
        }
    });
}

/// Removes the store at `path`; returns its grants that no other of `host_stores` names, none when
/// any store is unreadable.
fn forget_store(path: &Path, host_stores: &[PathBuf]) -> Vec<FileHandleGrant> {
    let records = load(path).unwrap_or_default();
    let _ = fs::remove_file(path);
    invalidate(path);
    let mut kept: HashSet<String> = HashSet::new();
    for other in host_stores.iter().filter(|other| other.as_path() != path) {
        match load(other) {
            Ok(records) => kept.extend(records.into_iter().map(|record| record.grant)),
            Err(_) => return Vec::new(),
        }
    }
    let orphaned: HashSet<String> = records
        .into_iter()
        .map(|record| record.grant)
        .filter(|grant| !kept.contains(grant))
        .collect();
    orphaned.into_iter().map(FileHandleGrant).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &str) -> StoredHandle {
        StoredHandle {
            id: id.to_string(),
            plugin: None,
            grant: format!("/docs/{id}.md"),
            name: format!("{id}.md"),
            mime: "text/markdown".to_string(),
            last_used_ms: 1,
            racy: Some(StoredRacy {
                modified_ns: i128::MAX.to_string(),
                digest: "ab".to_string(),
            }),
            last_content: None,
            identity: Some(format!("doc:{id}")),
        }
    }

    #[test]
    fn a_store_round_trips_beside_its_kv_file_and_empties_to_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = store_path(&dir.path().join("abc.redb")).unwrap();
        assert_eq!(path, dir.path().join("abc.file-handles.json"));
        assert!(store_path(Path::new("")).is_none());

        save(&path, &[record("a"), record("b")]).unwrap();
        assert_eq!(load(&path).unwrap(), vec![record("a"), record("b")]);

        save(&path, &[]).unwrap();
        assert!(!path.exists());
        assert!(load(&path).unwrap().is_empty());
    }

    #[test]
    fn forgetting_a_store_releases_only_grants_no_other_store_names() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("a.file-handles.json");
        let other = dir.path().join("b.file-handles.json");
        save(&gone, &[record("shared"), record("own")]).unwrap();
        save(&other, &[record("shared")]).unwrap();

        let released = forget_store(&gone, &[gone.clone(), other.clone()]);

        assert_eq!(released, vec![FileHandleGrant("/docs/own.md".to_string())]);
        assert!(!gone.exists());
        assert_eq!(load(&other).unwrap(), vec![record("shared")]);
    }

    #[test]
    fn an_unparsable_store_is_set_aside_and_blocks_releases() {
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("bad.file-handles.json");
        let gone = dir.path().join("a.file-handles.json");
        fs::write(&bad, b"{not json").unwrap();
        save(&gone, &[record("own")]).unwrap();

        assert!(forget_store(&gone, &[gone.clone(), bad.clone()]).is_empty());
        assert!(!bad.exists());
        assert!(dir.path().join("bad.file-handles.json.unreadable").exists());
        assert!(
            load(&bad).unwrap().is_empty(),
            "a fresh store starts once the bad one is aside"
        );
    }

    #[test]
    fn host_stores_are_the_storage_dir_json_files() {
        let dir = tempfile::tempdir().unwrap();
        let storage = dir.path().join(LINGXIA_DIR).join(STORAGE_DIR);
        fs::create_dir_all(&storage).unwrap();
        fs::write(storage.join("abc.redb"), b"").unwrap();
        save(&storage.join("abc.file-handles.json"), &[record("a")]).unwrap();
        assert_eq!(
            host_store_paths(dir.path()),
            vec![storage.join("abc.file-handles.json")]
        );
    }
}
