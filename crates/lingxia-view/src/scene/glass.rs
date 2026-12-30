//! Semantic liquid-glass material types, geometry, and hardware quality tiers.

use crate::scene::node::ClipSnapshot;
use kurbo::{BezPath, RoundedRect, RoundedRectRadii, Shape};
use std::sync::atomic::{AtomicBool, Ordering};

static REDUCE_TRANSPARENCY: AtomicBool = AtomicBool::new(false);

/// Record the OS reduce-transparency accessibility switch.
pub fn set_reduce_transparency(enabled: bool) {
    REDUCE_TRANSPARENCY.store(enabled, Ordering::Relaxed);
}

/// Whether the OS asks to reduce transparency.
pub fn reduce_transparency() -> bool {
    REDUCE_TRANSPARENCY.load(Ordering::Relaxed)
}

/// Matches the outer falloff in liquid_glass.wgsl.
pub(crate) fn near([x, y, w, h]: [f32; 4], [px, py]: [f32; 2], scale: f32) -> bool {
    let dx = (x - px).max(px - x - w).max(0.0);
    let dy = (y - py).max(py - y - h).max(0.0);
    dx * dx + dy * dy < (260.0 * scale).powi(2)
}

/// Whether a press at device pixel `p` is on the glass whose bounds these are: its box, and the
/// reach a control smaller than a finger has around it.
pub(crate) fn pressed([x, y, w, h]: [f32; 4], [px, py]: [f32; 2], scale: f32) -> bool {
    let reach = 8.0 * scale;
    (x - reach..=x + w + reach).contains(&px) && (y - reach..=y + h + reach).contains(&py)
}

/// Maximum number of glass shapes merged in a single `LiquidGlassPass` draw.
pub const MAX_GLASS_SHAPES: usize = 8;

/// How glass is drawn: the most the device, the theme and the user's settings let it be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum GlassTier {
    /// A plain fill with no backdrop pass: on the CPU, a GPU that does not afford glass or an
    /// accessibility setting, and where the theme says so.
    Solid = 0,
    /// The whole of it, lit and bent at the edge.
    #[default]
    Liquid = 1,
}

impl GlassTier {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Liquid => "glass",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "solid" => Some(Self::Solid),
            "glass" => Some(Self::Liquid),
            _ => None,
        }
    }
}

/// One rounded-rectangle glass shape in device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassShape {
    /// `[x, y, width, height]` in device pixels.
    pub bounds: [f32; 4],
    /// Per-corner radii `[tl, tr, br, bl]` in device pixels.
    pub radii: [f32; 4],
}

impl GlassShape {
    pub fn new(bounds: [f32; 4], radius: f32) -> Self {
        Self {
            bounds,
            radii: [radius; 4],
        }
    }

    /// A switch's knob floats lower than a toolbar.
    fn lift(&self, scale: f32) -> f32 {
        let half = self.bounds[2].min(self.bounds[3]) / 2.0 / scale;
        ((half - 8.0) / 14.0).clamp(0.35, 1.0)
    }

    pub(crate) fn elevation(
        &self,
        scale: f32,
    ) -> Option<crate::scene::shadow::CornerShadowGeometry> {
        self.shadow(scale).corner_geometry(self.bounds, self.radii)
    }

