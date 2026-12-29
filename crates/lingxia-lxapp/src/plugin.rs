//! Plugin management module for LingXia (`lxplugin`).
//!
//! Plugins are owned per host lxapp variant (`fingermark`) under:
//! `lingxia/plugins/<fingermark>/<lxPluginId>/<version>-<ts>/`
//! Internal runtime page/resource paths use the reserved prefix:
//! `lxplugin/<lxPluginId>/<path>` and `lx://lxplugin/<lxPluginId>/<path>`.

pub(crate) mod snapshot;

use crate::archive;
use crate::cache::{CleanupProtection, protect_from_cleanup, touch_modified_time};
use crate::lxapp::config::{
    DEFAULT_MAX_TEXT_SCALE, LxAppLogicEntry, LxAppPageEntry, LxPlugin, TEXT_SCALE_LIMITS,
    is_reserved_plugin_prefix, is_safe_plugin_component,
};
use crate::lxapp::metadata::{self, InstalledPluginRecord, PendingPluginRecord};
use crate::lxapp::page_chrome::AppearancePreference;
use crate::lxapp::uri as lx_uri;
use crate::lxapp::{Channel, LINGXIA_DIR, LXAPPS_DIR, PLUGINS_DIR, lxapp_fingermark};
use crate::page::config::PageRenderer;
use crate::plugin_install_error;
use crate::provider::provider_error;
use crate::{info, warn};
use dashmap::DashMap;
use lingxia_platform::Platform;
use lingxia_platform::traits::prelude::*;
use lingxia_provider::ProviderErrorCode;
use lingxia_update::{PluginVersionReq, SemanticVersion, UpdatePackageInfo, UpdateTarget, Version};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::watch;

static STAGING_NONCE: AtomicU64 = AtomicU64::new(1);

/// Manifest loaded from a plugin package's `lxplugin.json`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[allow(non_snake_case)]
pub(crate) struct LxPluginManifest {
    #[serde(default, rename = "lxPluginId")]
    pub lx_plugin_id: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub minRuntime: Option<String>,
    #[serde(default)]
    pub logic: Option<LxAppLogicEntry>,
    #[serde(default)]
    pub pages: Vec<LxAppPageEntry>,
    #[serde(default)]
    pub renderer: PageRenderer,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub appearance: AppearancePreference,
    #[serde(default)]
    pub maxTextScale: Option<f64>,
}

impl LxPluginManifest {
    pub fn from_value(value: Value) -> Result<Self, serde_json::Error> {
        use serde::de::Error as DeError;
        let mut manifest: Self = serde_json::from_value(value)?;
        manifest.validate().map_err(DeError::custom)?;
        Ok(manifest)
    }

    pub fn from_dir(dir: &Path) -> Result<Self, lingxia_error::Error> {
        let manifest_path = dir.join("lxplugin.json");
        let raw = fs::read_to_string(&manifest_path).map_err(|e| {
            lingxia_error::Error::invalid_data(format!("{}: {}", manifest_path.display(), e))
        })?;
        let json: Value = serde_json::from_str(&raw).map_err(|e| {
            lingxia_error::Error::invalid_data(format!("{}: {}", manifest_path.display(), e))
        })?;
        let manifest = Self::from_value(json).map_err(|e| {
            crate::error::app_incompatible(format!("{}: {}", manifest_path.display(), e))
        })?;
        manifest.ensure_runtime_satisfies(crate::SDK_RUNTIME_VERSION)?;
        Ok(manifest)
    }

    fn validate(&mut self) -> Result<(), String> {
        let id = self.lx_plugin_id.trim();
        if !is_safe_plugin_component(id) {
            return Err(format!(
                r#""lxPluginId" must be a non-empty safe identifier: {:?}"#,
                self.lx_plugin_id
            ));
        }
        self.lx_plugin_id = id.to_string();

        let version = self.version.trim();
        Version::parse(version).map_err(|_| {
            r#""version" in lxplugin.json must be a semantic version (major.minor.patch)"#
                .to_string()
        })?;
        self.version = version.to_string();

        if let Some(min_runtime) = self.minRuntime.as_mut() {
            let trimmed = min_runtime.trim();
            if trimmed.is_empty() {
                self.minRuntime = None;
            } else {
                Version::parse(trimmed).map_err(|_| {
                    r#""minRuntime" in lxplugin.json must be a semantic version (major.minor.patch)"#
                        .to_string()
                })?;
                *min_runtime = trimmed.to_string();
            }
        }

        if self
            .maxTextScale
            .is_some_and(|max| !TEXT_SCALE_LIMITS.contains(&max))
        {
            return Err(r#""maxTextScale" must be between 1.0 and 3.0"#.to_string());
        }

        if let Some(LxAppLogicEntry::Entry(entry)) = &mut self.logic {
            let trimmed = entry.trim();
            if trimmed.is_empty() || !is_safe_rel_path(trimmed) {
                return Err(format!(
                    r#""logic" entry must stay within the plugin package: {:?}"#,
                    entry
                ));
            }
            *entry = trimmed.to_string();
        }

        let mut names = BTreeSet::new();
        for page in &self.pages {
            if page.name.is_empty()
                || page.name.starts_with('-')
                || !page
                    .name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                return Err(format!(
                    r#""pages" entry name must use letters, numbers, '_' or '-': {:?}"#,
                    page.name
                ));
            }
            if !names.insert(page.name.as_str()) {
                return Err(format!(
                    r#""pages" entry name must be unique: {:?}"#,
                    page.name
                ));
            }
            if !is_safe_rel_path(&page.path)
                || !lingxia_surface::WebTag::is_page_path(&page.path)
                || is_reserved_plugin_prefix(&page.name)
                || is_reserved_plugin_prefix(&page.path)
            {
                return Err(format!(
                    r#""pages" entry path is invalid in lxplugin.json: {:?}"#,
                    page.path
                ));
            }
        }
        Ok(())
    }

    pub fn ensure_runtime_satisfies(
        &self,
        runtime_version: &str,
    ) -> Result<(), lingxia_error::Error> {
        let required = lingxia_update::ensure_package_line_readable(
            self.minRuntime.as_deref(),
            &self.lx_plugin_id,
            &self.version,
        )?;
        lingxia_update::ensure_runtime_satisfies(
            required,
            runtime_version,
            &self.lx_plugin_id,
            &self.version,
        )
        .map_err(needs_newer_runtime)
    }

    pub fn logic_entry(&self) -> Option<String> {
        match &self.logic {
            Some(LxAppLogicEntry::Enabled(false)) => None,
            Some(LxAppLogicEntry::Enabled(true)) | None => Some("logic.js".to_string()),
            Some(LxAppLogicEntry::Entry(entry)) => Some(entry.clone()),
        }
    }

    pub fn max_text_scale(&self) -> f64 {
        self.maxTextScale.unwrap_or(DEFAULT_MAX_TEXT_SCALE)
    }

    pub fn page_path_by_name(&self, name: &str) -> Option<String> {
        self.pages
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.path.clone())
    }

    pub fn page_name_by_path(&self, rel_path: &str) -> Option<String> {
        fn stem(path: &str) -> &str {
            let file_start = path.rfind('/').map_or(0, |slash| slash + 1);
            match path[file_start..].rfind('.') {
                Some(dot) => &path[..file_start + dot],
                None => path,
            }
        }
        let wanted = stem(rel_path.trim_start_matches('/'));
        self.pages
            .iter()
            .find(|p| stem(p.path.trim_start_matches('/')) == wanted)
            .map(|p| p.name.clone())
    }
}

fn is_safe_rel_path(path: &str) -> bool {
    let trimmed = path.trim();
    !trimmed.is_empty()
        && !trimmed.contains('\\')
        && !Path::new(trimmed).is_absolute()
        && Path::new(trimmed)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

/// A plugin resolved and locked for a single `LxApp` session.
#[derive(Debug, Clone)]
pub(crate) struct LockedPlugin {
    pub plugin_id: String,
    pub dir: PathBuf,
    pub manifest: LxPluginManifest,
    _protection: Arc<CleanupProtection>,
}

impl LockedPlugin {
    pub fn new(plugin_id: String, dir: PathBuf, manifest: LxPluginManifest) -> Self {
        let protection = Arc::new(protect_from_cleanup([dir.clone()]));
        Self {
            plugin_id,
            dir,
            manifest,
            _protection: protection,
        }
    }

    pub fn logic_js_path(&self) -> Option<PathBuf> {
        let entry = self.manifest.logic_entry()?;
        let path = self.dir.join(entry);
        path.is_file().then_some(path)
    }
}

/// Dev-session local plugin directory overrides keyed by `(host_appid, plugin_id)`.
static DEV_PLUGIN_OVERRIDES: OnceLock<DashMap<(String, String), PathBuf>> = OnceLock::new();

fn dev_overrides() -> &'static DashMap<(String, String), PathBuf> {
    DEV_PLUGIN_OVERRIDES.get_or_init(DashMap::new)
}

