//! Runtime bootstrap flow (`init`) and startup housekeeping.

use super::*;

/// Prepares the base directory structure for lxapps
fn prepare_directory_structure(runtime: Arc<Platform>) -> Result<(), lingxia_error::Error> {
    let data_dir = runtime.app_data_dir();
    let cache_dir = runtime.app_cache_dir();

    // Create required directories
    let dirs = [
        data_dir.join(LINGXIA_DIR).join(LXAPPS_DIR),
        data_dir.join(LINGXIA_DIR).join(PLUGINS_DIR),
        data_dir.join(LINGXIA_DIR).join(USER_DATA_DIR),
        data_dir.join(LINGXIA_DIR).join(USER_CACHE_DIR),
        lingxia_service::downloads::dir(&runtime.app_data_dir()),
        data_dir.join(LINGXIA_DIR).join(STORAGE_DIR),
        cache_dir.join(LINGXIA_DIR).join(LXAPPS_DIR).join(TEMP_DIR),
    ];

    for dir in &dirs {
        fs::create_dir_all(dir)?;
    }
    // Profile overrides live only in memory, so any profile directory left on
    // disk belongs to a run this process never saw end (a crash, a kill).
    super::data_profile::sweep_stale(&super::data_profile::profiles_base(&data_dir));

    // Disposable, like the rest of the OS cache dir; the store rebuilds what it loses.
    match lingxia_transfer::store::Store::open(
        cache_dir.join(LINGXIA_DIR).join(HTTP_STORE_DIR),
        lingxia_transfer::store::STORE_BUDGET_BYTES,
    ) {
        Ok(store) => lingxia_transfer::store::install(store),
        Err(error) => {
            warn!("HTTP store unavailable: {error}");
        }
    }

    let metadata_path = data_dir.join(LINGXIA_DIR).join(LXAPPS_DB_FILE);
    metadata::init(metadata_path)
}

fn spawn_cache_cleanup(runtime: Arc<Platform>) {
    // The HTTP store keeps its own budget; a pass here catches a budget lowered
    // since the last run.
    if let Some(store) = lingxia_transfer::store::shared() {
        std::mem::drop(crate::executor::spawn(async move {
            if let Err(error) = store.trim(lingxia_transfer::store::STORE_BUDGET_BYTES) {
                warn!("HTTP store trim failed: {error}");
            }
        }));
    }
    let cache_base_dir = runtime
        .app_data_dir()
        .join(LINGXIA_DIR)
        .join(USER_CACHE_DIR);
    lingxia_service::storage::init_storage(
        cache_base_dir.clone(),
        crate::cache::product::sweep_garbage,
    );
    let max_bytes = lingxia_service::storage::usercache_max_bytes();
    std::mem::drop(crate::executor::spawn(async move {
        cleanup_cache_base_dir(&cache_base_dir, max_bytes);
        // The WebView's own cache is outside LingXia's accounting and its clear is
        // async, so it goes only when everything else left the volume short; it
        // makes the first page loads cold.
        let still_short = lingxia_service::storage::keep_reserve()
            == lingxia_service::storage::Reserve::StillShort;
        #[cfg(feature = "webview")]
        if still_short && let Err(error) = lingxia_webview::data_store::clear_cache(None).await {
            crate::warn!("clearing the WebView cache for the storage reserve failed: {error}");
        }
        #[cfg(not(feature = "webview"))]
        let _ = still_short;
    }));
}

fn cleanup_cache_base_dir(cache_base_dir: &Path, max_bytes: u64) {
    if let Ok(entries) = fs::read_dir(cache_base_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() && !file_type.is_symlink() {
                lingxia_service::storage::cleanup_cache_dir(&path, max_bytes);
            }
        }
    }
}

/// Beside the installs: the content hash of the bundle a dev build last installed.
const DEV_BUNDLE_HASH_SUFFIX: &str = ".dev-bundle-hash";

/// Hash of `appid`'s bundled assets, paths and bytes; `None` when they cannot be read.
fn bundled_home_hash(runtime: &Platform, appid: &str) -> Option<String> {
    let mut files = Vec::new();
    for entry in runtime.asset_dir_iter(appid) {
        let mut entry = entry.ok()?;
        let mut bytes = Vec::new();
        entry.reader.read_to_end(&mut bytes).ok()?;
        files.push((entry.path.to_string(), bytes));
    }
    Some(content_hash(files))
}

