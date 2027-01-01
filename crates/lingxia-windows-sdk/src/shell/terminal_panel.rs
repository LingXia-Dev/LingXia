//! Native terminal panel sessions for the Windows shell.
//!
//! Owns all terminal *policy* for the Windows native terminal panel,
//! mirroring the macOS terminal workspace UX:
//!
//! - Multi-tab model: each tab ([`TerminalTab`]) owns a *pane tree* of PTY
//!   sessions ([`PaneNode`]); the panel shows the ACTIVE tab's panes laid
//!   out side by side / stacked, inactive tabs keep running. A tab keeps
//!   one id for life, whichever pane has focus.
//! - Split: the focused pane splits left/right/up/down into two panes
//!   (a fresh PTY session), mirroring the macOS surface context menu.
//! - New tab/split sessions inherit the focused pane's current directory,
//!   matching the macOS terminal workspace rather than the host process cwd.
//! - `exit` closes: a pane whose session exited is removed and its sibling
//!   takes its place; the last pane of a tab closes the tab; closing the
//!   last tab closes the whole panel.
//! - Rename: tab titles default to the focused session's reported title and
//!   can be overridden per tab (inline rename via the shell's EDIT helper).
//! - Maximize: the panel toggles between its dock height and the whole
//!   content area (mechanics live in lingxia-webview's group layout).
//!
//! The webview layer supplies only generic mechanics (panel rects,
//! tab-strip data, chrome events); the shell layer draws the dock, the pane
//! grids, and hosts the inline rename editor.

#[cfg(feature = "terminal-runtime")]
use std::collections::HashMap;
#[cfg(feature = "terminal-runtime")]
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(feature = "terminal-runtime")]
use std::sync::{Arc, Mutex, OnceLock};
#[cfg(feature = "terminal-runtime")]
use std::thread;
#[cfg(feature = "terminal-runtime")]
use std::time::{Duration, Instant};

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
use crate::dpi::px;
#[cfg(feature = "terminal-runtime")]
use lingxia_terminal::TerminalSnapshot;
use lingxia_windows_contract::WindowsPanelPosition;
#[cfg(feature = "terminal-runtime")]
use lingxia_windows_contract::{WindowsHostPanelKeyEvent, WindowsHostPanelTab};
#[cfg(feature = "terminal-runtime")]
use windows::Win32::Foundation::RECT;

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
static SEARCH_GENERATIONS: OnceLock<Mutex<HashMap<u64, u64>>> = OnceLock::new();

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn search_generations() -> std::sync::MutexGuard<'static, HashMap<u64, u64>> {
    SEARCH_GENERATIONS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Direction a pane splits in, mirroring the macOS surface context menu.
#[cfg(feature = "shell-chrome")]
#[cfg_attr(not(feature = "terminal-runtime"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SplitDir {
    Left,
    Right,
    Up,
    Down,
}

/// Thickness of the gap between two sibling panes - a thin hairline
/// divider in the iTerm style (the grab area is widened separately for drag).
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn pane_divider() -> i32 {
    px(1)
}

/// How a split node arranges its two children.
#[cfg(feature = "terminal-runtime")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PaneOrientation {
    /// Side by side, separated by a vertical divider.
    Cols,
    /// Stacked, separated by a horizontal divider.
    Rows,
}

/// A tab's pane layout: either a single PTY session (leaf) or a split of
/// two child trees sharing the space by `ratio` (the first child's share).
#[cfg(feature = "terminal-runtime")]
enum PaneNode {
    Leaf(u64),
    Split {
        orient: PaneOrientation,
        /// First child's fraction of the long axis, in `0.05..=0.95`.
        ratio: f32,
        first: Box<PaneNode>,
        second: Box<PaneNode>,
    },
}

/// Lock-free copy of a pane tree used while assembling an automation
/// snapshot. Grid state has its own mutex, so carrying the live tree across
/// that lookup would invert the renderer's lock order.
#[cfg(feature = "terminal-runtime")]
#[derive(Clone)]
enum AutomationPaneNode {
    Leaf(u64),
    Split {
        orient: PaneOrientation,
        first: Box<AutomationPaneNode>,
        second: Box<AutomationPaneNode>,
    },
}

#[cfg(feature = "terminal-runtime")]
impl From<&PaneNode> for AutomationPaneNode {
    fn from(value: &PaneNode) -> Self {
        match value {
            PaneNode::Leaf(id) => Self::Leaf(*id),
            PaneNode::Split {
                orient,
                first,
                second,
                ..
            } => Self::Split {
                orient: *orient,
                first: Box::new(Self::from(first.as_ref())),
                second: Box::new(Self::from(second.as_ref())),
            },
        }
    }
}

#[cfg(feature = "terminal-runtime")]
struct AutomationTabState {
    id: u64,
    focused: u64,
    active: bool,
    tree: AutomationPaneNode,
}

#[cfg(feature = "terminal-runtime")]
impl PaneNode {
    /// Moves the divider nearest around `target` towards `dir`. Returns whether there is one.
    #[cfg(feature = "shell-chrome")]
    fn move_divider(&mut self, target: u64, dir: SplitDir) -> bool {
        let Self::Split {
            orient,
            ratio,
            first,
            second,
        } = self
        else {
            return false;
        };
        let mut inside = Vec::new();
        first.collect(&mut inside);
        let child = if inside.contains(&target) {
            first
        } else {
            second
        };
        if child.move_divider(target, dir) {
            return true;
        }
        let step = match (orient, dir) {
            (PaneOrientation::Cols, SplitDir::Left) | (PaneOrientation::Rows, SplitDir::Up) => {
                -0.03
            }
            (PaneOrientation::Cols, SplitDir::Right) | (PaneOrientation::Rows, SplitDir::Down) => {
                0.03
            }
            _ => return false,
        };
        *ratio = (*ratio + step).clamp(0.05, 0.95);
        true
    }

    /// Collects every leaf session id, left-to-right / top-to-bottom.
    fn collect(&self, out: &mut Vec<u64>) {
        match self {
            PaneNode::Leaf(id) => out.push(*id),
            PaneNode::Split { first, second, .. } => {
                first.collect(out);
                second.collect(out);
            }
        }
    }

    /// First leaf session id in layout order (focus fallback after a close).
    fn first_leaf(&self) -> u64 {
        match self {
            PaneNode::Leaf(id) => *id,
            PaneNode::Split { first, .. } => first.first_leaf(),
        }
    }

    /// Replaces the leaf `target` with a split adding `new_id` on the
    /// `dir` side. Returns `true` once the target leaf was found.
    #[cfg(feature = "shell-chrome")]
    fn split(&mut self, target: u64, new_id: u64, dir: SplitDir) -> bool {
        match self {
            PaneNode::Leaf(id) if *id == target => {
                let orient = match dir {
                    SplitDir::Left | SplitDir::Right => PaneOrientation::Cols,
                    SplitDir::Up | SplitDir::Down => PaneOrientation::Rows,
                };
                let existing = PaneNode::Leaf(*id);
                let fresh = PaneNode::Leaf(new_id);
                let (first, second) = match dir {
                    SplitDir::Right | SplitDir::Down => (existing, fresh),
                    SplitDir::Left | SplitDir::Up => (fresh, existing),
                };
                *self = PaneNode::Split {
                    orient,
                    ratio: 0.5,
                    first: Box::new(first),
                    second: Box::new(second),
                };
                true
            }
            PaneNode::Leaf(_) => false,
            PaneNode::Split { first, second, .. } => {
                first.split(target, new_id, dir) || second.split(target, new_id, dir)
            }
        }
    }

    /// Moves an existing leaf beside `target` without replacing its PTY
    /// session. The source is first collapsed out of its old parent, then
    /// inserted through the same split path used for a fresh pane.
    #[cfg(feature = "shell-chrome")]
    fn move_leaf(&mut self, source: u64, target: u64, dir: SplitDir) -> bool {
        if source == target {
            return false;
        }
        let mut sessions = Vec::new();
        self.collect(&mut sessions);
        if !sessions.contains(&source) || !sessions.contains(&target) {
            return false;
        }

        // A valid move always leaves at least the target leaf behind.
        let Some(mut root) = remove_leaf(std::mem::replace(self, PaneNode::Leaf(source)), source)
        else {
            return false;
        };
        let moved = root.split(target, source, dir);
        *self = root;
        moved
    }
}

/// Removes leaf `target` from `node`, collapsing the parent split into the
/// surviving sibling. Returns `None` when the whole tree was the target
/// (i.e. the tab is now empty).
#[cfg(feature = "terminal-runtime")]
fn remove_leaf(node: PaneNode, target: u64) -> Option<PaneNode> {
    match node {
        PaneNode::Leaf(id) => (id != target).then_some(PaneNode::Leaf(id)),
        PaneNode::Split {
            orient,
            ratio,
            first,
            second,
        } => match (remove_leaf(*first, target), remove_leaf(*second, target)) {
            (Some(first), Some(second)) => Some(PaneNode::Split {
                orient,
                ratio,
                first: Box::new(first),
                second: Box::new(second),
            }),
            (Some(only), None) | (None, Some(only)) => Some(only),
            (None, None) => None,
        },
    }
}

/// Lays `node` out within `rect`, pushing `(session_id, rect)` for each
/// leaf. Sibling panes are separated by a [`pane_divider`]-wide gap.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn layout_node(node: &PaneNode, rect: RECT, out: &mut Vec<(u64, RECT)>) {
    match node {
        PaneNode::Leaf(id) => out.push((*id, rect)),
        PaneNode::Split {
            orient,
            ratio,
            first,
            second,
        } => {
            let (r1, r2) = split_rect(rect, *orient, *ratio);
            layout_node(first, r1, out);
            layout_node(second, r2, out);
        }
    }
}

/// Splits `rect` into the two child rects of a split node, reserving the
/// divider gap between them.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn split_rect(rect: RECT, orient: PaneOrientation, ratio: f32) -> (RECT, RECT) {
    let ratio = ratio.clamp(0.05, 0.95);
    match orient {
        PaneOrientation::Cols => {
            let usable = (rect.right - rect.left - pane_divider()).max(0);
            let first_w = (usable as f32 * ratio).round() as i32;
            let mid = rect.left + first_w;
            (
                RECT { right: mid, ..rect },
                RECT {
                    left: mid + pane_divider(),
                    ..rect
                },
            )
        }
        PaneOrientation::Rows => {
            let usable = (rect.bottom - rect.top - pane_divider()).max(0);
            let first_h = (usable as f32 * ratio).round() as i32;
            let mid = rect.top + first_h;
            (
                RECT {
                    bottom: mid,
                    ..rect
                },
                RECT {
                    top: mid + pane_divider(),
                    ..rect
                },
            )
        }
    }
}

/// One terminal tab: a pane tree plus its title state. `auto_title` tracks
/// the focused session's reported title; `custom_title` (set by rename)
/// wins when present.
#[cfg(feature = "terminal-runtime")]
struct TerminalTab {
    id: u64,
    root: PaneNode,
    /// Session id of the focused pane (receives input and pane actions).
    focused: u64,
    /// The focused pane fills the tab; the others keep running behind it.
    #[cfg_attr(not(feature = "shell-chrome"), allow(dead_code))]
    zoomed: bool,
    custom_title: Option<String>,
    auto_title: String,
    status: Option<lingxia_windows_contract::WindowsHostPanelTabStatus>,
    /// In percent, of the program at work the status is about.
    progress: Option<u8>,
}

#[cfg(feature = "terminal-runtime")]
impl TerminalTab {
    fn new(session_id: u64) -> Self {
        static NEXT_TAB_ID: AtomicU64 = AtomicU64::new(1);
        Self {
            id: NEXT_TAB_ID.fetch_add(1, Ordering::Relaxed),
            root: PaneNode::Leaf(session_id),
            focused: session_id,
            zoomed: false,
            custom_title: None,
            auto_title: String::new(),
            status: None,
            progress: None,
        }
    }

    fn sessions(&self) -> Vec<u64> {
        let mut out = Vec::new();
        self.root.collect(&mut out);
        out
    }

    #[cfg(feature = "shell-chrome")]
    fn zoomed_pane(&self) -> Option<u64> {
        (self.zoomed && matches!(self.root, PaneNode::Split { .. })).then_some(self.focused)
    }

    /// The panes on screen and where each is drawn within `body`.
    #[cfg(feature = "shell-chrome")]
    fn layout(&self, body: RECT) -> Vec<(u64, RECT)> {
        if let Some(session_id) = self.zoomed_pane() {
            return vec![(session_id, body)];
        }
        let mut frames = Vec::new();
        layout_node(&self.root, body, &mut frames);
        frames
    }

    fn display_title(&self) -> String {
        self.custom_title
            .as_deref()
            .filter(|title| !title.is_empty())
            .or_else(|| Some(self.auto_title.as_str()).filter(|title| !title.is_empty()))
            .map(str::to_string)
            .unwrap_or_else(|| lingxia_logic::i18n::t(lingxia_logic::I18nKey::TerminalTitle))
    }
}

#[cfg(feature = "terminal-runtime")]
struct WindowsTerminalPanel {
    tabs: Vec<TerminalTab>,
    /// Index of the active tab in `tabs`.
    active: usize,
    maximized: bool,
    /// The layout's last word on whether this panel fills the content area.
    /// A re-present carrying the same value is incidental — a title change
    /// syncing the shell — and must not overwrite the user's own toggle; a
    /// different value is the layout moving the panel between roles, which
    /// the user's toggle does not get to veto.
    projected_maximized: Option<bool>,
    /// Whether this panel was presented as a `main` workspace surface.
    presentation_main: bool,
    /// When set, keyboard input to the panel's panes is dropped (the menu's
    /// "Terminal Read-only" toggle), mirroring the macOS surface.
    read_only: bool,
    /// Stop flag of the panel's poll thread.
    stop: Arc<AtomicBool>,
    /// Tab strip last pushed to the webview layer (pushed only on change).
    published_tabs: Vec<WindowsHostPanelTab>,
}

#[cfg(feature = "terminal-runtime")]
impl WindowsTerminalPanel {
    fn active_tab(&self) -> Option<&TerminalTab> {
        self.tabs.get(self.active)
    }

    fn active_tab_mut(&mut self) -> Option<&mut TerminalTab> {
        self.tabs.get_mut(self.active)
    }
}

#[cfg(feature = "terminal-runtime")]
static WINDOWS_TERMINAL_PANELS: OnceLock<Mutex<HashMap<String, WindowsTerminalPanel>>> =
    OnceLock::new();

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
static TERMINAL_WHEEL_REMAINDERS: OnceLock<Mutex<HashMap<u64, (bool, i32)>>> = OnceLock::new();

#[cfg(feature = "terminal-runtime")]
fn windows_terminal_panels() -> std::sync::MutexGuard<'static, HashMap<String, WindowsTerminalPanel>>
{
    WINDOWS_TERMINAL_PANELS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        // The registry map has no invariants that poisoning can break.
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whether `panel_id` is a terminal this module opened. Each workspace has its own id.
#[cfg_attr(not(feature = "shell-chrome"), allow(dead_code))]
pub(crate) fn is_terminal_panel(panel_id: &str) -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        windows_terminal_panels().contains_key(panel_id)
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = panel_id;
        false
    }
}

pub(super) fn open_windows_terminal_panel(
    panel_id: &str,
    title: &str,
    position: WindowsPanelPosition,
) -> Result<(), String> {
    #[cfg(feature = "terminal-runtime")]
    if lingxia_terminal::backend_available() {
        return open_windows_terminal_session_panel(panel_id, title, position);
    }
    lingxia_windows_contract::show_interactive_host_panel(
        panel_id,
        title,
        terminal_panel_status_text(),
        position,
    )
    .map_err(|err| err.to_string())
}

pub(super) fn show_existing_windows_terminal_panel(
    panel_id: &str,
    title: &str,
    position: WindowsPanelPosition,
) -> Result<bool, String> {
    #[cfg(feature = "terminal-runtime")]
    {
        if !windows_terminal_panels().contains_key(panel_id) {
            return Ok(false);
        }
        let body = super::terminal_grid::panel_snapshot_text(panel_id)
            .filter(|body| !body.trim().is_empty())
            .unwrap_or_else(|| "Terminal session started".to_string());
        lingxia_windows_contract::show_interactive_host_panel(panel_id, title, &body, position)
            .map_err(|err| err.to_string())?;
        publish_tab_strip(panel_id);
        publish_active_snapshot(panel_id);
        Ok(true)
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = (panel_id, title, position);
        Ok(false)
    }
}

fn terminal_panel_status_text() -> &'static str {
    #[cfg(feature = "terminal-runtime")]
    {
        if lingxia_terminal::backend_available() {
            "Terminal session is waiting for output"
        } else {
            "Terminal runtime is not available"
        }
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        "Terminal runtime is disabled"
    }
}

// ---- Chrome-event entry points (called from the shell facade). All are
// no-ops without the terminal runtime; the chrome only emits these events
// for terminal panels this module opened. ----

/// Makes `tab_id` the panel's active tab and shows its panes.
pub(super) fn activate_terminal_tab(panel_id: &str, tab_id: u64) {
    #[cfg(feature = "terminal-runtime")]
    {
        {
            let mut panels = windows_terminal_panels();
            let Some(panel) = panels.get_mut(panel_id) else {
                return;
            };
            let Some(index) = panel.tabs.iter().position(|tab| tab.id == tab_id) else {
                return;
            };
            panel.active = index;
        }
        publish_tab_strip(panel_id);
        publish_active_snapshot(panel_id);
    }
    #[cfg(not(feature = "terminal-runtime"))]
    let _ = (panel_id, tab_id);
}

/// Moves a tab to where the pointer drags it, and shows it.
#[cfg(feature = "shell-chrome")]
pub(crate) fn drag_terminal_tab(panel_id: &str, tab_id: u64, x: i32) {
    #[cfg(feature = "terminal-runtime")]
    {
        let Some(to) = super::terminal_grid::tab_place_at(panel_id, tab_id, x) else {
            return;
        };
        let shown = {
            let mut panels = windows_terminal_panels();
            let Some(panel) = panels.get_mut(panel_id) else {
                return;
            };
            let Some(from) = panel.tabs.iter().position(|tab| tab.id == tab_id) else {
                return;
            };
            let to = to.min(panel.tabs.len() - 1);
            let shown = panel.active == from;
            if shown && from == to {
                return;
            }
            let tab = panel.tabs.remove(from);
            panel.tabs.insert(to, tab);
            panel.active = to;
            shown
        };
        publish_tab_strip(panel_id);
        if !shown {
            publish_active_snapshot(panel_id);
        }
    }
    #[cfg(not(feature = "terminal-runtime"))]
    let _ = (panel_id, tab_id, x);
}

/// Closes `tab_id`'s tab (terminating every pane session in it) and
/// activates a neighbor; closing the last tab closes the whole panel.
pub(super) fn close_terminal_tab(panel_id: &str, tab_id: u64) {
    #[cfg(feature = "terminal-runtime")]
    {
        let session_ids = {
            let panels = windows_terminal_panels();
            let Some(panel) = panels.get(panel_id) else {
                return;
            };
            let Some(tab) = panel.tabs.iter().find(|tab| tab.id == tab_id) else {
                return;
            };
            tab.sessions()
        };
        #[cfg(feature = "shell-chrome")]
        ask_to_close(panel_id, session_ids);
        #[cfg(not(feature = "shell-chrome"))]
        close_terminal_tab_by_sessions(panel_id, &session_ids);
    }
    #[cfg(not(feature = "terminal-runtime"))]
    let _ = (panel_id, tab_id);
}

/// Creates a new session/tab in the panel and activates it.
pub(super) fn open_terminal_tab(panel_id: &str) {
    #[cfg(feature = "terminal-runtime")]
    open_tab_with(panel_id, None);
    #[cfg(not(feature = "terminal-runtime"))]
    let _ = panel_id;
}

