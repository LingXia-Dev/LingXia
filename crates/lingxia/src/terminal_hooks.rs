//! What the host decides about its terminals and hears from them.

#[cfg(feature = "terminal-runtime")]
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
#[cfg(feature = "terminal-runtime")]
use std::sync::{LazyLock, Mutex, OnceLock, mpsc};
use std::time::Duration;

/// The terminal something is about.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Session {
    pub id: u64,
    /// The `key` the terminal was opened with, shared by its tabs and panes.
    pub key: Option<String>,
}

/// What a new tab or pane runs, for the host to change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Launch {
    /// The `key` the terminal was opened with.
    pub key: Option<String>,
    /// The user's shell if `None`. It gets `args` as they are.
    pub program: Option<String>,
    pub args: Vec<String>,
    /// Added to the environment.
    pub env: Vec<(String, String)>,
    /// The directory of the pane it was opened from, if any.
    pub cwd: Option<PathBuf>,
}

/// A program wants to replace what the user copied (OSC 52).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ClipboardWrite {
    pub session: Session,
    pub text: String,
    /// The user is in this terminal.
    pub focused: bool,
}

/// A program sent a notification (OSC 9, 99 or 777).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Notification {
    pub session: Session,
    pub title: Option<String>,
    pub body: String,
    /// The user is in this terminal.
    pub focused: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProgramState {
    Idle,
    Working,
    /// Finished, and the user has not seen the result.
    Done,
    /// Cannot go on until the user does something.
    Blocked,
    Error,
}

/// What one program, or one part of its work, says it is doing (OSC 7501).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Program {
    /// A path such as `build/test`; empty for the program itself.
    pub id: String,
    pub state: ProgramState,
    /// `permission`, `question` or `auth`.
    pub blocked_on: Option<String>,
    pub progress: Option<u8>,
    /// Such as `cargo` or `claude-code`.
    pub app: Option<String>,
    pub title: Option<String>,
    pub message: Option<String>,
}

/// Everything the programs in a session now say. Empty when they are gone.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProgramStatus {
    pub session: Session,
    pub programs: Vec<Program>,
}

/// A command ended. Only shells with integration report it: bash, zsh, fish and PowerShell.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CommandFinished {
    pub session: Session,
    pub command: Option<String>,
    pub cwd: Option<String>,
    pub exit_code: Option<i32>,
    pub duration: Option<Duration>,
}

type Handler<T> = Option<Arc<dyn Fn(T) + Send + Sync>>;
type Decision<T> = Option<Arc<dyn Fn(&T) -> bool + Send + Sync>>;
type LaunchHook = Option<Arc<dyn Fn(&mut Launch) + Send + Sync>>;

/// From [`HostAddon::install_terminal_hooks`](crate::HostAddon::install_terminal_hooks).
///
/// Everything a program sends is untrusted text. Each hook is set once; setting it twice is an
/// error. `on_` hooks run one after another on a thread of their own and may block; the others
/// hold up the terminal and must return at once.
///
/// ```
/// fn hooks(hooks: &mut lingxia::terminal::Hooks) -> Result<(), String> {
///     hooks.launch(|launch| {
///         if launch.key.as_deref() == Some("agent") {
///             launch.program = Some("claude".to_string());
///         }
///     })?;
///     hooks.on_command_finished(|done| println!("{:?} {:?}", done.command, done.exit_code))
/// }
/// ```
#[derive(Default)]
pub struct Hooks {
    launch: LaunchHook,
    clipboard: Decision<ClipboardWrite>,
    notification: Handler<Notification>,
    status: Handler<ProgramStatus>,
    command: Handler<CommandFinished>,
}

fn set<T>(slot: &mut Option<T>, hook: T, name: &str) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!("{name} is already set"));
    }
    *slot = Some(hook);
    Ok(())
}

impl Hooks {
    /// Changes what a new tab or pane runs.
    pub fn launch(
        &mut self,
        hook: impl Fn(&mut Launch) + Send + Sync + 'static,
    ) -> Result<(), String> {
        set(&mut self.launch, Arc::new(hook), "launch")
    }

    /// Whether a program may replace what the user copied. Without this hook, only one in the
    /// terminal the user is in may.
    pub fn allow_clipboard_write(
        &mut self,
        hook: impl Fn(&ClipboardWrite) -> bool + Send + Sync + 'static,
    ) -> Result<(), String> {
        set(&mut self.clipboard, Arc::new(hook), "allow_clipboard_write")
    }

