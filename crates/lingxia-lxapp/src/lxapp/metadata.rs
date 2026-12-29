use lingxia_update::{Channel, SemanticVersion};
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use super::version::Version;

const INSTALLED_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("installed");
const DOWNLOADED_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("downloaded");
const PLUGINS_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("plugins");
const REGISTRY_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("registry");
const APP_DISPLAY_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("app_display");

static DATABASE: OnceLock<Arc<Database>> = OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct LxAppRecord {
    pub lxappid: String,
    pub release_type: Channel,
    pub version: SemanticVersion,
    pub fingermark: String,
    pub install_path: String,
    pub last_open_at: i64,
    /// SHA-256 of the package that produced this install. Absent on bundled
    /// first-installs that never went through OTA.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checksum_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<crate::plugin::snapshot::Snapshot>,
    #[serde(default)]
    started: bool,
    /// A lost trial is still the authority for its release digest.
    #[serde(default)]
    pub(crate) missing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    failed: Option<SemanticVersion>,
}

impl LxAppRecord {
    pub fn new(
        lxappid: &str,
        release_type: Channel,
        version: SemanticVersion,
        fingermark: String,
        install_path: String,
        last_open_at: i64,
    ) -> Self {
        Self {
            lxappid: lxappid.to_string(),
            release_type,
            version,
            fingermark,
            install_path,
            last_open_at,
            checksum_sha256: None,
            snapshot: None,
            started: false,
            missing: false,
            failed: None,
        }
    }

    pub(crate) fn high_water(&self) -> &SemanticVersion {
        self.failed
            .as_ref()
            .unwrap_or(&self.version)
            .max(&self.version)
    }

    pub(crate) fn accepts(&self, version: &SemanticVersion, checksum: Option<&str>) -> bool {
        if self.missing && version == &self.version {
            return self
                .checksum_sha256
                .as_deref()
                .zip(checksum)
                .is_some_and(|(old, new)| !old.is_empty() && old.eq_ignore_ascii_case(new));
        }
        version.should_replace(
            self.release_type,
            checksum,
            self.high_water(),
            self.checksum_sha256.as_deref(),
        )
    }

    pub(crate) fn needs_forward_repair(&self) -> bool {
        self.quarantined() || self.started
    }

    pub(crate) fn quarantined(&self) -> bool {
        self.failed.as_ref() == Some(&self.version)
    }

    pub(crate) fn refuses_release(&self, version: &str, checksum: &str) -> bool {
        let Ok(version) = Version::parse(version) else {
            return true;
        };
        let version = SemanticVersion::from_version(&version);
        self.failed
            .as_ref()
            .is_some_and(|failed| &version <= failed)
            || (self.missing && !self.accepts(&version, Some(checksum)))
    }

    pub fn version_string(&self) -> String {
        self.version.to_version_string()
    }
}

pub(crate) fn init(db_path: PathBuf) -> Result<(), lingxia_error::Error> {
    if DATABASE.get().is_some() {
        return Ok(());
    }

    if let Some(parent) = db_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let db = if db_path.exists() {
        Database::open(&db_path).map_err(|e| metadata_error("open database", e))?
    } else {
        Database::create(&db_path).map_err(|e| metadata_error("create database", e))?
    };

    let write_txn = db
        .begin_write()
        .map_err(|e| metadata_error("begin write transaction", e))?;
    {
        let _installed = write_txn
            .open_table(INSTALLED_TABLE)
            .map_err(|e| metadata_error("open installed table", e))?;
        let _downloaded = write_txn
            .open_table(DOWNLOADED_TABLE)
            .map_err(|e| metadata_error("open downloaded table", e))?;
        let _plugins = write_txn
            .open_table(PLUGINS_TABLE)
            .map_err(|e| metadata_error("open plugins table", e))?;
        let _registry = write_txn
            .open_table(REGISTRY_TABLE)
            .map_err(|e| metadata_error("open registry table", e))?;
        let _app_display = write_txn
            .open_table(APP_DISPLAY_TABLE)
            .map_err(|e| metadata_error("open app display table", e))?;
    }
    write_txn
        .commit()
        .map_err(|e| metadata_error("commit table creation", e))?;

    let _ = DATABASE.set(Arc::new(db));
    Ok(())
}

pub(crate) fn get(
    lxappid: &str,
    release_type: Channel,
) -> Result<Option<LxAppRecord>, lingxia_error::Error> {
    read_install(lxappid, release_type, false)
}

/// A missing trial still pins the version and digest for a repair.
pub(crate) fn update_baseline(
    appid: &str,
    channel: Channel,
) -> Result<Option<LxAppRecord>, lingxia_error::Error> {
    read_install(appid, channel, true)
}

fn read_install(
    lxappid: &str,
    release_type: Channel,
    include_missing: bool,
) -> Result<Option<LxAppRecord>, lingxia_error::Error> {
    let key = key_for(lxappid, release_type);
    let db = database()?;
    let txn = db
        .begin_read()
        .map_err(|e| metadata_error("begin read transaction", e))?;
    let table = txn
        .open_table(INSTALLED_TABLE)
        .map_err(|e| metadata_error("open installed table", e))?;
    for slot in [format!("{key}::trial"), key] {
        if let Some(value) = table
            .get(slot.as_str())
            .map_err(|e| metadata_error("read install", e))?
        {
            let record: LxAppRecord = serde_json::from_slice(value.value())?;
            if include_missing || !record.missing || record.started {
                return Ok(Some(record));
            }
        }
    }
    Ok(None)
}