    /// How far it stands off the page, by its short half: 0 for a control, 1 for a menu or a
    /// dialog, as `raised` in liquid_glass.wgsl.
    fn raised(&self, scale: f32) -> f32 {
        let half = self.bounds[2].min(self.bounds[3]) / 2.0 / scale;
        let t = ((half - 34.0) / 14.0).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// How dark the solid look's shadow is.
    pub(crate) fn elevation_alpha(&self, scale: f32) -> f32 {
        0.06 + 0.08 * self.raised(scale)
    }

    /// A panel's falls as far and as wide as liquid glass's does.
    fn shadow(&self, scale: f32) -> crate::scene::shadow::BoxShadow {
        let (up, lift) = (self.raised(scale), self.lift(scale));
        crate::scene::shadow::BoxShadow {
            offset_x: 0.0,
            offset_y: (4.0 + 4.0 * up) * lift * scale,
            blur: (16.0 + 6.0 * up) * lift * scale,
            spread: 0.0,
            color: String::new(),
        }
    }

    pub fn from_clip(clip: ClipSnapshot) -> Self {
        let radii = match clip.radii {
            Some(r) => [
                r[0][0].min(r[0][1]),
                r[1][0].min(r[1][1]),
                r[2][0].min(r[2][1]),
                r[3][0].min(r[3][1]),
            ],
            None => [clip.radius; 4],
        };
        Self {
            bounds: clip.bounds,
            radii,
        }
    }

    pub fn to_clip(&self) -> ClipSnapshot {
        let [tl, tr, br, bl] = self.radii;
        let uniform = tl == tr && tr == br && br == bl;
        ClipSnapshot {
            bounds: self.bounds,
            radius: if uniform { tl } else { 0.0 },
            radii: if uniform {
                None
            } else {
                Some([[tl, tl], [tr, tr], [br, br], [bl, bl]])
            },
            transform: None,
        }
    }

    pub fn path(&self) -> BezPath {
        let [x, y, w, h] = self.bounds.map(f64::from);
        let [tl, tr, br, bl] = self.radii.map(f64::from);
        RoundedRect::new(x, y, x + w, y + h, RoundedRectRadii::new(tl, tr, br, bl)).to_path(0.1)
    }

    pub fn validate(&self) -> Result<(), String> {
        let valid = self.bounds.iter().all(|n| n.is_finite() && n.abs() <= 1e12)
            && self.bounds[2] >= 0.0
            && self.bounds[3] >= 0.0
            && self
                .radii
                .iter()
                .all(|r| r.is_finite() && (0.0..=1e12).contains(r));
        if !valid {
            return Err("VIEW_COMPOSITE: invalid glass shape".into());
        }
        Ok(())
    }
}

/// Axis-aligned bounding box `[x, y, width, height]` enclosing all non-empty `shapes`.
pub fn union_bounds(shapes: &[GlassShape]) -> Option<[f32; 4]> {
    let mut x0 = f32::INFINITY;
    let mut y0 = f32::INFINITY;
    let mut x1 = f32::NEG_INFINITY;
    let mut y1 = f32::NEG_INFINITY;
    for shape in shapes {
        let [x, y, w, h] = shape.bounds;
        if w <= 0.0 || h <= 0.0 {
            continue;
        }
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x + w);
        y1 = y1.max(y + h);
    }
    if x0 < x1 && y0 < y1 {
        Some([x0, y0, x1 - x0, y1 - y0])
    } else {
        None
    }
}

/// Resolved optical and fallback parameters for a glass layer (device-pixel units).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResolvedGlassMaterial {
    pub mode: GlassTier,
    /// Device pixels per logical unit, independent of authored bevel width.
    pub pixel_scale: f32,
    /// Modal scrims suppress pointer feedback on surfaces behind them.
    pub interactive: bool,
    /// Interior sRGB bounds for foreground ink. A lens without text uses the full range.
    pub text_range: [f32; 2],
    /// Blur standard deviation / radius in device pixels.
    pub blur_radius: f32,
    /// Edge lens refraction strength (`0.0..=1.0`).
    pub refraction: f32,
    /// RGB chromatic dispersion factor (`0.0..=0.5`).
    pub dispersion: f32,
    /// Refractive bevel width in device pixels (`0.0..=128.0`).
    pub edge_width: f32,
    /// Backdrop saturation multiplier (e.g. `1.45`).
    pub saturation: f32,
    /// Tint color in sRGB `0..=1`; `.3` is `tintOpacity`.
    pub tint_color: [f32; 4],
    /// The theme's tint in the other appearance, for glass whose labels are of the other shade.
    pub other_tint: [f32; 4],
    /// Specular Fresnel rim color in sRGB `0..=1`; `.3` is `rimIntensity`.
    pub rim_color: [f32; 4],
    /// Tier 0 solid fallback fill RGBA (`0..=1`, straight alpha).
    pub fallback_fill: [f32; 4],
    /// Tier 0 solid fallback 1px border RGBA (`0..=1`, straight alpha).
    pub fallback_border: [f32; 4],
    /// Host chrome (a tab bar): a lighter shadow and a line along its top and bottom instead of the
    /// lens's own rim.
    pub chrome: bool,
    /// The sliding selected cell, in logical pixels from the chrome capture shape's origin, and how
    /// much of a lens it is, `0..=1`. At rest it is flat and has none.
    pub chrome_lens: Option<[f32; 5]>,
    /// A held thumb's lens: what it passes over stays sharp, drawn in towards the rim, with no tint.
    pub lens: bool,
    pub variant: GlassVariant,
}

/// Which recipe a surface wears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlassVariant {
    Regular,
    Clear,
    Prominent,
}

/// WCAG's contrast for text and for large text and icons. `prominent` holds all its text to the
/// first; `regular` its strongest text, and the second for muted text and icons, as
/// `lingxia_theme::share_over`; `clear` holds everything to the second, for bold labels.
const TEXT_CONTRAST: f64 = 4.5;
const LARGE_CONTRAST: f64 = 3.0;

