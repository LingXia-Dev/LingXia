//! Trusted automation for native terminal workspace state.

use crate::resolve::json_to_js;
use crate::{auto_err, host_automation_authority, native_terminal_authority, require_host_context};
use lxapp::LxApp;
use rong::{FromJSObject, HostError, JSContext, JSResult, JSValue, js_class, js_method};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const HOST_TIMEOUT: Duration = Duration::from_secs(8);

#[js_class(clone)]
pub(crate) struct JSTerminalDriver {}

impl JSTerminalDriver {
    pub(crate) fn new() -> Self {
        Self {}
    }
}

#[derive(FromJSObject)]
struct SurfaceOptions {
    surface: String,
}

#[derive(FromJSObject)]
struct SplitOptions {
    surface: String,
    direction: String,
}

#[derive(FromJSObject)]
struct InputOptions {
    surface: String,
    #[js_name = "paneId"]
    pane_id: Option<String>,
    text: String,
}

#[derive(FromJSObject)]
struct PaneOptions {
    surface: String,
    #[js_name = "paneId"]
    pane_id: Option<String>,
}

#[derive(FromJSObject)]
struct ReadOptions {
    surface: String,
    #[js_name = "paneId"]
    pane_id: Option<String>,
    scrollback: Option<bool>,
}

#[derive(FromJSObject)]
struct RunOptions {
    surface: String,
    #[js_name = "paneId"]
    pane_id: Option<String>,
    command: String,
    #[js_name = "timeoutMs"]
    timeout_ms: Option<f64>,
}

#[derive(FromJSObject)]
struct WaitOptions {
    surface: String,
    #[js_name = "paneId"]
    pane_id: Option<String>,
    #[js_name = "timeoutMs"]
    timeout_ms: Option<f64>,
}

#[derive(FromJSObject)]
struct MaximizeOptions {
    surface: String,
    maximized: bool,
}

fn authority(ctx: &JSContext) -> JSResult<lxapp::terminal_automation::TerminalAutomationAuthority> {
    require_host_context(ctx)?;
    if host_automation_authority(ctx).is_some() {
        return native_terminal_authority().cloned().ok_or_else(|| {
            crate::error::not_supported(
                "native terminal automation authority was not installed by host bootstrap",
            )
        });
    }
    let app = LxApp::from_ctx(ctx)?;
    lxapp::terminal_automation::TerminalAutomationAuthority::for_lxapp(&app).map_err(auto_err)
}

async fn wait_for_surface(
    authority: &lxapp::terminal_automation::TerminalAutomationAuthority,
    surface: &str,
) -> JSResult<lxapp::terminal_automation::TerminalSurfaceHandle> {
    let deadline = Instant::now() + HOST_TIMEOUT;
    loop {
        match lxapp::terminal_automation::bind_surface(authority, surface) {
            Ok(handle) => return Ok(handle),
            Err(error)
                if error.contains("is not available for this owner")
                    && Instant::now() < deadline =>
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Err(error) if error.contains("is not available for this owner") => {
                return Err(crate::error::coded(crate::error::E_NOT_FOUND, error).into());
            }
            Err(error) => return Err(auto_err(error)),
        }
    }
}

/// A pane's session in the terminal engine.
struct Pane {
    surface: lxapp::terminal_automation::TerminalSurfaceHandle,
    session: u64,
}

const POLL: Duration = Duration::from_millis(25);
const COMMAND_TIMEOUT_MS: f64 = 30_000.0;

fn deadline(timeout: Option<f64>) -> JSResult<Instant> {
    let timeout = timeout.unwrap_or(COMMAND_TIMEOUT_MS);
    if !timeout.is_finite() || !(0.0..=86_400_000.0).contains(&timeout) {
        return Err(crate::error::invalid_arg("timeoutMs must be at most a day"));
    }
    Ok(Instant::now() + Duration::from_millis(timeout as u64))
}

fn timed_out(message: &str) -> rong::RongJSError {
    crate::error::coded(crate::error::E_TIMEOUT, message).into()
}

