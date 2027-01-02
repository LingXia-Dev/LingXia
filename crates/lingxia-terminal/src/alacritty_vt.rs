//! Terminal emulation backed by `alacritty_terminal`.
//!
//! `Term` owns the grid/scrollback/mode state and the re-exported `vte`
//! `Processor` owns escape-sequence parsing (including DEC 2026
//! synchronized-output buffering). This module adapts them to the
//! polling snapshot model the platform SDKs consume: `feed` bytes in,
//! `snapshot` a themed cell grid out.
//!
//! `Term` reports cell colors symbolically (named / indexed / rgb);
//! resolution against the host theme happens here at snapshot time so
//! OSC 4/10/11 overrides tracked by the terminal still win.

use std::collections::VecDeque;
use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{ClipboardType, Config, Term, TermDamage, TermMode};
use alacritty_terminal::vte::ansi::{
    Color as AnsiColor, CursorShape, CursorStyle, NamedColor, Processor, Rgb as AnsiRgb,
    StdSyncHandler,
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use unicode_width::UnicodeWidthChar;

use crate::contrast;
use crate::copy_mode::{self, CopyMode, is_in_word};
use crate::inline_file::{self, InlineFile, InlineFiles};
use crate::keyboard::{KeyboardModes, KeyboardRequest};
use crate::kitty::{GraphicsAnchor, KittyGraphics, TerminalImageSnapshot};
use crate::links::{LinkProbe, ProbeChar};
use crate::osc::{OscProgress, OscSemantic, OscTap, PartialNotification, TappedControl, parse_osc};
use crate::places::{Foreground, Place, PlaceLog};
use crate::queries::{self, Request};
use crate::search::SearchRow;
use crate::status::{self, ProgramState, ProgramStatus, ProgramStatuses};

// Attr bits packed into `Cell.attrs` (bit 0 = bold, 1 = italic, 2 =
// underline, 3 = strike, 4 = inverse, 5 = dim/faint, 6 = hidden).
pub const ATTR_BOLD: u8 = 1 << 0;
pub const ATTR_ITALIC: u8 = 1 << 1;
pub const ATTR_UNDERLINE: u8 = 1 << 2;
pub const ATTR_STRIKE: u8 = 1 << 3;
pub const ATTR_INVERSE: u8 = 1 << 4;
pub const ATTR_DIM: u8 = 1 << 5;
/// SGR 8: the cell keeps its styling but renders no text.
pub const ATTR_HIDDEN: u8 = 1 << 6;

const SCROLLBACK_LINES: usize = 10_000;

/// Rows the grid may hold past its limit for a moment. The emulator drops the oldest row without
/// a word, so the limit is enforced here, where the rows dropped can be counted.
const HISTORY_SLACK: usize = 512;

/// Bytes parsed between two such counts, too few to fill the slack with wrapped text.
const HISTORY_CHECK_BYTES: usize = 4096;

/// Makes the emulator abandon the sequence it is in.
const CANCEL: &[u8] = b"\x18";

/// How long part of a synchronized update may keep the screen as it was, as the emulator has it.
const MAX_HOLD: Duration = Duration::from_millis(150);

/// Rows an image may scroll the screen by. The program can claim any number for a tiny picture.
const MAX_IMAGE_SCROLL: u16 = 1024;

/// Combining characters a cell keeps, far more than any script stacks. `alacritty_terminal` sets
/// no limit, so output repeating one would grow a cell without end.
const MAX_COMBINING: usize = 32;
/// Non-ASCII characters printed between two checks of that limit.
const COMBINING_CHECK_CHARS: usize = 8192;

/// Cursor shape names shared with the platform renderers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CursorVisualStyle {
    Bar,
    #[default]
    Block,
    Underline,
    BlockHollow,
}

impl CursorVisualStyle {
    /// The name a renderer branches on, and the one the JSON snapshot carries.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bar => "bar",
            Self::Block => "block",
            Self::Underline => "underline",
            Self::BlockHollow => "block_hollow",
        }
    }
}

/// Default colors resolved against cells at snapshot time.
///
/// Indices 0–15 are the user's ANSI theme; 16–231 form the standard
/// xterm 6×6×6 cube; 232–255 form the 24-step grayscale ramp. OSC
/// palette overrides recorded by the terminal take precedence.
#[derive(Debug, Clone)]
pub struct ThemeColors {
    pub fg: [u8; 3],
    pub bg: [u8; 3],
    pub cursor: [u8; 3],
    pub palette: [[u8; 3]; 256],
}

impl ThemeColors {
    /// Build a 256-color palette from a 16-entry ANSI base.
    pub fn from_ansi16(fg: [u8; 3], bg: [u8; 3], ansi16: [[u8; 3]; 16]) -> Self {
        let mut palette = [[0u8; 3]; 256];
        palette[..16].copy_from_slice(&ansi16);
        let step = |x: u8| -> u8 { if x == 0 { 0 } else { 55 + 40 * x } };
        for (i, color) in palette.iter_mut().enumerate().take(232).skip(16) {
            let idx = (i - 16) as u8;
            *color = [step(idx / 36), step((idx / 6) % 6), step(idx % 6)];
        }
        for (i, color) in palette.iter_mut().enumerate().skip(232) {
            let v = 8u8.saturating_add(((i - 232) as u8).saturating_mul(10));
            *color = [v, v, v];
        }
        Self {
            fg,
            bg,
            cursor: fg,
            palette,
        }
    }
}

// ── Snapshot (renderer's view) ─────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub text: String,
    /// Foreground RGBA (0xRRGGBBAA).
    pub fg: u32,
    /// Background RGBA. Alpha 0 marks the default background so the
    /// renderer can apply pane opacity; explicit SGR backgrounds are
    /// opaque.
    pub bg: u32,
    pub attrs: u8,
    /// Which underline SGR is active; `ATTR_UNDERLINE` stays set for any
    /// of them so renderers that only draw one style keep working.
    pub underline: UnderlineStyle,
    /// SGR 58 underline color as RGBA, when it differs from the text
    /// color.
    pub underline_color: Option<u32>,
    /// Grid columns this cell's text occupies: 1 normally, 2 for a wide
    /// char, more for a joined cluster, and 0 for a continuation column
    /// covered by the cell that precedes it. A row's spans sum to the
    /// column count.
    pub columns: u8,
    pub wide: bool,
    /// OSC 8 hyperlink URI attached to the cell.
    pub hyperlink: Option<String>,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            text: String::new(),
            fg: 0,
            bg: 0,
            attrs: 0,
            underline: UnderlineStyle::None,
            underline_color: None,
            // An untouched grid slot is still one empty column.
            columns: 1,
            wide: false,
            hyperlink: None,
        }
    }
}

/// Underline shape carried by SGR 4:x.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UnderlineStyle {
    #[default]
    None,
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}

impl UnderlineStyle {
    fn from_flags(flags: Flags) -> Self {
        // Order matters: alacritty keeps only one underline flag set,
        // but check the specific shapes before the plain one.
        if flags.contains(Flags::DOUBLE_UNDERLINE) {
            Self::Double
        } else if flags.contains(Flags::UNDERCURL) {
            Self::Curly
        } else if flags.contains(Flags::DOTTED_UNDERLINE) {
            Self::Dotted
        } else if flags.contains(Flags::DASHED_UNDERLINE) {
            Self::Dashed
        } else if flags.contains(Flags::UNDERLINE) {
            Self::Single
        } else {
            Self::None
        }
    }

    /// Stable wire name for the host-facing snapshot.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Single => "single",
            Self::Double => "double",
            Self::Curly => "curly",
            Self::Dotted => "dotted",
            Self::Dashed => "dashed",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cursor {
    pub col: u16,
    pub row: u16,
    pub visible: bool,
    pub style: CursorVisualStyle,
    pub blinking: bool,
    /// RGBA, 0 unless a program set one (OSC 12).
    pub color: u32,
}

#[derive(Debug, Clone, Default)]
pub struct ScreenSnapshot {
    pub cols: u16,
    pub rows: u16,
    pub cells: Vec<Cell>,
    pub cursor: Cursor,
    pub default_fg: u32,
    pub default_bg: u32,
    pub title: Option<String>,
    pub generation: u64,
}

/// One logical line: a shell line as typed, with the rows it wrapped
/// across joined back together.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogicalLine {
    /// Absolute line where it starts (oldest scrollback line = 0).
    pub line: i64,
    /// Grid rows it spans.
    pub rows: u16,
    pub text: String,
}

/// One row on screen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ScreenRow {
    pub text: String,
    /// The column of each UTF-16 unit of the text.
    pub columns: Vec<u16>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenText {
    pub rows: Vec<ScreenRow>,
    /// Below the last row while the user looks at the scrollback.
    pub cursor_row: i32,
    pub cursor_column: u16,
}

/// Read-only text view of a session, the shape an accessibility tree
/// needs: logical lines, where the cursor sits, and what is on screen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextView {
    pub lines: Vec<LogicalLine>,
    /// Absolute line and cell column of the cursor.
    pub cursor_line: i64,
    pub cursor_column: u16,
    /// Absolute lines currently on screen, inclusive.
    pub viewport_first_line: i64,
    pub viewport_last_line: i64,
    /// Scrollback rows plus screen rows.
    pub total_lines: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ViewportScrollbar {
    pub total: u64,
    pub offset: u64,
    pub len: u64,
}

pub type PtyWriteCallback = Arc<dyn Fn(&[u8]) + Send + Sync + 'static>;

// ── Semantic events (host state/recovery view) ─────────────────────────

/// Maximum queued semantic events per session; oldest are dropped and
/// counted so hosts can detect the gap.
const EVENT_QUEUE_CAPACITY: usize = 4096;
/// A program's copy larger than this many bytes is refused: half of it would be worse than none.
const CLIPBOARD_EVENT_LIMIT: usize = 4 * 1024 * 1024;

/// Progress/task state carried by OSC 9;4, unified with command
/// completion into one machine:
/// `idle | running(indeterminate|percent) | paused | succeeded | failed`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TerminalProgressState {
    #[default]
    Idle,
    Running,
    Paused,
    Succeeded,
    Failed,
}

/// The session's current progress state, with a percentage when the
/// source reported one (`Running` without a percent is indeterminate).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalProgress {
    pub state: TerminalProgressState,
    pub percent: Option<u8>,
}

/// Everything a host needs to render tab badges and attention state
/// without inspecting output text: the unified progress machine plus
/// monotonic attention counters.
///
/// Counters never reset, so a host that stores the last values it
/// displayed derives "unread" by comparison — and stays correct across
/// dropped events or a re-attach that missed the event stream.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalActivity {
    pub progress: TerminalProgress,
    /// Exit code of the most recent OSC 133 D mark, when it carried one.
    pub last_exit_code: Option<i32>,
    /// BELs received since session start.
    pub bells: u64,
    /// OSC 9/99/777 notifications received since session start.
    pub notifications: u64,
}

/// A typed semantic event extracted from the terminal byte stream.
///
/// These mirror what the bytes *mean* (cwd change, command boundary,
/// progress, notification…) so hosts never re-parse escape sequences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TerminalEventKind {
    Title {
        title: Option<String>,
    },
    /// OSC 7 working-directory report.
    Cwd {
        path: String,
    },
    Bell,
    /// OSC 9;4 progress update.
    Progress {
        state: TerminalProgressState,
        percent: Option<u8>,
    },
    /// OSC 9/99/777 notification, payload sanitized and capped.
    Notification {
        title: Option<String>,
        body: String,
    },
    /// OSC 7501: what every program in the session now says it is doing.
    ProgramStatus {
        programs: Vec<ProgramStatus>,
    },
    /// OSC 52 clipboard write request, decoded and length-capped.
    ClipboardStore {
        clipboard: String,
        text: String,
    },
    /// OSC 133 marks; `line` is the absolute grid line (scrollback
    /// lines + screen lines counted from the oldest scrollback line).
    PromptStart {
        line: i64,
    },
    InputStart {
        line: i64,
    },
    OutputStart {
        line: i64,
    },
    CommandFinished {
        line: i64,
        exit_code: Option<i32>,
        /// What was typed, from a shell whose integration says so.
        command: Option<String>,
        cwd: Option<String>,
        duration_ms: Option<u64>,
    },
    /// The session's child process exited.
    Exited {
        exit_code: Option<i32>,
    },
    /// Restored scrollback was replayed into this session; `lines` is
    /// the number of replayed lines, which also marks the boundary
    /// between restored content and fresh shell output.
    Restored {
        lines: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TerminalEvent {
    pub seq: u64,
    #[serde(flatten)]
    pub kind: TerminalEventKind,
}

/// Result of draining the semantic event queue.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalEventBatch {
    /// Sequence number the next produced event will carry.
    pub next_seq: u64,
    /// Events dropped because the queue overflowed since the last drain.
    pub dropped: u64,
    pub events: Vec<TerminalEvent>,
}

#[derive(Default)]
struct EventQueue {
    events: VecDeque<TerminalEvent>,
    next_seq: u64,
    dropped: u64,
}

// ── Command blocks (OSC 133) ───────────────────────────────────────────

/// Maximum completed command blocks retained per session.
const MAX_COMMAND_BLOCKS: usize = 512;

/// One shell command's extent in the scrollback, built from OSC 133
/// marks. Lines are absolute grid coordinates (see
/// [`TerminalEventKind`]); blocks without shell integration simply
/// never appear.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandBlock {
    /// Counts the blocks of a session, from 1.
    pub number: u64,
    pub prompt_line: i64,
    pub input_line: Option<i64>,
    pub output_line: Option<i64>,
    pub end_line: Option<i64>,
    pub exit_code: Option<i32>,
    /// What was typed, from a shell whose integration says so.
    pub command: Option<String>,
    /// Where the shell was when the command started.
    pub cwd: Option<String>,
    /// Milliseconds since 1970.
    pub started_at: Option<u64>,
    pub duration_ms: Option<u64>,
    #[serde(skip)]
    running_since: Option<Instant>,
    /// Columns of output on the last row, which the next prompt may share.
    #[serde(skip)]
    end_col: u16,
    /// Lines of the command typed after the first, each at a prompt of its own.
    #[serde(skip)]
    continued: usize,
}

impl CommandBlock {
    fn for_each_line(&mut self, mut moved: impl FnMut(i64) -> i64) {
        self.prompt_line = moved(self.prompt_line);
        for line in [
            &mut self.input_line,
            &mut self.output_line,
            &mut self.end_line,
        ]
        .into_iter()
        .flatten()
        {
            *line = moved(*line);
        }
    }
}

/// Command blocks, by rows numbered from the start of the session.
#[derive(Default)]
struct CommandBlockTracker {
    completed: VecDeque<CommandBlock>,
    current: Option<CommandBlock>,
    started: u64,
}

impl CommandBlockTracker {
    fn record(&mut self, kind: &TerminalEventKind, line: i64) {
        match *kind {
            TerminalEventKind::PromptStart { .. } => {
                let again = self.current.as_ref().is_some_and(|block| {
                    block.prompt_line == line
                        && block.input_line.is_none()
                        && block.output_line.is_none()
                });
                if again {
                    return;
                }
                if let Some(block) = self.current.take() {
                    self.push_completed(block);
                }
                self.started += 1;
                self.current = Some(CommandBlock {
                    number: self.started,
                    prompt_line: line,
                    ..CommandBlock::default()
                });
            }
            TerminalEventKind::InputStart { .. } => {
                self.block_at(line).input_line = Some(line);
            }
            TerminalEventKind::OutputStart { .. } => {
                self.block_at(line).output_line = Some(line);
            }
            TerminalEventKind::CommandFinished {
                exit_code,
                duration_ms,
                ..
            } => {
                // Without an open block there was no command, as before the first prompt.
                let Some(mut block) = self.current.take() else {
                    return;
                };
                block.end_line = Some(line);
                block.exit_code = exit_code;
                block.duration_ms = duration_ms;
                self.push_completed(block);
            }
            _ => {}
        }
    }

    /// The open block, creating a loose one when a mark arrives without
    /// a preceding prompt start (e.g. partial integration).
    fn block_at(&mut self, line: i64) -> &mut CommandBlock {
        self.current.get_or_insert_with(|| {
            self.started += 1;
            CommandBlock {
                number: self.started,
                prompt_line: line,
                ..CommandBlock::default()
            }
        })
    }

    fn push_completed(&mut self, block: CommandBlock) {
        if self.completed.len() >= MAX_COMMAND_BLOCKS {
            self.completed.pop_front();
        }
        self.completed.push_back(block);
    }

    /// The rows of prompts from `rows.start` on whose command has ended, and whether it failed.
    fn ended(&self, rows: std::ops::Range<i64>) -> impl Iterator<Item = (i64, bool)> {
        self.completed
            .iter()
            .rev()
            .take_while(move |block| block.prompt_line >= rows.start)
            .filter(move |block| block.prompt_line < rows.end && block.output_line.is_some())
            .filter_map(|block| Some((block.prompt_line, block.exit_code? != 0)))
    }

    /// The blocks with something left of them, by lines counted from `first`, the oldest row.
    fn blocks(&self, first: i64) -> Vec<CommandBlock> {
        self.completed
            .iter()
            .chain(&self.current)
            .filter(|block| {
                // The end is where the next prompt goes.
                block.prompt_line >= first || block.end_line.is_none_or(|end| end > first)
            })
            .map(|block| {
                let mut block = block.clone();
                block.for_each_line(|line| (line - first).max(0));
                block
            })
            .collect()
    }

    /// Moves every line to where `moved` says it now is.
    fn renumber(&mut self, mut moved: impl FnMut(i64) -> i64) {
        for block in self.completed.iter_mut().chain(&mut self.current) {
            block.for_each_line(&mut moved);
        }
    }

    /// The rows from `row` on are gone.
    fn erase_from(&mut self, row: i64) {
        while self
            .completed
            .back()
            .is_some_and(|block| block.prompt_line >= row)
        {
            self.completed.pop_back();
        }
    }

    /// Forgets which rows are which; the open block starts again at `row`.
    fn restart(&mut self, row: i64) {
        self.completed.clear();
        self.renumber(|_| row);
    }
}

impl EventQueue {
    fn push(&mut self, kind: TerminalEventKind) {
        if self.events.len() >= EVENT_QUEUE_CAPACITY {
            self.events.pop_front();
            self.dropped += 1;
        }
        let seq = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1);
        self.events.push_back(TerminalEvent { seq, kind });
    }

    fn drain(&mut self) -> TerminalEventBatch {
        TerminalEventBatch {
            next_seq: self.next_seq,
            dropped: std::mem::take(&mut self.dropped),
            events: self.events.drain(..).collect(),
        }
    }
}

// ── Event listener ─────────────────────────────────────────────────────

/// Answers the terminal raises mid-`advance`. Some need `Term` state, which is readable only once
/// `advance` returns; the others wait with them, since a program matches answers to its questions
/// by their order.
enum PendingReply {
    Text(String),
    Color(usize, Arc<dyn Fn(AnsiRgb) -> String + Sync + Send>),
    TextAreaSize(Arc<dyn Fn(WindowSize) -> String + Sync + Send>),
}

/// A title is shown on one line; a program may send megabytes.
const MAX_TITLE_BYTES: usize = 4096;
const MAX_TITLE_STACK: usize = 64;

struct Listener {
    write_pty: Option<PtyWriteCallback>,
    title: Mutex<Option<String>>,
    events: Mutex<EventQueue>,
    pending: Sender<PendingReply>,
    /// Attention counters; bells arrive here rather than through the OSC
    /// tap, so both live outside the `VtInner` lock.
    bells: AtomicU64,
    notifications: AtomicU64,
}

/// Newtype so the foreign `EventListener` trait can be implemented for
/// a shared listener handle.
#[derive(Clone)]
struct ListenerHandle(Arc<Listener>);

impl std::ops::Deref for ListenerHandle {
    type Target = Listener;

    fn deref(&self) -> &Listener {
        &self.0
    }
}

impl Listener {
    fn set_title(&self, title: Option<String>) {
        *self.title.lock() = title.clone();
        self.events.lock().push(TerminalEventKind::Title { title });
    }
}

impl EventListener for ListenerHandle {
    fn send_event(&self, event: Event) {
        match event {
            Event::PtyWrite(text) => {
                let _ = self.pending.send(PendingReply::Text(text));
            }
            Event::Title(mut title) => {
                title.truncate(title.floor_char_boundary(MAX_TITLE_BYTES));
                self.set_title(Some(title));
            }
            Event::ResetTitle => self.set_title(None),
            Event::Bell => {
                self.bells.fetch_add(1, Ordering::Relaxed);
                self.events.lock().push(TerminalEventKind::Bell);
            }
            Event::ClipboardStore(clipboard, text) => {
                if text.len() > CLIPBOARD_EVENT_LIMIT {
                    log::warn!("a program's copy of {} bytes was refused", text.len());
                    return;
                }
                let clipboard = match clipboard {
                    ClipboardType::Clipboard => "clipboard",
                    ClipboardType::Selection => "selection",
                }
                .to_string();
                self.events
                    .lock()
                    .push(TerminalEventKind::ClipboardStore { clipboard, text });
            }
            Event::ColorRequest(index, format) => {
                let _ = self.pending.send(PendingReply::Color(index, format));
            }
            Event::TextAreaSizeRequest(format) => {
                let _ = self.pending.send(PendingReply::TextAreaSize(format));
            }
            _ => {}
        }
    }
}

// ── Safe wrapper ───────────────────────────────────────────────────────

pub struct VtScreen {
    inner: Mutex<VtInner>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum HiddenResize {
    None,
    /// Rows moved between screen and history, but kept their order and number.
    Rows,
    /// Text wrapped anew.
    Reflow,
}

struct VtInner {
    term: Term<ListenerHandle>,
    parser: Processor<StdSyncHandler>,
    tap: OscTap,
    graphics: KittyGraphics,
    /// The OSC 99 notification still arriving.
    notification: PartialNotification,
    /// The last command's end was marked, and nothing since.
    command_ended: bool,
    listener: Arc<Listener>,
    replies: Receiver<PendingReply>,
    theme: ThemeColors,
    cell_width_px: u16,
    cell_height_px: u16,
    generation: u64,
    blocks: CommandBlockTracker,
    /// Last working directory reported via OSC 7.
    cwd: Option<std::path::PathBuf>,
    /// Unified progress state: OSC 9;4 when the program reports it,
    /// otherwise inferred from OSC 133 command boundaries.
    progress: TerminalProgress,
    /// The running command reported OSC 9;4, so command boundaries must
    /// not overwrite its state mid-command.
    progress_reported: bool,
    progress_at: Instant,
    progress_changes: u64,
    /// Exit code from the most recent OSC 133 D mark.
    last_exit_code: Option<i32>,
    /// Rows touched since the last frame a renderer consumed.
    damage: DamageSet,
    /// Generation of the last frame handed out, so a renderer that asks
    /// from a different point gets a full redraw instead of a diff
    /// against a frame it never saw.
    last_frame_generation: u64,
    /// Image generation safe to publish outside a DEC 2026 transaction.
    published_image_generation: u64,
    /// Rows kept above the screen.
    history_limit: usize,
    /// Rows above the main screen when last counted.
    history: usize,
    /// Rows that have left the top of the history. Added to a grid line, it gives the row a number
    /// that stays the same for as long as the row exists.
    evicted: i64,
    /// Non-ASCII characters since cells were last checked for `MAX_COMBINING`.
    unchecked_chars: usize,
    /// What a resize did to the main screen while the alternate one was up.
    hidden_resize: HiddenResize,
    places: PlaceLog,
    place: Place,
    foreground: Foreground,
    /// The shell reports its own directory, which beats looking at its process.
    reports_cwd: bool,
    keyboard: KeyboardModes,
    /// The program wants to know when the theme turns light or dark.
    color_scheme_reports: bool,
    /// The program wants each new size in the stream.
    size_reports: bool,
    files: InlineFiles,
    pictures: bool,
    /// Text and background have changed places (DECSCNM).
    reversed: bool,
    /// The three above as they were when the running command started.
    modes_before_command: Option<(KeyboardModes, bool, bool)>,
    statuses: ProgramStatuses,
    /// They changed since events were last drained.
    statuses_changed: bool,
    /// Titles put aside with `CSI 22 t`.
    titles: Vec<Option<String>>,
    /// The grid holds part of a synchronized update, applied to place a control in it.
    mid_update: bool,
    /// When a renderer was first refused a frame because of that.
    held_since: Option<Instant>,
}

// ── Renderer frame (damage-tracked, allocation-free cells) ─────────────

/// Per-screen-row damage bounds, in cell columns.
#[derive(Debug, Clone, Default)]
struct DamageSet {
    /// `(left, right_inclusive)` per row; `left > right` means clean.
    rows: Vec<(u16, u16)>,
    full: bool,
    /// Cursor row of the previous frame, redrawn so the old cursor is
    /// erased even when nothing else on that row changed.
    cursor_row: u16,
}

impl DamageSet {
    fn mark_full(&mut self) {
        self.full = true;
    }

    fn expand(&mut self, row: usize, left: usize, right: usize, rows: usize) {
        if row >= rows {
            return;
        }
        if self.rows.len() < rows {
            self.rows.resize(rows, (u16::MAX, 0));
        }
        let entry = &mut self.rows[row];
        entry.0 = entry.0.min(left.min(u16::MAX as usize) as u16);
        entry.1 = entry.1.max(right.min(u16::MAX as usize) as u16);
    }