/// Opens a tab with a shell of `lingxia_terminal::shells`, or the user's own.
#[cfg(feature = "terminal-runtime")]
fn open_tab_with(panel_id: &str, shell: Option<String>) {
    let session_id = create_panel_session(panel_id, active_session_id(panel_id), shell);
    if session_id == 0 {
        log::warn!("failed to create terminal session for new tab in {panel_id}");
        return;
    }
    {
        let mut panels = windows_terminal_panels();
        let Some(panel) = panels.get_mut(panel_id) else {
            lingxia::terminal::close_session(session_id);
            return;
        };
        panel.tabs.push(TerminalTab::new(session_id));
        panel.active = panel.tabs.len() - 1;
    }
    publish_tab_strip(panel_id);
    publish_active_snapshot(panel_id);
}

/// Lets the user pick the shell of a new tab.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn show_shell_menu(panel_id: &str) {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let Some(window) = super::terminal_grid::panel_window(panel_id) else {
        return;
    };
    let mut at = POINT::default();
    if unsafe { GetCursorPos(&mut at) }.is_err() {
        return;
    }
    let shells: Vec<String> = lingxia_terminal::shells()
        .into_iter()
        .map(|shell| shell.name)
        .collect();
    let entries = shells
        .iter()
        .map(|name| super::context_menu::ContextMenuEntry {
            label: name.clone(),
            enabled: true,
            checked: false,
            separator: false,
            icon: None,
            icon_svg: None,
        })
        .collect();
    let panel_id = panel_id.to_string();
    super::context_menu::show_context_menu_entries(
        window,
        (at.x, at.y),
        entries,
        Arc::new(move |index| {
            if let Some(name) = shells.get(index) {
                open_tab_with(&panel_id, Some(name.clone()));
            }
        }),
    );
}

/// Splits the active tab's focused pane in `dir`, creating a fresh session
/// for the new pane and focusing it.
#[cfg_attr(
    not(all(feature = "terminal-runtime", feature = "shell-chrome")),
    allow(dead_code)
)]
pub(super) fn split_focused_pane(panel_id: &str, dir: SplitDir) -> bool {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        let beside = active_session_id(panel_id);
        let shell = beside.and_then(lingxia::terminal::session_shell);
        let session_id = create_panel_session(panel_id, beside, shell);
        if session_id == 0 {
            log::warn!("failed to create terminal session to split pane in {panel_id}");
            return false;
        }
        let split = {
            let mut panels = windows_terminal_panels();
            let Some(tab) = panels
                .get_mut(panel_id)
                .and_then(|panel| panel.active_tab_mut())
            else {
                lingxia::terminal::close_session(session_id);
                return false;
            };
            let target = tab.focused;
            if tab.root.split(target, session_id, dir) {
                tab.focused = session_id;
                tab.zoomed = false;
                true
            } else {
                false
            }
        };
        if split {
            publish_tab_strip(panel_id);
            publish_active_snapshot(panel_id);
        } else {
            lingxia::terminal::close_session(session_id);
        }
        split
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    {
        let _ = (panel_id, dir);
        false
    }
}

/// Closes the active tab's focused pane; its sibling takes the space. When
/// it was the tab's last pane the tab closes (and the panel, if last tab).
#[cfg_attr(
    not(all(feature = "terminal-runtime", feature = "shell-chrome")),
    allow(dead_code)
)]
pub(super) fn close_focused_pane(panel_id: &str) {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        let focused = {
            let panels = windows_terminal_panels();
            panels
                .get(panel_id)
                .and_then(|panel| panel.active_tab())
                .map(|tab| tab.focused)
        };
        if let Some(focused) = focused {
            ask_to_close(panel_id, vec![focused]);
        }
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    let _ = panel_id;
}

/// Focuses the pane under `(client_x, client_y)` (host-window client
/// coordinates) in the active tab, if a pane covers that point.
#[cfg_attr(
    not(all(feature = "terminal-runtime", feature = "shell-chrome")),
    allow(dead_code)
)]
pub(super) fn focus_pane_at(panel_id: &str, client_x: i32, client_y: i32) {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        let body = super::terminal_grid::panel_body_rect(panel_id);
        let Some(body) = body else {
            return;
        };
        let changed = {
            let mut panels = windows_terminal_panels();
            let Some(panel) = panels.get_mut(panel_id) else {
                return;
            };
            let Some(tab) = panel.active_tab_mut() else {
                return;
            };
            let frames = tab.layout(body);
            let hit = frames.iter().find(|(_, rect)| {
                client_x >= rect.left
                    && client_x < rect.right
                    && client_y >= rect.top
                    && client_y < rect.bottom
            });
            match hit {
                Some((session_id, _)) if *session_id != tab.focused => {
                    tab.focused = *session_id;
                    true
                }
                _ => false,
            }
        };
        if changed {
            publish_active_snapshot(panel_id);
        }
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    let _ = (panel_id, client_x, client_y);
}

/// Scrolls the pane under a host-client point. Wheel gestures follow the
/// pointer instead of whichever split pane owns keyboard focus.
#[cfg_attr(
    not(all(feature = "terminal-runtime", feature = "shell-chrome")),
    allow(dead_code)
)]
pub(crate) fn scroll_pane_at(
    panel_id: &str,
    client_x: i32,
    client_y: i32,
    wheel_delta: i32,
    sideways: bool,
) -> bool {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        if wheel_delta == 0 {
            return false;
        }
        let Some((session_id, col, row)) =
            super::terminal_grid::session_cell_at(panel_id, client_x, client_y)
        else {
            return false;
        };

        const WHEEL_DELTA: i32 = 120;
        const ROWS_PER_NOTCH: i32 = 3;
        let turns = {
            let remainders = TERMINAL_WHEEL_REMAINDERS.get_or_init(|| Mutex::new(HashMap::new()));
            let mut remainders = remainders
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let (direction, remainder) = remainders.entry(session_id).or_default();
            if *direction != sideways {
                (*direction, *remainder) = (sideways, 0);
            }
            *remainder += wheel_delta.saturating_mul(ROWS_PER_NOTCH);
            let rows = *remainder / WHEEL_DELTA;
            *remainder %= WHEEL_DELTA;
            if *remainder == 0 {
                remainders.remove(&session_id);
            }
            rows
        };
        if turns == 0 {
            return true;
        }
        let [shift, alt, ctrl] = modifiers_down();
        let wheel = lingxia_terminal::TerminalWheel {
            rows: if sideways { 0 } else { -turns },
            columns: if sideways { turns } else { 0 },
            col,
            row,
            shift,
            alt,
            ctrl,
            to_program: !is_panel_read_only(panel_id),
        };
        if !lingxia_terminal::terminal_wheel(session_id, wheel) {
            return false;
        }
        super::terminal_grid::reveal_scrollbar(session_id);
        publish_session_frame(panel_id, session_id);
        invalidate_panel(panel_id);
        true
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    {
        let _ = (panel_id, client_x, client_y, wheel_delta, sideways);
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(feature = "terminal-runtime"), allow(dead_code))]
pub(crate) enum MouseButton {
    Left,
    Middle,
    Right,
}

/// Buttons held over a terminal whose program tracks the mouse. Events go to that pane until the
/// last release, wherever the pointer is.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
#[derive(Clone)]
struct MouseCapture {
    panel_id: String,
    session_id: u64,
    /// In the order pressed; never empty.
    held: Vec<MouseButton>,
    cell: (u16, u16),
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn mouse_capture() -> std::sync::MutexGuard<'static, Option<MouseCapture>> {
    static CAPTURE: Mutex<Option<MouseCapture>> = Mutex::new(None);
    CAPTURE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Shift, Alt and Control.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn modifiers_down() -> [bool; 3] {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
    [VK_SHIFT, VK_MENU, VK_CONTROL].map(|key| unsafe { GetKeyState(i32::from(key.0)) < 0 })
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn send_mouse(
    session_id: u64,
    action: lingxia_terminal::TerminalMouseAction,
    (col, row): (u16, u16),
) -> bool {
    let [shift, alt, ctrl] = modifiers_down();
    lingxia_terminal::terminal_mouse_event(
        session_id,
        lingxia_terminal::TerminalMouseEvent {
            action,
            col,
            row,
            shift,
            alt,
            ctrl,
        },
    )
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn engine_button(button: MouseButton) -> lingxia_terminal::TerminalMouseButton {
    match button {
        MouseButton::Left => lingxia_terminal::TerminalMouseButton::Left,
        MouseButton::Middle => lingxia_terminal::TerminalMouseButton::Middle,
        MouseButton::Right => lingxia_terminal::TerminalMouseButton::Right,
    }
}

/// Gives a press to the program under the pointer if it tracks the mouse. With Shift held the
/// press stays the shell's, for selecting text and the context menu.
#[cfg_attr(
    not(all(feature = "terminal-runtime", feature = "shell-chrome")),
    allow(dead_code)
)]
pub(crate) fn begin_terminal_mouse(panel_id: &str, x: i32, y: i32, button: MouseButton) -> bool {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT};
        let action = lingxia_terminal::TerminalMouseAction::Press(engine_button(button));
        // Another button while one is held is part of the same gesture.
        let joined = mouse_capture().as_mut().map(|capture| {
            if !capture.held.contains(&button) {
                capture.held.push(button);
            }
            (capture.session_id, capture.cell)
        });
        if let Some((session_id, cell)) = joined {
            send_mouse(session_id, action, cell);
            return true;
        }
        if is_panel_read_only(panel_id) || unsafe { GetKeyState(i32::from(VK_SHIFT.0)) < 0 } {
            return false;
        }
        let Some((session_id, col, row)) = super::terminal_grid::session_cell_at(panel_id, x, y)
        else {
            return false;
        };
        if !send_mouse(session_id, action, (col, row)) {
            return false;
        }
        *mouse_capture() = Some(MouseCapture {
            panel_id: panel_id.to_string(),
            session_id,
            held: vec![button],
            cell: (col, row),
        });
        clear_panel_selection(panel_id, session_id);
        true
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    {
        let _ = (panel_id, x, y, button);
        false
    }
}

/// Reports movement of a held button. Returns whether a program holds the mouse.
#[cfg_attr(
    not(all(feature = "terminal-runtime", feature = "shell-chrome")),
    allow(dead_code)
)]
pub(crate) fn update_terminal_mouse(x: i32, y: i32) -> bool {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        let Some(capture) = mouse_capture().clone() else {
            return false;
        };
        if let Some(cell) =
            super::terminal_grid::cell_in_session(&capture.panel_id, capture.session_id, x, y)
            && cell != capture.cell
        {
            if let Some(active) = mouse_capture().as_mut() {
                active.cell = cell;
            }
            let button = capture.held.first().copied().map(engine_button);
            send_mouse(
                capture.session_id,
                lingxia_terminal::TerminalMouseAction::Move(button),
                cell,
            );
        }
        true
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    {
        let _ = (x, y);
        false
    }
}

/// Reports movement with no button held, for programs that follow the pointer.
#[cfg_attr(
    not(all(feature = "terminal-runtime", feature = "shell-chrome")),
    allow(dead_code)
)]
pub(crate) fn hover_terminal_mouse(panel_id: &str, x: i32, y: i32) {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        static LAST: Mutex<Option<(u64, u16, u16)>> = Mutex::new(None);
        if is_panel_read_only(panel_id) {
            return;
        }
        let Some(cell) = super::terminal_grid::session_cell_at(panel_id, x, y) else {
            return;
        };
        let previous = LAST
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .replace(cell);
        if previous != Some(cell) {
            let (session_id, col, row) = cell;
            send_mouse(
                session_id,
                lingxia_terminal::TerminalMouseAction::Move(None),
                (col, row),
            );
        }
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    let _ = (panel_id, x, y);
}

/// Whether a program still holds the mouse.
#[cfg_attr(
    not(all(feature = "terminal-runtime", feature = "shell-chrome")),
    allow(dead_code)
)]
pub(crate) fn terminal_mouse_held() -> bool {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        mouse_capture().is_some()
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    {
        false
    }
}

/// Reports the release of `button`, or of every held one when capture was lost. Returns whether
/// a program held the mouse with it.
#[cfg_attr(
    not(all(feature = "terminal-runtime", feature = "shell-chrome")),
    allow(dead_code)
)]
pub(crate) fn end_terminal_mouse(button: Option<MouseButton>) -> bool {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        let (session_id, cell, released) = {
            let mut active = mouse_capture();
            let Some(capture) = active.as_mut() else {
                return false;
            };
            let released: Vec<MouseButton> = capture
                .held
                .iter()
                .copied()
                .filter(|held| button.is_none_or(|button| *held == button))
                .collect();
            capture.held.retain(|held| !released.contains(held));
            let (session_id, cell) = (capture.session_id, capture.cell);
            if capture.held.is_empty() {
                *active = None;
            }
            (session_id, cell, released)
        };
        for &button in &released {
            let action = lingxia_terminal::TerminalMouseAction::Release(engine_button(button));
            send_mouse(session_id, action, cell);
        }
        !released.is_empty()
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    {
        let _ = button;
        false
    }
}

/// `extend` moves the end of the selection there is, as Shift does. `block` selects the same columns
/// of every line, as Alt does.
pub(crate) fn begin_terminal_selection(
    panel_id: &str,
    client_x: i32,
    client_y: i32,
    extend: bool,
    block: bool,
) -> bool {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        let started = super::terminal_grid::begin_selection_at(
            panel_id, client_x, client_y, None, extend, block,
        );
        if started {
            invalidate_panel(panel_id);
        }
        started
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    {
        let _ = (panel_id, client_x, client_y, extend, block);
        false
    }
}

pub(crate) fn update_terminal_selection(panel_id: &str, client_x: i32, client_y: i32) -> bool {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        let updated = super::terminal_grid::update_selection_at(panel_id, client_x, client_y);
        if updated {
            invalidate_panel(panel_id);
        }
        updated
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    {
        let _ = (panel_id, client_x, client_y);
        false
    }
}

/// Scrolls towards a selection drag held outside its pane, extending the selection.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn autoscroll_selection(panel_id: &str) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor};

    let Some(hwnd) = super::terminal_grid::panel_window(panel_id) else {
        return;
    };
    let hwnd = HWND(hwnd as *mut _);
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    let _scale = crate::dpi::enter_window_scale(if root.0.is_null() { hwnd } else { root });
    let Some((session_id, rows, (x, y))) = super::terminal_grid::selection_autoscroll(panel_id)
    else {
        return;
    };
    // Never the program's wheel: this moves the view of its history.
    if !lingxia_terminal::terminal_scroll(session_id, rows, 0, 0, false) {
        return;
    }
    super::terminal_grid::reveal_scrollbar(session_id);
    publish_session_frame(panel_id, session_id);
    super::terminal_grid::update_selection_at(panel_id, x, y);
    invalidate_panel(panel_id);
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
static LAST_DOUBLE_CLICK: Mutex<Option<(Instant, (i32, i32))>> = Mutex::new(None);

/// Selects the word under a double click.
#[cfg_attr(
    not(all(feature = "terminal-runtime", feature = "shell-chrome")),
    allow(dead_code)
)]
pub(crate) fn select_terminal_word(panel_id: &str, x: i32, y: i32) -> bool {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        *LAST_DOUBLE_CLICK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((Instant::now(), (x, y)));
        select_terminal_unit(panel_id, x, y, false)
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    {
        let _ = (panel_id, x, y);
        false
    }
}

