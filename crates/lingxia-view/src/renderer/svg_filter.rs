//! SVG `<filter>` graphs, run over the pixels of the group they are set on.
//!
//! vello_cpu's own layer filters are single chains; an SVG filter names its results and reads them
//! in any order (a shadow blended under its source). Blending and Porter-Duff go through vello_cpu,
//! the per-pixel primitives are here and in [`svg_effects`].

use super::raster::blur::blur_axes;
use super::raster::canvas::{Px, blend_colors, scale};
use super::svg_effects;
use super::svg_raster::{self, Target, device_box};
use crate::pixmap::Pixmap;
use kurbo::{Affine, Rect};
use peniko::{BlendMode, Compose, Mix};
use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;
use usvg::filter::{
    ColorInterpolation, ColorMatrixKind, CompositeOperator, EdgeMode, Filter, Input, Kind,
    MorphologyOperator, TransferFunction,
};
use vello_cpu::RenderContext;

/// The most a filter draws past the canvas: each filter within filters would be larger again.
const MOST_PIXELS: f64 = (4 * crate::scene::image::MAX_PIXELS) as f64;

/// `group`'s children drawn and filtered, and the canvas point the pixels' corner lies at; `None`
/// when the filter region holds nothing of the canvas.
pub(super) fn filtered(
    group: &usvg::Group,
    transform: Affine,
    target: Target<'_>,
) -> Option<(Pixmap, [f64; 2])> {
    // What lies off the canvas matters as far as the filters carry it back in.
    let sides = target.size.map(f64::from);
    let around = [target.extent.width(), target.extent.height()];
    let reach = (group.filters().iter())
        .map(|filter| reach(filter, transform))
        .fold([0.0; 2], |[x, y], [dx, dy]| [x + dx, y + dy]);
    let within = |far: f64| {
        let [x, y] = std::array::from_fn(|axis| {
            let room = ((f64::from(svg_raster::LONGEST) - sides[axis]) / 2.0).max(0.0);
            reach[axis].min(far * around[axis]).min(room).floor()
        });
        device_box(group.layer_bounding_box(), transform)
            .intersect(Rect::new(-x, -y, sides[0] + x, sides[1] + y))
            .intersect(target.extent)
    };
    let bounds = [1.0, 0.1, 0.0]
        .map(within)
        .into_iter()
        .find(|bounds| bounds.area() <= MOST_PIXELS)?;
    if !(bounds.width() >= 1.0 && bounds.height() >= 1.0) {
        return None;
    }
    let target = target.part(bounds);
    let size = target.size.map(usize::from);
    if !(target.budget.keep(size) && target.budget.passes(2, size)) {
        return None;
    }
    let transform = Affine::translate((-bounds.x0, -bounds.y0)) * transform;
    let mut px = pixels(&svg_raster::render_children(group, transform, target));
    for filter in group.filters() {
        px = run(filter, transform, px, target)?;
    }
    Some((to_pixmap(&px, size), [bounds.x0, bounds.y0]))
}

/// What a unit of user space is across and down the canvas, whatever it is turned to.
fn scales(transform: Affine) -> [f64; 2] {
    let [a, b, c, d, ..] = transform.as_coeffs();
    [a.hypot(c), b.hypot(d)]
}

/// A vector of user space in device pixels: it turns with the content.
fn vector(transform: Affine, dx: f32, dy: f32) -> [f64; 2] {
    let [a, b, c, d, ..] = transform.as_coeffs();
    let (dx, dy) = (f64::from(dx), f64::from(dy));
    [a * dx + c * dy, b * dx + d * dy]
}

