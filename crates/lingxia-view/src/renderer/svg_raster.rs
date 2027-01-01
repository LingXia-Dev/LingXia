//! Rasterizes parsed `usvg::Tree` documents onto a `vello_common::pixmap::Pixmap` via `vello_cpu`.
//!
//! The runtime's one SVG rasterizer. `crate::svg::Picture` is the way to it: it keeps out what takes
//! too much to draw.

use super::raster::canvas::{Px, div255, scale_each};
use super::svg_filter;
use crate::pixmap::Pixmap;
use crate::scene::image::{Bitmap, Bucket, MAX_DIMENSION};
use kurbo::{Affine, BezPath, Cap, Join, PathEl, PathSeg, Rect, Shape, Stroke, Vec2};
use peniko::color::{AlphaColor, DynamicColor, Srgb};
use peniko::{
    BlendMode, ColorStop, Compose, Extend, Fill, ImageQuality, ImageSampler,
    InterpolationAlphaSpace, Mix,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;
use usvg::tiny_skia_path::PathSegment;
use vello_cpu::{RenderContext, Resources};

/// The longest side of any picture drawn here: vello rounds one up to 128 pixels, in 16 bits.
pub(super) const LONGEST: u16 = u16::MAX / 128 * 128;
/// The longest side of a pattern tile that is too large to keep whole: it is drawn smaller.
const MAX_PATTERN_TILE: u16 = 2048;

/// What one image may cost. A small file can ask for endless work (a dash every nanometre,
/// patterns within patterns), which nothing could stop once it runs.
pub(super) struct Budget {
    /// Roughly nanoseconds.
    time: Cell<u64>,
    /// Offscreen pixels, or as much memory, most of which stays until the image is done.
    pixels: Cell<u64>,
    exhausted: Cell<bool>,
    tiles: RefCell<HashMap<TileKey, Arc<Pixmap>>>,
    pictures: RefCell<HashMap<PictureKey, Option<Arc<Pixmap>>>>,
}

/// A pattern and the size of its tile.
type TileKey = (*const usvg::Pattern, u16, u16);
/// An embedded picture's bytes and the box it was decoded for.
type PictureKey = (*const Vec<u8>, Bucket);

impl Budget {
    const TIME: u64 = 4 << 30;
    const PIXELS: u64 = 64 << 20;
    /// Lines one path may become, at 16 bytes each.
    const LINES: f64 = (4 << 20) as f64;
    /// As Skia, which stops dashing there.
    const DASHES: f64 = 1e6;

    fn new() -> Self {
        Self {
            time: Cell::new(Self::TIME),
            pixels: Cell::new(Self::PIXELS),
            exhausted: Cell::new(false),
            tiles: RefCell::default(),
            pictures: RefCell::default(),
        }
    }

    /// False from the first cost too many on: nothing more is drawn, and the image fails.
    fn take(&self, from: &Cell<u64>, cost: u64) -> bool {
        match from.get().checked_sub(cost) {
            Some(left) if !self.exhausted.get() => from.set(left),
            _ => self.exhausted.set(true),
        }
        !self.exhausted.get()
    }

    /// `passes` over `width` × `height` pixels, on a surface of their own.
    pub(super) fn passes(&self, passes: usize, [width, height]: [usize; 2]) -> bool {
        let cost = area([width, height])
            .saturating_mul(passes as u64)
            .saturating_mul(4);
        self.take(&self.time, cost.max(1 << 15))
    }

    /// A layer over `bounds`: cleared and laid over what is beneath it, with some 128 bytes kept
    /// for each row of tiles.
    fn layer(&self, bounds: Rect) -> bool {
        self.take(&self.time, 1024 + (bounds.area() * 8.0) as u64)
            && self.take(&self.pixels, (bounds.height() * 8.0) as u64)
    }

    /// The colours vello works out for a shape filled with a gradient, and keeps until the image
    /// is done: as many as tell its closest stops apart.
    fn gradient(&self, stops: &[ColorStop]) -> bool {
        let ends = stops.iter().map(|stop| stop.offset).chain([1.0]);
        let starts = [0.0]
            .into_iter()
            .chain(stops.iter().map(|stop| stop.offset));
        let closest = ends
            .zip(starts)
            .map(|(end, start)| end - start)
            .filter(|apart| *apart > 0.0)
            .fold(1.0, f32::min);
        let told_apart = (closest.recip().ceil() as u64)
            .min(4096)
            .next_power_of_two();
        let least = 256 << stops.len().saturating_sub(2).min(2);
        self.take(
            &self.pixels,
            16 * stops.len() as u64 + told_apart.max(least),
        )
    }

    /// `width` × `height` pixels kept.
    pub(super) fn keep(&self, size: [usize; 2]) -> bool {
        self.keep_all(1, size)
    }

    /// `count` images of `size` pixels kept.
    pub(super) fn keep_all(&self, count: usize, size: [usize; 2]) -> bool {
        self.take(&self.pixels, area(size).saturating_mul(count as u64))
    }

    /// Whether a tile of `size` is drawn already, or can be kept.
    fn fits_tile(&self, pattern: *const usvg::Pattern, size: [f64; 2]) -> bool {
        let [width, height] = size;
        size.iter().all(|side| *side <= f64::from(LONGEST))
            && (width * height <= self.pixels.get() as f64
                || (self.tiles.borrow()).contains_key(&(pattern, width as u16, height as u16)))
    }

    /// Gives back what [`Budget::keep_all`] took.
    pub(super) fn release_all(&self, count: usize, size: [usize; 2]) {
        self.pixels
            .set(self.pixels.get() + area(size) * count as u64);
    }

    /// `count` surfaces of `width` × `height` pixels at once, on top of what is kept.
    pub(super) fn holds(&self, count: usize, size: [usize; 2]) -> bool {
        if area(size).saturating_mul(count as u64) > self.pixels.get() {
            self.exhausted.set(true);
        }
        !self.exhausted.get()
    }

    /// The embedded picture `data`, `source` pixels large, decoded for `bucket`; `None` when it
    /// does not decode.
    fn picture(
        &self,
        data: &Arc<Vec<u8>>,
        source: [f64; 2],
        bucket: Bucket,
    ) -> Option<Arc<Pixmap>> {
        let key = (Arc::as_ptr(data), bucket);
        let known = self.pictures.borrow().get(&key).cloned();
        if let Some(known) = known {
            return known;
        }
        // Past [`MAX_DIMENSION`] it is refused before its pixels are read.
        if !self.passes(
            4,
            source.map(|side| side.min(f64::from(MAX_DIMENSION)) as usize),
        ) {
            return None;
        }
        let pixmap = Bitmap::decode_raster_to(data, bucket)
            .inspect_err(|error| log::warn!(target: "lingxia_view", "a picture in an SVG: {error}"))
            .ok()
            .map(|bitmap| bitmap.pixels().clone())
            .filter(|p| self.keep([usize::from(p.width()), usize::from(p.height())]));
        self.pictures.borrow_mut().insert(key, pixmap.clone());
        pixmap
    }

    /// `path` filled, or stroked, on a canvas of `size` pixels.
    fn path(
        &self,
        path: &BezPath,
        transform: Affine,
        stroke: Option<Outline>,
        size: [u16; 2],
    ) -> bool {
        let scale = largest_scale(transform);
        let [width, height] = size.map(f64::from);
        // The most of one segment the canvas shows.
        let reach = 2.0 * (width + height);
        let (mut lines, mut long, mut curves) = (0.0, 0.0, 0.0);
        for segment in path.segments() {
            let length = length(&segment) * scale;
            long += length.min(reach);
            if !matches!(segment, PathSeg::Line(_)) {
                // A curve becomes about as many lines as the square root of its length in pixels.
                lines += length.sqrt();
                curves += 1.0;
            }
        }
        let canvas = Rect::new(0.0, 0.0, width, height);
        let area = if let Some(stroke) = stroke {
            let turns = path.elements().len() as f64 + 2.0 * stroke.dashes;
            // The lines of half a circle as wide as the stroke.
            let arc = 1.6 * stroke.width.sqrt();
            lines = 2.0 * (lines + curves * arc);
            if stroke.round {
                lines += turns * arc;
            }
            long = 2.0 * long + turns * stroke.corner.min(reach);
            (long / 2.0 * stroke.width).min(canvas.area())
        } else {
            let bounds = transform.transform_rect_bbox(path.control_box());
            bounds.intersect(canvas).area()
        };
        // vello lists every tile of 4 × 4 pixels a line crosses, in 8 bytes, and keeps about 32
        // for each one on the canvas.
        let tiles = long / 4.0;
        let time = if lines + tiles / 2.0 < Self::LINES {
            512 + ((lines + tiles) * 32.0 + area) as u64
        } else {
            u64::MAX
        };
        self.take(&self.time, time)
            && self.take(&self.pixels, 8 * tiles.min(canvas.area() / 16.0) as u64)
    }
}

/// In 64 bits: what an SVG asks for can be more than a 32-bit device can count.
fn area([width, height]: [usize; 2]) -> u64 {
    (width as u64).saturating_mul(height as u64)
}

/// A stroke, `width` pixels wide, in `dashes` pieces.
struct Outline {
    width: f64,
    /// The most pixels its outline takes to get round a corner or an end.
    corner: f64,
    /// It has round ends or corners.
    round: bool,
    dashes: f64,
}

/// The pixels a group is drawn into, and what is left for the image.
#[derive(Clone, Copy)]
pub(super) struct Target<'a> {
    pub size: [u16; 2],
    /// Where filters may look for what they bring in: two widths and heights around the whole
    /// picture, as `svg::budget` counts it, from this surface's corner.
    pub extent: Rect,
    pub budget: &'a Budget,
}

impl<'a> Target<'a> {
    pub(super) fn new(size: [u16; 2], budget: &'a Budget) -> Self {
        let [w, h] = size.map(f64::from);
        Self {
            size,
            extent: around(Rect::new(0.0, 0.0, w, h)),
            budget,
        }
    }

