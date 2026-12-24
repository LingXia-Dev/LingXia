//! Rasterizes parsed `usvg::Tree` documents onto a `vello_common::pixmap::Pixmap` via `vello_cpu`.
//!
//! The runtime's one SVG rasterizer. `crate::svg::Picture` is the way to it: it keeps out what takes
//! too much to draw.

use super::svg_filter;
use crate::pixmap::Pixmap;
use kurbo::{Affine, BezPath, Cap, Join, PathEl, Rect, Shape, Stroke, Vec2};
use peniko::color::{AlphaColor, DynamicColor, Srgb};
use peniko::{
    BlendMode, ColorStop, Compose, Extend, Fill, ImageQuality, ImageSampler,
    InterpolationAlphaSpace, Mix,
};
use std::sync::Arc;
use usvg::tiny_skia_path::PathSegment;
use vello_cpu::{RenderContext, Resources};

/// Maximum dimension (in pixels) for an offscreen SVG pattern tile.
const MAX_PATTERN_TILE: u16 = 2048;

/// Rasterizes `tree` under `transform` into a premultiplied RGBA8 `Pixmap` of `width` × `height`.
pub(crate) fn render(tree: &usvg::Tree, transform: Affine, width: u16, height: u16) -> Pixmap {
    let mut context = RenderContext::new(width, height);
    render_group(&mut context, tree.root(), transform, [width, height]);
    finish(context, width, height)
}

/// What `context` (`width` × `height`) drew.
pub(super) fn finish(mut context: RenderContext, width: u16, height: u16) -> Pixmap {
    context.flush();
    let mut output = Pixmap::new(width, height);
    context.render(&mut output, &mut Resources::new());
    output
}

/// `group`'s children alone under `transform`, without what the group itself does to them.
pub(super) fn render_children(
    group: &usvg::Group,
    transform: Affine,
    width: u16,
    height: u16,
) -> Pixmap {
    let mut context = RenderContext::new(width, height);
    for node in group.children() {
        render_node(&mut context, node, transform, [width, height]);
    }
    finish(context, width, height)
}

/// Draws `pixmap` pixel for pixel, its corner at `at`.
pub(super) fn draw_pixmap(context: &mut RenderContext, pixmap: Pixmap, at: [f64; 2]) {
    let rect = Rect::new(
        0.0,
        0.0,
        f64::from(pixmap.width()),
        f64::from(pixmap.height()),
    );
    context.set_transform(Affine::translate((at[0], at[1])));
    context.set_paint(vello_cpu::Image {
        image: vello_cpu::ImageSource::Pixmap(Arc::new(pixmap)),
        sampler: ImageSampler {
            quality: ImageQuality::Low,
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
    canvas_size: [u16; 2],
) {
    let transform = parent_transform * to_affine(group.transform());
    let opacity = group.opacity().get().clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return;
    }

    let blend_mode = map_blend_mode(group.blend_mode());
    let has_mask = group.mask().is_some();
    let (simple_clip, deferred_clip) = match group.clip_path() {
        Some(clip) => match single_clip_path(clip) {
            Some(simple) => (Some(simple), None),
            None => (None, Some(clip)),
        },
        None => (None, None),
    };
    let needs_layer = group.should_isolate()
        || opacity < 1.0
        || blend_mode != Mix::Normal
        || deferred_clip.is_some()
        || has_mask;

    let mut pushed_layers = 0usize;

    if needs_layer {
        let blend =
            (blend_mode != Mix::Normal).then(|| BlendMode::new(blend_mode, Compose::SrcOver));
        let alpha = (opacity < 1.0).then_some(opacity);
        context.set_transform(Affine::IDENTITY);
        context.push_layer(None, blend, alpha, None, None);
        pushed_layers += 1;
    }

    // Fast path: a single un-nested clip path pushes `push_clip_layer` directly without an extra
    // outer isolation layer when no opacity, blend mode, or mask requires one.
    if let Some((clip_path, clip_rule, clip_transform)) = simple_clip {
        context.set_transform(transform * clip_transform);
        context.set_fill_rule(clip_rule);
        context.push_clip_layer(&clip_path);
        pushed_layers += 1;
    }

    if group.filters().is_empty() {
        for node in group.children() {
            render_node(context, node, transform, canvas_size);
        }
    } else if let Some((pixmap, at)) = svg_filter::filtered(group, transform, canvas_size) {
        draw_pixmap(context, pixmap, at);
    }

    if let Some(clip) = deferred_clip {
        apply_complex_clip(context, clip, transform, canvas_size);
    }

    if let Some(mask) = group.mask() {
        apply_mask(context, mask, transform, canvas_size);
    }

    for _ in 0..pushed_layers {
        context.pop_layer();
    }
}

fn render_node(
    context: &mut RenderContext,
    node: &usvg::Node,
    parent_transform: Affine,
    canvas_size: [u16; 2],
) {
    match node {
        usvg::Node::Group(group) => render_group(context, group, parent_transform, canvas_size),
        usvg::Node::Path(path) => render_path(context, path, parent_transform),
        usvg::Node::Text(text) => {
            render_group(context, text.flattened(), parent_transform, canvas_size);
        }
        usvg::Node::Image(_) => {}
    }
}

fn render_path(context: &mut RenderContext, path: &usvg::Path, transform: Affine) {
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
                draw_fill(context, &bez, fill, transform);
            }
            if let Some(stroke) = path.stroke() {
                draw_stroke(context, &bez, stroke, transform);
            }
        }
        usvg::PaintOrder::StrokeAndFill => {
            if let Some(stroke) = path.stroke() {
                draw_stroke(context, &bez, stroke, transform);
            }
            if let Some(fill) = path.fill() {
                draw_fill(context, &bez, fill, transform);
            }
        }
    }
    context.set_aliasing_threshold(None);
}