/// Order-independent over the listing: files are sorted by path first.
fn content_hash(mut files: Vec<(String, Vec<u8>)>) -> String {
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut context = ring::digest::Context::new(&ring::digest::SHA256);
    for (path, bytes) in &files {
        context.update(path.as_bytes());
        context.update(&[0]);
        context.update(&(bytes.len() as u64).to_le_bytes());
        context.update(bytes);
    }
    context
        .finish()
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(super) fn installed_home_version(
    appid: &str,
    release_type: Channel,
) -> Result<Option<Version>, lingxia_error::Error> {
    let Some(record) = metadata::recover_missing_trial(appid, release_type)? else {
        return Ok(None);
    };

    if record.needs_forward_repair() {
        return Ok(Some(Version {
            major: record.version.major,
            minor: record.version.minor,
            patch: record.version.patch,
        }));
    }
    let install_path = Path::new(&record.install_path);
    let manifest_path = install_path.join("lxapp.json");
    if record.install_path.trim().is_empty() || !install_path.is_dir() || !manifest_path.is_file() {
        return Ok(None);
    }

    let manifest = fs::read_to_string(&manifest_path).map_err(lingxia_error::Error::from)?;
    let manifest_json: serde_json::Value = serde_json::from_str(&manifest).map_err(|e| {
        lingxia_error::Error::invalid_data(format!("{}: {}", manifest_path.display(), e))
    })?;
    let config = LxAppConfig::from_value(manifest_json).map_err(|e| {
        lingxia_error::Error::invalid_data(format!("{}: {}", manifest_path.display(), e))
    })?;
    // A retired Home cannot outrank the compatible copy shipped by the host.
    // Keep its record until the bundled replacement passes staging and commits.
    if let Err(error) = lingxia_update::ensure_package_line_readable(
        config.minRuntime.as_deref(),
        appid,
        &config.version,
    ) {
        warn!("Reinstalling bundled home: {}", error).with_appid(appid.to_string());
        return Ok(None);
    }
    if config.get_initial_route().trim().is_empty() {
        warn!(
            "Installed home lxapp manifest has no pages: {}; reinstalling bundled home app",
            manifest_path.display()
        )
        .with_appid(appid.to_string());
        return Ok(None);
    }

    Ok(Some(Version {
        major: record.version.major,
        minor: record.version.minor,
        patch: record.version.patch,
    }))
}

/// Whether this process is an active `lingxia dev` session: a dev websocket is
/// configured either via the `LINGXIA_DEV_WS_URL` env var or `app.json`'s
/// `dev_ws_url` (written by `lingxia dev`). Drives dev-only behaviour such as
/// forcing a bundled-asset refresh and enabling WebView debugging.
pub fn dev_session_active() -> bool {
    let env_active = std::env::var("LINGXIA_DEV_WS_URL")
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false);
    if env_active {
        return true;
    }
    lingxia_host_config::app_config()
        .map(|config| {
            config
                .dev_ws_url
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty())
                || config.dev_pairing.is_some()
        })
        .unwrap_or(false)
}

/// Identify a Runner host before SDK initialization, including direct launches.
/// This designation is process-wide and cannot be revoked by the environment.
pub fn register_runner_host() {
    lingxia_host_config::register_runner_host();
    // Specs drive the Runner while its window is often covered by the
    // terminal or editor.
    keep_responsive_for_development();
}

/// Keep pages and timers running while the host window is covered or the
/// app is in the background. Development hosts only (the Runner, a dev
/// session): it costs battery. Apple only; a no-op elsewhere.
pub fn keep_responsive_for_development() {
    #[cfg(all(feature = "webview", any(target_os = "macos", target_os = "ios")))]
    lingxia_webview::platform::apple::keep_responsive_for_development();
}

pub fn runner_active() -> bool {
    lingxia_host_config::runner_active()
}

/// Initialize the LxApps singleton using the host app configuration from host-config.
pub fn init(runtime: Platform) -> Result<Option<String>, lingxia_error::Error> {
    init_with_native_authority(runtime, None, None, Box::new(|_, _, _, _| Ok(())))
        .map(|(home_app_id, _, _)| home_app_id)
}

