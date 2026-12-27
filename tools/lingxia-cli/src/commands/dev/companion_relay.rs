//! `session.companion.*`: the dev server's relay to the session companion
//! for scenario `function` rules and the Function half of mocks. A client
//! (`lxdev mock`) and the runtime (a host run's `t.app.mock.*`) both send
//! these; the server forwards `scenario.*` to a companion that declared
//! [`capabilities::SCENARIO_FUNCTION`] and `mock.*` to one that declared
//! [`capabilities::MOCK`], and clears an owner's rules and mock selection
//! when its test run ends or the runtime connection drops.

use super::{DevServerState, RUNTIME_UNAVAILABLE};
use lingxia_control_protocol::dev_session::{DevSessionMessage, capabilities};
use lingxia_control_protocol::methods::session::companion as method;
use lingxia_control_protocol::mock::{DEV_OWNER, companion as mock};
use lingxia_control_protocol::scenario::companion as protocol;
use lingxia_control_protocol::{ControlError, ControlResponse};
use std::time::Duration;

/// How long a companion may take to install or report rules.
const COMPANION_TIMEOUT: Duration = Duration::from_secs(15);
/// How long setting or dropping the `dev` selection waits: the companion may
/// rebuild its handlers. A test run keeps the short
/// wait, which its own start and teardown limits rely on.
const DEV_SWITCH_TIMEOUT: Duration = Duration::from_secs(60);

fn answer_timeout(forward: &str, owner: Option<&str>) -> Duration {
    if forward == mock::SET && owner == Some(DEV_OWNER) {
        DEV_SWITCH_TIMEOUT
    } else {
        COMPANION_TIMEOUT
    }
}

pub(super) const NO_COMPANION: &str = "this dev session has no companion \
     (its project's template declares none), so nothing answers function rules";
pub(super) const NOT_DECLARED: &str = "the dev session's companion does not answer function rules \
     yet (it did not declare the `scenario.function` capability)";
pub(super) const NO_MOCK_COMPANION: &str = "this dev session has no companion";
pub(super) const MOCK_NOT_DECLARED: &str =
    "the companion does not switch mocks (no 'mock' capability)";

/// The answer to a `mock.set`, when it says what answers now. Another may
/// have applied or not.
fn set_result(
    answer: Option<serde_json::Value>,
) -> std::result::Result<Option<serde_json::Value>, ControlError> {
    let result = answer.unwrap_or_default();
    match serde_json::from_value::<mock::SetResult>(result.clone()) {
        Ok(_) => Ok(Some(result)),
        Err(error) => Err(ControlError {
            code: method::INVALID_ANSWER.into(),
            message: format!("the companion answered {result}: {error}"),
            data: None,
        }),
    }
}

impl DevServerState {
    /// Answer one `session.companion.*` request.
    pub(super) fn companion_reply(
        &self,
        id: String,
        method_name: &str,
        params: Option<serde_json::Value>,
    ) -> DevSessionMessage {
        self.companion_reply_to(None, id, method_name, params)
    }

