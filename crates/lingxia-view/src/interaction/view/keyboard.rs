use super::*;
use crate::interaction::composite::{Composites, Move};
use crate::interaction::keyboard as navigation;
use crate::text::caret::{self, Act, CaretKey, Motion, Toward, Unit};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum Key {
    Tab,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    Activate,
    /// Dismisses what the View raised over the page (Logic's modal, action sheet or toast).
    Escape,
    PageUp,
    PageDown,
    /// Presses the focused control as `Activate` does, except a link, which only Enter opens.
    Space,
    /// Backspace inside an editor with `keys.Backspace`.
    Backspace,
    /// Shift+Tab inside an editor with `keys['Shift+Tab']`.
    ShiftTab,
    /// Menu key or Shift+F10: opens the focused element's `onContextMenu`.
    ContextMenu,
    /// Ctrl+Home (Command on Apple): a grid's first cell; elsewhere what Home does.
    ModHome,
    /// Ctrl+End (Command on Apple): a grid's last cell; elsewhere what End does.
    ModEnd,
    /// `Mod+Shift+ArrowUp`, for an editor's `keys` or a page's `useKeyCommand` only, as are
    /// the three after it.
    ModShiftUp,
    ModShiftDown,
    /// `Alt+ArrowUp` (Option on Apple).
    AltUp,
    AltDown,
    /// Shift+Enter inside an editor with `keys['Shift+Enter']`.
    ShiftEnter,
    /// `Mod+Enter`, for an editor's `keys` or a page's `useKeyCommand` only, as is the one after it.
    ModEnter,
    ModShiftEnter,
    /// Delete, and Shift with Up or Down, inside an editor whose `keys` list them; a platform sends
    /// them as edits.
    Delete,
    ShiftUp,
    ShiftDown,
    /// Modifier shortcut (`Mod+B`, `Mod+I`, `Mod+K`, `Mod+1`…`Mod+4`, `Mod+0`, `Mod+/`); a letter
    /// is upper case. Also a page's `useKeyCommand`.
    Mod(char),
    /// `Mod+Shift+<ch>`: a page's `useKeyCommand`, or a letter an editor's `keys` lists.
    ModShift(char),
    /// A printable character: digits into the time picker, letters to a select's type-ahead.
    Char(char),
    /// A remote's or a media key, by its index in [`DEVICE_KEYS`]: only a page's `useKeyCommand`
    /// or, for an unbound media key, the host's media key router.
    Device(u8),
    /// A remote's OK pressed: Enter, except that held where an `onContextMenu` is around the focus
    /// it opens that menu, the press then waiting for [`Key::ConfirmUp`].
    Confirm,
    /// A remote's OK released.
    ConfirmUp,
    /// A wired headset's button: `MediaPlayPause` where the page binds it, else the system's (its
    /// double and long press skip and call the assistant).
    HeadsetHook,
}

/// Codes 0..=23 name the keys in declaration order, Tab to ModShiftEnter,
/// `DEVICE_BASE + i` names `DEVICE_KEYS[i]`, `CONFIRM` and `CONFIRM_UP` a remote's OK and
/// `HEADSET_HOOK` a wired headset's button; a printable character
/// travels as `CHAR_BASE + its code point`; a `Mod+<ch>` shortcut travels as `MOD_BASE + ch`
/// and `Mod+Shift+<ch>` as `MOD_SHIFT_BASE + ch`, `ch` the unshifted character of the key.
pub const CHAR_BASE: i64 = 0x1_0000;
pub const MOD_BASE: i64 = 0x20_0000;
pub const MOD_SHIFT_BASE: i64 = 0x40_0000;
pub const DEVICE_BASE: i64 = 24;
pub const CONFIRM: i64 = 42;
pub const CONFIRM_UP: i64 = 43;
pub const HEADSET_HOOK: i64 = 44;

/// A TV remote's and media keys, by their `KeyboardEvent.key` names; from `MEDIA_START` on, media.
pub const DEVICE_KEYS: [&str; 18] = [
    "ColorF0Red",
    "ColorF1Green",
    "ColorF2Yellow",
    "ColorF3Blue",
    "ChannelUp",
    "ChannelDown",
    "Info",
    "Guide",
    "Subtitle",
    "MediaPlayPause",
    "MediaPlay",
    "MediaPause",
    "MediaStop",
    "MediaTrackNext",
    "MediaTrackPrevious",
    "MediaFastForward",
    "MediaRewind",
    "MediaRecord",
];
const MEDIA_START: u8 = 9;

/// The keys `useKeyCommand` binds after `Mod+` or `Mod+Shift+`. A, C, V, X and Y are left to
/// editing (select all, copy, paste, cut, redo); Z is [`Key::history`].
pub const COMMAND_KEYS: &str = "BDEFGHIJKLMNOPQRSTUW0123456789/,.";
/// What `useKeyCommand` binds after `Mod+Shift+` besides `COMMAND_KEYS`: editing has no use for
/// them (paste as plain text and copy-as are the app's).
const SHIFT_COMMAND_KEYS: &str = "CV";

/// The named-key chords an editor's `keys` may list and `useKeyCommand` binds.
const NAMED_CHORDS: [(&str, Key); 6] = [
    ("Mod+Shift+ArrowUp", Key::ModShiftUp),
    ("Mod+Shift+ArrowDown", Key::ModShiftDown),
    ("Alt+ArrowUp", Key::AltUp),
    ("Alt+ArrowDown", Key::AltDown),
    ("Mod+Enter", Key::ModEnter),
    ("Mod+Shift+Enter", Key::ModShiftEnter),
];

/// Plain arrows `useKeyCommand` binds: a page's own when nothing focused uses them (a viewer's
/// previous and next). An editor's `keys` hear them at the edge of its text.
const PLAIN_ARROWS: [(&str, Key); 2] = [("ArrowLeft", Key::Left), ("ArrowRight", Key::Right)];

/// The keys an editor's `keys` may list besides every `useKeyCommand` chord and `Mod+Shift+<A-Y>`.
const EDITING_KEYS: [(&str, Key); 17] = [
    ("ArrowUp", Key::Up),
    ("ArrowDown", Key::Down),
    ("ArrowLeft", Key::Left),
    ("ArrowRight", Key::Right),
    ("Shift+ArrowUp", Key::ShiftUp),
    ("Shift+ArrowDown", Key::ShiftDown),
    ("Enter", Key::Activate),
    ("Shift+Enter", Key::ShiftEnter),
    ("Escape", Key::Escape),
    ("Home", Key::Home),
    ("End", Key::End),
    ("PageUp", Key::PageUp),
    ("PageDown", Key::PageDown),
    ("Backspace", Key::Backspace),
    ("Delete", Key::Delete),
    ("Tab", Key::Tab),
    ("Shift+Tab", Key::ShiftTab),
];

/// The share of a box's height that Page Up and Page Down scroll.
pub(crate) const SCROLL_PAGE: f32 = 0.8;

fn focused_editor(frame: &PresentedFrame) -> Option<&NodeSnapshot> {
    frame.nodes.iter().find(|node| {
        node.input
            .as_ref()
            .is_some_and(|input| input.edit_token.is_some())
    })
}

impl Key {
    pub(crate) const APPLE: bool = cfg!(target_vendor = "apple");

