//! Terminal panel state: the frame store, the grid geometry, and everything
//! the shell hit-tests against.
//!
//! The facade's poll thread pushes renderer-ready frames through
//! [`set_session_frame`] and reads [`desired_session_grid_size`] to keep each
//! pane's PTY sized to its rect. Drawing belongs to the renderer, which takes
//! a pane's frame through [`with_pane`] and records the geometry it drew at,
//! so hit-testing and PTY sizing agree with what is on screen.
//!
//! A frame is two buffers and a damage list, not a cell tree: colors arrive as
//! packed RGBA and every cluster lives in one text blob. The store keeps the
//! generation it last accepted so an idle session costs nothing — the engine
//! answers `Unchanged` and there is no repaint at all.
#![cfg_attr(not(feature = "terminal-runtime"), allow(dead_code))]

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use super::chrome::{inset_rect, rect_height, rect_width};
use crate::dpi::px;
use lingxia_terminal::gpu::LinkUnderline;
use lingxia_terminal::{
    TerminalFrame, TerminalImageSnapshot, TerminalLinkSpan, TerminalScrollbar,
    TerminalSelectionUnit,
};
use windows::Win32::Foundation::{HWND, RECT};

/// Inner padding between the terminal card edge and the cell grid.
pub(super) fn grid_padding() -> i32 {
    px(8)
}

/// Fallback surface color, for a pane that has no frame yet. Once one
/// arrives it carries the scheme's own defaults, so there is nothing to fall
/// back to for the foreground.
pub(super) const GRID_DEFAULT_BACKGROUND: u32 = 0x282c34;

/// Dim cells blend the foreground this far toward the background (the
/// macOS surface draws dim text at 0.58 alpha).
pub(super) const GRID_DIM_FOREGROUND_PERCENT: u32 = 58;

/// Minimum grid reported to the PTY, mirroring the macOS surface clamp.
const GRID_MIN_COLS: i32 = 20;

const GRID_MIN_ROWS: i32 = 4;

/// Outline drawn around the pane a dragged pane would land on.
pub(super) const PANE_DROP_TARGET_COLOR: u32 = 0x4b9cff;

/// Keep the overlay visible briefly after the latest wheel gesture.
const SCROLLBAR_VISIBLE_FOR: Duration = Duration::from_millis(900);