fn draw_fill(context: &mut RenderContext, bez: &BezPath, fill: &usvg::Fill, transform: Affine) {
    let opacity = fill.opacity().get().clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return;
    }
    context.set_transform(transform);
    if !apply_paint(context, fill.paint(), opacity, transform, 1.0) {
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
) {
    let opacity = stroke.opacity().get().clamp(0.0, 1.0);
    let width = f64::from(stroke.width().get());
    if opacity <= 0.0 || width <= 0.0 {
        return;
    }
    // The path is stroked at its size on screen: vello takes the precision of a stroke's curves
    // from the transform's diagonal, which a turned path does not have.
    let zoom = scales(transform).into_iter().fold(1.0, f64::max);
    context.set_transform(transform * Affine::scale(1.0 / zoom));
    if !apply_paint(context, stroke.paint(), opacity, transform, zoom) {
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
    if let Some(mut dashes) = dashes(stroke, zoom) {
        if cap != Cap::Butt {
            for dash in dashes.as_chunks_mut::<2>().0 {
                if dash[0] == 0.0 && dash[1] > dot {
                    *dash = [dot, dash[1] - dot];
                }
            }
        }
        style = style.with_dashes(f64::from(stroke.dashoffset()) * zoom, &dashes);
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

/// Applies `paint` to `context`, returning `false` when it paints nothing. The path to paint is
/// drawn `zoom` times its size in user space, which `transform` takes to the canvas.
fn apply_paint(
    context: &mut RenderContext,
    paint: &usvg::Paint,
    opacity: f32,
    transform: Affine,
    zoom: f64,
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
            context.set_paint(gradient);
            context.set_paint_transform(Affine::scale(zoom) * to_affine(grad.transform()));
            true
        }
        usvg::Paint::RadialGradient(grad) => {
            let Some(stops) = build_stops(grad.stops()) else {
                return false;
            };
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
            apply_pattern_paint(context, pattern, opacity, transform, zoom)
        }
    }
}

fn apply_pattern_paint(
    context: &mut RenderContext,
    pattern: &usvg::Pattern,
    opacity: f32,
    transform: Affine,
    zoom: f64,
) -> bool {
    let rect = pattern.rect();
    let (pw, ph) = (f64::from(rect.width()), f64::from(rect.height()));
    if !(pw > 0.0 && ph > 0.0) {
        return false;
    }
    let pattern_transform = to_affine(pattern.transform());
    let [sx, sy] = scales(transform * pattern_transform);
    let tile_w = ((pw * sx).ceil() as u32).clamp(1, u32::from(MAX_PATTERN_TILE)) as u16;
    let tile_h = ((ph * sy).ceil() as u32).clamp(1, u32::from(MAX_PATTERN_TILE)) as u16;
    let scale_x = f64::from(tile_w) / pw;
    let scale_y = f64::from(tile_h) / ph;

    let mut tile_ctx = RenderContext::new(tile_w, tile_h);
    // The content is already relative to the tile's corner.
    let tile_base = Affine::scale_non_uniform(scale_x, scale_y);
    render_group(&mut tile_ctx, pattern.root(), tile_base, [tile_w, tile_h]);
    let tile = finish(tile_ctx, tile_w, tile_h);

    let paint = vello_cpu::Image {
        image: vello_cpu::ImageSource::Pixmap(Arc::new(tile)),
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

/// Applies a multi-shape or nested SVG `<clipPath>` onto the current isolated layer via `DestIn`.
fn apply_complex_clip(
    context: &mut RenderContext,
    clip: &usvg::ClipPath,
    parent_transform: Affine,
    canvas_size: [u16; 2],
) {
    context.set_transform(Affine::IDENTITY);
    context.push_layer(
        None,
        Some(BlendMode::new(Mix::Normal, Compose::DestIn)),
        None,
        None,
        None,
    );
    let clip_transform = parent_transform * to_affine(clip.transform());
    render_clip_group(context, clip.root(), clip_transform, canvas_size);
    if let Some(nested) = clip.clip_path() {
        apply_complex_clip(context, nested, clip_transform, canvas_size);
    }
    context.pop_layer();
}

fn render_clip_group(
    context: &mut RenderContext,
    group: &usvg::Group,
    parent_transform: Affine,
    canvas_size: [u16; 2],
) {
    let transform = parent_transform * to_affine(group.transform());
    let isolated = group.clip_path().is_some() || group.mask().is_some();
    if isolated {
        context.set_transform(Affine::IDENTITY);
        context.push_layer(None, None, None, None, None);
    }
    for node in group.children() {
        match node {
            usvg::Node::Group(sub) => render_clip_group(context, sub, transform, canvas_size),
            usvg::Node::Path(path) if path.is_visible() => {
                let bez = to_bez_path(path.data());
                if bez.is_empty() {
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
                render_clip_group(context, text.flattened(), transform, canvas_size);
            }
            _ => {}
        }
    }
    if let Some(sub_clip) = group.clip_path() {
        apply_complex_clip(context, sub_clip, transform, canvas_size);
    }
    if let Some(sub_mask) = group.mask() {
        apply_mask(context, sub_mask, transform, canvas_size);
    }
    if isolated {
        context.pop_layer();
    }
}

/// Renders an SVG `<mask>` offscreen and composites it onto the current isolated layer via `DestIn`.
fn apply_mask(
    context: &mut RenderContext,
    mask: &usvg::Mask,
    parent_transform: Affine,
    [width, height]: [u16; 2],
) {
    let mut mask_ctx = RenderContext::new(width, height);
    let r = mask.rect();
    let clip_rect = Rect::new(
        f64::from(r.x()),
        f64::from(r.y()),
        f64::from(r.x() + r.width()),
        f64::from(r.y() + r.height()),
    );
    mask_ctx.set_transform(parent_transform);
    mask_ctx.push_clip_layer(&clip_rect.to_path(0.1));
    render_group(
        &mut mask_ctx,
        mask.root(),
        parent_transform,
        [width, height],
    );
    if let Some(nested) = mask.mask() {
        apply_mask(&mut mask_ctx, nested, parent_transform, [width, height]);
    }
    mask_ctx.pop_layer();
    let mut mask_pixmap = finish(mask_ctx, width, height);

    if mask.kind() == usvg::MaskType::Luminance {
        // Premultiplied RGB already carries alpha, so 0.2126*r + 0.7152*g + 0.0722*b
        // equals luminance * alpha directly.
        for px in mask_pixmap.data_as_u8_slice_mut().chunks_exact_mut(4) {
            let lum =
                (0.2126 * f32::from(px[0]) + 0.7152 * f32::from(px[1]) + 0.0722 * f32::from(px[2]))
                    .round()
                    .clamp(0.0, 255.0) as u8;
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
            px[3] = lum;
        }
    }

    let paint = vello_cpu::Image {
        image: vello_cpu::ImageSource::Pixmap(Arc::new(mask_pixmap)),
        sampler: ImageSampler::default(),
    };
    context.set_transform(Affine::IDENTITY);
    context.push_layer(
        None,
        Some(BlendMode::new(Mix::Normal, Compose::DestIn)),
        None,
        None,
        None,
    );
    context.set_paint(paint);
    context.fill_rect(&Rect::new(0.0, 0.0, f64::from(width), f64::from(height)));
    context.pop_layer();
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
    fn content_under_a_filter_that_is_not_drawn_still_shows() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
            <defs><filter id="f"><feTurbulence baseFrequency="0.1"/></filter></defs>
            <rect width="20" height="10" fill="#ff0000" filter="url(#f)"/>
        </svg>"##;
        assert_eq!(pixel_at(&rasterize(svg, 20, 10), 10, 5), [255, 0, 0, 255]);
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
