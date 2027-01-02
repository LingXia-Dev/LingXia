//! Terminal runtime integration for LingXia hosts.
//!
//! Product terminal mode is intentionally single-path:
//! portable-pty owns process I/O, alacritty_terminal owns terminal
//! emulation.

mod alacritty_vt;
mod contrast;
mod copy_mode;
pub mod gpu;
mod inline_file;
mod keyboard;
mod kitty;
mod links;
mod osc;
mod paste;
mod places;
#[cfg(windows)]
mod process_windows;
mod queries;
mod restore;
mod search;
mod shell_integration;
mod shells;
mod sixel;
mod status;
#[cfg(test)]
mod stress;
mod theme;

use alacritty_vt::{CursorVisualStyle, PtyWriteCallback, ThemeColors, VtScreen};
use places::Foreground;
// A renderer reads `FrameCell::attrs`, so the bits are part of the contract.
pub use alacritty_vt::{
    ATTR_BOLD, ATTR_DIM, ATTR_HIDDEN, ATTR_INVERSE, ATTR_ITALIC, ATTR_STRIKE, ATTR_UNDERLINE,
};
pub use alacritty_vt::{
    CommandBlock, CommandMark, FrameCell, FrameUpdate as TerminalFrameUpdate,
    LogicalLine as TerminalLogicalLine, RowDamage, ScreenRow, ScreenText, TerminalActivity,
    TerminalCursorStyle, TerminalEvent, TerminalEventBatch, TerminalEventKind, TerminalFrame,
    TerminalProgress, TerminalProgressState, TerminalSelectionUnit, TextView as TerminalTextView,
    UnderlineStyle as TerminalUnderlineStyle, cursor_blink,
};
pub use copy_mode::{Leave as CopyModeLeave, Selected as CopyModeSelected};
pub use kitty::{
    TerminalImage, TerminalImagePlacement, TerminalImageSnapshot, UnicodePlaceholder,
    decode_unicode_placeholder, placeholder_diacritic_index,
};
pub use links::{TerminalLink, TerminalLinkSpan, TerminalLinkTarget};
pub use paste::{
    PasteRisk as TerminalPasteRisk, classify_paste, classify_paste_json, paste_payload,
    quoted_paths,
};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
pub use restore::{
    DEFAULT_RESTORE_SCROLLBACK_LIMIT, TERMINAL_RESTORE_VERSION, TerminalRestoreError,
    TerminalRestoreState,
};
pub use search::{
    SearchMatch as TerminalSearchMatch, SearchMode as TerminalSearchMode,
    SearchOptions as TerminalSearchOptions, SearchResults as TerminalSearchResults,
};
use serde::Serialize;
pub use shells::{Shell, shells};
pub use status::{BlockedKind, ProgramState, ProgramStatus};
use std::collections::{HashMap, VecDeque};
#[cfg(any(target_os = "macos", target_os = "ios"))]
use std::ffi::CStr;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Condvar, LazyLock, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
pub use theme::{TerminalTheme, TerminalThemeError, parse_hex_rgb};

#[cfg(windows)]
use process_windows::{process_cwd, process_name};

/// And whether it blinks.
static DEFAULT_CURSOR: Mutex<(TerminalCursorStyle, bool)> =
    Mutex::new((TerminalCursorStyle::Block, false));
static NEXT_SESSION_ID: AtomicU64 = AtomicU64::new(1);
static SESSIONS: LazyLock<Mutex<HashMap<u64, Arc<Mutex<TerminalSession>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Clone the session handle out of the registry so per-session I/O
/// never holds the global map lock — a blocked write on one session
/// must not freeze the others.
fn session(id: u64) -> Option<Arc<Mutex<TerminalSession>>> {
    SESSIONS.lock().ok()?.get(&id).cloned()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalBackend {
    Alacritty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackendStatus {
    pub backend: TerminalBackend,
    pub available: bool,
    pub status: &'static str,
}

pub fn backend_status() -> BackendStatus {
    BackendStatus {
        backend: TerminalBackend::Alacritty,
        available: true,
        status: "alacritty terminal emulation ready",
    }
}

pub fn backend_available() -> bool {
    backend_status().available
}

#[cfg(target_os = "windows")]
pub fn terminal_set_conpty_path(path: PathBuf) -> Result<(), String> {
    /// `PSEUDOCONSOLE_GLYPH_WIDTH_WCSWIDTH`: a character is as wide as the emulator has it.
    const GLYPH_WIDTH_WCSWIDTH: u32 = 0x10;
    portable_pty::win::set_conpty_path(&path, GLYPH_WIDTH_WCSWIDTH)
        .map_err(|error| format!("{error:?}"))?;
    CONPTY_SELECTED.store(true, Ordering::Relaxed);
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn terminal_clear_conpty_path() {
    portable_pty::win::clear_conpty_path();
    CONPTY_SELECTED.store(false, Ordering::Relaxed);
}

#[cfg(target_os = "windows")]
static CONPTY_SELECTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether pictures get through to a terminal opened now. The ConPTY in Windows drops most, and
/// draws over the others with text it takes to be there.
fn passes_pictures() -> bool {
    #[cfg(target_os = "windows")]
    return CONPTY_SELECTED.load(Ordering::Relaxed);
    #[cfg(not(target_os = "windows"))]
    true
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BackendStatusJson {
    backend: &'static str,
    available: bool,
    status: &'static str,
}

pub fn backend_status_json() -> String {
    let status = backend_status();
    let json = BackendStatusJson {
        backend: "alacritty",
        available: status.available,
        status: status.status,
    };
    serde_json::to_string(&json)
        .unwrap_or_else(|_| r#"{"backend":"alacritty","available":true}"#.to_string())
}

/// Options describing how a terminal session should be created.
///
/// Hosts resolve their own profiles into this spec; the crate never
/// reads user configuration files. `None`/empty fields fall back to the
/// engine defaults: the user's shell in the host process directory with
/// the default scrollback limit.
#[derive(Debug, Clone, Default)]
pub struct TerminalSessionSpec {
    /// Working directory for the spawned program. `None` inherits the
    /// host process directory.
    pub cwd: Option<PathBuf>,
    /// Program to run. `None` resolves the user's shell.
    pub program: Option<String>,
    /// Arguments for `program`. `None` uses the engine defaults for the
    /// resolved program (e.g. `-i` for POSIX shells); `Some(vec![])`
    /// runs the program with no arguments.
    pub args: Option<Vec<String>>,
    /// Environment overlay applied on top of the engine defaults.
    pub env: Vec<(String, String)>,
    /// Scrollback line cap. `None` uses the engine default.
    pub scrollback_limit: Option<usize>,
    /// Enable shell integration: known interactive shells are spawned
    /// so they emit OSC 133 command marks and OSC 7 cwd reports. Only
    /// applies to the engine-default invocation (no explicit `args`);
    /// user rc files are never modified.
    pub shell_integration: bool,
    /// Color scheme for this session. `None` uses the theme set by
    /// [`terminal_set_default_theme`]. Themes are live-swappable
    /// afterwards via [`terminal_set_theme`].
    pub theme: Option<TerminalTheme>,
    /// Printed before anything the program says.
    pub notice: Option<String>,
}

/// Create a cross-platform terminal engine session.
///
/// The engine owns PTY/conpty transport plus alacritty terminal
/// semantics. Platform SDKs should treat the returned JSON snapshots as
/// the stable display contract and keep native code focused on
/// view/input/UX.
pub fn terminal_create(cols: u16, rows: u16) -> u64 {
    terminal_create_at(cols, rows, None)
}

/// Create a terminal session whose shell starts in `cwd`.
///
/// `None` inherits the host process directory. Returns `0` if the PTY, shell,
/// or session registry cannot be initialized, matching [`terminal_create`].
pub fn terminal_create_at(cols: u16, rows: u16, cwd: Option<&Path>) -> u64 {
    terminal_create_with_spec(
        cols,
        rows,
        TerminalSessionSpec {
            cwd: cwd.map(Path::to_path_buf),
            ..TerminalSessionSpec::default()
        },
    )
}

/// Create a terminal session from a full [`TerminalSessionSpec`].
///
/// Returns `0` on failure, matching [`terminal_create`].
pub fn terminal_create_with_spec(cols: u16, rows: u16, spec: TerminalSessionSpec) -> u64 {
    let cols = cols.max(alacritty_vt::MIN_COLUMNS);
    let rows = rows.max(1);
    let result = TerminalSession::spawn(cols, rows, &spec).and_then(|session| {
        let mut sessions = SESSIONS
            .lock()
            .map_err(|_| "session registry lock poisoned".to_string())?;
        let id = NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed);
        sessions.insert(id, Arc::new(Mutex::new(session)));
        Ok(id)
    });
    match result {
        Ok(id) => id,
        // Single reporting point; 0 is the public error sentinel.
        Err(err) => {
            eprintln!("lingxia terminal create failed: {err}");
            0
        }
    }
}

/// Best-effort current directory: the foreground process's, else the one the
/// shell last reported (OSC 7), else the shell process's. Returns `None` for a closed session or when the platform
/// cannot resolve a process directory.
pub fn terminal_current_directory(id: u64) -> Option<std::path::PathBuf> {
    let session = session(id)?;
    let session = session.lock().ok()?;
    session
        .foreground_process_pid()
        .and_then(process_cwd)
        // A shell on another machine reports a directory that is not here.
        .or_else(|| session.vt.cwd().filter(|cwd| cwd.is_dir()))
        .or_else(|| session.title_state.shell_pid.and_then(process_cwd))
}

pub fn terminal_write(id: u64, input: &str) -> bool {
    let Some(session) = session(id) else {
        return false;
    };
    let writer = {
        let Ok(session) = session.lock() else {
            return false;
        };
        if session.focused == Some(true) {
            session.vt.acknowledge_statuses();
        }
        // Typing shows where the text goes. Not for a program that hears of releases, as those of
        // a shortcut that scrolled would undo it.
        if session.vt.keyboard_flags() & keyboard::EVENT_TYPES == 0 {
            session.vt.scroll_viewport_to_line(i64::MAX);
        }
        Arc::clone(&session.writer)
    };
    writer.enqueue(input.as_bytes())
}

pub fn terminal_read(id: u64) -> String {
    let Some(session) = session(id) else {
        return String::new();
    };
    let Ok(mut session) = session.lock() else {
        return String::new();
    };
    session.drain_text()
}

pub fn terminal_snapshot(id: u64) -> String {
    terminal_snapshot_data(id)
        .map(|snapshot| snapshot.to_json())
        .unwrap_or_else(|| TerminalSnapshot::closed().to_json())
}

/// Structured variant of [`terminal_snapshot`]: returns the snapshot
/// data directly instead of its JSON encoding. `None` when the session
/// does not exist (or its lock is poisoned).
pub fn terminal_snapshot_data(session_id: u64) -> Option<TerminalSnapshot> {
    let session = session(session_id)?;
    let mut session = session.lock().ok()?;
    Some(session.drain_snapshot())
}

/// Drain pending semantic events (cwd, title, bell, progress,
/// notification, clipboard, command marks, exit) as JSON.
///
/// Events are monotonically sequenced per session; `dropped` reports
/// queue overflows so hosts know when they fell behind.
pub fn terminal_events_drain(id: u64) -> String {
    terminal_events_drain_data(id)
        .map(|batch| serde_json::to_string(&batch).unwrap_or_else(|_| "{}".to_string()))
        .unwrap_or_else(|| "{}".to_string())
}

/// Structured variant of [`terminal_events_drain`]. `None` when the
/// session does not exist.
pub fn terminal_events_drain_data(id: u64) -> Option<TerminalEventBatch> {
    let session = session(id)?;
    let mut session = session.lock().ok()?;
    Some(session.drain_events())
}

/// Recent command blocks (OSC 133 prompt/input/output extents with
/// exit codes) as a JSON array, oldest first.
pub fn terminal_command_blocks(id: u64) -> String {
    terminal_command_blocks_data(id)
        .map(|blocks| serde_json::to_string(&blocks).unwrap_or_else(|_| "[]".to_string()))
        .unwrap_or_else(|| "[]".to_string())
}

/// Structured variant of [`terminal_command_blocks`].
pub fn terminal_command_blocks_data(id: u64) -> Option<Vec<CommandBlock>> {
    let session = session(id)?;
    let mut session = session.lock().ok()?;
    // Marks arrive with PTY output; flush pending bytes first.
    let bytes = session.drain_bytes();
    if !bytes.is_empty() {
        session.vt.feed(&bytes);
    }
    Some(session.vt.command_blocks())
}

/// Scrolls to the prompt of the previous or next command. Needs shell integration.
pub fn terminal_scroll_to_command(id: u64, forward: bool) -> bool {
    session(id).is_some_and(|session| {
        session
            .lock()
            .is_ok_and(|session| session.vt.scroll_to_command(forward))
    })
}

/// What a command printed: the one around `line`, counted from the oldest scrollback line, or the
/// last one to finish. `None` without shell integration, or if it printed nothing.
pub fn terminal_command_output(id: u64, line: Option<i64>) -> Option<String> {
    let session = session(id)?;
    let session = session.lock().ok()?;
    session.vt.command_output(line)
}

/// The marks of the frame [`terminal_frame_view`] gave last.
pub fn terminal_frame_marks(id: u64) -> Vec<CommandMark> {
    let Some(session) = session(id) else {
        return Vec::new();
    };
    session
        .lock()
        .ok()
        .and_then(|session| Some(session.last_frame.as_ref()?.marks.clone()))
        .unwrap_or_default()
}

/// The rows on screen and the cursor, for a screen reader.
pub fn terminal_screen_text(id: u64) -> Option<ScreenText> {
    let session = session(id)?;
    let session = session.lock().ok()?;
    Some(session.vt.screen_text())
}

/// What a pane shows, for automation.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalText {
    pub text: String,
    pub cwd: Option<PathBuf>,
    /// The program in front, unless it is the shell.
    pub running: Option<String>,
    pub programs: Vec<ProgramStatus>,
}

/// The text on screen, or all of it with the scrollback.
pub fn terminal_read_text(id: u64, scrollback: bool) -> Option<TerminalText> {
    let mut state = {
        let session = session(id)?;
        let mut session = session.lock().ok()?;
        let bytes = session.drain_bytes();
        if !bytes.is_empty() {
            session.vt.feed(&bytes);
        }
        let first = match session.vt.scrollbar() {
            Some(bar) if !scrollback => (bar.offset as i64, bar.len as i64),
            _ => (0, i64::MAX),
        };
        let end = first.0.saturating_add(first.1).saturating_sub(1);
        let text = session.vt.text_in_range((first.0, 0), (end, u16::MAX));
        TerminalText {
            text: text.replace("\r\n", "\n").trim_end().to_string(),
            cwd: None,
            running: None,
            programs: session.vt.program_statuses(),
        }
    };
    state.cwd = terminal_current_directory(id);
    state.running = terminal_running_program(id);
    Some(state)
}

/// What the programs in a session say they are doing (OSC 7501).
pub fn terminal_program_statuses(id: u64) -> Vec<ProgramStatus> {
    session(id)
        .and_then(|session| Some(session.lock().ok()?.vt.program_statuses()))
        .unwrap_or_default()
}

/// The status to show for a session without looking at its processes, and whether it wanted
/// attention while the user was elsewhere.
pub fn terminal_program_status(id: u64) -> Option<(Option<ProgramStatus>, bool)> {
    let session = session(id)?;
    let mut session = session.lock().ok()?;
    let attention = session.vt.attention();
    if session.focused == Some(true) {
        session.seen_attention = attention;
    }
    Some((
        session.vt.program_status().0,
        attention != session.seen_attention,
    ))
}

/// Whether the user is in this terminal, as the host last said.
pub fn terminal_is_focused(id: u64) -> bool {
    session(id).is_some_and(|session| {
        session
            .lock()
            .is_ok_and(|session| session.focused == Some(true))
    })
}

/// The renderer's frame for a session, diffed against the frame the
/// caller last drew.
///
/// This is the path a GPU renderer should take instead of
/// [`terminal_snapshot`]: cells are fixed-size records over one text
/// blob (no per-cell allocation, no JSON), and `damage` names the rows
/// that actually changed, so a quiet poll costs nothing and a busy one
/// uploads only what moved. Pass `0` for the first frame; afterwards
/// pass the `generation` of the frame you last drew.
pub fn terminal_frame_data(id: u64, since_generation: u64) -> Option<TerminalFrameUpdate> {
    let session = session(id)?;
    let mut session = session.lock().ok()?;
    let bytes = session.drain_bytes();
    if !bytes.is_empty() {
        session.vt.feed(&bytes);
    }
    Some(session.vt.frame(since_generation))
}

/// Sample a renderer frame and its Kitty image state under one session lock.
///
/// In-process hosts should prefer this over separate frame/image calls: a PTY
/// writer may enqueue output between two calls, while this pair always
/// describes one published synchronized-update boundary.
pub fn terminal_render_data(
    id: u64,
    since_frame_generation: u64,
    since_image_generation: u64,
) -> Option<(TerminalFrameUpdate, TerminalImageSnapshot)> {
    let session = session(id)?;
    let mut session = session.lock().ok()?;
    let bytes = session.drain_bytes();
    if !bytes.is_empty() {
        session.vt.feed(&bytes);
    }
    Some((
        session.vt.frame(since_frame_generation),
        session.vt.image_snapshot(since_image_generation),
    ))
}

/// A session's retained frame, described by raw pointers for hosts that
/// read it across an FFI boundary.
///
/// The buffers belong to the session and stay valid until the next
/// [`terminal_frame_view`] call for the same session or until it closes,
/// whichever comes first — copy what you keep before either happens.
/// Titles are deliberately absent: computing them costs process lookups,
/// which have no place on a render-rate poll (see
/// [`terminal_title_state_json`]).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct TerminalFrameView {
    /// False when nothing changed since `since_generation`; every other
    /// field is then stale and the renderer should keep its last frame.
    pub changed: bool,
    pub full_damage: bool,
    pub generation: u64,
    pub image_generation: u64,
    pub cols: u16,
    pub rows: u16,
    pub cells: *const FrameCell,
    pub cells_len: usize,
    /// UTF-8 cluster blob addressed by `FrameCell::text_offset/len`.
    pub text: *const u8,
    pub text_len: usize,
    pub damage: *const RowDamage,
    pub damage_len: usize,
    pub default_fg: u32,
    pub default_bg: u32,
    pub cursor_col: u16,
    pub cursor_row: u16,
    pub cursor_visible: bool,
    /// 0 block, 1 bar, 2 underline, 3 hollow block.
    pub cursor_style: u8,
    pub cursor_blinking: bool,
    /// RGBA, 0 for the theme's.
    pub cursor_color: u32,
    pub application_cursor: bool,
    pub bracketed_paste: bool,
    pub alternate_screen: bool,
    pub scrollbar_total: u64,
    pub scrollbar_offset: u64,
    pub scrollbar_len: u64,
    /// See [`TerminalFrame::first_line`].
    pub first_line: i64,
    pub exited: bool,
}

impl TerminalFrameView {
    fn unchanged(generation: u64, image_generation: u64, exited: bool) -> Self {
        Self {
            changed: false,
            full_damage: false,
            generation,
            image_generation,
            cols: 0,
            rows: 0,
            cells: std::ptr::null(),
            cells_len: 0,
            text: std::ptr::null(),
            text_len: 0,
            damage: std::ptr::null(),
            damage_len: 0,
            default_fg: 0,
            default_bg: 0,
            cursor_col: 0,
            cursor_row: 0,
            cursor_visible: false,
            cursor_style: 0,
            cursor_blinking: false,
            cursor_color: 0,
            application_cursor: false,
            bracketed_paste: false,
            alternate_screen: false,
            scrollbar_total: 0,
            scrollbar_offset: 0,
            scrollbar_len: 0,
            first_line: 0,
            // A shell that exits without writing leaves the grid
            // untouched, so this has to be answered even when there is
            // no new frame — otherwise the pane never tears down.
            exited,
        }
    }
}

/// Produce the next frame and retain it, returning pointers into its
/// buffers. This is [`terminal_frame_data`] for FFI hosts: nothing is
/// copied, serialized, or allocated per cell.
/// Scroll position and the child's exit state — the two things a renderer
/// needs that a frame deliberately leaves out.
///
/// A frame describes the grid; neither of these is part of it, and both change
/// on their own schedule. Kept out of [`terminal_frame_data`] so asking for a
/// frame stays "what changed on screen".
pub fn terminal_view_state(id: u64) -> Option<(Option<TerminalScrollbar>, bool)> {
    let session = session(id)?;
    let mut session = session.lock().ok()?;
    let exited = session.poll_child().is_some();
    let scrollbar = session.vt.scrollbar().map(|bar| TerminalScrollbar {
        total: bar.total,
        offset: bar.offset,
        len: bar.len,
    });
    Some((scrollbar, exited))
}

pub fn terminal_frame_view(id: u64, since_generation: u64) -> Option<TerminalFrameView> {
    let session = session(id)?;
    let mut session = session.lock().ok()?;
    let bytes = session.drain_bytes();
    if !bytes.is_empty() {
        session.vt.feed(&bytes);
    }
    match session.vt.frame(since_generation) {
        TerminalFrameUpdate::Unchanged { generation } => Some(TerminalFrameView::unchanged(
            generation,
            session.vt.image_generation(),
            session.poll_child().is_some(),
        )),
        TerminalFrameUpdate::Changed(frame) => {
            let scrollbar = session.vt.scrollbar().unwrap_or_default();
            let view = TerminalFrameView {
                changed: true,
                full_damage: frame.full_damage,
                generation: frame.generation,
                image_generation: session.vt.image_generation(),
                cols: frame.cols,
                rows: frame.rows,
                cells: frame.cells.as_ptr(),
                cells_len: frame.cells.len(),
                text: frame.text.as_ptr(),
                text_len: frame.text.len(),
                damage: frame.damage.as_ptr(),
                damage_len: frame.damage.len(),
                default_fg: frame.default_fg,
                default_bg: frame.default_bg,
                cursor_col: frame.cursor.col,
                cursor_row: frame.cursor.row,
                cursor_visible: frame.cursor.visible,
                cursor_blinking: frame.cursor.blinking,
                cursor_color: frame.cursor.color,
                cursor_style: match frame.cursor.style {
                    CursorVisualStyle::Block => 0,
                    CursorVisualStyle::Bar => 1,
                    CursorVisualStyle::Underline => 2,
                    CursorVisualStyle::BlockHollow => 3,
                },
                application_cursor: session.vt.is_decckm(),
                bracketed_paste: session.vt.is_bracketed_paste(),
                alternate_screen: session.vt.is_alternate_screen(),
                scrollbar_total: scrollbar.total,
                scrollbar_offset: scrollbar.offset,
                scrollbar_len: scrollbar.len,
                first_line: frame.first_line,
                exited: session.poll_child().is_some(),
            };
            // Retain the buffers the pointers address; the previous
            // frame is dropped here, which is what bounds their life.
            session.last_frame = Some(frame);
            Some(view)
        }
    }
}

/// Process/window title state, for hosts polling it at a lower rate than
/// frames: resolving it walks the foreground process, so it must not sit on
/// the render path.
pub fn terminal_title_state_data(id: u64) -> Option<TerminalTitleView> {
    let session = session(id)?;
    let mut session = session.lock().ok()?;
    let foreground_pid = session.note_foreground();
    let alternate_screen = session.vt.is_alternate_screen();
    let (status, status_generation) = session.vt.program_status();
    let attention = session.vt.attention();
    if session.focused == Some(true) {
        session.seen_attention = attention;
    }
    Some(TerminalTitleView {
        process_title: session.title_state.title(foreground_pid, alternate_screen),
        title: session
            .vt
            .osc_title()
            .map(|title| title.trim().to_string())
            .filter(|title| !title.is_empty()),
        generation: session.title_state.generation() + status_generation + attention,
        attention: attention != session.seen_attention,
        status,
    })
}

/// What a tab shows for a session, and the generation that says whether it
/// moved since the caller last looked.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalTitleView {
    pub process_title: String,
    pub title: Option<String>,
    /// What the program that needs the user most is doing.
    pub status: Option<ProgramStatus>,
    /// It rang the bell or sent a notification while the user was elsewhere.
    pub attention: bool,
    #[serde(rename = "titleGeneration")]
    pub generation: u64,
}

/// [`terminal_title_state_data`] as JSON, for hosts reached over FFI.
pub fn terminal_title_state_json(id: u64) -> String {
    terminal_title_state_data(id)
        .and_then(|state| serde_json::to_string(&state).ok())
        .unwrap_or_else(|| "{}".to_string())
}

/// Set the theme new sessions inherit when their spec carries none.
///
/// Existing sessions keep their theme; use [`terminal_set_theme_all`]
/// to switch everything at once.
pub fn terminal_set_default_theme(theme: &TerminalTheme) -> Result<(), TerminalThemeError> {
    let colors = theme.to_colors()?;
    if let Ok(mut default) = DEFAULT_THEME.lock() {
        *default = colors;
    }
    Ok(())
}

/// The cursor of programs that do not choose one, in open and new sessions.
pub fn terminal_set_cursor_style_all(style: TerminalCursorStyle, blinking: bool) {
    if let Ok(mut default) = DEFAULT_CURSOR.lock() {
        if *default == (style, blinking) {
            return;
        }
        *default = (style, blinking);
    }
    let sessions: Vec<_> = SESSIONS
        .lock()
        .map(|sessions| sessions.values().cloned().collect())
        .unwrap_or_default();
    for session in sessions {
        if let Ok(session) = session.lock() {
            session.vt.set_default_cursor(style, blinking);
        }
    }
}

/// The contrast text has with its background at least, from 1, which changes nothing, to 21.
pub fn terminal_set_minimum_contrast_all(ratio: f32) {
    if !contrast::set_minimum(ratio) {
        return;
    }
    let sessions: Vec<_> = SESSIONS
        .lock()
        .map(|sessions| sessions.values().cloned().collect())
        .unwrap_or_default();
    for session in sessions {
        if let Ok(session) = session.lock() {
            session.vt.repaint();
        }
    }
}

/// Swap one session's theme in place.
///
/// Colors are resolved at snapshot time, so this is a repaint — the
/// grid, scrollback and running program are untouched, which is what
/// makes live theme preview free. The session's generation bumps so a
/// polling host picks the new colors up on its next frame.
pub fn terminal_set_theme(id: u64, theme: &TerminalTheme) -> Result<bool, TerminalThemeError> {
    let colors = theme.to_colors()?;
    let Some(session) = session(id) else {
        return Ok(false);
    };
    let Ok(session) = session.lock() else {
        return Ok(false);
    };
    session.vt.set_theme(colors);
    Ok(true)
}

/// Swap the theme of every live session and of sessions created later.
/// Returns how many live sessions were updated.
pub fn terminal_set_theme_all(theme: &TerminalTheme) -> Result<usize, TerminalThemeError> {
    let colors = theme.to_colors()?;
    if let Ok(mut default) = DEFAULT_THEME.lock() {
        *default = colors.clone();
    }
    // Copy the handles out before touching per-session locks; holding
    // the registry lock while each session repaints would serialize
    // them behind one another.
    let sessions: Vec<Arc<Mutex<TerminalSession>>> = SESSIONS
        .lock()
        .map(|sessions| sessions.values().cloned().collect())
        .unwrap_or_default();
    let mut updated = 0;
    for session in sessions {
        if let Ok(session) = session.lock() {
            session.vt.set_theme(colors.clone());
            updated += 1;
        }
    }
    Ok(updated)
}

/// [`terminal_set_theme`] from a scheme JSON document, for hosts that
/// cross an FFI boundary. Returns `false` for an unparsable scheme,
/// an invalid color, or an unknown session.
pub fn terminal_set_theme_json(id: u64, scheme_json: &str) -> bool {
    match TerminalTheme::from_json(scheme_json) {
        Ok(theme) => terminal_set_theme(id, &theme).unwrap_or_else(|err| {
            eprintln!("lingxia terminal theme rejected: {err}");
            false
        }),
        Err(err) => {
            eprintln!("lingxia terminal theme rejected: {err}");
            false
        }
    }
}

/// [`terminal_set_theme_all`] from a scheme JSON document. Returns
/// `false` for an unparsable scheme or an invalid color.
pub fn terminal_set_theme_all_json(scheme_json: &str) -> bool {
    let theme = match TerminalTheme::from_json(scheme_json) {
        Ok(theme) => theme,
        Err(err) => {
            eprintln!("lingxia terminal theme rejected: {err}");
            return false;
        }
    };
    match terminal_set_theme_all(&theme) {
        Ok(_) => true,
        Err(err) => {
            eprintln!("lingxia terminal theme rejected: {err}");
            false
        }
    }
}

/// Logical lines, cursor position and visible range as JSON, for
/// accessibility trees.
///
/// `start_line` is an absolute line (oldest scrollback line = 0);
/// negative means "from the first visible line". At most `max_lines`
/// logical lines are returned, so a screen reader never pulls the whole
/// scrollback. Selection stays with the host — it owns the gesture and
/// the mapping to screen geometry.
pub fn terminal_text_view(id: u64, start_line: i64, max_lines: usize) -> String {
    let start = (start_line >= 0).then_some(start_line);
    terminal_text_view_data(id, start, max_lines)
        .map(|view| serde_json::to_string(&view).unwrap_or_else(|_| "{}".to_string()))
        .unwrap_or_else(|| "{}".to_string())
}

/// Structured variant of [`terminal_text_view`]. `start_line` of `None`
/// starts at the first visible line.
pub fn terminal_text_view_data(
    id: u64,
    start_line: Option<i64>,
    max_lines: usize,
) -> Option<TerminalTextView> {
    let session = session(id)?;
    let mut session = session.lock().ok()?;
    let bytes = session.drain_bytes();
    if !bytes.is_empty() {
        session.vt.feed(&bytes);
    }
    Some(session.vt.text_view(start_line, max_lines.max(1)))
}

/// Progress, attention and lifecycle state of a session, in the form
/// hosts render as tab badges.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalStatus {
    #[serde(flatten)]
    pub activity: TerminalActivity,
    pub exited: bool,
    /// The child's exit code, once it has exited.
    pub exit_code: Option<i32>,
}

