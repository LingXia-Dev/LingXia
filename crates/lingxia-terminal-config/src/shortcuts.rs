//! Keys that act on the terminal itself instead of reaching the program.

use std::collections::BTreeMap;

macro_rules! actions {
    ($($action:ident, $name:literal, $mac:expr, $other:expr;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum TerminalAction {
            $($action,)*
        }

        impl TerminalAction {
            const ALL: &[Self] = &[$(Self::$action,)*];

            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$action => $name,)*
                }
            }

            fn default_keys(self, mac: bool) -> &'static [&'static str] {
                match self {
                    $(Self::$action => if mac { $mac } else { $other },)*
                }
            }
        }
    };
}

// The name in the settings, and the default keys on macOS and elsewhere, the usual ones first.
actions! {
    NewTab, "newTab", &["cmd+t"], &["ctrl+shift+t"];
    ClosePane, "closePane", &["cmd+w"], &["ctrl+shift+w"];
    NextTab, "nextTab", &["cmd+shift+]"], &["ctrl+tab"];
    PreviousTab, "previousTab", &["cmd+shift+["], &["ctrl+shift+tab"];
    Tab1, "tab1", &["cmd+1"], &["ctrl+alt+1"];
    Tab2, "tab2", &["cmd+2"], &["ctrl+alt+2"];
    Tab3, "tab3", &["cmd+3"], &["ctrl+alt+3"];
    Tab4, "tab4", &["cmd+4"], &["ctrl+alt+4"];
    Tab5, "tab5", &["cmd+5"], &["ctrl+alt+5"];
    Tab6, "tab6", &["cmd+6"], &["ctrl+alt+6"];
    Tab7, "tab7", &["cmd+7"], &["ctrl+alt+7"];
    Tab8, "tab8", &["cmd+8"], &["ctrl+alt+8"];
    LastTab, "lastTab", &["cmd+9"], &["ctrl+alt+9"];
    MoveTabLeft, "moveTabLeft", &["cmd+shift+left"], &[];
    MoveTabRight, "moveTabRight", &["cmd+shift+right"], &[];
    SplitRight, "splitRight", &["cmd+d"], &["alt+shift+="];
    SplitDown, "splitDown", &["cmd+shift+d"], &["alt+shift+-"];
    FocusPaneLeft, "focusPaneLeft", &["cmd+alt+left"], &["ctrl+alt+left"];
    FocusPaneRight, "focusPaneRight", &["cmd+alt+right"], &["ctrl+alt+right"];
    FocusPaneUp, "focusPaneUp", &["cmd+alt+up"], &["ctrl+alt+up"];
    FocusPaneDown, "focusPaneDown", &["cmd+alt+down"], &["ctrl+alt+down"];
    ResizePaneLeft, "resizePaneLeft", &["cmd+ctrl+left"], &["alt+shift+left"];
    ResizePaneRight, "resizePaneRight", &["cmd+ctrl+right"], &["alt+shift+right"];
    ResizePaneUp, "resizePaneUp", &["cmd+ctrl+up"], &["alt+shift+up"];
    ResizePaneDown, "resizePaneDown", &["cmd+ctrl+down"], &["alt+shift+down"];
    ZoomPane, "zoomPane", &["cmd+shift+enter"], &["ctrl+shift+enter"];
    Find, "find", &["cmd+f"], &["ctrl+shift+f"];
    PreviousCommand, "previousCommand", &["cmd+up"], &["ctrl+shift+up"];
    NextCommand, "nextCommand", &["cmd+down"], &["ctrl+shift+down"];
    CopyCommandOutput, "copyCommandOutput", &["cmd+shift+c"], &["ctrl+shift+o"];
    SelectAll, "selectAll", &["cmd+a"], &["ctrl+shift+a"];
    CopyMode, "copyMode", &["cmd+shift+space"], &["ctrl+shift+space"];
    OpenHistory, "openHistory", &["cmd+shift+s"], &["ctrl+shift+s"];
    ScrollPageUp, "scrollPageUp", &["cmd+pageup"], &["ctrl+shift+pageup"];
    ScrollPageDown, "scrollPageDown", &["cmd+pagedown"], &["ctrl+shift+pagedown"];
    ScrollToTop, "scrollToTop", &["cmd+home"], &["ctrl+shift+home"];
    ScrollToBottom, "scrollToBottom", &["cmd+end"], &["ctrl+shift+end"];
    Clear, "clear", &["cmd+k"], &["ctrl+shift+k"];
    Reset, "reset", &[], &[];
    RestartShell, "restartShell", &[], &[];
    IncreaseFontSize, "increaseFontSize", &["cmd+=", "cmd+shift+="], &["ctrl+=", "ctrl+shift+="];
    DecreaseFontSize, "decreaseFontSize", &["cmd+-"], &["ctrl+-"];
    ResetFontSize, "resetFontSize", &["cmd+0"], &["ctrl+0"];
}

