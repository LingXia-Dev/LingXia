use super::*;
use crate::config::has_host_config;

mod settings;
#[cfg(target_os = "windows")]
pub(super) mod windows_interactive;

#[cfg(target_os = "windows")]
pub(super) fn focus_windows_launch(
    executable: &Path,
    excluded_pids: &str,
    state: &Path,
) -> Result<()> {
    windows_interactive::focus_windows_launch(executable, excluded_pids, state)
}

/// Only a fallback for the "not installed" message — the bundle is found by
/// extension, since `lingxia package` names it from the project.
const RUNNER_APP_NAME_FALLBACK: &str = "LingXiaRunner.app";
const RUNNER_EXECUTABLE_NAME: &str = "LingXiaRunner";
const RUNNER_LXAPP_PATH_ENV: &str = "LINGXIA_LXAPP_PATH";
const RUNNER_WEB_URL_ENV: &str = "LINGXIA_RUNNER_WEB_URL";
const RUNNER_DEV_WS_URL_ENV: &str = "LINGXIA_DEV_WS_URL";
const RUNNER_ENV_ENV: &str = "LINGXIA_RUNNER_ENV";
const RUNNER_HEADLESS_ENV: &str = "LINGXIA_RUNNER_HEADLESS";
const RUNNER_HEADLESS_ARG: &str = "--headless";
/// The host's home lxapp id when the launched lxapp is it: the Runner draws no
/// capsule on that lxapp, as the real host does, and keeps it on every other.
const RUNNER_HOST_HOME_ENV: &str = "LINGXIA_RUNNER_HOST_HOME_APP_ID";
const RUNNER_HOST_HOME_ARG: &str = "--host-home-app-id";
/// Marks the child process as the LingXia Runner (vs a real host app). The core
/// runtime injects `runner:true` into `__LX_BRIDGE_CFG` so the View bridge can
/// expose `platform.isRunner()`; the Runner lacks host-declared surfaces like
/// the terminal, so apps use this to hide those affordances.
const RUNNER_MARKER_ENV: &str = "LINGXIA_RUNNER";
/// Per-project file the Runner writes its own pid into on startup. Lets the CLI
/// terminate *this* project's Runner without touching Runners from other
/// projects — so `lingxia dev` in two lxapp dirs runs two Runners in parallel.
const RUNNER_PID_FILE_ENV: &str = "LINGXIA_RUNNER_PID_FILE";
/// Stable-per-project id that isolates each Runner instance's on-disk state
/// (metadata DB, caches, WebView data) so parallel Runners don't collide.
const RUNNER_INSTANCE_ENV: &str = "LINGXIA_RUNNER_INSTANCE";
const REQUIRED_RUNNER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Windows runner: standalone executable installed by
/// `tools/lingxia-runner/windows/install-local-runner.ps1`.
const RUNNER_WINDOWS_BIN_NAME: &str = "lingxia-runner";
const RUNNER_WINDOWS_PRODUCT_NAME: &str = "LingXia Runner";
const RUNNER_WINDOWS_APP_ID: &str = "app.lingxia.runner";
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RunnerDevTarget {
    LxApp(PathBuf),
    Web(String),
}

pub(super) fn resolve_dev_target(
    working_dir: &Path,
    target: Option<&str>,
) -> Result<Option<RunnerDevTarget>> {
    let Some(raw_target) = target else {
        if is_standalone_lxapp_project(working_dir) {
            return Ok(Some(RunnerDevTarget::LxApp(working_dir.to_path_buf())));
        }
        if is_standalone_lxplugin_project(working_dir) {
            return Ok(Some(RunnerDevTarget::LxApp(super::playground::prepare(
                working_dir,
            )?)));
        }
        return Ok(None);
    };
    let target = raw_target.trim();
    if target.is_empty() {
        return Err(anyhow!("dev target cannot be empty"));
    }
    let target_path = PathBuf::from(target);
    if target_path.is_absolute() {
        if !target_path.exists() {
            return Err(anyhow!(
                "Dev target does not exist: {}",
                target_path.display()
            ));
        }
        if is_standalone_lxplugin_project(&target_path) {
            return Ok(Some(RunnerDevTarget::LxApp(super::playground::prepare(
                &target_path,
            )?)));
        }
        if !is_standalone_lxapp_project(&target_path) {
            return Err(anyhow!(
                "Dev target is not a standalone lxapp directory: {}",
                target_path.display()
            ));
        }
        return Ok(Some(RunnerDevTarget::LxApp(target_path)));
    }
    if target.contains("://") || target.starts_with("http:") || target.starts_with("https:") {
        let url = url::Url::parse(target).context("invalid dev target URL")?;
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            return Err(anyhow!(
                "dev target URL must use http:// or https:// and include a host"
            ));
        }
        return Ok(Some(RunnerDevTarget::Web(url.to_string())));
    }
    if target.contains(':') {
        return Err(anyhow!(
            "unsupported dev target URL scheme; use http:// or https://"
        ));
    }
    let path = working_dir.join(target_path);
    if !path.exists() {
        return Err(anyhow!("Dev target does not exist: {}", path.display()));
    }
    if is_standalone_lxplugin_project(&path) {
        return Ok(Some(RunnerDevTarget::LxApp(super::playground::prepare(
            &path,
        )?)));
    }
    if !is_standalone_lxapp_project(&path) {
        return Err(anyhow!(
            "Dev target is not a standalone lxapp directory: {}",
            path.display()
        ));
    }
    Ok(Some(RunnerDevTarget::LxApp(path)))
}

pub(super) fn execute_runner_dev(
    session_root: PathBuf,
    target: RunnerDevTarget,
    options: DevExecuteOptions,
    stop_requested: Arc<AtomicBool>,
    mut preview: Option<crate::theme::preview::Preview>,
) -> Result<()> {
    let runner_host = LxAppRunnerHost::detect()?;
    let runner_env = options
        .env_version
        .as_deref()
        .map(crate::config::AppEnv::parse_cli)
        .transpose()?
        .unwrap_or(crate::config::AppEnv::Dev);

    if let Some(platform) = options.platform_arg.as_deref() {
        let parsed = platform.parse::<PlatformType>()?;
        if parsed != runner_host.platform_type() {
            return Err(anyhow!(
                "`lingxia dev` for lxapp launches the local {} Runner.\nDo not pass `--platform {}`.",
                runner_host.display_name(),
                parsed.as_str()
            ));
        }
    }

    if options.device.is_some() {
        return Err(anyhow!(
            "`--device` is not supported for lxapp dev.\nRun `lingxia dev` directly inside the lxapp project."
        ));
    }

    if options.headless && !matches!(target, RunnerDevTarget::Web(_)) {
        return Err(anyhow!(
            "`--headless` is only supported with an explicit http:// or https:// Runner target."
        ));
    }
    let mut launch_env = settings::RunnerSettings::load()?
        .launch_env(runner_env, account_lingxia_server(runner_env));
    let platform_name = "runner";
    take_over_target_session(&session_root, platform_name)?;
    let runner_slot = RunnerSlot::new(&session_root, broker_instance());
    runner_slot.refuse_if_owned()?;

    if preview.is_none() {
        println!();
        let mode = match &target {
            RunnerDevTarget::LxApp(_) => "LxApp",
            RunnerDevTarget::Web(_) => "Web",
        };
        println!(
            "{}",
            format!("Development Mode: {mode} -> Runner").bold().cyan()
        );
        println!();
    }

    let content_root = match &target {
        RunnerDevTarget::LxApp(path) => path.as_path(),
        RunnerDevTarget::Web(_) => session_root.as_path(),
    };
    let mut server = server::start_server_fixed_with_roots(
        &session_root,
        content_root,
        "127.0.0.1",
        platform_name,
        runner_env,
        stop_requested.clone(),
        None,
    )?;
    let ws_url = server.ws_url();
    let session = server.session().clone();

    let run_result = (|| -> Result<()> {
        if let Some(sample) = &mut preview {
            server.set_runner_source(sample.source.take())?;
            // The default phone would show only the first section in a screenshot.
            let device = "LINGXIA_RUNNER_DEVICE";
            if env::var_os(device).is_none() && !launch_env.iter().any(|(name, _)| name == device) {
                launch_env.push((device.into(), "desktop-1280".into()));
            }
        }
        // What the Runner loads: this session's build, or a built bundle as it is.
        let mut runnable = None;
        if let RunnerDevTarget::LxApp(lxapp_path) = &target {
            if crate::lxapp::is_built_bundle_dir(lxapp_path) {
                if preview.is_none() {
                    println!(
                        "{}",
                        "Step 1/2: Built lxapp bundle detected — build skipped.".bold()
                    );
                }
                runnable = Some(lxapp_path.clone());
            } else {
                println!("{}", "Step 1/2: Building lxapp...".bold());
                let build_options = crate::lxapp::BuildOptions::cli(
                    options.release,
                    false,
                    options.progress.as_deref(),
                )?;
                let built = server.build_dir(&super::lxapp_watch::read_app_id(lxapp_path)?);
                crate::lxapp::build_in_dir_for_dev(lxapp_path, build_options, Some(&built))?;
                runnable = Some(built);
            }
        }

        let content = match &target {
            RunnerDevTarget::LxApp(path) => {
                lingxia_control_protocol::dev_session::broker::SessionContent::LxApp {
                    path: log_store::canonical_project_root(path),
                }
            }
            RunnerDevTarget::Web(url) => {
                lingxia_control_protocol::dev_session::broker::SessionContent::Browser {
                    url: url.clone(),
                }
            }
        };
        let _session_registration = log_store::register_session_with_content(
            &session_root,
            &session,
            platform_name,
            &ws_url,
            content,
        )?;

        if preview.is_none() {
            println!();
            println!("{}", "Step 2/2: Launching Runner...".bold());
        }
        // The websocket can connect after the first page has drawn.
        if let RunnerDevTarget::LxApp(path) = &target
            && let Some((file, theme)) = server.runner_theme()?
        {
            if let Some(line) = crate::theme::replacement_note(path, &file) {
                eprintln!("{line}");
            }
            std::fs::create_dir_all(&runner_slot.dir)?;
            crate::theme::place_fonts(&runner_slot.dir, &theme.fonts)?;
            let path = runner_slot.dir.join("host-theme.json");
            std::fs::write(&path, serde_json::to_vec(&theme)?)?;
            launch_env.push((
                "LINGXIA_RUNNER_THEME".to_owned(),
                path.to_string_lossy().into_owned(),
            ));
        }
        // Windows already puts --state-root inside the temporary project.
        let mut instances = Vec::new();
        if preview.is_some() && runner_host == LxAppRunnerHost::MacOs {
            for root in [dirs::data_dir(), dirs::cache_dir()] {
                instances.push(preview_instance(
                    &root.context("missing Runner data directory")?,
                    &runner_slot.data_instance,
                )?);
            }
        }
        let mut runner = match (&runner_host, &target) {
            (LxAppRunnerHost::MacOs, RunnerDevTarget::LxApp(path)) => launch_runner_for_lxapp(
                path,
                runnable.as_deref().unwrap_or(path),
                &runner_slot,
                &ws_url,
                runner_env,
                &launch_env,
            )?,
            (LxAppRunnerHost::Windows, RunnerDevTarget::LxApp(path)) => {
                launch_windows_runner_for_lxapp(
                    path,
                    runnable.as_deref().unwrap_or(path),
                    &session_root,
                    &runner_slot,
                    &ws_url,
                    runner_env,
                    &launch_env,
                    &stop_requested,
                )?
            }
            (LxAppRunnerHost::MacOs, RunnerDevTarget::Web(url)) => launch_runner_for_web(
                &runner_slot,
                url,
                &ws_url,
                options.headless,
                runner_env,
                &launch_env,
            )?,
            (LxAppRunnerHost::Windows, RunnerDevTarget::Web(url)) => launch_windows_runner_for_web(
                &session_root,
                &runner_slot,
                url,
                &ws_url,
                options.headless,
                runner_env,
                &launch_env,
                &stop_requested,
            )?,
        };

        if preview.is_none() {
            print_dev_banner("LxApp Runner", "Ctrl+C or close Runner", &[]);
        }
        if matches!(&target, RunnerDevTarget::LxApp(_)) {
            server.watch_lxapps(options.release);
        }

        if let Some(sample) = preview {
            let result = sample.drive(
                || Ok(!stop_requested.load(Ordering::Acquire) && runner.try_wait()?.is_none()),
                || server.runtime_connected(),
                |method, params| server.request(method, params),
            );
            runner.finish_preview()?;
            for instance in instances {
                instance.close()?;
            }
            return result;
        }
        wait_for_runner_or_interrupt(&mut runner, stop_requested)?;
        Ok(())
    })();

    let stop_result = server.stop();
    match (run_result, stop_result) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(err), Ok(())) => Err(err),
        (Ok(()), Err(err)) => Err(err),
        (Err(run_err), Err(stop_err)) => {
            eprintln!("Also failed to stop dev server: {stop_err:#}");
            Err(run_err)
        }
    }
}

