use crate::output;
use crate::transport::Transport;
use anyhow::{Result, bail};
use clap::{Args, Subcommand, ValueEnum};
use lingxia_control_protocol::methods;
use serde_json::{Map, Value, json};

#[cfg(feature = "dev")]
mod dev;
#[cfg(feature = "dev")]
pub use dev::*;

/// What these commands need beyond the transport.
///
/// `lxdev` fills this from a dev session; a shipped product fills it from
/// itself, which is why it is not the session type — a product has no session
/// id and its target is simply the OS it is running on.
pub struct AppContext<'a> {
    pub transport: &'a dyn Transport,
    /// Platform name the app is running on, as `app.doctor` reports it.
    pub target: String,
    /// Dev session id, when there is one.
    pub session: Option<String>,
}

/// What a shipped product exposes about its own windows.
#[derive(Subcommand, Clone)]
pub enum AppCommand {
    /// Report host-window automation capabilities
    Doctor {
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Capture a PNG screenshot of the host app's window (defaults to main window)
    Screenshot {
        /// Window target: `main` (default), `focused`, `overlay`, or a window id from `windows`
        #[arg(long)]
        window: Option<String>,
        /// Output path; use `-` for stdout. Default:
        /// `.lingxia/screenshots/app-<target>-<ts>.png`
        #[arg(long, short = 'o')]
        output: Option<String>,
        /// Print the JSON envelope (`image.data`, `width`, `height`, `size_bytes`)
        #[arg(long)]
        json: bool,
    },
    /// List the host app's top-level windows
    Windows {
        /// Print JSON output
        #[arg(long)]
        json: bool,
    },
    /// Send pointer input to the host app window (defaults to main window)
    Pointer {
        #[command(subcommand)]
        command: PointerCommand,
    },
    /// Send keyboard input to the host app's focused window (including a focused feedback overlay)
    Key {
        #[command(subcommand)]
        command: KeyCommand,
    },
}

#[derive(Subcommand, Clone)]
pub enum KeyCommand {
    /// Type literal text into the focused control
    Type(KeyTypeOptions),
    /// Press a key with optional modifiers
    Press(KeyPressOptions),
    /// Hold Space without auto-repeat
    Down(KeyEdgeOptions),
    /// Release Space
    Up(KeyEdgeOptions),
}

#[derive(Args, Clone)]
pub struct KeyEdgeOptions {
    #[arg(value_parser = ["space"])]
    key: String,
    #[command(flatten)]
    target: KeyTargetOptions,
}

#[derive(Args, Clone)]
pub struct KeyTypeOptions {
    /// Text to type
    #[arg(allow_hyphen_values = true)]
    text: String,
    /// Send the text as one key event instead of a key per character
    #[arg(long)]
    raw: bool,
    #[command(flatten)]
    target: KeyTargetOptions,
}

#[derive(Args, Clone)]
pub struct KeyPressOptions {
    /// A single character or a named key (return, tab, escape, delete, space, arrows)
    key: String,
    /// Modifier keys held during the press (repeatable: ctrl, shift, alt, meta)
    #[arg(long = "modifier", value_enum)]
    modifiers: Vec<KeyModifierArg>,
    #[command(flatten)]
    target: KeyTargetOptions,
}

#[derive(Args, Clone)]
pub struct KeyTargetOptions {
    /// Target window: `focused` (default, including a focused feedback overlay),
    /// `main`, `overlay`, or a window id from `windows`.
    #[arg(long)]
    window: Option<String>,
    /// Print JSON output
    #[arg(long)]
    json: bool,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum KeyModifierArg {
    Ctrl,
    Shift,
    Alt,
    Meta,
}

impl KeyModifierArg {
    fn as_protocol_str(self) -> &'static str {
        match self {
            Self::Ctrl => "control",
            Self::Shift => "shift",
            Self::Alt => "option",
            Self::Meta => "command",
        }
    }
}

#[derive(Subcommand, Clone)]
pub enum PointerCommand {
    /// Move the pointer to a window content coordinate
    Move(PointerPointOptions),
    /// Press a pointer button at a window content coordinate
    Down(PointerButtonPointOptions),
    /// Release a pointer button at a window content coordinate
    Up(PointerButtonPointOptions),
    /// Click at a window content coordinate
    Click(PointerClickOptions),
    /// Drag between two window content coordinates
    Drag(PointerDragOptions),
    /// Scroll at a window content coordinate
    Scroll(PointerScrollOptions),
}

#[derive(Args, Clone)]
pub struct PointerTargetOptions {
    /// Target window: `main` (default), `focused`, `overlay`, or a window id from `windows`.
    #[arg(long)]
    window: Option<String>,
    /// Print JSON output
    #[arg(long)]
    json: bool,
}

#[derive(Args, Clone)]
pub struct PointerPointOptions {
    /// Target point `x,y` in platform window-content units
    #[arg(long, value_parser = parse_point, allow_hyphen_values = true)]
    at: [f64; 2],
    #[command(flatten)]
    target: PointerTargetOptions,
}

#[derive(Args, Clone)]
pub struct PointerButtonPointOptions {
    /// Target point `x,y` in platform window-content units
    #[arg(long, value_parser = parse_point, allow_hyphen_values = true)]
    at: [f64; 2],
    /// Pointer button
    #[arg(long, value_enum, default_value = "left")]
    button: MouseButtonArg,
    #[command(flatten)]
    target: PointerTargetOptions,
}

#[derive(Args, Clone)]
pub struct PointerClickOptions {
    /// Target point `x,y` in platform window-content units
    #[arg(long, value_parser = parse_point, allow_hyphen_values = true)]
    at: [f64; 2],
    /// Pointer button
    #[arg(long, value_enum, default_value = "left")]
    button: MouseButtonArg,
    /// Number of clicks to report in the event
    #[arg(long, default_value_t = 1)]
    click_count: u8,
    #[command(flatten)]
    target: PointerTargetOptions,
}

#[derive(Args, Clone)]
pub struct PointerDragOptions {
    /// Starting point `x,y` in platform window-content units
    #[arg(long, value_parser = parse_point, allow_hyphen_values = true)]
    from: [f64; 2],
    /// Ending point `x,y` in platform window-content units
    #[arg(long, value_parser = parse_point, allow_hyphen_values = true)]
    to: [f64; 2],
    /// Pointer button
    #[arg(long, value_enum, default_value = "left")]
    button: MouseButtonArg,
    #[command(flatten)]
    target: PointerTargetOptions,
}

#[derive(Args, Clone)]
pub struct PointerScrollOptions {
    /// Target point `x,y` in platform window-content units
    #[arg(long, value_parser = parse_point, allow_hyphen_values = true)]
    at: [f64; 2],
    /// Horizontal scroll delta in platform window-content units
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    dx: f64,
    /// Vertical scroll delta in platform window-content units (positive scrolls down)
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    dy: f64,
    #[command(flatten)]
    target: PointerTargetOptions,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum MouseButtonArg {
    Left,
    Right,
    Middle,
}

impl MouseButtonArg {
    fn as_protocol_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Middle => "middle",
        }
    }
}

