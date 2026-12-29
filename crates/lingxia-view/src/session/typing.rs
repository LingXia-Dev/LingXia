//! The input method can still be typing into the connection a render retires.
use super::ViewSession;
use super::editing::EditSource;
use crate::interaction::input_state::Inputs;
use crate::text::caret::{Act, Toward, Unit};
use crate::text::input::{Edit, OffsetUnit, Snapshot, byte_offset};
use std::time::Instant;

/// The seconds [`ViewSession::resolve_typing_focus`] may take, below zero when it took more. A page
/// slower than the typing would fall further behind with every letter if each one rendered it.
pub(super) struct Checks {
    left: f64,
    at: Instant,
}

impl Checks {
    const MOST: f64 = 0.1;
    /// The part of the time that passes.
    const SHARE: f64 = 0.08;

    pub(super) fn new() -> Self {
        Self {
            left: Self::MOST,
            at: Instant::now(),
        }
    }

    fn passed(&mut self, now: Instant) -> f64 {
        let passed = now.saturating_duration_since(self.at).as_secs_f64();
        self.at = now;
        passed
    }

    fn allowed(&mut self, now: Instant) -> bool {
        self.left = (self.left + self.passed(now) * Self::SHARE).min(Self::MOST);
        self.left > 0.0
    }

    fn took(&mut self, now: Instant) {
        self.left -= self.passed(now);
    }

    #[cfg(test)]
    pub(super) fn exhaust(&mut self) {
        self.left = f64::NEG_INFINITY;
    }
}

#[derive(Default)]
pub(super) struct Typing {
    pub(super) pending: Option<u64>,
    handoff: Option<Handoff>,
}

struct Handoff {
    source: String,
    token: u64,
    destination: u64,
    generation: u64,
    secure: bool,
    // The run ending at the caret belongs to this keyboard. Nothing before it does.
    run: std::ops::Range<u32>,
    preedit: Option<u32>,
    selected: bool,
    // Only the suffix of a candidate can still change in this editor.
    prefix: String,
    foreign_range: bool,
}

impl Typing {
    pub(super) fn committed(&mut self, before: &Inputs, after: &Inputs, generation: u64) {
        let pending = self.pending.take();
        let Some((target, destination, secure)) = after.connection() else {
            self.handoff = None;
            return;
        };
        if let Some(handoff) = &mut self.handoff
            && handoff.destination == destination
            && (!handoff.secure || secure)
        {
            handoff.secure |= secure;
            if before.text_changes != after.text_changes {
                handoff.forget_run();
            }
            return;
        }
        let previous = self.handoff.take();
        if let Some((id, token, password)) = before.connection()
            && pending == Some(token)
            && id != target
            && token != destination
            && (!password || secure)
        {
            if let Some(mut handoff) = previous.filter(|h| h.destination == token) {
                if handoff.secure && !secure {
                    return;
                }
                // Keep the original connection and its first reconciliation deadline.
                if let Some(start) = handoff.preedit
                    && let Some(suffix) = before.text_between(id, [start, handoff.run.end])
                {
                    handoff.prefix.push_str(&suffix);
                }
                handoff.forget_run();
                handoff.destination = destination;
                handoff.secure |= secure;
                self.handoff = Some(handoff);
                return;
            }
            self.handoff = Some(Handoff {
                source: id.to_owned(),
                token,
                destination,
                generation,
                secure,
                run: 0..0,
                preedit: None,
                selected: false,
                prefix: before.composition(id).unwrap_or_default().to_owned(),
                foreign_range: false,
            });
        }
    }
}

fn types(edit: &Edit) -> bool {
    matches!(edit, Edit::Replace { .. } | Edit::DeleteSurrounding { .. })
        || matches!(edit, Edit::Move(motion) if motion.act == Act::Delete)
}

fn typing_source(edits: &[Edit]) -> EditSource {
    if edits.iter().any(|edit| match edit {
        Edit::Replace { text, .. } => !text.is_empty(),
        Edit::FinishComposition => true,
        _ => false,
    }) {
        EditSource::Typing
    } else {
        EditSource::Direct
    }
}

