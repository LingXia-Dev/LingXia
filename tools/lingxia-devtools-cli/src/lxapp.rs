use crate::client;
use crate::project::SessionInfo;
use crate::screenshot;
use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use lingxia_control_protocol::methods;
use serde_json::{Value, json};
use std::path::Path;

#[derive(Args, Clone)]
#[command(disable_help_flag = true)]
pub struct LxAppOptions {
    #[arg(num_args = 0.., trailing_var_arg = true, allow_hyphen_values = true)]
    pub args: Vec<String>,
}

#[derive(Parser, Clone)]
#[command(name = "lxdev lxapp")]
#[command(about = "Inspect and drive the running app's lxapps and pages", long_about = None)]
struct LxAppCli {
    /// Select the session: a name, target, `target@<project-dir>`, an
    /// ordinal from `lxdev session`, or an id prefix. Falls back to
    /// LXDEV_SESSION
    #[arg(long, global = true, value_name = "SESSION")]
    session: Option<String>,

    #[command(subcommand)]
    command: LxAppCommand,
}

#[derive(Subcommand, Clone)]
pub enum LxAppCommand {
    /// List open lxapps
    List {
        /// Include closed/inactive runtime instances
        #[arg(long)]
        all: bool,
        /// Print pretty JSON
        #[arg(long)]
        pretty: bool,
    },
    /// Print the current lxapp
    Current {
        /// Print pretty JSON
        #[arg(long)]
        pretty: bool,
    },
    /// Report the selected session's automation capabilities
    Doctor {
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Print lxapp runtime summary
    Info {
        #[arg(long, default_value = "current")]
        app: String,
        /// Print pretty JSON
        #[arg(long)]
        pretty: bool,
    },
    /// Print configured lxapp pages
    Pages {
        #[arg(long, default_value = "current")]
        app: String,
        /// Print pretty JSON
        #[arg(long)]
        pretty: bool,
    },
    /// Inspect and automate lxapp pages
    Page(PageOptions),
    /// Navigate the lxapp runtime by page name
    Nav(NavOptions),
    /// Evaluate JavaScript in the lxapp logic runtime
    Eval {
        /// JavaScript expression, or a function body that uses return/await
        script: String,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Timeout in milliseconds
        #[arg(long, default_value_t = 5000)]
        timeout_ms: u64,
        /// Print pretty JSON
        #[arg(long)]
        pretty: bool,
    },
    /// Open an lxapp
    Open {
        appid: String,
        /// Initial page/path
        #[arg(long)]
        path: Option<String>,
        /// Lxapp channel: release or draft.
        /// Omitted: defaults to `release`.
        #[arg(long)]
        channel: Option<String>,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Close an lxapp
    Close {
        #[arg(long, default_value = "current")]
        app: String,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Restart an lxapp without rebuilding
    Restart {
        #[arg(long, default_value = "current")]
        app: String,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Uninstall an lxapp and its data
    Uninstall {
        #[arg(long, default_value = "current")]
        app: String,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Collapse or restore a shell aside slot
    Aside(AsideOptions),
}

#[derive(Args, Clone)]
pub struct AsideOptions {
    #[command(subcommand)]
    command: AsideCommand,
}

#[derive(Subcommand, Clone)]
pub enum AsideCommand {
    /// Collapse the aside slot to its tongue
    Collapse {
        /// Slot name (default: panel)
        #[arg(long, default_value = "panel")]
        slot: String,
        #[arg(long, default_value = "current")]
        app: String,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Restore a collapsed aside slot
    Restore {
        /// Slot name (default: panel)
        #[arg(long, default_value = "panel")]
        slot: String,
        #[arg(long, default_value = "current")]
        app: String,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
}

#[derive(Args, Clone)]
pub struct PageOptions {
    #[command(subcommand)]
    command: PageCommand,
}

#[derive(Args, Clone)]
pub struct NavOptions {
    #[command(subcommand)]
    command: NavCommand,
}

#[derive(Subcommand, Clone)]
pub enum NavCommand {
    /// Push a configured page (`--replace` replaces the current one), or switch to `--tab`
    Go(NavGoOptions),
    /// Clear the stack and open a fresh instance of a configured page
    Reset(PageNavOptions),
    /// Navigate back in the lxapp page stack
    Back(NavBackOptions),
}

#[derive(Args, Clone)]
pub struct NavGoOptions {
    /// Page name from lxapp.json
    #[arg(required_unless_present = "tab", conflicts_with = "tab")]
    page: Option<String>,
    /// Switch to this tab page instead
    #[arg(long, conflicts_with_all = ["replace", "params"])]
    tab: Option<String>,
    /// Replace the current page instead of pushing
    #[arg(long)]
    replace: bool,
    /// LxApp context; defaults to current
    #[arg(long, default_value = "current")]
    app: String,
    /// Page param pair; repeat for multiple keys
    #[arg(long = "param", value_name = "KEY=VALUE")]
    params: Vec<String>,
    /// Print JSON output
    #[arg(long)]
    json: bool,
}

#[derive(Args, Clone)]
pub struct PageNavOptions {
    /// Page name from lxapp.json
    page: String,
    /// LxApp context; defaults to current
    #[arg(long, default_value = "current")]
    app: String,
    /// Page param pair; repeat for multiple keys
    #[arg(long = "param", value_name = "KEY=VALUE")]
    params: Vec<String>,
    /// Print JSON output
    #[arg(long)]
    json: bool,
}

#[derive(Args, Clone)]
pub struct NavBackOptions {
    /// LxApp context; defaults to current
    #[arg(long, default_value = "current")]
    app: String,
    /// Number of pages to go back
    #[arg(long, default_value_t = 1)]
    delta: u32,
    /// Print JSON output
    #[arg(long)]
    json: bool,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum PageWaitState {
    Ready,
    Attached,
    Detached,
    Visible,
    Hidden,
    Enabled,
    Editable,
}

impl PageWaitState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Attached => "attached",
            Self::Detached => "detached",
            Self::Visible => "visible",
            Self::Hidden => "hidden",
            Self::Enabled => "enabled",
            Self::Editable => "editable",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum HudState {
    On,
    Off,
}

#[derive(Subcommand, Clone)]
pub enum PageCommand {
    /// Print the current page
    Current {
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Print pretty JSON
        #[arg(long)]
        pretty: bool,
    },
    /// List configured pages
    List {
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Print pretty JSON
        #[arg(long)]
        pretty: bool,
    },
    /// Print page status
    Info {
        /// Page name or runtime instance id; defaults to current page
        #[arg(long)]
        page: Option<String>,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Print pretty JSON
        #[arg(long)]
        pretty: bool,
    },
    /// Wait for page readiness or a DOM element state
    Wait {
        /// CSS selector; omit to wait for the lxapp page runtime to be ready
        #[arg(value_name = "SELECTOR")]
        selector: Option<String>,
        /// DOM state; defaults to ready without a selector and attached with one
        #[arg(long, value_enum)]
        state: Option<PageWaitState>,
        /// Wait for the nth matching element
        #[arg(long)]
        index: Option<usize>,
        /// Page name or runtime instance id; defaults to current page
        #[arg(long)]
        page: Option<String>,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Timeout in milliseconds
        #[arg(long, default_value_t = 5000)]
        timeout_ms: u64,
        /// Print pretty JSON
        #[arg(long)]
        pretty: bool,
    },
    /// Evaluate JavaScript in the page WebView
    Eval {
        /// JavaScript expression to evaluate in the page WebView
        script: String,
        /// Page name or runtime instance id; defaults to current page
        #[arg(long)]
        page: Option<String>,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Timeout in milliseconds
        #[arg(long, default_value_t = 5000)]
        timeout_ms: u64,
        /// Print pretty JSON
        #[arg(long)]
        pretty: bool,
    },
    /// Query element information in the page WebView
    Query {
        /// CSS selector of the element
        #[arg(value_name = "SELECTOR")]
        selector: String,
        /// Return every matching element
        #[arg(long)]
        all: bool,
        /// Return the nth matching element
        #[arg(long)]
        index: Option<usize>,
        /// Return full text/value instead of truncating
        #[arg(long)]
        full: bool,
        /// Maximum text/value characters to include
        #[arg(long, default_value_t = 4096)]
        max_text: usize,
        /// Page name or runtime instance id; defaults to current page
        #[arg(long)]
        page: Option<String>,
        /// The window feedback layer over the app's window (toast, dialogs) instead of a page
        #[arg(long, conflicts_with = "page")]
        feedback: bool,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Print pretty JSON
        #[arg(long)]
        pretty: bool,
    },
    /// Print the page's accessibility tree: role, name, test id, state and bounds in reading order
    Tree {
        /// Page name or runtime instance id; defaults to current page
        #[arg(long)]
        page: Option<String>,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Print pretty JSON
        #[arg(long)]
        pretty: bool,
    },
    /// Print a GPU page's presentation counters (frames, queue and eval time, image cache, reveal)
    /// and its frame pacing (frame time percentiles, dropped, jank, input to present)
    Frame {
        /// Page name or runtime instance id; defaults to current page
        #[arg(long)]
        page: Option<String>,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// How far back frame pacing reaches, in milliseconds (default 5000)
        #[arg(long)]
        window_ms: Option<u64>,
        /// Print pretty JSON
        #[arg(long)]
        pretty: bool,
    },
    /// Draw the renderer's frame-statistics HUD over a GPU page, or stop
    Hud {
        #[arg(value_enum)]
        state: HudState,
        /// Page name or runtime instance id; defaults to current page
        #[arg(long)]
        page: Option<String>,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
    },
    /// Find nodes in the accessibility tree by role and, optionally, exact name
    Find {
        /// Role, e.g. button, link, heading, textbox, listitem
        #[arg(value_name = "ROLE")]
        role: String,
        /// Accessible name, matched whole
        #[arg(long)]
        name: Option<String>,
        /// Page name or runtime instance id; defaults to current page
        #[arg(long)]
        page: Option<String>,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Print pretty JSON
        #[arg(long)]
        pretty: bool,
    },
    /// Click an element in the page WebView
    Click {
        /// CSS selector of the element
        #[arg(value_name = "SELECTOR")]
        selector: String,
        /// Click the nth matching element
        #[arg(long)]
        index: Option<usize>,
        /// Page name or runtime instance id; defaults to current page
        #[arg(long)]
        page: Option<String>,
        /// The window feedback layer over the app's window (toast, dialogs) instead of a page
        #[arg(long, conflicts_with = "page")]
        feedback: bool,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Type text into an element in the page WebView
    Type {
        /// CSS selector of the element
        #[arg(value_name = "SELECTOR")]
        selector: String,
        /// Text to type
        #[arg(value_name = "TEXT", allow_hyphen_values = true)]
        text: String,
        /// Type into the nth matching element
        #[arg(long)]
        index: Option<usize>,
        /// Page name or runtime instance id; defaults to current page
        #[arg(long)]
        page: Option<String>,
        /// The window feedback layer over the app's window (toast, dialogs) instead of a page
        #[arg(long, conflicts_with = "page")]
        feedback: bool,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Replace an element's current value in the page WebView
    Fill {
        /// CSS selector of the element
        #[arg(value_name = "SELECTOR")]
        selector: String,
        /// The new value
        #[arg(value_name = "TEXT", allow_hyphen_values = true)]
        text: String,
        /// Fill the nth matching element
        #[arg(long)]
        index: Option<usize>,
        /// Page name or runtime instance id; defaults to current page
        #[arg(long)]
        page: Option<String>,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Press a key in the page WebView
    Press {
        /// Key to press, e.g. Enter or a
        #[arg(value_name = "KEY")]
        key: String,
        /// Focus this CSS selector before pressing the key
        #[arg(value_name = "SELECTOR")]
        selector: Option<String>,
        /// Focus the nth matching element
        #[arg(long, requires = "selector")]
        index: Option<usize>,
        /// Page name or runtime instance id; defaults to current page
        #[arg(long)]
        page: Option<String>,
        /// The window feedback layer over the app's window (toast, dialogs) instead of a page
        #[arg(long, conflicts_with = "page")]
        feedback: bool,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Scroll the page DOM by a delta (finds the nearest scrollable container)
    Scroll {
        /// Horizontal delta in CSS pixels (positive = right)
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        dx: f64,
        /// Vertical delta in CSS pixels (positive = down)
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        dy: f64,
        /// Page name or runtime instance id; defaults to current page
        #[arg(long)]
        page: Option<String>,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Scroll the first matching DOM element into view
    ScrollTo {
        /// CSS selector to scroll into view
        #[arg(value_name = "SELECTOR")]
        selector: String,
        /// Page name or runtime instance id; defaults to current page
        #[arg(long)]
        page: Option<String>,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Navigate back in the lxapp page stack
    Back {
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Number of pages to go back
        #[arg(long, default_value_t = 1)]
        delta: u32,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Capture a PNG screenshot of an lxapp page's WebView
    Screenshot {
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Page name or runtime instance id; defaults to current
        #[arg(long, default_value = "current")]
        page: String,
        /// The window feedback layer over the app's window (toast, dialogs) instead of a page
        #[arg(long, conflicts_with = "page")]
        feedback: bool,
        /// Output path; use `-` for stdout. Default: .lingxia/screenshots/<app>-<page>-<ts>.png
        #[arg(long, short = 'o')]
        output: Option<String>,
        /// Print the JSON envelope instead of writing a PNG file
        #[arg(long)]
        json: bool,
    },
}

pub fn execute(project_root: &Path, info: &SessionInfo, options: LxAppOptions) -> Result<()> {
    let ws_url = info.ws_url.as_str();

    if options.args.is_empty() || is_top_level_help(&options.args) {
        print_dynamic_help(commands_for_project(project_root));
        return Ok(());
    }

    let parsed = parse_lxapp_cli(options.args)?;

    match parsed.command {
        LxAppCommand::List { all, pretty } => {
            let data =
                client::execute_command(ws_url, methods::lxapp::LIST, Some(json!({ "all": all })))?
                    .unwrap_or_else(|| json!([]));
            print_json(&data, pretty)?;
        }
        LxAppCommand::Current { pretty } => {
            let data = client::execute_command(ws_url, methods::lxapp::CURRENT, None)?
                .unwrap_or(Value::Null);
            print_json(&data, pretty)?;
        }
        LxAppCommand::Doctor { json } => execute_doctor(info, json)?,
        LxAppCommand::Info { app, pretty } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp::INFO,
                Some(json!({ "appid": app })),
            )?
            .unwrap_or(Value::Null);
            print_json(&data, pretty)?;
        }
        LxAppCommand::Pages { app, pretty } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp::PAGES,
                Some(json!({ "appid": app })),
            )?
            .unwrap_or(Value::Null);
            print_json(&data, pretty)?;
        }
        LxAppCommand::Page(options) => execute_page(ws_url, options)?,
        LxAppCommand::Nav(options) => execute_nav(ws_url, options)?,
        LxAppCommand::Eval {
            script,
            app,
            timeout_ms,
            pretty,
        } => {
            let app = if app.trim().eq_ignore_ascii_case("current") {
                let live = client::execute_command(
                    ws_url,
                    methods::lxapp::LIST,
                    Some(json!({ "all": false })),
                )?
                .unwrap_or_else(|| json!([]));
                let target = current_eval_target(&live)?;
                if let Some(warning) = &target.warning {
                    eprintln!("warning: {warning}");
                }
                target.appid
            } else {
                app
            };
            // stderr keeps stdout the bare result for scripts.
            eprintln!("lxapp: {app}");
            let data = client::execute_command(
                ws_url,
                methods::lxapp::EVAL,
                Some(json!({
                    "appid": app,
                    "script": script,
                    "timeout_ms": timeout_ms,
                })),
            )?
            .unwrap_or(Value::Null);
            print_eval_result(&data, pretty)?;
        }
        LxAppCommand::Open {
            appid,
            path,
            channel,
            json,
        } => {
            let mut payload = json!({
                "appid": appid,
                "path": path,
            });
            if let Some(channel) = channel {
                payload["channel"] = json!(channel);
            }
            let data = client::execute_command(ws_url, methods::lxapp::OPEN, Some(payload))?;
            if json {
                print_json(data.as_ref().unwrap_or(&json!({})), false)?;
            } else {
                let appid = data
                    .as_ref()
                    .and_then(|value| value.get("appid"))
                    .and_then(Value::as_str)
                    .context("lxapp.open response did not include appid")?;
                println!("{appid}");
            }
        }
        LxAppCommand::Close { app, json } => action(ws_url, methods::lxapp::CLOSE, app, json)?,
        LxAppCommand::Restart { app, json } => action(ws_url, methods::lxapp::RESTART, app, json)?,
        LxAppCommand::Uninstall { app, json } => {
            action(ws_url, methods::lxapp::UNINSTALL, app, json)?
        }
        LxAppCommand::Aside(options) => {
            let (slot, app, collapsed, json_out) = match options.command {
                AsideCommand::Collapse { slot, app, json } => (slot, app, true, json),
                AsideCommand::Restore { slot, app, json } => (slot, app, false, json),
            };
            let data = client::execute_command(
                ws_url,
                methods::lxapp::ASIDE,
                Some(json!({
                    "appid": app,
                    "slot": slot,
                    "collapsed": collapsed,
                })),
            )?;
            if json_out {
                print_json(data.as_ref().unwrap_or(&json!({})), false)?;
            } else {
                println!("{}", if collapsed { "collapsed" } else { "restored" });
            }
        }
    }

    Ok(())
}

impl LxAppOptions {
    /// Take a `--session` given after `lxapp` (its arguments are parsed
    /// here, not by the top-level command line).
    pub fn take_session(&mut self) -> Option<String> {
        let mut session = None;
        let mut rest = Vec::with_capacity(self.args.len());
        let mut tokens = std::mem::take(&mut self.args).into_iter();
        while let Some(token) = tokens.next() {
            if token == "--" {
                rest.push(token);
                rest.extend(tokens.by_ref());
                break;
            }
            if token == "--session" {
                session = tokens.next();
            } else if let Some(value) = token.strip_prefix("--session=") {
                session = Some(value.to_string());
            } else {
                rest.push(token);
            }
        }
        self.args = rest;
        session
    }
}

pub fn handle_pre_session(project_root: &Path, options: &LxAppOptions) -> Result<bool> {
    if options.args.is_empty() || is_top_level_help(&options.args) {
        print_dynamic_help(commands_for_project(project_root));
        return Ok(true);
    }

    match parse_lxapp_cli(options.args.clone()) {
        Ok(_) => Ok(false),
        Err(err) => {
            if let Some(clap_err) = err.downcast_ref::<clap::Error>()
                && matches!(
                    clap_err.kind(),
                    clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
                )
            {
                clap_err.print()?;
                return Ok(true);
            }
            Err(err)
        }
    }
}

fn execute_doctor(info: &SessionInfo, json: bool) -> Result<()> {
    let mut data = client::execute_command(&info.ws_url, methods::lxapp::DOCTOR, None)?
        .unwrap_or_else(|| json!({}));
    // The runtime doesn't know the CLI's session id; graft it on so the doctor
    // envelope is self-describing.
    if let Value::Object(map) = &mut data {
        map.insert("session_id".to_string(), json!(info.session_id));
    }

    if json {
        print_json(&data, false)?;
        return Ok(());
    }

    let get = |path: &[&str]| -> Option<&Value> {
        let mut cur = &data;
        for key in path {
            cur = cur.get(*key)?;
        }
        Some(cur)
    };
    let cap = |name: &str| -> String {
        match get(&["capabilities", name, "supported"]).and_then(Value::as_bool) {
            Some(true) => {
                let tier = get(&["capabilities", name, "tier"])
                    .and_then(Value::as_str)
                    .map(|t| format!(" ({t})"))
                    .unwrap_or_default();
                format!("yes{tier}")
            }
            _ => "no".to_string(),
        }
    };
    println!("session      {}", info.session_id);
    println!(
        "platform     {}",
        get(&["platform"]).and_then(Value::as_str).unwrap_or("-")
    );
    println!(
        "backend      {}",
        get(&["backend"]).and_then(Value::as_str).unwrap_or("-")
    );
    println!("page shot    {}", cap("page_screenshot"));
    println!("page input   {}", cap("page_input"));
    println!("runner       {}", cap("runner"));
    Ok(())
}

fn execute_nav(ws_url: &str, options: NavOptions) -> Result<()> {
    match options.command {
        NavCommand::Go(options) => {
            let (handler, page) = match (options.tab, options.page) {
                (Some(tab), _) => (methods::lxapp_nav::SWITCH_TAB, tab),
                (None, Some(page)) if options.replace => (methods::lxapp_nav::REDIRECT, page),
                (None, Some(page)) => (methods::lxapp_nav::TO, page),
                (None, None) => unreachable!("clap requires a page or --tab"),
            };
            execute_page_nav(
                ws_url,
                handler,
                PageNavOptions {
                    page,
                    app: options.app,
                    params: options.params,
                    json: options.json,
                },
            )?
        }
        NavCommand::Reset(options) => {
            execute_page_nav(ws_url, methods::lxapp_nav::RELAUNCH, options)?
        }
        NavCommand::Back(options) => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_nav::BACK,
                Some(json!({ "appid": options.app, "delta": options.delta })),
            )?;
            print_optional_json(data, options.json)?;
        }
    }
    Ok(())
}

fn execute_page_nav(ws_url: &str, handler: &str, options: PageNavOptions) -> Result<()> {
    let query = parse_query_pairs(&options.params)?;
    let data = client::execute_command(
        ws_url,
        handler,
        Some(json!({
            "appid": options.app,
            "page": options.page,
            "query": query,
        })),
    )?;
    print_optional_json(data, options.json)
}

fn execute_page(ws_url: &str, options: PageOptions) -> Result<()> {
    match options.command {
        PageCommand::Current { app, pretty } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::CURRENT,
                Some(json!({ "appid": app })),
            )?
            .unwrap_or(Value::Null);
            print_json(&data, pretty)?;
        }
        PageCommand::List { app, pretty } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::LIST,
                Some(json!({ "appid": app })),
            )?
            .unwrap_or(Value::Null);
            print_json(&data, pretty)?;
        }
        PageCommand::Info { page, app, pretty } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::INFO,
                Some(json!({ "appid": app, "page": page })),
            )?
            .unwrap_or(Value::Null);
            print_json(&data, pretty)?;
        }
        PageCommand::Wait {
            selector,
            state,
            index,
            page,
            app,
            timeout_ms,
            pretty,
        } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::WAIT,
                Some(json!({
                    "appid": app,
                    "page": page,
                    "selector": selector,
                    "state": state.map(PageWaitState::as_str),
                    "index": index,
                    "timeout_ms": timeout_ms,
                })),
            )?
            .unwrap_or(Value::Null);
            print_json(&data, pretty)?;
        }
        PageCommand::Eval {
            script,
            page,
            app,
            timeout_ms,
            pretty,
        } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::EVAL,
                Some(json!({
                    "appid": app,
                    "page": page,
                    "js": script,
                    "timeout_ms": timeout_ms,
                })),
            )?
            .unwrap_or(Value::Null);
            print_eval_result(&data, pretty)?;
        }
        PageCommand::Tree { page, app, pretty } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::TREE,
                Some(json!({ "appid": app, "page": page })),
            )?
            .unwrap_or(Value::Null);
            print_json(&data, pretty)?;
        }
        PageCommand::Frame {
            page,
            app,
            window_ms,
            pretty,
        } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::FRAME,
                Some(json!({ "appid": app, "page": page, "windowMs": window_ms })),
            )?
            .unwrap_or(Value::Null);
            print_json(&data, pretty)?;
        }
        PageCommand::Hud { state, page, app } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::HUD,
                Some(json!({ "appid": app, "page": page, "on": state == HudState::On })),
            )?
            .unwrap_or(Value::Null);
            print_json(&data, false)?;
        }
        PageCommand::Find {
            role,
            name,
            page,
            app,
            pretty,
        } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::TREE,
                Some(json!({ "appid": app, "page": page })),
            )?
            .unwrap_or(Value::Null);
            let found = find_in_tree(&data, &role, name.as_deref());
            print_json(&json!({ "count": found.len(), "items": found }), pretty)?;
        }
        PageCommand::Query {
            selector,
            all,
            index,
            full,
            max_text,
            page,
            feedback,
            app,
            pretty,
        } => {
            if all && index.is_some() {
                return Err(anyhow::anyhow!("pass either --all or --index, not both"));
            }
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::QUERY,
                Some(json!({
                    "appid": app,
                    "page": page,
                    "feedback": feedback,
                    "selector": selector,
                    "all": all,
                    "index": index,
                    "full": full,
                    "max_text": if full { Value::Null } else { json!(max_text) },
                })),
            )?
            .unwrap_or(Value::Null);
            print_json(&data, pretty)?;
        }
        PageCommand::Click {
            selector,
            index,
            page,
            feedback,
            app,
            json,
        } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::CLICK,
                Some(json!({
                    "appid": app,
                    "page": page,
                    "feedback": feedback,
                    "selector": selector,
                    "index": index,
                })),
            )?;
            print_optional_json(data, json)?;
        }
        PageCommand::Type {
            selector,
            text,
            index,
            page,
            feedback,
            app,
            json,
        } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::TYPE,
                Some(json!({
                    "appid": app,
                    "page": page,
                    "feedback": feedback,
                    "selector": selector,
                    "text": text,
                    "index": index,
                })),
            )?;
            print_optional_json(data, json)?;
        }
        PageCommand::Fill {
            selector,
            text,
            index,
            page,
            app,
            json,
        } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::FILL,
                Some(json!({
                    "appid": app,
                    "page": page,
                    "selector": selector,
                    "text": text,
                    "index": index,
                })),
            )?;
            print_optional_json(data, json)?;
        }
        PageCommand::Press {
            key,
            selector,
            index,
            page,
            feedback,
            app,
            json,
        } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::PRESS,
                Some(json!({
                    "appid": app,
                    "page": page,
                    "feedback": feedback,
                    "key": key,
                    "selector": selector,
                    "index": index,
                })),
            )?;
            print_optional_json(data, json)?;
        }
        PageCommand::Scroll {
            dx,
            dy,
            page,
            app,
            json,
        } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::SCROLL,
                Some(json!({
                    "appid": app,
                    "page": page,
                    "dx": dx,
                    "dy": dy,
                })),
            )?;
            print_optional_json(data, json)?;
        }
        PageCommand::ScrollTo {
            selector,
            page,
            app,
            json,
        } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::SCROLL_TO,
                Some(json!({
                    "appid": app,
                    "page": page,
                    "selector": selector,
                })),
            )?;
            print_optional_json(data, json)?;
        }
        PageCommand::Back { app, delta, json } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::BACK,
                Some(json!({ "appid": app, "delta": delta })),
            )?;
            print_optional_json(data, json)?;
        }
        PageCommand::Screenshot {
            app,
            page,
            feedback,
            output,
            json,
        } => {
            execute_page_screenshot(ws_url, app, (!feedback).then_some(page), output, json)?;
        }
    }

    Ok(())
}

