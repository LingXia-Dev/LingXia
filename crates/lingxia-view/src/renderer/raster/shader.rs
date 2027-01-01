//! Per-pixel colour sources: gradients through a colour table, and images.
use super::canvas::Px;
use crate::pixmap::Pixmap;
use kurbo::{Affine, Point};
use peniko::color::{ColorSpaceTag, HueDirection, Srgb};
use peniko::{self, Extend, GradientKind, InterpolationAlphaSpace};

pub(crate) trait Shader {
    /// Premultiplied colours of `x0..x1` on row `y` into `out`.
    fn shade(&self, y: i32, x0: i32, out: &mut [Px]);
    /// Every colour it gives is opaque: drawn with full coverage it replaces the pixels.
    fn opaque(&self) -> bool {
        false
    }
    /// The one colour of all of row `y`, when it has one: drawn as a plain colour instead.
    fn row_color(&self, _y: i32) -> Option<Px> {
        None
    }
}

/// Entries of a gradient's colour table.
const LUT: usize = 256;

enum Kind {
    /// `t` is the position along `start → end`.
    Linear { start: Point, step: [f64; 2] },
    /// Concentric circles: `t` grows from `r0` at the centre outward.
    Radial { center: Point, r0: f64, inv_dr: f64 },
    /// Two circles: `t` is the largest at which the interpolated circle passes through the
    /// point with a radius of at least zero.
    Conical {
        c0: Point,
        r0: f64,
        dc: [f64; 2],
        dr: f64,
        a: f64,
    },
    /// Clockwise angle (y down) from `start`, over `inv_delta` turns.
    Sweep {
        center: Point,
        start: f64,
        inv_delta: f64,
    },
}

pub(crate) struct GradientShader {
    lut: std::sync::Arc<[Px; LUT]>,
    kind: Kind,
    /// Device pixels to gradient space.
    inverse: Affine,
    extend: Extend,
}

impl GradientShader {
    /// `gradient` placed by `transform` (gradient space to device pixels); `None` when it
    /// draws nothing.
    pub fn new(gradient: &peniko::Gradient, transform: Affine) -> Option<Self> {
        if transform.determinant().abs() < 1e-12 || gradient.stops.is_empty() {
            return None;
        }
        let kind = match gradient.kind {
            GradientKind::Linear(l) => {
                let d = l.end - l.start;
                let len2 = d.hypot2();
                if len2 < 1e-12 {
                    return None;
                }
                Kind::Linear {
                    start: l.start,
                    step: [d.x / len2, d.y / len2],
                }
            }
            GradientKind::Radial(r) => {
                let dr = f64::from(r.end_radius - r.start_radius);
                let dc = r.end_center - r.start_center;
                if r.start_center == r.end_center {
                    if dr.abs() < 1e-9 {
                        return None;
                    }
                    Kind::Radial {
                        center: r.start_center,
                        r0: f64::from(r.start_radius),
                        inv_dr: 1.0 / dr,
                    }
                } else {
                    Kind::Conical {
                        c0: r.start_center,
                        r0: f64::from(r.start_radius),
                        dc: [dc.x, dc.y],
                        dr,
                        a: dc.x * dc.x + dc.y * dc.y - dr * dr,
                    }
                }
            }
            GradientKind::Sweep(s) => {
                let delta = f64::from(s.end_angle - s.start_angle);
                if delta.abs() < 1e-9 {
                    return None;
                }
                Kind::Sweep {
                    center: s.center,
                    start: f64::from(s.start_angle),
                    inv_delta: 1.0 / delta,
                }
            }
        };
        Some(Self {
            lut: kept_color_table(gradient),
            kind,
            inverse: transform.inverse(),
            extend: gradient.extend,
        })
    }

    #[inline(always)]
    fn position(&self, p: Point) -> f64 {
        match self.kind {
            Kind::Linear { start, step } => (p.x - start.x) * step[0] + (p.y - start.y) * step[1],
            Kind::Radial { center, r0, inv_dr } => ((p - center).hypot() - r0) * inv_dr,
            Kind::Conical { c0, r0, dc, dr, a } => {
                // |p - c(t)| = r(t), with c(t) = c0 + t·dc and r(t) = r0 + t·dr.
                let (px, py) = (p.x - c0.x, p.y - c0.y);
                let b = px * dc[0] + py * dc[1] + r0 * dr;
                let c = px * px + py * py - r0 * r0;
                let valid = |t: f64| r0 + t * dr >= 0.0;
                if a.abs() < 1e-9 {
                    let t = c / (2.0 * b);
                    return if b != 0.0 && valid(t) { t } else { f64::NAN };
                }
                let disc = b * b - a * c;
                if disc < 0.0 {
                    return f64::NAN;
                }
                let root = disc.sqrt();
                let (t1, t2) = ((b + root) / a, (b - root) / a);
                let (hi, lo) = if t1 > t2 { (t1, t2) } else { (t2, t1) };
                if valid(hi) {
                    hi
                } else if valid(lo) {
                    lo
                } else {
                    f64::NAN
                }
            }
            Kind::Sweep {
                center,
                start,
                inv_delta,
            } => {
                let d = p - center;
                let mut angle = d.y.atan2(d.x);
                if angle < 0.0 {
                    angle += std::f64::consts::TAU;
                }
                (angle - start) * inv_delta
            }
        }
    }

    /// Whether the colour changes along a row and down a column: a linear gradient that runs
    /// straight down or across gives the same colour, to the bit, along the other way.
    pub fn varies(&self) -> [bool; 2] {
        let Kind::Linear { step, .. } = self.kind else {
            return [true, true];
        };
        let [a, b, c, d, ..] = self.inverse.as_coeffs();
        let still = |x: f64, y: f64| (step[0] == 0.0 || x == 0.0) && (step[1] == 0.0 || y == 0.0);
        [!still(a, b), !still(c, d)]
    }

    /// The colour table's alpha at `t`, for a mask's fades.
    #[inline(always)]
    pub fn alpha_at(&self, x: i32, y: i32) -> u8 {
        self.color_at(x, y)[3]
    }

    #[inline(always)]
    fn color_at(&self, x: i32, y: i32) -> Px {
        let p = self.inverse * Point::new(f64::from(x) + 0.5, f64::from(y) + 0.5);
        self.lookup(self.position(p))
    }