/// Missing bytes can be downloaded again. Only a trial that never ran can yield to the primary.
pub(crate) fn recover_missing_trial(
    appid: &str,
    channel: Channel,
) -> Result<Option<LxAppRecord>, lingxia_error::Error> {
    let Some(record) = get(appid, channel)? else {
        return Ok(None);
    };
    let dir = std::path::Path::new(&record.install_path);
    if channel == Channel::Release
        && !record.missing
        && !record.quarantined()
        && !dir.join("lxapp.json").try_exists()?
    {
        change(appid, channel, Change::Missing(dir))?;
        return get(appid, channel);
    }
    Ok(Some(record))
}

// The primary stays in place until the trial renders.
// Both slots are install records, so the orphan sweep protects both sets.
enum Change<'a> {
    Install(&'a LxAppRecord, Option<&'a PendingUpdateRecord>),
    Touch(i64),
    Started(&'a std::path::Path),
    Ready(&'a std::path::Path),
    Failed(&'a std::path::Path),
    Missing(&'a std::path::Path),
}

fn change(appid: &str, channel: Channel, change: Change<'_>) -> Result<(), lingxia_error::Error> {
    let key = key_for(appid, channel);
    let trial = format!("{key}::trial");
    let db = database()?;
    let txn = db
        .begin_write()
        .map_err(|e| metadata_error("begin install", e))?;
    {
        let mut table = txn
            .open_table(INSTALLED_TABLE)
            .map_err(|e| metadata_error("open installs", e))?;
        let read = |slot: &str| -> Result<Option<LxAppRecord>, lingxia_error::Error> {
            table
                .get(slot)
                .map_err(|e| metadata_error("read install", e))?
                .map(|v| serde_json::from_slice(v.value()).map_err(Into::into))
                .transpose()
        };
        let candidate = read(&trial)?;
        let mut pending = candidate.is_some();
        let previous = read(&key)?;
        let current = candidate.or_else(|| previous.clone());
        let next = match change {
            Change::Install(new, staged) => {
                if let Some(expected) = staged {
                    let mut downloads = txn
                        .open_table(DOWNLOADED_TABLE)
                        .map_err(|e| metadata_error("open pending installs", e))?;
                    // A mismatched candidate aborts this entire write transaction.
                    let bytes = downloads
                        .remove(key.as_str())
                        .map_err(|e| metadata_error("consume pending install", e))?
                        .ok_or_else(|| {
                            lingxia_error::Error::invalid_data("staged install was cancelled")
                        })?;
                    if &serde_json::from_slice::<PendingUpdateRecord>(bytes.value())? != expected
                        || expected.version != new.version
                    {
                        return Err(lingxia_error::Error::invalid_data(
                            "staged install was superseded",
                        ));
                    }
                }
                pending = channel == Channel::Release && new.checksum_sha256.is_some();
                if pending
                    && let Some(old) = &current
                    && !old.accepts(&new.version, new.checksum_sha256.as_deref())
                {
                    return Err(lingxia_error::Error::invalid_data(
                        "release already activated or quarantined",
                    ));
                }
                let mut next = new.clone();
                if !pending && channel == Channel::Release {
                    next.failed = current
                        .as_ref()
                        .and_then(|r| r.failed.clone())
                        .filter(|failed| failed > &new.version);
                }
                // A prior trial may already have written user data.
                next.started = pending && current.is_some_and(|old| old.started);
                next
            }
            event => {
                let Some(mut record) = current else {
                    return Ok(());
                };
                match event {
                    Change::Missing(dir)
                        if pending && dir == std::path::Path::new(&record.install_path) =>
                    {
                        record.missing = true;
                    }
                    _ if record.missing => return Ok(()),
                    Change::Touch(ts) => record.last_open_at = ts,
                    Change::Started(dir)
                        if pending
                            && !record.started
                            && dir == std::path::Path::new(&record.install_path) =>
                    {
                        record.started = true
                    }
                    Change::Ready(dir)
                        if pending
                            && record.started
                            && dir == std::path::Path::new(&record.install_path) =>
                    {
                        record.started = false;
                        pending = false;
                    }
                    Change::Failed(dir)
                        if pending
                            && !record.started
                            && dir == std::path::Path::new(&record.install_path) =>
                    {
                        if let Some(mut primary) = previous.filter(|r| !r.quarantined()) {
                            primary.failed = Some(record.version);
                            record = primary;
                            pending = false;
                        } else {
                            // Keep a failed first install out of the primary slot.
                            record.failed = Some(record.version.clone());
                        }
                    }
                    _ => return Ok(()),
                }
                record
            }
        };
        if !pending {
            table
                .remove(trial.as_str())
                .map_err(|e| metadata_error("clear trial", e))?;
        }
        let slot = if pending { &trial } else { &key };
        let bytes = serde_json::to_vec(&next)?;
        table
            .insert(slot.as_str(), bytes.as_slice())
            .map_err(|e| metadata_error("write install", e))?;
    }
    txn.commit()
        .map_err(|e| metadata_error("commit install", e))?;
    Ok(())
}

pub(crate) fn upsert(record: &LxAppRecord) -> Result<(), lingxia_error::Error> {
    change(
        &record.lxappid,
        record.release_type,
        Change::Install(record, None),
    )
}

pub(crate) fn activate(
    record: &LxAppRecord,
    staged: &PendingUpdateRecord,
) -> Result<(), lingxia_error::Error> {
    change(
        &record.lxappid,
        record.release_type,
        Change::Install(record, Some(staged)),
    )?;
    let _ = fs::remove_file(&staged.zip_path);
    Ok(())
}

pub(crate) fn before_execution(
    app: &super::LxApp,
    success: bool,
) -> Result<(), lingxia_error::Error> {
    if !matches!(app.bundle_source, super::LxAppBundleSource::Installed)
        || app.release_type != Channel::Release
    {
        return Ok(());
    }
    change(
        &app.appid,
        app.release_type,
        if success {
            Change::Started(&app.lxapp_dir)
        } else {
            Change::Failed(&app.lxapp_dir)
        },
    )
}

pub(crate) fn mark_ready(app: &super::LxApp) -> Result<(), lingxia_error::Error> {
    if !matches!(app.bundle_source, super::LxAppBundleSource::Installed)
        || app.release_type != Channel::Release
    {
        return Ok(());
    }
    use std::sync::atomic::Ordering;
    if app.install_confirmed.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    change(&app.appid, app.release_type, Change::Ready(&app.lxapp_dir))
        .inspect_err(|_| app.install_confirmed.store(false, Ordering::Release))
}

/// Drop every channel's record of `lxappid` under the running service env;
/// another env's records still back that env's installs and data.
pub(crate) fn remove_all(lxappid: &str) -> Result<(), lingxia_error::Error> {
    remove(lxappid, Channel::Release, None)?;
    remove(lxappid, Channel::Draft, None)
}

pub(crate) fn remove_stale_primary(record: &LxAppRecord) -> Result<(), lingxia_error::Error> {
    remove(&record.lxappid, record.release_type, Some(record))
}

fn remove(
    lxappid: &str,
    release_type: Channel,
    stale: Option<&LxAppRecord>,
) -> Result<(), lingxia_error::Error> {
    let key = key_for(lxappid, release_type);
    let db = database()?;
    let txn = db
        .begin_write()
        .map_err(|e| metadata_error("begin write transaction", e))?;
    {
        let mut table = txn
            .open_table(INSTALLED_TABLE)
            .map_err(|e| metadata_error("open installed table", e))?;
        if let Some(expected) = stale {
            // An open may have observed the old primary before a concurrent activation.
            let Some(bytes) = table
                .get(key.as_str())
                .map_err(|e| metadata_error("read primary", e))?
            else {
                return Ok(());
            };
            let current: LxAppRecord = serde_json::from_slice(bytes.value())?;
            if current.install_path != expected.install_path
                || current.version != expected.version
                || current.needs_forward_repair()
                || std::path::Path::new(&current.install_path)
                    .join("lxapp.json")
                    .try_exists()?
            {
                return Ok(());
            }
        } else {
            table
                .remove(format!("{key}::trial").as_str())
                .map_err(|e| metadata_error("delete trial", e))?;
        }
        table
            .remove(key.as_str())
            .map_err(|e| metadata_error("delete installed record", e))?;
    }
    txn.commit()
        .map_err(|e| metadata_error("commit installed delete", e))?;
    Ok(())
}

/// Keyed by service env so one env's lookup never selects the other's install:
/// a dev-service package may be unsigned.
fn key_for(lxappid: &str, release_type: Channel) -> String {
    format!(
        "{}::{}::{}",
        lxappid,
        release_type.as_str(),
        super::service_env_scope().as_str()
    )
}

/// Registry answers come from the service, so each env caches its own.
fn registry_key(appid: &str) -> String {
    format!("{appid}::{}", super::service_env_scope().as_str())
}

pub(crate) fn database() -> Result<Arc<Database>, lingxia_error::Error> {
    DATABASE
        .get()
        .cloned()
        .ok_or_else(|| lingxia_error::Error::internal("metadata database not initialized"))
}

pub(crate) fn metadata_error(action: &str, err: impl fmt::Display) -> lingxia_error::Error {
    lingxia_error::Error::internal(format!("metadata database {} failed: {}", action, err))
}

// Update last open time for an installed app
pub(crate) fn touch_last_open(
    lxappid: &str,
    release_type: Channel,
    ts: i64,
) -> Result<(), lingxia_error::Error> {
    change(lxappid, release_type, Change::Touch(ts))
}

// Downloaded updates API

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct PendingUpdateRecord {
    pub lxappid: String,
    pub release_type: Channel,
    pub version: SemanticVersion,
    pub zip_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checksum_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<crate::plugin::snapshot::Snapshot>,
}

pub(crate) fn downloaded_get(
    lxappid: &str,
    release_type: Channel,
) -> Result<Option<PendingUpdateRecord>, lingxia_error::Error> {
    let key = key_for(lxappid, release_type);
    let db = database()?;
    let txn = db
        .begin_read()
        .map_err(|e| metadata_error("begin read transaction", e))?;
    let table = txn
        .open_table(DOWNLOADED_TABLE)
        .map_err(|e| metadata_error("open downloaded table", e))?;
    if let Some(value) = table
        .get(key.as_str())
        .map_err(|e| metadata_error("read downloaded record", e))?
    {
        let record: PendingUpdateRecord = serde_json::from_slice(value.value())?;
        Ok(Some(record))
    } else {
        Ok(None)
    }
}

/// A newer download may have taken this slot while the old one was unpacked.
pub(crate) fn downloaded_remove_if_current(
    record: &PendingUpdateRecord,
) -> Result<(), lingxia_error::Error> {
    let key = key_for(&record.lxappid, record.release_type);
    let db = database()?;
    let txn = db
        .begin_write()
        .map_err(|e| metadata_error("begin write transaction", e))?;
    {
        let mut table = txn
            .open_table(DOWNLOADED_TABLE)
            .map_err(|e| metadata_error("open downloaded table", e))?;
        let Some(value) = table
            .get(key.as_str())
            .map_err(|e| metadata_error("read downloaded record", e))?
        else {
            return Ok(());
        };
        if &serde_json::from_slice::<PendingUpdateRecord>(value.value())? != record {
            return Ok(());
        }
        drop(value);
        table
            .remove(key.as_str())
            .map_err(|e| metadata_error("delete downloaded record", e))?;
    }
    txn.commit()
        .map_err(|e| metadata_error("commit downloaded delete", e))?;
    if let Err(e) = fs::remove_file(&record.zip_path)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        crate::warn!(
            "Failed to remove archive file at {}: {}",
            record.zip_path,
            e
        );
    }
    Ok(())
}

#[cfg(any(test, feature = "testing"))]
pub(crate) fn downloaded_upsert(
    lxappid: &str,
    release_type: Channel,
    version: &str,
    zip_path: &std::path::Path,
    checksum_sha256: Option<&str>,
) -> Result<(), lingxia_error::Error> {
    stage_download(
        lxappid,
        release_type,
        version,
        zip_path,
        checksum_sha256,
        None,
    )
}

pub(crate) fn stage_download(
    lxappid: &str,
    release_type: Channel,
    version: &str,
    zip_path: &std::path::Path,
    checksum_sha256: Option<&str>,
    snapshot: Option<crate::plugin::snapshot::Snapshot>,
) -> Result<(), lingxia_error::Error> {
    super::refuse_registered_owner(lxappid)?;
    let parsed_version = Version::parse(version).map_err(|_| {
        lingxia_error::Error::invalid_arg(format!("Invalid semantic version: {}", version))
    })?;
    let record = PendingUpdateRecord {
        snapshot,
        lxappid: lxappid.to_string(),
        release_type,
        version: SemanticVersion::from_version(&parsed_version),
        zip_path: zip_path.to_string_lossy().to_string(),
        checksum_sha256: checksum_sha256
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.to_ascii_lowercase()),
    };

    let key = key_for(lxappid, release_type);
    let mut retired = None;
    let db = database()?;
    let txn = db
        .begin_write()
        .map_err(|e| metadata_error("begin write transaction", e))?;
    {
        let mut table = txn
            .open_table(DOWNLOADED_TABLE)
            .map_err(|e| metadata_error("open downloaded table", e))?;
        if let Some(value) = table
            .get(key.as_str())
            .map_err(|e| metadata_error("read pending install", e))?
        {
            let old: PendingUpdateRecord = serde_json::from_slice(value.value())?;
            if std::path::Path::new(&old.zip_path).is_file()
                && (record.version < old.version
                    || (release_type == Channel::Release
                        && record.version == old.version
                        && record.checksum_sha256 != old.checksum_sha256))
            {
                return Err(lingxia_error::Error::invalid_data(
                    "a newer or conflicting package is already pending",
                ));
            }
            if old.zip_path != record.zip_path {
                retired = Some(std::path::PathBuf::from(old.zip_path));
            }
        }
        let serialized = serde_json::to_vec(&record)?;
        table
            .insert(key.as_str(), serialized.as_slice())
            .map_err(|e| metadata_error("write downloaded record", e))?;
    }
    txn.commit()
        .map_err(|e| metadata_error("commit downloaded write", e))?;
    if let Some(path) = retired
        && !crate::cache::is_protected_from_cleanup(&path)
    {
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

/// One cached registry answer for an app.
///
/// `icon_file` names a content-addressed file in the icon cache, so two apps
/// that resolved to the same artwork share one file on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct RegistryRecord {
    pub appid: String,
    pub name: Option<String>,
    pub description: Option<String>,
    /// Where the artwork came from. The cache key: a record whose URL still
    /// matches the registry's needs no request at all.
    pub icon_url: Option<String>,
    pub icon_file: Option<String>,
    /// `LxAppStatus::as_str`; stored as text so the contract crate stays free of
    /// serde and an unknown value from a newer server degrades instead of failing.
    pub status: String,
    /// Grants by publish channel. A grant written for `release` says nothing
    /// about a draft of the same app id, and the listing refresh and
    /// an instance's own lookup can run on different channels — one slot would
    /// let either erase the other's answer.
    #[serde(default)]
    pub grants: BTreeMap<String, StoredGrant>,
    pub fetched_at: i64,
}

/// One channel's answer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct StoredGrant {
    /// `None` is "no constraint" — what the registry says about an app it has
    /// no policy for.
    #[serde(default)]
    pub permissions: Option<StoredPermissions>,
    /// When this channel's answer arrived. Separate from the record's
    /// `fetched_at`, which a refresh on any channel advances.
    pub fetched_at: i64,
}

/// A grant as stored. Each half is independent: `None` does not constrain it,
/// an empty list denies it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct StoredPermissions {
    #[serde(default)]
    pub domains: Option<Vec<String>>,
    #[serde(default)]
    pub privileges: Option<Vec<String>>,
}

