//! The kitty keyboard protocol: the modes a program asks for, and keys encoded by them.
//!
//! `alacritty_terminal` has the modes too, but 0.26 panics once their stack is full, so they are
//! kept here and never enabled there.

use crate::{TerminalKeyEvent, TerminalKeyKind};

pub const DISAMBIGUATE: u8 = 1;
pub const EVENT_TYPES: u8 = 2;
pub const ALTERNATE_KEYS: u8 = 4;
pub const ALL_KEYS: u8 = 8;
pub const ASSOCIATED_TEXT: u8 = 16;
const KNOWN: u8 = 31;

/// xterm's older `modifyOtherKeys`, as bits beside those above: the keys that had no form of their
/// own, and every key with a modifier. A program that asks for both ways gets the kitty one.
pub const MODIFIED_KEYS: u8 = 32;
pub const ALL_MODIFIED_KEYS: u8 = 64;

/// `CSI … u` from a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardRequest {
    Push(u8),
    Pop(usize),
    /// Changes the flags in use: 1 replaces them, 2 adds, 3 removes.
    Set(u8, u8),
    Query,
}

impl KeyboardRequest {
    /// `csi` is what stands between `CSI` and the final `u`.
    pub fn parse(csi: &[u8]) -> Option<Self> {
        let (&kind, rest) = csi.split_first()?;
        let mut params = std::str::from_utf8(rest).ok()?.split(';');
        let mut next = |default: u32| match params.next() {
            None | Some("") => Some(default),
            Some(value) => value.parse::<u32>().ok(),
        };
        let flags = |value: u32| (value & u32::from(KNOWN)) as u8;
        Some(match kind {
            b'>' => Self::Push(flags(next(0)?)),
            b'<' => Self::Pop(next(1)?.max(1) as usize),
            b'=' => Self::Set(flags(next(0)?), next(1)?.min(4) as u8),
            b'?' if rest.is_empty() => Self::Query,
            _ => return None,
        })
    }
}

/// The modes of one screen.
#[derive(Debug, Clone, Default)]
struct ModeStack(Vec<u8>);

impl ModeStack {
    /// A program that pushes without end loses its oldest entries.
    const MAX_DEPTH: usize = 32;

    fn flags(&self) -> u8 {
        self.0.last().copied().unwrap_or(0)
    }

    fn apply(&mut self, request: KeyboardRequest) {
        match request {
            KeyboardRequest::Push(flags) => {
                if self.0.len() == Self::MAX_DEPTH {
                    self.0.remove(0);
                }
                self.0.push(flags);
            }
            KeyboardRequest::Pop(count) => self.0.truncate(self.0.len().saturating_sub(count)),
            KeyboardRequest::Set(flags, how) => {
                let flags = match how {
                    1 => flags,
                    2 => self.flags() | flags,
                    3 => self.flags() & !flags,
                    _ => return,
                };
                match self.0.last_mut() {
                    Some(top) => *top = flags,
                    None => self.0.push(flags),
                }
            }
            KeyboardRequest::Query => {}
        }
    }
}

/// Each screen keeps its own modes, so an editor that crashes does not change the shell's.
#[derive(Debug, Clone, Default)]
pub struct KeyboardModes {
    main: ModeStack,
    alternate: ModeStack,
    /// xterm keeps one level for both screens.
    pub modify_other_keys: u8,
}

impl KeyboardModes {
    /// The kitty flags, or the bit of the xterm level if there are none.
    pub fn in_use(&self, alternate_screen: bool) -> u8 {
        match (self.flags(alternate_screen), self.modify_other_keys) {
            (0, 1) => MODIFIED_KEYS,
            (0, 2..) => ALL_MODIFIED_KEYS,
            (flags, _) => flags,
        }
    }

    pub fn flags(&self, alternate_screen: bool) -> u8 {
        if alternate_screen {
            self.alternate.flags()
        } else {
            self.main.flags()
        }
    }

    pub fn apply(&mut self, request: KeyboardRequest, alternate_screen: bool) {
        if alternate_screen {
            self.alternate.apply(request);
        } else {
            self.main.apply(request);
        }
    }
}

enum Key {
    /// `CSI code ; … u`
    Unicode(u32),
    /// `CSI 1 ; … A`
    Letter(char),
    /// `CSI code ; … ~`
    Tilde(u8),
}

