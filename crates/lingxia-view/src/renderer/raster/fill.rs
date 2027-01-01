//! Nonzero path filling by signed-area accumulation: each edge adds the area it leaves to
//! its right on every row it crosses, and a running sum along the row gives coverage.
use super::canvas::IRect;
use super::coverage::Mask;
use kurbo::{Affine, PathEl, Point};

/// Device pixels of flattening error.
const TOLERANCE: f64 = 0.2;

/// Most pixels one mask may hold: a larger shape is cut to its visible part.
const MAX_PIXELS: usize = (crate::viewport::MAX_SIDE as usize).pow(2);

/// `path`, filled under `transform`, as the coverage of the pixels it reaches inside `limit`.
/// `pad` widens the mask on every side, for filters that grow it.
pub(crate) fn fill(
    path: impl IntoIterator<Item = PathEl>,
    transform: Affine,
    limit: IRect,
    pad: i32,
) -> Option<Mask> {
    let mut lines: Vec<[f32; 4]> = Vec::new();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    let mut start = Point::ZERO;
    let mut current = Point::ZERO;
    let mut open = false;
    let push = |a: Point, b: Point, lines: &mut Vec<[f32; 4]>| {
        if a != b && a.is_finite() && b.is_finite() {
            lines.push([a.x as f32, a.y as f32, b.x as f32, b.y as f32]);
        }
    };
    kurbo::flatten(
        path.into_iter().map(|el| transform * el),
        TOLERANCE,
        |el| match el {
            PathEl::MoveTo(p) => {
                if open {
                    push(current, start, &mut lines);
                }
                (start, current, open) = (p, p, true);
                (x0, y0, x1, y1) = (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y));
            }
            PathEl::LineTo(p) => {
                push(current, p, &mut lines);
                current = p;
                (x0, y0, x1, y1) = (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y));
            }
            PathEl::ClosePath => {
                push(current, start, &mut lines);
                current = start;
            }
            _ => {}
        },
    );
    if open {
        push(current, start, &mut lines);
    }
    if lines.is_empty() {
        return None;
    }
    let region = IRect::covering(x0, y0, x1, y1)
        .inflate(pad)
        .intersect(&limit);
    if region.is_empty() || region.area() > MAX_PIXELS {
        return None;
    }
    Some(rasterize(&lines, region))
}

/// The lines (device pixels) as a coverage mask over `region`.
pub(crate) fn rasterize(lines: &[[f32; 4]], region: IRect) -> Mask {
    let (w, h) = (region.width(), region.height());
    let mut data = vec![0u8; w * h];
    // Band the float accumulator so a full-frame mask only needs one byte per pixel plus scratch.
    let rows = (1024 * 1024 / w.max(1)).max(1).min(h.max(1));
    let mut acc = vec![0f32; (w + 2) * rows];
    for (index, band) in data.chunks_mut(w.max(1) * rows).enumerate() {
        let first = region.y0 + (index * rows) as i32;
        let scratch = &mut acc[..(w + 2) * (band.len() / w)];
        if index > 0 {
            scratch.fill(0.0);
        }
        rasterize_rows(lines, region.x0, first, w, scratch, band);
    }
    Mask {
        x: region.x0,
        y: region.y0,
        w,
        h,
        data,
    }
}

