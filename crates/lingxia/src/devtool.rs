use std::path::PathBuf;
use std::sync::OnceLock;

use lingxia_platform::traits::prelude::*;

const LXAPP_PATH_ENV: &str = "LINGXIA_LXAPP_PATH";
const RUNNER_WEB_URL_ENV: &str = "LINGXIA_RUNNER_WEB_URL";

mod net;
mod sync;

pub use net::connect_dev_server;

#[derive(Debug, serde::Deserialize)]
#[allow(non_snake_case)]
struct LxAppManifest {
    appId: String,
    version: String,
}

/// Identity of the LxApp currently exposed through host devtool helpers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LxAppDevIdentity {
    /// LxApp id from `lxapp.json`.
    pub appid: String,
    /// LxApp version from `lxapp.json`.
    pub version: String,
}

/// Explicit host devtool configuration for loading an unpacked LxApp bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LxAppDevConfig {
    /// Root directory that contains the runnable LxApp bundle.
    pub root: PathBuf,
    /// LxApp identity advertised to the host runtime.
    pub identity: LxAppDevIdentity,
}

static LXAPP_DEV_CONFIG: OnceLock<LxAppDevConfig> = OnceLock::new();

/// Installs an explicit devtool bundle override for the current process.
///
/// Returns `true` when the configuration is installed or when the same
/// configuration had already been installed. Returns `false` when a conflicting
/// config was already present.
pub fn install_lxapp_dev_config(config: LxAppDevConfig) -> bool {
    if let Some(existing) = LXAPP_DEV_CONFIG.get() {
        if existing == &config {
            return true;
        }
        log::warn!(
            "Lxapp dev config already set for appid={}, refusing conflicting appid={}",
            existing.identity.appid,
            config.identity.appid
        );
        return false;
    }

    match LXAPP_DEV_CONFIG.set(config.clone()) {
        Ok(()) => {
            enable_dev_view_globals();
            log::info!(
                "Installed explicit lxapp dev config: appid={}, version={}, root={}",
                config.identity.appid,
                config.identity.version,
                config.root.display()
            );
            true
        }
        Err(_) => {
            log::warn!("Lxapp dev config already set");
            false
        }
    }
}

/// GPU page isolates created from now on carry the dev-session globals.
fn enable_dev_view_globals() {
    #[cfg(target_os = "android")]
    lingxia_view_android::lingxia_view::engine::enable_dev_globals();
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    lingxia_view_apple::lingxia_view::engine::enable_dev_globals();
    #[cfg(target_env = "ohos")]
    lingxia_view_harmony::lingxia_view::engine::enable_dev_globals();
}

pub(crate) fn lxapp_dev_config() -> Option<&'static LxAppDevConfig> {
    LXAPP_DEV_CONFIG.get()
}

// Simulated-device control lives in `lxapp::device` so both the devtool
// handlers and the `lx.automation()` host tier share one registry. Re-exported
// here to keep the `lingxia::dev::device_*` / `register_device_controller`
// surface (and the runner's call site) unchanged.
pub use lxapp::device::{
    Appearance, Contrast, DeviceChange, DeviceController, DeviceEntry, DevicePostureEntry,
    DeviceState, adaptive_device_target, device_get, device_list, device_set,
    register_device_controller,
};

fn resolve_runnable_lxapp_path(path: &std::path::Path) -> PathBuf {
    let dist_path = path.join("dist");
    if dist_path.join("lxapp.json").exists() {
        return dist_path;
    }
    path.to_path_buf()
}

fn read_lxapp_manifest(path: &std::path::Path) -> Result<LxAppManifest, String> {
    let manifest_path = path.join("lxapp.json");
    let content = std::fs::read_to_string(&manifest_path)
        .map_err(|e| format!("failed to read {}: {}", manifest_path.display(), e))?;
    let manifest: LxAppManifest = serde_json::from_str(&content)
        .map_err(|e| format!("invalid {}: {}", manifest_path.display(), e))?;
    let appid = manifest.appId.trim();
    if appid.is_empty() {
        return Err(format!(
            r#""appId" must not be empty in {}"#,
            manifest_path.display()
        ));
    }
    let version = manifest.version.trim();
    if version.is_empty() {
        return Err(format!(
            r#""version" must not be empty in {}"#,
            manifest_path.display()
        ));
    }
    Ok(LxAppManifest {
        appId: appid.to_string(),
        version: version.to_string(),
    })
}

