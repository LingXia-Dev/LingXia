use crate::scene::node::ClipSnapshot;
use kurbo::{Affine, Rect};

/// Pixel-aligned capture rectangle; the original fractional/rounded clip is
/// applied only after filtering. Mirrors are taken around this raster boundary.
///
/// A wide blur is low-frequency, so it is filtered at a fraction of the capture's resolution
/// and stretched back bilinearly: cost falls with the square of [`Region::scale`].
pub(crate) struct Region {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    /// Capture pixels per filtered pixel: 1 up to a 2 px blur, more when the region is large, at most 4.
    pub scale: f32,
    /// The filtered image, `width` × `height` divided by `scale`.
    pub filtered_width: u16,
    pub filtered_height: u16,
}

/// The smallest blur, in filtered pixels, a reduced resolution leaves.
const MIN_FILTERED_BLUR: f32 = 2.0;
/// The coarsest reduction.
pub(crate) const MAX_SCALE: f32 = 4.0;

/// Capture pixels per filtered pixel for a blur of `blur` device pixels.
pub(crate) fn filter_scale(blur: f32) -> f32 {
    (blur / MIN_FILTERED_BLUR).clamp(1.0, MAX_SCALE)
}

pub(crate) fn blur_size(width: u16, height: u16, radius: f32) -> (u16, u16, f32) {
    let scale = filter_scale(radius);
    let reduce = |n: u16| (f32::from(n) / scale).ceil().max(1.0) as u16;
    (reduce(width), reduce(height), scale)
}

/// Maximum pyramid depth (1/2 -> 1/4 -> 1/8 -> 1/16).
pub(crate) const MAX_KAWASE_ITERATIONS: usize = 4;

/// Choose `(iterations, offset)` for a desired blur radius in device pixels.
pub(crate) fn schedule(blur_radius: f32) -> (usize, f32) {
    let r = blur_radius.clamp(0.0, 256.0);
    if r <= 1.5 {
        (1, 0.5)
    } else if r <= 8.0 {
        (2, (r / 6.0).clamp(0.6, 1.5))
    } else if r <= 24.0 {
        (3, (r / 14.0).clamp(0.85, 1.8))
    } else {
        (4, (r / 28.0).clamp(1.0, 2.2))
    }
}

/// Compute the mip pyramid sizes `[(w/2, h/2), (w/4, h/4), ...]` for `iterations` levels.
pub(super) fn mip_levels(
    mut width: u16,
    mut height: u16,
    iterations: usize,
) -> impl Iterator<Item = (u16, u16)> {
    (0..iterations.clamp(1, MAX_KAWASE_ITERATIONS)).map(move |_| {
        width = (width / 2).max(1);
        height = (height / 2).max(1);
        (width, height)
    })
}

#[cfg(feature = "gpu")]
pub(crate) fn mip_sizes(width: u16, height: u16, iterations: usize) -> Vec<(u16, u16)> {
    mip_levels(width, height, iterations).collect()
}

const MAX_FILTER_PIXELS: u64 = 4 * 1024 * 1024;

/// The most a capture can cover at any translation. Snapping both fractional
/// edges outwards can add one pixel to the rounded-up length.
pub(super) fn capture_size(
    [_, _, w, h]: [f32; 4],
    width: u16,
    height: u16,
    margin: u16,
) -> (u16, u16) {
    let side = |n: f32, limit: u16| {
        (n.ceil() + 1.0 + 2.0 * f32::from(margin)).min(f32::from(limit)) as u16
    };
    (side(w, width), side(h, height))
}

/// A clipped part may filter at a finer scale than the whole box. Bound both
/// images at the finest scale, subject to the same pixel ceiling as allocation.
pub(super) fn filter_pixels(width: u16, height: u16, blur: f32) -> (u64, u64) {
    let (w, h, scale) = blur_size(width, height, blur);
    let (w, h) = (u64::from(w), u64::from(h));
    let pad = padding(blur / scale);
    (
        (w * h).min(MAX_FILTER_PIXELS),
        ((w + pad) * (h + pad)).min(MAX_FILTER_PIXELS),
    )
}

/// The CPU mirrors three standard deviations and a guard pixel past each edge.
fn padding(sigma: f32) -> u64 {
    if sigma > 0.0 {
        2 * ((3.0 * sigma).ceil() as u64 + 1)
    } else {
        0
    }
}

impl Region {
    pub fn new(
        clip: ClipSnapshot,
        width: u16,
        height: u16,
        blur: f32,
    ) -> Result<Option<Self>, String> {
        Self::new_with_margin(clip, width, height, blur, 0)
    }

