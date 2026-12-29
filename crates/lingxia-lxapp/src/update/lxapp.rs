use super::*;
use crate::archive;
use crate::update::error_bridge::update_error;
use lingxia_provider::BoxFuture;
use lingxia_update::{LxAppUpdateHost, UpdateError};

fn emit_update_ready_event(target_appid: &str, channel: Channel, version: &str) {
    let payload = serde_json::json!({
        "version": version,
        "channel": channel.as_str(),
    });
    let _ = publish_app_event(target_appid, "UpdateReady", Some(payload.to_string()));
}

/// An `LxFailure` whose `data` names the update that failed.
fn emit_update_failed_event(
    target_appid: &str,
    channel: Channel,
    pkg: &UpdatePackageInfo,
    error: UpdateError,
) {
    let error = lingxia_error::Error::from(error);
    let mut payload = serde_json::json!({
        "code": error.code(),
        "message": error.message(),
        "data": { "version": pkg.version, "channel": channel.as_str() },
    });
    if let Some(reason) = error.reason() {
        payload["reason"] = reason.into();
    }
    let _ = publish_app_event(target_appid, "UpdateFailed", Some(payload.to_string()));
}

#[derive(Clone)]
struct BoundLxAppUpdateHost {
    platform: Arc<Platform>,
    target_appid: String,
    release_type: Channel,
    current_version_hint: Option<String>,
    // UpdateError folds a failed provider request into an internal error, losing the notice.
    check_error: std::sync::OnceLock<lingxia_error::Error>,
}

impl BoundLxAppUpdateHost {
    fn new(
        platform: Arc<Platform>,
        target_appid: String,
        release_type: Channel,
        current_version_hint: Option<String>,
    ) -> Self {
        Self {
            platform,
            target_appid,
            release_type,
            current_version_hint,
            check_error: Default::default(),
        }
    }

    fn manager(&self) -> UpdateManager {
        UpdateManager::for_platform(self.platform.clone())
    }
}

impl LxAppUpdateHost for BoundLxAppUpdateHost {
    fn spawn_detached(&self, task: BoxFuture<'static, ()>) {
        std::mem::drop(crate::executor::spawn(task));
    }

    fn target_appid(&self) -> &str {
        &self.target_appid
    }

    fn channel(&self) -> Channel {
        self.release_type
    }

    fn is_ota_managed(&self) -> bool {
        lxapp_runtime::is_ota_managed_appid(&self.target_appid)
    }

    fn runtime_version(&self) -> &str {
        crate::SDK_RUNTIME_VERSION
    }

    fn current_version_hint(&self) -> Option<String> {
        self.current_version_hint.clone()
    }

