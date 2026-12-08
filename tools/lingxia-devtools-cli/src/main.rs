use anyhow::Result;
use clap::{Args, Parser, Subcommand};

mod client;
mod logs;
mod lxapp;
mod mock;
mod network;
mod network_devtools;
mod project;
mod runner;
mod screenshot;
mod status;
mod test;
mod test_bundle;
mod test_changed;
mod test_contract;
mod test_eval_check;
mod test_network;
mod test_offline;
mod test_preset;
mod test_report;
mod test_secrets;
mod test_select;
mod test_spec_check;
mod test_state;
mod test_visual;

use project::SessionSelector;

#[derive(Parser)]
#[command(name = "lxdev")]
#[command(
    about = "Drive the running app and the local desktop",
    long_about = None
)]
#[command(
    after_help = "lxdev never starts a session: start one with `lingxia dev` (or `lingxia dev \
                  --background` in scripts), end it with `lingxia dev stop`."
)]
#[command(version = env!("LXDEV_BUILD_VERSION"))]
struct Cli {
    /// Select the session: a name (`lingxia dev --name`), a target
    /// (android, ios, macos, harmony, windows, lxapp), `target@<project-dir>`,
    /// the # from `lxdev status`, or an id prefix. Without it: the session
    /// of this directory's project, else the only running session. Falls
    /// back to the LXDEV_SESSION env var
    #[arg(long, global = true, value_name = "SESSION")]
    session: Option<String>,

    /// Use the dev broker of this instance (`LINGXIA_RUNNER_INSTANCE`), as the
    /// `lingxia dev` that started the session did
    #[arg(long, global = true, value_name = "NAME")]
    instance: Option<String>,

    #[command(flatten)]
    output: lingxia_control_commands::output::OutputFlags,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// List running dev sessions; `--check` probes one and exits nonzero unless it is ready
    Status(StatusOptions),
    /// Read and follow the running app's logs
    Logs(logs::LogsOptions),
    /// Run the project's tests/*.test.ts in the running app
    // A variant's doc comment would override the struct's long_about.
    #[command(long_about = test::TEST_LONG_ABOUT)]
    Test(Box<test::TestOptions>),
    /// Choose who answers the running app's calls
    #[command(long_about = mock::LONG_ABOUT)]
    Mock(mock::MockOptions),
    /// See the running app's Logic network calls (fetch, SSE) and who
    /// answered them; not system packet capture (development hosts only)
    Network(network::NetworkOptions),
    /// Manage running lxapps: lifecycle, Logic eval, and navigation
    App(lxapp::AppOptions),
    /// Inspect and drive the current lxapp's pages (GPU View and WebView)
    Page(lxapp::PageOptions),
    /// Drive the running app's host windows, chrome, feedback overlay, and real OS gestures
    Host(lingxia_control_commands::app::AppOptions),
    /// Drive the running app's browser tabs
    Browser(lingxia_control_commands::browser::BrowserOptions),
    /// Set the simulated device, fold posture, orientation, appearance, and language
    Simulate(runner::RunnerOptions),
    /// Automate the local desktop OS (needs no session)
    Desktop(lingxia_control_commands::desktop::DesktopOptions),
}

#[derive(Args, Clone)]
struct StatusOptions {
    /// Probe the session, its host and its lxapp runtime; exit nonzero unless all are ready
    #[arg(long)]
    check: bool,
    /// With --check: the session to probe, as --session takes it
    #[arg(requires = "check", value_name = "SESSION")]
    session: Option<String>,
    /// Print JSON output: `{ "sessions": [...] }`, or with --check `{ "ready", "checks", ... }`
    #[arg(long)]
    json: bool,
}

fn main() {
    lingxia_control_commands::with_cli_stack(main_here);
}

