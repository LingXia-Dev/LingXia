use crate::cargo::resolve_build_profile;
use crate::config::LingXiaConfig;
use crate::host_assets::{
    prepare_configured_host_assets_with_pairing, prepare_windows_design_icon_assets,
};
use crate::platform::detector::PlatformType;
use crate::platform::{self, BuildConfig, BuildProfile, InstallConfig, Platform, RunConfig};
use anyhow::{Context, Result, anyhow};
use colored::Colorize;
use lingxia_log::now_timestamp_ms;
use std::collections::HashSet;
use std::env;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use sysinfo::{ProcessesToUpdate, Signal, System};

mod companion;
pub(crate) mod gpu_swap;
pub(crate) mod log_store;
pub(crate) mod lxapp_manifest;
mod lxapp_watch;
mod mocks;
pub(crate) mod operator;
pub(crate) mod pairing;
pub(crate) mod playground;
mod server;
mod session_output;
mod source_stamps;
mod webview_swap;

mod android;
pub(crate) mod attach;
mod forward;
mod harmony;
mod host_theme;
mod ios;
mod macos;
mod runner;
mod windows;

pub(crate) use host_theme::HostSource;
pub(crate) use runner::runner_theme;

const RUNNER_DEV_WS_URL_ENV: &str = "LINGXIA_DEV_WS_URL";
const BACKGROUND_CHILD_ENV: &str = "LINGXIA_DEV_BACKGROUND_CHILD";
/// Set on a desktop app a `--background` session launches: it shows its window without taking focus.
const LAUNCH_INACTIVE_ENV: &str = "LINGXIA_LAUNCH_INACTIVE";

/// A `--background` session keeps the user's front app.
fn launches_inactive() -> bool {
    env::var_os(BACKGROUND_CHILD_ENV).is_some()
}
/// How long `lingxia dev --background` waits for its session to be ready. A
/// cold host build in CI takes this long; past it the session is stopped.
const BACKGROUND_START_TIMEOUT: Duration = Duration::from_secs(1800);
/// Lines of the background log shown when a background start fails.
const BACKGROUND_LOG_TAIL_LINES: usize = 30;
const SESSION_TAKEOVER_GRACE: Duration = Duration::from_secs(2);
const SESSION_TAKEOVER_FINAL_WAIT: Duration = Duration::from_secs(5);

fn dev_native_features(
    config: &LingXiaConfig,
    platform: &str,
    extra_features: &[String],
) -> Vec<String> {
    let mut features = config.native_features_for_platform_with_extra(platform, extra_features);
    if !features.iter().any(|feature| feature == "devtools") {
        features.push("devtools".to_string());
    }
    println!(
        "  {} Native features ({}): {}",
        "•".cyan(),
        platform,
        if features.is_empty() {
            "<none>".to_string()
        } else {
            features.join(",")
        }
    );
    features
}

#[derive(Default)]
pub struct DevExecuteOptions {
    pub target: Option<String>,
    pub release: bool,
    pub progress: Option<String>,
    pub device: Option<String>,
    pub platform_arg: Option<String>,
    pub reinstall: bool,
    /// `--build-only`: build the dev-bridge host artifact without a device or dev server.
    pub build_only: bool,
    /// `--installed` / `--no-launch`: run the host app already on the phone.
    pub installed: Option<InstalledHost>,
    pub env_version: Option<String>,
    pub extra_native_features: Vec<String>,
    pub with_provider: Vec<String>,
    pub provider_path: Option<String>,
    /// Keep a Windows web-target Runner window hidden while it remains automatable.
    pub headless: bool,
    pub background: bool,
    /// `--json` with `--background`: print the ready session as JSON.
    pub json: bool,
    /// `--fresh` with `--background`: start a session even when a matching one is ready.
    pub fresh: bool,
    /// `--name`: a stable alias `--session` accepts.
    pub name: Option<String>,
    /// `--mock all|none`: the session's mock baseline, over
    /// `mocks/config.json`.
    pub mock: Option<lingxia_control_protocol::mock::MockMode>,
    /// `--host-theme <file>`: the session's host theme.
    pub host_theme: Option<String>,
    /// `--session`: attach a standalone lxapp to a running host dev session.
    pub session: Option<String>,
    /// Open a standalone lxapp automatically on the device (`--no-open` clears it).
    pub open: bool,
    pub action: Option<DevSessionAction>,
}

/// Error returned when `--background` needs interactive mobile pairing first.
#[derive(Debug)]
pub struct NeedsPairingError {
    pub platform: String,
}

impl NeedsPairingError {
    pub fn new(platform: impl Into<String>) -> Self {
        Self {
            platform: platform.into(),
        }
    }
}

impl std::fmt::Display for NeedsPairingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "No paired {} device. Run `lingxia dev -p {}` in the foreground once to complete pairing.",
            self.platform, self.platform
        )
    }
}

impl std::error::Error for NeedsPairingError {}

/// A session on the host app already installed: nothing native is built or installed.
#[derive(Clone, Copy)]
pub struct InstalledHost {
    /// Launch it (`--installed`), or wait for someone to open it (`--no-launch`).
    pub launch: bool,
}

pub enum DevSessionAction {
    Stop { session: Option<String> },
    Pair { platform: Option<String> },
    Devices { unpair: Option<String> },
}

/// `-p runner`: the lxapp in the local desktop Runner — what `lingxia dev`
/// starts by itself in an lxapp directory.
const RUNNER_TARGET: &str = "runner";

fn is_runner_target(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case(RUNNER_TARGET)
}

#[derive(Clone)]
struct DevContext {
    project_root: std::path::PathBuf,
    config: LingXiaConfig,
    build_profile: BuildProfile,
    progress: Option<String>,
    device: Option<String>,
    reinstall: bool,
    installed: Option<InstalledHost>,
    resolved_env: crate::config::ResolvedEnv,
    extra_native_features: Vec<String>,
    background: bool,
    stop_requested: Arc<AtomicBool>,
}

impl DevContext {
    fn watch_embedded_lxapps(&self, server: &mut server::DevServerHandle) {
        server.watch_lxapps(matches!(self.build_profile, BuildProfile::Release));
    }
}

/// The first flag `lingxia dev listen` would otherwise ignore. Native
/// features and providers also come from the environment, so they are not
/// refused here.
fn host_only_flag(options: &DevExecuteOptions, runner_requested: bool) -> Option<&'static str> {
    [
        (options.target.is_some(), "a TARGET"),
        (runner_requested, "`-p runner`"),
        (options.headless, "`--headless`"),
        (options.reinstall, "`--reinstall`"),
        (options.build_only, "`--build-only`"),
        (options.installed.is_some(), "`--no-build` or `--no-launch`"),
        (options.env_version.is_some(), "`--env`"),
        (options.provider_path.is_some(), "`--provider-path`"),
        (options.progress.is_some(), "`--progress`"),
    ]
    .into_iter()
    .find_map(|(set, flag)| set.then_some(flag))
}

/// Mobile platforms produce a pairing-enabled dev host with no baked address,
/// usable with `lingxia dev --installed` (USB or wireless pairing).
fn refuse_build_only(platform: &PlatformType) -> Result<()> {
    if matches!(
        platform,
        PlatformType::Android | PlatformType::Harmony | PlatformType::Ios
    ) {
        return Ok(());
    }
    Err(anyhow!(
        "`--build-only` builds a mobile dev host (android, ios, harmony); on {} run `lingxia dev` itself.",
        platform.as_str()
    ))
}

/// What `--no-build` cannot honour: a desktop app has no installed copy to run, and
/// `--reinstall` has nothing to reinstall. Native features and providers also come from the
/// environment, so they are ignored rather than refused.
fn refuse_installed(platform: &PlatformType, options: &DevExecuteOptions) -> Result<()> {
    if matches!(platform, PlatformType::MacOs | PlatformType::Windows) {
        return Err(anyhow!(
            "`--no-build` runs the host app already on a phone (android, ios, harmony); \
             a desktop session builds and starts its own app."
        ));
    }
    if options.reinstall {
        return Err(anyhow!(
            "`--no-build` runs the app as it is installed; drop it to rebuild and `--reinstall`."
        ));
    }
    Ok(())
}

/// `--mock all` needs `--env dev`. Function mocks run in the local
/// companion, which stays out of any other env, so the session would mock
/// some calls and send the rest to that env's real backend. `--mock none`
/// asks for the real backend and fits every env.
fn refuse_mock_outside_dev(
    mock: Option<lingxia_control_protocol::mock::MockMode>,
    env_version: Option<&str>,
) -> Result<()> {
    let env = env_version
        .map(crate::config::AppEnv::parse_cli)
        .transpose()?
        .unwrap_or(crate::config::AppEnv::Dev);
    if mock == Some(lingxia_control_protocol::mock::MockMode::All)
        && env != crate::config::AppEnv::Dev
    {
        return Err(anyhow!(
            "`--mock all` needs `--env dev`: mocked Functions run in the local development \
             companion, which does not start for `--env {env}`. Drop `--mock` to call the \
             {env} backend, or use `--env dev` to mock."
        ));
    }
    Ok(())
}

/// A phone reached through a reverse rule AND wireless LAN/mDNS on the same port.
fn start_forwarded_server_lan(
    ctx: &DevContext,
    platform_name: &str,
) -> Result<(server::DevServerHandle, forward::Ports)> {
    let application_id = ctx
        .config
        .resolved_package_id_with_suffix(platform_name, &ctx.resolved_env)?;
    let server = server::start_server_fixed_with_stop(
        &ctx.project_root,
        "0.0.0.0",
        platform_name,
        ctx.resolved_env.version,
        ctx.stop_requested.clone(),
        None,
    )?;
    let ports = forward::Ports {
        device: server::dev_port(&application_id, platform_name),
        host: server.port(),
    };
    Ok((server, ports))
}

fn start_platform_server(
    ctx: &DevContext,
    host: &str,
    platform_name: &str,
    auth_token: Option<String>,
) -> Result<server::DevServerHandle> {
    let (root, env, stop) = (
        &ctx.project_root,
        ctx.resolved_env.version,
        ctx.stop_requested.clone(),
    );
    if ctx.installed.is_some() {
        server::start_server_installed(root, host, platform_name, env, stop, auth_token)
    } else {
        server::start_server_fixed_with_stop(root, host, platform_name, env, stop, auth_token)
    }
}

/// After an `--installed` session: why the app's hello ended it, if it did.
fn finish_installed(server: &server::DevServerHandle) -> Result<()> {
    match server.installed_refusal() {
        Some(refusal) => Err(anyhow!(refusal)),
        None => Ok(()),
    }
}

/// What `--installed` finds on the phone before it serves.
#[derive(Debug)]
enum InstalledApp {
    Missing,
    /// Installed, but the platform does not let the CLI read its `app.json`.
    Unreadable,
    /// Installed with this `app.json` dev address or pairing config; none when built without either.
    Read {
        dev_ws_url: Option<String>,
        has_dev_pairing: bool,
    },
}

impl InstalledApp {
    fn from_app_json(app_json: Option<serde_json::Value>) -> Self {
        match app_json {
            None => Self::Unreadable,
            Some(json) => Self::Read {
                dev_ws_url: json["devWsUrl"]
                    .as_str()
                    .filter(|url| !url.is_empty())
                    .map(str::to_string),
                has_dev_pairing: json.get("devPairing").is_some_and(|v| !v.is_null()),
            },
        }
    }
}

