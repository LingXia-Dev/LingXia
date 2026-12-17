//! What a path is made of, and what its stroke takes: usvg strokes every path, without its dashes,
//! to measure it. A curve is cut until it is right to a quarter of a pixel, so a long or wide one
//! takes many cuts, and one past [`ENDLESS`] up to a second and 80 MB.
use super::{CURVE, LINE, curves};
use std::str::FromStr;
use usvg::tiny_skia_path::{self, Point};

/// The pixels past which `f32` cannot tell a quarter of one, and the cuts go on until it cannot
/// tell the cuts.
const ENDLESS: f64 = 2e6;

/// How far an element is drawn from what its numbers say, at most.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub scale: f64,
    pub moved: f64,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            scale: 1.0,
            moved: 0.0,
        }
    }
}

impl Place {
    pub fn of(transform: &str) -> Self {
        let Ok(at) = svgtypes::Transform::from_str(transform) else {
            return Self::default();
        };
        Self::matrix([at.a, at.b, at.c, at.d, at.e, at.f])
    }

    pub fn at(at: tiny_skia_path::Transform) -> Self {
        Self::matrix([at.sx, at.ky, at.kx, at.sy, at.tx, at.ty].map(f64::from))
    }

    fn matrix([a, b, c, d, e, f]: [f64; 6]) -> Self {
        // The most it stretches any direction.
        let scale = ((a + d).hypot(b - c) + (a - d).hypot(b + c)) / 2.0;
        Self {
            scale,
            moved: e.hypot(f),
        }
    }

    pub fn then(self, inner: Self) -> Self {
        Self {
            // Finite, so that nothing below becomes "not a number".
            scale: (self.scale * inner.scale).min(1e30),
            moved: (self.moved + self.scale * inner.moved).min(1e30),
        }
    }
}

/// The lines and curves of a shape, in its own units.
#[derive(Clone, Copy, Default)]
pub(super) struct Outline {
    lines: u64,
    curves: u64,
    /// Of all curves together, and of the longest: at most.
    length: f64,
    longest: f64,
    /// The greatest coordinate.
    pub far: f64,
}