    #[inline(always)]
    fn lookup(&self, t: f64) -> Px {
        // No circle of a two-circle gradient passes through the point: nothing is drawn.
        if t.is_nan() {
            return [0; 4];
        }
        let t = match self.extend {
            Extend::Pad => t.clamp(0.0, 1.0),
            Extend::Repeat => t - t.floor(),
            Extend::Reflect => {
                let r = (t * 0.5 - (t * 0.5).floor()) * 2.0;
                if r > 1.0 { 2.0 - r } else { r }
            }
        };
        if !t.is_finite() {
            return [0; 4];
        }
        self.lut[((t * (LUT - 1) as f64) + 0.5 + TIE) as usize % LUT]
    }
}

/// A place half-way between two table entries, as a hard stop often has at a pixel's middle, is the
/// upper one's, whatever the last bits of the arithmetic say.
const TIE: f64 = 1.0 / 1024.0;

impl Shader for GradientShader {
    fn shade(&self, y: i32, x0: i32, out: &mut [Px]) {
        if let Kind::Linear { start, step } = self.kind {
            // Linear in x along the row: one step per pixel, counted from the frame's edge, so a
            // pixel has one colour wherever a partial redraw begins.
            let p = self.inverse * Point::new(0.5, f64::from(y) + 0.5);
            let [a, b, ..] = self.inverse.as_coeffs();
            let t = (p.x - start.x) * step[0] + (p.y - start.y) * step[1];
            let dt = a * step[0] + b * step[1];
            // Table entries in 24.40 fixed point: per pixel an add and a clamp, where the float
            // way compares several times, which a little 32-bit core waits for each time.
            const ONE: f64 = (1u64 << 40) as f64;
            let near = |t: f64| t.abs() < 4096.0;
            let from = f64::from(x0);
            if self.extend == Extend::Pad && near(t) && near(dt) {
                let last = (LUT - 1) as f64;
                let step = (dt * last * ONE).round() as i64;
                let first = ((t * last + 0.5 + TIE) * ONE) as i64;
                let color =
                    |at: i64| self.lut[((at >> 40) as i32).clamp(0, LUT as i32 - 1) as usize];
                let ends = [from, from + out.len() as f64].map(|x| t + dt * x);
                if ends.into_iter().all(near) {
                    let mut at = first + step * i64::from(x0);
                    for o in out.iter_mut() {
                        *o = color(at);
                        at += step;
                    }
                    return;
                }
                // Steep, it leaves what the numbers hold: there, far past its ends, all is one
                // colour. The pixels between are the same as in a shorter row.
                for (x, o) in (x0..).zip(out) {
                    let t = t + dt * f64::from(x);
                    *o = color(if near(t) {
                        first + step * i64::from(x)
                    } else if t < 0.0 {
                        0
                    } else {
                        i64::MAX
                    });
                }
                return;
            }
            for (i, o) in out.iter_mut().enumerate() {
                *o = self.lookup(t + dt * (from + i as f64));
            }
            return;
        }
        for (i, o) in out.iter_mut().enumerate() {
            *o = self.color_at(x0 + i as i32, y);
        }
    }

    fn row_color(&self, y: i32) -> Option<Px> {
        let straight_down = matches!(self.kind, Kind::Linear { .. }) && !self.varies()[0];
        straight_down.then(|| {
            let mut color = [[0; 4]];
            self.shade(y, 0, &mut color);
            color[0]
        })
    }
}

/// Colour tables recently made: each band of each frame places the same gradients again.
static TABLES: std::sync::Mutex<Vec<(peniko::Gradient, std::sync::Arc<[Px; LUT]>)>> =
    std::sync::Mutex::new(Vec::new());
/// Tables kept: more than a page's gradients in view.
const KEPT_TABLES: usize = 64;

/// [`color_table`], kept for a gradient of the same colours.
fn kept_color_table(gradient: &peniko::Gradient) -> std::sync::Arc<[Px; LUT]> {
    let same = |kept: &peniko::Gradient| {
        kept.stops == gradient.stops
            && kept.interpolation_cs == gradient.interpolation_cs
            && kept.hue_direction == gradient.hue_direction
            && kept.interpolation_alpha_space == gradient.interpolation_alpha_space
    };
    let mut tables = TABLES.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(index) = tables.iter().position(|(kept, _)| same(kept)) {
        // The most recently used goes last.
        let found = tables.remove(index);
        let table = found.1.clone();
        tables.push(found);
        return table;
    }
    drop(tables);
    let table: std::sync::Arc<[Px; LUT]> = color_table(gradient).into();
    let mut tables = TABLES.lock().unwrap_or_else(|p| p.into_inner());
    if tables.len() >= KEPT_TABLES {
        tables.remove(0);
    }
    tables.push((gradient.clone(), table.clone()));
    table
}

/// One gradient segment's colour at a fraction of it.
type Interpolate = Box<dyn Fn(f32) -> Px>;

/// The gradient's colours at `LUT` even steps of `t`, premultiplied.
fn color_table(gradient: &peniko::Gradient) -> Box<[Px; LUT]> {
    let stops = &gradient.stops;
    let mut lut = Box::new([[0u8; 4]; LUT]);
    let cs: ColorSpaceTag = gradient.interpolation_cs;
    let hue: HueDirection = gradient.hue_direction;
    let unpremultiplied =
        gradient.interpolation_alpha_space == InterpolationAlphaSpace::Unpremultiplied;
    let to_px = |c: peniko::color::DynamicColor| -> Px {
        let p = c.to_alpha_color::<Srgb>().premultiply().to_rgba8();
        [p.r, p.g, p.b, p.a]
    };
    let mut segment = 0usize;
    let mut cached: Option<(usize, Interpolate)> = None;
    for (i, entry) in lut.iter_mut().enumerate() {
        let t = i as f32 / (LUT - 1) as f32;
        if t <= stops[0].offset {
            *entry = to_px(stops[0].color);
            continue;
        }
        let last = stops[stops.len() - 1];
        if t >= last.offset {
            *entry = to_px(last.color);
            continue;
        }
        while segment + 1 < stops.len() && stops[segment + 1].offset < t {
            segment += 1;
        }
        let (a, b) = (stops[segment], stops[(segment + 1).min(stops.len() - 1)]);
        let span = b.offset - a.offset;
        let local = if span > 1e-6 {
            (t - a.offset) / span
        } else {
            1.0
        };
        if cached.as_ref().is_none_or(|(s, _)| *s != segment) {
            let eval: Box<dyn Fn(f32) -> Px> = if unpremultiplied {
                let f = a.color.interpolate_unpremultiplied(b.color, cs, hue);
                Box::new(move |t| to_px(f.eval(t)))
            } else {
                let f = a.color.interpolate(b.color, cs, hue);
                Box::new(move |t| to_px(f.eval(t)))
            };
            cached = Some((segment, eval));
        }
        *entry = (cached.as_ref().unwrap().1)(local);
    }
    lut
}

