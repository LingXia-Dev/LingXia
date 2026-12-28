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

pub(crate) async fn prepare(
    runtime: &Platform,
    appid: &str,
    channel: Channel,
    archive_path: &Path,
    config: &LxAppConfig,
) -> Result<Option<(Snapshot, Vec<CleanupProtection>)>, Error> {
    if channel != Channel::Release || config.plugins.is_empty() {
        return Ok(None);
    }
    let bytes = match archive::read_entry_from_tar_zst(archive_path, PLUGIN_LOCK_FILE) {
        Ok(bytes) => bytes,
        Err(e) if e.code() == lingxia_error::code::NOT_FOUND => return Ok(None),
        Err(e) => return Err(e),
    };
    let pins = parse(&bytes, config)?;
    let floor = config
        .minRuntime
        .as_deref()
        .ok_or_else(|| Error::invalid_data("locked app missing minRuntime"))?;
    let key = lxapp_fingermark(appid, channel);
    let mut snapshot = Snapshot::new();
    let mut guards = Vec::new();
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
        let path = download_plugin_archive(runtime, &id, &pkg).await?;
        let _archive = protect_from_cleanup([path.clone()]);
        archive::verify_sha256(&path, &pin.sha256)?;
        let (dir, manifest, guard) =
            atomic_extract_plugin_archive(runtime, &key, &id, &pin.version, Some(&req), &path)?;
        guards.push(guard);
        manifest.ensure_runtime_satisfies(floor)?;
        snapshot.insert(
            id,
            InstalledPluginRecord {
                version: SemanticVersion::from_version(
                    &Version::parse(&pin.version)
                        .map_err(|e| Error::invalid_data(e.to_string()))?,
                ),
                channel: source,
                install_path: dir.to_string_lossy().into_owned(),
                checksum_sha256: Some(pin.sha256),
                updated_at: now_secs(),
            },
        );
    }
    Ok(Some((snapshot, guards)))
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
    let pins = parse(&bytes, config)?;
    let snapshot = snapshot
        .filter(|s| s.len() == pins.len())
        .ok_or_else(|| Error::invalid_data("missing staged plugin set"))?;
    let mut locked = BTreeMap::new();
    for (id, pin) in pins {
        let req = PluginVersionReq::parse(&pin.version)
            .map_err(|e| Error::invalid_data(e.to_string()))?;
        let (dir, manifest) = snapshot
            .get(&id)
            .filter(|r| {
                r.channel == pin.channel
                    && r.checksum_sha256.as_deref() == Some(pin.sha256.as_str())
            })
            .and_then(|record| load_valid_installed_plugin(record, &id, &req))
            .ok_or_else(|| {
                Error::invalid_data(format!("missing locked plugin {id}@{}", pin.version))
            })?;
        locked.insert(id.clone(), LockedPlugin::new(id, dir, manifest));
    }
    Ok(Some(locked))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
