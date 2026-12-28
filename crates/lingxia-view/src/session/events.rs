use super::*;
use crate::interaction::view::{ClickInfo, Key};
use crate::text::caret::Edge;

/// A `ClickEvent`'s fields besides its time, as the page's dispatch takes them: how the control
/// was pressed, and the text with an id the press landed on.
fn click_detail(click: ClickInfo, text: Option<(String, u32)>) -> String {
    let mut detail = serde_json::to_value(click).unwrap_or_default();
    if let Some((id, offset)) = text {
        detail["text"] = serde_json::json!({ "id": id, "offset": offset });
    }
    detail.to_string()
}

/// What became of a key an editor's `keys` list.
#[derive(Default)]
pub(crate) struct KeyRun {
    /// The handler ran.
    pub ran: bool,
    /// It let the key pass, and the key is not the editor's own to act on.
    pub left: bool,
}

impl ViewSession {
    /// A press described by nothing more than its handle: one touch. Ignore input from frames
    /// superseded while the event was queued.
    pub fn click(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
    ) -> Result<bool, String> {
        self.click_naming(generation, handle, click_detail(ClickInfo::default(), None))
    }

    fn click_naming(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
        detail: String,
    ) -> Result<bool, String> {
        if handle == 0 {
            return Ok(false);
        }
        if !self.presented_commit(generation) {
            self.record_click(
                generation,
                false,
                Err("its frame was superseded before the click ran"),
            );
            return Ok(false);
        }
        let ran = self.dispatch_handle(handle, Some(detail))?;
        self.record_click(generation, false, Ok(ran));
        Ok(ran)
    }

    /// A non-input event callback (image load, scroll edge): runs like a click but is not one,
    /// so it never reaches the host's per-activation input log.
    pub(crate) fn event(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
    ) -> Result<bool, String> {
        if handle == 0 || !self.presented_commit(generation) {
            return Ok(false);
        }
        self.dispatch_handle(handle, None)
    }

    fn set_input_user_activation(&mut self, active: bool) {
        self.inputs.set_user_activation(active);
        if let Some(pending) = &mut self.pending_inputs {
            pending.set_user_activation(active);
        }
    }

    /// The press is over: nothing it left opens a keyboard any more.
    pub(crate) fn end_user_activation(&mut self) {
        self.set_input_user_activation(false);
    }

    /// A tap on `identity` in the presented frame. If a newer View superseded that frame,
    /// the same control's current callback runs: a stale frame never costs a tap. Only a
    /// control that is gone or no longer clickable drops it.
    pub fn click_control(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
        identity: &str,
        point: Option<[f32; 2]>,
        click: ClickInfo,
    ) -> Result<bool, String> {
        let text = point
            .filter(|_| handle != 0 && !identity.is_empty())
            .and_then(|point| self.text_at(identity, point));
        let detail = click_detail(click, text);
        if handle == 0 || self.presented_commit(generation) || identity.is_empty() {
            if handle != 0 {
                self.set_input_user_activation(true);
            }
            let result = self.click_naming(generation, handle, detail);
            if !matches!(result, Ok(true)) {
                self.set_input_user_activation(false);
            }
            return result;
        }
        let current = self.retained.as_ref().and_then(|retained| {
            retained
                .nodes
                .iter()
                .find(|node| node.identity == identity)
                .map(|node| node.on_click)
        });
        match current {
            Some(Some(handle)) if handle != 0 => {
                self.set_input_user_activation(true);
                let ran = match self.dispatch_handle(handle, Some(detail)) {
                    Ok(ran) => ran,
                    Err(err) => {
                        self.set_input_user_activation(false);
                        return Err(err);
                    }
                };
                if !ran {
                    self.set_input_user_activation(false);
                }
                self.record_click(generation, true, Ok(ran));
                Ok(ran)
            }
            Some(_) => {
                self.record_click(generation, true, Err("the control is no longer clickable"));
                Ok(false)
            }
            None => {
                self.record_click(generation, true, Err("the control is gone"));
                Ok(false)
            }
        }
    }