fn execute_page_screenshot(
    ws_url: &str,
    app: String,
    page: Option<String>,
    output: Option<String>,
    json: bool,
) -> Result<()> {
    let feedback = page.is_none();
    let data = client::execute_command(
        ws_url,
        methods::lxapp_page::SCREENSHOT,
        Some(json!({ "appid": app, "page": page, "feedback": feedback })),
    )?
    .unwrap_or(Value::Null);

    if json {
        println!("{}", serde_json::to_string(&data)?);
        return Ok(());
    }

    let bytes = screenshot::decode_png_payload(&data, methods::lxapp_page::SCREENSHOT)?;
    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let app = data.get("appid").and_then(Value::as_str).unwrap_or(&app);
    let page = data
        .get("page")
        .and_then(Value::as_str)
        .filter(|page| !page.is_empty())
        .or_else(|| data.get("path").and_then(Value::as_str))
        .unwrap_or(page.as_deref().unwrap_or("feedback"));
    let app = screenshot::safe_component(app);
    let page = screenshot::safe_component(page);
    screenshot::write_png(output, format!("{app}-{page}-{ts}.png"), &bytes)
}

fn is_top_level_help(args: &[String]) -> bool {
    matches!(args, [arg] if arg == "--help" || arg == "-h" || arg == "help")
}

