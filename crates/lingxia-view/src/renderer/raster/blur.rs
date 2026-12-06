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
    scratch.clear();
    scratch.resize(w * h, [0; 4]);
    for size in boxes(sigma) {
        let radius = (size - 1) / 2;
        if radius == 0 {
            continue;
        }
        horizontal(px, scratch, w, h, radius);
        vertical(scratch, px, w, h, radius);
    }
}

/// `1 / (2r + 1)` in 24-bit fixed point; `sum * inv >> 24` stays in `u32` for 8-bit sums.
fn inverse(radius: usize) -> u32 {
    let size = (2 * radius + 1) as u32;
    ((1u32 << 24) + size / 2) / size
}

fn horizontal(src: &[Px], dst: &mut [Px], w: usize, h: usize, r: usize) {
    let inv = inverse(r);
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        let out = &mut dst[y * w..(y + 1) * w];
        let mut sum = [0u32; 4];
        for p in row.iter().take(r.min(w)) {
            for c in 0..4 {
                sum[c] += u32::from(p[c]);
            }
        }
        for (x, o) in out.iter_mut().enumerate() {
            if x + r < w {
                let p = row[x + r];
                for c in 0..4 {
                    sum[c] += u32::from(p[c]);
                }
            }
            for c in 0..4 {
                o[c] = ((sum[c] * inv + (1 << 23)) >> 24) as u8;
            }
            if x >= r {
                let p = row[x - r];
                for c in 0..4 {
                    sum[c] -= u32::from(p[c]);
                }
            }
        }
    }
}

fn vertical(src: &[Px], dst: &mut [Px], w: usize, h: usize, r: usize) {
    let inv = inverse(r);
    let mut sums = vec![[0u32; 4]; w];
    for y in 0..r.min(h) {
        for (s, p) in sums.iter_mut().zip(&src[y * w..(y + 1) * w]) {
            for c in 0..4 {
                s[c] += u32::from(p[c]);
            }
        }
    }
    for y in 0..h {
        if y + r < h {
            for (s, p) in sums.iter_mut().zip(&src[(y + r) * w..(y + r + 1) * w]) {
                for c in 0..4 {
                    s[c] += u32::from(p[c]);
                }
            }
        }
        for (o, s) in dst[y * w..(y + 1) * w].iter_mut().zip(&sums) {
            for c in 0..4 {
                o[c] = ((s[c] * inv + (1 << 23)) >> 24) as u8;
            }
        }
        if y >= r {
            for (s, p) in sums.iter_mut().zip(&src[(y - r) * w..(y - r + 1) * w]) {
                for c in 0..4 {
                    s[c] -= u32::from(p[c]);
                }
            }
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
    let mut out = vec![[0u8; 4]; sw * sh];
    for sy in 0..sh {
        let (y0, y1) = (sy * factor, ((sy + 1) * factor).min(h));
        for sx in 0..sw {
            let (x0, x1) = (sx * factor, ((sx + 1) * factor).min(w));
            let mut sum = [0u32; 4];
            for y in y0..y1 {
                for p in &px[y * w + x0..y * w + x1] {
                    for c in 0..4 {
                        sum[c] += u32::from(p[c]);
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            out[sy * sw + sx] = sum.map(|s| ((s + n / 2) / n) as u8);
        }
    }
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
    for (y, row) in out.chunks_exact_mut(w).take(h).enumerate() {
        let (t0, t1, wy) = taps(oy + y, sh);
        let (top, bottom) = (
            &small[t0 * sw..(t0 + 1) * sw],
            &small[t1 * sw..(t1 + 1) * sw],
        );
        for (o, &(x0, x1, wx)) in row.iter_mut().zip(&columns) {
            let (p00, p10, p01, p11) = (top[x0], top[x1], bottom[x0], bottom[x1]);
            for c in 0..4 {
                let top = u32::from(p00[c]) * (256 - wx) + u32::from(p10[c]) * wx;
                let bottom = u32::from(p01[c]) * (256 - wx) + u32::from(p11[c]) * wx;
                o[c] = ((top * (256 - wy) + bottom * wy + (1 << 15)) >> 16) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
