//! CSS Color 4 colour spaces: conversion through XYZ-D65, `color-mix()` interpolation and gamut
//! mapping to sRGB. HSL/HWB keep saturation, lightness, whiteness and blackness in 0–1.

use crate::Rgba;

type M = [[f64; 3]; 3];

const SRGB_XYZ: M = [
    [0.41239079926595934, 0.357584339383878, 0.1804807884018343],
    [0.21263900587151027, 0.715168678767756, 0.07219231536073371],
    [0.01933081871559182, 0.11919477979462598, 0.9505321522496607],
];
const XYZ_SRGB: M = [
    [3.2409699419045226, -1.537383177570094, -0.4986107602930034],
    [-0.9692436362808796, 1.8759675015077202, 0.04155505740717559],
    [
        0.05563007969699366,
        -0.20397695888897652,
        1.0569715142428786,
    ],
];
const P3_XYZ: M = [
    [0.4865709486482162, 0.26566769316909306, 0.1982172852343625],
    [0.2289745640697488, 0.6917385218365064, 0.079286914093745],
    [0.0, 0.04511338185890264, 1.043944368900976],
];
const XYZ_P3: M = [
    [
        2.4934969119414254,
        -0.9313836179191239,
        -0.40271078445071684,
    ],
    [
        -0.8294889695615747,
        1.7626640603183463,
        0.023624685841943577,
    ],
    [
        0.03584583024378447,
        -0.07617238926804182,
        0.9568845240076872,
    ],
];
const A98_XYZ: M = [
    [0.5766690429101305, 0.1855582379065463, 0.1882286462349947],
    [0.29734497525053605, 0.6273635662554661, 0.0752914584939978],
    [0.02703136138641234, 0.07068885253582723, 0.9913375368376388],
];
const XYZ_A98: M = [
    [
        2.0415879038107465,
        -0.5650069742788596,
        -0.34473135077832956,
    ],
    [-0.9692436362808795, 1.8759675015077202, 0.04155505740717557],
    [
        0.013444280632031142,
        -0.11836239223101838,
        1.0151749943912054,
    ],
];
const PRO_XYZ50: M = [
    [0.7977666449006423, 0.13518129740053308, 0.0313477341283922],
    [0.2880748288194013, 0.711835234241873, 0.00008993693872564],
    [0.0, 0.0, 0.8251046025104602],
];
const XYZ50_PRO: M = [
    [
        1.3457868816471583,
        -0.25557208737979464,
        -0.05110186497554526,
    ],
    [-0.5446307051249019, 1.5082477428451468, 0.02052744743642139],
    [0.0, 0.0, 1.2119675456389452],
];
const R2020_XYZ: M = [
    [0.6369580483012914, 0.14461690358620832, 0.1688809751641721],
    [0.2627002120112671, 0.6779980715188708, 0.05930171646986196],
    [0.0, 0.028072693049087428, 1.060985057710791],
];
const XYZ_R2020: M = [
    [1.716651187971268, -0.355670783776392, -0.25336628137366],
    [-0.666684351832489, 1.616481236634939, 0.0157685458139111],
    [0.017639857445311, -0.042770613257809, 0.942103121235474],
];
const D65_D50: M = [
    [
        1.0479297925449969,
        0.022946870601609652,
        -0.05019226628920524,
    ],
    [
        0.02962780877005599,
        0.9904344267538799,
        -0.017073799063418826,
    ],
    [
        -0.009243040646204504,
        0.015055191490298152,
        0.7518742814281371,
    ],
];
const D50_D65: M = [
    [0.955473421488075, -0.02309845494876471, 0.06325924320057072],
    [
        -0.0283697093338637,
        1.0099953980813041,
        0.021041441191917323,
    ],
    [
        0.012314014864481998,
        -0.020507649298898964,
        1.330365926242124,
    ],
];
const XYZ_LMS: M = [
    [0.819022437996703, 0.3619062600528904, -0.1288737815209879],
    [0.0329836539323885, 0.9292868615863434, 0.0361446663506424],
    [0.0481771893596242, 0.2642395317527308, 0.6335478284694309],
];
const LMS_OKLAB: M = [
    [0.210454268309314, 0.7936177747023054, -0.0040720430116193],
    [1.9779985324311684, -2.42859224204858, 0.450593709617411],
    [0.0259040424655478, 0.7827717124575296, -0.8086757549230774],
];
const OKLAB_LMS: M = [
    [1.0, 0.3963377773761749, 0.2158037573099136],
    [1.0, -0.1055613458156586, -0.0638541728258133],
    [1.0, -0.0894841775298119, -1.2914855480194092],
];
const LMS_XYZ: M = [
    [1.2268798758459243, -0.5578149944602171, 0.2813910456659647],
    [-0.0405757452148008, 1.112286803280317, -0.0717110580655164],
    [-0.0763729366746601, -0.4214933324022432, 1.5869240198367816],
];
const D50: [f64; 3] = [0.3457 / 0.3585, 1.0, (1.0 - 0.3457 - 0.3585) / 0.3585];
const EPSILON: f64 = 216.0 / 24389.0;
const KAPPA: f64 = 24389.0 / 27.0;

