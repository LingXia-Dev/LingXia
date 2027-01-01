//! The tabs and panes of each terminal, to open them again after the app has quit.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};

const VERSION: u32 = 1;
const DIRECTORY: &str = "terminal-sessions";
/// A crash loses no more than this.
const INTERVAL: Duration = Duration::from_secs(30);
/// Text kept of each pane, in bytes.
const TEXT: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    pub tabs: Vec<Tab>,
    pub active: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tab {
    /// Set by the user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The pane the user was in.
    pub focused: u64,
    pub root: Node,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged, rename_all = "camelCase")]
pub enum Node {
    /// A session of an open terminal; of one to open again, what [`Opening::restored`] takes.
    ///
    /// [`Opening::restored`]: crate::terminal::Opening::restored
    Pane { pane: u64 },
    Split {
        /// The panes are side by side.
        vertical: bool,
        /// The first one's part.
        ratio: f64,
        first: Box<Node>,
        second: Box<Node>,
    },
}

impl Layout {
    fn panes_mut(&mut self, mut change: impl FnMut(&mut u64)) {
        fn walk(node: &mut Node, change: &mut impl FnMut(&mut u64)) {
            match node {
                Node::Pane { pane } => change(pane),
                Node::Split { first, second, .. } => {
                    walk(first, change);
                    walk(second, change);
                }
            }
        }
        for tab in &mut self.tabs {
            change(&mut tab.focused);
            walk(&mut tab.root, &mut change);
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SavedPane {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<String>,
    pub state: lingxia_terminal::TerminalRestoreState,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    version: u32,
    layout: Layout,
    /// What the layout numbers.
    panes: Vec<SavedPane>,
}

#[derive(Default)]
struct State {
    /// By surface.
    open: HashMap<String, Layout>,
    /// The name each open surface is kept under.
    names: HashMap<String, String>,
    /// Panes about to be opened.
    waiting: HashMap<u64, SavedPane>,
    next: u64,
    /// The text last written under each name.
    written: HashMap<String, String>,
    /// The app is quitting: terminals that close now are to come back.
    quitting: bool,
}

fn state() -> MutexGuard<'static, State> {
    static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn wanted() -> bool {
    super::terminal_config_impl::app_data_dir()
        .is_some_and(|data| lingxia_terminal_config::runtime::restores_tabs(&data))
}

fn directory() -> Option<PathBuf> {
    let data = super::terminal_config_impl::app_data_dir()?;
    Some(lingxia_host_config::app_state_file(&data, DIRECTORY))
}

fn file(directory: &Path, name: &str) -> PathBuf {
    /// A file name has at most 255 characters.
    const LONGEST: usize = 200;

    let mut file: String = name
        .bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'0'..=b'9' | b'-' => char::from(byte).to_string(),
            byte => format!("_{byte:02x}"),
        })
        .collect();
    if file.len() > LONGEST {
        // No other name has two of these in a row.
        file = format!("__{}", base32(name.as_bytes()));
    }
    directory.join(format!("{file}.json"))
}

/// Without capitals, which some file systems take for small letters.
fn base32(bytes: &[u8]) -> String {
    let digit = |value: u32| char::from(b"abcdefghijklmnopqrstuvwxyz234567"[value as usize & 31]);
    let (mut text, mut held, mut bits) = (String::new(), 0u32, 0);
    for byte in bytes {
        held = (held << 8 | u32::from(*byte)) & 0xfff;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            text.push(digit(held >> bits));
        }
    }
    if bits > 0 {
        text.push(digit(held << (5 - bits)));
    }
    text
}

/// The name a terminal is found under again: its key. Of those without one only the first open
/// has a name, as nothing tells them apart tomorrow.
fn name(state: &mut State, surface: &str, key: Option<String>) -> Option<String> {
    if let Some(name) = state.names.get(surface) {
        return Some(name.clone());
    }
    let name = match key {
        Some(key) => format!("key-{key}"),
        None => "default".to_string(),
    };
    if state.names.values().any(|used| *used == name) {
        return None;
    }
    state.names.insert(surface.to_string(), name.clone());
    Some(name)
}

/// The tabs `surface` had when the app quit, if the user wants them back.
pub fn restore(surface: &str) -> Option<Layout> {
    let directory = directory()?;
    if !wanted() {
        let _ = std::fs::remove_dir_all(&directory);
        return None;
    }
    let key = lxapp::shell_surface_key(surface);
    let mut state = state();
    let name = name(&mut state, surface, key)?;
    if state.open.contains_key(surface) {
        return None;
    }
    let text = std::fs::read_to_string(file(&directory, &name)).ok()?;
    let saved: Saved = serde_json::from_str(&text).ok()?;
    admit(&mut state, saved)
}

fn admit(state: &mut State, saved: Saved) -> Option<Layout> {
    let Saved {
        version,
        mut layout,
        panes,
    } = saved;
    let mut known = !layout.tabs.is_empty();
    layout.panes_mut(|pane| known &= *pane < panes.len() as u64);
    if version != VERSION || !known || panes.iter().any(|pane| pane.state.validate().is_err()) {
        return None;
    }
    layout.active = layout.active.min(layout.tabs.len() - 1);
    // 0 stands for none.
    let first = state.next + 1;
    state.next += panes.len() as u64;
    layout.panes_mut(|pane| *pane += first);
    state.waiting.extend((first..).zip(panes));
    Some(layout)
}