    fn is_dirty(&self) -> bool {
        self.full || self.rows.iter().any(|(left, right)| left <= right)
    }

    /// Drain into renderer-facing rows and reset to clean.
    fn take(&mut self, rows: u16, cols: u16) -> (Vec<RowDamage>, bool) {
        let full = self.full || self.rows.len() < rows as usize;
        let damage = if full {
            (0..rows)
                .map(|row| RowDamage {
                    row,
                    start_col: 0,
                    end_col: cols,
                })
                .collect()
        } else {
            self.rows
                .iter()
                .enumerate()
                .filter(|(_, (left, right))| left <= right)
                .map(|(row, (left, right))| RowDamage {
                    row: row as u16,
                    start_col: *left,
                    end_col: right.saturating_add(1).min(cols),
                })
                .collect()
        };
        self.full = false;
        self.rows.clear();
        self.rows.resize(rows as usize, (u16::MAX, 0));
        (damage, full)
    }
}

/// A damaged span of one screen row; `end_col` is exclusive.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowDamage {
    pub row: u16,
    pub start_col: u16,
    pub end_col: u16,
}

/// One cell of a [`TerminalFrame`]: fixed size and allocation-free, so a
/// whole frame is two buffers a renderer can upload directly.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameCell {
    /// Foreground RGBA (0xRRGGBBAA).
    pub fg: u32,
    /// Background RGBA; alpha 0 marks the default background.
    pub bg: u32,
    /// SGR 58 underline color; alpha 0 means "use the foreground".
    pub underline_color: u32,
    /// Byte offset of this cell's cluster in [`TerminalFrame::text`].
    pub text_offset: u32,
    /// Byte length of the cluster; 0 for a blank cell.
    pub text_len: u8,
    /// `ATTR_*` bits.
    pub attrs: u8,
    /// [`UnderlineStyle`] as an index.
    pub underline: u8,
    /// Grid columns covered; 0 marks a continuation column.
    pub columns: u8,
}

/// A renderer-ready frame: the full grid plus the rows that changed
/// since the caller's last frame.
///
/// Cell text lives in one `text` blob addressed by offset/length, so a
/// frame costs two allocations instead of one per cell, and a glyph
/// cache can key directly on the returned `&str`.
#[derive(Debug, Clone, Default)]
pub struct TerminalFrame {
    pub cols: u16,
    pub rows: u16,
    pub generation: u64,
    /// `rows * cols` cells, row-major.
    pub cells: Vec<FrameCell>,
    pub text: String,
    /// Rows to repaint. Covers the whole grid when `full_damage`.
    pub damage: Vec<RowDamage>,
    pub full_damage: bool,
    pub cursor: Cursor,
    pub default_fg: u32,
    pub default_bg: u32,
    pub alternate_screen: bool,
    /// Lines that have left the top of the scrollback. Added to an absolute line (oldest
    /// scrollback line = 0), it numbers that line for good; 0 on the alternate screen.
    pub first_line: i64,
    pub marks: Vec<CommandMark>,
}

/// Goes beside the prompt of a command that has ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandMark {
    pub row: u16,
    /// RGBA: red if the command failed.
    pub color: u32,
}

impl TerminalFrame {
    /// Grid position of the cell at `index`. Cells are row-major, so this is
    /// arithmetic rather than something a cell has to carry.
    pub fn position(&self, index: usize) -> (u16, u16) {
        let cols = usize::from(self.cols).max(1);
        ((index / cols) as u16, (index % cols) as u16)
    }

    /// This frame with what an input method composes in place of the text at the cursor, which goes
    /// after the first `caret` characters. It starts further left if the row would end too soon.
    pub fn composing(&self, text: &str, caret: usize) -> Self {
        let mut frame = self.clone();
        let mut clusters: Vec<(String, u8)> = Vec::new();
        let mut before_caret = 0;
        for (index, ch) in text.chars().filter(|ch| !ch.is_control()).enumerate() {
            let width = ch.width().unwrap_or(0) as u8;
            match clusters.last_mut() {
                Some((cluster, _)) if width == 0 => cluster.push(ch),
                _ => clusters.push((ch.to_string(), width.max(1))),
            }
            if index < caret {
                before_caret += u16::from(width);
            }
        }
        let cols = usize::from(self.cols);
        let row = usize::from(self.cursor.row) * cols;
        let width: usize = clusters.iter().map(|(_, width)| usize::from(*width)).sum();
        // The caret needs a cell too.
        let start = usize::from(self.cursor.col).min(cols.saturating_sub(width + 1));
        if clusters.is_empty() || row + cols > frame.cells.len() {
            return frame;
        }
        // The halves of wide characters that are written over in part.
        let end = (start + width).min(cols);
        if start > 0 && frame.cells[row + start].columns == 0 {
            frame.cells[row + start - 1] = FrameCell {
                columns: 1,
                ..Default::default()
            };
        }
        if end < cols && frame.cells[row + end].columns == 0 {
            frame.cells[row + end] = FrameCell {
                columns: 1,
                ..Default::default()
            };
        }
        let mut col = start;
        for (cluster, width) in clusters {
            if col + usize::from(width) > cols {
                break;
            }
            for part in 0..width {
                frame.cells[row + col + usize::from(part)] = FrameCell {
                    fg: self.default_fg,
                    text_offset: frame.text.len() as u32,
                    text_len: if part == 0 { cluster.len() as u8 } else { 0 },
                    attrs: ATTR_UNDERLINE,
                    underline: UnderlineStyle::Single as u8,
                    columns: if part == 0 { width } else { 0 },
                    ..Default::default()
                };
            }
            frame.text.push_str(&cluster);
            col += usize::from(width);
        }
        frame.cursor.col = (start as u16 + before_caret).min(self.cols.saturating_sub(1));
        frame.cursor.visible = true;
        frame
    }

    /// Cluster text of a cell, empty for blanks and continuation cells.
    pub fn cell_text(&self, cell: &FrameCell) -> &str {
        let start = cell.text_offset as usize;
        let end = start + cell.text_len as usize;
        self.text.get(start..end).unwrap_or("")
    }
}

/// Result of asking a session for the frame after a given generation.
#[derive(Debug, Clone)]
pub enum FrameUpdate {
    /// Nothing changed; the renderer keeps its last frame.
    Unchanged {
        generation: u64,
    },
    Changed(Box<TerminalFrame>),
}

/// A wide character needs two; the emulator panics with less.
pub const MIN_COLUMNS: u16 = 2;

/// Viewport dimensions handed to `Term::new` / `Term::resize`.
struct GridSize {
    columns: usize,
    screen_lines: usize,
}

impl Dimensions for GridSize {
    fn total_lines(&self) -> usize {
        self.screen_lines
    }

    fn screen_lines(&self) -> usize {
        self.screen_lines
    }

    fn columns(&self) -> usize {
        self.columns
    }
}

fn default_theme() -> ThemeColors {
    // Base16-ish defaults; hosts push their real theme via
    // `new_with_options`.
    ThemeColors::from_ansi16(
        [0xff, 0xff, 0xff],
        [0x28, 0x2c, 0x34],
        [
            [0x1d, 0x1f, 0x21],
            [0xcc, 0x66, 0x66],
            [0xb5, 0xbd, 0x68],
            [0xf0, 0xc6, 0x74],
            [0x81, 0xa2, 0xbe],
            [0xb2, 0x94, 0xbb],
            [0x8a, 0xbe, 0xb7],
            [0xc5, 0xc8, 0xc6],
            [0x66, 0x66, 0x66],
            [0xd5, 0x4e, 0x53],
            [0xb9, 0xca, 0x4a],
            [0xe7, 0xc5, 0x47],
            [0x7a, 0xa6, 0xda],
            [0xc3, 0x97, 0xd8],
            [0x70, 0xc0, 0xb1],
            [0xea, 0xea, 0xea],
        ],
    )
}

/// The shape of the cursor when no program sets it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TerminalCursorStyle {
    #[default]
    Block,
    Bar,
    Underline,
}

/// Whether a blinking cursor shows, `since` it last moved, and how long it stays so. After some
/// time without typing it stays lit, so that the machine can rest.
pub fn cursor_blink(since: Duration) -> (bool, Option<Duration>) {
    const PHASE: u64 = 530;
    const PHASES: u64 = 28;
    let since = since.as_millis().min(u128::from(u64::MAX)) as u64;
    let phase = since / PHASE;
    if phase >= PHASES {
        return (true, None);
    }
    let left = Duration::from_millis(PHASE - since % PHASE);
    (phase.is_multiple_of(2), Some(left))
}

/// What a double or a triple click selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalSelectionUnit {
    /// Or a stretch of punctuation. A path or address counts as one word.
    Word,
    Line,
}

fn term_config(history_limit: usize, cursor: TerminalCursorStyle, blinking: bool) -> Config {
    Config {
        scrolling_history: history_limit + HISTORY_SLACK,
        default_cursor_style: CursorStyle {
            shape: match cursor {
                TerminalCursorStyle::Block => CursorShape::Block,
                TerminalCursorStyle::Bar => CursorShape::Beam,
                TerminalCursorStyle::Underline => CursorShape::Underline,
            },
            blinking,
        },
        ..Config::default()
    }
}

impl VtScreen {
    pub fn set_default_cursor(&self, cursor: TerminalCursorStyle, blinking: bool) {
        let mut inner = self.inner.lock();
        let config = term_config(inner.history_limit, cursor, blinking);
        inner.term.set_options(config);
        inner.damage.mark_full();
        inner.generation = inner.generation.wrapping_add(1);
    }

    pub fn new_with_options(
        cols: u16,
        rows: u16,
        theme: Option<&ThemeColors>,
        write_pty: Option<PtyWriteCallback>,
        scrollback_limit: Option<usize>,
    ) -> Self {
        let cols = cols.max(MIN_COLUMNS);
        let rows = rows.max(1);
        let (pending, replies) = channel();
        let listener = Arc::new(Listener {
            write_pty,
            title: Mutex::new(None),
            events: Mutex::new(EventQueue::default()),
            pending,
            bells: AtomicU64::new(0),
            notifications: AtomicU64::new(0),
        });
        let history_limit = scrollback_limit.unwrap_or(SCROLLBACK_LINES);
        let config = term_config(history_limit, TerminalCursorStyle::Block, false);
        let size = GridSize {
            columns: cols as usize,
            screen_lines: rows as usize,
        };
        let term = Term::new(config, &size, ListenerHandle(Arc::clone(&listener)));
        Self {
            inner: Mutex::new(VtInner {
                term,
                parser: Processor::new(),
                tap: OscTap::default(),
                graphics: KittyGraphics::default(),
                notification: PartialNotification::default(),
                command_ended: false,
                listener,
                replies,
                theme: theme.cloned().unwrap_or_else(default_theme),
                cell_width_px: 1,
                cell_height_px: 1,
                generation: 0,
                blocks: CommandBlockTracker::default(),
                cwd: None,
                progress: TerminalProgress::default(),
                progress_reported: false,
                progress_at: Instant::now(),
                progress_changes: 0,
                last_exit_code: None,
                // A renderer that has drawn nothing needs a full frame,
                // even before any output arrives.
                damage: DamageSet {
                    full: true,
                    ..DamageSet::default()
                },
                last_frame_generation: 0,
                published_image_generation: 0,
                history_limit,
                history: 0,
                evicted: 0,
                unchecked_chars: 0,
                hidden_resize: HiddenResize::None,
                places: PlaceLog::default(),
                place: Place::Unknown,
                foreground: Foreground::Local,
                reports_cwd: false,
                keyboard: KeyboardModes::default(),
                color_scheme_reports: false,
                size_reports: false,
                files: InlineFiles::default(),
                pictures: true,
                reversed: false,
                modes_before_command: None,
                statuses: ProgramStatuses::default(),
                statuses_changed: false,
                titles: Vec::new(),
                mid_update: false,
                held_since: None,
            }),
        }
    }

    /// Whether to show pictures or to skip them, which leaves the cursor where it is.
    pub fn set_pictures(&self, pictures: bool) {
        self.inner.lock().pictures = pictures;
    }

    /// Feed bytes from the PTY into the parser.
    ///
    /// The OSC tap runs alongside the parser so semantic sequences the
    /// emulator drops (OSC 7/9/99/133/777) still produce typed events.
    /// Bytes are advanced through each tapped sequence before its semantics
    /// are recorded, giving marks an exact grid position while preserving
    /// the parser's control-string state across PTY reads. DEC 2026 buffering
    /// is briefly drained around tapped controls so their positions observe
    /// all preceding bytes in the synchronized frame.
    pub fn feed(&self, bytes: &[u8]) {
        let mut inner = self.inner.lock();
        let inner = &mut *inner;
        let tapped = inner.tap.feed_controls(bytes);
        let linefeeds = inner.tap.take_linefeeds();
        let mut last = 0;
        for control in tapped {
            let (start, end) = control.span();
            if start < last {
                // The sequence started in an earlier feed call and its
                // bytes were already parsed; only record its semantics.
                inner.answer_pending_replies();
                inner.record_control(control);
                continue;
            }
            inner.advance_grid(&bytes[last..start], &linefeeds, last);
            last = end;
            if let TappedControl::Skipped { first, .. } = control {
                if first {
                    inner.parser.advance(&mut inner.term, CANCEL);
                }
                continue;
            }
            let synchronized = inner.synchronized();
            if synchronized {
                inner.parser.stop_sync(&mut inner.term);
                inner.settle_history();
                inner.mid_update = true;
            }
            if !matches!(&control, TappedControl::Request { request, .. } if request.is_ours_alone())
            {
                inner.advance_grid(&bytes[start..end], &linefeeds, start);
            } else if bytes[start] != 0x1b {
                // An earlier read brought its beginning, which the emulator has.
                inner.parser.advance(&mut inner.term, CANCEL);
            }
            if matches!(control, TappedControl::SyncEnd { .. }) {
                // Shown even if the next update starts in this same read.
                inner.mid_update = false;
                inner.publish_update();
                continue;
            }
            // Before what recording it may answer.
            inner.answer_pending_replies();
            inner.record_control(control);
            if synchronized {
                inner.parser.advance(&mut inner.term, b"\x1b[?2026h");
            }
        }
        inner.advance_grid(&bytes[last..], &linefeeds, last);
        inner.answer_pending_replies();
        if !inner.synchronized() {
            inner.mid_update = false;
            inner.publish_update();
        }
    }

    /// Push an externally-sourced event (e.g. process exit) into the
    /// session's semantic event queue.
    pub fn push_event(&self, kind: TerminalEventKind) {
        self.inner.lock().listener.events.lock().push(kind);
    }

    /// Drain all pending semantic events.
    pub fn drain_events(&self) -> TerminalEventBatch {
        let mut inner = self.inner.lock();
        // Once per drain: a report is a few bytes, and what it makes the host hold may be megabytes.
        if std::mem::take(&mut inner.statuses_changed) {
            let programs = inner.statuses.records();
            inner
                .listener
                .events
                .lock()
                .push(TerminalEventKind::ProgramStatus { programs });
        }
        inner.listener.events.lock().drain()
    }

    /// Completed command blocks plus the open one, oldest first.
    pub fn command_blocks(&self) -> Vec<CommandBlock> {
        let inner = self.inner.lock();
        inner.blocks.blocks(inner.evicted)
    }

    /// The cursor's row on the screen, from zero.
    pub fn cursor_row(&self) -> i32 {
        self.inner.lock().term.grid().cursor.point.line.0
    }

    /// Whether the shell waits for a command. Needs shell integration.
    pub fn at_prompt(&self) -> bool {
        let inner = self.inner.lock();
        let block = inner.blocks.current.as_ref();
        !inner.term.mode().contains(TermMode::ALT_SCREEN)
            && block.is_some_and(|block| block.output_line.is_none())
    }

    /// Puts the prompt of the command before or after the top of the viewport there.
    pub fn scroll_to_command(&self, forward: bool) -> bool {
        let Some(top) = self.scrollbar().map(|bar| bar.offset as i64) else {
            return false;
        };
        let blocks = self.command_blocks();
        let prompts = blocks.iter().map(|block| block.prompt_line);
        let target = if forward {
            prompts.filter(|line| *line > top).min()
        } else {
            prompts.filter(|line| *line < top).max()
        };
        target.is_some_and(|line| self.scroll_viewport_to_line(line))
    }

    /// What the command around `line` printed, or the last command to finish.
    pub fn command_output(&self, line: Option<i64>) -> Option<String> {
        let blocks = self.command_blocks();
        let block = blocks.iter().rev().find(|block| match line {
            Some(line) => block.prompt_line <= line,
            None => block.end_line.is_some(),
        })?;
        let start = block.output_line?;
        let end = match block.end_line {
            Some(end) => (end, block.end_col),
            None => (i64::MAX, u16::MAX),
        };
        let text = self.text_in_range((start, 0), end).replace("\r\n", "\n");
        let text = text.trim_end_matches('\n');
        (!text.is_empty()).then(|| text.to_string())
    }

    /// The title the application set via OSC 0/2, without building a
    /// snapshot.
    pub fn osc_title(&self) -> Option<String> {
        self.inner.lock().listener.title.lock().clone()
    }

    /// The last working directory reported via OSC 7.
    pub fn cwd(&self) -> Option<std::path::PathBuf> {
        self.inner.lock().cwd.clone()
    }

    /// Notes what runs in the foreground, and the shell process's directory for a shell that does
    /// not report its own.
    pub fn note_foreground(
        &self,
        foreground: Foreground,
        shell_cwd: impl FnOnce() -> Option<std::path::PathBuf>,
    ) {
        let mut inner = self.inner.lock();
        let returned = std::mem::replace(&mut inner.foreground, foreground) != Foreground::Local;
        let place = match foreground {
            Foreground::Remote => Place::Elsewhere,
            Foreground::Multiplexer => Place::Unknown,
            // Back from a remote shell, whose reports were not about this machine.
            Foreground::Local if returned || !inner.reports_cwd => {
                shell_cwd().map_or(Place::Unknown, Place::Here)
            }
            Foreground::Local => return,
        };
        inner.observe_place(place, false);
    }

    /// Something all cells' colors depend on has changed.
    pub fn repaint(&self) {
        let mut inner = self.inner.lock();
        inner.damage.mark_full();
        inner.generation = inner.generation.wrapping_add(1);
    }

    /// Replace the palette cell colors resolve against. Cheap by
    /// construction: the grid stores colors symbolically, so a theme
    /// change is a repaint and never a reflow.
    pub fn set_theme(&self, theme: ThemeColors) {
        let mut inner = self.inner.lock();
        let turned = queries::is_dark(inner.theme.bg) != queries::is_dark(theme.bg);
        inner.theme = theme;
        if turned && inner.color_scheme_reports {
            inner.reply(&queries::color_scheme_report(inner.theme.bg));
        }
        // Every resolved color changes, so nothing on screen is reusable.
        inner.damage.mark_full();
        inner.generation = inner.generation.wrapping_add(1);
    }

    /// Current progress and attention counters.
    pub fn activity(&self) -> TerminalActivity {
        let inner = self.inner.lock();
        TerminalActivity {
            progress: inner.progress,
            last_exit_code: inner.last_exit_code,
            bells: inner.listener.bells.load(Ordering::Relaxed),
            notifications: inner.listener.notifications.load(Ordering::Relaxed),
        }
    }

