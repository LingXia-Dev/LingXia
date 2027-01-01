//! The SVG filter primitives that work out every pixel by itself: noise, light, displacement and
//! convolution. Their formulas are resvg's (Apache-2.0 OR MIT), so a page shows what it showed when
//! resvg drew it; the noise is the SVG specification's own code. A displacement goes by that
//! specification alone, as browsers do: resvg 0.48 multiplies by its scale twice.

use super::raster::canvas::Px;
use kurbo::{Affine, Point};
use usvg::filter::{
    ColorChannel, ConvolveMatrix, DiffuseLighting, DisplacementMap, EdgeMode, LightSource,
    SpecularLighting, Turbulence, TurbulenceKind,
};

/// Octaves past these add less than a 255th of a step.
pub(super) const OCTAVES: u32 = 20;

/// The side of the noise's lattice, after which it repeats.
const LATTICE: usize = 256;
/// Added to a position so that it is not negative.
const AHEAD: i32 = 4096;

/// A lattice position at each index, and its gradient in every channel.
struct Noise {
    places: [usize; 2 * LATTICE + 2],
    gradients: Vec<[[f64; 2]; 4]>,
}

/// Where a tile of noise wraps around, and by how much.
#[derive(Clone, Copy)]
struct Stitch {
    by: [i32; 2],
    from: [i32; 2],
}

impl Noise {
    fn new(seed: i32) -> Self {
        const MOST: i32 = i32::MAX;
        let mut seed = match seed {
            ..=0 => (seed.wrapping_neg() % (MOST - 1)).wrapping_add(1),
            _ => seed.min(MOST - 1),
        };
        let mut random = || {
            seed = (16807 * (seed % 127_773)).wrapping_sub(2836 * (seed / 127_773));
            if seed <= 0 {
                seed = seed.wrapping_add(MOST);
            }
            seed
        };
        let mut gradients = vec![[[0.0; 2]; 4]; 2 * LATTICE + 2];
        for channel in 0..4 {
            for gradient in &mut gradients[..LATTICE] {
                let mut part = || f64::from(random() % 512 - 256) / 256.0;
                let (x, y) = (part(), part());
                let length = (x * x + y * y).sqrt();
                gradient[channel] = [x / length, y / length];
            }
        }
        let mut places = [0; 2 * LATTICE + 2];
        for (i, place) in places[..LATTICE].iter_mut().enumerate() {
            *place = i;
        }
        for i in (1..LATTICE).rev() {
            places.swap(i, random() as usize % LATTICE);
        }
        places.copy_within(..LATTICE + 2, LATTICE);
        gradients.copy_within(..LATTICE + 2, LATTICE);
        Self { places, gradients }
    }

    /// Every channel's noise at a point.
    fn at(&self, [x, y]: [f64; 2], stitch: Option<Stitch>) -> [f64; 4] {
        let cell = |v: f64, axis: usize| {
            let v = v + f64::from(AHEAD);
            let low = v as i32;
            let wrapped = [low, low.wrapping_add(1)].map(|at| {
                let at = match stitch {
                    Some(stitch) if at >= stitch.from[axis] => at.wrapping_sub(stitch.by[axis]),
                    _ => at,
                };
                at as usize % LATTICE
            });
            (wrapped, v - v as i64 as f64)
        };
        let (([x0, x1], left), ([y0, y1], top)) = (cell(x, 0), cell(y, 1));
        let (right, bottom) = (left - 1.0, top - 1.0);
        let ease = |t: f64| t * t * (3.0 - 2.0 * t);
        let mix = |t: f64, a: f64, b: f64| a + t * (b - a);
        let (across, down) = (ease(left), ease(top));
        let corner = |x: usize, y: usize| &self.gradients[self.places[self.places[x] + y]];
        let corners = [
            corner(x0, y0),
            corner(x1, y0),
            corner(x0, y1),
            corner(x1, y1),
        ];
        std::array::from_fn(|channel| {
            let [a, b, c, d] = corners.map(|corner| corner[channel]);
            mix(
                down,
                mix(across, left * a[0] + top * a[1], right * b[0] + top * b[1]),
                mix(
                    across,
                    left * c[0] + bottom * c[1],
                    right * d[0] + bottom * d[1],
                ),
            )
        })
    }
}

