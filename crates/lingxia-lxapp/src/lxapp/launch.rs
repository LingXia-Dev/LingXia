//! The first page: `App.onLaunch`, then `App.onOpen` for what was asked, may name it. An open of
//! an lxapp that is not open waits for that answer, at most [`DECISION_BUDGET`], before the host
//! shows a page.

use super::LxApp;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// How long `onLaunch` plus `onOpen` may hold the launch face.
const DECISION_BUDGET: Duration = Duration::from_millis(1500);

/// What an App hook answered to what an open asks for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Answer {
    /// Nothing: what was asked for opens.
    Asked,
    /// The lxapp dealt with it, or the hook failed: nothing asked for opens.
    Handled,
    /// A `NavTarget` as JSON, in place of the page asked for.
    Target(String),
}

impl Answer {
    /// From what App.js returned, as JSON.
    pub(crate) fn from_json(json: Option<String>) -> Self {
        match json.as_deref() {
            None | Some("null") => Self::Asked,
            Some(r#""handled""#) => Self::Handled,
            Some(target) => Self::Target(target.to_string()),
        }
    }

    /// Whether it can be the first page of an lxapp, which another lxapp or a URL cannot.
    fn can_be_first(&self) -> bool {
        let Self::Target(target) = self else {
            return true;
        };
        serde_json::from_str::<serde_json::Value>(target).is_ok_and(|target| {
            (target.get("page").is_some() || target.get("tab").is_some())
                && target.get("app").is_none()
                && target.get("url").is_none()
        })
    }
}

/// The answer the open under way waits for.
#[derive(Default)]
pub(crate) struct LaunchGate {
    state: Mutex<GateState>,
    decided: Condvar,
}

#[derive(Default)]
struct GateState {
    last: u64,
    /// The open that waits, until it has its answer or gives up.
    waits: Option<u64>,
    answer: Option<Answer>,
    /// The open that gave up showed the start page in place of the page asked for.
    withheld: Option<u64>,
}

/// What became of an answer.
#[derive(Debug, PartialEq)]
pub(crate) enum Taken {
    /// The open that waited for it shows the first page by it.
    Yes,
    /// It is to be followed once the lxapp is open. `asked`: also when it is [`Answer::Asked`],
    /// as the page asked for has not opened.
    Late { asked: bool },
}

impl LaunchGate {
    /// An open starts to wait; the number goes with the question.
    pub(crate) fn begin(&self) -> u64 {
        let mut state = self.lock();
        state.last += 1;
        state.waits = Some(state.last);
        state.answer = None;
        state.last
    }

    /// Nothing will answer: the open goes on at once.
    pub(crate) fn abandon(&self) {
        self.lock().waits = None;
        self.decided.notify_all();
    }

    pub(crate) fn record(&self, gate: u64, answer: &Answer) -> Taken {
        let mut state = self.lock();
        if state.waits != Some(gate) {
            let asked = state.withheld == Some(gate);
            return Taken::Late { asked };
        }
        state.waits = None;
        let first = answer.can_be_first();
        state.answer = Some(if first {
            answer.clone()
        } else {
            Answer::Handled
        });
        self.decided.notify_all();
        if first {
            Taken::Yes
        } else {
            Taken::Late { asked: false }
        }
    }

