//! Which document requests may leave the machine.
//!
//! WebView2 fetches a page while it is still asking whether the document may go there, and a
//! cancelled navigation does not take that request back. It names no navigation with a request
//! either, so the latest word on an address speaks for the requests to it.

use std::collections::VecDeque;

/// Far more than the navigations a document can have under way at once.
const REMEMBERED: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Word {
    Deciding,
    Loads,
    Cancelled,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Passes,
    Stopped,
    /// Nobody has decided on the address yet.
    Waits,
}

/// `R` is a request that is held back.
pub(super) struct DocumentRequests<R> {
    /// One word for each address, the newest last.
    words: VecDeque<(String, Word)>,
    waiting: Vec<(u64, String, R)>,
    next_id: u64,
}

impl<R> Default for DocumentRequests<R> {
    fn default() -> Self {
        Self {
            words: VecDeque::new(),
            waiting: Vec::new(),
            next_id: 0,
        }
    }
}

impl<R> DocumentRequests<R> {
    /// A navigation to `url` begins, and with it what was said of the address before is void.
    pub(super) fn begins(&mut self, url: &str) {
        self.say(url, Word::Deciding);
    }

    /// Whether that navigation loads. Answers the requests that waited to hear it.
    pub(super) fn decided(&mut self, url: &str, loads: bool) -> Vec<R> {
        self.say(url, if loads { Word::Loads } else { Word::Cancelled });
        let address = address(url);
        self.waiting
            .extract_if(.., |(_, waits_for, _)| waits_for == address)
            .map(|(_, _, request)| request)
            .collect()
    }

    pub(super) fn verdict(&self, url: &str) -> Verdict {
        match self.word(address(url)) {
            Some(Word::Loads) => Verdict::Passes,
            Some(Word::Cancelled) => Verdict::Stopped,
            Some(Word::Deciding) | None => Verdict::Waits,
        }
    }

    /// Holds `request` back until [`Self::decided`] or [`Self::overdue`] hands it out.
    pub(super) fn waits(&mut self, url: &str, request: R) -> u64 {
        self.next_id += 1;
        self.waiting
            .push((self.next_id, address(url).to_string(), request));
        self.next_id
    }

    /// The request `id`, if no navigation has come for it: it belongs to none.
    pub(super) fn overdue(&mut self, id: u64) -> Option<R> {
        let at = self.waiting.iter().position(|(it, ..)| *it == id)?;
        let decided_soon = self.word(&self.waiting[at].1).is_some();
        (!decided_soon).then(|| self.waiting.remove(at).2)
    }

    fn word(&self, address: &str) -> Option<Word> {
        let said = self.words.iter().find(|(it, _)| it == address);
        said.map(|(_, word)| *word)
    }

    fn say(&mut self, url: &str, word: Word) {
        let address = address(url);
        self.words.retain(|(it, _)| it != address);
        if self.words.len() == REMEMBERED {
            self.words.pop_front();
        }
        self.words.push_back((address.to_string(), word));
    }
}

/// A request carries no fragment.
fn address(url: &str) -> &str {
    url.split('#').next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DONE: &str = "https://app.example/done?code=c";
    const PAGE: &str = "https://login.example/";

    fn go(requests: &mut DocumentRequests<&'static str>, url: &str, loads: bool) {
        requests.begins(url);
        assert!(requests.decided(url, loads).is_empty());
    }

    #[test]
    fn a_cancelled_navigation_keeps_its_request_here_whatever_starts_beside_it() {
        let mut requests = DocumentRequests::default();
        go(&mut requests, DONE, false);
        go(&mut requests, PAGE, true);
        assert_eq!(requests.verdict(DONE), Verdict::Stopped);
        assert_eq!(requests.verdict(PAGE), Verdict::Passes);
    }

    #[test]
    fn the_same_address_loads_when_a_later_navigation_may_go_there() {
        let mut requests = DocumentRequests::default();
        go(&mut requests, DONE, false);
        requests.begins(DONE);
        assert_eq!(requests.verdict(DONE), Verdict::Waits);
        requests.decided(DONE, true);
        assert_eq!(requests.verdict(DONE), Verdict::Passes);
    }

    #[test]
    fn a_request_that_comes_before_the_decision_waits_for_it() {
        for loads in [true, false] {
            let mut requests = DocumentRequests::default();
            assert_eq!(requests.verdict(DONE), Verdict::Waits);
            let early = requests.waits(DONE, "early");
            requests.waits(PAGE, "another");
            requests.begins(DONE);
            assert_eq!(requests.overdue(early), None, "the decision is under way");
            requests.waits(DONE, "meanwhile");
            assert_eq!(requests.decided(DONE, loads), ["early", "meanwhile"]);
            assert_eq!(requests.overdue(early), None);
        }
    }

    #[test]
    fn a_request_without_a_navigation_goes_on_after_its_wait() {
        let mut requests = DocumentRequests::default();
        let id = requests.waits(PAGE, "prefetch");
        assert_eq!(requests.overdue(id), Some("prefetch"));
        assert!(requests.decided(PAGE, true).is_empty());
    }

    #[test]
    fn a_request_is_told_without_the_fragment_of_its_navigation() {
        let mut requests = DocumentRequests::default();
        go(&mut requests, "https://app.example/done?code=c#top", false);
        assert_eq!(requests.verdict(DONE), Verdict::Stopped);
        let other = "https://app.example/done?code=other";
        assert_eq!(requests.verdict(other), Verdict::Waits);
    }

    #[test]
    fn old_words_give_way_to_new_ones() {
        let mut requests = DocumentRequests::default();
        go(&mut requests, PAGE, false);
        for n in 0..REMEMBERED {
            go(&mut requests, &format!("{PAGE}{n}"), false);
        }
        assert_eq!(requests.verdict(PAGE), Verdict::Waits);
        assert_eq!(requests.verdict(&format!("{PAGE}0")), Verdict::Stopped);
    }
}