impl ResolvedGlassMaterial {
    /// Replace the tint of a `prominent` or neutral recipe. A prominent surface keeps the colour
    /// in its solid tier too, over the theme's raised surface where the tint is translucent.
    pub(crate) fn retint(
        &mut self,
        tint: [u8; 4],
        prominent: bool,
        palette: &crate::theme::Palette,
    ) {
        use lingxia_theme::{Rgba, Role, over};
        let [r, g, b, a] = u8_rgba_to_f32(tint);
        self.tint_color = [r, g, b, self.tint_color[3] * a];
        if prominent {
            let ink = tint_ink(tint, palette.role(Role::OnAccent));
            self.text_range = ink_range(Rgba(ink), 4.5);
            let [sr, sg, sb, _] = palette.role(Role::SurfaceRaised);
            let fill = u8_rgba_to_f32(over(Rgba(tint), Rgba([sr, sg, sb, 255])).0);
            self.fallback_fill = fill;
            self.fallback_border = fill;
        }
    }

    /// What the default theme draws, for tests.
    #[cfg(test)]
    pub(crate) fn shipped(variant: &str, dark: bool) -> Self {
        let palette = crate::theme::Palette::builtin(dark);
        resolve_from_theme(variant, dark, false, &palette).unwrap()
    }

    /// Solid glass over `shapes`, in logical pixels, as the compositor draws it: every shadow,
    /// then each fill and its device-pixel hairline.
    pub(crate) fn plain_paints(
        &self,
        shapes: &[GlassShape],
        scale: f32,
        paints: &mut Vec<crate::scene::paint::Paint>,
    ) {
        use crate::scene::paint::Paint;
        let bytes = |c: [f32; 4]| c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        let shapes = || {
            shapes
                .iter()
                .filter(|shape| shape.bounds[2] > 0.0 && shape.bounds[3] > 0.0)
        };
        paints.extend(shapes().map(|shape| Paint::Shadow {
            shadow: shape.shadow(1.0),
            color: [0, 0, 0, (shape.elevation_alpha(1.0) * 255.0).round() as u8],
            bounds: shape.bounds,
            // One radius for all corners; the fill covers what the largest leaves in.
            radius: shape.radii.into_iter().fold(0.0, f32::max),
        }));
        for shape in shapes() {
            let corners = Some(shape.radii.map(|r| [r; 2]));
            paints.push(Paint::Rect {
                color: bytes(self.fallback_fill),
                bounds: shape.bounds,
                radius: shape.radii[0],
                corners,
            });
            paints.push(Paint::Border {
                color: bytes(self.fallback_border),
                bounds: shape.bounds,
                widths: [1.0 / scale; 4],
                radius: shape.radii[0],
                corners,
                style: crate::scene::border::LineStyle::Solid,
            });
        }
    }

    /// The fill and hairline of glass that lies on other glass, which samples nothing: a wash of
    /// its ink as on a tab bar's selected cell, or its solid look where that carries a colour or
    /// the page draws no glass (`shown` is false).
    pub(crate) fn on_glass(&self, shown: bool) -> ([u8; 4], Option<[u8; 4]>) {
        let bytes = |c: [f32; 4]| c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        if self.variant == GlassVariant::Prominent || self.mode == GlassTier::Solid || !shown {
            let line =
                (self.variant != GlassVariant::Prominent).then(|| bytes(self.fallback_border));
            return (bytes(self.fallback_fill), line);
        }
        let dark_ink = self.text_range[0] > 0.0;
        (
            if dark_ink {
                [0, 0, 0, 20]
            } else {
                [255, 255, 255, 36]
            },
            None,
        )
    }

    /// Whether nothing of the page shows through its tint.
    #[cfg(feature = "gpu")]
    pub(crate) fn hides_page(&self) -> bool {
        self.tint_color[3] >= 1.0 && !self.lens && self.chrome_lens.is_none()
    }

    /// The look of glass on a GPU that does not afford it: the theme's fill, letting a
    /// trace of the page through, unblurred: more would show the words under a menu.
    pub(crate) fn plain_fill(&self) -> [f32; 4] {
        let [r, g, b, _] = self.fallback_fill;
        let [floor, ceiling] = self.text_range;
        let (darkest, lightest) = (luminance([floor; 3]), luminance([ceiling; 3]));
        let over = |a: f32, page: f32| luminance([r, g, b].map(|c| c * a + page * (1.0 - a)));
        let alpha = (96..100)
            .map(|step| step as f32 / 100.0)
            .find(|&a| over(a, 0.0) >= darkest && over(a, 1.0) <= lightest)
            .unwrap_or(1.0);
        [r, g, b, alpha]
    }

    pub(crate) fn paint_margin(&self, scale: f32, transform: kurbo::Affine) -> f32 {
        let mut device = *self;
        device.pixel_scale = scale;
        device.edge_width =
            (self.edge_width * scale * transform.as_coeffs()[3] as f32).clamp(0.0, 128.0);
        f32::from(device.refraction_margin())
    }