impl TerminalAction {
    /// Whether a held key does it again.
    pub fn repeats(self) -> bool {
        matches!(
            self,
            Self::NextTab
                | Self::PreviousTab
                | Self::MoveTabLeft
                | Self::MoveTabRight
                | Self::FocusPaneLeft
                | Self::FocusPaneRight
                | Self::FocusPaneUp
                | Self::FocusPaneDown
                | Self::ResizePaneLeft
                | Self::ResizePaneRight
                | Self::ResizePaneUp
                | Self::ResizePaneDown
                | Self::PreviousCommand
                | Self::NextCommand
                | Self::ScrollPageUp
                | Self::ScrollPageDown
                | Self::IncreaseFontSize
                | Self::DecreaseFontSize
        )
    }

    /// The tab a digit goes to, counted from zero.
    pub fn tab(self) -> Option<usize> {
        let digit = self.name().strip_prefix("tab")?;
        digit.parse::<usize>().ok()?.checked_sub(1)
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|action| action.name() == name)
    }
}

/// A key with the modifiers held with it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyPress {
    /// What the key types without modifiers, or a name such as `up`; in lowercase.
    pub key: String,
    pub command: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl KeyPress {
    /// The key of a host event: its Windows virtual-key code, or else the character it types.
    pub fn new(vk: u32, base: Option<char>) -> Option<Self> {
        let key = match vk {
            0x09 => "tab".to_string(),
            0x0D => "enter".to_string(),
            0x20 => "space".to_string(),
            0x21 => "pageup".to_string(),
            0x22 => "pagedown".to_string(),
            0x23 => "end".to_string(),
            0x24 => "home".to_string(),
            0x25 => "left".to_string(),
            0x26 => "up".to_string(),
            0x27 => "right".to_string(),
            0x28 => "down".to_string(),
            0x70..=0x87 => format!("f{}", vk - 0x6F),
            _ => base
                .filter(|ch| !ch.is_control() && !ch.is_whitespace())?
                .to_lowercase()
                .collect(),
        };
        Some(Self {
            key,
            ..Self::default()
        })
    }

    fn parse(text: &str) -> Result<Self, String> {
        let error = || format!("'{text}' is not a shortcut; write it as in \"ctrl+shift+t\"");
        // The last key may itself be a plus.
        let (modifiers, key) = match text.strip_suffix("++") {
            Some(modifiers) => (modifiers, "+"),
            None => text.rsplit_once('+').unwrap_or(("", text)),
        };
        let mut press = Self {
            key: key.trim().to_lowercase(),
            ..Self::default()
        };
        for modifier in modifiers.split('+').filter(|part| !part.is_empty()) {
            let held = match modifier.trim().to_lowercase().as_str() {
                "cmd" | "command" | "win" => &mut press.command,
                "ctrl" | "control" => &mut press.ctrl,
                "alt" | "option" => &mut press.alt,
                "shift" => &mut press.shift,
                _ => return Err(error()),
            };
            *held = true;
        }
        let named = matches!(
            press.key.as_str(),
            "tab"
                | "enter"
                | "space"
                | "pageup"
                | "pagedown"
                | "end"
                | "home"
                | "left"
                | "up"
                | "right"
                | "down"
        );
        let function = press.key.strip_prefix('f').is_some_and(|number| {
            number
                .parse::<u8>()
                .is_ok_and(|number| (1..=24).contains(&number))
        });
        if !named && !function && press.key.chars().count() != 1 {
            return Err(error());
        }
        // Typing must stay possible.
        let types = !named || matches!(press.key.as_str(), "tab" | "enter" | "space");
        let free = function || (press.shift && !types);
        if !free && !press.command && !press.ctrl && !press.alt {
            return Err(format!("the shortcut '{text}' needs cmd, ctrl or alt"));
        }
        Ok(press)
    }
}

/// Shortcuts by action name: what the user set, over the defaults. An empty one turns it off.
pub type Shortcuts = BTreeMap<String, String>;

pub fn validate(shortcuts: &Shortcuts) -> Result<(), String> {
    for (name, keys) in shortcuts {
        if TerminalAction::named(name).is_none() {
            return Err(format!("keyboard.shortcuts has no action '{name}'"));
        }
        if !keys.trim().is_empty() {
            KeyPress::parse(keys).map_err(|error| format!("keyboard.shortcuts.{name}: {error}"))?;
        }
    }
    Ok(())
}

