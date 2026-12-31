//! A `<canvas>` drawing: the recorded op stream, decoded and checked once into paths in
//! content-box points. Op codes match the runtime's recorder. Drawings travel beside the frame,
//! keyed by canvas id, so a new drawing repaints its canvas without a render or a layout.
use crate::protocol::{Record, field, limits, tag};
use kurbo::{
    Affine, Arc as ArcSegment, BezPath, Cap, Circle, Join, PathEl, Point, Rect, RoundedRect, Shape,
    Stroke,
};
use peniko::Fill;
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::sync::Arc;

const SAVE: u64 = 0;
const RESTORE: u64 = 1;
const TRANSFORM: u64 = 2;
const SET_TRANSFORM: u64 = 3;
const ALPHA: u64 = 4;
const FILL_STYLE: u64 = 5;
const STROKE_STYLE: u64 = 6;
const LINE_WIDTH: u64 = 7;
const LINE_CAP: u64 = 8;
const LINE_JOIN: u64 = 9;
const LINE_DASH: u64 = 10;
const BEGIN_PATH: u64 = 11;
const MOVE: u64 = 12;
const LINE: u64 = 13;
const QUAD: u64 = 14;
const CUBIC: u64 = 15;
const ARC: u64 = 16;
const RECT: u64 = 17;
const ROUND_RECT: u64 = 18;
const CLOSE: u64 = 19;
const FILL: u64 = 20;
const STROKE: u64 = 21;
const CLIP: u64 = 22;
const FILL_RECT: u64 = 23;
const STROKE_RECT: u64 = 24;
const POINTS: u64 = 25;
const RECTS: u64 = 26;
const ELLIPSE: u64 = 27;
const ARC_TO: u64 = 28;
const MITER_LIMIT: u64 = 29;
const CLEAR_RECT: u64 = 30;
const GRADIENT: u64 = 31;
const FILL_GRADIENT: u64 = 32;
const STROKE_GRADIENT: u64 = 33;
const FONT: u64 = 34;
const TEXT_ALIGN: u64 = 35;
const TEXT_BASELINE: u64 = 36;
const DIRECTION: u64 = 37;
const FILL_TEXT: u64 = 38;
const STROKE_TEXT: u64 = 39;
const DRAW_IMAGE: u64 = 40;
const SMOOTHING: u64 = 41;
const FILL_RGBA: u64 = 42;
const STROKE_RGBA: u64 = 43;
const COMPOSITE: u64 = 44;
const PATH: u64 = 45;
const FILL_PATH: u64 = 46;
const STROKE_PATH: u64 = 47;
const CLIP_PATH: u64 = 48;
const LINES: u64 = 49;
const RESET: u64 = 50;
const TEXT_STYLE: u64 = 51;
const SHADOW_STYLE: u64 = 52;
const SHADOW_RGBA: u64 = 53;
const SHADOW: u64 = 54;
const FILTER: u64 = 55;
const PATTERN: u64 = 56;
const FILL_PATTERN: u64 = 57;
const STROKE_PATTERN: u64 = 58;
const PUT_IMAGE: u64 = 59;
const DRAW_BITMAP: u64 = 60;
const BITMAP_PATTERN: u64 = 61;
/// The highest op code.
const LAST_OP: u64 = BITMAP_PATTERN;
/// Functions one `filter` value draws, each a layer.
const FILTER_STEPS: usize = 8;
const BLUR_MAX: f64 = 1e3;

/// `globalCompositeOperation` in the runtime's order: `source-over` is 0.
pub(crate) const COMPOSITES: usize = 27;
pub(crate) const DESTINATION_OUT: u8 = 6;

/// The blend a composite draws with, and whether the standard applies it to the whole canvas
/// (`source-in`, `source-out`, `destination-in`, `destination-atop`, `copy`) rather than the shape.
pub(crate) fn composite(mode: u8) -> (peniko::BlendMode, bool) {
    use peniko::{BlendMode, Compose as C, Mix as M};
    let compose = [
        C::SrcOver,
        C::SrcIn,
        C::SrcOut,
        C::SrcAtop,
        C::DestOver,
        C::DestIn,
        C::DestOut,
        C::DestAtop,
        C::Plus,
        C::Copy,
        C::Xor,
    ];
    let mix = [
        M::Multiply,
        M::Screen,
        M::Overlay,
        M::Darken,
        M::Lighten,
        M::ColorDodge,
        M::ColorBurn,
        M::HardLight,
        M::SoftLight,
        M::Difference,
        M::Exclusion,
        M::Hue,
        M::Saturation,
        M::Color,
        M::Luminosity,
    ];
    let mode = usize::from(mode);
    let blend = match (compose.get(mode), mix.get(mode.wrapping_sub(compose.len()))) {
        (Some(compose), _) => BlendMode::new(M::Normal, *compose),
        (None, Some(mix)) => BlendMode::new(*mix, C::SrcOver),
        _ => BlendMode::new(M::Normal, C::PlusLighter),
    };
    (blend, matches!(mode, 1 | 2 | 5 | 7 | 9))
}

/// Largest coordinate, transform entry or angle the stream carries.
const COORD: f64 = 1e7;
const SAVE_DEPTH: usize = 64;
const DASHES: usize = 16;
const GRADIENT_STOPS: usize = 64;
const FONT_SIZE_MAX: f64 = 1e4;
const LINE_WIDTH_MAX: f64 = 1e4;
const RADIUS_MAX: f64 = 1e4;
const SPACING_MAX: f64 = 1e4;
const TOLERANCE: f64 = 0.1;
/// Largest scale or skew a transform reaches; it keeps flattened curves bounded.
const SCALE_MAX: f64 = 1e4;
/// Device pixels per point the flattening estimate assumes, past every common screen.
const DEVICE_SCALE: f64 = 4.0;
/// The renderers' flattening tolerance, in device pixels.
const FLATTEN_TOLERANCE: f64 = 0.25;

/// What a fill or stroke paints with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ink {
    /// A colour-table slot; `None` is `currentColor`.
    Color(Option<usize>),
    /// A fixed colour the stream carries inline.
    Rgba([u8; 4]),
    /// One of the drawing's gradients, placed by `transform` in the item's path space.
    Gradient { index: usize, transform: Affine },
    /// One of the drawing's patterns, placed by `transform` in the item's path space.
    Pattern { index: usize, transform: Affine },
}

/// What an image or a pattern draws: one of the drawing's sources, which the image pipeline
/// loads, or pixels it holds from a bitmap or canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Src {
    Named(usize),
    Held(usize),
}

/// `createPattern`: an image of the drawing's sources, its repetition (`repeat`, `repeat-x`,
/// `repeat-y`, `no-repeat`) and its own transform in the user space of the fill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pattern {
    pub src: Src,
    pub repeat: u8,
    pub matrix: Affine,
}

/// A shadow as the standard draws it: blurred by `sigma` (half of `shadowBlur`), moved by
/// `offset`, both in canvas points whatever the transform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shadow {
    pub ink: Ink,
    pub sigma: f64,
    pub offset: [f64; 2],
}

/// One function of a `filter` list, in canvas points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Step {
    Blur(f64),
    Opacity(f32),
    DropShadow(Shadow),
}

/// The shadow and filter the items after an `Item::Effects` draw with.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Effects {
    pub shadow: Option<Shadow>,
    pub filter: Arc<[Step]>,
}

impl Effects {
    /// How far the effects reach past what an item covers, in canvas points.
    pub(crate) fn reach(&self) -> f64 {
        let spread = |shadow: &Shadow| {
            shadow.sigma * 3.0 + shadow.offset[0].abs().max(shadow.offset[1].abs())
        };
        let filtered: f64 = self
            .filter
            .iter()
            .map(|step| match step {
                Step::Blur(sigma) => sigma * 3.0,
                Step::Opacity(_) => 0.0,
                Step::DropShadow(shadow) => spread(shadow),
            })
            .sum();
        filtered + self.shadow.as_ref().map_or(0.0, spread)
    }
}

/// A gradient's geometry, in the user space of the fill or stroke that paints with it.
#[derive(Clone, Copy, Debug)]
enum Geometry {
    Linear([f64; 4]),
    Radial([f64; 6]),
    Conic([f64; 3]),
}

/// A gradient stop's colour: a colour-table slot, or a fixed colour carried inline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum StopColor {
    Slot(usize),
    Rgba([u8; 4]),
}

/// A gradient as recorded: its geometry and its stops, sorted.
#[derive(Debug)]
pub(crate) struct Gradient {
    geometry: Geometry,
    stops: Vec<(f32, StopColor)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Slant {
    Normal,
    Italic,
    /// An oblique angle in degrees.
    Oblique(f32),
}

/// A font as the context's `font` sets it, resolved to pixels. A px size is fixed; an em, rem
/// or % size resolved against the `<canvas>` element, so it follows the system text scale.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Font {
    pub size: f32,
    pub weight: f32,
    pub slant: Slant,
    /// Declared family names, in order, then the generic the list falls back to.
    pub families: Vec<Arc<str>>,
    pub generic: crate::text::style::Family,
    /// Spacing in pixels, resolved from `letterSpacing` and `wordSpacing`.
    pub letter_spacing: f32,
    pub word_spacing: f32,
    pub kerning: bool,
    /// `fontStretch` as a width ratio, 1 normal.
    pub width: f32,
    /// `fontVariantCaps` in the runtime's order, 0 normal.
    pub caps: u8,
}

impl Default for Font {
    // The context's default, `10px sans-serif`.
    fn default() -> Self {
        Self {
            size: 10.0,
            weight: 400.0,
            slant: Slant::Normal,
            families: Vec::new(),
            generic: crate::text::style::Family::Sans,
            letter_spacing: 0.0,
            word_spacing: 0.0,
            kerning: true,
            width: 1.0,
            caps: 0,
        }
    }
}

/// The text settings beside `font`, as the stream sets them: spacings in their units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TextStyle {
    pub letter_spacing: (f32, u8),
    pub word_spacing: (f32, u8),
    pub kerning: bool,
    pub width: f32,
    pub caps: u8,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            letter_spacing: (0.0, 0),
            word_spacing: (0.0, 0),
            kerning: true,
            width: 1.0,
            caps: 0,
        }
    }
}

impl TextStyle {
    /// `font` with these settings, an `em` spacing following its size.
    pub(crate) fn apply(&self, font: &Font, base: FontBase) -> Font {
        let px = |(value, unit): (f32, u8)| match unit {
            0 => value,
            1 => value * font.size,
            _ => value * base.rem,
        };
        Font {
            letter_spacing: px(self.letter_spacing),
            word_spacing: px(self.word_spacing),
            kerning: self.kerning,
            width: self.width,
            caps: self.caps,
            ..font.clone()
        }
    }
}

/// What a relative font size resolves against: the `<canvas>` element's font size after the
/// text scale, and the root size (16px) after it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FontBase {
    pub em: f32,
    pub rem: f32,
}

impl Default for FontBase {
    fn default() -> Self {
        Self {
            em: 14.0,
            rem: 16.0,
        }
    }
}

/// Declared families a font names at most, besides its generic.
const FAMILIES: usize = 4;

/// One line of text shaped and outlined: pixels from its start on the baseline, y down.
pub(crate) struct Shaped {
    pub outline: BezPath,
    /// The advance of the whole line.
    pub width: f64,
    /// The first available font's ascent and descent, both down from the baseline positive.
    pub ascent: f64,
    pub descent: f64,
}

/// Shapes canvas text with the page's fonts, at the time the drawing is decoded.
pub(crate) trait Shaper {
    fn shape(&mut self, text: &str, font: &Font, rtl: bool) -> Shaped;
}

/// A shaper for a drawing that has no text.
#[cfg(test)]
pub(crate) struct NoText;

#[cfg(test)]
impl Shaper for NoText {
    fn shape(&mut self, _: &str, _: &Font, _: bool) -> Shaped {
        Shaped {
            outline: BezPath::new(),
            width: 0.0,
            ascent: 0.0,
            descent: 0.0,
        }
    }
}

/// One paint step. Paths are in the space `transform` maps into content-box points.
pub(crate) enum Item {
    Fill {
        path: BezPath,
        transform: Affine,
        ink: Ink,
        alpha: f32,
        rule: Fill,
    },
    Stroke {
        path: BezPath,
        transform: Affine,
        ink: Ink,
        alpha: f32,
        stroke: Stroke,
    },
    /// Content-box points, intersected with the clips already open.
    Clip {
        path: BezPath,
        rule: Fill,
    },
    Unclip,
    /// Erases what the canvas holds under `path`, within the open clips.
    Clear {
        path: BezPath,
        transform: Affine,
    },
    /// `drawImage`: the drawing's image `src`, its `source` rectangle in the image's own pixels
    /// (all of it when `None`) at `at`, `size` points large (its own size when `None`).
    Image {
        src: Src,
        source: Option<[f64; 4]>,
        at: [f64; 2],
        size: Option<[f64; 2]>,
        transform: Affine,
        alpha: f32,
        /// 0 draws pixels square; 1 to 3 smooth at low, medium and high quality.
        smooth: u8,
    },
    /// The `globalCompositeOperation` the items after it draw with, until the next.
    Composite(u8),
    /// The shadow and filter the items after it draw with, until the next.
    Effects(Option<Arc<Effects>>),
    /// `putImageData`: pixels one a point at `at`, ignoring the transform, alpha, compositing,
    /// effects and clips.
    Pixels {
        bitmap: crate::scene::image::Bitmap,
        at: [f64; 2],
    },
    /// What earlier appends drew, flattened: `scale` pixels a point, from the origin.
    Raster {
        bitmap: crate::scene::image::Bitmap,
        scale: f64,
    },
}

/// The stream a chunk decoded from, kept so text can shape again once a font loads.
pub(crate) struct Source {
    ops: Arc<[f64]>,
    names: Arc<[String]>,
    texts: Arc<[String]>,
    pixels: Arc<[Vec<u8>]>,
    held: Arc<[Option<crate::scene::image::Bitmap>]>,
    base: FontBase,
    appending: bool,
}

/// One recorded stream, as it crosses from the isolate.
pub(crate) struct Stream<'a> {
    pub ops: &'a [f64],
    pub names: &'a [String],
    pub texts: &'a [String],
    pub pixels: &'a [Vec<u8>],
    /// The bitmaps and canvases it draws, as they were at the call; `None` paints nothing.
    pub held: &'a [Option<crate::scene::image::Bitmap>],
}

/// The items one `draw` or `append` added, after those of the drawing it extended.
pub(crate) struct Chunk {
    items: Vec<Item>,
    previous: Option<Arc<Chunk>>,
    source: Option<Source>,
}