/// A `color()`/`color-mix()` colour space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSpace {
    Srgb,
    SrgbLinear,
    DisplayP3,
    A98Rgb,
    ProphotoRgb,
    Rec2020,
    XyzD65,
    XyzD50,
    Lab,
    Lch,
    Oklab,
    Oklch,
    Hsl,
    Hwb,
}

const SPACES: [(ColorSpace, &str); 14] = [
    (ColorSpace::Srgb, "srgb"),
    (ColorSpace::SrgbLinear, "srgb-linear"),
    (ColorSpace::DisplayP3, "display-p3"),
    (ColorSpace::A98Rgb, "a98-rgb"),
    (ColorSpace::ProphotoRgb, "prophoto-rgb"),
    (ColorSpace::Rec2020, "rec2020"),
    (ColorSpace::XyzD65, "xyz-d65"),
    (ColorSpace::XyzD50, "xyz-d50"),
    (ColorSpace::Lab, "lab"),
    (ColorSpace::Lch, "lch"),
    (ColorSpace::Oklab, "oklab"),
    (ColorSpace::Oklch, "oklch"),
    (ColorSpace::Hsl, "hsl"),
    (ColorSpace::Hwb, "hwb"),
];

impl ColorSpace {
    /// A lower-case space name; `xyz` is `xyz-d65`.
    pub fn from_name(name: &str) -> Option<ColorSpace> {
        if name == "xyz" {
            return Some(ColorSpace::XyzD65);
        }
        SPACES.iter().find(|(_, n)| *n == name).map(|(s, _)| *s)
    }

    pub fn name(self) -> &'static str {
        SPACES
            .iter()
            .find(|(s, _)| *s == self)
            .map_or("", |(_, n)| n)
    }

    pub fn polar(self) -> bool {
        self.hue().is_some()
    }

    /// Whether `color(<space> …)` takes it: the RGB and XYZ spaces.
    pub fn predefined(self) -> bool {
        !matches!(
            self,
            ColorSpace::Lab
                | ColorSpace::Lch
                | ColorSpace::Oklab
                | ColorSpace::Oklch
                | ColorSpace::Hsl
                | ColorSpace::Hwb
        )
    }

    fn hue(self) -> Option<usize> {
        match self {
            ColorSpace::Hsl | ColorSpace::Hwb => Some(0),
            ColorSpace::Lch | ColorSpace::Oklch => Some(2),
            _ => None,
        }
    }

    // CSS Color 4 analogous components, so a `none` survives conversion.
    fn categories(self) -> [Option<u8>; 3] {
        const R: u8 = 0;
        const G: u8 = 1;
        const B: u8 = 2;
        const L: u8 = 3;
        const OA: u8 = 4;
        const OB: u8 = 5;
        const C: u8 = 6;
        const H: u8 = 7;
        match self {
            ColorSpace::Lab | ColorSpace::Oklab => [Some(L), Some(OA), Some(OB)],
            ColorSpace::Lch | ColorSpace::Oklch => [Some(L), Some(C), Some(H)],
            ColorSpace::Hsl => [Some(H), Some(C), Some(L)],
            ColorSpace::Hwb => [Some(H), None, None],
            _ => [Some(R), Some(G), Some(B)],
        }
    }
}