    /// The text around a cell, for finding a link there. `line` is absolute, wherever the viewport
    /// is.
    pub fn link_probe(&self, line: i64, col: u16) -> Option<LinkProbe> {
        /// Rows followed either way: one line of a minified file can fill the scrollback.
        const MAX_ROWS: i64 = 32;

        let inner = self.inner.lock();
        let grid = inner.term.grid();
        let history = grid.history_size() as i64;
        let total_lines = history + grid.screen_lines() as i64;
        if !(0..total_lines).contains(&line) || usize::from(col) >= grid.columns() {
            return None;
        }
        let row_at = |line: i64| &grid[Line((line - history) as i32)];
        let wraps = |line: i64| {
            row_at(line)
                .last()
                .is_some_and(|cell| cell.flags.contains(Flags::WRAPLINE))
        };
        let mut first = line;
        while first > 0 && line - first < MAX_ROWS && wraps(first - 1) {
            first -= 1;
        }
        let mut last = line;
        while last + 1 < total_lines && last - line < MAX_ROWS && wraps(last) {
            last += 1;
        }

        let link = row_at(line)[Column(usize::from(col))].hyperlink();
        let mut text: Vec<ProbeChar> = Vec::new();
        let mut linked: Vec<bool> = Vec::new();
        let mut at = None;
        for row_line in first..=last {
            let row = row_at(row_line);
            let mut occupied = text.len();
            for index in 0..row.len() {
                let cell = &row[Column(index)];
                if cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    continue;
                }
                let width = if cell.flags.contains(Flags::WIDE_CHAR) {
                    2
                } else {
                    1
                };
                let start = index as u16;
                if row_line == line && (start..start + u16::from(width)).contains(&col) {
                    at = Some(text.len());
                }
                let in_link = link.is_some() && cell.hyperlink() == link;
                for ch in
                    std::iter::once(cell.c).chain(cell.zerowidth().into_iter().flatten().copied())
                {
                    text.push(ProbeChar {
                        ch,
                        line: row_line,
                        col: start,
                        width,
                    });
                    linked.push(in_link);
                }
                if cell.c != ' ' || in_link {
                    occupied = text.len();
                }
            }
            if row_line == last {
                text.truncate(occupied);
                linked.truncate(occupied);
            }
        }
        let at = at.filter(|&at| at < text.len())?;
        let declared = link.map(|link| {
            let before = linked[..at]
                .iter()
                .rev()
                .take_while(|linked| **linked)
                .count();
            let after = linked[at..].iter().take_while(|linked| **linked).count();
            (link.uri().to_owned(), at - before..at + after)
        });
        let places = if inner.term.mode().contains(TermMode::ALT_SCREEN) {
            vec![inner.place.clone()]
        } else {
            inner.places.at(inner.evicted + line)
        };
        Some(LinkProbe {
            text,
            at,
            declared,
            places,
        })
    }

    /// Copy the full scrollback + screen text for searching/export.
    ///
    /// Cell columns and wide-char widths are preserved per character so
    /// offsets map back to highlightable cell ranges; absolute lines
    /// count from the oldest scrollback line.
    pub fn grid_text(&self) -> Vec<SearchRow> {
        self.inner.lock().grid_text()
    }

    /// The same of the main screen, also while a program has the alternate one.
    pub fn main_screen_text(&self) -> Vec<SearchRow> {
        let mut inner = self.inner.lock();
        if !inner.term.mode().contains(TermMode::ALT_SCREEN) {
            return inner.grid_text();
        }
        // The main grid cannot be reached behind the alternate one, which a switch back clears.
        let (screen, selection) = (inner.term.grid().clone(), inner.term.selection.take());
        inner.term.swap_alt();
        let rows = inner.grid_text();
        inner.term.swap_alt();
        *inner.term.grid_mut() = screen;
        inner.term.selection = selection;
        rows
    }

    /// Text between two cells, by absolute line and with an exclusive end column. Rows end in
    /// CRLF, except where one wraps into the next.
    pub fn text_in_range(&self, start: (i64, u16), end: (i64, u16)) -> String {
        let inner = self.inner.lock();
        let grid = inner.term.grid();
        let history = grid.history_size() as i64;
        let total_lines = history + grid.screen_lines() as i64;
        let mut text = String::new();
        for line in start.0.max(0)..=end.0.min(total_lines - 1) {
            let row = row_search_text(&grid[Line((line - history) as i32)], line);
            let from = if line == start.0 { start.1 } else { 0 };
            let to = if line == end.0 { end.1 } else { u16::MAX };
            let mut tab_end = 0;
            for (ch, &(col, _)) in row.text.chars().zip(&row.cells) {
                // A tab is kept in its first cell; the blanks up to its stop are not typed text.
                if !(from..to).contains(&col) || (ch == ' ' && col < tab_end) {
                    continue;
                }
                if ch == '\t' {
                    tab_end = (col / 8 + 1) * 8;
                }
                text.push(ch);
            }
            if line != end.0 && !row.wraps {
                text.push_str("\r\n");
            }
        }
        text
    }

    /// The columns from `cols.0` up to `cols.1` of each line, without blanks at the end.
    pub fn text_in_block(&self, lines: (i64, i64), cols: (u16, u16)) -> String {
        let inner = self.inner.lock();
        let grid = inner.term.grid();
        let history = grid.history_size() as i64;
        let last = (history + grid.screen_lines() as i64 - 1).min(lines.1);
        let rows: Vec<String> = (lines.0.max(0)..=last)
            .map(|line| {
                let row = row_search_text(&grid[Line((line - history) as i32)], line);
                let text: String = row
                    .text
                    .chars()
                    .zip(&row.cells)
                    .filter(|(_, (col, _))| (cols.0..cols.1).contains(col))
                    // What follows a tab is blank up to its stop, as it looks.
                    .map(|(ch, _)| if ch == '\t' { ' ' } else { ch })
                    .collect();
                text.trim_end().to_string()
            })
            .collect();
        rows.join("\r\n")
    }

    /// Where the word or line at a cell starts and ends, across the rows it wraps over. Lines are
    /// numbered from the start of the session; the end column is exclusive.
    pub fn unit_at(
        &self,
        line: i64,
        col: u16,
        unit: TerminalSelectionUnit,
    ) -> Option<((i64, u16), (i64, u16))> {
        /// A file without line breaks is one line.
        const MAX_ROWS: i64 = 1000;

        let inner = self.inner.lock();
        let grid = inner.term.grid();
        let cols = grid.columns();
        let first = inner.first_line();
        let history = grid.history_size() as i64;
        let total = history + grid.screen_lines() as i64;
        let row = |index: i64| &grid[Line((index - history) as i32)];
        let wraps = |index: i64| row(index)[Column(cols - 1)].flags.contains(Flags::WRAPLINE);
        let at = line - first;
        if !(0..total).contains(&at) {
            return None;
        }
        let start = (0..at)
            .rev()
            .take(MAX_ROWS as usize)
            .take_while(|&index| wraps(index))
            .last()
            .unwrap_or(at);
        let end = (at..total - 1)
            .take(MAX_ROWS as usize)
            .find(|&index| !wraps(index))
            .unwrap_or(total.min(at + MAX_ROWS) - 1);
        if unit == TerminalSelectionUnit::Line {
            return Some(((first + start, 0), (first + end, cols as u16)));
        }
        // What each cell holds: part of a word, punctuation, or nothing.
        let mut kinds: Vec<Option<bool>> = Vec::with_capacity((end - start + 1) as usize * cols);
        for index in start..=end {
            let row = row(index);
            for col in 0..cols {
                let cell = &row[Column(col)];
                kinds.push(if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                    kinds.last().copied().flatten()
                } else if cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
                    // The character went to the next row.
                    Some(true)
                } else {
                    let ch = cell.c;
                    let word = is_in_word(ch);
                    (!ch.is_whitespace() && ch != '\0').then_some(word)
                });
            }
        }
        let at = (at - start) as usize * cols + usize::from(col).min(cols - 1);
        let kind = kinds[at]?;
        let same = |other: &&Option<bool>| **other == Some(kind);
        let from = at - kinds[..at].iter().rev().take_while(same).count();
        let to = at + kinds[at..].iter().take_while(same).count() - 1;
        let place = |cell: usize| (first + start + (cell / cols) as i64, (cell % cols) as u16);
        let (last_line, last_col) = place(to);
        Some((place(from), (last_line, last_col + 1)))
    }

    /// Starts at the cursor, or at the bottom of what is in view without it.
    pub fn copy_mode(&self) -> CopyMode {
        let inner = self.inner.lock();
        let grid = inner.term.grid();
        let (top, rows) = copy_mode::Text::view(&*inner);
        let cursor = grid.cursor.point;
        let line = inner.first_line() + grid.history_size() as i64 + i64::from(cursor.line.0);
        CopyMode::new(if line < top + rows {
            (line, cursor.column.0 as u16)
        } else {
            (top + rows - 1, 0)
        })
    }

    /// Gives a key to the copy mode and scrolls to where its cursor goes.
    pub fn press_in_copy_mode(
        &self,
        mode: &mut CopyMode,
        key: &str,
    ) -> ControlFlow<copy_mode::Leave> {
        let (flow, first, (top, rows)) = {
            let inner = self.inner.lock();
            let flow = mode.press(key, &*inner);
            let view = copy_mode::Text::view(&*inner);
            (flow, inner.first_line(), view)
        };
        let line = mode.line();
        if line < top {
            self.scroll_viewport_to_line(line - first);
        } else if line >= top + rows {
            self.scroll_viewport_to_line(line - rows + 1 - first);
        }
        flow
    }

    pub fn selected_in_copy_mode(&self, mode: &CopyMode) -> copy_mode::Selected {
        mode.selected(&*self.inner.lock())
    }

    /// The rows on screen, for a screen reader.
    pub fn screen_text(&self) -> ScreenText {
        let inner = self.inner.lock();
        let grid = inner.term.grid();
        let offset = grid.display_offset() as i32;
        let rows = (0..grid.screen_lines() as i32).map(|row| {
            let line = row_search_text(&grid[Line(row - offset)], i64::from(row));
            // The host counts text in UTF-16.
            let columns = line
                .text
                .chars()
                .zip(&line.cells)
                .flat_map(|(ch, &(col, _))| std::iter::repeat_n(col, ch.len_utf16()))
                .collect();
            ScreenRow {
                text: line.text,
                columns,
            }
        });
        let cursor = grid.cursor.point;
        ScreenText {
            rows: rows.collect(),
            cursor_row: cursor.line.0 + offset,
            cursor_column: cursor.column.0.min(u16::MAX as usize) as u16,
        }
    }

    /// Logical lines around `start_line` for an accessibility tree,
    /// with the cursor and the visible range.
    ///
    /// `start_line` defaults to the first visible line; wrapped rows are
    /// joined into the logical line they belong to, so the walk starts
    /// at that line's real beginning. At most `max_lines` logical lines
    /// are returned, which keeps a query off the full scrollback.
    pub fn text_view(&self, start_line: Option<i64>, max_lines: usize) -> TextView {
        let inner = self.inner.lock();
        let grid = inner.term.grid();
        let history = grid.history_size() as i64;
        let screen_lines = grid.screen_lines() as i64;
        let total_lines = history + screen_lines;
        let viewport_first_line = history - grid.display_offset() as i64;
        let row_at = |line: i64| &grid[Line((line - history) as i32)];

        let mut start = start_line
            .unwrap_or(viewport_first_line)
            .clamp(0, total_lines.saturating_sub(1).max(0));
        // Wrapped rows belong to the logical line that started earlier.
        while start > 0
            && row_at(start - 1)
                .last()
                .is_some_and(|cell| cell.flags.contains(Flags::WRAPLINE))
        {
            start -= 1;
        }

        let mut lines: Vec<LogicalLine> = Vec::new();
        let mut line = start;
        while line < total_lines && lines.len() < max_lines {
            let mut logical = LogicalLine {
                line,
                rows: 0,
                text: String::new(),
            };
            loop {
                let row = row_search_text(row_at(line), line);
                logical.text.push_str(&row.text);
                logical.rows += 1;
                line += 1;
                if !row.wraps || line >= total_lines {
                    break;
                }
            }
            lines.push(logical);
        }

        TextView {
            lines,
            cursor_line: history + grid.cursor.point.line.0 as i64,
            cursor_column: grid.cursor.point.column.0.min(u16::MAX as usize) as u16,
            viewport_first_line,
            viewport_last_line: viewport_first_line + screen_lines - 1,
            total_lines,
        }
    }

    pub fn resize(
        &self,
        cols: u16,
        rows: u16,
        cell_width_px: u32,
        cell_height_px: u32,
    ) -> Result<(), String> {
        let cols = cols.max(MIN_COLUMNS);
        let rows = rows.max(1);
        let mut inner = self.inner.lock();
        let grid_changed =
            inner.term.columns() != cols as usize || inner.term.screen_lines() != rows as usize;
        if grid_changed {
            inner.graphics.clear_alternate_screen();
        }
        let pixels = (inner.cell_width_px, inner.cell_height_px);
        let reflowed = inner.term.columns() != cols as usize;
        let hidden = inner.term.mode().contains(TermMode::ALT_SCREEN);
        let mut lines = std::collections::HashMap::new();
        if reflowed && !hidden {
            let (mut places, mut blocks) = inner.take_marks();
            let mut rows = std::collections::HashSet::new();
            let mut note = |row| {
                rows.insert(row);
                row
            };
            places.renumber(&mut note);
            blocks.renumber(&mut note);
            inner.graphics.renumber(&mut note);
            (inner.places, inner.blocks) = (places, blocks);
            lines = inner.lines_above_cursor(rows);
        }
        let cursor = inner.cursor_row_number();
        inner.term.resize(GridSize {
            columns: cols as usize,
            screen_lines: rows as usize,
        });
        if hidden {
            let change = if reflowed {
                HiddenResize::Reflow
            } else {
                HiddenResize::Rows
            };
            inner.hidden_resize = inner.hidden_resize.max(change);
        } else {
            if reflowed {
                let (mut places, mut blocks) = inner.take_marks();
                let starts = inner.rows_above_cursor(lines.values().copied().max().unwrap_or(0));
                let moved = |row| {
                    lines
                        .get(&row)
                        .map_or(row, |&lines| starts[lines.min(starts.len() - 1)])
                };
                places.renumber(moved);
                blocks.renumber(moved);
                (inner.places, inner.blocks) = (places, blocks);
                let below = inner.cursor_row_number() - cursor;
                inner.graphics.renumber(|row| {
                    if row > cursor {
                        row + below
                    } else {
                        moved(row)
                    }
                });
            }
            // Rows were numbered again from the cursor, so none lost at the top matter.
            inner.trim_history();
        }
        inner.cell_width_px = cell_width_px.clamp(1, u16::MAX as u32) as u16;
        inner.cell_height_px = cell_height_px.clamp(1, u16::MAX as u32) as u16;
        if inner.size_reports
            && (grid_changed || pixels != (inner.cell_width_px, inner.cell_height_px))
        {
            inner.report_size();
        }
        if grid_changed {
            inner.published_image_generation = inner.graphics.generation();
        }
        inner.damage.mark_full();
        inner.generation = inner.generation.wrapping_add(1);
        Ok(())
    }

    /// The renderer's view of the grid, diffed against the frame the
    /// caller last drew.
    ///
    /// Returns [`FrameUpdate::Unchanged`] when nothing moved since
    /// `since_generation`, so a polling renderer does no work on a quiet
    /// frame. A `since_generation` other than the last frame handed out
    /// forces a full repaint — a renderer that lost its state, or a new
    /// one attaching, must not receive a diff against a frame it never
    /// saw.
    pub fn frame(&self, since_generation: u64) -> FrameUpdate {
        let mut inner = self.inner.lock();
        let inner = &mut *inner;
        inner.flush_expired_sync();

        if inner.holds_frame() {
            return FrameUpdate::Unchanged {
                generation: inner.generation,
            };
        }

        let resumed = since_generation != inner.last_frame_generation;
        if !resumed && since_generation == inner.generation && !inner.damage.is_dirty() {
            return FrameUpdate::Unchanged {
                generation: inner.generation,
            };
        }
        if resumed {
            inner.damage.mark_full();
        }

        let cols = inner.term.columns().min(u16::MAX as usize) as u16;
        let rows = inner.term.screen_lines().min(u16::MAX as usize) as u16;
        let total = cols as usize * rows as usize;

        let content = inner.term.renderable_content();
        let display_offset = content.display_offset;
        let colors = content.colors;
        let theme = &inner.theme;
        let default_fg = colors[NamedColor::Foreground]
            .map(|rgb| [rgb.r, rgb.g, rgb.b])
            .unwrap_or(theme.fg);
        let default_bg = colors[NamedColor::Background]
            .map(|rgb| [rgb.r, rgb.g, rgb.b])
            .unwrap_or(theme.bg);
        let (default_fg, default_bg) = if inner.reversed {
            (default_bg, default_fg)
        } else {
            (default_fg, default_bg)
        };
        let resolve = resolver(colors, theme);

        // The blob is filled in column order, which is what lets a
        // joined cluster be described by widening the leader's length.
        let mut text = String::with_capacity(total);
        let mut cells = vec![FrameCell::default(); total];
        let mut ordered: Vec<(usize, &alacritty_terminal::term::cell::Cell)> = Vec::new();
        for indexed in content.display_iter {
            let viewport_row = indexed.point.line.0 + display_offset as i32;
            if viewport_row < 0 || viewport_row >= rows as i32 {
                continue;
            }
            let col = indexed.point.column.0;
            if col >= cols as usize {
                continue;
            }
            ordered.push((viewport_row as usize * cols as usize + col, indexed.cell));
        }
        ordered.sort_unstable_by_key(|(index, _)| *index);
        let mut readable = contrast::minimum().map(contrast::Readable::new);
        for (index, cell) in ordered {
            let shown = &mut cells[index];
            *shown = convert_frame_cell(cell, &resolve, default_fg, default_bg, &mut text);
            if let Some(readable) = &mut readable
                && shown.text_len > 0
                && cell.c != '\u{10EEEE}'
                && !contrast::is_drawing(cell.c)
            {
                let color = |packed: u32| [24, 16, 8].map(|shift| (packed >> shift) as u8);
                if shown.attrs & ATTR_INVERSE == 0 {
                    let answer = readable.on(color(shown.fg), color(shown.bg));
                    shown.fg = pack_rgb(answer, 0xFF);
                } else {
                    // The background is what the text is drawn in.
                    let (text, behind) = (color(shown.bg), color(shown.fg));
                    let answer = readable.on(text, behind);
                    if answer != text {
                        shown.bg = pack_rgb(answer, 0xFF);
                    }
                }
            }
        }
        for row in cells.chunks_mut(cols as usize) {
            join_zwj_frame_cells(row, &text);
        }

        let cursor = frame_cursor(
            content.cursor,
            content.mode,
            display_offset,
            rows,
            inner.term.cursor_style().blinking,
            colors[NamedColor::Cursor],
        );
        let marks = if content.mode.contains(TermMode::ALT_SCREEN) {
            Vec::new()
        } else {
            let grid = inner.term.grid();
            let top = inner.evicted + (grid.history_size() - display_offset) as i64;
            let done: [u8; 3] = std::array::from_fn(|index| {
                ((u16::from(default_fg[index]) + 2 * u16::from(default_bg[index])) / 3) as u8
            });
            let failure = resolve(AnsiColor::Named(NamedColor::Red), default_fg);
            inner
                .blocks
                .ended(top..top + i64::from(rows))
                .map(|(line, failed)| CommandMark {
                    row: (line - top) as u16,
                    color: pack_rgb(if failed { failure } else { done }, 0xFF),
                })
                .collect()
        };
        let (damage, full_damage) = inner.damage.take(rows, cols);
        inner.last_frame_generation = inner.generation;

        FrameUpdate::Changed(Box::new(TerminalFrame {
            cols,
            rows,
            generation: inner.generation,
            cells,
            text,
            damage,
            full_damage,
            cursor,
            default_fg: pack_rgb(default_fg, 0xFF),
            default_bg: pack_rgb(default_bg, 0xFF),
            alternate_screen: content.mode.contains(TermMode::ALT_SCREEN),
            first_line: inner.first_line(),
            marks,
        }))
    }

    /// The number of the oldest retained line, counted from the start of the session.
    pub fn first_line(&self) -> i64 {
        self.inner.lock().first_line()
    }

    pub fn snapshot(&self) -> ScreenSnapshot {
        let mut inner = self.inner.lock();
        let inner = &mut *inner;
        inner.flush_expired_sync();

        let cols = inner.term.columns().min(u16::MAX as usize) as u16;
        let rows = inner.term.screen_lines().min(u16::MAX as usize) as u16;
        let total = cols as usize * rows as usize;

        let content = inner.term.renderable_content();
        let display_offset = content.display_offset;
        let colors = content.colors;
        let theme = &inner.theme;

        let default_fg = colors[NamedColor::Foreground]
            .map(|rgb| [rgb.r, rgb.g, rgb.b])
            .unwrap_or(theme.fg);
        let default_bg = colors[NamedColor::Background]
            .map(|rgb| [rgb.r, rgb.g, rgb.b])
            .unwrap_or(theme.bg);
        let (default_fg, default_bg) = if inner.reversed {
            (default_bg, default_fg)
        } else {
            (default_fg, default_bg)
        };

        let resolve = |color: AnsiColor, base: [u8; 3]| -> [u8; 3] {
            match color {
                AnsiColor::Spec(rgb) => [rgb.r, rgb.g, rgb.b],
                AnsiColor::Indexed(index) => colors[index as usize]
                    .map(|rgb| [rgb.r, rgb.g, rgb.b])
                    .unwrap_or(theme.palette[index as usize]),
                AnsiColor::Named(named) => {
                    let index = named as usize;
                    if index < 256 {
                        colors[index]
                            .map(|rgb| [rgb.r, rgb.g, rgb.b])
                            .unwrap_or(theme.palette[index])
                    } else {
                        base
                    }
                }
            }
        };

        let mut cells = vec![Cell::default(); total];
        for indexed in content.display_iter {
            let viewport_row = indexed.point.line.0 + display_offset as i32;
            if viewport_row < 0 || viewport_row >= rows as i32 {
                continue;
            }
            let col = indexed.point.column.0;
            if col >= cols as usize {
                continue;
            }
            cells[viewport_row as usize * cols as usize + col] = Cell {
                hyperlink: indexed.cell.hyperlink().map(|link| link.uri().to_owned()),
                ..convert_cell(indexed.cell, &resolve, default_fg, default_bg)
            };
        }
        for row in cells.chunks_mut(cols as usize) {
            join_zwj_clusters(row);
        }

        let cursor = frame_cursor(
            content.cursor,
            content.mode,
            display_offset,
            rows,
            inner.term.cursor_style().blinking,
            colors[NamedColor::Cursor],
        );

        ScreenSnapshot {
            cols,
            rows,
            cells,
            cursor,
            default_fg: pack_rgb(default_fg, 0xFF),
            default_bg: pack_rgb(default_bg, 0xFF),
            title: inner.listener.title.lock().clone(),
            generation: inner.generation,
        }
    }

    /// Returns `true` when at least one mouse-tracking mode is set.
    /// Host-view mouse handlers gate mouse reporting on this so wheel /
    /// click / move don't leak escape sequences into shells that
    /// didn't ask for them.
    pub fn mouse_tracking_active(&self) -> bool {
        self.mode_active(TermMode::MOUSE_MODE)
    }

    /// Whether movement is reported: with a button held (1002, 1003), or without one (1003).
    pub fn reports_mouse_motion(&self, button_held: bool) -> bool {
        self.mode_active(if button_held {
            TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION
        } else {
            TermMode::MOUSE_MOTION
        })
    }

    /// SGR (1006) mouse format is the extended coord encoding.
    pub fn is_sgr_mouse(&self) -> bool {
        self.mode_active(TermMode::SGR_MOUSE)
    }

    /// Alt-screen scroll (1007): mouse wheel in alt-screen apps is
    /// translated to arrow keys. Apps like less / vim opt in.
    pub fn is_alt_scroll(&self) -> bool {
        self.mode_active(TermMode::ALTERNATE_SCROLL)
    }

    /// Focus reporting (1004): the program is told when the user comes and goes.
    pub fn is_focus_reporting(&self) -> bool {
        self.mode_active(TermMode::FOCUS_IN_OUT)
    }

    /// The program status to show where there is room for one, and a number that changes with them.
    pub fn program_status(&self) -> (Option<ProgramStatus>, u64) {
        let inner = self.inner.lock();
        let (progress, changes) = inner.reported_progress();
        (
            inner.statuses.most_urgent().or(progress),
            inner.statuses.generation() + changes,
        )
    }

    pub fn program_statuses(&self) -> Vec<ProgramStatus> {
        self.inner.lock().statuses.records()
    }

    /// The user has seen the session: what is finished needs no showing any more.
    pub fn acknowledge_statuses(&self) {
        self.inner
            .lock()
            .update_statuses(ProgramStatuses::acknowledge);
    }

    /// Bells and notifications so far.
    pub fn attention(&self) -> u64 {
        let inner = self.inner.lock();
        inner.listener.bells.load(Ordering::Relaxed)
            + inner.listener.notifications.load(Ordering::Relaxed)
    }

    /// The kitty keyboard modes in use, 0 for none.
    pub fn keyboard_flags(&self) -> u8 {
        let inner = self.inner.lock();
        inner
            .keyboard
            .in_use(inner.term.mode().contains(TermMode::ALT_SCREEN))
    }

    /// Bracketed-paste mode (2004): paste payloads should be wrapped
    /// in `ESC[200~ … ESC[201~`.
    pub fn is_bracketed_paste(&self) -> bool {
        self.mode_active(TermMode::BRACKETED_PASTE)
    }

    /// DECCKM (mode 1): arrow keys must use the application-cursor
    /// encoding (`ESC O A/B/C/D`).
    pub fn is_decckm(&self) -> bool {
        self.mode_active(TermMode::APP_CURSOR)
    }

    /// Returns `true` while the alternate screen buffer is active.
    pub fn is_alternate_screen(&self) -> bool {
        self.mode_active(TermMode::ALT_SCREEN)
    }

    fn mode_active(&self, mode: TermMode) -> bool {
        self.inner.lock().term.mode().intersects(mode)
    }

    /// Current viewport position in the full scrollable row space,
    /// offset measured from the top.
    pub fn scrollbar(&self) -> Option<ViewportScrollbar> {
        let inner = self.inner.lock();
        let grid = inner.term.grid();
        let total = grid.total_lines() as u64;
        let len = grid.screen_lines() as u64;
        let offset = total
            .saturating_sub(len)
            .saturating_sub(grid.display_offset() as u64);
        Some(ViewportScrollbar { total, offset, len })
    }

    /// Scroll the visible viewport by terminal rows. Negative is up;
    /// positive is down. Returns `true` when a scroll was applied.
    pub fn scroll_viewport_delta(&self, delta_rows: isize) -> bool {
        if delta_rows == 0 {
            return false;
        }
        let mut inner = self.inner.lock();
        // Scroll::Delta counts toward history (up); our callers pass
        // negative-up deltas.
        let delta =
            i32::try_from(-delta_rows).unwrap_or(if delta_rows < 0 { i32::MAX } else { i32::MIN });
        inner.term.scroll_display(Scroll::Delta(delta));
        // The viewport moved over the grid: every row shows new content.
        inner.damage.mark_full();
        inner.generation = inner.generation.wrapping_add(1);
        true
    }

    /// Put an absolute retained line at the top of the viewport.
    pub fn scroll_viewport_to_line(&self, line: i64) -> bool {
        let mut inner = self.inner.lock();
        let grid = inner.term.grid();
        let max_top = grid.total_lines().saturating_sub(grid.screen_lines()) as i64;
        let target = line.clamp(0, max_top);
        let current = max_top.saturating_sub(grid.display_offset() as i64);
        if target == current {
            return false;
        }
        let delta_rows = target.saturating_sub(current);
        let delta =
            i32::try_from(-delta_rows).unwrap_or(if delta_rows < 0 { i32::MAX } else { i32::MIN });
        inner.term.scroll_display(Scroll::Delta(delta));
        inner.damage.mark_full();
        inner.generation = inner.generation.wrapping_add(1);
        true
    }

    pub fn image_generation(&self) -> u64 {
        self.inner.lock().published_image_generation
    }

    pub fn image_snapshot(&self, since_generation: u64) -> TerminalImageSnapshot {
        let inner = self.inner.lock();
        if since_generation == inner.published_image_generation
            || inner.graphics.generation() != inner.published_image_generation
        {
            TerminalImageSnapshot {
                changed: false,
                generation: since_generation,
                ..TerminalImageSnapshot::default()
            }
        } else {
            // Only expose graphics that crossed the same published VT
            // boundary as the paired frame. Comparing against the live
            // graphics generation here can incorrectly report `unchanged`
            // when the host already stored the pre-update generation.
            inner
                .graphics
                .snapshot(inner.published_image_generation.wrapping_sub(1))
        }
    }
}

impl copy_mode::Text for VtInner {
    fn lines(&self) -> (i64, i64) {
        let first = self.first_line();
        (first, first + self.term.grid().total_lines() as i64 - 1)
    }

    fn view(&self) -> (i64, i64) {
        let grid = self.term.grid();
        let above = grid.history_size().saturating_sub(grid.display_offset());
        (self.first_line() + above as i64, grid.screen_lines() as i64)
    }

    fn cells(&self, line: i64) -> Vec<Option<char>> {
        let grid = self.term.grid();
        let line = line - self.first_line() - grid.history_size() as i64;
        let row = &grid[Line(line as i32)];
        (0..grid.columns())
            .map(|column| {
                let cell = &row[Column(column)];
                (!cell.flags.contains(Flags::WIDE_CHAR_SPACER)).then_some(cell.c)
            })
            .collect()
    }
}

impl VtInner {
    fn grid_text(&self) -> Vec<SearchRow> {
        let grid = self.term.grid();
        let history = grid.history_size() as i64;
        let screen_lines = grid.screen_lines() as i64;
        let mut rows = Vec::with_capacity((history + screen_lines).max(0) as usize);
        for offset in -history..screen_lines {
            rows.push(row_search_text(
                &grid[Line(offset as i32)],
                history + offset,
            ));
        }
        rows
    }

    fn advance_grid(&mut self, bytes: &[u8], linefeeds: &[usize], offset: usize) {
        let mut start = 0;
        // In order, and looked up rather than walked: output may be a control and a line feed by turns.
        let from = linefeeds.partition_point(|index| *index < offset);
        let to = linefeeds.partition_point(|index| *index < offset + bytes.len());
        for index in linefeeds[from..to].iter().map(|index| index - offset) {
            self.advance_counted(&bytes[start..index]);
            let at_bottom = self.term.mode().intersects(TermMode::ALT_SCREEN)
                && self.term.grid().cursor.point.line.0
                    >= self.term.screen_lines().saturating_sub(1) as i32;
            self.advance_counted(&bytes[index..=index]);
            if at_bottom {
                self.graphics.scroll_alternate_screen(1);
            }
            start = index + 1;
        }
        self.advance_counted(&bytes[start..]);
    }

