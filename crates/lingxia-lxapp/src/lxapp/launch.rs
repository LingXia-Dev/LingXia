//! The first page: the one asked for, when `App.onOpen` lets it open, else the start page, which
//! `App.onLaunch` may pick. An open of an lxapp that is not open waits for them, at most
//! [`DECISION_BUDGET`], before the host shows a page.

use super::LxApp;
use std::collections::BTreeSet;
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

    /// Whether it opens a page of this lxapp, which another lxapp or a URL is not.
    pub(crate) fn is_page(&self) -> bool {
        let Self::Target(target) = self else {
            return false;
        };
        serde_json::from_str::<serde_json::Value>(target).is_ok_and(|target| {
            (target.get("page").is_some() || target.get("tab").is_some())
                && target.get("app").is_none()
                && target.get("url").is_none()
        })
    }
}

/// The answer the open under way waits for, and the start page of its Logic's first open.
#[derive(Default)]
pub(crate) struct LaunchGate {
    state: Mutex<GateState>,
    decided: Condvar,
}

#[derive(Default)]
struct GateState {
    /// The number of the last request.
    last: u64,
    /// Answers still pending up to this number are stale.
    settled: u64,
    /// Only a newer local page displaces a page already granted.
    last_page: u64,
    /// The open that waits, until it has its answer or gives up.
    waits: Option<u64>,
    defer_pick: bool,
    answer: Option<Answer>,
    /// Requests yet to be answered that no open waits for. The start page `onLaunch` picks late
    /// gives way to them.
    unanswered: BTreeSet<u64>,
    /// `onLaunch` has settled.
    launched: bool,
    /// The target it picked, until an open shows a first page.
    start: Option<String>,
    first: First,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum First {
    #[default]
    None,
    /// The start page showed before `onLaunch` could pick another.
    Unpicked,
    Shown,
}

/// What became of an answer.
#[derive(Debug, PartialEq)]
pub(crate) enum Taken {
    /// The open that waited for it shows the first page by it.
    Yes,
    /// It is to be followed once the lxapp is open.
    Late,
    /// It opens nothing any more.
    Overtaken,
}

impl LaunchGate {
    /// The number of the next request, which goes with the question.
    pub(crate) fn number(&self) -> u64 {
        let mut state = self.lock();
        state.last += 1;
        let number = state.last;
        state.unanswered.insert(number);
        number
    }

    /// Request `number` came to nothing.
    pub(crate) fn forget(&self, number: u64) {
        self.lock().unanswered.remove(&number);
    }

    pub(crate) fn settled(&self) -> u64 {
        self.lock().settled
    }

    pub(crate) fn last_page(&self) -> u64 {
        self.lock().last_page
    }

    /// The next request, whose open waits for the answer.
    pub(crate) fn begin(&self) -> u64 {
        let mut state = self.lock();
        state.last += 1;
        state.waits = Some(state.last);
        state.defer_pick = false;
        state.answer = None;
        state.last
    }

    /// The Logic that would answer is gone or never came: the open goes on at once.
    pub(crate) fn reset(&self) {
        let mut state = self.lock();
        *state = GateState {
            last: state.last,
            settled: state.settled,
            last_page: state.last_page,
            ..Default::default()
        };
        self.decided.notify_all();
    }

    /// `onLaunch` settled on `start`.
    pub(crate) fn launched(&self, start: Option<String>) {
        let mut state = self.lock();
        state.launched = true;
        state.start = start.filter(|_| state.first != First::Shown);
    }

    /// The lxapp closed: what `onOpen` has yet to answer opens nothing in the next open.
    pub(crate) fn drop_requests(&self) {
        let mut state = self.lock();
        state.settled = state.last;
        state.unanswered.clear();
    }

    /// The answer to request `number`. `decides`: it opens something or says that nothing opens,
    /// so an older request gives way to it.
    pub(crate) fn record(&self, number: u64, answer: &Answer, decides: bool) -> Taken {
        let mut state = self.lock();
        state.unanswered.remove(&number);
        let overtaken = number <= state.settled;
        // Another lxapp or a URL is followed once the start page shows.
        let local = answer.is_page();
        let first = !overtaken && (local || !matches!(answer, Answer::Target(_)));
        let waited = state.waits == Some(number);
        if waited {
            state.waits = None;
            state.answer = Some(if first {
                answer.clone()
            } else {
                Answer::Handled
            });
            self.decided.notify_all();
        }
        if overtaken {
            return Taken::Overtaken;
        }
        if decides {
            state.settled = number;
            if local || matches!(answer, Answer::Asked) {
                state.last_page = number;
            }
        }
        if waited && first {
            Taken::Yes
        } else {
            Taken::Late
        }
    }

    pub(crate) fn deciding(&self) -> bool {
        self.lock().waits.is_some()
    }

