//! Large images drawn scaled, kept resampled at device pixels: a full-screen photo is
//! filtered once rather than on every frame, and again under every group that draws it.
//!
//! A copy holds what the image's shader gives at each device pixel, so drawing through it
//! changes no pixel. Its rows are filled by whichever band first draws them.
use super::canvas::{IRect, Px};
use super::shader::{ImageShader, Shader};
use crate::pixmap::Pixmap;
use kurbo::Affine;
use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, Weak};

/// Images smaller than this on screen are filtered as they are drawn.
const MIN_PIXELS: i64 = 512 * 512;
/// Pixels kept in copies at once, in frames: a photo and the glass over it.
const KEPT_FRAMES: i64 = 2;

const EMPTY: u8 = 0;
const FILLING: u8 = 1;
const READY: u8 = 2;

pub(crate) struct Resampled {
    source: Weak<Pixmap>,
    map: [f64; 6],
    rect: IRect,
    rows: Vec<AtomicU8>,
    pixels: UnsafeCell<Vec<Px>>,
}

// SAFETY: a row is written only by the thread that moved it from EMPTY to FILLING, and read
// only once it is READY (published with Release, observed with Acquire).
unsafe impl Sync for Resampled {}
unsafe impl Send for Resampled {}

static COPIES: Mutex<Vec<Arc<Resampled>>> = Mutex::new(Vec::new());

/// Memory pressure: every copy goes.
pub(crate) fn release() {
    COPIES.lock().unwrap_or_else(|p| p.into_inner()).clear();
}

impl Resampled {
    /// The copy of `pixels` placed by `map` over the device box `area` of `frame`, made when
    /// first asked if `make`; `None` for an image drawn as it is. Each row is whole across
    /// `area`'s columns, so a shader over those columns fills it as it draws there.
    pub(crate) fn of(
        pixels: &Arc<Pixmap>,
        map: Affine,
        area: IRect,
        frame: IRect,
        make: bool,
    ) -> Option<Arc<Self>> {
        let [a, b, c, d, e, f] = map.as_coeffs();
        // Upright and scaled: other maps are rare and near 1:1 is already a copy.
        if b != 0.0 || c != 0.0 || ((a - 1.0).abs() < 0.01 && (d - 1.0).abs() < 0.01) {
            return None;
        }
        let (w, h) = (f64::from(pixels.width()), f64::from(pixels.height()));
        let (x0, x1) = (e.min(e + a * w), e.max(e + a * w));
        let (y0, y1) = (f.min(f + d * h), f.max(f + d * h));
        let rect = IRect {
            x0: (x0.floor() as i32).max(area.x0).max(frame.x0),
            y0: (y0.floor() as i32).max(area.y0).max(frame.y0),
            x1: (x1.ceil() as i32).min(area.x1).min(frame.x1),
            y1: (y1.ceil() as i32).min(area.y1).min(frame.y1),
        };
        let (width, height) = (i64::from(rect.x1 - rect.x0), i64::from(rect.y1 - rect.y0));
        if width <= 0 || height <= 0 || width * height < MIN_PIXELS {
            return None;
        }
        let coeffs = map.as_coeffs();
        let mut copies = COPIES.lock().unwrap_or_else(|p| p.into_inner());
        copies.retain(|copy| copy.source.strong_count() > 0);
        if let Some(index) = copies.iter().position(|copy| {
            copy.map == coeffs
                && copy.rect == rect
                && copy
                    .source
                    .upgrade()
                    .is_some_and(|source| Arc::ptr_eq(&source, pixels))
        }) {
            // The most recently used goes last.
            let copy = copies.remove(index);
            copies.push(copy.clone());
            return Some(copy);
        }
        if !make {
            return None;
        }
        let copy = Arc::new(Self {
            source: Arc::downgrade(pixels),
            map: coeffs,
            rect,
            rows: (0..height).map(|_| AtomicU8::new(EMPTY)).collect(),
            pixels: UnsafeCell::new(vec![[0; 4]; (width * height) as usize]),
        });
        let budget = KEPT_FRAMES
            * i64::from(frame.x1 - frame.x0).max(0)
            * i64::from(frame.y1 - frame.y0).max(0);
        let held = |copies: &[Arc<Self>]| {
            copies
                .iter()
                .map(|copy| {
                    i64::from(copy.rect.x1 - copy.rect.x0) * i64::from(copy.rect.y1 - copy.rect.y0)
                })
                .sum::<i64>()
        };
        while !copies.is_empty() && held(&copies) + width * height > budget {
            copies.remove(0);
        }
        copies.push(copy.clone());
        Some(copy)
    }