fn preview_instance(root: &Path, instance: &str) -> Result<tempfile::TempDir> {
    let parent = root.join("app.lingxia.runner/instances");
    fs::create_dir_all(&parent)?;
    // Claim exactly the name passed to the Runner. Never adopt an existing directory.
    Ok(tempfile::Builder::new()
        .prefix(instance)
        .rand_bytes(0)
        .tempdir_in(parent)?)
}

pub(super) fn is_standalone_lxapp_project(project_root: &Path) -> bool {
    project_root.join("lxapp.json").exists() && !has_host_config(project_root)
}

pub(super) fn is_standalone_lxplugin_project(project_root: &Path) -> bool {
    project_root.join("lxplugin.json").exists()
        && !project_root.join("lxapp.json").exists()
        && !has_host_config(project_root)
}

/// Local desktop host that runs the standalone-lxapp dev Runner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LxAppRunnerHost {
    MacOs,
    Windows,
}

impl LxAppRunnerHost {
    fn detect() -> Result<Self> {
        if cfg!(target_os = "macos") {
            Ok(Self::MacOs)
        } else if cfg!(target_os = "windows") {
            Ok(Self::Windows)
        } else {
            Err(anyhow!(
                "`lingxia dev` for a standalone lxapp project requires macOS or Windows."
            ))
        }
    }

    fn platform_type(self) -> PlatformType {
        match self {
            Self::MacOs => PlatformType::MacOs,
            Self::Windows => PlatformType::Windows,
        }
    }

    fn display_name(self) -> &'static str {
        match self {
            Self::MacOs => "macOS",
            Self::Windows => "Windows",
        }
    }
}

fn ensure_valid_lxapp_dir(path: &Path) -> Result<()> {
    if path.join("lxapp.json").exists() || path.join("dist").join("lxapp.json").exists() {
        return Ok(());
    }
    Err(anyhow!(
        "lxapp.json not found in {} or {}/dist",
        path.display(),
        path.display()
    ))
}

/// `runnable` is the built lxapp the Runner loads; `lxapp_path` locates its host.
fn launch_runner_for_lxapp(
    lxapp_path: &Path,
    runnable: &Path,
    slot: &RunnerSlot,
    ws_url: &str,
    runner_env: crate::config::AppEnv,
    launch_env: &[(String, String)],
) -> Result<RunnerProcess> {
    platform::apple::ensure_macos()?;
    ensure_valid_lxapp_dir(lxapp_path)?;
    // This CLI's own Runner build: fetched for a release CLI (end users install
    // only the CLI; this self-heals the first `lingxia dev`), refused if stale.
    crate::runner_cache::ensure_matching_runner()?;
    let app_path = installed_runner_app_path()?;
    ensure_runner_matches_cli(&app_path)?;

    let pid_file = slot.claim()?;

    let executable_path = app_path
        .join("Contents")
        .join("MacOS")
        .join(RUNNER_EXECUTABLE_NAME);
    if !executable_path.exists() {
        return Err(anyhow!(
            "Runner executable not found in installed app bundle: {}",
            executable_path.display()
        ));
    }

    let mut command = Command::new(&executable_path);
    command.envs(launch_env.iter().cloned());
    command.env(RUNNER_MARKER_ENV, "1");
    command.env(RUNNER_LXAPP_PATH_ENV, runnable);
    command.env(RUNNER_DEV_WS_URL_ENV, ws_url);
    command.env(RUNNER_ENV_ENV, runner_env.as_str());
    command.env(RUNNER_PID_FILE_ENV, &pid_file);
    command.env(RUNNER_INSTANCE_ENV, &slot.data_instance);
    // A `--background` session keeps the user's front app.
    if env::var_os(BACKGROUND_CHILD_ENV).is_some() {
        command.env(LAUNCH_INACTIVE_ENV, "1");
    }
    match read_lxapp_app_id(runnable)
        .ok()
        .and_then(|app_id| host_home_app_id(lxapp_path, &app_id))
    {
        Some(app_id) => {
            command.env(RUNNER_HOST_HOME_ENV, app_id);
            note_host_home();
        }
        None => {
            command.env_remove(RUNNER_HOST_HOME_ENV);
        }
    }
    command.stdin(Stdio::null());
    command.stdout(Stdio::null());
    command.stderr(Stdio::null());

    let child = command.spawn().with_context(|| {
        format!(
            "Failed to launch installed Runner executable: {}",
            executable_path.display()
        )
    })?;

    println!(
        "{} Launched {}{}",
        "[runner]".cyan(),
        app_path.display(),
        profile_note(&app_path)
    );
    Ok(RunnerProcess::MacOsApp {
        child,
        pid_file,
        seen_running: false,
        handoff_deadline: std::time::Instant::now() + Duration::from_secs(5),
    })
}

