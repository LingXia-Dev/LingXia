//! Blurred rounded-rectangle coverage, evaluated in closed form.
use super::canvas::IRect;
use super::coverage::{Coverage, Row};
use kurbo::{Affine, Point};

/// A seven-term approximation of `erf`.
#[inline(always)]
fn erf7(x: f32) -> f32 {
    let x = x.clamp(-10.0, 10.0) * std::f32::consts::FRAC_2_SQRT_PI;
    let xx = x * x;
    let x = x + (0.24295 + (0.03395 + 0.0104 * xx) * xx) * (x * xx);
    x / (1.0 + x * x).sqrt()
}

/// Steps of a shadow's corner-norm table: within about 1e-4 of the power it replaces.
const NORM_STEPS: usize = 64;

/// A rounded rectangle blurred by a Gaussian, in its own space.
pub(crate) struct BlurredBox {
    origin: [f32; 2],
    width: f32,
    height: f32,
    min_edge: f32,
    r1: f32,
    /// `(1 + t^e)^(1/e)` at `t = i / NORM_STEPS`: the corner's norm without a power per pixel.
    norm: [f32; NORM_STEPS + 1],
    inv: f32,
    scale: f32,
    w: f32,
    h: f32,
}

impl BlurredBox {
    /// `[x0, y0, x1, y1]` with corner `radius`, blurred by standard deviation `sigma`.
    pub fn new(rect: [f32; 4], radius: f32, sigma: f32) -> Self {
        let [x0, y0, x1, y1] = rect;
        let (width, height) = (x1 - x0, y1 - y0);
        let radius = radius.min(0.5 * width.min(height)).max(0.0);
        let sigma = sigma.max(1e-6);
        let min_edge = width.min(height);
        let rmax = 0.5 * min_edge;
        let r0 = radius.hypot(1.15 * sigma).min(rmax);
        let r1 = radius.hypot(2.0 * sigma).min(rmax);
        let exponent = 2.0 * r1 / r0.max(1e-6);
        let norm = std::array::from_fn(|i| {
            let t = i as f32 / NORM_STEPS as f32;
            (1.0 + t.powf(exponent)).powf(1.0 / exponent)
        });
        let inv = 1.0 / sigma;
        let delta = 1.25
            * sigma
            * ((-(0.5 * inv * width).powi(2)).exp() - (-(0.5 * inv * height).powi(2)).exp());
        let w = width + delta.min(0.0);
        let h = height - delta.max(0.0);
        let scale = 0.5 * erf7(inv * 0.5 * (w.max(h) - 0.5 * radius));
        Self {
            origin: [x0, y0],
            width,
            height,
            min_edge,
            r1,
            norm,
            inv,
            scale,
            w,
            h,
        }
    }

    /// Coverage at `p` in the box's space.
    #[cfg(test)]
    pub fn at(&self, p: [f32; 2]) -> f32 {
        self.of_distance(self.distance(p))
    }

    /// Coverage at a distance `d` past the box's edge.
    #[inline(always)]
    fn of_distance(&self, d: f32) -> f32 {
        (self.scale * (erf7(self.inv * (self.min_edge + d)) - erf7(self.inv * d))).clamp(0.0, 1.0)
    }

    /// How far `p` lies past the rounded edge, negative inside.
    #[inline(always)]
    fn distance(&self, p: [f32; 2]) -> f32 {
        let x = p[0] - self.origin[0] - 0.5 * self.width;
        let y = p[1] - self.origin[1] - 0.5 * self.height;
        let y0 = self.r1 - (self.h * 0.5 - y.abs());
        let x0 = self.r1 - (self.w * 0.5 - x.abs());
        let (x1, y1) = (x0.max(0.0), y0.max(0.0));
        // Beside a straight edge one term is zero and the norm is the other.
        let d_pos = if x1 == 0.0 || y1 == 0.0 {
            x1 + y1
        } else {
            // `(x^e + y^e)^(1/e)` is the larger times the table at their ratio.
            let (large, small) = if x1 > y1 { (x1, y1) } else { (y1, x1) };
            let t = small / large * NORM_STEPS as f32;
            let i = (t as usize).min(NORM_STEPS - 1);
            let (a, b) = (self.norm[i], self.norm[i + 1]);
            large * (a + (b - a) * (t - i as f32))
        };
        let d_neg = x0.max(y0).min(0.0);
        d_pos + d_neg - self.r1
    }
}