/// A premultiplied image placed by an affine map, extended by its edge pixels.
pub(crate) struct ImageShader<'a> {
    pixels: &'a Pixmap,
    /// Device pixels to texels.
    inverse: Affine,
    nearest: bool,
    /// The device columns it is drawn over, when known: its rows are filtered across them
    /// once per texel row (see [`Self::over_columns`]).
    columns: Option<(i32, i32)>,
    /// Tells this shader's filtered rows from any other's in the thread's cache.
    id: u64,
}

static SHADERS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A thread's texel rows filtered across a shader's columns, the two last used: scaled up, the
/// next device row reads the same two texel rows or one further.
#[derive(Default)]
struct FilteredRows {
    slots: [(u64, i64, Vec<[u16; 4]>); 2],
    last: usize,
    texels: Vec<Px>,
}

thread_local! {
    static FILTERED_ROWS: std::cell::RefCell<FilteredRows> = Default::default();
}

impl<'a> ImageShader<'a> {
    /// `pixels` with texel space mapped to device pixels by `transform`; `None` when the map
    /// collapses it.
    pub fn new(pixels: &'a Pixmap, transform: Affine) -> Option<Self> {
        if transform.determinant().abs() < 1e-12 || pixels.width() == 0 || pixels.height() == 0 {
            return None;
        }
        let [a, b, c, d, ..] = transform.as_coeffs();
        // Images are decoded at their display size, so most land near 1:1 on device pixels:
        // those sample the nearest texel rather than filtering four.
        let nearest =
            b.abs() < 1e-6 && c.abs() < 1e-6 && (a - 1.0).abs() < 0.01 && (d - 1.0).abs() < 0.01;
        Some(Self {
            pixels,
            inverse: transform.inverse(),
            nearest,
            columns: None,
            // From 1: an empty cache slot holds id 0.
            id: SHADERS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1,
        })
    }

    /// Drawn over device columns `x0..x1` only: an upright map scaled up then filters each
    /// texel row across them once, and each device row blends two such rows.
    pub fn over_columns(mut self, x0: i32, x1: i32) -> Self {
        self.columns = (x0 < x1).then_some((x0, x1));
        self
    }

    #[inline(always)]
    fn texel(&self, x: i32, y: i32) -> Px {
        let w = i32::from(self.pixels.width());
        let h = i32::from(self.pixels.height());
        let x = x.clamp(0, w - 1) as usize;
        let y = y.clamp(0, h - 1) as usize;
        self.pixels.data_as_u8_slice().as_chunks::<4>().0[y * w as usize + x]
    }
}