impl Drop for Chunk {
    // A long run of appends is a long chain: unlink it a link at a time, not recursively.
    fn drop(&mut self) {
        let mut next = self.previous.take();
        while let Some(chunk) = next {
            next = match Arc::try_unwrap(chunk) {
                Ok(mut chunk) => chunk.previous.take(),
                Err(_) => None,
            };
        }
    }
}

/// What a drawing holds across its appends, which the limits bound.
#[derive(Clone, Copy, Default)]
struct Totals {
    commands: usize,
    values: usize,
    marks: usize,
    style_bytes: usize,
    text_bytes: usize,
    segments: usize,
    pixel_bytes: usize,
}

/// A decoded drawing: its chunks, each decoded once, and one colour table they share, which only
/// grows. An append shares every chunk already there. A `None` style is `currentColor`.
pub(crate) struct Drawing {
    last: Option<Arc<Chunk>>,
    pub styles: Vec<String>,
    gradients: Vec<Arc<Gradient>>,
    patterns: Vec<Pattern>,
    /// The sources `drawImage` and `createPattern` name, each once.
    images: Vec<String>,
    /// The held pixels they draw, each once.
    pictures: Vec<crate::scene::image::Bitmap>,
    /// Some chunk draws text: a font that loads shapes it again.
    text: bool,
    /// Path elements the items paint, for the frame cost estimate.
    pub elements: usize,
    totals: Totals,
    clears: bool,
}

impl std::fmt::Debug for Drawing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drawing")
            .field("items", &self.items().count())
            .field("styles", &self.styles)
            .finish()
    }
}

/// A decoded drawing shared by every frame that keeps its record; equal only to itself, so a
/// comparison never walks the paths.
#[derive(Clone, Debug)]
pub(crate) struct Shared(pub Arc<Drawing>);

impl PartialEq for Shared {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone)]
struct State {
    ctm: Affine,
    fill: Ink,
    stroke_style: Ink,
    alpha: f32,
    stroke: Stroke,
    clips: usize,
    font: Font,
    /// `start`, `end`, `left`, `right`, `center`.
    align: usize,
    /// `top`, `hanging`, `middle`, `alphabetic`, `ideographic`, `bottom`.
    baseline: usize,
    rtl: bool,
    smooth: u8,
    composite: u8,
    text: TextStyle,
    shadow_ink: Ink,
    /// `shadowBlur`, `shadowOffsetX`, `shadowOffsetY`.
    shadow: [f64; 3],
    filter: Arc<[Step]>,
    /// What the shadow and filter add up to; `None` draws plain.
    effects: Option<Arc<Effects>>,
}

impl State {
    fn settle_effects(&mut self) {
        let [blur, dx, dy] = self.shadow;
        let visible = !matches!(self.shadow_ink, Ink::Rgba([_, _, _, 0]));
        // The standard draws a shadow only when it is offset or blurred, in a visible colour.
        let shadow = (visible && (blur > 0.0 || dx != 0.0 || dy != 0.0)).then_some(Shadow {
            ink: self.shadow_ink,
            sigma: blur / 2.0,
            offset: [dx, dy],
        });
        self.effects = (shadow.is_some() || !self.filter.is_empty()).then(|| {
            Arc::new(Effects {
                shadow,
                filter: Arc::clone(&self.filter),
            })
        });
    }
}

/// The markers the items so far carry: the composite and effects the last one drew with.
#[derive(Default)]
struct Marks {
    mode: u8,
    effects: Option<Arc<Effects>>,
}

struct Reader<'a> {
    ops: &'a [f64],
    at: usize,
}

impl Reader<'_> {
    fn number(&mut self) -> Result<f64, String> {
        let value = *self.ops.get(self.at).ok_or("VIEW_CANVAS: truncated op")?;
        if !(value.is_finite() && value.abs() <= COORD) {
            return Err("VIEW_CANVAS: expected a finite number within ±1e7".into());
        }
        self.at += 1;
        Ok(value)
    }

    /// A whole number in `0..=max`.
    fn count(&mut self, max: usize) -> Result<usize, String> {
        let value = self.number()?;
        if value < 0.0 || value.fract() != 0.0 || value > max as f64 {
            return Err(format!("VIEW_CANVAS: expected a whole number up to {max}"));
        }
        Ok(value as usize)
    }

    fn point(&mut self) -> Result<Point, String> {
        Ok(Point::new(self.number()?, self.number()?))
    }

    /// A colour packed as `0xRRGGBBAA`.
    fn rgba(&mut self) -> Result<[u8; 4], String> {
        let value = *self.ops.get(self.at).ok_or("VIEW_CANVAS: truncated op")?;
        if !(0.0..=f64::from(u32::MAX)).contains(&value) || value.fract() != 0.0 {
            return Err("VIEW_CANVAS: expected a packed colour".into());
        }
        self.at += 1;
        Ok((value as u32).to_be_bytes())
    }

    fn left(&self) -> usize {
        self.ops.len() - self.at
    }
}

struct Path {
    path: BezPath,
    /// The open subpath's start, for `closePath`.
    start: Option<Point>,
    current: Option<Point>,
}

impl Path {
    fn new() -> Self {
        Self {
            path: BezPath::new(),
            start: None,
            current: None,
        }
    }

    fn move_to(&mut self, p: Point) {
        self.path.move_to(p);
        self.start = Some(p);
        self.current = Some(p);
    }

    /// As on the web, a segment without a current point starts one where it begins.
    fn ensure(&mut self, p: Point) {
        if self.current.is_none() {
            self.move_to(p);
        }
    }

    fn line_to(&mut self, p: Point) {
        if self.current.is_none() {
            self.move_to(p);
        } else {
            self.path.line_to(p);
            self.current = Some(p);
        }
    }

    /// Appends a shape whose elements start with a move.
    fn append(&mut self, shape: &BezPath, then: Point) {
        self.path.extend(shape.elements().iter().copied());
        self.start = Some(then);
        self.current = Some(then);
    }
}

fn rule(reader: &mut Reader<'_>) -> Result<Fill, String> {
    match reader.count(1)? {
        0 => Ok(Fill::NonZero),
        _ => Ok(Fill::EvenOdd),
    }
}

fn affine(reader: &mut Reader<'_>) -> Result<Affine, String> {
    let mut coeffs = [0.0; 6];
    for coeff in &mut coeffs {
        *coeff = reader.number()?;
    }
    Ok(Affine::new(coeffs))
}

/// A transform whose linear part stays within `SCALE_MAX` and whose shift stays within `COORD`.
fn bounded(ctm: Affine) -> Result<Affine, String> {
    let [a, b, c, d, e, f] = ctm.as_coeffs();
    if [a, b, c, d].iter().all(|v| v.abs() <= SCALE_MAX) && [e, f].iter().all(|v| v.abs() <= COORD)
    {
        Ok(ctm)
    } else {
        Err("VIEW_CANVAS: a transform scales past 1e4 or moves past 1e7".into())
    }
}

/// Glyph space to user space for a line drawn at `at`: aligned, dropped to its baseline and,
/// past `max_width`, narrowed to fit, as the context does.
fn text_placement(
    shaped: &Shaped,
    (x, y): (f64, f64),
    max_width: Option<f64>,
    state: &State,
) -> Affine {
    let squeeze = match max_width {
        Some(max) if shaped.width > max => max / shaped.width,
        _ => 1.0,
    };
    let shown = shaped.width * squeeze;
    let left = match (state.align, state.rtl) {
        (2, _) | (0, false) | (1, true) => 0.0,
        (4, _) => -shown / 2.0,
        _ => -shown,
    };
    let (ascent, descent) = (shaped.ascent, shaped.descent);
    let drop = match state.baseline {
        0 => ascent,
        // Hanging scripts sit about four fifths of the ascent up.
        1 => ascent * 0.8,
        2 => (ascent - descent) / 2.0,
        3 => 0.0,
        _ => -descent,
    };
    Affine::translate((x + left, y + drop)) * Affine::scale_non_uniform(squeeze, 1.0)
}

/// Where an image item lands: the destination rectangle, cut to the part of the source inside
/// the image, and the paint transform from the decoded pixels onto it. `None` paints nothing.
/// Rectangles are taken by their corners, so a negative size mirrors nothing, as on the web.
pub(crate) fn image_placement(
    source: Option<[f64; 4]>,
    at: [f64; 2],
    size: Option<[f64; 2]>,
    decoded: [f64; 2],
    natural: [f64; 2],
) -> Option<(Rect, Affine)> {
    let corners = |[x, y, w, h]: [f64; 4]| [x.min(x + w), y.min(y + h), w.abs(), h.abs()];
    let [nw, nh] = natural;
    if !(nw > 0.0 && nh > 0.0 && decoded[0] > 0.0 && decoded[1] > 0.0) {
        return None;
    }
    let [sx, sy, sw, sh] = corners(source.unwrap_or([0.0, 0.0, nw, nh]));
    let [dw, dh] = size.unwrap_or([nw, nh]);
    let [dx, dy, dw, dh] = corners([at[0], at[1], dw, dh]);
    if sw == 0.0 || sh == 0.0 || dw == 0.0 || dh == 0.0 {
        return None;
    }
    let (x0, y0) = (sx.max(0.0), sy.max(0.0));
    let (x1, y1) = ((sx + sw).min(nw), (sy + sh).min(nh));
    if x0 >= x1 || y0 >= y1 {
        return None;
    }
    let (kx, ky) = (dw / sw, dh / sh);
    let rect = Rect::new(
        dx + (x0 - sx) * kx,
        dy + (y0 - sy) * ky,
        dx + (x1 - sx) * kx,
        dy + (y1 - sy) * ky,
    );
    let placed = Affine::translate((dx - sx * kx, dy - sy * ky))
        * Affine::scale_non_uniform(kx * nw / decoded[0], ky * nh / decoded[1]);
    Some((rect, placed))
}

/// `ink` for a path whose points `transform` already mapped out of user space.
fn placed(ink: Ink, transform: Affine) -> Ink {
    match ink {
        Ink::Gradient { index, .. } => Ink::Gradient { index, transform },
        Ink::Pattern { index, .. } => Ink::Pattern { index, transform },
        color => color,
    }
}

/// `N` numbers of an op.
fn numbers<const N: usize>(reader: &mut Reader<'_>) -> Result<[f64; N], String> {
    let mut values = [0.0; N];
    for value in &mut values {
        *value = reader.number()?;
    }
    Ok(values)
}

/// How far `transform` stretches a length, at most: its largest singular value.
fn stretch(transform: Affine) -> f64 {
    let [a, b, c, d, _, _] = transform.as_coeffs();
    let sum = a * a + b * b + c * c + d * d;
    let det = a * d - b * c;
    ((sum + (sum * sum - 4.0 * det * det).max(0.0).sqrt()) / 2.0).sqrt()
}

/// Line segments `path` flattens into under `scale`, at most: Wang's bound per curve.
fn flattened(path: &BezPath, scale: f64) -> f64 {
    let device = scale * DEVICE_SCALE / FLATTEN_TOLERANCE;
    let mut last = Point::ZERO;
    let mut total = 0.0;
    for element in path.elements() {
        total += match *element {
            PathEl::MoveTo(p) => {
                last = p;
                0.0
            }
            PathEl::LineTo(p) => {
                last = p;
                1.0
            }
            PathEl::QuadTo(c, p) => {
                let bend = (last.to_vec2() - c.to_vec2() * 2.0 + p.to_vec2()).hypot();
                last = p;
                (0.25 * bend * device).sqrt().ceil().max(1.0)
            }
            PathEl::CurveTo(c1, c2, p) => {
                let first = (last.to_vec2() - c1.to_vec2() * 2.0 + c2.to_vec2()).hypot();
                let second = (c1.to_vec2() - c2.to_vec2() * 2.0 + p.to_vec2()).hypot();
                last = p;
                (0.75 * first.max(second) * device).sqrt().ceil().max(1.0)
            }
            PathEl::ClosePath => 1.0,
        };
    }
    total
}

/// Line segments a stroke of `path` flattens into: both sides, every join and cap, and the
/// dashes, which a short pattern on a long path multiplies.
fn stroked(path: &BezPath, transform: Affine, stroke: &Stroke) -> f64 {
    let scale = stretch(transform);
    let period: f64 = stroke.dash_pattern.iter().sum();
    let dashes = if period > 0.0 {
        path.perimeter(1.0) / period * stroke.dash_pattern.len() as f64
    } else {
        0.0
    };
    let rounded = stroke.join == Join::Round || stroke.start_cap == Cap::Round;
    let per_end = if rounded {
        (stroke.width * scale * DEVICE_SCALE / FLATTEN_TOLERANCE)
            .sqrt()
            .ceil()
            + 1.0
    } else {
        2.0
    };
    2.0 * flattened(path, scale) + (path.elements().len() as f64 + 2.0 * dashes) * per_end
}

fn rect_path(x: f64, y: f64, w: f64, h: f64) -> BezPath {
    let mut path = BezPath::new();
    path.move_to((x, y));
    path.line_to((x + w, y));
    path.line_to((x + w, y + h));
    path.line_to((x, y + h));
    path.close_path();
    path
}

/// The swept angle the web's `arc` draws from `start` to `end`.
/// Adds an elliptical arc, its start joined to the current point by a line, as `ellipse` does.
fn arc(
    path: &mut Path,
    ctm: Affine,
    center: Point,
    radii: (f64, f64),
    rotation: f64,
    start: f64,
    swept: f64,
) {
    let unturned = Point::new(
        center.x + radii.0 * start.cos(),
        center.y + radii.1 * start.sin(),
    );
    let first = Affine::rotate_about(rotation, center) * unturned;
    path.line_to(ctm * first);
    if radii.0 > 0.0 && radii.1 > 0.0 && swept != 0.0 {
        let mut segment = BezPath::new();
        segment.move_to(first);
        segment
            .extend(ArcSegment::new(center, radii, start, swept, rotation).append_iter(TOLERANCE));
        segment.apply_affine(ctm);
        let end = segment.elements().last().and_then(PathEl::end_point);
        path.path.extend(segment.elements().iter().skip(1).copied());
        path.current = end.or(path.current);
    }
}