fn named_key(vk: u32) -> Option<Key> {
    Some(match vk {
        0x21 => Key::Tilde(5),
        0x22 => Key::Tilde(6),
        0x23 => Key::Letter('F'),
        0x24 => Key::Letter('H'),
        0x25 => Key::Letter('D'),
        0x26 => Key::Letter('A'),
        0x27 => Key::Letter('C'),
        0x28 => Key::Letter('B'),
        0x2d => Key::Tilde(2),
        0x2e => Key::Tilde(3),
        0x70 => Key::Letter('P'),
        0x71 => Key::Letter('Q'),
        // Not `R`, which is how a cursor position is reported.
        0x72 => Key::Tilde(13),
        0x73 => Key::Letter('S'),
        0x74 => Key::Tilde(15),
        0x75..=0x79 => Key::Tilde((vk - 0x75) as u8 + 17),
        0x7a | 0x7b => Key::Tilde((vk - 0x7a) as u8 + 23),
        // F13 to F24.
        0x7c..=0x87 => Key::Unicode(57376 + vk - 0x7c),
        _ => return None,
    })
}

/// Shift, Control, Alt and Super on their own, left and right.
fn modifier_key(vk: u32) -> Option<Key> {
    Some(Key::Unicode(match vk {
        0xa0 => 57441,
        0xa2 => 57442,
        0xa4 => 57443,
        0x5b => 57444,
        0xa1 => 57447,
        0xa3 => 57448,
        0xa5 => 57449,
        0x5c => 57450,
        _ => return None,
    }))
}

/// Encodes a key press for a program that asked for `modifyOtherKeys`, for `all` keys with a
/// modifier or for those which look the same without it.
pub fn encode_modified(
    event: TerminalKeyEvent,
    all: bool,
    application_cursor: bool,
) -> Option<String> {
    if event.kind == TerminalKeyKind::Release || event.super_key {
        return None;
    }
    let plain = |event| crate::encode_key_event(event, application_cursor);
    let Some(character) = event.character else {
        return plain(event);
    };
    let typed_with_altgr = event.ctrl && event.alt && !character.is_control();
    let base = event
        .base
        .filter(|base| !base.is_control())
        .or_else(|| match character as u32 {
            // These have keys of their own.
            0x08 | 0x09 | 0x0d | 0x1b | 0x7f => None,
            0 => Some(' '),
            code @ 1..=26 => char::from_u32(code + 96),
            code @ 28..=31 => char::from_u32(code + 64),
            _ => Some(character),
        });
    let only_shift = event.shift && !event.ctrl && !event.alt;
    if typed_with_altgr
        || !(event.shift || event.ctrl || event.alt)
        || (only_shift && (base.is_some() || character == '\t'))
    {
        return plain(event);
    }
    let code = match (base, character) {
        (Some(base), _) if event.shift && base.is_alphabetic() => {
            base.to_uppercase().next().unwrap_or(base)
        }
        (Some(base), typed) if event.shift && !typed.is_control() && typed != base => typed,
        (Some(base), _) => base,
        (None, '\u{8}' | '\u{7f}') => '\u{7f}',
        (None, key) => key,
    };
    if !all {
        let only_alt = event.alt && !event.ctrl;
        let control = base
            .map(|base| base.to_ascii_lowercase())
            .filter(|_| event.ctrl)
            .and_then(|base| match base {
                'a'..='z' | '[' | '\\' | ']' | '^' | '_' | '@' => Some(base as u8 & 0x1f),
                ' ' => Some(0),
                '/' => Some(0x1f),
                _ => None,
            });
        if let Some(control) = control {
            let alt = if event.alt { "\u{1b}" } else { "" };
            return Some(format!("{alt}{}", char::from(control)));
        }
        if (only_alt && !event.shift) || (only_alt && base.is_some()) {
            return plain(event);
        }
    }
    let modifiers = 1 + u8::from(event.shift) + 2 * u8::from(event.alt) + 4 * u8::from(event.ctrl);
    Some(format!("\u{1b}[27;{modifiers};{}~", code as u32))
}