impl ImageShader<'_> {
    /// Bilinear along a row of an axis-aligned map: the two source rows are blended once into
    /// the columns the row reads, then each pixel blends two neighbours, stepping in 32.32 so
    /// a full-width row does not drift.
    fn shade_aligned(&self, u: f64, v: f64, step: f64, out: &mut [Px]) {
        let (w, h) = (
            i64::from(self.pixels.width()),
            i64::from(self.pixels.height()),
        );
        let texels = self.pixels.data_as_u8_slice().as_chunks::<4>().0;
        let sv = v - 0.5;
        let fy = sv.floor();
        let wy = ((sv - fy) * 256.0) as u32;
        let ty = fy as i64;
        let row = |y: i64| y.clamp(0, h - 1) as usize * w as usize;
        let (top, bottom) = (row(ty), row(ty + 1));
        const ONE: f64 = (1u64 << 32) as f64;
        let start = ((u - 0.5) * ONE) as i64;
        let delta = (step * ONE) as i64;
        let mut blended = [[0u16; 4]; 512];
        // A row wider than the buffer (a full-width image reads ~1000-2000 columns) goes in
        // pieces; each starts where the whole row's walk would be, so the pixels match.
        let chunk = match delta.unsigned_abs() {
            0 => out.len().max(1),
            d => (((blended.len() as u64 - 2) << 32) / d).max(1) as usize,
        };
        for (k, out) in out.chunks_mut(chunk).enumerate() {
            let start = start + delta * (k * chunk) as i64;
            let end = start + delta * (out.len() as i64 - 1);
            // Source columns the piece reads, one past each end for the right-hand neighbour;
            // past the image a column repeats its edge, so the walk below never clamps.
            let first = start.min(end) >> 32;
            let last = (start.max(end) >> 32) + 1;
            let span = (last - first + 1) as usize;
            for (i, b) in blended[..span].iter_mut().enumerate() {
                let x = (first + i as i64).clamp(0, w - 1) as usize;
                let (t, d) = (texels[top + x], texels[bottom + x]);
                for c in 0..4 {
                    // The vertical blend keeps its eight bits of weight: at most 255 × 256.
                    b[c] = (u32::from(t[c]) * (256 - wy) + u32::from(d[c]) * wy) as u16;
                }
            }
            let blended = &blended[..span];
            lerp_row(blended, start - (first << 32), delta, out);
        }
    }

    /// Nearest along a row of an axis-aligned map at about one texel a pixel: the column
    /// advances by one but for a rare skip or repeat, so the row goes as runs of copied
    /// texels, stepping in 32.32.
    fn shade_nearest_row(&self, u: f64, v: f64, step: f64, out: &mut [Px]) {
        let (w, h) = (
            i64::from(self.pixels.width()),
            i64::from(self.pixels.height()),
        );
        let y = (v.floor() as i64).clamp(0, h - 1) as usize;
        let row = &self.pixels.data_as_u8_slice().as_chunks::<4>().0
            [y * w as usize..(y + 1) * w as usize];
        const ONE: i64 = 1 << 32;
        let delta = (step * ONE as f64) as i64;
        // Fractions in 32.32 from texel coordinates; `floor` of `u` is the texel.
        let mut fixed = (u * ONE as f64).floor() as i64;
        let mut at = 0;
        while at < out.len() {
            let left = out.len() - at;
            let fraction = fixed & (ONE - 1);
            // Steps until the column moves by other than one.
            let run = match delta - ONE {
                0 => left,
                more if more > 0 => (((ONE - 1 - fraction) / more) as usize + 1).min(left),
                less => ((fraction / -less) as usize + 1).min(left),
            };
            let x = fixed >> 32;
            let dst = &mut out[at..at + run];
            if x >= 0 && x + run as i64 <= w {
                dst.copy_from_slice(&row[x as usize..x as usize + run]);
            } else {
                for (k, o) in dst.iter_mut().enumerate() {
                    *o = row[(x + k as i64).clamp(0, w - 1) as usize];
                }
            }
            at += run;
            fixed += delta * run as i64;
        }
    }

    /// Bilinear on an upright map scaled up, across `c0..c1`: each texel row filtered across
    /// the columns once and kept, then each pixel blends its two rows. The sum is
    /// [`Self::shade_aligned`]'s, taken in the other order.
    fn shade_separable(&self, y: i32, from: i32, c0: i32, c1: i32, out: &mut [Px]) {
        let h = i64::from(self.pixels.height());
        let v = (self.inverse * Point::new(f64::from(c0) + 0.5, f64::from(y) + 0.5)).y;
        let sv = v - 0.5;
        let fy = sv.floor();
        let wy = ((sv - fy) * 256.0) as u32;
        let ty = fy as i64;
        let (top, bottom) = (ty.clamp(0, h - 1), (ty + 1).clamp(0, h - 1));
        FILTERED_ROWS.with_borrow_mut(|rows| {
            let top = self.filtered_row(rows, top, c0, c1);
            let bottom = self.filtered_row(rows, bottom, c0, c1);
            let (t, b) = (
                &rows.slots[top].2[from as usize..from as usize + out.len()],
                &rows.slots[bottom].2[from as usize..from as usize + out.len()],
            );
            blend_rows(t, b, wy, out);
        });
    }

    /// The slot holding texel row `ty` filtered across `c0..c1`, filling the older slot when
    /// neither does.
    fn filtered_row(&self, rows: &mut FilteredRows, ty: i64, c0: i32, c1: i32) -> usize {
        if let Some(slot) = (0..2).find(|&i| rows.slots[i].0 == self.id && rows.slots[i].1 == ty) {
            rows.last = slot;
            return slot;
        }
        let slot = 1 - rows.last;
        rows.last = slot;
        let w = i64::from(self.pixels.width());
        let texels = self.pixels.data_as_u8_slice().as_chunks::<4>().0;
        let row = &texels[ty as usize * w as usize..(ty as usize + 1) * w as usize];
        const ONE: f64 = (1u64 << 32) as f64;
        let [a, ..] = self.inverse.as_coeffs();
        let u = (self.inverse * Point::new(f64::from(c0) + 0.5, 0.5)).x;
        let start = ((u - 0.5) * ONE) as i64;
        let delta = (a * ONE) as i64;
        let len = (c1 - c0) as usize;
        let end = start + delta * (len as i64 - 1);
        // The texels the columns read, one past the end for the right-hand neighbour, edges
        // repeated: the walk below never clamps.
        let first = start >> 32;
        let last = (end >> 32) + 1;
        rows.texels.clear();
        let (inside0, inside1) = (first.clamp(0, w - 1), last.clamp(0, w - 1));
        rows.texels
            .resize((inside0 - first).max(0) as usize, row[0]);
        rows.texels
            .extend_from_slice(&row[inside0 as usize..=inside1 as usize]);
        rows.texels
            .resize((last - first + 1) as usize, row[w as usize - 1]);
        let (id, held, filtered) = &mut rows.slots[slot];
        (*id, *held) = (self.id, ty);
        filtered.clear();
        filtered.resize(len, [0; 4]);
        let texels = &rows.texels;
        let mut fixed = start - (first << 32);
        // Under four columns a texel pair, finding each run costs more than it shares: each
        // column takes its own pair, with the same weights.
        if delta > (1 << 30) {
            #[cfg(target_arch = "aarch64")]
            let filtered = {
                let (pairs, rest) = filtered.as_chunks_mut::<2>();
                // The walk's last column reads texel `last - first` and the one after it.
                assert!(texels.len() as i64 > ((fixed + delta * (len as i64 - 1)) >> 32) + 1);
                // SAFETY: NEON is part of the aarch64 baseline; every texel pair read is
                // inside `texels`, as asserted.
                fixed = unsafe { neon::filter_each(pairs, texels, fixed, delta) };
                rest
            };
            for f in filtered.iter_mut() {
                let i = (fixed >> 32) as usize;
                let wx = ((fixed >> 24) & 0xff) as u16;
                let (l, r) = (texels[i], texels[i + 1]);
                for c in 0..4 {
                    f[c] = u16::from(l[c]) * (256 - wx) + u16::from(r[c]) * wx;
                }
                fixed += delta;
            }
            return slot;
        }
        let mut k = 0;
        while k < len {
            let i = (fixed >> 32) as usize;
            let next = ((i as i64 + 1) << 32) - fixed;
            let run = (((next + delta - 1) / delta) as usize).clamp(1, len - k);
            let (l, r) = (texels[i], texels[i + 1]);
            let span = &mut filtered[k..k + run];
            #[cfg(target_arch = "aarch64")]
            let span = {
                let (pairs, rest) = span.as_chunks_mut::<2>();
                // SAFETY: NEON is part of the aarch64 baseline.
                fixed = unsafe { neon::filter_pairs(pairs, l, r, fixed, delta) };
                rest
            };
            for f in span {
                let wx = ((fixed >> 24) & 0xff) as u16;
                for c in 0..4 {
                    // At most 255 × 256: the horizontal blend keeps its eight bits of weight.
                    f[c] = u16::from(l[c]) * (256 - wx) + u16::from(r[c]) * wx;
                }
                fixed += delta;
            }
            k += run;
        }
        slot
    }

    /// Bilinear at any affine map.
    fn shade_general(&self, mut u: f64, mut v: f64, a: f64, b: f64, out: &mut [Px]) {
        // 32-bit ARM rounds down by a library call; a coordinate an `i32` holds does without.
        let last = out.len() as f64;
        let small = cfg!(target_arch = "arm")
            && [u, v, u + a * last, v + b * last]
                .iter()
                .all(|t| t.abs() < f64::from(1 << 30));
        for o in out.iter_mut() {
            let (su, sv) = (u - 0.5, v - 0.5);
            let (tx, ty, fx, fy) = if small {
                let (tx, ty) = (floor_small(su), floor_small(sv));
                (tx, ty, f64::from(tx), f64::from(ty))
            } else {
                let (fx, fy) = (su.floor(), sv.floor());
                (fx as i32, fy as i32, fx, fy)
            };
            let wx = ((su - fx) * 256.0) as u32;
            let wy = ((sv - fy) * 256.0) as u32;
            let p00 = self.texel(tx, ty);
            let p10 = self.texel(tx + 1, ty);
            let p01 = self.texel(tx, ty + 1);
            let p11 = self.texel(tx + 1, ty + 1);
            for c in 0..4 {
                let top = u32::from(p00[c]) * (256 - wx) + u32::from(p10[c]) * wx;
                let bottom = u32::from(p01[c]) * (256 - wx) + u32::from(p11[c]) * wx;
                o[c] = ((top * (256 - wy) + bottom * wy + (1 << 15)) >> 16) as u8;
            }
            u += a;
            v += b;
        }
    }
}

