//! SVG `<filter>` graphs, run over the pixels of the group they are set on.
//!
//! vello_cpu's own layer filters are single chains; an SVG filter names its results and reads them
//! in any order (a shadow blended under its source). Blending and Porter-Duff go through vello_cpu,
//! the per-pixel primitives are here. Light sources, `feTurbulence`, `feDisplacementMap` and
//! `feConvolveMatrix` are not drawn: a filter using one leaves its group unfiltered and says so.

use super::svg_raster;
use crate::pixmap::Pixmap;
use kurbo::{Affine, Rect};
use peniko::{BlendMode, Compose, Mix};
use std::rc::Rc;
use usvg::filter::{
    ColorInterpolation, ColorMatrixKind, CompositeOperator, Filter, Input, Kind,
    MorphologyOperator, TransferFunction,
};
use vello_cpu::RenderContext;

type Px = [u8; 4];

/// `group`'s children drawn and filtered, and the canvas point the pixels' corner lies at; `None`
/// when the filter region holds nothing of the canvas.
pub(super) fn filtered(
    group: &usvg::Group,
    transform: Affine,
    canvas: [u16; 2],
) -> Option<(Pixmap, [f64; 2])> {
    let filters: Vec<&Filter> = group
        .filters()
        .iter()
        .map(|filter| filter.as_ref())
        .filter(|filter| supported(filter))
        .collect();
    // What lies off the canvas matters as far as the filters carry it back in.
    let side = canvas[0].max(canvas[1]);
    let far = f64::from(side.min(u16::MAX - side)) / 2.0;
    let reach: f64 = filters.iter().map(|filter| reach(filter, transform)).sum();
    let reach = reach.min(far).ceil();
    let bounds = device_box(group.layer_bounding_box(), transform).intersect(Rect::new(
        -reach,
        -reach,
        f64::from(canvas[0]) + reach,
        f64::from(canvas[1]) + reach,
    ));
    if !(bounds.width() >= 1.0 && bounds.height() >= 1.0) {
        return None;
    }
    let size = [bounds.width() as usize, bounds.height() as usize];
    let transform = Affine::translate((-bounds.x0, -bounds.y0)) * transform;
    let pixmap = svg_raster::render_children(group, transform, size[0] as u16, size[1] as u16);
    let mut px = pixels(&pixmap);
    for filter in filters {
        px = run(filter, transform, px, size);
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

/// Device pixels per user unit along each axis.
fn scales(transform: Affine) -> [f64; 2] {
    let [a, b, c, d, ..] = transform.as_coeffs();
    [a.hypot(b), c.hypot(d)]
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
            _ => 0.0,
        })
        .sum();
    f64::from(user) * sx.max(sy)
}

