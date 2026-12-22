use super::*;
use lingxia_control_protocol::dev_pairing::{random_token, usb_bootstrap_payload};
use lingxia_host_config::DevPairingConfig;

pub(super) fn execute_ios(ctx: DevContext) -> Result<()> {
    let platform_name = platform_session_name(PlatformType::Ios);
    let bundle_id = ctx
        .config
        .resolved_package_id_with_suffix("ios", &ctx.resolved_env)?;
    // devicectl copies files out of an app's data, not its bundle, so app.json is unread.
    take_over_after_installed_check(
        ctx.installed.map(|_| PlatformType::Ios),
        || {
            platform::apple::devicectl::app_installed(&bundle_id, ctx.device.as_deref()).map(
                |found| match found {
                    true => InstalledApp::Unreadable,
                    false => InstalledApp::Missing,
                },
            )
        },
        &bundle_id,
        ctx.device.as_deref().unwrap_or("the device"),
        || take_over_target_session(&ctx.project_root, platform_name),
    )?;
    let platform = platform::ios::IosPlatform::new();
    let stop_requested = ctx.stop_requested.clone();
    let identity = pairing::load_or_create_identity()?;
    let devices_store = pairing::PairedDevicesStore::open_default()?;
    let has_paired_ios = devices_store.has_any_for_platform("ios")?;

    // `--background` fails fast when an installed iOS app has no paired device yet.
    if ctx.installed.is_some() && !has_paired_ios && ctx.background {
        return Err(NeedsPairingError::new("ios").into());
    }

    // Bind every IPv4 interface: the phone dials the LAN address the CLI advertises. Mobile
    // peers authenticate via Ed25519 + HMAC mutual auth; local `lxdev` connects with the
    // session token its ws URL carries.
    let mut server = start_platform_server(&ctx, "0.0.0.0", platform_name, None)?;
    let host_ws_url = server.ws_url();
    let session = server.session().clone();

    let is_installed = ctx.installed.is_some();
    let (bootstrap, dev_pairing_cfg, open_window) = if is_installed {
        (None, None, !has_paired_ios)
    } else {
        // Path A: pre-pair local build with a single-use bootstrap token.
        let bs = random_token();
        let cfg = DevPairingConfig {
            host_id: Some(bundle_id.clone()),
            cli_id: Some(identity.cli_id()),
            cli_key: Some(identity.cli_key_b64()),
            bootstrap: Some(bs.clone()),
        };
        (Some(bs), Some(cfg), false)
    };
    let bootstrap_payload = bootstrap
        .as_deref()
        .map(|bs| usb_bootstrap_payload(bs, &identity.cli_key_b64()));

    let open_window = open_window && pairing::is_interactive_stdin();
    let (pin_rx, _paired_rx) = server.enable_pairing_interactive(
        identity.clone(),
        Some(bundle_id.clone()),
        Some("ios".to_string()),
        // `--device` names the CoreDevice the launch targets; the app reports its own id.
        None,
        bootstrap,
        true,
        open_window,
    )?;

    let app_name = ctx
        .config
        .app
        .as_ref()
        .map(|app| app.product_name.clone())
        .unwrap_or_else(|| "this app".to_string());
    let device = ctx.device.clone();
    let unconnected_hint = move || {
        ios_unconnected_hint(
            &app_name,
            platform::apple::devicectl::cable_only(device.as_deref()),
            is_installed,
        )
    };

    let run_result = (|| -> Result<()> {
        let platforms_to_build = vec![PlatformType::Ios];
        prepare_dev_host_assets_with_pairing(
            &ctx,
            &server,
            &platforms_to_build,
            None,
            dev_pairing_cfg.as_ref(),
        )?;

        if let Some(installed) = ctx.installed {
            server.expect_installed_host();
            #[cfg(target_os = "macos")]
            server.set_operator(super::operator::DialogOperator::new(
                "ios",
                Some(std::sync::Arc::new(super::operator::ios::IosBackend::new(
                    platform.find_app_bundle(&ctx.project_root, None).ok(),
                    bundle_id.clone(),
                    ctx.device.clone(),
                    None,
                ))),
            ));
            let _session_registration = log_store::register_session(
                &ctx.project_root,
                &session,
                platform_name,
                &host_ws_url,
            )?;
            if installed.launch {
                println!("{}", "Step 1/1: Launching...".bold());
                if pairing::try_usb_auto_connect(
                    "ios",
                    ctx.device.as_deref(),
                    &ctx.project_root,
                    &server,
                )
                .is_none()
                {
                    platform.run(&RunConfig {
                        package_id: bundle_id.clone(),
                        application_id: None,
                        main_activity: None,
                        device_id: ctx.device.clone(),
                        restart: false,
                        dev_bootstrap: None,
                    })?;
                }
            } else if open_window {
                pairing::print_waiting_for_pair();
            } else {
                print_installed_waiting(&bundle_id, server.port());
            }
            print_mobile_dev_started("iOS", &[("Bundle ID", bundle_id.as_str())]);
            ctx.watch_embedded_lxapps(&mut server);
            wait_for_interrupt_hinting_with_pairing(
                stop_requested,
                &server,
                &pin_rx,
                unconnected_hint,
            )?;
            return finish_installed(&server);
        }

        // Step 1: Build
        println!("{}", "Step 1/3: Building...".bold());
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
            native_features: dev_native_features(&ctx.config, "ios", &ctx.extra_native_features),
            resolved_env: ctx.resolved_env.clone(),
            skip_native_build: false,
            native_only: false,
        };

        let artifacts = platform.build(&build_config)?;
        let app_path = artifacts.path();

        println!();

        // Step 2: Sign + Install
        println!("{}", "Step 2/3: Installing...".bold());
        let install_config = InstallConfig {
            project_root: ctx.project_root.clone(),
            artifact_path: Some(app_path.to_path_buf()),
            device_id: ctx.device.clone(),
            reinstall: ctx.reinstall,
            application_id: None,
            quiet: false,
        };
        let installed = platform.install_app(&install_config)?;
        let installed_bundle_id = installed.bundle_id.clone();
        #[cfg(target_os = "macos")]
        server.set_operator(super::operator::DialogOperator::new(
            "ios",
            Some(std::sync::Arc::new(super::operator::ios::IosBackend::new(
                Some(app_path.to_path_buf()),
                installed.bundle_id,
                Some(installed.device_identifier),
                installed.team_id,
            ))),
        ));

        println!();

        // Step 3: Launch app
        println!("{}", "Step 3/3: Launching...".bold());
        let _session_registration =
            log_store::register_session(&ctx.project_root, &session, platform_name, &host_ws_url)?;

        // The launch hands the app this Mac's address with the build's own token, so it
        // dials without waiting for mDNS discovery.
        let launch_env = bootstrap_payload
            .as_deref()
            .and_then(|payload| pairing::ios_bootstrap_launch_env(server.port(), payload));
        crate::platform::apple::devicectl::launch_app(
            &installed_bundle_id,
            ctx.device.as_deref(),
            launch_env.is_some(),
            launch_env.as_deref(),
        )?;

        print_mobile_dev_started("iOS", &[("Bundle ID", installed_bundle_id.as_str())]);
        ctx.watch_embedded_lxapps(&mut server);
        wait_for_interrupt_hinting(stop_requested, &server, unconnected_hint)?;
        Ok(())
    })();

    stop_dev_server(server, run_result)
}
