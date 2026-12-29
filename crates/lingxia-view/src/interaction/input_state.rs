use crate::protocol::{field, tag};
use crate::{
    DisplayList, Renderer,
    protocol::{Record, identities},
    text::input::{Edit, Editor, MAX_BATCH_EDITS, Snapshot},
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

const MAX_EDITORS: usize = 128;
const MAX_EDITOR_BYTES: usize = 1024 * 1024;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InputReply {
    pub token: u64,
    pub state: Snapshot,
    pub needs_view_render: bool,
    /// `enterKeyHint` next/previous moved focus: token and state belong to this editor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moved_to: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) hide_on_submit: bool,
}

#[derive(Clone)]
struct Entry {
    /// Shared with the frame copies of this state until an edit replaces it.
    editor: std::sync::Arc<Editor>,
    enabled: bool,
    visible: bool,
    /// Laid out with a size, though maybe scrolled or covered out of view.
    sized: bool,
    autofocus: bool,
    /// A `focus()` request moves focus here even from another editor.
    refocus: bool,
    focus_request: u64,
    /// A `showPicker()` request opens this editor's picker once it is shown.
    repick: bool,
    picker_request: u64,
    selection_request: u64,
    /// A `setSelection`/`replaceRange` range (UTF-16) an unfocused editor takes when focused.
    pending_selection: Option<[u32; 2]>,
    /// This focus took a requested selection: keyboard entry leaves it in place.
    chose_selection: bool,
    on_selection_change: Option<u64>,
    /// What `onSelectionChange` last reported.
    reported_selection: String,
    /// Record order, which is reading order.
    order: usize,
    enter_key_hint: Option<String>,
    on_input: Option<u64>,
    on_submit: Option<u64>,
    on_paste: Option<u64>,
    /// `onUndo` and `onRedo`, and whether the page offers each: its steps, not the editor's.
    on_history: [Option<u64>; 2],
    offers_history: [bool; 2],
    /// `onCopy` and `onCut`, and whether the page says the menus offer what it hears.
    on_copy: [Option<u64>; 2],
    offers_copy: Option<bool>,
    on_select_all: Option<u64>,
    /// A `<textarea>`: a paste keeps its line breaks.
    multiline: bool,
    secure: bool,
    secure_connection: bool,
    scroll_offset: [f32; 2],
    /// A scroll key moved the text: the caret may be out of view until it or the text changes.
    scrolled: bool,
    rules: crate::interaction::input_rules::Rules,
}

impl Entry {
    fn reports_composition(&self) -> bool {
        self.rules.input_filter.is_none() && !self.rules.picker()
    }

    /// The editor as the platform and the menus see it: a page that hears undo says what it offers,
    /// except for a composition, which the editor takes back itself.
    fn state(&self) -> crate::text::input::Snapshot {
        let mut state = self.editor.snapshot();
        [state.can_copy, state.can_cut] = self.on_copy.map(|handler| handler.and(self.offers_copy));
        if !self.editor.preedit_changed() {
            let own = [&mut state.can_undo, &mut state.can_redo];
            for (own, (handler, offered)) in own
                .into_iter()
                .zip(self.on_history.iter().zip(self.offers_history))
            {
                if handler.is_some() {
                    *own = offered;
                }
            }
        }
        state
    }

    fn drawn_as(&self, value: &str, shown: Option<&crate::text::editing::ShownMap>) -> bool {
        self.editor.text() == value
            && shown.is_none_or(|shown| {
                shown.shorthand.is_empty()
                    || crate::text::editing::hidden_runs(
                        &shown.shorthand,
                        self.editor.focused_selection(),
                    ) == shown.hidden
            })
    }
}

#[derive(Clone, Default)]
pub(crate) struct Inputs {
    entries: HashMap<String, Entry>,
    focused: Option<String>,
    token: u64,
    /// Final values from a blur or submit, reported once committed.
    committed: Vec<(u64, String)>,
    /// The one static-text selection a page may hold; editors never share it.
    pub(crate) text_selection: Option<TextSelection>,
    /// The platform ended editing: a focus the page makes itself (autoFocus,
    /// `focus()`) shows no keyboard until the user focuses an editor again.
    keyboard_held: bool,
    /// `onSelectionChange` calls queued for the session: handle and payload.
    selection_due: Vec<(u64, String)>,
    /// The newest `useEditor` selection request any earlier frame carried (the runtime numbers them page-wide).
    selection_mark: u64,
    /// A `focus()` request moved the focus in the last decoration; the session reveals the editor.
    focus_requested: bool,
    /// Times the core itself changed the focused editor's text, which the platform learns only
    /// from a reply.
    pub(crate) text_changes: u64,
    /// The request that runs was sent before the platform learned the last of them.
    pub(crate) host_behind: bool,
    /// A user activation ran in this frame, allowing `autoFocus` or `focus()` to raise the keyboard.
    user_activation: bool,
}

/// A static-text selection: the anchor in one selectable text, the focus in the same or a
/// later or earlier one; every selectable text between them in tree order is selected too.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TextSelection {
    pub anchor: TextEnd,
    pub focus: TextEnd,
}

/// One end of a static-text selection: a byte offset into a node's display text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TextEnd {
    pub identity: String,
    pub text: String,
    pub at: usize,
}

impl TextSelection {
    /// Whether `identity` holds an end: the node the platform drives handles through.
    pub fn ends_in(&self, identity: &str) -> bool {
        self.anchor.identity == identity || self.focus.identity == identity
    }

    /// Each selectable text the selection covers, in tree order, with its selected bytes;
    /// `None` when an end left the page or its text changed.
    pub(crate) fn parts(
        &self,
        nodes: &[crate::scene::node::NodeSnapshot],
        selectables: &[Option<std::sync::Arc<crate::scene::retained::SelectableText>>],
    ) -> Option<Vec<(usize, std::ops::Range<usize>)>> {
        let text = |index: usize| {
            nodes[index].selectable?;
            selectables.get(index)?.as_deref()
        };
        let index = |end: &TextEnd| {
            let index = nodes.iter().position(|n| n.identity == end.identity)?;
            let shown = &text(index)?.text;
            (*shown == end.text && shown.is_char_boundary(end.at)).then_some(index)
        };
        let (anchor, focus) = (index(&self.anchor)?, index(&self.focus)?);
        if anchor == focus {
            let (a, f) = (self.anchor.at, self.focus.at);
            return Some(vec![(anchor, a.min(f)..a.max(f))]);
        }
        let (first, last) = if anchor < focus {
            (&self.anchor, &self.focus)
        } else {
            (&self.focus, &self.anchor)
        };
        let (from, to) = (anchor.min(focus), anchor.max(focus));
        let panels = Panels::new(nodes);
        Some(
            (from..=to)
                // A panel declared between the ends, or inert text, is not part of it.
                .filter(|&index| index == from || index == to || panels.joins(from, index))
                .filter_map(|index| {
                    let length = text(index)?.text.len();
                    let start = if index == from { first.at } else { 0 };
                    let end = if index == to { last.at } else { length };
                    Some((index, start..end))
                })
                .collect(),
        )
    }
}

/// The top-layer panel (dialog, popover) each node sits in, by identity prefix: a selection
/// stays inside one, or outside every one.
pub(crate) struct Panels<'a> {
    nodes: &'a [crate::scene::node::NodeSnapshot],
    panels: Vec<&'a str>,
}

impl<'a> Panels<'a> {
    pub(crate) fn new(nodes: &'a [crate::scene::node::NodeSnapshot]) -> Self {
        let panels = nodes
            .iter()
            .filter(|node| node.panel)
            .map(|node| &*node.identity)
            .collect();
        Self { nodes, panels }
    }

    /// The innermost panel holding node `index`; `None` on the page outside every panel.
    pub(crate) fn of(&self, index: usize) -> Option<&'a str> {
        let identity = &*self.nodes[index].identity;
        self.panels
            .iter()
            .copied()
            .filter(|panel| {
                identity.len() > panel.len()
                    && identity.starts_with(panel)
                    && identity.as_bytes()[panel.len()] == b'/'
            })
            .max_by_key(|panel| panel.len())
    }

    /// Whether a selection anchored in `anchor` may take node `index`: not inert, same panel.
    pub(crate) fn joins(&self, anchor: usize, index: usize) -> bool {
        !self.nodes[index].inert && self.of(index) == self.of(anchor)
    }
}

