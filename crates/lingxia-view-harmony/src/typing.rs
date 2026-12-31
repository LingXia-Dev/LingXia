//! The platform-neutral half of the input method binding: what the input method sees of the
//! focused editor, what it types as the session's edits, and how what waited is played back.
use lingxia_view::interaction::held_input::HeldInput;
use lingxia_view::interaction::ime::{Keyboard, ReturnKey};
use lingxia_view::interaction::view::{DEVICE_BASE, HeldKey, Key, Modifiers};
use lingxia_view::session::host::{CaretState, MenuAction, paste_request};
use lingxia_view::text::caret::{CaretKey, motions};
use serde_json::{Value, json};
use std::ops::Range;

/// What the input method sees of the focused editor.
#[derive(Clone, Debug)]
pub(crate) struct Mirror {
    pub(crate) page: i64,
    /// The editor's frame identity and edit token, which every request names.
    pub(crate) identity: String,
    pub(crate) token: u64,
    pub(crate) text: Vec<u16>,
    pub(crate) anchor: u32,
    pub(crate) focus: u32,
    pub(crate) composition: Option<(u32, u32)>,
    /// Edit batches the core has not answered; frames do not overwrite the mirror meanwhile.
    pub(crate) in_flight: u32,
    /// The core answers where one of them put the caret; until then it is not known here.
    pub(crate) moved: bool,
    /// The clipboard is being asked; one of `in_flight` until it answers or the wait ends.
    asking: bool,
    /// Tells one question to the clipboard from the ones before it.
    asked: u64,
    pub(crate) keyboard: Keyboard,
    pub(crate) return_key: ReturnKey,
    pub(crate) secure: bool,
    pub(crate) multiline: bool,
    pub(crate) fill: Fill,
    /// The caret on screen, device pixels: left, top, width, height.
    pub(crate) cursor: Option<[f64; 4]>,
}

/// The keyboard configuration of a frame node's input, by field (the input type is not exported).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ime {
    pub(crate) keyboard: Keyboard,
    pub(crate) return_key: ReturnKey,
    pub(crate) secure: bool,
    pub(crate) multiline: bool,
    pub(crate) fill: Fill,
}

/// The `autoComplete` tokens the input method has its own text type for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fill {
    None,
    Username,
    CurrentPassword,
    NewPassword,
    OneTimeCode,
}

impl Fill {
    pub(crate) fn of(token: Option<&str>) -> Self {
        match token {
            Some("username") => Self::Username,
            Some("current-password") => Self::CurrentPassword,
            Some("new-password") => Self::NewPassword,
            Some("one-time-code") => Self::OneTimeCode,
            _ => Self::None,
        }
    }
}

impl Mirror {
    /// A credential field: its autofill proxy holds the keyboard, not the IME connection.
    pub(crate) fn proxied(&self) -> bool {
        matches!(
            self.fill,
            Fill::Username | Fill::CurrentPassword | Fill::NewPassword
        )
    }

    pub(crate) fn from_state(
        page: i64,
        identity: &str,
        token: u64,
        state: &Value,
        ime: Option<Ime>,
    ) -> Self {
        let mut mirror = Self {
            page,
            identity: identity.to_owned(),
            token,
            text: Vec::new(),
            anchor: 0,
            focus: 0,
            composition: None,
            in_flight: 0,
            moved: false,
            asking: false,
            asked: 0,
            keyboard: Keyboard::Text,
            return_key: ReturnKey::Done,
            secure: false,
            multiline: false,
            fill: Fill::None,
            cursor: None,
        };
        mirror.take_state(state);
        if let Some(ime) = ime {
            mirror.configure(ime);
        }
        mirror
    }

    pub(crate) fn configure(&mut self, ime: Ime) {
        self.keyboard = ime.keyboard;
        self.return_key = ime.return_key;
        self.secure = ime.secure;
        self.multiline = ime.multiline;
        self.fill = ime.fill;
    }