    /// The answer, or `None` when it did not come in time. `withholds`, read then, says whether
    /// the page asked for stays closed.
    fn wait(&self, give_up: Instant, withholds: impl Fn() -> bool) -> Option<Answer> {
        let mut state = self.lock();
        let gate = state.waits;
        while state.waits.is_some() {
            let left = give_up.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            state = self
                .decided
                .wait_timeout(state, left)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
        }
        state.waits = None;
        let answer = state.answer.take();
        if answer.is_none() && withholds() {
            state.withheld = gate;
        }
        answer
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, GateState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl LxApp {
    /// The first page Logic chose, as a page path and query; `None` keeps the page asked for.
    /// `asks` says the open asks for something, `names_page` that it names a page.
    pub(crate) fn await_first_page(
        &self,
        asks: bool,
        names_page: bool,
    ) -> Option<(String, String)> {
        // Logic that has yet to run lxapp.ts may still have an `onOpen`: the page waits for it.
        let withholds = || match self.has_on_open() {
            Some(has) => asks && has,
            None => names_page,
        };
        let start_page = || withholds().then(|| (self.initial_route(), String::new()));
        let Some(answer) = self
            .launch_gate
            .wait(Instant::now() + DECISION_BUDGET, withholds)
        else {
            crate::warn!(
                "App.onLaunch and App.onOpen did not decide within {} ms; opening the start page",
                DECISION_BUDGET.as_millis()
            )
            .with_appid(self.appid.clone());
            return start_page();
        };
        let target = match answer {
            Answer::Asked => return None,
            Answer::Handled => return start_page(),
            Answer::Target(target) => target,
        };
        match first_page(&target, |name| self.find_page_path_by_name(name)) {
            Ok(page) => Some(page),
            Err(reason) => {
                crate::warn!("launch destination ignored: {reason}").with_appid(self.appid.clone());
                start_page()
            }
        }
    }
}

/// A `{ page | tab, params? }` target as a page path and query.
fn first_page(
    target: &str,
    page_path: impl Fn(&str) -> Option<String>,
) -> Result<(String, String), String> {
    let value: serde_json::Value =
        serde_json::from_str(target).map_err(|error| format!("{target}: {error}"))?;
    let Some(name) = value
        .get("page")
        .or_else(|| value.get("tab"))
        .and_then(|name| name.as_str())
    else {
        return Err(format!("{target} names no page or tab"));
    };
    let path = page_path(name).ok_or_else(|| format!("no page named '{name}'"))?;
    let query = match value.get("params") {
        Some(params) if !params.is_null() => {
            crate::startup::append_page_query(String::new(), params)?
                .trim_start_matches('?')
                .to_string()
        }
        _ => String::new(),
    };
    Ok((path, query))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn pages(name: &str) -> Option<String> {
        (name == "onboarding" || name == "home").then(|| format!("pages/{name}/index"))
    }

    fn page(name: &str) -> Answer {
        Answer::Target(format!(r#"{{"page":"{name}"}}"#))
    }

    #[test]
    fn a_page_or_tab_target_names_the_first_page() {
        assert_eq!(
            first_page(
                r#"{"page":"onboarding","params":{"step":2,"from":"link"}}"#,
                pages
            ),
            Ok((
                "pages/onboarding/index".to_string(),
                "from=link&__lxparams=%7B%22step%22%3A2%7D".to_string()
            ))
        );
        assert_eq!(
            first_page(r#"{"tab":"home"}"#, pages),
            Ok(("pages/home/index".to_string(), String::new()))
        );
        assert!(first_page(r#"{"page":"missing"}"#, pages).is_err());
    }

    #[test]
    fn an_open_takes_its_own_answer_and_leaves_a_late_one_to_be_followed() {
        let now = || Instant::now();
        let gate = Arc::new(LaunchGate::default());
        let first = gate.begin();
        let recorder = Arc::clone(&gate);
        let answers = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(10));
            recorder.record(first, &page("home"))
        });
        let waited = gate.wait(now() + Duration::from_secs(5), || true);
        assert_eq!(waited, Some(page("home")));
        assert_eq!(answers.join().unwrap(), Taken::Yes);

        // Given up on: what was asked is still to open, unless it opened then.
        for withholds in [true, false] {
            let late = gate.begin();
            let waited = gate.wait(now() + Duration::from_millis(20), || withholds);
            assert_eq!(waited, None);
            let taken = gate.record(late, &Answer::Asked);
            assert_eq!(taken, Taken::Late { asked: withholds });
        }

        // The answer to an earlier open is not taken for the next one's.
        let (earlier, next) = (gate.begin(), gate.begin());
        let taken = gate.record(earlier, &page("onboarding"));
        assert_eq!(taken, Taken::Late { asked: false });
        assert_eq!(gate.record(next, &Answer::Asked), Taken::Yes);
        assert_eq!(gate.wait(now(), || true), Some(Answer::Asked));

        // A URL is no first page: the lxapp opens, and then it is gone to.
        let url = Answer::from_json(Some(r#"{"url":"https://example.com"}"#.into()));
        let elsewhere = gate.begin();
        assert_eq!(gate.record(elsewhere, &url), Taken::Late { asked: false });
        assert_eq!(gate.wait(now(), || true), Some(Answer::Handled));
    }
}
