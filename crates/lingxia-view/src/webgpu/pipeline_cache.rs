//! Pipeline caches kept across page opens where the backend has them (Vulkan): one file per app
//! and adapter, read when a page device opens and written off the page thread.
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

static DIR: OnceLock<PathBuf> = OnceLock::new();

const MAGIC: &[u8; 8] = b"LXPLC001";
const HEADER: usize = MAGIC.len() + 32;
/// One file's most. A cache that outgrows it starts over from what the next pages build.
const FILE_CAP: usize = 8 << 20;
/// The directory's most; the least recently written files go first.
const DIR_CAP: u64 = 32 << 20;

/// Keep pipeline caches under `dir`; the first call wins. Without one nothing persists.
pub fn set_pipeline_cache_dir(dir: PathBuf) {
    let _ = DIR.set(dir);
}

/// A page device's pipeline cache and the file it came from.
pub(crate) struct Persisted {
    cache: wgpu::PipelineCache,
    path: PathBuf,
    state: Mutex<Saves>,
}

#[derive(Default)]
struct Saves {
    /// The hash of the bytes on disk: an unchanged cache is not written again.
    written: [u8; 32],
    saving: bool,
    /// Pipelines built since the saver last read the cache.
    pending: bool,
}

/// The device's cache, seeded from the app's file; `None` where the backend keeps none.
pub(crate) fn open(
    device: &wgpu::Device,
    adapter: &wgpu::AdapterInfo,
    app: Option<&str>,
) -> Option<Arc<Persisted>> {
    let dir = DIR.get()?;
    if !device.features().contains(wgpu::Features::PIPELINE_CACHE) {
        return None;
    }
    let path = dir.join(file_name(&wgpu::util::pipeline_cache_key(adapter)?, app));
    let data = read(&path);
    super::ring::trace(format_args!(
        "pipeline cache: {} bytes read",
        data.as_ref().map_or(0, Vec::len)
    ));
    // SAFETY: the data is what `get_data` returned on an adapter with this file's key, checked
    // whole by its hash; with `fallback` wgpu ignores what its own header check refuses.
    let cache = unsafe {
        device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
            label: Some("LingXia pipelines"),
            data: data.as_deref(),
            fallback: true,
        })
    };
    Some(Arc::new(Persisted {
        cache,
        path,
        state: Mutex::new(Saves {
            written: data.map_or([0; 32], |data| Sha256::digest(&data).into()),
            ..Default::default()
        }),
    }))
}

impl Persisted {
    pub(crate) fn cache(&self) -> &wgpu::PipelineCache {
        &self.cache
    }

    /// Pipelines were built: read the cache now, while the device surely lives (a page may
    /// destroy it at any time after), and write it off the calling thread.
    pub(crate) fn built(self: &Arc<Self>) {
        let mut saves = self.state.lock().unwrap_or_else(|p| p.into_inner());
        saves.pending = true;
        if saves.saving {
            return;
        }
        saves.saving = true;
        drop(saves);
        let this = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("view-pipelines".into())
            .spawn(move || this.save_while_pending());
        if spawned.is_err() {
            self.state.lock().unwrap_or_else(|p| p.into_inner()).saving = false;
        }
    }

    /// One saver at a time; pipelines built while it writes send it round again.
    fn save_while_pending(&self) {
        loop {
            {
                let mut saves = self.state.lock().unwrap_or_else(|p| p.into_inner());
                if !saves.pending {
                    saves.saving = false;
                    return;
                }
                saves.pending = false;
            }
            let Some(data) = self.cache.get_data() else {
                super::ring::trace(format_args!("pipeline cache: no data"));
                continue;
            };
            let hash: [u8; 32] = Sha256::digest(&data).into();
            let written = self.state.lock().unwrap_or_else(|p| p.into_inner()).written;
            super::ring::trace(format_args!(
                "pipeline cache: {} bytes, {}",
                data.len(),
                if hash == written {
                    "unchanged"
                } else {
                    "changed"
                }
            ));
            if hash == written {
                continue;
            }
            let written = if data.len() > FILE_CAP {
                let _ = std::fs::remove_file(&self.path);
                [0; 32]
            } else if write(&self.path, &data).is_ok() {
                if let Some(dir) = self.path.parent() {
                    trim(dir, &self.path);
                }
                hash
            } else {
                continue;
            };
            self.state.lock().unwrap_or_else(|p| p.into_inner()).written = written;
        }
    }
}

pub(crate) fn file_name(key: &str, app: Option<&str>) -> String {
    let app = Sha256::digest(app.unwrap_or("").as_bytes());
    let app: String = app[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!("{app}-{key}.bin")
}

/// The file's blob, or `None` for a missing, foreign, oversized or damaged file, which goes.
fn read(path: &Path) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    let good = bytes.len() > HEADER
        && bytes.len() - HEADER <= FILE_CAP
        && &bytes[..MAGIC.len()] == MAGIC
        && bytes[MAGIC.len()..HEADER] == Sha256::digest(&bytes[HEADER..])[..];
    if !good {
        log::warn!(target: "lingxia_view", "VIEW_CANVAS: a damaged pipeline cache was dropped");
        let _ = std::fs::remove_file(path);
        return None;
    }
    Some(bytes[HEADER..].to_vec())
}

/// Publishes by rename, so a reader never sees a partial file.
fn write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let staged = path.with_extension(format!("tmp{}", std::process::id()));
    let mut bytes = Vec::with_capacity(HEADER + data.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&Sha256::digest(data));
    bytes.extend_from_slice(data);
    std::fs::write(&staged, &bytes)?;
    std::fs::rename(&staged, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&staged);
    })
}

fn trim(dir: &Path, keep: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            Some((meta.modified().ok()?, meta.len(), entry.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|(_, len, _)| len).sum();
    files.sort();
    for (_, len, path) in files {
        if total <= DIR_CAP {
            break;
        }
        if path != keep && std::fs::remove_file(&path).is_ok() {
            total -= len;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lingxia-view-pipelines-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("cache.bin")
    }

    #[test]
    fn a_written_blob_reads_back_whole() {
        let path = temp("roundtrip");
        write(&path, b"pipelines").unwrap();
        assert_eq!(read(&path).as_deref(), Some(&b"pipelines"[..]));
    }

    #[test]
    fn a_damaged_or_foreign_file_is_a_miss_and_goes() {
        let path = temp("damaged");
        for bytes in [
            b"garbage".to_vec(),
            [MAGIC.as_slice(), &[0; 32], b"body"].concat(),
            Vec::new(),
        ] {
            std::fs::write(&path, &bytes).unwrap();
            assert_eq!(read(&path), None);
            assert!(!path.exists(), "the bad file is removed");
        }
        write(&path, b"pipelines").unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(read(&path), None, "a flipped body byte fails the hash");
    }

    #[test]
    fn trimming_keeps_the_newest_file() {
        let path = temp("trim");
        let dir = path.parent().unwrap();
        let big = vec![0u8; (DIR_CAP / 3 + 1) as usize];
        for name in ["a", "b", "c", "d"] {
            std::fs::write(dir.join(name), &big).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        trim(dir, &dir.join("d"));
        assert!(dir.join("d").exists() && !dir.join("a").exists());
    }
}