fn parse_lxapp_cli(args: Vec<String>) -> Result<LxAppCli> {
    let mut argv = Vec::with_capacity(args.len() + 1);
    argv.push("lxdev lxapp".to_string());
    argv.extend(args);
    LxAppCli::try_parse_from(argv).map_err(Into::into)
}

fn parse_query_pairs(pairs: &[String]) -> Result<Option<Value>> {
    if pairs.is_empty() {
        return Ok(None);
    }

    let mut query = serde_json::Map::new();
    for pair in pairs {
        let Some((key, value)) = pair.split_once('=') else {
            return Err(anyhow::anyhow!("--query must be KEY=VALUE"));
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(anyhow::anyhow!("--query key must not be empty"));
        }
        query.insert(key.to_string(), Value::String(value.to_string()));
    }

    Ok(Some(Value::Object(query)))
}

fn commands_for_project(project_root: &Path) -> &'static [&'static str] {
    if project_root.join("lxapp.json").exists() && !project_root.join("lingxia.yaml").exists() {
        &["doctor", "info", "pages", "page", "nav", "eval"]
    } else {
        &[
            "list",
            "current",
            "doctor",
            "info",
            "pages",
            "page",
            "nav",
            "eval",
            "open",
            "close",
            "restart",
            "uninstall",
        ]
    }
}

