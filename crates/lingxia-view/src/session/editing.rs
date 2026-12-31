use super::*;
use crate::interaction::view::Key;

pub(super) enum EditSource {
    Typing,
    Direct,
    KeyHeard,
}

/// What a paste carries; the page hears each flavour unless the editor or a plain paste refuses it.
pub(crate) struct Paste {
    pub text: String,
    pub html: Option<String>,
    pub plain: bool,
    /// The platform left it out to keep the request in budget.
    pub text_omitted: bool,
    pub html_omitted: bool,
    pub files: Vec<crate::session::files::HostFile>,
    /// The platform could not copy some files.
    pub files_omitted: bool,
}

impl ViewSession {
    /// Ignore input from frames superseded while the event was queued.
    pub fn hit_test_input(
        &self,
        generation: lifecycle::CommitTicket,
        identity: &str,
        point: [f32; 2],
        word: bool,
    ) -> Result<Option<[u32; 2]>, String> {
        self.check_input_active()?;
        if !self.presented_layout_commit(generation)
            || self.input_dirty
            || self.pending_inputs.is_some()
        {
            log::info!(
                target: "lingxia_view",
                "editor hit test {identity} refused: frame current {}, input unsettled {}, pending {}",
                self.presented_layout_commit(generation),
                self.input_dirty,
                self.pending_inputs.is_some()
            );
            return Ok(None);
        }
        Ok(self
            .input_hits
            .as_ref()
            .and_then(|hits| hits.hit(identity, point, word)))
    }

    /// Whether `point` is on the text of editor `identity`, as [`Self::hit_test_input`] sees it.
    pub(crate) fn on_input_text(
        &self,
        generation: lifecycle::CommitTicket,
        identity: &str,
        point: [f32; 2],
    ) -> bool {
        self.presented_layout_commit(generation)
            && self
                .input_hits
                .as_ref()
                .is_some_and(|hits| hits.on_text(identity, point))
    }

    /// Ignore input from frames superseded while the event was queued.
    pub fn drag_hit_test_input(
        &self,
        generation: lifecycle::CommitTicket,
        identity: &str,
        token: u64,
        point: [f32; 2],
        edge: [i8; 2],
    ) -> Result<Option<[u32; 2]>, String> {
        self.check_input_active()?;
        if !self.inputs.valid(identity, token)
            || !self.presented_layout_commit(generation)
            || self.input_dirty
            || self.pending_inputs.is_some()
        {
            return Ok(None);
        }
        Ok(self
            .input_hits
            .as_ref()
            .and_then(|hits| hits.drag_hit(identity, point, edge)))
    }

    pub(super) fn select_editor(
        &mut self,
        commit: lifecycle::CommitTicket,
        identity: &str,
        from: Option<[f32; 2]>,
        to: [f32; 2],
        paragraph: bool,
    ) -> Result<bool, String> {
        use crate::text::input::Edit;
        self.check_input_active()?;
        let Some(hits) = self
            .input_hits
            .as_ref()
            .filter(|_| self.presented_layout_commit(commit))
        else {
            return Ok(false);
        };
        let Some((node, shaped)) = hits.shaped(identity) else {
            return Ok(false);
        };
        let Some(input) = node.input.as_ref() else {
            return Ok(false);
        };
        // Several moves can precede one frame. Its offsets still apply while the text matches.
        if node.aria_disabled
            || input.ime.picker.is_some()
            || !self.inputs.drawn_as(identity, &input.value, &shaped.shown)
        {
            return Ok(false);
        }
        let [x, y, ..] = node.bounds;
        let [w, h] = shaped.content_size;
        let bounds = crate::scene::node::intersect(
            node.visible_bounds,
            [x + shaped.padding[0], y + shaped.padding[1], w, h],
        );
        if bounds[2] <= 0.0 || bounds[3] <= 0.0 {
            return Ok(false);
        }
        let edge = [0, 1].map(|axis| {
            if to[axis] < bounds[axis] {
                -1
            } else if to[axis] >= bounds[axis] + bounds[axis + 2] {
                1
            } else {
                0
            }
        });
        let Some([_, focus]) =
            hits.drag_hit(identity, crate::interaction::view::inside(bounds, to), edge)
        else {
            return Ok(false);
        };
        let input_secure = input.secure;
        let (token, anchor, state) = if let Some(from) = from {
            let Some([anchor, _]) = hits.hit(identity, from, false) else {
                return Ok(false);
            };
            let Some(focused) = self.focus_input(commit, identity)? else {
                return Ok(false);
            };
            (focused.token, anchor, focused.state)
        } else {
            let Some((_, token, _)) = self.inputs.connection().filter(|(id, ..)| *id == identity)
            else {
                return Ok(false);
            };
            let state = self.inputs.reply(identity, false).state;
            (token, state.selection[0], state)
        };
        let (anchor, focus) = if paragraph {
            let text = &state.text;
            let edge = |offset, end| {
                let byte = crate::text::input::byte_offset(text, offset).ok()?;
                let at = crate::text::words::paragraph_edge(text, byte, end);
                Some(text[..at].encode_utf16().count() as u32)
            };
            if input_secure {
                (0, text.encode_utf16().count() as u32)
            } else {
                let (Some(a), Some(f)) =
                    (edge(anchor, anchor > focus), edge(focus, anchor <= focus))
                else {
                    return Ok(false);
                };
                (a, f)
            }
        } else {
            (anchor, focus)
        };
        self.typing = Default::default();
        let edits = [Edit::FinishComposition, Edit::Selection { anchor, focus }];
        let start = usize::from(!self.inputs.composing(identity));
        self.edit_input(token, identity, &edits[start..], false)?;
        Ok(true)
    }