pub(crate) fn registry_get(appid: &str) -> Result<Option<RegistryRecord>, lingxia_error::Error> {
    let db = database()?;
    let txn = db
        .begin_read()
        .map_err(|e| metadata_error("begin read transaction", e))?;
    let table = txn
        .open_table(REGISTRY_TABLE)
        .map_err(|e| metadata_error("open registry table", e))?;
    let Some(value) = table
        .get(registry_key(appid).as_str())
        .map_err(|e| metadata_error("read registry record", e))?
    else {
        return Ok(None);
    };
    Ok(Some(serde_json::from_slice(value.value())?))
}

pub(crate) fn registry_upsert(record: &RegistryRecord) -> Result<(), lingxia_error::Error> {
    let key = registry_key(&record.appid);
    let key = key.as_str();
    let db = database()?;
    let txn = db
        .begin_write()
        .map_err(|e| metadata_error("begin write transaction", e))?;
    {
        let mut table = txn
            .open_table(REGISTRY_TABLE)
            .map_err(|e| metadata_error("open registry table", e))?;
        let serialized = serde_json::to_vec(record)?;
        table
            .insert(key, serialized.as_slice())
            .map_err(|e| metadata_error("write registry record", e))?;
    }
    txn.commit()
        .map_err(|e| metadata_error("commit registry write", e))?;
    Ok(())
}