impl Inputs {
    /// Whether `identity` was on screen in the last decorated frame.
    pub fn visible(&self, identity: &str) -> bool {
        self.entries.get(identity).is_some_and(|e| e.visible)
    }

    pub fn focused(&self) -> Option<&str> {
        self.focused.as_deref()
    }

    /// Whether a `focus()` request moved the focus since the last call.
    pub fn take_focus_requested(&mut self) -> bool {
        std::mem::take(&mut self.focus_requested)
    }

    pub fn invalidate_after(&mut self, previous: &Self) -> Result<(), String> {
        self.token = self.token.max(previous.token);
        self.advance()
    }
    pub fn clear(&mut self) {
        self.entries.clear();
        self.focused = None;
        self.token = self.token.saturating_add(1);
        self.keyboard_held = false;
        self.user_activation = false;
        self.text_selection = None;
        self.committed.clear();
        self.selection_due.clear();
    }
    /// The platform blurred (`true`) or the user focused (`false`) an editor.
    pub fn hold_keyboard(&mut self, held: bool) {
        self.keyboard_held = held;
    }
    /// Marks whether a user activation (`Dispatch::Click`) is driving the next decoration.
    pub fn set_user_activation(&mut self, active: bool) {
        self.user_activation = active;
    }

    fn advance(&mut self) -> Result<(), String> {
        self.token = self
            .token
            .checked_add(1)
            .ok_or("VIEW_INPUT: exhausted focus tokens")?;
        Ok(())
    }

    pub fn reconcile(&mut self, records: &[Record], renderer: &mut Renderer) -> Result<(), String> {
        let ids = identities(records);
        let wanted: HashSet<_> = records
            .iter()
            .zip(&ids)
            .filter(|(r, _)| matches!(r.tag, tag::INPUT | tag::TEXTAREA))
            .map(|(_, id)| id.clone())
            .collect();
        if wanted.len() > MAX_EDITORS {
            return Err("VIEW_INPUT: too many editors".into());
        }
        let projected: usize = records
            .iter()
            .zip(&ids)
            .filter(|(r, _)| matches!(r.tag, tag::INPUT | tag::TEXTAREA))
            .map(|(r, id)| {
                let entry = self.entries.get(&**id);
                // An uncontrolled editor's own text is its value.
                let value = r
                    .string(field::INPUT_VALUE)
                    .or_else(|| entry.map(|e| e.editor.text()))
                    .unwrap_or("");
                entry
                    .map(|e| {
                        e.editor
                            .projected_value_bytes(value, r.number(field::ENABLED) != Some(0.0))
                    })
                    .unwrap_or(value.len() * 3)
            })
            .sum();
        if projected > MAX_EDITOR_BYTES {
            return Err("VIEW_INPUT: editor text budget exceeded".into());
        }
        self.entries.retain(|id, _| wanted.contains(id.as_str()));
        if self
            .focused
            .as_ref()
            .is_some_and(|id| !wanted.contains(id.as_str()))
        {
            self.focused = None;
            self.advance()?;
        }
        let mut newest_request = self.selection_mark;
        for (order, (record, id)) in records
            .iter()
            .zip(ids)
            .enumerate()
            .filter(|(_, (r, _))| matches!(r.tag, tag::INPUT | tag::TEXTAREA))
        {
            // No value is an uncontrolled field: its text lives here, never reset by a render.
            let controlled = record.string(field::INPUT_VALUE);
            let value = controlled.unwrap_or("");
            let focus_request = record.number(field::FOCUS_REQUEST).unwrap_or(0.0) as u64;
            let picker_request = record.number(field::PICKER_REQUEST).unwrap_or(0.0) as u64;
            let selection_request = record
                .fields
                .iter()
                .find(|(id, _)| *id == field::SELECTION_REQUEST)
                .and_then(|(_, v)| {
                    let parts = v.as_array()?;
                    let [seq, start, end] = parts.get(..3)? else {
                        return None;
                    };
                    Some((
                        seq.as_u64()?,
                        [start.as_u64()? as u32, end.as_u64()? as u32],
                        parts.len() == 4,
                    ))
                });
            if let Some((seq, ..)) = selection_request {
                newest_request = newest_request.max(seq);
            }
            if !self.entries.contains_key(&*id) {
                self.entries.insert(
                    id.to_string(),
                    Entry {
                        editor: std::sync::Arc::new(
                            Editor::new(value).map_err(|e| format!("VIEW_INPUT: {e:?}"))?,
                        ),
                        enabled: true,
                        visible: false,
                        sized: false,
                        autofocus: record.number(field::AUTO_FOCUS) == Some(1.0),
                        // The runtime sends a mounting element only a request made since its handle
                        // last left the page, so a new editor takes it, as any other element does.
                        refocus: focus_request > 0,
                        focus_request,
                        repick: false,
                        picker_request,
                        // A request made after the last frame is this editor's to take as it mounts
                        // (a handler that opens a field and places its caret); an older one is not.
                        selection_request: selection_request
                            .filter(|(seq, ..)| *seq <= self.selection_mark)
                            .map_or(0, |(seq, ..)| seq),
                        pending_selection: None,
                        chose_selection: false,
                        on_selection_change: None,
                        reported_selection: String::new(),
                        order,
                        enter_key_hint: None,
                        on_input: None,
                        on_submit: None,
                        on_paste: None,
                        on_history: [None; 2],
                        offers_history: [true; 2],
                        on_copy: [None; 2],
                        offers_copy: None,
                        on_select_all: None,
                        multiline: false,
                        secure: false,
                        secure_connection: false,
                        scroll_offset: [0.0; 2],
                        scrolled: false,
                        rules: Default::default(),
                    },
                );
            }
            let entry = self.entries.get_mut(&*id).unwrap();
            entry.enabled = record.number(field::ENABLED) != Some(0.0);
            entry.order = order;
            entry.enter_key_hint = record.string(field::ENTER_KEY_HINT).map(str::to_owned);
            if focus_request > entry.focus_request {
                entry.focus_request = focus_request;
                entry.refocus = true;
            }
            if picker_request > entry.picker_request {
                entry.picker_request = picker_request;
                entry.repick = true;
            }
            entry.rules = crate::interaction::input_rules::Rules::from_record(record);
            entry.on_input = record
                .fields
                .iter()
                .find(|(id, _)| *id == field::ON_INPUT)
                .and_then(|(_, v)| v.as_u64());
            entry.on_submit = record
                .fields
                .iter()
                .find(|(id, _)| *id == field::ON_SUBMIT)
                .and_then(|(_, v)| v.as_u64());
            entry.on_selection_change = record
                .fields
                .iter()
                .find(|(id, _)| *id == field::ON_SELECTION_CHANGE)
                .and_then(|(_, v)| v.as_u64());
            entry.on_paste = record
                .fields
                .iter()
                .find(|(id, _)| *id == field::ON_PASTE)
                .and_then(|(_, v)| v.as_u64());
            let handler = |prop| {
                let mut fields = record.fields.iter();
                fields
                    .find(|(id, _)| *id == prop)
                    .and_then(|(_, value)| value.as_u64())
            };
            entry.on_history = [field::ON_UNDO, field::ON_REDO].map(handler);
            entry.on_copy = [field::ON_COPY, field::ON_CUT].map(handler);
            entry.on_select_all = handler(field::ON_SELECT_ALL);
            entry.offers_copy = record.number(field::CAN_COPY).map(|can| can != 0.0);
            entry.offers_history =
                [field::CAN_UNDO, field::CAN_REDO].map(|can| record.number(can) != Some(0.0));
            entry.multiline = record.tag == tag::TEXTAREA;
            entry.secure = record.number(field::SECURE) == Some(1.0);
            entry.secure_connection =
                super::ime::secure(entry.secure, record.string(field::AUTO_COMPLETE));
            if entry.editor.uncontrolled() != controlled.is_none() {
                std::sync::Arc::make_mut(&mut entry.editor).set_uncontrolled(controlled.is_none());
            }
            let focused = self.focused.as_deref() == Some(&*id);
            let fresh = selection_request.filter(|(seq, ..)| *seq > entry.selection_request);
            if let Some(value) = controlled {
                // `replaceRange` on the focused editor: its value and selection as one undo step.
                let edit = match fresh {
                    Some((_, selection, true)) if focused => Edit::PageValue {
                        value: value.into(),
                        selection,
                    },
                    _ => Edit::Value(value.into()),
                };
                let shown = entry.editor.clone();
                renderer.edit_text(&mut entry.editor, &[edit])?;
                if focused && shown.text() != entry.editor.text() {
                    self.text_changes += 1;
                }
            }
            // After the value: `replaceRange` sends its text and the caret after it together.
            if let Some((seq, range, page_edit)) = fresh {
                entry.selection_request = seq;
                if !(page_edit && focused && controlled.is_some()) {
                    entry.pending_selection = Some(range);
                }
            }
            if self.focused.as_deref() == Some(&*id)
                && let Some(range) = entry.pending_selection.take()
            {
                select(&mut entry.editor, range, renderer)?;
            }
            if !entry.enabled && self.focused.as_deref() == Some(&id) {
                self.blur(renderer)?;
            }
        }
        self.selection_mark = newest_request;
        self.check_budget()
    }