impl BlurredBox {
    /// The x range of the row at `y` (box space, inclusive) where [`Self::at`] does not
    /// depend on x; `None` when there is none.
    fn flat_span(&self, y: f32) -> Option<(f32, f32)> {
        let y = y - self.origin[1] - 0.5 * self.height;
        let y0 = self.r1 - (self.h * 0.5 - y.abs());
        // `x0 <= min(y0, 0)` leaves `d` to `y0` alone.
        let reach = self.w * 0.5 - self.r1 + y0.min(0.0);
        // A margin keeps rounding at the ends from stepping out of the span.
        let reach = reach - 1e-3 * (1.0 + reach.abs());
        (reach >= 0.0).then(|| {
            let centre = self.origin[0] + 0.5 * self.width;
            (centre - reach, centre + reach)
        })
    }
}

/// A blurred box drawn under a transform.
pub(crate) struct ShadowCov {
    shared: std::sync::Arc<Shared>,
    /// Device pixels to the box's space.
    inverse: Affine,
    bounds: IRect,
}

/// What a shadow's coverage needs that its box, transform and bounds alone decide: made by
/// the first band that draws it, read by every other band and by later frames.
struct Shared {
    shape: BlurredBox,
    levels: std::sync::OnceLock<std::sync::Arc<Levels>>,
    /// Upright, the levels across the box's middle row, from `bounds.x0`: between the
    /// corners, a pixel beside the flat middle has its column's level whatever its row.
    profile: std::sync::OnceLock<Vec<u8>>,
    /// Upright, the rows above and below the band between the corners, across the bounds,
    /// held by [`CORNERS`]: gone once evicted, and then each frame works them out again.
    corners: std::sync::OnceLock<std::sync::Weak<CornerRows>>,
}

/// An upright shadow's rows through its corners, each worked out by the first band that
/// draws it; `None` for a row of the band between them.
struct CornerRows {
    rows: Vec<Option<std::sync::OnceLock<Box<[u8]>>>>,
}

/// Bytes of corner rows kept at once, the oldest shadow's first out: a page's corners at
/// 1080p, where a large card's are about 0.4 MB.
const CORNER_BYTES: usize = 4 << 20;

static CORNERS: std::sync::Mutex<std::collections::VecDeque<(usize, std::sync::Arc<CornerRows>)>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());

/// The box, corner radius and deviation, the inverse transform and the bounds, by bits.
type SharedKey = ([u32; 6], [u64; 6], [i32; 4]);

/// Shadows kept at once: a page's worth, each with a row of levels.
const SHARED_KEPT: usize = 256;

static SHARED: std::sync::Mutex<
    Option<std::collections::HashMap<SharedKey, std::sync::Arc<Shared>>>,
> = std::sync::Mutex::new(None);

/// A shadow's 8-bit level sampled along the distance from its edge, where the level only
/// falls as the distance grows: between two samples of one level, every distance has it.
/// Kept by the shape's terms, so every band and later frames share it.
struct Levels {
    /// `min_edge`, `inv` and `scale`, by bits: all the level depends on.
    key: [u32; 3],
    /// The first sample's distance: the peak, or a few deviations in when that is further.
    from: f32,
    step: f32,
    table: Vec<u8>,
}

/// Samples per standard deviation, fine enough that most neighbours share a level, and
/// deviations covered each side of the edge.
const LEVEL_STEPS: f32 = 512.0;
const LEVEL_REACH: f32 = 6.0;
/// Tables kept at once; each is a few kilobytes.
const LEVELS_KEPT: usize = 8;

static LEVELS: std::sync::Mutex<Vec<std::sync::Arc<Levels>>> = std::sync::Mutex::new(Vec::new());