/// Selects the row under a third click, which Windows reports as a plain press.
#[cfg_attr(
    not(all(feature = "terminal-runtime", feature = "shell-chrome")),
    allow(dead_code)
)]
pub(crate) fn select_terminal_row_on_triple_click(panel_id: &str, x: i32, y: i32) -> bool {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
        let last = LAST_DOUBLE_CLICK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        let window = Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }));
        last.is_some_and(|(at, (last_x, last_y))| {
            at.elapsed() <= window && (x - last_x).abs() <= px(4) && (y - last_y).abs() <= px(4)
        }) && select_terminal_unit(panel_id, x, y, true)
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    {
        let _ = (panel_id, x, y);
        false
    }
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn select_terminal_unit(panel_id: &str, x: i32, y: i32, whole_line: bool) -> bool {
    use lingxia_terminal::TerminalSelectionUnit::{Line, Word};

    let unit = if whole_line { Line } else { Word };
    let selected =
        super::terminal_grid::begin_selection_at(panel_id, x, y, Some(unit), false, false);
    invalidate_panel(panel_id);
    selected
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn copy_on_select(panel_id: &str) {
    if lingxia_terminal_config::runtime::current_config()
        .selection
        .copy_on_select
        && active_session_id(panel_id).is_some_and(super::terminal_grid::has_selection)
    {
        copy_panel_screen_to_clipboard(panel_id);
    }
}

pub(crate) fn end_terminal_selection(panel_id: &str) -> bool {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        let ended = super::terminal_grid::end_selection(panel_id);
        if ended {
            copy_on_select(panel_id);
            invalidate_panel(panel_id);
        }
        ended
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    {
        let _ = panel_id;
        false
    }
}

/// Whether the panel is currently expanded to the full content area, or
/// `None` when no terminal panel owns `panel_id`.
#[cfg_attr(not(feature = "terminal-runtime"), allow(dead_code))]
pub(super) fn terminal_panel_maximized(panel_id: &str) -> Option<bool> {
    #[cfg(feature = "terminal-runtime")]
    {
        windows_terminal_panels()
            .get(panel_id)
            .map(|panel| panel.maximized)
    }
    #[cfg(not(feature = "terminal-runtime"))]
    {
        let _ = panel_id;
        None
    }
}

/// Toggles the panel between its dock height and the full content area.
pub(super) fn toggle_terminal_panel_maximized(panel_id: &str) {
    #[cfg(feature = "terminal-runtime")]
    {
        let next = {
            let panels = windows_terminal_panels();
            let Some(panel) = panels.get(panel_id) else {
                return;
            };
            !panel.maximized
        };
        set_terminal_panel_maximized_by_user(panel_id, next);
    }
    #[cfg(not(feature = "terminal-runtime"))]
    let _ = panel_id;
}

/// The user's own choice, from the chrome toggle or an automation driver. It
/// overrides the current state outright and survives a repeated layout
/// projection; only the layout moving the panel between roles replaces it.
#[cfg_attr(not(feature = "terminal-runtime"), allow(dead_code))]
pub(super) fn set_terminal_panel_maximized_by_user(panel_id: &str, maximized: bool) {
    #[cfg(feature = "terminal-runtime")]
    {
        {
            let mut panels = windows_terminal_panels();
            let Some(panel) = panels.get_mut(panel_id) else {
                return;
            };
            panel.maximized = maximized;
        }
        lingxia_windows_contract::set_host_panel_maximized(panel_id, maximized);
    }
    #[cfg(not(feature = "terminal-runtime"))]
    let _ = (panel_id, maximized);
}

#[cfg(feature = "terminal-runtime")]
pub(super) fn set_terminal_panel_presentation(panel_id: &str, is_main: bool) {
    if let Some(panel) = windows_terminal_panels().get_mut(panel_id) {
        panel.presentation_main = is_main;
    }
}

#[cfg(feature = "terminal-runtime")]
pub(super) fn terminal_panel_is_main(panel_id: &str) -> bool {
    windows_terminal_panels()
        .get(panel_id)
        .is_some_and(|panel| panel.presentation_main)
}

/// Applies the shared layout projection without treating it as a user toggle.
///
/// A layout sync runs for ordinary reasons — opening a tab renames the active
/// tab, which syncs the shell — so repeating the projection the panel already
/// has must leave the user's own toggle alone. A *changed* projection is the
/// layout moving the panel between roles, and that wins.
pub(super) fn set_terminal_panel_maximized(panel_id: &str, maximized: bool) {
    #[cfg(feature = "terminal-runtime")]
    {
        let maximized = {
            let mut panels = windows_terminal_panels();
            let Some(panel) = panels.get_mut(panel_id) else {
                return;
            };
            let unchanged = panel.projected_maximized == Some(maximized);
            panel.projected_maximized = Some(maximized);
            if !unchanged {
                panel.maximized = maximized;
            }
            panel.maximized
        };
        // Showing an existing panel recreates its host entry with the default
        // docked state. Reapply the projection even when the terminal registry
        // already held the requested value.
        lingxia_windows_contract::set_host_panel_maximized(panel_id, maximized);
    }
    #[cfg(not(feature = "terminal-runtime"))]
    let _ = (panel_id, maximized);
}

/// Starts an inline rename of `tab_id`'s title (shell EDIT helper over the
/// painted title rect). Committing a non-empty text sets the tab's custom
/// title; committing an empty text reverts to the automatic title.
pub(super) fn begin_terminal_tab_rename(panel_id: &str, tab_id: u64) {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        let current = {
            let panels = windows_terminal_panels();
            let Some(title) = panels.get(panel_id).and_then(|panel| {
                panel
                    .tabs
                    .iter()
                    .find(|tab| tab.id == tab_id)
                    .map(|tab| tab.display_title())
            }) else {
                return;
            };
            title
        };
        let panel_key = panel_id.to_string();
        super::terminal_grid::begin_tab_rename(
            panel_id,
            tab_id,
            &current,
            Arc::new(move |text: String| {
                set_terminal_tab_custom_title(&panel_key, tab_id, &text);
            }),
        );
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    let _ = (panel_id, tab_id);
}

/// Shows the terminal context menu at the given screen point in response to
/// a right-click on the panel. The right-clicked pane is focused first so
/// the menu's pane actions (split / close) target it.
pub(super) fn show_terminal_context_menu(
    owner_appid: &str,
    panel_id: &str,
    screen_x: i32,
    screen_y: i32,
) {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        let Some(window) = super::runtime::owner_window_handle(owner_appid) else {
            return;
        };
        // Focus the pane under the cursor (the screen point maps to client
        // coordinates via the host window) so split/close act on it.
        if let Some((cx, cy)) =
            super::runtime::screen_to_panel_client(owner_appid, screen_x, screen_y)
        {
            focus_pane_at(panel_id, cx, cy);
        }
        let panel_key = panel_id.to_string();
        let multi_pane = pane_count(panel_id) > 1;
        use lingxia::terminal::TerminalAction as Action;
        use lingxia_logic::I18nKey;
        use lingxia_logic::i18n::t;
        // Item order mirrors the macOS surface context menu.
        let separator = || (String::new(), MenuChoice::None);
        let action = |label: I18nKey, action: Action| {
            let keys = lingxia::terminal::shortcut_keys(action);
            let keys = keys.map(|keys| format!("\t{keys}")).unwrap_or_default();
            (t(label) + &keys, MenuChoice::Action(action))
        };
        let mut items = vec![
            (
                t(I18nKey::TerminalCopy) + "\tCtrl+Shift+C",
                MenuChoice::Copy,
            ),
            (
                t(I18nKey::TerminalPaste) + "\tCtrl+Shift+V",
                MenuChoice::Paste,
            ),
            action(I18nKey::TerminalCopyOutput, Action::CopyCommandOutput),
            action(I18nKey::TerminalSelectAll, Action::SelectAll),
            action(I18nKey::TerminalSearch, Action::Find),
            separator(),
            action(I18nKey::TerminalSplitRight, Action::SplitRight),
            (
                t(I18nKey::TerminalSplitLeft),
                MenuChoice::Split(SplitDir::Left),
            ),
            action(I18nKey::TerminalSplitDown, Action::SplitDown),
            (t(I18nKey::TerminalSplitUp), MenuChoice::Split(SplitDir::Up)),
            separator(),
            action(I18nKey::TerminalNewTab, Action::NewTab),
            (t(I18nKey::TerminalNewTabWith), MenuChoice::PickShell),
        ];
        if multi_pane {
            let zoom = if is_pane_zoomed(panel_id) {
                I18nKey::TerminalShowAllPanes
            } else {
                I18nKey::TerminalZoomPane
            };
            items.push(action(zoom, Action::ZoomPane));
            items.push(action(I18nKey::TerminalClosePane, Action::ClosePane));
        }
        items.extend([
            (t(I18nKey::TerminalChangeTitle), MenuChoice::Rename),
            action(I18nKey::TerminalClear, Action::Clear),
            action(I18nKey::TerminalReset, Action::Reset),
            action(I18nKey::TerminalRestart, Action::RestartShell),
            (t(I18nKey::TerminalReadOnly), MenuChoice::ReadOnly),
        ]);
        let can_copy = active_session_id(panel_id).is_some_and(super::terminal_grid::has_selection);
        let read_only = is_panel_read_only(panel_id);
        let entries = items
            .iter()
            .map(|(label, choice)| super::context_menu::ContextMenuEntry {
                separator: label.is_empty(),
                label: label.clone(),
                enabled: can_copy || !matches!(choice, MenuChoice::Copy),
                checked: read_only && matches!(choice, MenuChoice::ReadOnly),
                icon: None,
                icon_svg: None,
            })
            .collect();
        let choices: Vec<MenuChoice> = items.into_iter().map(|(_, choice)| choice).collect();
        super::context_menu::show_context_menu_entries(
            window,
            (screen_x, screen_y),
            entries,
            Arc::new(move |index| {
                if let Some(&choice) = choices.get(index) {
                    handle_context_menu_choice(&panel_key, choice);
                }
            }),
        );
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    let _ = (owner_appid, panel_id, screen_x, screen_y);
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
#[derive(Clone, Copy)]
enum MenuChoice {
    None,
    Copy,
    Paste,
    Split(SplitDir),
    Rename,
    ReadOnly,
    PickShell,
    Action(lingxia::terminal::TerminalAction),
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn handle_context_menu_choice(panel_id: &str, choice: MenuChoice) {
    match choice {
        MenuChoice::None => {}
        MenuChoice::Copy => copy_panel_screen_to_clipboard(panel_id),
        MenuChoice::Paste => paste_clipboard_into_panel(panel_id),
        MenuChoice::Split(dir) => {
            split_focused_pane(panel_id, dir);
        }
        MenuChoice::Rename => begin_focused_tab_rename(panel_id),
        MenuChoice::ReadOnly => toggle_read_only(panel_id),
        MenuChoice::PickShell => show_shell_menu(panel_id),
        MenuChoice::Action(action) => perform_terminal_action(panel_id, action),
    }
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn is_pane_zoomed(panel_id: &str) -> bool {
    windows_terminal_panels()
        .get(panel_id)
        .and_then(|panel| panel.active_tab())
        .is_some_and(|tab| tab.zoomed_pane().is_some())
}

/// Gives the focused pane its tab's whole space, or puts the panes back side by side.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn toggle_pane_zoom(panel_id: &str) {
    if let Some(tab) = windows_terminal_panels()
        .get_mut(panel_id)
        .and_then(|panel| panel.active_tab_mut())
    {
        tab.zoomed = !tab.zoomed && tab.sessions().len() > 1;
    }
    invalidate_panel(panel_id);
}

/// Whether the panel currently drops keyboard input (read-only).
#[cfg(feature = "terminal-runtime")]
fn is_panel_read_only(panel_id: &str) -> bool {
    windows_terminal_panels()
        .get(panel_id)
        .map(|panel| panel.read_only)
        .unwrap_or(false)
}

/// Toggles the panel's read-only state (the menu's "Terminal Read-only").
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn toggle_read_only(panel_id: &str) {
    let mut panels = windows_terminal_panels();
    if let Some(panel) = panels.get_mut(panel_id) {
        panel.read_only = !panel.read_only;
    }
}

/// Begins an inline rename of the active tab.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn begin_focused_tab_rename(panel_id: &str) {
    let tab_id = {
        let panels = windows_terminal_panels();
        panels
            .get(panel_id)
            .and_then(|panel| panel.active_tab())
            .map(|tab| tab.id)
    };
    if let Some(tab_id) = tab_id {
        begin_terminal_tab_rename(panel_id, tab_id);
    }
}

/// Replaces leaf `target` with `replacement` everywhere in the tree,
/// keeping the pane layout (used by Restart Shell).
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn replace_leaf(node: PaneNode, target: u64, replacement: u64) -> PaneNode {
    match node {
        PaneNode::Leaf(id) => PaneNode::Leaf(if id == target { replacement } else { id }),
        PaneNode::Split {
            orient,
            ratio,
            first,
            second,
        } => PaneNode::Split {
            orient,
            ratio,
            first: Box::new(replace_leaf(*first, target, replacement)),
            second: Box::new(replace_leaf(*second, target, replacement)),
        },
    }
}

/// Restarts a pane's PTY session in place: the old session is
/// closed and a fresh one takes its leaf, keeping the pane layout.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn restart_pane(panel_id: &str, old: u64) {
    let shell = lingxia::terminal::session_shell(old);
    let fresh = create_panel_session(panel_id, Some(old), shell);
    if fresh == 0 {
        log::warn!("failed to create replacement session restarting pane in {panel_id}");
        return;
    }
    let replaced = {
        let mut panels = windows_terminal_panels();
        match panels.get_mut(panel_id).and_then(|panel| {
            panel
                .tabs
                .iter_mut()
                .find(|tab| tab.sessions().contains(&old))
        }) {
            Some(tab) => {
                let root = std::mem::replace(&mut tab.root, PaneNode::Leaf(0));
                tab.root = replace_leaf(root, old, fresh);
                if tab.focused == old {
                    tab.focused = fresh;
                }
                true
            }
            None => false,
        }
    };
    if replaced {
        new_sessions().remove(&old);
        super::terminal_grid::clear_session(old);
        lingxia::terminal::close_session(old);
        publish_tab_strip(panel_id);
        publish_active_snapshot(panel_id);
    } else {
        lingxia::terminal::close_session(fresh);
    }
}

/// Copies the focused pane's selected cells to the clipboard.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn copy_panel_screen_to_clipboard(panel_id: &str) {
    let Some(session_id) = active_session_id(panel_id) else {
        return;
    };
    let Some(text) = super::terminal_grid::selected_text(session_id) else {
        return;
    };
    super::clipboard::set_clipboard_text(&text);
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn clear_panel_selection(panel_id: &str, session_id: u64) {
    super::terminal_grid::clear_selection(session_id);
    invalidate_panel(panel_id);
}

/// Pastes the clipboard text into the panel's focused session (the context
/// menu's Paste). An application that asked for bracketed paste gets it; for
/// one that did not, text that would run by itself is confirmed first.
#[cfg_attr(
    not(all(feature = "terminal-runtime", feature = "shell-chrome")),
    allow(dead_code)
)]
pub(super) fn paste_clipboard_into_panel(panel_id: &str) {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        if is_panel_read_only(panel_id) {
            return;
        }
        let Some(session_id) = active_session_id(panel_id) else {
            return;
        };
        if let Some(text) = super::clipboard::clipboard_text() {
            paste_after_asking(panel_id, session_id, text);
        }
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    let _ = panel_id;
}

/// Pastes what was dropped on a pane there.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(super) fn insert_dropped(panel_id: &str, point: (i32, i32), text: impl FnOnce(u64) -> String) {
    if is_panel_read_only(panel_id) {
        return;
    }
    focus_pane_at(panel_id, point.0, point.1);
    crate::window_host::focus_host_panel(panel_id);
    crate::window_host::focus_active_host_window();
    if let Some(session_id) = active_session_id(panel_id) {
        paste_after_asking(panel_id, session_id, text(session_id));
    }
}

/// Asks first if the text would run by itself.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn paste_after_asking(panel_id: &str, session_id: u64, text: String) {
    if lingxia_terminal::terminal_bracketed_paste(session_id)
        || !lingxia_terminal::classify_paste(&text).is_dangerous()
    {
        paste_text(panel_id, session_id, &text);
        return;
    }
    let Some(hwnd) = super::terminal_grid::panel_window(panel_id) else {
        return;
    };
    let panel_id = panel_id.to_string();
    // Posted: the dialog runs its own message loop, which must not nest in the key handler.
    lingxia_windows_contract::post_to_window_thread(
        hwnd,
        Box::new(move || {
            if confirm_paste(hwnd, &text) && !is_panel_read_only(&panel_id) {
                paste_text(&panel_id, session_id, &text);
            }
        }),
    );
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn paste_text(panel_id: &str, session_id: u64, text: &str) {
    // Read again here: the application may have changed the mode while the user was asked.
    let bracketed = lingxia_terminal::terminal_bracketed_paste(session_id);
    let payload = lingxia_terminal::paste_payload(text, bracketed);
    if lingxia_terminal::terminal_write(session_id, &payload) {
        clear_panel_selection(panel_id, session_id);
    } else {
        tell_paste_failed(panel_id);
    }
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn tell_paste_failed(panel_id: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW};
    use windows::core::HSTRING;

    let Some(hwnd) = super::terminal_grid::panel_window(panel_id) else {
        return;
    };
    // Posted: the dialog runs its own message loop, which must not nest in the key handler.
    lingxia_windows_contract::post_to_window_thread(
        hwnd,
        Box::new(move || {
            use lingxia_logic::I18nKey;
            use lingxia_logic::i18n::t;
            unsafe {
                MessageBoxW(
                    Some(windows::Win32::Foundation::HWND(hwnd as *mut _)),
                    &HSTRING::from(t(I18nKey::TerminalPasteFailed)),
                    &HSTRING::from(t(I18nKey::TerminalPaste)),
                    MB_OK | MB_ICONWARNING,
                );
            }
        }),
    );
}

/// Asks before pasting text the shell would run by itself. Runs on `hwnd`'s UI thread.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn confirm_paste(hwnd: isize, text: &str) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        IDOK, MB_DEFBUTTON2, MB_ICONWARNING, MB_OKCANCEL, MessageBoxW,
    };
    use windows::core::HSTRING;

    const PREVIEW_CHARS: usize = 400;
    // Control characters are drawn: an escape may be the only reason for asking.
    let mut preview: String = text
        .chars()
        .take(PREVIEW_CHARS)
        .map(|ch| match ch {
            '\t' | '\r' | '\n' => ch,
            '\0'..='\x1f' => char::from_u32(0x2400 + ch as u32).unwrap_or('\u{fffd}'),
            '\x7f' => '\u{2421}',
            _ if ch.is_control() => '\u{fffd}',
            _ => ch,
        })
        .collect();
    if text.chars().count() > PREVIEW_CHARS {
        preview.push('…');
    }
    let message = lingxia_logic::i18n::t(lingxia_logic::I18nKey::TerminalPasteConfirm)
        .replace("{text}", &preview);
    let title = lingxia_logic::i18n::t(lingxia_logic::I18nKey::TerminalPaste);
    unsafe {
        MessageBoxW(
            Some(windows::Win32::Foundation::HWND(hwnd as *mut _)),
            &HSTRING::from(message),
            &HSTRING::from(title),
            MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2,
        ) == IDOK
    }
}

/// Closes panes, after asking if that would end a running program.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn ask_to_close(panel_id: &str, sessions: Vec<u64>) {
    let programs = running_programs(&sessions);
    let hwnd = super::terminal_grid::panel_window(panel_id);
    let panel_id = panel_id.to_string();
    ask_to_close_running(programs, hwnd, move || {
        close_terminal_tab_by_sessions(&panel_id, &sessions);
    });
}

/// Runs `close`, which ends every session of the terminals among `surfaces`, after asking if that
/// would end a running program.
pub(super) fn ask_to_close_surfaces(surfaces: &[String], close: impl FnOnce() + Send + 'static) {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        let programs = running_programs(&sessions_of(|panel_id| {
            surfaces.iter().any(|surface| surface == panel_id)
        }));
        ask_to_close_running(programs, None, close);
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    {
        let _ = surfaces;
        close();
    }
}

/// Whether quitting would end a running program. If so the user is asked, and `quit` runs if
/// they agree.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(crate) fn ask_to_quit(hwnd: Option<isize>, quit: impl FnOnce() + Send + 'static) -> bool {
    let programs = running_programs(&sessions_of(|_| true));
    let hwnd = hwnd.or_else(crate::window_host::primary_host_window_handle);
    match hwnd {
        Some(hwnd) if !programs.is_empty() => {
            ask(programs, hwnd, Ending::Quit, quit);
            true
        }
        _ => false,
    }
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn sessions_of(wanted: impl Fn(&str) -> bool) -> Vec<u64> {
    windows_terminal_panels()
        .iter()
        .filter(|(panel_id, _)| wanted(panel_id))
        .flat_map(|(_, panel)| panel.tabs.iter().flat_map(|tab| tab.sessions()))
        .collect()
}

/// The names of the programs, or nothing if none runs.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn running_programs(sessions: &[u64]) -> String {
    let programs: std::collections::BTreeSet<String> = sessions
        .iter()
        .filter_map(|&session| lingxia_terminal::terminal_running_program(session))
        .collect();
    programs.into_iter().collect::<Vec<_>>().join(", ")
}

/// Runs `close` at once if nothing runs, else if the user agrees.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn ask_to_close_running(
    programs: String,
    hwnd: Option<isize>,
    close: impl FnOnce() + Send + 'static,
) {
    ask_if_running(programs, hwnd, Ending::Close, close);
}

/// Starts the focused pane's shell again, after asking if that would end a running program.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn ask_to_restart(panel_id: &str) {
    let Some(session) = active_session_id(panel_id) else {
        return;
    };
    let hwnd = super::terminal_grid::panel_window(panel_id);
    let panel_id = panel_id.to_string();
    ask_if_running(
        running_programs(&[session]),
        hwnd,
        Ending::Restart,
        move || restart_pane(&panel_id, session),
    );
}