#[cfg(target_arch = "aarch64")]
mod neon {
    use super::Px;
    use std::arch::aarch64::*;

    /// Pairs of columns each filtered between its own two texels, walking `texels` from
    /// `fixed` by `delta`; returns `fixed` past them. The caller keeps every pair read
    /// inside `texels`.
    pub(super) unsafe fn filter_each(
        pairs: &mut [[[u16; 4]; 2]],
        texels: &[Px],
        mut fixed: i64,
        delta: i64,
    ) -> i64 {
        unsafe {
            let texels = texels.as_ptr().cast::<u8>();
            // One column: its texel and the next are eight adjacent bytes.
            let column = |fixed: i64| {
                let both = vmovl_u8(vld1_u8(texels.add(((fixed >> 32) as usize) * 4)));
                let (l, r) = (vget_low_u16(both), vget_high_u16(both));
                let w = ((fixed >> 24) & 0xff) as u16;
                vmla_n_u16(vshl_n_u16::<8>(l), vsub_u16(r, l), w)
            };
            for pair in pairs {
                let both = vcombine_u16(column(fixed), column(fixed + delta));
                vst1q_u16(pair.as_mut_ptr().cast(), both);
                fixed += 2 * delta;
            }
        }
        fixed
    }

    /// Pairs of a run between texels `l` and `r` filtered from `fixed`, stepping by `delta`;
    /// returns `fixed` past them. `l·256 + (r − l)·w` is `l·(256 − w) + r·w`, which fits 16
    /// bits, so wrapping 16-bit arithmetic gets it exactly.
    pub(super) unsafe fn filter_pairs(
        pairs: &mut [[[u16; 4]; 2]],
        l: Px,
        r: Px,
        mut fixed: i64,
        delta: i64,
    ) -> i64 {
        unsafe {
            let both = |p: Px| {
                let v = vmovl_u8(vcreate_u8(u64::from(u32::from_le_bytes(p))));
                vcombine_u16(vget_low_u16(v), vget_low_u16(v))
            };
            let (l, r) = (both(l), both(r));
            let base = vshlq_n_u16::<8>(l);
            let step = vsubq_u16(r, l);
            for pair in pairs {
                let first = ((fixed >> 24) & 0xff) as u16;
                let second = (((fixed + delta) >> 24) & 0xff) as u16;
                let w = vcombine_u16(vdup_n_u16(first), vdup_n_u16(second));
                vst1q_u16(pair.as_mut_ptr().cast(), vmlaq_u16(base, step, w));
                fixed += 2 * delta;
            }
        }
        fixed
    }
}

/// `x` rounded down, for an `x` well inside `i32`.
#[inline(always)]
fn floor_small(x: f64) -> i32 {
    let toward_zero = x as i32;
    toward_zero - i32::from(f64::from(toward_zero) > x)
}

/// Each pixel of `out` between rows `t` and `b` filtered across, `wy` of 256 toward `b`.
fn blend_rows(t: &[[u16; 4]], b: &[[u16; 4]], wy: u32, out: &mut [Px]) {
    #[cfg(target_arch = "aarch64")]
    let (t, b, out) = {
        let (quads, rest) = out.as_chunks_mut::<4>();
        let n = quads.len() * 4;
        // SAFETY: NEON is part of the aarch64 baseline; `t` and `b` are as long as `out`.
        unsafe {
            use std::arch::aarch64::*;
            let (wt, wb) = ((256 - wy) as u16, wy as u16);
            // `(v + 2^15) >> 16` of `top·wt + bottom·wb` per channel: at most 255.
            let pair = |top: uint16x8_t, bottom: uint16x8_t| {
                let lo = vmlal_n_u16(vmull_n_u16(vget_low_u16(top), wt), vget_low_u16(bottom), wb);
                let hi = vmlal_high_n_u16(vmull_high_n_u16(top, wt), bottom, wb);
                vcombine_u16(vrshrn_n_u32::<16>(lo), vrshrn_n_u32::<16>(hi))
            };
            // Four pixels a step, as two independent pairs a little core can overlap.
            for (k, o) in quads.iter_mut().enumerate() {
                let (t, b) = (
                    t[4 * k..].as_ptr().cast::<u16>(),
                    b[4 * k..].as_ptr().cast::<u16>(),
                );
                let first = pair(vld1q_u16(t), vld1q_u16(b));
                let second = pair(vld1q_u16(t.add(8)), vld1q_u16(b.add(8)));
                vst1q_u8(
                    o.as_mut_ptr().cast(),
                    vcombine_u8(vmovn_u16(first), vmovn_u16(second)),
                );
            }
        }
        (&t[n..], &b[n..], rest)
    };
    for ((o, t), b) in out.iter_mut().zip(t).zip(b) {
        for c in 0..4 {
            let v = u32::from(t[c]) * (256 - wy) + u32::from(b[c]) * wy;
            o[c] = ((v + (1 << 15)) >> 16) as u8;
        }
    }
}

/// Each pixel of `out` between its two `blended` columns, the walk starting at `fixed` (32.32
/// into `blended`) and stepping by `delta`.
fn lerp_row(blended: &[[u16; 4]], mut fixed: i64, delta: i64, out: &mut [Px]) {
    if !(delta > 0 && delta < 1 << 32) {
        return lerp_each(blended, fixed, delta, out);
    }
    // Scaled up, a run of pixels reads one pair: `l·256 + (r - l)·w`, the pair's terms held,
    // is the sum `lerp_each` takes.
    let mut k = 0;
    while k < out.len() {
        let i = (fixed >> 32) as usize;
        let next = ((i as i64 + 1) << 32) - fixed;
        let run = (((next + delta - 1) / delta) as usize).clamp(1, out.len() - k);
        let (l, r) = (blended[i], blended[i + 1]);
        let base = l.map(|c| (i32::from(c) << 8) + (1 << 15));
        let step = [0, 1, 2, 3].map(|c| i32::from(r[c]) - i32::from(l[c]));
        for o in &mut out[k..k + run] {
            let wx = ((fixed >> 24) & 0xff) as i32;
            for c in 0..4 {
                o[c] = ((base[c] + step[c] * wx) >> 16) as u8;
            }
            fixed += delta;
        }
        k += run;
    }
}

