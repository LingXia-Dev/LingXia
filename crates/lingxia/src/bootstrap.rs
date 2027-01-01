use rong_rt::{InstallGlobalExecutorError, RongExecutor};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

fn default_runtime_threads() -> usize {
    std::thread::available_parallelism()
        .map(|count| count.get().min(4))
        .unwrap_or(1)
}

fn install_global_executor() {
    let executor = match RongExecutor::builder()
        .threads(default_runtime_threads())
        .thread_name("lingxia")
        .build()
    {
        Ok(executor) => executor,
        Err(err) => {
            log::warn!("Failed to build dedicated RongExecutor: {}", err);
            return;
        }
    };

    match executor.install_global() {
        Ok(()) => {
            log::info!("Installed dedicated RongExecutor for host async work");
        }
        // rong_rt offers no way to probe for an installed global executor, so
        // discarding the freshly built executor on AlreadyInstalled is accepted.
        Err(InstallGlobalExecutorError::AlreadyInstalled) => {}
    }
}

pub(crate) fn load_bundled_app_config(
    runtime: &std::sync::Arc<lingxia_platform::Platform>,
) -> Option<lingxia_host_config::AppConfig> {
    use lingxia_platform::traits::prelude::*;
    use std::io::Read;

    let mut reader = match runtime.read_asset("app.json") {
        Ok(reader) => reader,
        Err(e) => {
            log::error!("Failed to read app.json: {}", e);
            return None;
        }
    };
    let mut content = String::new();
    if let Err(e) = reader.read_to_string(&mut content) {
        log::error!("Failed to read app.json: {}", e);
        return None;
    }
    match lingxia_host_config::AppConfig::parse_and_validate(&content) {
        Ok(mut config) => {
            let ui = load_ui_config(runtime);
            if let Some(ui) = ui.as_ref() {
                config.guest_surfaces = guest_surfaces_from_ui_config(ui);
                if let Some(content) = launch_content(
                    ui,
                    &config.home_app_id,
                    runtime.capabilities().desktop.is_some(),
                ) {
                    let _ = LAUNCH_CONTENT.set(content.clone());
                }
            }
            if let Some(mut generated) = ui.as_ref().and_then(panels_from_ui_config) {
                if let Some(existing) = config.panels.as_mut() {
                    let mut ids = existing
                        .items
                        .iter()
                        .map(|item| item.id.clone())
                        .collect::<std::collections::HashSet<_>>();
                    existing.items.extend(
                        generated
                            .items
                            .drain(..)
                            .filter(|item| ids.insert(item.id.clone())),
                    );
                } else {
                    config.panels = Some(generated);
                }
            }
            Some(config)
        }
        Err(e) => {
            log::error!("Failed to load app configuration: {}", e);
            None
        }
    }
}

fn load_ui_config(
    runtime: &std::sync::Arc<lingxia_platform::Platform>,
) -> Option<serde_json::Value> {
    use lingxia_platform::traits::prelude::*;
    use std::io::Read;

    let mut reader = runtime.read_asset("ui.json").ok()?;
    let mut content = String::new();
    reader.read_to_string(&mut content).ok()?;
    serde_json::from_str::<serde_json::Value>(&content).ok()
}

// Desktop mains register their starts with the graph. A tray root has no main.
fn launch_content<'a>(
    ui: &'a serde_json::Value,
    home: &str,
    desktop: bool,
) -> Option<&'a serde_json::Value> {
    let id = ui["launch"]["initialSurface"].as_str()?;
    let surface = ui["surfaces"].as_array()?.iter().find(|s| s["id"] == id)?;
    let role = if desktop { "float" } else { "main" };
    let content = &surface["content"];
    let app = content["appId"].as_str()?;
    (surface["role"] == role
        && content["kind"] == "lxapp"
        && !app.is_empty()
        && (desktop
            || app == home && (content.get("page").is_some() || content.get("query").is_some())))
    .then_some(content)
}

static LAUNCH_CONTENT: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();

fn home_start(content: &serde_json::Value) -> Result<lxapp::LxAppStartupOptions, String> {
    let options =
        lxapp::LxAppStartupOptions::for_page(content["page"].as_str(), content.get("query"))?;
    Ok(options.start_only())
}

#[derive(Default)]
struct FirstOpen {
    external: usize,
    requested: bool,
    opening: bool,
    opened: bool,
}

impl FirstOpen {
    fn take_home(&mut self) -> bool {
        if self.opening || self.opened || !self.requested || self.external != 0 {
            return false;
        }
        self.opening = true;
        true
    }

    #[cfg(any(target_os = "macos", test))]
    fn take_tray(&mut self) -> bool {
        self.requested = true;
        !std::mem::replace(&mut self.opening, true)
    }

    fn home_finished(&mut self, opened: bool) {
        self.opening = false;
        self.opened |= opened;
    }
}

static FIRST_OPEN: LazyLock<Mutex<FirstOpen>> = LazyLock::new(|| {
    Mutex::new(FirstOpen {
        opened: cfg!(windows),
        ..Default::default()
    })
});

static HOME_FINISHED: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// A link or tap keeps the first open through the registry check, until it needs a package.
pub(crate) struct ExternalOpen<'a> {
    first: &'a Mutex<FirstOpen>,
    pending: AtomicBool,
    start: fn(),
}

impl<'a> ExternalOpen<'a> {
    fn reserve(first: &'a Mutex<FirstOpen>, start: fn()) -> Self {
        let mut state = first.lock().unwrap_or_else(|e| e.into_inner());
        let pending = !state.opened && !state.opening;
        if pending {
            state.external += 1;
        }
        Self {
            first,
            pending: AtomicBool::new(pending),
            start,
        }
    }