/// `--installed` refuses an app it can never reach: one that is not on the phone, or one
/// built without a dev address/pairing config (`lingxia build`), which never dials a dev server.
fn refuse_installed_app(
    app: &InstalledApp,
    app_id: &str,
    device: &str,
    platform: &PlatformType,
) -> Result<()> {
    let platform = platform.as_str();
    match app {
        InstalledApp::Missing => Err(anyhow!(
            "{app_id} is not installed on {device}. Run `lingxia dev -p {platform}` without \
             `--no-build` to build and install it."
        )),
        InstalledApp::Read {
            dev_ws_url: None,
            has_dev_pairing: false,
        } => Err(anyhow!(
            "{app_id} on {device} was built without dev-bridge support (as `lingxia build` builds), \
             so it never connects to a dev session. Run `lingxia dev -p {platform}` without \
             `--no-build` once to install a dev build."
        )),
        InstalledApp::Read {
            dev_ws_url: Some(_),
            ..
        }
        | InstalledApp::Read {
            has_dev_pairing: true,
            ..
        }
        | InstalledApp::Unreadable => Ok(()),
    }
}

/// Said where the installed app cannot be read: a build without a dev address waits in vain.
fn unread_dev_address_note(platform: &PlatformType) -> String {
    let platform = match platform {
        PlatformType::Ios => "iOS",
        PlatformType::Harmony => "HarmonyOS",
        _ => platform.as_str(),
    };
    format!(
        "{platform} does not let the CLI read an installed app, so a build without a dev \
         address (`lingxia build`) is not caught here; it never connects."
    )
}

/// The takeover of this target's running session, after `--installed` found its app: a
/// missing app leaves that session as it is.
fn take_over_after_installed_check(
    installed: Option<PlatformType>,
    app_on_device: impl FnOnce() -> Result<InstalledApp>,
    app_id: &str,
    device: &str,
    take_over: impl FnOnce() -> Result<()>,
) -> Result<()> {
    if let Some(platform) = &installed {
        let app = app_on_device()?;
        refuse_installed_app(&app, app_id, device, platform)?;
        if matches!(app, InstalledApp::Unreadable) {
            println!("  {} {}", "•".yellow(), unread_dev_address_note(platform));
        }
    }
    take_over()
}

/// What a session on an installed app tells its user once it serves.
fn print_installed_waiting(app_id: &str, port: u16) {
    println!(
        "  {} Waiting for {} to connect on port {port}: open it, or bring it to the front, on the phone.",
        "•".cyan(),
        app_id.cyan()
    );
}

fn prepare_dev_host_assets(
    ctx: &DevContext,
    server: &server::DevServerHandle,
    platforms_to_build: &[PlatformType],
    dev_ws_url: Option<&str>,
) -> Result<()> {
    prepare_dev_host_assets_with_pairing(ctx, server, platforms_to_build, dev_ws_url, None)
}

fn prepare_dev_host_assets_with_pairing(
    ctx: &DevContext,
    server: &server::DevServerHandle,
    platforms_to_build: &[PlatformType],
    dev_ws_url: Option<&str>,
    dev_pairing: Option<&lingxia_host_config::DevPairingConfig>,
) -> Result<()> {
    prepare_configured_host_assets_with_pairing(
        &ctx.project_root,
        &ctx.config,
        ctx.build_profile,
        ctx.progress.as_deref(),
        true,
        platforms_to_build,
        true,
        dev_ws_url,
        dev_pairing,
        &ctx.resolved_env,
        Some(&|app_id: &str| server.build_dir(app_id)),
    )?;
    if dev_ws_url.is_some() || dev_pairing.is_some() || ctx.installed.is_some() {
        let dev_manifests = server.publish_configured(&ctx.config)?;
        for manifest in &dev_manifests {
            println!(
                "  {} dev manifest {} ({})",
                "*".cyan(),
                manifest.app_id,
                manifest.dist_hash
            );
        }
    }
    Ok(())
}

/// Stable string used for `SessionInfo.platform`. Same set advertised by `lxdev`'s
/// `--platform` selector; keep these in sync.
fn platform_session_name(platform: PlatformType) -> &'static str {
    match platform {
        PlatformType::Android => "android",
        PlatformType::Ios => "ios",
        PlatformType::MacOs => "macos",
        PlatformType::Harmony => "harmony",
        PlatformType::Windows => "windows",
    }
}

/// Stop any live dev session for the same target in this project before a new
/// one starts. A session is bound to its target, so a second same-target
/// session is never wanted — and re-running `lingxia dev` after
/// a host-code edit is the normal inner loop, so the restart intent is
/// unambiguous: take over rather than refuse. Different platforms don't
/// conflict — `lingxia dev -p android` and `-p ios` run side by side.
///
/// A graceful request gets a short cleanup window. After that, terminate every
/// still-owning process from the original snapshot even if its broker
/// registration disappeared, so an orphaned app/Runner cannot race the new
/// launch or keep the target port alive.
fn take_over_target_session(project_root: &Path, target: &str) -> Result<()> {
    let live = log_store::find_live_for_target(project_root, target)?;
    if live.is_empty() {
        return Ok(());
    }
    for info in &live {
        println!(
            "Taking over existing {target} dev session {} (pid {})...",
            info.session_id, info.pid
        );
        if let Err(err) = log_store::request_shutdown(info, Some(&log_store::session_label())) {
            eprintln!("Graceful stop failed ({err:#}); killing pid {}.", info.pid);
            terminate_session_owner(info)?;
        }
    }
    if wait_for_target_sessions_stopped(project_root, target, &live, SESSION_TAKEOVER_GRACE)? {
        return Ok(());
    }

    for info in &live {
        if session_owner_is_running(info) {
            terminate_session_owner(info)?;
        }
    }
    if wait_for_target_sessions_stopped(project_root, target, &live, SESSION_TAKEOVER_FINAL_WAIT)? {
        return Ok(());
    }
    Err(anyhow!(
        "Existing {target} dev session did not stop after automatic termination."
    ))
}

fn wait_for_target_sessions_stopped(
    project_root: &Path,
    target: &str,
    previous: &[log_store::SessionInfo],
    timeout: Duration,
) -> Result<bool> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        let registrations_gone = log_store::find_live_for_target(project_root, target)?.is_empty();
        let owners_gone = previous.iter().all(|info| !session_owner_is_running(info));
        if registrations_gone && owners_gone {
            return Ok(true);
        }
        if std::time::Instant::now() >= deadline {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(200));
    }
}

fn session_owner_is_running(session: &log_store::SessionInfo) -> bool {
    let pid = sysinfo::Pid::from_u32(session.pid);
    let Ok(mut system) = System::new() else {
        return false;
    };
    system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
    system
        .process(pid)
        .is_some_and(|process| is_owning_dev_process(process, session))
}

pub(crate) fn preview_theme(root: PathBuf, preview: crate::theme::preview::Preview) -> Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    let requested = stop.clone();
    ctrlc::set_handler(move || requested.store(true, Ordering::Release))?;
    runner::execute_runner_dev(
        root.clone(),
        runner::RunnerDevTarget::LxApp(root),
        DevExecuteOptions::default(),
        stop,
        Some(preview),
    )
}

/// Execute the dev command.
///
/// For app projects, runs the complete development workflow:
/// 1. Build the project
/// 2. Install to device
/// 3. Launch the application
///
/// For standalone lxapp projects, builds the lxapp and launches LingXia Runner.
pub fn execute(mut options: DevExecuteOptions) -> Result<()> {
    // Detect project root (current directory)
    let project_root = env::current_dir()?;
    // `-p runner` names the Runner mode an lxapp directory gets by itself.
    let runner_requested = options
        .platform_arg
        .as_deref()
        .is_some_and(is_runner_target);
    if runner_requested {
        options.platform_arg = None;
    }

    let listen = match options.action {
        Some(DevSessionAction::Stop { session }) => {
            let ignored = options.release
                || options.platform_arg.is_some()
                || runner_requested
                || options.device.is_some()
                || options.background
                || options.name.is_some();
            if ignored {
                return Err(anyhow!(
                    "`lingxia dev stop` takes only the session to stop: a name, a target, \
                     TARGET@<dir>, or an id prefix (`lingxia dev stop ios`)."
                ));
            }
            return stop_session(&project_root, session.as_deref());
        }
        Some(DevSessionAction::Pair { platform }) => {
            return pairing::execute_pair(platform);
        }
        Some(DevSessionAction::Devices { unpair }) => {
            return pairing::execute_devices(unpair);
        }
        None => {
            // In a standalone lxapp directory (`lxapp.json`, no `lingxia.yaml`):
            // - `lingxia dev` (no `-p` / `--session`) launches the desktop Runner.
            // - `lingxia dev -p android|ios|harmony` pushes this lxapp to an
            //   already-installed mobile dev host.
            // - `lingxia dev --session <NAME>` attaches to an existing running host session.
            let mobile_target = options.platform_arg.as_deref().is_some_and(|p| {
                matches!(
                    p.to_ascii_lowercase().as_str(),
                    "android" | "ios" | "harmony"
                )
            });
            if attach::is_standalone_lxapp(&project_root)
                && options.target.is_none()
                && !runner_requested
                && (mobile_target || options.session.is_some())
            {
                // Standalone lxapp mobile/attach mode does not use host `--installed`.
                options.installed = None;
                Some((options.session.clone(), options.open))
            } else {
                None
            }
        }
    };
    refuse_mock_outside_dev(options.mock, options.env_version.as_deref())?;
    mocks::set_baseline(options.mock);
    crate::pin::ensure_js_matches_cli(&project_root)?;

    if let Some(name) = &options.name {
        lingxia_control_protocol::dev_session::select::validate_name(name)
            .map_err(|err| anyhow!(err))?;
    }
    let runner_target = if listen.is_some() {
        None
    } else {
        runner::resolve_dev_target(&project_root, options.target.as_deref())?
    };
    refuse_invalid_command(
        &project_root,
        &options,
        listen.is_some(),
        runner_requested,
        runner_target.as_ref(),
    )?;
    let runs_runner = runner_requested || runner_target.is_some();
    let mut launch_key = launch_key(&options, listen.as_ref())?;
    if runs_runner {
        launch_key.runner = crate::runner_cache::installed_identity();
    }
    if let Some(file) = &launch_key.host_theme {
        host_theme::set(file.into());
    }
    log_store::set_launch_key(launch_key.clone());

    let background_start = options.background && env::var_os(BACKGROUND_CHILD_ENV).is_none();
    let background_target = if background_start {
        background_session_target(runs_runner, options.platform_arg.as_deref())?
    } else {
        None
    };
    // Fail before minutes of build when the project is outside this CLI's
    // window, or its SDK pins and lxapps disagree. Packages are checked once installed.
    crate::compat::ensure_target(&project_root)?;

    // After every check, so a command line that would fail never hands back a session; before
    // the name check, as the session to reuse may hold that name.
    if background_start
        && !options.fresh
        && let Some(target) = &background_target
    {
        let wanted = Reusable {
            target,
            name: options.name.as_deref(),
            key: &launch_key,
            content: session_content(&project_root, listen.is_some(), runner_target.as_ref())?,
            build: env!("LINGXIA_BUILD_VERSION"),
        };
        if let Some(session) = reusable_session(&project_root, &wanted)? {
            return report_background_session(&project_root, &session, options.json, true);
        }
    }

    if let Some(name) = &options.name {
        refuse_taken_name(name, &project_root)?;
    }
    log_store::set_session_name(options.name.clone());

    if background_start {
        return spawn_background_dev(&project_root, background_target, options.json);
    }

    let stop_requested = Arc::new(AtomicBool::new(false));
    install_ctrlc_handler(stop_requested.clone())?;

    if let Some((session, open)) = listen {
        return attach::execute(attach::AttachRequest {
            project_root,
            session,
            release: options.release,
            stop_requested,
            platform_arg: options.platform_arg,
            device: options.device,
            name: options.name,
            open,
        });
    }

    if let Some(target) = runner_target {
        return runner::execute_runner_dev(project_root, target, options, stop_requested, None);
    }

    println!();
    let mode = match options.installed {
        None => "Development Mode: Build -> Install -> Launch",
        Some(InstalledHost { launch: true }) => "Development Mode: Installed app -> Launch",
        Some(InstalledHost { launch: false }) => "Development Mode: Installed app",
    };
    println!("{}", mode.bold().cyan());
    println!();

    // Config is required for all project commands.
    let config = LingXiaConfig::load(&project_root)?;
    if let Err(err) = crate::config::write_editor_schema(&project_root) {
        eprintln!("Warning: {err:#}");
    }
    crate::native_features::sync_manifest(&project_root, &config)?;

    // Parse build profile (cargo-like): debug unless explicitly set to release.
    let build_profile = resolve_build_profile(options.release);

    // Determine platform from argument or config
    let app = config.app.as_ref().ok_or_else(|| {
        anyhow!(
            "Missing app section in lingxia.yaml.\n\
             Please configure app.platforms."
        )
    })?;

    let platform_type = if let Some(ref p) = options.platform_arg {
        p.parse::<PlatformType>()?
    } else {
        let has_windows = app
            .platforms
            .iter()
            .any(|p| p.eq_ignore_ascii_case("windows"));
        // Auto-detect: prefer the local desktop platform when available.
        if cfg!(target_os = "windows") && has_windows {
            PlatformType::Windows
        } else if app.platforms.iter().any(|p| p.eq_ignore_ascii_case("ios")) {
            PlatformType::Ios
        } else if app
            .platforms
            .iter()
            .any(|p| p.eq_ignore_ascii_case("macos"))
        {
            PlatformType::MacOs
        } else if app
            .platforms
            .iter()
            .any(|p| p.eq_ignore_ascii_case("android"))
        {
            PlatformType::Android
        } else if app
            .platforms
            .iter()
            .any(|p| p.eq_ignore_ascii_case("harmony"))
        {
            PlatformType::Harmony
        } else if has_windows {
            PlatformType::Windows
        } else {
            return Err(anyhow!(
                "No supported platform found in config. Add 'ios', 'macos', 'android', 'harmony', or 'windows' to app.platforms."
            ));
        }
    };

    // iOS/macOS run workflow requires macOS host (uses Xcode tooling).
    if matches!(platform_type, PlatformType::Ios | PlatformType::MacOs) {
        crate::platform::apple::ensure_macos().map_err(|e| {
            anyhow!(
                "{}\nTip: on non-macOS hosts, pass `--platform android` to use Android run.",
                e
            )
        })?;
    }

    if options.installed.is_some() {
        refuse_installed(&platform_type, &options)?;
    }
    if options.build_only {
        refuse_build_only(&platform_type)?;
    }

    let resolved_env =
        crate::commands::build::resolve_build_env(&config, options.env_version.as_deref())?;
    crate::commands::build::validate_extra_native_features(
        &project_root,
        &config,
        std::slice::from_ref(&platform_type),
        &options.extra_native_features,
    )?;
    // Held for the session, so the server's own `lingxia:prepare` pass finds each root done.
    let _preparation = crate::build_prepare::Scope::enter();
    // An installed app is not rebuilt, so its SDK resources are not needed.
    crate::preflight::host(
        &project_root,
        &config,
        std::slice::from_ref(&platform_type),
        false,
        options.installed.is_none(),
    )?;
    for line in crate::theme::replacement_notes(&project_root, &config, host_theme::file()) {
        eprintln!("{line}");
    }

    // Inject requested provider crate(s); guard restores on drop after serving
    // stops (ctrlc-driven graceful return).
    // An installed app is not rebuilt, so nothing is injected.
    let provider_guard = if options.with_provider.is_empty() || options.installed.is_some() {
        None
    } else {
        let rust_lib_name = config.get_rust_lib_name().ok_or_else(|| {
            anyhow!("app.projectName or app.rustLibDir is required to inject a provider")
        })?;
        let native_crate_dir = project_root.join(&rust_lib_name);
        crate::commands::provider::inject(
            &native_crate_dir,
            &options.with_provider,
            options.provider_path.as_deref(),
        )?
    };
    let mut extra_native_features = options.extra_native_features;
    if let Some(guard) = &provider_guard {
        for feature in guard.features() {
            if !extra_native_features.contains(feature) {
                extra_native_features.push(feature.clone());
            }
        }
    }

    let ctx = DevContext {
        project_root,
        config,
        build_profile,
        progress: options.progress,
        device: options.device,
        reinstall: options.reinstall,
        installed: options.installed,
        resolved_env,
        extra_native_features,
        background: options.background,
        stop_requested,
    };

    let result = if options.build_only {
        execute_build_only(ctx, platform_type)
    } else {
        match platform_type {
            PlatformType::Android => android::execute_android(ctx),
            PlatformType::Ios => ios::execute_ios(ctx),
            PlatformType::MacOs => macos::execute_macos(ctx),
            PlatformType::Harmony => harmony::execute_harmony(ctx),
            PlatformType::Windows => windows::execute_windows(ctx),
        }
    };
    drop(provider_guard);
    result
}