/// `feTurbulence` over `size` pixels, whose first lies at `origin` from the user space's own.
pub(super) fn turbulence(
    fe: &Turbulence,
    [w, h]: [usize; 2],
    origin: [f64; 2],
    scale: [f64; 2],
) -> Vec<Px> {
    let mut out = vec![[0; 4]; w * h];
    if scale.iter().any(|scale| *scale < 1e-9) {
        return out;
    }
    let noise = Noise::new(fe.seed());
    let fractal = fe.kind() == TurbulenceKind::FractalNoise;
    let mut frequency = [fe.base_frequency_x(), fe.base_frequency_y()].map(|f| f64::from(f.get()));
    let mut tile = [0; 2];
    if fe.stitch_tiles() {
        for (axis, side) in [w as f64, h as f64].into_iter().enumerate() {
            // A whole number of waves to the tile, the nearer one.
            let f = frequency[axis];
            if f > 0.0 {
                let (low, high) = ((side * f).floor() / side, (side * f).ceil() / side);
                frequency[axis] = if f / low < high / f { low } else { high };
            }
            tile[axis] = (side * frequency[axis] + 0.5) as i32;
        }
    }
    let octaves = fe.num_octaves().min(OCTAVES);
    for (i, p) in out.iter_mut().enumerate() {
        let pixel = [i % w, i / w].map(|at| at as f64);
        let mut stitch = fe.stitch_tiles().then(|| Stitch {
            by: tile,
            from: std::array::from_fn(|axis| {
                (pixel[axis] * frequency[axis] + f64::from(AHEAD) + f64::from(tile[axis])) as i32
            }),
        });
        let mut at: [f64; 2] = std::array::from_fn(|axis| {
            (pixel[axis] + origin[axis]) / scale[axis] * frequency[axis]
        });
        let (mut sum, mut part) = ([0.0; 4], 1.0);
        for _ in 0..octaves {
            for (sum, v) in sum.iter_mut().zip(noise.at(at, stitch)) {
                *sum += if fractal { v } else { v.abs() } / part;
            }
            at = at.map(|v| v * 2.0);
            part *= 2.0;
            if let Some(stitch) = &mut stitch {
                stitch.by = stitch.by.map(|by| by.wrapping_mul(2));
                stitch.from = stitch
                    .from
                    .map(|from| from.wrapping_mul(2).wrapping_sub(AHEAD));
            }
        }
        let [r, g, b, a] = sum.map(|v| {
            let v = if fractal {
                (v * 255.0 + 255.0) / 2.0
            } else {
                v * 255.0
            };
            channel(v as f32)
        });
        let alpha = f32::from(a) / 255.0;
        let [r, g, b] = [r, g, b].map(|c| (f32::from(c) * alpha + 0.5) as u8);
        *p = [r, g, b, a];
    }
    out
}

/// `v` of 255 as a byte; nothing for what is no number.
fn channel(v: f32) -> u8 {
    (v.clamp(0.0, 255.0) + 0.5) as u8
}

/// `px` (`size`) moved pixel by pixel as the colours of `map` say.
pub(super) fn displaced(
    fe: &DisplacementMap,
    px: &[Px],
    map: &[Px],
    [w, h]: [usize; 2],
    scale: [f64; 2],
) -> Vec<Px> {
    let channel = |channel| match channel {
        ColorChannel::R => 0,
        ColorChannel::G => 1,
        ColorChannel::B => 2,
        ColorChannel::A => 3,
    };
    let (across, down) = (
        channel(fe.x_channel_selector()),
        channel(fe.y_channel_selector()),
    );
    let by = scale.map(|scale| scale as f32 * fe.scale());
    // The map's colours count as they are without their alpha.
    let of = |map: &Px, channel: usize| match (channel, map[3]) {
        (3, alpha) => alpha,
        (_, 0) => 0,
        (_, alpha) => {
            let (c, alpha) = (u32::from(map[channel]), u32::from(alpha));
            ((c * 255 + alpha / 2) / alpha).min(255) as u8
        }
    };
    let moved = |at: usize, c: u8, by: f32, side: usize| {
        let to = (at as f32 + (f32::from(c) / 255.0 - 0.5) * by).round();
        (to >= 0.0 && to < side as f32).then_some(to as usize)
    };
    map.iter()
        .enumerate()
        .map(|(i, map)| {
            let x = moved(i % w, of(map, across), by[0], w);
            let y = moved(i / w, of(map, down), by[1], h);
            x.zip(y).map_or([0; 4], |(x, y)| px[y * w + x])
        })
        .collect()
}