    fn finish(&self, opened: bool) {
        let pending = self.pending.swap(false, Ordering::Relaxed);
        if !pending && !opened {
            return;
        }
        let mut first = self.first.lock().unwrap_or_else(|e| e.into_inner());
        if pending {
            first.external -= 1;
        }
        first.opened |= opened;
        if opened {
            HOME_FINISHED.notify_waiters();
        }
        if first.take_home() {
            drop(first);
            (self.start)();
        }
    }

    pub(crate) async fn failed(&self) {
        self.finish(false);
        let phone = cfg!(any(
            target_os = "android",
            target_os = "ios",
            target_env = "ohos"
        ));
        // An embedded host may never ask for home. Only expect that request during startup.
        let grace = if phone && lingxia_host_config::home_app_id().is_some() {
            std::time::Duration::from_secs(6).saturating_sub(lingxia_host_config::since_startup())
        } else {
            std::time::Duration::ZERO
        };
        self.wait_to_report(grace).await;
    }

    async fn wait_to_report(&self, grace: std::time::Duration) {
        let deadline = tokio::time::Instant::now() + grace;
        loop {
            let finished = HOME_FINISHED.notified();
            let requested = {
                let first = self.first.lock().unwrap_or_else(|e| e.into_inner());
                if first.opened || first.requested && first.external == 0 && !first.opening {
                    return;
                }
                first.requested
            };
            if requested {
                finished.await;
            } else if tokio::time::Instant::now() >= deadline {
                return;
            } else {
                let _ = tokio::time::timeout_at(deadline, finished).await;
            }
        }
    }

    pub(crate) fn opened(&self) {
        self.finish(true);
    }
}

impl Drop for ExternalOpen<'_> {
    fn drop(&mut self) {
        self.finish(false);
    }
}

pub(crate) fn external_open() -> Arc<ExternalOpen<'static>> {
    Arc::new(ExternalOpen::reserve(&FIRST_OPEN, start_home))
}

impl ExternalOpen<'static> {
    pub(crate) async fn prepare(
        self: &Arc<Self>,
        prepare: impl Future<Output = Result<(), lingxia_error::Error>>,
    ) -> Result<(), lingxia_error::Error> {
        if self.pending.load(Ordering::Relaxed) {
            let reservation = self.clone();
            lxapp::__private::ON_NETWORK_NEEDED
                .scope(Box::new(move || reservation.finish(false)), prepare)
                .await?;
        } else {
            prepare.await?;
        }
        // Even an installed target can arrive during home's launch decision.
        loop {
            let finished = HOME_FINISHED.notified();
            if !self.first.lock().unwrap_or_else(|e| e.into_inner()).opening {
                break;
            }
            finished.await;
        }
        Ok(())
    }
}

/// A rebuilt host resumes home itself only after the first open succeeded.
#[cfg(any(
    target_os = "android",
    target_os = "ios",
    target_os = "macos",
    target_env = "ohos",
    test
))]
fn request_home(first: &Mutex<FirstOpen>, start: fn(), wait_for_open: bool) -> bool {
    let mut first = first.lock().unwrap_or_else(|e| e.into_inner());
    let first_request = !first.requested;
    first.requested = true;
    if first.opened {
        // A guest won. The host skips home, but no controller event is coming.
        return first_request && !wait_for_open;
    }
    if first.take_home() {
        drop(first);
        start();
    }
    true
}

#[cfg(any(
    target_os = "android",
    target_os = "ios",
    target_os = "macos",
    target_env = "ohos"
))]
pub(crate) fn open_initial_home(wait_for_open: bool) -> bool {
    // A link to a guest can take the main area, but never replaces the tray.
    #[cfg(target_os = "macos")]
    if !wait_for_open
        && let Some(tray) = LAUNCH_CONTENT
            .get()
            .and_then(|content| content["appId"].as_str())
    {
        let mut first = FIRST_OPEN.lock().unwrap_or_else(|e| e.into_inner());
        if first.take_tray() {
            drop(first);
            start_initial_app(Some(tray));
        }
        return true;
    }
    request_home(&FIRST_OPEN, start_home, wait_for_open)
}

#[cfg(any(target_os = "ios", target_env = "ohos"))]
pub(crate) fn retry_initial_home() {
    let mut first = FIRST_OPEN.lock().unwrap_or_else(|e| e.into_inner());
    if first.take_home() {
        drop(first);
        start_home();
    }
}

struct HomeAttempt<'a> {
    first: &'a Mutex<FirstOpen>,
    opened: bool,
}

impl Drop for HomeAttempt<'_> {
    fn drop(&mut self) {
        self.first
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .home_finished(self.opened);
        HOME_FINISHED.notify_waiters();
        #[cfg(all(not(test), any(target_os = "ios", target_os = "macos")))]
        if !self.opened {
            crate::apple::initial_home_failed();
        }
    }
}

fn start_home() {
    start_initial_app(lingxia_host_config::home_app_id());
}

fn start_initial_app(appid: Option<&'static str>) {
    let mut attempt = HomeAttempt {
        first: &FIRST_OPEN,
        opened: false,
    };
    let Some(appid) = appid else {
        return;
    };
    drop(crate::task::spawn_blocking_handle(move || {
        let options = lxapp::LxAppStartupOptions::new("")
            .start_only()
            .set_release_type(lxapp::resolve_open_channel(appid, None));
        let result = lxapp::open_lxapp(appid, options);
        attempt.opened = result.is_ok();
        drop(attempt);
        if let Err(error) = result {
            log::error!("Failed to open initial app {appid}: {error}");
        }
    }));
}