/// How far the filter can move ink, in device pixels across and down.
fn reach(filter: &Filter, transform: Affine) -> [f64; 2] {
    let scales = scales(transform);
    let spread = |x: f32, y: f32| [f64::from(x) * scales[0], f64::from(y) * scales[1]];
    (filter.primitives().iter())
        .map(|primitive| match primitive.kind() {
            Kind::GaussianBlur(fe) => {
                spread(3.0 * fe.std_dev_x().get(), 3.0 * fe.std_dev_y().get())
            }
            Kind::DropShadow(fe) => {
                let blur = spread(3.0 * fe.std_dev_x().get(), 3.0 * fe.std_dev_y().get());
                let by = vector(transform, fe.dx(), fe.dy());
                [
                    blur[0].ceil() + by[0].round().abs(),
                    blur[1].ceil() + by[1].round().abs(),
                ]
            }
            Kind::Offset(fe) => vector(transform, fe.dx(), fe.dy()).map(|by| by.round().abs()),
            Kind::Morphology(fe) => {
                spread(fe.radius_x().get(), fe.radius_y().get()).map(f64::round)
            }
            Kind::DisplacementMap(fe) => spread(fe.scale().abs(), fe.scale().abs()),
            // These go by a box that may lie off the canvas.
            Kind::Tile(_) => [f64::INFINITY; 2],
            Kind::Turbulence(fe) if fe.stitch_tiles() => [f64::INFINITY; 2],
            Kind::ConvolveMatrix(fe) if fe.edge_mode() == EdgeMode::Wrap => [f64::INFINITY; 2],
            // These look at pixels around each, whatever the scale.
            Kind::ConvolveMatrix(fe) => [fe.matrix().columns(), fe.matrix().rows()].map(f64::from),
            // Light needs three rows and columns to fall on.
            Kind::DiffuseLighting(_) | Kind::SpecularLighting(_) => [2.0; 2],
            _ => [0.0; 2],
        })
        // Each goes by whole pixels, as they are drawn.
        .map(|reach| reach.map(f64::ceil))
        .fold([0.0; 2], |[x, y], [dx, dy]| [x + dx, y + dy])
}

/// How many images the size of the whole `kind` has at once, its inputs' copies and its result.
fn images(kind: &Kind) -> usize {
    match kind {
        Kind::Blend(_)
        | Kind::Composite(_)
        | Kind::DropShadow(_)
        | Kind::Morphology(_)
        | Kind::DisplacementMap(_) => 3,
        _ => 2,
    }
}

/// A box of whole pixels inside the image.
#[derive(Clone, Copy, PartialEq)]
struct Area {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

impl Area {
    fn of(rect: usvg::NonZeroRect, transform: Affine, [w, h]: [usize; 2]) -> Self {
        let b = device_box(rect, transform);
        // The casts saturate, so a box outside the image comes out empty.
        Self {
            x0: (b.x0 as usize).min(w),
            y0: (b.y0 as usize).min(h),
            x1: (b.x1 as usize).min(w),
            y1: (b.y1 as usize).min(h),
        }
    }

    /// What of it lies in `other`.
    fn within(self, other: Self) -> Self {
        Self {
            x0: self.x0.max(other.x0),
            y0: self.y0.max(other.y0),
            x1: self.x1.min(other.x1),
            y1: self.y1.min(other.y1),
        }
    }

    fn size(&self) -> [usize; 2] {
        [
            self.x1.saturating_sub(self.x0),
            self.y1.saturating_sub(self.y0),
        ]
    }

    /// Its own pixels of an image of `w` × `h`.
    fn piece<'a>(&self, px: &'a [Px], [w, h]: [usize; 2]) -> Cow<'a, [Px]> {
        let [width, height] = self.size();
        if [width, height] == [w, h] {
            return px.into();
        }
        let rows = px.chunks_exact(w).skip(self.y0).take(height);
        rows.flat_map(|row| &row[self.x0..][..width])
            .copied()
            .collect()
    }

    /// [`Self::piece`] of an image that goes.
    fn cut(&self, px: Vec<Px>, size: [usize; 2]) -> Vec<Px> {
        if self.size() == size {
            return px;
        }
        self.piece(&px, size).into_owned()
    }

    /// An image of `w` × `h` with only its own pixels drawn.
    fn placed(&self, px: Vec<Px>, [w, h]: [usize; 2]) -> Vec<Px> {
        if self.size() == [w, h] {
            return px;
        }
        let mut out = vec![[0; 4]; w * h];
        let width = self.size()[0];
        if width > 0 {
            let rows = out.chunks_exact_mut(w).skip(self.y0);
            for (row, px) in rows.zip(px.chunks_exact(width)) {
                row[self.x0..][..width].copy_from_slice(px);
            }
        }
        out
    }

    fn crop(&self, px: &mut [Px], w: usize) {
        for (y, row) in px.chunks_exact_mut(w).enumerate() {
            if y < self.y0 || y >= self.y1 || self.x0 >= self.x1 {
                row.fill([0; 4]);
            } else {
                row[..self.x0].fill([0; 4]);
                row[self.x1..].fill([0; 4]);
            }
        }
    }
}