    fn installed_version<'a>(&'a self) -> BoxFuture<'a, Result<Option<String>, UpdateError>> {
        Box::pin(async move {
            self.manager()
                .installed_version(&self.target_appid, self.release_type)
                .map_err(update_error)
        })
    }

    fn installed_checksum<'a>(&'a self) -> BoxFuture<'a, Result<Option<String>, UpdateError>> {
        Box::pin(async move {
            self.manager()
                .installed_checksum(&self.target_appid, self.release_type)
                .map_err(update_error)
        })
    }

    fn is_installed<'a>(&'a self) -> BoxFuture<'a, Result<bool, UpdateError>> {
        Box::pin(async move {
            self.manager()
                .is_installed(&self.target_appid, self.release_type)
                .map_err(update_error)
        })
    }

    fn check_latest_update<'a>(
        &'a self,
        current_version: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<UpdatePackageInfo>, UpdateError>> {
        Box::pin(async move {
            let _ = crate::__private::ON_NETWORK_NEEDED.try_with(|release| release());
            self.manager()
                .check_latest_update(&self.target_appid, self.release_type, current_version)
                .await
                .inspect_err(|error| {
                    use lingxia_error::code;
                    if matches!(error.code(), code::NETWORK | code::TIMEOUT) {
                        let _ = self.check_error.set(error.clone());
                    }
                })
                .map_err(update_error)
        })
    }

    fn check_exact_update<'a>(
        &'a self,
        target_version: &'a str,
    ) -> BoxFuture<'a, Result<Option<UpdatePackageInfo>, UpdateError>> {
        Box::pin(async move {
            self.manager()
                .check_exact_update(&self.target_appid, self.release_type, target_version)
                .await
                .map_err(update_error)
        })
    }

    fn has_downloaded_update<'a>(
        &'a self,
        version: &'a str,
        checksum_sha256: &'a str,
    ) -> BoxFuture<'a, Result<bool, UpdateError>> {
        Box::pin(async move {
            self.manager()
                .downloaded_update_matches(
                    &self.target_appid,
                    self.release_type,
                    version,
                    checksum_sha256,
                )
                .map_err(update_error)
        })
    }

    fn download_update<'a>(
        &'a self,
        update: &'a UpdatePackageInfo,
    ) -> BoxFuture<'a, Result<(), UpdateError>> {
        Box::pin(async move {
            let manager = self.manager();
            let download = manager.download_archive_with_checksum(
                &self.target_appid,
                self.release_type,
                &update.url,
                &update.checksum_sha256,
                &update.version,
            );
            lingxia_transfer::scope_host_network_owner("update", download)
                .await
                .map(|_| ())
                .map_err(update_error)
        })
    }

    fn emit_update_ready(&self, version: &str) -> Result<(), UpdateError> {
        emit_update_ready_event(&self.target_appid, self.release_type, version);
        Ok(())
    }

    fn emit_update_failed(
        &self,
        update: &UpdatePackageInfo,
        error: UpdateError,
    ) -> Result<(), UpdateError> {
        emit_update_failed_event(&self.target_appid, self.release_type, update, error);
        Ok(())
    }

    fn is_bundled_available(&self) -> bool {
        // Host assets belong to release; an explicit draft must come from its feed.
        self.release_type == Channel::Release
            && self
                .platform
                .read_asset(&format!("{}/lxapp.json", self.target_appid))
                .is_ok()
    }

    fn register_builtin_bundle(&self) -> Result<(), UpdateError> {
        lxapp_runtime::register_builtin_asset_bundle(self.target_appid.clone());
        Ok(())
    }

    fn has_update_provider(&self) -> bool {
        crate::provider::has_update_provider()
    }

    fn log_warning(&self, detail: &str) {
        crate::warn!("{}", detail).with_appid(self.target_appid.clone());
    }
}

impl UpdateManager {
    /// Stage a replacement via the ordinary signed update path even when setup
    /// failed before a session could be registered. Activation waits for open.
    pub(crate) fn repair_on_next_open(platform: Arc<Platform>, appid: &str, channel: Channel) {
        if !lxapp_runtime::is_ota_managed_appid(appid) || !crate::provider::has_update_provider() {
            return;
        }
        let host = BoundLxAppUpdateHost::new(platform, appid.to_owned(), channel, None);
        // A failed bundled install is never the baseline for OTA repair.
        lingxia_update::spawn_lxapp_background_update_check(host, None);
    }

    pub(super) fn spawn_background_update_check_internal(
        context_lxapp: Arc<lxapp_runtime::LxApp>,
        target_appid: String,
        release_type: Channel,
        current_version: Option<String>,
    ) {
        let plugin_lxapp = context_lxapp.clone();
        let plugin_appid = target_appid.clone();
        std::mem::drop(crate::executor::spawn(async move {
            if plugin_lxapp.appid == plugin_appid
                && plugin_lxapp.release_type == release_type
                && crate::plugin::check_and_stage_declared_plugin_updates(&plugin_lxapp)
                    .await
                    .is_some()
            {
                emit_update_ready_event(
                    &plugin_appid,
                    release_type,
                    &plugin_lxapp.current_version(),
                );
            }
        }));
        lingxia_update::spawn_lxapp_background_update_check(
            BoundLxAppUpdateHost::new(
                context_lxapp.platform.clone(),
                target_appid,
                release_type,
                current_version.clone(),
            ),
            current_version,
        );
    }