    /// The surface for `bounds`, whole pixels, of what this one is for.
    pub(super) fn part(self, bounds: Rect) -> Self {
        Self {
            size: [bounds.width() as u16, bounds.height() as u16],
            extent: self.extent - bounds.origin().to_vec2(),
            ..self
        }
    }
}

/// `picture` with two of its widths and heights on each side.
pub(super) fn around(picture: Rect) -> Rect {
    picture.inflate(2.0 * picture.width(), 2.0 * picture.height())
}

/// Rasterizes `tree` under `transform` into a premultiplied RGBA8 `Pixmap` of `width` × `height`.
/// Fails when that would take seconds or hundreds of megabytes.
pub(crate) fn render(
    tree: &usvg::Tree,
    transform: Affine,
    width: u16,
    height: u16,
) -> Result<Pixmap, String> {
    let budget = Budget::new();
    let size = [width, height];
    let mut pixmap = None;
    if width.max(height) <= LONGEST && budget.keep(size.map(usize::from)) {
        let mut context = RenderContext::new(width, height);
        let target = Target::new(size, &budget);
        render_group(&mut context, tree.root(), transform, target);
        if !budget.exhausted.get() {
            pixmap = Some(finish(context, size));
        }
    }
    pixmap.ok_or_else(|| "the SVG is too complex to draw".to_string())
}

/// What `context` (`width` × `height`) drew.
pub(super) fn finish(mut context: RenderContext, [width, height]: [u16; 2]) -> Pixmap {
    context.flush();
    let mut output = Pixmap::new(width, height);
    context.render(&mut output, &mut Resources::new());
    output
}

/// `group`'s children alone under `transform`, without what the group itself does to them.
pub(super) fn render_children(
    group: &usvg::Group,
    transform: Affine,
    target: Target<'_>,
) -> Pixmap {
    let mut context = RenderContext::new(target.size[0], target.size[1]);
    for node in group.children() {
        render_node(&mut context, node, transform, target);
    }
    finish(context, target.size)
}

/// Draws `pixmap` pixel for pixel, its corner at `at`.
pub(super) fn draw_pixmap(context: &mut RenderContext, pixmap: Pixmap, at: [f64; 2]) {
    let transform = Affine::translate((at[0], at[1]));
    draw_scaled(context, Arc::new(pixmap), transform, ImageQuality::Low);
}

/// Draws `pixmap` under `transform`, a unit for each of its pixels.
fn draw_scaled(
    context: &mut RenderContext,
    pixmap: Arc<Pixmap>,
    transform: Affine,
    quality: ImageQuality,
) {
    let rect = Rect::new(
        0.0,
        0.0,
        f64::from(pixmap.width()),
        f64::from(pixmap.height()),
    );
    context.set_transform(transform);
    context.set_paint(vello_cpu::Image {
        image: vello_cpu::ImageSource::Pixmap(pixmap),
        sampler: ImageSampler {
            quality,
            ..ImageSampler::default()
        },
    });
    context.reset_paint_transform();
    context.fill_rect(&rect);
}

fn render_group(
    context: &mut RenderContext,
    group: &usvg::Group,
    parent_transform: Affine,
    target: Target<'_>,
) {
    let transform = parent_transform * to_affine(group.transform());
    let opacity = group.opacity().get().clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return;
    }

    let blend_mode = map_blend_mode(group.blend_mode());
    let layered = group.isolate() || opacity < 1.0 || blend_mode != Mix::Normal;
    if layered {
        let blend =
            (blend_mode != Mix::Normal).then(|| BlendMode::new(blend_mode, Compose::SrcOver));
        let alpha = (opacity < 1.0).then_some(opacity);
        if !push_layer(context, group, transform, blend, alpha, target) {
            return;
        }
    }
    match group.mask() {
        Some(mask) => {
            if let Some((pixmap, at)) = masked(group, mask, transform, target) {
                draw_pixmap(context, pixmap, at);
            }
        }
        None => render_content(context, group, transform, target),
    }
    if layered {
        context.pop_layer();
    }
}

/// Opens a layer over the part of the canvas `group` can draw on, as vello clears and lays down
/// all of an unbounded one. False, with none open, when that is nowhere or the image is out of
/// budget.
fn push_layer(
    context: &mut RenderContext,
    group: &usvg::Group,
    transform: Affine,
    blend: Option<BlendMode>,
    alpha: Option<f32>,
    target: Target<'_>,
) -> bool {
    let [width, height] = target.size.map(f64::from);
    let canvas = Rect::new(0.0, 0.0, width, height);
    let bounds = layer_box(group, transform).intersect(canvas);
    if bounds.is_zero_area() || !target.budget.layer(bounds) {
        return false;
    }
    let clip = (bounds != canvas).then(|| bounds.to_path(0.1));
    context.set_transform(Affine::IDENTITY);
    context.set_fill_rule(Fill::NonZero);
    context.push_layer(clip.as_ref(), blend, alpha, None, None);
    true
}

/// What `group` can draw on. usvg measures a dashed line as a solid one, whose dashes' ends may lie
/// a little outside.
fn layer_box(group: &usvg::Group, transform: Affine) -> Rect {
    device_box(group.layer_bounding_box(), transform).inflate(2.0, 2.0)
}

/// `group`'s children, filtered and clipped: what its mask, opacity and blend mode apply to.
fn render_content(
    context: &mut RenderContext,
    group: &usvg::Group,
    transform: Affine,
    target: Target<'_>,
) {
    let clip = group.clip_path();
    let single = clip.and_then(single_clip_path);
    if let Some((path, rule, clip_transform)) = &single {
        let clip_transform = transform * *clip_transform;
        if !target.budget.path(path, clip_transform, None, target.size) {
            return;
        }
        context.set_transform(clip_transform);
        context.set_fill_rule(*rule);
        context.push_clip_layer(path);
    } else if clip.is_some() && !push_layer(context, group, transform, None, None, target) {
        return;
    }

    if group.filters().is_empty() {
        for node in group.children() {
            render_node(context, node, transform, target);
        }
    } else if let Some((pixmap, at)) = svg_filter::filtered(group, transform, target) {
        draw_pixmap(context, pixmap, at);
    }

    if let Some(clip) = clip {
        if single.is_none() {
            let bounds = layer_box(group, transform);
            apply_complex_clip(context, clip, transform, bounds, target.budget);
        }
        context.pop_layer();
    }
}

fn render_node(
    context: &mut RenderContext,
    node: &usvg::Node,
    parent_transform: Affine,
    target: Target<'_>,
) {
    match node {
        usvg::Node::Group(group) => render_group(context, group, parent_transform, target),
        usvg::Node::Path(path) => render_path(context, path, parent_transform, target.budget),
        usvg::Node::Text(text) => {
            render_group(context, text.flattened(), parent_transform, target);
        }
        usvg::Node::Image(image) => render_image(context, image, parent_transform, target),
    }
}

/// Draws an embedded picture at its own size, which the group around it fits to its box.
fn render_image(
    context: &mut RenderContext,
    image: &usvg::Image,
    transform: Affine,
    target: Target<'_>,
) {
    if !image.is_visible() {
        return;
    }
    let data = match image.kind() {
        // No caller lets one in: nothing bounds what it unpacks to.
        usvg::ImageKind::SVG(_) => return,
        usvg::ImageKind::JPEG(data)
        | usvg::ImageKind::PNG(data)
        | usvg::ImageKind::GIF(data)
        | usvg::ImageKind::WEBP(data) => data,
    };
    let size = [image.size().width(), image.size().height()].map(f64::from);
    let [sx, sy] = scales(transform);
    let side = |shown: f64| shown.ceil().clamp(1.0, f64::from(MAX_DIMENSION)) as u32;
    let bucket = Bucket {
        width: side(size[0] * sx),
        height: side(size[1] * sy),
    };
    let Some(pixmap) = target.budget.picture(data, size, bucket) else {
        return;
    };
    let fit = Affine::scale_non_uniform(
        size[0] / f64::from(pixmap.width()),
        size[1] / f64::from(pixmap.height()),
    );
    let quality = match image.rendering_mode() {
        usvg::ImageRendering::OptimizeSpeed
        | usvg::ImageRendering::CrispEdges
        | usvg::ImageRendering::Pixelated => ImageQuality::Low,
        _ => ImageQuality::Medium,
    };
    draw_scaled(context, pixmap, transform * fit, quality);
}

fn render_path(context: &mut RenderContext, path: &usvg::Path, transform: Affine, budget: &Budget) {
    if !path.is_visible() {
        return;
    }
    let bez = to_bez_path(path.data());
    if bez.is_empty() {
        return;
    }

    let smooth = path.rendering_mode().use_shape_antialiasing();
    context.set_aliasing_threshold((!smooth).then_some(127));
    match path.paint_order() {
        usvg::PaintOrder::FillAndStroke => {
            if let Some(fill) = path.fill() {
                draw_fill(context, &bez, fill, transform, budget);
            }
            if let Some(stroke) = path.stroke() {
                draw_stroke(context, &bez, stroke, transform, budget);
            }
        }
        usvg::PaintOrder::StrokeAndFill => {
            if let Some(stroke) = path.stroke() {
                draw_stroke(context, &bez, stroke, transform, budget);
            }
            if let Some(fill) = path.fill() {
                draw_fill(context, &bez, fill, transform, budget);
            }
        }
    }
    context.set_aliasing_threshold(None);
}

fn draw_fill(
    context: &mut RenderContext,
    bez: &BezPath,
    fill: &usvg::Fill,
    transform: Affine,
    budget: &Budget,
) {
    let opacity = fill.opacity().get().clamp(0.0, 1.0);
    let size = [context.width(), context.height()];
    if opacity <= 0.0 || !budget.path(bez, transform, None, size) {
        return;
    }
    context.set_transform(transform);
    if !apply_paint(context, fill.paint(), opacity, transform, 1.0, budget) {
        return;
    }
    context.set_fill_rule(map_fill_rule(fill.rule()));
    context.fill_path(bez);
    context.reset_paint_transform();
}

