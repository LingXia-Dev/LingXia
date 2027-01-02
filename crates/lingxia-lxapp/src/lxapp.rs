use dashmap::DashMap;
use http::Uri as HttpUri;
use lingxia_platform::Platform;
use lingxia_platform::traits::app_runtime::ShowLxApp;
use lingxia_platform::traits::capabilities::MainActivation;
use lingxia_platform::traits::prelude::*;
use lingxia_platform::traits::ui::Appearance;
#[cfg(feature = "js-appservice")]
use rong::{JSContext, JSResult, Source, error::HostError};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;
use tokio::time;
use uuid::Uuid;

use self::navbar::NavigationBarState;
use self::page_chrome::{
    AppearancePreference, EffectivePageChromeLayout, LxAppAppearanceState, TabBarPresentation,
    TabBarVisibilityPreference, VisibilityPreference,
};
use crate::appservice::{LxAppWorkers, WorkerTermination};
use crate::page::config::{OrientationConfig, PageConfig, resolve_orientation};
use crate::page::{PageInstance, PageInstanceId};
use crate::startup::LxAppStartupOptions;
use crate::update::UpdateManager;
use crate::{debug, error, info, warn};

pub mod app_display;
pub mod config;
#[doc(hidden)]
pub mod data_profile;
pub mod host_class;
use config::{LxAppConfig, LxAppLogicEntry, LxAppPageEntry};

/// The scene that owns a browser start page: isolated like a page-owned surface, so
/// automation reaches it only while it is shown.
pub(crate) const BROWSER_START_SCENE: &str = "browser-start";

/// A start page made by [`LxApp::create_browser_start_instance`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserStartInstance {
    pub page_instance_id: String,
    /// The app's icon as a file, when it has one.
    pub icon_path: Option<PathBuf>,
    /// The instance's view key, by which a host finds its GPU page.
    pub webtag: String,
}
mod content;
pub mod device_region;
mod display_language;
pub mod host_appearance;
pub mod host_contrast;
pub mod host_theme;
#[cfg_attr(not(feature = "js-appservice"), allow(dead_code))]
pub(crate) mod launch;
#[cfg(feature = "js-appservice")]
mod logic_lease;
#[cfg(feature = "js-appservice")]
pub use logic_lease::LogicLease;
pub use page_instance_host::ModalPickerGuard;
pub(crate) use page_instance_host::PageServiceCreator;
#[cfg(not(feature = "js-appservice"))]
mod logic_lease {
    #[derive(Default)]
    pub(crate) struct LeaseBook;

    impl super::LxApp {
        pub(crate) fn leased(&self) -> bool {
            false
        }

        pub(crate) fn launcher_owned(&self) -> bool {
            false
        }

        pub(crate) fn after_failed_open(&self) {}

        pub(crate) fn mark_shown(&self) {
            if let Some(manager) = super::get_lxapps_manager() {
                manager.cancel_delayed_destroy(&self.appid);
            }
            self.presented
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }
}
pub mod localized_text;
mod messages;
pub(crate) mod metadata;
pub mod navbar;
mod open_request;
pub mod page_chrome;
pub(crate) mod page_discard;
mod page_instance_host;
mod permissions;
pub(crate) use permissions::DomainGrant;
#[cfg(feature = "js-appservice")]
pub mod plugin_page;
pub(crate) mod registry;
#[cfg(all(test, feature = "js-appservice"))]
mod restart_tests;
mod runtime_bootstrap;
mod runtime_ops;
pub use runtime_ops::ensure_version_ready;
pub(crate) mod runtime_registry;
#[cfg(feature = "webview")]
mod scheme;
mod shutdown;
pub(crate) mod surface_retention;
pub use shutdown::{
    block_lxapp_admission, drain_lxapps, resume_lxapp_admission, shutdown_lxapps_except,
};
pub(crate) mod security;
mod surface;
// Off Apple: navigation reaches the native host, which Apple's test stubs do not model.
#[cfg(all(test, not(target_vendor = "apple")))]
mod system_back_tests;
pub use security::{LxAppSecurityPrivilege, is_public_network_address};
pub mod tabbar;
pub mod theme;
mod theme_fonts;
#[cfg(test)]
mod update_recovery_tests;
pub mod uri;
pub(crate) mod version;
use crate::lifecycle::AppServiceEvent;
pub use crate::page::runtime::{
    CloseReason, CreatePageInstanceRequest, CreatedPageInstance, PageDefinition, PageInstanceEvent,
    PageInstanceRuntimeInfo, PageNamedBy, PageOwner, PageQueryInput, PageTarget, PresentationKind,
    ResolvedPage, SceneId,
};
use crate::page::runtime::{
    PageInstanceLifecycleState, PageInstanceRuntimeRecord, transition_page_instance_lifecycle,
};
pub(crate) use display_language::view_display_language_snapshot;
pub use display_language::{
    DisplayLanguageEffectiveSource, DisplayLanguageEffectiveUpdate, DisplayLanguagePreference,
    DisplayLanguageSessionOwner, DisplayLanguageState, DisplayLanguageStateUpdate, LanguageTag,
    add_display_language_effective_listener, begin_display_language_test_run,
    clear_active_display_language_session_override, clear_display_language_session_override,
    display_language, display_language_preferences, display_language_state,
    display_language_state_update, display_right_to_left, end_display_language_test_run,
    initialize_display_language, install_display_language_session_override,
    observe_display_language_state, refresh_display_language_system,
    set_display_language_preference, set_display_language_preference_in,
    subscribe_display_language_effective, subscribe_display_language_state,
};
pub use host_appearance::{
    HostAppearanceState, HostAppearanceUpdate, host_appearance_dark, host_appearance_state,
    host_appearance_update, initialize_host_appearance, observe_host_appearance,
    refresh_host_appearance_system, set_host_appearance_preference,
};
pub use host_contrast::{
    ContrastPreference, HostContrastUpdate, host_contrast_update, initialize_host_contrast,
    set_host_contrast_preference, set_system_high_contrast, system_high_contrast,
};
pub use lingxia_platform::traits::ui::{SurfaceKind, SurfacePosition};
pub use lingxia_surface::Role as SurfaceRole;
pub use lingxia_update::Channel;
#[cfg(feature = "webview")]
use lingxia_webview::runtime::destroy_webview_if_matches;
pub use runtime_bootstrap::dev_session_active as is_dev_session;
pub use runtime_bootstrap::init;
pub use runtime_bootstrap::runner_active as is_runner;
pub use runtime_bootstrap::{keep_responsive_for_development, register_runner_host};
pub(crate) use runtime_ops::notify_current_page_host_visibility;
pub use runtime_ops::{
    close_lxapp, create_page_instance, dispose_page_instance, dispose_page_instance_by_id,
    ensure_builtin_lxapp, ensure_control_lxapp, ensure_control_surface_lxapp,
    ensure_host_surface_owner, ensure_lxapp, ensure_lxapp_ready, get_current_lxapp,
    installed_lxapp_path, is_lxapp_open, is_pull_down_refresh_enabled, list_lxapps,
    mark_lxapp_active, notify_host_seen, notify_lxapp_host_visibility,
    notify_lxapp_host_visibility_by_session, notify_page_host_visibility,
    notify_page_host_visibility_by_webtag, notify_page_instance, notify_page_instance_by_id,
    on_low_memory, open_control_lxapp_page, open_control_surface_lxapp_page, open_lxapp,
    open_lxapp_in_region, refresh_auto_appearances, reopen_in_place, restart_lxapp,
    show_lxapp_in_region, terminate_lxapp, uninstall_lxapp,
};
pub(crate) use runtime_registry::get_lxapps_manager;
#[cfg(feature = "testing")]
pub(crate) use runtime_registry::set_lxapps_manager;
pub use runtime_registry::{
    PageWebView, await_page_webview, await_page_webview_then, find_page_by_instance_id,
    find_page_by_webtag, get_platform, theme_for, try_get,
};
#[cfg(feature = "webview")]
pub(crate) use surface::view_surface_context_script_for;
pub use surface::{
    HostMainSurfaceRegistration, HostSurfaceMenuExecution, LxAppRuntimeSurfaceInfo,
    ManagedNativeSurface, PageSurface, PageSurfaceRequest, PageSurfaceTarget, ShellSurfaceIdentity,
    browser_main_surface_id, browser_main_tab_id, next_surface_context_revision,
    register_surface_active_main_observer, register_surface_close_observer,
    register_surface_context_observer, register_surface_context_snapshot,
    register_surface_visibility_observer, shell_surface_key, someone_looks_on,
};
#[cfg(all(test, feature = "js-appservice"))]
pub(crate) use surface::{SurfaceOpener, SurfaceRecord};
pub(crate) use surface::{SurfaceRecords, declare_start, view_surface_context_snapshot};
pub use surface_retention::release_retained_surfaces;
use version::Version;

/// Constants for lxapp storage layout
pub(crate) const LINGXIA_DIR: &str = "lingxia";
pub(crate) const LXAPPS_DIR: &str = "lxapps";
pub(crate) const PLUGINS_DIR: &str = "plugins";
pub(crate) const STORAGE_DIR: &str = "storage";
pub(crate) const USER_DATA_DIR: &str = "userdata";
pub(crate) const USER_CACHE_DIR: &str = "usercache";
pub(crate) const TEMP_DIR: &str = "temp";

const LXAPPS_DB_FILE: &str = "lxapp-index.redb";
/// The host HTTP store, under the OS cache dir.
pub(crate) const HTTP_STORE_DIR: &str = "http";
type PendingPageServiceRestart = (PageInstance, oneshot::Receiver<Result<(), String>>);
const DEFAULT_VERSION: &str = "0.0.1";

const LXAPP_STACK_MAX: usize = 5;
const PAGE_STACK_MAX: usize = 10;

/// Configured worker/stack count override. Must be set before runtime initialization.
static NUM_WORKERS: OnceLock<usize> = OnceLock::new();
/// How long a closed session keeps its Logic warm before it is destroyed.
const WARM_SESSION_TTL: Duration = Duration::from_secs(1800);
static LXAPP_SOURCE_OVERRIDES: OnceLock<Mutex<HashMap<String, LxAppBundleSource>>> =
    OnceLock::new();
#[cfg(feature = "dev")]
static DEV_BUNDLE_PREPARER: OnceLock<fn(&str)> = OnceLock::new();
type TransientGrantKey = (String, LxAppSessionId, String);
static TRANSIENT_FILE_GRANTS: OnceLock<DashMap<TransientGrantKey, (PathBuf, TransientPathKind)>> =
    OnceLock::new();
static TRANSIENT_FILE_REFERENCE_GRANTS: OnceLock<DashMap<(String, LxAppSessionId, String), ()>> =
    OnceLock::new();

#[derive(Debug, Clone, Copy)]
enum TransientPathKind {
    File,
    Directory,
}

fn normalize_transient_path(
    path: &Path,
    kind: TransientPathKind,
) -> Result<PathBuf, lingxia_error::Error> {
    let normalized = std::fs::canonicalize(path).map_err(|e| {
        lingxia_error::Error::not_found(format!("transient path {}: {}", path.display(), e))
    })?;
    let metadata = std::fs::metadata(&normalized)?;
    let valid = match kind {
        TransientPathKind::File => metadata.is_file(),
        TransientPathKind::Directory => metadata.is_dir(),
    };
    if !valid {
        return Err(lingxia_error::Error::invalid_arg(format!(
            "invalid transient path kind: {}",
            normalized.display()
        )));
    }
    Ok(normalized)
}

/// Whether `relative` is a well-formed path under a picked directory.
fn is_transient_child(relative: &str) -> bool {
    !Path::new(relative).is_absolute()
        && !relative
            .split('/')
            .any(|segment| matches!(segment, "" | "." | "..") || segment.contains([':', '\\']))
}

/// Whether `path` is a well-formed `lx://temp/` grant that no longer resolves: `grant` (a token's
/// kind in this session) knows no such token, or the folder named under a picked directory is
/// gone. A path malformed for its host is not.
fn is_ended_transient_grant(path: &str, grant: impl Fn(&str) -> Option<TransientPathKind>) -> bool {
    let Ok(uri) = HttpUri::from_str(path) else {
        return false;
    };
    if uri.scheme_str() != Some(uri::LX_SCHEME)
        || uri.host() != Some(uri::HOST_TEMP)
        || uri.query().is_some()
    {
        return false;
    }
    let raw = uri.path().trim_matches('/');
    let (token, relative) = match raw.split_once('/') {
        Some((token, relative)) => (token, Some(relative)),
        None => (raw, None),
    };
    if token.is_empty() || token.contains('\\') {
        return false;
    }
    match (grant(token), relative) {
        (None, relative) => relative.is_none_or(|r| is_transient_child(&uri::decode_lx_path(r))),
        (Some(TransientPathKind::Directory), Some(relative)) => {
            is_transient_child(&uri::decode_lx_path(relative))
        }
        _ => false,
    }
}

/// Resolve `<relative>` under a picked directory's canonical `root`. Only the
/// canonical target is returned, so a symlink or junction inside the directory
/// cannot lead outside it.
fn resolve_transient_directory_child(
    root: &Path,
    relative: &str,
) -> Result<PathBuf, lingxia_error::Error> {
    let not_found = || lingxia_error::Error::not_found(format!("temporary grant path: {relative}"));
    if !is_transient_child(relative) {
        return Err(not_found());
    }
    let canonical = std::fs::canonicalize(root.join(relative)).map_err(|_| not_found())?;
    if !canonical.starts_with(root) {
        return Err(not_found());
    }
    Ok(canonical)
}

fn normalize_transient_file_reference(reference: &str) -> Result<String, lingxia_error::Error> {
    let normalized = reference.trim();
    let scheme = normalized
        .split_once(':')
        .map(|(scheme, _)| scheme.to_ascii_lowercase());
    if normalized.is_empty()
        || normalized.chars().any(char::is_control)
        || !matches!(scheme.as_deref(), Some("content" | "datashare" | "file"))
    {
        return Err(lingxia_error::Error::invalid_arg(
            "invalid transient file reference",
        ));
    }
    Ok(normalized.to_string())
}

/// Set the number of JS workers (and lxapp navigation stack capacity).
///
/// Must be called **before** [`init()`]. Defaults to [`LXAPP_STACK_MAX`] (5) if not set.
/// A value of 0 is clamped to 1.
pub fn set_num_workers(n: usize) {
    let n = n.max(1);
    if NUM_WORKERS.set(n).is_err() {
        warn!("set_num_workers: value already set, ignoring");
    }
}

/// Read the configured worker count, falling back to `LXAPP_STACK_MAX`.
fn get_num_workers() -> usize {
    NUM_WORKERS.get().copied().unwrap_or(LXAPP_STACK_MAX)
}

/// Register an lxapp whose pages/logic are bundled at `<appid>/...` inside the
/// platform asset root (Android `assets/`, iOS bundle, etc.). The on-disk asset
/// prefix is always the appid — no separate `asset_root` argument.
pub fn register_builtin_asset_bundle(appid: impl Into<String>) {
    let appid = appid.into();
    // Opening Terminal Settings re-registers the host snapshot. A dev bundle
    // already published for this id must stay, or the running draft is rejected
    // as a downloaded package.
    if is_dev_bundle_appid(&appid) {
        return;
    }
    register_lxapp_bundle_source(appid, LxAppBundleSource::BuiltinAssets);
}

/// True when the host actually shipped `{appid}/lxapp.json` as a bundled asset.
pub fn bundled_lxapp_asset_available(appid: &str) -> bool {
    let Some(runtime) = runtime_registry::get_platform() else {
        return false;
    };
    runtime
        .read_asset(&format!("{}/lxapp.json", appid.trim_end_matches('/')))
        .is_ok()
}

/// Drop a stale BuiltinAssets override so a catalog install is read from disk.
pub(crate) fn forget_builtin_bundle_source(appid: &str) {
    let Some(registry) = LXAPP_SOURCE_OVERRIDES.get() else {
        return;
    };
    let mut guard = registry.lock().unwrap_or_else(|e| e.into_inner());
    if matches!(guard.get(appid), Some(LxAppBundleSource::BuiltinAssets)) {
        guard.remove(appid);
    }
}

/// Register a content-less builtin lxapp host. The LxApp is created with default
/// empty config (no pages/plugins/logic). A later [`register_builtin_asset_bundle`]
/// call for the same appid upgrades to a disk-backed bundle — used by browser-shell
/// to swap in the real browser shell webui on macOS.
pub fn register_synthetic_lxapp(appid: impl Into<String>) {
    register_lxapp_bundle_source(appid, LxAppBundleSource::Synthetic);
}

#[cfg(any(test, feature = "testing"))]
static DECLARES_EVERY_EXTENSION: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// For a test session, which has no manifest to declare the extensions it calls. Never
/// derived from a bundle source: production registers synthetic lxapps too.
#[cfg(any(test, feature = "testing"))]
pub(crate) fn declare_every_extension_for_test(appid: &str) {
    DECLARES_EVERY_EXTENSION
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .get_or_insert_default()
        .insert(appid.to_string());
}

#[cfg(any(test, feature = "testing"))]
fn declares_every_extension_for_test(appid: &str) -> bool {
    DECLARES_EVERY_EXTENSION
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .as_ref()
        .is_some_and(|apps| apps.contains(appid))
}

/// SDK-internal, content-less owner for a desktop host surface graph when the
/// product does not configure a home lxapp.
pub const HOST_SURFACE_OWNER_APP_ID: &str = "app.lingxia.host-surface-owner";

/// The lxapp that owns a registered plugin. Reserved in every launch, whether or not one is
/// registered: what an earlier launch left under this id is not a project's to read.
const PLUGIN_OWNER_APP_ID: &str = "app.lingxia.plugin-owner";

fn registered_plugin_owner_id() -> Option<&'static str> {
    #[cfg(all(feature = "dev", feature = "js-appservice"))]
    if let Some(Some(owner)) = plugin_page::OWNER.get() {
        return Some(&owner.appid);
    }
    None
}

/// The keys that check the plugin of `appid`, when it is the registered owner.
pub(crate) fn plugin_owner_keys(appid: &str) -> Option<&'static [String]> {
    #[cfg(all(feature = "dev", feature = "js-appservice"))]
    if let Some(Some(owner)) = plugin_page::OWNER.get()
        && owner.appid == appid
    {
        return Some(&owner.trusted_public_keys);
    }
    let _ = appid;
    None
}

pub(crate) fn is_registered_owner(appid: &str) -> bool {
    registered_plugin_owner_id() == Some(appid)
}

fn hidden_lxapp(appid: &str) -> bool {
    appid == HOST_SURFACE_OWNER_APP_ID || is_registered_owner(appid)
}

pub(crate) fn refuse_registered_owner(appid: &str) -> Result<(), lingxia_error::Error> {
    if appid == PLUGIN_OWNER_APP_ID {
        return Err(lingxia_error::Error::not_supported(format!(
            "lxapp '{appid}' is reserved for native plugin pages"
        )));
    }
    Ok(())
}

/// The browser's system pages, a control surface of the host.
pub const BROWSER_SYSTEM_APP_ID: &str = "app.lingxia.browser";

/// The Terminal Settings, a control surface of the host.
const TERMINAL_SETTINGS_APP_ID: &str = "app.lingxia.terminal-settings";

/// Refuses an app id that only the host itself opens. `navigateToApp` asks this first, from
/// Logic and from a page alike, before the id is looked up or installed.
pub fn ensure_ordinary_app_target(appid: &str) -> Result<(), lingxia_error::Error> {
    refuse_registered_owner(appid)?;
    let session = match appid {
        TERMINAL_SETTINGS_APP_ID => "Terminal Settings",
        BROWSER_SYSTEM_APP_ID => "Browser System",
        HOST_SURFACE_OWNER_APP_ID => {
            return Err(lingxia_error::Error::not_supported(
                "the host's surface owner is reserved and cannot be opened",
            ));
        }
        _ => return Ok(()),
    };
    Err(lingxia_error::Error::not_supported(format!(
        "the host {session} control session is reserved; use lx.control.workspace.open({{ app }}, {{ placement }})"
    )))
}

pub fn register_dev_bundle_source(appid: impl Into<String>, root: impl Into<PathBuf>) {
    let appid = appid.into();
    if let Err(error) = refuse_registered_owner(&appid) {
        warn!("{}", error);
        return;
    }
    let root = root.into();
    register_embedded_dev_plugins(&appid, &root);
    register_lxapp_bundle_source(appid, LxAppBundleSource::DevPath { root });
}

fn register_embedded_dev_plugins(appid: &str, root: &Path) -> Vec<String> {
    let mut registered = Vec::new();
    let plugins_root = root.join(".dev-plugins");
    let Ok(entries) = std::fs::read_dir(&plugins_root) else {
        return registered;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.join("lxplugin.json").is_file() {
            continue;
        }
        if let Ok(manifest) = crate::plugin::LxPluginManifest::from_dir(&dir) {
            let plugin_id = manifest.lx_plugin_id.clone();
            crate::plugin::register_dev_plugin_source(appid, plugin_id.clone(), dir);
            registered.push(plugin_id);
        }
    }
    registered
}

/// Called once from the dev host, before the first lxapp is created. `prepare`
/// may register a dev bundle source for `appid` so the instance is born reading
/// the synced directory instead of the host asset snapshot.
#[cfg(feature = "dev")]
pub fn set_dev_bundle_preparer(prepare: fn(&str)) {
    let _ = DEV_BUNDLE_PREPARER.set(prepare);
}

/// Pull the dev-served bundle of an app id with no live instance, so the
/// install check and the instance born next both read it. A live instance is
/// retargeted on restart instead.
#[cfg(feature = "dev")]
pub(crate) fn prepare_dev_bundle_source(appid: &str) {
    if is_registered_owner(appid) || try_get(appid).is_some() {
        return;
    }
    if let Some(prepare) = DEV_BUNDLE_PREPARER.get() {
        prepare(appid);
    }
}

#[cfg(not(feature = "dev"))]
#[inline(always)]
pub(crate) fn prepare_dev_bundle_source(_appid: &str) {}

fn register_lxapp_bundle_source(appid: impl Into<String>, source: LxAppBundleSource) {
    let appid = appid.into();
    let registry = LXAPP_SOURCE_OVERRIDES.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = registry.lock().unwrap_or_else(|e| e.into_inner());
    if let Err(error) = refuse_registered_owner(&appid) {
        warn!("{}", error);
        return;
    }
    guard.insert(appid, source);
}

/// Whether `appid` runs from a development bundle directory — a project's
/// build output that a rebuild can briefly empty.
pub fn is_dev_bundle_appid(appid: &str) -> bool {
    matches!(
        lxapp_bundle_source_for(appid),
        Some(LxAppBundleSource::DevPath { .. })
    )
}

/// The channel an open of `appid` runs on. A dev bundle with no live session is
/// a local draft. An omitted channel, and the same channel again, keep the
/// live session so a later dev-bundle registration is not a channel switch.
pub fn resolve_open_channel(appid: &str, requested: Option<Channel>) -> Channel {
    channel_for_open(
        appid,
        requested,
        try_get(appid).map(|app| app.release_type()),
    )
}

/// `live` is the channel of the session already in the manager, if any.
fn channel_for_open(appid: &str, requested: Option<Channel>, live: Option<Channel>) -> Channel {
    if requested.is_none()
        && let Some(channel) = live
    {
        return channel;
    }
    if is_dev_bundle_appid(appid) {
        if let (Some(requested), Some(live)) = (requested, live)
            && requested == live
        {
            return live;
        }
        return Channel::Draft;
    }
    requested.or(live).unwrap_or_else(crate::default_channel)
}

impl LxApps {
    #[cfg(test)]
    pub(crate) fn resolve_open_channel(&self, appid: &str, requested: Option<Channel>) -> Channel {
        channel_for_open(
            appid,
            requested,
            self.lxapps.get(appid).map(|app| app.release_type()),
        )
    }
}

/// Whether `appid`'s bundle is managed by the update system. Answers for an
/// appid with no live instance too — first install runs before one exists.
pub(crate) fn is_ota_managed_appid(appid: &str) -> bool {
    !is_registered_owner(appid) && !is_dev_bundle_appid(appid)
}

fn lxapp_bundle_source_for(appid: &str) -> Option<LxAppBundleSource> {
    #[cfg(all(feature = "dev", feature = "js-appservice"))]
    if let Some(Some(owner)) = plugin_page::OWNER.get()
        && appid == owner.appid
    {
        return Some(LxAppBundleSource::PluginOwner(owner.plugin.clone()));
    }
    LXAPP_SOURCE_OVERRIDES
        .get()
        .and_then(|registry| registry.lock().ok())
        .and_then(|guard| guard.get(appid).cloned())
}

/// Whether `appid` is a host-shipped bundle (its assets or its dev-served
/// package), i.e. may run as a `ControlSurface`.
pub fn is_host_bundled_lxapp(appid: &str) -> bool {
    control_surface_bundle_source_allowed(lxapp_bundle_source_for(appid).as_ref())
}

/// A control surface must come from the host itself: its bundled assets, or
/// the dev-served bundle of that same package. Installed, downloaded, and
/// synthetic sources never qualify.
fn control_surface_bundle_source_allowed(source: Option<&LxAppBundleSource>) -> bool {
    matches!(
        source,
        Some(LxAppBundleSource::BuiltinAssets | LxAppBundleSource::DevPath { .. })
    )
}

/// Manages a collection of lxapp applications
pub struct LxApps {
    /// Collection of lxapps, keyed by app ID
    /// Uses DashMap for thread-safe concurrent access
    lxapps: DashMap<String, Arc<LxApp>>,
    // Includes removed instances until their Logic has acknowledged shutdown.
    instances: Mutex<HashMap<LxAppSessionId, Arc<LxApp>>>,
    admission: Arc<shutdown::Admission>,

    /// LxApp navigation stack for tracking app navigation history
    /// Uses VecDeque for efficient push/pop operations
    lxapp_stack: Mutex<VecDeque<String>>,

    /// The host platform: file system access, UI callbacks, etc.
    pub(crate) platform: Arc<Platform>,

    /// Reference to the executor
    /// Handles async task execution for lxapp apps
    pub(crate) executor: Arc<LxAppWorkers>,

    /// Pending delayed-destroy timers keyed by appid
    pending_destroy: Mutex<HashMap<String, PendingDestroy>>,
    next_destroy_generation: AtomicU64,

    /// Serializes replacement of one app's session so its native-assigned class
    /// cannot be lost between removal and reinsertion.
    session_transition_locks: DashMap<String, Arc<Mutex<()>>>,
    channel_switches: DashMap<String, WorkerTermination>,
}

struct PendingDestroy {
    generation: u64,
    delay: Duration,
    deadline: Instant,
    cancel: oneshot::Sender<()>,
}

fn replace_pending_destroy(
    pending: &mut HashMap<String, PendingDestroy>,
    appid: String,
    replacement: PendingDestroy,
) {
    if let Some(previous) = pending.insert(appid, replacement) {
        let _ = previous.cancel.send(());
    }
}

fn claim_pending_destroy(
    pending: &mut HashMap<String, PendingDestroy>,
    appid: &str,
    generation: u64,
) -> bool {
    if pending
        .get(appid)
        .is_some_and(|entry| entry.generation == generation)
    {
        pending.remove(appid);
        true
    } else {
        false
    }
}

struct Presenting<'a> {
    app: &'a LxApp,
    lock: Option<std::sync::MutexGuard<'a, ()>>,
}

impl Drop for Presenting<'_> {
    fn drop(&mut self) {
        self.lock.take();
        self.app.opening_moved.send_replace(());
    }
}

/// Whether opening an already-open lxapp must present it again. The stack top
/// alone is not enough on desktop: the visible main can be another lxapp or a
/// browser tab while `appid` stays on top, and skipping the present there
/// makes `navigateToApp` resolve with nothing on screen.
fn reentry_presents(appid: &str, stack_top: &str, active_main: Option<Option<&str>>) -> bool {
    stack_top != appid || active_main.is_some_and(|main| main != Some(appid))
}

fn first_evictable_appid(
    stack: &[String],
    mut is_evictable: impl FnMut(&str) -> bool,
) -> Option<String> {
    stack.iter().find(|appid| is_evictable(appid)).cloned()
}

impl LxApps {
    #[cfg(feature = "testing")]
    pub(crate) fn for_test(
        runtime: Platform,
        executor: Arc<LxAppWorkers>,
        capacity: usize,
    ) -> Self {
        Self::new(runtime, executor, capacity)
    }

    fn new(runtime: Platform, executor: Arc<LxAppWorkers>, capacity: usize) -> Self {
        info!("LxApps manager initialized with {} workers", capacity);
        let runtime = Arc::new(runtime);

        Self {
            lxapps: DashMap::new(),
            instances: Mutex::new(HashMap::new()),
            admission: Arc::new(shutdown::Admission::default()),
            platform: runtime,
            executor,
            lxapp_stack: Mutex::new(VecDeque::with_capacity(capacity)),
            pending_destroy: Mutex::new(HashMap::new()),
            next_destroy_generation: AtomicU64::new(1),
            session_transition_locks: DashMap::new(),
            channel_switches: DashMap::new(),
        }
    }

    fn session_transition_lock(&self, appid: &str) -> Arc<Mutex<()>> {
        self.session_transition_locks
            .entry(appid.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    fn cleanup_session_transition_lock(&self, appid: &str) {
        // The map owns one strong reference. A transition in progress (or
        // waiting for this lock) owns another, so remove only idle entries.
        // `remove_if` evaluates and removes while holding the map shard write
        // lock, preventing a concurrent lookup from acquiring a stale lock
        // between the count check and removal.
        self.session_transition_locks
            .remove_if(appid, |_, lock| Arc::strong_count(lock) == 1);
    }

    fn with_session_transition<T>(&self, appid: &str, operation: impl FnOnce() -> T) -> T {
        let transition_lock = self.session_transition_lock(appid);
        let result = {
            let _transition_guard = transition_lock.lock().unwrap();
            operation()
        };
        drop(transition_lock);
        self.cleanup_session_transition_lock(appid);
        result
    }

    /// Ensure an LxApp instance exists for the given appid.
    pub(crate) fn ensure_lxapp(
        &self,
        appid: String,
        release_type: Channel,
    ) -> Result<Arc<LxApp>, lingxia_error::Error> {
        self.ensure_version(appid, release_type, None)
    }

    fn for_open(
        &self,
        appid: &str,
        options: &LxAppStartupOptions,
    ) -> Result<Arc<LxApp>, lingxia_error::Error> {
        let Some(expected) = &options.selected else {
            return self.ensure_lxapp(appid.to_owned(), options.release_type);
        };
        refuse_registered_owner(appid)?;
        self.lxapps
            .get(appid)
            .filter(|entry| {
                std::ptr::eq(Arc::as_ptr(entry.value()), expected.as_ptr())
                    && !entry.session.is_retired()
                    && entry.release_type() == options.release_type
            })
            .map(|entry| entry.value().clone())
            .ok_or_else(|| lingxia_error::Error::invalid_state("selected session was replaced"))
    }

    fn ensure_version(
        &self,
        appid: String,
        release_type: Channel,
        target: Option<&str>,
    ) -> Result<Arc<LxApp>, lingxia_error::Error> {
        refuse_registered_owner(&appid)?;
        let _admission = self.admission.enter(&appid)?;
        let transition_appid = appid.clone();
        self.with_session_transition(&transition_appid, move || {
            let session_class = self.session_class_for(&appid);
            let app = self.open_version(appid, release_type, session_class, target)?;
            if let Some(target) = target {
                app.require_version(release_type, target)?;
            }
            Ok(app)
        })
    }

    async fn prepare_channel_switch(
        &self,
        appid: &str,
        channel: Channel,
    ) -> Result<(), lingxia_error::Error> {
        refuse_registered_owner(appid)?;
        let channel = resolve_open_channel(appid, Some(channel));
        // A concurrent switch may land on yet another channel; re-check until
        // the live session matches or nothing is pending.
        for _ in 0..4 {
            let admission = self.admission.enter(appid)?;
            let completion = self.with_session_transition(appid, || {
                self.channel_switches
                    .remove_if(appid, |_, pending| pending.is_complete());
                if let Some(pending) = self.channel_switches.get(appid) {
                    return Ok(Some(pending.value().clone()));
                }
                // A session retired by restart is already on its way out.
                let previous = self
                    .lxapps
                    .get(appid)
                    .filter(|app| !app.session.is_retired())
                    .map(|app| app.value().clone());
                let Some(app) = previous else { return Ok(None) };
                if app.release_type() == channel {
                    return Ok(None);
                }
                if app.app_session_class() == AppSessionClass::ControlSurface {
                    return Err(lingxia_error::Error::invalid_arg(
                        "host control surfaces cannot select a downloaded draft",
                    ));
                }
                let completion = self.retire_locked_with_completion(&app)?;
                self.channel_switches
                    .insert(appid.to_string(), completion.clone());
                Ok(Some(completion))
            })?;
            // Worker ACK is asynchronous. Neither ingress admission nor the per-app
            // transition lock may be held while waiting for the old Logic to exit.
            drop(admission);
            let Some(completion) = completion else {
                return Ok(());
            };
            let result = completion.clone().wait().await;
            self.with_session_transition(appid, || {
                self.channel_switches
                    .remove_if(appid, |_, pending| pending.same_completion(&completion));
            });
            if let Err(error) = result {
                // A failed ACK quarantines that worker; another available
                // worker may still start the requested channel, as on restart.
                warn!("Switching channel without the previous worker: {}", error).with_appid(appid);
            }
        }
        Err(lingxia_error::Error::new(
            lingxia_error::code::QUOTA,
            "channel switch keeps being pre-empted by other switches",
        ))
    }

    /// The class a session for `appid` must be created with.
    ///
    /// ControlApp follows the native-sealed home identity rather than whatever
    /// session happens to be live: a home destroyed by eviction, uninstall, or
    /// the delayed-destroy timer must not come back as an ordinary guest.
    /// ControlSurface is not an identity — a host-bundled lxapp is only a
    /// surface while the ControlApp keeps one open — so it is inherited.
    fn session_class_for(&self, appid: &str) -> AppSessionClass {
        let live = self.lxapps.get(appid).map(|app| app.app_session_class());
        Self::session_class_for_identity(appid, lingxia_host_config::home_app_id(), live)
    }

    fn session_class_for_identity(
        appid: &str,
        home_app_id: Option<&str>,
        live: Option<AppSessionClass>,
    ) -> AppSessionClass {
        if home_app_id == Some(appid) {
            return AppSessionClass::ControlApp;
        }
        live.unwrap_or(AppSessionClass::StandardApp)
    }

    /// Only the native-sealed home app id ever becomes the ControlApp.
    pub(crate) fn ensure_lxapp_for_native_control(
        &self,
        appid: String,
        release_type: Channel,
    ) -> Result<Arc<LxApp>, lingxia_error::Error> {
        refuse_registered_owner(&appid)?;
        let _admission = self.admission.enter(&appid)?;
        let transition_appid = appid.clone();
        self.with_session_transition(&transition_appid, move || {
            if lingxia_host_config::home_app_id() != Some(appid.as_str()) {
                return Err(lingxia_error::Error::invalid_arg(format!(
                    "control app identity mismatch: {appid} is not the native-sealed home app"
                )));
            }
            // Native entry points carry no channel choice of their own: a live
            // ControlApp keeps whatever channel an explicit open selected.
            if let Some(app) = self.lxapps.get(&appid) {
                if app.is_control_app() {
                    return Ok(app.clone());
                }
                if !app.is_control_app() {
                    drop(app);
                    self.destroy_lxapp_with_options(&appid, true);
                }
            }
            self.ensure_lxapp_with_session_class(appid, release_type, AppSessionClass::ControlApp)
        })
    }

    /// Host-bundled control surface (Terminal Settings, the browser). Only a bundle the host
    /// ships itself qualifies, and never the home app id: that session is the
    /// ControlApp and must not be downgraded to a surface.
    pub(crate) fn ensure_lxapp_for_control_surface(
        &self,
        appid: String,
        release_type: Channel,
    ) -> Result<Arc<LxApp>, lingxia_error::Error> {
        refuse_registered_owner(&appid)?;
        let _admission = self.admission.enter(&appid)?;
        let transition_appid = appid.clone();
        self.with_session_transition(&transition_appid, move || {
            if lingxia_host_config::home_app_id() == Some(appid.as_str()) {
                return Err(lingxia_error::Error::invalid_arg(format!(
                    "control surface identity mismatch: {appid} is the home app"
                )));
            }
            if !control_surface_bundle_source_allowed(lxapp_bundle_source_for(&appid).as_ref()) {
                return Err(lingxia_error::Error::invalid_arg(format!(
                    "control surface must be a host-bundled lxapp: {appid}"
                )));
            }
            let release_type = resolve_open_channel(&appid, Some(release_type));
            // A session retired by restart stays published while its worker is handed back.
            if self
                .lxapps
                .remove_if(&appid, |_, app| app.session.is_retired())
                .is_some()
            {
                self.remove_from_stack(&appid);
            }
            if let Some(app) = self.lxapps.get(&appid) {
                if app.app_session_class() == AppSessionClass::ControlSurface
                    && app.release_type() == release_type
                {
                    return Ok(app.clone());
                }
                if app.app_session_class() != AppSessionClass::ControlSurface {
                    drop(app);
                    self.destroy_lxapp_with_options(&appid, true);
                }
            }
            self.ensure_lxapp_with_session_class(
                appid,
                release_type,
                AppSessionClass::ControlSurface,
            )
        })
    }

    fn with_builtin_lxapp<T>(
        &self,
        appid: &str,
        ready: impl FnOnce(Arc<LxApp>) -> T,
    ) -> Result<T, lingxia_error::Error> {
        let _admission = self.admission.enter(appid)?;
        self.with_session_transition(appid, || {
            if let Some(app) = self.lxapps.get(appid) {
                return Ok(ready(app.clone()));
            }
            if !is_registered_owner(appid)
                && !matches!(
                    lxapp_bundle_source_for(appid),
                    Some(LxAppBundleSource::BuiltinAssets | LxAppBundleSource::Synthetic)
                )
            {
                return Err(lingxia_error::Error::not_found(format!(
                    "builtin lxapp source not registered: {appid}"
                )));
            }

            let app = Arc::new(LxApp::new(
                appid.to_string(),
                self.platform.clone(),
                self.executor.clone(),
                Channel::Release,
            )?);
            self.track_instance(&app);
            app.bind_and_seal_resource_grants();
            self.lxapps.insert(appid.to_string(), app.clone());
            Ok(ready(app))
        })
    }

    fn initialize_home_lxapp(&self, appid: String) -> Result<Arc<LxApp>, lingxia_error::Error> {
        refuse_registered_owner(&appid)?;
        let _admission = self.admission.enter(&appid)?;
        let transition_appid = appid.clone();
        self.with_session_transition(&transition_appid, move || {
            if let Some(app) = self.lxapps.get(&appid) {
                if app.is_control_app() {
                    return Ok(app.clone());
                }
                drop(app);
                self.destroy_lxapp_with_options(&appid, true);
            }

            prepare_dev_bundle_source(&appid);
            let app = Arc::new(LxApp::new_as_home(
                appid.clone(),
                self.platform.clone(),
                self.executor.clone(),
                crate::default_channel(),
            )?);
            self.track_instance(&app);
            app.bind_and_seal_resource_grants();
            self.lxapps.insert(appid, app.clone());
            Ok(app)
        })
    }

    pub(crate) fn ensure_lxapp_with_session_class(
        &self,
        appid: String,
        release_type: Channel,
        session_class: AppSessionClass,
    ) -> Result<Arc<LxApp>, lingxia_error::Error> {
        self.open_version(appid, release_type, session_class, None)
    }

    fn open_version(
        &self,
        appid: String,
        release_type: Channel,
        session_class: AppSessionClass,
        target: Option<&str>,
    ) -> Result<Arc<LxApp>, lingxia_error::Error> {
        refuse_registered_owner(&appid)?;
        prepare_dev_bundle_source(&appid);
        let release_type = resolve_open_channel(&appid, Some(release_type));
        if session_class == AppSessionClass::ControlSurface
            && release_type == Channel::Draft
            && !is_dev_bundle_appid(&appid)
        {
            return Err(lingxia_error::Error::invalid_arg(
                "host control surfaces cannot select a downloaded draft",
            ));
        }
        if let Some(pending) = self.channel_switches.get(&appid)
            && !pending.is_complete()
        {
            return Err(lingxia_error::Error::new(
                lingxia_error::code::QUOTA,
                "channel switch is waiting for the previous Logic worker",
            ));
        }
        self.channel_switches
            .remove_if(&appid, |_, pending| pending.is_complete());
        // A session retired by restart stays published while its worker is handed
        // back; an open in that window gets a fresh session, never the dead one.
        if self
            .lxapps
            .remove_if(&appid, |_, app| app.session.is_retired())
            .is_some()
        {
            self.remove_from_stack(&appid);
        }

        // A channel selects a different bundle and storage scope. Retire the
        // previous session even when closed; same-channel updates still defer.
        let previous = self.lxapps.get(&appid).map(|app| app.value().clone());
        if let Some(app) = previous
            && app.release_type() != release_type
        {
            if app.logic_enabled() {
                return Err(lingxia_error::Error::new(
                    lingxia_error::code::QUOTA,
                    "a live Logic channel switch requires ensure_lxapp_ready",
                ));
            }
            self.retire_locked(&app)?;
        }

        let fingermark = lxapp_fingermark(&appid, release_type);
        let has_pending_lxapp_update = metadata::downloaded_get(&appid, release_type)?
            .is_some_and(|r| target.is_none_or(|v| r.version.to_version_string() == v));
        let has_pending_plugin_update =
            metadata::has_pending_plugin_updates(&fingermark).unwrap_or(false);
        let has_pending_update = has_pending_lxapp_update || has_pending_plugin_update;

        if has_pending_update {
            // A live session that chose Later still has the zip on disk. Applying
            // it here would hide+tear down the current WebView — "right now", not
            // "next cold start". Restart, a real close, and process bootstrap
            // still apply through this path once the instance is gone.
            if let Some(app_arc) = self.lxapps.get(&appid)
                && app_arc.status() != LxAppSessionStatus::Closed
            {
                return Ok(app_arc.clone());
            }
            self.destroy_lxapp(&appid);
            if has_pending_lxapp_update
                && let Err(e) = UpdateManager::apply_selected_update(
                    self.platform.clone(),
                    &appid,
                    release_type,
                    target,
                )
            {
                error!(
                    "Failed to apply downloaded update; trying the existing bundle: {}",
                    e
                )
                .with_appid(appid.clone());
                if target.is_some() {
                    return Err(e);
                }
                // A first install has nothing to fall back to: its apply error, such as a
                // refusal, is the answer rather than a missing bundle.
                if metadata::get(&appid, release_type).ok().flatten().is_none()
                    && lxapp_bundle_source_for(&appid).is_none()
                {
                    return Err(e);
                }
                // Installation commits metadata last, so the previous bundle is still
                // available. Rebuild through the normal constructor: restart has already
                // retired the old session.
            }
        } else if let Some(app_arc) = self.lxapps.get(&appid) {
            return Ok(app_arc.clone());
        }

        // Create new LxApp
        let new_lxapp = Arc::new(match session_class {
            AppSessionClass::StandardApp => LxApp::new(
                appid.clone(),
                self.platform.clone(),
                self.executor.clone(),
                release_type,
            )?,
            AppSessionClass::ControlApp => LxApp::new_as_home(
                appid.clone(),
                self.platform.clone(),
                self.executor.clone(),
                release_type,
            )?,
            AppSessionClass::ControlSurface => {
                if !control_surface_bundle_source_allowed(lxapp_bundle_source_for(&appid).as_ref())
                {
                    return Err(lingxia_error::Error::invalid_arg(
                        "control surface replacement must remain host-bundled",
                    ));
                }
                LxApp::new_control_surface(
                    appid.clone(),
                    self.platform.clone(),
                    self.executor.clone(),
                    release_type,
                )?
            }
        });
        self.track_instance(&new_lxapp);
        new_lxapp.bind_and_seal_resource_grants();

        // Publish with the map entry API. Two concurrent cold opens must both
        // receive the same LxApp instance; otherwise each instance could claim
        // a different shell region and defeat the one-app/one-region invariant.
        match self.lxapps.entry(appid) {
            dashmap::mapref::entry::Entry::Occupied(entry) => Ok(entry.get().clone()),
            dashmap::mapref::entry::Entry::Vacant(entry) => {
                entry.insert(new_lxapp.clone());
                Ok(new_lxapp)
            }
        }
    }

    pub(crate) fn live_logic_instances(&self) -> Vec<Arc<LxApp>> {
        self.instances
            .lock()
            .unwrap()
            .values()
            .filter(|app| *app.logic_contexts.borrow() != 0)
            .cloned()
            .collect()
    }

    fn track_instance(&self, app: &Arc<LxApp>) {
        let _ = app.admission.set(self.admission.clone());
        let mut instances = self.instances.lock().unwrap();
        instances.retain(|_, old| {
            self.lxapps
                .get(&old.appid)
                .is_some_and(|live| Arc::ptr_eq(live.value(), old))
                || !old.session.is_cancelled()
                || *old.logic_contexts.borrow() != 0
        });
        instances.insert(app.session_id(), app.clone());
    }

    /// Full shutdown must also retire capsule-closed and previously removed instances.
    pub(crate) fn retire_lxapp(&self, appid: &str) -> Result<Arc<LxApp>, lingxia_error::Error> {
        refuse_registered_owner(appid)?;
        // Resolve under the transition lock so a concurrent recreate cannot swap
        // in a replacement that outlives this termination.
        self.with_session_transition(appid, || {
            let app = self
                .lxapps
                .get(appid)
                .map(|entry| entry.value().clone())
                .ok_or_else(|| lingxia_error::Error::not_found(appid.to_string()))?;
            self.retire_locked(&app)?;
            Ok(app)
        })
    }

    fn retire_instance(&self, app: &Arc<LxApp>) -> Result<(), lingxia_error::Error> {
        self.with_session_transition(&app.appid, || self.retire_locked(app))
    }

    fn retire_locked(&self, app: &Arc<LxApp>) -> Result<(), lingxia_error::Error> {
        self.retire_locked_with_completion(app).map(|_| ())
    }

    fn retire_locked_with_completion(
        &self,
        app: &Arc<LxApp>,
    ) -> Result<WorkerTermination, lingxia_error::Error> {
        self.retire_locked_with_completion_if(app, is_registered_owner(&app.appid), || true)
            .map(|completion| completion.expect("retired unconditionally"))
    }

    /// Retires `app` if `still` holds once its presentation lock is held, else leaves it and
    /// returns `None`. `never_shown`: nothing of it is on screen, so no hide or close handshake.
    fn retire_locked_with_completion_if(
        &self,
        app: &Arc<LxApp>,
        never_shown: bool,
        still: impl FnOnce() -> bool,
    ) -> Result<Option<WorkerTermination>, lingxia_error::Error> {
        let _open = app.lock_presentation();
        if !still() {
            return Ok(None);
        }
        // Retain before removing from the live map, including on timeout/cancellation.
        self.instances
            .lock()
            .unwrap()
            .insert(app.session_id(), app.clone());
        app.session.retired.store(true, Ordering::SeqCst);
        let is_current = self
            .lxapps
            .get(&app.appid)
            .is_some_and(|current| Arc::ptr_eq(current.value(), app));
        if is_current {
            self.vacate_stack(&app.appid);
            self.cancel_delayed_destroy(&app.appid);
        }
        let completion = app.shutdown_with_completion(never_shown)?;
        if !never_shown {
            app.complete_programmatic_close(app.session_id());
        }
        if is_current {
            self.lxapps.remove(&app.appid);
        }
        Ok(Some(completion))
    }

    /// Completely destroy an LxApp (shutdown + removal from manager and stack).
    fn destroy_lxapp_with_options(&self, appid: &str, skip_hide: bool) {
        // Before the hide, on which the host shows what is current.
        self.vacate_stack(appid);
        if let Some(app_arc) = self.lxapps.get(appid) {
            let _ = app_arc.shutdown_with_options(skip_hide);
        }
        self.lxapps.remove(appid);
    }

    /// Completely destroy an LxApp with normal hide behavior.
    fn destroy_lxapp(&self, appid: &str) {
        self.destroy_lxapp_with_options(appid, false);
    }

    /// Recreate the LxApp instance for a given appid with a brand new instance.
    /// Used by restart to force a fresh session and runtime state.
    async fn recreate_lxapp(
        &self,
        appid: String,
        release_type: Channel,
        from_session: u64,
    ) -> Result<Arc<LxApp>, lingxia_error::Error> {
        let admission = self.admission.enter(&appid)?;
        let (session_class, termination) = self.with_session_transition(&appid, || {
            let old_app = self
                .lxapps
                .get(&appid)
                .map(|entry| entry.value().clone())
                .filter(|app| app.session_id() == from_session)
                .ok_or_else(|| {
                    lingxia_error::Error::internal("Restart session is no longer current")
                })?;
            let session_class = self.session_class_for(&appid);
            let _open = old_app.lock_presentation();
            // A retained Arc must not revive the dying session while we await its worker.
            old_app.session.retired.store(true, Ordering::SeqCst);
            self.cancel_delayed_destroy(&appid);
            // The restart state machine already ran the close handshake; skip a second hide.
            let termination = old_app.shutdown_with_completion(true);
            Ok::<_, lingxia_error::Error>((session_class, termination))
        })?;

        // UI close and a zero Logic context count can both precede worker release.
        // Wait without the transition lock or the admission permit, so opens and
        // a shutdown drain are not stalled behind a slow Logic.
        drop(admission);
        let terminated = match termination {
            Ok(completion) => completion.wait().await,
            Err(error) => Err(error),
        };
        if let Err(error) = terminated {
            // A hung Logic is the usual reason to restart. Its worker stays
            // quarantined; the replacement takes another one if the pool has it.
            warn!("Restarting without the previous worker: {}", error).with_appid(appid.clone());
        }

        let _admission = self.admission.enter(&appid)?;
        self.with_session_transition(&appid, || {
            // Drops the retired session, or adopts whatever an open built meanwhile.
            self.ensure_lxapp_with_session_class(appid.clone(), release_type, session_class)
        })
    }

    /// Finds and evicts the least recently used LxApp to free up memory.
    /// Selects the first non-home live app from the least-recently-used end.
    fn evict_lru_lxapp(&self) {
        let candidates = {
            let Ok(stack) = self.lxapp_stack.lock() else {
                return;
            };
            stack.iter().cloned().collect::<Vec<_>>()
        };
        let Some(appid_to_destroy) = first_evictable_appid(&candidates, |appid| {
            self.lxapps.get(appid).is_some_and(|app| !app.is_home_lxapp)
        }) else {
            warn!("No non-home lxapp is available for eviction");
            return;
        };

        info!("Evicting least recently used lxapp").with_appid(appid_to_destroy.clone());

        // Explicitly shutdown the app before removing it from the map so that
        // UI/JSContext/PageInstance/WebView/AppService are cleaned up deterministically.
        self.destroy_lxapp(&appid_to_destroy);
    }

    /// Schedule a delayed destroy for an app; cancel on reopen.
    pub(crate) fn schedule_delayed_destroy(self: &Arc<Self>, appid: String) {
        self.schedule_delayed_destroy_after(appid, WARM_SESSION_TTL);
    }

    /// Schedule the destroy `delay` from now, replacing a pending one. A session leased by
    /// then is kept; its last lease schedules again.
    pub(crate) fn schedule_delayed_destroy_after(self: &Arc<Self>, appid: String, delay: Duration) {
        let deadline = Instant::now() + delay;
        let generation = self.next_destroy_generation.fetch_add(1, Ordering::Relaxed);
        let (cancel, rx) = oneshot::channel();
        {
            let mut pending = self
                .pending_destroy
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            replace_pending_destroy(
                &mut pending,
                appid.clone(),
                PendingDestroy {
                    generation,
                    delay,
                    deadline,
                    cancel,
                },
            );
        }

        let mgr_weak = Arc::downgrade(self);
        std::mem::drop(crate::executor::spawn(async move {
            let sleep = time::sleep(delay);
            tokio::pin!(rx);
            tokio::pin!(sleep);
            tokio::select! {
                _ = &mut sleep => {},
                _ = &mut rx => return,
            }

            if let Some(mgr) = mgr_weak.upgrade() {
                let should_destroy = {
                    let mut pending = mgr
                        .pending_destroy
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    claim_pending_destroy(&mut pending, &appid, generation)
                };
                if !should_destroy {
                    return;
                }
                let app = mgr.lxapps.get(&appid).map(|app| app.value().clone());
                // A launcher-started session never shown ends only if, under its locks, it still
                // is one and nothing leases it.
                #[cfg(feature = "js-appservice")]
                if let Some(app) = app.as_ref().filter(|app| app.launcher_owned()) {
                    if mgr.retire_idle_windowless(app).is_none() && app.leased() {
                        app.destroy_deferred.store(true, Ordering::SeqCst);
                    }
                    return;
                }
                if let Some(app) = app.as_ref().filter(|app| app.leased()) {
                    // Its last lease schedules the destroy again.
                    app.destroy_deferred.store(true, Ordering::SeqCst);
                    info!("Delayed destroy deferred: Logic is leased").with_appid(appid.clone());
                    return;
                }
                info!("Delayed destroy triggered after inactivity").with_appid(appid.clone());
                mgr.destroy_lxapp(&appid);
            }
        }));
    }

    /// Whether a delayed destroy is pending for `appid`, and after how long it was set.
    pub(crate) fn pending_destroy_delay(&self, appid: &str) -> Option<Duration> {
        self.pending_destroy_when(appid).map(|(delay, _)| delay)
    }

    /// `appid`'s pending destroy: the delay it was set with, and when it fires.
    pub(crate) fn pending_destroy_when(&self, appid: &str) -> Option<(Duration, Instant)> {
        self.pending_destroy
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(appid)
            .map(|pending| (pending.delay, pending.deadline))
    }

    /// Cancel any pending delayed destroy for the given app.
    pub(crate) fn cancel_delayed_destroy(&self, appid: &str) {
        let mut pending = self
            .pending_destroy
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(entry) = pending.remove(appid) {
            let _ = entry.cancel.send(());
        }
    }

    pub(crate) fn push_lxapp_stack(&self, appid: String) {
        self.place_on_stack(appid, false);
    }

    pub(crate) fn place_on_stack(&self, appid: String, tray: bool) {
        let max = get_num_workers();
        if is_registered_owner(&appid) {
            return;
        }
        if let Ok(mut stack) = self.lxapp_stack.lock() {
            stack.retain(|id| id != &appid);
            if stack.len() < max {
                if tray {
                    stack.push_front(appid);
                } else {
                    stack.push_back(appid);
                }
            } else {
                warn!(
                    "LxApp navigation stack is full (capacity: {}). Cannot push app: {}",
                    max, appid
                );
            }
        }
    }

    /// Peek at the top app on the navigation stack without removing it
    fn peek_lxapp_stack(&self) -> Option<String> {
        if let Ok(stack) = self.lxapp_stack.lock() {
            stack.back().cloned()
        } else {
            None
        }
    }

    /// Move an opened lxapp to the top of the navigation stack.
    pub(crate) fn make_current(&self, appid: &str) -> bool {
        if is_registered_owner(appid) || !self.lxapps.contains_key(appid) {
            return false;
        }
        self.push_lxapp_stack(appid.to_string());
        true
    }

    /// Remove a closing app from the navigation stack and show the one it leaves current, which
    /// its open switched away from.
    pub(crate) fn leave_stack(&self, appid: &str) {
        self.reveal(self.vacate_stack(appid));
    }

    fn reveal(&self, appid: Option<String>) {
        if let Some(app) = appid.and_then(|id| self.lxapps.get(&id).map(|app| app.clone())) {
            app.show_revealed();
        }
    }

    /// Remove an app that goes away from the navigation stack; answers the one it leaves current.
    /// When it was the last, home is current: an app started by a link never opened home, and the
    /// host opens what is current here once it has hidden the other.
    pub(crate) fn vacate_stack(&self, appid: &str) -> Option<String> {
        self.take_off_stack(appid, self.home_to_fall_back_on(appid))
    }

    /// Remove an app that closes for its restart. It comes back itself, so home does not take its
    /// place in between.
    pub(crate) fn leave_stack_to_restart(&self, appid: &str) {
        self.reveal(self.take_off_stack(appid, None));
    }

    /// `when_empty` is current when no other app is left.
    fn take_off_stack(&self, appid: &str, when_empty: Option<String>) -> Option<String> {
        let mut stack = self.lxapp_stack.lock().ok()?;
        let was_current = stack.back().is_some_and(|top| top == appid);
        let listed = stack.len();
        stack.retain(|id| id != appid);
        if stack.is_empty() && listed > 0 {
            stack.extend(when_empty);
            return None;
        }
        was_current.then(|| stack.back().cloned()).flatten()
    }

    fn home_to_fall_back_on(&self, closing: &str) -> Option<String> {
        self.lxapps
            .iter()
            .find(|app| app.is_home_lxapp && app.appid != closing && !app.session.is_cancelled())
            .map(|app| app.appid.clone())
            .filter(|home| self.admission.admits(home))
    }

    /// `appid` did not come back from its restart. The host found nothing to show when it hid the
    /// old session, unless another app was below, so home opens now.
    fn open_home_after_failed_restart(&self, appid: &str) {
        let comes = self.lxapps.get(appid).is_some_and(|app| {
            matches!(
                app.status(),
                LxAppSessionStatus::Opening | LxAppSessionStatus::Opened
            )
        });
        if comes {
            return;
        }
        self.vacate_stack(appid);
        let home = (self.peek_lxapp_stack())
            .or_else(|| self.home_to_fall_back_on(appid))
            .and_then(|id| self.lxapps.get(&id).map(|app| app.clone()))
            .filter(|app| app.is_home_lxapp && app.status() == LxAppSessionStatus::Closed);
        if let Some(home) = home
            && let Err(error) = home.open(LxAppStartupOptions::new(""))
        {
            error!("Failed to open home after a failed restart: {}", error).with_appid(appid);
        }
    }

    /// Remove an app from the navigation stack that is about to be pushed again or to live on
    /// elsewhere. One that goes away takes [`Self::vacate_stack`].
    pub(crate) fn remove_from_stack(&self, appid: &str) {
        if let Ok(mut stack) = self.lxapp_stack.lock() {
            stack.retain(|id| id != appid);
        }
    }

    /// Whether an app is anywhere on the navigation stack.
    pub(crate) fn stack_contains(&self, appid: &str) -> bool {
        self.lxapp_stack
            .lock()
            .map(|stack| stack.iter().any(|id| id == appid))
            .unwrap_or(false)
    }

    /// Check if the navigation stack is full
    fn is_lxapp_stack_full(&self) -> bool {
        let max = get_num_workers();
        if let Ok(stack) = self.lxapp_stack.lock() {
            stack.len() >= max
        } else {
            // If the lock is poisoned, it's safer to consider it full
            // to prevent further pushes.
            true
        }
    }
}

/// Mutable state of a LxApp that requires synchronization
pub(crate) struct LxAppState {
    /// Runtime page instances keyed by stable instance id — the single owner
    /// of every live PageInstance (stack pages, pins, isolated surfaces).
    pub(crate) pages_by_id: Mutex<HashMap<String, PageInstance>>,

    /// Path-pinned singleton instances: tab pages and headless services.
    /// These survive off-stack and resolve by path when no stack entry does.
    pub(crate) path_pins: Mutex<HashMap<String, String>>,

    /// Runtime metadata and lifecycle state keyed by page instance id.
    page_instance_runtime: Mutex<HashMap<String, PageInstanceRuntimeRecord>>,

    /// Page instances whose dispose is in progress.
    disposing_page_instances: Mutex<HashSet<String>>,
    /// Pending in-place resets for pages that left the stack, keyed by page
    /// instance id. Cancelled when the page is navigated to again.
    page_reset_timers: Mutex<HashMap<String, oneshot::Sender<()>>>,
    /// GPU pages that left the stack, by instance id, with when they left.
    popped_gpu_pages: Mutex<HashMap<String, Instant>>,

    /// PageInstance navigation stack: instance ids, oldest → newest. The
    /// instance id is the page's identity; its path is route metadata read
    /// from the instance itself.
    pub(crate) page_stack: Mutex<VecDeque<String>>,

    /// Time when this app was last active
    /// Used for LRU (Least Recently Used) eviction when memory is low
    pub(crate) last_active_time: Instant,

    /// TabBar runtime state
    /// Contains TabBar configuration and dynamic state (badges, red dots, visibility)
    pub tabbar: Option<tabbar::TabBar>,

    /// Lxapp-scoped appearance and the latest committed Page Chrome revision.
    pub(crate) appearance: LxAppAppearanceState,
    pub(crate) page_chrome_revision: u64,
    pub(crate) page_chrome_layouts: HashMap<String, EffectivePageChromeLayout>,

    /// Startup options for the app
    pub(crate) startup_options: LxAppStartupOptions,

    pub(crate) presents: Option<launch::FirstPage>,

    /// Where the host configuration said the lxapp starts, as it opened it (a popover's page).
    /// A restart opens it there again.
    pub(crate) named_start: Option<String>,

    /// What was asked of this open lxapp, numbered in order, until the host shows it.
    pub(crate) asked: Vec<(u64, open_request::Ask)>,

    /// Shell region currently owned by this live lxapp presentation. This is
    /// claimed atomically before platform presentation starts and released only
    /// by a real close; hide/show keeps the claim.
    open_region: Option<LxAppOpenRegion>,

    /// Dynamic page surfaces created by lx.openSurface.
    pub(crate) surfaces: Mutex<SurfaceRecords>,

    /// App-declared actions surfaced by the host's secondary action affordance.
    more_actions: LxAppMoreActionState,

    /// Live theme JSON pushed over `apply_dev_theme(Some(appid), ...)`, cleared on manifest reload.
    #[cfg(feature = "dev")]
    pub(crate) dev_theme_pack: Option<String>,

    /// Cache only the bundle. An absent theme follows every host change.
    pub(crate) theme_looks: Option<Option<Arc<lingxia_theme::ThemeLooks>>>,
}

/// One open's warming of its tab pages. See [`LxApp::is_current_warmup`].
pub(crate) struct TabWarmup {
    round: u64,
    epoch: u64,
}

impl LxAppState {
    /// Whether [`LxApp::get_page`] finds a page at `path`.
    fn has_page(&self, path: &str) -> bool {
        self.pages_by_id
            .lock()
            .unwrap()
            .values()
            .any(|page| !page.is_isolated() && page.path() == path)
    }

    /// Whether an entry at `path` lands on a page that exists: its pinned one or one off the stack.
    fn has_enterable_page(&self, path: &str) -> bool {
        let stack = self.page_stack.lock().unwrap();
        let pages = self.pages_by_id.lock().unwrap();
        let pinned = self.path_pins.lock().unwrap().get(path).cloned();
        pinned.is_some_and(|id| pages.contains_key(&id))
            || pages
                .iter()
                .any(|(id, page)| !page.is_isolated() && page.path() == path && !stack.contains(id))
    }

    fn new() -> Self {
        Self {
            pages_by_id: Mutex::new(HashMap::new()),
            path_pins: Mutex::new(HashMap::new()),
            page_instance_runtime: Mutex::new(HashMap::new()),
            disposing_page_instances: Mutex::new(HashSet::new()),
            page_reset_timers: Mutex::new(HashMap::new()),
            popped_gpu_pages: Mutex::new(HashMap::new()),
            page_stack: Mutex::new(VecDeque::with_capacity(PAGE_STACK_MAX)),
            last_active_time: Instant::now(),
            tabbar: None,
            appearance: LxAppAppearanceState::default(),
            page_chrome_revision: 0,
            page_chrome_layouts: HashMap::new(),
            startup_options: LxAppStartupOptions::default(),
            presents: None,
            named_start: None,
            asked: Vec::new(),
            open_region: None,
            surfaces: Mutex::new(SurfaceRecords::new()),
            more_actions: LxAppMoreActionState::default(),
            #[cfg(feature = "dev")]
            dev_theme_pack: None,
            theme_looks: None,
        }
    }
}

/// Represents a single lxapplication
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LxAppBundleSource {
    Installed,
    DevPath {
        root: PathBuf,
    },
    /// Pages/logic bundled at `<appid>/...` inside the platform asset root.
    BuiltinAssets,
    /// Content-less host. `LxAppConfig` stays at default (empty pages/plugins,
    /// `logic_enabled() == false`). Used for SDK-internal hosts with no UI bundle.
    Synthetic,
    #[cfg(all(feature = "dev", feature = "js-appservice"))]
    PluginOwner(config::LxPlugin),
}

/// Native-assigned class for a live LxApp session.
///
/// This is not inferred from an app id, bundle source, or manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppSessionClass {
    StandardApp,
    /// The one native-sealed home session; the only class admitted to
    /// app-control routes.
    ControlApp,
    /// A host-bundled control UI (Terminal Settings, the browser system pages).
    /// Never home; admitted to `ControlSurfaceOnly` and `ControlAppOrSurface`.
    ControlSurface,
}

/// How the flow of a plugin's page ended, as `lx.plugin.open` answers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginFlowResult {
    /// `lx.plugin.close(value)`: the value as Logic's JSON text, whose key order JS keeps.
    Ok(String),
    /// Ended via user Back on the entry page, `lx.plugin.close()`, host navigation, or app close.
    Canceled,
}

#[cfg(feature = "js-appservice")]
impl PluginFlowResult {
    /// What a flow settles with in JS (`lx.plugin.open`): `{ status: 'ok', value }` or
    /// `{ status: 'canceled' }`.
    pub fn to_js(&self, ctx: &JSContext) -> JSResult<rong::JSValue> {
        use rong::JsonToJSValue;
        let result = rong::JSObject::new(ctx);
        match self {
            Self::Ok(json) => {
                result.set("status", "ok")?;
                result.set("value", json.as_str().json_to_js_value(ctx)?)?;
            }
            Self::Canceled => {
                result.set("status", "canceled")?;
            }
        }
        Ok(result.into_js_value())
    }
}

pub(crate) enum PluginFlowCarrier {
    Stack { base_stack_len: usize },
    Surface { surface_id: String },
}

pub(crate) struct ActivePluginFlow {
    pub flow_id: u64,
    pub plugin_id: String,
    pub carrier: PluginFlowCarrier,
    pub opening: bool,
    pub settle_tx: Option<tokio::sync::oneshot::Sender<PluginFlowResult>>,
}

static NEXT_PLUGIN_FLOW_ID: AtomicU64 = AtomicU64::new(1);

pub struct LxApp {
    // Immutable data - initialized once and never changed
    pub appid: String,
    pub platform: Arc<Platform>,
    pub lxapp_dir: PathBuf,
    pub(crate) bundle_source: LxAppBundleSource,
    /// Set when a guest opened from host assets is retargeted at the synced
    /// dev directory. The surface stays; later reads use this path.
    #[cfg(feature = "dev")]
    dev_content_root: Mutex<Option<PathBuf>>,
    pub storage_file_path: PathBuf,
    pub user_data_dir: PathBuf,
    pub user_cache_dir: PathBuf,
    pub temp_dir: PathBuf,
    temp_cleanup_protection: Option<crate::cache::CleanupProtection>,
    usercache_cleanup_protection: Option<crate::cache::CleanupProtection>,
    pub fingermark: String,
    pub is_home_lxapp: bool,
    app_session_class: AppSessionClass,
    pub(crate) release_type: Channel,
    /// Manifest. Dev reload re-reads `lxapp.json` so `pages` / `tabBar` apply
    /// without a new `lingxia dev` session.
    pub(crate) config: Mutex<LxAppConfig>,
    pub(crate) executor: Arc<LxAppWorkers>,
    host_permissions: permissions::HostPermissions,
    home_update_check_dispatched: AtomicBool,
    app_launch_dispatched: AtomicBool,
    pending_restart_request: AtomicBool,
    /// The last of `onShow` and `onHide` this session heard was `onShow`.
    shown: AtomicBool,
    show_turn: Mutex<()>,
    /// It left the screen with the whole app and returns with it.
    returns_with_host: AtomicBool,
    /// This session's open has sent its `onShow`; a host foreground before it is that same show.
    pub(crate) open_shown: AtomicBool,
    /// An open is under way and sends the `onShow` itself.
    show_due: AtomicBool,
    /// The `onShow` of an open nobody could see yet: see `LxApp::notify_app_service`.
    held_show: Mutex<Option<String>>,
    /// The host reported the page before the lxapp heard its own `onShow`, which brings the page's.
    page_show_due: AtomicBool,
    /// Host-window input focus, held back while a native modal picker is open.
    host_focus: page_instance_host::HostFocus,
    /// When the app last left the screen; a tab's idle clock starts no earlier.
    hidden_since: Mutex<Option<Instant>>,
    /// Session being torn down for a restart, or 0. Page instances must not be
    /// (re)created on it; the recreated instance starts fresh at 0.
    restart_closing_session: AtomicU64,
    /// Feature support frozen per live Logic context, keyed by context id.
    logic_feature_snapshots: Mutex<std::collections::BTreeMap<String, Vec<String>>>,

    /// Current runtime session of this app (id + status)
    pub(crate) session: LxAppSession,
    pub(crate) logic_contexts: tokio::sync::watch::Sender<usize>,
    /// The runtime-wide number of this app's live Logic context, or 0 with none.
    pub(crate) logic_context: AtomicU64,
    /// Leases on the live Logic context.
    pub(crate) logic_leases: Mutex<logic_lease::LeaseBook>,
    /// The host has shown this session at least once.
    pub(crate) presented: AtomicBool,
    /// An app-sheet open is under way and the host has not reported it presented yet.
    sheet_rising: tokio::sync::watch::Sender<bool>,
    /// Its window closed while a browser start page lived: the session stays open for it, and
    /// the last one disposed closes it.
    pub(crate) held_by_start_page: AtomicBool,
    /// Nonzero while a `LogicLauncher` started this session and the host has not shown it;
    /// orders such sessions by start.
    pub(crate) windowless_start: AtomicU64,
    /// A delayed destroy came due while a lease held the session; the last lease re-arms it.
    pub(crate) destroy_deferred: AtomicBool,
    pub(crate) install_confirmed: AtomicBool,
    /// Whether `App.onLaunch` of the current Logic context has settled
    /// (returned, resolved or rejected). Reset whenever onLaunch is due again.
    pub(crate) launch_settled: tokio::sync::watch::Sender<bool>,
    /// Bumped as each reLaunch begins: a navigation that sees it move on its way to the
    /// platform was overtaken. See `PageInstance::navigate_to_internal`.
    pub(crate) relaunch_epoch: AtomicU64,
    /// Bumped as a warm-up of tab pages begins and as the lxapp closes.
    tab_warmups: AtomicU64,
    /// What `onLaunch` and `onOpen` chose as the first page; the open waits on it.
    pub(crate) launch_gate: launch::LaunchGate,
    /// What the open that starts Logic sends with `onLaunch`.
    launch_wire: Mutex<Option<serde_json::Value>>,
    /// Whether lxapp.ts has an `onOpen`, once the current Logic context has run it.
    on_open: Mutex<Option<bool>>,
    /// What `lx.nav.current` last reported; see `publish_current_page`.
    pub(crate) nav_current: Mutex<page_instance_host::NavCurrent>,
    /// The page stack's `lx.nav` operations, run one at a time in order.
    pub nav_queue: Arc<crate::nav_queue::NavQueue>,
    admission: OnceLock<Arc<shutdown::Admission>>,

    // Mutable state - protected by mutex for fine-grained locking
    pub(crate) state: Mutex<LxAppState>,

    /// Serializes presentation opens so a failed cold open cannot release a
    /// same-region claim that a concurrent reopen has already made live.
    presentation_open_lock: Mutex<()>,
    /// Marked whenever what [`Self::takes_pages`] looks at may have changed.
    opening_moved: tokio::sync::watch::Sender<()>,

    /// Serializes public appearance/navbar/tabbar mutations per lxapp.
    pub(crate) page_chrome_mutation_lock: tokio::sync::Mutex<()>,

    self_weak: OnceLock<Weak<LxApp>>,

    /// Native-issued privileged resources, sealed once for this exact session.
    resource_grants: OnceLock<HashSet<crate::host::AppResourceGrant>>,
    /// Claims the seal. Both the creation path and every waiter on the
    /// permission snapshot reach it, and the resolvers behind it are host
    /// callbacks — a prompt, an audit entry — that must run once.
    resource_grants_claimed: std::sync::atomic::AtomicBool,

    // Scripts injected as soon as a page document starts loading.
    document_start_scripts: Mutex<Vec<Arc<str>>>,

    // Scripts injected into every page owned by this LxApp on page load.
    page_scripts: Mutex<Vec<Arc<str>>>,

    /// `LxAppState<T>` values, dropped where Logic is terminated.
    pub(crate) lxapp_states: crate::host::LxAppStates,
    /// Values a test session provides in place of host-wide ones.
    #[cfg(feature = "testing")]
    pub(crate) test_values: Mutex<Vec<Arc<dyn std::any::Any + Send + Sync>>>,

    /// Plugins resolved and locked for this session, keyed by `lxPluginId`.
    pub(crate) locked_plugins:
        Mutex<std::collections::BTreeMap<String, crate::plugin::LockedPlugin>>,

    /// At most one active `lx.plugin.open` flow on this lxapp's page stack.
    pub(crate) active_plugin_flow: Mutex<Option<ActivePluginFlow>>,

    /// Native-opened plugin pages, keyed by plugin id; independent of `active_plugin_flow`.
    #[cfg(feature = "js-appservice")]
    pub(crate) native_plugin_flows:
        Mutex<std::collections::HashMap<String, plugin_page::NativePluginFlow>>,

    /// Native opens before a flow exists, keyed by plugin id.
    #[cfg(feature = "js-appservice")]
    pub(crate) native_plugin_opens:
        Mutex<std::collections::HashMap<String, tokio::sync::watch::Sender<()>>>,

    /// Last reported `lx.nav.current` per plugin id.
    pub(crate) plugin_nav_currents:
        Mutex<std::collections::HashMap<String, page_instance_host::NavCurrent>>,
}

/// Unique id for a single LxApp runtime session within the process.
pub(crate) type LxAppSessionId = u64;

/// Lifecycle status of a LxApp session (replacing LxAppStatus).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum LxAppSessionStatus {
    Closed = 0,
    Opening = 1,
    Opened = 2,
    Closing = 3,
    Restarting = 4,
}

impl LxAppSessionStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Closed => "closed",
            Self::Opening => "opening",
            Self::Opened => "opened",
            Self::Closing => "closing",
            Self::Restarting => "restarting",
        }
    }
}

/// A single runtime session of a LxApp: id + status.
pub(crate) struct LxAppSession {
    pub(crate) id: LxAppSessionId,
    status: AtomicU8,
    retired: AtomicBool,
    // Replaced on reopen: a closed instance stays in the manager for 30 minutes
    // and is handed back as-is, so the cancellation must not outlive the close.
    shutdown: Mutex<tokio::sync::watch::Sender<bool>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LxAppRuntimeInfo {
    pub appid: String,
    pub app_name: String,
    pub version: String,
    pub release_type: String,
    pub session_id: u64,
    pub status: String,
    /// Whether the app is on the runtime navigation stack — i.e. open from
    /// the user's perspective. A hidden (capsule-closed) app keeps an
    /// "opened" session but is not on the stack.
    pub in_stack: bool,
    pub is_home: bool,
    pub current_page: Option<String>,
    pub initial_route: String,
    pub pages_count: usize,
    pub page_entries: Vec<LxAppRuntimePageInfo>,
    pub page_stack: Vec<String>,
    pub tab_bar: Option<LxAppRuntimeTabBarInfo>,
    pub navigation_bar: Option<LxAppRuntimeNavigationBarInfo>,
    pub lxapp_dir: String,
    pub data_dir: String,
    pub cache_dir: String,
    /// Sorted supported features keyed by the owning Logic context id.
    pub logic_features: std::collections::BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LxAppRuntimeTabBarInfo {
    pub presentation: TabBarPresentation,
    pub visibility: TabBarVisibilityPreference,
    pub effective_visible: bool,
    pub selected_index: i32,
    pub items: Vec<LxAppRuntimeTabBarItemInfo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LxAppRuntimeNavigationBarInfo {
    pub title: String,
    pub home_button: VisibilityPreference,
    pub home_button_visible: bool,
    /// Back as the hosts are told it, and the stack depth it follows.
    pub back: LxAppRuntimeBackInfo,
    pub home: LxAppRuntimeHomeInfo,
}

#[derive(Debug, Clone, Serialize)]
pub struct LxAppRuntimeBackInfo {
    pub shown: bool,
    pub depth: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct LxAppRuntimeHomeInfo {
    pub shown: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LxAppRuntimeTabBarItemInfo {
    pub index: usize,
    pub text: Option<String>,
    pub icon_path: Option<String>,
    pub badge: Option<String>,
    pub red_dot: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LxAppRuntimePageInfo {
    pub name: String,
    pub path: String,
}

/// One app-declared action after its icon path has been resolved inside the
/// lxapp sandbox. The callback remains in the Logic context and is addressed by
/// the snapshot generation plus this item's index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LxAppMoreAction {
    pub label: String,
    pub icon_path: String,
}

/// Immutable native-facing snapshot used to build a More action menu/sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LxAppMoreActions {
    pub generation: u64,
    pub items: Vec<LxAppMoreAction>,
}

/// Three host lifecycle actions plus these app actions fill a two-row,
/// five-column capsule menu.
pub const LXAPP_MORE_ACTION_LIMIT: usize = 7;

#[derive(Debug, Default)]
struct LxAppMoreActionState {
    generation: u64,
    items: Vec<LxAppMoreAction>,
}

/// A session's temp directory name. Session ids restart at 1 in every process, so the name
/// also carries this process's tag: a killed run's directory is never taken over by the
/// next run's session of the same app, its files and staged downloads with it, but swept.
fn session_temp_dir_name(session_id: u64) -> String {
    static PROCESS_TAG: OnceLock<String> = OnceLock::new();
    let tag =
        PROCESS_TAG.get_or_init(|| uuid::Uuid::new_v4().simple().to_string()[..12].to_string());
    format!("{tag}-{session_id}")
}

impl LxAppSession {
    pub(crate) fn new() -> Self {
        // Process-wide monotonically increasing session id.
        use std::sync::atomic::AtomicU64;
        static SESSION_SEQ: AtomicU64 = AtomicU64::new(1);
        let id = SESSION_SEQ.fetch_add(1, Ordering::Relaxed);
        Self {
            id,
            status: AtomicU8::new(LxAppSessionStatus::Closed as u8),
            retired: AtomicBool::new(false),
            shutdown: Mutex::new(tokio::sync::watch::channel(false).0),
        }
    }

    fn shutdown_sender(&self) -> std::sync::MutexGuard<'_, tokio::sync::watch::Sender<bool>> {
        self.shutdown.lock().unwrap_or_else(|err| err.into_inner())
    }

    pub(crate) fn cancel(&self) {
        self.shutdown_sender().send_replace(true);
    }

    /// Re-arm a cancelled session for a fresh open. Waiters from the closed run
    /// keep the old channel and stay cancelled by its sender being dropped.
    pub(crate) fn revive(&self) {
        if self.is_retired() {
            return;
        }
        let mut sender = self.shutdown_sender();
        if *sender.borrow() {
            *sender = tokio::sync::watch::channel(false).0;
        }
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        *self.shutdown_sender().borrow()
    }

    /// A reopened instance gets a new channel. The old one stays cancelled.
    pub(crate) fn shutdown_signal(&self) -> tokio::sync::watch::Receiver<bool> {
        self.shutdown_sender().subscribe()
    }

    pub(crate) fn is_retired(&self) -> bool {
        self.retired.load(Ordering::SeqCst)
    }

    pub(crate) async fn while_alive<F: std::future::Future>(&self, future: F) -> Option<F::Output> {
        let mut shutdown = self.shutdown_signal();
        tokio::select! {
            biased;
            _ = shutdown.wait_for(|cancelled| *cancelled) => None,
            result = future => (!self.is_cancelled()).then_some(result),
        }
    }

    pub(crate) fn status(&self) -> LxAppSessionStatus {
        match self.status.load(Ordering::SeqCst) {
            1 => LxAppSessionStatus::Opening,
            2 => LxAppSessionStatus::Opened,
            3 => LxAppSessionStatus::Closing,
            4 => LxAppSessionStatus::Restarting,
            _ => LxAppSessionStatus::Closed,
        }
    }

    pub(crate) fn set_status(&self, s: LxAppSessionStatus) {
        self.status.store(s as u8, Ordering::SeqCst);
    }

    pub(crate) fn cas_status(&self, from: LxAppSessionStatus, to: LxAppSessionStatus) -> bool {
        self.status
            .compare_exchange(from as u8, to as u8, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }
}

/// Session helpers and lifecycle utilities for LxApp.
impl LxApp {
    /// Helper to clone Arc<Self> from within methods needing Arc
    pub(crate) fn clone_arc(&self) -> Arc<LxApp> {
        self.self_weak
            .get()
            .and_then(Weak::upgrade)
            .expect("LxApp Arc binding missing")
    }

    /// The value of type `T` a test session provided, if any.
    #[doc(hidden)]
    #[cfg(feature = "testing")]
    pub fn __test_value<T: std::any::Any + Send + Sync>(&self) -> Option<Arc<T>> {
        let values = self
            .test_values
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        values
            .iter()
            .rev()
            .find_map(|value| Arc::clone(value).downcast::<T>().ok())
    }

    pub(crate) fn bind_arc(self: &Arc<Self>) {
        let _ = self.self_weak.set(Arc::downgrade(self));
    }

    /// Bind the Arc, then seal native resource grants from the permission
    /// snapshot. A still-pending lookup is sealed when it lands — sealing the
    /// pending deny would stick in the OnceLock.
    pub(crate) fn bind_and_seal_resource_grants(self: &Arc<Self>) {
        self.bind_arc();
        crate::host::seal_app_resource_grants(self);
        // Ask whether the seal happened, not whether the grant is ready: a
        // lookup that lands between those two reads would leave a logic-free
        // app — which never sends `CreateAppSvc` — with no waiter and no seal.
        if self.resource_grants_claimed() {
            return;
        }
        let app = Arc::clone(self);
        crate::executor::spawn(async move {
            app.wait_permissions_ready().await;
        });
    }

    pub(crate) fn status(&self) -> LxAppSessionStatus {
        self.session.status()
    }

    pub fn session_id(&self) -> LxAppSessionId {
        self.session.id
    }

    /// Returns the native-assigned class for this live app session.
    pub fn app_session_class(&self) -> AppSessionClass {
        self.app_session_class
    }

    /// Whether this session is the native-bootstrapped ControlApp.
    pub fn is_control_app(&self) -> bool {
        self.app_session_class == AppSessionClass::ControlApp
    }

    pub fn sync_host_ui(&self) {
        let revision = self.next_page_chrome_revision();
        // Before an activity mounts there is nothing to update; it reads the state then.
        match self.platform.update_navbar_ui(self.appid.clone()) {
            Ok(_) => {}
            Err(err) => {
                warn!("Failed to update host NavigationBar UI: {}", err)
                    .with_appid(self.appid.clone());
            }
        }
        match self.platform.update_tabbar_ui(self.appid.clone()) {
            Ok(_) => {}
            Err(err) => {
                warn!("Failed to update host TabBar UI: {}", err).with_appid(self.appid.clone());
            }
        }
        if let Ok(page) = self.current_page() {
            let app = self.clone_arc();
            std::mem::drop(crate::executor::spawn(async move {
                if let Err(err) = app.publish_realized_page_chrome(&page, revision).await {
                    warn!("Failed to publish Page Chrome View snapshot: {}", err)
                        .with_appid(app.appid.clone());
                }
            }));
        }
    }

    pub fn grant_transient_file_access(
        &self,
        path: &Path,
    ) -> Result<uri::LxUri, lingxia_error::Error> {
        self.grant_transient_path_access(path, TransientPathKind::File)
    }

    pub fn grant_transient_file_reference(
        &self,
        reference: &str,
    ) -> Result<String, lingxia_error::Error> {
        let normalized = normalize_transient_file_reference(reference)?;
        TRANSIENT_FILE_REFERENCE_GRANTS
            .get_or_init(DashMap::new)
            .insert(
                (self.appid.clone(), self.session_id(), normalized.clone()),
                (),
            );
        Ok(normalized)
    }

    pub fn has_transient_file_reference(&self, reference: &str) -> bool {
        let Ok(normalized) = normalize_transient_file_reference(reference) else {
            return false;
        };
        TRANSIENT_FILE_REFERENCE_GRANTS
            .get_or_init(DashMap::new)
            .contains_key(&(self.appid.clone(), self.session_id(), normalized))
    }

    pub fn register_temp_file(&self, path: &Path) -> Result<uri::LxUri, lingxia_error::Error> {
        self.cleanup_temp_size(Some(path))?;
        let uri = self.grant_transient_file_access(path)?;
        Ok(uri)
    }

    pub fn temp_output_path(
        &self,
        category: &str,
        ext: Option<&str>,
    ) -> Result<PathBuf, lingxia_error::Error> {
        let category = category
            .chars()
            .map(|ch| match ch {
                'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' => ch,
                _ => '_',
            })
            .collect::<String>();
        let dir = self.temp_dir.join(category);
        std::fs::create_dir_all(&dir).map_err(|e| {
            lingxia_error::Error::io(format!("Failed to create temp output directory: {}", e))
        })?;
        let mut name = Uuid::new_v4().simple().to_string();
        if let Some(ext) = ext
            .map(str::trim)
            .map(|value| value.trim_start_matches('.'))
            .filter(|value| !value.is_empty())
        {
            name.push('.');
            name.push_str(ext);
        }
        Ok(dir.join(name))
    }

    pub fn grant_transient_directory_access(
        &self,
        path: &Path,
    ) -> Result<uri::LxUri, lingxia_error::Error> {
        self.grant_transient_path_access(path, TransientPathKind::Directory)
    }

    fn grant_transient_path_access(
        &self,
        path: &Path,
        kind: TransientPathKind,
    ) -> Result<uri::LxUri, lingxia_error::Error> {
        let normalized = normalize_transient_path(path, kind)?;
        let token = Uuid::new_v4().simple().to_string();
        TRANSIENT_FILE_GRANTS.get_or_init(DashMap::new).insert(
            (self.appid.clone(), self.session_id(), token.clone()),
            (normalized, kind),
        );
        uri::LxUri::from_str(&format!(
            "{}://{}/{}",
            uri::LX_SCHEME,
            uri::HOST_TEMP,
            token
        ))
        .map_err(lingxia_error::Error::invalid_arg)
    }

    /// Whether `path` names an `lx://temp/` grant this session no longer holds, or a folder gone
    /// from a directory it holds; a malformed path is not one.
    pub fn is_ended_transient_grant(&self, path: &str) -> bool {
        is_ended_transient_grant(path.trim(), |token| {
            self.resolve_transient_grant(token).map(|(_, kind)| kind)
        })
    }

    fn resolve_transient_grant(&self, token: &str) -> Option<(PathBuf, TransientPathKind)> {
        TRANSIENT_FILE_GRANTS
            .get_or_init(DashMap::new)
            .get(&(self.appid.clone(), self.session_id(), token.to_string()))
            .map(|entry| entry.value().clone())
    }

    pub(crate) fn clear_transient_files(&self) {
        let appid = self.appid.clone();
        let session_id = self.session_id();
        if let Some(grants) = TRANSIENT_FILE_GRANTS.get() {
            grants.retain(|key, _| key.0 != appid || key.1 != session_id);
        }
        if let Some(grants) = TRANSIENT_FILE_REFERENCE_GRANTS.get() {
            grants.retain(|key, _| key.0 != appid || key.1 != session_id);
        }
        if !self.temp_dir.as_os_str().is_empty() {
            let _ = std::fs::remove_dir_all(&self.temp_dir);
        }
    }

    fn cleanup_temp_size(&self, keep: Option<&Path>) -> Result<(), lingxia_error::Error> {
        if self.temp_dir.as_os_str().is_empty() {
            return Ok(());
        }
        let Some(keep) = keep else {
            return Ok(());
        };
        let incoming = lingxia_service::storage::path_size(keep);
        lingxia_service::storage::ensure_temp_quota(&self.temp_dir, keep, incoming)
            .map_err(|err| err.to_error())
    }

    fn status_name(&self) -> &'static str {
        self.status().as_str()
    }

    pub fn release_type(&self) -> Channel {
        self.release_type
    }

    /// Whether this lxapp's code was supplied by the host build (or its local
    /// development source), rather than installed or updated independently.
    pub fn is_host_bundled(&self) -> bool {
        matches!(
            self.bundle_source,
            LxAppBundleSource::BuiltinAssets | LxAppBundleSource::DevPath { .. }
        )
    }

    /// Diagnostic copy only; the authoritative set is private to the JS context.
    #[doc(hidden)]
    pub fn record_logic_feature_snapshot(&self, context: String, features: Vec<String>) {
        self.logic_feature_snapshots
            .lock()
            .unwrap()
            .insert(context, features);
    }

    #[doc(hidden)]
    pub fn remove_logic_feature_snapshot(&self, context: &str) {
        self.logic_feature_snapshots.lock().unwrap().remove(context);
    }

    pub fn app_data_dir(&self) -> PathBuf {
        self.platform.app_data_dir()
    }

    /// The renderer `lxapp.json` declares for every page of this app.
    pub fn renderer(&self) -> crate::PageRenderer {
        self.config().renderer
    }

    /// This lxapp's language while the host shows `display`: the user's preferred languages, then
    /// `display`, narrowed to the languages lxapp.json lists; `display` itself when it lists none.
    pub fn content_language(&self, display: &str) -> String {
        self.content_language_for(&with_host_language(display))
    }

    fn content_language_for<S: AsRef<str>>(&self, preferred: &[S]) -> String {
        let config = self.config();
        narrowed(preferred, &config.languages)
    }

    /// [`Self::content_language`] for a page: a plugin page narrows to its plugin's `languages`.
    pub fn page_content_language(&self, page_path: &str, display: &str) -> String {
        self.page_content_language_for(page_path, &with_host_language(display))
    }

    pub(crate) fn page_content_language_for<S: AsRef<str>>(
        &self,
        page_path: &str,
        preferred: &[S],
    ) -> String {
        if let Some((plugin_id, _)) = crate::plugin::parse_plugin_page_path(page_path)
            && let Some(locked) = self.locked_plugin(&plugin_id)
        {
            return narrowed(preferred, &locked.manifest.languages);
        }
        self.content_language_for(preferred)
    }

    pub(crate) fn config(&self) -> std::sync::MutexGuard<'_, LxAppConfig> {
        self.config
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    /// lxapp.json `update.prompt`: whether LingXia asks the user to restart into a ready
    /// update when the lxapp subscribes no `lx.app.update.pending.watch`.
    pub fn update_prompt_enabled(&self) -> bool {
        self.config().update_prompt()
    }

    /// A new isolated instance of the entry page, given `query` as its page query: off the page
    /// stack, out of path lookups and the page LRU, disposed by whoever created it. None when
    /// the entry is not a GPU page, which cannot be mounted over a tab.
    pub fn create_browser_start_instance(
        &self,
        query: Option<BTreeMap<String, String>>,
    ) -> Result<Option<BrowserStartInstance>, lingxia_error::Error> {
        if self.renderer() != crate::PageRenderer::Gpu {
            static LOGGED: AtomicBool = AtomicBool::new(false);
            if !LOGGED.swap(true, Ordering::Relaxed) {
                warn!(
                    "{}: the entry page renders with WebView, so a blank tab stays blank",
                    self.appid
                );
            }
            return Ok(None);
        }
        let entry = self.initial_route();
        if entry.is_empty() {
            return Ok(None);
        }
        // A closed session drops its pages' Logic; the web UI opens here without a page of
        // its own, as an open would, and a later system page joins it as a reopen does.
        if !self.is_opened() {
            // A closed web UI leaves its session cancelled; re-arm it as an open does.
            {
                let _open = self.lock_presentation();
                if self.session.is_retired() {
                    return Err(lingxia_error::Error::invalid_state(
                        "LxApp instance has been terminated",
                    ));
                }
                if self.session.is_cancelled() {
                    self.session.revive();
                }
            }
            self.ensure_app_service_running()?;
            let previous = self.status();
            self.set_status(LxAppSessionStatus::Opening);
            if let Err(error) = self.ensure_app_launch_dispatched() {
                self.set_status(previous);
                return Err(error);
            }
            self.set_status(LxAppSessionStatus::Opened);
        }
        let created = self.create_isolated_page_instance(
            PageOwner::Scene(SceneId(BROWSER_START_SCENE.to_string())),
            PageTarget::Path(entry),
            query.map(PageQueryInput::Params),
            PresentationKind::Overlay,
            PageServiceCreator::Runtime,
        )?;
        let page_instance_id = created.page_instance_id.to_string();
        let page = self
            .get_page_by_instance_id_str(&page_instance_id)
            .ok_or_else(|| lingxia_error::Error::internal("start page vanished as it was made"))?;
        page.dispatch_lifecycle_event(crate::lifecycle::PageLifecycleEvent::OnLoad);
        Ok(Some(BrowserStartInstance {
            webtag: page.webtag().key().to_string(),
            page_instance_id,
            icon_path: registry::display_icon(&self.appid)
                .file()
                .map(PathBuf::from),
        }))
    }

    /// Whether the page instance still lives, titled or not.
    pub fn page_instance_is_live(&self, page_instance_id: &str) -> bool {
        self.live_page_instances()
            .iter()
            .any(|page| page.instance_id_string() == page_instance_id)
    }

    /// The title a live page instance shows, in the current display language.
    pub fn page_instance_title(&self, page_instance_id: &str) -> Option<String> {
        self.live_page_instances()
            .into_iter()
            .find(|page| page.instance_id_string() == page_instance_id)
            .and_then(|page| page.get_navbar_state())
            .map(|navbar| navbar.title())
    }

    pub fn page_entries(&self) -> Vec<LxAppRuntimePageInfo> {
        self.config()
            .page_entries()
            .into_iter()
            .map(|LxAppPageEntry { name, path, .. }| LxAppRuntimePageInfo { name, path })
            .collect()
    }

    pub fn runtime_info(&self) -> LxAppRuntimeInfo {
        let info = self.get_lxapp_info();
        let page_entries = self.page_entries();
        let tab_bar = self.get_tabbar().map(|tabbar| LxAppRuntimeTabBarInfo {
            presentation: tabbar.presentation,
            visibility: tabbar.visibility,
            effective_visible: self.tabbar_visible_now(),
            selected_index: tabbar.selected_index,
            items: tabbar
                .items
                .into_iter()
                .enumerate()
                .map(|(index, item)| LxAppRuntimeTabBarItemInfo {
                    index,
                    text: item.text,
                    icon_path: item.icon_path,
                    badge: item.badge,
                    red_dot: item.has_red_dot,
                })
                .collect(),
        });
        let navigation_bar = self.peek_current_page_path().map(|path| {
            let state = self.get_navbar_state(&path);
            LxAppRuntimeNavigationBarInfo {
                title: state.title(),
                home_button: state.home_button,
                home_button_visible: state.home_button_visible(),
                back: LxAppRuntimeBackInfo {
                    shown: state.show_back_button,
                    depth: self.get_page_stack_size(),
                },
                home: LxAppRuntimeHomeInfo {
                    shown: state.home_button_visible(),
                },
            }
        });
        // On the navigation stack = open from the user's perspective. A
        // capsule-closed app keeps its "opened" session (stateful hide) but
        // leaves the stack, so hosts must read `in_stack` — not `status` —
        // for open-app lists.
        let in_stack = crate::lxapp::get_lxapps_manager()
            .map(|manager| manager.stack_contains(&self.appid))
            .unwrap_or(false);
        LxAppRuntimeInfo {
            appid: self.appid.clone(),
            app_name: info.app_name,
            version: info.version,
            release_type: info.release_type,
            session_id: self.session_id(),
            status: self.status_name().to_string(),
            in_stack,
            is_home: self.is_home_lxapp,
            current_page: self.peek_current_page_path(),
            initial_route: self.initial_route(),
            pages_count: page_entries.len(),
            page_entries,
            page_stack: self.get_page_stack_paths(),
            tab_bar,
            navigation_bar,
            lxapp_dir: self.lxapp_dir.to_string_lossy().into_owned(),
            data_dir: self.user_data_dir.to_string_lossy().into_owned(),
            cache_dir: self.user_cache_dir.to_string_lossy().into_owned(),
            logic_features: self.logic_feature_snapshots.lock().unwrap().clone(),
        }
    }

    /// Atomically replace this lxapp's app-declared More actions.
    pub fn replace_more_actions(&self, generation: u64, mut items: Vec<LxAppMoreAction>) {
        items.truncate(LXAPP_MORE_ACTION_LIMIT);
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.more_actions = LxAppMoreActionState { generation, items };
    }

    /// Clear actions only when the shutting-down Logic context still owns the
    /// current generation. A newer context must not be erased by an older one.
    pub fn clear_more_actions_if_generation(&self, generation: u64) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if state.more_actions.generation == generation {
            state.more_actions.generation = generation.saturating_add(1);
            state.more_actions.items.clear();
        }
    }

    pub fn more_actions(&self) -> LxAppMoreActions {
        let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        LxAppMoreActions {
            generation: state.more_actions.generation,
            items: state.more_actions.items.clone(),
        }
    }

    pub fn more_actions_json(&self) -> String {
        serde_json::to_string(&self.more_actions())
            .unwrap_or_else(|_| r#"{"generation":0,"items":[]}"#.to_string())
    }

    /// Validate a native selection against the currently displayed generation,
    /// then enqueue its callback on this app's Logic thread.
    pub fn activate_more_action(&self, generation: u64, index: usize) -> bool {
        let valid = {
            let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            state.more_actions.generation == generation && index < state.more_actions.items.len()
        };
        if !valid {
            return false;
        }
        crate::publish_app_event(
            &self.appid,
            &format!("lx.moreActions:{generation}:{index}"),
            None,
        )
    }

    pub async fn eval_logic(&self, script: String) -> Result<serde_json::Value, crate::EvalError> {
        let json = self
            .executor
            .eval_app_service(self.clone_arc(), script, false)
            .await?;
        serde_json::from_str(&json).map_err(|error| crate::EvalError::Thrown(error.into()))
    }

    /// Run `job` in this lxapp's Logic context, on its thread. A job dropped unrun means
    /// the Logic is not running. Jobs queue behind the app service's creation, so a caller
    /// may send one right after [`Self::ensure_app_service_running`].
    #[cfg(feature = "js-appservice")]
    pub fn run_in_logic(
        &self,
        job: Box<dyn FnOnce(rong::JSContext) + Send>,
    ) -> Result<(), lingxia_error::Error> {
        self.executor.run_in_logic(self.clone_arc(), job)
    }

    /// Evaluate, and report which `lx.*` members the script reached.
    ///
    /// Resolves to `{ value, calls }`. The test runner uses `calls` to tell a
    /// spec that exercised an API from one that only declared it covered.
    pub async fn eval_logic_capturing_calls(
        &self,
        script: String,
    ) -> Result<serde_json::Value, crate::EvalError> {
        let json = self
            .executor
            .eval_app_service(self.clone_arc(), script, true)
            .await?;
        serde_json::from_str(&json).map_err(|error| crate::EvalError::Thrown(error.into()))
    }

    pub(crate) fn set_status(&self, s: LxAppSessionStatus) {
        self.session.set_status(s);
        if matches!(s, LxAppSessionStatus::Closing | LxAppSessionStatus::Closed) {
            self.end_tab_warmup();
        }
        self.opening_moved.send_replace(());
    }

    pub(crate) fn cas_status(&self, from: LxAppSessionStatus, to: LxAppSessionStatus) -> bool {
        let moved = self.session.cas_status(from, to);
        if moved {
            self.opening_moved.send_replace(());
        }
        moved
    }

    /// Whether this lxapp's bundle is managed by the update system. A
    /// dev-served bundle is served live from a local `dist`, so there is no
    /// installed package to check or replace.
    pub(crate) fn is_ota_managed(&self) -> bool {
        !is_registered_owner(&self.appid) && self.dev_bundle_root().is_none()
    }

    /// The directory this instance reads while it is served from a dev
    /// bundle, either opened from one or retargeted at one; `None` otherwise.
    pub(crate) fn dev_bundle_root(&self) -> Option<PathBuf> {
        self.synced_dev_root().or_else(|| {
            matches!(self.bundle_source, LxAppBundleSource::DevPath { .. })
                .then(|| self.lxapp_dir.clone())
        })
    }

    /// Point this live instance at a dev-synced directory.
    ///
    /// A guest opened from host assets captured that snapshot. Registering a
    /// dev source afterwards only affects the next instance; this is what the
    /// current surface reads on reload.
    #[cfg(feature = "dev")]
    pub fn adopt_dev_bundle(&self, root: impl Into<PathBuf>) {
        if let Err(error) = refuse_registered_owner(&self.appid) {
            warn!("{}", error);
            return;
        }
        let root = root.into();
        let plugin_ids = register_embedded_dev_plugins(&self.appid, &root);
        if let Ok(mut slot) = self.dev_content_root.lock() {
            *slot = Some(root);
        }
        for plugin_id in plugin_ids {
            let _ = self.reload_dev_plugin(&plugin_id);
        }
    }

    #[cfg(feature = "dev")]
    fn synced_dev_root(&self) -> Option<PathBuf> {
        self.dev_content_root
            .lock()
            .ok()
            .and_then(|root| root.clone())
    }

    #[cfg(not(feature = "dev"))]
    #[inline(always)]
    fn synced_dev_root(&self) -> Option<PathBuf> {
        None
    }

    pub(crate) fn trigger_home_update_check_once(&self) {
        if !self.is_home_lxapp {
            return;
        }
        if matches!(self.bundle_source, LxAppBundleSource::DevPath { .. }) {
            return;
        }
        if self
            .home_update_check_dispatched
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            UpdateManager::spawn_lxapp_update_check(self.appid.clone(), self.release_type);
            UpdateManager::start_home_update_poll();
        }
    }

    pub(crate) fn has_pending_restart_request(&self) -> bool {
        self.pending_restart_request.load(Ordering::SeqCst)
    }

    /// True while `session_id` is this instance's restart-closing session.
    pub fn is_restart_closing_session(&self, session_id: u64) -> bool {
        session_id != 0 && self.restart_closing_session.load(Ordering::SeqCst) == session_id
    }

    /// How long to wait past a back/replace transition before tearing down the
    /// page that left. Long enough for the native container's pop animation to
    /// finish, so the outgoing page is never blanked while it is on screen.
    const PAGE_RESET_DELAY: Duration = Duration::from_millis(500);

    /// Schedules the teardown of a page that just left the stack.
    ///
    /// Leaving a page ends its instance: the next entry must see fresh `data`
    /// and a fresh document, which is what `onLoad` has always promised. The
    /// teardown is deliberately lazy — the Logic service dies and the document
    /// is parked blank, but nothing is rebuilt until an entry asks for it.
    /// Rebuilding speculatively would run page code off-screen (view mount
    /// hooks, native components, media) and queue Logic work for pages nobody
    /// is returning to.
    pub(crate) fn schedule_page_reset(&self, page: &PageInstance) {
        if self.note_popped_gpu_page(page, Instant::now()) {
            self.watch_popped_gpu_pages();
        }
        let instance_id = page.instance_id_string();
        self.cancel_page_reset(&instance_id);
        {
            let _transition = page.reset_transition_guard();
            page.mark_reset_pending();
        }

        let (tx, rx) = oneshot::channel();
        if let Ok(state) = self.state.lock() {
            state
                .page_reset_timers
                .lock()
                .unwrap()
                .insert(instance_id.clone(), tx);
        }

        let appid = self.appid.clone();
        std::mem::drop(crate::executor::spawn(async move {
            let sleep = time::sleep(Self::PAGE_RESET_DELAY);
            tokio::pin!(sleep);
            tokio::pin!(rx);
            tokio::select! {
                _ = &mut sleep => {}
                _ = &mut rx => return,
            }

            let Some(app) = crate::lxapp::try_get(&appid) else {
                return;
            };
            app.cancel_page_reset(&instance_id);
            // The instance can be back on the stack already: a re-entry inside
            // the delay window, which `flush_page_reset` will service, or an
            // entry that landed between the pop and its `onLoad`. Either way
            // the reset stays owed and is claimed there, not here.
            if app
                .get_page_stack()
                .iter()
                .any(|entry| entry == &instance_id)
            {
                return;
            }
            // Resolve by id: a same-path sibling may still be live on the
            // stack, and its presence must not shield this instance from its
            // own teardown.
            let Some(page) = app.get_page_by_instance_id_str(&instance_id) else {
                return;
            };
            let _transition = page.reset_transition_guard();
            if page.take_reset_pending() {
                app.teardown_page(&page, false);
            }
        }));
    }

    /// A GPU page off the stack keeps a full-screen surface set; past this its re-entry is built
    /// cold instead.
    const POPPED_GPU_PAGE_GRACE: Duration = Duration::from_secs(3);

    fn watch_popped_gpu_pages(&self) {
        let appid = self.appid.clone();
        std::mem::drop(crate::executor::spawn(async move {
            time::sleep(Self::POPPED_GPU_PAGE_GRACE).await;
            if let Some(app) = crate::lxapp::try_get(&appid) {
                app.dispose_popped_gpu_pages(Instant::now());
            }
        }));
    }

    /// Starts the grace for a GPU page that left the stack; false for pages that stay warm
    /// (WebView pages, path-pinned tab pages and services).
    fn note_popped_gpu_page(&self, page: &PageInstance, now: Instant) -> bool {
        let id = page.instance_id_string();
        if page.renderer() != crate::PageRenderer::Gpu
            || self
                .pinned_page(&page.path())
                .is_some_and(|pinned| pinned.instance_id_string() == id)
        {
            return false;
        }
        let state = self.state.lock().unwrap();
        state.popped_gpu_pages.lock().unwrap().insert(id, now);
        true
    }

    /// Disposes the GPU pages off the stack for the whole grace; a page back on the stack
    /// leaves the set, and one already removed is not removed again.
    fn dispose_popped_gpu_pages(&self, now: Instant) {
        let expired: Vec<String> = {
            let state = self.state.lock().unwrap();
            let stack = state.page_stack.lock().unwrap();
            let pages = state.pages_by_id.lock().unwrap();
            let mut popped = state.popped_gpu_pages.lock().unwrap();
            popped.retain(|id, _| pages.contains_key(id) && !stack.contains(id));
            let expired: Vec<String> = popped
                .iter()
                .filter(|(_, left)| {
                    now.saturating_duration_since(**left) >= Self::POPPED_GPU_PAGE_GRACE
                })
                .map(|(id, _)| id.clone())
                .collect();
            popped.retain(|id, _| !expired.contains(id));
            expired
        };
        if !expired.is_empty() {
            self.remove_pages(&expired);
        }
    }

    /// Cancels a pending reset, reporting whether one was outstanding.
    pub(crate) fn cancel_page_reset(&self, instance_id: &str) -> bool {
        let Ok(state) = self.state.lock() else {
            return false;
        };
        let cancel = state.page_reset_timers.lock().unwrap().remove(instance_id);
        match cancel {
            Some(cancel) => {
                let _ = cancel.send(());
                true
            }
            None => false,
        }
    }

    /// Settles the reset a page owes at the moment an entry lands on it.
    ///
    /// Entering a page again inside the delay window must still give the user
    /// a fresh instance — the deferred teardown is claimed here if the timer
    /// has not run, and the rebuild the teardown left owing is started. The
    /// entry's own `onLoad` is already requested by the caller; the fresh
    /// document's handshake releases it.
    pub(crate) fn flush_page_reset(&self, page: &PageInstance) {
        let _ = self.flush_page_reset_awaited(page);
    }

    /// Like [`Self::flush_page_reset`], but hands back a receiver that
    /// resolves once the rebuilt Logic service is registered — for in-Logic
    /// navigation, which must look the target's service up immediately after
    /// the flush. `None` means no rebuild was owed.
    pub(crate) fn flush_page_reset_awaited(
        &self,
        page: &PageInstance,
    ) -> Option<oneshot::Receiver<Result<(), String>>> {
        let _transition = page.reset_transition_guard();
        if page.take_reset_pending() {
            self.cancel_page_reset(&page.instance_id_string());
            self.teardown_page(page, true);
        }
        if page.take_reset_awaiting_entry() {
            Some(self.rebuild_page_on_entry(page))
        } else {
            None
        }
    }

    /// Ends the instance that left the stack, keeping its WebView warm.
    ///
    /// Order matters: cancelling bridge work first drops in-flight view calls
    /// (they would otherwise hang to their 15s timeout against a document that
    /// is about to be replaced), parking swaps the document for an inert blank
    /// one, and terminating closes the old service's channels and page event
    /// bus. Nothing is created here — the rebuild belongs to the next entry.
    ///
    /// `entry_follows` keeps the old document until the rebuild replaces it: a
    /// blank load issued just before the rebuild's own would race it, and on
    /// Android the blank one's late start takes the rebuild's load identity.
    fn teardown_page(&self, page: &PageInstance, entry_follows: bool) {
        debug!(
            "Tearing down left page (instance {})",
            page.instance_id_string()
        )
        .with_appid(self.appid.clone())
        .with_path(page.path());
        page.prepare_for_service_restart();
        page.park_view(!entry_follows);
        if let Err(err) = self.executor.terminate_page_svc(
            self.clone_arc(),
            page.path().to_string(),
            Some(page.instance_id_string()),
        ) {
            warn!(
                "Failed to terminate page service for {}: {}",
                page.path(),
                err
            )
            .with_appid(self.appid.clone());
        }
    }

    /// Rebuilds a torn-down page for the entry now standing on it: a fresh
    /// Logic service first — bound to this instance id — then the document,
    /// so the new
    /// document's handshake finds the new service.
    ///
    /// The returned receiver resolves after the service is registered and its
    /// document reload has been dispatched; document loading continues
    /// independently. This ordering keeps a caller's first view command from
    /// racing ahead of the reload into the parked document.
    fn rebuild_page_on_entry(&self, page: &PageInstance) -> oneshot::Receiver<Result<(), String>> {
        debug!(
            "Rebuilding page for entry (instance {})",
            page.instance_id_string()
        )
        .with_appid(self.appid.clone())
        .with_path(page.path());
        let (done_tx, done_rx) = oneshot::channel::<Result<(), String>>();
        let path = page.path().to_string();
        let (ack_tx, ack_rx) = oneshot::channel::<Result<(), String>>();
        if let Err(err) = self.executor.create_page_svc_with_ack(
            self.clone_arc(),
            path.clone(),
            Some(page.instance_id_string()),
            ack_tx,
        ) {
            warn!("Failed to recreate page service for {}: {}", path, err)
                .with_appid(self.appid.clone());
            let _ = done_tx.send(Err(err.to_string()));
            return done_rx;
        }

        let appid = self.appid.clone();
        let page = page.clone();
        std::mem::drop(crate::executor::spawn(async move {
            match ack_rx.await {
                Ok(Ok(())) => {
                    // load_html, not WebView::reload: the document came from
                    // loadHTMLString with a logical base URL, and a reload would
                    // fetch that URL's raw source, losing the bridge config and
                    // nonce.
                    let result = page.reload_view().map_err(|err| {
                        warn!("Failed to reload {} for re-entry: {}", path, err).with_appid(appid);
                        err.to_string()
                    });
                    let _ = done_tx.send(result);
                }
                Ok(Err(err)) => {
                    warn!("Page service rebuild failed for {}: {}", path, err).with_appid(appid);
                    let _ = done_tx.send(Err(err));
                }
                Err(_) => {}
            }
        }));
        done_rx
    }

    fn cancel_all_page_resets(&self) {
        if let Ok(state) = self.state.lock() {
            let mut timers = state.page_reset_timers.lock().unwrap();
            for (_id, cancel) in timers.drain() {
                let _ = cancel.send(());
            }
        }
    }

    /// Shutdown this LxApp completely. Idempotent.
    ///
    /// Order:
    /// 1) Mark Closing to suppress page terminations
    /// 2) Close UI window
    /// 3) Break PageInstance↔WebView delegate links and clear pages
    /// 4) Destroy platform WebViews
    /// 5) Clear page stack and surfaces
    /// 6) Send TerminateAppSvc (receiver handles teardown)
    pub fn shutdown_with_options(&self, skip_hide: bool) -> Result<(), lingxia_error::Error> {
        self.shutdown_with_completion(skip_hide).map(|_| ())
    }

    fn shutdown_with_completion(
        &self,
        skip_hide: bool,
    ) -> Result<WorkerTermination, lingxia_error::Error> {
        self.session.cancel();
        // Mark closing to suppress TerminatePage from PageInstance drops
        self.set_status(LxAppSessionStatus::Closing);
        self.end_shows();
        self.cancel_all_page_bridge_work();
        self.clear_transient_files();
        self.cancel_all_page_resets();
        self.close_all_surfaces(CloseReason::AppClosed);
        if let Some(layer) = crate::feedback::feedback_layer() {
            layer.forget(&self.appid);
        }

        // Close UI window
        if !skip_hide {
            let _ = self
                .platform
                .hide_lxapp(self.appid.clone(), self.session.id);
        }

        // Collect current pages
        let pages = {
            let state = self.state.lock().unwrap();
            state
                .pages_by_id
                .lock()
                .unwrap()
                .values()
                .cloned()
                .collect::<Vec<_>>()
        };
        #[cfg(feature = "webview")]
        let page_webviews = pages
            .iter()
            .map(|page| (page.webtag(), page.webview(), page.view_create_in_flight()))
            .collect::<Vec<_>>();
        let page_instance_ids = pages
            .iter()
            .map(|page| page.instance_id_string())
            .collect::<Vec<_>>();

        // Break PageInstance <-> WebView links early and detach WebViews, then drop pages by clearing the map
        for page in pages {
            page.detach_webview();
        }
        if let Ok(mut state) = self.state.lock() {
            state.pages_by_id.lock().unwrap().clear();
            if let Ok(mut pins) = state.path_pins.lock() {
                pins.clear();
            }
            state.page_instance_runtime.lock().unwrap().clear();
            state.page_chrome_layouts.clear();
        }
        crate::host::page_state::clear_page_states(&page_instance_ids);
        #[cfg(feature = "webview")]
        for (webtag, webview, create_in_flight) in &page_webviews {
            match webview {
                Some(webview) => {
                    destroy_webview_if_matches(webtag, webview);
                }
                // Ends the pending create, whose setup task would otherwise hold the page and this app.
                None if *create_in_flight => {
                    lingxia_webview::runtime::destroy_current_webview(webtag);
                }
                None => {}
            }
        }
        self.clear_page_stack();
        crate::page::gpu_app_closed(&self.appid, self.session.id);
        // Terminate AppService (receiver handles its own state)
        let termination = self.executor.terminate_app_svc(self.clone_arc());
        self.lxapp_states.clear();
        crate::host::release_extension_states(&self.appid, self.session_id());
        self.open_settled();
        self.held_show().take();
        self.forget_launch();
        if self.current_open_region() == Some(LxAppOpenRegion::Sheet) {
            notify_sheet_closed(&self.appid, "programmatic");
        }
        self.clear_open_region();
        termination
    }

    pub fn shutdown(&self) -> Result<(), lingxia_error::Error> {
        self.shutdown_with_options(false)
    }

    fn _new(
        appid: String,
        runtime: Arc<Platform>,
        executor: Arc<LxAppWorkers>,
        release_type: Channel,
        app_session_class: AppSessionClass,
    ) -> Self {
        #[cfg(all(feature = "dev", feature = "js-appservice"))]
        plugin_page::OWNER.get_or_init(|| None);
        let session = LxAppSession::new();
        let bundle_source = match lxapp_bundle_source_for(&appid) {
            Some(LxAppBundleSource::BuiltinAssets) if release_type == Channel::Draft => {
                LxAppBundleSource::Installed
            }
            source => source.unwrap_or(LxAppBundleSource::Installed),
        };
        // A dev-sourced bundle is a draft: served live from a local `dist`
        // and never installed or OTA-updated. Derive the channel from the
        // source so update gating and scope keys stay consistent.
        let release_type = match bundle_source {
            LxAppBundleSource::DevPath { .. } => Channel::Draft,
            _ => release_type,
        };
        Self {
            appid,
            platform: runtime,
            lxapp_dir: PathBuf::new(),
            bundle_source,
            #[cfg(feature = "dev")]
            dev_content_root: Mutex::new(None),
            storage_file_path: PathBuf::new(),
            user_data_dir: PathBuf::new(),
            user_cache_dir: PathBuf::new(),
            temp_dir: PathBuf::new(),
            temp_cleanup_protection: None,
            usercache_cleanup_protection: None,
            fingermark: String::new(),
            is_home_lxapp: false,
            app_session_class,
            release_type,
            config: Mutex::new(LxAppConfig::default()),
            executor,
            host_permissions: permissions::HostPermissions::default(),
            home_update_check_dispatched: AtomicBool::new(false),
            app_launch_dispatched: AtomicBool::new(false),
            pending_restart_request: AtomicBool::new(false),
            shown: AtomicBool::new(true),
            show_turn: Mutex::new(()),
            returns_with_host: AtomicBool::new(false),
            open_shown: AtomicBool::new(false),
            show_due: AtomicBool::new(false),
            held_show: Mutex::new(None),
            page_show_due: AtomicBool::new(false),
            host_focus: page_instance_host::HostFocus::new(),
            hidden_since: Mutex::new(None),
            restart_closing_session: AtomicU64::new(0),
            logic_feature_snapshots: Mutex::new(Default::default()),
            session,
            logic_contexts: tokio::sync::watch::channel(0).0,
            logic_context: AtomicU64::new(0),
            logic_leases: Mutex::new(Default::default()),
            presented: AtomicBool::new(false),
            sheet_rising: tokio::sync::watch::channel(false).0,
            held_by_start_page: AtomicBool::new(false),
            windowless_start: AtomicU64::new(0),
            destroy_deferred: AtomicBool::new(false),
            install_confirmed: AtomicBool::new(false),
            launch_settled: tokio::sync::watch::channel(false).0,
            relaunch_epoch: AtomicU64::new(0),
            tab_warmups: AtomicU64::new(0),
            launch_gate: Default::default(),
            launch_wire: Mutex::new(None),
            on_open: Mutex::new(None),
            nav_current: Mutex::new(Default::default()),
            nav_queue: Arc::default(),
            admission: OnceLock::new(),
            state: Mutex::new(LxAppState::new()),
            presentation_open_lock: Mutex::new(()),
            opening_moved: tokio::sync::watch::channel(()).0,
            page_chrome_mutation_lock: tokio::sync::Mutex::new(()),
            self_weak: OnceLock::new(),
            resource_grants: OnceLock::new(),
            resource_grants_claimed: std::sync::atomic::AtomicBool::new(false),
            document_start_scripts: Mutex::new(Vec::new()),
            page_scripts: Mutex::new(Vec::new()),
            lxapp_states: Default::default(),
            #[cfg(feature = "testing")]
            test_values: Mutex::new(Vec::new()),
            locked_plugins: Mutex::new(std::collections::BTreeMap::new()),
            active_plugin_flow: Mutex::new(None),
            #[cfg(feature = "js-appservice")]
            native_plugin_flows: Mutex::new(std::collections::HashMap::new()),
            #[cfg(feature = "js-appservice")]
            native_plugin_opens: Default::default(),
            plugin_nav_currents: Mutex::new(std::collections::HashMap::new()),
        }
    }

    /// Create a new regular mini-app (not home app)
    pub(crate) fn new(
        appid: String,
        runtime: Arc<Platform>,
        executor: Arc<LxAppWorkers>,
        release_type: Channel,
    ) -> Result<Self, lingxia_error::Error> {
        let mut app = Self::_new(
            appid,
            runtime,
            executor,
            release_type,
            AppSessionClass::StandardApp,
        );
        app.setup_for_execution().inspect_err(|e| {
            if app.is_ota_managed() {
                UpdateManager::repair_on_next_open(
                    app.platform.clone(),
                    &app.appid,
                    app.release_type,
                );
            }
            error!("Setup failed: {}", e).with_appid(&app.appid);
        })?;
        Ok(app)
    }

    /// Create a new LxApp instance marked as the home lxapp
    fn new_as_home(
        appid: String,
        runtime: Arc<Platform>,
        executor: Arc<LxAppWorkers>,
        release_type: Channel,
    ) -> Result<Self, lingxia_error::Error> {
        let mut app = Self::_new(
            appid,
            runtime,
            executor,
            release_type,
            AppSessionClass::ControlApp,
        );

        // Mark as home lxapp
        app.is_home_lxapp = true;

        app.setup_for_execution().inspect_err(|e| {
            if app.is_ota_managed() {
                UpdateManager::repair_on_next_open(
                    app.platform.clone(),
                    &app.appid,
                    app.release_type,
                );
            }
            error!("Setup failed for home app: {}", e).with_appid(&app.appid);
        })?;
        app.state.lock().unwrap().startup_options.path = app.config().get_initial_route();
        Ok(app)
    }

    /// Create a host-bundled control surface. Unlike `new_as_home` the home flag
    /// stays false, so capsule close, LRU eviction, and the home OTA check all
    /// treat it as an ordinary guest.
    fn new_control_surface(
        appid: String,
        runtime: Arc<Platform>,
        executor: Arc<LxAppWorkers>,
        release_type: Channel,
    ) -> Result<Self, lingxia_error::Error> {
        let mut app = Self::_new(
            appid,
            runtime,
            executor,
            release_type,
            AppSessionClass::ControlSurface,
        );
        app.setup().inspect_err(|e| {
            error!("Setup failed for control surface: {}", e).with_appid(&app.appid);
        })?;
        Ok(app)
    }

    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn new_with_session_class_for_test(
        appid: String,
        runtime: Arc<Platform>,
        executor: Arc<LxAppWorkers>,
        class: AppSessionClass,
    ) -> Result<Self, lingxia_error::Error> {
        match class {
            AppSessionClass::StandardApp => Self::new(appid, runtime, executor, Channel::Release),
            AppSessionClass::ControlApp => {
                Self::new_as_home(appid, runtime, executor, crate::default_channel())
            }
            AppSessionClass::ControlSurface => {
                Self::new_control_surface(appid, runtime, executor, Channel::Release)
            }
        }
    }

    /// Approve public network and every privilege class, as home / default would.
    /// Test apps skip `setup`, so their grant would otherwise deny.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn approve_unrestricted_permissions_for_test(&mut self) {
        self.host_permissions =
            permissions::HostPermissions::start(&self.appid, self.release_type.into(), true);
    }

    /// Start as a guest app, not home; with no registry provider it holds no grant.
    #[cfg(test)]
    pub(crate) fn start_guest_permissions_for_test(&mut self) {
        self.host_permissions =
            permissions::HostPermissions::start(&self.appid, self.release_type.into(), false);
    }

    /// Apply `permissions` as the registry's grant for this instance.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn grant_permissions_for_test(
        &mut self,
        permissions: crate::provider::LxAppPermissions,
    ) {
        self.host_permissions = permissions::HostPermissions::granted(permissions);
    }

    /// Leave the grant pending, as a cold registry lookup does, and hand back
    /// the handle that lands it.
    #[cfg(all(test, not(windows)))]
    pub(crate) fn defer_permissions_for_test(&mut self) -> permissions::DeferredGrant {
        let (pending, resolver) = permissions::HostPermissions::deferred();
        self.host_permissions = pending;
        resolver
    }

    #[cfg(test)]
    pub(crate) fn resource_grants_sealed_for_test(&self) -> bool {
        self.resource_grants.get().is_some()
    }

    /// Initialize paths and directories for the lxapp
    fn initialize_paths(&mut self) -> Result<(), lingxia_error::Error> {
        // Load metadata if available to determine version and install path
        let meta = metadata::get(&self.appid, self.release_type).ok().flatten();
        self.fingermark = meta
            .as_ref()
            .map(|record| record.fingermark.clone())
            .unwrap_or_else(|| lxapp_fingermark(&self.appid, self.release_type));
        let dir_name = self.fingermark.clone();
        // Set up app directory (default path)
        let base_dir = self
            .platform
            .app_data_dir()
            .join(LINGXIA_DIR)
            .join(LXAPPS_DIR);
        self.lxapp_dir = base_dir.join(&dir_name);

        match &self.bundle_source {
            #[cfg(all(feature = "dev", feature = "js-appservice"))]
            LxAppBundleSource::PluginOwner(_) => {
                self.lxapp_dir = self
                    .platform
                    .app_data_dir()
                    .join(LINGXIA_DIR)
                    .join("builtin")
                    .join(&dir_name);
            }
            LxAppBundleSource::Installed => {
                if let Some(install_path) = meta
                    .as_ref()
                    .map(|record| record.install_path.trim())
                    .filter(|path| !path.is_empty())
                {
                    self.lxapp_dir = PathBuf::from(install_path);
                    if meta
                        .as_ref()
                        .is_some_and(metadata::LxAppRecord::quarantined)
                    {
                        return Err(crate::error::app_incompatible(
                            "failed release requires a newer repair package",
                        ));
                    }
                }
            }
            LxAppBundleSource::DevPath { root } => {
                info!("Using dev path for lxapp bundle: {}", root.display())
                    .with_appid(self.appid.clone());
                self.lxapp_dir = root.clone();
            }
            LxAppBundleSource::BuiltinAssets | LxAppBundleSource::Synthetic => {
                let usable_install = meta.as_ref().and_then(|record| {
                    let path = record.install_path.trim();
                    if path.is_empty() {
                        return None;
                    }
                    let dir = PathBuf::from(path);
                    dir.join("lxapp.json").is_file().then_some(dir)
                });
                // A catalog install must not stay pinned to bundled assets just
                // because a prior lookup registered the appid as builtin.
                if matches!(self.bundle_source, LxAppBundleSource::BuiltinAssets)
                    && !bundled_lxapp_asset_available(&self.appid)
                    && let Some(install_path) = usable_install
                {
                    self.bundle_source = LxAppBundleSource::Installed;
                    self.lxapp_dir = install_path;
                } else {
                    self.lxapp_dir = self
                        .platform
                        .app_data_dir()
                        .join(LINGXIA_DIR)
                        .join("builtin")
                        .join(&dir_name);
                }
            }
        }

        // A host test run may have pointed this app's data at an isolated
        // profile. The app itself cannot tell: only the roots move.
        let profile = data_profile::paths_for(&self.appid);

        // Compute storage file path: <data>/lingxia/storage/<fingermark>.redb
        self.storage_file_path = match &profile {
            Some(profile) => profile.storage_file.clone(),
            None => self
                .platform
                .app_data_dir()
                .join(LINGXIA_DIR)
                .join(STORAGE_DIR)
                .join(format!("{}.redb", self.fingermark)),
        };

        // Set up userdata directory
        let userdata_base_dir = self
            .platform
            .app_data_dir()
            .join(LINGXIA_DIR)
            .join(USER_DATA_DIR);

        self.user_data_dir = match &profile {
            Some(profile) => profile.user_data.clone(),
            None => userdata_base_dir.join(&dir_name),
        };
        if !self.user_data_dir.exists() {
            std::fs::create_dir_all(&self.user_data_dir).map_err(|e| {
                lingxia_error::Error::io(format!("Failed to create user data directory: {}", e))
            })?;
        }

        // Set up LingXia-managed user cache directory. This is intentionally under app data,
        // not the OS cache directory, because LingXia owns usercache cleanup policy.
        let cache_base_dir = self
            .platform
            .app_data_dir()
            .join(LINGXIA_DIR)
            .join(USER_CACHE_DIR);

        self.user_cache_dir = match &profile {
            Some(profile) => profile.user_cache.clone(),
            None => cache_base_dir.join(&dir_name),
        };
        // Claim before creating the directory, under the same lock as cleanup.
        self.usercache_cleanup_protection = Some(crate::cache::protect_from_cleanup([self
            .user_cache_dir
            .clone()]));
        if !self.user_cache_dir.exists() {
            std::fs::create_dir_all(&self.user_cache_dir).map_err(|e| {
                lingxia_error::Error::io(format!("Failed to create cache directory: {}", e))
            })?;
        }

        let temp_base_dir = match &profile {
            Some(profile) => profile.temp_base.clone(),
            None => self
                .platform
                .app_cache_dir()
                .join(LINGXIA_DIR)
                .join(LXAPPS_DIR)
                .join(TEMP_DIR)
                .join(&dir_name),
        };
        let _ = std::fs::create_dir_all(&temp_base_dir);
        let session_dir = session_temp_dir_name(self.session_id());
        if let Ok(entries) = std::fs::read_dir(&temp_base_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let stale = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name != session_dir);
                if stale && path.is_dir() && !crate::cache::is_protected_from_cleanup(&path) {
                    let _ = std::fs::remove_dir_all(path);
                }
            }
        }
        self.temp_dir = temp_base_dir.join(&session_dir);
        self.temp_cleanup_protection =
            Some(crate::cache::protect_from_cleanup([self.temp_dir.clone()]));
        if !self.temp_dir.exists() {
            std::fs::create_dir_all(&self.temp_dir).map_err(|e| {
                lingxia_error::Error::io(format!("Failed to create temp directory: {}", e))
            })?;
        }

        Ok(())
    }

    /// Load and parse lxapp.json configuration
    pub fn load_config(&mut self) -> Result<(), lingxia_error::Error> {
        #[cfg(all(feature = "dev", feature = "js-appservice"))]
        if let LxAppBundleSource::PluginOwner(plugin) = &self.bundle_source {
            // A disk manifest requires at least one page of its own.
            let mut config = self.config();
            config.appId = self.appid.clone();
            config
                .plugins
                .insert(plugin.lx_plugin_id.clone(), plugin.clone());
            self.shown.store(false, Ordering::SeqCst);
            config.update.prompt = false;
            return Ok(());
        }
        self.apply_lxapp_json(true)
    }

    /// Re-read `lxapp.json` from the live bundle. Dev reload uses this so
    /// `pages` / `tabBar` edits apply without a new `lingxia dev` session.
    pub(crate) fn reload_manifest(&self) -> Result<(), lingxia_error::Error> {
        if is_registered_owner(&self.appid)
            || matches!(self.bundle_source, LxAppBundleSource::Synthetic)
        {
            return Ok(());
        }
        self.apply_lxapp_json(false)
    }

    fn apply_lxapp_json(&self, first_load: bool) -> Result<(), lingxia_error::Error> {
        let bundle_dir = self
            .synced_dev_root()
            .unwrap_or_else(|| self.lxapp_dir.clone());
        let lxapp_json_path = bundle_dir.join("lxapp.json");
        info!(
            " [{}] Loading lxapp.json from: {}",
            self.appid,
            lxapp_json_path.display()
        );

        let app_json = self.read_json("lxapp.json")?;
        // An installed package from a line that wrote fields this runtime refuses: only
        // republishing it fixes that, so the caller can say so instead of "unavailable".
        let config = LxAppConfig::from_value(app_json)
            .map_err(|e| crate::error::app_incompatible(format!("lxapp.json: {}", e)))?;

        if !config.appId.is_empty() && config.appId != self.appid {
            return Err(lingxia_error::Error::invalid_data(format!(
                "lxapp.json appId '{}' does not match the host-selected application '{}'",
                config.appId, self.appid
            )));
        }

        config.ensure_runtime_satisfies(&self.appid, crate::SDK_RUNTIME_VERSION)?;
        config.ensure_extensions_linked(&self.appid)?;
        if matches!(self.bundle_source, LxAppBundleSource::Installed) {
            crate::preflight::directory(
                &bundle_dir,
                config.renderer,
                &config.pages,
                config.logic_entry().is_some(),
            )?;
        } else if matches!(self.bundle_source, LxAppBundleSource::BuiltinAssets) {
            crate::preflight::assets(
                &self.platform,
                &self.appid,
                config.renderer,
                &config.pages,
                config.logic_entry().is_some(),
            )?;
        }

        let mut tabbar = config
            .tabBar
            .as_ref()
            // A bundled lxapp is read in place, so its icons are copied out where a host can open them.
            .map(|tabbar| {
                tabbar.with_icon_files(&|path| {
                    self.resolve_accessible_path(path)
                        .unwrap_or_else(|error| {
                            warn!("Tab icon {path} unavailable: {error}")
                                .with_appid(self.appid.clone());
                            bundle_dir.join(path)
                        })
                        .to_string_lossy()
                        .into_owned()
                })
            });
        if !first_load && let Some(tabbar) = tabbar.as_mut() {
            // `with_icon_files` always starts at Home. In-place reload
            // keeps the current page, so re-select that tab (or clear if the
            // page is no longer in the bar).
            let previous = self.get_tabbar();
            if let Some(path) = self.peek_current_page_path() {
                if let Some(index) = tabbar.find_index_by_path(&path) {
                    tabbar.set_selected_index(index);
                } else {
                    tabbar.clear_selected_index();
                }
            } else if let Some(previous) = previous.as_ref() {
                if previous.selected_index < 0 {
                    tabbar.clear_selected_index();
                } else {
                    tabbar.set_selected_index(previous.selected_index);
                }
            }
        }
        let preference = config.appearance;
        let resolved = page_chrome::resolve_appearance(preference);
        *self
            .config
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = config;
        self.forget_catalogues();
        if let Some(tabbar) = tabbar.as_mut() {
            tabbar.bind_text(|text| self.bind_text(text));
        }

        {
            let mut state = self.state.lock().unwrap();
            state.tabbar = tabbar;
            #[cfg(feature = "dev")]
            {
                state.dev_theme_pack = None;
            }
            state.theme_looks = None;
            if first_load {
                state.appearance = LxAppAppearanceState {
                    preference,
                    resolved,
                    revision: 0,
                };
            } else {
                state.appearance.preference = preference;
                state.appearance.resolved = resolved;
            }
        }
        self.platform
            .apply_lxapp_appearance(&self.appid, resolved.is_dark())?;
        if first_load {
            self.document_start_scripts.lock().unwrap().push(Arc::from(
                page_chrome::bootstrap_script(&EffectivePageChromeLayout::default(), resolved),
            ));
        }
        Ok(())
    }

    /// Re-read each live page's config so its navigation bar and the rest of the
    /// native chrome follow a reload.
    fn refresh_live_page_config(&self) {
        for page in self.live_page_instances() {
            page.apply_reloaded_page_json(self);
        }
    }

    /// Initialize paths and load configuration
    fn setup_for_execution(&mut self) -> Result<(), lingxia_error::Error> {
        if let Err(error) = self.setup() {
            // Only a package-format refusal is attributable to the release.
            // Storage, dependency and host capability errors can clear on retry.
            if crate::error::is_app_incompatible(&error)
                && let Err(recovery) = metadata::before_execution(self, false)
            {
                warn!("Failed to record setup failure: {}", recovery).with_appid(&self.appid);
            }
            return Err(error);
        }
        metadata::before_execution(self, true)
    }

    fn setup(&mut self) -> Result<(), lingxia_error::Error> {
        self.initialize_paths()?;
        if matches!(self.bundle_source, LxAppBundleSource::Synthetic) {
            // No `lxapp.json` to read. The default `LxAppConfig.logic = None` resolves to
            // `Some("logic.js")` (documented default for normal lxapps); force it off so
            // `logic_enabled()` / `logic_entry_source` don't spin up JS workers we have
            // no source for.
            self.config().logic = Some(LxAppLogicEntry::Enabled(false));
        } else {
            self.load_config()?;
            #[cfg(all(feature = "dev", feature = "js-appservice"))]
            if self.is_home_lxapp {
                plugin_page::resolve_owner(self);
            }
            let declared_plugins = self.config().plugins.clone();
            let snapshot = if matches!(self.bundle_source, LxAppBundleSource::Installed) {
                let record = metadata::get(&self.appid, self.release_type)?;
                crate::plugin::snapshot::open(
                    &self.lxapp_dir,
                    &self.config(),
                    record.as_ref().and_then(|r| r.snapshot.as_ref()),
                )?
            } else if matches!(self.bundle_source, LxAppBundleSource::BuiltinAssets)
                && !declared_plugins.is_empty()
            {
                crate::plugin::snapshot::open_assets(
                    &self.platform,
                    &self.appid,
                    self.release_type,
                    &self.config(),
                )?
            } else {
                None
            };
            let locked = match snapshot {
                Some(locked) => locked,
                None => crate::plugin::apply_pending_and_lock_plugins(
                    &self.platform,
                    &self.appid,
                    &self.fingermark,
                    &declared_plugins,
                )?,
            };
            *self
                .locked_plugins
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = locked;
            self.host_permissions = permissions::HostPermissions::start(
                &self.appid,
                self.release_type.into(),
                self.is_home_lxapp && !is_runner(),
            );
        }
        Ok(())
    }

    /// Get the current installed version of this app variant from storage
    pub fn current_version(&self) -> String {
        // A host-bundled lxapp runs from assets without an install record; its
        // loaded lxapp.json is the version update checks must compare against.
        metadata::get(&self.appid, self.release_type)
            .ok()
            .flatten()
            .map(|record| record.version_string())
            .filter(|version| !version.is_empty())
            .or_else(|| {
                let version = self.config().version.trim().to_string();
                (!version.is_empty()).then_some(version)
            })
            .unwrap_or_else(|| DEFAULT_VERSION.to_string())
    }

    pub fn logic_enabled(&self) -> bool {
        self.config().logic_entry().is_some()
    }

    #[cfg(feature = "js-appservice")]
    pub async fn logic_entry_source(&self, ctx: &JSContext) -> JSResult<Option<Source>> {
        let Some(entry) = self.config().logic_entry() else {
            return Ok(None);
        };
        if Path::new(&entry).extension().and_then(|ext| ext.to_str()) != Some("js") {
            return Err(HostError::new(
                rong::error::E_NOT_SUPPORTED,
                format!("lxapp logic entry must be a .js file: {}", entry),
            )
            .into());
        }

        if let Some(root) = self.synced_dev_root() {
            let source_path = root.join(&entry);
            return Source::from_path(ctx, &source_path).await.map(Some);
        }

        match &self.bundle_source {
            LxAppBundleSource::Installed | LxAppBundleSource::DevPath { .. } => {
                let source_path = self.lxapp_dir.join(&entry);
                Source::from_path(ctx, &source_path).await.map(Some)
            }
            #[cfg(feature = "dev")]
            LxAppBundleSource::PluginOwner(_) => Ok(Some(
                Source::from_bytes("__registerApp({});").with_name(entry),
            )),
            LxAppBundleSource::Synthetic => unreachable!(
                "synthetic lxapp {} forces logic=false at setup(); logic_entry() must be None",
                self.appid
            ),
            LxAppBundleSource::BuiltinAssets => {
                let asset_path = format!(
                    "{}/{}",
                    self.appid.trim_end_matches('/'),
                    entry.trim_start_matches('/')
                );
                let mut reader = self.platform.read_asset(&asset_path).map_err(|err| {
                    HostError::new(
                        rong::error::E_NOT_FOUND,
                        format!("builtin lxapp logic not found: {} ({})", asset_path, err),
                    )
                })?;
                let mut data = Vec::new();
                reader.read_to_end(&mut data).map_err(|err| {
                    HostError::new(
                        rong::error::E_IO,
                        format!(
                            "failed to read builtin lxapp logic: {} ({})",
                            asset_path, err
                        ),
                    )
                })?;
                Ok(Some(Source::from_bytes(data).with_name(asset_path)))
            }
        }
    }

    /// The orientation with no page in view: the app's default.
    pub fn get_app_orientation(&self) -> OrientationConfig {
        OrientationConfig::default()
    }

    /// Resolved orientation for a page, in the order [`resolve_orientation`] states.
    /// Locks are read from the topmost instance of `path`, so a page open twice keeps each instance's own.
    pub fn get_page_orientation(&self, path: &str) -> OrientationConfig {
        let page = self.get_page(path);
        resolve_orientation(
            page.as_ref()
                .and_then(|page| page.presentation_orientation()),
            page.as_ref().and_then(|page| page.orientation_lock()),
            page.and_then(|page| page.get_orientation_override())
                .unwrap_or_default(),
            OrientationConfig::default(),
        )
    }

    pub(crate) fn read_gpu_module(&self, path: &str) -> Result<String, lingxia_error::Error> {
        if let Some((plugin_id, rel_path)) = crate::plugin::parse_plugin_page_path(path) {
            if !self.is_plugin_id_declared(&plugin_id) {
                return Err(lingxia_error::Error::not_found(format!(
                    "plugin '{plugin_id}' is not declared in lxapp.json"
                )));
            }
            let locked = self.locked_plugin(&plugin_id).ok_or_else(|| {
                lingxia_error::Error::not_found(format!("GPU plugin not loaded: {plugin_id}"))
            })?;
            let listed = locked.manifest.renderer == crate::PageRenderer::Gpu
                && locked
                    .manifest
                    .pages
                    .iter()
                    .any(|entry| entry.path == rel_path);
            if !listed {
                return Err(lingxia_error::Error::not_found(format!(
                    "GPU module is not in the plugin page catalog: {path}"
                )));
            }
            return String::from_utf8(self.read_bytes(path)?).map_err(|_| {
                lingxia_error::Error::internal(format!("GPU module is not UTF-8: {path}"))
            });
        }
        // A GPU lxapp's catalog routes are the only modules that render natively.
        let config = self.config();
        let listed = config.renderer == crate::PageRenderer::Gpu
            && config.pages.iter().any(|entry| entry.path == path);
        drop(config);
        if !listed {
            return Err(lingxia_error::Error::not_found(format!(
                "GPU module is not in the page catalog: {path}"
            )));
        }
        String::from_utf8(self.read_bytes(path)?)
            .map_err(|_| lingxia_error::Error::internal(format!("GPU module is not UTF-8: {path}")))
    }

    /// Reads a shared View chunk or per-language catalogue (`_view/<id>.js` or `_view/<id>/<lang>.js`)
    /// through the same managed/integrity-verified resource source as page modules.
    pub(crate) fn read_gpu_chunk(&self, path: &str) -> Result<String, lingxia_error::Error> {
        if !path.starts_with("_view/")
            || !path.ends_with(".js")
            || path.contains("..")
            || path.contains('\\')
            || path.contains('\0')
        {
            return Err(lingxia_error::Error::invalid_arg(format!(
                "invalid GPU chunk path: {path}"
            )));
        }
        String::from_utf8(self.read_bytes(path)?)
            .map_err(|_| lingxia_error::Error::internal(format!("GPU chunk is not UTF-8: {path}")))
    }

    pub(crate) fn read_plugin_gpu_chunk(
        &self,
        plugin_id: &str,
        path: &str,
    ) -> Result<String, lingxia_error::Error> {
        if !path.starts_with("_view/")
            || !path.ends_with(".js")
            || path.contains("..")
            || path.contains('\\')
            || path.contains('\0')
        {
            return Err(lingxia_error::Error::invalid_arg(format!(
                "invalid GPU chunk path: {path}"
            )));
        }
        let internal = crate::plugin::build_plugin_page_path(plugin_id, path);
        String::from_utf8(self.read_bytes(&internal)?).map_err(|_| {
            lingxia_error::Error::internal(format!("GPU chunk is not UTF-8: {internal}"))
        })
    }

    /// The theme this lxapp renders with: its own `theme.json`, else the host's theme. An
    /// lxapp's own theme was completed from the LingXia default, and takes only fonts from the
    /// host's. A font still to be copied is left out, and pushed later.
    pub fn worn(&self) -> Option<lingxia_theme::Worn> {
        theme_fonts::now(&self.platform, self.worn_theme(None))
    }

    /// The theme of a page of `plugin`, or of this lxapp: [`theme_fonts::wear`].
    fn worn_theme(
        &self,
        plugin: Option<&str>,
    ) -> (Option<lingxia_theme::Worn>, Vec<theme_fonts::Missing>) {
        let of_plugin = plugin.and_then(|id| {
            let theme = self.read_own_plugin_theme_pack(id)?;
            let dir = self.locked_plugin(id)?.dir;
            let built = !matches!(
                self.bundle_source,
                LxAppBundleSource::Installed | LxAppBundleSource::BuiltinAssets
            ) || self.synced_dev_root().is_some();
            Some((theme, theme_fonts::Shelf::folder("plugin", id, &dir, built)))
        });
        let own = of_plugin.or_else(|| Some((self.read_theme_pack()?, self.font_shelf())));
        theme_fonts::wear(&self.platform, own)
    }

    fn font_shelf(&self) -> theme_fonts::Shelf {
        let folder = |dir: &Path, built| theme_fonts::Shelf::folder("app", &self.appid, dir, built);
        match (self.synced_dev_root(), &self.bundle_source) {
            (Some(root), _) => folder(&root, true),
            (None, LxAppBundleSource::BuiltinAssets) => theme_fonts::Shelf::packaged(&self.appid),
            (None, LxAppBundleSource::DevPath { .. }) => folder(&self.lxapp_dir, true),
            (None, _) => folder(&self.lxapp_dir, false),
        }
    }

    /// Waits until the fonts a page of `plugin`, or of this lxapp, draws in are on this device.
    pub(crate) async fn fonts_ready(&self, plugin: Option<&str>) {
        let (_, missing) = self.worn_theme(plugin);
        if missing.is_empty() {
            return;
        }
        let platform = self.platform.clone();
        let copied = rong_rt::RongExecutor::global()
            .spawn_blocking(move || theme_fonts::copy(&platform, &missing))
            .await;
        if let Err(error) = copied {
            warn!("theme fonts: {error}").with_appid(self.appid.clone());
        }
    }

    /// Copies this lxapp's fonts now, so a pushed theme is drawn in them at once.
    #[cfg(feature = "dev")]
    fn copy_fonts(&self) {
        let (_, missing) = self.worn_theme(None);
        theme_fonts::copy(&self.platform, &missing);
    }

    /// The theme the lxapp bundles (`theme.json`, completed by `lingxia build`), or a live dev push.
    fn read_theme_pack(&self) -> Option<String> {
        #[cfg(feature = "dev")]
        if let Some(pack) = self.state.lock().unwrap().dev_theme_pack.clone() {
            return Some(pack);
        }
        const LIMIT: usize = 64 * 1024;
        let bytes = self.read_bytes("theme.json").ok()?;
        if bytes.len() > LIMIT {
            warn!("theme.json is over {LIMIT} bytes; the default theme applies")
                .with_appid(self.appid.clone());
            return None;
        }
        String::from_utf8(bytes).ok().map(lingxia_theme::lxapp_pack)
    }

    /// The plugin's own bundled `theme.json`, if it declares one.
    pub(crate) fn read_own_plugin_theme_pack(&self, plugin_id: &str) -> Option<String> {
        const LIMIT: usize = 64 * 1024;
        let internal = crate::plugin::build_plugin_page_path(plugin_id, "theme.json");
        let bytes = self.read_bytes(&internal).ok()?;
        if bytes.len() <= LIMIT {
            return String::from_utf8(bytes).ok().map(lingxia_theme::lxapp_pack);
        }
        warn!(
            "{} is over {LIMIT} bytes; falling back to host theme",
            internal
        )
        .with_appid(self.appid.clone());
        None
    }

    /// [`Self::worn`] for a page of a plugin.
    pub(crate) fn worn_by_plugin(&self, plugin_id: &str) -> Option<lingxia_theme::Worn> {
        theme_fonts::now(&self.platform, self.worn_theme(Some(plugin_id)))
    }

    pub(crate) fn read_plugin_gpu_image(
        &self,
        plugin_id: &str,
        source: &str,
    ) -> Result<Vec<u8>, lingxia_error::Error> {
        self.read_plugin_gpu_file(plugin_id, source, GpuFile::Image)
    }

    pub(crate) fn read_plugin_gpu_file(
        &self,
        plugin_id: &str,
        source: &str,
        kind: GpuFile,
    ) -> Result<Vec<u8>, lingxia_error::Error> {
        if source.is_empty()
            || source.len() > crate::page::view_limits::SOURCE_BYTES
            || source.contains('\0')
            || (!source.starts_with("lx://")
                && (source.starts_with('/')
                    || source.contains(':')
                    || uri::has_invalid_segment(source)))
        {
            return Err(lingxia_error::Error::invalid_arg(format!(
                "{} source must be a package path or managed lx:// URI",
                kind.name()
            )));
        }
        let path = self.resolve_plugin_accessible_path(plugin_id, source)?;
        let file =
            fs::File::open(path).map_err(|e| lingxia_error::Error::not_found(e.to_string()))?;
        read_bounded(file.metadata().ok().map(|m| m.len()), file, kind)
    }

    pub(crate) fn read_gpu_image(&self, source: &str) -> Result<Vec<u8>, lingxia_error::Error> {
        self.read_gpu_file(source, GpuFile::Image)
    }

    pub(crate) fn read_gpu_file(
        &self,
        source: &str,
        kind: GpuFile,
    ) -> Result<Vec<u8>, lingxia_error::Error> {
        if source.is_empty()
            || source.len() > crate::page::view_limits::SOURCE_BYTES
            || source.contains('\0')
            || (!source.starts_with("lx://")
                && (source.starts_with('/')
                    || source.contains(':')
                    || uri::has_invalid_segment(source)))
        {
            return Err(lingxia_error::Error::invalid_arg(format!(
                "{} source must be a package path or managed lx:// URI",
                kind.name()
            )));
        }
        if !source.starts_with("lx://")
            && matches!(self.bundle_source, LxAppBundleSource::BuiltinAssets)
        {
            let asset = self
                .platform
                .read_asset(&format!("{}/{}", self.appid, source))
                .map_err(|e| lingxia_error::Error::not_found(e.to_string()))?;
            return read_bounded(None, asset, kind);
        }
        let path = self.resolve_accessible_path(source)?;
        let file =
            fs::File::open(path).map_err(|e| lingxia_error::Error::not_found(e.to_string()))?;
        read_bounded(file.metadata().ok().map(|m| m.len()), file, kind)
    }

    // Reads binary data from the specified relative path
    fn read_bytes(&self, relative_path: &str) -> Result<Vec<u8>, lingxia_error::Error> {
        if matches!(self.bundle_source, LxAppBundleSource::Synthetic) {
            return Err(lingxia_error::Error::not_found(format!(
                "{relative_path}: synthetic lxapp host {} has no on-disk content",
                self.appid
            )));
        }
        if let Some((plugin_id, rel_path)) = crate::plugin::parse_plugin_page_path(relative_path) {
            if !self.is_plugin_id_declared(&plugin_id) {
                return Err(lingxia_error::Error::not_found(format!(
                    "plugin '{plugin_id}' is not declared in lxapp.json"
                )));
            }
            let locked = self.locked_plugin(&plugin_id).ok_or_else(|| {
                lingxia_error::Error::not_found(format!("Plugin not loaded: {plugin_id}"))
            })?;
            let file_path =
                crate::plugin::canonical_plugin_resource_path(&locked.dir, &rel_path)
                    .ok_or_else(|| lingxia_error::Error::not_found(relative_path.to_string()))?;
            return fs::read(&file_path).map_err(|e| {
                lingxia_error::Error::not_found(format!(
                    "{}:{} (resolved: {})",
                    relative_path,
                    e,
                    file_path.display()
                ))
            });
        }

        if is_registered_owner(&self.appid) {
            return Err(lingxia_error::Error::not_found(relative_path.to_string()));
        }
        let file_path = {
            if let Some(root) = self.synced_dev_root() {
                let file_path = root.join(relative_path);
                return fs::read(&file_path).map_err(|e| {
                    lingxia_error::Error::not_found(format!(
                        "{}:{} (resolved: {})",
                        relative_path,
                        e,
                        file_path.display()
                    ))
                });
            }
            if matches!(self.bundle_source, LxAppBundleSource::BuiltinAssets) {
                let asset_path = format!(
                    "{}/{}",
                    self.appid.trim_end_matches('/'),
                    relative_path.trim_start_matches('/')
                );
                let mut reader = self.platform.read_asset(&asset_path).map_err(|e| {
                    lingxia_error::Error::not_found(format!(
                        "{relative_path}:{e} (asset: {asset_path})"
                    ))
                })?;
                let mut data = Vec::new();
                reader.read_to_end(&mut data).map_err(|e| {
                    lingxia_error::Error::not_found(format!(
                        "{relative_path}:{e} (asset: {asset_path})"
                    ))
                })?;
                return Ok(data);
            }
            self.lxapp_dir.join(relative_path)
        };

        // Try to read from the filesystem
        fs::read(&file_path).map_err(|e| {
            lingxia_error::Error::not_found(format!(
                "{}:{} (resolved: {})",
                relative_path,
                e,
                file_path.display()
            ))
        })
    }

    /// Resolve an "allowed" lxapp path (package dir, user data, user cache) to a physical path.
    ///
    /// Installed resources use logical mapping and prefix validation. Built-in package
    /// resources are materialized into the app cache for native filesystem consumers.
    /// A remote picture a host-drawn media preview shows, through the host HTTP store under
    /// this app's network policy and partition, as one of its GPU pages' images is.
    pub async fn load_preview_image(
        self: &Arc<Self>,
        url: &str,
    ) -> Result<Vec<u8>, lingxia_error::Error> {
        crate::network_access::check_url_policy(self, url).map_err(|error| {
            lingxia_error::Error::invalid_arg(format!(
                "image URL is not allowed: {}",
                error.message()
            ))
        })?;
        let mut request = lingxia_transfer::store::FetchRequest::new(url, self.appid.clone());
        request.max_bytes = GpuFile::Image.limit();
        request.timeout = std::time::Duration::from_secs(30);
        // The guard refuses plain http outside a dev session, as for every request.
        request.allow_http = true;
        request.stale_on_error = true;
        request.guard = Some(crate::network_access::guard(self.clone()));
        let store = lingxia_transfer::store::shared()
            .ok_or_else(|| lingxia_error::Error::internal("HTTP store unavailable"))?;
        let mut body = Vec::new();
        store
            .fetch_into(request, &mut body)
            .await
            .map_err(crate::page::store_error)?;
        Ok(body)
    }

    /// The URL a player opens for a local file.
    pub fn file_url(path: &Path) -> String {
        crate::page::file_url(path)
    }

    pub fn resolve_accessible_path(&self, path: &str) -> Result<PathBuf, lingxia_error::Error> {
        let path = path.trim();
        if path.is_empty() {
            return Err(lingxia_error::Error::invalid_arg("empty path"));
        }

        // 1. Handle lx:// URIs (Internal helper already does logical joining and ".." check)
        if path.starts_with("lx://") {
            let lx_uri = uri::LxUri::from_str(path)
                .map_err(|e| lingxia_error::Error::invalid_arg(format!("invalid lx uri: {}", e)))?;
            return self.resolve_lx_path_uri(&lx_uri);
        }

        let path_ref = Path::new(path);

        // 2. A network URL is the one wrong answer worth naming. It trips the
        // traversal rule below purely because it contains a colon, and being
        // told a URL is directory traversal sends the caller hunting for a path
        // bug that is not there. Native chrome cannot fetch, so the remedy is
        // always the same and belongs in the message.
        if let Some(scheme) = uri::network_scheme(path) {
            return Err(lingxia_error::Error::invalid_arg(format!(
                "{scheme} URLs are not supported here: download the file first \
                 (for example with lx.network.download) and pass the returned lx:// path"
            )));
        }

        // 3. Prevent traversal for relative logical paths on every platform,
        // and catch native parent components in absolute chooser paths.
        if path_ref
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
            || (!path_ref.is_absolute() && !path_ref.has_root() && uri::has_invalid_segment(path))
        {
            return Err(lingxia_error::Error::invalid_arg(
                "directory traversal not allowed",
            ));
        }

        // 4. Handle Relative path: search in order user data -> user cache -> package
        if !path_ref.is_absolute() && !path_ref.has_root() && !path.contains(':') {
            let rel = path.trim_start_matches('/');

            // In a simple logical resolve, we prioritize user data for relative paths
            // or we could stick to a specific root. Here we check existence only for
            // relative path "discovery" if we want to maintain the old search behavior,
            // otherwise we default to a specific root.

            // To keep it simple and predictable for "creation", relative paths
            // without lx:// prefix are resolved against the app bundle root by default.
            if let Some(root) = self.synced_dev_root() {
                return Ok(root.join(rel));
            }
            if matches!(self.bundle_source, LxAppBundleSource::BuiltinAssets) {
                return self.materialize_builtin_resource(rel);
            }
            return Ok(self.lxapp_dir.join(rel));
        }

        if let Some(root) = self.synced_dev_root()
            && path_ref.starts_with(&root)
        {
            return Ok(path_ref.to_path_buf());
        }

        // 5. Handle Absolute paths: Must start with one of the trusted roots.
        //
        // On Apple platforms, the same sandbox path may appear with different
        // spellings (for example `/var/...` vs `/private/var/...`). When the
        // target exists, compare canonicalized paths as well so chooser-returned
        // absolute paths remain accessible.
        let trusted_roots = [
            (&self.lxapp_dir, "app bundle"),
            (&self.user_data_dir, "user data"),
            (&self.user_cache_dir, "user cache"),
            (&self.temp_dir, "temp"),
        ];

        let resolved_target = std::fs::canonicalize(path_ref).ok();

        for (root, _name) in trusted_roots {
            if root.as_os_str().is_empty() {
                continue;
            }
            if path_ref.starts_with(root) {
                if let Some(target) = resolved_target.as_ref()
                    && let Ok(canonical_root) = std::fs::canonicalize(root)
                {
                    if target.starts_with(&canonical_root) {
                        return Ok(target.to_path_buf());
                    }
                    continue;
                }
                return Ok(path_ref.to_path_buf());
            }
            if let (Some(target), Ok(canonical_root)) =
                (resolved_target.as_ref(), std::fs::canonicalize(root))
                && target.starts_with(&canonical_root)
            {
                return Ok(target.to_path_buf());
            }
        }

        // A path outside every root is the caller's mistake, not a missing file.
        Err(lingxia_error::Error::invalid_arg(format!(
            "Access denied: {}",
            path
        )))
    }

    fn materialize_builtin_resource(
        &self,
        relative: &str,
    ) -> Result<PathBuf, lingxia_error::Error> {
        let data = self.read_bytes(relative)?;
        let destination = self.user_cache_dir.join("native-resources").join(relative);
        let parent = destination.parent().ok_or_else(|| {
            lingxia_error::Error::invalid_arg(format!(
                "native resource has no parent: {}",
                destination.display()
            ))
        })?;
        fs::create_dir_all(parent).map_err(|err| {
            lingxia_error::Error::io(format!("failed to create {}: {err}", parent.display()))
        })?;
        fs::write(&destination, data).map_err(|err| {
            lingxia_error::Error::io(format!("failed to write {}: {err}", destination.display()))
        })?;
        Ok(destination)
    }

    pub fn to_uri(&self, path: &Path) -> Option<uri::LxUri> {
        if !self.temp_dir.as_os_str().is_empty() && path.starts_with(&self.temp_dir) {
            return self.register_temp_file(path).ok();
        }
        uri::try_convert_path_to_uri(path, self)
    }

    fn resolve_lx_path_uri(&self, lx_uri: &uri::LxUri) -> Result<PathBuf, lingxia_error::Error> {
        let uri = HttpUri::from_str(lx_uri.as_str())
            .map_err(|_| lingxia_error::Error::invalid_arg("invalid lx uri"))?;

        if uri.scheme_str() != Some(uri::LX_SCHEME) {
            return Err(lingxia_error::Error::invalid_arg("invalid lx uri scheme"));
        }

        match uri.host() {
            Some(uri::HOST_TEMP) => {
                if uri.query().is_some() {
                    return Err(lingxia_error::Error::not_found(lx_uri.as_str().to_string()));
                }
                let raw = uri.path().trim_matches('/');
                let (token, relative) = match raw.split_once('/') {
                    Some((token, relative)) => (token, Some(relative)),
                    None => (raw, None),
                };
                if token.is_empty() || token.contains('\\') {
                    return Err(lingxia_error::Error::not_found(lx_uri.as_str().to_string()));
                }
                let (root, kind) = self.resolve_transient_grant(token).ok_or_else(|| {
                    lingxia_error::Error::not_found(format!(
                        "temporary file grant not found: {}",
                        lx_uri.as_str()
                    ))
                })?;
                match (relative, kind) {
                    (None, _) => Ok(root),
                    // Only a picked directory has children; a file grant stays one token.
                    (Some(relative), TransientPathKind::Directory) => {
                        resolve_transient_directory_child(&root, &uri::decode_lx_path(relative))
                    }
                    (Some(_), TransientPathKind::File) => {
                        Err(lingxia_error::Error::not_found(lx_uri.as_str().to_string()))
                    }
                }
            }
            Some(uri::HOST_USER_CACHE) | Some(uri::HOST_USER_DATA) => {
                let base_dir = match uri.host() {
                    Some(uri::HOST_USER_CACHE) => &self.user_cache_dir,
                    Some(uri::HOST_USER_DATA) => &self.user_data_dir,
                    _ => unreachable!(),
                };

                let decoded_path = uri::decode_lx_path(uri.path());
                let rel = decoded_path.trim_matches('/');
                if rel.is_empty() {
                    return Ok(base_dir.clone());
                }
                if uri::has_invalid_segment(rel) || rel.contains(':') || rel.contains('\\') {
                    return Err(lingxia_error::Error::not_found(lx_uri.as_str().to_string()));
                }

                Ok(base_dir.join(rel))
            }
            Some(uri::HOST_LXAPP) => {
                let decoded_path = uri::decode_lx_path(uri.path());
                let raw = decoded_path.trim_start_matches('/');
                let (appid, rest) = raw
                    .split_once('/')
                    .ok_or_else(|| lingxia_error::Error::not_found(lx_uri.as_str().to_string()))?;
                if appid != self.appid.as_str() {
                    return Err(lingxia_error::Error::not_found(lx_uri.as_str().to_string()));
                }

                let rel = rest.trim_matches('/');
                if rel.is_empty() {
                    return Err(lingxia_error::Error::not_found(lx_uri.as_str().to_string()));
                }
                if uri::has_invalid_segment(rel) || rel.contains(':') || rel.contains('\\') {
                    return Err(lingxia_error::Error::not_found(lx_uri.as_str().to_string()));
                }

                if let Some(root) = self.synced_dev_root() {
                    Ok(root.join(rel))
                } else if matches!(self.bundle_source, LxAppBundleSource::BuiltinAssets) {
                    self.materialize_builtin_resource(rel)
                } else {
                    Ok(self.lxapp_dir.join(rel))
                }
            }
            _ => Err(lingxia_error::Error::not_found(format!(
                "unsupported lx uri host: {}",
                lx_uri.as_str()
            ))),
        }
    }

    /// Reads text content from the specified relative path
    fn read_text(&self, relative_path: &str) -> Result<String, lingxia_error::Error> {
        self.read_bytes(relative_path)
            .map(|content| String::from_utf8_lossy(&content).to_string())
    }

    /// Reads and parses JSON content from the specified relative path
    pub(crate) fn read_json(
        &self,
        relative_path: &str,
    ) -> Result<serde_json::Value, lingxia_error::Error> {
        self.read_text(relative_path).and_then(|content| {
            serde_json::from_str(&content)
                .map_err(|_| lingxia_error::Error::invalid_data(relative_path.to_string()))
        })
    }

    pub fn is_opened(&self) -> bool {
        matches!(self.status(), LxAppSessionStatus::Opened)
    }

    /// Whether what its Logic asks to show (a toast, a dialog, a surface) may come on screen.
    pub fn may_show(&self) -> bool {
        self.is_opened() || self.shows_native_plugin_page_unopened()
    }

    #[cfg(not(feature = "js-appservice"))]
    pub(crate) fn serves_native_plugin_page_unopened(&self) -> bool {
        false
    }

    #[cfg(not(feature = "js-appservice"))]
    fn shows_native_plugin_page_unopened(&self) -> bool {
        false
    }

    #[cfg(not(feature = "js-appservice"))]
    pub(crate) fn front_native_plugin_page(&self) -> Option<String> {
        None
    }

    pub(crate) fn is_plugin_id_declared(&self, plugin_id: &str) -> bool {
        self.config()
            .plugins
            .values()
            .any(|decl| decl.lx_plugin_id == plugin_id)
    }

    pub(crate) fn plugin_declaration_by_alias(&self, alias: &str) -> Option<config::LxPlugin> {
        self.config().plugins.get(alias).cloned()
    }

    pub(crate) fn locked_plugin(&self, plugin_id: &str) -> Option<crate::plugin::LockedPlugin> {
        self.locked_plugins
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(plugin_id)
            .cloned()
    }

    pub(crate) fn lock_plugin_if_absent(
        &self,
        locked: crate::plugin::LockedPlugin,
    ) -> crate::plugin::LockedPlugin {
        let mut map = self
            .locked_plugins
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        map.entry(locked.plugin_id.clone())
            .or_insert_with(|| locked.clone())
            .clone()
    }

    pub fn reload_dev_plugin(&self, plugin_id: &str) -> Result<(), lingxia_error::Error> {
        refuse_registered_owner(&self.appid)?;
        if let Some(dev_dir) = crate::plugin::dev_plugin_source_for(&self.appid, plugin_id) {
            let manifest = crate::plugin::LxPluginManifest::from_dir(&dev_dir)?;
            let updated =
                crate::plugin::LockedPlugin::new(plugin_id.to_string(), dev_dir, manifest);
            self.locked_plugins
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(plugin_id.to_string(), updated);
            self.forget_catalogues();
        }
        Ok(())
    }

    pub fn plugin_user_data_dir(&self, plugin_id: &str) -> PathBuf {
        self.user_data_dir.join("plugins").join(plugin_id)
    }

    pub fn plugin_user_cache_dir(&self, plugin_id: &str) -> PathBuf {
        self.user_cache_dir.join("plugins").join(plugin_id)
    }

    pub fn to_plugin_uri(&self, plugin_id: &str, path: &Path) -> Option<uri::LxUri> {
        if !self.temp_dir.as_os_str().is_empty() && path.starts_with(&self.temp_dir) {
            return self.register_temp_file(path).ok();
        }
        let cache_dir = self.plugin_user_cache_dir(plugin_id);
        let data_dir = self.plugin_user_data_dir(plugin_id);
        let (host, rel) = if let Ok(rel) = path.strip_prefix(&cache_dir) {
            (uri::HOST_USER_CACHE, rel.to_path_buf())
        } else if let Ok(rel) = path.strip_prefix(&data_dir) {
            (uri::HOST_USER_DATA, rel.to_path_buf())
        } else {
            let canonical = path.canonicalize().ok()?;
            if let Ok(base) = cache_dir.canonicalize()
                && let Ok(rel) = canonical.strip_prefix(&base)
            {
                (uri::HOST_USER_CACHE, rel.to_path_buf())
            } else {
                let base = data_dir.canonicalize().ok()?;
                let rel = canonical.strip_prefix(&base).ok()?.to_path_buf();
                (uri::HOST_USER_DATA, rel)
            }
        };
        let mut segs = Vec::new();
        for comp in rel.components() {
            match comp {
                std::path::Component::Normal(seg) => {
                    segs.push(urlencoding::encode(&seg.to_string_lossy()).to_string());
                }
                _ => return None,
            }
        }
        if segs.is_empty() {
            return None;
        }
        uri::LxUri::from_str(&format!("{}://{}/{}", uri::LX_SCHEME, host, segs.join("/"))).ok()
    }

    /// Resolve a managed or package-relative path under a plugin's isolated file scope.
    pub fn resolve_plugin_accessible_path(
        &self,
        plugin_id: &str,
        path: &str,
    ) -> Result<PathBuf, lingxia_error::Error> {
        if !self.is_plugin_id_declared(plugin_id) {
            return Err(lingxia_error::Error::not_found(format!(
                "Plugin not configured: {plugin_id}"
            )));
        }
        let path = path.trim();
        if path.is_empty() {
            return Err(lingxia_error::Error::not_found("empty path"));
        }
        let plugin_data = self.plugin_user_data_dir(plugin_id);
        let plugin_cache = self.plugin_user_cache_dir(plugin_id);
        let _ = fs::create_dir_all(&plugin_data);
        let _ = fs::create_dir_all(&plugin_cache);

        if path.starts_with("lx://") {
            let lx_uri = uri::LxUri::from_str(path)
                .map_err(|e| lingxia_error::Error::invalid_arg(format!("invalid lx uri: {e}")))?;
            let parsed = HttpUri::from_str(lx_uri.as_str())
                .map_err(|_| lingxia_error::Error::invalid_arg("invalid lx uri"))?;
            return match parsed.host() {
                Some(uri::HOST_TEMP) => self.resolve_lx_path_uri(&lx_uri),
                Some(uri::HOST_USER_DATA) | Some(uri::HOST_USER_CACHE) => {
                    let base = if parsed.host() == Some(uri::HOST_USER_CACHE) {
                        plugin_cache
                    } else {
                        plugin_data
                    };
                    let decoded = uri::decode_lx_path(parsed.path());
                    let rel = decoded.trim_matches('/');
                    if rel.is_empty() {
                        return Ok(base);
                    }
                    if uri::has_invalid_segment(rel) || rel.contains(':') || rel.contains('\\') {
                        return Err(lingxia_error::Error::not_found(path));
                    }
                    Ok(base.join(rel))
                }
                Some(uri::HOST_PLUGIN) => {
                    let decoded = uri::decode_lx_path(parsed.path());
                    let raw = decoded.trim_start_matches('/');
                    let (target_id, rest) = raw
                        .split_once('/')
                        .ok_or_else(|| lingxia_error::Error::not_found(path))?;
                    if target_id != plugin_id {
                        return Err(lingxia_error::Error::not_found(path));
                    }
                    let rel = rest.trim_matches('/');
                    if rel.is_empty() || uri::has_invalid_segment(rel) {
                        return Err(lingxia_error::Error::not_found(path));
                    }
                    let locked = self.locked_plugin(plugin_id).ok_or_else(|| {
                        lingxia_error::Error::not_found(format!("Plugin not loaded: {plugin_id}"))
                    })?;
                    crate::plugin::canonical_plugin_resource_path(&locked.dir, rel)
                        .ok_or_else(|| lingxia_error::Error::not_found(path))
                }
                _ => Err(lingxia_error::Error::not_found(format!(
                    "unsupported lx uri host for plugin: {path}"
                ))),
            };
        }

        let path_ref = Path::new(path);
        if let Some(scheme) = uri::network_scheme(path) {
            return Err(lingxia_error::Error::invalid_arg(format!(
                "{scheme} URLs are not supported here: download the file first \
                 (for example with lx.network.download) and pass the returned lx:// path"
            )));
        }
        if path_ref
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
            || (!path_ref.is_absolute() && uri::has_invalid_segment(path))
        {
            return Err(lingxia_error::Error::not_found(
                "directory traversal not allowed",
            ));
        }

        let plugin_pkg_dir = self.locked_plugin(plugin_id).map(|l| l.dir);
        if !path_ref.is_absolute() && !path.contains(':') {
            let rel = path.trim_start_matches('/');
            let pkg = plugin_pkg_dir.ok_or_else(|| {
                lingxia_error::Error::not_found(format!("Plugin not loaded: {plugin_id}"))
            })?;
            return Ok(pkg.join(rel));
        }

        let mut trusted_roots = vec![plugin_data, plugin_cache, self.temp_dir.clone()];
        if let Some(pkg) = plugin_pkg_dir {
            trusted_roots.push(pkg);
        }
        let resolved_target = std::fs::canonicalize(path_ref).ok();
        for root in &trusted_roots {
            if root.as_os_str().is_empty() {
                continue;
            }
            if path_ref.starts_with(root) {
                if let Some(target) = resolved_target.as_ref()
                    && let Ok(canonical_root) = std::fs::canonicalize(root)
                {
                    if target.starts_with(&canonical_root) {
                        return Ok(target.to_path_buf());
                    }
                    continue;
                }
                return Ok(path_ref.to_path_buf());
            }
            if let (Some(target), Ok(canonical_root)) =
                (resolved_target.as_ref(), std::fs::canonicalize(root))
                && target.starts_with(&canonical_root)
            {
                return Ok(target.to_path_buf());
            }
        }
        Err(lingxia_error::Error::not_found(format!(
            "Access denied: {}",
            path
        )))
    }

    pub fn begin_plugin_flow(
        &self,
        plugin_id: &str,
    ) -> Result<(u64, tokio::sync::oneshot::Receiver<PluginFlowResult>), lingxia_error::Error> {
        if !self.is_plugin_id_declared(plugin_id) {
            return Err(lingxia_error::Error::not_found(format!(
                "Plugin not configured: {plugin_id}"
            )));
        }
        if !self.is_shown() || self.get_page_stack_size() == 0 {
            return Err(lingxia_error::Error::invalid_state(
                "lx.plugin.open requires the host lxapp to be visible on screen",
            ));
        }
        let mut active = self
            .active_plugin_flow
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if active.is_some() {
            return Err(lingxia_error::Error::invalid_state(
                "another plugin flow is already open on this lxapp",
            ));
        }
        let flow_id = NEXT_PLUGIN_FLOW_ID.fetch_add(1, Ordering::Relaxed);
        let base_stack_len = self.get_page_stack_size();
        let (tx, rx) = tokio::sync::oneshot::channel();
        *active = Some(ActivePluginFlow {
            flow_id,
            plugin_id: plugin_id.to_string(),
            carrier: PluginFlowCarrier::Stack { base_stack_len },
            opening: true,
            settle_tx: Some(tx),
        });
        Ok((flow_id, rx))
    }

    pub fn prepare_plugin_flow_turn(&self, flow_id: u64) -> Result<(), lingxia_error::Error> {
        let base_stack_len = self.get_page_stack_size();
        if !self.is_shown() || base_stack_len == 0 {
            self.abort_opening_plugin_flow(flow_id);
            return Err(lingxia_error::Error::invalid_state(
                "lx.plugin.open requires the host lxapp to be visible on screen",
            ));
        }
        let mut active = self
            .active_plugin_flow
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let Some(flow) = active.as_mut().filter(|f| f.flow_id == flow_id) else {
            return Err(lingxia_error::Error::invalid_state(
                "plugin flow was canceled before opening",
            ));
        };
        flow.carrier = PluginFlowCarrier::Stack { base_stack_len };
        Ok(())
    }

    pub fn mark_plugin_flow_opened(&self, flow_id: u64) {
        let mut active = self
            .active_plugin_flow
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(flow) = active.as_mut()
            && flow.flow_id == flow_id
        {
            flow.opening = false;
        }
    }

    pub fn attach_plugin_flow_surface(&self, flow_id: u64, surface_id: String) {
        let mut active = self
            .active_plugin_flow
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(flow) = active.as_mut()
            && flow.flow_id == flow_id
        {
            flow.carrier = PluginFlowCarrier::Surface { surface_id };
            flow.opening = false;
        }
    }

    pub fn abort_opening_plugin_flow(&self, flow_id: u64) {
        let mut active = self
            .active_plugin_flow
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if active.as_ref().is_some_and(|f| f.flow_id == flow_id) {
            *active = None;
        }
    }

    pub fn plugin_flow_base_index(&self, plugin_id: &str) -> Result<usize, lingxia_error::Error> {
        let carrier = {
            let active = self
                .active_plugin_flow
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            active
                .as_ref()
                .filter(|flow| flow.plugin_id == plugin_id && !flow.opening)
                .map(|flow| match &flow.carrier {
                    PluginFlowCarrier::Stack { base_stack_len } => Some(*base_stack_len),
                    PluginFlowCarrier::Surface { .. } => None,
                })
        };
        let Some(base_opt) = carrier else {
            return Err(lingxia_error::Error::invalid_state(
                "plugin navigation is only available while this plugin's flow is open",
            ));
        };
        let Some(base) = base_opt else {
            return Err(lingxia_error::Error::invalid_state(
                "plugin stack navigation (lx.nav) is only available for push flows; use lx.plugin.close() for float/window flows",
            ));
        };
        if self.get_page_stack_size() <= base {
            return Err(lingxia_error::Error::invalid_state(
                "plugin flow has no active pages on the stack",
            ));
        };
        Ok(base)
    }

    /// The flow of `plugin_id` the user sees. A page the host opened lies over the page stack,
    /// however new the plugin's own flow there is; of two with a surface the newest is in front.
    /// A native page that is not up yet covers nothing.
    pub fn front_plugin_flow(&self, plugin_id: &str) -> Option<u64> {
        let active = self
            .active_plugin_flow
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .filter(|flow| flow.plugin_id == plugin_id)
            .map(|flow| {
                let on_stack = matches!(flow.carrier, PluginFlowCarrier::Stack { .. });
                (flow.flow_id, on_stack)
            });
        #[cfg(feature = "js-appservice")]
        let native = self.native_plugin_flow(plugin_id);
        #[cfg(not(feature = "js-appservice"))]
        let native: Option<(u64, bool)> = None;
        match (active, native) {
            (Some((active, false)), Some((native, true))) => Some(active.max(native)),
            (Some(_), Some((native, true))) | (None, Some((native, _))) => Some(native),
            (active, _) => active.map(|(active, _)| active),
        }
    }

    /// End flow `flow_id` of `plugin_id`, popping its stack pages or closing its surface; nothing
    /// when it ended already, so a late close never reaches the flow beneath.
    pub fn close_plugin_flow(
        &self,
        plugin_id: &str,
        flow_id: u64,
        result: PluginFlowResult,
    ) -> Result<bool, lingxia_error::Error> {
        let taken = {
            let mut active = self
                .active_plugin_flow
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if active
                .as_ref()
                .is_some_and(|f| f.flow_id == flow_id && !f.opening)
            {
                active.take()
            } else {
                None
            }
        };
        let Some(mut flow) = taken else {
            #[cfg(feature = "js-appservice")]
            self.end_native_plugin_flow(plugin_id, flow_id, result);
            #[cfg(not(feature = "js-appservice"))]
            let _ = plugin_id;
            return Ok(false);
        };
        if let Some(tx) = flow.settle_tx.take() {
            let _ = tx.send(result);
        }
        match flow.carrier {
            PluginFlowCarrier::Stack { base_stack_len } => {
                let stack_len = self.get_page_stack_size();
                if stack_len > base_stack_len
                    && let Ok(top) = self.current_page()
                {
                    let delta = (stack_len - base_stack_len) as u32;
                    top.navigate_back(delta)?;
                    return Ok(true);
                }
                self.publish_current_page();
                Ok(false)
            }
            PluginFlowCarrier::Surface { surface_id } => {
                let _ = self.close_surface(&surface_id, "programmatic");
                Ok(false)
            }
        }
    }

    /// Called before a host `lx.nav.go({ page })` or `lx.nav.back()` move: if a stack-based plugin
    /// flow is on top of the stack, cancel it (`{ status: 'canceled' }`) and pop all its pages first.
    pub fn cancel_active_plugin_flow_for_host_nav(&self) -> Result<bool, lingxia_error::Error> {
        let taken = {
            let mut active = self
                .active_plugin_flow
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if active
                .as_ref()
                .is_some_and(|f| !f.opening && matches!(f.carrier, PluginFlowCarrier::Stack { .. }))
            {
                active.take()
            } else {
                None
            }
        };
        let Some(mut flow) = taken else {
            return Ok(false);
        };
        if let Some(tx) = flow.settle_tx.take() {
            let _ = tx.send(PluginFlowResult::Canceled);
        }
        if let PluginFlowCarrier::Stack { base_stack_len } = flow.carrier {
            let stack_len = self.get_page_stack_size();
            if stack_len > base_stack_len
                && let Ok(top) = self.current_page()
            {
                let delta = (stack_len - base_stack_len) as u32;
                top.navigate_back(delta)?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(crate) fn check_plugin_flow_after_stack_shrink(&self, new_stack_len: usize) {
        let taken = {
            let mut active = self
                .active_plugin_flow
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if active.as_ref().is_some_and(|flow| {
                !flow.opening
                    && matches!(
                        flow.carrier,
                        PluginFlowCarrier::Stack { base_stack_len } if new_stack_len <= base_stack_len
                    )
            }) {
                active.take()
            } else {
                None
            }
        };
        if let Some(mut flow) = taken
            && let Some(tx) = flow.settle_tx.take()
        {
            let _ = tx.send(PluginFlowResult::Canceled);
        }
    }

    pub(crate) fn check_plugin_flow_after_surface_closed(&self, surface_id: &str) {
        #[cfg(feature = "js-appservice")]
        self.settle_native_plugin_flow_by_surface(surface_id);
        let taken = {
            let mut active = self
                .active_plugin_flow
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if active.as_ref().is_some_and(|flow| {
                !flow.opening
                    && matches!(
                        &flow.carrier,
                        PluginFlowCarrier::Surface { surface_id: id } if id == surface_id
                    )
            }) {
                active.take()
            } else {
                None
            }
        };
        if let Some(mut flow) = taken
            && let Some(tx) = flow.settle_tx.take()
        {
            let _ = tx.send(PluginFlowResult::Canceled);
        }
    }

    /// Whether the lxapp is in front of the user (between `onShow` and `onHide`).
    pub fn is_shown(&self) -> bool {
        self.shown.load(Ordering::SeqCst)
    }

    /// Whether the person can see who asks: the host app is in front and this lxapp is open in it,
    /// neither left nor in a window nobody sees. One just opening counts.
    pub fn is_on_screen(&self) -> bool {
        let region = self.current_open_region();
        let unseen = if region == Some(LxAppOpenRegion::Aside) {
            // A main docked as an aside hears no show of its own.
            self.is_in_unseen_window()
        } else {
            let left = self.open_shown.load(Ordering::SeqCst) && !self.is_shown();
            left || self.enters_unseen()
        };
        is_app_in_front() && (region.is_some() || self.is_desktop_main()) && !unseen
    }

    pub(crate) fn mark_hidden(&self) {
        if self.shown.swap(false, Ordering::SeqCst)
            && let Ok(mut since) = self.hidden_since.lock()
        {
            *since = Some(Instant::now());
        }
    }

    pub(crate) fn hidden_since(&self) -> Option<Instant> {
        self.hidden_since.lock().ok().and_then(|since| *since)
    }

    pub(crate) fn document_start_scripts_snapshot(&self) -> Vec<Arc<str>> {
        self.document_start_scripts
            .lock()
            .map(|scripts| scripts.clone())
            .unwrap_or_default()
    }

    /// Snapshot page scripts for a new PageInstance.
    pub(crate) fn page_scripts_snapshot(&self) -> Vec<Arc<str>> {
        self.page_scripts
            .lock()
            .map(|scripts| scripts.clone())
            .unwrap_or_default()
    }

    /// Hosts the registry or the product's `lingxia.yaml` granted this lxapp.
    pub fn trusted_network_domains(&self) -> Vec<String> {
        self.host_permissions.domains()
    }

    pub(crate) fn permissions_ready(&self) -> bool {
        self.host_permissions.is_ready()
    }

    /// Wait for this instance's permission decision, including a deny on failure.
    /// Native hosts can await this before invoking network-dependent code.
    /// Native resource grants are sealed from that snapshot, not from pending deny.
    pub async fn wait_permissions_ready(&self) {
        self.host_permissions.wait_ready().await;
        if let Some(app) = self.self_weak.get().and_then(Weak::upgrade) {
            crate::host::seal_app_resource_grants(&app);
        }
    }

    /// Check if a domain is allowed for network access
    pub fn is_domain_allowed(&self, domain: &str) -> bool {
        self.domain_grant(domain) != DomainGrant::Denied
    }

    pub(crate) fn domain_grant(&self, domain: &str) -> DomainGrant {
        self.host_permissions
            .domain_grant(domain, crate::is_dev_session())
    }

    /// Whether this app may call extension `id`'s routes: its manifest declares it.
    pub(crate) fn declares_extension(&self, id: &str) -> bool {
        #[cfg(any(test, feature = "testing"))]
        if declares_every_extension_for_test(&self.appid) {
            return true;
        }
        self.config().declares_extension(id)
    }

    /// Whether this instance may use a high-risk capability class.
    ///
    /// Home, and a guest with no provider, allow every class. A registered
    /// provider's privilege allowlist is the only restriction. Ordinary APIs
    /// such as camera, media and location stay on host/platform flows.
    pub fn has_security_privilege(&self, privilege: &LxAppSecurityPrivilege) -> bool {
        self.host_permissions.allows_privilege(privilege.as_str())
    }

    /// Whether this instance holds `privilege` without default allow: it is home, or its
    /// registry grant's allowlist names the class (or `*`). No grant holds it.
    pub fn is_granted_security_privilege(&self, privilege: &LxAppSecurityPrivilege) -> bool {
        self.host_permissions.grants_privilege(privilege.as_str())
    }

    /// Take the right to resolve this session's grants. Only the first caller
    /// gets it.
    pub(crate) fn claim_resource_grant_seal(&self) -> bool {
        use std::sync::atomic::Ordering;
        self.resource_grants_claimed
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    pub(crate) fn resource_grants_claimed(&self) -> bool {
        self.resource_grants_claimed
            .load(std::sync::atomic::Ordering::Acquire)
    }

    pub(crate) fn seal_resource_grants(&self, grants: HashSet<crate::host::AppResourceGrant>) {
        let _ = self.resource_grants.set(grants);
    }

    /// Whether this live native session owns a sealed privileged resource.
    pub fn has_resource_grant(&self, grant: crate::host::AppResourceGrant) -> bool {
        matches!(
            self.status(),
            LxAppSessionStatus::Opening | LxAppSessionStatus::Opened
        ) && self
            .resource_grants
            .get()
            .is_some_and(|grants| grants.contains(&grant))
    }

    /// Resolve a path to its live page instance.
    ///
    /// Identity lives in the instance id; a path is route metadata. The path
    /// resolves to, in order: the topmost stack entry on that route, the
    /// path-pinned singleton (tab pages, headless services), and finally an
    /// off-stack cached instance (a page that left the stack and is parked
    /// for re-entry). Surface-isolated instances never resolve by path.
    pub fn get_page(&self, path: &str) -> Option<PageInstance> {
        let state = self.state.lock().ok()?;
        let pages_by_id = state.pages_by_id.lock().ok()?;

        if let Ok(stack) = state.page_stack.lock() {
            for id in stack.iter().rev() {
                if let Some(page) = pages_by_id.get(id)
                    && page.path() == path
                {
                    return Some(page.clone());
                }
            }
        }

        if let Ok(pins) = state.path_pins.lock()
            && let Some(id) = pins.get(path)
            && let Some(page) = pages_by_id.get(id)
        {
            return Some(page.clone());
        }

        pages_by_id
            .values()
            .filter(|page| !page.is_isolated() && page.path() == path)
            .max_by_key(|page| page.get_last_active_time())
            .cloned()
    }

    /// Whether the route has a live surface-isolated instance. Those never
    /// resolve by bare path, so a path-keyed report naming one is unaddressable
    /// rather than wrong — the owning surface drives that instance through
    /// `notify_page_instance`.
    pub(crate) fn has_isolated_page(&self, path: &str) -> bool {
        let Ok(state) = self.state.lock() else {
            return false;
        };
        let Ok(pages_by_id) = state.pages_by_id.lock() else {
            return false;
        };
        pages_by_id
            .values()
            .any(|page| page.is_isolated() && page.path() == path)
    }

    /// The path's pinned singleton instance, when one is registered.
    pub(crate) fn pinned_page(&self, path: &str) -> Option<PageInstance> {
        let state = self.state.lock().ok()?;
        let id = state.path_pins.lock().ok()?.get(path)?.clone();
        state.pages_by_id.lock().ok()?.get(&id).cloned()
    }

    /// The most recently active off-stack instance on the route, for an entry to land on.
    /// Its grace starts over: the entry reaches the stack only once Logic has rebuilt the page,
    /// and one that never does still gives the page up.
    pub(crate) fn adopt_off_stack_page(&self, path: &str) -> Option<PageInstance> {
        let (page, in_grace) = {
            let state = self.state.lock().ok()?;
            let stack_ids: std::collections::HashSet<String> =
                state.page_stack.lock().ok()?.iter().cloned().collect();
            let page = state
                .pages_by_id
                .lock()
                .ok()?
                .values()
                .filter(|page| {
                    !page.is_isolated()
                        && page.path() == path
                        && !stack_ids.contains(&page.instance_id_string())
                })
                .max_by_key(|page| page.get_last_active_time())
                .cloned()?;
            let mut popped = state.popped_gpu_pages.lock().ok()?;
            let left = popped.get_mut(&page.instance_id_string());
            let in_grace = left.map(|left| *left = Instant::now()).is_some();
            (page, in_grace)
        };
        if in_grace {
            self.watch_popped_gpu_pages();
        }
        Some(page)
    }

    /// Pin a page instance as the path's singleton (tab pages, headless
    /// services): it stays resolvable by path while off the stack.
    pub(crate) fn pin_page_path(&self, page: &PageInstance) {
        if let Ok(state) = self.state.lock()
            && let Ok(mut pins) = state.path_pins.lock()
        {
            pins.insert(page.path(), page.instance_id_string());
        }
    }

    pub fn get_page_by_instance_id(&self, id: &PageInstanceId) -> Option<PageInstance> {
        self.get_page_by_instance_id_str(id.as_str())
    }

    pub fn get_page_by_instance_id_str(&self, id: &str) -> Option<PageInstance> {
        self.state
            .lock()
            .unwrap()
            .pages_by_id
            .lock()
            .unwrap()
            .get(id)
            .cloned()
    }

    /// The live page instance a full page webtag names.
    pub fn get_page_by_webtag(&self, webtag: &str) -> Option<PageInstance> {
        let tag = lingxia_surface::WebTag::from(webtag);
        self.get_page_by_instance_id_str(tag.page_instance_id()?)
            .filter(|page| page.webtag() == tag)
    }

    pub(crate) fn cancel_all_page_bridge_work(&self) {
        let pages = {
            let state = self.state.lock().unwrap();
            state
                .pages_by_id
                .lock()
                .unwrap()
                .values()
                .cloned()
                .collect::<Vec<_>>()
        };
        for page in pages {
            page.cancel_bridge_work();
        }
    }

    pub fn page_instance_id_for_path(&self, path: &str) -> Option<String> {
        self.get_page(path).map(|page| page.instance_id_string())
    }

    pub fn initial_route(&self) -> String {
        self.config().get_initial_route()
    }

    /// See [`LxAppState::named_start`].
    pub(crate) fn named_start(&self) -> Option<String> {
        let state = self.state.lock().unwrap_or_else(|err| err.into_inner());
        state.named_start.clone()
    }

    /// The page and params it starts at when nothing is asked for and `onLaunch` picks none.
    pub(crate) fn start_url(&self) -> String {
        (self.named_start())
            .or_else(|| self.declared_start())
            .unwrap_or_else(|| self.initial_route())
    }

    /// [`Self::start_url`] as a page path and query.
    pub(crate) fn start_page(&self) -> (String, String) {
        let start = self.resolve_entry_route(&self.start_url());
        (start.internal_path(), start.query.unwrap_or_default())
    }

    /// Ensure the JS app service worker is running for this app.
    pub fn ensure_app_service_running(&self) -> Result<(), lingxia_error::Error> {
        self.executor.create_app_svc(self.clone_arc())
    }

    /// Dispatch `App.onLaunch` once for the current worker-backed app instance.
    /// The worker creation and event messages share one FIFO queue, so callers
    /// may invoke this immediately after `ensure_app_service_running`.
    /// `App.onLaunch` went out for this instance's Logic; a user close keeps it.
    pub(crate) fn logic_launched(&self) -> bool {
        self.app_launch_dispatched.load(Ordering::SeqCst)
    }

    pub fn ensure_app_launch_dispatched(&self) -> Result<(), lingxia_error::Error> {
        if self
            .app_launch_dispatched
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Ok(());
        }
        let wire = self
            .launch_wire
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .take()
            .unwrap_or_else(|| serde_json::json!({ "request": null, "asked": null }));
        if let Err(error) =
            self.appservice_notify(AppServiceEvent::OnLaunch, Some(wire.to_string()))
        {
            self.app_launch_dispatched.store(false, Ordering::SeqCst);
            // No onLaunch will settle; pages and a waiting open must not wait on it.
            self.launch_settled.send_replace(true);
            self.launch_gate.reset();
            return Err(error);
        }
        Ok(())
    }

    /// The next Logic of this instance runs `App.onLaunch` again.
    fn forget_launch(&self) {
        self.app_launch_dispatched.store(false, Ordering::SeqCst);
        self.launch_settled.send_replace(false);
        self.launch_gate.reset();
    }

    /// Held while an open or a move presents this lxapp.
    fn lock_presentation(&self) -> Presenting<'_> {
        let lock = self
            .presentation_open_lock
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        Presenting {
            app: self,
            lock: Some(lock),
        }
    }

    /// Whether lxapp.ts has an `onOpen`; `None` until the current Logic context has run it.
    pub(crate) fn has_on_open(&self) -> Option<bool> {
        *self.on_open.lock().unwrap_or_else(|err| err.into_inner())
    }

    pub(crate) fn set_on_open(&self, has: Option<bool>) {
        *self.on_open.lock().unwrap_or_else(|err| err.into_inner()) = has;
    }

    /// Restart the app service without closing the host surface or recreating
    /// the LxApp instance. Dev runners use this for a cold lxapp restart:
    /// logic is recreated, while the existing window/frame stays put.
    pub fn cold_restart_app_service(&self) -> Result<(), lingxia_error::Error> {
        // A closed instance has no surface to keep, and a full restart already
        // replaces this instance; booting Logic there runs App hooks for an app
        // nobody is looking at.
        let status = self.status();
        if !matches!(
            status,
            LxAppSessionStatus::Opened | LxAppSessionStatus::Opening
        ) {
            return Err(lingxia_error::Error::internal(format!(
                "cannot cold restart lxapp while {status:?}"
            )));
        }
        crate::host::notify_app_reset(&self.appid);
        self.executor.restart_app_svc(self.clone_arc())?;
        // Enqueued before the page reload, so the reloaded page's first
        // read of app state observes the fresh state.
        self.relaunch_logic()
    }

    /// Run `App` hooks for a fresh Logic context on a retained surface. No
    /// native open callback follows, so replay the show a cold open sends. An
    /// open still in flight sends its own; replaying then would double it. An
    /// app that is open out of sight keeps its open show as told: what brings it
    /// back is a return, which its page hears too.
    fn relaunch_logic(&self) -> Result<(), lingxia_error::Error> {
        self.forget_launch();
        if !self.is_opened() || self.is_shown() {
            self.open_shown.store(false, Ordering::SeqCst);
        }
        self.ensure_app_launch_dispatched()?;
        if self.is_opened() && self.is_shown() {
            if self.in_tray() {
                return self.tell_app_service(AppServiceEvent::OnShow, None, false);
            }
            self.appservice_notify(
                AppServiceEvent::OnShow,
                Some(crate::lifecycle::AppServiceEventReason::Open.to_args()),
            )?;
        }
        Ok(())
    }

    /// Reload the current page's WebView in place (without recreating the host
    /// window), so a dev "restart" reloads the page rather than flashing the
    /// screen. Errors when the page stack is empty or its WebView is not ready.
    pub fn reload_current_page(&self) -> Result<(), lingxia_error::Error> {
        #[cfg(feature = "webview")]
        let result = self
            .current_page()?
            .webview()
            .ok_or_else(|| lingxia_error::Error::internal("page WebView is not ready"))?
            .reload()
            .map_err(lingxia_error::Error::from);
        #[cfg(not(feature = "webview"))]
        let result = Err(crate::webview_unsupported("reloading a WebView page"));
        result
    }

    /// Cold restart: recreate the JS app service, rebuild the live page
    /// services, then regenerate HTML in their retained WebViews — without closing or
    /// recreating the host surface.
    /// The steps belong together: restarting the app service alone leaves the
    /// page bound to the terminated worker, and reloading without rebuilding the
    /// page services drops the page's bridge messages ("page service not
    /// loaded"). Reloading waits for every new PageSvc acknowledgement so a
    /// fast WebView cannot send its ready handshake before the service exists.
    pub fn cold_restart(&self) -> Result<(), lingxia_error::Error> {
        let pending = self.begin_cold_restart()?;
        let appid = self.appid.clone();
        std::mem::drop(crate::executor::spawn(async move {
            if let Err(error) = Self::finish_cold_restart(pending).await {
                error!("Failed to finish cold lxapp restart: {error}").with_appid(appid);
            }
        }));
        Ok(())
    }

    /// Awaitable form used by devtools, which must not report success before
    /// the retained page has completed the new document load.
    pub async fn cold_restart_and_wait(&self) -> Result<(), lingxia_error::Error> {
        let pending = self.begin_cold_restart()?;
        Self::finish_cold_restart(pending).await
    }

    fn begin_cold_restart(&self) -> Result<Vec<PendingPageServiceRestart>, lingxia_error::Error> {
        // Its tabs are those of the manifest before.
        self.end_tab_warmup();
        self.cold_restart_app_service()?;
        self.reload_manifest()?;
        self.refresh_live_page_config();
        #[cfg(any(test, feature = "dev"))]
        if self.dev_bundle_root().is_some() {
            self.show_theme();
        } else {
            self.sync_host_ui();
        }
        #[cfg(not(any(test, feature = "dev")))]
        self.sync_host_ui();
        // Without Logic a page in a surface has lost nothing, and runs on.
        let logic = self.logic_enabled();
        if logic {
            // The new Logic is queued by now: what an opener told of this opens next runs there.
            self.close_pages_opened_by_logic();
        }
        self.recreate_retained_page_services(logic)
    }

    fn recreate_retained_page_services(
        &self,
        include_isolated: bool,
    ) -> Result<Vec<PendingPageServiceRestart>, lingxia_error::Error> {
        let pages: Vec<PageInstance> = {
            let state = self
                .state
                .lock()
                .map_err(|_| lingxia_error::Error::internal("lxapp state lock poisoned"))?;
            let pages_by_id = state
                .pages_by_id
                .lock()
                .map_err(|_| lingxia_error::Error::internal("page registry lock poisoned"))?;
            pages_by_id.values().cloned().collect()
        };
        let mut pending = Vec::with_capacity(pages.len());
        for page in pages {
            if !include_isolated && page.is_isolated() {
                continue;
            }
            {
                let _transition = page.reset_transition_guard();
                page.prepare_for_cold_restart();
            }
            let (ack_tx, ack_rx) = oneshot::channel::<Result<(), String>>();
            self.executor.create_page_svc_with_ack(
                self.clone_arc(),
                page.path().to_string(),
                Some(page.instance_id_string()),
                ack_tx,
            )?;
            pending.push((page, ack_rx));
        }
        Ok(pending)
    }

    async fn finish_cold_restart(
        pending: Vec<PendingPageServiceRestart>,
    ) -> Result<(), lingxia_error::Error> {
        let mut pages = Vec::with_capacity(pending.len());
        for (page, ack_rx) in pending {
            let result = ack_rx.await;
            let app = page.owning_lxapp();
            if app.session.is_cancelled()
                || app
                    .get_page_by_instance_id_str(&page.instance_id_string())
                    .is_none()
            {
                continue;
            }
            result
                .map_err(|_| lingxia_error::Error::internal("page service restart cancelled"))?
                .map_err(lingxia_error::Error::internal)?;
            pages.push(page);
        }
        for page in pages {
            if page
                .owning_lxapp()
                .get_page_by_instance_id_str(&page.instance_id_string())
                .is_none()
                || !page.has_live_view()
                || page.document_is_departing()
            {
                continue;
            }
            // These pages originate from loadHTMLString + a logical base URL.
            // WebView::reload would request that base URL's raw source and skip
            // generate_page_html, losing the bridge config and nonce.
            page.reload_view()?;
        }
        Ok(())
    }

    /// Drain the old worker before the Runner publishes a different capability environment.
    pub(crate) async fn quiesce_for_device_change(&self) -> Result<(), lingxia_error::Error> {
        let mut contexts = self.logic_contexts.subscribe();
        self.executor.terminate_app_svc(self.clone_arc())?;
        tokio::time::timeout(Duration::from_secs(10), async {
            while *contexts.borrow_and_update() != 0 {
                contexts.changed().await.map_err(|_| {
                    lingxia_error::Error::internal("Logic shutdown observer closed")
                })?;
            }
            Ok::<_, lingxia_error::Error>(())
        })
        .await
        .map_err(|_| lingxia_error::Error::internal("timed out draining Logic for device change"))?
    }

    /// Recreate every retained PageSvc, including isolated surface pages.
    pub(crate) async fn resume_after_device_change(&self) -> Result<(), lingxia_error::Error> {
        // The host can close an app mid-transition (the Runner drops a sheet on a desktop
        // switch): its drained Logic stays down.
        if self.session.is_cancelled() || self.status() == LxAppSessionStatus::Closed {
            return Ok(());
        }
        self.ensure_app_service_running()?;
        self.relaunch_logic()?;
        // A device transition must rebuild isolated surface pages too.
        let pending = self.recreate_retained_page_services(true)?;
        let pages = pending
            .iter()
            .map(|(page, _)| page.clone())
            .collect::<Vec<_>>();
        tokio::time::timeout(Duration::from_secs(30), async {
            // Also acknowledge worker startup when this app has no page services.
            self.executor
                .eval_app_service(self.clone_arc(), "return true;".into(), false)
                .await
                .map_err(lingxia_error::Error::from)?;
            Self::finish_cold_restart(pending).await?;
            loop {
                if self.session.is_cancelled() {
                    return Ok(());
                }
                let mut ready = true;
                for page in &pages {
                    // A surface closed during the transition has no document to await.
                    if self
                        .get_page_by_instance_id_str(&page.instance_id_string())
                        .is_none()
                        || !page.has_live_view()
                        || page.document_is_departing()
                    {
                        continue;
                    }
                    let state = page.automation_state();
                    if let Some(error) = state.webview_error {
                        return Err(lingxia_error::Error::internal(error));
                    }
                    ready &= restored(&state, page.is_visible(), page.renderer());
                }
                if ready {
                    return Ok(());
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .map_err(|_| {
            lingxia_error::Error::internal("timed out restoring pages after device change")
        })?
    }

    /// Clears this lxapp's user cache directory, recreating it empty. Dev
    /// runners and the shell "clean cache" action use this before an in-place
    /// restart.
    pub fn clear_user_cache(&self) -> Result<(), lingxia_error::Error> {
        if self.user_cache_dir.exists() {
            std::fs::remove_dir_all(&self.user_cache_dir).map_err(|err| {
                lingxia_error::Error::io(format!(
                    "failed to remove {}: {err}",
                    self.user_cache_dir.display()
                ))
            })?;
        }
        std::fs::create_dir_all(&self.user_cache_dir).map_err(|err| {
            lingxia_error::Error::io(format!(
                "failed to recreate {}: {err}",
                self.user_cache_dir.display()
            ))
        })
    }

    /// Remove a page instance whose setup failed: it never became usable and
    /// must not stay resolvable. Returns whether this call removed it.
    pub(crate) fn remove_failed_page(&self, page: &PageInstance, error: &str) -> bool {
        let id = page.instance_id_string();
        let removed = if let Ok(state) = self.state.lock() {
            let removed = state
                .pages_by_id
                .lock()
                .unwrap()
                .remove(id.as_str())
                .is_some();
            if removed {
                page.record_setup_failure(error);
            }
            let _ =
                self.executor
                    .terminate_page_svc(self.clone_arc(), page.path(), Some(id.clone()));
            // A failed setup can land after the entry pushed the instance; a
            // dangling stack slot would wedge current_page() and navigation.
            if let Ok(mut stack) = state.page_stack.lock() {
                stack.retain(|entry| entry != &id);
            }
            if let Ok(mut pins) = state.path_pins.lock() {
                pins.retain(|_, pinned| pinned != &id);
            }
            state
                .page_instance_runtime
                .lock()
                .unwrap()
                .remove(id.as_str());
            removed
        } else {
            false
        };

        if removed && page.is_isolated() {
            let surface = self.surface_of_page(&id);
            let surface = surface.as_deref().unwrap_or("pending");
            error!(
                "Surface setup failed surface={surface} app={} page={}: {error}",
                self.appid,
                page.path()
            )
            .with_appid(self.appid.clone())
            .with_path(page.path());
        }
        self.close_surfaces_hosting(&page.instance_id(), CloseReason::Programmatic);
        page.cancel_bridge_work();
        #[cfg(feature = "webview")]
        let webview = page.webview();
        page.detach_webview();
        #[cfg(feature = "webview")]
        if let Some(webview) = webview {
            destroy_webview_if_matches(&page.webtag(), &webview);
        }
        removed
    }

    pub fn ensure_headless_page_service(
        &self,
        path: &str,
    ) -> Result<PageInstance, lingxia_error::Error> {
        if let Some(page) = self.get_page(path) {
            return Ok(page);
        }

        let candidate = PageInstance::new_headless(self.appid.clone(), path.to_string(), self);
        // Headless services are path-pinned singletons like tab pages.
        let page = {
            let state = self.state.lock().unwrap();
            let mut pages_by_id = state.pages_by_id.lock().unwrap();
            let existing = pages_by_id
                .values()
                .find(|page| !page.is_isolated() && page.path() == path)
                .cloned();
            if let Some(page) = existing {
                page
            } else {
                pages_by_id.insert(candidate.instance_id_string(), candidate.clone());
                candidate
            }
        };
        self.pin_page_path(&page);

        let (ack_tx, ack_rx) = oneshot::channel::<Result<(), String>>();
        if let Err(err) = self.executor.create_page_svc_with_ack(
            self.clone_arc(),
            path.to_string(),
            Some(page.instance_id_string()),
            ack_tx,
        ) {
            page.finish_webview_setup(Err(err.to_string()));
            return Err(err);
        }

        let page_clone = page.clone();
        crate::executor::spawn(async move {
            let result = match ack_rx.await {
                Ok(Ok(())) => Ok(()),
                Ok(Err(e)) => Err(e),
                Err(err) => Err(err.to_string()),
            };
            page_clone.finish_webview_setup(result);
        });

        Ok(page)
    }

    /// Check if pull-to-refresh is enabled for a specific page
    pub fn is_pull_down_refresh_enabled(&self, path: &str) -> bool {
        self.get_page(path)
            .map(|page| page.is_pull_down_refresh_enabled())
            .unwrap_or(false)
    }

    /// Get navigation bar state for a page; returns default if page not found.
    pub fn get_navbar_state(&self, path: &str) -> NavigationBarState {
        let resolved_path = self
            .find_page_path(
                path.split('?')
                    .next()
                    .unwrap_or(path)
                    .split('#')
                    .next()
                    .unwrap_or(path),
            )
            .unwrap_or_else(|| path.to_string());

        let Some(page) = self
            .get_page(path)
            .or_else(|| self.get_page(&resolved_path))
        else {
            return NavigationBarState::default();
        };
        let mut state = page.get_navbar_state().unwrap_or_default();
        page.stack_chrome(self, &self.get_page_stack(), &mut state);
        state
    }

    pub(crate) fn open(&self, options: LxAppStartupOptions) -> Result<(), lingxia_error::Error> {
        refuse_registered_owner(&self.appid)?;
        // A user open outranks Logic a launcher started; freeing a worker waits, so it runs
        // before the admission permit and the presentation lock, and only for an open the
        // checks below will not refuse.
        #[cfg(feature = "js-appservice")]
        if !self.session.is_retired()
            && sheet_opener(&options).is_ok()
            && self
                .current_open_region()
                .is_none_or(|current| current == LxAppOpenRegion::from(options.open_mode))
        {
            self.make_room_for_logic(options.caller.as_ref().and_then(Weak::upgrade));
        }
        let _admission = self
            .admission
            .get()
            .map(|gate| gate.enter(&self.appid))
            .transpose()?;
        let open_guard = self.lock_presentation();
        if self.session.is_retired() {
            return Err(lingxia_error::Error::internal(
                "LxApp instance has been terminated",
            ));
        }
        sheet_opener(&options)?;
        // A reused session (close then navigateToApp before delayed destroy)
        // still carries the scheme from last show. Re-resolve Auto now so the
        // capsule and overlays paint in the product's current scheme.
        self.restore_host_appearance();
        let requested_region = LxAppOpenRegion::from(options.open_mode);
        let claimed = self.claim_open_region(requested_region)?;
        if claimed {
            // A reused session keeps its pages, which another region may show now.
            for page in self.live_page_instances() {
                page.push_floats();
            }
        }
        // Open already, or about to be: it is shown as it is, and what is asked of it comes after.
        let names_page = !options.path.is_empty() || options.page.is_some();
        let open = self.is_opened() && self.current_page().is_ok();
        let opening = self.status() == LxAppSessionStatus::Opening;
        if open || !claimed && (opening || !names_page && !self.in_tray()) {
            self.expect_show();
            return self.reenter(options).inspect_err(|_| {
                self.open_settled();
                if claimed {
                    self.release_open_region(requested_region);
                }
            });
        }
        let began_opening =
            self.cas_status(LxAppSessionStatus::Closed, LxAppSessionStatus::Opening);
        // Re-arm on cancellation, not on that one transition: a close the
        // platform has not confirmed yet leaves the status at `Closing`, so the
        // CAS misses while the session is still cancelled — and the reopened
        // instance would come up with a live WebView and no Logic.
        if self.session.is_cancelled() {
            self.session.revive();
        }
        let asked_by_opener = options.opener.is_some();
        self.expect_show();
        let result = self.open_claimed(options);
        if result.is_err() {
            self.open_settled();
            self.state
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .presents = None;
            if began_opening
                && self.cas_status(LxAppSessionStatus::Opening, LxAppSessionStatus::Closed)
            {
                self.after_failed_open();
            }
            if claimed {
                // A platform can fail after it has attached the controller (for
                // example while finalizing a Windows page instance). Roll back the
                // cold presentation before releasing the region claim; otherwise
                // another role could open while the first View is still visible.
                let _ = self
                    .platform
                    .hide_lxapp(self.appid.clone(), self.session.id);
                self.release_open_region(requested_region);
            }
        }
        // A cold sheet its opener outlived has launched Logic and a first page that never show;
        // retire it so the next open starts clean instead of reusing that half-open instance.
        if began_opening
            && asked_by_opener
            && result
                .as_ref()
                .is_err_and(|error| error.reason() == Some("appClosed"))
        {
            drop(open_guard);
            if let Some(manager) = get_lxapps_manager() {
                let _ = manager.retire_instance(&self.clone_arc());
            }
        }
        result
    }

    fn reenter(&self, options: LxAppStartupOptions) -> Result<(), lingxia_error::Error> {
        let asked = self.ask_of(&options)?.map(|ask| self.queue_asked(ask));
        self.present_again(options).inspect_err(|_| {
            // The caller hears that it failed; nothing of it opens later.
            if let Some(number) = asked {
                self.withdraw_asked(number);
            }
        })
    }

    fn present_again(&self, options: LxAppStartupOptions) -> Result<(), lingxia_error::Error> {
        if self.in_tray() {
            self.tell_reopened();
            if !options.start_only {
                self.platform
                    .request_lxapp_main_activation(&self.appid, true);
            }
            return Ok(());
        }
        // A sheet opened again while it shows still goes to the host, which applies
        // the new call's presentation.
        let sheet_update =
            options.open_mode == lingxia_platform::traits::app_runtime::LxAppOpenMode::Sheet;
        let shown = self.current_page().ok();
        let current_path = {
            let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
            if sheet_update {
                // A sheet opened again takes the presentation this call asked for.
                state.startup_options.sheet = options.sheet;
            }
            let first = state.startup_options.path.clone();
            shown.as_ref().map_or(first, |page| page.path())
        };
        let current_path = match current_path.is_empty() {
            true => self.initial_route(),
            false => current_path,
        };

        let (current_appid, _, _) = get_current_lxapp();
        if sheet_update
            || reentry_presents(
                &self.appid,
                &current_appid,
                self.desktop_active_main_appid()
                    .as_ref()
                    .map(Option::as_deref),
            )
        {
            let page = shown.unwrap_or_else(|| self.get_or_create_page(&current_path));
            let title = self.listing_name();
            let stored = self
                .state
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .startup_options
                .clone();
            let contract = self.platform.capabilities().presentation;
            let is_panel = matches!(
                stored.open_mode,
                lingxia_platform::traits::app_runtime::LxAppOpenMode::Panel
            );
            // A host that only presents never reaches on_lxapp_opened, which
            // sends the outgoing app onHide and this one onShow.
            if contract.runtime_creates_first_page {
                self.create_page_instance(
                    PageOwner::Scene(SceneId("system".to_string())),
                    PageTarget::Path(current_path.clone()),
                    None,
                    if is_panel {
                        PresentationKind::Panel
                    } else {
                        PresentationKind::Window
                    },
                )?;
            }
            // Activate the main in the graph before the host shows it: the row
            // must exist before the webview covers the previous main.
            if !is_panel && contract.runtime_activates_main != MainActivation::Never {
                self.switch_main_to_this(stored.open_mode);
            }
            self.platform.show_lxapp(ShowLxApp {
                appid: self.appid.clone(),
                title,
                webtag: page.webtag().key().to_string(),
                session_id: self.session.id,
                open_mode: stored.open_mode,
                panel_id: stored.panel_id,
                sheet: stored.sheet,
            })?;
        } else {
            self.platform
                .request_lxapp_main_activation(&self.appid, false);
            self.tell_reopened();
        }
        Ok(())
    }

    /// Asks an lxapp that is already open for the page, params or link it was opened with
    /// again, without presenting it: its `onOpen` hears it, and without one the page opens in
    /// its stack. For a surface the caller reused and revealed itself — an aside that
    /// `lx.control.workspace.open({ app }, { placement })` or a notification tap brings back —
    /// where `open` would present it a second time (or refuse the other region).
    ///
    /// Rejects when the lxapp holds no open region, or has no such page.
    pub fn deliver_reopen(&self, options: LxAppStartupOptions) -> Result<(), lingxia_error::Error> {
        if self.current_open_region().is_none() {
            return Err(lingxia_error::Error::internal(format!(
                "lxapp {} is not open; open it instead",
                self.appid
            )));
        }
        if let Some(ask) = self.ask_of(&options)? {
            self.queue_asked(ask);
        }
        self.tell_reopened();
        Ok(())
    }

    /// App `onShow` (`reason: 'switchBack'`) for the lxapp a closing main leaves in front: the
    /// open of that main sent it `switchAway`, and its own pages never left the window, so no
    /// host show follows. A host that re-enters the revealed lxapp itself sends one more, which
    /// is the same show.
    pub(crate) fn show_revealed(&self) {
        let open = self.current_open_region().is_some() || self.is_desktop_main();
        if !open || self.is_behind_another_main() {
            return;
        }
        let args = crate::lifecycle::AppServiceEventReason::SwitchBack.to_args();
        let _ = self.notify_app_service(AppServiceEvent::OnShow, Some(args), true);
    }

    fn tell_reopened(&self) {
        self.tell_asked();
        let args = crate::lifecycle::AppServiceEventReason::SwitchBack.to_args();
        let _ = self.appservice_notify(AppServiceEvent::OnShow, Some(args));
    }

    fn open_claimed(&self, options: LxAppStartupOptions) -> Result<(), lingxia_error::Error> {
        if self.logic_enabled() && !crate::js_appservice_supported() {
            return Err(lingxia_error::Error::not_supported(
                "this host app was built without JS AppService runtime",
            ));
        }

        let ask = self.ask_of(&options)?;
        let names_page = ask.as_ref().is_some_and(|ask| ask.names_page());
        let mut startup_options = options;
        if !startup_options.start_only && !names_page {
            // Whatever path it has is none of the lxapp's own pages.
            startup_options.path.clear();
        }

        // Record startup options on this instance
        // Resolve path early so we can keep native/view/AppService consistent.
        let names_start = startup_options.page.is_some()
            || !startup_options.path.is_empty()
            || !startup_options.query.is_empty();
        let raw_url = match names_start {
            true => startup_options.resolved_url(self)?,
            false => self.start_url(),
        };
        let named_start = (startup_options.start_only && names_start).then(|| raw_url.clone());

        let resolved = crate::route::resolve_route(self, &raw_url).unwrap_or_else(|e| {
            error!("Failed to resolve startup url '{}': {}", raw_url, e)
                .with_appid(self.appid.clone());
            crate::route::ResolvedRoute {
                original: raw_url.clone(),
                query: None,
                target: crate::route::RouteTarget::Normal {
                    path: raw_url.clone(),
                },
            }
        });

        startup_options.path = resolved.internal_path();
        // A removed start page's params must not reach the initial page.
        if startup_options.page.take().is_some() || startup_options.query.is_empty() {
            startup_options.query = resolved.query.unwrap_or_default();
        }

        {
            let mut state = self.state.lock().unwrap();
            state.startup_options = startup_options.clone();
            state.presents = None;
            state.named_start = named_start.or(state.named_start.take());
        }

        // Ensure the target app's JS worker is created and mapped before creating pages.
        // View-only lxapps (`logic: false`) skip this path.
        self.executor.create_app_svc(self.clone_arc())?;

        // Until the lxapp is open it shows no page before Logic picks the first one: `onOpen` for
        // what is asked, `onLaunch` for the start page. The page asked for is made meanwhile.
        let launched = self.logic_launched();
        let waits = self.logic_enabled()
            && (!launched || ask.is_some() && self.has_on_open() != Some(false));
        let request = waits.then(|| self.launch_gate.begin());
        if let Some(number) = request {
            let mut wire = match &ask {
                Some(ask) => ask.to_wire(self),
                None => serde_json::json!({ "request": null, "asked": null }),
            };
            wire["number"] = number.into();
            // Only the chosen page may claim the tray's hidden window.
            if !self.in_tray() {
                let _ = self.page_to_present(&startup_options.path, None);
            }
            let told = if launched {
                self.appservice_notify(AppServiceEvent::OnOpen, Some(wire.to_string()))
                    .inspect_err(|_| self.launch_gate.reset())
            } else {
                *self
                    .launch_wire
                    .lock()
                    .unwrap_or_else(|err| err.into_inner()) = Some(wire);
                // The host opened the lxapp by itself meanwhile, which started Logic without this.
                self.ensure_app_launch_dispatched().and_then(|()| {
                    let missed = (self.launch_wire.lock())
                        .unwrap_or_else(|err| err.into_inner())
                        .take();
                    missed.map_or(Ok(()), |wire| {
                        self.appservice_notify(AppServiceEvent::OnOpen, Some(wire.to_string()))
                    })
                })
            };
            if let Err(error) = told {
                error!("Failed to ask Logic for the first page: {}", error)
                    .with_appid(self.appid.clone());
            }
        }
        let opens = (startup_options.path.clone(), startup_options.query.clone());
        let first = self.await_first_page(opens, ask.is_some(), names_page, request);
        startup_options.path = first.path.clone();
        startup_options.query = first.query.clone();

        // Create native PageInstance + WebView
        let page = self.page_to_present(&startup_options.path, Some(&startup_options.query));
        {
            let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
            state.startup_options.path = first.path.clone();
            state.startup_options.query = first.query.clone();
            state.presents = Some(first);
        }

        // Open UI
        let title = self.listing_name();

        // Seed the switcher graph before `show_lxapp` presents the webview:
        // present-first left the page on screen while the new row waited on
        // `set_active_main` + `present_layout`.
        let contract = self.platform.capabilities().presentation;
        let is_panel = matches!(
            startup_options.open_mode,
            lingxia_platform::traits::app_runtime::LxAppOpenMode::Panel
        );
        if contract.runtime_creates_first_page {
            let surface = if is_panel {
                PresentationKind::Panel
            } else {
                PresentationKind::Window
            };
            let query = (!startup_options.query.is_empty())
                .then(|| PageQueryInput::Raw(startup_options.query.clone()));
            self.create_page_instance(
                PageOwner::Scene(SceneId("system".to_string())),
                PageTarget::Path(startup_options.path.clone()),
                query,
                surface,
            )?;
        }

        // `WhenAlreadyListed`: a main that is already a switcher row (the
        // shell-opened home) is only brought forward by the graph.
        let activate = match contract.runtime_activates_main {
            MainActivation::Never => false,
            MainActivation::WhenAlreadyListed => self.main_surface_content(&self.appid).is_some(),
            MainActivation::Always => true,
        };
        let tray = self.in_tray();
        if !is_panel && activate && !tray {
            self.switch_main_to_this(startup_options.open_mode);
        }

        if matches!(
            startup_options.open_mode,
            lingxia_platform::traits::app_runtime::LxAppOpenMode::Sheet
                | lingxia_platform::traits::app_runtime::LxAppOpenMode::Normal
        ) {
            // At most one mobile sheet lxapp may be open at a time; opening a new
            // sheet or a full-screen lxapp dismisses any currently active sheet.
            let next_is_sheet = startup_options.open_mode
                == lingxia_platform::traits::app_runtime::LxAppOpenMode::Sheet;
            // A sheet opened without a calling lxapp (host control) goes above the one in front.
            let front = (next_is_sheet && startup_options.opener.is_none())
                .then(|| runtime_ops::get_current_lxapp().0);
            let prev = {
                let mut slot = active_sheet_slot()
                    .lock()
                    .unwrap_or_else(|err| err.into_inner());
                // Checked under the slot lock: an opener's close marks it closed before it
                // releases the slot, so either this sees it closed or that release sees this sheet.
                let next = if next_is_sheet {
                    let opener = match sheet_opener(&startup_options)? {
                        Some(opener) => opener,
                        None => front.unwrap_or_default(),
                    };
                    Some(ActiveSheet {
                        appid: self.appid.clone(),
                        opener,
                    })
                } else {
                    None
                };
                std::mem::replace(&mut *slot, next)
            };
            if let Some(other) = prev.filter(|sheet| sheet.appid != self.appid) {
                // Another sheet or a full-screen open takes its place.
                notify_sheet_closed(&other.appid, "replaced");
                let _ = runtime_ops::close_lxapp(&other.appid);
            }
        }

        let shown = self.platform.show_lxapp(ShowLxApp {
            appid: self.appid.clone(),
            title,
            webtag: page.webtag().key().to_string(),
            session_id: self.session.id,
            open_mode: startup_options.open_mode,
            panel_id: startup_options.panel_id.clone(),
            sheet: startup_options.sheet,
        });
        if shown.is_err() {
            // A sheet that never showed must not stay claimed for its opener's close.
            let _ = release_active_sheet(&self.appid);
        }
        shown?;
        if tray && !startup_options.start_only {
            self.platform
                .request_lxapp_main_activation(&self.appid, true);
        }

        if contract.runtime_creates_first_page && !is_panel {
            self.sync_host_ui();
        }
        Ok(())
    }

    /// The page at `path` for the host to show, with the params `query`. One that Logic has put
    /// on the stack keeps its own: once the lxapp is open, the page asked for opens over it.
    fn page_to_present(&self, path: &str, query: Option<&str>) -> PageInstance {
        let on_stack = self.get_page_stack_pages().into_iter().rev();
        let mut on_stack =
            on_stack.filter(|page| crate::startup::page_paths_match(&page.path(), path));
        on_stack.next().unwrap_or_else(|| {
            let page = self.get_or_create_page(path);
            if let Some(query) = query {
                page.set_query(query.to_owned());
            }
            page
        })
    }

    /// Claim the app's one live shell region. Returning `true` means this call
    /// created the claim and therefore owns rollback if platform open fails.
    fn claim_open_region(&self, requested: LxAppOpenRegion) -> Result<bool, lingxia_error::Error> {
        let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
        match state.open_region {
            None => {
                state.open_region = Some(requested);
                Ok(true)
            }
            Some(current) if current == requested => Ok(false),
            Some(current) => Err(lingxia_error::Error::invalid_state(format!(
                "lxapp '{}' is already open as {}; close it before opening as {}",
                self.appid,
                current.as_str(),
                requested.as_str()
            ))
            .with_reason("appOpenInOtherRole")),
        }
    }

    fn release_open_region(&self, expected: LxAppOpenRegion) {
        let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
        if state.open_region == Some(expected) {
            state.open_region = None;
        }
    }

    pub(crate) fn clear_open_region(&self) {
        self.state
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .open_region = None;
    }

    pub(crate) fn current_open_region(&self) -> Option<LxAppOpenRegion> {
        self.state
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .open_region
    }

    /// Host surface id currently used for an aside presentation.
    pub fn open_panel_id(&self) -> Option<String> {
        let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        (state.open_region == Some(LxAppOpenRegion::Aside))
            .then(|| state.startup_options.panel_id.trim().to_string())
            .filter(|panel_id| !panel_id.is_empty())
    }

    #[doc(hidden)]
    pub fn require_version(
        &self,
        channel: Channel,
        version: &str,
    ) -> Result<(), lingxia_error::Error> {
        if self.release_type() != channel || self.config().version != version.trim() {
            return Err(lingxia_error::Error::invalid_state(format!(
                "requested {channel}@{version} is not active; close the current session and retry"
            )));
        }
        Ok(())
    }

    /// Navigates to another LxApp (forward navigation).
    ///
    /// If the provided path is empty, it will navigate to the target app's initial route.
    /// If the navigation stack is already full, this operation will be ignored.
    ///
    /// This is a forward navigation that will push the target app onto the navigation stack.
    /// The initial state of the target app is controlled by the `options` parameter.
    /// If the app navigation stack is full, this operation will be ignored.
    ///
    /// # Arguments
    ///
    /// * `appid` - The ID of the target `LxApp` to navigate to.
    /// * `options` - The startup options for the target app.
    pub fn navigate_to(
        &self,
        appid: String,
        options: LxAppStartupOptions,
    ) -> Result<(), lingxia_error::Error> {
        refuse_registered_owner(&appid)?;
        if let Some(manager) = get_lxapps_manager() {
            // Cancel any pending destroy for the target app since it is about to be opened.
            manager.cancel_delayed_destroy(&appid);

            if manager.is_lxapp_stack_full() {
                warn!(
                    "LxApp navigation stack is full (capacity: {}). Cannot navigate to app: {}",
                    get_num_workers(),
                    appid
                );
                return Ok(());
            }

            let mut options = options;
            if options.open_mode == lingxia_platform::traits::app_runtime::LxAppOpenMode::Sheet {
                options.opener = self.self_weak.get().cloned();
            }
            options.caller = self.self_weak.get().cloned();
            let app = manager.for_open(&appid, &options)?;
            if options.open_mode == lingxia_platform::traits::app_runtime::LxAppOpenMode::Sheet
                && app.platform.reports_sheet_presented()
            {
                app.sheet_rising.send_replace(true);
            }
            app.open(options)?;
        }
        Ok(())
    }

    /// Navigates back to the previous LxApp in the history stack.
    pub fn navigate_back(&self) -> Result<(), lingxia_error::Error> {
        // The on_lxapp_closed delegate will then handle removing it from the navigation stack.
        // The underlying UI framework should detect the app closure and automatically display the new app at the top of the stack.
        self.platform
            .hide_lxapp(self.appid.clone(), self.session.id)?;
        Ok(())
    }

    /// The host reports this session's app sheet laid out and done rising.
    pub fn on_sheet_presented(&self, session_id: LxAppSessionId) {
        if session_id == self.session_id() {
            self.sheet_rising.send_replace(false);
        }
    }

    /// Resolves once the host reports the sheet being opened presented, or the session
    /// ends first. Immediate when no sheet open is under way.
    pub async fn wait_sheet_presented(&self) {
        // Generous for a cold start before the rise; past it the host dropped the open.
        const BOUND: std::time::Duration = std::time::Duration::from_secs(10);
        let mut rising = self.sheet_rising.subscribe();
        let wait = self.session.while_alive(rising.wait_for(|rising| !*rising));
        if tokio::time::timeout(BOUND, wait).await.is_err() {
            warn!(
                "[{}] the host never reported its sheet presented",
                self.appid
            );
            self.sheet_rising.send_replace(false);
        }
    }

    /// Resolves once `App.onLaunch` has settled for the current launch.
    pub async fn wait_launch_settled(&self) {
        let mut settled = self.launch_settled.subscribe();
        while !*settled.borrow_and_update() {
            if settled.changed().await.is_err() {
                return;
            }
        }
    }

    /// Restarts the current LxApp with cleanup + reopen.
    /// This offloads the sequence to the service executor to avoid blocking JS worker.
    pub fn restart(&self) -> Result<(), lingxia_error::Error> {
        refuse_registered_owner(&self.appid)?;
        let _admission = self
            .admission
            .get()
            .map(|gate| gate.enter(&self.appid))
            .transpose()?;
        let from_session = self.session.id;
        let current_status = self.status();

        match current_status {
            // If restart is requested during Opening (e.g. applyUpdate in onLaunch),
            // queue it and consume once on_lxapp_opened finalizes status=Opened.
            LxAppSessionStatus::Opening
            | LxAppSessionStatus::Closed
            | LxAppSessionStatus::Closing => {
                self.pending_restart_request.store(true, Ordering::SeqCst);
                return Ok(());
            }
            LxAppSessionStatus::Opened => {}
            LxAppSessionStatus::Restarting => return Ok(()),
        }

        // Prevent overlapping restarts from races with other state transitions.
        if !self.cas_status(LxAppSessionStatus::Opened, LxAppSessionStatus::Restarting) {
            let current = self.status();
            if current == LxAppSessionStatus::Opening {
                self.pending_restart_request.store(true, Ordering::SeqCst);
            }
            return Ok(());
        }
        self.pending_restart_request.store(false, Ordering::SeqCst);
        crate::host::notify_app_reset(&self.appid);

        // Mark the session restart-closing so a premature reopen can't pre-create
        // its pages on the dying worker; the recreated instance starts clean.
        self.restart_closing_session
            .store(from_session, Ordering::SeqCst);

        if let Err(e) = self.platform.hide_lxapp(self.appid.clone(), from_session) {
            error!(
                "Restart transition: failed to request close for session {}: {}",
                from_session, e
            )
            .with_appid(self.appid.clone());
        }

        // Always relaunch where it starts, but keep the region (aside/panel vs main) so
        // applyUpdate does not promote a panel guest into the main slot.
        let relaunch_path = self.named_start().unwrap_or_default();
        let (open_mode, panel_id, sheet) = {
            let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            (
                state.startup_options.open_mode,
                state.startup_options.panel_id.clone(),
                state.startup_options.sheet,
            )
        };
        let appid = self.appid.clone();
        let release_type = self.release_type;
        std::mem::drop(crate::executor::spawn(async move {
            let wait_deadline = Instant::now() + Duration::from_millis(1500);
            loop {
                let Some(current) = crate::lxapp::try_get(&appid) else {
                    break;
                };

                if current.session_id() != from_session {
                    return;
                }

                if current.status() == LxAppSessionStatus::Closed {
                    break;
                }

                if Instant::now() >= wait_deadline {
                    warn!(
                        "Restart transition: close wait timeout for session {}, forcing recreate",
                        from_session
                    )
                    .with_appid(appid.clone());
                    break;
                }

                time::sleep(Duration::from_millis(20)).await;
            }

            // 1) Replace LxApp instance in manager with a brand new one for this appid.
            if let Some(manager) = get_lxapps_manager() {
                let new_app = match manager
                    .recreate_lxapp(appid.clone(), release_type, from_session)
                    .await
                {
                    Ok(app) => app,
                    Err(e) => {
                        error!("Failed to recreate lxapp after restart: {}", e)
                            .with_appid(appid.clone());
                        manager.open_home_after_failed_restart(&appid);
                        return;
                    }
                };

                // 2) Initialize startup options for the new app session and open it.
                let options = LxAppStartupOptions::new(&relaunch_path)
                    .start_only()
                    .set_release_type(release_type)
                    .set_open_mode(open_mode)
                    .set_panel_id(panel_id)
                    .set_sheet(sheet);
                if let Err(e) = new_app.open(options) {
                    error!("Failed to start lxapp after restart: {}", e);
                    manager.open_home_after_failed_restart(&appid);
                }
            }
            // Status will be driven back to Opened by on_lxapp_opened delegate after reopen.
        }));
        Ok(())
    }

    pub fn get_lxapp_info(&self) -> config::LxAppInfo {
        self.config().get_lxapp_info(self.release_type.as_str())
    }

    /// Name shown in host chrome. The registry record wins; the package
    /// `appName` is only the fallback when the registry has never answered.
    pub fn listing_name(&self) -> String {
        registry::display_name(&self.appid).unwrap_or_else(|| self.get_lxapp_info().app_name)
    }
}

/// Whether `icon` is shaped like a chrome icon an lxapp may name: a bundled
/// relative path or an `lx://` path. Resolve it with
/// [`LxApp::resolve_accessible_path`].
pub fn is_declared_icon_reference(icon: &str) -> bool {
    let icon = icon.trim();
    if icon.starts_with("lx://") {
        return true;
    }
    let path = Path::new(icon);
    !(has_uri_scheme(icon)
        || path.is_absolute()
        || path.components().any(|component| {
            matches!(
                component,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        }))
}

fn has_uri_scheme(value: &str) -> bool {
    let Some((scheme, _)) = value.split_once(':') else {
        return false;
    };
    !scheme.is_empty()
        && scheme.as_bytes()[0].is_ascii_alphabetic()
        && scheme
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
}

/// Service env whose installs and data are in use; each env keeps its own.
/// The host's list with `display` as the host language.
fn with_host_language(display: &str) -> Vec<String> {
    let mut preferred = display_language_preferences();
    if !preferred.iter().any(|tag| tag == display) {
        preferred.push(display.to_string());
    }
    preferred
}

/// `preferred` narrowed to `languages`; the most preferred itself when `languages` is empty.
fn narrowed<S: AsRef<str>>(preferred: &[S], languages: &[String]) -> String {
    localized_text::narrow(preferred, languages)
        .or_else(|| preferred.first().map(AsRef::as_ref))
        .unwrap_or_default()
        .to_string()
}

pub(crate) fn service_env_scope() -> lingxia_host_config::AppEnv {
    #[cfg(test)]
    if let Some(scope) = test_service_env_scope::current() {
        return scope;
    }
    lingxia_host_config::service_env()
}

#[cfg(test)]
pub(crate) mod test_service_env_scope {
    use lingxia_host_config::AppEnv;
    use std::cell::Cell;

    thread_local! {
        static SCOPE: Cell<Option<AppEnv>> = const { Cell::new(None) };
    }

    pub(crate) fn current() -> Option<AppEnv> {
        SCOPE.with(Cell::get)
    }

    /// Run `body` on this thread as if the service env were `scope`.
    pub(crate) fn with<T>(scope: AppEnv, body: impl FnOnce() -> T) -> T {
        let previous = SCOPE.with(|cell| cell.replace(Some(scope)));
        let result = body();
        SCOPE.with(|cell| cell.set(previous));
        result
    }
}

/// Stable id for lxapp-scoped installs and data: appid, channel, device, and
/// the service env scope.
pub(crate) fn lxapp_fingermark(lxappid: &str, release_type: Channel) -> String {
    let device_fp = match crate::provider::get_provider().get_fingerprint() {
        Ok(fp) => fp,
        Err(e) => {
            warn!("Device fingerprint unavailable: {}", e);
            String::new()
        }
    };
    fingermark_of(lxappid, release_type, &device_fp, service_env_scope())
}

fn fingermark_of(
    lxappid: &str,
    release_type: Channel,
    device_fp: &str,
    scope: lingxia_host_config::AppEnv,
) -> String {
    let combined = format!(
        "{}|{}|{}|{}",
        lxappid,
        release_type.as_str(),
        device_fp,
        scope.as_str()
    );
    let mut hasher = DefaultHasher::new();
    combined.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

/// An lxapp a test opened, shut down when the test drops it. Its pages hold it,
/// so one left open keeps its own Logic worker pool alive for the rest of the run.
#[cfg(test)]
pub(crate) struct TestApp(pub(crate) Arc<LxApp>);

#[cfg(test)]
impl std::ops::Deref for TestApp {
    type Target = Arc<LxApp>;
    fn deref(&self) -> &Arc<LxApp> {
        &self.0
    }
}

#[cfg(test)]
impl Drop for TestApp {
    fn drop(&mut self) {
        let _ = self.0.shutdown_with_options(true);
    }
}

#[cfg(test)]
mod ended_grant_tests {
    use super::{TransientPathKind, is_ended_transient_grant};

    fn grants(token: &str) -> Option<TransientPathKind> {
        match token {
            "dir" => Some(TransientPathKind::Directory),
            "file" => Some(TransientPathKind::File),
            _ => None,
        }
    }

    #[test]
    fn only_a_well_formed_temp_grant_that_no_longer_resolves_has_ended() {
        for ended in [
            "lx://temp/gone",
            "lx://temp/gone/photos",
            "lx://temp/dir/photos",
            "lx://temp/dir/photos/2026",
        ] {
            assert!(is_ended_transient_grant(ended, grants), "{ended}");
        }
        for malformed in [
            "lx://temp/file/child",
            "lx://temp/dir/../escape",
            "lx://temp/dir/a:b",
            "lx://temp/gone/../x",
            "lx://temp/gone/a:b",
            "lx://temp/gone?x=1",
            "lx://temp/",
            "lx://lxapp/other.app/docs",
            "lx://userdata/a:b",
            "lx://userdata/../x",
            "/tmp/x",
        ] {
            assert!(!is_ended_transient_grant(malformed, grants), "{malformed}");
        }
    }
}

#[cfg(test)]
mod session_temp_tests {
    use super::session_temp_dir_name;

    #[test]
    fn a_session_temp_dir_is_this_processs_alone() {
        let first = session_temp_dir_name(1);
        assert_eq!(first, session_temp_dir_name(1), "stable within the process");
        assert_ne!(
            first, "1",
            "never the bare id a killed run's session also had"
        );
        assert_ne!(first, session_temp_dir_name(2));
        assert!(first.ends_with("-1"), "{first}");
    }
}

#[cfg(test)]
mod fingermark_tests {
    use super::*;
    use lingxia_host_config::AppEnv;

    #[test]
    fn each_service_env_gets_its_own_fingermark() {
        assert_ne!(
            fingermark_of("app.one", Channel::Release, "device-1", AppEnv::Prod),
            fingermark_of("app.one", Channel::Release, "device-1", AppEnv::Dev)
        );
    }
}

impl Drop for LxApp {
    fn drop(&mut self) {
        // Don't destroy home app
        if self.is_home_lxapp {
            return;
        }
        // At this point all strong Arc references have been released. Explicit shutdown
        // should have been invoked via restart, navigate_back, or LRU eviction paths.
        // Avoid calling shutdown() here to prevent accidentally targeting a newer
        // instance with the same appid after restart.
        info!("Dropping LxApp").with_appid(self.appid.clone());
    }
}

/// The shell region an OPEN lxapp currently occupies. One lxapp lives in
/// exactly one region (main or aside); the shell never silently copies or
/// moves an instance between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LxAppOpenRegion {
    Main,
    Aside,
    Sheet,
}

impl LxAppOpenRegion {
    /// Stable API spelling used in diagnostics and surface metadata.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Aside => "aside",
            Self::Sheet => "sheet",
        }
    }
}

impl From<lingxia_platform::traits::app_runtime::LxAppOpenMode> for LxAppOpenRegion {
    fn from(mode: lingxia_platform::traits::app_runtime::LxAppOpenMode) -> Self {
        match mode {
            lingxia_platform::traits::app_runtime::LxAppOpenMode::Panel => Self::Aside,
            lingxia_platform::traits::app_runtime::LxAppOpenMode::Normal => Self::Main,
            lingxia_platform::traits::app_runtime::LxAppOpenMode::Sheet => Self::Sheet,
        }
    }
}

static IN_FRONT: AtomicBool = AtomicBool::new(true);

/// The host app came to the front or left it. Desktop hosts report neither and count as in front.
pub fn set_app_in_front(in_front: bool) {
    IN_FRONT.store(in_front, Ordering::Relaxed);
}

pub(crate) fn is_app_in_front() -> bool {
    IN_FRONT.load(Ordering::Relaxed)
}

/// `None` means the app owns no live shell presentation. Region ownership is
/// independent from visibility: hide/show keeps the claim; close releases it.
pub fn open_region(appid: &str) -> Option<LxAppOpenRegion> {
    let app = runtime_registry::try_get(appid)?;
    app.current_open_region()
}

/// How a surface is on screen right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellPresentation {
    /// The active main.
    Main,
    /// A main the user switched away from.
    Background,
    /// An aside docked beside the main.
    Dock,
    /// An aside covering the main (a compact window, no room to dock, or
    /// maximized).
    Overlay,
    /// An aside that is not on screen (collapsed, or another tab of its slot).
    Hidden,
}

impl ShellPresentation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Background => "background",
            Self::Dock => "dock",
            Self::Overlay => "overlay",
            Self::Hidden => "hidden",
        }
    }

    /// Whether the user can see it.
    pub const fn shown(self) -> bool {
        matches!(self, Self::Main | Self::Dock | Self::Overlay)
    }
}

/// Where an lxapp is presented now: its region, the shell surface that shows
/// it, how that surface is on screen, and the window's size class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellPresence {
    pub region: LxAppOpenRegion,
    /// The shell surface presenting the app: its app id for a main or a
    /// runtime aside, a declared surface's own id otherwise.
    pub surface_id: String,
    pub presentation: ShellPresentation,
    pub size_class: lingxia_surface::SizeClass,
}

/// The single active mobile sheet and the main it was opened above.
struct ActiveSheet {
    appid: String,
    opener: String,
}

/// Tracked here rather than by iterating `manager.lxapps` under nested lifecycle locks.
fn active_sheet_slot() -> &'static std::sync::Mutex<Option<ActiveSheet>> {
    static ACTIVE_SHEET: std::sync::OnceLock<std::sync::Mutex<Option<ActiveSheet>>> =
        std::sync::OnceLock::new();
    ACTIVE_SHEET.get_or_init(|| std::sync::Mutex::new(None))
}

/// The lxapp the sheet `options` opens goes above, when the open named one. Rejects
/// `E_INVALID_STATE` (`appClosed`) once that lxapp has closed: the sheet must not show
/// over whichever lxapp is in front by then.
fn sheet_opener(options: &LxAppStartupOptions) -> Result<Option<String>, lingxia_error::Error> {
    let Some(opener) = options.opener.as_ref() else {
        return Ok(None);
    };
    match opener.upgrade() {
        Some(app)
            if !app.session.is_retired()
                && !matches!(
                    app.status(),
                    LxAppSessionStatus::Closed | LxAppSessionStatus::Closing
                ) =>
        {
            Ok(Some(app.appid.clone()))
        }
        _ => Err(lingxia_error::Error::invalid_state(
            "the lxapp that opened this sheet closed before it showed",
        )
        .with_reason("appClosed")),
    }
}

/// Tell the opener's `AppSurface` handle that the sheet showing `appid` closed.
pub(crate) fn notify_sheet_closed(appid: &str, reason: &str) {
    surface::notify_surface_close_observer(appid, reason);
}

/// Forget `appid` as the active sheet; when `appid` is the sheet's opener,
/// return the sheet so the caller closes it too.
pub(crate) fn release_active_sheet(appid: &str) -> Option<String> {
    let mut slot = active_sheet_slot()
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    match slot.as_ref() {
        Some(sheet) if sheet.appid == appid => {
            *slot = None;
            None
        }
        Some(sheet) if sheet.opener == appid => slot.take().map(|sheet| sheet.appid),
        _ => None,
    }
}

/// The app's [`ShellPresence`], read from the window's surface graph at the
/// moment of the call — the single source of truth the shells render — so it
/// follows every move the user makes. `None` when the app owns no live shell
/// presentation.
pub fn shell_presence(appid: &str) -> Option<ShellPresence> {
    let app = runtime_registry::try_get(appid)?;
    let region = app.current_open_region()?;
    // A sheet floats above the shell's surface graph.
    let surface_id = match region {
        LxAppOpenRegion::Main => appid.to_string(),
        LxAppOpenRegion::Aside => app.open_panel_id().unwrap_or_else(|| appid.to_string()),
        LxAppOpenRegion::Sheet => return None,
    };
    let plan = app.surface_derived_layout()?;
    let presentation = match region {
        LxAppOpenRegion::Main if plan.active_main_id.as_deref() == Some(appid) => {
            ShellPresentation::Main
        }
        // A handheld keeps no active main in the graph: the top of the stack shows.
        LxAppOpenRegion::Main
            if app.platform.capabilities().desktop.is_none() && get_current_lxapp().0 == appid =>
        {
            ShellPresentation::Main
        }
        LxAppOpenRegion::Main => ShellPresentation::Background,
        LxAppOpenRegion::Aside => plan
            .aside_slots
            .iter()
            .find(|slot| {
                slot.visible
                    && !slot.collapsed
                    && slot.active_child.as_deref() == Some(surface_id.as_str())
            })
            .map(|slot| {
                if slot.overlay {
                    ShellPresentation::Overlay
                } else {
                    ShellPresentation::Dock
                }
            })
            .unwrap_or(ShellPresentation::Hidden),
        LxAppOpenRegion::Sheet => return None,
    };
    Some(ShellPresence {
        region,
        surface_id,
        presentation,
        size_class: plan.size_class,
    })
}

#[cfg(test)]
mod startup_cancellation_tests {
    use super::LxAppSession;

    #[test]
    fn shutdown_interrupts_pending_startup_and_drops_its_waiter() {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(async {
                let session = LxAppSession::new();
                let (sender, receiver) = tokio::sync::oneshot::channel::<()>();
                let executed = std::cell::Cell::new(false);
                let startup = session.while_alive(async {
                    receiver.await.unwrap();
                    executed.set(true);
                });
                tokio::pin!(startup);
                assert!(futures::poll!(&mut startup).is_pending());
                session.cancel();
                assert_eq!(startup.await, None);
                assert!(!executed.get());
                assert!(sender.send(()).is_err());
            });
    }

    #[test]
    fn reopening_a_closed_instance_rearms_it_and_leaves_the_closed_run_cancelled() {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(async {
                let session = LxAppSession::new();
                let (sender, receiver) = tokio::sync::oneshot::channel::<()>();
                let closing = session.while_alive(receiver);
                tokio::pin!(closing);
                assert!(futures::poll!(&mut closing).is_pending());
                session.cancel();
                // The manager keeps a closed instance around; the next open reuses it.
                session.revive();
                assert!(!session.is_cancelled());
                assert_eq!(closing.await, None);
                assert!(sender.send(()).is_err());
                assert_eq!(session.while_alive(async { 42 }).await, Some(42));
            });
    }

    #[test]
    fn cancellation_wins_over_ready_startup_and_does_not_affect_replacement() {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(async {
                let old = LxAppSession::new();
                old.cancel();
                let executed = std::cell::Cell::new(false);
                assert_eq!(
                    old.while_alive(async {
                        executed.set(true);
                    })
                    .await,
                    None
                );
                assert!(!executed.get());
                let replacement = LxAppSession::new();
                assert_eq!(replacement.while_alive(async { 42 }).await, Some(42));
                assert_ne!(old.id, replacement.id);
            });
    }

    #[test]
    fn cancellation_during_source_resolution_discards_the_result() {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(async {
                let session = LxAppSession::new();
                assert_eq!(session.while_alive(async {}).await, Some(()));
                let source = session
                    .while_alive(async {
                        session.cancel();
                        "must not evaluate"
                    })
                    .await;
                assert_eq!(source, None);
            });
    }
}

#[cfg(test)]
mod delayed_destroy_tests {
    use super::*;
    use tokio::sync::oneshot::error::TryRecvError;

    fn class_test_runtime() -> Arc<Platform> {
        let root = std::env::temp_dir().join(format!("lingxia-lxapp-class-{}", Uuid::new_v4()));
        Arc::new(
            Platform::new(
                root.join("data").display().to_string(),
                root.join("cache").display().to_string(),
                "en-US".to_string(),
            )
            .expect("test platform"),
        )
    }

    #[test]
    fn native_close_recall_does_not_duplicate_the_landing_page() {
        use crate::delegate::LxAppDelegate;
        let _host = crate::headless_views();
        let appid = format!("app.lingxia.close-recall.{}", Uuid::new_v4());
        register_synthetic_lxapp(appid.clone());
        let runtime = class_test_runtime();
        let manager = LxApps::new((*runtime).clone(), LxAppWorkers::init(1).unwrap(), 2);
        let app = manager
            .ensure_lxapp(appid.clone(), Channel::Release)
            .unwrap();
        let path = "pages/home/index";
        let page = crate::page::PageInstance::new_headless(appid.clone(), path.into(), &app);
        app.state
            .lock()
            .unwrap()
            .pages_by_id
            .lock()
            .unwrap()
            .insert(page.instance_id_string(), page.clone());
        app.pin_page_path(&page);

        for _ in 0..3 {
            app.clone().on_lxapp_opened(path.into(), app.session_id());
            assert_eq!(app.get_page_stack_size(), 1, "recall has one landing page");

            app.on_lxapp_closed(app.session_id() + 1);
            assert_eq!(
                app.get_page_stack_size(),
                1,
                "stale close preserves history"
            );
            assert_eq!(app.status(), LxAppSessionStatus::Opened);

            app.on_lxapp_closed(app.session_id());
            assert_eq!(
                app.get_page_stack_size(),
                0,
                "native close discards history"
            );
            assert!(!app.session.is_cancelled(), "close preserves cached Logic");
            let recalled = manager
                .ensure_lxapp(appid.clone(), Channel::Release)
                .unwrap();
            assert!(Arc::ptr_eq(&app, &recalled));
        }
        manager.retire_lxapp(&appid).unwrap();
    }

    #[test]
    fn a_first_page_keeps_the_params_of_its_open_when_the_host_reports_it() {
        use crate::delegate::LxAppDelegate;
        let _host = crate::headless_views();
        let runtime = class_test_runtime();
        let manager = LxApps::new((*runtime).clone(), LxAppWorkers::init(1).unwrap(), 2);
        let path = "pages/home/index";
        let with_query = "pages/home/index?id=9";
        for (opened, reported, id) in [
            (true, path, serde_json::json!("8")),
            // The layout shows the declared main while a tap for the same page opens.
            (true, with_query, serde_json::json!("8")),
            // The host shows it again by itself: these are the params of an open before the close.
            (false, path, serde_json::Value::Null),
        ] {
            let appid = format!("app.lingxia.open-params.{}", Uuid::new_v4());
            register_synthetic_lxapp(appid.clone());
            let app = manager
                .ensure_lxapp(appid.clone(), Channel::Release)
                .unwrap();
            let page = crate::page::PageInstance::new_headless(appid.clone(), path.into(), &app);
            page.set_query("id=8".into());
            {
                let mut state = app.state.lock().unwrap();
                state.presents = opened.then(|| launch::FirstPage {
                    number: 0,
                    path: path.to_string(),
                    query: String::new(),
                    chosen: false,
                    start: true,
                });
                let mut pages = state.pages_by_id.lock().unwrap();
                pages.insert(page.instance_id_string(), page.clone());
            }
            app.clone()
                .on_lxapp_opened(reported.into(), app.session_id());
            assert_eq!(
                page.automation_state().query["id"],
                id,
                "{opened}, {reported}"
            );
            manager.retire_lxapp(&appid).unwrap();
        }
    }

    #[test]
    fn an_lxapp_that_is_not_open_or_has_no_such_page_is_not_asked_for_it() {
        use crate::delegate::LxAppDelegate;
        let _host = crate::headless_views();
        let appid = format!("app.lingxia.reopen.{}", Uuid::new_v4());
        register_synthetic_lxapp(appid.clone());
        let runtime = class_test_runtime();
        let manager = LxApps::new((*runtime).clone(), LxAppWorkers::init(1).unwrap(), 2);
        let app = manager
            .ensure_lxapp(appid.clone(), Channel::Release)
            .unwrap();
        let path = "pages/home/index";
        let page = crate::page::PageInstance::new_headless(appid.clone(), path.into(), &app);
        app.state
            .lock()
            .unwrap()
            .pages_by_id
            .lock()
            .unwrap()
            .insert(page.instance_id_string(), page.clone());
        app.pin_page_path(&page);
        app.clone().on_lxapp_opened(path.into(), app.session_id());

        let ask = |page| LxAppStartupOptions::for_page(page, None).unwrap();
        assert!(app.deliver_reopen(ask(None)).is_err());
        app.state.lock().unwrap().open_region = Some(LxAppOpenRegion::Aside);
        app.deliver_reopen(ask(None)).unwrap();
        assert!(matches!(
            app.deliver_reopen(ask(Some("nowhere"))),
            Err(error) if error.is(lingxia_error::code::NOT_FOUND)
        ));

        app.state.lock().unwrap().open_region = None;
        manager.retire_lxapp(&appid).unwrap();
    }

    #[test]
    fn a_host_that_cannot_move_a_live_lxapp_refuses_before_changing_anything() {
        use lingxia_platform::traits::app_runtime::{LxAppOpenMode, LxAppRegionMoves};
        let _host = crate::headless_views();
        let appid = format!("app.lingxia.region-move.{}", Uuid::new_v4());
        register_synthetic_lxapp(appid.clone());
        let runtime = class_test_runtime();
        let manager = LxApps::new((*runtime).clone(), LxAppWorkers::init(1).unwrap(), 2);
        let app = manager
            .ensure_lxapp(appid.clone(), Channel::Release)
            .unwrap();
        app.state.lock().unwrap().open_region = Some(LxAppOpenRegion::Main);

        for region in [LxAppOpenRegion::Aside, LxAppOpenRegion::Main] {
            assert!(matches!(
                app.move_to_region_on(LxAppRegionMoves::Unsupported, region, Some("left")),
                Err(error) if error.is(lingxia_error::code::NOT_SUPPORTED)
            ));
        }
        assert_eq!(app.current_open_region(), Some(LxAppOpenRegion::Main));
        assert_eq!(app.open_panel_id(), None);
        assert!(app.presentation_open_lock.try_lock().is_ok());

        // A drag never waits on an open or move holding the guard.
        {
            let _open = app.presentation_open_lock.lock().unwrap();
            assert!(matches!(
                app.demote_main_to_aside(""),
                Err(error) if error.is(lingxia_error::code::INVALID_STATE)
            ));
        }
        assert_eq!(app.current_open_region(), Some(LxAppOpenRegion::Main));

        // A rollback restores only the region its own move wrote.
        let aside_startup = (LxAppOpenMode::Panel, appid.clone());
        app.state.lock().unwrap().open_region = None;
        app.roll_back_region(
            LxAppOpenRegion::Main,
            LxAppOpenRegion::Aside,
            aside_startup.clone(),
        );
        assert_eq!(app.current_open_region(), None, "a close that landed stays");
        app.state.lock().unwrap().open_region = Some(LxAppOpenRegion::Main);
        app.roll_back_region(LxAppOpenRegion::Main, LxAppOpenRegion::Aside, aside_startup);
        assert_eq!(app.current_open_region(), Some(LxAppOpenRegion::Aside));
        assert_eq!(app.open_panel_id().as_deref(), Some(appid.as_str()));

        app.state.lock().unwrap().open_region = None;
        manager.retire_lxapp(&appid).unwrap();
    }

    #[test]
    fn a_host_close_landing_on_a_quick_reopen_is_ignored_but_a_failed_first_open_releases() {
        let _host = crate::headless_views();
        let appid = format!("app.lingxia.close-echo.{}", Uuid::new_v4());
        register_synthetic_lxapp(appid.clone());
        let runtime = class_test_runtime();
        let manager = LxApps::new((*runtime).clone(), LxAppWorkers::init(1).unwrap(), 2);
        let app = manager
            .ensure_lxapp(appid.clone(), Channel::Release)
            .unwrap();
        // A first open the host could not present releases it.
        app.set_status(LxAppSessionStatus::Opening);
        crate::delegate::LxAppDelegate::on_lxapp_closed(&app, app.session_id());
        assert_eq!(app.status(), LxAppSessionStatus::Closed);

        // The reopen keeps the session id; the host has not shown it yet.
        app.app_launch_dispatched.store(true, Ordering::SeqCst);
        app.set_status(LxAppSessionStatus::Opening);
        crate::delegate::LxAppDelegate::on_lxapp_closed(&app, app.session_id());
        assert_eq!(app.status(), LxAppSessionStatus::Opening);

        app.set_status(LxAppSessionStatus::Opened);
        crate::delegate::LxAppDelegate::on_lxapp_closed(&app, app.session_id());
        assert_eq!(app.status(), LxAppSessionStatus::Closed);
        manager.retire_lxapp(&appid).unwrap();
    }

    #[test]
    fn a_webview_entry_page_makes_no_start_page() {
        let _host = crate::headless_views();
        let appid = format!("app.lingxia.start-webview.{}", Uuid::new_v4());
        register_synthetic_lxapp(appid.clone());
        let runtime = class_test_runtime();
        let manager = LxApps::new((*runtime).clone(), LxAppWorkers::init(1).unwrap(), 2);
        let app = manager
            .ensure_lxapp(appid.clone(), Channel::Release)
            .unwrap();
        *app.config.lock().unwrap() = config::LxAppConfig::from_value(serde_json::json!({
            "version": "1.0.0",
            "logic": false,
            "pages": [{ "name": "start", "path": "pages/start" }]
        }))
        .unwrap();
        assert_eq!(app.create_browser_start_instance(None).unwrap(), None);
        assert!(!app.has_live_browser_start_instance());
        manager.retire_lxapp(&appid).unwrap();
    }

    #[test]
    fn a_start_page_after_the_web_ui_closed_runs_in_its_rearmed_session() {
        let _host = crate::headless_views();
        let appid = format!("app.lingxia.start-closed.{}", Uuid::new_v4());
        register_synthetic_lxapp(appid.clone());
        let runtime = class_test_runtime();
        let manager = LxApps::new((*runtime).clone(), LxAppWorkers::init(1).unwrap(), 2);
        let app = manager
            .ensure_lxapp(appid.clone(), Channel::Release)
            .unwrap();
        *app.config.lock().unwrap() = config::LxAppConfig::from_value(serde_json::json!({
            "version": "1.0.0",
            "logic": true,
            "renderer": "gpu",
            "pages": [{ "name": "start", "path": "pages/start" }]
        }))
        .unwrap();
        // What closing the web UI's last window does: the session is cancelled, the app stays.
        app.shutdown_with_options(true).unwrap();
        app.set_status(LxAppSessionStatus::Closed);
        assert!(app.session.is_cancelled());

        let made = app.create_browser_start_instance(None);
        assert!(made.is_ok(), "{:?}", made.err());
        assert!(
            !app.session.is_cancelled(),
            "the start page re-arms the session"
        );
        manager.retire_lxapp(&appid).unwrap();
    }

    #[test]
    fn a_live_start_page_holds_its_session_open_past_the_window_close() {
        use crate::delegate::LxAppDelegate;
        let _host = crate::headless_views();
        let appid = format!("app.lingxia.start-hold.{}", Uuid::new_v4());
        register_synthetic_lxapp(appid.clone());
        let runtime = class_test_runtime();
        let manager = LxApps::new((*runtime).clone(), LxAppWorkers::init(1).unwrap(), 2);
        let app = manager
            .ensure_lxapp(appid.clone(), Channel::Release)
            .unwrap();
        *app.config.lock().unwrap() = config::LxAppConfig::from_value(serde_json::json!({
            "version": "1.0.0",
            "logic": false,
            "pages": [
                { "name": "settings", "path": "pages/settings" },
                { "name": "start", "path": "pages/start" }
            ]
        }))
        .unwrap();
        app.clone()
            .on_lxapp_opened("pages/settings".into(), app.session_id());
        let start = app
            .create_isolated_page_instance(
                PageOwner::Scene(SceneId(BROWSER_START_SCENE.to_string())),
                PageTarget::Name("start".to_string()),
                None,
                PresentationKind::Overlay,
                PageServiceCreator::Runtime,
            )
            .unwrap();

        let warmup = app.begin_tab_warmup();
        app.on_lxapp_closed(app.session_id());
        assert!(!app.is_current_warmup(&warmup), "no tab is made behind it");
        assert_eq!(
            app.status(),
            LxAppSessionStatus::Opened,
            "its routes stay granted"
        );
        assert_eq!(app.get_page_stack_size(), 0, "the window's pages go");

        // A reopen while held, then a second close: still held, and ending it needs no reopen.
        app.clone()
            .on_lxapp_opened("pages/settings".into(), app.session_id());
        app.on_lxapp_closed(app.session_id());
        assert_eq!(app.status(), LxAppSessionStatus::Opened);

        app.release_start_page_hold();
        assert_eq!(
            app.status(),
            LxAppSessionStatus::Opened,
            "the start page lives"
        );
        app.dispose_page_instance(&start.page_instance_id, CloseReason::Programmatic)
            .unwrap();
        app.release_start_page_hold();
        assert_eq!(
            app.status(),
            LxAppSessionStatus::Closed,
            "the last start page going ends the close it held off"
        );
        manager.retire_lxapp(&appid).unwrap();
    }

    #[test]
    fn the_last_lxapp_to_close_leaves_home_current() {
        let _host = crate::headless_views();
        let runtime = class_test_runtime();
        let manager = LxApps::new((*runtime).clone(), LxAppWorkers::init(1).unwrap(), 2);
        let home = format!("app.lingxia.link-home.{}", Uuid::new_v4());
        let mut app = LxApp::_new(
            home.clone(),
            runtime.clone(),
            LxAppWorkers::init(1).unwrap(),
            Channel::Release,
            AppSessionClass::ControlApp,
        );
        app.is_home_lxapp = true;
        manager.lxapps.insert(home.clone(), Arc::new(app));
        let [first, second, third] = ["first", "second", "third"].map(|name| {
            let appid = format!("app.lingxia.link-{name}.{}", Uuid::new_v4());
            register_synthetic_lxapp(appid.clone());
            manager.ensure_lxapp(appid, Channel::Release).unwrap()
        });

        // A link started the app here: home was never opened.
        manager.push_lxapp_stack(first.appid.clone());
        manager.push_lxapp_stack(second.appid.clone());
        manager.leave_stack(&second.appid);
        assert_eq!(manager.peek_lxapp_stack(), Some(first.appid.clone()));
        manager.leave_stack(&first.appid);
        assert_eq!(manager.peek_lxapp_stack(), Some(home.clone()));
        assert!(
            !manager.lxapps.get(&home).unwrap().is_opened(),
            "the host opens it, as at a start"
        );

        // A second report of the same close changes nothing, nor does home's own.
        manager.leave_stack(&first.appid);
        assert_eq!(manager.peek_lxapp_stack(), Some(home.clone()));
        manager.leave_stack(&home);
        assert_eq!(manager.peek_lxapp_stack(), None);

        // One that was not in front takes nothing's place.
        manager.leave_stack(&first.appid);
        assert_eq!(manager.peek_lxapp_stack(), None);

        // Uninstalled, or retired, while in front.
        manager.push_lxapp_stack(first.appid.clone());
        manager.destroy_lxapp_with_options(&first.appid, true);
        assert_eq!(manager.peek_lxapp_stack(), Some(home.clone()));
        manager.leave_stack(&home);
        manager.push_lxapp_stack(second.appid.clone());
        manager.retire_lxapp(&second.appid).unwrap();
        assert_eq!(manager.peek_lxapp_stack(), Some(home.clone()));
        manager.leave_stack(&home);

        // Not while the host ends its lxapps.
        manager.push_lxapp_stack(third.appid.clone());
        manager.admission.block(Default::default()).unwrap();
        manager.leave_stack(&third.appid);
        assert_eq!(manager.peek_lxapp_stack(), None);
        manager.retire_lxapp(&third.appid).unwrap();
    }

    #[test]
    fn a_reopened_lxapp_hands_its_unchanged_scheme_back_to_the_host() {
        use lingxia_platform::fake::Call;
        let _host = crate::headless_views();
        let appid = format!("app.lingxia.reopen-scheme.{}", Uuid::new_v4());
        register_synthetic_lxapp(appid.clone());
        let runtime = class_test_runtime();
        let manager = LxApps::new((*runtime).clone(), LxAppWorkers::init(1).unwrap(), 2);
        let app = manager
            .ensure_lxapp(appid.clone(), Channel::Release)
            .unwrap();
        app.set_status(LxAppSessionStatus::Opened);
        crate::delegate::LxAppDelegate::on_lxapp_closed(&app, app.session_id());
        assert_eq!(
            app.platform.calls_to("clear_lxapp_appearance").last(),
            Some(&Call::ClearAppearance { app: appid.clone() }),
            "close takes the scheme off the host"
        );
        let applied = || app.platform.calls_to("apply_lxapp_appearance");
        let before = applied().len();
        // Unchanged, the scheme is not re-resolved into a new one.
        assert!(app.adopt_host_appearance().is_none());
        assert_eq!(applied().len(), before);

        // The scheme goes back before presentation, which needs a host this test has not.
        let _ = app.open(LxAppStartupOptions::new(""));
        let dark = app.appearance_state().resolved.is_dark();
        assert!(applied().len() > before);
        assert_eq!(
            applied().last(),
            Some(&Call::ApplyAppearance {
                app: appid.clone(),
                dark
            })
        );
        manager.retire_lxapp(&appid).unwrap();
    }

    #[test]
    fn capsule_closed_app_is_recallable_but_retired_app_gets_a_new_session() {
        let _host = crate::headless_views();
        let appid = format!("app.lingxia.retirement.{}", Uuid::new_v4());
        register_synthetic_lxapp(appid.clone());
        let runtime = class_test_runtime();
        let manager = LxApps::new((*runtime).clone(), LxAppWorkers::init(1).unwrap(), 2);
        let app = manager
            .ensure_lxapp(appid.clone(), Channel::Release)
            .unwrap();
        app.set_status(LxAppSessionStatus::Opened);
        crate::delegate::LxAppDelegate::on_lxapp_closed(&app, app.session_id());
        assert_eq!(app.status(), LxAppSessionStatus::Closed);
        assert!(!app.session.is_cancelled(), "capsule close preserves Logic");
        let recalled = manager
            .ensure_lxapp(appid.clone(), Channel::Release)
            .unwrap();
        assert!(Arc::ptr_eq(&app, &recalled));

        let retired = manager.retire_lxapp(&appid).unwrap();
        assert!(Arc::ptr_eq(&app, &retired));
        assert!(
            app.session.is_cancelled(),
            "Closed must not skip force shutdown"
        );
        assert!(!manager.lxapps.contains_key(&appid));
        app.session.revive();
        assert!(
            app.session.is_cancelled(),
            "retirement is permanent even through a retained Arc"
        );
        assert!(app.open(LxAppStartupOptions::default()).is_err());

        let replacement = manager
            .ensure_lxapp(appid.clone(), Channel::Release)
            .unwrap();
        assert_ne!(replacement.session_id(), app.session_id());
        replacement.set_status(LxAppSessionStatus::Opened);
        crate::delegate::LxAppDelegate::on_lxapp_closed(&replacement, app.session_id());
        assert_eq!(
            replacement.status(),
            LxAppSessionStatus::Opened,
            "old native close must not affect replacement"
        );
        manager.retire_lxapp(&appid).unwrap();
    }

    #[tokio::test]
    async fn app_session_class_is_constructor_assigned_and_preserved_on_rebuild() {
        let appid = format!("app.lingxia.class-test.{}", Uuid::new_v4());
        register_synthetic_lxapp(appid.clone());

        let runtime = class_test_runtime();
        let workers = LxAppWorkers::init(1).unwrap();
        let manager = LxApps::new((*runtime).clone(), workers, 1);
        let standard = manager
            .ensure_lxapp(appid.clone(), Channel::Release)
            .expect("standard app");
        assert!(!manager.session_transition_locks.contains_key(&appid));
        let control = manager
            .initialize_home_lxapp(appid.clone())
            .expect("control app");
        assert!(!manager.session_transition_locks.contains_key(&appid));

        assert_eq!(standard.appid, control.appid);
        assert_eq!(standard.bundle_source, control.bundle_source);
        assert_eq!(standard.app_session_class(), AppSessionClass::StandardApp);
        assert!(!standard.is_control_app());
        assert_eq!(control.app_session_class(), AppSessionClass::ControlApp);
        assert!(control.is_control_app());
        assert_eq!(
            control.state.lock().unwrap().startup_options.path,
            control.config().get_initial_route()
        );

        let rebuilt = manager
            .recreate_lxapp(appid.clone(), Channel::Release, control.session_id())
            .await
            .expect("rebuilt control app");
        assert!(!manager.session_transition_locks.contains_key(&appid));
        assert_eq!(rebuilt.app_session_class(), AppSessionClass::ControlApp);
        assert!(rebuilt.is_control_app());

        let ensured = manager
            .ensure_lxapp(appid, Channel::Release)
            .expect("ordinary ensure after rebuild");
        assert_eq!(ensured.app_session_class(), AppSessionClass::ControlApp);
    }

    #[test]
    fn control_app_class_follows_the_home_identity_not_the_live_session() {
        const HOME: &str = "app.lingxia.home";
        const GUEST: &str = "app.lingxia.guest";

        // The crux: a destroyed home — evicted, uninstalled, or reaped by the
        // delayed-destroy timer — must not be rebuilt as an ordinary guest.
        assert_eq!(
            LxApps::session_class_for_identity(HOME, Some(HOME), None),
            AppSessionClass::ControlApp
        );
        assert_eq!(
            LxApps::session_class_for_identity(
                HOME,
                Some(HOME),
                Some(AppSessionClass::StandardApp)
            ),
            AppSessionClass::ControlApp
        );

        // ControlSurface is not an identity, so it is inherited, never derived.
        assert_eq!(
            LxApps::session_class_for_identity(
                GUEST,
                Some(HOME),
                Some(AppSessionClass::ControlSurface)
            ),
            AppSessionClass::ControlSurface
        );
        assert_eq!(
            LxApps::session_class_for_identity(GUEST, Some(HOME), None),
            AppSessionClass::StandardApp
        );
        // A host with no home lxapp has no ControlApp to derive.
        assert_eq!(
            LxApps::session_class_for_identity(HOME, None, None),
            AppSessionClass::StandardApp
        );
    }

    #[tokio::test]
    async fn stale_restart_cannot_shutdown_a_replacement_session() {
        let appid = format!("app.lingxia.stale-restart.{}", Uuid::new_v4());
        register_synthetic_lxapp(appid.clone());
        let runtime = class_test_runtime();
        let manager = LxApps::new((*runtime).clone(), LxAppWorkers::init(1).unwrap(), 1);
        let old = manager
            .ensure_lxapp(appid.clone(), Channel::Release)
            .unwrap();
        let replacement = manager
            .recreate_lxapp(appid.clone(), Channel::Release, old.session_id())
            .await
            .unwrap();
        assert!(
            manager
                .recreate_lxapp(appid.clone(), Channel::Release, old.session_id())
                .await
                .is_err()
        );
        assert!(!replacement.session.is_cancelled());
        assert!(!replacement.session.is_retired());
        assert!(Arc::ptr_eq(
            &replacement,
            manager.lxapps.get(&appid).unwrap().value()
        ));
        assert!(!manager.session_transition_locks.contains_key(&appid));
    }

    #[tokio::test]
    async fn control_surface_is_not_home_and_keeps_its_class_on_ordinary_ensure() {
        let appid = format!("app.lingxia.surface-test.{}", Uuid::new_v4());
        let bundle = tempfile::tempdir().unwrap();
        std::fs::write(
            bundle.path().join("lxapp.json"),
            serde_json::json!({
                "appId": appid,
                "minRuntime": crate::SDK_RUNTIME_VERSION,
                "version": "1.0.0",
                "logic": false,
                "pages": [{"name": "home", "path": "pages/home/index"}]
            })
            .to_string(),
        )
        .unwrap();
        register_dev_bundle_source(appid.clone(), bundle.path());

        let runtime = class_test_runtime();
        let workers = LxAppWorkers::init(1).unwrap();
        let manager = LxApps::new((*runtime).clone(), workers.clone(), 1);
        let surface = Arc::new(
            LxApp::new_with_session_class_for_test(
                appid.clone(),
                runtime.clone(),
                workers,
                AppSessionClass::ControlSurface,
            )
            .expect("control surface"),
        );
        surface.bind_arc();
        assert_eq!(surface.app_session_class(), AppSessionClass::ControlSurface);
        assert!(!surface.is_control_app());
        assert!(!surface.is_home_lxapp);

        manager.lxapps.insert(appid.clone(), surface.clone());
        let ensured = manager
            .ensure_lxapp(appid.clone(), Channel::Release)
            .expect("ordinary ensure keeps the live surface");
        assert!(Arc::ptr_eq(&ensured, &surface));
        let rebuilt = manager
            .recreate_lxapp(appid, Channel::Release, surface.session_id())
            .await
            .expect("rebuilt surface");
        assert_eq!(rebuilt.app_session_class(), AppSessionClass::ControlSurface);
        assert!(!rebuilt.is_home_lxapp);
    }

    #[test]
    fn control_classes_refuse_unsealed_identities() {
        let appid = format!("app.lingxia.unsealed-test.{}", Uuid::new_v4());
        register_synthetic_lxapp(appid.clone());
        let runtime = class_test_runtime();
        let manager = LxApps::new((*runtime).clone(), LxAppWorkers::init(1).unwrap(), 1);

        // Not the native-sealed home id: never a ControlApp.
        assert!(
            manager
                .ensure_lxapp_for_native_control(appid.clone(), Channel::Release)
                .is_err()
        );
        // Synthetic (and installed/downloaded) bundles are not host-shipped
        // control surfaces either.
        assert!(
            manager
                .ensure_lxapp_for_control_surface(appid.clone(), Channel::Release)
                .is_err()
        );
        assert!(!manager.lxapps.contains_key(&appid));
        assert!(!manager.session_transition_locks.contains_key(&appid));

        assert!(control_surface_bundle_source_allowed(Some(
            &LxAppBundleSource::BuiltinAssets
        )));
        assert!(!control_surface_bundle_source_allowed(Some(
            &LxAppBundleSource::Installed
        )));
        assert!(!control_surface_bundle_source_allowed(Some(
            &LxAppBundleSource::Synthetic
        )));
        assert!(!control_surface_bundle_source_allowed(None));
    }

    #[test]
    fn session_transition_locks_are_reused_while_live_and_removed_when_idle() {
        let runtime = class_test_runtime();
        let manager = LxApps::new((*runtime).clone(), LxAppWorkers::init(1).unwrap(), 1);
        let appid = format!("app.lingxia.transition-lock-test.{}", Uuid::new_v4());

        let first = manager.session_transition_lock(&appid);
        manager.cleanup_session_transition_lock(&appid);
        assert!(manager.session_transition_locks.contains_key(&appid));

        let second = manager.session_transition_lock(&appid);
        assert!(Arc::ptr_eq(&first, &second));

        drop(second);
        drop(first);
        manager.cleanup_session_transition_lock(&appid);
        assert!(!manager.session_transition_locks.contains_key(&appid));
    }

    #[test]
    fn first_timer_is_registered_and_replacement_is_cancelled() {
        let mut pending = HashMap::new();
        let (first_cancel, mut first_rx) = oneshot::channel();
        replace_pending_destroy(
            &mut pending,
            "app".to_string(),
            PendingDestroy {
                delay: WARM_SESSION_TTL,
                deadline: Instant::now(),
                generation: 1,
                cancel: first_cancel,
            },
        );

        assert_eq!(pending.get("app").map(|entry| entry.generation), Some(1));
        assert!(matches!(first_rx.try_recv(), Err(TryRecvError::Empty)));

        let (second_cancel, mut second_rx) = oneshot::channel();
        replace_pending_destroy(
            &mut pending,
            "app".to_string(),
            PendingDestroy {
                delay: WARM_SESSION_TTL,
                deadline: Instant::now(),
                generation: 2,
                cancel: second_cancel,
            },
        );

        assert_eq!(first_rx.try_recv(), Ok(()));
        assert!(matches!(second_rx.try_recv(), Err(TryRecvError::Empty)));
        assert_eq!(pending.get("app").map(|entry| entry.generation), Some(2));
    }

    #[test]
    fn only_current_timer_can_claim_delayed_destroy() {
        let mut pending = HashMap::new();
        let (cancel, _rx) = oneshot::channel();
        replace_pending_destroy(
            &mut pending,
            "app".to_string(),
            PendingDestroy {
                delay: WARM_SESSION_TTL,
                deadline: Instant::now(),
                generation: 2,
                cancel,
            },
        );

        assert!(!claim_pending_destroy(&mut pending, "app", 1));
        assert!(pending.contains_key("app"));
        assert!(claim_pending_destroy(&mut pending, "app", 2));
        assert!(!pending.contains_key("app"));
    }

    #[test]
    fn lru_eviction_skips_home_and_stale_entries() {
        let stack = vec![
            "home".to_string(),
            "stale".to_string(),
            "app-b".to_string(),
            "app-c".to_string(),
        ];

        assert_eq!(
            first_evictable_appid(&stack, |appid| matches!(appid, "app-b" | "app-c")),
            Some("app-b".to_string())
        );
        assert_eq!(first_evictable_appid(&stack, |_| false), None);
    }

    #[test]
    fn reopening_an_open_lxapp_presents_it_unless_it_is_the_visible_main() {
        // Home opened chat, then navigated back to home: chat can stay on top
        // of the stack while home is the visible main. Opening chat again
        // must present it, not resolve with nothing on screen.
        assert!(reentry_presents("chat", "chat", Some(Some("home"))));
        // A browser tab is the visible main.
        assert!(reentry_presents("chat", "chat", Some(None)));
        assert!(reentry_presents("chat", "home", Some(Some("home"))));
        // Already the visible main: keep the page, only App onShow.
        assert!(!reentry_presents("chat", "chat", Some(Some("chat"))));
        // No desktop graph (mobile): the stack decides.
        assert!(!reentry_presents("chat", "chat", None));
        assert!(reentry_presents("chat", "home", None));
    }

    #[test]
    fn session_status_compare_exchange_has_one_winner() {
        const CONTENDERS: usize = 16;
        let session = Arc::new(LxAppSession::new());
        session.set_status(LxAppSessionStatus::Opened);
        let barrier = Arc::new(std::sync::Barrier::new(CONTENDERS));

        let handles = (0..CONTENDERS)
            .map(|_| {
                let session = session.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    session.cas_status(LxAppSessionStatus::Opened, LxAppSessionStatus::Restarting)
                })
            })
            .collect::<Vec<_>>();

        let winners = handles
            .into_iter()
            .map(|handle| usize::from(handle.join().unwrap()))
            .sum::<usize>();
        assert_eq!(winners, 1);
        assert_eq!(session.status(), LxAppSessionStatus::Restarting);
    }
}

/// A page is back after a device change once its document and bridge are ready and its frame
/// finished. Hidden/preloaded documents cannot dispatch onReady until shown, and a hidden GPU
/// page presents no frame to finish on.
fn restored(
    state: &crate::page::PageAutomationState,
    visible: bool,
    renderer: crate::PageRenderer,
) -> bool {
    let draws = visible || renderer != crate::PageRenderer::Gpu;
    state.webview_ready && state.bridge_ready && (state.render_state == "finished" || !draws)
}

#[cfg(test)]
mod restore_tests {
    use super::*;

    #[test]
    fn a_hidden_gpu_page_is_restored_without_a_frame_and_others_wait_for_one() {
        let state = |render_state| crate::page::PageAutomationState {
            webview_attached: true,
            webview_ready: true,
            webview_error: None,
            bridge_ready: true,
            render_state,
            lifecycle: "loaded",
            ready: false,
            query: serde_json::json!({}),
        };
        let (gpu, web) = (crate::PageRenderer::Gpu, crate::PageRenderer::Webview);
        assert!(restored(&state("unstarted"), false, gpu));
        assert!(!restored(&state("unstarted"), true, gpu));
        assert!(!restored(&state("loading"), false, web));
        assert!(restored(&state("finished"), true, gpu));
        let mut unbridged = state("finished");
        unbridged.bridge_ready = false;
        assert!(!restored(&unbridged, false, gpu));
    }
}

#[cfg(test)]
mod manifest_reload_tests {
    use super::*;
    use crate::page::PageInstance;

    fn write_manifest(root: &std::path::Path, appid: &str, body: &str) {
        let mut manifest: serde_json::Value =
            serde_json::from_str(&body.replace("APPID", appid)).unwrap();
        manifest["minRuntime"] = crate::SDK_RUNTIME_VERSION.into();
        std::fs::write(root.join("lxapp.json"), manifest.to_string()).unwrap();
    }

    fn test_runtime() -> Arc<Platform> {
        let root = std::env::temp_dir().join(format!("lingxia-lxapp-reload-{}", Uuid::new_v4()));
        let data = root.join("data");
        let cache = root.join("cache");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&cache).unwrap();
        Arc::new(
            Platform::new(
                data.display().to_string(),
                cache.display().to_string(),
                "en-US".to_string(),
            )
            .expect("test platform"),
        )
    }

    fn dev_app(root: &std::path::Path, appid: &str) -> TestApp {
        register_dev_bundle_source(appid, root);
        let runtime = test_runtime();
        let workers = LxAppWorkers::init(1).unwrap();
        let app =
            LxApp::new(appid.to_string(), runtime, workers, Channel::Draft).expect("dev lxapp");
        let app = Arc::new(app);
        app.bind_arc();
        TestApp(app)
    }

    #[derive(Default)]
    struct FactoryEndpoint(
        std::sync::atomic::AtomicUsize,
        std::sync::Mutex<Vec<(crate::GpuViewGeneration, String)>>,
        std::sync::Mutex<Vec<String>>,
        std::sync::Mutex<Vec<bool>>,
        std::sync::Mutex<Vec<(u64, String)>>,
    );
    impl crate::GpuPageView for FactoryEndpoint {
        fn deliver(
            &self,
            generation: crate::GpuViewGeneration,
            message: crate::GpuViewMessage,
        ) -> Result<(), lingxia_error::Error> {
            self.1
                .lock()
                .unwrap()
                .push((generation, format!("{message:?}")));
            Ok(())
        }
        fn write_state(
            &self,
            generation: crate::GpuViewGeneration,
            write: crate::GpuStateWrite,
        ) -> Result<(), lingxia_error::Error> {
            self.1
                .lock()
                .unwrap()
                .push((generation, format!("{write:?}")));
            Ok(())
        }
        fn update_environment(
            &self,
            update: crate::PageViewEnvironment,
        ) -> Result<(), lingxia_error::Error> {
            match update {
                crate::PageViewEnvironment::Floats { floats } => {
                    self.3.lock().unwrap().push(floats);
                }
                crate::PageViewEnvironment::Theme { worn, revision } => {
                    let name = worn.pack().name.clone();
                    self.4.lock().unwrap().push((revision, name));
                }
                _ => {}
            }
            Ok(())
        }
        fn reload(&self) -> Result<(), lingxia_error::Error> {
            self.2.lock().unwrap().push("reload".into());
            Ok(())
        }
        fn connect(
            &self,
            generation: crate::GpuViewGeneration,
        ) -> Result<(), lingxia_error::Error> {
            self.2
                .lock()
                .unwrap()
                .push(format!("connect:{}", generation.get()));
            Ok(())
        }
        fn request_leave(
            &self,
            _: crate::LeaveReason,
            _: bool,
        ) -> Result<(), lingxia_error::Error> {
            Ok(())
        }
        fn park(&self) -> Result<(), lingxia_error::Error> {
            Ok(())
        }
        fn retain_surface(&self, _: bool) -> Result<(), lingxia_error::Error> {
            Ok(())
        }
        fn dispose(&self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    struct TestGpuFactory {
        endpoint: Arc<FactoryEndpoint>,
        retire: bool,
    }
    impl crate::GpuPageViewFactory for TestGpuFactory {
        fn create(&self, page: PageInstance) -> crate::GpuViewCreation {
            let endpoint = self.endpoint.clone();
            let retire = self.retire;
            Box::pin(async move {
                if retire {
                    page.owning_lxapp()
                        .remove_pages(&[page.instance_id_string()]);
                }
                Ok(endpoint as Arc<dyn crate::GpuPageView>)
            })
        }
    }
    fn gpu_factory_fixture() -> (tempfile::TempDir, TestApp, PageInstance) {
        gpu_factory_fixture_with_logic(false)
    }
    fn gpu_factory_fixture_with_logic(logic: bool) -> (tempfile::TempDir, TestApp, PageInstance) {
        page_fixture(logic, "gpu")
    }
    fn page_fixture(logic: bool, renderer: &str) -> (tempfile::TempDir, TestApp, PageInstance) {
        let temp = tempfile::tempdir().unwrap();
        let appid = format!("app.lingxia.gpu-factory.{}", Uuid::new_v4());
        write_manifest(
            temp.path(),
            &appid,
            &r#"{
            "appId":"APPID", "version":"1.0.0", "logic":false, "renderer":"gpu",
            "pages":[{"name":"home","path":"pages/home/index.js"}]
        }"#
            .replace("\"logic\":false", &format!("\"logic\":{logic}"))
            .replace("gpu", renderer),
        );
        let directory = temp.path().join("pages/home");
        std::fs::create_dir_all(&directory).unwrap();
        let app = dev_app(temp.path(), &appid);
        let page = PageInstance::new_headless(appid, "pages/home/index.js".into(), &app);
        app.state
            .lock()
            .unwrap()
            .pages_by_id
            .lock()
            .unwrap()
            .insert(page.instance_id_string(), page.clone());
        (temp, app, page)
    }

    #[test]
    fn gpu_sensor_admission_requires_the_attached_foreground_connection() {
        let (_temp, app, page) = gpu_factory_fixture_with_logic(true);
        let endpoint: Arc<dyn crate::GpuPageView> = Arc::new(FactoryEndpoint::default());
        let other: Arc<dyn crate::GpuPageView> = Arc::new(FactoryEndpoint::default());
        page.attach_gpu_view(endpoint.clone()).unwrap();
        let first = page.bridge().bind_gpu(&page, &endpoint).unwrap();
        for origin in [crate::SensorOrigin::Logic, crate::SensorOrigin::View] {
            let caller = page.sensor_caller(origin).unwrap();
            assert_eq!(caller.class, crate::AppSessionClass::StandardApp);
            assert_eq!(caller.origin, origin);
            assert_eq!(caller.session, app.session_id());
            assert_eq!(caller.page, page.instance_id_string());
        }
        assert_eq!(
            page.check_gpu_sensor(&endpoint, first.get()),
            Err("E_ABORT")
        );
        page.dispatch_lifecycle_event(crate::PageLifecycleEvent::OnShow);
        assert_eq!(page.check_gpu_sensor(&endpoint, first.get()), Ok(()));
        assert_eq!(page.check_gpu_sensor(&other, first.get()), Err("E_ABORT"));
        let second = page.bridge().bind_gpu(&page, &endpoint).unwrap();
        assert_eq!(
            page.check_gpu_sensor(&endpoint, first.get()),
            Err("E_ABORT")
        );
        assert_eq!(page.check_gpu_sensor(&endpoint, second.get()), Ok(()));
        app.mark_hidden();
        assert_eq!(
            page.check_gpu_sensor(&endpoint, second.get()),
            Err("E_ABORT")
        );
        page.detach_webview();
    }

    #[test]
    fn hiding_the_page_or_app_stops_logic_sensors_without_the_worker() {
        use lingxia_platform::sensors::{Kind, Sensors};
        let (_temp, app, page) = gpu_factory_fixture_with_logic(true);
        let hub = app.platform.sensors();
        hub.enable(Kind::Gyroscope);
        let leases = page.logic_sensor_leases();
        let open = || {
            let request = r#"{"kind":"gyroscope"}"#;
            let result = leases.lock().unwrap().dispatch("open", 0, request);
            assert!(result["key"].is_number());
            assert!(hub.changes().last().unwrap().1.is_some());
        };
        page.dispatch_lifecycle_event(crate::PageLifecycleEvent::OnShow);
        open();
        page.dispatch_lifecycle_event(crate::PageLifecycleEvent::OnHide);
        assert_eq!(hub.changes().last().unwrap().1, None);
        // The whole app leaves with this page on screen.
        page.dispatch_lifecycle_event(crate::PageLifecycleEvent::OnShow);
        open();
        page.move_with_host(false, true);
        assert_eq!(hub.changes().last().unwrap().1, None);
        open();
        let _ = app.appservice_notify(crate::AppServiceEvent::OnHide, None);
        assert_eq!(hub.changes().last().unwrap().1, None);
    }

    #[test]
    fn a_new_page_service_ends_what_a_stuck_one_still_reads() {
        use lingxia_platform::sensors::{Kind, Sensors};
        let (_temp, app, page) = gpu_factory_fixture_with_logic(true);
        let hub = app.platform.sensors();
        hub.enable(Kind::Gyroscope);
        let stuck = page.logic_sensor_leases();
        let request = r#"{"kind":"gyroscope"}"#;
        let result = stuck.lock().unwrap().dispatch("open", 0, request);
        assert!(result["key"].is_number());
        let fresh = page.logic_sensor_leases();
        assert_eq!(hub.changes().last().unwrap().1, None);
        fresh.lock().unwrap().dispatch("open", 0, request);
        page.pause_logic_sensors();
        assert_eq!(hub.changes().last().unwrap().1, None);
        drop(stuck);
    }

    #[test]
    fn any_page_reads_sensors_until_the_host_narrows_it() {
        use lingxia_platform::sensors::{Kind, Sensors};
        let (_temp, app, page) = gpu_factory_fixture_with_logic(true);
        let hub = app.platform.sensors();
        hub.enable(Kind::Compass);
        hub.enable(Kind::Motion);
        let mut leases = page.sensor_leases(crate::SensorOrigin::Logic);
        let compass = r#"{"kind":"compass"}"#;
        let key = leases.dispatch("open", 0, compass)["key"].as_u64().unwrap();
        let restricted = page.instance_id_string();
        crate::restrict_sensors(move |caller, kind| {
            caller.page != restricted || kind != Kind::Compass
        });
        crate::restrict_sensors(|_, _| true);
        for (op, key) in [("poll", key), ("open", 0)] {
            let result = leases.dispatch(op, key, compass);
            assert_eq!(result["error"], "E_PERMISSION_DENIED");
        }
        assert!(leases.dispatch("open", 0, r#"{"kind":"motion"}"#)["key"].is_number());
    }

    #[test]
    fn unconnected_sensors_require_host_binding_and_refuse_plugins_permanently() {
        let (_temp, app, page) = gpu_factory_fixture();
        let endpoint: Arc<dyn crate::GpuPageView> = Arc::new(FactoryEndpoint::default());
        page.attach_gpu_view(endpoint.clone()).unwrap();
        page.dispatch_lifecycle_event(crate::PageLifecycleEvent::OnShow);
        assert_eq!(page.check_gpu_sensor(&endpoint, 0), Err("E_ABORT"));
        page.bridge()
            .bind_gpu_without_logic(&page, &endpoint, false)
            .unwrap();
        assert_eq!(page.check_gpu_sensor(&endpoint, 0), Ok(()));
        let plugin = PageInstance::new_headless(
            page.appid(),
            crate::build_plugin_page_path("test.plugin", "pages/home/index.js"),
            &app,
        );
        assert!(plugin.sensor_caller(crate::SensorOrigin::Logic).is_none());
        assert_eq!(
            plugin.check_gpu_sensor(&endpoint, 0),
            Err("E_PERMISSION_DENIED")
        );
        page.detach_webview();
    }

    #[test]
    fn gpu_recovery_reloads_only_the_attached_endpoint_and_rebinds_logic() {
        let (_temp, _app, page) = gpu_factory_fixture_with_logic(true);
        let concrete = Arc::new(FactoryEndpoint::default());
        let endpoint: Arc<dyn crate::GpuPageView> = concrete.clone();
        let other: Arc<dyn crate::GpuPageView> = Arc::new(FactoryEndpoint::default());
        page.attach_gpu_view(endpoint.clone()).unwrap();
        let previous = page.bridge().bind_gpu(&page, &endpoint).unwrap();
        assert!(page.reload_gpu_view(&other).is_err());
        assert!(concrete.2.lock().unwrap().is_empty());
        page.reload_gpu_view(&endpoint).unwrap();
        let events = concrete.2.lock().unwrap().clone();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0], "reload");
        assert!(events[1].starts_with("connect:"));
        assert_ne!(events[1], format!("connect:{}", previous.get()));
        assert!(
            page.gpu_view_event(&endpoint, previous, crate::GpuViewEvent::Connected)
                .unwrap_err()
                .to_string()
                .contains("stale GPU connection")
        );
        page.detach_webview();
        assert!(page.reload_gpu_view(&endpoint).is_err());
        assert_eq!(*concrete.2.lock().unwrap(), events);
    }

    #[test]
    fn gpu_bridge_connects_once_per_generation_and_replies_to_denied_calls() {
        let (_temp, _app, page) = gpu_factory_fixture();
        let concrete = Arc::new(FactoryEndpoint::default());
        let endpoint: Arc<dyn crate::GpuPageView> = concrete.clone();
        page.attach_gpu_view(endpoint.clone()).unwrap();
        let generation = page.bridge().bind_gpu(&page, &endpoint).unwrap();
        page.gpu_view_event(&endpoint, generation, crate::GpuViewEvent::Connected)
            .unwrap();
        assert!(concrete.1.lock().unwrap().is_empty());
        assert!(
            page.gpu_view_event(&endpoint, generation, crate::GpuViewEvent::Connected)
                .is_err()
        );
        page.gpu_view_event(
            &endpoint,
            generation,
            crate::GpuViewEvent::Call {
                id: "forbidden".into(),
                method: "host.anything".into(),
                params: None,
                sent_us: 0,
            },
        )
        .unwrap();
        let denied = concrete.1.lock().unwrap().last().unwrap().1.clone();
        assert!(
            denied.starts_with(r#"Reply { id: "forbidden", outcome: Err("#)
                && denied.contains("E_PERMISSION_DENIED"),
            "{denied}"
        );
        for topic in ["host.terminal", "other.topic"] {
            page.gpu_view_event(
                &endpoint,
                generation,
                crate::GpuViewEvent::ChannelOpen {
                    id: "channel-forbidden".into(),
                    topic: topic.into(),
                    params: None,
                },
            )
            .unwrap();
            let denied = concrete.1.lock().unwrap().last().unwrap().1.clone();
            assert!(
                denied.starts_with("ChannelAck") && denied.contains("E_PERMISSION_DENIED"),
                "{denied}"
            );
        }
        page.detach_webview();
    }

    #[test]
    fn gpu_bridge_rejects_stale_generation_and_wrong_endpoint() {
        let (_temp, _app, page) = gpu_factory_fixture();
        let endpoint: Arc<dyn crate::GpuPageView> = Arc::new(FactoryEndpoint::default());
        let other: Arc<dyn crate::GpuPageView> = Arc::new(FactoryEndpoint::default());
        page.attach_gpu_view(endpoint.clone()).unwrap();
        let first = page.bridge().bind_gpu(&page, &endpoint).unwrap();
        let second = page.bridge().bind_gpu(&page, &endpoint).unwrap();
        assert_ne!(first, second);
        let connected = |endpoint: &Arc<dyn crate::GpuPageView>, generation| {
            page.gpu_view_event(endpoint, generation, crate::GpuViewEvent::Connected)
        };
        let error = connected(&endpoint, first).unwrap_err();
        assert!(error.to_string().contains("stale GPU connection"));
        let error = connected(&other, second).unwrap_err();
        assert!(error.to_string().contains("no longer attached"));
        page.bridge().cancel_gpu_generation(&page, first);
        connected(&endpoint, second).unwrap();
        page.detach_webview();
        assert!(
            connected(&endpoint, second)
                .unwrap_err()
                .to_string()
                .contains("no longer attached")
        );
    }

    fn embed_web_flow(
        page: &crate::PageVisit,
    ) -> Result<crate::web_flow::WebFlow, lingxia_error::Error> {
        crate::web_flow::embed(
            page,
            crate::web_flow::WebFlowRequest::new(
                "https://id.example/authorize?marker=start",
                "app-test://signed-in",
            ),
        )
    }

    /// Why the `<webview>` document `node` may not show `source`.
    async fn refusal(page: &PageInstance, source: &str, node: &str) -> String {
        let refused = page
            .open_embedded_document_typed(node, source, Default::default())
            .await
            .err()
            .expect("it shows nothing");
        let crate::OpenEmbeddedError::Source(refused) = refused else {
            panic!("{refused:?}");
        };
        assert_eq!(refused.code, crate::EmbeddedErrorCode::NotGranted);
        assert!(!refused.message.contains("example"), "{}", refused.message);
        let why = refused.message.strip_prefix("this `src` ");
        why.expect("says what is wrong with it").to_string()
    }

    #[tokio::test]
    async fn a_web_flow_is_for_one_webview_of_its_page_once() {
        use crate::web_flow::WebFlowEnd;
        let (_temp, app, page) = gpu_factory_fixture();
        let other =
            PageInstance::new_headless(app.appid.clone(), "pages/home/index.js".into(), &app);
        let flow = embed_web_flow(&page.visit()).unwrap();
        let source = flow.source().to_owned();
        assert_eq!(
            refusal(&other, &source, "wv-1-1").await,
            "belongs to another page"
        );
        assert_eq!(
            refusal(&page, "lx-web-flow:guess", "wv-1-1").await,
            "is unknown"
        );
        assert!(page.claim_web_flow(&source, "wv-1-1"));
        assert!(page.claim_web_flow(&source, "wv-1-1"), "the same one");
        assert_eq!(
            refusal(&page, &source, "wv-2-2").await,
            "is shown by another `<webview>`; move it with one `useWebView()` handle"
        );
        page.release_web_flow("wv-2-2");

        let next = embed_web_flow(&page.visit()).unwrap();
        page.release_web_flow("wv-1-1");
        assert_eq!(flow.wait().await, Err(WebFlowEnd::Closed));
        assert_eq!(
            refusal(&page, &source, "wv-3-3").await,
            "was already shown once; embed again"
        );
        assert!(page.claim_web_flow(next.source(), "wv-3-3"));

        let dropped = embed_web_flow(&page.visit()).unwrap();
        let source = dropped.source().to_owned();
        drop(dropped);
        assert_eq!(
            refusal(&page, &source, "wv-4-4").await,
            "has ended; embed again"
        );
    }

    #[test]
    fn a_route_embeds_in_the_visit_that_called_it() {
        use crate::host::{AuthenticatedCaller, HostInvocationContext};
        let (_temp, app, page) = gpu_factory_fixture();
        let caller = AuthenticatedCaller::for_lxapp(&app);
        let called_by = |page: Option<&PageInstance>| {
            HostInvocationContext::for_dispatch(Arc::clone(&app), &caller, page).unwrap()
        };
        let nobody = crate::PageVisit::__acquire(&called_by(None)).unwrap_err();
        assert_eq!(nobody.code(), lingxia_error::code::INVALID_ARG);
        assert!(nobody.message().contains("`page.native`"), "{nobody}");

        let slow = called_by(Some(&page));
        page.dispatch_lifecycle_event(crate::lifecycle::PageLifecycleEvent::OnUnload);
        let left = crate::PageVisit::__acquire(&slow).unwrap();
        let refused = embed_web_flow(&left).err().unwrap();
        assert_eq!(refused.code(), lingxia_error::code::INVALID_STATE);
        let now = crate::PageVisit::__acquire(&called_by(Some(&page))).unwrap();
        assert!(embed_web_flow(&now).is_ok());
    }

    #[test]
    fn a_web_flow_needs_a_gpu_view_page() {
        let (_temp, _app, page) = popped_fixture("webview");
        let refused = embed_web_flow(&page.visit()).err().unwrap();
        assert_eq!(refused.code(), lingxia_error::code::NOT_SUPPORTED);
        assert_eq!(
            refused.message(),
            "`web_flow::embed` needs a GPU View page. `pages/detail/index.js` is a WebView page. \
             For a WebView lxapp, open a plugin's GPU View page with `plugin_page::open` and pass its `.page()`."
        );
    }

    // Elsewhere a headless WebView stays requested and never fails.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn a_device_without_a_web_view_tells_both_sides() {
        use crate::DocumentStatus;
        use crate::web_flow::WebFlowEnd;
        let (_temp, _app, page) = gpu_factory_fixture();
        let flow = embed_web_flow(&page.visit()).unwrap();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let hears = Arc::clone(&heard);
        let options = crate::EmbeddedDocumentOptions {
            on_state: Some(Arc::new(move |now| {
                hears.lock().unwrap().push((now.status, now.error));
            })),
            ..Default::default()
        };
        let opened = page
            .open_embedded_document_typed("wv-1-1", flow.source(), options)
            .await;
        assert!(matches!(opened, Err(crate::OpenEmbeddedError::Closed)));
        assert_eq!(*heard.lock().unwrap(), [(DocumentStatus::Closed, None)]);
        assert_eq!(flow.wait().await, Err(WebFlowEnd::Unavailable));
    }

    fn viewed(url: &str) -> [lingxia_platform::fake::Call; 1] {
        [lingxia_platform::fake::Call::OpenUrl {
            url: url.to_string(),
            target: lingxia_platform::traits::links::OpenUrlTarget::External,
        }]
    }

    /// Waits for the system to be asked to open an address.
    async fn opened_outside(app: &LxApp) -> Vec<lingxia_platform::fake::Call> {
        for _ in 0..200 {
            let calls = app.platform.calls_to("open_url");
            if !calls.is_empty() {
                return calls;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        Vec::new()
    }

    #[tokio::test]
    async fn a_link_to_another_app_opens_it_from_a_web_flow_on_screen() {
        let link = "pay-app://confirm?token=1";
        let (_temp, app, page) = gpu_factory_fixture();
        let hidden = embed_web_flow(&page.visit()).unwrap();
        assert!(!page.web_flow_loads_for_test(hidden.source(), "wv-1-1", link));
        page.dispatch_lifecycle_event(crate::lifecycle::PageLifecycleEvent::OnShow);
        let shown = embed_web_flow(&page.visit()).unwrap();
        assert!(!page.web_flow_loads_for_test(shown.source(), "wv-2-2", link));
        assert_eq!(
            opened_outside(&app).await,
            viewed(link),
            "the one on screen"
        );
        assert!(
            page.web_flow_loads_for_test(shown.source(), "wv-2-2", "https://id.example/next"),
            "the web flow stays"
        );
    }

    #[test]
    fn a_plugins_drawer_on_a_phone_leaves_room_to_press_beside_it() {
        use host_class::HostClass::{Desktop, Mobile};
        let (_temp, app, _page) = gpu_factory_fixture();
        let host = host_class::simulate(Desktop);
        for (class, width) in [(Desktop, 420.0), (Mobile, 334.0)] {
            host.becomes(class);
            let drawer = plugin_page::PluginPagePlacement::Drawer { width: 420.0 };
            let page = app.native_surface_request("drawer".into(), "page".into(), None, drawer);
            assert_eq!(page.width, Some(width), "{class:?}");
        }
    }

    #[tokio::test]
    async fn a_page_that_ended_keeps_no_web_flow_and_gets_none() {
        use crate::web_flow::WebFlowEnd;
        let (_temp, app, page) = gpu_factory_fixture();
        type End = fn(&PageInstance);
        let ends: [(&str, End); 2] = [
            ("left", |page| {
                page.dispatch_lifecycle_event(crate::lifecycle::PageLifecycleEvent::OnUnload)
            }),
            ("taken down", PageInstance::detach_webview),
        ];
        for (how, end) in ends {
            let visit = page.visit();
            let shown = embed_web_flow(&visit).unwrap();
            assert!(page.claim_web_flow(shown.source(), how));
            let waiting = embed_web_flow(&visit).unwrap();
            end(&page);
            assert_eq!(shown.wait().await, Err(WebFlowEnd::Closed), "{how}");
            assert_eq!(waiting.wait().await, Err(WebFlowEnd::Closed), "{how}");
            let refused = embed_web_flow(&visit).err().expect(how);
            assert_eq!(refused.code(), lingxia_error::code::INVALID_STATE);
            assert!(embed_web_flow(&page.visit()).is_ok(), "a later entry");
        }
        let gone =
            PageInstance::new_headless(app.appid.clone(), "pages/home/index.js".into(), &app)
                .visit();
        assert!(embed_web_flow(&gone).is_err());
    }

    #[cfg(feature = "js-appservice")]
    #[test]
    fn a_visit_taken_at_the_open_outlives_the_one_before_it() {
        use crate::lifecycle::PageLifecycleEvent;
        let _host = crate::headless_views();
        let temp = tempfile::tempdir().unwrap();
        let (host_root, plugin_root) = (temp.path().join("host"), temp.path().join("plugin"));
        std::fs::create_dir_all(host_root.join("pages/home")).unwrap();
        std::fs::create_dir_all(plugin_root.join("pages/signin")).unwrap();
        let appid = format!("app.lingxia.page-visit.{}", Uuid::new_v4());
        write_manifest(
            &host_root,
            &appid,
            r#"{
              "appId": "APPID",
              "version": "1.0.0",
              "logic": false,
              "pages": [{"name": "home", "path": "pages/home/index"}],
              "plugins": {
                "account": {"lxPluginId": "com.example.account", "version": "^1.0.0"}
              }
            }"#,
        );
        std::fs::write(
            plugin_root.join("lxplugin.json"),
            serde_json::json!({
              "minRuntime": crate::SDK_RUNTIME_VERSION,
              "lxPluginId": "com.example.account",
              "version": "1.0.0",
              "renderer": "gpu",
              "pages": [{"name": "signin", "path": "pages/signin/index"}]
            })
            .to_string(),
        )
        .unwrap();
        crate::plugin::register_dev_plugin_source(&appid, "com.example.account", plugin_root);
        let app = dev_app(&host_root, &appid);
        // As a native plugin page opens: owned by the lxapp, in an instance of its own.
        let open = || {
            let created = app
                .create_isolated_page_instance(
                    PageOwner::Scene(SceneId("system".to_string())),
                    PageTarget::Path("lxplugin/com.example.account/pages/signin/index".into()),
                    None,
                    PresentationKind::Overlay,
                    PageServiceCreator::Runtime,
                )
                .unwrap();
            app.get_page_by_instance_id(&created.page_instance_id)
                .unwrap()
        };
        let before = open();
        let stale = before.visit();
        before.dispatch_lifecycle_event(PageLifecycleEvent::OnLoad);
        app.dispose_page_instance(&before.instance_id(), CloseReason::Programmatic)
            .unwrap();
        let page = open();
        let visit = page.visit();
        page.dispatch_lifecycle_event(PageLifecycleEvent::OnLoad);
        assert!(embed_web_flow(&visit).is_ok(), "opened again");
        assert!(embed_web_flow(&stale).is_err(), "the visit that ended");
        crate::plugin::clear_dev_plugin_sources_for_app(&appid);

        // An instance entered again at once still owes the reset of its last visit.
        let (_temp, app, page) = popped_fixture("gpu");
        let stale = page.visit();
        page.dispatch_lifecycle_event(PageLifecycleEvent::OnUnload);
        app.schedule_page_reset(&page);
        let visit = page.visit();
        page.dispatch_lifecycle_event(PageLifecycleEvent::OnLoad);
        assert!(!page.take_reset_pending(), "the entry settled the reset");
        assert!(embed_web_flow(&visit).is_ok(), "entered again");
        assert!(embed_web_flow(&stale).is_err(), "the visit that ended");
    }

    #[test]
    fn a_web_flow_names_no_url_it_refuses() {
        let (_temp, _app, page) = gpu_factory_fixture();
        for (start, callback, argument) in [
            (
                "http://id.example/marker",
                "app-test://signed-in",
                "`start_url`",
            ),
            ("file:///marker", "app-test://signed-in", "`start_url`"),
            ("marker", "app-test://signed-in", "`start_url`"),
            ("https://id.example/marker", "marker", "`callback_url`"),
        ] {
            let request = crate::web_flow::WebFlowRequest::new(start, callback);
            let error = crate::web_flow::embed(&page.visit(), request)
                .err()
                .expect(start);
            assert_eq!(error.code(), lingxia_error::code::INVALID_ARG, "{start}");
            assert!(error.message().starts_with(argument), "{error}");
            assert!(!error.to_string().contains("marker"), "{error}");
        }
    }

    #[test]
    fn gpu_module_source_needs_a_catalog_route_of_a_gpu_lxapp() {
        let (temp, app, page) = gpu_factory_fixture();
        assert!(page.gpu_module_source().is_err());
        let path = temp.path().join("pages/home/index.js");
        let module = "export function render() {}";
        std::fs::write(&path, module).unwrap();
        assert_eq!(page.gpu_module_source().unwrap(), module);
        std::fs::write(&path, [0xff]).unwrap();
        assert!(
            page.gpu_module_source()
                .unwrap_err()
                .to_string()
                .contains("UTF-8")
        );
        assert!(app.read_gpu_module("pages/home/index.runner.js").is_err());
        app.config().renderer = crate::PageRenderer::Webview;
        assert!(app.read_gpu_module("pages/home/index.js").is_err());
        app.config().renderer = crate::PageRenderer::Gpu;
        assert!(app.read_gpu_module("../outside.js").is_err());
        let web =
            PageInstance::new_headless(app.appid.clone(), "pages/web/index.html".into(), &app);
        assert!(web.gpu_module_source().is_err());
    }

    /// The reply the endpoint took for request `id`, once its handler ran.
    async fn gpu_reply(endpoint: &FactoryEndpoint, id: &str) -> (crate::GpuViewGeneration, String) {
        let prefix = format!("Reply {{ id: {id:?}, ");
        for _ in 0..500 {
            if let Some(reply) = (endpoint.1.lock().unwrap().iter())
                .find(|(_, message)| message.starts_with(&prefix))
                .cloned()
            {
                return reply;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("no reply to {id}: {:?}", endpoint.1.lock().unwrap());
    }

    /// Its View would wait for ever.
    #[cfg(feature = "js-appservice")]
    #[tokio::test]
    async fn a_call_to_a_page_that_has_no_service_is_refused() {
        let (temp, app, page) = gpu_factory_fixture_with_logic(true);
        std::fs::write(temp.path().join("logic.js"), "").unwrap();
        app.ensure_app_service_running().unwrap();
        let concrete = Arc::new(FactoryEndpoint::default());
        let endpoint: Arc<dyn crate::GpuPageView> = concrete.clone();
        page.attach_gpu_view(endpoint.clone()).unwrap();
        let generation = page.bridge().bind_gpu(&page, &endpoint).unwrap();
        let send = |event| page.gpu_view_event(&endpoint, generation, event).unwrap();
        send(crate::GpuViewEvent::Connected);
        send(crate::GpuViewEvent::ChannelOpen {
            id: "channel".into(),
            topic: "feed".into(),
            params: None,
        });
        send(crate::GpuViewEvent::Call {
            id: "call".into(),
            method: "save".into(),
            params: None,
            sent_us: 0,
        });
        let (_, reply) = gpu_reply(&concrete, "call").await;
        assert!(reply.contains("E_ABORT"), "{reply}");
        // Asked first, so answered by now.
        let heard = concrete.1.lock().unwrap();
        let refused =
            |message: &str| message.starts_with("ChannelAck") && message.contains("E_ABORT");
        assert!(
            heard.iter().any(|(_, message)| refused(message)),
            "{heard:?}"
        );
    }

    #[tokio::test]
    async fn a_gpu_page_without_logic_reaches_its_own_page_routes_and_nothing_else() {
        crate::host::register_builtin_routes();
        let (_temp, _app, page) = gpu_factory_fixture();
        let concrete = Arc::new(FactoryEndpoint::default());
        let endpoint: Arc<dyn crate::GpuPageView> = concrete.clone();
        page.attach_gpu_view(endpoint.clone()).unwrap();
        let call = |id: &str, method: &str, params: serde_json::Value| {
            page.gpu_view_event_without_logic(
                &endpoint,
                crate::GpuViewEvent::Call {
                    id: id.into(),
                    method: method.into(),
                    params: Some(params),
                    sent_us: 0,
                },
            )
        };
        // The page's own routes run, as their own page, through the route table.
        call(
            "guard",
            "host.navigation.setLeaveGuard",
            serde_json::json!({"enabled": true, "back": true}),
        )
        .unwrap();
        let (generation, reply) = gpu_reply(&concrete, "guard").await;
        assert_eq!(generation, crate::GpuViewGeneration::UNCONNECTED);
        assert!(reply.contains("outcome: Ok(Null)"), "{reply}");
        assert!(page.is_leave_guarded() && page.holds_back());
        call(
            "title",
            "host.navigation.setTitle",
            serde_json::json!({"title": "Pinned"}),
        )
        .unwrap();
        let (_, reply) = gpu_reply(&concrete, "title").await;
        assert!(reply.contains("outcome: Ok(Null)"), "{reply}");
        assert_eq!(
            page.get_navbar_state().unwrap().runtime_title.as_deref(),
            Some("Pinned")
        );
        call(
            "unguard",
            "host.navigation.setLeaveGuard",
            serde_json::json!({"enabled": false}),
        )
        .unwrap();
        gpu_reply(&concrete, "unguard").await;
        assert!(!page.is_leave_guarded());
        // Off the GPU allowlist: refused before the route table, as for a page with Logic.
        call(
            "back",
            "host.navigation.navigateBack",
            serde_json::json!({}),
        )
        .unwrap();
        let (_, reply) = gpu_reply(&concrete, "back").await;
        assert!(reply.contains("E_PERMISSION_DENIED"), "{reply}");
        // Logic's own: an action, a link to another lxapp, a channel.
        call("action", "save", serde_json::json!({})).unwrap();
        let (_, reply) = gpu_reply(&concrete, "action").await;
        assert!(reply.contains("E_NOT_SUPPORTED"), "{reply}");
        call("app", "nav.go", serde_json::json!({"app": "other"})).unwrap();
        let (_, reply) = gpu_reply(&concrete, "app").await;
        assert!(
            reply.contains("E_NOT_SUPPORTED") && reply.contains("logic: false"),
            "{reply}"
        );
        // A link to where the page already is does nothing.
        call("here", "nav.go", serde_json::json!({"page": "home"})).unwrap();
        let (_, reply) = gpu_reply(&concrete, "here").await;
        assert!(reply.contains("outcome: Ok(Null)"), "{reply}");
        page.gpu_view_event_without_logic(
            &endpoint,
            crate::GpuViewEvent::ChannelOpen {
                id: "channel".into(),
                topic: "feed".into(),
                params: None,
            },
        )
        .unwrap();
        let ack = concrete.1.lock().unwrap().last().unwrap().1.clone();
        assert!(
            ack.starts_with("ChannelAck") && ack.contains("E_NOT_SUPPORTED"),
            "{ack}"
        );
        // Another endpoint, or one the page let go, is not admitted.
        let other: Arc<dyn crate::GpuPageView> = Arc::new(FactoryEndpoint::default());
        assert!(
            page.gpu_view_event_without_logic(&other, crate::GpuViewEvent::Connected)
                .is_err()
        );
        page.detach_webview();
        assert!(
            call(
                "late",
                "host.navigation.setTitle",
                serde_json::json!({"title": "x"})
            )
            .is_err()
        );
    }

    #[test]
    fn a_gpu_page_with_logic_never_takes_the_unconnected_path() {
        let (_temp, _app, page) = gpu_factory_fixture_with_logic(true);
        let concrete = Arc::new(FactoryEndpoint::default());
        let endpoint: Arc<dyn crate::GpuPageView> = concrete.clone();
        page.attach_gpu_view(endpoint.clone()).unwrap();
        let error = page
            .gpu_view_event_without_logic(
                &endpoint,
                crate::GpuViewEvent::Call {
                    id: "title".into(),
                    method: "host.navigation.setTitle".into(),
                    params: Some(serde_json::json!({"title": "x"})),
                    sent_us: 0,
                },
            )
            .unwrap_err();
        assert!(error.to_string().contains("no longer attached"), "{error}");
        assert!(
            page.bridge()
                .bind_gpu_without_logic(&page, &endpoint, false)
                .is_err()
        );
        assert!(concrete.1.lock().unwrap().is_empty());
        page.detach_webview();
    }

    #[tokio::test]
    async fn gpu_image_loader_preserves_local_resources_and_refuses_private_networks() {
        let (temp, app, page) = gpu_factory_fixture();
        lingxia_transfer::store::install(
            lingxia_transfer::store::Store::open(temp.path().join("http-store"), 1 << 20).unwrap(),
        );
        std::fs::write(temp.path().join("avatar.png"), b"fixture").unwrap();
        assert_eq!(
            page.load_gpu_image_bytes("avatar.png").await.unwrap(),
            b"fixture"
        );
        // Refused before any lookup, by the app's grant or its network guard.
        for source in [
            "http://127.0.0.1/image.png",
            "http://169.254.169.254/image.png",
            "https://[::1]/image.png",
        ] {
            let error = page.load_gpu_image_bytes(source).await.unwrap_err();
            let message = error.to_string();
            assert!(
                message.contains("not allowed") || message.contains("denied"),
                "{source}: {message}"
            );
        }
        for source in ["https://", "file:///etc/passwd"] {
            assert!(page.load_gpu_image_bytes(source).await.is_err(), "{source}");
        }
        app.session.cancel();
        assert!(
            page.load_gpu_image_bytes("https://example.com/image.png")
                .await
                .unwrap_err()
                .to_string()
                .contains("not allowed")
        );
    }

    #[tokio::test]
    async fn gpu_fetch_reads_bodies_to_64_mib_where_images_stop_at_8() {
        let (temp, _app, page) = gpu_factory_fixture();
        let mib = 1 << 20;
        let model: Vec<u8> = (0..9 * mib).map(|i| (i % 251) as u8).collect();
        std::fs::write(temp.path().join("model.glb"), &model).unwrap();
        assert_eq!(
            page.load_gpu_fetch("model.glb", false).await.unwrap().body,
            model
        );
        // HEAD reads no body.
        assert!(
            page.load_gpu_fetch("model.glb", true)
                .await
                .unwrap()
                .body
                .is_empty()
        );
        assert!(
            page.load_gpu_image_bytes("model.glb")
                .await
                .unwrap_err()
                .to_string()
                .contains("image resource exceeds 8 MiB")
        );
        let sized = |name: &str, len: u64| {
            let file = std::fs::File::create(temp.path().join(name)).unwrap();
            file.set_len(len).unwrap();
        };
        sized("scene.bin", 63 * mib as u64);
        assert_eq!(
            page.load_gpu_fetch("scene.bin", false)
                .await
                .unwrap()
                .body
                .len(),
            63 * mib
        );
        sized("huge.bin", 64 * mib as u64 + 1);
        let error = page.load_gpu_fetch("huge.bin", false).await.unwrap_err();
        assert_eq!(error.code(), lingxia_error::code::QUOTA);
        assert!(error.to_string().contains("fetch resource exceeds 64 MiB"));
        // A remote body passes the same grant as an image's.
        assert!(
            page.load_gpu_fetch("http://127.0.0.1/scene.bin", false)
                .await
                .unwrap_err()
                .to_string()
                .contains("fetch URL is not allowed")
        );
    }

    #[test]
    fn gpu_images_resolve_only_owned_resources_with_bounded_reads() {
        let (temp, app, page) = gpu_factory_fixture();
        std::fs::write(temp.path().join("avatar.png"), b"fixture").unwrap();
        assert_eq!(page.gpu_image_bytes("avatar.png").unwrap(), b"fixture");
        assert_eq!(
            page.gpu_image_bytes(&format!("lx://lxapp/{}/avatar.png", app.appid))
                .unwrap(),
            b"fixture"
        );
        for source in [
            "../outside",
            "/etc/passwd",
            "C:/secret",
            "https://example.com/image.png",
            "lx://lxapp/another/avatar.png",
            "lx://userdata/%2e%2e/outside",
            "lx://temp/ungranted",
        ] {
            assert!(page.gpu_image_bytes(source).is_err(), "{source}");
        }
        assert_eq!(
            page.gpu_image_bytes("data:image/svg+xml;utf8,%3Csvg%2F%3E")
                .unwrap(),
            b"<svg/>"
        );
        assert_eq!(
            page.gpu_image_bytes("DATA:image/png;base64,Zml4 dHVyZQ==")
                .unwrap(),
            b"fixture"
        );
        for source in [
            "data:text/html,<svg/>",
            "data:image/png;base64",
            "data:image/png;base64,***",
        ] {
            assert!(page.gpu_image_bytes(source).is_err(), "{source}");
        }
        let oversized = std::fs::File::create(temp.path().join("large.png")).unwrap();
        oversized.set_len(8 * 1024 * 1024 + 1).unwrap();
        assert!(
            page.gpu_image_bytes("large.png")
                .unwrap_err()
                .to_string()
                .contains("8 MiB")
        );
    }

    /// Counts, by lxapp, how often an open dialog was told of another page.
    struct PagesShown;
    static PAGES_SHOWN: Mutex<Vec<String>> = Mutex::new(Vec::new());

    impl crate::feedback::FeedbackLayer for PagesShown {
        fn toast(&self, _: &str, _: crate::feedback::FeedbackToast) -> Result<(), String> {
            Err("test".into())
        }
        fn hide_toast(&self, _: &str) {}
        fn dialog(
            &self,
            _: &str,
            _: &str,
            _: crate::feedback::FeedbackDialog,
        ) -> Result<tokio::sync::oneshot::Receiver<crate::feedback::FeedbackAnswer>, String>
        {
            Err("test".into())
        }
        fn dismiss(&self, _: &str) {}
        fn forget(&self, _: &str) {}
        fn page_shown(&self, appid: &str) {
            PAGES_SHOWN.lock().unwrap().push(appid.to_owned());
        }
        fn contrast_changed(&self) {}
        fn theme_changed(&self) {
            THEMES_TOLD
                .lock()
                .unwrap()
                .push(std::thread::current().id());
        }
    }

    /// The threads the layer heard of a theme on, a test's own among them.
    static THEMES_TOLD: Mutex<Vec<std::thread::ThreadId>> = Mutex::new(Vec::new());

    #[test]
    fn an_open_dialog_hears_of_its_lxapps_own_theme() {
        crate::feedback::register_feedback_layer(Box::new(PagesShown));
        let (_temp, app, _page) = gpu_factory_fixture();
        let here = std::thread::current().id();
        app.show_theme();
        assert!(THEMES_TOLD.lock().unwrap().contains(&here));
    }

    #[test]
    fn an_open_dialog_hears_of_another_page_once_it_has_drawn() {
        crate::feedback::register_feedback_layer(Box::new(PagesShown));
        let (_temp, app, page) = gpu_factory_fixture();
        let told = || {
            let shown = PAGES_SHOWN.lock().unwrap();
            shown.iter().filter(|appid| **appid == app.appid).count()
        };
        {
            let state = app.state.lock().unwrap();
            let mut stack = state.page_stack.lock().unwrap();
            stack.push_back(page.instance_id_string());
        }
        let view: Arc<dyn crate::GpuPageView> = Arc::new(FactoryEndpoint::default());
        page.attach_gpu_view(view.clone()).unwrap();
        app.publish_current_page();
        assert_eq!(told(), 0, "the page before it is still on screen");
        assert!(page.gpu_frame_presented(&view));
        assert_eq!(told(), 1);
        // A tab drawn earlier shows no new frame when the app comes back to it.
        app.publish_current_page();
        assert_eq!(told(), 2);
    }

    fn show_first(app: &LxApp, page: &PageInstance) {
        let state = app.state.lock().unwrap();
        let mut stack = state.page_stack.lock().unwrap();
        stack.push_back(page.instance_id_string());
    }

    #[tokio::test(start_paused = true)]
    async fn tab_pages_warm_one_at_a_time_behind_the_front_pages_frame() {
        let _views = crate::headless_views();
        let (_temp, app, home) = gpu_factory_fixture();
        show_first(&app, &home);
        let made = |path: &str| app.get_page(path).is_some();
        let (one, two) = ("pages/one/index.js", "pages/two/index.js");
        let warm = app.warm_tab_pages(
            vec![home.path(), one.into(), two.into()],
            app.begin_tab_warmup(),
        );
        tokio::pin!(warm);
        let moment = Duration::from_millis(100);

        assert!(tokio::time::timeout(moment, &mut warm).await.is_err());
        assert!(!made(one), "the front page has not drawn");

        let view: Arc<dyn crate::GpuPageView> = Arc::new(FactoryEndpoint::default());
        home.attach_gpu_view(view.clone()).unwrap();
        assert!(home.gpu_frame_presented(&view));
        assert!(tokio::time::timeout(moment, &mut warm).await.is_err());
        assert!(made(one) && !made(two), "the first is still opening");

        app.get_page(one).unwrap().finish_webview_setup(Ok(()));
        assert!(tokio::time::timeout(moment, &mut warm).await.is_err());
        assert!(made(two));
        app.get_page(two).unwrap().finish_webview_setup(Ok(()));
        warm.await;
    }

    #[cfg(feature = "webview")]
    #[tokio::test(start_paused = true)]
    async fn tab_pages_warm_behind_the_document_of_a_webview_front_page() {
        let _views = crate::headless_views();
        let (_temp, app, home) = page_fixture(false, "webview");
        show_first(&app, &home);
        let one = "pages/one/index.js";
        let warm = app.warm_tab_pages(vec![one.into()], app.begin_tab_warmup());
        tokio::pin!(warm);
        let moment = Duration::from_millis(100);
        assert!(tokio::time::timeout(moment, &mut warm).await.is_err());
        assert!(app.get_page(one).is_none(), "the document has not loaded");
        home.handle_loaded_async().await;
        let _ = tokio::time::timeout(moment, &mut warm).await;
        assert!(app.get_page(one).is_some());
    }

    #[tokio::test(start_paused = true)]
    async fn a_front_page_that_never_draws_does_not_keep_tab_pages_from_warming() {
        let _views = crate::headless_views();
        let (_temp, app, home) = gpu_factory_fixture();
        show_first(&app, &home);
        let warm = app.warm_tab_pages(vec!["pages/one/index.js".into()], app.begin_tab_warmup());
        assert!(
            tokio::time::timeout(Duration::from_secs(5), warm)
                .await
                .is_err()
        );
        assert!(app.get_page("pages/one/index.js").is_some());
    }

    #[tokio::test(start_paused = true)]
    async fn a_tab_page_whose_setup_never_ends_does_not_hold_the_next_for_ever() {
        let _views = crate::headless_views();
        let (_temp, app, home) = gpu_factory_fixture();
        show_first(&app, &home);
        let (one, two) = ("pages/one/index.js", "pages/two/index.js");
        let warm = app.warm_tab_pages(vec![one.into(), two.into()], app.begin_tab_warmup());
        tokio::time::timeout(Duration::from_secs(60), warm)
            .await
            .expect("the warm-up ends by itself");
        assert!(app.get_page(one).is_some() && app.get_page(two).is_some());
    }

    #[tokio::test(start_paused = true)]
    async fn a_close_a_relaunch_a_restart_or_a_later_open_ends_the_warming_of_tab_pages() {
        let _views = crate::headless_views();
        let ends: [fn(&LxApp); 5] = [
            |app| app.set_status(LxAppSessionStatus::Closing),
            |app| app.set_status(LxAppSessionStatus::Closed),
            |app| drop(app.relaunch_retirees()),
            |app| {
                let _ = app.begin_tab_warmup();
            },
            |app| drop(app.begin_cold_restart()),
        ];
        for (at, end) in ends.into_iter().enumerate() {
            let (_temp, app, home) = gpu_factory_fixture();
            show_first(&app, &home);
            let one = "pages/one/index.js";
            let warm = app.warm_tab_pages(vec![one.into()], app.begin_tab_warmup());
            tokio::pin!(warm);
            let moment = Duration::from_millis(100);
            assert!(tokio::time::timeout(moment, &mut warm).await.is_err());
            end(&app);
            // Reopening the same session does not bring the old one back.
            app.set_status(LxAppSessionStatus::Opened);
            warm.await;
            assert!(app.get_page(one).is_none(), "end {at}");
        }
    }

    #[tokio::test]
    async fn gpu_factory_setup_and_cancellation_release_only_owned_endpoints() {
        let (_temp, _app, page) = gpu_factory_fixture();
        page.dispatch_lifecycle_event(crate::lifecycle::PageLifecycleEvent::OnLoad);
        page.dispatch_lifecycle_event(crate::lifecycle::PageLifecycleEvent::OnShow);
        let endpoint = Arc::new(FactoryEndpoint::default());
        let factory = TestGpuFactory {
            endpoint: endpoint.clone(),
            retire: false,
        };
        page.setup_gpu_view(&factory, |page| {
            std::future::ready(page.reload_view().map_err(|error| error.to_string()))
        })
        .await
        .unwrap();
        assert!(page.has_live_view());
        assert!(page.webview().is_none());
        assert!(!page.webview_ready_now());
        page.finish_webview_setup(Ok(()));
        assert!(page.webview_ready_now());
        let mut loaded = page.subscribe_loaded();
        let other: Arc<dyn crate::GpuPageView> = Arc::new(FactoryEndpoint::default());
        assert!(
            !page.gpu_frame_presented(&other),
            "another view's frame asks for the current view's"
        );
        assert!(!loaded.has_changed().unwrap());
        let receipt: Arc<dyn crate::GpuPageView> = endpoint.clone();
        assert!(page.gpu_frame_presented(&receipt));
        assert!(loaded.has_changed().unwrap());
        assert!(page.automation_state().ready);
        loaded.borrow_and_update();
        assert_eq!(endpoint.0.load(Ordering::SeqCst), 0);
        page.detach_webview();
        assert!(!page.webview_ready_now());
        page.gpu_frame_presented(&receipt);
        assert!(!loaded.has_changed().unwrap());
        assert_eq!(endpoint.0.load(Ordering::SeqCst), 1);

        let timeout = tokio::time::timeout(
            Duration::from_millis(10),
            page.setup_gpu_view(&factory, |_| std::future::pending::<Result<(), String>>()),
        )
        .await;
        assert!(timeout.is_err());
        assert!(!page.has_live_view());
        assert_eq!(endpoint.0.load(Ordering::SeqCst), 2);

        let replacement = Arc::new(FactoryEndpoint::default());
        let result = page
            .setup_gpu_view(&factory, |page| {
                page.detach_webview();
                page.attach_gpu_view(replacement.clone()).unwrap();
                std::future::ready(Err("old setup failed".to_string()))
            })
            .await;
        assert!(result.is_err());
        assert!(page.has_live_view());
        assert_eq!(endpoint.0.load(Ordering::SeqCst), 3);
        assert_eq!(replacement.0.load(Ordering::SeqCst), 0);
        page.detach_webview();
        assert_eq!(replacement.0.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn gpu_factory_cannot_attach_after_page_retirement() {
        let (_temp, app, page) = gpu_factory_fixture();
        let endpoint = Arc::new(FactoryEndpoint::default());
        let factory = TestGpuFactory {
            endpoint: endpoint.clone(),
            retire: true,
        };
        let result = page
            .setup_gpu_view(&factory, |_| async {
                panic!("retired page must not run setup")
            })
            .await;
        assert!(result.unwrap_err().contains("departed during creation"));
        assert!(!page.has_live_view());
        assert_eq!(endpoint.0.load(Ordering::SeqCst), 1);
        assert!(app.get_page_by_instance_id(&page.instance_id()).is_none());
    }

    #[tokio::test]
    async fn gpu_factory_missing_fails_setup_without_webview() {
        let (_temp, app, page) = gpu_factory_fixture();
        page.start_webview(|_| async {
            panic!("missing GPU factory must not fall back to WebView setup")
        });
        let result = tokio::time::timeout(Duration::from_secs(2), page.wait_webview_ready())
            .await
            .unwrap();
        assert!(result.unwrap_err().contains("GPU renderer is unavailable"));
        assert!(page.webview().is_none());
        assert!(!page.has_live_view());
        assert!(app.get_page_by_instance_id(&page.instance_id()).is_none());
    }

    #[test]
    fn an_override_reads_from_the_catalogue_shown_for_that_language_only() {
        let temp = tempfile::tempdir().unwrap();
        let appid = format!("app.lingxia.message-in.{}", Uuid::new_v4());
        write_manifest(
            temp.path(),
            &appid,
            r#"{"appId":"APPID","version":"1.0.0","logic":true,"renderer":"gpu",
            "languages":["en-US","zh-CN"],"pages":[{"name":"home","path":"pages/home/index.js"}]}"#,
        );
        std::fs::create_dir_all(temp.path().join("i18n")).unwrap();
        std::fs::write(
            temp.path().join("i18n/en-US.json"),
            r#"{"@jinshu.agent.edit":{"defaultMessage":"Edit {title}"},"cart.title":{"defaultMessage":"Cart"}}"#,
        )
        .unwrap();
        std::fs::write(
            temp.path().join("i18n/zh-CN.json"),
            r#"{"cart.title":{"defaultMessage":"购物车"}}"#,
        )
        .unwrap();
        let app = dev_app(temp.path(), &appid);
        let args = serde_json::json!({ "title": "Week 3" });
        assert_eq!(
            app.message_in("@jinshu.agent.edit", "en-GB", &args)
                .as_deref(),
            Some("Edit Week 3")
        );
        assert_eq!(
            app.message_in("@jinshu.agent.edit", "zh-Hans-CN", &args),
            None,
            "the source catalogue's override does not reach another language"
        );
        assert_eq!(
            app.message_in("cart.title", "zh-CN", &serde_json::Value::Null)
                .as_deref(),
            Some("购物车")
        );
        assert_eq!(app.message_in("@jinshu.nope", "en-US", &args), None);
    }

    #[cfg(feature = "js-appservice")]
    #[test]
    fn a_page_lies_on_an_overlay_floor_only_while_its_surface_floats() {
        use lingxia_surface::Role;
        let _views = crate::headless_views();
        let temp = tempfile::tempdir().unwrap();
        let appid = format!("app.lingxia.floats.{}", Uuid::new_v4());
        write_manifest(
            temp.path(),
            &appid,
            r#"{"appId":"APPID","version":"1.0.0","logic":false,"renderer":"gpu","pages":[
            {"name":"home","path":"pages/home/index.js"},
            {"name":"other","path":"pages/other/index.js"}]}"#,
        );
        let app = dev_app(temp.path(), &appid);
        app.set_status(LxAppSessionStatus::Opened);
        app.create_page_for_entry("pages/home/index.js");
        // An aside needs a main to lie beside.
        app.set_surface_width(1200.0);
        let other = "pages/other/index.js";
        let id = |name: &str| format!("{name}-{appid}");
        let view = |opened: &PageSurface| {
            let page = opened.page_instance_id.as_deref().unwrap();
            let page = app.get_page_by_instance_id_str(page).unwrap();
            let view = Arc::new(FactoryEndpoint::default());
            page.attach_gpu_view(view.clone()).unwrap();
            view
        };
        let floats = |view: &FactoryEndpoint| view.3.lock().unwrap().last() == Some(&true);
        let close = |opened: PageSurface| app.close_surface(&opened.id, "programmatic").unwrap();
        // In light the two floors are one colour.
        app.state.lock().unwrap().appearance.resolved = page_chrome::ResolvedAppearance::Dark;
        let color = |role| {
            let looks = app.theme_looks();
            looks.role(role, true, theme::high_contrast())
        };
        let on = |over_others: bool| {
            color(if over_others {
                lingxia_theme::Role::SurfaceOverlay
            } else {
                lingxia_theme::Role::Canvas
            })
        };
        assert_ne!(on(true), on(false));
        // What a host asks with: the surface, the instance or the webtag.
        let floor = |opened: &PageSurface| {
            let instance = opened.page_instance_id.as_deref().unwrap();
            let page = app.get_page_by_instance_id_str(instance).unwrap();
            let answer = app.floor_of(&opened.id).unwrap();
            for shown in [instance, page.webtag().key()] {
                assert_eq!(app.floor_of(shown), Some(answer), "{shown}");
            }
            answer
        };
        assert_eq!(app.floor_of(""), Some(on(false)), "the main page");
        assert_eq!(app.floor_of("gone"), None);

        use plugin_page::PluginPagePlacement;
        for (name, placement, over_others) in [
            ("cover", PluginPagePlacement::Cover, false),
            ("drawer", PluginPagePlacement::Drawer { width: 320.0 }, true),
            (
                "sheet",
                PluginPagePlacement::Sheet { height_ratio: 0.6 },
                true,
            ),
        ] {
            let chrome = plugin_page::native_chrome(placement);
            let request = app.native_surface_request(id(name), other.into(), None, placement);
            let opened = app
                .open_host_page_surface(request, chrome, crate::lxapp::PageServiceCreator::Runtime)
                .unwrap();
            assert_eq!(floats(&view(&opened)), over_others, "{name}");
            assert_eq!(floor(&opened), on(over_others), "{name}");
            close(opened);
        }

        let request = |name: &str| {
            PageSurfaceRequest::new(
                id(name),
                PageSurfaceTarget::Page(PageTarget::Path(other.into())),
            )
            .width(480.0)
            .height(360.0)
        };
        let docked = app
            .open_surface(
                request("aside")
                    .role(Role::Aside)
                    .position(SurfacePosition::Right),
            )
            .unwrap();
        assert_eq!(docked.role, Role::Aside);
        assert!(!floats(&view(&docked)), "beside the others, not over them");
        assert_eq!(floor(&docked), on(false));
        close(docked);

        let dialog = app.open_surface(request("dialog")).unwrap();
        let shown = view(&dialog);
        assert!(floats(&shown));
        assert_eq!(floor(&dialog), on(true));
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(app.set_shell_surface_visible(&dialog.id, true, Some(Role::Aside), None))
            .unwrap();
        assert!(!floats(&shown), "docked while it is open");
        assert_eq!(floor(&dialog), on(false));
        close(dialog);

        let mut whole = request("whole").width(None).height(None);
        whole = whole.width_ratio(1.0).height_ratio(1.0);
        let whole = app.open_surface(whole).unwrap();
        assert!(!floats(&view(&whole)), "nothing is left to lie over");
        assert_eq!(floor(&whole), on(false));
        assert_eq!(
            app.role_of(&whole.id, "line-on-overlay"),
            Some(color(lingxia_theme::Role::LineOnOverlay))
        );
        assert_eq!(app.role_of(&whole.id, "shell"), None);
        close(whole);
    }

    #[cfg(feature = "js-appservice")]
    fn named(name: &str) -> lingxia_theme::Worn {
        let pack = lingxia_theme::Pack {
            name: name.into(),
            ..lingxia_theme::default_pack()
        };
        lingxia_theme::Worn::new(pack, Default::default())
    }

    #[cfg(feature = "js-appservice")]
    #[test]
    fn a_view_takes_the_last_theme_pushed_during_creation() {
        let _views = crate::headless_views();
        let temp = tempfile::tempdir().unwrap();
        let appid = format!("app.example.theme.{}", Uuid::new_v4());
        write_manifest(
            temp.path(),
            &appid,
            r#"{"appId":"APPID","version":"1.0.0","logic":false,"renderer":"gpu","pages":[
            {"name":"home","path":"pages/home/index.js"}]}"#,
        );
        let app = dev_app(temp.path(), &appid);
        app.set_status(LxAppSessionStatus::Opened);
        app.create_page_for_entry("pages/home/index.js");
        let page = app.get_page("pages/home/index.js").unwrap();
        page.push_theme(named("first"), 1);
        page.push_theme(named("second"), 2);
        let view = Arc::new(FactoryEndpoint::default());
        page.attach_gpu_view(view.clone()).unwrap();
        assert_eq!(*view.4.lock().unwrap(), vec![(2, "second".to_owned())]);
    }

    #[cfg(feature = "js-appservice")]
    #[test]
    fn attaching_a_view_does_not_mark_a_later_theme_as_drawn() {
        let _views = crate::headless_views();
        let (temp, _app, page) = gpu_factory_fixture();
        let next = r#"{"name":"second","version":1}"#;
        page.push_theme(named("first"), 1);
        std::fs::write(temp.path().join("theme.json"), next).unwrap();
        let view = Arc::new(FactoryEndpoint::default());
        page.attach_gpu_view(view.clone()).unwrap();
        page.push_theme(named("second"), 2);
        assert_eq!(
            *view.4.lock().unwrap(),
            vec![(1, "first".to_owned()), (2, "second".to_owned())]
        );
    }

    #[cfg(feature = "js-appservice")]
    #[test]
    fn a_restart_in_place_hands_every_open_page_the_theme_its_bundle_has_now() {
        let _views = crate::headless_views();
        let temp = tempfile::tempdir().unwrap();
        let appid = format!("app.lingxia.dev-theme.{}", Uuid::new_v4());
        write_manifest(
            temp.path(),
            &appid,
            r#"{"appId":"APPID","version":"1.0.0","logic":false,"renderer":"gpu","pages":[
            {"name":"home","path":"pages/home/index.js"},
            {"name":"other","path":"pages/other/index.js"}]}"#,
        );
        let theme = temp.path().join("theme.json");
        let save = |name: &str| {
            std::fs::write(&theme, format!(r#"{{"name":"{name}","version":1}}"#)).unwrap()
        };
        save("first");
        let app = dev_app(temp.path(), &appid);
        app.set_status(LxAppSessionStatus::Opened);
        app.set_surface_width(1200.0);
        let view = |page: PageInstance| {
            let view = Arc::new(FactoryEndpoint::default());
            page.attach_gpu_view(view.clone()).unwrap();
            view
        };
        let surface = |name: &str, role| {
            let request = PageSurfaceRequest::new(
                format!("{name}-{appid}"),
                PageSurfaceTarget::Page(PageTarget::Path("pages/other/index.js".into())),
            );
            let request = request.role(role).position(SurfacePosition::Right);
            let opened = app.open_surface(request.width(480.0)).unwrap();
            let page = opened.page_instance_id.as_deref().unwrap();
            view(app.get_page_by_instance_id_str(page).unwrap())
        };
        app.create_page_for_entry("pages/home/index.js");
        let pages = [
            view(app.get_page("pages/home/index.js").unwrap()),
            surface("aside", lingxia_surface::Role::Aside),
            surface("float", lingxia_surface::Role::Float),
        ];
        let shown = || {
            pages
                .iter()
                .map(|view| view.4.lock().unwrap().last().cloned().unwrap())
                .collect::<Vec<_>>()
        };

        save("second");
        app.begin_cold_restart().unwrap();
        let saved = shown();
        assert!(saved.iter().all(|(_, name)| name == "second"), "{saved:?}");

        std::fs::remove_file(&theme).unwrap();
        app.begin_cold_restart().unwrap();
        let removed = shown();
        let default = lingxia_theme::default_pack().name;
        assert!(
            removed.iter().all(|(_, name)| *name == default),
            "{removed:?}"
        );
        // A View drops a push that is not newer.
        assert!(removed.iter().zip(&saved).all(|(new, old)| new.0 > old.0));

        // Each push draws a page again, so one with nothing new stays away.
        app.begin_cold_restart().unwrap();
        assert_eq!(shown(), removed);
    }

    #[test]
    fn gpu_renderer_is_read_from_the_manifest() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let appid = format!("app.lingxia.gpu-config.{}", Uuid::new_v4());
        write_manifest(
            root,
            &appid,
            r#"{
            "appId":"APPID", "version":"1.0.0", "logic":false, "renderer":"gpu",
            "pages":[{"name":"home", "path":"pages/home/index.js"}]
        }"#,
        );
        let page_dir = root.join("pages/home");
        std::fs::create_dir_all(&page_dir).unwrap();
        let page_config = page_dir.join("index.json");
        std::fs::write(
            &page_config,
            r#"{"navigationBar":"none","orientation":"auto"}"#,
        )
        .unwrap();
        let app = dev_app(root, &appid);
        assert_eq!(
            app.find_page_path("pages/home/index").as_deref(),
            Some("pages/home/index.js")
        );
        let config = PageConfig::from_json(&app, "pages/home/index.js").unwrap();
        assert_eq!(app.config().renderer, crate::PageRenderer::Gpu);
        let page = PageInstance::new_headless(appid.clone(), "pages/home/index.js".into(), &app);
        assert_eq!(page.renderer(), crate::PageRenderer::Gpu);
        {
            use crate::bridge::ViewTransport;
            use crate::page::{GpuPageView, PageViewEnvironment};
            #[derive(Default)]
            struct Endpoint(Mutex<Vec<String>>);
            impl GpuPageView for Endpoint {
                fn deliver(
                    &self,
                    _: crate::GpuViewGeneration,
                    _: crate::GpuViewMessage,
                ) -> Result<(), lingxia_error::Error> {
                    Ok(())
                }
                fn write_state(
                    &self,
                    _: crate::GpuViewGeneration,
                    _: crate::GpuStateWrite,
                ) -> Result<(), lingxia_error::Error> {
                    Ok(())
                }
                fn connect(&self, _: crate::GpuViewGeneration) -> Result<(), lingxia_error::Error> {
                    Ok(())
                }
                fn request_leave(
                    &self,
                    _: crate::LeaveReason,
                    _: bool,
                ) -> Result<(), lingxia_error::Error> {
                    Ok(())
                }
                fn update_environment(
                    &self,
                    update: PageViewEnvironment,
                ) -> Result<(), lingxia_error::Error> {
                    self.0.lock().unwrap().push(format!("{update:?}"));
                    Ok(())
                }
                fn reload(&self) -> Result<(), lingxia_error::Error> {
                    self.0.lock().unwrap().push("reload".into());
                    Ok(())
                }
                fn park(&self) -> Result<(), lingxia_error::Error> {
                    self.0.lock().unwrap().push("park".into());
                    Ok(())
                }
                fn retain_surface(&self, retained: bool) -> Result<(), lingxia_error::Error> {
                    self.0.lock().unwrap().push(format!("retain {retained}"));
                    Ok(())
                }
                fn dispose(&self) {
                    self.0.lock().unwrap().push("dispose".into());
                }
            }
            struct RejectDocument;
            impl lingxia_webview::DocumentOutboundGate for RejectDocument {
                fn with_active(&self, _: &mut dyn FnMut()) -> bool {
                    panic!("GPU must not enter a document gate");
                }
            }
            let endpoint = Arc::new(Endpoint::default());
            page.attach_gpu_view(endpoint.clone()).unwrap();
            // The created View already holds its module: the cold open does not reload it.
            page.reload_view().unwrap();
            // Attaching hands the View its text-scale limit, its language and the host's contrast;
            // nothing else.
            let calls = std::mem::take(&mut *endpoint.0.lock().unwrap());
            assert!(
                calls.len() == 3
                    && calls[0].starts_with("TextScaleLimit")
                    && calls[1].starts_with("DisplayLanguage")
                    && calls[2].starts_with("Contrast"),
                "{calls:?}"
            );
            assert!(page.has_live_view());
            assert!(page.webview().is_none());
            assert!(page.attach_gpu_view(endpoint.clone()).is_err());
            assert!(page.post_message_to_view("frame".into()).is_err());
            assert!(
                page.post_message_to_document(
                    lingxia_webview::DocumentGeneration::for_test(1),
                    Arc::new(RejectDocument),
                    "frame".into()
                )
                .is_err()
            );
            page.push_surface_context_value(r#"{"aside":true}"#, 7);
            page.push_view_environment(PageViewEnvironment::DisplayLanguage {
                language: "zh-CN".into(),
                content: "zh-CN".into(),
                revision: 8,
            });
            page.park_view(true);
            assert!(page.document_is_departing());
            page.reload_view().unwrap();
            assert!(!page.document_is_departing());
            page.detach_webview();
            page.detach_webview();
            assert!(!page.has_live_view());
            assert!(page.post_message_to_view("stale".into()).is_err());
            let events = endpoint.0.lock().unwrap();
            assert_eq!(events.len(), 5);
            assert!(events[0].contains("SurfaceContext") && events[0].contains("revision: 7"));
            assert!(events[1].contains("zh-CN") && events[1].contains("revision: 8"));
            assert_eq!(&events[2..], ["park", "reload", "dispose"]);

            app.state.lock().unwrap().open_region = Some(LxAppOpenRegion::Sheet);
            let in_sheet = Arc::new(Endpoint::default());
            page.attach_gpu_view(in_sheet.clone()).unwrap();
            assert!(
                in_sheet
                    .0
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|call| call == "Floats { floats: true }"),
                "a page opened in a sheet lies on an overlay from its first frame"
            );
        }
        assert_eq!(config.orientation, Some(crate::PageOrientation::Auto));
        assert_eq!(app.app_session_class(), crate::AppSessionClass::StandardApp);
    }

    #[test]
    fn the_tab_bar_shows_over_the_current_page_by_its_route_however_it_was_entered() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let appid = format!("app.lingxia.tabbar-route.{}", Uuid::new_v4());
        write_manifest(
            root,
            &appid,
            r#"{
              "appId": "APPID",
              "appName": "Tab route",
              "version": "1.0.0",
              "pages": [
                {"name": "home", "path": "pages/home/index"},
                {"name": "api", "path": "pages/api/index"},
                {"name": "detail", "path": "pages/detail/index"}
              ],
              "tabBar": {
                "items": [
                  {"page": "home", "label": "Home"},
                  {"page": "api", "label": "API"}
                ]
              }
            }"#,
        );
        let app = dev_app(root, &appid);
        // Open, relaunch and an app link all end with one page at the head of the stack.
        let front = |path: &str| {
            let page = PageInstance::new_headless(app.appid.clone(), path.into(), &app);
            let state = app.state.lock().unwrap();
            state
                .pages_by_id
                .lock()
                .unwrap()
                .insert(page.instance_id_string(), page.clone());
            let mut stack = state.page_stack.lock().unwrap();
            stack.clear();
            stack.push_back(page.instance_id_string());
        };
        assert!(!app.tabbar_visible_now(), "no page yet, no bar");
        front("pages/detail/index");
        assert!(
            !app.tabbar_visible_now(),
            "entered on a page outside the tab bar"
        );
        front("pages/home/index");
        assert!(app.tabbar_visible_now());

        app.with_tabbar_mut(|tabbar| tabbar.set_api_hidden(true));
        assert!(!app.tabbar_visible_now(), "hidden by the app on a tab page");
        app.with_tabbar_mut(|tabbar| tabbar.set_api_hidden(false));
        assert!(app.tabbar_visible_now(), "shown again on a tab page");
        front("pages/detail/index");
        assert!(!app.tabbar_visible_now(), "shown, but still off its route");
    }

    #[cfg(feature = "webview")]
    #[test]
    fn shutdown_releases_an_app_whose_page_webview_is_still_being_created() {
        let temp = tempfile::tempdir().unwrap();
        let appid = format!("app.lingxia.pending-create.{}", Uuid::new_v4());
        write_manifest(
            temp.path(),
            &appid,
            r#"{
              "appId": "APPID", "version": "1.0.0", "logic": false,
              "pages": [{"name": "home", "path": "pages/home/index"}]
            }"#,
        );
        // No host answers the create, so the page's view setup stays pending.
        let _host = crate::headless_views();
        let app = dev_app(temp.path(), &appid);
        let page = app.get_or_create_page("pages/home/index");
        assert!(page.view_create_in_flight());
        drop(page);
        let released = Arc::downgrade(&app.0);
        drop(app);
        let deadline = Instant::now() + Duration::from_secs(2);
        while released.strong_count() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            released.strong_count(),
            0,
            "the pending create keeps the app"
        );
    }

    #[test]
    fn relaunch_retires_every_page_but_pinned_services() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let appid = format!("app.lingxia.relaunch-retire.{}", Uuid::new_v4());
        write_manifest(
            root,
            &appid,
            r#"{
              "appId": "APPID",
              "appName": "Relaunch",
              "version": "1.0.0",
              "pages": [
                {"name": "home", "path": "pages/home/index"},
                {"name": "api", "path": "pages/api/index"},
                {"name": "list", "path": "pages/list/index"},
                {"name": "service", "path": "pages/service/index"}
              ],
              "tabBar": {
                "items": [
                  {"page": "home", "label": "Home"},
                  {"page": "api", "label": "API"}
                ]
              }
            }"#,
        );
        let app = dev_app(root, &appid);
        let page = |path: &str| PageInstance::new_headless(app.appid.clone(), path.into(), &app);
        let (home, api, list, service) = (
            page("pages/home/index"),
            page("pages/api/index"),
            page("pages/list/index"),
            page("pages/service/index"),
        );
        {
            let state = app.state.lock().unwrap();
            let mut pages = state.pages_by_id.lock().unwrap();
            for page in [&home, &api, &list, &service] {
                pages.insert(page.instance_id_string(), page.clone());
            }
            // switchTab home → api → home: api stays warm off the stack.
            state
                .page_stack
                .lock()
                .unwrap()
                .push_back(home.instance_id_string());
        }
        for pinned in [&home, &api, &service] {
            app.pin_page_path(pinned);
        }

        let paths = |pages: &[PageInstance]| -> Vec<String> {
            let mut paths: Vec<String> = pages.iter().map(|page| page.path()).collect();
            paths.sort();
            paths
        };
        // The stack, then every parked page: the warm tab and the page left
        // by navigateBack alike, whichever page the relaunch targets.
        let (_, retire) = app.relaunch_retirees();
        assert_eq!(
            retire.first().map(|page| page.path()).as_deref(),
            Some("pages/home/index"),
            "the stack comes first"
        );
        assert_eq!(
            paths(&retire),
            ["pages/api/index", "pages/home/index", "pages/list/index"],
            "the pinned headless service is left alone"
        );

        let ids: Vec<String> = retire
            .iter()
            .map(|page| page.instance_id_string())
            .collect();
        app.remove_pages(&ids);
        assert!(app.pinned_page("pages/api/index").is_none());
        assert!(app.get_page("pages/api/index").is_none());
        assert!(app.get_page("pages/list/index").is_none());
        let fresh = app.get_or_create_page("pages/api/index");
        assert_ne!(fresh.instance_id(), api.instance_id());
        assert!(app.pinned_page("pages/service/index").is_some());
    }

    /// A GPU app with a home and an api tab and a pushed `detail` page, home on the stack.
    fn popped_fixture(renderer: &str) -> (tempfile::TempDir, TestApp, PageInstance) {
        let temp = tempfile::tempdir().unwrap();
        let appid = format!("app.lingxia.popped.{}", Uuid::new_v4());
        write_manifest(
            temp.path(),
            &appid,
            &r#"{
              "appId": "APPID", "version": "1.0.0", "logic": false, "renderer": "RENDERER",
              "pages": [
                {"name": "home", "path": "pages/home/index.js"},
                {"name": "api", "path": "pages/api/index.js"},
                {"name": "detail", "path": "pages/detail/index.js"}
              ],
              "tabBar": {"items": [{"page": "home", "label": "Home"}, {"page": "api", "label": "API"}]}
            }"#
            .replace("RENDERER", renderer),
        );
        let app = dev_app(temp.path(), &appid);
        let page = |path: &str| PageInstance::new_headless(app.appid.clone(), path.into(), &app);
        let (home, api, detail) = (
            page("pages/home/index.js"),
            page("pages/api/index.js"),
            page("pages/detail/index.js"),
        );
        {
            let state = app.state.lock().unwrap();
            let mut pages = state.pages_by_id.lock().unwrap();
            for page in [&home, &api, &detail] {
                pages.insert(page.instance_id_string(), page.clone());
            }
            state
                .page_stack
                .lock()
                .unwrap()
                .push_back(home.instance_id_string());
        }
        app.pin_page_path(&home);
        app.pin_page_path(&api);
        (temp, app, detail)
    }

    #[test]
    fn leaving_full_screen_after_unfolding_notifies_the_host_and_clears_the_lock() {
        use crate::PageOrientation::Landscape;
        use lingxia_platform::fake::Call;

        let (_temp, app, page) = popped_fixture("gpu");
        let phone = app.platform.screen_info();
        assert!(page.set_presentation_orientation(Some(Landscape)));
        assert_eq!(app.get_page_orientation(&page.path()).mode, Landscape);
        let update = Call::UpdateOrientation {
            app: app.appid.clone(),
        };
        assert_eq!(
            app.platform.calls_to("update_orientation_ui"),
            std::slice::from_ref(&update)
        );
        app.platform.set_screen_info(lingxia_platform::ScreenInfo {
            width: 600.0,
            ..phone.clone()
        });

        // Exit before the display listener has had a chance to release the phone lock.
        assert!(page.set_presentation_orientation(None));
        assert!(!page.set_presentation_orientation(None));
        assert_eq!(
            app.platform.calls_to("update_orientation_ui"),
            [update.clone(), update]
        );
        assert_eq!(
            app.get_page_orientation(&page.path()),
            OrientationConfig::default()
        );
        app.platform.set_screen_info(phone);
        assert_eq!(
            app.get_page_orientation(&page.path()),
            OrientationConfig::default()
        );
    }

    #[test]
    fn folding_back_restores_the_full_screen_picture_over_the_page_lock() {
        use crate::PageOrientation::{Landscape, Portrait};

        let (_temp, app, page) = popped_fixture("gpu");
        let phone = app.platform.screen_info();
        page.set_orientation_lock(OrientationConfig::from_label("portrait"));
        assert!(page.set_presentation_orientation(Some(Landscape)));
        let mode = || app.get_page_orientation(&page.path()).mode;
        assert_eq!(mode(), Landscape);
        app.platform.set_screen_info(lingxia_platform::ScreenInfo {
            width: 1077.0,
            height: 674.0,
            scale: phone.scale,
        });
        assert_eq!(mode(), Portrait);
        app.platform.set_screen_info(phone);
        assert_eq!(mode(), Landscape);
    }

    #[test]
    fn unlocking_orientation_hands_a_page_without_its_own_back_to_the_app_default() {
        let (_temp, app, detail) = popped_fixture("gpu");
        let path = detail.path();
        detail.set_orientation_lock(OrientationConfig::from_label("landscape"));
        assert_eq!(
            app.get_page_orientation(&path).mode,
            crate::PageOrientation::Landscape
        );
        detail.set_orientation_lock(None);
        assert_eq!(
            app.get_page_orientation(&path),
            OrientationConfig::default(),
            "the unlock removes the lock; it does not force sensor rotation"
        );
    }

    #[test]
    fn an_orientation_lock_belongs_to_the_page_that_placed_it_and_ends_at_unload() {
        let (_temp, app, detail) = popped_fixture("gpu");
        let home = app.get_page("pages/home/index.js").expect("home page");
        detail.set_orientation_lock(OrientationConfig::from_label("landscape"));
        assert_eq!(
            app.get_page_orientation(&home.path()),
            OrientationConfig::default(),
            "another page does not inherit the lock"
        );
        detail.dispatch_lifecycle_event(crate::lifecycle::PageLifecycleEvent::OnUnload);
        assert_eq!(detail.orientation_lock(), None, "leaving releases the lock");
    }

    #[test]
    fn the_same_page_twice_keeps_each_instances_orientation_lock() {
        let (_temp, app, _) = popped_fixture("gpu");
        let path = "pages/detail/index.js";
        let first = PageInstance::new_headless(app.appid.clone(), path.into(), &app);
        let second = PageInstance::new_headless(app.appid.clone(), path.into(), &app);
        {
            let state = app.state.lock().unwrap();
            let mut pages = state.pages_by_id.lock().unwrap();
            let mut stack = state.page_stack.lock().unwrap();
            for page in [&first, &second] {
                pages.insert(page.instance_id_string(), page.clone());
                stack.push_back(page.instance_id_string());
            }
        }
        let mode = |app: &LxApp| app.get_page_orientation(path).mode;
        first.set_orientation_lock(OrientationConfig::from_label("landscape"));
        assert_eq!(
            app.get_page_orientation(path),
            OrientationConfig::default(),
            "the instance in front has no lock of its own"
        );
        second.set_orientation_lock(OrientationConfig::from_label("portrait"));
        assert_eq!(mode(&app), crate::PageOrientation::Portrait);

        second.dispatch_lifecycle_event(crate::lifecycle::PageLifecycleEvent::OnUnload);
        {
            let state = app.state.lock().unwrap();
            state.page_stack.lock().unwrap().pop_back();
            state
                .pages_by_id
                .lock()
                .unwrap()
                .remove(&second.instance_id_string());
        }
        assert_eq!(
            mode(&app),
            crate::PageOrientation::Landscape,
            "back on the first instance, its lock applies again"
        );
        first.dispatch_lifecycle_event(crate::lifecycle::PageLifecycleEvent::OnUnload);
        assert_eq!(first.orientation_lock(), None);
    }

    fn live(app: &LxApp, page: &PageInstance) -> bool {
        app.get_page_by_instance_id_str(&page.instance_id_string())
            .is_some()
    }

    const GRACE: Duration = LxApp::POPPED_GPU_PAGE_GRACE;

    #[test]
    fn a_popped_gpu_page_is_disposed_once_its_grace_ends() {
        let (_temp, app, detail) = popped_fixture("gpu");
        let endpoint = Arc::new(FactoryEndpoint::default());
        detail.attach_gpu_view(endpoint.clone()).unwrap();
        let left = Instant::now();
        assert!(app.note_popped_gpu_page(&detail, left));
        app.dispose_popped_gpu_pages(left + GRACE - Duration::from_millis(1));
        assert!(live(&app, &detail), "disposed inside its grace");
        app.dispose_popped_gpu_pages(left + GRACE);
        assert!(!live(&app, &detail));
        // `detail` stays held, as a platform view holds its page.
        assert_eq!(
            endpoint.0.load(Ordering::SeqCst),
            1,
            "its view was not disposed"
        );
        drop(detail);
        assert_eq!(endpoint.0.load(Ordering::SeqCst), 1, "disposed twice");
    }

    #[test]
    fn a_gpu_page_entered_again_within_its_grace_stays_warm() {
        let (_temp, app, detail) = popped_fixture("gpu");
        let left = Instant::now();
        assert!(app.note_popped_gpu_page(&detail, left));
        let id = detail.instance_id_string();
        app.state
            .lock()
            .unwrap()
            .page_stack
            .lock()
            .unwrap()
            .push_back(id.clone());
        app.dispose_popped_gpu_pages(left + GRACE * 4);
        assert!(live(&app, &detail), "a page on the stack was disposed");

        // Popped again: its grace starts over.
        app.state
            .lock()
            .unwrap()
            .page_stack
            .lock()
            .unwrap()
            .retain(|entry| entry != &id);
        let again = left + GRACE * 5;
        assert!(app.note_popped_gpu_page(&detail, again));
        app.dispose_popped_gpu_pages(again + GRACE / 2);
        assert!(live(&app, &detail));
        app.dispose_popped_gpu_pages(again + GRACE);
        assert!(!live(&app, &detail));
    }

    #[test]
    fn an_entry_that_lands_on_a_popped_gpu_page_starts_its_grace_over() {
        let (_temp, app, detail) = popped_fixture("gpu");
        let entered = Instant::now();
        assert!(app.note_popped_gpu_page(&detail, entered - GRACE));
        let landed = app.create_page_for_entry("pages/detail/index.js");
        assert_eq!(landed.instance_id_string(), detail.instance_id_string());

        // Logic is still rebuilding the page, so it is not on the stack yet.
        app.dispose_popped_gpu_pages(entered + GRACE / 2);
        assert!(live(&app, &detail), "disposed under the entry");

        // The entry never came: the page is given up after all.
        app.dispose_popped_gpu_pages(Instant::now() + GRACE);
        assert!(!live(&app, &detail));
    }

    #[test]
    fn tab_pages_and_webview_pages_are_never_disposed_for_leaving() {
        let (_temp, app, _detail) = popped_fixture("gpu");
        let api = app.pinned_page("pages/api/index.js").unwrap();
        let left = Instant::now();
        assert!(!app.note_popped_gpu_page(&api, left));
        app.dispose_popped_gpu_pages(left + GRACE * 10);
        assert!(live(&app, &api));

        let (_temp, app, detail) = popped_fixture("webview");
        assert!(!app.note_popped_gpu_page(&detail, left));
        app.dispose_popped_gpu_pages(left + GRACE * 10);
        assert!(live(&app, &detail), "a WebView page lost its warm path");
    }

    #[test]
    fn a_relaunch_inside_the_grace_disposes_the_page_once() {
        let (_temp, app, detail) = popped_fixture("gpu");
        let endpoint = Arc::new(FactoryEndpoint::default());
        detail.attach_gpu_view(endpoint.clone()).unwrap();
        let left = Instant::now();
        assert!(app.note_popped_gpu_page(&detail, left));
        app.remove_pages(&[detail.instance_id_string()]);
        assert_eq!(endpoint.0.load(Ordering::SeqCst), 1);
        app.dispose_popped_gpu_pages(left + GRACE);
        drop(detail);
        assert_eq!(endpoint.0.load(Ordering::SeqCst), 1, "disposed twice");
        assert!(
            app.state
                .lock()
                .unwrap()
                .popped_gpu_pages
                .lock()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn reload_manifest_picks_up_pages_and_tabbar() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let appid = format!("app.lingxia.reload-pages.{}", Uuid::new_v4());
        write_manifest(
            root,
            &appid,
            r#"{
              "appId": "APPID",
              "appName": "Reload",
              "version": "1.0.0",
              "pages": [
                {"name": "home", "path": "pages/home/index"},
                {"name": "list", "path": "pages/list/index"}
              ]
            }"#,
        );
        let app = dev_app(root, &appid);
        assert_eq!(
            app.page_entries()
                .into_iter()
                .map(|page| page.name)
                .collect::<Vec<_>>(),
            ["home", "list"]
        );
        assert!(app.get_tabbar().is_none());

        write_manifest(
            root,
            &appid,
            r#"{
              "appId": "APPID",
              "appName": "Reload",
              "version": "1.0.0",
              "pages": [
                {"name": "home", "path": "pages/home/index"},
                {"name": "list", "path": "pages/list/index"},
                {"name": "settings", "path": "pages/settings/index"}
              ],
              "tabBar": {
                "items": [
                  {"page": "home", "label": "Home"},
                  {"page": "settings", "label": "Settings"}
                ]
              }
            }"#,
        );
        app.reload_manifest().expect("reload manifest");
        assert_eq!(
            app.page_entries()
                .into_iter()
                .map(|page| page.name)
                .collect::<Vec<_>>(),
            ["home", "list", "settings"]
        );
        assert_eq!(
            app.find_page_path_by_name("settings").as_deref(),
            Some("pages/settings/index")
        );
        let tabbar = app.get_tabbar().expect("tabbar after reload");
        assert_eq!(tabbar.items.len(), 2);
        assert_eq!(tabbar.items[0].page, "home");
        assert_eq!(tabbar.items[1].page, "settings");
        assert_eq!(tabbar.items[1].text.as_deref(), Some("Settings"));

        write_manifest(
            root,
            &appid,
            r#"{
              "appId": "APPID",
              "appName": "Reload",
              "version": "1.0.0",
              "pages": [
                {"name": "home", "path": "pages/home/index"},
                {"name": "list", "path": "pages/list/index"},
                {"name": "settings", "path": "pages/settings/index"}
              ],
              "tabBar": {
                "items": [
                  {"page": "home", "label": "Home"},
                  {"page": "settings", "label": "Settings2"}
                ]
              }
            }"#,
        );
        app.with_tabbar_mut(|tabbar| {
            tabbar.set_selected_index(1);
        });
        assert_eq!(app.get_tabbar().expect("tabbar").selected_index, 1);

        app.reload_manifest().expect("reload tabBar text");
        let tabbar = app.get_tabbar().expect("tabbar after text reload");
        assert_eq!(tabbar.items[1].text.as_deref(), Some("Settings2"));
        assert_eq!(tabbar.selected_index, 1);
    }

    #[test]
    fn back_and_home_follow_the_stack_through_reloads_restarts_and_appearance() {
        let _host = crate::headless_views();
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let appid = format!("app.lingxia.stack-chrome.{}", Uuid::new_v4());
        write_manifest(
            root,
            &appid,
            r#"{
              "appId": "APPID",
              "appName": "Stack",
              "version": "1.0.0",
              "pages": [
                {"name": "home", "path": "pages/home/index"},
                {"name": "profile", "path": "pages/profile/index"},
                {"name": "report", "path": "pages/report/index"}
              ]
            }"#,
        );
        for page in ["home", "profile", "report"] {
            let dir = root.join("pages").join(page);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("index.json"),
                r#"{"navigationBar":{"title":"Declared"}}"#,
            )
            .unwrap();
        }
        let app = dev_app(root, &appid);
        // Opened alone at a page that is not the initial route: Home, no Back.
        let profile = app.get_or_create_page("pages/profile/index");
        app.push_to_page_stack(&profile).unwrap();
        let alone = app.get_navbar_state("pages/profile/index");
        assert!(!alone.show_back_button && alone.home_button_visible());
        // Pushed over it: Back on the report, Home stays on the page beneath.
        let report = app.get_or_create_page("pages/report/index");
        app.push_to_page_stack(&report).unwrap();
        report
            .get_navbar_state_mut(|navbar| navbar.set_runtime_title(Some("Weekly report".into())));
        let check = |step: &str| {
            let top = app.get_navbar_state("pages/report/index");
            let beneath = app.get_navbar_state("pages/profile/index");
            assert!(top.show_back_button, "{step}: Back on the pushed page");
            assert!(!top.home_button_visible(), "{step}: no Home over a page");
            assert_eq!(top.title(), "Weekly report", "{step}: Logic's title stays");
            assert!(
                !beneath.show_back_button && beneath.home_button_visible(),
                "{step}: the root keeps Home"
            );
            let info = app.runtime_info().navigation_bar.expect("bar");
            assert!(info.back.shown && !info.home.shown, "{step}: {info:?}");
            assert_eq!(info.back.depth, 2, "{step}");
        };
        check("pushed");
        type Step = fn(&Arc<LxApp>);
        let steps: [(&str, Step); 3] = [
            ("config reload", |app| app.refresh_live_page_config()),
            ("clean-cache restart", |app| {
                let _ = crate::LxAppDelegate::on_lxapp_event(
                    app,
                    crate::LxAppUiEventType::CapsuleClick,
                    "clean_cache_cold_restart".into(),
                );
            }),
            ("appearance", |app| {
                let _ = app.adopt_host_appearance();
            }),
        ];
        for order in [[0, 1, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
            for index in order {
                let (name, step) = steps[index];
                step(&app);
                check(name);
            }
        }
        // Popping back to the root: Home there, no Back.
        app.pop_from_page_stack();
        let root_page = app.get_navbar_state("pages/profile/index");
        assert!(!root_page.show_back_button && root_page.home_button_visible());
    }

    #[test]
    fn reload_applies_the_page_config_navigation_bar() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let appid = format!("app.lingxia.reload-navbar.{}", Uuid::new_v4());
        write_manifest(
            root,
            &appid,
            r#"{
              "appId": "APPID",
              "appName": "Reload",
              "version": "1.0.0",
              "pages": [{"name": "home", "path": "pages/home/index"}]
            }"#,
        );
        let page_dir = root.join("pages/home");
        std::fs::create_dir_all(&page_dir).unwrap();
        std::fs::write(page_dir.join("index.json"), r#"{"navigationBar":"native"}"#).unwrap();
        let app = dev_app(root, &appid);
        let page =
            PageInstance::new_headless(app.appid.clone(), "pages/home/index".to_string(), &app);
        assert!(
            page.get_page_state()
                .expect("page state")
                .navbar_state
                .show_navbar
        );

        std::fs::write(page_dir.join("index.json"), r#"{"navigationBar":"none"}"#).unwrap();
        page.apply_reloaded_page_json(&app);
        assert!(
            !page
                .get_page_state()
                .expect("page state")
                .navbar_state
                .show_navbar
        );
    }

    #[test]
    fn plugin_flow_enforces_single_open_isolates_nav_current_and_cancels_cleanly() {
        let _host = crate::headless_views();
        let temp = tempfile::tempdir().unwrap();
        let host_root = temp.path().join("host");
        let plugin_root = temp.path().join("plugin-pay");
        std::fs::create_dir_all(host_root.join("pages/home")).unwrap();
        std::fs::create_dir_all(plugin_root.join("pages/checkout")).unwrap();
        std::fs::create_dir_all(plugin_root.join("pages/confirm")).unwrap();

        let appid = format!("app.lingxia.plugin-flow.{}", Uuid::new_v4());
        write_manifest(
            &host_root,
            &appid,
            r#"{
              "appId": "APPID",
              "appName": "Host",
              "version": "1.0.0",
              "pages": [{"name": "home", "path": "pages/home/index"}],
              "plugins": {
                "pay": {"lxPluginId": "com.example.pay", "version": "^1.0.0"}
              }
            }"#,
        );
        std::fs::write(
            plugin_root.join("lxplugin.json"),
            serde_json::json!({
              "minRuntime": crate::SDK_RUNTIME_VERSION,
              "lxPluginId": "com.example.pay",
              "version": "1.2.0",
              "maxTextScale": 1.4,
              "pages": [
                {"name": "checkout", "path": "pages/checkout/index"},
                {"name": "confirm", "path": "pages/confirm/index"}
              ]
            })
            .to_string(),
        )
        .unwrap();
        crate::plugin::register_dev_plugin_source(&appid, "com.example.pay", plugin_root.clone());

        let app = dev_app(&host_root, &appid);
        assert_eq!(
            app.locked_plugin("com.example.pay")
                .expect("locked dev plugin")
                .manifest
                .max_text_scale(),
            1.4
        );

        let home = PageInstance::new_headless(app.appid.clone(), "pages/home/index".into(), &app);
        {
            let state = app.state.lock().unwrap();
            state
                .pages_by_id
                .lock()
                .unwrap()
                .insert(home.instance_id_string(), home.clone());
            state
                .page_stack
                .lock()
                .unwrap()
                .push_back(home.instance_id_string());
        }
        app.publish_current_page();

        // Hidden host must refuse plugin.open.
        app.shown.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(app.begin_plugin_flow("com.example.pay").is_err());

        // Visible host allows opening one flow and rejects concurrent open.
        app.shown.store(true, std::sync::atomic::Ordering::SeqCst);
        let (flow_id, rx) = app
            .begin_plugin_flow("com.example.pay")
            .expect("begin flow");
        assert!(app.begin_plugin_flow("com.example.pay").is_err());
        app.prepare_plugin_flow_turn(flow_id).expect("prepare turn");

        let checkout = PageInstance::new_headless(
            app.appid.clone(),
            "lxplugin/com.example.pay/pages/checkout/index?orderId=42".into(),
            &app,
        );
        let confirm = PageInstance::new_headless(
            app.appid.clone(),
            "lxplugin/com.example.pay/pages/confirm/index".into(),
            &app,
        );
        {
            let state = app.state.lock().unwrap();
            let mut pages = state.pages_by_id.lock().unwrap();
            pages.insert(checkout.instance_id_string(), checkout.clone());
            pages.insert(confirm.instance_id_string(), confirm.clone());
            let mut stack = state.page_stack.lock().unwrap();
            stack.push_back(checkout.instance_id_string());
            stack.push_back(confirm.instance_id_string());
        }
        app.mark_plugin_flow_opened(flow_id);
        app.publish_current_page();

        // Host nav.current sees underlying host page while plugin nav.current sees plugin page!
        assert_eq!(app.nav_current().1["page"], "home");
        assert_eq!(
            app.plugin_nav_current("com.example.pay").1["page"],
            "confirm"
        );
        assert_eq!(app.plugin_flow_base_index("com.example.pay").unwrap(), 1);

        // Closing with JSON payload pops all plugin pages and resolves rx with Closed(json).
        let popped = app
            .close_plugin_flow(
                "com.example.pay",
                flow_id,
                PluginFlowResult::Ok(r#"{"status":"paid","txId":"tx1"}"#.into()),
            )
            .expect("close flow");
        assert!(popped);
        assert_eq!(app.get_page_stack_size(), 1);
        assert_eq!(
            rx.blocking_recv().unwrap(),
            PluginFlowResult::Ok(r#"{"status":"paid","txId":"tx1"}"#.into())
        );

        // Opening another flow and shrinking stack back to host page resolves Canceled.
        let (flow2, rx2) = app
            .begin_plugin_flow("com.example.pay")
            .expect("begin flow 2");
        app.prepare_plugin_flow_turn(flow2).unwrap();
        {
            let state = app.state.lock().unwrap();
            state
                .pages_by_id
                .lock()
                .unwrap()
                .insert(checkout.instance_id_string(), checkout.clone());
            state
                .page_stack
                .lock()
                .unwrap()
                .push_back(checkout.instance_id_string());
        }
        app.mark_plugin_flow_opened(flow2);
        app.pop_from_page_stack();
        assert_eq!(rx2.blocking_recv().unwrap(), PluginFlowResult::Canceled);

        // Surface-backed flow (float/window): rejects stack nav, ignores host stack nav,
        // and settles Canceled when its surface closes.
        let (flow3, rx3) = app
            .begin_plugin_flow("com.example.pay")
            .expect("begin surface flow");
        app.prepare_plugin_flow_turn(flow3).unwrap();
        app.attach_plugin_flow_surface(flow3, "plugin-flow:com.example.pay:3".into());
        assert!(app.plugin_flow_base_index("com.example.pay").is_err());
        assert!(
            !app.cancel_active_plugin_flow_for_host_nav()
                .expect("host nav should not cancel surface flow")
        );
        app.check_plugin_flow_after_surface_closed("other-surface");
        assert!(rx3.is_empty());
        app.check_plugin_flow_after_surface_closed("plugin-flow:com.example.pay:3");
        assert_eq!(rx3.blocking_recv().unwrap(), PluginFlowResult::Canceled);

        crate::plugin::clear_dev_plugin_sources_for_app(&appid);
    }

    #[cfg(feature = "js-appservice")]
    #[test]
    fn native_plugin_flow_runs_beside_the_host_flow_and_settles_by_close_or_surface() {
        let _host = crate::headless_views();
        let temp = tempfile::tempdir().unwrap();
        let host_root = temp.path().join("host");
        let plugin_root = temp.path().join("plugin-account");
        std::fs::create_dir_all(host_root.join("pages/home")).unwrap();
        std::fs::create_dir_all(plugin_root.join("pages/signin")).unwrap();
        std::fs::create_dir_all(plugin_root.join("pages/manage")).unwrap();

        let appid = format!("app.lingxia.native-plugin-flow.{}", Uuid::new_v4());
        write_manifest(
            &host_root,
            &appid,
            r#"{
              "appId": "APPID",
              "appName": "Host",
              "version": "1.0.0",
              "pages": [{"name": "home", "path": "pages/home/index"}],
              "plugins": {
                "account": {"lxPluginId": "com.example.account", "version": "^1.0.0"}
              }
            }"#,
        );
        std::fs::write(
            plugin_root.join("lxplugin.json"),
            serde_json::json!({
              "minRuntime": crate::SDK_RUNTIME_VERSION,
              "lxPluginId": "com.example.account",
              "version": "1.0.0",
              "pages": [
                {"name": "signin", "path": "pages/signin/index"},
                {"name": "manage", "path": "pages/manage/index"}
              ]
            })
            .to_string(),
        )
        .unwrap();
        crate::plugin::register_dev_plugin_source(&appid, "com.example.account", plugin_root);
        let app = dev_app(&host_root, &appid);

        assert_eq!(
            app.native_plugin_page_path("com.example.account", None)
                .unwrap(),
            "pages/signin/index"
        );
        assert_eq!(
            app.native_plugin_page_path("com.example.account", Some("manage"))
                .unwrap(),
            "pages/manage/index"
        );
        assert!(
            app.native_plugin_page_path("com.example.account", Some("missing"))
                .is_err()
        );

        // A hidden host still opens a native flow; a second one for the same plugin waits.
        app.shown.store(false, std::sync::atomic::Ordering::SeqCst);
        let (flow, rx) = app
            .begin_native_plugin_flow("com.example.account", true)
            .expect("begin native flow");
        assert!(
            app.begin_native_plugin_flow("com.example.account", false)
                .is_err()
        );
        assert_eq!(
            app.attach_native_plugin_surface(flow, "native:1", "page-1"),
            Some(true)
        );

        // With no `lx.plugin.open` flow of its own, `lx.plugin.close` ends the native one.
        let popped = app
            .close_plugin_flow(
                "com.example.account",
                app.front_plugin_flow("com.example.account").unwrap(),
                PluginFlowResult::Ok(r#"{"ok":true}"#.into()),
            )
            .unwrap();
        assert!(!popped);
        assert_eq!(
            rx.blocking_recv().unwrap(),
            PluginFlowResult::Ok(r#"{"ok":true}"#.into())
        );

        // Its surface closing by any path cancels it; an unrelated surface does not.
        let (flow2, rx2) = app
            .begin_native_plugin_flow("com.example.account", false)
            .expect("begin native flow 2");
        assert_eq!(
            app.attach_native_plugin_surface(flow2, "native:2", "page-2"),
            Some(false)
        );
        app.check_plugin_flow_after_surface_closed("other-surface");
        assert!(rx2.is_empty());
        app.check_plugin_flow_after_surface_closed("native:2");
        assert_eq!(rx2.blocking_recv().unwrap(), PluginFlowResult::Canceled);

        // Ending a stale flow id leaves the current flow alone.
        let (flow3, rx3) = app
            .begin_native_plugin_flow("com.example.account", false)
            .expect("begin native flow 3");
        app.end_native_plugin_flow("com.example.account", flow2, PluginFlowResult::Canceled);
        assert!(rx3.is_empty());
        app.end_native_plugin_flow("com.example.account", flow3, PluginFlowResult::Canceled);
        assert_eq!(rx3.blocking_recv().unwrap(), PluginFlowResult::Canceled);

        // The host opens a page over the plugin's own flow: close ends the page in front.
        let account = "com.example.account";
        app.shown.store(true, std::sync::atomic::Ordering::SeqCst);
        let home = PageInstance::new_headless(app.appid.clone(), "pages/home/index".into(), &app);
        {
            let state = app.state.lock().unwrap();
            let id = home.instance_id_string();
            state.pages_by_id.lock().unwrap().insert(id.clone(), home);
            state.page_stack.lock().unwrap().push_back(id);
        }
        let (own, mut own_rx) = app.begin_plugin_flow(account).expect("begin own flow");
        app.prepare_plugin_flow_turn(own).unwrap();
        app.mark_plugin_flow_opened(own);
        let (over, over_rx) = app.begin_native_plugin_flow(account, false).unwrap();
        assert_eq!(app.front_plugin_flow(account), Some(own), "not up yet");
        app.attach_native_plugin_surface(over, "native:4", "page-4");
        let front = app.front_plugin_flow(account).unwrap();
        assert_eq!(front, over);
        let signed_in = PluginFlowResult::Ok(r#""signed in""#.into());
        app.close_plugin_flow(account, front, signed_in.clone())
            .unwrap();
        assert_eq!(over_rx.blocking_recv().unwrap(), signed_in);

        // The same close once more, or one the user's dismissal overtook, spares the flow beneath.
        app.close_plugin_flow(account, front, signed_in.clone())
            .unwrap();
        assert!(own_rx.try_recv().is_err());
        assert_eq!(app.front_plugin_flow(account), Some(own));
        app.close_plugin_flow(account, own, signed_in.clone())
            .unwrap();
        assert_eq!(own_rx.blocking_recv().unwrap(), signed_in);
        assert_eq!(app.front_plugin_flow(account), None);

        // The plugin's own page opens later, on the stack: it lies under what the host has open.
        let (over, _over_rx) = app.begin_native_plugin_flow(account, true).unwrap();
        app.attach_native_plugin_surface(over, "native:5", "page-5");
        let (own, _own_rx) = app.begin_plugin_flow(account).expect("begin own flow");
        assert_eq!(app.front_plugin_flow(account), Some(over), "opening");
        app.prepare_plugin_flow_turn(own).unwrap();
        app.mark_plugin_flow_opened(own);
        assert_eq!(app.front_plugin_flow(account), Some(over), "on the stack");
        app.attach_plugin_flow_surface(own, "float".into());
        assert_eq!(app.front_plugin_flow(account), Some(own), "a float");

        crate::plugin::clear_dev_plugin_sources_for_app(&appid);
    }
}

#[cfg(test)]
mod sheet_opener_tests {
    use super::*;
    use lingxia_platform::traits::app_runtime::LxAppOpenMode;

    #[test]
    fn a_sheet_never_opens_once_the_lxapp_that_asked_for_it_has_closed() {
        let _host = crate::headless_views();
        let root = std::env::temp_dir().join(format!("lingxia-sheet-opener-{}", Uuid::new_v4()));
        let platform = Platform::new(
            root.join("data").display().to_string(),
            root.join("cache").display().to_string(),
            "en-US".to_string(),
        )
        .expect("test platform");
        let manager = LxApps::new(platform, LxAppWorkers::init(1).unwrap(), 2);
        let ids = [
            format!("app.lingxia.sheet-opener.{}", Uuid::new_v4()),
            format!("app.lingxia.sheet.{}", Uuid::new_v4()),
        ];
        for id in &ids {
            register_synthetic_lxapp(id.clone());
        }
        let opener = manager
            .ensure_lxapp(ids[0].clone(), Channel::Release)
            .unwrap();
        let sheet = manager
            .ensure_lxapp(ids[1].clone(), Channel::Release)
            .unwrap();
        let asked_by = |opener: Weak<LxApp>| {
            let mut options = LxAppStartupOptions::default()
                .set_open_mode(LxAppOpenMode::Sheet)
                .set_sheet(Some(Default::default()));
            options.opener = Some(opener);
            options
        };

        opener.set_status(LxAppSessionStatus::Opened);
        assert_eq!(
            sheet_opener(&asked_by(Arc::downgrade(&opener))).unwrap(),
            Some(ids[0].clone()),
            "an open opener holds the sheet, whichever lxapp is in front"
        );

        let closing = [LxAppSessionStatus::Closing, LxAppSessionStatus::Closed];
        let gone = closing
            .into_iter()
            .map(|status| (Some(status), Arc::downgrade(&opener)))
            .chain([(None, Weak::new())]);
        for (status, weak) in gone {
            if let Some(status) = status {
                opener.set_status(status);
            }
            let error = sheet.open(asked_by(weak)).unwrap_err();
            assert_eq!(
                (error.code(), error.reason()),
                (lingxia_error::code::INVALID_STATE, Some("appClosed")),
                "{status:?}"
            );
            assert_eq!(sheet.current_open_region(), None, "no region claimed");
            assert_eq!(sheet.status(), LxAppSessionStatus::Closed);
        }
        for id in &ids {
            manager.retire_lxapp(id).unwrap();
        }
    }
}

/// What a GPU page reads from its package, each under its own byte cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GpuFile {
    Image,
    /// A body the page's `fetch` reads.
    Fetch,
}

impl GpuFile {
    pub(crate) fn limit(self) -> u64 {
        match self {
            Self::Image => crate::page::view_limits::IMAGE_BYTES as u64,
            Self::Fetch => 64 << 20,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Fetch => "fetch",
        }
    }

    pub(crate) fn too_large(self) -> lingxia_error::Error {
        lingxia_error::Error::new(
            lingxia_error::code::QUOTA,
            format!(
                "{} resource exceeds {} MiB",
                self.name(),
                self.limit() >> 20
            ),
        )
    }
}

/// Reads `reader` whole under `kind`'s cap; a file whose `len` is known is refused before reading.
fn read_bounded(
    len: Option<u64>,
    reader: impl Read,
    kind: GpuFile,
) -> Result<Vec<u8>, lingxia_error::Error> {
    let limit = kind.limit();
    if len.is_some_and(|len| len > limit) {
        return Err(kind.too_large());
    }
    // Sized up front, so a large body is never copied while it grows.
    let mut bytes = Vec::with_capacity(len.unwrap_or(0) as usize);
    reader
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| lingxia_error::Error::not_found(e.to_string()))?;
    if bytes.len() as u64 > limit {
        return Err(kind.too_large());
    }
    Ok(bytes)
}
