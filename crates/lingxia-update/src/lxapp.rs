use crate::{
    BoxFuture, Channel, LxAppUpdateQuery, RuntimeCompatibilityError, UpdatePackageInfo,
    UpdateTarget, Version,
};
use std::time::Duration;
use tokio::time::timeout;

use super::error::UpdateError;

#[cfg(test)]
mod tests;

// Outer ceiling. The actual HTTP timeouts are owned by the registered
// `UpdateProvider`; this wrapper exists only as a fail-safe when a
// misbehaving provider forgets to set its own deadline. Keep it strictly
// larger than any reasonable provider timeout so this layer never preempts
// the provider's own error reporting.
const FOREGROUND_UPDATE_CHECK_TIMEOUT: Duration = Duration::from_secs(15);

pub trait LxAppUpdateHost: Clone + Send + Sync + 'static {
    fn spawn_detached(&self, task: BoxFuture<'static, ()>);
    fn target_appid(&self) -> &str;
    fn channel(&self) -> Channel;
    /// Whether the target's bundle is managed by the update system. False for a
    /// bundle served live from a local path, which has no installed package.
    fn is_ota_managed(&self) -> bool;
    fn runtime_version(&self) -> &str;
    fn current_version_hint(&self) -> Option<String>;
    fn installed_version<'a>(&'a self) -> BoxFuture<'a, Result<Option<String>, UpdateError>>;
    fn installed_checksum<'a>(&'a self) -> BoxFuture<'a, Result<Option<String>, UpdateError>>;
    fn is_installed<'a>(&'a self) -> BoxFuture<'a, Result<bool, UpdateError>>;
    fn check_latest_update<'a>(
        &'a self,
        current_version: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<UpdatePackageInfo>, UpdateError>>;
    fn check_exact_update<'a>(
        &'a self,
        target_version: &'a str,
    ) -> BoxFuture<'a, Result<Option<UpdatePackageInfo>, UpdateError>>;
    fn has_downloaded_update<'a>(
        &'a self,
        version: &'a str,
        checksum_sha256: &'a str,
    ) -> BoxFuture<'a, Result<bool, UpdateError>>;
    fn download_update<'a>(
        &'a self,
        update: &'a UpdatePackageInfo,
    ) -> BoxFuture<'a, Result<(), UpdateError>>;
    fn emit_update_ready(&self, version: &str) -> Result<(), UpdateError>;
    fn emit_update_failed(
        &self,
        update: &UpdatePackageInfo,
        error: UpdateError,
    ) -> Result<(), UpdateError>;
    fn is_bundled_available(&self) -> bool;
    fn register_builtin_bundle(&self) -> Result<(), UpdateError>;
    fn has_update_provider(&self) -> bool;
    fn log_warning(&self, detail: &str);
}

pub fn lxapp_update_scope_key(target_appid: &str, release_type: Channel) -> String {
    UpdateTarget::lxapp(
        target_appid,
        release_type,
        LxAppUpdateQuery::latest(None::<String>),
    )
    .scope_key()
}

fn request_lock<H: LxAppUpdateHost>(host: &H) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    crate::package_update_lock(lxapp_update_scope_key(host.target_appid(), host.channel()))
}

async fn with_foreground_update_timeout<T, F>(future: F, context: &str) -> Result<T, UpdateError>
where
    F: std::future::Future<Output = Result<T, UpdateError>>,
{
    match timeout(FOREGROUND_UPDATE_CHECK_TIMEOUT, future).await {
        Ok(result) => result,
        Err(_) => Err(UpdateError::runtime(format!(
            "{} timed out after {}s",
            context,
            FOREGROUND_UPDATE_CHECK_TIMEOUT.as_secs()
        ))),
    }
}

fn runtime_compatibility_to_update_error(error: RuntimeCompatibilityError) -> UpdateError {
    match error {
        RuntimeCompatibilityError::InvalidCurrentRuntimeVersion { .. } => {
            UpdateError::runtime(error.to_string())
        }
        RuntimeCompatibilityError::InvalidMinRuntime { .. } => {
            UpdateError::invalid_parameter(error.to_string())
        }
        RuntimeCompatibilityError::RequiresRuntimeUpgrade { .. } => {
            UpdateError::requires_runtime_upgrade(error.to_string())
        }
    }
}

fn ensure_runtime_version_compatible<H: LxAppUpdateHost>(
    host: &H,
    pkg: &UpdatePackageInfo,
) -> Result<(), UpdateError> {
    Version::parse(&pkg.version)
        .map_err(|_| UpdateError::invalid_parameter("invalid lxapp update version"))?;
    // The service may raise the advertised floor. Only the authenticated
    // archive can identify its own format and readable package line.
    pkg.ensure_runtime_compatible(host.runtime_version(), host.target_appid())
        .map_err(runtime_compatibility_to_update_error)
}