type NativeAuthorityInstaller = dyn FnOnce(
        crate::NativeControlPlaneAuthority,
        crate::NativeControlPlaneAuthority,
        crate::NativeControlPlaneAuthority,
        crate::terminal_automation::TerminalAutomationAuthority,
    ) -> Result<(), lingxia_error::Error>
    + 'static;

/// Private Rust-ABI edge used by the `lingxia` platform facade. Keeping this
/// symbol out of the Rust public API prevents a linked extension from entering
/// bootstrap, obtaining its token, or pre-installing a resolver through safe
/// Rust. The ABI edge never returns the native token.
#[unsafe(export_name = "lingxia_lxapp_platform_bootstrap_v1")]
pub(crate) extern "Rust" fn platform_bootstrap(
    runtime: Platform,
    app_grant_resolver: Option<Arc<crate::host::AppResourceGrantResolver>>,
    devtools_grant_resolver: Option<Arc<crate::host::DevtoolsResourceGrantResolver>>,
    install_authorities: Box<NativeAuthorityInstaller>,
) -> Result<
    (
        Option<String>,
        crate::terminal_automation::TerminalAutomationAuthority,
        crate::NativeControlPlaneAuthority,
    ),
    lingxia_error::Error,
> {
    init_with_native_authority(
        runtime,
        app_grant_resolver,
        devtools_grant_resolver,
        install_authorities,
    )
}

fn init_with_native_authority(
    runtime: Platform,
    app_grant_resolver: Option<Arc<crate::host::AppResourceGrantResolver>>,
    devtools_grant_resolver: Option<Arc<crate::host::DevtoolsResourceGrantResolver>>,
    install_authorities: Box<NativeAuthorityInstaller>,
) -> Result<
    (
        Option<String>,
        crate::terminal_automation::TerminalAutomationAuthority,
        crate::NativeControlPlaneAuthority,
    ),
    lingxia_error::Error,
