//! Worker-owned text editing. Platform offsets are UTF-16, layout offsets are UTF-8.
use crate::interaction::view::Key;
use parley::{FontContext, LayoutContext, editing::PlainEditor};
use serde::Serialize;
use std::ops::Range;
use std::time::Instant;

mod history;
use history::{History, Point};

pub const MAX_TEXT_BYTES: usize = crate::protocol::limits::EDITOR_TEXT_BYTES;
pub const MAX_BATCH_EDITS: usize = crate::protocol::limits::INPUT_BATCH_EDITS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    TooLong,
    InvalidOffset,
    NotFocused,
    TooManyEdits,
}

impl Error {
    pub(crate) fn message(self) -> String {
        format!("VIEW_INPUT: {self:?}")
    }
}

#[derive(Clone, Copy, Debug)]
pub enum OffsetUnit {
    Utf16,
    CodePoint,
}

#[derive(Clone, Debug)]
pub enum Edit {
    Focus,
    Blur,
    Value(String),
    /// A value the page made from the editor's own (`replaceRange`), with the selection to show
    /// after it: while focused it is one undo step; otherwise as `Value`.
    PageValue {
        value: String,
        selection: [u32; 2],
    },
    Selection {
        anchor: u32,
        focus: u32,
    },
    /// A caret key. Only a layout can answer it, so the session turns it into one of the others.
    Move(super::caret::Motion),
    /// Where a caret key put the selection: `line_end` keeps a caret between two lines at the end
    /// of the first, and `column` is the x that line moves in a row share.
    Caret {
        anchor: u32,
        focus: u32,
        line_end: bool,
        column: Option<f32>,
    },
    /// Select the editor's whole text as the core holds it, whatever the host last saw.
    SelectAll,
    Composition {
        start: u32,
        end: u32,
    },
    Replace {
        text: String,
        cursor: i32,
        composing: bool,
    },
    FinishComposition,
    /// The session offers Return before choosing its default action.
    ReturnKey,
    Undo,
    Redo,
    /// The text stays until the clipboard has it, so the session does both.
    Copy,
    Cut,
    DeleteSurrounding {
        before: u32,
        after: u32,
        unit: OffsetUnit,
    },
}

impl Edit {
    pub(crate) fn line_break() -> Self {
        Self::Replace {
            text: "\n".into(),
            cursor: 1,
            composing: false,
        }
    }

    /// `Some(redo)` for an undo or a redo.
    pub(crate) fn history(&self) -> Option<bool> {
        match self {
            Self::Undo => Some(false),
            Self::Redo => Some(true),
            _ => None,
        }
    }

    /// Where a command is among `edits`: a page may hear it before the editor acts, on what the
    /// edits before it left. A select all with edits behind it only makes way for them.
    pub(crate) fn command_at(edits: &[Self]) -> Option<usize> {
        let asked = edits.len().checked_sub(1);
        edits.iter().enumerate().position(|(at, edit)| {
            edit.history().is_some()
                || edit.copy().is_some()
                || (matches!(edit, Self::SelectAll) && Some(at) == asked)
        })
    }

    /// `Some(cut)` for a copy or a cut.
    pub(crate) fn copy(&self) -> Option<bool> {
        match self {
            Self::Copy => Some(false),
            Self::Cut => Some(true),
            _ => None,
        }
    }

