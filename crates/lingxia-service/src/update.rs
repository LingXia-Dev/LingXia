// Update work runs as detached background tasks on the executor; the join
// handle is intentionally dropped (fire-and-forget).
#![allow(clippy::let_underscore_future)]

use crate::package_download::{self, partial_download_len};
use lingxia_platform::Platform;
use lingxia_platform::traits::prelude::*;
use lingxia_platform::traits::update::StoreUpdate;
pub use lingxia_platform::traits::update::{StorePrompt, StoreUpdateInfo};
use lingxia_provider::BoxFuture;
use lingxia_update::AppUpdateHost;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

pub use lingxia_update::{
    AppUpdateApply, AppUpdateEvent, AppUpdateEventReceiver, AppUpdateProgressReporter,
    AppUpdateStage, UpdateError, UpdatePackageInfo, UpdateProvider, UpdateTarget, Version,
    VersionError, subscribe_app_update_events,
};

pub type HostAppInstaller = dyn Fn(&Path) -> Result<(), UpdateError> + Send + Sync + 'static;

static HOST_APP_INSTALLER: OnceLock<RwLock<Option<Arc<HostAppInstaller>>>> = OnceLock::new();
static CUSTOM_HOST_UPDATE: AtomicBool = AtomicBool::new(false);

/// Control claimed custom host updates (`claimCustomUpdate` or `apply()`).
/// From here the built-in auto-flow must not prompt or download — JS owns apply().
pub fn claim_custom_host_update() {
    CUSTOM_HOST_UPDATE.store(true, Ordering::SeqCst);
}

pub fn custom_host_update_claimed() -> bool {
    CUSTOM_HOST_UPDATE.load(Ordering::SeqCst)
}

fn host_app_installer_slot() -> &'static RwLock<Option<Arc<HostAppInstaller>>> {
    HOST_APP_INSTALLER.get_or_init(|| RwLock::new(None))
}

/// Registers a custom host app installer. Replaces any previously registered
/// installer. The installer receives the downloaded and verified package path
/// and is responsible for completing installation; returning `Ok(())` marks the
/// install as handled and skips the platform default installer.
pub fn set_host_app_installer(
    installer: impl Fn(&Path) -> Result<(), UpdateError> + Send + Sync + 'static,
) {
    match host_app_installer_slot().write() {
        Ok(mut guard) => {
            *guard = Some(Arc::new(installer));
        }
        Err(error) => {
            log::warn!("failed to register host app installer: {error}");
        }
    }
}

/// Returns whether a custom installer has been registered.
pub fn has_host_app_installer() -> bool {
    host_app_installer_slot()
        .read()
        .ok()
        .map(|guard| guard.is_some())
        .unwrap_or(false)
}

#[derive(Clone)]
pub struct HostAppUpdateService {
    platform: Arc<Platform>,
    provider: &'static dyn UpdateProvider,
}

impl HostAppUpdateService {
    pub fn new(runtime: Arc<Platform>, provider: &'static dyn UpdateProvider) -> Self {
        Self {
            platform: runtime,
            provider,
        }
    }

    pub async fn check(&self) -> Result<Option<UpdatePackageInfo>, UpdateError> {
        // Store channel still queries the feed: version + notes are the signal
        // that a marketplace update exists. apply() / the auto-flow then open
        // the store instead of downloading.
        let update = lingxia_update::check_app_update(self).await?;
        if let Some(update) = &update {
            validate_host_update_package(update, self.self_update_supported())?;
        }
        Ok(update)
    }

    /// Whether this process may download and self-install. False when the
    /// platform cannot, yaml says `store`, or the OS reports a store install.
    pub fn self_update_supported(&self) -> bool {
        lingxia_host_config::update::self_update_allowed(
            self.platform.installer().is_some(),
            self.platform.installed_from_store(),
        )
    }

    /// Open the platform store page so the user can update through the store.
    /// Returns `true` if a store page was opened.
    pub async fn open_update_store(&self, update: &StoreUpdateInfo) -> bool {
        match self.platform.open_store_listing(update).await {
            Ok(()) => true,
            Err(error) => {
                log::debug!("[lingxia] store listing not opened: {error}");
                false
            }
        }
    }