    /// [`companion_reply`](Self::companion_reply) to the runtime connection
    /// `runtime`: once it is gone, its changes are dropped, not made.
    pub(super) fn companion_reply_to(
        &self,
        runtime: Option<u64>,
        id: String,
        method_name: &str,
        params: Option<serde_json::Value>,
    ) -> DevSessionMessage {
        let link = self.companion.get();
        if method_name == method::CAPABILITIES {
            let capabilities = link
                .map(|link| link.capabilities().to_vec())
                .unwrap_or_default();
            return DevSessionMessage::success(
                id,
                Some(serde_json::json!({
                    "companion": link.is_some(),
                    "capabilities": capabilities,
                })),
            );
        }
        let forward = method_name.strip_prefix(method::PREFIX);
        let capability = match forward {
            Some(name @ (protocol::USE | protocol::CLEAR | protocol::STATUS | protocol::CALLS)) => {
                Some((name, capabilities::SCENARIO_FUNCTION))
            }
            Some(name @ (mock::SET | mock::STATUS | mock::RESET)) => {
                Some((name, capabilities::MOCK))
            }
            _ => None,
        };
        let Some((forward, capability)) = capability else {
            return DevSessionMessage::error(
                id,
                "unknown_method",
                format!("unknown companion method {method_name}"),
            );
        };
        let mocks = capability == capabilities::MOCK;
        let Some(link) = link else {
            let message = if mocks {
                NO_MOCK_COMPANION
            } else {
                NO_COMPANION
            };
            return DevSessionMessage::error(id, method::UNSUPPORTED, message);
        };
        if !link.supports(capability) {
            let message = if mocks {
                MOCK_NOT_DECLARED
            } else {
                NOT_DECLARED
            };
            return DevSessionMessage::error(id, method::UNSUPPORTED, message);
        }
        let owner = params
            .as_ref()
            .and_then(|params| params.get("owner"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_string);
        let dropping = params
            .as_ref()
            .and_then(|params| params.get("mode"))
            .and_then(serde_json::Value::as_str)
            == Some("default");
        // A target only adds to what the owner had.
        let targeted = params
            .as_ref()
            .and_then(|params| params.get("targets"))
            .is_some_and(|targets| !targets.is_null());
        let _scenario_guard = matches!(forward, protocol::USE | protocol::CLEAR).then(|| {
            self.companion_scenario_lock
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
        });
        let _mock_guard = matches!(forward, mock::SET | mock::RESET)
            .then(|| self.lock_companion_mock(owner.as_deref()));
        // Under the lock the connection's cleanup takes: a change after it would stay.
        if (_scenario_guard.is_some() || _mock_guard.is_some())
            && runtime.is_some()
            && runtime != self.current_runtime_id()
        {
            return DevSessionMessage::error(
                id,
                RUNTIME_UNAVAILABLE,
                "the app disconnected; the companion was not changed",
            );
        }
        let mut answer = link.request(forward, params, answer_timeout(forward, owner.as_deref()));
        if forward == mock::SET {
            answer = answer.and_then(set_result);
        }
        match answer {
            Ok(result) => {
                if let Some(owner) = owner {
                    if forward == protocol::USE {
                        self.note_companion_cleanup("scenario", &owner, true);
                        self.lock_companion_owners().insert(owner);
                    } else if forward == protocol::CLEAR {
                        self.lock_companion_owners().remove(&owner);
                        self.note_companion_cleanup("scenario", &owner, true);
                    } else if forward == mock::SET && dropping {
                        self.lock_companion_mock_owners().remove(&owner);
                        self.note_companion_cleanup("mock", &owner, true);
                    } else if forward == mock::SET || forward == mock::RESET {
                        if forward == mock::SET && !targeted {
                            self.note_companion_cleanup("mock", &owner, true);
                        }
                        // A run's owner exists from its first spec's reset; the
                        // developer's only from a selection.
                        if forward == mock::SET || owner != DEV_OWNER {
                            self.lock_companion_mock_owners().insert(owner);
                        }
                    }
                }
                DevSessionMessage::success(id, result)
            }
            Err(error) => {
                if let Some(owner) = owner {
                    self.note_failed_change(forward, owner, &error);
                }
                DevSessionMessage::Response(ControlResponse {
                    id,
                    result: None,
                    error: Some(error),
                })
            }
        }
    }

    /// A change nobody confirmed may still apply: hold its owner, so the
    /// session's end drops it like any other.
    fn note_failed_change(&self, forward: &str, owner: String, error: &ControlError) {
        let unknown = [method::TIMEOUT, method::INVALID_ANSWER].contains(&error.code.as_str());
        if unknown && forward != protocol::CLEAR {
            self.note_unconfirmed_change(forward, owner);
        } else if forward == protocol::CLEAR && owner == DEV_OWNER && self.companion_has_scenario()
        {
            self.note_companion_cleanup("scenario", &owner, false);
        }
    }

    fn note_unconfirmed_change(&self, forward: &str, owner: String) {
        // A test would answer from what `dev` may have left without knowing.
        let dev = owner == DEV_OWNER;
        match forward {
            mock::SET => {
                if dev {
                    self.note_companion_cleanup("mock", &owner, false);
                }
                self.lock_companion_mock_owners().insert(owner);
            }
            protocol::USE => {
                if dev {
                    self.note_companion_cleanup("scenario", &owner, false);
                }
                self.lock_companion_owners().insert(owner);
            }
            _ => {}
        }
    }

    fn lock_companion_owners(
        &self,
    ) -> std::sync::MutexGuard<'_, std::collections::HashSet<String>> {
        self.companion_owners
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Whether the companion took a `dev` scenario and has not confirmed its clear.
    pub(super) fn companion_has_scenario(&self) -> bool {
        self.lock_companion_owners().contains(DEV_OWNER)
    }

    /// Orders the mock changes of one owner. The developer's has its own lock:
    /// a switch that waits for a rebuild must not hold up a run's start or
    /// teardown, which have 20 s.
    fn lock_companion_mock(&self, owner: Option<&str>) -> std::sync::MutexGuard<'_, ()> {
        let lock = if owner == Some(DEV_OWNER) {
            &self.companion_dev_mock_lock
        } else {
            &self.companion_mock_lock
        };
        lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_companion_mock_owners(
        &self,
    ) -> std::sync::MutexGuard<'_, std::collections::HashSet<String>> {
        self.companion_mock_owners
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn companion_cleanup_error(&self) -> Option<String> {
        let failed = self
            .companion_cleanup_failed
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if failed.is_empty() {
            None
        } else {
            let mut owners: Vec<_> = failed.iter().cloned().collect();
            owners.sort();
            if owners.iter().all(|owner| owner.ends_with(":dev")) {
                return Some(
                    "the companion did not confirm the last change of what it answers from; \
                     with the app connected, run `lxdev mock reset`, then start the test again"
                        .into(),
                );
            }
            Some(format!(
                "the companion still answers for a test run that is over ({}); try once more, or \
                 restart the dev session",
                owners.join(", ")
            ))
        }
    }

    /// Leftovers answer a later run's Function calls.
    fn note_companion_cleanup(&self, kind: &str, owner: &str, success: bool) {
        let mut failed = self
            .companion_cleanup_failed
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let key = format!("{kind}:{owner}");
        if success {
            failed.remove(&key);
        } else {
            failed.insert(key);
        }
    }

    /// Drop what a test run other than `live` left in the companion: the host
    /// that would have done it was refused, or is gone. False when some of it
    /// is still there, above what anybody selects.
    pub(super) fn drop_ended_runs(&self, live: Option<&str>) -> bool {
        let live = live.map(lingxia_control_protocol::scenario::test_owner);
        let ended = |owners: std::sync::MutexGuard<'_, std::collections::HashSet<String>>| {
            let ended = |owner: &&String| {
                owner.starts_with("test:") && Some(owner.as_str()) != live.as_deref()
            };
            owners.iter().filter(ended).cloned().collect::<Vec<_>>()
        };
        let scenarios = ended(self.lock_companion_owners());
        let mocks = ended(self.lock_companion_mock_owners());
        for owner in scenarios {
            self.clear_companion_owner(owner);
        }
        for owner in mocks {
            self.drop_companion_mock_owner(owner);
        }
        ended(self.lock_companion_owners()).is_empty()
            && ended(self.lock_companion_mock_owners()).is_empty()
    }