pub fn register_dev_plugin_source(
    host_appid: impl Into<String>,
    plugin_id: impl Into<String>,
    dir: PathBuf,
) {
    let host_appid = host_appid.into();
    if let Err(error) = crate::lxapp::refuse_registered_owner(&host_appid) {
        warn!("{}", error);
        return;
    }
    dev_overrides().insert((host_appid, plugin_id.into()), dir);
}

pub fn clear_dev_plugin_sources_for_app(host_appid: &str) {
    dev_overrides().retain(|(app, _), _| app != host_appid);
}

pub(crate) fn dev_plugin_source_for(host_appid: &str, plugin_id: &str) -> Option<PathBuf> {
    if crate::lxapp::is_registered_owner(host_appid) {
        return None;
    }
    dev_overrides()
        .get(&(host_appid.to_string(), plugin_id.to_string()))
        .map(|entry| entry.value().clone())
}

#[derive(Clone, Debug)]
pub enum PluginDownloadState {
    Downloading,
    Completed,
    Failed(lingxia_error::Error),
}

struct PluginDownloadTracker {
    downloads: DashMap<String, watch::Sender<PluginDownloadState>>,
}

impl PluginDownloadTracker {
    fn new() -> Self {
        Self {
            downloads: DashMap::new(),
        }
    }

    fn begin_or_subscribe(
        &self,
        key: &str,
    ) -> Result<PluginDownload<'_>, watch::Receiver<PluginDownloadState>> {
        match self.downloads.entry(key.to_string()) {
            dashmap::mapref::entry::Entry::Occupied(entry) => Err(entry.get().subscribe()),
            dashmap::mapref::entry::Entry::Vacant(vacant) => {
                let (tx, _rx) = watch::channel(PluginDownloadState::Downloading);
                vacant.insert(tx.clone());
                Ok(PluginDownload {
                    tracker: self,
                    key: key.to_string(),
                    tx,
                })
            }
        }
    }
}

/// The one download of a plugin. Dropped before [`Self::finish`], as when its caller gave up, it
/// closes the channel of those who wait, and the next of them downloads.
struct PluginDownload<'a> {
    tracker: &'a PluginDownloadTracker,
    key: String,
    tx: watch::Sender<PluginDownloadState>,
}

impl PluginDownload<'_> {
    fn finish(self, outcome: PluginDownloadState) {
        self.tx.send_replace(outcome);
    }
}

impl Drop for PluginDownload<'_> {
    fn drop(&mut self) {
        self.tracker.downloads.remove(&self.key);
    }
}

static DOWNLOAD_TRACKER: OnceLock<PluginDownloadTracker> = OnceLock::new();

fn tracker() -> &'static PluginDownloadTracker {
    DOWNLOAD_TRACKER.get_or_init(PluginDownloadTracker::new)
}

fn download_key(fingermark: &str, plugin_id: &str) -> String {
    format!("{fingermark}::{plugin_id}")
}

/// Root `lingxia/plugins` directory under app data.
pub fn plugins_root_dir(runtime: &Platform) -> PathBuf {
    runtime.app_data_dir().join(LINGXIA_DIR).join(PLUGINS_DIR)
}

/// Host lxapp's plugin root: `lingxia/plugins/<fingermark>`.
pub fn host_plugins_dir(runtime: &Platform, fingermark: &str) -> PathBuf {
    plugins_root_dir(runtime).join(fingermark)
}

/// Specific plugin family directory: `lingxia/plugins/<fingermark>/<lxPluginId>`.
pub fn plugin_family_dir(runtime: &Platform, fingermark: &str, plugin_id: &str) -> PathBuf {
    host_plugins_dir(runtime, fingermark).join(plugin_id)
}

fn plugin_downloads_dir(runtime: &Platform) -> PathBuf {
    runtime
        .app_cache_dir()
        .join(LINGXIA_DIR)
        .join(LXAPPS_DIR)
        .join("download")
}

/// Parse a `lx://lxplugin/<plugin_id>/<path>` URL into `(plugin_id, rel_path)`.
pub fn parse_plugin_url(url: &str) -> Option<(String, String)> {
    lx_uri::parse_plugin_url(url)
}

/// Parse an internal plugin page/resource path: `lxplugin/<plugin_id>/<path>`.
pub fn parse_plugin_page_path(path: &str) -> Option<(String, String)> {
    lx_uri::parse_plugin_page_path(path)
}

/// Build an internal plugin path: `lxplugin/<plugin_id>` or `lxplugin/<plugin_id>/<path>`.
pub fn build_plugin_page_path(plugin_id: &str, page_path: &str) -> String {
    lx_uri::build_plugin_page_path(plugin_id, page_path)
}

pub(crate) fn canonical_plugin_resource_path(
    plugin_dir: &Path,
    relative_path: &str,
) -> Option<PathBuf> {
    let trimmed = relative_path.trim_matches('/');
    if !trimmed.is_empty() && lx_uri::has_invalid_segment(trimmed) {
        return None;
    }
    let plugin_dir = plugin_dir.canonicalize().ok()?;
    if trimmed.is_empty() {
        return Some(plugin_dir);
    }
    let resource = plugin_dir.join(trimmed).canonicalize().ok()?;
    resource.starts_with(&plugin_dir).then_some(resource)
}

fn needs_newer_runtime(error: lingxia_update::RuntimeCompatibilityError) -> lingxia_error::Error {
    use lingxia_update::RuntimeCompatibilityError::RequiresRuntimeUpgrade;
    match error {
        RequiresRuntimeUpgrade {
            target,
            update_version,
            min_runtime,
            current_runtime_version,
        } => plugin_install_error::needs_newer_runtime(
            &target,
            &update_version,
            &min_runtime,
            &current_runtime_version,
        ),
        error => crate::error::requires_runtime_upgrade(error.to_string()),
    }
}

fn could_not_download(plugin_id: &str, detail: &dyn std::fmt::Display) -> lingxia_error::Error {
    warn!("Plugin {} could not be downloaded: {}", plugin_id, detail);
    plugin_install_error::could_not_download(plugin_id)
}

fn no_released_version(plugin_id: &str, req: &PluginVersionReq) -> lingxia_error::Error {
    let exact = req.exact_version();
    let exact = exact
        .as_ref()
        .map(|version| version as &dyn std::fmt::Display);
    plugin_install_error::not_released(plugin_id, exact)
}