    /// The key it is, of those an editor's `keys` hear from the edit a platform sends for them.
    pub(crate) fn key(&self) -> Option<Key> {
        use super::caret::{Act, Toward, Unit};
        match self {
            Self::ReturnKey => Some(Key::Activate),
            Self::Move(motion) => match (motion.act, motion.toward, motion.unit) {
                (Act::Delete, Toward::Back, _) => Some(Key::Backspace),
                (Act::Delete, Toward::Forward, _) => Some(Key::Delete),
                (Act::Move, Toward::Left, Unit::Character) => Some(Key::Left),
                (Act::Move, Toward::Right, Unit::Character) => Some(Key::Right),
                (Act::Extend, Toward::Back, Unit::Line) => Some(Key::ShiftUp),
                (Act::Extend, Toward::Forward, Unit::Line) => Some(Key::ShiftDown),
                _ => None,
            },
            Self::DeleteSurrounding { before, after, .. } => match (before, after) {
                (1.., 0) => Some(Key::Backspace),
                (0, 1..) => Some(Key::Delete),
                _ => None,
            },
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub text: String,
    pub selection: [u32; 2],
    pub composition: Option<[u32; 2]>,
    pub focused: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// Whether the page says the menus offer Copy and Cut; else they do with text selected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_copy: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_cut: Option<bool>,
    /// The caret stands between two drawn lines and shows at the end of the first.
    #[serde(skip)]
    pub line_end: bool,
}

#[derive(Debug)]
pub struct Change {
    pub snapshot: Snapshot,
    /// Text to report on a change or at the end of a composition.
    pub input: Option<String>,
}

#[derive(Clone)]
pub struct Editor {
    visual: PlainEditor<crate::text::RunBrush>,
    // IME positions may be inside a grapheme; Parley cursors snap to clusters.
    selection: [usize; 2],
    composition: Option<Range<usize>>,
    placed: Placed,
    controlled: String,
    published: String,
    /// Values sent to Logic as input that it has not echoed back yet, oldest first.
    unechoed: std::collections::VecDeque<String>,
    /// Values already echoed; one arriving again out of order must not end a composition.
    echoed: std::collections::VecDeque<String>,
    /// Hashes of values sent from a batch that changed the text in more than one place; runs
    /// cannot follow such a change.
    scattered: std::collections::VecDeque<u64>,
    focused: bool,
    /// No `value` from Logic: the text is the editor's own, as an uncontrolled DOM input's.
    uncontrolled: bool,
    history: History,
    /// A cell rewrite during composition must not interrupt the input method.
    owed: Option<String>,
    /// The edits that run come from a host that has not heard yet how the core changed the text.
    host_behind: bool,
    /// What such a host still shows: this editor before the change, with the host's edits since.
    /// Its offsets count in that text.
    host: Option<Box<Editor>>,
}

/// What the last caret key left beside the offset; it holds while the caret is still at `at`.
#[derive(Clone, Copy, Default)]
struct Placed {
    at: usize,
    line_end: bool,
    column: Option<f32>,
}

/// Unechoed values kept; Logic that never echoes cannot grow the list.
const MAX_UNECHOED: usize = 16;

impl Editor {
    pub(crate) fn projected_value_bytes(&self, value: &str, enabled: bool) -> usize {
        if self.focused && enabled {
            self.visual.raw_text().len()
                + self.published.len()
                + self.unechoed_bytes()
                + value.len()
                + self.history.bytes()
        } else {
            value.len() * 3
                + if self.keeps_history(value) {
                    self.history.bytes()
                } else {
                    0
                }
        }
    }
    pub(crate) fn byte_len(&self) -> usize {
        self.visual.raw_text().len()
            + self.controlled.len()
            + self.published.len()
            + self.unechoed_bytes()
            + self.history.bytes()
            + self.host.as_ref().map_or(0, |host| host.byte_len())
    }
    fn unechoed_bytes(&self) -> usize {
        self.unechoed
            .iter()
            .chain(&self.echoed)
            .chain(&self.owed)
            .map(String::len)
            .sum()
    }
    pub fn new(value: &str) -> Result<Self, Error> {
        check_size(value)?;
        let mut visual = PlainEditor::new(16.0);
        visual.set_text(value);
        Ok(Self {
            visual,
            selection: [value.len(); 2],
            composition: None,
            placed: Placed::default(),
            controlled: value.into(),
            published: value.into(),
            unechoed: Default::default(),
            echoed: Default::default(),
            scattered: Default::default(),
            focused: false,
            uncontrolled: false,
            history: History::default(),
            owed: None,
            host_behind: false,
            host: None,
        })
    }

    /// The text shown, typed or installed.
    pub(crate) fn text(&self) -> &str {
        self.visual.raw_text()
    }

    pub(crate) fn deferred_answer(&self) -> Option<&str> {
        self.owed.as_deref()
    }

    /// The selection in UTF-16 units, low end first, while focused.
    pub(crate) fn focused_selection(&self) -> Option<[u32; 2]> {
        let text = self.visual.raw_text();
        let [a, b] = self.selection;
        self.focused
            .then(|| [utf16_offset(text, a.min(b)), utf16_offset(text, a.max(b))])
    }

    pub(crate) fn uncontrolled(&self) -> bool {
        self.uncontrolled
    }

    /// An uncontrolled editor keeps its text on blur instead of showing Logic's value.
    pub(crate) fn set_uncontrolled(&mut self, uncontrolled: bool) {
        self.uncontrolled = uncontrolled;
    }

    /// Whether it keeps what a host behind it shows.
    pub(crate) fn has_host(&self) -> bool {
        self.host.is_some()
    }

    /// Set around the host's edits alone: offsets of the page and the core count in this text.
    pub(crate) fn set_host_behind(&mut self, behind: bool) {
        self.host_behind = behind;
    }

    /// The host heard of every change: it shows this text.
    pub(crate) fn forget_host(&mut self) {
        self.host = None;
    }

    fn placed(&self) -> Placed {
        if self.placed.at == self.selection[1] {
            self.placed
        } else {
            Placed::default()
        }
    }

    /// The x that line moves in a row share.
    pub(crate) fn column(&self) -> Option<f32> {
        self.placed().column
    }

    pub(crate) fn composition(&self) -> Option<&str> {
        Some(&self.text()[self.composition.clone()?])
    }

    pub fn snapshot(&self) -> Snapshot {
        let text = self.visual.raw_text();
        Snapshot {
            text: text.into(),
            selection: self.selection.map(|b| utf16_offset(text, b)),
            composition: self
                .composition
                .as_ref()
                .map(|r| [utf16_offset(text, r.start), utf16_offset(text, r.end)]),
            focused: self.focused,
            can_undo: self.history.can_undo() || self.preedit_changed(),
            can_redo: self.history.can_redo() && !self.preedit_changed(),
            can_copy: None,
            can_cut: None,
            line_end: self.placed().line_end,
        }
    }

    /// Invalid edits leave buffer, selection, composition and controlled value unchanged.
    pub fn apply(
        &mut self,
        edit: Edit,
        fonts: &mut FontContext,
        layouts: &mut LayoutContext<crate::text::RunBrush>,
    ) -> Result<Change, Error> {
        self.apply_batch(std::slice::from_ref(&edit), fonts, layouts)
    }

    /// One accepted snapshot and at most one input notification per batch.
    pub fn apply_batch(
        &mut self,
        edits: &[Edit],
        fonts: &mut FontContext,
        layouts: &mut LayoutContext<crate::text::RunBrush>,
    ) -> Result<Change, Error> {
        let (next, change) = self.batch_applied(edits, fonts, layouts)?;
        if let Some(next) = next {
            *self = next;
        }
        Ok(change)
    }

    /// The editor `edits` leave, or `None` when they change nothing; `self` is untouched.
    pub(crate) fn batch_applied(
        &self,
        edits: &[Edit],
        fonts: &mut FontContext,
        layouts: &mut LayoutContext<crate::text::RunBrush>,
    ) -> Result<(Option<Self>, Change), Error> {
        if edits.len() > MAX_BATCH_EDITS {
            return Err(Error::TooManyEdits);
        }
        // Fast path: per-frame controlled value sync that matches the current value without
        // pending echoes is a no-op; avoid cloning the entire Editor and Parley layout.
        if let [Edit::Value(value)] = edits
            && *value == self.controlled
            && (self.focused || self.visual.raw_text() == value.as_str())
            && (!self.focused || self.visual.raw_text() == self.published.as_str())
            && !self.unechoed.iter().any(|sent| sent == value)
            && self.visual.raw_compose() == &self.composition
        {
            return Ok((
                None,
                Change {
                    snapshot: self.snapshot(),
                    input: None,
                },
            ));
        }
        let mut next = self.clone();
        let mut input = None;
        let mut changes = 0;
        let mut typed_from = None;
        for (index, edit) in edits.iter().enumerate() {
            // Blur can restore an older controlled value before the page hears the final text.
            if matches!(edit, Edit::Blur) && next.preedit_changed() {
                next.owed = None;
                input = Some(next.text().to_owned());
            }
            let record_history = !matches!(
                edit,
                Edit::Focus
                    | Edit::Blur
                    | Edit::Value(_)
                    | Edit::PageValue { .. }
                    | Edit::Undo
                    | Edit::Redo
                    | Edit::Copy
                    | Edit::Cut
            );
            let before = record_history.then(|| next.history_point());
            // A select-all that a replacement brings along is not the person's: undoing or
            // refusing the text goes back to the caret from before both.
            let before = match typed_from.take() {
                Some(point) if matches!(edit, Edit::Replace { .. }) => Some(point),
                _ => before,
            };
            if matches!(edit, Edit::SelectAll)
                && matches!(edits.get(index + 1), Some(Edit::Replace { .. }))
            {
                typed_from = before.clone();
            }
            let composing = next.composition.is_some();
            let was = (edits.len() > 1).then(|| next.visual.raw_text().to_owned());
            next.edit(edit.clone())?;
            changes += usize::from(was.is_some_and(|was| was != next.visual.raw_text()));
            if let Some(before) = before {
                next.record_edit(edit, before, composing, Instant::now());
                if let Some(host) = &mut next.host {
                    // One it cannot take is a caret the core placed, which the host waits for.
                    let _ = host.edit(edit.clone());
                }
            }
            // Every value change is input, composing or not, as DOM `input` events are.
            let text = next.visual.raw_text();
            if next.focused && text != next.published {
                let text = text.to_owned();
                next.publish(text.clone());
                input = Some(text);
            }
        }
        // Finishing as typed has no new text to publish. A page replacement stays silent.
        if input.is_none()
            && self.preedit_changed()
            && !next.preedit_changed()
            && !matches!(edits.last(), Some(Edit::Value(_) | Edit::PageValue { .. }))
        {
            next.owed = None;
            input = Some(next.text().to_owned());
        }
        if changes > 1
            && let Some(text) = &input
        {
            next.note_scattered(text);
        }
        next.show(fonts, layouts);
        let snapshot = next.snapshot();
        Ok((Some(next), Change { snapshot, input }))
    }

    /// Restore exact composition and its approximate visual selection together.
    fn show(
        &mut self,
        fonts: &mut FontContext,
        layouts: &mut LayoutContext<crate::text::RunBrush>,
    ) {
        let sync_compose = self.visual.raw_compose() != &self.composition;
        let mut driver = self.visual.driver(fonts, layouts);
        if sync_compose {
            driver.finish_compose();
            if let Some(r) = &self.composition {
                driver.set_compose_byte_range(r.start, r.end);
            }
        }
        driver.select_byte_range(self.selection[0], self.selection[1]);
    }

    /// The editor once the page answered the input that made it from `before`: `left` is what
    /// `onChange` left in the field's cell when that is not the input itself. The text from
    /// before refuses the input, which then leaves no undo step; any other text ends the step
    /// the input made. While an input method composes, its text stays on screen. `None`
    /// when nothing changes.
    pub(crate) fn answered(
        &self,
        before: &Self,
        left: Option<String>,
        fonts: &mut FontContext,
        layouts: &mut LayoutContext<crate::text::RunBrush>,
    ) -> Option<Self> {
        let left = left.or_else(|| self.owed.clone())?;
        // A text too long is refused by the render that brings it.
        if !self.focused || check_size(&left).is_err() {
            return None;
        }
        let mut next = self.clone();
        if self.composition.is_some() {
            next.owed = Some(left);
            return Some(next);
        }
        next.owed = None;
        let typed = self.visual.raw_text();
        if left != typed && self.host.is_none() {
            let mut host = self.clone();
            host.history = History::default();
            next.host = Some(Box::new(host));
        }
        let base = before.history.pending.clone();
        let base = base.unwrap_or_else(|| before.history_point());
        if *base.text == *left {
            // The newest step says where the caret stood when the input came.
            next.selection = self.history.before(&left).unwrap_or(base.selection);
            next.history = before.history.clone();
            next.history.pending = None;
        } else if left != typed {
            next.selection = self
                .selection
                .map(|at| map_through_change(typed, &left, at, false));
            next.history.end_at(
                typed,
                Point {
                    text: left.as_str().into(),
                    selection: next.selection,
                },
            );
            next.note_scattered(&left);
        }
        next.visual.set_text(&left);
        next.placed = Placed::default();
        next.unechoed.clear();
        next.echoed.clear();
        if left != next.controlled {
            next.unechoed.push_back(left.clone());
        }
        next.published = left;
        next.show(fonts, layouts);
        Some(next)
    }

    fn note_scattered(&mut self, text: &str) {
        if self.scattered.len() == MAX_UNECHOED {
            self.scattered.pop_front();
        }
        self.scattered.push_back(text_hash(text));
    }

    /// The values the editor's text went through after Logic's `value`, ending with its text,
    /// and whether one of those steps changed it in more than one place.
    pub(crate) fn steps_from(&self, value: &str) -> (Vec<&str>, bool) {
        let text = self.visual.raw_text();
        if value == text {
            return (Vec::new(), false);
        }
        let mut steps: Vec<&str> = if value == self.controlled {
            self.unechoed.iter().map(String::as_str).collect()
        } else {
            Vec::new()
        };
        if steps.last() != Some(&text) {
            steps.push(text);
        }
        let scattered = steps
            .iter()
            .any(|step| self.scattered.contains(&text_hash(step)));
        (steps, scattered)
    }

    /// Rendering uses Parley's layout, caret and selection geometry, not another text shaper.
    pub fn visual(&self) -> &PlainEditor<crate::text::RunBrush> {
        &self.visual
    }

    fn history_point(&self) -> Point {
        Point {
            text: self.visual.raw_text().into(),
            selection: self.selection,
        }
    }

    /// Whether an undo takes back what is being composed.
    pub(crate) fn preedit_changed(&self) -> bool {
        self.history
            .pending
            .as_ref()
            .is_some_and(|point| point.text.as_ref() != self.visual.raw_text())
    }

    /// A batch can finish one word and start another before the page hears either.
    pub(crate) fn between_compositions(&self, before: &Self) -> Option<&str> {
        let previous = &before.history.pending.as_ref()?.text;
        let current = &self.history.pending.as_ref()?.text;
        (!std::sync::Arc::ptr_eq(previous, current)
            && before.preedit_changed()
            && self.preedit_changed())
        .then_some(current.as_ref())
    }

    fn record_edit(&mut self, edit: &Edit, before: Point, composing: bool, now: Instant) {
        if matches!(
            edit,
            Edit::Focus | Edit::Blur | Edit::Value(_) | Edit::Undo | Edit::Redo
        ) {
            return;
        }
        if matches!(
            edit,
            Edit::Selection { .. } | Edit::Caret { .. } | Edit::SelectAll
        ) {
            if before.selection != self.selection {
                self.history.boundary();
            }
            return;
        }
        if !composing && self.composition.is_some() {
            self.history.boundary();
            self.history.pending = Some(before);
            self.history.trim();
        } else if self.composition.is_none() {
            let pending = self.history.pending.take();
            let typing = pending.is_none()
                && !composing
                && before.selection[0] == before.selection[1]
                && matches!(edit, Edit::Replace { text, cursor: 1, composing: false }
                    if text.chars().count() == 1 && !text.chars().next().unwrap().is_whitespace());
            self.history
                .record(pending.unwrap_or(before), self.history_point(), typing, now);
        }
    }

    fn edit(&mut self, edit: Edit) -> Result<bool, Error> {
        match edit {
            Edit::Focus => {
                self.history.boundary();
                self.focused = true;
                return Ok(false);
            }
            Edit::Blur => {
                self.composition = None;
                self.focused = false;
                if let Some(owed) = self.owed.take() {
                    self.controlled = owed;
                }
                if self.uncontrolled {
                    self.controlled = self.visual.raw_text().to_owned();
                    if let Some(before) = self.history.pending.take() {
                        self.history
                            .record(before, self.history_point(), false, Instant::now());
                    }
                } else {
                    self.install_value(self.controlled.clone());
                }
                return Ok(false);
            }
            Edit::PageValue { value, selection } => {
                if !self.focused {
                    return self.edit(Edit::Value(value));
                }
                let changes = value != self.visual.raw_text();
                let before = self.history_point();
                if changes {
                    check_size(&value)?;
                    // Shown as a value from Logic is, but kept in the history it would clear.
                    let history = std::mem::take(&mut self.history);
                    self.edit(Edit::Value(value.clone()))?;
                    self.history = history;
                    // An echo the editor is already past: the page's offsets name older text.
                    if self.visual.raw_text() != value {
                        return Ok(false);
                    }
                }
                // The word being composed is a step of its own, before the page's.
                self.composition = None;
                self.owed = None;
                if let Some(word) = self.history.pending.take() {
                    self.history
                        .record(word, before.clone(), false, Instant::now());
                }
                self.history.boundary();
                let text = self.visual.raw_text();
                self.selection = selection.map(|at| offset_within(text, at));
                self.placed = Placed::default();
                self.history
                    .record(before, self.history_point(), false, Instant::now());
                return Ok(false);
            }
            Edit::Value(value) => {
                check_size(&value)?;
                // Echoing a bound rewrite must not interrupt the input method.
                if self.owed.as_ref() == Some(&value) {
                    self.controlled = value;
                    return Ok(false);
                }
                // An echo of input this editor sent: Logic caught up, the text already shows it.
                if let Some(at) = self.unechoed.iter().position(|sent| *sent == value) {
                    for sent in self.unechoed.drain(..=at) {
                        if self.echoed.len() == MAX_UNECHOED {
                            self.echoed.pop_front();
                        }
                        self.echoed.push_back(sent);
                    }
                    self.controlled = value;
                    if !self.focused {
                        self.install_value(self.controlled.clone());
                    }
                    return Ok(false);
                }
                if value == self.controlled && (self.focused || self.visual.raw_text() == value) {
                    return Ok(false);
                }
                // An earlier echo arriving late, while the IME composes: Logic is behind, not speaking.
                if self.focused && self.composition.is_some() && self.echoed.contains(&value) {
                    return Ok(false);
                }
                self.controlled = value.clone();
                if self.focused {
                    // A page value ends composition. Keep the caret outside the changed
                    // span and place it after the replacement if it was inside.
                    if value != self.visual.raw_text() {
                        self.unechoed.clear();
                        self.echoed.clear();
                        let selection = self
                            .selection
                            .map(|at| map_through_change(self.visual.raw_text(), &value, at, true));
                        self.install_value(value);
                        self.selection = selection;
                    }
                } else {
                    self.install_value(value);
                }
                return Ok(false);
            }
            _ if !self.focused => return Err(Error::NotFocused),
            _ => {}
        }
        self.placed = Placed::default();
        match edit {
            Edit::Undo | Edit::Redo => {
                // IMEs can mark existing text for suggestions without editing it.
                if !self.preedit_changed() {
                    self.history.pending = None;
                    self.composition = None;
                }
                let point = if matches!(edit, Edit::Undo) {
                    self.history.undo()
                } else {
                    self.history.redo()
                };
                if let Some(point) = point {
                    self.visual.set_text(&point.text);
                    self.selection = point.selection;
                    self.composition = None;
                    return Ok(true);
                }
                Ok(false)
            }
            Edit::Selection { anchor, focus } => {
                self.selection = self.host_offsets(anchor, focus)?;
                Ok(false)
            }
            Edit::Caret {
                anchor,
                focus,
                line_end,
                column,
            } => {
                let text = self.visual.raw_text();
                self.selection = [byte_offset(text, anchor)?, byte_offset(text, focus)?];
                self.placed = Placed {
                    at: self.selection[1],
                    line_end,
                    column,
                };
                Ok(false)
            }
            Edit::Move(_) | Edit::ReturnKey | Edit::Copy | Edit::Cut => Ok(false),
            Edit::SelectAll => {
                self.selection = [0, self.visual.raw_text().len()];
                Ok(false)
            }
            Edit::Composition { start, end } => {
                let [a, b] = self.host_offsets(start, end)?;
                self.composition = (a != b).then_some(a.min(b)..a.max(b));
                Ok(self.composition.is_none())
            }
            Edit::FinishComposition => {
                self.composition = None;
                Ok(true)
            }
            Edit::Replace {
                text,
                cursor,
                composing,
            } => {
                check_size(&text)?;
                let range = self.composition.clone().unwrap_or(self.selected_range());
                let mut buffer = self.visual.raw_text().to_owned();
                if buffer.len() - range.len() + text.len() > MAX_TEXT_BYTES {
                    return Err(Error::TooLong);
                }
                let start = utf16_offset(&buffer, range.start) as i64;
                buffer.replace_range(range.clone(), &text);
                let end = start + text.encode_utf16().count() as i64;
                let position = if cursor > 0 {
                    end + cursor as i64 - 1
                } else {
                    start + cursor as i64
                };
                let position = position.clamp(0, buffer.encode_utf16().count() as i64) as u32;
                self.selection = [byte_offset(&buffer, position)?; 2];
                self.composition = (composing && !text.is_empty())
                    .then_some(range.start..range.start + text.len());
                self.visual.set_text(&buffer);
                Ok(!composing || text.is_empty())
            }
            Edit::DeleteSurrounding {
                before,
                after,
                unit,
            } => {
                let range = self.selected_range();
                let text = self.visual.raw_text();
                let (start, end) = match unit {
                    OffsetUnit::Utf16 => (
                        byte_offset(text, utf16_offset(text, range.start).saturating_sub(before))?,
                        byte_offset(
                            text,
                            utf16_offset(text, range.end)
                                .saturating_add(after)
                                .min(text.encode_utf16().count() as u32),
                        )?,
                    ),
                    OffsetUnit::CodePoint => (
                        text[..range.start]
                            .char_indices()
                            .rev()
                            .nth(before.saturating_sub(1) as usize)
                            .map(|(i, _)| i)
                            .unwrap_or(0),
                        text[range.end..]
                            .char_indices()
                            .nth(after as usize)
                            .map(|(i, _)| range.end + i)
                            .unwrap_or(text.len()),
                    ),
                };
                let start = if before == 0 { range.start } else { start };
                let end = if after == 0 { range.end } else { end };
                // Delete the right span first so left-side offsets remain valid.
                self.delete_range(range.end..end);
                self.delete_range(start..range.start);
                Ok(true)
            }
            _ => unreachable!(),
        }
    }

    /// A range the host sent as bytes of this text, around the same characters it is around there.
    fn host_offsets(&self, a: u32, b: u32) -> Result<[usize; 2], Error> {
        let text = self.visual.raw_text();
        let Some(host) = self.host.as_ref().filter(|_| self.host_behind) else {
            return if self.host_behind {
                Ok([a, b].map(|at| offset_within(text, at)))
            } else {
                Ok([byte_offset(text, a)?, byte_offset(text, b)?])
            };
        };
        let old = host.visual.raw_text();
        let carry = |at: u32, start| -> Result<usize, Error> {
            Ok(map_through_change(old, text, byte_offset(old, at)?, start))
        };
        let end = carry(a.max(b), false)?;
        let start = if a == b {
            end
        } else {
            carry(a.min(b), true)?.min(end)
        };
        Ok(if a <= b { [start, end] } else { [end, start] })
    }

    fn selected_range(&self) -> Range<usize> {
        self.selection[0].min(self.selection[1])..self.selection[0].max(self.selection[1])
    }

    fn install_value(&mut self, value: String) {
        if !self.keeps_history(&value) {
            self.history = History::default();
        } else {
            self.history.pending = None;
            self.history.boundary();
        }
        self.visual.set_text(&value);
        for position in &mut self.selection {
            *position = (*position).min(value.len());
            while !value.is_char_boundary(*position) {
                *position -= 1;
            }
        }
        self.composition = None;
        self.owed = None;
        self.host = None;
        self.published = value;
    }

    /// `text` goes to Logic as input; its echo will come back as a value.
    fn publish(&mut self, text: String) {
        self.owed = None;
        if self.unechoed.len() == MAX_UNECHOED {
            self.unechoed.pop_front();
        }
        self.unechoed.push_back(text.clone());
        self.published = text;
    }

    fn keeps_history(&self, value: &str) -> bool {
        value == self.visual.raw_text()
            || self
                .history
                .pending
                .as_ref()
                .is_some_and(|point| point.text.as_ref() == value)
    }

    fn delete_range(&mut self, range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        let remap = |index: usize| {
            if index <= range.start {
                index
            } else {
                index - (index.min(range.end) - range.start)
            }
        };
        self.selection = self.selection.map(remap);
        self.composition = self.composition.as_ref().and_then(|r| {
            let start = remap(r.start);
            let end = remap(r.end);
            (start != end).then_some(start..end)
        });
        let mut text = self.visual.raw_text().to_owned();
        text.replace_range(range, "");
        self.visual.set_text(&text);
    }
}

fn text_hash(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

fn check_size(text: &str) -> Result<(), Error> {
    if text.len() > MAX_TEXT_BYTES {
        Err(Error::TooLong)
    } else {
        Ok(())
    }
}

/// The bytes `old` and `new` share at their start and at their end, never overlapping.
pub(crate) fn common_ends(old: &str, new: &str) -> (usize, usize) {
    let shorter = old.len().min(new.len());
    let prefix = old
        .char_indices()
        .zip(new.chars())
        .find(|((_, a), b)| a != b)
        .map_or(shorter, |((byte, _), _)| byte);
    let mut suffix = 0;
    for (a, b) in old[prefix..].chars().rev().zip(new[prefix..].chars().rev()) {
        if a != b || suffix + a.len_utf8() > shorter - prefix {
            break;
        }
        suffix += a.len_utf8();
    }
    (prefix, suffix)
}

/// Where byte offset `at` of `old` lands in `new`: at the end if it was there, otherwise behind
/// the character it stood behind, in either case of letter. Where that one is gone, ahead of the
/// next one that is left, or else behind the last one before it. `follow` takes it past text
/// inserted right where it stands, or put in place of what it stood in.
fn map_through_change(old: &str, new: &str, at: usize, follow: bool) -> usize {
    if at == old.len() {
        return new.len();
    }
    let (prefix, suffix) = common_ends(old, new);
    let end = old.len() - suffix;
    if at <= prefix && !(follow && at == end) {
        return at;
    }
    if at > end {
        return at + new.len() - old.len();
    }
    let changed = &new[prefix..new.len() - suffix];
    let (passed, ahead) = (folded(&old[prefix..at]), folded(&old[at..end]));
    let shown = folded(changed);
    // Characters are told apart by how many like them stand before, or after, them.
    let behind = |index: usize| {
        let (_, ch) = passed[index];
        let like = passed[..index].iter().filter(|(_, c)| *c == ch).count();
        let found = shown.iter().filter(|(_, c)| *c == ch).nth(like)?;
        Some(found.0.end)
    };
    let before = |index: usize| {
        let (_, ch) = ahead[index];
        let like = ahead[index + 1..].iter().filter(|(_, c)| *c == ch).count();
        let found = shown.iter().rev().filter(|(_, c)| *c == ch).nth(like)?;
        Some(found.0.start)
    };
    let last = passed.len().checked_sub(1);
    let at = last
        .and_then(behind)
        .or_else(|| follow.then_some(changed.len()))
        .or_else(|| (0..ahead.len().min(MAX_SOUGHT)).find_map(before))
        .or_else(|| (0..passed.len()).rev().take(MAX_SOUGHT).find_map(behind));
    prefix + at.unwrap_or(changed.len())
}

/// How many characters around a caret are looked for in a text that lost the nearest ones.
const MAX_SOUGHT: usize = 64;

/// The characters of `text` as capitals, each with the bytes it came from.
fn folded(text: &str) -> Vec<(Range<usize>, char)> {
    text.char_indices()
        .flat_map(|(at, ch)| {
            ch.to_uppercase()
                .map(move |capital| (at..at + ch.len_utf8(), capital))
        })
        .collect()
}

/// `offset` in UTF-16 units as bytes of `text`, brought back to the last character it holds whole.
fn offset_within(text: &str, offset: u32) -> usize {
    let mut units = 0;
    for (byte, ch) in text.char_indices() {
        units += ch.len_utf16() as u32;
        if units > offset {
            return byte;
        }
    }
    text.len()
}

fn utf16_offset(text: &str, byte: usize) -> u32 {
    text[..byte].encode_utf16().count() as u32
}

pub(crate) fn byte_offset(text: &str, offset: u32) -> Result<usize, Error> {
    let mut units = 0;
    for (byte, ch) in text.char_indices() {
        if units == offset {
            return Ok(byte);
        }
        units += ch.len_utf16() as u32;
        if units > offset {
            return Err(Error::InvalidOffset);
        }
    }
    if units == offset {
        Ok(text.len())
    } else {
        Err(Error::InvalidOffset)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_ime_composition_region_does_not_intercept_history_commands() {
        let mut c = Client::new("base");
        c.replace("hello", false);
        c.edit(Edit::Composition { start: 0, end: 9 }).unwrap();
        assert_eq!(c.edit(Edit::Undo).unwrap().snapshot.text, "base");
        c.edit(Edit::Composition { start: 0, end: 4 }).unwrap();
        assert!(c.editor.snapshot().can_redo);
        assert_eq!(c.edit(Edit::Redo).unwrap().snapshot.text, "basehello");
        c.edit(Edit::Undo).unwrap();
        c.replace("pending", true);
        assert!(!c.editor.snapshot().can_redo);
        assert_eq!(c.edit(Edit::Redo).unwrap().snapshot.text, "basepending");
        assert_eq!(c.edit(Edit::Undo).unwrap().snapshot.text, "base");
        assert!(c.editor.snapshot().can_redo);
    }

    #[test]
    fn undo_groups_typing_and_round_trips_exact_selection() {
        let mut c = Client::new("A\u{1f600}Z");
        c.edit(Edit::Selection {
            anchor: 3,
            focus: 1,
        })
        .unwrap();
        c.replace("word", false);
        let restored = c.edit(Edit::Undo).unwrap();
        assert_eq!(restored.snapshot.text, "A\u{1f600}Z");
        assert_eq!(restored.snapshot.selection, [3, 1]);
        assert_eq!(restored.input.as_deref(), Some("A\u{1f600}Z"));
        assert!(restored.snapshot.can_redo);
        assert_eq!(c.edit(Edit::Redo).unwrap().snapshot.text, "AwordZ");
        c.replace("a", false);
        c.replace("b", false);
        c.replace("c", false);
        assert_eq!(c.edit(Edit::Undo).unwrap().snapshot.text, "AwordZ");
        assert_eq!(c.edit(Edit::Undo).unwrap().snapshot.text, "A\u{1f600}Z");
    }

    #[test]
    fn composition_undo_cancels_preedit_then_undoes_committed_input() {
        let mut c = Client::new("");
        c.replace("a", false);
        c.replace("ni", true);
        c.replace("nih", true);
        let cancelled = c.edit(Edit::Undo).unwrap();
        assert_eq!(cancelled.snapshot.text, "a");
        assert_eq!(cancelled.snapshot.composition, None);
        // The preedit reached input as it changed, so dropping it is input too.
        assert_eq!(cancelled.input.as_deref(), Some("a"));
        assert_eq!(c.edit(Edit::Undo).unwrap().snapshot.text, "");
        c.edit(Edit::Redo).unwrap();
        c.replace("ni", true);
        c.replace("\u{4f60}", false);
        assert_eq!(c.edit(Edit::Undo).unwrap().snapshot.text, "a");
        assert_eq!(c.edit(Edit::Redo).unwrap().snapshot.text, "a\u{4f60}");
    }

    #[test]
    fn history_follows_commits_within_batches_and_rolls_back_with_invalid_edits() {
        let mut c = Client::new("");
        let batch = [
            Edit::Replace {
                text: "one".into(),
                cursor: 1,
                composing: false,
            },
            Edit::Replace {
                text: "two".into(),
                cursor: 1,
                composing: true,
            },
        ];
        c.editor
            .apply_batch(&batch, &mut c.fonts, &mut c.layouts)
            .unwrap();
        let before = c.editor.snapshot();
        assert!(
            c.editor
                .apply_batch(
                    &[
                        Edit::Undo,
                        Edit::Selection {
                            anchor: 999,
                            focus: 999
                        }
                    ],
                    &mut c.fonts,
                    &mut c.layouts
                )
                .is_err()
        );
        assert_eq!(c.editor.snapshot(), before);
        assert_eq!(c.edit(Edit::Undo).unwrap().snapshot.text, "one");
        assert_eq!(c.edit(Edit::Undo).unwrap().snapshot.text, "");
        assert_eq!(c.edit(Edit::Redo).unwrap().snapshot.text, "one");
        c.replace("different", false);
        assert!(!c.editor.snapshot().can_redo);
    }

    #[test]
    fn an_uncontrolled_editor_keeps_typed_and_composing_text_on_blur() {
        for composing in [false, true] {
            let mut c = Client::new("");
            c.editor.set_uncontrolled(true);
            c.replace("Nm", composing);
            assert_eq!(c.edit(Edit::Blur).unwrap().snapshot.text, "Nm");
        }
    }

    #[test]
    fn matching_echo_and_blur_keep_history_but_external_values_clear_it() {
        let mut c = Client::new("");
        c.replace("word", false);
        c.edit(Edit::Value("word".into())).unwrap();
        c.replace("preedit", true);
        c.edit(Edit::Blur).unwrap();
        c.edit(Edit::Focus).unwrap();
        assert!(c.editor.snapshot().can_undo);
        assert_eq!(c.edit(Edit::Undo).unwrap().snapshot.text, "");
        c.edit(Edit::Value("server".into())).unwrap();
        c.edit(Edit::Blur).unwrap();
        assert!(!c.editor.snapshot().can_undo);
        assert!(!c.editor.snapshot().can_redo);
    }

    #[test]
    fn a_page_edit_while_focused_is_one_undo_step_and_a_set_value_clears_history() {
        let mut c = Client::new("hello world");
        c.replace("!", false);
        c.edit(Edit::Selection {
            anchor: 0,
            focus: 5,
        })
        .unwrap();
        // Mod+B: the page wraps "hello" and selects it inside the delimiters.
        let change = c
            .edit(Edit::PageValue {
                value: "**hello** world!".into(),
                selection: [2, 7],
            })
            .unwrap();
        assert_eq!(change.input, None, "the page's own value is no input");
        assert_eq!(change.snapshot.selection, [2, 7]);
        assert!(change.snapshot.can_undo);
        let undone = c.edit(Edit::Undo).unwrap();
        assert_eq!(undone.snapshot.text, "hello world!");
        assert_eq!(undone.snapshot.selection, [0, 5], "the selection before it");
        assert_eq!(undone.input.as_deref(), Some("hello world!"));
        let redone = c.edit(Edit::Redo).unwrap();
        assert_eq!(redone.snapshot.text, "**hello** world!");
        assert_eq!(redone.snapshot.selection, [2, 7]);
        // The typing before it is still its own step.
        c.edit(Edit::Undo).unwrap();
        assert_eq!(c.edit(Edit::Undo).unwrap().snapshot.text, "hello world");
        // `set()` while focused still starts a new history.
        c.edit(Edit::Value("other".into())).unwrap();
        assert!(!c.editor.snapshot().can_undo);
        // Unfocused, a page edit is a plain value.
        c.edit(Edit::Blur).unwrap();
        c.edit(Edit::PageValue {
            value: "x".into(),
            selection: [1, 1],
        })
        .unwrap();
        assert_eq!(c.editor.snapshot().text, "x");
    }

    #[test]
    fn a_page_edit_that_keeps_the_text_still_moves_the_caret_and_adds_no_step() {
        let mut c = Client::new("ab😀c");
        c.replace("d", false);
        let change = c
            .edit(Edit::PageValue {
                value: "ab😀cd".into(),
                selection: [2, 2],
            })
            .unwrap();
        assert_eq!(change.snapshot.selection, [2, 2]);
        assert_eq!(c.edit(Edit::Undo).unwrap().snapshot.text, "ab😀c");
    }

    impl Client {
        /// Types `text`, which the page answers with `left`.
        fn type_answered(&mut self, text: &str, left: &str) -> Snapshot {
            let before = self.editor.clone();
            assert!(self.replace(text, false).input.is_some());
            self.answer(&before, Some(left))
        }
        fn answer(&mut self, before: &Editor, left: Option<&str>) -> Snapshot {
            let left = left.map(str::to_owned);
            if let Some(next) =
                self.editor
                    .answered(before, left, &mut self.fonts, &mut self.layouts)
            {
                self.editor = next;
            }
            self.editor.snapshot()
        }
        fn caret(&mut self, at: u32) {
            self.edit(Edit::Selection {
                anchor: at,
                focus: at,
            })
            .unwrap();
        }
    }

    #[test]
    fn refused_typing_leaves_the_text_the_selection_and_the_steps_as_they_were() {
        let mut c = Client::new("");
        c.replace("1", false);
        c.edit(Edit::Undo).unwrap();
        let refused = c.type_answered("a", "");
        assert_eq!((refused.text.as_str(), refused.can_redo), ("", true));
        c.edit(Edit::Redo).unwrap();
        c.caret(0);
        c.replace("2", false);
        assert_eq!(c.type_answered("a", "21").selection, [1, 1]);
        assert_eq!(c.edit(Edit::Undo).unwrap().snapshot.text, "1");
        assert_eq!(c.edit(Edit::Undo).unwrap().snapshot.text, "");
        // Over a selection the letter is refused too, and the selection stands.
        c.edit(Edit::Redo).unwrap();
        c.edit(Edit::SelectAll).unwrap();
        assert_eq!(c.type_answered("a", "1").selection, [0, 1]);
        // A select-all sent along with the text is no selection of the person's.
        c.caret(1);
        let before = c.editor.clone();
        let whole = [
            Edit::SelectAll,
            Edit::Replace {
                text: "1a".into(),
                cursor: 1,
                composing: false,
            },
        ];
        c.editor
            .apply_batch(&whole, &mut c.fonts, &mut c.layouts)
            .unwrap();
        assert_eq!(c.answer(&before, Some("1")).selection, [1, 1]);
        // An undo the page refuses is one it can still make.
        let before = c.editor.clone();
        c.edit(Edit::Undo).unwrap();
        let kept = c.answer(&before, Some("1"));
        assert_eq!((kept.text.as_str(), kept.can_undo), ("1", true));
    }

    #[test]
    fn a_value_the_view_rendered_before_a_refusal_changes_nothing() {
        let mut c = Client::new("");
        c.replace("1", false);
        c.type_answered("a", "1");
        // The cell as it was before all this, then as it is.
        for value in ["", "1", "1"] {
            c.edit(Edit::Value(value.into())).unwrap();
            assert_eq!(c.editor.snapshot().text, "1");
        }
        assert!(c.editor.snapshot().can_undo);
        c.edit(Edit::Value("9".into())).unwrap();
        assert_eq!(c.editor.snapshot().text, "9", "another value still shows");
    }

    #[test]
    fn a_text_the_page_rewrites_is_one_step_with_the_typing_that_caused_it() {
        let mut c = Client::new("");
        for letter in ["a", "b"] {
            let text = c.editor.snapshot().text + letter;
            c.type_answered(letter, &text.to_uppercase());
        }
        assert_eq!(c.editor.snapshot().text, "AB");
        assert_eq!(c.edit(Edit::Undo).unwrap().snapshot.text, "");
        assert_eq!(c.edit(Edit::Redo).unwrap().snapshot.text, "AB");
        // A page that takes away more than the letter leaves no empty step.
        let mut c = Client::new("1");
        let before = c.editor.clone();
        c.replace("a", false);
        c.replace("b", false);
        c.answer(&before, Some("1"));
        assert!(!c.editor.snapshot().can_undo);
    }

    #[test]
    fn a_rewritten_text_keeps_the_caret_behind_its_character() {
        // The text and the caret with `|` before the letter, the letter, and the page's text.
        for (typed, letter, left) in [
            ("x|y", "a", "XA|Y"),
            ("|xy", "a", "A|XY"),
            ("xy|", "a", "XYA|"),
            ("stra|e", "\u{df}", "STRASS|E"),
            ("12|34", "9", "12,9|34"),
            ("1,2|345", "6", "12,6|345"),
            ("123|", "4", "1,234|"),
            ("|234", "1", "1|,234"),
            ("aa|a", "a", "AAA|A"),
            ("12|3", "a", "12|3 "),
            ("a:|b", ")", "a\u{1f642}|b"),
        ] {
            let at = typed.find('|').unwrap() as u32;
            let mut c = Client::new(&typed.replace('|', ""));
            c.caret(at);
            let shown = c.type_answered(letter, &left.replace('|', ""));
            let end = left.find('|').unwrap();
            let end = left[..end].encode_utf16().count() as u32;
            assert_eq!(shown.selection, [end, end], "{typed} {letter} {left}");
        }
    }

    #[test]
    fn a_composition_goes_on_until_the_page_refuses_the_final_change() {
        let compose = |c: &mut Client, text: &str, left: Option<&str>| {
            let before = c.editor.clone();
            c.replace(text, true);
            c.answer(&before, left)
        };
        for ending in [
            Edit::FinishComposition,
            Edit::Blur,
            Edit::Composition { start: 0, end: 0 },
        ] {
            let mut c = Client::new("");
            c.replace("1", false);
            c.edit(Edit::Value("1".into())).unwrap();
            for text in ["n", "ni"] {
                let composing = compose(&mut c, text, Some("1"));
                assert_eq!(composing.text, format!("1{text}"));
                // The frame that brings the cell does not break it off either.
                let shown = c.edit(Edit::Value("1".into())).unwrap().snapshot;
                assert_eq!(shown, composing);
            }
            let before = c.editor.clone();
            assert_eq!(
                c.edit(ending.clone()).unwrap().input.as_deref(),
                Some("1ni")
            );
            let ended = c.answer(&before, Some("1"));
            assert_eq!((ended.text.as_str(), ended.composition), ("1", None));
            c.edit(Edit::Focus).unwrap();
            assert_eq!(c.edit(Edit::Undo).unwrap().snapshot.text, "", "{ending:?}");
        }
        // A cell with a third text does not break it off either.
        let mut c = Client::new("");
        compose(&mut c, "ni", Some("NI"));
        let shown = c.edit(Edit::Value("NI".into())).unwrap().snapshot;
        assert_eq!(
            (shown.text.as_str(), shown.composition),
            ("ni", Some([0, 2]))
        );
        // The page takes what comes next: nothing is owed any more.
        compose(&mut c, "nih", None);
        let before = c.editor.clone();
        c.edit(Edit::FinishComposition).unwrap();
        assert_eq!(c.answer(&before, None).text, "nih");
    }

    #[test]
    fn an_offset_past_the_text_is_brought_inside_only_for_a_host_that_is_behind() {
        let mut c = Client::new("a\u{1f600}");
        let past = |at| Edit::Selection {
            anchor: at,
            focus: at,
        };
        assert_eq!(c.edit(past(9)).unwrap_err(), Error::InvalidOffset);
        c.editor.set_host_behind(true);
        assert_eq!(c.edit(past(9)).unwrap().snapshot.selection, [3, 3]);
        assert_eq!(c.edit(past(2)).unwrap().snapshot.selection, [1, 1]);
        let marked = c.edit(Edit::Composition { start: 1, end: 9 }).unwrap();
        assert_eq!(marked.snapshot.composition, Some([1, 3]));
    }

    struct Client {
        editor: Editor,
        fonts: FontContext,
        layouts: LayoutContext<crate::text::RunBrush>,
    }
    impl Client {
        fn new(value: &str) -> Self {
            let mut client = Self {
                editor: Editor::new(value).unwrap(),
                fonts: FontContext::new(),
                layouts: LayoutContext::new(),
            };
            client.edit(Edit::Focus).unwrap();
            client
        }
        fn edit(&mut self, event: Edit) -> Result<Change, Error> {
            self.editor.apply(event, &mut self.fonts, &mut self.layouts)
        }
        fn replace(&mut self, text: &str, composing: bool) -> Change {
            self.edit(Edit::Replace {
                text: text.into(),
                cursor: 1,
                composing,
            })
            .unwrap()
        }
    }

    #[test]
    fn chinese_preedit_reaches_input_as_it_changes_and_echo_cannot_interrupt_it() {
        let mut client = Client::new("你好");
        // As DOM `input` events do, each composition update is input.
        assert_eq!(client.replace("sh", true).input.as_deref(), Some("你好sh"));
        assert_eq!(
            client.replace("shi", true).snapshot.composition,
            Some([2, 5])
        );
        // A late echo of an earlier composition value is input Logic caught up with, not a change.
        client.edit(Edit::Value("你好sh".into())).unwrap();
        assert_eq!(client.editor.snapshot().text, "你好shi");
        assert_eq!(client.editor.snapshot().composition, Some([2, 5]));
        let committed = client.replace("世界", false);
        assert_eq!(committed.input.as_deref(), Some("你好世界"));
        assert_eq!(committed.snapshot.selection, [4, 4]);
        assert_eq!(committed.snapshot.composition, None);
        assert_eq!(client.edit(Edit::FinishComposition).unwrap().input, None);
        client.edit(Edit::Blur).unwrap();
        // Blur shows what Logic holds: the last echo it sent.
        assert_eq!(client.editor.snapshot().text, "你好sh");
        assert_eq!(client.replace_unfocused(), Error::NotFocused);
    }
    impl Client {
        fn replace_unfocused(&mut self) -> Error {
            self.edit(Edit::Replace {
                text: "x".into(),
                cursor: 1,
                composing: false,
            })
            .unwrap_err()
        }
    }

    #[test]
    fn emoji_offsets_reverse_selection_and_invalid_edits_are_atomic() {
        let mut client = Client::new("A😀中B");
        client
            .edit(Edit::Selection {
                anchor: 4,
                focus: 1,
            })
            .unwrap();
        assert_eq!(client.replace("好", false).snapshot.text, "A好B");
        client.replace("😀", true);
        let before = client.editor.snapshot();
        assert_eq!(
            client
                .edit(Edit::Selection {
                    anchor: 3,
                    focus: 3
                })
                .unwrap_err(),
            Error::InvalidOffset
        );
        assert_eq!(client.editor.snapshot(), before);
        assert_eq!(
            client
                .edit(Edit::Replace {
                    text: "a".repeat(MAX_TEXT_BYTES + 1),
                    cursor: 1,
                    composing: false
                })
                .unwrap_err(),
            Error::TooLong
        );
        assert_eq!(client.editor.snapshot(), before);
        client.edit(Edit::Value("server".into())).unwrap();
        client.edit(Edit::Blur).unwrap();
        assert_eq!(client.editor.snapshot().text, "server");
    }

    #[test]
    fn a_value_logic_sets_while_focused_shows_at_once_and_echoes_do_not() {
        let mut client = Client::new("");
        client.replace("h", false);
        client.replace("i", false);
        client.replace("!", false);
        // Logic is behind the typing: a late echo of an earlier value changes nothing.
        client.edit(Edit::Value("h".into())).unwrap();
        assert_eq!(client.editor.snapshot().text, "hi!");
        // Nor does one that skips a value Logic coalesced.
        client.edit(Edit::Value("hi!".into())).unwrap();
        assert_eq!(client.editor.snapshot().text, "hi!");
        // Logic clears the field on submit: it shows while still focused, caret at the end.
        let change = client.edit(Edit::Value(String::new())).unwrap();
        assert_eq!(change.snapshot.text, "");
        assert_eq!(change.input, None, "Logic set it; no input event");
        assert!(change.snapshot.focused);
        // The echo of the typing before the clear no longer counts: the next value applies.
        client.edit(Edit::Value("draft".into())).unwrap();
        let shown = client.editor.snapshot();
        assert_eq!((shown.text.as_str(), shown.selection), ("draft", [5, 5]));
        assert!(!shown.can_undo, "an external value starts a new history");
        // Typing continues after it.
        assert_eq!(client.replace("s", false).input.as_deref(), Some("drafts"));
    }

    #[test]
    fn a_value_from_code_that_inserts_before_the_caret_moves_it_with_its_text() {
        let mut client = Client::new("hello world");
        client
            .edit(Edit::Selection {
                anchor: 6,
                focus: 8,
            })
            .unwrap();
        let change = client.edit(Edit::Value("**hello** world".into())).unwrap();
        assert_eq!(change.snapshot.selection, [10, 12], "still on \"wo\"");
        // Text after the selection changing leaves it where it was.
        let change = client
            .edit(Edit::Value("**hello** wo\u{1f600}".into()))
            .unwrap();
        assert_eq!(change.snapshot.selection, [10, 12]);
    }

    #[test]
    fn a_value_from_code_that_replaces_the_caret_span_leaves_the_caret_after_it() {
        let mut client = Client::new("hello world");
        client
            .edit(Edit::Selection {
                anchor: 8,
                focus: 8,
            })
            .unwrap();
        let change = client.edit(Edit::Value("hello there!".into())).unwrap();
        assert_eq!(change.snapshot.selection, [12, 12]);
        // A selection over the replaced text covers its replacement.
        client
            .edit(Edit::Selection {
                anchor: 0,
                focus: 5,
            })
            .unwrap();
        let change = client.edit(Edit::Value("hi there!".into())).unwrap();
        assert_eq!(change.snapshot.selection, [0, 2]);
    }

    #[test]
    fn late_out_of_order_echoes_never_end_a_composition_or_move_the_caret() {
        let mut client = Client::new("");
        client.replace("n", true);
        client.replace("ni", true);
        let composing = client.replace("你", true).snapshot;
        for echo in ["n", "你", "ni"] {
            let change = client.edit(Edit::Value(echo.into())).unwrap();
            assert_eq!(change.snapshot, composing, "echo {echo:?}");
            assert_eq!(change.input, None);
        }
        // The composition commits as usual afterwards.
        assert_eq!(client.replace("你", false).input.as_deref(), Some("你"));
        assert_eq!(client.editor.snapshot().composition, None);
    }

    #[test]
    fn a_page_that_transforms_its_input_installs_once() {
        let mut client = Client::new("");
        assert_eq!(client.replace("a", false).input.as_deref(), Some("a"));
        let change = client.edit(Edit::Value("A".into())).unwrap();
        assert_eq!((change.snapshot.text.as_str(), change.input), ("A", None));
        // Its own value back again changes nothing and sends nothing.
        let again = client.edit(Edit::Value("A".into())).unwrap();
        assert_eq!((again.snapshot, again.input), (change.snapshot, None));
        assert_eq!(client.replace("b", false).input.as_deref(), Some("Ab"));
    }

    #[test]
    fn a_value_set_during_composition_ends_it() {
        let mut client = Client::new("");
        client.replace("ni", true);
        let change = client.edit(Edit::Value("你好".into())).unwrap();
        assert_eq!(change.snapshot.text, "你好");
        assert_eq!(change.snapshot.composition, None);
        assert_eq!(change.snapshot.selection, [2, 2]);
        assert_eq!(change.input, None);
    }

    #[test]
    fn replace_range_ends_composition_without_another_input() {
        for value in ["你", "ni"] {
            let mut c = Client::new("");
            c.replace("ni", true);
            let change = c
                .edit(Edit::PageValue {
                    value: value.into(),
                    selection: [1, 1],
                })
                .unwrap();
            assert_eq!(change.snapshot.text, value);
            assert_eq!(change.snapshot.composition, None);
            assert_eq!(change.input, None);
            assert_eq!(c.edit(Edit::FinishComposition).unwrap().input, None);
            if value != "ni" {
                assert_eq!(c.edit(Edit::Undo).unwrap().snapshot.text, "ni");
            }
            assert_eq!(c.edit(Edit::Undo).unwrap().snapshot.text, "");
        }
    }

    #[test]
    fn ime_can_replace_inside_a_grapheme_without_expanding_to_visual_cluster() {
        let mut client = Client::new("ae\u{301}z");
        client
            .edit(Edit::Selection {
                anchor: 2,
                focus: 3,
            })
            .unwrap();
        assert_eq!(client.editor.snapshot().selection, [2, 3]);
        assert_eq!(client.replace("\u{300}", false).snapshot.text, "ae\u{300}z");
        client.edit(Edit::Composition { start: 3, end: 2 }).unwrap();
        let composed = client.replace("\u{302}", true);
        assert_eq!(composed.snapshot.text, "ae\u{302}z");
        assert_eq!(composed.input.as_deref(), Some("ae\u{302}z"));
        assert_eq!(
            client
                .edit(Edit::FinishComposition)
                .unwrap()
                .input
                .as_deref(),
            Some("ae\u{302}z")
        );
    }

    #[test]
    fn empty_preedit_and_relative_cursor_positions_follow_the_replacement_range() {
        let mut client = Client::new("abcd");
        client
            .edit(Edit::Selection {
                anchor: 1,
                focus: 3,
            })
            .unwrap();
        client.replace("你好", true);
        let empty = client.replace("", true);
        assert_eq!(empty.snapshot.text, "ad");
        assert_eq!(empty.input.as_deref(), Some("ad"));
        assert_eq!(
            client
                .edit(Edit::FinishComposition)
                .unwrap()
                .input
                .as_deref(),
            None
        );
        let change = client
            .edit(Edit::Replace {
                text: "XY".into(),
                cursor: 0,
                composing: false,
            })
            .unwrap();
        assert_eq!(change.snapshot.text, "aXYd");
        assert_eq!(change.snapshot.selection, [1, 1]);
        let change = client
            .edit(Edit::Replace {
                text: "!".into(),
                cursor: i32::MAX,
                composing: false,
            })
            .unwrap();
        assert_eq!(change.snapshot.selection, [5, 5]);
        let change = client
            .edit(Edit::Replace {
                text: "!".into(),
                cursor: i32::MIN,
                composing: false,
            })
            .unwrap();
        assert_eq!(change.snapshot.selection, [0, 0]);
    }

    #[test]
    fn surrounding_deletion_preserves_selection_and_remaps_composition() {
        let mut client = Client::new("a😀中文😀b");
        client
            .edit(Edit::Selection {
                anchor: 5,
                focus: 3,
            })
            .unwrap();
        let deleted = client
            .edit(Edit::DeleteSurrounding {
                before: 1,
                after: 1,
                unit: OffsetUnit::CodePoint,
            })
            .unwrap();
        assert_eq!(deleted.snapshot.text, "a中文b");
        assert_eq!(deleted.snapshot.selection, [3, 1]);
        client.edit(Edit::Composition { start: 0, end: 4 }).unwrap();
        let deleted = client
            .edit(Edit::DeleteSurrounding {
                before: 99,
                after: 99,
                unit: OffsetUnit::Utf16,
            })
            .unwrap();
        assert_eq!(deleted.snapshot.text, "中文");
        assert_eq!(deleted.snapshot.composition, Some([0, 2]));
        assert_eq!(deleted.input.as_deref(), Some("中文"));
        assert_eq!(
            client
                .edit(Edit::FinishComposition)
                .unwrap()
                .input
                .as_deref(),
            Some("中文")
        );
    }

    #[test]
    fn utf16_deletion_rejects_split_surrogates_and_zero_lengths_are_noops() {
        let mut client = Client::new("😀");
        let before = client.editor.snapshot();
        assert_eq!(
            client
                .edit(Edit::DeleteSurrounding {
                    before: 1,
                    after: 0,
                    unit: OffsetUnit::Utf16
                })
                .unwrap_err(),
            Error::InvalidOffset
        );
        assert_eq!(client.editor.snapshot(), before);
        let noop = client
            .edit(Edit::DeleteSurrounding {
                before: 0,
                after: 0,
                unit: OffsetUnit::CodePoint,
            })
            .unwrap();
        assert_eq!(noop.snapshot, before);
        assert_eq!(noop.input, None);
        assert_eq!(
            client
                .edit(Edit::DeleteSurrounding {
                    before: 2,
                    after: 0,
                    unit: OffsetUnit::Utf16
                })
                .unwrap()
                .input
                .as_deref(),
            Some("")
        );
    }

    #[test]
    fn batches_publish_only_committed_text_and_roll_back_every_state_field_on_failure() {
        let mut client = Client::new("");
        let edits = [
            Edit::Replace {
                text: "ni".into(),
                cursor: 1,
                composing: true,
            },
            Edit::Replace {
                text: "你".into(),
                cursor: 1,
                composing: false,
            },
            Edit::Replace {
                text: "hao".into(),
                cursor: 1,
                composing: true,
            },
        ];
        let change = client
            .editor
            .apply_batch(&edits, &mut client.fonts, &mut client.layouts)
            .unwrap();
        assert_eq!(
            change.input.as_deref(),
            Some("你hao"),
            "the batch's last value"
        );
        assert_eq!(change.snapshot.text, "你hao");
        assert_eq!(change.snapshot.composition, Some([1, 4]));
        let before = client.editor.snapshot();
        let bad = [
            Edit::Value("bad echo".into()),
            Edit::FinishComposition,
            Edit::Selection {
                anchor: 999,
                focus: 999,
            },
        ];
        assert_eq!(
            client
                .editor
                .apply_batch(&bad, &mut client.fonts, &mut client.layouts)
                .unwrap_err(),
            Error::InvalidOffset
        );
        assert_eq!(client.editor.snapshot(), before);
        assert_eq!(
            client
                .edit(Edit::FinishComposition)
                .unwrap()
                .input
                .as_deref(),
            Some("你hao")
        );
        assert_eq!(
            client
                .editor
                .apply_batch(
                    &vec![Edit::Focus; MAX_BATCH_EDITS + 1],
                    &mut client.fonts,
                    &mut client.layouts
                )
                .unwrap_err(),
            Error::TooManyEdits
        );
        client.edit(Edit::Blur).unwrap();
        assert_eq!(client.editor.snapshot().text, "");
    }

    #[test]
    fn clearing_the_region_finishes_a_composition_once() {
        let mut client = Client::new("a");
        assert_eq!(client.replace("中", true).input.as_deref(), Some("a中"));
        assert_eq!(
            client
                .edit(Edit::Composition { start: 1, end: 1 })
                .unwrap()
                .input
                .as_deref(),
            Some("a中")
        );
        assert_eq!(client.edit(Edit::FinishComposition).unwrap().input, None);
    }

    #[test]
    fn blur_finishes_a_reopened_composition_and_keeps_what_logic_was_told() {
        // "hellos" committed, then backspaces reopen the word: the IME composes "hell".
        let mut client = Client::new("");
        assert_eq!(
            client.replace("hellos", false).input.as_deref(),
            Some("hellos")
        );
        client.edit(Edit::Value("hellos".into())).unwrap();
        client.edit(Edit::Composition { start: 0, end: 6 }).unwrap();
        assert_eq!(client.replace("hell", true).input.as_deref(), Some("hell"));
        // Logic answers with the composed value before or after the blur; either way it stays.
        client.edit(Edit::Value("hell".into())).unwrap();
        let blurred = client.edit(Edit::Blur).unwrap();
        assert_eq!(blurred.snapshot.composition, None);
        assert_eq!(blurred.snapshot.text, "hell");
        assert_eq!(blurred.input.as_deref(), Some("hell"));
    }

    #[test]
    fn limits_apply_to_resulting_buffer_and_controlled_values() {
        assert!(matches!(
            Editor::new(&"x".repeat(MAX_TEXT_BYTES + 1)),
            Err(Error::TooLong)
        ));
        let mut client = Client::new("x");
        let before = client.editor.snapshot();
        assert_eq!(
            client
                .edit(Edit::Replace {
                    text: "y".repeat(MAX_TEXT_BYTES),
                    cursor: 1,
                    composing: true
                })
                .unwrap_err(),
            Error::TooLong
        );
        assert_eq!(client.editor.snapshot(), before);
        assert_eq!(
            client
                .edit(Edit::Value("z".repeat(MAX_TEXT_BYTES + 1)))
                .unwrap_err(),
            Error::TooLong
        );
        client.edit(Edit::Blur).unwrap();
        assert_eq!(client.editor.snapshot().text, "x");
    }
}