fn lerp_each(blended: &[[u16; 4]], mut fixed: i64, delta: i64, out: &mut [Px]) {
    for o in out.iter_mut() {
        let i = (fixed >> 32) as usize;
        let wx = ((fixed >> 24) & 0xff) as u32;
        let (l, r) = (blended[i], blended[i + 1]);
        for c in 0..4 {
            let v = u32::from(l[c]) * (256 - wx) + u32::from(r[c]) * wx;
            o[c] = ((v + (1 << 15)) >> 16) as u8;
        }
        fixed += delta;
    }
}

impl Shader for ImageShader<'_> {
    fn opaque(&self) -> bool {
        // Extended by its edge pixels, an opaque image is opaque everywhere.
        !self.pixels.may_have_transparency()
    }

    fn shade(&self, y: i32, x0: i32, out: &mut [Px]) {
        let p = self.inverse * Point::new(f64::from(x0) + 0.5, f64::from(y) + 0.5);
        let [a, b, ..] = self.inverse.as_coeffs();
        let (mut u, mut v) = (p.x, p.y);
        if self.nearest && b == 0.0 {
            self.shade_nearest_row(u, v, a, out);
        } else if self.nearest {
            for o in out.iter_mut() {
                *o = self.texel(u.floor() as i32, v.floor() as i32);
                u += a;
                v += b;
            }
        } else if b == 0.0
            && a > 0.0
            && a < 1.0
            && let Some((c0, c1)) = self.columns
            && x0 >= c0
            && x0 + out.len() as i32 <= c1
        {
            self.shade_separable(y, x0 - c0, c0, c1, out);
        } else if b == 0.0 {
            self.shade_aligned(u, v, a, out);
        } else {
            self.shade_general(u, v, a, b, out);
        }
    }
}

/// Rows of pixels covering `rect` of the frame as a colour source, at an opacity: a group's
/// surface, or a colour glyph where it is drawn.
pub(crate) struct SurfaceShader<'a> {
    pub px: &'a [Px],
    pub rect: super::canvas::IRect,
    pub alpha: u8,
}

impl<'a> SurfaceShader<'a> {
    pub fn new(surface: &'a super::canvas::Surface, alpha: u8) -> Self {
        Self {
            px: &surface.px,
            rect: surface.rect,
            alpha,
        }
    }
}

