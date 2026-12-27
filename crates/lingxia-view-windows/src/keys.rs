//! Hardware keys as the core numbers them, from a virtual-key code and the modifiers held.

use lingxia_view::interaction::view::{DEVICE_BASE, Key, MOD_BASE, MOD_SHIFT_BASE};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Held {
    pub(crate) shift: bool,
    pub(crate) ctrl: bool,
    pub(crate) alt: bool,
}

impl Held {
    /// Ctrl for a command. AltGr reports Ctrl and Alt and types a letter (ą, €).
    pub(crate) fn command(self) -> bool {
        self.ctrl && !self.alt
    }
}

const VK_BACK: u16 = 0x08;
const VK_TAB: u16 = 0x09;
const VK_RETURN: u16 = 0x0D;
pub(crate) const VK_ESCAPE: u16 = 0x1B;
const VK_SPACE: u16 = 0x20;
const VK_PRIOR: u16 = 0x21;
const VK_NEXT: u16 = 0x22;
const VK_END: u16 = 0x23;
const VK_HOME: u16 = 0x24;
const VK_LEFT: u16 = 0x25;
const VK_UP: u16 = 0x26;
const VK_RIGHT: u16 = 0x27;
const VK_DOWN: u16 = 0x28;
const VK_APPS: u16 = 0x5D;
const VK_F10: u16 = 0x79;

/// A key press outside an editor: a named chord, a key the page walks or presses, or a
/// `Mod` chord. `layout` is the key's unshifted character in the active layout.
pub(crate) fn page_code(vk: u16, held: Held, layout: Option<char>) -> Option<i64> {
    if let Some(code) = named_chord(vk, held) {
        return Some(code);
    }
    Some(match vk {
        VK_TAB => 0,
        VK_UP => 1,
        VK_DOWN => 2,
        VK_LEFT => 3,
        VK_RIGHT => 4,
        VK_HOME => 5,
        VK_END => 6,
        VK_RETURN => 7,
        VK_ESCAPE => 8,
        VK_PRIOR => 9,
        VK_NEXT => 10,
        VK_SPACE => 11,
        VK_BACK => 12,
        VK_APPS if !held.ctrl && !held.alt => 14,
        _ => return chord(vk, held, layout),
    })
}

/// A key an editor's `keys` map may list, or a chord the page binds.
pub(crate) fn editor_code(vk: u16, held: Held, layout: Option<char>) -> Option<i64> {
    if let Some(code) = named_chord(vk, held) {
        return Some(code);
    }
    if held.alt {
        return None;
    }
    match vk {
        VK_TAB if !held.ctrl => Some(if held.shift { 13 } else { 0 }),
        _ if held.ctrl => chord(vk, held, layout),
        VK_RETURN if held.shift => Some(21),
        _ if held.shift => None,
        VK_UP => Some(1),
        VK_DOWN => Some(2),
        VK_HOME => Some(5),
        VK_END => Some(6),
        VK_RETURN => Some(7),
        VK_ESCAPE => Some(8),
        VK_PRIOR => Some(9),
        VK_NEXT => Some(10),
        VK_BACK => Some(12),
        _ => None,
    }
}

/// Ctrl+Shift+Up/Down, Alt+Up/Down, Ctrl+Enter and Ctrl+Shift+Enter.
pub(crate) fn named_chord(vk: u16, held: Held) -> Option<i64> {
    match (vk, held.ctrl, held.shift, held.alt) {
        (VK_UP, true, true, false) => Some(17),
        (VK_DOWN, true, true, false) => Some(18),
        (VK_UP, false, false, true) => Some(19),
        (VK_DOWN, false, false, true) => Some(20),
        (VK_RETURN, true, false, false) => Some(22),
        (VK_RETURN, true, true, false) => Some(23),
        // Shift+F10 opens a context menu, as the Menu key does.
        (VK_F10, false, true, false) => Some(14),
        _ => None,
    }
}

/// Alt+Left, which goes a page back where the page and its text fields leave it.
pub(crate) fn is_back(vk: u16, held: Held) -> bool {
    vk == VK_LEFT && held.alt && !held.ctrl && !held.shift
}

