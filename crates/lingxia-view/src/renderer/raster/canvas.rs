//! Device-pixel boxes and premultiplied RGBA8 blending.

/// One premultiplied RGBA8 pixel, in memory order.
pub(crate) type Px = [u8; 4];

/// A device-pixel box `[x0, x1) × [y0, y1)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct IRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl IRect {
    pub const EMPTY: Self = Self {
        x0: 0,
        y0: 0,
        x1: 0,
        y1: 0,
    };

    pub fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        Self { x0, y0, x1, y1 }
    }

    pub fn frame(width: u16, height: u16) -> Self {
        Self::new(0, 0, i32::from(width), i32::from(height))
    }

    /// The pixels `[x0, y0, x1, y1]` touches, clamped to a sane range.
    pub fn covering(x0: f64, y0: f64, x1: f64, y1: f64) -> Self {
        let clamp = |v: f64| v.clamp(-1_000_000.0, 1_000_000.0);
        if !(x0 < x1 && y0 < y1) {
            return Self::EMPTY;
        }
        Self::new(
            clamp(x0.floor()) as i32,
            clamp(y0.floor()) as i32,
            clamp(x1.ceil()) as i32,
            clamp(y1.ceil()) as i32,
        )
    }

    pub fn is_empty(&self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    pub fn width(&self) -> usize {
        (self.x1 - self.x0).max(0) as usize
    }

    pub fn height(&self) -> usize {
        (self.y1 - self.y0).max(0) as usize
    }

    pub fn area(&self) -> usize {
        self.width() * self.height()
    }

    pub fn intersect(&self, other: &Self) -> Self {
        let r = Self::new(
            self.x0.max(other.x0),
            self.y0.max(other.y0),
            self.x1.min(other.x1),
            self.y1.min(other.y1),
        );
        if r.is_empty() { Self::EMPTY } else { r }
    }

    pub fn union(&self, other: &Self) -> Self {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        Self::new(
            self.x0.min(other.x0),
            self.y0.min(other.y0),
            self.x1.max(other.x1),
            self.y1.max(other.y1),
        )
    }

    pub fn inflate(&self, by: i32) -> Self {
        if self.is_empty() {
            return *self;
        }
        Self::new(self.x0 - by, self.y0 - by, self.x1 + by, self.y1 + by)
    }
}

/// `x / 255`, rounded, for `x <= 255 * 255`.
#[inline(always)]
pub(crate) fn div255(x: u32) -> u32 {
    let x = x + 128;
    (x + (x >> 8)) >> 8
}

/// `pixel` scaled by `amount / 255`.
#[inline(always)]
pub(crate) fn scale(pixel: Px, amount: u8) -> Px {
    let a = u32::from(amount);
    [
        div255(u32::from(pixel[0]) * a) as u8,
        div255(u32::from(pixel[1]) * a) as u8,
        div255(u32::from(pixel[2]) * a) as u8,
        div255(u32::from(pixel[3]) * a) as u8,
    ]
}

/// Each pixel scaled by its amount: [`scale`] across a row.
pub(crate) fn scale_each(pixels: &mut [Px], amounts: &[u8]) {
    let len = pixels.len().min(amounts.len());
    let (pixels, amounts) = (&mut pixels[..len], &amounts[..len]);
    #[cfg(target_arch = "aarch64")]
    let (pixels, amounts) = {
        let (fours, rest) = pixels.as_chunks_mut::<4>();
        let (by, left) = amounts.split_at(fours.len() * 4);
        // SAFETY: NEON is part of the aarch64 baseline.
        unsafe { neon::scale_each(fours, by.as_chunks::<4>().0) };
        (rest, left)
    };
    for (p, &a) in pixels.iter_mut().zip(amounts) {
        *p = scale(*p, a);
    }
}

