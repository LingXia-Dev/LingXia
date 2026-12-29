//! A published release owns its plugin directories. The single app record
//! publishes them together, independently of live sessions' plugin updates.
use super::*;
use crate::lxapp::config::LxAppConfig;
use lingxia_error::Error;
use lingxia_update::PLUGIN_LOCK_FILE;

#[derive(Deserialize)]
struct Pin {
    requested: String,
    channel: Channel,
    version: String,
    sha256: String,
}

type Pins = BTreeMap<String, Pin>;
pub(crate) type Snapshot = BTreeMap<String, InstalledPluginRecord>;

fn parse(bytes: &[u8], config: &LxAppConfig) -> Result<Pins, Error> {
    let pins: Pins = serde_json::from_slice(bytes)?;
    let ids: BTreeSet<_> = config.plugins.values().map(|d| &d.lx_plugin_id).collect();
    if pins.is_empty() || ids.len() != pins.len() {
        return Err(Error::invalid_data("incomplete plugin lock"));
    }
    for decl in config.plugins.values() {
        let id = &decl.lx_plugin_id;
        let pin = pins
            .get(id)
            .ok_or_else(|| Error::invalid_data(format!("missing plugin lock for {id}")))?;
        let matches = Version::parse(&pin.version).is_ok_and(|v| {
            v.to_string() == pin.version
                && PluginVersionReq::parse(&pin.requested).is_ok_and(|req| req.matches(&v))
        });
        if !matches
            || pin.channel != Channel::Release
            || pin.version != decl.version
            || pin.sha256.len() != 64
            || !pin.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(Error::invalid_data(format!("invalid plugin lock for {id}")));
        }
    }
    Ok(pins)
}

// Keep borrowed directories alive, and remove only directories created by this
// attempt if a later plugin, cancellation or the database commit fails.
#[derive(Default)]
pub(crate) struct Prepared {
    pub(crate) records: Snapshot,
    created: Vec<PathBuf>,
    guards: Vec<CleanupProtection>,
}

impl Drop for Prepared {
    fn drop(&mut self) {
        for path in &self.created {
            let _ = fs::remove_dir_all(path);
        }
    }
}

struct PrivateArchive {
    path: PathBuf,
    _guard: CleanupProtection,
}
impl PrivateArchive {
    fn new(runtime: &Platform) -> Result<Self, Error> {
        let root = plugin_downloads_dir(runtime);
        fs::create_dir_all(&root)?;
        let path = root.join(format!("snapshot-{}.tar.zst", uuid::Uuid::new_v4()));
        let guard = protect_from_cleanup([path.clone(), path.with_extension("part")]);
        Ok(Self {
            path,
            _guard: guard,
        })
    }
}
impl Drop for PrivateArchive {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        let _ = fs::remove_file(self.path.with_extension("part"));
    }
}

impl Prepared {
    pub(crate) fn commit(mut self) {
        self.created.clear();
    }

    fn reuse(
        &mut self,
        installed: Option<&Snapshot>,
        id: &str,
        pin: &Pin,
        req: &PluginVersionReq,
        floor: &str,
    ) -> bool {
        let Some(record) = installed.and_then(|s| s.get(id)) else {
            return false;
        };
        let guard = protect_from_cleanup([PathBuf::from(&record.install_path)]);
        if record.channel != pin.channel
            || !record
                .checksum_sha256
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case(&pin.sha256))
            || !load_valid_installed_plugin(record, id, req)
                .is_some_and(|(_, m)| m.ensure_runtime_satisfies(floor).is_ok())
        {
            return false;
        }
        self.guards.push(guard);
        self.records.insert(id.to_owned(), record.clone());
        true
    }

    fn extract(
        &mut self,
        runtime: &Platform,
        key: &str,
        id: &str,
        pin: &Pin,
        floor: &str,
        path: &Path,
    ) -> Result<(), Error> {
        archive::verify_sha256(path, &pin.sha256)?;
        let (dir, manifest, guard) =
            atomic_extract_plugin_archive(runtime, key, id, &pin.version, None, path)?;
        self.created.push(dir.clone());
        self.guards.push(guard);
        manifest.ensure_runtime_satisfies(floor)?;
        self.records.insert(
            id.to_owned(),
            InstalledPluginRecord {
                version: SemanticVersion::from_version(
                    &Version::parse(&pin.version)
                        .map_err(|e| Error::invalid_data(e.to_string()))?,
                ),
                channel: pin.channel,
                install_path: dir.to_string_lossy().into_owned(),
                checksum_sha256: Some(pin.sha256.to_ascii_lowercase()),
                updated_at: now_secs(),
            },
        );
        Ok(())
    }
}