fn launch_runner_for_web(
    slot: &RunnerSlot,
    url: &str,
    ws_url: &str,
    headless: bool,
    runner_env: crate::config::AppEnv,
    launch_env: &[(String, String)],
) -> Result<RunnerProcess> {
    platform::apple::ensure_macos()?;
    crate::runner_cache::ensure_matching_runner()?;
    let app_path = installed_runner_app_path()?;
    ensure_runner_matches_cli(&app_path)?;
    let pid_file = slot.claim()?;
    let executable_path = app_path
        .join("Contents")
        .join("MacOS")
        .join(RUNNER_EXECUTABLE_NAME);
    if !executable_path.exists() {
        return Err(anyhow!(
            "Runner executable not found in installed app bundle: {}",
            executable_path.display()
        ));
    }

    let mut command = Command::new(&executable_path);
    command.envs(launch_env.iter().cloned());
    command.env(RUNNER_MARKER_ENV, "1");
    command.env(RUNNER_WEB_URL_ENV, url);
    command.env(RUNNER_DEV_WS_URL_ENV, ws_url);
    command.env(RUNNER_ENV_ENV, runner_env.as_str());
    command.env(RUNNER_PID_FILE_ENV, &pid_file);
    command.env(RUNNER_INSTANCE_ENV, &slot.data_instance);
    // A `--background` session keeps the user's front app.
    if env::var_os(BACKGROUND_CHILD_ENV).is_some() {
        command.env(LAUNCH_INACTIVE_ENV, "1");
    }
    if headless {
        command.env(RUNNER_HEADLESS_ENV, "1");
    }
    command.stdin(Stdio::null());
    command.stdout(Stdio::null());
    command.stderr(Stdio::null());

    let child = command.spawn().with_context(|| {
        format!(
            "Failed to launch installed Runner executable: {}",
            executable_path.display()
        )
    })?;
    println!(
        "{} Launched {}{}",
        "[runner]".cyan(),
        app_path.display(),
        profile_note(&app_path)
    );
    Ok(RunnerProcess::MacOsApp {
        child,
        pid_file,
        seen_running: false,
        handoff_deadline: std::time::Instant::now() + Duration::from_secs(5),
    })
}