> {
    // Set up panic hook to capture panic information
    std::panic::set_hook(Box::new(|panic_info| {
        let location = panic_info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown location".to_string());
        let message = if let Some(s) = panic_info.payload().downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = panic_info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "unknown panic message".to_string()
        };

        error!(
            "RUST PANIC on thread {}: {message} at {location}\n{}",
            lingxia_platform::thread_name()
                .as_deref()
                .unwrap_or("without a name"),
            std::backtrace::Backtrace::force_capture()
        );
    }));

    // LingXia bootstrap pre-registers these for static validation. Keep the
    // idempotent call here for embedders that initialize lingxia-lxapp directly.
    crate::host::register_builtin_routes();

    let runtime_arc = Arc::new(runtime.clone());
    super::runtime_registry::set_runtime(runtime_arc.clone());
    super::theme_fonts::warm_up(runtime_arc.clone());
    lingxia_platform::sensors::start_probe();
    install_http_user_agent(&runtime);
    let native_token = crate::terminal_automation::NativeHostRuntimeToken::new(&runtime_arc);
    crate::host::install_bootstrap_resource_grant_resolvers(
        app_grant_resolver,
        devtools_grant_resolver,
    )
    .map_err(|message| lingxia_error::Error::internal(message.to_string()))?;
    let terminal_authority =
        crate::terminal_automation::TerminalAutomationAuthority::for_native_runtime(&native_token);
    install_authorities(
        crate::NativeControlPlaneAuthority::for_native_runtime(&native_token),
        crate::NativeControlPlaneAuthority::for_native_runtime(&native_token),
        crate::NativeControlPlaneAuthority::for_native_runtime(&native_token),
        terminal_authority.clone(),
    )?;
    let browser_registration_authority =
        crate::NativeControlPlaneAuthority::for_native_runtime(&native_token);

    // Prepare directory structure
    if let Err(e) = prepare_directory_structure(runtime_arc.clone()) {
        error!("Failed to prepare directory structure: {}", e);
        return Err(e);
    }

    let num_workers = get_num_workers();
    let executor = LxAppWorkers::init(num_workers)?;

    // Hosts may launch native or web content without a home lxapp. Initialize
    // the manager first so lxapps opened later still have the complete runtime.
    let lxapps_manager = Arc::new(LxApps::new(runtime, executor.clone(), num_workers));
    if let Err(e) = super::runtime_registry::set_lxapps_manager(lxapps_manager.clone()) {
        error!("{}", e);
        return Err(lingxia_error::Error::internal(e.to_string()));
    }

    let (Some(home_app_id), Some(home_app_version)) = (
        lingxia_host_config::home_app_id(),
        lingxia_host_config::home_app_version(),
    ) else {
        info!("LxApps initialized without a home lxapp");
        spawn_cache_cleanup(runtime_arc);
        return Ok((None, terminal_authority, browser_registration_authority));
    };
    super::refuse_registered_owner(home_app_id)?;
    let home_app_id = home_app_id.to_string();

    let bundled_home_version = match Version::parse(home_app_version) {
        Ok(version) => version,
        Err(e) => {
            error!(
                "Invalid bundled home lxapp version '{}': {}",
                home_app_version, e
            )
            .with_appid(home_app_id.clone());
            return Err(lingxia_error::Error::invalid_arg(format!(
                "invalid bundled home lxapp version '{home_app_version}': {e}"
            )));
        }
    };
    let home_channel = crate::default_channel();
    let installed_home_version = match installed_home_version(&home_app_id, home_channel) {
        Ok(version) => version,
        Err(e) => {
            warn!("Failed to inspect installed home lxapp version: {}", e)
                .with_appid(home_app_id.clone());
            None
        }
    };

    let dev_session_active = dev_session_active();
    // A dev build reinstalls when the bundled bytes changed, whatever the version says.
    let dev_bundle = (lingxia_host_config::env() == lingxia_host_config::AppEnv::Dev)
        .then(|| bundled_home_hash(&runtime_arc, &home_app_id))
        .flatten();
    let marker = runtime_arc
        .app_data_dir()
        .join(LINGXIA_DIR)
        .join(LXAPPS_DIR)
        .join(format!("{home_app_id}{DEV_BUNDLE_HASH_SUFFIX}"));
    let dev_bundle_changed = dev_bundle
        .as_ref()
        .is_some_and(|hash| fs::read_to_string(&marker).ok().as_deref() != Some(hash.as_str()));
    let should_reinstall_home = dev_session_active
        || dev_bundle_changed
        || installed_home_version
            .as_ref()
            .map(|installed| installed < &bundled_home_version)
            .unwrap_or(true);

    // In dev mode the home app is served directly from its `DevPath` root (the
    // freshly-built `dist`), not from bundled assets — so it must not be
    // installed/reinstalled from the runner's assets (which don't contain the
    // dev lxapp). `LxApp::new_as_home` loads it straight from the dev root.
    let home_is_dev_sourced = matches!(
        super::lxapp_bundle_source_for(&home_app_id),
        Some(super::LxAppBundleSource::DevPath { .. })
    );

    if home_is_dev_sourced {
        info!("Home lxapp is dev-sourced; serving from dev root, skipping bundled-asset install")
            .with_appid(home_app_id.clone());
    } else if should_reinstall_home {
        let reason = if dev_session_active {
            "dev session active; refreshing from bundled assets".to_string()
        } else if dev_bundle_changed {
            "dev build's bundled assets changed".to_string()
        } else {
            match installed_home_version {
                None => "home lxapp is not installed or install is invalid".to_string(),
                Some(installed) => format!(
                    "bundled version {} is newer than installed {}",
                    bundled_home_version, installed
                ),
            }
        };
        info!("Installing home lxapp from bundled assets: {}", reason)
            .with_appid(home_app_id.clone());
        if let Err(e) = crate::update::UpdateManager::install_from_assets(
            runtime_arc.clone(),
            &home_app_id,
            home_app_version,
        ) {
            error!("Failed to install home LxApp: {}", e);
            crate::update::UpdateManager::repair_on_next_open(
                runtime_arc.clone(),
                &home_app_id,
                home_channel,
            );
            if metadata::get(&home_app_id, home_channel)?.is_none()
                && metadata::downloaded_get(&home_app_id, home_channel)?.is_none()
            {
                return Err(e);
            }
        } else if let Some(hash) = &dev_bundle {
            let _ = fs::write(&marker, hash);
        }
    }
    if !home_is_dev_sourced && !dev_session_active {
        let has_pending_home_update = metadata::downloaded_get(&home_app_id, home_channel)
            .map(|record| record.is_some())
            .unwrap_or(false);
        if has_pending_home_update {
            match crate::update::UpdateManager::apply_downloaded_update(
                runtime_arc.clone(),
                &home_app_id,
                home_channel,
            ) {
                Ok(()) => {
                    info!("Applied pending home lxapp update before startup")
                        .with_appid(home_app_id.clone());
                }
                Err(e) => {
                    warn!("Failed to apply pending home lxapp update: {}", e)
                        .with_appid(home_app_id.clone());
                }
            }
        }
    }
    // Create the home LxApp instance (loads lxapp.json once) under the same
    // per-app transition lock used by ordinary opens and restarts.
    let home_app = match lxapps_manager.initialize_home_lxapp(home_app_id.clone()) {
        Ok(app) => app,
        Err(e) => {
            error!("Failed to setup home LxApp: {}", e).with_appid(home_app_id.clone());
            return Err(e);
        }
    };

    // Pre-create JS worker for home lxapp when enabled. Native-only hosts skip this path.
    if let Err(e) = home_app.executor.create_app_svc(home_app.clone()) {
        error!("Failed to trigger home app service: {}", e).with_appid(home_app_id.clone());
    }

    info!("LxApps initialized successfully");

    spawn_cache_cleanup(runtime_arc.clone());
    Ok((
        Some(home_app_id),
        terminal_authority,
        browser_registration_authority,
    ))
}

