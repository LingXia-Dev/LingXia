//! Input typed behind a key the page took. The key's handler may move the focus, so what follows
//! waits with the platform until the frame with the handler's result is shown and its editor is
//! connected.
use super::Inner;
use super::dispatch::{Activation, Shows};
use crate::interaction::view::Key;
use crate::platform::{Hold, PlatformAdapter};
use crate::session::input_protocol::last_of;
use crate::session::lifecycle::PageTicket;
use std::sync::Arc;
use std::time::Duration;

/// How long input waits for a frame that does not come. A handler that runs, or its frame being
/// built, waits as long as it takes: the worker runs nothing typed before it is done, and letters
/// let go meanwhile would reach the editor the focus leaves. Two of these in a row with nothing at
/// work end the wait: one may fall between the handler and its frame, or before the frame shows.
const LONGEST: Duration = Duration::from_secs(1);

#[derive(Default)]
pub(super) struct KeyHold {
    holding: bool,
    /// Handlers that have not run.
    running: u32,
    /// The result shows in a frame after this flight.
    after: Option<u64>,
    /// Tells a wait from the ones before it.
    serial: u64,
}

impl<A: PlatformAdapter> Inner<A> {
    /// Run what a key pressed in an editor does. `then` follows on the main thread, before
    /// anything typed behind the key.
    pub(super) fn activate_key(
        self: &Arc<Self>,
        page: PageTicket,
        event: bool,
        activation: Activation,
        then: impl FnOnce(&Arc<Self>) + Send + 'static,
    ) {
        self.await_handler();
        self.activate_reporting(
            page,
            false,
            String::new(),
            event,
            activation,
            move |inner, shows| {
                then(inner);
                inner.handler_ran(shows);
            },
        );
    }

    fn await_handler(self: &Arc<Self>) {
        self.hold_input();
        self.main().key_hold.running += 1;
    }

    pub(super) fn handler_ran(&self, shows: Shows) {
        {
            let mut main = self.main();
            if shows != Shows::Nowhere {
                let flight = main.next_flight - u64::from(shows == Shows::Here);
                main.key_hold.after = main.key_hold.after.max(Some(flight));
            }
            main.key_hold.running = main.key_hold.running.saturating_sub(1);
        }
        self.settle_input();
    }

    /// Hold input behind an edit that may run a handler or move focus. [`Self::handler_ran`] ends the wait.
    pub(super) fn hold_request(self: &Arc<Self>, request: &str) -> bool {
        // Most requests are a letter: read here only what may be one of these.
        let may = [
            "\"move\"",
            "\"returnKey\"",
            "\"deleteSurrounding\"",
            "\"undo\"",
            "\"redo\"",
            "\"copy\"",
            "\"cut\"",
            "\"selectAll\"",
        ];
        if !may.iter().any(|part| request.contains(part))
            && (!request.contains("\"submit\"") || request.contains("\"submit\":false"))
        {
            return false;
        }
        let request: serde_json::Value = serde_json::from_str(request).unwrap_or_default();
        let Some(identity) = request["identity"].as_str() else {
            return false;
        };
        let holds = {
            let main = self.main();
            // Typing ahead of Return may have built a different editor with its own keys.
            let submit = request["submit"] == true;
            let return_edits = if submit { 0 } else { 1 };
            let holds_return = || {
                main.interaction.hears_key(identity, Key::Activate)
                    || main.interaction.holds_return(identity, submit)
                    || main.inputs_in_flight > 0
                    || request["edits"]
                        .as_array()
                        .is_some_and(|edits| edits.len() > return_edits)
                    || main
                        .snapshot
                        .as_ref()
                        .is_some_and(|frame| frame.input_serial < main.replied_input)
            };
            (submit && holds_return())
                || last_of(&request["edits"]).is_some_and(|edit| match edit.key() {
                    Some(Key::Activate) => holds_return(),
                    Some(key) => main.interaction.hears_key(identity, key),
                    // What is typed behind a cut comes after the text it removes.
                    None => {
                        edit.copy() == Some(true) || main.interaction.hears_command(identity, &edit)
                    }
                })
        };
        if holds {
            self.await_handler();
        }
        holds
    }

    /// Whether an editor has the focus in the shown frame.
    pub(super) fn editing(&self) -> bool {
        self.main().interaction.editing()
    }

    /// Whether typed input waits behind a key.
    pub(super) fn holds_input(&self) -> bool {
        self.main().key_hold.holding
    }

    pub(super) fn hold_input(self: &Arc<Self>) {
        let serial = {
            let hold = &mut self.main().key_hold;
            if std::mem::replace(&mut hold.holding, true) {
                return;
            }
            hold.serial += 1;
            hold.serial
        };
        self.adapter.hold_input(Hold::Begin);
        self.limit_hold(serial, false);
    }

    /// `idle`: nothing was at work when the last of these ended.
    fn limit_hold(self: &Arc<Self>, serial: u64, idle: bool) {
        self.after(LONGEST, move |inner| {
            let working = {
                let main = inner.main();
                let hold = &main.key_hold;
                if !hold.holding || hold.serial != serial {
                    return;
                }
                let awaits = hold
                    .after
                    .is_some_and(|after| main.presented_flight <= after);
                hold.running > 0 || (awaits && main.in_flight.is_some())
            };
            if working || !idle {
                return inner.limit_hold(serial, !working);
            }
            log::warn!(
                target: "lingxia_view",
                "no frame showed what a key's handler did for {} ms: input typed behind it goes on",
                2 * LONGEST.as_millis()
            );
            inner.end_hold(Hold::End);
        });
    }

    /// Let the input go once the handlers ran, their frame is shown and no focus is on its way.
    pub(super) fn settle_input(&self) {
        let settled = {
            let main = self.main();
            let hold = &main.key_hold;
            hold.holding
                && hold.running == 0
                && hold
                    .after
                    .is_none_or(|flight| main.presented_flight > flight)
                && !main.interaction.focus_pending()
        };
        if settled {
            self.end_hold(Hold::End);
        }
    }

    /// The page ended or left the screen: what waits is gone with it.
    pub(super) fn drop_held_input(&self) {
        self.end_hold(Hold::Drop);
    }

    fn end_hold(&self, end: Hold) {
        {
            let hold = &mut self.main().key_hold;
            // A handler still running finds no wait to end.
            *hold = KeyHold {
                serial: hold.serial,
                running: hold.running,
                ..KeyHold::default()
            };
        }
        self.adapter.hold_input(end);
    }

    /// An editor's `keys` heard `key` and let it pass: what is not the editor's own part follows
    /// here, as for an unlisted key.
    pub(super) fn editor_key_left(
        self: &Arc<Self>,
        key: Key,
        repeat: Option<bool>,
        page: PageTicket,
    ) {
        let (handled, effects) = self.main().interaction.editor_key_left(key, repeat, page);
        self.deliver(effects);
        if !handled {
            self.adapter.editor_key_left(key);
        }
    }
}