/// Identity of the lxapp the Windows runner hosts, read from the built
/// bundle it loads (its `dist/lxapp.json` when it has one, else its `lxapp.json`).
struct WindowsRunnerLxAppIdentity {
    app_id: String,
    version: String,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct WindowsRunnerResourceLxAppPath {
    app_id: String,
    path: String,
}

fn lxapp_manifest_path(lxapp_path: &Path) -> PathBuf {
    let dist_manifest = lxapp_path.join("dist").join("lxapp.json");
    if dist_manifest.exists() {
        dist_manifest
    } else {
        lxapp_path.join("lxapp.json")
    }
}

fn read_lxapp_app_id(lxapp_path: &Path) -> Result<String> {
    let manifest_path = lxapp_manifest_path(lxapp_path);
    let content = std::fs::read_to_string(&manifest_path)
        .with_context(|| format!("Failed to read {}", manifest_path.display()))?;
    let manifest: serde_json::Value = serde_json::from_str(&content)
        .with_context(|| format!("Invalid JSON in {}", manifest_path.display()))?;
    manifest_string_field(&manifest, &manifest_path, "appId")
}

fn manifest_string_field(
    manifest: &serde_json::Value,
    manifest_path: &Path,
    name: &str,
) -> Result<String> {
    manifest
        .get(name)
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .ok_or_else(|| anyhow!("Missing or empty \"{name}\" in {}", manifest_path.display()))
}

pub(crate) fn runner_theme(path: &Path) -> Result<Option<(PathBuf, crate::theme::LoadedTheme)>> {
    match super::host_theme::HostSource::resolve(path)? {
        Some(source) => source.load(),
        None => Ok(None),
    }
}

pub(super) fn host_root_of(lxapp_path: &Path) -> Option<PathBuf> {
    // Resolved first: a target such as `..` has no meaningful parent.
    let lxapp_path = PathBuf::from(log_store::canonical_project_root(lxapp_path));
    lxapp_path
        .ancestors()
        .skip(1)
        .find(|root| root.join(crate::config::HOST_CONFIG_FILE).is_file())
        .map(Path::to_path_buf)
}

/// `app_id` when it is the enclosing host's `controlAppId`. Only chrome depends
/// on it, so an unreadable host config counts as "not the control lxapp".
fn host_home_app_id(lxapp_path: &Path, app_id: &str) -> Option<String> {
    let config = LingXiaConfig::load(&host_root_of(lxapp_path)?).ok()?;
    let home = config.app.as_ref()?.home_app_id.as_deref()?.trim();
    (home == app_id).then(|| app_id.to_string())
}

fn note_host_home() {
    println!(
        "{} Home lxapp of the enclosing host: no capsule on it",
        "[runner]".cyan()
    );
}

fn read_windows_runner_lxapp_identity(lxapp_path: &Path) -> Result<WindowsRunnerLxAppIdentity> {
    let manifest_path = lxapp_manifest_path(lxapp_path);
    let content = std::fs::read_to_string(&manifest_path)
        .with_context(|| format!("Failed to read {}", manifest_path.display()))?;
    let manifest: serde_json::Value = serde_json::from_str(&content)
        .with_context(|| format!("Invalid JSON in {}", manifest_path.display()))?;
    Ok(WindowsRunnerLxAppIdentity {
        app_id: manifest_string_field(&manifest, &manifest_path, "appId")?,
        version: manifest_string_field(&manifest, &manifest_path, "version")?,
    })
}

/// Prepares the Windows runner's host asset directory, `<slot>/windows-assets` (one per project
/// and instance, so two instances never clear each other's): an `app.json` with the lxapp as home
/// app and the embedded `bridge-runtime.js`. The lxapp bundle itself is not
/// copied — the runner serves it live from the session's build via
/// `LINGXIA_LXAPP_PATH` (same dev bundle source as the macOS Runner).
fn prepare_windows_runner_assets(
    runner_dir: &Path,
    identity: &WindowsRunnerLxAppIdentity,
    ws_url: &str,
    runner_env: crate::config::AppEnv,
) -> Result<PathBuf> {
    let assets_dir = runner_dir.join("windows-assets");
    if assets_dir.exists() {
        std::fs::remove_dir_all(&assets_dir)
            .with_context(|| format!("Failed to clear {}", assets_dir.display()))?;
    }
    std::fs::create_dir_all(&assets_dir)
        .with_context(|| format!("Failed to create {}", assets_dir.display()))?;

    // Per-lxapp identity: the window title / About dialog name which app this
    // runner hosts, and the windowsAppId becomes the process's taskbar
    // AppUserModelID — so two runners (different projects) show as two separate
    // taskbar apps instead of grouping under the shared runner executable.
    let app_json = serde_json::json!({
        "productName": format!("{} - {RUNNER_WINDOWS_PRODUCT_NAME}", identity.app_id),
        "productVersion": REQUIRED_RUNNER_VERSION,
        "env": runner_env.as_str(),
        "windowsAppId": format!("{RUNNER_WINDOWS_APP_ID}.{}", identity.app_id),
        "homeAppId": identity.app_id,
        "homeAppVersion": identity.version,
        "devWsUrl": ws_url,
    });
    let app_json_path = assets_dir.join("app.json");
    std::fs::write(&app_json_path, serde_json::to_vec_pretty(&app_json)?)
        .with_context(|| format!("Failed to write {}", app_json_path.display()))?;

    let ui_json = windows_runner_ui_json(identity);
    let ui_json_path = assets_dir.join("ui.json");
    std::fs::write(&ui_json_path, serde_json::to_vec_pretty(&ui_json)?)
        .with_context(|| format!("Failed to write {}", ui_json_path.display()))?;

    stage_windows_runner_common_assets(&assets_dir)?;

    Ok(assets_dir)
}

fn stage_windows_runner_common_assets(assets_dir: &Path) -> Result<()> {
    let runtime = crate::runtime::embedded_runtime();
    let runtime_path = assets_dir.join("bridge-runtime.js");
    std::fs::write(&runtime_path, runtime.bytes)
        .with_context(|| format!("Failed to write {}", runtime_path.display()))?;

    // Runner window/taskbar icon: the macOS Runner artwork, embedded in the CLI
    // so published builds don't depend on the repo's Apple asset catalog.
    // `lingxia-windows-sdk` picks `<assets>/AppIcon.png` up automatically.
    let icon_path = assets_dir.join("AppIcon.png");
    std::fs::write(
        &icon_path,
        include_bytes!("../../../assets/runner-icon.png"),
    )
    .with_context(|| format!("Failed to write {}", icon_path.display()))?;
    // The shell's default sidebar icon (lxapp rows / browser tabs with no
    // icon of their own) loads from `<assets>/icons/lingxia.png`; stage the
    // same mark there so the dev runner has the fallback too.
    let icons_dir = assets_dir.join("icons");
    std::fs::create_dir_all(&icons_dir)
        .with_context(|| format!("Failed to create {}", icons_dir.display()))?;
    let default_icon_path = icons_dir.join("lingxia.png");
    std::fs::write(
        &default_icon_path,
        include_bytes!("../../../assets/runner-icon.png"),
    )
    .with_context(|| format!("Failed to write {}", default_icon_path.display()))?;
    prepare_windows_design_icon_assets(assets_dir)?;

    Ok(())
}

fn prepare_windows_runner_web_assets(
    runner_dir: &Path,
    slot_app_id: &str,
    ws_url: &str,
    runner_env: crate::config::AppEnv,
) -> Result<PathBuf> {
    let assets_dir = runner_dir.join("windows-assets");
    if assets_dir.exists() {
        std::fs::remove_dir_all(&assets_dir)
            .with_context(|| format!("Failed to clear {}", assets_dir.display()))?;
    }
    std::fs::create_dir_all(&assets_dir)
        .with_context(|| format!("Failed to create {}", assets_dir.display()))?;
    let app_json = serde_json::json!({
        "productName": RUNNER_WINDOWS_PRODUCT_NAME,
        "productVersion": REQUIRED_RUNNER_VERSION,
        "env": runner_env.as_str(),
        "windowsAppId": format!("{RUNNER_WINDOWS_APP_ID}.{}", slot_app_id),
        "devWsUrl": ws_url,
    });
    let app_json_path = assets_dir.join("app.json");
    std::fs::write(&app_json_path, serde_json::to_vec_pretty(&app_json)?)
        .with_context(|| format!("Failed to write {}", app_json_path.display()))?;
    stage_windows_runner_common_assets(&assets_dir)?;
    Ok(assets_dir)
}

fn windows_runner_ui_json(identity: &WindowsRunnerLxAppIdentity) -> serde_json::Value {
    serde_json::json!({
        "launch": {
            "initialSurface": identity.app_id,
            "openOnLaunch": true
        },
        "surfaces": [{
            "id": identity.app_id,
            "role": "main",
            "content": {
                "kind": "lxapp",
                "appId": identity.app_id
            }
        }],
        "activators": []
    })
}

fn installed_windows_runner_exe_path() -> Result<PathBuf> {
    let runner_dir = crate::state_root::lingxia_state_dir()?
        .join("runner")
        .join(REQUIRED_RUNNER_VERSION);
    let exe_path = runner_dir.join(format!("{RUNNER_WINDOWS_BIN_NAME}.exe"));
    if !exe_path.exists() {
        return Err(anyhow!(
            "Windows LingXia Runner {} is not installed at {}.\n\
             Install it with:\n  lingxia upgrade",
            REQUIRED_RUNNER_VERSION,
            exe_path.display()
        ));
    }
    Ok(exe_path)
}

/// Windows counterpart of `launch_runner_for_lxapp`: prepares the runner
/// asset layout and spawns the installed runner against the dev server.
/// Launch contract: `--asset-dir` (host assets), `LINGXIA_LXAPP_PATH`
/// (live lxapp bundle), and `LINGXIA_DEV_WS_URL` (devtool bridge).
/// Host identity is generated into `app.json`.
#[allow(clippy::too_many_arguments)]
fn launch_windows_runner_for_lxapp(
    lxapp_path: &Path,
    runnable: &Path,
    session_root: &Path,
    slot: &RunnerSlot,
    ws_url: &str,
    runner_env: crate::config::AppEnv,
    launch_env: &[(String, String)],
    stop_requested: &AtomicBool,
) -> Result<RunnerProcess> {
    platform::host_support::ensure_supported_host(&PlatformType::Windows)?;
    ensure_valid_lxapp_dir(lxapp_path)?;
    // This CLI's own Runner build (fetched for a release CLI, refused if stale).
    crate::runner_cache::ensure_matching_runner()?;
    let identity = read_windows_runner_lxapp_identity(runnable)?;
    let assets_dir = prepare_windows_runner_assets(&slot.dir, &identity, ws_url, runner_env)?;
    let resource_lxapp_paths = windows_runner_resource_lxapp_paths(lxapp_path, &identity)?;
    let exe_path = installed_windows_runner_exe_path()?;
    terminate_existing_windows_runner_processes(&exe_path, ws_url)?;
    let host_home = host_home_app_id(lxapp_path, &identity.app_id);
    if host_home.is_some() {
        note_host_home();
    }
    let launch_args = windows_runner_launch_args(
        runnable,
        &assets_dir,
        &slot.dir.join("state"),
        ws_url,
        runner_env,
        &resource_lxapp_paths,
        host_home.as_deref(),
    )?;

    // Only the Windows spawn paths use these.
    #[cfg(not(target_os = "windows"))]
    let _ = (session_root, stop_requested);
    #[cfg(target_os = "windows")]
    let child = if windows_interactive::is_ssh_session() {
        let launch = windows_interactive::launch_runner(
            &exe_path,
            session_root,
            &launch_args,
            launch_env,
            &slot.dir,
            stop_requested,
        )?;
        println!(
            "{} Bootstrapped Runner in the interactive Windows desktop",
            "[runner]".cyan()
        );
        RunnerProcess::WindowsShell(WindowsShellRunnerProcess { launch })
    } else {
        shell_execute_windows_runner(&exe_path, session_root, &launch_args, launch_env)?
    };

    #[cfg(not(target_os = "windows"))]
    let child = {
        let mut command = Command::new(&exe_path);
        command.envs(launch_env.iter().cloned());
        command.env(RUNNER_MARKER_ENV, "1");
        command.args(&launch_args);
        command.stdin(Stdio::null());
        command.stdout(Stdio::inherit());
        command.stderr(Stdio::inherit());

        RunnerProcess::Child(command.spawn().with_context(|| {
            format!(
                "Failed to launch Windows Runner executable: {}",
                exe_path.display()
            )
        })?)
    };

    println!(
        "{} Launched {}{}",
        "[runner]".cyan(),
        exe_path.display(),
        profile_note(&exe_path)
    );
    Ok(child)
}

#[allow(clippy::too_many_arguments)]
fn launch_windows_runner_for_web(
    session_root: &Path,
    slot: &RunnerSlot,
    url: &str,
    ws_url: &str,
    headless: bool,
    runner_env: crate::config::AppEnv,
    launch_env: &[(String, String)],
    stop_requested: &AtomicBool,
) -> Result<RunnerProcess> {
    platform::host_support::ensure_supported_host(&PlatformType::Windows)?;
    crate::runner_cache::ensure_matching_runner()?;
    let assets_dir =
        prepare_windows_runner_web_assets(&slot.dir, &slot.data_instance, ws_url, runner_env)?;
    let exe_path = installed_windows_runner_exe_path()?;
    terminate_existing_windows_runner_processes(&exe_path, ws_url)?;
    let state_root = slot.dir.join("state");
    let launch_args =
        windows_web_runner_launch_args(url, &state_root, ws_url, &assets_dir, headless, runner_env);

    #[cfg(not(target_os = "windows"))]
    let _ = (session_root, stop_requested);
    #[cfg(target_os = "windows")]
    let child = if headless {
        spawn_windows_runner_headless(&exe_path, session_root, &launch_args, launch_env)?
    } else if windows_interactive::is_ssh_session() {
        let launch = windows_interactive::launch_runner(
            &exe_path,
            session_root,
            &launch_args,
            launch_env,
            &slot.dir,
            stop_requested,
        )?;
        RunnerProcess::WindowsShell(WindowsShellRunnerProcess { launch })
    } else {
        shell_execute_windows_runner(&exe_path, session_root, &launch_args, launch_env)?
    };

    #[cfg(not(target_os = "windows"))]
    let child = {
        let mut command = Command::new(&exe_path);
        command.envs(launch_env.iter().cloned());
        command.env(RUNNER_MARKER_ENV, "1");
        command.args(&launch_args);
        command.stdin(Stdio::null());
        command.stdout(Stdio::inherit());
        command.stderr(Stdio::inherit());
        RunnerProcess::Child(command.spawn().with_context(|| {
            format!(
                "Failed to launch Windows Runner executable: {}",
                exe_path.display()
            )
        })?)
    };
    println!(
        "{} Launched {}{}",
        "[runner]".cyan(),
        exe_path.display(),
        profile_note(&exe_path)
    );
    Ok(child)
}

fn windows_web_runner_launch_args(
    url: &str,
    state_root: &Path,
    ws_url: &str,
    assets_dir: &Path,
    headless: bool,
    runner_env: crate::config::AppEnv,
) -> Vec<String> {
    let mut launch_args = vec![
        "--web-url".to_string(),
        url.to_string(),
        "--state-root".to_string(),
        state_root.display().to_string(),
        "--dev-ws-url".to_string(),
        ws_url.to_string(),
        "--runner-env".to_string(),
        runner_env.as_str().to_string(),
        "--asset-dir".to_string(),
        assets_dir.display().to_string(),
    ];
    if headless {
        launch_args.extend([RUNNER_HEADLESS_ARG.to_string(), "1".to_string()]);
    }
    launch_args
}

fn windows_runner_launch_args(
    lxapp_path: &Path,
    assets_dir: &Path,
    state_root: &Path,
    ws_url: &str,
    runner_env: crate::config::AppEnv,
    resource_lxapp_paths: &[WindowsRunnerResourceLxAppPath],
    host_home_app_id: Option<&str>,
) -> Result<Vec<String>> {
    let mut args = vec![
        "--lxapp-path".to_string(),
        lxapp_path.display().to_string(),
        "--dev-ws-url".to_string(),
        ws_url.to_string(),
        "--runner-env".to_string(),
        runner_env.as_str().to_string(),
        "--asset-dir".to_string(),
        assets_dir.display().to_string(),
        "--state-root".to_string(),
        state_root.display().to_string(),
    ];
    if !resource_lxapp_paths.is_empty() {
        args.push("--resource-lxapp-paths".to_string());
        args.push(serde_json::to_string(resource_lxapp_paths)?);
    }
    if let Some(app_id) = host_home_app_id {
        args.push(RUNNER_HOST_HOME_ARG.to_string());
        args.push(app_id.to_string());
    }
    Ok(args)
}

/// Server saved by `lingxia account login lingxia` for `env`.
fn account_lingxia_server(env: crate::config::AppEnv) -> Option<String> {
    crate::cli_config::CliConfig::load()
        .ok()
        .and_then(|config| config.publish)
        .and_then(|publish| publish.lingxia_server_for(env).map(str::to_string))
}

fn windows_runner_resource_lxapp_paths(
    lxapp_path: &Path,
    identity: &WindowsRunnerLxAppIdentity,
) -> Result<Vec<WindowsRunnerResourceLxAppPath>> {
    let Some(host_root) = host_root_of(lxapp_path) else {
        return Ok(Vec::new());
    };
    let config = LingXiaConfig::load(&host_root)?;
    let Some(resources) = config.resources.as_ref() else {
        return Ok(Vec::new());
    };

    let mut paths = Vec::new();
    for bundle in &resources.bundles {
        if bundle.app_id == identity.app_id {
            continue;
        }
        let Some(path) = bundle
            .path
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            continue;
        };
        let bundle_root = host_root.join(path);
        let runnable = resolve_windows_runner_resource_lxapp_path(&bundle_root);
        if !runnable.join("lxapp.json").is_file() {
            continue;
        }
        paths.push(WindowsRunnerResourceLxAppPath {
            app_id: bundle.app_id.clone(),
            path: runnable.display().to_string(),
        });
    }
    Ok(paths)
}