/// Ctrl or Ctrl+Shift with a printable key: `MOD_BASE`, or `MOD_SHIFT_BASE` with Shift, plus the
/// key's unshifted character. Not with Alt, so AltGr characters stay text.
pub(crate) fn chord(vk: u16, held: Held, layout: Option<char>) -> Option<i64> {
    if !held.ctrl || held.alt {
        return None;
    }
    let base = if held.shift { MOD_SHIFT_BASE } else { MOD_BASE };
    Some(base + i64::from(u32::from(chord_char(vk, layout)?)))
}

/// Letters and digits by virtual key, which a non-Latin layout places where US does, so Ctrl+B
/// is `Mod+B` under any layout; punctuation as the layout types it, else as US does.
fn chord_char(vk: u16, layout: Option<char>) -> Option<char> {
    let character = match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from(vk as u8),
        _ => layout
            .filter(char::is_ascii_graphic)
            .or_else(|| us_punctuation(vk))?,
    };
    Some(character.to_ascii_uppercase())
}

fn us_punctuation(vk: u16) -> Option<char> {
    Some(match vk {
        0xBA => ';',
        0xBB => '=',
        0xBC => ',',
        0xBD => '-',
        0xBE => '.',
        0xBF => '/',
        0xC0 => '`',
        0xDB => '[',
        0xDC => '\\',
        0xDD => ']',
        0xDE => '\'',
        _ => return None,
    })
}

/// A keyboard's `VK_MEDIA_*` key as the core numbers it.
pub(crate) fn media_vk(vk: u16) -> Option<i64> {
    app_command(match vk {
        0xB0 => 11,
        0xB1 => 12,
        0xB2 => 13,
        0xB3 => 14,
        _ => return None,
    })
}