fn main_here() {
    let args = std::env::args_os().collect::<Vec<_>>();
    let json_errors = args.iter().enumerate().any(|(index, arg)| {
        arg == "--json"
            || arg == "--pretty"
            || arg == "--jsonl"
            || arg == "--format=json"
            || arg == "--format=jsonl"
            || (arg == "--format"
                && args
                    .get(index + 1)
                    .is_some_and(|value| value == "json" || value == "jsonl"))
    });
    let pretty_errors = args.iter().any(|arg| arg == "--pretty");

    if let Err(err) = run() {
        if let Some(clap_err) = err.downcast_ref::<clap::Error>() {
            if matches!(
                clap_err.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            ) {
                let _ = clap_err.print();
                std::process::exit(0);
            }
            if !json_errors {
                let _ = clap_err.print();
                std::process::exit(2);
            }
        }

        let exit_code = if err.downcast_ref::<clap::Error>().is_some() {
            2
        } else {
            let mapped = lingxia_control_commands::guard::exit_code(&err);
            if mapped == 10 { 1 } else { mapped }
        };
        if json_errors {
            let code = if exit_code == 2 {
                "invalid_arguments"
            } else {
                "command_failed"
            };
            let causes = err
                .chain()
                .skip(1)
                .map(ToString::to_string)
                .collect::<Vec<_>>();
            let domain = command_error_domain(&err);
            let envelope = serde_json::json!({
                "error": {
                    "code": code,
                    "message": err.to_string(),
                    "causes": causes,
                    "exit_code": exit_code,
                    "domain": domain,
                }
            });
            let encoded = if pretty_errors {
                serde_json::to_string_pretty(&envelope)
            } else {
                serde_json::to_string(&envelope)
            };
            eprintln!("{}", encoded.unwrap_or_else(|_| envelope.to_string()));
        } else {
            eprintln!("Error: {err:#}");
        }
        std::process::exit(exit_code);
    }
}

fn run() -> Result<()> {
    let cwd = std::env::current_dir()?;
    let argv = test_preset::carry_last_failed(std::env::args_os().collect(), &cwd);
    let argv = test_preset::expand(argv, &cwd)?;
    let cli = match Cli::try_parse_from(&argv) {
        Ok(cli) => cli,
        Err(error) => match moved_command(&argv) {
            Some(hint) => anyhow::bail!(hint),
            None => return Err(error.into()),
        },
    };
    if let Some(instance) = &cli.instance {
        // SAFETY: set before any broker connection or worker thread starts.
        unsafe {
            std::env::set_var(
                lingxia_control_protocol::dev_session::broker::INSTANCE_ENV,
                instance,
            )
        };
    }
    let selector = SessionSelector {
        query: cli.session.or_else(|| std::env::var("LXDEV_SESSION").ok()),
    };
    let resolve = project::resolve_session;

    match cli.command {
        Commands::Browser(options) => {
            let info = resolve(&selector)?;
            let transport = client::DevSession::new(&info.ws_url);
            let context = lingxia_control_commands::browser::BrowserContext {
                transport: &transport,
                target: info.target.clone(),
            };
            lingxia_control_commands::browser::execute(&context, options)
        }
        Commands::App(options) => {
            let info = resolve(&selector)?;
            lxapp::execute_app(&info, options)
        }
        Commands::Page(options) => {
            let info = resolve(&selector)?;
            lxapp::execute_page(&info.ws_url, options)
        }
        Commands::Simulate(options) => {
            let info = resolve(&selector)?;
            runner::execute(&info, options)
        }
        Commands::Logs(options) => {
            let info = resolve(&selector)?;
            logs::execute(&info, options)
        }
        Commands::Status(options) => {
            let json = options.json || cli.output.is_json();
            if !options.check {
                return status::execute(json);
            }
            let selector = SessionSelector {
                query: options.session.or(selector.query),
            };
            if !status::check(&selector, json)? {
                std::process::exit(status::NOT_READY_EXIT);
            }
            Ok(())
        }
        // Local OS automation, no dev session. A development tool runs these
        // in its own process: a developer grants lxdev Accessibility once, and
        // there is no product to route to.
        Commands::Desktop(options) => {
            std::process::exit(lingxia_control_commands::desktop::execute(
                &lingxia_control_commands::desktop::Backend::Local,
                options,
            ))
        }
        Commands::Host(options) => {
            let info = resolve(&selector)?;
            let transport = client::DevSession::new(&info.ws_url);
            let context = lingxia_control_commands::app::AppContext {
                transport: &transport,
                target: lingxia_control_commands::app::host_platform(&transport, &info.target),
                session: Some(info.session_id.clone()),
            };
            lingxia_control_commands::app::execute(&context, options)
        }
        Commands::Mock(options) => {
            // Listing needs no session: it falls back to this directory's
            // project.
            let info = match resolve(&selector) {
                Ok(info) => Some(info),
                Err(err) if options.is_list() && project::is_no_session(&err) => None,
                Err(err) => return Err(err),
            };
            mock::execute(info.as_ref(), options)
        }
        Commands::Network(options) => {
            let info = resolve(&selector)?;
            network::execute(&info, options)
        }
        // Session test runner: the handler owns process exit (run state
        // becomes the exit code).
        Commands::Test(options) => dispatch_test(*options, &argv, &cwd, &selector),
    }
}