/// Memory pressure: every table goes.
pub(crate) fn release() {
    LEVELS.lock().unwrap_or_else(|p| p.into_inner()).clear();
    *SHARED.lock().unwrap_or_else(|p| p.into_inner()) = None;
    CORNERS.lock().unwrap_or_else(|p| p.into_inner()).clear();
}

impl Levels {
    fn of(shape: &BlurredBox) -> std::sync::Arc<Self> {
        let key = [shape.min_edge, shape.inv, shape.scale].map(f32::to_bits);
        let mut kept = LEVELS.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(levels) = kept.iter().find(|levels| levels.key == key) {
            return levels.clone();
        }
        let sigma = 1.0 / shape.inv;
        // The level rises up to `-min_edge / 2` and falls after it.
        let from = (-0.5 * shape.min_edge).max(-LEVEL_REACH * sigma);
        let step = sigma / LEVEL_STEPS;
        let count = (2.0 * LEVEL_REACH * LEVEL_STEPS) as usize + 2;
        let table = (0..count)
            .map(|i| to_level(shape.of_distance(from + i as f32 * step)))
            .collect();
        let levels = std::sync::Arc::new(Self {
            key,
            from,
            step,
            table,
        });
        if kept.len() >= LEVELS_KEPT {
            kept.remove(0);
        }
        kept.push(levels.clone());
        levels
    }
}

fn to_level(coverage: f32) -> u8 {
    (coverage * 255.0 + 0.5) as u8
}

impl ShadowCov {
    /// `[x0, y0, x1, y1]` with corner `radius` blurred by `sigma`, drawn through `inverse`
    /// over `bounds`.
    pub fn new(rect: [f32; 4], radius: f32, sigma: f32, inverse: Affine, bounds: IRect) -> Self {
        let key = (
            [rect[0], rect[1], rect[2], rect[3], radius, sigma].map(f32::to_bits),
            inverse.as_coeffs().map(f64::to_bits),
            [bounds.x0, bounds.y0, bounds.x1, bounds.y1],
        );
        let shared = {
            let mut kept = SHARED.lock().unwrap_or_else(|p| p.into_inner());
            let kept = kept.get_or_insert_with(Default::default);
            if kept.len() >= SHARED_KEPT && !kept.contains_key(&key) {
                kept.clear();
            }
            kept.entry(key)
                .or_insert_with(|| {
                    std::sync::Arc::new(Shared {
                        shape: BlurredBox::new(rect, radius, sigma),
                        levels: Default::default(),
                        profile: Default::default(),
                        corners: Default::default(),
                    })
                })
                .clone()
        };
        Self {
            shared,
            inverse,
            bounds,
        }
    }

    fn shape(&self) -> &BlurredBox {
        &self.shared.shape
    }

    /// The level at `p` in the box's space.
    fn level(&self, p: [f32; 2]) -> u8 {
        let shape = self.shape();
        let d = shape.distance(p);
        let levels = self.shared.levels.get_or_init(|| Levels::of(shape));
        let table = &levels.table;
        let i = ((d - levels.from) / levels.step).floor();
        let known = if i < 0.0 {
            // Past the first sample toward the peak the level is no lower: full stays full.
            (d >= -0.5 * shape.min_edge && table[0] == 255).then_some(255)
        } else if i as usize + 1 >= table.len() {
            (table[table.len() - 1] == 0).then_some(0)
        } else {
            let i = i as usize;
            let (near, far) = (
                levels.from + i as f32 * levels.step,
                levels.from + (i + 1) as f32 * levels.step,
            );
            (near <= d && d <= far && table[i] == table[i + 1]).then_some(table[i])
        };
        known.unwrap_or_else(|| to_level(shape.of_distance(d)))
    }

    fn profile(&self) -> &[u8] {
        self.shared.profile.get_or_init(|| {
            let [a, _, _, _, e, _] = self.inverse.as_coeffs();
            let middle = self.shape().origin[1] + 0.5 * self.shape().height;
            (self.bounds.x0..self.bounds.x1)
                .map(|x| {
                    let bx = (a * (f64::from(x) + 0.5) + e) as f32;
                    self.level([bx, middle])
                })
                .collect()
        })
    }
}

