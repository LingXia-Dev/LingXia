use crate::client;
use crate::project::SessionInfo;
use crate::screenshot;
use anyhow::{Context, Result};
use clap::{Args, Subcommand, ValueEnum};
use lingxia_control_protocol::methods;
use serde_json::{Value, json};

#[derive(Args, Clone)]
pub struct AppOptions {
    #[command(subcommand)]
    pub command: AppCommand,
}

#[derive(Subcommand, Clone)]
pub enum AppCommand {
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
    /// Print lxapp runtime summary
    Info {
        #[arg(long, default_value = "current")]
        app: String,
        /// Print pretty JSON
        #[arg(long)]
        pretty: bool,
    },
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
    /// Uninstall an lxapp and delete its data (requires `--allow-destructive`)
    Uninstall {
        #[arg(long, default_value = "current")]
        app: String,
        /// Confirm deleting the app and all of its stored data
        #[arg(long)]
        allow_destructive: bool,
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
    /// Print the page in front: a native-opened plugin page over the window, else the current page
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
    /// Wait for page readiness or an element state (GPU View or WebView)
    Wait {
        /// Selector; omit to wait for the lxapp page runtime to be ready
        #[arg(value_name = "SELECTOR")]
        selector: Option<String>,
        /// Element state; defaults to ready without a selector and attached with one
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
    /// Evaluate JavaScript in the page (WebView only; use `lxdev app eval` for Logic)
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
    /// Query element information in the page (GPU View or WebView)
    Query {
        /// Selector of the element
        #[arg(value_name = "SELECTOR")]
        selector: String,
        /// Return every matching element
        #[arg(long, conflicts_with = "index")]
        all: bool,
        /// Return the nth matching element
        #[arg(long, conflicts_with = "all")]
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
    /// Outline the page as `browser snapshot` does: roles, names, states and a ref for every
    /// node to act on (GPU View or WebView)
    Snapshot {
        /// Snapshot only the subtree of this ref
        #[arg(long = "ref", value_name = "REF", conflicts_with = "css")]
        reference: Option<String>,
        /// Snapshot only the subtree of this selector's match
        #[arg(long)]
        css: Option<String>,
        /// The nth match of --css
        #[arg(long, requires = "css")]
        index: Option<usize>,
        /// Only nodes of this role (e.g. button, link, heading, textbox), flat
        #[arg(long)]
        role: Option<String>,
        /// Only nodes with exactly this accessible name, flat
        #[arg(long)]
        name: Option<String>,
        /// text (default), json, or both
        #[arg(long, value_parser = ["text", "json", "both"])]
        format: Option<String>,
        #[arg(long)]
        max_nodes: Option<u32>,
        #[arg(long)]
        max_chars: Option<u32>,
        /// Print only what changed since the previous snapshot
        #[arg(long)]
        since_last: bool,
        /// Page name or runtime instance id; defaults to current page
        #[arg(long, conflicts_with = "feedback")]
        page: Option<String>,
        /// The window feedback layer over the app's window (toast, dialogs) instead of a page
        #[arg(long)]
        feedback: bool,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Print a GPU page's presentation counters (frames, queue and eval time, image cache, reveal),
    /// its frame pacing (frame time percentiles, dropped, jank, input to present) and, under
    /// `audio`, each AudioContext's state and nodes, and the bytes decoded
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
    /// End each WebGPU canvas context on a GPU page as a lost device would: the page's
    /// disposer runs and `onContext` opens the replacement when the page is next about to show
    LoseDevice {
        /// Page name or runtime instance id; defaults to current page
        #[arg(long)]
        page: Option<String>,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
    },
    /// Click an element in the page (GPU View or WebView)
    Click {
        /// Selector of the element
        #[arg(value_name = "SELECTOR", required_unless_present = "reference")]
        selector: Option<String>,
        /// The element's ref from `page snapshot` (e.g. e12)
        #[arg(long = "ref", value_name = "REF", conflicts_with_all = ["selector", "index"])]
        reference: Option<String>,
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
    /// Hold the pointer over an element until the next hover (GPU View or WebView)
    Hover {
        /// Selector of the element
        #[arg(value_name = "SELECTOR", required_unless_present = "reference")]
        selector: Option<String>,
        /// The element's ref from `page snapshot` (e.g. e12)
        #[arg(long = "ref", value_name = "REF", conflicts_with_all = ["selector", "index"])]
        reference: Option<String>,
        /// The nth matching element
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
    /// Check a checkbox, switch or radio; nothing happens when it is checked already
    Check {
        /// Selector of the element
        #[arg(value_name = "SELECTOR", required_unless_present = "reference")]
        selector: Option<String>,
        /// The element's ref from `page snapshot` (e.g. e12)
        #[arg(long = "ref", value_name = "REF", conflicts_with_all = ["selector", "index"])]
        reference: Option<String>,
        /// The nth matching element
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
    /// Uncheck a checkbox or switch; nothing happens when it is unchecked already
    Uncheck {
        /// Selector of the element
        #[arg(value_name = "SELECTOR", required_unless_present = "reference")]
        selector: Option<String>,
        /// The element's ref from `page snapshot` (e.g. e12)
        #[arg(long = "ref", value_name = "REF", conflicts_with_all = ["selector", "index"])]
        reference: Option<String>,
        /// The nth matching element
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
    /// Press an element and move it onto another, or by an offset, with real pointer input
    Drag {
        /// Selector of the element
        #[arg(value_name = "SELECTOR", required_unless_present = "reference")]
        selector: Option<String>,
        /// The element's ref from `page snapshot` (e.g. e12)
        #[arg(long = "ref", value_name = "REF", conflicts_with_all = ["selector", "index"])]
        reference: Option<String>,
        /// The nth matching element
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
        /// Drop onto this ref
        #[arg(long, value_name = "REF", conflicts_with_all = ["to_css", "by"])]
        to_ref: Option<String>,
        /// Drop onto this selector's match
        #[arg(long, value_name = "SELECTOR", conflicts_with = "by")]
        to_css: Option<String>,
        /// The nth match of --to-css
        #[arg(long, requires = "to_css")]
        to_index: Option<usize>,
        /// Move by `dx,dy` CSS pixels instead (a sheet to its next snap point, a slider thumb)
        #[arg(long, value_parser = parse_offset, allow_hyphen_values = true)]
        by: Option<[f64; 2]>,
        /// How long the move takes, in milliseconds
        #[arg(long)]
        duration_ms: Option<f64>,
    },
    /// Type text into an element in the page (GPU View or WebView)
    Type {
        /// Selector of the element; with --ref, leave it out
        #[arg(value_name = "SELECTOR", allow_hyphen_values = true)]
        selector: Option<String>,
        /// Text to type
        #[arg(value_name = "TEXT", allow_hyphen_values = true)]
        text: Option<String>,
        /// The element's ref from `page snapshot` (e.g. e12)
        #[arg(long = "ref", value_name = "REF", conflicts_with = "index")]
        reference: Option<String>,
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
    /// Replace an element's current value in the page (GPU View or WebView)
    Fill {
        /// Selector of the element; with --ref, leave it out
        #[arg(value_name = "SELECTOR", allow_hyphen_values = true)]
        selector: Option<String>,
        /// The new value
        #[arg(value_name = "TEXT", allow_hyphen_values = true)]
        text: Option<String>,
        /// The element's ref from `page snapshot` (e.g. e12)
        #[arg(long = "ref", value_name = "REF", conflicts_with = "index")]
        reference: Option<String>,
        /// Fill the nth matching element
        #[arg(long)]
        index: Option<usize>,
        /// Page name or runtime instance id; defaults to current page
        #[arg(long, conflicts_with = "feedback")]
        page: Option<String>,
        /// Target the host feedback overlay (e.g. prompt input) instead of a page
        #[arg(long)]
        feedback: bool,
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Choose an option of a select by value, else by label (GPU View or WebView)
    SelectOption {
        /// Selector of the select; with --ref, leave it out
        #[arg(value_name = "SELECTOR", allow_hyphen_values = true)]
        selector: Option<String>,
        /// The option's value or label
        #[arg(value_name = "VALUE", allow_hyphen_values = true)]
        value: Option<String>,
        /// The select's ref from `page snapshot` (e.g. e12)
        #[arg(long = "ref", value_name = "REF", conflicts_with = "index")]
        reference: Option<String>,
        /// Use the nth matching element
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
    /// Press a key in the page (GPU View or WebView)
    Press {
        /// Key to press, e.g. Enter or a
        #[arg(value_name = "KEY")]
        key: String,
        /// Focus this selector before pressing the key
        #[arg(value_name = "SELECTOR")]
        selector: Option<String>,
        /// Focus this ref from `page snapshot` before pressing the key
        #[arg(long = "ref", value_name = "REF", conflicts_with_all = ["selector", "index"])]
        reference: Option<String>,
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
    /// Scroll the nearest scrollable container by a delta (WebView only)
    ///
    /// On a GPU page, use `page scroll-to SELECTOR` or `page scroll-to --ref eN` to reveal a target.
    /// To scroll by hand, use `host gesture swipe` over the scroll region.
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
    /// Scroll the matching element into view (GPU View or WebView)
    ScrollTo {
        /// Selector to scroll into view
        #[arg(value_name = "SELECTOR", required_unless_present = "reference")]
        selector: Option<String>,
        /// The element's ref from `page snapshot` (e.g. e12)
        #[arg(long = "ref", value_name = "REF", conflicts_with_all = ["selector", "index"])]
        reference: Option<String>,
        /// Scroll the nth matching element into view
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
    /// Read the current page's pull-to-refresh indicator state
    Indicator {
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
    /// Capture a PNG screenshot of a page (GPU View or WebView)
    Screenshot {
        /// LxApp context; defaults to current
        #[arg(long, default_value = "current")]
        app: String,
        /// Page name or runtime instance id; defaults to current
        #[arg(long)]
        page: Option<String>,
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

pub fn execute_app(info: &SessionInfo, options: AppOptions) -> Result<()> {
    let ws_url = info.ws_url.as_str();

    match options.command {
        AppCommand::List { all, pretty } => {
            let data =
                client::execute_command(ws_url, methods::lxapp::LIST, Some(json!({ "all": all })))?
                    .unwrap_or_else(|| json!([]));
            print_json(&data, pretty)?;
        }
        AppCommand::Current { pretty } => {
            let data = client::execute_command(ws_url, methods::lxapp::CURRENT, None)?
                .unwrap_or(Value::Null);
            print_json(&data, pretty)?;
        }
        AppCommand::Info { app, pretty } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp::INFO,
                Some(json!({ "appid": app })),
            )?
            .unwrap_or(Value::Null);
            print_json(&data, pretty)?;
        }
        AppCommand::Nav(options) => execute_nav(ws_url, options)?,
        AppCommand::Eval {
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
        AppCommand::Open {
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
        AppCommand::Close { app, json } => action(ws_url, methods::lxapp::CLOSE, app, json)?,
        AppCommand::Restart { app, json } => action(ws_url, methods::lxapp::RESTART, app, json)?,
        AppCommand::Uninstall {
            app,
            allow_destructive,
            json,
        } => {
            lingxia_control_commands::guard::confirm_destructive(allow_destructive)?;
            action(ws_url, methods::lxapp::UNINSTALL, app, json)?;
        }
    }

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

pub fn execute_page(ws_url: &str, options: PageOptions) -> Result<()> {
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
        PageCommand::Snapshot {
            reference,
            css,
            index,
            role,
            name,
            format,
            max_nodes,
            max_chars,
            since_last,
            page,
            feedback,
            app,
            json,
        } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::SNAPSHOT,
                Some(json!({
                    "appid": app,
                    "page": page,
                    "feedback": feedback,
                    "ref": reference,
                    "selector": css,
                    "index": index,
                    "role": role,
                    "name": name,
                    "format": format,
                    "max_nodes": max_nodes,
                    "max_chars": max_chars,
                    "since": since_last.then_some("last"),
                })),
            )?
            .unwrap_or(Value::Null);
            if json || format.as_deref() == Some("json") {
                print_json(&data, false)?;
            } else {
                lingxia_control_commands::browser::print_snapshot_text(&data);
                if data.get("truncated").and_then(Value::as_bool) == Some(true) {
                    eprintln!(
                        "snapshot truncated; pass --ref/--css to snapshot a subtree or raise --max-nodes/--max-chars"
                    );
                }
            }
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
        PageCommand::LoseDevice { page, app } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::LOSE_DEVICE,
                Some(json!({ "appid": app, "page": page })),
            )?
            .unwrap_or(Value::Null);
            print_json(&data, false)?;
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
            reference,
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
                    "ref": reference,
                    "index": index,
                })),
            )?;
            print_optional_json(data, json)?;
        }
        PageCommand::Type {
            selector,
            text,
            reference,
            index,
            page,
            feedback,
            app,
            json,
        } => {
            let (selector, text) = target_and_text(selector, text, &reference, "TEXT")?;
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::TYPE,
                Some(json!({
                    "appid": app,
                    "page": page,
                    "feedback": feedback,
                    "selector": selector,
                    "ref": reference,
                    "text": text,
                    "index": index,
                })),
            )?;
            print_optional_json(data, json)?;
        }
        PageCommand::Fill {
            selector,
            text,
            reference,
            index,
            page,
            feedback,
            app,
            json,
        } => {
            let (selector, text) = target_and_text(selector, text, &reference, "TEXT")?;
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::FILL,
                Some(json!({
                    "appid": app,
                    "page": page,
                    "feedback": feedback,
                    "selector": selector,
                    "ref": reference,
                    "text": text,
                    "index": index,
                })),
            )?;
            print_optional_json(data, json)?;
        }
        PageCommand::SelectOption {
            selector,
            value,
            reference,
            index,
            page,
            app,
            json,
        } => {
            let (selector, value) = target_and_text(selector, value, &reference, "VALUE")?;
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::SELECT_OPTION,
                Some(json!({
                    "appid": app,
                    "page": page,
                    "selector": selector,
                    "ref": reference,
                    "value": value,
                    "index": index,
                })),
            )?;
            print_optional_json(data, json)?;
        }
        PageCommand::Hover {
            selector,
            reference,
            index,
            page,
            app,
            json,
        } => {
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::HOVER,
                Some(json!({
                    "appid": app, "page": page,
                    "selector": selector, "ref": reference, "index": index,
                })),
            )?;
            print_optional_json(data, json)?;
        }
        PageCommand::Check {
            selector,
            reference,
            index,
            page,
            app,
            json,
        } => set_checked(ws_url, true, [selector, reference, page], index, app, json)?,
        PageCommand::Uncheck {
            selector,
            reference,
            index,
            page,
            app,
            json,
        } => set_checked(ws_url, false, [selector, reference, page], index, app, json)?,
        PageCommand::Drag {
            selector,
            reference,
            index,
            page,
            app,
            json,
            to_ref,
            to_css,
            to_index,
            by,
            duration_ms,
        } => {
            if to_ref.is_none() && to_css.is_none() && by.is_none() {
                return Err(anyhow::anyhow!("drag needs --to-ref, --to-css or --by"));
            }
            let to = (to_ref.is_some() || to_css.is_some())
                .then(|| json!({ "ref": to_ref, "selector": to_css, "index": to_index }));
            let data = client::execute_command(
                ws_url,
                methods::lxapp_page::DRAG,
                Some(json!({
                    "appid": app, "page": page,
                    "selector": selector, "ref": reference, "index": index,
                    "to": to, "by": by, "duration_ms": duration_ms,
                })),
            )?;
            print_optional_json(data, json)?;
        }
        PageCommand::Press {
            key,
            selector,
            reference,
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
                    "ref": reference,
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
            reference,
            index,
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
                    "ref": reference,
                    "index": index,
                })),
            )?;
            print_optional_json(data, json)?;
        }
        PageCommand::Indicator { page, app, pretty } => {
            let mut payload = json!({ "op": "indicator" });
            if app != "current" {
                payload["appid"] = json!(app);
            }
            if let Some(page) = page {
                payload["page"] = json!(page);
            }
            let data = client::execute_command(ws_url, methods::app::GESTURE, Some(payload))?
                .unwrap_or(Value::Null);
            print_json(&data, pretty)?;
        }
        PageCommand::Screenshot {
            app,
            page,
            feedback,
            output,
            json,
        } => {
            let target_page = if feedback {
                None
            } else {
                Some(page.unwrap_or_else(|| "current".to_string()))
            };
            execute_page_screenshot(ws_url, app, target_page, output, json)?;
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

fn parse_query_pairs(pairs: &[String]) -> Result<Option<Value>> {
    if pairs.is_empty() {
        return Ok(None);
    }

    let mut query = serde_json::Map::new();
    for pair in pairs {
        let Some((key, value)) = pair.split_once('=') else {
            return Err(anyhow::anyhow!("--param must be KEY=VALUE"));
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(anyhow::anyhow!("--param key must not be empty"));
        }
        query.insert(key.to_string(), Value::String(value.to_string()));
    }

    Ok(Some(Value::Object(query)))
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

/// `page check` / `page uncheck`; `target` is `[selector, ref, page]`.
fn set_checked(
    ws_url: &str,
    checked: bool,
    target: [Option<String>; 3],
    index: Option<usize>,
    app: String,
    json: bool,
) -> Result<()> {
    let [selector, reference, page] = target;
    let data = client::execute_command(
        ws_url,
        methods::lxapp_page::CHECK,
        Some(json!({
            "appid": app, "page": page,
            "selector": selector, "ref": reference, "index": index,
            "checked": checked,
        })),
    )?;
    print_optional_json(data, json)
}

/// `dx,dy` for `page drag --by`.
fn parse_offset(value: &str) -> Result<[f64; 2], String> {
    let (dx, dy) = value
        .split_once(',')
        .ok_or_else(|| format!("expected dx,dy, got {value}"))?;
    let number = |text: &str| {
        text.trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .ok_or_else(|| format!("expected dx,dy numbers, got {value}"))
    };
    Ok([number(dx)?, number(dy)?])
}

/// `[SELECTOR] TEXT`: with `--ref` the one positional is the text (`fill --ref e3 hello`).
fn target_and_text(
    selector: Option<String>,
    text: Option<String>,
    reference: &Option<String>,
    what: &str,
) -> Result<(Option<String>, String)> {
    match (selector, text, reference) {
        (Some(selector), Some(text), None) => Ok((Some(selector), text)),
        (Some(text), None, Some(_)) => Ok((None, text)),
        (Some(_), Some(_), Some(_)) => Err(anyhow::anyhow!("pass a SELECTOR or --ref, not both")),
        (_, _, Some(_)) => Err(anyhow::anyhow!("--ref REF takes {what}")),
        _ => Err(anyhow::anyhow!("pass SELECTOR {what}, or --ref REF {what}")),
    }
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

    #[derive(clap::Parser)]
    struct TestAppCli {
        #[command(subcommand)]
        command: AppCommand,
    }

    #[derive(clap::Parser)]
    struct TestPageCli {
        #[command(subcommand)]
        command: PageCommand,
    }

    fn parse_app_cli(argv: &[&str]) -> Result<AppCommand, clap::Error> {
        use clap::Parser;
        let mut full = vec!["lxdev"];
        full.extend_from_slice(argv);
        TestAppCli::try_parse_from(full).map(|cli| cli.command)
    }

    fn parse_page_cli(argv: &[&str]) -> Result<PageCommand, clap::Error> {
        use clap::Parser;
        let mut full = vec!["lxdev"];
        full.extend_from_slice(argv);
        TestPageCli::try_parse_from(full).map(|cli| cli.command)
    }

    #[test]
    fn app_selectors_use_the_named_option() {
        assert!(parse_app_cli(&["info", "--app", "home"]).is_ok());
        assert!(parse_app_cli(&["info", "home"]).is_err());
    }

    #[test]
    fn nav_go_takes_a_page_or_a_tab_but_not_both() {
        let command = parse_app_cli(&["nav", "go", "--tab", "profile", "--app", "demo"]).unwrap();
        let AppCommand::Nav(options) = command else {
            panic!("expected nav command");
        };
        let NavCommand::Go(options) = options.command else {
            panic!("expected go command");
        };
        assert_eq!(options.tab.as_deref(), Some("profile"));
        assert_eq!(options.app, "demo");

        assert!(parse_app_cli(&["nav", "go", "home", "--tab", "profile"]).is_err());
        assert!(parse_app_cli(&["nav", "go", "--tab", "profile", "--replace"]).is_err());
        assert!(parse_app_cli(&["nav", "go"]).is_err());
    }

    #[test]
    fn parses_page_wait_for_visible_element() {
        let command = parse_page_cli(&[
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
        ])
        .unwrap();

        let PageCommand::Wait {
            selector,
            state,
            index,
            page,
            timeout_ms,
            ..
        } = command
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
        let command = parse_page_cli(&["wait"]).unwrap();
        let PageCommand::Wait {
            selector,
            state,
            timeout_ms,
            ..
        } = command
        else {
            panic!("expected page wait command");
        };
        assert!(selector.is_none());
        assert!(state.is_none());
        assert_eq!(timeout_ms, 5000);
    }

    #[test]
    fn page_type_accepts_leading_hyphen_text() {
        let command = parse_page_cli(&["type", "input", "-typed"]).unwrap();
        assert!(matches!(
            command,
            PageCommand::Type { selector, text, .. } if selector.as_deref() == Some("input") && text.as_deref() == Some("-typed")
        ));
    }

    #[test]
    fn page_select_option_takes_a_selector_and_a_value() {
        let command =
            parse_page_cli(&["select-option", "[data-testid=size]", "-1", "--index", "2"]).unwrap();
        assert!(matches!(
            command,
            PageCommand::SelectOption { selector, value, index: Some(2), .. }
                if selector.as_deref() == Some("[data-testid=size]") && value.as_deref() == Some("-1")
        ));
    }

    fn page_command(argv: &[&str]) -> PageCommand {
        parse_page_cli(argv).unwrap()
    }

    #[test]
    fn page_selectors_are_positional() {
        assert!(matches!(
            page_command(&["click", "[data-testid=x]", "--index", "1"]),
            PageCommand::Click { selector: Some(selector), index: Some(1), .. }
                if selector == "[data-testid=x]"
        ));
        assert!(matches!(
            page_command(&["fill", "input[type=\"email\"]", "a@b.c"]),
            PageCommand::Fill { selector: Some(selector), text: Some(text), .. }
                if selector == "input[type=\"email\"]" && text == "a@b.c"
        ));
        assert!(matches!(
            page_command(&["query", "li", "--all"]),
            PageCommand::Query { selector, all: true, .. } if selector == "li"
        ));
        assert!(matches!(
            page_command(&["snapshot", "--role", "button", "--name", "Pay", "--since-last"]),
            PageCommand::Snapshot { role: Some(role), name: Some(name), since_last: true, .. }
                if role == "button" && name == "Pay"
        ));
        assert!(parse_page_cli(&["tree"]).is_err());
        assert!(parse_page_cli(&["find", "button"]).is_err());
        assert!(matches!(
            page_command(&["frame", "--page", "home"]),
            PageCommand::Frame { page: Some(page), .. } if page == "home"
        ));
        assert!(matches!(
            page_command(&["frame", "--window-ms", "2000"]),
            PageCommand::Frame {
                window_ms: Some(2000),
                ..
            }
        ));
        assert!(matches!(
            page_command(&["hud", "on"]),
            PageCommand::Hud {
                state: HudState::On,
                ..
            }
        ));
        assert!(matches!(
            page_command(&["lose-device", "--page", "game"]),
            PageCommand::LoseDevice { page: Some(page), .. } if page == "game"
        ));
        assert!(matches!(
            page_command(&["scroll-to", "#end"]),
            PageCommand::ScrollTo { selector: Some(selector), .. } if selector == "#end"
        ));
        assert!(matches!(
            page_command(&["press", "Enter", "input", "--index", "0"]),
            PageCommand::Press { key, selector: Some(selector), index: Some(0), .. }
                if key == "Enter" && selector == "input"
        ));
        assert!(matches!(
            page_command(&["press", "Escape"]),
            PageCommand::Press { selector: None, .. }
        ));
        // The feedback layer is no page: `--feedback` stands in for `--page`.
        assert!(matches!(
            page_command(&["press", "Escape", "--feedback"]),
            PageCommand::Press { feedback: true, .. }
        ));
        assert!(parse_page_cli(&["click", "x", "--feedback", "--page", "ui"]).is_err());
        // `--index` picks among a selector's matches, so it needs one.
        assert!(parse_page_cli(&["press", "Enter", "--index", "1"]).is_err());
    }

    #[test]
    fn scroll_help_points_gpu_pages_to_target_and_gesture_commands() {
        let Err(help) = parse_page_cli(&["scroll", "--help"]) else {
            panic!("expected help");
        };
        let text = help.render().to_string();
        for phrase in [
            "WebView only",
            "GPU",
            "page scroll-to",
            "host gesture swipe",
        ] {
            assert!(text.contains(phrase), "{text}");
        }
    }

    #[test]
    fn a_wrong_page_command_shows_its_usage() {
        for argv in [
            &["click"][..],
            &["click", "--css", "a"],
            &["click", "a", "--ref", "e1"],
        ] {
            let Err(error) = parse_page_cli(argv) else {
                panic!("{argv:?} should be refused");
            };
            let text = error.render().to_string();
            assert!(text.contains("Usage: lxdev "), "{text}");
            assert!(text.contains("SELECTOR"), "{text}");
        }
    }

    #[test]
    fn drag_takes_a_drop_target_or_an_offset() {
        assert!(matches!(
            page_command(&["drag", "--ref", "e4", "--to-ref", "e9"]),
            PageCommand::Drag { reference: Some(r), to_ref: Some(to), .. } if r == "e4" && to == "e9"
        ));
        assert!(matches!(
            page_command(&["drag", "[data-testid=sheet]", "--by", "0,-240"]),
            PageCommand::Drag { by: Some(by), .. } if by == [0.0, -240.0]
        ));
        assert!(parse_page_cli(&["drag", "--ref", "e4", "--to-ref", "e9", "--by", "1,1"]).is_err());
        assert!(parse_page_cli(&["drag", "--ref", "e4", "--to-index", "1"]).is_err());
        assert!(matches!(
            page_command(&["uncheck", "--ref", "e7"]),
            PageCommand::Uncheck { reference: Some(r), .. } if r == "e7"
        ));
        assert!(parse_offset("3,x").is_err());
    }

    #[test]
    fn a_ref_stands_in_for_the_selector() {
        assert!(matches!(
            page_command(&["click", "--ref", "e12"]),
            PageCommand::Click { selector: None, reference: Some(r), .. } if r == "e12"
        ));
        let PageCommand::Fill {
            selector,
            text,
            reference,
            ..
        } = page_command(&["fill", "--ref", "e3", "-hello"])
        else {
            panic!("expected fill");
        };
        assert_eq!(
            target_and_text(selector, text, &reference, "TEXT").unwrap(),
            (None, "-hello".to_owned())
        );
        assert_eq!(
            target_and_text(Some("input".into()), Some("x".into()), &None, "TEXT").unwrap(),
            (Some("input".to_owned()), "x".to_owned())
        );
        assert!(target_and_text(Some("input".into()), None, &None, "TEXT").is_err());
        assert!(
            target_and_text(
                Some("a".into()),
                Some("b".into()),
                &Some("e1".into()),
                "TEXT"
            )
            .is_err()
        );
        assert!(parse_page_cli(&["scroll-to", "--ref", "e2", "--index", "1"]).is_err());
    }

    #[test]
    fn rejects_host_surface_commands() {
        assert!(parse_app_cli(&["windows"]).is_err());
        assert!(parse_app_cli(&["screenshot"]).is_err());
        assert!(parse_app_cli(&["device"]).is_err());
        assert!(parse_page_cli(&["pointer"]).is_err());
        assert!(parse_page_cli(&["key"]).is_err());
    }

    #[test]
    fn parses_restart() {
        let command = parse_app_cli(&["restart", "--app", "demo"]).unwrap();

        let AppCommand::Restart { app, .. } = command else {
            panic!("expected restart command");
        };

        assert_eq!(app, "demo");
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
}