    /// Ignore input from frames superseded while the event was queued.
    pub fn focus_input(
        &mut self,
        generation: lifecycle::CommitTicket,
        identity: &str,
    ) -> Result<Option<crate::InputReply>, String> {
        self.check_input_active()?;
        if self.input_commit(generation, identity, true).is_none() {
            return Ok(None);
        }
        self.focus_now(identity)
    }

    /// The next focus of `identity` arrives by keyboard: a single-line editor then selects its
    /// text, a multiline one puts the caret at the end.
    pub(crate) fn enter_editor_by_keyboard(&mut self, identity: String, select_all: bool) {
        self.keyboard_entry = Some((identity, select_all));
    }

    fn focus_now(&mut self, identity: &str) -> Result<Option<crate::InputReply>, String> {
        let entry = self
            .keyboard_entry
            .take()
            .filter(|(entry, _)| entry == identity);
        let mut inputs = self.inputs.clone();
        let left = inputs.focused().map(str::to_owned);
        if !inputs.focus(identity, &mut self.renderer)? {
            return Ok(None);
        }
        if let Some((_, select_all)) = entry
            && left.as_deref() != Some(identity)
        {
            inputs.place_entry_selection(identity, select_all, &mut self.renderer)?;
        }
        inputs.hold_keyboard(false);
        for (handle, text) in inputs.take_committed() {
            self.text_event(self.generation, handle, &text)?;
            self.input_rebuild = true;
        }
        // The editor focus moved from hears `onBlur` before this one hears `onFocus`.
        if left.as_deref() != Some(identity) {
            if let Some(left) = &left {
                self.focus_event(left, false, Some(identity))?;
            }
            self.focus_event(identity, true, left.as_deref())?;
            // A keyboard already up does not change again: the newly focused field clears it now.
            self.reveal_input = true;
        }
        let reply = inputs.reply(identity, self.input_rebuild);
        if self.pending_inputs.is_none() {
            self.pending_inputs = Some(self.inputs.clone());
        }
        self.inputs = inputs;
        self.input_dirty = true;
        Ok(Some(reply))
    }

    /// A tap or activation of a date or time editor opens the View's picker instead of an input method.
    pub fn open_picker(
        &mut self,
        generation: lifecycle::CommitTicket,
        identity: &str,
    ) -> Result<bool, String> {
        self.check_input_active()?;
        if self.input_commit(generation, identity, true).is_none() {
            return Ok(false);
        }
        self.open_picker_now(identity, None)
    }

    /// Open the View's picker on editor `identity` of the last layout, as a tap would; `today`
    /// (ISO) replaces the clock's date, for renders that must not change from day to day.
    pub fn open_picker_now(&mut self, identity: &str, today: Option<&str>) -> Result<bool, String> {
        self.check_input_active()?;
        // A read-only date or time field shows its value and opens no picker.
        if self.read_only(identity) {
            return Ok(false);
        }
        match self.inputs.picker_request(identity) {
            Some(mut request) => {
                if let Some(today) = today {
                    request["today"] = today.into();
                }
                request["anchorWidth"] = self.anchor_width(identity).into();
                self.open_view_picker(&request)
            }
            None => Ok(false),
        }
    }