fn execute_build_only(ctx: DevContext, platform_type: PlatformType) -> Result<()> {
    let platform = platform::detector::create_platform(&platform_type)?;
    let application_id = ctx
        .config
        .resolved_package_id_with_suffix(platform_type.as_str(), &ctx.resolved_env)?;
    let dev_pairing = lingxia_host_config::DevPairingConfig {
        host_id: Some(application_id.clone()),
        cli_id: None,
        cli_key: None,
        bootstrap: None,
    };
    println!(
        "  {} Dev host ({}): pairing-enabled, no baked address (devtools + dev-bridge)",
        "•".cyan(),
        platform_type.as_str(),
    );
    let build_targets = if matches!(platform_type, PlatformType::Android) {
        crate::platform::android_abis::resolve_android_targets_from_abis(&[])?
    } else {
        Vec::new()
    };
    let build_config = BuildConfig {
        project_root: ctx.project_root.clone(),
        profile: ctx.build_profile,
        targets: build_targets,
        lingxia_config: Some(ctx.config.clone()),
        ipa: false,
        package: false,
        dmg: false,
        android_aab: false,
        macos_arch: None,
        native_features: dev_native_features(
            &ctx.config,
            platform_type.as_str(),
            &ctx.extra_native_features,
        ),
        resolved_env: ctx.resolved_env.clone(),
        skip_native_build: false,
        native_only: false,
    };
    prepare_configured_host_assets_with_pairing(
        &ctx.project_root,
        &ctx.config,
        ctx.build_profile,
        ctx.progress.as_deref(),
        false,
        std::slice::from_ref(&platform_type),
        true,
        None,
        Some(&dev_pairing),
        &ctx.resolved_env,
        None,
    )?;
    let artifacts = platform.build(&build_config)?;
    println!(
        "\n{} {} → {}",
        "✓".green(),
        platform_type.as_str(),
        artifacts.path().display()
    );
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn focus_windows_launch(executable: &Path, excluded_pids: &str, state: &Path) -> Result<()> {
    runner::focus_windows_launch(executable, excluded_pids, state)
}

/// Every refusal the command line alone decides, before `--background` may hand back a
/// session or a build starts.
fn refuse_invalid_command(
    project_root: &Path,
    options: &DevExecuteOptions,
    listen: bool,
    runner_requested: bool,
    runner_target: Option<&runner::RunnerDevTarget>,
) -> Result<()> {
    if listen {
        if !attach::is_standalone_lxapp(project_root) {
            return Err(anyhow!(
                "`--session` attaches a standalone lxapp (`lxapp.json`) to a running host session. \
                 Run it in that lxapp's directory, or run `lingxia dev -p <platform> --no-build` \
                 in a host project."
            ));
        }
        let hosts_own_session = options.platform_arg.is_some();
        if options.mock.is_some() && !hosts_own_session {
            return Err(anyhow!(
                "`--mock` sets the baseline of a session this command starts, which needs \
                 `-p <platform>`. A running host session keeps its own."
            ));
        }
        if options.host_theme.is_some() && !hosts_own_session {
            return Err(anyhow!(
                "`--host-theme` sets the theme of a session this command starts, which needs \
                 `-p <platform>`. A running host session keeps its own."
            ));
        }
        if let Some(flag) = host_only_flag(options, runner_requested) {
            return Err(anyhow!(
                "Standalone lxapp mobile/attach mode does not take {flag}. It builds only this \
                 lxapp; the host app is already installed."
            ));
        }
        return Ok(());
    }
    if let Some(target) = runner_target {
        if options.build_only {
            return Err(anyhow!(
                "`--build-only` builds a dev-session-capable host app; run it in a host project \
                 (with `lingxia.yaml`)."
            ));
        }
        if options.installed.is_some() {
            return Err(anyhow!(
                "`--no-build` runs a host app already on a phone; the desktop Runner is not \
                 installed. Run `lingxia dev` in the host project with `-p android|ios|harmony`."
            ));
        }
        if options.headless && !matches!(target, runner::RunnerDevTarget::Web(_)) {
            return Err(anyhow!(
                "`--headless` is only supported with an explicit http:// or https:// Runner target."
            ));
        }
        if options.host_theme.is_some() && matches!(target, runner::RunnerDevTarget::Web(_)) {
            return Err(anyhow!(
                "`--host-theme` themes lxapps and the host around them; a web page has no use for it."
            ));
        }
        return Ok(());
    }
    if runner_requested {
        return Err(anyhow!(
            "`-p runner` starts an lxapp in the desktop Runner: run it in an lxapp directory \
             (lxapp.json, no lingxia.yaml beside it), or pass one as TARGET."
        ));
    }
    if options.headless {
        return Err(anyhow!(
            "`--headless` is only supported with an explicit http:// or https:// Runner target."
        ));
    }
    if options.installed.is_some()
        && let Some(platform) = options.platform_arg.as_deref()
    {
        refuse_installed(&platform.parse::<PlatformType>()?, options)?;
    }
    Ok(())
}

/// The [`log_store::LaunchKey`] this command line starts a session with.
fn launch_key(
    options: &DevExecuteOptions,
    listen: Option<&(Option<String>, bool)>,
) -> Result<log_store::LaunchKey> {
    let env = options
        .env_version
        .as_deref()
        .map(crate::config::AppEnv::parse_cli)
        .transpose()?
        .unwrap_or(crate::config::AppEnv::Dev);
    let mut native_features: Vec<String> = options
        .extra_native_features
        .iter()
        .map(|feature| feature.trim().to_string())
        .filter(|feature| !feature.is_empty())
        .collect();
    native_features.sort();
    native_features.dedup();
    let mut providers: Vec<String> = options
        .with_provider
        .iter()
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
        .map(|name| {
            let source =
                crate::commands::provider::source_identity(name, options.provider_path.as_deref());
            format!("{name}={source}")
        })
        .collect();
    providers.sort();
    providers.dedup();
    Ok(log_store::LaunchKey {
        release: options.release,
        env: Some(env.as_str().to_string()),
        device: options.device.clone(),
        mock: options.mock.map(|mode| mode.as_str().to_string()),
        host_theme: options
            .host_theme
            .as_deref()
            .map(host_theme::checked)
            .transpose()?
            .map(|path| path.display().to_string()),
        headless: options.headless,
        installed: options
            .installed
            .map(|host| if host.launch { "launch" } else { "no-launch" }.to_string()),
        reinstall: options.reinstall,
        native_features,
        providers,
        listen: listen.map(|(session, open)| {
            format!("session={} open={open}", session.as_deref().unwrap_or(""))
        }),
        runner: None,
    })
}

/// What the session this command starts registers as its content.
fn session_content(
    project_root: &Path,
    listen: bool,
    runner_target: Option<&runner::RunnerDevTarget>,
) -> Result<lingxia_control_protocol::dev_session::broker::SessionContent> {
    use lingxia_control_protocol::dev_session::broker::SessionContent;
    Ok(match runner_target {
        Some(runner::RunnerDevTarget::LxApp(path)) => SessionContent::LxApp {
            path: log_store::canonical_project_root(path),
        },
        Some(runner::RunnerDevTarget::Web(url)) => SessionContent::Browser { url: url.clone() },
        None if listen => SessionContent::LxApp {
            path: log_store::canonical_project_root(project_root),
        },
        None => SessionContent::Host {
            path: log_store::canonical_project_root(project_root),
        },
    })
}

/// The same content, its paths compared as the filesystem resolves them.
fn same_content(
    a: &lingxia_control_protocol::dev_session::broker::SessionContent,
    b: &lingxia_control_protocol::dev_session::broker::SessionContent,
) -> bool {
    use lingxia_control_protocol::dev_session::broker::SessionContent;
    let path = |path: &str| log_store::canonical_project_root(Path::new(path));
    match (a, b) {
        (SessionContent::Host { path: a }, SessionContent::Host { path: b })
        | (SessionContent::LxApp { path: a }, SessionContent::LxApp { path: b }) => {
            path(a) == path(b)
        }
        (SessionContent::Browser { url: a }, SessionContent::Browser { url: b }) => a == b,
        _ => false,
    }
}

/// The target the background child registers, when this command names it; an
/// auto-detected platform is left to the child. An lxapp runs in the Runner,
/// which registers as `runner` even when `-p` names the desktop it runs on.
fn background_session_target(
    runs_runner: bool,
    platform_arg: Option<&str>,
) -> Result<Option<String>> {
    if runs_runner {
        return Ok(Some(RUNNER_TARGET.to_string()));
    }
    platform_arg
        .map(|platform| Ok(platform_session_name(platform.parse::<PlatformType>()?).to_string()))
        .transpose()
}

/// `lingxia dev --background`: start the session owner detached, return once
/// its session is ready. Anything else — the build fails, the owner exits,
/// it is not ready in time, Ctrl-C — stops what was started and fails with
/// the background log's tail, so a script never continues without a session
/// or leaves one starting behind it.
fn spawn_background_dev(
    project_root: &Path,
    expected_target: Option<String>,
    json: bool,
) -> Result<()> {
    let session = start_background_session(
        project_root,
        background_child_args(),
        expected_target,
        BACKGROUND_START_TIMEOUT,
    )?;
    report_background_session(project_root, &session, json, false)
}

/// What a session `--background` hands back must match.
struct Reusable<'a> {
    target: &'a str,
    name: Option<&'a str>,
    key: &'a log_store::LaunchKey,
    content: lingxia_control_protocol::dev_session::broker::SessionContent,
    /// The `lingxia` build that owns it: another one may build differently.
    build: &'a str,
}