    /// Shows a program's notification. Without this hook the system does, if the host has
    /// `capabilities.notifications` and the user is elsewhere. The tab and the Dock or taskbar are
    /// marked regardless.
    pub fn on_notification(
        &mut self,
        hook: impl Fn(Notification) + Send + Sync + 'static,
    ) -> Result<(), String> {
        set(&mut self.notification, Arc::new(hook), "on_notification")
    }

    pub fn on_program_status(
        &mut self,
        hook: impl Fn(ProgramStatus) + Send + Sync + 'static,
    ) -> Result<(), String> {
        set(&mut self.status, Arc::new(hook), "on_program_status")
    }

    pub fn on_command_finished(
        &mut self,
        hook: impl Fn(CommandFinished) + Send + Sync + 'static,
    ) -> Result<(), String> {
        set(&mut self.command, Arc::new(hook), "on_command_finished")
    }
}

#[cfg(feature = "terminal-runtime")]
static HOOKS: OnceLock<Hooks> = OnceLock::new();

/// What is known of an open session.
#[cfg(feature = "terminal-runtime")]
#[derive(Clone, Default)]
struct Opened {
    key: Option<String>,
    shell: Option<String>,
}

#[cfg(feature = "terminal-runtime")]
static OPENED: LazyLock<Mutex<HashMap<u64, Opened>>> = LazyLock::new(Mutex::default);

#[cfg(feature = "terminal-runtime")]
fn opened(id: u64) -> Opened {
    let opened = OPENED.lock().ok();
    opened
        .and_then(|opened| opened.get(&id).cloned())
        .unwrap_or_default()
}

/// The shell the user picked for a session, by name.
#[cfg(feature = "terminal-runtime")]
#[doc(hidden)]
pub fn session_shell(id: u64) -> Option<String> {
    opened(id).shell
}

/// How a tab or pane opens.
#[cfg(feature = "terminal-runtime")]
#[doc(hidden)]
#[derive(Debug, Default)]
pub struct Opening {
    pub cwd: Option<PathBuf>,
    /// One of `lingxia_terminal::shells`, instead of the one in the settings.
    pub shell: Option<String>,
    /// A pane of a layout to restore, whose directory, shell and text it gets.
    pub restored: Option<u64>,
}

#[cfg(feature = "terminal-runtime")]
pub(crate) fn install() -> crate::Result<()> {
    let mut hooks = Hooks::default();
    crate::host_addon::run_install_terminal_hooks(&mut hooks)
        .map_err(|error| crate::Error::internal(format!("terminal hook: {error}")))?;
    HOOKS
        .set(hooks)
        .map_err(|_| crate::Error::internal("terminal hooks were already installed"))
}

/// Runs `hook` after the ones before it.
#[cfg(feature = "terminal-runtime")]
fn later(hook: impl FnOnce() + Send + 'static) {
    type Job = Box<dyn FnOnce() + Send>;
    /// A hook that hangs must not take the memory with it.
    const MAX_WAITING: usize = 1024;
    static QUEUE: LazyLock<Option<mpsc::SyncSender<Job>>> = LazyLock::new(|| {
        let (sender, jobs) = mpsc::sync_channel::<Job>(MAX_WAITING);
        std::thread::Builder::new()
            .name("lingxia-terminal-hooks".to_string())
            .spawn(move || {
                for job in jobs {
                    // One bad hook must not silence the rest.
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                }
            })
            .ok()
            .map(|_| sender)
    });
    if let Some(queue) = &*QUEUE
        && queue.try_send(Box::new(hook)).is_err()
    {
        static DROPPED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dropped = DROPPED.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if dropped.is_power_of_two() {
            log::warn!("the host's terminal hooks are not keeping up; events dropped: {dropped}");
        }
    }
}

/// Runs a hook on the caller's thread, where a panic would end the app. Returns whether it returned.
#[cfg(feature = "terminal-runtime")]
fn guarded(name: &str, hook: impl FnOnce()) -> bool {
    let returned = std::panic::catch_unwind(std::panic::AssertUnwindSafe(hook)).is_ok();
    if !returned {
        log::error!("the terminal's {name} hook panicked");
    }
    returned
}

