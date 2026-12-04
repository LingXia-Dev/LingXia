//! Per-pixel colour sources: gradients through a colour table, and images.
use super::canvas::Px;
use crate::pixmap::Pixmap;
use kurbo::{Affine, Point};
use peniko::color::{ColorSpaceTag, HueDirection, Srgb};
use peniko::{self, Extend, GradientKind, InterpolationAlphaSpace};

pub(crate) trait Shader {
    /// Premultiplied colours of `x0..x1` on row `y` into `out`.
    fn shade(&self, y: i32, x0: i32, out: &mut [Px]);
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
    lut: Box<[Px; LUT]>,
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
            lut: color_table(gradient),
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
        self.lut[((t * (LUT - 1) as f64) + 0.5) as usize % LUT]
    }
}

impl Shader for GradientShader {
    fn shade(&self, y: i32, x0: i32, out: &mut [Px]) {
        if let Kind::Linear { start, step } = self.kind {
            // Linear in x along the row: one step per pixel.
            let p = self.inverse * Point::new(f64::from(x0) + 0.5, f64::from(y) + 0.5);
            let [a, b, ..] = self.inverse.as_coeffs();
            let mut t = (p.x - start.x) * step[0] + (p.y - start.y) * step[1];
            let dt = a * step[0] + b * step[1];
            for o in out.iter_mut() {
                *o = self.lookup(t);
                t += dt;
            }
            return;
        }
        for (i, o) in out.iter_mut().enumerate() {
            *o = self.color_at(x0 + i as i32, y);
        }
    }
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
        })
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
    /// the columns the row reads, then each pixel blends two neighbours, stepping in 16.16.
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
        let start = ((u - 0.5) * 65536.0) as i64;
        let delta = (step * 65536.0) as i64;
        let end = start + delta * (out.len() as i64 - 1);
        // Source columns the row reads, one past each end for the right-hand neighbour.
        let first = (start.min(end) >> 16).clamp(0, w - 1);
        let last = ((start.max(end) >> 16) + 1).clamp(0, w - 1);
        let mut blended = [[0u16; 4]; 512];
        let span = (last - first + 1) as usize;
        if span > blended.len() {
            return self.shade_general(u, v, step, 0.0, out);
        }
        for (i, b) in blended[..span].iter_mut().enumerate() {
            let x = first as usize + i;
            let (t, d) = (texels[top + x], texels[bottom + x]);
            for c in 0..4 {
                // The vertical blend keeps its eight bits of weight: at most 255 × 256.
                b[c] = (u32::from(t[c]) * (256 - wy) + u32::from(d[c]) * wy) as u16;
            }
        }
        let mut fixed = start;
        for o in out.iter_mut() {
            let tx = fixed >> 16;
            let wx = ((fixed >> 8) & 0xff) as u32;
            let x0 = (tx.clamp(first, last) - first) as usize;
            let x1 = ((tx + 1).clamp(first, last) - first) as usize;
            let (l, r) = (blended[x0], blended[x1]);
            for c in 0..4 {
                let v = u32::from(l[c]) * (256 - wx) + u32::from(r[c]) * wx;
                o[c] = ((v + (1 << 15)) >> 16) as u8;
            }
            fixed += delta;
        }
    }

    /// Bilinear at any affine map.
    fn shade_general(&self, mut u: f64, mut v: f64, a: f64, b: f64, out: &mut [Px]) {
        for o in out.iter_mut() {
            let (su, sv) = (u - 0.5, v - 0.5);
            let (fx, fy) = (su.floor(), sv.floor());
            let (tx, ty) = (fx as i32, fy as i32);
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

impl Shader for ImageShader<'_> {
    fn shade(&self, y: i32, x0: i32, out: &mut [Px]) {
        let p = self.inverse * Point::new(f64::from(x0) + 0.5, f64::from(y) + 0.5);
        let [a, b, ..] = self.inverse.as_coeffs();
        let (mut u, mut v) = (p.x, p.y);
        if self.nearest {
            for o in out.iter_mut() {
                *o = self.texel(u.floor() as i32, v.floor() as i32);
                u += a;
                v += b;
            }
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
}