    /// A tap or activation of a `<select>` opens the View's picker with its options.
    pub fn open_select(
        &mut self,
        generation: lifecycle::CommitTicket,
        identity: &str,
    ) -> Result<bool, String> {
        self.check_input_active()?;
        if self.input_commit(generation, identity, true).is_none() {
            return Ok(false);
        }
        self.open_select_now(identity)
    }

    /// Open the View's picker on `<select>` `identity` of the last layout, as a tap would.
    pub fn open_select_now(&mut self, identity: &str) -> Result<bool, String> {
        let Some(request) = self.retained.as_ref().and_then(|retained| {
            let node = retained
                .nodes
                .iter()
                .find(|node| node.identity == identity)?;
            let select = node.select.as_ref().filter(|s| s.on_select.is_some())?;
            Some(serde_json::json!({
                "identity": identity, "kind": "select", "options": select.options,
                "selected": select.selected, "label": node.accessibility_label,
                "anchorWidth": node.bounds[2],
            }))
        }) else {
            return Ok(false);
        };
        self.open_view_picker(&request)
    }

    /// The laid-out width of the control a popover opens from, logical pixels.
    fn anchor_width(&self, identity: &str) -> f32 {
        self.retained
            .as_ref()
            .and_then(|retained| retained.nodes.iter().find(|node| node.identity == identity))
            .map_or(0.0, |node| node.bounds[2])
    }

    /// A key while the picker is open; a choice it made applies at once.
    pub fn picker_key(&mut self, key: &str) -> Result<bool, String> {
        self.check_input_active()?;
        let used = self.view_picker_key(key)?;
        Ok(self.apply_picker_results()? || used)
    }

    /// Choices of the View's picker go through the editor as a platform picker's would: focus,
    /// the chosen value replacing its text with input and submit callbacks, then blur.
    pub fn apply_picker_results(&mut self) -> Result<bool, String> {
        let mut changed = false;
        for crate::session::bridge::PickerChoice {
            identity,
            value,
            index,
        } in self.take_view_picker_results()?
        {
            changed = true;
            let Some(value) = value else { continue };
            if index.is_some() {
                // A select's choice, found again by value in the View rendered since it opened.
                let current = self.retained.as_ref().and_then(|retained| {
                    let node = retained
                        .nodes
                        .iter()
                        .find(|node| node.identity == identity)?;
                    node.select
                        .as_ref()?
                        .options
                        .iter()
                        .position(|o| o.value == value)
                });
                if let Some(current) = current {
                    self.select_option(self.generation, &identity, current)?;
                }
                continue;
            }
            self.choose_editor_value(&identity, value)?;
        }
        Ok(changed)
    }

    /// Give date or time editor `identity` `value` as its picker's choice would: focus, the value
    /// replacing its text with input and submit callbacks, then blur. False when it is gone.
    pub fn choose_editor_value(&mut self, identity: &str, value: String) -> Result<bool, String> {
        use crate::text::input::Edit;
        let Some(focused) = self.focus_now(identity)? else {
            return Ok(false);
        };
        let all = focused.state.text.encode_utf16().count() as u32;
        let edits = [
            Edit::Selection {
                anchor: 0,
                focus: all,
            },
            Edit::Replace {
                text: value,
                cursor: 1,
                composing: false,
            },
        ];
        self.edit_input(focused.token, identity, &edits, true)?;
        self.blur_input(focused.token, identity)?;
        Ok(true)
    }

    /// Automation's `fill` on editor `identity` while no input method holds it: replace its text
    /// as typing would, with its input callback. The focus it needs lasts only this call, as a
    /// picker's choice does, so no frame shows it and no keyboard rises. False when it is gone.
    pub fn fill_editor(&mut self, identity: &str, text: String) -> Result<bool, String> {
        use crate::text::input::Edit;
        if self.read_only(identity) {
            return Err("is read-only".into());
        }
        let held = self.inputs.focused() == Some(identity);
        let Some(focused) = self.focus_now(identity)? else {
            return Ok(false);
        };
        let edits = [
            Edit::SelectAll,
            Edit::Replace {
                text,
                cursor: 1,
                composing: false,
            },
        ];
        self.edit_input(focused.token, identity, &edits, false)?;
        if !held {
            self.blur_input(focused.token, identity)?;
        }
        Ok(true)
    }

