use super::*;

impl ViewSession {
    /// A typed Logic state write, already checked against its connection on the way in.
    pub fn write_state(
        &mut self,
        write: crate::session::state::StateWrite,
    ) -> Result<crate::session::state::StateUpdate, String> {
        let mut update = self.state.write(write)?;
        update.changed &= self.ready_to_render();
        Ok(update)
    }

    /// Called by native for a fresh Logic connection: the page starts over without state
    /// and its actions go to the new connection.
    pub fn begin_bridge(&mut self) -> Result<(), String> {
        self.reset()?;
        self.state = crate::session::state::StateReplica::default();
        self.connected = false;
        require_bounded_jobs()?;
        self.eval("__lingxiaConfigureActions(globalThis.__lingxiaActionCatalog)")?;
        self.connected = true;
        Ok(())
    }

    pub fn ready_to_render(&self) -> bool {
        self.state.data().is_some()
    }

    /// A typed message from Logic for this connection: a reply, stream or channel message for
    /// the runtime, or a request the page's players answer.
    pub fn receive_logic(
        &mut self,
        message: crate::session::logic::ToView,
    ) -> Result<crate::session::state::StateUpdate, String> {
        use crate::session::logic::{ToLogic, ToView, ViewRequest};
        if !self.connected {
            return Err("VIEW_BRIDGE: message outside a connection".into());
        }
        if let ToView::Request {
            id,
            request: ViewRequest::Video { player, command },
        } = &message
        {
            let outcome = self.video_request(player, command);
            return Ok(crate::session::state::StateUpdate {
                outbound: vec![ToLogic::Reply {
                    id: id.clone(),
                    outcome,
                }],
                ..Default::default()
            });
        }
        let changed = self.execute(|| {
            let ctx = &self.context;
            let fail = |e: rong::RongJSError| crate::engine::js_error(ctx, e);
            let frame = message.to_js(ctx).map_err(fail)?;
            ctx.global()
                .get::<_, crate::engine::JSFunc>("__lingxiaReceiveActionResponse")
                .and_then(|receive| receive.call::<_, bool>(None, (frame,)))
                .map_err(fail)
        })?;
        Ok(crate::session::state::StateUpdate {
            changed: changed && self.ready_to_render(),
            ..Default::default()
        })
    }

    /// A Logic message written as its frame.
    #[cfg(test)]
    pub(crate) fn receive_frame(
        &mut self,
        frame: &serde_json::Value,
    ) -> Result<crate::session::state::StateUpdate, String> {
        self.receive_logic(crate::session::logic::ToView::from_frame(frame))
    }

    /// Toast deadlines the overlays asked for since the last call: `(token, milliseconds)`.
    pub fn take_overlay_timers(&self) -> Result<Vec<(u64, u64)>, String> {
        let json: String = self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    "typeof __lingxiaTakeOverlayTimers === 'function' ? __lingxiaTakeOverlayTimers() : '[]'",
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        serde_json::from_str(&json).map_err(|e| e.to_string())
    }

    /// Whether a handler asked for `haptic()` since the last call.
    pub(crate) fn take_haptic(&self) -> Result<bool, String> {
        self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    "typeof __lingxiaTakeHaptic === 'function' && __lingxiaTakeHaptic()",
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }

    /// The keys the page's `useKeyCommand`s bind, when they changed since the last call.
    pub(crate) fn take_key_commands(&self) -> Result<Option<Vec<String>>, String> {
        let json: String = self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    "typeof __lingxiaTakeKeyCommands === 'function' ? __lingxiaTakeKeyCommands() : 'null'",
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        serde_json::from_str(&json).map_err(|e| e.to_string())
    }