fn rasterize_rows(
    lines: &[[f32; 4]],
    x: i32,
    first: i32,
    w: usize,
    acc: &mut [f32],
    data: &mut [u8],
) {
    let stride = w + 2;
    let ox = x as f32;
    let right = w as f32;
    for &[ax, ay, bx, by] in lines {
        let (ax, bx) = (ax - ox, bx - ox);
        // Split where the line leaves `0..w`: a part left of the region still winds every
        // pixel right of it, so it runs down the left edge; a part right of it reaches none.
        let mut cuts = [0.0f32, 1.0, 1.0, 1.0];
        let mut count = 1;
        if (ax - bx).abs() > f32::EPSILON {
            for edge in [0.0, right] {
                let t = (edge - ax) / (bx - ax);
                if t > 0.0 && t < 1.0 {
                    cuts[count] = t;
                    count += 1;
                }
            }
        }
        cuts[count] = 1.0;
        cuts[..=count].sort_by(f32::total_cmp);
        for pair in cuts[..=count].windows(2) {
            let (t0, t1) = (pair[0], pair[1]);
            if t1 <= t0 {
                continue;
            }
            let at = |t: f32| (ax + (bx - ax) * t, ay + (by - ay) * t);
            let (mut p, mut q) = (at(t0), at(t1));
            p.0 = p.0.clamp(0.0, right);
            q.0 = q.0.clamp(0.0, right);
            line(acc, stride, first, p, q);
        }
    }
    for (row, out) in acc
        .chunks_exact(stride)
        .zip(data.chunks_exact_mut(w.max(1)))
    {
        let mut sum = 0.0f32;
        for (o, a) in out.iter_mut().zip(row) {
            sum += a;
            *o = (sum.abs().min(1.0) * 255.0 + 0.5) as u8;
        }
    }
}