    /// Whether an editor scrolls with this key and leaves its caret, `apple` being the platform.
    fn scrolls(self, apple: bool) -> bool {
        matches!(self, Key::PageUp | Key::PageDown)
            || (apple && matches!(self, Key::Home | Key::End))
    }

    /// The caret key it is, and whether Shift extends the selection with it.
    pub(crate) fn caret_key(self) -> Option<(CaretKey, bool)> {
        Some(match self {
            Key::Up => (CaretKey::Up, false),
            Key::Down => (CaretKey::Down, false),
            Key::Left => (CaretKey::Left, false),
            Key::Right => (CaretKey::Right, false),
            Key::ShiftUp => (CaretKey::Up, true),
            Key::ShiftDown => (CaretKey::Down, true),
            Key::Backspace => (CaretKey::Backspace, false),
            Key::Delete => (CaretKey::Delete, false),
            _ => return None,
        })
    }

    /// The key it is with Shift, for those an editor's `keys` name with it.
    pub(super) fn shifted(self) -> Option<Key> {
        Some(match self {
            Key::Tab => Key::ShiftTab,
            Key::Activate => Key::ShiftEnter,
            Key::Up => Key::ShiftUp,
            Key::Down => Key::ShiftDown,
            _ => return None,
        })
    }

    /// An editor's `keys` hear it only where the editor has nothing left for it.
    pub(crate) fn at_edge_only(self) -> bool {
        matches!(self, Key::Backspace | Key::Delete | Key::Left | Key::Right)
    }

    /// What the caret does with a listed key, as unlisted; empty for a key that is not its own.
    pub(crate) fn motions(self, apple: bool) -> Vec<Motion> {
        if let Some((key, extends)) = self.caret_key() {
            return caret::motions(key, extends, false);
        }
        let go = Motion::new;
        match self {
            // Option goes on from a paragraph's edge to the next one's.
            Key::AltUp if apple => vec![
                go(Unit::Character, Toward::Back, Act::Move),
                go(Unit::Paragraph, Toward::Back, Act::Move),
            ],
            Key::AltDown if apple => vec![
                go(Unit::Character, Toward::Forward, Act::Move),
                go(Unit::Paragraph, Toward::Forward, Act::Move),
            ],
            Key::ModShiftUp if apple => vec![go(Unit::Text, Toward::Back, Act::Extend)],
            Key::ModShiftDown if apple => vec![go(Unit::Text, Toward::Forward, Act::Extend)],
            Key::Home if !apple => caret::motions(CaretKey::Home, false, false),
            Key::End if !apple => caret::motions(CaretKey::End, false, false),
            Key::ModShiftUp => caret::motions(CaretKey::Up, true, true),
            Key::ModShiftDown => caret::motions(CaretKey::Down, true, true),
            _ => Vec::new(),
        }
    }

    /// A key of an editor's `keys` map, by its DOM name.
    pub fn from_editor_name(name: &str) -> Option<Key> {
        if let Some((_, key)) = EDITING_KEYS.iter().find(|(editing, _)| *editing == name) {
            return Some(*key);
        }
        if let Some(letter) = name
            .strip_prefix("Mod+Shift+")
            .and_then(single)
            .filter(|letter| letter.is_ascii_uppercase() && *letter != 'Z')
        {
            return Some(Key::ModShift(letter));
        }
        Key::from_command_name(name).filter(|key| !key.bare() && !key.history())
    }

    /// Undo and redo: a command of the field that edits, a page's `useKeyCommand` elsewhere.
    pub(super) fn history(self) -> bool {
        matches!(self, Key::Mod('Z') | Key::ModShift('Z'))
    }

    /// The command it is in an editor.
    pub(crate) fn editor_command(self) -> Option<crate::text::input::Edit> {
        use crate::text::input::Edit;
        match self {
            Key::Mod('Z') => Some(Edit::Undo),
            Key::ModShift('Z') => Some(Edit::Redo),
            Key::Mod('C') => Some(Edit::Copy),
            Key::Mod('X') => Some(Edit::Cut),
            Key::Mod('A') => Some(Edit::SelectAll),
            _ => None,
        }
    }

    /// Outside Apple, Ctrl+Y is redo as well.
    fn redoes(self, apple: bool) -> Key {
        match self {
            Key::Mod('Y') if !apple => Key::ModShift('Z'),
            key => key,
        }
    }

    fn plain_arrow(self) -> bool {
        matches!(self, Key::Left | Key::Right)
    }

    /// A command bound without a modifier (a plain arrow, Menu, a digit, a remote's or media
    /// key): never an editor's `keys`.
    fn bare(self) -> bool {
        matches!(
            self,
            Key::Left | Key::Right | Key::ContextMenu | Key::Char(_) | Key::Device(_)
        )
    }

    /// A media key: the page's even over the View's picker, an input method or its full screen.
    fn media(self) -> bool {
        matches!(self, Key::Device(index) if index >= MEDIA_START)
    }

    fn named_chord(name: &str) -> Option<Key> {
        NAMED_CHORDS
            .iter()
            .chain(PLAIN_ARROWS.iter())
            .find(|(chord, _)| *chord == name)
            .map(|(_, key)| *key)
    }

    /// A chord the platform's editing would otherwise read: offered to an editor's `keys`
    /// and the page's key commands only.
    pub(super) fn chord(self) -> bool {
        matches!(
            self,
            Key::Mod(_)
                | Key::ModShift(_)
                | Key::ModShiftUp
                | Key::ModShiftDown
                | Key::AltUp
                | Key::AltDown
                | Key::ModEnter
                | Key::ModShiftEnter
        )
    }

    pub(crate) fn editor_name(self) -> Option<String> {
        if let Key::ModShift(letter) = self
            && letter.is_ascii_uppercase()
            && letter != 'Z'
        {
            return Some(format!("Mod+Shift+{letter}"));
        }
        match EDITING_KEYS.iter().find(|(_, key)| *key == self) {
            Some((name, _)) => Some((*name).to_owned()),
            None => self
                .command_name()
                .filter(|_| !self.bare() && !self.history()),
        }
    }

    /// A page key command by its name (`Mod+K`, `Mod+Shift+P`, `Alt+ArrowUp`).
    pub fn from_command_name(name: &str) -> Option<Key> {
        if let Some(key) = Key::named_chord(name) {
            return Some(key);
        }
        if name == "ContextMenu" {
            return Some(Key::ContextMenu);
        }
        if let Some(index) = DEVICE_KEYS.iter().position(|device| *device == name) {
            return Some(Key::Device(index as u8));
        }
        if let Some(digit) = single(name).filter(char::is_ascii_digit) {
            return Some(Key::Char(digit));
        }
        let key = match name.strip_prefix("Mod+Shift+") {
            Some(rest) => Key::ModShift(single(rest)?),
            None => Key::Mod(single(name.strip_prefix("Mod+")?)?),
        };
        key.command_name().map(|_| key)
    }

    /// The name a page's `useKeyCommand` binds this key by, when it can bind it.
    pub fn command_name(self) -> Option<String> {
        match self {
            Key::Mod(key) if COMMAND_KEYS.contains(key) || self.history() => {
                Some(format!("Mod+{key}"))
            }
            Key::ModShift(key)
                if COMMAND_KEYS.contains(key)
                    || SHIFT_COMMAND_KEYS.contains(key)
                    || self.history() =>
            {
                Some(format!("Mod+Shift+{key}"))
            }
            Key::ContextMenu => Some("ContextMenu".to_owned()),
            Key::Char(digit) if digit.is_ascii_digit() => Some(digit.to_string()),
            Key::Device(index) => DEVICE_KEYS
                .get(usize::from(index))
                .map(|name| (*name).to_owned()),
            key => NAMED_CHORDS
                .iter()
                .chain(PLAIN_ARROWS.iter())
                .find(|(_, chord)| *chord == key)
                .map(|(name, _)| (*name).to_owned()),
        }
    }