pub(crate) fn take(pane: u64) -> Option<SavedPane> {
    state().waiting.remove(&pane)
}

/// Says which tabs and panes a terminal has now.
pub fn set_layout(surface: &str, layout: Layout) {
    static SAVER: std::sync::Once = std::sync::Once::new();
    let key = lxapp::shell_surface_key(surface);
    let mut state = state();
    if state.quitting || layout.tabs.is_empty() || name(&mut state, surface, key).is_none() {
        return;
    }
    state.open.insert(surface.to_string(), layout);
    drop(state);
    SAVER.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("lingxia-terminal-sessions".to_string())
            .spawn(|| {
                loop {
                    std::thread::sleep(INTERVAL);
                    save();
                }
            });
    });
}

/// The user closed the terminal: it does not come back.
pub fn forget(surface: &str) {
    let mut state = state();
    if state.quitting {
        return;
    }
    state.open.remove(surface);
    let Some(name) = state.names.remove(surface) else {
        return;
    };
    state.written.remove(&name);
    if let Some(directory) = directory() {
        let _ = std::fs::remove_file(file(&directory, &name));
    }
}

/// Saves what is open, for the last time.
pub fn quit() {
    save();
    state().quitting = true;
}

fn save() {
    let Some(directory) = directory() else {
        return;
    };
    // Held, so that no terminal closed meanwhile is written after it was forgotten.
    let mut state = state();
    if state.quitting {
        return;
    }
    if !wanted() {
        state.written.clear();
        let _ = std::fs::remove_dir_all(&directory);
        return;
    }
    let surfaces: Vec<String> = state.open.keys().cloned().collect();
    for surface in surfaces {
        let Some(name) = state.names.get(&surface).cloned() else {
            continue;
        };
        let Some(saved) = export(state.open[&surface].clone()) else {
            continue;
        };
        let Ok(text) = serde_json::to_string(&saved) else {
            continue;
        };
        if state.written.get(&name) == Some(&text) {
            continue;
        }
        match write(&directory, &file(&directory, &name), &text) {
            Ok(()) => {
                state.written.insert(name, text);
            }
            Err(error) => log::warn!("a terminal's tabs were not saved: {error}"),
        }
    }
}

fn export(mut layout: Layout) -> Option<Saved> {
    let mut sessions = Vec::new();
    let mut seen = HashSet::new();
    layout.panes_mut(|pane| {
        if seen.insert(*pane) {
            sessions.push(*pane);
        }
    });
    let panes: Option<Vec<SavedPane>> = sessions
        .iter()
        .map(|&id| {
            Some(SavedPane {
                shell: super::terminal_hooks::session_shell(id),
                state: lingxia_terminal::terminal_export_restore_state(id, None, TEXT)?,
            })
        })
        .collect();
    layout.panes_mut(|pane| {
        *pane = sessions
            .iter()
            .position(|session| session == pane)
            .unwrap_or_default() as u64;
    });
    Some(Saved {
        version: VERSION,
        layout,
        panes: panes?,
    })
}

/// What a terminal showed may be secret: only the user can read the file.
pub(crate) fn write(directory: &Path, path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write as _;

    std::fs::create_dir_all(directory)?;
    let new = path.with_extension("new");
    let _ = std::fs::remove_file(&new);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(&new)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&new, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(layout: &str, panes: usize) -> Saved {
        let pane = r#"{"state":{"version":1,"scrollback":["x"],"truncated":false}}"#;
        let panes = vec![pane; panes].join(",");
        let text = format!(r#"{{"version":1,"layout":{layout},"panes":[{panes}]}}"#);
        serde_json::from_str(&text).unwrap()
    }

    const TWO: &str = r#"{"active":7,"tabs":[{"title":"build","focused":1,"root":
        {"vertical":true,"ratio":0.25,"first":{"pane":0},"second":{"pane":1}}}]}"#;

    #[test]
    fn a_saved_layout_opens_each_of_its_panes_once() {
        let mut state = State {
            next: 4,
            ..State::default()
        };
        let layout = admit(&mut state, saved(TWO, 2)).unwrap();
        assert_eq!((layout.active, layout.tabs[0].focused), (0, 6));
        let Node::Split { first, second, .. } = &layout.tabs[0].root else {
            panic!("a split");
        };
        assert_eq!(
            (&**first, &**second),
            (&Node::Pane { pane: 5 }, &Node::Pane { pane: 6 })
        );
        assert!(state.waiting.contains_key(&5) && state.waiting.contains_key(&6));
    }

    #[test]
    fn a_damaged_file_opens_nothing() {
        let mut state = State::default();
        assert!(admit(&mut state, saved(TWO, 1)).is_none());
        assert!(admit(&mut state, saved(r#"{"active":0,"tabs":[]}"#, 0)).is_none());
        assert!(state.waiting.is_empty());
    }

    #[test]
    fn a_name_makes_a_file_of_its_own() {
        let path = |name| file(Path::new("d"), name);
        assert_eq!(path("key-a1"), Path::new("d").join("key-a1.json"));
        assert_ne!(path("a/b"), path("a_b"));
        assert_ne!(path("A"), path("a"));
        assert!(path("../x").starts_with("d"));
        // The longest key there is, in the widest characters.
        let long = |last: &str| file(Path::new("d"), &format!("key-{}{last}", "文".repeat(42)));
        assert!(long("A").file_name().unwrap().len() < 230);
        assert_ne!(long("A"), long("a"));
    }
}