    /// A key the page's newest `useKeyCommand` for it runs, as a handler; true when one ran.
    pub fn key_command(&mut self, key: &str) -> Result<bool, String> {
        let key = serde_json::to_string(key).map_err(|e| e.to_string())?;
        let call = format!(
            "typeof __lingxiaKeyCommand === 'function' && __lingxiaKeyCommand({key},{})",
            self.event_time()
        );
        self.send_loudness()?;
        let ran: bool = self.execute(|| {
            self.context
                .eval(Source::from_bytes(call.as_bytes()))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        self.take_handler_failure()?;
        Ok(ran)
    }

    /// Element ids the View asked to `reveal` since the last call: `(id, block_start)`.
    pub(crate) fn take_reveals(&self) -> Result<Vec<(String, bool)>, String> {
        let json: String = self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    "typeof __lingxiaTakeReveals === 'function' ? __lingxiaTakeReveals() : '[]'",
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        let raw: Vec<serde_json::Value> = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        Ok(raw
            .into_iter()
            .filter_map(|entry| match entry {
                serde_json::Value::String(id) => Some((id, false)),
                serde_json::Value::Object(map) => {
                    let id = map.get("id")?.as_str()?.to_string();
                    let block_start = map.get("block").and_then(|v| v.as_str()) == Some("start");
                    Some((id, block_start))
                }
                _ => None,
            })
            .collect())
    }

    /// `measureFrames` windows the View asked for since the last call: `(token, milliseconds)`.
    pub(crate) fn take_frame_measures(&self) -> Result<Vec<(u64, u64)>, String> {
        let json: String = self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    "typeof __lingxiaTakeFrameMeasures === 'function' ? __lingxiaTakeFrameMeasures() : '[]'",
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        serde_json::from_str(&json).map_err(|e| e.to_string())
    }

    /// Resolve the `measureFrames` window `token` with `stats`.
    pub(crate) fn frame_measured(
        &self,
        token: u64,
        stats: &serde_json::Value,
    ) -> Result<bool, String> {
        let json = serde_json::to_string(&stats.to_string()).map_err(|e| e.to_string())?;
        self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    format!("typeof __lingxiaFrameMeasured === 'function' && __lingxiaFrameMeasured({token}, JSON.parse({json}))").as_bytes(),
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }

    /// A close request for the innermost overlay that takes one; `reason` is a fixed name.
    pub fn escape(&self, reason: &'static str) -> Result<bool, String> {
        let script = format!(
            "typeof __lingxiaEscape === 'function' && __lingxiaEscape({})",
            serde_json::Value::from(reason)
        );
        self.execute(|| {
            self.context
                .eval(Source::from_bytes(script.as_bytes()))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }

    /// The page was covered or left inside the app: what a tap outside would close, closes (the
    /// View's picker, light-dismiss popovers and hints); dialogs and manual popovers stay.
    pub fn page_left(&self) -> Result<bool, String> {
        self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    "typeof __lingxiaPageLeft === 'function' && __lingxiaPageLeft()",
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }

    /// Open the View's own picker for a date or time editor: `{identity, kind, value, min, max, step}`.
    pub fn open_view_picker(&self, request: &serde_json::Value) -> Result<bool, String> {
        let request = serde_json::to_string(&request.to_string()).map_err(|e| e.to_string())?;
        self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    format!("typeof __lingxiaOpenPicker === 'function' && __lingxiaOpenPicker(JSON.parse({request}))").as_bytes(),
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }

    /// A key for the open picker (`ArrowUp`, `PageDown`, `Enter`, `Escape`, a digit); true when used.
    pub fn view_picker_key(&self, key: &str) -> Result<bool, String> {
        let key = serde_json::to_string(key).map_err(|e| e.to_string())?;
        self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    format!(
                        "typeof __lingxiaPickerKey === 'function' && __lingxiaPickerKey({key})"
                    )
                    .as_bytes(),
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }

    /// Close the View's picker if it is open on `identity`; true when it was.
    pub fn close_view_picker_on(&self, identity: &str) -> Result<bool, String> {
        let identity = serde_json::to_string(identity).map_err(|e| e.to_string())?;
        self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    format!(
                        "typeof __lingxiaPickerIdentity === 'function' && __lingxiaPickerIdentity() === {identity} && (__lingxiaClosePicker(), true)"
                    )
                    .as_bytes(),
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }

    /// Choices the picker made since the last call.
    pub(crate) fn take_view_picker_results(&self) -> Result<Vec<PickerChoice>, String> {
        let json: String = self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    "typeof __lingxiaTakePickerResults === 'function' ? __lingxiaTakePickerResults() : '[]'",
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        serde_json::from_str(&json).map_err(|e| e.to_string())
    }

    /// An interest delay ran out for the `nth` trigger of hint `target`: show or hide it. True when it changed.
    pub fn interest(&self, target: &str, nth: usize, show: bool) -> Result<bool, String> {
        let target = serde_json::to_string(target).map_err(|e| e.to_string())?;
        self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    format!(
                        "typeof __lingxiaInterest === 'function' && __lingxiaInterest({target}, {nth}, {show})"
                    )
                    .as_bytes(),
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }

    /// A press landed away from these open hints: every other open hint closes. True when one did.
    pub fn dismiss_hints(&self, keep: &[String]) -> Result<bool, String> {
        let keep = serde_json::to_string(keep).map_err(|e| e.to_string())?;
        self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    format!(
                        "typeof __lingxiaDismissHints === 'function' && __lingxiaDismissHints({keep})"
                    )
                    .as_bytes(),
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }

    /// A `closeAfter` popover's time ran out; true when it closed one still open.
    pub fn close_after(&self, id: &str) -> Result<bool, String> {
        let id = serde_json::to_string(id).map_err(|e| e.to_string())?;
        self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    format!(
                        "typeof __lingxiaCloseAfter === 'function' && __lingxiaCloseAfter({id})"
                    )
                    .as_bytes(),
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }

    /// A toast deadline passed; true when it hid the toast still showing.
    pub fn overlay_timer(&self, token: u64) -> Result<bool, String> {
        self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    format!("__lingxiaOverlayTimer({token})").as_bytes(),
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }

    pub fn configure_actions(&self, metadata: &serde_json::Value) -> Result<(), String> {
        require_bounded_jobs()?;
        let json = serde_json::to_string(&metadata.to_string()).map_err(|e| e.to_string())?;
        self.eval(&format!("__lingxiaConfigureActions(JSON.parse({json}))"))
    }

    pub fn request_leave(&self, reason: &str) -> Result<(), String> {
        if !matches!(reason, "back" | "back:root" | "home") {
            return Err("VIEW_LEAVE: invalid reason".into());
        }
        let encoded = serde_json::to_string(reason).map_err(|e| e.to_string())?;
        self.eval(&format!("__lingxiaRequestLeave({encoded})"))
    }

    pub fn has_local_updates(&self) -> Result<bool, String> {
        self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    "typeof __lingxiaHasLocalUpdates === 'function' && __lingxiaHasLocalUpdates()",
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }

    /// What the View queued for Logic since the last call, walked out of the isolate in order.
    pub fn take_action_requests(&self) -> Result<Vec<crate::session::logic::ToLogic>, String> {
        self.execute(|| {
            let queued: crate::engine::JSArray = self
                .context
                .eval(Source::from_bytes("__lingxiaTakeViewEvents()"))
                .map_err(|e| crate::engine::js_error(&self.context, e))?;
            let len = queued.len().map_err(|e| e.to_string())?;
            (0..len)
                .map(|index| {
                    queued
                        .get_value(index)
                        .and_then(crate::session::logic::ToLogic::from_js)
                        .map_err(|e| crate::engine::js_error(&self.context, e))
                })
                .collect()
        })
    }

    pub fn take_action_errors(&self) -> Result<Vec<String>, String> {
        self.execute(|| {
            self.context
                .eval(Source::from_bytes("__lingxiaTakeActionErrors()"))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }

    /// Tells the runtime whether handler failures are loud, when that changed.
    pub(crate) fn send_loudness(&self) -> Result<(), String> {
        if self.loud_sent.get() == Some(self.loud) {
            return Ok(());
        }
        let call = format!("__lingxiaSetLoudFailures({})", self.loud);
        self.execute(|| {
            self.context
                .eval::<()>(Source::from_bytes(call.as_bytes()))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        self.loud_sent.set(Some(self.loud));
        Ok(())
    }

    /// An event handler's promise that rejected, as the error its sync throw would have been.
    pub fn take_handler_failure(&self) -> Result<(), String> {
        let failure: String = self.execute(|| {
            self.context
                .eval(Source::from_bytes("__lingxiaTakeHandlerFailure()"))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        if failure.is_empty() {
            Ok(())
        } else {
            Err(failure)
        }
    }

    /// Call page action `name` with `payload` as the View would; its outcome arrives through
    /// [`Self::take_automation_results`] once Logic answers.
    pub fn automation_action(
        &self,
        call: u64,
        name: &str,
        payload: Option<&serde_json::Value>,
    ) -> Result<bool, String> {
        let name = serde_json::to_string(name).map_err(|e| e.to_string())?;
        let payload = match payload {
            Some(payload) => {
                let json =
                    serde_json::to_string(&payload.to_string()).map_err(|e| e.to_string())?;
                format!("JSON.parse({json})")
            }
            None => "undefined".into(),
        };
        self.eval(&format!(
            "__lingxiaAutomationAction({call}, {name}, {payload})"
        ))?;
        Ok(true)
    }

    /// Settled automation action calls: `(call, value or "CODE: message")`.
    pub fn take_automation_results(&self) -> Result<Vec<AutomationOutcome>, String> {
        let json: String = self.execute(|| {
            self.context
                .eval(Source::from_bytes(
                    "typeof __lingxiaTakeAutomationResults === 'function' ? __lingxiaTakeAutomationResults() : '[]'",
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        let entries: Vec<serde_json::Value> =
            serde_json::from_str(&json).map_err(|e| e.to_string())?;
        Ok(entries
            .into_iter()
            .filter_map(|entry| {
                let call = entry["call"].as_u64()?;
                Some(match entry.get("error") {
                    Some(error) => (
                        call,
                        Err(format!(
                            "{}: {}",
                            error["code"].as_str().unwrap_or("VIEW_ACTION"),
                            error["message"].as_str().unwrap_or_default()
                        )),
                    ),
                    None => (call, Ok(entry["value"].clone())),
                })
            })
            .collect())
    }

    /// The page's current `view.data`, as Logic last set it.
    pub fn automation_data(&self) -> serde_json::Value {
        self.state
            .data()
            .cloned()
            .unwrap_or(serde_json::Value::Null)
    }

    pub fn receive_action_response(&self, frame: &serde_json::Value) -> Result<bool, String> {
        self.execute(|| {
            let ctx = &self.context;
            let fail = |e: rong::RongJSError| crate::engine::js_error(ctx, e);
            let frame = crate::session::js_tree::to_js(ctx, frame).map_err(fail)?;
            ctx.global()
                .get::<_, crate::engine::JSFunc>("__lingxiaReceiveActionResponse")
                .and_then(|receive| receive.call::<_, bool>(None, (frame,)))
                .map_err(fail)
        })
    }
}

/// A settled automation call: its id and the action's value or `CODE: message`.
pub type AutomationOutcome = (u64, Result<serde_json::Value, String>);

// Page actions resolve through microtasks; an unbounded continuation would hang the worker.
fn require_bounded_jobs() -> Result<(), String> {
    if crate::engine::supports(crate::engine::Feature::BoundedJobs) {
        Ok(())
    } else {
        Err("VIEW_ACTION: this engine cannot bound View microtasks".into())
    }
}

/// One choice of the View's picker: the control's native identity and its value, `None` for a
/// cancel; a select's choice carries its option index.
#[derive(serde::Deserialize)]
pub(crate) struct PickerChoice {
    pub identity: String,
    pub value: Option<String>,
    pub index: Option<usize>,
}
