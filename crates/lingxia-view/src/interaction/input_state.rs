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
pub struct InputReply {
    pub token: u64,
    pub state: Snapshot,
    pub needs_view_render: bool,
    /// `enterKeyHint` next/previous moved focus: token and state belong to this editor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moved_to: Option<String>,
}

#[derive(Clone)]
struct Entry {
    editor: Editor,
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
    /// A `<textarea>`: a paste keeps its line breaks.
    multiline: bool,
    secure: bool,
    scroll_offset: [f32; 2],
    rules: crate::interaction::input_rules::Rules,
}

#[derive(Clone, Default)]
pub(crate) struct Inputs {
    entries: HashMap<String, Entry>,
    focused: Option<String>,
    token: u64,
    /// Values a blur or submit committed (bounds, step), for the session to report as input.
    committed: Vec<(u64, String)>,
    /// The one static-text selection a page may hold; editors never share it.
    pub(crate) text_selection: Option<TextSelection>,
    /// The platform ended editing: a focus the page makes itself (autoFocus,
    /// `focus()`) shows no keyboard until the user focuses an editor again.
    keyboard_held: bool,
    /// `onSelectionChange` calls queued for the session: handle and payload.
    selection_due: Vec<(u64, String)>,
}

/// A static-text selection: byte offsets into the node's display text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TextSelection {
    pub identity: String,
    pub text: String,
    pub anchor: usize,
    pub focus: usize,
}

impl Inputs {
    /// Whether `identity` was on screen in the last decorated frame.
    pub fn visible(&self, identity: &str) -> bool {
        self.entries.get(identity).is_some_and(|e| e.visible)
    }

    pub fn focused(&self) -> Option<&str> {
        self.focused.as_deref()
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
        self.text_selection = None;
        self.committed.clear();
        self.selection_due.clear();
    }
    /// The platform blurred (`true`) or the user focused (`false`) an editor.
    pub fn hold_keyboard(&mut self, held: bool) {
        self.keyboard_held = held;
    }

    fn advance(&mut self) -> Result<(), String> {
        self.token = self
            .token
            .checked_add(1)
            .ok_or("UI_INPUT: exhausted focus tokens")?;
        Ok(())
    }