/// A live session `--background` hands back instead of starting another: the same project,
/// content, target, `--name`, [`log_store::LaunchKey`] and `lingxia` build, its owner running
/// and its dev websocket answering ready. The session file alone is not proof: its owner may
/// be gone.
fn reusable_session(
    project_root: &Path,
    wanted: &Reusable<'_>,
) -> Result<Option<log_store::SessionInfo>> {
    let sessions = log_store::list_sessions(project_root)?;
    Ok(pick_reusable(sessions, wanted, |session| {
        session_owner_is_running(session)
            && log_store::session_state(session) == log_store::DevSessionState::Ready
    }))
}

fn pick_reusable(
    sessions: Vec<log_store::SessionInfo>,
    wanted: &Reusable<'_>,
    live: impl Fn(&log_store::SessionInfo) -> bool,
) -> Option<log_store::SessionInfo> {
    let same_name = |other: Option<&str>| match (wanted.name, other) {
        (None, None) => true,
        (Some(name), Some(other)) => name.eq_ignore_ascii_case(other),
        _ => false,
    };
    sessions
        .into_iter()
        .filter(|session| {
            session.target.eq_ignore_ascii_case(wanted.target)
                && same_name(session.name.as_deref())
                && session
                    .content
                    .as_ref()
                    .is_some_and(|content| same_content(content, &wanted.content))
                && session.build.as_deref() == Some(wanted.build)
                && log_store::launch_key_of(session).as_ref() == Some(wanted.key)
        })
        .find(|session| live(session))
}

/// What `--background` prints for the session it started or reused.
fn report_background_session(
    project_root: &Path,
    session: &log_store::SessionInfo,
    json: bool,
    reused: bool,
) -> Result<()> {
    let stop = stop_hint(project_root, session);
    let presented = log_store::session_presented(session);
    if json {
        let value = serde_json::json!({
            "presented": presented,
            "session_id": session.session_id,
            "name": session.name,
            "target": session.target,
            "pid": session.pid,
            "context_root": session.project_root,
            "content": session.content,
            "started_at": session.started_at,
            "ws_url": session.ws_url,
            "log_file": session.log_file,
            "state": log_store::DevSessionState::Ready.as_str(),
            "reused": reused,
            "stop": stop,
        });
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    println!(
        "{}",
        if reused {
            "Dev session already running and ready; reusing it (`--fresh` starts another)."
        } else {
            "Dev session ready."
        }
    );
    println!("  id:     {}", session.session_id);
    if let Some(name) = &session.name {
        println!("  name:   {name}");
    }
    println!("  target: {}", session.target);
    if presented == Some(false) {
        println!(
            "  {} {}",
            "warning:".yellow().bold(),
            lingxia_control_protocol::dev_session::UNPRESENTED_NOTE
        );
    }
    println!("{LXDEV_HINT}");
    println!("Stop it with `{stop}`.");
    Ok(())
}

/// What to run once a session is ready: the `lxdev` commands a developer reaches for first.
const LXDEV_HINT: &str = "logs: lxdev logs · test: lxdev test · drive: lxdev page snapshot";

/// `lingxia dev stop [SELECTOR]` for `session`, with a selector only when
/// this project has several sessions — and never an id.
fn stop_hint(project_root: &Path, session: &log_store::SessionInfo) -> String {
    let live = log_store::list_sessions(project_root).unwrap_or_default();
    match lingxia_control_protocol::dev_session::select::hint_selector(&live, session, project_root)
    {
        Some(selector) => format!("lingxia dev stop {selector}"),
        None => "lingxia dev stop".to_string(),
    }
}

/// A name must pick out one session.
fn refuse_taken_name(name: &str, project_root: &Path) -> Result<()> {
    let root = log_store::canonical_project_root(project_root);
    let all = lingxia_control_protocol::dev_session::broker::list_sessions_spawning(
        &log_store::spawn_broker,
    )?;
    if let Some(taken) = all.iter().find(|session| {
        session
            .name
            .as_deref()
            .is_some_and(|other| other.eq_ignore_ascii_case(name))
            && session.project_root != root
    }) {
        return Err(anyhow!(
            "session name {name:?} is taken by the {} session of {}; pick another --name",
            taken.target,
            taken.project_root
        ));
    }
    Ok(())
}

/// Start `lingxia <child_args>` as a detached background session owner in
/// `project_root` and wait until the session that child registers is ready.
fn start_background_session(
    project_root: &Path,
    child_args: Vec<OsString>,
    expected_target: Option<String>,
    ready_within: Duration,
) -> Result<log_store::SessionInfo> {
    let log_dir = log_store::dev_dir(project_root).join("background");
    fs::create_dir_all(&log_dir)
        .with_context(|| format!("Failed to create {}", log_dir.display()))?;
    // Prune old background launch logs under the same retention as session logs
    // so repeated `--background` starts don't grow `.lingxia/background/`
    // without bound.
    let _ = log_store::cleanup_old_logs(
        &log_dir,
        log_store::DEFAULT_LOG_RETENTION_DAYS,
        &Default::default(),
    );
    let started_at = now_timestamp_ms();
    let log_path = log_dir.join(format!("dev-{started_at}.log"));

    let mut command = Command::new(env::current_exe().context("Failed to resolve current exe")?);
    command
        .args(child_args)
        .current_dir(project_root)
        .env(BACKGROUND_CHILD_ENV, "1");

    let interrupted = Arc::new(AtomicBool::new(false));
    {
        let interrupted = interrupted.clone();
        // Best effort: without it, Ctrl-C still ends this process, and the
        // session goes on starting as if the start had succeeded.
        let _ = ctrlc::set_handler(move || interrupted.store(true, Ordering::Release));
    }
    run_background_owner(
        command,
        &log_path,
        ready_within,
        &interrupted,
        |child_pid| {
            let sessions = lingxia_control_protocol::dev_session::broker::list_sessions_spawning(
                &log_store::spawn_broker,
            )?;
            let owner = BackgroundChild {
                pid: child_pid,
                target: expected_target.as_deref(),
            };
            Ok(owner.ready_session(sessions, log_store::session_state))
        },
    )
}

/// The background owner this start spawned. Readiness counts only a session
/// it registered: another start of the same project (another platform, a
/// foreground `lingxia dev`) being ready says nothing about this one.
struct BackgroundChild<'a> {
    /// The owner registers its own process id; while this start holds the
    /// unreaped child, no other process can have it.
    pid: u32,
    /// The target the start named, when it named one.
    target: Option<&'a str>,
}

impl BackgroundChild<'_> {
    fn owns(&self, session: &log_store::SessionInfo) -> bool {
        session.pid == self.pid && self.target.is_none_or(|target| session.target == target)
    }

    fn ready_session(
        &self,
        sessions: Vec<log_store::SessionInfo>,
        state: impl Fn(&log_store::SessionInfo) -> log_store::DevSessionState,
    ) -> Option<log_store::SessionInfo> {
        sessions
            .into_iter()
            .filter(|session| self.owns(session))
            .find(|session| state(session) == log_store::DevSessionState::Ready)
    }
}

/// Why a background session owner did not produce a ready session.
#[derive(Debug, PartialEq, Eq)]
enum BackgroundFailure {
    /// It exited on its own (a build or launch error, a bad option).
    Exited(String),
    /// It was not ready within the timeout; it was stopped.
    NotReady(Duration),
    /// Ctrl-C while waiting; it was stopped.
    Interrupted,
}

/// Spawn `command` detached, with its output appended to `log_path`, and poll
/// `ready` with the child's pid until it yields that child's session. On any failure the owner and every
/// process it started are gone before this returns the error, which names
/// the log and shows its last lines.
fn run_background_owner<T>(
    mut command: Command,
    log_path: &Path,
    ready_within: Duration,
    interrupted: &AtomicBool,
    mut ready: impl FnMut(u32) -> Result<Option<T>>,
) -> Result<T> {
    let stdout = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
        .with_context(|| format!("Failed to open {}", log_path.display()))?;
    let stderr = stdout
        .try_clone()
        .with_context(|| format!("Failed to clone {}", log_path.display()))?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr));
    let spawned = lingxia_control_protocol::dev_session::broker::spawn_detached(&mut command);
    let mut child = spawned.with_context(|| {
        format!(
            "Failed to start the background dev process (log: {})",
            log_path.display()
        )
    })?;
    eprintln!(
        "Starting the dev session in the background (pid {}, log: {})...",
        child.id(),
        log_path.display()
    );

    let started = std::time::Instant::now();
    let deadline = started + ready_within;
    let mut next_status = started + Duration::from_secs(30);
    let ci = std::env::var("CI").as_deref() == Ok("true");
    let failure = loop {
        if let Some(status) = child
            .try_wait()
            .context("Failed to poll the background dev process")?
        {
            break BackgroundFailure::Exited(status.to_string());
        }
        match ready(child.id()) {
            Ok(Some(session)) => {
                if ci {
                    eprintln!(
                        "Dev session startup took {:.1}s",
                        started.elapsed().as_secs_f64()
                    );
                }
                return Ok(session);
            }
            Ok(None) => {}
            Err(err) => {
                stop_background_owner(&mut child);
                return Err(err);
            }
        }
        if interrupted.load(Ordering::Acquire) {
            break BackgroundFailure::Interrupted;
        }
        if ci && std::time::Instant::now() >= next_status {
            eprintln!(
                "Waiting for dev session ({}s elapsed)",
                started.elapsed().as_secs()
            );
            next_status = std::time::Instant::now() + Duration::from_secs(30);
        }
        if std::time::Instant::now() >= deadline {
            break BackgroundFailure::NotReady(ready_within);
        }
        thread::sleep(Duration::from_millis(250));
    };
    if !matches!(failure, BackgroundFailure::Exited(_)) {
        stop_background_owner(&mut child);
    }
    Err(anyhow!(background_failure_message(&failure, log_path)))
}