fn dispatch_test(
    mut options: test::TestOptions,
    argv: &[std::ffi::OsString],
    cwd: &std::path::Path,
    selector: &SessionSelector,
) -> Result<()> {
    match options.command.take() {
        Some(test::TestCommand::Report(report)) => test_report::execute(&report),
        Some(test::TestCommand::Presets(output)) => {
            let format = output.prepare()?;
            test_preset::list(
                cwd,
                format != test::OutputFormat::Text,
                output.pretty && format == test::OutputFormat::Json,
            )
        }
        Some(test::TestCommand::Args(args)) => {
            let run = parse_run_flags(&args.tokens)?;
            run.check_output()?;
            let sources = test_secrets::ArgSources::gather(std::env::vars(), run.secrets_file())?;
            test_preset::print_args(argv, run.machine(), run.pretty, &sources)
        }
        Some(test::TestCommand::Cancel(output)) => {
            let format = output.prepare()?;
            let info = project::resolve_session(selector)?;
            test::cancel(
                &info,
                format != test::OutputFormat::Text,
                output.pretty && format == test::OutputFormat::Json,
            )
        }
        Some(test::TestCommand::List(list)) => {
            let offline = list.offline;
            let run = list.into_run();
            run.check_output()?;
            let mut selection = test_select::select(&run.paths, cwd)?;
            if test::nothing_to_rerun(&run)? || test::nothing_changed(&run, &mut selection, cwd)? {
                return Ok(());
            }
            if offline {
                return test::list_offline(&run, &selection, true);
            }
            match project::resolve_session(selector) {
                Ok(info) => test::execute_list(&info, &run, &selection),
                Err(err) if selector.query.is_none() && project::is_no_session(&err) => {
                    test::list_offline(&run, &selection, false)
                }
                Err(err) if project::is_no_session(&err) => Err(err),
                Err(err) if test::looks_unreachable(&err) => {
                    Err(anyhow::anyhow!(test::NO_SESSION_HINT))
                }
                Err(err) if project::is_ambiguous(&err) => Err(anyhow::anyhow!(
                    "{err}\nOr read the tests from the source: `lxdev test list --offline`."
                )),
                Err(err) => Err(err),
            }
        }
        None => {
            let mut selection = test_select::select(&options.paths, cwd)?;
            if test::nothing_to_rerun(&options)?
                || test::nothing_changed(&options, &mut selection, cwd)?
            {
                return Ok(());
            }
            let info = match project::resolve_session(selector) {
                Ok(info) => info,
                Err(err) if project::is_no_session(&err) => {
                    // The start-and-test command first; then where sessions do run, if any.
                    let detail = err.to_string();
                    let elsewhere = detail
                        .strip_prefix(test::NO_SESSION_HINT)
                        .map(str::trim)
                        .unwrap_or_default();
                    return Err(if elsewhere.is_empty() {
                        anyhow::anyhow!(test::TEST_NO_SESSION_HINT)
                    } else {
                        anyhow::anyhow!("{}\n{elsewhere}", test::TEST_NO_SESSION_HINT)
                    });
                }
                Err(err) if test::looks_unreachable(&err) => {
                    return Err(anyhow::anyhow!(test::TEST_NO_SESSION_HINT));
                }
                Err(err) => return Err(err),
            };
            test::execute(&info, options, selection)
        }
    }
}

