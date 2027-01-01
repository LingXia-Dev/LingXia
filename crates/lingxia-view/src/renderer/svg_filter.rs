//! SVG `<filter>` graphs, run over the pixels of the group they are set on.
//!
//! vello_cpu's own layer filters are single chains; an SVG filter names its results and reads them
//! in any order (a shadow blended under its source). Blending and Porter-Duff go through vello_cpu,
//! the per-pixel primitives are here. Light sources, `feTurbulence`, `feDisplacementMap` and
//! `feConvolveMatrix` are not drawn: a filter using one leaves its group unfiltered and says so.

use super::raster::blur::blur_axes;
use super::raster::canvas::{Px, scale};
use super::svg_raster::{self, Budget, Target, device_box, scales};
use crate::pixmap::Pixmap;
use kurbo::{Affine, Rect};
use peniko::{BlendMode, Compose, Mix};
use std::rc::Rc;
use usvg::filter::{
    ColorInterpolation, ColorMatrixKind, CompositeOperator, Filter, Input, Kind,
    MorphologyOperator, TransferFunction,
};
use vello_cpu::RenderContext;

/// The most a filter draws past the canvas: filters within filters would each double its size.
const MOST_PIXELS: f64 = (4 * crate::scene::image::MAX_PIXELS) as f64;

/// `group`'s children drawn and filtered, and the canvas point the pixels' corner lies at; `None`
/// when the filter region holds nothing of the canvas.
pub(super) fn filtered(
    group: &usvg::Group,
    transform: Affine,
    target: Target<'_>,
) -> Option<(Pixmap, [f64; 2])> {
    let canvas = target.size;
    let filters: Vec<&Filter> = group
        .filters()
        .iter()
        .map(|filter| filter.as_ref())
        .filter(|filter| supported(filter))
        .collect();
    // What lies off the canvas matters as far as the filters carry it back in.
    let side = canvas[0].max(canvas[1]);
    let far = f64::from(side.min(svg_raster::LONGEST.saturating_sub(side)) / 2);
    let reach: f64 = filters.iter().map(|filter| reach(filter, transform)).sum();
    let within = |reach: f64| {
        device_box(group.layer_bounding_box(), transform).intersect(Rect::new(
            -reach,
            -reach,
            f64::from(canvas[0]) + reach,
            f64::from(canvas[1]) + reach,
        ))
    };
    let mut bounds = within(reach.min(far).ceil());
    if bounds.width() * bounds.height() > MOST_PIXELS {
        bounds = within(0.0);
    }
    if !(bounds.width() >= 1.0 && bounds.height() >= 1.0) {
        return None;
    }
    let size = [bounds.width() as usize, bounds.height() as usize];
    let target = Target {
        size: size.map(|side| side as u16),
        ..target
    };
    if !(target.budget.keep(size) && target.budget.passes(2, size)) {
        return None;
    }
    let transform = Affine::translate((-bounds.x0, -bounds.y0)) * transform;
    let mut px = pixels(&svg_raster::render_children(group, transform, target));
    for filter in filters {
        px = run(filter, transform, px, size, target.budget)?;
    }
    Some((to_pixmap(&px, size), [bounds.x0, bounds.y0]))
}

fn supported(filter: &Filter) -> bool {
    let missing = filter
        .primitives()
        .iter()
        .find_map(|primitive| match primitive.kind() {
            Kind::ConvolveMatrix(_) => Some("feConvolveMatrix"),
            Kind::DiffuseLighting(_) => Some("feDiffuseLighting"),
            Kind::DisplacementMap(_) => Some("feDisplacementMap"),
            Kind::SpecularLighting(_) => Some("feSpecularLighting"),
            Kind::Turbulence(_) => Some("feTurbulence"),
            _ => None,
        });
    if let Some(name) = missing {
        log::warn!(
            target: "lingxia_view",
            "VIEW_IMAGE: an SVG filter uses {name}, which is not drawn; its content shows unfiltered"
        );
    }
    missing.is_none()
}