/// Opens a session for a tab or pane of `surface` as the user's settings and the host say.
#[cfg(feature = "terminal-runtime")]
#[doc(hidden)]
pub fn open_session(surface: &str, cols: u16, rows: u16, opening: Opening) -> u64 {
    let config = lingxia_terminal_config::runtime::current_config();
    let key = lxapp::shell_surface_key(surface);
    let restored = opening.restored.and_then(crate::terminal_sessions::take);
    let (mut cwd, mut wanted) = (opening.cwd, opening.shell);
    if let Some(restored) = &restored {
        // The directory may be gone.
        cwd = restored.state.cwd.clone().filter(|cwd| cwd.is_dir());
        wanted = restored.shell.clone();
    }
    let shell = wanted.and_then(|name| {
        let mut shells = lingxia_terminal::shells().into_iter();
        shells.find(|shell| shell.name == name)
    });
    let picked = shell.as_ref().map(|shell| shell.name.clone());
    let (program, args) = match shell {
        Some(shell) => (Some(shell.program), shell.args),
        None => (
            (!config.shell.program.trim().is_empty()).then_some(config.shell.program),
            config.shell.args,
        ),
    };
    let mut launch = Launch {
        key: key.clone(),
        program,
        args,
        env: Vec::new(),
        cwd,
    };
    if let Some(hook) = HOOKS.get().and_then(|hooks| hooks.launch.as_ref()) {
        let before = launch.clone();
        if !guarded("launch", || hook(&mut launch)) {
            launch = before;
        }
    }
    let named = launch.program.clone();
    let mut spec = lingxia_terminal::TerminalSessionSpec {
        cwd: launch.cwd,
        // Without arguments a known shell still gets its integration.
        args: (!launch.args.is_empty()).then_some(launch.args),
        program: launch.program,
        env: launch.env,
        scrollback_limit: Some(config.scrollback.lines as usize),
        shell_integration: true,
        ..Default::default()
    };
    let restored = restored.map(|restored| restored.state);
    let create = |spec| match &restored {
        Some(restored) => {
            lingxia_terminal::terminal_create_with_restore(cols, rows, spec, restored).unwrap_or(0)
        }
        None => lingxia_terminal::terminal_create_with_spec(cols, rows, spec),
    };
    let mut id = create(spec.clone());
    if id == 0
        && let Some(program) = named
    {
        // An empty pane would say nothing of a shell that was moved or uninstalled.
        spec.notice = Some(
            lingxia_platform::i18n::text(
                "terminal.shell_failed",
                "Could not start {program}. This is your default shell.",
            )
            .replace("{program}", &program),
        );
        spec.program = None;
        spec.args = None;
        id = create(spec);
    }
    if id != 0
        && let Ok(mut opened) = OPENED.lock()
    {
        opened.insert(id, Opened { key, shell: picked });
    }
    id
}

#[cfg(feature = "terminal-runtime")]
#[doc(hidden)]
pub fn close_session(id: u64) {
    lingxia_terminal::terminal_close(id);
    if let Ok(mut opened) = OPENED.lock() {
        opened.remove(&id);
    }
}

/// What is left for the desktop to do after a session's events.
#[cfg(feature = "terminal-runtime")]
#[doc(hidden)]
#[derive(Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Requests {
    /// To be put on the clipboard.
    pub clipboard: Option<String>,
    /// The bell rang or a notification came.
    pub attention: bool,
    /// The bell is to be heard.
    pub bell: bool,
}

/// Passes a session's new events on to the host.
#[cfg(feature = "terminal-runtime")]
#[doc(hidden)]
pub fn take_requests(id: u64) -> Requests {
    let batch = lingxia_terminal::terminal_events_drain_data(id).unwrap_or_default();
    if batch.events.is_empty() {
        return Requests::default();
    }
    let session = Session {
        id,
        key: opened(id).key,
    };
    let focused = lingxia_terminal::terminal_is_focused(id);
    let events = batch.events.into_iter().map(|event| event.kind);
    let settings = lingxia_terminal_config::runtime::current_config().notifications;
    let no_hooks = Hooks::default();
    let hooks = HOOKS.get().unwrap_or(&no_hooks);
    let (requests, notice) = dispatch(hooks, &settings, session, focused, events);
    if let Some(notice) = notice {
        show(id, notice);
    }
    requests
}