    /// The key a platform adapter sends as `code`, or `None` for one the View does not use.
    pub fn from_code(code: i64) -> Option<Key> {
        let chord = |base: i64| {
            char::from_u32(u32::try_from(code.checked_sub(base)?).ok()?)
                .filter(|c| !c.is_control())
                .map(|c| c.to_ascii_uppercase())
        };
        Some(match code {
            0 => Key::Tab,
            1 => Key::Up,
            2 => Key::Down,
            3 => Key::Left,
            4 => Key::Right,
            5 => Key::Home,
            6 => Key::End,
            7 => Key::Activate,
            8 => Key::Escape,
            9 => Key::PageUp,
            10 => Key::PageDown,
            11 => Key::Space,
            12 => Key::Backspace,
            13 => Key::ShiftTab,
            14 => Key::ContextMenu,
            15 => Key::ModHome,
            16 => Key::ModEnd,
            17 => Key::ModShiftUp,
            18 => Key::ModShiftDown,
            19 => Key::AltUp,
            20 => Key::AltDown,
            21 => Key::ShiftEnter,
            22 => Key::ModEnter,
            23 => Key::ModShiftEnter,
            _ if (DEVICE_BASE..DEVICE_BASE + DEVICE_KEYS.len() as i64).contains(&code) => {
                Key::Device((code - DEVICE_BASE) as u8)
            }
            CONFIRM => Key::Confirm,
            CONFIRM_UP => Key::ConfirmUp,
            HEADSET_HOOK => Key::HeadsetHook,
            _ if code >= MOD_SHIFT_BASE => Key::ModShift(chord(MOD_SHIFT_BASE)?),
            _ if code >= MOD_BASE => Key::Mod(chord(MOD_BASE)?),
            _ => Key::Char(
                char::from_u32(u32::try_from(code.checked_sub(CHAR_BASE)?).ok()?)
                    .filter(|c| !c.is_control())?,
            ),
        })
    }
}

/// The one character `text` holds.
fn single(text: &str) -> Option<char> {
    let mut chars = text.chars();
    chars.next().filter(|_| chars.next().is_none())
}