/// What ends the programs.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
#[derive(Clone, Copy)]
enum Ending {
    Close,
    Quit,
    Restart,
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn ask_if_running(
    programs: String,
    hwnd: Option<isize>,
    ending: Ending,
    end: impl FnOnce() + Send + 'static,
) {
    match hwnd.or_else(crate::window_host::primary_host_window_handle) {
        Some(hwnd) if !programs.is_empty() => ask(programs, hwnd, ending, end),
        _ => end(),
    }
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn ask(programs: String, hwnd: isize, ending: Ending, end: impl FnOnce() + Send + 'static) {
    /// A second click on the close button must not bring a second question.
    static ASKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    if ASKING.swap(true, Ordering::AcqRel) {
        return;
    }
    // Posted: the dialog runs its own message loop, which must not nest in the click handler.
    let posted = lingxia_windows_contract::post_to_window_thread(
        hwnd,
        Box::new(move || {
            let agreed = confirm_end(hwnd, &programs, ending);
            ASKING.store(false, Ordering::Release);
            if agreed {
                end();
            }
        }),
    );
    if !posted {
        ASKING.store(false, Ordering::Release);
    }
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn confirm_end(hwnd: isize, programs: &str, ending: Ending) -> bool {
    use lingxia_logic::I18nKey;
    use windows::Win32::UI::WindowsAndMessaging::{
        IDOK, MB_ICONWARNING, MB_OKCANCEL, MB_SETFOREGROUND, MessageBoxW,
    };
    use windows::core::HSTRING;

    let (title, message) = match ending {
        Ending::Close => (
            I18nKey::TerminalCloseRunningTitle,
            I18nKey::TerminalCloseRunning,
        ),
        Ending::Quit => (
            I18nKey::TerminalQuitRunningTitle,
            I18nKey::TerminalQuitRunning,
        ),
        Ending::Restart => (
            I18nKey::TerminalRestartRunningTitle,
            I18nKey::TerminalRestartRunning,
        ),
    };
    let message = lingxia_logic::i18n::t(message).replace("{program}", programs);
    let title = lingxia_logic::i18n::t(title);
    unsafe {
        MessageBoxW(
            Some(windows::Win32::Foundation::HWND(hwnd as *mut _)),
            &HSTRING::from(message),
            &HSTRING::from(title),
            // The app may be quit from the tray, with its window hidden.
            MB_OKCANCEL | MB_ICONWARNING | MB_SETFOREGROUND,
        ) == IDOK
    }
}

/// Rename commit: a non-empty text becomes the tab's custom title; empty
/// reverts to the automatic (session-reported) title. Only reachable from
/// the inline rename editor, which needs the shell chrome.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn set_terminal_tab_custom_title(panel_id: &str, tab_id: u64, text: &str) {
    {
        let mut panels = windows_terminal_panels();
        let Some(tab) = panels
            .get_mut(panel_id)
            .and_then(|panel| panel.tabs.iter_mut().find(|tab| tab.id == tab_id))
        else {
            return;
        };
        let trimmed = text.trim();
        tab.custom_title = (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    publish_tab_strip(panel_id);
}

// ---- Session lifecycle ----

/// Creates a PTY session sized to the panel's current grid. When
/// `inherit_from` names a live session, its current directory becomes the
/// new shell's initial directory.
#[cfg(feature = "terminal-runtime")]
fn create_panel_session(panel_id: &str, inherit_from: Option<u64>, shell: Option<String>) -> u64 {
    let cwd = inherit_from.and_then(lingxia_terminal::terminal_current_directory);
    open_panel_session(
        panel_id,
        lingxia::terminal::Opening {
            cwd,
            shell,
            restored: None,
        },
    )
}

#[cfg(feature = "terminal-runtime")]
fn open_panel_session(panel_id: &str, opening: lingxia::terminal::Opening) -> u64 {
    #[cfg(feature = "shell-chrome")]
    let (cols, rows) = super::terminal_grid::desired_panel_grid_size(panel_id).unwrap_or((100, 24));
    #[cfg(not(feature = "shell-chrome"))]
    let (cols, rows) = (100, 24);
    ensure_configuration_loaded();
    let session_id = lingxia::terminal::open_session(panel_id, cols, rows, opening);
    if session_id != 0 {
        new_sessions().insert(session_id, NewSession::Started(Instant::now()));
    }
    session_id
}

/// A shell that ends sooner than this did not work.
#[cfg(feature = "terminal-runtime")]
const FAILED_START: Duration = Duration::from_secs(1);

#[cfg(feature = "terminal-runtime")]
enum NewSession {
    Started(Instant),
    /// It ended at once. The pane stays, to show what it said, until a key is pressed.
    Failed,
}

#[cfg(feature = "terminal-runtime")]
fn new_sessions() -> std::sync::MutexGuard<'static, HashMap<u64, NewSession>> {
    static NEW: std::sync::LazyLock<Mutex<HashMap<u64, NewSession>>> =
        std::sync::LazyLock::new(Mutex::default);
    NEW.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whether the pane of a session that ended stays open.
#[cfg(feature = "terminal-runtime")]
fn is_kept_after_exit(session_id: u64) -> bool {
    let mut sessions = new_sessions();
    match sessions.get(&session_id) {
        Some(NewSession::Failed) => true,
        Some(NewSession::Started(started)) if started.elapsed() < FAILED_START => {
            sessions.insert(session_id, NewSession::Failed);
            true
        }
        Some(NewSession::Started(_)) => {
            sessions.remove(&session_id);
            false
        }
        None => false,
    }
}

/// Lets a pane kept after its session failed close. Returns whether it was one.
#[cfg(feature = "terminal-runtime")]
fn dismiss_failed_session(session_id: u64) -> bool {
    let mut sessions = new_sessions();
    let failed = matches!(sessions.get(&session_id), Some(NewSession::Failed));
    if failed {
        sessions.remove(&session_id);
    }
    failed
}

/// Load `terminal.json` once and apply the configuration in effect. Later
/// changes arrive through the settings API and bump the shared generation.
#[cfg(feature = "terminal-runtime")]
pub(super) fn ensure_configuration_loaded() {
    // Held across the load: a second session must not spawn before the ConPTY runtime is
    // selected. Not latched until the app's data directory exists.
    static LOADED: Mutex<bool> = Mutex::new(false);
    let mut loaded = LOADED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if *loaded {
        return;
    }
    lingxia::terminal::set_installed_fonts(crate::terminal_fonts::installed_fonts());
    *loaded = lingxia::terminal::load_for_app(system_prefers_dark()).is_some();
}

/// The product's light/dark scheme, as the shell chrome already reads it.
#[cfg(feature = "terminal-runtime")]
fn system_prefers_dark() -> bool {
    super::theme::chrome_is_dark()
}

#[cfg(feature = "terminal-runtime")]
fn open_windows_terminal_session_panel(
    panel_id: &str,
    title: &str,
    position: WindowsPanelPosition,
) -> Result<(), String> {
    shutdown_windows_terminal_panel_state(panel_id);
    ensure_configuration_loaded();
    let (tabs, active) = restored_tabs(panel_id).unwrap_or_else(|| {
        let session_id = create_panel_session(panel_id, None, None);
        (vec![TerminalTab::new(session_id)], 0)
    });
    let session_id = tabs[active].focused;
    if session_id == 0 {
        return lingxia_windows_contract::show_interactive_host_panel(
            panel_id,
            title,
            "Terminal failed to start",
            position,
        )
        .map_err(|err| err.to_string());
    }

    let initial_snapshot = lingxia_terminal::terminal_snapshot_data(session_id);
    let initial_body = initial_snapshot
        .as_ref()
        .map(windows_terminal_snapshot_body)
        .filter(|body| !body.trim().is_empty())
        .unwrap_or_else(|| "Terminal session started".to_string());

    #[cfg(feature = "shell-chrome")]
    super::terminal_gpu::activate_panel(panel_id);
    if let Err(err) = lingxia_windows_contract::show_interactive_host_panel(
        panel_id,
        title,
        &initial_body,
        position,
    ) {
        #[cfg(feature = "shell-chrome")]
        super::terminal_gpu::drop_panel(panel_id);
        for session_id in tabs.iter().flat_map(TerminalTab::sessions) {
            lingxia::terminal::close_session(session_id);
        }
        return Err(err.to_string());
    }

    // The webview layer forwards structured key events; terminal escape-
    // sequence knowledge lives in lingxia-terminal's encoder. Input always
    // routes to the active tab's FOCUSED pane session at event time.
    let input_panel_key = panel_id.to_string();
    let swallow_char = AtomicBool::new(false);
    lingxia_windows_contract::set_host_panel_input_handler(
        panel_id,
        Arc::new(move |event: WindowsHostPanelKeyEvent| {
            // TranslateMessage posts WM_CHAR before WM_KEYDOWN is dispatched, so what a key that
            // was dealt with typed still arrives.
            if event.vk != 0 && !event.release {
                swallow_char.store(false, Ordering::Relaxed);
            } else if event.character.is_some() && swallow_char.load(Ordering::Relaxed) {
                return true;
            }
            let taken = |taken: bool| {
                if taken {
                    swallow_char.store(true, Ordering::Relaxed);
                }
                taken
            };
            #[cfg(feature = "shell-chrome")]
            if event.vk != 0 && !event.release && !alt_gr_types(event.vk) {
                let action = lingxia::terminal::shortcut(
                    event.vk,
                    event.base,
                    event.meta,
                    event.ctrl,
                    event.alt,
                    event.shift,
                );
                if let Some(action) = action {
                    if !event.repeat || action.repeats() {
                        perform_terminal_action(&input_panel_key, action);
                    }
                    return taken(true);
                }
            }
            #[cfg(feature = "shell-chrome")]
            if event.ctrl && event.shift && event.vk == 0x43 && !event.release {
                copy_panel_screen_to_clipboard(&input_panel_key);
                return taken(true);
            }
            #[cfg(feature = "shell-chrome")]
            if !event.release && press_in_copy_mode(&input_panel_key, &event) {
                // What a character key types comes after it, and is what the mode goes by.
                taken(event.vk != 0 && (event.ctrl || names_copy_mode_key(event.vk)));
                return true;
            }
            if is_panel_read_only(&input_panel_key) {
                return false;
            }
            #[cfg(feature = "shell-chrome")]
            if event.ctrl && event.shift && event.vk == 0x56 && !event.release {
                paste_clipboard_into_panel(&input_panel_key);
                return taken(true);
            }
            let Some(session_id) = active_session_id(&input_panel_key) else {
                return false;
            };
            let modifier = matches!(event.vk, 0x10..=0x12 | 0x5b | 0x5c | 0xa0..=0xa5);
            if event.vk != 0 && !event.release && !modifier && dismiss_failed_session(session_id) {
                return taken(true);
            }
            let mut key = lingxia_terminal::TerminalKeyEvent {
                vk: event.vk,
                ctrl: event.ctrl,
                shift: event.shift,
                alt: event.alt,
                character: event.character,
                ..Default::default()
            };
            let exact = lingxia_terminal::terminal_keyboard_flags(session_id) != 0;
            // AltGr is Control with Alt, and types.
            let alt_gr = event.ctrl && event.alt && (event.vk == 0 || chord_types(event.vk));
            if exact {
                key.super_key = event.meta;
                key.kind = if event.release {
                    lingxia_terminal::TerminalKeyKind::Release
                } else if event.repeat {
                    lingxia_terminal::TerminalKeyKind::Repeat
                } else {
                    lingxia_terminal::TerminalKeyKind::Press
                };
                key.base = event.base;
                key.us = us_character(event.vk);
                // A chord may type nothing, or a control character that several keys share.
                let chord = (event.ctrl || event.alt || event.meta) && !alt_gr;
                let typed = event.character.is_none() && event.base.is_some();
                if typed && (chord || event.release) {
                    key.character = event.base;
                } else if event.base.is_some_and(char::is_control) && event.character.is_some() {
                    // Such as Shift+Enter; Control turns Enter into another character.
                    key.character = event.base;
                }
            } else if event.release {
                return false;
            } else if event.ctrl
                && event.alt
                && !alt_gr
                && let Some(base @ ('a'..='z' | '[' | '\\' | ']')) = event.base
            {
                // Windows types nothing for these.
                key.character = Some(char::from(base as u8 & 0x1f));
                key.ctrl = false;
            }
            let encoded = lingxia_terminal::terminal_encode_key(session_id, key);
            if exact && encoded.is_some() && event.vk != 0 && !event.release {
                swallow_char.store(true, Ordering::Relaxed);
            }
            match encoded {
                Some(input) => {
                    if lingxia_terminal::terminal_write(session_id, &input) {
                        #[cfg(feature = "shell-chrome")]
                        clear_panel_selection(&input_panel_key, session_id);
                    }
                    true
                }
                None => false,
            }
        }),
    );

    let stop = Arc::new(AtomicBool::new(false));
    let panel_key = panel_id.to_string();
    windows_terminal_panels().insert(
        panel_key.clone(),
        WindowsTerminalPanel {
            tabs,
            active,
            maximized: false,
            projected_maximized: None,
            presentation_main: false,
            read_only: false,
            stop: Arc::clone(&stop),
            published_tabs: Vec::new(),
        },
    );
    publish_tab_strip(&panel_key);
    // The plain-text body wants the snapshot it was handed; the grid store
    // asks the engine for a frame either way.
    #[cfg(not(feature = "shell-chrome"))]
    if let Some(snapshot) = initial_snapshot {
        publish_windows_terminal_snapshot(&panel_key, session_id, snapshot);
    }
    #[cfg(feature = "shell-chrome")]
    let _ = initial_snapshot;
    publish_active_snapshot(&panel_key);

    thread::spawn(move || run_terminal_panel_poll_loop(&panel_key, &stop));
    Ok(())
}

/// Whether the key is typed with AltGr, which Windows reports as Control with Alt, and stands for a
/// character: `]` on a German 9. That is no shortcut, as it is with the left Alt.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn alt_gr_types(vk: u32) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_RMENU};
    let down = |key: u16| unsafe { GetKeyState(i32::from(key)) < 0 };
    down(VK_RMENU.0) && down(VK_CONTROL.0) && chord_types(vk)
}

/// Opens the tabs the panel had when the app quit.
#[cfg(feature = "terminal-runtime")]
fn restored_tabs(panel_id: &str) -> Option<(Vec<TerminalTab>, usize)> {
    use lingxia::terminal::Node;

    /// Opens the panes. One that fails leaves its place to its sibling.
    fn open(panel_id: &str, node: &Node, opened: &mut HashMap<u64, u64>) -> Option<PaneNode> {
        match node {
            Node::Pane { pane } => {
                let opening = lingxia::terminal::Opening {
                    restored: Some(*pane),
                    ..Default::default()
                };
                let session_id = open_panel_session(panel_id, opening);
                opened.insert(*pane, session_id);
                (session_id != 0).then_some(PaneNode::Leaf(session_id))
            }
            Node::Split {
                vertical,
                ratio,
                first,
                second,
            } => {
                let first = open(panel_id, first, opened);
                let second = open(panel_id, second, opened);
                match (first, second) {
                    (Some(first), Some(second)) => Some(PaneNode::Split {
                        orient: if *vertical {
                            PaneOrientation::Cols
                        } else {
                            PaneOrientation::Rows
                        },
                        ratio: (*ratio as f32).clamp(0.05, 0.95),
                        first: Box::new(first),
                        second: Box::new(second),
                    }),
                    (first, second) => first.or(second),
                }
            }
        }
    }

    let layout = lingxia::terminal::restore(panel_id)?;
    let mut tabs = Vec::new();
    let mut active = 0;
    for (index, saved) in layout.tabs.iter().enumerate() {
        let mut opened = HashMap::new();
        let Some(root) = open(panel_id, &saved.root, &mut opened) else {
            continue;
        };
        let mut tab = TerminalTab::new(0);
        tab.root = root;
        tab.custom_title = saved.title.clone();
        let sessions = tab.sessions();
        let focused = opened.get(&saved.focused).copied();
        tab.focused = focused
            .filter(|session| sessions.contains(session))
            .unwrap_or(sessions[0]);
        if index == layout.active {
            active = tabs.len();
        }
        tabs.push(tab);
    }
    (!tabs.is_empty()).then_some((tabs, active))
}

/// Tells which tabs and panes the panel has, for when the app starts again.
#[cfg(feature = "terminal-runtime")]
fn note_layout(panel_id: &str) {
    use lingxia::terminal::{Layout, Node, Tab};

    fn node(from: &PaneNode) -> Node {
        match from {
            PaneNode::Leaf(session_id) => Node::Pane { pane: *session_id },
            PaneNode::Split {
                orient,
                ratio,
                first,
                second,
            } => Node::Split {
                vertical: matches!(orient, PaneOrientation::Cols),
                ratio: f64::from(*ratio),
                first: Box::new(node(first)),
                second: Box::new(node(second)),
            },
        }
    }

    let layout = windows_terminal_panels().get(panel_id).map(|panel| Layout {
        tabs: panel
            .tabs
            .iter()
            .map(|tab| Tab {
                title: tab.custom_title.clone(),
                focused: tab.focused,
                root: node(&tab.root),
            })
            .collect(),
        active: panel.active,
    });
    if let Some(layout) = layout {
        lingxia::terminal::set_layout(panel_id, layout);
    }
}

/// The app is about to quit: keeps the tabs of its terminals.
pub(crate) fn save_for_next_start() {
    #[cfg(feature = "terminal-runtime")]
    {
        let panels: Vec<String> = windows_terminal_panels().keys().cloned().collect();
        for panel_id in panels {
            note_layout(&panel_id);
        }
        lingxia::terminal::quit();
    }
}

/// Whether the key types something with the modifiers now down.
#[cfg(feature = "terminal-runtime")]
fn chord_types(vk: u32) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyboardState, MAPVK_VK_TO_VSC, MapVirtualKeyW, ToUnicode,
    };
    let mut keys = [0u8; 256];
    let mut typed = [0u16; 8];
    unsafe {
        // Without the third flag bit a dead key would change what the next key types.
        GetKeyboardState(&mut keys).is_ok()
            && ToUnicode(
                vk,
                MapVirtualKeyW(vk, MAPVK_VK_TO_VSC),
                Some(&keys),
                &mut typed,
                1 << 2,
            ) != 0
    }
}

/// What the key in the same place types without modifiers on a US keyboard.
#[cfg(feature = "terminal-runtime")]
fn us_character(vk: u32) -> Option<char> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_VSC, MapVirtualKeyW};

    let row = |start: u32, keys: &str, code: u32| {
        code.checked_sub(start)
            .and_then(|index| keys.chars().nth(index as usize))
    };
    let code = unsafe { MapVirtualKeyW(vk, MAPVK_VK_TO_VSC) };
    row(0x02, "1234567890-=", code)
        .or_else(|| row(0x10, "qwertyuiop[]", code))
        .or_else(|| row(0x1e, "asdfghjkl;'`", code))
        .or_else(|| row(0x2b, "\\zxcvbnm,./", code))
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn perform_terminal_action(panel_id: &str, action: lingxia::terminal::TerminalAction) {
    use lingxia::terminal::TerminalAction;

    let focused = active_session_id(panel_id);
    if lingxia::terminal::perform(focused.unwrap_or(0), action) {
        invalidate_panel(panel_id);
        return;
    }
    let go_to_tab = |pick: &dyn Fn(usize, usize) -> usize| {
        let tab = {
            let panels = windows_terminal_panels();
            panels.get(panel_id).and_then(|panel| {
                let index = pick(panel.active, panel.tabs.len());
                panel.tabs.get(index).map(|tab| tab.id)
            })
        };
        if let Some(tab) = tab {
            activate_terminal_tab(panel_id, tab);
        }
    };
    match action {
        TerminalAction::NewTab => open_terminal_tab(panel_id),
        TerminalAction::ClosePane => close_focused_pane(panel_id),
        TerminalAction::NextTab => go_to_tab(&|active, count| (active + 1) % count.max(1)),
        TerminalAction::PreviousTab => {
            go_to_tab(&|active, count| (active + count).saturating_sub(1) % count.max(1))
        }
        TerminalAction::LastTab => go_to_tab(&|_, count| count.saturating_sub(1)),
        TerminalAction::MoveTabLeft => move_active_tab(panel_id, -1),
        TerminalAction::MoveTabRight => move_active_tab(panel_id, 1),
        TerminalAction::SplitRight => {
            split_focused_pane(panel_id, SplitDir::Right);
        }
        TerminalAction::SplitDown => {
            split_focused_pane(panel_id, SplitDir::Down);
        }
        TerminalAction::FocusPaneLeft => focus_pane_beside(panel_id, SplitDir::Left),
        TerminalAction::FocusPaneRight => focus_pane_beside(panel_id, SplitDir::Right),
        TerminalAction::FocusPaneUp => focus_pane_beside(panel_id, SplitDir::Up),
        TerminalAction::FocusPaneDown => focus_pane_beside(panel_id, SplitDir::Down),
        TerminalAction::ResizePaneLeft => resize_focused_pane(panel_id, SplitDir::Left),
        TerminalAction::ResizePaneRight => resize_focused_pane(panel_id, SplitDir::Right),
        TerminalAction::ResizePaneUp => resize_focused_pane(panel_id, SplitDir::Up),
        TerminalAction::ResizePaneDown => resize_focused_pane(panel_id, SplitDir::Down),
        TerminalAction::ZoomPane => toggle_pane_zoom(panel_id),
        TerminalAction::Find => begin_terminal_search(panel_id),
        TerminalAction::CopyCommandOutput => copy_command_output(panel_id),
        TerminalAction::CopyMode => {
            if let Some(session) = focused {
                let view = lingxia_terminal::terminal_toggle_copy_mode(session);
                show_copy_mode(panel_id, session, view);
            }
        }
        TerminalAction::SelectAll => {
            if let Some(session) = focused {
                super::terminal_grid::select_all(session);
                invalidate_panel(panel_id);
            }
        }
        TerminalAction::RestartShell => ask_to_restart(panel_id),
        _ => {
            if let Some(index) = action.tab() {
                go_to_tab(&|_, _| index);
            }
        }
    }
}

/// Keys that do not type what they mean to the copy mode.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn names_copy_mode_key(vk: u32) -> bool {
    matches!(vk, 0x0D | 0x1B | 0x20..=0x28)
}

/// Whether the copy mode is on, and the key is not for the program.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn press_in_copy_mode(panel_id: &str, event: &WindowsHostPanelKeyEvent) -> bool {
    let Some(session) = active_session_id(panel_id) else {
        return false;
    };
    // AltGr is Control with Alt, and types.
    let ctrl = event.ctrl && !event.alt;
    let typed = if event.vk != 0 {
        event.base.filter(|_| ctrl)
    } else {
        event.character
    };
    let view = lingxia_terminal::terminal_copy_mode_key(session, event.vk, typed, ctrl);
    show_copy_mode(panel_id, session, view)
}

