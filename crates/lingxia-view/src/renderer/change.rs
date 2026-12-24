//! CPU frames on their way to a window that keeps BGRA pixels of its own (a GDI bitmap, an
//! `IOSurface`): only what changed since the frame it shows crosses over.
use crate::pixmap::Pixmap;
use std::sync::atomic::{AtomicBool, Ordering};

/// The part of a frame that differs from the frame before it.
pub struct Change {
    /// The frame's size.
    pub width: u32,
    pub height: u32,
    /// `[x0, y0, x1, y1]`: empty when nothing changed, the whole frame when it rests on none.
    pub area: [u32; 4],
    /// `area`'s premultiplied BGRA rows, top-down, without padding.
    pub bgra: Vec<u8>,
}

impl Change {
    fn new(pixels: &Pixmap, damage: Option<[u16; 4]>) -> Self {
        let (width, height) = (pixels.width(), pixels.height());
        let [x0, y0, x1, y1] = damage.unwrap_or([0, 0, width, height]);
        let (x1, y1) = (x1.min(width), y1.min(height));
        let area = if x0 < x1 && y0 < y1 {
            [x0, y0, x1, y1]
        } else {
            [0; 4]
        };
        let [left, top, right, bottom] = area.map(usize::from);
        let (source, stride) = (pixels.data_as_u8_slice(), usize::from(width) * 4);
        let row = (right - left) * 4;
        let mut bgra = vec![0; row * (bottom - top)];
        let bytes = bgra.len();
        super::raster::in_row_pieces(&mut bgra, row, bytes, &|first, piece| {
            for (k, line) in piece.chunks_exact_mut(row).enumerate() {
                let from = &source[(top + first + k) * stride + left * 4..][..row];
                for (to, p) in line
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(from.as_chunks::<4>().0)
                {
                    *to = [p[2], p[1], p[0], p[3]];
                }
            }
        });
        Self {
            width: width.into(),
            height: height.into(),
            area: area.map(u32::from),
            bgra,
        }
    }

    /// The change is a frame by itself.
    pub fn is_whole(&self) -> bool {
        self.area == [0, 0, self.width, self.height]
    }

    pub fn is_empty(&self) -> bool {
        self.bgra.is_empty()
    }

    /// Writes the change over `frame`: the rows of the frame before, of the same size and
    /// without padding.
    pub fn apply(&self, frame: &mut [u8]) {
        if self.is_empty() {
            return;
        }
        let [x0, y0, x1, _] = self.area.map(|v| v as usize);
        let (stride, row) = (self.width as usize * 4, (x1 - x0) * 4);
        for (to, from) in frame
            .chunks_exact_mut(stride)
            .skip(y0)
            .zip(self.bgra.chunks_exact(row))
        {
            to[x0 * 4..x1 * 4].copy_from_slice(from);
        }
    }
}

/// Whether a page's window holds the page's last drawn frame. A partial change rests on that
/// frame, so after one the window missed the next is sent whole.
#[derive(Default)]
pub struct Following(AtomicBool);

impl Following {
    /// Raster thread: what to send for a frame whose `damage` is since the frame drawn before
    /// it. Every frame drawn must be sent, in order.
    pub fn change(&self, pixels: &Pixmap, damage: Option<[u16; 4]>) -> Change {
        Change::new(pixels, damage.filter(|_| self.0.load(Ordering::Acquire)))
    }

    /// The window's thread: hands `change` to `present` unless it rests on a frame the window
    /// missed. Whether it was shown.
    pub fn show(&self, change: Change, present: impl FnOnce(Change) -> bool) -> bool {
        let shown = (change.is_whole() || self.0.load(Ordering::Acquire)) && present(change);
        self.0.store(shown, Ordering::Release);
        shown
    }

    /// The window's thread: the window let go of its pixels.
    pub fn lose(&self) {
        self.0.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 4 × 3 pixels, each `[x, y, 9, 255]`.
    fn pixels() -> Pixmap {
        let mut pixels = Pixmap::new(4, 3);
        for (i, p) in pixels
            .data_as_u8_slice_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            p.copy_from_slice(&[i as u8 % 4, i as u8 / 4, 9, 255]);
        }
        pixels
    }

    #[test]
    fn a_window_that_follows_gets_the_changed_rows_in_bgra() {
        let following = Following::default();
        let whole = following.change(&pixels(), Some([1, 1, 3, 2]));
        assert!(whole.is_whole(), "the window holds nothing yet");
        assert!(following.show(whole, |_| true));

        let part = following.change(&pixels(), Some([1, 1, 3, 2]));
        assert_eq!(part.area, [1, 1, 3, 2]);
        assert_eq!(part.bgra, [9, 1, 1, 255, 9, 1, 2, 255]);
        let mut frame = [0; 4 * 3 * 4];
        part.apply(&mut frame);
        assert_eq!(frame[20..28], part.bgra);
        assert!(frame[..20].iter().chain(&frame[28..]).all(|&b| b == 0));

        let nothing = following.change(&pixels(), Some([0; 4]));
        assert!(nothing.is_empty() && !nothing.is_whole());
        nothing.apply(&mut frame);
    }

    #[test]
    fn after_a_missed_frame_only_a_whole_one_is_shown() {
        let following = Following::default();
        let next = || following.change(&pixels(), Some([0, 0, 1, 1]));
        assert!(following.show(next(), |_| true));
        let (missed, queued) = (next(), next());
        assert!(!following.show(missed, |_| false));
        assert!(!following.show(queued, |_| unreachable!("it rests on the missed frame")));
        let whole = next();
        assert!(whole.is_whole());
        assert!(following.show(whole, |_| true));
        assert!(!next().is_whole());
        following.lose();
        assert!(next().is_whole());
    }
}