    /// Outward pixel margin required around the glass bounds so refraction does not sample outside.
    pub fn refraction_margin(&self) -> u16 {
        (self.edge_width * self.refraction)
            // A panel's shadow is gone 28 logical units out.
            .max(28.0 * self.pixel_scale)
            .ceil() as u16
    }

    pub fn validate(&self) -> Result<(), String> {
        let valid = self.pixel_scale.is_finite()
            && self.pixel_scale > 0.0
            && self.chrome_lens.is_none_or(|rect| {
                self.chrome
                    && rect.iter().all(|v| (v * self.pixel_scale).is_finite())
                    && rect[2] > 0.0
                    && rect[3] > 0.0
            })
            && (0.0..=1.0).contains(&self.text_range[0])
            && (self.text_range[0]..=1.0).contains(&self.text_range[1])
            && self.blur_radius.is_finite()
            && (0.0..=256.0).contains(&self.blur_radius)
            && self.refraction.is_finite()
            && (0.0..=1.0).contains(&self.refraction)
            && self.dispersion.is_finite()
            && (0.0..=0.5).contains(&self.dispersion)
            && self.edge_width.is_finite()
            && (0.0..=128.0).contains(&self.edge_width)
            && self.saturation.is_finite()
            && (0.0..=4.0).contains(&self.saturation)
            && self
                .tint_color
                .iter()
                .chain(self.rim_color.iter())
                .chain(self.fallback_fill.iter())
                .chain(self.fallback_border.iter())
                .all(|c| c.is_finite() && (0.0..=1.0).contains(c));
        if !valid {
            return Err("VIEW_COMPOSITE: invalid glass material".into());
        }
        Ok(())
    }
}