/// Returns whether the copy mode was on.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn show_copy_mode(
    panel_id: &str,
    session: u64,
    view: Option<lingxia_terminal::CopyModeView>,
) -> bool {
    use lingxia_terminal::CopyModeLeave;

    let Some(view) = view else {
        return false;
    };
    super::terminal_grid::select_in_copy_mode(session, view.selected);
    if view.leave == Some(CopyModeLeave::Copy)
        && let Some(text) = super::terminal_grid::selected_text(session)
    {
        super::clipboard::set_clipboard_text(&text);
    }
    if view.leave.is_some() {
        super::terminal_grid::clear_selection(session);
    }
    invalidate_panel(panel_id);
    true
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn move_active_tab(panel_id: &str, step: isize) {
    {
        let mut panels = windows_terminal_panels();
        let Some(panel) = panels.get_mut(panel_id) else {
            return;
        };
        let Some(to) = panel
            .active
            .checked_add_signed(step)
            .filter(|to| *to < panel.tabs.len())
        else {
            return;
        };
        panel.tabs.swap(panel.active, to);
        panel.active = to;
    }
    publish_tab_strip(panel_id);
}

/// Goes to the nearest pane on that side, the one with most of its edge along this one.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn focus_pane_beside(panel_id: &str, dir: SplitDir) {
    let Some(body) = super::terminal_grid::panel_body_rect(panel_id) else {
        return;
    };
    let beside = windows_terminal_panels()
        .get(panel_id)
        .and_then(|panel| panel.active_tab())
        .and_then(|tab| pane_beside(&tab.layout(body), tab.focused, dir));
    if let Some(session) = beside {
        focus_pane(panel_id, session);
        invalidate_panel(panel_id);
    }
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn pane_beside(frames: &[(u64, RECT)], from: u64, dir: SplitDir) -> Option<u64> {
    let own = frames.iter().find(|(session, _)| *session == from)?.1;
    frames
        .iter()
        .filter(|(session, _)| *session != from)
        .filter_map(|&(session, other)| {
            let across = own.right.min(other.right) - own.left.max(other.left);
            let along = own.bottom.min(other.bottom) - own.top.max(other.top);
            let (gap, shared) = match dir {
                SplitDir::Left => (own.left - other.right, along),
                SplitDir::Right => (other.left - own.right, along),
                SplitDir::Up => (own.top - other.bottom, across),
                SplitDir::Down => (other.top - own.bottom, across),
            };
            (gap >= 0 && shared > 0).then_some(((gap, -shared), session))
        })
        .min()
        .map(|(_, session)| session)
}

/// Moves the divider nearest around the focused pane towards that side.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn resize_focused_pane(panel_id: &str, dir: SplitDir) {
    if let Some(tab) = windows_terminal_panels()
        .get_mut(panel_id)
        .and_then(|panel| panel.active_tab_mut())
        && tab.zoomed_pane().is_none()
    {
        let focused = tab.focused;
        tab.root.move_divider(focused, dir);
    }
    invalidate_panel(panel_id);
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn copy_command_output(panel_id: &str) {
    let output = active_session_id(panel_id)
        .and_then(|session| lingxia_terminal::terminal_command_output(session, None));
    if let Some(output) = output {
        super::clipboard::set_clipboard_text(&output.replace('\n', "\r\n"));
    }
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn begin_terminal_search(panel_id: &str) {
    let Some(session_id) = active_session_id(panel_id) else {
        return;
    };
    let Some((hwnd, rect)) = super::terminal_grid::search_edit_geometry(panel_id) else {
        return;
    };
    let panel_id = panel_id.to_string();
    lingxia_windows_contract::post_to_window_thread(
        hwnd,
        Box::new(move || {
            let host = windows::Win32::Foundation::HWND(hwnd as *mut _);
            // Bound first: focus changes run other window procedures, which may need the lock.
            let open_here = panel_searches().contains_key(&panel_id);
            if open_here && super::text_input::focus_search_edit(host) {
                return;
            }
            let panel_for_change = panel_id.clone();
            let panel_for_nav = panel_id.clone();
            let panel_for_close = panel_id.clone();
            let opened = super::text_input::begin_search_edit(
                host,
                rect,
                "",
                super::text_input::SearchEditCallbacks {
                    on_change: Arc::new(move |query, options| {
                        change_terminal_search(&panel_for_change, query, options);
                    }),
                    on_navigate: Arc::new(move |delta| {
                        let Some(session_id) = active_session_id(&panel_for_nav) else {
                            return;
                        };
                        if let Some(line) = super::terminal_grid::navigate_search(session_id, delta)
                        {
                            lingxia_terminal::terminal_scroll_to_line(session_id, line);
                            publish_active_snapshot(&panel_for_nav);
                            invalidate_panel(&panel_for_nav);
                        }
                        super::text_input::update_search_status(
                            windows::Win32::Foundation::HWND(hwnd as *mut _),
                            super::terminal_grid::search_status(session_id),
                        );
                    }),
                    on_close: Arc::new(move || {
                        let search = panel_searches().remove(&panel_for_close);
                        if let Some(search) = search {
                            cancel_terminal_search(&panel_for_close, search.session_id);
                        }
                    }),
                },
            );
            if opened {
                panel_searches().insert(
                    panel_id,
                    PanelSearch {
                        hwnd,
                        session_id,
                        query: String::new(),
                        options: Default::default(),
                    },
                );
            }
        }),
    );
}

/// An open search, and the pane its results are drawn in. The search belongs to the panel and
/// follows its focused pane.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
#[derive(Clone)]
struct PanelSearch {
    hwnd: isize,
    session_id: u64,
    query: String,
    options: lingxia_terminal::TerminalSearchOptions,
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn panel_searches() -> std::sync::MutexGuard<'static, HashMap<String, PanelSearch>> {
    static SEARCHES: OnceLock<Mutex<HashMap<String, PanelSearch>>> = OnceLock::new();
    SEARCHES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn change_terminal_search(
    panel_id: &str,
    query: String,
    options: lingxia_terminal::TerminalSearchOptions,
) {
    let session_id = {
        let mut searches = panel_searches();
        let Some(search) = searches.get_mut(panel_id) else {
            return;
        };
        search.query = query.clone();
        search.options = options;
        search.session_id
    };
    perform_terminal_search(panel_id, session_id, query, options);
}

/// The lines found went to other rows, or another screen took their place.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn search_again(panel_id: &str, session_id: u64) {
    let search = panel_searches().get(panel_id).cloned();
    if let Some(search) = search
        && search.session_id == session_id
        && !search.query.is_empty()
    {
        run_terminal_search(panel_id, session_id, search.query, search.options, false);
    }
}

/// Moves an open search to the pane that now has focus.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn follow_terminal_search(panel_id: &str) {
    let Some(session_id) = active_session_id(panel_id) else {
        return;
    };
    let (previous, search) = {
        let mut searches = panel_searches();
        let Some(search) = searches.get_mut(panel_id) else {
            return;
        };
        if search.session_id == session_id {
            return;
        }
        let previous = std::mem::replace(&mut search.session_id, session_id);
        (previous, search.clone())
    };
    cancel_terminal_search(panel_id, previous);
    perform_terminal_search(panel_id, session_id, search.query, search.options);
}

/// Keeps an open search in its corner of the panel. Runs on the UI thread, while painting.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(super) fn place_terminal_search(panel_id: &str) {
    if !panel_searches().contains_key(panel_id) {
        return;
    }
    if let Some((hwnd, rect)) = super::terminal_grid::search_edit_geometry(panel_id) {
        super::text_input::move_search_edit(windows::Win32::Foundation::HWND(hwnd as *mut _), rect);
    }
}

