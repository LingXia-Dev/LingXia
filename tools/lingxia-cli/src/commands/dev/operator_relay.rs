//! `session.operator.*`: answered by the dev session itself and never relayed
//! to the runtime. Each method is accepted only from the peer the allowlist
//! names; a wrong peer is refused before its params are read.

use super::super::operator::present::Presentations;
use super::super::operator::{DialogOperator, ENSURE_MAX, OperatorError};
use super::DevServerState;
use lingxia_control_protocol::dev_session::{DevSessionMessage, capabilities};
use lingxia_control_protocol::methods::session::operator::{self as method, Peer, code};
use lingxia_control_protocol::presentation::{OperatorPresentation, WireError};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

/// An `ensure` without its own bound waits for a start this long.
const ENSURE_TIMEOUT: Duration = Duration::from_secs(30);

/// Who asked: a client, or one runtime connection.
#[derive(Debug, Clone, Copy)]
pub(super) enum Caller {
    Client,
    Runtime {
        id: u64,
        /// It came in through the session's `adb reverse`, so from the phone
        /// the operator drives; a Wi-Fi connection may be another device.
        over_usb: bool,
    },
}

fn error(id: String, error: OperatorError) -> DevSessionMessage {
    let message = error.to_string();
    DevSessionMessage::error(id, error.code, message)
}

fn string<'a>(params: &'a Option<Value>, name: &str) -> Result<&'a str, OperatorError> {
    params
        .as_ref()
        .and_then(|params| params.get(name))
        .and_then(Value::as_str)
        .ok_or_else(|| OperatorError::new("usage", format!("`{name}` is required")))
}

impl DevServerState {
    /// This session's operator; a platform without one answers `unavailable`.
    pub(super) fn operator(&self) -> Arc<DialogOperator> {
        Arc::clone(
            self.operator
                .get_or_init(|| Arc::new(DialogOperator::new("this platform", None))),
        )
    }

    fn presentations(&self) -> Arc<Presentations> {
        Arc::clone(
            self.presentations
                .get_or_init(|| Presentations::new(self.operator())),
        )
    }

    pub(super) fn operator_reply(
        &self,
        caller: Caller,
        id: String,
        method_name: &str,
        params: Option<Value>,
    ) -> DevSessionMessage {
        let peer = match caller {
            Caller::Client => Peer::Client,
            Caller::Runtime { .. } => Peer::Runtime,
        };
        if !method::allows(method_name, peer) {
            let who = match peer {
                Peer::Client => "a client",
                Peer::Runtime => "the app",
            };
            return error(
                id,
                OperatorError::new(
                    "permission",
                    format!("{method_name} is not answered for {who}"),
                ),
            );
        }
        let operator = self.operator();
        let result = match method_name {
            method::DOCTOR => Ok(serde_json::to_value(operator.doctor()).unwrap_or_default()),
            method::SNAPSHOT => operator.snapshot(),
            method::CLICK => string(&params, "ref").and_then(|reference| operator.click(reference)),
            method::FILL => string(&params, "ref").and_then(|reference| {
                let text = string(&params, "text")?;
                operator.fill(reference, text)
            }),
            method::DISMISS => operator.dismiss(),
            _ if !self.runtime_has(capabilities::SYSTEM_DIALOGS_SHOWN) => Err(OperatorError::new(
                "unsupported",
                "the app does not answer shown system dialogs, so the dev session drives none for it",
            )),
            method::ENSURE => string(&params, "runId").and_then(|run_id| {
                let Caller::Runtime {
                    id: runtime,
                    over_usb,
                } = caller
                else {
                    unreachable!("the allowlist admits only the runtime");
                };
                if !over_usb {
                    return Err(OperatorError::new(
                        code::UNAVAILABLE,
                        "the app is not connected through the USB phone the dialog operator drives",
                    ));
                }
                if !self.runtime_is(runtime) {
                    return Err(OperatorError::new(
                        code::TOKEN_STALE,
                        "this connection of the app was replaced; its runs hold nothing",
                    ));
                }
                if !self.is_active_run(run_id) {
                    return Err(OperatorError::new(
                        code::RUN_UNKNOWN,
                        format!("{run_id} is not a test run this session admitted"),
                    ));
                }
                let timeout = params
                    .as_ref()
                    .and_then(|params| params.get("timeoutMs"))
                    .and_then(Value::as_u64)
                    .map_or(ENSURE_TIMEOUT, Duration::from_millis)
                    .min(ENSURE_MAX);
                let doctor = operator.ensure(run_id, runtime, timeout)?;
                // The run or its connection may have ended while the operator started.
                if !self.is_active_run(run_id) || !self.runtime_is(runtime) {
                    operator.release_run(run_id, Some(runtime));
                    return Err(OperatorError::new(
                        code::TOKEN_STALE,
                        format!("{run_id} ended while the dialog operator started"),
                    ));
                }
                Ok(serde_json::to_value(doctor).unwrap_or_default())
            }),
            _ => {
                let Caller::Runtime {
                    id: runtime,
                    over_usb,
                } = caller
                else {
                    unreachable!("the allowlist admits only the runtime");
                };
                if !over_usb {
                    Err(OperatorError::new(
                        code::UNAVAILABLE,
                        "the app is not connected through the USB phone the dialog operator drives",
                    ))
                } else if !self.runtime_is(runtime) {
                    Err(OperatorError::new(
                        code::TOKEN_STALE,
                        "this connection of the app was replaced; its tokens hold nothing",
                    ))
                } else {
                    self.presentation_reply(runtime, method_name, params)
                }
            }
        };
        match result {
            Ok(result) => DevSessionMessage::success(id, Some(result)),
            Err(err) => error(id, err),
        }
    }