/// `src` over `dst`.
#[inline(always)]
pub(crate) fn over(src: Px, dst: Px) -> Px {
    let inv = 255 - u32::from(src[3]);
    [
        (u32::from(src[0]) + div255(u32::from(dst[0]) * inv)).min(255) as u8,
        (u32::from(src[1]) + div255(u32::from(dst[1]) * inv)).min(255) as u8,
        (u32::from(src[2]) + div255(u32::from(dst[2]) * inv)).min(255) as u8,
        (u32::from(src[3]) + div255(u32::from(dst[3]) * inv)).min(255) as u8,
    ]
}

/// A solid premultiplied `color` over `dst`, through `coverage` when there is one.
pub(crate) fn blend_solid(dst: &mut [Px], color: Px, coverage: Option<&[u8]>) {
    match coverage {
        None if color[3] == 255 => dst.fill(color),
        None if color[3] == 0 => {}
        None => over_uniform(dst, color),
        Some(coverage) => {
            #[cfg(target_arch = "aarch64")]
            let (dst, coverage) = {
                let (fours, rest) = dst.as_chunks_mut::<4>();
                let (covered, left) = coverage.split_at(fours.len() * 4);
                // SAFETY: NEON is part of the aarch64 baseline.
                unsafe { neon::over_covered(fours, color, covered.as_chunks::<4>().0) };
                (rest, left)
            };
            let opaque = color[3] == 255;
            for (d, &c) in dst.iter_mut().zip(coverage) {
                match c {
                    0 => {}
                    255 if opaque => *d = color,
                    255 => *d = over(color, *d),
                    c => *d = over(scale(color, c), *d),
                }
            }
        }
    }
}

/// One premultiplied `color` over every pixel of `dst`.
fn over_uniform(dst: &mut [Px], color: Px) {
    #[cfg(target_arch = "aarch64")]
    let dst = {
        let (eights, rest) = dst.as_chunks_mut::<4>();
        // SAFETY: NEON is part of the aarch64 baseline.
        unsafe { neon::over_uniform(eights, color) };
        rest
    };
    for d in dst.iter_mut() {
        *d = over(color, *d);
    }
}

/// `over` eight bytes at a time, with the same rounding: `vrshrq_n_u16(x, 8)` is
/// `(x + 128) >> 8` and `vraddhn_u16(x, that)` adds them with 128 and keeps the high byte,
/// which is [`div255`]; the saturating add is its `min(255)`.
#[cfg(target_arch = "aarch64")]
mod neon {
    use super::Px;
    use std::arch::aarch64::*;

    #[inline(always)]
    unsafe fn div255(x: uint16x8_t) -> uint8x8_t {
        unsafe { vraddhn_u16(x, vrshrq_n_u16::<8>(x)) }
    }

    /// Each pixel scaled by its amount, four pixels a step.
    pub(super) unsafe fn scale_each(pixels: &mut [[Px; 4]], amounts: &[[u8; 4]]) {
        unsafe {
            let spread = vld1q_u8([0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3].as_ptr());
            for (four, by) in pixels.iter_mut().zip(amounts) {
                let p = four.as_mut_ptr().cast::<u8>();
                let v = vld1q_u8(p);
                let a = vqtbl1q_u8(
                    vreinterpretq_u8_u32(vdupq_n_u32(u32::from_ne_bytes(*by))),
                    spread,
                );
                let lo = div255(vmull_u8(vget_low_u8(v), vget_low_u8(a)));
                let hi = div255(vmull_u8(vget_high_u8(v), vget_high_u8(a)));
                vst1q_u8(p, vcombine_u8(lo, hi));
            }
        }
    }