/// Installs devtool config from the `LINGXIA_LXAPP_PATH` environment variable.
///
/// The path may point either at a built `dist/` directory or at a project root
/// that contains one.
pub fn install_lxapp_dev_config_from_env() -> bool {
    let Ok(raw_path) = std::env::var(LXAPP_PATH_ENV) else {
        return false;
    };

    let path = raw_path.trim();
    if path.is_empty() {
        log::warn!("{LXAPP_PATH_ENV} is set but empty; ignoring");
        return false;
    }

    let root = resolve_runnable_lxapp_path(&PathBuf::from(path));
    if !root.exists() {
        log::warn!("{LXAPP_PATH_ENV} path does not exist: {}", root.display());
        return false;
    }
    if !root.join("logic.js").exists() {
        log::warn!(
            "{LXAPP_PATH_ENV} logic.js not found in {} (continuing; build output may be incomplete)",
            root.display()
        );
    }

    let manifest = match read_lxapp_manifest(&root) {
        Ok(manifest) => manifest,
        Err(err) => {
            log::warn!(
                "Failed to initialize lxapp dev config from {}={}: {}",
                LXAPP_PATH_ENV,
                path,
                err
            );
            return false;
        }
    };

    install_lxapp_dev_config(LxAppDevConfig {
        root,
        identity: LxAppDevIdentity {
            appid: manifest.appId,
            version: manifest.version,
        },
    })
}

fn build_host_app_config(
    runtime: &lingxia_platform::Platform,
    dev_config: &LxAppDevConfig,
) -> lingxia_host_config::AppConfig {
    build_default_host_app_config(
        runtime,
        dev_config.identity.appid.clone(),
        dev_config.identity.version.clone(),
    )
}

fn build_default_host_app_config(
    runtime: &lingxia_platform::Platform,
    home_app_id: String,
    home_app_version: String,
) -> lingxia_host_config::AppConfig {
    let product_name = runtime
        .get_app_identifier()
        .ok()
        .filter(|value: &String| !value.trim().is_empty())
        .unwrap_or_else(|| "LingXia Host".to_string());

    lingxia_host_config::AppConfig {
        product_name,
        product_names: Default::default(),
        languages: Vec::new(),
        sdk_text: Default::default(),
        product_version: env!("CARGO_PKG_VERSION").to_string(),
        lingxia_id: None,
        lingxia_server: None,
        lingxia_servers: Default::default(),
        env: lingxia_host_config::AppEnv::Dev,
        home_app_id,
        home_app_version,
        splash: None,
        dev_ws_url: None,
        dev_bundle_base_url: None,
        dev_pairing: None,
        app_links: None,
        theme: None,
        settings_destination: None,
        browser: Default::default(),
        capabilities: None,
        panels: None,
        guest_surfaces: Vec::new(),
        update_trusted_public_keys: Vec::new(),
        update_channel: None,
        update_channels: Default::default(),
        update_check_interval_secs: None,
        store_listing_ids: Default::default(),
        private_network: None,
        guest_network: Default::default(),
    }
}

fn build_web_runner_app_config(
    runtime: &lingxia_platform::Platform,
) -> lingxia_host_config::AppConfig {
    build_default_host_app_config(runtime, String::new(), String::new())
}

pub(crate) fn prepare_host_app_config(
    runtime: &std::sync::Arc<lingxia_platform::Platform>,
    load_bundled: impl FnOnce(
        &std::sync::Arc<lingxia_platform::Platform>,
    ) -> Option<lingxia_host_config::AppConfig>,
) -> Option<lingxia_host_config::AppConfig> {
    let _ = install_lxapp_dev_config_from_env();

    let Some(dev_config) = lxapp_dev_config() else {
        if std::env::var(RUNNER_WEB_URL_ENV)
            .ok()
            .is_some_and(|value| !value.trim().is_empty())
        {
            let mut config = match runtime.read_asset("app.json") {
                Ok(_) => load_bundled(runtime)?,
                Err(error)
                    if error.is(lingxia_error::code::NOT_FOUND)
                        && error.message() == "app.json" =>
                {
                    build_web_runner_app_config(runtime.as_ref())
                }
                Err(error) => {
                    log::error!("Failed to read app.json: {}", error);
                    return None;
                }
            };
            config.home_app_id.clear();
            config.home_app_version.clear();
            return Some(config);
        }
        return load_bundled(runtime);
    };

    let mut app_config = match runtime.read_asset("app.json") {
        Ok(_) => load_bundled(runtime)?,
        Err(error) if error.is(lingxia_error::code::NOT_FOUND) && error.message() == "app.json" => {
            log::info!(
                "Bootstrapping host in explicit lxapp dev mode using host defaults for {}",
                dev_config.identity.appid
            );
            build_host_app_config(runtime.as_ref(), dev_config)
        }
        Err(e) => {
            log::error!("Failed to read app.json: {}", e);
            return None;
        }
    };
    if let Some(path) = std::env::var_os("LINGXIA_RUNNER_THEME") {
        let bytes = std::fs::read(path)
            .inspect_err(|error| log::error!("Runner theme: {error}"))
            .ok()?;
        let runner: lingxia_host_config::ThemeConfig = serde_json::from_slice(&bytes)
            .inspect_err(|error| log::error!("Runner theme: {error}"))
            .ok()?;
        let theme = app_config.theme.get_or_insert_with(Default::default);
        theme.pack = runner.pack;
        theme.written = runner.written;
    }
    app_config.home_app_id = dev_config.identity.appid.clone();
    app_config.home_app_version = dev_config.identity.version.clone();
    Some(app_config)
}