    fn presentation_reply(
        &self,
        runtime: u64,
        method_name: &str,
        params: Option<Value>,
    ) -> Result<Value, OperatorError> {
        fn call<P: DeserializeOwned, R: Serialize>(
            params: Option<Value>,
            run: impl FnOnce(P) -> Result<R, WireError>,
        ) -> Result<Value, OperatorError> {
            let params = serde_json::from_value(params.unwrap_or(Value::Null))
                .map_err(|err| OperatorError::new("usage", format!("bad params: {err}")))?;
            let result = run(params).map_err(|err| OperatorError::new(err.code, err.message))?;
            Ok(serde_json::to_value(result).unwrap_or_default())
        }
        let presentations = self.presentations();
        match method_name {
            method::CLAIM => call(
                params,
                |claim: lingxia_control_protocol::presentation::ClaimParams| {
                    if !self.is_active_run(&claim.run_id) {
                        return Err(WireError {
                            code: code::RUN_UNKNOWN.into(),
                            message: format!(
                                "{} is not a test run this session admitted",
                                claim.run_id
                            ),
                        });
                    }
                    presentations.claim(runtime, claim)
                },
            ),
            method::PRESENT => call(params, |p| presentations.present(runtime, p)),
            method::CANCEL => call(params, |p| presentations.cancel(runtime, p)),
            method::COMPLETE => call(params, |p| presentations.complete(runtime, p)),
            method::SETTLE => call(params, |p| presentations.settle(runtime, p)),
            method::RELEASE => call(params, |p| presentations.release(runtime, p)),
            method::DOCUMENT_CREATE => call(params, |p| presentations.document_create(runtime, p)),
            method::DOCUMENT_WRITE => call(params, |p| presentations.document_write(runtime, p)),
            method::DOCUMENT_REMOVE => call(params, |p| presentations.document_remove(runtime, p)),
            _ => Err(OperatorError::new(
                "unsupported",
                format!("this dev session does not answer {method_name}"),
            )),
        }
    }

    /// A client's `session.system.answer` while a run holds the operator.
    pub(super) fn system_answer_refusal(&self, id: &str) -> Option<DevSessionMessage> {
        let operator = self.operator.get()?;
        operator
            .check_not_reserved()
            .err()
            .map(|err| error(id.to_string(), err))
    }

    fn is_active_run(&self, run_id: &str) -> bool {
        self.lock_active_test_run()
            .as_ref()
            .is_some_and(|(active, _)| active == run_id)
    }

    fn runtime_is(&self, runtime: u64) -> bool {
        self.runtime_entry()
            .is_some_and(|(current, _)| current == runtime)
    }
}