    /// Like [`Self::new`], expanding the capture rectangle outward by `margin` device pixels
    /// (clamped to the frame) so edge refraction does not sample past the capture border.
    pub fn new_with_margin(
        clip: ClipSnapshot,
        width: u16,
        height: u16,
        blur: f32,
        margin: u16,
    ) -> Result<Option<Self>, String> {
        let [x, y, w, h] = clip.bounds.map(f64::from);
        if w <= 0.0 || h <= 0.0 {
            return Ok(None);
        }
        let m = f64::from(margin);
        let x0 = (x - m).clamp(0.0, f64::from(width)).floor() as u16;
        let y0 = (y - m).clamp(0.0, f64::from(height)).floor() as u16;
        let x1 = (x + w + m).clamp(0.0, f64::from(width)).ceil() as u16;
        let y1 = (y + h + m).clamp(0.0, f64::from(height)).ceil() as u16;
        if x1 <= x0 || y1 <= y0 {
            return Ok(None);
        }
        let (width, height) = (x1 - x0, y1 - y0);
        let mut scale = filter_scale(blur);
        let (filtered_width, filtered_height) = loop {
            let reduced = |side: u16| (f32::from(side) / scale).ceil().max(1.0) as u16;
            let (w, h) = (reduced(width), reduced(height));
            let pad = padding(blur / scale);
            let (pw, ph) = (u64::from(w) + pad, u64::from(h) + pad);
            if pw.max(ph) <= u64::from(crate::viewport::MAX_SIDE) && pw * ph <= MAX_FILTER_PIXELS {
                break (w, h);
            }
            if blur == 0.0 && margin == 0 {
                // Downsampling a saturation-only filter would blur sharp edges.
                return Ok(None);
            }
            if scale >= MAX_SCALE {
                return Err(super::composite::OVER_BUDGET.into());
            }
            scale = (scale * 2.0).min(MAX_SCALE);
        };
        Ok(Some(Self {
            x: x0,
            y: y0,
            width,
            height,
            scale,
            filtered_width,
            filtered_height,
        }))
    }

    /// Places the filtered image over the capture rectangle in the frame.
    pub fn placement(&self) -> Affine {
        Affine::translate((f64::from(self.x), f64::from(self.y)))
            * Affine::scale(f64::from(self.scale))
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(
            f64::from(self.x),
            f64::from(self.y),
            f64::from(self.x + self.width),
            f64::from(self.y + self.height),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_blur_filters_at_a_fraction_that_keeps_two_pixels_of_blur() {
        assert_eq!(filter_scale(0.0), 1.0);
        assert_eq!(filter_scale(2.0), 1.0);
        assert_eq!(filter_scale(6.0), 3.0);
        assert_eq!(filter_scale(72.0), 4.0);
        for blur in [3.0f32, 5.0, 8.0, 20.0] {
            let scale = filter_scale(blur);
            assert!(blur / scale >= MIN_FILTERED_BLUR - f32::EPSILON);
        }
        let clip = ClipSnapshot {
            bounds: [0.0, 0.0, 1000.0, 1500.0],
            radius: 0.0,
            radii: None,
            transform: None,
        };
        let region = Region::new(clip, 1084, 2412, 72.0).unwrap().unwrap();
        assert_eq!((region.filtered_width, region.filtered_height), (250, 375));
        let corner = region.placement() * kurbo::Point::new(250.0, 375.0);
        assert_eq!((corner.x, corner.y), (1000.0, 1500.0));
    }

    #[test]
    fn saturation_alone_stays_sharp_or_is_omitted() {
        let clip = ClipSnapshot {
            bounds: [0.0, 0.0, 4096.0, 4096.0],
            radius: 0.0,
            radii: None,
            transform: None,
        };
        let kept = Region::new(clip, 2048, 2048, 0.0).unwrap().unwrap();
        assert_eq!((kept.filtered_width, kept.filtered_height), (2048, 2048));
        assert!(Region::new(clip, 2049, 2048, 0.0).unwrap().is_none());
    }

    #[test]
    fn capture_snaps_outward_and_bounds_filter_padding_before_allocation() {
        let clip = ClipSnapshot {
            bounds: [16.25, 8.5, 15.5, 20.25],
            radius: 4.0,
            radii: None,
            transform: None,
        };
        let region = Region::new(clip, 96, 96, 20.0).unwrap().unwrap();
        assert_eq!(
            (region.x, region.y, region.width, region.height),
            (16, 8, 16, 21)
        );
        assert_eq!(region.scale, 4.0);
        assert_eq!((region.filtered_width, region.filtered_height), (4, 6));
        assert!(
            Region::new(
                ClipSnapshot {
                    bounds: [16.25, 0.0, 0.0, 20.0],
                    ..clip
                },
                96,
                96,
                20.0
            )
            .unwrap()
            .is_none()
        );
        assert!(
            Region::new(
                ClipSnapshot {
                    bounds: [100.0, 0.0, 20.0, 20.0],
                    ..clip
                },
                96,
                96,
                20.0
            )
            .unwrap()
            .is_none()
        );
        for (w, h) in [(2100, 2100), (5120, 2880), (7680, 4320)] {
            let region = Region::new(
                ClipSnapshot {
                    bounds: [0.0, 0.0, f32::from(w), f32::from(h)],
                    ..clip
                },
                w,
                h,
                1.0,
            )
            .unwrap()
            .unwrap();
            assert_eq!((region.width, region.height), (w, h));
            assert!(
                (u32::from(region.filtered_width) + 6) * (u32::from(region.filtered_height) + 6)
                    <= 4 * 1024 * 1024
            );
        }
        // A wide blur is filtered small enough to fit where full resolution would not.
        assert!(
            Region::new(
                ClipSnapshot {
                    bounds: [0.0, 0.0, 2048.0, 2048.0],
                    ..clip
                },
                2048,
                2048,
                256.0
            )
            .unwrap()
            .is_some()
        );
    }
}