/// A primitive's result: premultiplied pixels over the whole image, with colours in `space`.
#[derive(Clone)]
struct Image {
    px: Rc<Vec<Px>>,
    /// The primitive's own box, which `feTile` repeats.
    area: Area,
    space: ColorInterpolation,
}

struct Graph<'a> {
    source: Image,
    results: HashMap<&'a str, Image>,
}

impl Graph<'_> {
    fn input(&self, input: &Input) -> Image {
        match input {
            Input::SourceGraphic => self.source.clone(),
            Input::SourceAlpha => Image {
                px: Rc::new(self.source.px.iter().map(|p| [0, 0, 0, p[3]]).collect()),
                ..self.source.clone()
            },
            Input::Reference(name) => (self.results.get(name.as_str()))
                .unwrap_or(&self.source)
                .clone(),
        }
    }

    /// An input's pixels with their colours in `space`.
    fn pixels(&self, input: &Input, space: ColorInterpolation) -> Vec<Px> {
        let image = self.input(input);
        let mut px = Rc::unwrap_or_clone(image.px);
        convert(&mut px, image.space, space);
        px
    }

    /// An input's pixels for their alpha alone.
    fn alpha(&self, input: &Input) -> Rc<Vec<Px>> {
        match input {
            Input::SourceAlpha => self.source.px.clone(),
            _ => self.input(input).px,
        }
    }
}

/// The images `kind` reads.
fn reads(kind: &Kind) -> Vec<&Input> {
    match kind {
        Kind::Blend(fe) => vec![fe.input1(), fe.input2()],
        Kind::Composite(fe) => vec![fe.input1(), fe.input2()],
        Kind::ColorMatrix(fe) => vec![fe.input()],
        Kind::ComponentTransfer(fe) => vec![fe.input()],
        Kind::DropShadow(fe) => vec![fe.input()],
        Kind::GaussianBlur(fe) => vec![fe.input()],
        Kind::Merge(fe) => fe.inputs().iter().collect(),
        Kind::Morphology(fe) => vec![fe.input()],
        Kind::Offset(fe) => vec![fe.input()],
        Kind::Tile(fe) => vec![fe.input()],
        Kind::ConvolveMatrix(fe) => vec![fe.input()],
        Kind::DiffuseLighting(fe) => vec![fe.input()],
        Kind::DisplacementMap(fe) => vec![fe.input1(), fe.input2()],
        Kind::SpecularLighting(fe) => vec![fe.input()],
        Kind::Flood(_) | Kind::Image(_) | Kind::Turbulence(_) => Vec::new(),
    }
}