    /// Check for updates using the registered Provider.
    /// Returns no update if no provider is registered.
    pub async fn check_update(
        &self,
        lxappid: &str,
        release_type: Channel,
        query: LxAppUpdateQuery,
    ) -> Result<Option<UpdatePackageInfo>, lingxia_error::Error> {
        lxapp_runtime::refuse_registered_owner(lxappid)?;
        let provider = crate::get_provider();
        let keys = lingxia_update::embedded_update_public_keys();
        if !lingxia_update::check_package_update_enabled("lxapp", &keys) {
            return Ok(None);
        }
        let exact_version = match &query {
            LxAppUpdateQuery::TargetVersion(version) => Some(version.clone()),
            LxAppUpdateQuery::Latest { .. } => None,
        };
        let target = UpdateTarget::lxapp(lxappid, release_type, query);
        let checked =
            lingxia_transfer::scope_host_network_owner("update", provider.check_update(target));
        let package = checked.await.map_err(|e| {
            crate::error!("check_update failed: {}", e).with_appid(lxappid);
            provider_error(&e)
        })?;
        let Some(package) = package else {
            return Ok(None);
        };
        let verified = lingxia_update::verify_checked_update(
            package,
            &lingxia_update::UpdateVerifyTarget {
                kind: "lxapp".into(),
                target_id: lxappid.to_string(),
                channel: release_type.as_str().to_string(),
                platform: "any".into(),
                exact_version,
            },
            &keys,
        )
        .map_err(|e| lingxia_error::Error::invalid_arg(e.to_string()))?;
        if release_type == Channel::Release
            && metadata::get(lxappid, release_type)?
                .is_some_and(|r| r.refuses_release(&verified.version))
        {
            return Ok(None);
        }
        Ok(Some(verified))
    }

    async fn check_latest_update(
        &self,
        lxappid: &str,
        release_type: Channel,
        current_version: Option<&str>,
    ) -> Result<Option<UpdatePackageInfo>, lingxia_error::Error> {
        self.check_update(
            lxappid,
            release_type,
            LxAppUpdateQuery::latest(current_version),
        )
        .await
    }

    async fn check_exact_update(
        &self,
        lxappid: &str,
        release_type: Channel,
        target_version: &str,
    ) -> Result<Option<UpdatePackageInfo>, lingxia_error::Error> {
        self.check_update(
            lxappid,
            release_type,
            LxAppUpdateQuery::target_version(target_version),
        )
        .await
    }

    /// Spawn a background update check for a known lxapp on `release_type`.
    pub fn spawn_lxapp_update_check(target_appid: String, release_type: Channel) {
        let Some(lxapp) = lxapp_runtime::try_get(&target_appid) else {
            crate::warn!(
                "LxApp '{}' not found for background update check",
                target_appid
            );
            return;
        };

        if !lxapp.is_ota_managed() {
            return;
        }

        if lxapp.release_type != release_type {
            return;
        }

        UpdateManager::spawn_background_update_check_internal(
            lxapp.clone(),
            target_appid,
            release_type,
            Some(lxapp.current_version()),
        );
    }

    /// `update.checkInterval`: re-check whichever home lxapp is live after
    /// each interval, so a long-running process still picks up new versions
    /// and retries a failed check. Started once, by the first home check.
    pub(crate) fn start_home_update_poll() {
        static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let Some(interval) = lingxia_host_config::update::check_interval() else {
            return;
        };
        if STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        std::mem::drop(crate::executor::spawn(lingxia_update::run_periodic_checks(
            interval,
            || async {
                // Looked up each time: a channel switch replaces the instance.
                let home = lingxia_host_config::home_app_id().and_then(lxapp_runtime::try_get);
                if let Some(home) = home {
                    UpdateManager::spawn_background_update_check(home);
                }
                std::ops::ControlFlow::Continue(())
            },
        )));
    }

    /// Spawn a background check to download newer packages for the given app.
    pub fn spawn_background_update_check(lxapp: Arc<lxapp_runtime::LxApp>) {
        if !lxapp.is_ota_managed() {
            return;
        }

        let target_appid = lxapp.appid.clone();
        let release_type = lxapp.release_type;
        UpdateManager::spawn_background_update_check_internal(
            lxapp.clone(),
            target_appid,
            release_type,
            Some(lxapp.current_version()),
        );
    }