    /// The system filled `fields` (identity and text), all in one step: each hears its input
    /// callback, the focus stays where it is and nothing submits. A field that left, is read-only
    /// or refuses its text keeps what it holds. False when none changed.
    pub fn fill_editors(&mut self, fields: Vec<(String, String)>) -> Result<bool, String> {
        self.check_input_active()?;
        let mut filled = false;
        for (identity, text) in fields {
            if self.read_only(&identity) {
                continue;
            }
            let mut inputs = self.inputs.clone();
            let input = match inputs.fill(&identity, text, &mut self.renderer) {
                Ok(Some(input)) => input,
                Ok(None) => continue,
                Err(error) => {
                    log::warn!(target: "lingxia_view", "editor {identity} refused a fill: {error}");
                    continue;
                }
            };
            if let Some(handle) = inputs.handler(&identity, false)
                && !self.input_heard(&mut inputs, &identity, handle, &input)?
            {
                return Err("VIEW_INPUT: unavailable input callback".into());
            }
            for (handle, text) in inputs.take_committed() {
                self.text_event(self.generation, handle, &text)?;
            }
            if self.pending_inputs.is_none() {
                self.pending_inputs = Some(self.inputs.clone());
            }
            self.inputs = inputs;
            self.input_dirty = true;
            self.input_rebuild = true;
            filled = true;
        }
        Ok(filled)
    }

    /// Press Return on an editor, focusing it first.
    pub fn submit_editor(
        &mut self,
        generation: lifecycle::CommitTicket,
        identity: &str,
    ) -> Result<bool, String> {
        self.press_return(generation, identity, None, Key::Activate)
    }

    pub(super) fn press_return(
        &mut self,
        generation: lifecycle::CommitTicket,
        identity: &str,
        token: Option<u64>,
        key: Key,
    ) -> Result<bool, String> {
        let token = match token {
            Some(token) => token,
            None => {
                let Some(focused) = self.focus_input(generation, identity)? else {
                    return Ok(false);
                };
                focused.token
            }
        };
        Ok(self
            .return_key(identity, token, generation.get(), key, false)?
            .is_some())
    }

    fn return_key(
        &mut self,
        id: &str,
        token: u64,
        reconciled: u64,
        key: Key,
        action: bool,
    ) -> Result<Option<crate::InputReply>, String> {
        use crate::text::input::Edit;
        self.check_input_active()?;
        self.check_typing_focus(id, token, reconciled, true)?;
        let Some((target, current)) = self.typing_target(id, token, reconciled) else {
            return Ok(None);
        };
        if self.inputs.composing(target) {
            let target = target.to_owned();
            self.edits(
                current,
                &target,
                &[Edit::FinishComposition],
                false,
                EditSource::Typing,
            )?;
            // The final onChange can move focus even when the preedit kept it.
            self.check_typing_focus(id, token, reconciled, true)?;
        }
        let Some((target, current)) = self.typing_target(id, token, reconciled) else {
            return Ok(None);
        };
        let target = target.to_owned();
        if current != token {
            self.set_host_behind(false);
        }
        self.typing = Default::default();
        let heard = self.hear_edit(&target, key)?;
        let Some(input) = self.editor_snapshot(&target) else {
            return Ok(None);
        };
        let shift = key == Key::ShiftEnter;
        let submit = heard != 2 && !shift && (action || !input.ime.return_inserts_newline);
        let line = heard != 2 && !submit && input.ime.multiline;
        let hide = submit && input.ime.hide_on_submit;
        self.input_rebuild |= heard != 0;
        let edits = line.then(Edit::line_break);
        let source = if line {
            EditSource::Typing
        } else {
            EditSource::KeyHeard
        };
        let mut reply = self.edits(current, &target, edits.as_slice(), submit, source)?;
        self.key_heard = heard != 0 || submit || current != token;
        if let Some(reply) = &mut reply {
            reply.hide_on_submit = hide && reply.moved_to.is_none();
        }
        Ok(reply)
    }

    /// A command in an editor as its platform's key or menu would ask for it, focusing it first.
    pub fn command_editor(
        &mut self,
        generation: lifecycle::CommitTicket,
        identity: &str,
        command: crate::text::input::Edit,
    ) -> Result<bool, String> {
        let Some(focused) = self.focus_input(generation, identity)? else {
            return Ok(false);
        };
        Ok(self
            .edit_input(focused.token, identity, &[command], false)?
            .is_some())
    }

    /// Blur whichever editor holds focus, as the platform's blur does. False when none does.
    pub fn blur_focused_editor(&mut self) -> Result<bool, String> {
        let Some(identity) = self.inputs.focused().map(str::to_owned) else {
            return Ok(false);
        };
        self.blur_editor(&identity)
    }