fn resolve_windows_runner_resource_lxapp_path(bundle_root: &Path) -> PathBuf {
    let dist = bundle_root.join("dist");
    if dist.join("lxapp.json").is_file() {
        dist
    } else {
        bundle_root.to_path_buf()
    }
}

enum RunnerProcess {
    Child(Child),
    /// The macOS Runner: `child` is the executable we spawned, but it may re-exec
    /// itself through LaunchServices and exit 0 while the real app keeps running
    /// under a separate pid. Liveness is therefore tracked by the Runner's own
    /// `pid_file` (which it writes on startup), not by the child handle — and
    /// per-file so one project's Runner is distinguished from another's.
    MacOsApp {
        child: Child,
        pid_file: PathBuf,
        /// Set once we've observed a live Runner, so the initial hand-off window
        /// (child exited, pid-file not yet written) isn't mistaken for exit.
        seen_running: bool,
        handoff_deadline: std::time::Instant,
    },
    #[cfg(target_os = "windows")]
    WindowsShell(WindowsShellRunnerProcess),
}

struct RunnerExitStatus {
    success: bool,
    code: Option<i32>,
}

impl RunnerProcess {
    fn try_wait(&mut self) -> Result<Option<RunnerExitStatus>> {
        match self {
            RunnerProcess::Child(child) => child
                .try_wait()
                .context("Failed to poll LingXia Runner")
                .map(|status| {
                    status.map(|status| RunnerExitStatus {
                        success: status.success(),
                        code: status.code(),
                    })
                }),
            RunnerProcess::MacOsApp {
                child,
                pid_file,
                seen_running,
                handoff_deadline,
            } => {
                match child.try_wait().context("Failed to poll LingXia Runner")? {
                    // A non-zero exit is a genuine launch/runtime failure.
                    Some(status) if !status.success() => Ok(Some(RunnerExitStatus {
                        success: false,
                        code: status.code(),
                    })),
                    // Child exited 0 (either a clean quit or a LaunchServices
                    // hand-off) — the real Runner's liveness is its pid-file.
                    Some(_) => {
                        if runner_process_running(pid_file) {
                            *seen_running = true;
                            record_runner_start(pid_file);
                            Ok(None)
                        } else if *seen_running {
                            Ok(Some(RunnerExitStatus {
                                success: true,
                                code: Some(0),
                            }))
                        } else if std::time::Instant::now() >= *handoff_deadline {
                            Ok(Some(RunnerExitStatus {
                                success: false,
                                code: None,
                            }))
                        } else {
                            // Hand-off may still be in flight; keep waiting.
                            Ok(None)
                        }
                    }
                    // Child still running == Runner running (no hand-off yet).
                    None => {
                        *seen_running = true;
                        record_runner_start(pid_file);
                        Ok(None)
                    }
                }
            }
            #[cfg(target_os = "windows")]
            RunnerProcess::WindowsShell(process) => process.try_wait(),
        }
    }

    fn finish_preview(&mut self) -> Result<()> {
        if self.try_wait()?.is_some() {
            return Ok(());
        }
        // A LaunchServices handoff can leave a second process after the child exits.
        let handed_off = match self {
            Self::MacOsApp {
                pid_file, child, ..
            } => runner_pid_to_end(pid_file, true).filter(|pid| *pid as u32 != child.id()),
            _ => None,
        };
        if let Err(error) = self.terminate()
            && self.try_wait()?.is_none()
        {
            return Err(error);
        }
        while handed_off.is_some_and(pid_alive) || self.try_wait()?.is_none() {
            thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }

    fn terminate(&mut self) -> Result<()> {
        match self {
            RunnerProcess::Child(child) => terminate_child(child, "LingXia Runner"),
            RunnerProcess::MacOsApp {
                child, pid_file, ..
            } => {
                let _ = terminate_child(child, "LingXia Runner");
                // This session launched it, so a pid not yet recorded is still its Runner.
                terminate_runner_from_pid_file(pid_file, true);
                Ok(())
            }
            #[cfg(target_os = "windows")]
            RunnerProcess::WindowsShell(process) => process.terminate(),
        }
    }
}

#[cfg(target_os = "windows")]
fn spawn_windows_runner_headless(
    exe_path: &Path,
    working_dir: &Path,
    launch_args: &[String],
    launch_env: &[(String, String)],
) -> Result<RunnerProcess> {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new(exe_path);
    command
        .current_dir(working_dir)
        .envs(launch_env.iter().cloned())
        .env(RUNNER_MARKER_ENV, "1")
        .args(launch_args)
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .creation_flags(CREATE_NO_WINDOW);
    Ok(RunnerProcess::Child(command.spawn().with_context(
        || {
            format!(
                "Failed to launch headless Windows Runner executable: {}",
                exe_path.display()
            )
        },
    )?))
}

#[cfg(target_os = "windows")]
struct WindowsShellRunnerProcess {
    launch: windows_interactive::InteractiveLaunch,
}

#[cfg(target_os = "windows")]
impl WindowsShellRunnerProcess {
    fn try_wait(&self) -> Result<Option<RunnerExitStatus>> {
        Ok(self.launch.exit_code()?.map(|code| RunnerExitStatus {
            success: code == 0,
            code: Some(code as i32),
        }))
    }

    fn terminate(&mut self) -> Result<()> {
        self.launch.terminate("LingXia Runner")
    }
}

#[cfg(target_os = "windows")]
fn shell_execute_windows_runner(
    exe_path: &Path,
    lxapp_path: &Path,
    launch_args: &[String],
    launch_env: &[(String, String)],
) -> Result<RunnerProcess> {
    use ::windows::Win32::Foundation::HANDLE;
    use ::windows::Win32::System::Threading::GetProcessId;
    use ::windows::Win32::UI::Shell::{
        SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use ::windows::Win32::UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, SW_SHOWNOACTIVATE, SW_SHOWNORMAL,
    };
    use ::windows::core::PCWSTR;
    use std::mem::size_of;

    // ShellExecuteExW gives the child our environment block (no per-child env
    // param), so stamp the Runner's variables on this process.
    for (name, value) in launch_env {
        // SAFETY: Windows guards the environment of a process against concurrent use.
        unsafe { std::env::set_var(name, value) };
    }
    // SAFETY: as above.
    unsafe { std::env::set_var(RUNNER_MARKER_ENV, "1") };
    let inactive = launches_inactive();
    if inactive {
        // SAFETY: as above.
        unsafe { std::env::set_var(LAUNCH_INACTIVE_ENV, "1") };
    }

    let params = launch_args
        .iter()
        .map(|arg| quote_windows_arg(arg))
        .collect::<Vec<_>>()
        .join(" ");

    let file = wide_null(&exe_path.display().to_string());
    let parameters = wide_null(&params);
    let directory = wide_null(
        &lxapp_path
            .canonicalize()
            .unwrap_or_else(|_| lxapp_path.to_path_buf())
            .display()
            .to_string(),
    );

    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        lpDirectory: PCWSTR(directory.as_ptr()),
        nShow: if inactive {
            SW_SHOWNOACTIVATE.0
        } else {
            SW_SHOWNORMAL.0
        },
        ..Default::default()
    };

    unsafe { ShellExecuteExW(&mut info) }.with_context(|| {
        format!(
            "Failed to launch Windows Runner executable: {}",
            exe_path.display()
        )
    })?;
    if info.hProcess == HANDLE::default() {
        return Err(anyhow!(
            "Windows Runner launch did not return a process handle"
        ));
    }
    let runner_pid = unsafe { GetProcessId(info.hProcess) };
    if runner_pid != 0 && !inactive {
        unsafe {
            let _ = AllowSetForegroundWindow(runner_pid);
        }
    }

    Ok(RunnerProcess::WindowsShell(WindowsShellRunnerProcess {
        launch: windows_interactive::InteractiveLaunch::from_handle(info.hProcess),
    }))
}