    /// The core's editor state (`EditorState` of the input protocol).
    pub(crate) fn take_state(&mut self, state: &Value) {
        self.text = state["text"]
            .as_str()
            .unwrap_or_default()
            .encode_utf16()
            .collect();
        let pair = |v: &Value| Some((v[0].as_u64()? as u32, v[1].as_u64()? as u32));
        let (anchor, focus) =
            pair(&state["selection"]).unwrap_or((self.text.len() as u32, self.text.len() as u32));
        self.anchor = anchor;
        self.focus = focus;
        self.composition = pair(&state["composition"]);
        self.moved = false;
    }

    /// The core answered an edit batch. True when that changed what is known here: the caret behind
    /// a caret key, or a text the page set in place of the typed one.
    pub(crate) fn answered(&mut self, reply: &Value) -> bool {
        self.in_flight = self.in_flight.saturating_sub(1);
        let state = &reply["state"];
        let ours = reply["token"].as_u64() == Some(self.token) && state.is_object();
        if self.in_flight > 0 {
            return false;
        }
        if !ours {
            self.moved = false;
            return false;
        }
        let (moved, typed) = (self.moved, std::mem::take(&mut self.text));
        self.take_state(state);
        moved || self.text != typed
    }

    /// The clipboard is asked: what is typed waits for the answer. The number names the question.
    pub(crate) fn ask_clipboard(&mut self) -> u64 {
        self.asked += 1;
        self.asking = true;
        self.moved = true;
        self.in_flight += 1;
        self.asked
    }

    /// Ends the wait for question `asked`, or for whichever is open; false when none is.
    pub(crate) fn stop_asking(&mut self, asked: Option<u64>) -> bool {
        if !self.asking || asked.is_some_and(|asked| asked != self.asked) {
            return false;
        }
        self.asking = false;
        self.moved = false;
        self.in_flight = self.in_flight.saturating_sub(1);
        true
    }

    /// The clipboard's answer to a paste, which still counts once the wait for it ended.
    pub(crate) fn pasted(&mut self, asked: u64, clipboard: Clipboard) -> Next {
        self.stop_asking(Some(asked));
        match clipboard {
            Clipboard::Holds(contents) => {
                self.moved = true;
                self.in_flight += 1;
                // The core inserts it unless the page's `onPaste` does something else with it.
                Next::Ask(paste_request(
                    &self.identity,
                    self.token,
                    &contents.text,
                    Some(contents.html.as_str()).filter(|html| !html.is_empty()),
                    contents.files,
                    contents.files_omitted,
                ))
            }
            // The bar has the system's paste button.
            Clipboard::Withheld => Next::Bar,
            Clipboard::Empty => Next::Nothing,
        }
    }

    pub(crate) fn caret(&self) -> CaretState {
        let (start, end) = self
            .composition
            .map_or((-1, -1), |(s, e)| (s as i32, e as i32));
        CaretState {
            text: String::from_utf16_lossy(&self.text),
            anchor: self.anchor as i32,
            focus: self.focus as i32,
            composition: (start, end),
        }
    }

    pub(crate) fn caret_at(&self) -> usize {
        self.selected().start
    }

    pub(crate) fn selected(&self) -> Range<usize> {
        let at = |offset: u32| (offset as usize).min(self.text.len());
        at(self.anchor.min(self.focus))..at(self.anchor.max(self.focus))
    }

    pub(crate) fn boundary(&self, offset: i32) -> bool {
        offset >= 0 && (offset as usize) <= self.text.len()
    }
}

pub(crate) const SPACE: i32 = 2050;

pub(crate) fn release_space(input: &mut HeldInput<Typed>, end: bool) {
    let event = if end { HeldKey::End } else { HeldKey::SpaceUp };
    input.key_up(SPACE as u32, Some(Typed::Held(event)));
}

/// A hardware key as the page got it, so that it can wait and still mean the same.
#[derive(Clone, Copy)]
pub(crate) struct Press {
    pub key: Option<Key>,
    /// What an editor's `keys` or the page's key commands may take it as.
    pub offered: Option<Key>,
    pub caret: Option<CaretKey>,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub repeat: bool,
    /// Only for a physical Space that reached the node after the input method.
    pub space_meta: Option<bool>,
}