impl BlurredBox {
    /// How far inside its straight edges, less the corner reach, a box-space coordinate is:
    /// `x0`/`y0` of [`Self::at`].
    #[inline(always)]
    fn reach_x(&self, x: f32) -> f32 {
        self.r1 - (self.w * 0.5 - (x - self.origin[0] - 0.5 * self.width).abs())
    }

    #[inline(always)]
    fn reach_y(&self, y: f32) -> f32 {
        self.r1 - (self.h * 0.5 - (y - self.origin[1] - 0.5 * self.height).abs())
    }
}

impl ShadowCov {
    /// Upright, the corner rows kept for this shadow, made when first asked; `None` when
    /// they were evicted or there are none.
    fn corners(&self) -> Option<std::sync::Arc<CornerRows>> {
        self.shared
            .corners
            .get_or_init(|| {
                let [a, b, c, d, _, f] = self.inverse.as_coeffs();
                if b != 0.0 || c != 0.0 || a <= 0.0 {
                    return std::sync::Weak::new();
                }
                let rows: Vec<_> = (self.bounds.y0..self.bounds.y1)
                    .map(|y| {
                        let by = (d * (f64::from(y) + 0.5) + f) as f32;
                        (self.shape().reach_y(by) > 0.0).then(std::sync::OnceLock::new)
                    })
                    .collect();
                let width = self.bounds.width();
                let bytes = rows.iter().flatten().count() * width;
                if bytes == 0 || bytes > CORNER_BYTES / 2 {
                    return std::sync::Weak::new();
                }
                let corners = std::sync::Arc::new(CornerRows { rows });
                let mut kept = CORNERS.lock().unwrap_or_else(|p| p.into_inner());
                let mut held: usize = kept.iter().map(|(bytes, _)| bytes).sum();
                while held + bytes > CORNER_BYTES {
                    let Some((gone, _)) = kept.pop_front() else {
                        break;
                    };
                    held -= gone;
                }
                kept.push_back((bytes, corners.clone()));
                std::sync::Arc::downgrade(&corners)
            })
            .upgrade()
    }
}

impl Coverage for ShadowCov {
    fn bounds(&self) -> IRect {
        self.bounds
    }

    fn row(&self, y: i32, x0: i32, x1: i32, out: &mut [u8]) -> Row {
        // A corner row is worked out pixel by pixel: once across the bounds, then read.
        if x0 >= self.bounds.x0
            && x1 <= self.bounds.x1
            && let Some(corners) = self.corners()
            && let Some(Some(row)) = usize::try_from(y - self.bounds.y0)
                .ok()
                .and_then(|i| corners.rows.get(i))
        {
            let row = row.get_or_init(|| {
                let mut row = vec![0; self.bounds.width()];
                self.evaluate(y, self.bounds.x0, &mut row);
                row.into_boxed_slice()
            });
            let from = (x0 - self.bounds.x0) as usize;
            out.copy_from_slice(&row[from..from + out.len()]);
            return Row::Partial;
        }
        self.evaluate(y, x0, out)
    }
}