/// Terminate a background owner that is not ready, with everything it
/// started (build tools, the app, the Runner), and reap it.
fn stop_background_owner(child: &mut Child) {
    if let Ok(mut system) = System::new() {
        terminate_process_tree(&mut system, sysinfo::Pid::from_u32(child.id()));
    }
    let _ = child.wait();
}

fn background_failure_message(failure: &BackgroundFailure, log_path: &Path) -> String {
    let headline = match failure {
        BackgroundFailure::Exited(status) => {
            format!("The dev session failed to start: the background process exited ({status}).")
        }
        BackgroundFailure::NotReady(timeout) => format!(
            "The dev session was not ready within {}; stopped it.",
            describe_duration(*timeout)
        ),
        BackgroundFailure::Interrupted => "Interrupted; stopped the starting dev session.".into(),
    };
    let tail = log_tail(log_path, BACKGROUND_LOG_TAIL_LINES);
    let mut message = format!("{headline}\nLog: {}", log_path.display());
    if !tail.is_empty() {
        message.push_str("\nLast lines of the log:");
        for line in &tail {
            message.push_str(&format!("\n  {line}"));
        }
    }
    message
}

fn describe_duration(duration: Duration) -> String {
    let secs = duration.as_secs();
    if secs >= 60 && secs.is_multiple_of(60) {
        let minutes = secs / 60;
        format!("{minutes} minute{}", if minutes == 1 { "" } else { "s" })
    } else {
        format!("{secs} second{}", if secs == 1 { "" } else { "s" })
    }
}

/// The last `max` non-empty lines of `path`. A progress line redrawn with
/// `\r` counts as what it last showed.
fn log_tail(path: &Path, max: usize) -> Vec<String> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<String> = text
        .lines()
        .map(|line| {
            line.rsplit('\r')
                .next()
                .unwrap_or(line)
                .trim_end()
                .to_string()
        })
        .filter(|line| !line.trim().is_empty())
        .collect();
    lines[lines.len().saturating_sub(max)..].to_vec()
}

fn background_child_args() -> Vec<OsString> {
    crate::cli::args_os()
        .into_iter()
        .filter(|arg| {
            let value = arg.to_string_lossy();
            // The owner runs in the foreground; readiness is reported here.
            !matches!(value.as_ref(), "--background" | "--json" | "--fresh")
                && !value.starts_with("--background=")
        })
        .collect()
}

/// `lingxia dev stop [SESSION]`. Idempotent: when nothing it could mean is
/// running, there is nothing to do, and that is success. It fails only when
/// it cannot tell what is running (the broker is unreachable), when the
/// selector could mean several sessions, or when a session would not stop.
fn stop_session(project_root: &Path, selector: Option<&str>) -> Result<()> {
    let sessions = log_store::list_sessions(project_root)?;
    match plan_stop(&sessions, selector, project_root)? {
        StopPlan::Stop(session) => stop_session_info(session),
        StopPlan::NothingRunning(message) => {
            // A name, or TARGET@<dir>, names one session on this machine, so
            // it reaches another project's session too.
            if let Some(query) = selector.map(str::trim).filter(|value| !value.is_empty()) {
                let all = lingxia_control_protocol::dev_session::broker::list_sessions()?;
                let named = all.iter().find(|s| s.name.as_deref() == Some(query));
                let located = || {
                    query.contains('@').then(|| {
                        lingxia_control_protocol::dev_session::select::select(
                            &all,
                            Some(query),
                            project_root,
                        )
                        .ok()
                    })?
                };
                if let Some(session) = named.or_else(located) {
                    return stop_session_info(session);
                }
            }
            println!("{message}");
            // Each instance has its own broker, so its sessions are not listed above.
            if selector.is_none() {
                for instance in runner::other_live_instances(project_root) {
                    println!(
                        "A Runner session of this project runs under instance {instance:?}: \
                         `LINGXIA_RUNNER_INSTANCE={instance} lingxia dev stop`"
                    );
                }
            }
            Ok(())
        }
    }
}

#[derive(Debug)]
enum StopPlan<'a> {
    Stop(&'a log_store::SessionInfo),
    /// Nothing to stop; the message says so.
    NothingRunning(String),
}

/// Which of this project's live `sessions` `lingxia dev stop [selector]`
/// stops — the rules `lxdev --session` follows.
fn plan_stop<'a>(
    sessions: &'a [log_store::SessionInfo],
    selector: Option<&str>,
    project_root: &Path,
) -> Result<StopPlan<'a>> {
    use lingxia_control_protocol::dev_session::select::{SelectError, select};
    let selector = selector.map(str::trim).filter(|value| !value.is_empty());
    match select(sessions, selector, project_root) {
        Ok(session) => Ok(StopPlan::Stop(session)),
        Err(SelectError::NoSessions | SelectError::NoProjectSession { .. }) => {
            Ok(StopPlan::NothingRunning(match selector {
                Some(query) => format!("No dev session {query:?} is running for this project."),
                None => "No dev session running for this project.".to_string(),
            }))
        }
        Err(SelectError::NoMatch { query, table }) => Ok(StopPlan::NothingRunning(format!(
            "No dev session {query:?} is running for this project. Running:\n\n{table}"
        ))),
        Err(SelectError::Ambiguous { query, table }) => Err(anyhow!(
            "{}\n\n{table}\n\n{STOP_PICK_HINT}",
            match query {
                Some(query) => format!("{query:?} matches several dev sessions of this project:"),
                None => "Several dev sessions are running for this project; name the one to stop:"
                    .to_string(),
            }
        )),
    }
}

const STOP_PICK_HINT: &str = "`lingxia dev stop SESSION` takes a NAME, a TARGET, \
                              TARGET@<project-dir>, or the # column.";

/// Stop `session`: a graceful shutdown request, then its owner process.
fn stop_session_info(session: &log_store::SessionInfo) -> Result<()> {
    let session = session.clone();
    println!(
        "Stopping {} dev session {}...",
        session.target, session.session_id
    );
    match log_store::request_shutdown(&session, None) {
        Ok(()) => {
            if wait_for_pid_exit(sysinfo::Pid::from_u32(session.pid), Duration::from_secs(5)) {
                println!(
                    "Stopped {} dev session {}.",
                    session.target, session.session_id
                );
                return Ok(());
            }
            eprintln!(
                "Graceful shutdown timed out; terminating session owner pid {}.",
                session.pid
            );
        }
        Err(err) => eprintln!(
            "Graceful shutdown unavailable ({err:#}); terminating session owner pid {}.",
            session.pid
        ),
    }
    terminate_session_owner(&session)
}

fn terminate_session_owner(session: &log_store::SessionInfo) -> Result<()> {
    let pid = sysinfo::Pid::from_u32(session.pid);
    let mut system = System::new()?;
    system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);

    let Some(process) = system.process(pid) else {
        println!("Session process {} is not running.", session.pid);
        return Ok(());
    };

    // Guard against PID reuse: only kill if this really is the `lingxia dev`
    // process that registered the session.
    if !is_owning_dev_process(process, session) {
        return Err(anyhow!(
            "Refusing to terminate pid {} because it no longer matches dev session {}",
            session.pid,
            session.session_id
        ));
    }

    // Prefer a graceful interrupt: the dev process's Ctrl+C handler runs its own
    // teardown (terminates the app/Runner, drops port forwards), so children
    // aren't orphaned. Fall back to SIGKILL only if
    // it doesn't exit in time or the platform can't deliver the signal.
    let interrupted = process.kill_with(Signal::Interrupt).unwrap_or(false);
    if !(interrupted && wait_for_pid_exit(pid, Duration::from_secs(3))) {
        let mut system = System::new()?;
        terminate_process_tree(&mut system, pid);
        if !wait_for_pid_exit(pid, Duration::from_secs(2)) {
            return Err(anyhow!("Failed to kill session pid {}", session.pid));
        }
    }

    println!(
        "Terminated {} dev session {} (pid {}).",
        session.target, session.session_id, session.pid
    );
    Ok(())
}

/// Force-terminate the session owner and every process it still owns. This is
/// used only after graceful shutdown fails so supervised processes are not
/// orphaned.
fn terminate_process_tree(system: &mut System, root_pid: sysinfo::Pid) {
    system.refresh_processes(ProcessesToUpdate::All, true);
    let mut tree = HashSet::from([root_pid]);
    loop {
        let before = tree.len();
        for (pid, process) in system.processes() {
            if process
                .parent()
                .is_some_and(|parent| tree.contains(&parent))
            {
                tree.insert(*pid);
            }
        }
        if tree.len() == before {
            break;
        }
    }

    for pid in tree.iter().copied().filter(|pid| *pid != root_pid) {
        if let Some(process) = system.process(pid) {
            process.kill();
        }
    }
    if let Some(process) = system.process(root_pid) {
        process.kill();
    }
}

/// Whether `process` is still the `lingxia dev` process that wrote `session`.
/// Defends `terminate_session_owner` against PID reuse by requiring the same
/// executable and a process start time compatible with the recorded session.
fn is_owning_dev_process(process: &sysinfo::Process, session: &log_store::SessionInfo) -> bool {
    let Some(exe) = process.exe() else {
        return false;
    };
    let expected = if session.executable.is_empty() {
        let Ok(current) = env::current_exe() else {
            return false;
        };
        current
    } else {
        PathBuf::from(&session.executable)
    };
    if !lingxia_control_protocol::dev_session::broker::same_executable(exe, &expected) {
        return false;
    }
    let started_at = process.start_time();
    if started_at == 0 {
        return false;
    }
    // A process reusing this PID must have started after the original session
    // registered. Allow only sub-second timestamp slack around registration;
    // the real owner may be much older because it registers after its build.
    started_at <= session.started_at / 1000 + 2
}

/// Poll until the given pid is gone (or reaped to a zombie), up to `timeout`.
fn wait_for_pid_exit(pid: sysinfo::Pid, timeout: Duration) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        let Ok(mut system) = System::new() else {
            return false;
        };
        system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
        match system.process(pid) {
            None => return true,
            Some(process) if process.status() == sysinfo::ProcessStatus::Zombie => return true,
            Some(_) => {}
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn install_ctrlc_handler(stop_requested: Arc<AtomicBool>) -> Result<()> {
    let presses = std::sync::atomic::AtomicUsize::new(0);
    ctrlc::set_handler(move || {
        let count = presses.fetch_add(1, Ordering::AcqRel) + 1;
        stop_requested.store(true, Ordering::Release);
        if count == 1 {
            eprintln!("\nStopping… (press Ctrl-C again to force exit)");
        } else {
            eprintln!("\nForce exiting.");
            std::process::exit(130);
        }
    })
    .context("Failed to install Ctrl+C handler for dev mode")
}
fn wait_for_child_or_interrupt(
    child: &mut Child,
    stop_requested: Arc<AtomicBool>,
    label: &str,
) -> Result<()> {
    loop {
        if stop_requested.load(Ordering::Acquire) {
            terminate_child(child, label)?;
            println!();
            println!("{}", "Dev workflow stopped.".yellow().bold());
            return Ok(());
        }

        if let Some(status) = child
            .try_wait()
            .with_context(|| format!("Failed to poll {}", label))?
        {
            println!();
            println!("{}", format!("{} exited.", label).yellow().bold());
            if !status.success() {
                #[cfg(unix)]
                {
                    use std::os::unix::process::ExitStatusExt;
                    if let Some(signal) = status.signal() {
                        return Err(anyhow!("{} terminated by signal {}", label, signal));
                    }
                }
                return Err(anyhow!(
                    "{} exited with non-zero status {:?}",
                    label,
                    status.code()
                ));
            }
            return Ok(());
        }

        thread::sleep(Duration::from_millis(150));
    }
}

fn wait_for_interrupt(stop_requested: Arc<AtomicBool>) -> Result<()> {
    while !stop_requested.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(150));
    }
    println!();
    println!("{}", "Dev workflow stopped.".yellow().bold());
    Ok(())
}

