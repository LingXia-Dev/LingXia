//! Gaussian blur as three box passes, at a reduced size when the blur is wide.
use super::canvas::Px;

/// Box widths whose three passes approximate a Gaussian of `sigma`.
fn boxes(sigma: f32) -> [usize; 3] {
    let n = 3.0f32;
    let ideal = (12.0 * sigma * sigma / n + 1.0).sqrt();
    let mut lower = ideal.floor() as i32;
    if lower % 2 == 0 {
        lower -= 1;
    }
    let lower = lower.max(1);
    let upper = lower + 2;
    let l = lower as f32;
    let m = ((12.0 * sigma * sigma - n * l * l - 4.0 * n * l - 3.0 * n) / (-4.0 * l - 4.0)).round()
        as i32;
    std::array::from_fn(|i| if (i as i32) < m { lower } else { upper } as usize)
}

/// Blurs `px` (`w × h`) in place by a standard deviation of `sigma` pixels; outside it is
/// transparent.
pub(crate) fn blur(px: &mut [Px], w: usize, h: usize, sigma: f32, scratch: &mut Vec<Px>) {
    if sigma < 0.3 || w == 0 || h == 0 {
        return;
    }
    let factor = reduction(sigma);
    if factor == 1 {
        return box_blur(px, w, h, sigma, scratch);
    }
    let (sw, sh) = (w.div_ceil(factor), h.div_ceil(factor));
    let mut small = downsample(px, w, h, factor, sw, sh);
    box_blur(&mut small, sw, sh, sigma / factor as f32, scratch);
    upsample(&small, sw, sh, factor, px, w, h);
}

/// How much a blur of `sigma` shrinks its image first: past a few pixels a blur keeps no
/// detail a smaller copy would lose.
pub(crate) fn reduction(sigma: f32) -> usize {
    ((sigma / 3.0).floor() as usize).clamp(1, 8)
}

pub(crate) fn box_blur(px: &mut [Px], w: usize, h: usize, sigma: f32, scratch: &mut Vec<Px>) {
    #[cfg(all(test, feature = "gpu"))]
    if super::exact::held() {
        return super::exact::gaussian(px, w, h, sigma);
    }
    passes(
        px,
        w,
        h,
        [boxes(sigma); 2],
        super::rows_per_piece(h),
        scratch,
    );
}

/// Widest deviation [`blur_axes`] takes: it keeps a pass's sums within `u32`.
const MAX_SIGMA: f32 = 16384.0;

/// [`box_blur`] with a standard deviation for each axis, on the calling thread alone: an image
/// decodes beside the frames, which want the raster threads.
pub(crate) fn blur_axes(px: &mut [Px], w: usize, h: usize, sigma: [f32; 2]) {
    let sizes = sigma.map(|sigma| boxes(sigma.min(MAX_SIGMA)));
    passes(px, w, h, sizes, h, &mut Vec::new());
}

/// Three passes of boxes `[across, down]` wide, shared out `rows` rows at a time.
fn passes(
    px: &mut [Px],
    w: usize,
    h: usize,
    [across, down]: [[usize; 3]; 2],
    rows: usize,
    scratch: &mut Vec<Px>,
) {
    scratch.clear();
    scratch.resize(w * h, [0; 4]);
    for radii in across.into_iter().zip(down) {
        let (across, down) = ((radii.0 - 1) / 2, (radii.1 - 1) / 2);
        if across == 0 && down == 0 {
            continue;
        }
        let source: &[Px] = px;
        super::in_chunks(scratch, rows * w, w * h, &|piece, dst| {
            horizontal(&source[piece * rows * w..][..dst.len()], dst, w, across);
        });
        let source: &[Px] = scratch;
        super::in_chunks(px, rows * w, w * h, &|piece, dst| {
            vertical(source, dst, w, h, down, piece * rows);
        });
    }
}

/// `1 / (2r + 1)` in 24-bit fixed point; `sum * inv >> 24` stays in `u32` for 8-bit sums.
fn inverse(radius: usize) -> u32 {
    let size = (2 * radius + 1) as u32;
    ((1u32 << 24) + size / 2) / size
}