impl ViewSession {
    pub(super) fn typing_target(
        &self,
        id: &str,
        token: u64,
        reconciled: u64,
    ) -> Option<(&str, u64)> {
        let (target, current, secure) = self.inputs.connection()?;
        if self.inputs.valid(id, token)
            || self.typing.handoff.as_ref().is_some_and(|h| {
                h.accepts(id, token, reconciled)
                    && current == h.destination
                    && (!h.secure || secure)
            })
        {
            Some((target, current))
        } else {
            None
        }
    }

    pub(super) fn check_typing_focus(
        &mut self,
        id: &str,
        token: u64,
        reconciled: u64,
        returning: bool,
    ) -> Result<(), String> {
        if let Some(pending) = self.typing.pending
            && let Some((target, current)) = self.typing_target(id, token, reconciled)
            && pending == current
        {
            let target = target.to_owned();
            if returning {
                // The final word can change which keys the editor lists.
                self.resolve_typing_focus(None)?;
                // The trial consumed the change before the host could drain it.
                self.input_rebuild = true;
            } else if self.typing_checks.allowed(Instant::now()) {
                self.resolve_typing_focus(Some(&target))?;
                self.typing_checks.took(Instant::now());
            }
        }
        Ok(())
    }

    pub(super) fn platform_edits(
        &mut self,
        token: u64,
        id: &str,
        edits: &[Edit],
        reconciled: u64,
        named: bool,
    ) -> Result<Option<crate::InputReply>, String> {
        // A caret or an empty edit is no letter another editor could miss.
        if edits.iter().any(types) {
            self.check_typing_focus(id, token, reconciled, false)?;
        }
        // All adapters replace the entire named field for automation, including when it is empty.
        let named = named
            || (edits.iter().any(|e| matches!(e, Edit::SelectAll))
                && edits.iter().any(|e| matches!(e, Edit::Replace { .. })));
        if self.inputs.valid(id, token) {
            // A request on the live connection retires its predecessor. The focus move
            // this connection asked for still awaits the render, even across empty edits.
            self.typing.handoff = None;
            let source = if named {
                self.typing.pending = None;
                EditSource::Direct
            } else {
                typing_source(edits)
            };
            return self.edits(token, id, edits, false, source);
        }

        if named {
            return Ok(None);
        }
        let mut reply = None;
        let mut correction = false;
        for (index, edit) in edits.iter().enumerate() {
            if index > 0 {
                self.check_typing_focus(id, token, reconciled, false)?;
            }
            if correction && matches!(edit, Edit::Replace { .. }) {
                correction = false;
                continue;
            }
            let Some((target, current)) = self.typing_target(id, token, reconciled) else {
                return Ok(None);
            };
            let target = target.to_owned();
            let state = self.inputs.reply(&target, false).state;
            let Some(mut handoff) = self.typing.handoff.take() else {
                return Ok(None);
            };
            let next = handoff.translate(self, &target, &state, edit)?;
            let Some(next) = next else {
                self.typing.handoff = Some(handoff);
                // A keyboard can correct a word with a delete and replacement in one batch.
                correction |= matches!(edit, Edit::DeleteSurrounding { .. });
                continue;
            };
            let changes = self.text_changes();
            self.set_host_behind(false);
            let source = typing_source(&next);
            let Some(answer) = self.edits(current, &target, &next, false, source)? else {
                return Ok(None);
            };
            if changes == self.text_changes() {
                handoff.record(&state, &answer.state);
            } else {
                handoff.forget_run();
            }
            self.typing.handoff = Some(handoff);
            reply = Some(answer);
        }
        Ok(reply)
    }
}

impl Handoff {
    fn accepts(&self, id: &str, token: u64, reconciled: u64) -> bool {
        token == self.token && id == self.source && reconciled < self.generation
    }

    fn forget_run(&mut self) {
        self.run = 0..0;
        self.preedit = None;
    }