/// How `color-mix()` interpolates a hue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HueMethod {
    Shorter,
    Longer,
    Increasing,
    Decreasing,
}

impl HueMethod {
    pub fn from_name(name: &str) -> Option<HueMethod> {
        Some(match name {
            "shorter" => HueMethod::Shorter,
            "longer" => HueMethod::Longer,
            "increasing" => HueMethod::Increasing,
            "decreasing" => HueMethod::Decreasing,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            HueMethod::Shorter => "shorter",
            HueMethod::Longer => "longer",
            HueMethod::Increasing => "increasing",
            HueMethod::Decreasing => "decreasing",
        }
    }
}

/// A colour in its own space; `None` is a missing (`none`) component.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Float {
    pub space: ColorSpace,
    pub c: [Option<f64>; 3],
    pub alpha: Option<f64>,
}

fn mul(m: &M, [a, b, c]: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| m[i][0] * a + m[i][1] * b + m[i][2] * c)
}

fn signed(c: f64, f: impl Fn(f64) -> f64) -> f64 {
    if c < 0.0 { -f(-c) } else { f(c) }
}
fn srgb_to_linear(c: f64) -> f64 {
    signed(c, |c| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            libm::pow((c + 0.055) / 1.055, 2.4)
        }
    })
}
fn srgb_from_linear(c: f64) -> f64 {
    signed(c, |c| {
        if c <= 0.0031308 {
            c * 12.92
        } else {
            1.055 * libm::pow(c, 1.0 / 2.4) - 0.055
        }
    })
}
const R2020_A: f64 = 1.09929682680944;
const R2020_B: f64 = 0.018053968510807;

fn to_linear(space: ColorSpace, c: f64) -> f64 {
    match space {
        ColorSpace::A98Rgb => signed(c, |c| libm::pow(c, 563.0 / 256.0)),
        ColorSpace::ProphotoRgb => signed(c, |c| {
            if c <= 16.0 / 512.0 {
                c / 16.0
            } else {
                libm::pow(c, 1.8)
            }
        }),
        ColorSpace::Rec2020 => signed(c, |c| {
            if c < R2020_B * 4.5 {
                c / 4.5
            } else {
                libm::pow((c + R2020_A - 1.0) / R2020_A, 1.0 / 0.45)
            }
        }),
        _ => srgb_to_linear(c),
    }
}
fn from_linear(space: ColorSpace, c: f64) -> f64 {
    match space {
        ColorSpace::A98Rgb => signed(c, |c| libm::pow(c, 256.0 / 563.0)),
        ColorSpace::ProphotoRgb => signed(c, |c| {
            if c >= 1.0 / 512.0 {
                libm::pow(c, 1.0 / 1.8)
            } else {
                16.0 * c
            }
        }),
        ColorSpace::Rec2020 => signed(c, |c| {
            if c > R2020_B {
                R2020_A * libm::pow(c, 0.45) - (R2020_A - 1.0)
            } else {
                4.5 * c
            }
        }),
        _ => srgb_from_linear(c),
    }
}