/// Active bundle sync endpoint and optional HMAC auth credentials, populated
/// by `dev-bridge` after authenticating with a paired CLI (or loaded from the
/// last-known paired endpoint for the 3s pre-init prefetch).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevBundleAuth {
    pub device_id: String,
    pub device_token: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevBundleEndpoint {
    pub base_url: String,
    pub auth: Option<DevBundleAuth>,
}

static ACTIVE_BUNDLE_ENDPOINT: std::sync::RwLock<Option<DevBundleEndpoint>> =
    std::sync::RwLock::new(None);

pub fn set_active_bundle_endpoint(endpoint: Option<DevBundleEndpoint>) {
    *ACTIVE_BUNDLE_ENDPOINT
        .write()
        .unwrap_or_else(|e| e.into_inner()) = endpoint;
}

pub fn active_bundle_endpoint() -> Option<DevBundleEndpoint> {
    ACTIVE_BUNDLE_ENDPOINT
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Pull the home lxapp's dev bundle before the runtime starts. Dev sessions
/// only; a no-op without a dev bundle server.
///
/// The dev server is a network hop (adb reverse, Wi-Fi), so the platform
/// shell calls this on a background thread before init: init then adopts the
/// outcome without fetching on its own (UI) thread.
pub fn prepare_dev_bundles(platform: impl Into<lingxia_platform::Platform>) {
    let runtime = std::sync::Arc::new(platform.into());
    let Some(config) = prepare_host_app_config(&runtime, crate::bootstrap::load_bundled_app_config)
    else {
        return;
    };
    let home_id = config.home_app_id.trim().to_string();
    if home_id.is_empty() {
        return;
    }
    let (base_url, auth, deadline) = if let Some(endpoint) = active_bundle_endpoint() {
        (
            Some(endpoint.base_url),
            endpoint.auth,
            std::time::Instant::now() + PREFETCH_PAIRING_DEADLINE,
        )
    } else if let Some(url) = config.dev_bundle_base_url.clone() {
        (
            Some(url),
            None,
            std::time::Instant::now() + PREPARE_DEADLINE,
        )
    } else {
        // Mobile dev-pairing host with no pre-loaded endpoint yet: skip prefetch
        // and let hot-reload sync once the authenticated bridge connects.
        return;
    };
    let outcome = sync::sync_from(
        runtime,
        base_url.as_deref(),
        auth.as_ref(),
        &home_id,
        deadline,
    );
    *lock(&PREPARED_HOME) = Some((home_id, outcome));
}

/// Home's pre-init sync outcome, taken by init.
type Prepared = (String, Result<sync::DevBundleSync, String>);
static PREPARED_HOME: std::sync::Mutex<Option<Prepared>> = std::sync::Mutex::new(None);
/// Pre-init, off the UI thread: a whole bundle over a slow link.
const PREPARE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(60);
/// Pre-init prefetch for mobile pairing builds: try last-known address briefly,
/// then defer to hot-reload once the authenticated bridge connects.
const PREFETCH_PAIRING_DEADLINE: std::time::Duration = std::time::Duration::from_secs(3);
/// A sync on the thread that needs it (init without a pre-init pull, a dev restart).
const SYNC_DEADLINE: std::time::Duration = std::time::Duration::from_secs(10);
/// How long an open waits for its app's sync before using the installed bundle.
const OPEN_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

pub(crate) fn prepare_bundle_sources(runtime: &std::sync::Arc<lingxia_platform::Platform>) {
    lxapp::set_dev_bundle_preparer(prepare_dev_bundle_for_open);
    if let Some(theme) = std::env::var_os("LINGXIA_RUNNER_THEME")
        && let Some(beside) = std::path::Path::new(&theme).parent()
    {
        lxapp::theme::take_host_fonts(runtime, beside);
    }
    let home_id = lingxia_host_config::app_config()
        .map(|config| config.home_app_id.trim().to_string())
        .unwrap_or_default();
    if !home_id.is_empty() {
        let prepared = lock(&PREPARED_HOME)
            .take()
            .filter(|(id, _)| *id == home_id)
            .map(|(_, outcome)| outcome);
        let outcome = prepared.unwrap_or_else(|| {
            sync::sync_dev_bundle(
                runtime.clone(),
                &home_id,
                std::time::Instant::now() + SYNC_DEADLINE,
            )
        });
        // Home's own instance asks next, so record the answer: a `listen`
        // session publishes only its lxapp, and an unreachable server must
        // not cost home a second timeout.
        record_sync(&home_id, outcome, "home lxapp");
    }
    register_bundle_source_override();
}

/// Remember what a sync of `app_id` told about the server.
fn record_sync(app_id: &str, outcome: Result<sync::DevBundleSync, String>, what: &str) {
    match outcome {
        Ok(sync::DevBundleSync::NotPublished) => {
            lock(&UNPUBLISHED).insert(app_id.to_string());
        }
        Ok(_) => {}
        Err(err) => {
            *lock(&UNREACHABLE_UNTIL) = Some(std::time::Instant::now() + UNREACHABLE_BACKOFF);
            log::warn!("Failed to sync dev {what} bundle for {app_id}: {err}");
        }
    }
}

/// App ids the dev server had no manifest for, since the dev session last
/// connected. A new connection may serve more, so it clears this.
static UNPUBLISHED: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());
/// After a failed fetch, opens skip the dev server until then, so an
/// unreachable host costs one timeout and not one per open.
static UNREACHABLE_UNTIL: std::sync::Mutex<Option<std::time::Instant>> =
    std::sync::Mutex::new(None);