/// Closes the panel's search: its window belongs to the host and would outlive the terminal.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(crate) fn close_terminal_search(panel_id: &str) {
    let Some(hwnd) = panel_searches().get(panel_id).map(|search| search.hwnd) else {
        return;
    };
    let panel_id = panel_id.to_string();
    lingxia_windows_contract::post_to_window_thread(
        hwnd,
        Box::new(move || {
            if panel_searches().contains_key(&panel_id) {
                super::text_input::close_search_edit(
                    windows::Win32::Foundation::HWND(hwnd as *mut _),
                    false,
                );
            }
        }),
    );
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn perform_terminal_search(
    panel_id: &str,
    session_id: u64,
    query: String,
    options: lingxia_terminal::TerminalSearchOptions,
) {
    run_terminal_search(panel_id, session_id, query, options, true);
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn run_terminal_search(
    panel_id: &str,
    session_id: u64,
    query: String,
    options: lingxia_terminal::TerminalSearchOptions,
    reveal: bool,
) {
    let generation = {
        let mut searches = search_generations();
        let generation = searches.get(&session_id).copied().unwrap_or(0) + 1;
        searches.insert(session_id, generation);
        generation
    };
    if query.is_empty() {
        super::terminal_grid::clear_search(session_id);
        invalidate_panel(panel_id);
        if let Some((hwnd, _)) = super::terminal_grid::search_edit_geometry(panel_id) {
            super::text_input::update_search_status(
                windows::Win32::Foundation::HWND(hwnd as *mut _),
                (None, 0),
            );
        }
        return;
    }
    lingxia_terminal::terminal_search_cancel(session_id);
    let panel_id = panel_id.to_string();
    thread::spawn(move || {
        let Some(results) =
            lingxia_terminal::terminal_search_with(session_id, &query, options, 10_000)
        else {
            return;
        };
        if results.cancelled || search_generations().get(&session_id).copied() != Some(generation) {
            return;
        }
        if let Some(line) = super::terminal_grid::set_search_results(session_id, results)
            && reveal
        {
            lingxia_terminal::terminal_scroll_to_line(session_id, line);
            publish_active_snapshot(&panel_id);
        }
        if let Some((hwnd, _)) = super::terminal_grid::search_edit_geometry(&panel_id) {
            super::text_input::update_search_status(
                windows::Win32::Foundation::HWND(hwnd as *mut _),
                super::terminal_grid::search_status(session_id),
            );
        }
        invalidate_panel(&panel_id);
    });
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn cancel_terminal_search(panel_id: &str, session_id: u64) {
    let mut searches = search_generations();
    let generation = searches.get(&session_id).copied().unwrap_or(0) + 1;
    searches.insert(session_id, generation);
    drop(searches);
    super::terminal_grid::clear_search(session_id);
    invalidate_panel(panel_id);
}

#[cfg(feature = "terminal-runtime")]
fn automation_node_count(node: &AutomationPaneNode) -> usize {
    match node {
        AutomationPaneNode::Leaf(_) => 1,
        AutomationPaneNode::Split { first, second, .. } => {
            automation_node_count(first) + automation_node_count(second)
        }
    }
}

#[cfg(feature = "terminal-runtime")]
fn automation_tree_json(
    node: &AutomationPaneNode,
    focused: u64,
    active: bool,
    visible: bool,
    frames: &HashMap<u64, RECT>,
) -> Option<serde_json::Value> {
    match node {
        AutomationPaneNode::Leaf(session_id) => {
            let grid = super::terminal_grid::automation_grid_snapshot(*session_id)?;
            let rect = frames.get(session_id).copied().unwrap_or_default();
            Some(serde_json::json!({
                "kind": "leaf",
                "pane": {
                    "paneId": session_id.to_string(),
                    "session": session_id,
                    "active": active && focused == *session_id,
                    "visible": visible
                        && rect.right - rect.left > 1
                        && rect.bottom - rect.top > 1,
                    "frame": {
                        "x": rect.left,
                        "y": rect.top,
                        "width": (rect.right - rect.left).max(0),
                        "height": (rect.bottom - rect.top).max(0),
                    },
                    "grid": grid,
                },
            }))
        }
        AutomationPaneNode::Split {
            orient,
            first,
            second,
        } => Some(serde_json::json!({
            "kind": "split",
            "axis": match orient {
                PaneOrientation::Cols => "horizontal",
                PaneOrientation::Rows => "vertical",
            },
            "children": [
                automation_tree_json(first, focused, active, visible, frames)?,
                automation_tree_json(second, focused, active, visible, frames)?,
            ],
        })),
    }
}

#[cfg(feature = "terminal-runtime")]
fn automation_snapshot_json(panel_id: &str) -> Option<String> {
    let tabs = {
        let panels = windows_terminal_panels();
        let panel = panels.get(panel_id)?;
        panel
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| AutomationTabState {
                id: tab.id,
                focused: tab.focused,
                active: index == panel.active,
                tree: AutomationPaneNode::from(&tab.root),
            })
            .collect::<Vec<_>>()
    };
    let body = super::terminal_grid::panel_body_rect(panel_id)?;
    let frames = active_pane_frames(panel_id, body)
        .into_iter()
        .map(|frame| (frame.session_id, frame.rect))
        .collect::<HashMap<_, _>>();
    let visible = crate::window_host::is_panel_visible(panel_id);
    let mut tab_values = Vec::with_capacity(tabs.len());
    let mut pane_count = 0;
    for tab in &tabs {
        let count = automation_node_count(&tab.tree);
        pane_count += count;
        let tree = automation_tree_json(&tab.tree, tab.focused, tab.active, visible, &frames);
        if tab.active && tree.is_none() {
            // Do not expose a half-laid-out active tree. The driver waits for
            // the next poll, after both host geometry and the engine frame are
            // available.
            return None;
        }
        let mut value = serde_json::json!({
            "id": tab.id.to_string(),
            "active": tab.active,
            "activePaneId": tab.focused.to_string(),
            "paneCount": count,
        });
        if let Some(tree) = tree {
            value["tree"] = tree;
        }
        tab_values.push(value);
    }
    let active_tab = tabs.iter().find(|tab| tab.active)?.id.to_string();
    let config = serde_json::from_str::<serde_json::Value>(
        &lingxia_terminal_config::runtime::current_json(),
    )
    .unwrap_or_else(|_| serde_json::json!({}));
    let chrome = serde_json::from_str::<serde_json::Value>(
        &lingxia_terminal_config::runtime::current_chrome_json(),
    )
    .unwrap_or_else(|_| serde_json::json!({}));
    serde_json::to_string(&serde_json::json!({
        "surfaceId": panel_id,
        "presentation": super::runtime::terminal_surface_presentation(panel_id),
        "visible": visible,
        // Whether the panel is expanded to the full content area. A layout
        // sync used to silently reset this, so automation has to be able to
        // assert it survives one.
        "maximized": terminal_panel_maximized(panel_id).unwrap_or(false),
        "activeTabId": active_tab,
        "tabCount": tabs.len(),
        "paneCount": pane_count,
        "configGeneration": lingxia_terminal_config::runtime::generation(),
        "visualGeneration": lingxia_terminal_config::runtime::visual_generation(),
        "config": config,
        "chrome": chrome,
        "tabs": tab_values,
    }))
    .ok()
}

#[cfg(feature = "terminal-runtime")]
static TERMINAL_AUTOMATION_AUTHORITY: std::sync::OnceLock<
    lxapp::terminal_automation::TerminalAutomationAuthority,
> = std::sync::OnceLock::new();

#[cfg(feature = "terminal-runtime")]
pub(crate) fn install_terminal_automation_authority(
    authority: lxapp::terminal_automation::TerminalAutomationAuthority,
) -> bool {
    TERMINAL_AUTOMATION_AUTHORITY.set(authority).is_ok()
}

#[cfg(feature = "terminal-runtime")]
fn terminal_automation_take_command(panel_id: &str) -> String {
    TERMINAL_AUTOMATION_AUTHORITY
        .get()
        .map(|authority| lxapp::terminal_automation::take_command(authority, panel_id))
        .unwrap_or_default()
}

#[cfg(feature = "terminal-runtime")]
fn terminal_automation_complete_command(id: u64, ok: bool, payload: &str) -> bool {
    TERMINAL_AUTOMATION_AUTHORITY
        .get()
        .is_some_and(|authority| {
            lxapp::terminal_automation::complete_command(authority, id, ok, payload)
        })
}

#[cfg(feature = "terminal-runtime")]
fn terminal_automation_publish_snapshot(panel_id: &str, snapshot: &str) -> bool {
    TERMINAL_AUTOMATION_AUTHORITY
        .get()
        .is_some_and(|authority| {
            lxapp::terminal_automation::publish_snapshot(authority, panel_id, snapshot).is_ok()
        })
}

#[cfg(feature = "terminal-runtime")]
fn terminal_automation_remove_workspace(panel_id: &str) {
    if let Some(authority) = TERMINAL_AUTOMATION_AUTHORITY.get() {
        lxapp::terminal_automation::remove_workspace(authority, panel_id);
    }
}

#[cfg(feature = "terminal-runtime")]
fn take_automation_command(panel_id: &str) -> Option<u64> {
    let raw = terminal_automation_take_command(panel_id);
    if raw.is_empty() {
        return None;
    }
    let value = match serde_json::from_str::<serde_json::Value>(&raw) {
        Ok(value) => value,
        Err(error) => {
            log::warn!("invalid terminal automation command: {error}");
            return None;
        }
    };
    let id = value.get("id")?.as_u64()?;
    let action = value.get("action").and_then(serde_json::Value::as_str);
    if action == Some("newTab") {
        open_terminal_tab(panel_id);
        return Some(id);
    }
    if action == Some("closePane") {
        let session = match value.pointer("/params/paneId") {
            Some(serde_json::Value::String(pane)) => pane.parse().ok(),
            _ => active_session_id(panel_id),
        };
        let known = |session: &u64| {
            windows_terminal_panels()
                .get(panel_id)
                .is_some_and(|panel| {
                    panel
                        .tabs
                        .iter()
                        .any(|tab| tab.sessions().contains(session))
                })
        };
        let Some(session) = session.filter(known) else {
            terminal_automation_complete_command(id, false, "terminal pane is not available");
            return None;
        };
        // Answered first: with its last pane the surface is gone.
        terminal_automation_complete_command(id, true, "{}");
        close_terminal_tab_by_sessions(panel_id, &[session]);
        return None;
    }
    if action == Some("setMaximized") {
        let Some(maximized) = value
            .pointer("/params/maximized")
            .and_then(serde_json::Value::as_bool)
        else {
            terminal_automation_complete_command(
                id,
                false,
                "setMaximized requires a boolean 'maximized'",
            );
            return None;
        };
        set_terminal_panel_maximized_by_user(panel_id, maximized);
        return Some(id);
    }
    if action == Some("input") {
        let Some(text) = value
            .pointer("/params/text")
            .and_then(serde_json::Value::as_str)
        else {
            terminal_automation_complete_command(id, false, "input requires text");
            return None;
        };
        let Some(session_id) = active_session_id(panel_id) else {
            terminal_automation_complete_command(id, false, "terminal surface has no active pane");
            return None;
        };
        if lingxia_terminal::terminal_write(session_id, text) {
            return Some(id);
        }
        terminal_automation_complete_command(id, false, "terminal input was rejected");
        return None;
    }
    if action != Some("split") {
        let name = action.unwrap_or("missing");
        terminal_automation_complete_command(
            id,
            false,
            &format!("unknown terminal automation action '{name}'"),
        );
        return None;
    }
    let direction = value
        .pointer("/params/direction")
        .and_then(serde_json::Value::as_str);
    let direction = match direction {
        Some("left") => SplitDir::Left,
        Some("right") => SplitDir::Right,
        Some("up") => SplitDir::Up,
        Some("down") => SplitDir::Down,
        _ => {
            terminal_automation_complete_command(
                id,
                false,
                "split requires left, right, up, or down",
            );
            return None;
        }
    };
    if split_focused_pane(panel_id, direction) {
        Some(id)
    } else {
        terminal_automation_complete_command(id, false, "terminal surface has no active pane");
        None
    }
}

/// Wakes a panel's poll loop when one of its sessions has output.
#[cfg(feature = "terminal-runtime")]
#[derive(Default)]
struct PollSignal {
    raised: Mutex<bool>,
    ready: std::sync::Condvar,
}

#[cfg(feature = "terminal-runtime")]
impl PollSignal {
    fn raise(&self) {
        *self
            .raised
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = true;
        self.ready.notify_one();
    }

    /// Returns when raised, or after `timeout`.
    fn wait(&self, timeout: Duration) {
        let raised = self
            .raised
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (mut raised, _) = self
            .ready
            .wait_timeout_while(raised, timeout, |raised| !*raised)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *raised = false;
    }
}

/// Shortest time between two frames; output arriving within it is drawn together.
#[cfg(feature = "terminal-runtime")]
const FRAME_INTERVAL: Duration = Duration::from_millis(8);

/// How often the loop looks at what does not signal: exits, titles, settings, automation.
#[cfg(feature = "terminal-runtime")]
const IDLE_INTERVAL: Duration = Duration::from_millis(80);

/// Poll loop of one panel: reaps exited sessions (any pane of any tab),
/// keeps the active tab's pane PTY grids in sync with their painted
/// rects, tracks the focused pane's automatic title, and publishes the
/// active tab's pane snapshots when they change. Inactive tabs keep
/// running; only their exit flag is checked per tick.
#[cfg(feature = "terminal-runtime")]
fn run_terminal_panel_poll_loop(panel_key: &str, stop: &Arc<AtomicBool>) {
    let mut last_generations: HashMap<u64, (u64, u64, u64)> = HashMap::new();
    let mut last_active_set: Vec<u64> = Vec::new();
    let signal = Arc::new(PollSignal::default());
    let mut signalled: std::collections::HashSet<u64> = std::collections::HashSet::new();
    let mut last_housekeeping: Option<Instant> = None;
    let mut last_background_titles: Option<Instant> = None;
    let mut titles: HashMap<u64, lingxia_terminal::TerminalTitleView> = HashMap::new();
    let mut last_config = lingxia_terminal_config::runtime::generation();
    let mut last_visual = lingxia_terminal_config::runtime::visual_generation();
    let mut pending_automation = None;
    #[cfg(feature = "shell-chrome")]
    let mut pending_resize: HashMap<u64, (super::terminal_grid::SessionGridSize, Instant)> =
        HashMap::new();
    // A cell-size change alone leaves the grid as it was, so what was sent is remembered.
    #[cfg(feature = "shell-chrome")]
    let mut applied_size: HashMap<u64, super::terminal_grid::SessionGridSize> = HashMap::new();
    loop {
        if stop.load(Ordering::Acquire) || !terminal_panel_poll_is_current(panel_key, stop) {
            break;
        }
        if pending_automation.is_none() {
            pending_automation = take_automation_command(panel_key);
        }
        let all_sessions: Vec<u64> = {
            let panels = windows_terminal_panels();
            let Some(panel) = panels.get(panel_key) else {
                break;
            };
            panel.tabs.iter().flat_map(|tab| tab.sessions()).collect()
        };

        for &session_id in &all_sessions {
            if signalled.insert(session_id) {
                let signal = Arc::clone(&signal);
                lingxia_terminal::terminal_set_output_waker(
                    session_id,
                    Arc::new(move || signal.raise()),
                );
            }
        }
        signalled.retain(|session_id| all_sessions.contains(session_id));
        titles.retain(|session_id, _| all_sessions.contains(session_id));
        #[cfg(feature = "shell-chrome")]
        for &session_id in &all_sessions {
            let in_use = is_session_in_use(panel_key, session_id);
            let gained = in_use && !lingxia_terminal::terminal_is_focused(session_id);
            lingxia_terminal::terminal_set_focused(session_id, in_use);
            if gained && let Some(hwnd) = super::terminal_grid::panel_window(panel_key) {
                super::terminal_uia::focus_changed(hwnd, session_id);
            }
            handle_terminal_events(panel_key, session_id);
        }
        let housekeeping =
            last_housekeeping.is_none_or(|last: Instant| last.elapsed() >= IDLE_INTERVAL);
        if housekeeping {
            last_housekeeping = Some(Instant::now());
            note_layout(panel_key);
            #[cfg(feature = "shell-chrome")]
            {
                autoscroll_selection(panel_key);
                if let Some(hwnd) = super::terminal_grid::panel_window(panel_key) {
                    super::terminal_drop::accept(hwnd);
                }
            }
        }
        update_tab_statuses(panel_key);
        if last_background_titles
            .is_none_or(|last: Instant| last.elapsed() >= BACKGROUND_TITLE_INTERVAL)
        {
            last_background_titles = Some(Instant::now());
            update_background_titles(panel_key);
        }

        // `exit` closes the pane; the last pane closes the tab; the last tab
        // closes the whole panel.
        let mut panel_closed = false;
        for session_id in all_sessions {
            if lingxia_terminal::terminal_exited(session_id)
                && !is_kept_after_exit(session_id)
                && close_pane_session(panel_key, session_id)
            {
                panel_closed = true;
                break;
            }
        }
        if panel_closed {
            break;
        }

        // Active tab's panes (session id + desired pixel rect for resize).
        let active_sessions: Vec<u64> = {
            let panels = windows_terminal_panels();
            let Some(tab) = panels.get(panel_key).and_then(|panel| panel.active_tab()) else {
                break;
            };
            tab.sessions()
        };
        if active_sessions.is_empty() {
            break;
        }

        let switched = last_active_set != active_sessions;
        let mut any_change = switched;
        for &session_id in &active_sessions {
            #[cfg(feature = "shell-chrome")]
            if super::terminal_grid::expire_scrollbar(session_id) {
                any_change = true;
            }
            // Frame first, then the two things a frame leaves out. None of it
            // walks the grid cell by cell, so an idle pane costs a generation
            // comparison rather than a copy of the screen.
            let Some((scrollbar, exited)) = lingxia_terminal::terminal_view_state(session_id)
            else {
                if close_pane_session(panel_key, session_id) {
                    panel_closed = true;
                }
                break;
            };
            if exited && !is_kept_after_exit(session_id) {
                if close_pane_session(panel_key, session_id) {
                    panel_closed = true;
                }
                break;
            }
            // Reading a title inspects other processes, which must not happen for every frame.
            if housekeeping || !titles.contains_key(&session_id) {
                titles.insert(
                    session_id,
                    lingxia_terminal::terminal_title_state_data(session_id).unwrap_or_default(),
                );
            }
            let title = &titles[&session_id];
            let since = super::terminal_grid::session_generation(session_id);
            let image_since = super::terminal_grid::session_image_generation(session_id);
            let update = lingxia_terminal::terminal_render_data(session_id, since, image_since);
            let (update, images) = update.unwrap_or((
                lingxia_terminal::TerminalFrameUpdate::Unchanged { generation: since },
                lingxia_terminal::TerminalImageSnapshot {
                    generation: image_since,
                    ..Default::default()
                },
            ));
            let (grid_generation, frame) = match update {
                lingxia_terminal::TerminalFrameUpdate::Changed(frame) => {
                    (frame.generation, Some(frame))
                }
                lingxia_terminal::TerminalFrameUpdate::Unchanged { generation } => {
                    (generation, None)
                }
            };
            let grid_size = frame
                .as_ref()
                .map(|frame| (frame.cols, frame.rows))
                .or_else(|| super::terminal_grid::session_grid_size(session_id));

            #[cfg(feature = "shell-chrome")]
            {
                if switched {
                    pending_resize.remove(&session_id);
                }
                let desired =
                    super::terminal_grid::desired_session_grid_size(session_id).filter(|size| {
                        Some((size.cols, size.rows)) != grid_size
                            || applied_size.get(&session_id) != Some(size)
                    });
                // Resize the PTY only once the desired grid has held for a
                // moment, so divider/grow drags don't cause resize storms.
                match desired {
                    Some(target) => match pending_resize.get(&session_id) {
                        Some((pending, since))
                            if *pending == target && since.elapsed() >= IDLE_INTERVAL =>
                        {
                            lingxia_terminal::terminal_resize_pixels(
                                session_id,
                                target.cols,
                                target.rows,
                                target.cell_width,
                                target.cell_height,
                            );
                            applied_size.insert(session_id, target);
                            pending_resize.remove(&session_id);
                        }
                        Some((pending, _)) if *pending == target => {}
                        _ => {
                            pending_resize.insert(session_id, (target, Instant::now()));
                        }
                    },
                    None => {
                        pending_resize.remove(&session_id);
                    }
                }
            }

            update_auto_title(panel_key, session_id, title);
            let mut text_changed =
                super::terminal_grid::set_session_view_state(session_id, scrollbar, exited);

            let image_generation = images.generation;
            let generations = (grid_generation, title.generation, image_generation);
            if last_generations.get(&session_id) != Some(&generations) {
                text_changed = true;
                let reflowed = super::terminal_grid::set_session_render(
                    session_id,
                    frame.map(|frame| *frame),
                    images.changed.then_some(images),
                );
                #[cfg(feature = "shell-chrome")]
                if reflowed {
                    search_again(panel_key, session_id);
                }
                #[cfg(not(feature = "shell-chrome"))]
                let _ = reflowed;
                last_generations.insert(session_id, generations);
                #[cfg(feature = "shell-chrome")]
                if let Some(hwnd) = super::terminal_grid::panel_window(panel_key) {
                    super::terminal_uia::text_changed(hwnd, session_id);
                }
            }
            any_change |= text_changed;
            #[cfg(feature = "shell-chrome")]
            if text_changed {
                refresh_link(session_id);
            }
        }
        if panel_closed {
            break;
        }

        // A font or theme change moves nothing in the snapshot, so without
        // this the card keeps its old colors and metrics until something else
        // happens to dirty it — up to two seconds of looking broken.
        let config = lingxia_terminal_config::runtime::generation();
        let config_changed = config != last_config;
        last_config = config;
        let visual = lingxia_terminal_config::runtime::visual_generation();
        let visual_changed = visual != last_visual;
        last_visual = visual;

        if any_change || config_changed || visual_changed {
            invalidate_panel(panel_key);
        }
        if (housekeeping || pending_automation.is_some())
            && let Some(snapshot) = automation_snapshot_json(panel_key)
        {
            // Hold the panel registry across publication so a close/reopen of
            // the same surface id cannot let this stale worker overwrite the
            // new workspace's snapshot after its stop flag was set.
            let panels = windows_terminal_panels();
            if !panels
                .get(panel_key)
                .is_some_and(|panel| Arc::ptr_eq(&panel.stop, stop))
            {
                break;
            }
            let _ = terminal_automation_publish_snapshot(panel_key, &snapshot);
            if let Some(id) = pending_automation.take() {
                let _ = terminal_automation_complete_command(id, true, &snapshot);
            }
        }
        last_active_set = active_sessions;
        thread::sleep(FRAME_INTERVAL);
        signal.wait(IDLE_INTERVAL);
    }
    if let Some(id) = pending_automation {
        let _ = terminal_automation_complete_command(
            id,
            false,
            "terminal surface closed before the command completed",
        );
    }
}

/// Acts on what is left to do after a session's events went to the host.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn handle_terminal_events(panel_id: &str, session_id: u64) {
    let requests = lingxia::terminal::take_requests(session_id);
    if let Some(text) = requests.clipboard {
        super::clipboard::set_clipboard_text(&text);
    }
    if requests.bell {
        use windows::Win32::System::Diagnostics::Debug::MessageBeep;
        use windows::Win32::UI::WindowsAndMessaging::MB_OK;
        let _ = unsafe { MessageBeep(MB_OK) };
    }
    if requests.attention {
        request_attention(panel_id);
    }
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(super) fn panel_ids() -> Vec<String> {
    windows_terminal_panels().keys().cloned().collect()
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(super) fn focus_pane(panel_id: &str, session_id: u64) {
    {
        let mut panels = windows_terminal_panels();
        let tab = panels.get_mut(panel_id).and_then(|panel| {
            let tab = panel.active_tab_mut()?;
            tab.sessions().contains(&session_id).then_some(tab)
        });
        let Some(tab) = tab else {
            return;
        };
        tab.focused = session_id;
    }
    crate::window_host::focus_host_panel(panel_id);
    publish_active_snapshot(panel_id);
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn is_session_in_use(panel_id: &str, session_id: u64) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GA_ROOT, GUITHREADINFO, GetAncestor, GetForegroundWindow, GetGUIThreadInfo,
        GetWindowThreadProcessId,
    };

    active_session_id(panel_id) == Some(session_id)
        && super::terminal_grid::panel_window(panel_id).is_some_and(|hwnd| unsafe {
            let hwnd = HWND(hwnd as *mut _);
            let root = GetAncestor(hwnd, GA_ROOT);
            let mut thread = GUITHREADINFO {
                cbSize: size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            // A page beside the terminal has focus in a window of its own.
            !root.0.is_null()
                && GetForegroundWindow() == root
                && GetGUIThreadInfo(GetWindowThreadProcessId(hwnd, None), &mut thread).is_ok()
                && thread.hwndFocus == hwnd
                && crate::window_host::focused_input_host_panel(hwnd).as_deref() == Some(panel_id)
        })
}

/// Flashes the taskbar button until the window is next in front. Silent if it already is.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn request_attention(panel_id: &str) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        FLASHW_TIMERNOFG, FLASHW_TRAY, FLASHWINFO, FlashWindowEx, GA_ROOT, GetAncestor,
        GetForegroundWindow,
    };

    let Some(hwnd) = super::terminal_grid::panel_window(panel_id) else {
        return;
    };
    unsafe {
        let root = GetAncestor(HWND(hwnd as *mut _), GA_ROOT);
        if root.0.is_null() || GetForegroundWindow() == root {
            return;
        }
        let _ = FlashWindowEx(&FLASHWINFO {
            cbSize: size_of::<FLASHWINFO>() as u32,
            hwnd: root,
            dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG,
            uCount: 3,
            dwTimeout: 0,
        });
    }
}

/// The cell under the pointer while Ctrl is held, and the link found around it.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
struct LinkHover {
    panel_id: String,
    session_id: u64,
    line: i64,
    col: u16,
    /// None once the text may have changed.
    asked: Option<Instant>,
    /// Of a kind the host opens.
    link: Option<lingxia_terminal::TerminalLink>,
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn link_hover() -> std::sync::MutexGuard<'static, Option<LinkHover>> {
    static HOVER: Mutex<Option<LinkHover>> = Mutex::new(None);
    HOVER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The link under the pointer: where it goes, and its row in host client coordinates.
#[cfg(feature = "shell-chrome")]
#[cfg_attr(not(feature = "terminal-runtime"), allow(dead_code))]
pub(crate) struct ShownLink {
    pub label: String,
    pub row: windows::Win32::Foundation::RECT,
}

/// Underlines the link at a point and returns it, as far as known. Finding out can take long, so
/// an unknown cell is looked up in the background, after which `changed` runs on that thread.
#[cfg(feature = "shell-chrome")]
#[cfg_attr(not(feature = "terminal-runtime"), allow(unused_variables))]
pub(crate) fn hover_terminal_link(
    panel_id: &str,
    x: i32,
    y: i32,
    changed: impl FnOnce() + Send + 'static,
) -> Option<ShownLink> {
    #[cfg(feature = "terminal-runtime")]
    {
        let link = known_link_at(panel_id, x, y, changed);
        show_link(link.as_ref());
        let link = link?;
        Some(ShownLink {
            label: link.target.label(),
            row: super::terminal_grid::link_row_rect(panel_id, &link, x, y)?,
        })
    }
    #[cfg(not(feature = "terminal-runtime"))]
    None
}

/// Whether anything was forgotten: the pointer left, or Ctrl was released.
#[cfg(feature = "shell-chrome")]
pub(crate) fn clear_terminal_link() -> bool {
    #[cfg(feature = "terminal-runtime")]
    {
        let forgotten = link_hover().take();
        show_link(None);
        forgotten.is_some()
    }
    #[cfg(not(feature = "terminal-runtime"))]
    false
}

/// Looks again for the link under a pointer at rest after the text or the scroll position of its
/// session changed.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn refresh_link(session_id: u64) {
    let panel_id = {
        let mut hover = link_hover();
        let Some(last) = hover.as_mut().filter(|last| last.session_id == session_id) else {
            return;
        };
        last.asked = None;
        last.panel_id.clone()
    };
    if let Some(hwnd) = super::terminal_grid::panel_window(&panel_id) {
        crate::window_host::post_terminal_link_refresh(hwnd);
    }
}

/// How long an answer stands while the files may change.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
const LINK_FRESH: Duration = Duration::from_secs(2);

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn known_link_at(
    panel_id: &str,
    x: i32,
    y: i32,
    changed: impl FnOnce() + Send + 'static,
) -> Option<lingxia_terminal::TerminalLink> {
    if !lingxia::terminal::has_links() {
        return None;
    }
    let Some((session_id, line, col)) = super::terminal_grid::session_line_at(panel_id, x, y)
    else {
        link_hover().take();
        return None;
    };
    let known = {
        let mut hover = link_hover();
        let last = hover.take().filter(|last| last.session_id == session_id);
        let covering = last
            .as_ref()
            .and_then(|last| last.link.clone().filter(|link| link.covers(line, col)));
        if let Some(last) = last
            && last.asked.is_some_and(|asked| asked.elapsed() < LINK_FRESH)
            && (covering.is_some() || (last.line, last.col) == (line, col))
        {
            *hover = Some(last);
            return covering;
        }
        *hover = Some(LinkHover {
            panel_id: panel_id.to_string(),
            session_id,
            line,
            col,
            asked: Some(Instant::now()),
            link: covering.clone(),
        });
        covering
    };
    lingxia_terminal::terminal_find_link(
        session_id,
        line,
        col,
        Box::new(move |link| {
            let link = link.filter(|link| lingxia::terminal::is_link(&link.target));
            {
                let mut hover = link_hover();
                let Some(last) = hover.as_mut().filter(|last| {
                    (last.session_id, last.line, last.col) == (session_id, line, col)
                }) else {
                    return;
                };
                if last.link == link {
                    return;
                }
                last.link = link;
            }
            changed();
        }),
    );
    known
}

/// Underlines this link and no other.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn show_link(link: Option<&lingxia_terminal::TerminalLink>) {
    static SHOWN: Mutex<Option<(u64, String)>> = Mutex::new(None);

    let at = link.and_then(|_| {
        let hover = link_hover();
        hover
            .as_ref()
            .map(|hover| (hover.session_id, hover.panel_id.clone()))
    });
    let mut shown = SHOWN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((session_id, panel_id)) = shown.take()
        && at.as_ref().is_none_or(|(now, _)| *now != session_id)
        && super::terminal_grid::set_session_link(session_id, Vec::new())
    {
        invalidate_panel(&panel_id);
    }
    if let Some((session_id, panel_id)) = &at
        && let Some(link) = link
        && super::terminal_grid::set_session_link(*session_id, link.spans.clone())
    {
        invalidate_panel(panel_id);
    }
    *shown = at;
}