/// Keyboard input of a page.
pub(crate) enum Typed {
    Key(Press),
    Held(HeldKey),
    Insert(String),
    /// What a key the input method left alone types.
    Character(char),
    Delete {
        before: i32,
        after: i32,
    },
    Enter,
    Caret(CaretKey),
    /// Offsets in the text of the editor of edit token `editor`.
    Select {
        editor: u64,
        start: i32,
        end: i32,
    },
    /// From the bar, a Ctrl key or the input method's own buttons.
    Menu(MenuAction),
    /// Text the input method is composing in the editor of edit token `editor`.
    Preview {
        editor: u64,
        text: String,
        start: i32,
        end: i32,
    },
    FinishPreview {
        editor: u64,
    },
}

impl Press {
    pub(crate) fn held_space(self, composing: bool) -> Option<HeldKey> {
        if composing || self.key != Some(Key::Space) {
            return None;
        }
        Some(HeldKey::SpaceDown {
            repeat: self.repeat,
            modifiers: Modifiers {
                shift: self.shift,
                alt: self.alt,
                ctrl: self.ctrl,
                meta: self.space_meta?,
            },
        })
    }

    /// What the key does in an editor: a Ctrl key's command, or what it types.
    pub(crate) fn typed(&self, multiline: bool) -> Option<Typed> {
        Some(match self.key? {
            Key::Activate | Key::Confirm if self.shift => {
                return multiline.then_some(Typed::Character('\n'));
            }
            Key::Activate | Key::Confirm => Typed::Enter,
            Key::Char(_) | Key::Space if self.ctrl || self.alt => return None,
            Key::Char(typed) => Typed::Character(typed),
            Key::Space => Typed::Character(' '),
            Key::Mod('A') => Typed::Menu(MenuAction::SelectAll),
            Key::Mod('C') => Typed::Menu(MenuAction::Copy),
            Key::Mod('X') => Typed::Menu(MenuAction::Cut),
            Key::Mod('V') => Typed::Menu(MenuAction::Paste),
            Key::Mod('Z') => Typed::Menu(MenuAction::Undo),
            Key::Mod('Y') | Key::ModShift('Z') => Typed::Menu(MenuAction::Redo),
            _ => return None,
        })
    }
}

/// A remote's color, channel, info, guide (`KEYCODE_PROGRAM`) and subtitle keys, then media keys,
/// in the core's order.
const DEVICE_KEYS: [i32; 18] = [
    2686, 2687, 2688, 2689, 2690, 2691, 2664, 2665, 2667, 10, 2085, 2086, 11, 12, 13, 15, 14, 2089,
];

/// What a key types on a US keyboard. The system's own character is one of that layout too, but it
/// can come as if Shift were down while it is not.
fn character(code: i32, shift: bool, caps: bool) -> Option<char> {
    let (first, plain, shifted) = match code {
        2000..=2009 => (2000, "0123456789", ")!@#$%^&*("),
        2010..=2011 => (2010, "*#", "*#"),
        2017..=2042 => {
            let letter = char::from(b'a' + (code - 2017) as u8);
            return Some(if shift != caps {
                letter.to_ascii_uppercase()
            } else {
                letter
            });
        }
        2043..=2044 => (2043, ",.", "<>"),
        2056..=2066 => (2056, "`-=[]\\;'/@+", "~_+{}|:\"?@+"),
        // The keypad.
        2103..=2118 => (2103, "0123456789/*-+.,", "0123456789/*-+.,"),
        2120..=2122 => (2120, "=()", "=()"),
        _ => return None,
    };
    let row = if shift { shifted } else { plain };
    row.chars().nth((code - first) as usize)
}

/// The View's key for an ArkUI key code.
pub(crate) fn view_key(code: i32, shift: bool, caps: bool) -> Option<Key> {
    if let Some(index) = DEVICE_KEYS.iter().position(|device| *device == code) {
        return Key::from_code(DEVICE_BASE + index as i64);
    }
    Some(match code {
        2049 => Key::Tab,
        2012 => Key::Up,
        2013 => Key::Down,
        2014 => Key::Left,
        2015 => Key::Right,
        2081 => Key::Home,
        2082 => Key::End,
        2016 => Key::Confirm,
        2054 | 2119 => Key::Activate,
        SPACE => Key::Space,
        2070 => Key::Escape,
        2068 => Key::PageUp,
        2069 => Key::PageDown,
        2055 => Key::Backspace,
        2067 => Key::ContextMenu,
        _ => Key::Char(character(code, shift, caps)?),
    })
}