    /// `color` scaled by each pixel's coverage, over it: four pixels a step, a step none of
    /// whose pixels is covered left as it is.
    pub(super) unsafe fn over_covered(dst: &mut [[Px; 4]], color: Px, coverage: &[[u8; 4]]) {
        unsafe {
            let src = vreinterpretq_u8_u32(vdupq_n_u32(u32::from_ne_bytes(color)));
            let spread = vld1q_u8([0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3].as_ptr());
            let alphas =
                vld1q_u8([3, 3, 3, 3, 7, 7, 7, 7, 11, 11, 11, 11, 15, 15, 15, 15].as_ptr());
            let blend = |v: uint8x16_t, covered: u32| {
                let c = vqtbl1q_u8(vreinterpretq_u8_u32(vdupq_n_u32(covered)), spread);
                let scaled = vcombine_u8(
                    div255(vmull_u8(vget_low_u8(src), vget_low_u8(c))),
                    div255(vmull_u8(vget_high_u8(src), vget_high_u8(c))),
                );
                let inv = vmvnq_u8(vqtbl1q_u8(scaled, alphas));
                let lo = div255(vmull_u8(vget_low_u8(v), vget_low_u8(inv)));
                let hi = div255(vmull_u8(vget_high_u8(v), vget_high_u8(inv)));
                vqaddq_u8(scaled, vcombine_u8(lo, hi))
            };
            // Two steps at a time, loads first, as in `over_uniform`.
            let len = dst.len().min(coverage.len());
            let (dst, coverage) = (&mut dst[..len], &coverage[..len]);
            let (pairs, rest) = dst.as_chunks_mut::<2>();
            let (covers, left) = coverage.as_chunks::<2>();
            for ([a, b], [ca, cb]) in pairs.iter_mut().zip(covers) {
                let (ca, cb) = (u32::from_ne_bytes(*ca), u32::from_ne_bytes(*cb));
                let (pa, pb) = (a.as_mut_ptr().cast::<u8>(), b.as_mut_ptr().cast::<u8>());
                match (ca, cb) {
                    (0, 0) => {}
                    (_, 0) => vst1q_u8(pa, blend(vld1q_u8(pa), ca)),
                    (0, _) => vst1q_u8(pb, blend(vld1q_u8(pb), cb)),
                    _ => {
                        let (va, vb) = (vld1q_u8(pa), vld1q_u8(pb));
                        vst1q_u8(pa, blend(va, ca));
                        vst1q_u8(pb, blend(vb, cb));
                    }
                }
            }
            for (d, c) in rest.iter_mut().zip(left) {
                let covered = u32::from_ne_bytes(*c);
                if covered != 0 {
                    let p = d.as_mut_ptr().cast::<u8>();
                    vst1q_u8(p, blend(vld1q_u8(p), covered));
                }
            }
        }
    }

    /// Each `src` pixel scaled by `alpha` (when not 255), over `dst`: four pixels a step,
    /// a step of four transparent sources left as it is.
    pub(super) unsafe fn over_pixels(dst: &mut [[Px; 4]], src: &[[Px; 4]], alpha: u8) {
        unsafe {
            let alphas =
                vld1q_u8([3, 3, 3, 3, 7, 7, 7, 7, 11, 11, 11, 11, 15, 15, 15, 15].as_ptr());
            let a = vdup_n_u8(alpha);
            let blend = |mut v: uint8x16_t, under: uint8x16_t| {
                if alpha != 255 {
                    v = vcombine_u8(
                        div255(vmull_u8(vget_low_u8(v), a)),
                        div255(vmull_u8(vget_high_u8(v), a)),
                    );
                }
                let inv = vmvnq_u8(vqtbl1q_u8(v, alphas));
                let lo = div255(vmull_u8(vget_low_u8(under), vget_low_u8(inv)));
                let hi = div255(vmull_u8(vget_high_u8(under), vget_high_u8(inv)));
                vqaddq_u8(v, vcombine_u8(lo, hi))
            };
            let clear = |v: uint8x16_t| vmaxvq_u32(vreinterpretq_u32_u8(v)) == 0;
            // Two steps at a time, loads first, as in `over_uniform`.
            let len = dst.len().min(src.len());
            let (dst, src) = (&mut dst[..len], &src[..len]);
            let (pairs, rest) = dst.as_chunks_mut::<2>();
            let (sources, left) = src.as_chunks::<2>();
            for ([a, b], [sa, sb]) in pairs.iter_mut().zip(sources) {
                let (va, vb) = (vld1q_u8(sa.as_ptr().cast()), vld1q_u8(sb.as_ptr().cast()));
                let (pa, pb) = (a.as_mut_ptr().cast::<u8>(), b.as_mut_ptr().cast::<u8>());
                let (ua, ub) = (vld1q_u8(pa), vld1q_u8(pb));
                if !clear(va) {
                    vst1q_u8(pa, blend(va, ua));
                }
                if !clear(vb) {
                    vst1q_u8(pb, blend(vb, ub));
                }
            }
            for (d, s) in rest.iter_mut().zip(left) {
                let v = vld1q_u8(s.as_ptr().cast());
                if !clear(v) {
                    let p = d.as_mut_ptr().cast::<u8>();
                    vst1q_u8(p, blend(v, vld1q_u8(p)));
                }
            }
        }
    }

