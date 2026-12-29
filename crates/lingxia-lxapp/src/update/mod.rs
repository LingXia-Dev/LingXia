mod error_bridge;
mod lxapp;

use crate::archive;
use crate::lxapp::config::LxAppConfig;
use crate::lxapp::metadata::LxAppRecord;
use crate::lxapp::{
    self as lxapp_runtime, Channel, LINGXIA_DIR, LXAPPS_DIR, PLUGINS_DIR, STORAGE_DIR,
    USER_CACHE_DIR, USER_DATA_DIR, lxapp_fingermark, metadata, version::Version,
};
use crate::provider::provider_error;
use crate::publish_app_event;
use lingxia_platform::Platform;
use lingxia_platform::traits::prelude::*;
use lingxia_update::{LxAppUpdateQuery, SemanticVersion, UpdatePackageInfo, UpdateTarget};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub use self::lxapp::{
    ensure_first_install, ensure_target_version_ready, prepare_lxapp_open,
    schedule_lxapp_update_check,
};

/// Coordinates update preparation, download, and installation for LxApps.
#[derive(Clone)]
pub struct UpdateManager {
    platform: Arc<Platform>,
    /// Directory where archives are downloaded before installation.
    downloads_dir: PathBuf,
}

#[derive(Clone, Debug)]
pub struct DownloadedUpdateInfo {
    pub version: String,
    pub archive_path: PathBuf,
    pub checksum_sha256: Option<String>,
}

/// OTA update target.
#[derive(Clone)]
pub enum OtaUpdateTarget {
    LxApp { target_appid: String },
}

/// The download dir is shared by every lxapp, so the URL hash keeps two apps'
/// same-named packages from resuming each other's `.part` file.
fn filename_from_url_or_hash(url: &str) -> String {
    let main = url.split(&['?', '#'][..]).next().unwrap_or(url);
    let seg = main.rsplit('/').next().unwrap_or(main);
    if !seg.is_empty() && seg.contains('.') {
        format!("{}_{}", UpdateManager::hash_url(url), seg)
    } else {
        format!("{}.tar.zst", UpdateManager::hash_url(url))
    }
}

impl UpdateManager {
    /// Trigger OTA update flow.
    ///
    /// - LxApp: immediate latest-package check flow, auto-check bypassed.
    pub fn trigger_ota_update(target: OtaUpdateTarget) {
        match target {
            OtaUpdateTarget::LxApp { target_appid } => {
                let Some(context_lxapp) = lxapp_runtime::try_get(&target_appid) else {
                    crate::warn!(
                        "Target lxapp is not active for OTA-triggered update check: {}",
                        target_appid
                    );
                    return;
                };

                if !context_lxapp.is_ota_managed() {
                    return;
                }
                let release_type = context_lxapp.release_type;

                let current_version = context_lxapp.current_version();

                Self::spawn_background_update_check_internal(
                    context_lxapp,
                    target_appid,
                    release_type,
                    Some(current_version),
                );
            }
        }
    }

    /// Create a new UpdateManager bound to a specific LxApp.
    pub fn new(lxapp: Arc<lxapp_runtime::LxApp>) -> Self {
        Self::for_platform(lxapp.platform.clone())
    }

    fn for_platform(platform: Arc<Platform>) -> Self {
        let downloads_dir = platform
            .app_cache_dir()
            .join(LINGXIA_DIR)
            .join(LXAPPS_DIR)
            .join("download");
        let _ = fs::create_dir_all(&downloads_dir);

        Self {
            platform,
            downloads_dir,
        }
    }

    /// Return path to a downloaded package if present for (lxappid, release_type).
    pub fn has_downloaded_update(
        &self,
        lxappid: &str,
        release_type: Channel,
    ) -> Result<Option<DownloadedUpdateInfo>, lingxia_error::Error> {
        Ok(
            metadata::downloaded_get(lxappid, release_type)?.map(|rec| DownloadedUpdateInfo {
                version: rec.version.to_version_string(),
                archive_path: PathBuf::from(rec.zip_path),
                checksum_sha256: rec.checksum_sha256,
            }),
        )
    }

    /// Return installed version for a given lxapp variant.
    pub fn installed_version(
        &self,
        lxappid: &str,
        release_type: Channel,
    ) -> Result<Option<String>, lingxia_error::Error> {
        Ok(metadata::get(lxappid, release_type)?.map(|rec| rec.version_string()))
    }

    /// SHA-256 of the package that produced the current install, when known.
    pub fn installed_checksum(
        &self,
        lxappid: &str,
        release_type: Channel,
    ) -> Result<Option<String>, lingxia_error::Error> {
        Ok(metadata::get(lxappid, release_type)?.and_then(|rec| rec.checksum_sha256))
    }