/// `arcTo`: a line to where a circle of `radius` touches both tangents, then the arc between,
/// worked out in user space as the context does.
fn arc_to(path: &mut Path, ctm: Affine, p1: Point, p2: Point, radius: f64) {
    let Some(current) = path.current else {
        path.move_to(ctm * p1);
        return;
    };
    if ctm.determinant().abs() < 1e-12 {
        return;
    }
    let p0 = ctm.inverse() * current;
    let (in_dir, out_dir) = (p0 - p1, p2 - p1);
    let turn = in_dir.cross(out_dir);
    if p0 == p1 || p1 == p2 || radius == 0.0 || turn.abs() < 1e-9 * in_dir.hypot() * out_dir.hypot()
    {
        path.line_to(ctm * p1);
        return;
    }
    let (in_dir, out_dir) = (in_dir.normalize(), out_dir.normalize());
    let half = in_dir.dot(out_dir).clamp(-1.0, 1.0).acos() / 2.0;
    let reach = radius / half.tan();
    let (from, to) = (p1 + in_dir * reach, p1 + out_dir * reach);
    let center = p1 + (in_dir + out_dir).normalize() * (radius / half.sin());
    let start = (from - center).atan2();
    let swept = ((to - center).atan2() - start + std::f64::consts::PI).rem_euclid(TAU)
        - std::f64::consts::PI;
    arc(path, ctm, center, (radius, radius), 0.0, start, swept);
}