    pub fn apply_values(&self, records: &mut [Record]) {
        if self.entries.is_empty() {
            return;
        }
        let ids = identities(records);
        let mut runs: HashMap<usize, Vec<usize>> = HashMap::new();
        for (index, record) in records.iter().enumerate() {
            if record.tag == tag::SPAN
                && let Some(parent) = record.parent
                && matches!(records[parent].tag, tag::INPUT | tag::TEXTAREA)
            {
                runs.entry(parent).or_default().push(index);
            }
        }
        for (index, id) in ids.into_iter().enumerate() {
            let Some(entry) = self.entries.get(&*id) else {
                continue;
            };
            let text = entry.editor.text();
            if let Some(members) = runs.get(&index) {
                let logic = records[index]
                    .string(field::INPUT_VALUE)
                    .unwrap_or("")
                    .to_owned();
                let mut texts: Vec<String> = members
                    .iter()
                    .map(|member| records[*member].text.to_string())
                    .collect();
                let spelled = texts.concat() == logic;
                let groups = spelled.then(|| group_members(records, members));
                if !spelled {
                    warn_unspelled();
                } else if text != logic {
                    // Typing shows before Logic re-renders: its runs follow the text until then.
                    let (steps, scattered) = entry.editor.steps_from(&logic);
                    if scattered {
                        texts.iter_mut().for_each(String::clear);
                    } else {
                        let shorthand: Vec<bool> = members
                            .iter()
                            .map(|member| records[*member].has(field::SHORTHAND))
                            .collect();
                        let mut from = logic.as_str();
                        for step in steps {
                            carry_runs(&mut texts, &shorthand, from, step);
                            from = step;
                        }
                    }
                    for (member, text) in members.iter().zip(&texts) {
                        records[*member].text = text.as_str().into();
                    }
                }
                if let Some(groups) = groups {
                    mark_revealed(
                        records,
                        members,
                        &texts,
                        &groups,
                        entry.editor.focused_selection(),
                    );
                }
            }
            let record = &mut records[index];
            if !record.has(field::INPUT_VALUE) {
                // A shown form made from no value would cover the user's own text.
                record.fields.remove(field::DISPLAY_VALUE);
            }
            record
                .fields
                .set(field::INPUT_VALUE, serde_json::Value::String(text.into()));
        }
    }

    pub fn apply_styles(&self, records: &mut [Record]) -> Result<(), String> {
        match self.focused.as_deref() {
            Some(identity) => {
                apply_state_style(records, identity, crate::protocol::state::FOCUS)?;
                // An editor shows focus however it got it, as CSS `:focus-visible` does.
                apply_state_style(records, identity, crate::protocol::state::FOCUS_VISIBLE)?;
                apply_focus_within(records, identity)
            }
            None => Ok(()),
        }
    }

    pub fn decorate(
        &mut self,
        display: &mut DisplayList,
        renderer: &mut Renderer,
    ) -> Result<(), String> {
        if self.entries.is_empty() && self.focused.is_none() {
            self.user_activation = false;
            if let Some(selection) = &self.text_selection
                && !display.decorate_selection(selection)
            {
                self.text_selection = None;
            }
            return Ok(());
        }
        for entry in self.entries.values_mut() {
            entry.visible = false;
            entry.sized = false;
        }
        for node in display.nodes.iter() {
            if let Some(entry) = self.entries.get_mut(&*node.identity) {
                entry.visible = node.visible_bounds[2] > 0.0 && node.visible_bounds[3] > 0.0;
                entry.sized = node.bounds[2] > 0.0 && node.bounds[3] > 0.0;
            }
        }
        // An editor scrolled out of view keeps focus and its keyboard, as on iOS and Android;
        // leaving the display or ceasing to be an editor ends it.
        if self.focused.as_ref().is_some_and(|id| {
            !display
                .nodes
                .iter()
                .any(|node| &*node.identity == id.as_str() && node.input.is_some())
        }) {
            self.blur(renderer)?;
        }
        for node in display.nodes.iter() {
            if let Some(entry) = self.entries.get_mut(&*node.identity)
                && entry.autofocus
                && entry.visible
            {
                entry.autofocus = false;
                if self.focused.is_none()
                    && self.focus(&node.identity, renderer)?
                    && self.user_activation
                {
                    self.keyboard_held = false;
                }
            }
        }
        // `focus()` takes an editor scrolled out of view too, and the reveal brings it on screen;
        // only one that is not laid out waits until it is.
        let requested = display.nodes.iter().find(|node| {
            self.entries
                .get(&*node.identity)
                .is_some_and(|e| e.refocus && e.sized)
        });
        if let Some(node) = requested {
            let identity = node.identity.clone();
            let already_focused = self.focused.as_deref() == Some(&*identity);
            let focused = self.focus(&identity, renderer)?;
            self.focus_requested |= focused;
            if focused && self.user_activation {
                self.keyboard_held = false;
                if already_focused {
                    self.advance()?;
                }
            }
        }
        for entry in self.entries.values_mut() {
            entry.refocus &= !entry.sized;
        }
        self.user_activation = false;
        for node in std::sync::Arc::make_mut(&mut display.nodes) {
            // A shown, enabled date or time editor asks the host to open its picker, as a tap does.
            if let (Some(input), Some(entry)) =
                (&mut node.input, self.entries.get_mut(&*node.identity))
                && entry.repick
                && entry.visible
            {
                entry.repick = false;
                input.show_picker = entry.enabled && input.attributes.picker.is_some();
            }
            if let (Some(input), Some(entry)) = (&mut node.input, self.entries.get(&*node.identity))
            {
                let snapshot = entry.state();
                input.scroll_offset = if snapshot.focused {
                    entry.scroll_offset
                } else {
                    [0.0; 2]
                };
                input.scrolled = entry.scrolled;
                input.edit = Some(snapshot);
                input.edit_token =
                    (self.focused.as_deref() == Some(&*node.identity)).then_some(self.token);
                input.raise_keyboard = input.edit_token.is_some()
                    && !self.keyboard_held
                    && !input.attributes.read_only;
            }
        }
        display.decorate_inputs();
        self.note_selection(display);
        if let Some(selection) = &self.text_selection
            && !display.decorate_selection(selection)
        {
            self.text_selection = None;
        }
        for node in display.nodes.iter() {
            if let (Some(input), Some(entry)) = (&node.input, self.entries.get_mut(&*node.identity))
            {
                entry.scroll_offset = if input.geometry.is_some() {
                    input.scroll_offset
                } else {
                    [0.0; 2]
                };
            }
        }
        Ok(())
    }

    /// The editor's text changed since the layout, or its selection reveals other shorthand.
    pub fn needs_layout(&self, display: &DisplayList) -> bool {
        display.nodes.iter().enumerate().any(|(index, node)| {
            let (Some(input), Some(entry)) =
                (node.input.as_ref(), self.entries.get(&*node.identity))
            else {
                return false;
            };
            let shaped = display.retained.inputs.get(index).and_then(Option::as_ref);
            !entry.drawn_as(&input.value, shaped.map(|shaped| &shaped.shown))
        })
    }

    /// Whether editor `id` is drawn as it stands by a layout of `value`, shown as `shown` says.
    pub(crate) fn drawn_as(
        &self,
        id: &str,
        value: &str,
        shown: &crate::text::editing::ShownMap,
    ) -> bool {
        self.entries
            .get(id)
            .is_some_and(|entry| entry.drawn_as(value, Some(shown)))
    }

    /// Scroll editor `id`'s text down to `y`, wherever its caret is.
    pub(crate) fn scroll(&mut self, id: &str, y: f32) {
        if let Some(entry) = self.entries.get_mut(id) {
            entry.scroll_offset[1] = y;
            entry.scrolled = true;
        }
    }