    /// Blur editor `identity` when it holds focus, as the platform's blur does. False otherwise.
    pub fn blur_editor(&mut self, identity: &str) -> Result<bool, String> {
        if self.inputs.focused() != Some(identity) {
            return Ok(false);
        }
        let token = self.inputs.reply(identity, false).token;
        self.blur_input(token, identity)
    }

    /// A focus token survives presentation; it cannot target a later input connection.
    pub fn input_state(&self, token: u64, identity: &str) -> Option<crate::InputReply> {
        self.inputs
            .valid(identity, token)
            .then(|| self.inputs.reply(identity, self.input_rebuild))
    }

    /// A focus token survives presentation; it cannot target a later input connection.
    pub fn edit_input(
        &mut self,
        token: u64,
        identity: &str,
        edits: &[crate::text::input::Edit],
        submit: bool,
    ) -> Result<Option<crate::InputReply>, String> {
        if (submit || matches!(edits.last(), Some(crate::text::input::Edit::ReturnKey)))
            && self.inputs.valid(identity, token)
            && self.inputs.connection().is_some()
        {
            return self.request_edits(
                token,
                identity,
                edits,
                submit,
                self.seen_commit.get(),
                false,
            );
        }
        self.edits(token, identity, edits, submit, EditSource::Direct)
    }

    pub(super) fn request_edits(
        &mut self,
        token: u64,
        id: &str,
        edits: &[crate::text::input::Edit],
        submit: bool,
        reconciled: u64,
        named: bool,
    ) -> Result<Option<crate::InputReply>, String> {
        use crate::text::input::Edit;
        let at = edits.iter().position(|e| matches!(e, Edit::ReturnKey));
        if at.is_some_and(|at| submit || at + 1 != edits.len()) {
            return Err("VIEW_INPUT: returnKey must end the request".into());
        }
        if !submit && at.is_none() {
            return self.platform_edits(token, id, edits, reconciled, named);
        }
        let word = &edits[..at.unwrap_or(edits.len())];
        if !word.is_empty() {
            self.platform_edits(token, id, word, reconciled, named)?;
        }
        self.return_key(id, token, reconciled, Key::Activate, submit)
    }

    /// The edits of a key its `keys` already heard.
    pub(super) fn edit_heard(
        &mut self,
        token: u64,
        identity: &str,
        edits: &[crate::text::input::Edit],
    ) -> Result<Option<crate::InputReply>, String> {
        self.edits(token, identity, edits, false, EditSource::KeyHeard)
    }