/// `px` (`size`) with each pixel made of those around it, weighted by the matrix.
pub(super) fn convolved(fe: &ConvolveMatrix, mut px: Vec<Px>, [w, h]: [usize; 2]) -> Vec<Px> {
    let matrix = fe.matrix();
    let (columns, rows) = (matrix.columns() as usize, matrix.rows() as usize);
    // usvg checks the product in 32 bits: 65536 by 65536 passes without a single place.
    if columns.checked_mul(rows) != Some(matrix.data().len()) {
        return vec![[0; 4]; px.len()];
    }
    let (divisor, bias) = (fe.divisor().get(), fe.bias());
    if fe.preserve_alpha() {
        for p in &mut px {
            let alpha = f32::from(p[3]) / 255.0;
            let [r, g, b] = [p[0], p[1], p[2]].map(|c| (f32::from(c) / alpha + 0.5) as u8);
            *p = [r, g, b, p[3]];
        }
    }
    // Where the matrix's `i`th place falls along a side, its middle being at `target`.
    let place = |at: usize, i: usize, target: u32, side: usize| {
        let to = at as i64 + i as i64 - i64::from(target);
        match fe.edge_mode() {
            EdgeMode::None => usize::try_from(to).ok().filter(|to| *to < side),
            EdgeMode::Duplicate => Some(to.clamp(0, side as i64 - 1) as usize),
            EdgeMode::Wrap => Some(to.rem_euclid(side as i64) as usize),
        }
    };
    let mut out = Vec::with_capacity(px.len());
    for y in 0..h {
        for x in 0..w {
            let mut sums = [0.0f32; 4];
            for row in 0..rows {
                let Some(from) = place(y, row, matrix.target_y(), h) else {
                    continue;
                };
                for column in 0..columns {
                    let Some(at) = place(x, column, matrix.target_x(), w) else {
                        continue;
                    };
                    // The matrix is laid down turned around.
                    let weight = matrix.data()[(rows - 1 - row) * columns + columns - 1 - column];
                    for (sum, &c) in sums.iter_mut().zip(&px[from * w + at]) {
                        *sum += f32::from(c) / 255.0 * weight;
                    }
                }
            }
            let alpha = if fe.preserve_alpha() {
                f32::from(px[y * w + x][3]) / 255.0
            } else {
                sums[3] / divisor + bias
            };
            // Weights past any number make none.
            let kept = alpha.clamp(0.0, 1.0).max(0.0);
            let color = |sum: f32| {
                let c = sum / divisor + bias * alpha;
                if fe.preserve_alpha() {
                    c.clamp(0.0, 1.0) * kept
                } else {
                    c.clamp(0.0, kept)
                }
            };
            out.push(
                [color(sums[0]), color(sums[1]), color(sums[2]), kept]
                    .map(|c| (c * 255.0 + 0.5) as u8),
            );
        }
    }
    out
}

type Vector = [f32; 3];

fn dot(a: Vector, b: Vector) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(v: Vector) -> f32 {
    dot(v, v).sqrt()
}

/// `to` seen from `from`, one long unless they are the same point.
fn direction(from: Vector, to: Vector) -> Vector {
    let v: Vector = std::array::from_fn(|i| to[i] - from[i]);
    let length = length(v);
    if length > 0.0 {
        v.map(|part| part / length)
    } else {
        v
    }
}

/// How an opaque surface whose heights are the alpha of `px` throws the light back.
pub(super) fn diffuse(
    fe: &DiffuseLighting,
    px: &[Px],
    size: [usize; 2],
    transform: Affine,
) -> Vec<Px> {
    let light = Light::new(fe.light_source(), fe.lighting_color(), transform);
    let back = |normal, light| fe.diffuse_constant() * (dot(normal, light) / length(normal));
    lit(px, size, fe.surface_scale(), &light, back, |_| 255)
}