    /// Prompt the user to open the store. `None` when no prompt was shown.
    pub async fn present_store_update(&self, update: &StoreUpdateInfo) -> Option<StorePrompt> {
        match self.platform.present_store_prompt(update).await {
            Ok(prompt) => Some(prompt),
            Err(error) => {
                log::debug!("[lingxia] store prompt not shown: {error}");
                None
            }
        }
    }

    pub fn apply(&self, update: UpdatePackageInfo) -> AppUpdateApply {
        if !self.self_update_supported() {
            return apply_open_store(self.clone(), update);
        }
        let (apply, sender) = AppUpdateApply::channel();
        let runner = self.clone();
        let _ = rong_rt::RongExecutor::global().spawn(async move {
            let result = async {
                let current_version = runner
                    .current_app_version()
                    .map_err(|error| (AppUpdateStage::Download, error))?;
                lingxia_update::ensure_app_update_candidate_version(
                    &current_version,
                    &update.version,
                )
                .map_err(|error| (AppUpdateStage::Download, error))?;
                lingxia_update::send_app_update_event(
                    &sender,
                    AppUpdateEvent::DownloadStarted {
                        version: update.version.clone(),
                    },
                );

                let path = runner
                    .download_app_update(
                        &update,
                        AppUpdateProgressReporter::scoped(&update.version, sender.clone()),
                    )
                    .await
                    .map_err(|error| (AppUpdateStage::Download, error))?;
                lingxia_update::send_app_update_event(
                    &sender,
                    AppUpdateEvent::Downloaded {
                        version: update.version.clone(),
                    },
                );

                let current_version = runner
                    .current_app_version()
                    .map_err(|error| (AppUpdateStage::Install, error))?;
                lingxia_update::ensure_app_update_candidate_version(
                    &current_version,
                    &update.version,
                )
                .map_err(|error| (AppUpdateStage::Install, error))?;
                let info_json = serde_json::json!({
                    "version": update.version,
                    "releaseNotes": update.release_notes,
                })
                .to_string();
                runner
                    .install_app_update(&path, &info_json)
                    .map_err(|error| (AppUpdateStage::Install, error))?;
                lingxia_update::send_app_update_event(
                    &sender,
                    AppUpdateEvent::InstallRequested {
                        version: update.version.clone(),
                    },
                );
                Ok::<(), (AppUpdateStage, UpdateError)>(())
            }
            .await;
            if let Err((stage, error)) = result {
                log::warn!("Host app update apply failed: {error}");
                lingxia_update::send_app_update_failed(&sender, stage, &error);
            }
        });
        apply
    }
}

fn validate_host_update_package(
    update: &UpdatePackageInfo,
    direct_update: bool,
) -> Result<(), UpdateError> {
    if direct_update {
        if update.url.trim().is_empty() {
            return Err(UpdateError::invalid_parameter(
                "direct app update response requires downloadUrl",
            ));
        }
        if update.checksum_sha256.trim().is_empty() {
            return Err(UpdateError::invalid_parameter(
                "direct app update response requires sha256",
            ));
        }
    }
    Ok(())
}

/// The store-channel offer for `update`.
pub fn store_update_info(update: &UpdatePackageInfo, package_id: Option<&str>) -> StoreUpdateInfo {
    StoreUpdateInfo {
        version: update.version.clone(),
        size: update.size,
        release_notes: update.release_notes.clone(),
        store_url: lingxia_host_config::update::store_update_url(package_id),
    }
}

fn apply_open_store(runner: HostAppUpdateService, update: UpdatePackageInfo) -> AppUpdateApply {
    let (apply, sender) = AppUpdateApply::channel();
    let _ = rong_rt::RongExecutor::global().spawn(async move {
        let package_id = runner.platform.get_app_identifier().ok();
        let info = store_update_info(&update, package_id.as_deref());
        if runner.open_update_store(&info).await {
            lingxia_update::send_app_update_event(
                &sender,
                AppUpdateEvent::StoreOpened {
                    version: update.version,
                },
            );
        } else {
            let error = UpdateError::unsupported(
                "host app store listing is not configured or could not be opened",
            );
            log::warn!("Host app store update failed: {error}");
            lingxia_update::send_app_update_failed(&sender, AppUpdateStage::Install, &error);
        }
    });
    apply
}