    /// Pairs of pixel pairs: 16 bytes a step, two independent steps at a time so an in-order
    /// core has the second load in flight while it blends the first.
    pub(super) unsafe fn over_uniform(dst: &mut [[Px; 4]], color: Px) {
        unsafe {
            let src = vreinterpretq_u8_u32(vdupq_n_u32(u32::from_ne_bytes(color)));
            let inv = vdup_n_u8(255 - color[3]);
            let blend = |v: uint8x16_t| {
                let lo = div255(vmull_u8(vget_low_u8(v), inv));
                let hi = div255(vmull_u8(vget_high_u8(v), inv));
                vqaddq_u8(src, vcombine_u8(lo, hi))
            };
            let (pairs, rest) = dst.as_chunks_mut::<2>();
            for [a, b] in pairs {
                let (pa, pb) = (a.as_mut_ptr().cast::<u8>(), b.as_mut_ptr().cast::<u8>());
                let (va, vb) = (vld1q_u8(pa), vld1q_u8(pb));
                vst1q_u8(pa, blend(va));
                vst1q_u8(pb, blend(vb));
            }
            for d in rest {
                let p = d.as_mut_ptr().cast::<u8>();
                vst1q_u8(p, blend(vld1q_u8(p)));
            }
        }
    }
}

/// Per-pixel premultiplied `src` over `dst`, through `coverage` when there is one.
pub(crate) fn blend_colors(dst: &mut [Px], src: &[Px], coverage: Option<&[u8]>) {
    match coverage {
        None => over_pixels(dst, src, 255),
        Some(coverage) => {
            for ((d, &s), &c) in dst.iter_mut().zip(src).zip(coverage) {
                match (c, s[3]) {
                    (0, _) | (_, 0) => {}
                    (255, 255) => *d = s,
                    (255, _) => *d = over(s, *d),
                    (c, _) => *d = over(scale(s, c), *d),
                }
            }
        }
    }
}

/// Removes `coverage` from `dst`: what lies below the surface shows there.
pub(crate) fn clear(dst: &mut [Px], coverage: Option<&[u8]>) {
    match coverage {
        None => dst.fill([0; 4]),
        Some(coverage) => {
            for (d, &c) in dst.iter_mut().zip(coverage) {
                match c {
                    0 => {}
                    255 => *d = [0; 4],
                    c => *d = scale(*d, 255 - c),
                }
            }
        }
    }
}

/// `src` scaled by `alpha` over `dst`.
pub(crate) fn blend_alpha(dst: &mut [Px], src: &[Px], alpha: u8) {
    if alpha == 255 {
        return blend_colors(dst, src, None);
    }
    if alpha == 0 {
        return;
    }
    over_pixels(dst, src, alpha);
}