    /// Editor `id`'s state and the column its line moves keep.
    pub(crate) fn caret(&self, id: &str) -> Option<(crate::text::input::Snapshot, Option<f32>)> {
        let editor = &self.entries.get(id)?.editor;
        Some((editor.snapshot(), editor.column()))
    }

    /// A field out of view takes focus too: a keyboard that rose before the focus can cover
    /// the tapped field, and the focus reveals it.
    pub fn focus(&mut self, id: &str, renderer: &mut Renderer) -> Result<bool, String> {
        if !self
            .entries
            .get(id)
            .is_some_and(|e| e.enabled && (e.visible || e.sized))
        {
            return Ok(false);
        }
        if self.focused.as_deref() == Some(id) {
            return Ok(true);
        }
        self.blur(renderer)?;
        self.advance()?;
        self.text_selection = None;
        let entry = self.entries.get_mut(id).unwrap();
        renderer.edit_text(&mut entry.editor, &[Edit::Focus])?;
        entry.scrolled = false;
        entry.chose_selection = entry.pending_selection.is_some();
        if let Some(range) = entry.pending_selection.take() {
            select(&mut entry.editor, range, renderer)?;
        }
        self.focused = Some(id.into());
        Ok(true)
    }

    /// Queues `onSelectionChange` once a frame when the focused editor's selection, or where
    /// it shows, changed since it last reported. Rects are in page points; none off screen.
    fn note_selection(&mut self, display: &DisplayList) {
        let Some(id) = self.focused.as_deref() else {
            return;
        };
        let Some(entry) = self.entries.get_mut(id) else {
            return;
        };
        let Some(handle) = entry.on_selection_change else {
            return;
        };
        let [start, end] = ordered(entry.editor.snapshot().selection);
        let geometry = display
            .nodes
            .iter()
            .find(|node| &*node.identity == id)
            .and_then(|node| node.input.as_ref()?.geometry.as_ref());
        let rect =
            |r: &[f32; 4]| serde_json::json!({"x": r[0], "y": r[1], "width": r[2], "height": r[3]});
        let mut payload = serde_json::json!({
            "start": start,
            "end": end,
            "caret": geometry.map(|g| rect(&g.caret)),
            "rects": geometry.map_or_else(Vec::new, |g| g.selection.iter().map(rect).collect()),
        });
        // An editor scrolled out has no layout to say: no line rather than a false first one.
        if let Some(geometry) = geometry {
            payload["line"] = geometry.line[0].into();
            payload["lineCount"] = geometry.line[1].into();
        }
        let payload = payload.to_string();
        if payload != entry.reported_selection {
            entry.reported_selection = payload.clone();
            self.selection_due.push((handle, payload));
        }
    }

    pub fn events_due(&self) -> bool {
        !self.committed.is_empty() || !self.selection_due.is_empty()
    }

    pub fn take_selection_changes(&mut self) -> Vec<(u64, String)> {
        std::mem::take(&mut self.selection_due)
    }