    pub fn reconcile(&mut self, records: &[Record], renderer: &mut Renderer) -> Result<(), String> {
        let ids = identities(records);
        let wanted: HashSet<_> = records
            .iter()
            .zip(&ids)
            .filter(|(r, _)| matches!(r.tag, tag::INPUT | tag::TEXTAREA | tag::SEARCH))
            .map(|(_, id)| id.clone())
            .collect();
        if wanted.len() > MAX_EDITORS {
            return Err("UI_INPUT: too many editors".into());
        }
        let projected: usize = records
            .iter()
            .zip(&ids)
            .filter(|(r, _)| matches!(r.tag, tag::INPUT | tag::TEXTAREA | tag::SEARCH))
            .map(|(r, id)| {
                let entry = self.entries.get(id);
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
            return Err("UI_INPUT: editor text budget exceeded".into());
        }
        self.entries.retain(|id, _| wanted.contains(id));
        if self.focused.as_ref().is_some_and(|id| !wanted.contains(id)) {
            self.focused = None;
            self.advance()?;
        }
        for (order, (record, id)) in records
            .iter()
            .zip(ids)
            .enumerate()
            .filter(|(_, (r, _))| matches!(r.tag, tag::INPUT | tag::TEXTAREA | tag::SEARCH))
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
                    let [seq, start, end] = v.as_array()?.as_slice() else {
                        return None;
                    };
                    Some((
                        seq.as_u64()?,
                        [start.as_u64()? as u32, end.as_u64()? as u32],
                    ))
                });
            if !self.entries.contains_key(&id) {
                self.entries.insert(
                    id.clone(),
                    Entry {
                        editor: Editor::new(value).map_err(|e| format!("UI_INPUT: {e:?}"))?,
                        enabled: true,
                        visible: false,
                        sized: false,
                        autofocus: record.number(field::AUTO_FOCUS) == Some(1.0),
                        refocus: false,
                        focus_request,
                        repick: false,
                        picker_request,
                        selection_request: selection_request.map_or(0, |(seq, _)| seq),
                        pending_selection: None,
                        chose_selection: false,
                        on_selection_change: None,
                        reported_selection: String::new(),
                        order,
                        enter_key_hint: None,
                        on_input: None,
                        on_submit: None,
                        on_paste: None,
                        multiline: false,
                        secure: false,
                        scroll_offset: [0.0; 2],
                        rules: Default::default(),
                    },
                );
            }
            let entry = self.entries.get_mut(&id).unwrap();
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
            entry.multiline = record.tag == tag::TEXTAREA;
            entry.secure = record.number(field::SECURE) == Some(1.0);
            entry.editor.set_uncontrolled(controlled.is_none());
            if let Some(value) = controlled {
                renderer.edit_text(&mut entry.editor, &[Edit::Value(value.into())])?;
            }
            // After the value: `replaceRange` sends its text and the caret after it together.
            if let Some((seq, range)) = selection_request
                && seq > entry.selection_request
            {
                entry.selection_request = seq;
                entry.pending_selection = Some(range);
            }
            if self.focused.as_deref() == Some(id.as_str())
                && let Some(range) = entry.pending_selection.take()
            {
                select(&mut entry.editor, range, renderer)?;
            }
            if !entry.enabled && self.focused.as_deref() == Some(&id) {
                self.blur(renderer)?;
            }
        }
        self.check_budget()
    }

    pub fn apply_values(&self, records: &mut [Record]) {
        if self.entries.is_empty() {
            return;
        }
        let ids = identities(records);
        for (record, id) in records.iter_mut().zip(ids) {
            if let Some(entry) = self.entries.get(&id) {
                let value = serde_json::Value::String(entry.editor.snapshot().text);
                if let Some((_, old)) = record
                    .fields
                    .iter_mut()
                    .find(|(field, _)| *field == field::INPUT_VALUE)
                {
                    *old = value;
                } else {
                    record.fields.push((field::INPUT_VALUE, value));
                    // A shown form made from no value would cover the user's own text.
                    record
                        .fields
                        .retain(|(field, _)| *field != field::DISPLAY_VALUE);
                }
            }
        }
    }

    pub fn apply_styles(&self, records: &mut [Record]) -> Result<(), String> {
        match self.focused.as_deref() {
            Some(identity) => {
                apply_state_style(records, identity, field::FOCUS_STYLE)?;
                // An editor shows focus however it got it, as CSS `:focus-visible` does.
                apply_state_style(records, identity, field::FOCUS_VISIBLE_STYLE)?;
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
        for node in &display.nodes {
            if let Some(entry) = self.entries.get_mut(&*node.identity) {
                entry.visible = node.visible_bounds[2] > 0.0 && node.visible_bounds[3] > 0.0;
                entry.sized = node.bounds[2] > 0.0 && node.bounds[3] > 0.0;
            }
        }
        // An editor scrolled out of view keeps focus and its keyboard, as on iOS and Android;
        // only leaving the display ends it.
        if self.focused.as_ref().is_some_and(|id| {
            !display
                .nodes
                .iter()
                .any(|node| &*node.identity == id.as_str())
        }) {
            self.blur(renderer)?;
        }
        for node in &display.nodes {
            if let Some(entry) = self.entries.get_mut(&*node.identity)
                && entry.autofocus
                && entry.visible
            {
                entry.autofocus = false;
                if self.focused.is_none() {
                    self.focus(&node.identity, renderer)?;
                }
            }
        }
        let requested = display.nodes.iter().find(|node| {
            self.entries
                .get(&*node.identity)
                .is_some_and(|e| e.refocus && e.visible)
        });
        if let Some(node) = requested {
            let identity = node.identity.clone();
            self.focus(&identity, renderer)?;
        }
        for entry in self.entries.values_mut() {
            entry.refocus &= !entry.visible;
        }
        for node in &mut display.nodes {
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
                let snapshot = entry.editor.snapshot();
                input.scroll_offset = if snapshot.focused {
                    entry.scroll_offset
                } else {
                    [0.0; 2]
                };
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
        for node in &display.nodes {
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

    pub fn needs_layout(&self, display: &DisplayList) -> bool {
        display.nodes.iter().any(|node| {
            node.input.as_ref().is_some_and(|input| {
                self.entries
                    .get(&*node.identity)
                    .is_some_and(|entry| entry.editor.snapshot().text != input.value)
            })
        })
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
        let payload = serde_json::json!({
            "start": start,
            "end": end,
            "caret": geometry.map(|g| rect(&g.caret)),
            "rects": geometry.map_or_else(Vec::new, |g| g.selection.iter().map(rect).collect()),
        })
        .to_string();
        if payload != entry.reported_selection {
            entry.reported_selection = payload.clone();
            self.selection_due.push((handle, payload));
        }
    }

    pub fn selection_due(&self) -> bool {
        !self.selection_due.is_empty()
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
                if let (Some(value), Some(handle)) = (change.input, entry.on_input) {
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

    pub fn valid(&self, id: &str, token: u64) -> bool {
        token != 0 && token == self.token && self.focused.as_deref() == Some(id)
    }
    pub fn reply(&self, id: &str, needs_view_render: bool) -> InputReply {
        InputReply {
            token: self.token,
            state: self.entries[id].editor.snapshot(),
            needs_view_render,
            moved_to: None,
        }
    }
    /// What a paste into editor `id` needs: its `onPaste` handle, whether it keeps line
    /// breaks, whether it is secure, and the UTF-16 range the paste replaces.
    pub(crate) fn paste_target(&self, id: &str) -> Option<(Option<u64>, bool, bool, [u32; 2])> {
        let entry = self.entries.get(id)?;
        let selection = ordered(entry.editor.snapshot().selection);
        Some((entry.on_paste, entry.multiline, entry.secure, selection))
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
        if edits
            .iter()
            .any(|e| matches!(e, Edit::Focus | Edit::Blur | Edit::Value(_)))
        {
            return Err("UI_INPUT: host edit cannot change control state".into());
        }
        // Edits go one at a time below when rules trim them, so the batch limit is checked here.
        if edits.len() > MAX_BATCH_EDITS {
            return Err(format!(
                "UI_INPUT: {:?}",
                crate::text::input::Error::TooManyEdits
            ));
        }
        let entry = self.entries.get_mut(id).ok_or("UI_INPUT: missing editor")?;
        let before = entry.editor.clone();
        let applied = Self::apply(entry, edits, renderer);
        let applied = applied.and_then(|input| self.check_budget().map(|()| input));
        if applied.is_err()
            && let Some(entry) = self.entries.get_mut(id)
        {
            entry.editor = before;
        }
        applied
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
                "UI_INPUT: {} inputs take an ISO value",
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
            Err("UI_INPUT: editor text budget exceeded".into())
        } else {
            Ok(())
        }
    }
}

fn ordered([anchor, focus]: [u32; 2]) -> [u32; 2] {
    [anchor.min(focus), anchor.max(focus)]
}

/// Selects a requested UTF-16 range, each end moved back to a character boundary: the page
/// checked it against its value, which typing may since have changed.
fn select(
    editor: &mut Editor,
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
    if !records
        .iter()
        .any(|record| record.string(field::FOCUS_WITHIN_STYLE).is_some())
    {
        return Ok(());
    }
    let ids = identities(records);
    let mut at = ids.iter().position(|id| id == identity);
    while let Some(index) = at {
        let record = &mut records[index];
        if let Some((_, value)) = record
            .fields
            .iter()
            .find(|(field, _)| *field == field::FOCUS_WITHIN_STYLE)
        {
            for (field, value) in crate::protocol::focus_style(value)? {
                if let Some((_, old)) = record.fields.iter_mut().find(|(id, _)| *id == field) {
                    *old = value;
                } else {
                    record.fields.push((field, value));
                }
            }
        }
        at = record.parent;
    }
    Ok(())
}

/// `group-active:`: the pressed control's descendants take their group-pressed paint.
pub(crate) fn apply_group_pressed(records: &mut [Record], identity: &str) -> Result<(), String> {
    if !records
        .iter()
        .any(|record| record.string(field::GROUP_PRESSED_STYLE).is_some())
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
            .parent
            .is_some_and(|parent| parent == target || inside[parent]);
        if !inside[index] {
            continue;
        }
        let record = &mut records[index];
        if let Some((_, value)) = record
            .fields
            .iter()
            .find(|(field, _)| *field == field::GROUP_PRESSED_STYLE)
        {
            for (field, value) in crate::protocol::focus_style(value)? {
                if let Some((_, old)) = record.fields.iter_mut().find(|(id, _)| *id == field) {
                    *old = value;
                } else {
                    record.fields.push((field, value));
                }
            }
        }
    }
    Ok(())
}

/// `checked:` and `has-checked:`: laid over the base before pressed, hover and focus styles,
/// which the runtime keeps from overlapping them. A control reads checked from its bound value
/// or its own; a mixed checkbox is not `checked:`, though it counts for an ancestor's
/// `has-checked:` as CSS `:checked` does.
pub(crate) fn apply_checked_styles(records: &mut [Record]) -> Result<(), String> {
    let styled = |record: &Record| {
        record
            .fields
            .iter()
            .any(|(field, _)| *field == field::CHECKED_STYLE || *field == field::HAS_CHECKED_STYLE)
    };
    if !records.iter().any(styled) {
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
        for (state, on) in [
            (field::CHECKED_STYLE, checked[index] && !mixed),
            (field::HAS_CHECKED_STYLE, holds[index]),
        ] {
            if !on {
                continue;
            }
            let Some(style) = record
                .fields
                .iter()
                .find(|(field, _)| *field == state)
                .map(|(_, style)| style.clone())
            else {
                continue;
            };
            for (field, value) in crate::protocol::focus_style(&style)? {
                if let Some((_, old)) = record.fields.iter_mut().find(|(id, _)| *id == field) {
                    *old = value;
                } else {
                    record.fields.push((field, value));
                }
            }
        }
    }
    Ok(())
}

const SIDE_STYLES: [usize; 4] = [
    field::SIDE_TOP_STYLE,
    field::SIDE_BOTTOM_STYLE,
    field::SIDE_START_STYLE,
    field::SIDE_END_STYLE,
];

/// Whether any record styles itself by the side its popover ended on.
pub(crate) fn has_side_styles(records: &[Record]) -> bool {
    records
        .iter()
        .any(|record| record.fields.iter().any(|(id, _)| SIDE_STYLES.contains(id)))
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
            flipped.get(&ids[index]).copied().unwrap_or_else(|| {
                let area = Area::parse(record.string(field::ANCHOR_AREA), directions[index]);
                area.logical(area.side)
            })
        });
        sides.push(own.or_else(|| record.parent.and_then(|parent| sides[parent])));
    }
    for (record, side) in records.iter_mut().zip(sides) {
        let Some(side) = side else { continue };
        let state = SIDE_STYLES[side as usize];
        let Some(style) = record
            .fields
            .iter()
            .find(|(field, _)| *field == state)
            .map(|(_, style)| style.clone())
        else {
            continue;
        };
        for (field, value) in crate::protocol::focus_style(&style)? {
            if let Some((_, old)) = record.fields.iter_mut().find(|(id, _)| *id == field) {
                *old = value;
            } else {
                record.fields.push((field, value));
            }
        }
    }
    Ok(())
}

pub(crate) fn apply_state_style(
    records: &mut [Record],
    identity: &str,
    state: usize,
) -> Result<(), String> {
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
        if !group.contains(&index) {
            continue;
        }
        if let Some((_, value)) = record.fields.iter().find(|(field, _)| *field == state) {
            for (field, value) in crate::protocol::focus_style(value)? {
                if let Some((_, old)) = record.fields.iter_mut().find(|(id, _)| *id == field) {
                    *old = value;
                } else {
                    record.fields.push((field, value));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editors(count: usize, max_length: Option<u32>) -> (Inputs, Vec<String>, Renderer) {
        let mut records = vec![Record {
            tag: tag::COLUMN,
            parent: None,
            key: String::new(),
            test_id: String::new(),
            text: String::new(),
            fields: Vec::new().into(),
        }];
        for _ in 0..count {
            let fields = max_length
                .map(|n| vec![(field::MAX_LENGTH, serde_json::json!(n))])
                .unwrap_or_default();
            records.push(Record {
                tag: tag::INPUT,
                parent: Some(0),
                key: String::new(),
                test_id: String::new(),
                text: String::new(),
                fields: fields.into(),
            });
        }
        let mut renderer = Renderer::default();
        let mut inputs = Inputs::default();
        inputs.reconcile(&records, &mut renderer).unwrap();
        let ids: Vec<String> = identities(&records).into_iter().skip(1).collect();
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
        assert!(inputs.edit(&ids[0], &edits, &mut renderer).is_err());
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

    #[test]
    fn clear_drops_the_text_selection_and_queued_reports() {
        let (mut inputs, _, _) = editors(1, None);
        inputs.text_selection = Some(TextSelection {
            identity: "t".into(),
            text: "text".into(),
            anchor: 0,
            focus: 2,
        });
        inputs.committed.push((1, "v".into()));
        inputs.selection_due.push((2, "{}".into()));
        inputs.clear();
        assert!(inputs.text_selection.is_none());
        assert!(inputs.take_committed().is_empty());
        assert!(!inputs.selection_due());
    }
}