#[cfg(target_os = "windows")]
fn terminate_existing_windows_runner_processes(exe_path: &Path, dev_ws_url: &str) -> Result<()> {
    use sysinfo::{ProcessRefreshKind, UpdateKind};

    let mut system = System::new()?;
    // The default process refresh leaves `cmd()` empty; ask for it explicitly —
    // matching on the command line is what scopes the kill to this session.
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::Always)
            .with_cmd(UpdateKind::Always),
    );

    let mut pids = Vec::new();
    for process in system.processes().values() {
        let Some(process_exe) = process.exe() else {
            continue;
        };
        if !process_executable_matches(process_exe, exe_path) {
            continue;
        }
        // Reclaim only a stale runner of THIS dev session — one launched with the
        // same `--dev-ws-url`. The ws port is deterministic per project+platform
        // (`dev_port`), so any lingering holder of this url is a previous run of
        // this same project; runners for other projects use a different url and
        // must survive so two instances can run at once.
        let owns_session = process
            .cmd()
            .iter()
            .any(|arg| arg.to_string_lossy() == dev_ws_url);
        if owns_session {
            pids.push(process.pid());
        }
    }

    for pid in pids {
        let mut system = System::new()?;
        system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
        let Some(process) = system.process(pid) else {
            continue;
        };
        let _ = process.kill();
        if !wait_for_pid_exit(pid, Duration::from_secs(3)) {
            return Err(anyhow!(
                "Failed to terminate existing LingXia Runner process {}",
                pid
            ));
        }
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn terminate_existing_windows_runner_processes(_exe_path: &Path, _dev_ws_url: &str) -> Result<()> {
    Ok(())
}

#[cfg(target_os = "windows")]
fn wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "windows")]
/// Quoted for `CreateProcess`, and so that `cmd.exe` takes its own operators in it as text.
fn quote_windows_arg(value: &str) -> String {
    if !value.is_empty()
        && !value.chars().any(|ch| {
            ch.is_whitespace() || matches!(ch, '"' | '\\' | '&' | '|' | '<' | '>' | '^' | '(' | ')')
        })
    {
        return value.to_string();
    }

    let mut quoted = String::from("\"");
    let mut backslashes = 0usize;
    for ch in value.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                quoted.push_str(&"\\".repeat(backslashes * 2 + 1));
                quoted.push('"');
                backslashes = 0;
            }
            _ => {
                quoted.push_str(&"\\".repeat(backslashes));
                backslashes = 0;
                quoted.push(ch);
            }
        }
    }
    quoted.push_str(&"\\".repeat(backslashes * 2));
    quoted.push('"');
    quoted
}

fn wait_for_runner_or_interrupt(
    runner: &mut RunnerProcess,
    stop_requested: Arc<AtomicBool>,
) -> Result<()> {
    loop {
        if stop_requested.load(Ordering::Acquire) {
            runner.terminate()?;
            println!();
            println!("{}", "Dev workflow stopped.".yellow().bold());
            return Ok(());
        }

        if let Some(status) = runner.try_wait()? {
            println!();
            println!("{}", "LingXia Runner exited.".yellow().bold());
            if !status.success {
                return Err(match status.code {
                    Some(code) => anyhow!("LingXia Runner exited with non-zero status: {code}"),
                    None => anyhow!("LingXia Runner exited with non-zero status"),
                });
            }
            return Ok(());
        }

        thread::sleep(Duration::from_millis(150));
    }
}

/// The broker instance this CLI registers under (`LINGXIA_RUNNER_INSTANCE`), file-safe.
fn broker_instance() -> Option<String> {
    env::var(RUNNER_INSTANCE_ENV)
        .ok()
        .map(|value| file_safe(value.trim()))
        .filter(|value| !value.is_empty())
}

fn file_safe(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(64)
        .collect()
}

/// One Runner per project and broker instance: its pid file, the session that launched it, and
/// its data subtree. Sessions under other instances never touch each other's slot.
struct RunnerSlot {
    /// Per-launch files of this slot's Runner (Windows assets and state).
    dir: PathBuf,
    pid_file: PathBuf,
    owner_file: PathBuf,
    data_instance: String,
}

impl RunnerSlot {
    fn new(project_root: &Path, instance: Option<String>) -> Self {
        let dev_dir = log_store::dev_dir(project_root);
        let stem = match &instance {
            Some(instance) => format!("runner-{instance}"),
            None => "runner".to_string(),
        };
        let project = runner_instance_id(project_root);
        Self {
            dir: dev_dir.join(&stem),
            pid_file: dev_dir.join(format!("{stem}.pid")),
            owner_file: dev_dir.join(format!("{stem}.owner")),
            // The user's instance is kept, after the project id, so two projects under one
            // instance still get separate data.
            data_instance: match instance {
                Some(instance) => format!("{project}-{instance}"),
                None => project,
            },
        }
    }

    /// Refuses while another live `lingxia dev` owns this slot's Runner; never ends it.
    fn refuse_if_owned(&self) -> Result<()> {
        let Some(owner) = read_owner(&self.owner_file) else {
            return Ok(());
        };
        if owner.pid == std::process::id() || !owner_alive(&owner) {
            return Ok(());
        }
        Err(anyhow!(
            "Session {} (pid {}) is running this project's Runner.\n\
             Stop it first (`lingxia dev stop`), or start this session beside it under its own \
             instance: `LINGXIA_RUNNER_INSTANCE=<name> lingxia dev …` (`lxdev --instance <name>` reaches it).",
            owner.label,
            owner.pid
        ))
    }

    /// Ends this slot's leftover Runner (its session is gone) and records this session as owner.
    fn claim(&self) -> Result<PathBuf> {
        self.refuse_if_owned()?;
        terminate_runner_from_pid_file(&self.pid_file, false);
        let owner = format!(
            "{} {} {}",
            std::process::id(),
            process_start_time(std::process::id()).unwrap_or(0),
            log_store::session_label()
        );
        if let Some(parent) = self.owner_file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&self.owner_file, owner)
            .with_context(|| format!("Failed to write {}", self.owner_file.display()))?;
        Ok(self.pid_file.clone())
    }
}

#[derive(Debug, PartialEq)]
struct RunnerOwner {
    pid: u32,
    started_at: u64,
    label: String,
}

/// Instances other than this process's whose Runner session of `project_root` is alive.
pub(super) fn other_live_instances(project_root: &Path) -> Vec<String> {
    let current = broker_instance();
    let mut found: Vec<String> = std::fs::read_dir(log_store::dev_dir(project_root))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let instance = name.strip_prefix("runner-")?.strip_suffix(".owner")?;
            (Some(instance) != current.as_deref()
                && read_owner(&entry.path()).is_some_and(|owner| owner_alive(&owner)))
            .then(|| instance.to_string())
        })
        .collect();
    found.sort();
    found
}

fn read_owner(owner_file: &Path) -> Option<RunnerOwner> {
    parse_owner(&std::fs::read_to_string(owner_file).ok()?)
}

fn parse_owner(text: &str) -> Option<RunnerOwner> {
    let mut parts = text.trim().splitn(3, ' ');
    let pid = parts.next()?.parse().ok()?;
    let started_at = parts.next()?.parse().ok()?;
    let label = parts.next().unwrap_or("").to_string();
    Some(RunnerOwner {
        pid,
        started_at,
        label,
    })
}

/// Same pid and same start time, so a reused pid does not count as the owner.
fn owner_alive(owner: &RunnerOwner) -> bool {
    process_start_time(owner.pid).is_some_and(|started| started == owner.started_at)
}

fn process_start_time(pid: u32) -> Option<u64> {
    let pid = sysinfo::Pid::from_u32(pid);
    let Ok(mut system) = sysinfo::System::new() else {
        return None;
    };
    system.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
    system
        .process(pid)
        .map(|process| process.start_time())
        .filter(|t| *t > 0)
}

/// Stable, filesystem-safe id for a project, so its Runner reuses the same
/// isolated data subtree across restarts while staying distinct from other
/// projects. `<dir name>-<hash of the canonical path>`.
fn runner_instance_id(lxapp_path: &Path) -> String {
    use std::hash::{Hash, Hasher};
    let canonical = lxapp_path
        .canonicalize()
        .unwrap_or_else(|_| lxapp_path.to_path_buf());
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    canonical.hash(&mut hasher);
    let hash = hasher.finish();
    let name = lxapp_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("lxapp");
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    format!("{slug}-{hash:x}")
}

fn read_runner_pid(pid_file: &Path) -> Option<i32> {
    std::fs::read_to_string(pid_file)
        .ok()?
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|pid| *pid > 0)
}

/// Whether `pid` is a live process (`kill(pid, 0)`, no signal delivered). The
/// pid-file scheme is only used by the macOS Runner, so the check is a no-op on
/// non-Unix targets (this file still compiles for the Windows Runner path).
fn pid_alive(pid: i32) -> bool {
    #[cfg(unix)]
    {
        unsafe { libc::kill(pid, 0) == 0 }
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        false
    }
}

/// Whether *this project's* Runner is alive, by its pid-file. Replaces the
/// name-based check, which couldn't tell one project's Runner from another's.
fn runner_process_running(pid_file: &Path) -> bool {
    read_runner_pid(pid_file).map(pid_alive).unwrap_or(false)
}

/// Where the Runner's start time is kept beside `pid_file`, so a reused pid is not taken for it.
fn runner_start_file(pid_file: &Path) -> PathBuf {
    pid_file.with_extension("start")
}

/// Records the live Runner's start time once, the first time this session sees it.
fn record_runner_start(pid_file: &Path) {
    let start_file = runner_start_file(pid_file);
    if start_file.exists() {
        return;
    }
    if let Some(started) = read_runner_pid(pid_file)
        .and_then(|pid| u32::try_from(pid).ok())
        .and_then(process_start_time)
    {
        let _ = std::fs::write(start_file, started.to_string());
    }
}