/// Drop this app's record under the running service env, returning the icon
/// file it referenced so the caller can delete artwork it was the last user of.
pub(crate) fn registry_remove(appid: &str) -> Result<Option<String>, lingxia_error::Error> {
    let key = registry_key(appid);
    let db = database()?;
    let txn = db
        .begin_write()
        .map_err(|e| metadata_error("begin write transaction", e))?;
    let icon_file = {
        let mut table = txn
            .open_table(REGISTRY_TABLE)
            .map_err(|e| metadata_error("open registry table", e))?;
        table
            .remove(key.as_str())
            .map_err(|e| metadata_error("delete registry record", e))?
            .and_then(|value| serde_json::from_slice::<RegistryRecord>(value.value()).ok())
            .and_then(|record| record.icon_file)
    };
    txn.commit()
        .map_err(|e| metadata_error("commit registry delete", e))?;
    Ok(icon_file)
}

/// Every icon file still referenced by some app's records — the survivor set
/// when deciding which artwork an uninstall may delete.
pub(crate) fn registry_referenced_icon_files() -> Result<BTreeSet<String>, lingxia_error::Error> {
    let db = database()?;
    let txn = db
        .begin_read()
        .map_err(|e| metadata_error("begin read transaction", e))?;
    let table = txn
        .open_table(REGISTRY_TABLE)
        .map_err(|e| metadata_error("open registry table", e))?;
    let mut files = BTreeSet::new();
    for entry in table
        .iter()
        .map_err(|e| metadata_error("iterate registry records", e))?
    {
        let (_, value) = entry.map_err(|e| metadata_error("read registry record", e))?;
        if let Ok(record) = serde_json::from_slice::<RegistryRecord>(value.value())
            && let Some(file) = record.icon_file
        {
            files.insert(file);
        }
    }
    Ok(files)
}