/// The ids of the declared surfaces marked `guests: true`.
fn guest_surfaces_from_ui_config(ui: &serde_json::Value) -> Vec<String> {
    ui.get("surfaces")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter(|surface| surface.get("guests").and_then(serde_json::Value::as_bool) == Some(true))
        .filter_map(|surface| surface.get("id")?.as_str())
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn panels_from_ui_config(ui: &serde_json::Value) -> Option<lingxia_host_config::PanelsConfig> {
    use lingxia_host_config::PanelsConfig;

    let surfaces = ui.get("surfaces")?.as_array()?;
    let activators_by_surface = ui
        .get("activators")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|activator| {
            let surface = activator.get("action")?.get("surface")?.as_str()?.trim();
            (!surface.is_empty()).then_some((surface, activator))
        })
        .collect::<std::collections::HashMap<_, _>>();

    let items = surfaces
        .iter()
        .filter_map(|surface| {
            let id = surface.get("id")?.as_str()?.trim();
            panel_item_from_surface(id, surface, activators_by_surface.get(id).copied())
        })
        .collect::<Vec<_>>();

    (!items.is_empty()).then_some(PanelsConfig { items })
}

fn panel_item_from_surface(
    surface_id: &str,
    surface: &serde_json::Value,
    activator: Option<&serde_json::Value>,
) -> Option<lingxia_host_config::PanelItem> {
    use lingxia_host_config::{PanelContent, PanelContentKind, PanelEdge, PanelItem};

    if surface_id.is_empty()
        || surface.get("role").and_then(serde_json::Value::as_str) != Some("aside")
    {
        return None;
    }
    let content = surface.get("content")?;
    let content_kind = match content
        .get("kind")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
    {
        Some("native")
            if content.get("name").and_then(serde_json::Value::as_str) == Some("terminal") =>
        {
            PanelContentKind::Terminal
        }
        Some("lxapp") => PanelContentKind::LxApp,
        _ => return None,
    };
    let app_id = content
        .get("appId")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|app_id| !app_id.is_empty());
    if content_kind == PanelContentKind::LxApp && app_id.is_none() {
        return None;
    }

    let label = activator
        .and_then(|activator| activator.get("label"))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|label| !label.is_empty())
        .unwrap_or_else(|| app_id.unwrap_or(surface_id))
        .to_string();
    let icon = activator
        .and_then(|activator| activator.get("icon"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    let edge = match surface.get("edge").and_then(serde_json::Value::as_str)? {
        "start" => PanelEdge::Start,
        "end" => PanelEdge::End,
        "top" => PanelEdge::Top,
        "bottom" => PanelEdge::Bottom,
        _ => return None,
    };
    let path = content
        .get("path")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(ToOwned::to_owned);
    let page = content
        .get("page")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|page| !page.is_empty())
        .map(ToOwned::to_owned);
    let query = content.get("query").cloned();

    Some(PanelItem {
        id: surface_id.to_string(),
        label,
        icon,
        edge,
        content: PanelContent {
            kind: content_kind,
            app_id: app_id.unwrap_or_default().to_string(),
            path,
            page,
            query,
        },
    })
}

pub(crate) fn teardown_runner_display_language_session() {
    lxapp::clear_active_display_language_session_override();
}

fn seed_display_language(app_data_dir: &std::path::Path, system: &[String], languages: &[String]) {
    let saved = match lingxia_service::settings::display_language(app_data_dir) {
        Ok(saved) => saved,
        Err(error) => {
            log::warn!("Failed to load display language: {error}");
            None
        }
    };
    match lxapp::initialize_display_language(saved, system, languages, None) {
        Ok(_) => {}
        Err(error) => {
            log::warn!("Failed to initialize display language: {error}; following system language");
            if let Err(fallback_error) =
                lxapp::initialize_display_language(None, system, languages, None)
            {
                log::warn!("Failed to initialize system display language: {fallback_error}");
            }
        }
    }
}

type AppResourceGrantResolver = dyn for<'a> Fn(&std::sync::Arc<lxapp::LxApp>, &mut lxapp::host::NativeHostRuntimeAuthority<'a>)
    + Send
    + Sync
    + 'static;
type DevtoolsResourceGrantResolver = dyn for<'a> Fn(&std::sync::Arc<lxapp::LxApp>, &mut lxapp::host::NativeDevtoolsAuthority<'a>)
    + Send
    + Sync
    + 'static;
type NativeAuthorityInstaller = dyn FnOnce(
        lxapp::NativeControlPlaneAuthority,
        lxapp::NativeControlPlaneAuthority,
        lxapp::NativeControlPlaneAuthority,
        lxapp::terminal_automation::TerminalAutomationAuthority,
    ) -> Result<(), lingxia_error::Error>
    + 'static;

unsafe extern "Rust" {
    #[link_name = "lingxia_lxapp_platform_bootstrap_v1"]
    fn lxapp_platform_bootstrap(
        runtime: lingxia_platform::Platform,
        app_grant_resolver: Option<std::sync::Arc<AppResourceGrantResolver>>,
        devtools_grant_resolver: Option<std::sync::Arc<DevtoolsResourceGrantResolver>>,
        install_authorities: Box<NativeAuthorityInstaller>,
    ) -> Result<
        (
            Option<String>,
            lxapp::terminal_automation::TerminalAutomationAuthority,
            lxapp::NativeControlPlaneAuthority,
        ),
        lingxia_error::Error,
    >;
}

/// Starts the audio coordinator with the host, not with the first Logic context: a `<video>`
/// needs focus and the session in apps without Logic, and Logic reuses the same runtime.
fn start_host_audio(runtime: &std::sync::Arc<lingxia_platform::Platform>) -> bool {
    if !lingxia_media::audio::available() {
        return false;
    }
    let backend: std::sync::Arc<dyn lingxia_platform::traits::audio::AudioBackend> =
        runtime.clone();
    lingxia_media::audio::start(backend)
        .inspect_err(|error| log::warn!("host audio unavailable: {error}"))
        .is_ok()
}