/// The input method's own editing buttons (`InputMethod_ExtendAction`).
pub(crate) fn extended(action: i32) -> Option<MenuAction> {
    Some(match action {
        0 => MenuAction::SelectAll,
        3 => MenuAction::Cut,
        4 => MenuAction::Copy,
        5 => MenuAction::Paste,
        _ => return None,
    })
}

/// What typed input asks of the core, and of the clipboard.
pub(crate) enum Asks {
    Edits(Vec<Value>),
    /// The clipboard answers later: [`Mirror::pasted`].
    Paste,
    Nothing,
}

/// What follows the clipboard's answer.
#[derive(Debug, PartialEq)]
pub(crate) enum Next {
    Ask(Value),
    Bar,
    Nothing,
}

/// Two of a kind that take turns: the one last taken may still be in use when the next is needed.
pub(crate) struct Turns<T> {
    made: [Option<T>; 2],
    last: usize,
}

impl<T: Copy> Turns<T> {
    pub(crate) const fn new() -> Self {
        Self {
            made: [None; 2],
            last: 0,
        }
    }

    pub(crate) fn take(&mut self, make: impl FnOnce() -> Option<T>) -> Option<T> {
        let next = 1 - self.last;
        if self.made[next].is_none() {
            self.made[next] = make();
        }
        let taken = self.made[next]?;
        self.last = next;
        Some(taken)
    }
}

/// Whether what is typed now has to wait: another editor is on its way, or only the core or the
/// clipboard knows the text it would meet.
pub(crate) fn unsettled(focusing: bool, field: Option<&Mirror>) -> bool {
    focusing || field.is_some_and(|field| field.moved)
}

/// Whether what the input method typed for an editor of page `from` still has its place there. It
/// goes to no other page: `connected` has the input method, or `focusing` is about to take it.
pub(crate) fn reaches(from: i64, connected: Option<i64>, focusing: Option<i64>) -> bool {
    focusing.or(connected).is_none_or(|page| page == from)
}

/// Whether the focused editor of `page` connects: its page has the input method already, or it
/// `raises` the keyboard and was not `let_go`, which a frame drawn before may not show yet.
pub(crate) fn takes(page: i64, connected: Option<i64>, raises: bool, let_go: bool) -> bool {
    connected == Some(page) || raises && !let_go
}

/// What the clipboard holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Clipboard {
    Holds(Contents),
    /// It holds something, and the system hands it over only after a press of its own paste button.
    Withheld,
    Empty,
}

impl Clipboard {
    /// `offered`: the clipboard says it holds something to paste; `contents`: what it handed over.
    pub fn read(offered: bool, contents: Contents) -> Self {
        if contents != Contents::default() {
            return Self::Holds(contents);
        }
        if offered { Self::Withheld } else { Self::Empty }
    }
}

/// What the clipboard handed over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contents {
    pub text: String,
    pub html: String,
    /// The frame contract's `HostFile`s, copied into the app's temp storage.
    pub files: Vec<Value>,
    /// Some file could not be copied.
    pub files_omitted: bool,
}

/// What an editor's bar points at: the lines selected, or the caret, as far as they are in view.
pub(crate) fn bar_anchor(
    selection: &[[f32; 4]],
    caret: [f32; 4],
    [left, top, width, height]: [f32; 4],
) -> [f32; 4] {
    let lines = if selection.is_empty() {
        std::slice::from_ref(&caret)
    } else {
        selection
    };
    let edge = |side: fn(&[f32; 4]) -> f32, pick: fn(f32, f32) -> f32| {
        lines.iter().map(side).reduce(pick).unwrap_or_default()
    };
    let x = |at: f32| at.clamp(left, left + width);
    let y = |at: f32| at.clamp(top, top + height);
    let (from_x, from_y) = (x(edge(|r| r[0], f32::min)), y(edge(|r| r[1], f32::min)));
    let to_x = x(edge(|r| r[0] + r[2], f32::max));
    let to_y = y(edge(|r| r[1] + r[3], f32::max));
    [from_x, from_y, to_x - from_x, to_y - from_y]
}