/// Rows of `src` (each `w` wide) box-filtered across into `dst`.
fn horizontal(src: &[Px], dst: &mut [Px], w: usize, r: usize) {
    let inv = inverse(r);
    for (row, out) in src.chunks_exact(w).zip(dst.chunks_exact_mut(w)) {
        #[cfg(target_arch = "aarch64")]
        {
            // SAFETY: NEON is part of the aarch64 baseline.
            unsafe { neon::horizontal(row, out, r, inv) };
            continue;
        }
        #[allow(unreachable_code)]
        let mut sum = [0u32; 4];
        for p in row.iter().take(r.min(w)) {
            add(&mut sum, p);
        }
        for (x, o) in out.iter_mut().enumerate() {
            if let Some(p) = row.get(x + r) {
                add(&mut sum, p);
            }
            *o = mean(&sum, inv);
            if x >= r {
                sub(&mut sum, &row[x - r]);
            }
        }
    }
}

/// `src` (`w × h`) box-filtered down into `dst`, its rows from `first` on.
fn vertical(src: &[Px], dst: &mut [Px], w: usize, h: usize, r: usize, first: usize) {
    let inv = inverse(r);
    let mut sums = vec![[0u32; 4]; w];
    let row = |y: usize| &src[y * w..(y + 1) * w];
    // The window as it stands before `first`'s lower row is added.
    for y in first.saturating_sub(r)..(first + r).min(h) {
        rows::add(&mut sums, row(y));
    }
    for (y, out) in (first..h).zip(dst.chunks_exact_mut(w)) {
        if y + r < h {
            rows::add(&mut sums, row(y + r));
        }
        rows::mean(&sums, out, inv);
        if y >= r {
            rows::sub(&mut sums, row(y - r));
        }
    }
}

fn add(sum: &mut [u32; 4], p: &Px) {
    for c in 0..4 {
        sum[c] += u32::from(p[c]);
    }
}

fn sub(sum: &mut [u32; 4], p: &Px) {
    for c in 0..4 {
        sum[c] -= u32::from(p[c]);
    }
}

fn mean(sum: &[u32; 4], inv: u32) -> Px {
    sum.map(|s| ((s * inv + (1 << 23)) >> 24) as u8)
}

/// The vertical pass's per-row steps over a row of running sums, four pixels a step on NEON.
mod rows {
    use super::Px;

    pub(super) fn add(sums: &mut [[u32; 4]], row: &[Px]) {
        #[cfg(target_arch = "aarch64")]
        let (sums, row) = {
            // SAFETY: NEON is part of the aarch64 baseline.
            let done = unsafe { super::neon::step(sums, row, false) };
            (&mut sums[done..], &row[done..])
        };
        for (s, p) in sums.iter_mut().zip(row) {
            super::add(s, p);
        }
    }

    pub(super) fn sub(sums: &mut [[u32; 4]], row: &[Px]) {
        #[cfg(target_arch = "aarch64")]
        let (sums, row) = {
            // SAFETY: NEON is part of the aarch64 baseline.
            let done = unsafe { super::neon::step(sums, row, true) };
            (&mut sums[done..], &row[done..])
        };
        for (s, p) in sums.iter_mut().zip(row) {
            super::sub(s, p);
        }
    }

    pub(super) fn mean(sums: &[[u32; 4]], out: &mut [Px], inv: u32) {
        #[cfg(target_arch = "aarch64")]
        let (sums, out) = {
            // SAFETY: NEON is part of the aarch64 baseline.
            let done = unsafe { super::neon::mean(sums, out, inv) };
            (&sums[done..], &mut out[done..])
        };
        for (o, s) in out.iter_mut().zip(sums) {
            *o = super::mean(s, inv);
        }
    }
}