/// The command a pre-0.31 `lxdev` name became, spelled with the rest of `argv`: the old names
/// are gone, not aliased, but a script or note that still uses one learns where it went.
fn moved_command(argv: &[std::ffi::OsString]) -> Option<String> {
    let words: Vec<String> = argv
        .iter()
        .skip(1)
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    // Global options before the command; two take a value.
    let mut at = 0;
    while let Some(word) = words.get(at) {
        match word.as_str() {
            "--session" | "--instance" => at += 2,
            flag if flag.starts_with('-') => at += 1,
            _ => break,
        }
    }
    let sub = words.get(at + 1).map(String::as_str);
    // (old name, new name, where the words after the old name start)
    let (was, now, from) = match (words.get(at)?.as_str(), sub) {
        // `status` lists by itself; it has no `list`.
        ("session", Some("list")) => ("session list", "status", at + 2),
        ("session", _) => ("session", "status", at + 1),
        ("sessions", _) => ("sessions", "status", at + 1),
        ("doctor", _) => ("doctor", "status --check", at + 1),
        ("app", Some("doctor")) => ("app doctor", "status --check", at + 2),
        ("device", _) => ("device", "simulate", at + 1),
        ("runner", _) => ("runner", "simulate", at + 1),
        ("lxapp", Some("page")) => ("lxapp page", "page", at + 2),
        ("lxapp", Some("pages")) => ("lxapp pages", "page list", at + 2),
        ("lxapp", Some("aside")) => ("lxapp aside", "host aside", at + 2),
        ("lxapp", _) => ("lxapp", "app", at + 1),
        _ => return None,
    };
    // `runner set --id` was folded into `--preset`.
    let rest = words
        .get(from..)
        .unwrap_or_default()
        .iter()
        .map(|word| if word == "--id" { "--preset" } else { word })
        .collect::<Vec<_>>()
        .join(" ");
    Some(format!(
        "`lxdev {was}` is now `lxdev {now}`: lxdev {}",
        format!("{now} {rest}").trim_end()
    ))
}

/// `lxdev test args [flags]` — clap already took the word `args`; parse the
/// rest as a run so secret files and `--format` are known.
fn parse_run_flags(tokens: &[std::ffi::OsString]) -> Result<test::TestOptions> {
    let mut argv = vec![
        std::ffi::OsString::from("lxdev"),
        std::ffi::OsString::from("test"),
    ];
    argv.extend(tokens.iter().cloned());
    let cli = Cli::try_parse_from(&argv)?;
    let Commands::Test(options) = cli.command else {
        anyhow::bail!("lxdev test args takes the flags of a run");
    };
    if options.command.is_some() {
        anyhow::bail!("lxdev test args takes the flags of a run, not another subcommand");
    }
    Ok(*options)
}