/// The pid in `pid_file` when it is still that Runner: its recorded start time matches, or,
/// with no record, `trust_unrecorded` (the session that launched it).
fn runner_pid_to_end(pid_file: &Path, trust_unrecorded: bool) -> Option<i32> {
    let pid = read_runner_pid(pid_file).filter(|pid| pid_alive(*pid))?;
    let recorded = std::fs::read_to_string(runner_start_file(pid_file))
        .ok()
        .and_then(|text| text.trim().parse::<u64>().ok());
    let same = match recorded {
        Some(recorded) => u32::try_from(pid)
            .ok()
            .and_then(process_start_time)
            .is_some_and(|started| started == recorded),
        None => trust_unrecorded,
    };
    same.then_some(pid)
}

/// Terminate the Runner recorded in `pid_file` (if any) and clear the file.
/// Scoped to one project — never touches Runners started for other projects.
fn terminate_runner_from_pid_file(pid_file: &Path, trust_unrecorded: bool) {
    if let Some(_pid) = runner_pid_to_end(pid_file, trust_unrecorded) {
        #[cfg(unix)]
        unsafe {
            libc::kill(_pid, libc::SIGTERM);
        }
    }
    let _ = std::fs::remove_file(pid_file);
    let _ = std::fs::remove_file(runner_start_file(pid_file));
}

/// ` (release build)` for the Runner at `path`, read from the stamp beside it.
/// A debug Runner is shown loudly: it is many times slower.
fn profile_note(path: &Path) -> String {
    let build = path.parent().and_then(crate::runner_cache::installed_build);
    match build.as_ref().and_then(|build| build.profile()) {
        Some("debug") => format!(" {}", "(debug build, slow)".yellow()),
        Some(profile) => format!(" ({profile} build)"),
        None => " (build profile unrecorded)".to_string(),
    }
}

fn installed_runner_app_path() -> Result<PathBuf> {
    let dir = crate::state_root::lingxia_state_dir()?
        .join("runner")
        .join(REQUIRED_RUNNER_VERSION);
    let path = std::fs::read_dir(&dir)
        .ok()
        .and_then(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .find(|path| path.extension().and_then(|ext| ext.to_str()) == Some("app"))
        })
        .unwrap_or_else(|| dir.join(RUNNER_APP_NAME_FALLBACK));
    if !path.exists() {
        return Err(anyhow!(
            "LingXia Runner {} is not installed at {}.\n\
             Install it with:\n  lingxia upgrade",
            REQUIRED_RUNNER_VERSION,
            path.display()
        ));
    }
    Ok(path)
}

fn ensure_runner_matches_cli(app_path: &Path) -> Result<()> {
    let installed_version = installed_runner_version(app_path)?;
    let installed = installed_version
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("unknown");

    if installed != REQUIRED_RUNNER_VERSION {
        return Err(anyhow!(
            "Installed Runner version {} does not match CLI version {}.\nRunner path: {}",
            installed,
            REQUIRED_RUNNER_VERSION,
            app_path.display()
        ));
    }

    Ok(())
}