/// The mean of each `factor × factor` block.
pub(crate) fn downsample(
    px: &[Px],
    w: usize,
    h: usize,
    factor: usize,
    sw: usize,
    sh: usize,
) -> Vec<Px> {
    debug_assert!(factor <= 8 && w.div_ceil(factor) == sw && h.div_ceil(factor) == sh);
    let mut out = vec![[0u8; 4]; sw * sh];
    let per = super::rows_per_piece(sh);
    super::in_chunks(&mut out, per * sw, w * h, &|piece, out| {
        // Channels summed two to a word, 16 bits apiece: at most 8 × 8 pixels of 255 fit.
        let mut sums = vec![[0u32; 2]; sw];
        for (sy, out) in (piece * per..).zip(out.chunks_exact_mut(sw)) {
            sums.fill([0; 2]);
            let rows = &px[sy * factor * w..((sy + 1) * factor).min(h) * w];
            for row in rows.chunks_exact(w) {
                for (sum, block) in sums.iter_mut().zip(row.chunks(factor)) {
                    for p in block {
                        let p = u32::from_le_bytes(*p);
                        sum[0] += p & 0x00ff_00ff;
                        sum[1] += (p >> 8) & 0x00ff_00ff;
                    }
                }
            }
            for (sx, (o, &[even, odd])) in out.iter_mut().zip(&sums).enumerate() {
                let n = (rows.len() / w * factor.min(w - sx * factor)) as u32;
                let mean = |s: u32| (((s & 0xffff) + n / 2) / n) as u8;
                *o = [mean(even), mean(odd), mean(even >> 16), mean(odd >> 16)];
            }
        }
    });
    out
}

/// `small` scaled up by `factor` into `px`, bilinearly.
pub(crate) fn upsample(
    small: &[Px],
    sw: usize,
    sh: usize,
    factor: usize,
    px: &mut [Px],
    w: usize,
    h: usize,
) {
    upsample_window(small, sw, sh, factor, px, [0, 0, w, h]);
}

/// The window `[x, y, w, h]` of `small` scaled up by `factor`, bilinearly, into `out`
/// (`w × h`).
pub(crate) fn upsample_window(
    small: &[Px],
    sw: usize,
    sh: usize,
    factor: usize,
    out: &mut [Px],
    [ox, oy, w, h]: [usize; 4],
) {
    let f = factor as f32;
    // Each axis's source pair and weight, the same for every row or column.
    let taps = |i: usize, n: usize| -> (usize, usize, u32) {
        let s = (i as f32 + 0.5) / f - 0.5;
        let floor = s.floor();
        let weight = ((s - floor) * 256.0) as u32;
        let t = floor as i32;
        let last = n as i32 - 1;
        (
            t.clamp(0, last) as usize,
            (t + 1).clamp(0, last) as usize,
            weight,
        )
    };
    let columns: Vec<_> = (ox..ox + w).map(|x| taps(x, sw)).collect();
    // Bilinear is separable and the products are the same either way, so every pixel is too:
    // each source row is blended across once, and output rows blend two of those, which are
    // contiguous. A blended channel is at most 255 × 256 and fits 16 bits.
    let across = |t: usize, line: &mut [[u16; 4]]| {
        let source = &small[t * sw..(t + 1) * sw];
        for (o, &(x0, x1, wx)) in line.iter_mut().zip(&columns) {
            let (l, r, wx) = (source[x0], source[x1], wx as u16);
            *o = std::array::from_fn(|c| u16::from(l[c]) * (256 - wx) + u16::from(r[c]) * wx);
        }
    };
    let rows = super::rows_per_piece(h);
    super::in_chunks(&mut out[..w * h], rows * w, w * h, &|piece, out| {
        let mut lines = [vec![[0u16; 4]; w], vec![[0u16; 4]; w]];
        let mut held = [usize::MAX; 2];
        for (y, row) in (piece * rows..).zip(out.chunks_exact_mut(w)) {
            let (t0, t1, wy) = taps(oy + y, sh);
            // Rows only move down: the lower line usually becomes the upper.
            if held[0] != t0 {
                if held[1] == t0 {
                    lines.swap(0, 1);
                    held.swap(0, 1);
                } else {
                    across(t0, &mut lines[0]);
                    held[0] = t0;
                }
            }
            if held[1] != t1 {
                across(t1, &mut lines[1]);
                held[1] = t1;
            }
            down(&lines[0], &lines[1], wy as u16, row);
        }
    });
}

