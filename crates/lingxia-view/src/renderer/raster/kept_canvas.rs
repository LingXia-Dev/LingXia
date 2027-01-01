//! `<canvas>` drawings kept at device pixels between frames: a canvas of thousands of marks is
//! drawn once, a strip at a time as bands first show it, and a scroll copies it.
//!
//! A kept canvas sits on whole device pixels, so moving it by any amount reads the same pixels.
use super::canvas::Px;
use super::shader::Shader;
use crate::pixmap::Pixmap;
use crate::scene::canvas::{Drawing, Inks};
use kurbo::Affine;
use std::sync::{Arc, Mutex, OnceLock, Weak};

/// Rows drawn at once, by whichever band first shows one of them.
const STRIP: i32 = 32;
/// Pixels kept in canvases at once, in frames.
const KEPT_FRAMES: i64 = 2;

pub(crate) struct Kept {
    drawing: Weak<Drawing>,
    inks: Arc<Inks>,
    /// Maps the drawing onto the canvas's own pixels, its box's corner at the origin.
    pub map: Affine,
    /// The box's width and height in device pixels.
    pub extent: [f64; 2],
    /// [`Self::extent`] in whole pixels.
    pub size: [i32; 2],
    strips: Vec<OnceLock<Pixmap>>,
}

static KEPT: Mutex<Vec<Arc<Kept>>> = Mutex::new(Vec::new());

/// Memory pressure: every kept canvas goes.
pub(crate) fn release() {
    KEPT.lock().unwrap_or_else(|p| p.into_inner()).clear();
}

impl Kept {
    /// The kept pixels of `drawing` in `inks` drawn by `map` into an `extent` box, made when
    /// first asked if `make`; `None` for a canvas too large to keep beside `frame_pixels` of
    /// frame.
    pub(crate) fn of(
        drawing: &Arc<Drawing>,
        inks: &Arc<Inks>,
        map: Affine,
        extent: [f64; 2],
        frame_pixels: i64,
        make: bool,
    ) -> Option<Arc<Self>> {
        if !extent
            .iter()
            .all(|&v| v > 0.0 && v <= f64::from(crate::viewport::MAX_SIDE))
        {
            return None;
        }
        let size = extent.map(|v| v.ceil() as i32);
        let pixels = i64::from(size[0]) * i64::from(size[1]);
        let budget = KEPT_FRAMES * frame_pixels;
        if pixels > budget {
            return None;
        }
        let mut kept = KEPT.lock().unwrap_or_else(|p| p.into_inner());
        kept.retain(|k| k.drawing.strong_count() > 0);
        if let Some(index) = kept.iter().position(|k| {
            k.map == map
                && k.extent == extent
                && k.drawing
                    .upgrade()
                    .is_some_and(|d| Arc::ptr_eq(&d, drawing))
                && (Arc::ptr_eq(&k.inks, inks) || *k.inks == **inks)
        }) {
            // The most recently used goes last.
            let found = kept.remove(index);
            kept.push(found.clone());
            return Some(found);
        }
        if !make {
            return None;
        }
        let made = Arc::new(Self {
            drawing: Arc::downgrade(drawing),
            inks: inks.clone(),
            map,
            extent,
            size,
            strips: (0..(size[1] as u32).div_ceil(STRIP as u32))
                .map(|_| OnceLock::new())
                .collect(),
        });
        let held = |kept: &[Arc<Self>]| {
            kept.iter()
                .map(|k| i64::from(k.size[0]) * i64::from(k.size[1]))
                .sum::<i64>()
        };
        while !kept.is_empty() && held(&kept) + pixels > budget {
            kept.remove(0);
        }
        kept.push(made.clone());
        Some(made)
    }

    /// Rows `y0..y0 + rows` of the canvas, drawn by `draw`.
    fn strip(&self, index: usize, draw: &dyn Fn(i32, i32) -> Pixmap) -> &Pixmap {
        self.strips[index].get_or_init(|| {
            let y0 = index as i32 * STRIP;
            draw(y0, STRIP.min(self.size[1] - y0))
        })
    }
}

/// A kept canvas placed with its corner on device pixel `at`.
pub(crate) struct KeptShader<'a> {
    pub kept: &'a Kept,
    pub at: [i32; 2],
    /// Draws the canvas's rows `y0..y0 + rows` across its width.
    pub draw: &'a dyn Fn(i32, i32) -> Pixmap,
}

impl Shader for KeptShader<'_> {
    fn shade(&self, y: i32, x0: i32, out: &mut [Px]) {
        let row = y - self.at[1];
        let strip = self.kept.strip((row / STRIP) as usize, self.draw);
        let width = strip.width() as usize;
        let from = (row % STRIP) as usize * width + (x0 - self.at[0]) as usize;
        out.copy_from_slice(&strip.data_as_u8_slice().as_chunks::<4>().0[from..from + out.len()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn a_moved_canvas_reads_the_strips_drawn_once() {
        let drawing = Arc::new(Drawing::parse(&[], &[]).unwrap());
        let inks = |current| crate::scene::canvas::inks(&drawing, current, |_| Ok([0; 4])).unwrap();
        let map = Affine::new([2.75, 0.0, 0.0, 2.75, 1.5, 0.25]);
        let extent = [100.5, 70.25];
        let frame = 1080 * 2160;
        assert!(Kept::of(&drawing, &inks([0; 4]), map, extent, frame, false).is_none());
        let kept = Kept::of(&drawing, &inks([0; 4]), map, extent, frame, true).unwrap();
        // Inks resolved again to the same colours, as each frame does: the same pixels.
        let again = Kept::of(&drawing, &inks([0; 4]), map, extent, frame, false).unwrap();
        assert!(Arc::ptr_eq(&kept, &again));
        let other = Kept::of(&drawing, &inks([9; 4]), map, extent, frame, true).unwrap();
        assert!(!Arc::ptr_eq(&kept, &other), "other colours, other pixels");
        assert_eq!(kept.size, [101, 71]);

        let drawn = AtomicUsize::new(0);
        let draw = |y0: i32, rows: i32| {
            drawn.fetch_add(1, Ordering::Relaxed);
            let mut strip = Pixmap::new(101, rows as u16);
            for (i, p) in strip
                .data_as_u8_slice_mut()
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .enumerate()
            {
                let (x, y) = (i % 101, y0 as usize + i / 101);
                p.copy_from_slice(&[x as u8, y as u8, 0, 255]);
            }
            strip
        };
        // The same rows read with the canvas at two places, as a scroll moves it.
        for at in [[10, 20], [10, -13]] {
            let shader = KeptShader {
                kept: &kept,
                at,
                draw: &draw,
            };
            for row in [0, 31, 32, 70] {
                let mut out = [[0; 4]; 5];
                shader.shade(at[1] + row, at[0] + 40, &mut out);
                assert_eq!(out[0], [40, row as u8, 0, 255]);
                assert_eq!(out[4], [44, row as u8, 0, 255]);
            }
        }
        assert_eq!(drawn.load(Ordering::Relaxed), 3, "each strip drawn once");
    }
}