impl Outline {
    /// The path, the points a marker may stand on, and what usvg takes to read it.
    pub fn path(path: &str) -> (Self, usize, u64) {
        use svgtypes::PathSegment as S;
        let (mut outline, mut points, mut cost) = (Self::default(), 0, 0);
        let (mut start, mut at, mut control) = ((0.0, 0.0), (0.0, 0.0), (0.0, 0.0));
        let distance = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1);
        for segment in svgtypes::PathParser::from(path).map_while(Result::ok) {
            points += 1;
            let from = if segment.is_abs() { (0.0, 0.0) } else { at };
            let to = |x: f64, y: f64| (from.0 + x, from.1 + y);
            // A smooth curve leaves in the direction the one before arrived in.
            let smooth = (2.0 * at.0 - control.0, 2.0 * at.1 - control.1);
            let (first, second, end) = match segment {
                S::CurveTo {
                    x1,
                    y1,
                    x2,
                    y2,
                    x,
                    y,
                    ..
                } => (to(x1, y1), to(x2, y2), to(x, y)),
                S::SmoothCurveTo { x2, y2, x, y, .. } => (smooth, to(x2, y2), to(x, y)),
                S::Quadratic { x1, y1, x, y, .. } => (to(x1, y1), to(x1, y1), to(x, y)),
                S::SmoothQuadratic { x, y, .. } => (smooth, smooth, to(x, y)),
                S::EllipticalArc {
                    rx,
                    ry,
                    large_arc,
                    x,
                    y,
                    ..
                } => {
                    let end = to(x, y);
                    // Radii too short for the arc grow until they span it.
                    let chord = distance(at, end);
                    let (least, most) = (rx.abs().min(ry.abs()), rx.abs().max(ry.abs()));
                    let radius = most.max(chord);
                    let cuts = curves(radius);
                    points += cuts as usize;
                    // svgtypes takes the curves off the front of a list, one by one.
                    cost += CURVE * cuts + 3 * cuts.saturating_mul(cuts);
                    let small = !large_arc && most <= 2.0 * least;
                    let length = if small { 3.2 * chord } else { 7.0 * radius };
                    outline.curve(cuts, length);
                    outline.reach(end);
                    (at, control) = (end, end);
                    continue;
                }
                S::MoveTo { x, y, .. } | S::LineTo { x, y, .. } => {
                    let end = to(x, y);
                    if matches!(segment, S::MoveTo { .. }) {
                        start = end;
                    }
                    (at, at, end)
                }
                S::HorizontalLineTo { x, .. } => (at, at, (from.0 + x, at.1)),
                S::VerticalLineTo { y, .. } => (at, at, (at.0, from.1 + y)),
                S::ClosePath { .. } => (at, at, start),
            };
            if first == at && second == at {
                outline.lines += 1;
                cost += LINE;
                control = end;
            } else {
                let length = distance(at, first) + distance(first, second) + distance(second, end);
                outline.curve(1, length);
                cost += CURVE;
                control = second;
            }
            outline.reach(end);
            at = end;
        }
        (outline, points, cost)
    }

    /// A path usvg has read.
    pub fn read(path: &tiny_skia_path::Path) -> Self {
        use tiny_skia_path::PathSegment as S;
        let (mut outline, mut at) = (Self::default(), Point::zero());
        for segment in path.segments() {
            let points = match segment {
                S::MoveTo(end) | S::LineTo(end) => [at, at, end],
                S::QuadTo(control, end) => [control, control, end],
                S::CubicTo(first, second, end) => [first, second, end],
                S::Close => [at; 3],
            };
            if matches!(segment, S::QuadTo(..) | S::CubicTo(..)) {
                let from = [at, points[0], points[1]];
                let length = from.iter().zip(points).map(|(a, b)| a.distance(b));
                outline.curve(1, f64::from(length.sum::<f32>()));
            } else {
                outline.lines += 1;
            }
            at = points[2];
            outline.reach((at.x.into(), at.y.into()));
        }
        outline
    }

    pub fn polygon(points: &str) -> (Self, usize, u64) {
        let mut outline = Self::default();
        for point in svgtypes::PointsParser::from(points) {
            outline.lines += 1;
            outline.reach(point);
        }
        let cost = LINE * outline.lines;
        (outline, outline.lines as usize, cost)
    }

    /// This one with a circle of `radius`, or with round corners.
    pub fn with_circle(mut self, radius: f64) -> Self {
        if radius > 0.0 {
            self.curve(4 * curves(radius), 7.0 * radius);
        } else {
            self.lines += 4;
        }
        self
    }

    pub fn is_empty(&self) -> bool {
        self.lines + self.curves == 0
    }

    fn curve(&mut self, cuts: u64, length: f64) {
        self.curves += cuts;
        self.length += length;
        self.longest = self.longest.max(length);
    }

    fn reach(&mut self, point: (f64, f64)) {
        self.far = self.far.max(point.0.abs()).max(point.1.abs());
    }

    /// What stroking it takes, and the bytes of the stroke, which is gone before the next.
    pub fn stroke(&self, place: Place, width: f64) -> (u64, u64) {
        // usvg strokes a path as it is spelled out too.
        let scale = place.scale.max(1.0);
        let (length, width) = (self.length * scale, width * scale);
        let (lines, curves) = (self.lines as f64, self.curves as f64);
        // Round joins and caps get no more cuts beyond this, measured up to a width of 1e18.
        let round = width.min(1000.0);
        let long = self.longest * scale > ENDLESS;
        let long = length * if long { 1.0 } else { 0.2 };
        let mut each = 0.0;
        if width > ENDLESS {
            each += width.min(1e8);
        }
        if self.far * scale + place.moved > ENDLESS / 2.0 {
            each += 15_000.0;
        }
        let cost = lines * (20.0 + round / 10.0) + curves * (300.0 + width / 50.0 + each);
        let bytes = lines * (300.0 + 2.0 * round) + curves * (1000.0 + 10.0 * round + each);
        ((cost + long) as u64, (bytes + long) as u64)
    }
}