/// Each pixel of `row` between the blended lines `top` and `bottom`, `wy` of the way down.
fn down(top: &[[u16; 4]], bottom: &[[u16; 4]], wy: u16, row: &mut [Px]) {
    #[cfg(target_arch = "aarch64")]
    let (top, bottom, row) = {
        // SAFETY: NEON is part of the aarch64 baseline.
        let done = unsafe { neon::down(top, bottom, wy, row) };
        (&top[done..], &bottom[done..], &mut row[done..])
    };
    let wy = u32::from(wy);
    for ((o, t), b) in row.iter_mut().zip(top).zip(bottom) {
        *o = std::array::from_fn(|c| {
            ((u32::from(t[c]) * (256 - wy) + u32::from(b[c]) * wy + (1 << 15)) >> 16) as u8
        });
    }
}

#[cfg(target_arch = "aarch64")]
mod neon {
    use super::Px;
    use std::arch::aarch64::*;

    /// A pixel's channels widened to 32 bits.
    #[inline(always)]
    unsafe fn wide(p: &Px) -> uint32x4_t {
        unsafe {
            vmovl_u16(vget_low_u16(vmovl_u8(vcreate_u8(u64::from(
                u32::from_le_bytes(*p),
            )))))
        }
    }

    /// `(sum * inv + 2^23) >> 24` per channel: the rounding shift is the same sum, kept from
    /// overflowing, which it never does for these sums.
    #[inline(always)]
    unsafe fn mean4(sum: uint32x4_t, inv: u32) -> uint16x4_t {
        unsafe { vmovn_u32(vrshrq_n_u32::<24>(vmulq_n_u32(sum, inv))) }
    }

    /// [`super::horizontal`] for one row, the running sum held in one register.
    pub(super) unsafe fn horizontal(row: &[Px], out: &mut [Px], r: usize, inv: u32) {
        unsafe {
            let mut sum = vdupq_n_u32(0);
            for p in row.iter().take(r) {
                sum = vaddq_u32(sum, wide(p));
            }
            for (x, o) in out.iter_mut().enumerate() {
                if let Some(p) = row.get(x + r) {
                    sum = vaddq_u32(sum, wide(p));
                }
                let m = mean4(sum, inv);
                let bytes = vmovn_u16(vcombine_u16(m, m));
                *o = vget_lane_u32::<0>(vreinterpret_u32_u8(bytes)).to_le_bytes();
                if x >= r {
                    sum = vsubq_u32(sum, wide(&row[x - r]));
                }
            }
        }
    }

    /// `row` added to (or taken from) `sums`, four pixels a step; returns the pixels done.
    pub(super) unsafe fn step(sums: &mut [[u32; 4]], row: &[Px], take: bool) -> usize {
        let fours = sums.len().min(row.len()) / 4;
        unsafe {
            for i in 0..fours {
                let p = vld1q_u8(row.as_ptr().add(4 * i).cast());
                let (lo, hi) = (vmovl_u8(vget_low_u8(p)), vmovl_high_u8(p));
                let px = [
                    vmovl_u16(vget_low_u16(lo)),
                    vmovl_high_u16(lo),
                    vmovl_u16(vget_low_u16(hi)),
                    vmovl_high_u16(hi),
                ];
                let at: *mut u32 = sums.as_mut_ptr().add(4 * i).cast();
                for (k, v) in px.into_iter().enumerate() {
                    let s = vld1q_u32(at.add(4 * k));
                    let s = if take {
                        vsubq_u32(s, v)
                    } else {
                        vaddq_u32(s, v)
                    };
                    vst1q_u32(at.add(4 * k), s);
                }
            }
        }
        fours * 4
    }

    /// Each pixel's mean from `sums`, four pixels a step; returns the pixels done.
    pub(super) unsafe fn mean(sums: &[[u32; 4]], out: &mut [Px], inv: u32) -> usize {
        let fours = sums.len().min(out.len()) / 4;
        unsafe {
            for i in 0..fours {
                let at: *const u32 = sums.as_ptr().add(4 * i).cast();
                let m = |k: usize| mean4(vld1q_u32(at.add(4 * k)), inv);
                let lo = vmovn_u16(vcombine_u16(m(0), m(1)));
                let hi = vmovn_u16(vcombine_u16(m(2), m(3)));
                vst1q_u8(out.as_mut_ptr().add(4 * i).cast(), vcombine_u8(lo, hi));
            }
        }
        fours * 4
    }