    /// Where keyboard focus arriving in editor `id` leaves the selection: all of it, or the end.
    pub fn place_entry_selection(
        &mut self,
        id: &str,
        select_all: bool,
        renderer: &mut Renderer,
    ) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(id) else {
            return Ok(());
        };
        if std::mem::take(&mut entry.chose_selection) {
            return Ok(());
        }
        let end = entry.editor.snapshot().text.encode_utf16().count() as u32;
        let anchor = if select_all { 0 } else { end };
        renderer.edit_text(&mut entry.editor, &[Edit::Selection { anchor, focus: end }])?;
        Ok(())
    }

    /// Apply bounds and step to the editor's value, queueing the change as input.
    pub fn commit(&mut self, id: &str, renderer: &mut Renderer) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(id) else {
            return Ok(());
        };
        let snapshot = entry.editor.snapshot();
        let Some(value) = entry.rules.commit(&snapshot.text) else {
            return Ok(());
        };
        let end = snapshot.text.encode_utf16().count() as u32;
        renderer.edit_text(
            &mut entry.editor,
            &[
                Edit::FinishComposition,
                Edit::Selection {
                    anchor: 0,
                    focus: end,
                },
                Edit::Replace {
                    text: value.clone(),
                    cursor: 1,
                    composing: false,
                },
            ],
        )?;
        if let Some(handle) = entry.on_input {
            self.committed.push((handle, value));
        }
        Ok(())
    }

    pub fn take_committed(&mut self) -> Vec<(u64, String)> {
        std::mem::take(&mut self.committed)
    }

    pub fn blur(&mut self, renderer: &mut Renderer) -> Result<(), String> {
        if let Some(id) = self.focused.take() {
            if self.entries.get(&id).is_some_and(|entry| entry.enabled) {
                self.commit(&id, renderer)?;
            }
            if let Some(entry) = self.entries.get_mut(&id) {
                // A composition still open is finished and reaches Logic before the value settles.
                let change = renderer.edit_text(&mut entry.editor, &[Edit::Blur])?;
                if entry.enabled
                    && entry.reports_composition()
                    && let (Some(value), Some(handle)) = (change.input, entry.on_input)
                {
                    self.committed.push((handle, value));
                }
            }
            self.advance()?;
        }
        Ok(())
    }

    /// The enabled, visible editor before or after `id` in reading order, when its
    /// `enterKeyHint` is `previous` or `next`.
    pub fn adjacent(&self, id: &str) -> Option<String> {
        let entry = self.entries.get(id)?;
        let forward = match entry.enter_key_hint.as_deref() {
            Some("next") => true,
            Some("previous") => false,
            _ => return None,
        };
        let candidates = self
            .entries
            .iter()
            .filter(|(other, e)| *other != id && e.enabled && e.visible);
        if forward {
            candidates
                .filter(|(_, e)| e.order > entry.order)
                .min_by_key(|(_, e)| e.order)
        } else {
            candidates
                .filter(|(_, e)| e.order < entry.order)
                .max_by_key(|(_, e)| e.order)
        }
        .map(|(other, _)| other.clone())
    }

    /// The picker request for editor `id`, with its current value, when it is a date or time editor.
    pub fn picker_request(&self, id: &str) -> Option<serde_json::Value> {
        let entry = self.entries.get(id)?;
        let mut spec = entry.rules.picker_spec()?;
        spec["identity"] = id.into();
        spec["value"] = entry.editor.snapshot().text.into();
        Some(spec)
    }

    pub(crate) fn keeps_focus(&self, records: &[Record], id: &str) -> bool {
        let mut kept = false;
        for record in records {
            if !matches!(record.tag, tag::INPUT | tag::TEXTAREA)
                || record.number(field::ENABLED) == Some(0.0)
            {
                continue;
            }
            if record.identity == id {
                kept = true;
            } else if let Some(request) = record.number(field::FOCUS_REQUEST)
                && request as u64
                    > self
                        .entries
                        .get(&*record.identity)
                        .map_or(0, |entry| entry.focus_request)
            {
                return false;
            }
        }
        kept
    }

    pub(crate) fn connection(&self) -> Option<(&str, u64, bool)> {
        let id = self.focused()?;
        let entry = self.entries.get(id)?;
        (!entry.rules.picker()).then_some((id, self.token, entry.secure_connection))
    }

    pub fn valid(&self, id: &str, token: u64) -> bool {
        token != 0 && token == self.token && self.focused.as_deref() == Some(id)
    }
    pub fn reply(&self, id: &str, needs_view_render: bool) -> InputReply {
        InputReply {
            token: self.token,
            state: self.entries[id].state(),
            needs_view_render,
            moved_to: None,
            hide_on_submit: false,
        }
    }
    /// Editor `id`'s selection as UTF-16 offsets, start first.
    pub(crate) fn selection(&self, id: &str) -> Option<[u32; 2]> {
        Some(ordered(self.entries.get(id)?.editor.snapshot().selection))
    }

    pub(crate) fn between_compositions(&self, id: &str, before: &Self) -> Option<&str> {
        self.entries
            .get(id)
            .filter(|entry| entry.reports_composition())?
            .editor
            .between_compositions(&before.entries.get(id)?.editor)
    }

    pub(crate) fn preedit_changed(&self, id: &str) -> bool {
        self.entries
            .get(id)
            .is_some_and(|entry| entry.reports_composition() && entry.editor.preedit_changed())
    }

    pub(crate) fn composition(&self, id: &str) -> Option<&str> {
        self.entries.get(id)?.editor.composition()
    }

    pub(crate) fn composing(&self, id: &str) -> bool {
        self.composition(id).is_some()
    }

    /// What a paste into editor `id` needs: its `onPaste` handle, whether it keeps line
    /// breaks, whether it is secure, and the UTF-16 range the paste replaces.
    pub(crate) fn paste_target(&self, id: &str) -> Option<(Option<u64>, bool, bool, [u32; 2])> {
        let entry = self.entries.get(id)?;
        let selection = ordered(entry.editor.snapshot().selection);
        Some((entry.on_paste, entry.multiline, entry.secure, selection))
    }

    /// What a copy or `cut` in editor `id` finds: its handler, the selected text and where it is.
    /// `None` when there is nothing to do, or nothing that may leave the editor.
    pub(crate) fn copied(&self, id: &str, cut: bool) -> Option<(Option<u64>, String, [u32; 2])> {
        let entry = self.entries.get(id).filter(|entry| !entry.secure)?;
        let range = ordered(entry.editor.snapshot().selection);
        let text = self.text_between(id, range)?;
        let handler = entry.on_copy[usize::from(cut)];
        (handler.is_some() || !text.is_empty()).then_some((handler, text, range))
    }

    /// The text of editor `id` between two UTF-16 offsets.
    pub(crate) fn text_between(&self, id: &str, [start, end]: [u32; 2]) -> Option<String> {
        let units: Vec<u16> = self.entries.get(id)?.editor.text().encode_utf16().collect();
        String::from_utf16(units.get(start as usize..end as usize)?).ok()
    }

    /// The handler editor `id` has for an undo, a redo or a select all; `None` while a composition
    /// is what an undo takes back; a select all has ended it.
    pub(crate) fn command_handler(&self, id: &str, command: &Edit) -> Option<u64> {
        let entry = self.entries.get(id)?;
        match command.history() {
            Some(redo) => {
                entry.on_history[usize::from(redo)].filter(|_| !entry.editor.preedit_changed())
            }
            None if matches!(command, Edit::SelectAll) => entry.on_select_all,
            None => None,
        }
    }

    pub fn handler(&self, id: &str, submit: bool) -> Option<u64> {
        self.entries
            .get(id)
            .and_then(|e| if submit { e.on_submit } else { e.on_input })
    }
    pub fn edit(
        &mut self,
        id: &str,
        edits: &[Edit],
        renderer: &mut Renderer,
    ) -> Result<Option<String>, String> {
        use crate::text::input::Error;
        match self.try_edit(id, edits, renderer) {
            // The reply carries the text as it is, which puts the platform right again.
            Err(error)
                if [Error::InvalidOffset, Error::TooLong]
                    .map(Error::message)
                    .contains(&error) =>
            {
                log::error!(target: "lingxia_view", "editor {id} left out what was sent: {error}");
                Ok(None)
            }
            applied => applied,
        }
    }

    fn try_edit(
        &mut self,
        id: &str,
        edits: &[Edit],
        renderer: &mut Renderer,
    ) -> Result<Option<String>, String> {
        if edits.iter().any(|e| {
            matches!(
                e,
                Edit::Focus | Edit::Blur | Edit::Value(_) | Edit::PageValue { .. }
            )
        }) {
            return Err("VIEW_INPUT: host edit cannot change control state".into());
        }
        // Edits go one at a time below when rules trim them, so the batch limit is checked here.
        if edits.len() > MAX_BATCH_EDITS {
            return Err(format!(
                "VIEW_INPUT: {:?}",
                crate::text::input::Error::TooManyEdits
            ));
        }
        let entry = self
            .entries
            .get_mut(id)
            .ok_or("VIEW_INPUT: missing editor")?;
        entry.scrolled = false;
        let before = entry.editor.clone();
        if self.host_behind {
            std::sync::Arc::make_mut(&mut entry.editor).set_host_behind(true);
        } else if entry.editor.has_host() {
            std::sync::Arc::make_mut(&mut entry.editor).forget_host();
        }
        let applied = Self::apply(entry, edits, renderer)
            .map(|input| input.filter(|text| entry.reports_composition() || text != before.text()));
        let applied = applied.and_then(|input| self.check_budget().map(|()| input));
        if let Some(entry) = self.entries.get_mut(id) {
            if applied.is_err() {
                entry.editor = before;
            } else if self.host_behind {
                std::sync::Arc::make_mut(&mut entry.editor).set_host_behind(false);
            }
        }
        applied
    }

    /// The page answered editor `id`'s input, which `before` had not seen: see
    /// [`Editor::answered`].
    pub(crate) fn answered(
        &mut self,
        id: &str,
        before: &Self,
        left: Option<String>,
        renderer: &mut Renderer,
    ) {
        let (Some(entry), Some(old)) = (self.entries.get_mut(id), before.entries.get(id)) else {
            return;
        };
        // An unchanged number gets no final call, so its first answer still applies.
        let left = if left.is_none()
            && !entry.reports_composition()
            && entry.editor.text() == old.editor.text()
        {
            old.editor.deferred_answer().map(str::to_owned)
        } else {
            left
        };
        if let Some(next) = renderer.answered_text(&entry.editor, &old.editor, left) {
            self.text_changes += u64::from(next.text() != entry.editor.text());
            entry.editor = std::sync::Arc::new(next);
        }
    }

    /// Replace editor `id`'s text as typing would and answer the input to report. The focus stays
    /// where it is: a field without it settles as a blur leaves it. `None` when it is gone,
    /// disabled, or holds `text` already.
    pub fn fill(
        &mut self,
        id: &str,
        text: String,
        renderer: &mut Renderer,
    ) -> Result<Option<String>, String> {
        let Some(entry) = self.entries.get_mut(id).filter(|entry| entry.enabled) else {
            return Ok(None);
        };
        let edits = [
            Edit::FinishComposition,
            Edit::SelectAll,
            Edit::Replace {
                text,
                cursor: 1,
                composing: false,
            },
        ];
        if self.focused.as_deref() == Some(id) {
            return self.try_edit(id, &edits, renderer);
        }
        let before = entry.editor.clone();
        // An editor takes edits only while it is focused; the page's focus does not move.
        renderer.edit_text(&mut entry.editor, &[Edit::Focus])?;
        let filled = self.try_edit(id, &edits, renderer).and_then(|input| {
            self.commit(id, renderer)?;
            Ok(input)
        });
        if let Some(entry) = self.entries.get_mut(id) {
            match &filled {
                Ok(_) => {
                    renderer.edit_text(&mut entry.editor, &[Edit::Blur])?;
                }
                Err(_) => entry.editor = before,
            }
        }
        filled
    }

    /// `edits` on `entry`'s editor, trimmed by its rules; the caller restores it on failure.
    fn apply(
        entry: &mut Entry,
        edits: &[Edit],
        renderer: &mut Renderer,
    ) -> Result<Option<String>, String> {
        let numeric = matches!(entry.rules.keyboard.as_str(), "number" | "decimal");
        if entry.rules.max_length.is_none() && !numeric {
            let input = renderer.edit_text(&mut entry.editor, edits)?.input;
            return Self::accepted(entry).map(|()| input);
        }
        let mut input = None;
        for edit in edits {
            // maxLength and a numeric keyboard trim what an edit inserts; neither
            // removes existing text.
            let edit = match edit {
                Edit::Replace {
                    text,
                    cursor,
                    composing,
                } => {
                    let before = entry.editor.snapshot();
                    let kept = entry.rules.filter(&before, text);
                    // A rejected character over a selection leaves the selection as it was.
                    if kept.is_empty() && !text.is_empty() && before.composition.is_none() {
                        continue;
                    }
                    Edit::Replace {
                        text: entry.rules.fit(&before, &kept),
                        cursor: *cursor,
                        composing: *composing,
                    }
                }
                edit => edit.clone(),
            };
            let change = renderer.edit_text(&mut entry.editor, std::slice::from_ref(&edit))?;
            input = change.input.or(input);
        }
        Self::accepted(entry).map(|()| input)
    }

    fn accepted(entry: &Entry) -> Result<(), String> {
        if entry.rules.accepts(&entry.editor.snapshot().text) {
            Ok(())
        } else {
            Err(format!(
                "VIEW_INPUT: {} inputs take an ISO value",
                entry.rules.keyboard
            ))
        }
    }
    fn check_budget(&self) -> Result<(), String> {
        if self
            .entries
            .values()
            .map(|e| e.editor.byte_len())
            .sum::<usize>()
            > MAX_EDITOR_BYTES
        {
            Err("VIEW_INPUT: editor text budget exceeded".into())
        } else {
            Ok(())
        }
    }
}

