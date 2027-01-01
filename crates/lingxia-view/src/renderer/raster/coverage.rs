//! How much of each pixel a shape covers, a row at a time.
use super::canvas::IRect;
use std::sync::Arc;

/// What [`Coverage::row`] wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    /// Nothing on this row.
    Empty,
    /// Every pixel of the span fully: the buffer is left as it was.
    Full,
    /// The buffer holds each pixel's coverage.
    Partial,
}

pub(crate) trait Coverage {
    /// The device pixels coverage can be nonzero in.
    fn bounds(&self) -> IRect;
    /// Coverage of `x0..x1` on row `y` into `out`, which is `x1 - x0` long.
    fn row(&self, y: i32, x0: i32, x1: i32, out: &mut [u8]) -> Row;
    /// The parts of `x0..x1` on row `y` that can be covered; a ring leaves out its hole.
    fn spans(&self, _y: i32, x0: i32, x1: i32, out: &mut Vec<(i32, i32)>) {
        out.push((x0, x1));
    }
    /// Columns of row `y` every pixel of which is fully covered, when the shape knows them.
    fn full_span(&self, _y: i32) -> Option<(i32, i32)> {
        None
    }
}

/// How much of `[p, p + 1)` lies in `[a, b)`.
#[inline(always)]
fn overlap(p: f32, a: f32, b: f32) -> f32 {
    ((p + 1.0).min(b) - p.max(a)).clamp(0.0, 1.0)
}

#[inline(always)]
fn to_u8(coverage: f32) -> u8 {
    (coverage.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// An axis-aligned rectangle with fractional edges.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RectCov {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl RectCov {
    pub fn new(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Self { x0, y0, x1, y1 }
    }

    /// Columns every pixel of which is fully inside.
    fn inner_columns(&self) -> (i32, i32) {
        (self.x0.ceil() as i32, self.x1.floor() as i32)
    }
}

impl Coverage for RectCov {
    fn bounds(&self) -> IRect {
        IRect::covering(
            f64::from(self.x0),
            f64::from(self.y0),
            f64::from(self.x1),
            f64::from(self.y1),
        )
    }

    fn row(&self, y: i32, x0: i32, x1: i32, out: &mut [u8]) -> Row {
        let vertical = overlap(y as f32, self.y0, self.y1);
        if vertical <= 0.0 {
            return Row::Empty;
        }
        let (inner0, inner1) = self.inner_columns();
        if vertical >= 1.0 && x0 >= inner0 && x1 <= inner1 {
            return Row::Full;
        }
        // Between the edges' own columns the row is `vertical` throughout.
        let len = out.len() as i64;
        let at = |x: i32| (i64::from(x) - i64::from(x0)).clamp(0, len) as usize;
        let from = at(inner0);
        let to = at(inner1).max(from);
        out[from..to].fill(to_u8(vertical));
        for i in (0..from).chain(to..out.len()) {
            let x = (x0 + i as i32) as f32;
            out[i] = to_u8(vertical * overlap(x, self.x0, self.x1));
        }
        Row::Partial
    }

    fn full_span(&self, y: i32) -> Option<(i32, i32)> {
        let (l, r) = self.inner_columns();
        (overlap(y as f32, self.y0, self.y1) >= 1.0 && l < r).then_some((l, r))
    }
}

/// An axis-aligned box with elliptical corners: top-left, top-right, bottom-right, bottom-left.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RRectCov {
    pub rect: RectCov,
    pub radii: [[f32; 2]; 4],
}

impl RRectCov {
    pub fn new(rect: RectCov, radii: [[f32; 2]; 4]) -> Self {
        let radii = radii.map(|[rx, ry]| {
            if rx > 0.0 && ry > 0.0 {
                [rx, ry]
            } else {
                [0.0, 0.0]
            }
        });
        Self { rect, radii }
    }

    pub fn is_rect(&self) -> bool {
        self.radii.iter().all(|[rx, _]| *rx == 0.0)
    }