    /// [`super::down`] two pixels a step, with the same arithmetic; returns the pixels done.
    pub(super) unsafe fn down(
        top: &[[u16; 4]],
        bottom: &[[u16; 4]],
        wy: u16,
        row: &mut [Px],
    ) -> usize {
        let pairs = top.len().min(bottom.len()).min(row.len()) / 2;
        unsafe {
            for i in 0..pairs {
                let t = vld1q_u16(top.as_ptr().add(2 * i).cast());
                let b = vld1q_u16(bottom.as_ptr().add(2 * i).cast());
                let lo = vmlal_n_u16(vmull_n_u16(vget_low_u16(t), 256 - wy), vget_low_u16(b), wy);
                let hi = vmlal_high_n_u16(vmull_high_n_u16(t, 256 - wy), b, wy);
                let v = vcombine_u16(vrshrn_n_u32::<16>(lo), vrshrn_n_u32::<16>(hi));
                vst1_u8(row.as_mut_ptr().add(2 * i).cast(), vmovn_u16(v));
            }
        }
        pairs * 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(len: usize) -> Vec<Px> {
        let mut seed = 0x2545_f491u32;
        (0..len)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                seed.to_le_bytes()
            })
            .collect()
    }

    #[test]
    fn box_passes_match_each_pixel_summed_over_its_window() {
        let (w, h, r) = (23, 9, 3);
        let src = noise(w * h);
        let inv = inverse(r);
        let at = |x: isize, y: isize| -> Option<Px> {
            ((0..w as isize).contains(&x) && (0..h as isize).contains(&y))
                .then(|| src[y as usize * w + x as usize])
        };
        let mut across = vec![[0; 4]; w * h];
        horizontal(&src, &mut across, w, r);
        let mut down = vec![[0; 4]; w * h];
        vertical(&src, &mut down, w, h, r, 0);
        // From a row inside, the window is taken up as it stood there.
        let mut tail = vec![[0; 4]; w * (h - 4)];
        vertical(&src, &mut tail, w, h, r, 4);
        assert_eq!(tail, down[4 * w..]);
        for y in 0..h as isize {
            for x in 0..w as isize {
                let window = |step: &dyn Fn(isize) -> Option<Px>| {
                    let mut sum = [0u32; 4];
                    for p in (-(r as isize)..=r as isize).filter_map(step) {
                        add(&mut sum, &p);
                    }
                    mean(&sum, inv)
                };
                let i = y as usize * w + x as usize;
                assert_eq!(across[i], window(&|d| at(x + d, y)), "across {x},{y}");
                assert_eq!(down[i], window(&|d| at(x, y + d)), "down {x},{y}");
            }
        }
    }

    #[test]
    fn a_shrunk_image_matches_each_block_averaged_alone() {
        for (w, h) in [(1, 1), (8, 8), (61, 47), (200, 3)] {
            let px = noise(w * h);
            for factor in 2..=8 {
                let (sw, sh) = (w.div_ceil(factor), h.div_ceil(factor));
                let got = downsample(&px, w, h, factor, sw, sh);
                for (i, got) in got.iter().enumerate() {
                    let (sx, sy) = (i % sw * factor, i / sw * factor);
                    let block = (sy..(sy + factor).min(h))
                        .flat_map(|y| (sx..(sx + factor).min(w)).map(move |x| y * w + x));
                    let n = block.clone().count() as u32;
                    let want: Px = std::array::from_fn(|c| {
                        let sum: u32 = block.clone().map(|at| u32::from(px[at][c])).sum();
                        ((sum + n / 2) / n) as u8
                    });
                    assert_eq!(*got, want, "{w}x{h} by {factor}, {i}");
                }
            }
        }
    }

    #[test]
    fn an_upsampled_window_matches_each_pixel_filtered_alone() {
        let (sw, sh, factor) = (9, 7, 5);
        let small = noise(sw * sh);
        let [ox, oy, w, h] = [3, 4, 33, 25];
        let mut out = vec![[0; 4]; w * h];
        upsample_window(&small, sw, sh, factor, &mut out, [ox, oy, w, h]);
        let taps = |i: usize, n: usize| {
            let s = (i as f32 + 0.5) / factor as f32 - 0.5;
            let t = s.floor() as i32;
            let clamp = |t: i32| t.clamp(0, n as i32 - 1) as usize;
            (clamp(t), clamp(t + 1), ((s - s.floor()) * 256.0) as u32)
        };
        for y in 0..h {
            let (t0, t1, wy) = taps(oy + y, sh);
            for x in 0..w {
                let (x0, x1, wx) = taps(ox + x, sw);
                let p = |x: usize, y: usize| small[y * sw + x];
                let expected: Px = std::array::from_fn(|c| {
                    let top = u32::from(p(x0, t0)[c]) * (256 - wx) + u32::from(p(x1, t0)[c]) * wx;
                    let bottom =
                        u32::from(p(x0, t1)[c]) * (256 - wx) + u32::from(p(x1, t1)[c]) * wx;
                    ((top * (256 - wy) + bottom * wy + (1 << 15)) >> 16) as u8
                });
                assert_eq!(out[y * w + x], expected, "{x},{y}");
            }
        }
    }

    #[test]
    fn box_widths_add_up_to_the_gaussian_variance() {
        for sigma in [1.0f32, 2.5, 6.0, 12.0] {
            let variance: f32 = boxes(sigma)
                .iter()
                .map(|w| ((w * w) as f32 - 1.0) / 12.0)
                .sum();
            assert!((variance - sigma * sigma).abs() < sigma * sigma * 0.25 + 1.0);
        }
    }

    #[test]
    fn each_axis_blurs_by_its_own_deviation() {
        let (w, h) = (81, 41);
        let mut source = vec![[0u8; 4]; w * h];
        for y in 16..25 {
            source[y * w + 36..y * w + 45].fill([240; 4]);
        }
        let blurred = |sigma: [f32; 2]| {
            let mut px = source.clone();
            blur_axes(&mut px, w, h, sigma);
            px
        };
        let mut even = source.clone();
        box_blur(&mut even, w, h, 3.0, &mut Vec::new());
        assert_eq!(blurred([3.0, 3.0]), even);
        assert_eq!(blurred([0.0, 0.0]), source);

        let across = blurred([3.0, 0.0]);
        assert!(across[20 * w + 33][3] > 0 && across[20 * w + 36][3] < 240);
        assert!(
            across[..16 * w]
                .iter()
                .chain(&across[25 * w..])
                .all(|p| p[3] == 0)
        );
        let down = blurred([0.0, 3.0]);
        assert!(down[13 * w + 40][3] > 0 && down[16 * w + 40][3] < 240);
        assert!(
            down.chunks_exact(w)
                .all(|row| row[35][3] == 0 && row[45][3] == 0)
        );

        // The widest a page can ask for stays within the sums, whatever the image's size.
        let mut white = vec![[255u8; 4]; w * h];
        blur_axes(&mut white, w, h, [f32::MAX; 2]);
        assert!(white.iter().all(|p| p[3] <= 1));
    }

    #[test]
    fn a_blur_spreads_a_point_and_keeps_its_weight() {
        for sigma in [2.0f32, 10.0] {
            let (w, h) = (64, 64);
            let mut px = vec![[0u8; 4]; w * h];
            for y in 28..36 {
                for x in 28..36 {
                    px[y * w + x] = [255; 4];
                }
            }
            let before: u32 = px.iter().map(|p| u32::from(p[3])).sum();
            blur(&mut px, w, h, sigma, &mut Vec::new());
            let after: u32 = px.iter().map(|p| u32::from(p[3])).sum();
            assert!((before as f32 - after as f32).abs() < before as f32 * 0.08);
            // Inside the block's edge it softens; a standard deviation past it, it has reached.
            assert!(px[32 * w + 32][3] < 255 && px[32 * w + 27 - sigma as usize][3] > 0);
            assert!(px.iter().all(|p| p[0] <= p[3]));
        }
    }
}