impl ShadowCov {
    fn evaluate(&self, y: i32, x0: i32, out: &mut [u8]) -> Row {
        let [a, b, ..] = self.inverse.as_coeffs();
        let start = self.inverse * Point::new(f64::from(x0) + 0.5, f64::from(y) + 0.5);
        let level = |p: Point| self.level([p.x as f32, p.y as f32]);
        // Upright, the middle of a row is one level: compute it once.
        let flat = if b == 0.0 && a > 0.0 {
            self.shape().flat_span(start.y as f32).map(|(lo, hi)| {
                let first = ((f64::from(lo) - start.x) / a).ceil().max(0.0);
                let last = ((f64::from(hi) - start.x) / a).floor();
                (
                    first as usize,
                    (last + 1.0).max(first).min(out.len() as f64) as usize,
                )
            })
        } else {
            None
        };
        let (lo, hi) = flat
            .filter(|(lo, hi)| lo < hi)
            .unwrap_or((out.len(), out.len()));
        let [_, _, c, ..] = self.inverse.as_coeffs();
        let y0 = self.shape().reach_y(start.y as f32);
        // Between the corners a pixel not inside the flat middle reads its column's level.
        if b == 0.0 && c == 0.0 && a > 0.0 && y0 <= 0.0 && x0 >= self.bounds.x0 {
            let len = out.len();
            let profile = &self.profile()[(x0 - self.bounds.x0) as usize..][..len];
            // A pixel reads the profile where the row's edge is nearer than its top or bottom:
            // `reach_x` grows away from the centre, so those are all but one run around it,
            // which holds the flat span. Only that run's ends are evaluated.
            let bx = |k: usize| start.x + a * k as f64;
            let evaluated = |k: usize| self.shape().reach_x(bx(k) as f32) < y0;
            let (lo, hi) = if lo < hi {
                (lo, hi)
            } else {
                let centre = self.shape().origin[0] as f64 + 0.5 * self.shape().width as f64;
                let k = ((centre - start.x) / a - 0.5)
                    .round()
                    .clamp(0.0, len as f64 - 1.0) as usize;
                if len == 0 || !evaluated(k) {
                    (0, 0)
                } else {
                    (k, k)
                }
            };
            let mut first = lo;
            while first > 0 && evaluated(first - 1) {
                first -= 1;
            }
            let mut last = hi;
            while last < len && evaluated(last) {
                last += 1;
            }
            out[..first].copy_from_slice(&profile[..first]);
            for k in (first..lo).chain(hi..last) {
                out[k] = level(Point::new(bx(k), start.y));
            }
            if lo < hi {
                out[lo..hi].fill(level(Point::new(bx(lo), start.y)));
            }
            out[last..].copy_from_slice(&profile[last..]);
            return Row::Partial;
        }
        let mut p = start;
        for c in &mut out[..lo] {
            *c = level(p);
            p.x += a;
            p.y += b;
        }
        if lo < hi {
            out[lo..hi].fill(level(Point::new(start.x + a * lo as f64, start.y)));
            p.x = start.x + a * hi as f64;
        }
        for c in &mut out[hi..] {
            *c = level(p);
            p.x += a;
        }
        Row::Partial
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_drawing_one_shadow_share_its_setup() {
        let made =
            |bounds| ShadowCov::new([3.5, 4.0, 90.0, 61.25], 9.0, 6.5, Affine::IDENTITY, bounds);
        let bounds = IRect::new(-20, -20, 120, 90);
        let (a, b) = (made(bounds), made(bounds));
        assert!(std::sync::Arc::ptr_eq(&a.shared, &b.shared));
        // A row drawn through one fills the levels the other reads.
        let (mut first, mut second) = (vec![0u8; 140], vec![0u8; 140]);
        a.row(30, -20, 120, &mut first);
        b.row(30, -20, 120, &mut second);
        assert_eq!(first, second);
        let other = made(IRect::new(-20, -20, 121, 90));
        assert!(!std::sync::Arc::ptr_eq(&a.shared, &other.shared));
    }

    #[test]
    fn a_kept_corner_row_read_whole_or_in_pieces_matches_one_worked_out_alone() {
        let bounds = IRect::new(-40, -40, 300, 220);
        let cov = ShadowCov::new(
            [10.25, 12.5, 250.75, 180.0],
            18.0,
            11.0,
            Affine::translate((-3.0, 2.0)),
            bounds,
        );
        let corners = cov
            .corners()
            .expect("an upright shadow keeps its corner rows");
        let kept = corners.rows.iter().flatten().count();
        assert!(
            kept > 0 && kept < corners.rows.len(),
            "only the corner rows"
        );
        for y in bounds.y0..bounds.y1 {
            let mut alone = vec![0u8; bounds.width()];
            cov.evaluate(y, bounds.x0, &mut alone);
            for _ in 0..2 {
                let mut whole = vec![0u8; bounds.width()];
                cov.row(y, bounds.x0, bounds.x1, &mut whole);
                assert_eq!(whole, alone, "row {y}");
            }
            // Across the left corner, where neighbours differ.
            let mut piece = vec![0u8; 50];
            cov.row(y, -20, 30, &mut piece);
            assert_eq!(piece[..], alone[20..70], "row {y} from -20");
        }
    }

    #[test]
    fn a_corner_read_from_its_table_matches_the_powers() {
        for (radius, sigma) in [(0.0, 8.0), (16.0, 4.0), (24.0, 30.0), (40.0, 2.0)] {
            let shape = BlurredBox::new([10.0, 20.0, 210.0, 160.0], radius, sigma);
            let r0 = f32::from(radius).hypot(1.15 * sigma).min(70.0);
            let e = 2.0 * shape.r1 / r0.max(1e-6);
            let exact = |p: [f32; 2]| {
                let x = p[0] - shape.origin[0] - 0.5 * shape.width;
                let y = p[1] - shape.origin[1] - 0.5 * shape.height;
                let y0 = shape.r1 - (shape.h * 0.5 - y.abs());
                let x0 = shape.r1 - (shape.w * 0.5 - x.abs());
                let (x1, y1) = (x0.max(0.0), y0.max(0.0));
                let d_pos = (x1.powf(e) + y1.powf(e)).powf(1.0 / e);
                let d = d_pos + x0.max(y0).min(0.0) - shape.r1;
                (shape.scale * (erf7(shape.inv * (shape.min_edge + d)) - erf7(shape.inv * d)))
                    .clamp(0.0, 1.0)
            };
            for y in (-80..260).step_by(3) {
                for x in (-80..300).step_by(3) {
                    let p = [x as f32 + 0.5, y as f32 + 0.5];
                    let (got, want) = (shape.at(p), exact(p));
                    assert!(
                        (got - want).abs() < 0.5 / 255.0,
                        "radius {radius} sigma {sigma} at {p:?}: {got} against {want}"
                    );
                }
            }
        }
    }

    #[test]
    fn erf_matches_its_known_values() {
        for (x, expected) in [
            (0.0f32, 0.0f32),
            (0.5, 0.5205),
            (1.0, 0.8427),
            (2.0, 0.9953),
        ] {
            assert!((erf7(x) - expected).abs() < 2e-3, "{x}: {}", erf7(x));
            assert!((erf7(-x) + expected).abs() < 2e-3);
        }
    }

    #[test]
    fn a_row_drawn_with_its_flat_middle_matches_every_pixel_evaluated() {
        for (rect, radius, sigma) in [
            ([10.0, 20.0, 300.0, 120.0], 12.0, 8.0),
            ([0.0, 0.0, 40.0, 400.0], 20.0, 30.0),
            ([5.5, 3.25, 205.5, 63.25], 0.0, 2.0),
        ] {
            let shape = BlurredBox::new(rect, radius, sigma);
            for transform in [
                Affine::IDENTITY,
                Affine::translate((0.25, 0.0)) * Affine::scale(0.5),
            ] {
                let cov = ShadowCov::new(
                    rect,
                    radius,
                    sigma,
                    transform,
                    IRect::new(-100, -100, 800, 800),
                );
                let [a, b, ..] = transform.as_coeffs();
                for y in (-80..520).step_by(7) {
                    let mut out = vec![0u8; 700];
                    cov.row(y, -90, 610, &mut out);
                    for (i, &c) in out.iter().enumerate() {
                        let p = transform * Point::new(-90.0 + i as f64 + 0.5, f64::from(y) + 0.5);
                        let want = (shape.at([p.x as f32, p.y as f32]) * 255.0 + 0.5) as u8;
                        assert!(
                            c.abs_diff(want) <= 1,
                            "{rect:?} y={y} x={i}: {c} vs {want} ({a},{b})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_blurred_box_is_solid_inside_half_on_its_edge_and_fades_out() {
        let shape = BlurredBox::new([0.0, 0.0, 100.0, 100.0], 8.0, 4.0);
        assert!(shape.at([50.0, 50.0]) > 0.99);
        assert!(
            (shape.at([0.0, 50.0]) - 0.5).abs() < 0.05,
            "{}",
            shape.at([0.0, 50.0])
        );
        assert!(shape.at([-12.0, 50.0]) < 0.01);
        assert!(shape.at([-4.0, 50.0]) < shape.at([-2.0, 50.0]));
    }
}