    /// Apply a previously downloaded update without requiring an LxApp instance.
    /// Safe to call before the LxApp object exists (navigation startup).
    pub(crate) fn apply_downloaded_update(
        runtime: Arc<Platform>,
        lxappid: &str,
        release_type: Channel,
    ) -> Result<(), lingxia_error::Error> {
        Self::apply_selected_update(runtime, lxappid, release_type, None)
    }

    pub(crate) fn apply_selected_update(
        runtime: Arc<Platform>,
        lxappid: &str,
        release_type: Channel,
        target: Option<&str>,
    ) -> Result<(), lingxia_error::Error> {
        lxapp_runtime::refuse_registered_owner(lxappid)?;
        let downloaded = match metadata::downloaded_get(lxappid, release_type)? {
            Some(rec) if target.is_some_and(|v| v != rec.version.to_version_string()) => {
                return Err(lingxia_error::Error::invalid_state(
                    "target update superseded",
                ));
            }
            Some(rec) => rec,
            None => return Ok(()),
        };

        let archive_path = PathBuf::from(&downloaded.zip_path);
        let _archive_guard = crate::cache::protect_from_cleanup([archive_path.clone()]);
        if !archive_path.exists() {
            metadata::downloaded_remove_if_current(&downloaded)?;
            return Ok(());
        }

        // A host upgrade may have installed a newer bundled home since staging.
        let installed = metadata::get(lxappid, release_type)?;
        if let Some(current) = &installed
            && !downloaded.version.should_replace(
                release_type,
                downloaded.checksum_sha256.as_deref(),
                current.high_water(),
                current.checksum_sha256.as_deref(),
            )
        {
            return metadata::downloaded_remove_if_current(&downloaded);
        }
        let previous_path = installed.map(|rec| PathBuf::from(rec.install_path));

        if let Some(sha) = &downloaded.checksum_sha256
            && let Err(err) = archive::verify_sha256(&archive_path, sha)
        {
            metadata::downloaded_remove_if_current(&downloaded)?;
            return Err(err);
        }
        let version = downloaded.version.to_version_string();
        let (install_path, _cleanup_protection) = match Self::install_archive_to_dir(
            &runtime,
            lxappid,
            release_type,
            &version,
            &archive_path,
        ) {
            Ok(path) => path,
            Err(error) => {
                // A corrupt or unreadable download must not stick: the next
                // open should fetch a fresh archive instead of failing on
                // the same bytes forever.
                let _ = metadata::downloaded_remove_if_current(&downloaded);
                return Err(error);
            }
        };

        if let Err(e) = Self::validate_downloaded_lxapp_manifest(lxappid, &version, &install_path)
            .and_then(|config| {
                crate::plugin::snapshot::open(&install_path, &config, downloaded.snapshot.as_ref())
            })
        {
            if let Err(cleanup_err) = fs::remove_dir_all(&install_path) {
                crate::error!(
                    "Failed to rollback invalid downloaded update at {}: {}",
                    install_path.display(),
                    cleanup_err
                )
                .with_appid(lxappid);
            }
            let _ = metadata::downloaded_remove_if_current(&downloaded);
            return Err(e);
        }

        let checksum = downloaded
            .checksum_sha256
            .clone()
            .or_else(|| archive::sha256_hex(&archive_path).ok());
        if let Err(e) = Self::record_install_metadata(
            lxappid,
            release_type,
            &version,
            &install_path,
            checksum.as_deref(),
            Some(&downloaded),
            None,
        ) {
            if let Err(cleanup_err) = fs::remove_dir_all(&install_path) {
                crate::error!(
                    "Failed to rollback downloaded update at {}: {}",
                    install_path.display(),
                    cleanup_err
                )
                .with_appid(lxappid);
            }
            return Err(e);
        }

        if release_type == Channel::Draft
            && let Some(prev) = previous_path
            && prev.exists()
            && prev != install_path
        {
            let _ = fs::remove_dir_all(&prev);
        }

        if release_type == Channel::Release {
            lxapp_runtime::forget_builtin_bundle_source(lxappid);
        }
        Ok(())
    }
}