/// Common initialization after Platform is created.
/// Registers built-in runtime and initializes the lxapp system.
pub(crate) fn init_with_platform(
    platform: impl Into<lingxia_platform::Platform>,
) -> crate::Result<crate::RuntimeInfo> {
    let platform: lingxia_platform::Platform = platform.into();
    use lingxia_platform::traits::prelude::*;

    // Origin for cold-start timing (the splash minimum hold measures from here).
    lingxia_host_config::mark_startup();

    crate::host_addon::run_before_init();

    let runtime = std::sync::Arc::new(platform.clone());
    // Read only where GPU pages build; host audio starts on every platform.
    #[allow(unused_variables)]
    let audio_started = start_host_audio(&runtime);
    #[cfg(any(
        target_os = "android",
        target_os = "ios",
        target_os = "macos",
        target_env = "ohos",
        target_os = "windows"
    ))]
    {
        crate::gpu_page::register_view_reader();
        crate::gpu_page::install_stream_video();
    }
    #[cfg(any(
        target_os = "android",
        target_os = "ios",
        target_os = "macos",
        target_env = "ohos",
        target_os = "windows",
        test
    ))]
    if audio_started {
        crate::gpu_page::wire_video_audio_focus();
    }
    #[cfg(any(
        target_os = "android",
        target_os = "ios",
        target_os = "macos",
        target_env = "ohos",
        target_os = "windows"
    ))]
    crate::gpu_page::set_bytecode_dir(
        runtime
            .app_cache_dir()
            .join("lingxia")
            .join("view-bytecode"),
    );
    #[cfg(any(target_os = "android", target_env = "ohos"))]
    crate::gpu_page::set_pipeline_cache_dir(
        runtime
            .app_cache_dir()
            .join("lingxia")
            .join(lxapp::VIEW_PIPELINES_DIR),
    );
    #[cfg(feature = "devtool")]
    let app_config = crate::devtool::prepare_host_app_config(&runtime, load_bundled_app_config)
        .ok_or_else(|| crate::Error::internal("failed to load host app configuration"))?;
    #[cfg(not(feature = "devtool"))]
    let app_config = load_bundled_app_config(&runtime)
        .ok_or_else(|| crate::Error::internal("failed to load host app configuration"))?;

    let mut settings_catalog = crate::StaticSettingsTargetCatalog::new();
    if let Some(destination) = app_config.settings_destination.clone() {
        settings_catalog.set_destination("app.json", destination);
    }
    crate::browser::configure_static_settings_targets(&mut settings_catalog);
    crate::host_addon::run_configure_static_settings_targets(&mut settings_catalog);
    // Policy inventory is registered before validation, but no runtime object
    // is created and no handler is invoked. Conflicting policies remain visible
    // through the read-only lookup used by validation.
    // Before the host's own code, which may put its handler in place.
    crate::navigation::install_handlers();
    crate::host_addon::run_install_host_apis();
    crate::__lingxia_install_routes();
    crate::browser::register_builtin_route_inventory();
    lxapp::host::register_builtin_routes();
    let validated_settings = crate::settings_target::validate_for_startup(
        &app_config,
        settings_catalog,
        runtime.as_ref(),
    )
    .map_err(|error| {
        crate::Error::internal(format!(
            "failed to validate static Settings target: {error}"
        ))
    })?;
    let mut native_settings_actions =
        crate::NativeSettingsActionRegistrar::new(validated_settings.native_actions().clone());
    crate::host_addon::run_install_native_settings_actions(&mut native_settings_actions).map_err(
        |error| {
            crate::Error::internal(format!(
                "failed to install native Settings actions: {error}"
            ))
        },
    )?;
    let native_settings_actions = native_settings_actions.seal();
    #[cfg(feature = "terminal-runtime")]
    {
        crate::terminal_links::install()?;
        crate::terminal_hooks::install()?;
    }

    // Global runtime state begins only after static validation succeeds.
    crate::runtime::set_platform(runtime.clone());
    crate::app::set_data_dir(runtime.app_data_dir());
    if let Err(err) =
        lingxia_host_config::service_env::install(&runtime.app_data_dir(), &app_config)
    {
        log::warn!("service env resolution failed ({err}); using build env");
    }
    seed_display_language(
        &runtime.app_data_dir(),
        &runtime.preferred_languages(),
        &app_config.product_languages(),
    );
    // Before any lxapp exists: the home app resolves `auto` once while loading
    // its config and bakes the answer into its document-start script, so a
    // pinned preference read afterwards would miss the product's first paint.
    // The global app config is not installed yet, so the product's default
    // comes from the validated one in hand.
    lxapp::host_theme::initialize(&runtime.app_data_dir(), app_config.theme.as_ref());
    lxapp::initialize_host_appearance(
        runtime.as_ref(),
        app_config
            .theme
            .as_ref()
            .and_then(|theme| theme.default_appearance)
            .unwrap_or_default(),
    );
    lxapp::initialize_host_contrast(runtime.as_ref());
    install_global_executor();
    lingxia_host_config::set_host_build(crate::capabilities::host_build());
    lingxia_host_config::set_product_name_locale(lxapp::display_language);
    if let Err(err) = lingxia_host_config::set_app_config(app_config.clone()) {
        return Err(crate::Error::internal(format!(
            "failed to initialize app configuration: {err}"
        )));
    }
    crate::settings_target::install_validated(validated_settings).map_err(|error| {
        crate::Error::internal(format!(
            "failed to install static Settings targets: {error}"
        ))
    })?;
    crate::settings_destination::install_native_actions(native_settings_actions).map_err(
        |error| {
            crate::Error::internal(format!(
                "failed to initialize native Settings actions: {error}"
            ))
        },
    )?;
    // App config (with the device dev-ws-url) is now loaded, so a dev session is
    // detectable: default logging to debug unless LINGXIA_LOG_LEVEL pinned it.
    crate::logging::apply_dev_session_level();
    #[cfg(feature = "devtool")]
    crate::devtool::prepare_bundle_sources(&runtime);
    crate::host_addon::run_install_logic_extensions();
    #[cfg(feature = "standard")]
    crate::host_addon::run_install_logic_launchers();
    crate::browser::register_bundled_app();
    crate::browser::register_builtin_runtime();
    crate::applink::install_handler();
    // Routes and the intent store first: COM starts the exe for a cold toast
    // tap and then waits for the class object, so a register-then-install
    // order loses the token against an empty store.
    crate::navigation::install(lingxia_host_config::app_state_dir(&runtime.app_data_dir()))?;
    #[cfg(target_os = "windows")]
    if lingxia_host_config::capability::notifications()
        && let Err(error) = lingxia_platform::ensure_toast_activator(runtime.as_ref())
    {
        log::warn!("notification taps will not reach this build: {error}");
    }
    #[cfg(feature = "standard")]
    lingxia_logic::register_logic_runtime();
    let app_grant_resolver: std::sync::Arc<AppResourceGrantResolver> =
        std::sync::Arc::new(crate::host_addon::resolve_app_resource_grants);
    #[cfg(feature = "devtool")]
    let devtools_grant_resolver: Option<std::sync::Arc<DevtoolsResourceGrantResolver>> = Some(
        std::sync::Arc::new(crate::host_addon::resolve_devtools_resource_grants),
    );
    #[cfg(not(feature = "devtool"))]
    let devtools_grant_resolver: Option<std::sync::Arc<DevtoolsResourceGrantResolver>> = None;
    // SAFETY: this private declaration binds the matching non-public Rust ABI
    // symbol in lingxia-lxapp. It is entered once from the platform bootstrap
    // after host configuration is sealed; no proof or resolver installer is
    // exported through either crate's safe Rust API.
    let (home_app_id, terminal_authority, browser_registration_authority) = unsafe {
        lxapp_platform_bootstrap(
            platform,
            Some(app_grant_resolver),
            devtools_grant_resolver,
            Box::new(
                |settings_authority, logic_authority, browser_authority, terminal_authority| {
                    crate::settings_destination::install_control_authority(settings_authority)
                        .map_err(lingxia_error::Error::internal)?;
                    #[cfg(feature = "standard")]
                    if !lingxia_logic::__install_native_control_authority(logic_authority) {
                        return Err(lingxia_error::Error::internal(
                            "Logic native control authority was already installed".to_string(),
                        ));
                    }
                    #[cfg(not(feature = "standard"))]
                    drop(logic_authority);
                    #[cfg(feature = "browser-runtime")]
                    if !lingxia_browser::__install_native_control_authority(browser_authority) {
                        return Err(lingxia_error::Error::internal(
                            "browser native control authority was already installed".to_string(),
                        ));
                    }
                    #[cfg(not(feature = "browser-runtime"))]
                    drop(browser_authority);
                    if !crate::terminal_automation::install(terminal_authority.clone()) {
                        return Err(lingxia_error::Error::internal(
                            "native terminal authority was already installed".to_string(),
                        ));
                    }
                    #[cfg(feature = "automation")]
                    if !lingxia_automation::__install_native_terminal_authority(terminal_authority)
                    {
                        return Err(lingxia_error::Error::internal(
                            "automation terminal authority was already installed".to_string(),
                        ));
                    }
                    Ok(())
                },
            ),
        )
    }?;
    if let Some(content) = LAUNCH_CONTENT.get()
        && let Some(appid) = content["appId"].as_str()
    {
        match home_start(content) {
            Ok(options) => lxapp::__private::declare_start(&runtime, appid, &options),
            Err(error) => log::error!("Invalid launch target: {error}"),
        }
    }
    if let Err(error) = crate::shell::initialize(runtime.clone()) {
        log::error!("Failed to initialize host shell state: {error}");
    }
    crate::update::install_auto_trigger(runtime.clone());
    crate::browser::register_builtin_assets();
    crate::browser::install_native_control_authority(browser_registration_authority)
        .map_err(crate::Error::internal)?;
    crate::host_addon::run_after_init();
    // Between the runtime being up and the home page being ready: the only
    // window where asking the host for a campaign costs the launch nothing.
    crate::splash::resolve_campaign();
    crate::task::release_deferred();
    crate::browser::warmup();
    #[cfg(any(
        target_os = "android",
        target_os = "ios",
        target_os = "macos",
        target_env = "ohos",
        target_os = "windows",
        test
    ))]
    if home_app_id
        .as_deref()
        .and_then(lxapp::try_get)
        .is_some_and(|app| app.renderer() == lxapp::PageRenderer::Gpu)
    {
        crate::gpu_page::warm();
    }
    crate::host_addon::run_start_services();
    // Last: a tap that arrived during startup is queued until here.
    crate::navigation::mark_ready();
    Ok(crate::RuntimeInfo::new(home_app_id, terminal_authority))
}

