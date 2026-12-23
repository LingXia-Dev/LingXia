//! Keys that act on the terminal itself instead of reaching the program.

use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TerminalAction {
    NewTab,
    ClosePane,
    NextTab,
    PreviousTab,
    SplitRight,
    SplitDown,
    Find,
    PreviousCommand,
    NextCommand,
    CopyCommandOutput,
}

impl TerminalAction {
    const ALL: [Self; 10] = [
        Self::NewTab,
        Self::ClosePane,
        Self::NextTab,
        Self::PreviousTab,
        Self::SplitRight,
        Self::SplitDown,
        Self::Find,
        Self::PreviousCommand,
        Self::NextCommand,
        Self::CopyCommandOutput,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::NewTab => "newTab",
            Self::ClosePane => "closePane",
            Self::NextTab => "nextTab",
            Self::PreviousTab => "previousTab",
            Self::SplitRight => "splitRight",
            Self::SplitDown => "splitDown",
            Self::Find => "find",
            Self::PreviousCommand => "previousCommand",
            Self::NextCommand => "nextCommand",
            Self::CopyCommandOutput => "copyCommandOutput",
        }
    }

    /// Whether a held key does it again.
    pub fn repeats(self) -> bool {
        matches!(
            self,
            Self::NextTab | Self::PreviousTab | Self::PreviousCommand | Self::NextCommand
        )
    }

    fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.name() == name)
    }

    fn default_keys(self, mac: bool) -> &'static str {
        match (self, mac) {
            (Self::NewTab, true) => "cmd+t",
            (Self::NewTab, false) => "ctrl+shift+t",
            (Self::ClosePane, true) => "cmd+w",
            (Self::ClosePane, false) => "ctrl+shift+w",
            (Self::NextTab, true) => "cmd+shift+]",
            (Self::NextTab, false) => "ctrl+tab",
            (Self::PreviousTab, true) => "cmd+shift+[",
            (Self::PreviousTab, false) => "ctrl+shift+tab",
            (Self::SplitRight, true) => "cmd+d",
            (Self::SplitRight, false) => "alt+shift+=",
            (Self::SplitDown, true) => "cmd+shift+d",
            (Self::SplitDown, false) => "alt+shift+-",
            (Self::Find, true) => "cmd+f",
            (Self::Find, false) => "ctrl+f",
            (Self::PreviousCommand, true) => "cmd+up",
            (Self::PreviousCommand, false) => "ctrl+shift+up",
            (Self::NextCommand, true) => "cmd+down",
            (Self::NextCommand, false) => "ctrl+shift+down",
            (Self::CopyCommandOutput, true) => "cmd+shift+c",
            (Self::CopyCommandOutput, false) => "ctrl+shift+o",
        }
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
        if !function && !press.command && !press.ctrl && !press.alt {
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
    let set = |action: &TerminalAction| shortcuts.get(action.name());
    // What the user chose wins over another action's default.
    let chosen = TerminalAction::ALL
        .into_iter()
        .find(|action| set(action).is_some_and(|keys| is(keys)));
    chosen.or_else(|| {
        TerminalAction::ALL
            .into_iter()
            .find(|action| set(action).is_none() && is(action.default_keys(mac)))
    })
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
            for wanted in TerminalAction::ALL {
                let press = press(wanted.default_keys(mac));
                assert_eq!(action(&Shortcuts::new(), &press, mac), Some(wanted));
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
        let unknown = Shortcuts::from([("fly".to_string(), "cmd+y".to_string())]);
        assert!(validate(&unknown).is_err());
    }

    #[test]
    fn host_events_name_the_same_keys() {
        assert_eq!(KeyPress::new(0x26, None).unwrap().key, "up");
        assert_eq!(KeyPress::new(0, Some('T')).unwrap().key, "t");
        assert_eq!(KeyPress::new(0x74, None).unwrap().key, "f5");
        assert_eq!(KeyPress::new(0, None), None);
    }
}