fn wait_for_interrupt_with_pairing(
    stop_requested: Arc<AtomicBool>,
    pin_rx: &std::sync::mpsc::Receiver<pairing::PinPromptRequest>,
) -> Result<()> {
    while !stop_requested.load(Ordering::Acquire) {
        pairing::poll_pin_prompt(pin_rx);
        thread::sleep(Duration::from_millis(80));
    }
    println!();
    println!("{}", "Dev workflow stopped.".yellow().bold());
    Ok(())
}

fn wait_for_interrupt_hinting_with_pairing(
    stop_requested: Arc<AtomicBool>,
    server: &server::DevServerHandle,
    pin_rx: &std::sync::mpsc::Receiver<pairing::PinPromptRequest>,
    hint: impl FnOnce() -> String,
) -> Result<()> {
    let mut hint = Some(hint);
    let hint_at = std::time::Instant::now() + UNCONNECTED_HINT_AFTER;
    let mut settled = false;
    while !stop_requested.load(Ordering::Acquire) {
        pairing::poll_pin_prompt(pin_rx);
        if !settled {
            if server.runtime_connected() {
                settled = true;
            } else if std::time::Instant::now() >= hint_at {
                settled = true;
                if let Some(hint) = hint.take() {
                    println!("  {} {}", "•".yellow(), hint());
                }
            }
        }
        thread::sleep(Duration::from_millis(80));
    }
    println!();
    println!("{}", "Dev workflow stopped.".yellow().bold());
    Ok(())
}

/// How long a launched device app may stay unconnected before the session says why it might be.
const UNCONNECTED_HINT_AFTER: Duration = Duration::from_secs(30);

/// Like `wait_for_interrupt`, but says once, after a short wait, that a launched
/// app has not connected: a blocked socket fails silently on the device.
fn wait_for_interrupt_hinting(
    stop_requested: Arc<AtomicBool>,
    server: &server::DevServerHandle,
    hint: impl FnOnce() -> String,
) -> Result<()> {
    let mut hint = Some(hint);
    let hint_at = std::time::Instant::now() + UNCONNECTED_HINT_AFTER;
    let mut settled = false;
    while !stop_requested.load(Ordering::Acquire) {
        if !settled {
            if server.runtime_connected() {
                settled = true;
            } else if std::time::Instant::now() >= hint_at {
                settled = true;
                if let Some(hint) = hint.take() {
                    println!("  {} {}", "•".yellow(), hint());
                }
            }
        }
        thread::sleep(Duration::from_millis(150));
    }
    println!();
    println!("{}", "Dev workflow stopped.".yellow().bold());
    Ok(())
}

/// What to check when an iOS dev build runs but never reaches the dev server.
/// A cable carries the install but not the app's socket, which needs this Mac's network.
/// An installed app may also have been built without a dev address, which the CLI cannot see.
fn ios_unconnected_hint(app_name: &str, cable_only: bool, installed: bool) -> String {
    let hint = if cable_only {
        "The app is running but has not connected: the iPhone is connected by cable \
         only; join this Mac's Wi-Fi network."
            .to_string()
    } else {
        format!(
            "The app is running but has not connected. On the iPhone, check Settings → Privacy & \
             Security → Local Network for {app_name}, and that the phone is on the same network as \
             this computer."
        )
    };
    if !installed {
        return hint;
    }
    format!(
        "{hint} If the installed app was built by `lingxia build`, it has no dev-bridge support: run \
         `lingxia dev -p ios` without `--no-build`."
    )
}

fn stop_dev_server(server: server::DevServerHandle, run_result: Result<()>) -> Result<()> {
    let stop_result = server.stop();
    match (run_result, stop_result) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(err), Ok(())) => Err(err),
        (Ok(()), Err(err)) => Err(err),
        (Err(run_err), Err(stop_err)) => Err(anyhow!(
            "{}\nAlso failed to stop dev server: {}",
            run_err,
            stop_err
        )),
    }
}

/// Collect reachable LAN addresses for mDNS advertising and mobile dev sessions
/// (`LINGXIA_DEV_HOST`, private LAN IP, and macOS Bonjour hostname).
fn lan_addrs() -> Vec<String> {
    let mut addrs = Vec::new();
    if let Ok(host) = std::env::var("LINGXIA_DEV_HOST") {
        let trimmed = host.trim();
        if !trimmed.is_empty() {
            addrs.push(trimmed.to_string());
        }
    }
    if let Some(ip) = detect_lan_ip() {
        let s = ip.to_string();
        if !addrs.contains(&s) {
            addrs.push(s);
        }
    }
    if let Some(name) = bonjour_host_name()
        && !addrs.contains(&name)
    {
        addrs.push(name);
    }
    if addrs.is_empty() {
        addrs.push("127.0.0.1".to_string());
    }
    addrs
}

/// This Mac's `<LocalHostName>.local`, which an iOS device resolves over mDNS.
fn bonjour_host_name() -> Option<String> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let output = std::process::Command::new("scutil")
        .args(["--get", "LocalHostName"])
        .output()
        .ok()?;
    let name = String::from_utf8(output.stdout).ok()?;
    let name = name.trim();
    (output.status.success() && !name.is_empty()).then(|| format!("{name}.local"))
}

/// Address LAN peers should dial. Prefers a private (RFC1918) interface: the
/// default-route probe follows VPN/proxy tunnels whose address LAN peers
/// cannot reach, so a non-private result only wins when nothing private
/// exists. Among private candidates, real-LAN ranges beat the 172.16/12
/// block that VPN and virtual adapters (WSL, Docker) commonly squat on.
fn detect_lan_ip() -> Option<std::net::IpAddr> {
    let default_route_ip = std::net::UdpSocket::bind("0.0.0.0:0")
        .ok()
        .and_then(|socket| {
            socket.connect("8.8.8.8:80").ok()?;
            Some(socket.local_addr().ok()?.ip())
        });
    if let Some(ip) = default_route_ip
        && is_private_v4(&ip)
        && !is_virtual_prone_v4(&ip)
    {
        return Some(ip);
    }

    // COMPUTERNAME/HOSTNAME cover Windows and bash; macOS shells export
    // neither, so fall back to the hostname binary.
    let hostname = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .or_else(|| {
            let output = std::process::Command::new("hostname").output().ok()?;
            let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
            (!name.is_empty()).then_some(name)
        });
    let candidates: Vec<std::net::IpAddr> = hostname
        .and_then(|hostname| {
            std::net::ToSocketAddrs::to_socket_addrs(&(hostname.as_str(), 0u16)).ok()
        })
        .map(|addrs| addrs.map(|addr| addr.ip()).filter(is_private_v4).collect())
        .unwrap_or_default();
    let preferred = |prefix: fn(&std::net::Ipv4Addr) -> bool| {
        candidates.iter().copied().find(|ip| match ip {
            std::net::IpAddr::V4(v4) => prefix(v4),
            std::net::IpAddr::V6(_) => false,
        })
    };
    preferred(|v4| v4.octets()[0] == 192)
        .or_else(|| preferred(|v4| v4.octets()[0] == 10))
        .or_else(|| candidates.first().copied())
        .or(default_route_ip)
}

fn is_private_v4(ip: &std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => v4.is_private(),
        std::net::IpAddr::V6(_) => false,
    }
}

/// The 172.16/12 private block, which on dev machines usually belongs to a
/// VPN or container bridge rather than the physical LAN.
fn is_virtual_prone_v4(ip: &std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => v4.octets()[0] == 172 && (16..=31).contains(&v4.octets()[1]),
        std::net::IpAddr::V6(_) => false,
    }
}

/// Concise "dev started" banner. Session machinery (WS URLs, session id/file, log
/// path) is omitted on purpose — `lxdev` auto-discovers the running session from
/// `.lingxia/sessions/`, so the only thing the user needs is how to drive it.
fn print_dev_banner(label: &str, stop_hint: &str, extra: &[(&str, &str)]) {
    println!();
    println!(
        "{}   {}",
        "Dev workflow started.".green().bold(),
        label.cyan()
    );
    for (key, value) in extra {
        println!("  {}  {}", format!("{key}:").bold(), value.cyan());
    }
    println!(
        "  {}  {}   (--session to pick one)",
        "Control:".bold(),
        LXDEV_HINT.cyan(),
    );
    println!("  {}  {}", "Stop:".bold(), stop_hint.cyan());
    println!();
}

fn print_mobile_dev_started(platform: &str, extra: &[(&str, &str)]) {
    print_dev_banner(platform, "Ctrl+C", extra);
}
fn ensure_command_success(output: std::process::Output, label: &str) -> Result<()> {
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    Err(anyhow!(
        "{label} failed\nstdout: {}\nstderr: {}",
        stdout.trim(),
        stderr.trim()
    ))
}