#[cfg(test)]
mod tests {
    use super::{guest_surfaces_from_ui_config, panels_from_ui_config, seed_display_language};
    use lingxia_host_config::PanelEdge;

    #[test]
    fn launch_surface_supplies_only_the_home_mains_page_and_typed_params() {
        let params = serde_json::json!({"id": "x&y", "count": 3, "active": true});
        let ui = serde_json::json!({
            "launch": { "initialSurface": "inbox" },
            "surfaces": [
                { "id": "other", "role": "main", "content": {
                    "kind": "lxapp", "appId": "guest", "page": "wrong"
                }},
                { "id": "inbox", "role": "main", "content": {
                    "kind": "lxapp", "appId": "home", "page": "list", "query": params
                }}
            ]
        });
        assert!(super::launch_content(&ui, "guest", false).is_none());
        let options =
            super::home_start(super::launch_content(&ui, "home", false).unwrap()).unwrap();
        assert_eq!(options.page.as_deref(), Some("list"));
        assert_eq!(
            lxapp::startup::parse_query_string(&options.query).unwrap(),
            params
        );
    }

    #[test]
    fn a_missing_tray_guest_leaves_the_host_running() {
        use lingxia_platform::traits::capabilities::HostCapabilities;
        // Bootstrap installs process-wide registries.
        const CHILD: &str = "LINGXIA_TEST_MISSING_TRAY";
        if std::env::var_os(CHILD).is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "bootstrap::tests::a_missing_tray_guest_leaves_the_host_running",
                ])
                .env(CHILD, "1")
                .status()
                .unwrap();
            assert!(status.success());
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let platform = lingxia_platform::Platform::new(
            root.path().join("data"),
            root.path().join("cache"),
            "en-US",
        )
        .unwrap()
        .with_capabilities(lingxia_platform::Platform::desktop().capabilities());
        platform.put_asset(
            "app.json",
            r#"{"productName":"Test","productVersion":"1.0.0"}"#,
        );
        platform.put_asset("ui.json", r#"{"launch":{"initialSurface":"tray"},"surfaces":[
            {"id":"tray","role":"float","content":{"kind":"lxapp","appId":"com.example.missing"}}]}"#);
        super::init_with_platform(platform).unwrap();
        assert_eq!(
            super::LAUNCH_CONTENT.get().unwrap()["appId"],
            "com.example.missing"
        );
        assert!(lxapp::try_get("com.example.missing").is_none());
        lingxia_shell::manager().unwrap();
    }

    #[test]
    fn a_guest_cannot_consume_the_tray_open() {
        let mut first = super::FirstOpen {
            external: 1,
            ..Default::default()
        };
        assert!(first.take_tray());
        assert!(!first.take_tray());
        first.home_finished(false);
        first.external = 0;
        first.opened = true;
        assert!(first.take_tray());
        first.home_finished(true);
        assert!(!first.take_home());
    }

    #[test]
    fn a_tray_only_launch_declares_a_start_without_opening_a_main() {
        let ui = serde_json::json!({
            "launch": {"initialSurface":"flyout", "openOnLaunch":false, "hideDockIcon":true},
            "surfaces":[{"id":"flyout","role":"float","anchor":"activator",
                "content":{"kind":"lxapp","appId":"app","page":"tray","query":{"id":42}}}]
        });
        assert!(super::launch_content(&ui, "app", false).is_none());
        assert_eq!(
            super::launch_content(&ui, "other", true).unwrap()["appId"],
            "app"
        );
        let content = super::launch_content(&ui, "app", true).unwrap();
        let options = super::home_start(content).unwrap();
        assert_eq!(options.page.as_deref(), Some("tray"));
        assert_eq!(
            lxapp::startup::parse_query_string(&options.query).unwrap()["id"],
            42
        );
    }

    #[test]
    fn a_cold_link_is_delivered_before_the_phone_always_requests_home() {
        use super::{ExternalOpen, request_home};
        use std::sync::atomic::{AtomicUsize, Ordering};
        static STARTS: AtomicUsize = AtomicUsize::new(0);
        let start = || {
            STARTS.fetch_add(1, Ordering::Relaxed);
        };

        let first = Default::default();
        let link = ExternalOpen::reserve(&first, start);
        assert!(request_home(&first, start, false));
        link.opened();
        assert!(!request_home(&first, start, false));
        assert_eq!(STARTS.load(Ordering::Relaxed), 0);

        let refused = Default::default();
        let link = ExternalOpen::reserve(&refused, start);
        assert!(request_home(&refused, start, false));
        assert_eq!(STARTS.load(Ordering::Relaxed), 0);
        link.finish(false);
        assert_eq!(STARTS.load(Ordering::Relaxed), 1);

        // The sign-in gate holds the link without ever invoking the handler.
        let held = Default::default();
        assert!(request_home(&held, start, false));
        assert_eq!(STARTS.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn a_controller_does_not_wait_for_an_open_that_already_happened() {
        for wait in [true, false] {
            let first = Default::default();
            super::ExternalOpen::reserve(&first, || {}).opened();
            let answer = super::request_home(&first, || panic!("already open"), wait);
            assert_eq!(answer, !wait);
            assert!(!super::request_home(&first, || {}, false));
        }
    }

    #[test]
    fn a_dropped_reservation_releases_home_after_the_last_tap() {
        let first = Default::default();
        let link = super::ExternalOpen::reserve(&first, || {});
        let tap = super::ExternalOpen::reserve(&first, || {});
        super::request_home(&first, || panic!("the link is still pending"), false);
        drop(link);
        assert!(!first.lock().unwrap().opening);
        drop(tap);
        assert!(first.lock().unwrap().opening);
    }

    #[tokio::test]
    async fn a_fast_failure_speaks_only_after_the_phone_has_a_host() {
        let first = Default::default();
        let tap = super::ExternalOpen::reserve(&first, || {});
        tap.finish(false);
        let report = tap.wait_to_report(std::time::Duration::from_secs(6));
        tokio::pin!(report);
        for requested in [false, true] {
            if requested {
                super::request_home(&first, || {}, false);
            }
            tokio::select! {
                biased;
                _ = &mut report => panic!("the failure notice had no host"),
                _ = std::future::ready(()) => {}
            }
        }
        first.lock().unwrap().home_finished(true);
        super::HOME_FINISHED.notify_waiters();
        report.await;
    }

    #[tokio::test]
    async fn a_host_that_never_asks_for_home_does_not_keep_a_failure_notice() {
        let first = Default::default();
        let tap = super::ExternalOpen::reserve(&first, || {});
        tap.finish(false);
        tokio::time::timeout(
            std::time::Duration::from_secs(1),
            tap.wait_to_report(std::time::Duration::from_millis(10)),
        )
        .await
        .unwrap();
        assert!(!first.lock().unwrap().requested);
    }

    #[tokio::test]
    async fn a_package_check_gives_home_the_first_open() {
        use std::sync::{Arc, LazyLock, Mutex};
        static FIRST: LazyLock<Mutex<super::FirstOpen>> = LazyLock::new(Default::default);
        let tap = Arc::new(super::ExternalOpen::reserve(&FIRST, || {}));
        super::request_home(&FIRST, || panic!("the tap is still pending"), false);
        let ready = tap.prepare(async {
            lxapp::__private::ON_NETWORK_NEEDED.with(|release| release());
            Ok(())
        });
        tokio::pin!(ready);
        tokio::select! {
            biased;
            _ = &mut ready => panic!("the target overtook home"),
            _ = std::future::ready(()) => {}
        }
        assert!(FIRST.lock().unwrap().opening);
        FIRST.lock().unwrap().home_finished(true);
        super::HOME_FINISHED.notify_waiters();
        ready.await.unwrap();
        tap.opened();
        assert!(!super::request_home(&FIRST, || {}, false));
    }

    #[tokio::test]
    async fn an_installed_tap_waits_for_home_already_opening() {
        use std::sync::{Arc, LazyLock, Mutex};
        static FIRST: LazyLock<Mutex<super::FirstOpen>> = LazyLock::new(Default::default);
        super::request_home(&FIRST, || {}, false);
        let attempt = super::HomeAttempt {
            first: &FIRST,
            opened: false,
        };
        let tap = Arc::new(super::ExternalOpen::reserve(&FIRST, || {}));
        let ready = tap.prepare(async { Ok(()) });
        tokio::pin!(ready);
        tokio::select! {
            biased;
            _ = &mut ready => panic!("the installed target overtook home"),
            _ = std::future::ready(()) => {}
        }
        drop(attempt);
        ready.await.unwrap();
        assert!(super::request_home(&FIRST, || {}, false));
        assert!(FIRST.lock().unwrap().opening);
    }

    #[test]
    fn foreground_only_retries_a_requested_failed_home() {
        let mut first = super::FirstOpen::default();
        assert!(!first.take_home());
        let first = std::sync::Mutex::new(first);
        super::request_home(&first, || {}, false);
        let mut state = first.lock().unwrap();
        assert!(!state.take_home());
        state.home_finished(false);
        assert!(state.take_home());
        state.home_finished(true);
        assert!(!state.take_home());
    }

    #[test]
    fn a_failed_home_open_can_be_requested_again() {
        let first = Default::default();
        let ask = || super::request_home(&first, || {}, false);
        assert!(ask());
        assert!(super::request_home(&first, || panic!("opening"), false));
        first.lock().unwrap().home_finished(false);
        assert!(ask());
        assert!(first.lock().unwrap().opening);
        first.lock().unwrap().home_finished(true);
        assert!(!ask());
    }

    #[test]
    fn seeds_saved_display_language_before_runtime_init() {
        let _turn = crate::app::language_turn();
        let dir = tempfile::tempdir().expect("temp app data");
        lingxia_service::settings::set_display_language(dir.path(), Some("zh-CN"))
            .expect("save display language");

        seed_display_language(dir.path(), &["en-US".to_string()], &[]);

        assert_eq!(crate::app::display_language().as_str(), "zh-CN");
        assert_eq!(
            lxapp::display_language_state().effective_source,
            lxapp::DisplayLanguageEffectiveSource::Preference
        );
    }

    #[test]
    fn runner_display_language_override_is_session_scoped() {
        let _turn = crate::app::language_turn();
        let owner = lxapp::initialize_display_language(
            Some("zh-CN".to_string()),
            &["en-US"],
            &[],
            Some("ja-jp".parse().unwrap()),
        )
        .unwrap()
        .unwrap();
        let state = lxapp::display_language_state();
        assert_eq!(state.preference.as_str(), "zh-CN");
        assert_eq!(state.effective.as_str(), "ja-JP");
        assert_eq!(
            state.effective_source,
            lxapp::DisplayLanguageEffectiveSource::SessionOverride
        );
        lxapp::clear_display_language_session_override(owner);
    }

    #[test]
    fn guest_surfaces_are_the_ones_marked_guests() {
        let ui = serde_json::json!({
            "surfaces": [
                { "id": "main", "role": "main", "content": { "kind": "lxapp", "appId": "home" } },
                { "id": "terminal", "role": "aside", "guests": true,
                  "content": { "kind": "native", "name": "terminal" } },
                { "id": "chat", "role": "aside", "guests": false,
                  "content": { "kind": "lxapp", "appId": "chat" } }
            ]
        });
        assert_eq!(
            guest_surfaces_from_ui_config(&ui),
            vec!["terminal".to_string()]
        );
        assert!(guest_surfaces_from_ui_config(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn derives_lxapp_aside_panels_from_ui_config() {
        let ui = serde_json::json!({
            "launch": { "initialSurface": "main" },
            "surfaces": [{
                "id": "main",
                "role": "main",
                "content": { "kind": "lxapp", "appId": "home" }
            }, {
                "id": "assistant",
                "role": "aside",
                "attachTo": "main",
                "edge": "end",
                "content": {
                    "kind": "lxapp",
                    "appId": "lingxia-chat",
                    "page": "chat",
                    "query": { "source": "sidebar" }
                }
            }],
            "activators": [{
                "id": "assistantSidebar",
                "kind": "sidebarItem",
                "hostSurface": "main",
                "label": "AI Chat",
                "icon": "icons/chat.pdf",
                "action": { "kind": "toggleSurface", "surface": "assistant" }
            }]
        });

        let panels = panels_from_ui_config(&ui).expect("panel config");
        assert_eq!(panels.items.len(), 1);
        assert_eq!(panels.items[0].id, "assistant");
        assert_eq!(panels.items[0].label, "AI Chat");
        assert_eq!(panels.items[0].icon, "icons/chat.pdf");
        assert_eq!(panels.items[0].edge, PanelEdge::End);
        assert_eq!(panels.items[0].content.app_id, "lingxia-chat");
        assert_eq!(panels.items[0].content.page.as_deref(), Some("chat"));
        assert_eq!(
            panels.items[0].content.query,
            Some(serde_json::json!({ "source": "sidebar" }))
        );
    }

    #[test]
    fn derives_declared_asides_without_yaml_activators() {
        let ui = serde_json::json!({
            "surfaces": [{
                "id": "assistant",
                "role": "aside",
                "edge": "end",
                "content": { "kind": "lxapp", "appId": "lingxia-chat" }
            }, {
                "id": "terminal",
                "role": "aside",
                "edge": "bottom",
                "content": { "kind": "native", "name": "terminal" }
            }],
            "activators": []
        });

        let panels = panels_from_ui_config(&ui).expect("panel config");
        assert_eq!(panels.items.len(), 2);
        assert_eq!(panels.items[0].id, "assistant");
        assert_eq!(panels.items[0].label, "lingxia-chat");
        assert_eq!(panels.items[1].id, "terminal");
        assert_eq!(panels.items[1].label, "terminal");
    }

    #[test]
    fn derives_terminal_aside_panels_from_ui_config() {
        let ui = serde_json::json!({
            "surfaces": [{
                "id": "terminal",
                "role": "aside",
                "edge": "bottom",
                "content": { "kind": "native", "name": "terminal" }
            }],
            "activators": [{
                "id": "terminalSidebar",
                "kind": "sidebarItem",
                "label": "Terminal",
                "action": { "kind": "toggleSurface", "surface": "terminal" }
            }]
        });

        let panels = panels_from_ui_config(&ui).expect("panel config");
        assert_eq!(panels.items.len(), 1);
        assert_eq!(panels.items[0].id, "terminal");
        assert_eq!(panels.items[0].label, "Terminal");
        assert_eq!(panels.items[0].edge, PanelEdge::Bottom);
        assert_eq!(
            panels.items[0].content.kind,
            lingxia_host_config::PanelContentKind::Terminal
        );
        assert!(panels.items[0].content.app_id.is_empty());
    }

    #[test]
    fn derives_adaptive_aside_panels_from_ui_config() {
        let ui = serde_json::json!({
            "surfaces": [{
                "id": "lingxia-chat",
                "role": "aside",
                "edge": "end",
                "content": { "kind": "lxapp", "appId": "lingxia-chat" }
            }, {
                "id": "terminal",
                "role": "aside",
                "edge": "bottom",
                "content": { "kind": "native", "name": "terminal" }
            }],
            "activators": [{
                "id": "lingxia-chatSidebar",
                "kind": "sidebarItem",
                "label": "AI Chat",
                "icon": "icons/chat-8f2cc4f0240a.png",
                "action": { "kind": "toggleSurface", "surface": "lingxia-chat" }
            }, {
                "id": "terminalSidebar",
                "kind": "sidebarItem",
                "label": "Terminal",
                "icon": "icons/terminal-00c8810c398d.png",
                "action": { "kind": "toggleSurface", "surface": "terminal" }
            }]
        });

        let panels = panels_from_ui_config(&ui).expect("panel config");
        assert_eq!(panels.items.len(), 2);
        assert_eq!(panels.items[0].id, "lingxia-chat");
        assert_eq!(panels.items[0].icon, "icons/chat-8f2cc4f0240a.png");
        assert_eq!(panels.items[0].edge, PanelEdge::End);
        assert_eq!(panels.items[0].content.app_id, "lingxia-chat");
        assert_eq!(panels.items[1].id, "terminal");
        assert_eq!(panels.items[1].icon, "icons/terminal-00c8810c398d.png");
        assert_eq!(panels.items[1].edge, PanelEdge::Bottom);
        assert_eq!(
            panels.items[1].content.kind,
            lingxia_host_config::PanelContentKind::Terminal
        );
    }

    #[test]
    fn derives_top_attach_panel_edge_from_ui_config() {
        let ui = serde_json::json!({
            "surfaces": [{
                "id": "logs",
                "role": "aside",
                "edge": "top",
                "content": { "kind": "lxapp", "appId": "logs" }
            }],
            "activators": [{
                "id": "logsSidebar",
                "kind": "sidebarItem",
                "label": "Logs",
                "action": { "kind": "toggleSurface", "surface": "logs" }
            }]
        });

        let panels = panels_from_ui_config(&ui).expect("panel config");
        assert_eq!(panels.items.len(), 1);
        assert_eq!(panels.items[0].id, "logs");
        assert_eq!(panels.items[0].edge, PanelEdge::Top);
    }
}