// At 96 DPI.
pub(super) const SCROLLBAR_WIDTH: i32 = 3;
pub(super) const SCROLLBAR_MARGIN: i32 = 2;
pub(super) const SCROLLBAR_MIN_THUMB: i32 = 12;
pub(super) const SCROLLBAR_MAX_THUMB: i32 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GridPoint {
    pub(super) row: u16,
    pub(super) col: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SearchHighlight {
    pub(super) row: u16,
    pub(super) start_col: u16,
    pub(super) end_col: u16,
    pub(super) active: bool,
}

#[derive(Default)]
struct GridSearch {
    matches: Vec<lingxia_terminal::TerminalSearchMatch>,
    active: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GridSelection {
    anchor: LinePoint,
    focus: LinePoint,
    /// The same columns of every line.
    block: bool,
}

/// A cell by its line numbered from the start of the session, which neither scrolling nor new
/// output moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct LinePoint {
    line: i64,
    col: u16,
}

impl GridSelection {
    fn normalized(self) -> Option<(LinePoint, LinePoint)> {
        if self.block {
            let (a, b) = (self.anchor, self.focus);
            return (a.col != b.col).then(|| {
                (
                    LinePoint {
                        line: a.line.min(b.line),
                        col: a.col.min(b.col),
                    },
                    LinePoint {
                        line: a.line.max(b.line),
                        col: a.col.max(b.col),
                    },
                )
            });
        }
        (self.anchor != self.focus)
            .then(|| (self.anchor.min(self.focus), self.anchor.max(self.focus)))
    }

    /// The part inside a viewport of `rows` lines starting at `top`.
    fn visible(self, top: i64, cols: u16, rows: u16) -> Option<(GridPoint, GridPoint)> {
        let (start, end) = self.normalized()?;
        let last = top + i64::from(rows) - 1;
        if rows == 0 || end.line < top || start.line > last {
            return None;
        }
        let start = if start.line < top {
            GridPoint {
                row: 0,
                col: if self.block { start.col } else { 0 },
            }
        } else {
            GridPoint {
                row: (start.line - top) as u16,
                col: start.col,
            }
        };
        let end = if end.line > last {
            GridPoint {
                row: rows - 1,
                col: if self.block { end.col } else { cols },
            }
        } else {
            GridPoint {
                row: (end.line - top) as u16,
                col: end.col,
            }
        };
        Some((start, end))
    }
}

/// Cell metrics and grid area recorded at the last paint of a pane.
#[derive(Clone, Copy)]
struct GridGeometry {
    cell_width: i32,
    line_height: i32,
    grid_width: i32,
    grid_height: i32,
}

/// What a pane shows beyond its grid.
#[derive(Clone, Copy, Default)]
pub(super) struct PaneView {
    pub scrollbar: Option<TerminalScrollbar>,
    pub exited: bool,
    pub focused: bool,
    pub cursor_off: bool,
}

/// Per-session state: the latest frame and the geometry it last painted into
/// (so the facade can keep each pane's PTY grid sized to its rect).
#[derive(Default)]
struct SessionGridState {
    frame: Option<TerminalFrame>,
    images: TerminalImageSnapshot,
    /// Generation of `frame`; handed back to the engine so it can answer
    /// "nothing changed" instead of building a frame nobody needs.
    generation: u64,
    /// The child is gone — the renderer stops drawing a cursor for it.
    exited: bool,
    /// The user types here.
    focused: bool,
    /// The cursor blinks and does not show now.
    cursor_off: bool,
    cursor_moved: Option<Instant>,
    /// Scroll position. Not part of a frame: it moves on its own schedule.
    scrollbar: Option<TerminalScrollbar>,
    geometry: Option<GridGeometry>,
    selection: Option<GridSelection>,
    search: GridSearch,
    /// The link under the pointer, underlined.
    link: Vec<TerminalLinkSpan>,
    /// What an input method composes, and how many characters are before its caret.
    composition: Option<(String, usize)>,
    scrollbar_visible_until: Option<Instant>,
}

impl SessionGridState {
    /// Absolute line of the first visible row.
    fn top_line(&self) -> i64 {
        self.scrollbar.map_or(0, |bar| bar.offset as i64)
    }

    /// Number of the oldest scrollback line, counted from the start of the session.
    fn first_line(&self) -> i64 {
        self.frame.as_ref().map_or(0, |frame| frame.first_line)
    }

    #[cfg(feature = "shell-chrome")]
    fn line_point(&self, point: GridPoint) -> LinePoint {
        LinePoint {
            line: self.first_line() + self.top_line() + i64::from(point.row),
            col: point.col,
        }
    }
}

/// Host window and header tab-title rects recorded at the last paint of a
/// panel's header, used to place the inline rename editor.
#[derive(Clone, Default)]
struct PanelHeaderGeometry {
    /// Raw handle of the host window the header was painted into.
    hwnd: isize,
    /// `(tab_id, title rect)` pairs in host client coordinates.
    titles: Vec<(u64, RECT)>,
}

/// Per-panel state: header geometry plus the body rect and cell metrics of
/// the last paint, used to size newly created panes and hit-test clicks.
#[derive(Default)]
struct PanelGridState {
    header: Option<PanelHeaderGeometry>,
    /// Terminal body rect, below the header, as last drawn.
    body: Option<RECT>,
    /// Pane whose selection is currently being dragged.
    selection_session: Option<u64>,
    /// Where that drag last was, in host client coordinates.
    #[cfg_attr(not(feature = "shell-chrome"), allow(dead_code))]
    selection_pointer: Option<(i32, i32)>,
    /// The word or line the selection started with.
    #[cfg_attr(not(feature = "shell-chrome"), allow(dead_code))]
    selection_unit: Option<(TerminalSelectionUnit, LinePoint, LinePoint)>,
}

static SESSION_GRIDS: OnceLock<Mutex<HashMap<u64, SessionGridState>>> = OnceLock::new();
static PANEL_GRIDS: OnceLock<Mutex<HashMap<String, PanelGridState>>> = OnceLock::new();

fn session_grids() -> MutexGuard<'static, HashMap<u64, SessionGridState>> {
    SESSION_GRIDS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        // The store has no invariants that poisoning can break.
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn panel_grids() -> MutexGuard<'static, HashMap<String, PanelGridState>> {
    PANEL_GRIDS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Atomically publish whichever parts of a renderer update changed.
pub fn set_session_render(
    session_id: u64,
    frame: Option<TerminalFrame>,
    images: Option<TerminalImageSnapshot>,
) -> bool {
    let mut reflowed = false;
    let mut grids = session_grids();
    let state = grids.entry(session_id).or_default();
    if let Some(frame) = frame {
        // Another width wraps the text anew, so the lines selected now hold other text; the
        // alternate screen has lines of its own.
        if state.frame.as_ref().is_some_and(|last| {
            last.cols != frame.cols || last.alternate_screen != frame.alternate_screen
        }) {
            state.selection = None;
            reflowed = true;
        }
        if state.frame.as_ref().map(|last| last.cursor) != Some(frame.cursor) {
            state.cursor_moved = Some(Instant::now());
        }
        state.generation = frame.generation;
        state.frame = Some(frame);
    }
    if let Some(images) = images {
        state.images = images;
    }
    reflowed
}

/// The parts of a pane that move without the grid changing, so an exit or a
/// scroll still reaches the renderer on a generation it already has.
/// Returns whether anything moved, so a caller can skip a repaint the grid
/// did not ask for.
pub fn set_session_view_state(
    session_id: u64,
    scrollbar: Option<TerminalScrollbar>,
    exited: bool,
) -> bool {
    let focused = lingxia_terminal::terminal_is_focused(session_id);
    let mut grids = session_grids();
    let state = grids.entry(session_id).or_default();
    if focused && !state.focused {
        state.cursor_moved = Some(Instant::now());
    }
    let blinking = focused
        && state
            .frame
            .as_ref()
            .is_some_and(|frame| frame.cursor.blinking);
    let since = state.cursor_moved.map(|moved| moved.elapsed());
    let cursor_off = blinking && !lingxia_terminal::cursor_blink(since.unwrap_or_default()).0;
    let moved = state.exited != exited
        || state.cursor_off != cursor_off
        || state.focused != focused
        || state.scrollbar.map(|bar| (bar.total, bar.offset, bar.len))
            != scrollbar.map(|bar| (bar.total, bar.offset, bar.len));
    state.scrollbar = scrollbar;
    state.exited = exited;
    state.focused = focused;
    state.cursor_off = cursor_off;
    moved
}

/// Underlines a link, or none. Returns whether that changes the pane.
#[cfg(feature = "shell-chrome")]
pub(super) fn set_session_link(session_id: u64, spans: Vec<TerminalLinkSpan>) -> bool {
    session_grids()
        .get_mut(&session_id)
        .is_some_and(|state| std::mem::replace(&mut state.link, spans.clone()) != spans)
}

/// The grid size the store last painted, for callers deciding whether the PTY
/// needs resizing when no new frame arrived.
pub fn session_grid_size(session_id: u64) -> Option<(u16, u16)> {
    let grids = session_grids();
    let frame = grids.get(&session_id)?.frame.as_ref()?;
    Some((frame.cols, frame.rows))
}

/// Width and height of a cell, once the pane was painted.
pub(super) fn cell_size(session_id: u64) -> Option<(i32, i32)> {
    let geometry = session_grids().get(&session_id)?.geometry?;
    Some((geometry.cell_width, geometry.line_height))
}

/// The generation the store already holds, so the caller can ask the engine
/// only for what changed since.
pub fn session_generation(session_id: u64) -> u64 {
    session_grids()
        .get(&session_id)
        .map(|state| state.generation)
        .unwrap_or(0)
}

pub fn session_image_generation(session_id: u64) -> u64 {
    session_grids()
        .get(&session_id)
        .map(|state| state.images.generation)
        .unwrap_or(0)
}

/// Compact semantic frame state for trusted terminal automation. Keep this in
/// the frame store so the automation path observes exactly what the renderer
/// has accepted, without asking the engine for a second copy of the grid.
#[cfg(feature = "terminal-runtime")]
pub(super) fn automation_grid_snapshot(session_id: u64) -> Option<serde_json::Value> {
    let grids = session_grids();
    let frame = grids.get(&session_id)?.frame.as_ref()?;
    Some(serde_json::json!({
        "cols": frame.cols,
        "rows": frame.rows,
        "generation": frame.generation,
        "imageGeneration": grids[&session_id].images.generation,
        "imageCount": grids[&session_id].images.images.len(),
        "imagePlacementCount": grids[&session_id].images.placements.len(),
        "defaultForeground": frame.default_fg,
        "defaultBackground": frame.default_bg,
        "cursorRow": frame.cursor.row,
        "cursorCol": frame.cursor.col,
        "cursorVisible": frame.cursor.visible,
        "cursorStyle": frame.cursor.style.as_str().replace('_', "-"),
    }))
}

/// Reveals the lightweight scrollbar for one pane after a scroll gesture.
#[cfg(feature = "shell-chrome")]
pub(crate) fn reveal_scrollbar(session_id: u64) {
    session_grids()
        .entry(session_id)
        .or_default()
        .scrollbar_visible_until = Some(Instant::now() + SCROLLBAR_VISIBLE_FOR);
}

/// Clears an expired transient scrollbar and reports whether a repaint is
/// needed to remove its thumb.
#[cfg(feature = "shell-chrome")]
pub(crate) fn expire_scrollbar(session_id: u64) -> bool {
    let mut grids = session_grids();
    let Some(state) = grids.get_mut(&session_id) else {
        return false;
    };
    if state
        .scrollbar_visible_until
        .is_some_and(|deadline| Instant::now() >= deadline)
    {
        state.scrollbar_visible_until = None;
        return true;
    }
    false
}

/// Drops all stored state for one pane session (snapshot and geometry).
pub fn clear_session(session_id: u64) {
    session_grids().remove(&session_id);
    #[cfg(feature = "shell-chrome")]
    super::terminal_gpu::drop_session(session_id);
    for panel in panel_grids().values_mut() {
        if panel.selection_session == Some(session_id) {
            panel.selection_session = None;
        }
    }
}

/// Drops a panel's header/body geometry (its pane sessions are cleared
/// individually via [`clear_session`]).
pub fn clear_panel(panel_id: &str) {
    panel_grids().remove(panel_id);
}

/// Surface background of one session's last snapshot (the `#rrggbb` default
/// background reported by the terminal), or `None` before its first
/// snapshot. The chrome painter fills the dock card with the focused pane's
/// color so the header, card corners, and cell grid agree.
/// The card's colors, from the scheme in effect. One rule shared with the
/// Apple host, so a theme change moves the whole card.
pub(crate) fn surface_chrome() -> super::PanelChrome {
    let chrome = lingxia_terminal_config::runtime::current_chrome();
    super::PanelChrome {
        surface: chrome.surface,
        header: chrome.header,
        separator: chrome.separator,
        text: chrome.text,
        text_muted: chrome.text_muted,
    }
}

pub(super) fn session_surface_background(session_id: u64) -> Option<u32> {
    let grids = session_grids();
    let frame = grids.get(&session_id)?.frame.as_ref()?;
    // Frame colors are packed 0xRRGGBBAA; the painter wants 0xRRGGBB. The
    // frame's defaults always carry alpha — only a *cell* uses alpha 0 to mean
    // "inherit the default".
    Some(frame.default_bg >> 8)
}

/// Plain-text fallback for the focused pane's snapshot. Used only when the
/// cell-grid painter cannot draw with the current DC/font state.
pub(super) fn panel_snapshot_text(panel_id: &str) -> Option<String> {
    let session_id = super::terminal_panel::focused_session(panel_id)?;
    // Asked for once, when a panel is shown — not on the render path. Paying
    // for a full snapshot here costs nothing and keeps the frame store free of
    // the line text and process title only this needs.
    let snapshot = lingxia_terminal::terminal_snapshot_data(session_id)?;
    let mut lines: Vec<&str> = snapshot.lines.iter().map(|line| line.trim_end()).collect();
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        snapshot
            .title
            .as_deref()
            .or(snapshot.process_title.as_deref())
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .map(ToOwned::to_owned)
    } else {
        Some(lines.join("\r\n"))
    }
}