fn terminate_child(child: &mut Child, label: &str) -> Result<()> {
    if child.try_wait()?.is_some() {
        return Ok(());
    }
    child
        .kill()
        .with_context(|| format!("Failed to terminate {}", label))?;
    let _ = child.wait();
    Ok(())
}
fn canonical_path_or_self(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn process_executable_matches(process_exe: &Path, executable_path: &Path) -> bool {
    canonical_path_or_self(process_exe) == canonical_path_or_self(executable_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unconnected_ios_app_is_pointed_at_local_network_and_the_same_network() {
        let hint = ios_unconnected_hint("LingXia", false, false);
        assert!(hint.contains("has not connected"));
        assert!(hint.contains("Privacy & Security → Local Network for LingXia"));
        assert!(hint.contains("same network"));
    }

    #[test]
    fn a_cable_only_iphone_is_told_to_join_this_macs_wifi() {
        let hint = ios_unconnected_hint("LingXia", true, false);
        assert!(hint.contains("connected by cable only; join this Mac's Wi-Fi network"));
        assert!(!hint.contains("Local Network"));
    }

    #[test]
    fn a_pairing_instance_seen_only_off_the_lan_is_cable_only() {
        use crate::platform::apple::devicectl::{parse_browse_line, seen_only_over_cable};
        let line = |index: u32, name: &str| {
            parse_browse_line(&format!(
                " 2:37:14.998  Add        3   {index} local.               _remotepairing._tcp. {name}"
            ))
            .unwrap()
        };
        let lan = std::collections::HashSet::from([8]);
        // The cabled phone on its two USB links only.
        assert!(seen_only_over_cable(
            &[line(5, "PHONE"), line(6, "PHONE")],
            &lan
        ));
        // Also seen on Wi-Fi: on this Mac's network.
        assert!(!seen_only_over_cable(
            &[line(5, "PHONE"), line(8, "PHONE")],
            &lan
        ));
        // Another phone on Wi-Fi does not put the cabled one on the network.
        assert!(seen_only_over_cable(
            &[line(6, "PHONE"), line(8, "OTHER")],
            &lan
        ));
        // Nothing cabled: no claim.
        assert!(!seen_only_over_cable(&[line(8, "OTHER")], &lan));
        assert_eq!(
            parse_browse_line("Timestamp     A/R    Flags  if Domain"),
            None
        );
    }

    #[test]
    fn mock_all_needs_the_dev_env() {
        use lingxia_control_protocol::mock::MockMode;
        let error = refuse_mock_outside_dev(Some(MockMode::All), Some("prod")).unwrap_err();
        assert!(error.to_string().contains("`--mock all` needs `--env dev`"));
        // Dev, explicit or by default, mocks as before.
        refuse_mock_outside_dev(Some(MockMode::All), Some("dev")).unwrap();
        refuse_mock_outside_dev(Some(MockMode::All), None).unwrap();
        // The real backend fits any env.
        refuse_mock_outside_dev(Some(MockMode::None), Some("prod")).unwrap();
        refuse_mock_outside_dev(None, Some("prod")).unwrap();
    }

    #[test]
    fn build_only_builds_only_a_mobile_host() {
        for platform in [
            PlatformType::Android,
            PlatformType::Harmony,
            PlatformType::Ios,
        ] {
            refuse_build_only(&platform).unwrap();
        }
        for platform in [PlatformType::MacOs, PlatformType::Windows] {
            let error = refuse_build_only(&platform).unwrap_err();
            assert!(error.to_string().contains("mobile dev host"), "{error}");
        }
    }

    #[test]
    fn installed_runs_only_a_phone_app_as_it_is() {
        let options = |reinstall| DevExecuteOptions {
            target: None,
            release: false,
            progress: None,
            device: None,
            platform_arg: None,
            reinstall,
            build_only: false,
            installed: Some(InstalledHost { launch: false }),
            env_version: None,
            extra_native_features: Vec::new(),
            with_provider: Vec::new(),
            provider_path: None,
            headless: false,
            background: false,
            json: false,
            fresh: false,
            name: None,
            mock: None,
            host_theme: None,
            session: None,
            open: true,
            action: None,
        };
        for platform in [
            PlatformType::Android,
            PlatformType::Ios,
            PlatformType::Harmony,
        ] {
            refuse_installed(&platform, &options(false)).unwrap();
        }
        for platform in [PlatformType::MacOs, PlatformType::Windows] {
            let error = refuse_installed(&platform, &options(false)).unwrap_err();
            assert!(error.to_string().contains("already on a phone"), "{error}");
        }
        let error = refuse_installed(&PlatformType::Android, &options(true)).unwrap_err();
        assert!(error.to_string().contains("--reinstall"), "{error}");
    }

    #[test]
    fn installed_refuses_an_app_it_can_never_reach() {
        let refuse = |app: InstalledApp| {
            refuse_installed_app(&app, "app.example.dev", "SERIAL", &PlatformType::Android)
        };
        let error = refuse(InstalledApp::Missing).unwrap_err().to_string();
        assert!(error.contains("not installed on SERIAL"), "{error}");
        // `lingxia build` writes no `devWsUrl`: such an app would leave the session waiting forever.
        let built = InstalledApp::from_app_json(Some(serde_json::json!({"env": "dev"})));
        let error = refuse(built).unwrap_err().to_string();
        assert!(error.contains("built without dev-bridge"), "{error}");
        assert!(
            error.contains("`lingxia dev -p android` without `--no-build`"),
            "{error}"
        );
        let empty = InstalledApp::from_app_json(Some(serde_json::json!({"devWsUrl": ""})));
        assert!(refuse(empty).is_err());
        let dev = InstalledApp::from_app_json(Some(serde_json::json!({
            "devWsUrl": "ws://127.0.0.1:3995"
        })));
        refuse(dev).unwrap();
        // Where app.json cannot be read, the session serves and says so.
        refuse(InstalledApp::from_app_json(None)).unwrap();
        assert!(unread_dev_address_note(&PlatformType::Ios).starts_with("iOS does not let"));
    }

    #[test]
    fn an_installed_ios_app_that_never_connects_may_lack_a_dev_address() {
        let hint = ios_unconnected_hint("LingXia", false, true);
        assert!(hint.contains("Local Network"), "{hint}");
        assert!(hint.contains("built by `lingxia build`"), "{hint}");
    }

    #[test]
    fn a_missing_installed_app_leaves_the_running_session_alone() {
        let mut took_over = false;
        let error = take_over_after_installed_check(
            Some(PlatformType::Android),
            || Ok(InstalledApp::Missing),
            "app.example.dev",
            "SERIAL",
            || {
                took_over = true;
                Ok(())
            },
        )
        .unwrap_err();
        assert!(error.to_string().contains("not installed"), "{error}");
        assert!(!took_over, "the running session is not taken over");
        take_over_after_installed_check(
            Some(PlatformType::Android),
            || {
                Ok(InstalledApp::Read {
                    dev_ws_url: Some("ws://127.0.0.1:1".into()),
                    has_dev_pairing: false,
                })
            },
            "a",
            "b",
            || {
                took_over = true;
                Ok(())
            },
        )
        .unwrap();
        assert!(took_over);
        let mut checked = false;
        take_over_after_installed_check(
            None,
            || {
                checked = true;
                Ok(InstalledApp::Missing)
            },
            "a",
            "b",
            || Ok(()),
        )
        .unwrap();
        assert!(
            !checked,
            "a build session does not look for an installed app"
        );
    }

    use lingxia_control_protocol::dev_session::broker::{SessionContent, SessionInfo};
    use std::path::Path;

    fn session(id: &str, target: &str, name: Option<&str>) -> SessionInfo {
        serde_json::from_value(serde_json::json!({
            "session_id": id,
            "project_root": "/work/app",
            "target": target,
            "pid": 1,
            "started_at": 1,
            "ws_url": "ws://127.0.0.1:1",
            "log_file": "/work/app/.lingxia/logs/x.jsonl",
            "name": name,
        }))
        .unwrap()
    }

    #[test]
    fn stop_with_nothing_running_is_success() {
        let root = Path::new("/work/app");
        let StopPlan::NothingRunning(message) = plan_stop(&[], None, root).unwrap() else {
            panic!("nothing to stop");
        };
        assert_eq!(message, "No dev session running for this project.");
        let StopPlan::NothingRunning(message) = plan_stop(&[], Some("ci"), root).unwrap() else {
            panic!("nothing to stop");
        };
        assert!(message.contains("\"ci\""), "{message}");
    }

    #[test]
    fn stop_with_an_unmatched_selector_is_success_and_lists_what_runs() {
        let live = [session("aaa111", "macos", Some("ci"))];
        let StopPlan::NothingRunning(message) =
            plan_stop(&live, Some("nightly"), Path::new("/work/app")).unwrap()
        else {
            panic!("nothing to stop");
        };
        assert!(message.starts_with("No dev session \"nightly\" is running"));
        assert!(message.contains("aaa111"), "{message}");
    }

    #[test]
    fn stop_picks_the_only_session_or_the_named_one() {
        let root = Path::new("/work/app");
        let live = [
            session("aaa111", "macos", Some("ci")),
            session("bbb222", "android", None),
        ];
        let StopPlan::Stop(found) = plan_stop(&live[..1], None, root).unwrap() else {
            panic!("the only session");
        };
        assert_eq!(found.session_id, "aaa111");
        let StopPlan::Stop(found) = plan_stop(&live, Some("android"), root).unwrap() else {
            panic!("by target");
        };
        assert_eq!(found.session_id, "bbb222");
    }

    #[test]
    fn stop_refuses_to_guess_between_sessions() {
        let live = [
            session("aaa111", "macos", None),
            session("bbb222", "android", None),
        ];
        let error = plan_stop(&live, None, Path::new("/work/app"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("name the one to stop"), "{error}");
        assert!(
            error.contains("aaa111") && error.contains("bbb222"),
            "{error}"
        );
        assert!(error.contains("lingxia dev stop SESSION"), "{error}");
    }

    #[test]
    fn the_log_tail_keeps_the_last_lines_as_last_drawn() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("dev.log");
        let mut text: String = (1..=40).map(|n| format!("line {n}\n")).collect();
        text.push_str("\nbuilding 10%\rbuilding 99%\rbuild failed\n\n");
        fs::write(&log, text).unwrap();
        let tail = log_tail(&log, 30);
        assert_eq!(tail.len(), 30);
        assert_eq!(tail[0], "line 12");
        assert_eq!(tail.last().unwrap(), "build failed");
        assert!(log_tail(&dir.path().join("missing.log"), 30).is_empty());
    }

    #[test]
    fn durations_read_in_minutes_when_whole() {
        assert_eq!(describe_duration(BACKGROUND_START_TIMEOUT), "30 minutes");
        assert_eq!(describe_duration(Duration::from_secs(60)), "1 minute");
        assert_eq!(describe_duration(Duration::from_secs(1)), "1 second");
    }

    /// A background owner that prints, starts a grandchild, and never
    /// becomes ready; its pids land in `dir`.
    #[cfg(unix)]
    fn never_ready_owner(dir: &Path) -> Command {
        let mut command = Command::new("sh");
        command.arg("-c").arg(format!(
            "echo $$ > '{0}/owner.pid'; sleep 300 & echo $! > '{0}/child.pid'; \
             echo compiling; echo still compiling; wait",
            dir.display()
        ));
        command
    }

    #[cfg(unix)]
    fn read_pid(path: &Path) -> sysinfo::Pid {
        for _ in 0..50 {
            if let Ok(text) = fs::read_to_string(path)
                && let Ok(pid) = text.trim().parse::<u32>()
            {
                return sysinfo::Pid::from_u32(pid);
            }
            thread::sleep(Duration::from_millis(100));
        }
        panic!("no pid in {}", path.display());
    }

    #[cfg(unix)]
    #[test]
    fn a_background_start_not_ready_in_time_is_stopped_and_fails() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("dev.log");
        let mut polls = 0;
        let error = run_background_owner::<()>(
            never_ready_owner(dir.path()),
            &log,
            Duration::from_secs(2),
            &AtomicBool::new(false),
            |_| {
                polls += 1;
                Ok(None)
            },
        )
        .unwrap_err()
        .to_string();
        assert!(polls > 0);
        assert!(error.starts_with("The dev session was not ready within 2 seconds; stopped it."));
        assert!(
            error.contains(&format!("Log: {}", log.display())),
            "{error}"
        );
        assert!(error.contains("\n  still compiling"), "{error}");
        // The owner and what it started are gone.
        assert!(wait_for_pid_exit(
            read_pid(&dir.path().join("owner.pid")),
            Duration::from_secs(5)
        ));
        assert!(wait_for_pid_exit(
            read_pid(&dir.path().join("child.pid")),
            Duration::from_secs(5)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn a_denied_broker_query_stops_the_background_owner_after_one_poll() {
        let dir = tempfile::tempdir().unwrap();
        let mut polls = Vec::new();
        let error = run_background_owner::<()>(
            never_ready_owner(dir.path()),
            &dir.path().join("dev.log"),
            Duration::from_secs(2),
            &AtomicBool::new(false),
            |pid| {
                polls.push(sysinfo::Pid::from_u32(pid));
                Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied).into())
            },
        )
        .unwrap_err();
        assert_eq!(polls.len(), 1);
        assert_eq!(
            error.downcast_ref::<std::io::Error>().unwrap().kind(),
            std::io::ErrorKind::PermissionDenied
        );
        assert!(wait_for_pid_exit(polls[0], Duration::from_secs(5)));
    }

    #[cfg(unix)]
    #[test]
    fn an_interrupted_background_start_is_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("dev.log");
        let interrupted = AtomicBool::new(false);
        let mut polls = 0;
        let error = run_background_owner::<()>(
            never_ready_owner(dir.path()),
            &log,
            Duration::from_secs(60),
            &interrupted,
            |_| {
                polls += 1;
                if polls == 4 {
                    interrupted.store(true, Ordering::Release);
                }
                Ok(None)
            },
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.starts_with("Interrupted; stopped the starting dev session."),
            "{error}"
        );
        assert!(wait_for_pid_exit(
            read_pid(&dir.path().join("owner.pid")),
            Duration::from_secs(5)
        ));
        assert!(wait_for_pid_exit(
            read_pid(&dir.path().join("child.pid")),
            Duration::from_secs(5)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn a_background_owner_that_exits_fails_with_its_log() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("dev.log");
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg("echo 'Building...'; echo 'error: build failed' >&2; exit 3");
        let error = run_background_owner::<()>(
            command,
            &log,
            Duration::from_secs(60),
            &AtomicBool::new(false),
            |_| Ok(None),
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.starts_with("The dev session failed to start: the background process exited"),
            "{error}"
        );
        assert!(error.contains("3"), "{error}");
        assert!(error.contains("\n  error: build failed"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn a_ready_background_owner_is_left_running() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("dev.log");
        let session = run_background_owner(
            never_ready_owner(dir.path()),
            &log,
            Duration::from_secs(60),
            &AtomicBool::new(false),
            |_| Ok(dir.path().join("child.pid").exists().then_some("ready")),
        )
        .unwrap();
        assert_eq!(session, "ready");
        let owner = read_pid(&dir.path().join("owner.pid"));
        let child = read_pid(&dir.path().join("child.pid"));
        assert!(!wait_for_pid_exit(owner, Duration::from_millis(300)));
        terminate_process_tree(&mut System::new().unwrap(), owner);
        assert!(wait_for_pid_exit(owner, Duration::from_secs(5)));
        assert!(wait_for_pid_exit(child, Duration::from_secs(5)));
    }

    fn owned_session(id: &str, target: &str, pid: u32) -> SessionInfo {
        let mut info = session(id, target, None);
        info.pid = pid;
        info
    }

    /// A broker where another start's session `bbb222` (android, pid 7) is
    /// ready, and the one `pid` registers (macos) becomes ready only once
    /// `own_ready` says so.
    fn fake_registry(
        pid: u32,
        own_ready: bool,
    ) -> (
        Vec<SessionInfo>,
        impl Fn(&SessionInfo) -> log_store::DevSessionState,
    ) {
        let sessions = vec![
            owned_session("bbb222", "android", 7),
            owned_session("aaa111", "macos", pid),
        ];
        let state = move |session: &SessionInfo| {
            if session.session_id == "bbb222" || own_ready {
                log_store::DevSessionState::Ready
            } else {
                log_store::DevSessionState::Starting
            }
        };
        (sessions, state)
    }

    const BUILD: &str = "0.32.0 (test)";

    fn host_content(path: &str) -> SessionContent {
        SessionContent::Host {
            path: path.to_string(),
        }
    }

    fn keyed(
        id: &str,
        target: &str,
        name: Option<&str>,
        key: &log_store::LaunchKey,
    ) -> SessionInfo {
        let mut info = session(id, target, name);
        info.extra
            .insert("launch".to_string(), serde_json::to_value(key).unwrap());
        info.content = Some(host_content("/work/app"));
        info.build = Some(BUILD.to_string());
        info
    }

    fn options() -> DevExecuteOptions {
        DevExecuteOptions {
            target: None,
            release: false,
            progress: None,
            device: Some("pixel".into()),
            platform_arg: Some("android".into()),
            reinstall: false,
            build_only: false,
            installed: None,
            env_version: None,
            extra_native_features: Vec::new(),
            with_provider: Vec::new(),
            provider_path: None,
            headless: false,
            background: true,
            json: false,
            fresh: false,
            name: None,
            mock: None,
            host_theme: None,
            session: None,
            open: true,
            action: None,
        }
    }

    #[test]
    fn background_reuses_only_a_live_session_started_the_same_way() {
        let key = launch_key(&options(), None).unwrap();
        let live = |_: &SessionInfo| true;
        let wanted = |name: Option<&'static str>| Reusable {
            target: "android",
            name,
            key: &key,
            content: host_content("/work/app"),
            build: BUILD,
        };
        let pick = |sessions: Vec<SessionInfo>, name: Option<&'static str>| {
            pick_reusable(sessions, &wanted(name), live).map(|s| s.session_id)
        };
        assert_eq!(
            pick(vec![keyed("aaa", "android", None, &key)], None).as_deref(),
            Some("aaa")
        );
        assert_eq!(
            pick(vec![keyed("aaa", "android", Some("ci"), &key)], Some("CI")).as_deref(),
            Some("aaa")
        );
        // `--env dev` resolves to what no `--env` does.
        let dev = launch_key(
            &DevExecuteOptions {
                env_version: Some("dev".into()),
                ..options()
            },
            None,
        )
        .unwrap();
        assert_eq!(dev, key);

        let dir = tempfile::tempdir().unwrap();
        let theme = dir.path().join("harbor.json");
        fs::write(&theme, r##"{ "accent": "#0067DF" }"##).unwrap();
        let differing = |change: &dyn Fn(&mut DevExecuteOptions)| {
            let mut changed = options();
            change(&mut changed);
            launch_key(&changed, None).unwrap()
        };
        let mut sessions = vec![
            keyed("x", "ios", None, &key),
            keyed("x", "android", Some("ci"), &key),
            // A session from a build that records no launch key.
            session("x", "android", None),
        ];
        for other in [
            differing(&|o| o.release = true),
            differing(&|o| o.device = Some("redmi".into())),
            differing(&|o| o.env_version = Some("prod".into())),
            differing(&|o| o.mock = Some(lingxia_control_protocol::mock::MockMode::All)),
            differing(&|o| o.host_theme = Some(theme.display().to_string())),
            differing(&|o| o.headless = true),
            differing(&|o| o.installed = Some(InstalledHost { launch: true })),
            differing(&|o| o.installed = Some(InstalledHost { launch: false })),
            differing(&|o| o.reinstall = true),
            differing(&|o| o.extra_native_features = vec!["camera".into()]),
            differing(&|o| {
                o.with_provider = vec!["cloud".into()];
                o.provider_path = Some("/providers/cloud".into());
            }),
            launch_key(&options(), Some(&(None, true))).unwrap(),
        ] {
            assert_ne!(other, key, "{other:?}");
            sessions.push(keyed("x", "android", None, &other));
        }
        // Another target: a different lxapp or project, another URL.
        let mut other_target = keyed("x", "android", None, &key);
        other_target.content = Some(host_content("/work/other"));
        sessions.push(other_target);
        let mut browser = keyed("x", "android", None, &key);
        browser.content = Some(SessionContent::Browser {
            url: "https://example.com/".into(),
        });
        sessions.push(browser);
        // Another `lingxia` build, or one that recorded none.
        let mut other_build = keyed("x", "android", None, &key);
        other_build.build = Some("0.31.0 (old)".into());
        sessions.push(other_build);
        let mut no_build = keyed("x", "android", None, &key);
        no_build.build = None;
        sessions.push(no_build);
        for differs in sessions {
            assert_eq!(pick(vec![differs.clone()], None), None, "{differs:?}");
        }
        // A matching session whose owner or websocket does not answer is not reused.
        assert!(
            pick_reusable(
                vec![keyed("aaa", "android", None, &key)],
                &wanted(None),
                |_| false
            )
            .is_none()
        );
    }

    #[test]
    fn an_invalid_command_line_fails_before_any_session_is_reused() {
        let root = tempfile::tempdir().unwrap();
        let refused = |change: fn(&mut DevExecuteOptions)| {
            let mut options = options();
            change(&mut options);
            refuse_invalid_command(root.path(), &options, false, false, None)
                .unwrap_err()
                .to_string()
        };
        assert!(refused(|o| o.headless = true).contains("--headless"));
        assert!(
            refused(|o| {
                o.installed = Some(InstalledHost { launch: true });
                o.platform_arg = Some("macos".into());
            })
            .contains("--no-build")
        );
        // A standalone attach outside an lxapp directory fails even with --session.
        let mut attach_opts = options();
        attach_opts.session = Some("host".into());
        assert!(refuse_invalid_command(root.path(), &attach_opts, true, false, None).is_err());
        assert!(refuse_invalid_command(root.path(), &options(), false, false, None).is_ok());
    }

    #[test]
    fn a_background_start_counts_only_its_own_childs_session() {
        let child = BackgroundChild {
            pid: 42,
            target: Some("macos"),
        };
        let (sessions, state) = fake_registry(42, false);
        assert!(child.ready_session(sessions, state).is_none());
        let (sessions, state) = fake_registry(42, true);
        assert_eq!(
            child.ready_session(sessions, state).unwrap().session_id,
            "aaa111"
        );
        // The child's pid on a target this start did not ask for is not it.
        let other_target = BackgroundChild {
            pid: 42,
            target: Some("ios"),
        };
        let (sessions, state) = fake_registry(42, true);
        assert!(other_target.ready_session(sessions, state).is_none());
        // Without a named target, the child's pid decides.
        let any_target = BackgroundChild {
            pid: 42,
            target: None,
        };
        let (sessions, state) = fake_registry(42, true);
        assert_eq!(
            any_target
                .ready_session(sessions, state)
                .unwrap()
                .session_id,
            "aaa111"
        );
    }

    #[cfg(unix)]
    #[test]
    fn another_ready_session_does_not_hide_the_childs_failure() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("dev.log");
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg("sleep 1; echo 'error: build failed' >&2; exit 3");
        let mut polls = 0;
        let error = run_background_owner(
            command,
            &log,
            Duration::from_secs(60),
            &AtomicBool::new(false),
            |pid| {
                polls += 1;
                let (sessions, state) = fake_registry(pid, false);
                let child = BackgroundChild {
                    pid,
                    target: Some("macos"),
                };
                Ok(child.ready_session(sessions, state))
            },
        )
        .unwrap_err()
        .to_string();
        assert!(polls > 1);
        assert!(
            error.starts_with("The dev session failed to start: the background process exited"),
            "{error}"
        );
        assert!(error.contains("\n  error: build failed"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn an_lxapp_background_start_waits_for_the_runner_session() {
        assert_eq!(
            background_session_target(true, Some("macos"))
                .unwrap()
                .as_deref(),
            Some("runner")
        );
        assert_eq!(
            background_session_target(true, None).unwrap().as_deref(),
            Some("runner")
        );
        assert_eq!(
            background_session_target(false, Some("macos"))
                .unwrap()
                .as_deref(),
            Some("macos")
        );
        assert_eq!(background_session_target(false, None).unwrap(), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_background_start_returns_its_own_session_once_ready() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("dev.log");
        let mut polls = 0;
        let session = run_background_owner(
            never_ready_owner(dir.path()),
            &log,
            Duration::from_secs(60),
            &AtomicBool::new(false),
            |pid| {
                polls += 1;
                // The other start is ready from the first poll; ours from the third.
                let (sessions, state) = fake_registry(pid, polls >= 3);
                let child = BackgroundChild {
                    pid,
                    target: Some("macos"),
                };
                Ok(child.ready_session(sessions, state))
            },
        )
        .unwrap();
        assert_eq!(session.session_id, "aaa111");
        assert_eq!(polls, 3);
        let owner = read_pid(&dir.path().join("owner.pid"));
        terminate_process_tree(&mut System::new().unwrap(), owner);
        assert!(wait_for_pid_exit(owner, Duration::from_secs(5)));
    }

    #[test]
    fn process_match_requires_exact_executable_path() {
        let exe = Path::new("/tmp/LingXia Demo.app/Contents/MacOS/Demo");

        assert!(process_executable_matches(exe, exe));
        assert!(!process_executable_matches(
            Path::new("/tmp/LingXia Demo.app/Contents/MacOS/DemoOther"),
            exe
        ));
        assert!(!process_executable_matches(
            Path::new("/Applications/Other.app/Contents/MacOS/Demo"),
            exe
        ));
    }
}