#[cfg(feature = "terminal-runtime")]
fn dispatch(
    hooks: &Hooks,
    settings: &lingxia_terminal_config::NotificationsConfig,
    session: Session,
    focused: bool,
    events: impl Iterator<Item = lingxia_terminal::TerminalEventKind>,
) -> (Requests, Option<Notice>) {
    use lingxia_terminal::TerminalEventKind;

    let mut requests = Requests::default();
    let mut notice = None;
    for event in events {
        let session = session.clone();
        match event {
            TerminalEventKind::ClipboardStore { clipboard, text } if clipboard == "clipboard" => {
                let write = ClipboardWrite {
                    session,
                    text,
                    focused,
                };
                let allowed = hooks.clipboard.as_ref().map_or(focused, |hook| {
                    let mut allowed = false;
                    guarded("clipboard", || allowed = hook(&write)) && allowed
                });
                if allowed {
                    requests.clipboard = Some(write.text);
                }
            }
            TerminalEventKind::Bell => {
                requests.attention = true;
                requests.bell |= settings.bell_sound;
            }
            TerminalEventKind::Notification { title, body } => {
                requests.attention = true;
                if let Some(hook) = hooks.notification.clone() {
                    let notification = Notification {
                        session,
                        title,
                        body,
                        focused,
                    };
                    later(move || hook(notification));
                } else if settings.programs && !focused {
                    notice = Some(match title.filter(|title| !title.trim().is_empty()) {
                        Some(title) => Notice { title, body },
                        None => Notice {
                            title: body,
                            body: String::new(),
                        },
                    });
                }
            }
            TerminalEventKind::ProgramStatus { programs } => {
                if let Some(hook) = hooks.status.clone() {
                    let programs = programs.into_iter().map(program).collect();
                    later(move || hook(ProgramStatus { session, programs }));
                }
            }
            TerminalEventKind::CommandFinished {
                exit_code,
                command,
                cwd,
                duration_ms,
                ..
            } => {
                let duration = duration_ms.map(Duration::from_millis);
                if settings.long_commands
                    && !focused
                    && let Some(duration) = duration.filter(|took| *took >= LONG_COMMAND)
                {
                    notice = Some(ended(command.as_deref(), exit_code, duration));
                }
                if let Some(hook) = hooks.command.clone() {
                    let done = CommandFinished {
                        session,
                        command,
                        cwd,
                        exit_code,
                        duration,
                    };
                    later(move || hook(done));
                }
            }
            _ => {}
        }
    }
    (requests, notice)
}

/// A system notification about a session. A later one takes its place.
#[cfg(feature = "terminal-runtime")]
#[derive(Debug, PartialEq, Eq)]
struct Notice {
    title: String,
    body: String,
}

/// Shorter than this the user has hardly turned away.
#[cfg(feature = "terminal-runtime")]
const LONG_COMMAND: Duration = Duration::from_secs(10);

#[cfg(feature = "terminal-runtime")]
fn ended(command: Option<&str>, exit_code: Option<i32>, took: Duration) -> Notice {
    use lingxia_platform::i18n::text;

    let seconds = took.as_secs();
    let took = match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, seconds) => format!("{seconds}s"),
        (0, minutes, seconds) => format!("{minutes}m {seconds}s"),
        (hours, minutes, _) => format!("{hours}h {minutes}m"),
    };
    let body = match exit_code {
        Some(code) if code != 0 => text(
            "terminal.command_failed",
            "Failed with code {code} after {time}.",
        )
        .replace("{code}", &code.to_string()),
        _ => text("terminal.command_finished", "Finished after {time}."),
    }
    .replace("{time}", &took);
    let command = command.map(str::trim).filter(|command| !command.is_empty());
    Notice {
        title: command.map_or_else(|| text("terminal.title", "Terminal"), str::to_string),
        body,
    }
}

/// Shows a notice if this host has notifications.
#[cfg(feature = "terminal-runtime")]
fn show(id: u64, notice: Notice) {
    /// The text is a program's, and may be of any length.
    fn short(text: &str) -> String {
        const MOST: usize = 256;
        let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        line.chars()
            .filter(|ch| !ch.is_control())
            .take(MOST)
            .collect()
    }

    if !lingxia_host_config::capability::notifications() {
        return;
    }
    let title = short(&notice.title);
    if title.is_empty() {
        return;
    }
    let notification =
        crate::app::notification::Notification::new(format!("lingxia.terminal.{id}"), title)
            .body(short(&notice.body));
    std::mem::drop(crate::task::spawn(async move {
        if let Err(error) = crate::app::notification::show(notification).await {
            log::warn!("a terminal's notification was not shown: {error}");
        }
    }));
}

