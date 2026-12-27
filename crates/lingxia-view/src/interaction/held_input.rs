//! What a platform keeps of the input that waits behind a key ([`crate::platform::Hold`]): its own
//! events, in the order they came.
use std::collections::VecDeque;

pub struct HeldInput<E> {
    holding: bool,
    events: VecDeque<Event<E>>,
    /// The last key press was left out, and the text it types goes with it.
    skipping: bool,
}

struct Event<E> {
    source: Source,
    event: E,
}

#[derive(Clone, Copy, PartialEq)]
enum Source {
    /// The key pressed and whether it repeats.
    Key(u32, bool),
    /// Text of the key before it, and gone with it.
    KeyText,
    /// An input method or a command: no key's.
    Other,
}

impl<E> Default for HeldInput<E> {
    fn default() -> Self {
        Self {
            holding: false,
            events: VecDeque::new(),
            skipping: false,
        }
    }
}

impl<E> HeldInput<E> {
    pub fn hold(&mut self) {
        self.holding = true;
    }

    pub fn release(&mut self) {
        self.holding = false;
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Whether what arrives now has to wait: behind a key, or behind what waits already.
    pub fn waits(&self) -> bool {
        self.holding || !self.events.is_empty()
    }

    pub fn key(&mut self, code: u32, repeat: bool, event: E) {
        // One repeat waits at a time: a slow page is not handed a backlog of a held key.
        self.skipping = repeat
            && self
                .events
                .iter()
                .rev()
                .map(|event| event.source)
                .find(|source| matches!(source, Source::Key(..)))
                .is_some_and(|source| source == Source::Key(code, true));
        if !self.skipping {
            self.events.push_back(Event {
                source: Source::Key(code, repeat),
                event,
            });
        }
    }

    /// The text the last key pressed types.
    pub fn text(&mut self, event: E) {
        if !self.skipping {
            self.events.push_back(Event {
                source: Source::KeyText,
                event,
            });
        }
    }

    /// What an input method or a command does, whatever key was pressed last.
    pub fn other(&mut self, event: E) {
        self.events.push_back(Event {
            source: Source::Other,
            event,
        });
    }

    /// The key was let go: a repeat of it that still waits is not wanted any more.
    pub fn key_up(&mut self, code: u32) {
        let mut dropped = false;
        self.events.retain(|event| {
            dropped = event.source == Source::Key(code, true)
                || dropped && event.source == Source::KeyText;
            !dropped
        });
    }

    /// Every key was let go, as when the window loses the keyboard.
    pub fn keys_up(&mut self) {
        while let Some(code) = self.events.iter().find_map(|event| match event.source {
            Source::Key(code, true) => Some(code),
            _ => None,
        }) {
            self.key_up(code);
        }
    }

    /// Whether the last key pressed waits, and so the text it types.
    pub fn has_key(&self) -> bool {
        self.skipping
            || self
                .events
                .iter()
                .any(|event| matches!(event.source, Source::Key(..)))
    }

    /// `event` turned out to have to wait too: it stays first.
    pub fn put_back(&mut self, event: E) {
        self.events.push_front(Event {
            source: Source::Other,
            event,
        });
    }

    /// The next event to act on; `None` while a key holds them back. Without an `editor` a repeat
    /// is dropped with its text: a key held in the field must not press what has the focus now.
    pub fn next(&mut self, editor: bool) -> Option<E> {
        if self.holding {
            return None;
        }
        let mut dropped = false;
        while let Some(event) = self.events.pop_front() {
            dropped = match event.source {
                Source::Key(_, repeat) => repeat && !editor,
                Source::KeyText => dropped,
                Source::Other => false,
            };
            if !dropped {
                return Some(event.event);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drained(held: &mut HeldInput<&'static str>) -> Vec<&'static str> {
        std::iter::from_fn(|| held.next(true)).collect()
    }

    #[test]
    fn input_waits_in_order_and_goes_on_when_the_key_is_done() {
        let mut held = HeldInput::default();
        assert!(!held.waits(), "nothing waits before a key is taken");
        held.hold();
        held.key(65, false, "down a");
        held.text("a");
        held.text("composed");
        assert_eq!(held.next(true), None);
        held.release();
        assert!(held.waits(), "newer input stays behind what waits");
        assert_eq!(drained(&mut held), ["down a", "a", "composed"]);
        assert!(!held.waits());
    }

    #[test]
    fn a_held_key_waits_once_and_letting_go_ends_it() {
        let mut held = HeldInput::default();
        held.hold();
        held.key(13, false, "press");
        held.text("\r");
        for _ in 0..5 {
            held.key(13, true, "repeat");
            held.text("\r repeated");
        }
        held.key(65, false, "down a");
        held.text("a");
        held.key_up(13);
        held.release();
        assert_eq!(drained(&mut held), ["press", "\r", "down a", "a"]);
    }

    #[test]
    fn without_an_editor_a_repeat_is_dropped_and_a_fresh_press_goes_on() {
        let mut held = HeldInput::default();
        held.hold();
        held.key(13, true, "repeat");
        held.text("\r repeated");
        held.key(9, false, "tab");
        held.release();
        assert_eq!(held.next(false), Some("tab"));
        assert_eq!(held.next(false), None);
    }

    #[test]
    fn what_an_input_method_does_is_kept_when_a_repeat_is_not() {
        let mut held = HeldInput::default();
        held.hold();
        for _ in 0..2 {
            held.key(13, true, "repeat");
            held.text("\r");
        }
        held.other("composed");
        held.key_up(13);
        held.key(13, true, "repeat");
        held.other("settled");
        held.release();
        assert_eq!(held.next(false), Some("composed"));
        assert_eq!(held.next(false), Some("settled"));
    }

    #[test]
    fn repeats_of_a_held_key_do_not_pile_up() {
        let mut held = HeldInput::default();
        held.hold();
        for _ in 0..5 {
            held.key(13, true, "repeat");
            held.text("\r");
        }
        held.release();
        assert_eq!(drained(&mut held), ["repeat", "\r"]);
    }

    #[test]
    fn a_second_key_taken_stops_the_rest_and_a_page_that_ends_drops_it() {
        let mut held = HeldInput::default();
        held.hold();
        held.key(13, false, "enter");
        held.text("a");
        held.release();
        assert_eq!(held.next(true), Some("enter"));
        held.hold();
        assert_eq!(held.next(true), None);
        held.clear();
        assert!(!held.waits());
        assert_eq!(held.next(true), None);
    }
}