const UNREACHABLE_BACKOFF: std::time::Duration = std::time::Duration::from_secs(30);

/// Opens can run on a UI thread, so the sync runs on its own thread and the open
/// waits at most [`OPEN_WAIT`]; a sync still running then finishes for later
/// opens while this one uses the installed bundle.
fn prepare_dev_bundle_for_open(app_id: &str) {
    if lxapp::is_dev_bundle_appid(app_id) || lock(&UNPUBLISHED).contains(app_id) {
        return;
    }
    if lock(&UNREACHABLE_UNTIL).is_some_and(|until| std::time::Instant::now() < until) {
        return;
    }
    let Ok(runtime) = crate::runtime::platform() else {
        return;
    };
    if !lock(&SYNCING).insert(app_id.to_string()) {
        return;
    }
    let (done, wait) = std::sync::mpsc::channel();
    let id = app_id.to_string();
    let spawned = std::thread::Builder::new()
        .name("lingxia-dev-sync".into())
        .spawn(move || {
            let deadline = std::time::Instant::now() + SYNC_DEADLINE;
            record_sync(&id, sync::sync_dev_bundle(runtime, &id, deadline), "lxapp");
            lock(&SYNCING).remove(&id);
            let _ = done.send(());
        });
    if let Err(err) = spawned {
        lock(&SYNCING).remove(app_id);
        log::warn!("Failed to start the dev bundle sync for {app_id}: {err}");
        return;
    }
    // An app never installed here has nothing to fall back on: the open waits out the sync.
    let installed = lxapp::installed_lxapp_path(app_id, lxapp::default_channel())
        .is_some_and(|path| std::path::Path::new(&path).join("lxapp.json").is_file());
    let patience = if installed { OPEN_WAIT } else { SYNC_DEADLINE };
    if wait.recv_timeout(patience).is_err() {
        log::warn!("Dev bundle for {app_id} is still syncing; this open uses the installed bundle");
    }
}

