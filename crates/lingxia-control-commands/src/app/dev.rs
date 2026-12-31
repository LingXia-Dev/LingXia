//! The `app` commands only `lxdev` mounts: they reach a dev session's host
//! (focus, feedback, chrome, aside, gestures, App Links, system dialogs).

use super::*;
use clap::{Args, Subcommand, ValueEnum};

/// The platform a session's host runs on. A Runner session's target names the Runner, not a
/// platform, so the host is asked; any other target is the platform already.
pub fn host_platform(transport: &dyn Transport, target: &str) -> String {
    if target != "runner" {
        return target.to_owned();
    }
    transport
        .request(methods::app::DOCTOR, None)
        .ok()
        .flatten()
        .and_then(|data| data.get("platform")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| target.to_owned())
}

#[derive(Args, Clone)]
pub struct AppOptions {
    #[command(subcommand)]
    pub command: DevAppCommand,
}

/// `lxdev host`: the product's commands plus the ones only development needs.
/// A product mounts [`AppCommand`] alone; its control socket refuses these
/// anyway, so listing them there only advertised a command that cannot run.
#[derive(Subcommand, Clone)]
pub enum DevAppCommand {
    #[command(flatten)]
    Own(AppCommand),
    /// Bring the host window to the front and make it key. The app raises its
    /// own window, so no Accessibility permission is needed
    Focus {
        /// Specific window id (from the `windows` command); defaults to the
        /// main window
        #[arg(long)]
        window: Option<String>,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Inspect and drive the window feedback overlay (toast and dialogs)
    Feedback {
        #[command(subcommand)]
        command: FeedbackCommand,
    },
    /// List host chrome elements (tabBar, navigationBar, capsule, sidebar) or tap one by label
    Chrome {
        /// Only this area: tabBar, navigationBar, capsule, sidebar
        #[arg(long)]
        scope: Option<String>,
        /// Tap the one element with this label
        #[arg(long)]
        tap: Option<String>,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Collapse or restore a host shell aside slot
    Aside {
        #[command(subcommand)]
        command: AsideCommand,
    },
    /// Inject a real OS pointer gesture (touch on Android/iOS, mouse/trackpad
    /// on macOS, SendInput on Windows) at page CSS pixels or window points
    Gesture {
        #[command(subcommand)]
        command: GestureCommand,
    },
    /// Book answers for the app's OS dialogs, or drive the one on screen (lxdev only)
    System {
        #[command(subcommand)]
        command: crate::system::SystemCommand,
    },
    /// Inject an App Link (warm path)
    Applink {
        /// `https://` AppLink URL
        #[arg(allow_hyphen_values = true)]
        url: String,
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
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

#[derive(Subcommand, Clone)]
pub enum FeedbackCommand {
    /// Read the feedback layer's state (`toast`, `dialog`, `blocksInput`, `focused`)
    State {
        #[arg(long, default_value = "current")]
        app: String,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        pretty: bool,
    },
    /// Outline the feedback layer as `page snapshot` does, with refs
    Snapshot {
        #[arg(long, default_value = "current")]
        app: String,
        /// Print only what changed since the previous snapshot
        #[arg(long)]
        since_last: bool,
        #[arg(long)]
        json: bool,
    },
    /// Query elements in the feedback layer
    Query {
        selector: String,
        #[arg(long, conflicts_with = "index")]
        all: bool,
        #[arg(long, conflicts_with = "all")]
        index: Option<usize>,
        #[arg(long, default_value = "current")]
        app: String,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        pretty: bool,
    },
    /// Click an element in the feedback layer
    Click {
        selector: String,
        #[arg(long)]
        index: Option<usize>,
        #[arg(long, default_value = "current")]
        app: String,
        #[arg(long)]
        json: bool,
    },
    /// Type text into an element in the feedback layer
    Type {
        selector: String,
        #[arg(allow_hyphen_values = true)]
        text: String,
        #[arg(long)]
        index: Option<usize>,
        #[arg(long, default_value = "current")]
        app: String,
        #[arg(long)]
        json: bool,
    },
    /// Replace an element's value in the feedback layer
    Fill {
        selector: String,
        #[arg(allow_hyphen_values = true)]
        text: String,
        #[arg(long)]
        index: Option<usize>,
        #[arg(long, default_value = "current")]
        app: String,
        #[arg(long)]
        json: bool,
    },
    /// Press a key in the feedback layer
    Press {
        key: String,
        selector: Option<String>,
        #[arg(long, requires = "selector")]
        index: Option<usize>,
        #[arg(long, default_value = "current")]
        app: String,
        #[arg(long)]
        json: bool,
    },
    /// Capture a PNG screenshot of the feedback layer
    Screenshot {
        #[arg(long, default_value = "current")]
        app: String,
        #[arg(long, short = 'o')]
        output: Option<String>,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Clone)]
pub enum GestureCommand {
    /// Tap a page node or coordinate through the real OS input path
    Tap {
        /// CSS selector of the node to tap (mutually exclusive with `--at`)
        #[arg(
            value_name = "SELECTOR",
            required_unless_present = "at",
            conflicts_with = "at"
        )]
        selector: Option<String>,
        /// Explicit point `x,y` in page CSS pixels (or window points with `--window`)
        #[arg(long, value_parser = parse_point, allow_hyphen_values = true, conflicts_with = "selector")]
        at: Option<[f64; 2]>,
        /// 0-based match index when `selector` matches multiple nodes
        #[arg(long, requires = "selector")]
        index: Option<usize>,
        /// Scroll the matched node into view and wait for settle before tapping
        #[arg(long, requires = "selector")]
        scroll: bool,
        #[arg(long, value_enum)]
        input: Option<GestureInputArg>,
        #[command(flatten)]
        target: GestureTargetOptions,
    },
    /// Move from one point to another at real speed, then lift
    Swipe {
        /// Start point `x,y`
        #[arg(long, value_parser = parse_point, allow_hyphen_values = true)]
        from: [f64; 2],
        /// End point `x,y`
        #[arg(long, value_parser = parse_point, allow_hyphen_values = true)]
        to: [f64; 2],
        #[arg(long, default_value_t = 300.0)]
        duration_ms: f64,
        /// Moves along the way (default one per 16 ms)
        #[arg(long)]
        steps: Option<u32>,
        /// Rest at the end before lifting, so the release has no velocity
        #[arg(long, default_value_t = 100.0)]
        hold_ms: f64,
        #[arg(long, value_enum)]
        input: Option<GestureInputArg>,
        #[command(flatten)]
        target: GestureTargetOptions,
    },
    /// Release while moving, so the content keeps scrolling
    Fling {
        /// Start point `x,y`
        #[arg(long, value_parser = parse_point, allow_hyphen_values = true)]
        from: [f64; 2],
        /// Direction the finger moves
        #[arg(long, value_enum)]
        direction: GestureDirectionArg,
        /// Release velocity in px/s
        #[arg(long, default_value_t = 3000.0)]
        velocity: f64,
        #[arg(long, value_enum)]
        input: Option<GestureInputArg>,
        #[command(flatten)]
        target: GestureTargetOptions,
    },
    /// Pull the page down from `--at`, hold, release, and print the
    /// pull-to-refresh indicator
    Pull {
        /// Start point `x,y`
        #[arg(long, value_parser = parse_point, allow_hyphen_values = true)]
        at: [f64; 2],
        #[arg(long, default_value_t = 160.0)]
        distance: f64,
        #[arg(long, default_value_t = 300.0)]
        hold_ms: f64,
        #[command(flatten)]
        target: GestureTargetOptions,
    },
    /// The system back swipe from a window edge (`left` or `right`)
    EdgeBack {
        #[arg(long, value_enum, default_value = "left")]
        edge: EdgeSideArg,
        #[command(flatten)]
        target: GestureTargetOptions,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum EdgeSideArg {
    Left,
    Right,
}

#[derive(Args, Clone)]
pub struct GestureTargetOptions {
    /// Page name or instance id (default: the current page)
    #[arg(long)]
    page: Option<String>,
    /// Target the host window in window points instead of a page
    #[arg(long)]
    window: bool,
    /// Print compact JSON output
    #[arg(long)]
    json: bool,
    /// Pretty-print JSON output
    #[arg(long)]
    pretty: bool,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum GestureInputArg {
    Touch,
    Mouse,
    Trackpad,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum GestureDirectionArg {
    Up,
    Down,
    Left,
    Right,
}

fn snake<T: ValueEnum>(value: T) -> String {
    value
        .to_possible_value()
        .map(|v| v.get_name().replace('-', "_"))
        .unwrap_or_default()
}

fn execute_gesture(context: &AppContext, command: GestureCommand) -> Result<()> {
    let base = |target: &GestureTargetOptions| {
        let mut args = Map::new();
        if let Some(page) = &target.page {
            args.insert("page".into(), json!(page));
        }
        if target.window {
            args.insert("window".into(), json!(true));
        }
        args
    };
    let send = |args: Map<String, Value>| {
        context
            .transport
            .request(methods::app::GESTURE, Some(Value::Object(args)))
            .map(|data| data.unwrap_or(Value::Null))
    };
    let (target, data) = match command {
        GestureCommand::Tap {
            selector,
            at,
            index,
            scroll,
            input,
            target,
        } => {
            let mut args = base(&target);
            args.insert("op".into(), json!("tap"));
            if let Some(selector) = selector {
                args.insert("selector".into(), json!(selector));
            }
            if let Some(at) = at {
                args.insert("at".into(), json!(at));
            }
            if let Some(index) = index {
                args.insert("index".into(), json!(index));
            }
            if scroll {
                args.insert("scroll".into(), json!(true));
            }
            if let Some(input) = input {
                args.insert("input".into(), json!(snake(input)));
            }
            let data = send(args)?;
            (target, data)
        }
        GestureCommand::Swipe {
            from,
            to,
            duration_ms,
            steps,
            hold_ms,
            input,
            target,
        } => {
            let mut args = base(&target);
            args.insert(
                "shape".into(),
                json!({
                    "kind": "line", "from": from, "to": to, "duration_ms": duration_ms,
                    "steps": steps, "hold_ms": hold_ms,
                }),
            );
            if let Some(input) = input {
                args.insert("input".into(), json!(snake(input)));
            }
            let data = send(args)?;
            (target, data)
        }
        GestureCommand::Fling {
            from,
            direction,
            velocity,
            input,
            target,
        } => {
            let mut args = base(&target);
            args.insert("shape".into(), json!({
                "kind": "fling", "from": from, "direction": snake(direction), "velocity": velocity,
            }));
            if let Some(input) = input {
                args.insert("input".into(), json!(snake(input)));
            }
            let data = send(args)?;
            (target, data)
        }
        GestureCommand::Pull {
            at,
            distance,
            hold_ms,
            target,
        } => {
            let mut args = base(&target);
            let duration_ms = (distance * 2.5).max(200.0);
            args.insert(
                "shape".into(),
                json!({
                    "kind": "line", "from": at, "to": [at[0], at[1] + distance],
                    "duration_ms": duration_ms, "hold_ms": hold_ms,
                }),
            );
            let gesture = send(args)?;
            let mut read = base(&target);
            read.insert("op".into(), json!("indicator"));
            let indicator = send(read)?;
            (
                target,
                json!({ "gesture": gesture, "indicator": indicator }),
            )
        }
        GestureCommand::EdgeBack { edge, target } => {
            let mut args = base(&target);
            args.insert("op".into(), json!("edge_back"));
            args.insert("edge".into(), json!(snake(edge)));
            let data = send(args)?;
            (target, data)
        }
    };
    output::print_json(&data, target.pretty)?;
    Ok(())
}

fn execute_chrome(
    context: &AppContext,
    scope: Option<String>,
    tap: Option<String>,
    json_output: bool,
) -> Result<()> {
    let send = |args: Map<String, Value>| {
        context
            .transport
            .request(methods::app::GESTURE, Some(Value::Object(args)))
            .map(|data| data.unwrap_or(Value::Null))
    };
    let mut args = Map::new();
    args.insert("op".into(), json!("chrome"));
    if let Some(scope) = &scope {
        args.insert("scope".into(), json!(scope));
    }
    let elements = send(args)?;
    let data = match tap {
        None => elements,
        Some(label) => {
            let matches: Vec<&Value> = elements
                .as_array()
                .map(|all| {
                    all.iter()
                        .filter(|e| e["label"] == label.as_str())
                        .collect()
                })
                .unwrap_or_default();
            let [element] = matches.as_slice() else {
                bail!("{} chrome elements are labelled {label:?}", matches.len());
            };
            let b = &element["bounds"];
            let at = [
                b[0].as_f64().unwrap_or(0.0) + b[2].as_f64().unwrap_or(0.0) / 2.0,
                b[1].as_f64().unwrap_or(0.0) + b[3].as_f64().unwrap_or(0.0) / 2.0,
            ];
            let mut tap = Map::new();
            tap.insert("window".into(), json!(true));
            tap.insert(
                "shape".into(),
                json!({
                    "kind": "hold", "at": at, "duration_ms": 0.0,
                }),
            );
            if context.target == "macos" {
                tap.insert("input".into(), json!("mouse"));
            }
            send(tap)?
        }
    };
    output::print_json(&data, !json_output)?;
    Ok(())
}

fn execute_aside(context: &AppContext, command: AsideCommand) -> Result<()> {
    let (slot, app, collapsed, json_output) = match command {
        AsideCommand::Collapse { slot, app, json } => (slot, app, true, json),
        AsideCommand::Restore { slot, app, json } => (slot, app, false, json),
    };
    let mut args = Map::new();
    if app != "current" {
        args.insert("appid".into(), json!(app));
    }
    args.insert("slot".into(), json!(slot));
    args.insert("collapsed".into(), json!(collapsed));
    let data = context
        .transport
        .request(methods::lxapp::ASIDE, Some(Value::Object(args)))?
        .unwrap_or_else(|| json!({ "ok": true, "collapsed": collapsed }));
    if json_output {
        output::print_json(&data, false)?;
    } else {
        println!("{}", if collapsed { "collapsed" } else { "restored" });
    }
    Ok(())
}

fn execute_feedback(context: &AppContext, command: FeedbackCommand) -> Result<()> {
    match command {
        FeedbackCommand::State { app, pretty, .. } => {
            let args = (app != "current").then(|| json!({ "appid": app }));
            let data = context
                .transport
                .request(methods::app::FEEDBACK_STATE, args)?
                .unwrap_or(Value::Null);
            output::print_json(&data, pretty)
        }
        FeedbackCommand::Snapshot {
            app,
            since_last,
            json,
        } => {
            let mut args = Map::new();
            args.insert("feedback".into(), json!(true));
            if app != "current" {
                args.insert("appid".into(), json!(app));
            }
            if since_last {
                args.insert("since".into(), json!("last"));
            }
            let data = context
                .transport
                .request(methods::lxapp_page::SNAPSHOT, Some(Value::Object(args)))?
                .unwrap_or(Value::Null);
            if json {
                return output::print_json(&data, false);
            }
            crate::browser::print_snapshot_text(&data);
            Ok(())
        }
        FeedbackCommand::Query {
            selector,
            all,
            index,
            app,
            pretty,
            ..
        } => {
            let mut args = Map::new();
            args.insert("feedback".into(), json!(true));
            args.insert("selector".into(), json!(selector));
            args.insert("all".into(), json!(all));
            if let Some(index) = index {
                args.insert("index".into(), json!(index));
            }
            if app != "current" {
                args.insert("appid".into(), json!(app));
            }
            let data = context
                .transport
                .request(methods::lxapp_page::QUERY, Some(Value::Object(args)))?
                .unwrap_or(Value::Null);
            output::print_json(&data, pretty)
        }
        FeedbackCommand::Click {
            selector,
            index,
            app,
            json,
        } => {
            let mut args = Map::new();
            args.insert("feedback".into(), json!(true));
            args.insert("selector".into(), json!(selector));
            if let Some(index) = index {
                args.insert("index".into(), json!(index));
            }
            if app != "current" {
                args.insert("appid".into(), json!(app));
            }
            let data = context
                .transport
                .request(methods::lxapp_page::CLICK, Some(Value::Object(args)))?
                .unwrap_or(Value::Null);
            if json {
                output::print_json(&data, false)?;
            }
            Ok(())
        }
        FeedbackCommand::Type {
            selector,
            text,
            index,
            app,
            json,
        } => {
            let mut args = Map::new();
            args.insert("feedback".into(), json!(true));
            args.insert("selector".into(), json!(selector));
            args.insert("text".into(), json!(text));
            if let Some(index) = index {
                args.insert("index".into(), json!(index));
            }
            if app != "current" {
                args.insert("appid".into(), json!(app));
            }
            let data = context
                .transport
                .request(methods::lxapp_page::TYPE, Some(Value::Object(args)))?
                .unwrap_or(Value::Null);
            if json {
                output::print_json(&data, false)?;
            }
            Ok(())
        }
        FeedbackCommand::Fill {
            selector,
            text,
            index,
            app,
            json,
        } => {
            let mut args = Map::new();
            args.insert("feedback".into(), json!(true));
            args.insert("selector".into(), json!(selector));
            args.insert("text".into(), json!(text));
            if let Some(index) = index {
                args.insert("index".into(), json!(index));
            }
            if app != "current" {
                args.insert("appid".into(), json!(app));
            }
            let data = context
                .transport
                .request(methods::lxapp_page::FILL, Some(Value::Object(args)))?
                .unwrap_or(Value::Null);
            if json {
                output::print_json(&data, false)?;
            }
            Ok(())
        }
        FeedbackCommand::Press {
            key,
            selector,
            index,
            app,
            json,
        } => {
            let mut args = Map::new();
            args.insert("feedback".into(), json!(true));
            args.insert("key".into(), json!(key));
            if let Some(selector) = selector {
                args.insert("selector".into(), json!(selector));
            }
            if let Some(index) = index {
                args.insert("index".into(), json!(index));
            }
            if app != "current" {
                args.insert("appid".into(), json!(app));
            }
            let data = context
                .transport
                .request(methods::lxapp_page::PRESS, Some(Value::Object(args)))?
                .unwrap_or(Value::Null);
            if json {
                output::print_json(&data, false)?;
            }
            Ok(())
        }
        FeedbackCommand::Screenshot { app, output, json } => {
            let mut args = Map::new();
            args.insert("feedback".into(), json!(true));
            if app != "current" {
                args.insert("appid".into(), json!(app));
            }
            let data = context
                .transport
                .request(methods::lxapp_page::SCREENSHOT, Some(Value::Object(args)))?
                .unwrap_or(Value::Null);
            if json {
                return output::print_json(&data, false);
            }
            let bytes = output::decode_png_payload(&data, methods::lxapp_page::SCREENSHOT)?;
            let ts = chrono::Local::now().format("%Y%m%d-%H%M%S");
            output::write_png(output, format!("feedback-{ts}.png"), &bytes)
        }
    }
}

pub fn execute(context: &AppContext, options: AppOptions) -> Result<()> {
    match options.command {
        DevAppCommand::Own(AppCommand::Doctor { json }) => execute_dev_doctor(context, json),
        DevAppCommand::Own(command) => execute_own(context, command),
        DevAppCommand::Focus { window, json } => execute_focus(context, window, json),
        DevAppCommand::Feedback { command } => execute_feedback(context, command),
        DevAppCommand::Chrome { scope, tap, json } => execute_chrome(context, scope, tap, json),
        DevAppCommand::Aside { command } => execute_aside(context, command),
        DevAppCommand::Gesture { command } => execute_gesture(context, command),
        DevAppCommand::System { command } => crate::system::execute(context, command),
        DevAppCommand::Applink { url, json } => execute_applink(context, url, json),
    }
}

fn execute_focus(context: &AppContext, window: Option<String>, json_output: bool) -> Result<()> {
    let args = window.map(|window_id| json!({ "window_id": window_id }));
    let data = context
        .transport
        .request(methods::app::FOCUS, args)?
        .unwrap_or(Value::Null);
    if json_output {
        println!("{}", encode_machine_json(&data)?);
        return Ok(());
    }
    let id = data.get("id").and_then(Value::as_str).unwrap_or("-");
    let focused = data
        .get("focused")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if focused {
        println!("Window {id} is in front and focused.");
    } else {
        // On macOS another app may keep keyboard focus when the window comes forward.
        println!("Window {id} is in front; the system kept keyboard focus in the active app.");
    }
    Ok(())
}

fn execute_applink(context: &AppContext, url: String, json_output: bool) -> Result<()> {
    let data = context
        .transport
        .request(methods::app::APPLINK, Some(json!({ "url": url })))?
        .unwrap_or_else(|| json!({ "accepted": true, "code": 1 }));
    if json_output {
        println!("{}", encode_machine_json(&data)?);
    }
    Ok(())
}

/// The doctor plus the dev session's dialog operator, which a product has not.
fn execute_dev_doctor(context: &AppContext, json_output: bool) -> Result<()> {
    let mut data = doctor_data(context)?;
    // A session that cannot answer for its operator still has the app's doctor to show.
    let (system, row) = match context
        .transport
        .request(methods::session::operator::DOCTOR, None)
    {
        Ok(system) => {
            let system = system.unwrap_or(Value::Null);
            let row = serde_json::from_value::<
                lingxia_control_protocol::system_dialog::OperatorDoctor,
            >(system.clone())
            .map_or_else(
                |_| "unavailable: the session's answer is not an operator doctor".to_string(),
                |doctor| crate::system::doctor_row(&doctor),
            );
            (system, row)
        }
        Err(error) => (
            json!({ "state": "unavailable", "detail": error.to_string() }),
            format!("unavailable: {error}"),
        ),
    };
    if let Value::Object(map) = &mut data {
        map.insert("system".to_string(), system);
    }
    if json_output {
        println!("{}", encode_machine_json(&data)?);
        return Ok(());
    }
    print_doctor(context, &data);
    println!("system       {row}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(Parser)]
    struct TestCli {
        #[command(flatten)]
        app: AppOptions,
    }

    struct Doctor(Option<&'static str>);

    impl Transport for Doctor {
        fn request(&self, method: &str, _: Option<Value>) -> Result<Option<Value>> {
            assert_eq!(method, methods::app::DOCTOR);
            Ok(self.0.map(|platform| json!({ "platform": platform })))
        }
    }

    #[test]
    fn a_runner_session_takes_desktop_input_on_the_platform_its_host_reports() {
        let context = |transport: &'static Doctor, target: &str| AppContext {
            transport,
            target: host_platform(transport, target),
            session: None,
        };
        static MAC: Doctor = Doctor(Some("macos"));
        static SILENT: Doctor = Doctor(None);
        assert!(require_desktop_input(&context(&MAC, "runner"), "mouse").is_ok());
        // A host that does not answer stays refused, by its session's name.
        let refused = require_desktop_input(&context(&SILENT, "runner"), "mouse").unwrap_err();
        assert!(refused.to_string().contains("on runner"), "{refused}");
        assert_eq!(host_platform(&MAC, "android"), "android");
    }

    #[test]
    fn parses_window_screenshot() {
        let cli = TestCli::try_parse_from([
            "test",
            "screenshot",
            "--window",
            "42",
            "--output",
            "capture.png",
        ])
        .unwrap();
        assert!(matches!(
            cli.app.command,
            DevAppCommand::Own(AppCommand::Screenshot {
                window: Some(window),
                output: Some(output),
                json: false,
            }) if window == "42" && output == "capture.png"
        ));
    }

    #[test]
    fn parses_focus_with_a_window() {
        let cli = TestCli::try_parse_from(["test", "focus", "--window", "42"]).unwrap();
        assert!(matches!(
            cli.app.command,
            DevAppCommand::Focus { window: Some(window), json: false } if window == "42"
        ));
    }

    #[test]
    fn parses_app_doctor_json() {
        let cli = TestCli::try_parse_from(["test", "doctor", "--json"]).unwrap();
        assert!(matches!(
            cli.app.command,
            DevAppCommand::Own(AppCommand::Doctor { json: true })
        ));
    }

    #[test]
    fn parses_pointer_click() {
        let cli = TestCli::try_parse_from([
            "test", "pointer", "click", "--at", "10,20", "--window", "42",
        ])
        .unwrap();
        assert!(matches!(
            cli.app.command,
            DevAppCommand::Own(AppCommand::Pointer {
                command: PointerCommand::Click(PointerClickOptions {
                    at,
                    target: PointerTargetOptions {
                        window: Some(window),
                        ..
                    },
                    ..
                }),
            }) if at == [10.0, 20.0] && window == "42"
        ));
    }

    #[test]
    fn space_has_separate_edges_without_auto_repeat() {
        for edge in ["down", "up"] {
            assert!(TestCli::try_parse_from(["test", "key", edge, "space"]).is_ok());
            assert!(TestCli::try_parse_from(["test", "key", edge, "space", "--repeat"]).is_err());
        }
    }

    #[test]
    fn app_key_type_accepts_leading_hyphen_text() {
        let cli = TestCli::try_parse_from(["test", "key", "type", "-typed"]).unwrap();
        assert!(matches!(
            cli.app.command,
            DevAppCommand::Own(AppCommand::Key {
                command: KeyCommand::Type(KeyTypeOptions { text, .. })
            }) if text == "-typed"
        ));
    }

    #[test]
    fn parses_applink_url() {
        let cli = TestCli::try_parse_from([
            "test",
            "applink",
            "https://applink.lingxia.app/lxapp/open?page=order&id=42",
        ])
        .unwrap();
        assert!(matches!(
            cli.app.command,
            DevAppCommand::Applink { url, json: false }
                if url == "https://applink.lingxia.app/lxapp/open?page=order&id=42"
        ));
    }
}