    fn advance_counted(&mut self, bytes: &[u8]) {
        for piece in bytes.chunks(HISTORY_CHECK_BYTES) {
            self.parser.advance(&mut self.term, piece);
            self.settle_history();
            self.unchecked_chars += piece.iter().filter(|byte| **byte >= 0xc0).count();
            if self.unchecked_chars >= COMBINING_CHECK_CHARS {
                self.unchecked_chars = 0;
                self.trim_combining();
            }
        }
    }

    fn trim_combining(&mut self) {
        let (rows, cols) = (self.term.screen_lines(), self.term.columns());
        let grid = self.term.grid_mut();
        for row in 0..rows {
            for col in 0..cols {
                let cell = &mut grid[Line(row as i32)][Column(col)];
                let Some(marks) = cell
                    .zerowidth()
                    .filter(|marks| marks.len() > MAX_COMBINING)
                    .map(|marks| marks[..MAX_COMBINING].to_vec())
                else {
                    continue;
                };
                let (underline, link) = (cell.underline_color(), cell.hyperlink());
                cell.extra = None;
                for mark in marks {
                    cell.push_zerowidth(mark);
                }
                cell.set_underline_color(underline);
                cell.set_hyperlink(link);
            }
        }
    }

    /// Enforces the history limit and accounts for the rows that left.
    fn settle_history(&mut self) {
        // The alternate screen has no history, and the main one is out of reach behind it.
        if self.term.mode().contains(TermMode::ALT_SCREEN) {
            return;
        }
        let size = self.term.grid().history_size();
        match std::mem::replace(&mut self.hidden_resize, HiddenResize::None) {
            HiddenResize::None => {
                if size < self.history {
                    // Erased (`clear`), which moves the rest up by as much.
                    self.evicted += (self.history - size) as i64;
                    self.places.forget_before(self.evicted);
                }
            }
            HiddenResize::Rows => {}
            HiddenResize::Reflow => self.restart_marks(),
        }
        if self.trim_history() {
            self.restart_marks();
        }
    }

    /// Cuts the main screen's history to its limit. Returns whether it was so far over that rows
    /// may have left uncounted.
    fn trim_history(&mut self) -> bool {
        let size = self.term.grid().history_size();
        let full = self.history_limit + HISTORY_SLACK;
        if size > self.history_limit {
            let grid = self.term.grid_mut();
            grid.update_history(self.history_limit);
            grid.update_history(full);
            self.evicted += (size - self.history_limit) as i64;
            self.places.forget_before(self.evicted);
        }
        self.history = size.min(self.history_limit);
        size >= full
    }

    fn first_line(&self) -> i64 {
        if self.term.mode().contains(TermMode::ALT_SCREEN) {
            0
        } else {
            self.evicted
        }
    }

    /// The number of the main-screen row the cursor is on.
    fn cursor_row_number(&self) -> i64 {
        let grid = self.term.grid();
        self.evicted + grid.history_size() as i64 + i64::from(grid.cursor.point.line.0)
    }

    fn restart_marks(&mut self) {
        // Nobody knows where they belong now.
        self.graphics.clear_physical_placements();
        let line = self.cursor_row_number();
        self.places.restart(line);
        self.blocks.restart(line);
    }

    fn take_marks(&mut self) -> (PlaceLog, CommandBlockTracker) {
        (
            std::mem::take(&mut self.places),
            std::mem::take(&mut self.blocks),
        )
    }

    fn erase_marks_from(&mut self, row: i64) {
        self.places.erase_from(row);
        self.blocks.erase_from(row);
    }

    fn observe_place(&mut self, place: Place, at_prompt: bool) {
        self.place = place.clone();
        if !self.term.mode().contains(TermMode::ALT_SCREEN) {
            let line = self.cursor_row_number();
            self.places.observe(line, place, at_prompt);
        }
    }

    /// For each of `rows`, how many rows from it up to the cursor's end their text. Unlike the
    /// number of rows, this survives a change of width. Rows already gone are left out: they stay
    /// before everything else.
    fn lines_above_cursor(
        &self,
        rows: std::collections::HashSet<i64>,
    ) -> std::collections::HashMap<i64, usize> {
        let mut lines = std::collections::HashMap::new();
        let Some(first) = rows.iter().copied().filter(|&row| row > self.evicted).min() else {
            return lines;
        };
        let cursor = self.cursor_row_number();
        let mut count = 0;
        for row in (first..cursor).rev() {
            count += usize::from(!self.row_wraps(row));
            if rows.contains(&row) {
                lines.insert(row, count);
            }
        }
        lines.extend(
            rows.into_iter()
                .filter(|&row| row >= cursor)
                .map(|row| (row, 0)),
        );
        lines
    }

    /// The first row of the cursor's text, of the text before that, and so on up to `most` before.
    fn rows_above_cursor(&self, most: usize) -> Vec<i64> {
        let mut starts = Vec::new();
        let mut row = self.cursor_row_number();
        while row > self.evicted && starts.len() < most {
            if !self.row_wraps(row - 1) {
                starts.push(row);
            }
            row -= 1;
        }
        while row > self.evicted && self.row_wraps(row - 1) {
            row -= 1;
        }
        starts.push(row);
        starts
    }

    fn row_wraps(&self, row: i64) -> bool {
        let grid = self.term.grid();
        let line = row - self.evicted - grid.history_size() as i64;
        grid[Line(line as i32)]
            .last()
            .is_some_and(|cell| cell.flags.contains(Flags::WRAPLINE))
    }

    fn count_input(&mut self, continued: bool) {
        if !self.term.mode().contains(TermMode::ALT_SCREEN)
            && let Some(block) = &mut self.blocks.current
        {
            block.continued = if continued { block.continued + 1 } else { 0 };
        }
    }

    /// For a shell that says only at its end what a command was, and not where its output started:
    /// that is below the line with the last input.
    fn find_output(&mut self, command: &str) {
        if self.term.mode().contains(TermMode::ALT_SCREEN) {
            return;
        }
        let Some(block) = &self.blocks.current else {
            return;
        };
        if block.output_line.is_some() {
            return;
        }
        // A command recalled from the history shows all its lines after one prompt.
        let output_line = block
            .input_line
            .filter(|_| command.lines().count() <= block.continued + 1)
            .filter(|&input| input >= self.evicted)
            .and_then(|input| self.end_of_input(input, command));
        if let Some(block) = &mut self.blocks.current {
            block.output_line = output_line;
            block.command = Some(command.to_string());
        }
    }

    /// The row below the command typed on the line with row `input`.
    fn end_of_input(&self, input: i64, command: &str) -> Option<i64> {
        // Rows that wrap lose the blanks at their end.
        let squash = |text: &str| -> String {
            let chars = text.chars().filter(|ch| !ch.is_whitespace());
            chars.collect()
        };
        let typed = squash(command.lines().last()?);
        let grid = self.term.grid();
        let first = self.evicted + grid.history_size() as i64;
        let end = self.cursor_row_number();
        // A line from `start` up to where it ends, or ends in the command.
        let line_from = |start: i64| {
            let mut text = String::new();
            for row in start..end {
                let cells = row_search_text(&grid[Line((row - first) as i32)], row);
                text.push_str(&squash(&cells.text));
                // Readline wraps a row that is just full, and output follows on the next.
                let ends = text.ends_with(&typed);
                if ends || !cells.wraps {
                    return Some((row + 1, ends, text.len() == typed.len()));
                }
            }
            None
        };
        let (below, ends, _) = line_from(input)?;
        if !ends && below > input + 1 {
            // The history has this line in other words, so the last row may be output.
            return None;
        }
        // With `!!` and the like bash first prints the command it found.
        match line_from(below) {
            Some((printed, true, true)) if !ends => Some(printed),
            _ => Some(below),
        }
    }

    fn record_control(&mut self, control: TappedControl) {
        match control {
            TappedControl::Osc(osc) => self.record_osc(&osc.body),
            TappedControl::KittyGraphics { .. } | TappedControl::Sixel { .. } if !self.pictures => {
            }
            TappedControl::KittyGraphics { body, .. } => self.record_kitty_graphics(&body),
            TappedControl::Sixel { body, .. } => {
                let (anchor, cell) = self.graphics_place();
                if let Some((_, rows)) = self.graphics.show_sixel(&body, anchor, cell) {
                    // As on a VT340: in the last row of the picture, below where it starts.
                    self.move_past_picture(rows - 1, 0);
                }
            }
            TappedControl::ClearScreen {
                mode, erased_lines, ..
            } => {
                let cursor = self.term.grid().cursor.point;
                if mode == 2
                    || (mode == 0 && cursor.line.0 == 0 && cursor.column.0 == 0)
                    || (mode == 3 && erased_lines >= self.term.screen_lines())
                {
                    self.graphics.clear_physical_placements();
                }
                if !self.term.mode().contains(TermMode::ALT_SCREEN) {
                    let line = self.cursor_row_number();
                    match mode {
                        0 => self.erase_marks_from(line + i64::from(cursor.column.0 > 0)),
                        // What was on the screen is in the history now.
                        2 => self.erase_marks_from(line - i64::from(cursor.line.0)),
                        _ => {}
                    }
                }
            }
            TappedControl::Reset { .. } => {
                self.graphics.clear();
                self.titles.clear();
                self.restart_marks();
                self.keyboard = KeyboardModes::default();
                self.color_scheme_reports = false;
                self.size_reports = false;
                self.reversed = false;
                self.update_statuses(ProgramStatuses::clear);
            }
            TappedControl::Keyboard { request, .. } => {
                let alternate = self.term.mode().contains(TermMode::ALT_SCREEN);
                self.keyboard.apply(request, alternate);
                if request == KeyboardRequest::Query {
                    let flags = self.keyboard.flags(alternate);
                    self.reply(&format!("\x1b[?{flags}u"));
                }
            }
            TappedControl::Request { request, .. } => self.answer(request),
            // `feed` deals with these.
            TappedControl::SyncEnd { .. } | TappedControl::Skipped { .. } => {}
        }
    }

    fn reply(&self, text: &str) {
        if let Some(write_pty) = &self.listener.write_pty {
            write_pty(text.as_bytes());
        }
    }

    fn report_size(&self) {
        let (rows, cols) = (self.term.screen_lines(), self.term.columns());
        self.reply(&format!(
            "\x1b[48;{rows};{cols};{};{}t",
            rows * usize::from(self.cell_height_px),
            cols * usize::from(self.cell_width_px),
        ));
    }

    fn set_mode(&mut self, mode: u16, on: bool) {
        match mode {
            queries::COLOR_SCHEME_REPORTS => self.color_scheme_reports = on,
            queries::SIZE_REPORTS => {
                self.size_reports = on;
                if on {
                    self.report_size();
                }
            }
            queries::REVERSE_SCREEN => {
                if self.reversed != on {
                    self.reversed = on;
                    self.damage.mark_full();
                    self.generation = self.generation.wrapping_add(1);
                }
            }
            queries::SAVED_CURSOR => self.advance_counted(if on { b"\x1b7" } else { b"\x1b8" }),
            _ => {
                if self.term.mode().contains(TermMode::ALT_SCREEN) == on {
                    return;
                }
                // Unlike 1049, these leave the cursor where it is.
                let point = self.term.grid().cursor.point;
                let switch = format!(
                    "\x1b[?1049{}\x1b[{};{}H",
                    if on { 'h' } else { 'l' },
                    point.line.0 + 1,
                    point.column.0 + 1
                );
                self.advance_counted(switch.as_bytes());
            }
        }
    }

    fn answer(&mut self, request: Request) {
        match request {
            // A VT220 with Sixel pictures, colors and a clipboard to write to.
            Request::Attributes => self.reply("\x1b[?62;4;22;52c"),
            Request::PictureLimits(1) => self.reply("\x1b[?1;0;1024S"),
            Request::PictureLimits(_) => self.reply(&format!(
                "\x1b[?2;0;{};{}S",
                self.term.columns() * usize::from(self.cell_width_px.max(1)),
                self.term.screen_lines() * usize::from(self.cell_height_px.max(1)),
            )),
            Request::Version => self.reply(concat!(
                "\x1bP>|LingXia ",
                env!("CARGO_PKG_VERSION"),
                "\x1b\\"
            )),
            Request::CellSize => self.reply(&format!(
                "\x1b[6;{};{}t",
                self.cell_height_px.max(1),
                self.cell_width_px.max(1)
            )),
            Request::ColorScheme => self.reply(&queries::color_scheme_report(self.theme.bg)),
            Request::SetModes { modes, on } => {
                for mode in modes {
                    self.set_mode(mode, on);
                }
            }
            Request::ModeState(mode) => {
                let state = match mode {
                    queries::COLOR_SCHEME_REPORTS => self.color_scheme_reports,
                    queries::SIZE_REPORTS => self.size_reports,
                    queries::REVERSE_SCREEN => self.reversed,
                    // Saving the cursor is an act and no state.
                    queries::SAVED_CURSOR => false,
                    _ => self.term.mode().contains(TermMode::ALT_SCREEN),
                };
                self.reply(&format!("\x1b[?{mode};{}$y", if state { 1 } else { 2 }));
            }
            Request::Capabilities(names) => {
                for name in names {
                    self.reply(&queries::capability(&name));
                }
            }
            Request::Setting(name) => {
                let template = &self.term.grid().cursor.template;
                let pen = queries::Pen {
                    flags: template.flags,
                    fg: template.fg,
                    bg: template.bg,
                    underline: template.underline_color(),
                };
                self.reply(&queries::setting(&name, &pen, self.term.cursor_style()));
            }
            Request::PushTitle => {
                if self.titles.len() == MAX_TITLE_STACK {
                    self.titles.remove(0);
                }
                let title = self.listener.title.lock().clone();
                self.titles.push(title);
            }
            Request::PopTitle => {
                if let Some(title) = self.titles.pop() {
                    self.listener.set_title(title);
                }
            }
            Request::ModifyOtherKeys(level) => self.keyboard.modify_other_keys = level,
            Request::ModifyOtherKeysState => {
                let level = self.keyboard.modify_other_keys;
                self.reply(&format!("\x1b[>4;{level}m"));
            }
            Request::Pen(params) => self.advance_counted(format!("\x1b[{params}m").as_bytes()),
            Request::SoftReset => {
                let point = self.term.grid().cursor.point;
                // Setting the scroll region moves the cursor home, which is then what is saved.
                let reset = format!(
                    "\x1b[?25h\x1b[4l\x1b[?1l\x1b>\x1b[?6l\x1b[r\x1b[m\x1b(B\x1b)B\x0f\x1b7\x1b[{};{}H",
                    point.line.0 + 1,
                    point.column.0 + 1
                );
                self.advance_counted(reset.as_bytes());
            }
        }
    }

    fn show_file(&mut self, file: &InlineFile) {
        let (anchor, cell) = self.graphics_place();
        let screen = (
            self.term.columns().min(u16::MAX as usize) as u16,
            self.term.screen_lines().min(u16::MAX as usize) as u16,
        );
        if let Some((columns, rows)) = self.graphics.show_file(file, anchor, cell, screen)
            && !file.keep_cursor
        {
            self.move_past_picture(rows - 1, columns);
        }
    }

    /// Where a picture goes that comes now, and the size of a cell.
    fn graphics_place(&mut self) -> (GraphicsAnchor, (u16, u16)) {
        let grid = self.term.grid();
        let alternate_screen = self.term.mode().intersects(TermMode::ALT_SCREEN);
        let anchor = GraphicsAnchor {
            line: if alternate_screen {
                i64::from(grid.cursor.point.line.0)
            } else {
                self.cursor_row_number()
            },
            col: grid.cursor.point.column.0.min(u16::MAX as usize) as u16,
            alternate_screen,
        };
        self.graphics.forget_above(self.evicted);
        let cell = (self.cell_width_px.max(1), self.cell_height_px.max(1));
        (anchor, cell)
    }

    fn record_kitty_graphics(&mut self, body: &[u8]) {
        let (anchor, cell) = self.graphics_place();
        let result = self.graphics.handle(body, anchor, cell.0, cell.1);
        if let Some(response) = result.response
            && let Some(write_pty) = &self.listener.write_pty
        {
            write_pty(&response);
        }
        if let Some((columns, rows)) = result.cursor_move {
            self.move_past_picture(rows, columns);
        }
    }

    fn move_past_picture(&mut self, rows: u16, columns: u16) {
        if rows > 0 {
            if self.term.mode().intersects(TermMode::ALT_SCREEN) {
                self.advance_counted(format!("\x1b[{rows}B").as_bytes());
            } else {
                // Index, unlike a cursor movement, scrolls to make room for the image.
                self.advance_counted(&b"\x1bD".repeat(usize::from(rows.min(MAX_IMAGE_SCROLL))));
            }
        }
        if columns > 0 {
            self.advance_counted(format!("\x1b[{columns}C").as_bytes());
        }
    }

    /// Changes the statuses, and tells the host if that changed any.
    fn update_statuses(&mut self, change: impl FnOnce(&mut ProgramStatuses)) {
        let before = self.statuses.generation();
        change(&mut self.statuses);
        self.statuses_changed |= self.statuses.generation() != before;
    }

    /// Record the semantics of a tapped OSC sequence, positioned at the
    /// current grid state (the parser has already consumed all
    /// preceding bytes).
    fn record_osc(&mut self, body: &[u8]) {
        if let Some(report) = body.strip_prefix(b"7501;") {
            if report.trim_ascii() == b"?" {
                self.reply(status::SUPPORT_REPLY);
            } else if let Ok(report) = std::str::from_utf8(report) {
                self.update_statuses(|statuses| statuses.report(report));
            }
            return;
        }
        if inline_file::PREFIXES
            .iter()
            .any(|prefix| body.starts_with(prefix))
        {
            if self.pictures
                && let Some(file) = self.files.take(body)
            {
                self.show_file(&file);
            }
            return;
        }
        let Some(semantic) = parse_osc(body) else {
            return;
        };
        let semantic = match semantic {
            OscSemantic::NotificationPart {
                id,
                title,
                text,
                last,
            } => match self.notification.add(id, title, &text, last) {
                Some((title, body)) => OscSemantic::Notification { title, body },
                None => return,
            },
            // Newer versions of fish mark their commands themselves, as our script does.
            OscSemantic::CommandFinished { .. } if self.command_ended => return,
            semantic => semantic,
        };
        match &semantic {
            OscSemantic::InputStart { continued } => self.count_input(*continued),
            OscSemantic::CommandFinished { command, .. } => {
                self.command_ended = true;
                if let Some(command) = command {
                    self.find_output(command);
                }
            }
            OscSemantic::PromptStart | OscSemantic::OutputStart { .. } => {
                self.command_ended = false;
            }
            _ => {}
        }
        let absolute_line = || {
            let grid = self.term.grid();
            grid.history_size() as i64 + i64::from(grid.cursor.point.line.0)
        };
        let kind = match semantic {
            OscSemantic::NotificationPart { .. } => return,
            OscSemantic::Cwd { path, here } => {
                self.cwd = here.then(|| std::path::PathBuf::from(&path));
                self.reports_cwd = true;
                let place = match (&self.cwd, self.foreground) {
                    (_, Foreground::Multiplexer) => Place::Unknown,
                    (Some(cwd), Foreground::Local) => Place::Here(cwd.clone()),
                    _ => Place::Elsewhere,
                };
                self.observe_place(place, true);
                TerminalEventKind::Cwd { path }
            }
            OscSemantic::Progress(progress) => {
                let (state, percent) = match progress {
                    OscProgress::Idle => (TerminalProgressState::Idle, None),
                    // OSC 9;4 has no explicit completion state; a set
                    // value reaching 100% is the protocol's completion
                    // signal.
                    OscProgress::Running { percent: Some(100) } => {
                        (TerminalProgressState::Succeeded, Some(100))
                    }
                    OscProgress::Running { percent } => (TerminalProgressState::Running, percent),
                    OscProgress::Paused { percent } => (TerminalProgressState::Paused, percent),
                    OscProgress::Failed => (TerminalProgressState::Failed, None),
                };
                self.progress = TerminalProgress { state, percent };
                self.progress_reported = state != TerminalProgressState::Idle;
                self.progress_at = Instant::now();
                self.progress_changes += 1;
                TerminalEventKind::Progress { state, percent }
            }
            OscSemantic::Notification { title, body } => {
                self.listener.notifications.fetch_add(1, Ordering::Relaxed);
                TerminalEventKind::Notification { title, body }
            }
            OscSemantic::PromptStart => {
                let line = absolute_line();
                self.update_statuses(ProgramStatuses::end_running);
                TerminalEventKind::PromptStart { line }
            }
            OscSemantic::InputStart { .. } => TerminalEventKind::InputStart {
                line: absolute_line(),
            },
            OscSemantic::OutputStart { command } => {
                self.modes_before_command = Some((
                    self.keyboard.clone(),
                    self.color_scheme_reports,
                    self.size_reports,
                ));
                // A command starts: indeterminate until it reports its
                // own progress, and the previous command's OSC 9;4 state
                // no longer applies.
                self.progress_changes += u64::from(self.progress_reported);
                self.progress_reported = false;
                self.progress = TerminalProgress {
                    state: TerminalProgressState::Running,
                    percent: None,
                };
                let kind = TerminalEventKind::OutputStart {
                    line: absolute_line(),
                };
                self.record_block(&kind);
                self.listener.events.lock().push(kind);
                let cwd = self.cwd.as_ref().map(|cwd| cwd.display().to_string());
                if let Some(block) = &mut self.blocks.current {
                    block.command = command;
                    block.cwd = cwd;
                    block.running_since = Some(Instant::now());
                    block.started_at = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .ok()
                        .and_then(|since| since.as_millis().try_into().ok());
                }
                return;
            }
            OscSemantic::CommandFinished { exit_code, .. } => {
                // A program that crashed leaves them on, and a shell cannot read such input.
                if let Some(modes) = self.modes_before_command.take() {
                    (self.keyboard, self.color_scheme_reports, self.size_reports) = modes;
                }
                self.last_exit_code = exit_code;
                self.progress_changes += u64::from(self.progress_reported);
                self.progress_reported = false;
                // Completion outranks any progress the command reported.
                // An absent exit code says "finished, outcome unknown",
                // which is idle rather than a success badge.
                self.progress = TerminalProgress {
                    state: match exit_code {
                        Some(0) => TerminalProgressState::Succeeded,
                        Some(_) => TerminalProgressState::Failed,
                        None => TerminalProgressState::Idle,
                    },
                    percent: None,
                };
                let line = absolute_line();
                let end_col = self
                    .term
                    .grid()
                    .cursor
                    .point
                    .column
                    .0
                    .min(u16::MAX as usize) as u16;
                let block = self.blocks.current.as_mut();
                let (command, cwd, duration_ms) = block.map_or((None, None, None), |block| {
                    block.end_col = end_col;
                    let duration = block
                        .running_since
                        .and_then(|since| since.elapsed().as_millis().try_into().ok());
                    (block.command.clone(), block.cwd.clone(), duration)
                });
                TerminalEventKind::CommandFinished {
                    line,
                    exit_code,
                    command,
                    cwd,
                    duration_ms,
                }
            }
        };
        self.record_block(&kind);
        self.listener.events.lock().push(kind);
    }

    /// What OSC 9;4 says, as a program's status, and a number that grows with each change.
    fn reported_progress(&self) -> (Option<ProgramStatus>, u64) {
        /// Without shell integration nobody tells that the program ended.
        const STALE: Duration = Duration::from_secs(15);
        let stale = self.modes_before_command.is_none() && self.progress_at.elapsed() >= STALE;
        let changes = self.progress_changes * 2 + u64::from(self.progress_reported && stale);
        let state = match self.progress.state {
            _ if !self.progress_reported || stale => return (None, changes),
            TerminalProgressState::Idle => return (None, changes),
            TerminalProgressState::Failed => ProgramState::Error,
            _ => ProgramState::Working,
        };
        let status = ProgramStatus {
            id: String::new(),
            state,
            blocked_on: None,
            progress: self.progress.percent,
            app: None,
            title: None,
            message: None,
        };
        (Some(status), changes)
    }

    fn record_block(&mut self, kind: &TerminalEventKind) {
        // The alternate screen's rows are not the scrollback's.
        if self.term.mode().contains(TermMode::ALT_SCREEN) {
            return;
        }
        let row = self.cursor_row_number();
        self.blocks.record(kind, row);
    }

    /// An application that enters synchronized output (DEC 2026) and
    /// never leaves keeps bytes buffered inside the parser. Flush once
    /// vte's own deadline passes so the screen can't freeze.
    fn synchronized(&self) -> bool {
        self.parser.sync_timeout().sync_timeout().is_some()
    }

    /// Whether the grid is not fit to be seen yet. Not for longer than an update may take: a program
    /// that sends without pause would never be seen.
    fn holds_frame(&mut self) -> bool {
        if !(self.mid_update && self.synchronized()) {
            self.held_since = None;
            return false;
        }
        let since = *self.held_since.get_or_insert_with(Instant::now);
        if since.elapsed() < MAX_HOLD {
            return true;
        }
        self.held_since = None;
        self.publish_update();
        false
    }

