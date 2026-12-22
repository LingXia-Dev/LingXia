use super::forward::DevPortForward;
use super::*;
use lingxia_control_protocol::dev_pairing::{random_token, usb_bootstrap_payload};
use lingxia_host_config::DevPairingConfig;

pub(super) fn execute_android(mut ctx: DevContext) -> Result<()> {
    let platform_name = platform_session_name(PlatformType::Android);
    let platform = platform::android::AndroidPlatform::new();
    let application_id = ctx
        .config
        .resolved_package_id_with_suffix("android", &ctx.resolved_env)?;
    // For `--installed` / `--pair`, USB is optional: if no adb device is attached,
    // fall back to wireless mDNS + PIN pairing seamlessly.
    let usb_device = if ctx.installed.is_some() {
        platform::android::resolve_dev_device_target(ctx.device.as_deref()).ok()
    } else {
        Some(platform::android::resolve_dev_device_target(
            ctx.device.as_deref(),
        )?)
    };
    if let Some((ref device_id, ref build_target)) = usb_device {
        take_over_after_installed_check(
            ctx.installed.map(|_| PlatformType::Android),
            || {
                if !platform::android::app_installed(Some(device_id), &application_id)? {
                    return Ok(InstalledApp::Missing);
                }
                platform::android::installed_app_json(Some(device_id), &application_id)
                    .map(InstalledApp::from_app_json)
            },
            &application_id,
            device_id,
            || take_over_target_session(&ctx.project_root, platform_name),
        )?;
        println!(
            "  {} Android device {} ({})",
            "→".cyan(),
            device_id,
            build_target
        );
        ctx.device = Some(device_id.clone());
    } else {
        take_over_target_session(&ctx.project_root, platform_name)?;
        println!(
            "  {} No USB Android device detected — running in wireless mode (mDNS + PIN)",
            "•".cyan()
        );
    }
    let build_targets = usb_device
        .as_ref()
        .map(|(_, t)| vec![t.clone()])
        .unwrap_or_default();
    let stop_requested = ctx.stop_requested.clone();
    let identity = pairing::load_or_create_identity()?;
    let devices_store = pairing::PairedDevicesStore::open_default()?;
    let has_paired_android = devices_store.has_any_for_platform("android")?;
    if ctx.installed.is_some() && usb_device.is_none() && !has_paired_android && ctx.background {
        return Err(NeedsPairingError::new("android").into());
    }
    // Bind every IPv4 interface so both USB reverse (`127.0.0.1`) and wireless LAN work.
    let (mut server, ports) = start_forwarded_server_lan(&ctx, platform_name)?;
    // Dialogs are driven over USB only: the operator is reached through `adb forward`.
    server.set_operator(super::operator::DialogOperator::new(
        "android",
        Some(Arc::new(super::operator::android::AndroidBackend::new(
            usb_device.as_ref().map(|(serial, _)| serial.clone()),
            application_id.clone(),
        ))),
    ));
    let host_ws_url = server.ws_url();
    let session = server.session().clone();

    let is_installed = ctx.installed.is_some();
    let usb_bootstrap = random_token();
    let dev_pairing_cfg = if is_installed {
        None
    } else {
        // Path A: pre-pair local build with a single-use bootstrap token.
        Some(DevPairingConfig {
            host_id: Some(application_id.clone()),
            cli_id: Some(identity.cli_id()),
            cli_key: Some(identity.cli_key_b64()),
            bootstrap: Some(usb_bootstrap.clone()),
        })
    };

    let open_window =
        usb_device.is_none() && !has_paired_android && pairing::is_interactive_stdin();
    let (pin_rx, _paired_rx) = server.enable_pairing_interactive(
        identity.clone(),
        Some(application_id.clone()),
        Some("android".to_string()),
        None,
        Some(usb_bootstrap.clone()),
        true,
        open_window,
    )?;

    let run_result = (|| -> Result<()> {
        // Set up adb reverse early for `--installed` when USB is attached so an
        // already-paired app reconnects immediately while embedded lxapps prepare.
        let early_forward = if ctx.installed.is_some() && usb_device.is_some() {
            Some(DevPortForward::android(ctx.device.as_deref(), ports)?)
        } else {
            None
        };

        let platforms_to_build = vec![PlatformType::Android];
        prepare_dev_host_assets_with_pairing(
            &ctx,
            &server,
            &platforms_to_build,
            None,
            dev_pairing_cfg.as_ref(),
        )?;

        if let Some(installed) = ctx.installed {
            let package_id = ctx.config.resolved_package_id("android")?;
            server.expect_installed_host();
            let _forward = early_forward;
            let _session_registration = log_store::register_session(
                &ctx.project_root,
                &session,
                platform_name,
                &host_ws_url,
            )?;
            if installed.launch && usb_device.is_some() {
                println!("{}", "Launching app...".bold());
                // Path B: inject single-use bootstrap token via adb am start --es lxDevBootstrap.
                if let Err(err) = platform.run(&RunConfig {
                    device_id: ctx.device.clone(),
                    package_id,
                    application_id: Some(application_id.clone()),
                    main_activity: None,
                    restart: false,
                    dev_bootstrap: Some(usb_bootstrap_payload(
                        &usb_bootstrap,
                        &identity.cli_key_b64(),
                    )),
                }) {
                    eprintln!("  ! USB bootstrap launch failed ({err}); opening wireless pairing");
                    if !open_window
                        && pairing::is_interactive_stdin()
                        && server.open_pairing_window_now()
                    {
                        pairing::print_waiting_for_pair();
                    }
                }
            } else if open_window {
                pairing::print_waiting_for_pair();
            } else {
                println!(
                    "  {} Waiting for {} to connect...",
                    "•".cyan(),
                    application_id.cyan()
                );
            }
            print_mobile_dev_started("Android", &[]);
            ctx.watch_embedded_lxapps(&mut server);
            wait_for_interrupt_with_pairing(stop_requested, &pin_rx)?;
            // The operator and the reverse rule go together, inside one stop budget.
            let stopping = server.stop_operator_beside();
            drop(_forward);
            let _ = stopping.join();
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
            dev_bootstrap: None,
        };

        platform.run(&run_config)?;

        print_mobile_dev_started("Android", &[]);
        ctx.watch_embedded_lxapps(&mut server);
        wait_for_interrupt(stop_requested)?;
        let stopping = server.stop_operator_beside();
        drop(_forward);
        let _ = stopping.join();
        Ok(())
    })();

    stop_dev_server(server, run_result)
}