    pub(crate) fn needs_page(&self) {
        let mut state = self.lock();
        if let Some(number) = state.waits.take() {
            state.unanswered.insert(number);
            state.answer = Some(Answer::Handled);
            // Logic can return a page before the opening thread wakes. Its choice is late too.
            if !state.launched {
                state.first = First::Unpicked;
                state.defer_pick = true;
            }
            self.decided.notify_all();
        }
    }

    /// The answer, or `None` when it did not come in time. `withholds`, read then, says whether
    /// something asked for may still open.
    fn wait(&self, give_up: Instant, withholds: impl Fn() -> bool) -> Option<Answer> {
        let mut state = self.lock();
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
        let answer = state.answer.take();
        if let Some(unanswered) = state.waits.take()
            && withholds()
        {
            state.unanswered.insert(unanswered);
        }
        answer
    }

    /// The first page is the start page: the target `onLaunch` picked for it, if it did.
    pub(crate) fn start_page(&self) -> Option<String> {
        let mut state = self.lock();
        if std::mem::take(&mut state.defer_pick) {
            return None;
        }
        // Something asked for opens over it already, before `onLaunch` settled.
        state.first = match state.launched || state.first == First::Shown {
            true => First::Shown,
            false => First::Unpicked,
        };
        state.start.take()
    }

    /// Something asked for opens: nothing goes to the start page any more.
    pub(crate) fn opens_asked(&self) {
        let mut state = self.lock();
        state.first = First::Shown;
        state.start = None;
    }