/// How far the filter can move ink, in device pixels.
fn reach(filter: &Filter, transform: Affine) -> f64 {
    let [sx, sy] = scales(transform);
    let user: f32 = filter
        .primitives()
        .iter()
        .map(|primitive| match primitive.kind() {
            Kind::GaussianBlur(fe) => 3.0 * fe.std_dev_x().get().max(fe.std_dev_y().get()),
            Kind::DropShadow(fe) => {
                3.0 * fe.std_dev_x().get().max(fe.std_dev_y().get()) + fe.dx().hypot(fe.dy())
            }
            Kind::Offset(fe) => fe.dx().hypot(fe.dy()),
            Kind::Morphology(fe) => fe.radius_x().get().max(fe.radius_y().get()),
            // It repeats a box that may lie off the canvas.
            Kind::Tile(_) => f32::INFINITY,
            _ => 0.0,
        })
        .sum();
    f64::from(user) * sx.max(sy)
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
    results: Vec<(&'a str, Image)>,
}

impl Graph<'_> {
    fn input(&self, input: &Input) -> Image {
        match input {
            Input::SourceGraphic => self.source.clone(),
            Input::SourceAlpha => Image {
                px: Rc::new(self.source.px.iter().map(|p| [0, 0, 0, p[3]]).collect()),
                ..self.source.clone()
            },
            Input::Reference(name) => self
                .results
                .iter()
                .rev()
                .find(|(result, _)| *result == name.as_str())
                .map_or_else(|| self.source.clone(), |(_, image)| image.clone()),
        }
    }

    /// An input's pixels with their colours in `space`.
    fn pixels(&self, input: &Input, space: ColorInterpolation) -> Vec<Px> {
        let image = self.input(input);
        let mut px = Rc::unwrap_or_clone(image.px);
        convert(&mut px, image.space, space);
        px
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
        _ => Vec::new(),
    }
}