/// `src` scaled by `alpha` over `dst`, pixel by pixel.
fn over_pixels(dst: &mut [Px], src: &[Px], alpha: u8) {
    let len = dst.len().min(src.len());
    let (dst, src) = (&mut dst[..len], &src[..len]);
    #[cfg(target_arch = "aarch64")]
    let (dst, src) = {
        let (quads, dst_rest) = dst.as_chunks_mut::<4>();
        let (src_quads, src_rest) = src.as_chunks::<4>();
        // SAFETY: NEON is part of the aarch64 baseline; both slices hold the same pixels.
        unsafe { neon::over_pixels(quads, src_quads, alpha) };
        (dst_rest, src_rest)
    };
    for (d, &s) in dst.iter_mut().zip(src) {
        if s[3] != 0 {
            *d = over(scale(s, alpha), *d);
        }
    }
}

/// Rows of a premultiplied surface covering `rect` of the frame.
#[derive(Default)]
pub(crate) struct Surface {
    pub px: Vec<Px>,
    pub rect: IRect,
}

impl Surface {
    /// A transparent surface over `rect`, reusing `px`'s allocation.
    pub fn cleared(mut px: Vec<Px>, rect: IRect) -> Self {
        px.clear();
        px.resize(rect.area(), [0; 4]);
        Self { px, rect }
    }

    /// Row `y` of the surface, `x0..x1` in frame pixels.
    pub fn row_mut(&mut self, y: i32, x0: i32, x1: i32) -> &mut [Px] {
        row_mut(&mut self.px, self.rect, y, x0, x1)
    }

    pub fn row(&self, y: i32, x0: i32, x1: i32) -> &[Px] {
        let stride = self.rect.width();
        let start = (y - self.rect.y0) as usize * stride + (x0 - self.rect.x0) as usize;
        &self.px[start..start + (x1 - x0) as usize]
    }
}

/// Row `y`, `x0..x1` in frame pixels, of `px` covering `rect`.
pub(crate) fn row_mut(px: &mut [Px], rect: IRect, y: i32, x0: i32, x1: i32) -> &mut [Px] {
    let stride = rect.width();
    let start = (y - rect.y0) as usize * stride + (x0 - rect.x0) as usize;
    &mut px[start..start + (x1 - x0) as usize]
}

