use super::forward::DevPortForward;
use super::*;

pub(super) fn execute_android(mut ctx: DevContext) -> Result<()> {
    let platform_name = platform_session_name(PlatformType::Android);
    let platform = platform::android::AndroidPlatform::new();
    let (device_id, build_target) =
        platform::android::resolve_dev_device_target(ctx.device.as_deref())?;
    let application_id = match ctx.installed {
        Some(_) => ctx
            .config
            .resolved_package_id_with_suffix("android", &ctx.resolved_env)?,
        None => String::new(),
    };
    take_over_after_installed_check(
        ctx.installed.map(|_| PlatformType::Android),
        || {
            if !platform::android::app_installed(Some(&device_id), &application_id)? {
                return Ok(InstalledApp::Missing);
            }
            platform::android::installed_app_json(Some(&device_id), &application_id)
                .map(InstalledApp::from_app_json)
        },
        &application_id,
        &device_id,
        || take_over_target_session(&ctx.project_root, platform_name),
    )?;
    println!(
        "  {} Android device {} ({})",
        "→".cyan(),
        device_id,
        build_target
    );
    ctx.device = Some(device_id);
    let build_targets = vec![build_target];
    let stop_requested = ctx.stop_requested.clone();
    let (mut server, ports) = start_forwarded_server(&ctx, platform_name)?;
    let host_ws_url = server.ws_url();
    let device_ws_url = loopback_ws_url(ports.device);
    let session = server.session().clone();

    let run_result = (|| -> Result<()> {
        let platforms_to_build = vec![PlatformType::Android];
        prepare_dev_host_assets(&ctx, &server, &platforms_to_build, Some(&device_ws_url))?;

        if let Some(installed) = ctx.installed {
            let package_id = ctx.config.resolved_package_id("android")?;
            let application_id = ctx
                .config
                .resolved_package_id_with_suffix("android", &ctx.resolved_env)?;
            server.expect_installed_host();
            let steps = if installed.launch { 2 } else { 1 };
            println!(
                "{}",
                format!("Step 1/{steps}: Preparing dev connection...").bold()
            );
            let _forward = DevPortForward::android(ctx.device.as_deref(), ports)?;
            let _session_registration = log_store::register_session(
                &ctx.project_root,
                &session,
                platform_name,
                &host_ws_url,
            )?;
            if installed.launch {
                println!("{}", "Step 2/2: Launching app...".bold());
                platform.run(&RunConfig {
                    device_id: ctx.device.clone(),
                    package_id,
                    application_id: Some(application_id.clone()),
                    main_activity: None,
                    restart: false,
                })?;
            } else {
                print_installed_waiting(&application_id, ports.device);
            }
            print_mobile_dev_started("Android", &[]);
            ctx.watch_embedded_lxapps(&mut server);
            wait_for_interrupt(stop_requested)?;
            return finish_installed(&server);
        }

        // Step 1: Build
        println!("{}", "Step 1/4: Building...".bold());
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
                "android",
                &ctx.extra_native_features,
            ),
            resolved_env: ctx.resolved_env.clone(),
            skip_native_build: false,
            native_only: false,
        };

        let artifacts = platform.build(&build_config)?;
        let artifact_path = artifacts.path();

        println!();

        // Step 2: Install
        println!("{}", "Step 2/4: Installing...".bold());
        let package_id = ctx.config.resolved_package_id("android")?;
        let application_id = ctx
            .config
            .resolved_package_id_with_suffix("android", &ctx.resolved_env)?;
        let install_config = InstallConfig {
            project_root: ctx.project_root.clone(),
            artifact_path: Some(artifact_path.to_path_buf()),
            device_id: ctx.device.clone(),
            reinstall: ctx.reinstall,
            application_id: Some(application_id.clone()),
            quiet: false,
        };

        platform.install(&install_config)?;

        println!();

        // Step 3: Port reverse
        println!("{}", "Step 3/4: Preparing dev connection...".bold());
        let _forward = DevPortForward::android(ctx.device.as_deref(), ports)?;

        println!();

        // Step 4: Launch app
        println!("{}", "Step 4/4: Launching app...".bold());
        let _session_registration =
            log_store::register_session(&ctx.project_root, &session, platform_name, &host_ws_url)?;

        let run_config = RunConfig {
            device_id: ctx.device.clone(),
            package_id,
            application_id: Some(application_id),
            main_activity: None,
            restart: false,
        };

        platform.run(&run_config)?;

        print_mobile_dev_started("Android", &[]);
        ctx.watch_embedded_lxapps(&mut server);
        wait_for_interrupt(stop_requested)?;
        Ok(())
    })();

    stop_dev_server(server, run_result)
}