fn print_dynamic_help(commands: &[&str]) {
    println!("Inspect and drive the running app's lxapps and pages");
    println!();
    println!("Usage: lxdev lxapp <COMMAND>");
    println!();
    println!("Commands:");
    for command in commands {
        println!("  {:<12}{}", command, command_description(command));
    }
    println!("  help        Print this message or the help of the given command(s)");
    println!();
    println!("Options:");
    println!("      --session <SESSION>  Select the session (see `lxdev session`)");
    println!("  -h, --help               Print help");
    println!();
    println!("The simulated device, orientation and appearance are `lxdev runner`.");
}

fn command_description(command: &str) -> &'static str {
    match command {
        "list" => "List open lxapps",
        "current" => "Print the current lxapp",
        "doctor" => "Report the session's automation capabilities",
        "info" => "Print lxapp runtime summary",
        "pages" => "Print configured lxapp pages",
        "page" => "Inspect and automate lxapp pages",
        "nav" => "Navigate the lxapp runtime by page name",
        "eval" => "Evaluate JavaScript in the lxapp logic runtime",
        "open" => "Open an lxapp",
        "close" => "Close an lxapp",
        "restart" => "Restart an lxapp (without rebuilding)",
        "uninstall" => "Uninstall an lxapp and its data",
        _ => "",
    }
}