/// `source` (`size`, sRGB) through `filter`; `transform` takes user space to its pixels. `None`
/// once the image has cost too much.
fn run(
    filter: &Filter,
    transform: Affine,
    mut source: Vec<Px>,
    target: Target<'_>,
) -> Option<Vec<Px>> {
    let Target { extent, budget, .. } = target;
    let size = target.size.map(usize::from);
    let [w, h] = size;
    let region = Area::of(filter.rect(), transform, size);
    region.crop(&mut source, w);
    let [sx, sy] = scales(transform);
    let moved = |dx: f32, dy: f32| {
        // Farther than any image is wide, it is gone.
        vector(transform, dx, dy).map(|by| by.round().clamp(-1e6, 1e6) as i64)
    };
    // Pixels of the filter's region alone, which is all its edges and waves go by.
    let within = Affine::translate((-(region.x0 as f64), -(region.y0 as f64))) * transform;
    let sigma = |x: f32, y: f32| [x * sx as f32, y * sy as f32];
    let mut graph = Graph {
        source: Image {
            px: Rc::new(source),
            area: region,
            space: ColorInterpolation::SRGB,
        },
        results: HashMap::new(),
    };
    let mut last_read: HashMap<&str, usize> = HashMap::new();
    for (at, primitive) in filter.primitives().iter().enumerate() {
        for input in reads(primitive.kind()) {
            if let Input::Reference(name) = input {
                last_read.insert(name, at);
            }
        }
    }
    let mut last = None;
    for (at, primitive) in filter.primitives().iter().enumerate() {
        let inputs = reads(primitive.kind());
        let passes = match primitive.kind() {
            Kind::GaussianBlur(_) | Kind::DropShadow(_) | Kind::Morphology(_) => 12,
            Kind::DiffuseLighting(_) | Kind::SpecularLighting(_) => 16,
            Kind::ConvolveMatrix(fe) => fe.matrix().data().len().saturating_mul(2).max(4),
            Kind::Turbulence(fe) => {
                // Without an octave it is still made, and every pixel gone over.
                12 * fe.num_octaves().clamp(1, svg_effects::OCTAVES) as usize
            }
            _ => 2 + inputs.len(),
        };
        let held = graph.results.len() + images(primitive.kind());
        if !(budget.passes(passes, size) && budget.holds(held, size)) {
            return None;
        }
        let mut space = primitive.color_interpolation();
        let mut area = Area::of(primitive.rect(), transform, size).within(region);
        let mut px = match primitive.kind() {
            Kind::Flood(fe) => {
                space = ColorInterpolation::SRGB;
                vec![flood(fe.color(), fe.opacity()); w * h]
            }
            Kind::Offset(fe) => {
                let input = graph.input(fe.input());
                (area, space) = (input.area, input.space);
                shifted(&input.px, size, moved(fe.dx(), fe.dy()))
            }
            Kind::GaussianBlur(fe) => {
                let mut px = graph.pixels(fe.input(), space);
                let sigma = sigma(fe.std_dev_x().get(), fe.std_dev_y().get());
                blurred(&mut px, size, sigma);
                px
            }
            Kind::DropShadow(fe) => {
                let input = graph.pixels(fe.input(), space);
                let mut color = [flood(fe.color(), fe.opacity())];
                convert(&mut color, ColorInterpolation::SRGB, space);
                let mut shadow: Vec<Px> = input.iter().map(|p| scale(color[0], p[3])).collect();
                let sigma = sigma(fe.std_dev_x().get(), fe.std_dev_y().get());
                blurred(&mut shadow, size, sigma);
                let mut shadow = shifted(&shadow, size, moved(fe.dx(), fe.dy()));
                blend_colors(&mut shadow, &input, None);
                shadow
            }
            Kind::Blend(fe) => blended(
                graph.pixels(fe.input2(), space),
                graph.pixels(fe.input1(), space),
                BlendMode::new(svg_raster::map_blend_mode(fe.mode()), Compose::SrcOver),
                size,
            ),
            Kind::Composite(fe) => 'made: {
                let above = graph.pixels(fe.input1(), space);
                let below = graph.pixels(fe.input2(), space);
                let mode = |compose| BlendMode::new(Mix::Normal, compose);
                let compose = match fe.operator() {
                    CompositeOperator::Over => mode(Compose::SrcOver),
                    CompositeOperator::In => mode(Compose::SrcIn),
                    CompositeOperator::Out => mode(Compose::SrcOut),
                    CompositeOperator::Atop => mode(Compose::SrcAtop),
                    CompositeOperator::Xor => mode(Compose::Xor),
                    CompositeOperator::Arithmetic { k1, k2, k3, k4 } => {
                        break 'made arithmetic(&above, &below, [k1, k2, k3, k4]);
                    }
                };
                blended(below, above, compose, size)
            }
            Kind::Merge(fe) => {
                let mut inputs = fe.inputs().iter();
                let mut px = (inputs.next())
                    .map_or_else(|| vec![[0; 4]; w * h], |input| graph.pixels(input, space));
                for input in inputs {
                    blend_colors(&mut px, &graph.pixels(input, space), None);
                }
                px
            }
            Kind::Tile(fe) => {
                let input = graph.input(fe.input());
                space = input.space;
                tiled(&input.px, size, input.area)
            }
            Kind::Image(fe) => {
                // What it draws may run filters of its own while these results wait.
                let waiting = graph.results.len();
                if !budget.keep_all(waiting, size) {
                    return None;
                }
                space = ColorInterpolation::SRGB;
                let image = device_box(primitive.rect(), transform);
                let place =
                    Affine::translate(image.origin().to_vec2()) * Affine::scale_non_uniform(sx, sy);
                let target = Target {
                    extent: svg_raster::around(image).intersect(extent),
                    ..target
                };
                let drawn = svg_raster::render_children(fe.root(), place, target);
                budget.release_all(waiting, size);
                pixels(&drawn)
            }
            Kind::ColorMatrix(fe) => {
                let mut px = graph.pixels(fe.input(), space);
                recolor(&mut px, &matrix(fe.kind()));
                px
            }
            Kind::ComponentTransfer(fe) => {
                let mut px = graph.pixels(fe.input(), space);
                transfer(
                    &mut px,
                    [fe.func_r(), fe.func_g(), fe.func_b(), fe.func_a()],
                );
                px
            }
            Kind::Morphology(fe) => {
                let px = graph.pixels(fe.input(), space);
                let erode = fe.operator() == MorphologyOperator::Erode;
                let rx = (f64::from(fe.radius_x().get()) * sx).round() as usize;
                let ry = (f64::from(fe.radius_y().get()) * sy).round() as usize;
                let px = grown(&px, h, w, rx.min(w), erode, |row, x| row * w + x);
                grown(&px, w, h, ry.min(h), erode, |column, y| y * w + column)
            }
            Kind::Turbulence(fe) => {
                let [x, y] = [within.translation().x, within.translation().y];
                let px = svg_effects::turbulence(fe, region.size(), [-x, -y], [sx, sy]);
                region.placed(px, size)
            }
            Kind::DisplacementMap(fe) => {
                let px = region.cut(graph.pixels(fe.input1(), space), size);
                let map = region.cut(graph.pixels(fe.input2(), space), size);
                let moved = svg_effects::displaced(fe, &px, &map, region.size(), [sx, sy]);
                drop((px, map));
                region.placed(moved, size)
            }
            Kind::ConvolveMatrix(fe) => {
                let px = region.cut(graph.pixels(fe.input(), space), size);
                let px = svg_effects::convolved(fe, px, region.size());
                region.placed(px, size)
            }
            Kind::DiffuseLighting(fe) => {
                let px = graph.alpha(fe.input());
                let px = region.piece(&px, size);
                let lit = svg_effects::diffuse(fe, &px, region.size(), within);
                drop(px);
                region.placed(lit, size)
            }
            Kind::SpecularLighting(fe) => {
                let px = graph.alpha(fe.input());
                let px = region.piece(&px, size);
                let lit = svg_effects::specular(fe, &px, region.size(), within);
                drop(px);
                region.placed(lit, size)
            }
        };
        // An offset keeps its input's box, which its moved pixels have left.
        match primitive.kind() {
            Kind::Offset(_) => region.crop(&mut px, w),
            _ => area.crop(&mut px, w),
        }
        let image = Image {
            px: Rc::new(px),
            area,
            space,
        };
        for input in inputs {
            if let Input::Reference(name) = input
                && last_read.get(name.as_str()) == Some(&at)
            {
                graph.results.remove(name.as_str());
            }
        }
        // The last result is the filter's own; of the others only those still to be read stay.
        if at + 1 == filter.primitives().len() {
            last = Some(image);
        } else if last_read
            .get(primitive.result())
            .is_some_and(|&read| read > at)
        {
            graph.results.insert(primitive.result(), image);
        }
    }
    let Some(last) = last else {
        // A filter without primitives draws nothing.
        return Some(vec![[0; 4]; w * h]);
    };
    drop(graph);
    let mut px = Rc::unwrap_or_clone(last.px);
    convert(&mut px, last.space, ColorInterpolation::SRGB);
    region.crop(&mut px, w);
    Some(px)
}