    /// Rows reached by the top and by the bottom corners.
    fn corner_rows(&self) -> (f32, f32) {
        let r = &self.radii;
        (
            self.rect.y0 + r[0][1].max(r[1][1]),
            self.rect.y1 - r[2][1].max(r[3][1]),
        )
    }

    /// The columns of row `y` every pixel of which is fully inside, when the row has any.
    pub fn full_span(&self, y: i32) -> Option<(i32, i32)> {
        let yf = y as f32;
        if yf < self.rect.y0 || yf + 1.0 > self.rect.y1 {
            return None;
        }
        let r = &self.radii;
        // The corner insets at the row's nearer edge bound the inside columns conservatively.
        let inset = |top: usize, bottom: usize| -> f32 {
            let mut inset = 0.0f32;
            for (corner, is_top) in [(top, true), (bottom, false)] {
                let [rx, ry] = r[corner];
                if rx == 0.0 {
                    continue;
                }
                let dy = if is_top {
                    (self.rect.y0 + ry) - yf
                } else {
                    (yf + 1.0) - (self.rect.y1 - ry)
                };
                if dy > 0.0 {
                    let t = (dy / ry).min(1.0);
                    let reach = rx * (1.0 - (1.0 - t * t).max(0.0).sqrt());
                    inset = inset.max(reach);
                }
            }
            inset
        };
        let left = (self.rect.x0 + inset(0, 3)).ceil() as i32;
        let right = (self.rect.x1 - inset(1, 2)).floor() as i32;
        (left < right).then_some((left, right))
    }

    /// Coverage of pixel `(x, y)` from the corner it falls in, if any.
    #[inline(always)]
    fn corner(&self, x: f32, y: f32) -> f32 {
        let (cx, cy) = (x + 0.5, y + 0.5);
        let rect = &self.rect;
        for (index, [rx, ry]) in self.radii.iter().copied().enumerate() {
            if rx == 0.0 {
                continue;
            }
            let right = index == 1 || index == 2;
            let bottom = index >= 2;
            let ox = if right { rect.x1 - rx } else { rect.x0 + rx };
            let oy = if bottom { rect.y1 - ry } else { rect.y0 + ry };
            let inside_x = if right { cx > ox } else { cx < ox };
            let inside_y = if bottom { cy > oy } else { cy < oy };
            if inside_x && inside_y {
                return ellipse_coverage(cx - ox, cy - oy, rx, ry);
            }
        }
        1.0
    }
}