    /// Whether the companion holds anything of a test run.
    pub(super) fn companion_has_runs(&self) -> bool {
        let of_run = |owner: &String| owner.starts_with("test:");
        self.lock_companion_owners().iter().any(of_run)
            || self.lock_companion_mock_owners().iter().any(of_run)
    }

    /// Drop `owner`'s mock selection in the companion if it holds one: its
    /// test run ended, or (for `dev`) the runtime connection dropped.
    /// Keep ownership until the companion confirms the change.
    pub(super) fn drop_companion_mock_owner(&self, owner: String) {
        let _mock_guard = self.lock_companion_mock(Some(&owner));
        let tracked = self.lock_companion_mock_owners().contains(&owner);
        if !tracked && !owner.starts_with("test:") {
            return;
        }
        let Some(link) = self.companion.get().cloned() else {
            return;
        };
        if !link.supports(capabilities::MOCK) {
            return;
        }
        let params = serde_json::json!({ "owner": owner, "mode": "default" });
        let answer = link.request(
            mock::SET,
            Some(params),
            answer_timeout(mock::SET, Some(&owner)),
        );
        match answer.and_then(set_result) {
            Ok(_) => {
                self.lock_companion_mock_owners().remove(&owner);
                self.note_companion_cleanup("mock", &owner, true);
            }
            Err(error) => {
                // Untracked: the host cleared it already, or it never existed.
                if tracked {
                    self.note_companion_cleanup("mock", &owner, false);
                }
                eprintln!(
                    "[lingxia dev] could not drop the companion's mock selection for {owner}: {}",
                    error.message
                );
            }
        }
    }