fn draw_stroke(
    context: &mut RenderContext,
    bez: &BezPath,
    stroke: &usvg::Stroke,
    transform: Affine,
    budget: &Budget,
) {
    let opacity = stroke.opacity().get().clamp(0.0, 1.0);
    let width = f64::from(stroke.width().get());
    if opacity <= 0.0 || width <= 0.0 {
        return;
    }
    // The path is stroked at its size on screen: vello takes the precision of a stroke's curves
    // from the transform's diagonal, which a turned path does not have.
    let scale = largest_scale(transform);
    let zoom = scale.max(1.0);
    context.set_transform(transform * Affine::scale(1.0 / zoom));
    if !apply_paint(context, stroke.paint(), opacity, transform, zoom, budget) {
        return;
    }
    let width = width * zoom;
    let cap = map_line_cap(stroke.linecap());
    let mut path = Affine::scale(zoom) * bez;
    let mut style = Stroke::new(width)
        .with_caps(cap)
        .with_join(map_line_join(stroke.linejoin()))
        .with_miter_limit(f64::from(stroke.miterlimit().get()));
    // Too short to see, long enough for kurbo to give it caps.
    let dot = width * 0.01;
    if cap != Cap::Butt {
        path = with_dots(path, dot);
    }
    let mut pieces = 0.0;
    if let Some(mut dashes) = dashes(stroke, zoom) {
        let long: f64 = path.segments().map(|segment| length(&segment)).sum();
        let count = long / dashes.iter().sum::<f64>() * (dashes.len() / 2) as f64;
        if count > Budget::DASHES || !budget.take(&budget.time, count as u64 * 1024) {
            return;
        }
        pieces = count;
        if cap != Cap::Butt {
            for dash in dashes.as_chunks_mut::<2>().0 {
                if dash[0] == 0.0 && dash[1] > dot {
                    *dash = [dot, dash[1] - dot];
                }
            }
        }
        style = style.with_dashes(f64::from(stroke.dashoffset()) * zoom, &dashes);
    }
    let shown = f64::from(stroke.width().get()) * scale;
    let miter = if style.join == Join::Miter {
        style.miter_limit
    } else {
        0.0
    };
    let outline = Outline {
        width: shown,
        corner: shown * miter.max(2.0),
        round: cap == Cap::Round || style.join == Join::Round,
        dashes: pieces,
    };
    let size = [context.width(), context.height()];
    if !budget.path(bez, transform, Some(outline), size) {
        return;
    }
    context.set_stroke(style);
    context.stroke_path(&path);
    context.reset_paint_transform();
}

/// The dash and gap lengths of `stroke` scaled by `zoom`; `None` for a solid line.
fn dashes(stroke: &usvg::Stroke, zoom: f64) -> Option<Vec<f64>> {
    let dashes: Vec<f64> = stroke
        .dasharray()?
        .iter()
        .map(|&length| f64::from(length) * zoom)
        .collect();
    (dashes.iter().sum::<f64>() > 0.0).then_some(dashes)
}

/// `path` with each subpath that goes nowhere made `length` long.
fn with_dots(path: BezPath, length: f64) -> BezPath {
    let mut elements = path.into_elements();
    for subpath in elements.chunk_by_mut(|_, next| !matches!(next, PathEl::MoveTo(_))) {
        let [PathEl::MoveTo(start), rest @ ..] = subpath else {
            continue;
        };
        let start = *start;
        let stays = |element: &PathEl| match *element {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => p == start,
            PathEl::QuadTo(a, p) => [a, p] == [start; 2],
            PathEl::CurveTo(a, b, p) => [a, b, p] == [start; 3],
            PathEl::ClosePath => true,
        };
        if rest.iter().all(stays) {
            rest.fill(PathEl::LineTo(start + Vec2::new(length, 0.0)));
        }
    }
    BezPath::from_vec(elements)
}

/// Device pixels per user unit along each axis.
pub(super) fn scales(transform: Affine) -> [f64; 2] {
    let [a, b, c, d, ..] = transform.as_coeffs();
    [a.hypot(b), c.hypot(d)]
}

fn largest_scale(transform: Affine) -> f64 {
    let [x, y] = scales(transform);
    x.max(y)
}

/// Applies `paint` to `context`, returning `false` when it paints nothing. The path to paint is
/// drawn `zoom` times its size in user space, which `transform` takes to the canvas.
fn apply_paint(
    context: &mut RenderContext,
    paint: &usvg::Paint,
    opacity: f32,
    transform: Affine,
    zoom: f64,
    budget: &Budget,
) -> bool {
    match paint {
        usvg::Paint::Color(color) => {
            let alpha = (opacity * 255.0).round().clamp(0.0, 255.0) as u8;
            if alpha == 0 {
                return false;
            }
            context.set_paint(AlphaColor::<Srgb>::from_rgba8(
                color.red,
                color.green,
                color.blue,
                alpha,
            ));
            context.reset_paint_transform();
            true
        }
        usvg::Paint::LinearGradient(grad) => {
            let Some(mut stops) = build_stops(grad.stops()) else {
                return false;
            };
            // Without a length, SVG paints the last colour and vello the first.
            if (grad.x1(), grad.y1()) == (grad.x2(), grad.y2()) {
                stops.drain(..stops.len() - 1);
            }
            let gradient = peniko::Gradient::new_linear(
                (f64::from(grad.x1()), f64::from(grad.y1())),
                (f64::from(grad.x2()), f64::from(grad.y2())),
            )
            .with_extend(map_spread(grad.spread_method()))
            .with_stops(stops.as_slice())
            .with_interpolation_alpha_space(InterpolationAlphaSpace::Unpremultiplied)
            .multiply_alpha(opacity);
            if !budget.gradient(&stops) {
                return false;
            }
            context.set_paint(gradient);
            context.set_paint_transform(Affine::scale(zoom) * to_affine(grad.transform()));
            true
        }
        usvg::Paint::RadialGradient(grad) => {
            let Some(stops) = build_stops(grad.stops()) else {
                return false;
            };
            if !budget.gradient(&stops) {
                return false;
            }
            let gradient = peniko::Gradient::new_two_point_radial(
                (f64::from(grad.fx()), f64::from(grad.fy())),
                grad.fr().get(),
                (f64::from(grad.cx()), f64::from(grad.cy())),
                grad.r().get(),
            )
            .with_extend(map_spread(grad.spread_method()))
            .with_stops(stops.as_slice())
            .with_interpolation_alpha_space(InterpolationAlphaSpace::Unpremultiplied)
            .multiply_alpha(opacity);
            context.set_paint(gradient);
            context.set_paint_transform(Affine::scale(zoom) * to_affine(grad.transform()));
            true
        }
        usvg::Paint::Pattern(pattern) => {
            apply_pattern_paint(context, pattern, opacity, transform, zoom, budget)
        }
    }
}

fn apply_pattern_paint(
    context: &mut RenderContext,
    pattern: &Arc<usvg::Pattern>,
    opacity: f32,
    transform: Affine,
    zoom: f64,
    budget: &Budget,
) -> bool {
    let rect = pattern.rect();
    let (pw, ph) = (f64::from(rect.width()), f64::from(rect.height()));
    if !(pw > 0.0 && ph > 0.0) {
        return false;
    }
    let pattern_transform = to_affine(pattern.transform());
    let [sx, sy] = scales(transform * pattern_transform);
    let id = Arc::as_ptr(pattern);
    let whole = [pw * sx, ph * sy].map(|side| side.round().max(1.0));
    let [tile_w, tile_h] = if budget.fits_tile(id, whole) {
        whole
    } else {
        whole.map(|side| side.min(f64::from(MAX_PATTERN_TILE)))
    }
    .map(|side| side as u16);
    let scale_x = f64::from(tile_w) / pw;
    let scale_y = f64::from(tile_h) / ph;

    let key = (id, tile_w, tile_h);
    let drawn = budget.tiles.borrow().get(&key).cloned();
    let tile = match drawn {
        Some(tile) => tile,
        None => {
            let size = [tile_w, tile_h];
            let pixels = size.map(usize::from);
            if !(budget.keep(pixels) && budget.passes(2, pixels)) {
                return false;
            }
            let mut tile_ctx = RenderContext::new(tile_w, tile_h);
            // The content is already relative to the tile's corner.
            let tile_base = Affine::scale_non_uniform(scale_x, scale_y);
            render_group(
                &mut tile_ctx,
                pattern.root(),
                tile_base,
                Target::new(size, budget),
            );
            let tile = Arc::new(finish(tile_ctx, size));
            budget.tiles.borrow_mut().insert(key, tile.clone());
            tile
        }
    };

    let paint = vello_cpu::Image {
        image: vello_cpu::ImageSource::Pixmap(tile),
        sampler: ImageSampler {
            x_extend: Extend::Repeat,
            y_extend: Extend::Repeat,
            quality: ImageQuality::Medium,
            alpha: opacity,
        },
    };
    context.set_paint(paint);
    context.set_paint_transform(
        Affine::scale(zoom)
            * pattern_transform
            * Affine::translate((f64::from(rect.x()), f64::from(rect.y())))
            * Affine::scale_non_uniform(1.0 / scale_x, 1.0 / scale_y),
    );
    true
}

fn build_stops(stops: &[usvg::Stop]) -> Option<Vec<ColorStop>> {
    if stops.is_empty() {
        return None;
    }
    let mut out: Vec<ColorStop> = stops
        .iter()
        .map(|stop| {
            let c = stop.color();
            let alpha = (stop.opacity().get().clamp(0.0, 1.0) * 255.0).round() as u8;
            ColorStop {
                offset: stop.offset().get(),
                color: DynamicColor::from_alpha_color(AlphaColor::<Srgb>::from_rgba8(
                    c.red, c.green, c.blue, alpha,
                )),
            }
        })
        .collect();
    if out.len() == 1 {
        let only = out[0];
        out = vec![
            ColorStop {
                offset: 0.0,
                ..only
            },
            ColorStop {
                offset: 1.0,
                ..only
            },
        ];
    }
    Some(out)
}