impl Shader for SurfaceShader<'_> {
    fn shade(&self, y: i32, x0: i32, out: &mut [Px]) {
        let rect = self.rect;
        let x1 = x0 + out.len() as i32;
        let (l, r) = (x0.max(rect.x0), x1.min(rect.x1));
        if y < rect.y0 || y >= rect.y1 || l >= r {
            out.fill([0; 4]);
            return;
        }
        let (a, b) = ((l - x0) as usize, (r - x0) as usize);
        out[..a].fill([0; 4]);
        out[b..].fill([0; 4]);
        let inside = &mut out[a..b];
        let start = (y - rect.y0) as usize * rect.width() + (l - rect.x0) as usize;
        inside.copy_from_slice(&self.px[start..start + (r - l) as usize]);
        if self.alpha != 255 {
            for o in inside.iter_mut() {
                *o = super::canvas::scale(*o, self.alpha);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peniko::color::{AlphaColor, Srgb};

    #[test]
    fn a_linear_gradient_runs_from_its_first_colour_to_its_last() {
        let gradient = peniko::Gradient::new_linear((0.0, 0.0), (100.0, 0.0)).with_stops([
            AlphaColor::<Srgb>::from_rgba8(0, 0, 0, 255),
            AlphaColor::<Srgb>::from_rgba8(255, 255, 255, 255),
        ]);
        let shader = GradientShader::new(&gradient, Affine::IDENTITY).unwrap();
        let mut row = [[0u8; 4]; 100];
        shader.shade(0, 0, &mut row);
        assert!(row[0][0] < 4, "{:?}", row[0]);
        assert!(row[99][0] > 251, "{:?}", row[99]);
        assert!((i32::from(row[50][0]) - 128).abs() < 4, "{:?}", row[50]);
        assert!(row.windows(2).all(|w| w[0][0] <= w[1][0]));
    }

    #[test]
    fn a_small_number_rounds_down_as_floor_does() {
        for whole in [-1_000_000_000, -65536, -2, -1, 0, 1, 2, 4095, 1_000_000_000] {
            for part in [0.0, 1e-7, 0.25, 0.5, 0.999_999] {
                for x in [f64::from(whole) + part, f64::from(whole) - part, -part] {
                    assert_eq!(f64::from(floor_small(x)), x.floor(), "{x}");
                }
            }
        }
    }

    #[test]
    fn a_linear_gradient_row_matches_each_pixel_looked_up_alone() {
        use peniko::color::palette::css::{BLUE, RED};
        for (x1, y1) in [
            (1777.0, 0.0),
            (613.0, 391.0),
            (-90.0, 7.0),
            (0.3, 0.1),
            (1e-4, 0.0),
        ] {
            let gradient = peniko::Gradient::new_linear((10.0, 5.0), (10.0 + x1, 5.0 + y1))
                .with_stops([RED, BLUE]);
            let shader = GradientShader::new(&gradient, Affine::scale(1.5)).unwrap();
            for (y, x0) in [(0, 0), (77, -40), (500, 300)] {
                let mut row = vec![[0; 4]; 1920];
                shader.shade(y, x0, &mut row);
                for (x, got) in (x0..).zip(&row) {
                    let want = shader.color_at(x, y);
                    // Where two entries meet, rounding may take either.
                    let near = got.iter().zip(&want).all(|(a, b)| a.abs_diff(*b) <= 1);
                    assert!(near, "to ({x1}, {y1}) at ({x}, {y}): {got:?}, {want:?}");
                }
            }
        }
    }

    #[test]
    fn a_hard_stop_keeps_its_pixel_however_far_a_row_goes_and_wherever_it_lies() {
        use peniko::color::palette::css::{BLUE, RED};
        let stops = [(0.0, RED), (0.5, RED), (0.5, BLUE), (1.0, BLUE)];
        let row = |from: f64, to: f64, at: Affine, x0: i32, len: usize| {
            let gradient = peniko::Gradient::new_linear((from, 0.0), (to, 0.0)).with_stops(stops);
            let shader = GradientShader::new(&gradient, at).unwrap();
            let mut out = vec![[0; 4]; len];
            shader.shade(0, x0, &mut out);
            out
        };
        let whole = row(3.4296875, 3.5703125, Affine::IDENTITY, 0, 600);
        let part = row(3.4296875, 3.5703125, Affine::IDENTITY, 0, 8);
        assert_eq!(part, whole[..8]);
        // Just short of the place where a tie is settled.
        let (from, to) = (3.126467704772949, 3.873538017272949);
        let whole = row(from, to, Affine::IDENTITY, 0, 3080);
        for (x0, len) in [(0, 8), (2, 3), (3, 3000)] {
            let part = row(from, to, Affine::IDENTITY, x0, len);
            assert_eq!(part, whole[x0 as usize..][..len], "{len} from {x0}");
        }
        for width in [5, 9, 15, 51] {
            let still = row(0.0, f64::from(width), Affine::IDENTITY, 0, width as usize);
            for x in 1..2000 {
                let place = Affine::translate((f64::from(x), 0.0));
                let moved = row(0.0, f64::from(width), place, x, width as usize);
                assert_eq!(moved, still, "{width} wide at {x}");
            }
        }
    }

    #[test]
    fn a_partial_redraw_keeps_every_pixel_of_a_gradient_with_hard_stops() {
        use peniko::color::palette::css::{BLUE, RED};
        let stops = [(0.0, RED), (0.5, RED), (0.5, BLUE), (1.0, BLUE)];
        for extend in [Extend::Pad, Extend::Repeat, Extend::Reflect] {
            for width in 1..64 {
                let gradient = peniko::Gradient::new_linear((0.0, 0.0), (f64::from(width), 0.0))
                    .with_extend(extend)
                    .with_stops(stops);
                let shader = GradientShader::new(&gradient, Affine::IDENTITY).unwrap();
                let mut whole = vec![[0; 4]; width as usize];
                shader.shade(0, 0, &mut whole);
                for from in 1..width {
                    let mut part = vec![[0; 4]; (width - from) as usize];
                    shader.shade(0, from, &mut part);
                    assert_eq!(
                        part,
                        whole[from as usize..],
                        "{extend:?} {width} from {from}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_gradient_of_the_same_colours_shares_its_table() {
        let gradient = |to: f64, last: u8| {
            peniko::Gradient::new_linear((0.0, 0.0), (to, 0.0)).with_stops([
                AlphaColor::<Srgb>::from_rgba8(10, 200, 30, 255),
                AlphaColor::<Srgb>::from_rgba8(last, 0, 90, 128),
            ])
        };
        let a = kept_color_table(&gradient(100.0, 251));
        // Placed elsewhere, the same colours: the same table.
        let b = kept_color_table(&gradient(37.0, 251));
        assert!(std::sync::Arc::ptr_eq(&a, &b));
        assert_eq!(*a, *color_table(&gradient(100.0, 251)));
        let c = kept_color_table(&gradient(100.0, 250));
        assert!(!std::sync::Arc::ptr_eq(&a, &c));
        assert_eq!(*c, *color_table(&gradient(100.0, 250)));
    }

    #[test]
    fn a_fade_straight_down_or_across_is_the_same_along_the_other_way() {
        let fade = |from: (f64, f64), to: (f64, f64)| {
            peniko::Gradient::new_linear(from, to).with_stops([
                AlphaColor::<Srgb>::from_rgba8(0, 0, 0, 255),
                AlphaColor::<Srgb>::from_rgba8(0, 0, 0, 0),
            ])
        };
        let place = Affine::translate((13.37, -4.6)) * Affine::scale_non_uniform(2.75, 1.5);
        for (gradient, varies) in [
            (fade((0.0, 3.0), (0.0, 90.0)), [false, true]),
            (fade((7.0, 0.0), (80.0, 0.0)), [true, false]),
            (fade((0.0, 0.0), (50.0, 50.0)), [true, true]),
        ] {
            let shader = GradientShader::new(&gradient, place).unwrap();
            assert_eq!(shader.varies(), varies);
            for y in 0..140 {
                let mut row = [[0; 4]; 240];
                shader.shade(y, 0, &mut row);
                let one = shader.row_color(y);
                assert_eq!(one.is_some(), !varies[0]);
                assert!(one.is_none_or(|color| row.iter().all(|px| *px == color)));
                for x in 0..240 {
                    if !varies[0] {
                        assert_eq!(shader.alpha_at(x, y), shader.alpha_at(0, y));
                    }
                    if !varies[1] {
                        assert_eq!(shader.alpha_at(x, y), shader.alpha_at(x, 0));
                    }
                }
            }
        }
        let radial = peniko::Gradient::new_radial((10.0, 10.0), 20.0).with_stops([
            AlphaColor::<Srgb>::from_rgba8(0, 0, 0, 255),
            AlphaColor::<Srgb>::from_rgba8(0, 0, 0, 0),
        ]);
        assert_eq!(
            GradientShader::new(&radial, place).unwrap().varies(),
            [true, true]
        );
    }

    #[test]
    fn a_two_point_conical_gradient_grows_from_its_start_circle_to_its_end_circle() {
        // From a point at the origin to a radius-40 circle about (20, 0): the end circle spans
        // x = -20..60 on the axis, and x = 30 lies half way out.
        let gradient = peniko::Gradient::new_two_point_radial((0.0, 0.0), 0.0, (20.0, 0.0), 40.0)
            .with_stops([
                AlphaColor::<Srgb>::from_rgba8(0, 0, 0, 255),
                AlphaColor::<Srgb>::from_rgba8(255, 255, 255, 255),
            ]);
        let shader = GradientShader::new(&gradient, Affine::translate((0.5, 0.5))).unwrap();
        let mut row = [[0u8; 4]; 81];
        shader.shade(0, -20, &mut row);
        assert!(row[20][0] < 6, "start point {:?}", row[20]);
        assert!(
            (i32::from(row[50][0]) - 128).abs() < 6,
            "half way {:?}",
            row[50]
        );
        assert!(
            row[0][0] > 249 && row[80][0] > 249,
            "{:?} {:?}",
            row[0],
            row[80]
        );
    }

    #[test]
    fn a_sweep_turns_clockwise_from_the_positive_x_axis() {
        let gradient = peniko::Gradient::new_sweep((0.0, 0.0), 0.0, std::f32::consts::TAU)
            .with_stops([
                AlphaColor::<Srgb>::from_rgba8(0, 0, 0, 255),
                AlphaColor::<Srgb>::from_rgba8(255, 255, 255, 255),
            ]);
        let shader = GradientShader::new(&gradient, Affine::translate((50.0, 50.0))).unwrap();
        let mut below = [[0u8; 4]; 1];
        shader.shade(80, 49, &mut below);
        // A quarter turn clockwise in y-down device space.
        assert!((i32::from(below[0][0]) - 64).abs() < 6, "{below:?}");
    }

    #[test]
    fn a_unit_image_copies_its_texels_and_a_scaled_one_filters_them() {
        let mut pixels = Pixmap::new(2, 1);
        pixels
            .data_as_u8_slice_mut()
            .copy_from_slice(&[255, 0, 0, 255, 0, 0, 255, 255]);
        let shader = ImageShader::new(&pixels, Affine::translate((3.0, 0.0))).unwrap();
        let mut row = [[0u8; 4]; 2];
        shader.shade(0, 3, &mut row);
        assert_eq!(row, [[255, 0, 0, 255], [0, 0, 255, 255]]);
        let shader = ImageShader::new(&pixels, Affine::scale(4.0)).unwrap();
        let mut row = [[0u8; 4]; 8];
        shader.shade(0, 0, &mut row);
        assert_eq!(row[0], [255, 0, 0, 255]);
        assert_eq!(row[7], [0, 0, 255, 255]);
        assert!(row[4][0] > 0 && row[4][2] > 0, "{:?}", row[4]);
    }

    #[test]
    fn a_row_wider_than_the_blend_buffer_filters_like_any_other() {
        let (w, h) = (1500u16, 3u16);
        let mut pixels = Pixmap::new(w, h);
        for (i, p) in pixels.data_as_u8_slice_mut().iter_mut().enumerate() {
            *p = (i * 37 % 251) as u8;
        }
        for scale in [0.83, 1.37] {
            let shader = ImageShader::new(&pixels, Affine::scale(scale)).unwrap();
            assert!(!shader.nearest);
            let len = (f64::from(w) * scale) as usize;
            let mut aligned = vec![[0u8; 4]; len];
            let mut general = vec![[0u8; 4]; len];
            shader.shade(1, 0, &mut aligned);
            let p = shader.inverse * Point::new(0.5, 1.5);
            let [a, ..] = shader.inverse.as_coeffs();
            shader.shade_general(p.x, p.y, a, 0.0, &mut general);
            for (x, (s, g)) in aligned.iter().zip(&general).enumerate() {
                for c in 0..4 {
                    assert!(
                        s[c].abs_diff(g[c]) <= 1,
                        "scale {scale} x {x}: {s:?} against {g:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_row_scaled_up_lerps_as_each_pixel_on_its_own() {
        let blended: Vec<[u16; 4]> = (0..400u32)
            .map(|i| [0, 1, 2, 3].map(|c| ((i * 97 + c * 31) % 255 * 256 + i % 256) as u16))
            .collect();
        const ONE: f64 = (1u64 << 32) as f64;
        for (step, start) in [
            (0.25, 0.0),
            (0.25, 0.37),
            (0.4, 0.9),
            (0.73, 0.5),
            (0.999, 0.01),
        ] {
            let (delta, fixed) = ((step * ONE) as i64, (start * ONE) as i64);
            let (mut runs, mut each) = (vec![[0u8; 4]; 390], vec![[0u8; 4]; 390]);
            lerp_row(&blended, fixed, delta, &mut runs);
            lerp_each(&blended, fixed, delta, &mut each);
            assert_eq!(runs, each, "step {step} from {start}");
        }
    }

    #[test]
    fn rows_filtered_once_across_their_columns_match_rows_filtered_alone() {
        let mut pixels = Pixmap::new(250, 90);
        for (i, p) in pixels.data_as_u8_slice_mut().iter_mut().enumerate() {
            *p = (i * 37 % 251) as u8;
        }
        for (scale, dx, dy) in [(4.0, 3.0, -5.0), (2.7, -11.3, 0.4), (1.3, 0.25, 7.9)] {
            let map = Affine::translate((dx, dy)) * Affine::scale(scale);
            let (c0, c1) = (-6, 700);
            let alone = ImageShader::new(&pixels, map).unwrap();
            let across = ImageShader::new(&pixels, map).unwrap().over_columns(c0, c1);
            for y in [-3, 0, 1, 2, 57, 58, 300] {
                let (mut a, mut b) = (vec![[0u8; 4]; 706], vec![[0u8; 4]; 706]);
                alone.shade(y, c0, &mut a);
                across.shade(y, c0, &mut b);
                assert_eq!(a, b, "scale {scale} row {y}");
                // A span inside: the walk starts at the columns' edge, a level apart at most.
                let (mut a, mut b) = (vec![[0u8; 4]; 90], vec![[0u8; 4]; 90]);
                alone.shade(y, 123, &mut a);
                across.shade(y, 123, &mut b);
                let worst = a
                    .iter()
                    .zip(&b)
                    .flat_map(|(p, q)| p.iter().zip(q).map(|(u, v)| u.abs_diff(*v)))
                    .max()
                    .unwrap();
                assert!(worst <= 1, "scale {scale} row {y}: off by {worst}");
            }
        }
    }

    #[test]
    fn a_near_one_to_one_row_samples_the_texels_each_pixel_would() {
        let (w, h) = (900u16, 2u16);
        let mut pixels = Pixmap::new(w, h);
        for (i, p) in pixels.data_as_u8_slice_mut().iter_mut().enumerate() {
            *p = (i * 37 % 251) as u8;
        }
        // Down, up and exactly 1:1, placed past either edge.
        for (scale, dx) in [(0.9994, -3.3), (1.0058, 12.7), (1.0, 0.0), (0.993, -1.13)] {
            let map = Affine::translate((dx, 0.0)) * Affine::scale(scale);
            let shader = ImageShader::new(&pixels, map).unwrap();
            assert!(shader.nearest);
            let mut got = vec![[0u8; 4]; 920];
            shader.shade(1, -5, &mut got);
            let [a, ..] = shader.inverse.as_coeffs();
            let p = shader.inverse * Point::new(-4.5, 1.5);
            for (k, g) in got.iter().enumerate() {
                let want = shader.texel((p.x + a * k as f64).floor() as i32, 1);
                assert_eq!(*g, want, "scale {scale} pixel {k}");
            }
        }
    }
}