    /// An `scrollEdgeAction` from a presented frame. A newer View that superseded the frame
    /// takes it through the same scroll's current callback: the tracker reports each change
    /// once, so a dropped edge would leave the page's state wrong until the next change.
    pub(crate) fn scroll_edge(
        &mut self,
        generation: lifecycle::CommitTicket,
        edge: &crate::interaction::reach::Edge,
    ) -> Result<bool, String> {
        if self.presented_commit(generation) {
            return self.text_event(generation, edge.handle, &edge.payload);
        }
        let current = self.retained.as_ref().and_then(|retained| {
            retained
                .nodes
                .iter()
                .find(|node| node.identity == edge.identity.as_str())
                .and_then(|node| node.scroll.as_ref()?.on_scroll_edge)
        });
        match current {
            Some(handle) if handle != 0 => self.text_event(self.generation, handle, &edge.payload),
            _ => Ok(false),
        }
    }

    /// `outcome`: whether a callback ran, or why the click was refused.
    fn record_click(
        &mut self,
        commit: lifecycle::CommitTicket,
        reresolved: bool,
        outcome: Result<bool, &'static str>,
    ) {
        if self.clicks.len() < 16 {
            self.clicks.push(ClickRecord {
                commit,
                current: self.generation,
                reresolved,
                outcome,
            });
        }
    }

    /// When an event reached the page, in epoch ms, on the View's clock: its handler's `timeStamp`.
    pub(crate) fn event_time(&self) -> u64 {
        self.clock_now()
    }

    /// Runs `__lingxiaDispatch(handle, value, time, detail)` through a held function: `value`
    /// and `detail` are JSON texts the isolate parses, absent ones undefined.
    pub(super) fn dispatch_call(
        &self,
        handle: u64,
        value: Option<&str>,
        time: Option<u64>,
        detail: Option<&str>,
    ) -> Result<crate::engine::JSValue, String> {
        self.execute(|| {
            let ctx = &self.context;
            super::prepare::frame_hook(ctx, "__lingxiaDispatchHeld")
                .and_then(|dispatch| {
                    dispatch.call(None, (handle as f64, value, time.map(|t| t as f64), detail))
                })
                .map_err(|e| crate::engine::js_error(ctx, e))
        })
    }

    /// [`Self::dispatch_call`] for a key, a command or a paste: 2 when the handler prevented the host's
    /// own edit, 1 when one ran, 0 when none did.
    pub(super) fn dispatch_cancelable(
        &self,
        handle: u64,
        payload: &str,
        time: u64,
    ) -> Result<i32, String> {
        let result = self.dispatch_call(handle, Some(payload), Some(time), None)?;
        if result.is_string() {
            return Ok(2);
        }
        result
            .to_rust::<bool>()
            .map(i32::from)
            .map_err(|e| crate::engine::js_error(&self.context, e))
    }

    fn dispatch_ran(&self, result: crate::engine::JSValue) -> Result<bool, String> {
        result
            .to_rust::<bool>()
            .map_err(|e| crate::engine::js_error(&self.context, e))
    }

    /// An `onFocus` or `onBlur`: the handler hears whether focus shows.
    pub(super) fn dispatch_focus(
        &mut self,
        handle: u64,
        visible: bool,
        related: Option<&str>,
    ) -> Result<bool, String> {
        let related = related
            .map(|id| serde_json::to_string(id).map_err(|e| e.to_string()))
            .transpose()?;
        self.send_loudness()?;
        let visible = if visible { "true" } else { "false" };
        let result = self.dispatch_call(
            handle,
            Some(visible),
            Some(self.event_time()),
            related.as_deref(),
        )?;
        let ran = self.dispatch_ran(result)?;
        self.take_handler_failure()?;
        Ok(ran)
    }

    /// Runs `handle`; a press passes its `ClickEvent` `detail` (see `click_detail`).
    pub(super) fn dispatch_handle(
        &mut self,
        handle: u64,
        detail: Option<String>,
    ) -> Result<bool, String> {
        // An unbound control's press changes its own value; its callback hears the new one.
        let pressed = self.uncontrolled.press(handle);
        self.send_loudness()?;
        let result = match &pressed {
            Some(value) => self.dispatch_call(handle, Some(value), None, None)?,
            None => self.dispatch_call(handle, None, Some(self.event_time()), detail.as_deref())?,
        };
        let ran = self.dispatch_ran(result)?;
        self.take_handler_failure()?;
        if pressed.is_some() {
            // The control repaints with its own value whether or not the page re-renders.
            self.input_dirty = true;
        }
        Ok(ran || pressed.is_some())
    }