/// Run one of the product's own window commands.
pub fn execute_own(context: &AppContext, command: AppCommand) -> Result<()> {
    match command {
        AppCommand::Doctor { json } => execute_doctor(context, json),
        AppCommand::Screenshot {
            window,
            output,
            json,
        } => execute_screenshot(context, window, output, json),
        AppCommand::Windows { json } => execute_windows(context, json),
        AppCommand::Pointer { command } => {
            require_desktop_input(context, "pointer")?;
            execute_pointer(context, command)
        }
        AppCommand::Key { command } => {
            require_desktop_input(context, "key")?;
            execute_key(context, command)
        }
    }
}

fn execute_doctor(context: &AppContext, json_output: bool) -> Result<()> {
    let data = doctor_data(context)?;
    if json_output {
        println!("{}", encode_machine_json(&data)?);
        return Ok(());
    }
    print_doctor(context, &data);
    Ok(())
}

fn doctor_data(context: &AppContext) -> Result<Value> {
    let mut data = context
        .transport
        .request(methods::app::DOCTOR, None)?
        .unwrap_or_else(|| json!({}));
    if let (Value::Object(map), Some(session)) = (&mut data, context.session.as_ref()) {
        map.insert("session_id".to_string(), json!(session));
    }
    Ok(data)
}