    fn flush_expired_sync(&mut self) {
        if let Some(deadline) = self.parser.sync_timeout().sync_timeout()
            && Instant::now() >= deadline
        {
            self.parser.stop_sync(&mut self.term);
            self.mid_update = false;
            self.settle_history();
            self.answer_pending_replies();
            self.publish_update();
        }
    }

    fn publish_update(&mut self) {
        self.collect_damage();
        self.generation = self.generation.wrapping_add(1);
        self.published_image_generation = self.graphics.generation();
    }

    /// Fold the terminal's per-line damage into our own set.
    ///
    /// `Term` clears its damage on read, so it is accumulated here
    /// instead: a renderer polls on its own cadence and must not lose
    /// the rows that changed between two of its frames.
    fn collect_damage(&mut self) {
        let rows = self.term.screen_lines();
        let cursor_row = self.term.grid().cursor.point.line.0.max(0) as usize;
        match self.term.damage() {
            TermDamage::Full => self.damage.mark_full(),
            TermDamage::Partial(lines) => {
                let lines: Vec<_> = lines.collect();
                for line in lines {
                    self.damage.expand(line.line, line.left, line.right, rows);
                }
            }
        }
        self.term.reset_damage();
        // Repaint where the cursor was and where it is, so it is erased
        // from its old row even when that row's text did not change.
        let columns = self.term.columns().saturating_sub(1);
        let previous = self.damage.cursor_row as usize;
        self.damage.expand(previous, 0, columns, rows);
        self.damage.expand(cursor_row, 0, columns, rows);
        self.damage.cursor_row = cursor_row.min(u16::MAX as usize) as u16;
    }

    /// Answer queued OSC color / size queries. Runs after
    /// `parser.advance` returns so `Term` state is readable again.
    fn answer_pending_replies(&mut self) {
        while let Ok(reply) = self.replies.try_recv() {
            let Some(write_pty) = &self.listener.write_pty else {
                continue;
            };
            let response = match reply {
                PendingReply::Text(text) => text,
                PendingReply::Color(index, format) => {
                    let rgb = self.term.colors()[index].unwrap_or_else(|| {
                        let [r, g, b] = match index {
                            idx @ 0..=255 => self.theme.palette[idx],
                            idx if idx == NamedColor::Background as usize => self.theme.bg,
                            idx if idx == NamedColor::Cursor as usize => self.theme.cursor,
                            _ => self.theme.fg,
                        };
                        AnsiRgb { r, g, b }
                    });
                    format(rgb)
                }
                PendingReply::TextAreaSize(format) => format(WindowSize {
                    num_lines: self.term.screen_lines().min(u16::MAX as usize) as u16,
                    num_cols: self.term.columns().min(u16::MAX as usize) as u16,
                    cell_width: self.cell_width_px,
                    cell_height: self.cell_height_px,
                }),
            };
            write_pty(response.as_bytes());
        }
    }
}

type ResolveColor<'a> = dyn Fn(AnsiColor, [u8; 3]) -> [u8; 3] + 'a;

/// Resolve a symbolic cell color against OSC overrides, then the theme.
fn resolver<'a>(
    colors: &'a alacritty_terminal::term::color::Colors,
    theme: &'a ThemeColors,
) -> impl Fn(AnsiColor, [u8; 3]) -> [u8; 3] + 'a {
    move |color: AnsiColor, base: [u8; 3]| match color {
        AnsiColor::Spec(rgb) => [rgb.r, rgb.g, rgb.b],
        AnsiColor::Indexed(index) => colors[index as usize]
            .map(|rgb| [rgb.r, rgb.g, rgb.b])
            .unwrap_or(theme.palette[index as usize]),
        AnsiColor::Named(named) => {
            let index = named as usize;
            if index < 256 {
                colors[index]
                    .map(|rgb| [rgb.r, rgb.g, rgb.b])
                    .unwrap_or(theme.palette[index])
            } else {
                base
            }
        }
    }
}

/// Cursor in viewport coordinates; scrolled-back history must not show
/// the live cursor.
fn frame_cursor(
    cursor: alacritty_terminal::term::RenderableCursor,
    mode: TermMode,
    display_offset: usize,
    rows: u16,
    blinking: bool,
    color: Option<AnsiRgb>,
) -> Cursor {
    let row = cursor.point.line.0 + display_offset as i32;
    Cursor {
        col: cursor.point.column.0.min(u16::MAX as usize) as u16,
        row: row.clamp(0, rows.saturating_sub(1) as i32) as u16,
        visible: cursor.shape != CursorShape::Hidden
            && mode.contains(TermMode::SHOW_CURSOR)
            && (0..rows as i32).contains(&row),
        style: match cursor.shape {
            CursorShape::Beam => CursorVisualStyle::Bar,
            CursorShape::Underline => CursorVisualStyle::Underline,
            CursorShape::HollowBlock => CursorVisualStyle::BlockHollow,
            CursorShape::Block | CursorShape::Hidden => CursorVisualStyle::Block,
        },
        blinking,
        color: color.map_or(0, |rgb| pack_rgb([rgb.r, rgb.g, rgb.b], 0xFF)),
    }
}

/// Longest cluster a [`FrameCell`] can address; longer ones are cut at a
/// char boundary rather than corrupting the blob's offsets.
const MAX_CLUSTER_BYTES: usize = u8::MAX as usize;

/// Convert one grid cell, appending its cluster to the frame's blob.
fn convert_frame_cell(
    cell: &alacritty_terminal::term::cell::Cell,
    resolve: &impl Fn(AnsiColor, [u8; 3]) -> [u8; 3],
    default_fg: [u8; 3],
    default_bg: [u8; 3],
    text: &mut String,
) -> FrameCell {
    let converted = convert_cell(cell, resolve, default_fg, default_bg);
    let placeholder = cell.c == '\u{10EEEE}';
    let display_text = &converted.text;
    let offset = text.len().min(u32::MAX as usize) as u32;
    let mut len = display_text.len();
    if len > MAX_CLUSTER_BYTES {
        len = MAX_CLUSTER_BYTES;
        while len > 0 && !display_text.is_char_boundary(len) {
            len -= 1;
        }
    }
    text.push_str(&display_text[..len]);
    FrameCell {
        // Placeholder colors are protocol identifiers, not display colors.
        // Preserve indexed IDs instead of resolving them through the palette.
        fg: if placeholder {
            placeholder_color_id(cell.fg).unwrap_or(converted.fg >> 8) << 8 | 0xFF
        } else {
            converted.fg
        },
        bg: converted.bg,
        underline_color: if placeholder {
            cell.underline_color()
                .and_then(placeholder_color_id)
                .map_or(0, |id| id << 8 | 0xFF)
        } else {
            converted.underline_color.unwrap_or(0)
        },
        text_offset: offset,
        text_len: len as u8,
        attrs: converted.attrs,
        underline: converted.underline as u8,
        columns: converted.columns,
    }
}

fn placeholder_color_id(color: AnsiColor) -> Option<u32> {
    match color {
        AnsiColor::Spec(rgb) => {
            Some((u32::from(rgb.r) << 16) | (u32::from(rgb.g) << 8) | u32::from(rgb.b))
        }
        AnsiColor::Indexed(index) => Some(u32::from(index)),
        AnsiColor::Named(named) => match named {
            NamedColor::Black => Some(0),
            NamedColor::Red => Some(1),
            NamedColor::Green => Some(2),
            NamedColor::Yellow => Some(3),
            NamedColor::Blue => Some(4),
            NamedColor::Magenta => Some(5),
            NamedColor::Cyan => Some(6),
            NamedColor::White => Some(7),
            NamedColor::BrightBlack => Some(8),
            NamedColor::BrightRed => Some(9),
            NamedColor::BrightGreen => Some(10),
            NamedColor::BrightYellow => Some(11),
            NamedColor::BrightBlue => Some(12),
            NamedColor::BrightMagenta => Some(13),
            NamedColor::BrightCyan => Some(14),
            NamedColor::BrightWhite => Some(15),
            _ => None,
        },
    }
}

/// The [`join_zwj_clusters`] pass for frame cells. Clusters are already
/// contiguous in the blob (cells are filled in column order), so joining
/// is only widening the leader's length.
fn join_zwj_frame_cells(row: &mut [FrameCell], text: &str) {
    let ends_with_zwj = |cell: &FrameCell| {
        let start = cell.text_offset as usize;
        let end = start + cell.text_len as usize;
        text.get(start..end)
            .is_some_and(|s| s.ends_with('\u{200D}'))
    };
    let mut lead = 0;
    while lead < row.len() {
        if !ends_with_zwj(&row[lead]) {
            lead += 1;
            continue;
        }
        let mut next = lead + 1;
        while ends_with_zwj(&row[lead]) && next < row.len() {
            if row[next].columns == 0 && row[next].text_len == 0 {
                // Wide-char spacer: part of the cluster's span.
                next += 1;
                continue;
            }
            if row[next].text_len == 0 {
                break;
            }
            let joined = std::mem::take(&mut row[next].text_len);
            row[lead].text_len = row[lead].text_len.saturating_add(joined);
            let columns = std::mem::replace(&mut row[next].columns, 0);
            row[lead].columns = row[lead].columns.saturating_add(columns);
            next += 1;
        }
        lead = next.max(lead + 1);
    }
}

/// All but the link, which may be long and which frames do without.
fn convert_cell(
    cell: &alacritty_terminal::term::cell::Cell,
    resolve: &ResolveColor<'_>,
    default_fg: [u8; 3],
    default_bg: [u8; 3],
) -> Cell {
    let flags = cell.flags;
    let is_spacer = flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER);

    let bg_is_default = cell.bg == AnsiColor::Named(NamedColor::Background);
    let fg = resolve(cell.fg, default_fg);
    let bg = resolve(cell.bg, default_bg);

    let mut attrs: u8 = 0;
    if flags.contains(Flags::BOLD) {
        attrs |= ATTR_BOLD;
    }
    if flags.contains(Flags::ITALIC) {
        attrs |= ATTR_ITALIC;
    }
    if flags.contains(Flags::DIM) {
        attrs |= ATTR_DIM;
    }
    if flags.intersects(Flags::ALL_UNDERLINES) {
        attrs |= ATTR_UNDERLINE;
    }
    if flags.contains(Flags::STRIKEOUT) {
        attrs |= ATTR_STRIKE;
    }
    if flags.contains(Flags::INVERSE) {
        attrs |= ATTR_INVERSE;
    }
    if flags.contains(Flags::HIDDEN) {
        attrs |= ATTR_HIDDEN;
    }

    // Untouched grid cells surface as plain spaces on the default
    // colors; report them as empty text so hosts can keep skipping
    // them. Styled spaces (explicit bg, inverse, underline…) still
    // carry their text.
    let blank = cell.c == ' '
        && cell.zerowidth().is_none_or(<[char]>::is_empty)
        && attrs == 0
        && bg_is_default;
    let text = if is_spacer || blank || flags.contains(Flags::HIDDEN) {
        String::new()
    } else {
        let mut text = String::new();
        text.push(cell.c);
        if let Some(zerowidth) = cell.zerowidth() {
            text.extend(zerowidth);
        }
        text
    };

    Cell {
        text,
        fg: pack_rgb(fg, 0xFF),
        bg: pack_rgb(bg, if bg_is_default { 0 } else { 0xFF }),
        attrs,
        underline: UnderlineStyle::from_flags(flags),
        underline_color: cell
            .underline_color()
            .map(|color| pack_rgb(resolve(color, fg), 0xFF)),
        columns: if is_spacer {
            0
        } else if flags.contains(Flags::WIDE_CHAR) {
            2
        } else {
            1
        },
        wide: flags.contains(Flags::WIDE_CHAR),
        hyperlink: None,
    }
}

/// Merge ZWJ-joined emoji into one cell.
///
/// The emulator stores each emoji of a ZWJ sequence in its own cell,
/// with the joiner trailing the cell before it. Renderers need the whole
/// cluster in one text run to shape a single glyph, so the leading cell
/// takes the joined text and the columns it swallowed, and the followers
/// become continuation columns.
fn join_zwj_clusters(row: &mut [Cell]) {
    const ZWJ: char = '\u{200D}';
    let mut lead = 0;
    while lead < row.len() {
        if !row[lead].text.ends_with(ZWJ) {
            lead += 1;
            continue;
        }
        let mut next = lead + 1;
        while row[lead].text.ends_with(ZWJ) && next < row.len() {
            if row[next].columns == 0 {
                // Wide-char spacer: still part of the cluster's span.
                next += 1;
                continue;
            }
            let joined = std::mem::take(&mut row[next].text);
            if joined.is_empty() {
                // A dangling joiner before empty space: nothing to join.
                break;
            }
            row[lead].text.push_str(&joined);
            let columns = std::mem::replace(&mut row[next].columns, 0);
            row[lead].columns = row[lead].columns.saturating_add(columns);
            next += 1;
        }
        lead = next.max(lead + 1);
    }
}

/// Text of one grid row, with each character's cell column and width so
/// offsets map back to highlightable ranges. Trailing blanks are cut.
fn row_search_text(
    row: &alacritty_terminal::grid::Row<alacritty_terminal::term::cell::Cell>,
    line: i64,
) -> SearchRow {
    let columns = row.len();
    let mut text = String::new();
    let mut cells: Vec<(u16, u8)> = Vec::new();
    let mut occupied = 0_usize;
    for col in 0..columns {
        let cell = &row[Column(col)];
        if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            continue;
        }
        let width = if cell.flags.contains(Flags::WIDE_CHAR) {
            2
        } else {
            1
        };
        text.push(cell.c);
        cells.push((col as u16, width));
        if let Some(zerowidth) = cell.zerowidth() {
            for ch in zerowidth {
                text.push(*ch);
                cells.push((col as u16, width));
            }
        }
        let non_blank = cell.c != ' ' || cell.zerowidth().is_some_and(|extra| !extra.is_empty());
        if non_blank {
            // One cell per character.
            occupied = cells.len();
        }
    }
    let text: String = text.chars().take(occupied).collect();
    cells.truncate(occupied);
    SearchRow {
        line,
        text,
        cells,
        wraps: columns > 0 && row[Column(columns - 1)].flags.contains(Flags::WRAPLINE),
    }
}