/// The highlights on that surface alone, see-through where there is none.
pub(super) fn specular(
    fe: &SpecularLighting,
    px: &[Px],
    size: [usize; 2],
    transform: Affine,
) -> Vec<Px> {
    let light = Light::new(fe.light_source(), fe.lighting_color(), transform);
    let back = |normal, light: Vector| {
        let half = [light[0], light[1], light[2] + 1.0];
        let long = length(half);
        if long == 0.0 {
            return 0.0;
        }
        let facing = dot(normal, half) / length(normal) / long;
        fe.specular_constant() * facing.powf(fe.specular_exponent())
    };
    let brightest = |[r, g, b]: [u8; 3]| r.max(g).max(b);
    lit(px, size, fe.surface_scale(), &light, back, brightest)
}

/// A light whose places are in the picture's pixels.
struct Light {
    source: LightSource,
    color: [f32; 3],
    /// The way to one that is far off: the same from everywhere.
    distant: Vector,
}

impl Light {
    /// `transform` takes user space to the picture.
    fn new(mut source: LightSource, color: usvg::Color, transform: Affine) -> Self {
        let [a, _, _, d, ..] = transform.as_coeffs();
        let height = (a.hypot(d) / std::f64::consts::SQRT_2) as f32;
        let place = |x: &mut f32, y: &mut f32, z: &mut f32| {
            let to = transform * Point::new(f64::from(*x), f64::from(*y));
            (*x, *y, *z) = (to.x as f32, to.y as f32, *z * height);
        };
        let mut distant = [0.0; 3];
        match &mut source {
            LightSource::DistantLight(light) => {
                let (around, up) = (light.azimuth.to_radians(), light.elevation.to_radians());
                distant = [around.cos() * up.cos(), around.sin() * up.cos(), up.sin()];
            }
            LightSource::PointLight(light) => place(&mut light.x, &mut light.y, &mut light.z),
            LightSource::SpotLight(light) => {
                place(&mut light.x, &mut light.y, &mut light.z);
                place(
                    &mut light.points_at_x,
                    &mut light.points_at_y,
                    &mut light.points_at_z,
                );
            }
        }
        Self {
            source,
            color: [color.red, color.green, color.blue].map(f32::from),
            distant,
        }
    }

    /// The way to the light from `point`, and its colour there.
    fn at(&self, point: Vector) -> (Vector, [f32; 3]) {
        match &self.source {
            LightSource::DistantLight(_) => (self.distant, self.color),
            LightSource::PointLight(light) => {
                (direction(point, [light.x, light.y, light.z]), self.color)
            }
            LightSource::SpotLight(light) => {
                let from = [light.x, light.y, light.z];
                let to = direction(point, from);
                let aim = [light.points_at_x, light.points_at_y, light.points_at_z];
                let along = -dot(to, direction(from, aim));
                let outside = light
                    .limiting_cone_angle
                    .is_some_and(|angle| along < angle.to_radians().cos());
                if along <= 0.0 || outside {
                    return (to, [0.0; 3]);
                }
                let part = along.powf(light.specular_exponent.get());
                (to, self.color.map(|c| f32::from(channel(c * part))))
            }
        }
    }
}