/// Names the product, platform and runtime in the User-Agent of every request Logic, upload
/// and download send.
fn install_http_user_agent(runtime: &Platform) {
    let device = runtime.device_info();
    let config = lingxia_host_config::app_config();
    let ua = http_user_agent(&UserAgentParts {
        product_name: config.map_or("", |c| c.product_name.as_str()),
        product_id: &runtime.get_app_identifier().unwrap_or_default(),
        product_version: config.map_or("", |c| c.product_version.as_str()),
        os_name: &device.os_name,
        os_version: &device.os_version,
        runtime_version: crate::SDK_RUNTIME_VERSION,
    });
    if let Err(e) = rong_rt::set_user_agent(ua) {
        warn!("Failed to set the HTTP User-Agent: {}", e);
    }
}

struct UserAgentParts<'a> {
    /// The non-localized `productName`.
    product_name: &'a str,
    /// The host's bundle id / package name, used when the name is no HTTP token.
    product_id: &'a str,
    product_version: &'a str,
    os_name: &'a str,
    os_version: &'a str,
    runtime_version: &'a str,
}

/// `<Product>/<version> (<Platform> <OS version>) LingXia/<runtime>`,
/// e.g. `Helper/2.3.1 (Android 14) LingXia/0.32.0`.
fn http_user_agent(parts: &UserAgentParts) -> String {
    let name: String = parts.product_name.chars().filter(|c| *c != ' ').collect();
    let product = if !name.is_empty() && name.chars().all(is_token_char) {
        name
    } else {
        parts
            .product_id
            .chars()
            .filter(|c| is_token_char(*c))
            .collect()
    };
    let version: String = parts
        .product_version
        .chars()
        .filter(|c| is_token_char(*c))
        .collect();
    let product = match (product.is_empty(), version.is_empty()) {
        (true, _) => String::new(),
        (false, true) => format!("{product} "),
        (false, false) => format!("{product}/{version} "),
    };
    let runtime = parts.runtime_version;
    match platform_comment(parts.os_name, parts.os_version) {
        Some(platform) => format!("{product}({platform}) LingXia/{runtime}"),
        None => format!("{product}LingXia/{runtime}"),
    }
}

/// An HTTP `tchar`.
fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c)
}

/// `<Platform> <OS version>`, or just the platform when the version is unknown.
fn platform_comment(os_name: &str, os_version: &str) -> Option<String> {
    let platform = match os_name.trim() {
        "" => return None,
        "Harmony" => "HarmonyOS",
        other => other,
    };
    let os_version = os_version.trim();
    let os_version = match platform {
        // The kernel reports 10.0 for both; build 22000 is the first Windows 11.
        "Windows" => windows_release(os_version),
        // The OS full name carries build fields after major.minor.
        "HarmonyOS" => os_version.split('.').take(2).collect::<Vec<_>>().join("."),
        _ => os_version.to_string(),
    };
    let os_version: String = os_version
        .chars()
        .filter(|c| c.is_ascii_graphic() && !matches!(c, '(' | ')' | '\\'))
        .collect();
    Some(
        if os_version.is_empty() || os_version.eq_ignore_ascii_case("unknown") {
            platform.to_string()
        } else {
            format!("{platform} {os_version}")
        },
    )
}