fn app_floor(config: &LxAppConfig) -> Result<&str, Error> {
    config
        .minRuntime
        .as_deref()
        .ok_or_else(|| Error::invalid_data("locked app missing minRuntime"))
}

/// A directory copied from a plugin build has no archive identity. Only
/// reuse a verified snapshot or the original bytes covered by the lock.
pub(crate) fn offline(
    runtime: &Platform,
    appid: &str,
    channel: Channel,
    bytes: &[u8],
    config: &LxAppConfig,
) -> Result<Prepared, Error> {
    if channel != Channel::Release {
        return Err(Error::invalid_data("release plugin lock on a draft"));
    }
    let pins = parse(bytes, config)?;
    let floor = app_floor(config)?;
    let key = lxapp_fingermark(appid, channel);
    let installed = metadata::get(appid, channel)?.and_then(|r| r.snapshot);
    let cached: Snapshot = metadata::plugins_get(&format!("{key}::builtin"))?
        .into_iter()
        .filter_map(|(id, state)| state.installed.map(|record| (id, record)))
        .collect();
    let mut prepared = Prepared::default();
    for (id, pin) in pins {
        let req = PluginVersionReq::parse(&pin.version)
            .map_err(|e| Error::invalid_data(e.to_string()))?;
        if prepared.reuse(installed.as_ref(), &id, &pin, &req, floor)
            || prepared.reuse(Some(&cached), &id, &pin, &req, floor)
        {
            continue;
        }
        let asset = format!("lxplugin/{id}/{}.lxplugin", pin.sha256.to_ascii_lowercase());
        let mut reader = runtime.read_asset(&asset).map_err(|_| {
            Error::not_found(format!(
                "missing verified plugin {id}@{}: bundle {asset}",
                pin.version
            ))
        })?;
        let archive = PrivateArchive::new(runtime)?;
        std::io::copy(&mut reader, &mut fs::File::create(&archive.path)?)?;
        prepared.extract(runtime, &key, &id, &pin, floor, &archive.path)?;
    }
    Ok(prepared)
}

pub(crate) async fn prepare(
    runtime: &Platform,
    appid: &str,
    channel: Channel,
    bytes: &[u8],
    config: &LxAppConfig,
) -> Result<Prepared, Error> {
    if channel != Channel::Release {
        return Err(Error::invalid_data("release plugin lock on a draft"));
    }
    let pins = parse(bytes, config)?;
    let floor = app_floor(config)?;
    let key = lxapp_fingermark(appid, channel);
    let installed = metadata::get(appid, channel)?.and_then(|r| r.snapshot);
    let mut prepared = Prepared::default();
    for (id, pin) in pins {
        let req = PluginVersionReq::parse(&pin.version)
            .map_err(|e| Error::invalid_data(e.to_string()))?;
        let (pkg, source) = check_plugin_update(appid, &id, &req, channel)
            .await?
            .ok_or_else(|| no_released_version(&id, &req))?;
        pkg.ensure_runtime_compatible(crate::SDK_RUNTIME_VERSION, &id)
            .map_err(needs_newer_runtime)?;
        if source != pin.channel
            || pkg.version != pin.version
            || !pkg.checksum_sha256.eq_ignore_ascii_case(&pin.sha256)
        {
            return Err(Error::invalid_data(format!(
                "release identity changed for {id}"
            )));
        }
        if prepared.reuse(installed.as_ref(), &id, &pin, &req, floor) {
            continue;
        }
        let archive = PrivateArchive::new(runtime)?;
        download_plugin_to(&archive.path, &id, &pkg).await?;
        prepared.extract(runtime, &key, &id, &pin, floor, &archive.path)?;
    }
    Ok(prepared)
}

