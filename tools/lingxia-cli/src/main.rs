use anyhow::{Context, Result};
use clap::{Parser, error::ErrorKind};
use cli::{
    AccountAction, AuthLoginProvider, AuthLogoutProvider, Cli, Commands, DevAction, DeviceAction,
    GenCommand, I18nCommand, SilentExit, SkillAction, TemplateAction,
};
use project_context::ProjectContext;

mod appicon;
mod binding;
mod build_prepare;
mod cargo;
mod cli;
mod cli_config;
mod commands;
mod compat;
mod config;
mod dist_manifest;
mod embedded_js_digest;
// `gen` is a reserved keyword in Rust 2024 — escape it so the module name
// stays aligned with the user-facing `lingxia gen …` subcommand.
mod r#gen;
mod github;
mod host_assets;
mod host_identity;
mod http_client;
mod i18n;
mod lxapp;
mod native_features;
mod npm;
mod path_completion;
mod permission_cache;
mod pin;
mod platform;
mod preflight;
mod product_i18n;
mod project_context;
mod resolver;
mod runner_cache;
mod runtime;
mod sdk_cache;
mod sdk_text;
mod splash;
mod state_root;
mod theme;
mod toolchain;
mod update;
mod versions;
mod wallet;

fn main() {
    lingxia_control_protocol::dev_session::broker::keep_inherited_handles();
    // clap's derived command tree alone overflows Windows' 1 MiB main-thread
    // stack in a debug build.
    const CLI_STACK_BYTES: usize = 8 * 1024 * 1024;
    let outcome = std::thread::Builder::new()
        .name("cli".to_string())
        .stack_size(CLI_STACK_BYTES)
        .spawn(run)
        .map_err(|err| anyhow::anyhow!("spawn the command-line thread: {err}"))
        .and_then(|worker| match worker.join() {
            Ok(result) => result,
            Err(panic) => std::panic::resume_unwind(panic),
        });

    // Exit only after the worker thread has unwound so every RAII guard drops cleanly.
    match outcome {
        Ok(()) => {}
        Err(err) => {
            if let Some(exit) = err.downcast_ref::<SilentExit>() {
                std::process::exit(exit.0);
            }
            eprintln!("Error: {err:?}");
            std::process::exit(1);
        }
    }
}

/// Apply `-C` / `--cwd <DIR>` before delegating or dispatching commands.
fn change_working_directory(dir: &std::path::Path) -> Result<()> {
    std::env::set_current_dir(dir)
        .with_context(|| format!("cannot change directory to '{}'", dir.display()))
}

/// A renamed command names its replacement instead of running: there are no aliases.
fn run() -> Result<()> {
    let raw_args: Vec<String> = std::env::args().collect();

    let cli = match Cli::try_parse_from(&raw_args) {
        Ok(cli) => {
            if let Some(ref dir) = cli.cwd {
                change_working_directory(dir)?;
            }
            let delegate_args = cli::record_args(cli::strip_cwd_args(&raw_args));
            if let Some(code) = toolchain::delegate(&delegate_args)? {
                return Err(SilentExit(code).into());
            }
            cli
        }
        Err(err) => {
            // A pinned CLI answers for its project, `--help`/`--version` included, and may know
            // commands this one does not.
            let delegate_args = match cli::peek_cwd_arg(&raw_args) {
                Some((dir, stripped)) => {
                    change_working_directory(&dir)?;
                    stripped
                }
                None => raw_args.clone(),
            };
            if let Some(code) = toolchain::delegate(&delegate_args)? {
                return Err(SilentExit(code).into());
            }
            err.print()?;
            let exit_code = match err.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => 0,
                _ => 2,
            };
            return Err(SilentExit(exit_code).into());
        }
    };

    // Skipped for `upgrade`, which does this deliberately and with the user's
    // arguments: running both would download twice and race on the binary. Also
    // skipped for the internal helpers the CLI starts on its own -- each does
    // the one job it was started for, and a detached worker must never replace
    // the binary out from under the command that spawned it. JSON commands
    // must not emit updater output before their machine-readable result.
    // `gen` runs inside builds too (an SDK built from source calls it), where
    // replacing the binary or rewriting a project's skill mid-build is wrong.
    let is_gen = matches!(cli.command, Commands::Gen { .. });
    let replaced = !is_gen
        && !raw_args.iter().any(|arg| {
            matches!(
                arg.as_str(),
                "upgrade" | "__sync-skill" | "__refresh-templates" | "__pinned-cli" | "--json"
            )
        })
        && update::maybe_auto_update();

    // Every run reconciles the installed skill with the one this binary
    // carries, so the two cannot drift. `upgrade` and `__sync-skill` do it
    // themselves: one hands the job to the binary it just installed, the other
    // is that job.
    if !matches!(
        cli.command,
        Commands::SyncSkill { .. }
            | Commands::PinnedCli
            | Commands::Skill { .. }
            | Commands::RefreshTemplates { .. }
            | Commands::Upgrade { .. }
            | Commands::Gen { .. }
    ) {
        // The new binary already wrote its skill; this one would roll it back.
        if !replaced {
            pin::sync_project_skill_if_pinned();
            toolchain::sync_project_skill();
            // `dev` starts the developer's loop, so it installs what dependencies newly offer.
            commands::package_skills::sync_for_run(matches!(cli.command, Commands::Dev { .. }));
        }
        // Templates come from git, so this only reads state and hands any
        // fetching to a detached worker.
        commands::template_provider::refresh_due_in_background();
    }

    dispatch(cli.command)
}