pub fn action(shortcuts: &Shortcuts, press: &KeyPress, mac: bool) -> Option<TerminalAction> {
    let is = |keys: &str| KeyPress::parse(keys).is_ok_and(|shortcut| shortcut == *press);
    let set = |action: TerminalAction| shortcuts.get(action.name());
    let mut all = TerminalAction::ALL.iter().copied();
    // What the user chose wins over another action's default.
    let chosen = all
        .clone()
        .find(|&action| set(action).is_some_and(|keys| is(keys)));
    chosen.or_else(|| {
        all.find(|&action| {
            set(action).is_none() && action.default_keys(mac).iter().any(|keys| is(keys))
        })
    })
}

/// The keys to show for an action, such as `Ctrl+Shift+F`, if it has any.
pub fn keys(shortcuts: &Shortcuts, wanted: TerminalAction, mac: bool) -> Option<String> {
    let keys = match shortcuts.get(wanted.name()) {
        Some(keys) => keys.as_str(),
        None => wanted.default_keys(mac).first()?,
    };
    let press = KeyPress::parse(keys).ok()?;
    // Another action may have been given them.
    if action(shortcuts, &press, mac) != Some(wanted) {
        return None;
    }
    let mut key = press.key.chars();
    let key: String = key
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .chain(key)
        .collect();
    let held = [
        (press.command, if mac { "Cmd" } else { "Win" }),
        (press.ctrl, "Ctrl"),
        (press.alt, "Alt"),
        (press.shift, "Shift"),
    ];
    let held = held.iter().filter(|(held, _)| *held);
    Some(held.map(|(_, name)| format!("{name}+")).collect::<String>() + &key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(keys: &str) -> KeyPress {
        KeyPress::parse(keys).unwrap()
    }

    #[test]
    fn every_default_can_be_pressed_and_none_is_taken_twice() {
        for mac in [true, false] {
            for &wanted in TerminalAction::ALL {
                for keys in wanted.default_keys(mac) {
                    let press = press(keys);
                    assert_eq!(action(&Shortcuts::new(), &press, mac), Some(wanted));
                }
            }
        }
    }

    #[test]
    fn a_chosen_shortcut_replaces_the_default_and_an_empty_one_removes_it() {
        let shortcuts = Shortcuts::from([
            ("newTab".to_string(), "Ctrl+Shift+F5".to_string()),
            ("find".to_string(), String::new()),
            ("splitRight".to_string(), "cmd+w".to_string()),
        ]);
        validate(&shortcuts).unwrap();
        let pressed = |keys| action(&shortcuts, &press(keys), true);
        assert_eq!(pressed("ctrl+shift+f5"), Some(TerminalAction::NewTab));
        assert_eq!(pressed("cmd+t"), None);
        assert_eq!(pressed("cmd+f"), None);
        assert_eq!(pressed("cmd+w"), Some(TerminalAction::SplitRight));
    }

    #[test]
    fn a_shortcut_that_could_never_work_is_refused() {
        for keys in ["t", "shift+t", "hyper+t", "cmd+", "cmd+foo", "cmd+f99"] {
            assert!(KeyPress::parse(keys).is_err(), "{keys}");
        }
        assert_eq!(press("ctrl++").key, "+");
        assert_eq!(press("shift+pageup").key, "pageup");
        let unknown = Shortcuts::from([("fly".to_string(), "cmd+y".to_string())]);
        assert!(validate(&unknown).is_err());
    }

    #[test]
    fn a_menu_shows_the_keys_in_effect() {
        let mut set = Shortcuts::new();
        let find = TerminalAction::Find;
        assert_eq!(keys(&set, find, false).as_deref(), Some("Ctrl+Shift+F"));
        assert_eq!(keys(&set, find, true).as_deref(), Some("Cmd+F"));
        assert_eq!(keys(&set, TerminalAction::Reset, true), None);
        set.insert("newTab".to_string(), "cmd+f".to_string());
        assert_eq!(keys(&set, find, true), None);
        set.insert("find".to_string(), "alt+pageup".to_string());
        assert_eq!(keys(&set, find, true).as_deref(), Some("Alt+Pageup"));
        set.insert("find".to_string(), String::new());
        assert_eq!(keys(&set, find, true), None);
    }

    #[test]
    fn only_the_tab_digits_name_a_tab() {
        assert_eq!(TerminalAction::Tab3.tab(), Some(2));
        assert_eq!(TerminalAction::NewTab.tab(), None);
        assert_eq!(TerminalAction::LastTab.tab(), None);
    }

    #[test]
    fn host_events_name_the_same_keys() {
        assert_eq!(KeyPress::new(0x26, None).unwrap().key, "up");
        assert_eq!(KeyPress::new(0, Some('T')).unwrap().key, "t");
        assert_eq!(KeyPress::new(0x74, None).unwrap().key, "f5");
        assert_eq!(KeyPress::new(0, None), None);
    }
}