pub(crate) fn open(
    root: &Path,
    config: &LxAppConfig,
    snapshot: Option<&Snapshot>,
) -> Result<Option<BTreeMap<String, LockedPlugin>>, Error> {
    let bytes = match fs::read(root.join(PLUGIN_LOCK_FILE)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && snapshot.is_none() => {
            return Ok(None);
        }
        Err(e) => return Err(e.into()),
    };
    open_bytes(&bytes, config, snapshot)
}

pub(crate) fn open_assets(
    runtime: &Platform,
    appid: &str,
    channel: Channel,
    config: &LxAppConfig,
) -> Result<Option<BTreeMap<String, LockedPlugin>>, Error> {
    let prefix = format!("{appid}/");
    for entry in runtime.asset_dir_iter(appid) {
        let mut entry = entry?;
        if entry.path.strip_prefix(&prefix).unwrap_or(&entry.path) != PLUGIN_LOCK_FILE {
            continue;
        }
        let mut bytes = Vec::new();
        entry.reader.read_to_end(&mut bytes)?;
        let prepared = offline(runtime, appid, channel, &bytes, config)?;
        let locked = open_bytes(&bytes, config, Some(&prepared.records))?;
        let key = format!("{}::builtin", lxapp_fingermark(appid, channel));
        metadata::change_plugins(&key, |records| {
            records.clear();
            for (id, record) in &prepared.records {
                records.entry(id.clone()).or_default().installed = Some(record.clone());
            }
        })?;
        prepared.commit();
        return Ok(locked);
    }
    Ok(None)
}