/// Plain colour channels and alpha, 0 to 1; no colour where nothing is drawn.
fn plain(p: Px) -> [f32; 4] {
    let a = f32::from(p[3]);
    if a == 0.0 {
        return [0.0; 4];
    }
    let c = |v: u8| (f32::from(v) / a).min(1.0);
    [c(p[0]), c(p[1]), c(p[2]), a / 255.0]
}

fn premultiplied([r, g, b, a]: [f32; 4]) -> Px {
    let a = a.clamp(0.0, 1.0) * 255.0;
    let c = |v: f32| (v.clamp(0.0, 1.0) * a + 0.5) as u8;
    [c(r), c(g), c(b), (a + 0.5) as u8]
}

fn flood(color: usvg::Color, opacity: usvg::Opacity) -> Px {
    let c = |v: u8| f32::from(v) / 255.0;
    premultiplied([c(color.red), c(color.green), c(color.blue), opacity.get()])
}

/// Colours of `px` taken from one space to the other.
fn convert(px: &mut [Px], from: ColorInterpolation, to: ColorInterpolation) {
    if from == to {
        return;
    }
    let curve = |i: usize| {
        let v = i as f32 / 255.0;
        match to {
            ColorInterpolation::LinearRGB if v <= 0.04045 => v / 12.92,
            ColorInterpolation::LinearRGB => ((v + 0.055) / 1.055).powf(2.4),
            ColorInterpolation::SRGB if v <= 0.003_130_8 => v * 12.92,
            ColorInterpolation::SRGB => 1.055 * v.powf(1.0 / 2.4) - 0.055,
        }
    };
    let table: [f32; 256] = std::array::from_fn(curve);
    for p in px.iter_mut().filter(|p| p[3] != 0) {
        let [r, g, b, a] = plain(*p);
        let c = |v: f32| table[(v * 255.0 + 0.5) as usize];
        *p = premultiplied([c(r), c(g), c(b), a]);
    }
}