/// Coverage of a pixel centred `(dx, dy)` from an ellipse's centre, by the distance to its
/// edge along the gradient.
#[inline(always)]
pub(crate) fn ellipse_coverage(dx: f32, dy: f32, rx: f32, ry: f32) -> f32 {
    if (rx - ry).abs() < 1e-3 {
        #[cfg(all(test, feature = "gpu"))]
        if super::exact::held() {
            return super::exact::circle_coverage(dx, dy, rx);
        }
        return (rx - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
    }
    let (nx, ny) = (dx / rx, dy / ry);
    let f = nx * nx + ny * ny - 1.0;
    let (gx, gy) = (nx / rx, ny / ry);
    let gradient = 2.0 * (gx * gx + gy * gy).sqrt();
    if gradient <= 1e-6 {
        return if f <= 0.0 { 1.0 } else { 0.0 };
    }
    (0.5 - f / gradient).clamp(0.0, 1.0)
}

impl Coverage for RRectCov {
    fn bounds(&self) -> IRect {
        self.rect.bounds()
    }

    fn full_span(&self, y: i32) -> Option<(i32, i32)> {
        RRectCov::full_span(self, y)
    }

    fn row(&self, y: i32, x0: i32, x1: i32, out: &mut [u8]) -> Row {
        if self.is_rect() {
            return self.rect.row(y, x0, x1, out);
        }
        let vertical = overlap(y as f32, self.rect.y0, self.rect.y1);
        if vertical <= 0.0 {
            return Row::Empty;
        }
        let (top, bottom) = self.corner_rows();
        let yf = y as f32;
        let in_corner_rows = yf < top || yf + 1.0 > bottom;
        if !in_corner_rows {
            return self.rect.row(y, x0, x1, out);
        }
        if let Some((l, r)) = self.full_span(y)
            && x0 >= l
            && x1 <= r
        {
            return Row::Full;
        }
        let columns = self.arc_columns(yf);
        let pixel = |xi: i32| {
            let x = xi as f32;
            let edge = vertical * overlap(x, self.rect.x0, self.rect.x1);
            if edge <= 0.0 {
                0
            } else {
                let corner = match columns {
                    Some([outside, _, _, beyond]) if xi <= outside || xi >= beyond => 0.0,
                    Some([_, from, to, _]) if from <= xi && xi <= to => 1.0,
                    _ => self.corner(x, yf),
                };
                to_u8(edge * corner)
            }
        };
        // Past the arcs a row is 0 and between them `vertical`: only the columns near an arc
        // are evaluated. The middle starts a pixel past an arc, so wholly inside the edges.
        if let Some([outside, from, to, beyond]) = columns
            && from > i32::MIN
        {
            let len = out.len() as i64;
            let at = |x: i32| (i64::from(x) - i64::from(x0)).clamp(0, len) as usize;
            let (out_end, mid, mid_end, beyond) =
                (at(outside + 1), at(from), at(to + 1), at(beyond));
            out[..out_end].fill(0);
            for k in (out_end..mid).chain(mid_end.max(mid)..beyond) {
                out[k] = pixel(x0 + k as i32);
            }
            if mid < mid_end {
                out[mid..mid_end].fill(to_u8(vertical));
            }
            out[beyond.max(mid_end)..].fill(0);
            return Row::Partial;
        }
        for (i, c) in out.iter_mut().enumerate() {
            *c = pixel(x0 + i as i32);
        }
        Row::Partial
    }
}

impl RRectCov {
    /// For four equal round corners that do not meet, the columns of row `y` that
    /// [`Self::corner`] gives 0 (up to the first, from the last on) and 1 (the middle two and
    /// between), each a pixel short of the arcs: only the columns near an arc evaluate it.
    fn arc_columns(&self, y: f32) -> Option<[i32; 4]> {
        let [rx, ry] = self.radii[0];
        let rect = &self.rect;
        if rx != ry
            || self.radii.iter().any(|&r| r != [rx, ry])
            || 2.0 * rx > rect.x1 - rect.x0
            || 2.0 * rx > rect.y1 - rect.y0
        {
            return None;
        }
        let r = f64::from(rx);
        let cy = f64::from(y) + 0.5;
        let (top, bottom) = (f64::from(rect.y0) + r, f64::from(rect.y1) - r);
        let dy = if cy < top {
            top - cy
        } else if cy > bottom {
            cy - bottom
        } else {
            return Some([i32::MIN, i32::MIN, i32::MAX, i32::MAX]);
        };
        // Half-widths of the row's chords of the circles a centre is wholly in or out past.
        let chord = |radius: f64| (radius * radius - dy * dy).max(0.0).sqrt();
        let (out, full) = (chord(r + 0.5), chord(r - 0.5));
        let (left, right) = (f64::from(rect.x0) + r, f64::from(rect.x1) - r);
        Some([
            (left - out - 0.5).floor() as i32 - 1,
            (left - full - 0.5).ceil() as i32 + 1,
            (right + full - 0.5).floor() as i32 - 1,
            (right + out - 0.5).ceil() as i32 + 1,
        ])
    }
}

/// `shape` with `hole` cut out, for shapes of any kind.
pub(crate) struct Minus<'a> {
    pub shape: &'a dyn Coverage,
    pub hole: Option<&'a dyn Coverage>,
    buffer: std::cell::RefCell<Vec<u8>>,
}

impl<'a> Minus<'a> {
    pub fn new(shape: &'a dyn Coverage, hole: Option<&'a dyn Coverage>) -> Self {
        Self {
            shape,
            hole,
            buffer: Default::default(),
        }
    }
}