/// A `WM_APPCOMMAND` command (media keyboards, remotes) as the core numbers its media or channel key.
pub(crate) fn app_command(command: u32) -> Option<i64> {
    let name = match command {
        11 => "MediaTrackNext",
        12 => "MediaTrackPrevious",
        13 => "MediaStop",
        14 => "MediaPlayPause",
        46 => "MediaPlay",
        47 => "MediaPause",
        48 => "MediaRecord",
        49 => "MediaFastForward",
        50 => "MediaRewind",
        51 => "ChannelUp",
        52 => "ChannelDown",
        _ => return None,
    };
    match Key::from_command_name(name)? {
        Key::Device(index) => Some(DEVICE_BASE + i64::from(index)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: Held = Held {
        ctrl: true,
        shift: false,
        alt: false,
    };
    const CTRL_SHIFT: Held = Held {
        ctrl: true,
        shift: true,
        alt: false,
    };
    const SHIFT: Held = Held {
        ctrl: false,
        shift: true,
        alt: false,
    };
    const ALT: Held = Held {
        ctrl: false,
        shift: false,
        alt: true,
    };
    const ALT_GR: Held = Held {
        ctrl: true,
        shift: false,
        alt: true,
    };
    const NONE: Held = Held {
        ctrl: false,
        shift: false,
        alt: false,
    };

    #[test]
    fn menu_media_and_channel_keys_reach_the_page() {
        assert_eq!(page_code(VK_APPS, NONE, None), Some(14));
        assert_eq!(page_code(VK_F10, SHIFT, None), Some(14));
        let named = |code| Key::from_code(code).and_then(Key::command_name);
        assert_eq!(
            app_command(14).and_then(named).as_deref(),
            Some("MediaPlayPause")
        );
        assert_eq!(
            app_command(49).and_then(named).as_deref(),
            Some("MediaFastForward")
        );
        assert_eq!(
            app_command(51).and_then(named).as_deref(),
            Some("ChannelUp")
        );
        assert_eq!(app_command(8), None, "volume stays the system's");
        assert_eq!(
            media_vk(0xB3),
            app_command(14),
            "a keyboard's play/pause key"
        );
    }

    fn mod_key(c: char) -> i64 {
        MOD_BASE + i64::from(u32::from(c))
    }

    fn mod_shift_key(c: char) -> i64 {
        MOD_SHIFT_BASE + i64::from(u32::from(c))
    }

    #[test]
    fn arrow_chords_number_as_on_every_platform() {
        for code in [page_code, editor_code] {
            assert_eq!(code(VK_UP, CTRL_SHIFT, None), Some(17));
            assert_eq!(code(VK_DOWN, CTRL_SHIFT, None), Some(18));
            assert_eq!(code(VK_UP, ALT, None), Some(19));
            assert_eq!(code(VK_DOWN, ALT, None), Some(20));
        }
        // Alt with another modifier is no chord.
        let alt_shift = Held { shift: true, ..ALT };
        assert_eq!(named_chord(VK_UP, alt_shift), None);
        assert_eq!(named_chord(VK_DOWN, ALT_GR), None);
        assert_eq!(named_chord(VK_LEFT, ALT), None);
        assert!(is_back(VK_LEFT, ALT) && !is_back(VK_LEFT, alt_shift));
        assert!(!is_back(VK_LEFT, ALT_GR) && !is_back(VK_LEFT, Held::default()));
    }

    #[test]
    fn enter_chords_and_shift_enter_only_in_an_editor() {
        for code in [page_code, editor_code] {
            assert_eq!(code(VK_RETURN, CTRL, None), Some(22));
            assert_eq!(code(VK_RETURN, CTRL_SHIFT, None), Some(23));
        }
        assert_eq!(named_chord(VK_RETURN, ALT_GR), None);
        assert_eq!(editor_code(VK_RETURN, ALT_GR, None), None);
        assert_eq!(editor_code(VK_RETURN, SHIFT, None), Some(21));
        // Outside an editor Shift+Enter is Enter, with Shift.
        assert_eq!(page_code(VK_RETURN, SHIFT, None), Some(7));
        assert_eq!(editor_code(VK_RETURN, NONE, None), Some(7));
    }

    #[test]
    fn mod_chords_keep_the_latin_letter_under_a_non_latin_layout() {
        // Cyrillic: the B key types И, the A key Ф.
        assert_eq!(chord(0x42, CTRL, Some('и')), Some(mod_key('B')));
        assert_eq!(chord(0x41, CTRL_SHIFT, Some('ф')), Some(mod_shift_key('A')));
        // A Cyrillic letter on a punctuation key falls back to the US character.
        assert_eq!(chord(0xBC, CTRL, Some('б')), Some(mod_key(',')));
        // A layout's own ASCII punctuation wins over the US position.
        assert_eq!(chord(0xBF, CTRL, Some('.')), Some(mod_key('.')));
    }

    #[test]
    fn mod_chords_name_the_unshifted_key() {
        assert_eq!(chord(0x4B, CTRL, Some('k')), Some(mod_key('K')));
        // A digit row that types symbols unshifted still names the digit.
        assert_eq!(chord(0x31, CTRL, Some('&')), Some(mod_key('1')));
        assert_eq!(chord(0xBF, CTRL_SHIFT, Some('/')), Some(mod_shift_key('/')));
        assert_eq!(chord(0x4B, NONE, Some('k')), None);
        assert_eq!(chord(0x4B, ALT_GR, Some('k')), None);
        assert_eq!(chord(VK_UP, CTRL, None), None);
        // A dead key with no US punctuation names nothing.
        assert_eq!(chord(0xE2, CTRL, None), None);
    }

    #[test]
    fn editor_tab_and_plain_keys() {
        assert_eq!(editor_code(VK_TAB, NONE, None), Some(0));
        assert_eq!(editor_code(VK_TAB, SHIFT, None), Some(13));
        assert_eq!(editor_code(VK_TAB, CTRL, None), None);
        assert_eq!(editor_code(VK_BACK, NONE, None), Some(12));
        assert_eq!(editor_code(VK_UP, SHIFT, None), None);
        assert_eq!(editor_code(0x42, ALT, Some('b')), None);
        assert_eq!(editor_code(0x42, CTRL, Some('b')), Some(mod_key('B')));
    }
}