    /// Only text callbacks accept this payload; stale displayed-frame events are ignored.
    /// A `<select>` chose option `index` (picker, arrow key or automation); false when stale or unchanged.
    pub fn select_option(
        &mut self,
        generation: lifecycle::CommitTicket,
        identity: &str,
        index: usize,
    ) -> Result<bool, String> {
        let Some(select) = self.retained.as_ref().and_then(|retained| {
            retained
                .nodes
                .iter()
                .find(|node| node.identity == identity)
                .and_then(|node| node.select.clone())
        }) else {
            return Ok(false);
        };
        // A choice that arrives another way (automation, a key) closes this select's picker.
        let closed = self.close_view_picker_on(identity)?;
        let (Some(option), Some(handle)) = (select.options.get(index), select.on_select) else {
            return Ok(closed);
        };
        if !option.enabled || select.selected == Some(index) {
            return Ok(closed);
        }
        Ok(self.text_event(generation, handle, &option.value)? || closed)
    }

    /// A View-side choice (automation, arrow keys) made on a frame the View has since
    /// re-rendered finds its option again by value, as a click finds its control by identity.
    pub fn choose_option(
        &mut self,
        generation: lifecycle::CommitTicket,
        identity: &str,
        index: usize,
        value: &str,
    ) -> Result<bool, String> {
        if self.presented_commit(generation) {
            return self.select_option(generation, identity, index);
        }
        let current = self.retained.as_ref().and_then(|retained| {
            let node = retained
                .nodes
                .iter()
                .find(|node| node.identity == identity)?;
            node.select
                .as_ref()?
                .options
                .iter()
                .position(|option| option.value == value)
        });
        match current {
            Some(index) => self.select_option(self.generation, identity, index),
            None => {
                // Reported like a refused click: the host warns and fails the automation call.
                self.record_click(generation, true, Err("its option is gone"));
                Ok(false)
            }
        }
    }

    pub fn text_event(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
        text: &str,
    ) -> Result<bool, String> {
        Ok(self.text_answer(generation, handle, text, false)?.is_some())
    }