/// Query the update provider for a plugin matching `req`, for the lxapp `host_appid`.
/// On `Channel::Draft`, falls back to `Channel::Release` when no draft package matches.
pub(crate) async fn check_plugin_update(
    host_appid: &str,
    plugin_id: &str,
    req: &PluginVersionReq,
    host_channel: Channel,
) -> Result<Option<(UpdatePackageInfo, Channel)>, lingxia_error::Error> {
    let owner_keys = crate::lxapp::plugin_owner_keys(host_appid);
    let keys = match owner_keys {
        Some(keys) => keys.to_vec(),
        None => lingxia_update::embedded_update_public_keys(),
    };
    if owner_keys.is_none() && !lingxia_update::check_package_update_enabled("lxplugin", &keys) {
        return Err(lingxia_error::Error::invalid_arg(
            "plugin updates require update.trustedPublicKeys",
        ));
    }
    let channels: &[Channel] = match host_channel {
        Channel::Draft => &[Channel::Draft, Channel::Release],
        Channel::Release => &[Channel::Release],
    };
    let provider = crate::get_provider();
    let spec = req.as_spec_string();
    let exact_version = req.exact_version();
    let mut out_of_range = None;

    for &channel in channels {
        let target = UpdateTarget::Plugin {
            id: plugin_id.to_string(),
            version: spec.clone(),
            channel,
        };
        let checked =
            lingxia_transfer::scope_host_network_owner("update", provider.check_update(target))
                .await;
        let pkg = match checked {
            Ok(Some(pkg)) => pkg,
            Ok(None) => continue,
            Err(e) => {
                return match e.code() {
                    ProviderErrorCode::NotFound => continue,
                    ProviderErrorCode::Network | ProviderErrorCode::Timeout => {
                        Err(could_not_download(plugin_id, &e))
                    }
                    _ => Err(provider_error(&e)),
                };
            }
        };
        let expected = lingxia_update::UpdateVerifyTarget {
            kind: "lxplugin".into(),
            target_id: plugin_id.to_string(),
            channel: channel.as_str().to_string(),
            platform: "any".into(),
            exact_version: exact_version.clone(),
        };
        let claimed = pkg.version.clone();
        let verified = if owner_keys.is_some() {
            lingxia_update::verify_checked_update_as_prod_build(pkg, &expected, &keys)
        } else {
            lingxia_update::verify_checked_update(pkg, &expected, &keys)
        }
        .map_err(|e| {
            warn!("Plugin {} {} was refused: {}", plugin_id, claimed, e);
            plugin_install_error::untrusted(plugin_id, &claimed)
        })?;

        let parsed = Version::parse(verified.version.trim()).map_err(|_| {
            lingxia_error::Error::invalid_data(format!(
                "plugin {} returned invalid semantic version '{}'",
                plugin_id, verified.version
            ))
        })?;
        if !req.matches(&parsed) {
            out_of_range = out_of_range.max(Some(parsed));
            continue;
        }
        return Ok(Some((verified, channel)));
    }

    out_of_range.map_or(Ok(None), |newest| {
        Err(plugin_install_error::out_of_range(plugin_id, &newest, req))
    })
}

fn archive_dest_path(
    downloads_dir: &Path,
    plugin_id: &str,
    url: &str,
    version: &str,
    digest: &str,
) -> PathBuf {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    crate::lxapp::service_env_scope().as_str().hash(&mut hasher);
    plugin_id.hash(&mut hasher);
    url.hash(&mut hasher);
    version.hash(&mut hasher);
    digest.hash(&mut hasher);
    downloads_dir.join(format!(
        "lxplugin_{:016x}_{}.tar.zst",
        hasher.finish(),
        version
    ))
}

/// Download a plugin archive into the shared download cache, returning its verified path.
async fn download_plugin_archive(
    runtime: &Platform,
    plugin_id: &str,
    pkg: &UpdatePackageInfo,
) -> Result<PathBuf, lingxia_error::Error> {
    let downloads_dir = plugin_downloads_dir(runtime);
    fs::create_dir_all(&downloads_dir)?;
    let archive_path = archive_dest_path(
        &downloads_dir,
        plugin_id,
        &pkg.url,
        &pkg.version,
        &pkg.checksum_sha256,
    );
    let _protection =
        protect_from_cleanup([archive_path.clone(), archive_path.with_extension("part")]);
    if archive_path.exists() && archive::verify_sha256(&archive_path, &pkg.checksum_sha256).is_ok()
    {
        return Ok(archive_path);
    }
    if archive_path.exists() {
        let _ = fs::remove_file(&archive_path);
    }
    download_plugin_to(&archive_path, plugin_id, pkg).await?;
    touch_modified_time(&archive_path);
    Ok(archive_path)
}

async fn download_plugin_to(
    archive_path: &Path,
    plugin_id: &str,
    pkg: &UpdatePackageInfo,
) -> Result<(), lingxia_error::Error> {
    // Boxed: the transfer's state is large, and an lxapp's own install holds a plugin's in turn.
    // A debug build overflowed a 2 MB thread.
    Box::pin(lingxia_transfer::scope_host_network_owner(
        "update",
        lingxia_service::package_download::download_package(
            &pkg.url,
            archive_path,
            &pkg.checksum_sha256,
            None,
        ),
    ))
    .await
    .map_err(|e| match e {
        lingxia_service::package_download::PackageDownloadError::StorageFull(_) => {
            lingxia_service::storage::StorageShort::unknown().into()
        }
        lingxia_service::package_download::PackageDownloadError::Checksum(detail) => {
            warn!(
                "Plugin {} {} is damaged: {}",
                plugin_id, pkg.version, detail
            );
            plugin_install_error::damaged(plugin_id, &pkg.version)
        }
        e => could_not_download(plugin_id, &e),
    })?;
    Ok(())
}

/// Atomically unpack `archive_path` into `.staging-*`, validate `lxplugin.json` against
/// `plugin_id`, `expected_version`, `req`, and `SDK_RUNTIME_VERSION`, then rename into
/// `lingxia/plugins/<fingermark>/<plugin_id>/<version>-<ts>`.
pub(crate) fn atomic_extract_plugin_archive(
    runtime: &Platform,
    fingermark: &str,
    plugin_id: &str,
    expected_version: &str,
    req: Option<&PluginVersionReq>,
    archive_path: &Path,
) -> Result<(PathBuf, LxPluginManifest, CleanupProtection), lingxia_error::Error> {
    let parsed_expected = Version::parse(expected_version.trim()).map_err(|_| {
        lingxia_error::Error::invalid_arg(format!(
            "invalid plugin version '{}' for {}",
            expected_version, plugin_id
        ))
    })?;
    if let Some(req) = req
        && !req.matches(&parsed_expected)
    {
        return Err(lingxia_error::Error::invalid_arg(format!(
            "plugin {} version {} does not satisfy {}",
            plugin_id, parsed_expected, req
        )));
    }

    let dirs = InstallDirs::new(runtime, fingermark, plugin_id, &parsed_expected)?;
    let staged = archive::extract_tar_zst(archive_path, &dirs.staging)
        .and_then(|()| validate_staged_plugin(&dirs.staging, plugin_id, &parsed_expected, req));
    dirs.promote(staged)
}

/// A fresh `.staging-*` directory and the versioned directory it is renamed to.
struct InstallDirs {
    staging: PathBuf,
    target: PathBuf,
    protection: CleanupProtection,
}

impl InstallDirs {
    fn new(
        runtime: &Platform,
        fingermark: &str,
        plugin_id: &str,
        version: &Version,
    ) -> Result<Self, lingxia_error::Error> {
        let family_dir = plugin_family_dir(runtime, fingermark, plugin_id);
        fs::create_dir_all(&family_dir)?;
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let nonce = STAGING_NONCE.fetch_add(1, Ordering::Relaxed);
        let staging = family_dir.join(format!(".staging-{ts}-{nonce}"));
        let target = family_dir.join(format!("{version}-{ts}-{nonce}"));
        let protection = protect_from_cleanup([staging.clone(), target.clone()]);
        Ok(Self {
            staging,
            target,
            protection,
        })
    }

    /// Rename a validated staging directory into place; any failure removes it.
    fn promote(
        self,
        staged: Result<LxPluginManifest, lingxia_error::Error>,
    ) -> Result<(PathBuf, LxPluginManifest, CleanupProtection), lingxia_error::Error> {
        let manifest = match staged {
            Ok(manifest) => manifest,
            Err(err) => {
                let _ = fs::remove_dir_all(&self.staging);
                return Err(err);
            }
        };
        if self.target.exists() {
            let _ = fs::remove_dir_all(&self.target);
        }
        if let Err(err) = fs::rename(&self.staging, &self.target) {
            let _ = fs::remove_dir_all(&self.staging);
            return Err(lingxia_error::Error::io(format!(
                "Failed to finalize plugin install {} -> {}: {}",
                self.staging.display(),
                self.target.display(),
                err
            )));
        }
        touch_modified_time(&self.target);
        Ok((self.target, manifest, self.protection))
    }
}

fn validate_staged_plugin(
    staging_dir: &Path,
    plugin_id: &str,
    expected: &Version,
    req: Option<&PluginVersionReq>,
) -> Result<LxPluginManifest, lingxia_error::Error> {
    let manifest = LxPluginManifest::from_dir(staging_dir)?;
    if manifest.lx_plugin_id != plugin_id {
        return Err(lingxia_error::Error::invalid_arg(format!(
            "package lxplugin.json lxPluginId '{}' does not match declared '{}'",
            manifest.lx_plugin_id, plugin_id
        )));
    }
    let manifest_ver = Version::parse(&manifest.version).map_err(|_| {
        lingxia_error::Error::invalid_arg(format!(
            "package lxplugin.json version '{}' is invalid",
            manifest.version
        ))
    })?;
    if &manifest_ver != expected {
        return Err(lingxia_error::Error::invalid_arg(format!(
            "package lxplugin.json version '{}' does not match '{}' for {}",
            manifest.version, expected, plugin_id
        )));
    }
    if let Some(req) = req
        && !req.matches(&manifest_ver)
    {
        return Err(lingxia_error::Error::invalid_arg(format!(
            "package lxplugin.json version '{}' does not satisfy '{}' for {}",
            manifest.version, req, plugin_id
        )));
    }
    crate::preflight::directory(
        staging_dir,
        manifest.renderer,
        &manifest.pages,
        manifest.logic_entry().is_some(),
    )?;
    Ok(manifest)
}