impl Coverage for Minus<'_> {
    fn bounds(&self) -> IRect {
        self.shape.bounds()
    }

    fn row(&self, y: i32, x0: i32, x1: i32, out: &mut [u8]) -> Row {
        let shaped = self.shape.row(y, x0, x1, out);
        let Some(hole) = self.hole else {
            return shaped;
        };
        if shaped == Row::Empty {
            return Row::Empty;
        }
        if shaped == Row::Full {
            out.fill(255);
        }
        let mut buffer = self.buffer.borrow_mut();
        buffer.clear();
        buffer.resize(out.len(), 0);
        match hole.row(y, x0, x1, &mut buffer) {
            Row::Empty => {}
            Row::Full => return Row::Empty,
            Row::Partial => {
                for (c, h) in out.iter_mut().zip(buffer.iter()) {
                    *c = super::canvas::div255(u32::from(*c) * u32::from(255 - *h)) as u8;
                }
            }
        }
        Row::Partial
    }

    fn spans(&self, y: i32, x0: i32, x1: i32, out: &mut Vec<(i32, i32)>) {
        match self.hole.and_then(|hole| hole.full_span(y)) {
            Some((l, r)) if l < r => {
                if x0 < l.min(x1) {
                    out.push((x0, l.min(x1)));
                }
                if r.max(x0) < x1 {
                    out.push((r.max(x0), x1));
                }
            }
            _ => out.push((x0, x1)),
        }
    }
}

/// An 8-bit coverage mask over device pixels `x..x + w`, `y..y + h`.
#[derive(Clone, Debug, Default)]
pub(crate) struct Mask {
    pub x: i32,
    pub y: i32,
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}

impl Mask {
    pub fn bytes(&self) -> usize {
        self.data.len()
    }

    pub fn moved(&self, dx: i32, dy: i32) -> PlacedMask<'_> {
        PlacedMask { mask: self, dx, dy }
    }
}

/// A mask drawn `dx, dy` from where it was made: a cached glyph at its origin.
pub(crate) struct PlacedMask<'a> {
    pub mask: &'a Mask,
    pub dx: i32,
    pub dy: i32,
}

impl Coverage for PlacedMask<'_> {
    fn bounds(&self) -> IRect {
        let m = self.mask;
        let x = m.x + self.dx;
        let y = m.y + self.dy;
        IRect::new(x, y, x + m.w as i32, y + m.h as i32)
    }

    fn row(&self, y: i32, x0: i32, _x1: i32, out: &mut [u8]) -> Row {
        let m = self.mask;
        let (mx, my) = (m.x + self.dx, m.y + self.dy);
        let row = y - my;
        if row < 0 || row as usize >= m.h {
            return Row::Empty;
        }
        let line = &m.data[row as usize * m.w..][..m.w];
        // The columns of `out` the mask has, and where they start in its row.
        let len = out.len() as i32;
        let (from, to) = (
            (mx - x0).clamp(0, len),
            (mx + m.w as i32 - x0).clamp(0, len),
        );
        let (from, to) = (from as usize, to.max(from) as usize);
        out[..from].fill(0);
        if from < to {
            let start = (x0 + from as i32 - mx) as usize;
            out[from..to].copy_from_slice(&line[start..start + to - from]);
        }
        out[to..].fill(0);
        Row::Partial
    }
}

impl Coverage for Mask {
    fn bounds(&self) -> IRect {
        self.moved(0, 0).bounds()
    }
    fn row(&self, y: i32, x0: i32, x1: i32, out: &mut [u8]) -> Row {
        self.moved(0, 0).row(y, x0, x1, out)
    }
}

