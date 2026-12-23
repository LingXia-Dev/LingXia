use super::*;

/// Overrides the launcher icon `lingxia-windows-sdk` loads, so `lingxia dev`
/// can show the env badge without touching the prepared Windows assets.
/// Must match the env var read in `lingxia-windows-sdk`'s `resolve_app_icon_path`.
const WINDOWS_APP_ICON_PATH_ENV: &str = "LINGXIA_APP_ICON_PATH";

pub(super) fn execute_windows(ctx: DevContext) -> Result<()> {
    let stage = std::env::var("LINGXIA_CI_WINDOWS_STAGE").unwrap_or_default();
    if !stage.is_empty()
        && (std::env::var("CI").as_deref() != Ok("true")
            || !matches!(stage.as_str(), "build" | "reuse"))
    {
        return Err(anyhow!("Invalid Windows CI build stage: {stage}"));
    }
    let platform_name = platform_session_name(PlatformType::Windows);
    take_over_target_session(&ctx.project_root, platform_name)?;
    let platform = platform::windows::WindowsPlatform::new();
    let stop_requested = ctx.stop_requested.clone();
    let mut server = server::start_server_fixed_with_stop(
        &ctx.project_root,
        "127.0.0.1",
        platform_name,
        ctx.resolved_env.version,
        stop_requested.clone(),
        None,
    )?;
    let ws_url = server.ws_url();
    let session = server.session().clone();

    let run_result = (|| -> Result<()> {
        let started = std::time::Instant::now();
        let build_config = BuildConfig {
            project_root: ctx.project_root.clone(),
            profile: ctx.build_profile,
            targets: vec![],
            lingxia_config: Some(ctx.config.clone()),
            ipa: false,
            package: false,
            dmg: false,
            android_aab: false,
            macos_arch: None,
            native_features: dev_native_features(
                &ctx.config,
                "windows",
                &ctx.extra_native_features,
            ),
            resolved_env: ctx.resolved_env.clone(),
            skip_native_build: false,
            native_only: false,
        };

        let exe_path = if stage == "reuse" {
            let exe = platform::windows::built_executable(&build_config)?;
            let assets = exe
                .parent()
                .context("Windows executable directory")?
                .join("assets");
            let host_assets = platform::windows::resolve_windows_assets_dir(&ctx.project_root)?;
            reuse_assets(&assets, &host_assets, &ctx.config, &server, &ws_url)?;
            println!(
                "Reused Windows host and bundles in {:.1}s",
                started.elapsed().as_secs_f64()
            );
            exe
        } else {
            // Only the consuming session has a usable loopback address.
            let address = (stage != "build").then_some(ws_url.as_str());
            prepare_dev_host_assets(&ctx, &server, &[PlatformType::Windows], address)?;
            println!(
                "Windows assets ready in {:.1}s",
                started.elapsed().as_secs_f64()
            );
            println!("{}", "Step 1/2: Building...".bold());
            let native = std::time::Instant::now();
            let artifacts = platform.build(&build_config)?;
            println!(
                "Windows host built in {:.1}s: {}",
                native.elapsed().as_secs_f64(),
                artifacts.path().display()
            );
            if stage == "build" {
                return Ok(());
            }
            artifacts.path().to_path_buf()
        };

        // Dev: stage a badged copy of the launcher icon and point the
        // SDK at it via env, so the running window/taskbar shows the D badge
        // without mutating the prepared assets icon (which a later
        // `lingxia build` copies into its dist).
        let windows_build_dir = platform::windows::resolve_windows_build_dir(&ctx.project_root)?;
        let staged_icon = crate::platform::windows::env_icon::stage_dev_badged_icon(
            &exe_path
                .parent()
                .context("Windows executable directory")?
                .join("assets"),
            ctx.config
                .app
                .as_ref()
                .and_then(|app| app.home_app_id.as_deref()),
            &windows_build_dir
                .join("overlay")
                .join(ctx.resolved_env.version.as_str()),
            ctx.resolved_env.version,
        )?;
        println!();

        println!("{}", "Step 2/2: Running...".bold());
        let _session_registration =
            log_store::register_session(&ctx.project_root, &session, platform_name, &ws_url)?;

        ctx.watch_embedded_lxapps(&mut server);
        launch_and_wait_windows_app(
            &exe_path,
            &ctx.project_root,
            &ws_url,
            staged_icon.as_deref(),
            stop_requested,
        )?;
        Ok(())
    })();

    stop_dev_server(server, run_result)
}