/// Session status (progress state, bell/notification counters, exit) as
/// JSON.
///
/// This is the resync path for badges: the event stream carries the
/// same information incrementally, but a host that missed events —
/// dropped queue, re-attach — reads current truth here instead of
/// guessing from output text.
pub fn terminal_status(id: u64) -> String {
    terminal_status_data(id)
        .map(|status| serde_json::to_string(&status).unwrap_or_else(|_| "{}".to_string()))
        .unwrap_or_else(|| "{}".to_string())
}

/// Structured variant of [`terminal_status`]. `None` when the session
/// does not exist.
pub fn terminal_status_data(id: u64) -> Option<TerminalStatus> {
    let session = session(id)?;
    let mut session = session.lock().ok()?;
    // Progress marks arrive with PTY output; flush pending bytes first.
    let bytes = session.drain_bytes();
    if !bytes.is_empty() {
        session.vt.feed(&bytes);
    }
    let activity = session.vt.activity();
    let status = session.poll_child();
    Some(TerminalStatus {
        activity,
        exited: status.is_some(),
        exit_code: status.flatten(),
    })
}

/// Search the complete logical scrollback as JSON.
///
/// `mode` is `"plain"` (case-insensitive), `"case"`, or `"regex"`.
/// Match ranges are (line, cell column) coordinates, with lines numbered from the start of the
/// session as in [`TerminalFrame::first_line`], which new output does not move. The grid
/// is copied under a short session lock and matching happens after it
/// is released, so search never stalls PTY processing or other
/// sessions.
pub fn terminal_search(id: u64, pattern: &str, mode: &str, max_matches: usize) -> String {
    let mode = match mode {
        "case" => TerminalSearchMode::CaseSensitive,
        "word" => TerminalSearchMode::WholeWord,
        "case-word" => TerminalSearchMode::CaseSensitiveWholeWord,
        "regex" => TerminalSearchMode::Regex,
        _ => TerminalSearchMode::Plain,
    };
    terminal_search_data(id, pattern, mode, max_matches)
        .map(|results| serde_json::to_string(&results).unwrap_or_else(|_| "{}".to_string()))
        .unwrap_or_else(|| "{}".to_string())
}

/// [`terminal_search_data`] by what a search bar offers.
pub fn terminal_search_with(
    id: u64,
    query: &str,
    options: TerminalSearchOptions,
    max_matches: usize,
) -> Option<TerminalSearchResults> {
    let (pattern, mode) = options.pattern(query);
    terminal_search_data(id, &pattern, mode, max_matches)
}

/// Structured variant of [`terminal_search`].
pub fn terminal_search_data(
    id: u64,
    pattern: &str,
    mode: TerminalSearchMode,
    max_matches: usize,
) -> Option<TerminalSearchResults> {
    let session = session(id)?;
    let (rows, first_line, cancel) = {
        let mut session = session.lock().ok()?;
        let bytes = session.drain_bytes();
        if !bytes.is_empty() {
            session.vt.feed(&bytes);
        }
        session.search_cancel.store(false, Ordering::Relaxed);
        (
            session.vt.grid_text(),
            session.vt.first_line(),
            Arc::clone(&session.search_cancel),
        )
    };
    let mut results = search::search_rows(&rows, pattern, mode, max_matches.max(1), &cancel);
    for found in &mut results.matches {
        found.start_line += first_line;
        found.end_line += first_line;
    }
    Some(results)
}

/// Cancel a running search on the session; the search returns promptly
/// with `cancelled: true` and the matches gathered so far.
pub fn terminal_search_cancel(id: u64) {
    if let Some(session) = session(id)
        && let Ok(session) = session.lock()
    {
        session.search_cancel.store(true, Ordering::Relaxed);
    }
}

/// What to show of the mode in which keys select text, and how the last one ended it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CopyModeView {
    pub selected: CopyModeSelected,
    pub leave: Option<CopyModeLeave>,
}

/// Starts the mode in which keys select text instead of being typed, or ends it.
pub fn terminal_toggle_copy_mode(id: u64) -> Option<CopyModeView> {
    let session = session(id)?;
    let mut session = session.lock().ok()?;
    let open = session.copy_mode.take();
    let leave = open.is_some().then_some(CopyModeLeave::Cancel);
    let mode = open.unwrap_or_else(|| session.vt.copy_mode());
    let selected = session.vt.selected_in_copy_mode(&mode);
    if leave.is_none() {
        session.copy_mode = Some(mode);
    }
    Some(CopyModeView { selected, leave })
}

/// Gives a pressed key to the copy mode: its Windows virtual-key code if it has a name, or else
/// what it types. `None` outside of that mode.
pub fn terminal_copy_mode_key(
    id: u64,
    vk: u32,
    typed: Option<char>,
    ctrl: bool,
) -> Option<CopyModeView> {
    let key = match (vk, typed) {
        (0x0D, _) => "enter".to_string(),
        (0x1B, _) | (_, Some('\x1b')) => "escape".to_string(),
        (0x20, _) => "space".to_string(),
        (0x21, _) => "pageup".to_string(),
        (0x22, _) => "pagedown".to_string(),
        (0x23, _) => "end".to_string(),
        (0x24, _) => "home".to_string(),
        (0x25, _) => "left".to_string(),
        (0x26, _) => "up".to_string(),
        (0x27, _) => "right".to_string(),
        (0x28, _) => "down".to_string(),
        (_, Some(typed)) if ctrl => format!("ctrl+{}", typed.to_ascii_lowercase()),
        (_, Some(typed)) => typed.to_string(),
        _ => String::new(),
    };
    let session = session(id)?;
    let mut session = session.lock().ok()?;
    let mut mode = session.copy_mode.take()?;
    let leave = session.vt.press_in_copy_mode(&mut mode, &key).break_value();
    let selected = session.vt.selected_in_copy_mode(&mode);
    if leave.is_none() {
        session.copy_mode = Some(mode);
    }
    Some(CopyModeView { selected, leave })
}

/// Ends the copy mode, as when the mouse selects something.
pub fn terminal_end_copy_mode(id: u64) {
    if let Some(session) = session(id)
        && let Ok(mut session) = session.lock()
    {
        session.copy_mode = None;
    }
}

/// Move the viewport so a line, numbered from the start of the session, is visible.
pub fn terminal_scroll_to_line(id: u64, line: i64) -> bool {
    let Some(session) = session(id) else {
        return false;
    };
    let Ok(mut session) = session.lock() else {
        return false;
    };
    let bytes = session.drain_bytes();
    if !bytes.is_empty() {
        session.vt.feed(&bytes);
    }
    let first_line = session.vt.first_line();
    session.vt.scroll_viewport_to_line(line - first_line)
}

/// Return image placements changed after the supplied generation as JSON.
pub fn terminal_image_snapshot(id: u64, since_generation: u64) -> String {
    let Some(session) = session(id) else {
        return "{}".to_string();
    };
    let Ok(mut session) = session.lock() else {
        return "{}".to_string();
    };
    let bytes = session.drain_bytes();
    if !bytes.is_empty() {
        session.vt.feed(&bytes);
    }
    let snapshot = session.vt.image_snapshot(since_generation);
    serde_json::to_string(&snapshot.without_pixels_since(since_generation))
        .unwrap_or_else(|_| "{}".to_string())
}