    /// [`Self::text_event`], with what a bound editor's `onChange` left in the cell when that
    /// is not `text`; `None` when no callback ran.
    pub(super) fn text_answer(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
        text: &str,
        composing: bool,
    ) -> Result<Option<Option<String>>, String> {
        if !self.presented_commit(generation) || handle == 0 {
            return Ok(None);
        }
        if text.len() > crate::text::input::MAX_TEXT_BYTES {
            return Err("VIEW_INPUT: text too long".into());
        }
        // An unbound select takes the choice itself; its callback hears only a change.
        let took = match self.uncontrolled.choose(handle, text) {
            uncontrolled::Proposal::Unchanged => return Ok(None),
            uncontrolled::Proposal::Changed(_) => {
                self.input_dirty = true;
                true
            }
            uncontrolled::Proposal::Bound => false,
        };
        let encoded = serde_json::to_string(text).map_err(|e| e.to_string())?;
        let detail = composing.then_some(r#"{"composing":true}"#);
        let answer = self.dispatch_payload(handle, &encoded, detail)?;
        Ok(answer.or(took.then_some(None)))
    }

    /// Collects the `onLayout` elements whose content size differs from the one last reported.
    pub(crate) fn note_boxes(&mut self) {
        let Some(retained) = &self.retained else {
            return;
        };
        // An eighth of a point: a re-render that nudges the size settles. The device scale
        // counts too: a WebGPU canvas sizes its pixels from it.
        let scale = self.viewport.map_or(1.0, |(_, _, scale)| scale);
        let size = |node: &crate::scene::node::NodeSnapshot| {
            let [min, max] = node.intrinsic.unwrap_or_default();
            let sizes = [node.content_box[2], node.content_box[3], min, max, scale]
                .map(|v| (v * 8.0).round() / 8.0);
            (sizes, node.truncated)
        };
        let observed: HashMap<&str, ([f32; 5], bool)> = retained
            .nodes
            .iter()
            .filter(|node| node.on_layout.is_some())
            .map(|node| (&*node.identity, size(node)))
            .collect();
        self.boxes
            .retain(|identity, _| observed.contains_key(identity.as_str()));
        self.boxes_due = observed
            .into_iter()
            .filter(|(identity, size)| self.boxes.get(*identity) != Some(size))
            .map(|(identity, size)| (identity.to_owned(), size))
            .collect();
        self.boxes_due.sort_by(|a, b| a.0.cmp(&b.0));
    }

    /// A frame left callbacks to run once it lands.
    pub(crate) fn frame_events_due(&self) -> bool {
        !self.boxes_due.is_empty() || self.inputs.events_due() || self.visibility.due()
    }

    /// A scroll moved by less than `onVisibleChange` reports at once; [`Self::settle_visibility`]
    /// tells the exact children once it rests.
    pub(crate) fn visibility_unsettled(&self) -> bool {
        self.visibility.unsettled()
    }

    /// The scrolls came to rest: reports each one's exact children where they moved.
    pub fn settle_visibility(&mut self) -> Result<bool, String> {
        let time = self.event_time();
        self.visibility.settle(time);
        self.report_frame_events()
    }

    /// Reports editor, visibility and layout changes through the committed frame's handles.
    pub fn report_frame_events(&mut self) -> Result<bool, String> {
        let mut ran = false;
        for (handle, text) in self.inputs.take_committed() {
            ran |= self.text_event(self.generation, handle, &text)?;
        }
        for (handle, payload) in self.inputs.take_selection_changes() {
            ran |= self.text_event(self.generation, handle, &payload)?;
        }
        for (handle, payload) in self.visibility.take_due() {
            ran |= self.text_event(self.generation, handle, &payload)?;
        }
        for (identity, size) in std::mem::take(&mut self.boxes_due) {
            let handle = self
                .retained
                .as_ref()
                .and_then(|retained| {
                    retained
                        .nodes
                        .iter()
                        .find(|node| *node.identity == *identity)
                })
                .and_then(|node| node.on_layout);
            let Some(handle) = handle else {
                continue;
            };
            self.boxes.insert(identity, size);
            let payload = format!(
                r#"{{"width":{},"height":{},"minContentWidth":{},"maxContentWidth":{},"truncated":{},"scale":{}}}"#,
                size.0[0], size.0[1], size.0[2], size.0[3], size.1, size.0[4]
            );
            ran |= self.text_event(self.generation, handle, &payload)?;
        }
        Ok(ran)
    }

    /// A `drag` element's event. One a newer render overtook goes to the element's current
    /// handler: a flick released before its start's render lands must still end.
    pub fn drag_event(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
        identity: &str,
        payload: &str,
    ) -> Result<bool, String> {
        if self.presented_commit(generation) || identity.is_empty() {
            return self.text_event(generation, handle, payload);
        }
        let current = self
            .retained
            .as_ref()
            .and_then(|retained| retained.nodes.iter().find(|node| node.identity == identity))
            .and_then(|node| node.drag.as_ref())
            .map(|drag| drag.handle);
        match current {
            Some(handle) => self.text_event(self.generation, handle, payload),
            None => Ok(false),
        }
    }

    /// A slider's press began or ended. A press runs the element's current callback, as a
    /// re-render renumbers them; a release needs no callback, so a slider gone since still hears it.
    pub fn slider_press(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
        identity: &str,
        pressed: bool,
    ) -> Result<bool, String> {
        if !pressed {
            return self.execute(|| {
                self.context
                    .hook("__lingxiaReleasePress")
                    .map_err(|e| crate::engine::js_error(&self.context, e))
            });
        }
        let current = self
            .retained
            .as_ref()
            .and_then(|retained| retained.nodes.iter().find(|node| node.identity == identity))
            .map(|node| node.on_press);
        match current {
            Some(Some(handle)) => self.dispatch_handle(handle, None),
            Some(None) => Ok(false),
            None if self.presented_commit(generation) => self.dispatch_handle(handle, None),
            None => Ok(false),
        }
    }

    /// A `repeat` button held past the long-press time presses its current `onClick` and starts
    /// repeating it; let go, the repetition ends, even for a button gone since.
    pub fn repeat_press(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
        identity: &str,
        held: Option<ClickInfo>,
    ) -> Result<bool, String> {
        let Some(click) = held else {
            return self.execute(|| {
                self.context
                    .eval(Source::from_bytes("(__lingxiaEndRepeat(), false)"))
                    .map_err(|e| crate::engine::js_error(&self.context, e))
            });
        };
        let current = self
            .retained
            .as_ref()
            .and_then(|retained| retained.nodes.iter().find(|node| node.identity == identity))
            .map(|node| node.on_click);
        let handle = match current {
            Some(Some(handle)) => handle,
            None if self.presented_commit(generation) => handle,
            _ => return Ok(false),
        };
        let detail = click_detail(click, None);
        let pressed = self.dispatch_handle(handle, Some(detail.clone()))?;
        let repeating: bool = self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    format!("__lingxiaRepeatPress({handle},{detail})").as_bytes(),
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        Ok(pressed || repeating)
    }

    /// A fine pointer crossed `identity`'s box. A re-render renumbers callbacks without a new
    /// commit, so the element's current callback runs; the frame's handle only if it is gone.
    pub fn pointer_crossing(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
        identity: &str,
        enter: bool,
    ) -> Result<bool, String> {
        let current = self
            .retained
            .as_ref()
            .and_then(|retained| retained.nodes.iter().find(|node| node.identity == identity))
            .map(|node| node.on_pointer[usize::from(!enter)]);
        match current {
            Some(Some(handle)) => self.dispatch_handle(handle, None),
            Some(None) => Ok(false),
            None if self.presented_commit(generation) => self.dispatch_handle(handle, None),
            None => Ok(false),
        }
    }

    /// A file drag on `identity`: its `onDrop` (`over` absent) with `payload`, or its
    /// `onDropOver` with `{over}`; the element's current callback, as for a pointer crossing.
    pub fn file_drop_event(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
        identity: &str,
        over: Option<bool>,
        payload: &str,
    ) -> Result<bool, String> {
        let slot = usize::from(over.is_some());
        let current = self
            .retained
            .as_ref()
            .and_then(|retained| retained.nodes.iter().find(|node| node.identity == identity))
            .map(|node| node.on_drop[slot]);
        let handle = match current {
            Some(Some(handle)) => handle,
            None if self.presented_commit(generation) => handle,
            _ => return Ok(false),
        };
        let payload = match over {
            Some(over) => serde_json::json!({ "over": over }).to_string(),
            None => payload.to_owned(),
        };
        let encoded = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
        let time = self.event_time();
        self.send_loudness()?;
        let result = self.dispatch_call(handle, Some(&encoded), Some(time), None)?;
        let ran = self.dispatch_ran(result)?;
        self.take_handler_failure()?;
        Ok(ran)
    }

    /// A key the editor `identity` lists in `keys`, through its current callback, with the
    /// selection it arrived at. Unless the handler prevents it, the editor then does with it what
    /// it does with the key unlisted; `left` when that is not the editor's own to do.
    pub(crate) fn editor_key(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
        identity: &str,
        key: Key,
        commanded: bool,
    ) -> Result<KeyRun, String> {
        let current = self
            .retained
            .as_ref()
            .and_then(|retained| retained.nodes.iter().find(|node| node.identity == identity))
            .map(|node| node.key_map.as_ref().map(|(handle, _)| *handle));
        let handle = match current {
            Some(Some(handle)) => handle,
            None if self.presented_commit(generation) && handle != 0 => handle,
            _ => return Ok(KeyRun::default()),
        };
        // The frame that offered the key may be older than the text.
        let inputs = self.inputs.clone();
        let edge = self.key_edge(&inputs, identity, key)?;
        let outcome = if key.at_edge_only() && edge.is_none() {
            1
        } else {
            self.hear_key(handle, identity, key, edge)?
        };
        if outcome != 1
            || self.inputs.focused() != Some(identity)
            || (key.at_edge_only() && edge.is_some())
        {
            return Ok(KeyRun {
                ran: outcome != 0,
                left: false,
            });
        }
        let token = self.inputs.reply(identity, false).token;
        let (multiline, submit_on_enter) = self
            .retained
            .as_ref()
            .and_then(|r| r.nodes.iter().find(|n| n.identity == identity))
            .map_or((false, false), |n| {
                (
                    n.tag == "textarea",
                    n.input.as_ref().is_some_and(|input| input.submit_on_enter),
                )
            });
        use crate::text::input::Edit;
        let mut left = false;
        match key {
            _ if commanded => left = true,
            Key::Activate | Key::ShiftEnter
                if multiline && (key == Key::ShiftEnter || !submit_on_enter) =>
            {
                let line_break = Edit::Replace {
                    text: "\n".into(),
                    cursor: 1,
                    composing: false,
                };
                self.edit_input(token, identity, &[line_break], false)?;
            }
            Key::Activate | Key::ShiftEnter => {
                self.edit_input(token, identity, &[], true)?;
            }
            key => {
                let motions = key.motions(Key::APPLE);
                left = motions.is_empty();
                if !left {
                    let edits: Vec<_> = motions.into_iter().map(Edit::Move).collect();
                    self.edit_heard(token, identity, &edits)?;
                }
            }
        }
        Ok(KeyRun { ran: true, left })
    }

    /// Calls the `keys` handler of editor `identity` with `key` and the selection it arrives at;
    /// the answer is [`Self::dispatch_cancelable`]'s.
    fn hear_key(
        &mut self,
        handle: u64,
        identity: &str,
        key: Key,
        edge: Option<Edge>,
    ) -> Result<i32, String> {
        let selection = self.inputs.selection(identity).unwrap_or([0, 0]);
        let mut event = serde_json::json!({ "key": key.editor_name(), "selection": selection });
        if let Some(edge) = edge {
            event["edge"] = serde_json::json!(edge);
        }
        self.hear(handle, event)
    }

    /// Calls the handler of a command asked for in editor `identity`; the answer is
    /// [`Self::dispatch_cancelable`]'s.
    pub(super) fn hear_command(&mut self, handle: u64, identity: &str) -> Result<i32, String> {
        let selection = self.inputs.selection(identity).unwrap_or([0, 0]);
        self.hear(handle, serde_json::json!({ "selection": selection }))
    }

    fn hear(&mut self, handle: u64, payload: serde_json::Value) -> Result<i32, String> {
        let payload = payload.to_string();
        let encoded = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
        let time = self.event_time();
        self.send_loudness()?;
        let outcome = self.dispatch_cancelable(handle, &encoded, time)?;
        self.take_handler_failure()?;
        Ok(outcome)
    }

    /// `key` reached editor `identity` as an edit: its `keys` hear it, if they list it and hear it
    /// there. The answer is [`Self::dispatch_cancelable`]'s.
    pub(super) fn hear_edit(&mut self, identity: &str, key: Key) -> Result<i32, String> {
        let handle = self
            .retained
            .as_ref()
            .and_then(|retained| retained.nodes.iter().find(|node| node.identity == identity))
            .and_then(|node| node.key_map.as_ref())
            .filter(|(_, keys)| keys.contains(&key))
            .map(|(handle, _)| *handle);
        let inputs = self.inputs.clone();
        let Some(handle) = handle.filter(|_| !inputs.composing(identity)) else {
            return Ok(0);
        };
        let edge = self.key_edge(&inputs, identity, key)?;
        if key.at_edge_only() && edge.is_none() {
            return Ok(0);
        }
        self.hear_key(handle, identity, key, edge)
    }

    /// Scrolls the text of editor `identity` under a caret that stays; false when it has no room
    /// that way.
    pub(crate) fn scroll_editor(&mut self, identity: &str, key: Key) -> Result<bool, String> {
        let Some((node, shaped)) = self
            .input_hits
            .as_ref()
            .and_then(|map| map.shaped(identity))
        else {
            return Ok(false);
        };
        let room = shaped.layout.height() + shaped.text_offset_y - shaped.content_size[1];
        let page = shaped.content_size[1] * crate::interaction::view::SCROLL_PAGE;
        let from = node
            .input
            .as_ref()
            .map_or(0.0, |input| input.scroll_offset[1]);
        let to = match key {
            Key::Home => 0.0,
            Key::End => room,
            Key::PageUp => from - page,
            _ => from + page,
        }
        .clamp(0.0, room.max(0.0));
        let moved = node.tag == "textarea" && (to - from).abs() > 0.5;
        if moved {
            self.inputs.scroll(identity, to);
            self.input_dirty = true;
        }
        Ok(moved)
    }

    /// A grid's `onPageTurn` for `identity`, through its current callback.
    pub fn grid_page_event(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
        identity: &str,
        next: bool,
    ) -> Result<bool, String> {
        let direction = if next { "next" } else { "previous" };
        let current = self
            .retained
            .as_ref()
            .and_then(|retained| retained.nodes.iter().find(|node| node.identity == identity))
            .map(|node| node.on_page);
        match current {
            Some(Some(handle)) => self.text_event(self.generation, handle, direction),
            Some(None) => Ok(false),
            None => self.text_event(generation, handle, direction),
        }
    }

    /// `onContextMenu` for `identity`, through the element's current callback.
    pub fn context_menu_event(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
        identity: &str,
        payload: &str,
    ) -> Result<bool, String> {
        let current = self
            .retained
            .as_ref()
            .and_then(|retained| retained.nodes.iter().find(|node| node.identity == identity))
            .map(|node| node.on_context_menu);
        match current {
            Some(Some(handle)) => self.text_event(self.generation, handle, payload),
            Some(None) => Ok(false),
            None => self.text_event(generation, handle, payload),
        }
    }

    /// An `onReorder` drop: the container's handler in the newest View while its children still
    /// stand in `order`, the identities the drop counted places in (for a `<List>`, the row it
    /// moves, still at `from`); otherwise it is dropped, as its places would move other rows.
    pub fn reorder_event(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
        identity: &str,
        order: &[String],
        payload: &str,
    ) -> Result<bool, String> {
        if self.presented_commit(generation) {
            return self.text_event(generation, handle, payload);
        }
        let current = self.retained.as_ref().and_then(|retained| {
            let reorder = retained
                .nodes
                .iter()
                .find(|node| node.identity == identity)?
                .reorder
                .as_ref()?;
            let same = if reorder.rows.is_some() {
                let from = serde_json::from_str::<serde_json::Value>(payload).ok()?["fromIndex"]
                    .as_u64()? as u32;
                let [moved] = order else {
                    return None;
                };
                reorder.items.iter().any(|item| {
                    retained
                        .nodes
                        .get(*item)
                        .is_some_and(|n| n.list_row == Some(from) && *n.identity == **moved)
                })
            } else {
                reorder.items.len() == order.len()
                    && reorder.items.iter().zip(order).all(|(item, was)| {
                        retained
                            .nodes
                            .get(*item)
                            .is_some_and(|n| *n.identity == **was)
                    })
            };
            same.then_some(reorder.handle)
        });
        match current {
            Some(handle) => self.text_event(self.generation, handle, payload),
            None => Ok(false),
        }
    }

    /// An `onPointer`, `onPinch` or `onWheel` report: the element's handler in the newest View,
    /// else the one it was sent through.
    pub fn input_report(
        &mut self,
        kind: InputKind,
        generation: lifecycle::CommitTicket,
        handle: u64,
        identity: &str,
        payload: &str,
    ) -> Result<bool, String> {
        let current = self
            .retained
            .as_ref()
            .and_then(|retained| retained.nodes.iter().find(|node| node.identity == identity))
            .map(|node| match kind {
                InputKind::Pointer => node.on_pointer_event.map(|(handle, _)| handle),
                InputKind::Pinch => node.on_pinch_event,
                InputKind::Wheel => node.on_wheel_event.map(|(handle, _)| handle),
            });
        match current {
            Some(Some(handle)) => self.text_event(self.generation, handle, payload),
            Some(None) => Ok(false),
            None => self.text_event(generation, handle, payload),
        }
    }

    /// A slider's value from the presented frame; one a newer render overtook goes to the
    /// control's current callback.
    pub fn number_control(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
        identity: &str,
        value: f64,
    ) -> Result<bool, String> {
        if self.presented_commit(generation) || identity.is_empty() {
            return self.number_event(generation, handle, value);
        }
        let current = self
            .retained
            .as_ref()
            .and_then(|retained| retained.nodes.iter().find(|node| node.identity == identity))
            .and_then(|node| node.range.as_ref())
            .and_then(|range| range.on_change);
        match current {
            Some(handle) => self.number_event(self.generation, handle, value),
            None => Ok(false),
        }
    }

    /// A bound snapping scroll's resting index; one a newer render overtook goes to the
    /// region's current callback.
    pub fn snap_event(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
        region: &str,
        index: usize,
    ) -> Result<bool, String> {
        if self.presented_commit(generation) || region.is_empty() {
            return self.text_event(generation, handle, &index.to_string());
        }
        let current = self
            .retained
            .as_ref()
            .and_then(|retained| {
                retained
                    .nodes
                    .iter()
                    .find_map(|node| node.scroll.as_ref().filter(|scroll| scroll.id == region))
            })
            .and_then(|scroll| scroll.on_snap);
        match current {
            Some(handle) => self.text_event(self.generation, handle, &index.to_string()),
            None => Ok(false),
        }
    }

    /// Propose a finite scalar to a numeric control from the displayed generation.
    pub fn number_event(
        &mut self,
        generation: lifecycle::CommitTicket,
        handle: u64,
        value: f64,
    ) -> Result<bool, String> {
        if !self.presented_commit(generation) || handle == 0 {
            return Ok(false);
        }
        if !value.is_finite() || value.abs() > 1e9 {
            return Err("VIEW_SLIDER: invalid proposed value".into());
        }
        // An unbound slider takes the value itself; its callback hears only a change.
        let (encoded, took) = match self.uncontrolled.propose(handle, value) {
            uncontrolled::Proposal::Unchanged => return Ok(false),
            uncontrolled::Proposal::Changed(encoded) => {
                self.input_dirty = true;
                (encoded, true)
            }
            uncontrolled::Proposal::Bound => (
                serde_json::to_string(&value).map_err(|e| e.to_string())?,
                false,
            ),
        };
        self.dispatch_payload(handle, &encoded, None)
            .map(|answer| answer.is_some() || took)
    }

    /// Runs `handle` with a JSON payload, as [`Self::dispatch_handle`] runs a press: the
    /// runtime hears whether failures are loud, and a handler that threw is reported.
    fn dispatch_payload(
        &mut self,
        handle: u64,
        encoded: &str,
        detail: Option<&str>,
    ) -> Result<Option<Option<String>>, String> {
        self.send_loudness()?;
        let result = self.dispatch_call(handle, Some(encoded), Some(self.event_time()), detail)?;
        let answer = if result.is_string() {
            let left: String = result
                .to_rust()
                .map_err(|e| crate::engine::js_error(&self.context, e))?;
            // The runtime puts a mark before it, so that an empty text is an answer too.
            Some(left.strip_prefix('=').map(str::to_owned))
        } else {
            self.dispatch_ran(result)?.then_some(None)
        };
        self.take_handler_failure()?;
        Ok(answer)
    }
}

impl ViewSession {
    /// Automation: the off-screen list row that would hold `test_id`, as its list's scroll
    /// id and the offset that brings it to the top. Off-screen rows are rendered only here,
    /// one slice per call.
    pub(crate) fn probe_list_row(&mut self, test_id: &str) -> Result<Probed, String> {
        let encoded = serde_json::to_string(test_id).map_err(|e| e.to_string())?;
        let found: String = self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    format!("__lingxiaProbeListRow({encoded})").as_bytes(),
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        #[derive(serde::Deserialize)]
        #[serde(untagged)]
        enum Found {
            Row {
                list: String,
                index: usize,
            },
            More {
                #[serde(rename = "more")]
                _more: bool,
            },
        }
        let (list, index) =
            match serde_json::from_str::<Option<Found>>(&found).map_err(|e| e.to_string())? {
                None => return Ok(Probed::Done(None)),
                Some(Found::More { .. }) => return Ok(Probed::More),
                Some(Found::Row { list, index }) => (list, index),
            };
        let viewport = self
            .retained
            .as_ref()
            .and_then(|retained| {
                retained
                    .nodes
                    .iter()
                    .find(|node| node.scroll.as_ref().is_some_and(|s| s.id == list))
            })
            .map(|node| node.bounds[3]);
        Ok(Probed::Done(viewport.and_then(|viewport| {
            crate::layout::list_layout::row_offset(&self.lists, &list, index, viewport)
                .map(|offset| (list, offset))
        })))
    }
}

/// One slice of an off-screen row search.
pub(crate) enum Probed {
    /// The row's list scroll id and offset, or `None` when no off-screen row holds it.
    Done(Option<(String, f32)>),
    /// Rows remain unsearched; the next call resumes.
    More,
}

/// Which handler an input report calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputKind {
    Pointer,
    Pinch,
    Wheel,
}