fn command_error_domain(error: &anyhow::Error) -> Option<serde_json::Value> {
    error.chain().find_map(|cause| cause.downcast_ref::<client::CommandError>())
        .map(|error| serde_json::json!({ "code": error.code, "message": error.message, "data": error.data }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn json_errors_preserve_domains_through_context_layers() {
        let error = anyhow::Error::new(client::CommandError {
            code: "E_NOT_FOUND".into(),
            message: "page disposed".into(),
            data: Some(serde_json::json!({ "instanceId": "p-7" })),
        })
        .context("query page")
        .context("command failed");
        let domain = command_error_domain(&error).unwrap();
        assert_eq!(domain["code"], "E_NOT_FOUND");
        assert_eq!(domain["data"]["instanceId"], "p-7");
        assert!(command_error_domain(&anyhow::anyhow!("plain error")).is_none());
    }

    #[test]
    fn application_selectors_and_log_formats_have_one_spelling() {
        for args in [
            vec!["lxdev", "app", "info", "--app", "home"],
            vec!["lxdev", "logs", "--jsonl"],
            vec!["lxdev", "logs", "--color"],
        ] {
            assert!(Cli::try_parse_from(&args).is_ok(), "{args:?}");
        }
        assert!(Cli::try_parse_from(["lxdev", "logs", "--jsonl", "--color"]).is_err());
    }

    #[test]
    fn remote_control_options_are_not_exposed() {
        assert!(Cli::try_parse_from(["lxdev", "attach", "ws://host:39000"]).is_err());
        assert!(Cli::try_parse_from(["lxdev", "detach", "host"]).is_err());
        assert!(Cli::try_parse_from(["lxdev", "--ws", "ws://host:39000", "session"]).is_err());
    }

    #[test]
    fn the_host_surface_is_lxdev_host_and_app_is_gone() {
        for argv in [
            vec!["lxdev", "host", "windows", "--json"],
            vec!["lxdev", "host", "screenshot", "-o", "-"],
            vec!["lxdev", "host", "applink", "https://example.com/x"],
            vec!["lxdev", "--session", "demo", "host", "doctor"],
        ] {
            assert!(Cli::try_parse_from(&argv).is_ok(), "{argv:?}");
        }
        // Renamed without an alias: `app` is not a command any more.
        assert!(Cli::try_parse_from(["lxdev", "app", "windows"]).is_err());
    }

    #[test]
    fn test_report_needs_no_entry_or_session() {
        let cli = Cli::try_parse_from(["lxdev", "test", "report", "--failures"]).unwrap();
        let Commands::Test(options) = cli.command else {
            panic!("expected test command");
        };
        assert!(matches!(
            options.command,
            Some(test::TestCommand::Report(_))
        ));
    }

    #[test]
    fn session_lifecycle_commands_belong_to_lingxia() {
        assert!(Cli::try_parse_from(["lxdev", "stop", "windows"]).is_err());
        assert!(Cli::try_parse_from(["lxdev", "session", "stop", "windows"]).is_err());
    }

    #[test]
    fn status_lists_and_status_check_probes() {
        for argv in [
            vec!["lxdev", "status"],
            vec!["lxdev", "status", "--json"],
            vec!["lxdev", "status", "--check"],
            vec!["lxdev", "status", "--check", "ios", "--json"],
        ] {
            assert!(Cli::try_parse_from(&argv).is_ok(), "{argv:?}");
        }
        let cli = Cli::try_parse_from(["lxdev", "status", "--check", "ios"]).unwrap();
        let Commands::Status(options) = cli.command else {
            panic!("expected status command");
        };
        assert!(options.check);
        assert_eq!(options.session.as_deref(), Some("ios"));
        // A session to probe means nothing to the list.
        assert!(Cli::try_parse_from(["lxdev", "status", "ios"]).is_err());
        // Renamed without an alias.
        for old in ["sessions", "doctor", "device"] {
            assert!(Cli::try_parse_from(["lxdev", old]).is_err(), "{old}");
        }
        assert!(Cli::try_parse_from(["lxdev", "app", "doctor"]).is_err());
        assert!(Cli::try_parse_from(["lxdev", "simulate", "get", "--json"]).is_ok());
    }

    #[test]
    fn help_says_what_each_command_gives() {
        use clap::CommandFactory;
        let cli = Cli::command();
        assert_eq!(
            cli.get_about().unwrap().to_string(),
            "Drive the running app and the local desktop"
        );
        let about = |name: &str| {
            cli.find_subcommand(name)
                .and_then(|command| command.get_about())
                .map(ToString::to_string)
                .unwrap_or_default()
        };
        assert_eq!(
            about("test"),
            "Run the project's tests/*.test.ts in the running app"
        );
        assert_eq!(
            about("status"),
            "List running dev sessions; `--check` probes one and exits nonzero unless it is ready"
        );
        assert_eq!(about("mock"), "Choose who answers the running app's calls");
        let long_help = |name: &str| {
            Cli::command()
                .find_subcommand_mut(name)
                .map(|command| command.render_long_help().to_string())
                .unwrap_or_default()
        };
        assert!(long_help("test").contains("With no path, the run is lxdev.json"));
        assert!(long_help("mock").contains("The session has one scenario"));
        assert!(about("network").starts_with(
            "See the running app's Logic network calls (fetch, SSE) and who answered them; not \
             system packet capture"
        ));
        // Session lifecycle is `lingxia dev`'s: nothing here starts one.
        let mut help = Vec::new();
        Cli::command().write_long_help(&mut help).unwrap();
        let help = String::from_utf8(help).unwrap();
        assert!(help.contains("lxdev never starts a session"), "{help}");
        let names: Vec<&str> = cli.get_subcommands().map(|c| c.get_name()).collect();
        assert_eq!(
            names,
            [
                "status", "logs", "test", "mock", "network", "app", "page", "host", "browser",
                "simulate", "desktop"
            ]
        );
    }

    #[test]
    fn logs_accepts_dynamic_origin_and_rejects_removed_source_flags() {
        let cli = Cli::try_parse_from(["lxdev", "logs", "service.api", "--follow"]).unwrap();
        let Commands::Logs(options) = cli.command else {
            panic!("expected logs command");
        };
        assert_eq!(options.origin.as_deref(), Some("service.api"));
        assert!(options.follow);
        assert!(Cli::try_parse_from(["lxdev", "logs", "--source", "native"]).is_err());
        assert!(Cli::try_parse_from(["lxdev", "logs", "--wide"]).is_err());
    }

    #[test]
    fn browser_user_agent_commands_have_stable_cli_shapes() {
        let cli = Cli::try_parse_from([
            "lxdev",
            "browser",
            "ua",
            "set",
            "TestAgent/1.0",
            "--reload",
            "--json",
        ])
        .unwrap();
        let Commands::Browser(options) = cli.command else {
            panic!("expected browser command");
        };
        let lingxia_control_commands::browser::BrowserCommand::UserAgent(options) = options.command
        else {
            panic!("expected user-agent command");
        };
        assert!(options.json);
        assert!(!options.pretty);
        assert!(matches!(
            options.command,
            lingxia_control_commands::browser::UserAgentCommand::Set {
                user_agent,
                reload: true,
            } if user_agent == "TestAgent/1.0"
        ));

        assert!(
            Cli::try_parse_from(["lxdev", "browser", "ua", "show", "--json", "--pretty",]).is_err()
        );
        assert!(Cli::try_parse_from(["lxdev", "browser", "ua", "reset", "--reload"]).is_ok());
        // One name: the `user-agent` alias is gone.
        assert!(Cli::try_parse_from(["lxdev", "browser", "user-agent", "show"]).is_err());
        assert!(Cli::try_parse_from(["lxdev", "browser", "ua", "show", "--tab", "docs"]).is_err());
        assert!(
            Cli::try_parse_from(["lxdev", "browser", "ua", "configure", "TestAgent/1.0"]).is_err()
        );
    }

    #[test]
    fn test_command_accepts_directory_grep_and_forbid_only() {
        let cli =
            Cli::try_parse_from(["lxdev", "test", "tests/", "--grep", "home", "--forbid-only"])
                .unwrap();
        let Commands::Test(options) = cli.command else {
            panic!("expected test command");
        };
        assert_eq!(options.paths.len(), 1);
        assert_eq!(options.paths[0].path, std::path::PathBuf::from("tests/"));
        assert_eq!(options.grep.as_deref(), Some("home"));
        assert!(options.forbid_only);
    }

    #[test]
    fn network_commands_have_stable_cli_shapes() {
        for argv in [
            vec!["lxdev", "network", "status"],
            vec!["lxdev", "network", "status", "--json"],
            vec![
                "lxdev",
                "network",
                "capture",
                "start",
                "--match",
                "**/api/**",
            ],
            vec![
                "lxdev", "network", "capture", "stop", "r.json", "--redact", "x",
            ],
            vec!["lxdev", "network", "capture", "stop", "r.har"],
            vec!["lxdev", "network", "capture", "stop", "r.json", "r.har"],
        ] {
            assert!(Cli::try_parse_from(&argv).is_ok(), "{argv:?}");
        }
        assert!(
            Cli::try_parse_from(["lxdev", "network", "capture", "stop", "--har", "r.har"]).is_err()
        );
        assert!(Cli::try_parse_from(["lxdev", "network", "capture", "stop"]).is_err());
        assert!(
            Cli::try_parse_from([
                "lxdev", "network", "capture", "stop", "a.json", "b.har", "c"
            ])
            .is_err()
        );
        assert!(Cli::try_parse_from(["lxdev", "network", "record", "start"]).is_err());
        assert!(
            Cli::try_parse_from(["lxdev", "network", "capture", "stop", "--out", "x.json"])
                .is_err()
        );
        // Scenarios are `lxdev mock use` / `clear`.
        assert!(Cli::try_parse_from(["lxdev", "network", "scenario", "use", "s.json"]).is_err());
        assert!(Cli::try_parse_from(["lxdev", "network", "scenario", "clear"]).is_err());
    }

    #[test]
    fn mock_commands_have_stable_cli_shapes() {
        for argv in [
            vec!["lxdev", "mock"],
            vec!["lxdev", "mock", "status", "--json"],
            vec!["lxdev", "mock", "all"],
            vec!["lxdev", "mock", "all", "GET **/qoe/*", "orders.submit"],
            vec!["lxdev", "mock", "none", "--json"],
            vec!["lxdev", "mock", "none", "GET **/qoe/*"],
            vec!["lxdev", "mock", "list"],
            vec!["lxdev", "mock", "list", "--json"],
            vec!["lxdev", "mock", "use", "qoe/offline"],
            vec!["lxdev", "mock", "use", "wifi:offline", "--watch"],
            vec![
                "lxdev",
                "mock",
                "use",
                "tests/scenarios/offline.json",
                "--app",
                "app",
                "--json",
            ],
            vec!["lxdev", "mock", "clear"],
            vec!["lxdev", "mock", "reset", "--json"],
        ] {
            assert!(Cli::try_parse_from(&argv).is_ok(), "{argv:?}");
        }
        assert!(Cli::try_parse_from(["lxdev", "mock", "use"]).is_err());
        // A variant is named `name:variant`, never with a flag.
        assert!(Cli::try_parse_from(["lxdev", "mock", "use", "wifi", "--variant", "b"]).is_err());
        // Scenario states are `lxdev mock use|clear|list`; no `scenario` command.
        assert!(Cli::try_parse_from(["lxdev", "scenario", "list"]).is_err());
        let Commands::Mock(options) = Cli::try_parse_from(["lxdev", "mock", "list"])
            .unwrap()
            .command
        else {
            panic!("expected mock command");
        };
        assert!(options.is_list());
    }

    #[test]
    fn test_presets_parse_with_the_command_line() {
        let parse = |argv: &[&str]| {
            let Commands::Test(options) = Cli::try_parse_from(argv).unwrap().command else {
                panic!("expected test command");
            };
            options
        };
        // What `--preset ci` expands to, then the command line: a later
        // scalar wins, repeatables add up.
        let options = parse(&[
            "lxdev", "test", "--grep", "home", "--tag", "unit", "tests/", "--preset", "ci",
            "--grep", "checkout", "--tag", "!slow",
        ]);
        assert_eq!(options.preset.as_deref(), Some("ci"));
        assert_eq!(options.grep.as_deref(), Some("checkout"));
        // Neither needs an entry.
        assert!(matches!(
            parse(&["lxdev", "test", "presets"]).command,
            Some(test::TestCommand::Presets(_))
        ));
        assert!(matches!(
            parse(&["lxdev", "test", "args", "--preset", "ci"]).command,
            Some(test::TestCommand::Args(_))
        ));
        // Nor does a run: it has a default.
        assert!(parse(&["lxdev", "test"]).paths.is_empty());
        let options = parse(&[
            "lxdev",
            "test",
            "list",
            "a.test.ts:3",
            r"C:\x\b.test.ts:42",
            "dir/",
        ]);
        let Some(test::TestCommand::List(list)) = options.command else {
            panic!("expected list");
        };
        assert_eq!(
            list.paths
                .iter()
                .map(|p| (p.path.to_string_lossy().into_owned(), p.line))
                .collect::<Vec<_>>(),
            [
                ("a.test.ts".into(), Some(3)),
                (r"C:\x\b.test.ts".into(), Some(42)),
                ("dir/".into(), None)
            ]
        );
        assert!(Cli::try_parse_from(["lxdev", "test", "a.test.ts:0"]).is_err());
        assert!(Cli::try_parse_from(["lxdev", "test", "list", "--offline"]).is_ok());
        assert!(
            Cli::try_parse_from(["lxdev", "test", "list", "--offline", "--cancel-active"]).is_err()
        );
        assert!(Cli::try_parse_from(["lxdev", "test", "cancel"]).is_ok());
        assert!(Cli::try_parse_from(["lxdev", "test", "--cancel-active"]).is_ok());
    }

    #[test]
    fn version_names_the_build_commit() {
        use clap::CommandFactory;
        let version = Cli::command().get_version().unwrap().to_string();
        assert!(version.starts_with(env!("CARGO_PKG_VERSION")), "{version}");
        // Outside a git checkout the stamp is just the release version.
        if std::process::Command::new("git")
            .args(["rev-parse", "HEAD"])
            .output()
            .is_ok_and(|output| output.status.success())
        {
            assert!(version.contains(" ("), "{version}");
        }
    }

    #[test]
    fn a_pre_031_command_names_where_it_went() {
        let moved = |args: &[&str]| {
            let argv: Vec<std::ffi::OsString> = std::iter::once("lxdev")
                .chain(args.iter().copied())
                .map(Into::into)
                .collect();
            moved_command(&argv)
        };
        assert_eq!(
            moved(&["runner", "set", "--appearance", "dark"]).as_deref(),
            Some("`lxdev runner` is now `lxdev simulate`: lxdev simulate set --appearance dark")
        );
        assert_eq!(
            moved(&["--session", "h-app", "lxapp", "page", "tree"]).as_deref(),
            Some("`lxdev lxapp page` is now `lxdev page`: lxdev page tree")
        );
        assert_eq!(
            moved(&["lxapp", "eval", "1"]).as_deref(),
            Some("`lxdev lxapp` is now `lxdev app`: lxdev app eval 1")
        );
        assert_eq!(
            moved(&["runner", "set", "--id", "iphone-15"]).as_deref(),
            Some("`lxdev runner` is now `lxdev simulate`: lxdev simulate set --preset iphone-15")
        );
        assert_eq!(
            moved(&["session", "list", "--json"]).as_deref(),
            Some("`lxdev session list` is now `lxdev status`: lxdev status --json")
        );
        assert_eq!(
            moved(&["sessions"]).as_deref(),
            Some("`lxdev sessions` is now `lxdev status`: lxdev status")
        );
        assert_eq!(
            moved(&["doctor", "--json"]).as_deref(),
            Some("`lxdev doctor` is now `lxdev status --check`: lxdev status --check --json")
        );
        assert_eq!(
            moved(&["app", "doctor"]).as_deref(),
            Some("`lxdev app doctor` is now `lxdev status --check`: lxdev status --check")
        );
        assert_eq!(
            moved(&["device", "set", "--preset", "pad"]).as_deref(),
            Some("`lxdev device` is now `lxdev simulate`: lxdev simulate set --preset pad")
        );
        assert_eq!(moved(&["page", "tree"]), None);
        assert_eq!(moved(&["app", "eval", "1"]), None);
    }
}