/// Adds the signed area right of the line `p`→`q` (x within `0..=w`, y in device pixels) to
/// `acc`, whose rows start at `first`. A row's share comes from the line alone, whatever rows
/// `acc` holds: bands of a frame must draw what the whole frame draws.
fn line(acc: &mut [f32], stride: usize, first: i32, p: (f32, f32), q: (f32, f32)) {
    if (p.1 - q.1).abs() <= f32::EPSILON {
        return;
    }
    let (dir, (x0, y0), (x1, y1)) = if p.1 < q.1 {
        (1.0f32, p, q)
    } else {
        (-1.0f32, q, p)
    };
    let dxdy = (x1 - x0) / (y1 - y0);
    let origin = first as f32;
    let end = y1.min(origin + (acc.len() / stride) as f32);
    // Rounding past an end would leave `0..=w`, and the area would land a pixel off.
    let (left, right) = (x0.min(x1), x0.max(x1));
    let at = |y: f32| (x0 + (y - y0) * dxdy).clamp(left, right);
    let mut y = y0.max(origin);
    while y < end {
        let top = y.floor();
        let next_y = (top + 1.0).min(end);
        let (x, next_x) = (at(y), at(next_y));
        let dy = next_y - y;
        let row = (top - origin) as usize;
        let d = dy * dir;
        let cells = &mut acc[row * stride..(row + 1) * stride];
        let (xa, xb) = if x < next_x { (x, next_x) } else { (next_x, x) };
        let xa_floor = xa.floor();
        let xai = (xa_floor.max(0.0) as usize).min(stride - 2);
        let xb_ceil = xb.ceil();
        let xbi = (xb_ceil.max(0.0) as usize).min(stride - 1);
        if xbi <= xai + 1 {
            let mid = 0.5 * (x + next_x) - xa_floor;
            cells[xai] += d - d * mid;
            cells[xai + 1] += d * mid;
        } else {
            let s = (xb - xa).recip();
            let x0f = xa - xa_floor;
            let a0 = 0.5 * s * (1.0 - x0f) * (1.0 - x0f);
            let x1f = xb - xb_ceil + 1.0;
            let am = 0.5 * s * x1f * x1f;
            cells[xai] += d * a0;
            if xbi == xai + 2 {
                cells[xai + 1] += d * (1.0 - a0 - am);
            } else {
                let a1 = s * (1.5 - x0f);
                cells[xai + 1] += d * (a1 - a0);
                for cell in &mut cells[xai + 2..xbi - 1] {
                    *cell += d * s;
                }
                let a2 = a1 + (xbi - xai - 3) as f32 * s;
                cells[xbi - 1] += d * (1.0 - a2 - am);
            }
            cells[xbi] += d * am;
        }
        y = next_y;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{BezPath, Circle, Rect, Shape};

    fn total(mask: &Mask) -> f64 {
        mask.data.iter().map(|c| f64::from(*c) / 255.0).sum()
    }

    #[test]
    fn large_displays_keep_coverage_across_mask_bands() {
        let region = IRect::new(7, 11, 1031, 1150);
        let lines = [
            [7.5, 11.25, 1029.75, 1149.5],
            [1029.75, 1149.5, 7.5, 1149.5],
            [7.5, 1149.5, 7.5, 11.25],
        ];
        let mask = rasterize(&lines, region);
        let mut whole = vec![0; region.area()];
        let mut acc = vec![0.0; (mask.w + 2) * mask.h];
        rasterize_rows(&lines, region.x0, region.y0, mask.w, &mut acc, &mut whole);
        assert!(
            whole
                .chunks_exact(mask.w)
                .nth(1024)
                .unwrap()
                .iter()
                .any(|&a| a > 0 && a < 255)
        );
        assert!(mask.data == whole);
    }

    #[test]
    fn a_square_fills_its_pixels_and_half_pixels() {
        let limit = IRect::new(0, 0, 100, 100);
        let mask = fill(
            Rect::new(1.0, 1.0, 4.0, 3.0).path_elements(0.1),
            Affine::IDENTITY,
            limit,
            0,
        )
        .unwrap();
        assert_eq!((mask.x, mask.y, mask.w, mask.h), (1, 1, 3, 2));
        assert!(mask.data.iter().all(|c| *c == 255), "{:?}", mask.data);
        let half = fill(
            Rect::new(0.5, 0.0, 2.0, 1.0).path_elements(0.1),
            Affine::IDENTITY,
            limit,
            0,
        )
        .unwrap();
        assert_eq!(half.data, [128, 255]);
    }

    #[test]
    fn a_circle_covers_its_area_and_holes_wind_out() {
        let limit = IRect::new(0, 0, 100, 100);
        let circle = Circle::new((50.0, 50.0), 20.0);
        let mask = fill(circle.path_elements(0.1), Affine::IDENTITY, limit, 0).unwrap();
        let area = std::f64::consts::PI * 400.0;
        // Flattening inscribes the curve: a little under the true area.
        assert!(
            (total(&mask) - area).abs() < area * 0.02,
            "{}",
            total(&mask)
        );
        let mut ring = BezPath::from_vec(circle.path_elements(0.1).collect());
        ring.extend(
            Circle::new((50.0, 50.0), 10.0)
                .to_path(0.1)
                .reverse_subpaths()
                .elements()
                .iter()
                .copied(),
        );
        let ring = fill(ring, Affine::IDENTITY, limit, 0).unwrap();
        assert_eq!(
            ring.data[(50 - ring.y) as usize * ring.w + (50 - ring.x) as usize],
            0
        );
        let expected = std::f64::consts::PI * 300.0;
        assert!((total(&ring) - expected).abs() < expected * 0.02);
    }

    #[test]
    fn a_band_of_a_shape_holds_the_rows_of_the_whole() {
        for (x, y) in [(32.0, 136.0), (180.0, 1510.0), (31.7, 40.3), (0.4, 700.9)] {
            for radius in [3.0, 27.9, 28.0, 56.0] {
                let shape = kurbo::RoundedRect::new(x, y, x + 300.0, y + 260.0, radius);
                let path = shape.to_path(0.1);
                let of = |limit| fill(path.iter(), Affine::IDENTITY, limit, 0).unwrap();
                let whole = of(IRect::new(0, 0, 600, 2000));
                for rows in [1, 7, 32, 35, 49] {
                    let mut from = whole.y;
                    while from < whole.y + whole.h as i32 {
                        let band = of(IRect::new(0, from, 600, from + rows));
                        let at = (band.y - whole.y) as usize * whole.w;
                        assert!(
                            band.data == whole.data[at..at + band.data.len()],
                            "radius {radius} at ({x}, {y}), {rows} rows from {from}"
                        );
                        from += rows;
                    }
                }
            }
        }
    }

    #[test]
    fn a_shape_cut_by_the_limit_keeps_its_winding_inside() {
        let mask = fill(
            Rect::new(-50.0, -50.0, 10.0, 10.0).path_elements(0.1),
            Affine::IDENTITY,
            IRect::new(0, 0, 20, 20),
            0,
        )
        .unwrap();
        assert_eq!((mask.x, mask.y, mask.w, mask.h), (0, 0, 10, 10));
        assert!(mask.data.iter().all(|c| *c == 255));
    }
}