fn pack_rgb(rgb: [u8; 3], alpha: u8) -> u32 {
    ((rgb[0] as u32) << 24) | ((rgb[1] as u32) << 16) | ((rgb[2] as u32) << 8) | (alpha as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot_text(snapshot: &ScreenSnapshot) -> String {
        snapshot
            .cells
            .iter()
            .map(|cell| cell.text.as_str())
            .collect::<String>()
    }

    #[test]
    fn a_control_on_every_line_takes_linear_time() {
        let screen = VtScreen::new_with_options(80, 24, None, None, None);
        let bytes = "\x1b[J\n".repeat(256 * 1024);
        let started = Instant::now();
        screen.feed(bytes.as_bytes());
        // Minutes when each control walks all the line feeds.
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn answers_come_in_the_order_of_the_questions() {
        let (screen, answers) = answering_screen();
        screen.resize(80, 24, 8, 16).unwrap();
        screen.feed(b"\x1b]11;?\x1b\\\x1b[c\x1b[14t\x1b[16t\x1b[5n\x1b[>0q\x1b[6n");
        let answers = answers();
        let places: Vec<_> = [
            "\x1b]11;",
            "\x1b[?62;4;22;52c",
            "\x1b[4;",
            "\x1b[6;16;8t",
            "\x1b[0n",
            "\x1bP>|",
            "\x1b[1;1R",
        ]
        .iter()
        .map(|answer| answers.find(answer))
        .collect();
        assert!(
            places.iter().all(Option::is_some) && places.is_sorted(),
            "{answers:?}"
        );
    }

    #[test]
    fn a_soft_reset_restores_the_modes_and_leaves_the_screen() {
        let (screen, answers) = answering_screen();
        screen.feed(b"kept\x1b[5;9r\x1b[?6h\x1b[?25l\x1b[?1h\x1b[4h\x1b[31m\x1b(0\x1b[2;3H\x1b7");
        screen.feed(b"\x1b[!p\x1b[6n");
        assert_eq!(answers(), "\x1b[6;3R", "the cursor stays where it was");
        screen.feed(b"q\x1b[1;1H\x1b[6n");
        assert_eq!(answers(), "\x1b[1;1R", "no origin mode");
        screen.feed(b"\x1b[99;1H\x1b[6n\x1b8\x1b[6n");
        assert_eq!(answers(), "\x1b[24;1R\x1b[1;1R", "no saved cursor");
        let snapshot = screen.snapshot();
        assert!(snapshot.cursor.visible);
        let text: String = snapshot
            .cells
            .iter()
            .map(|cell| cell.text.as_str())
            .collect();
        assert!(text.contains("kept") && text.contains('q'), "{text}");
    }

    #[test]
    fn a_title_put_aside_comes_back_even_across_reads() {
        let screen = VtScreen::new_with_options(20, 3, None, None, None);
        screen.feed(b"\x1b]2;shell\x07\x1b[22;0;0");
        screen.feed(b"t\x1b]2;vim\x07ok");
        assert_eq!(screen.snapshot().title.as_deref(), Some("vim"));
        screen.feed(b"\x1b[23;0;0t");
        let snapshot = screen.snapshot();
        assert_eq!(snapshot.title.as_deref(), Some("shell"));
        assert!(snapshot_text(&snapshot).starts_with("ok"));

        let long = "é".repeat(MAX_TITLE_BYTES);
        screen.feed(format!("\x1b]2;{long}\x07").as_bytes());
        for _ in 0..MAX_TITLE_STACK * 2 {
            screen.feed(b"\x1b[22t");
        }
        let inner = screen.inner.lock();
        assert_eq!(inner.titles.len(), MAX_TITLE_STACK);
        assert!(
            inner
                .titles
                .iter()
                .flatten()
                .all(|title| title.len() <= MAX_TITLE_BYTES)
        );
    }

    #[test]
    fn an_endless_osc_is_dropped_and_what_follows_is_read() {
        let screen = VtScreen::new_with_options(20, 3, None, None, None);
        screen.feed(b"\x1b]2;");
        let part = vec![b'a'; 1024 * 1024];
        for _ in 0..12 {
            screen.feed(&part);
        }
        screen.feed(b"aaa\x07done");
        assert!(snapshot_text(&screen.snapshot()).starts_with("done"));
        for _ in 0..12 {
            screen.feed(b"\x1b]2;");
        }
        for _ in 0..12 {
            screen.feed(&part);
        }
        screen.feed(b"\x1b\\again");
        assert!(snapshot_text(&screen.snapshot()).starts_with("doneagain"));
    }

    #[test]
    fn updates_are_seen_though_the_next_one_always_began() {
        let screen = VtScreen::new_with_options(20, 3, None, None, None);
        let mut since = 0;
        let mut frame = |screen: &VtScreen| match screen.frame(since) {
            FrameUpdate::Changed(frame) => {
                since = frame.generation;
                true
            }
            FrameUpdate::Unchanged { .. } => false,
        };
        screen.feed(b"\x1b[?2026hone");
        frame(&screen);
        for text in ["two", "three", "four"] {
            screen.feed(format!("\x1b[?2026l\x1b[?2026h{text}").as_bytes());
            assert!(frame(&screen), "before {text}");
            assert!(!snapshot_text(&screen.snapshot()).contains(text));
        }
        // Its beginning is on the grid because of the control in it, and is not shown...
        screen.feed(b"\x1b[?2026l\x1b[?2026hpart\x1b]7;file:///tmp\x07");
        assert!(!frame(&screen));
        // ...unless the end does not come.
        std::thread::sleep(MAX_HOLD);
        screen.feed(b"\x1b]7;file:///usr\x07");
        assert!(frame(&screen));
    }

    #[test]
    fn a_flood_of_statuses_makes_one_event() {
        let screen = VtScreen::new_with_options(20, 3, None, None, None);
        for id in 0..1000 {
            screen.feed(format!("\x1b]7501;state=working:id=p{id}\x07").as_bytes());
        }
        let events = screen.drain_events().events;
        assert_eq!(events.len(), 1);
        screen.feed(b"\x1b]7501;state=working:id=p999\x07");
        assert!(screen.drain_events().events.is_empty());
    }

    #[test]
    fn a_tiny_image_cannot_push_the_history_out() {
        let screen = VtScreen::new_with_options(20, 3, None, None, None);
        screen.feed(b"first\r\n\x1b_Ga=T,f=32,s=1,v=1,i=1,r=65535;/wAA/w==\x1b\\");
        assert_eq!(screen.grid_text()[0].text, "first");
    }

    #[test]
    fn renders_fed_bytes() {
        let screen = VtScreen::new_with_options(20, 3, None, None, None);
        screen.feed(b"hello \x1b[1mworld\x1b[0m");
        let snapshot = screen.snapshot();
        let text = snapshot_text(&snapshot);
        assert!(text.contains("hello"), "snapshot text: {text:?}");
        assert!(text.contains("world"), "snapshot text: {text:?}");
        let bold = snapshot
            .cells
            .iter()
            .find(|cell| cell.text == "w")
            .expect("bold cell present");
        assert_ne!(bold.attrs & ATTR_BOLD, 0);
    }

    #[test]
    fn text_in_range_copies_a_tab_as_one_character() {
        let screen = VtScreen::new_with_options(40, 4, None, None, None);
        screen.feed(b"\ta\tb  c");
        assert_eq!(screen.text_in_range((0, 0), (0, 40)), "\ta\tb  c");
        assert_eq!(screen.text_in_range((0, 4), (0, 9)), "    a");
    }

    #[test]
    fn text_in_range_reaches_scrollback_and_joins_wrapped_rows() {
        let screen = VtScreen::new_with_options(4, 2, None, None, None);
        screen.feed(b"one\r\nabcdefg\r\nlast");
        assert_eq!(screen.text_in_range((0, 1), (3, 2)), "ne\r\nabcdefg\r\nla");
        assert_eq!(screen.text_in_range((3, 1), (3, 3)), "as");
    }

    fn places_of(screen: &VtScreen, text: &str) -> Vec<Place> {
        let inner = screen.inner.lock();
        let grid = inner.term.grid();
        let history = grid.history_size() as i64;
        let line = (0..history + grid.screen_lines() as i64)
            .find(|line| {
                row_search_text(&grid[Line((line - history) as i32)], *line)
                    .text
                    .contains(text)
            })
            .unwrap_or_else(|| panic!("{text} is on the grid"));
        inner.places.at(inner.evicted + line)
    }

    fn report(path: &str) -> Vec<u8> {
        let root = if cfg!(windows) { "/C:" } else { "" };
        format!("\x1b]7;file://localhost{root}{path}\x07$ ").into_bytes()
    }

    fn here(path: &str) -> [Place; 1] {
        let root = if cfg!(windows) { "C:" } else { "" };
        [Place::Here(format!("{root}{path}").into())]
    }

    #[test]
    fn rows_remember_their_directory_past_the_history_limit() {
        let screen = VtScreen::new_with_options(20, 4, None, None, Some(30));
        screen.feed(&report("/a"));
        screen.feed(b"ls\r\nfrom-a\r\n");
        screen.feed(&report("/a"));
        screen.feed(b"cd b\r\n");
        screen.feed(&report("/b"));
        screen.feed(b"ls\r\n");
        for row in 0..26 {
            screen.feed(format!("b{row:02}\r\n").as_bytes());
        }
        assert_eq!(places_of(&screen, "from-a"), here("/a"));
        assert_eq!(places_of(&screen, "b00"), here("/b"));

        screen.feed(&report("/b"));
        screen.feed(b"cd c\r\n");
        screen.feed(&report("/c"));
        screen.feed(b"ls\r\n");
        for row in 0..12 {
            screen.feed(format!("c{row:02}\r\n").as_bytes());
        }
        let history = screen.inner.lock().term.grid().history_size();
        assert_eq!(history, 30, "the limit still holds");
        assert_eq!(places_of(&screen, "b20"), here("/b"));
        assert_eq!(places_of(&screen, "c00"), here("/c"));
    }

    #[test]
    fn rows_remember_their_directory_through_clear_and_reflow() {
        let screen = VtScreen::new_with_options(20, 6, None, None, Some(100));
        for _ in 0..20 {
            screen.feed(b"filler\r\n");
        }
        screen.feed(&report("/a"));
        screen.feed(b"cd b\r\n");
        screen.feed(b"\x1b[3J\x1b[H\x1b[2J");
        screen.feed(&report("/b"));
        screen.feed(b"a-line-longer-than-ten-columns\r\nfrom-b\r\n");
        screen.feed(&report("/b"));
        screen.feed(b"cd c\r\n");
        screen.feed(&report("/c"));
        screen.feed(b"from-c\r\n");
        assert_eq!(places_of(&screen, "from-b"), here("/b"));
        screen.resize(10, 6, 1, 1).unwrap();
        assert_eq!(places_of(&screen, "from-b"), here("/b"));
        assert_eq!(places_of(&screen, "from-c"), here("/c"));
        screen.resize(40, 6, 1, 1).unwrap();
        assert_eq!(places_of(&screen, "from-b"), here("/b"));
        assert_eq!(places_of(&screen, "from-c"), here("/c"));
    }

    #[test]
    fn clearing_the_terminal_keeps_rows_and_directories_together() {
        // `clear` on macOS, Ctrl+L in zsh and bash, and `reset`, each in one piece.
        for clear in [
            "\x1b[3J\x1b[H\x1b[2J",
            "\x1b[H\x1b[2J",
            "\x1b[H\x1b[J",
            "\x1bc",
        ] {
            let screen = VtScreen::new_with_options(20, 6, None, None, None);
            let [Place::Here(a)] = here("/a") else {
                unreachable!()
            };
            let [Place::Here(b)] = here("/b") else {
                unreachable!()
            };
            // No reports: only the shell's process says where it is.
            screen.note_foreground(Foreground::Local, || Some(a.clone()));
            screen.feed("filler\r\n".repeat(20).as_bytes());
            screen.note_foreground(Foreground::Local, || Some(a.clone()));
            screen.feed(b"$ cd b\r\n$ ");
            screen.note_foreground(Foreground::Local, || Some(b.clone()));
            screen.feed(format!("ls\r\nold-b\r\n{clear}$ ls\r\nnew-b\r\n").as_bytes());
            screen.note_foreground(Foreground::Local, || Some(b.clone()));
            assert_eq!(places_of(&screen, "new-b"), here("/b"), "{clear:?}");
            if clear.contains("2J") {
                assert_eq!(places_of(&screen, "old-b"), here("/b"), "{clear:?}");
            }
        }
    }

    #[test]
    fn a_remote_shell_is_elsewhere_until_it_ends() {
        let screen = VtScreen::new_with_options(40, 10, None, None, None);
        screen.feed(&report("/a"));
        screen.feed(b"ssh host\r\n");
        screen.note_foreground(Foreground::Remote, || None);
        screen.feed(b"motd\r\n");
        // The far shell may claim to be local too.
        screen.feed(&report("/far"));
        screen.feed(b"from-far\r\n");
        assert_eq!(places_of(&screen, "from-far"), [Place::Elsewhere]);
        let [Place::Here(home)] = here("/a") else {
            unreachable!()
        };
        screen.note_foreground(Foreground::Local, || Some(home));
        screen.feed(b"from-home\r\n");
        assert_eq!(places_of(&screen, "from-home"), here("/a"));
    }

    #[test]
    fn scroll_viewport_reveals_scrollback() {
        let screen = VtScreen::new_with_options(12, 3, None, None, None);
        screen.feed(b"one\r\ntwo\r\nthree\r\nfour\r\nfive");

        let bottom = snapshot_text(&screen.snapshot());
        assert!(bottom.contains("five"), "bottom snapshot: {bottom:?}");
        assert!(!bottom.contains("one"), "bottom snapshot: {bottom:?}");

        assert!(screen.scroll_viewport_delta(-2));
        let snapshot = screen.snapshot();
        let scrolled = snapshot_text(&snapshot);
        assert!(scrolled.contains("one"), "scrolled snapshot: {scrolled:?}");
        assert!(
            !scrolled.contains("five"),
            "scrolled snapshot: {scrolled:?}"
        );
        assert!(
            !snapshot.cursor.visible,
            "history must not show the live cursor"
        );
    }

    #[test]
    fn tracks_modes_and_title() {
        let screen = VtScreen::new_with_options(10, 2, None, None, None);
        assert!(!screen.is_bracketed_paste());
        screen.feed(b"\x1b[?2004h\x1b[?1h\x1b[?1049h\x1b[?1000h\x1b[?1006h");
        assert!(screen.is_bracketed_paste());
        assert!(screen.is_decckm());
        assert!(screen.is_alternate_screen());
        assert!(screen.mouse_tracking_active());
        assert!(screen.is_sgr_mouse());

        screen.feed(b"\x1b]0;my title\x07");
        assert_eq!(screen.snapshot().title.as_deref(), Some("my title"));
    }

    #[test]
    fn responds_to_device_status_report_via_write_pty() {
        let written: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&written);
        let write_pty: PtyWriteCallback = Arc::new(move |bytes: &[u8]| {
            sink.lock().extend_from_slice(bytes);
        });
        let screen = VtScreen::new_with_options(8, 2, None, Some(write_pty), None);
        screen.feed(b"\x1b[6n");
        let response = written.lock().clone();
        assert_eq!(response, b"\x1b[1;1R");
    }

    fn answering_screen() -> (VtScreen, impl Fn() -> String) {
        let written: Arc<Mutex<Vec<u8>>> = Arc::default();
        let sink = Arc::clone(&written);
        let write_pty: PtyWriteCallback =
            Arc::new(move |bytes: &[u8]| sink.lock().extend_from_slice(bytes));
        let screen = VtScreen::new_with_options(80, 24, None, Some(write_pty), None);
        let answers =
            move || String::from_utf8(std::mem::take(&mut *written.lock())).expect("text");
        (screen, answers)
    }

    #[test]
    fn a_program_that_crashed_leaves_no_input_modes_to_the_shell() {
        let (screen, _) = answering_screen();
        // The shell's own, as fish has at its prompt.
        screen.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07\x1b[>1u");
        screen.feed(b"\x1b]133;C\x07\x1b[>31u\x1b[?2048h");
        assert_eq!(screen.keyboard_flags(), 31);
        screen.feed(b"\x1b]133;D;139\x07");
        assert_eq!(screen.keyboard_flags(), 1);
        assert!(!screen.inner.lock().size_reports);
    }

    #[test]
    fn the_main_screen_is_read_behind_the_alternate_one() {
        let screen = VtScreen::new_with_options(20, 3, None, None, None);
        screen.feed(b"one\r\ntwo\r\nthree\r\nfour\x1b[?1049h\x1b[2;3Heditor");
        let text = |rows: Vec<SearchRow>| -> Vec<String> {
            rows.iter()
                .map(|row| row.text.trim_end().to_string())
                .collect()
        };
        let before = text(screen.grid_text());
        assert_eq!(
            text(screen.main_screen_text()),
            ["one", "two", "three", "four"]
        );
        assert_eq!(text(screen.grid_text()), before);
        // The program goes on where it was, and the shell after it.
        screen.feed(b"!");
        assert!(text(screen.grid_text())[1].ends_with("editor!"));
        screen.feed(b"\x1b[?1049l$");
        assert_eq!(
            text(screen.main_screen_text()),
            ["one", "two", "three", "four$"]
        );
    }

    #[test]
    fn a_sixel_picture_is_shown_and_moves_the_cursor_to_its_last_row() {
        let (screen, answers) = answering_screen();
        screen.resize(80, 24, 10, 20).expect("a size");
        screen.feed(b"\x1b[3;5H\x1bP0;1q\"1;1;30;60#1;2;100;0;0~");
        screen.feed(b"-~\x1b\\\x1b[6n");
        assert_eq!(answers(), "\x1b[5;5R");
        let shown = screen.image_snapshot(0);
        assert_eq!(shown.placements.len(), 1);
        let at = &shown.placements[0];
        assert_eq!((at.line, at.col, at.columns, at.rows), (2, 4, 3, 3));
        assert_eq!(screen.screen_text().rows[2].text.trim_end(), "");
    }

    #[test]
    fn pictures_that_do_not_get_through_leave_the_cursor_alone() {
        let (screen, answers) = answering_screen();
        screen.set_pictures(false);
        screen.feed(b"\x1b[3;5H\x1bPq#1;2;100;0;0~-~\x1b\\");
        screen.feed(
            b"\x1b]1337;File=inline=1;height=3:R0lGODlhAQABAAAAACwAAAAAAQABAAACAkQBADs=\x07\x1b[6n",
        );
        assert_eq!(answers(), "\x1b[3;5R");
        assert!(screen.image_snapshot(0).placements.is_empty());
    }

    #[test]
    fn the_copy_mode_goes_up_into_the_history_and_scrolls_with_it() {
        let screen = VtScreen::new_with_options(20, 3, None, None, None);
        for number in 0..6 {
            screen.feed(format!("line {number}\r\n").as_bytes());
        }
        let mut mode = screen.copy_mode();
        assert_eq!(mode.line(), 6);
        for key in ["k", "V", "k", "k", "k"] {
            assert!(screen.press_in_copy_mode(&mut mode, key).is_continue());
        }
        let selected = screen.selected_in_copy_mode(&mode);
        assert_eq!((selected.start, selected.end), ((2, 0), (5, 20)));
        assert_eq!(screen.scrollbar().unwrap().offset, 2);
        assert!(screen.press_in_copy_mode(&mut mode, "G").is_continue());
        assert_eq!(mode.line(), 5);
    }

    #[test]
    fn composed_text_stands_at_the_cursor_and_stays_in_its_row() {
        let row = |frame: &TerminalFrame| -> String {
            let cells = &frame.cells[..usize::from(frame.cols)];
            cells
                .iter()
                .filter(|cell| cell.columns != 0)
                .map(|cell| match frame.cell_text(cell) {
                    "" => " ",
                    text => text,
                })
                .collect()
        };
        let screen = VtScreen::new_with_options(10, 2, None, None, None);
        screen.feed(b"$ ab\x1b[D");
        let FrameUpdate::Changed(frame) = screen.frame(0) else {
            panic!("no frame");
        };
        let composed = frame.composing("\u{4f60}\u{597d}", 1);
        assert_eq!(row(&composed), "$ a\u{4f60}\u{597d}   ");
        assert_eq!(composed.cursor.col, 5);
        let long = frame.composing("abcdefgh", 8);
        assert_eq!(row(&long), "$abcdefgh ");
        assert_eq!(long.cursor.col, 9);
        assert_eq!(row(&frame.composing("", 0)), row(&frame));
    }

    #[test]
    fn prompts_are_marked_once_their_command_has_ended() {
        let (screen, _) = answering_screen();
        let marks = || match screen.frame(0) {
            FrameUpdate::Changed(frame) => frame.marks,
            FrameUpdate::Unchanged { .. } => panic!("a frame"),
        };
        let command = |code: &str| {
            screen.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07x\r\n\x1b]133;C\x07out\r\n");
            screen.feed(format!("\x1b]133;D;{code}\x07").as_bytes());
        };
        command("0");
        command("1");
        // Return at an empty prompt runs nothing.
        screen.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07\r\n\x1b]133;D\x07\x1b]133;A\x07$ ");
        let mut rows = marks();
        rows.sort_by_key(|mark| mark.row);
        assert_eq!(rows.iter().map(|mark| mark.row).collect::<Vec<_>>(), [0, 2]);
        assert_ne!(rows[0].color, rows[1].color);
        screen.feed(b"\x1b[?1049h");
        assert!(marks().is_empty());
    }

    #[test]
    fn a_block_has_the_same_columns_of_every_line() {
        let (screen, _) = answering_screen();
        screen.feed("one two three\r\n\r\n1\t2\r\nab\u{6f22}cd ef".as_bytes());
        assert_eq!(screen.text_in_block((0, 3), (4, 7)), "two\r\n\r\n\r\ncd");
        assert_eq!(
            screen.text_in_block((2, 3), (0, 9)),
            "1       2\r\nab\u{6f22}cd ef"
        );
    }

    #[test]
    fn the_older_ways_to_the_alternate_screen_work() {
        for mode in ["47", "1047"] {
            let (screen, answers) = answering_screen();
            screen.feed(format!("main\x1b[?{mode}h").as_bytes());
            assert!(screen.is_alternate_screen());
            assert_eq!(screen.screen_text().rows[0].text.trim_end(), "");
            screen.feed(format!("\x1b[5;7H\x1b[?{mode}$p\x1b[?{mode}l").as_bytes());
            assert!(!screen.is_alternate_screen());
            assert_eq!(screen.screen_text().rows[0].text.trim_end(), "main");
            screen.feed(b"\x1b[6n");
            assert_eq!(answers(), format!("\x1b[?{mode};1$y\x1b[5;7R"));
        }
        let (screen, answers) = answering_screen();
        screen.feed(b"\x1b[3;4H\x1b[?1048h\x1b[H\x1b[?1048l\x1b[6n");
        assert_eq!(answers(), "\x1b[3;4R");
    }

    #[test]
    fn a_reversed_screen_swaps_the_default_colors() {
        let (screen, _) = answering_screen();
        let colors = || {
            let shown = screen.snapshot();
            (shown.default_fg, shown.default_bg)
        };
        let (fg, bg) = colors();
        screen.feed(b"\x1b[?5h");
        assert_eq!(colors(), (bg, fg));
        screen.feed(b"\x1b[?5l");
        assert_eq!(colors(), (fg, bg));
    }

    #[test]
    fn twenty_one_underlines_twice() {
        let (screen, _) = answering_screen();
        screen.feed(b"\x1b[1;21mx\x1b[0;38;5;21my");
        let inner = screen.inner.lock();
        let row = &inner.term.grid()[Line(0)];
        assert!(
            row[Column(0)]
                .flags
                .contains(Flags::BOLD | Flags::DOUBLE_UNDERLINE)
        );
        assert!(!row[Column(1)].flags.intersects(Flags::ALL_UNDERLINES));
    }

    #[test]
    fn keyboard_modes_are_answered_in_order_and_kept_per_screen() {
        let (screen, answers) = answering_screen();
        screen.feed(b"\x1b[?u\x1b[c");
        assert_eq!(answers(), "\x1b[?0u\x1b[?62;4;22;52c");
        screen.feed(b"\x1b[>1u\x1b[?");
        screen.feed(b"u");
        assert_eq!(answers(), "\x1b[?1u");
        screen.feed(b"\x1b[?1049h");
        assert_eq!(screen.keyboard_flags(), 0);
        screen.feed(b"\x1b[>3u");
        assert_eq!(screen.keyboard_flags(), 3);
        screen.feed(b"\x1b[?1049l");
        assert_eq!(screen.keyboard_flags(), 1);
        screen.feed(b"\x1b[<u");
        assert_eq!(screen.keyboard_flags(), 0);
        // More than the emulator's own stack survives.
        screen.feed(&b"\x1b[>1u".repeat(5000));
        assert_eq!(screen.keyboard_flags(), 1);
        screen.feed(b"\x1bc");
        assert_eq!(screen.keyboard_flags(), 0);
        // Restoring the cursor is another sequence.
        screen.feed(b"\x1b[u");
        assert_eq!(answers(), "");
    }

    #[test]
    fn a_command_keeps_its_text_and_output() {
        let screen = VtScreen::new_with_options(20, 4, None, None, None);
        let (root, cwd) = if cfg!(windows) {
            ("/C:", "C:/tmp")
        } else {
            ("", "/tmp")
        };
        for (command, output) in [("ls", "a\r\nb\r\n"), ("echo -n x", "x"), ("true", "")] {
            screen
                .feed(format!("\x1b]7;file://localhost{root}/tmp\x07\x1b]133;A\x07$ ").as_bytes());
            screen.feed(format!("{command}\r\n").as_bytes());
            screen.feed(format!("\x1b]133;C;cmdline_url={command}\x07{output}").as_bytes());
            screen.feed(b"\x1b]133;D;0\x07");
        }
        let blocks = screen.command_blocks();
        assert_eq!(blocks[1].command.as_deref(), Some("echo -n x"));
        assert_eq!(blocks[1].cwd.as_deref(), Some(cwd));
        assert!(blocks[1].started_at.is_some() && blocks[1].duration_ms.is_some());
        assert_eq!(screen.command_output(Some(1)).as_deref(), Some("a\nb"));
        // The next prompt is on the same row, and is not output.
        assert_eq!(screen.command_output(Some(3)).as_deref(), Some("x"));
        assert_eq!(screen.command_output(None), None);
        assert!(screen.scroll_to_command(false));
        assert!(screen.scroll_to_command(true) || screen.scrollbar().unwrap().offset > 0);
    }

    #[test]
    fn program_statuses_follow_the_shell() {
        let (screen, answers) = answering_screen();
        screen.feed(b"\x1b]7501;?\x1b\\\x1b[c");
        assert!(answers().starts_with("\x1b]7501;?:states=idle,working"));
        screen.feed(b"\x1b]7501;state=blocked:kind=question:app=claude-code\x07");
        let (status, _) = screen.program_status();
        assert_eq!(status.unwrap().app.as_deref(), Some("claude-code"));
        let events = screen.drain_events().events;
        assert!(matches!(
            events.last().map(|event| &event.kind),
            Some(TerminalEventKind::ProgramStatus { programs }) if programs.len() == 1
        ));
        screen.feed(b"\x1b]133;A\x07");
        assert_eq!(screen.program_status().0, None);
        screen.feed(b"\x1b]7501;state=done\x07\x1b]133;A\x07");
        assert!(screen.program_status().0.is_some());
        screen.acknowledge_statuses();
        assert_eq!(screen.program_status().0, None);
    }

    #[test]
    fn capability_questions_are_answered_once() {
        let (screen, answers) = answering_screen();
        screen.feed(b"\x1b[>q");
        assert_eq!(
            answers(),
            format!("\x1bP>|LingXia {}\x1b\\", env!("CARGO_PKG_VERSION"))
        );
        screen.feed(b"\x1b[?2031$p\x1b[?2031h\x1b[?2031$p");
        assert_eq!(answers(), "\x1b[?2031;2$y\x1b[?2031;1$y");
        screen.feed(b"\x1b[1;4:3;38;2;1;2;3;44;58;5;9m\x1bP$qm\x1b\\\x1b[4 q\x1bP$q q\x1b\\");
        assert_eq!(
            answers(),
            "\x1bP1$r0;1;4:3;38:2::1:2:3;44;58:5:9m\x1b\\\x1bP1$r4 q\x1b\\"
        );
        screen.feed(b"\x1bP+q436F;7878\x1b\\");
        assert_eq!(answers(), "\x1bP1+r436F=323536\x1b\\\x1bP0+r7878\x1b\\");
    }

    #[test]
    fn a_program_that_asked_learns_of_sizes_and_the_color_scheme() {
        let (screen, answers) = answering_screen();
        screen.resize(80, 24, 10, 20).unwrap();
        assert_eq!(answers(), "");
        screen.feed(b"\x1b[?2048;2031h");
        assert_eq!(answers(), "\x1b[48;24;80;480;800t");
        screen.resize(100, 30, 10, 20).unwrap();
        screen.resize(100, 30, 10, 20).unwrap();
        assert_eq!(answers(), "\x1b[48;30;100;600;1000t");
        let theme = |shade: u8| ThemeColors::from_ansi16([128; 3], [shade; 3], [[0; 3]; 16]);
        screen.set_theme(theme(255));
        answers();
        screen.set_theme(theme(250));
        assert_eq!(answers(), "");
        screen.set_theme(theme(0));
        assert_eq!(answers(), "\x1b[?997;1n");
        screen.feed(b"\x1b[?996n");
        assert_eq!(answers(), "\x1b[?997;1n");
    }

    #[test]
    fn reports_cell_pixel_size_for_inline_image_clients() {
        let written: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&written);
        let write_pty: PtyWriteCallback = Arc::new(move |bytes: &[u8]| {
            sink.lock().extend_from_slice(bytes);
        });
        let screen = VtScreen::new_with_options(80, 24, None, Some(write_pty), None);
        screen.resize(80, 24, 14, 20).unwrap();
        screen.feed(b"\x1b[");
        screen.feed(b"16t");
        assert_eq!(written.lock().as_slice(), b"\x1b[6;20;14t");
    }

    #[test]
    fn cell_size_query_inside_control_string_is_ignored() {
        let written: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&written);
        let write_pty: PtyWriteCallback = Arc::new(move |bytes: &[u8]| {
            sink.lock().extend_from_slice(bytes);
        });
        let screen = VtScreen::new_with_options(80, 24, None, Some(write_pty), None);

        screen.feed(b"\x1bPignored[16t\x1b\\");

        assert!(written.lock().is_empty());
    }

    #[test]
    fn kitty_graphics_reaches_image_snapshot_and_replies() {
        let written: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&written);
        let write_pty: PtyWriteCallback = Arc::new(move |bytes: &[u8]| {
            sink.lock().extend_from_slice(bytes);
        });
        let screen = VtScreen::new_with_options(8, 2, None, Some(write_pty), None);
        screen.resize(8, 2, 8, 16).unwrap();
        screen.feed(b"x\x1b_Ga=T,f=32,s=1,v=1,i=9,c=1,r=1,C=1;/wAA/w==\x1b\\");

        let snapshot = screen.image_snapshot(0);
        assert!(snapshot.changed);
        assert_eq!(snapshot.images.len(), 1);
        assert_eq!(snapshot.placements.len(), 1);
        assert_eq!(snapshot.placements[0].col, 1);
        assert!(!snapshot.placements[0].alternate_screen);
        assert_eq!(written.lock().as_slice(), b"\x1b_Gi=9;OK\x1b\\");
    }

    #[test]
    fn kitty_snapshot_remains_changed_until_renderer_accepts_generation() {
        let screen = VtScreen::new_with_options(8, 2, None, None, None);
        let initial_generation = screen.image_generation();

        screen.feed(b"\x1b_Ga=T,f=32,s=1,v=1,i=9,c=1,r=1,C=1;/wAA/w==\x1b\\");

        let first = screen.image_snapshot(initial_generation);
        assert!(first.changed);
        assert_eq!(first.placements.len(), 1);
        let repeated = screen.image_snapshot(initial_generation);
        assert!(repeated.changed);
        assert_eq!(repeated.placements.len(), 1);
        assert!(!screen.image_snapshot(first.generation).changed);
    }

    #[test]
    fn clear_screen_removes_physical_kitty_placements() {
        let screen = VtScreen::new_with_options(8, 2, None, None, None);
        screen.resize(8, 2, 8, 16).unwrap();
        screen.feed(b"\x1b_Ga=T,f=32,s=1,v=1,i=9,c=1,r=1,C=1;/wAA/w==\x1b\\");
        let before = screen.image_snapshot(0);
        assert_eq!(before.images.len(), 1);
        assert_eq!(before.placements.len(), 1);

        screen.feed(b"\x1b[2J");

        let cleared = screen.image_snapshot(before.generation);
        assert!(cleared.changed);
        assert_eq!(cleared.images.len(), 1);
        assert!(cleared.placements.is_empty());
    }

    #[test]
    fn home_then_erase_to_end_removes_physical_kitty_placements() {
        let screen = VtScreen::new_with_options(8, 2, None, None, None);
        screen.resize(8, 2, 8, 16).unwrap();
        screen.feed(b"text\x1b_Ga=T,f=32,s=1,v=1,i=9,c=1,r=1,C=1;/wAA/w==\x1b\\");
        let before = screen.image_snapshot(0);

        screen.feed(b"\x1b[H\x1b[J");

        let cleared = screen.image_snapshot(before.generation);
        assert!(cleared.changed);
        assert!(cleared.placements.is_empty());
    }

    #[test]
    fn partial_erase_to_end_keeps_physical_kitty_placements() {
        let screen = VtScreen::new_with_options(8, 2, None, None, None);
        screen.resize(8, 2, 8, 16).unwrap();
        screen.feed(b"text\x1b_Ga=T,f=32,s=1,v=1,i=9,c=1,r=1,C=1;/wAA/w==\x1b\\");
        let before = screen.image_snapshot(0);

        screen.feed(b"\x1b[J");

        let unchanged = screen.image_snapshot(before.generation);
        assert!(!unchanged.changed);
        assert_eq!(screen.image_snapshot(0).placements.len(), 1);
    }

    #[test]
    fn conpty_console_clear_removes_physical_kitty_placements() {
        let screen = VtScreen::new_with_options(8, 2, None, None, None);
        screen.resize(8, 2, 8, 16).unwrap();
        screen.feed(b"text\x1b_Ga=T,f=32,s=1,v=1,i=9,c=1,r=1,C=1;/wAA/w==\x1b\\");
        let before = screen.image_snapshot(0);

        screen.feed(b"\x1b[H\x1b[K\r\n\x1b[K\x1b[H\x1b[3J");

        let cleared = screen.image_snapshot(before.generation);
        assert!(cleared.changed);
        assert!(cleared.placements.is_empty());
    }

    #[test]
    fn clear_screen_preserves_following_kitty_placement() {
        let screen = VtScreen::new_with_options(8, 2, None, None, None);
        screen.resize(8, 2, 8, 16).unwrap();
        screen.feed(
            b"\x1b_Ga=T,f=32,s=1,v=1,i=9,c=1,r=1,C=1;/wAA/w==\x1b\\\
              \x1b[2J\
              \x1b_Ga=T,f=32,s=1,v=1,i=10,c=1,r=1,C=1;/wAA/w==\x1b\\",
        );

        let snapshot = screen.image_snapshot(0);
        assert_eq!(snapshot.placements.len(), 1);
        assert_eq!(snapshot.placements[0].image_id, 10);
    }

    #[test]
    fn unicode_placeholder_preserves_ansi_image_id() {
        let screen = VtScreen::new_with_options(4, 1, None, None, None);
        screen.feed("\x1b[91m\u{10EEEE}".as_bytes());

        let frame = changed(screen.frame(0));
        assert_eq!(frame.cells[0].fg >> 8, 9);
    }

    #[test]
    fn kitty_placement_scrolls_with_alternate_screen_content() {
        let screen = VtScreen::new_with_options(8, 4, None, None, None);
        screen.resize(8, 4, 8, 16).unwrap();
        screen.feed(b"\x1b[?1049h\x1b[H\x1b_Ga=T,f=32,s=1,v=1,i=9,c=2,r=2,C=1;/wAA/w==\x1b\\");
        let first = screen.image_snapshot(0);
        assert_eq!(first.placements[0].line, 0);
        assert!(first.placements[0].alternate_screen);

        screen.feed(b"\r\n\r\n\r\n\r\n");
        let scrolled = screen.image_snapshot(first.generation);
        assert!(scrolled.changed);
        assert_eq!(scrolled.placements[0].line, -1);
    }

    #[test]
    fn kitty_placement_scroll_uses_cursor_position_before_linefeed() {
        let screen = VtScreen::new_with_options(8, 4, None, None, None);
        screen.resize(8, 4, 8, 16).unwrap();
        screen.feed(b"\x1b[?1049h\x1b[H\x1b_Ga=T,f=32,s=1,v=1,i=9,c=2,r=2,C=1;/wAA/w==\x1b\\");
        let first = screen.image_snapshot(0);

        // Full-screen TUIs commonly move to the last row and emit the linefeed
        // in one PTY write while redrawing after a resize.
        screen.feed(b"\x1b[3B\r\n");

        let scrolled = screen.image_snapshot(first.generation);
        assert!(scrolled.changed);
        assert_eq!(scrolled.placements[0].line, -1);
    }

    #[test]
    fn control_string_linefeed_does_not_scroll_kitty_placement() {
        let screen = VtScreen::new_with_options(8, 4, None, None, None);
        screen.resize(8, 4, 8, 16).unwrap();
        screen
            .feed(b"\x1b[?1049h\x1b[H\x1b_Ga=T,f=32,s=1,v=1,i=9,c=2,r=2,C=1;/wAA/w==\x1b\\\x1b[3B");
        let first = screen.image_snapshot(0);

        screen.feed(b"\x1bPignored\ncontent\x1b\\");

        let unchanged = screen.image_snapshot(first.generation);
        assert!(!unchanged.changed);
        assert_eq!(screen.image_snapshot(0).placements[0].line, 0);
    }

    #[test]
    fn kitty_no_move_placement_respects_tui_reserved_rows() {
        let screen = VtScreen::new_with_options(20, 12, None, None, None);
        screen.resize(20, 12, 8, 16).unwrap();
        screen.feed(
            b"\x1b[?1049h\x1b[H\n\n\n\n\x1b[4A\x1b_Ga=T,f=32,s=1,v=1,i=9,c=6,r=5,C=1;/wAA/w==\x1b\\\x1b[4B\r\nAFTER_IMAGE",
        );
        let images = screen.image_snapshot(0);
        assert_eq!(images.placements[0].line, 0);
        let snapshot = screen.snapshot();
        let after_row = snapshot
            .cells
            .chunks(snapshot.cols as usize)
            .position(|row| row.iter().any(|cell| cell.text == "A"))
            .expect("AFTER_IMAGE row");
        assert_eq!(after_row, 5);
        assert!(after_row as i64 >= i64::from(images.placements[0].rows));
    }

    #[test]
    fn chunked_kitty_placement_preserves_following_cursor_movement() {
        let screen = VtScreen::new_with_options(20, 12, None, None, None);
        screen.resize(20, 12, 8, 16).unwrap();
        for chunk in [
            b"\x1b[?1049h\x1b[H\n\n\n\n\x1b[4A\x1b_Ga=T,f=32,s=1,v=1,i=9,c=6,r=5,C=1,m=1;"
                .as_slice(),
            b"/wAA".as_slice(),
            b"\x1b\\\x1b_Gm=0;/w==\x1b".as_slice(),
            b"\\\x1b[4".as_slice(),
            b"B\r\nAFTER_IMAGE".as_slice(),
        ] {
            screen.feed(chunk);
        }
        let images = screen.image_snapshot(0);
        assert_eq!(images.placements[0].line, 0);
        let snapshot = screen.snapshot();
        let after_row = snapshot
            .cells
            .chunks(snapshot.cols as usize)
            .position(|row| row.iter().any(|cell| cell.text == "A"))
            .expect("AFTER_IMAGE row");
        assert_eq!(after_row, 5);
    }

    #[test]
    fn main_screen_full_redraw_reanchors_image_after_resize() {
        let screen = VtScreen::new_with_options(20, 12, None, None, None);
        screen.resize(20, 12, 8, 16).unwrap();
        let redraw = |image_id: u32| {
            format!(
                "\x1b_Ga=d,d=I,i={image_id},q=2\x1b\\\x1b[2J\x1b[H\x1b[3J\
HEADER\r\n\r\n[image]\r\n\r\n\x1b[2A\
\x1b_Ga=T,f=32,s=1,v=1,i={image_id},c=3,r=3,C=1,q=2;/wAA/w==\x1b\\\x1b[2B\
\r\nERROR\r\n\r\nINPUT"
            )
        };
        screen.feed(redraw(91).as_bytes());

        screen.resize(32, 18, 8, 16).unwrap();
        screen.feed(redraw(92).as_bytes());

        let snapshot = screen.snapshot();
        let image_row = snapshot
            .cells
            .chunks(snapshot.cols as usize)
            .position(|row| {
                row.iter()
                    .map(|cell| cell.text.as_str())
                    .collect::<String>()
                    .contains("[image]")
            })
            .expect("image label row");
        let placement = screen.image_snapshot(0).placements.remove(0);
        let viewport_top = first_row(&screen);
        assert_eq!(placement.line - viewport_top, image_row as i64);
    }

    #[test]
    fn an_image_stays_with_the_text_around_it_when_the_width_changes() {
        let screen = VtScreen::new_with_options(20, 12, None, None, None);
        screen.resize(20, 12, 8, 16).unwrap();
        screen.feed(b"thirty columns of text, wrapped\r\nimage:\r\n");
        screen.feed(b"\x1b_Ga=T,f=32,s=1,v=1,i=91,c=3,r=2,q=2;/wAA/w==\x1b\\\r\nafter");
        let line = |screen: &VtScreen| screen.image_snapshot(0).placements[0].line;
        assert_eq!(line(&screen), 3);

        let generation = screen.image_snapshot(0).generation;
        screen.resize(40, 12, 8, 16).unwrap();
        assert!(screen.image_snapshot(generation).changed);
        assert_eq!(line(&screen), 2);
        screen.resize(10, 12, 8, 16).unwrap();
        assert_eq!(line(&screen), 5);
        screen.resize(10, 5, 8, 16).unwrap();
        assert_eq!(line(&screen), 5);

        // A full-screen program draws anew.
        screen.feed(b"\x1b[?1049h\x1b_Ga=T,f=32,s=1,v=1,i=92,c=3,r=2,q=2;/wAA/w==\x1b\\");
        screen.resize(10, 6, 8, 16).unwrap();
        let placements = screen.image_snapshot(0).placements;
        assert!(placements.iter().all(|placement| placement.image_id == 91));
    }

    #[test]
    fn main_screen_redraw_reanchors_after_small_viewport_scrollback() {
        let screen = VtScreen::new_with_options(194, 12, None, None, None);
        screen.resize(194, 12, 8, 16).unwrap();
        let redraw = |image_id: u32| {
            let mut output = format!("\x1b_Ga=d,d=I,i={image_id},q=2\x1b\\\x1b[2J\x1b[H\x1b[3J");
            for line in 0..15 {
                output.push_str(&format!("HEADER {line}\r\n"));
            }
            output.push_str("[image]\r\n");
            output.push_str(&"\r\n".repeat(8));
            output.push_str("\x1b[8A");
            output.push_str(&format!(
                "\x1b_Ga=T,f=32,s=1,v=1,i={image_id},c=12,r=9,C=1,q=2;/wAA/w==\x1b\\"
            ));
            output.push_str("\x1b[8B\r\nERROR\r\n\r\nINPUT");
            output
        };
        screen.feed(redraw(91).as_bytes());
        assert!(screen.scrollbar().unwrap().total > 12);

        screen.resize(194, 49, 8, 16).unwrap();
        screen.feed(redraw(92).as_bytes());

        let snapshot = screen.snapshot();
        let label_row = snapshot
            .cells
            .chunks(snapshot.cols as usize)
            .position(|row| {
                row.iter()
                    .map(|cell| cell.text.as_str())
                    .collect::<String>()
                    .contains("[image]")
            })
            .expect("image label row");
        let placement = screen.image_snapshot(0).placements.remove(0);
        let viewport_top = first_row(&screen);
        assert_eq!(placement.line - viewport_top, label_row as i64 + 1);
    }

    #[test]
    fn synchronized_redraw_rebases_placement_after_history_is_cleared() {
        let screen = VtScreen::new_with_options(194, 12, None, None, None);
        screen.resize(194, 12, 8, 22).unwrap();
        let redraw = |image_id: u32| {
            format!(
                "\x1b[?2026h\x1b_Ga=d,d=I,i={image_id},q=2\x1b\\\x1b[2J\x1b[H\x1b[3J\
TITLE\r\n\r\n[image]\r\n{}\x1b[8A\
\x1b_Ga=T,f=32,s=1,v=1,i={image_id},c=12,r=9,C=1,q=2;/wAA/w==\x1b\\\
\x1b[8B\r\nERROR\r\n\r\nINPUT\x1b[?2026l",
                "\r\n".repeat(8)
            )
        };
        screen.feed(redraw(91).as_bytes());
        assert!(screen.scrollbar().unwrap().offset > 0);

        screen.resize(194, 49, 8, 22).unwrap();
        let second = redraw(92);
        for chunk in second.as_bytes().chunks(4096) {
            screen.feed(chunk);
        }

        let snapshot = screen.snapshot();
        let label_row = snapshot
            .cells
            .chunks(snapshot.cols as usize)
            .position(|row| {
                row.iter()
                    .map(|cell| cell.text.as_str())
                    .collect::<String>()
                    .contains("[image]")
            })
            .expect("image label row");
        let placement = screen.image_snapshot(0).placements.remove(0);
        let viewport_top = first_row(&screen);
        assert_eq!(placement.line - viewport_top, label_row as i64 + 1);
    }

    #[test]
    fn synchronized_kitty_update_is_not_published_before_esu() {
        let screen = VtScreen::new_with_options(20, 6, None, None, None);
        screen.resize(20, 6, 8, 16).unwrap();
        screen.feed(b"before");
        let first = changed(screen.frame(0));
        let first_image_generation = screen.image_generation();

        screen.feed(
            b"\x1b[?2026h\x1b[2J\x1b[Hafter\r\n\x1b_Ga=T,f=32,s=1,v=1,i=9,c=2,r=2,C=1;/wAA/w==\x1b\\",
        );
        assert!(matches!(
            screen.frame(first.generation),
            FrameUpdate::Unchanged { generation } if generation == first.generation
        ));
        assert_eq!(screen.image_generation(), first_image_generation);
        assert!(!screen.image_snapshot(first_image_generation).changed);

        screen.feed(b"\x1b[?2026l");
        let committed = changed(screen.frame(first.generation));
        assert_eq!(frame_row(&committed, 0).trim_end(), "after");
        assert!(screen.image_generation() > first_image_generation);
        assert_eq!(
            screen
                .image_snapshot(first_image_generation)
                .placements
                .len(),
            1
        );
    }

    #[test]
    fn default_background_cells_carry_alpha_zero_sentinel() {
        let screen = VtScreen::new_with_options(8, 2, None, None, None);
        screen.feed(b"a\x1b[41mb\x1b[0m");
        let snapshot = screen.snapshot();
        let plain = snapshot
            .cells
            .iter()
            .find(|cell| cell.text == "a")
            .expect("plain cell");
        assert_eq!(plain.bg & 0xff, 0, "default bg keeps alpha 0");
        let red = snapshot
            .cells
            .iter()
            .find(|cell| cell.text == "b")
            .expect("styled cell");
        assert_eq!(red.bg & 0xff, 0xff, "explicit bg is opaque");
    }

    #[test]
    fn semantic_events_flow_from_osc_sequences() {
        let screen = VtScreen::new_with_options(20, 3, None, None, None);
        screen.feed(b"pwd \x1b]7;file:///tmp/work\x07");
        screen.feed(b"\x1b]9;4;1;40\x07");
        screen.feed(b"\x1b]9;build finished\x07");
        screen.feed(b"\x1b]133;A\x1b\\\x1b]133;D;3\x07");
        screen.feed(b"\x1b]0;new title\x07");
        screen.feed(b"\x07"); // bell
        screen.feed(b"\x1b]52;c;aGVsbG8=\x07");

        let batch = screen.drain_events();
        let kinds: Vec<&TerminalEventKind> = batch.events.iter().map(|event| &event.kind).collect();
        assert!(
            kinds.contains(&&TerminalEventKind::Cwd {
                path: "/tmp/work".to_string()
            }),
            "cwd event: {kinds:?}"
        );
        assert!(
            kinds.contains(&&TerminalEventKind::Progress {
                state: TerminalProgressState::Running,
                percent: Some(40)
            }),
            "progress event: {kinds:?}"
        );
        assert!(
            kinds.contains(&&TerminalEventKind::Notification {
                title: None,
                body: "build finished".to_string()
            }),
            "notification event: {kinds:?}"
        );
        assert!(
            kinds.contains(&&TerminalEventKind::CommandFinished {
                line: 0,
                exit_code: Some(3),
                command: None,
                cwd: None,
                duration_ms: None,
            }),
            "command finished with grid line: {kinds:?}"
        );
        assert!(
            kinds.contains(&&TerminalEventKind::Title {
                title: Some("new title".to_string())
            }),
            "title event: {kinds:?}"
        );
        assert!(kinds.contains(&&TerminalEventKind::Bell), "bell: {kinds:?}");
        assert!(
            kinds.contains(&&TerminalEventKind::ClipboardStore {
                clipboard: "clipboard".to_string(),
                text: "hello".to_string()
            }),
            "clipboard store decoded: {kinds:?}"
        );

        // Sequences are monotonic and the queue is empty after drain.
        let seqs: Vec<u64> = batch.events.iter().map(|event| event.seq).collect();
        assert!(seqs.windows(2).all(|pair| pair[1] > pair[0]));
        assert_eq!(batch.next_seq as usize, batch.events.len());
        assert!(screen.drain_events().events.is_empty());
    }

    #[test]
    fn semantic_marks_track_absolute_grid_lines() {
        let screen = VtScreen::new_with_options(10, 2, None, None, None);
        // Push two lines into scrollback, then mark the prompt.
        screen.feed(b"one\r\ntwo\r\nthree\r\n");
        screen.feed(b"\x1b]133;A\x07");
        let batch = screen.drain_events();
        let mark = batch
            .events
            .iter()
            .find_map(|event| match event.kind {
                TerminalEventKind::PromptStart { line } => Some(line),
                _ => None,
            })
            .expect("prompt mark");
        // Two lines scrolled into history; the cursor sits on screen
        // row 1, so the prompt line is absolute line 3.
        assert_eq!(mark, 3);
    }

    #[test]
    fn the_cursor_blinks_if_the_user_or_the_program_wants_it() {
        let (screen, _) = answering_screen();
        let blinks = || screen.snapshot().cursor.blinking;
        assert!(!blinks());
        screen.feed(b"\x1b[5 q");
        assert!(blinks());
        screen.feed(b"\x1b[6 q");
        assert!(!blinks());
        screen.feed(b"\x1b[0 q");
        screen.set_default_cursor(TerminalCursorStyle::Bar, true);
        assert!(blinks());

        let blink = |ms| cursor_blink(Duration::from_millis(ms));
        assert_eq!(blink(500), (true, Some(Duration::from_millis(30))));
        assert_eq!(blink(530), (false, Some(Duration::from_millis(530))));
        assert_eq!(blink(60_000), (true, None));
    }

    #[test]
    fn a_program_can_color_the_cursor_and_ask_which_color_it_has() {
        let (screen, answers) = answering_screen();
        assert_eq!(screen.snapshot().cursor.color, 0);
        screen.feed(b"\x1b]12;#123456\x07\x1b]12;?\x07");
        assert_eq!(screen.snapshot().cursor.color, 0x123456ff);
        assert_eq!(answers(), "\x1b]12;rgb:1212/3434/5656\x07");
        screen.feed(b"\x1b]112\x07");
        assert_eq!(screen.snapshot().cursor.color, 0);
    }

    #[test]
    fn a_word_or_line_is_found_across_the_rows_it_wraps_over() {
        use TerminalSelectionUnit::{Line, Word};
        let screen = VtScreen::new_with_options(10, 4, None, None, Some(100));
        screen.feed("ls src/long/a.rs (x)\r\n".as_bytes());
        screen.feed("日本 ab\r\nend".as_bytes());
        // "ls src/lon" and "g/a.rs (x)"
        assert_eq!(screen.unit_at(0, 0, Word), Some(((0, 0), (0, 2))));
        assert_eq!(screen.unit_at(0, 5, Word), Some(((0, 3), (1, 6))));
        assert_eq!(screen.unit_at(1, 2, Word), Some(((0, 3), (1, 6))));
        assert_eq!(screen.unit_at(1, 7, Word), Some(((1, 7), (1, 8))));
        assert_eq!(screen.unit_at(0, 2, Word), None);
        assert_eq!(screen.unit_at(1, 0, Line), Some(((0, 0), (1, 10))));
        let line = screen.first_line() + 2;
        assert_eq!(screen.unit_at(line, 1, Word), Some(((line, 0), (line, 4))));
        assert_eq!(screen.unit_at(line, 5, Word), Some(((line, 5), (line, 7))));
        assert_eq!(screen.unit_at(line, 0, Line), Some(((line, 0), (line, 10))));
        assert_eq!(screen.unit_at(99, 0, Word), None);
    }

    #[test]
    fn command_blocks_follow_semantic_marks() {
        let screen = VtScreen::new_with_options(10, 3, None, None, None);
        screen.feed(b"\x1b]133;A\x07prompt$ \x1b]133;B\x07ls\r\n");
        screen.feed(b"\x1b]133;C\x07file1 file2\r\n");
        screen.feed(b"\x1b]133;D;2\x07");
        screen.feed(b"\x1b]133;A\x07prompt$ ");

        let blocks = screen.command_blocks();
        assert_eq!(blocks.len(), 2, "one completed + one open: {blocks:?}");
        let first = &blocks[0];
        assert_eq!(first.prompt_line, 0);
        assert_eq!(first.input_line, Some(0));
        assert!(
            first.output_line >= first.input_line,
            "output follows input: {first:?}"
        );
        assert!(
            first.end_line >= first.output_line,
            "block ends after output: {first:?}"
        );
        assert_eq!(first.exit_code, Some(2));
        let second = &blocks[1];
        assert!(second.end_line.is_none(), "second block still open");
        assert!(
            second.prompt_line >= first.end_line.unwrap_or(0),
            "next prompt follows the completed block: {blocks:?}"
        );
    }

    /// The first visible row, numbered from the start of the session.
    fn first_row(screen: &VtScreen) -> i64 {
        let evicted = screen.inner.lock().evicted;
        evicted + screen.scrollbar().unwrap().offset as i64
    }

    /// The text on the row a block's prompt is on.
    fn prompts(screen: &VtScreen) -> Vec<String> {
        screen
            .command_blocks()
            .iter()
            .map(|block| {
                screen.text_in_range((block.prompt_line, 0), (block.prompt_line, u16::MAX))
            })
            .collect()
    }

    fn run_command(screen: &VtScreen, name: &str, rows: usize) {
        screen.feed(format!("\x1b]133;A\x07$ {name}\r\n\x1b]133;C\x07").as_bytes());
        for row in 0..rows {
            screen.feed(format!("{name}-{row}\r\n").as_bytes());
        }
        screen.feed(b"\x1b]133;D;0\x07");
    }

    #[test]
    fn command_blocks_keep_their_rows_past_the_history_limit() {
        let screen = VtScreen::new_with_options(20, 4, None, None, Some(30));
        run_command(&screen, "first", 3);
        run_command(&screen, "second", 10);
        run_command(&screen, "third", 21);
        assert_eq!(prompts(&screen), ["$ second", "$ third"]);
    }

    #[test]
    fn command_blocks_follow_a_change_of_width_and_an_erased_history() {
        let screen = VtScreen::new_with_options(20, 4, None, None, None);
        screen.feed(b"a line that wraps once the terminal is narrow\r\n");
        run_command(&screen, "first", 3);
        run_command(&screen, "second", 3);
        screen.resize(8, 4, 8, 16).unwrap();
        assert_eq!(prompts(&screen), ["$ first", "$ second"]);
        screen.feed(b"\x1b[3J");
        run_command(&screen, "third", 1);
        assert_eq!(prompts(&screen).last().unwrap(), "$ third");
    }

    #[test]
    fn an_image_keeps_its_row_past_the_history_limit() {
        let screen = VtScreen::new_with_options(20, 4, None, None, Some(10));
        for row in 0..30 {
            screen.feed(format!("{row}\r\n").as_bytes());
        }
        screen.feed(b"\x1b_Ga=T,f=32,s=1,v=1,i=9,c=1,r=1,C=1;/wAA/w==\x1b\\image\r\nnext\r\nlast");
        let FrameUpdate::Changed(frame) = screen.frame(0) else {
            panic!("a first frame");
        };
        let placement = screen.image_snapshot(0).placements[0].clone();
        let line = placement.line - frame.first_line;
        assert_eq!(screen.text_in_range((line, 0), (line, 20)), "image");
    }

    #[test]
    fn an_image_at_the_bottom_scrolls_and_leaves_the_cursor_after_it() {
        let screen = VtScreen::new_with_options(20, 4, None, None, None);
        screen.feed(b"1\r\n2\r\n3\r\n\x1b_Ga=T,f=32,s=1,v=1,i=9,c=2,r=3;/wAA/w==\x1b\\x");
        let snapshot = screen.image_snapshot(0);
        let first = screen.scrollbar().unwrap().offset as i64;
        let placement = &snapshot.placements[0];
        assert!(placement.line >= first, "the whole image is on the screen");
        assert!(placement.line + i64::from(placement.rows) <= first + 4);
        screen.feed(b"\x1bc");
        assert!(screen.image_snapshot(0).placements.is_empty());
    }

    /// What bash 3.2 writes for each `(echoed, output, command)`, after a prompt.
    fn old_bash(cols: u16, steps: &[(&str, &str, &str)]) -> Vec<Option<String>> {
        let screen = VtScreen::new_with_options(cols, 8, None, None, None);
        screen.feed(b"before\r\n\x1b]133;A\x1b\\");
        let mut outputs = Vec::new();
        for (echoed, output, command) in steps {
            let echoed = echoed
                .replace("<B>", "\x1b]133;B\x1b\\")
                .replace("<PS2>", "> \x1b]133;B;k=s\x1b\\");
            screen.feed(format!("{echoed}\r\n{output}").as_bytes());
            let end = format!("\x1b]133;D;0;cmdline_url={command}\x1b\\\x1b]133;A\x1b\\");
            screen.feed(end.as_bytes());
            assert!(screen.at_prompt());
            let blocks = screen.command_blocks();
            let text = crate::osc::percent_decode(command.as_bytes());
            assert_eq!(blocks[blocks.len() - 2].command, text);
            outputs.push(screen.command_output(None));
        }
        outputs
    }

    #[test]
    fn output_starts_below_the_last_input_if_the_shell_marks_no_output() {
        let output = |cols, echoed: &str, output: &str, command: &str| {
            old_bash(cols, &[(echoed, output, command)])
                .remove(0)
                .unwrap_or_default()
        };
        assert_eq!(output(40, "$ <B>echo hi", "hi\r\n", "echo hi"), "hi");
        assert_eq!(
            output(
                40,
                "$ <B>(echo a; echo b)",
                "a\r\nb\r\n",
                "(echo a%3B echo b)"
            ),
            "a\nb"
        );
        assert_eq!(output(40, "$ <B>true", "", "true"), "");
        let wrapped = "sixteen chars $ <B>echo \r one two three";
        assert_eq!(
            output(20, wrapped, "one two three\r\n", "echo one two three"),
            "one two three"
        );
        // Just as wide as the screen.
        let full = "P> <B>seq 3 #xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx \r\x1b[A";
        let command = "seq 3 #xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx";
        assert_eq!(output(40, full, "1\r\n2\r\n3\r\n", command), "1\n2\n3");
        let full = "$ <B>echo 1234567890123 \r\x1b[A";
        assert_eq!(
            output(20, full, "1234567890123\r\n", "echo 1234567890123"),
            "1234567890123"
        );
        assert_eq!(
            output(20, &full.replace("echo", "true"), "", "true 1234567890123"),
            ""
        );
        // Bash prints what it took from the history.
        assert_eq!(output(40, "$ <B>!!", "echo hi\r\nhi\r\n", "echo hi"), "hi");
        assert_eq!(
            output(40, "$ <B>echo !$ x", "echo hi x\r\nhi x\r\n", "echo hi x"),
            "hi x"
        );
        assert_eq!(output(40, "$ <B>cat f", "cat f\r\n", "cat f"), "cat f");
        // Return pressed in the first of two rows: readline goes down by itself.
        let long = "$ <B>echo aaaaaaaaaa bb \rbbbbbbbb\x1b[A\r$ <B>\r\n";
        assert_eq!(output(20, long, "x\r\n", "echo aaaaaaaaaa bbbbbbbbbb"), "x");
        assert_eq!(
            output(40, "~/tools\r\r\n$ <B>ls", "aa1\taa2\r\n", "ls"),
            "aa1\taa2"
        );
        // No prompt, and output that ends as the command does.
        assert_eq!(
            output(40, "<B>echo hi", "x echo hi\r\n", "echo hi"),
            "x echo hi"
        );
        // Ctrl-L, and a list of completions.
        assert_eq!(
            output(40, "$ <B>echo l\x1b[H\x1b[2J$ <B>echo l", "l\r\n", "echo l"),
            "l"
        );
        let completed = "$ <B>ls aa\x07\r\naa1/ aa2/ \r\n$ <B>ls aa1";
        assert_eq!(output(40, completed, "x\r\n", "ls aa1"), "x");
    }

    #[test]
    fn output_starts_below_every_line_of_the_command() {
        let output = |echoed: &str, output: &str, command: &str| {
            old_bash(40, &[(echoed, output, command)]).remove(0)
        };
        let some = |text: &str| Some(text.to_string());
        let two = "echo \"a%0Ab\"";
        assert_eq!(
            output("$ <B>echo \"a\r\n<PS2>b\"", "a\r\nb\r\n", two),
            some("a\nb")
        );
        let here = "$ <B>cat <<EOF\r\n<PS2>one\r\n<PS2>EOF";
        assert_eq!(output(here, "one\r\n", "cat <<EOF"), some("one"));
        let joined = "for i in 1%3B do echo $i%3B done";
        let typed = "$ <B>for i in 1\r\n<PS2>do echo $i\r\n<PS2>done";
        assert_eq!(output(typed, "1\r\n", joined), some("1"));
        // Just as wide as the screen, and joined in the history.
        let full = format!(
            "$ <B>for i in 1 2\r\n<PS2>do echo $i\r\n<PS2>done #{} \r\x1b[A",
            "x".repeat(32)
        );
        let joined = format!("for i in 1 2%3B do echo $i%3B done #{}", "x".repeat(32));
        assert_eq!(output(&full, "1\r\n2\r\n", &joined), None);
        // Given up with Ctrl-C.
        assert_eq!(output("$ <B>echo \"x\r\n<PS2>", "", "echo \"x"), None);
        // Recalled from the history, its lines come at once: no telling where they end.
        assert_eq!(output("$ <B>echo \"a\r\n\rb\"", "a\r\nb\r\n", two), None);
        let redrawn = "$ <B>echo \"a\r\n\rb\"\x1b[H\x1b[2J$ <B>echo \"a\r\n\rb\"";
        assert_eq!(output(redrawn, "a\r\nb\r\n", two), None);
    }

    #[test]
    fn what_the_kernel_echoed_before_the_prompt_is_no_output() {
        let outputs = old_bash(
            40,
            &[
                (
                    "$ <B>sleep 1; printf abc",
                    "echo hi\r\nabc",
                    "sleep 1%3B printf abc",
                ),
                ("$ <B>echo hi", "hi\r\n", "echo hi"),
                // Typed after the output without a line end, while a slow prompt is made.
                ("$ <B>printf abc", "abc", "printf abc"),
                ("echo hi\r\n~/top\r\r\n$ <B>echo hi", "hi\r\n", "echo hi"),
            ],
        );
        let some = |text: &str| Some(text.to_string());
        assert_eq!(
            outputs,
            [some("echo hi\nabc"), some("hi"), some("abc"), some("hi")]
        );
    }

    #[test]
    fn the_last_input_keeps_its_row() {
        const START: &[u8] = b"\x1b]133;A\x07a long prompt $ \x1b]133;B\x07echo x\r\n";
        const END: &[u8] = b"out\r\n\x1b]133;D;0;cmdline_url=echo x\x07";
        let out = Some("out".to_string());
        // Narrower and wider again while the command runs.
        let screen = VtScreen::new_with_options(30, 4, None, None, Some(30));
        screen.feed(START);
        screen.resize(8, 4, 8, 16).unwrap();
        screen.feed(END);
        assert_eq!(screen.command_output(None), out);
        screen.resize(30, 4, 8, 16).unwrap();
        assert_eq!(screen.command_output(None), out);
        // A full-screen program with marks of its own.
        screen.feed(START);
        screen.feed(b"\x1b[?1049h\r\n\x1b]133;B;k=s\x07\x1b[?1049l");
        screen.feed(END);
        assert_eq!(screen.command_output(None), out);
        // Cleared at the prompt, which is then drawn again.
        screen.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07\x1b[H\x1b[2J\x1b[3J");
        screen.feed(b"\x1b[H\x1b[2J$ \x1b]133;B\x07echo x\r\n");
        screen.feed(END);
        assert_eq!(screen.command_output(None), out);
        // Gone from the history.
        screen.feed(START);
        screen.feed(&b"row\r\n".repeat(50));
        screen.feed(END);
        assert_eq!(screen.command_blocks().last().unwrap().output_line, None);
    }

    #[test]
    fn a_shells_own_marks_are_left_alone() {
        let screen = VtScreen::new_with_options(40, 6, None, None, None);
        // `C` wins.
        screen.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07x\r\n\r\n\x1b]133;C;cmdline_url=x\x07y\r\n");
        screen.feed(b"\x1b]133;D;0;cmdline_url=z\x07");
        // One that marks the input, and says neither where output starts nor what was typed.
        screen.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07x\r\ny\r\n\x1b]133;D;0\x07");
        let blocks = screen.command_blocks();
        assert_eq!(blocks[0].output_line, Some(2));
        assert_eq!(blocks[0].command.as_deref(), Some("x"));
        assert_eq!((blocks[1].output_line, &blocks[1].command), (None, &None));
    }

    #[test]
    fn a_command_ends_once() {
        let screen = VtScreen::new_with_options(20, 4, None, None, None);
        screen.feed(b"\x1b]133;A\x07$ \x1b]133;C\x07x\r\n");
        // Fish's own mark, then the script's.
        screen.feed(b"\x1b]133;D;3\x07\x1b]133;D;0\x07\x1b]133;A\x07\x1b]133;A\x07$ ");
        let ended: Vec<_> = screen
            .drain_events()
            .events
            .into_iter()
            .filter_map(|event| match event.kind {
                TerminalEventKind::CommandFinished { exit_code, .. } => Some(exit_code),
                _ => None,
            })
            .collect();
        assert_eq!(ended, [Some(3)]);
        let blocks = screen.command_blocks();
        assert_eq!(blocks.first().unwrap().exit_code, Some(3));
    }

    #[test]
    fn a_cell_keeps_a_bounded_number_of_combining_characters() {
        let screen = VtScreen::new_with_options(10, 2, None, None, None);
        screen.feed("e\u{301}\u{302} \x1b[4mx".as_bytes());
        screen.feed("\u{301}".repeat(100_000).as_bytes());
        let marks = |col| {
            let inner = screen.inner.lock();
            inner.term.grid()[Line(0)][Column(col)]
                .zerowidth()
                .map_or(0, <[char]>::len)
        };
        assert_eq!(marks(0), 2);
        assert!(marks(2) < COMBINING_CHECK_CHARS + HISTORY_CHECK_BYTES);
    }

    #[test]
    fn osc8_hyperlinks_reach_cells_and_ranges() {
        let screen = VtScreen::new_with_options(20, 2, None, None, None);
        screen.feed(b"\x1b]8;;https://example.com\x07link text\x1b]8;;\x07 plain");
        let snapshot = screen.snapshot();
        let linked: Vec<&Cell> = snapshot
            .cells
            .iter()
            .filter(|cell| cell.hyperlink.is_some())
            .collect();
        assert_eq!(linked.len(), 9, "'link text' cells carry the URI");
        assert_eq!(linked[0].hyperlink.as_deref(), Some("https://example.com"));

        let probe = screen.link_probe(0, 5).expect("a cell with text");
        assert_eq!(
            probe.declared,
            Some(("https://example.com".to_string(), 0..9))
        );
        let probe = screen.link_probe(0, 12).expect("a cell with text");
        assert_eq!(probe.declared, None);
    }

    #[test]
    fn a_link_probe_joins_wrapped_rows_in_scrollback() {
        let screen = VtScreen::new_with_options(10, 2, None, None, None);
        screen.feed("中 https://example.com/long  \r\nnext\r\nlast".as_bytes());
        // The URL runs over rows 0 to 2, two of them above the screen.
        for (line, col) in [(0, 5), (1, 0), (2, 2)] {
            let link = screen.link_probe(line, col).unwrap().resolve().unwrap();
            assert_eq!(
                link.target,
                crate::TerminalLinkTarget::Url {
                    scheme: "https".to_string(),
                    url: "https://example.com/long".to_string(),
                }
            );
            let spans: Vec<_> = link
                .spans
                .iter()
                .map(|span| (span.line, span.start_col, span.end_col))
                .collect();
            assert_eq!(spans, [(0, 3, 10), (1, 0, 10), (2, 0, 7)]);
        }
        // Both halves of a wide character are that character; blanks past the text are nothing.
        assert_eq!(screen.link_probe(0, 1).unwrap().at, 0);
        assert!(screen.link_probe(3, 8).is_none());
        assert!(screen.link_probe(9, 0).is_none());
    }

    #[test]
    fn cell_styles_cover_the_sgr_surface() {
        let screen = VtScreen::new_with_options(20, 2, None, None, None);
        // Curly underline in red, strike, then a concealed run.
        screen.feed(b"\x1b[4:3m\x1b[58;2;255;0;0mU\x1b[m\x1b[9mS\x1b[m\x1b[8mhide\x1b[m");
        let snapshot = screen.snapshot();

        let underlined = &snapshot.cells[0];
        assert_eq!(underlined.text, "U");
        assert_eq!(underlined.underline, UnderlineStyle::Curly);
        assert_ne!(underlined.attrs & ATTR_UNDERLINE, 0, "style-agnostic bit");
        assert_eq!(underlined.underline_color, Some(0xFF0000FF));

        let struck = &snapshot.cells[1];
        assert_eq!(struck.text, "S");
        assert_ne!(struck.attrs & ATTR_STRIKE, 0);
        assert_eq!(struck.underline, UnderlineStyle::None);

        // Concealed cells keep their columns and styling but no text.
        let hidden: Vec<&Cell> = snapshot.cells[2..6].iter().collect();
        assert_eq!(hidden.len(), 4);
        assert!(
            hidden
                .iter()
                .all(|cell| cell.text.is_empty() && cell.attrs & ATTR_HIDDEN != 0),
            "hidden run: {hidden:?}"
        );
    }

    #[test]
    fn underline_styles_map_to_their_sgr() {
        for (sgr, expected) in [
            ("\x1b[4m", UnderlineStyle::Single),
            // SGR 21 is cancel-bold in this stack, not double underline.
            ("\x1b[4:2m", UnderlineStyle::Double),
            ("\x1b[4:3m", UnderlineStyle::Curly),
            ("\x1b[4:4m", UnderlineStyle::Dotted),
            ("\x1b[4:5m", UnderlineStyle::Dashed),
            ("\x1b[24m", UnderlineStyle::None),
        ] {
            let screen = VtScreen::new_with_options(4, 1, None, None, None);
            screen.feed(format!("{sgr}x").as_bytes());
            assert_eq!(
                screen.snapshot().cells[0].underline,
                expected,
                "underline style for {sgr:?}"
            );
        }
    }

    #[test]
    fn progress_follows_osc94_reports() {
        let screen = VtScreen::new_with_options(20, 3, None, None, None);
        assert_eq!(screen.activity().progress, TerminalProgress::default());

        screen.feed(b"\x1b]9;4;1;40\x07");
        assert_eq!(
            screen.activity().progress,
            TerminalProgress {
                state: TerminalProgressState::Running,
                percent: Some(40),
            }
        );

        screen.feed(b"\x1b]9;4;4;60\x07");
        assert_eq!(
            screen.activity().progress,
            TerminalProgress {
                state: TerminalProgressState::Paused,
                percent: Some(60),
            }
        );

        screen.feed(b"\x1b]9;4;1;100\x07");
        assert_eq!(
            screen.activity().progress.state,
            TerminalProgressState::Succeeded,
            "a full progress bar is the protocol's completion signal"
        );

        screen.feed(b"\x1b]9;4;2;\x07");
        assert_eq!(
            screen.activity().progress.state,
            TerminalProgressState::Failed
        );

        screen.feed(b"\x1b]9;4;0;\x07");
        assert_eq!(screen.activity().progress, TerminalProgress::default());
    }

    #[test]
    fn reported_progress_is_the_status_of_a_program_that_has_no_other() {
        let (screen, _) = answering_screen();
        let shown = || {
            let status = screen.program_status().0;
            status.map(|status| (status.state, status.progress))
        };
        screen.feed(b"\x1b]133;C\x07");
        assert_eq!(shown(), None, "a command alone reports nothing");
        let before = screen.program_status().1;
        screen.feed(b"\x1b]9;4;1;40\x07");
        assert_eq!(shown(), Some((ProgramState::Working, Some(40))));
        assert!(screen.program_status().1 > before);
        screen.feed(b"\x1b]9;4;2\x07");
        assert_eq!(shown(), Some((ProgramState::Error, None)));
        screen.feed(b"\x1b]133;D;1\x07");
        assert_eq!(shown(), None);

        // Without shell integration it does not stay for ever.
        screen.feed(b"\x1b]9;4;1;40\x07");
        let before = screen.program_status().1;
        screen.inner.lock().progress_at = Instant::now() - Duration::from_secs(20);
        assert_eq!(shown(), None);
        assert!(screen.program_status().1 > before);
    }

    #[test]
    fn progress_falls_back_to_command_boundaries() {
        let screen = VtScreen::new_with_options(20, 3, None, None, None);
        screen.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07build\r\n");
        assert_eq!(
            screen.activity().progress.state,
            TerminalProgressState::Idle,
            "typing at the prompt is not a running command"
        );

        screen.feed(b"\x1b]133;C\x07working\r\n");
        assert_eq!(
            screen.activity().progress,
            TerminalProgress {
                state: TerminalProgressState::Running,
                percent: None,
            },
            "a command with no progress reports is indeterminate"
        );

        // A command that reports OSC 9;4 keeps ownership of the state...
        screen.feed(b"\x1b]9;4;1;30\x07");
        assert_eq!(screen.activity().progress.percent, Some(30));
        // ...until it finishes, where the exit code wins.
        screen.feed(b"\x1b]133;D;1\x07");
        assert_eq!(
            screen.activity(),
            TerminalActivity {
                progress: TerminalProgress {
                    state: TerminalProgressState::Failed,
                    percent: None,
                },
                last_exit_code: Some(1),
                bells: 0,
                notifications: 0,
            }
        );

        // The next command starts clean rather than inheriting state.
        screen.feed(b"\x1b]133;A\x07$ \x1b]133;C\x07\x1b]133;D;0\x07");
        assert_eq!(
            screen.activity().progress.state,
            TerminalProgressState::Succeeded
        );

        // Without an exit code the command finished with an unknown
        // outcome; that is idle, not success.
        screen.feed(b"\x1b]133;C\x07\x1b]133;D\x07");
        assert_eq!(
            screen.activity().progress.state,
            TerminalProgressState::Idle
        );
    }

    #[test]
    fn attention_counters_accumulate() {
        let screen = VtScreen::new_with_options(20, 3, None, None, None);
        // The BELs terminating the OSC sequences are not rung.
        screen.feed(b"\x07\x1b]9;build done\x07\x07");
        screen.feed(b"\x1b]777;notify;title;body\x07");
        let activity = screen.activity();
        assert_eq!(activity.bells, 2);
        assert_eq!(activity.notifications, 2);
        // Counters are monotonic: draining events does not reset them.
        screen.drain_events();
        assert_eq!(screen.activity().bells, 2);
    }

    /// Row text rebuilt from a frame's cells and blob.
    fn frame_row(frame: &TerminalFrame, row: u16) -> String {
        let start = row as usize * frame.cols as usize;
        frame.cells[start..start + frame.cols as usize]
            .iter()
            .map(|cell| frame.cell_text(cell))
            .collect::<String>()
    }

    fn changed(update: FrameUpdate) -> Box<TerminalFrame> {
        match update {
            FrameUpdate::Changed(frame) => frame,
            FrameUpdate::Unchanged { generation } => {
                panic!("expected a frame, got unchanged at generation {generation}")
            }
        }
    }

    #[test]
    fn frame_reports_only_damaged_rows() {
        let screen = VtScreen::new_with_options(10, 4, None, None, None);
        screen.feed(b"one\r\ntwo\r\nthree\r\n");

        // First frame: nothing drawn yet, so everything is damaged.
        let first = changed(screen.frame(0));
        assert!(first.full_damage);
        assert_eq!(first.damage.len(), 4, "every row: {:?}", first.damage);
        assert_eq!(frame_row(&first, 0).trim_end(), "one");
        assert_eq!(frame_row(&first, 2).trim_end(), "three");

        // A quiet poll does no work.
        match screen.frame(first.generation) {
            FrameUpdate::Unchanged { generation } => assert_eq!(generation, first.generation),
            FrameUpdate::Changed(_) => panic!("nothing changed since the last frame"),
        }

        // Writing one row damages that row (plus the cursor's).
        screen.feed(b"four");
        let second = changed(screen.frame(first.generation));
        assert!(!second.full_damage, "a single row changed");
        let rows: Vec<u16> = second.damage.iter().map(|damage| damage.row).collect();
        assert_eq!(rows, vec![3], "only the written row: {:?}", second.damage);
        assert_eq!(second.damage[0].start_col, 0);
        assert!(second.damage[0].end_col <= second.cols);
        assert_eq!(frame_row(&second, 3).trim_end(), "four");

        // A renderer asking from a generation it never saw gets a full
        // repaint rather than a diff against a frame it does not have.
        let resumed = changed(screen.frame(second.generation.wrapping_sub(5)));
        assert!(resumed.full_damage);
    }

    #[test]
    fn first_frame_of_an_idle_session_is_full() {
        let screen = VtScreen::new_with_options(8, 2, None, None, None);
        let first = changed(screen.frame(0));
        assert!(first.full_damage, "a renderer with nothing drawn gets all");
        assert_eq!(first.cells.len(), 16);
        assert!(matches!(
            screen.frame(first.generation),
            FrameUpdate::Unchanged { .. }
        ));
    }

    #[test]
    fn frame_cells_are_allocation_free_and_carry_style() {
        let screen = VtScreen::new_with_options(12, 2, None, None, None);
        screen.feed("\x1b[31mR\x1b[m中\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}".as_bytes());
        let frame = changed(screen.frame(0));

        assert_eq!(
            frame_row(&frame, 0),
            "R中\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}"
        );
        assert_eq!(frame.cells[0].columns, 1);
        assert_ne!(frame.cells[0].fg, frame.default_fg, "ANSI red resolved");
        assert_eq!(frame.cells[1].columns, 2, "wide char spans two columns");
        assert_eq!(frame.cells[2].columns, 0, "wide-char spacer");
        assert_eq!(frame.cells[3].columns, 6, "joined family emoji");
        // The blob holds every cluster exactly once, in column order.
        assert_eq!(frame.cells[1].text_offset as usize, "R".len());
        assert!(frame.text.starts_with("R中"));

        // A row's spans still cover the row.
        let total: u32 = frame.cells[..frame.cols as usize]
            .iter()
            .map(|cell| u32::from(cell.columns))
            .sum();
        assert_eq!(total, u32::from(frame.cols));
    }

    #[test]
    fn frame_and_snapshot_agree_on_content() {
        let screen = VtScreen::new_with_options(12, 2, None, None, None);
        screen.feed("ab\u{1F468}\u{200D}\u{1F469}中\x1b[4:3mU".as_bytes());
        let frame = changed(screen.frame(0));
        let snapshot = screen.snapshot();

        let snapshot_row: String = snapshot.cells[..snapshot.cols as usize]
            .iter()
            .map(|cell| cell.text.as_str())
            .collect();
        assert_eq!(frame_row(&frame, 0), snapshot_row, "same clusters");
        for (index, (cell, expected)) in frame
            .cells
            .iter()
            .zip(snapshot.cells.iter())
            .enumerate()
            .take(snapshot.cols as usize)
        {
            assert_eq!(cell.columns, expected.columns, "columns at {index}");
            assert_eq!(cell.fg, expected.fg, "fg at {index}");
            assert_eq!(cell.attrs, expected.attrs, "attrs at {index}");
            assert_eq!(
                cell.underline, expected.underline as u8,
                "underline at {index}"
            );
        }
    }

    #[test]
    fn theme_and_resize_damage_everything() {
        let screen = VtScreen::new_with_options(10, 3, None, None, None);
        screen.feed(b"hello");
        let first = changed(screen.frame(0));

        screen.set_theme(ThemeColors::from_ansi16(
            [0x11, 0x22, 0x33],
            [0x44, 0x55, 0x66],
            [[0u8; 3]; 16],
        ));
        let themed = changed(screen.frame(first.generation));
        assert!(themed.full_damage, "every resolved color changed");
        assert_eq!(themed.default_bg, 0x445566ff);

        screen.resize(20, 3, 1, 1).expect("resize");
        let resized = changed(screen.frame(themed.generation));
        assert!(resized.full_damage);
        assert_eq!(resized.cols, 20);
    }

    #[test]
    fn theme_swap_repaints_without_reflow() {
        let screen = VtScreen::new_with_options(10, 2, None, None, None);
        screen.feed(b"\x1b[31mRED");
        let before = screen.snapshot();
        assert_eq!(before.cells[0].text, "R");

        let mut ansi = [[0u8; 3]; 16];
        ansi[1] = [0x12, 0x34, 0x56];
        screen.set_theme(ThemeColors::from_ansi16(
            [0xaa, 0xaa, 0xaa],
            [0x01, 0x02, 0x03],
            ansi,
        ));
        let after = screen.snapshot();

        assert_eq!(after.cells[0].text, "R", "grid content untouched");
        assert_ne!(
            after.cells[0].fg, before.cells[0].fg,
            "ANSI red re-resolved"
        );
        assert_eq!(after.cells[0].fg, 0x123456ff);
        assert_eq!(after.default_bg, 0x010203ff);
        assert!(
            after.generation > before.generation,
            "generation bumps so a polling host repaints"
        );
    }

    #[test]
    fn text_view_joins_wrapped_rows_and_locates_the_cursor() {
        let screen = VtScreen::new_with_options(10, 3, None, None, None);
        screen.feed(b"short\r\n");
        // 14 columns of text wrap across two 10-column rows.
        screen.feed(b"wrapped-line-x\r\n");
        screen.feed(b"tail");

        let view = screen.text_view(Some(0), 10);
        assert_eq!(
            view.lines
                .iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>(),
            vec!["short", "wrapped-line-x", "tail"]
        );
        assert_eq!(view.lines[1].rows, 2, "the wrapped line spans two rows");
        assert_eq!(view.lines[2].line, 3, "absolute line after the wrap");
        assert_eq!(view.total_lines, 4, "one scrolled row + three screen rows");
        assert_eq!(
            (view.cursor_line, view.cursor_column),
            (3, 4),
            "cursor sits after 'tail'"
        );
        assert_eq!(
            (view.viewport_first_line, view.viewport_last_line),
            (1, 3),
            "the live screen is the last three lines"
        );

        // Starting mid-wrap rewinds to the logical line's beginning.
        let view = screen.text_view(Some(2), 1);
        assert_eq!(view.lines.len(), 1);
        assert_eq!(view.lines[0].line, 1);
        assert_eq!(view.lines[0].text, "wrapped-line-x");

        // Default start is the first visible line.
        assert_eq!(screen.text_view(None, 1).lines[0].line, 1);
    }

    #[test]
    fn clusters_stay_in_one_cell() {
        let screen = VtScreen::new_with_options(20, 2, None, None, None);
        // Combining acute, a ZWJ family emoji, and a variation selector.
        screen
            .feed("e\u{301}\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{2764}\u{FE0F}".as_bytes());
        let snapshot = screen.snapshot();
        let texts: Vec<&str> = snapshot
            .cells
            .iter()
            .filter(|cell| !cell.text.is_empty())
            .map(|cell| cell.text.as_str())
            .collect();
        assert_eq!(
            texts,
            vec![
                "e\u{301}",
                "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
                "\u{2764}\u{FE0F}"
            ],
            "each cluster arrives as one cell's text"
        );

        let spans: Vec<u8> = snapshot.cells[..8]
            .iter()
            .map(|cell| cell.columns)
            .collect();
        assert_eq!(
            spans,
            vec![1, 6, 0, 0, 0, 0, 0, 1],
            "the family emoji spans the six columns it swallowed"
        );
        for row in snapshot.cells.chunks(snapshot.cols as usize) {
            let total: u32 = row.iter().map(|cell| u32::from(cell.columns)).sum();
            assert_eq!(total, u32::from(snapshot.cols), "row spans cover the row");
        }
    }

    #[test]
    fn wide_characters_flag_and_spacer() {
        let screen = VtScreen::new_with_options(8, 2, None, None, None);
        screen.feed("中".as_bytes());
        let snapshot = screen.snapshot();
        let wide = snapshot
            .cells
            .iter()
            .find(|cell| cell.text == "中")
            .expect("wide cell");
        assert!(wide.wide);
        // The spacer column after the wide char must not repeat text.
        assert!(snapshot.cells.iter().filter(|c| c.text == "中").count() == 1);
    }
}