    /// The start page `onLaunch` picked after another had to be shown for it, once nothing asked
    /// for can open in its place. An open that waits takes it by itself.
    pub(crate) fn late_start_page(&self) -> Option<String> {
        let mut state = self.lock();
        let asked = state.waits.is_some() || !state.unanswered.is_empty();
        if state.first != First::Unpicked || !state.launched || asked {
            return None;
        }
        state.first = First::Shown;
        state.start.take()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, GateState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The first page an open tells the host to show, until the host reports it. The page has its
/// params already; the host reports the bare path.
#[derive(Debug)]
pub(crate) struct FirstPage {
    pub(crate) number: u64,
    pub(crate) path: String,
    pub(crate) query: String,
    /// It was asked for or picked, rather than the page the lxapp starts at anyway.
    pub(crate) chosen: bool,
    /// A start page, including one picked by onLaunch. A request and its answer lead back home.
    pub(crate) start: bool,
}

impl FirstPage {
    pub(crate) fn url(&self) -> String {
        match self.query.is_empty() {
            true => self.path.clone(),
            false => format!("{}?{}", self.path, self.query),
        }
    }
}

impl LxApp {
    /// The path and query of the page a `{ page | tab, params? }` target names.
    pub(crate) fn target_page(&self, target: &str) -> Result<(String, String), String> {
        first_page(target, |name| self.find_page_path_by_name(name))
    }

    /// The first page, which Logic may choose; `opens` is the path and query of the open. `asks`
    /// says the open asks for something, `names_page` that it names a page, and `request` is the
    /// number sent to Logic, if any.
    pub(crate) fn await_first_page(
        &self,
        opens: (String, String),
        asks: bool,
        names_page: bool,
        request: Option<u64>,
    ) -> FirstPage {
        let number = request.unwrap_or_else(|| self.launch_gate.settled());
        let first = |(path, query), chosen, start| FirstPage {
            number,
            path,
            query,
            chosen,
            start,
        };
        let page_of = |target: String| self.target_page(&target).ok();
        let answer = match request {
            // Logic that has yet to run lxapp.ts may still have an `onOpen`: what is asked waits.
            Some(_) => self.launch_gate.wait(Instant::now() + DECISION_BUDGET, || {
                asks && self.has_on_open() != Some(false)
            }),
            None => Some(Answer::Asked),
        };
        if answer.is_none() {
            crate::warn!(
                "App.onLaunch and App.onOpen did not decide within {} ms; opening the start page",
                DECISION_BUDGET.as_millis()
            )
            .with_appid(self.appid.clone());
        }
        match answer {
            Some(Answer::Asked) if names_page => {
                self.launch_gate.opens_asked();
                return first(opens, true, false);
            }
            Some(Answer::Target(target)) => {
                if let Some(page) = page_of(target) {
                    self.launch_gate.opens_asked();
                    return first(page, true, false);
                }
            }
            _ => {}
        }
        match self.launch_gate.start_page().and_then(page_of) {
            Some(picked) => first(picked, true, true),
            None if asks => first(self.start_page(), false, true),
            None => first(opens, false, true),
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
            recorder.record(first, &page("home"), true)
        });
        let waited = gate.wait(now() + Duration::from_secs(5), || true);
        assert_eq!(waited, Some(page("home")));
        assert_eq!(answers.join().unwrap(), Taken::Yes);

        // Given up on, it is followed when it comes.
        let late = gate.begin();
        assert_eq!(gate.wait(now() + Duration::from_millis(20), || true), None);
        assert_eq!(gate.record(late, &Answer::Asked, true), Taken::Late);

        // The answer to an earlier open is not taken for the next one's.
        let (earlier, next) = (gate.begin(), gate.begin());
        let taken = gate.record(earlier, &page("onboarding"), true);
        assert_eq!(taken, Taken::Late);
        assert_eq!(gate.record(next, &Answer::Asked, true), Taken::Yes);
        assert_eq!(gate.wait(now(), || true), Some(Answer::Asked));

        // A URL is no first page: the lxapp opens, and then it is gone to.
        let url = Answer::from_json(Some(r#"{"url":"https://example.com"}"#.into()));
        let elsewhere = gate.begin();
        assert_eq!(gate.record(elsewhere, &url, true), Taken::Late);
        assert_eq!(gate.wait(now(), || true), Some(Answer::Handled));

        // Logic restarts while an open waits: nothing is left that holds the next one's pick.
        gate.begin();
        gate.reset();
        assert_eq!(gate.wait(now(), || true), None);
        assert_eq!(gate.start_page(), None);
        gate.launched(Some("picked".into()));
        assert_eq!(gate.late_start_page(), Some("picked".into()));
    }

    #[test]
    fn only_a_local_page_displaces_a_page_already_granted() {
        let gate = LaunchGate::default();
        let granted = gate.number();
        gate.record(granted, &page("home"), true);
        for answer in [
            Answer::Handled,
            Answer::Target(r#"{"url":"https://example.com"}"#.into()),
            Answer::Target(r#"{"app":"other","page":"home"}"#.into()),
        ] {
            let pending = gate.number();
            gate.record(gate.number(), &answer, true);
            assert_eq!(gate.record(pending, &Answer::Asked, true), Taken::Overtaken);
            assert_eq!(gate.last_page(), granted);
        }
    }

    #[test]
    fn a_choice_after_a_dialog_is_late_even_if_the_opener_has_yet_to_wake() {
        let gate = LaunchGate::default();
        let request = gate.begin();
        gate.needs_page();
        gate.launched(Some("picked".into()));
        assert_eq!(gate.record(request, &Answer::Asked, false), Taken::Late);
        assert_eq!(gate.wait(Instant::now(), || false), Some(Answer::Handled));
        assert_eq!(gate.start_page(), None);
        assert_eq!(gate.late_start_page().as_deref(), Some("picked"));
    }

    #[test]
    fn a_start_page_picked_beside_an_open_that_waits_is_left_to_it() {
        let picked = || Some("picked".to_string());
        let now = Instant::now;
        // The host shows home, a tap waits for `onOpen`, and `onLaunch` picks meanwhile.
        for handled in [true, false] {
            let gate = LaunchGate::default();
            assert_eq!(gate.start_page(), None);
            let tap = gate.begin();
            gate.launched(picked());
            assert_eq!(gate.late_start_page(), None);
            let answer = match handled {
                true => Answer::Handled,
                false => Answer::Asked,
            };
            gate.record(tap, &answer, true);
            assert_eq!(gate.wait(now(), || true), Some(answer));
            if handled {
                assert_eq!(gate.start_page(), picked());
            } else {
                gate.opens_asked();
            }
            assert_eq!(gate.late_start_page(), None);
        }

        // Home shows after the page of a tap was let through: no pick goes over it, nor waits for
        // the next open.
        let gate = LaunchGate::default();
        gate.opens_asked();
        assert_eq!(gate.start_page(), None);
        gate.launched(picked());
        assert_eq!(gate.late_start_page(), None);
        assert_eq!(gate.start_page(), None);
    }

    #[test]
    fn a_late_start_page_waits_for_what_was_asked_and_gives_way_to_it() {
        let picked = || Some("picked".to_string());
        // Picked in time it is the first page, and of the first open only.
        let gate = LaunchGate::default();
        gate.launched(picked());
        assert_eq!(gate.start_page(), picked());
        assert_eq!(gate.start_page(), None);
        assert_eq!(gate.late_start_page(), None);

        for opens in [true, false] {
            let gate = LaunchGate::default();
            let asked = gate.begin();
            assert_eq!(gate.wait(Instant::now(), || true), None);
            assert_eq!(gate.start_page(), None);
            gate.launched(picked());
            assert_eq!(gate.late_start_page(), None, "onOpen has yet to answer");
            gate.record(asked, &Answer::Asked, true);
            if opens {
                gate.opens_asked();
            }
            assert_eq!(gate.late_start_page(), picked().filter(|_| !opens));
            assert_eq!(gate.late_start_page(), None);
        }
    }
}