fn pixels(pixmap: &Pixmap) -> Vec<Px> {
    pixmap.data_as_u8_slice().as_chunks::<4>().0.to_vec()
}

fn to_pixmap(px: &[Px], [w, h]: [usize; 2]) -> Pixmap {
    let mut pixmap = Pixmap::new(w as u16, h as u16);
    pixmap
        .data_as_u8_slice_mut()
        .copy_from_slice(px.as_flattened());
    pixmap
}

/// `above` over `below` by `mode`. Each goes once it is copied for the renderer.
fn blended(below: Vec<Px>, above: Vec<Px>, mode: BlendMode, size: [usize; 2]) -> Vec<Px> {
    let mut context = RenderContext::new(size[0] as u16, size[1] as u16);
    svg_raster::draw_pixmap(&mut context, to_pixmap(&below, size), [0.0, 0.0]);
    drop(below);
    context.set_transform(Affine::IDENTITY);
    context.push_layer(None, Some(mode), None, None, None);
    svg_raster::draw_pixmap(&mut context, to_pixmap(&above, size), [0.0, 0.0]);
    drop(above);
    context.pop_layer();
    pixels(&svg_raster::finish(context, size.map(|side| side as u16)))
}

/// `k1·a·b + k2·a + k3·b + k4` on premultiplied channels, colour kept within alpha.
fn arithmetic(above: &[Px], below: &[Px], [k1, k2, k3, k4]: [f32; 4]) -> Vec<Px> {
    let mix = |a: u8, b: u8, most: f32| {
        let (a, b) = (f32::from(a) / 255.0, f32::from(b) / 255.0);
        (k1 * a * b + k2 * a + k3 * b + k4).clamp(0.0, most)
    };
    above
        .iter()
        .zip(below)
        .map(|(a, b)| {
            let alpha = mix(a[3], b[3], 1.0);
            let c = |i: usize| (mix(a[i], b[i], alpha) * 255.0 + 0.5) as u8;
            [c(0), c(1), c(2), (alpha * 255.0 + 0.5) as u8]
        })
        .collect()
}

/// Deviations under this many pixels are too fine for the whole-pixel boxes of [`blur_axes`].
const FINE: f32 = 2.0;

/// Blurs `px` by a standard deviation for each axis.
fn blurred(px: &mut Vec<Px>, size: [usize; 2], sigma: [f32; 2]) {
    blur_axes(
        px,
        size[0],
        size[1],
        sigma.map(|sigma| if sigma < FINE { 0.0 } else { sigma }),
    );
    for (sigma, down) in sigma.into_iter().zip([false, true]) {
        if sigma > 0.0 && sigma < FINE {
            *px = finely_blurred(px, size, sigma, down);
        }
    }
}