fn installed_runner_version(app_path: &Path) -> Result<Option<String>> {
    let info_path = app_path.join("Contents").join("Info.plist");
    if !info_path.exists() {
        return Ok(None);
    }

    let info: plist::Dictionary = plist::from_file(&info_path)
        .with_context(|| format!("Failed to parse {}", info_path.display()))?;
    let key = |name: &str| {
        info.get(name)
            .and_then(|value| value.as_string())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned)
    };
    Ok(key("LingXiaProductVersion").or_else(|| key("CFBundleShortVersionString")))
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use super::owner_alive;
    use super::{
        RunnerDevTarget, RunnerOwner, RunnerSlot, WindowsRunnerLxAppIdentity,
        is_standalone_lxapp_project, log_store, other_live_instances, parse_owner,
        prepare_windows_runner_assets, prepare_windows_runner_web_assets, process_start_time,
        resolve_dev_target, windows_runner_launch_args, windows_runner_ui_json,
        windows_web_runner_launch_args,
    };
    use crate::config::HOST_CONFIG_FILE;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn preview_only_removes_the_exact_instance_it_created() {
        let root = tempfile::tempdir().unwrap();
        let name = "theme-preview-a1-work";
        let instance = super::preview_instance(root.path(), name).unwrap();
        let parent = root.path().join("app.lingxia.runner/instances");
        assert_eq!(instance.path(), parent.join(name));
        let other = parent.join("theme-preview-a1-work-2");
        std::fs::create_dir(&other).unwrap();
        assert!(super::preview_instance(root.path(), name).is_err());
        std::fs::write(instance.path().join("state"), "data").unwrap();
        drop(instance);
        assert!(!parent.join(name).exists());
        assert!(other.is_dir());
    }

    #[test]
    fn another_instances_live_session_is_found_for_stop() {
        let project = tempdir().unwrap();
        let dev = log_store::dev_dir(project.path());
        fs::create_dir_all(&dev).unwrap();
        let me = std::process::id();
        let started = process_start_time(me).unwrap();
        fs::write(
            dev.join("runner-alive.owner"),
            format!("{me} {started} demo"),
        )
        .unwrap();
        fs::write(
            dev.join("runner-gone.owner"),
            format!("{me} {} demo", started + 1),
        )
        .unwrap();
        fs::write(dev.join("runner.owner"), format!("{me} {started} demo")).unwrap();
        assert_eq!(
            other_live_instances(project.path()),
            vec!["alive".to_string()]
        );
    }

    #[test]
    fn runner_slots_are_per_project_and_instance() {
        let project = tempdir().unwrap();
        let default = RunnerSlot::new(project.path(), None);
        let test = RunnerSlot::new(project.path(), Some("myapp-test".into()));
        // The default keeps today's Windows assets and state; an instance gets its own.
        assert_eq!(
            default.dir,
            log_store::dev_dir(project.path()).join("runner")
        );
        assert_ne!(default.dir, test.dir);
        assert_ne!(default.pid_file, test.pid_file);
        assert_ne!(default.owner_file, test.owner_file);
        assert_eq!(
            test.data_instance,
            format!("{}-myapp-test", default.data_instance)
        );
        let other = tempdir().unwrap();
        let other_test = RunnerSlot::new(other.path(), Some("myapp-test".into()));
        assert_ne!(test.pid_file, other_test.pid_file);
        assert_ne!(test.data_instance, other_test.data_instance);
    }

    #[cfg(unix)]
    #[test]
    fn a_live_owner_blocks_the_claim_and_keeps_its_runner() {
        let project = tempdir().unwrap();
        let slot = RunnerSlot::new(project.path(), None);
        fs::create_dir_all(slot.pid_file.parent().unwrap()).unwrap();
        // One live process stands in for both the other session and its Runner.
        let mut other = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let started = super::process_start_time(other.id()).unwrap();
        fs::write(
            &slot.owner_file,
            format!("{} {started} my-app-gpu", other.id()),
        )
        .unwrap();
        fs::write(&slot.pid_file, other.id().to_string()).unwrap();
        let err = slot.claim().unwrap_err().to_string();
        assert!(err.contains("Session my-app-gpu"), "{err}");
        assert!(err.contains("LINGXIA_RUNNER_INSTANCE"), "{err}");
        assert!(slot.pid_file.exists());
        assert!(
            other.try_wait().unwrap().is_none(),
            "the other session's Runner was ended"
        );

        // Once that session is gone its Runner is a leftover: the claim ends it and takes the slot.
        fs::write(
            &slot.owner_file,
            format!("{} {} my-app-gpu", other.id(), started + 1),
        )
        .unwrap();
        super::record_runner_start(&slot.pid_file);
        assert_eq!(slot.claim().unwrap(), slot.pid_file);
        assert!(
            other.wait().unwrap().code().is_none(),
            "the leftover Runner was not ended"
        );
        let owner = parse_owner(&fs::read_to_string(&slot.owner_file).unwrap()).unwrap();
        assert_eq!(owner.pid, std::process::id());
        assert!(owner_alive(&owner));
    }

    /// A live process under a pid the Runner once had: the claim must leave it alone.
    #[cfg(unix)]
    #[test]
    fn a_reused_pid_is_not_taken_for_the_leftover_runner() {
        let project = tempdir().unwrap();
        let slot = RunnerSlot::new(project.path(), None);
        fs::create_dir_all(slot.pid_file.parent().unwrap()).unwrap();
        let mut stranger = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let started = super::process_start_time(stranger.id()).unwrap();
        fs::write(&slot.owner_file, "1 1 gone-session").unwrap();
        fs::write(&slot.pid_file, stranger.id().to_string()).unwrap();
        fs::write(
            super::runner_start_file(&slot.pid_file),
            (started + 7).to_string(),
        )
        .unwrap();
        slot.claim().unwrap();
        assert!(
            stranger.try_wait().unwrap().is_none(),
            "a process that only shares the pid was ended"
        );
        assert!(!slot.pid_file.exists() && !super::runner_start_file(&slot.pid_file).exists());
        let _ = stranger.kill();
        let _ = stranger.wait();
    }

    #[test]
    fn owner_records_parse() {
        assert_eq!(
            parse_owner("12 34 my-app test"),
            Some(RunnerOwner {
                pid: 12,
                started_at: 34,
                label: "my-app test".into()
            })
        );
        assert_eq!(parse_owner("garbage"), None);
    }

    #[test]
    fn standalone_lxapp_project_is_detected() {
        let temp = tempdir().unwrap();
        fs::write(temp.path().join("lxapp.json"), "{}").unwrap();

        assert!(is_standalone_lxapp_project(temp.path()));
    }

    #[test]
    fn host_project_is_not_treated_as_standalone_lxapp() {
        let temp = tempdir().unwrap();
        fs::write(temp.path().join("lxapp.json"), "{}").unwrap();
        fs::write(temp.path().join(HOST_CONFIG_FILE), "").unwrap();

        assert!(!is_standalone_lxapp_project(temp.path()));
    }

    #[test]
    fn explicit_dev_target_accepts_web_or_lxapp_without_host_yaml() {
        let temp = tempdir().unwrap();
        let lxapp = temp.path().join("child");
        fs::create_dir(&lxapp).unwrap();
        fs::write(lxapp.join("lxapp.json"), "{}").unwrap();

        assert_eq!(
            resolve_dev_target(temp.path(), Some("https://example.com")).unwrap(),
            Some(RunnerDevTarget::Web("https://example.com/".to_string()))
        );
        assert_eq!(
            resolve_dev_target(temp.path(), Some("child")).unwrap(),
            Some(RunnerDevTarget::LxApp(lxapp.clone()))
        );
        assert_eq!(
            resolve_dev_target(temp.path(), lxapp.to_str()).unwrap(),
            Some(RunnerDevTarget::LxApp(lxapp))
        );
        assert!(resolve_dev_target(temp.path(), Some("file:///tmp/app")).is_err());
        assert!(resolve_dev_target(temp.path(), Some("http://")).is_err());
        assert!(resolve_dev_target(temp.path(), Some("http://[")).is_err());
    }

    #[test]
    fn windows_runner_ui_json_declares_home_surface_only() {
        let identity = WindowsRunnerLxAppIdentity {
            app_id: "com.example.demo".to_string(),
            version: "1.0.0".to_string(),
        };

        let ui = windows_runner_ui_json(&identity);

        assert_eq!(ui["launch"]["initialSurface"], "com.example.demo");
        assert_eq!(ui["launch"]["openOnLaunch"], true);
        assert_eq!(ui["surfaces"][0]["id"], "com.example.demo");
        assert_eq!(ui["surfaces"][0]["role"], "main");
        assert_eq!(ui["surfaces"][0]["content"]["kind"], "lxapp");
        assert_eq!(ui["surfaces"][0]["content"]["appId"], "com.example.demo");
        assert_eq!(ui["activators"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn windows_runner_app_json_uses_selected_env() {
        let temp = tempdir().unwrap();
        let identity = WindowsRunnerLxAppIdentity {
            app_id: "com.example.demo".to_string(),
            version: "1.0.0".to_string(),
        };

        let assets = prepare_windows_runner_assets(
            temp.path(),
            &identity,
            "ws://127.0.0.1:3000",
            crate::config::AppEnv::Prod,
        )
        .unwrap();
        let app_json: serde_json::Value =
            serde_json::from_slice(&fs::read(assets.join("app.json")).unwrap()).unwrap();

        assert_eq!(app_json["env"], "prod");
        assert!(app_json.get("appLinks").is_none());
        assert!(app_json.get("lingxiaId").is_none());
        assert!(app_json.get("lingxiaServer").is_none());
        assert!(app_json.get("lingxiaServers").is_none());
    }

    #[test]
    fn windows_web_runner_assets_do_not_declare_a_home_lxapp() {
        let temp = tempdir().unwrap();
        let assets = prepare_windows_runner_web_assets(
            temp.path(),
            "demo-0123",
            "ws://127.0.0.1:3000",
            crate::config::AppEnv::Dev,
        )
        .unwrap();
        let app_json: serde_json::Value =
            serde_json::from_slice(&fs::read(assets.join("app.json")).unwrap()).unwrap();

        assert!(app_json.get("homeAppId").is_none());
        assert!(app_json.get("homeAppVersion").is_none());
        assert!(app_json.get("appLinks").is_none());
        assert!(app_json.get("lingxiaId").is_none());
        assert!(app_json.get("lingxiaServer").is_none());
        assert!(app_json.get("lingxiaServers").is_none());
    }

    #[test]
    fn windows_runner_launch_args_preserve_all_runtime_inputs() {
        let resources = vec![super::WindowsRunnerResourceLxAppPath {
            app_id: "com.example.extra".to_string(),
            path: r"D:\apps\extra".to_string(),
        }];

        let args = windows_runner_launch_args(
            std::path::Path::new(r"D:\apps\home"),
            std::path::Path::new(r"D:\apps\assets"),
            std::path::Path::new(r"D:\sessions\state"),
            "ws://127.0.0.1:39000/?token=abc",
            crate::config::AppEnv::Dev,
            &resources,
            None,
        )
        .unwrap();

        assert!(
            args.windows(2)
                .any(|pair| pair == ["--lxapp-path", r"D:\apps\home"])
        );
        assert!(
            args.windows(2)
                .any(|pair| { pair == ["--dev-ws-url", "ws://127.0.0.1:39000/?token=abc"] })
        );
        assert!(
            args.windows(2)
                .any(|pair| pair == ["--state-root", r"D:\sessions\state"])
        );
        assert!(args.iter().any(|arg| arg.contains("com.example.extra")));
        assert!(!args.iter().any(|arg| arg == "--host-home-app-id"));
    }

    fn write_lxapp(dir: &std::path::Path, app_id: &str) {
        fs::write(
            dir.join("lxapp.json"),
            format!(r#"{{"appId":"{app_id}","version":"0.0.1"}}"#),
        )
        .unwrap();
    }

    fn host_with_home(root: &std::path::Path, home_app_id: &str) {
        fs::write(
            root.join(HOST_CONFIG_FILE),
            format!(
                "app:\n  projectName: demo\n  packageId: com.example.demo\n  productName: Demo\n  \
                 productVersion: 0.0.1\n  platforms: [android, ios]\n  controlAppId: {home_app_id}\nandroid: {{}}\nios: {{}}\n"
            ),
        )
        .unwrap();
    }

    #[test]
    fn runner_starts_with_both_the_pack_and_the_written_host_theme() {
        let temp = tempdir().unwrap();
        let lxapp = temp.path().join("lxapp");
        fs::create_dir_all(&lxapp).unwrap();
        write_lxapp(&lxapp, "home");
        host_with_home(temp.path(), "home");
        let themes = temp.path().join("themes");
        fs::create_dir_all(&themes).unwrap();
        fs::write(themes.join("base.json"), r##"{"accent":"#0f766e"}"##).unwrap();
        let (file, theme) = super::runner_theme(&lxapp).unwrap().unwrap();
        assert_eq!(file, dunce::canonicalize(themes.join("base.json")).unwrap());
        assert_eq!(theme.pack.accent.unwrap().seed.hex(), "#0f766e");
        assert_eq!(
            theme.written.colors["accent"][0].unwrap().color.hex(),
            "#0f766e"
        );
    }

    #[test]
    fn the_enclosing_hosts_home_lxapp_is_recognized_at_any_depth() {
        let temp = tempdir().unwrap();
        let lxapp = temp.path().join("apps").join("home");
        fs::create_dir_all(&lxapp).unwrap();
        write_lxapp(&lxapp, "demo-home");
        host_with_home(temp.path(), "demo-home");

        assert_eq!(
            super::host_home_app_id(&lxapp, "demo-home").as_deref(),
            Some("demo-home")
        );
        // A path that only resolves to the lxapp, like `lingxia dev ..`.
        let dotted = lxapp.join("pages").join("..");
        fs::create_dir_all(lxapp.join("pages")).unwrap();
        assert!(super::host_home_app_id(&dotted, "demo-home").is_some());
    }

    #[test]
    fn another_app_or_no_host_keeps_the_capsule() {
        let temp = tempdir().unwrap();
        let lxapp = temp.path().join("lxapp");
        fs::create_dir(&lxapp).unwrap();
        write_lxapp(&lxapp, "demo-home");
        assert!(super::host_home_app_id(&lxapp, "demo-home").is_none());

        host_with_home(temp.path(), "other-app");
        assert!(super::host_home_app_id(&lxapp, "demo-home").is_none());
    }

    #[test]
    fn an_unreadable_host_config_does_not_block_the_launch() {
        let temp = tempdir().unwrap();
        let lxapp = temp.path().join("lxapp");
        fs::create_dir(&lxapp).unwrap();
        write_lxapp(&lxapp, "demo-home");
        fs::write(temp.path().join(HOST_CONFIG_FILE), "app: [unclosed\n").unwrap();

        assert!(super::host_home_app_id(&lxapp, "demo-home").is_none());
    }

    #[test]
    fn windows_web_runner_launch_args_enable_headless_hosting() {
        let args = windows_web_runner_launch_args(
            "http://127.0.0.1:5173/",
            std::path::Path::new(r"D:\sessions\state"),
            "ws://127.0.0.1:39000/?token=abc",
            std::path::Path::new(r"D:\sessions\assets"),
            true,
            crate::config::AppEnv::Dev,
        );

        assert!(args.windows(2).any(|pair| pair == ["--headless", "1"]));
        assert!(
            args.windows(2)
                .any(|pair| pair == ["--web-url", "http://127.0.0.1:5173/"])
        );
    }
}