/// A path-building op on `path` under `ctm`: the default path's and a Path2D's. False for another op.
fn path_op(
    code: u64,
    reader: &mut Reader<'_>,
    path: &mut Path,
    ctm: Affine,
) -> Result<bool, String> {
    match code {
        MOVE => {
            let p = reader.point()?;
            path.move_to(ctm * p);
        }
        LINE => {
            let p = reader.point()?;
            path.line_to(ctm * p);
        }
        QUAD => {
            let (c, p) = (ctm * reader.point()?, ctm * reader.point()?);
            path.ensure(c);
            path.path.quad_to(c, p);
            path.current = Some(p);
        }
        CUBIC => {
            let (c1, c2, p) = (
                ctm * reader.point()?,
                ctm * reader.point()?,
                ctm * reader.point()?,
            );
            path.ensure(c1);
            path.path.curve_to(c1, c2, p);
            path.current = Some(p);
        }
        ARC | ELLIPSE => {
            let center = reader.point()?;
            let radii = if code == ARC {
                let radius = reader.number()?;
                (radius, radius)
            } else {
                (reader.number()?, reader.number()?)
            };
            let rotation = if code == ARC { 0.0 } else { reader.number()? };
            let (start, end) = (reader.number()?, reader.number()?);
            let counterclockwise = reader.count(1)? == 1;
            if radii.0 < 0.0 || radii.1 < 0.0 {
                return Err("VIEW_CANVAS: an arc or ellipse takes radii of 0 or more".into());
            }
            let swept = sweep(start, end, counterclockwise);
            arc(path, ctm, center, radii, rotation, start, swept);
        }
        ARC_TO => {
            let (p1, p2) = (reader.point()?, reader.point()?);
            let radius = reader.number()?;
            if radius < 0.0 {
                return Err("VIEW_CANVAS: arcTo takes a radius of 0 or more".into());
            }
            arc_to(path, ctm, p1, p2, radius);
        }
        RECT => {
            let (x, y, w, h) = (
                reader.number()?,
                reader.number()?,
                reader.number()?,
                reader.number()?,
            );
            let mut shape = rect_path(x, y, w, h);
            shape.apply_affine(ctm);
            path.append(&shape, ctm * Point::new(x, y));
        }
        ROUND_RECT => {
            let (x, y, w, h) = (
                reader.number()?,
                reader.number()?,
                reader.number()?,
                reader.number()?,
            );
            let mut radii = [0.0; 4];
            for radius in &mut radii {
                *radius = reader.number()?;
                if !(0.0..=RADIUS_MAX).contains(&*radius) {
                    return Err("VIEW_CANVAS: a corner radius is 0..1e4".into());
                }
            }
            let rounded = RoundedRect::from_rect(
                Rect::new(x, y, x + w, y + h),
                (radii[0], radii[1], radii[2], radii[3]),
            );
            let mut shape = BezPath::from_vec(rounded.path_elements(TOLERANCE).collect());
            shape.apply_affine(ctm);
            path.append(&shape, ctm * Point::new(x, y));
        }
        CLOSE => {
            if let Some(start) = path.start {
                path.path.close_path();
                path.current = Some(start);
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Pushes a paint item, marked with its composite when that changed since the last one.
fn paint(items: &mut Vec<Item>, marks: &mut Marks, state: &State, item: Item) {
    if marks.mode != state.composite {
        items.push(Item::Composite(state.composite));
        marks.mode = state.composite;
    }
    if marks.effects != state.effects {
        items.push(Item::Effects(state.effects.clone()));
        marks.effects = state.effects.clone();
    }
    items.push(item);
}

fn sweep(start: f64, end: f64, counterclockwise: bool) -> f64 {
    if counterclockwise {
        let delta = start - end;
        if delta >= TAU {
            -TAU
        } else {
            -delta.rem_euclid(TAU)
        }
    } else {
        let delta = end - start;
        if delta >= TAU {
            TAU
        } else {
            delta.rem_euclid(TAU)
        }
    }
}

impl Drawing {
    /// The one shared empty drawing: a canvas nothing drew yet (a WebGPU one) then paints the
    /// same each frame and damages nothing.
    pub(crate) fn none() -> Arc<Self> {
        static NONE: std::sync::LazyLock<Arc<Drawing>> =
            std::sync::LazyLock::new(|| Arc::new(Drawing::empty()));
        NONE.clone()
    }

    /// Nothing drawn: a canvas no drawing reached yet.
    pub(crate) fn empty() -> Self {
        Self {
            last: None,
            styles: Vec::new(),
            gradients: Vec::new(),
            patterns: Vec::new(),
            images: Vec::new(),
            pictures: Vec::new(),
            text: false,
            elements: 0,
            totals: Totals::default(),
            clears: false,
        }
    }

    /// A drawing that shows `bitmap`, what a canvas held, and nothing else yet: appends start
    /// their limits over on top of it.
    pub(crate) fn flattened(bitmap: crate::scene::image::Bitmap, scale: f64) -> Self {
        Self {
            last: Some(Arc::new(Chunk {
                items: vec![Item::Raster { bitmap, scale }],
                previous: None,
                source: None,
            })),
            ..Self::empty()
        }
    }

    /// Decodes `stream` on top of this drawing when `appending`, else on its own.
    pub(crate) fn decode(
        &self,
        stream: &Stream<'_>,
        appending: bool,
        base: FontBase,
        shaper: &mut dyn Shaper,
    ) -> Result<Self, String> {
        let from = if appending { self } else { &Self::empty() };
        from.extend_stream(stream, appending, base, shaper)
    }

    /// Chunks drawn since the last flatten.
    pub(crate) fn chunks(&self) -> usize {
        let (mut count, mut at) = (0, self.last.as_deref());
        while let Some(chunk) = at {
            count += chunk.source.is_some() as usize;
            at = chunk.previous.as_deref();
        }
        count
    }

    pub(crate) fn has_text(&self) -> bool {
        self.text
    }

    /// The same streams decoded again, with the fonts `shaper` has now; a flattened part stays.
    pub(crate) fn reshaped(&self, shaper: &mut dyn Shaper) -> Result<Self, String> {
        let mut chunks = Vec::new();
        let mut at = self.last.as_deref();
        let mut base = Self::empty();
        while let Some(chunk) = at {
            match &chunk.source {
                Some(source) => chunks.push(source),
                None => {
                    // The flattened raster: what came before it is already pixels.
                    if let Some(Item::Raster { bitmap, scale }) = chunk.items.first() {
                        base = Self::flattened(bitmap.clone(), *scale);
                    }
                    break;
                }
            }
            at = chunk.previous.as_deref();
        }
        let mut drawing = base;
        for source in chunks.into_iter().rev() {
            let stream = Stream {
                ops: &source.ops,
                names: &source.names,
                texts: &source.texts,
                pixels: &source.pixels,
                held: &source.held,
            };
            drawing = drawing.decode(&stream, source.appending, source.base, shaper)?;
        }
        Ok(drawing)
    }

    /// What it draws can change while it stays the same drawing: an image it names loads, or
    /// a font its text uses.
    pub(crate) fn awaits_loads(&self) -> bool {
        !self.images.is_empty() || self.text
    }

    /// The pixels the drawing carries: putImageData's, a flattened raster and held bitmaps.
    #[cfg(any(test, feature = "gpu"))]
    pub(crate) fn bitmaps(&self) -> impl Iterator<Item = &crate::scene::image::Bitmap> {
        self.items()
            .filter_map(|item| match item {
                Item::Pixels { bitmap, .. } | Item::Raster { bitmap, .. } => Some(bitmap),
                _ => None,
            })
            .chain(&self.pictures)
    }

    /// The held pixels `src` names, if it names some.
    pub(crate) fn picture(&self, index: usize) -> Option<&crate::scene::image::Bitmap> {
        self.pictures.get(index)
    }

    /// Decodes one recorded stream and its colour table into a drawing of its own.
    #[cfg(test)]
    pub(crate) fn parse(ops: &[f64], names: &[String]) -> Result<Self, String> {
        Self::empty().extend(ops, names, &[], false, FontBase::default(), &mut NoText)
    }

    /// Decodes one stream with its colour and text tables; `shaper` shapes its text.
    #[cfg(test)]
    pub(crate) fn parse_with(
        ops: &[f64],
        names: &[String],
        texts: &[String],
        base: FontBase,
        shaper: &mut dyn Shaper,
    ) -> Result<Self, String> {
        Self::empty().extend(ops, names, texts, false, base, shaper)
    }

    /// This drawing with one more recorded stream on top; what is already decoded is shared.
    #[cfg(test)]
    pub(crate) fn append(&self, ops: &[f64], names: &[String]) -> Result<Self, String> {
        self.extend(ops, names, &[], true, FontBase::default(), &mut NoText)
    }

    /// Whether an item erases or composes other than source-over: the drawing must then paint in
    /// a layer of its own.
    #[cfg(any(test, feature = "gpu"))]
    pub(crate) fn isolates(&self) -> bool {
        self.clears
    }

    /// The image sources the drawing paints, for the image pipeline to load.
    pub(crate) fn image_sources(&self) -> &[String] {
        &self.images
    }

    /// Every item, oldest first.
    pub(crate) fn items(&self) -> impl Iterator<Item = &Item> {
        let mut chunks = Vec::new();
        let mut at = self.last.as_deref();
        while let Some(chunk) = at {
            chunks.push(chunk);
            at = chunk.previous.as_deref();
        }
        chunks
            .into_iter()
            .rev()
            .flat_map(|chunk| chunk.items.iter())
    }

    #[cfg(test)]
    fn extend(
        &self,
        ops: &[f64],
        names: &[String],
        texts: &[String],
        appending: bool,
        base: FontBase,
        shaper: &mut dyn Shaper,
    ) -> Result<Self, String> {
        let stream = Stream {
            ops,
            names,
            texts,
            pixels: &[],
            held: &[],
        };
        self.extend_stream(&stream, appending, base, shaper)
    }

    /// Every count is bounded, across the appends too, before it sizes anything.
    fn extend_stream(
        &self,
        stream: &Stream<'_>,
        appending: bool,
        base: FontBase,
        shaper: &mut dyn Shaper,
    ) -> Result<Self, String> {
        let Stream {
            ops,
            names,
            texts,
            pixels,
            held,
        } = *stream;
        let over = |what: String| {
            if appending {
                format!(
                    "VIEW_CANVAS: a canvas holds at most {what} across its appends; redraw it with draw"
                )
            } else {
                format!("VIEW_CANVAS: a drawing holds at most {what}")
            }
        };
        // Counted before a renderer flattens anything, so one shape cannot run away either.
        let charge = |totals: &mut Totals, segments: f64| {
            if segments > limits::CANVAS_SEGMENTS as f64 {
                return Err(format!(
                    "VIEW_CANVAS: one shape flattens into more than {} segments; draw it smaller, \
                     with fewer dashes or with less scale",
                    limits::CANVAS_SEGMENTS
                ));
            }
            totals.segments += segments as usize;
            if totals.segments > limits::CANVAS_SEGMENTS {
                return Err(over(format!(
                    "{} flattened segments",
                    limits::CANVAS_SEGMENTS
                )));
            }
            Ok(())
        };
        let mut totals = self.totals;
        totals.values += ops.len();
        totals.text_bytes += texts.iter().map(String::len).sum::<usize>();
        if totals.text_bytes > limits::CANVAS_TEXT_BYTES {
            return Err(over(format!("{} bytes of text", limits::CANVAS_TEXT_BYTES)));
        }
        if totals.values > limits::CANVAS_VALUES {
            return Err(over(format!("{} numbers", limits::CANVAS_VALUES)));
        }
        let mut styles = self.styles.clone();
        let mut known: HashMap<String, usize> = styles
            .iter()
            .cloned()
            .enumerate()
            .map(|(slot, name)| (name, slot))
            .collect();
        // Each stream's own colour indices, in the drawing's one table.
        let mut slots = Vec::with_capacity(names.len().min(limits::CANVAS_STYLE_BYTES));
        for name in names {
            let slot = match known.get(name) {
                Some(slot) => *slot,
                None => {
                    totals.style_bytes += name.len();
                    if totals.style_bytes > limits::CANVAS_STYLE_BYTES {
                        return Err(over(format!(
                            "{} bytes of colours",
                            limits::CANVAS_STYLE_BYTES
                        )));
                    }
                    if name != "currentColor" {
                        crate::theme::parse(name)?;
                    }
                    styles.push(name.clone());
                    known.insert(name.clone(), styles.len() - 1);
                    styles.len() - 1
                }
            };
            slots.push(slot);
        }
        let mut gradients = self.gradients.clone();
        let mut patterns = self.patterns.clone();
        let mut pattern_slots: Vec<usize> = Vec::new();
        let mut images = self.images.clone();
        let mut pictures = self.pictures.clone();
        // A stream's held pixel slot in the drawing's list, each bitmap once.
        let mut picture = |index: usize| -> Result<Option<usize>, String> {
            let Some(bitmap) = held.get(index).ok_or("VIEW_CANVAS: unknown bitmap")? else {
                return Ok(None);
            };
            Ok(Some(
                match pictures.iter().position(|known| known == bitmap) {
                    Some(slot) => slot,
                    None => {
                        pictures.push(bitmap.clone());
                        pictures.len() - 1
                    }
                },
            ))
        };
        let mut has_text = self.text;
        totals.pixel_bytes += pixels.iter().map(Vec::len).sum::<usize>();
        if totals.pixel_bytes > limits::CANVAS_PIXEL_BYTES {
            return Err(over(format!(
                "{} bytes of pixels",
                limits::CANVAS_PIXEL_BYTES
            )));
        }
        // Each stream's own gradient indices, in the drawing's one list.
        let mut gradient_slots: Vec<usize> = Vec::new();
        let mut reader = Reader { ops, at: 0 };
        let mut items = Vec::new();
        let mut path = Path::new();
        let mut state = State {
            ctm: Affine::IDENTITY,
            fill: Ink::Color(None),
            stroke_style: Ink::Color(None),
            alpha: 1.0,
            // The context's default miter limit is 10, not the stroker's 4.
            // The web's defaults, not kurbo's round caps and joins: a call equal to one sends nothing.
            stroke: Stroke::new(1.0)
                .with_caps(Cap::Butt)
                .with_join(Join::Miter)
                .with_miter_limit(10.0),
            clips: 0,
            font: Font::default(),
            align: 0,
            baseline: 3,
            rtl: false,
            smooth: 1,
            composite: 0,
            text: TextStyle::default(),
            shadow_ink: Ink::Rgba([0, 0, 0, 0]),
            shadow: [0.0; 3],
            filter: Arc::from([]),
            effects: None,
        };
        let initial = state.clone();
        let mut saved: Vec<State> = Vec::new();
        let mut elements = 0;
        let mut clears = self.clears;
        // The composite and effects the last item drew with, so a change marks the items once.
        let mut marks = Marks::default();
        // Each stream's own Path2D indices, in user space.
        let mut paths: Vec<Arc<BezPath>> = Vec::new();
        while reader.left() > 0 {
            totals.commands += 1;
            if totals.commands > limits::CANVAS_OPS {
                return Err(over(format!("{} commands", limits::CANVAS_OPS)));
            }
            let code = reader.count(LAST_OP as usize)? as u64;
            let ctm = state.ctm;
            if code == BEGIN_PATH {
                path = Path::new();
                continue;
            }
            if path_op(code, &mut reader, &mut path, ctm)? {
                continue;
            }
            match code {
                SAVE => {
                    if saved.len() >= SAVE_DEPTH {
                        return Err("VIEW_CANVAS: save nests too deep".into());
                    }
                    saved.push(state.clone());
                    state.clips = 0;
                }
                RESTORE => {
                    let outer = saved.pop().ok_or("VIEW_CANVAS: unbalanced restore")?;
                    items.extend((0..state.clips).map(|_| Item::Unclip));
                    state = outer;
                }
                TRANSFORM => state.ctm = bounded(ctm * affine(&mut reader)?)?,
                SET_TRANSFORM => state.ctm = bounded(affine(&mut reader)?)?,
                ALPHA => {
                    let alpha = reader.number()?;
                    if !(0.0..=1.0).contains(&alpha) {
                        return Err("VIEW_CANVAS: globalAlpha is 0..1".into());
                    }
                    state.alpha = alpha as f32;
                }
                FILL_STYLE | STROKE_STYLE => {
                    let index = reader.count(slots.len().saturating_sub(1))?;
                    let slot = *slots.get(index).ok_or("VIEW_CANVAS: unknown colour")?;
                    if code == FILL_STYLE {
                        state.fill = Ink::Color(Some(slot));
                    } else {
                        state.stroke_style = Ink::Color(Some(slot));
                    }
                }
                GRADIENT => {
                    let geometry = match reader.count(2)? {
                        0 => Geometry::Linear(numbers(&mut reader)?),
                        1 => {
                            let radial: [f64; 6] = numbers(&mut reader)?;
                            if radial[2] < 0.0 || radial[5] < 0.0 {
                                return Err(
                                    "VIEW_CANVAS: a radial gradient's radii are 0 or more".into()
                                );
                            }
                            Geometry::Radial(radial)
                        }
                        _ => Geometry::Conic(numbers(&mut reader)?),
                    };
                    let count = reader.count(GRADIENT_STOPS)?;
                    if reader.left() < count * 3 {
                        return Err("VIEW_CANVAS: truncated op".into());
                    }
                    let mut stops = Vec::with_capacity(count);
                    for _ in 0..count {
                        let offset = reader.number()?;
                        if !(0.0..=1.0).contains(&offset) {
                            return Err("VIEW_CANVAS: a colour stop's offset is 0..1".into());
                        }
                        let color = if reader.count(1)? == 1 {
                            StopColor::Rgba(reader.rgba()?)
                        } else {
                            let index = reader.count(slots.len().saturating_sub(1))?;
                            StopColor::Slot(*slots.get(index).ok_or("VIEW_CANVAS: unknown colour")?)
                        };
                        stops.push((offset as f32, color));
                    }
                    // Stable: stops at one offset keep the order they were added in.
                    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
                    gradients.push(Arc::new(Gradient { geometry, stops }));
                    gradient_slots.push(gradients.len() - 1);
                }
                FILL_RGBA | STROKE_RGBA => {
                    let ink = Ink::Rgba(reader.rgba()?);
                    if code == FILL_RGBA {
                        state.fill = ink;
                    } else {
                        state.stroke_style = ink;
                    }
                }
                FILL_GRADIENT | STROKE_GRADIENT => {
                    let index = reader.count(gradient_slots.len().saturating_sub(1))?;
                    let index = *gradient_slots
                        .get(index)
                        .ok_or("VIEW_CANVAS: unknown gradient")?;
                    let ink = Ink::Gradient {
                        index,
                        transform: Affine::IDENTITY,
                    };
                    if code == FILL_GRADIENT {
                        state.fill = ink;
                    } else {
                        state.stroke_style = ink;
                    }
                }
                LINE_WIDTH => {
                    let width = reader.number()?;
                    if !(width > 0.0 && width <= LINE_WIDTH_MAX) {
                        return Err("VIEW_CANVAS: lineWidth is above 0, up to 1e4".into());
                    }
                    state.stroke.width = width;
                }
                LINE_CAP => {
                    let cap = [Cap::Butt, Cap::Round, Cap::Square][reader.count(2)?];
                    state.stroke = state.stroke.clone().with_caps(cap);
                }
                LINE_JOIN => {
                    let join = [Join::Miter, Join::Round, Join::Bevel][reader.count(2)?];
                    state.stroke = state.stroke.clone().with_join(join);
                }
                MITER_LIMIT => {
                    let limit = reader.number()?;
                    if limit <= 0.0 {
                        return Err("VIEW_CANVAS: miterLimit is above 0".into());
                    }
                    state.stroke = state.stroke.clone().with_miter_limit(limit);
                }
                LINE_DASH => {
                    let offset = reader.number()?;
                    let count = reader.count(DASHES)?;
                    let mut dashes = [0.0; DASHES];
                    for dash in dashes.iter_mut().take(count) {
                        *dash = reader.number()?;
                        if *dash < 0.0 {
                            return Err("VIEW_CANVAS: a dash length is 0 or more".into());
                        }
                    }
                    let dashes = &dashes[..count];
                    let solid = dashes.iter().all(|dash| *dash == 0.0);
                    state.stroke = state
                        .stroke
                        .clone()
                        .with_dashes(offset, if solid { &[][..] } else { dashes });
                }
                FILL | CLIP => {
                    let fill_rule = rule(&mut reader)?;
                    elements += path.path.elements().len();
                    charge(&mut totals, flattened(&path.path, 1.0))?;
                    if code == CLIP {
                        state.clips += 1;
                        items.push(Item::Clip {
                            path: path.path.clone(),
                            rule: fill_rule,
                        });
                    } else if !path.path.is_empty() {
                        paint(
                            &mut items,
                            &mut marks,
                            &state,
                            Item::Fill {
                                path: path.path.clone(),
                                transform: Affine::IDENTITY,
                                // The path is in content-box points; its gradient is in user space.
                                ink: placed(state.fill, ctm),
                                alpha: state.alpha,
                                rule: fill_rule,
                            },
                        );
                    }
                }
                STROKE => {
                    // Strokes widen under the transform current when they are drawn.
                    if !path.path.is_empty() && ctm.determinant().abs() > 1e-12 {
                        elements += path.path.elements().len();
                        let mut user = path.path.clone();
                        user.apply_affine(ctm.inverse());
                        charge(&mut totals, stroked(&user, ctm, &state.stroke))?;
                        paint(
                            &mut items,
                            &mut marks,
                            &state,
                            Item::Stroke {
                                path: user,
                                transform: ctm,
                                ink: state.stroke_style,
                                alpha: state.alpha,
                                stroke: state.stroke.clone(),
                            },
                        );
                    }
                }
                FILL_RECT | STROKE_RECT => {
                    let (x, y, w, h) = (
                        reader.number()?,
                        reader.number()?,
                        reader.number()?,
                        reader.number()?,
                    );
                    elements += 5;
                    let shape = rect_path(x, y, w, h);
                    charge(
                        &mut totals,
                        if code == FILL_RECT {
                            5.0
                        } else {
                            stroked(&shape, ctm, &state.stroke)
                        },
                    )?;
                    paint(
                        &mut items,
                        &mut marks,
                        &state,
                        if code == FILL_RECT {
                            Item::Fill {
                                path: shape,
                                transform: ctm,
                                ink: state.fill,
                                alpha: state.alpha,
                                rule: Fill::NonZero,
                            }
                        } else {
                            Item::Stroke {
                                path: shape,
                                transform: ctm,
                                ink: state.stroke_style,
                                alpha: state.alpha,
                                stroke: state.stroke.clone(),
                            }
                        },
                    );
                }
                FONT => {
                    let size = reader.number()?;
                    let unit = reader.count(3)?;
                    let weight = reader.number()?;
                    let slant = reader.count(2)?;
                    let angle = reader.number()?;
                    let family = reader.count(texts.len().saturating_sub(1))?;
                    let family = texts
                        .get(family)
                        .ok_or("VIEW_CANVAS: unknown font family")?;
                    if !(0.0..=FONT_SIZE_MAX).contains(&size)
                        || !(1.0..=1000.0).contains(&weight)
                        || !(-90.0..=90.0).contains(&angle)
                    {
                        return Err(
                            "VIEW_CANVAS: a font is 0 up to 1e4 in size, weight 1..1000, \
                             oblique within ±90deg"
                                .into(),
                        );
                    }
                    // Declared names, then the generic slot, one a line.
                    let mut names: Vec<&str> = family.split('\n').collect();
                    let generic = names.pop().unwrap_or("sans");
                    if names.len() > FAMILIES || names.iter().any(|name| name.is_empty()) {
                        return Err(format!(
                            "VIEW_CANVAS: a font names at most {FAMILIES} families"
                        ));
                    }
                    let size = match unit {
                        0 => size as f32,
                        1 => size as f32 * base.em,
                        2 => size as f32 * base.rem,
                        _ => size as f32 / 100.0 * base.em,
                    };
                    state.font = Font {
                        size: size.min(FONT_SIZE_MAX as f32),
                        weight: weight as f32,
                        slant: match slant {
                            0 => Slant::Normal,
                            1 => Slant::Italic,
                            _ => Slant::Oblique(angle as f32),
                        },
                        families: names.into_iter().map(Arc::from).collect(),
                        generic: crate::text::style::Family::parse(generic),
                        ..Font::default()
                    };
                }
                TEXT_ALIGN => state.align = reader.count(4)?,
                TEXT_BASELINE => state.baseline = reader.count(5)?,
                DIRECTION => state.rtl = reader.count(1)? == 1,
                FILL_TEXT | STROKE_TEXT => {
                    let index = reader.count(texts.len().saturating_sub(1))?;
                    let text = texts.get(index).ok_or("VIEW_CANVAS: unknown text")?;
                    let (x, y) = (reader.number()?, reader.number()?);
                    let max_width = if reader.count(1)? == 1 {
                        let max = reader.number()?;
                        if max <= 0.0 {
                            return Err("VIEW_CANVAS: maxWidth is above 0".into());
                        }
                        Some(max)
                    } else {
                        None
                    };
                    // A 0px font draws nothing, as on the web.
                    if state.font.size <= 0.0 {
                        continue;
                    }
                    has_text = true;
                    let font = state.text.apply(&state.font, base);
                    let shaped = shaper.shape(text, &font, state.rtl);
                    if shaped.outline.is_empty() || shaped.width <= 0.0 {
                        continue;
                    }
                    let local = text_placement(&shaped, (x, y), max_width, &state);
                    let transform = ctm * local;
                    elements += shaped.outline.elements().len();
                    if code == FILL_TEXT {
                        charge(&mut totals, flattened(&shaped.outline, stretch(transform)))?;
                        paint(
                            &mut items,
                            &mut marks,
                            &state,
                            Item::Fill {
                                path: shaped.outline,
                                transform,
                                // The outline is in glyph space; its gradient stays in user space.
                                ink: placed(state.fill, local.inverse()),
                                alpha: state.alpha,
                                rule: Fill::NonZero,
                            },
                        );
                    } else if transform.determinant().abs() > 1e-12 {
                        charge(
                            &mut totals,
                            stroked(&shaped.outline, transform, &state.stroke),
                        )?;
                        paint(
                            &mut items,
                            &mut marks,
                            &state,
                            Item::Stroke {
                                path: shaped.outline,
                                transform,
                                ink: placed(state.stroke_style, local.inverse()),
                                alpha: state.alpha,
                                stroke: state.stroke.clone(),
                            },
                        );
                    }
                }
                SMOOTHING => state.smooth = reader.count(3)? as u8,
                COMPOSITE => state.composite = reader.count(COMPOSITES - 1)? as u8,
                SHADOW_STYLE | SHADOW_RGBA => {
                    state.shadow_ink = if code == SHADOW_RGBA {
                        Ink::Rgba(reader.rgba()?)
                    } else {
                        let index = reader.count(slots.len().saturating_sub(1))?;
                        Ink::Color(Some(
                            *slots.get(index).ok_or("VIEW_CANVAS: unknown colour")?,
                        ))
                    };
                    state.settle_effects();
                }
                SHADOW => {
                    let [blur, dx, dy] = numbers::<3>(&mut reader)?;
                    if blur < 0.0 {
                        return Err("VIEW_CANVAS: shadowBlur is 0 or more".into());
                    }
                    // A wider blur is no more visible, only slower.
                    state.shadow = [blur.min(BLUR_MAX * 2.0), dx, dy];
                    state.settle_effects();
                }
                FILTER => {
                    let count = reader.count(FILTER_STEPS)?;
                    let mut steps = Vec::with_capacity(count);
                    for _ in 0..count {
                        let blur = |value: f64| {
                            (value >= 0.0)
                                .then_some(value.min(BLUR_MAX))
                                .ok_or("VIEW_CANVAS: a filter blurs 0 or more")
                        };
                        steps.push(match reader.count(2)? {
                            0 => Step::Blur(blur(reader.number()?)?),
                            1 => {
                                let amount = reader.number()?;
                                if !(0.0..=1.0).contains(&amount) {
                                    return Err("VIEW_CANVAS: a filter opacity is 0 to 1".into());
                                }
                                Step::Opacity(amount as f32)
                            }
                            _ => {
                                let [dx, dy] = numbers::<2>(&mut reader)?;
                                // The CSS blur radius is twice the deviation.
                                let sigma = blur(reader.number()?)? / 2.0;
                                let ink = if reader.count(1)? == 1 {
                                    Ink::Rgba(reader.rgba()?)
                                } else {
                                    let index = reader.count(slots.len().saturating_sub(1))?;
                                    Ink::Color(Some(
                                        *slots.get(index).ok_or("VIEW_CANVAS: unknown colour")?,
                                    ))
                                };
                                Step::DropShadow(Shadow {
                                    ink,
                                    sigma,
                                    offset: [dx, dy],
                                })
                            }
                        });
                    }
                    state.filter = Arc::from(steps);
                    state.settle_effects();
                }
                PATTERN => {
                    let index = reader.count(texts.len().saturating_sub(1))?;
                    let src = texts.get(index).ok_or("VIEW_CANVAS: unknown image")?;
                    if src.is_empty() || src.len() > limits::SOURCE_BYTES || src.contains('\0') {
                        return Err("VIEW_CANVAS: invalid image source".into());
                    }
                    let repeat = reader.count(3)? as u8;
                    let matrix = bounded(affine(&mut reader)?)?;
                    let src = match images.iter().position(|known| known == src) {
                        Some(slot) => slot,
                        None => {
                            images.push(src.clone());
                            images.len() - 1
                        }
                    };
                    patterns.push(Pattern {
                        src: Src::Named(src),
                        repeat,
                        matrix,
                    });
                    pattern_slots.push(patterns.len() - 1);
                }
                BITMAP_PATTERN => {
                    let index = reader.count(held.len().saturating_sub(1))?;
                    let slot = picture(index)?;
                    let repeat = reader.count(3)? as u8;
                    let matrix = bounded(affine(&mut reader)?)?;
                    patterns.push(Pattern {
                        src: Src::Held(slot.unwrap_or(usize::MAX)),
                        repeat,
                        matrix,
                    });
                    pattern_slots.push(patterns.len() - 1);
                }
                FILL_PATTERN | STROKE_PATTERN => {
                    let index = reader.count(pattern_slots.len().saturating_sub(1))?;
                    let index = *pattern_slots
                        .get(index)
                        .ok_or("VIEW_CANVAS: unknown pattern")?;
                    let ink = Ink::Pattern {
                        index,
                        transform: Affine::IDENTITY,
                    };
                    if code == FILL_PATTERN {
                        state.fill = ink;
                    } else {
                        state.stroke_style = ink;
                    }
                }
                PUT_IMAGE => {
                    let index = reader.count(pixels.len().saturating_sub(1))?;
                    let bytes = pixels.get(index).ok_or("VIEW_CANVAS: unknown pixels")?;
                    let [x, y] = numbers::<2>(&mut reader)?;
                    let (w, h) = (reader.count(4096)?, reader.count(4096)?);
                    if w == 0 || h == 0 || bytes.len() != w * h * 4 {
                        return Err(
                            "VIEW_CANVAS: putImageData pixels do not match their size".into()
                        );
                    }
                    elements += 5;
                    charge(&mut totals, 5.0)?;
                    // Put pixels replace what lies under them: the drawing paints in its own layer.
                    clears = true;
                    items.push(Item::Pixels {
                        bitmap: crate::scene::image::Bitmap::from_rgba(w as u16, h as u16, bytes),
                        at: [x, y],
                    });
                }
                TEXT_STYLE => {
                    let letter = (reader.number()?, reader.count(2)? as u8);
                    let word = (reader.number()?, reader.count(2)? as u8);
                    let kerning = reader.count(2)? != 2;
                    let width = reader.number()?;
                    let caps = reader.count(6)? as u8;
                    if letter.0.abs() > SPACING_MAX
                        || word.0.abs() > SPACING_MAX
                        || !(50.0..=200.0).contains(&width)
                    {
                        return Err(
                            "VIEW_CANVAS: a spacing is within ±1e4, a stretch 50% to 200%".into(),
                        );
                    }
                    state.text = TextStyle {
                        letter_spacing: (letter.0 as f32, letter.1),
                        word_spacing: (word.0 as f32, word.1),
                        kerning,
                        width: width as f32 / 100.0,
                        caps,
                    };
                }
                PATH => {
                    let count = reader.count(limits::CANVAS_VALUES)?;
                    if reader.left() < count {
                        return Err("VIEW_CANVAS: truncated op".into());
                    }
                    let mut inner = Reader {
                        ops: &ops[reader.at..reader.at + count],
                        at: 0,
                    };
                    reader.at += count;
                    // A Path2D in its own user space; `addPath` places a part by a transform.
                    let (mut shape, mut placed_by) = (Path::new(), Affine::IDENTITY);
                    while inner.left() > 0 {
                        let code = inner.count(LAST_OP as usize)? as u64;
                        if code == SET_TRANSFORM {
                            placed_by = bounded(affine(&mut inner)?)?;
                        } else if !path_op(code, &mut inner, &mut shape, placed_by)? {
                            return Err(format!("VIEW_CANVAS: op {code} in a Path2D"));
                        }
                    }
                    paths.push(Arc::new(shape.path));
                }
                FILL_PATH | STROKE_PATH | CLIP_PATH => {
                    let index = reader.count(paths.len().saturating_sub(1))?;
                    let shape = Arc::clone(paths.get(index).ok_or("VIEW_CANVAS: unknown Path2D")?);
                    let fill_rule = if code == STROKE_PATH {
                        Fill::NonZero
                    } else {
                        rule(&mut reader)?
                    };
                    elements += shape.elements().len();
                    if code == CLIP_PATH {
                        charge(&mut totals, flattened(&shape, stretch(ctm)))?;
                        let mut placed = (*shape).clone();
                        placed.apply_affine(ctm);
                        state.clips += 1;
                        items.push(Item::Clip {
                            path: placed,
                            rule: fill_rule,
                        });
                    } else if code == FILL_PATH {
                        charge(&mut totals, flattened(&shape, stretch(ctm)))?;
                        paint(
                            &mut items,
                            &mut marks,
                            &state,
                            Item::Fill {
                                path: (*shape).clone(),
                                transform: ctm,
                                ink: state.fill,
                                alpha: state.alpha,
                                rule: fill_rule,
                            },
                        );
                    } else if ctm.determinant().abs() > 1e-12 {
                        charge(&mut totals, stroked(&shape, ctm, &state.stroke))?;
                        paint(
                            &mut items,
                            &mut marks,
                            &state,
                            Item::Stroke {
                                path: (*shape).clone(),
                                transform: ctm,
                                ink: state.stroke_style,
                                alpha: state.alpha,
                                stroke: state.stroke.clone(),
                            },
                        );
                    }
                }
                LINES => {
                    let count = reader.count(limits::CANVAS_MARKS)?;
                    totals.marks += count;
                    if totals.marks > limits::CANVAS_MARKS {
                        return Err(over(format!("{} marks", limits::CANVAS_MARKS)));
                    }
                    if reader.left() < count * 2 {
                        return Err("VIEW_CANVAS: truncated op".into());
                    }
                    let mut line = BezPath::new();
                    for at in 0..count {
                        let point = reader.point()?;
                        if at == 0 {
                            line.move_to(point);
                        } else {
                            line.line_to(point);
                        }
                    }
                    if count >= 2 && ctm.determinant().abs() > 1e-12 {
                        elements += line.elements().len();
                        charge(&mut totals, stroked(&line, ctm, &state.stroke))?;
                        paint(
                            &mut items,
                            &mut marks,
                            &state,
                            Item::Stroke {
                                path: line,
                                transform: ctm,
                                ink: state.stroke_style,
                                alpha: state.alpha,
                                stroke: state.stroke.clone(),
                            },
                        );
                    }
                }
                RESET => {
                    if !saved.is_empty() {
                        return Err("VIEW_CANVAS: reset inside a save".into());
                    }
                    if appending {
                        // What earlier appends drew is erased too, within no clip.
                        items.extend((0..state.clips).map(|_| Item::Unclip));
                        if marks.mode != 0 {
                            items.push(Item::Composite(0));
                        }
                        if marks.effects.is_some() {
                            items.push(Item::Effects(None));
                        }
                        marks = Marks::default();
                        items.push(Item::Clear {
                            path: rect_path(-COORD, -COORD, 2.0 * COORD, 2.0 * COORD),
                            transform: Affine::IDENTITY,
                        });
                        clears = true;
                    } else {
                        // Nothing came before this stream, so dropping its items clears the canvas.
                        items.clear();
                        marks = Marks::default();
                        clears = false;
                    }
                    state = initial.clone();
                    path = Path::new();
                }
                DRAW_IMAGE | DRAW_BITMAP => {
                    let src = if code == DRAW_IMAGE {
                        let index = reader.count(texts.len().saturating_sub(1))?;
                        let src = texts.get(index).ok_or("VIEW_CANVAS: unknown image")?;
                        if src.is_empty() || src.len() > limits::SOURCE_BYTES || src.contains('\0')
                        {
                            return Err("VIEW_CANVAS: invalid image source".into());
                        }
                        Some(Src::Named(
                            match images.iter().position(|known| known == src) {
                                Some(slot) => slot,
                                None => {
                                    images.push(src.clone());
                                    images.len() - 1
                                }
                            },
                        ))
                    } else {
                        let index = reader.count(held.len().saturating_sub(1))?;
                        picture(index)?.map(Src::Held)
                    };
                    let form = reader.count(2)?;
                    let source = (form == 2).then(|| numbers::<4>(&mut reader)).transpose()?;
                    let at = numbers::<2>(&mut reader)?;
                    let size = (form >= 1).then(|| numbers::<2>(&mut reader)).transpose()?;
                    let Some(src) = src else {
                        continue;
                    };
                    elements += 5;
                    charge(&mut totals, 5.0)?;
                    paint(
                        &mut items,
                        &mut marks,
                        &state,
                        Item::Image {
                            src,
                            source,
                            at,
                            size,
                            transform: ctm,
                            alpha: state.alpha,
                            smooth: state.smooth,
                        },
                    );
                }
                CLEAR_RECT => {
                    let (x, y, w, h) = (
                        reader.number()?,
                        reader.number()?,
                        reader.number()?,
                        reader.number()?,
                    );
                    elements += 5;
                    charge(&mut totals, 5.0)?;
                    clears = true;
                    items.push(Item::Clear {
                        path: rect_path(x, y, w, h),
                        transform: ctm,
                    });
                }
                POINTS | RECTS => {
                    let radius = if code == POINTS {
                        let radius = reader.number()?;
                        if !(radius > 0.0 && radius <= RADIUS_MAX) {
                            return Err("VIEW_CANVAS: a point radius is above 0, up to 1e4".into());
                        }
                        radius
                    } else {
                        0.0
                    };
                    let stride = if code == POINTS { 2 } else { 4 };
                    let count = reader.count(limits::CANVAS_MARKS)?;
                    totals.marks += count;
                    if totals.marks > limits::CANVAS_MARKS {
                        return Err(over(format!("{} marks", limits::CANVAS_MARKS)));
                    }
                    if reader.left() < count * stride {
                        return Err("VIEW_CANVAS: truncated op".into());
                    }
                    // Every mark of the set is one subpath of a single path.
                    let mut shape = BezPath::new();
                    for _ in 0..count {
                        if code == POINTS {
                            let center = reader.point()?;
                            shape.extend(Circle::new(center, radius).path_elements(TOLERANCE));
                        } else {
                            let (x, y, w, h) = (
                                reader.number()?,
                                reader.number()?,
                                reader.number()?,
                                reader.number()?,
                            );
                            shape.extend(rect_path(x, y, w, h).elements().iter().copied());
                        }
                    }
                    elements += shape.elements().len();
                    charge(&mut totals, flattened(&shape, stretch(ctm)))?;
                    if !shape.is_empty() {
                        paint(
                            &mut items,
                            &mut marks,
                            &state,
                            Item::Fill {
                                path: shape,
                                transform: ctm,
                                ink: state.fill,
                                alpha: state.alpha,
                                rule: Fill::NonZero,
                            },
                        );
                    }
                }
                _ => return Err(format!("VIEW_CANVAS: unknown op {code}")),
            }
        }
        if !saved.is_empty() {
            return Err("VIEW_CANVAS: unbalanced save".into());
        }
        items.extend((0..state.clips).map(|_| Item::Unclip));
        // The next chunk starts drawing source-over, plain.
        if marks.mode != 0 {
            items.push(Item::Composite(0));
        }
        if marks.effects.is_some() {
            items.push(Item::Effects(None));
        }
        clears |= items
            .iter()
            .any(|item| matches!(item, Item::Composite(m) if *m != 0));
        let last = if items.is_empty() {
            self.last.clone()
        } else {
            Some(Arc::new(Chunk {
                items,
                previous: self.last.clone(),
                source: Some(Source {
                    ops: Arc::from(ops),
                    names: Arc::from(names),
                    texts: Arc::from(texts),
                    pixels: Arc::from(pixels),
                    held: Arc::from(held),
                    base,
                    appending,
                }),
            }))
        };
        Ok(Self {
            last,
            styles,
            gradients,
            patterns,
            images,
            pictures,
            text: has_text,
            elements: self.elements + elements,
            totals,
            clears,
        })
    }
}

/// What a drawing paints with, resolved for one appearance: its colour table, `currentColor`
/// last, and its gradients, `None` where one paints nothing.
#[derive(Debug, PartialEq)]
pub(crate) struct Inks {
    patterns: Vec<Pattern>,
    colors: Vec<[u8; 4]>,
    gradients: Vec<Option<(peniko::Gradient, Affine)>>,
}

/// The paint an item sets: a colour, or a gradient and the paint transform that places it.
pub(crate) enum Paint {
    Color(peniko::color::AlphaColor<peniko::color::Srgb>),
    Gradient(peniko::Gradient, Affine),
    /// A pattern under an alpha; the image binds when the rasterizer paints it.
    Pattern(Pattern, f32),
}

impl Inks {
    /// What `ink` paints under `alpha`; `None` when it would draw nothing.
    pub(crate) fn paint(&self, ink: &Ink, alpha: f32) -> Option<Paint> {
        let alpha = alpha.clamp(0.0, 1.0);
        match ink {
            Ink::Color(slot) => {
                let [r, g, b, a] = *self
                    .colors
                    .get(slot.unwrap_or(self.colors.len().saturating_sub(1)))?;
                let a = (f32::from(a) * alpha).round() as u8;
                let color = peniko::color::AlphaColor::from_rgba8(r, g, b, a);
                (a > 0).then_some(Paint::Color(color))
            }
            Ink::Rgba([r, g, b, a]) => {
                let a = (f32::from(*a) * alpha).round() as u8;
                let color = peniko::color::AlphaColor::from_rgba8(*r, *g, *b, a);
                (a > 0).then_some(Paint::Color(color))
            }
            Ink::Gradient { index, transform } => {
                let (gradient, local) = self.gradients.get(*index)?.as_ref()?;
                (alpha > 0.0).then(|| {
                    Paint::Gradient(gradient.clone().multiply_alpha(alpha), *transform * *local)
                })
            }
            Ink::Pattern { index, transform } => {
                let mut pattern = *self.patterns.get(*index)?;
                // Both the paint and a non-repeating axis's tile clip follow it.
                pattern.matrix = *transform * pattern.matrix;
                (alpha > 0.0).then_some(Paint::Pattern(pattern, alpha))
            }
        }
    }
}

/// A drawing's inks: its named colours through `resolve`, `currentColor` as `current`.
pub(crate) fn inks(
    drawing: &Drawing,
    current: [u8; 4],
    resolve: impl Fn(&str) -> Result<[u8; 4], String>,
) -> Result<Arc<Inks>, String> {
    let mut colors = Vec::with_capacity(drawing.styles.len() + 1);
    for style in &drawing.styles {
        colors.push(if style == "currentColor" {
            current
        } else {
            resolve(style)?
        });
    }
    colors.push(current);
    let gradients = drawing
        .gradients
        .iter()
        .map(|gradient| brush(gradient, &colors))
        .collect();
    Ok(Arc::new(Inks {
        patterns: drawing.patterns.clone(),
        colors,
        gradients,
    }))
}

/// A recorded gradient as the renderers paint it, as the context does: no stops paint nothing,
/// one paints its colour everywhere, and a gradient without extent paints nothing.
fn brush(gradient: &Gradient, colors: &[[u8; 4]]) -> Option<(peniko::Gradient, Affine)> {
    use peniko::Gradient as Brush;
    use peniko::color::{AlphaColor, Srgb};
    let mut stops: Vec<(f32, AlphaColor<Srgb>)> = gradient
        .stops
        .iter()
        .map(|(offset, color)| {
            let [r, g, b, a] = match color {
                StopColor::Slot(slot) => colors[*slot],
                StopColor::Rgba(rgba) => *rgba,
            };
            (*offset, AlphaColor::from_rgba8(r, g, b, a))
        })
        .collect();
    match stops.as_slice() {
        [] => return None,
        [(_, color)] => stops = vec![(0.0, *color), (1.0, *color)],
        _ => {}
    }
    let (brush, local) = match gradient.geometry {
        Geometry::Linear([x0, y0, x1, y1]) => {
            if x0 == x1 && y0 == y1 {
                return None;
            }
            (Brush::new_linear((x0, y0), (x1, y1)), Affine::IDENTITY)
        }
        Geometry::Radial([x0, y0, r0, x1, y1, r1]) => {
            if x0 == x1 && y0 == y1 && r0 == r1 {
                return None;
            }
            let brush = Brush::new_two_point_radial((x0, y0), r0 as f32, (x1, y1), r1 as f32);
            (brush, Affine::IDENTITY)
        }
        // The sweep starts at +x; the context's start angle turns it about the centre.
        Geometry::Conic([angle, x, y]) => (
            Brush::new_sweep((x, y), 0.0, std::f32::consts::TAU),
            Affine::rotate_about(angle, (x, y)),
        ),
    };
    Some((brush.with_stops(stops.as_slice()), local))
}

/// The end of the longest run from `start` of clips, unclips and clears that holds a clear and
/// leaves the clip stack as it found it. One erasing layer paints such a run: a layer per clear
/// costs the GPU a pass each, and a scratched card clears hundreds of times.
pub(crate) fn clear_run(items: &[&Item], start: usize) -> Option<usize> {
    let (mut depth, mut cleared, mut end) = (0usize, false, None);
    for (index, item) in items.iter().enumerate().skip(start) {
        match item {
            Item::Clip { .. } => depth += 1,
            Item::Unclip if depth == 0 => break,
            Item::Unclip => depth -= 1,
            Item::Clear { .. } => cleared = true,
            _ => break,
        }
        if depth == 0 && cleared {
            end = Some(index + 1);
        }
    }
    end
}

/// The end of the run from `start` (a drawing item in composite `mode`, under effects reaching
/// `reach` points past it) that one set of layers paints exactly, and the run's bounds in
/// content-box points (`None`: the whole canvas). Clips inside it must close in it; a later item
/// over an earlier one ends it, except when erasing without effects, where one layer erases as
/// the items in turn would.
pub(crate) fn layer_run(
    items: &[&Item],
    start: usize,
    mode: u8,
    reach: f64,
) -> (usize, Option<Rect>) {
    let (_, whole) = composite(mode);
    let cover = |item: &Item| -> Option<Rect> {
        let rect = match item {
            Item::Fill {
                path, transform, ..
            } => transform.transform_rect_bbox(path.bounding_box()),
            Item::Stroke {
                path,
                transform,
                stroke,
                ..
            } => {
                // Square caps and miters reach past the half width.
                let spike = match stroke.join {
                    Join::Miter => stroke.miter_limit.max(std::f64::consts::SQRT_2),
                    _ => std::f64::consts::SQRT_2,
                };
                let half = stroke.width / 2.0 * spike;
                transform.transform_rect_bbox(path.bounding_box().inflate(half, half))
            }
            _ => return None,
        };
        Some(rect.inflate(reach, reach))
    };
    let mut bounds = cover(items[start]);
    if whole || bounds.is_none() {
        return (start + 1, None);
    }
    let exact_union = mode == DESTINATION_OUT && reach == 0.0;
    let (mut depth, mut end) = (0usize, start + 1);
    for (index, item) in items.iter().enumerate().skip(start + 1) {
        match item {
            Item::Clip { .. } => depth += 1,
            Item::Unclip if depth == 0 => break,
            Item::Unclip => depth -= 1,
            Item::Fill { .. } | Item::Stroke { .. } => {
                let Some(next) = cover(item) else { break };
                let held = bounds.unwrap_or_default();
                if !exact_union && !held.intersect(next).is_zero_area() {
                    break;
                }
                bounds = Some(held.union(next));
            }
            _ => break,
        }
        if depth == 0 {
            end = index + 1;
        }
    }
    (end, bounds)
}

/// The canvas a record shows, by the id its element carries.
pub(crate) fn id_of(record: &Record) -> Option<u64> {
    (record.tag == tag::CANVAS)
        .then(|| record.get(field::CANVAS_DRAWING))
        .flatten()
        .and_then(serde_json::Value::as_u64)
}

/// The drawings a page's canvases show, by canvas id. Ids are never reused within an isolate,
/// so a drawing for a canvas that went away cannot reach another.
#[derive(Default)]
pub(crate) struct Store {
    known: HashSet<u64>,
    drawings: HashMap<u64, Arc<Drawing>>,
}

impl Store {
    pub(crate) fn get(&self, id: u64) -> Option<&Arc<Drawing>> {
        self.drawings.get(&id)
    }

    pub(crate) fn insert(&mut self, id: u64, drawing: Arc<Drawing>) {
        self.drawings.insert(id, drawing);
    }

    pub(crate) fn drawings_mut(&mut self) -> impl Iterator<Item = &mut Arc<Drawing>> {
        self.drawings.values_mut()
    }

    /// Keeps only the drawings of canvases in `records`.
    pub(crate) fn keep_shown(&mut self, records: &[Record], queued: bool) {
        let shown: HashSet<u64> = records.iter().filter_map(id_of).collect();
        self.drawings.retain(|id, _| shown.contains(id));
        // The isolate may still have a later batch from the previous render.
        if queued {
            self.known.extend(shown);
        } else {
            self.known = shown;
        }
    }

    pub(crate) fn was_shown(&self, id: u64) -> bool {
        self.known.contains(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(ops: &[f64]) -> Result<Drawing, String> {
        Drawing::parse(ops, &["accent".into(), "#ff0000".into()])
    }

    #[test]
    fn a_drawing_decodes_into_fills_strokes_and_one_path_per_mark_set() {
        let drawing = parse(&[
            5., 0., 23., 0., 0., 10., 10., 11., 12., 0., 0., 13., 5., 5., 6., 1., 7., 3., 21., 25.,
            2., 3., 1., 1., 4., 4., 9., 9.,
        ])
        .unwrap();
        let items: Vec<&Item> = drawing.items().collect();
        assert_eq!(items.len(), 3);
        assert!(matches!(
            items[0],
            Item::Fill {
                ink: Ink::Color(Some(0)),
                ..
            }
        ));
        match items[1] {
            Item::Stroke { stroke, ink, .. } => {
                assert_eq!(stroke.width, 3.0);
                assert_eq!(*ink, Ink::Color(Some(1)));
            }
            _ => panic!("expected a stroke"),
        }
        match items[2] {
            Item::Fill { path, .. } => {
                let moves = path
                    .elements()
                    .iter()
                    .filter(|el| matches!(el, PathEl::MoveTo(_)))
                    .count();
                assert_eq!(moves, 3, "three dots, one path");
            }
            _ => panic!("expected the mark set"),
        }
    }

    #[test]
    fn a_truncated_op_is_refused() {
        assert!(
            parse(&[23., 0., 0., 10.])
                .unwrap_err()
                .contains("truncated")
        );
        assert!(
            parse(&[25., 1., 3., 0., 0., 1.])
                .unwrap_err()
                .contains("truncated")
        );
    }

    #[test]
    fn an_unknown_op_is_refused() {
        assert!(parse(&[99.]).unwrap_err().starts_with("VIEW_CANVAS"));
        assert!(parse(&[1.5]).unwrap_err().starts_with("VIEW_CANVAS"));
    }

    #[test]
    fn a_number_that_is_not_finite_or_is_far_off_is_refused() {
        assert!(parse(&[12., f64::NAN, 0.]).unwrap_err().contains("finite"));
        assert!(
            parse(&[12., f64::INFINITY, 0.])
                .unwrap_err()
                .contains("finite")
        );
        assert!(parse(&[12., 1e300, 0.]).unwrap_err().contains("finite"));
    }

    #[test]
    fn save_and_restore_must_balance() {
        assert!(parse(&[1.]).unwrap_err().contains("unbalanced restore"));
        assert!(
            parse(&[0., 0., 1.])
                .unwrap_err()
                .contains("unbalanced save")
        );
        assert!(parse(&[0., 1., 0., 1.]).is_ok());
        let deep = vec![0.; SAVE_DEPTH + 1];
        assert!(parse(&deep).unwrap_err().contains("too deep"));
    }

    #[test]
    fn a_clip_opened_inside_a_save_closes_at_its_restore() {
        let drawing = parse(&[
            0., 17., 0., 0., 5., 5., 22., 0., 23., 0., 0., 9., 9., 1., 23., 0., 0., 9., 9.,
        ])
        .unwrap();
        assert_eq!(kinds(&drawing), ["clip", "fill", "unclip", "fill"]);
    }

    #[test]
    fn a_clear_marks_the_drawing_and_every_append_after_it() {
        let plain = parse(&[23., 0., 0., 4., 4.]).unwrap();
        assert!(!plain.isolates());
        let cleared = plain.append(&[30., 1., 1., 2., 2.], &[]).unwrap();
        assert!(cleared.isolates());
        assert!(
            cleared
                .append(&[23., 0., 0., 1., 1.], &[])
                .unwrap()
                .isolates()
        );
        assert!(matches!(cleared.items().last(), Some(Item::Clear { .. })));
        assert!(parse(&[30., 1., 1., 2.]).is_err(), "truncated");
    }

    #[test]
    fn clipped_clears_in_a_row_erase_as_one_run_and_an_open_clip_is_left_outside() {
        let clipped_clear = [0., 17., 0., 0., 5., 5., 22., 0., 30., 0., 0., 5., 5., 1.];
        let mut ops = [clipped_clear, clipped_clear].concat();
        ops.extend([23., 0., 0., 9., 9., 30., 0., 0., 1., 1.]);
        let drawing = parse(&ops).unwrap();
        let items: Vec<&Item> = drawing.items().collect();
        assert_eq!(clear_run(&items, 0), Some(6), "both clipped clears");
        assert_eq!(clear_run(&items, 6), None, "a fill");
        assert_eq!(clear_run(&items, 7), Some(8), "a lone clear");
        // The clip stays open past the fill: only the clear inside it forms a run.
        let open = parse(&[
            17., 0., 0., 5., 5., 22., 0., 30., 0., 0., 5., 5., 23., 0., 0., 9., 9.,
        ])
        .unwrap();
        let items: Vec<&Item> = open.items().collect();
        assert_eq!(clear_run(&items, 0), None);
        assert_eq!(clear_run(&items, 1), Some(2));
    }

    fn kinds(drawing: &Drawing) -> Vec<String> {
        drawing
            .items()
            .map(|item| match item {
                Item::Fill { .. } => "fill".into(),
                Item::Stroke { .. } => "stroke".into(),
                Item::Clip { .. } => "clip".into(),
                Item::Unclip => "unclip".into(),
                Item::Clear { .. } => "clear".into(),
                Item::Image { .. } => "image".into(),
                Item::Composite(mode) => format!("composite {mode}"),
                Item::Effects(None) => "plain".into(),
                Item::Effects(Some(_)) => "effects".into(),
                Item::Pixels { .. } => "pixels".into(),
                Item::Raster { .. } => "raster".into(),
            })
            .collect()
    }

    #[test]
    fn a_composite_marks_the_items_it_draws_and_only_a_change_marks_again() {
        // xor, two fills, back to source-over, a fill; a composite set and never drawn marks nothing.
        let drawing = parse(&[
            44., 10., 23., 0., 0., 4., 4., 23., 0., 0., 4., 4., 44., 0., 23., 0., 0., 4., 4.,
        ])
        .unwrap();
        assert_eq!(
            kinds(&drawing),
            ["composite 10", "fill", "fill", "composite 0", "fill"]
        );
        assert!(drawing.isolates());
        let idle = parse(&[44., 12., 44., 0., 23., 0., 0., 4., 4., 44., 3.]).unwrap();
        assert_eq!(kinds(&idle), ["fill"]);
        assert!(!idle.isolates());
        // A drawing that ends composing hands the next append source-over.
        let open = parse(&[44., 6., 23., 0., 0., 4., 4.]).unwrap();
        assert_eq!(kinds(&open), ["composite 6", "fill", "composite 0"]);
        assert!(parse(&[44., 27.]).unwrap_err().starts_with("VIEW_CANVAS"));
    }

    #[test]
    fn a_path2d_is_decoded_once_and_each_use_takes_the_transform_and_rule_it_was_used_under() {
        let rect = [17., 0., 0., 4., 4.];
        let mut ops = vec![45., rect.len() as f64];
        ops.extend(rect);
        // Scaled by 2: fill even-odd, stroke, then clip with the scale applied to the points.
        ops.extend([
            2., 2., 0., 0., 2., 0., 0., 46., 0., 1., 47., 0., 48., 0., 0.,
        ]);
        let drawing = parse(&ops).unwrap();
        let items: Vec<&Item> = drawing.items().collect();
        match items[0] {
            Item::Fill {
                path,
                transform,
                rule,
                ..
            } => {
                assert_eq!(path.bounding_box(), Rect::new(0., 0., 4., 4.), "user space");
                assert_eq!(*transform, Affine::scale(2.));
                assert_eq!(*rule, Fill::EvenOdd);
            }
            _ => panic!("expected the fill"),
        }
        assert!(
            matches!(items[1], Item::Stroke { transform, .. } if *transform == Affine::scale(2.))
        );
        match items[2] {
            Item::Clip { path, .. } => {
                assert_eq!(
                    path.bounding_box(),
                    Rect::new(0., 0., 8., 8.),
                    "canvas space"
                )
            }
            _ => panic!("expected the clip"),
        }
        assert_eq!(kinds(&drawing).last().unwrap(), "unclip");
        // `addPath` places its part by a transform inside the path.
        let placed = parse(&[
            45., 12., 3., 1., 0., 0., 1., 10., 0., 17., 0., 0., 4., 4., 46., 0., 0.,
        ])
        .unwrap();
        match placed.items().next() {
            Some(Item::Fill { path, .. }) => {
                assert_eq!(path.bounding_box(), Rect::new(10., 0., 14., 4.))
            }
            _ => panic!("expected the fill"),
        }
        assert!(parse(&[46., 0., 0.]).unwrap_err().contains("Path2D"));
        assert!(parse(&[45., 1., 23.]).unwrap_err().contains("in a Path2D"));
        assert!(
            parse(&[45., 9., 17., 0., 0.])
                .unwrap_err()
                .contains("truncated")
        );
    }

    #[test]
    fn lines_strokes_one_polyline_and_a_single_point_draws_nothing() {
        let drawing =
            parse(&[7., 3., 49., 3., 0., 0., 10., 10., 20., 0., 49., 1., 5., 5.]).unwrap();
        let items: Vec<&Item> = drawing.items().collect();
        assert_eq!(items.len(), 1);
        match items[0] {
            Item::Stroke { path, stroke, .. } => {
                assert_eq!(path.elements().len(), 3);
                assert_eq!(stroke.width, 3.);
            }
            _ => panic!("expected the stroke"),
        }
    }

    #[test]
    fn reset_drops_what_the_stream_drew_and_an_append_erases_what_it_extends() {
        let drawing = parse(&[
            5., 1., 2., 1., 0., 0., 1., 9., 9., 23., 0., 0., 4., 4., 50., 23., 0., 0., 4., 4.,
        ])
        .unwrap();
        match drawing.items().collect::<Vec<_>>()[..] {
            [Item::Fill { transform, ink, .. }] => {
                assert_eq!(*transform, Affine::IDENTITY, "the transform is reset");
                assert_eq!(*ink, Ink::Color(None), "so is the fill style");
            }
            _ => panic!("one fill after the reset"),
        }
        let appended = drawing.append(&[50., 23., 0., 0., 2., 2.], &[]).unwrap();
        assert_eq!(kinds(&appended), ["fill", "clear", "fill"]);
        assert!(appended.isolates());
        assert!(
            parse(&[0., 50., 1.])
                .unwrap_err()
                .contains("reset inside a save")
        );
    }

    #[test]
    fn text_style_spaces_kerns_stretches_and_caps_the_font_text_shapes_with() {
        let texts = vec!["sans".to_string(), "Hi".to_string()];
        let mut shaper = Boxes(Vec::new());
        // 20px font; letters 0.1em apart, words 3px, kerning off, condensed, all small caps.
        let ops = [
            34., 20., 0., 400., 0., 0., 0., 51., 0.1, 1., 3., 0., 2., 75., 2., 38., 1., 0., 0., 0.,
        ];
        Drawing::parse_with(&ops, &[], &texts, FontBase::default(), &mut shaper).unwrap();
        let font = &shaper.0[0].1;
        assert!((font.letter_spacing - 2.0).abs() < 1e-6);
        assert_eq!(
            (font.word_spacing, font.kerning, font.width, font.caps),
            (3.0, false, 0.75, 2)
        );
        // A rem spacing follows the root size.
        let ops = [51., 0.5, 2., 0., 0., 0., 100., 0., 38., 1., 0., 0., 0.];
        let mut shaper = Boxes(Vec::new());
        Drawing::parse_with(&ops, &[], &texts, FontBase::default(), &mut shaper).unwrap();
        assert_eq!(shaper.0[0].1.letter_spacing, 8.0);
        assert!(
            parse(&[51., 0., 0., 0., 0., 0., 300., 0.])
                .unwrap_err()
                .contains("stretch")
        );
    }

    #[test]
    fn one_layer_paints_a_run_of_composed_items_unless_a_later_one_overlaps_an_earlier() {
        let three = [
            23., 0., 0., 4., 4., 23., 10., 0., 4., 4., 23., 2., 2., 4., 4.,
        ];
        // multiply: the third overlaps the first, so it starts a run of its own.
        let multiply = parse(&[[44., 11.].as_slice(), &three].concat()).unwrap();
        let items: Vec<&Item> = multiply.items().collect();
        assert_eq!(
            layer_run(&items, 1, 11, 0.0),
            (3, Some(Rect::new(0., 0., 14., 4.)))
        );
        // destination-out: erasing in one layer is the same as in turn.
        let erase = parse(&[[44., 6.].as_slice(), &three].concat()).unwrap();
        let items: Vec<&Item> = erase.items().collect();
        assert_eq!(layer_run(&items, 1, 6, 0.0).0, 4);
        // A clip closed inside the run belongs to it; source-in reaches the whole canvas, alone.
        let clipped = parse(&[
            44., 6., 23., 0., 0., 4., 4., 0., 17., 0., 0., 9., 9., 22., 0., 23., 5., 5., 1., 1.,
            1., 23., 20., 0., 1., 1.,
        ])
        .unwrap();
        let items: Vec<&Item> = clipped.items().collect();
        assert_eq!(layer_run(&items, 1, 6, 0.0).0, 6);
        assert_eq!(layer_run(&items, 1, 1, 0.0), (2, None));
    }

    #[test]
    fn counts_past_the_limits_are_refused_before_anything_is_sized() {
        let marks = (limits::CANVAS_MARKS + 1) as f64;
        assert!(
            parse(&[25., 1., marks])
                .unwrap_err()
                .starts_with("VIEW_CANVAS")
        );
        assert!(
            parse(&[10., 0., (DASHES + 1) as f64])
                .unwrap_err()
                .starts_with("VIEW_CANVAS")
        );
        assert!(parse(&[5., 2.]).unwrap_err().starts_with("VIEW_CANVAS"));
        assert!(
            parse(&[2., 1e5, 0., 0., 1., 0., 0.])
                .unwrap_err()
                .contains("transform")
        );
        let many = vec![11.; limits::CANVAS_OPS + 1];
        assert!(parse(&many).unwrap_err().contains("65536 commands"));
        let long = vec![0.; limits::CANVAS_VALUES + 1];
        assert!(parse(&long).unwrap_err().contains("numbers"));
        let colours: Vec<String> = (0..limits::CANVAS_STYLE_BYTES / 7 + 1)
            .map(|index| format!("#{index:06x}"))
            .collect();
        assert!(
            Drawing::parse(&[], &colours)
                .unwrap_err()
                .contains("bytes of colours")
        );
        assert!(
            Drawing::parse(&[], &["nope".into()])
                .unwrap_err()
                .starts_with("VIEW_COLOR")
        );
    }

    #[test]
    fn an_append_shares_what_is_drawn_maps_its_colours_into_one_table_and_counts_the_whole() {
        let first = Drawing::parse(&[5., 0., 23., 0., 0., 1., 1.], &["accent".into()]).unwrap();
        // The appended stream names its colours from 0 again, and starts from the default state.
        let second = first
            .append(
                &[23., 0., 0., 2., 2., 5., 0., 23., 0., 0., 3., 3.],
                &["#ff0000".into()],
            )
            .unwrap();
        assert!(Arc::ptr_eq(
            second.last.as_ref().unwrap().previous.as_ref().unwrap(),
            first.last.as_ref().unwrap()
        ));
        assert_eq!(second.styles, ["accent", "#ff0000"]);
        let inks: Vec<Ink> = second
            .items()
            .map(|item| match item {
                Item::Fill { ink, .. } => *ink,
                _ => panic!("expected fills"),
            })
            .collect();
        assert_eq!(
            inks,
            [Ink::Color(Some(0)), Ink::Color(None), Ink::Color(Some(1))]
        );
        let mut ops = vec![25., 1., limits::CANVAS_MARKS as f64];
        ops.extend(std::iter::repeat_n(1., limits::CANVAS_MARKS * 2));
        let full = Drawing::parse(&ops, &[]).unwrap();
        let error = full.append(&[25., 1., 1., 0., 0.], &[]).unwrap_err();
        assert!(
            error.contains("across its appends; redraw it with draw"),
            "{error}"
        );
        assert_eq!(
            full.append(&[], &[]).unwrap().items().count(),
            full.items().count()
        );
    }

    #[test]
    fn a_long_run_of_appends_drops_without_recursing() {
        let mut drawing = Drawing::empty();
        for _ in 0..50_000 {
            drawing = drawing.append(&[23., 0., 0., 1., 1.], &[]).unwrap();
        }
        assert_eq!(drawing.items().count(), 50_000);
        drop(drawing);
    }

    #[test]
    fn a_shape_that_would_flatten_into_too_many_segments_is_refused_before_painting() {
        // A dashed stroke a hundred thousand points long, dashed every hundredth of a point.
        let dashed = parse(&[10., 0., 2., 0.01, 0.01, 11., 12., 0., 0., 13., 1e5, 0., 21.]);
        assert!(dashed.unwrap_err().contains("one shape flattens"));
        // A wide round-joined polyline scaled up ten thousand times: every join is a large arc.
        let mut wide = vec![
            2., 1e4, 0., 0., 1e4, 0., 0., 7., 1e4, 9., 1., 11., 12., 0., 0.,
        ];
        for at in 0..200 {
            wide.extend([13., f64::from(at), f64::from(at % 2)]);
        }
        wide.push(21.);
        assert!(parse(&wide).unwrap_err().contains("one shape flattens"));
        // Each shape fits, the whole does not: the limit counts across the drawing.
        let mut many = Vec::new();
        for _ in 0..10_000 {
            many.extend([
                11.,
                16.,
                0.,
                0.,
                1e4,
                0.,
                std::f64::consts::TAU,
                0.,
                20.,
                0.,
            ]);
        }
        let error = parse(&many).unwrap_err();
        assert!(error.contains("flattened segments"), "{error}");
        // An ordinary scatter of the most marks fits.
        let mut dots = vec![25., 3., limits::CANVAS_MARKS as f64];
        dots.extend(std::iter::repeat_n(50., limits::CANVAS_MARKS * 2));
        assert!(parse(&dots).is_ok());
    }

    fn only_path(drawing: &Drawing) -> &BezPath {
        match drawing.items().next() {
            Some(Item::Fill { path, .. }) | Some(Item::Stroke { path, .. }) => path,
            _ => panic!("expected one painted path"),
        }
    }

    #[test]
    fn arc_to_rounds_the_corner_between_its_tangents() {
        // From (0, 0) toward the corner (10, 0), then down to (10, 10), with a radius of 5.
        let drawing = parse(&[11., 12., 0., 0., 28., 10., 0., 10., 10., 5., 21.]).unwrap();
        let path = only_path(&drawing);
        let points: Vec<Point> = path
            .elements()
            .iter()
            .filter_map(PathEl::end_point)
            .collect();
        let near = |a: Point, b: Point| (a - b).hypot() < 1e-6;
        assert!(
            near(points[1], Point::new(5., 0.)),
            "a line to the first tangent"
        );
        assert!(
            near(*points.last().unwrap(), Point::new(10., 5.)),
            "ends on the second"
        );
        // Collinear points, or a radius of 0, draw a line to the corner.
        let straight = parse(&[11., 12., 0., 0., 28., 5., 0., 10., 0., 5., 21.]).unwrap();
        assert_eq!(only_path(&straight).elements().len(), 2);
        assert!(parse(&[11., 12., 0., 0., 28., 5., 0., 10., 0., -1., 21.]).is_err());
    }

    #[test]
    fn an_ellipse_starts_on_its_rotated_rim_and_a_bad_one_is_refused() {
        let quarter = std::f64::consts::FRAC_PI_2;
        let drawing =
            parse(&[11., 27., 50., 50., 20., 10., quarter, 0., quarter, 0., 21.]).unwrap();
        let start = only_path(&drawing).elements()[0].end_point().unwrap();
        assert!((start - Point::new(50., 70.)).hypot() < 1e-6, "{start:?}");
        assert!(parse(&[11., 27., 0., 0., -1., 1., 0., 0., 1., 0.]).is_err());
        assert!(
            parse(&[11., 27., 0., 0., 1., 1., 0., 0.]).is_err(),
            "truncated"
        );
    }

    #[test]
    fn a_stroke_starts_with_butt_caps_a_miter_join_at_ten_and_a_bad_limit_is_refused() {
        let stroke_of = |drawing: Drawing| match drawing.items().next() {
            Some(Item::Stroke { stroke, .. }) => {
                assert_eq!(stroke.start_cap, Cap::Butt);
                assert_eq!(stroke.end_cap, Cap::Butt);
                assert_eq!(stroke.join, Join::Miter);
                stroke.miter_limit
            }
            _ => panic!("expected a stroke"),
        };
        assert_eq!(stroke_of(parse(&[24., 0., 0., 1., 1.]).unwrap()), 10.0);
        assert_eq!(
            stroke_of(parse(&[29., 3., 24., 0., 0., 1., 1.]).unwrap()),
            3.0
        );
        assert!(parse(&[29., 0.]).is_err());
    }

    #[test]
    fn a_gradient_decodes_sorted_resolves_its_stops_and_follows_the_transform_of_its_fill() {
        let red_blue = vec!["#ff0000".to_string(), "#0000ff".to_string()];
        // translate(10, 0); a linear gradient with its stops added out of order; fill a path.
        let ops = [
            2.,
            1.,
            0.,
            0.,
            1.,
            10.,
            0.,
            31.,
            0.,
            0.,
            0.,
            40.,
            0.,
            2.,
            1.,
            0.,
            1.,
            0.,
            1.,
            4278190335.,
            32.,
            0.,
            11.,
            17.,
            0.,
            0.,
            40.,
            40.,
            20.,
            0.,
        ];
        let drawing = Drawing::parse(&ops, &red_blue).unwrap();
        let transform = match drawing.items().next() {
            Some(Item::Fill {
                ink:
                    Ink::Gradient {
                        index: 0,
                        transform,
                    },
                ..
            }) => *transform,
            _ => panic!("expected a gradient fill"),
        };
        assert_eq!(transform, Affine::translate((10., 0.)));
        // The fixed red travels inline; the blue names a table slot.
        assert_eq!(
            drawing.gradients[0].stops,
            [
                (0.0, StopColor::Rgba([255, 0, 0, 255])),
                (1.0, StopColor::Slot(1))
            ]
        );
        let inks = inks(&drawing, [0, 0, 0, 255], |_| Ok([0, 0, 0, 255])).unwrap();
        assert!(matches!(
            inks.paint(
                &Ink::Gradient {
                    index: 0,
                    transform
                },
                1.0
            ),
            Some(Paint::Gradient(..))
        ));
        assert!(
            inks.paint(
                &Ink::Gradient {
                    index: 0,
                    transform
                },
                0.0
            )
            .is_none()
        );
    }

    #[test]
    fn a_gradient_without_stops_or_extent_paints_nothing_and_a_bad_one_is_refused() {
        let red = vec!["#ff0000".to_string()];
        let none = Drawing::parse(&[31., 0., 0., 0., 1., 0., 0.], &red).unwrap();
        let flat =
            Drawing::parse(&[31., 1., 5., 5., 2., 5., 5., 2., 1., 0., 0., 0.], &red).unwrap();
        for drawing in [none, flat] {
            let inks = inks(&drawing, [0; 4], |_| Ok([255, 0, 0, 255])).unwrap();
            let ink = Ink::Gradient {
                index: 0,
                transform: Affine::IDENTITY,
            };
            assert!(inks.paint(&ink, 1.0).is_none());
        }
        let refused = [
            vec![31., 1., 0., 0., -1., 0., 0., 1., 0.],
            vec![31., 0., 0., 0., 1., 0., 1., 2., 0., 0.],
            vec![31., 0., 0., 0., 1., 0., 1., 0.5, 0., 3.],
            vec![31., 0., 0., 0., 1., 0., 1., 0.5, 2., 0.],
            vec![31., 0., 0., 0., 1., 0., 1., 0.5, 1., -1.],
            vec![31., 0., 0., 0., 1., 0., 1., 0.5, 1., 4294967296.],
            vec![31., 2., 0., 0., 0., 1., 0.5],
            vec![32., 0.],
        ];
        for ops in refused {
            assert!(Drawing::parse(&ops, &red).is_err(), "{ops:?}");
        }
    }

    /// Each character a 10-wide box from the baseline up 8; ascent 8, descent 2.
    struct Boxes(Vec<(String, Font, bool)>);

    impl Shaper for Boxes {
        fn shape(&mut self, text: &str, font: &Font, rtl: bool) -> Shaped {
            self.0.push((text.to_owned(), font.clone(), rtl));
            let width = 10.0 * text.chars().count() as f64;
            Shaped {
                outline: rect_path(0.0, -8.0, width, 8.0),
                width,
                ascent: 8.0,
                descent: 2.0,
            }
        }
    }

    fn text_transform(ops: &[f64], texts: &[&str]) -> Affine {
        let texts: Vec<String> = texts.iter().map(|text| text.to_string()).collect();
        let drawing = Drawing::parse_with(
            ops,
            &[],
            &texts,
            FontBase::default(),
            &mut Boxes(Vec::new()),
        )
        .unwrap();
        match drawing.items().next() {
            Some(Item::Fill { transform, .. }) | Some(Item::Stroke { transform, .. }) => *transform,
            _ => panic!("expected the text"),
        }
    }

    #[test]
    fn text_is_aligned_dropped_to_its_baseline_and_narrowed_to_its_max_width() {
        // Left aligned on the alphabetic baseline: as shaped, at (5, 20).
        let plain = text_transform(&[38., 0., 5., 20., 0.], &["abcd"]);
        assert_eq!(plain, Affine::translate((5., 20.)));
        // Centred, from the top: half the 40 wide line left, the ascent down.
        let centred = text_transform(&[35., 4., 36., 0., 38., 0., 50., 20., 0.], &["abcd"]);
        assert_eq!(centred, Affine::translate((30., 28.)));
        // `end` in right-to-left is the left edge; bottom raises it by the descent.
        let end = text_transform(
            &[37., 1., 35., 1., 36., 5., 38., 0., 50., 20., 0.],
            &["abcd"],
        );
        assert_eq!(end, Affine::translate((50., 18.)));
        // Past maxWidth the line narrows to fit, then right-aligns at its narrowed width.
        let narrow = text_transform(&[35., 3., 38., 0., 50., 20., 1., 20.], &["abcd"]);
        assert_eq!(
            narrow,
            Affine::translate((30., 20.)) * Affine::scale_non_uniform(0.5, 1.)
        );
    }

    #[test]
    fn text_takes_its_font_and_a_bad_text_op_is_refused() {
        let texts = vec!["Inter\nserif".to_string(), "Hi".to_string()];
        let mut shaper = Boxes(Vec::new());
        let ops = [34., 16., 0., 700., 1., 0., 0., 37., 1., 39., 1., 0., 0., 0.];
        Drawing::parse_with(&ops, &[], &texts, FontBase::default(), &mut shaper).unwrap();
        let (text, font, rtl) = &shaper.0[0];
        assert_eq!((text.as_str(), *rtl), ("Hi", true));
        assert_eq!(
            *font,
            Font {
                size: 16.0,
                weight: 700.0,
                slant: Slant::Italic,
                families: vec![Arc::from("Inter")],
                generic: crate::text::style::Family::Serif,
                ..Font::default()
            }
        );
        let five = vec!["a\nb\nc\nd\ne\nsans".to_string()];
        assert!(
            Drawing::parse_with(
                &[34., 9., 0., 400., 0., 0., 0.],
                &[],
                &five,
                FontBase::default(),
                &mut NoText
            )
            .is_err()
        );
        let refused: [&[f64]; 7] = [
            &[38., 2., 0., 0., 0.],
            &[38., 1., 0., 0., 1., 0.],
            &[34., 16., 4., 400., 0., 0., 0.],
            &[34., -1., 0., 400., 0., 0., 0.],
            &[34., 16., 0., 2000., 0., 0., 0.],
            &[34., 16., 0., 400., 2., 91., 0.],
            &[38., 1., 0., 0.],
        ];
        for ops in refused {
            assert!(
                Drawing::parse_with(ops, &[], &texts, FontBase::default(), &mut NoText).is_err(),
                "{ops:?}"
            );
        }
        let long = vec!["x".repeat(limits::CANVAS_TEXT_BYTES + 1)];
        let error =
            Drawing::parse_with(&[], &[], &long, FontBase::default(), &mut NoText).unwrap_err();
        assert!(error.contains("bytes of text"), "{error}");
    }

    #[test]
    fn draw_image_names_each_source_once_and_takes_its_three_forms() {
        let texts = vec!["a.png".to_string(), "b.png".to_string()];
        let ops = [
            40., 0., 0., 1., 2., 40., 0., 1., 1., 2., 3., 4., 41., 0., 40., 1., 2., 0., 0., 5., 5.,
            1., 2., 3., 4.,
        ];
        let drawing =
            Drawing::parse_with(&ops, &[], &texts, FontBase::default(), &mut NoText).unwrap();
        assert_eq!(drawing.image_sources(), ["a.png", "b.png"]);
        let forms: Vec<_> = drawing
            .items()
            .map(|item| match item {
                Item::Image {
                    src,
                    source,
                    at,
                    size,
                    smooth,
                    ..
                } => (*src, *source, *at, *size, *smooth),
                _ => panic!("expected images"),
            })
            .collect();
        assert_eq!(
            forms,
            [
                (Src::Named(0), None, [1., 2.], None, 1),
                (Src::Named(0), None, [1., 2.], Some([3., 4.]), 1),
                (
                    Src::Named(1),
                    Some([0., 0., 5., 5.]),
                    [1., 2.],
                    Some([3., 4.]),
                    0
                ),
            ]
        );
        for bad in [vec![40., 0., 3., 0., 0.], vec![40., 0., 1., 0., 0., 1.]] {
            assert!(
                Drawing::parse_with(&bad, &[], &texts, FontBase::default(), &mut NoText).is_err()
            );
        }
        // The picture of a page's own web view would come back out through the canvas.
        for refused in ["a\0".into(), crate::scene::webview::picture_src("1/wv-1")] {
            assert!(
                Drawing::parse_with(
                    &[40., 0., 0., 0., 0.],
                    &[],
                    &[refused],
                    FontBase::default(),
                    &mut NoText
                )
                .is_err()
            );
        }
    }

    #[test]
    fn an_image_lands_on_its_destination_cut_to_the_source_inside_the_image() {
        // A 100 px image decoded at 50 px, its right half drawn into 20 x 40 at (10, 10).
        let (rect, placed) = image_placement(
            Some([50., 0., 100., 100.]),
            [10., 10.],
            Some([20., 40.]),
            [50., 50.],
            [100., 100.],
        )
        .unwrap();
        // Half the source lies past the image: half the destination stays empty.
        assert_eq!(rect, Rect::new(10., 10., 20., 50.));
        // Decoded pixel 25 is source pixel 50, the destination's left edge.
        assert_eq!(placed * Point::new(25., 0.), Point::new(10., 10.));
        assert_eq!(placed * Point::new(50., 50.), Point::new(20., 50.));
        // The three-number form takes the image's own size; a corner form keeps the image upright.
        let (whole, _) = image_placement(None, [0., 0.], None, [10., 10.], [40., 20.]).unwrap();
        assert_eq!(whole, Rect::new(0., 0., 40., 20.));
        let (flipped, _) =
            image_placement(None, [40., 20.], Some([-40., -20.]), [10., 10.], [40., 20.]).unwrap();
        assert_eq!(flipped, whole);
        let empty = |source| image_placement(Some(source), [0., 0.], None, [1., 1.], [1., 1.]);
        assert!(empty([0., 0., 0., 5.]).is_none(), "no source width");
        assert!(
            empty([5., 5., 1., 1.]).is_none(),
            "the source lies past the image"
        );
    }

    #[test]
    fn the_store_keeps_only_the_drawings_of_canvases_still_shown() {
        let canvas = |id: u64| Record {
            tag: tag::CANVAS,
            parent: None,
            key: "".into(),
            test_id: "".into(),
            text: "".into(),
            fields: vec![(field::CANVAS_DRAWING, serde_json::json!(id))].into(),
            refused: Vec::new(),
            identity: Default::default(),
        };
        let mut store = Store::default();
        store.insert(1, Arc::new(Drawing::empty()));
        store.insert(2, Arc::new(Drawing::empty()));
        store.keep_shown(&[canvas(2)], false);
        assert!(store.get(1).is_none());
        assert!(store.get(2).is_some());
    }

    #[test]
    fn a_relative_font_size_resolves_against_the_element_and_px_stays_fixed() {
        let texts = vec!["sans".to_string(), "A".to_string()];
        let base = FontBase {
            em: 20.0,
            rem: 18.0,
        };
        let sizes: Vec<f32> = [(12., 0.), (1.5, 1.), (1., 2.), (50., 3.)]
            .into_iter()
            .map(|(size, unit)| {
                let mut shaper = Boxes(Vec::new());
                let ops = [34., size, unit, 400., 2., -10., 0., 38., 1., 0., 0., 0.];
                Drawing::parse_with(&ops, &[], &texts, base, &mut shaper).unwrap();
                assert_eq!(shaper.0[0].1.slant, Slant::Oblique(-10.0));
                shaper.0[0].1.size
            })
            .collect();
        assert_eq!(sizes, [12.0, 30.0, 18.0, 10.0]);
        // A 0px font draws nothing and is no error.
        let mut shaper = Boxes(Vec::new());
        let ops = [34., 0., 0., 400., 0., 0., 0., 38., 1., 0., 0., 0.];
        let drawing = Drawing::parse_with(&ops, &[], &texts, base, &mut shaper).unwrap();
        assert!(shaper.0.is_empty() && drawing.items().next().is_none());
    }

    #[test]
    fn a_fixed_colour_travels_inline_and_paints_under_the_alpha() {
        // fillStyle = #10203080; fillRect; strokeStyle = accent (slot 0); strokeRect.
        let ops = [
            42., 270545024., 23., 0., 0., 1., 1., 6., 0., 24., 0., 0., 1., 1.,
        ];
        let drawing = Drawing::parse(&ops, &["accent".into()]).unwrap();
        let kinds: Vec<Ink> = drawing
            .items()
            .map(|item| match item {
                Item::Fill { ink, .. } | Item::Stroke { ink, .. } => *ink,
                _ => panic!("expected a fill and a stroke"),
            })
            .collect();
        assert_eq!(
            kinds,
            [Ink::Rgba([0x10, 0x20, 0x30, 0x80]), Ink::Color(Some(0))]
        );
        assert_eq!(drawing.styles, ["accent"]);
        let inks = inks(&drawing, [0; 4], |_| Ok([1, 2, 3, 255])).unwrap();
        let Some(Paint::Color(color)) = inks.paint(&kinds[0], 0.5) else {
            panic!("expected a colour");
        };
        assert_eq!(color.to_rgba8().to_u8_array(), [0x10, 0x20, 0x30, 64]);
        for bad in [-1., 0.5, 4294967296., f64::NAN] {
            assert!(Drawing::parse(&[42., bad], &[]).is_err(), "{bad}");
        }
    }
}