/// Asset directory the host build places a bundled plugin in: `lxplugin/<lxPluginId>/`.
fn bundled_plugin_asset_dir(plugin_id: &str) -> String {
    format!("lxplugin/{plugin_id}")
}

/// The version of the copy of `plugin_id` the host ships, when it is valid, runs on this
/// runtime and satisfies `req`.
fn bundled_plugin_version(
    runtime: &Platform,
    plugin_id: &str,
    req: &PluginVersionReq,
) -> Option<Version> {
    let path = format!("{}/lxplugin.json", bundled_plugin_asset_dir(plugin_id));
    let mut raw = Vec::new();
    runtime.read_asset(&path).ok()?.read_to_end(&mut raw).ok()?;
    let manifest = serde_json::from_slice(&raw)
        .map_err(|e| e.to_string())
        .and_then(|value| LxPluginManifest::from_value(value).map_err(|e| e.to_string()))
        .and_then(|manifest| {
            manifest
                .ensure_runtime_satisfies(crate::SDK_RUNTIME_VERSION)
                .map_err(|e| e.to_string())?;
            Ok(manifest)
        });
    let manifest = match manifest {
        Ok(manifest) if manifest.lx_plugin_id == plugin_id => manifest,
        Ok(manifest) => {
            warn!(
                "Bundled plugin {} declares lxPluginId '{}'; ignoring it",
                plugin_id, manifest.lx_plugin_id
            );
            return None;
        }
        Err(err) => {
            warn!("Bundled plugin {} is unusable: {}", plugin_id, err);
            return None;
        }
    };
    let version = Version::parse(&manifest.version).ok()?;
    req.matches(&version).then_some(version)
}

/// A plugin older than the host's bundled copy never runs.
fn older_than_bundled(version: &Version, bundled: Option<&Version>) -> bool {
    bundled.is_some_and(|bundled| version < bundled)
}

fn manifest_older_than_bundled(manifest: &LxPluginManifest, bundled: Option<&Version>) -> bool {
    Version::parse(&manifest.version).is_ok_and(|v| older_than_bundled(&v, bundled))
}

/// Copy the host's bundled `plugin_id` into a new install directory, validated like a download.
fn install_bundled_plugin(
    runtime: &Platform,
    fingermark: &str,
    plugin_id: &str,
    version: &Version,
) -> Result<(PathBuf, LxPluginManifest, CleanupProtection), lingxia_error::Error> {
    let dirs = InstallDirs::new(runtime, fingermark, plugin_id, version)?;
    let asset_dir = bundled_plugin_asset_dir(plugin_id);
    let prefix = format!("{asset_dir}/");
    let copied = (|| -> Result<LxPluginManifest, lingxia_error::Error> {
        fs::create_dir_all(&dirs.staging)?;
        for entry in runtime.asset_dir_iter(&asset_dir) {
            let entry = entry?;
            let rel = entry.path.strip_prefix(&prefix).unwrap_or(&entry.path);
            if !is_safe_rel_path(rel) {
                return Err(lingxia_error::Error::invalid_data(format!(
                    "bundled plugin {plugin_id} has an unsafe path: {rel}"
                )));
            }
            let target = dirs.staging.join(rel);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut reader = entry.reader;
            let mut file = fs::File::create(&target)?;
            std::io::copy(&mut reader, &mut file)?;
        }
        validate_staged_plugin(&dirs.staging, plugin_id, version, None)
    })();
    dirs.promote(copied)
}

