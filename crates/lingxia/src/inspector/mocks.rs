//! The Inspector's Mock tab: who answers the app's calls, from
//! `session.mock.*` of the dev session the Runner runs in.
//!
//! This crate does not know that connection: whoever wires the Runner hands
//! over a [`MockClient`]. Without one there is no tab.

use lingxia_control_protocol::ControlError;
use lingxia_control_protocol::methods::session::{companion, mock as method};
use serde_json::{Value, json};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// Send one `session.mock.*` request to the dev session and wait for its
/// answer, up to `timeoutMs` in the params.
pub type MockClient = Arc<dyn Fn(&str, Value) -> Result<Value, ControlError> + Send + Sync>;

static CLIENT: Mutex<Option<MockClient>> = Mutex::new(None);

/// Register the dev session's `session.mock.*`.
pub fn set_mock_client(client: MockClient) {
    *CLIENT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(client);
}

/// How long the shown tab rests between two looks.
const POLL: Duration = Duration::from_secs(1);
/// The scenario files are read again every this many looks.
const SCENARIO_POLLS: u32 = 5;
/// The host and the companion answer a status within this, or not at all.
const STATUS_TIMEOUT_MS: u64 = 60_000;
/// The dev server reads the scenario files itself.
const SCENARIOS_TIMEOUT_MS: u64 = 20_000;

const OFFLINE: &str = "This Runner is not in a dev session. Start one with `lingxia dev` in your \
     project; its mocks and scenarios are then switched here.";

/// The tab's state in one Inspector window. It asks only while it is shown.
pub(super) struct MockPanel {
    client: Option<MockClient>,
    state: Mutex<State>,
    wake: Condvar,
    dirty: Sender<()>,
}

#[derive(Default)]
struct State {
    shown: bool,
    closed: bool,
    /// Look again now.
    nudged: bool,
    status: Option<Value>,
    /// The status is from before a change, or from when the tab was last shown.
    stale: bool,
    /// The thread that asks is there.
    polled: bool,
    /// `None` until they were read once.
    scenarios: Option<Vec<Value>>,
    /// Why the scenarios above are missing, or no longer current.
    scenarios_note: Option<String>,
    /// Why the status above is missing, or no longer current.
    note: Option<String>,
    offline: bool,
    /// What the change this window waits for does.
    pending: Option<String>,
    /// Counts changes as they start and end, and the tab as it is shown and hidden: a status
    /// asked for before any of them is dropped.
    changes: u64,
    /// The last change, when it failed. Stays until the next one or a dismissal.
    error: Option<String>,
}

impl MockPanel {
    pub(super) fn start(dirty: Sender<()>) -> Arc<Self> {
        let client = CLIENT
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        Self::with_client(client, dirty)
    }