/// The name and icon an app set for itself, outranking the registry's.
/// `icon_file` names a file in the display icon directory under app data.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AppDisplayRecord {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub icon_file: Option<String>,
}

/// Each service env keeps its own choice, like the registry answer it beats.
pub(crate) fn app_display_key(appid: &str) -> String {
    registry_key(appid)
}

pub(crate) fn app_display_get(
    appid: &str,
) -> Result<Option<AppDisplayRecord>, lingxia_error::Error> {
    let db = database()?;
    let txn = db
        .begin_read()
        .map_err(|e| metadata_error("begin read transaction", e))?;
    let table = txn
        .open_table(APP_DISPLAY_TABLE)
        .map_err(|e| metadata_error("open app display table", e))?;
    let Some(value) = table
        .get(app_display_key(appid).as_str())
        .map_err(|e| metadata_error("read app display record", e))?
    else {
        return Ok(None);
    };
    Ok(Some(serde_json::from_slice(value.value())?))
}

pub(crate) fn app_display_put(
    appid: &str,
    record: &AppDisplayRecord,
) -> Result<(), lingxia_error::Error> {
    let key = app_display_key(appid);
    let db = database()?;
    let txn = db
        .begin_write()
        .map_err(|e| metadata_error("begin write transaction", e))?;
    {
        let mut table = txn
            .open_table(APP_DISPLAY_TABLE)
            .map_err(|e| metadata_error("open app display table", e))?;
        if *record == AppDisplayRecord::default() {
            table
                .remove(key.as_str())
                .map_err(|e| metadata_error("delete app display record", e))?;
        } else {
            let serialized = serde_json::to_vec(record)?;
            table
                .insert(key.as_str(), serialized.as_slice())
                .map_err(|e| metadata_error("write app display record", e))?;
        }
    }
    txn.commit()
        .map_err(|e| metadata_error("commit app display write", e))?;
    Ok(())
}

pub(crate) fn app_display_remove(
    appid: &str,
) -> Result<Option<AppDisplayRecord>, lingxia_error::Error> {
    let key = app_display_key(appid);
    let db = database()?;
    let txn = db
        .begin_write()
        .map_err(|e| metadata_error("begin write transaction", e))?;
    let removed = {
        let mut table = txn
            .open_table(APP_DISPLAY_TABLE)
            .map_err(|e| metadata_error("open app display table", e))?;
        table
            .remove(key.as_str())
            .map_err(|e| metadata_error("delete app display record", e))?
            .and_then(|value| serde_json::from_slice::<AppDisplayRecord>(value.value()).ok())
    };
    txn.commit()
        .map_err(|e| metadata_error("commit app display delete", e))?;
    Ok(removed)
}

