use super::forward::DevPortForward;
use super::*;
use lingxia_control_protocol::dev_pairing::{random_token, usb_bootstrap_payload};
use lingxia_host_config::DevPairingConfig;

pub(super) fn execute_harmony(ctx: DevContext) -> Result<()> {
    let platform_name = platform_session_name(PlatformType::Harmony);
    let bundle_name = ctx
        .config
        .resolved_package_id_with_suffix("harmony", &ctx.resolved_env)?;
    // For `--installed` / `--pair`, USB (hdc) is optional: if no device is attached,
    // run in wireless mode (mDNS + PIN pairing).
    let usb_installed = if ctx.installed.is_some() {
        platform::harmony::bundle_installed(ctx.device.as_deref(), &bundle_name).ok()
    } else {
        None
    };
    let has_usb = usb_installed.is_some();
    if let Some(found) = usb_installed {
        take_over_after_installed_check(
            Some(PlatformType::Harmony),
            || {
                Ok(if found {
                    InstalledApp::Unreadable
                } else {
                    InstalledApp::Missing
                })
            },
            &bundle_name,
            ctx.device.as_deref().unwrap_or("the device"),
            || take_over_target_session(&ctx.project_root, platform_name),
        )?;
    } else {
        take_over_target_session(&ctx.project_root, platform_name)?;
        if ctx.installed.is_some() {
            println!(
                "  {} No USB HarmonyOS device detected — running in wireless mode (mDNS + PIN)",
                "•".cyan()
            );
        }
    }
    let harmony_platform = platform::harmony::HarmonyPlatform::new();
    let stop_requested = ctx.stop_requested.clone();
    let identity = pairing::load_or_create_identity()?;
    let devices_store = pairing::PairedDevicesStore::open_default()?;
    let has_paired_harmony = devices_store.has_any_for_platform("harmony")?;
    if ctx.installed.is_some() && !has_usb && !has_paired_harmony && ctx.background {
        return Err(NeedsPairingError::new("harmony").into());
    }
    // Bind every IPv4 interface so both USB reverse (`127.0.0.1`) and wireless LAN work.
    let (mut server, ports) = start_forwarded_server_lan(&ctx, platform_name)?;
    // Dialogs are driven over USB only, with `hdc shell uitest`.
    server.set_operator(super::operator::DialogOperator::new(
        "harmony",
        Some(Arc::new(super::operator::harmony::HarmonyBackend::new(
            super::operator::harmony::usb_serial(ctx.device.as_deref()),
            bundle_name.clone(),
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
            host_id: Some(bundle_name.clone()),
            cli_id: Some(identity.cli_id()),
            cli_key: Some(identity.cli_key_b64()),
            bootstrap: Some(usb_bootstrap.clone()),
        })
    };

    let open_window = !has_usb && !has_paired_harmony && pairing::is_interactive_stdin();
    let (pin_rx, _paired_rx) = server.enable_pairing_interactive(
        identity.clone(),
        Some(bundle_name.clone()),
        Some("harmony".to_string()),
        None,
        Some(usb_bootstrap.clone()),
        true,
        open_window,
    )?;

    let run_result = (|| -> Result<()> {
        // Set up hdc rport early for `--installed` when USB is attached so an
        // already-paired app reconnects immediately while embedded lxapps prepare.
        let early_forward = if ctx.installed.is_some() && has_usb {
            DevPortForward::harmony(ctx.device.as_deref(), ports).ok()
        } else {
            None
        };

        let platforms_to_build = vec![PlatformType::Harmony];
        prepare_dev_host_assets_with_pairing(
            &ctx,
            &server,
            &platforms_to_build,
            None,
            dev_pairing_cfg.as_ref(),
        )?;

        if let Some(installed) = ctx.installed {
            server.expect_installed_host();
            let _forward = early_forward;
            let _session_registration = log_store::register_session(
                &ctx.project_root,
                &session,
                platform_name,
                &host_ws_url,
            )?;
            if installed.launch && has_usb {
                println!("{}", "Launching app...".bold());
                // Path B: inject single-use bootstrap token via hdc shell aa start --ps lxDevBootstrap.
                if let Err(err) = harmony_platform.run(&RunConfig {
                    package_id: bundle_name.clone(),
                    application_id: None,
                    main_activity: None,
                    device_id: ctx.device.clone(),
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
                    bundle_name.cyan()
                );
            }
            print_mobile_dev_started("HarmonyOS", &[("Bundle", bundle_name.as_str())]);
            ctx.watch_embedded_lxapps(&mut server);
            wait_for_interrupt_with_pairing(stop_requested, &pin_rx)?;
            return finish_installed(&server);
        }

        // Step 1: Build
        println!("{}", "Step 1/4: Building...".bold());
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
                "harmony",
                &ctx.extra_native_features,
            ),
            resolved_env: ctx.resolved_env.clone(),
            skip_native_build: false,
            native_only: false,
        };

        let artifacts = harmony_platform.build(&build_config)?;
        let built_hap_path = artifacts.path().to_path_buf();

        println!();

        // Step 2: Install
        println!("{}", "Step 2/4: Installing...".bold());
        let install_config = InstallConfig {
            project_root: ctx.project_root.clone(),
            artifact_path: Some(built_hap_path.clone()),
            device_id: ctx.device.clone(),
            reinstall: ctx.reinstall,
            application_id: None,
            quiet: false,
        };

        harmony_platform.install(&install_config)?;

        println!();

        // Step 3: Port reverse
        println!("{}", "Step 3/4: Preparing dev connection...".bold());
        let _forward = DevPortForward::harmony(ctx.device.as_deref(), ports)?;

        println!();

        // Step 4: Launch app
        println!("{}", "Step 4/4: Launching app...".bold());
        let _session_registration =
            log_store::register_session(&ctx.project_root, &session, platform_name, &host_ws_url)?;

        let run_config = RunConfig {
            package_id: bundle_name.clone(),
            application_id: None,
            main_activity: None, // defaults to "EntryAbility" in harmony platform
            device_id: ctx.device.clone(),
            restart: false,
            dev_bootstrap: None,
        };

        harmony_platform.run(&run_config)?;

        print_mobile_dev_started("HarmonyOS", &[("Bundle", bundle_name.as_str())]);
        ctx.watch_embedded_lxapps(&mut server);
        wait_for_interrupt(stop_requested)?;
        Ok(())
    })();

    stop_dev_server(server, run_result)
}