/// The session, line and column under a point.
#[cfg_attr(not(feature = "shell-chrome"), allow(dead_code))]
pub(crate) fn terminal_cell_at(panel_id: &str, x: i32, y: i32) -> Option<(u64, i64, u16)> {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    return super::terminal_grid::session_line_at(panel_id, x, y);
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    {
        let _ = (panel_id, x, y);
        None
    }
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn shown_link((session_id, line, col): (u64, i64, u16)) -> Option<lingxia_terminal::TerminalLink> {
    link_hover()
        .as_ref()
        .filter(|last| last.session_id == session_id)
        .and_then(|last| last.link.clone())
        .filter(|link| link.covers(line, col))
}

#[cfg_attr(not(feature = "shell-chrome"), allow(dead_code))]
pub(crate) fn shows_terminal_link_at(panel_id: &str, x: i32, y: i32) -> bool {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    return terminal_cell_at(panel_id, x, y)
        .and_then(shown_link)
        .is_some();
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    {
        let _ = (panel_id, x, y);
        false
    }
}

/// Opens the link in a cell. Returns whether there is known to be one; if that is still to be
/// found out, it opens once found.
#[cfg_attr(not(feature = "shell-chrome"), allow(dead_code))]
pub(crate) fn open_terminal_link_in(cell: (u64, i64, u16)) -> bool {
    #[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
    {
        if !lingxia::terminal::has_links() {
            return false;
        }
        if let Some(link) = shown_link(cell) {
            return lingxia::terminal::open_link(&link.target);
        }
        let (session_id, line, col) = cell;
        lingxia_terminal::terminal_find_link(
            session_id,
            line,
            col,
            Box::new(|link| {
                if let Some(link) = link {
                    lingxia::terminal::open_link(&link.target);
                }
            }),
        );
        false
    }
    #[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
    {
        let _ = cell;
        false
    }
}

#[cfg(feature = "terminal-runtime")]
fn terminal_panel_poll_is_current(panel_key: &str, stop: &Arc<AtomicBool>) -> bool {
    windows_terminal_panels()
        .get(panel_key)
        .is_some_and(|panel| Arc::ptr_eq(&panel.stop, stop))
}

/// Tracks the session-reported title of a tab's focused pane and republishes
/// the strip when it changed (no-op for a pane that is not its tab's focus).
#[cfg(feature = "terminal-runtime")]
fn update_auto_title(panel_id: &str, session_id: u64, title: &lingxia_terminal::TerminalTitleView) {
    let process_title = (!title.process_title.is_empty()).then_some(title.process_title.as_str());
    let auto_title = stable_tab_title(process_title, title.title.as_deref()).to_string();
    let changed = {
        let mut panels = windows_terminal_panels();
        let Some(tab) = panels
            .get_mut(panel_id)
            .and_then(|panel| panel.tabs.iter_mut().find(|tab| tab.focused == session_id))
        else {
            return;
        };
        let changed = tab.auto_title != auto_title;
        tab.auto_title = auto_title;
        changed
    };
    if changed {
        publish_tab_strip(panel_id);
    }
}

/// Reading a title inspects other processes, so tabs that are not shown wait longer for theirs.
#[cfg(feature = "terminal-runtime")]
const BACKGROUND_TITLE_INTERVAL: Duration = Duration::from_secs(1);

#[cfg(feature = "terminal-runtime")]
fn update_background_titles(panel_id: &str) {
    let sessions: Vec<u64> = {
        let panels = windows_terminal_panels();
        let Some(panel) = panels.get(panel_id) else {
            return;
        };
        let tabs = panel.tabs.iter().enumerate();
        tabs.filter(|(index, _)| *index != panel.active)
            .map(|(_, tab)| tab.focused)
            .collect()
    };
    for session_id in sessions {
        if let Some(title) = lingxia_terminal::terminal_title_state_data(session_id) {
            update_auto_title(panel_id, session_id, &title);
        }
    }
}

/// Shows on every tab what its programs are doing.
#[cfg(feature = "terminal-runtime")]
fn update_tab_statuses(panel_id: &str) {
    use lingxia_terminal::ProgramState;
    use lingxia_windows_contract::WindowsHostPanelTabStatus as Status;

    let status = |session| {
        let (program, attention) = lingxia_terminal::terminal_program_status(session)?;
        match program.map(|program| (program.state, program.progress)) {
            Some((ProgramState::Blocked, _)) => Some((Status::Blocked, None)),
            Some((ProgramState::Error, _)) => Some((Status::Error, None)),
            Some((ProgramState::Done, _)) => Some((Status::Done, None)),
            _ if attention => Some((Status::Attention, None)),
            Some((ProgramState::Working, progress)) => Some((Status::Working, progress)),
            Some((ProgramState::Idle, _)) | None => None,
        }
    };
    let changed = {
        let mut panels = windows_terminal_panels();
        let Some(panel) = panels.get_mut(panel_id) else {
            return;
        };
        let mut changed = false;
        for tab in &mut panel.tabs {
            let new = tab.sessions().into_iter().filter_map(status).max();
            let new = (new.map(|new| new.0), new.and_then(|new| new.1));
            changed |= (tab.status, tab.progress) != new;
            (tab.status, tab.progress) = new;
        }
        changed
    };
    if changed {
        publish_tab_strip(panel_id);
    }
}

/// Prefer the stable process identity over OSC titles: TUI apps may animate
/// their OSC title, which would otherwise repaint the tab on every frame.
#[cfg(feature = "terminal-runtime")]
fn stable_tab_title<'a>(
    process_title: Option<&'a str>,
    terminal_title: Option<&'a str>,
) -> &'a str {
    [process_title, terminal_title]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|title| !title.is_empty())
        .unwrap_or_default()
}

/// Session id that input/copy/paste route to: the active tab's focused pane.
#[cfg(feature = "terminal-runtime")]
pub(super) fn active_session_id(panel_id: &str) -> Option<u64> {
    let panels = windows_terminal_panels();
    let panel = panels.get(panel_id)?;
    panel.active_tab().map(|tab| tab.focused)
}

/// Number of panes in the active tab.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn pane_count(panel_id: &str) -> usize {
    let panels = windows_terminal_panels();
    panels
        .get(panel_id)
        .and_then(|panel| panel.active_tab())
        .map(|tab| tab.sessions().len())
        .unwrap_or(0)
}

/// Closes one pane's session and removes its leaf, collapsing the parent
/// split. When the pane was its tab's last, the tab closes (a neighbor is
/// activated); when that was the panel's last tab, the panel closes.
/// Returns `true` when the whole panel was closed.
#[cfg(feature = "terminal-runtime")]
fn close_pane_session(panel_id: &str, session_id: u64) -> bool {
    new_sessions().remove(&session_id);
    let is_last_session = windows_terminal_panels()
        .get(panel_id)
        .is_some_and(|panel| {
            panel.tabs.len() == 1 && panel.tabs[0].sessions().as_slice() == [session_id]
        });
    if is_last_session && super::runtime::terminal_surface_is_protected_root(panel_id) {
        let replacement = create_panel_session(panel_id, None, None);
        if replacement == 0 {
            log::warn!("failed to preserve root terminal session for {panel_id}");
            return false;
        }
        let replaced = {
            let mut panels = windows_terminal_panels();
            panels.get_mut(panel_id).is_some_and(|panel| {
                if panel.tabs.len() != 1 || panel.tabs[0].sessions().as_slice() != [session_id] {
                    return false;
                }
                panel.tabs = vec![TerminalTab::new(replacement)];
                panel.active = 0;
                true
            })
        };
        if !replaced {
            lingxia::terminal::close_session(replacement);
            return false;
        } else {
            lingxia::terminal::close_session(session_id);
            #[cfg(feature = "shell-chrome")]
            super::terminal_grid::clear_session(session_id);
            #[cfg(feature = "shell-chrome")]
            if let Some(remainders) = TERMINAL_WHEEL_REMAINDERS.get() {
                remainders
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .remove(&session_id);
            }
            publish_tab_strip(panel_id);
            publish_active_snapshot(panel_id);
            return false;
        }
    }

    lingxia::terminal::close_session(session_id);
    #[cfg(feature = "shell-chrome")]
    super::terminal_grid::clear_session(session_id);
    #[cfg(feature = "shell-chrome")]
    if let Some(remainders) = TERMINAL_WHEEL_REMAINDERS.get() {
        remainders
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&session_id);
    }

    let outcome = {
        let mut panels = windows_terminal_panels();
        let Some(panel) = panels.get_mut(panel_id) else {
            return false;
        };
        let Some(tab_index) = panel
            .tabs
            .iter()
            .position(|tab| tab.sessions().contains(&session_id))
        else {
            return false;
        };

        // Remove the leaf from the tab's tree; collapse the tab if empty.
        let tab = &mut panel.tabs[tab_index];
        let root = std::mem::replace(&mut tab.root, PaneNode::Leaf(0));
        match remove_leaf(root, session_id) {
            Some(new_root) => {
                if tab.focused == session_id {
                    tab.focused = new_root.first_leaf();
                    tab.zoomed = false;
                }
                tab.root = new_root;
                CloseOutcome::Pane
            }
            None => {
                panel.tabs.remove(tab_index);
                if panel.tabs.is_empty() {
                    CloseOutcome::Panel
                } else {
                    if tab_index < panel.active {
                        panel.active -= 1;
                    }
                    if panel.active >= panel.tabs.len() {
                        panel.active = panel.tabs.len() - 1;
                    }
                    CloseOutcome::Tab
                }
            }
        }
    };

    match outcome {
        CloseOutcome::Panel => super::runtime::close_exhausted_terminal_surface(panel_id),
        CloseOutcome::Tab | CloseOutcome::Pane => {
            publish_tab_strip(panel_id);
            publish_active_snapshot(panel_id);
            false
        }
    }
}

/// What closing a pane session did to the panel structure.
#[cfg(feature = "terminal-runtime")]
enum CloseOutcome {
    /// The pane was removed; its tab and the panel remain.
    Pane,
    /// The pane was the tab's last; the tab was removed, panel remains.
    Tab,
    /// The tab was the panel's last; the whole panel was closed.
    Panel,
}

/// Closes every session in `session_ids` (one tab's panes). Returns once
/// the panel was closed (last tab) or the tab was removed.
#[cfg(feature = "terminal-runtime")]
fn close_terminal_tab_by_sessions(panel_id: &str, session_ids: &[u64]) {
    for &session_id in session_ids {
        if close_pane_session(panel_id, session_id) {
            // Panel closed; remaining ids belonged to the now-gone panel.
            return;
        }
    }
}

/// Stops the poll thread, terminates all sessions, and clears the panel's
/// input handler and grid store. The caller hides the panel window.
#[cfg(feature = "terminal-runtime")]
fn shutdown_windows_terminal_panel_state(panel_id: &str) {
    terminal_automation_remove_workspace(panel_id);
    lingxia_windows_contract::clear_host_panel_input_handler(panel_id);
    #[cfg(feature = "shell-chrome")]
    close_terminal_search(panel_id);
    #[cfg(feature = "shell-chrome")]
    super::terminal_gpu::drop_panel(panel_id);
    #[cfg(feature = "shell-chrome")]
    super::terminal_grid::clear_panel(panel_id);
    // Bound first: the lock would otherwise be held while the sessions close.
    let panel = windows_terminal_panels().remove(panel_id);
    if let Some(panel) = panel {
        panel.stop.store(true, Ordering::Release);
        for tab in panel.tabs {
            for session_id in tab.sessions() {
                #[cfg(feature = "shell-chrome")]
                super::terminal_grid::clear_session(session_id);
                #[cfg(feature = "shell-chrome")]
                if let Some(remainders) = TERMINAL_WHEEL_REMAINDERS.get() {
                    remainders
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .remove(&session_id);
                }
                lingxia::terminal::close_session(session_id);
            }
        }
    }
}

#[cfg(feature = "terminal-runtime")]
pub(super) fn destroy_windows_terminal_panel(panel_id: &str) {
    shutdown_windows_terminal_panel_state(panel_id);
    lingxia::terminal::forget(panel_id);
    crate::window_host::remove_interactive_host_panel(panel_id);
}

// ---- Pane layout query (used by the grid painter) ----

/// One pane's placement within the panel body, in host client coordinates.
/// Only the terminal-runtime grid painter consumes these.
#[cfg(all(feature = "shell-chrome", feature = "terminal-runtime"))]
pub(super) struct PaneFrame {
    pub(super) session_id: u64,
    pub(super) rect: RECT,
    pub(super) focused: bool,
}

/// Lays out the active tab's panes within `body` (host client coordinates)
/// and returns each pane's rect plus whether it is the focused pane. Empty
/// when the panel has no terminal state yet.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(super) fn active_pane_frames(panel_id: &str, body: RECT) -> Vec<PaneFrame> {
    let panels = windows_terminal_panels();
    let Some(tab) = panels.get(panel_id).and_then(|panel| panel.active_tab()) else {
        return Vec::new();
    };
    tab.layout(body)
        .into_iter()
        .map(|(session_id, rect)| PaneFrame {
            session_id,
            rect,
            focused: session_id == tab.focused,
        })
        .collect()
}

/// Session id of the active tab's focused pane, used by the chrome painter
/// to pick the card's surface background and fallback body text.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(super) fn focused_session(panel_id: &str) -> Option<u64> {
    let panels = windows_terminal_panels();
    panels
        .get(panel_id)
        .and_then(|panel| panel.active_tab())
        .map(|tab| tab.focused)
}

/// Without the terminal runtime there is no focused pane.
#[cfg(all(not(feature = "terminal-runtime"), feature = "shell-chrome"))]
pub(super) fn focused_session(_panel_id: &str) -> Option<u64> {
    None
}

// ---- Pane drag (moving an existing session within the active tab) ----

/// Hit target at the top center of each pane. The painter draws three dots
/// inside this rect so the control stays easy to grab without looking
/// heavy over terminal content.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(super) fn pane_drag_handle_rect(rect: RECT) -> RECT {
    let width = px(44).min((rect.right - rect.left).max(0));
    let left = rect.left + ((rect.right - rect.left - width) / 2).max(0);
    RECT {
        left,
        top: rect.top + px(2),
        right: left + width,
        bottom: (rect.top + px(14)).min(rect.bottom),
    }
}

/// Trailing-edge close target for a split pane. It deliberately stays clear
/// of the centered drag handle so each control has one unambiguous action.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(super) fn pane_close_button_rect(rect: RECT) -> RECT {
    let (size, inset) = (px(24), px(4));
    RECT {
        left: (rect.right - inset - size).max(rect.left),
        top: (rect.top + inset).min(rect.bottom),
        right: (rect.right - inset).max(rect.left),
        bottom: (rect.top + inset + size).min(rect.bottom),
    }
}

/// Top-edge reveal zone for a split pane's drag and close controls.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(super) fn pane_controls_hover_rect(rect: RECT) -> RECT {
    RECT {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: (rect.top + px(32)).min(rect.bottom),
    }
}

/// Pane top edge under the pointer, used to invalidate hover-only split
/// controls when the pointer enters, leaves, or crosses a pane boundary.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(crate) fn pane_hover_rect(panel_id: &str, x: i32, y: i32) -> Option<RECT> {
    let body = super::terminal_grid::panel_body_rect(panel_id)?;
    let frames = active_pane_frames(panel_id, body);
    (frames.len() > 1)
        .then(|| {
            frames
                .into_iter()
                .map(|frame| pane_controls_hover_rect(frame.rect))
                .find(|rect| point_in_rect(*rect, x, y))
        })
        .flatten()
}

/// Closes the exact split pane under the pointer. A lone pane keeps its close
/// action in the tab strip, matching the split controls on macOS.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(crate) fn close_pane_at(panel_id: &str, x: i32, y: i32) -> bool {
    let Some(body) = super::terminal_grid::panel_body_rect(panel_id) else {
        return false;
    };
    let frames = active_pane_frames(panel_id, body);
    if frames.len() <= 1 {
        return false;
    }
    let Some(session_id) = frames
        .into_iter()
        .find(|frame| point_in_rect(pane_close_button_rect(frame.rect), x, y))
        .map(|frame| frame.session_id)
    else {
        return false;
    };
    ask_to_close(panel_id, vec![session_id]);
    true
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
#[derive(Clone)]
struct ActivePaneDrag {
    panel_id: String,
    source: u64,
    target: Option<(u64, SplitDir)>,
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
static ACTIVE_PANE_DRAG: OnceLock<Mutex<Option<ActivePaneDrag>>> = OnceLock::new();

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn active_pane_drag() -> std::sync::MutexGuard<'static, Option<ActivePaneDrag>> {
    ACTIVE_PANE_DRAG
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn point_in_rect(rect: RECT, x: i32, y: i32) -> bool {
    x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn pane_drop_direction(rect: RECT, x: i32, y: i32, current: Option<SplitDir>) -> Option<SplitDir> {
    let width = (rect.right - rect.left).max(1) as f64;
    let height = (rect.bottom - rect.top).max(1) as f64;
    let x = (f64::from(x - rect.left) / width).clamp(0.0, 1.0);
    let y = (f64::from(y - rect.top) / height).clamp(0.0, 1.0);
    let candidates = [
        (x, SplitDir::Left),
        (1.0 - x, SplitDir::Right),
        (y, SplitDir::Up),
        (1.0 - y, SplitDir::Down),
    ];
    let nearest = candidates
        .into_iter()
        .min_by(|left, right| left.0.total_cmp(&right.0))?;
    const DROP_ZONE: f64 = 0.35;
    const HYSTERESIS: f64 = 0.06;
    if let Some(current) = current
        && let Some((current_distance, _)) = candidates
            .into_iter()
            .find(|(_, direction)| *direction == current)
        && current_distance <= DROP_ZONE + HYSTERESIS
        && (nearest.0 > DROP_ZONE || nearest.0 + HYSTERESIS >= current_distance)
    {
        return Some(current);
    }
    (nearest.0 <= DROP_ZONE).then_some(nearest.1)
}

/// Returns whether the pointer is over a pane's drag handle. Handles only
/// exist once a tab is split; dragging a lone pane has no destination.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(crate) fn pane_drag_handle_at(panel_id: &str, x: i32, y: i32) -> bool {
    let Some(body) = super::terminal_grid::panel_body_rect(panel_id) else {
        return false;
    };
    let frames = active_pane_frames(panel_id, body);
    frames.len() > 1
        && frames
            .into_iter()
            .any(|frame| point_in_rect(pane_drag_handle_rect(frame.rect), x, y))
}

/// Begins moving the pane whose top-center handle is under the pointer.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(crate) fn begin_pane_drag(panel_id: &str, x: i32, y: i32) -> bool {
    let Some(body) = super::terminal_grid::panel_body_rect(panel_id) else {
        return false;
    };
    let frames = active_pane_frames(panel_id, body);
    if frames.len() <= 1 {
        return false;
    }
    let Some(source) = frames
        .into_iter()
        .find(|frame| point_in_rect(pane_drag_handle_rect(frame.rect), x, y))
        .map(|frame| frame.session_id)
    else {
        return false;
    };
    *active_pane_drag() = Some(ActivePaneDrag {
        panel_id: panel_id.to_string(),
        source,
        target: None,
    });
    invalidate_panel(panel_id);
    true
}

/// Tracks the drop edge under the pointer while the host owns mouse capture.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(crate) fn update_pane_drag(x: i32, y: i32) -> bool {
    let Some((panel_id, source, previous)) = active_pane_drag()
        .as_ref()
        .map(|drag| (drag.panel_id.clone(), drag.source, drag.target))
    else {
        return false;
    };
    let target = super::terminal_grid::panel_body_rect(&panel_id).and_then(|body| {
        active_pane_frames(&panel_id, body)
            .into_iter()
            .find(|frame| frame.session_id != source && point_in_rect(frame.rect, x, y))
            .and_then(|frame| {
                let current = previous
                    .filter(|(target, _)| *target == frame.session_id)
                    .map(|(_, direction)| direction);
                pane_drop_direction(frame.rect, x, y, current)
                    .map(|direction| (frame.session_id, direction))
            })
    });
    if target != previous {
        if let Some(drag) = active_pane_drag().as_mut() {
            drag.target = target;
        }
        invalidate_panel(&panel_id);
    }
    true
}

/// Ends the active pane drag. A valid drop rewrites only the pane tree; the
/// source session id, PTY process, scrollback, and title state stay intact.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(crate) fn end_pane_drag(commit: bool) -> bool {
    let Some(drag) = active_pane_drag().take() else {
        return false;
    };
    let moved = if commit {
        drag.target.is_some_and(|(target, direction)| {
            let mut panels = windows_terminal_panels();
            let Some(tab) = panels
                .get_mut(&drag.panel_id)
                .and_then(|panel| panel.active_tab_mut())
            else {
                return false;
            };
            if tab.root.move_leaf(drag.source, target, direction) {
                tab.focused = drag.source;
                true
            } else {
                false
            }
        })
    } else {
        false
    };
    invalidate_panel(&drag.panel_id);
    if moved {
        publish_tab_strip(&drag.panel_id);
        publish_active_snapshot(&drag.panel_id);
    }
    true
}

/// Current drag source, plus the directional half-pane drop indicator.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(super) fn pane_drag_visuals(panel_id: &str, body: RECT) -> (Option<u64>, Option<RECT>) {
    let Some(drag) = active_pane_drag()
        .as_ref()
        .filter(|drag| drag.panel_id == panel_id)
        .cloned()
    else {
        return (None, None);
    };
    let indicator = drag.target.and_then(|(target, direction)| {
        active_pane_frames(panel_id, body)
            .into_iter()
            .find(|frame| frame.session_id == target)
            .map(|frame| pane_drop_rect(frame.rect, direction))
    });
    (Some(drag.source), indicator)
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn pane_drop_rect(rect: RECT, direction: SplitDir) -> RECT {
    match direction {
        SplitDir::Left => RECT {
            right: rect.left + (rect.right - rect.left) / 2,
            ..rect
        },
        SplitDir::Right => RECT {
            left: rect.left + (rect.right - rect.left) / 2,
            ..rect
        },
        SplitDir::Up => RECT {
            bottom: rect.top + (rect.bottom - rect.top) / 2,
            ..rect
        },
        SplitDir::Down => RECT {
            top: rect.top + (rect.bottom - rect.top) / 2,
            ..rect
        },
    }
}