#[cfg(feature = "terminal-runtime")]
fn program(status: lingxia_terminal::ProgramStatus) -> Program {
    use lingxia_terminal::{BlockedKind, ProgramState as Engine};

    Program {
        id: status.id,
        state: match status.state {
            Engine::Idle => ProgramState::Idle,
            Engine::Working => ProgramState::Working,
            Engine::Done => ProgramState::Done,
            Engine::Blocked => ProgramState::Blocked,
            Engine::Error => ProgramState::Error,
        },
        blocked_on: status.blocked_on.map(|kind| {
            match kind {
                BlockedKind::Permission => "permission",
                BlockedKind::Question => "question",
                BlockedKind::Auth => "auth",
            }
            .to_string()
        }),
        progress: status.progress,
        app: status.app,
        title: status.title,
        message: status.message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hook_is_set_once() {
        let mut hooks = Hooks::default();
        hooks.on_notification(|_| {}).unwrap();
        assert!(hooks.on_notification(|_| {}).is_err());
        hooks.launch(|_| {}).unwrap();
        assert!(hooks.launch(|_| {}).is_err());
    }

    #[cfg(feature = "terminal-runtime")]
    #[test]
    fn a_program_out_of_sight_copies_only_if_the_host_allows_it() {
        use lingxia_terminal::TerminalEventKind;

        let copy = || {
            std::iter::once(TerminalEventKind::ClipboardStore {
                clipboard: "clipboard".to_string(),
                text: "x".to_string(),
            })
        };
        let copied = |hooks: &Hooks, focused| {
            dispatch(
                hooks,
                &Default::default(),
                Session::default(),
                focused,
                copy(),
            )
            .0
            .clipboard
            .is_some()
        };
        let none = Hooks::default();
        assert!(copied(&none, true) && !copied(&none, false));
        let mut hooks = Hooks::default();
        hooks
            .allow_clipboard_write(|write| !write.focused && write.text == "x")
            .unwrap();
        assert!(!copied(&hooks, true) && copied(&hooks, false));
    }

    #[cfg(feature = "terminal-runtime")]
    #[test]
    fn a_user_who_is_elsewhere_is_told_what_the_settings_say() {
        use lingxia_terminal::TerminalEventKind;

        let mut settings = lingxia_terminal_config::NotificationsConfig::default();
        let notice = |hooks: &Hooks, settings: &_, focused, event| {
            let events = std::iter::once(event);
            dispatch(hooks, settings, Session::default(), focused, events).1
        };
        let sent = || TerminalEventKind::Notification {
            title: None,
            body: "Built".to_string(),
        };
        let done = |code, seconds: u64| TerminalEventKind::CommandFinished {
            line: 0,
            exit_code: Some(code),
            command: Some("make".to_string()),
            cwd: None,
            duration_ms: Some(seconds * 1000),
        };
        let none = Hooks::default();
        let shown = notice(&none, &settings, false, sent()).unwrap();
        assert_eq!((shown.title.as_str(), shown.body.as_str()), ("Built", ""));
        assert_eq!(notice(&none, &settings, true, sent()), None);
        assert_eq!(notice(&none, &settings, false, done(0, 60)), None);

        settings.long_commands = true;
        let shown = notice(&none, &settings, false, done(2, 75)).unwrap();
        assert_eq!(shown.title, "make");
        assert!(shown.body.contains("1m 15s") && shown.body.contains('2'));
        assert_eq!(notice(&none, &settings, false, done(0, 3)), None);

        let mut hooks = Hooks::default();
        hooks.on_notification(|_| {}).unwrap();
        assert_eq!(notice(&hooks, &settings, false, sent()), None);
    }

    #[cfg(feature = "terminal-runtime")]
    #[test]
    fn events_reach_the_host_in_order() {
        use lingxia_terminal::TerminalEventKind;

        let (sent, received) = mpsc::channel();
        let sent = Mutex::new(sent);
        let mut hooks = Hooks::default();
        hooks
            .on_command_finished(move |done| sent.lock().unwrap().send(done.exit_code).unwrap())
            .unwrap();
        let events = (0..3).map(|code| TerminalEventKind::CommandFinished {
            line: 0,
            exit_code: Some(code),
            command: None,
            cwd: None,
            duration_ms: Some(5),
        });
        let requests = dispatch(
            &hooks,
            &Default::default(),
            Session::default(),
            true,
            events,
        );
        assert_eq!(requests, (Requests::default(), None));
        let codes: Vec<_> = received.iter().take(3).collect();
        assert_eq!(codes, [Some(0), Some(1), Some(2)]);
    }
}