    /// The device box the copy holds.
    pub(crate) fn rect(&self) -> IRect {
        self.rect
    }

    /// Row `y` of the copy, filled from `shader` first if no band has yet; `None` while
    /// another band fills it.
    fn row(&self, y: i32, shader: &ImageShader) -> Option<&[Px]> {
        let index = (y - self.rect.y0) as usize;
        let width = (self.rect.x1 - self.rect.x0) as usize;
        let state = &self.rows[index];
        let start = index * width;
        if state.load(Ordering::Acquire) != READY {
            if state
                .compare_exchange(EMPTY, FILLING, Ordering::Acquire, Ordering::Acquire)
                .is_err()
            {
                return None;
            }
            // SAFETY: this thread alone moved the row to FILLING; no one reads it until READY.
            let row = unsafe { &mut (&mut *self.pixels.get())[start..start + width] };
            shader.shade(y, self.rect.x0, row);
            state.store(READY, Ordering::Release);
        }
        // SAFETY: READY rows are never written again.
        Some(unsafe { &(&*self.pixels.get())[start..start + width] })
    }
}

/// An image shader read through its device-pixel copy where the copy covers the row.
pub(crate) struct CopyShader<'a> {
    pub copy: &'a Resampled,
    pub image: ImageShader<'a>,
}

impl Shader for CopyShader<'_> {
    fn opaque(&self) -> bool {
        self.image.opaque()
    }

    fn shade(&self, y: i32, x0: i32, out: &mut [Px]) {
        let rect = self.copy.rect;
        let x1 = x0 + out.len() as i32;
        if y >= rect.y0
            && y < rect.y1
            && x0 >= rect.x0
            && x1 <= rect.x1
            && let Some(row) = self.copy.row(y, &self.image)
        {
            let from = (x0 - rect.x0) as usize;
            out.copy_from_slice(&row[from..from + out.len()]);
            return;
        }
        self.image.shade(y, x0, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_read_through_the_copy_matches_the_image_filtered_there() {
        let mut pixels = Pixmap::new(700, 520);
        for (i, p) in pixels.data_as_u8_slice_mut().iter_mut().enumerate() {
            *p = (i * 37 % 251) as u8;
        }
        let pixels = Arc::new(pixels);
        let map = Affine::translate((-13.3, 2.0)) * Affine::scale(1.405_598_88);
        let frame = IRect {
            x0: 0,
            y0: 0,
            x1: 900,
            y1: 760,
        };
        let copy = Resampled::of(&pixels, map, frame, frame, true)
            .expect("a large scaled image is copied");
        // Asked again, the same copy.
        let again = Resampled::of(&pixels, map, frame, frame, true).unwrap();
        assert!(Arc::ptr_eq(&copy, &again));
        let through = CopyShader {
            copy: &copy,
            image: ImageShader::new(&pixels, map).unwrap(),
        };
        let direct = ImageShader::new(&pixels, map).unwrap();
        for (y, x0, len) in [
            (0, 0, 900),
            (17, 333, 41),
            (400, 5, 600),
            (759, 880, 20),
            (17, 0, 900),
        ] {
            let (mut a, mut b) = (vec![[0u8; 4]; len], vec![[0u8; 4]; len]);
            through.shade(y, x0, &mut a);
            direct.shade(y, x0, &mut b);
            let worst = a
                .iter()
                .zip(&b)
                .flat_map(|(p, q)| p.iter().zip(q).map(|(u, v)| u.abs_diff(*v)))
                .max()
                .unwrap();
            assert!(worst <= 1, "row {y} from {x0}: off by {worst}");
        }
    }

    #[test]
    fn a_hidden_frame_draws_through_a_kept_copy_but_makes_none() {
        let pixels = Arc::new(Pixmap::new(600, 600));
        let map = Affine::scale(1.5);
        let frame = IRect {
            x0: 0,
            y0: 0,
            x1: 900,
            y1: 900,
        };
        assert!(Resampled::of(&pixels, map, frame, frame, false).is_none());
        let made = Resampled::of(&pixels, map, frame, frame, true).unwrap();
        let used = Resampled::of(&pixels, map, frame, frame, false).unwrap();
        assert!(Arc::ptr_eq(&made, &used));
    }
}
