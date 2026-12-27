//! The platform-neutral half of the input method binding: what the input method sees of the
//! focused editor, what it types as the session's edits, and how what waited is played back.
use lingxia_view::interaction::ime::{Keyboard, ReturnKey};
use lingxia_view::interaction::view::Key;
use lingxia_view::session::host::CaretState;
use lingxia_view::text::caret::{CaretKey, motions};
use serde_json::{Value, json};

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
        if self.in_flight > 0 || !ours {
            return false;
        }
        let (moved, typed) = (self.moved, std::mem::take(&mut self.text));
        self.take_state(state);
        moved || self.text != typed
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
        (self.anchor.min(self.focus) as usize).min(self.text.len())
    }

    pub(crate) fn boundary(&self, offset: i32) -> bool {
        offset >= 0 && (offset as usize) <= self.text.len()
    }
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
    pub repeat: bool,
}

/// Keyboard input of a page.
pub(crate) enum Typed {
    Key(Press),
    Insert(String),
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
    SelectAll,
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
    /// What the system does in an editor with a key it never gets, the page having taken it.
    pub(crate) fn typed(&self, multiline: bool) -> Option<Typed> {
        Some(match self.key? {
            Key::Activate | Key::Confirm if self.shift && multiline => Typed::Insert("\n".into()),
            Key::Activate | Key::Confirm => Typed::Enter,
            Key::Char(typed) => Typed::Insert(typed.into()),
            Key::Space => Typed::Insert(" ".into()),
            Key::Mod('A') => Typed::SelectAll,
            _ => return None,
        })
    }
}

/// What typed input asks of the core.
pub(crate) enum Asks {
    Edits(Vec<Value>),
    Submit,
    Nothing,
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
        Typed::Key(_) => return Asks::Nothing,
        Typed::Caret(key) => go(m, key, false, false),
        Typed::Enter if m.multiline && m.return_key == ReturnKey::Newline => insert(m, "\n"),
        Typed::Enter => return Asks::Submit,
        Typed::Insert(text) => insert(m, &text),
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
        Typed::SelectAll => {
            let end = m.text.len() as u32;
            let mut edits = select_edits(m, 0, end);
            // The core knows how long the text is behind a deletion it has not answered.
            edits.pop();
            edits.push(json!({"op": "selectAll"}));
            edits
        }
        Typed::Preview {
            text, start, end, ..
        } => compose(m, &text, start, end),
        Typed::FinishPreview { .. } => {
            m.composition = None;
            vec![json!({"op": "finishComposition"})]
        }
    })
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
            Typed::Insert(_) => {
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
    let (start, end) = m
        .composition
        .take()
        .unwrap_or((m.anchor.min(m.focus), m.anchor.max(m.focus)));
    let end = (end as usize).min(m.text.len());
    let start = (start as usize).min(end);
    m.text.splice(start..end, text.encode_utf16());
    m.anchor = (start + text.encode_utf16().count()) as u32;
    m.focus = m.anchor;
    vec![json!({"op": "replace", "text": text, "cursor": 1, "composing": false})]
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