fn print_optional_json(data: Option<Value>, json: bool) -> Result<()> {
    if json {
        print_json(data.as_ref().unwrap_or(&json!({})), false)?;
    }
    Ok(())
}

fn action(ws_url: &str, handler: &str, app: String, json: bool) -> Result<()> {
    let data = client::execute_command(ws_url, handler, Some(json!({ "appid": app })))?;
    if json {
        print_json(data.as_ref().unwrap_or(&json!({})), false)?;
    }
    Ok(())
}

fn print_json(value: &Value, pretty: bool) -> Result<()> {
    if pretty {
        println!("{}", serde_json::to_string_pretty(value)?);
    } else {
        println!("{}", serde_json::to_string(value)?);
    }
    Ok(())
}

struct EvalTarget {
    appid: String,
    warning: Option<String>,
}

/// Pins `current` to one appid before the eval, so the printed app is the one it ran in.
fn current_eval_target(live: &Value) -> Result<EvalTarget> {
    let apps = live.as_array().map(Vec::as_slice).unwrap_or_default();
    let appid = |app: &Value| app["appid"].as_str().unwrap_or_default().to_string();
    let current = apps
        .iter()
        .find(|app| app["current"] == true)
        .map(appid)
        .context("no current lxapp; pass --app <appid>")?;
    let warning = (apps.len() > 1).then(|| {
        let ids: Vec<String> = apps.iter().map(appid).collect();
        format!(
            "{} lxapps are live ({}); ran in the current one, {current}. Pass --app to choose",
            apps.len(),
            ids.join(", ")
        )
    });
    Ok(EvalTarget {
        appid: current,
        warning,
    })
}