fn dispatch(command: Commands) -> Result<()> {
    match command {
        Commands::Api { query, json } => commands::api::execute(&query, json)?,
        Commands::Version { verbose, json } => {
            commands::version::execute(verbose, json);
        }
        Commands::New {
            name,
            project_type,
            platform,
            package_id,
            languages,
            main,
            control,
            framework,
            no_app_service,
            icon,
            template,
            yes,
            no_git,
            template_args,
        } => {
            commands::new::execute(
                name,
                project_type,
                platform,
                package_id,
                languages,
                main,
                control,
                framework,
                no_app_service,
                icon,
                template,
                template_args,
                yes,
                no_git,
            )?;
        }
        Commands::Skill {
            action: SkillAction::Install { force },
        } => commands::skill::install(&std::env::current_dir()?, force)?,
        Commands::Ui { action } => commands::ui::execute(action)?,
        Commands::Template { action } => match action {
            TemplateAction::Add { source } => {
                commands::template_provider::execute_add(&source)?;
            }
            TemplateAction::List => commands::template_provider::execute_list()?,
            TemplateAction::Update { name } => {
                commands::template_provider::execute_update(name.as_deref())?;
            }
            TemplateAction::Remove { name } => {
                commands::template_provider::execute_remove(&name)?;
            }
        },
        Commands::Icon {
            icon_path,
            platform,
            background_color,
            legacy,
            foreground,
            output,
            size,
            preview,
            yes,
        } => {
            commands::icon::execute(
                icon_path,
                platform,
                background_color,
                legacy,
                foreground,
                output,
                size,
                preview,
                yes,
            )?;
        }
        Commands::Build {
            build_options,
            platform_options,
            platform,
            all_platforms,
            ipa,
            dmg,
            dist,
            msix,
            self_signed,
            native_only,
            no_typecheck,
        } => {
            if no_typecheck {
                lxapp::skip_typecheck();
            }
            commands::build::execute(commands::build::BuildExecuteOptions {
                release: build_options.release,
                android_abis: platform_options.android_abis,
                macos_arch: platform_options.macos_arch,
                progress: build_options.progress,
                platforms: platform,
                all_platforms,
                ipa,
                dmg,
                android_dist: dist,
                msix: msix || self_signed,
                self_signed,
                package: false,
                windows_formats: Vec::new(),
                native_only,
                env_version: build_options.env_version,
                extra_native_features: build_options.native_features,
                with_provider: build_options.with_provider,
                provider_path: build_options.provider_path,
            })?;
        }
        Commands::Check { dir, json } => {
            let dir = match dir {
                Some(dir) => dir,
                None => std::env::current_dir()?,
            };
            toolchain::refuse_other_pin(&dir)?;
            let host_problems = match config::LingXiaConfig::load(&dir) {
                Ok(host) => platform::ios::check_host(&dir, &host),
                Err(_) => Vec::new(),
            };
            let dir = ProjectContext::resolve_lxapp_or_hosted_subdir(&dir);
            if json {
                match lxapp::check_in_dir(&dir, host_problems, true) {
                    Ok(()) => {
                        println!("{}", serde_json::json!({ "ok": true, "problems": [] }));
                    }
                    Err(err) => {
                        let problems: Vec<serde_json::Value> = format!("{err:#}")
                            .split("\n\n")
                            .map(str::trim)
                            .filter(|block| !block.is_empty())
                            .map(|block| {
                                let mut lines = block.lines();
                                let first = lines.next().unwrap_or("");
                                let mut hints = Vec::new();
                                let mut details = Vec::new();
                                for line in lines {
                                    if let Some(hint) = line.trim().strip_prefix("hint:") {
                                        hints.push(hint.trim().to_string());
                                    } else {
                                        details.push(line.to_string());
                                    }
                                }
                                serde_json::json!({
                                    "message": first,
                                    "details": details,
                                    "hints": hints,
                                })
                            })
                            .collect();
                        println!(
                            "{}",
                            serde_json::json!({ "ok": false, "problems": problems })
                        );
                        return Err(SilentExit(1).into());
                    }
                }
            } else {
                lxapp::check_in_dir(&dir, host_problems, false)?;
            }
        }
        Commands::I18n {
            command: I18nCommand::Add { tag, dir },
        } => {
            let dir = match dir {
                Some(dir) => dir,
                None => std::env::current_dir()?,
            };
            toolchain::refuse_other_pin(&dir)?;
            let dir = ProjectContext::resolve_lxapp_or_hosted_subdir(&dir);
            lxapp::add_language(&dir, &tag)?;
            println!(
                "Added {tag}: i18n/{tag}.json; `lingxia check` lists the keys left to translate."
            );
        }
        Commands::Clean { deps, cache, json } => {
            commands::clean::execute(commands::clean::CleanOptions {
                deps,
                global_cache: cache,
                json,
            })?;
        }
        Commands::Package {
            package_options,
            platform,
            all_platforms,
        } => {
            commands::package::execute(commands::package::PackageExecuteOptions {
                android_abis: package_options.android_abis,
                macos_arch: package_options.macos_arch,
                progress: package_options.progress,
                platforms: platform,
                all_platforms,
                env_version: package_options.env_version,
                extra_native_features: package_options.native_features,
                with_provider: package_options.with_provider,
                provider_path: package_options.provider_path,
                android_dist: package_options.dist,
                formats: package_options.formats,
                msix: false,
                self_signed: package_options.self_signed,
            })?;
        }
        Commands::Device { action } => match action {
            DeviceAction::List { platform, json } => {
                commands::device::list_devices(platform, json)?;
            }
            DeviceAction::Install {
                artifact,
                device,
                platform,
                reinstall,
                quiet,
            } => {
                commands::install::execute(artifact, device, platform, reinstall, quiet)?;
            }
            DeviceAction::Uninstall {
                bundle_id,
                device,
                platform,
            } => {
                commands::device::uninstall(bundle_id.as_deref(), device, platform)?;
            }
            DeviceAction::Launch {
                bundle_id,
                device,
                platform,
                restart,
            } => {
                commands::device::launch(bundle_id.as_deref(), device, platform, restart)?;
            }
        },
        Commands::Dev { dev_options } => {
            let action = match dev_options.action {
                Some(DevAction::Stop { session }) => {
                    Some(commands::dev::DevSessionAction::Stop { session })
                }
                Some(DevAction::Pair { platform }) => {
                    Some(commands::dev::DevSessionAction::Pair { platform })
                }
                Some(DevAction::Devices { unpair }) => {
                    Some(commands::dev::DevSessionAction::Devices { unpair })
                }
                None => None,
            };
            commands::dev::execute(commands::dev::DevExecuteOptions {
                target: dev_options.target,
                release: dev_options.build_options.release,
                progress: dev_options.build_options.progress,
                device: dev_options.device,
                platform_arg: dev_options.platform,
                reinstall: dev_options.reinstall,
                build_only: dev_options.build_only,
                installed: dev_options
                    .no_build
                    .then_some(commands::dev::InstalledHost {
                        launch: !dev_options.no_launch,
                    }),
                env_version: dev_options.build_options.env_version,
                extra_native_features: dev_options.build_options.native_features,
                with_provider: dev_options.build_options.with_provider,
                provider_path: dev_options.build_options.provider_path,
                headless: dev_options.headless,
                background: dev_options.background,
                json: dev_options.json,
                fresh: dev_options.fresh,
                name: dev_options.name,
                mock: dev_options
                    .mock
                    .as_deref()
                    .and_then(lingxia_control_protocol::mock::MockMode::parse),
                host_theme: dev_options.host_theme,
                session: dev_options.session,
                open: !dev_options.no_open,
                action,
            })
            .map_err(|err| -> anyhow::Error {
                if err.is::<commands::dev::NeedsPairingError>() {
                    eprintln!("Error: {err}");
                    return SilentExit(commands::dev::pairing::EXIT_CODE_NEEDS_PAIRING).into();
                }
                err
            })?;
        }
        Commands::DevBroker => {
            use lingxia_control_protocol::dev_session::broker;
            broker::run_broker_as(Some(broker::BrokerBuild::current(env!(
                "CARGO_PKG_VERSION"
            ))))?;
        }
        #[cfg(target_os = "windows")]
        Commands::DevFocusWindow {
            executable,
            excluded_pids,
            state,
        } => {
            commands::dev::focus_windows_launch(
                std::path::Path::new(&executable),
                &excluded_pids,
                std::path::Path::new(&state),
            )?;
        }
        Commands::Doctor {
            platform,
            project,
            json,
        } => {
            if project {
                if json {
                    let (ok, payload) = compat::project_report_json(&std::env::current_dir()?);
                    println!("{payload}");
                    if !ok {
                        return Err(SilentExit(1).into());
                    }
                } else if !compat::print_project_report(&std::env::current_dir()?) {
                    return Err(SilentExit(1).into());
                }
            } else {
                commands::doctor::execute(platform, json)?;
            }
        }
        Commands::PinnedCli => {
            if let Some((dir, _)) = toolchain::pinned_dir(&std::env::current_dir()?)? {
                println!("{}", dir.display());
            }
        }
        Commands::SyncSkill { create } => {
            update::sync_installed_skill(create);
        }
        Commands::RefreshTemplates { slugs } => {
            commands::template_provider::refresh_now(&slugs);
        }
        Commands::Pin {
            reference,
            git,
            check,
            no_local,
        } => {
            let code = commands::pin::execute(commands::pin::PinArgs {
                reference,
                git,
                check,
                no_local,
            })?;
            if code != 0 {
                return Err(SilentExit(code).into());
            }
        }
        Commands::Upgrade {
            check,
            version,
            yes,
            cli_only,
        } => {
            let code = commands::upgrade::execute(check, version, yes, cli_only)?;
            if code != 0 {
                return Err(SilentExit(code).into());
            }
        }
        Commands::Account { action } => match action {
            AccountAction::Login { provider } => match *provider {
                AuthLoginProvider::Apple {
                    username,
                    password,
                    mode,
                    key_id,
                    issuer_id,
                    private_key_path,
                    team_id,
                    p12,
                    p12_password,
                    identity,
                    yes,
                } => {
                    commands::auth::apple_login(commands::auth::AppleLoginOptions {
                        username,
                        password,
                        mode,
                        key_id,
                        issuer_id,
                        private_key_path,
                        team_id,
                        p12,
                        p12_password,
                        identity,
                        yes,
                    })?;
                }
                AuthLoginProvider::Harmony {
                    mode,
                    client_id,
                    client_secret,
                    yes,
                } => {
                    commands::auth::harmony_login(commands::auth::HarmonyLoginOptions {
                        mode,
                        client_id,
                        client_secret,
                        yes,
                    })?;
                }
                AuthLoginProvider::Googleplay {
                    service_account_json,
                    yes,
                } => {
                    commands::auth::store_login(
                        "googleplay",
                        commands::auth::StoreLoginOptions {
                            service_account_json,
                            yes,
                            ..Default::default()
                        },
                    )?;
                }
                AuthLoginProvider::Xiaomi {
                    client_id,
                    client_secret,
                    yes,
                } => {
                    commands::auth::store_login(
                        "xiaomi",
                        commands::auth::StoreLoginOptions {
                            client_id,
                            client_secret,
                            yes,
                            ..Default::default()
                        },
                    )?;
                }
                AuthLoginProvider::Oppo {
                    client_id,
                    client_secret,
                    yes,
                } => {
                    commands::auth::store_login(
                        "oppo",
                        commands::auth::StoreLoginOptions {
                            client_id,
                            client_secret,
                            yes,
                            ..Default::default()
                        },
                    )?;
                }
                AuthLoginProvider::Honor {
                    client_id,
                    client_secret,
                    yes,
                } => {
                    commands::auth::store_login(
                        "honor",
                        commands::auth::StoreLoginOptions {
                            client_id,
                            client_secret,
                            yes,
                            ..Default::default()
                        },
                    )?;
                }
                AuthLoginProvider::Windows {
                    tenant,
                    client_id,
                    client_secret,
                    seller_id,
                    yes,
                } => {
                    commands::auth::store_login(
                        "windows",
                        commands::auth::StoreLoginOptions {
                            tenant,
                            client_id,
                            client_secret,
                            seller_id,
                            yes,
                            ..Default::default()
                        },
                    )?;
                }
                AuthLoginProvider::Lingxia { server, token, env } => {
                    commands::publish::publish_login(server, token, env)?;
                }
            },
            AccountAction::Logout { provider } => match provider {
                AuthLogoutProvider::Apple { team_id } => {
                    commands::auth::apple_logout(team_id)?;
                }
                AuthLogoutProvider::Harmony { client_id } => {
                    commands::auth::harmony_logout(client_id)?;
                }
                AuthLogoutProvider::Googleplay { identity } => {
                    commands::auth::store_logout("googleplay", identity)?;
                }
                AuthLogoutProvider::Xiaomi { identity } => {
                    commands::auth::store_logout("xiaomi", identity)?;
                }
                AuthLogoutProvider::Oppo { identity } => {
                    commands::auth::store_logout("oppo", identity)?;
                }
                AuthLogoutProvider::Honor { identity } => {
                    commands::auth::store_logout("honor", identity)?;
                }
                AuthLogoutProvider::Windows { identity } => {
                    commands::auth::store_logout("windows", identity)?;
                }
                AuthLogoutProvider::Lingxia { server, env } => {
                    commands::publish::publish_logout(server, env)?;
                }
            },
            AccountAction::Status { json } => {
                if !commands::auth::auth_status(json)? {
                    return Err(SilentExit(1).into());
                }
            }
            AccountAction::Forget { platform } => commands::auth::auth_forget(platform.name())?,
            AccountAction::List { provider } => commands::ds::execute(provider)?,
        },
        Commands::Store { action } => {
            commands::store::run(action)?;
        }
        Commands::Theme { command } => theme::run(command)?,
        Commands::Gen { command } => match command {
            GenCommand::I18n(config) => {
                r#gen::i18n::run(config)?;
            }
            GenCommand::Icons(config) => {
                r#gen::icons::run(config)?;
            }
            GenCommand::Types(config) => {
                r#gen::types::run(config)?;
            }
        },
        Commands::Publish { args } => {
            commands::publish::execute(commands::publish::PublishOptions {
                token: args.token,
                lingxia_server: args.lingxia_server,
                package: args.package,
                env: args.env,
                channel: args.channel,
                progress: args.progress,
                update_signing_key: args.update_signing_key,
                dry_run: args.dry_run,
            })?;
        }
    }

    Ok(())
}