/// A colour as premultiplied RGBA8.
pub(crate) fn premultiply([r, g, b, a]: [u8; 4]) -> Px {
    [
        div255(u32::from(r) * u32::from(a)) as u8,
        div255(u32::from(g) * u32::from(a)) as u8,
        div255(u32::from(b) * u32::from(a)) as u8,
        a,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_scaled_at_once_is_each_pixel_scaled() {
        // Premultiplied pixels and amounts of every kind, over a length no step divides.
        let pixels: Vec<Px> = (0..259u32)
            .map(|i| {
                let a = (i * 97 % 256) as u8;
                [a / 3, a / 2, (i % 2) as u8 * a, a]
            })
            .collect();
        let amounts: Vec<u8> = (0..259u32).map(|i| (i * 53 % 256) as u8).collect();
        let mut row = pixels.clone();
        scale_each(&mut row, &amounts);
        for ((got, p), a) in row.iter().zip(&pixels).zip(&amounts) {
            assert_eq!(*got, scale(*p, *a));
        }
    }

    #[test]
    fn division_by_255_rounds_exactly_over_the_whole_range() {
        for x in 0..=255 * 255 {
            assert_eq!(div255(x), (x as f64 / 255.0).round() as u32, "{x}");
        }
    }

    #[test]
    fn blending_keeps_premultiplied_channels_within_alpha() {
        let mut row = [[10, 20, 30, 40], [200, 100, 0, 255], [0, 0, 0, 0]];
        blend_solid(
            &mut row,
            premultiply([255, 0, 0, 128]),
            Some(&[255, 128, 64]),
        );
        for pixel in row {
            assert!(pixel[..3].iter().all(|c| *c <= pixel[3]), "{pixel:?}");
        }
        let mut row = [[0, 0, 0, 255]; 2];
        blend_solid(&mut row, [255, 255, 255, 255], None);
        assert_eq!(row, [[255; 4]; 2]);
        clear(&mut row, Some(&[255, 128]));
        assert_eq!(row[0], [0; 4]);
        assert_eq!(row[1], [127; 4]);
    }

    #[test]
    fn boxes_intersect_and_cover_fractional_extents() {
        let a = IRect::covering(0.5, 0.5, 10.2, 3.0);
        assert_eq!(a, IRect::new(0, 0, 11, 3));
        assert_eq!(
            a.intersect(&IRect::new(5, 1, 20, 2)),
            IRect::new(5, 1, 11, 2)
        );
        assert!(a.intersect(&IRect::new(20, 20, 30, 30)).is_empty());
        assert_eq!(IRect::EMPTY.union(&a), a);
    }
}

#[cfg(test)]
mod blend_tests {
    use super::*;

    #[test]
    fn surfaces_blended_four_at_a_time_match_each_pixel_blended_alone() {
        let mut seed = 7u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) as u8
        };
        // Premultiplied: no channel above alpha, with runs of clear and opaque pixels; an odd
        // number of steps, so one is left after the pairs.
        let src: Vec<Px> = (0..207)
            .map(|i| {
                let a = match i % 7 {
                    0 | 1 => 0,
                    2 => 255,
                    _ => next(),
                };
                let c = |v: u8| (u32::from(v) * u32::from(a) / 255) as u8;
                [c(next()), c(next()), c(next()), a]
            })
            .collect();
        let under: Vec<Px> = (0..207).map(|_| [next(), next(), next(), 255]).collect();
        for alpha in [255, 254, 128, 1] {
            let mut fast = under.clone();
            blend_alpha(&mut fast, &src, alpha);
            let alone: Vec<Px> = under
                .iter()
                .zip(&src)
                .map(|(&d, &s)| {
                    if s[3] == 0 {
                        d
                    } else {
                        over(scale(s, alpha), d)
                    }
                })
                .collect();
            assert_eq!(fast, alone, "alpha {alpha}");
        }
    }

    #[test]
    fn a_colour_over_a_row_matches_it_over_each_pixel() {
        // Every destination byte, under premultiplied colours of every alpha.
        let row: Vec<Px> = (0..=255u8)
            .flat_map(|v| [[v, 255 - v, v / 2, v], [v, v, v, 255]])
            .chain([[1, 2, 3, 4]; 7])
            .collect();
        for alpha in (0..=255u8).step_by(5).chain([1, 254]) {
            let color = [alpha / 3, alpha / 2, alpha, alpha];
            let mut got = row.clone();
            over_uniform(&mut got, color);
            let want: Vec<Px> = row.iter().map(|d| over(color, *d)).collect();
            assert_eq!(got, want, "alpha {alpha}");
        }
    }

    #[test]
    fn a_colour_through_coverage_matches_it_over_each_pixel() {
        let row: Vec<Px> = (0..=255u8)
            .flat_map(|v| [[v, 255 - v, v / 2, v], [v, v, v, 255]])
            .chain([[1, 2, 3, 4]; 7])
            .collect();
        // Runs of none, all and some a step long, so a pair of steps may skip either half.
        let coverage: Vec<u8> = (0..row.len())
            .map(|i| match (i / 4) % 3 {
                0 => 0,
                1 => 255,
                _ => (i * 53 % 256) as u8,
            })
            .collect();
        for alpha in (0..=255u8).step_by(5).chain([1, 254]) {
            let color = [alpha / 3, alpha / 2, alpha, alpha];
            let mut got = row.clone();
            blend_solid(&mut got, color, Some(&coverage));
            let want: Vec<Px> = row
                .iter()
                .zip(&coverage)
                .map(|(d, &c)| match c {
                    0 => *d,
                    c => over(scale(color, c), *d),
                })
                .collect();
            assert_eq!(got, want, "alpha {alpha}");
        }
    }
}