/// The link in a cell, if any. `line` is absolute (oldest scrollback line = 0).
///
/// Reads the filesystem, which can block for long: never call this from a UI thread, but
/// [`terminal_find_link`].
pub fn terminal_link_at(id: u64, line: i64, col: u16) -> Option<TerminalLink> {
    let probe = {
        let session = session(id)?;
        let mut session = session.lock().ok()?;
        session.note_foreground();
        session.vt.link_probe(line, col)?
    };
    probe.resolve()
}

/// Receives the answer of [`terminal_find_link`], on a thread of its own.
pub type TerminalLinkCallback = Box<dyn FnOnce(Option<TerminalLink>) + Send>;

struct LinkRequest {
    line: i64,
    col: u16,
    done: TerminalLinkCallback,
}

/// [`terminal_link_at`] without waiting, for a pointer that moves on.
///
/// A session looks for one link at a time. Asking again meanwhile replaces a request that has not
/// started, whose `done` is then dropped without being called.
pub fn terminal_find_link(id: u64, line: i64, col: u16, done: TerminalLinkCallback) {
    /// Sessions with a search running, and what to look for next.
    static SEARCHES: LazyLock<Mutex<HashMap<u64, Option<LinkRequest>>>> =
        LazyLock::new(Mutex::default);
    let searches = || {
        SEARCHES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };

    let request = LinkRequest { line, col, done };
    let replaced = match searches().entry(id) {
        std::collections::hash_map::Entry::Occupied(mut running) => {
            Some(running.get_mut().replace(request))
        }
        std::collections::hash_map::Entry::Vacant(idle) => {
            idle.insert(Some(request));
            None
        }
    };
    if replaced.is_some() {
        return;
    }
    let spawned = thread::Builder::new()
        .name("lingxia-terminal-link".to_string())
        .spawn(move || {
            loop {
                let next = {
                    let mut searches = searches();
                    let next = searches.get_mut(&id).and_then(Option::take);
                    if next.is_none() {
                        searches.remove(&id);
                    }
                    next
                };
                let Some(LinkRequest { line, col, done }) = next else {
                    break;
                };
                done(terminal_link_at(id, line, col));
            }
        });
    if let Err(error) = spawned {
        log::warn!("could not look for a link: {error}");
        let abandoned = searches().remove(&id);
        drop(abandoned);
    }
}

/// Export the session's restorable state: cwd, title, a host-supplied
/// profile reference, and plain-text scrollback clipped to
/// `max_scrollback_bytes` (`0` selects the default budget).
pub fn terminal_export_restore_state(
    id: u64,
    profile_id: Option<&str>,
    max_scrollback_bytes: usize,
) -> Option<TerminalRestoreState> {
    let session = session(id)?;
    let mut session = session.lock().ok()?;
    let bytes = session.drain_bytes();
    if !bytes.is_empty() {
        session.vt.feed(&bytes);
    }
    let budget = if max_scrollback_bytes == 0 {
        DEFAULT_RESTORE_SCROLLBACK_LIMIT
    } else {
        max_scrollback_bytes
    };
    let mut lines: Vec<String> = session
        .vt
        .main_screen_text()
        .into_iter()
        .map(|row| row.text)
        .collect();
    // The part of the screen that nothing was written to yet.
    while lines.last().is_some_and(|line| line.trim_end().is_empty()) {
        lines.pop();
    }
    let (scrollback, truncated) = restore::clip_scrollback(lines, budget);
    let cwd = session
        .vt
        .cwd()
        .or_else(|| session.foreground_process_pid().and_then(process_cwd))
        .or_else(|| session.title_state.shell_pid.and_then(process_cwd));
    let title = session.vt.snapshot().title;
    Some(TerminalRestoreState {
        version: TERMINAL_RESTORE_VERSION,
        cwd,
        title,
        profile_id: profile_id.map(str::to_string),
        scrollback,
        truncated,
    })
}

/// Create a session from a spec and replay a validated restore state
/// into it. The shell starts fresh from a clean emulator state; the
/// restored scrollback precedes its output, and a `Restored` event
/// marks the content boundary. Unknown schema versions fail with
/// [`TerminalRestoreError::UnknownVersion`] instead of being misread.
pub fn terminal_create_with_restore(
    cols: u16,
    rows: u16,
    spec: TerminalSessionSpec,
    restore: &TerminalRestoreState,
) -> Result<u64, TerminalRestoreError> {
    restore.validate()?;
    let id = terminal_create_with_spec(cols, rows, spec);
    if id == 0 {
        return Err(TerminalRestoreError::Invalid(
            "session spawn failed".to_string(),
        ));
    }
    if !restore.scrollback.is_empty()
        && let Some(session) = session(id)
        && let Ok(session) = session.lock()
    {
        let mut replay = restore.scrollback.join("\r\n");
        replay.push_str("\r\n");
        // ConPTY takes the screen for empty and draws from its top.
        if cfg!(windows) {
            replay.push_str(&"\r\n".repeat(usize::from(rows)));
            replay.push_str("\x1b[H");
        }
        session.vt.feed(replay.as_bytes());
        session.vt.push_event(TerminalEventKind::Restored {
            lines: restore.scrollback.len(),
        });
    }
    Ok(id)
}

pub fn terminal_exited(id: u64) -> bool {
    let Some(session) = session(id) else {
        return true;
    };
    let Ok(mut session) = session.lock() else {
        return true;
    };
    session.exited()
}

pub fn terminal_resize(id: u64, cols: u16, rows: u16) -> bool {
    terminal_resize_pixels(id, cols, rows, 1, 1)
}

pub fn terminal_resize_pixels(
    id: u64,
    cols: u16,
    rows: u16,
    cell_width: u16,
    cell_height: u16,
) -> bool {
    let Some(session) = session(id) else {
        return false;
    };
    let Ok(mut session) = session.lock() else {
        return false;
    };
    session
        .resize(
            cols.max(alacritty_vt::MIN_COLUMNS),
            rows.max(1),
            cell_width.max(1),
            cell_height.max(1),
        )
        .is_ok()
}

/// Handle vertical scroll input at a viewport cell.
///
/// Negative values move up and positive values move down. Applications that
/// requested mouse reporting receive wheel events at `(col, row)`; alternate
/// screens with mode 1007 receive cursor keys. Otherwise this moves the native
/// scrollback viewport. Read-only hosts set `allow_application_input` to false
/// so scrolling never writes to the PTY.
pub fn terminal_scroll(
    id: u64,
    delta_rows: i32,
    col: u16,
    row: u16,
    allow_application_input: bool,
) -> bool {
    terminal_wheel(
        id,
        TerminalWheel {
            rows: delta_rows,
            col,
            row,
            to_program: allow_application_input,
            ..Default::default()
        },
    )
}

/// Turns of the wheel over a viewport cell. Rows count down and columns to the right.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TerminalWheel {
    pub rows: i32,
    /// Only a program that tracks the mouse has a use for these.
    pub columns: i32,
    pub col: u16,
    pub row: u16,
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
    /// Whether the program may have it. If not, it always moves the view of the history.
    pub to_program: bool,
}

/// [`terminal_scroll`], also sideways and with modifiers.
pub fn terminal_wheel(id: u64, wheel: TerminalWheel) -> bool {
    if wheel.rows == 0 && wheel.columns == 0 {
        return false;
    }
    let Some(session) = session(id) else {
        return false;
    };
    let Ok(mut session) = session.lock() else {
        return false;
    };
    session.scroll(wheel)
}

/// Text between two cells, each an absolute line (oldest scrollback line = 0) and a column. The
/// end column is exclusive. Reaches into scrollback, whatever the viewport shows. Empty rows at the
/// end are left out.
pub fn terminal_text_in_range(id: u64, start: (i64, u16), end: (i64, u16)) -> Option<String> {
    let session = session(id)?;
    let session = session.lock().ok()?;
    let mut text = session.vt.text_in_range(start, end);
    text.truncate(text.trim_end_matches("\r\n").len());
    Some(text)
}

/// Text in the columns from `cols.0` up to `cols.1` of whole lines `lines.0` to `lines.1`, a line
/// each. Lines are numbered as for [`terminal_text_in_range`].
pub fn terminal_text_in_block(id: u64, lines: (i64, i64), cols: (u16, u16)) -> Option<String> {
    let session = session(id)?;
    let session = session.lock().ok()?;
    Some(session.vt.text_in_block(lines, cols))
}