/// Each run's shorthand group as the first and last run it spans, read in Logic's value, so
/// it follows the runs as they are carried through typing.
fn group_members(records: &[Record], members: &[usize]) -> Vec<Option<[usize; 2]>> {
    let mut at = 0;
    let bounds: Vec<[u64; 2]> = members
        .iter()
        .map(|member| {
            let start = at;
            at += records[*member].text.encode_utf16().count() as u64;
            [start, at]
        })
        .collect();
    members
        .iter()
        .enumerate()
        .map(|(own, member)| {
            let group = records[*member].fields.get(field::SHORTHAND)?.as_array()?;
            let [start, end] = [group.first()?.as_u64()?, group.get(1)?.as_u64()?];
            let first = bounds[..=own]
                .iter()
                .position(|b| b[0] >= start)
                .unwrap_or(own);
            let last = bounds[own..]
                .iter()
                .rposition(|b| b[1] <= end)
                .map_or(own, |i| own + i);
            Some([first, last])
        })
        .collect()
}

/// Writes each shorthand run's group in the drawn text, a third element where the selection
/// touches it: the paragraph leaves out the rest.
fn mark_revealed(
    records: &mut [Record],
    members: &[usize],
    texts: &[String],
    groups: &[Option<[usize; 2]>],
    selection: Option<[u32; 2]>,
) {
    let mut at = 0;
    let bounds: Vec<[u32; 2]> = texts
        .iter()
        .map(|text| {
            let start = at;
            at += text.encode_utf16().count() as u32;
            [start, at]
        })
        .collect();
    for (member, group) in members.iter().zip(groups) {
        let Some([first, last]) = *group else {
            continue;
        };
        let range = [bounds[first][0], bounds[last][1]];
        let mut value = vec![range[0], range[1]];
        if crate::text::editing::touches(range, selection) {
            value.push(1);
        }
        let value = serde_json::json!(value);
        if records[*member].fields.get(field::SHORTHAND) != Some(&value) {
            records[*member].fields.set(field::SHORTHAND, value);
        }
    }
}

/// Runs that do not spell their editor's value draw plain; the runtime never sends them.
fn warn_unspelled() {
    static WARNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !WARNED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        log::warn!(target: "lingxia_view", "VIEW_INPUT: an editor's runs do not spell its value; drawn plain");
    }
}

/// Moves `runs`, which spell `old`, through the one change that makes `new`: runs before and
/// after it keep their text, a deletion shortens each run it crosses, and the inserted text goes
/// into the run that holds it; at a boundary the run before it unless that is shorthand, then
/// the run after it unless that is shorthand, else the run before.
fn carry_runs(runs: &mut [String], shorthand: &[bool], old: &str, new: &str) {
    let (prefix, suffix) = crate::text::input::common_ends(old, new);
    let (start, end) = (prefix, old.len() - suffix);
    let inserted = &new[prefix..new.len() - suffix];
    let mut at = 0;
    let bounds: Vec<(usize, usize)> = runs
        .iter()
        .map(|run| {
            let range = (at, at + run.len());
            at += run.len();
            range
        })
        .collect();
    let plain = |i: &usize| !shorthand.get(*i).copied().unwrap_or(false);
    let before = bounds.iter().rposition(|&(a, b)| a < b && b == start);
    let after = bounds.iter().position(|&(a, b)| a < b && a == end);
    let target = bounds
        .iter()
        .position(|&(a, b)| a < start && start < b)
        .or(before.filter(plain))
        .or(after.filter(plain).filter(|_| start == end))
        .or(before)
        .or_else(|| bounds.iter().position(|&(_, b)| b > end))
        .or(bounds.len().checked_sub(1));
    for (index, (run, &(a, b))) in runs.iter_mut().zip(&bounds).enumerate() {
        let clamp = |x: usize| x.clamp(a, b);
        let mut next = old[a..clamp(start)].to_owned();
        if Some(index) == target {
            next.push_str(inserted);
        }
        next.push_str(&old[clamp(end)..b]);
        *run = next;
    }
}

fn ordered([anchor, focus]: [u32; 2]) -> [u32; 2] {
    [anchor.min(focus), anchor.max(focus)]
}

/// Selects a requested UTF-16 range, each end moved back to a character boundary: the page
/// checked it against its value, which typing may since have changed.
fn select(
    editor: &mut std::sync::Arc<Editor>,
    [start, end]: [u32; 2],
    renderer: &mut Renderer,
) -> Result<(), String> {
    let text = editor.snapshot().text;
    let boundary = |at: u32| {
        let mut units = 0;
        for ch in text.chars() {
            let next = units + ch.len_utf16() as u32;
            if next > at {
                break;
            }
            units = next;
        }
        units
    };
    renderer.edit_text(
        editor,
        &[Edit::Selection {
            anchor: boundary(start),
            focus: boundary(end),
        }],
    )?;
    Ok(())
}

/// Merge a node's paint-only state delta (focus, pressed or hover) into its record.
/// `focus-within:`/`has-focus:`: the focused node and each of its ancestors take their style.
pub(crate) fn apply_focus_within(records: &mut [Record], identity: &str) -> Result<(), String> {
    use crate::protocol::state;
    if !records
        .iter()
        .any(|record| record.has_state(state::FOCUS_WITHIN))
    {
        return Ok(());
    }
    let ids = identities(records);
    let mut at = ids.iter().position(|id| id == identity);
    while let Some(index) = at {
        let record = &mut records[index];
        record.fields.apply_state(state::FOCUS_WITHIN);
        at = record.parent;
    }
    Ok(())
}

/// `group-active:`: the pressed control's descendants take their group-pressed paint, except a
/// top-layer box written inside it (a hint), which sits outside the control.
pub(crate) fn apply_group_pressed(records: &mut [Record], identity: &str) -> Result<(), String> {
    use crate::protocol::state;
    if !records
        .iter()
        .any(|record| record.has_state(state::GROUP_PRESSED))
    {
        return Ok(());
    }
    let ids = identities(records);
    let Some(target) = ids.iter().position(|id| id == identity) else {
        return Ok(());
    };
    let mut inside = vec![false; records.len()];
    for index in target + 1..records.len() {
        inside[index] = records[index]
            .number(crate::protocol::field::TOP_LAYER)
            .is_none()
            && records[index]
                .parent
                .is_some_and(|parent| parent == target || inside[parent]);
        if !inside[index] {
            continue;
        }
        records[index].fields.apply_state(state::GROUP_PRESSED);
    }
    Ok(())
}

/// `checked:` and `has-checked:`: laid over the base before pressed, hover and focus styles,
/// which the runtime keeps from overlapping them. A control reads checked from its bound value
/// or its own; a mixed checkbox is not `checked:`, though it counts for an ancestor's
/// `has-checked:` as CSS `:checked` does.
pub(crate) fn apply_checked_styles(records: &mut [Record]) -> Result<(), String> {
    use crate::protocol::state;
    const CHECKED_MASK: u32 = (1 << state::CHECKED) | (1 << state::HAS_CHECKED);
    if !records
        .iter()
        .any(|record| record.has_any_state(CHECKED_MASK))
    {
        return Ok(());
    }
    let checked: Vec<bool> = records
        .iter()
        .map(|record| record.number(field::CHECKED) == Some(1.0))
        .collect();
    let mut holds = vec![false; records.len()];
    for index in (0..records.len()).rev() {
        if let Some(parent) = records[index].parent.filter(|parent| *parent < index) {
            holds[parent] |= checked[index] || holds[index];
        }
    }
    for (index, record) in records.iter_mut().enumerate() {
        let mixed = record.number(field::MIXED) == Some(1.0);
        if checked[index] && !mixed {
            record.fields.apply_state(state::CHECKED);
        }
        if holds[index] {
            record.fields.apply_state(state::HAS_CHECKED);
        }
    }
    Ok(())
}