    fn translate(
        &mut self,
        session: &mut ViewSession,
        id: &str,
        state: &Snapshot,
        edit: &Edit,
    ) -> Result<Option<Vec<Edit>>, String> {
        let [a, b] = state.selection;
        if a != b || b != self.run.end {
            self.forget_run();
        }
        let mut next = Vec::new();
        match edit {
            Edit::FinishComposition => {
                self.preedit = None;
                self.prefix.clear();
                self.foreign_range = false;
            }
            Edit::SelectAll => self.selected = true,
            Edit::Selection { anchor, focus } => self.selected = anchor != focus,
            Edit::Composition { start, end } => {
                self.foreign_range = start != end;
                self.prefix.clear();
                self.preedit = None;
            }
            Edit::Replace {
                text, composing, ..
            } => {
                let candidate = text.strip_prefix(&self.prefix).map(str::to_owned);
                if !composing {
                    self.prefix.clear();
                }
                if self.selected || self.foreign_range {
                    self.selected = false;
                    self.foreign_range = *composing;
                    return Ok(None);
                }
                let Some(text) = candidate else {
                    if !composing {
                        self.preedit = None;
                    }
                    return Ok(None);
                };
                // A later candidate replaces only the plain letters of the previous one.
                let start = self.preedit.take().unwrap_or(a.min(b));
                if start < a && a == b {
                    next.push(Edit::Selection {
                        anchor: start,
                        focus: a,
                    });
                } else if text.is_empty() {
                    return Ok(None);
                }
                if *composing && !text.is_empty() {
                    self.preedit = Some(start);
                }
                next.push(Edit::Replace {
                    text,
                    cursor: 1,
                    composing: false,
                });
            }
            Edit::Move(m)
                if m.unit == Unit::Character
                    && m.act == Act::Delete
                    && m.toward == Toward::Back =>
            {
                let inputs = session.inputs.clone();
                if let Some(deletion) = session.caret_edit(&inputs, id, *m)?
                    && self.within(&deletion, state)
                {
                    next.push(edit.clone());
                }
            }
            Edit::DeleteSurrounding { .. } if self.within(edit, state) => next.push(edit.clone()),
            _ => {}
        }
        Ok((!next.is_empty()).then_some(next))
    }

    fn within(&self, edit: &Edit, state: &Snapshot) -> bool {
        let Edit::DeleteSurrounding {
            before,
            after: 0,
            unit,
        } = *edit
        else {
            return false;
        };
        if self.selected
            || self.foreign_range
            || !self.prefix.is_empty()
            || before == 0
            || self.run.is_empty()
        {
            return false;
        }
        let (Ok(start), Ok(end)) = (
            byte_offset(&state.text, self.run.start),
            byte_offset(&state.text, self.run.end),
        ) else {
            return false;
        };
        let run = &state.text[start..end];
        match unit {
            OffsetUnit::CodePoint => before as usize <= run.chars().count(),
            OffsetUnit::Utf16 => (self.run.end - self.run.start)
                .checked_sub(before)
                .is_some_and(|at| byte_offset(run, at).is_ok()),
        }
    }

    fn record(&mut self, old: &Snapshot, new: &Snapshot) {
        let [a, b] = old.selection;
        let start = if self.run.is_empty() {
            a.min(b)
        } else {
            self.run.start
        };
        let end = new.selection[1];
        // A refusal or a rewrite must not give Backspace a claim on the field's own text.
        if new.selection[0] == end
            && start <= end
            && let (Ok(left), Ok(right), Ok(caret)) = (
                byte_offset(&old.text, start),
                byte_offset(&old.text, a.max(b)),
                byte_offset(&new.text, end),
            )
            && new.text[..caret].starts_with(&old.text[..left])
            && new.text[caret..] == old.text[right..]
        {
            self.run = start..end;
            self.preedit = self.preedit.filter(|from| *from < end);
        } else {
            self.forget_run();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_that_outrun_the_page_stop_until_their_time_is_made_up() {
        let mut checks = Checks::new();
        let mut now = checks.at;
        let ms = std::time::Duration::from_millis;
        assert!(checks.allowed(now));
        now += ms(300);
        checks.took(now);
        now += ms(2400);
        assert!(!checks.allowed(now), "200 ms too many, 192 made up");
        now += ms(200);
        assert!(checks.allowed(now));
        now += ms(60_000);
        assert!(checks.allowed(now));
        now += ms(110);
        checks.took(now);
        assert!(
            !checks.allowed(now),
            "a pause saves up no more than the start"
        );
    }
}
