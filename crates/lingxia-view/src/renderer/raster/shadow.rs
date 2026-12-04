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

/// A rounded rectangle blurred by a Gaussian, in its own space.
pub(crate) struct BlurredBox {
    origin: [f32; 2],
    width: f32,
    height: f32,
    min_edge: f32,
    r1: f32,
    exponent: f32,
    inv_exponent: f32,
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
            exponent,
            inv_exponent: 1.0 / exponent,
            inv,
            scale,
            w,
            h,
        }
    }

    /// Coverage at `p` in the box's space.
    #[inline(always)]
    pub fn at(&self, p: [f32; 2]) -> f32 {
        let x = p[0] - self.origin[0] - 0.5 * self.width;
        let y = p[1] - self.origin[1] - 0.5 * self.height;
        let y0 = self.r1 - (self.h * 0.5 - y.abs());
        let x0 = self.r1 - (self.w * 0.5 - x.abs());
        let (x1, y1) = (x0.max(0.0), y0.max(0.0));
        // Beside a straight edge one term is zero and the norm is the other.
        let d_pos = if x1 == 0.0 || y1 == 0.0 {
            x1 + y1
        } else {
            (x1.powf(self.exponent) + y1.powf(self.exponent)).powf(self.inv_exponent)
        };
        let d_neg = x0.max(y0).min(0.0);
        let d = d_pos + d_neg - self.r1;
        (self.scale * (erf7(self.inv * (self.min_edge + d)) - erf7(self.inv * d))).clamp(0.0, 1.0)
    }
}

/// A blurred box drawn under a transform.
pub(crate) struct ShadowCov {
    pub shape: BlurredBox,
    /// Device pixels to the box's space.
    pub inverse: Affine,
    pub bounds: IRect,
}

impl Coverage for ShadowCov {
    fn bounds(&self) -> IRect {
        self.bounds
    }

    fn row(&self, y: i32, x0: i32, _x1: i32, out: &mut [u8]) -> Row {
        let [a, b, ..] = self.inverse.as_coeffs();
        let mut p = self.inverse * Point::new(f64::from(x0) + 0.5, f64::from(y) + 0.5);
        for c in out.iter_mut() {
            *c = (self.shape.at([p.x as f32, p.y as f32]) * 255.0 + 0.5) as u8;
            p.x += a;
            p.y += b;
        }
        Row::Partial
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
