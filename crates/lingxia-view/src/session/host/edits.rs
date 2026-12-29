//! Accessibility and automation edits reach the platform input method one at a
//! time. The platform says whether each applied; one whose editor is still
//! connecting is sent again shortly, and the next waits until a presented frame
//! shows the previous applied. An automation call that queued an edit settles
//! once a frame shows it, or with the reason it never will.
use super::Inner;
use crate::interaction::view::Effect;
use crate::platform::{EditOutcome, PlatformAdapter};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

/// Presented frames, or time when nothing presents, an applied edit may take to show.
const PATIENCE: u32 = 30;
const PATIENCE_TIME: Duration = Duration::from_millis(500);
/// A software rasterizer (Windows WARP) can spend most of [`PATIENCE_TIME`] on one frame.
const SOFTWARE_PATIENCE_TIME: Duration = Duration::from_millis(2_000);

fn patience_time() -> Duration {
    if crate::renderer::is_software_gpu() {
        SOFTWARE_PATIENCE_TIME
    } else {
        PATIENCE_TIME
    }
}
/// How soon an edit whose editor was connecting is offered again, and for how long.
const RETRY: Duration = Duration::from_millis(50);
const CONNECT_TIME: Duration = Duration::from_secs(3);
/// Sends of an applied edit that never shows before it is given up.
const ATTEMPTS: u32 = 4;

#[derive(Clone, Debug)]
struct Edit {
    identity: String,
    text: Option<String>,
    /// The editor's text when the edit was queued: if a presented frame shows a different value,
    /// the page's input handler transformed the edit and it must not be re-sent.
    before_text: Option<String>,
    start: i32,
    end: i32,
    sends: u32,
    /// Platform clock time of the first not-ready answer.
    waiting_since: Option<Duration>,
    /// The automation call this edit completes.
    call: Option<u64>,
    /// Automation's `fill`: an editor without the input method takes it in the core.
    fill: bool,
    /// The page heard this edit: a frame built after this input shows its answer.
    answered: Option<u64>,
}

#[derive(Debug, Default)]
pub(super) struct Edits {
    waiting: VecDeque<Edit>,
    /// Applied, not yet seen in a frame, and frames presented since.
    sent: Option<(Edit, u32)>,
    /// A not-ready edit waits for its retry.
    retrying: bool,
    /// Bumped per send to revoke its timers.
    serial: u64,
    /// An edit failed outright while the current call delivered it.
    failed: bool,
}

impl Edits {
    pub(super) fn named(&self) -> Option<(String, String)> {
        let (edit, _) = self.sent.as_ref()?;
        Some((edit.identity.clone(), edit.text.clone()?))
    }
}

impl Edit {
    fn shown_in(&self, node: &crate::scene::node::NodeSnapshot) -> bool {
        let Some(input) = &node.input else {
            return false;
        };
        let (text, selection) = match &input.edit {
            Some(edit) => (edit.text.as_str(), Some(edit.selection)),
            None => (input.value.as_str(), None),
        };
        match &self.text {
            Some(expected) => {
                text == expected
                    || self
                        .before_text
                        .as_deref()
                        .is_some_and(|before| text != before)
            }
            None if self.start < 0 => true,
            // An editor clamps a range past its text and may order a reversed one.
            None => selection.is_some_and(|[a, b]| {
                let length = text.encode_utf16().count() as u32;
                let [start, end] = [self.start, self.end].map(|at| (at as u32).min(length));
                [a, b] == [start, end] || [b, a] == [start, end]
            }),
        }
    }
}

impl<A: PlatformAdapter> Inner<A> {
    /// Take `EditText` effects into the queue; the rest go to the platform as they are.
    pub(super) fn queue_edits(self: &Arc<Self>, effects: &mut Vec<Effect>) {
        if !effects.iter().any(|e| matches!(e, Effect::EditText { .. })) {
            return;
        }
        {
            let mut main = self.main();
            let Some(snapshot) = main.snapshot.clone() else {
                effects.retain(|e| !matches!(e, Effect::EditText { .. }));
                return;
            };
            // The call that asked for these edits (a fill) settles when the last one shows.
            let call = main.act_call.take().map(|(call, _)| call);
            let fill = std::mem::take(&mut main.act_fill);
            // An earlier edit that failed since is not this call's.
            main.edits.failed = false;
            let queued = main.edits.waiting.len();
            effects.retain(|effect| {
                let Effect::EditText {
                    node,
                    text,
                    start,
                    end,
                } = effect
                else {
                    return true;
                };
                if let Some(node) = snapshot.frame.nodes.get(*node) {
                    let before_text = node.input.as_ref().map(|input| {
                        input
                            .edit
                            .as_ref()
                            .map(|edit| edit.text.clone())
                            .unwrap_or_else(|| input.value.clone())
                    });
                    main.edits.waiting.push_back(Edit {
                        identity: node.identity.to_string(),
                        text: text.clone(),
                        before_text,
                        start: *start,
                        end: *end,
                        sends: 0,
                        waiting_since: None,
                        call: None,
                        fill,
                        answered: None,
                    });
                }
                false
            });
            match main.edits.waiting.iter_mut().skip(queued).last() {
                Some(last) => last.call = call,
                None => main.act_call = call.map(|call| (call, String::new())),
            }
        }
        self.send_next_edit();
    }

