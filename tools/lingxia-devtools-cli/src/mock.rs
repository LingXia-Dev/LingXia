//! `lxdev mock`: who answers the running app's calls in a dev session,
//! outside any test run.
//!
//! - `all` / `none` switch between the app's `mocks/` handlers and the real
//!   backend, for everything or for named HTTP, native and Function targets.
//! - `use` puts the app into a scenario state on top (a file under
//!   `tests/scenarios/`, see [`lingxia_control_protocol::scenario`]), or
//!   leaves the active one when the file is invalid.
//! - `reset` restores the startup selection, no
//!   scenario, fresh handler state.
//!
//! The dev server makes each change on both sides of the session
//! (`session.mock.*`); this is its command line. All of it is live and session-scoped and affects later calls only. A
//! test run sees the selection (unless `lxdev test --mock` picks its own);
//! the scenario stands aside while one is active.

use crate::client::CommandError;
use crate::network;
use crate::project::SessionInfo;
use anyhow::{Result, anyhow};
use clap::{Args, Subcommand};
use lingxia_control_protocol::dev_session::broker::SessionContent;
use lingxia_control_protocol::methods::session::mock as method;
use lingxia_control_protocol::mock::{self, MockMode, companion as mock_protocol};
use lingxia_control_protocol::scenario::files::{self, Found, Loaded, Target};
use owo_colors::OwoColorize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The same under `use --watch`, which takes no `--restart`.
const WATCH_RELOAD_HINT: &str =
    "pages already loaded keep their data; `lxdev app restart` reloads them";

/// How often `--watch` looks at the file.
const WATCH_INTERVAL: Duration = Duration::from_millis(300);
/// How often it tries again while the session takes no change.
const WATCH_RETRY: Duration = Duration::from_secs(2);

/// The hint when nothing reached an installed scenario.
pub(crate) const IDLE_HINT: &str = "no request reached this scenario yet — the app may serve its \
     own cache; reload the page or `lxdev app restart`";

/// The hint after every change: it applies to later calls only.
pub(crate) const RELOAD_HINT: &str =
    "pages already loaded keep their data; `--restart` here or `lxdev app restart` reloads them";

/// `lxdev mock --help`.
pub(crate) const LONG_ABOUT: &str = "\
Who answers the running app's calls: mocks/ handlers, the real backend, or a scenario \
state on top (development hosts only).

  lxdev mock                         the selection, the scenario, hits and errors
  lxdev mock all | none [TARGET…]    live, until lxdev mock reset or the app disconnects
  lxdev mock use NAME[:VARIANT]      a scenario state on top
  lxdev mock clear                   drop the scenario
  lxdev mock reset                   startup selection, no scenario, fresh handlers

The session has one scenario. `use --app` chooses which lxapp's HTTP calls it \
answers; another use replaces it.";

#[derive(Args, Clone)]
pub struct MockOptions {
    #[command(subcommand)]
    command: Option<MockCommand>,
}

