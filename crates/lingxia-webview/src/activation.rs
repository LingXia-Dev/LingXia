//! What an engine's word that the person asked for a navigation is worth.
//!
//! It counts for the acts that no view sees: a screen reader, a switch or a voice presses a link by
//! an accessibility action, and WebView2 keeps ordinary keys (Enter, Space) from its host. The three
//! Chromium engines say it of a navigation that follows an act of the person. WebKit says it of any
//! link, also one a script clicks, and is believed only while VoiceOver or Switch Control runs.

use std::time::{Duration, Instant};

/// How long Chromium lets one act of the person last (`kActivationLifespan`): for that time a
/// script's navigations pass as the person's.
pub(crate) const TRANSIENT_ACTIVATION: Duration = Duration::from_secs(5);

#[cfg(any(target_os = "windows", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EngineWord {
    /// The person did not ask.
    Nothing,
    /// The person acted, and the host had not seen it.
    Act,
    /// No more than the act before says already.
    SameAct,
}

/// One act of the person is reported once, however many navigations the engine credits to it.
#[derive(Debug, Default)]
pub struct EngineActivation {
    last_act: Option<Instant>,
    #[cfg(any(target_os = "windows", test))]
    host_loads: bool,
    #[cfg(any(target_os = "windows", test))]
    host_navigation: Option<u64>,
    /// The last navigation credited to the person. A redirect of it says so again, however late.
    #[cfg(any(target_os = "windows", test))]
    credited: Option<u64>,
    /// The last act has led to another app already.
    #[cfg(any(target_os = "windows", test))]
    led_out: bool,
}

impl EngineActivation {
    /// Whether this report tells of an act no other has told of. One the view saw always does; one
    /// known only by the engine's word (`by_engine`) may be the act before.
    pub fn is_new_act(&mut self, by_engine: bool, now: Instant) -> bool {
        let same = by_engine
            && self
                .last_act
                .is_some_and(|last_act| now.duration_since(last_act) < TRANSIENT_ACTIVATION);
        if !same {
            self.last_act = Some(now);
            #[cfg(any(target_os = "windows", test))]
            {
                self.led_out = false;
            }
        }
        !same
    }

    /// The host saw the person act.
    #[cfg(any(target_os = "windows", test))]
    pub(crate) fn seen(&mut self, now: Instant) {
        self.is_new_act(false, now);
    }

    /// The next navigation is one the host asks for, which the engine credits to the person.
    #[cfg(any(target_os = "windows", test))]
    pub(crate) fn host_loads(&mut self) {
        self.host_loads = true;
    }

    /// Navigation `id` sets out, or is redirected.
    #[cfg(any(target_os = "windows", test))]
    pub(crate) fn navigates(&mut self, id: u64, user_initiated: bool, now: Instant) -> EngineWord {
        if std::mem::take(&mut self.host_loads) {
            self.host_navigation = Some(id);
        }
        if self.host_navigation == Some(id) {
            return EngineWord::Nothing;
        }
        if user_initiated && self.credited.replace(id) == Some(id) {
            return EngineWord::SameAct;
        }
        self.asks(user_initiated, now)
    }

    /// Whether the person asked, by `word`, for an address that `leads_out` to another app or not.
    /// One act opens one app and is used up then, or a script could start several while the engine
    /// goes on crediting it.
    #[cfg(any(target_os = "windows", test))]
    pub(crate) fn by_person(&mut self, word: EngineWord, leads_out: bool) -> bool {
        let asked = word != EngineWord::Nothing && !self.led_out;
        self.led_out |= asked && leads_out;
        asked
    }

    /// The document asks for something the person may have asked for.
    #[cfg(any(target_os = "windows", test))]
    pub(crate) fn asks(&mut self, user_initiated: bool, now: Instant) -> EngineWord {
        if !user_initiated {
            return EngineWord::Nothing;
        }
        if self.is_new_act(true, now) {
            EngineWord::Act
        } else {
            EngineWord::SameAct
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_key_counts_once_while_the_engine_goes_on_crediting_it() {
        let mut engine = EngineActivation::default();
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        assert_eq!(engine.navigates(1, false, at(0)), EngineWord::Nothing);
        assert_eq!(engine.navigates(2, true, at(100)), EngineWord::Act);
        for (id, ms) in [(3, 200), (4, 2_000), (5, 4_900)] {
            assert_eq!(engine.navigates(id, true, at(ms)), EngineWord::SameAct);
        }
        assert_eq!(engine.navigates(6, true, at(5_200)), EngineWord::Act);
    }

    #[test]
    fn a_click_the_host_saw_is_not_counted_again() {
        let mut engine = EngineActivation::default();
        let start = Instant::now();
        engine.seen(start);
        let soon = start + Duration::from_millis(50);
        assert_eq!(engine.navigates(1, true, soon), EngineWord::SameAct);
        assert_eq!(engine.asks(true, soon), EngineWord::SameAct);
    }

    #[test]
    fn a_late_redirect_is_no_new_act() {
        let mut engine = EngineActivation::default();
        let start = Instant::now();
        let late = start + Duration::from_secs(8);
        assert_eq!(engine.navigates(1, true, start), EngineWord::Act);
        assert_eq!(engine.navigates(1, true, late), EngineWord::SameAct);
        assert_eq!(engine.navigates(2, true, late), EngineWord::Act);
    }

    #[test]
    fn a_tap_the_view_sees_always_counts() {
        let mut engine = EngineActivation::default();
        let start = Instant::now();
        assert!(engine.is_new_act(true, start));
        for ms in [10, 20] {
            assert!(engine.is_new_act(false, start + Duration::from_millis(ms)));
        }
        assert!(!engine.is_new_act(true, start + Duration::from_millis(30)));
    }

    #[test]
    fn a_load_of_the_hosts_is_no_act_wherever_it_is_redirected() {
        let mut engine = EngineActivation::default();
        let now = Instant::now();
        engine.host_loads();
        assert_eq!(engine.navigates(7, true, now), EngineWord::Nothing);
        assert_eq!(engine.navigates(7, true, now), EngineWord::Nothing);
        assert_eq!(engine.navigates(8, true, now), EngineWord::Act);
    }

    #[test]
    fn one_act_leads_to_one_other_app() {
        let mut engine = EngineActivation::default();
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let by_person = |engine: &mut EngineActivation, id, credited, leads_out, ms| {
            let word = engine.navigates(id, credited, at(ms));
            engine.by_person(word, leads_out)
        };
        engine.seen(at(0));
        assert!(!by_person(&mut engine, 1, false, true, 5));
        assert!(by_person(&mut engine, 2, true, false, 10));
        assert!(by_person(&mut engine, 3, true, true, 20));
        assert!(!by_person(&mut engine, 4, true, true, 30));
        assert!(!by_person(&mut engine, 5, true, false, 40));
        engine.seen(at(1_000));
        assert!(by_person(&mut engine, 6, true, true, 1_010));
    }

    #[test]
    fn a_link_is_the_persons_however_often_the_engine_credits_it_but_a_host_load_never_is() {
        let mut engine = EngineActivation::default();
        let now = Instant::now();
        let by_person = |engine: &mut EngineActivation, id, credited| {
            let word = engine.navigates(id, credited, now);
            engine.by_person(word, false)
        };
        engine.host_loads();
        for _redirect in 0..2 {
            assert!(!by_person(&mut engine, 1, true));
        }
        assert!(!by_person(&mut engine, 2, false));
        engine.seen(now);
        for _redirect in 0..2 {
            assert!(by_person(&mut engine, 3, true));
        }
    }
}