    /// Whether an edit failed outright since the last call; clears the flag.
    pub(super) fn take_edit_failure(&self) -> bool {
        std::mem::take(&mut self.main().edits.failed)
    }

    /// A frame reached the screen: a shown edit lets the next one go, and a
    /// connecting editor may be ready now.
    pub(super) fn edits_presented(self: &Arc<Self>) {
        let unshown = {
            let mut main = self.main();
            let snapshot = main.snapshot.clone();
            let retrying = main.edits.retrying;
            let built_after = snapshot.as_ref().map_or(0, |s| s.input_serial);
            match main.edits.sent.as_mut() {
                None if retrying => {
                    main.edits.retrying = false;
                    None
                }
                None => return,
                Some((edit, frames)) => {
                    *frames += 1;
                    let node = snapshot.as_ref().and_then(|s| {
                        s.frame
                            .nodes
                            .iter()
                            .find(|node| node.identity == edit.identity && node.input.is_some())
                    });
                    // Only a handler that heard the edit could remove its field in reply.
                    let gone = node.is_none() && edit.answered.is_none();
                    let shown = node.is_none_or(|node| edit.shown_in(node));
                    if shown {
                        let call = edit.call;
                        let outcome = if gone {
                            Err(format!(
                                "E_EDIT_FAILED: {} left before the edit",
                                edit.identity
                            ))
                        } else {
                            Ok(serde_json::Value::Null)
                        };
                        main.edits.sent = None;
                        settle(&mut main, call, outcome);
                        None
                    } else {
                        let refused = edit.answered.is_some_and(|input| built_after >= input);
                        if !refused && *frames <= PATIENCE {
                            return;
                        }
                        main.edits.sent.take().map(|(edit, _)| (edit, refused))
                    }
                }
            }
        };
        self.edit_unshown(unshown);
    }

    /// The page's handlers ran for the edit that put `text` into `identity`, as input `input`.
    pub(super) fn edit_answered(&self, identity: &str, text: &str, input: u64) {
        if let Some((edit, _)) = self.main().edits.sent.as_mut()
            && edit.identity == identity
            && edit.text.as_deref() == Some(text)
        {
            edit.answered = Some(input);
        }
    }

    /// An applied edit that never showed is sent again, a few times, unless the page took it
    /// back: that one ends here, with the caret that was to follow it.
    fn edit_unshown(self: &Arc<Self>, unshown: Option<(Edit, bool)>) {
        if let Some((mut edit, refused)) = unshown {
            if refused {
                let mut main = self.main();
                let caret = main.edits.waiting.front().is_some_and(|next| {
                    edit.call.is_none() && next.text.is_none() && next.identity == edit.identity
                });
                let call = match caret {
                    true => main.edits.waiting.pop_front().and_then(|caret| caret.call),
                    false => edit.call,
                };
                let reason = format!(
                    "E_EDIT_REFUSED: the page took the text of {} back",
                    edit.identity
                );
                settle(&mut main, call, Err(reason));
            } else if edit.sends < ATTEMPTS {
                edit.answered = None;
                self.main().edits.waiting.push_front(edit);
            } else {
                self.adapter.warn(&format!(
                    "accessibility edit of {} never showed after {ATTEMPTS} sends",
                    edit.identity
                ));
                settle(
                    &mut self.main(),
                    edit.call,
                    Err(format!(
                        "E_EDIT_FAILED: {} never showed the edit",
                        edit.identity
                    )),
                );
            }
        }
        self.send_next_edit();
    }