pub fn spawn_background_update_check<H: LxAppUpdateHost>(host: H, current_version: Option<String>) {
    let runner = host.clone();
    host.spawn_detached(Box::pin(async move {
        let Ok(_active_check) = request_lock(&runner).try_lock_owned() else {
            return;
        };

        let resolved_current_version = match current_version {
            Some(version) => Some(version),
            None => match runner.installed_version().await {
                Ok(version) => version,
                Err(error) => {
                    runner.log_warning(&format!(
                        "Failed to resolve installed version for {}: {}",
                        runner.target_appid(),
                        error
                    ));
                    None
                }
            },
        };

        let update = match runner
            .check_latest_update(resolved_current_version.as_deref())
            .await
        {
            Ok(update) => update,
            Err(error) => {
                runner.log_warning(&format!(
                    "Background update check failed for {}: {}",
                    runner.target_appid(),
                    error
                ));
                None
            }
        };

        let Some(pkg) = update else {
            return;
        };

        let installed_checksum = match runner.installed_checksum().await {
            Ok(checksum) => checksum,
            Err(error) => {
                runner.log_warning(&format!(
                    "Failed to resolve installed checksum for {}: {}",
                    runner.target_appid(),
                    error
                ));
                None
            }
        };
        if !pkg.should_replace(
            runner.channel(),
            resolved_current_version.as_deref(),
            installed_checksum.as_deref(),
        ) {
            return;
        }

        if let Err(error) = ensure_runtime_version_compatible(&runner, &pkg) {
            let _ = runner.emit_update_failed(&pkg, error);
            return;
        }

        match runner
            .has_downloaded_update(&pkg.version, &pkg.checksum_sha256)
            .await
        {
            Ok(true) => {
                let _ = runner.emit_update_ready(&pkg.version);
            }
            Ok(false) => match runner.download_update(&pkg).await {
                Ok(()) => {
                    let _ = runner.emit_update_ready(&pkg.version);
                }
                Err(error) => {
                    let _ = runner.emit_update_failed(&pkg, error);
                }
            },
            Err(error) => {
                let _ = runner.emit_update_failed(&pkg, error);
            }
        }
    }));
}

pub async fn ensure_first_install<H: LxAppUpdateHost>(host: &H) -> Result<(), UpdateError> {
    if !host.is_ota_managed() {
        return Ok(());
    }

    // A background check holds the request lock through network I/O.
    // Only a missing install needs to join that queue and recheck after waiting.
    if host.is_installed().await? {
        return Ok(());
    }
    let _request = request_lock(host).lock_owned().await;
    if host.is_installed().await? {
        return Ok(());
    }

    if host.is_bundled_available() {
        host.register_builtin_bundle()?;
        return Ok(());
    }

    if !host.has_update_provider() {
        return Err(UpdateError::not_installed(format!(
            "lxapp '{}' is not installed; remote install unavailable",
            host.target_appid()
        )));
    }

    let pkg = with_foreground_update_timeout(
        host.check_latest_update(None),
        &format!("first install update check for {}", host.target_appid()),
    )
    .await?
    .ok_or_else(|| {
        UpdateError::not_found(format!(
            "lxapp '{}' package not found ({})",
            host.target_appid(),
            host.channel().as_str()
        ))
    })?;

    ensure_runtime_version_compatible(host, &pkg)?;
    host.download_update(&pkg).await
}

pub async fn ensure_target_version_ready<H: LxAppUpdateHost>(
    host: &H,
    target_version: &str,
) -> Result<(), UpdateError> {
    let target_version = target_version.trim();
    if target_version.is_empty() {
        return Err(UpdateError::invalid_parameter(
            "targetVersion cannot be empty",
        ));
    }

    let target = Version::parse(target_version).map_err(|_| {
        UpdateError::invalid_parameter(format!(
            "targetVersion must be semantic version: {}",
            target_version
        ))
    })?;

    if host.channel() == Channel::Release
        && host.is_installed().await?
        && host.installed_version().await?.as_deref() == Some(target_version)
    {
        return Ok(());
    }
    let _request = request_lock(host).lock_owned().await;
    let is_installed = host.is_installed().await?;
    let current_version = if is_installed {
        host.installed_version().await?
    } else {
        None
    };

    let republish = host.channel() == Channel::Draft;
    if let Some(installed) = current_version.as_deref() {
        // Versions never go down, an explicit target included.
        if Version::parse(installed.trim()).is_ok_and(|installed| target < installed) {
            return Err(UpdateError::invalid_parameter(format!(
                "targetVersion {target_version} is older than installed {installed}; downgrades are not supported"
            )));
        }
        if installed.trim() == target_version && (!republish || !host.is_ota_managed()) {
            return Ok(());
        }
    }

    let pkg = with_foreground_update_timeout(
        host.check_exact_update(target_version),
        &format!(
            "exact version update check for {}@{}",
            host.target_appid(),
            target_version
        ),
    )
    .await?
    .ok_or_else(|| {
        UpdateError::not_found(format!(
            "No package available for {}@{} ({})",
            host.target_appid(),
            target_version,
            host.channel().as_str()
        ))
    })?;

    if pkg.version != target_version {
        return Err(UpdateError::invalid_parameter(
            "update does not match targetVersion",
        ));
    }
    ensure_runtime_version_compatible(host, &pkg)?;

    // Reaching here at the installed version means a same-version republish
    // may apply; skip only when this very package is already installed.
    if republish {
        let installed_checksum = host.installed_checksum().await?;
        if pkg.matches_installed(current_version.as_deref(), installed_checksum.as_deref()) {
            return Ok(());
        }
    }

    if host
        .has_downloaded_update(&pkg.version, &pkg.checksum_sha256)
        .await?
    {
        return Ok(());
    }

    host.download_update(&pkg).await
}