fn print_doctor(context: &AppContext, data: &Value) {
    let capabilities = data.get("capabilities").and_then(Value::as_object);
    let supported = |name: &str| {
        capabilities
            .and_then(|caps| caps.get(name))
            .and_then(|cap| cap.get("supported"))
            .and_then(Value::as_bool)
            .unwrap_or(false)
    };
    if let Some(session) = context.session.as_ref() {
        println!("session      {session}");
    }
    println!(
        "platform     {}",
        data.get("platform").and_then(Value::as_str).unwrap_or("-")
    );
    println!(
        "coordinates  {}",
        data.pointer("/coordinate_spaces/window")
            .and_then(Value::as_str)
            .unwrap_or("-")
    );
    for name in ["windows", "screenshot", "mouse", "keyboard"] {
        println!("{name:<12} {}", if supported(name) { "yes" } else { "no" });
    }
    let modifiers = data
        .pointer("/capabilities/keyboard_modifiers/reliability")
        .and_then(Value::as_str)
        .unwrap_or("unsupported");
    println!("modifiers    {modifiers}");
}

fn require_desktop_input(context: &AppContext, what: &str) -> Result<()> {
    let hint = match context.target.as_str() {
        "macos" | "windows" | "lxapp" => return Ok(()),
        "android" => "`adb shell input`",
        "harmony" => "`hdc shell uitest uiInput`",
        // Named without a binary: this table is mounted by more than one.
        _ => "the `page click/type` commands",
    };
    bail!(
        "app {what} is desktop-only; on {} use {hint}",
        context.target
    )
}

fn execute_windows(context: &AppContext, json: bool) -> Result<()> {
    let data = context
        .transport
        .request(methods::app::WINDOWS, None)?
        .unwrap_or(Value::Array(Vec::new()));

    if json {
        println!("{}", encode_machine_json(&data)?);
        return Ok(());
    }

    let Some(array) = data.as_array() else {
        println!("{}", encode_machine_json(&data)?);
        return Ok(());
    };
    if array.is_empty() {
        println!("No windows reported by host app.");
        return Ok(());
    }
    println!(
        "{:<12}  {:<5}  {:<5}  {:<7}  {:<9}  TITLE",
        "ID", "FOCUS", "MAIN", "VISIBLE", "SIZE"
    );
    for win in array {
        let id = win.get("id").and_then(Value::as_str).unwrap_or("-");
        let focused = win.get("focused").and_then(Value::as_bool).unwrap_or(false);
        let main = win.get("main").and_then(Value::as_bool).unwrap_or(false);
        let visible = win.get("visible").and_then(Value::as_bool).unwrap_or(false);
        let width = win.get("width").and_then(Value::as_u64).unwrap_or(0);
        let height = win.get("height").and_then(Value::as_u64).unwrap_or(0);
        let title = win.get("title").and_then(Value::as_str).unwrap_or("");
        println!(
            "{:<12}  {:<5}  {:<5}  {:<7}  {:<9}  {}",
            id,
            if focused { "yes" } else { "no" },
            if main { "yes" } else { "no" },
            if visible { "yes" } else { "no" },
            format!("{}x{}", width, height),
            title,
        );
    }
    Ok(())
}

fn execute_screenshot(
    context: &AppContext,
    window: Option<String>,
    output: Option<String>,
    json: bool,
) -> Result<()> {
    let args = window.as_ref().map(|id| json!({ "window_id": id }));
    let data = context
        .transport
        .request(methods::app::SCREENSHOT, args)?
        .unwrap_or(Value::Null);

    if json {
        println!("{}", serde_json::to_string(&data)?);
        return Ok(());
    }

    let bytes = output::decode_png_payload(&data, methods::app::SCREENSHOT)?;
    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let target = output::safe_component(&context.target);
    output::write_png(output, format!("app-{target}-{ts}.png"), &bytes)
}