/// Encodes a key for a program that asked for `flags`, which are not 0. `None` for an event it did
/// not ask for.
pub fn encode(event: TerminalKeyEvent, flags: u8) -> Option<String> {
    let has = |flag: u8| flags & flag != 0;
    let released = event.kind == TerminalKeyKind::Release;
    if released && !has(EVENT_TYPES) {
        return None;
    }

    // Windows reports AltGr as Control and Alt together, and it types a character.
    let typed_with_altgr =
        event.ctrl && event.alt && event.character.is_some_and(|ch| !ch.is_control());
    let (ctrl, alt) = if typed_with_altgr {
        (false, false)
    } else {
        (event.ctrl, event.alt)
    };
    let chorded = ctrl || alt || event.super_key;

    let mut text = None;
    let key = match event.character {
        Some(character) => {
            let control = match (character, event.base) {
                // Control with a letter types the same character as some of these keys.
                (_, Some(base)) if !base.is_control() => None,
                ('\u{8}' | '\u{7f}', _) => Some(127),
                ('\t', _) => Some(9),
                ('\r', _) => Some(13),
                ('\u{1b}', _) => Some(27),
                _ => None,
            };
            if let Some(code) = control {
                // Enter, Tab and Backspace stay as they were, so that a shell still works after a
                // program that forgot to turn the modes off.
                if code != 27 && !has(ALL_KEYS) {
                    if released {
                        return None;
                    }
                    if !chorded && !event.shift {
                        return Some(char::from_u32(code)?.to_string());
                    }
                }
                Key::Unicode(code)
            } else {
                let base = event.base.unwrap_or_else(|| match character as u32 {
                    0 => ' ',
                    code @ 1..=26 => char::from_u32(code + 96).unwrap_or(character),
                    code @ 27..=31 => char::from_u32(code + 64).unwrap_or(character),
                    _ => character,
                });
                if !character.is_control() && !chorded {
                    if !has(ALL_KEYS) && !released {
                        return Some(character.to_string());
                    }
                    text = (!released).then_some(character);
                }
                Key::Unicode(base.to_lowercase().next().unwrap_or(base) as u32)
            }
        }
        None => match modifier_key(event.vk) {
            Some(key) => {
                if !has(ALL_KEYS) {
                    return None;
                }
                key
            }
            None => named_key(event.vk)?,
        },
    };

    let modifiers = 1
        + u8::from(event.shift)
        + 2 * u8::from(alt)
        + 4 * u8::from(ctrl)
        + 8 * u8::from(event.super_key);
    let kind = match event.kind {
        _ if !has(EVENT_TYPES) => "",
        TerminalKeyKind::Press => "",
        TerminalKeyKind::Repeat => ":2",
        TerminalKeyKind::Release => ":3",
    };
    let (code, last) = match key {
        Key::Unicode(code) => {
            let shifted = event
                .character
                .filter(|ch| has(ALTERNATE_KEYS) && event.shift && !ch.is_control())
                .map(|ch| ch as u32)
                .filter(|shifted| *shifted != code);
            let us = event
                .us
                .filter(|_| has(ALTERNATE_KEYS) && event.base.is_some())
                .map(|ch| ch as u32)
                .filter(|us| *us != code);
            let code = match (shifted, us) {
                (Some(shifted), Some(us)) => format!("{code}:{shifted}:{us}"),
                (Some(shifted), None) => format!("{code}:{shifted}"),
                (None, Some(us)) => format!("{code}::{us}"),
                (None, None) => code.to_string(),
            };
            (code, 'u')
        }
        Key::Letter(last) => ("1".to_string(), last),
        Key::Tilde(code) => (code.to_string(), '~'),
    };
    let text = text.filter(|_| has(ASSOCIATED_TEXT));
    let mut encoded = format!("\u{1b}[{code}");
    if modifiers != 1 || !kind.is_empty() {
        encoded.push_str(&format!(";{modifiers}{kind}"));
    } else if text.is_some() {
        encoded.push(';');
    } else if last != 'u' && last != '~' {
        // The 1 only holds the place of a parameter.
        encoded.pop();
    }
    if let Some(text) = text {
        encoded.push_str(&format!(";{}", text as u32));
    }
    encoded.push(last);
    Some(encoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(character: char, base: char) -> TerminalKeyEvent {
        TerminalKeyEvent {
            character: Some(character),
            base: Some(base),
            ..Default::default()
        }
    }

    fn named(vk: u32) -> TerminalKeyEvent {
        TerminalKeyEvent {
            vk,
            ..Default::default()
        }
    }

    fn control(character: char) -> TerminalKeyEvent {
        TerminalKeyEvent {
            character: Some(character),
            ..Default::default()
        }
    }

    fn sent(event: TerminalKeyEvent, flags: u8) -> String {
        encode(event, flags).unwrap_or_default()
    }

    #[test]
    fn modified_keys_have_the_forms_of_xterm() {
        let chord = |event: TerminalKeyEvent, shift, alt, ctrl| TerminalKeyEvent {
            shift,
            alt,
            ctrl,
            ..event
        };
        let sent = |event, all| encode_modified(event, all, false).unwrap_or_default();
        for all in [false, true] {
            assert_eq!(sent(typed('a', 'a'), all), "a");
            assert_eq!(sent(chord(typed('A', 'a'), true, false, false), all), "A");
            assert_eq!(sent(control('\r'), all), "\r");
            let shift_enter = chord(control('\r'), true, false, false);
            assert_eq!(sent(shift_enter, all), "\x1b[27;2;13~");
            let ctrl_enter = chord(control('\r'), false, false, true);
            assert_eq!(sent(ctrl_enter, all), "\x1b[27;5;13~");
            assert_eq!(
                sent(chord(control('\t'), true, false, false), all),
                "\x1b[Z"
            );
            let ctrl_one = chord(typed('1', '1'), false, false, true);
            assert_eq!(sent(ctrl_one, all), "\x1b[27;5;49~");
            assert_eq!(sent(chord(typed('@', 'q'), false, true, true), all), "@");
            assert_eq!(
                sent(chord(named(0x26), false, false, true), all),
                "\x1b[1;5A"
            );
        }
        // Control-C ends programs that asked for the lower level only.
        for event in [typed('\u{3}', 'c'), typed('c', 'c'), control('\u{3}')] {
            assert_eq!(sent(chord(event, false, false, true), false), "\u{3}");
            assert_eq!(
                sent(chord(event, false, false, true), true),
                "\x1b[27;5;99~"
            );
        }
        assert_eq!(
            sent(chord(typed('b', 'b'), false, true, false), false),
            "\x1bb"
        );
        assert_eq!(
            sent(chord(typed('b', 'b'), false, true, false), true),
            "\x1b[27;3;98~"
        );
    }

    #[test]
    fn disambiguated_keys_tell_shift_enter_from_enter() {
        let shift = |event| TerminalKeyEvent {
            shift: true,
            ..event
        };
        let ctrl = |event| TerminalKeyEvent {
            ctrl: true,
            ..event
        };
        assert_eq!(sent(control('\r'), DISAMBIGUATE), "\r");
        assert_eq!(sent(shift(control('\r')), DISAMBIGUATE), "\x1b[13;2u");
        assert_eq!(sent(control('\t'), DISAMBIGUATE), "\t");
        assert_eq!(sent(shift(control('\t')), DISAMBIGUATE), "\x1b[9;2u");
        assert_eq!(sent(control('\u{8}'), DISAMBIGUATE), "\u{7f}");
        assert_eq!(sent(control('\u{1b}'), DISAMBIGUATE), "\x1b[27u");
        // Control-I is not Tab.
        assert_eq!(sent(ctrl(typed('\t', 'i')), DISAMBIGUATE), "\x1b[105;5u");
        assert_eq!(sent(ctrl(control('\u{3}')), DISAMBIGUATE), "\x1b[99;5u");
        assert_eq!(sent(typed('a', 'a'), DISAMBIGUATE), "a");
        assert_eq!(sent(shift(typed('A', 'a')), DISAMBIGUATE), "A");
        assert_eq!(
            sent(
                TerminalKeyEvent {
                    alt: true,
                    ..typed('a', 'a')
                },
                DISAMBIGUATE
            ),
            "\x1b[97;3u"
        );
        assert_eq!(sent(named(0x26), DISAMBIGUATE), "\x1b[A");
        assert_eq!(sent(ctrl(named(0x26)), DISAMBIGUATE), "\x1b[1;5A");
        assert_eq!(sent(named(0x72), DISAMBIGUATE), "\x1b[13~");
        assert_eq!(sent(named(0x7b), DISAMBIGUATE), "\x1b[24~");
        assert_eq!(sent(named(0xa0), DISAMBIGUATE), "");
    }

    #[test]
    fn altgr_types_a_character() {
        let event = TerminalKeyEvent {
            ctrl: true,
            alt: true,
            ..typed('@', 'q')
        };
        assert_eq!(sent(event, DISAMBIGUATE), "@");
    }

    #[test]
    fn releases_and_repeats_reach_only_a_program_that_asked() {
        let of = |kind, event| TerminalKeyEvent { kind, ..event };
        let release = |event| of(TerminalKeyKind::Release, event);
        assert_eq!(encode(release(named(0x26)), DISAMBIGUATE), None);
        let flags = DISAMBIGUATE | EVENT_TYPES;
        assert_eq!(sent(release(named(0x26)), flags), "\x1b[1;1:3A");
        assert_eq!(
            sent(of(TerminalKeyKind::Repeat, named(0x26)), flags),
            "\x1b[1;1:2A"
        );
        assert_eq!(sent(release(typed('a', 'a')), flags), "\x1b[97;1:3u");
        assert_eq!(sent(release(control('\r')), flags), "");
        assert_eq!(
            sent(release(control('\r')), flags | ALL_KEYS),
            "\x1b[13;1:3u"
        );
    }

    #[test]
    fn all_keys_are_reported_with_their_text() {
        let shifted = TerminalKeyEvent {
            shift: true,
            ..typed('A', 'a')
        };
        assert_eq!(sent(typed('a', 'a'), ALL_KEYS), "\x1b[97u");
        assert_eq!(sent(control('\r'), ALL_KEYS), "\x1b[13u");
        assert_eq!(
            sent(typed('a', 'a'), ALL_KEYS | ASSOCIATED_TEXT),
            "\x1b[97;;97u"
        );
        assert_eq!(
            sent(shifted, ALL_KEYS | ALTERNATE_KEYS | ASSOCIATED_TEXT),
            "\x1b[97:65;2;65u"
        );
        let shift = TerminalKeyEvent {
            shift: true,
            ..named(0xa0)
        };
        assert_eq!(sent(shift, ALL_KEYS), "\x1b[57441;2u");
    }

    #[test]
    fn requests_parse_with_their_defaults() {
        let parse = |csi: &str| KeyboardRequest::parse(csi.as_bytes());
        assert_eq!(parse(">"), Some(KeyboardRequest::Push(0)));
        assert_eq!(parse(">31"), Some(KeyboardRequest::Push(31)));
        assert_eq!(parse("<"), Some(KeyboardRequest::Pop(1)));
        assert_eq!(parse("=5"), Some(KeyboardRequest::Set(5, 1)));
        assert_eq!(parse("=5;2"), Some(KeyboardRequest::Set(5, 2)));
        assert_eq!(parse("?"), Some(KeyboardRequest::Query));
        // Restores the cursor.
        assert_eq!(parse(""), None);
    }

    #[test]
    fn a_stack_is_bounded_and_belongs_to_its_screen() {
        let mut modes = KeyboardModes::default();
        for _ in 0..10_000 {
            modes.apply(KeyboardRequest::Push(3), false);
        }
        assert_eq!(modes.main.0.len(), ModeStack::MAX_DEPTH);
        assert_eq!(modes.flags(false), 3);
        assert_eq!(modes.flags(true), 0);
        modes.apply(KeyboardRequest::Set(1, 3), false);
        assert_eq!(modes.flags(false), 2);
        modes.apply(KeyboardRequest::Pop(usize::MAX), false);
        assert_eq!(modes.flags(false), 0);
        modes.apply(KeyboardRequest::Set(5, 1), true);
        assert_eq!(modes.flags(true), 5);
    }

    #[test]
    fn a_key_of_another_script_is_told_by_its_place() {
        let key = |character, ctrl, shift| TerminalKeyEvent {
            us: Some('c'),
            ctrl,
            shift,
            ..typed(character, '\u{441}')
        };
        let flags = DISAMBIGUATE | ALTERNATE_KEYS;
        assert_eq!(sent(key('\u{441}', true, false), flags), "\x1b[1089::99;5u");
        assert_eq!(
            sent(key('\u{441}', true, false), DISAMBIGUATE),
            "\x1b[1089;5u"
        );
        let latin = TerminalKeyEvent {
            us: Some('c'),
            ctrl: true,
            ..typed('c', 'c')
        };
        assert_eq!(sent(latin, flags), "\x1b[99;5u");
    }
}