/// `source` (`size`, sRGB) through `filter`; `transform` takes user space to its pixels. `None`
/// once the image has cost too much.
fn run(
    filter: &Filter,
    transform: Affine,
    mut source: Vec<Px>,
    size: [usize; 2],
    budget: &Budget,
) -> Option<Vec<Px>> {
    let [w, h] = size;
    let region = Area::of(filter.rect(), transform, size);
    region.crop(&mut source, w);
    let [sx, sy] = scales(transform);
    // An offset is a vector in user space: it turns with the content.
    let moved = |dx: f32, dy: f32| {
        let [a, b, c, d, ..] = transform.as_coeffs();
        let (dx, dy) = (f64::from(dx), f64::from(dy));
        [
            (a * dx + c * dy).round() as i64,
            (b * dx + d * dy).round() as i64,
        ]
    };
    let sigma = |x: f32, y: f32| [x * sx as f32, y * sy as f32];
    let mut graph = Graph {
        source: Image {
            px: Rc::new(source),
            area: region,
            space: ColorInterpolation::SRGB,
        },
        results: Vec::new(),
    };
    for (done, primitive) in filter.primitives().iter().enumerate() {
        let inputs = reads(primitive.kind()).len();
        let passes = match primitive.kind() {
            Kind::GaussianBlur(_) | Kind::DropShadow(_) | Kind::Morphology(_) => 12,
            _ => 2 + inputs,
        };
        if !(budget.passes(passes, size) && budget.holds(graph.results.len() + inputs, size)) {
            return None;
        }
        let mut space = primitive.color_interpolation();
        let mut area = Area::of(primitive.rect(), transform, size);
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
                let shadow = shifted(&shadow, size, moved(fe.dx(), fe.dy()));
                stacked(&[&shadow, &input], size)
            }
            Kind::Blend(fe) => blended(
                &graph.pixels(fe.input2(), space),
                &graph.pixels(fe.input1(), space),
                BlendMode::new(svg_raster::map_blend_mode(fe.mode()), Compose::SrcOver),
                size,
            ),
            Kind::Composite(fe) => {
                let above = graph.pixels(fe.input1(), space);
                let below = graph.pixels(fe.input2(), space);
                let porter_duff =
                    |compose| blended(&below, &above, BlendMode::new(Mix::Normal, compose), size);
                match fe.operator() {
                    CompositeOperator::Over => porter_duff(Compose::SrcOver),
                    CompositeOperator::In => porter_duff(Compose::SrcIn),
                    CompositeOperator::Out => porter_duff(Compose::SrcOut),
                    CompositeOperator::Atop => porter_duff(Compose::SrcAtop),
                    CompositeOperator::Xor => porter_duff(Compose::Xor),
                    CompositeOperator::Arithmetic { k1, k2, k3, k4 } => {
                        arithmetic(&above, &below, [k1, k2, k3, k4])
                    }
                }
            }
            Kind::Merge(fe) => {
                let layers: Vec<Vec<Px>> = fe
                    .inputs()
                    .iter()
                    .map(|input| graph.pixels(input, space))
                    .collect();
                let layers: Vec<&[Px]> = layers.iter().map(Vec::as_slice).collect();
                stacked(&layers, size)
            }
            Kind::Tile(fe) => {
                let input = graph.input(fe.input());
                space = input.space;
                tiled(&input.px, size, input.area)
            }
            Kind::Image(fe) => {
                // What it draws may run filters of its own while these results wait.
                let waiting = [w * graph.results.len(), h];
                if !budget.keep(waiting) {
                    return None;
                }
                space = ColorInterpolation::SRGB;
                let corner = device_box(primitive.rect(), transform).origin();
                let place = Affine::translate(corner.to_vec2()) * Affine::scale_non_uniform(sx, sy);
                let target = Target {
                    size: size.map(|side| side as u16),
                    budget,
                };
                let drawn = svg_raster::render_children(fe.root(), place, target);
                budget.release(waiting);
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
            // `supported` turned these away.
            Kind::ConvolveMatrix(_)
            | Kind::DiffuseLighting(_)
            | Kind::DisplacementMap(_)
            | Kind::SpecularLighting(_)
            | Kind::Turbulence(_) => graph.pixels(&Input::SourceGraphic, space),
        };
        // An offset keeps its input's box, which its moved pixels have left.
        if !matches!(primitive.kind(), Kind::Offset(_)) {
            area.crop(&mut px, w);
        }
        let image = Image {
            px: Rc::new(px),
            area,
            space,
        };
        let rest = &filter.primitives()[done + 1..];
        if rest.is_empty() {
            graph.results.clear();
        }
        graph.results.push((primitive.result(), image));
        // The last result is the filter's own; the others go once nothing reads them.
        if !rest.is_empty() {
            graph.results.retain(|(name, _)| {
                rest.iter()
                    .flat_map(|later| reads(later.kind()))
                    .any(|input| matches!(input, Input::Reference(read) if read == name))
            });
        }
    }
    let Some((_, last)) = graph.results.pop() else {
        // A filter without primitives draws nothing.
        return Some(vec![[0; 4]; w * h]);
    };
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

/// `layers` over each other, the first at the bottom.
fn stacked(layers: &[&[Px]], size: [usize; 2]) -> Vec<Px> {
    let mut context = RenderContext::new(size[0] as u16, size[1] as u16);
    for layer in layers {
        svg_raster::draw_pixmap(&mut context, to_pixmap(layer, size), [0.0, 0.0]);
    }
    pixels(&svg_raster::finish(context, size.map(|side| side as u16)))
}

/// `above` over `below` by `mode`.
fn blended(below: &[Px], above: &[Px], mode: BlendMode, size: [usize; 2]) -> Vec<Px> {
    let mut context = RenderContext::new(size[0] as u16, size[1] as u16);
    svg_raster::draw_pixmap(&mut context, to_pixmap(below, size), [0.0, 0.0]);
    context.set_transform(Affine::IDENTITY);
    context.push_layer(None, Some(mode), None, None, None);
    svg_raster::draw_pixmap(&mut context, to_pixmap(above, size), [0.0, 0.0]);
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