/// A caret key: the core moves, extends or deletes on the lines it drew.
pub(crate) fn go(m: &mut Mirror, key: CaretKey, shift: bool, ctrl: bool) -> Vec<Value> {
    let mut edits = Vec::new();
    if m.composition.take().is_some() {
        edits.push(json!({"op": "finishComposition"}));
    }
    m.moved = true;
    edits.extend(motions(key, shift, ctrl).iter().map(|motion| motion.edit()));
    edits
}

/// `input` in the connected editor; a [`Typed::Key`] is the page's to act on.
pub(crate) fn take(m: &mut Mirror, input: Typed) -> Asks {
    Asks::Edits(match input {
        Typed::Key(_) | Typed::Held(_) => return Asks::Nothing,
        Typed::Caret(key) => go(m, key, false, false),
        Typed::Enter => return_pressed(m),
        Typed::Insert(text) if text == "\n" => return_pressed(m),
        Typed::Insert(text) => insert(m, &text),
        Typed::Character(typed) => insert_key(m, typed),
        Typed::Delete { .. } if m.anchor != m.focus => remove_selected(m),
        // One key press, which takes a whole character: the count is in UTF-16 units.
        Typed::Delete {
            before: 1,
            after: 0,
        } => go(m, CaretKey::Backspace, false, false),
        Typed::Delete {
            before: 0,
            after: 1,
        } => go(m, CaretKey::Delete, false, false),
        Typed::Delete { before, after } => {
            let caret = m.caret_at();
            let from = caret.saturating_sub(before.max(0) as usize);
            let to = (caret + after.max(0) as usize).min(m.text.len());
            m.text.drain(from..to);
            m.anchor = from as u32;
            m.focus = from as u32;
            m.composition = None;
            vec![
                json!({"op": "deleteSurrounding", "before": before.max(0), "after": after.max(0), "codePoints": false}),
            ]
        }
        // Offsets in a text the core is about to change mean nothing in the one it leaves.
        Typed::Select { start, end, .. } if !m.moved && m.boundary(start) && m.boundary(end) => {
            select_edits(m, start as u32, end as u32)
        }
        Typed::Select { .. } => return Asks::Nothing,
        Typed::Menu(action) => return command(m, action),
        Typed::Preview {
            text, start, end, ..
        } => compose(m, &text, start, end),
        Typed::FinishPreview { .. } => {
            m.composition = None;
            vec![json!({"op": "finishComposition"})]
        }
    })
}

fn command(m: &mut Mirror, action: MenuAction) -> Asks {
    match action {
        MenuAction::Copy | MenuAction::Cut if m.secure => Asks::Nothing,
        // The core hands the clipboard what the page leaves to it, with nothing selected too.
        MenuAction::Copy => Asks::Edits(vec![json!({"op": "copy"})]),
        MenuAction::Cut => {
            m.moved = true;
            Asks::Edits(vec![json!({"op": "cut"})])
        }
        MenuAction::Paste => Asks::Paste,
        MenuAction::SelectAll => {
            let end = m.text.len() as u32;
            let mut edits = select_edits(m, 0, end);
            // The core knows how long the text is behind a deletion it has not answered.
            edits.pop();
            edits.push(json!({"op": "selectAll"}));
            // The page may take it, so the selection is the core's to tell.
            m.moved = true;
            Asks::Edits(edits)
        }
        MenuAction::Undo | MenuAction::Redo => {
            m.moved = true;
            let undo = action == MenuAction::Undo;
            Asks::Edits(vec![json!({"op": if undo { "undo" } else { "redo" }})])
        }
    }
}

fn remove_selected(m: &mut Mirror) -> Vec<Value> {
    let mut edits = Vec::new();
    if m.composition.take().is_some() {
        edits.push(json!({"op": "finishComposition"}));
    }
    edits.extend(insert(m, ""));
    edits
}