fn hsl_to_srgb([h, s, l]: [f64; 3]) -> [f64; 3] {
    let h = h.rem_euclid(360.0);
    let f = |n: f64| {
        let k = (n + h / 30.0) % 12.0;
        l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    [f(0.0), f(8.0), f(4.0)]
}
fn srgb_to_hsl([r, g, b]: [f64; 3]) -> [f64; 3] {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((min + max) / 2.0, max - min);
    let (mut h, mut s) = (f64::NAN, 0.0);
    if d != 0.0 {
        s = if l == 0.0 || l == 1.0 {
            0.0
        } else {
            (max - l) / l.min(1.0 - l)
        };
        h = 60.0
            * if max == r {
                (g - b) / d + if g < b { 6.0 } else { 0.0 }
            } else if max == g {
                (b - r) / d + 2.0
            } else {
                (r - g) / d + 4.0
            };
    }
    if s < 0.0 {
        h += 180.0;
        s = -s;
    }
    [h.rem_euclid(360.0), s, l]
}
fn hwb_to_srgb([h, w, b]: [f64; 3]) -> [f64; 3] {
    if w + b >= 1.0 {
        let gray = w / (w + b);
        return [gray; 3];
    }
    hsl_to_srgb([h, 1.0, 0.5]).map(|c| c * (1.0 - w - b) + w)
}
fn srgb_to_hwb(rgb: [f64; 3]) -> [f64; 3] {
    let [h, _, _] = srgb_to_hsl(rgb);
    [
        h,
        rgb[0].min(rgb[1]).min(rgb[2]),
        1.0 - rgb[0].max(rgb[1]).max(rgb[2]),
    ]
}
fn xyz50_to_lab(xyz: [f64; 3]) -> [f64; 3] {
    let [fx, fy, fz] = [0, 1, 2].map(|i| {
        let v = xyz[i] / D50[i];
        if v > EPSILON {
            libm::cbrt(v)
        } else {
            (KAPPA * v + 16.0) / 116.0
        }
    });
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}
fn lab_to_xyz50([l, a, b]: [f64; 3]) -> [f64; 3] {
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (a / 500.0 + fy, fy - b / 200.0);
    let cube = |f: f64| f * f * f;
    let x = if cube(fx) > EPSILON {
        cube(fx)
    } else {
        (116.0 * fx - 16.0) / KAPPA
    };
    let y = if l > KAPPA * EPSILON {
        cube(fy)
    } else {
        l / KAPPA
    };
    let z = if cube(fz) > EPSILON {
        cube(fz)
    } else {
        (116.0 * fz - 16.0) / KAPPA
    };
    [x * D50[0], y * D50[1], z * D50[2]]
}
fn to_polar([l, a, b]: [f64; 3]) -> [f64; 3] {
    [
        l,
        libm::sqrt(a * a + b * b),
        libm::atan2(b, a).to_degrees().rem_euclid(360.0),
    ]
}
fn from_polar([l, c, h]: [f64; 3]) -> [f64; 3] {
    let h = h.to_radians();
    [l, c * libm::cos(h), c * libm::sin(h)]
}
fn xyz_to_oklab(xyz: [f64; 3]) -> [f64; 3] {
    mul(&LMS_OKLAB, mul(&XYZ_LMS, xyz).map(libm::cbrt))
}
fn oklab_to_xyz(lab: [f64; 3]) -> [f64; 3] {
    mul(&LMS_XYZ, mul(&OKLAB_LMS, lab).map(|v| v * v * v))
}

fn to_xyz(space: ColorSpace, c: [f64; 3]) -> [f64; 3] {
    match space {
        ColorSpace::Srgb => mul(&SRGB_XYZ, c.map(srgb_to_linear)),
        ColorSpace::SrgbLinear => mul(&SRGB_XYZ, c),
        ColorSpace::DisplayP3 => mul(&P3_XYZ, c.map(srgb_to_linear)),
        ColorSpace::A98Rgb => mul(&A98_XYZ, c.map(|v| to_linear(space, v))),
        ColorSpace::ProphotoRgb => mul(&D50_D65, mul(&PRO_XYZ50, c.map(|v| to_linear(space, v)))),
        ColorSpace::Rec2020 => mul(&R2020_XYZ, c.map(|v| to_linear(space, v))),
        ColorSpace::XyzD65 => c,
        ColorSpace::XyzD50 => mul(&D50_D65, c),
        ColorSpace::Lab => mul(&D50_D65, lab_to_xyz50(c)),
        ColorSpace::Lch => mul(&D50_D65, lab_to_xyz50(from_polar(c))),
        ColorSpace::Oklab => oklab_to_xyz(c),
        ColorSpace::Oklch => oklab_to_xyz(from_polar(c)),
        ColorSpace::Hsl => to_xyz(ColorSpace::Srgb, hsl_to_srgb(c)),
        ColorSpace::Hwb => to_xyz(ColorSpace::Srgb, hwb_to_srgb(c)),
    }
}
fn from_xyz(space: ColorSpace, x: [f64; 3]) -> [f64; 3] {
    match space {
        ColorSpace::Srgb => mul(&XYZ_SRGB, x).map(srgb_from_linear),
        ColorSpace::SrgbLinear => mul(&XYZ_SRGB, x),
        ColorSpace::DisplayP3 => mul(&XYZ_P3, x).map(srgb_from_linear),
        ColorSpace::A98Rgb => mul(&XYZ_A98, x).map(|v| from_linear(space, v)),
        ColorSpace::ProphotoRgb => mul(&XYZ50_PRO, mul(&D65_D50, x)).map(|v| from_linear(space, v)),
        ColorSpace::Rec2020 => mul(&XYZ_R2020, x).map(|v| from_linear(space, v)),
        ColorSpace::XyzD65 => x,
        ColorSpace::XyzD50 => mul(&D65_D50, x),
        ColorSpace::Lab => xyz50_to_lab(mul(&D65_D50, x)),
        ColorSpace::Lch => to_polar(xyz50_to_lab(mul(&D65_D50, x))),
        ColorSpace::Oklab => xyz_to_oklab(x),
        ColorSpace::Oklch => to_polar(xyz_to_oklab(x)),
        ColorSpace::Hsl => srgb_to_hsl(from_xyz(ColorSpace::Srgb, x)),
        ColorSpace::Hwb => srgb_to_hwb(from_xyz(ColorSpace::Srgb, x)),
    }
}

impl Float {
    pub fn from_rgba(Rgba([r, g, b, a]): Rgba) -> Float {
        let unit = |v: u8| Some(f64::from(v) / 255.0);
        Float {
            space: ColorSpace::Srgb,
            c: [unit(r), unit(g), unit(b)],
            alpha: unit(a),
        }
    }

    fn filled(&self) -> [f64; 3] {
        self.c.map(|v| v.unwrap_or(0.0))
    }

    /// This colour in `space`, missing components carried where the two spaces share them.
    pub fn convert(self, space: ColorSpace) -> Float {
        if self.space == space {
            return self;
        }
        let values = from_xyz(space, to_xyz(self.space, self.filled()));
        let (from, to) = (self.space.categories(), space.categories());
        let mut c = [0, 1, 2].map(|i| {
            let carried = to[i]
                .and_then(|category| from.iter().position(|f| *f == Some(category)))
                .is_some_and(|j| self.c[j].is_none());
            (!carried).then_some(values[i])
        });
        // A hue with no chroma is powerless, so a mix takes the other side's.
        if let Some(index) = space.hue()
            && let Some(hue) = c[index]
        {
            let [_, y, z] = values;
            let chroma = match space {
                ColorSpace::Hwb => 1.0 - y - z,
                ColorSpace::Hsl => y * z.min(1.0 - z),
                ColorSpace::Lch => y / 150.0,
                _ => y / 0.4,
            };
            if chroma.abs() < 1e-4 || hue.is_nan() {
                c[index] = None;
            }
        }
        Float {
            space,
            c,
            alpha: self.alpha,
        }
    }
}

fn fix_hues(a: f64, b: f64, method: HueMethod) -> (f64, f64) {
    let (mut a, mut b) = (a.rem_euclid(360.0), b.rem_euclid(360.0));
    let d = b - a;
    match method {
        HueMethod::Shorter if d > 180.0 => a += 360.0,
        HueMethod::Shorter if d < -180.0 => b += 360.0,
        HueMethod::Longer if d > 0.0 && d < 180.0 => a += 360.0,
        HueMethod::Longer if d > -180.0 && d <= 0.0 => b += 360.0,
        HueMethod::Increasing if d < 0.0 => b += 360.0,
        HueMethod::Decreasing if d > 0.0 => a += 360.0,
        _ => {}
    }
    (a, b)
}

/// `color-mix(in space hue, a p%, b q%)`, `p + q > 0`: premultiplied interpolation as CSS Color 5
/// specifies; a sum under 100 scales the alpha.
pub(crate) fn mix_float(
    space: ColorSpace,
    hue: HueMethod,
    a: Float,
    p: f64,
    b: Float,
    q: f64,
) -> Float {
    let (sum, t) = (p + q, q / (p + q));
    let (a, b) = (a.convert(space), b.convert(space));
    let alpha_a = a.alpha.or(b.alpha).unwrap_or(1.0);
    let alpha_b = b.alpha.or(a.alpha).unwrap_or(1.0);
    let mut ca = [0, 1, 2].map(|i| a.c[i].or(b.c[i]));
    let mut cb = [0, 1, 2].map(|i| b.c[i].or(a.c[i]));
    let hue_index = space.hue();
    if let Some(index) = hue_index
        && let (Some(x), Some(y)) = (ca[index], cb[index])
    {
        let (x, y) = fix_hues(x, y, hue);
        ca[index] = Some(x);
        cb[index] = Some(y);
    }
    let alpha = alpha_a * (1.0 - t) + alpha_b * t;
    let c = [0, 1, 2].map(|i| {
        let (x, y) = (ca[i]?, cb[i]?);
        if Some(i) == hue_index {
            return Some((x * (1.0 - t) + y * t).rem_euclid(360.0));
        }
        let mixed = x * alpha_a * (1.0 - t) + y * alpha_b * t;
        Some(if alpha == 0.0 { mixed } else { mixed / alpha })
    });
    let alpha = (a.alpha.is_some() || b.alpha.is_some()).then(|| alpha * sum.min(100.0) / 100.0);
    Float { space, c, alpha }
}

fn in_gamut(rgb: [f64; 3]) -> bool {
    rgb.iter().all(|v| (-1e-6..=1.0 + 1e-6).contains(v))
}
fn clip(rgb: [f64; 3]) -> [f64; 3] {
    rgb.map(|v| v.clamp(0.0, 1.0))
}
fn delta_eok(rgb: [f64; 3], lch: [f64; 3]) -> f64 {
    let (x, y) = (xyz_to_oklab(to_xyz(ColorSpace::Srgb, rgb)), from_polar(lch));
    let d = [0, 1, 2].map(|i| x[i] - y[i]);
    libm::sqrt(d[0] * d[0] + d[1] * d[1] + d[2] * d[2])
}

/// `color` as sRGB 0–1 inside the gamut, by the CSS Color 4 OKLCH chroma reduction.
fn to_srgb(color: Float) -> [f64; 3] {
    let xyz = to_xyz(color.space, color.filled());
    let rgb = from_xyz(ColorSpace::Srgb, xyz);
    if in_gamut(rgb) {
        return clip(rgb);
    }
    let origin = to_polar(xyz_to_oklab(xyz));
    if origin[0] >= 1.0 {
        return [1.0; 3];
    }
    if origin[0] <= 0.0 {
        return [0.0; 3];
    }
    const JND: f64 = 0.02;
    const EPS: f64 = 0.0001;
    let srgb_of = |lch: [f64; 3]| from_xyz(ColorSpace::Srgb, oklab_to_xyz(from_polar(lch)));
    let mut clipped = clip(srgb_of(origin));
    if delta_eok(clipped, origin) < JND {
        return clipped;
    }
    let (mut min, mut max, mut min_in_gamut) = (0.0, origin[1], true);
    while max - min > EPS {
        let chroma = (min + max) / 2.0;
        let current = [origin[0], chroma, origin[2]];
        let now = srgb_of(current);
        if min_in_gamut && in_gamut(now) {
            min = chroma;
            continue;
        }
        clipped = clip(now);
        let e = delta_eok(clipped, current);
        if e < JND {
            if JND - e < EPS {
                return clipped;
            }
            min_in_gamut = false;
            min = chroma;
        } else {
            max = chroma;
        }
    }
    clipped
}

impl Float {
    /// 8-bit sRGB; a missing alpha is 0, as CSS converts it.
    pub fn rgba(self) -> Rgba {
        let [r, g, b] = to_srgb(self).map(|v| (v * 255.0).round() as u8);
        let alpha = (self.alpha.unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
        Rgba([r, g, b, alpha])
    }
}

/// `color-mix()` of two resolved sRGB colours, for a mix that follows the theme.
pub fn mix_rgba(space: ColorSpace, hue: HueMethod, a: Rgba, p: f64, b: Rgba, q: f64) -> Rgba {
    mix_float(space, hue, Float::from_rgba(a), p, Float::from_rgba(b), q).rgba()
}