/// Where the word or line at a cell starts and ends, for selecting it. Lines are numbered from the
/// start of the session; the end column is exclusive.
pub fn terminal_unit_at(
    id: u64,
    line: i64,
    col: u16,
    unit: TerminalSelectionUnit,
) -> Option<((i64, u16), (i64, u16))> {
    let session = session(id)?;
    let session = session.lock().ok()?;
    session.vt.unit_at(line, col, unit)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalMouseButton {
    Left,
    Middle,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalMouseAction {
    Press(TerminalMouseButton),
    Release(TerminalMouseButton),
    /// Movement to another cell, with the button held if any.
    Move(Option<TerminalMouseButton>),
}

/// A mouse event at a zero-based viewport cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalMouseEvent {
    pub action: TerminalMouseAction,
    pub col: u16,
    pub row: u16,
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

/// Report a mouse event to an application that tracks the mouse. Returns whether it does; when
/// not, the event is the host's to use. Movement the application did not ask for is dropped.
pub fn terminal_mouse_event(id: u64, event: TerminalMouseEvent) -> bool {
    let Some(session) = session(id) else {
        return false;
    };
    let Ok(session) = session.lock() else {
        return false;
    };
    if !session.vt.mouse_tracking_active() {
        return false;
    }
    if let TerminalMouseAction::Move(button) = event.action
        && !session.vt.reports_mouse_motion(button.is_some())
    {
        return true;
    }
    session
        .writer
        .enqueue(&encode_mouse_event(session.vt.is_sgr_mouse(), event));
    true
}

/// Says whether the user is in this terminal. A program that asked (1004) is told of each change,
/// so a host may call this as often as it likes.
pub fn terminal_set_focused(id: u64, focused: bool) {
    let Some(session) = session(id) else {
        return;
    };
    let Ok(mut session) = session.lock() else {
        return;
    };
    let before = session.focused.replace(focused);
    if before == Some(focused) {
        return;
    }
    if before == Some(true) {
        // Read before leaving.
        session.vt.acknowledge_statuses();
        session.seen_attention = session.vt.attention();
    }
    if !session.vt.is_focus_reporting() {
        return;
    }
    session
        .writer
        .enqueue(if focused { b"\x1b[I" } else { b"\x1b[O" });
}

pub fn terminal_close(id: u64) {
    let closed = SESSIONS
        .lock()
        .ok()
        .and_then(|mut sessions| sessions.remove(&id));
    if let Some(session) = closed {
        // Ending the shell may take seconds. Nothing waits for it: not the registry, not a host's UI.
        let _ = thread::Builder::new()
            .name("lingxia-terminal-close".to_string())
            .spawn(move || drop(session));
    }
}

/// A structured key event from a host window, to be encoded into the byte
/// sequence a PTY expects.
///
/// Either `character` is set (translated character input, e.g. `WM_CHAR` on
/// Windows) or `vk` carries a Windows virtual-key code for raw key-down
/// input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TerminalKeyEvent {
    /// Virtual-key code for key-down events; `0` for character events.
    pub vk: u32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// Translated character for character events.
    pub character: Option<char>,
    /// The character the key types without modifiers, if the host knows it. Programs that ask for
    /// exact keys are told this one.
    pub base: Option<char>,
    /// The character the key types without modifiers on a US keyboard, if the host knows it. By it
    /// a program knows its shortcuts on a keyboard with other letters.
    pub us: Option<char>,
    /// Command on a Mac, the Windows key elsewhere.
    pub super_key: bool,
    pub kind: TerminalKeyKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TerminalKeyKind {
    #[default]
    Press,
    Repeat,
    Release,
}

/// Called on the PTY reader thread, so it must only signal.
pub type TerminalOutputWaker = Arc<dyn Fn() + Send + Sync>;

/// Have `waker` called whenever the session has output to draw, and once when its output ends.
pub fn terminal_set_output_waker(id: u64, waker: TerminalOutputWaker) -> bool {
    let Some(session) = session(id) else {
        return false;
    };
    let Ok(session) = session.lock() else {
        return false;
    };
    let Ok(mut slot) = session.output_waker.lock() else {
        return false;
    };
    *slot = Some(waker);
    true
}

/// Whether the session's application asked for bracketed paste (mode 2004).
pub fn terminal_bracketed_paste(id: u64) -> bool {
    session(id).is_some_and(|session| {
        session
            .lock()
            .is_ok_and(|session| session.vt.is_bracketed_paste())
    })
}

/// Encode a host key event for a session, as its program asked for keys.
/// `None` when the session is gone or the event has no terminal encoding.
pub fn terminal_encode_key(id: u64, event: TerminalKeyEvent) -> Option<String> {
    let (application_cursor, flags) = {
        let session = session(id)?;
        let session = session.lock().ok()?;
        (session.vt.is_decckm(), session.vt.keyboard_flags())
    };
    if flags & (keyboard::MODIFIED_KEYS | keyboard::ALL_MODIFIED_KEYS) != 0 {
        let all = flags & keyboard::ALL_MODIFIED_KEYS != 0;
        return keyboard::encode_modified(event, all, application_cursor);
    }
    // Without either of these a key press keeps its old form.
    if flags & (keyboard::DISAMBIGUATE | keyboard::ALL_KEYS) != 0
        || (flags & keyboard::EVENT_TYPES != 0 && event.kind != TerminalKeyKind::Press)
    {
        return keyboard::encode(event, flags);
    }
    if event.kind == TerminalKeyKind::Release || event.super_key {
        return None;
    }
    encode_key_event(event, application_cursor)
}

/// The keyboard modes the program turned on, kitty's or xterm's, 0 for none. A host that gets keys and text as
/// separate messages needs to know which of them to send.
pub fn terminal_keyboard_flags(id: u64) -> u8 {
    session(id).map_or(0, |session| {
        session
            .lock()
            .map_or(0, |session| session.vt.keyboard_flags())
    })
}

/// Asks a shell to draw its prompt again at the top of the screen.
const REDRAW_PROMPT: &[u8] = b"\x0c";

/// Puts the terminal back as it started, whatever modes and colors a program left behind, and
/// forgets its history. The program goes on.
pub fn terminal_reset(id: u64) -> bool {
    with_current_screen(id, |session| {
        let at_prompt = session.vt.at_prompt();
        session.vt.feed(b"\x1b[?2026l\x1bc");
        !at_prompt || session.writer.enqueue(REDRAW_PROMPT)
    })
}

/// Forgets the history and what is above the prompt.
pub fn terminal_clear(id: u64) -> bool {
    with_current_screen(id, |session| {
        if session.vt.is_alternate_screen() {
            return false;
        }
        if session.vt.at_prompt() {
            session.vt.feed(b"\x1b[H\x1b[2J\x1b[3J");
            return session.writer.enqueue(REDRAW_PROMPT);
        }
        // ConPTY keeps a screen of its own, which cannot be told that the rows moved.
        let above = if cfg!(windows) {
            0
        } else {
            session.vt.cursor_row()
        };
        if above > 0 {
            session
                .vt
                .feed(format!("\x1b[{above}S\x1b[{above}A").as_bytes());
        }
        session.vt.feed(b"\x1b[3J");
        true
    })
}

/// Moves the view of the history by the height of the screen.
pub fn terminal_scroll_page(id: u64, up: bool) -> bool {
    with_current_screen(id, |session| {
        let page = session
            .vt
            .scrollbar()
            .map_or(1, |bar| bar.len.max(1) as isize);
        session
            .vt
            .scroll_viewport_delta(if up { -page } else { page })
    })
}

/// Moves the view to the start or the end of the history.
pub fn terminal_scroll_to_end(id: u64, top: bool) -> bool {
    with_current_screen(id, |session| {
        let line = if top { 0 } else { i64::MAX };
        session.vt.scroll_viewport_to_line(line)
    })
}

/// Runs `change` once the screen shows all that was read.
fn with_current_screen(id: u64, change: impl FnOnce(&mut TerminalSession) -> bool) -> bool {
    let Some(session) = session(id) else {
        return false;
    };
    let Ok(mut session) = session.lock() else {
        return false;
    };
    let bytes = session.drain_bytes();
    if !bytes.is_empty() {
        session.vt.feed(&bytes);
    }
    change(&mut session)
}

/// The program running in front of the shell, which closing the session would end.
pub fn terminal_running_program(id: u64) -> Option<String> {
    let session = session(id)?;
    let mut session = session.lock().ok()?;
    if session.poll_child().is_some() {
        return None;
    }
    let shell = session.title_state.shell_pid;
    // What was looked up before may have started a program since.
    #[cfg(windows)]
    session.foreground.set(None);
    session
        .foreground_process_pid()
        .filter(|pid| Some(*pid) != shell)
        .and_then(process_name)
}

/// Paths as the session's shell reads them, for files dropped on it. A space follows each.
pub fn terminal_quoted_paths(id: u64, paths: &[String]) -> String {
    let shell = session(id).and_then(|session| session.lock().ok()?.title_state.shell_pid);
    quoted_paths(paths, shell.and_then(process_name).as_deref())
}

/// Whether the program reads a line without showing what is typed, as for a password. A shell's own
/// prompt also turns echo off, but reads each key by itself.
#[cfg(unix)]
pub fn terminal_reads_password(id: u64) -> bool {
    let Some(session) = session(id) else {
        return false;
    };
    let Some(fd) = session
        .lock()
        .ok()
        .and_then(|session| session.master.as_ref()?.as_raw_fd())
    else {
        return false;
    };
    let mut modes = std::mem::MaybeUninit::<libc::termios>::uninit();
    // SAFETY: `modes` is read only once the call has filled it. A descriptor closed since the lock
    // was let go makes it fail.
    let modes = unsafe {
        if libc::tcgetattr(fd, modes.as_mut_ptr()) != 0 {
            return false;
        }
        modes.assume_init()
    };
    modes.c_lflag & libc::ECHO == 0 && modes.c_lflag & libc::ICANON != 0
}

/// Encodes a host key event into the string to write to a terminal PTY.
///
/// Character input maps backspace to DEL and passes printable characters
/// through; key-down input maps navigation, editing and function keys to
/// xterm sequences, modifiers included. `application_cursor` is DECCKM.
/// Returns `None` when the event has no terminal encoding (the caller
/// should leave the originating window message unhandled).
pub fn encode_key_event(event: TerminalKeyEvent, application_cursor: bool) -> Option<String> {
    if let Some(character) = event.character {
        let mut encoded = match character as u32 {
            0x08 => Some("\u{7f}".to_string()),
            0x09 if event.shift => Some("\u{1b}[Z".to_string()),
            0x09 => Some("\t".to_string()),
            // Windows translates Ctrl+Backspace to DEL and Ctrl+Space to a space.
            0x7f => Some("\u{8}".to_string()),
            0x20 if event.ctrl && !event.alt => Some("\0".to_string()),
            0x0d => Some("\r".to_string()),
            0x1b => Some("\u{1b}".to_string()),
            // Windows types a line feed for Ctrl+Enter as well as for Ctrl+J.
            0x01..=0x1f => Some(character.to_string()),
            _ if !character.is_control() => Some(character.to_string()),
            _ => None,
        }?;
        // AltGr reports Ctrl+Alt while producing a translated character;
        // only a standalone Alt modifier is terminal Meta/ESC.
        if event.alt && !event.ctrl {
            encoded.insert(0, '\u{1b}');
        }
        return Some(encoded);
    }

    let modifiers = 1 + u8::from(event.shift) + 2 * u8::from(event.alt) + 4 * u8::from(event.ctrl);
    // Cursor-style keys end in a letter, the rest in `~` after a number.
    let letter = |last: char, ss3: bool| match (modifiers, ss3) {
        (1, true) => format!("\u{1b}O{last}"),
        (1, false) => format!("\u{1b}[{last}"),
        _ => format!("\u{1b}[1;{modifiers}{last}"),
    };
    let number = |code: u8| match modifiers {
        1 => format!("\u{1b}[{code}~"),
        _ => format!("\u{1b}[{code};{modifiers}~"),
    };
    Some(match event.vk {
        0x21 => number(5),                       // VK_PRIOR
        0x22 => number(6),                       // VK_NEXT
        0x23 => letter('F', application_cursor), // VK_END
        0x24 => letter('H', application_cursor), // VK_HOME
        0x25 => letter('D', application_cursor), // VK_LEFT
        0x26 => letter('A', application_cursor), // VK_UP
        0x27 => letter('C', application_cursor), // VK_RIGHT
        0x28 => letter('B', application_cursor), // VK_DOWN
        0x2d => number(2),                       // VK_INSERT
        0x2e => number(3),                       // VK_DELETE
        0x70 => letter('P', true),               // VK_F1
        0x71 => letter('Q', true),
        0x72 => letter('R', true),
        0x73 => letter('S', true),
        0x74 => number(15), // VK_F5
        0x75 => number(17),
        0x76 => number(18),
        0x77 => number(19),
        0x78 => number(20),
        0x79 => number(21),
        0x7a => number(23),
        0x7b => number(24), // VK_F12
        0x7c => number(25),
        0x7d => number(26),
        0x7e => number(28),
        0x7f => number(29),
        0x80 => number(31),
        0x81 => number(32),
        0x82 => number(33),
        0x83 => number(34), // VK_F20
        _ => return None,
    })
}

struct TerminalSession {
    /// Taken only as the session ends.
    master: Option<Box<dyn MasterPty + Send>>,
    child: Box<dyn Child + Send + Sync>,
    writer: Arc<PtyWriterQueue>,
    output: Receiver<Vec<u8>>,
    vt: VtScreen,
    title_state: TerminalTitleState,
    /// The last foreground lookup and when it was made.
    #[cfg(windows)]
    foreground: std::cell::Cell<Option<(Instant, Option<u32>)>>,
    exit_event_sent: bool,
    /// Whether the user is in this terminal, once the host has said.
    focused: Option<bool>,
    /// Bells and notifications when the user was last here.
    seen_attention: u64,
    /// Cached child status: `try_wait` reaps the child, so the outcome
    /// is kept here for every later reader. `Some(None)` means exited
    /// with no readable code.
    child_status: Option<Option<i32>>,
    /// Frame retained so a host can read its buffers by pointer until
    /// its next frame call.
    last_frame: Option<Box<TerminalFrame>>,
    search_cancel: Arc<AtomicBool>,
    copy_mode: Option<copy_mode::CopyMode>,
    output_waker: Arc<Mutex<Option<TerminalOutputWaker>>>,
    _reader: thread::JoinHandle<()>,
    _writer: thread::JoinHandle<()>,
}

const PTY_WRITE_CHUNK_SIZE: usize = 4096;
const PTY_WRITE_QUEUE_CAPACITY: usize = 4 * 1024 * 1024;

#[derive(Default)]
struct PtyWriterQueueState {
    pending: VecDeque<Vec<u8>>,
    pending_bytes: usize,
    closed: bool,
}

#[derive(Default)]
struct PtyWriterQueue {
    state: Mutex<PtyWriterQueueState>,
    ready: Condvar,
}

impl PtyWriterQueue {
    fn enqueue(&self, bytes: &[u8]) -> bool {
        if bytes.is_empty() {
            return true;
        }
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // One paste may be larger than the queue; what follows it waits its turn.
        if state.closed
            || (state.pending_bytes > 0
                && state.pending_bytes.saturating_add(bytes.len()) > PTY_WRITE_QUEUE_CAPACITY)
        {
            return false;
        }
        state.pending_bytes += bytes.len();
        state.pending.push_back(bytes.to_vec());
        self.ready.notify_one();
        true
    }

    fn run(&self, mut writer: Box<dyn Write + Send>) {
        loop {
            let bytes = {
                let mut state = self
                    .state
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                while state.pending.is_empty() && !state.closed {
                    state = self
                        .ready
                        .wait(state)
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                }
                if state.closed {
                    return;
                }
                state.pending.pop_front().unwrap_or_default()
            };

            let result = write_pty_chunked(writer.as_mut(), &bytes);
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state.pending_bytes = state.pending_bytes.saturating_sub(bytes.len());
            if result.is_err() {
                state.closed = true;
                state.pending.clear();
                state.pending_bytes = 0;
                self.ready.notify_all();
                return;
            }
        }
    }

    fn close(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.closed = true;
        state.pending.clear();
        state.pending_bytes = 0;
        self.ready.notify_all();
    }
}

/// Passes on what the program prints until it ends, or until the session is closed: then the rest
/// is dropped, read only `to_the_end`.
fn read_output(
    mut reader: impl Read,
    output: SyncSender<Vec<u8>>,
    wake: impl Fn(),
    to_the_end: bool,
) {
    let mut open = true;
    let mut buffer = [0_u8; 8192];
    while let Ok(n @ 1..) = reader.read(&mut buffer) {
        if !open {
            continue;
        }
        open = match output.try_send(buffer[..n].to_vec()) {
            Ok(()) => true,
            Err(TrySendError::Full(chunk)) => {
                wake();
                output.send(chunk).is_ok()
            }
            Err(TrySendError::Disconnected(_)) => false,
        };
        if !open && !to_the_end {
            break;
        }
        wake();
    }
    wake();
}

#[cfg(unix)]
fn pty_writer(master: &dyn MasterPty) -> Result<Box<dyn Write + Send>, String> {
    use std::os::fd::BorrowedFd;

    // The writer of `portable_pty` types Return and Ctrl+D when it is dropped, which would answer
    // whatever question the program of a closed terminal is waiting at.
    let fd = master.as_raw_fd().ok_or("the pty has no descriptor")?;
    // SAFETY: `master` keeps the descriptor open for the length of this call.
    let fd = unsafe { BorrowedFd::borrow_raw(fd) }
        .try_clone_to_owned()
        .map_err(|err| format!("clone pty writer failed: {err}"))?;
    Ok(Box::new(std::fs::File::from(fd)))
}

#[cfg(not(unix))]
fn pty_writer(master: &dyn MasterPty) -> Result<Box<dyn Write + Send>, String> {
    master
        .take_writer()
        .map_err(|err| format!("take pty writer failed: {err}"))
}

fn write_pty_chunked(writer: &mut dyn Write, bytes: &[u8]) -> std::io::Result<()> {
    for chunk in bytes.chunks(PTY_WRITE_CHUNK_SIZE) {
        writer.write_all(chunk)?;
    }
    writer.flush()
}

struct TerminalTitleState {
    shell_pid: Option<u32>,
    shell_title: String,
    current_title: String,
    candidate: Option<ForegroundCandidate>,
    generation: u64,
}

struct ForegroundCandidate {
    pid: u32,
    name: String,
    first_seen: Instant,
}

impl TerminalTitleState {
    const PROMOTION_DELAY: Duration = Duration::from_millis(700);

    fn new(shell_pid: Option<u32>, shell_title: String) -> Self {
        let current_title =
            current_directory_title(shell_pid).unwrap_or_else(|| shell_title.clone());
        Self {
            shell_pid,
            shell_title,
            current_title,
            candidate: None,
            generation: 0,
        }
    }

    fn title(&mut self, foreground_pid: Option<u32>, alternate_screen: bool) -> String {
        let shell_title =
            current_directory_title(self.shell_pid).unwrap_or_else(|| self.shell_title.clone());

        let Some(pid) = foreground_pid.filter(|pid| Some(*pid) != self.shell_pid) else {
            self.candidate = None;
            self.set_current_title(shell_title);
            return self.current_title.clone();
        };

        let Some(name) =
            process_name(pid).filter(|name| !looks_like_shell_title(name, &self.shell_title))
        else {
            self.candidate = None;
            self.set_current_title(shell_title);
            return self.current_title.clone();
        };

        if alternate_screen {
            self.candidate = None;
            self.set_current_title(name);
            return self.current_title.clone();
        }

        let now = Instant::now();
        match self.candidate.as_mut() {
            Some(candidate) if candidate.pid == pid && candidate.name == name => {
                if now.duration_since(candidate.first_seen) >= Self::PROMOTION_DELAY {
                    let title = candidate.name.clone();
                    self.set_current_title(title);
                } else {
                    self.set_current_title(shell_title);
                }
            }
            _ => {
                self.candidate = Some(ForegroundCandidate {
                    pid,
                    name,
                    first_seen: now,
                });
                self.set_current_title(shell_title);
            }
        }

        self.current_title.clone()
    }

    fn generation(&self) -> u64 {
        self.generation
    }

    fn set_current_title(&mut self, title: String) {
        if self.current_title != title {
            self.current_title = title;
            self.generation = self.generation.wrapping_add(1);
        }
    }
}

#[derive(Serialize)]
pub struct TerminalSnapshot {
    pub cols: u16,
    pub rows: u16,
    pub lines: Vec<String>,
    pub cells: Vec<TerminalCell>,
    pub default_foreground: Option<String>,
    pub default_background: Option<String>,
    pub cursor_row: u16,
    pub cursor_col: u16,
    pub cursor_visible: bool,
    pub cursor_style: &'static str,
    pub application_cursor: bool,
    pub bracketed_paste: bool,
    pub alternate_screen: bool,
    pub scrollbar: Option<TerminalScrollbar>,
    pub process_title: Option<String>,
    pub title: Option<String>,
    /// Screen-content generation only; bumps when VT output lands.
    pub generation: u64,
    /// Bumps when the computed process title changes.
    pub title_generation: u64,
    pub exited: bool,
}

/// Viewport position in the complete scrollable row space.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct TerminalScrollbar {
    pub total: u64,
    pub offset: u64,
    pub len: u64,
}

#[derive(Serialize)]
pub struct TerminalCell {
    pub row: u16,
    pub col: u16,
    pub text: String,
    pub fg: Option<String>,
    pub bg: Option<String>,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    /// True for every underline style; `underline_style` names which.
    pub underline: bool,
    /// `none` | `single` | `double` | `curly` | `dotted` | `dashed`.
    pub underline_style: &'static str,
    /// SGR 58 underline color, when the cell sets one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub underline_color: Option<String>,
    pub strike: bool,
    pub inverse: bool,
    /// SGR 8: `text` is empty but the cell keeps its colors, and the
    /// concealed run still occupies its columns.
    pub hidden: bool,
    /// Grid columns this cell's text occupies; 0 marks a continuation
    /// column covered by an earlier wide char or joined cluster.
    pub columns: u8,
    pub wide: bool,
    /// OSC 8 hyperlink URI attached to the cell, when any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hyperlink: Option<String>,
}

impl Default for TerminalCell {
    fn default() -> Self {
        Self {
            row: 0,
            col: 0,
            text: String::new(),
            fg: None,
            bg: None,
            bold: false,
            dim: false,
            italic: false,
            underline: false,
            underline_style: TerminalUnderlineStyle::None.as_str(),
            underline_color: None,
            strike: false,
            inverse: false,
            hidden: false,
            columns: 1,
            wide: false,
            hyperlink: None,
        }
    }
}

impl TerminalSession {
    fn spawn(cols: u16, rows: u16, spec: &TerminalSessionSpec) -> Result<Self, String> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|err| format!("open pty failed: {err}"))?;

        let mut shell = spec
            .program
            .as_ref()
            .filter(|program| !program.trim().is_empty())
            .map(|program| TerminalShell {
                path: program.clone(),
                args: spec
                    .args
                    .clone()
                    .unwrap_or_else(|| default_shell_args(program)),
            })
            .unwrap_or_else(|| {
                let shell = resolved_shell();
                TerminalShell {
                    path: shell.path,
                    args: spec.args.clone().unwrap_or(shell.args),
                }
            });
        // Shell integration rewrites only the engine-default invocation;
        // explicit args mean the caller drives the shell itself.
        let integration_env = if spec.shell_integration && spec.args.is_none() {
            match shell_integration::plan_for(&shell.path, shell.is_login()) {
                Some(plan) => {
                    if let Some(args) = plan.args {
                        shell.args = args;
                    }
                    plan.env
                }
                None => Vec::new(),
            }
        } else {
            Vec::new()
        };
        let shell_title = process_name_from_path(&shell.path);
        let mut command = CommandBuilder::new(shell.path);
        for arg in shell.args {
            command.arg(arg);
        }
        if let Some(cwd) = spec.cwd.as_deref() {
            command.cwd(cwd);
        }
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("TERM_PROGRAM", "LingXia");
        command.env("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"));
        // Image-capable TUIs commonly use this as the Kitty graphics feature
        // hint instead of probing the protocol. Keep LingXia's own identity in
        // TERM_PROGRAM while allowing those clients to enable inline images.
        let pictures = passes_pictures();
        if pictures {
            command.env("KITTY_WINDOW_ID", "1");
        }
        if std::env::var_os("LANG").is_none() {
            command.env("LANG", "en_US.UTF-8");
        }
        for (key, value) in &integration_env {
            command.env(key, value);
        }
        for (key, value) in &spec.env {
            command.env(key, value);
        }

        let child = pair
            .slave
            .spawn_command(command)
            .map_err(|err| format!("spawn shell failed: {err}"))?;
        let shell_pid = child.process_id();
        drop(pair.slave);

        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|err| format!("clone pty reader failed: {err}"))?;
        let writer = pty_writer(pair.master.as_ref())?;
        let writer_queue = Arc::new(PtyWriterQueue::default());
        let worker_queue = Arc::clone(&writer_queue);
        let writer_thread = thread::spawn(move || worker_queue.run(writer));
        let callback_writer = Arc::downgrade(&writer_queue);
        let write_pty: PtyWriteCallback = Arc::new(move |bytes: &[u8]| {
            if let Some(writer) = callback_writer.upgrade() {
                let _ = writer.enqueue(bytes);
            }
        });
        let theme = match spec.theme.as_ref() {
            Some(theme) => theme.to_colors().map_err(|err| err.to_string())?,
            None => default_theme(),
        };
        let vt = VtScreen::new_with_options(
            cols,
            rows,
            Some(&theme),
            Some(write_pty),
            spec.scrollback_limit,
        );
        vt.set_pictures(pictures);
        if let Ok(cursor) = DEFAULT_CURSOR.lock() {
            vt.set_default_cursor(cursor.0, cursor.1);
        }
        if let Some(notice) = &spec.notice {
            let notice: String = notice.chars().filter(|ch| !ch.is_control()).collect();
            vt.feed(format!("{notice}\r\n").as_bytes());
        }

        // Bounded so a consumer that stops polling can't buffer PTY
        // output without limit. When the channel fills the reader
        // blocks, the kernel PTY buffer fills, and the child throttles
        // — correct terminal backpressure semantics.
        let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(4096);
        let output_waker: Arc<Mutex<Option<TerminalOutputWaker>>> = Arc::default();
        let reader_waker = Arc::clone(&output_waker);
        let reader_thread = thread::spawn(move || {
            let wake = || {
                let waker = reader_waker.lock().ok().and_then(|slot| slot.clone());
                if let Some(waker) = waker {
                    waker();
                }
            };
            // Windows before 11 24H2 closes a console only once its output is read to the end.
            // Elsewhere this reader is what keeps the terminal of a closed session open.
            read_output(reader, tx, wake, cfg!(windows));
        });

        let title_state = TerminalTitleState::new(shell_pid, shell_title.clone());
        Ok(Self {
            master: Some(pair.master),
            child,
            writer: writer_queue,
            output: rx,
            vt,
            title_state,
            #[cfg(windows)]
            foreground: std::cell::Cell::new(None),
            exit_event_sent: false,
            focused: None,
            seen_attention: 0,
            child_status: None,
            last_frame: None,
            search_cancel: Arc::new(AtomicBool::new(false)),
            copy_mode: None,
            output_waker,
            _reader: reader_thread,
            _writer: writer_thread,
        })
    }

    /// Feed pending PTY output into the VT, surface the child exit once,
    /// then drain the semantic event queue.
    fn drain_events(&mut self) -> TerminalEventBatch {
        let bytes = self.drain_bytes();
        if !bytes.is_empty() {
            self.vt.feed(&bytes);
        }
        if let Some(exit_code) = self.poll_child()
            && !self.exit_event_sent
        {
            self.exit_event_sent = true;
            self.vt.push_event(TerminalEventKind::Exited { exit_code });
        }
        self.vt.drain_events()
    }

    /// `Some(code)` once the child has exited, cached across calls.
    /// A `try_wait` error counts as exited: the child is no longer
    /// observable, and reporting a live session forever is worse than
    /// reporting an unknown exit code.
    fn poll_child(&mut self) -> Option<Option<i32>> {
        if self.child_status.is_none() {
            match self.child.try_wait() {
                Ok(Some(status)) => self.child_status = Some(Some(status.exit_code() as i32)),
                Ok(None) => {}
                Err(_) => self.child_status = Some(None),
            }
        }
        self.child_status
    }

    fn drain_text(&mut self) -> String {
        let bytes = self.drain_bytes();
        // Keep the emulated screen consistent for callers that mix
        // terminal_read with terminal_snapshot: drained bytes must
        // still reach the VT.
        if !bytes.is_empty() {
            self.vt.feed(&bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn drain_snapshot(&mut self) -> TerminalSnapshot {
        let bytes = self.drain_bytes();
        if !bytes.is_empty() {
            self.vt.feed(&bytes);
        }
        self.snapshot()
    }

    fn exited(&mut self) -> bool {
        self.poll_child().is_some()
    }

    fn resize(
        &mut self,
        cols: u16,
        rows: u16,
        cell_width: u16,
        cell_height: u16,
    ) -> Result<(), String> {
        self.master
            .as_ref()
            .ok_or("the session is closed")?
            .resize(PtySize {
                rows,
                cols,
                pixel_width: cols.saturating_mul(cell_width),
                pixel_height: rows.saturating_mul(cell_height),
            })
            .map_err(|err| err.to_string())?;
        self.vt
            .resize(cols, rows, u32::from(cell_width), u32::from(cell_height))?;
        Ok(())
    }

    fn scroll(&mut self, wheel: TerminalWheel) -> bool {
        let TerminalWheel {
            rows: delta_rows,
            to_program: allow_application_input,
            ..
        } = wheel;
        let bytes = self.drain_bytes();
        if !bytes.is_empty() {
            self.vt.feed(&bytes);
        }

        let mouse_tracking = allow_application_input && self.vt.mouse_tracking_active();
        if delta_rows != 0
            && allow_application_input
            && self.vt.is_alternate_screen()
            && !mouse_tracking
            && self.vt.is_alt_scroll()
        {
            let sequence = match (delta_rows < 0, self.vt.is_decckm()) {
                (true, true) => b"\x1bOA".as_slice(),
                (true, false) => b"\x1b[A".as_slice(),
                (false, true) => b"\x1bOB".as_slice(),
                (false, false) => b"\x1b[B".as_slice(),
            };
            return self
                .write_repeated(sequence, delta_rows.unsigned_abs())
                .is_ok();
        }

        if mouse_tracking {
            const UP: u8 = 64;
            const DOWN: u8 = 65;
            const LEFT: u8 = 66;
            const RIGHT: u8 = 67;

            let sgr = self.vt.is_sgr_mouse();
            return [(delta_rows, UP, DOWN), (wheel.columns, LEFT, RIGHT)]
                .into_iter()
                .all(|(turns, back, forth)| {
                    let button = if turns < 0 { back } else { forth };
                    let sequence = encode_mouse_wheel(sgr, button, wheel);
                    self.write_repeated(&sequence, turns.unsigned_abs()).is_ok()
                });
        }
        if delta_rows == 0 {
            return false;
        }
        self.vt.scroll_viewport_delta(delta_rows as isize)
    }

    fn write_repeated(&mut self, bytes: &[u8], count: u32) -> std::io::Result<()> {
        const MAX_SCROLL_STEPS: u32 = 4096;

        let count = count.min(MAX_SCROLL_STEPS) as usize;
        let Some(capacity) = bytes.len().checked_mul(count) else {
            return Err(std::io::Error::other("terminal input is too large"));
        };
        let mut repeated = Vec::with_capacity(capacity);
        for _ in 0..count {
            repeated.extend_from_slice(bytes);
        }
        if self.writer.enqueue(&repeated) {
            Ok(())
        } else {
            Err(std::io::Error::other("terminal writer queue is full"))
        }
    }

    fn drain_bytes(&mut self) -> Vec<u8> {
        /// Renderers read once per frame, so this times the frame rate is how fast output can pass.
        const MAX_DRAIN: usize = 1024 * 1024;

        let mut bytes = Vec::new();
        while let Ok(chunk) = self.output.try_recv() {
            bytes.extend_from_slice(&chunk);
            if bytes.len() >= MAX_DRAIN {
                // The reader may have nothing more to announce, so ask for the rest here.
                let waker = self.output_waker.lock().ok().and_then(|slot| slot.clone());
                if let Some(waker) = waker {
                    waker();
                }
                break;
            }
        }
        bytes
    }

    fn snapshot(&mut self) -> TerminalSnapshot {
        let screen = self.vt.snapshot();
        let scrollbar = self.vt.scrollbar().map(|state| TerminalScrollbar {
            total: state.total,
            offset: state.offset,
            len: state.len,
        });
        let raw_title = screen
            .title
            .as_deref()
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .map(ToOwned::to_owned);
        let foreground_pid = self.foreground_process_pid();
        let process_title = self
            .title_state
            .title(foreground_pid, self.vt.is_alternate_screen());
        let title_generation = self.title_state.generation();
        let mut cells = Vec::with_capacity(screen.cells.len());
        let mut lines = vec![String::new(); screen.rows as usize];

        for row in 0..screen.rows {
            let mut line = String::with_capacity(screen.cols as usize);
            for col in 0..screen.cols {
                let idx = row as usize * screen.cols as usize + col as usize;
                let Some(cell) = screen.cells.get(idx).cloned() else {
                    line.push(' ');
                    continue;
                };
                let line_ch = cell.text.chars().next().unwrap_or(' ');
                if line_ch == '\0' || line_ch == ' ' {
                    line.push(' ');
                } else {
                    line.push(line_ch);
                }

                let has_background = rgba_alpha(cell.bg) != 0;
                if cell.text.is_empty() && !has_background {
                    continue;
                }
                cells.push(TerminalCell {
                    row,
                    col,
                    text: cell.text.clone(),
                    fg: color_from_rgba(cell.fg, true),
                    bg: color_from_rgba(cell.bg, false),
                    bold: cell.attrs & ATTR_BOLD != 0,
                    dim: cell.attrs & ATTR_DIM != 0,
                    italic: cell.attrs & ATTR_ITALIC != 0,
                    underline: cell.attrs & ATTR_UNDERLINE != 0,
                    underline_style: cell.underline.as_str(),
                    underline_color: cell
                        .underline_color
                        .and_then(|color| color_from_rgba(color, true)),
                    strike: cell.attrs & ATTR_STRIKE != 0,
                    inverse: cell.attrs & ATTR_INVERSE != 0,
                    hidden: cell.attrs & ATTR_HIDDEN != 0,
                    columns: cell.columns,
                    wide: cell.wide,
                    hyperlink: cell.hyperlink.clone(),
                });
            }
            if let Some(slot) = lines.get_mut(row as usize) {
                *slot = line.trim_end().to_string();
            }
        }

        TerminalSnapshot {
            cols: screen.cols,
            rows: screen.rows,
            lines,
            cells,
            default_foreground: color_from_rgba(screen.default_fg, true),
            default_background: color_from_rgba(screen.default_bg, true),
            cursor_row: screen.cursor.row,
            cursor_col: screen.cursor.col,
            cursor_visible: screen.cursor.visible,
            cursor_style: cursor_style_name(screen.cursor.style),
            application_cursor: self.vt.is_decckm(),
            bracketed_paste: self.vt.is_bracketed_paste(),
            alternate_screen: self.vt.is_alternate_screen(),
            scrollbar,
            process_title: Some(process_title),
            title: raw_title,
            generation: screen.generation,
            title_generation,
            exited: self.exited(),
        }
    }

    /// Tells the screen what runs in the foreground, and returns its process. Output is parsed
    /// first, so that what is learned applies to the row the cursor is really on.
    fn note_foreground(&mut self) -> Option<u32> {
        let bytes = self.drain_bytes();
        if !bytes.is_empty() {
            self.vt.feed(&bytes);
        }
        let pid = self.foreground_process_pid();
        let shell_pid = self.title_state.shell_pid;
        let foreground = pid
            .filter(|pid| Some(*pid) != shell_pid)
            .and_then(process_group_name)
            .map_or(Foreground::Local, |name| Foreground::of(&name));
        self.vt
            .note_foreground(foreground, || shell_pid.and_then(process_cwd));
        pid
    }

    fn foreground_process_pid(&self) -> Option<u32> {
        #[cfg(unix)]
        {
            self.master
                .as_ref()?
                .process_group_leader()
                .and_then(|pid| u32::try_from(pid).ok())
        }
        #[cfg(windows)]
        {
            /// Listing processes is too slow for every frame.
            const LOOKUP_INTERVAL: Duration = Duration::from_millis(500);

            if let Some((looked_up, pid)) = self.foreground.get()
                && looked_up.elapsed() < LOOKUP_INTERVAL
            {
                return pid;
            }
            let pid = self
                .title_state
                .shell_pid
                .and_then(process_windows::foreground_process);
            self.foreground.set(Some((Instant::now(), pid)));
            pid
        }
        #[cfg(not(any(unix, windows)))]
        {
            None
        }
    }
}

/// Encode a button or movement report, in the same two forms as [`encode_mouse_wheel`].
fn encode_mouse_event(sgr: bool, event: TerminalMouseEvent) -> Vec<u8> {
    const NO_BUTTON: u8 = 3;
    const MOTION: u8 = 32;

    let number = |button| match button {
        TerminalMouseButton::Left => 0_u8,
        TerminalMouseButton::Middle => 1,
        TerminalMouseButton::Right => 2,
    };
    let (button, released) = match event.action {
        TerminalMouseAction::Press(button) => (number(button), false),
        TerminalMouseAction::Release(button) => (number(button), true),
        TerminalMouseAction::Move(button) => (MOTION + button.map_or(NO_BUTTON, number), false),
    };
    let modifiers = 4 * u8::from(event.shift) + 8 * u8::from(event.alt) + 16 * u8::from(event.ctrl);
    if sgr {
        return format!(
            "\x1b[<{};{};{}{}",
            button + modifiers,
            u32::from(event.col) + 1,
            u32::from(event.row) + 1,
            if released { 'm' } else { 'M' }
        )
        .into_bytes();
    }
    // The older form cannot say which button was released.
    let button = if released { NO_BUTTON } else { button };
    let x = event.col.saturating_add(1).min(223) as u8;
    let y = event.row.saturating_add(1).min(223) as u8;
    vec![0x1b, b'[', b'M', button + modifiers + 32, x + 32, y + 32]
}

/// Encode one wheel step at a zero-based viewport cell.
///
/// Modern applications use SGR mouse reporting. The legacy X10 form is kept
/// for programs that request mouse tracking without enabling SGR coordinates.
fn encode_mouse_wheel(sgr: bool, button: u8, wheel: TerminalWheel) -> Vec<u8> {
    let TerminalWheel { col, row, .. } = wheel;
    let button =
        button + 4 * u8::from(wheel.shift) + 8 * u8::from(wheel.alt) + 16 * u8::from(wheel.ctrl);
    if sgr {
        return format!(
            "\x1b[<{button};{};{}M",
            u32::from(col) + 1,
            u32::from(row) + 1
        )
        .into_bytes();
    }

    // Classic X10 coordinates are encoded as one byte with a 32 bias.
    // Clamp to its representable 223-column/row range.
    let x = col.saturating_add(1).min(223) as u8;
    let y = row.saturating_add(1).min(223) as u8;
    vec![0x1b, b'[', b'M', button + 32, x + 32, y + 32]
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        self.writer.close();
        // A full channel holds the reader, which would then never see the end.
        self.output = mpsc::sync_channel(0).1;
        // Kill, then reap — without the wait the dead child lingers as
        // a zombie until the host process exits.
        let _ = self.child.kill();
        // On macOS a shell exits only once its output is read or its terminal is gone.
        self.master = None;
        let _ = self.child.wait();
    }
}

impl TerminalSnapshot {
    fn closed() -> Self {
        Self {
            cols: 0,
            rows: 0,
            lines: Vec::new(),
            cells: Vec::new(),
            default_foreground: None,
            default_background: None,
            cursor_row: 0,
            cursor_col: 0,
            cursor_visible: false,
            cursor_style: "block",
            application_cursor: false,
            bracketed_paste: false,
            alternate_screen: false,
            scrollbar: None,
            process_title: None,
            title: None,
            generation: 0,
            title_generation: 0,
            exited: true,
        }
    }

    fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| r#"{"exited":true}"#.to_string())
    }
}