/// `px` weighted by the Gaussian itself, across or `down`.
fn finely_blurred(px: &[Px], [w, h]: [usize; 2], sigma: f32, down: bool) -> Vec<Px> {
    let reach = (3.0 * sigma).ceil() as i64;
    let weight = |i: i64| (-((i * i) as f32) / (2.0 * sigma * sigma)).exp();
    let total: f32 = (-reach..=reach).map(weight).sum();
    let mut out = vec![[0; 4]; w * h];
    let mut sums = vec![[0.0f32; 4]; w];
    for (y, out) in out.chunks_exact_mut(w).enumerate() {
        // Half a step, for the casts below to round.
        sums.fill([0.5; 4]);
        for i in -reach..=reach {
            let (dx, dy) = if down { (0, i) } else { (i, 0) };
            let Some(source) = usize::try_from(y as i64 + dy).ok().filter(|&y| y < h) else {
                continue;
            };
            let weight = weight(i) / total;
            let row = &px[source * w..][..w];
            let (from, to) = (dx.max(0) as usize, (-dx).max(0) as usize);
            for (sum, p) in sums.iter_mut().skip(to).zip(row.iter().skip(from)) {
                for (sum, &channel) in sum.iter_mut().zip(p) {
                    *sum += weight * f32::from(channel);
                }
            }
        }
        for (p, sum) in out.iter_mut().zip(&sums) {
            *p = sum.map(|channel| channel as u8);
        }
    }
    out
}

/// `px` moved by whole pixels; what comes in from outside is transparent.
fn shifted(px: &[Px], [w, h]: [usize; 2], [dx, dy]: [i64; 2]) -> Vec<Px> {
    let mut out = vec![[0; 4]; w * h];
    let kept = w as i64 - dx.abs();
    if kept <= 0 {
        return out;
    }
    let (from, to) = ((-dx).max(0) as usize, dx.max(0) as usize);
    let kept = kept as usize;
    for (y, row) in out.chunks_exact_mut(w).enumerate() {
        let Ok(source) = usize::try_from(y as i64 - dy) else {
            continue;
        };
        if source < h {
            let start = source * w + from;
            row[to..to + kept].copy_from_slice(&px[start..start + kept]);
        }
    }
    out
}

/// `area` of `px` repeated over the whole image.
fn tiled(px: &[Px], [w, h]: [usize; 2], area: Area) -> Vec<Px> {
    let mut out = vec![[0; 4]; w * h];
    let (tw, th) = (
        area.x1.saturating_sub(area.x0),
        area.y1.saturating_sub(area.y0),
    );
    if tw == 0 || th == 0 {
        return out;
    }
    // `tw` and `th` are at most the image, so one added keeps the remainder's operand positive.
    let from = |at: usize, start: usize, len: usize| start + (at + len - start % len) % len;
    for (y, row) in out.chunks_exact_mut(w).enumerate() {
        let source = from(y, area.y0, th) * w;
        for (x, p) in row.iter_mut().enumerate() {
            *p = px[source + from(x, area.x0, tw)];
        }
    }
    out
}

/// Each pixel's lightest (dilate) or darkest (`erode`) channels within `radius` along one axis:
/// `lines` runs of `len` pixels, `at(line, i)` indexing them. Outside the image is transparent.
fn grown(
    px: &[Px],
    lines: usize,
    len: usize,
    radius: usize,
    erode: bool,
    at: impl Fn(usize, usize) -> usize,
) -> Vec<Px> {
    if radius == 0 {
        return px.to_vec();
    }
    let best = |a: Px, b: Px| -> Px {
        std::array::from_fn(|c| {
            if erode {
                a[c].min(b[c])
            } else {
                a[c].max(b[c])
            }
        })
    };
    // Cut into blocks as long as the window, a window is the end of one and the start of the
    // next: the best up to and from each pixel within its block answer it, whatever the radius.
    let size = 2 * radius + 1;
    let mut padded = vec![[0; 4]; len + 2 * radius];
    let (mut upto, mut from) = (padded.clone(), padded.clone());
    let last = padded.len() - 1;
    let mut out = vec![[0; 4]; px.len()];
    for line in 0..lines {
        for i in 0..len {
            padded[radius + i] = px[at(line, i)];
        }
        for i in 0..=last {
            upto[i] = if i % size == 0 {
                padded[i]
            } else {
                best(upto[i - 1], padded[i])
            };
        }
        for i in (0..=last).rev() {
            from[i] = if i == last || (i + 1) % size == 0 {
                padded[i]
            } else {
                best(from[i + 1], padded[i])
            };
        }
        for i in 0..len {
            out[at(line, i)] = best(from[i], upto[i + size - 1]);
        }
    }
    out
}