    fn with_client(client: Option<MockClient>, dirty: Sender<()>) -> Arc<Self> {
        Arc::new(Self {
            client,
            state: Mutex::default(),
            wake: Condvar::new(),
            dirty,
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn show(self: &Arc<Self>, shown: bool) {
        self.set_shown(shown);
        let mut state = self.lock();
        if !shown || state.polled || state.closed || self.client.is_none() {
            return;
        }
        let panel = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("lx-inspector-mock".into())
            .spawn(move || panel.poll());
        match spawned {
            Ok(_) => state.polled = true,
            Err(err) => state.note = Some(format!("The status cannot be read: {err}")),
        }
    }

    fn set_shown(&self, shown: bool) {
        let mut state = self.lock();
        if state.shown != shown {
            state.shown = shown;
            state.changes += 1;
            state.stale = true;
            state.nudged = true;
        }
        drop(state);
        self.wake.notify_all();
    }

    pub(super) fn close(&self) {
        self.lock().closed = true;
        self.wake.notify_all();
    }

    pub(super) fn dismiss_error(&self) {
        self.lock().error = None;
    }

    fn request(
        &self,
        name: &str,
        mut params: Value,
        timeout_ms: u64,
    ) -> Result<Value, ControlError> {
        let Some(client) = &self.client else {
            return Err(ControlError {
                code: companion::NOT_SENT.into(),
                message: OFFLINE.into(),
                data: None,
            });
        };
        params["timeoutMs"] = json!(timeout_ms);
        client(name, params)
    }

    fn poll(&self) {
        let mut looks = 0u32;
        loop {
            {
                let mut state = self.lock();
                while !state.shown && !state.closed {
                    state = self
                        .wake
                        .wait(state)
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    looks = 0;
                }
                if state.closed {
                    return;
                }
                state.nudged = false;
            }
            self.look(looks.is_multiple_of(SCENARIO_POLLS));
            looks = looks.wrapping_add(1);
            let state = self.lock();
            let _ = self
                .wake
                .wait_timeout_while(state, POLL, |state| {
                    state.shown && !state.closed && !state.nudged
                })
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }

    fn look(&self, scenarios: bool) {
        let (asked_at, scenarios) = {
            let state = self.lock();
            // The two sides are switched one after the other.
            if !state.shown || state.closed || state.pending.is_some() {
                return;
            }
            (state.changes, scenarios || state.scenarios.is_none())
        };
        let status = self.request(method::STATUS, json!({}), STATUS_TIMEOUT_MS);
        let answered = status.is_ok();
        let current = self.learn(asked_at, |state| match status {
            Ok(status) => {
                state.status = Some(status);
                state.stale = false;
                state.note = None;
                state.offline = false;
            }
            Err(err) if err.code == companion::NOT_SENT => {
                state.status = None;
                state.scenarios = None;
                state.scenarios_note = None;
                state.note = Some(OFFLINE.into());
                state.offline = true;
            }
            Err(err) => {
                if err.code == "connection_lost" {
                    // The next connection starts from its own selection.
                    state.status = None;
                    state.scenarios = None;
                    state.scenarios_note = None;
                }
                state.stale = true;
                state.note = Some(format!("The status cannot be read: {}", err.message));
                state.offline = false;
            }
        });
        if !(current && answered && scenarios) {
            return;
        }
        let found = self.request(method::SCENARIOS, json!({}), SCENARIOS_TIMEOUT_MS);
        self.learn(asked_at, |state| match found {
            Ok(found) => {
                state.scenarios = found["scenarios"].as_array().cloned();
                state.scenarios_note = None;
            }
            Err(err) => {
                state.scenarios_note =
                    Some(format!("The scenarios cannot be read: {}", err.message));
            }
        });
    }

    /// Take over what was asked for when `changes` stood at `asked_at`; false
    /// when that is outdated.
    fn learn(&self, asked_at: u64, take: impl FnOnce(&mut State)) -> bool {
        let mut state = self.lock();
        if state.changes != asked_at || state.closed {
            return false;
        }
        take(&mut state);
        drop(state);
        let _ = self.dirty.send(());
        true
    }

    /// Ask for one change; `done` gets what to tell when it applied. One at a
    /// time, and only on top of a selection this window knows: the page offers
    /// none meanwhile, but a press may be on its way.
    pub(super) fn change(
        self: &Arc<Self>,
        name: &'static str,
        params: Value,
        doing: String,
        done: impl FnOnce(String) + Send + 'static,
    ) -> bool {
        {
            let mut state = self.lock();
            if state.pending.is_some() || state.stale || state.status.is_none() {
                return false;
            }
            state.pending = Some(doing);
            state.error = None;
            state.changes += 1;
        }
        let panel = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("lx-inspector-mock-change".into())
            .spawn(move || {
                let answer = panel.request(name, params, method::CHANGE_TIMEOUT_MS);
                panel.finish(answer, done);
            });
        if let Err(err) = spawned {
            let mut state = self.lock();
            state.pending = None;
            state.error = Some(format!("Nothing was sent: {err}"));
            return false;
        }
        true
    }

    fn finish(&self, answer: Result<Value, ControlError>, done: impl FnOnce(String)) {
        let mut state = self.lock();
        let did = state.pending.take();
        state.changes += 1;
        state.stale = true;
        state.nudged = true;
        let applied = match answer {
            Ok(result) => {
                let restarted = result["restarted"]
                    .as_str()
                    .map(|appid| format!(", reloaded {appid}"))
                    .unwrap_or_default();
                // There are Functions, and the companion does not switch them.
                let functions = &state.status.as_ref().unwrap_or(&Value::Null)["functions"];
                let without = if functions.is_object() && result["functions"]["applied"] == false {
                    " (not the Functions)"
                } else {
                    ""
                };
                did.map(|did| format!("{did}{without}{restarted}"))
            }
            Err(err) => {
                state.error = Some(err.message);
                None
            }
        };
        drop(state);
        self.wake.notify_all();
        if let Some(applied) = applied {
            done(applied);
        }
        let _ = self.dirty.send(());
    }

    /// Whether the page has the tab.
    pub(super) fn available(&self) -> bool {
        self.client.is_some()
    }

    /// The page's `mock`; null without a client. The session's part is there
    /// while the tab is shown.
    pub(super) fn view(&self, restart: bool) -> Value {
        if self.client.is_none() {
            return Value::Null;
        }
        let state = self.lock();
        let phase = if state.offline {
            "offline"
        } else if state.status.is_some() {
            "ready"
        } else {
            "loading"
        };
        json!({
            "phase": phase,
            "note": state.note,
            "pending": state.pending,
            "error": state.error,
            "restart": restart,
            "stale": state.stale,
            "scenariosNote": state.scenarios_note,
            "session": state
                .status
                .as_ref()
                .filter(|_| state.shown)
                .map(|status| session_view(status, state.scenarios.as_deref())),
        })
    }
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// `12:01:03` of an ISO time, as the other tabs show theirs.
fn clock(iso: &Value) -> &str {
    text(iso)
        .split_once('T')
        .and_then(|(_, time)| time.get(..8))
        .unwrap_or_default()
}

/// A status as the page lays it out.
fn session_view(status: &Value, scenarios: Option<&[Value]>) -> Value {
    let mock = &status["mock"];
    let apps: Vec<Value> = list(&mock["apps"]).map(app_view).collect();
    let functions = functions_view(&status["functions"]);
    let scenario = scenario_view(status);
    json!({
        "whole": whole(mock, &functions),
        // What an app without mocks gets.
        "rest": mock["rest"],
        "apps": apps,
        "functions": functions,
        "scenario": scenario,
        "scenarios": scenarios.map(|scenarios| {
            scenarios
                .iter()
                .flat_map(|found| scenario_rows(found, &status["scenario"]))
                .collect::<Vec<_>>()
        }),
        "testRun": status["testRun"] == true,
        "changing": status["changing"] == true,
        "blocked": status["transitionPending"] == true,
        "rulesLeft": status["functionRulesLeft"],
        "loadErrors": list(&status["loadErrors"]).collect::<Vec<_>>(),
    })
}

/// What answers every call, those no handler takes included: `mock`, `real`,
/// or `mixed`.
fn whole(mock: &Value, functions: &Value) -> &'static str {
    let mut seen: Vec<&str> = list(&mock["apps"]).map(|app| text(&app["whole"])).collect();
    if seen.is_empty() {
        seen.push(text(&mock["whole"]));
    }
    match (functions["mocked"].as_u64(), functions["total"].as_u64()) {
        (Some(mocked), Some(total)) if total > 0 => seen.push(match mocked {
            0 => "real",
            all if all == total => "mock",
            _ => "mixed",
        }),
        _ if functions["unknown"] == true => seen.push("mixed"),
        _ => {}
    }
    if seen.iter().all(|one| *one == "mock") {
        "mock"
    } else if seen.iter().all(|one| *one == "real") {
        "real"
    } else {
        "mixed"
    }
}

fn app_view(app: &Value) -> Value {
    let rows = |native: bool| -> Vec<Value> {
        list(&app["keys"])
            .filter(|key| text(&key["key"]).starts_with("native ") == native)
            .cloned()
            .collect()
    };
    let timed = |entries: &Value| -> Vec<Value> {
        list(entries)
            .map(|entry| {
                let mut entry = entry.clone();
                entry["last"] = json!(clock(&entry["last"]));
                entry
            })
            .collect()
    };
    let selection = text(&app["selection"]);
    json!({
        "appid": app["appid"],
        // The way back is a button here.
        "selection": selection
            .strip_suffix("; lxdev mock reset to return")
            .unwrap_or(selection),
        "rest": app["rest"],
        "http": rows(false),
        "native": rows(true),
        "unhandled": timed(&app["unhandled"]),
        "errors": timed(&app["errors"]),
        "since": clock(&app["fresh"]["at"]),
        "reason": app["fresh"]["reason"],
    })
}

/// Null without a companion; `{ unavailable }` when it does not say.
fn functions_view(functions: &Value) -> Value {
    if !functions.is_object() {
        return Value::Null;
    }
    if functions["unavailable"].is_string() {
        return json!({
            "unavailable": functions["unavailable"],
            "unknown": functions["unknown"] == true,
        });
    }
    json!({
        "mocked": functions["mocked"],
        "total": functions["total"],
        "rows": list(&functions["handlers"])
            .map(|handler| json!({
                "key": handler["function"],
                "hits": handler["hits"],
                "selected": if handler["mock"] == true { "mock" } else { "real" },
            }))
            .collect::<Vec<_>>(),
    })
}

fn scenario_view(status: &Value) -> Value {
    let scenario = &status["scenario"];
    if !scenario.is_object() {
        return Value::Null;
    }
    json!({
        "label": scenario["label"],
        "preview": scenario["preview"],
        "source": scenario["source"],
        "variant": scenario["variant"],
        "appid": scenario["appid"],
        "installedMs": scenario["installedMs"],
        "rules": list(&scenario["rules"]).collect::<Vec<_>>(),
        "suspended": status["suspended"],
    })
}

/// A row per name `session.mock.use` takes, or the file's error.
fn scenario_rows(found: &Value, active: &Value) -> Vec<Value> {
    if found["error"].is_string() {
        return vec![json!({ "name": found["name"], "error": found["error"] })];
    }
    let name = text(&found["name"]);
    list(&found["use"])
        .map(|usable| {
            let variant = text(usable)
                .strip_prefix(name)
                .and_then(|rest| rest.strip_prefix(':'));
            let details = variant.and_then(|key| list(&found["variants"]).find(|one| one["name"] == key)).unwrap_or(found);
            let preview = &details["preview"];
            let selected = active["source"] == name && active["variant"].as_str() == variant
                && active["fileId"] == found["fileId"];
            json!({
                "name": usable,
                "file": name,
                "variant": variant,
                "group": found["title"].as_str().unwrap_or(name),
                "title": preview["title"],
                "entries": preview["entries"],
                "about": preview["about"].as_str().or(details["description"].as_str()).or(found["description"].as_str()),
                "active": selected,
                "changed": selected && preview.is_object() && active["preview"].is_object() && *preview != active["preview"],
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    type Asked = Arc<Mutex<Vec<(String, Value)>>>;

    /// A panel whose dev session answers with `answer`.
    fn panel(
        answer: impl Fn(&str) -> Result<Value, ControlError> + Send + Sync + 'static,
    ) -> (Arc<MockPanel>, Asked) {
        let asked = Asked::default();
        let log = Arc::clone(&asked);
        let client: MockClient = Arc::new(move |name, params| {
            log.lock().unwrap().push((name.to_string(), params));
            answer(name)
        });
        let panel = MockPanel::with_client(Some(client), mpsc::channel().0);
        panel.set_shown(true);
        (panel, asked)
    }

    fn failed(code: &str) -> ControlError {
        ControlError {
            code: code.into(),
            message: format!("{code} happened"),
            data: None,
        }
    }

    fn status() -> Value {
        json!({
            "testRun": false, "changing": false, "transitionPending": false, "suspended": false,
            "mock": { "rest": "real", "whole": "real", "apps": [{
                "appid": "app",
                "rest": "real",
                "whole": "mixed",
                "selection": "none — default · live: all 'GET **/a'; lxdev mock reset to return",
                "keys": [
                    { "key": "GET **/a", "hits": 2, "selected": "mock" },
                    { "key": "native notes.list", "hits": 0, "selected": "real" },
                ],
                "unhandled": [{ "method": "GET", "url": "https://h/b", "key": "GET **/b",
                    "count": 1, "last": "2026-09-26T12:01:03.000Z" }],
                "errors": [],
                "fresh": { "reason": "load", "at": "2026-09-26T12:00:00.000Z" },
            }] },
            "functions": { "mocked": 1, "total": 2, "handlers": [
                { "function": "orders.submit", "mock": true, "hits": 3 },
            ] },
            "scenario": { "label": "wifi:b", "source": "wifi", "variant": "b", "appid": "app",
                "requests": 1, "rules": [{ "index": 1, "target": "GET **/w", "hits": 1 }] },
        })
    }

    #[test]
    fn a_status_is_laid_out_by_who_is_called() {
        let scenarios = [
            json!({ "name": "wifi", "title": "Wi-Fi", "description": null,
                "use": ["wifi", "wifi:b"], "variants": [{ "name": "b", "description": "Net B" }] }),
            json!({ "name": "broken", "error": "not valid JSON" }),
        ];
        let view = session_view(&status(), Some(&scenarios));
        let app = &view["apps"][0];
        assert_eq!(app["selection"], "none — default · live: all 'GET **/a'");
        assert_eq!(app["http"][0]["key"], "GET **/a");
        assert_eq!(app["native"][0]["key"], "native notes.list");
        assert_eq!(app["unhandled"][0]["last"], "12:01:03");
        assert_eq!(view["whole"], "mixed");
        assert_eq!(
            view["functions"]["rows"],
            json!([{ "key": "orders.submit", "hits": 3, "selected": "mock" }])
        );
        let rows = &view["scenarios"];
        assert_eq!(rows[0]["group"], "Wi-Fi");
        assert_eq!(rows[1]["about"], "Net B");
        assert_eq!(rows[1]["active"], true);
        assert_eq!(rows[2]["error"], "not valid JSON");
        let mut file = scenarios[0].clone();
        file["variants"][0]["preview"] = json!({"revision":"new","about":"Updated"});
        let mut current = status();
        current["scenario"]["preview"] = json!({"revision":"old","about":"Installed"});
        current["scenario"]["fileId"] = json!("app-b");
        file["fileId"] = json!("app-a");
        let other = session_view(&current, Some(std::slice::from_ref(&file)));
        assert_eq!(other["scenarios"][1]["active"], false);
        assert_eq!(other["scenarios"][1]["changed"], false);
        file["fileId"] = json!("app-b");
        let changed = session_view(&current, Some(&[file]));
        assert_eq!(changed["scenarios"][1]["changed"], true);
        assert_eq!(changed["scenario"]["preview"]["about"], "Installed");
        assert_eq!(view["scenario"]["label"], "wifi:b");
    }

    #[test]
    fn the_whole_selection_is_what_every_call_gets() {
        let apps = |whole: &[&str]| {
            json!({ "whole": "real", "apps": whole.iter()
                .map(|one| json!({ "whole": one })).collect::<Vec<_>>() })
        };
        let bare = |whole: &str| json!({ "whole": whole, "apps": [] });
        let functions = |mocked, total| json!({ "mocked": mocked, "total": total });
        for (mock, functions, expected) in [
            (apps(&["mock"]), Value::Null, "mock"),
            (apps(&["mock", "mock"]), functions(3, 3), "mock"),
            (apps(&["mock", "real"]), Value::Null, "mixed"),
            (apps(&["mixed"]), Value::Null, "mixed"),
            (apps(&["real"]), functions(0, 3), "real"),
            (apps(&["mock"]), functions(1, 3), "mixed"),
            // Without mocks, HTTP follows the session's selection.
            (bare("mock"), functions(3, 3), "mock"),
            (bare("real"), functions(3, 3), "mixed"),
            (bare("real"), functions(0, 0), "real"),
            // A companion that does not say now; one that has no part in it.
            (
                bare("real"),
                json!({ "unavailable": "timed out", "unknown": true }),
                "mixed",
            ),
            (
                bare("real"),
                json!({ "unavailable": "no mocks", "unknown": false }),
                "real",
            ),
        ] {
            assert_eq!(whole(&mock, &functions), expected, "{mock} {functions}");
        }
    }

    #[test]
    fn a_window_outside_a_dev_session_says_so_and_a_slow_one_keeps_what_it_knew() {
        let code = Arc::new(Mutex::new(None::<&str>));
        let now = Arc::clone(&code);
        let (panel, _) = panel(move |_| match *now.lock().unwrap() {
            Some(code) => Err(failed(code)),
            None => Ok(status()),
        });
        assert_eq!(panel.view(false)["phase"], "loading");
        panel.look(false);
        assert_eq!(panel.view(false)["phase"], "ready");
        assert!(panel.view(false)["note"].is_null());

        *code.lock().unwrap() = Some(companion::TIMEOUT);
        panel.look(false);
        let view = panel.view(false);
        assert_eq!(view["phase"], "ready");
        assert_eq!(
            view["note"],
            "The status cannot be read: request_timeout happened"
        );
        assert_eq!(view["session"]["apps"][0]["appid"], "app");
        // What it shows may be over by now: nothing changes on top of it.
        assert_eq!(view["stale"], true);
        assert!(!panel.change(method::RESET, json!({}), "Reset".into(), |_| {}));

        *code.lock().unwrap() = Some("connection_lost");
        panel.look(false);
        assert_eq!(panel.view(false)["phase"], "loading");
        assert!(panel.view(false)["session"].is_null());

        *code.lock().unwrap() = Some(companion::NOT_SENT);
        panel.look(false);
        let view = panel.view(false);
        assert_eq!(view["phase"], "offline");
        assert!(view["session"].is_null());

        assert!(
            MockPanel::with_client(None, mpsc::channel().0)
                .view(false)
                .is_null()
        );
    }

    #[test]
    fn a_change_is_one_at_a_time_and_its_failure_stays_until_the_next() {
        let (panel, asked) = panel(|name| match name {
            method::SELECT => Err(failed("partial_select")),
            method::CLEAR => Ok(json!({ "cleared": true, "restarted": "app" })),
            _ => Ok(status()),
        });
        let run = |name, doing: &str| {
            let (told, tell) = mpsc::channel();
            assert!(panel.change(name, json!({}), doing.into(), move |text| {
                told.send(text).unwrap();
            }));
            // Closed without a word when the change failed.
            let told = tell.recv().ok();
            // Another press may be on its way before the page shows the outcome.
            assert!(!panel.change(method::RESET, json!({}), "Again".into(), |_| {}));
            panel.look(false);
            told
        };
        panel.look(false);
        assert_eq!(run(method::SELECT, "All real"), None);
        assert_eq!(panel.view(true)["error"], "partial_select happened");
        let selected = asked.lock().unwrap()[2].clone();
        assert_eq!(selected.0, method::SELECT);
        assert_eq!(selected.1["timeoutMs"], 300_000);
        assert!(panel.view(true)["pending"].is_null());

        assert_eq!(
            run(method::CLEAR, "No scenario").as_deref(),
            Some("No scenario, reloaded app")
        );
        assert!(panel.view(true)["error"].is_null());

        // Half a change is not shown.
        panel.lock().pending = Some("Reset".into());
        asked.lock().unwrap().clear();
        panel.look(true);
        assert!(asked.lock().unwrap().is_empty());
        assert!(!panel.change(method::RESET, json!({}), "Again".into(), |_| {}));
        assert_eq!(panel.view(true)["pending"], "Reset");
    }

    #[test]
    fn what_the_tab_knew_is_stale_after_a_change_and_when_it_comes_back() {
        let (panel, asked) = panel(|name| match name {
            method::SCENARIOS => Err(failed("busy")),
            _ => Ok(status()),
        });
        let stale = || panel.view(false)["stale"] == true;
        assert!(stale());
        panel.look(true);
        assert!(!stale());
        // An unread list is not an empty one.
        assert_eq!(
            panel.view(false)["scenariosNote"],
            "The scenarios cannot be read: busy happened"
        );
        assert!(panel.view(false)["session"]["scenarios"].is_null());

        panel.finish(Ok(json!({})), |_| {});
        assert!(stale());
        panel.look(false);
        assert!(!stale());

        panel.set_shown(true);
        assert!(!stale(), "it was shown all along");
        panel.set_shown(false);
        panel.set_shown(true);
        assert!(stale());

        // Nothing is asked for a tab nobody looks at.
        asked.lock().unwrap().clear();
        panel.set_shown(false);
        panel.look(true);
        panel.set_shown(true);
        panel.close();
        panel.look(true);
        assert!(asked.lock().unwrap().is_empty());
    }

    #[test]
    fn a_status_asked_for_before_a_change_is_dropped() {
        let held: Arc<Mutex<Option<Arc<MockPanel>>>> = Arc::default();
        let inside = Arc::clone(&held);
        let (panel, _) = panel(move |_| {
            // The change starts while the status is on its way.
            if let Some(panel) = inside.lock().unwrap().as_ref() {
                panel.lock().changes += 1;
            }
            Ok(status())
        });
        *held.lock().unwrap() = Some(Arc::clone(&panel));
        panel.look(false);
        assert!(panel.view(false)["session"].is_null());
        *held.lock().unwrap() = None;
        panel.look(false);
        assert!(panel.view(false)["session"].is_object());
    }
}