/// Ensure the target app is installed at least once (first-launch preparation).
///
/// A bundled target is registered directly. Otherwise this checks for an
/// available package and downloads it. Downloaded archives are recorded in
/// metadata and applied when creating/opening the app (see
/// `LxApps::get_or_init_lxapp`).
pub async fn ensure_first_install(
    current_lxapp: &Arc<lxapp_runtime::LxApp>,
    target_appid: &str,
    release_type: Channel,
) -> Result<(), lingxia_error::Error> {
    lxapp_runtime::refuse_registered_owner(target_appid)?;
    // A dev-served app id is installed once its source is registered. Instance
    // creation registers it too, but after this check would have refused it.
    // The fetch blocks, so it runs off the opener's thread.
    #[cfg(feature = "dev")]
    {
        let appid = target_appid.to_string();
        let _ =
            tokio::task::spawn_blocking(move || lxapp_runtime::prepare_dev_bundle_source(&appid))
                .await;
    }
    let host = BoundLxAppUpdateHost::new(
        current_lxapp.platform.clone(),
        target_appid.to_string(),
        release_type,
        None,
    );
    lingxia_update::ensure_lxapp_first_install(&host)
        .await
        .map_err(|error| {
            host.check_error
                .into_inner()
                .unwrap_or_else(|| error.into())
        })
}

/// Ensure a specific target version package is prepared before opening.
///
/// Policy:
/// - Older than the installed version: rejected, downgrades are not supported.
/// - Already installed with the same version: no-op unless a same-version
///   draft republish has a different checksum.
/// - Otherwise download that exact version.
/// - Downloaded archive is applied when app instance is (re)opened.
pub async fn ensure_target_version_ready(
    current_lxapp: &Arc<lxapp_runtime::LxApp>,
    target_appid: &str,
    release_type: Channel,
    target_version: &str,
) -> Result<(), lingxia_error::Error> {
    lxapp_runtime::refuse_registered_owner(target_appid)?;
    if let Some(app) = lxapp_runtime::try_get(target_appid)
        && app.status() != lxapp_runtime::LxAppSessionStatus::Closed
    {
        app.require_version(release_type, target_version)?;
    }
    lingxia_update::ensure_lxapp_target_version_ready(
        &BoundLxAppUpdateHost::new(
            current_lxapp.platform.clone(),
            target_appid.to_string(),
            release_type,
            None,
        ),
        target_version,
    )
    .await
    .map_err(Into::into)
}

/// Prepare an lxapp package so shell surfaces can open it immediately.
pub async fn prepare_lxapp_open(
    target_appid: &str,
    release_type: Channel,
) -> Result<(), lingxia_error::Error> {
    let home_appid = lingxia_host_config::home_app_id()
        .map(str::to_string)
        .ok_or_else(|| lingxia_error::Error::internal("host app config is not initialized"))?;

    let Some(home_lxapp) = lxapp_runtime::try_get(&home_appid) else {
        // Opening the home app itself after its session failed to load
        // (say, a development bundle caught mid-rebuild) is how it recovers;
        // it ships with the host and has nothing to install.
        if target_appid == home_appid {
            lxapp_runtime::ensure_lxapp_ready(target_appid, release_type).await?;
            return Ok(());
        }
        return Err(lingxia_error::Error::not_found(format!(
            "home lxapp '{home_appid}' not found"
        )));
    };

    // A suspended app must not open, installed or not, so the registry gate
    // runs before the installer would otherwise fetch it to disk.
    lxapp_runtime::registry::ensure_open_allowed(target_appid).await?;
    ensure_first_install(&home_lxapp, target_appid, release_type).await?;
    lxapp_runtime::ensure_lxapp_ready(target_appid, release_type).await?;
    Ok(())
}

pub fn schedule_lxapp_update_check(target_appid: &str, release_type: Channel) {
    UpdateManager::spawn_lxapp_update_check(target_appid.to_string(), release_type);
}