/// Every display icon some app's record still names, across service envs.
pub(crate) fn app_display_referenced_icon_files() -> Result<BTreeSet<String>, lingxia_error::Error>
{
    let db = database()?;
    let txn = db
        .begin_read()
        .map_err(|e| metadata_error("begin read transaction", e))?;
    let table = txn
        .open_table(APP_DISPLAY_TABLE)
        .map_err(|e| metadata_error("open app display table", e))?;
    let mut files = BTreeSet::new();
    for entry in table
        .iter()
        .map_err(|e| metadata_error("iterate app display records", e))?
    {
        let (_, value) = entry.map_err(|e| metadata_error("read app display record", e))?;
        if let Ok(record) = serde_json::from_slice::<AppDisplayRecord>(value.value())
            && let Some(file) = record.icon_file
        {
            files.insert(file);
        }
    }
    Ok(files)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct InstalledPluginRecord {
    pub version: SemanticVersion,
    pub channel: Channel,
    pub install_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checksum_sha256: Option<String>,
    pub updated_at: i64,
}

impl InstalledPluginRecord {
    pub fn version_string(&self) -> String {
        self.version.to_version_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct PendingPluginRecord {
    pub version: SemanticVersion,
    pub channel: Channel,
    pub zip_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checksum_sha256: Option<String>,
}

impl PendingPluginRecord {
    pub fn version_string(&self) -> String {
        self.version.to_version_string()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct PluginStateRecord {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed: Option<InstalledPluginRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<PendingPluginRecord>,
}

pub(crate) fn plugins_get(
    fingermark: &str,
) -> Result<BTreeMap<String, PluginStateRecord>, lingxia_error::Error> {
    let db = database()?;
    let txn = db
        .begin_read()
        .map_err(|e| metadata_error("begin read transaction", e))?;
    let table = txn
        .open_table(PLUGINS_TABLE)
        .map_err(|e| metadata_error("open plugins table", e))?;
    let Some(value) = table
        .get(fingermark)
        .map_err(|e| metadata_error("read plugins record", e))?
    else {
        return Ok(BTreeMap::new());
    };
    Ok(serde_json::from_slice(value.value())?)
}

pub(crate) fn change_plugins<T>(
    fingermark: &str,
    change: impl FnOnce(&mut BTreeMap<String, PluginStateRecord>) -> T,
) -> Result<T, lingxia_error::Error> {
    let result;
    let db = database()?;
    let txn = db
        .begin_write()
        .map_err(|e| metadata_error("begin write transaction", e))?;
    {
        let mut table = txn
            .open_table(PLUGINS_TABLE)
            .map_err(|e| metadata_error("open plugins table", e))?;
        let mut cleaned: BTreeMap<String, PluginStateRecord> = match table
            .get(fingermark)
            .map_err(|e| metadata_error("read plugins", e))?
        {
            Some(value) => serde_json::from_slice(value.value())?,
            None => BTreeMap::new(),
        };
        result = change(&mut cleaned);
        cleaned.retain(|_, state| state.installed.is_some() || state.pending.is_some());
        if cleaned.is_empty() {
            table
                .remove(fingermark)
                .map_err(|e| metadata_error("delete plugins record", e))?;
        } else {
            let serialized = serde_json::to_vec(&cleaned)?;
            table
                .insert(fingermark, serialized.as_slice())
                .map_err(|e| metadata_error("write plugins record", e))?;
        }
    }
    txn.commit()
        .map_err(|e| metadata_error("commit plugins write", e))?;
    Ok(result)
}

pub(crate) fn plugin_state_get(
    fingermark: &str,
    plugin_id: &str,
) -> Result<Option<PluginStateRecord>, lingxia_error::Error> {
    Ok(plugins_get(fingermark)?.remove(plugin_id))
}

pub(crate) fn plugin_installed_upsert(
    fingermark: &str,
    plugin_id: &str,
    installed: InstalledPluginRecord,
) -> Result<Option<String>, lingxia_error::Error> {
    change_plugins(fingermark, |records| {
        let entry = records.entry(plugin_id.to_string()).or_default();
        entry
            .installed
            .replace(installed)
            .map(|prev| prev.install_path)
    })
}

pub(crate) fn plugin_pending_upsert(
    fingermark: &str,
    plugin_id: &str,
    pending: PendingPluginRecord,
) -> Result<Option<String>, lingxia_error::Error> {
    change_plugins(fingermark, |records| {
        let entry = records.entry(plugin_id.to_string()).or_default();
        entry.pending.replace(pending).map(|prev| prev.zip_path)
    })
}

pub(crate) fn has_pending_plugin_updates(fingermark: &str) -> Result<bool, lingxia_error::Error> {
    Ok(plugins_get(fingermark)?
        .values()
        .any(|state| state.pending.is_some()))
}

pub(crate) fn plugins_remove_all_for_fingermark(
    fingermark: &str,
) -> Result<(), lingxia_error::Error> {
    change_plugins(&format!("{fingermark}::builtin"), BTreeMap::clear)?;
    let records = change_plugins(fingermark, std::mem::take)?;
    for state in records.values() {
        if let Some(pending) = &state.pending {
            let archive = PathBuf::from(&pending.zip_path);
            if archive.exists() {
                let _ = fs::remove_file(&archive);
            }
        }
    }
    Ok(())
}

/// Every install directory some record still points at. The survivor set for
/// sweeping orphaned installs: an extraction that outlived its record — a
/// crash between unpack and upsert, or an old version whose best-effort removal
/// failed — is referenced by nothing and is pure garbage.
pub(crate) fn installed_paths() -> Result<BTreeSet<String>, lingxia_error::Error> {
    let db = database()?;
    let txn = db
        .begin_read()
        .map_err(|e| metadata_error("begin read transaction", e))?;
    let table = txn
        .open_table(INSTALLED_TABLE)
        .map_err(|e| metadata_error("open installed table", e))?;
    let mut paths = BTreeSet::new();
    for entry in table
        .iter()
        .map_err(|e| metadata_error("iterate installed records", e))?
    {
        let (_, value) = entry.map_err(|e| metadata_error("read installed record", e))?;
        let record: LxAppRecord = serde_json::from_slice(value.value())?;
        if let Some(snapshot) = record.snapshot {
            paths.extend(snapshot.into_values().map(|r| r.install_path));
        }
        if !record.install_path.trim().is_empty() {
            paths.insert(record.install_path);
        }
    }
    let downloads = txn
        .open_table(DOWNLOADED_TABLE)
        .map_err(|e| metadata_error("open downloads for snapshot cleanup", e))?;
    for entry in downloads
        .iter()
        .map_err(|e| metadata_error("iterate downloads", e))?
    {
        let (_, value) = entry.map_err(|e| metadata_error("read pending snapshot", e))?;
        let record: PendingUpdateRecord = serde_json::from_slice(value.value())?;
        if let Some(snapshot) = record.snapshot {
            paths.extend(snapshot.into_values().map(|r| r.install_path));
        }
    }
    let plugins_table = txn
        .open_table(PLUGINS_TABLE)
        .map_err(|e| metadata_error("open plugins table", e))?;
    for entry in plugins_table
        .iter()
        .map_err(|e| metadata_error("iterate plugin records", e))?
    {
        let (_, value) = entry.map_err(|e| metadata_error("read plugin record", e))?;
        let map: BTreeMap<String, PluginStateRecord> = serde_json::from_slice(value.value())?;
        for state in map.values() {
            if let Some(installed) = &state.installed
                && !installed.install_path.trim().is_empty()
            {
                paths.insert(installed.install_path.clone());
            }
        }
    }
    Ok(paths)
}

/// Every staged update archive a pending record still points at.
pub(crate) fn downloaded_archives() -> Result<BTreeSet<String>, lingxia_error::Error> {
    let db = database()?;
    let txn = db
        .begin_read()
        .map_err(|e| metadata_error("begin read transaction", e))?;
    let table = txn
        .open_table(DOWNLOADED_TABLE)
        .map_err(|e| metadata_error("open downloaded table", e))?;
    let mut paths = BTreeSet::new();
    for entry in table
        .iter()
        .map_err(|e| metadata_error("iterate downloaded records", e))?
    {
        let (_, value) = entry.map_err(|e| metadata_error("read downloaded record", e))?;
        let record: PendingUpdateRecord = serde_json::from_slice(value.value())?;
        if !record.zip_path.trim().is_empty() {
            paths.insert(record.zip_path);
        }
    }
    let plugins_table = txn
        .open_table(PLUGINS_TABLE)
        .map_err(|e| metadata_error("open plugins table", e))?;
    for entry in plugins_table
        .iter()
        .map_err(|e| metadata_error("iterate plugin records", e))?
    {
        let (_, value) = entry.map_err(|e| metadata_error("read plugin record", e))?;
        let map: BTreeMap<String, PluginStateRecord> = serde_json::from_slice(value.value())?;
        for state in map.values() {
            if let Some(pending) = &state.pending
                && !pending.zip_path.trim().is_empty()
            {
                paths.insert(pending.zip_path.clone());
            }
        }
    }
    Ok(paths)
}

#[cfg(test)]
pub(crate) fn init_for_tests() {
    static ROOT: OnceLock<tempfile::TempDir> = OnceLock::new();
    ROOT.get_or_init(|| {
        let root = tempfile::tempdir().unwrap();
        init(root.path().join("metadata.redb")).unwrap();
        root
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lxapp::test_service_env_scope::with;
    use lingxia_host_config::AppEnv;

    fn record(appid: &str, install_path: &str) -> LxAppRecord {
        LxAppRecord::new(
            appid,
            Channel::Release,
            SemanticVersion::from_version(&Version::parse("1.0.0").unwrap()),
            format!("fm-{install_path}"),
            install_path.to_string(),
            0,
        )
    }

    #[test]
    fn restaging_retires_only_a_replaced_archive() {
        init_for_tests();
        let root = tempfile::tempdir().unwrap();
        let appid = format!("retire-{}", uuid::Uuid::new_v4().simple());
        let old = root.path().join("old");
        let new = root.path().join("new");
        std::fs::write(&old, b"old").unwrap();
        std::fs::write(&new, b"new").unwrap();
        let stage = |version: &str, path: &std::path::Path| {
            downloaded_upsert(&appid, Channel::Release, version, path, None).unwrap()
        };
        stage("1.0.0", &old);
        stage("1.0.0", &old);
        assert!(old.exists());
        stage("1.1.0", &new);
        assert!(!old.exists());
        assert!(new.exists());
    }

    #[test]
    fn a_missing_trial_yields_to_the_primary_and_allows_only_identical_repair() {
        init_for_tests();
        for existing in [false, true] {
            let appid = uuid::Uuid::new_v4().to_string();
            if existing {
                let stale = record(&appid, "stale");
                upsert(&stale).unwrap();
                upsert(&record(&appid, "primary")).unwrap();
                remove_stale_primary(&stale).unwrap();
            }
            let mut trial = record(&appid, &format!("missing-{appid}"));
            trial.version.patch = 1;
            trial.checksum_sha256 = Some("a".repeat(64));
            upsert(&trial).unwrap();
            let restored = recover_missing_trial(&appid, Channel::Release).unwrap();
            assert_eq!(
                restored.map(|r| r.install_path),
                existing.then(|| "primary".to_string())
            );
            if let Some(primary) = get(&appid, Channel::Release).unwrap() {
                remove_stale_primary(&primary).unwrap();
                assert!(get(&appid, Channel::Release).unwrap().is_none());
            }
            let mut changed = trial.clone();
            changed.checksum_sha256 = Some("b".repeat(64));
            assert!(upsert(&changed).is_err());
            upsert(&trial).unwrap();
            // Once started, never run the previous code against possibly changed user data.
            change(
                &appid,
                Channel::Release,
                Change::Started(std::path::Path::new(&trial.install_path)),
            )
            .unwrap();
            let missing = recover_missing_trial(&appid, Channel::Release)
                .unwrap()
                .unwrap();
            assert!(missing.started && missing.missing);
            assert!(upsert(&changed).is_err());
            upsert(&trial).unwrap();
            let repaired = get(&appid, Channel::Release).unwrap().unwrap();
            assert!(repaired.started && !repaired.missing);
            remove_all(&appid).unwrap();
        }
    }

    #[test]
    fn only_unstarted_trials_can_restore_the_confirmed_install() {
        use std::path::Path;
        init_for_tests();
        let appid = uuid::Uuid::new_v4().to_string();
        let channel = Channel::Release;
        let old = format!("{appid}-old");
        let new = format!("{appid}-new");
        let read = || get(&appid, channel).unwrap().unwrap();
        upsert(&record(&appid, &old)).unwrap();
        let mut trial = record(&appid, &new);
        trial.checksum_sha256 = Some("a".repeat(64));
        trial.version.patch = 1;
        upsert(&trial).unwrap();
        let paths = installed_paths().unwrap();
        assert!(paths.contains(&old) && paths.contains(&new));
        change(&appid, channel, Change::Ready(Path::new(&old))).unwrap();
        assert!(installed_paths().unwrap().contains(&old));
        change(&appid, channel, Change::Failed(Path::new(&new))).unwrap();
        assert_eq!(read().install_path, old);
        assert!(upsert(&trial).is_err());
        trial.version.patch = 2;
        upsert(&trial).unwrap();
        change(&appid, channel, Change::Started(Path::new(&new))).unwrap();
        change(&appid, channel, Change::Failed(Path::new(&new))).unwrap();
        assert_eq!(read().install_path, new);
        change(&appid, channel, Change::Ready(Path::new(&new))).unwrap();
        assert!(!read().started);
        assert!(!installed_paths().unwrap().contains(&old));
        remove_all(&appid).unwrap();
    }

    #[test]
    fn install_records_do_not_cross_service_envs() {
        init_for_tests();
        let appid = format!("app.lingxia.metadata-scope.{}", uuid::Uuid::new_v4());
        with(AppEnv::Prod, || {
            upsert(&record(&appid, "prod-install")).unwrap()
        });
        with(AppEnv::Dev, || {
            assert!(get(&appid, Channel::Release).unwrap().is_none());
            upsert(&record(&appid, "dev-install")).unwrap();
            downloaded_upsert(
                &appid,
                Channel::Release,
                "2.0.0",
                std::path::Path::new("dev.zst"),
                None,
            )
            .unwrap();
        });
        with(AppEnv::Prod, || {
            assert_eq!(
                get(&appid, Channel::Release).unwrap().unwrap().install_path,
                "prod-install"
            );
            assert!(downloaded_get(&appid, Channel::Release).unwrap().is_none());
            remove_all(&appid).unwrap();
            assert!(get(&appid, Channel::Release).unwrap().is_none());
        });
        with(AppEnv::Dev, || {
            assert_eq!(
                get(&appid, Channel::Release).unwrap().unwrap().install_path,
                "dev-install"
            );
        });
        assert!(installed_paths().unwrap().contains("dev-install"));
    }

    #[test]
    fn app_display_choices_do_not_cross_service_envs() {
        init_for_tests();
        let appid = format!("app.lingxia.display-scope.{}", uuid::Uuid::new_v4());
        let record = |name: &str| AppDisplayRecord {
            name: Some(name.to_string()),
            icon_file: Some(format!("{name}.png")),
        };
        with(AppEnv::Prod, || {
            app_display_put(&appid, &record("prod")).unwrap()
        });
        with(AppEnv::Dev, || {
            assert!(app_display_get(&appid).unwrap().is_none());
            app_display_put(&appid, &record("dev")).unwrap();
            assert!(
                app_display_referenced_icon_files()
                    .unwrap()
                    .contains("prod.png")
            );
            assert_eq!(app_display_remove(&appid).unwrap(), Some(record("dev")));
        });
        with(AppEnv::Prod, || {
            assert_eq!(app_display_get(&appid).unwrap(), Some(record("prod")));
            // An empty choice is no record at all.
            app_display_put(&appid, &AppDisplayRecord::default()).unwrap();
            assert!(app_display_get(&appid).unwrap().is_none());
        });
        assert!(
            !app_display_referenced_icon_files()
                .unwrap()
                .contains("dev.png")
        );
    }

    #[test]
    fn registry_records_do_not_cross_service_envs() {
        init_for_tests();
        let appid = format!("app.lingxia.registry-scope.{}", uuid::Uuid::new_v4());
        let record = |icon: &str| RegistryRecord {
            appid: appid.clone(),
            name: None,
            description: None,
            icon_url: None,
            icon_file: Some(icon.to_string()),
            status: "active".to_string(),
            grants: BTreeMap::new(),
            fetched_at: 0,
        };
        with(AppEnv::Prod, || {
            registry_upsert(&record("prod.png")).unwrap()
        });
        with(AppEnv::Dev, || {
            assert!(registry_get(&appid).unwrap().is_none());
            registry_upsert(&record("dev.png")).unwrap();
            assert_eq!(registry_remove(&appid).unwrap().as_deref(), Some("dev.png"));
        });
        with(AppEnv::Prod, || {
            let kept = registry_get(&appid).unwrap().unwrap();
            assert_eq!(kept.icon_file.as_deref(), Some("prod.png"));
        });
    }
}