/// Metadata for a plugin installed from host assets, which belong to the release channel.
fn bundled_install_record(version: &Version, dir: &Path, now_secs: i64) -> InstalledPluginRecord {
    InstalledPluginRecord {
        version: SemanticVersion::from_version(version),
        channel: Channel::Release,
        install_path: dir.to_string_lossy().into_owned(),
        checksum_sha256: None,
        updated_at: now_secs,
    }
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

fn load_valid_installed_plugin(
    record: &InstalledPluginRecord,
    plugin_id: &str,
    req: &PluginVersionReq,
) -> Option<(PathBuf, LxPluginManifest)> {
    checked_installed_plugin(record, plugin_id, req).ok()
}

fn checked_installed_plugin(
    record: &InstalledPluginRecord,
    plugin_id: &str,
    req: &PluginVersionReq,
) -> Result<(PathBuf, LxPluginManifest), lingxia_error::Error> {
    let dir = PathBuf::from(record.install_path.trim());
    let invalid =
        || lingxia_error::Error::invalid_data(format!("invalid installed plugin {plugin_id}"));
    if dir.as_os_str().is_empty() || !dir.is_dir() {
        return Err(invalid());
    }
    let rec_ver = Version {
        major: record.version.major,
        minor: record.version.minor,
        patch: record.version.patch,
    };
    let manifest = LxPluginManifest::from_dir(&dir)?;
    if manifest.lx_plugin_id != plugin_id
        || !req.matches(&rec_ver)
        || Version::parse(&manifest.version).ok() != Some(rec_ver)
    {
        return Err(invalid());
    }
    crate::preflight::directory(
        &dir,
        manifest.renderer,
        &manifest.pages,
        manifest.logic_entry().is_some(),
    )?;
    Ok((dir, manifest))
}

/// Promote any pending plugin updates on session start, prune undeclared plugins from metadata,
/// and return the locked plugins for this `LxApp` session.
pub(crate) fn apply_pending_and_lock_plugins(
    runtime: &Platform,
    host_appid: &str,
    fingermark: &str,
    declared_plugins: &BTreeMap<String, LxPlugin>,
) -> Result<BTreeMap<String, LockedPlugin>, lingxia_error::Error> {
    let mut locked = BTreeMap::new();

    // Map declared plugin_id -> PluginVersionReq
    let mut declared_by_id: BTreeMap<String, PluginVersionReq> = BTreeMap::new();
    for decl in declared_plugins.values() {
        if let Ok(req) = decl.version_req() {
            declared_by_id.insert(decl.lx_plugin_id.clone(), req);
        }
    }

    // Check dev overrides first.
    for plugin_id in declared_by_id.keys() {
        if let Some(dev_dir) = dev_plugin_source_for(host_appid, plugin_id)
            && let Ok(manifest) = LxPluginManifest::from_dir(&dev_dir)
        {
            locked.insert(
                plugin_id.clone(),
                LockedPlugin::new(plugin_id.clone(), dev_dir, manifest),
            );
        }
    }

    let Ok(mut records) = metadata::plugins_get(fingermark) else {
        return Ok(locked);
    };

    let original = records.clone();
    let mut mutated = false;
    let mut old_dirs_to_remove: Vec<PathBuf> = Vec::new();
    let mut archives_to_remove: Vec<PathBuf> = Vec::new();

    // Prune plugins removed from lxapp.json so their directories become sweeps-eligible orphans.
    let existing_ids: Vec<String> = records.keys().cloned().collect();
    for id in existing_ids {
        if !declared_by_id.contains_key(&id) {
            if let Some(removed) = records.remove(&id)
                && let Some(pending) = removed.pending
            {
                archives_to_remove.push(PathBuf::from(pending.zip_path));
            }
            mutated = true;
        }
    }

    let now_secs = now_secs();

    for (plugin_id, req) in &declared_by_id {
        if locked.contains_key(plugin_id) {
            continue;
        }
        let bundled = bundled_plugin_version(runtime, plugin_id, req);
        if bundled.is_none() && !records.contains_key(plugin_id) {
            continue;
        }
        let state = records.entry(plugin_id.clone()).or_default();

        // A new declaration can supersede an install outside its range.
        let installed = state
            .installed
            .as_ref()
            .and_then(|installed| load_valid_installed_plugin(installed, plugin_id, req))
            .filter(|(_, manifest)| !manifest_older_than_bundled(manifest, bundled.as_ref()));

        if let Some(pending) = state.pending.take() {
            mutated = true;
            let archive_path = PathBuf::from(&pending.zip_path);
            let pending_ver_str = pending.version_string();
            let supersedes_install = installed.is_none()
                || state.installed.as_ref().is_none_or(|current| {
                    pending.version.should_replace(
                        pending.channel,
                        pending.checksum_sha256.as_deref(),
                        &current.version,
                        current.checksum_sha256.as_deref(),
                    )
                });
            let can_try = supersedes_install
                && archive_path.is_file()
                && pending
                    .checksum_sha256
                    .as_deref()
                    .is_none_or(|sha| archive::verify_sha256(&archive_path, sha).is_ok())
                && Version::parse(&pending_ver_str)
                    .is_ok_and(|v| req.matches(&v) && !older_than_bundled(&v, bundled.as_ref()));
            if can_try {
                match atomic_extract_plugin_archive(
                    runtime,
                    fingermark,
                    plugin_id,
                    &pending_ver_str,
                    Some(req),
                    &archive_path,
                ) {
                    Ok((new_dir, manifest, _guard)) => {
                        if let Some(prev) = state.installed.replace(InstalledPluginRecord {
                            version: pending.version.clone(),
                            channel: pending.channel,
                            install_path: new_dir.to_string_lossy().into_owned(),
                            checksum_sha256: pending.checksum_sha256.clone(),
                            updated_at: now_secs,
                        }) {
                            let prev_path = PathBuf::from(prev.install_path);
                            if prev_path != new_dir {
                                old_dirs_to_remove.push(prev_path);
                            }
                        }
                        locked.insert(
                            plugin_id.clone(),
                            LockedPlugin::new(plugin_id.clone(), new_dir, manifest),
                        );
                    }
                    Err(err) => {
                        warn!(
                            "Failed to apply pending plugin {}@{}: {}",
                            plugin_id, pending_ver_str, err
                        )
                        .with_appid(host_appid.to_string());
                    }
                }
            }
            archives_to_remove.push(archive_path);
        }

        if locked.contains_key(plugin_id) {
            continue;
        }
        if let Some((dir, manifest)) = installed {
            locked.insert(
                plugin_id.clone(),
                LockedPlugin::new(plugin_id.clone(), dir, manifest),
            );
        } else if let Some(bundled) = &bundled {
            match install_bundled_plugin(runtime, fingermark, plugin_id, bundled) {
                Ok((new_dir, manifest, _guard)) => {
                    mutated = true;
                    let record = bundled_install_record(bundled, &new_dir, now_secs);
                    if let Some(prev) = state.installed.replace(record) {
                        let prev_path = PathBuf::from(prev.install_path);
                        if prev_path != new_dir {
                            old_dirs_to_remove.push(prev_path);
                        }
                    }
                    locked.insert(
                        plugin_id.clone(),
                        LockedPlugin::new(plugin_id.clone(), new_dir, manifest),
                    );
                }
                Err(err) => {
                    warn!(
                        "Failed to install bundled plugin {}@{}: {}",
                        plugin_id, bundled, err
                    )
                    .with_appid(host_appid.to_string());
                }
            }
        }
    }

    if mutated {
        let committed = metadata::change_plugins(fingermark, |current| {
            if current != &original {
                return false;
            }
            *current = records;
            true
        })?;
        if !committed {
            // A download advanced the slot during extraction. The live locks
            // protect these directories and the next open sees the newer slot.
            return Ok(locked);
        }
    }
    for old_dir in old_dirs_to_remove {
        if old_dir.exists() && !crate::cache::is_protected_from_cleanup(&old_dir) {
            let _ = fs::remove_dir_all(&old_dir);
        }
    }
    for archive in archives_to_remove {
        if archive.exists() {
            let _ = fs::remove_file(&archive);
        }
    }

    Ok(locked)
}

/// Ensure a declared plugin is installed on disk and locked into `lxapp` for this session.
/// Concurrent callers for the same `(fingermark, plugin_id)` share one install.
pub(crate) async fn ensure_plugin_installed_for_lxapp(
    lxapp: &Arc<crate::lxapp::LxApp>,
    plugin_id: &str,
    decl: &LxPlugin,
) -> Result<LockedPlugin, lingxia_error::Error> {
    if let Some(existing) = lxapp.locked_plugin(plugin_id) {
        return Ok(existing);
    }

    // Check dev override first (handles hot-added dev sources).
    if let Some(dev_dir) = dev_plugin_source_for(&lxapp.appid, plugin_id) {
        let manifest = LxPluginManifest::from_dir(&dev_dir)?;
        let locked = LockedPlugin::new(plugin_id.to_string(), dev_dir, manifest);
        return Ok(lxapp.lock_plugin_if_absent(locked));
    }

    let req = decl
        .version_req()
        .map_err(|e| lingxia_error::Error::invalid_arg(e.to_string()))?;
    let bundled = bundled_plugin_version(&lxapp.platform, plugin_id, &req);

    // Check if metadata already has a valid installed plugin (e.g., offline use).
    if let Ok(Some(state)) = metadata::plugin_state_get(&lxapp.fingermark, plugin_id)
        && let Some(installed) = &state.installed
        && let Some((dir, manifest)) = load_valid_installed_plugin(installed, plugin_id, &req)
        && !manifest_older_than_bundled(&manifest, bundled.as_ref())
    {
        let locked = LockedPlugin::new(plugin_id.to_string(), dir, manifest);
        return Ok(lxapp.lock_plugin_if_absent(locked));
    }

    let key = download_key(&lxapp.fingermark, plugin_id);
    loop {
        match tracker().begin_or_subscribe(&key) {
            Err(mut rx) => loop {
                let snapshot = rx.borrow_and_update().clone();
                match snapshot {
                    PluginDownloadState::Downloading if rx.changed().await.is_ok() => {}
                    PluginDownloadState::Downloading => break,
                    PluginDownloadState::Completed => {
                        if let Some(locked) = lxapp.locked_plugin(plugin_id) {
                            return Ok(locked);
                        }
                        if let Ok(Some(state)) =
                            metadata::plugin_state_get(&lxapp.fingermark, plugin_id)
                            && let Some(installed) = &state.installed
                            && let Some((dir, manifest)) =
                                load_valid_installed_plugin(installed, plugin_id, &req)
                        {
                            let locked = LockedPlugin::new(plugin_id.to_string(), dir, manifest);
                            return Ok(lxapp.lock_plugin_if_absent(locked));
                        }
                        return Err(lingxia_error::Error::network(format!(
                            "plugin {plugin_id} completed download but was not found on disk"
                        )));
                    }
                    PluginDownloadState::Failed(err) => return Err(err),
                }
            },
            Ok(download) => {
                let outcome = match &bundled {
                    Some(version) => install_bundled_for_session(
                        &lxapp.platform,
                        &lxapp.appid,
                        &lxapp.fingermark,
                        plugin_id,
                        version,
                    ),
                    None => {
                        download_and_install_for_session(
                            &lxapp.platform,
                            &lxapp.appid,
                            &lxapp.fingermark,
                            lxapp.release_type,
                            plugin_id,
                            &req,
                        )
                        .await
                    }
                };
                return match outcome {
                    Ok((dir, manifest, _guard)) => {
                        let locked = LockedPlugin::new(plugin_id.to_string(), dir, manifest);
                        let locked = lxapp.lock_plugin_if_absent(locked);
                        download.finish(PluginDownloadState::Completed);
                        Ok(locked)
                    }
                    Err(err) => {
                        download.finish(PluginDownloadState::Failed(err.clone()));
                        Err(err)
                    }
                };
            }
        }
    }
}

/// Record `record` as the installed plugin and drop the install it replaces.
fn record_session_install(
    fingermark: &str,
    plugin_id: &str,
    record: InstalledPluginRecord,
) -> Result<(), lingxia_error::Error> {
    let install_dir = PathBuf::from(&record.install_path);
    let prev = metadata::plugin_installed_upsert(fingermark, plugin_id, record)?;
    if let Some(prev_dir) = prev {
        let prev_path = PathBuf::from(prev_dir);
        if prev_path != install_dir
            && prev_path.exists()
            && !crate::cache::is_protected_from_cleanup(&prev_path)
        {
            let _ = fs::remove_dir_all(&prev_path);
        }
    }
    Ok(())
}

fn install_bundled_for_session(
    runtime: &Platform,
    host_appid: &str,
    fingermark: &str,
    plugin_id: &str,
    version: &Version,
) -> Result<(PathBuf, LxPluginManifest, CleanupProtection), lingxia_error::Error> {
    let (install_dir, manifest, guard) =
        install_bundled_plugin(runtime, fingermark, plugin_id, version)?;
    record_session_install(
        fingermark,
        plugin_id,
        bundled_install_record(version, &install_dir, now_secs()),
    )?;
    info!(
        "Installed bundled plugin {}@{} for {}",
        plugin_id, version, host_appid
    )
    .with_appid(host_appid.to_string());
    Ok((install_dir, manifest, guard))
}

async fn download_and_install_for_session(
    runtime: &Platform,
    host_appid: &str,
    fingermark: &str,
    host_channel: Channel,
    plugin_id: &str,
    req: &PluginVersionReq,
) -> Result<(PathBuf, LxPluginManifest, CleanupProtection), lingxia_error::Error> {
    if !crate::provider::has_update_provider() {
        return Err(lingxia_error::Error::network(format!(
            "plugin '{}' is not installed and no update provider is available",
            plugin_id
        )));
    }
    let (pkg, resolved_channel) = check_plugin_update(host_appid, plugin_id, req, host_channel)
        .await?
        .ok_or_else(|| no_released_version(plugin_id, req))?;

    pkg.ensure_runtime_compatible(crate::SDK_RUNTIME_VERSION, plugin_id)
        .map_err(needs_newer_runtime)?;

    let archive_path = download_plugin_archive(runtime, plugin_id, &pkg).await?;
    let extracted = atomic_extract_plugin_archive(
        runtime,
        fingermark,
        plugin_id,
        &pkg.version,
        Some(req),
        &archive_path,
    );
    let _ = fs::remove_file(&archive_path);
    let (install_dir, manifest, guard) = extracted?;

    let parsed_ver = Version::parse(&pkg.version).map_err(|_| {
        lingxia_error::Error::invalid_arg(format!("Invalid plugin version: {}", pkg.version))
    })?;
    record_session_install(
        fingermark,
        plugin_id,
        InstalledPluginRecord {
            version: SemanticVersion::from_version(&parsed_ver),
            channel: resolved_channel,
            install_path: install_dir.to_string_lossy().into_owned(),
            checksum_sha256: (!pkg.checksum_sha256.trim().is_empty())
                .then(|| pkg.checksum_sha256.trim().to_ascii_lowercase()),
            updated_at: now_secs(),
        },
    )?;
    info!(
        "Installed plugin {}@{} for {}",
        plugin_id, pkg.version, host_appid
    )
    .with_appid(host_appid.to_string());

    Ok((install_dir, manifest, guard))
}

/// Before a newly downloaded lxapp update is marked ready, ensure every plugin range declared
/// in the new lxapp's `lxapp.json` is satisfied by either an installed or pending plugin.
pub(crate) async fn ensure_plugins_staged_for_lxapp_update(
    runtime: &Platform,
    host_appid: &str,
    host_channel: Channel,
    declared_plugins: &BTreeMap<String, LxPlugin>,
) -> Result<(), lingxia_error::Error> {
    if declared_plugins.is_empty() {
        return Ok(());
    }
    let fingermark = lxapp_fingermark(host_appid, host_channel);
    let existing = metadata::plugins_get(&fingermark)?;

    for decl in declared_plugins.values() {
        let plugin_id = &decl.lx_plugin_id;
        if dev_plugin_source_for(host_appid, plugin_id).is_some() {
            continue;
        }
        let req = decl
            .version_req()
            .map_err(|e| lingxia_error::Error::invalid_arg(e.to_string()))?;

        let already_satisfied = existing.get(plugin_id).is_some_and(|state| {
            let pending_ok = state.pending.as_ref().is_some_and(|p| {
                Path::new(&p.zip_path).is_file()
                    && Version::parse(&p.version_string()).is_ok_and(|v| req.matches(&v))
            });
            let installed_ok = state
                .installed
                .as_ref()
                .is_some_and(|i| load_valid_installed_plugin(i, plugin_id, &req).is_some());
            pending_ok || installed_ok
        });
        if already_satisfied || bundled_plugin_version(runtime, plugin_id, &req).is_some() {
            continue;
        }

        stage_plugin_candidate(
            runtime,
            host_appid,
            &fingermark,
            host_channel,
            plugin_id,
            &req,
            true,
        )
        .await?;
    }
    Ok(())
}

/// Check and stage updates for plugins declared by a live lxapp.
/// Returns `Some(version)` if at least one plugin staged a new pending update.
pub(crate) async fn check_and_stage_declared_plugin_updates(
    lxapp: &Arc<crate::lxapp::LxApp>,
) -> Option<String> {
    if !lxapp.is_ota_managed() || !crate::provider::has_update_provider() {
        return None;
    }
    // Release pins advance only with their owning app.
    if lxapp
        .lxapp_dir
        .join(lingxia_update::PLUGIN_LOCK_FILE)
        .is_file()
    {
        return None;
    }
    let declared = lxapp.config().plugins.clone();
    if declared.is_empty() {
        return None;
    }

    // 1. Ensure missing plugins are downloaded/installed in the background without blocking open.
    for decl in declared.values() {
        let plugin_id = &decl.lx_plugin_id;
        if lxapp.locked_plugin(plugin_id).is_none() {
            let _ = ensure_plugin_installed_for_lxapp(lxapp, plugin_id, decl).await;
        }
    }

    // 2. Check for newer versions within caret ranges (or draft republishes).
    let mut staged_version = None;
    for decl in declared.values() {
        let plugin_id = &decl.lx_plugin_id;
        if dev_plugin_source_for(&lxapp.appid, plugin_id).is_some() {
            continue;
        }
        let Ok(req) = decl.version_req() else {
            continue;
        };
        if !req.allows_auto_update() && lxapp.release_type != Channel::Draft {
            continue;
        }
        match stage_plugin_candidate(
            &lxapp.platform,
            &lxapp.appid,
            &lxapp.fingermark,
            lxapp.release_type,
            plugin_id,
            &req,
            false,
        )
        .await
        {
            Ok(Some(ver)) => staged_version = Some(ver),
            Ok(None) => {}
            Err(err) => {
                warn!(
                    "Background plugin update check for {} failed: {}",
                    plugin_id, err
                )
                .with_appid(lxapp.appid.clone());
            }
        }
    }
    staged_version
}

/// Stages a newer version of the registered owner's plugin for the next start.
#[cfg(all(feature = "dev", feature = "js-appservice"))]
pub(crate) async fn stage_registered_plugin_update(owner: &Arc<crate::lxapp::LxApp>) {
    let plugins = owner.config().plugins.clone();
    for decl in plugins.values() {
        let Ok(req) = decl.version_req() else {
            continue;
        };
        if !req.allows_auto_update() {
            continue;
        }
        let staged = stage_plugin_candidate(
            &owner.platform,
            &owner.appid,
            &owner.fingermark,
            owner.release_type,
            &decl.lx_plugin_id,
            &req,
            false,
        );
        if let Err(err) = staged.await {
            warn!(
                "Background plugin update check for {} failed: {}",
                decl.lx_plugin_id, err
            )
            .with_appid(owner.appid.clone());
        }
    }
}

/// Query and stage a single plugin update into `pending`.
/// When `require_match` is true (new lxapp update requires a new plugin range), missing or
/// runtime-incompatible candidates return `Err`. When false (routine background update check),
/// runtime-incompatible candidates are skipped so the installed version stays in service.
async fn stage_plugin_candidate(
    runtime: &Platform,
    host_appid: &str,
    fingermark: &str,
    host_channel: Channel,
    plugin_id: &str,
    req: &PluginVersionReq,
    require_match: bool,
) -> Result<Option<String>, lingxia_error::Error> {
    let _request = lingxia_update::package_update_lock(download_key(fingermark, plugin_id))
        .lock_owned()
        .await;
    let Some((pkg, resolved_channel)) =
        check_plugin_update(host_appid, plugin_id, req, host_channel).await?
    else {
        if require_match {
            return Err(no_released_version(plugin_id, req));
        }
        return Ok(None);
    };

    if let Err(compat_err) = pkg.ensure_runtime_compatible(crate::SDK_RUNTIME_VERSION, plugin_id) {
        if require_match {
            return Err(needs_newer_runtime(compat_err));
        }
        info!(
            "Skipping plugin {} update {} requiring newer runtime: {}",
            plugin_id, pkg.version, compat_err
        )
        .with_appid(host_appid.to_string());
        return Ok(None);
    }

    let bundled = bundled_plugin_version(runtime, plugin_id, req);
    if Version::parse(pkg.version.trim()).is_ok_and(|v| older_than_bundled(&v, bundled.as_ref())) {
        return Ok(None);
    }

    let state = metadata::plugin_state_get(fingermark, plugin_id)?.unwrap_or_default();

    // Forward-only version check against currently installed version (unless require_match is
    // upgrading across a major range that installed no longer satisfies).
    if let Some(installed) = &state.installed {
        let installed_ver_str = installed.version_string();
        let installed_satisfies = Version::parse(&installed_ver_str).is_ok_and(|v| req.matches(&v));
        if installed_satisfies
            && !pkg.should_replace(
                resolved_channel,
                Some(&installed_ver_str),
                installed.checksum_sha256.as_deref(),
            )
        {
            return Ok(None);
        }
    }

    if let Some(pending) = &state.pending
        && Path::new(&pending.zip_path).is_file()
        && Version::parse(&pending.version_string()).is_ok_and(|v| req.matches(&v))
        && !pkg.should_replace(
            resolved_channel,
            Some(&pending.version_string()),
            pending.checksum_sha256.as_deref(),
        )
    {
        return Ok(None);
    }

    let archive_path = download_plugin_archive(runtime, plugin_id, &pkg).await?;
    // Verify the archive's internal lxplugin.json (appId, version, minRuntime) before committing pending!
    let manifest_bytes = archive::read_entry_from_tar_zst(&archive_path, "lxplugin.json")?;
    let manifest_val: Value = serde_json::from_slice(&manifest_bytes).map_err(|e| {
        let _ = fs::remove_file(&archive_path);
        crate::error::app_incompatible(format!("{plugin_id} lxplugin.json: {e}"))
    })?;
    let manifest = LxPluginManifest::from_value(manifest_val).map_err(|e| {
        let _ = fs::remove_file(&archive_path);
        crate::error::app_incompatible(format!("{plugin_id} lxplugin.json: {e}"))
    })?;
    if manifest.lx_plugin_id != plugin_id || manifest.version != pkg.version {
        let _ = fs::remove_file(&archive_path);
        return Err(lingxia_error::Error::invalid_arg(format!(
            "staged plugin {} lxplugin.json has mismatched version or lxPluginId '{}'",
            plugin_id, manifest.lx_plugin_id
        )));
    }
    if let Err(err) = manifest.ensure_runtime_satisfies(crate::SDK_RUNTIME_VERSION) {
        let _ = fs::remove_file(&archive_path);
        if require_match {
            return Err(err);
        }
        return Ok(None);
    }

    let parsed_ver = Version::parse(&pkg.version).map_err(|_| {
        lingxia_error::Error::invalid_arg(format!("Invalid semantic version: {}", pkg.version))
    })?;
    let prev_zip = metadata::plugin_pending_upsert(
        fingermark,
        plugin_id,
        PendingPluginRecord {
            version: SemanticVersion::from_version(&parsed_ver),
            channel: resolved_channel,
            zip_path: archive_path.to_string_lossy().into_owned(),
            checksum_sha256: (!pkg.checksum_sha256.trim().is_empty())
                .then(|| pkg.checksum_sha256.trim().to_ascii_lowercase()),
        },
    )?;
    if let Some(prev) = prev_zip {
        let prev_path = PathBuf::from(prev);
        if prev_path != archive_path && prev_path.exists() {
            let _ = fs::remove_file(&prev_path);
        }
    }
    Ok(Some(pkg.version))
}

#[cfg(test)]
mod tests {
    use super::{LxPluginManifest, canonical_plugin_resource_path};

    #[test]
    fn plugin_resources_must_canonicalize_inside_plugin_directory() {
        let root = tempfile::tempdir().unwrap();
        let plugin_dir = root.path().join("plugins/fm/com.example.pay/1.0.0-1");
        let resource = plugin_dir.join("assets/icon.png");
        std::fs::create_dir_all(resource.parent().unwrap()).unwrap();
        std::fs::write(&resource, b"icon").unwrap();
        let outside_dir = root.path().join("outside");
        std::fs::create_dir_all(&outside_dir).unwrap();
        std::fs::write(outside_dir.join("secret"), b"secret").unwrap();

        assert_eq!(
            canonical_plugin_resource_path(&plugin_dir, "assets/icon.png"),
            resource.canonicalize().ok()
        );
        assert_eq!(
            canonical_plugin_resource_path(&plugin_dir, ""),
            plugin_dir.canonicalize().ok()
        );
        assert!(canonical_plugin_resource_path(&plugin_dir, "../../../outside/secret").is_none());
    }

    #[test]
    fn plugin_manifest_allows_headless_plugins_and_validates_min_runtime() {
        let headless = LxPluginManifest::from_value(serde_json::json!({
            "lxPluginId": "com.example.crypto",
            "version": "1.2.0",
            "minRuntime": crate::SDK_RUNTIME_VERSION,
            "pages": []
        }))
        .unwrap();
        assert_eq!(headless.lx_plugin_id, "com.example.crypto");
        assert!(headless.pages.is_empty());
        assert!(
            headless
                .ensure_runtime_satisfies(crate::SDK_RUNTIME_VERSION)
                .is_ok()
        );
        assert!(crate::error::is_requires_runtime_upgrade(
            &headless.ensure_runtime_satisfies("0.16.0").unwrap_err()
        ));
    }

    #[test]
    fn atomic_extract_validates_manifest_and_leaves_no_staging_dir_on_failure() {
        let root = tempfile::tempdir().unwrap();
        let runtime = lingxia_platform::Platform::new(
            root.path().join("data").display().to_string(),
            root.path().join("cache").display().to_string(),
            "en-US".to_string(),
        )
        .unwrap();

        let make_archive = |name: &str, manifest: serde_json::Value| -> std::path::PathBuf {
            let src = root.path().join(format!("src-{name}"));
            std::fs::create_dir_all(&src).unwrap();
            std::fs::write(
                src.join("lxplugin.json"),
                serde_json::to_vec(&manifest).unwrap(),
            )
            .unwrap();
            let archive = root.path().join(format!("{name}.lxplugin"));
            let file = std::fs::File::create(&archive).unwrap();
            let encoder = zstd::stream::write::Encoder::new(file, 0).unwrap();
            let mut builder = tar::Builder::new(encoder);
            builder.append_dir_all(".", &src).unwrap();
            builder.into_inner().unwrap().finish().unwrap();
            archive
        };

        let req = lingxia_update::PluginVersionReq::parse("^1.0.0").unwrap();

        // Mismatched lxPluginId is rejected and cleans up .staging-*.
        let bad_id = make_archive(
            "bad-id",
            serde_json::json!({
                "lxPluginId": "com.example.other", "minRuntime": crate::SDK_RUNTIME_VERSION,
                "version": "1.2.0",
                "pages": []
            }),
        );
        assert!(
            super::atomic_extract_plugin_archive(
                &runtime,
                "fm-host-a",
                "com.example.pay",
                "1.2.0",
                Some(&req),
                &bad_id,
            )
            .is_err()
        );
        let family = super::plugin_family_dir(&runtime, "fm-host-a", "com.example.pay");
        if family.exists() {
            assert_eq!(std::fs::read_dir(&family).unwrap().count(), 0);
        }

        // Valid archive extracts into <fingermark>/<plugin_id>/1.2.0-* per-host directory.
        let good = make_archive(
            "good",
            serde_json::json!({
                "lxPluginId": "com.example.pay", "minRuntime": crate::SDK_RUNTIME_VERSION,
                "version": "1.2.0",
                "pages": []
            }),
        );
        let (dir_a, manifest_a, _guard_a) = super::atomic_extract_plugin_archive(
            &runtime,
            "fm-host-a",
            "com.example.pay",
            "1.2.0",
            Some(&req),
            &good,
        )
        .unwrap();
        let (dir_b, _, _guard_b) = super::atomic_extract_plugin_archive(
            &runtime,
            "fm-host-b",
            "com.example.pay",
            "1.2.0",
            Some(&req),
            &good,
        )
        .unwrap();
        assert_eq!(manifest_a.version, "1.2.0");
        assert!(dir_a.is_dir() && dir_b.is_dir());
        assert_ne!(
            dir_a, dir_b,
            "per-host fingermark directories must not share paths"
        );
    }
}

#[cfg(test)]
mod bundled_tests {
    use super::*;

    const ID: &str = "com.example.account";

    fn runtime(root: &Path) -> Platform {
        Platform::new(
            root.join("data").display().to_string(),
            root.join("cache").display().to_string(),
            "en-US".to_string(),
        )
        .unwrap()
    }

    fn manifest(version: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "lxPluginId": ID, "minRuntime": crate::SDK_RUNTIME_VERSION,
            "version": version,
            "pages": []
        }))
        .unwrap()
    }

    fn ship(runtime: &Platform, version: &str) {
        runtime.put_asset(format!("lxplugin/{ID}/lxplugin.json"), manifest(version));
        runtime.put_asset(format!("lxplugin/{ID}/logic.js"), b"export {}".to_vec());
    }

    fn declared(req: &str) -> BTreeMap<String, LxPlugin> {
        BTreeMap::from([(
            "account".to_string(),
            LxPlugin {
                lx_plugin_id: ID.to_string(),
                version: req.to_string(),
            },
        )])
    }

    fn fingermark() -> String {
        format!("fm-bundled-{}", uuid::Uuid::new_v4())
    }

    fn semver(version: &str) -> SemanticVersion {
        SemanticVersion::from_version(&Version::parse(version).unwrap())
    }

    /// An earlier install of `version`, recorded in metadata.
    fn install(root: &Path, fingermark: &str, version: &str) -> PathBuf {
        let dir = root.join(format!("installed-{fingermark}-{version}"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("lxplugin.json"), manifest(version)).unwrap();
        metadata::plugin_installed_upsert(
            fingermark,
            ID,
            InstalledPluginRecord {
                version: semver(version),
                channel: Channel::Release,
                install_path: dir.to_string_lossy().into_owned(),
                checksum_sha256: None,
                updated_at: 0,
            },
        )
        .unwrap();
        dir
    }

    /// A downloaded update of `version`, staged as pending.
    fn stage(root: &Path, fingermark: &str, version: &str) -> PathBuf {
        let src = root.join(format!("src-{fingermark}-{version}"));
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("lxplugin.json"), manifest(version)).unwrap();
        let archive = root.join(format!("{fingermark}-{version}.lxplugin"));
        let encoder =
            zstd::stream::write::Encoder::new(fs::File::create(&archive).unwrap(), 0).unwrap();
        let mut builder = tar::Builder::new(encoder);
        builder.append_dir_all(".", &src).unwrap();
        builder.into_inner().unwrap().finish().unwrap();
        metadata::plugin_pending_upsert(
            fingermark,
            ID,
            PendingPluginRecord {
                version: semver(version),
                channel: Channel::Release,
                zip_path: archive.to_string_lossy().into_owned(),
                checksum_sha256: None,
            },
        )
        .unwrap();
        archive
    }

    fn lock(runtime: &Platform, fingermark: &str, req: &str) -> Option<LockedPlugin> {
        apply_pending_and_lock_plugins(runtime, "host.app", fingermark, &declared(req))
            .unwrap()
            .remove(ID)
    }

    #[test]
    fn a_bundled_plugin_installs_without_a_download() {
        metadata::init_for_tests();
        let root = tempfile::tempdir().unwrap();
        let runtime = runtime(root.path());
        ship(&runtime, "1.2.0");
        let fingermark = fingermark();

        let locked = lock(&runtime, &fingermark, "^1.0.0").unwrap();
        assert_eq!(locked.manifest.version, "1.2.0");
        assert!(locked.dir.join("logic.js").is_file());
        assert!(
            locked
                .dir
                .starts_with(plugin_family_dir(&runtime, &fingermark, ID))
        );
        let installed = metadata::plugin_state_get(&fingermark, ID)
            .unwrap()
            .and_then(|state| state.installed)
            .unwrap();
        assert_eq!(installed.version, semver("1.2.0"));
        assert_eq!(installed.channel, Channel::Release);
        assert_eq!(PathBuf::from(installed.install_path), locked.dir);

        // The next session runs the recorded install instead of copying again.
        assert_eq!(
            lock(&runtime, &fingermark, "^1.0.0").unwrap().dir,
            locked.dir
        );
    }

    #[test]
    fn an_install_older_than_the_bundled_copy_is_replaced() {
        metadata::init_for_tests();
        let root = tempfile::tempdir().unwrap();
        let runtime = runtime(root.path());
        ship(&runtime, "1.2.0");

        let older = fingermark();
        let old_dir = install(root.path(), &older, "1.1.0");
        let locked = lock(&runtime, &older, "^1.0.0").unwrap();
        assert_eq!(locked.manifest.version, "1.2.0");
        assert!(!old_dir.exists());

        let newer = fingermark();
        let new_dir = install(root.path(), &newer, "1.3.0");
        let locked = lock(&runtime, &newer, "^1.0.0").unwrap();
        assert_eq!(locked.manifest.version, "1.3.0");
        assert_eq!(locked.dir, new_dir);
    }

    #[test]
    fn a_pending_plugin_cannot_replace_a_newer_matching_install() {
        metadata::init_for_tests();
        let root = tempfile::tempdir().unwrap();
        let runtime = runtime(root.path());
        for pending in ["1.9.0", "1.10.0"] {
            let key = fingermark();
            let current = install(root.path(), &key, "1.10.0");
            let archive = stage(root.path(), &key, pending);
            assert_eq!(lock(&runtime, &key, "^1.0.0").unwrap().dir, current);
            assert!(!archive.exists());
            assert!(
                metadata::plugin_state_get(&key, ID)
                    .unwrap()
                    .unwrap()
                    .pending
                    .is_none()
            );
        }

        let key = fingermark();
        install(root.path(), &key, "2.0.0");
        stage(root.path(), &key, "1.9.0");
        assert_eq!(
            lock(&runtime, &key, "1.9.0").unwrap().manifest.version,
            "1.9.0"
        );
    }

    #[test]
    fn a_pending_update_older_than_the_bundled_copy_is_dropped() {
        metadata::init_for_tests();
        let root = tempfile::tempdir().unwrap();
        let runtime = runtime(root.path());
        ship(&runtime, "1.2.0");

        let older = fingermark();
        let archive = stage(root.path(), &older, "1.1.0");
        let locked = lock(&runtime, &older, "^1.0.0").unwrap();
        assert_eq!(locked.manifest.version, "1.2.0");
        assert!(!archive.exists());
        let state = metadata::plugin_state_get(&older, ID).unwrap().unwrap();
        assert!(state.pending.is_none());

        let newer = fingermark();
        install(root.path(), &newer, "1.2.0");
        stage(root.path(), &newer, "1.3.0");
        assert_eq!(
            lock(&runtime, &newer, "^1.0.0").unwrap().manifest.version,
            "1.3.0"
        );
    }

    #[test]
    fn a_bundled_copy_outside_the_declared_range_is_ignored() {
        metadata::init_for_tests();
        let root = tempfile::tempdir().unwrap();
        let runtime = runtime(root.path());
        ship(&runtime, "1.2.0");
        let fingermark = fingermark();

        assert!(lock(&runtime, &fingermark, "^2.0.0").is_none());
        assert!(
            metadata::plugin_state_get(&fingermark, ID)
                .unwrap()
                .is_none()
        );
        // An installed copy within range still runs when the bundled one cannot.
        install(root.path(), &fingermark, "2.0.1");
        assert_eq!(
            lock(&runtime, &fingermark, "^2.0.0")
                .unwrap()
                .manifest
                .version,
            "2.0.1"
        );
    }

    #[test]
    fn a_bundled_copy_with_another_id_is_ignored() {
        let root = tempfile::tempdir().unwrap();
        let runtime = runtime(root.path());
        runtime.put_asset(
            format!("lxplugin/{ID}/lxplugin.json"),
            serde_json::to_vec(&serde_json::json!({
                "lxPluginId": "com.example.other", "minRuntime": crate::SDK_RUNTIME_VERSION,
                "version": "1.2.0",
                "pages": []
            }))
            .unwrap(),
        );
        let req = PluginVersionReq::parse("^1.0.0").unwrap();
        assert!(bundled_plugin_version(&runtime, ID, &req).is_none());
    }
}