const SIDE_STYLES: [usize; 4] = [
    crate::protocol::state::SIDE_TOP,
    crate::protocol::state::SIDE_BOTTOM,
    crate::protocol::state::SIDE_START,
    crate::protocol::state::SIDE_END,
];
const SIDE_MASK: u32 = (1 << crate::protocol::state::SIDE_TOP)
    | (1 << crate::protocol::state::SIDE_BOTTOM)
    | (1 << crate::protocol::state::SIDE_START)
    | (1 << crate::protocol::state::SIDE_END);

/// Whether any record styles itself by the side its popover ended on.
pub(crate) fn has_side_styles(records: &[Record]) -> bool {
    records.iter().any(|record| record.has_any_state(SIDE_MASK))
}

/// Merges each `side-*:` style whose popover sits on that side of its anchor: the side it
/// was authored on, or the one `flipped` names after the last placement moved it. An
/// element outside a popover has no side.
pub(crate) fn apply_side_styles(
    records: &mut [Record],
    flipped: &HashMap<String, crate::scene::anchor::LogicalSide>,
    rtl: bool,
) -> Result<(), String> {
    use crate::scene::anchor::{Area, LogicalSide};
    if !has_side_styles(records) {
        return Ok(());
    }
    let ids = crate::protocol::identities(records);
    let directions = crate::layout::style::directions(records, rtl);
    let mut sides: Vec<Option<LogicalSide>> = Vec::with_capacity(records.len());
    for (index, record) in records.iter().enumerate() {
        let own = record.string(field::ANCHOR_TO).map(|_| {
            flipped.get(&*ids[index]).copied().unwrap_or_else(|| {
                let area = Area::parse(record.string(field::ANCHOR_AREA), directions[index]);
                area.logical(area.side)
            })
        });
        sides.push(own.or_else(|| record.parent.and_then(|parent| sides[parent])));
    }
    for (record, side) in records.iter_mut().zip(sides) {
        let Some(side) = side else { continue };
        record.fields.apply_state(SIDE_STYLES[side as usize]);
    }
    Ok(())
}