impl lingxia_update::AppUpdateHost for HostAppUpdateService {
    fn spawn_detached(&self, task: BoxFuture<'static, ()>) {
        let _ = rong_rt::RongExecutor::global().spawn(task);
    }

    fn store_update_only(&self) -> bool {
        !self.self_update_supported()
    }

    fn current_app_version(&self) -> Result<String, UpdateError> {
        resolve_required_app_version()
            .map(str::to_string)
            .map_err(|error| UpdateError::runtime(error.to_string()))
    }

    fn check_app_update<'a>(
        &'a self,
        current_version: &'a str,
    ) -> BoxFuture<'a, Result<Option<UpdatePackageInfo>, UpdateError>> {
        Box::pin(async move {
            let target = UpdateTarget::app(Some(current_version));
            lingxia_transfer::scope_host_network_owner("update", self.provider.check_update(target))
                .await
                .map_err(UpdateError::from)
        })
    }

    fn download_app_update<'a>(
        &'a self,
        update: &'a UpdatePackageInfo,
        progress: AppUpdateProgressReporter,
    ) -> BoxFuture<'a, Result<PathBuf, UpdateError>> {
        Box::pin(lingxia_transfer::scope_host_network_owner(
            "update",
            download_host_app_update_package(
                self.platform.clone(),
                &update.url,
                &update.checksum_sha256,
                &update.version,
                update.size,
                progress,
            ),
        ))
    }

    fn install_app_update(&self, package_path: &Path, info_json: &str) -> Result<(), UpdateError> {
        if let Some(installer) = host_app_installer_slot()
            .read()
            .ok()
            .and_then(|guard| guard.as_ref().cloned())
        {
            return installer(package_path);
        }

        self.platform
            .require_installer("self-update")
            .and_then(|installer| installer.install_update(package_path, info_json))
            .map_err(|error| {
                UpdateError::runtime(format!("failed to request app update install: {error}"))
            })
    }

    fn log_app_update_warning(&self, detail: &str) {
        log::warn!("{detail}");
    }
}

/// Remove downloaded update packages other than the current target so the
/// cache never accumulates one file per skipped version. Keeps the target's
/// package and its in-progress `.part` resume file, which share the target's
/// extension-free filename prefix. Only touches `app_*` package files, not the
/// `staged/` or `helper/` subdirs the installer manages.
fn prune_stale_app_update_packages(dir: &Path, keep: &str) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if name.starts_with("app_") && !name.starts_with(keep) {
            let _ = fs::remove_file(&path);
        }
    }
}

async fn download_host_app_update_package(
    runtime: Arc<Platform>,
    url: &str,
    checksum_sha256: &str,
    version: &str,
    expected_size: Option<u64>,
    progress: AppUpdateProgressReporter,
) -> Result<PathBuf, UpdateError> {
    log::info!("App update download start: url={url} version={version}");
    let dest_dir = runtime.app_cache_dir().join("lingxia").join("app_updates");
    let _ = fs::create_dir_all(&dest_dir);

    let dest = dest_dir.join(app_update_filename(url, version));
    log::info!("App update download dest: {}", dest.display());

    // Drop previously-downloaded packages for other versions so the cache holds
    // at most one package. Without this, ignoring successive updates (each a new
    // version) accumulates a package file per version (~tens of MB each).
    if let Some(keep) = dest.file_stem().and_then(|name| name.to_str()) {
        prune_stale_app_update_packages(&dest_dir, keep);
    }

    if dest.exists() {
        if let Some(existing_size) = reusable_app_update_package_size(&dest, checksum_sha256) {
            if checksum_sha256.is_empty() {
                log::info!("App update package already downloaded: {}", dest.display());
            } else {
                log::info!(
                    "App update package already downloaded and verified: {}",
                    dest.display()
                );
            }
            progress.report(existing_size, expected_size.or(Some(existing_size)));
            return Ok(dest);
        }
        let _ = fs::remove_file(&dest);
    }

    // Without a size from the release record, the transfer's declared length fills it in.
    let file_size = expected_size.filter(|size| *size > 0);
    progress.report(partial_download_len(&dest), file_size);
    // A server that ignores `Range` resends the whole body after the resumed
    // bytes were counted, so never report past the total.
    let report = |bytes: u64, total: Option<u64>| {
        let total = file_size.or(total);
        progress.report(total.map_or(bytes, |total| bytes.min(total)), total);
    };
    package_download::download_package(url, &dest, checksum_sha256, Some(&report))
        .await
        .map_err(|error| match error {
            package_download::PackageDownloadError::StorageFull(message) => {
                UpdateError::StorageFull(message)
            }
            error => UpdateError::runtime(error.to_string()),
        })?;
    progress.report(
        fs::metadata(&dest).map(|meta| meta.len()).unwrap_or(0),
        file_size.or_else(|| fs::metadata(&dest).ok().map(|meta| meta.len())),
    );
    Ok(dest)
}