/// Returns `(path, rule, transform)` when `clip` contains a single plain path with no nested clip.
fn single_clip_path(clip: &usvg::ClipPath) -> Option<(BezPath, Fill, Affine)> {
    if clip.clip_path().is_some()
        || clip.root().clip_path().is_some()
        || clip.root().mask().is_some()
    {
        return None;
    }
    let children = clip.root().children();
    if children.len() != 1 {
        return None;
    }
    let usvg::Node::Path(path) = &children[0] else {
        return None;
    };
    if !path.is_visible() {
        return None;
    }
    let bez = to_bez_path(path.data());
    if bez.is_empty() {
        return None;
    }
    let rule = path
        .fill()
        .map_or(Fill::NonZero, |fill| map_fill_rule(fill.rule()));
    let transform = to_affine(clip.transform()) * to_affine(clip.root().transform());
    Some((bez, rule, transform))
}

/// Applies a multi-shape or nested SVG `<clipPath>` onto the current isolated layer, which covers
/// `bounds`, via `DestIn`.
fn apply_complex_clip(
    context: &mut RenderContext,
    clip: &usvg::ClipPath,
    parent_transform: Affine,
    bounds: Rect,
    budget: &Budget,
) {
    let canvas = [context.width(), context.height()].map(f64::from);
    let bounds = bounds.intersect(Rect::new(0.0, 0.0, canvas[0], canvas[1]));
    if !budget.layer(bounds) {
        return;
    }
    context.set_transform(Affine::IDENTITY);
    context.push_layer(
        None,
        Some(BlendMode::new(Mix::Normal, Compose::DestIn)),
        None,
        None,
        None,
    );
    let clip_transform = parent_transform * to_affine(clip.transform());
    render_clip_group(context, clip.root(), clip_transform, bounds, budget);
    if let Some(nested) = clip.clip_path() {
        apply_complex_clip(context, nested, clip_transform, bounds, budget);
    }
    context.pop_layer();
}

fn render_clip_group(
    context: &mut RenderContext,
    group: &usvg::Group,
    parent_transform: Affine,
    bounds: Rect,
    budget: &Budget,
) {
    if !budget.take(&budget.time, 1 << 12) {
        return;
    }
    let transform = parent_transform * to_affine(group.transform());
    let clip = group.clip_path();
    if clip.is_some() {
        if !budget.layer(bounds) {
            return;
        }
        context.set_transform(Affine::IDENTITY);
        context.push_layer(None, None, None, None, None);
    }
    for node in group.children() {
        match node {
            usvg::Node::Group(sub) => render_clip_group(context, sub, transform, bounds, budget),
            usvg::Node::Path(path) if path.is_visible() => {
                let bez = to_bez_path(path.data());
                let size = [context.width(), context.height()];
                if bez.is_empty() || !budget.path(&bez, transform, None, size) {
                    continue;
                }
                let rule = path
                    .fill()
                    .map_or(Fill::NonZero, |fill| map_fill_rule(fill.rule()));
                context.set_transform(transform);
                context.set_paint(AlphaColor::<Srgb>::from_rgba8(255, 255, 255, 255));
                context.set_fill_rule(rule);
                context.fill_path(&bez);
            }
            usvg::Node::Text(text) => {
                render_clip_group(context, text.flattened(), transform, bounds, budget);
            }
            _ => {}
        }
    }
    if let Some(clip) = clip {
        apply_complex_clip(context, clip, transform, bounds, budget);
        context.pop_layer();
    }
}

/// `group`'s content under `mask`, and the canvas point the pixels' corner lies at; `None` when
/// they meet nowhere on the canvas.
fn masked(
    group: &usvg::Group,
    mask: &usvg::Mask,
    transform: Affine,
    target: Target<'_>,
) -> Option<(Pixmap, [f64; 2])> {
    let [width, height] = target.size.map(f64::from);
    let bounds = device_box(group.layer_bounding_box(), transform)
        .intersect(device_box(mask.rect(), transform))
        .intersect(Rect::new(0.0, 0.0, width, height));
    if !(bounds.width() >= 1.0 && bounds.height() >= 1.0) {
        return None;
    }
    let target = target.part(bounds);
    let size = target.size;
    let pixels = size.map(usize::from);
    if !(target.budget.keep(pixels) && target.budget.passes(2, pixels)) {
        return None;
    }
    let transform = Affine::translate((-bounds.x0, -bounds.y0)) * transform;
    let mut context = RenderContext::new(size[0], size[1]);
    render_content(&mut context, group, transform, target);
    let mut pixmap = finish(context, size);
    let amounts = coverage(mask, transform, target)?;
    scale_each(
        pixmap.data_as_u8_slice_mut().as_chunks_mut::<4>().0,
        &amounts,
    );
    pixmap.set_may_have_transparency(true);
    Some((pixmap, [bounds.x0, bounds.y0]))
}

/// How much of each pixel `mask` lets through.
fn coverage(mask: &usvg::Mask, transform: Affine, target: Target<'_>) -> Option<Vec<u8>> {
    let size = target.size;
    if !target.budget.passes(2, size.map(usize::from)) {
        return None;
    }
    let mut context = RenderContext::new(size[0], size[1]);
    context.set_transform(transform);
    context.push_clip_layer(&to_rect(mask.rect()).to_path(0.1));
    render_group(&mut context, mask.root(), transform, target);
    context.pop_layer();
    let pixmap = finish(context, size);
    // Premultiplied colours carry the alpha already: their luminance is the mask's.
    let amount = |p: &Px| match mask.kind() {
        usvg::MaskType::Alpha => p[3],
        usvg::MaskType::Luminance => {
            let [r, g, b, _] = p.map(f32::from);
            (0.2126 * r + 0.7152 * g + 0.0722 * b).round() as u8
        }
    };
    let pixels = pixmap.data_as_u8_slice().as_chunks::<4>().0;
    let mut amounts: Vec<u8> = pixels.iter().map(amount).collect();
    if let Some(nested) = mask.mask() {
        for (amount, inner) in amounts.iter_mut().zip(coverage(nested, transform, target)?) {
            *amount = div255(u32::from(*amount) * u32::from(inner)) as u8;
        }
    }
    Some(amounts)
}

/// The whole device pixels `rect` touches.
pub(super) fn device_box(rect: usvg::NonZeroRect, transform: Affine) -> Rect {
    transform.transform_rect_bbox(to_rect(rect)).expand()
}

fn to_rect(rect: usvg::NonZeroRect) -> Rect {
    Rect::new(
        f64::from(rect.x()),
        f64::from(rect.y()),
        f64::from(rect.x() + rect.width()),
        f64::from(rect.y() + rect.height()),
    )
}

/// The length of a segment's control polygon, at least its own.
fn length(segment: &PathSeg) -> f64 {
    match *segment {
        PathSeg::Line(l) => l.p0.distance(l.p1),
        PathSeg::Quad(q) => q.p0.distance(q.p1) + q.p1.distance(q.p2),
        PathSeg::Cubic(c) => c.p0.distance(c.p1) + c.p1.distance(c.p2) + c.p2.distance(c.p3),
    }
}

fn to_affine(t: usvg::Transform) -> Affine {
    Affine::new([
        f64::from(t.sx),
        f64::from(t.ky),
        f64::from(t.kx),
        f64::from(t.sy),
        f64::from(t.tx),
        f64::from(t.ty),
    ])
}

fn to_bez_path(path: &usvg::tiny_skia_path::Path) -> BezPath {
    let mut bez = BezPath::new();
    for seg in path.segments() {
        match seg {
            PathSegment::MoveTo(p) => bez.move_to((f64::from(p.x), f64::from(p.y))),
            PathSegment::LineTo(p) => bez.line_to((f64::from(p.x), f64::from(p.y))),
            PathSegment::QuadTo(p0, p1) => bez.quad_to(
                (f64::from(p0.x), f64::from(p0.y)),
                (f64::from(p1.x), f64::from(p1.y)),
            ),
            PathSegment::CubicTo(p0, p1, p2) => bez.curve_to(
                (f64::from(p0.x), f64::from(p0.y)),
                (f64::from(p1.x), f64::from(p1.y)),
                (f64::from(p2.x), f64::from(p2.y)),
            ),
            PathSegment::Close => bez.close_path(),
        }
    }
    bez
}

fn map_fill_rule(rule: usvg::FillRule) -> Fill {
    match rule {
        usvg::FillRule::NonZero => Fill::NonZero,
        usvg::FillRule::EvenOdd => Fill::EvenOdd,
    }
}

fn map_line_cap(cap: usvg::LineCap) -> Cap {
    match cap {
        usvg::LineCap::Butt => Cap::Butt,
        usvg::LineCap::Round => Cap::Round,
        usvg::LineCap::Square => Cap::Square,
    }
}

fn map_line_join(join: usvg::LineJoin) -> Join {
    match join {
        usvg::LineJoin::Miter | usvg::LineJoin::MiterClip => Join::Miter,
        usvg::LineJoin::Round => Join::Round,
        usvg::LineJoin::Bevel => Join::Bevel,
    }
}

fn map_spread(spread: usvg::SpreadMethod) -> Extend {
    match spread {
        usvg::SpreadMethod::Pad => Extend::Pad,
        usvg::SpreadMethod::Reflect => Extend::Reflect,
        usvg::SpreadMethod::Repeat => Extend::Repeat,
    }
}