// GitHub Actions downloads a fresh copy of the same run's host per shard.
// Recreate the dev manifests and addresses even on a retry in the same job.
fn reuse_assets(
    assets: &Path,
    host_assets: &Path,
    config: &LingXiaConfig,
    server: &server::DevServerHandle,
    ws_url: &str,
) -> Result<()> {
    // A debug host bakes the asset directory it was built with into the
    // executable (`LINGXIA_WINDOWS_DEBUG_ASSET_DIR`), so it reads
    // `host_assets`, not necessarily the copy beside the packaged exe.
    let same_dir = match (fs::canonicalize(assets), fs::canonicalize(host_assets)) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    };
    if !same_dir {
        platform::apple::copy_dir_recursive(assets, host_assets)?;
    }
    let app: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(&fs::read(assets.join("app.json"))?)?;
    let mut app = app;
    crate::host_assets::set_dev_urls(&mut app, ws_url);
    let bytes = serde_json::to_vec_pretty(&app)?;
    fs::write(assets.join("app.json"), &bytes)?;
    if !same_dir {
        fs::write(host_assets.join("app.json"), &bytes)?;
    }
    if let Some(resources) = &config.resources {
        for bundle in resources
            .lxapp_bundles()
            .filter(|bundle| bundle.path.is_some())
        {
            let id = &bundle.app_id;
            let from = assets.join(id);
            if !from.join("lxapp.json").is_file() {
                return Err(anyhow!("Missing Windows CI bundle {id}"));
            }
            platform::apple::copy_dir_recursive(&from, &server.build_dir(id))?;
        }
    }
    server.publish_configured(config)?;
    Ok(())
}

fn launch_and_wait_windows_app(
    exe_path: &Path,
    project_root: &Path,
    ws_url: &str,
    staged_icon: Option<&Path>,
    stop_requested: Arc<AtomicBool>,
) -> Result<()> {
    #[cfg(not(target_os = "windows"))]
    let _ = project_root;

    #[cfg(target_os = "windows")]
    if runner::windows_interactive::is_ssh_session() {
        let mut environment = vec![(RUNNER_DEV_WS_URL_ENV.to_string(), ws_url.to_string())];
        if let Some(icon) = staged_icon {
            environment.push((
                WINDOWS_APP_ICON_PATH_ENV.to_string(),
                icon.display().to_string(),
            ));
        }
        let mut launch = runner::windows_interactive::launch_app(
            exe_path,
            project_root,
            &environment,
            &log_store::dev_dir(project_root).join("app"),
            &stop_requested,
        )?;
        println!("Bootstrapped app in the interactive Windows desktop");
        print_dev_banner("Windows", "Ctrl+C or close app", &[]);
        return wait_for_interactive_app_or_interrupt(&mut launch, stop_requested);
    }

    let mut command = Command::new(exe_path);
    command.env(RUNNER_DEV_WS_URL_ENV, ws_url);
    if launches_inactive() {
        command.env(LAUNCH_INACTIVE_ENV, "1");
    }
    if let Some(icon) = staged_icon {
        command.env(WINDOWS_APP_ICON_PATH_ENV, icon);
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
        .with_context(|| format!("Failed to run {}", exe_path.display()))?;

    print_dev_banner("Windows", "Ctrl+C or close app", &[]);
    wait_for_child_or_interrupt(&mut child, stop_requested, "Windows app")
}

#[cfg(target_os = "windows")]
fn wait_for_interactive_app_or_interrupt(
    launch: &mut runner::windows_interactive::InteractiveLaunch,
    stop_requested: Arc<AtomicBool>,
) -> Result<()> {
    loop {
        if stop_requested.load(Ordering::Acquire) {
            launch.terminate("Windows app")?;
            println!();
            println!("{}", "Dev workflow stopped.".yellow().bold());
            return Ok(());
        }

        if let Some(code) = launch.exit_code()? {
            println!();
            println!("{}", "Windows app exited.".yellow().bold());
            if code != 0 {
                let log = launch
                    .output_log()
                    .map(|path| format!("; output: {}", path.display()))
                    .unwrap_or_default();
                return Err(anyhow!(
                    "Windows app exited with non-zero status {code}{log}"
                ));
            }
            return Ok(());
        }

        thread::sleep(Duration::from_millis(150));
    }
}