pub(crate) fn apply_state_style(
    records: &mut [Record],
    identity: &str,
    state_id: usize,
) -> Result<(), String> {
    if !records.iter().any(|record| record.has_state(state_id)) {
        return Ok(());
    }
    let ids = identities(records);
    let Some(target) = ids.iter().position(|id| id == identity) else {
        return Ok(());
    };
    // Pressing one piece of a styled link presses all of it.
    let leader = crate::scene::build::link_leader(records, target);
    let group: Vec<usize> = (leader..records.len())
        .take_while(|i| *i == target || crate::scene::build::link_leader(records, *i) == leader)
        .collect();
    for (index, record) in records.iter_mut().enumerate() {
        if group.contains(&index) {
            record.fields.apply_state(state_id);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editors(count: usize, max_length: Option<u32>) -> (Inputs, Vec<String>, Renderer) {
        let mut records = vec![Record {
            tag: tag::VIEW,
            parent: None,
            key: "".into(),
            test_id: "".into(),
            text: "".into(),
            fields: Vec::new().into(),
            refused: Vec::new(),
            identity: Default::default(),
        }];
        for _ in 0..count {
            let fields = max_length
                .map(|n| vec![(field::MAX_LENGTH, serde_json::json!(n))])
                .unwrap_or_default();
            records.push(Record {
                tag: tag::INPUT,
                parent: Some(0),
                key: "".into(),
                test_id: "".into(),
                text: "".into(),
                fields: fields.into(),
                refused: Vec::new(),
                identity: Default::default(),
            });
        }
        let mut renderer = Renderer::default();
        let mut inputs = Inputs::default();
        inputs.reconcile(&records, &mut renderer).unwrap();
        let ids: Vec<String> = identities(&records)
            .into_iter()
            .skip(1)
            .map(|id| id.to_string())
            .collect();
        for id in &ids {
            inputs.entries.get_mut(id).unwrap().sized = true;
        }
        (inputs, ids, renderer)
    }

    fn replace(text: &str) -> Edit {
        Edit::Replace {
            text: text.into(),
            cursor: 1,
            composing: false,
        }
    }

    fn text(inputs: &Inputs, id: &str) -> String {
        inputs.entries[id].editor.snapshot().text
    }

    #[test]
    fn a_fill_leaves_the_focus_and_its_token_where_they_are() {
        let (mut inputs, ids, mut renderer) = editors(3, None);
        inputs.focus(&ids[1], &mut renderer).unwrap();
        let token = inputs.reply(&ids[1], false).token;
        for (id, value) in ids.iter().zip(["ada", "secret", "123456"]) {
            assert_eq!(
                inputs.fill(id, value.into(), &mut renderer).unwrap(),
                Some(value.to_owned())
            );
            assert!(inputs.valid(&ids[1], token));
        }
        assert_eq!(text(&inputs, &ids[1]), "secret");
        assert!(
            !inputs.entries[&ids[0]].editor.snapshot().focused,
            "a filled field is not left editing"
        );
        assert_eq!(
            inputs.fill("gone", "text".into(), &mut renderer).unwrap(),
            None
        );
    }

    #[test]
    fn a_trimmed_batch_that_fails_midway_leaves_the_editor_as_it_was() {
        let (mut inputs, ids, mut renderer) = editors(1, Some(10));
        inputs.focus(&ids[0], &mut renderer).unwrap();
        let edits = [
            replace("ab"),
            Edit::Selection {
                anchor: 99,
                focus: 99,
            },
        ];
        let edited = inputs.edit(&ids[0], &edits, &mut renderer);
        assert!(edited.unwrap().is_none());
        assert_eq!(text(&inputs, &ids[0]), "");
    }

    #[test]
    fn a_trimmed_batch_keeps_the_batch_limit() {
        let (mut inputs, ids, mut renderer) = editors(1, Some(10));
        inputs.focus(&ids[0], &mut renderer).unwrap();
        let mut edits = vec![replace("a")];
        edits.extend((0..MAX_BATCH_EDITS).map(|_| Edit::Selection {
            anchor: 0,
            focus: 0,
        }));
        assert!(inputs.edit(&ids[0], &edits, &mut renderer).is_err());
        assert_eq!(text(&inputs, &ids[0]), "");
    }

    #[test]
    fn an_edit_over_the_text_budget_is_undone() {
        let (mut inputs, ids, mut renderer) = editors(32, None);
        let chunk = "x".repeat(crate::text::input::MAX_TEXT_BYTES);
        let mut refused = None;
        for id in &ids {
            inputs.focus(id, &mut renderer).unwrap();
            if let Err(error) = inputs.edit(id, &[replace(&chunk)], &mut renderer) {
                assert!(error.contains("budget"), "{error}");
                refused = Some(id);
                break;
            }
        }
        let refused = refused.expect("the budget refuses an edit");
        assert_eq!(text(&inputs, refused), "");
        assert!(inputs.check_budget().is_ok());
    }

    /// A textarea holding `value` styled by `runs`, focused with the caret at `caret`.
    fn styled(value: &str, runs: &[&str], caret: u32) -> (Inputs, Vec<Record>, String, Renderer) {
        let runs: Vec<_> = runs.iter().map(|run| (*run, None)).collect();
        marked(value, &runs, caret)
    }

    /// As `styled`, each run with its shorthand group if it has one.
    fn marked(
        value: &str,
        runs: &[(&str, Option<[u32; 2]>)],
        caret: u32,
    ) -> (Inputs, Vec<Record>, String, Renderer) {
        let record = |tag, parent, text: &str, fields: Vec<(usize, serde_json::Value)>| Record {
            tag,
            parent,
            key: "".into(),
            test_id: "".into(),
            text: text.into(),
            fields: fields.into(),
            refused: Vec::new(),
            identity: Default::default(),
        };
        let mut records = vec![
            record(tag::VIEW, None, "", Vec::new()),
            record(
                tag::TEXTAREA,
                Some(0),
                "",
                vec![(field::INPUT_VALUE, serde_json::json!(value))],
            ),
        ];
        records.extend(runs.iter().map(|(run, group)| {
            let fields = group
                .map(|group| vec![(field::SHORTHAND, serde_json::json!(group))])
                .unwrap_or_default();
            record(tag::SPAN, Some(1), run, fields)
        }));
        let mut renderer = Renderer::default();
        let mut inputs = Inputs::default();
        inputs.reconcile(&records, &mut renderer).unwrap();
        let id = identities(&records)[1].to_string();
        inputs.entries.get_mut(&id).unwrap().sized = true;
        inputs.focus(&id, &mut renderer).unwrap();
        let at = Edit::Selection {
            anchor: caret,
            focus: caret,
        };
        inputs.edit(&id, &[at], &mut renderer).unwrap();
        (inputs, records, id, renderer)
    }

    /// The run texts drawn this frame, Logic's runs carried to the editor's text.
    fn drawn(inputs: &Inputs, records: &[Record]) -> Vec<String> {
        let mut shown = records.to_vec();
        inputs.apply_values(&mut shown);
        shown[2..].iter().map(|r| r.text.to_string()).collect()
    }

    fn composing(text: &str) -> Edit {
        Edit::Replace {
            text: text.into(),
            cursor: 1,
            composing: true,
        }
    }

    #[test]
    fn typing_carries_the_runs_until_logic_sends_its_own() {
        let runs = ["a ", "bold", " c"];
        let typed = |caret: u32, text: &str| {
            let (mut inputs, records, id, mut renderer) = styled("a bold c", &runs, caret);
            inputs.edit(&id, &[replace(text)], &mut renderer).unwrap();
            drawn(&inputs, &records)
        };
        // Inside a run it grows that run.
        assert_eq!(typed(4, "X"), ["a ", "boXld", " c"]);
        // At a boundary it joins the run before; at the start, the first run.
        assert_eq!(typed(2, "X"), ["a X", "bold", " c"]);
        assert_eq!(typed(6, "X"), ["a ", "boldX", " c"]);
        assert_eq!(typed(0, "X"), ["Xa ", "bold", " c"]);
        assert_eq!(typed(8, "X"), ["a ", "bold", " cX"]);
        // Deleting across runs shortens each; an emptied one stays, empty.
        let (mut inputs, records, id, mut renderer) = styled("a bold c", &runs, 1);
        let select = Edit::Selection {
            anchor: 1,
            focus: 7,
        };
        inputs
            .edit(&id, std::slice::from_ref(&select), &mut renderer)
            .unwrap();
        inputs.edit(&id, &[replace("")], &mut renderer).unwrap();
        assert_eq!(drawn(&inputs, &records), ["a", "", "c"]);
        // Typing over a selection that ends in the next run.
        let (mut inputs, records, id, mut renderer) = styled("a bold c", &runs, 3);
        let over = Edit::Selection {
            anchor: 3,
            focus: 7,
        };
        inputs.edit(&id, &[over], &mut renderer).unwrap();
        inputs.edit(&id, &[replace("Z")], &mut renderer).unwrap();
        assert_eq!(drawn(&inputs, &records), ["a ", "bZ", "c"]);
        // Two keystrokes in two places before Logic hears either: each step carries apart.
        let (mut inputs, records, id, mut renderer) = styled("a bold c", &runs, 1);
        inputs.edit(&id, &[replace("X")], &mut renderer).unwrap();
        let end = Edit::Selection {
            anchor: 9,
            focus: 9,
        };
        inputs.edit(&id, &[end], &mut renderer).unwrap();
        inputs.edit(&id, &[replace("Y")], &mut renderer).unwrap();
        assert_eq!(drawn(&inputs, &records), ["aX ", "bold", " cY"]);
        // Logic's runs for the new text replace the carried ones as they are.
        let mut caught = records.clone();
        caught[1]
            .fields
            .set(field::INPUT_VALUE, serde_json::json!("aX bold cY"));
        for (record, run) in caught[2..].iter_mut().zip(["aX", " bold", " cY"]) {
            record.text = run.into();
        }
        inputs.reconcile(&caught, &mut renderer).unwrap();
        assert_eq!(drawn(&inputs, &caught), ["aX", " bold", " cY"]);
    }

    /// Each run's text and its group as drawn, `+` where the selection shows it.
    fn groups(inputs: &Inputs, records: &[Record]) -> Vec<String> {
        let mut shown = records.to_vec();
        inputs.apply_values(&mut shown);
        shown[2..]
            .iter()
            .map(
                |r| match r.fields.get(field::SHORTHAND).and_then(|v| v.as_array()) {
                    Some(g) => format!(
                        "{}{:?}{}",
                        r.text,
                        [g[0].as_u64().unwrap(), g[1].as_u64().unwrap()],
                        if g.len() == 3 { "+" } else { "" }
                    ),
                    None => r.text.to_string(),
                },
            )
            .collect()
    }

    #[test]
    fn typing_at_a_boundary_keeps_out_of_shorthand_and_groups_follow_the_runs() {
        // "a **b** c": the group is the bold span, 2..7.
        let runs = [
            ("a ", None),
            ("**", Some([2, 7])),
            ("b", None),
            ("**", Some([2, 7])),
            (" c", None),
        ];
        let typed = |caret: u32, text: &str| {
            let (mut inputs, records, id, mut renderer) = marked("a **b** c", &runs, caret);
            inputs.edit(&id, &[replace(text)], &mut renderer).unwrap();
            groups(&inputs, &records)
        };
        // plain/shorthand: the plain run before takes it; the group shows at its edge.
        assert_eq!(typed(2, "X"), ["a X", "**[3, 8]+", "b", "**[3, 8]+", " c"]);
        // shorthand/plain inside the group: the bold text after the opener.
        assert_eq!(typed(4, "X"), ["a ", "**[2, 8]+", "Xb", "**[2, 8]+", " c"]);
        // plain/shorthand at the closer: the bold text before it.
        assert_eq!(typed(5, "X"), ["a ", "**[2, 8]+", "bX", "**[2, 8]+", " c"]);
        // shorthand/plain past the closer: the plain run after, and the caret leaves the group.
        assert_eq!(typed(7, "X"), ["a ", "**[2, 7]", "b", "**[2, 7]", "X c"]);
        // Away from the group it hides; a deletion across it shortens each run and the group.
        let (mut inputs, records, id, mut renderer) = marked("a **b** c", &runs, 9);
        assert_eq!(groups(&inputs, &records)[1], "**[2, 7]");
        let select = Edit::Selection {
            anchor: 1,
            focus: 3,
        };
        inputs
            .edit(&id, &[select, replace("")], &mut renderer)
            .unwrap();
        assert_eq!(
            groups(&inputs, &records),
            ["a", "*[1, 5]+", "b", "**[1, 5]+", " c"]
        );
        // Blurred, every group hides.
        inputs.blur(&mut renderer).unwrap();
        assert!(
            groups(&inputs, &records)
                .iter()
                .all(|run| !run.ends_with('+'))
        );
    }

    #[test]
    fn a_composition_inside_a_bold_run_is_drawn_in_it() {
        let (mut inputs, records, id, mut renderer) = styled("a bold c", &["a ", "bold", " c"], 4);
        inputs.edit(&id, &[composing("n")], &mut renderer).unwrap();
        inputs.edit(&id, &[composing("ni")], &mut renderer).unwrap();
        assert_eq!(drawn(&inputs, &records), ["a ", "bonild", " c"]);
        let commit = Edit::Replace {
            text: "你".into(),
            cursor: 1,
            composing: false,
        };
        inputs.edit(&id, &[commit], &mut renderer).unwrap();
        assert_eq!(drawn(&inputs, &records), ["a ", "bo你ld", " c"]);
        assert_eq!(text(&inputs, &id), "a bo你ld c");
    }

    #[test]
    fn a_batch_that_edits_two_places_draws_plain_until_logic_answers() {
        let (mut inputs, records, id, mut renderer) = styled("a bold c", &["a ", "bold", " c"], 1);
        let edits = [
            replace("X"),
            Edit::Selection {
                anchor: 9,
                focus: 9,
            },
            replace("Y"),
        ];
        inputs.edit(&id, &edits, &mut renderer).unwrap();
        assert_eq!(text(&inputs, &id), "aX bold cY");
        // Runs that no longer spell the text: the paragraph is drawn plain.
        assert_eq!(drawn(&inputs, &records), ["", "", ""]);
    }

    #[test]
    fn clear_drops_the_text_selection_and_queued_reports() {
        let (mut inputs, _, _) = editors(1, None);
        let end = |at| TextEnd {
            identity: "t".into(),
            text: "text".into(),
            at,
        };
        inputs.text_selection = Some(TextSelection {
            anchor: end(0),
            focus: end(2),
        });
        inputs.committed.push((1, "v".into()));
        inputs.selection_due.push((2, "{}".into()));
        inputs.clear();
        assert!(inputs.text_selection.is_none());
        assert!(inputs.take_committed().is_empty());
        assert!(!inputs.events_due());
    }
}
