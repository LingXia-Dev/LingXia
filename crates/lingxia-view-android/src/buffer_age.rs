//! Which frame each of a window's buffers holds, so a CPU present writes only what changed
//! since that frame rather than every row.
use std::collections::VecDeque;

/// Recent frames remembered: a buffer older than this is written whole.
const HISTORY: usize = 8;

/// A buffer's address and its `[width, height, stride]`.
type Key = (usize, [usize; 3]);

#[derive(Default)]
pub(crate) struct Kept {
    /// Frames begun, counting the one being presented.
    frame: u64,
    /// The box each recent frame changed (`None`: all of it), ending at `frame`.
    changes: VecDeque<Option<[u16; 4]>>,
    /// Each buffer seen, with the frame it holds.
    buffers: Vec<(Key, u64)>,
}

impl Kept {
    /// The window's buffers may hold anything: each is written whole next.
    pub(crate) fn forget(&mut self) {
        self.changes.clear();
        self.buffers.clear();
    }

    /// Begins a frame that changed `change` (`[x0, y0, x1, y1]`; `None`: all of it) since the
    /// last one begun.
    pub(crate) fn begin(&mut self, change: Option<[u16; 4]>) {
        self.frame += 1;
        self.changes.push_back(change);
        if self.changes.len() > HISTORY {
            self.changes.pop_front();
        }
    }

    /// The box of `key` to write for the frame begun last: what changed since the frame it
    /// holds; `None` to write it whole.
    pub(crate) fn stale(&self, key: Key) -> Option<[usize; 4]> {
        let &(_, held) = self.buffers.iter().find(|(k, _)| *k == key)?;
        let age = usize::try_from(self.frame.checked_sub(held)?).ok()?;
        if age == 0 || age > self.changes.len() {
            return None;
        }
        let mut union: Option<[usize; 4]> = None;
        for change in self.changes.iter().rev().take(age) {
            let r = (*change)?.map(usize::from);
            union = Some(union.map_or(r, |u| {
                [
                    u[0].min(r[0]),
                    u[1].min(r[1]),
                    u[2].max(r[2]),
                    u[3].max(r[3]),
                ]
            }));
        }
        union
    }

    /// `key` now holds the frame begun last.
    pub(crate) fn hold(&mut self, key: Key) {
        self.buffers.retain(|(k, _)| *k != key);
        self.buffers.push((key, self.frame));
        if self.buffers.len() > HISTORY {
            self.buffers.remove(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUT: [usize; 3] = [100, 50, 112];

    #[test]
    fn a_buffer_takes_every_change_since_the_frame_it_holds() {
        let mut kept = Kept::default();
        let (a, b, c) = ((1, LAYOUT), (2, LAYOUT), (3, LAYOUT));
        kept.begin(None);
        assert_eq!(kept.stale(a), None, "a buffer never seen is written whole");
        kept.hold(a);
        kept.begin(Some([10, 10, 20, 20]));
        kept.hold(b);
        kept.begin(Some([30, 5, 40, 8]));
        kept.hold(c);
        kept.begin(Some([0, 40, 5, 45]));
        // `a` holds frame 1: frames 2, 3 and 4 changed since.
        assert_eq!(kept.stale(a), Some([0, 5, 40, 45]));
        kept.hold(a);
        kept.begin(Some([50, 1, 60, 2]));
        // `b` holds frame 2: frames 3, 4 and 5.
        assert_eq!(kept.stale(b), Some([0, 1, 60, 45]));
    }

    #[test]
    fn a_whole_change_a_new_layout_or_a_forgotten_window_writes_it_whole() {
        let mut kept = Kept::default();
        let a = (1, LAYOUT);
        kept.begin(None);
        kept.hold(a);
        kept.begin(None);
        assert_eq!(kept.stale(a), None, "the frame changed whole");
        kept.hold(a);
        kept.begin(Some([1, 1, 2, 2]));
        assert_eq!(
            kept.stale((1, [100, 50, 128])),
            None,
            "same address, other layout"
        );
        assert_eq!(kept.stale(a), Some([1, 1, 2, 2]));
        kept.forget();
        assert_eq!(kept.stale(a), None);
    }

    #[test]
    fn a_buffer_older_than_the_history_is_written_whole() {
        let mut kept = Kept::default();
        let a = (1, LAYOUT);
        kept.begin(None);
        kept.hold(a);
        for _ in 0..HISTORY {
            kept.begin(Some([1, 1, 2, 2]));
        }
        assert_eq!(kept.stale(a), Some([1, 1, 2, 2]));
        kept.begin(Some([1, 1, 2, 2]));
        assert_eq!(kept.stale(a), None);
    }
}