/// The host window `panel_id`'s header was last painted into.
pub(crate) fn panel_window(panel_id: &str) -> Option<isize> {
    Some(panel_grids().get(panel_id)?.header.as_ref()?.hwnd)
}

/// The terminal body rect recorded at the last paint of `panel_id` (host
/// client coordinates), used to hit-test pane focus clicks.
pub(super) fn panel_body_rect(panel_id: &str) -> Option<RECT> {
    panel_grids().get(panel_id)?.body
}

/// Host window and body-relative placement for the terminal find field.
pub(super) fn search_edit_geometry(panel_id: &str) -> Option<(isize, RECT)> {
    let panels = panel_grids();
    let panel = panels.get(panel_id)?;
    let hwnd = panel.header.as_ref()?.hwnd;
    let body = panel.body?;
    let width = rect_width(&body).clamp(px(320), px(446));
    Some((
        hwnd,
        RECT {
            left: body.right - width - px(12),
            top: body.top + px(10),
            right: body.right - px(12),
            bottom: (body.top + px(56)).min(body.bottom),
        },
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TerminalImageHit {
    session_id: u64,
    pub(crate) image_id: u32,
}

pub(crate) struct TerminalPreviewImage {
    pub(crate) id: u32,
    pub(crate) png: Vec<u8>,
}

pub(crate) fn search_status(session_id: u64) -> (Option<usize>, u64) {
    let grids = session_grids();
    let Some(search) = grids.get(&session_id).map(|state| &state.search) else {
        return (None, 0);
    };
    (search.active, search.matches.len() as u64)
}

/// Shows what an input method composes at the cursor of the focused pane, or no longer.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(crate) fn set_composition(panel_id: &str, composition: Option<(String, usize)>) {
    let Some(session) = super::terminal_panel::active_session_id(panel_id) else {
        return;
    };
    {
        let mut grids = session_grids();
        // The pane it was started in may no longer be the focused one.
        for state in grids.values_mut() {
            state.composition = None;
        }
        grids.entry(session).or_default().composition = composition;
    }
    super::terminal_panel::invalidate_panel(panel_id);
}

/// Focused terminal cursor cell in host-window client coordinates. Windows
/// IME uses this to keep composition and candidate UI attached to the prompt.
#[cfg(feature = "shell-chrome")]
pub(crate) fn focused_cursor_rect(panel_id: &str) -> Option<RECT> {
    let body = panel_grids().get(panel_id)?.body?;
    let frame = super::terminal_panel::active_pane_frames(panel_id, body)
        .into_iter()
        .find(|frame| frame.focused)?;
    let grids = session_grids();
    let state = grids.get(&frame.session_id)?;
    let painted = state.frame.as_ref()?;
    let geometry = state.geometry?;
    cursor_rect_for_grid(
        inset_rect(frame.rect, grid_padding(), grid_padding()),
        painted.cursor.col,
        painted.cursor.row,
        painted.cols,
        painted.rows,
        geometry.cell_width,
        geometry.line_height,
    )
}

#[allow(clippy::too_many_arguments)]
fn cursor_rect_for_grid(
    grid: RECT,
    cursor_col: u16,
    cursor_row: u16,
    cols: u16,
    rows: u16,
    cell_width: i32,
    line_height: i32,
) -> Option<RECT> {
    if cols == 0 || rows == 0 || cell_width <= 0 || line_height <= 0 {
        return None;
    }
    let col = i32::from(cursor_col.min(cols - 1));
    let row = i32::from(cursor_row.min(rows - 1));
    let left = grid.left + col * cell_width;
    let top = grid.top + row * line_height;
    Some(RECT {
        left,
        top,
        right: (left + cell_width).min(grid.right),
        bottom: (top + line_height).min(grid.bottom),
    })
    .filter(|rect| rect.right > rect.left && rect.bottom > rect.top)
}

#[cfg(feature = "shell-chrome")]
fn selection_point(
    panel_id: &str,
    session_id: Option<u64>,
    client_x: i32,
    client_y: i32,
) -> Option<(u64, GridPoint)> {
    let (cell_width, line_height) = super::terminal_gpu::cell_size()?;
    let (cell_width, line_height) = (cell_width.max(1), line_height.max(1));
    let body = {
        let panels = panel_grids();
        panels.get(panel_id)?.body?
    };
    let frames = super::terminal_panel::active_pane_frames(panel_id, body);
    let frame = match session_id {
        Some(session_id) => frames
            .into_iter()
            .find(|frame| frame.session_id == session_id)?,
        None => frames.into_iter().find(|frame| {
            client_x >= frame.rect.left
                && client_x < frame.rect.right
                && client_y >= frame.rect.top
                && client_y < frame.rect.bottom
        })?,
    };
    let grid = inset_rect(frame.rect, grid_padding(), grid_padding());
    let grids = session_grids();
    let painted = grids.get(&frame.session_id)?.frame.as_ref()?;
    let size = (painted.cols, painted.rows);
    let point = grid_point(&grid, (cell_width, line_height), size, (client_x, client_y));
    Some((frame.session_id, point))
}

/// The cell nearest `point`, also in a pane with no room for one.
#[cfg(feature = "shell-chrome")]
fn grid_point(
    grid: &RECT,
    (cell_width, line_height): (i32, i32),
    (cols, rows): (u16, u16),
    point: (i32, i32),
) -> GridPoint {
    let x = (point.0 - grid.left).clamp(0, rect_width(grid).max(0));
    let y = (point.1 - grid.top).clamp(0, (rect_height(grid) - 1).max(0));
    GridPoint {
        row: (y / line_height).min(i32::from(rows.saturating_sub(1))) as u16,
        col: (x / cell_width).min(i32::from(cols)) as u16,
    }
}

/// Session and zero-based grid cell under a host-client point.
#[cfg(feature = "shell-chrome")]
pub(super) fn session_cell_at(
    panel_id: &str,
    client_x: i32,
    client_y: i32,
) -> Option<(u64, u16, u16)> {
    let (session_id, point) = selection_point(panel_id, None, client_x, client_y)?;
    let col = last_column(session_id, point.col)?;
    Some((session_id, col, point.row))
}

/// The cell of one session nearest a host-client point, inside the pane or not.
#[cfg(feature = "shell-chrome")]
pub(super) fn cell_in_session(
    panel_id: &str,
    session_id: u64,
    client_x: i32,
    client_y: i32,
) -> Option<(u16, u16)> {
    let (_, point) = selection_point(panel_id, Some(session_id), client_x, client_y)?;
    Some((last_column(session_id, point.col)?, point.row))
}

/// Keeps a selection column, which may lie past the last cell, on the grid.
#[cfg(feature = "shell-chrome")]
fn last_column(session_id: u64, col: u16) -> Option<u16> {
    let cols = session_grids().get(&session_id)?.frame.as_ref()?.cols;
    Some(col.min(cols.saturating_sub(1)))
}

/// Session, absolute line (oldest scrollback line = 0) and column under a host-client point.
#[cfg(feature = "shell-chrome")]
pub(super) fn session_line_at(
    panel_id: &str,
    client_x: i32,
    client_y: i32,
) -> Option<(u64, i64, u16)> {
    let (session_id, point) = selection_point(panel_id, None, client_x, client_y)?;
    let top = session_grids().get(&session_id)?.top_line();
    Some((session_id, top + i64::from(point.row), point.col))
}

/// The part of a link in the row under a host-client point.
#[cfg(feature = "shell-chrome")]
pub(super) fn link_row_rect(
    panel_id: &str,
    link: &lingxia_terminal::TerminalLink,
    client_x: i32,
    client_y: i32,
) -> Option<RECT> {
    let (cell_width, line_height) = super::terminal_gpu::cell_size()?;
    let (session_id, line, col) = session_line_at(panel_id, client_x, client_y)?;
    let span = link
        .spans
        .iter()
        .find(|span| span.line == line && (span.start_col..span.end_col).contains(&col))?;
    let body = panel_grids().get(panel_id)?.body?;
    let pane = super::terminal_panel::active_pane_frames(panel_id, body)
        .into_iter()
        .find(|pane| pane.session_id == session_id)?;
    let grid = inset_rect(pane.rect, grid_padding(), grid_padding());
    let row = (line - session_grids().get(&session_id)?.top_line()) as i32;
    Some(RECT {
        left: grid.left + i32::from(span.start_col) * cell_width,
        top: grid.top + row * line_height,
        right: grid.left + i32::from(span.end_col) * cell_width,
        bottom: grid.top + (row + 1) * line_height,
    })
}

/// Image placement under a host-client point, using the renderer's exact
/// clipped draw order. The session is retained because Kitty image ids are
/// scoped to one terminal session and can repeat in adjacent panes.
#[cfg(feature = "shell-chrome")]
pub(crate) fn image_hit_at(
    panel_id: &str,
    client_x: i32,
    client_y: i32,
) -> Option<TerminalImageHit> {
    let cell = super::terminal_gpu::cell_size_exact()?;
    let body = panel_grids().get(panel_id)?.body?;
    let pane = super::terminal_panel::active_pane_frames(panel_id, body)
        .into_iter()
        .find(|pane| {
            client_x >= pane.rect.left
                && client_x < pane.rect.right
                && client_y >= pane.rect.top
                && client_y < pane.rect.bottom
        })?;
    let grids = session_grids();
    let state = grids.get(&pane.session_id)?;
    let frame = state.frame.as_ref()?;
    let image_id = super::terminal_gpu::image_id_at(
        frame,
        &state.images,
        PaneView {
            scrollbar: state.scrollbar,
            exited: state.exited,
            focused: state.focused,
            cursor_off: state.cursor_off,
        },
        pane.rect,
        cell,
        (client_x, client_y),
    )?;
    Some(TerminalImageHit {
        session_id: pane.session_id,
        image_id,
    })
}

#[cfg(feature = "shell-chrome")]
pub(crate) fn preview_image(hit: TerminalImageHit) -> Option<TerminalPreviewImage> {
    let grids = session_grids();
    let image = grids
        .get(&hit.session_id)?
        .images
        .images
        .iter()
        .find(|image| image.id == hit.image_id)?;
    Some(TerminalPreviewImage {
        id: image.id,
        png: image.png.to_vec(),
    })
}

/// Starts a selection in the pane under the pointer, by cells or by whole words or lines.
/// `extend` moves the end of the selection there is.
#[cfg(feature = "shell-chrome")]
pub(crate) fn begin_selection_at(
    panel_id: &str,
    client_x: i32,
    client_y: i32,
    unit: Option<TerminalSelectionUnit>,
    extend: bool,
    block: bool,
) -> bool {
    let Some((session_id, point)) = selection_point(panel_id, None, client_x, client_y) else {
        return false;
    };
    let (point, extends) = {
        let grids = session_grids();
        let Some(state) = grids.get(&session_id) else {
            return false;
        };
        let selected = state
            .selection
            .is_some_and(|selection| selection.normalized().is_some());
        (state.line_point(point), extend && selected)
    };
    lingxia_terminal::terminal_end_copy_mode(session_id);
    let mut selection_unit = None;
    if !extends {
        let (anchor, focus) = match unit {
            None => (point, point),
            Some(unit) => {
                let Some((start, end)) = unit_at(session_id, point, unit) else {
                    clear_selection(session_id);
                    return false;
                };
                selection_unit = Some((unit, start, end));
                (start, end)
            }
        };
        let mut grids = session_grids();
        for state in grids.values_mut() {
            state.selection = None;
        }
        grids.entry(session_id).or_default().selection = Some(GridSelection {
            anchor,
            focus,
            block,
        });
    }
    {
        let mut panels = panel_grids();
        let panel = panels.entry(panel_id.to_string()).or_default();
        panel.selection_session = Some(session_id);
        panel.selection_pointer = Some((client_x, client_y));
        if !extends {
            panel.selection_unit = selection_unit;
        }
    }
    if extends {
        update_selection_at(panel_id, client_x, client_y);
    }
    true
}

#[cfg(feature = "shell-chrome")]
fn unit_at(
    session_id: u64,
    point: LinePoint,
    unit: TerminalSelectionUnit,
) -> Option<(LinePoint, LinePoint)> {
    let place = |(line, col)| LinePoint { line, col };
    lingxia_terminal::terminal_unit_at(session_id, point.line, point.col, unit)
        .map(|(start, end)| (place(start), place(end)))
}

/// Updates the active drag selection, clamping beyond the pane edges.
#[cfg(feature = "shell-chrome")]
pub(crate) fn update_selection_at(panel_id: &str, client_x: i32, client_y: i32) -> bool {
    let dragged = panel_grids().get_mut(panel_id).and_then(|panel| {
        let session_id = panel.selection_session?;
        panel.selection_pointer = Some((client_x, client_y));
        Some((session_id, panel.selection_unit))
    });
    let Some((session_id, first)) = dragged else {
        return false;
    };
    let Some((_, point)) = selection_point(panel_id, Some(session_id), client_x, client_y) else {
        return false;
    };
    let Some(point) = session_grids()
        .get(&session_id)
        .map(|state| state.line_point(point))
    else {
        return false;
    };
    // The engine is asked without the lock.
    let extended = first.map(|(unit, start, end)| {
        let at = unit_at(session_id, point, unit).unwrap_or((point, point));
        extend_by_unit((start, end), at)
    });
    let mut grids = session_grids();
    let Some(selection) = grids
        .get_mut(&session_id)
        .and_then(|state| state.selection.as_mut())
    else {
        return false;
    };
    match extended {
        Some(extended) => *selection = extended,
        None => selection.focus = point,
    }
    true
}

/// From the word or line the selection started with to the one at the pointer, both whole.
#[cfg(any(feature = "shell-chrome", test))]
fn extend_by_unit(first: (LinePoint, LinePoint), at: (LinePoint, LinePoint)) -> GridSelection {
    if at.0 < first.0 {
        GridSelection {
            anchor: first.1,
            focus: at.0,
            block: false,
        }
    } else {
        GridSelection {
            anchor: first.0,
            focus: first.1.max(at.1),
            block: false,
        }
    }
}

/// How far to scroll while a selection is dragged past the top or bottom of its pane, faster
/// the further out. `None` while the pointer is inside.
#[cfg(feature = "shell-chrome")]
pub(super) fn selection_autoscroll(panel_id: &str) -> Option<(u64, i32, (i32, i32))> {
    let (session_id, pointer, body) = {
        let panels = panel_grids();
        let panel = panels.get(panel_id)?;
        (
            panel.selection_session?,
            panel.selection_pointer?,
            panel.body?,
        )
    };
    let pane = super::terminal_panel::active_pane_frames(panel_id, body)
        .into_iter()
        .find(|pane| pane.session_id == session_id)?;
    let line_height = session_grids().get(&session_id)?.geometry?.line_height;
    autoscroll_rows(pane.rect.top, pane.rect.bottom, line_height, pointer.1)
        .map(|rows| (session_id, rows, pointer))
}

#[cfg(any(feature = "shell-chrome", test))]
fn autoscroll_rows(top: i32, bottom: i32, line_height: i32, y: i32) -> Option<i32> {
    const MAX_ROWS: i32 = 8;
    let outside = if y < top {
        y - top
    } else if y >= bottom {
        y - bottom + 1
    } else {
        return None;
    };
    let rows = 1 + outside.abs() / line_height.max(1);
    Some(rows.min(MAX_ROWS) * outside.signum())
}

/// Selects the history and the screen.
#[cfg(feature = "shell-chrome")]
pub(crate) fn select_all(session_id: u64) {
    let mut grids = session_grids();
    for state in grids.values_mut() {
        state.selection = None;
    }
    let Some(state) = grids.get_mut(&session_id) else {
        return;
    };
    let Some(frame) = state.frame.as_ref() else {
        return;
    };
    let rows = state
        .scrollbar
        .map_or(i64::from(frame.rows), |bar| bar.total as i64);
    let first = frame.first_line;
    state.selection = Some(GridSelection {
        anchor: LinePoint {
            line: first,
            col: 0,
        },
        focus: LinePoint {
            line: first + rows - 1,
            col: frame.cols,
        },
        block: false,
    });
}

/// Selects what the copy mode has under its cursor and from where it started.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(super) fn select_in_copy_mode(session_id: u64, selected: lingxia_terminal::CopyModeSelected) {
    let point = |(line, col): (i64, u16)| LinePoint { line, col };
    let mut grids = session_grids();
    for state in grids.values_mut() {
        state.selection = None;
    }
    grids.entry(session_id).or_default().selection = Some(GridSelection {
        anchor: point(selected.start),
        focus: point(selected.end),
        block: selected.block,
    });
}

/// Finishes the current drag while preserving a non-empty selection.
#[cfg(feature = "shell-chrome")]
pub(crate) fn end_selection(panel_id: &str) -> bool {
    let session_id = {
        let mut panels = panel_grids();
        let Some(panel) = panels.get_mut(panel_id) else {
            return false;
        };
        panel.selection_pointer = None;
        panel.selection_session.take()
    };
    let Some(session_id) = session_id else {
        return false;
    };
    let mut grids = session_grids();
    if let Some(state) = grids.get_mut(&session_id)
        && state
            .selection
            .is_some_and(|selection| selection.normalized().is_none())
    {
        state.selection = None;
    }
    true
}

#[cfg(feature = "shell-chrome")]
pub(crate) fn clear_selection(session_id: u64) {
    if let Some(state) = session_grids().get_mut(&session_id) {
        state.selection = None;
    }
}

pub(crate) fn set_search_results(
    session_id: u64,
    results: lingxia_terminal::TerminalSearchResults,
) -> Option<i64> {
    let mut grids = session_grids();
    let search = &mut grids.entry(session_id).or_default().search;
    search.matches = results.matches;
    search.active = (!search.matches.is_empty()).then_some(0);
    search
        .active
        .and_then(|index| search.matches.get(index))
        .map(|found| found.start_line)
}

pub(crate) fn navigate_search(session_id: u64, delta: i32) -> Option<i64> {
    let mut grids = session_grids();
    let search = &mut grids.get_mut(&session_id)?.search;
    if search.matches.is_empty() {
        return None;
    }
    let active = next_search_index(search.active, search.matches.len(), delta)?;
    search.active = Some(active);
    Some(search.matches[active].start_line)
}

fn next_search_index(current: Option<usize>, count: usize, delta: i32) -> Option<usize> {
    let count = i32::try_from(count).ok().filter(|count| *count > 0)?;
    Some((current.unwrap_or(0) as i32 + delta).rem_euclid(count) as usize)
}

pub(crate) fn clear_search(session_id: u64) {
    if let Some(state) = session_grids().get_mut(&session_id) {
        state.search = GridSearch::default();
    }
    lingxia_terminal::terminal_search_cancel(session_id);
}

fn visible_search_highlights(
    frame: &TerminalFrame,
    scrollbar: Option<TerminalScrollbar>,
    search: &GridSearch,
) -> Vec<SearchHighlight> {
    let top = frame.first_line + scrollbar.map_or(0, |bar| bar.offset as i64);
    let bottom = top + i64::from(frame.rows);
    let mut spans = Vec::new();
    for (index, found) in search.matches.iter().enumerate() {
        let first = found.start_line.max(top);
        let last = found.end_line.min(bottom - 1);
        if first > last {
            continue;
        }
        for line in first..=last {
            let start_col = if line == found.start_line {
                found.start_col
            } else {
                0
            };
            let end_col = if line == found.end_line {
                found.end_col.min(frame.cols)
            } else {
                frame.cols
            };
            if end_col > start_col {
                spans.push(SearchHighlight {
                    row: (line - top) as u16,
                    start_col,
                    end_col,
                    active: search.active == Some(index),
                });
            }
        }
    }
    spans
}

/// Text covered by the current selection, preserving line boundaries. It may reach outside the
/// viewport, so the engine reads it.
#[cfg(feature = "shell-chrome")]
pub(crate) fn selected_text(session_id: u64) -> Option<String> {
    let (selection, first) = {
        let grids = session_grids();
        let state = grids.get(&session_id)?;
        (state.selection?, state.first_line())
    };
    let (start, end) = selection.normalized()?;
    if selection.block {
        return lingxia_terminal::terminal_text_in_block(
            session_id,
            (start.line - first, end.line - first),
            (start.col, end.col),
        )
        .filter(|text| !text.trim().is_empty());
    }
    lingxia_terminal::terminal_text_in_range(
        session_id,
        (start.line - first, start.col),
        (end.line - first, end.col),
    )
    .filter(|text| !text.is_empty())
}

#[cfg(feature = "shell-chrome")]
pub(crate) fn has_selection(session_id: u64) -> bool {
    session_grids()
        .get(&session_id)
        .and_then(|state| state.selection?.normalized())
        .is_some()
}

/// Records the host window and tab-title rects the chrome painter drew for
/// `panel_id`'s header, so [`begin_tab_rename`] can place the inline
/// editor over the renamed title.
pub(super) fn set_panel_tab_title_rects(panel_id: &str, hwnd: isize, titles: Vec<(u64, RECT)>) {
    panel_grids()
        .entry(panel_id.to_string())
        .or_default()
        .header = Some(PanelHeaderGeometry { hwnd, titles });
}

/// The place in the strip for `tab_id` with the pointer at `x`: after the others whose middle is to
/// the left of it.
#[cfg(any(all(feature = "terminal-runtime", feature = "shell-chrome"), test))]
fn place_in_strip(titles: &[(u64, RECT)], tab_id: u64, x: i32) -> usize {
    titles
        .iter()
        .filter(|(id, rect)| *id != tab_id && (rect.left + rect.right) / 2 < x)
        .count()
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(super) fn tab_place_at(panel_id: &str, tab_id: u64, x: i32) -> Option<usize> {
    let panels = panel_grids();
    let titles = &panels.get(panel_id)?.header.as_ref()?.titles;
    Some(place_in_strip(titles, tab_id, x))
}

/// Starts an inline rename of `tab_id`'s title in `panel_id`'s header: an
/// EDIT child (see [`super::text_input`]) is created over the title rect
/// recorded at the last paint. Safe to call from any thread; the editor
/// is marshalled onto the host window's UI thread. `on_commit` receives
/// the edited text on Enter/focus loss (Esc cancels); it runs on that UI
/// thread. Returns `false` when the tab has not been painted yet or the
/// host window is gone.
pub fn begin_tab_rename(
    panel_id: &str,
    tab_id: u64,
    initial_text: &str,
    on_commit: Arc<dyn Fn(String) + Send + Sync>,
) -> bool {
    let header = panel_grids()
        .get(panel_id)
        .and_then(|state| state.header.clone());
    let Some(header) = header else {
        return false;
    };
    let Some((_, rect)) = header.titles.iter().find(|(id, _)| *id == tab_id).copied() else {
        return false;
    };
    let hwnd = header.hwnd;
    let initial = initial_text.to_string();
    lingxia_windows_contract::post_to_window_thread(
        hwnd,
        Box::new(move || {
            super::text_input::begin_inline_edit(
                HWND(hwnd as *mut c_void),
                rect,
                &initial,
                on_commit,
            );
        }),
    )
}

/// The PTY size a painted pane asks for: its grid, and the cell applications that draw
/// images measure themselves by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionGridSize {
    pub cols: u16,
    pub rows: u16,
    pub cell_width: u16,
    pub cell_height: u16,
}

/// The size that fits one pane session's painted rect, or `None` before that
/// pane was first painted.
pub fn desired_session_grid_size(session_id: u64) -> Option<SessionGridSize> {
    let grids = session_grids();
    let geometry = grids.get(&session_id)?.geometry?;
    let (cols, rows) = grid_size_from_geometry(geometry)?;
    Some(SessionGridSize {
        cols,
        rows,
        cell_width: u16::try_from(geometry.cell_width).unwrap_or(u16::MAX),
        cell_height: u16::try_from(geometry.line_height).unwrap_or(u16::MAX),
    })
}

/// Grid size `(cols, rows)` for the whole panel body (a sensible default
/// for a freshly created pane before it has been painted), or `None` before
/// the panel was first painted.
pub fn desired_panel_grid_size(panel_id: &str) -> Option<(u16, u16)> {
    let grids = panel_grids();
    let state = grids.get(panel_id)?;
    let body = state.body?;
    let (cell_width, line_height) = super::terminal_gpu::cell_size()?;
    grid_size_from_geometry(GridGeometry {
        cell_width,
        line_height,
        grid_width: rect_width(&inset_rect(body, grid_padding(), grid_padding())),
        grid_height: rect_height(&inset_rect(body, grid_padding(), grid_padding())),
    })
}

fn grid_size_from_geometry(geometry: GridGeometry) -> Option<(u16, u16)> {
    if geometry.cell_width <= 0 || geometry.line_height <= 0 {
        return None;
    }
    let cols = (geometry.grid_width / geometry.cell_width).max(GRID_MIN_COLS);
    let rows = (geometry.grid_height / geometry.line_height).max(GRID_MIN_ROWS);
    Some((
        cols.min(u16::MAX as i32) as u16,
        rows.min(u16::MAX as i32) as u16,
    ))
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use super::*;
    use lingxia_terminal::{FrameCell, TerminalSearchMatch};

    /// A frame is row-major and its clusters live in one blob, so a fixture
    /// places text by index rather than carrying a coordinate per cell.
    fn frame(cols: u16, rows: u16, placed: &[(u16, u16, &str)]) -> TerminalFrame {
        let mut cells = vec![FrameCell::default(); usize::from(cols) * usize::from(rows)];
        let mut text = String::new();
        for (row, col, cluster) in placed {
            let index = usize::from(*row) * usize::from(cols) + usize::from(*col);
            cells[index] = FrameCell {
                text_offset: text.len() as u32,
                text_len: cluster.len() as u8,
                columns: 1,
                ..FrameCell::default()
            };
            text.push_str(cluster);
        }
        TerminalFrame {
            cols,
            rows,
            cells,
            text,
            ..TerminalFrame::default()
        }
    }

    #[test]
    #[cfg(feature = "shell-chrome")]
    fn a_pane_without_room_for_a_cell_still_has_a_nearest_one() {
        let at = |bottom, y| {
            let grid = RECT {
                left: 10,
                top: 20,
                right: 110,
                bottom,
            };
            let point = grid_point(&grid, (10, 20), (10, 3), (35, y));
            (point.col, point.row)
        };
        assert_eq!(at(20, 24), (2, 0));
        assert_eq!(at(12, 24), (2, 0));
        assert_eq!(
            (at(80, 20), at(80, 79), at(200, 190)),
            ((2, 0), (2, 2), (2, 2))
        );
    }

    #[test]
    fn search_highlights_map_absolute_lines_into_viewport() {
        let painted = TerminalFrame {
            cols: 10,
            rows: 3,
            first_line: 100,
            ..Default::default()
        };
        let search = GridSearch {
            matches: vec![
                TerminalSearchMatch {
                    start_line: 105,
                    start_col: 2,
                    end_line: 106,
                    end_col: 4,
                },
                TerminalSearchMatch {
                    start_line: 109,
                    start_col: 0,
                    end_line: 109,
                    end_col: 2,
                },
            ],
            active: Some(0),
        };
        assert_eq!(
            visible_search_highlights(
                &painted,
                Some(TerminalScrollbar {
                    total: 20,
                    offset: 5,
                    len: 3,
                }),
                &search,
            ),
            vec![
                SearchHighlight {
                    row: 0,
                    start_col: 2,
                    end_col: 10,
                    active: true,
                },
                SearchHighlight {
                    row: 1,
                    start_col: 0,
                    end_col: 4,
                    active: true,
                },
            ]
        );
    }

    #[test]
    fn search_navigation_wraps_in_both_directions() {
        assert_eq!(next_search_index(Some(2), 3, 1), Some(0));
        assert_eq!(next_search_index(Some(0), 3, -1), Some(2));
        assert_eq!(next_search_index(None, 0, 1), None);
    }

    fn at(line: i64, col: u16) -> LinePoint {
        LinePoint { line, col }
    }

    #[test]
    fn normalizes_reverse_selection() {
        let selection = GridSelection {
            anchor: at(1, 4),
            focus: at(0, 2),
            block: false,
        };
        assert_eq!(selection.normalized(), Some((at(0, 2), at(1, 4))));
    }

    #[test]
    fn a_selection_ends_when_the_text_wraps_anew() {
        let session = u64::MAX - 7;
        let select = || {
            session_grids().get_mut(&session).unwrap().selection = Some(GridSelection {
                anchor: at(0, 0),
                focus: at(0, 2),
                block: false,
            });
        };
        set_session_render(session, Some(frame(10, 3, &[])), None);
        select();
        set_session_render(session, Some(frame(10, 5, &[])), None);
        assert!(has_selection(session), "more rows move no text");
        set_session_render(session, Some(frame(6, 5, &[])), None);
        assert!(!has_selection(session));
        session_grids().remove(&session);
    }

    #[test]
    fn selection_is_clipped_to_the_viewport() {
        let selection = GridSelection {
            anchor: at(8, 3),
            focus: at(20, 5),
            block: false,
        };
        assert_eq!(
            selection.visible(10, 80, 5),
            Some((GridPoint { row: 0, col: 0 }, GridPoint { row: 4, col: 80 }))
        );
        assert_eq!(
            selection.visible(18, 80, 5),
            Some((GridPoint { row: 0, col: 0 }, GridPoint { row: 2, col: 5 }))
        );
        let block = GridSelection {
            anchor: at(8, 5),
            focus: at(20, 3),
            block: true,
        };
        assert_eq!(
            block.visible(10, 80, 5),
            Some((GridPoint { row: 0, col: 3 }, GridPoint { row: 4, col: 5 }))
        );
        assert_eq!(selection.visible(21, 80, 5), None);
        assert_eq!(selection.visible(0, 80, 5), None);
    }

    #[test]
    fn a_drag_from_a_word_takes_whole_words_on_either_side() {
        let point = |line, col| LinePoint { line, col };
        let first = (point(5, 10), point(5, 14));
        let after = extend_by_unit(first, (point(6, 0), point(6, 3)));
        assert_eq!((after.anchor, after.focus), (first.0, point(6, 3)));
        let before = extend_by_unit(first, (point(5, 2), point(5, 6)));
        assert_eq!((before.anchor, before.focus), (first.1, point(5, 2)));
        let same = extend_by_unit(first, first);
        assert_eq!((same.anchor, same.focus), first);
    }

    #[test]
    fn a_dragged_tab_goes_past_those_whose_middle_it_passed() {
        let tab = |id: u64, left: i32| {
            let rect = RECT {
                left,
                top: 0,
                right: left + 100,
                bottom: 30,
            };
            (id, rect)
        };
        let titles = [tab(1, 0), tab(2, 100), tab(3, 200)];
        assert_eq!(place_in_strip(&titles, 1, 149), 0);
        assert_eq!(place_in_strip(&titles, 1, 151), 1);
        assert_eq!(place_in_strip(&titles, 1, 900), 2);
        assert_eq!(place_in_strip(&titles, 3, -5), 0);
    }

    #[test]
    fn a_drag_scrolls_faster_further_out() {
        assert_eq!(autoscroll_rows(100, 500, 20, 100), None);
        assert_eq!(autoscroll_rows(100, 500, 20, 499), None);
        assert_eq!(autoscroll_rows(100, 500, 20, 99), Some(-1));
        assert_eq!(autoscroll_rows(100, 500, 20, 545), Some(3));
        assert_eq!(autoscroll_rows(100, 500, 20, 5000), Some(8));
    }

    #[test]
    fn terminal_cursor_rect_tracks_the_grid_cell() {
        assert_eq!(
            cursor_rect_for_grid(
                RECT {
                    left: 8,
                    top: 20,
                    right: 808,
                    bottom: 420,
                },
                7,
                3,
                80,
                20,
                10,
                20,
            ),
            Some(RECT {
                left: 78,
                top: 80,
                right: 88,
                bottom: 100,
            })
        );
    }
}

/// Record where a panel's body is being drawn, so the PTY can be sized to it
/// before any pane has reported geometry.
pub(super) fn set_panel_body(panel_id: &str, body: RECT) {
    panel_grids().entry(panel_id.to_string()).or_default().body = Some(body);
}

/// Hand one pane's snapshot to the renderer, recording the geometry it is
/// being drawn at so the facade can keep the PTY sized to the rect.
pub(super) fn with_pane(
    session_id: u64,
    rect: RECT,
    cell: (i32, i32),
    draw: impl FnOnce(
        &TerminalFrame,
        &TerminalImageSnapshot,
        PaneView,
        Option<(GridPoint, GridPoint, bool)>,
        &[SearchHighlight],
        &[LinkUnderline],
    ),
) {
    let mut grids = session_grids();
    let state = grids.entry(session_id).or_default();
    state.geometry = Some(GridGeometry {
        cell_width: cell.0.max(1),
        line_height: cell.1.max(1),
        grid_width: (rect.right - rect.left) - 2 * grid_padding(),
        grid_height: (rect.bottom - rect.top) - 2 * grid_padding(),
    });
    let selection = state.selection.and_then(|selection| {
        let frame = state.frame.as_ref()?;
        let top = state.first_line() + state.top_line();
        let (start, end) = selection.visible(top, frame.cols, frame.rows)?;
        Some((start, end, selection.block))
    });
    let view = PaneView {
        scrollbar: state.scrollbar,
        exited: state.exited,
        focused: state.focused,
        cursor_off: state.cursor_off && state.composition.is_none(),
    };
    let composed = match (&state.frame, &state.composition) {
        (Some(frame), Some((text, caret))) => Some(frame.composing(text, *caret)),
        _ => None,
    };
    if let Some(frame) = composed.as_ref().or(state.frame.as_ref()) {
        let search = visible_search_highlights(frame, state.scrollbar, &state.search);
        let top = state.top_line();
        let link: Vec<LinkUnderline> = state
            .link
            .iter()
            .filter(|span| (top..top + i64::from(frame.rows)).contains(&span.line))
            .map(|span| LinkUnderline {
                row: (span.line - top) as u16,
                start_col: span.start_col,
                end_col: span.end_col.min(frame.cols),
            })
            .collect();
        draw(frame, &state.images, view, selection, &search, &link);
    }
}