/// Plays back what waited. `next` gives the next input and the edit token of the editor
/// connected by then.
pub(crate) fn replay(
    mut next: impl FnMut() -> Option<(Typed, Option<u64>)>,
    mut act: impl FnMut(Typed),
) {
    // Attaching to another editor ended the composition: its letters stay, as plain text.
    let mut letters = None;
    while let Some((input, current)) = next() {
        let ended = match input {
            Typed::Preview { editor, text, .. } if current != Some(editor) => {
                letters = Some(text);
                continue;
            }
            Typed::FinishPreview { editor } | Typed::Select { editor, .. } => {
                current != Some(editor)
            }
            // It replaces what was composed.
            Typed::Insert(ref text) if text != "\n" => {
                letters = None;
                false
            }
            _ => false,
        };
        if let Some(text) = letters.take() {
            act(Typed::Insert(text));
        }
        if !ended {
            act(input);
        }
    }
    if let Some(text) = letters {
        act(Typed::Insert(text));
    }
}

pub(crate) fn insert(m: &mut Mirror, text: &str) -> Vec<Value> {
    replace(m, text);
    vec![json!({"op": "replace", "text": text, "cursor": 1, "composing": false})]
}

fn return_pressed(m: &mut Mirror) -> Vec<Value> {
    m.composition = None;
    if m.multiline && m.return_key == ReturnKey::Newline {
        replace(m, "\n");
    }
    vec![json!({"op": "returnKey"})]
}

fn replace(m: &mut Mirror, text: &str) {
    let (start, end) = m
        .composition
        .take()
        .unwrap_or((m.anchor.min(m.focus), m.anchor.max(m.focus)));
    let end = (end as usize).min(m.text.len());
    let start = (start as usize).min(end);
    m.text.splice(start..end, text.encode_utf16());
    m.anchor = (start + text.encode_utf16().count()) as u32;
    m.focus = m.anchor;
}

/// A key's own character goes behind what the input method composes, which stays.
fn insert_key(m: &mut Mirror, typed: char) -> Vec<Value> {
    let mut edits = match m.composition {
        Some((_, end)) => select_edits(m, end, end),
        None => Vec::new(),
    };
    edits.extend(insert(m, typed.encode_utf8(&mut [0; 4])));
    edits
}

pub(crate) fn compose(m: &mut Mirror, text: &str, start: i32, end: i32) -> Vec<Value> {
    let mut edits = Vec::new();
    let range = if start >= 0 && end >= start && m.boundary(end) {
        edits.push(json!({"op": "composition", "start": start, "end": end}));
        (start as usize, end as usize)
    } else {
        let (s, e) = m
            .composition
            .unwrap_or((m.anchor.min(m.focus), m.anchor.max(m.focus)));
        (s as usize, (e as usize).min(m.text.len()))
    };
    m.text.splice(range.0..range.1, text.encode_utf16());
    let after = (range.0 + text.encode_utf16().count()) as u32;
    m.composition = Some((range.0 as u32, after));
    m.anchor = after;
    m.focus = after;
    edits.push(json!({"op": "replace", "text": text, "cursor": 1, "composing": true}));
    edits
}

pub(crate) fn replace_all_edits(m: &mut Mirror, text: &str) -> Vec<Value> {
    m.text = text.encode_utf16().collect();
    m.anchor = m.text.len() as u32;
    m.focus = m.anchor;
    m.composition = None;
    vec![
        json!({"op": "finishComposition"}),
        // The core's own extent: a mirror refreshed from an older frame must not shrink it.
        json!({"op": "selectAll"}),
        json!({"op": "replace", "text": text, "cursor": 1, "composing": false}),
    ]
}

pub(crate) fn select_edits(m: &mut Mirror, start: u32, end: u32) -> Vec<Value> {
    let mut edits = Vec::new();
    if m.composition.take().is_some() {
        edits.push(json!({"op": "finishComposition"}));
    }
    m.anchor = start;
    m.focus = end;
    edits.push(json!({"op": "selection", "anchor": start, "focus": end}));
    edits
}
