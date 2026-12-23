//! What the CPU's fast blur and rounded corners approximate, computed in full: the reference GPU
//! pixels are compared with.
use super::canvas::Px;
use std::sync::atomic::{AtomicUsize, Ordering};

static HELD: AtomicUsize = AtomicUsize::new(0);

/// While one lives, the CPU painter draws exactly, on every thread it draws with.
pub(crate) struct Exact(());

impl Exact {
    pub(crate) fn hold() -> Self {
        HELD.fetch_add(1, Ordering::SeqCst);
        Self(())
    }
}

impl Drop for Exact {
    fn drop(&mut self) {
        HELD.fetch_sub(1, Ordering::SeqCst);
    }
}

pub(super) fn held() -> bool {
    HELD.load(Ordering::SeqCst) > 0
}

/// A true Gaussian over `px` (`w × h`); outside it is transparent.
pub(super) fn gaussian(px: &mut [Px], w: usize, h: usize, sigma: f32) {
    let reach = (3.0 * sigma).ceil() as isize;
    let weights: Vec<f32> = (-reach..=reach)
        .map(|d| (-0.5 * (d as f32 / sigma).powi(2)).exp())
        .collect();
    let total: f32 = weights.iter().sum();
    let pass = |src: &[Px], dst: &mut [Px], stride: usize, len: usize| {
        for (at, pixel) in dst.iter_mut().enumerate() {
            let pos = (at / stride % len) as isize;
            let mut sum = [0.0; 4];
            for (d, weight) in (-reach..=reach).zip(&weights) {
                if (0..len as isize).contains(&(pos + d)) {
                    let near = src[(at as isize + d * stride as isize) as usize];
                    for (s, v) in sum.iter_mut().zip(near) {
                        *s += weight * f32::from(v);
                    }
                }
            }
            *pixel = sum.map(|v| (v / total + 0.5) as u8);
        }
    };
    let mut across = vec![[0; 4]; w * h];
    pass(px, &mut across, 1, w);
    pass(&across, px, w, h);
}

/// The area of the unit pixel centred `(dx, dy)` from a circle's centre that lies in the circle,
/// summed over columns along the axis its edge crosses most steeply.
pub(super) fn circle_coverage(dx: f32, dy: f32, radius: f32) -> f32 {
    const COLUMNS: usize = 32;
    let (a, b) = (dx.abs().min(dy.abs()), dx.abs().max(dy.abs()));
    let area: f32 = (0..COLUMNS)
        .map(|i| {
            let x = a + (i as f32 + 0.5) / COLUMNS as f32 - 0.5;
            let reach = (radius * radius - x * x).max(0.0).sqrt();
            (reach - b + 0.5).clamp(0.0, 1.0)
        })
        .sum();
    area / COLUMNS as f32
}

#[test]
fn the_reference_has_gaussian_shoulders_and_exact_areas() {
    let mut px = [[0; 4]; 11 * 9];
    for row in px.as_chunks_mut::<11>().0 {
        row[0] = [255; 4];
    }
    gaussian(&mut px, 11, 9, 1.0);
    assert_eq!(px[44..48], [[102; 4], [62; 4], [14; 4], [1; 4]]);
    assert_eq!(px[54], [0; 4], "rows do not wrap");

    let radius = 4.0;
    let mut area = 0.0;
    for y in 0..5 {
        for x in 0..5 {
            area += circle_coverage(x as f32 + 0.5, y as f32 + 0.5, radius);
        }
    }
    let quarter = std::f32::consts::PI * radius * radius / 4.0;
    assert!((area - quarter).abs() < 0.02, "{area} vs {quarter}");
}