    fn downloaded_update_matches(
        &self,
        lxappid: &str,
        release_type: Channel,
        version: &str,
        checksum_sha256: &str,
    ) -> Result<bool, lingxia_error::Error> {
        let Some(info) = self.has_downloaded_update(lxappid, release_type)? else {
            return Ok(false);
        };
        if info.version != version || !info.archive_path.exists() {
            return Ok(false);
        }
        let expected = checksum_sha256.trim();
        if expected.is_empty() {
            return Ok(true);
        }
        if let Some(stored) = info
            .checksum_sha256
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return Ok(stored.eq_ignore_ascii_case(expected));
        }
        Ok(archive::verify_sha256(&info.archive_path, expected).is_ok())
    }

    /// Returns whether the given lxappid+release_type is already installed.
    pub fn is_installed(
        &self,
        lxappid: &str,
        release_type: Channel,
    ) -> Result<bool, lingxia_error::Error> {
        let Some(record) = metadata::recover_missing_trial(lxappid, release_type)? else {
            return Ok(false);
        };

        let install_path_str = record.install_path.trim();
        let install_path = Path::new(install_path_str);
        let config_path = install_path.join("lxapp.json");

        let is_valid =
            !install_path_str.is_empty() && install_path.is_dir() && config_path.is_file();
        if is_valid || record.needs_forward_repair() {
            return Ok(true);
        }

        crate::warn!(
            "Stale installed metadata detected (release_type={}, install_path={}); treating as not installed",
            release_type,
            record.install_path
        )
        .with_appid(lxappid);
        let _ = metadata::remove(lxappid, release_type);
        Ok(false)
    }

    /// Install an app from pre-bundled assets (used for home app bootstrap).
    pub fn install_from_assets(
        runtime: Arc<Platform>,
        lxappid: &str,
        version: &str,
    ) -> Result<PathBuf, lingxia_error::Error> {
        lxapp_runtime::refuse_registered_owner(lxappid)?;
        let dir_name = lxapp_fingermark(lxappid, crate::default_channel());
        let destination = runtime
            .app_data_dir()
            .join(LINGXIA_DIR)
            .join(LXAPPS_DIR)
            .join(&dir_name);
        // The bundle lands beside the install and replaces it by rename, so a process killed
        // midway leaves the previous install or none, never a partial one that reads as
        // current. What a kill strands beside it is removed here or by the orphan sweep.
        let staging = destination.with_file_name(format!("{dir_name}.installing"));
        let retired = destination.with_file_name(format!("{dir_name}.replaced"));
        let _cleanup_protection = crate::cache::protect_from_cleanup([
            destination.clone(),
            staging.clone(),
            retired.clone(),
        ]);
        for leftover in [&staging, &retired] {
            if leftover.exists() {
                fs::remove_dir_all(leftover)?;
            }
        }
        let mut prepared = None;
        if let Err(e) = Self::copy_bundled_assets(&runtime, lxappid, &staging)
            .and_then(|()| Self::validate_installed_lxapp_manifest(&staging))
            .and_then(|config| {
                if !config.appId.is_empty() && config.appId != lxappid {
                    return Err(lingxia_error::Error::invalid_data(
                        "bundled home identity mismatch",
                    ));
                }
                config.ensure_runtime_satisfies(lxappid, crate::SDK_RUNTIME_VERSION)?;
                config.ensure_extensions_linked(lxappid)?;
                let lock = staging.join(lingxia_update::PLUGIN_LOCK_FILE);
                if lock.try_exists()? {
                    prepared = Some(crate::plugin::snapshot::offline(
                        &runtime,
                        lxappid,
                        crate::default_channel(),
                        &fs::read(lock)?,
                        &config,
                    )?);
                }
                crate::preflight::directory(
                    &staging,
                    config.renderer,
                    &config.pages,
                    config.logic_entry().is_some(),
                )
            })
        {
            let _ = fs::remove_dir_all(&staging);
            return Err(e);
        }
        if destination.exists() {
            fs::rename(&destination, &retired)?;
        }
        if let Err(e) = fs::rename(&staging, &destination) {
            if retired.exists() {
                let _ = fs::rename(&retired, &destination);
            }
            let _ = fs::remove_dir_all(&staging);
            return Err(e.into());
        }
        crate::cache::touch_modified_time(&destination);

        if let Err(error) = Self::record_install_metadata(
            lxappid,
            crate::default_channel(),
            version,
            &destination,
            None,
            None,
            prepared.as_ref(),
        ) {
            let _ = fs::remove_dir_all(&destination);
            if retired.exists() {
                fs::rename(&retired, &destination)?;
            }
            return Err(error);
        }
        if let Some(prepared) = prepared {
            prepared.commit();
        }
        let _ = fs::remove_dir_all(&retired);
        Ok(destination)
    }

    fn copy_bundled_assets(
        runtime: &Platform,
        lxappid: &str,
        destination: &Path,
    ) -> Result<(), lingxia_error::Error> {
        fs::create_dir_all(destination)?;
        for entry in runtime.asset_dir_iter(lxappid) {
            let entry = entry?;
            let rel_path = entry
                .path
                .strip_prefix(&format!("{}/", lxappid))
                .unwrap_or(&entry.path);
            let target = destination.join(rel_path);

            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }

            let mut reader = entry.reader;
            let mut buffer = Vec::new();
            reader.read_to_end(&mut buffer)?;
            fs::write(&target, buffer)?;
        }
        Ok(())
    }

    /// Apply the given tar.zst archive for `lxappid` with explicit release_type and version.
    pub fn apply_update_archive(
        &self,
        lxappid: &str,
        release_type: Channel,
        version: &str,
        archive_path: &Path,
    ) -> Result<(), lingxia_error::Error> {
        lxapp_runtime::refuse_registered_owner(lxappid)?;
        let checksum = archive::sha256_hex(archive_path)?;
        let previous = metadata::get(lxappid, release_type)?;
        let candidate = SemanticVersion::from_version(
            &Version::parse(version)
                .map_err(|e| lingxia_error::Error::invalid_arg(e.to_string()))?,
        );
        if let Some(current) = &previous
            && !candidate.should_replace(
                release_type,
                Some(&checksum),
                current.high_water(),
                current.checksum_sha256.as_deref(),
            )
        {
            return Err(lingxia_error::Error::invalid_arg(
                "archive does not advance the installed version",
            ));
        }
        let previous_path = previous.map(|rec| PathBuf::from(rec.install_path));
        let staged = metadata::downloaded_get(lxappid, release_type)?
            .filter(|r| r.version == candidate && r.checksum_sha256.as_deref() == Some(&checksum));
        let snapshot = staged.as_ref().and_then(|r| r.snapshot.as_ref());

        let (install_path, _cleanup_protection) = Self::install_archive_to_dir(
            &self.platform,
            lxappid,
            release_type,
            version,
            archive_path,
        )?;

        let mut prepared = None;
        if let Err(e) = Self::validate_downloaded_lxapp_manifest(lxappid, version, &install_path)
            .and_then(|config| {
                let lock = install_path.join(lingxia_update::PLUGIN_LOCK_FILE);
                if snapshot.is_none() && lock.try_exists()? {
                    prepared = Some(crate::plugin::snapshot::offline(
                        &self.platform,
                        lxappid,
                        release_type,
                        &fs::read(lock)?,
                        &config,
                    )?);
                }
                crate::plugin::snapshot::open(
                    &install_path,
                    &config,
                    snapshot.or_else(|| prepared.as_ref().map(|p| &p.records)),
                )
            })
        {
            if let Err(cleanup_err) = fs::remove_dir_all(&install_path) {
                crate::error!(
                    "Failed to rollback invalid installation at {}: {}",
                    install_path.display(),
                    cleanup_err
                )
                .with_appid(lxappid);
            }
            if let Some(staged) = &staged {
                let _ = metadata::downloaded_remove_if_current(staged);
            }
            return Err(e);
        }

        if let Err(e) = Self::record_install_metadata(
            lxappid,
            release_type,
            version,
            &install_path,
            Some(&checksum),
            staged.as_ref(),
            prepared.as_ref(),
        ) {
            if let Err(cleanup_err) = fs::remove_dir_all(&install_path) {
                crate::error!(
                    "Failed to rollback new installation at {}: {}",
                    install_path.display(),
                    cleanup_err
                )
                .with_appid(lxappid);
            }
            return Err(e);
        }

        if let Some(prepared) = prepared {
            prepared.commit();
        }
        if release_type == Channel::Draft
            && let Some(prev) = previous_path
            && prev.exists()
            && prev != install_path
            && let Err(e) = fs::remove_dir_all(&prev)
        {
            crate::warn!(
                "Failed to remove old installation at {}: {}. Manual cleanup may be needed.",
                prev.display(),
                e
            )
            .with_appid(lxappid);
        }

        Ok(())
    }

    /// Core install helper shared by instance and static paths.
    fn install_archive_to_dir(
        runtime: &Arc<Platform>,
        lxappid: &str,
        release_type: Channel,
        version: &str,
        archive_path: &Path,
    ) -> Result<(PathBuf, crate::cache::CleanupProtection), lingxia_error::Error> {
        let dir_name = Self::versioned_install_dir_name(lxappid, release_type, version)?;
        let destination = runtime
            .app_data_dir()
            .join(LINGXIA_DIR)
            .join(LXAPPS_DIR)
            .join(dir_name);

        let cleanup_protection = crate::cache::protect_from_cleanup([destination.clone()]);
        archive::extract_tar_zst(archive_path, &destination).inspect_err(|_| {
            let _ = fs::remove_dir_all(&destination);
        })?;
        // Refresh the root timestamp so the grace period covers the short gap
        // between extraction returning and the caller committing metadata.
        crate::cache::touch_modified_time(&destination);
        Ok((destination, cleanup_protection))
    }

    fn versioned_install_dir_name(
        lxappid: &str,
        release_type: Channel,
        version: &str,
    ) -> Result<String, lingxia_error::Error> {
        let parsed_version = Version::parse(version).map_err(|_| {
            lingxia_error::Error::invalid_arg(format!("Invalid semantic version: {}", version))
        })?;
        let installed_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        Ok(format!(
            "{}-{}-{}",
            lxapp_fingermark(lxappid, release_type),
            parsed_version,
            installed_at
        ))
    }

    /// A downloaded package is also held to its runtime floor and its native extensions. Refusing it
    /// before metadata commits keeps the previous install in place.
    /// The archive's own `lxapp.json` is under the signed sha256, so it must
    /// name the app and version this install was for.
    fn validate_downloaded_lxapp_manifest(
        lxappid: &str,
        version: &str,
        install_path: &Path,
    ) -> Result<LxAppConfig, lingxia_error::Error> {
        let manifest = Self::validate_installed_lxapp_manifest(install_path)?;
        if manifest.appId != lxappid {
            return Err(lingxia_error::Error::invalid_arg(format!(
                "package lxapp.json appId '{}' does not match '{lxappid}'",
                manifest.appId
            )));
        }
        if lingxia_update::Version::parse(version).ok()
            != lingxia_update::Version::parse(&manifest.version).ok()
        {
            return Err(lingxia_error::Error::invalid_arg(format!(
                "package lxapp.json version '{}' does not match '{version}' for {lxappid}",
                manifest.version
            )));
        }
        manifest.ensure_runtime_satisfies(lxappid, crate::SDK_RUNTIME_VERSION)?;
        manifest.ensure_extensions_linked(lxappid)?;
        crate::preflight::directory(
            install_path,
            manifest.renderer,
            &manifest.pages,
            manifest.logic_entry().is_some(),
        )?;
        Ok(manifest)
    }

    fn validate_installed_lxapp_manifest(
        install_path: &Path,
    ) -> Result<LxAppConfig, lingxia_error::Error> {
        let manifest_path = install_path.join("lxapp.json");
        let manifest = fs::read_to_string(&manifest_path).map_err(|e| {
            lingxia_error::Error::invalid_data(format!("{}: {}", manifest_path.display(), e))
        })?;
        let manifest_json: serde_json::Value = serde_json::from_str(&manifest).map_err(|e| {
            lingxia_error::Error::invalid_data(format!("{}: {}", manifest_path.display(), e))
        })?;
        let version = manifest_json
            .get("version")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string();
        let appid = manifest_json
            .get("appId")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string();
        Self::read_package_manifest(manifest_json, &appid, &version)
    }

    /// A package's manifest, refused as `appIncompatible` when it is built for a line this runtime
    /// no longer reads or has a field it refuses: either way only republishing fixes it.
    fn read_package_manifest(
        manifest: serde_json::Value,
        lxappid: &str,
        version: &str,
    ) -> Result<LxAppConfig, lingxia_error::Error> {
        let min_runtime = manifest
            .get("minRuntime")
            .and_then(serde_json::Value::as_str);
        lingxia_update::ensure_package_line_readable(min_runtime, lxappid, version)
            .map_err(lingxia_error::Error::from)?;
        LxAppConfig::from_value(manifest).map_err(|e| {
            crate::error::app_incompatible(format!("{lxappid}@{version} lxapp.json: {e}"))
        })
    }

    /// Uninstall on-disk contents for a specific (lxappid, release_type) and clear metadata.
    fn uninstall_installed(
        &self,
        lxappid: &str,
        release_type: Channel,
    ) -> Result<(), lingxia_error::Error> {
        if crate::lxapp::is_lxapp_open(lxappid) {
            return Err(lingxia_error::Error::not_supported(
                "cannot uninstall an opened app",
            ));
        }

        if let Some(rec) = metadata::get(lxappid, release_type)? {
            let dir_name = rec.fingermark;
            let pkg_dir = PathBuf::from(rec.install_path.trim());
            if !pkg_dir.as_os_str().is_empty() && pkg_dir.exists() {
                fs::remove_dir_all(&pkg_dir)?;
            }

            let data_dir = self
                .platform
                .app_data_dir()
                .join(LINGXIA_DIR)
                .join(USER_DATA_DIR)
                .join(&dir_name);
            if data_dir.exists() {
                let _ = fs::remove_dir_all(&data_dir);
            }

            let cache_dir = self
                .platform
                .app_data_dir()
                .join(LINGXIA_DIR)
                .join(USER_CACHE_DIR)
                .join(&dir_name);
            if cache_dir.exists() {
                let _ = fs::remove_dir_all(&cache_dir);
            }

            let plugins_dir = self
                .platform
                .app_data_dir()
                .join(LINGXIA_DIR)
                .join(PLUGINS_DIR)
                .join(&dir_name);
            if plugins_dir.exists() {
                let _ = fs::remove_dir_all(&plugins_dir);
            }
            let _ = metadata::plugins_remove_all_for_fingermark(&dir_name);
        } else {
            let fingermark = lxapp_fingermark(lxappid, release_type);
            let plugins_dir = self
                .platform
                .app_data_dir()
                .join(LINGXIA_DIR)
                .join(PLUGINS_DIR)
                .join(&fingermark);
            if plugins_dir.exists() {
                let _ = fs::remove_dir_all(&plugins_dir);
            }
            let _ = metadata::plugins_remove_all_for_fingermark(&fingermark);
        }

        let record = metadata::get(lxappid, release_type)?;
        let fingermark = record
            .as_ref()
            .map(|rec| rec.fingermark.clone())
            .unwrap_or_else(|| lxapp_fingermark(lxappid, release_type));
        let storage_file = self
            .platform
            .app_data_dir()
            .join(LINGXIA_DIR)
            .join(STORAGE_DIR)
            .join(format!("{fingermark}.redb"));
        crate::file_handle_store::forget_all(&self.platform, &storage_file);
        if record.is_some() && storage_file.exists() {
            let _ = fs::remove_file(&storage_file);
        }

        Ok(())
    }

    /// Uninstall all releases and all per-app data for the given lxappid under
    /// the running service env scope.
    pub fn uninstall_all(&self, lxappid: &str) -> Result<(), lingxia_error::Error> {
        lxapp_runtime::refuse_registered_owner(lxappid)?;
        if crate::lxapp::is_lxapp_open(lxappid) {
            return Err(lingxia_error::Error::not_supported(
                "cannot uninstall an opened app",
            ));
        }

        let _ = self.uninstall_installed(lxappid, Channel::Release);
        let _ = self.uninstall_installed(lxappid, Channel::Draft);
        let _ = metadata::remove_all(lxappid);
        lxapp_runtime::registry::clear(lxappid);
        lxapp_runtime::app_display::clear(lxappid);
        Ok(())
    }

    // Keep one replaceable refusal per app/channel. This is a cache, never
    // an installation high-water mark or a substitute for activation checks.
    fn rejection(
        &self,
        appid: &str,
        channel: Channel,
        version: &str,
        digest: &str,
    ) -> (PathBuf, String) {
        let path = self
            .platform
            .app_cache_dir()
            .join(LINGXIA_DIR)
            .join("refusals")
            .join(Self::hash_url(&lxapp_fingermark(appid, channel)));
        let key = format!(
            "{appid}:{channel}:{version}:{}:{}",
            digest.trim().to_ascii_lowercase(),
            crate::preflight::capability_key()
        );
        (path, key)
    }

    async fn preflight_download(
        &self,
        appid: &str,
        channel: Channel,
        version: &str,
        archive: &Path,
    ) -> Result<(LxAppConfig, Option<Vec<u8>>), lingxia_error::Error> {
        let platform = self.platform.clone();
        let (appid, version, archive) = (appid.to_owned(), version.to_owned(), archive.to_owned());
        tokio::task::spawn_blocking(move || {
            let (dir, _guard) =
                Self::install_archive_to_dir(&platform, &appid, channel, &version, &archive)?;
            let result = Self::validate_downloaded_lxapp_manifest(&appid, &version, &dir).and_then(
                |config| {
                    let lock = dir.join(lingxia_update::PLUGIN_LOCK_FILE);
                    let bytes = lock.try_exists()?.then(|| fs::read(lock)).transpose()?;
                    Ok((config, bytes))
                },
            );
            let _ = fs::remove_dir_all(dir);
            result
        })
        .await
        .map_err(|e| lingxia_error::Error::internal(e.to_string()))?
    }

    pub async fn download_archive_with_checksum(
        &self,
        lxappid: &str,
        release_type: Channel,
        url: &str,
        checksum_sha256: &str,
        version: &str,
    ) -> Result<PathBuf, lingxia_error::Error> {
        lxapp_runtime::refuse_registered_owner(lxappid)?;
        let (refusal, key) = self.rejection(lxappid, release_type, version, checksum_sha256);
        if let Ok(saved) = fs::read_to_string(&refusal) {
            if saved == format!("package:{key}") {
                return Err(crate::error::app_incompatible(
                    "package previously rejected by this runtime",
                ));
            }
            if saved == format!("host:{key}") {
                return Err(crate::error::requires_runtime_upgrade(
                    "package requires a different host",
                ));
            }
        }
        let identity = format!(
            "{}:{}:{}",
            lxapp_fingermark(lxappid, release_type),
            version,
            checksum_sha256
        );
        let dest = self.downloads_dir.join(format!(
            "{}_{}",
            Self::hash_url(&identity),
            filename_from_url_or_hash(url)
        ));
        let _cleanup_protection =
            crate::cache::protect_from_cleanup([dest.clone(), dest.with_extension("part")]);
        if dest.exists() {
            let _ = fs::remove_file(&dest);
        }

        // Keep any pre-existing `.part` file so an interrupted prior attempt
        // resumes from where it stopped.
        lingxia_service::package_download::download_package(url, &dest, checksum_sha256, None)
            .await
            .map_err(|e| match e {
                lingxia_service::package_download::PackageDownloadError::StorageFull(_) => {
                    lingxia_service::storage::StorageShort::unknown().into()
                }
                e => lingxia_error::Error::io(e.to_string()),
            })?;

        // Before committing this lxapp update as ready, ensure any plugins declared by the
        // new lxapp manifest whose version ranges are not satisfied by installed/pending plugins
        // are downloaded and staged too (lxplugin.md §一).
        let stage_plugins: Result<_, lingxia_error::Error> = async {
            let (config, lock) = self
                .preflight_download(lxappid, release_type, version, &dest)
                .await
                .inspect_err(|e| {
                    let kind = if crate::error::is_app_incompatible(e) {
                        "package"
                    } else if crate::error::is_requires_runtime_upgrade(e) {
                        "host"
                    } else {
                        return;
                    };
                    if let Some(parent) = refusal.parent() {
                        let _ = fs::create_dir_all(parent);
                        let _ = fs::write(&refusal, format!("{kind}:{key}"));
                    }
                })?;
            if let Some(bytes) = lock {
                let snapshot = crate::plugin::snapshot::prepare(
                    &self.platform,
                    lxappid,
                    release_type,
                    &bytes,
                    &config,
                )
                .await?;
                return Ok(Some(snapshot));
            }
            crate::plugin::ensure_plugins_staged_for_lxapp_update(
                &self.platform,
                lxappid,
                release_type,
                &config.plugins,
            )
            .await?;
            Ok(None)
        }
        .await;
        let staged = stage_plugins.inspect_err(|_| {
            let _ = fs::remove_file(&dest);
        })?;

        let snapshot = staged.as_ref().map(|prepared| prepared.records.clone());
        if let Err(e) = metadata::stage_download(
            lxappid,
            release_type,
            version,
            &dest,
            Some(checksum_sha256),
            snapshot,
        ) {
            let _ = fs::remove_file(&dest);
            return Err(lingxia_error::Error::io(format!(
                "failed to record downloaded update: {}",
                e
            )));
        }

        if let Some(prepared) = staged {
            prepared.commit();
        }
        crate::info!(
            "Recorded downloaded update: appid={}, release_type={}, version={}, archive={}",
            lxappid,
            release_type,
            version,
            dest.display()
        )
        .with_appid(lxappid);
        Ok(dest)
    }

    /// Utility: hash url to a deterministic short hex string.
    fn hash_url(url: &str) -> String {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        let mut hasher = DefaultHasher::new();
        // Each service env stages its own archive, even for a shared URL.
        crate::lxapp::service_env_scope().as_str().hash(&mut hasher);
        url.hash(&mut hasher);
        format!("{:016x}", hasher.finish())
    }

    /// Commit the installation and consume its pending record together.
    fn record_install_metadata(
        lxappid: &str,
        release_type: Channel,
        version: &str,
        install_path: &Path,
        checksum_sha256: Option<&str>,
        staged: Option<&metadata::PendingUpdateRecord>,
        prepared: Option<&crate::plugin::snapshot::Prepared>,
    ) -> Result<(), lingxia_error::Error> {
        let installed_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs() as i64)
            .unwrap_or_default();

        let fingermark = lxapp_fingermark(lxappid, release_type);
        let parsed_version = Version::parse(version).map_err(|_| {
            lingxia_error::Error::invalid_arg(format!("Invalid semantic version: {}", version))
        })?;
        let mut record = LxAppRecord::new(
            lxappid,
            release_type,
            SemanticVersion::from_version(&parsed_version),
            fingermark,
            install_path.to_string_lossy().to_string(),
            installed_at,
        );
        record.snapshot = prepared
            .map(|p| p.records.clone())
            .or_else(|| staged.and_then(|r| r.snapshot.clone()));
        record.checksum_sha256 = checksum_sha256
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.to_ascii_lowercase());

        match staged {
            Some(download) => metadata::activate(&record, download),
            None => metadata::upsert(&record),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{UpdateManager, filename_from_url_or_hash};

    #[tokio::test]
    async fn incompatible_download_is_never_ready_and_is_not_fetched_twice() {
        use std::io::{Read, Write};
        let root = tempfile::tempdir().unwrap();
        crate::lxapp::metadata::init_for_tests();
        let runtime = std::sync::Arc::new(
            lingxia_platform::Platform::new(
                root.path().join("data").display().to_string(),
                root.path().join("cache").display().to_string(),
                "en-US".to_string(),
            )
            .unwrap(),
        );
        let appid = format!("preflight-{}", uuid::Uuid::new_v4());
        let manifest = serde_json::json!({"appId":appid,"version":"1.0.0","logic":false,
            "pages":[{"name":"home","path":"pages/home/index"}],"nativeExtensions":{"missing.ext":"1.0"}}).to_string();
        let mut tar = tar::Builder::new(zstd::stream::write::Encoder::new(Vec::new(), 0).unwrap());
        let mut header = tar::Header::new_gnu();
        header.set_mode(0o644);
        header.set_size(manifest.len() as u64);
        header.set_cksum();
        tar.append_data(&mut header, "lxapp.json", manifest.as_bytes())
            .unwrap();
        let bytes = tar.into_inner().unwrap().finish().unwrap();
        let digest = lingxia_update::archive_sha256_hex(&bytes);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/update.lxapp", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut conn, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            assert!(conn.read(&mut request).unwrap() > 0);
            write!(
                conn,
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                bytes.len()
            )
            .unwrap();
            conn.write_all(&bytes).unwrap();
        });
        let channel = super::Channel::Release;
        for _ in 0..2 {
            let manager = UpdateManager::for_platform(runtime.clone());
            let error = manager
                .download_archive_with_checksum(&appid, channel, &url, &digest, "1.0.0")
                .await
                .unwrap_err();
            assert!(crate::error::is_requires_runtime_upgrade(&error), "{error}");
            assert!(
                manager
                    .has_downloaded_update(&appid, channel)
                    .unwrap()
                    .is_none()
            );
        }
        server.join().unwrap();
    }

    #[test]
    fn archive_names_differ_for_same_named_packages_from_different_urls() {
        let shop = filename_from_url_or_hash("https://cdn.example/shop/app.tar.zst?v=1");
        let chat = filename_from_url_or_hash("https://cdn.example/chat/app.tar.zst?v=1");
        assert!(shop.ends_with("_app.tar.zst"), "{shop}");
        assert!(chat.ends_with("_app.tar.zst"), "{chat}");
        assert_ne!(shop, chat);
        assert!(filename_from_url_or_hash("https://cdn.example/download").ends_with(".tar.zst"));
    }

    fn bundle(runtime: &lingxia_platform::Platform, appid: &str, manifest: &str, page: &str) {
        runtime.put_asset(format!("{appid}/lxapp.json"), manifest.as_bytes().to_vec());
        runtime.put_asset(
            format!("{appid}/pages/home/index.js"),
            page.as_bytes().to_vec(),
        );
    }

    #[test]
    fn a_bundled_install_replaces_the_last_whole_and_keeps_it_when_the_new_one_is_bad() {
        crate::lxapp::metadata::init_for_tests();
        let root = tempfile::tempdir().unwrap();
        let runtime = std::sync::Arc::new(
            lingxia_platform::Platform::new(
                root.path().join("data").display().to_string(),
                root.path().join("cache").display().to_string(),
                "en-US".to_string(),
            )
            .unwrap(),
        );
        let appid = format!("home-{}", uuid::Uuid::new_v4().simple());
        let manifest = |version: &str| {
            format!(
                r#"{{"appId":"{appid}","version":"{version}","pages":[{{"name":"home","path":"pages/home/index"}}]}}"#
            )
        };
        bundle(&runtime, &appid, &manifest("1.0.0"), "v1");
        let installed =
            UpdateManager::install_from_assets(runtime.clone(), &appid, "1.0.0").unwrap();
        std::fs::write(installed.join("stray.js"), "left by 1.0.0").unwrap();

        bundle(&runtime, &appid, &manifest("1.1.0"), "v2");
        let again = UpdateManager::install_from_assets(runtime.clone(), &appid, "1.1.0").unwrap();
        assert_eq!(again, installed);
        let page = installed.join("pages/home/index.js");
        assert_eq!(std::fs::read_to_string(&page).unwrap(), "v2");
        assert!(
            !installed.join("stray.js").exists(),
            "the last install went whole"
        );
        let siblings: Vec<_> = std::fs::read_dir(installed.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".installing") || name.contains(".replaced"))
            .collect();
        assert!(
            siblings.is_empty(),
            "nothing stranded beside it: {siblings:?}"
        );

        let future = manifest("1.2.0").replacen('{', r#"{"minRuntime":"9999.0.0","#, 1);
        bundle(&runtime, &appid, &future, "future");
        assert!(UpdateManager::install_from_assets(runtime.clone(), &appid, "1.2.0").is_err());
        assert_eq!(std::fs::read_to_string(&page).unwrap(), "v2");

        // A bundle that fails validation leaves the working install as it was.
        runtime.put_asset(format!("{appid}/lxapp.json"), b"{".to_vec());
        runtime.put_asset(format!("{appid}/pages/home/index.js"), b"v3".to_vec());
        assert!(UpdateManager::install_from_assets(runtime.clone(), &appid, "1.2.0").is_err());
        assert_eq!(std::fs::read_to_string(&page).unwrap(), "v2");
        assert!(installed.join("lxapp.json").is_file());
    }

    fn install_dir(manifest: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("lxapp.json"), manifest).unwrap();
        dir
    }

    #[test]
    fn downloaded_manifest_must_name_the_expected_app_and_version() {
        let dir = install_dir(
            r#"{"appId":"shop","version":"1.2.0","pages":[{"name":"home","path":"pages/home/index"}]}"#,
        );
        UpdateManager::validate_downloaded_lxapp_manifest("shop", "1.2.0", dir.path()).unwrap();
        assert!(
            UpdateManager::validate_downloaded_lxapp_manifest("other", "1.2.0", dir.path())
                .is_err()
        );
        assert!(
            UpdateManager::validate_downloaded_lxapp_manifest("shop", "1.1.0", dir.path()).is_err()
        );
    }

    #[test]
    fn a_package_this_runtime_cannot_read_is_incompatible() {
        let pages = r#""pages":[{"name":"home","path":"pages/home/index"}]"#;
        let (major, minor) = lingxia_update::OLDEST_READABLE_PACKAGE_LINE;
        let older = format!("{major}.{}.0", minor - 1);
        for manifest in [
            format!(r#"{{"appId":"shop","version":"1.2.0","minRuntime":"{older}",{pages}}}"#),
            format!(
                r#"{{"appId":"shop","version":"1.2.0",{pages},"tabBar":{{"style":{{}},"list":[]}}}}"#
            ),
        ] {
            let dir = install_dir(&manifest);
            let error =
                UpdateManager::validate_downloaded_lxapp_manifest("shop", "1.2.0", dir.path())
                    .unwrap_err();
            assert!(
                crate::error::is_app_incompatible(&error),
                "{manifest}: {error:?}"
            );
            assert!(crate::error::is_app_incompatible(
                &lingxia_error::Error::from(super::error_bridge::update_error(error))
            ));
        }
    }

    #[test]
    fn a_package_needing_an_extension_this_host_lacks_asks_for_a_host_update() {
        let manifest = r#"{"appId":"shop","version":"1.2.0","pages":[{"name":"home","path":"pages/home/index"}],"nativeExtensions":{"com.test.absent":"1.0"}}"#;
        let dir = install_dir(manifest);
        let error = UpdateManager::validate_downloaded_lxapp_manifest("shop", "1.2.0", dir.path())
            .unwrap_err();
        assert!(
            crate::error::is_requires_runtime_upgrade(&error),
            "{error:?}"
        );
        assert!(error.to_string().contains("com.test.absent"), "{error}");
    }
}