fn cursor_style_name(style: CursorVisualStyle) -> &'static str {
    match style {
        CursorVisualStyle::Bar => "bar",
        CursorVisualStyle::Block => "block",
        CursorVisualStyle::Underline => "underline",
        CursorVisualStyle::BlockHollow => "hollow",
    }
}

#[derive(Clone)]
struct TerminalShell {
    path: String,
    args: Vec<String>,
}

impl TerminalShell {
    fn is_login(&self) -> bool {
        self.args.iter().any(|arg| arg == "-l")
    }
}

#[cfg(windows)]
const POWERSHELL_CWD_INTEGRATION: &str = r#"
$global:__LingXiaOriginalPrompt = $function:prompt
function global:prompt {
    try {
        [Environment]::CurrentDirectory = $executionContext.SessionState.Path.CurrentFileSystemLocation.Path
    } catch {}
    if ($global:__LingXiaOriginalPrompt) {
        & $global:__LingXiaOriginalPrompt
    } else {
        "PS $($executionContext.SessionState.Path.CurrentLocation)> "
    }
}
"#;

fn resolved_shell() -> TerminalShell {
    static RESOLVED_SHELL: OnceLock<TerminalShell> = OnceLock::new();

    RESOLVED_SHELL.get_or_init(resolve_shell_uncached).clone()
}