    pub(super) fn edits(
        &mut self,
        token: u64,
        identity: &str,
        edits: &[crate::text::input::Edit],
        submit: bool,
        source: EditSource,
    ) -> Result<Option<crate::InputReply>, String> {
        use crate::text::input::Edit;
        self.check_input_active()?;
        if !self.inputs.valid(identity, token) {
            return Ok(None);
        }
        // A command the page hears answers for itself alone, not for the edits it came with.
        let (before, edits) = edits.split_at(Edit::command_at(edits).unwrap_or(0));
        // An undo takes the composition back, so its end is left out; a select all takes it in.
        let ends = matches!(edits.first(), Some(Edit::SelectAll));
        if before
            .iter()
            .any(|edit| ends || !matches!(edit, Edit::FinishComposition))
        {
            self.edit_input(token, identity, before, false)?;
        }
        let mut inputs = self.inputs.clone();
        let mut edits = edits.to_vec();
        // A keyboard may end its composition with the key; a key the page hears finds none.
        let key = edits.split_last().and_then(|(last, before)| {
            let ends = |edit| matches!(edit, &Edit::FinishComposition);
            last.key()
                .filter(|_| !matches!(source, EditSource::KeyHeard) && before.iter().all(ends))
        });
        // A read-only editor keeps its text: the caret and the selection still move.
        if self.read_only(identity) {
            use crate::text::caret::Act;
            edits.retain(|edit| match edit {
                Edit::Move(motion) => motion.act != Act::Delete,
                Edit::Focus
                | Edit::Blur
                | Edit::Selection { .. }
                | Edit::SelectAll
                | Edit::Copy => true,
                _ => false,
            });
        }
        if submit && !matches!(source, EditSource::KeyHeard) {
            edits.push(Edit::FinishComposition);
        }
        let heard = key.map_or(Ok(0), |key| self.hear_edit(identity, key))?;
        self.key_heard = heard != 0;
        let mut taken = heard == 2;
        let command = Edit::command_at(&edits).map(|at| &edits[at]);
        if let Some(handle) = command.and_then(|edit| inputs.command_handler(identity, edit)) {
            let outcome = self.hear_command(handle, identity)?;
            self.key_heard = outcome != 0;
            taken = outcome == 2;
        }
        if let Some(cut) = edits.iter().find_map(Edit::copy) {
            self.key_heard = self.copy_edit(token, identity, cut)?;
        }
        let committed = if taken {
            None
        } else {
            self.apply_edits(&mut inputs, identity, &edits)?
        };
        // Typing into an editor scrolled out of view brings it back, as native fields do.
        if !edits.is_empty() && !inputs.visible(identity) {
            self.reveal_input = true;
        }
        let mut rebuild = self.input_rebuild || self.key_heard;
        match (committed, inputs.handler(identity, false)) {
            (Some(text), Some(handle)) => {
                if let Some(word) = inputs.between_compositions(identity, &self.inputs) {
                    self.text_event(self.generation, handle, word)?;
                }
                if !self.input_heard(&mut inputs, identity, handle, &text)? {
                    return Err("VIEW_INPUT: unavailable input callback".into());
                }
                if matches!(source, EditSource::Typing) && self.has_local_updates() {
                    self.typing.pending = Some(token);
                }
                rebuild = true;
            }
            (None, _) => inputs.answered(identity, &self.inputs, None, &mut self.renderer),
            _ => {}
        }
        // `enterKeyHint` next/previous moves to the adjacent editor instead of submitting;
        // the last editor in that direction submits.
        let moved_to = if submit {
            inputs.adjacent(identity)
        } else {
            None
        };
        if let Some(next) = &moved_to {
            inputs.focus(next, &mut self.renderer)?;
        } else if submit {
            inputs.commit(identity, &mut self.renderer)?;
        }
        for (handle, text) in inputs.take_committed() {
            self.input_heard(&mut inputs, identity, handle, &text)?;
            rebuild = true;
        }
        if let Some(next) = moved_to {
            let mut reply = inputs.reply(&next, rebuild);
            reply.moved_to = Some(next);
            if self.pending_inputs.is_none() {
                self.pending_inputs = Some(self.inputs.clone());
            }
            self.inputs = inputs;
            self.input_dirty = true;
            self.input_rebuild = rebuild;
            return Ok(Some(reply));
        }
        if submit && let Some(handle) = inputs.handler(identity, true) {
            let text = inputs.reply(identity, false).state.text;
            if !self.text_event(self.generation, handle, &text)? {
                return Err("VIEW_INPUT: unavailable submit callback".into());
            }
            rebuild = true;
        }
        let reply = inputs.reply(identity, rebuild);
        if self.pending_inputs.is_none() {
            self.pending_inputs = Some(self.inputs.clone());
        }
        self.inputs = inputs;
        self.input_dirty = true;
        self.input_rebuild = rebuild;
        Ok(Some(reply))
    }

    /// The page hears editor `identity`'s input `text`, and the editor shows what `onChange` left
    /// in a bound cell. `inputs` are those after the input; false when no callback ran.
    fn input_heard(
        &mut self,
        inputs: &mut crate::interaction::input_state::Inputs,
        identity: &str,
        handle: u64,
        text: &str,
    ) -> Result<bool, String> {
        let Some(left) = self.text_answer(
            self.generation,
            handle,
            text,
            inputs.preedit_changed(identity),
        )?
        else {
            return Ok(false);
        };
        inputs.answered(identity, &self.inputs, left, &mut self.renderer);
        Ok(true)
    }

    /// Whether the platform sent the next request before it learned that the core changed the text.
    pub(crate) fn set_host_behind(&mut self, behind: bool) {
        self.inputs.host_behind = behind;
    }

    /// Goes up whenever the core itself changes the focused editor's text.
    pub(crate) fn text_changes(&self) -> u64 {
        self.inputs.text_changes
    }

    /// Whether held input needs the frame that follows this request.
    pub(crate) fn take_key_heard(&mut self) -> bool {
        std::mem::take(&mut self.key_heard)
    }

