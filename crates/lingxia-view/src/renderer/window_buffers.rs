//! Copying a CPU frame into a platform window's buffers, and which frame each of them holds, so
//! a present writes only what changed since that frame rather than every row.
use std::collections::VecDeque;

/// Recent frames remembered: a buffer older than this is written whole.
const HISTORY: usize = 8;

/// What tells a window's buffers apart (an address, a sequence number), and the buffer's
/// `[width, height, stride]`, the stride in bytes.
pub type Key = (usize, [usize; 3]);

#[derive(Default)]
pub struct Kept {
    /// Frames begun, counting the one being presented.
    frame: u64,
    /// The box each recent frame changed (`None`: all of it), ending at `frame`.
    changes: VecDeque<Option<[u16; 4]>>,
    /// Each buffer seen, with the frame it holds.
    buffers: Vec<(Key, u64)>,
}

impl Kept {
    /// The window's buffers may hold anything: each is written whole next.
    pub fn forget(&mut self) {
        self.changes.clear();
        self.buffers.clear();
    }

    /// Begins a frame that changed `change` (`[x0, y0, x1, y1]`; `None`: all of it) since the
    /// last one begun.
    pub fn begin(&mut self, change: Option<[u16; 4]>) {
        self.frame += 1;
        self.changes.push_back(change);
        if self.changes.len() > HISTORY {
            self.changes.pop_front();
        }
    }

    /// The box of `key` to write for the frame begun last: what changed since the frame it
    /// holds; `None` to write it whole.
    fn stale(&self, key: Key) -> Option<[usize; 4]> {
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

    /// Writes the frame begun last, `pixels` in tight RGBA rows of `width`, into the buffer
    /// `key`: only what changed since the frame it holds; else every row, clearing what the
    /// frame does not reach (a resize in flight) rather than showing it stale. Returns the bytes
    /// written; [`Self::hold`] it once it is on its way to the screen.
    pub fn write(
        &self,
        key: Key,
        buffer: &mut [u8],
        pixels: &[u8],
        [width, height]: [usize; 2],
    ) -> usize {
        let [buffer_width, buffer_height, stride] = key.1;
        let stale = self
            .stale(key)
            .filter(|_| (width, height) == (buffer_width, buffer_height));
        let ([x0, y0, x1, y1], whole) = match stale {
            Some([x0, y0, x1, y1]) => ([x0, y0, x1.min(width), y1.min(height)], false),
            None => ([0, 0, buffer_width, buffer_height], true),
        };
        if y0 >= y1 || x0 >= x1 {
            return 0;
        }
        let (columns, rows) = (width.min(buffer_width), height.min(buffer_height));
        let target = &mut buffer[y0 * stride..(y1 - 1) * stride + buffer_width * 4];
        let bytes = (y1 - y0) * (x1 - x0) * 4;
        super::raster::in_row_pieces(target, stride, bytes, &|first, piece| {
            for (k, line) in piece.chunks_mut(stride).enumerate() {
                let row = y0 + first + k;
                if !whole {
                    let source = &pixels[(row * width + x0) * 4..(row * width + x1) * 4];
                    line[x0 * 4..x1 * 4].copy_from_slice(source);
                    continue;
                }
                let source: &[u8] = if row < rows {
                    &pixels[row * width * 4..][..columns * 4]
                } else {
                    &[]
                };
                line[..source.len()].copy_from_slice(source);
                line[source.len()..buffer_width * 4].fill(0);
            }
        });
        bytes
    }

    /// `key` now holds the frame begun last.
    pub fn hold(&mut self, key: Key) {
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

    /// A buffer's visible pixels, without its row padding.
    fn visible(buffer: &[u8], [width, _, stride]: [usize; 3]) -> Vec<u8> {
        buffer
            .chunks(stride)
            .flat_map(|row| row[..width * 4].to_vec())
            .collect()
    }

    #[test]
    fn a_frame_smaller_than_its_window_leaves_nothing_old_beside_it() {
        let layout = [4, 5, 20];
        let mut buffer = vec![9; 5 * 20];
        let frame = vec![7; 3 * 2 * 4];
        Kept::default().write((1, layout), &mut buffer, &frame, [3, 2]);
        let row = |drawn: usize| [vec![7; drawn * 4], vec![0; (4 - drawn) * 4]].concat();
        assert_eq!(
            visible(&buffer, layout),
            [row(3), row(3), row(0), row(0), row(0)].concat(),
            "the right column and the rows below are cleared"
        );
    }

    #[test]
    fn frames_drawn_in_turn_into_two_buffers_show_whole_and_copy_only_what_changed() {
        let layout = [100, 50, 416];
        let mut buffers = [vec![9; 50 * 416], vec![9; 50 * 416]];
        let mut frame = vec![1; 100 * 50 * 4];
        let mut kept = Kept::default();
        let mut copied = Vec::new();
        for (turn, change) in [
            None,
            Some([10, 10, 20, 20]),
            Some([30, 5, 40, 8]),
            Some([50, 1, 60, 2]),
        ]
        .into_iter()
        .enumerate()
        {
            for y in 0..50 {
                for x in 0..100 {
                    if change.is_none_or(|[x0, y0, x1, y1]: [u16; 4]| {
                        (x0..x1).contains(&x) && (y0..y1).contains(&y)
                    }) {
                        let at = (usize::from(y) * 100 + usize::from(x)) * 4;
                        frame[at..at + 4].fill(turn as u8 + 2);
                    }
                }
            }
            let key = (turn % 2, layout);
            kept.begin(change);
            copied.push(kept.write(key, &mut buffers[turn % 2], &frame, [100, 50]));
            kept.hold(key);
            assert_eq!(visible(&buffers[turn % 2], layout), frame, "frame {turn}");
        }
        let whole = 100 * 50 * 4;
        assert_eq!(copied[..2], [whole, whole], "a buffer never written before");
        // Each later one takes the box around the two changes it missed.
        assert_eq!(copied[2..], [30 * 15 * 4, 30 * 7 * 4]);
    }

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
