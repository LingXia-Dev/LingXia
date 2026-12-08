//! Tells a real source edit from an event on a file whose contents did not change.
//!
//! macOS reports the build's clone of a source (`fs::copy` → `fclonefileat`) as an event on
//! the source, carrying the flags of the file's earlier history. Each build would then look
//! like an edit of every file it copies. Other platforms keep every event.

use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
}

#[derive(Default)]
struct Seen {
    stamp: Option<Stamp>,
    digest: Option<[u8; 32]>,
}

pub(super) struct SourceStamps {
    enabled: bool,
    files: HashMap<PathBuf, Seen>,
}

impl SourceStamps {
    pub(super) fn new() -> Self {
        Self::with_enabled(cfg!(target_os = "macos"))
    }

    pub(super) fn with_enabled(enabled: bool) -> Self {
        Self {
            enabled,
            files: HashMap::new(),
        }
    }

    /// Records each file under `root` that `skip` keeps, so the first event on it after the
    /// session's build is judged too.
    pub(super) fn seed(&mut self, root: &Path, skip: impl Fn(&Path) -> bool) {
        if !self.enabled {
            return;
        }
        let mut pending = vec![root.to_path_buf()];
        while let Some(path) = pending.pop() {
            if skip(&path) {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.is_dir() {
                if let Ok(entries) = fs::read_dir(&path) {
                    pending.extend(entries.flatten().map(|entry| entry.path()));
                }
            } else if meta.is_file() {
                self.files.insert(
                    path,
                    Seen {
                        stamp: Some(stamp(&meta)),
                        digest: None,
                    },
                );
            }
        }
    }

    /// Whether an event on `path` may be an edit. A file whose size and modification time,
    /// or else whose contents, match what was last seen is not; anything that is not a
    /// readable file (a directory, a removal) always may be.
    pub(super) fn changed(&mut self, path: &Path) -> bool {
        if !self.enabled {
            return true;
        }
        let Ok(meta) = fs::metadata(path) else {
            self.files.remove(path);
            return true;
        };
        if !meta.is_file() {
            return true;
        }
        let now = stamp(&meta);
        let seen = self.files.entry(path.to_path_buf()).or_default();
        if seen.stamp.as_ref() == Some(&now) {
            return false;
        }
        seen.stamp = Some(now);
        let Ok(bytes) = fs::read(path) else {
            seen.digest = None;
            return true;
        };
        let digest: [u8; 32] = Sha256::digest(&bytes).into();
        let same = seen.digest == Some(digest);
        seen.digest = Some(digest);
        // A file first seen without its contents (seeded, or new) counts as changed once.
        !same
    }
}

fn stamp(meta: &fs::Metadata) -> Stamp {
    Stamp {
        len: meta.len(),
        modified: meta.modified().ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn bump_mtime(path: &Path) {
        let file = fs::File::options().write(true).open(path).unwrap();
        let later = fs::metadata(path).unwrap().modified().unwrap() + Duration::from_secs(5);
        file.set_modified(later).unwrap();
    }

    #[test]
    fn only_a_change_of_contents_is_an_edit_once_seeded() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let page = root.join("pages/home/index.json");
        fs::create_dir_all(page.parent().unwrap()).unwrap();
        fs::write(&page, "{}").unwrap();
        let mut stamps = SourceStamps::with_enabled(true);
        stamps.seed(root, |_| false);

        // The build reads or clones it: size and time are unchanged.
        let copy = root.join("copy.json");
        fs::copy(&page, &copy).unwrap();
        assert!(
            !stamps.changed(&page),
            "a file the build only read is not an edit"
        );

        // A save with new contents is.
        fs::write(&page, r#"{"a":1}"#).unwrap();
        bump_mtime(&page);
        assert!(stamps.changed(&page));
        assert!(
            !stamps.changed(&page),
            "the same event again is not a second edit"
        );

        // A save of the same contents with a new time is not.
        bump_mtime(&page);
        assert!(!stamps.changed(&page));

        // Removal, a directory, and a file the walk did not see are each an edit.
        let fresh = root.join("pages/home/index.tsx");
        fs::write(&fresh, "export {}").unwrap();
        assert!(stamps.changed(&fresh));
        assert!(stamps.changed(&root.join("pages")));
        fs::remove_file(&page).unwrap();
        assert!(stamps.changed(&page));
    }

    #[test]
    fn seeding_skips_what_the_watcher_ignores() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let module = root.join("node_modules/x/index.js");
        fs::create_dir_all(module.parent().unwrap()).unwrap();
        fs::write(&module, "1").unwrap();
        let mut stamps = SourceStamps::with_enabled(true);
        stamps.seed(root, |path| path.ends_with("node_modules"));
        assert!(stamps.changed(&module), "an unseeded file counts once");
    }

    #[test]
    fn a_disabled_gate_passes_every_event() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("a.ts");
        fs::write(&file, "1").unwrap();
        let mut stamps = SourceStamps::with_enabled(false);
        stamps.seed(temp.path(), |_| false);
        assert!(stamps.changed(&file));
        assert!(stamps.changed(&file));
    }

    /// The case the gate exists for, on the real watcher: cloning a source is not an edit.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_build_cloning_a_source_is_not_an_edit_on_macos() {
        use notify::{RecommendedWatcher, RecursiveMode, Watcher};
        use std::sync::mpsc;

        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        let page = src.join("index.json");
        fs::write(&page, "{}").unwrap();
        let out = root.join("out");
        fs::create_dir_all(&out).unwrap();
        std::thread::sleep(Duration::from_millis(300));

        let (tx, rx) = mpsc::channel();
        let mut watcher = RecommendedWatcher::new(tx, notify::Config::default()).unwrap();
        watcher.watch(&src, RecursiveMode::Recursive).unwrap();
        let mut stamps = SourceStamps::with_enabled(true);
        stamps.seed(&src, |_| false);
        std::thread::sleep(Duration::from_millis(300));

        fs::copy(&page, out.join("index.json")).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            if let Ok(Ok(event)) = rx.recv_timeout(Duration::from_millis(100)) {
                for path in event.paths.iter().filter(|path| path.starts_with(&src)) {
                    assert!(
                        !stamps.changed(path),
                        "{event:?} on a cloned source counted as an edit"
                    );
                }
            }
        }

        fs::write(&page, r#"{"a":1}"#).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut seen = false;
        while !seen && std::time::Instant::now() < deadline {
            if let Ok(Ok(event)) = rx.recv_timeout(Duration::from_millis(100)) {
                seen = event
                    .paths
                    .iter()
                    .any(|path| *path == page && stamps.changed(path));
            }
        }
        assert!(seen, "a real save is still an edit");
    }
}