    /// Edits in order, a caret key among them read on the layout the ones before it leave.
    fn apply_edits(
        &mut self,
        inputs: &mut crate::interaction::input_state::Inputs,
        identity: &str,
        edits: &[crate::text::input::Edit],
    ) -> Result<Option<String>, String> {
        use crate::text::input::Edit;
        let mut committed = None;
        let moves = |edit: &Edit| matches!(edit, Edit::Move(_));
        for part in edits.chunk_by(|a, b| !moves(a) && !moves(b)) {
            let input = match part {
                [Edit::Move(motion)] => match self.caret_edit(inputs, identity, *motion)? {
                    Some(edit) => inputs.edit(identity, &[edit], &mut self.renderer)?,
                    None => None,
                },
                part => inputs.edit(identity, part, &mut self.renderer)?,
            };
            committed = input.or(committed);
        }
        Ok(committed)
    }

    /// The edit a caret key makes in editor `identity` as `inputs` hold it.
    pub(super) fn caret_edit(
        &mut self,
        inputs: &crate::interaction::input_state::Inputs,
        identity: &str,
        motion: crate::text::caret::Motion,
    ) -> Result<Option<crate::text::input::Edit>, String> {
        use crate::text::caret::{WINDOWS, resolve};
        self.on_layout(inputs, identity, |layout, shown, value, state, column| {
            resolve(motion, layout, shown, value, state, column, WINDOWS)
        })
    }

    /// Where `key` leads when editor `identity`, as `inputs` hold it, has nothing left for it.
    pub(super) fn key_edge(
        &mut self,
        inputs: &crate::interaction::input_state::Inputs,
        identity: &str,
        key: crate::interaction::view::Key,
    ) -> Result<Option<crate::text::caret::Edge>, String> {
        let Some((key, extends)) = key.caret_key() else {
            return Ok(None);
        };
        self.on_layout(inputs, identity, |layout, shown, value, state, _| {
            crate::text::caret::leads_out(key, extends, layout, shown, value, state)
        })
    }

    /// `read` on the layout of editor `identity` as `inputs` hold it, with its state and the
    /// column its line moves keep.
    fn on_layout<T>(
        &mut self,
        inputs: &crate::interaction::input_state::Inputs,
        identity: &str,
        read: impl FnOnce(
            &parley::Layout<crate::text::RunBrush>,
            &crate::text::editing::ShownMap,
            &str,
            &crate::text::input::Snapshot,
            Option<f32>,
        ) -> Option<T>,
    ) -> Result<Option<T>, String> {
        let Some((state, column)) = inputs.caret(identity) else {
            return Ok(None);
        };
        let Some((node, shaped)) = self
            .input_hits
            .as_ref()
            .and_then(|map| map.shaped(identity))
        else {
            return Ok(None);
        };
        let Some(input) = node.input.as_ref().filter(|input| input.display.is_none()) else {
            return Ok(None);
        };
        if inputs.drawn_as(identity, &input.value, &shaped.shown) {
            let (layout, shown) = (&shaped.layout, &shaped.shown);
            return Ok(read(layout, shown, &input.value, &state, column));
        }
        // The text is newer than the frame.
        let width = shaped.width;
        let Some(records) = self.input_records.clone() else {
            return Ok(None);
        };
        let mut uncontrolled = self.uncontrolled.clone();
        let records = self.drawn_records(&records, inputs, &mut uncontrolled)?;
        self.renderer.composing = state.composition.map(|range| (identity.to_owned(), range));
        let Some((layout, shown)) = self.renderer.editor_layout(&records, identity, width) else {
            return Ok(None);
        };
        Ok(read(&layout, &shown, &state.text, &state, column))
    }