/// The 4 × 5 matrix of a `feColorMatrix`, row by row.
fn matrix(kind: &ColorMatrixKind) -> [f32; 20] {
    let colours = |m: [f32; 9]| {
        [
            m[0], m[1], m[2], 0.0, 0.0, //
            m[3], m[4], m[5], 0.0, 0.0, //
            m[6], m[7], m[8], 0.0, 0.0, //
            0.0, 0.0, 0.0, 1.0, 0.0,
        ]
    };
    match kind {
        ColorMatrixKind::Matrix(m) => m
            .as_slice()
            .try_into()
            .unwrap_or_else(|_| colours([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0])),
        ColorMatrixKind::Saturate(v) => {
            let v = v.get();
            colours([
                0.213 + 0.787 * v,
                0.715 - 0.715 * v,
                0.072 - 0.072 * v,
                0.213 - 0.213 * v,
                0.715 + 0.285 * v,
                0.072 - 0.072 * v,
                0.213 - 0.213 * v,
                0.715 - 0.715 * v,
                0.072 + 0.928 * v,
            ])
        }
        ColorMatrixKind::HueRotate(angle) => {
            let (sin, cos) = angle.to_radians().sin_cos();
            colours([
                0.213 + 0.787 * cos - 0.213 * sin,
                0.715 - 0.715 * cos - 0.715 * sin,
                0.072 - 0.072 * cos + 0.928 * sin,
                0.213 - 0.213 * cos + 0.143 * sin,
                0.715 + 0.285 * cos + 0.140 * sin,
                0.072 - 0.072 * cos - 0.283 * sin,
                0.213 - 0.213 * cos - 0.787 * sin,
                0.715 - 0.715 * cos + 0.715 * sin,
                0.072 + 0.928 * cos + 0.072 * sin,
            ])
        }
        ColorMatrixKind::LuminanceToAlpha => {
            let mut m = [0.0; 20];
            m[15..18].copy_from_slice(&[0.2125, 0.7154, 0.0721]);
            m
        }
    }
}

fn recolor(px: &mut [Px], m: &[f32; 20]) {
    for p in px {
        let [r, g, b, a] = plain(*p);
        *p = premultiplied(std::array::from_fn(|row| {
            let m = &m[row * 5..row * 5 + 5];
            m[0] * r + m[1] * g + m[2] * b + m[3] * a + m[4]
        }));
    }
}

fn transfer(px: &mut [Px], functions: [&TransferFunction; 4]) {
    let tables = functions.map(|function| -> [f32; 256] {
        std::array::from_fn(|i| {
            let c = i as f32 / 255.0;
            match function {
                TransferFunction::Table(values) if !values.is_empty() => {
                    let last = values.len() - 1;
                    let at = c * last as f32;
                    let k = (at as usize).min(last);
                    let next = values[(k + 1).min(last)];
                    values[k] + (at - k as f32) * (next - values[k])
                }
                TransferFunction::Discrete(values) if !values.is_empty() => {
                    values[((c * values.len() as f32) as usize).min(values.len() - 1)]
                }
                TransferFunction::Linear { slope, intercept } => slope * c + intercept,
                TransferFunction::Gamma {
                    amplitude,
                    exponent,
                    offset,
                } => amplitude * c.powf(*exponent) + offset,
                _ => c,
            }
        })
    });
    for p in px {
        let plain = plain(*p);
        *p = premultiplied(std::array::from_fn(|i| {
            tables[i][(plain[i] * 255.0 + 0.5) as usize]
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn growing_takes_the_extreme_of_each_window_and_nothing_from_outside() {
        let line: Vec<Px> = [9, 1, 5, 7, 3, 8, 2].map(|v| [v; 4]).to_vec();
        for radius in 1..=line.len() {
            for erode in [false, true] {
                let grown = grown(&line, 1, line.len(), radius, erode, |_, i| i);
                for (i, p) in grown.iter().enumerate() {
                    let window = (i as i64 - radius as i64)..=(i + radius) as i64;
                    let values = window.map(|j| {
                        let inside = usize::try_from(j).ok().and_then(|j| line.get(j));
                        inside.map_or(0, |p| p[0])
                    });
                    let expected = if erode { values.min() } else { values.max() };
                    assert_eq!(Some(p[0]), expected, "radius {radius} erode {erode} at {i}");
                }
            }
        }
    }
}