impl ViewInteraction {
    pub(super) fn revealable<'a>(
        &'a self,
        frame: &'a PresentedFrame,
    ) -> impl Fn(&NodeSnapshot) -> bool + 'a {
        move |node| self.scroll.can_reveal(frame, node)
    }

    /// The item a composite at `container` last had focused, if the frame still shows it.
    pub(super) fn remembered<'a>(
        &'a self,
        frame: &'a PresentedFrame,
    ) -> impl Fn(usize) -> Option<usize> + 'a {
        move |container| {
            self.composite_focus
                .get(&*frame.nodes[container].identity)
                .and_then(|item| frame.index_of(item))
        }
    }

    pub(super) fn keyboard_origin(&self) -> Option<usize> {
        let frame = self.frame.as_ref()?;
        match &self.pending_focus {
            Some(pending) => frame.index_of(&pending.identity),
            None => self.keyboard_focus,
        }
    }

    /// Navigate to `index`; reveal it first if needed, then optionally activate it.
    pub(super) fn navigate(
        &mut self,
        index: usize,
        activate: bool,
        page: PageTicket,
    ) -> Vec<Effect> {
        self.navigate_to(index, activate, false, true, true, page)
    }

    /// Scrolls a focus target into view: a focus the reader's key or assistive tool moved
    /// reveals with their scroll, one the page moved with its own.
    fn reveal_focus(&mut self, frame: &PresentedFrame, index: usize, by_reader: bool) -> bool {
        if by_reader {
            self.scroll
                .reveal_by_reader(frame, &frame.nodes[index], 0.0)
        } else {
            self.scroll.reveal(frame, &frame.nodes[index])
        }
    }

    /// Focus handed back as a dialog or popover closes: the page's doing, not the reader's.
    fn restore_focus(&mut self, index: usize, page: PageTicket) -> Vec<Effect> {
        self.navigate_to(index, false, false, true, false, page)
    }

    /// Like `navigate`; `edit` starts editing a text editor it lands on (Tab, not arrows),
    /// and `reveal` scrolls the target into view (skipped on initial dialog mount so a sheet
    /// with a bottom control opens at its top instead of scrolled to its end).
    fn navigate_to(
        &mut self,
        index: usize,
        activate: bool,
        edit: bool,
        reveal: bool,
        by_reader: bool,
        page: PageTicket,
    ) -> Vec<Effect> {
        let Some(frame) = self.frame.clone() else {
            return Vec::new();
        };
        if !navigation::candidate(&frame, index, self.revealable(&frame)) {
            return Vec::new();
        }
        // A focus the pointer moved shows no ring and leaves the scroll alone: a dialog closing
        // after the window turned would scroll its invoker into the layout the window leaves.
        let visible = self.origin != super::FocusOrigin::Pointer;
        self.pending_focus = Some(PendingFocus {
            identity: frame.nodes[index].identity.to_string(),
            activate,
            page,
            visible,
            edit,
            by_reader,
        });
        let mut effects = vec![Effect::StopFling];
        if reveal && visible && self.reveal_focus(&frame, index, by_reader) {
            effects.push(Effect::Redraw);
            return effects;
        }
        effects.extend(self.finish_keyboard(page));
        effects
    }

    /// A dialog or menu that opened takes keyboard focus on its first control; one that closed
    /// returns it to what had it before. A pointer moves that focus too, without a ring.
    /// A top-layer popover takes no focus on open, nor does a dialog popover with
    /// `autoFocus={false}`; on close it returns focus to its invoker when focus was inside it or
    /// is gone, as HTML does.
    fn track_dialogs(&mut self, page: PageTicket) -> Vec<Effect> {
        let Some(frame) = self.frame.clone() else {
            return Vec::new();
        };
        let overlay = navigation::active_overlay(&frame);
        let open = overlay.map(|index| frame.nodes[index].identity.clone());
        let shown = |identity: &str| {
            frame
                .index_of(identity)
                .is_some_and(|index| frame::visible(&frame.nodes[index]))
        };
        let before = self
            .keyboard_origin()
            .map(|index| frame.nodes[index].identity.to_string())
            .or_else(|| self.invoker.clone());
        let mut effects = Vec::new();
        // A focus the page moved out, as the box closed or since, is not taken back.
        let lost = |this: &Self, layer: &str| {
            // A field a press or the page focused is edited without the keyboard's focus.
            let focus = this
                .keyboard_origin()
                .map(|index| &frame.nodes[index])
                .or_else(|| focused_editor(&frame));
            focus.is_none_or(|focus| {
                let focus = &focus.identity;
                focus.starts_with(layer) && focus.as_bytes().get(layer.len()) == Some(&b'/')
            })
        };
        // Dialogs no longer shown hand focus back, innermost first.
        while let Some((dialog, _)) = self.dialogs.last() {
            if shown(dialog) {
                break;
            }
            let (dialog, restore) = self.dialogs.pop().unwrap();
            if lost(self, &dialog)
                && let Some(index) = restore.and_then(|identity| frame.index_of(&identity))
            {
                effects.extend(self.restore_focus(index, page));
            }
        }
        while let Some((popover, _)) = self.popovers.last() {
            if shown(popover) {
                break;
            }
            let (popover, restore) = self.popovers.pop().unwrap();
            if lost(self, &popover)
                && let Some(index) = restore.and_then(|identity| frame.index_of(&identity))
            {
                effects.extend(self.restore_focus(index, page));
            }
        }
        for node in frame.nodes.iter() {
            let popover = node.panel
                && !node.modal
                && node.role.as_deref() != Some("menu")
                && frame::visible(node);
            if popover
                && !self
                    .popovers
                    .iter()
                    .any(|(open, _)| *open == *node.identity)
            {
                self.popovers
                    .push((node.identity.to_string(), before.clone()));
            }
        }
        if let Some(dialog) = open
            && self.dialogs.last().is_none_or(|(top, _)| *top != dialog)
        {
            // A menu returns focus to the control that opened it, wherever focus was: a tap on
            // a menu item opens its submenu while focus still rests on the menu's first item.
            let opener = self.invoker.clone().filter(|identity| {
                overlay.is_some_and(|index| frame.nodes[index].role.as_deref() == Some("menu"))
                    && frame
                        .index_of(identity)
                        .is_some_and(|index| frame.nodes[index].states[2] == Some(true))
            });
            // A focus the page asked for inside it, in the commit that opened it, stays.
            let asked = self.keyboard_focus.is_some_and(|focus| {
                let focus = &frame.nodes[focus].identity;
                focus.starts_with(&*dialog) && focus.as_bytes().get(dialog.len()) == Some(&b'/')
            });
            // Closing returns focus to what opened it, not to the control asked for inside.
            let before = if asked {
                self.invoker.clone()
            } else {
                before.clone()
            };
            self.dialogs.push((dialog.to_string(), opener.or(before)));
            if let Some(first) = overlay.filter(|_| !asked).and_then(|overlay| {
                navigation::first_inside(
                    &frame,
                    overlay,
                    self.revealable(&frame),
                    self.remembered(&frame),
                )
            }) {
                effects.extend(self.navigate_to(first, false, false, false, false, page));
            }
        }
        effects
    }

    /// A close request reaches the View while the frame shows a box that takes one.
    pub fn close_request(&mut self, reason: &'static str) -> Option<Vec<Effect>> {
        let frame = self.frame.as_ref()?;
        if !frame.nodes.iter().any(|node| node.close_request) {
            return None;
        }
        self.dispatches.push(super::Dispatch::Escape { reason });
        Some(vec![Effect::Dispatch])
    }

    pub(super) fn finish_keyboard(&mut self, page: PageTicket) -> Vec<Effect> {
        let mut effects = self.track_dialogs(page);
        effects.extend(self.finish_pending(page));
        effects
    }

    fn finish_pending(&mut self, page: PageTicket) -> Vec<Effect> {
        let Some(pending) = self.pending_focus.take() else {
            return Vec::new();
        };
        let Some(frame) = self.frame.clone() else {
            return Vec::new();
        };
        if pending.page != page {
            return Vec::new();
        }
        let Some(index) = frame.index_of(&pending.identity) else {
            return Vec::new();
        };
        if !navigation::candidate(&frame, index, self.revealable(&frame)) {
            return Vec::new();
        }
        if pending.visible && self.reveal_focus(&frame, index, pending.by_reader) {
            self.pending_focus = Some(pending);
            return vec![Effect::Redraw];
        }
        if !frame::visible(&frame.nodes[index]) {
            return Vec::new();
        }
        let changed = self.keyboard_focus != Some(index);
        self.keyboard_focus = Some(index);
        if let Some((container, _)) = Composites::new(&frame).container_of(index) {
            self.composite_focus.insert(
                frame.nodes[container].identity.to_string(),
                frame.nodes[index].identity.to_string(),
            );
        }
        self.focus_visible = pending.visible;
        let mut effects = vec![Effect::FocusRing {
            node: index,
            visible: pending.visible,
        }];
        // Focus has one owner: an editor it leaves stops editing, unless the target starts
        // editing itself (the input method then moves straight to it, keyboard up).
        let target = &frame.nodes[index];
        let edits =
            (pending.activate && frame::editable(target)) || (pending.edit && text_editor(target));
        if !edits
            && let Some(editor) = frame.nodes.iter().find(|node| {
                node.identity != target.identity
                    && node
                        .input
                        .as_ref()
                        .is_some_and(|input| input.edit_token.is_some())
            })
        {
            self.dispatches.push(super::Dispatch::BlurEditor {
                identity: editor.identity.to_string(),
            });
            effects.push(Effect::Dispatch);
        }
        if changed && let Some(id) = self.ids.id(index) {
            effects.push(Effect::Accessibility(AccessibilityEffect::InputFocused {
                id,
            }));
        }
        if pending.activate {
            effects.extend(self.activate(index, None, false, ClickInfo::keyboard(false)));
        } else if pending.edit && text_editor(&frame.nodes[index]) {
            // Tab onto a text editor starts editing, as a click does: caret, IME and
            // the focused styles. A date or time editor keeps its picker for a deliberate press.
            effects.extend(self.activate(index, None, false, ClickInfo::keyboard(false)));
            if let Some(activation) = &mut self.activation {
                activation.keyboard = true;
            }
        }
        effects
    }

    /// A hardware key while an editor owns focus, offered before the editor and its input method
    /// see it. A composing editor keeps its keys until Return ends the word. An
    /// Escape the page did not list closes the topmost overlay. Otherwise the editor keeps it.
    /// `repeat` is the platform's auto-repeat flag, when it gives one.
    pub fn editor_key(&mut self, key: Key, repeat: Option<bool>) -> (bool, Vec<Effect>) {
        if self.inert {
            return (false, Vec::new());
        }
        let Some(frame) = self.frame.clone() else {
            return (false, Vec::new());
        };
        let Some(editor) = frame.nodes.iter().find(|node| {
            node.input
                .as_ref()
                .is_some_and(|input| input.edit_token.is_some())
        }) else {
            return (false, Vec::new());
        };
        let composing = editor
            .input
            .as_ref()
            .and_then(|input| input.edit.as_ref())
            .is_some_and(|edit| edit.composition.is_some());
        // Backspace is the page's only at the start: elsewhere the editor deletes a whole
        // character and repeats while held, which a handler cannot. The worker looks again. The
        // other keys heard only at an edge reach it as the edits their platform makes of them.
        let at_start = editor
            .input
            .as_ref()
            .and_then(|input| input.edit.as_ref())
            .is_none_or(|edit| edit.selection == [0, 0]);
        if let Key::Device(_) = key {
            return match self.device_key(&frame, key, repeat) {
                Some(effects) => (true, effects),
                None => (false, Vec::new()),
            };
        }
        let key = key.redoes(Key::APPLE);
        let edits = editor
            .input
            .as_ref()
            .is_some_and(|input| !input.attributes.read_only);
        // Undo is the field's, by whatever way it is asked for: the platform sends it as an edit.
        let own = key.at_edge_only() && !(key == Key::Backspace && at_start);
        if (composing && key != Key::Activate) || own || (key.history() && edits) {
            return (false, Vec::new());
        }
        if self.editor_key_dispatch(&frame, editor, key, repeat) {
            return (true, vec![Effect::Dispatch]);
        }
        self.editor_key_unlisted(&frame, editor, key, repeat)
    }

    /// The View's own use of a key in an editor that does not list it.
    fn editor_key_unlisted(
        &mut self,
        frame: &PresentedFrame,
        editor: &NodeSnapshot,
        key: Key,
        repeat: Option<bool>,
    ) -> (bool, Vec<Effect>) {
        if let Some(effects) = self.key_command(frame, key, repeat) {
            return (true, effects);
        }
        if key == Key::Escape
            && let Some(effects) = self.close_request("escape")
        {
            return (true, effects);
        }
        if key.scrolls(Key::APPLE) {
            self.dispatches.push(super::Dispatch::ScrollEditor {
                identity: editor.identity.to_string(),
                key,
            });
            return (true, vec![Effect::Dispatch]);
        }
        (false, Vec::new())
    }

    /// A listed key its handler let pass, less what the editor itself did with it.
    pub fn editor_key_left(
        &mut self,
        key: Key,
        repeat: Option<bool>,
        page: PageTicket,
    ) -> (bool, Vec<Effect>) {
        let Some(frame) = self.frame.clone().filter(|_| !self.inert) else {
            return (false, Vec::new());
        };
        if matches!(key, Key::Tab | Key::ShiftTab) {
            return self.key(Key::Tab, key == Key::ShiftTab, repeat == Some(true), page);
        }
        match focused_editor(&frame) {
            Some(editor) => self.editor_key_unlisted(&frame, editor, key, repeat),
            None => (false, Vec::new()),
        }
    }

    pub(crate) fn editing(&self) -> bool {
        self.frame
            .as_ref()
            .is_some_and(|frame| focused_editor(frame).is_some())
    }

    /// The final change of a composed word can move focus too.
    pub(crate) fn holds_return(&self, identity: &str, action: bool) -> bool {
        self.frame
            .as_ref()
            .and_then(|frame| frame.nodes[frame.index_of(identity)?].input.as_ref())
            .is_some_and(|input| {
                input
                    .edit
                    .as_ref()
                    .is_some_and(|edit| edit.composition.is_some())
                    || (action || !input.ime.return_inserts_newline)
                        && (input.on_submit.is_some()
                            || matches!(
                                input.attributes.enter_key_hint.as_deref(),
                                Some("next" | "previous")
                            ))
            })
    }

    /// Whether editor `identity` lists `key` in its `keys`.
    pub(crate) fn hears_key(&self, identity: &str, key: Key) -> bool {
        self.frame
            .as_ref()
            .and_then(|frame| frame.nodes[frame.index_of(identity)?].key_map.as_ref())
            .is_some_and(|(_, keys)| keys.contains(&key))
    }

    /// Whether the page hears `command` in editor `identity`.
    pub(crate) fn hears_command(&self, identity: &str, command: &crate::text::input::Edit) -> bool {
        self.frame
            .as_ref()
            .and_then(|frame| frame.nodes[frame.index_of(identity)?].input.as_ref())
            .is_some_and(|input| match command.copy() {
                Some(cut) => input.hears_copy[usize::from(cut)],
                None if matches!(command, crate::text::input::Edit::SelectAll) => {
                    input.hears_select_all
                }
                None => command.history().is_some() && input.hears_history,
            })
    }

    /// A keyboard focus waits for the frame that shows its target.
    pub(crate) fn focus_pending(&self) -> bool {
        self.pending_focus.is_some()
    }

    /// Scrolls what is around editor `identity` as `key` does, the nearest box with room first.
    pub fn scroll_around(&mut self, identity: &str, key: Key) -> Vec<Effect> {
        let Some(frame) = self.frame.clone() else {
            return Vec::new();
        };
        let forward = matches!(key, Key::End | Key::PageDown);
        let Some(id) = frame
            .index_of(identity)
            .and_then(|index| {
                self.scroll.movable_toward(
                    frame.nodes[index].scroll_parent.as_deref(),
                    if forward { 1 } else { -1 },
                    ScrollAxis::Vertical,
                )
            })
            .map(str::to_owned)
        else {
            return Vec::new();
        };
        let moved = match key {
            Key::Home => self.scroll.scroll_to_by_reader(&id, 0.0),
            Key::End => self.scroll.scroll_to_by_reader(&id, f32::MAX),
            _ => {
                let page = frame
                    .nodes
                    .iter()
                    .find(|node| node.scroll.as_ref().is_some_and(|scroll| scroll.id == id))
                    .map_or(0.0, |node| node.visible_bounds[3] * SCROLL_PAGE);
                self.scroll
                    .scroll_by(&id, if forward { page } else { -page })
            }
        };
        if moved {
            vec![Effect::StopFling, Effect::Redraw]
        } else {
            Vec::new()
        }
    }

    pub(super) fn press_return(
        &mut self,
        frame: &PresentedFrame,
        editor: &crate::scene::node::NodeSnapshot,
        key: Key,
    ) {
        self.dispatches.push(super::Dispatch::SubmitEditor {
            commit: frame.commit,
            identity: editor.identity.to_string(),
            token: editor.input.as_ref().and_then(|input| input.edit_token),
            key,
        });
    }

    /// Queues `key` for `editor`'s `keys` when its map lists it.
    pub(super) fn editor_key_dispatch(
        &mut self,
        frame: &PresentedFrame,
        editor: &crate::scene::node::NodeSnapshot,
        key: Key,
        repeat: Option<bool>,
    ) -> bool {
        let Some((handle, keys)) = &editor.key_map else {
            return false;
        };
        if key.editor_name().is_none() || !keys.contains(&key) {
            return false;
        }
        if matches!(key, Key::Activate | Key::ShiftEnter) {
            self.press_return(frame, editor, key);
            return true;
        }
        let commanded = !key.bare() && self.binds_key(key);
        self.dispatches.push(super::Dispatch::EditorKey {
            commit: frame.commit,
            handle: *handle,
            identity: editor.identity.to_string(),
            key,
            repeat,
            commanded,
        });
        true
    }

    /// The keys the page's `useKeyCommand`s bind, by name, each with whether it runs again on
    /// key repeat; the View sends them on change.
    pub fn set_key_commands(&mut self, commands: &[(String, bool)]) {
        self.key_commands = commands
            .iter()
            .filter_map(|(name, repeat)| Some((Key::from_command_name(name)?, *repeat)))
            .collect();
    }

    pub(crate) fn binds_key(&self, key: Key) -> bool {
        !self.inert && self.key_commands.iter().any(|(bound, _)| *bound == key)
    }

    /// A remote's or media key: it means nothing to focus, so it is always the page's command
    /// when one binds it. An unbound media key goes to the host's router (the playing video or
    /// audio player); `None` when nothing takes it.
    fn device_key(
        &mut self,
        frame: &PresentedFrame,
        key: Key,
        repeat: Option<bool>,
    ) -> Option<Vec<Effect>> {
        if let Some(effects) = self.bound_command(frame, key, repeat) {
            return Some(effects);
        }
        let name = key.command_name()?;
        (key.media() && crate::renderer::video::route_media_key(&name, repeat.unwrap_or(false)))
            .then(Vec::new)
    }

    /// Queues `key` for the page's `useKeyCommand` when one binds it; `None` when it is not
    /// taken. A bare key is never one here: [`Self::plain_command`] runs a plain arrow
    /// or a digit once nothing focused used it, [`Self::device_key`] a remote's or media key.
    pub(super) fn key_command(
        &mut self,
        frame: &PresentedFrame,
        key: Key,
        repeat: Option<bool>,
    ) -> Option<Vec<Effect>> {
        if key.bare() {
            return None;
        }
        self.bound_command(frame, key, repeat)
    }

    /// A plain ← or → or a digit the focused element did not use, for the page's command: not
    /// with an editor focused (its caret moves, a digit is text); an arrow neither in a composite
    /// (a menu, list, tab list, radio group, toolbar, tree or grid moves between its items).
    fn plain_command(
        &mut self,
        frame: &PresentedFrame,
        key: Key,
        origin: Option<usize>,
        repeat: bool,
    ) -> Option<Vec<Effect>> {
        let editing = frame.nodes.iter().any(|node| {
            node.input
                .as_ref()
                .is_some_and(|input| input.edit_token.is_some())
        });
        let composite = origin.is_some_and(|index| {
            frame.node(index).is_some_and(|node| node.input.is_some())
                || Composites::new(frame).container_of(index).is_some()
        });
        let digit = matches!(key, Key::Char(digit) if digit.is_ascii_digit());
        if editing || !(digit || key.plain_arrow() && !composite) {
            return None;
        }
        self.bound_command(frame, key, Some(repeat))
    }

    /// Queues the page's command for `key` when one binds it. The View's picker is modal: while
    /// it is open only a remote's and media keys reach the page.
    fn bound_command(
        &mut self,
        frame: &PresentedFrame,
        key: Key,
        repeat: Option<bool>,
    ) -> Option<Vec<Effect>> {
        let (_, repeats) = *self.key_commands.iter().find(|(bound, _)| *bound == key)?;
        let name = key.command_name()?;
        if !matches!(key, Key::Device(_))
            && frame
                .nodes
                .iter()
                .any(|node| node.test_id == "lx-picker" && frame::visible(node))
        {
            return None;
        }
        // A held key arrives again at the key-repeat rate; unless its binding repeats it runs
        // once, and its repeats are taken so they reach nothing else. Where a platform gives no
        // repeat flag, the same key within 150 ms of the last is a repeat.
        let again = match repeat {
            Some(repeat) => repeat,
            None => {
                let now = std::time::Instant::now();
                let again = self.last_key_command.is_some_and(|(last, at)| {
                    last == key && now.duration_since(at) < std::time::Duration::from_millis(150)
                });
                self.last_key_command = Some((key, now));
                again
            }
        };
        if again && !repeats {
            return Some(Vec::new());
        }
        self.dispatches.push(super::Dispatch::KeyCommand {
            key: name,
            repeat: again,
        });
        Some(vec![Effect::Dispatch])
    }

    /// Hardware keys while no editor owns focus. Returns whether the key was consumed.
    pub fn key(
        &mut self,
        key: Key,
        shift: bool,
        repeat: bool,
        page: PageTicket,
    ) -> (bool, Vec<Effect>) {
        if self.inert {
            return (false, Vec::new());
        }
        let Some(frame) = self.frame.clone() else {
            return (false, Vec::new());
        };
        if let Key::Device(_) = key {
            return match self.device_key(&frame, key, Some(repeat)) {
                Some(effects) => (true, effects),
                None => (false, Vec::new()),
            };
        }
        if matches!(key, Key::Confirm | Key::ConfirmUp) {
            return self.confirm(&frame, key, shift, repeat, page);
        }
        if key == Key::HeadsetHook {
            let play_pause = Key::from_command_name("MediaPlayPause").unwrap_or(key);
            return match self.bound_command(&frame, play_pause, Some(repeat)) {
                Some(effects) => (true, effects),
                None => (false, Vec::new()),
            };
        }
        // As on the web, Space on a link is the platform's (it scrolls), not a press; in an
        // editor it is text, which reaches the editor through the input method.
        let key = match key {
            Key::Space
                if frame.nodes.iter().any(|node| {
                    node.input
                        .as_ref()
                        .is_some_and(|input| input.edit_token.is_some())
                }) || self
                    .keyboard_origin()
                    .and_then(|index| frame.node(index))
                    .is_some_and(|node| {
                        // A link's role, not its `to`: a menu item that navigates still presses.
                        (node.link && node.role.as_deref() != Some("menuitem"))
                            || node.input.is_some()
                    }) =>
            {
                return (false, Vec::new());
            }
            Key::Space => Key::Activate,
            Key::Mod(key) if shift => Key::ModShift(key),
            key => key.redoes(Key::APPLE),
        };
        // With an editor focused, its own path offered the chord already: a decline there
        // (an input method composing) stands.
        let editing = frame.nodes.iter().any(|node| {
            node.input
                .as_ref()
                .is_some_and(|input| input.edit_token.is_some())
        });
        if key.chord() {
            return match (!editing)
                .then(|| self.key_command(&frame, key, Some(repeat)))
                .flatten()
            {
                Some(effects) => (true, effects),
                None => (false, Vec::new()),
            };
        }
        self.origin = super::FocusOrigin::Keyboard;
        // The View's picker takes the keys while it is open: arrows, pages, Return, Escape, digits.
        if frame.nodes.iter().any(|node| node.test_id == "lx-picker") {
            let name = match key {
                Key::Up => Some("ArrowUp".to_owned()),
                Key::Down => Some("ArrowDown".to_owned()),
                Key::Left => Some("ArrowLeft".to_owned()),
                Key::Right => Some("ArrowRight".to_owned()),
                Key::PageUp => Some("PageUp".to_owned()),
                Key::PageDown => Some("PageDown".to_owned()),
                Key::Activate => Some("Enter".to_owned()),
                Key::Escape => Some("Escape".to_owned()),
                Key::Char(character) if !character.is_control() => Some(character.to_string()),
                _ => None,
            };
            if let Some(key) = name {
                self.dispatches.push(super::Dispatch::PickerKey { key });
                return (true, vec![Effect::Dispatch]);
            }
        }
        if key == Key::Escape {
            // Consumed only while a dialog, menu or light-dismiss popover is open; otherwise the
            // platform may use it too.
            let open =
                !self.dialogs.is_empty() || frame.nodes.iter().any(|node| node.close_request);
            self.dispatches
                .push(super::Dispatch::Escape { reason: "escape" });
            return (open, vec![Effect::Dispatch]);
        }
        // A tap focuses an editor without moving keyboard focus; keys start from it, or Tab
        // would land on the first field again when the tapped one is first.
        let origin = self.keyboard_origin().or_else(|| {
            frame.nodes.iter().position(|node| {
                node.input
                    .as_ref()
                    .is_some_and(|input| input.edit_token.is_some())
            })
        });
        // Ctrl+Home and Ctrl+End mean more than Home and End only in a grid.
        let key = match key {
            Key::ModHome | Key::ModEnd
                if !origin.is_some_and(|index| {
                    matches!(
                        Composites::new(&frame).container_of(index),
                        Some((_, crate::interaction::composite::Composite::Grid))
                    )
                }) =>
            {
                if key == Key::ModHome {
                    Key::Home
                } else {
                    Key::End
                }
            }
            key => key,
        };
        if key == Key::ContextMenu {
            // An editor keeps the Menu key, as it keeps a digit.
            if editing {
                return (false, Vec::new());
            }
            if let Some(effects) = self.open_context_menu(&frame, origin) {
                return (true, effects);
            }
            // No `onContextMenu` at or around the focus: the page's Menu command, when it binds one.
            return match self.bound_command(&frame, key, Some(repeat)) {
                Some(effects) => (true, effects),
                None => (false, Vec::new()),
            };
        }
        // Arrows, Home and End on a focused reorder handle move its child.
        if let Some(index) = origin
            && let Some(effects) = self.reorder_key(index, key)
        {
            return (true, effects);
        }
        if let Some(index) = origin
            && let Some(node) = frame.node(index).filter(|node| frame::slider_enabled(node))
        {
            let range = node.range.clone().unwrap();
            let value = self.slider.value(node).unwrap_or(range.value);
            let next = match key {
                Key::Left | Key::Down => Some(slider::shift(&range, value, -1)),
                Key::Right | Key::Up => Some(slider::shift(&range, value, 1)),
                Key::Home => Some(range.min),
                Key::End => Some(range.max),
                _ => None,
            };
            if let Some(next) = next {
                return (true, self.propose_number(index, next, page));
            }
            if key == Key::Activate {
                return (true, Vec::new());
            }
        }
        // In a composite (menu, tab list, radio group, toolbar, list box, tree) arrows move between
        // its items, Home and End go to the ends and, where ARIA's pattern has it, a character jumps
        // to the next item whose name starts with it.
        // In a menu the arrow pointing forward opens the focused item's submenu; the arrow pointing
        // back closes the submenu focus is in.
        if let Some(index) = origin
            && matches!(key, Key::Left | Key::Right)
            && let Some((container, crate::interaction::composite::Composite::Menu)) =
                Composites::new(&frame).container_of(index)
        {
            let forward = (key == Key::Right) != frame.nodes[container].rtl;
            if forward && frame.nodes[index].states[2] == Some(false) {
                return (
                    true,
                    self.activate(index, None, false, ClickInfo::keyboard(shift)),
                );
            }
            if !forward && self.in_submenu(&frame, index) {
                self.dispatches
                    .push(super::Dispatch::Escape { reason: "escape" });
                return (true, vec![Effect::Dispatch]);
            }
        }
        // In a tree the arrow pointing forward opens a closed branch and the arrow pointing back
        // closes an open one; on any other item they move to its first child and to its parent.
        if let Some(index) = origin
            && matches!(key, Key::Left | Key::Right)
            && let Some((container, crate::interaction::composite::Composite::Tree)) =
                Composites::new(&frame).container_of(index)
        {
            let forward = (key == Key::Right) != frame.nodes[container].rtl;
            if frame.nodes[index].states[2] == Some(!forward)
                && frame::clickable(&frame.nodes[index])
            {
                return (
                    true,
                    self.activate(index, None, false, ClickInfo::keyboard(shift)),
                );
            }
        }
        // A grid that pages (a calendar's months) hears PageUp and PageDown itself.
        if let Some(index) = origin
            && matches!(key, Key::PageUp | Key::PageDown)
            && let Some((container, crate::interaction::composite::Composite::Grid)) =
                Composites::new(&frame).container_of(index)
            && let Some(handle) = frame.nodes[container].on_page
        {
            self.dispatches.push(super::Dispatch::GridPage {
                commit: frame.commit,
                handle,
                identity: frame.nodes[container].identity.to_string(),
                next: key == Key::PageDown,
            });
            return (true, vec![Effect::Dispatch]);
        }
        if let Some(index) = origin
            && let Some((target, activate)) = self.composite_key(&frame, index, key)
        {
            return (
                true,
                target
                    .map(|next| self.navigate(next, activate, page))
                    .unwrap_or_default(),
            );
        }
        // Arrows on its own axis, Home and End step a drag element through its points in order.
        if let Some(index) = origin
            && let Some(node) = frame.node(index).filter(|node| frame::draggable(node))
        {
            let drag = node.drag.as_ref().unwrap();
            let horizontal = drag.axis == ScrollAxis::Horizontal;
            let release = match key {
                Key::Right if horizontal => self.drag.step(&node.identity, 1),
                Key::Left if horizontal => self.drag.step(&node.identity, -1),
                Key::Down if !horizontal => self.drag.step(&node.identity, 1),
                Key::Up if !horizontal => self.drag.step(&node.identity, -1),
                Key::Home => self.drag.go(&node.identity, 0),
                Key::End => self.drag.go(&node.identity, drag.points.len() - 1),
                Key::Activate if !frame::hit_target(node) => return (true, Vec::new()),
                _ => None,
            };
            if release.is_some() {
                return (true, vec![Effect::Redraw]);
            }
            if matches!(key, Key::Home | Key::End)
                || (horizontal && matches!(key, Key::Left | Key::Right))
                || (!horizontal && matches!(key, Key::Up | Key::Down))
            {
                return (true, Vec::new());
            }
        }
        // Arrows on its axis step an `onPointer` element that reports a value; Up is more.
        if let Some(index) = origin
            && let Some(node) = frame.node(index).filter(|node| frame::steppable(node))
        {
            let vertical = node
                .on_pointer_event
                .is_some_and(|(_, keeps)| keeps == [false, true]);
            let forward = match key {
                Key::Right if !vertical => Some(true),
                Key::Left if !vertical => Some(false),
                Key::Up if vertical => Some(true),
                Key::Down if vertical => Some(false),
                _ => None,
            };
            if let Some(forward) = forward {
                let identity = node.identity.to_string();
                return (true, self.pointer_step(&identity, forward));
            }
        }
        // `+` (or `=`) and `-` zoom the nearest `onPinch` element, from anywhere inside it.
        if let Some(index) = origin
            && let Key::Char(character @ ('+' | '=' | '-')) = key
            && let Some(target) = Self::zoom_target(&frame, index)
        {
            return (true, self.zoom_step(target, character != '-'));
        }
        // Arrows and pages pan a focused `onPinch` element that hears `onWheel`. A ← or → that
        // does not move it (not zoomed in) is the page's command, a viewer's previous and next.
        if let Some(index) = origin
            && frame.node(index).is_some_and(frame::zoomable)
            && let Some(delta) = self.wheel_key_delta(index, key)
        {
            let effects = self.wheel_step(index, delta);
            if effects.is_empty()
                && !shift
                && let Some(effects) = self.plain_command(&frame, key, origin, repeat)
            {
                return (true, effects);
            }
            return (!effects.is_empty(), effects);
        }
        // Arrows change a select's choice without opening its picker, as on the Web.
        if matches!(key, Key::Left | Key::Right | Key::Up | Key::Down)
            && let Some(index) = origin
            && let Some(select) = frame.nodes[index]
                .select
                .as_ref()
                .filter(|s| s.on_select.is_some())
        {
            let forward = matches!(key, Key::Right | Key::Down);
            let count = select.options.len();
            let start =
                select
                    .selected
                    .unwrap_or(if forward { count.saturating_sub(1) } else { 0 });
            let next = (1..count)
                .map(|step| {
                    if forward {
                        (start + step) % count
                    } else {
                        (start + count - step) % count
                    }
                })
                .find(|candidate| select.options[*candidate].enabled);
            if let Some(next) = next {
                self.dispatches.push(Dispatch::Select {
                    commit: frame.commit,
                    identity: frame.nodes[index].identity.to_string(),
                    index: next,
                    value: select.options[next].value.clone(),
                });
                return (true, vec![Effect::Dispatch]);
            }
            return (true, Vec::new());
        }
        if matches!(key, Key::Tab | Key::Up | Key::Down) {
            let direction = if shift || key == Key::Up { -1 } else { 1 };
            if let Some(next) = navigation::next(
                &frame,
                origin,
                direction,
                self.revealable(&frame),
                self.remembered(&frame),
            ) {
                return (
                    true,
                    self.navigate_to(next, false, key == Key::Tab, true, true, page),
                );
            }
        }
        if key == Key::Activate {
            if let Some(pending) = &mut self.pending_focus {
                if !repeat {
                    pending.activate = true;
                }
                return (true, Vec::new());
            }
            if let Some(index) = self.keyboard_focus {
                return (
                    true,
                    // A held key repeats only a `repeat` button's press.
                    if repeat && !frame.nodes.get(index).is_some_and(|node| node.repeat) {
                        Vec::new()
                    } else {
                        self.activate(index, None, false, ClickInfo::keyboard(shift))
                    },
                );
            }
        }
        // A plain arrow or a digit nothing focused used above is the page's command when it binds
        // one; a digit may need Shift to type (AZERTY's top row).
        if (!shift || matches!(key, Key::Char(_)))
            && let Some(effects) = self.plain_command(&frame, key, origin, repeat)
        {
            return (true, effects);
        }
        (false, Vec::new())
    }

    /// The nearest `onContextMenu` element at or around the element at `origin`.
    fn context_menu_target(frame: &PresentedFrame, origin: Option<usize>) -> Option<usize> {
        let identity = frame.node(origin?)?.identity.to_string();
        (0..frame.nodes.len()).rev().find(|&index| {
            let other = &frame.nodes[index];
            other.on_context_menu.is_some()
                && (Some(index) == origin || identity.starts_with(&format!("{}/", other.identity)))
        })
    }

    /// Opens the nearest `onContextMenu` at or around the element at `origin`.
    fn open_context_menu(
        &mut self,
        frame: &PresentedFrame,
        origin: Option<usize>,
    ) -> Option<Vec<Effect>> {
        let target = Self::context_menu_target(frame, origin)?;
        let [x, y, w, h] = frame.node(origin?)?.bounds;
        self.context_menu_dispatch(frame, target, [x + w * 0.5, y + h * 0.5], "keyboard")
            .then(|| vec![Effect::Dispatch])
    }

    /// A remote's OK. Where an `onContextMenu` is around the focus the press waits: held, it
    /// opens that menu; released first, it presses as Enter. Elsewhere it is Enter at once.
    fn confirm(
        &mut self,
        frame: &PresentedFrame,
        key: Key,
        shift: bool,
        repeat: bool,
        page: PageTicket,
    ) -> (bool, Vec<Effect>) {
        if key == Key::ConfirmUp {
            return match self.confirm_held.take() {
                Some(false) => self.key(Key::Activate, shift, false, page),
                Some(true) => (true, Vec::new()),
                None => (false, Vec::new()),
            };
        }
        match self.confirm_held {
            Some(false) if repeat => {
                self.confirm_held = Some(true);
                let origin = self.keyboard_origin();
                let effects = self.open_context_menu(frame, origin).unwrap_or_default();
                (true, effects)
            }
            Some(_) => (true, Vec::new()),
            None => {
                if !repeat && Self::context_menu_target(frame, self.keyboard_origin()).is_some() {
                    self.confirm_held = Some(false);
                    return (true, Vec::new());
                }
                self.key(Key::Activate, shift, repeat, page)
            }
        }
    }

    /// Whether the menu holding `index` is the open one on top and opened from a menu item.
    fn in_submenu(&self, frame: &PresentedFrame, index: usize) -> bool {
        let focus: &str = &frame.nodes[index].identity;
        self.dialogs.last().is_some_and(|(menu, opener)| {
            focus.starts_with(menu.as_str())
                && focus.as_bytes().get(menu.len()) == Some(&b'/')
                && opener
                    .as_deref()
                    .and_then(|opener| frame.index_of(opener))
                    .is_some_and(|opener| frame.nodes[opener].role.as_deref() == Some("menuitem"))
        })
    }

    /// A composite key on item `index`: `None` when the key is not one, else the item to focus
    /// (`None` when there is none) and whether arriving activates it.
    fn composite_key(
        &self,
        frame: &PresentedFrame,
        index: usize,
        key: Key,
    ) -> Option<(Option<usize>, bool)> {
        let composites = Composites::new(frame);
        let (container, kind) = composites.container_of(index)?;
        let revealable = self.revealable(frame);
        if let Key::Char(character) = key {
            if !kind.types_ahead() || character.is_whitespace() {
                return None;
            }
            let items = composites.items(frame, container, &revealable);
            let at = items.iter().position(|item| *item == index)?;
            let name = |i: usize| {
                self.semantics()
                    .and_then(|semantics| semantics.ids.id(i).and_then(|id| semantics.node(id)))
                    .map(|node| node.name.to_lowercase())
                    .unwrap_or_default()
            };
            let wanted = character.to_lowercase().to_string();
            let target = (1..=items.len())
                .map(|step| items[(at + step) % items.len()])
                .find(|i| name(*i).starts_with(&wanted));
            return Some((target, false));
        }
        let movement = kind.movement(key, frame.nodes[container].rtl)?;
        let target = composites.step(frame, index, movement, &revealable);
        // A tree's Left and Right reach nothing on a leaf or a closed item; they stay consumed.
        let activate = kind.activates() && !matches!(movement, Move::Child | Move::Parent);
        Some((target, activate))
    }

    /// The host view gained keyboard focus from the system focus search.
    pub fn focus_entered(&mut self, backward: bool, page: PageTicket) -> Vec<Effect> {
        let Some(frame) = self.frame.clone() else {
            return Vec::new();
        };
        self.origin = super::FocusOrigin::Keyboard;
        match navigation::next(
            &frame,
            self.keyboard_origin(),
            if backward { -1 } else { 1 },
            self.revealable(&frame),
            self.remembered(&frame),
        ) {
            Some(next) => self.navigate_to(next, false, true, true, true, page),
            None => Vec::new(),
        }
    }

    pub fn focus_left(&mut self) -> Vec<Effect> {
        self.slider.cancel();
        self.pending_focus = None;
        self.keyboard_focus = None;
        let mut effects = vec![Effect::ClearFocusRing];
        effects.extend(self.sync_slider_press());
        effects
    }

    // ---- accessibility -------------------------------------------------
}

fn text_editor(node: &NodeSnapshot) -> bool {
    frame::editable(node)
        && node
            .input
            .as_ref()
            .is_some_and(|input| input.attributes.picker.is_none())
}

#[cfg(test)]
mod tests {
    use super::Key;

    #[test]
    fn ctrl_y_is_redo_and_command_y_is_not() {
        assert_eq!(Key::Mod('Y').redoes(false), Key::ModShift('Z'));
        assert_eq!(Key::Mod('Y').redoes(true), Key::Mod('Y'));
    }
}