fn execute_pointer(context: &AppContext, command: PointerCommand) -> Result<()> {
    let (target, actions): (PointerTargetOptions, Vec<Value>) = match command {
        PointerCommand::Move(options) => (
            options.target,
            vec![json!({ "kind": "move", "x": options.at[0], "y": options.at[1] })],
        ),
        PointerCommand::Down(options) => (
            options.target,
            vec![json!({
                "kind": "down",
                "x": options.at[0],
                "y": options.at[1],
                "button": options.button.as_protocol_str(),
            })],
        ),
        PointerCommand::Up(options) => (
            options.target,
            vec![json!({
                "kind": "up",
                "x": options.at[0],
                "y": options.at[1],
                "button": options.button.as_protocol_str(),
            })],
        ),
        PointerCommand::Click(options) => {
            if options.click_count == 0 {
                bail!("--click-count must be greater than zero");
            }
            (
                options.target,
                vec![
                    json!({ "kind": "move", "x": options.at[0], "y": options.at[1] }),
                    json!({
                        "kind": "click",
                        "x": options.at[0],
                        "y": options.at[1],
                        "button": options.button.as_protocol_str(),
                        "click_count": options.click_count,
                    }),
                ],
            )
        }
        PointerCommand::Drag(options) => (
            options.target,
            vec![json!({
                "kind": "drag",
                "from_x": options.from[0],
                "from_y": options.from[1],
                "to_x": options.to[0],
                "to_y": options.to[1],
                "button": options.button.as_protocol_str(),
            })],
        ),
        PointerCommand::Scroll(options) => (
            options.target,
            vec![json!({
                "kind": "scroll",
                "x": options.at[0],
                "y": options.at[1],
                "dx": options.dx,
                "dy": options.dy,
            })],
        ),
    };

    let mut data = Value::Null;
    for action in actions {
        let payload = action_payload(target.window.clone(), action);
        data = context
            .transport
            .request(methods::app::MOUSE, Some(payload))?
            .unwrap_or(Value::Null);
    }

    if target.json {
        println!("{}", encode_machine_json(&data)?);
        return Ok(());
    }
    Ok(())
}

fn execute_key(context: &AppContext, command: KeyCommand) -> Result<()> {
    let (target, action) = match command {
        KeyCommand::Down(options) => (options.target, json!({"kind":"down","key":options.key})),
        KeyCommand::Up(options) => (options.target, json!({"kind":"up","key":options.key})),
        KeyCommand::Type(options) => (
            options.target,
            json!({ "kind": "type", "text": options.text, "raw": options.raw }),
        ),
        KeyCommand::Press(options) => {
            let modifiers: Vec<&str> = options
                .modifiers
                .iter()
                .map(|modifier| modifier.as_protocol_str())
                .collect();
            (
                options.target,
                json!({
                    "kind": "press",
                    "key": options.key,
                    "modifiers": modifiers,
                }),
            )
        }
    };

    let payload = action_payload(target.window, action);
    let data = context
        .transport
        .request(methods::app::KEYBOARD, Some(payload))?
        .unwrap_or(Value::Null);

    if target.json {
        println!("{}", encode_machine_json(&data)?);
        return Ok(());
    }
    if data.get("modifier_reliability").and_then(Value::as_str) == Some("best_effort") {
        eprintln!(
            "Warning: Windows app modifier chords are best-effort; verify the resulting state."
        );
    }
    Ok(())
}

fn action_payload(window: Option<String>, action: Value) -> Value {
    let mut payload = Map::new();
    if let Some(window) = window {
        payload.insert("window_id".to_string(), Value::String(window));
    }
    payload.insert("action".to_string(), action);
    Value::Object(payload)
}

fn encode_machine_json(value: &Value) -> Result<String> {
    serde_json::to_string(value).map_err(Into::into)
}

fn parse_point(raw: &str) -> Result<[f64; 2], String> {
    let (x, y) = raw.split_once(',').ok_or("expected x,y")?;
    let parse = |v: &str| v.trim().parse::<f64>().map_err(|e| format!("{v}: {e}"));
    Ok([parse(x)?, parse(y)?])
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    /// A product mounts only the window commands; `applink` is development
    /// tooling its control socket refuses.
    #[test]
    fn product_window_commands_do_not_include_applink() {
        use clap::CommandFactory;

        #[derive(Parser)]
        struct ProductCli {
            #[command(subcommand)]
            command: AppCommand,
        }
        let names: Vec<String> = ProductCli::command()
            .get_subcommands()
            .map(|command| command.get_name().to_string())
            .collect();
        assert!(!names.iter().any(|name| name == "applink"), "{names:?}");
        assert!(!names.iter().any(|name| name == "system"), "{names:?}");
        assert!(names.iter().any(|name| name == "screenshot"), "{names:?}");
    }

    #[test]
    fn machine_json_is_compact() {
        assert_eq!(
            encode_machine_json(&json!({ "ok": true, "action": "click" })).unwrap(),
            r#"{"ok":true,"action":"click"}"#
        );
    }
}