/// App ids with a sync in flight.
static SYNCING: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// The GPU View contract this build renders, `(View ABI, contract hash)`, for the dev session to
/// tell whether its compiled pages run here; `None` on a platform without a View.
#[cfg(any(
    target_os = "android",
    target_os = "ios",
    target_os = "macos",
    target_env = "ohos",
    target_os = "windows"
))]
pub fn view_wire() -> Option<(u32, &'static str)> {
    #[cfg(target_os = "android")]
    use lingxia_view_android::lingxia_view::protocol;
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    use lingxia_view_apple::lingxia_view::protocol;
    #[cfg(target_env = "ohos")]
    use lingxia_view_harmony::lingxia_view::protocol;
    #[cfg(target_os = "windows")]
    use lingxia_view_windows::lingxia_view::protocol;
    Some((protocol::VIEW_ABI, protocol::VIEW_CONTRACT))
}

/// No View on this platform.
#[cfg(not(any(
    target_os = "android",
    target_os = "ios",
    target_os = "macos",
    target_env = "ohos",
    target_os = "windows"
)))]
pub fn view_wire() -> Option<(u32, &'static str)> {
    None
}

/// The dev session (re)connected: what it publishes, and whether it is
/// reachable, may have changed.
pub fn dev_session_connected() {
    enable_dev_view_globals();
    lock(&UNPUBLISHED).clear();
    *lock(&UNREACHABLE_UNTIL) = None;
}

fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Sync `appid`'s bundle from the dev server, and point a live instance at
/// it; a dev restart calls this before it reloads.
///
/// Home stays an error when the server has no manifest. Any other app id with
/// no manifest keeps the source it already opened from.
pub fn sync_dev_bundle(appid: &str) -> Result<(), String> {
    let runtime = crate::runtime::platform().map_err(|err| err.to_string())?;
    let home_id = lingxia_host_config::app_config()
        .map(|config| config.home_app_id.trim().to_string())
        .unwrap_or_default();
    match sync::sync_dev_bundle(runtime, appid, std::time::Instant::now() + SYNC_DEADLINE)? {
        sync::DevBundleSync::Ready { root } => {
            lock(&UNPUBLISHED).remove(appid);
            if let Some(app) = lxapp::try_get(appid) {
                app.adopt_dev_bundle(root);
            }
            Ok(())
        }
        sync::DevBundleSync::NotPublished if home_id == appid => {
            Err(format!("dev server has no bundle manifest for {appid}"))
        }
        sync::DevBundleSync::NotPublished | sync::DevBundleSync::Idle => Ok(()),
    }
}

fn register_bundle_source_override() {
    let Some(dev_config) = lxapp_dev_config() else {
        return;
    };
    lxapp::register_dev_bundle_source(dev_config.identity.appid.clone(), dev_config.root.clone());
}

/// Dev sessions: pull `appid`'s latest bundle once and swap the module of its live GPU
/// pages at each of `paths`, keeping their state. Per path: how many pages took it.
pub fn hot_swap_gpu_pages(
    appid: &str,
    paths: &[String],
) -> Result<Vec<Result<usize, String>>, String> {
    let started = std::time::Instant::now();
    sync_dev_bundle(appid)?;
    // Device-side swap timing: the bundle sync here, the module swap in the page host.
    log::info!(
        target: "lingxia_view",
        "VIEW_SWAP pages={} sync_ms={}",
        paths.len(),
        started.elapsed().as_millis()
    );
    Ok(paths
        .iter()
        .map(|path| {
            lxapp::reapply_dev_page_config(appid, path);
            swap_one(appid, path)
        })
        .collect())
}

/// Dev sessions: pull `appid`'s latest bundle once and load the HTML of its live WebView pages
/// at each of `paths` again; Logic and its `data` stay. Per path: how many pages reloaded.
pub fn reload_web_pages(
    appid: &str,
    paths: &[String],
) -> Result<Vec<Result<usize, String>>, String> {
    sync_dev_bundle(appid)?;
    Ok(paths
        .iter()
        .map(|path| {
            lxapp::reapply_dev_page_config(appid, path);
            lxapp::reload_dev_web_pages(appid, path).map_err(|err| err.message().to_string())
        })
        .collect())
}

/// Dev sessions: a saved theme reaches the open pages and chrome of `appid`, or with `None` of
/// every lxapp that takes the host's theme, without a rebuild; no `pack`, its file is gone.
/// Returns how many pages took it.
pub fn apply_dev_theme(
    appid: Option<&str>,
    pack: Option<&str>,
    written: Option<serde_json::Value>,
) -> Result<usize, String> {
    // Pages opened later read `theme.json` from the bundle, which carries the saved one.
    if let Some(appid) = appid {
        sync_dev_bundle(appid)?;
    }
    let absent = match (appid, pack) {
        (None, Some(pack)) => lxapp::theme::absent_host_fonts(pack),
        _ => Vec::new(),
    };
    let pages = lxapp::theme::apply_dev_theme(appid, pack, written)?;
    if !absent.is_empty() {
        fetch_host_fonts(absent);
    }
    Ok(pages)
}