/// The whole device pixels `rect` touches.
fn device_box(rect: usvg::NonZeroRect, transform: Affine) -> Rect {
    transform
        .transform_rect_bbox(Rect::new(
            f64::from(rect.x()),
            f64::from(rect.y()),
            f64::from(rect.x() + rect.width()),
            f64::from(rect.y() + rect.height()),
        ))
        .expand()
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

/// `source` (`size`, sRGB) through `filter`; `transform` takes user space to its pixels.
fn run(filter: &Filter, transform: Affine, mut source: Vec<Px>, size: [usize; 2]) -> Vec<Px> {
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
    let mut graph = Graph {
        source: Image {
            px: Rc::new(source),
            area: region,
            space: ColorInterpolation::SRGB,
        },
        results: Vec::new(),
    };
    for primitive in filter.primitives() {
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
                let sigma = [fe.std_dev_x().get(), fe.std_dev_y().get()].map(f64::from);
                blur(&mut px, size, [sigma[0] * sx, sigma[1] * sy]);
                px
            }
            Kind::DropShadow(fe) => {
                let input = graph.pixels(fe.input(), space);
                let mut color = [flood(fe.color(), fe.opacity())];
                convert(&mut color, ColorInterpolation::SRGB, space);
                let mut shadow: Vec<Px> = input
                    .iter()
                    .map(|p| color[0].map(|c| div255(u32::from(c) * u32::from(p[3]))))
                    .collect();
                let sigma = [fe.std_dev_x().get(), fe.std_dev_y().get()].map(f64::from);
                blur(&mut shadow, size, [sigma[0] * sx, sigma[1] * sy]);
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
                space = ColorInterpolation::SRGB;
                let place = Affine::translate((area.x0 as f64, area.y0 as f64))
                    * Affine::scale_non_uniform(sx, sy);
                pixels(&svg_raster::render_children(
                    fe.root(),
                    place,
                    w as u16,
                    h as u16,
                ))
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
        graph.results.push((primitive.result(), image));
    }
    let Some((_, last)) = graph.results.pop() else {
        // A filter without primitives draws nothing.
        return vec![[0; 4]; w * h];
    };
    graph.results.clear();
    let mut px = Rc::unwrap_or_clone(last.px);
    convert(&mut px, last.space, ColorInterpolation::SRGB);
    region.crop(&mut px, w);
    px
}

fn div255(x: u32) -> u8 {
    ((x + 127) / 255) as u8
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
    pixels(&svg_raster::finish(context, size[0] as u16, size[1] as u16))
}

/// `above` over `below` by `mode`.
fn blended(below: &[Px], above: &[Px], mode: BlendMode, size: [usize; 2]) -> Vec<Px> {
    let mut context = RenderContext::new(size[0] as u16, size[1] as u16);
    svg_raster::draw_pixmap(&mut context, to_pixmap(below, size), [0.0, 0.0]);
    context.set_transform(Affine::IDENTITY);
    context.push_layer(None, Some(mode), None, None, None);
    svg_raster::draw_pixmap(&mut context, to_pixmap(above, size), [0.0, 0.0]);
    context.pop_layer();
    pixels(&svg_raster::finish(context, size[0] as u16, size[1] as u16))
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

/// A Gaussian of `sigma` pixels along each axis as three box passes, sized as the SVG
/// specification sizes them; outside the image is transparent.
fn blur(px: &mut [Px], [w, h]: [usize; 2], [across, down]: [f64; 2]) {
    if let Some(boxes) = boxes(across) {
        let mut spare = vec![[0; 4]; w];
        for row in px.chunks_exact_mut(w) {
            blur_line(row, &mut spare, boxes);
        }
    }
    if let Some(boxes) = boxes(down) {
        let mut line = vec![[0; 4]; h];
        let mut spare = line.clone();
        for x in 0..w {
            for (y, p) in line.iter_mut().enumerate() {
                *p = px[y * w + x];
            }
            blur_line(&mut line, &mut spare, boxes);
            for (y, p) in line.iter().enumerate() {
                px[y * w + x] = *p;
            }
        }
    }
}

/// Pixels before and after the centre in each pass; `None` for a blur too small to show.
fn boxes(sigma: f64) -> Option<[[usize; 2]; 3]> {
    let size = (sigma.min(f64::from(u16::MAX)) * 3.0 * std::f64::consts::TAU.sqrt() / 4.0 + 0.5)
        .floor() as usize;
    let half = size / 2;
    match size {
        0 | 1 => None,
        _ if size % 2 == 1 => Some([[half, half]; 3]),
        // Even boxes sit half a pixel to each side, and one of the next odd size evens out.
        _ => Some([[half, half - 1], [half - 1, half], [half, half]]),
    }
}

fn blur_line(line: &mut [Px], spare: &mut [Px], boxes: [[usize; 2]; 3]) {
    for [before, after] in boxes {
        let size = (before + after + 1) as u32;
        let mut sum = [0u32; 4];
        let add = |sum: &mut [u32; 4], p: &Px| {
            for (s, c) in sum.iter_mut().zip(p) {
                *s += u32::from(*c);
            }
        };
        for p in line.iter().take(after) {
            add(&mut sum, p);
        }
        for (i, out) in spare.iter_mut().enumerate() {
            if let Some(p) = line.get(i + after) {
                add(&mut sum, p);
            }
            if i > before {
                for (s, c) in sum.iter_mut().zip(&line[i - before - 1]) {
                    *s -= u32::from(*c);
                }
            }
            *out = sum.map(|s| ((s + size / 2) / size) as u8);
        }
        line.copy_from_slice(spare);
    }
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

    #[test]
    fn a_blur_spreads_evenly_and_keeps_the_ink() {
        for sigma in [1.5, 2.0, 4.0] {
            let mut px = vec![[0; 4]; 81 * 3];
            for x in 30..51 {
                px[81 + x] = [0, 0, 0, 240];
            }
            blur(&mut px, [81, 3], [sigma, 0.0]);
            let row: Vec<i32> = px[81..162].iter().map(|p| i32::from(p[3])).collect();
            for x in 0..40 {
                assert!(
                    (row[x] - row[80 - x]).abs() <= 1,
                    "sigma {sigma} at {x}: {row:?}"
                );
            }
            assert!((row.iter().sum::<i32>() - 240 * 21).abs() <= 81);
            assert!(px[..81].iter().all(|p| p[3] == 0), "only across");
        }
    }
}