fn app_update_filename(url: &str, version: &str) -> String {
    let safe_version = version.replace(['/', '\\'], "_");
    let main = url.split(&['?', '#'][..]).next().unwrap_or(url);
    let seg = main.rsplit('/').next().unwrap_or(main);
    if !seg.is_empty() && seg.contains('.') {
        format!("app_{safe_version}_{seg}")
    } else {
        format!("app_{}_{}.apk", safe_version, hash_url(url))
    }
}

fn resolve_required_app_version() -> Result<&'static str, UpdateError> {
    let product_version = lingxia_host_config::product_version()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            UpdateError::runtime(
                "app check-update requires productVersion, but app context is missing it",
            )
        })?;

    Version::parse(product_version).map_err(|_| {
        UpdateError::runtime(format!(
            "app productVersion is not semantic version: {product_version}"
        ))
    })?;

    Ok(product_version)
}

fn verify_sha256(path: &Path, expected_hex: &str) -> Result<(), UpdateError> {
    if expected_hex.is_empty() {
        return Ok(());
    }
    let actual = package_download::sha256_hex(path)?;
    if actual.eq_ignore_ascii_case(expected_hex) {
        Ok(())
    } else {
        Err(UpdateError::runtime(format!(
            "checksum mismatch: expected {expected_hex}, got {actual}"
        )))
    }
}

fn hash_url(url: &str) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    url.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

fn reusable_app_update_package_size(path: &Path, checksum_sha256: &str) -> Option<u64> {
    let metadata = path.metadata().ok()?;
    if !metadata.is_file() || metadata.len() == 0 {
        return None;
    }
    if !checksum_sha256.is_empty() && verify_sha256(path, checksum_sha256).is_err() {
        return None;
    }
    Some(metadata.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_update_does_not_require_download_url() {
        let update = UpdatePackageInfo {
            version: "1.2.3".into(),
            url: String::new(),
            checksum_sha256: String::new(),
            size: None,
            release_notes: None,
            min_runtime: None,
            authentication: None,
        };

        assert!(validate_host_update_package(&update, false).is_ok());
        assert!(validate_host_update_package(&update, true).is_err());

        let direct_without_sha = UpdatePackageInfo {
            url: "https://example.com/app.zip".into(),
            ..update
        };
        assert!(validate_host_update_package(&direct_without_sha, true).is_err());
    }

    #[test]
    fn prune_preserves_current_package_and_resume_file() {
        let dir = tempfile::tempdir().unwrap();
        let current = dir.path().join("app_1.2.3_package.apk");
        let current_part = current.with_extension("part");
        let stale = dir.path().join("app_1.2.2_package.apk");
        let stale_part = stale.with_extension("part");
        let staged = dir.path().join("staged");

        fs::write(&current, b"package").unwrap();
        fs::write(&current_part, b"partial").unwrap();
        fs::write(&stale, b"old package").unwrap();
        fs::write(&stale_part, b"old partial").unwrap();
        fs::create_dir(&staged).unwrap();

        let keep = current.file_stem().unwrap().to_str().unwrap();
        prune_stale_app_update_packages(dir.path(), keep);

        assert!(current.exists());
        assert!(current_part.exists());
        assert!(!stale.exists());
        assert!(!stale_part.exists());
        assert!(staged.exists());
    }

    #[test]
    fn empty_cached_package_without_checksum_is_not_reused() {
        let dir = tempfile::tempdir().unwrap();
        let package = dir.path().join("app_1.2.3_package.apk");
        fs::write(&package, []).unwrap();

        assert_eq!(reusable_app_update_package_size(&package, ""), None);

        fs::write(&package, b"package").unwrap();
        assert_eq!(
            reusable_app_update_package_size(&package, ""),
            Some(b"package".len() as u64)
        );
    }
}