/// Pages stay in the system's font until the fonts are here, then take them all at once.
fn fetch_host_fonts(names: Vec<lingxia_theme::PackedFont>) {
    let spawned = std::thread::Builder::new()
        .name("lingxia-dev-fonts".into())
        .spawn(move || {
            let mut arrived = false;
            for name in names {
                let font = sync::fetch_host_font(name.as_str());
                arrived |= lxapp::theme::receive_host_font(&name, font);
            }
            lxapp::theme::show_host_fonts(arrived);
        });
    if let Err(error) = spawned {
        log::warn!("Failed to fetch the fonts of the host theme: {error}");
    }
}

/// Dev sessions: the project type-check's report for `appid` (`None`: clean), shown over its
/// open GPU pages and those that open later. Returns how many pages got it now.
pub fn show_dev_problems(appid: &str, report: Option<&str>) -> usize {
    lxapp::show_dev_problems(appid, report)
}

fn swap_one(appid: &str, path: &str) -> Result<usize, String> {
    #[cfg(any(
        target_os = "android",
        target_os = "ios",
        target_os = "macos",
        target_env = "ohos",
        target_os = "windows",
        test
    ))]
    // The dev terminal prints this beside the page path: say what happened, not its category.
    return crate::gpu_page::hot_swap(appid, path).map_err(|err| err.message().to_string());
    #[cfg(not(any(
        target_os = "android",
        target_os = "ios",
        target_os = "macos",
        target_env = "ohos",
        target_os = "windows",
        test
    )))]
    {
        let _ = (appid, path);
        Ok(0)
    }
}

/// Reports whether page element input actions are supported on this platform build.
pub fn lxapp_dev_page_input_supported() -> bool {
    cfg!(any(
        target_os = "android",
        target_os = "ios",
        all(target_os = "linux", target_env = "ohos"),
        all(
            feature = "webview-input",
            any(target_os = "macos", target_os = "windows")
        )
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn read_lxapp_manifest_valid() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("lxapp.json"),
            r#"{"appId":"demo","version":"1.0.0"}"#,
        )
        .unwrap();
        let manifest = read_lxapp_manifest(tmp.path()).unwrap();
        assert_eq!(manifest.appId, "demo");
        assert_eq!(manifest.version, "1.0.0");
    }

    #[test]
    fn read_lxapp_manifest_rejects_empty_appid() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("lxapp.json"),
            r#"{"appId":"","version":"1.0.0"}"#,
        )
        .unwrap();
        let err = read_lxapp_manifest(tmp.path()).unwrap_err();
        assert!(err.contains("appId"), "unexpected error: {err}");
    }

    #[test]
    fn read_lxapp_manifest_rejects_empty_version() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("lxapp.json"),
            r#"{"appId":"demo","version":""}"#,
        )
        .unwrap();
        let err = read_lxapp_manifest(tmp.path()).unwrap_err();
        assert!(err.contains("version"), "unexpected error: {err}");
    }

    #[test]
    fn read_lxapp_manifest_rejects_malformed_json() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("lxapp.json"), "not json").unwrap();
        assert!(read_lxapp_manifest(tmp.path()).is_err());
    }

    #[test]
    fn read_lxapp_manifest_rejects_missing_file() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(read_lxapp_manifest(tmp.path()).is_err());
    }

    #[test]
    fn resolve_runnable_lxapp_path_prefers_dist() {
        let tmp = tempfile::tempdir().unwrap();
        let dist = tmp.path().join("dist");
        fs::create_dir_all(&dist).unwrap();
        fs::write(dist.join("lxapp.json"), "{}").unwrap();
        assert_eq!(resolve_runnable_lxapp_path(tmp.path()), dist);
    }

    #[test]
    fn resolve_runnable_lxapp_path_falls_back_when_dist_missing_manifest() {
        let tmp = tempfile::tempdir().unwrap();
        let dist = tmp.path().join("dist");
        fs::create_dir_all(&dist).unwrap();
        assert_eq!(
            resolve_runnable_lxapp_path(tmp.path()),
            tmp.path().to_path_buf()
        );
    }
}