    /// A paste into an editor with `onPaste`: the page hears it first, and the plain text is
    /// inserted unless its handler called `preventDefault()`.
    pub(crate) fn paste_input(
        &mut self,
        token: u64,
        identity: &str,
        paste: Paste,
    ) -> Result<Option<crate::InputReply>, String> {
        use crate::text::input::Edit;
        let Paste {
            text,
            html,
            plain,
            text_omitted,
            html_omitted,
            files,
            files_omitted,
        } = paste;
        self.check_input_active()?;
        if !self.inputs.valid(identity, token) || self.read_only(identity) {
            return Ok(None);
        }
        let Some((handle, multiline, secure, [start, end])) = self.inputs.paste_target(identity)
        else {
            return Ok(None);
        };
        let mut handled = false;
        if let Some(handle) = handle.filter(|_| self.presented_commit(self.generation)) {
            let mut omitted = Vec::new();
            let text_fits = text.len() <= crate::protocol::limits::CLIPBOARD_BYTES;
            if text_omitted || !text_fits {
                omitted.push("text");
            }
            if html_omitted && !plain && !secure {
                omitted.push("html");
            }
            // A plain paste asked for text alone, and a secure editor takes nothing else.
            let files = if plain || secure { Vec::new() } else { files };
            if files_omitted && !plain && !secure {
                omitted.push("files");
            }
            let html = html
                .filter(|_| !plain && !secure && !html_omitted)
                .filter(|html| {
                    let fits = html.len() <= crate::protocol::limits::CLIPBOARD_BYTES;
                    if !fits {
                        omitted.push("html");
                    }
                    fits
                });
            let payload = serde_json::json!({
                "text": if text_fits { text.as_str() } else { "" },
                "html": html,
                "selection": [start, end],
                "plain": plain,
                "files": files,
                "omitted": omitted,
            })
            .to_string();
            let encoded = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
            let time = self.event_time();
            let outcome = self.dispatch_cancelable(handle, &encoded, time)?;
            if outcome == 2 {
                let mut reply = self.edit_input(token, identity, &[], false)?;
                if let Some(reply) = &mut reply {
                    reply.needs_view_render = true;
                }
                self.input_rebuild = true;
                return Ok(reply);
            }
            handled = outcome == 1;
        }
        let too_long = text.len() > crate::text::input::MAX_TEXT_BYTES;
        if too_long {
            log::error!(target: "lingxia_view", "editor {identity} left out a paste of {} bytes", text.len());
        }
        // A picture-only paste, or one whose files all failed, inserts nothing: an empty
        // replace would delete the selection.
        if text.is_empty() || too_long {
            let mut reply = self.edit_input(token, identity, &[Edit::FinishComposition], false)?;
            if handled && let Some(reply) = &mut reply {
                reply.needs_view_render = true;
                self.input_rebuild = true;
            }
            return Ok(reply);
        }
        // A single-line editor takes line breaks as spaces, as typing cannot enter them.
        let text = if multiline {
            text.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            text.replace("\r\n", " ").replace(['\n', '\r'], " ")
        };
        let edits = [
            Edit::FinishComposition,
            Edit::Replace {
                text,
                cursor: 1,
                composing: false,
            },
        ];
        let mut reply = self.edit_input(token, identity, &edits, false)?;
        if handled && let Some(reply) = &mut reply {
            reply.needs_view_render = true;
            self.input_rebuild = true;
        }
        Ok(reply)
    }

    pub fn blur_input(&mut self, token: u64, identity: &str) -> Result<bool, String> {
        self.check_input_active()?;
        if !self.inputs.valid(identity, token) {
            return Ok(false);
        }
        let mut inputs = self.inputs.clone();
        inputs.blur(&mut self.renderer)?;
        inputs.hold_keyboard(true);
        for (handle, text) in inputs.take_committed() {
            self.text_event(self.generation, handle, &text)?;
            self.input_rebuild = true;
        }
        self.focus_event(identity, false, None)?;
        if self.pending_inputs.is_none() {
            self.pending_inputs = Some(self.inputs.clone());
        }
        self.inputs = inputs;
        self.input_dirty = true;
        Ok(true)
    }

    pub(super) fn editor_snapshot(
        &self,
        identity: &str,
    ) -> Option<&crate::scene::node::InputSnapshot> {
        self.retained
            .as_ref()
            .and_then(|retained| retained.nodes.iter().find(|node| node.identity == identity))
            .and_then(|node| node.input.as_ref())
    }

    fn read_only(&self, identity: &str) -> bool {
        self.editor_snapshot(identity)
            .is_some_and(|input| input.attributes.read_only)
    }

    /// Calls the editor's `onFocus` or `onBlur`; the View renders again if one ran. An
    /// editor's focus always shows, as `focus-visible:` paints it.
    fn focus_event(
        &mut self,
        identity: &str,
        focused: bool,
        other: Option<&str>,
    ) -> Result<(), String> {
        let related = self.element_id_of(other);
        let handle = self
            .retained
            .as_ref()
            .and_then(|retained| retained.nodes.iter().find(|node| node.identity == identity))
            .and_then(|node| node.on_focus[usize::from(!focused)]);
        if let Some(handle) = handle
            && self.dispatch_focus(handle, true, related.as_deref())?
        {
            self.input_rebuild = true;
        }
        Ok(())
    }

    pub(super) fn check_input_active(&self) -> Result<(), String> {
        if self.poisoned.get() {
            Err("VIEW_TIMEOUT: discard the interrupted page before reusing it".into())
        } else {
            Ok(())
        }
    }
}