    fn send_next_edit(self: &Arc<Self>) {
        loop {
            let (mut edit, index, serial) = {
                let mut main = self.main();
                if main.disposed {
                    main.edits = Edits::default();
                    return;
                }
                if main.edits.sent.is_some() || main.edits.retrying {
                    return;
                }
                let Some(snapshot) = main.snapshot.clone() else {
                    return;
                };
                let Some(mut edit) = main.edits.waiting.pop_front() else {
                    return;
                };
                // Nodes move between frames; an editor that left drops its edit.
                let Some(index) = snapshot
                    .frame
                    .nodes
                    .iter()
                    .position(|node| node.identity == edit.identity && node.input.is_some())
                else {
                    let reason = format!("E_EDIT_FAILED: {} left before the edit", edit.identity);
                    settle(&mut main, edit.call, Err(reason));
                    continue;
                };
                main.edits.serial += 1;
                let attributes = snapshot.frame.nodes[index]
                    .input
                    .as_ref()
                    .map(|input| &input.attributes);
                let picker = attributes.and_then(|a| a.picker.clone());
                if let Some(kind) = picker {
                    // A date or time editor takes no input method: the core applies the value
                    // as its picker's choice would, the same on every platform.
                    match edit.text.clone() {
                        // It has no caret to place.
                        None => settle(&mut main, edit.call, Ok(serde_json::Value::Null)),
                        Some(text)
                            if !text.is_empty()
                                && !crate::interaction::input_rules::iso(&text, &kind) =>
                        {
                            let reason = format!(
                                "E_EDIT_FAILED: {} takes an ISO {kind} ({}), not {text:?}",
                                edit.identity,
                                if kind == "date" {
                                    "YYYY-MM-DD"
                                } else {
                                    "HH:MM"
                                }
                            );
                            settle(&mut main, edit.call, Err(reason));
                        }
                        Some(text)
                            if let Some(bound) = crate::interaction::input_rules::outside(
                                &text,
                                attributes.and_then(|a| a.min.as_ref()),
                                attributes.and_then(|a| a.max.as_ref()),
                            ) =>
                        {
                            // A picker offers nothing past its bounds, so fill does not either.
                            let node = &snapshot.frame.nodes[index];
                            let name = if node.test_id.is_empty() {
                                edit.identity.clone()
                            } else {
                                format!("'{}'", node.test_id)
                            };
                            let reason = format!("E_EDIT_FAILED: {name} takes a {kind} {bound}");
                            settle(&mut main, edit.call, Err(reason));
                        }
                        Some(text) => {
                            let serial = main.edits.serial;
                            let identity = edit.identity.clone();
                            edit.sends += 1;
                            main.edits.sent = Some((edit, 0));
                            drop(main);
                            self.apply_in_session(serial, identity, text, true);
                            self.edit_timer(serial, patience_time());
                            return;
                        }
                    }
                    continue;
                }
                let node = &snapshot.frame.nodes[index];
                let connected = node
                    .input
                    .as_ref()
                    .is_some_and(|input| input.edit_token.is_some_and(|token| token > 0));
                if edit.fill
                    && !connected
                    && let Some(text) = edit.text.clone()
                {
                    // `fill` takes no focus: the core sets the text and no keyboard rises.
                    let serial = main.edits.serial;
                    let identity = edit.identity.clone();
                    edit.sends += 1;
                    main.edits.sent = Some((edit, 0));
                    drop(main);
                    self.apply_in_session(serial, identity, text, false);
                    self.edit_timer(serial, patience_time());
                    return;
                }
                (edit, index, main.edits.serial)
            };
            let outcome = self
                .adapter
                .edit_text(index, edit.text.as_deref(), edit.start, edit.end);
            match outcome {
                EditOutcome::Applied => {
                    edit.sends += 1;
                    self.main().edits.sent = Some((edit, 0));
                    self.edit_timer(serial, patience_time());
                    return;
                }
                EditOutcome::NotReady => {
                    let now = self.adapter.now();
                    let since = *edit.waiting_since.get_or_insert(now);
                    if now.saturating_sub(since) >= CONNECT_TIME {
                        self.adapter
                            .warn(&format!("editor {} never became ready", edit.identity));
                        let mut main = self.main();
                        main.edits.failed = true;
                        let reason = format!("E_EDIT_FAILED: {} never became ready", edit.identity);
                        settle(&mut main, edit.call, Err(reason));
                        continue;
                    }
                    {
                        let mut main = self.main();
                        main.edits.waiting.push_front(edit);
                        main.edits.retrying = true;
                    }
                    self.edit_timer(serial, RETRY);
                    return;
                }
                EditOutcome::Failed => {
                    let mut main = self.main();
                    main.edits.failed = true;
                    let reason = format!("E_EDIT_FAILED: {} refused the edit", edit.identity);
                    settle(&mut main, edit.call, Err(reason));
                    continue;
                }
            }
        }
    }