/// WCAG luminance of an opaque sRGB colour.
fn luminance(rgb: [f32; 3]) -> f64 {
    let [r, g, b] = rgb.map(|c| {
        let c = f64::from(c);
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn u8_rgba_to_f32([r, g, b, a]: [u8; 4]) -> [f32; 4] {
    [
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        f32::from(a) / 255.0,
    ]
}

/// Collect actual ink on one optical surface, including a merged group.
/// A single backdrop cannot satisfy opposite polarities at the same pixel.
#[derive(Default)]
pub(crate) struct Foreground {
    dark: Option<f32>,
    light: Option<f32>,
    /// The same with every ink held only to the contrast of large text.
    dark_large: Option<f32>,
    light_large: Option<f32>,
    /// The bound of the strongest text alone, at the contrast of text.
    dark_text: Option<f32>,
    light_text: Option<f32>,
}

impl Foreground {
    pub(crate) fn collect(&mut self, paints: &[crate::scene::paint::Paint]) {
        use crate::scene::paint::Paint;
        for paint in paints {
            match paint {
                Paint::Text {
                    color,
                    gradient: None,
                    ..
                } => self.include(*color, TEXT_CONTRAST),
                Paint::Vector {
                    color,
                    gradient: None,
                    ..
                } => self.include(*color, LARGE_CONTRAST),
                _ => {}
            }
        }
    }

    pub(crate) fn mixed(&self) -> bool {
        self.dark.is_some() && self.light.is_some()
    }

    fn include(&mut self, color: [u8; 4], ratio: f64) {
        if color[3] != 255 {
            return;
        }
        let ink = lingxia_theme::Rgba(color);
        let [floor, ceiling] = ink_range(ink, ratio);
        let [floor_large, ceiling_large] = ink_range(ink, LARGE_CONTRAST);
        if floor > 0.0 {
            self.dark = Some(self.dark.unwrap_or(0.0).max(floor));
            self.dark_large = Some(self.dark_large.unwrap_or(0.0).max(floor_large));
            if ratio >= TEXT_CONTRAST {
                self.dark_text = Some(self.dark_text.unwrap_or(1.0).min(floor));
            }
        } else {
            self.light = Some(self.light.unwrap_or(1.0).min(ceiling));
            self.light_large = Some(self.light_large.unwrap_or(1.0).min(ceiling_large));
            if ratio >= TEXT_CONTRAST {
                self.light_text = Some(self.light_text.unwrap_or(0.0).max(ceiling));
            }
        }
    }

    pub(crate) fn apply(&self, material: &mut ResolvedGlassMaterial) {
        let dark_ink = material.text_range[0] > 0.0;
        let (dark, light) = match material.variant {
            GlassVariant::Prominent => (self.dark, self.light),
            GlassVariant::Regular => (
                self.dark_large
                    .map(|lo| lo.max(self.dark_text.unwrap_or(0.0))),
                self.light_large
                    .map(|hi| hi.min(self.light_text.unwrap_or(1.0))),
            ),
            GlassVariant::Clear => (self.dark_large, self.light_large),
        };
        let range = match (dark, light) {
            (None, None) => return,
            (Some(lo), Some(hi)) if lo <= hi => [lo, hi],
            (Some(lo), Some(_)) if dark_ink => [lo, 1.0],
            (_, Some(hi)) => [0.0, hi],
            (Some(lo), None) => [lo, 1.0],
        };
        // White media controls take the dark glass even in light appearance. A chromatic tint stays,
        // and `clear` is one recipe under either ink.
        if material.variant == GlassVariant::Regular && dark_ink != (range[0] > 0.0) {
            let [r, g, b, _] = material.tint_color;
            if r.max(g).max(b) - r.min(g).min(b) <= 2.0 / 255.0 {
                std::mem::swap(&mut material.tint_color, &mut material.other_tint);
            }
        }
        material.text_range = range;
        // An opaque fill that already reads keeps its colour: an accent under white ink exceeds
        // the bound in one channel only. It needs none of the range's rounding margin.
        let [r, g, b, _] = material.fallback_fill;
        let l = luminance([r, g, b]);
        let margin = 1.0 / 255.0;
        if l < luminance([(range[0] - margin).max(0.0); 3])
            || l > luminance([(range[1] + margin).min(1.0); 3])
        {
            if dark_ink != (range[0] > 0.0) {
                material.fallback_fill[..3].fill(if dark_ink { 0.0 } else { 1.0 });
            }
            for channel in &mut material.fallback_fill[..3] {
                *channel = channel.clamp(range[0], range[1]);
            }
        }
    }
}

// Leave one code value for rounding to 8-bit pixels.
fn ink_range(ink: lingxia_theme::Rgba, ratio: f64) -> [f32; 2] {
    let encode = |linear: f64| {
        if linear <= 0.0031308 {
            (12.92 * linear) as f32
        } else {
            (1.055 * linear.powf(1.0 / 2.4) - 0.055) as f32
        }
    };
    let l = ink.luminance() + 0.05;
    if 1.05 / l >= l / 0.05 {
        [(encode(ratio * l - 0.05) + 1.0 / 255.0).min(1.0), 1.0]
    } else {
        [0.0, (encode(l / ratio - 0.05) - 1.0 / 255.0).max(0.0)]
    }
}

/// The ink an explicit `glassTint` carries where the author asked for `on-accent`: that role while
/// it reads on the tint, else black or white, one of which always does.
pub(crate) fn tint_ink(tint: [u8; 4], on_accent: [u8; 4]) -> [u8; 4] {
    use lingxia_theme::{Rgba, contrast};
    let [r, g, b, _] = tint;
    let fill = Rgba([r, g, b, 255]);
    if contrast(Rgba(on_accent), fill) >= 4.5 {
        on_accent
    } else if contrast(Rgba([255; 4]), fill) >= contrast(Rgba([0, 0, 0, 255]), fill) {
        [255; 4]
    } else {
        [0, 0, 0, 255]
    }
}

/// The interior range that keeps a host tab bar's items, which draw in opaque `text`, at 4.5:1. The
/// selected one's accent is not held: a light bar over a dark page would have to be nearly solid
/// for 3:1, and its pill marks it too.
pub(crate) fn tab_bar_ink_range(palette: &crate::theme::Palette) -> [f32; 2] {
    let [r, g, b, _] = palette.role(lingxia_theme::Role::Text);
    ink_range(lingxia_theme::Rgba([r, g, b, 255]), TEXT_CONTRAST)
}

/// What one appearance lays over the page.
struct Tone {
    /// `None` follows the accent.
    tint: Option<[u8; 3]>,
    tint_opacity: f32,
    fallback_border: lingxia_theme::Role,
}

/// The optics of one variant, in logical pixels.
struct Recipe {
    blur_radius: f32,
    refraction: f32,
    dispersion: f32,
    edge_width: f32,
    saturation: f32,
    rim_intensity: f32,
    fallback_fill: lingxia_theme::Role,
    light: Tone,
    dark: Tone,
}

/// Measured from the system's glass on iOS 27.
const REGULAR: Recipe = Recipe {
    blur_radius: 7.0,
    refraction: 0.28,
    dispersion: 0.04,
    edge_width: 18.0,
    saturation: 1.6,
    rim_intensity: 0.62,
    fallback_fill: lingxia_theme::Role::SurfaceRaised,
    light: Tone {
        tint: Some([255; 3]),
        tint_opacity: 0.52,
        fallback_border: lingxia_theme::Role::Line,
    },
    dark: Tone {
        tint: Some([80; 3]),
        tint_opacity: 0.4,
        fallback_border: lingxia_theme::Role::LineStrong,
    },
};

/// Under either ink one recipe, and most of the page shows.
const CLEAR: Recipe = Recipe {
    blur_radius: 3.0,
    refraction: 0.32,
    dispersion: 0.045,
    edge_width: 16.0,
    saturation: 1.2,
    rim_intensity: 0.68,
    fallback_fill: lingxia_theme::Role::SurfaceRaised,
    light: Tone {
        tint: Some([255; 3]),
        tint_opacity: 0.1,
        fallback_border: lingxia_theme::Role::Line,
    },
    dark: Tone {
        tint: Some([255; 3]),
        tint_opacity: 0.1,
        fallback_border: lingxia_theme::Role::LineStrong,
    },
};

/// The accent, opaque.
const PROMINENT: Recipe = Recipe {
    blur_radius: 16.0,
    refraction: 0.3,
    dispersion: 0.035,
    edge_width: 18.0,
    saturation: 1.48,
    rim_intensity: 0.68,
    fallback_fill: lingxia_theme::Role::Accent,
    light: ACCENT_TONE,
    dark: ACCENT_TONE,
};

const ACCENT_TONE: Tone = Tone {
    tint: None,
    tint_opacity: 1.0,
    fallback_border: lingxia_theme::Role::Accent,
};

/// The recipe of a glass variant (`"regular" | "clear" | "prominent"`) in `palette`'s colors.
pub fn resolve_from_theme(
    variant: &str,
    dark: bool,
    high_contrast: bool,
    palette: &crate::theme::Palette,
) -> Option<ResolvedGlassMaterial> {
    use lingxia_theme::Role;
    let (variant, recipe, ink, ratio) = match variant {
        "regular" => (GlassVariant::Regular, &REGULAR, Role::Text, TEXT_CONTRAST),
        "clear" => (GlassVariant::Clear, &CLEAR, Role::Text, LARGE_CONTRAST),
        "prominent" => (
            GlassVariant::Prominent,
            &PROMINENT,
            Role::OnAccent,
            TEXT_CONTRAST,
        ),
        _ => return None,
    };
    let (tone, other) = if dark {
        (&recipe.dark, &recipe.light)
    } else {
        (&recipe.light, &recipe.dark)
    };
    let mode = if high_contrast || palette.high_contrast() || palette.solid_glass() {
        GlassTier::Solid
    } else {
        GlassTier::Liquid
    };
    let tint = |tone: &Tone| {
        let [r, g, b] = tone.tint.unwrap_or_else(|| {
            let [r, g, b, _] = palette.role(Role::Accent);
            [r, g, b]
        });
        let [r, g, b, _] = u8_rgba_to_f32([r, g, b, 255]);
        [r, g, b, tone.tint_opacity]
    };
    let mut fallback_fill = u8_rgba_to_f32(palette.role(recipe.fallback_fill));
    fallback_fill[3] = 1.0;
    Some(ResolvedGlassMaterial {
        mode,
        text_range: ink_range(lingxia_theme::Rgba(palette.role(ink)), ratio),
        pixel_scale: 1.0,
        interactive: true,
        blur_radius: recipe.blur_radius,
        refraction: recipe.refraction,
        dispersion: recipe.dispersion,
        edge_width: recipe.edge_width,
        saturation: recipe.saturation,
        tint_color: tint(tone),
        other_tint: tint(other),
        rim_color: [1.0, 1.0, 1.0, recipe.rim_intensity],
        fallback_fill,
        fallback_border: u8_rgba_to_f32(palette.role(tone.fallback_border)),
        chrome: false,
        chrome_lens: None,
        lens: false,
        variant,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIGHT_TINT: [f32; 4] = [1.0, 1.0, 1.0, 0.52];
    const DARK_TINT: [f32; 4] = [80.0 / 255.0, 80.0 / 255.0, 80.0 / 255.0, 0.4];

    #[test]
    fn a_theme_that_turns_glass_off_leaves_a_plain_fill() {
        let solid = serde_json::from_value(serde_json::json!({
            "name": "a", "version": 1, "glass": "solid"
        }))
        .unwrap();
        let theme = lingxia_theme::resolve(
            &lingxia_theme::complete(solid),
            &lingxia_theme::Prefs::default(),
        )
        .unwrap();
        let palette = crate::theme::Palette::from_theme(&theme);
        for variant in ["regular", "clear", "prominent"] {
            let glass = resolve_from_theme(variant, false, false, &palette).unwrap();
            assert_eq!(glass.mode, GlassTier::Solid, "{variant}");
        }
    }

    #[test]
    fn media_ink_controls_the_veil_and_fallback() {
        let mut material = ResolvedGlassMaterial::shipped("clear", false);
        let mut foreground = Foreground::default();
        foreground.include([255; 4], 4.5);
        foreground.include([0, 0, 0, 128], 4.5);
        foreground.apply(&mut material);
        // Clear is one recipe under either ink; regular glass turns to its dark one.
        assert_eq!(material.tint_color, [1.0, 1.0, 1.0, 0.1]);
        assert_eq!(material.fallback_fill[0], 0.0);
        let mut regular = ResolvedGlassMaterial::shipped("regular", false);
        foreground.apply(&mut regular);
        assert_eq!(regular.tint_color, DARK_TINT);
        // Bold labels on clear keep 3:1, any text on regular 4.5:1.
        assert!(material.text_range[0] == 0.0 && (0.55..0.6).contains(&material.text_range[1]));
        assert!(regular.text_range[0] == 0.0 && (0.45..0.47).contains(&regular.text_range[1]));
    }

    #[test]
    fn plain_glass_lets_the_page_through_only_as_far_as_its_ink_reads() {
        let mut material = ResolvedGlassMaterial {
            fallback_fill: [1.0; 4],
            text_range: [0.46, 1.0],
            ..ResolvedGlassMaterial::shipped("regular", false)
        };
        assert_eq!(material.plain_fill(), [1.0, 1.0, 1.0, 0.96]);
        // White ink on a fill already at its bound leaves nothing to let through.
        material.fallback_fill = [0.46, 0.46, 0.46, 1.0];
        material.text_range = [0.0, 0.46];
        assert_eq!(material.plain_fill()[3], 1.0);
    }

    #[test]
    fn white_ink_keeps_a_prominent_hue_while_constraining_the_backdrop() {
        let mut material = ResolvedGlassMaterial {
            tint_color: [0.0, 0.48, 1.0, 0.42],
            ..ResolvedGlassMaterial::shipped("prominent", false)
        };
        let accent = material.tint_color;
        let mut foreground = Foreground::default();
        foreground.include([255; 4], 4.5);
        foreground.apply(&mut material);
        assert_eq!(material.tint_color, accent);
    }

    #[test]
    fn the_default_recipes_are_the_systems_and_meet_their_own_contrast() {
        for (dark, tint) in [(false, LIGHT_TINT), (true, DARK_TINT)] {
            let palette = crate::theme::Palette::builtin(dark);
            let regular = resolve_from_theme("regular", dark, false, &palette).unwrap();
            assert_eq!(regular.tint_color, tint);
            let clear = resolve_from_theme("clear", dark, false, &palette).unwrap();
            assert_eq!(clear.tint_color, [1.0, 1.0, 1.0, 0.1]);
            // Over the page of the other polarity: black under light glass hardly needs the guard.
            let over = |page: f32| tint[0] * tint[3] + page * (1.0 - tint[3]);
            if !dark {
                assert!(over(0.0) > regular.text_range[0] - 0.02);
            }
        }
    }

    /// The guard holds the page behind glass within `text_range`, so its bound is the worst ground
    /// any page can give a label.
    #[test]
    fn regular_glass_keeps_its_labels_readable_over_the_worst_page() {
        use lingxia_theme::{Rgba, Role, contrast};
        // A host's own theme, with less contrast in its text than the default one.
        let own = |dark: bool| {
            let pack = serde_json::from_value(serde_json::json!({
                "name": "a", "version": 1, "accent": { "seed": "#0066cc", "derive": true },
                "appearance": {
                    "light": { "text": "#3b4250", "text-muted": "#596579" },
                    "dark": { "text": "#c9cdd6", "text-muted": "#9aa3b5" }
                }
            }))
            .unwrap();
            let prefs = lingxia_theme::Prefs {
                appearance: if dark {
                    lingxia_theme::Appearance::Dark
                } else {
                    lingxia_theme::Appearance::Light
                },
                ..Default::default()
            };
            let theme = lingxia_theme::resolve(&lingxia_theme::complete(pack), &prefs).unwrap();
            crate::theme::Palette::from_theme(&theme)
        };
        let builtin = crate::theme::Palette::builtin;
        for (dark, palette) in [
            (false, builtin(false)),
            (true, builtin(true)),
            (false, own(false)),
            (true, own(true)),
        ] {
            let role = |role| palette.role(role);
            let worst = |variant: &str, inks: &[(Role, f64)]| {
                let mut material = resolve_from_theme(variant, dark, false, &palette).unwrap();
                let mut foreground = Foreground::default();
                for &(ink, ratio) in inks {
                    foreground.include(role(ink), ratio);
                }
                foreground.apply(&mut material);
                let bound = (material.text_range[usize::from(dark)] * 255.0).round() as u8;
                Rgba([bound, bound, bound, 255])
            };
            let label = (Role::Text, TEXT_CONTRAST);
            let caption = (Role::TextMuted, TEXT_CONTRAST);
            let icon = (Role::TextMuted, LARGE_CONTRAST);
            let reads = |ink, ground| contrast(Rgba(role(ink)), ground);
            for inks in [&[][..], &[label], &[label, icon], &[label, caption]] {
                let ground = worst("regular", inks);
                assert!(reads(Role::Text, ground) >= 4.5, "dark {dark}: {inks:?}");
                if inks.len() > 1 {
                    assert!(
                        reads(Role::TextMuted, ground) >= 3.0,
                        "dark {dark}: {inks:?}"
                    );
                }
            }
            // A caption alone is the label.
            assert!(reads(Role::TextMuted, worst("regular", &[caption])) >= 4.5);
            assert!(reads(Role::Text, worst("clear", &[label])) >= 3.0);
            let bar = tab_bar_ink_range(&palette)[usize::from(dark)];
            let bar = [(bar * 255.0).round() as u8; 3];
            assert!(reads(Role::Text, Rgba([bar[0], bar[1], bar[2], 255])) >= 4.5);
        }
    }

    #[test]
    fn compatible_inks_share_the_intersection_on_a_single_surface() {
        let mut material = ResolvedGlassMaterial::shipped("regular", false);
        let mut foreground = Foreground::default();
        foreground.include([255; 4], 3.0);
        foreground.include([0, 0, 0, 255], 4.5);
        foreground.apply(&mut material);
        let [lo, hi] = material.text_range;
        assert!(lo > 0.3 && hi < 0.59 && hi > lo);
    }

    #[test]
    fn mixed_ink_preserves_the_theme_polarity_and_protects_muted_labels() {
        let mut material = ResolvedGlassMaterial::shipped("regular", false);
        let mut foreground = Foreground::default();
        foreground.include([255; 4], 3.0);
        foreground.include([95, 95, 95, 255], 4.5);
        foreground.include([0, 0, 0, 255], 4.5);
        foreground.apply(&mut material);
        assert!(material.text_range[0] > 0.6);
        assert_eq!(material.text_range[1], 1.0);
    }

    #[test]
    fn prominent_follows_the_active_accent() {
        for dark in [false, true] {
            let palette = crate::theme::Palette::builtin(dark);
            let glass = resolve_from_theme("prominent", dark, false, &palette).unwrap();
            let accent = u8_rgba_to_f32(palette.role(lingxia_theme::Role::Accent));
            assert_eq!(glass.tint_color[..3], accent[..3]);
        }
    }

    #[test]
    fn prominent_keeps_the_accent_solid_and_moves_only_for_an_ink_that_fails() {
        use lingxia_theme::{Rgba, Role, contrast};
        for dark in [false, true] {
            let palette = crate::theme::Palette::builtin(dark);
            let accent = u8_rgba_to_f32(palette.role(Role::Accent));
            let apply = |ink: Role| {
                let mut material = resolve_from_theme("prominent", dark, false, &palette).unwrap();
                let mut foreground = Foreground::default();
                foreground.include(palette.role(ink), 4.5);
                foreground.apply(&mut material);
                let fill = material.fallback_fill.map(|c| (c * 255.0).round() as u8);
                assert!(
                    contrast(Rgba(palette.role(ink)), Rgba(fill)) >= 4.5,
                    "{ink:?}"
                );
                material
            };
            assert_eq!(apply(Role::OnAccent).fallback_fill, accent);
            assert_ne!(apply(Role::TextMuted).fallback_fill, accent);
        }
    }

    #[test]
    fn a_custom_tint_gets_an_ink_that_reads_at_any_lightness() {
        use lingxia_theme::{Rgba, Role, contrast};
        for dark in [false, true] {
            let palette = crate::theme::Palette::builtin(dark);
            let on_accent = palette.role(Role::OnAccent);
            for v in 0..=255u8 {
                for tint in [
                    [v, v, v, 255],
                    [v, 0, 0, 255],
                    [255, v, 0, 255],
                    [0, v, 255, 255],
                ] {
                    let ink = tint_ink(tint, on_accent);
                    assert!(contrast(Rgba(ink), Rgba(tint)) >= 4.5, "{tint:?}");
                    let mut material =
                        resolve_from_theme("prominent", dark, false, &palette).unwrap();
                    material.retint(tint, true, &palette);
                    let mut foreground = Foreground::default();
                    foreground.include(ink, 4.5);
                    foreground.apply(&mut material);
                    let fill = material.fallback_fill.map(|c| (c * 255.0).round() as u8);
                    assert_eq!(fill, tint);
                }
            }
        }
    }
}