/// `10.0.26100 (24H2)` → `11`; `10.0.19045 (22H2)` → `10`.
fn windows_release(os_version: &str) -> String {
    let mut fields = os_version.split(['.', ' ']);
    let (Some(major), Some(_minor), Some(build)) = (fields.next(), fields.next(), fields.next())
    else {
        return String::new();
    };
    match (major, build.parse::<u32>()) {
        ("10", Ok(build)) if build >= 22_000 => "11".to_string(),
        ("10", Ok(_)) => "10".to_string(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod dev_bundle_tests {
    use super::content_hash;

    #[test]
    fn the_hash_follows_content_and_paths_not_listing_order() {
        let a = vec![
            ("x/a.js".to_string(), b"1".to_vec()),
            ("x/b.js".to_string(), b"2".to_vec()),
        ];
        let mut reordered = a.clone();
        reordered.reverse();
        assert_eq!(content_hash(a.clone()), content_hash(reordered));
        let mut edited = a.clone();
        edited[1].1 = b"3".to_vec();
        assert_ne!(content_hash(a.clone()), content_hash(edited));
        let mut renamed = a.clone();
        renamed[0].0 = "x/c.js".to_string();
        assert_ne!(content_hash(a), content_hash(renamed));
    }
}

#[cfg(test)]
mod user_agent_tests {
    use super::{UserAgentParts, http_user_agent};

    fn ua(product_name: &str, os_name: &str, os_version: &str) -> String {
        http_user_agent(&UserAgentParts {
            product_name,
            product_id: "com.example.helper",
            product_version: "2.3.1",
            os_name,
            os_version,
            runtime_version: "0.32.0",
        })
    }

    #[test]
    fn names_the_product_each_platform_and_the_runtime() {
        let cases = [
            ("Android", "14", "Helper/2.3.1 (Android 14) LingXia/0.32.0"),
            ("iOS", "18.2", "Helper/2.3.1 (iOS 18.2) LingXia/0.32.0"),
            ("macOS", "15.3", "Helper/2.3.1 (macOS 15.3) LingXia/0.32.0"),
            (
                "Harmony",
                "5.1.0.150",
                "Helper/2.3.1 (HarmonyOS 5.1) LingXia/0.32.0",
            ),
            (
                "Windows",
                "10.0.26100 (24H2)",
                "Helper/2.3.1 (Windows 11) LingXia/0.32.0",
            ),
            (
                "Windows",
                "10.0.19045 (22H2)",
                "Helper/2.3.1 (Windows 10) LingXia/0.32.0",
            ),
        ];
        for (os, version, expected) in cases {
            assert_eq!(ua("Helper", os, version), expected);
        }
    }

    #[test]
    fn a_name_with_spaces_loses_them() {
        assert_eq!(
            ua("LingXia Showcase", "macOS", "15.3"),
            "LingXiaShowcase/2.3.1 (macOS 15.3) LingXia/0.32.0"
        );
    }

    #[test]
    fn a_name_that_is_no_token_falls_back_to_the_app_id() {
        assert_eq!(
            ua("助手", "Android", "14"),
            "com.example.helper/2.3.1 (Android 14) LingXia/0.32.0"
        );
        assert_eq!(
            ua("Hel/per", "Android", "14"),
            "com.example.helper/2.3.1 (Android 14) LingXia/0.32.0"
        );
    }

    #[test]
    fn an_unknown_os_version_leaves_only_the_platform() {
        assert_eq!(
            ua("Helper", "Android", "Unknown"),
            "Helper/2.3.1 (Android) LingXia/0.32.0"
        );
        assert_eq!(
            ua("Helper", "macOS", ""),
            "Helper/2.3.1 (macOS) LingXia/0.32.0"
        );
        assert_eq!(
            ua("Helper", "Windows", "24H2"),
            "Helper/2.3.1 (Windows) LingXia/0.32.0"
        );
    }

    #[test]
    fn the_result_is_a_valid_header_value() {
        let ua = ua("Helper", "Android", "14 (beta)\n");
        assert_eq!(ua, "Helper/2.3.1 (Android 14beta) LingXia/0.32.0");
        assert!(http::HeaderValue::from_str(&ua).is_ok());
    }
}