/// Every pixel's light: `back` of it for the surface's normal and the way to the light, with the
/// `alpha` of that colour. Nothing under three pixels a side.
fn lit(
    px: &[Px],
    [w, h]: [usize; 2],
    surface: f32,
    light: &Light,
    back: impl Fn(Vector, Vector) -> f32,
    alpha: impl Fn([u8; 3]) -> u8,
) -> Vec<Px> {
    if w < 3 || h < 3 {
        return vec![[0; 4]; w * h];
    }
    let height = |x: usize, y: usize| i32::from(px[y * w + x][3]);
    let mut out = Vec::with_capacity(px.len());
    for y in 0..h {
        let (above, below) = (y.saturating_sub(1), (y + 1).min(h - 1));
        for x in 0..w {
            let (left, right) = (x.saturating_sub(1), (x + 1).min(w - 1));
            // How steep it is each way, from the rows and the columns there are, the middle
            // one counting twice.
            let (mut slope, mut rows, mut columns) = ([0; 2], 0, 0);
            for row in above..=below {
                let counts = 1 + i32::from(row == y);
                slope[0] += counts * (height(right, row) - height(left, row));
                rows += counts;
            }
            for column in left..=right {
                let counts = 1 + i32::from(column == x);
                slope[1] += counts * (height(column, below) - height(column, above));
                columns += counts;
            }
            let steep = |slope: i32, lines: i32, apart: usize| {
                -slope as f32 * (surface / 255.0) * (2.0 / (lines * apart as i32) as f32)
            };
            let normal = [
                steep(slope[0], rows, right - left),
                steep(slope[1], columns, below - above),
                1.0,
            ];
            let point = [x as f32, y as f32, height(x, y) as f32 / 255.0 * surface];
            let (to, color) = light.at(point);
            let part = back(normal, to);
            let [r, g, b] = color.map(|c| channel(c * part));
            out.push([r, g, b, alpha([r, g, b])]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use resvg::{tiny_skia, usvg};

    /// `primitives` over squares of many colours and opacities, whole pixels all, by resvg and by
    /// this renderer, `scale` times the size.
    fn compare(primitives: &str, scale: f32, transform: &str) {
        compare_with(primitives, primitives, scale, transform);
    }

    /// As [`compare`], where resvg takes `theirs` for what `primitives` says.
    fn compare_with(primitives: &str, theirs: &str, scale: f32, transform: &str) {
        let squares: String = (0..40)
            .map(|i| {
                let (x, y) = (8 + 5 * (i % 8), 6 + 5 * (i / 8));
                let color = (i * 0x3b_5d17) % 0xff_ffff;
                let opacity = f64::from(1 + i % 5) / 5.0;
                format!(
                    r##"<path fill="#{color:06x}" fill-opacity="{opacity}" d="M{x} {y}h5v5h-5z"/>"##
                )
            })
            .collect();
        let tree = |primitives: &str| {
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="40">
                <filter id="f" x="4" y="4" width="48" height="32" filterUnits="userSpaceOnUse">{primitives}</filter>
                <g filter="url(#f)" transform="{transform}">{squares}</g>
            </svg>"##
            );
            usvg::Tree::from_str(&svg, &usvg::Options::default()).unwrap()
        };
        let (w, h) = ((60.0 * scale) as u32, (40.0 * scale) as u32);
        let mut want = tiny_skia::Pixmap::new(w, h).unwrap();
        let at = tiny_skia::Transform::from_scale(scale, scale);
        resvg::render(&tree(theirs), at, &mut want.as_mut());
        let at = kurbo::Affine::scale(f64::from(scale));
        let got =
            crate::renderer::svg_raster::render(&tree(primitives), at, w as u16, h as u16).unwrap();
        let (got, want) = (got.data_as_u8_slice(), want.data());
        assert!(
            want.iter().any(|&byte| byte != 0),
            "nothing drawn: {primitives}"
        );
        let (got, want) = (got.as_chunks::<4>().0, want.as_chunks::<4>().0);
        let apart = |(a, b): (&[u8; 4], &[u8; 4])| (0..4).any(|i| a[i].abs_diff(b[i]) > 3);
        let off: Vec<usize> = (0..got.len())
            .filter(|&i| apart((&got[i], &want[i])))
            .collect();
        // A rounding now and then.
        let first = (off.iter().take(4))
            .map(|&i| (i as u32 % w, i as u32 / w, got[i], want[i]))
            .collect::<Vec<_>>();
        assert!(
            off.len() * 200 <= got.len(),
            "{} of {} pixels at {scale}: {primitives}: {first:?}",
            off.len(),
            got.len()
        );
    }

    #[test]
    fn noise_is_drawn_as_resvg_draws_it() {
        for more in [
            r#"baseFrequency="0.05""#,
            r#"baseFrequency="0.05 0.2" numOctaves="4" seed="7" type="fractalNoise""#,
            r#"baseFrequency="0.07" numOctaves="3" seed="-3" stitchTiles="stitch""#,
            r#"baseFrequency="0" type="fractalNoise""#,
            r#"baseFrequency="0.9" numOctaves="9" seed="2147483647""#,
        ] {
            let noise = format!("<feTurbulence {more}/>");
            compare(&noise, 1.0, "");
            compare(&noise, 2.5, "translate(4 -2)");
            compare(&noise, 1.0, "matrix(0 1 -2 0 92 -6)");
        }
    }

    #[test]
    fn a_convolution_of_impossible_weights_draws_nothing_and_ends() {
        for more in [
            r#"order="2 1" kernelMatrix="2e38 2e38""#,
            r#"order="2 1" kernelMatrix="2e38 2e38" preserveAlpha="true""#,
        ] {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><filter id="f"><feConvolveMatrix {more}/></filter><path filter="url(#f)" d="M0 0h8v8h-8z"/></svg>"#
            );
            let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).unwrap();
            crate::renderer::svg_raster::render(&tree, kurbo::Affine::IDENTITY, 8, 8).unwrap();
        }
    }

    #[test]
    fn noise_of_countless_octaves_is_drawn_in_their_number() {
        // resvg overflows on these.
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="40"><filter id="f"><feTurbulence baseFrequency="0.9" numOctaves="2000000"/></filter><path filter="url(#f)" d="M0 0h60v40h-60z"/></svg>"#;
        let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).unwrap();
        let at = kurbo::Affine::IDENTITY;
        let drawn = crate::renderer::svg_raster::render(&tree, at, 60, 40).unwrap();
        assert!(drawn.data_as_u8_slice().iter().any(|&byte| byte != 0));
    }

    #[test]
    fn light_is_drawn_as_resvg_draws_it() {
        for light in [
            r#"<feDistantLight azimuth="235" elevation="40"/>"#,
            r#"<fePointLight x="20" y="10" z="15"/>"#,
            r#"<feSpotLight x="10" y="5" z="30" pointsAtX="30" pointsAtY="20" specularExponent="4" limitingConeAngle="30"/>"#,
        ] {
            let kinds = [
                format!(
                    r##"<feDiffuseLighting surfaceScale="4" lighting-color="#fc8">{light}</feDiffuseLighting>"##
                ),
                format!(
                    r##"<feSpecularLighting surfaceScale="3" specularConstant="1.2" specularExponent="12" lighting-color="#fff">{light}</feSpecularLighting>"##
                ),
            ];
            for kind in kinds {
                compare(&kind, 1.0, "");
                compare(&kind, 2.0, "translate(2 1)");
            }
        }
    }

    #[test]
    fn displacement_is_drawn_as_resvg_draws_it() {
        for (x, y) in [("R", "G"), ("B", "R")] {
            // An opaque map, whose colours resvg reads as they are.
            let moved = |scale: u32| {
                format!(
                    r#"<feTurbulence type="fractalNoise" baseFrequency="0.06" numOctaves="2"/><feColorMatrix values="1 0 0 0 0 0 1 0 0 0 0 0 1 0 0 0 0 0 0 1" result="n"/><feDisplacementMap in="SourceGraphic" in2="n" scale="{scale}" xChannelSelector="{x}" yChannelSelector="{y}"/>"#
                )
            };
            compare_with(&moved(36), &moved(6), 1.0, "");
            compare_with(&moved(36), &moved(6), 2.0, "");
        }
    }

    #[test]
    fn a_convolution_is_drawn_as_resvg_draws_it() {
        for more in [
            r#"kernelMatrix="0 -1 0 -1 5 -1 0 -1 0""#,
            r#"kernelMatrix="1 2 3 4 5 6 7 8 9" edgeMode="wrap" bias="0.1""#,
            r#"kernelMatrix="1 0 -1 2 0 -2 1 0 -1" divisor="2" edgeMode="none" preserveAlpha="true""#,
            r#"order="5 1" kernelMatrix="1 2 3 2 1" targetX="0""#,
        ] {
            let convolve =
                format!(r#"<feConvolveMatrix color-interpolation-filters="sRGB" {more}/>"#);
            compare(&convolve, 1.0, "");
        }
    }
}