    /// Apply `text` to editor `identity` in the session (a picker's choice, or a fill), not
    /// through the input method; the sent edit settles when a frame shows it, or here when the
    /// editor is gone.
    fn apply_in_session(
        self: &Arc<Self>,
        serial: u64,
        identity: String,
        text: String,
        picker: bool,
    ) {
        let page = self.lifecycle.page();
        self.work(
            super::Guard::Page(page),
            move |inner, session| {
                session.typing = Default::default();
                session.input_serial += 1;
                let changed = if picker {
                    session.close_view_picker_on(&identity)?;
                    session.choose_editor_value(&identity, text)?
                } else {
                    session.fill_editor(&identity, text)?
                };
                let update = if changed {
                    inner.drained(session)?
                } else {
                    None
                };
                Ok((changed, update, session.input_serial()))
            },
            move |inner, result| {
                let failure = match result {
                    Some(Ok((true, update, input))) => {
                        {
                            let mut main = inner.main();
                            if main.edits.serial == serial
                                && let Some((edit, _)) = main.edits.sent.as_mut()
                            {
                                edit.answered = Some(input);
                            }
                        }
                        if let Some((connection, update)) = update {
                            inner.publish(connection, update);
                        }
                        if !inner.main().disposed && inner.lifecycle.is_current_page(page) {
                            inner.main().dirty = true;
                            inner.schedule();
                        }
                        None
                    }
                    Some(Ok((false, ..))) => Some("left before the edit".to_owned()),
                    Some(Err(error)) => Some(error),
                    None => Some("left with its page".to_owned()),
                };
                let Some(failure) = failure else { return };
                {
                    let mut main = inner.main();
                    if main.edits.serial != serial {
                        return;
                    }
                    if let Some((edit, _)) = main.edits.sent.take() {
                        let reason = format!("E_EDIT_FAILED: {} {failure}", edit.identity);
                        settle(&mut main, edit.call, Err(reason));
                    }
                }
                inner.send_next_edit();
            },
        );
    }

    /// Frames stop when nothing changes; time moves a pending edit along.
    fn edit_timer(self: &Arc<Self>, serial: u64, delay: Duration) {
        self.after(delay, move |host| {
            let unshown = {
                let mut main = host.main();
                if main.edits.serial != serial {
                    return;
                }
                main.edits.retrying = false;
                main.edits.sent.take().map(|(edit, _)| (edit, false))
            };
            host.edit_unshown(unshown);
        });
    }
}

/// Report automation call `call`, if one waits on this edit.
fn settle<F>(
    main: &mut super::Main<F>,
    call: Option<u64>,
    outcome: Result<serde_json::Value, String>,
) {
    if let Some(call) = call
        && let Some(slot) = main.automation_calls.get_mut(&call)
    {
        *slot = Some(outcome);
    }
}

#[cfg(test)]
mod tests {
    use super::Edit;

    #[test]
    fn a_selection_the_editor_clamped_or_reordered_counts_as_shown() {
        let module = crate::session::tests::source(
            "function render(){return h('input',{value:'hello',autoFocus:true,'aria-label':'Name'})}",
        );
        let mut page = crate::ViewSession::new(&module).unwrap();
        let mut node = page.layout(200, 100, 1.0).unwrap().nodes[0].clone();
        let shown = |node: &crate::scene::node::NodeSnapshot, start, end| {
            Edit {
                identity: String::new(),
                text: None,
                before_text: None,
                start,
                end,
                sends: 0,
                waiting_since: None,
                call: None,
                fill: false,
                answered: None,
            }
            .shown_in(node)
        };
        let mut select = |range: [u32; 2]| {
            node.input
                .as_mut()
                .unwrap()
                .edit
                .as_mut()
                .unwrap()
                .selection = range;
            node.clone()
        };
        assert!(shown(&select([1, 3]), 1, 3));
        assert!(shown(&select([1, 3]), 3, 1), "reversed and reordered");
        assert!(shown(&select([3, 1]), 3, 1));
        assert!(shown(&select([2, 5]), 2, 99), "past the end and clamped");
        assert!(!shown(&select([1, 3]), 1, 4));
    }
}