    /// Clear `owner`'s rules in the companion if it has any: its test run
    /// ended, or (for `dev`) the runtime connection dropped. Keep ownership
    /// until the companion confirms removal.
    pub(super) fn clear_companion_owner(&self, owner: String) {
        let _scenario_guard = self
            .companion_scenario_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let tracked = self.lock_companion_owners().contains(&owner);
        if !tracked && !owner.starts_with("test:") {
            return;
        }
        let Some(link) = self.companion.get().cloned() else {
            return;
        };
        if !link.supports(capabilities::SCENARIO_FUNCTION) {
            return;
        }
        let params = serde_json::json!({ "owner": owner });
        match link.request(protocol::CLEAR, Some(params), COMPANION_TIMEOUT) {
            Ok(_) => {
                self.lock_companion_owners().remove(&owner);
                self.note_companion_cleanup("scenario", &owner, true);
            }
            Err(error) => {
                // Untracked: the host cleared it already, or it never existed.
                if tracked {
                    self.note_companion_cleanup("scenario", &owner, false);
                }
                eprintln!(
                    "[lingxia dev] could not clear the companion's scenario for {owner}: {}",
                    error.message
                );
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::commands::dev::companion::DevCompanion;
    use crate::commands::dev::server::SessionLogWriter;
    use lingxia_control_protocol::dev_session::DevSessionMessage;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    fn state() -> DevServerState {
        DevServerState::new(
            std::env::temp_dir(),
            crate::commands::dev::session_output::SessionOutput::at(std::path::PathBuf::from(
                "unused-session",
            )),
            Arc::new(AtomicBool::new(false)),
            None,
            false,
        )
    }

    fn error_of(reply: DevSessionMessage) -> ControlError {
        match reply {
            DevSessionMessage::Response(ControlResponse {
                error: Some(error), ..
            }) => error,
            other => panic!("expected an error, got {other:?}"),
        }
    }

    fn result_of(reply: DevSessionMessage) -> serde_json::Value {
        match reply {
            DevSessionMessage::Response(ControlResponse {
                result,
                error: None,
                ..
            }) => result.unwrap_or_default(),
            other => panic!("expected a result, got {other:?}"),
        }
    }

    #[test]
    fn without_a_companion_function_rules_fail_clearly() {
        let state = state();
        let caps = result_of(state.companion_reply("1".into(), method::CAPABILITIES, None));
        assert_eq!(caps["companion"], false);
        let error = error_of(state.companion_reply(
            "2".into(),
            method::SCENARIO_USE,
            Some(serde_json::json!({ "owner": "dev", "rules": [] })),
        ));
        assert_eq!(error.code, method::UNSUPPORTED);
        assert_eq!(error.message, NO_COMPANION);
        let error = error_of(state.companion_reply("3".into(), "session.companion.shell", None));
        assert_eq!(error.code, "unknown_method");
    }

    /// A companion script: `hello` with `capabilities`, then it answers
    /// `session.prepare` and every later request with `answer` (a JSON
    /// response body without the id), echoing the request id.
    fn companion(root: &std::path::Path, capabilities: &str, answer: &str) -> DevCompanion {
        let script = format!(
            "printf '%s\\n' '{{\"type\":\"hello\",\"version\":3,\"role\":\"companion\",\"capabilities\":{capabilities}}}'; \
             IFS= read -r request; \
             printf '%s\\n' '{{\"type\":\"response\",\"id\":\"session-prepare\",\"result\":{{\"active\":true}}}}'; \
             while IFS= read -r line; do \
               id=$(printf '%s' \"$line\" | sed 's/.*\"id\":\"\\([^\"]*\\)\".*/\\1/'); \
               printf '%s\\n' \"$line\" >> requests.log; \
               printf '{{\"type\":\"response\",\"id\":\"%s\",%s}}\\n' \"$id\" '{answer}'; \
             done"
        );
        companion_running(root, &script)
    }

    fn companion_running(root: &std::path::Path, script: &str) -> DevCompanion {
        // Each test's companion lives under its own home; the guard only
        // needs to outlive resolution, which happens inside `start`.
        let home = root.join(".test-home");
        let _home = crate::commands::template_provider::test_support::use_home(&home);
        crate::commands::template_provider::test_support::install(
            &home,
            root,
            &[("companion", script)],
        );
        let session = crate::commands::dev::log_store::create_session(root).unwrap();
        let writer = Arc::new(SessionLogWriter::new(&session).unwrap());
        DevCompanion::start(
            root,
            crate::config::AppEnv::Dev,
            Arc::new(AtomicBool::new(false)),
            writer,
        )
        .unwrap()
        .unwrap()
    }

    #[test]
    fn a_companion_without_the_capability_gets_nothing_forwarded() {
        let root = tempfile::tempdir().unwrap();
        let companion = companion(
            root.path(),
            r#"["requests"]"#,
            r#""result":{"installed":1}"#,
        );
        let state = state();
        let _ = state.companion.set(companion.link());
        let caps = result_of(state.companion_reply("1".into(), method::CAPABILITIES, None));
        assert_eq!(
            caps,
            serde_json::json!({ "companion": true, "capabilities": ["requests"] })
        );
        let error = error_of(state.companion_reply(
            "2".into(),
            method::SCENARIO_USE,
            Some(serde_json::json!({ "owner": "dev", "rules": [] })),
        ));
        assert_eq!(error.code, method::UNSUPPORTED);
        assert_eq!(error.message, NOT_DECLARED);
        drop(companion);
        assert!(!root.path().join("requests.log").exists());
    }

    #[test]
    fn scenario_requests_reach_a_capable_companion_and_owners_are_cleared() {
        let root = tempfile::tempdir().unwrap();
        let companion = companion(
            root.path(),
            r#"["requests","scenario.function"]"#,
            r#""result":{"installed":1}"#,
        );
        let state = state();
        let _ = state.companion.set(companion.link());
        let params = serde_json::json!({
            "owner": "test:run-1",
            "scenario": { "name": "Checkout" },
            "rules": [{ "function": "orders.submit", "fault": "unknown" }]
        });
        let result =
            result_of(state.companion_reply("7".into(), method::SCENARIO_USE, Some(params)));
        assert_eq!(result["installed"], 1);
        assert!(state.lock_companion_owners().contains("test:run-1"));

        // The run ends: its owner is cleared in the companion.
        state.clear_companion_owner("test:run-1".into());
        assert!(!state.lock_companion_owners().contains("test:run-1"));
        let log = root.path().join("requests.log");
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let lines = loop {
            let text = std::fs::read_to_string(&log).unwrap_or_default();
            if text.lines().count() >= 2 {
                break text;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the clear never arrived: {text}"
            );
            std::thread::sleep(Duration::from_millis(20));
        };
        let requests: Vec<serde_json::Value> = lines
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(requests[0]["method"], protocol::USE);
        assert_eq!(
            requests[0]["params"]["rules"][0]["function"],
            "orders.submit"
        );
        assert_eq!(requests[1]["method"], protocol::CLEAR);
        assert_eq!(
            requests[1]["params"],
            serde_json::json!({ "owner": "test:run-1" })
        );
        // Clearing an owner with nothing installed sends nothing.
        state.clear_companion_owner("dev".into());

        // The host initializes its test owner before evaluating test code.
        let dev = serde_json::json!({ "owner": "dev", "scenario": {}, "rules": [{ "function": "f", "result": 1 }] });
        result_of(state.companion_reply("8".into(), method::SCENARIO_USE, Some(dev)));
        let empty = serde_json::json!({ "owner": "test:run-2", "scenario": {}, "rules": [] });
        result_of(state.companion_reply("9".into(), method::SCENARIO_USE, Some(empty)));
        assert!(state.lock_companion_owners().contains("test:run-2"));
        let requests = std::fs::read_to_string(&log).unwrap();
        let hidden: serde_json::Value =
            serde_json::from_str(requests.lines().nth(3).unwrap()).unwrap();
        assert_eq!(hidden["method"], protocol::USE);
        assert_eq!(
            hidden["params"],
            serde_json::json!({ "owner": "test:run-2", "scenario": {}, "rules": [] })
        );
        drop(companion);
    }

    #[test]
    fn mock_requests_need_the_mock_capability_and_run_owners_are_dropped() {
        let relay = state();
        let error = error_of(relay.companion_reply(
            "1".into(),
            method::MOCK_SET,
            Some(serde_json::json!({ "owner": "dev", "mode": "all" })),
        ));
        assert_eq!(
            (error.code.as_str(), error.message.as_str()),
            (method::UNSUPPORTED, NO_MOCK_COMPANION)
        );

        // A companion that answers scenarios but does not switch mocks.
        let root = tempfile::tempdir().unwrap();
        let scenario_only = companion(
            root.path(),
            r#"["requests","scenario.function"]"#,
            r#""result":{"mocked":1,"total":2}"#,
        );
        let relay = state();
        let _ = relay.companion.set(scenario_only.link());
        let error = error_of(relay.companion_reply(
            "2".into(),
            method::MOCK_STATUS,
            Some(serde_json::json!({})),
        ));
        assert_eq!(error.message, MOCK_NOT_DECLARED);
        drop(scenario_only);

        let root = tempfile::tempdir().unwrap();
        let capable = companion(
            root.path(),
            r#"["requests","mock"]"#,
            r#""result":{"mocked":1,"total":2}"#,
        );
        let relay = state();
        let _ = relay.companion.set(capable.link());
        let result = result_of(relay.companion_reply(
            "3".into(),
            method::MOCK_RESET,
            Some(serde_json::json!({ "owner": "test:run-9" })),
        ));
        assert_eq!(result["mocked"], 1);
        assert!(relay.lock_companion_mock_owners().contains("test:run-9"));
        // Scenario methods still need their own capability.
        let error = error_of(relay.companion_reply(
            "4".into(),
            method::SCENARIO_STATUS,
            Some(serde_json::json!({})),
        ));
        assert_eq!(error.message, NOT_DECLARED);

        // The developer's selection is not there before a switch, and what an app
        // asked for whose connection is gone would never be dropped.
        let dev = serde_json::json!({ "owner": "dev" });
        result_of(relay.companion_reply("5".into(), method::MOCK_RESET, Some(dev.clone())));
        assert!(!relay.lock_companion_mock_owners().contains("dev"));
        for (name, params) in [
            (
                method::MOCK_SET,
                serde_json::json!({ "owner": "test:run-8", "mode": "all" }),
            ),
            (method::MOCK_RESET, dev),
        ] {
            let error = error_of(relay.companion_reply_to(Some(7), "6".into(), name, Some(params)));
            assert_eq!(error.code, RUNTIME_UNAVAILABLE);
        }
        assert!(!relay.lock_companion_mock_owners().contains("test:run-8"));

        // The run ends: its mock selection is dropped in the companion.
        relay.drop_companion_mock_owner("test:run-9".into());
        assert!(!relay.lock_companion_mock_owners().contains("test:run-9"));
        let log = root.path().join("requests.log");
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let lines = loop {
            let text = std::fs::read_to_string(&log).unwrap_or_default();
            if text.lines().count() >= 3 {
                break text;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "no drop arrived: {text}"
            );
            std::thread::sleep(Duration::from_millis(20));
        };
        let requests: Vec<serde_json::Value> = lines
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(requests[0]["method"], mock::RESET);
        assert_eq!(requests[2]["method"], mock::SET);
        assert_eq!(
            requests[2]["params"],
            serde_json::json!({ "owner": "test:run-9", "mode": "default" })
        );
        drop(capable);
    }

    #[test]
    fn companion_errors_pass_through_with_their_data() {
        let root = tempfile::tempdir().unwrap();
        let companion = companion(
            root.path(),
            r#"["requests","scenario.function"]"#,
            r#""error":{"code":"invalid_rules","message":"bad","data":{"errors":[{"rule":0,"message":"unknown Function"}]}}"#,
        );
        let state = state();
        let _ = state.companion.set(companion.link());
        let error = error_of(state.companion_reply(
            "9".into(),
            method::SCENARIO_USE,
            Some(serde_json::json!({ "owner": "dev", "rules": [{}] })),
        ));
        assert_eq!(error.code, protocol::INVALID_RULES);
        assert_eq!(
            error.data.unwrap()["errors"][0]["message"],
            "unknown Function"
        );
        assert!(!state.lock_companion_owners().contains("dev"));
        drop(companion);
    }

    #[test]
    fn only_the_developers_switch_waits_for_a_rebuild() {
        assert_eq!(
            answer_timeout(mock::SET, Some("dev")),
            Duration::from_secs(60)
        );
        for (forward, owner) in [
            (mock::SET, Some("test:run-1")),
            (mock::RESET, Some("dev")),
            (mock::STATUS, None),
            (protocol::USE, Some("dev")),
        ] {
            assert_eq!(
                answer_timeout(forward, owner),
                COMPANION_TIMEOUT,
                "{forward}"
            );
        }
    }

    #[test]
    fn a_waiting_switch_does_not_hold_up_a_run() {
        let state = state();
        let _switch = state.lock_companion_mock(Some("dev"));
        assert!(state.companion_dev_mock_lock.try_lock().is_err());
        drop(state.lock_companion_mock(Some("test:run-1")));
    }

    #[test]
    fn a_switch_without_an_answer_is_dropped_with_the_session() {
        let error = |code: &str| ControlError {
            code: code.into(),
            message: String::new(),
            data: None,
        };
        let state = state();
        state.note_failed_change(mock::SET, "dev".into(), &error(mock::INVALID_TARGETS));
        assert!(!state.lock_companion_mock_owners().contains("dev"));
        state.note_failed_change(mock::SET, "dev".into(), &error(method::TIMEOUT));
        assert!(state.lock_companion_mock_owners().contains("dev"));
    }

    #[test]
    fn failed_cleanup_keeps_owner_and_blocks_later_test_start() {
        let root = tempfile::tempdir().unwrap();
        let companion = companion(
            root.path(),
            r#"["requests","scenario.function","mock"]"#,
            r#""error":{"code":"temporary","message":"companion unavailable"}"#,
        );
        let state = state();
        let _ = state.companion.set(companion.link());
        state.lock_companion_owners().insert("test:old".into());
        state.lock_companion_mock_owners().insert("test:old".into());

        state.clear_companion_owner("test:old".into());
        state.drop_companion_mock_owner("test:old".into());

        assert!(state.lock_companion_owners().contains("test:old"));
        assert!(state.lock_companion_mock_owners().contains("test:old"));
        let reason = state
            .companion_cleanup_error()
            .expect("cleanup must gate a later run");
        assert!(reason.contains("scenario:test:old"));
        assert!(reason.contains("mock:test:old"));
        drop(companion);
    }

    #[test]
    fn what_a_disconnect_left_switched_blocks_a_test_until_it_is_replaced() {
        let root = tempfile::tempdir().unwrap();
        let refusing = companion(
            root.path(),
            r#"["requests","scenario.function","mock"]"#,
            r#""error":{"code":"temporary","message":"companion unavailable"}"#,
        );
        let state = state();
        let _ = state.companion.set(refusing.link());
        state.drop_companion_mock_owner(DEV_OWNER.into());
        assert!(state.companion_cleanup_error().is_none(), "nothing was set");
        state.lock_companion_mock_owners().insert(DEV_OWNER.into());
        state.drop_companion_mock_owner(DEV_OWNER.into());
        let reason = state.companion_cleanup_error().unwrap();
        assert!(reason.contains("lxdev mock reset"), "{reason}");
        state.note_companion_cleanup("mock", DEV_OWNER, true);
        assert!(state.companion_cleanup_error().is_none());
        drop(refusing);
    }

    #[test]
    fn a_run_that_is_over_leaves_nothing_and_an_unconfirmed_switch_blocks_a_test() {
        let root = tempfile::tempdir().unwrap();
        let companion = companion(
            root.path(),
            r#"["requests","scenario.function","mock"]"#,
            r#""result":{"mocked":1,"total":2}"#,
        );
        let state = state();
        let _ = state.companion.set(companion.link());
        for owner in ["test:gone", "test:live", "dev"] {
            state.lock_companion_mock_owners().insert(owner.into());
        }
        state.lock_companion_owners().insert("test:gone".into());
        state.drop_ended_runs(Some("live"));
        assert!(state.companion_has_runs());
        assert!(state.lock_companion_owners().is_empty());
        assert!(!state.lock_companion_mock_owners().contains("test:gone"));
        state.drop_ended_runs(None);
        assert!(!state.companion_has_runs());
        assert!(state.lock_companion_mock_owners().contains("dev"));

        // It may still apply: only what replaces the whole selection says otherwise.
        let timeout = ControlError {
            code: method::TIMEOUT.into(),
            message: String::new(),
            data: None,
        };
        let other = ControlError {
            code: "boom".into(),
            ..timeout.clone()
        };
        state.note_failed_change(mock::SET, "dev".into(), &timeout);
        assert!(state.companion_cleanup_error().is_some());
        for (targets, blocked) in [
            (serde_json::json!(["f"]), true),
            (serde_json::Value::Null, false),
        ] {
            let set = serde_json::json!({ "owner": "dev", "mode": "all", "targets": targets });
            result_of(state.companion_reply("1".into(), method::MOCK_SET, Some(set)));
            assert_eq!(state.companion_cleanup_error().is_some(), blocked);
        }
        // So may a scenario, and one whose clear failed answers on.
        for (forward, error) in [(protocol::USE, &timeout), (protocol::CLEAR, &other)] {
            state.note_failed_change(forward, "dev".into(), error);
            assert!(state.companion_cleanup_error().is_some(), "{forward}");
            let clear = serde_json::json!({ "owner": "dev" });
            state.lock_companion_owners().insert("dev".into());
            result_of(state.companion_reply("1".into(), method::SCENARIO_CLEAR, Some(clear)));
            assert!(state.companion_cleanup_error().is_none());
            state.lock_companion_owners().insert("dev".into());
        }
        drop(companion);
    }

    #[test]
    fn an_answer_that_says_nothing_and_a_refused_drop_are_not_taken_for_done() {
        let started = |answer: &str| {
            let root = tempfile::tempdir().unwrap();
            let companion = companion(root.path(), r#"["requests","mock"]"#, answer);
            let state = state();
            let _ = state.companion.set(companion.link());
            (root, companion, state)
        };
        let (_root, _companion, unclear) = started(r#""result":{"ok":true}"#);
        for (owner, mode) in [("dev", "all"), ("test:a", "all"), ("test:a", "default")] {
            let set = serde_json::json!({ "owner": owner, "mode": mode });
            let error = error_of(unclear.companion_reply("1".into(), method::MOCK_SET, Some(set)));
            assert_eq!(error.code, method::INVALID_ANSWER);
            assert!(unclear.lock_companion_mock_owners().contains(owner));
        }
        assert!(unclear.companion_cleanup_error().is_some());
        assert!(!unclear.drop_ended_runs(None), "its drop is not confirmed");

        let (_root, _companion, refusing) =
            started(r#""error":{"code":"boom","message":"not now"}"#);
        refusing
            .lock_companion_mock_owners()
            .insert("test:gone".into());
        assert!(!refusing.drop_ended_runs(None));
        assert!(
            refusing
                .companion_cleanup_error()
                .is_some_and(|reason| reason.contains("test:gone"))
        );
        assert!(refusing.drop_ended_runs(Some("gone")), "it is not over");
    }

    #[test]
    fn a_companion_that_stops_reading_holds_up_neither_a_request_nor_the_end() {
        // The second leaves a process behind that holds the pipe.
        for end in ["exec sleep 60", "sleep 20 <&0 &\nsleep 2"] {
            stops_reading(end);
        }
    }

    fn stops_reading(end: &str) {
        let root = tempfile::tempdir().unwrap();
        let script = r#"printf '%s\n' '{"type":"hello","version":3,"role":"companion","capabilities":["requests","mock"]}'
IFS= read -r request
printf '%s\n' '{"type":"response","id":"session-prepare","result":{"active":true}}'
"#;
        let companion = companion_running(root.path(), &format!("{script}{end}"));
        let link = companion.link();
        let started = std::time::Instant::now();
        // More than a pipe takes.
        let large = serde_json::json!({ "owner": "x".repeat(900_000) });
        for params in [large, serde_json::json!({})] {
            let error = link
                .request(mock::STATUS, Some(params), Duration::from_millis(200))
                .unwrap_err();
            assert_eq!(error.code, method::TIMEOUT);
        }
        // What nobody reads does not pile up.
        let full = (0..100).any(|_| {
            let error = link
                .request(mock::STATUS, None, Duration::from_millis(1))
                .unwrap_err();
            error.code == method::NOT_SENT
        });
        assert!(full);
        if end.contains('&') {
            // Its parent is gone: only the pipes lead to it.
            std::thread::sleep(Duration::from_secs(3));
        }
        drop(companion);
        assert!(started.elapsed() < Duration::from_secs(13));
        let error = link
            .request(mock::STATUS, None, Duration::from_millis(200))
            .unwrap_err();
        assert_eq!(error.code, method::NOT_SENT);
    }

    #[test]
    fn terminal_cleanup_reaches_preflight_owners_even_if_ack_was_lost() {
        let root = tempfile::tempdir().unwrap();
        let companion = companion(
            root.path(),
            r#"["requests","scenario.function","mock"]"#,
            r#""result":{"cleared":true,"mocked":0,"total":0}"#,
        );
        let state = state();
        let _ = state.companion.set(companion.link());
        state.clear_companion_owner("test:unknown".into());
        state.drop_companion_mock_owner("test:unknown".into());
        assert!(state.companion_cleanup_error().is_none());
        let requests = std::fs::read_to_string(root.path().join("requests.log")).unwrap();
        let calls: Vec<serde_json::Value> = requests
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0]["method"], protocol::CLEAR);
        assert_eq!(calls[1]["method"], mock::SET);
        drop(companion);
    }
}