pub(super) fn map_blend_mode(mode: usvg::BlendMode) -> Mix {
    match mode {
        usvg::BlendMode::Normal => Mix::Normal,
        usvg::BlendMode::Multiply => Mix::Multiply,
        usvg::BlendMode::Screen => Mix::Screen,
        usvg::BlendMode::Overlay => Mix::Overlay,
        usvg::BlendMode::Darken => Mix::Darken,
        usvg::BlendMode::Lighten => Mix::Lighten,
        usvg::BlendMode::ColorDodge => Mix::ColorDodge,
        usvg::BlendMode::ColorBurn => Mix::ColorBurn,
        usvg::BlendMode::HardLight => Mix::HardLight,
        usvg::BlendMode::SoftLight => Mix::SoftLight,
        usvg::BlendMode::Difference => Mix::Difference,
        usvg::BlendMode::Exclusion => Mix::Exclusion,
        usvg::BlendMode::Hue => Mix::Hue,
        usvg::BlendMode::Saturation => Mix::Saturation,
        usvg::BlendMode::Color => Mix::Color,
        usvg::BlendMode::Luminosity => Mix::Luminosity,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rasterize(svg: &str, width: u16, height: u16) -> Pixmap {
        try_rasterize(svg, width, height).unwrap()
    }

    fn try_rasterize(svg: &str, width: u16, height: u16) -> Result<Pixmap, String> {
        let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).unwrap();
        let size = tree.size();
        let transform = Affine::scale_non_uniform(
            f64::from(width) / f64::from(size.width()),
            f64::from(height) / f64::from(size.height()),
        );
        render(&tree, transform, width, height)
    }

    fn pixel_at(pixmap: &Pixmap, x: u16, y: u16) -> [u8; 4] {
        let idx = (usize::from(y) * usize::from(pixmap.width()) + usize::from(x)) * 4;
        pixmap.data_as_u8_slice()[idx..idx + 4].try_into().unwrap()
    }

    #[test]
    fn fills_strokes_and_group_opacity_render_as_premultiplied_rgba() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20">
            <g opacity="0.5"><rect x="0" y="0" width="10" height="20" fill="#ff0000"/></g>
            <line x1="15" y1="0" x2="15" y2="20" stroke="#0000ff" stroke-width="4"/>
        </svg>"##;
        let pixmap = rasterize(svg, 20, 20);
        let left = pixel_at(&pixmap, 4, 10);
        assert!(
            left[0].abs_diff(128) <= 2
                && left[1] == 0
                && left[2] == 0
                && left[3].abs_diff(128) <= 2
        );
        assert_eq!(pixel_at(&pixmap, 15, 10), [0, 0, 255, 255]);
    }

    #[test]
    fn linear_gradient_and_clip_path_render() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
            <defs>
                <linearGradient id="g" x1="0" y1="0" x2="1" y2="0">
                    <stop offset="0" stop-color="#ff0000"/>
                    <stop offset="1" stop-color="#0000ff"/>
                </linearGradient>
                <clipPath id="c"><rect x="0" y="0" width="10" height="10"/></clipPath>
            </defs>
            <rect width="20" height="10" fill="url(#g)" clip-path="url(#c)"/>
        </svg>"##;
        let pixmap = rasterize(svg, 20, 10);
        let inside = pixel_at(&pixmap, 1, 5);
        assert!(inside[0] > 200 && inside[3] == 255);
        assert_eq!(pixel_at(&pixmap, 15, 5), [0, 0, 0, 0]);
    }

    #[test]
    fn a_gradient_mixes_colours_before_their_alpha() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="10">
            <defs>
                <linearGradient id="g">
                    <stop offset="0" stop-color="#ff0000"/>
                    <stop offset="1" stop-color="#0000ff" stop-opacity="0.2"/>
                </linearGradient>
            </defs>
            <rect width="100" height="10" fill="url(#g)"/>
        </svg>"##;
        // Halfway: (127, 0, 127) at 0.6 alpha. Mixed premultiplied, blue would be 26.
        let [r, g, b, a] = pixel_at(&rasterize(svg, 100, 10), 50, 5);
        assert!(r.abs_diff(77) <= 3 && g == 0 && b.abs_diff(77) <= 3 && a.abs_diff(153) <= 3);
    }

    #[test]
    fn a_gradient_without_a_length_paints_its_last_colour() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
            <defs>
                <linearGradient id="g" x1="0" x2="0">
                    <stop offset="0" stop-color="#ff0000"/>
                    <stop offset="1" stop-color="#0000ff"/>
                </linearGradient>
            </defs>
            <rect width="10" height="10" fill="url(#g)"/>
        </svg>"##;
        assert_eq!(pixel_at(&rasterize(svg, 10, 10), 5, 5), [0, 0, 255, 255]);
    }

    #[test]
    fn crisp_edges_leave_no_seam_between_touching_shapes() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="3" height="3" shape-rendering="crispEdges">
            <path d="M0 0H3V1H0Z"/><path d="M0 1H3V2H0Z"/><path d="M0 2H3V3H0Z"/>
        </svg>"##;
        let pixmap = rasterize(svg, 10, 10);
        assert!(
            pixmap
                .data_as_u8_slice()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[3] == 255)
        );
    }

    #[test]
    fn a_radial_gradient_starts_at_its_focal_radius() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
            <defs>
                <radialGradient id="g" cx="0.5" cy="0.5" r="0.5" fr="0.3">
                    <stop offset="0" stop-color="#ff0000"/>
                    <stop offset="1" stop-color="#0000ff"/>
                </radialGradient>
            </defs>
            <rect width="100" height="100" fill="url(#g)"/>
        </svg>"##;
        let pixmap = rasterize(svg, 100, 100);
        assert_eq!(pixel_at(&pixmap, 65, 50), [255, 0, 0, 255]);
        let [r, _, b, _] = pixel_at(&pixmap, 90, 50);
        assert!(r.abs_diff(127) <= 8 && b.abs_diff(127) <= 8);
    }

    #[test]
    fn a_pattern_tiles_from_its_shapes_corner() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
            <defs>
                <pattern id="p" width="0.5" height="1">
                    <rect width="5" height="10" fill="#ff0000"/>
                </pattern>
            </defs>
            <rect x="10" y="10" width="20" height="10" fill="url(#p)"/>
        </svg>"##;
        for scale in [1, 3] {
            let pixmap = rasterize(svg, 40 * scale, 20 * scale);
            let at = |x: u16| pixel_at(&pixmap, x * scale, 15 * scale);
            assert_eq!(at(12), [255, 0, 0, 255]);
            assert_eq!(at(17), [0, 0, 0, 0]);
            assert_eq!(at(22), [255, 0, 0, 255]);
            assert_eq!(at(27), [0, 0, 0, 0]);
        }
    }

    #[test]
    fn dashes_without_a_length_draw_as_dots() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="10">
            <path d="M5 5H55" stroke="#ff0000" stroke-width="4" stroke-linecap="round"
                stroke-dasharray="0 10" stroke-dashoffset="-20"/>
        </svg>"##;
        let pixmap = rasterize(svg, 60, 10);
        for x in [5, 15, 25, 35, 45] {
            assert_eq!(pixel_at(&pixmap, x, 5), [255, 0, 0, 255], "the dot at {x}");
            assert_eq!(
                pixel_at(&pixmap, x + 5, 5),
                [0, 0, 0, 0],
                "after the dot at {x}"
            );
        }
    }

    #[test]
    fn a_subpath_that_goes_nowhere_gets_a_length() {
        let path = |d: &str| BezPath::from_svg(d).unwrap();
        assert_eq!(
            with_dots(path("M1 1L1 1M2 2L3 2M4 4Z"), 0.5),
            path("M1 1L1.5 1M2 2L3 2M4 4L4.5 4")
        );
    }

    #[test]
    fn a_turned_stroke_is_as_smooth_as_an_upright_one() {
        let draw = |path: &str| {
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" fill="none" stroke="#000">{path}</svg>"##
            );
            rasterize(&svg, 960, 960)
        };
        let turned = draw(r#"<path transform="rotate(90 12 12)" d="M4 12C4 2 20 22 20 12"/>"#);
        let upright = draw(r#"<path d="M12 4C22 4 2 20 12 20"/>"#);
        let differing = turned
            .data_as_u8_slice()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(upright.data_as_u8_slice().as_chunks::<4>().0)
            .filter(|(a, b)| a[3].abs_diff(b[3]) > 128)
            .count();
        assert!(differing < 100, "{differing} pixels differ");
    }

    #[test]
    fn a_filter_graph_draws_a_shadow_under_its_source() {
        // As design tools export a drop shadow.
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
            <defs>
                <filter id="f" x="0" y="0" width="100" height="100" filterUnits="userSpaceOnUse">
                    <feFlood flood-opacity="0" result="clear"/>
                    <feColorMatrix in="SourceAlpha" values="0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 127 0"/>
                    <feOffset dy="8"/>
                    <feGaussianBlur stdDeviation="6"/>
                    <feColorMatrix values="0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0.5 0"/>
                    <feBlend in2="clear" result="shadow"/>
                    <feBlend in="SourceGraphic" in2="shadow"/>
                </filter>
            </defs>
            <g filter="url(#f)"><rect x="25" y="20" width="50" height="50" fill="#ffffff"/></g>
        </svg>"##;
        let pixmap = rasterize(svg, 100, 100);
        assert_eq!(pixel_at(&pixmap, 50, 45), [255, 255, 255, 255]);
        let [r, g, b, a] = pixel_at(&pixmap, 50, 76);
        assert_eq!([r, g, b], [0, 0, 0]);
        assert!((60..=95).contains(&a), "{a}");
        assert_eq!(pixel_at(&pixmap, 50, 8), [0, 0, 0, 0]);
    }

    #[test]
    fn a_filter_merges_results_by_name_and_reads_past_the_canvas() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
            <defs>
                <filter id="f" x="-20" y="0" width="40" height="10" filterUnits="userSpaceOnUse">
                    <feOffset dx="10" result="moved"/>
                    <feMerge><feMergeNode in="moved"/><feMergeNode in="SourceGraphic"/></feMerge>
                </filter>
            </defs>
            <g filter="url(#f)">
                <rect x="-8" y="0" width="5" height="10" fill="#0000ff"/>
                <rect x="8" y="0" width="1" height="10" fill="#ff0000"/>
            </g>
        </svg>"##;
        let pixmap = rasterize(svg, 20, 10);
        assert_eq!(pixel_at(&pixmap, 4, 5), [0, 0, 255, 255]);
        assert_eq!(pixel_at(&pixmap, 8, 5), [255, 0, 0, 255]);
        assert_eq!(pixel_at(&pixmap, 18, 5), [255, 0, 0, 255]);
        assert_eq!(pixel_at(&pixmap, 12, 5), [0, 0, 0, 0]);
    }

    #[test]
    fn a_tile_repeats_a_box_that_starts_off_the_canvas() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
            <defs>
                <filter id="f" x="-4" y="0" width="24" height="10" filterUnits="userSpaceOnUse">
                    <feFlood x="-4" y="0" width="3" height="10" flood-color="#ff0000"
                        result="stripe"/>
                    <feMerge x="-4" y="0" width="6" height="10">
                        <feMergeNode in="stripe"/>
                    </feMerge>
                    <feTile/>
                </filter>
            </defs>
            <rect width="20" height="10" filter="url(#f)"/>
        </svg>"##;
        // Red from -4 to -1, and every 6 pixels on.
        let pixmap = rasterize(svg, 20, 10);
        for (x, alpha) in [(0, 0), (3, 255), (6, 0), (9, 255), (12, 0), (15, 255)] {
            assert_eq!(pixel_at(&pixmap, x, 5)[3], alpha, "at {x}");
        }
    }

    #[test]
    fn an_image_primitive_lies_at_a_corner_off_the_canvas() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
            <defs>
                <rect id="r" width="8" height="10" fill="#ff0000"/>
                <filter id="f" x="-4" y="0" width="24" height="10" filterUnits="userSpaceOnUse">
                    <feImage href="#r"/>
                </filter>
            </defs>
            <rect width="20" height="10" filter="url(#f)"/>
        </svg>"##;
        let pixmap = rasterize(svg, 20, 10);
        assert_eq!(pixel_at(&pixmap, 2, 5), [255, 0, 0, 255]);
        assert_eq!(pixel_at(&pixmap, 6, 5), [0, 0, 0, 0]);
    }

    #[test]
    fn a_fine_blur_still_softens_an_edge() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20">
            <defs><filter id="f"><feGaussianBlur stdDeviation="0.5"/></filter></defs>
            <rect x="5" y="5" width="10" height="10" fill="#000000" filter="url(#f)"/>
        </svg>"##;
        let pixmap = rasterize(svg, 20, 20);
        let alpha = |x, y| pixel_at(&pixmap, x, y)[3];
        assert_eq!(alpha(10, 10), 255);
        // About a tenth of the colour crosses the edge.
        for (outside, inside) in [((4, 10), (5, 10)), ((10, 15), (10, 14))] {
            let (outside, inside) = (alpha(outside.0, outside.1), alpha(inside.0, inside.1));
            assert!((20..=35).contains(&outside), "{outside}");
            assert!(inside.abs_diff(255 - outside) <= 2, "{inside}");
        }
        assert_eq!(alpha(2, 10), 0);
    }

    #[test]
    fn a_filter_brings_in_what_lies_a_canvas_away() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
            <defs>
                <filter id="f" x="-20" y="0" width="40" height="10" filterUnits="userSpaceOnUse">
                    <feOffset dx="16"/>
                </filter>
            </defs>
            <rect x="-15" width="3" height="10" fill="#ff0000" filter="url(#f)"/>
        </svg>"##;
        let pixmap = rasterize(svg, 20, 10);
        for (x, alpha) in [(0, 0), (1, 255), (3, 255), (4, 0)] {
            assert_eq!(pixel_at(&pixmap, x, 5)[3], alpha, "at {x}");
        }
    }

    #[test]
    fn what_an_offset_takes_out_of_the_filter_s_region_is_gone() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
            <filter id="f" filterUnits="userSpaceOnUse" x="0" y="0" width="20" height="10"><feOffset dx="16"/><feOffset dx="-16"/></filter>
            <filter id="g" filterUnits="userSpaceOnUse" x="0" y="0" width="40" height="10"><feOffset dx="0"/></filter>
            <path fill="#f00" filter="url(#f) url(#g)" d="M15 2h3v6h-3z"/></svg>"##;
        let pixmap = try_rasterize(svg, 20, 10).unwrap();
        assert!(pixmap.data_as_u8_slice().iter().all(|&byte| byte == 0));
    }

    #[test]
    fn an_offset_in_slanted_space_brings_in_what_lies_off_the_canvas() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
            <filter id="f" filterUnits="userSpaceOnUse" x="-20" y="0" width="60" height="40"><feOffset dx="10" dy="10"/></filter>
            <g transform="matrix(1 0 1 .5 0 0)" filter="url(#f)"><path fill="#f00" d="M-20 0h2v2h-2z"/></g></svg>"##;
        let pixmap = try_rasterize(svg, 40, 20).unwrap();
        // A slanted edge crosses the pixel.
        assert!(pixel_at(&pixmap, 1, 5)[3] > 127);
    }

    #[test]
    fn offsets_one_after_another_bring_in_what_each_moves_by_whole_pixels() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="12">
            <filter id="f" filterUnits="userSpaceOnUse" x="-10" y="0" width="30" height="12"><feOffset dx="2" dy="1"/><feOffset dx="2" dy="1"/><feOffset dx="2" dy="1"/></filter>
            <g transform="matrix(1 0 -.5 1 0 0)" filter="url(#f)"><path fill="#f00" d="M-6 0h1v2h-1z"/></g></svg>"##;
        let pixmap = try_rasterize(svg, 20, 12).unwrap();
        assert!(pixel_at(&pixmap, 0, 3)[3] > 0);
    }

    #[test]
    fn a_filter_within_a_low_one_still_brings_in_what_lies_above() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64">
            <filter id="o" filterUnits="userSpaceOnUse" x="0" y="0" width="64" height="4"><feOffset dx="0"/></filter>
            <filter id="i" filterUnits="userSpaceOnUse" x="0" y="-12" width="64" height="16"><feOffset dy="12"/></filter>
            <g filter="url(#o)"><path fill="#f00" filter="url(#i)" d="M4 -12h8v4h-8z"/></g></svg>"##;
        let pixmap = try_rasterize(svg, 64, 64).unwrap();
        assert_eq!(pixel_at(&pixmap, 6, 1), [255, 0, 0, 255]);
    }

    #[test]
    fn a_filter_within_a_moved_one_repeats_a_box_two_canvases_away() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
            <filter id="o" filterUnits="userSpaceOnUse" x="-20" y="0" width="30" height="10"><feOffset dx="20"/></filter>
            <filter id="i" filterUnits="userSpaceOnUse" x="-20" y="0" width="80" height="10"><feFlood x="52" y="0" width="4" height="10" flood-color="red"/><feTile/></filter>
            <g filter="url(#o)"><path filter="url(#i)" d="M0 0h20v10h-20z"/></g></svg>"##;
        let pixmap = try_rasterize(svg, 20, 10).unwrap();
        assert_eq!(pixel_at(&pixmap, 5, 5), [255, 0, 0, 255]);
    }

    #[test]
    fn a_filter_in_a_small_picture_of_a_large_one_keeps_to_its_size() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="2048" height="2048"><defs>
            <filter id="i" filterUnits="userSpaceOnUse" x="0" y="0" width="4096" height="4096"><feFlood x="0" y="0" width="8" height="8" flood-color="red"/><feTile/></filter>
            <path id="r" filter="url(#i)" d="M0 0h16v16h-16z"/>
            <filter id="o" filterUnits="userSpaceOnUse" x="0" y="0" width="16" height="16"><feImage href="#r"/></filter></defs>
            <path filter="url(#o)" d="M0 0h16v16h-16z"/></svg>"##;
        let pixmap = try_rasterize(svg, 2048, 2048).unwrap();
        assert_eq!(pixel_at(&pixmap, 8, 8), [255, 0, 0, 255]);
    }

    #[test]
    fn steps_that_each_round_up_bring_in_what_all_of_them_reach() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="12">
            <filter id="f" filterUnits="userSpaceOnUse" x="-10" y="0" width="30" height="12"><feOffset dx="1.4"/><feMorphology operator="dilate" radius=".6"/><feMorphology operator="dilate" radius=".6"/><feMorphology operator="dilate" radius=".6"/></filter>
            <path fill="#f00" filter="url(#f)" d="M-4 0h1v12h-1z"/></svg>"##;
        let pixmap = try_rasterize(svg, 20, 12).unwrap();
        assert_eq!(pixel_at(&pixmap, 0, 6), [255, 0, 0, 255]);
    }

    #[test]
    fn a_surface_as_long_as_one_can_be_takes_no_margin() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8">
            <filter id="f" filterUnits="userSpaceOnUse" x="-1" y="0" width="65409" height="8"><feOffset dx="1"/></filter>
            <pattern id="p" patternUnits="userSpaceOnUse" width="65407" height="8"><path fill="#f00" filter="url(#f)" d="M0 0h8v8h-8z"/></pattern>
            <path fill="url(#p)" d="M0 0h8v8h-8z"/></svg>"##;
        let pixmap = try_rasterize(svg, 8, 8).unwrap();
        assert_eq!(pixel_at(&pixmap, 4, 4), [255, 0, 0, 255]);
    }

    #[test]
    fn a_picture_a_filter_draws_under_a_narrow_mask_keeps_what_moves_in() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="8"><defs>
            <filter id="i" filterUnits="userSpaceOnUse" x="-12" y="0" width="76" height="8"><feOffset dx="12"/></filter>
            <path id="r" fill="#f00" filter="url(#i)" d="M-12 0h4v8h-4z"/>
            <filter id="o" filterUnits="userSpaceOnUse" x="0" y="0" width="64" height="8"><feImage href="#r"/></filter>
            <mask id="m" maskUnits="userSpaceOnUse" x="0" y="0" width="4" height="8"><path fill="#fff" d="M0 0h4v8h-4z"/></mask></defs>
            <path mask="url(#m)" filter="url(#o)" d="M0 0h64v8h-64z"/></svg>"##;
        let pixmap = try_rasterize(svg, 64, 8).unwrap();
        assert_eq!(pixel_at(&pixmap, 2, 4), [255, 0, 0, 255]);
    }

    #[test]
    fn a_picture_a_wide_filter_draws_stays_near_the_image() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256"><defs>
            <filter id="i" filterUnits="userSpaceOnUse" x="-2048" y="-2048" width="4096" height="4096"><feFlood x="0" y="0" width="8" height="8" flood-color="red"/><feTile/></filter>
            <path id="r" filter="url(#i)" d="M0 0h8v8h-8z"/>
            <filter id="o" filterUnits="userSpaceOnUse" x="-256" y="-256" width="1024" height="1024"><feImage href="#r"/><feTile/></filter></defs>
            <path filter="url(#o)" d="M0 0h256v256h-256z"/></svg>"##;
        let pixmap = try_rasterize(svg, 256, 256).unwrap();
        assert_eq!(pixel_at(&pixmap, 128, 128), [255, 0, 0, 255]);
    }

    #[test]
    fn a_filter_too_large_within_another_looks_half_a_picture_away() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16">
            <filter id="i" filterUnits="userSpaceOnUse" x="-2048" y="-2048" width="5120" height="5120"><feFlood x="100" y="0" width="8" height="8" flood-color="red"/><feTile/></filter>
            <filter id="o" filterUnits="userSpaceOnUse" x="0" y="0" width="16" height="16"><feOffset/></filter>
            <pattern id="p" patternUnits="userSpaceOnUse" width="1024" height="1024"><g filter="url(#o)"><path filter="url(#i)" d="M0 0h16v16h-16z"/></g></pattern>
            <path fill="url(#p)" d="M0 0h16v16h-16z"/></svg>"##;
        let pixmap = try_rasterize(svg, 16, 16).unwrap();
        assert_eq!(pixel_at(&pixmap, 8, 8), [255, 0, 0, 255]);
    }

    #[test]
    fn light_falls_on_a_canvas_of_one_row() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="1">
            <filter id="f" filterUnits="userSpaceOnUse" x="0" y="0" width="20" height="3"><feDiffuseLighting><feDistantLight elevation="90"/></feDiffuseLighting></filter>
            <path filter="url(#f)" d="M0 0h20v3h-20z"/></svg>"##;
        let pixmap = try_rasterize(svg, 20, 1).unwrap();
        assert_eq!(pixel_at(&pixmap, 10, 0), [255; 4]);
    }

    #[test]
    fn a_convolution_is_drawn_while_its_two_pictures_fit() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32">
            <filter id="f" filterUnits="userSpaceOnUse" x="0" y="0" width="32" height="32"><feConvolveMatrix order="1" kernelMatrix="1"/></filter>
            <path fill="#f00" filter="url(#f)" d="M0 0h32v32h-32z"/></svg>"##;
        let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).unwrap();
        let usvg::Node::Group(group) = &tree.root().children()[0] else {
            panic!("the filter's group");
        };
        let budget = Budget::new();
        assert!(budget.keep_all(65532, [32, 32]));
        let target = Target::new([32, 32], &budget);
        assert!(svg_filter::filtered(group, Affine::IDENTITY, target).is_some());
    }

    #[test]
    fn a_filter_beside_a_thin_canvas_keeps_to_rows_near_it() {
        // At the height the filter names, it would be 64 MB for each picture it makes.
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="4096" height="1">
            <filter id="f" filterUnits="userSpaceOnUse" x="0" y="0" width="4096" height="4096"><feDisplacementMap in="SourceGraphic" in2="SourceGraphic" scale="4096"/></filter>
            <path filter="url(#f)" d="M0 0h4096v4096h-4096z"/></svg>"##;
        let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).unwrap();
        let usvg::Node::Group(group) = &tree.root().children()[0] else {
            panic!("the filter's group");
        };
        let budget = Budget::new();
        let target = Target::new([4096, 1], &budget);
        let (pixmap, _) = svg_filter::filtered(group, Affine::IDENTITY, target).unwrap();
        assert!(pixmap.height() <= 3, "{} rows", pixmap.height());
    }

    #[test]
    fn a_filter_of_many_primitives_is_drawn_in_their_number() {
        let offsets: String = (0..4000)
            .map(|i| format!(r#"<feOffset in="SourceGraphic" result="r{i}"/>"#))
            .collect();
        let merged: String = (0..4000)
            .map(|i| format!(r#"<feMergeNode in="r{i}"/>"#))
            .collect();
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><defs><filter id="f">{offsets}<feMerge>{merged}</feMerge></filter></defs><rect width="8" height="8" fill="#ff0000" filter="url(#f)"/></svg>"##
        );
        let start = std::time::Instant::now();
        assert_eq!(pixel_at(&rasterize(&svg, 8, 8), 4, 4), [255, 0, 0, 255]);
        // The cube of their number took minutes.
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    }

    #[test]
    fn what_an_image_costs_is_counted_in_64_bits() {
        let budget = Budget::new();
        // 2^32 pixels: nothing to a 32-bit device that counts in its own words.
        assert!(!budget.holds(512, [4096, 2048]));
        assert!(!Budget::new().keep_all(512, [4096, 2048]));
        assert!(!Budget::new().passes(512, [4096, 2048]));
        assert!(!Budget::new().passes(usize::MAX, [usize::MAX, usize::MAX]));
    }

    #[test]
    fn an_offset_too_large_to_count_moves_everything_away() {
        for by in ["-1e20", "1e20"] {
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><filter id="f"><feOffset dx="{by}" dy="{by}"/></filter><rect width="8" height="8" filter="url(#f)"/></svg>"##
            );
            assert_eq!(pixel_at(&rasterize(&svg, 8, 8), 4, 4), [0; 4]);
        }
    }

    #[test]
    fn luminance_mask_modulates_group_alpha() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
            <defs>
                <mask id="m">
                    <rect x="0" y="0" width="10" height="10" fill="#ffffff"/>
                    <rect x="10" y="0" width="10" height="10" fill="#000000"/>
                </mask>
            </defs>
            <rect width="20" height="10" fill="#00ff00" mask="url(#m)"/>
        </svg>"##;
        let pixmap = rasterize(svg, 20, 10);
        assert_eq!(pixel_at(&pixmap, 5, 5), [0, 255, 0, 255]);
        assert_eq!(pixel_at(&pixmap, 15, 5), [0, 0, 0, 0]);
    }

    #[test]
    fn an_embedded_picture_is_drawn_and_scaled_smoothly() {
        // Stripes a pixel wide, eight to a pixel of the icon.
        let stripes = image::RgbaImage::from_fn(64, 64, |x, _| {
            image::Rgba([if x % 2 == 0 { 255 } else { 0 }, 0, 0, 255])
        });
        let mut png = std::io::Cursor::new(Vec::new());
        stripes.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let icon = |bytes: &[u8]| {
            let bytes: String = bytes.iter().map(|byte| format!("%{byte:02X}")).collect();
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="8"><image href="data:image/png,{bytes}" x="8" width="8" height="8"/></svg>"#
            )
        };
        let draw = |bytes: &[u8]| {
            let options = usvg::Options {
                image_href_resolver: usvg::ImageHrefResolver {
                    resolve_data: Box::new(|_, data, _| Some(usvg::ImageKind::PNG(data))),
                    resolve_string: Box::new(|_, _| None),
                },
                ..usvg::Options::default()
            };
            let tree = usvg::Tree::from_str(&icon(bytes), &options).unwrap();
            render(&tree, Affine::IDENTITY, 16, 8).unwrap()
        };
        let drawn = draw(png.get_ref());
        for (index, pixel) in drawn
            .data_as_u8_slice()
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
        {
            let (x, y) = (index % 16, index / 16);
            assert_eq!(pixel[3], if x < 8 { 0 } else { 255 }, "at {x}, {y}");
            let r = pixel[0];
            assert!(x < 8 || r.abs_diff(128) <= 24, "{r} at {x}, {y}");
        }
        let broken = draw(b"not a picture");
        assert!(broken.data_as_u8_slice().iter().all(|&byte| byte == 0));
    }

    #[test]
    fn a_masked_group_keeps_its_place_and_opacity() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
            <defs>
                <mask id="half" maskUnits="userSpaceOnUse" x="0" y="0" width="40" height="20">
                    <rect x="10" width="10" height="20" fill="#ffffff"/>
                </mask>
                <mask id="both" maskUnits="userSpaceOnUse" x="0" y="0" width="40" height="20"
                    mask="url(#half)" style="mask-type:alpha">
                    <rect y="5" width="40" height="5"/>
                </mask>
            </defs>
            <g transform="translate(10 5)" opacity="0.5">
                <rect x="5" width="20" height="10" fill="#ff0000" mask="url(#both)"/>
            </g>
        </svg>"##;
        let pixmap = rasterize(svg, 40, 20);
        let inside = pixel_at(&pixmap, 25, 12);
        assert!(inside[0].abs_diff(128) <= 1 && inside[3].abs_diff(128) <= 1);
        // Outside the inner mask, above the outer one, and off the shape.
        for (x, y) in [(17, 12), (32, 12), (25, 7), (5, 12)] {
            assert_eq!(pixel_at(&pixmap, x, y), [0, 0, 0, 0], "at {x}, {y}");
        }
    }

    #[test]
    fn a_small_file_cannot_ask_for_endless_work() {
        let svg = |body: &str| {
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">{body}</svg>"##
            )
        };
        // A dash too many is left out, as in other renderers.
        let dashed = svg(r##"<path d="M0 0H1e20" stroke="#000" stroke-dasharray="1"/>"##);
        assert!(try_rasterize(&dashed, 10, 10).is_ok());
        let curve = svg(r##"<path d="M0 0Q1e18 0 1e18 1e18"/>"##);
        assert!(try_rasterize(&curve, 10, 10).is_err());
        // A short path has a long outline when its stroke is wide.
        for path in [
            r#"d="M5 5H6" stroke-linecap="round""#,
            r#"d="M4 4H6V6" stroke-linejoin="round""#,
            r#"d="M4 4Q6 4 6 6""#,
        ] {
            let wide = svg(&format!(
                r##"<path {path} fill="none" stroke="#000" stroke-width="1e15"/>"##
            ));
            assert!(try_rasterize(&wide, 10, 10).is_err(), "{path}");
        }

        let budget = Budget::new();
        assert!((0..4).all(|_| budget.keep([4096, 4096])));
        assert!(!budget.keep([1, 1]));
        assert!(!budget.passes(1, [1, 1]), "once spent, nothing more draws");

        // How often one image may draw a path that covers its canvas, or crosses all of it.
        let times = |path: &str| {
            let (path, budget) = (BezPath::from_svg(path).unwrap(), Budget::new());
            (0..100_000)
                .take_while(|_| budget.path(&path, Affine::IDENTITY, None, [2048, 2048]))
                .count()
        };
        assert!((100..10_000).contains(&times("M0 0H2048V2048H0Z")));
        let hatch: String = (0..512).map(|x| format!("M{} 0V2048", x * 4)).collect();
        assert!((10..100).contains(&times(&hatch)));
    }

    #[test]
    fn a_layer_costs_what_its_group_covers_and_draws_the_same() {
        let many = |count: usize, body: &str| {
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="2048" height="2048"><defs>
                <clipPath id="c"><rect x="4" y="4" width="2" height="4"/>
                <rect x="6" y="4" width="2" height="4"/></clipPath>
                <linearGradient id="g"><stop stop-color="red"/><stop offset=".0003"/>
                <stop offset="1" stop-color="blue"/></linearGradient></defs>{}</svg>"##,
                body.repeat(count)
            )
        };
        let small = r##"<rect x="3" y="3" width="8" height="8" clip-path="url(#c)"/>"##;
        let clipped = try_rasterize(&many(2000, small), 2048, 2048).unwrap();
        assert_eq!(pixel_at(&clipped, 5, 5), [0, 0, 0, 255]);
        for (x, y) in [(3, 5), (8, 5), (5, 3), (5, 8), (2000, 2000)] {
            assert_eq!(pixel_at(&clipped, x, y), [0; 4], "at {x}, {y}");
        }
        // usvg's box of this dashed line ends at 51, its round end at 53.
        let dashed = r##"<g opacity=".5"><path d="M10 10H50L10 14" fill="none" stroke="#000"
            stroke-width="8" stroke-linecap="round" stroke-dasharray="39 200"/></g>"##;
        let dashed = try_rasterize(&many(1, dashed), 2048, 2048).unwrap();
        assert!(pixel_at(&dashed, 51, 10)[3] > 64);
        let large = r##"<g opacity=".5"><path d="M0 0H2048V2048H0zM1 1H9V9z"/></g>"##;
        assert!(try_rasterize(&many(2000, large), 2048, 2048).is_err());
        // Each shape's table of colours stays until the image is done.
        let gradient = r##"<path d="M0 0H9V9z" fill="url(#g)"/>"##;
        assert!(try_rasterize(&many(1000, gradient), 64, 64).is_ok());
        assert!(try_rasterize(&many(20_000, gradient), 64, 64).is_err());
    }

    #[test]
    fn a_tile_as_long_as_a_picture_can_be_draws() {
        for side in [65_407, 65_408, 65_409, 65_473, 65_529, 65_533, 65_535] {
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8">
                <pattern id="p" patternUnits="userSpaceOnUse" width="{side}" height="8">
                <rect x="-9" width="99999" height="9" fill="#fff"/></pattern>
                <filter id="f" x="-9" y="-9" width="99" height="99"><feTile/></filter>
                <rect width="8" height="8" fill="url(#p)"/><g filter="url(#f)">
                <rect x="-99999" width="199999" height="8" fill="none"/></g></svg>"##
            );
            assert_eq!(pixel_at(&rasterize(&svg, 8, 8), 4, 4), [255; 4], "{side}");
        }
    }

    #[test]
    fn shapes_far_off_and_tiles_too_large_draw_wherever_they_are_used() {
        let far = r##"<path fill="#fff" d="M0-6e8H8V8L0 9z"/>"##;
        let tiled = r##"<path fill="url(#huge)" d="M0 0h8v8"/>"##;
        for shape in [far, tiled] {
            let square = |with: &str| format!(r##"<path fill="#fff" d="M0 0h8v8H0z" {with}/>"##);
            for (place, body) in [
                ("alone", shape.to_string()),
                (
                    "mask",
                    format!(r#"<mask id="m">{shape}</mask>"#) + &square(r#"mask="url(#m)""#),
                ),
                (
                    "clip",
                    format!(r#"<clipPath id="c">{shape}</clipPath>"#)
                        + &square(r#"clip-path="url(#c)""#),
                ),
                (
                    "marker",
                    format!(
                        r##"<marker id="k" markerUnits="userSpaceOnUse" markerWidth="8"
                            markerHeight="8">{shape}</marker>
                        <path d="M0 0L1 1" marker-start="url(#k)"/>"##
                    ),
                ),
                (
                    "pattern",
                    format!(
                        r##"<pattern id="p" patternUnits="userSpaceOnUse" width="8" height="8">
                            {shape}</pattern><path fill="url(#p)" d="M0 0h8v8H0z"/>"##
                    ),
                ),
                (
                    "filter",
                    format!(
                        r##"<defs><g id="g">{shape}</g></defs>
                        <filter id="f"><feImage href="#g"/></filter>"##
                    ) + &square(r#"filter="url(#f)""#),
                ),
            ] {
                let svg = format!(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8">
                        <pattern id="huge" patternUnits="userSpaceOnUse" width="1e6" height="1e6">
                            <path d="M0 0h8v8"/>
                        </pattern>{body}</svg>"##
                );
                let pixmap = try_rasterize(&svg, 8, 8).unwrap();
                if shape == far && place != "filter" {
                    assert_eq!(pixel_at(&pixmap, 4, 4), [255; 4], "{place}");
                }
            }
        }
    }

    #[test]
    fn filters_within_filters_share_one_limit() {
        let floods = |id: &str, count: usize, image: &str| {
            let floods: String = (0..count)
                .map(|n| format!(r#"<feFlood result="r{n}"/>"#))
                .collect();
            let read: String = (0..count)
                .map(|n| format!(r#"<feMergeNode in="r{n}"/>"#))
                .collect();
            format!(r#"<filter id="{id}">{floods}{image}<feMerge>{read}</feMerge></filter>"#)
        };
        let drawn = |inner: usize, outer: usize| {
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024">{}{}
                    <defs><rect id="g" width="1024" height="1024" filter="url(#inner)"/></defs>
                    <rect width="1024" height="1024" filter="url(#outer)"/></svg>"##,
                floods("inner", inner, ""),
                floods("outer", outer, r##"<feImage href="#g"/>"##),
            );
            try_rasterize(&svg, 1024, 1024).is_ok()
        };
        assert!(drawn(1, 40) && drawn(40, 1));
        assert!(!drawn(40, 40), "one holds its results while the other runs");
        assert!(!drawn(1, 100));
    }

    #[test]
    fn a_pattern_used_many_times_draws_its_tile_once() {
        // Each level draws the one below ten times.
        let mut defs = String::new();
        for level in 0..3 {
            let fill = match level {
                0 => "#ff0000".to_string(),
                _ => format!("url(#p{})", level - 1),
            };
            let rects = format!(r#"<rect width="10" height="10" fill="{fill}"/>"#).repeat(10);
            defs += &format!(
                r#"<pattern id="p{level}" patternUnits="userSpaceOnUse" width="10" height="10">{rects}</pattern>"#
            );
        }
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><defs>{defs}</defs><rect width="10" height="10" fill="url(#p2)"/></svg>"#
        );
        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).unwrap();
        let budget = Budget::new();
        let target = Target::new([10, 10], &budget);
        let drawn = render_children(tree.root(), Affine::IDENTITY, target);
        assert_eq!(pixel_at(&drawn, 5, 5), [255, 0, 0, 255]);
        // Three tiles, and what each of the 1 + 3 × 10 boxes takes to fill.
        assert_eq!(Budget::PIXELS - budget.pixels.get(), 3 * 100 + 31 * 48);
    }

    #[test]
    fn nested_and_child_clipped_clip_paths_intersect_in_local_coordinates() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
            <defs>
                <clipPath id="inner"><rect x="0" y="0" width="10" height="10"/></clipPath>
                <clipPath id="child"><rect x="4" y="0" width="10" height="10"/></clipPath>
                <clipPath id="outer" transform="translate(5, 0)" clip-path="url(#inner)">
                    <rect x="0" y="0" width="10" height="10" clip-path="url(#child)"/>
                </clipPath>
            </defs>
            <rect width="20" height="10" fill="#ff0000" clip-path="url(#outer)"/>
        </svg>"##;
        let pixmap = rasterize(svg, 20, 10);
        assert_eq!(pixel_at(&pixmap, 7, 5), [0, 0, 0, 0]);
        assert_eq!(pixel_at(&pixmap, 11, 5), [255, 0, 0, 255]);
        assert_eq!(pixel_at(&pixmap, 17, 5), [0, 0, 0, 0]);
    }
}