#[derive(Subcommand, Clone)]
enum MockCommand {
    /// Who answers now: the selection and where it comes from, the
    /// scenario, handler hits, unhandled calls and handler errors (also
    /// `lxdev mock` alone)
    Status {
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Answer with mocks: everything, or only these targets
    All {
        /// HTTP ('GET **/path'), native ('native notes.*') or Function
        /// (orders.submit) targets
        #[arg(value_name = "TARGET")]
        targets: Vec<String>,
        /// Then restart the lxapp, so its pages load through the change
        #[arg(long)]
        restart: bool,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Answer with the real backend: everything, or only these targets
    None {
        /// HTTP ('GET **/path'), native ('native notes.*') or Function
        /// (orders.submit) targets
        #[arg(value_name = "TARGET")]
        targets: Vec<String>,
        /// Then restart the lxapp, so its pages load through the change
        #[arg(long)]
        restart: bool,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Put the app into a scenario state on top (`name`, `name:variant`,
    /// or a file) until `clear`, another `use`, or the app disconnects
    Use {
        /// `name` or `name:variant` under tests/scenarios/ (without
        /// `.json`), or a file (`path.json:variant`)
        scenario: String,
        /// Which lxapp's HTTP calls this scenario answers (default: home,
        /// then current). The session has one scenario; another `use`
        /// replaces it
        #[arg(long = "app")]
        appid: Option<String>,
        /// Keep running and reinstall the scenario whenever the file is
        /// saved. Local validation errors keep the last version; a failed
        /// cross-end change blocks new Logic requests until mock clear.
        #[arg(long)]
        watch: bool,
        /// Then restart that lxapp, so its pages load through the change
        #[arg(long, conflicts_with = "watch")]
        restart: bool,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Drop the scenario state (the selection stays)
    Clear {
        /// Then restart the lxapp, so its pages load through the change
        #[arg(long)]
        restart: bool,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// The scenarios under tests/scenarios/ and their variants
    List {
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Restore the startup selection, no scenario, fresh
    /// handler state
    Reset {
        /// Then restart the lxapp, so its pages load through the change
        #[arg(long)]
        restart: bool,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
}

impl MockOptions {
    /// `list` needs no dev session.
    pub fn is_list(&self) -> bool {
        matches!(self.command, Some(MockCommand::List { .. }))
    }
}

// ------------------------------- discovery -------------------------------

/// The scenario directories of a session, most specific first: its content
/// directory, its project root, then the project of the current directory
/// when that lies inside either (a host project's embedded lxapp).
pub(crate) fn search_roots(info: &SessionInfo, cwd: &Path) -> Vec<PathBuf> {
    let mut bases = Vec::new();
    if let Some(SessionContent::Host { path } | SessionContent::LxApp { path }) = &info.content {
        bases.push(PathBuf::from(path));
    }
    bases.push(PathBuf::from(&info.project_root));
    let local = crate::test_bundle::find_project_root(cwd);
    let local = local.canonicalize().unwrap_or(local);
    if bases
        .iter()
        .any(|base| local.starts_with(base.canonicalize().unwrap_or_else(|_| base.clone())))
    {
        bases.push(local);
    }
    files::roots(bases)
}

/// `roots`, then those only the session knows: an attached lxapp's, or one the
/// host project embeds. What the Inspector lists is found here as well.
fn with_session_roots(mut roots: Vec<PathBuf>, ws: &str) -> Vec<PathBuf> {
    // Without an answer there are the local ones.
    let session = network::call(ws, method::SCENARIOS, None).unwrap_or_default();
    for root in session["roots"].as_array().into_iter().flatten() {
        let root = PathBuf::from(root.as_str().unwrap_or_default());
        let known = |other: &PathBuf| {
            *other == root
                || (other.canonicalize().ok())
                    .is_some_and(|other| Some(other) == root.canonicalize().ok())
        };
        if root.is_absolute() && !roots.iter().any(known) {
            roots.push(root);
        }
    }
    roots
}

/// Without a session: the project of the current directory.
pub(crate) fn local_roots(cwd: &Path) -> Vec<PathBuf> {
    files::roots(vec![crate::test_bundle::find_project_root(cwd)])
}

// ------------------------------- the session -------------------------------

/// Who answers now, on both sides.
pub(crate) fn status(ws: &str) -> Result<Value> {
    network::call(ws, method::STATUS, None)
}

/// One change, as the dev server makes it.
fn change(ws: &str, method: &str, mut params: Value) -> Result<Value> {
    params["timeout_ms"] = json!(method::CHANGE_TIMEOUT_MS);
    network::call(ws, method, Some(params))
}

/// `session.mock.use` of a file this command read.
fn use_params(loaded: &Loaded, target: &Target, appid: Option<&str>, restart: bool) -> Value {
    json!({
        "scenario": loaded.value,
        "source": target.source,
        "sourcePath": target.path.canonicalize().ok(),
        "variant": target.variant,
        "appid": appid,
        "restart": restart,
    })
}

/// Requests (and Function calls) that reached the active scenario.
pub(crate) fn reached(status: &Value) -> u64 {
    let requests = status["scenario"]["requests"].as_u64().unwrap_or(0);
    let functions: u64 = status["scenario"]["rules"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|rule| rule["kind"] == "function")
        .filter_map(|rule| rule["hits"].as_u64())
        .sum();
    requests + functions
}

// -------------------------------- --watch --------------------------------

/// What one look at the watched file found.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum WatchEvent {
    /// The file changed and installed.
    Installed(Value),
    /// The file changed but did not install; inspect status for a pending transition.
    Rejected(String),
    /// The session takes no change now; the save installs when it does.
    Waiting(String),
}

/// Whether the session would take the same change later: another one or a
/// test run is in the way.
fn refused_for_now(err: &anyhow::Error) -> bool {
    err.downcast_ref::<CommandError>().is_some_and(|command| {
        matches!(
            command.code.as_str(),
            method::BUSY | method::TEST_RUN_ACTIVE
        )
    })
}

/// Reinstall the file at `path` whenever its content changes, until `stop`.
/// `initial` is the content tried before watching and whether it installed;
/// `None` when that is still to do. A rejected save is tried again when it is
/// saved again: what was wrong may have been elsewhere.
pub(crate) fn watch(
    path: &Path,
    variant: Option<&str>,
    install: &dyn Fn(&Loaded) -> Result<Value>,
    initial: Option<(String, bool)>,
    intervals: (Duration, Duration),
    stop: &dyn Fn() -> bool,
    report: &mut dyn FnMut(WatchEvent),
) {
    let (interval, retry) = intervals;
    let saved_at = || {
        std::fs::metadata(path)
            .and_then(|file| file.modified())
            .ok()
    };
    let mut rejected = matches!(initial, Some((_, false))).then(saved_at);
    let preview = |loaded: &Loaded| loaded.file.resolve(variant).ok().map(|s| s.preview);
    let mut applied = initial
        .as_ref()
        .filter(|(_, ok)| *ok)
        .and_then(|(text, _)| files::parse_text(path, text).ok())
        .and_then(|file| preview(&file));
    let mut last = initial.map(|(text, _)| text);
    let mut waiting = false;
    while !stop() {
        std::thread::sleep(if waiting { retry } else { interval });
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let saved = saved_at();
        if last.as_deref() == Some(text.as_str()) && rejected.is_none_or(|at| at == saved) {
            waiting = false;
            continue;
        }
        let parsed = files::parse_text(path, &text);
        let next = parsed.as_ref().ok().and_then(preview);
        if next.is_some() && next == applied {
            rejected = None;
            waiting = false;
            last = Some(text);
            continue;
        }
        let installed = parsed
            .map_err(|err| anyhow!(err))
            .and_then(|loaded| install(&loaded));
        // A parse failure never reached the session. Only an attempted change
        // with an uncertain outcome invalidates our last confirmed preview.
        if installed.is_ok() {
            applied = next;
        } else if next.is_some()
            && let Err(err) = &installed
        {
            let kept = err.downcast_ref::<CommandError>().is_some_and(|e| {
                matches!(e.code.as_str(), "invalid_scenario" | "scenario_rejected")
            });
            if !kept && !refused_for_now(err) {
                applied = None;
            }
        }
        // This save is still owed.
        let refused = installed.as_ref().is_err_and(refused_for_now);
        if !refused {
            last = Some(text);
        } else if waiting {
            continue;
        }
        waiting = refused;
        // One that waits keeps what it was: the same text may be owed again.
        if !refused {
            rejected = installed.is_err().then_some(saved);
        }
        report(match installed {
            Ok(status) => WatchEvent::Installed(status),
            Err(err) if refused => WatchEvent::Waiting(format!("{err:#}")),
            Err(err) => WatchEvent::Rejected(format!("{err:#}")),
        });
    }
}

// ------------------------------ the selection ------------------------------

/// `7/12 mocked`, or `not switched — <why>`.
fn function_text(functions: &Value) -> String {
    if functions["applied"] == true {
        format!("{}/{} mocked", functions["mocked"], functions["total"])
    } else {
        format!(
            "not switched — {}",
            functions["reason"].as_str().unwrap_or("?")
        )
    }
}

/// What `lxdev mock all|none` prints: each half it switched, or why not.
fn select_lines(result: &Value) -> Vec<String> {
    let mut lines = Vec::new();
    if result["status"].is_object() {
        lines.extend(selection_lines(&result["status"]));
    } else if let Some(error) = result["statusError"].as_str() {
        lines.push(format!(
            "mock: {} — applied; the status cannot be read: {error}",
            result["http"]["mode"].as_str().unwrap_or("?")
        ));
    }
    if result["functions"].is_object() {
        lines.push(format!(
            "functions: {}",
            function_text(&result["functions"])
        ));
    }
    lines
}

/// The line for `all` with no handlers loaded: Functions may answer with
/// mocks, but HTTP calls fail. `None` otherwise.
pub(crate) fn blocked_without_handlers(mock: &Value) -> Option<String> {
    if mock["apps"].as_array().is_some_and(|apps| !apps.is_empty()) {
        return None;
    }
    let live = mock["live"]
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .find(|entry| entry["targets"].is_null())
        .map(|entry| &entry["mode"]);
    let whole = if mock["run"].is_string() {
        &mock["run"]
    } else {
        live.unwrap_or(&mock["baseline"])
    };
    if whole != "all" {
        return None;
    }
    Some(match live_targets(mock, "none") {
        None => "mock: all (no mocks/index.ts loaded, so the HTTP calls it covers fail)".into(),
        Some(live) => format!(
            "mock: all · live: {live} (no mocks/index.ts loaded, so the calls left to `all` fail)"
        ),
    })
}

/// The live targets that matter over the opposite whole value, newest first:
/// from the first of `mode` on. `None` without one, or where a test run has a
/// selection of its own.
fn live_targets(mock: &Value, mode: &str) -> Option<String> {
    let live = mock["live"]
        .as_array()
        .filter(|_| !mock["run"].is_string())?;
    let mut entries: Vec<String> = live
        .iter()
        .filter(|entry| entry["targets"].is_array())
        .skip_while(|entry| entry["mode"] != mode)
        .map(|entry| {
            let targets = entry["targets"].as_array().into_iter().flatten();
            let targets: Vec<&str> = targets.filter_map(Value::as_str).collect();
            format!(
                "{} {}",
                entry["mode"].as_str().unwrap_or("?"),
                targets.join(" ")
            )
        })
        .collect();
    entries.reverse();
    (!entries.is_empty()).then(|| entries.join(" over "))
}

/// `mock: <selection> · N handlers` per app (`<appid>: …` with several).
pub(crate) fn selection_lines(mock: &Value) -> Vec<String> {
    if let Some(line) = blocked_without_handlers(mock) {
        return vec![line];
    }
    let apps = mock["apps"].as_array().cloned().unwrap_or_default();
    if apps.is_empty() {
        return vec![match live_targets(mock, "all") {
            None => "mock: none (no mocks/ loaded)".to_string(),
            Some(live) => format!(
                "mock: none · live: {live} (no mocks/index.ts loaded, so the calls left to `all` \
                 fail)"
            ),
        }];
    }
    let several = apps.len() > 1;
    apps.iter()
        .map(|app| {
            let handlers = app["handlers"].as_u64().unwrap_or(0);
            format!(
                "mock: {}{} · {handlers} handler{}",
                if several {
                    format!("{}: ", app["appid"].as_str().unwrap_or("?"))
                } else {
                    String::new()
                },
                app["selection"].as_str().unwrap_or("?"),
                plural(handlers as usize)
            )
        })
        .collect()
}

/// `12:01:03` of an ISO time.
fn clock(iso: &Value) -> String {
    iso.as_str()
        .and_then(|text| text.split_once('T'))
        .map(|(_, time)| time.chars().take(8).collect())
        .unwrap_or_default()
}

/// The `lxdev mock` status block.
pub(crate) fn status_lines(status: &Value) -> Vec<String> {
    let mock = &status["mock"];
    let mut lines = selection_lines(mock);
    for failed in status["loadErrors"].as_array().into_iter().flatten() {
        let appid = &failed["appid"];
        let before =
            (mock["apps"].as_array().into_iter().flatten()).any(|app| app["appid"] == *appid);
        lines.insert(
            0,
            format!(
                "mocks/ of {} does not load{}: {}",
                appid.as_str().unwrap_or("?"),
                if before {
                    ", so what loaded before answers"
                } else {
                    ""
                },
                failed["error"].as_str().unwrap_or("?")
            ),
        );
    }
    if status["transitionPending"] == true {
        lines.insert(
            0,
            "network blocked: scenario transition incomplete; run lxdev mock clear before retrying"
                .into(),
        );
    }
    if !status["functionRulesLeft"].is_null() {
        let certain = status["functionRulesLeft"] == true;
        lines.insert(
            0,
            format!(
                "function rules of a cleared scenario {} answer; run lxdev mock clear again",
                if certain { "still" } else { "may still" }
            ),
        );
    }
    if status["testRun"] == true {
        lines.insert(
            0,
            "a test run is active; its answers cannot be changed until it ends".into(),
        );
    }
    if status["changing"] == true {
        lines.insert(
            0,
            "a mock change is in progress; this may show half of it".into(),
        );
    }
    lines.extend(functions_line(&status["functions"]));
    lines.push(
        match status
            .get("scenario")
            .filter(|scenario| scenario.is_object())
        {
            Some(scenario) => {
                let label = scenario["label"].as_str().unwrap_or("unnamed");
                let source = scenario["source"]
                    .as_str()
                    .filter(|source| *source != label)
                    .map(|source| format!(" ({source})"))
                    .unwrap_or_default();
                let rules: Vec<String> = scenario["rules"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|rule| match rule["hits"].as_u64() {
                        Some(hits) => format!("rule {} answered {hits}×", rule["index"]),
                        None => format!("rule {} answered ?×", rule["index"]),
                    })
                    .collect();
                format!("scenario: {label}{source} · {}", rules.join(", "))
            }
            None => "scenario: none".to_string(),
        },
    );
    for app in mock["apps"].as_array().into_iter().flatten() {
        let mut keys: Vec<(String, u64)> = app["keys"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|key| {
                (
                    key["key"].as_str().unwrap_or("").to_string(),
                    key["hits"].as_u64().unwrap_or(0),
                )
            })
            .collect();
        keys.sort_by_key(|(_, hits)| std::cmp::Reverse(*hits));
        let hit: Vec<String> = keys
            .iter()
            .filter(|(_, hits)| *hits > 0)
            .map(|(key, hits)| format!("{key} {hits}×"))
            .collect();
        let idle = keys.iter().filter(|(_, hits)| *hits == 0).count();
        let mut handlers = hit.join(" · ");
        if idle > 0 {
            if !handlers.is_empty() {
                handlers.push_str(" · ");
            }
            handlers.push_str(&if hit.is_empty() {
                format!("{idle} handler{} 0×", plural(idle))
            } else {
                format!("{idle} more 0×")
            });
        }
        lines.push(format!("handlers: {handlers}"));
        for key in app["keys"].as_array().into_iter().flatten() {
            if let Some(first) = key["hiddenBy"].as_str() {
                lines.push(format!(
                    "never answers: {} — {first} comes first and matches the same calls",
                    key["key"].as_str().unwrap_or("")
                ));
            }
        }
        for entry in app["unhandled"].as_array().into_iter().flatten() {
            let key = entry["key"]
                .as_str()
                .map(|key| format!(" — key it needs: {key}"))
                .unwrap_or_default();
            lines.push(format!(
                "unhandled: {} {} {}× (last {}){key}",
                entry["method"].as_str().unwrap_or(""),
                entry["url"].as_str().unwrap_or(""),
                entry["count"],
                clock(&entry["last"])
            ));
        }
        for entry in app["errors"].as_array().into_iter().flatten() {
            lines.push(format!(
                "errors: {} {}× — {} (last {})",
                entry["key"].as_str().unwrap_or(""),
                entry["count"],
                entry["message"].as_str().unwrap_or(""),
                clock(&entry["last"])
            ));
        }
        // Hits start over with the handler state (a load, a save under
        // `mocks/`, `lxdev mock reset`, each spec of a run).
        lines.push(format!(
            "handler state and hits since {} ({})",
            clock(&app["fresh"]["at"]),
            app["fresh"]["reason"].as_str().unwrap_or("load")
        ));
    }
    if status["suspended"] == true {
        lines.push(
            "(the live scenario stands aside while a test run is active; it answers again when the run ends)"
                .to_string(),
        );
    }
    lines
}

/// `functions: 7/12 mocked (orders.submit 3×) — live (…)`, or why they are
/// not known; `None` without a companion.
fn functions_line(functions: &Value) -> Option<String> {
    if let Some(reason) = functions["unavailable"].as_str() {
        return Some(format!("functions: {reason}"));
    }
    let status: mock_protocol::StatusResult = serde_json::from_value(functions.clone()).ok()?;
    let hits: Vec<String> = status
        .handlers
        .unwrap_or_default()
        .iter()
        .filter(|handler| handler.hits > 0)
        .map(|handler| format!("{} {}×", handler.function, handler.hits))
        .collect();
    let hits = if hits.is_empty() {
        String::new()
    } else {
        format!(" ({})", hits.join(", "))
    };
    Some(format!(
        "functions: {}/{} mocked{hits} — {}",
        status.mocked,
        status.total,
        function_layer(&status.owners)
    ))
}

/// Which layer decides the Function half, as the HTTP line names its own:
/// the highest active owner with entries (`test:…` over `dev` over the
/// `lingxia dev --mock` baseline over the companion's configured selection).
fn function_layer(owners: &[mock_protocol::OwnerStatus]) -> String {
    let rank = |owner: &str| match owner {
        "config" => Some(0),
        "baseline" => Some(1),
        mock::DEV_OWNER => Some(2),
        other if other.starts_with("test:") => Some(3),
        _ => None,
    };
    let deciding = owners
        .iter()
        .filter(|owner| owner.active && !owner.entries.is_empty())
        .filter_map(|owner| rank(&owner.owner).map(|rank| (rank, owner)))
        .max_by_key(|(rank, _)| *rank)
        .map(|(_, owner)| owner);
    let describe = |entry: &mock_protocol::Entry| match &entry.targets {
        Some(targets) if !targets.is_empty() => format!("{} {}", entry.mode, targets.join(" ")),
        _ => entry.mode.clone(),
    };
    let Some(owner) = deciding else {
        return "from the companion's config".to_string();
    };
    match owner.owner.as_str() {
        "config" => "from the companion's config".to_string(),
        "baseline" => format!(
            "from lingxia dev --mock {}",
            owner.entries.last().map(describe).unwrap_or_default()
        ),
        mock::DEV_OWNER => format!(
            "live ({})",
            owner
                .entries
                .iter()
                .map(|entry| format!("lxdev mock {}", describe(entry)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        _ => "test run".to_string(),
    }
}

/// What became of the pages already loaded.
fn print_reload(result: &Value, watching: bool) {
    match result["restarted"].as_str() {
        Some(appid) => println!("restarted {appid}"),
        None => eprintln!(
            "{} {}",
            "hint".cyan().bold(),
            if watching {
                WATCH_RELOAD_HINT
            } else {
                RELOAD_HINT
            }
        ),
    }
}

fn run_select(
    ws: &str,
    mode: MockMode,
    targets: &[String],
    restart: bool,
    json: bool,
) -> Result<()> {
    let result = change(
        ws,
        method::SELECT,
        json!({ "mode": mode, "targets": targets, "restart": restart }),
    )?;
    network::print(&result, json, |result| {
        for line in select_lines(result) {
            println!("{line}");
        }
        print_reload(result, false);
    })
}

// -------------------------------- command --------------------------------

/// `json`: asked for before a command, or without one.
pub fn execute(info: Option<&SessionInfo>, options: MockOptions, json: bool) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let roots = match info {
        Some(info) => with_session_roots(search_roots(info, &cwd), info.ws_url.as_str()),
        None => local_roots(&cwd),
    };
    let command = options.command.unwrap_or(MockCommand::Status { json });
    if let MockCommand::List { json } = command {
        return list(&roots, json);
    }
    let info = info
        .ok_or_else(|| anyhow!(lingxia_control_protocol::dev_session::select::NO_SESSION_HINT))?;
    let ws = info.ws_url.as_str();
    match command {
        MockCommand::List { .. } => unreachable!("handled above"),
        MockCommand::Status { json } => {
            let status = self::status(ws)?;
            network::print(&status, json, |status| {
                for line in status_lines(status) {
                    println!("{line}");
                }
                network::print_recording(status);
            })
        }
        MockCommand::All {
            targets,
            restart,
            json,
        } => run_select(ws, MockMode::All, &targets, restart, json),
        MockCommand::None {
            targets,
            restart,
            json,
        } => run_select(ws, MockMode::None, &targets, restart, json),
        MockCommand::Use {
            scenario,
            appid,
            watch: watching,
            restart,
            json,
        } => {
            let target = files::resolve(&scenario, &roots, &cwd).map_err(|err| anyhow!(err))?;
            crate::test::check_versions(info, &target.path)?;
            // The watch goes on from the very text installed here: a save in between is its first.
            let text = files::read_text(&target.path);
            let install = |loaded: &Loaded| {
                change(
                    ws,
                    method::USE,
                    use_params(loaded, &target, appid.as_deref(), restart),
                )
            };
            let installed = text
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|text| files::parse_text(&target.path, text))
                .map_err(|err| anyhow!(err))
                .and_then(|loaded| install(&loaded));
            let mut initial = text.ok().map(|text| (text, installed.is_ok()));
            let used = match installed {
                Ok(used) => used,
                // The watch says so, and installs it when it can.
                Err(err) if watching && refused_for_now(&err) => {
                    initial = None;
                    Value::Null
                }
                Err(err) if watching => {
                    print_watch(WatchEvent::Rejected(format!("{err:#}")), json);
                    Value::Null
                }
                Err(err) => return Err(err),
            };
            let there = !used.is_null();
            if there && watching && json {
                let mut used = used;
                print_watch(WatchEvent::Installed(used["status"].take()), json);
            } else if there {
                let mut value = used;
                value["source"] = json!(target.source);
                value["variant"] = json!(target.variant);
                value["path"] = json!(target.path.to_string_lossy());
                network::print(&value, json, |value| {
                    print_status(&value["status"]);
                    network::print_warning(&value["status"]);
                    eprintln!(
                        "{} the app answers from this scenario until `lxdev mock clear`, \
                         another `lxdev mock use` or `lxdev mock reset`, or until it disconnects",
                        "warning".yellow().bold()
                    );
                    print_reload(value, watching);
                })?;
            }
            if watching {
                eprintln!(
                    "watching {} — saving it installs the scenario{}; Ctrl-C stops watching (an \
                     installed scenario stays)",
                    target.path.display(),
                    if there { " again" } else { "" }
                );
                watch(
                    &target.path,
                    target.variant.as_deref(),
                    &|loaded| install(loaded).map(|mut used| used["status"].take()),
                    initial,
                    (WATCH_INTERVAL, WATCH_RETRY),
                    &|| false,
                    &mut |event| print_watch(event, json),
                );
            }
            Ok(())
        }
        MockCommand::Clear { restart, json } => {
            let result = change(ws, method::CLEAR, json!({ "restart": restart }))?;
            network::print(&result, json, |result| {
                let cleared = result["cleared"] == true;
                println!(
                    "{}",
                    if cleared {
                        "scenario cleared; the selection answers again"
                    } else {
                        "no scenario was active"
                    }
                );
                if cleared || restart {
                    print_reload(result, false);
                }
            })
        }
        MockCommand::Reset { restart, json } => {
            let result = change(ws, method::RESET, json!({ "restart": restart }))?;
            network::print(&result, json, |result| {
                println!("startup selection restored: no scenario, fresh handler state");
                if let Some(error) = result["statusError"].as_str() {
                    println!("the selection cannot be read: {error}");
                }
                if result["status"].is_object() {
                    for line in selection_lines(&result["status"]) {
                        println!("{line}");
                    }
                }
                let functions = &result["phases"]["functionSelection"]["result"];
                if let (Some(mocked), Some(total)) =
                    (functions["mocked"].as_u64(), functions["total"].as_u64())
                {
                    println!("functions: {mocked}/{total} mocked");
                }
                print_reload(result, false);
            })
        }
    }
}

/// With `json`, one line for each event of a watch, its first install included.
fn print_watch(event: WatchEvent, json: bool) {
    match event {
        WatchEvent::Installed(status) if json => {
            println!("{}", json!({ "event": "installed", "status": status }));
        }
        WatchEvent::Rejected(error) if json => {
            println!("{}", json!({ "event": "rejected", "error": error }));
        }
        WatchEvent::Waiting(reason) if json => {
            println!("{}", json!({ "event": "waiting", "reason": reason }));
        }
        WatchEvent::Installed(status) => {
            let label = status["scenario"]["label"].as_str().unwrap_or("scenario");
            let rules = status["scenario"]["rules"].as_array().map_or(0, Vec::len);
            println!("installed '{label}' ({rules} rule{})", plural(rules));
        }
        WatchEvent::Rejected(error) => eprintln!(
            "{} {error}\n  inspect `lxdev mock` before retrying",
            "error".red().bold()
        ),
        WatchEvent::Waiting(reason) => {
            eprintln!("{} {reason}", "waiting".yellow().bold());
        }
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

pub(crate) fn print_status(status: &Value) {
    match status
        .get("scenario")
        .filter(|scenario| scenario.is_object())
    {
        Some(scenario) => {
            let label = scenario["label"].as_str().unwrap_or("unnamed");
            let source = scenario["source"]
                .as_str()
                .filter(|source| *source != label)
                .map(|source| format!(" ({source})"))
                .unwrap_or_default();
            println!(
                "{} scenario '{label}'{source} for {} since {}",
                "ACTIVE".yellow().bold(),
                scenario["appid"].as_str().unwrap_or("?"),
                scenario["installedAt"].as_str().unwrap_or("?"),
            );
            for line in rule_lines(scenario) {
                println!("  {line}");
            }
            let requests = scenario["requests"].as_u64().unwrap_or(0);
            println!(
                "  {requests} request{} reached it",
                plural(requests as usize)
            );
            for request in scenario["lastRequests"].as_array().into_iter().flatten() {
                println!("  {}", request_line(request));
            }
            if status["suspended"] == true {
                println!(
                    "  (standing aside while a test run is active; it answers again when the run ends)"
                );
            } else if reached(status) == 0 {
                println!("  {} {IDLE_HINT}", "hint".cyan().bold());
            }
        }
        None => {
            println!("no scenario is active");
            network::print_last_cleared(status);
        }
    }
    network::print_recording(status);
}

/// `rule 1 GET **/wifi/main answered 2×` per rule.
pub(crate) fn rule_lines(scenario: &Value) -> Vec<String> {
    let rules = scenario["rules"].as_array().cloned().unwrap_or_default();
    let width = rules
        .iter()
        .map(|rule| rule["target"].as_str().unwrap_or("").len())
        .max()
        .unwrap_or(0);
    rules
        .iter()
        .map(|rule| {
            let target = rule["target"].as_str().unwrap_or("");
            let answered = match rule["hits"].as_u64() {
                Some(hits) => format!("answered {hits}×"),
                None => "answered ?× (the companion does not report)".to_string(),
            };
            let expired = if rule["installed"] == false {
                " (times used up)"
            } else {
                ""
            };
            format!(
                "rule {} {target:<width$}  {answered}{expired}",
                rule["index"],
                width = width
            )
        })
        .collect()
}

fn request_line(request: &Value) -> String {
    let answered = match request["rule"].as_u64() {
        Some(rule) => format!(
            "rule {rule} {}{}",
            request["action"].as_str().unwrap_or(""),
            request["status"]
                .as_u64()
                .map(|status| format!(" {status}"))
                .unwrap_or_default()
        ),
        None => "no rule matched → real".to_string(),
    };
    let mut line = format!(
        "{} {} {} → {answered}",
        request["time"].as_str().unwrap_or(""),
        request["method"].as_str().unwrap_or(""),
        request["url"].as_str().unwrap_or(""),
    );
    if let Some(no_match) = request["noMatch"].as_str() {
        line.push_str(&format!("\n    {no_match}"));
    }
    line
}

fn list(roots: &[PathBuf], json: bool) -> Result<()> {
    let found = files::discover(roots);
    let entries: Vec<Value> = found.iter().map(Found::to_json).collect();
    let shown: Vec<_> = roots.iter().map(|root| root.to_string_lossy()).collect();
    let value = json!({ "roots": shown, "scenarios": entries });
    network::print(&value, json, |_| {
        if found.is_empty() {
            let looked = roots
                .iter()
                .map(|root| root.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            println!("no scenarios in {looked}");
            return;
        }
        for line in list_lines(&found) {
            println!("{line}");
        }
    })
}

/// One line per usable `name` and `name:variant`.
pub(crate) fn list_lines(found: &[Found]) -> Vec<String> {
    let width = found
        .iter()
        .flat_map(Found::usable)
        .map(|name| name.len())
        .max()
        .unwrap_or(0);
    let mut lines = Vec::new();
    for found in found {
        let file = match &found.file {
            Ok(file) => file,
            Err(err) => {
                lines.push(format!(
                    "{:<width$}  {} {err}",
                    found.name,
                    "invalid".red(),
                    width = width
                ));
                continue;
            }
        };
        let about = match (&file.name, &file.description) {
            (Some(name), Some(description)) => format!("{name} — {description}"),
            (Some(text), None) | (None, Some(text)) => text.clone(),
            (None, None) => String::new(),
        };
        if file.usable_without_variant() {
            lines.push(format!(
                "{:<width$}  {} rule{}  {about}",
                found.name,
                file.rules.len(),
                plural(file.rules.len()),
                width = width
            ));
        } else if !about.is_empty() {
            lines.push(format!("{:<width$}  {about}", found.name, width = width));
        }
        for (name, variant) in &file.variants {
            let rules = variant.rules.len() + file.rules.len();
            lines.push(format!(
                "{:<width$}  {rules} rule{}  {}",
                format!("{}:{name}", found.name),
                plural(rules),
                [variant.name.as_deref(), variant.description.as_deref()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" · "),
                width = width
            ));
        }
    }
    lines
        .iter()
        .map(|line| line.trim_end().to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn json_is_taken_wherever_it_stands() {
        use clap::Parser;
        for args in [
            "lxdev --json mock list",
            "lxdev mock --json list",
            "lxdev mock list --json",
        ] {
            let cli = crate::Cli::try_parse_from(args.split(' ')).unwrap();
            let crate::Commands::Mock(options) = cli.command else {
                panic!("{args}");
            };
            assert!(
                matches!(options.command, Some(MockCommand::List { json: true })),
                "{args}"
            );
        }
        let cli = crate::Cli::try_parse_from(["lxdev", "mock", "--json"]).unwrap();
        assert!(cli.output.is_json());
    }

    #[test]
    fn search_roots_prefer_content_then_project_then_the_local_lxapp() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().canonicalize().unwrap();
        std::fs::write(project.join("lingxia.yaml"), "").unwrap();
        let lxapp = project.join("lxapp");
        write(&lxapp.join("package.json"), "{}");
        let info = SessionInfo {
            session_id: "s".into(),
            project_root: project.display().to_string(),
            content: Some(SessionContent::Host {
                path: project.display().to_string(),
            }),
            target: "macos".into(),
            pid: 1,
            started_at: 0,
            executable: String::new(),
            ws_url: "ws://127.0.0.1:1".into(),
            log_file: String::new(),
            output: None,
            name: None,
            build: None,
            attached: Vec::new(),
            extra: Default::default(),
        };
        assert_eq!(
            search_roots(&info, &lxapp),
            vec![
                project.join(files::SCENARIO_DIR),
                lxapp.join(files::SCENARIO_DIR)
            ]
        );
        let elsewhere = tempfile::tempdir().unwrap();
        assert_eq!(
            search_roots(&info, elsewhere.path()),
            vec![project.join(files::SCENARIO_DIR)]
        );
    }

    #[test]
    fn without_handlers_the_last_whole_value_decides_the_line() {
        for (mock, expected) in [
            (json!({ "apps": [] }), "mock: none (no mocks/ loaded)"),
            (
                json!({ "apps": [], "baseline": "all", "live": [] }),
                "mock: all (no mocks/index.ts loaded, so the HTTP calls it covers fail)",
            ),
            (
                json!({ "apps": [], "baseline": "all", "live": [
                    { "mode": "none" }, { "mode": "all", "targets": ["GET **/a"] }
                ] }),
                "mock: none · live: all GET **/a (no mocks/index.ts loaded, so the calls left to \
                 `all` fail)",
            ),
            (
                json!({ "apps": [], "baseline": "all", "live": [
                    { "mode": "none", "targets": ["GET **"] },
                    { "mode": "all", "targets": ["GET **/balance"] }
                ] }),
                "mock: all · live: all GET **/balance over none GET ** (no mocks/index.ts loaded, \
                 so the calls left to `all` fail)",
            ),
            (
                json!({ "apps": [], "live": [
                    { "mode": "none", "targets": ["GET **/c"] },
                    { "mode": "all", "targets": ["GET **/a", "GET **/b"] },
                    { "mode": "none", "targets": ["GET **"] }
                ] }),
                "mock: none · live: none GET ** over all GET **/a GET **/b (no mocks/index.ts \
                 loaded, so the calls left to `all` fail)",
            ),
            (
                json!({ "apps": [], "baseline": "all", "live": [], "run": "none" }),
                "mock: none (no mocks/ loaded)",
            ),
        ] {
            assert_eq!(selection_lines(&mock), [expected], "{mock}");
        }
    }

    #[test]
    fn restart_and_watch_exclude_each_other() {
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            mock: MockOptions,
        }
        let parse = |args: &[&str]| <Cli as clap::Parser>::try_parse_from(args).map(|cli| cli.mock);
        assert!(parse(&["mock", "use", "wifi", "--restart"]).is_ok());
        assert!(parse(&["mock", "use", "wifi", "--restart", "--watch"]).is_err());
    }

    #[test]
    fn the_status_block_says_who_answers_and_what_happened() {
        let status = json!({
            "mock": { "apps": [{
                "appid": "app", "handlers": 14,
                "selection": "all — from mocks/config.json · live: none 'GET **/qoe/*'; lxdev mock reset to return",
                "keys": [
                    { "key": "GET **/sub/locations/*/clients", "hits": 5 },
                    { "key": "DELETE **/sub/auth/sessions/current", "hits": 1 },
                    { "key": "GET **/a/*", "hits": 0 },
                    { "key": "GET **/a/1", "hits": 0, "hiddenBy": "GET **/a/*" }
                ],
                "unhandled": [{ "method": "GET", "url": "https://h/sub/insights/weekly", "key": "GET **/sub/insights/weekly", "count": 2, "last": "2026-09-26T12:01:03.000Z" }],
                "errors": [{ "key": "GET **/sub/locations/*/clients", "count": 1, "message": "Cannot read properties of undefined", "last": "2026-09-26T12:00:41.000Z" }],
                "fresh": { "reason": "reload", "at": "2026-09-26T12:01:03.000Z" }
            }] },
            "scenario": { "label": "qoe:degraded", "source": "tests/scenarios/qoe.json", "rules": [
                { "index": 1, "hits": 2 }, { "index": 2, "hits": 0 }
            ] },
            "functions": { "mocked": 7, "total": 12, "handlers": [
                { "function": "orders.submit", "mock": true, "hits": 3 },
                { "function": "orders.list", "mock": false, "hits": 0 }
            ] }
        });
        assert_eq!(
            status_lines(&status),
            [
                "mock: all — from mocks/config.json · live: none 'GET **/qoe/*'; lxdev mock reset \
                 to return · 14 handlers",
                "functions: 7/12 mocked (orders.submit 3×) — from the companion's config",
                "scenario: qoe:degraded (tests/scenarios/qoe.json) · rule 1 answered 2×, rule 2 \
                 answered 0×",
                "handlers: GET **/sub/locations/*/clients 5× · DELETE **/sub/auth/sessions/current \
                 1× · 2 more 0×",
                "never answers: GET **/a/1 — GET **/a/* comes first and matches the same calls",
                "unhandled: GET https://h/sub/insights/weekly 2× (last 12:01:03) — key it needs: \
                 GET **/sub/insights/weekly",
                "errors: GET **/sub/locations/*/clients 1× — Cannot read properties of undefined \
                 (last 12:00:41)",
                "handler state and hits since 12:01:03 (reload)",
            ]
        );

        let error = "mocks/index.ts: 2:16: Unexpected token";
        let failed = |apps: Value| {
            status_lines(&json!({
                "mock": { "apps": apps, "baseline": "none" },
                "loadErrors": [{ "appid": "app", "error": error }],
            }))
            .swap_remove(0)
        };
        assert_eq!(
            failed(status["mock"]["apps"].clone()),
            format!("mocks/ of app does not load, so what loaded before answers: {error}")
        );
        assert_eq!(
            failed(json!([])),
            format!("mocks/ of app does not load: {error}")
        );
    }

    const WIFI: &str = r#"{
        "name": "Wi-Fi",
        "rules": [{ "http": "GET **/wifi/clients", "json": [] }],
        "variants": {
            "b": { "description": "the B network", "rules": [
                { "http": "GET **/wifi/main", "json": { "ssid": "B" } }
            ] }
        }
    }"#;

    #[test]
    fn watch_installs_each_save_once_and_retries_one_the_session_refused_for_now() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wifi.json");
        std::fs::write(&path, WIFI).unwrap();
        // What each look finds, and how the session answers an install then.
        let steps: [(Option<String>, Option<&str>); 18] = [
            (Some(format!("  {WIFI}")), None),
            (Some(WIFI.replace("\"B\"", "\"B2\"")), None),
            // Unchanged: nothing to do.
            (None, None),
            (Some("{".into()), None),
            (None, None),
            // Repairing JSON without changing b must preserve its consumed rules.
            (Some(format!("  {}", WIFI.replace("\"B\"", "\"B2\""))), None),
            // Validation and companion rejection both leave B2 installed.
            (Some(WIFI.into()), Some("invalid_scenario")),
            (Some(WIFI.replace("\"B\"", "\"B2\"")), None),
            (Some(WIFI.into()), Some("scenario_rejected")),
            (Some(WIFI.replace("\"B\"", "\"B2\"")), None),
            // A run is active: reported once, tried again, then installed.
            (
                Some(WIFI.replace("\"B\"", "\"B3\"")),
                Some(method::TEST_RUN_ACTIVE),
            ),
            (None, Some(method::TEST_RUN_ACTIVE)),
            (None, None),
            (None, None),
            // Refused for good: not tried again.
            (Some(WIFI.into()), Some("scenario_rejected")),
            // Saved again as it is, during a run: owed until it is installed.
            (Some(WIFI.into()), Some(method::TEST_RUN_ACTIVE)),
            (None, Some(method::TEST_RUN_ACTIVE)),
            (None, None),
        ];
        let step = RefCell::new(0usize);
        let installs = RefCell::new(Vec::new());
        let mut events = Vec::new();
        watch(
            &path,
            Some("b"),
            &|loaded| {
                if let Some(code) = steps[*step.borrow() - 1].1 {
                    return Err(CommandError {
                        code: code.into(),
                        message: code.into(),
                        data: None,
                    }
                    .into());
                }
                let ssid = loaded.value["variants"]["b"]["rules"][0]["json"]["ssid"].clone();
                installs.borrow_mut().push(ssid);
                Ok(json!({}))
            },
            Some((WIFI.to_string(), true)),
            (Duration::from_millis(1), Duration::from_millis(1)),
            &|| {
                let mut step = step.borrow_mut();
                let Some((save, _)) = steps.get(*step) else {
                    return true;
                };
                if let Some(text) = save {
                    std::fs::write(&path, text).unwrap();
                    // Two saves are apart by more than a file system may tell.
                    let saved = std::fs::File::options().write(true).open(&path).unwrap();
                    let at = std::time::SystemTime::now() + Duration::from_secs(*step as u64);
                    saved.set_modified(at).unwrap();
                }
                *step += 1;
                false
            },
            &mut |event| events.push(event),
        );
        assert_eq!(*installs.borrow(), ["B2", "B3", "B"]);
        assert!(
            matches!(
                &events[..],
                [
                    WatchEvent::Installed(_),
                    WatchEvent::Rejected(broken),
                    WatchEvent::Rejected(_),
                    WatchEvent::Rejected(_),
                    WatchEvent::Waiting(_),
                    WatchEvent::Installed(_),
                    WatchEvent::Rejected(_),
                    WatchEvent::Waiting(_),
                    WatchEvent::Installed(_),
                ] if broken.contains("is not valid JSON")
            ),
            "{events:?}"
        );
    }

    #[test]
    fn watch_starts_with_the_install_that_was_refused_for_now() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wifi.json");
        std::fs::write(&path, WIFI).unwrap();
        // One that was rejected is tried again when it is saved again.
        for (initial, expected) in [
            (None, 1),
            (Some((WIFI.to_string(), true)), 0),
            (Some((WIFI.to_string(), false)), 1),
        ] {
            let looks = RefCell::new(0);
            let mut installed = 0;
            watch(
                &path,
                None,
                &|_| Ok(json!({})),
                initial,
                (Duration::from_millis(1), Duration::from_millis(1)),
                &|| {
                    if *looks.borrow() == 0 {
                        let saved = std::fs::File::options().write(true).open(&path).unwrap();
                        let at = saved.metadata().unwrap().modified().unwrap();
                        saved.set_modified(at + Duration::from_secs(5)).unwrap();
                    }
                    *looks.borrow_mut() += 1;
                    *looks.borrow() > 3
                },
                &mut |_| installed += 1,
            );
            assert_eq!(installed, expected);
        }
        let refused = |code: &str| {
            refused_for_now(
                &CommandError {
                    code: code.into(),
                    message: code.into(),
                    data: None,
                }
                .into(),
            )
        };
        assert!(refused(method::BUSY) && refused(method::TEST_RUN_ACTIVE));
        assert!(!refused("invalid_scenario"));
    }

    #[test]
    fn a_scenario_shows_what_reached_each_rule() {
        let status = json!({ "scenario": {
            "requests": 0,
            "rules": [
                { "index": 1, "target": "GET **/cart", "kind": "http", "hits": 0, "installed": true },
                { "index": 2, "target": "function orders.submit", "kind": "function", "hits": 3 }
            ]
        } });
        assert_eq!(reached(&status), 3);
        assert_eq!(
            rule_lines(&status["scenario"]),
            [
                "rule 1 GET **/cart             answered 0×",
                "rule 2 function orders.submit  answered 3×"
            ]
        );
        let idle =
            json!({ "scenario": { "requests": 0, "rules": [{ "kind": "http", "hits": 0 }] } });
        assert_eq!(reached(&idle), 0);
    }

    #[test]
    fn the_list_has_a_line_per_usable_name() {
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("wifi.json"), WIFI);
        write(
            &dir.path().join("only-variants.json"),
            r#"{ "variants": { "x": { "rules": [{ "http": "GET y", "status": 200 }] } } }"#,
        );
        let lines = list_lines(&files::discover(&[dir.path().to_path_buf()]));
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("wifi:b") && line.contains("2 rules  the B network")),
            "{lines:?}"
        );
        assert!(
            lines.contains(&"only-variants:x  1 rule".to_string()),
            "{lines:?}"
        );
        assert!(
            lines.contains(&"wifi             1 rule  Wi-Fi".to_string()),
            "{lines:?}"
        );
    }

    #[test]
    fn a_switch_says_what_each_half_did() {
        let status =
            json!({ "apps": [{ "handlers": 2, "selection": "all — from mocks/config.json" }] });
        assert_eq!(
            select_lines(&json!({
                "status": status,
                "functions": { "applied": true, "mocked": 7, "total": 12 },
            })),
            [
                "mock: all — from mocks/config.json · 2 handlers",
                "functions: 7/12 mocked"
            ]
        );
        assert_eq!(
            select_lines(&json!({
                "http": { "mode": "none" }, "statusError": "no status",
                "functions": { "applied": false, "reason": "this dev session has no companion" },
            })),
            [
                "mock: none — applied; the status cannot be read: no status",
                "functions: not switched — this dev session has no companion"
            ]
        );
        assert_eq!(functions_line(&Value::Null), None);
        assert_eq!(
            functions_line(&json!({ "unavailable": "it is rebuilding" })).unwrap(),
            "functions: it is rebuilding"
        );
    }

    #[test]
    fn the_function_half_names_the_layer_that_decides_it() {
        let owners = |value: Value| -> Vec<mock_protocol::OwnerStatus> {
            serde_json::from_value(value).unwrap()
        };
        assert_eq!(function_layer(&[]), "from the companion's config");
        assert_eq!(
            function_layer(&owners(json!([
                { "owner": "config", "active": true, "entries": [{ "mode": "none" }] },
                { "owner": "dev", "active": true, "entries": [{ "mode": "all" }] }
            ]))),
            "live (lxdev mock all)"
        );
        assert_eq!(
            function_layer(&owners(json!([
                { "owner": "dev", "active": true, "entries": [
                    { "mode": "all" },
                    { "mode": "none", "targets": ["orders.submit"] }
                ] }
            ]))),
            "live (lxdev mock all, lxdev mock none orders.submit)"
        );
        assert_eq!(
            function_layer(&owners(json!([
                { "owner": "config", "active": true, "entries": [{ "mode": "none" }] },
                { "owner": "baseline", "active": true, "entries": [{ "mode": "all" }] }
            ]))),
            "from lingxia dev --mock all"
        );
        // `dev` stands aside under a test run.
        assert_eq!(
            function_layer(&owners(json!([
                { "owner": "dev", "active": false, "entries": [{ "mode": "all" }] },
                { "owner": "test:5b0c", "active": true, "entries": [{ "mode": "none" }] }
            ]))),
            "test run"
        );
        assert_eq!(
            function_layer(&owners(json!([
                { "owner": "dev", "active": false, "entries": [{ "mode": "all" }] }
            ]))),
            "from the companion's config"
        );
    }
}