pub(crate) fn open_bytes(
    bytes: &[u8],
    config: &LxAppConfig,
    snapshot: Option<&Snapshot>,
) -> Result<Option<BTreeMap<String, LockedPlugin>>, Error> {
    let pins = parse(bytes, config)?;
    let snapshot = snapshot
        .filter(|s| s.len() == pins.len())
        .ok_or_else(|| Error::invalid_data("missing staged plugin set"))?;
    let mut locked = BTreeMap::new();
    for (id, pin) in pins {
        let req = PluginVersionReq::parse(&pin.version)
            .map_err(|e| Error::invalid_data(e.to_string()))?;
        let record = snapshot
            .get(&id)
            .filter(|r| {
                r.channel == pin.channel
                    && r.checksum_sha256
                        .as_deref()
                        .is_some_and(|d| d.eq_ignore_ascii_case(&pin.sha256))
            })
            .ok_or_else(|| {
                Error::invalid_data(format!("missing locked plugin {id}@{}", pin.version))
            })?;
        let (dir, manifest) = checked_installed_plugin(record, &id, &req)?;
        manifest.ensure_runtime_satisfies(app_floor(config)?)?;
        locked.insert(id.clone(), LockedPlugin::new(id, dir, manifest));
    }
    Ok(Some(locked))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn offline_pins_require_verified_bytes_and_abort_cleans_only_new_directories() {
        metadata::init_for_tests();
        let tmp = tempfile::tempdir().unwrap();
        let runtime = Platform::new(
            tmp.path().join("data").display().to_string(),
            tmp.path().join("cache").display().to_string(),
            "en-US".to_string(),
        )
        .unwrap();
        let appid = format!("offline-{}", uuid::Uuid::new_v4().simple());
        let config = LxAppConfig::from_value(
            json!({"appId":appid,"version":"1.0.0","minRuntime":crate::SDK_RUNTIME_VERSION,
            "pages":[{"name":"home","path":"pages/home/index"}],
            "plugins":{"pay":{"lxPluginId":"pay","version":"1.2.1"}}}),
        )
        .unwrap();
        let path = tmp.path().join("pay.lxplugin");
        let manifest =
            json!({"lxPluginId":"pay","version":"1.2.1","minRuntime":crate::SDK_RUNTIME_VERSION,"logic":false,"pages":[]}).to_string();
        let encoder =
            zstd::stream::write::Encoder::new(fs::File::create(&path).unwrap(), 0).unwrap();
        let mut builder = tar::Builder::new(encoder);
        let mut header = tar::Header::new_gnu();
        header.set_size(manifest.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(&mut header, "lxplugin.json", manifest.as_bytes())
            .unwrap();
        builder.into_inner().unwrap().finish().unwrap();
        let sha = archive::sha256_hex(&path).unwrap();
        let asset = format!("lxplugin/pay/{sha}.lxplugin");
        let lock=serde_json::to_vec(&json!({"pay":{"channel":"release","version":"1.2.1","requested":"^1.2.0","sha256":sha}})).unwrap();
        let prepare = || offline(&runtime, &appid, Channel::Release, &lock, &config);
        assert!(prepare().is_err());
        runtime.put_asset(asset.clone(), b"bad".to_vec());
        assert!(prepare().is_err());
        runtime.put_asset(asset.clone(), fs::read(path).unwrap());
        assert!(
            open_assets(&runtime, &appid, Channel::Release, &config)
                .unwrap()
                .is_none()
        );
        runtime.put_asset(format!("{appid}/{PLUGIN_LOCK_FILE}"), lock.clone());
        assert!(
            open_assets(&runtime, &appid, Channel::Release, &config)
                .unwrap()
                .is_some()
        );
        let cached = prepare().unwrap();
        assert!(cached.created.is_empty());
        drop(cached);
        metadata::plugins_remove_all_for_fingermark(&lxapp_fingermark(&appid, Channel::Release))
            .unwrap();
        let pending = prepare().unwrap();
        let dir = PathBuf::from(&pending.records["pay"].install_path);
        assert!(dir.is_dir());
        drop(pending);
        assert!(!dir.exists());
        let complete = prepare().unwrap();
        let dir = PathBuf::from(&complete.records["pay"].install_path);
        assert!(
            open_bytes(&lock, &config, Some(&complete.records))
                .unwrap()
                .is_some()
        );
        let file = dir.join("lxplugin.json");
        for floor in [None, Some("0.39.9"), Some("bad")] {
            let mut invalid: serde_json::Value = serde_json::from_str(&manifest).unwrap();
            invalid.as_object_mut().unwrap().remove("minRuntime");
            if let Some(value) = floor {
                invalid["minRuntime"] = value.into();
            }
            fs::write(&file, invalid.to_string()).unwrap();
            let error = open_bytes(&lock, &config, Some(&complete.records))
                .err()
                .unwrap();
            assert!(crate::error::is_app_incompatible(&error), "{error}");
        }
        fs::write(file, manifest).unwrap();
        let mut record = metadata::LxAppRecord::new(
            &appid,
            Channel::Release,
            SemanticVersion::from_version(&Version::parse("1.0.0").unwrap()),
            lxapp_fingermark(&appid, Channel::Release),
            tmp.path().display().to_string(),
            0,
        );
        record.snapshot = Some(complete.records.clone());
        metadata::upsert(&record).unwrap();
        complete.commit();
        runtime.put_asset(asset, b"bad".to_vec());
        let reused = prepare().unwrap();
        assert_eq!(
            Path::new(&reused.records["pay"].install_path),
            dir.as_path()
        );
        drop(reused);
        assert!(dir.is_dir());
    }

    #[test]
    fn pins_must_cover_the_manifest_and_match_the_original_requirement() {
        let config = LxAppConfig::from_value(json!({"appId":"shop","version":"1.0.0",
            "pages":[{"name":"home","path":"pages/home/index"}],
            "plugins":{"pay":{"lxPluginId":"pay","version":"1.2.1"}}}))
        .unwrap();
        let mut lock = json!({"pay":{"channel":"release","version":"1.2.1","requested":"^1.2.0","sha256":"a".repeat(64)}});
        let valid = |v: &Value| parse(&serde_json::to_vec(v).unwrap(), &config).is_ok();
        assert!(valid(&lock));
        assert!(!valid(&json!({})));
        for (key, value) in [
            ("requested", "^2.0.0"),
            ("version", "1.2.2"),
            ("channel", "draft"),
            ("sha256", "abc"),
        ] {
            let old = lock["pay"][key].take();
            lock["pay"][key] = json!(value);
            assert!(!valid(&lock));
            lock["pay"][key] = old;
        }
    }
}