#[cfg(all(not(feature = "terminal-runtime"), feature = "shell-chrome"))]
pub(crate) fn pane_drag_handle_at(_panel_id: &str, _x: i32, _y: i32) -> bool {
    false
}

#[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
pub(crate) fn pane_hover_rect(
    _panel_id: &str,
    _x: i32,
    _y: i32,
) -> Option<windows::Win32::Foundation::RECT> {
    None
}

#[cfg(not(all(feature = "terminal-runtime", feature = "shell-chrome")))]
pub(crate) fn close_pane_at(_panel_id: &str, _x: i32, _y: i32) -> bool {
    false
}

#[cfg(all(not(feature = "terminal-runtime"), feature = "shell-chrome"))]
pub(crate) fn begin_pane_drag(_panel_id: &str, _x: i32, _y: i32) -> bool {
    false
}

#[cfg(all(not(feature = "terminal-runtime"), feature = "shell-chrome"))]
pub(crate) fn update_pane_drag(_x: i32, _y: i32) -> bool {
    false
}

#[cfg(all(not(feature = "terminal-runtime"), feature = "shell-chrome"))]
pub(crate) fn end_pane_drag(_commit: bool) -> bool {
    false
}

// ---- Divider drag (resizing split ratios) ----

/// The split divider currently being dragged via the window proc's capture
/// loop.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
struct ActiveDivider {
    panel_id: String,
    /// Descent path (false = first child, true = second) to the Split node.
    path: Vec<bool>,
    /// Rect of the split node being divided (for ratio math).
    bounds: RECT,
    /// Whether the divider is vertical (a `Cols` split 鈫?horizontal drag).
    vertical: bool,
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
static ACTIVE_DIVIDER: OnceLock<Mutex<Option<ActiveDivider>>> = OnceLock::new();

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn active_divider() -> std::sync::MutexGuard<'static, Option<ActiveDivider>> {
    ACTIVE_DIVIDER
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Extra grab tolerance around the thin divider gap.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn divider_grab() -> i32 {
    px(3)
}

/// Collects each split's draggable divider as `(hit_rect, vertical, bounds,
/// path)` over the laid-out tree.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn collect_dividers(
    node: &PaneNode,
    rect: RECT,
    path: &mut Vec<bool>,
    out: &mut Vec<(RECT, bool, RECT, Vec<bool>)>,
) {
    if let PaneNode::Split {
        orient,
        ratio,
        first,
        second,
    } = node
    {
        let (r1, r2) = split_rect(rect, *orient, *ratio);
        let vertical = matches!(orient, PaneOrientation::Cols);
        let hit = if vertical {
            RECT {
                left: r1.right - divider_grab(),
                top: rect.top,
                right: r2.left + divider_grab(),
                bottom: rect.bottom,
            }
        } else {
            RECT {
                left: rect.left,
                top: r1.bottom - divider_grab(),
                right: rect.right,
                bottom: r2.top + divider_grab(),
            }
        };
        out.push((hit, vertical, rect, path.clone()));
        path.push(false);
        collect_dividers(first, r1, path, out);
        path.pop();
        path.push(true);
        collect_dividers(second, r2, path, out);
        path.pop();
    }
}

#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn divider_under(panel_id: &str, x: i32, y: i32) -> Option<(bool, RECT, Vec<bool>)> {
    let body = super::terminal_grid::panel_body_rect(panel_id)?;
    let panels = windows_terminal_panels();
    let tab = panels.get(panel_id).and_then(|panel| panel.active_tab())?;
    if tab.zoomed_pane().is_some() {
        return None;
    }
    let mut dividers = Vec::new();
    collect_dividers(&tab.root, body, &mut Vec::new(), &mut dividers);
    dividers
        .into_iter()
        .find(|(hit, ..)| x >= hit.left && x < hit.right && y >= hit.top && y < hit.bottom)
        .map(|(_, vertical, bounds, path)| (vertical, bounds, path))
}

/// Whether a divider sits under `(x, y)` in the active tab, and its
/// orientation (`Some(true)` = vertical). The window proc uses this for the
/// resize cursor.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(crate) fn divider_orientation_at(panel_id: &str, x: i32, y: i32) -> Option<bool> {
    divider_under(panel_id, x, y).map(|(vertical, ..)| vertical)
}

/// Begins dragging the divider under `(x, y)`. Returns `Some(vertical)` when
/// one was hit (driven by the window proc's capture loop).
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(crate) fn begin_divider_drag(panel_id: &str, x: i32, y: i32) -> Option<bool> {
    let (vertical, bounds, path) = divider_under(panel_id, x, y)?;
    *active_divider() = Some(ActiveDivider {
        panel_id: panel_id.to_string(),
        path,
        bounds,
        vertical,
    });
    Some(vertical)
}

/// Updates the dragged divider's ratio from the cursor position and repaints.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(crate) fn update_divider_drag(x: i32, y: i32) {
    let (panel_id, path, ratio) = {
        let guard = active_divider();
        let Some(divider) = guard.as_ref() else {
            return;
        };
        let ratio = if divider.vertical {
            let span = (divider.bounds.right - divider.bounds.left) as f32;
            if span <= 0.0 {
                return;
            }
            (x - divider.bounds.left) as f32 / span
        } else {
            let span = (divider.bounds.bottom - divider.bounds.top) as f32;
            if span <= 0.0 {
                return;
            }
            (y - divider.bounds.top) as f32 / span
        };
        (
            divider.panel_id.clone(),
            divider.path.clone(),
            ratio.clamp(0.05, 0.95),
        )
    };
    {
        let mut panels = windows_terminal_panels();
        let Some(tab) = panels
            .get_mut(&panel_id)
            .and_then(|panel| panel.active_tab_mut())
        else {
            return;
        };
        if let Some(PaneNode::Split {
            ratio: node_ratio, ..
        }) = node_at_path_mut(&mut tab.root, &path)
        {
            *node_ratio = ratio;
        }
    }
    // Repaint with the new layout; the poll loop resizes each pane's PTY to
    // its new rect within a couple of ticks.
    invalidate_panel(&panel_id);
}

/// Ends the divider drag.
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
pub(crate) fn end_divider_drag() {
    *active_divider() = None;
}

/// Navigates to the node at `path` (false = first child, true = second).
#[cfg(all(feature = "terminal-runtime", feature = "shell-chrome"))]
fn node_at_path_mut<'a>(mut node: &'a mut PaneNode, path: &[bool]) -> Option<&'a mut PaneNode> {
    for &second in path {
        match node {
            PaneNode::Split {
                first, second: sec, ..
            } => {
                node = if second { sec } else { first };
            }
            PaneNode::Leaf(_) => return None,
        }
    }
    Some(node)
}

// ---- Divider drag: no-op stubs without the terminal runtime ----

#[cfg(all(not(feature = "terminal-runtime"), feature = "shell-chrome"))]
pub(crate) fn divider_orientation_at(_panel_id: &str, _x: i32, _y: i32) -> Option<bool> {
    None
}

#[cfg(all(not(feature = "terminal-runtime"), feature = "shell-chrome"))]
pub(crate) fn begin_divider_drag(_panel_id: &str, _x: i32, _y: i32) -> Option<bool> {
    None
}

#[cfg(all(not(feature = "terminal-runtime"), feature = "shell-chrome"))]
pub(crate) fn update_divider_drag(_x: i32, _y: i32) {}

#[cfg(all(not(feature = "terminal-runtime"), feature = "shell-chrome"))]
pub(crate) fn end_divider_drag() {}

// ---- Publishing to the webview/shell layers ----

/// Pushes the panel's tab strip (id/title/active) to the webview layer
/// when it differs from the last published strip.
#[cfg(feature = "terminal-runtime")]
fn publish_tab_strip(panel_id: &str) {
    let (strip, active_title) = {
        let mut panels = windows_terminal_panels();
        let Some(panel) = panels.get_mut(panel_id) else {
            return;
        };
        let active = panel.active;
        let strip: Vec<WindowsHostPanelTab> = panel
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| WindowsHostPanelTab {
                id: tab.id,
                title: tab.display_title(),
                active: index == active,
                status: tab.status,
                progress: tab.progress,
            })
            .collect();
        if strip == panel.published_tabs {
            return;
        }
        panel.published_tabs = strip.clone();
        let active_title = strip
            .iter()
            .find(|tab| tab.active)
            .map(|tab| tab.title.clone());
        (strip, active_title)
    };
    lingxia_windows_contract::set_host_panel_tabs(panel_id, strip);
    if let Some(title) = active_title {
        super::runtime::on_terminal_panel_active_title_changed(panel_id, &title);
    }
}

/// A tab whose shell gives no title is called by our own word, in the language of the app.
#[cfg(feature = "terminal-runtime")]
pub(super) fn rename_untitled_tabs() {
    let panels: Vec<String> = windows_terminal_panels().keys().cloned().collect();
    for panel_id in panels {
        publish_tab_strip(&panel_id);
    }
}

#[cfg(not(feature = "terminal-runtime"))]
pub(super) fn rename_untitled_tabs() {}

/// Publishes the active tab's pane snapshots immediately (tab switches and
/// structural changes shouldn't wait for the next poll tick).
#[cfg(feature = "terminal-runtime")]
fn publish_active_snapshot(panel_id: &str) {
    #[cfg(feature = "shell-chrome")]
    follow_terminal_search(panel_id);
    let sessions: Vec<u64> = {
        let panels = windows_terminal_panels();
        let Some(tab) = panels.get(panel_id).and_then(|panel| panel.active_tab()) else {
            return;
        };
        tab.sessions()
    };
    let mut changed = false;
    for session_id in sessions {
        changed |= publish_session_frame(panel_id, session_id);
    }
    // An idle session hands back "unchanged" and there is nothing to repaint;
    // invalidating anyway would put the whole grid through the GPU for output
    // that never arrived.
    if changed {
        invalidate_panel(panel_id);
    }
}

/// Pulls whatever changed since the store's generation. Returns whether the
/// pane needs repainting.
#[cfg(feature = "terminal-runtime")]
fn publish_session_frame(panel_id: &str, session_id: u64) -> bool {
    let since = super::terminal_grid::session_generation(session_id);
    let image_since = super::terminal_grid::session_image_generation(session_id);
    let update = lingxia_terminal::terminal_render_data(session_id, since, image_since);
    let (scrollbar, exited) =
        lingxia_terminal::terminal_view_state(session_id).unwrap_or((None, false));
    let view_changed = super::terminal_grid::set_session_view_state(session_id, scrollbar, exited);
    match update {
        Some((frame, images)) => {
            let frame = match frame {
                lingxia_terminal::TerminalFrameUpdate::Changed(frame) => Some(*frame),
                lingxia_terminal::TerminalFrameUpdate::Unchanged { .. } => None,
            };
            let changed = frame.is_some() || images.changed;
            let reflowed = super::terminal_grid::set_session_render(
                session_id,
                frame,
                images.changed.then_some(images),
            );
            #[cfg(feature = "shell-chrome")]
            if reflowed {
                search_again(panel_id, session_id);
            }
            #[cfg(not(feature = "shell-chrome"))]
            let _ = (reflowed, panel_id);
            changed || view_changed
        }
        // The grid is untouched, but the scrollbar or the child's exit still
        // has to reach the screen.
        _ => view_changed,
    }
}

/// Repaints the panel window (the chrome redraws every active pane).
#[cfg(feature = "terminal-runtime")]
pub(super) fn invalidate_panel(panel_id: &str) {
    lingxia_windows_contract::invalidate_host_panel(panel_id);
}

/// Without the shell chrome there is no grid painter; flatten the focused
/// pane's snapshot to the panel's plain body text as before.
#[cfg(all(feature = "terminal-runtime", not(feature = "shell-chrome")))]
fn publish_windows_terminal_snapshot(panel_id: &str, session_id: u64, snapshot: TerminalSnapshot) {
    // Only the focused session drives the (single) plain-text body.
    if active_session_id(panel_id) == Some(session_id) {
        let _ = lingxia_windows_contract::update_host_panel_body(
            panel_id,
            &windows_terminal_snapshot_body(&snapshot),
        );
    }
}

#[cfg(feature = "terminal-runtime")]
fn windows_terminal_snapshot_body(snapshot: &TerminalSnapshot) -> String {
    let mut lines = snapshot.lines.as_slice();
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines = &lines[..lines.len() - 1];
    }
    if lines.is_empty() {
        let title = snapshot
            .title
            .as_deref()
            .or(snapshot.process_title.as_deref())
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .unwrap_or("terminal");
        title.to_string()
    } else {
        lines.join("\n")
    }
}

#[cfg(all(test, feature = "terminal-runtime"))]
mod tests {
    #[cfg(windows)]
    use super::create_panel_session;
    use super::stable_tab_title;
    #[cfg(feature = "shell-chrome")]
    use super::{
        PaneNode, PaneOrientation, SplitDir, pane_close_button_rect, pane_controls_hover_rect,
        pane_drag_handle_rect, pane_drop_direction, point_in_rect,
    };
    #[cfg(windows)]
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
    #[cfg(feature = "shell-chrome")]
    use windows::Win32::Foundation::RECT;

    #[test]
    fn stable_process_title_ignores_animated_terminal_title() {
        assert_eq!(stable_tab_title(Some("codex"), Some("⠋ Working")), "codex");
        assert_eq!(stable_tab_title(Some("codex"), Some("⠙ Working")), "codex");
    }

    #[test]
    fn terminal_title_is_only_a_non_empty_fallback() {
        assert_eq!(stable_tab_title(None, Some("vim")), "vim");
        assert_eq!(stable_tab_title(Some("  "), Some("vim")), "vim");
        assert_eq!(stable_tab_title(Some("  "), Some("  ")), "");
    }

    #[cfg(windows)]
    #[test]
    fn panel_sessions_can_inherit_an_active_terminal_directory() {
        let fixture_id = format!(
            "terminal-cwd-inheritance-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        );
        let directory = std::env::temp_dir().join(&fixture_id);
        std::fs::create_dir_all(&directory).unwrap();
        let expected = directory.canonicalize().unwrap();
        let source = lingxia_terminal::terminal_create_at(80, 24, Some(&expected));
        if source == 0 {
            let _ = std::fs::remove_dir_all(&directory);
            panic!("source terminal failed to start");
        }

        // A shell just started may not report its directory yet, and the new session reads it once.
        let source_ready = wait_for_directory(source, &expected);
        let inherited = create_panel_session(&fixture_id, Some(source), None);
        let directory_inherited = inherited != 0 && wait_for_directory(inherited, &expected);

        lingxia_terminal::terminal_close(source);
        if inherited != 0 {
            lingxia_terminal::terminal_close(inherited);
        }
        let _ = std::fs::remove_dir_all(&directory);
        assert!(source_ready, "source never reported {expected:?}");
        assert!(
            directory_inherited,
            "new session did not inherit {expected:?}"
        );
    }

    #[cfg(windows)]
    fn wait_for_directory(session_id: u64, expected: &std::path::Path) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            let current = lingxia_terminal::terminal_current_directory(session_id)
                .and_then(|path| path.canonicalize().ok());
            if current.as_deref() == Some(expected) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        false
    }

    #[cfg(feature = "shell-chrome")]
    #[test]
    fn moving_a_pane_preserves_its_session_and_collapses_the_old_split() {
        let mut root = PaneNode::Leaf(1);
        assert!(root.split(1, 2, SplitDir::Right));
        assert!(root.split(2, 3, SplitDir::Down));

        assert!(root.move_leaf(3, 1, SplitDir::Left));

        assert_eq!(describe(&root), "cols(cols(3,1),2)");
        let mut sessions = Vec::new();
        root.collect(&mut sessions);
        assert_eq!(sessions, [3, 1, 2]);
    }

    #[cfg(feature = "shell-chrome")]
    #[cfg(feature = "shell-chrome")]
    #[test]
    fn keys_go_to_the_pane_beside_and_move_the_divider_around_it() {
        use super::{layout_node, pane_beside};

        // 1 | 2 over 3
        let mut root = PaneNode::Leaf(1);
        assert!(root.split(1, 2, SplitDir::Right));
        assert!(root.split(2, 3, SplitDir::Down));
        let body = RECT {
            left: 0,
            top: 0,
            right: 1000,
            bottom: 600,
        };
        let mut frames = Vec::new();
        layout_node(&root, body, &mut frames);
        assert_eq!(pane_beside(&frames, 3, SplitDir::Up), Some(2));
        assert_eq!(pane_beside(&frames, 3, SplitDir::Left), Some(1));
        assert_eq!(pane_beside(&frames, 1, SplitDir::Left), None);
        assert!(matches!(
            pane_beside(&frames, 1, SplitDir::Right),
            Some(2 | 3)
        ));

        let ratio = |node: &PaneNode| match node {
            PaneNode::Split { ratio, .. } => *ratio,
            PaneNode::Leaf(_) => 0.0,
        };
        let before = ratio(&root);
        assert!(root.move_divider(3, SplitDir::Left));
        assert!(ratio(&root) < before);
        assert!(!root.move_divider(1, SplitDir::Up));
    }

    #[test]
    fn pane_drop_direction_is_normalized_and_has_a_center_dead_zone() {
        let wide = RECT {
            left: 0,
            top: 0,
            right: 1_000,
            bottom: 200,
        };
        assert_eq!(
            pane_drop_direction(wide, 100, 100, None),
            Some(SplitDir::Left)
        );
        assert_eq!(pane_drop_direction(wide, 500, 20, None), Some(SplitDir::Up));
        assert_eq!(pane_drop_direction(wide, 500, 100, None), None);

        let tall = RECT {
            left: 0,
            top: 0,
            right: 200,
            bottom: 1_000,
        };
        assert_eq!(
            pane_drop_direction(tall, 100, 100, None),
            Some(SplitDir::Up)
        );
    }

    #[cfg(feature = "shell-chrome")]
    #[test]
    fn pane_drop_direction_keeps_the_current_edge_near_a_boundary() {
        let square = RECT {
            left: 0,
            top: 0,
            right: 100,
            bottom: 100,
        };
        assert_eq!(
            pane_drop_direction(square, 34, 34, Some(SplitDir::Up)),
            Some(SplitDir::Up)
        );
        assert_eq!(
            pane_drop_direction(square, 20, 34, Some(SplitDir::Up)),
            Some(SplitDir::Left)
        );
    }

    #[cfg(feature = "shell-chrome")]
    #[test]
    fn pane_close_stays_at_trailing_edge_clear_of_drag_handle() {
        let pane = RECT {
            left: 20,
            top: 40,
            right: 420,
            bottom: 300,
        };
        let close = pane_close_button_rect(pane);
        let drag = pane_drag_handle_rect(pane);
        assert_eq!(close.right, pane.right - 4);
        assert!(close.left >= drag.right);
        assert!(close.top >= pane.top);
        assert!(close.bottom <= pane.bottom);
    }

    #[cfg(feature = "shell-chrome")]
    #[test]
    fn pane_controls_reveal_zone_is_limited_to_the_top_edge() {
        let pane = RECT {
            left: 20,
            top: 40,
            right: 420,
            bottom: 300,
        };
        let hover = pane_controls_hover_rect(pane);
        assert_eq!(hover.left, pane.left);
        assert_eq!(hover.top, pane.top);
        assert_eq!(hover.right, pane.right);
        assert_eq!(hover.bottom, pane.top + 32);
        assert!(point_in_rect(hover, 200, pane.top + 31));
        assert!(!point_in_rect(hover, 200, pane.top + 32));
    }

    #[cfg(feature = "shell-chrome")]
    fn describe(node: &PaneNode) -> String {
        match node {
            PaneNode::Leaf(id) => id.to_string(),
            PaneNode::Split {
                orient,
                first,
                second,
                ..
            } => format!(
                "{}({},{})",
                match orient {
                    PaneOrientation::Cols => "cols",
                    PaneOrientation::Rows => "rows",
                },
                describe(first),
                describe(second)
            ),
        }
    }
}