fn print_eval_result(data: &Value, pretty: bool) -> Result<()> {
    let Some(value) = data.get("value") else {
        return print_json(data, pretty);
    };
    if value.is_null() {
        return Ok(());
    }
    print_json(value, pretty)
}

/// Tree nodes with `role` (and exact `name`) in reading order, children left out.
fn find_in_tree(tree: &Value, role: &str, name: Option<&str>) -> Vec<Value> {
    fn walk(nodes: &Value, role: &str, name: Option<&str>, out: &mut Vec<Value>) {
        for node in nodes.as_array().into_iter().flatten() {
            if node["role"] == role && name.is_none_or(|name| node["name"] == name) {
                let mut found = node.clone();
                if let Some(object) = found.as_object_mut() {
                    object.remove("children");
                }
                out.push(found);
            }
            walk(&node["children"], role, name, out);
        }
    }
    let mut out = Vec::new();
    walk(&tree["nodes"], role, name, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eval_names_the_current_app_and_warns_when_several_are_live() {
        let one = json!([{ "appid": "showcase", "current": true }]);
        let target = current_eval_target(&one).unwrap();
        assert_eq!(target.appid, "showcase");
        assert!(target.warning.is_none());

        let two = json!([
            { "appid": "gallery", "current": true },
            { "appid": "showcase", "current": false },
        ]);
        let target = current_eval_target(&two).unwrap();
        assert_eq!(target.appid, "gallery");
        let warning = target.warning.unwrap();
        assert!(warning.contains("gallery, showcase"), "{warning}");
        assert!(warning.contains("--app"), "{warning}");

        let none = json!([{ "appid": "showcase", "current": false }]);
        assert!(current_eval_target(&none).is_err());
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn app_selectors_use_the_named_option() {
        assert!(parse_lxapp_cli(args(&["info", "--app", "home"])).is_ok());
        assert!(parse_lxapp_cli(args(&["info", "home"])).is_err());
    }

    #[test]
    fn nav_go_takes_a_page_or_a_tab_but_not_both() {
        let cli = parse_lxapp_cli(args(&[
            "nav", "go", "--tab", "profile", "--app", "demo", "--json",
        ]))
        .unwrap();
        let LxAppCommand::Nav(options) = cli.command else {
            panic!("expected nav command");
        };
        let NavCommand::Go(options) = options.command else {
            panic!("expected go command");
        };
        assert_eq!(options.tab.as_deref(), Some("profile"));
        assert_eq!(options.app, "demo");
        assert!(options.json);

        assert!(parse_lxapp_cli(args(&["nav", "go", "home", "--tab", "profile"])).is_err());
        assert!(parse_lxapp_cli(args(&["nav", "go", "--tab", "profile", "--replace"])).is_err());
        assert!(parse_lxapp_cli(args(&["nav", "go"])).is_err());
    }

    #[test]
    fn parses_page_wait_for_visible_element() {
        let cli = parse_lxapp_cli(args(&[
            "page",
            "wait",
            "#ready",
            "--state",
            "visible",
            "--index",
            "2",
            "--page",
            "home",
            "--timeout-ms",
            "9000",
        ]))
        .unwrap();

        let LxAppCommand::Page(options) = cli.command else {
            panic!("expected page command");
        };
        let PageCommand::Wait {
            selector,
            state,
            index,
            page,
            timeout_ms,
            ..
        } = options.command
        else {
            panic!("expected page wait command");
        };
        assert_eq!(selector.as_deref(), Some("#ready"));
        assert!(matches!(state, Some(PageWaitState::Visible)));
        assert_eq!(index, Some(2));
        assert_eq!(page.as_deref(), Some("home"));
        assert_eq!(timeout_ms, 9000);
    }

    #[test]
    fn page_wait_defaults_are_resolved_by_runtime() {
        let cli = parse_lxapp_cli(args(&["page", "wait"])).unwrap();
        let LxAppCommand::Page(options) = cli.command else {
            panic!("expected page command");
        };
        let PageCommand::Wait {
            selector,
            state,
            timeout_ms,
            ..
        } = options.command
        else {
            panic!("expected page wait command");
        };
        assert!(selector.is_none());
        assert!(state.is_none());
        assert_eq!(timeout_ms, 5000);
    }

    #[test]
    fn page_type_accepts_leading_hyphen_text() {
        let cli = parse_lxapp_cli(args(&["page", "type", "input", "-typed"])).unwrap();
        let LxAppCommand::Page(options) = cli.command else {
            panic!("expected page command");
        };
        assert!(matches!(
            options.command,
            PageCommand::Type { selector, text, .. } if selector == "input" && text == "-typed"
        ));
    }

    fn page_command(argv: &[&str]) -> PageCommand {
        let cli = parse_lxapp_cli(args(argv)).unwrap();
        let LxAppCommand::Page(options) = cli.command else {
            panic!("expected page command");
        };
        options.command
    }

    #[test]
    fn page_selectors_are_positional() {
        assert!(matches!(
            page_command(&["page", "click", "[data-testid=x]", "--index", "1"]),
            PageCommand::Click { selector, index: Some(1), .. } if selector == "[data-testid=x]"
        ));
        assert!(matches!(
            page_command(&["page", "fill", "input[type=\"email\"]", "a@b.c"]),
            PageCommand::Fill { selector, text, .. }
                if selector == "input[type=\"email\"]" && text == "a@b.c"
        ));
        assert!(matches!(
            page_command(&["page", "query", "li", "--all"]),
            PageCommand::Query { selector, all: true, .. } if selector == "li"
        ));
        assert!(matches!(
            page_command(&["page", "tree", "--pretty"]),
            PageCommand::Tree { pretty: true, .. }
        ));
        assert!(matches!(
            page_command(&["page", "frame", "--page", "home"]),
            PageCommand::Frame { page: Some(page), .. } if page == "home"
        ));
        assert!(matches!(
            page_command(&["page", "frame", "--window-ms", "2000"]),
            PageCommand::Frame {
                window_ms: Some(2000),
                ..
            }
        ));
        assert!(matches!(
            page_command(&["page", "hud", "on"]),
            PageCommand::Hud {
                state: HudState::On,
                ..
            }
        ));
        assert!(matches!(
            page_command(&["page", "find", "button", "--name", "Pay"]),
            PageCommand::Find { role, name: Some(name), .. } if role == "button" && name == "Pay"
        ));
        assert!(matches!(
            page_command(&["page", "scroll-to", "#end"]),
            PageCommand::ScrollTo { selector, .. } if selector == "#end"
        ));
        assert!(matches!(
            page_command(&["page", "press", "Enter", "input", "--index", "0"]),
            PageCommand::Press { key, selector: Some(selector), index: Some(0), .. }
                if key == "Enter" && selector == "input"
        ));
        assert!(matches!(
            page_command(&["page", "press", "Escape"]),
            PageCommand::Press { selector: None, .. }
        ));
        // The feedback layer is no page: `--feedback` stands in for `--page`.
        assert!(matches!(
            page_command(&["page", "press", "Escape", "--feedback"]),
            PageCommand::Press { feedback: true, .. }
        ));
        assert!(
            parse_lxapp_cli(args(&["page", "click", "x", "--feedback", "--page", "ui"])).is_err()
        );
        // `--index` picks among a selector's matches, so it needs one.
        assert!(parse_lxapp_cli(args(&["page", "press", "Enter", "--index", "1"])).is_err());
    }

    #[test]
    fn a_wrong_page_command_shows_its_usage() {
        for argv in [
            &["page", "click"][..],
            &["page", "fill", "input"],
            &["page", "click", "--css", "a"],
        ] {
            let Err(error) = parse_lxapp_cli(args(argv)) else {
                panic!("{argv:?} should be refused");
            };
            let clap = error.downcast_ref::<clap::Error>().expect("a usage error");
            let text = clap.render().to_string();
            assert!(text.contains("Usage: lxdev lxapp page "), "{text}");
            assert!(text.contains("<SELECTOR>"), "{text}");
        }
    }

    #[test]
    fn a_session_after_lxapp_selects_the_session() {
        let mut options = LxAppOptions {
            args: args(&["page", "--session", "macos", "query", "a"]),
        };
        assert_eq!(options.take_session().as_deref(), Some("macos"));
        assert_eq!(options.args, args(&["page", "query", "a"]));
        let mut options = LxAppOptions {
            args: args(&["eval", "--session=demo", "1"]),
        };
        assert_eq!(options.take_session().as_deref(), Some("demo"));
        assert_eq!(options.args, args(&["eval", "1"]));
        assert!(parse_lxapp_cli(args(&["eval", "--session", "x", "1"])).is_ok());
    }

    #[test]
    fn rejects_host_surface_commands() {
        assert!(parse_lxapp_cli(args(&["windows"])).is_err());
        assert!(parse_lxapp_cli(args(&["screenshot"])).is_err());
        assert!(parse_lxapp_cli(args(&["device"])).is_err());
        assert!(parse_lxapp_cli(args(&["page", "pointer"])).is_err());
        assert!(parse_lxapp_cli(args(&["page", "key"])).is_err());
    }

    #[test]
    fn parses_restart() {
        let cli = parse_lxapp_cli(args(&["restart", "--app", "demo", "--json"])).unwrap();

        let LxAppCommand::Restart { app, json } = cli.command else {
            panic!("expected restart command");
        };

        assert_eq!(app, "demo");
        assert!(json);
    }

    #[test]
    fn query_pairs_become_json_object() {
        let query = parse_query_pairs(&args(&["tab=account", "empty=", "encoded=a/b c"])).unwrap();

        assert_eq!(
            query,
            Some(json!({
                "tab": "account",
                "empty": "",
                "encoded": "a/b c",
            }))
        );
    }

    #[test]
    fn query_pairs_reject_missing_separator() {
        let err = parse_query_pairs(&args(&["tab"])).unwrap_err();
        assert!(err.to_string().contains("KEY=VALUE"));
    }

    #[test]
    fn find_walks_the_tree_in_reading_order_and_matches_names_whole() {
        let tree = json!({"nodes": [
            {"role": "button", "name": "Pay"},
            {"role": "list", "name": "", "children": [
                {"role": "button", "name": "Pay later"},
                {"role": "listitem", "name": "Water", "children": [{"role": "button", "name": "Pay"}]}
            ]}
        ]});
        assert_eq!(super::find_in_tree(&tree, "button", None).len(), 3);
        let pay = super::find_in_tree(&tree, "button", Some("Pay"));
        assert_eq!(pay.len(), 2);
        assert!(
            super::find_in_tree(&tree, "listitem", None)[0]
                .get("children")
                .is_none()
        );
    }
}