fn resolve_shell_uncached() -> TerminalShell {
    if let Some(path) = env_non_empty("LINGXIA_TERMINAL_SHELL") {
        return TerminalShell {
            path,
            args: Vec::new(),
        };
    }

    #[cfg(windows)]
    {
        if command_available("pwsh.exe") {
            return TerminalShell {
                path: "pwsh.exe".to_string(),
                args: powershell_terminal_args(),
            };
        }
        if command_available("powershell.exe") {
            return TerminalShell {
                path: "powershell.exe".to_string(),
                args: powershell_terminal_args(),
            };
        }
        TerminalShell {
            path: env_non_empty("COMSPEC").unwrap_or_else(|| "cmd.exe".to_string()),
            args: Vec::new(),
        }
    }

    // An app started from the Finder has the bare system PATH; the user's is set by the login
    // startup files, which is why every macOS terminal opens a login shell.
    #[cfg(target_os = "macos")]
    {
        let path = env_non_empty("SHELL").unwrap_or_else(|| "/bin/zsh".to_string());
        // Whatever `SHELL` names is a shell.
        let args = match default_shell_args(&path) {
            args if args.is_empty() => login_args(&["-l", "-i"]),
            args => args,
        };
        TerminalShell { path, args }
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    {
        TerminalShell {
            path: env_non_empty("SHELL").unwrap_or_else(|| "/bin/sh".to_string()),
            args: vec!["-i".to_string()],
        }
    }
}

#[cfg(target_os = "macos")]
fn login_args(args: &[&str]) -> Vec<String> {
    args.iter().map(ToString::to_string).collect()
}

/// The arguments a program named without any gets: a shell is a login shell on macOS, like the
/// user's own.
fn default_shell_args(program: &str) -> Vec<String> {
    #[cfg(target_os = "macos")]
    match process_name_from_path(program).as_str() {
        "zsh" | "bash" | "fish" | "sh" | "dash" | "ksh" => return login_args(&["-l", "-i"]),
        // They take `-l` only on its own.
        "csh" | "tcsh" => return login_args(&["-l"]),
        _ => {}
    }
    let _ = program;
    Vec::new()
}

#[cfg(windows)]
fn powershell_terminal_args() -> Vec<String> {
    vec![
        "-NoLogo".to_string(),
        "-NoExit".to_string(),
        "-Command".to_string(),
        POWERSHELL_CWD_INTEGRATION.to_string(),
    ]
}

fn env_non_empty(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(windows)]
fn command_available(command: &str) -> bool {
    let command = std::path::Path::new(command);
    if command.components().count() > 1 {
        return command.is_file();
    }

    let extensions: Vec<String> = if command.extension().is_some() {
        vec![String::new()]
    } else {
        std::env::var_os("PATHEXT")
            .map(|value| {
                value
                    .to_string_lossy()
                    .split(';')
                    .filter(|ext| !ext.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .filter(|extensions: &Vec<String>| !extensions.is_empty())
            .unwrap_or_else(|| vec![".EXE".to_string(), ".BAT".to_string(), ".CMD".to_string()])
    };

    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };

    std::env::split_paths(&path_var).any(|dir| {
        extensions.iter().any(|ext| {
            let mut candidate = dir.join(command);
            if !ext.is_empty() {
                candidate.set_extension(ext.trim_start_matches('.'));
            }
            candidate.is_file()
        })
    })
}

/// The command the user ran. Its children do not count: `git push` is not `ssh`.
#[cfg(any(target_os = "macos", target_os = "ios"))]
fn process_group_name(process_group_id: u32) -> Option<String> {
    apple_process_name(process_group_id)
}

#[cfg(not(any(target_os = "macos", target_os = "ios")))]
fn process_group_name(pid: u32) -> Option<String> {
    process_name(pid)
}

fn process_name_from_path(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("terminal")
        .to_string()
}

fn looks_like_shell_title(value: &str, fallback: &str) -> bool {
    let token = value.trim();
    if token.is_empty() {
        return false;
    }
    let normalized = token.to_ascii_lowercase();
    let fallback_normalized = fallback.trim().to_ascii_lowercase();
    normalized == fallback_normalized
        || matches!(
            normalized.as_str(),
            "zsh" | "bash" | "fish" | "sh" | "nu" | "pwsh" | "powershell" | "cmd" | "cmd.exe"
        )
}

fn current_directory_title(pid: Option<u32>) -> Option<String> {
    let pid = pid?;
    process_cwd(pid).map(|path| compact_path_title(&path))
}

fn compact_path_title(path: &Path) -> String {
    // Windows reports a process's directory with a closing separator.
    let path = path.components().as_path();
    let home = std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .or_else(|| std::env::var_os("USERPROFILE").filter(|home| !home.is_empty()));
    let Some(home) = home else {
        return path.to_string_lossy().into_owned();
    };
    match path.strip_prefix(Path::new(&home)) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Ok(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn process_cwd(pid: u32) -> Option<std::path::PathBuf> {
    let mut info = unsafe { std::mem::zeroed::<libc::proc_vnodepathinfo>() };
    let size = std::mem::size_of::<libc::proc_vnodepathinfo>();
    let rc = unsafe {
        libc::proc_pidinfo(
            pid as libc::c_int,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            &mut info as *mut _ as *mut libc::c_void,
            size as libc::c_int,
        )
    };
    if rc < size as libc::c_int {
        return None;
    }
    let cwd = unsafe { CStr::from_ptr(info.pvi_cdir.vip_path.as_ptr() as *const libc::c_char) };
    cwd.to_str()
        .ok()
        .filter(|value| !value.is_empty())
        .map(Into::into)
}

#[cfg(target_os = "linux")]
fn process_cwd(pid: u32) -> Option<std::path::PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux", windows)))]
fn process_cwd(_pid: u32) -> Option<std::path::PathBuf> {
    None
}

#[cfg(target_os = "macos")]
#[derive(Debug, Clone, PartialEq, Eq)]
struct ProcessGroupMember {
    pid: u32,
    parent_pid: u32,
    name: String,
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn apple_process_name(pid: u32) -> Option<String> {
    let mut buffer = [0_i8; 256];
    let rc = unsafe {
        libc::proc_name(
            pid as libc::c_int,
            buffer.as_mut_ptr() as *mut libc::c_void,
            buffer.len() as u32,
        )
    };
    if rc <= 0 {
        return None;
    }
    unsafe { CStr::from_ptr(buffer.as_ptr()) }
        .to_str()
        .ok()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
}

#[cfg(target_os = "macos")]
fn process_name(process_group_id: u32) -> Option<String> {
    macos_process_group_members(process_group_id)
        .and_then(|members| deepest_process_name(&members))
        .or_else(|| apple_process_name(process_group_id))
}

#[cfg(target_os = "macos")]
fn macos_process_group_members(process_group_id: u32) -> Option<Vec<ProcessGroupMember>> {
    let process_group_id = libc::pid_t::try_from(process_group_id).ok()?;
    let estimated_count =
        unsafe { libc::proc_listpgrppids(process_group_id, std::ptr::null_mut(), 0) };
    if estimated_count <= 0 {
        return None;
    }

    let mut pids = vec![0 as libc::pid_t; estimated_count as usize + 16];
    let buffer_size = libc::c_int::try_from(std::mem::size_of_val(pids.as_slice())).ok()?;
    let count =
        unsafe { libc::proc_listpgrppids(process_group_id, pids.as_mut_ptr().cast(), buffer_size) };
    if count <= 0 {
        return None;
    }

    let mut members = Vec::with_capacity(count as usize);
    for pid in pids.into_iter().take(count as usize).filter(|pid| *pid > 0) {
        let mut info = unsafe { std::mem::zeroed::<libc::proc_bsdinfo>() };
        let info_size = std::mem::size_of::<libc::proc_bsdinfo>();
        let read = unsafe {
            libc::proc_pidinfo(
                pid,
                libc::PROC_PIDTBSDINFO,
                0,
                (&mut info as *mut libc::proc_bsdinfo).cast(),
                info_size as libc::c_int,
            )
        };
        if read < info_size as libc::c_int {
            continue;
        }
        if let Some(name) = apple_process_name(info.pbi_pid) {
            members.push(ProcessGroupMember {
                pid: info.pbi_pid,
                parent_pid: info.pbi_ppid,
                name,
            });
        }
    }
    (!members.is_empty()).then_some(members)
}

#[cfg(target_os = "macos")]
fn deepest_process_name(members: &[ProcessGroupMember]) -> Option<String> {
    fn depth(member: &ProcessGroupMember, members: &[ProcessGroupMember]) -> usize {
        let mut depth = 0;
        let mut parent_pid = member.parent_pid;
        for _ in 0..members.len() {
            let Some(parent) = members.iter().find(|candidate| candidate.pid == parent_pid) else {
                break;
            };
            depth += 1;
            parent_pid = parent.parent_pid;
        }
        depth
    }

    members
        .iter()
        .max_by_key(|member| (depth(member, members), member.pid))
        .map(|member| member.name.clone())
}

#[cfg(target_os = "ios")]
fn process_name(pid: u32) -> Option<String> {
    apple_process_name(pid)
}

#[cfg(target_os = "linux")]
fn process_name(pid: u32) -> Option<String> {
    std::fs::read_to_string(format!("/proc/{pid}/comm"))
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux", windows)))]
fn process_name(_pid: u32) -> Option<String> {
    None
}

fn rgba_alpha(value: u32) -> u8 {
    (value & 0xff) as u8
}

fn color_from_rgba(value: u32, include_transparent: bool) -> Option<String> {
    let alpha = rgba_alpha(value);
    if alpha == 0 && !include_transparent {
        return None;
    }
    Some(format!(
        "#{:02x}{:02x}{:02x}",
        (value >> 24) & 0xff,
        (value >> 16) & 0xff,
        (value >> 8) & 0xff
    ))
}

/// Theme new sessions inherit when their spec carries none.
static DEFAULT_THEME: LazyLock<Mutex<ThemeColors>> =
    LazyLock::new(|| Mutex::new(default_theme_colors()));

fn default_theme_colors() -> ThemeColors {
    TerminalTheme::default()
        .to_colors()
        .expect("built-in theme is valid")
}

fn default_theme() -> ThemeColors {
    DEFAULT_THEME
        .lock()
        .map(|theme| theme.clone())
        .unwrap_or_else(|_| default_theme_colors())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    struct ChunkRecorder {
        writes: Arc<Mutex<Vec<usize>>>,
    }

    impl Write for ChunkRecorder {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.writes.lock().unwrap().push(bytes.len());
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn pty_writes_are_split_into_bounded_chunks() {
        let writes = Arc::new(Mutex::new(Vec::new()));
        let mut writer = ChunkRecorder {
            writes: Arc::clone(&writes),
        };
        let input = vec![0_u8; PTY_WRITE_CHUNK_SIZE * 2 + 17];

        write_pty_chunked(&mut writer, &input).unwrap();

        assert_eq!(
            *writes.lock().unwrap(),
            vec![PTY_WRITE_CHUNK_SIZE, PTY_WRITE_CHUNK_SIZE, 17]
        );
    }

    #[test]
    fn a_closed_session_reads_its_output_to_the_end_where_that_is_waited_for() {
        for to_the_end in [true, false] {
            let mut output = std::io::Cursor::new(vec![b'x'; 100_000]);
            let (tx, rx) = mpsc::sync_channel(1);
            drop(rx);
            read_output(&mut output, tx, || {}, to_the_end);
            assert_eq!(output.position() == 100_000, to_the_end);
        }
    }

    struct BlockingWriter {
        started: Option<mpsc::Sender<()>>,
        release: Arc<(Mutex<bool>, Condvar)>,
    }

    impl Write for BlockingWriter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if let Some(started) = self.started.take() {
                let _ = started.send(());
            }
            let (lock, ready) = &*self.release;
            let mut released = lock.lock().unwrap();
            while !*released {
                released = ready.wait(released).unwrap();
            }
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn writer_queue_does_not_block_when_pty_write_stalls() {
        let queue = Arc::new(PtyWriterQueue::default());
        let release = Arc::new((Mutex::new(false), Condvar::new()));
        let (started_tx, started_rx) = mpsc::channel();
        let worker_queue = Arc::clone(&queue);
        let worker_release = Arc::clone(&release);
        let worker = thread::spawn(move || {
            worker_queue.run(Box::new(BlockingWriter {
                started: Some(started_tx),
                release: worker_release,
            }));
        });

        assert!(queue.enqueue(b"first"));
        started_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        let enqueue_started = Instant::now();
        assert!(queue.enqueue(b"second"));
        assert!(enqueue_started.elapsed() < Duration::from_millis(100));

        queue.close();
        let (lock, ready) = &*release;
        *lock.lock().unwrap() = true;
        ready.notify_all();
        worker.join().unwrap();
    }

    #[test]
    fn status_json_is_valid_shape() {
        let json = backend_status_json();
        assert!(json.contains(r#""backend":"alacritty""#));
        assert!(json.contains(r#""available":true"#));
    }

    #[test]
    fn closed_snapshot_is_valid_json() {
        let json = TerminalSnapshot::closed().to_json();
        assert!(json.contains(r#""exited":true"#));
    }

    fn char_event(character: char) -> TerminalKeyEvent {
        TerminalKeyEvent {
            character: Some(character),
            ..TerminalKeyEvent::default()
        }
    }

    fn keydown_event(vk: u32) -> TerminalKeyEvent {
        TerminalKeyEvent {
            vk,
            ..TerminalKeyEvent::default()
        }
    }

    #[test]
    fn encodes_printable_characters_verbatim() {
        assert_eq!(
            encode_key_event(char_event('a'), false).as_deref(),
            Some("a")
        );
        assert_eq!(
            encode_key_event(char_event('Z'), false).as_deref(),
            Some("Z")
        );
        assert_eq!(
            encode_key_event(char_event('~'), false).as_deref(),
            Some("~")
        );
        assert_eq!(
            encode_key_event(char_event('中'), false).as_deref(),
            Some("中")
        );
    }

    #[test]
    fn encodes_alt_character_as_meta_and_preserves_altgr_text() {
        let mut alt = char_event('v');
        alt.alt = true;
        assert_eq!(encode_key_event(alt, false).as_deref(), Some("\x1bv"));

        alt.ctrl = true;
        assert_eq!(encode_key_event(alt, false).as_deref(), Some("v"));
    }

    #[test]
    fn encodes_special_characters() {
        assert_eq!(
            encode_key_event(char_event('\u{8}'), false).as_deref(),
            Some("\u{7f}"),
            "backspace becomes DEL"
        );
        assert_eq!(
            encode_key_event(char_event('\t'), false).as_deref(),
            Some("\t")
        );
        assert_eq!(
            encode_key_event(char_event('\r'), false).as_deref(),
            Some("\r")
        );
        assert_eq!(
            encode_key_event(char_event('\u{1b}'), false).as_deref(),
            Some("\u{1b}")
        );
    }

    #[test]
    fn encodes_supported_control_characters() {
        assert_eq!(
            encode_key_event(char_event('\u{3}'), false).as_deref(),
            Some("\u{3}")
        );
        assert_eq!(
            encode_key_event(char_event('\n'), false).as_deref(),
            Some("\n")
        );
    }

    #[test]
    fn encodes_navigation_virtual_keys() {
        assert_eq!(
            encode_key_event(keydown_event(0x25), false).as_deref(),
            Some("\u{1b}[D")
        );
        assert_eq!(
            encode_key_event(keydown_event(0x26), false).as_deref(),
            Some("\u{1b}[A")
        );
        assert_eq!(
            encode_key_event(keydown_event(0x27), false).as_deref(),
            Some("\u{1b}[C")
        );
        assert_eq!(
            encode_key_event(keydown_event(0x28), false).as_deref(),
            Some("\u{1b}[B")
        );
        assert_eq!(
            encode_key_event(keydown_event(0x2e), false).as_deref(),
            Some("\u{1b}[3~")
        );
    }

    #[test]
    fn encodes_cursor_mode_modifiers_and_function_keys() {
        let plain = keydown_event(0x24);
        assert_eq!(encode_key_event(plain, false).as_deref(), Some("\x1b[H"));
        assert_eq!(encode_key_event(plain, true).as_deref(), Some("\x1bOH"));
        let ctrl_left = TerminalKeyEvent {
            ctrl: true,
            ..keydown_event(0x25)
        };
        assert_eq!(
            encode_key_event(ctrl_left, true).as_deref(),
            Some("\x1b[1;5D")
        );
        let shift_delete = TerminalKeyEvent {
            shift: true,
            ..keydown_event(0x2e)
        };
        assert_eq!(
            encode_key_event(shift_delete, false).as_deref(),
            Some("\x1b[3;2~")
        );
        assert_eq!(
            encode_key_event(keydown_event(0x70), false).as_deref(),
            Some("\x1bOP")
        );
        assert_eq!(
            encode_key_event(keydown_event(0x79), false).as_deref(),
            Some("\x1b[21~")
        );
        let backtab = TerminalKeyEvent {
            shift: true,
            ..char_event('\t')
        };
        assert_eq!(encode_key_event(backtab, false).as_deref(), Some("\x1b[Z"));
        let ctrl_space = TerminalKeyEvent {
            ctrl: true,
            ..char_event(' ')
        };
        assert_eq!(encode_key_event(ctrl_space, false).as_deref(), Some("\0"));
        assert_eq!(
            encode_key_event(char_event('\u{1d}'), false).as_deref(),
            Some("\u{1d}")
        );
        assert_eq!(
            encode_key_event(char_event('\u{7f}'), false).as_deref(),
            Some("\u{8}")
        );
    }

    #[test]
    fn encodes_mouse_buttons_movement_and_modifiers() {
        let event = |action| TerminalMouseEvent {
            action,
            col: 4,
            row: 9,
            shift: false,
            alt: false,
            ctrl: false,
        };
        let left = TerminalMouseButton::Left;
        let press = event(TerminalMouseAction::Press(left));
        let release = event(TerminalMouseAction::Release(left));
        assert_eq!(encode_mouse_event(true, press), b"\x1b[<0;5;10M");
        assert_eq!(encode_mouse_event(true, release), b"\x1b[<0;5;10m");
        assert_eq!(encode_mouse_event(false, press), b"\x1b[M %*");
        assert_eq!(encode_mouse_event(false, release), b"\x1b[M#%*");
        assert_eq!(
            encode_mouse_event(true, event(TerminalMouseAction::Move(Some(left)))),
            b"\x1b[<32;5;10M"
        );
        let ctrl_right = TerminalMouseEvent {
            ctrl: true,
            ..event(TerminalMouseAction::Press(TerminalMouseButton::Right))
        };
        assert_eq!(encode_mouse_event(true, ctrl_right), b"\x1b[<18;5;10M");
    }

    #[test]
    fn rejects_unmapped_virtual_keys() {
        assert_eq!(
            encode_key_event(keydown_event(0x41), false),
            None,
            "plain VK_A"
        );
        assert_eq!(
            encode_key_event(keydown_event(0x10), false),
            None,
            "VK_SHIFT"
        );
        assert_eq!(encode_key_event(TerminalKeyEvent::default(), false), None);
    }

    #[test]
    fn rejects_scroll_for_missing_session_or_zero_delta() {
        assert!(!terminal_scroll(0, -3, 0, 0, true));
        assert!(!terminal_scroll(u64::MAX, 0, 0, 0, true));
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn names_the_deepest_process_group_member() {
        let members = vec![
            ProcessGroupMember {
                pid: 10,
                parent_pid: 1,
                name: "runtime".to_string(),
            },
            ProcessGroupMember {
                pid: 11,
                parent_pid: 10,
                name: "cli-tool".to_string(),
            },
        ];
        assert_eq!(deepest_process_name(&members).as_deref(), Some("cli-tool"));
    }

    #[test]
    #[cfg(unix)]
    fn session_spec_runs_program_with_args_env_and_scrollback_limit() {
        let id = terminal_create_with_spec(
            80,
            5,
            TerminalSessionSpec {
                program: Some("/bin/sh".to_string()),
                args: Some(vec![
                    "-c".to_string(),
                    "i=0; while [ $i -lt 40 ]; do echo line$i; i=$((i+1)); done; echo \"var=$LINGXIA_SPEC_TEST_VAR\"; sleep 30".to_string(),
                ]),
                env: vec![("LINGXIA_SPEC_TEST_VAR".to_string(), "spec-ok".to_string())],
                scrollback_limit: Some(5),
                ..TerminalSessionSpec::default()
            },
        );
        assert_ne!(id, 0);

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut snapshot = terminal_snapshot_data(id);
        while Instant::now() < deadline {
            snapshot = terminal_snapshot_data(id);
            if snapshot
                .as_ref()
                .is_some_and(|snapshot| snapshot.lines.iter().any(|line| line.contains("var=")))
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let snapshot = snapshot.expect("snapshot for live session");
        let text = snapshot.lines.join("\n");
        assert!(text.contains("var=spec-ok"), "spec env visible: {text}");
        let scrollbar = snapshot.scrollbar.expect("scrollbar present");
        assert!(
            scrollbar.total <= 5 + 5,
            "scrollback capped at 5 lines + 5 rows: {scrollbar:?}"
        );
        terminal_close(id);
    }

    #[test]
    #[cfg(unix)]
    fn shell_integration_marks_commands_in_bash() {
        if !Path::new("/bin/bash").exists() {
            return;
        }
        let id = terminal_create_with_spec(
            80,
            24,
            TerminalSessionSpec {
                program: Some("/bin/bash".to_string()),
                shell_integration: true,
                ..TerminalSessionSpec::default()
            },
        );
        assert_ne!(id, 0);

        // Wait for the first prompt mark, then run a command.
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut saw_prompt = false;
        while Instant::now() < deadline && !saw_prompt {
            let batch = terminal_events_drain_data(id).expect("live session");
            saw_prompt = batch
                .events
                .iter()
                .any(|event| matches!(event.kind, TerminalEventKind::PromptStart { .. }));
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(saw_prompt, "bash integration emits prompt marks");
        // A subshell keeps the shell alive so the next prompt reports
        // the command's exit code via OSC 133 D.
        assert!(terminal_write(id, "( exit 3 )\n"));

        let deadline = Instant::now() + Duration::from_secs(10);
        let mut exit_code = None;
        while Instant::now() < deadline {
            let batch = terminal_events_drain_data(id).expect("live session");
            for event in batch.events {
                if let TerminalEventKind::CommandFinished {
                    exit_code: code, ..
                } = event.kind
                {
                    exit_code = code;
                }
                if matches!(event.kind, TerminalEventKind::Exited { .. }) {
                    break;
                }
            }
            if exit_code.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        terminal_close(id);
        assert_eq!(exit_code, Some(3), "command exit code from OSC 133 D");
    }

    /// The bash of macOS is 3.2, which cannot mark where output starts.
    #[test]
    #[cfg(unix)]
    fn a_bash_command_has_its_output() {
        if !Path::new("/bin/bash").exists() {
            return;
        }
        let home = std::env::temp_dir().join(format!("lingxia-bash-home-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        // Slow, and set anew each time, as by a prompt tool.
        let profile = "unset HISTCONTROL HISTIGNORE HISTTIMEFORMAT HISTFILESIZE PS0 PS2\n\
                       HISTSIZE=500 PS2='> '\n\
                       PROMPT_COMMAND='seen=$?; hooked=$n; sleep 0.2; PS1=\"~/tools\\n\\$(echo ready)$\"'\n";
        for name in [".bashrc", ".bash_profile"] {
            std::fs::write(home.join(name), profile).unwrap();
        }
        let id = terminal_create_with_spec(
            80,
            24,
            TerminalSessionSpec {
                program: Some("/bin/bash".to_string()),
                shell_integration: true,
                env: vec![("HOME".to_string(), home.display().to_string())],
                ..TerminalSessionSpec::default()
            },
        );
        assert_ne!(id, 0);
        let wait = |what: &str, done: &dyn Fn(&TerminalSnapshot, &[CommandBlock]) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let blocks = terminal_command_blocks_data(id).expect("live session");
                let screen = terminal_snapshot_data(id).expect("live session");
                if done(&screen, &blocks) {
                    return blocks;
                }
                assert!(
                    Instant::now() < deadline,
                    "{what}: {:?} {blocks:?}",
                    screen.lines
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        let shows = |screen: &TerminalSnapshot, prompt: &str| {
            let last = screen
                .lines
                .iter()
                .rev()
                .find(|line| !line.trim().is_empty());
            last.is_some_and(|line| line.trim_end() == prompt)
        };
        let prompt = |after: usize| {
            wait("a prompt", &|screen, blocks| {
                let open = blocks.last().is_some_and(|block| block.end_line.is_none());
                open && blocks.len() > after && shows(screen, "ready$")
            })
        };
        let blocks = prompt(0);
        // Below 4.4 it marks its input.
        let old = blocks
            .last()
            .is_some_and(|block| block.input_line.is_some());
        let mut count = blocks.len();
        for (input, output) in [
            ("echo one\r", "one"),
            ("(echo two; echo three)\r", "two\nthree"),
            ("false | true; echo \"${PIPESTATUS[*]}\"\r", "1 0"),
            ("echo \"a\rb\"\r", "a\nb"),
            ("trap 'echo failed' ERR; false\r", "failed"),
            ("trap - ERR\r", ""),
            ("cat <<EOF\rx\rEOF\r", "x"),
            ("for i in 1 2\rdo echo $i\rdone\r", "1\n2"),
            ("echo l\x0c\r", "l"),
            ("printf abc\r", "abc"),
            ("!!\r", "abc"),
            // Just as wide as the pane with its prompt.
            (&format!("seq 3 #{}\r", "x".repeat(67)), "1\n2\n3"),
        ] {
            assert!(terminal_write(id, input));
            count = prompt(count).len();
            let printed = terminal_command_output(id, None);
            assert_eq!(printed.unwrap_or_default(), output, "{input:?}");
        }
        // Written as soon as the last command ends, so that the kernel echoes it.
        assert!(terminal_write(id, "printf def\r"));
        wait("the end", &|_, blocks| blocks.len() > count);
        assert!(terminal_write(id, "echo early\r"));
        count = prompt(count + 1).len();
        assert_eq!(terminal_command_output(id, None).as_deref(), Some("early"));
        // Ctrl-C at the second line.
        assert!(terminal_write(id, "echo \"x\r"));
        wait("a second line", &|screen, _| shows(screen, ">"));
        assert!(terminal_write(id, "\x03"));
        // Bash from 4.4 on does not take it for a command.
        let blocks = prompt(count);
        if old {
            assert_eq!(terminal_command_output(id, None), None);
        }
        // A bash started from here inherits the prompt, but must not mark its input.
        assert!(terminal_write(
            id,
            "set -a; /bin/bash --norc\recho $((40+2))\rexit\r"
        ));
        count = prompt(blocks.len()).len();
        let printed = terminal_command_output(id, None).expect("its output");
        assert!(printed.contains("\n42\n"), "{printed}");
        // Ctrl-C leaves a status, which neither ends the shell nor is kept from the user's hook.
        assert!(terminal_write(id, "set +a; set -e\r"));
        count = prompt(count).len();
        assert!(terminal_write(id, "\x03"));
        count = prompt(count).len();
        assert!(terminal_write(id, "echo seen $((seen > 0)); set +e\r"));
        count = prompt(count).len();
        assert_eq!(terminal_command_output(id, None).as_deref(), Some("seen 1"));
        // Nothing of ours starts a command timer again after the user's hook.
        if old {
            assert!(terminal_write(id, "n=0; trap 'n=$((n+1))' DEBUG\r"));
            count = prompt(count).len();
            assert!(terminal_write(id, "echo $((n - hooked)); trap - DEBUG\r"));
            prompt(count);
            assert_eq!(terminal_command_output(id, None).as_deref(), Some("1"));
        }
        // The pane is cleared at the prompt.
        assert!(terminal_clear(id));
        let cleared = prompt(0).len();
        assert!(terminal_write(id, "set -x; (exit 3)\r"));
        let blocks = prompt(cleared);
        let block = &blocks[blocks.len() - 2];
        assert_eq!(block.exit_code, Some(3));
        assert_eq!(block.command.as_deref(), Some("set -x; (exit 3)"));
        let printed = terminal_command_output(id, None).expect("its output");
        assert!(printed.starts_with("+ exit 3"), "{printed}");
        // A prompt that cannot be set is left alone, and nothing is said of it.
        assert!(terminal_write(id, "set +x; readonly PS2\r"));
        count = prompt(blocks.len()).len();
        assert!(terminal_write(id, "echo x\r"));
        prompt(count);
        let screen = terminal_snapshot_data(id).expect("live session").lines;
        let complains = screen.iter().any(|line| line.contains("readonly variable"));
        assert!(!complains, "{screen:?}");
        terminal_close(id);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Startup files, history and prompt commands stay the user's under integration.
    #[test]
    #[cfg(unix)]
    fn shell_integration_leaves_the_users_startup_files_alone() {
        let home = std::env::temp_dir().join(format!("lingxia-shell-home-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let write = |name: &str, text: &str| std::fs::write(home.join(name), text).unwrap();
        write(".zshenv", "zenv=1\n");
        write(".zprofile", "zprofile=1\n");
        write(".zshrc", "zrc=1\n");
        write(
            ".bash_profile",
            "bprofile=1\nPROMPT_COMMAND='seen=$?'\nPS1='$ '\n",
        );
        let cases = [
            (
                "/bin/zsh",
                "print -r -- got:$zenv$zprofile$zrc:${ZDOTDIR-none}\n",
                "got:111:none",
            ),
            (
                "/bin/bash",
                "(exit 3)\necho got:$bprofile:$seen\n",
                "got:1:3",
            ),
        ];
        for (shell, input, expected) in cases {
            if !Path::new(shell).exists() {
                continue;
            }
            let plan = shell_integration::plan_for(shell, true).expect("a plan");
            let mut env = plan.env;
            env.push(("HOME".to_string(), home.display().to_string()));
            let id = terminal_create_with_spec(
                80,
                24,
                TerminalSessionSpec {
                    program: Some(shell.to_string()),
                    args: Some(
                        plan.args
                            .unwrap_or_else(|| vec!["-l".to_string(), "-i".to_string()]),
                    ),
                    env,
                    ..TerminalSessionSpec::default()
                },
            );
            assert_ne!(id, 0);
            assert!(terminal_write(id, input));
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut text = String::new();
            while Instant::now() < deadline && !text.contains(expected) {
                std::thread::sleep(Duration::from_millis(25));
                text = terminal_snapshot_data(id).expect("live").lines.join("\n");
            }
            terminal_close(id);
            assert!(text.contains(expected), "{shell}: {text}");
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn matches_keep_their_line_past_the_history_limit() {
        let id = terminal_create(80, 24);
        assert_ne!(id, 0);
        let (first, line) = {
            let session = session(id).unwrap();
            let session = session.lock().unwrap();
            session.vt.feed(&b"filler\r\n".repeat(120_000));
            session.vt.feed(b"needle here\r\n");
            let rows = session.vt.grid_text();
            let row = rows.iter().find(|row| row.text.contains("needle")).unwrap();
            (session.vt.first_line(), row.line)
        };
        assert!(first > 0, "lines left the history");
        let found = terminal_search_data(id, "needle", TerminalSearchMode::Plain, 10).unwrap();
        assert_eq!(found.matches[0].start_line, first + line);
        terminal_close(id);
    }

    #[test]
    #[cfg(unix)]
    fn closing_a_busy_session_holds_up_no_other() {
        let busy = terminal_create_with_spec(
            80,
            24,
            TerminalSessionSpec {
                program: Some("/usr/bin/yes".to_string()),
                notice: Some("a notice".to_string()),
                ..Default::default()
            },
        );
        let other = terminal_create(80, 24);
        assert!(busy != 0 && other != 0);
        std::thread::sleep(Duration::from_millis(200));
        let started = Instant::now();
        terminal_close(busy);
        assert!(terminal_write(other, "x"));
        assert!(started.elapsed() < Duration::from_millis(500));
        terminal_close(other);
    }

    #[test]
    #[cfg(unix)]
    fn clearing_keeps_the_row_being_typed() {
        let id = terminal_create_with_spec(
            40,
            5,
            TerminalSessionSpec {
                program: Some("/bin/sh".to_string()),
                args: Some(vec![
                    "-c".to_string(),
                    "seq 20; printf typed; read x; echo after".to_string(),
                ]),
                ..Default::default()
            },
        );
        assert_ne!(id, 0);
        let rows = || {
            let screen = terminal_snapshot_data(id).unwrap();
            let text = screen.lines.iter().map(|line| line.trim_end().to_string());
            (screen.scrollbar.unwrap().total, text.collect::<Vec<_>>())
        };
        let started = Instant::now();
        while !rows().1.iter().any(|row| row == "typed") {
            assert!(started.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(terminal_scroll_to_end(id, true));
        assert!(terminal_scroll_page(id, false));
        assert!(terminal_clear(id));
        assert_eq!(
            rows(),
            (5, ["typed", "", "", "", ""].map(String::from).to_vec())
        );
        terminal_close(id);
    }

    #[test]
    #[cfg(unix)]
    fn a_reset_keeps_the_program_and_forgets_the_rest() {
        let id = terminal_create_with_spec(
            40,
            5,
            TerminalSessionSpec {
                program: Some("/bin/sh".to_string()),
                args: Some(vec![
                    "-c".to_string(),
                    r"seq 20; printf '\033[31m\033[?1000h\033[?25lbefore'; read x; echo after"
                        .to_string(),
                ]),
                ..Default::default()
            },
        );
        assert_ne!(id, 0);
        let shows = |text: &str| {
            let started = Instant::now();
            while !terminal_read_text(id, false).is_some_and(|view| view.text.contains(text)) {
                assert!(started.elapsed() < Duration::from_secs(10), "{text}");
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        shows("before");
        assert!(terminal_reset(id));
        let screen = terminal_snapshot_data(id).unwrap();
        assert!(!format!("{:?}", terminal_screen_text(id)).contains("before"));
        assert_eq!(screen.scrollbar.unwrap().total, 5);
        assert!(!terminal_exited(id));
        assert!(terminal_write(id, "\r"));
        shows("after");
        terminal_close(id);
    }

    #[test]
    #[cfg(unix)]
    fn a_question_without_echo_is_one_for_a_password() {
        let script = "printf Name; read x; stty -echo; printf Password; read x; stty echo; \
                      printf Done; read x";
        let id = terminal_create_with_spec(
            80,
            24,
            TerminalSessionSpec {
                program: Some("/bin/sh".to_string()),
                args: Some(vec!["-c".to_string(), script.to_string()]),
                ..Default::default()
            },
        );
        assert_ne!(id, 0);
        for (question, secret) in [("Name", false), ("Password", true), ("Done", false)] {
            let started = Instant::now();
            while !terminal_read_text(id, false).is_some_and(|view| view.text.contains(question)) {
                assert!(started.elapsed() < Duration::from_secs(10), "{question}");
                std::thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(terminal_reads_password(id), secret, "{question}");
            assert!(terminal_write(id, "\r"));
        }
        terminal_close(id);
    }

    #[test]
    #[cfg(unix)]
    fn closing_a_session_answers_no_question() {
        let answered = std::env::temp_dir().join(format!("lx-answered-{}", std::process::id()));
        for _ in 0..5 {
            let script = format!(
                "trap '' HUP; printf 'Overwrite? '; read x && touch '{}'",
                answered.display()
            );
            let id = terminal_create_with_spec(
                80,
                24,
                TerminalSessionSpec {
                    program: Some("/bin/sh".to_string()),
                    args: Some(vec!["-c".to_string(), script]),
                    ..Default::default()
                },
            );
            assert_ne!(id, 0);
            let started = Instant::now();
            while !terminal_read_text(id, false)
                .is_some_and(|screen| screen.text.contains("Overwrite"))
            {
                assert!(
                    started.elapsed() < Duration::from_secs(10),
                    "the question is shown"
                );
                std::thread::sleep(Duration::from_millis(20));
            }
            terminal_close(id);
            std::thread::sleep(Duration::from_millis(300));
        }
        let was = std::fs::remove_file(&answered).is_ok();
        assert!(!was, "closing typed Return");
    }

    #[test]
    #[cfg(unix)]
    fn a_notice_comes_before_what_the_program_says() {
        let id = terminal_create_with_spec(
            80,
            24,
            TerminalSessionSpec {
                program: Some("/bin/echo".to_string()),
                args: Some(vec!["program".to_string()]),
                notice: Some("the notice".to_string()),
                ..Default::default()
            },
        );
        assert_ne!(id, 0);
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut text = String::new();
        while Instant::now() < deadline && !text.contains("program") {
            std::thread::sleep(Duration::from_millis(25));
            text = terminal_text_view(id, -1, 50);
        }
        terminal_close(id);
        assert!(text.find("the notice") < text.find("program"), "{text}");
        assert!(text.contains("the notice"), "{text}");
    }

    #[test]
    fn one_write_may_be_larger_than_the_queue() {
        let queue = PtyWriterQueue::default();
        assert!(queue.enqueue(&vec![b'x'; PTY_WRITE_QUEUE_CAPACITY + 1]));
        assert!(!queue.enqueue(b"y"));
    }

    #[test]
    fn typing_returns_to_the_bottom() {
        let id = terminal_create(80, 24);
        assert_ne!(id, 0);
        {
            let session = session(id).unwrap();
            let session = session.lock().unwrap();
            session.vt.feed(&b"line\r\n".repeat(100));
            assert!(session.vt.scroll_viewport_to_line(0));
            assert_eq!(session.vt.scrollbar().unwrap().offset, 0);
        }
        assert!(terminal_write(id, "x"));
        {
            let session = session(id).unwrap();
            let bar = session.lock().unwrap().vt.scrollbar().unwrap();
            assert_eq!(bar.offset + bar.len, bar.total);
        }
        terminal_close(id);
    }

    #[test]
    #[cfg(unix)]
    fn a_running_program_is_named_and_an_idle_shell_is_not() {
        let id = terminal_create_with_spec(
            80,
            24,
            TerminalSessionSpec {
                program: Some("/bin/sh".to_string()),
                args: Some(vec!["-i".to_string()]),
                ..TerminalSessionSpec::default()
            },
        );
        assert_ne!(id, 0);
        let wait_for = |expected: Option<&str>| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while terminal_running_program(id).as_deref() != expected {
                assert!(
                    Instant::now() < deadline,
                    "{:?}",
                    terminal_running_program(id)
                );
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        wait_for(None);
        assert!(terminal_write(id, "sleep 30\r"));
        wait_for(Some("sleep"));
        assert!(terminal_write(id, "\u{3}"));
        wait_for(None);
        terminal_close(id);
    }

    #[test]
    #[cfg(windows)]
    fn a_program_started_a_moment_ago_is_named() {
        let spec = TerminalSessionSpec {
            program: Some("cmd.exe".to_string()),
            ..TerminalSessionSpec::default()
        };
        let id = terminal_create_with_spec(80, 24, spec);
        assert_ne!(id, 0);
        assert!(terminal_write(id, "ping -t 127.0.0.1\r"));
        let pinging = || {
            let _ = terminal_title_state_data(id);
            let rows = session(id).unwrap().lock().unwrap().vt.grid_text();
            rows.iter()
                .filter(|row| row.text.contains("127.0.0.1"))
                .count()
                > 2
        };
        let deadline = Instant::now() + Duration::from_secs(20);
        while !pinging() {
            assert!(Instant::now() < deadline, "ping never answered");
            std::thread::sleep(Duration::from_millis(50));
        }
        // As the tab's title left it just before the program started.
        let looked_up = Some((Instant::now(), None));
        session(id)
            .unwrap()
            .lock()
            .unwrap()
            .foreground
            .set(looked_up);
        let program = terminal_running_program(id);
        terminal_close(id);
        assert!(program.unwrap().to_lowercase().contains("ping"));
    }

    #[test]
    #[cfg(unix)]
    fn focus_changes_reach_only_a_program_that_asked() {
        let id = terminal_create_with_spec(
            80,
            24,
            TerminalSessionSpec {
                program: Some("/bin/sh".to_string()),
                args: Some(vec![
                    "-c".to_string(),
                    "stty raw -echo; printf ready; dd bs=1 count=1 >/dev/null 2>&1; \
                     printf '\\033[?1004hasked'; dd bs=1 count=6 2>/dev/null | od -An -c; sleep 5"
                        .to_string(),
                ]),
                ..TerminalSessionSpec::default()
            },
        );
        assert_ne!(id, 0);
        let wait_for = |expected: &str| {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let text = terminal_snapshot_data(id).expect("live").lines.join("\n");
                if text.contains(expected) {
                    return;
                }
                assert!(Instant::now() < deadline, "no {expected:?} in {text}");
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        wait_for("ready");
        terminal_set_focused(id, true);
        assert!(terminal_write(id, "x"));
        wait_for("asked");
        terminal_set_focused(id, true);
        terminal_set_focused(id, false);
        terminal_set_focused(id, false);
        terminal_set_focused(id, true);
        wait_for("033   [   O 033   [   I");
        terminal_close(id);
    }

    #[test]
    #[cfg(unix)]
    fn session_surfaces_cwd_and_exit_events() {
        let id = terminal_create_with_spec(
            80,
            24,
            TerminalSessionSpec {
                program: Some("/bin/sh".to_string()),
                args: Some(vec![
                    "-c".to_string(),
                    "printf '\\033]7;file:///tmp\\a'; sleep 0.1; exit 7".to_string(),
                ]),
                ..TerminalSessionSpec::default()
            },
        );
        assert_ne!(id, 0);

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut events = Vec::new();
        while Instant::now() < deadline {
            let batch = terminal_events_drain_data(id).expect("live session");
            events.extend(batch.events.into_iter().map(|event| event.kind));
            if events
                .iter()
                .any(|kind| matches!(kind, TerminalEventKind::Exited { .. }))
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        terminal_close(id);

        assert!(
            events.iter().any(|kind| matches!(
                kind,
                TerminalEventKind::Cwd { path } if path == "/tmp"
            )),
            "cwd event surfaced: {events:?}"
        );
        assert!(
            events
                .iter()
                .any(|kind| matches!(kind, TerminalEventKind::Exited { exit_code: Some(7) })),
            "exit event surfaced: {events:?}"
        );
    }

    #[test]
    #[cfg(unix)]
    fn frame_view_exposes_retained_buffers() {
        let id = terminal_create_with_spec(
            20,
            4,
            TerminalSessionSpec {
                program: Some("/bin/sh".to_string()),
                args: Some(vec![
                    "-c".to_string(),
                    "printf 'frame-view'; sleep 30".to_string(),
                ]),
                ..TerminalSessionSpec::default()
            },
        );
        assert_ne!(id, 0);

        // Read the buffers exactly as a host would: through the pointers,
        // before the next frame call invalidates them.
        let read = |view: &TerminalFrameView| -> String {
            let cells = unsafe { std::slice::from_raw_parts(view.cells, view.cells_len) };
            let text = unsafe {
                std::str::from_utf8_unchecked(std::slice::from_raw_parts(view.text, view.text_len))
            };
            cells[..view.cols as usize]
                .iter()
                .map(|cell| {
                    let start = cell.text_offset as usize;
                    &text[start..start + cell.text_len as usize]
                })
                .collect()
        };

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut generation = 0;
        let mut row = String::new();
        while Instant::now() < deadline && !row.contains("frame-view") {
            let view = terminal_frame_view(id, generation).expect("live session");
            if view.changed {
                generation = view.generation;
                assert_eq!(view.cols, 20);
                assert_eq!(view.cells_len, 20 * 4);
                row = read(&view);
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(row.starts_with("frame-view"), "row from pointers: {row:?}");

        // A quiet poll reports no change and hands out no buffers.
        let quiet = terminal_frame_view(id, generation).expect("live session");
        assert!(!quiet.changed);
        assert!(quiet.cells.is_null());
        assert_eq!(quiet.generation, generation);
        assert!(
            !quiet.exited,
            "a quiet poll still answers the lifecycle question"
        );

        // Titles stay off the frame path but remain reachable.
        let titles = terminal_title_state_json(id);
        assert!(titles.contains("processTitle"), "titles: {titles}");

        terminal_close(id);
        assert!(terminal_frame_view(id, generation).is_none());
    }

    #[test]
    #[cfg(unix)]
    fn theme_applies_at_spawn_and_swaps_live() {
        let spawn_theme = TerminalTheme {
            background: "#101112".to_string(),
            red: "#ff0001".to_string(),
            ..TerminalTheme::default()
        };
        let id = terminal_create_with_spec(
            40,
            4,
            TerminalSessionSpec {
                program: Some("/bin/sh".to_string()),
                args: Some(vec![
                    "-c".to_string(),
                    "printf '\\033[31mRED\\033[m'; sleep 30".to_string(),
                ]),
                theme: Some(spawn_theme),
                ..TerminalSessionSpec::default()
            },
        );
        assert_ne!(id, 0);

        let red_cell = |id: u64| -> Option<TerminalCell> {
            let snapshot = terminal_snapshot_data(id)?;
            snapshot.cells.into_iter().find(|cell| cell.text == "R")
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut cell = None;
        while Instant::now() < deadline && cell.is_none() {
            cell = red_cell(id);
            std::thread::sleep(Duration::from_millis(25));
        }
        let cell = cell.expect("colored output rendered");
        assert_eq!(cell.fg.as_deref(), Some("#ff0001"), "spec theme at spawn");
        assert_eq!(
            terminal_snapshot_data(id)
                .unwrap()
                .default_background
                .as_deref(),
            Some("#101112")
        );

        // Live swap: same session, same grid, new colors.
        let updated = terminal_set_theme_all(&TerminalTheme {
            background: "#202122".to_string(),
            red: "#0000ff".to_string(),
            ..TerminalTheme::default()
        })
        .expect("valid theme");
        assert!(updated >= 1, "live sessions repainted");

        let snapshot = terminal_snapshot_data(id).expect("live session");
        let cell = snapshot
            .cells
            .iter()
            .find(|cell| cell.text == "R")
            .expect("text survives a theme swap");
        assert_eq!(cell.fg.as_deref(), Some("#0000ff"));
        assert_eq!(snapshot.default_background.as_deref(), Some("#202122"));

        // An invalid color is rejected before anything is applied.
        let bad = terminal_set_theme(
            id,
            &TerminalTheme {
                red: "nope".to_string(),
                ..TerminalTheme::default()
            },
        );
        assert_eq!(bad.unwrap_err().field, "red");
        assert_eq!(
            terminal_snapshot_data(id)
                .unwrap()
                .cells
                .iter()
                .find(|cell| cell.text == "R")
                .unwrap()
                .fg
                .as_deref(),
            Some("#0000ff"),
            "rejected theme left the session untouched"
        );
        terminal_close(id);
        // The swap above moved the process-wide default; put it back so
        // sessions spawned by other tests keep the built-in palette.
        terminal_set_default_theme(&TerminalTheme::default()).expect("built-in theme");
    }

    #[test]
    #[cfg(unix)]
    fn session_status_reports_progress_and_exit() {
        let id = terminal_create_with_spec(
            80,
            24,
            TerminalSessionSpec {
                program: Some("/bin/sh".to_string()),
                args: Some(vec![
                    "-c".to_string(),
                    // The status has to be observed while the command is
                    // still running, and the poll below samples every 25ms.
                    // A 100ms lifetime lets a loaded runner miss the window
                    // entirely and see an exited session on its first read.
                    "printf '\\033]9;4;1;70\\a\\a'; sleep 2; exit 5".to_string(),
                ]),
                ..TerminalSessionSpec::default()
            },
        );
        assert_ne!(id, 0);

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut running = None;
        while Instant::now() < deadline {
            let status = terminal_status_data(id).expect("live session");
            if status.activity.progress.state == TerminalProgressState::Running {
                running = Some(status);
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let running = running.expect("progress report reaches status");
        assert_eq!(running.activity.progress.percent, Some(70));
        assert_eq!(running.activity.bells, 1);
        assert!(!running.exited);

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut exited = None;
        while Instant::now() < deadline {
            let status = terminal_status_data(id).expect("live session");
            if status.exited {
                exited = Some(status);
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let exited = exited.expect("child exit reaches status");
        assert_eq!(exited.exit_code, Some(5));
        // The event stream still reports the exit after status observed
        // it: reading status must not consume the child's status.
        let events = terminal_events_drain_data(id).expect("live session");
        assert!(
            events.events.iter().any(|event| matches!(
                event.kind,
                TerminalEventKind::Exited { exit_code: Some(5) }
            )),
            "exit event survives a status read: {events:?}"
        );
        terminal_close(id);
    }

    #[test]
    #[cfg(unix)]
    fn restore_state_exports_and_replays_into_a_fresh_shell() {
        let id = terminal_create_with_spec(
            60,
            6,
            TerminalSessionSpec {
                program: Some("/bin/sh".to_string()),
                args: Some(vec![
                    "-c".to_string(),
                    "i=0; while [ $i -lt 20 ]; do echo \"restore-line-$i\"; i=$((i+1)); done; sleep 30".to_string(),
                ]),
                scrollback_limit: Some(100),
                ..TerminalSessionSpec::default()
            },
        );
        assert_ne!(id, 0);

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut state = None;
        while Instant::now() < deadline {
            let exported = terminal_export_restore_state(id, Some("profile-a"), 0);
            if exported.as_ref().is_some_and(|state| {
                state
                    .scrollback
                    .iter()
                    .any(|line| line.contains("restore-line-19"))
            }) {
                state = exported;
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let state = state.expect("export captured all lines");
        terminal_close(id);
        assert_eq!(state.version, TERMINAL_RESTORE_VERSION);
        assert_eq!(state.profile_id.as_deref(), Some("profile-a"));
        assert!(state.cwd.is_some());
        assert_eq!(
            state.scrollback.last().map(|line| line.trim_end()),
            Some("restore-line-19"),
            "the empty rest of the screen is not saved"
        );

        // Replay into a fresh shell; restored content stays searchable.
        let restored_id = terminal_create_with_restore(
            60,
            6,
            TerminalSessionSpec {
                program: Some("/bin/sh".to_string()),
                args: Some(vec!["-c".to_string(), "sleep 30".to_string()]),
                ..TerminalSessionSpec::default()
            },
            &state,
        )
        .expect("restore creates session");
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut marks = (false, false);
        while Instant::now() < deadline {
            let batch = terminal_events_drain_data(restored_id).expect("live session");
            for event in batch.events {
                if let TerminalEventKind::Restored { lines } = event.kind {
                    marks.0 = lines == state.scrollback.len();
                }
            }
            let results = terminal_search_data(
                restored_id,
                "restore-line-19",
                TerminalSearchMode::Plain,
                10,
            );
            if results.as_ref().is_some_and(|r| r.total == 1) {
                marks.1 = true;
            }
            if marks.0 && marks.1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        terminal_close(restored_id);
        assert!(marks.0, "Restored event with replayed line count");
        assert!(marks.1, "restored scrollback searchable in fresh shell");

        // Unknown versions are rejected, not misread.
        let mut future = state.clone();
        future.version = TERMINAL_RESTORE_VERSION + 1;
        assert!(matches!(
            terminal_create_with_restore(60, 6, TerminalSessionSpec::default(), &future),
            Err(TerminalRestoreError::UnknownVersion(_))
        ));
    }

    /// The answer for the first cell showing `text`, once the session shows it.
    #[cfg(unix)]
    fn link_on(id: u64, text: &str) -> Option<TerminalLink> {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            let _ = terminal_title_state_data(id);
            let rows = session(id)?.lock().ok()?.vt.grid_text();
            let cell = rows.iter().find_map(|row| {
                let byte = row.text.find(text)?;
                let index = row.text[..byte].chars().count();
                Some((row.line, row.cells[index].0))
            });
            if let Some((line, col)) = cell {
                let (tx, rx) = mpsc::channel();
                terminal_find_link(
                    id,
                    line,
                    col,
                    Box::new(move |link| {
                        let _ = tx.send(link);
                    }),
                );
                return rx.recv_timeout(Duration::from_secs(5)).expect("an answer");
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("{text} never appeared");
    }

    #[test]
    #[cfg(unix)]
    fn session_links_follow_the_directory_of_their_output() {
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("lx-session-links-{}", std::process::id()));
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("README.md"), "").unwrap();
        std::fs::write(root.join("sub/inner.md"), "").unwrap();
        let id = terminal_create_with_spec(
            80,
            24,
            TerminalSessionSpec {
                cwd: Some(root.clone()),
                program: Some("/bin/sh".to_string()),
                args: Some(vec![
                    "-c".to_string(),
                    "report() { printf '\\033]7;file://localhost%s\\a' \"$PWD\"; }; \
                     report; ls; cd sub; report; ls; echo https://example.com/docs; sleep 30"
                        .to_string(),
                ]),
                ..TerminalSessionSpec::default()
            },
        );
        assert_ne!(id, 0);
        // The last line first: by then the shell has moved on.
        let url = link_on(id, "https://");
        let outer = link_on(id, "README.md");
        let inner = link_on(id, "inner.md");
        terminal_close(id);
        let _ = std::fs::remove_dir_all(&root);

        let file = |path: &str| TerminalLinkTarget::File {
            path: root.join(path),
            extension: Some("md".to_string()),
            line: None,
            column: None,
        };
        assert_eq!(outer.map(|link| link.target), Some(file("README.md")));
        assert_eq!(inner.map(|link| link.target), Some(file("sub/inner.md")));
        assert_eq!(
            url.map(|link| link.target),
            Some(TerminalLinkTarget::Url {
                scheme: "https".to_string(),
                url: "https://example.com/docs".to_string(),
            })
        );
    }

    #[test]
    #[cfg(unix)]
    fn session_search_finds_matches_across_scrollback() {
        let id = terminal_create_with_spec(
            40,
            4,
            TerminalSessionSpec {
                program: Some("/bin/sh".to_string()),
                args: Some(vec![
                    "-c".to_string(),
                    "i=0; while [ $i -lt 30 ]; do echo \"row $i needle here\"; i=$((i+1)); done; sleep 30".to_string(),
                ]),
                scrollback_limit: Some(100),
                ..TerminalSessionSpec::default()
            },
        );
        assert_ne!(id, 0);

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut results = None;
        while Instant::now() < deadline {
            let found = terminal_search_data(id, "needle", TerminalSearchMode::Plain, 100);
            if found.as_ref().is_some_and(|r| r.total >= 30) {
                results = found;
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let results = results.expect("all 30 rows searchable");
        assert_eq!(results.total, 30);
        // Matches span scrollback and screen: first rows scrolled out
        // of the 4-row viewport but stay searchable.
        let lines: Vec<i64> = results.matches.iter().map(|m| m.start_line).collect();
        assert_eq!(lines.first(), Some(&0));
        assert_eq!(lines.last(), Some(&29));
        let regex = terminal_search_data(id, r"row 1\d", TerminalSearchMode::Regex, 100)
            .expect("regex search");
        assert_eq!(regex.total, 10, "rows 10-19: {regex:?}");
        terminal_close(id);
    }

    #[test]
    fn encodes_sgr_and_legacy_mouse_wheel() {
        let at = TerminalWheel {
            col: 4,
            row: 2,
            ..Default::default()
        };
        assert_eq!(encode_mouse_wheel(true, 64, at), b"\x1b[<64;5;3M");
        assert_eq!(
            encode_mouse_wheel(false, 65, at),
            [0x1b, b'[', b'M', 97, 37, 35]
        );
        let with_control = TerminalWheel { ctrl: true, ..at };
        assert_eq!(encode_mouse_wheel(true, 67, with_control), b"\x1b[<83;5;3M");
    }

    #[test]
    fn session_renders_shell_output() {
        let id = terminal_create(80, 24);
        assert_ne!(id, 0);

        assert!(terminal_write(id, "printf 'LINGXIA_TERMINAL_VT_OK\\n'\n"));
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            let snapshot = terminal_snapshot(id);
            if snapshot.contains("LINGXIA_TERMINAL_VT_OK") {
                terminal_close(id);
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }

        let snapshot = terminal_snapshot(id);
        terminal_close(id);
        panic!("terminal snapshot did not contain shell output: {snapshot}");
    }

    #[cfg(windows)]
    #[test]
    fn windows_conpty_preserves_kitty_graphics_apc() {
        let executable = std::env::current_exe().expect("test executable");
        let directory = executable.parent().expect("test executable directory");
        if !directory.join("conpty.dll").is_file() || !directory.join("OpenConsole.exe").is_file() {
            eprintln!("skipping: redistributable ConPTY sidecar is not staged");
            return;
        }
        let script =
            "import os;os.write(1,b'\\x1b_Ga=T,f=32,s=1,v=1,i=91,c=2,r=2,C=1;/wAA/w==\\x1b\\\\')";
        let id = terminal_create_with_spec(
            80,
            24,
            TerminalSessionSpec {
                program: Some("python.exe".to_string()),
                args: Some(vec!["-c".to_string(), script.to_string()]),
                ..TerminalSessionSpec::default()
            },
        );
        assert_ne!(id, 0);

        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            let (_, images) = terminal_render_data(id, 0, 0).expect("render data");
            if !images.placements.is_empty() {
                assert_eq!(images.images.len(), 1);
                terminal_close(id);
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }

        let images = terminal_image_snapshot(id, 0);
        terminal_close(id);
        panic!("redistributable ConPTY did not preserve Kitty APC: {images}");
    }

    #[test]
    fn session_can_start_in_an_explicit_directory() {
        let expected = std::env::temp_dir().canonicalize().unwrap();
        let id = terminal_create_at(80, 24, Some(&expected));
        assert_ne!(id, 0);

        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if terminal_current_directory(id).as_deref() == Some(expected.as_path()) {
                terminal_close(id);
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }

        let actual = terminal_current_directory(id);
        terminal_close(id);
        panic!("terminal cwd mismatch: expected={expected:?} actual={actual:?}");
    }

    #[cfg(windows)]
    #[test]
    fn windows_process_cwd_follows_directory_changes() {
        let root = std::env::temp_dir().join(format!(
            "lingxia-terminal-cwd-{}-{}",
            std::process::id(),
            NEXT_SESSION_ID.load(Ordering::Relaxed)
        ));
        let destination = root.join("destination");
        std::fs::create_dir_all(&destination).unwrap();
        let expected = destination.canonicalize().unwrap();
        let command = format!(
            "Set-Location -LiteralPath '{0}'; [Environment]::CurrentDirectory = '{0}'; Start-Sleep -Seconds 10",
            destination.to_string_lossy().replace('\'', "''")
        );
        let mut child = std::process::Command::new("powershell.exe")
            .args(["-NoLogo", "-NoProfile", "-Command", &command])
            .current_dir(&root)
            .spawn()
            .unwrap();

        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            let actual = process_cwd(child.id()).and_then(|path| path.canonicalize().ok());
            if actual.as_deref() == Some(expected.as_path()) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_dir_all(&root);
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }

        let actual = process_cwd(child.id());
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(&root);
        panic!("process cwd did not follow cd: expected={expected:?} actual={actual:?}");
    }

    #[cfg(windows)]
    #[test]
    fn a_title_outside_the_home_folder_ends_without_a_separator() {
        assert_eq!(
            compact_path_title(Path::new(r"Q:\work\app\")),
            r"Q:\work\app"
        );
        assert_eq!(compact_path_title(Path::new(r"Q:\")), r"Q:\");
    }

    #[cfg(windows)]
    #[test]
    fn windows_terminal_title_tracks_cd() {
        let root = std::env::temp_dir().join(format!(
            "lingxia-terminal-title-{}-{}",
            std::process::id(),
            NEXT_SESSION_ID.load(Ordering::Relaxed)
        ));
        let destination = root.join("destination");
        std::fs::create_dir_all(&destination).unwrap();
        let expected = destination.canonicalize().unwrap();
        let expected_title = compact_path_title(&destination);
        let id = terminal_create_at(80, 24, Some(&root));
        assert_ne!(id, 0);

        std::thread::sleep(Duration::from_millis(250));
        let shell = resolved_shell().path.to_ascii_lowercase();
        let command = if shell.contains("powershell") || shell.contains("pwsh") {
            format!(
                "Set-Location -LiteralPath '{}'\r",
                destination.to_string_lossy().replace('\'', "''")
            )
        } else {
            format!("cd /d \"{}\"\r", destination.display())
        };
        assert!(terminal_write(id, &command));

        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            let snapshot = terminal_snapshot_data(id);
            let cwd = terminal_current_directory(id).and_then(|path| path.canonicalize().ok());
            if cwd.as_deref() == Some(expected.as_path())
                && snapshot
                    .as_ref()
                    .and_then(|snapshot| snapshot.process_title.as_deref())
                    == Some(expected_title.as_str())
            {
                terminal_close(id);
                let _ = std::fs::remove_dir_all(&root);
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }

        let actual_cwd = terminal_current_directory(id);
        let actual_title = terminal_snapshot_data(id).and_then(|snapshot| snapshot.process_title);
        terminal_close(id);
        let _ = std::fs::remove_dir_all(&root);
        panic!(
            "terminal title did not follow cd: expected={expected:?} cwd={actual_cwd:?} title={actual_title:?}"
        );
    }
}