impl Coverage for Arc<Mask> {
    fn bounds(&self) -> IRect {
        self.as_ref().bounds()
    }
    fn row(&self, y: i32, x0: i32, x1: i32, out: &mut [u8]) -> Row {
        self.as_ref().row(y, x0, x1, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coverage(shape: &dyn Coverage, y: i32, x0: i32, x1: i32) -> Vec<u8> {
        let mut out = vec![0; (x1 - x0) as usize];
        match shape.row(y, x0, x1, &mut out) {
            Row::Empty => vec![0; out.len()],
            Row::Full => vec![255; out.len()],
            Row::Partial => out,
        }
    }

    #[test]
    fn rectangles_cover_their_fractional_edges() {
        let rect = RectCov::new(1.5, 0.0, 4.0, 2.0);
        assert_eq!(coverage(&rect, 0, 0, 5), [0, 128, 255, 255, 0]);
        assert_eq!(coverage(&rect, 0, 2, 4), [255, 255]);
        assert_eq!(coverage(&rect, 2, 0, 5), [0; 5]);
        let half = RectCov::new(0.0, 0.5, 2.0, 1.0);
        assert_eq!(coverage(&half, 0, 0, 2), [128, 128]);
        // No whole column inside, and a span wholly to one side.
        let thin = RectCov::new(1.25, 0.0, 1.75, 1.0);
        assert_eq!(coverage(&thin, 0, 0, 3), [0, 128, 0]);
        assert_eq!(coverage(&rect, 0, 6, 8), [0, 0]);
        assert_eq!(coverage(&rect, 0, -3, -1), [0, 0]);
    }

    #[test]
    fn rounded_corners_fade_and_the_middle_rows_stay_rectangular() {
        let shape = RRectCov::new(RectCov::new(0.0, 0.0, 20.0, 20.0), [[8.0; 2]; 4]);
        let top = coverage(&shape, 0, 0, 20);
        assert_eq!(top[0], 0);
        assert_eq!(top[10], 255);
        assert_eq!(top, top.iter().rev().copied().collect::<Vec<_>>());
        assert_eq!(coverage(&shape, 10, 0, 20), [255; 20]);
        let bottom = coverage(&shape, 19, 0, 20);
        assert_eq!(top, bottom);
        assert!(shape.full_span(0).is_none_or(|(l, r)| l >= 2 && r <= 18));
        assert_eq!(shape.full_span(10), Some((0, 20)));
    }

    #[test]
    fn a_round_corner_row_matches_each_pixel_evaluated_alone() {
        for radius in [0.6, 1.0, 3.3, 8.0, 21.75, 44.0, 55.25] {
            for (x0, y0) in [(0.0, 0.0), (3.4, 1.7), (12.5, 7.25)] {
                for extra in [0.0, 0.3, 17.6] {
                    let (x1, y1) = (x0 + 2.0 * radius + extra, y0 + 2.0 * radius + extra * 0.5);
                    let shape = RRectCov::new(RectCov::new(x0, y0, x1, y1), [[radius; 2]; 4]);
                    let (from, to) = (x0.floor() as i32 - 2, x1.ceil() as i32 + 2);
                    for y in y0.floor() as i32 - 1..y1.ceil() as i32 + 1 {
                        let row = coverage(&shape, y, from, to);
                        let vertical = overlap(y as f32, y0, y1);
                        let alone: Vec<u8> = (from..to)
                            .map(|x| {
                                let x = x as f32;
                                let edge = vertical * overlap(x, x0, x1);
                                if edge <= 0.0 {
                                    0
                                } else {
                                    to_u8(edge * shape.corner(x, y as f32))
                                }
                            })
                            .collect();
                        assert_eq!(row, alone, "r{radius} at ({x0}, {y0}) +{extra}, row {y}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_ring_leaves_its_hole_out_of_its_spans() {
        let outer = RRectCov::new(RectCov::new(0.0, 0.0, 10.0, 10.0), [[0.0; 2]; 4]);
        let inner = RRectCov::new(RectCov::new(2.0, 2.0, 8.0, 8.0), [[0.0; 2]; 4]);
        let ring = Minus::new(&outer, Some(&inner));
        let mut spans = Vec::new();
        ring.spans(5, 0, 10, &mut spans);
        assert_eq!(spans, [(0, 2), (8, 10)]);
        assert_eq!(
            coverage(&ring, 5, 0, 10),
            [255, 255, 0, 0, 0, 0, 0, 0, 255, 255]
        );
        assert_eq!(coverage(&ring, 0, 0, 10), [255; 10]);
    }
}