impl Pane {
    async fn find(ctx: &JSContext, surface: &str, pane_id: Option<&str>) -> JSResult<Self> {
        let surface = wait_for_surface(&authority(ctx)?, surface.trim()).await?;
        let until = Instant::now() + HOST_TIMEOUT;
        loop {
            match surface.session(pane_id) {
                Ok(session) => return Ok(Self { surface, session }),
                // A pane that was just opened has yet to start its shell.
                Err(error) if error.contains("has not started") && Instant::now() < until => {
                    tokio::time::sleep(POLL).await;
                }
                Err(error) => {
                    return Err(crate::error::coded(crate::error::E_NOT_FOUND, error).into());
                }
            }
        }
    }

    fn ask(&self, action: &str, params: Value) -> JSResult<Value> {
        self.surface
            .engine(self.session, action, params)
            .map_err(|error| crate::error::coded(crate::error::E_NOT_FOUND, error).into())
    }

    /// The last command, or the prompt that waits for one.
    fn last_command(&self) -> JSResult<Option<Command>> {
        let mut commands = self.ask("commands", json!({}))?;
        Ok(commands
            .as_array_mut()
            .and_then(Vec::pop)
            .and_then(|command| Command::from_block(&command)))
    }

    /// Waits for a command to end and reports it with its output.
    async fn finished(&self, number: u64, until: Instant) -> JSResult<Value> {
        loop {
            let commands = self.ask("commands", json!({}))?;
            let block = commands
                .as_array()
                .into_iter()
                .flatten()
                .find(|block| block["number"] == number);
            let Some(block) = block else {
                return Err(crate::error::invalid_state(
                    "the terminal was cleared before the command could be read",
                ));
            };
            if !block["endLine"].is_null() {
                let output = self.ask("output", json!({ "line": block["promptLine"] }))?;
                let mut result = json!({ "output": output });
                for field in ["command", "cwd", "exitCode", "durationMs"] {
                    if !block[field].is_null() {
                        result[field] = block[field].clone();
                    }
                }
                return Ok(result);
            }
            if Instant::now() >= until {
                return Err(timed_out("the terminal command did not finish in time"));
            }
            tokio::time::sleep(POLL).await;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CommandState {
    Prompt,
    Running,
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Command {
    number: u64,
    state: CommandState,
}

impl Command {
    fn from_block(block: &Value) -> Option<Self> {
        let state = if !block["endLine"].is_null() {
            CommandState::Finished
        } else if !block["outputLine"].is_null() {
            CommandState::Running
        } else {
            CommandState::Prompt
        };
        Some(Self {
            number: block["number"].as_u64()?,
            state,
        })
    }
}

fn split_direction(value: &str) -> JSResult<&str> {
    match value {
        "left" | "right" | "up" | "down" => Ok(value),
        other => Err(crate::error::invalid_arg(format!(
            "unknown terminal split direction '{other}' (expected left | right | up | down)"
        ))),
    }
}

#[js_class(rename = "TerminalDriver")]
impl JSTerminalDriver {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(HostError::new(
            rong::error::E_ILLEGAL_CONSTRUCTOR,
            "Use lx.automation().terminal",
        )
        .into())
    }

    /// Read the native pane tree and the visual configuration it has consumed.
    #[js_method]
    async fn snapshot(&self, ctx: JSContext, options: JSValue) -> JSResult<JSValue> {
        let authority = authority(&ctx)?;
        let options = options.to_rust::<SurfaceOptions>()?;
        let handle = wait_for_surface(&authority, options.surface.trim()).await?;
        let snapshot = handle.snapshot().map_err(auto_err)?;
        json_to_js(&ctx, &snapshot)
    }

    /// Send text to the focused pane through the native PTY input path.
    #[js_method]
    async fn input(&self, ctx: JSContext, options: JSValue) -> JSResult<JSValue> {
        let authority = authority(&ctx)?;
        let options = options.to_rust::<InputOptions>()?;
        let surface = options.surface.trim();
        if surface.is_empty() {
            return Err(crate::error::invalid_arg(
                "terminal input requires a surface id",
            ));
        }
        if let Some(pane_id) = options.pane_id.as_deref() {
            let pane = Pane::find(&ctx, surface, Some(pane_id)).await?;
            pane.ask("write", json!({ "text": options.text }))?;
            let snapshot = pane.surface.snapshot().map_err(auto_err)?;
            return json_to_js(&ctx, &snapshot);
        }
        let handle = wait_for_surface(&authority, surface).await?;
        let snapshot = handle
            .run_command("input", json!({ "text": options.text }), HOST_TIMEOUT)
            .await
            .map_err(auto_err)?;
        json_to_js(&ctx, &snapshot)
    }

    /// Read a pane's text, and what runs in it.
    #[js_method]
    async fn read(&self, ctx: JSContext, options: JSValue) -> JSResult<JSValue> {
        let options = options.to_rust::<ReadOptions>()?;
        let pane = Pane::find(&ctx, &options.surface, options.pane_id.as_deref()).await?;
        let scrollback = options.scrollback.unwrap_or(false);
        let text = pane.ask("read", json!({ "scrollback": scrollback }))?;
        json_to_js(&ctx, &text)
    }

    /// Type a command at a pane's prompt and wait for it to end.
    #[js_method]
    async fn run(&self, ctx: JSContext, options: JSValue) -> JSResult<JSValue> {
        let options = options.to_rust::<RunOptions>()?;
        let command = one_line(&options.command)?;
        let until = deadline(options.timeout_ms)?;
        let pane = Pane::find(&ctx, &options.surface, options.pane_id.as_deref()).await?;
        let number = loop {
            match pane.last_command()? {
                Some(Command {
                    number,
                    state: CommandState::Prompt,
                }) => break number,
                Some(Command {
                    state: CommandState::Running,
                    ..
                }) => {
                    return Err(crate::error::invalid_state(
                        "a command is still running in the terminal",
                    ));
                }
                _ if Instant::now() >= until => {
                    return Err(timed_out(
                        "the terminal shows no prompt; its shell may have no integration",
                    ));
                }
                _ => tokio::time::sleep(POLL).await,
            }
        };
        pane.ask("write", json!({ "text": format!("{command}\r") }))?;
        json_to_js(&ctx, &pane.finished(number, until).await?)
    }

    /// Wait for the command a pane runs, or report the last one if none does.
    #[js_method(rename = "waitForCommand")]
    async fn wait_for_command(&self, ctx: JSContext, options: JSValue) -> JSResult<JSValue> {
        let options = options.to_rust::<WaitOptions>()?;
        let until = deadline(options.timeout_ms)?;
        let pane = Pane::find(&ctx, &options.surface, options.pane_id.as_deref()).await?;
        let commands = pane.ask("commands", json!({}))?;
        let started = commands
            .as_array()
            .into_iter()
            .flatten()
            .rev()
            .filter_map(Command::from_block)
            .find(|command| command.state != CommandState::Prompt);
        let Some(command) = started else {
            return Err(crate::error::invalid_state(
                "no command has run in the terminal",
            ));
        };
        json_to_js(&ctx, &pane.finished(command.number, until).await?)
    }

    /// Close a pane, and its tab with the last one, without asking.
    #[js_method(rename = "closePane")]
    async fn close_pane(&self, ctx: JSContext, options: JSValue) -> JSResult<()> {
        let options = options.to_rust::<PaneOptions>()?;
        let pane = Pane::find(&ctx, &options.surface, options.pane_id.as_deref()).await?;
        pane.surface
            .run_command(
                "closePane",
                json!({ "paneId": options.pane_id }),
                HOST_TIMEOUT,
            )
            .await
            .map_err(auto_err)?;
        // The host answers before it takes the pane down: with the last one the surface goes too.
        let until = Instant::now() + HOST_TIMEOUT;
        while pane.surface.has_session(pane.session) {
            if Instant::now() >= until {
                return Err(timed_out("the terminal pane did not close in time"));
            }
            tokio::time::sleep(POLL).await;
        }
        Ok(())
    }

    /// Expand one native terminal surface to the full content area, or put it
    /// back at its docked size.
    #[js_method(rename = "setMaximized")]
    async fn set_maximized(&self, ctx: JSContext, options: JSValue) -> JSResult<JSValue> {
        let authority = authority(&ctx)?;
        let options = options.to_rust::<MaximizeOptions>()?;
        let surface = options.surface.trim();
        if surface.is_empty() {
            return Err(crate::error::invalid_arg(
                "terminal setMaximized requires a surface id",
            ));
        }
        let handle = wait_for_surface(&authority, surface).await?;
        let snapshot = handle
            .run_command(
                "setMaximized",
                json!({ "maximized": options.maximized }),
                HOST_TIMEOUT,
            )
            .await
            .map_err(auto_err)?;
        json_to_js(&ctx, &snapshot)
    }

    /// Open a tab in one native terminal surface, and activate it.
    #[js_method(rename = "newTab")]
    async fn new_tab(&self, ctx: JSContext, options: JSValue) -> JSResult<JSValue> {
        let authority = authority(&ctx)?;
        let options = options.to_rust::<SurfaceOptions>()?;
        let surface = options.surface.trim();
        if surface.is_empty() {
            return Err(crate::error::invalid_arg(
                "terminal newTab requires a surface id",
            ));
        }
        let handle = wait_for_surface(&authority, surface).await?;
        let snapshot = handle
            .run_command("newTab", json!({}), HOST_TIMEOUT)
            .await
            .map_err(auto_err)?;
        json_to_js(&ctx, &snapshot)
    }

    /// Split the active pane in one native terminal surface.
    #[js_method]
    async fn split(&self, ctx: JSContext, options: JSValue) -> JSResult<JSValue> {
        let authority = authority(&ctx)?;
        let options = options.to_rust::<SplitOptions>()?;
        let surface = options.surface.trim();
        if surface.is_empty() {
            return Err(crate::error::invalid_arg(
                "terminal split requires a surface id",
            ));
        }
        let direction = split_direction(options.direction.trim())?;
        let handle = wait_for_surface(&authority, surface).await?;
        let snapshot = handle
            .run_command("split", json!({ "direction": direction }), HOST_TIMEOUT)
            .await
            .map_err(auto_err)?;
        json_to_js(&ctx, &snapshot)
    }
}

/// As written: a shell may keep a command that starts with a space out of its history.
fn one_line(command: &str) -> JSResult<&str> {
    let command = command.trim_end_matches(['\n', '\r']);
    if command.trim().is_empty() || command.contains(['\n', '\r']) {
        return Err(crate::error::invalid_arg(
            "terminal run requires one line of command",
        ));
    }
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::{Command, CommandState, one_line, split_direction};
    use serde_json::json;

    #[test]
    fn a_block_says_how_far_its_command_is() {
        let state = |block| Command::from_block(&block).unwrap().state;
        let prompt = json!({ "number": 1, "promptLine": 0, "outputLine": null, "endLine": null });
        assert_eq!(state(prompt), CommandState::Prompt);
        let running = json!({ "number": 1, "outputLine": 1, "endLine": null });
        assert_eq!(state(running), CommandState::Running);
        let done = json!({ "number": 1, "outputLine": null, "endLine": 4 });
        assert_eq!(state(done), CommandState::Finished);
    }

    #[test]
    fn a_command_is_typed_as_written() {
        assert_eq!(one_line(" echo x \n").unwrap(), " echo x ");
        assert!(one_line(" \n").is_err() && one_line("a\nb").is_err());
    }

    #[test]
    fn split_direction_is_semantic_and_closed() {
        assert_eq!(split_direction("right").unwrap(), "right");
        assert!(split_direction("bottom").is_err());
    }
}
