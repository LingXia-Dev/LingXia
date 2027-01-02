//! Geometry snapping and paint helpers shared by the CPU and GPU renderers.
use crate::scene::node::ClipSnapshot;
use kurbo::{Affine, Rect as PaintRect, RoundedRect, Shape};
use vello_common::filter::FilterData;
use vello_common::filter_effects::Filter;

/// The glyph run's outline growth: none unless the run synthesizes bold.
#[cfg(feature = "gpu")]
pub(crate) fn font_embolden(size: f32, embolden: bool) -> glifo::FontEmbolden {
    if !embolden {
        return glifo::FontEmbolden::default();
    }
    let reach = f64::from(crate::scene::paint::embolden_reach(size));
    glifo::FontEmbolden::new(kurbo::Diagonal2::new(reach, reach))
}

pub(crate) fn pixel_snapped(bounds: [f32; 4], transform: Affine) -> [f32; 4] {
    let [sx, ky, kx, sy, tx, ty] = transform.as_coeffs();
    let [x, y, w, h] = bounds.map(f64::from);
    if ky != 0.0 || kx != 0.0 || sx <= 0.0 || sy <= 0.0 || !(w > 0.0 && h > 0.0) {
        return bounds;
    }
    let snap = |v: f64, scale: f64, offset: f64| ((v * scale + offset).round() - offset) / scale;
    let (left, top) = (snap(x, sx, tx), snap(y, sy, ty));
    // A visible sliver keeps at least one device pixel.
    let right = snap(x + w, sx, tx).max(left + 1.0 / sx);
    let bottom = snap(y + h, sy, ty).max(top + 1.0 / sy);
    [left, top, right - left, bottom - top].map(|v| v as f32)
}

/// `shape` with its box on device pixels, as the fills it cuts are; a clip with its own
/// affine is left as is.
pub(crate) fn snapped_clip(shape: &ClipSnapshot, transform: Affine) -> ClipSnapshot {
    if shape.transform.is_some() {
        return *shape;
    }
    ClipSnapshot {
        bounds: pixel_snapped(shape.bounds, transform),
        ..*shape
    }
}

pub(crate) fn image_geometry(
    bitmap: &crate::scene::image::Bitmap,
    bounds: [f32; 4],
    radius: f32,
    fit: crate::scene::image::Fit,
    position: [f32; 2],
) -> Result<(PaintRect, Affine, kurbo::BezPath), String> {
    let pixels = bitmap.pixels();
    sized_image_geometry(
        [pixels.width(), pixels.height()],
        bounds,
        radius,
        fit,
        position,
    )
}

/// [`image_geometry`] for a source of `size` texels.
pub(crate) fn sized_image_geometry(
    size: [u16; 2],
    bounds: [f32; 4],
    radius: f32,
    fit: crate::scene::image::Fit,
    position: [f32; 2],
) -> Result<(PaintRect, Affine, kurbo::BezPath), String> {
    texel_image_geometry(size, bounds, radius, fit, position, 1.0)
}

/// [`sized_image_geometry`] where `texels` source pixels make one unit of `bounds`.
pub(crate) fn texel_image_geometry(
    size: [u16; 2],
    bounds: [f32; 4],
    radius: f32,
    fit: crate::scene::image::Fit,
    position: [f32; 2],
    texels: f32,
) -> Result<(PaintRect, Affine, kurbo::BezPath), String> {
    let [x, y, w, h] = crate::scene::image::placement_at(size, bounds, fit, position, texels)?;
    let rect = PaintRect::new(x as f64, y as f64, (x + w) as f64, (y + h) as f64);
    let transform = Affine::translate((x as f64, y as f64))
        * Affine::scale_non_uniform(w as f64 / f64::from(size[0]), h as f64 / f64::from(size[1]));
    let [x, y, w, h] = bounds;
    let clip = RoundedRect::new(
        x as f64,
        y as f64,
        (x + w) as f64,
        (y + h) as f64,
        radius as f64,
    )
    .to_path(0.1);
    Ok((rect, transform, clip))
}

/// Keeps what is drawn next only where the glyphs below it have coverage.
#[cfg(feature = "gpu")]
pub(crate) fn text_clip_blend() -> peniko::BlendMode {
    peniko::BlendMode::new(peniko::Mix::Normal, peniko::Compose::SrcIn)
}

/// A Gaussian blur whose standard deviation is `radius` in the layer's own units.
pub(crate) fn blur_filter(radius: f32) -> Filter {
    Filter::from_function(vello_common::filter_effects::FilterFunction::Blur { radius })
}

/// The transparent border vello_gpu keeps around a filter layer in its texture, both sides.
const FILTER_BORDER: u16 = 2 * (vello_common::filter::gaussian_blur::MAX_KERNEL_SIZE as u16 / 2);

fn to_tiles(rect: PaintRect) -> PaintRect {
    let tile = f64::from(vello_common::tile::Tile::WIDTH);
    rect.scale_from_origin(1.0 / tile)
        .expand()
        .scale_from_origin(tile)
}

/// What vello records of a scene this large.
#[cfg(any(test, feature = "gpu"))]
pub(crate) fn scene_viewport([width, height]: [u16; 2]) -> PaintRect {
    to_tiles(PaintRect::new(0.0, 0.0, width.into(), height.into()))
}

/// What vello records inside a filter layer pushed where it records `parent`.
pub(crate) fn filter_viewport(filter: &FilterData, parent: PaintRect) -> PaintRect {
    let pad = filter.source_padding;
    PaintRect::new(
        parent.x0 - f64::from(pad.left),
        parent.y0 - f64::from(pad.top),
        parent.x1 + f64::from(pad.right),
        parent.y1 + f64::from(pad.bottom),
    )
}

/// Whether a filter layer covering `covered` fits a texture of `limit` a side.
pub(crate) fn layer_fits(covered: PaintRect, limit: u16) -> bool {
    covered.width().max(covered.height()) + f64::from(FILTER_BORDER) <= f64::from(limit)
}

/// What a filter layer over `content` covers, in device pixels; `None` when its texture would
/// pass `limit` a side, for which vello refuses the whole scene.
pub(crate) fn filter_layer(
    filter: &FilterData,
    content: PaintRect,
    viewport: PaintRect,
    limit: u16,
) -> Option<PaintRect> {
    let content = to_tiles(content.intersect(viewport));
    let pad = filter.filter_padding;
    let covered = PaintRect::new(
        content.x0 - f64::from(pad.left),
        content.y0 - f64::from(pad.top),
        content.x1 + f64::from(pad.right),
        content.y1 + f64::from(pad.bottom),
    )
    .intersect(viewport);
    layer_fits(covered, limit).then_some(covered)
}

/// A canvas run's layers, outermost first, without the filters that [`filter_layer`] refuses.
/// `content` is what the run draws, and `viewport` what vello records around the run.
pub(crate) fn fitting_layers(
    layers: Vec<(Option<Filter>, Option<f32>)>,
    transform: Affine,
    mut content: PaintRect,
    mut viewport: PaintRect,
    limit: u16,
) -> Vec<(Option<Filter>, Option<f32>)> {
    let placed: Vec<_> = layers
        .iter()
        .map(|(filter, _)| {
            filter.as_ref().map(|filter| {
                let filter = FilterData::new(filter.clone(), transform);
                viewport = filter_viewport(&filter, viewport);
                (filter, viewport)
            })
        })
        .collect();
    let mut kept: Vec<_> = layers
        .into_iter()
        .zip(placed)
        .rev()
        .filter_map(|(layer, placed)| {
            if let Some((filter, viewport)) = placed {
                content = filter_layer(&filter, content, viewport, limit)?;
            }
            Some(layer)
        })
        .collect();
    kept.reverse();
    kept
}

/// Paints a `<canvas>` drawing's items under `base`, the content-box origin's transform. Both
/// rasterizers offer the same calls, so one walk serves them; `image` finds a source's bound
/// pixels and `bitmap` a carried bitmap's, as the rasterizer's image paint, their size and the
/// source's own size; `area` is the canvas in device pixels; `room` is what vello records
/// around the canvas and the largest texture a filter may take, if there is a limit. The
/// context must be isolated in its own layer when the drawing isolates: a clear or a composite
/// works on what that layer holds.
macro_rules! paint_canvas {
    ($context:expr, $drawing:expr, $inks:expr, $base:expr, $area:expr, $image:expr, $bitmap:expr, $room:expr) => {{
        use crate::scene::canvas::{Item, Paint as CanvasPaint, Step};
        use kurbo::{Affine, BezPath, Rect, Shape};
        use peniko::color::{AlphaColor, Srgb};
        use peniko::{BlendMode, Compose, Extend, Fill, ImageQuality, ImageSampler, Mix};
        use vello_common::filter_effects::{EdgeMode, Filter, FilterPrimitive};
        let context = &mut *$context;
        let drawing: &crate::scene::canvas::Drawing = $drawing;
        let inks: &crate::scene::canvas::Inks = &$inks;
        let base: Affine = $base;
        let area: Rect = $area;
        let room: Option<(Rect, u16)> = $room;
        let kept_stroke = context.stroke().clone();
        let items: Vec<&Item> = drawing.items().collect();
        let mut index = 0;
        // The composite and effects items draw with; where the open layers end and how many.
        let mut mode = 0u8;
        let mut effects: Option<std::sync::Arc<crate::scene::canvas::Effects>> = None;
        let (mut layer_end, mut layers) = (None::<usize>, 0usize);
        // The run turned the open clip paths into layers; they are pushed again after it.
        let mut reclip = false;
        // The open clip paths, so pixels put with `putImageData` can draw outside them.
        let mut clips: Vec<(&BezPath, Fill)> = Vec::new();
        let shadow_color =
            |shadow: &crate::scene::canvas::Shadow| match inks.paint(&shadow.ink, 1.0) {
                Some(CanvasPaint::Color(color)) => Some(color),
                _ => None,
            };
        while index < items.len() || layer_end.is_some() {
            if layer_end == Some(index) {
                for _ in 0..layers {
                    context.pop_layer();
                }
                if reclip {
                    context.set_transform(base);
                    for (path, rule) in &clips {
                        context.set_fill_rule(*rule);
                        context.push_clip_path(path);
                    }
                }
                (layer_end, layers, reclip) = (None, 0, false);
                if index == items.len() {
                    break;
                }
            }
            match items[index] {
                Item::Composite(next) => {
                    mode = *next;
                    index += 1;
                    continue;
                }
                Item::Effects(next) => {
                    effects = next.clone();
                    index += 1;
                    continue;
                }
                _ => {}
            }
            if (mode != 0 || effects.is_some())
                && layer_end.is_none()
                && matches!(
                    items[index],
                    Item::Fill { .. } | Item::Stroke { .. } | Item::Image { .. }
                )
            {
                // One layer per run, bounded to what it draws: a full-canvas layer costs a pass.
                let reach = effects.as_ref().map_or(0.0, |effects| effects.reach());
                let (end, bounds) = crate::scene::canvas::layer_run(&items, index, mode, reach);
                let rect = bounds.map_or(area, |bounds| {
                    base.transform_rect_bbox(bounds).intersect(area)
                });
                let clip = Shape::to_path(&rect, 0.1);
                // A filter layer moves its content to keep it off negative coordinates, and the
                // clip paths open around it would move too: they become clip layers for the run,
                // inside the blend layer, so the blend still composes with what the canvas holds.
                let reclipped = effects.is_some() && !clips.is_empty();
                if reclipped {
                    for _ in &clips {
                        context.pop_clip();
                    }
                }
                context.set_transform(Affine::IDENTITY);
                if mode != 0 {
                    let (blend, _) = crate::scene::canvas::composite(mode);
                    context.push_layer(Some(&clip), Some(blend), None, None, None);
                    layers += 1;
                }
                if reclipped {
                    context.set_transform(base);
                    for (path, rule) in &clips {
                        context.set_fill_rule(*rule);
                        context.push_layer(Some(path), None, None, None, None);
                        layers += 1;
                    }
                    reclip = true;
                }
                if let Some(effects) = &effects {
                    // Filter parameters scale with the transform a layer is pushed under: canvas
                    // points, whatever the drawing's own transform.
                    let drop_shadow = |shadow: &crate::scene::canvas::Shadow| {
                        shadow_color(shadow).map(|color| {
                            Filter::from_primitive(FilterPrimitive::DropShadow {
                                dx: shadow.offset[0] as f32,
                                dy: shadow.offset[1] as f32,
                                std_deviation: shadow.sigma as f32,
                                color,
                                edge_mode: EdgeMode::None,
                            })
                        })
                    };
                    let mut filters: Vec<(Option<Filter>, Option<f32>)> = Vec::new();
                    if let Some(filter) = effects.shadow.as_ref().and_then(drop_shadow) {
                        filters.push((Some(filter), None));
                    }
                    // The list applies first to last: the last is the outermost layer.
                    for step in effects.filter.iter().rev() {
                        filters.push(match step {
                            Step::Blur(sigma) => (
                                Some(crate::renderer::paint_common::blur_filter(*sigma as f32)),
                                None,
                            ),
                            Step::Opacity(amount) => (None, Some(*amount)),
                            Step::DropShadow(shadow) => match drop_shadow(shadow) {
                                Some(filter) => (Some(filter), None),
                                None => continue,
                            },
                        });
                    }
                    if let Some((viewport, side)) = room {
                        let drawn = match (bounds, items[index]) {
                            (Some(bounds), _) => bounds.inflate(-reach, -reach),
                            (
                                None,
                                Item::Image {
                                    at: [x, y],
                                    size: Some([w, h]),
                                    transform,
                                    ..
                                },
                            ) => {
                                transform.transform_rect_bbox(Rect::new(*x, *y, x + w, y + h).abs())
                            }
                            // Anywhere: the viewport bounds it.
                            _ => Rect::new(-1e7, -1e7, 1e7, 1e7),
                        };
                        let mut drawn = base.transform_rect_bbox(drawn);
                        // Only a clip path cuts what a filter reads; a clip layer does not.
                        if !drawing.isolates() {
                            drawn = drawn.intersect(area);
                        }
                        filters = crate::renderer::paint_common::fitting_layers(
                            filters, base, drawn, viewport, side,
                        );
                    }
                    context.set_transform(base);
                    let local = base.inverse().transform_rect_bbox(rect);
                    let clip = Shape::to_path(&local, 0.1);
                    // Vello shifts the existing clip stack into the filter's source
                    // viewport. Clip the output before that shift, in parent space.
                    if mode == 0 && filters.iter().any(|(filter, _)| filter.is_some()) {
                        context.push_layer(Some(&clip), None, None, None, None);
                        layers += 1;
                    }
                    for (filter, opacity) in filters {
                        let bounds = filter.is_none().then_some(&clip);
                        context.push_layer(bounds, None, opacity, None, filter);
                        layers += 1;
                    }
                }
                layer_end = Some(end);
            }
            if let Some(end) = crate::scene::canvas::clear_run(&items, index) {
                let run = &items[index..end];
                index = end;
                let bounds = run
                    .iter()
                    .filter_map(|item| match item {
                        Item::Clear { path, transform } => {
                            Some((base * *transform).transform_rect_bbox(path.bounding_box()))
                        }
                        _ => None,
                    })
                    .reduce(|a, b| a.union(b))
                    .unwrap_or_default();
                // Black over the run's shapes, composed once to erase what lies under them.
                context.set_transform(Affine::IDENTITY);
                context.push_layer(
                    Some(&Shape::to_path(&bounds, 0.1)),
                    Some(BlendMode::new(Mix::Normal, Compose::DestOut)),
                    None,
                    None,
                    None,
                );
                context.set_paint(AlphaColor::<Srgb>::from_rgba8(0, 0, 0, 255));
                for item in run {
                    match item {
                        Item::Clip { path, rule } => {
                            context.set_transform(base);
                            context.set_fill_rule(*rule);
                            context.push_clip_path(path);
                        }
                        Item::Unclip => context.pop_clip(),
                        Item::Clear { path, transform } => {
                            context.set_transform(base * *transform);
                            context.set_fill_rule(Fill::NonZero);
                            context.fill_path(path);
                        }
                        _ => {}
                    }
                }
                context.pop_layer();
                continue;
            }
            let item = items[index];
            index += 1;
            let (path, at, ink, alpha) = match item {
                Item::Fill {
                    path,
                    transform,
                    ink,
                    alpha,
                    ..
                }
                | Item::Stroke {
                    path,
                    transform,
                    ink,
                    alpha,
                    ..
                } => (path, transform, ink, alpha),
                // Clip paths, not clip layers: a later clear must reach what was drawn before.
                Item::Clip { path, rule } => {
                    context.set_transform(base);
                    context.set_fill_rule(*rule);
                    context.push_clip_path(path);
                    clips.push((path, *rule));
                    continue;
                }
                Item::Unclip => {
                    context.pop_clip();
                    clips.pop();
                    continue;
                }
                Item::Composite(_) | Item::Effects(_) => continue,
                // Always inside a run.
                Item::Clear { .. } => continue,
                // Replaces what the canvas holds in its rectangle, whatever the clips.
                Item::Pixels { bitmap, at } => {
                    let sampler = ImageSampler {
                        quality: ImageQuality::Low,
                        ..Default::default()
                    };
                    let Some((paint, [w, h], _)) = ($bitmap)(bitmap, sampler) else {
                        continue;
                    };
                    for _ in &clips {
                        context.pop_clip();
                    }
                    let rect = Rect::new(at[0], at[1], at[0] + w, at[1] + h);
                    context.set_transform(base);
                    context.push_layer(
                        Some(&Shape::to_path(&rect, 0.1)),
                        Some(BlendMode::new(Mix::Normal, Compose::Copy)),
                        None,
                        None,
                        None,
                    );
                    context.set_paint(paint);
                    context.set_paint_transform(Affine::translate((at[0], at[1])));
                    context.fill_rect(&rect);
                    context.reset_paint_transform();
                    context.pop_layer();
                    for (path, rule) in &clips {
                        context.set_fill_rule(*rule);
                        context.push_clip_path(path);
                    }
                    continue;
                }
                Item::Raster { bitmap, scale } => {
                    let Some((paint, [w, h], _)) = ($bitmap)(bitmap, ImageSampler::default())
                    else {
                        continue;
                    };
                    context.set_transform(base * Affine::scale(1.0 / *scale));
                    context.set_paint(paint);
                    context.fill_rect(&Rect::new(0.0, 0.0, w, h));
                    continue;
                }
                // Nothing shows until the image pipeline has bound the source's pixels.
                Item::Image {
                    src,
                    source,
                    at,
                    size,
                    transform,
                    alpha,
                    smooth,
                } => {
                    let sampler = ImageSampler {
                        quality: match smooth {
                            0 => ImageQuality::Low,
                            3 => ImageQuality::High,
                            _ => ImageQuality::Medium,
                        },
                        alpha: alpha.clamp(0.0, 1.0),
                        ..Default::default()
                    };
                    let found = match *src {
                        crate::scene::canvas::Src::Named(index) => drawing
                            .image_sources()
                            .get(index)
                            .and_then(|name| ($image)(name.as_str(), sampler)),
                        crate::scene::canvas::Src::Held(index) => drawing
                            .picture(index)
                            .and_then(|bitmap| ($bitmap)(bitmap, sampler)),
                    };
                    let Some((paint, decoded, natural)) = found else {
                        continue;
                    };
                    let Some((rect, placed)) = crate::scene::canvas::image_placement(
                        *source, *at, *size, decoded, natural,
                    ) else {
                        continue;
                    };
                    context.set_transform(base * *transform);
                    context.set_paint(paint);
                    context.set_paint_transform(placed);
                    context.fill_rect(&rect);
                    context.reset_paint_transform();
                    continue;
                }
            };
            let Some(paint) = inks.paint(ink, *alpha) else {
                continue;
            };
            context.set_transform(base * *at);
            // A pattern repeats only along its repeated axes: the others clip to the image.
            let mut clipped = false;
            match paint {
                CanvasPaint::Color(color) => context.set_paint(color),
                CanvasPaint::Gradient(gradient, placed) => {
                    context.set_paint(gradient);
                    context.set_paint_transform(placed);
                }
                CanvasPaint::Pattern(pattern, alpha) => {
                    let (x, y) = (
                        pattern.repeat == 0 || pattern.repeat == 1,
                        pattern.repeat == 0 || pattern.repeat == 2,
                    );
                    let extend = |repeat: bool| if repeat { Extend::Repeat } else { Extend::Pad };
                    let sampler = ImageSampler {
                        x_extend: extend(x),
                        y_extend: extend(y),
                        quality: ImageQuality::Medium,
                        alpha,
                    };
                    let found = match pattern.src {
                        crate::scene::canvas::Src::Named(index) => drawing
                            .image_sources()
                            .get(index)
                            .and_then(|name| ($image)(name.as_str(), sampler)),
                        crate::scene::canvas::Src::Held(index) => drawing
                            .picture(index)
                            .and_then(|bitmap| ($bitmap)(bitmap, sampler)),
                    };
                    let Some((paint, decoded, natural)) = found else {
                        continue;
                    };
                    let (w, h) = (natural[0], natural[1]);
                    context.set_paint(paint);
                    context.set_paint_transform(
                        pattern.matrix * Affine::scale_non_uniform(w / decoded[0], h / decoded[1]),
                    );
                    if !(x && y) {
                        const FAR: f64 = 1e7;
                        let (x0, x1) = if x { (-FAR, FAR) } else { (0.0, w) };
                        let (y0, y1) = if y { (-FAR, FAR) } else { (0.0, h) };
                        let mut tile = Shape::to_path(&Rect::new(x0, y0, x1, y1), 0.1);
                        tile.apply_affine(pattern.matrix);
                        context.set_fill_rule(Fill::NonZero);
                        context.push_clip_path(&tile);
                        clipped = true;
                    }
                }
            }
            match item {
                Item::Fill { rule, .. } => {
                    context.set_fill_rule(*rule);
                    context.fill_path(path);
                }
                Item::Stroke { stroke, .. } => {
                    context.set_stroke(stroke.clone());
                    context.stroke_path(path);
                }
                _ => {}
            }
            if clipped {
                context.pop_clip();
            }
            context.reset_paint_transform();
        }
        context.set_fill_rule(Fill::NonZero);
        context.set_stroke(kept_stroke);
    }};
}
pub(crate) use paint_canvas;

#[cfg(test)]
mod tests {
    use super::*;
    use vello_common::filter_effects::{EdgeMode, FilterPrimitive};

    #[test]
    fn a_filter_fits_up_to_its_padding_and_border() {
        let blur = |sigma| FilterData::new(blur_filter(sigma), Affine::IDENTITY);
        let side = |filter: &FilterData, content: PaintRect, width| {
            let viewport = filter_viewport(filter, scene_viewport([width, 64]));
            (1..=u16::MAX)
                .collect::<Vec<_>>()
                .partition_point(|&limit| filter_layer(filter, content, viewport, limit).is_none())
                + 1
        };
        let full = PaintRect::new(0.0, 0.0, 8192.0, 48.0);
        // Three deviations a side, up to whole tiles, and vello_gpu's border.
        assert_eq!(side(&blur(2.0), full, 8192), 8192 + 2 * 8 + 12);
        assert_eq!(side(&blur(20.0), full, 8192), 8192 + 2 * 60 + 12);
        // Content past the scene counts only as far as the filter reads it.
        let wide = PaintRect::new(-9000.0, 0.0, 20000.0, 48.0);
        assert_eq!(side(&blur(20.0), wide, 8190), 8192 + 2 * 60 + 12);
        let small = PaintRect::new(101.0, 0.0, 199.0, 48.0);
        assert_eq!(side(&blur(20.0), small, 8192), 100 + 2 * 60 + 12);
        // The deviation follows the transform.
        let doubled = FilterData::new(blur_filter(10.0), Affine::scale(2.0));
        assert_eq!(side(&doubled, full, 8192), 8192 + 2 * 60 + 12);
    }

    #[test]
    fn a_canvas_filter_counts_the_blur_around_it() {
        let blur = || blur_filter(2.0);
        let outer = FilterData::new(blur(), Affine::IDENTITY);
        let viewport = filter_viewport(&outer, scene_viewport([8160, 64]));
        // The canvas reaches 8 px past the page, where only the outer blur reads.
        let content = PaintRect::new(0.0, 0.0, 8168.0, 48.0);
        let kept = |limit| {
            let layers = vec![(Some(blur()), None)];
            fitting_layers(layers, Affine::IDENTITY, content, viewport, limit).len()
        };
        assert_eq!(kept(8196), 1);
        assert_eq!(kept(8195), 0);
    }

    #[test]
    fn a_canvas_drops_only_the_filters_that_do_not_fit() {
        let shadow = |dx| {
            Filter::from_primitive(FilterPrimitive::DropShadow {
                dx,
                dy: 0.0,
                std_deviation: 0.0,
                color: peniko::color::AlphaColor::from_rgba8(0, 0, 0, 255),
                edge_mode: EdgeMode::None,
            })
        };
        let kept = |layers: Vec<(Option<Filter>, Option<f32>)>, limit| -> Vec<usize> {
            let content = PaintRect::new(0.0, 0.0, 100.0, 40.0);
            let viewport = scene_viewport([1000, 64]);
            fitting_layers(layers, Affine::IDENTITY, content, viewport, limit)
                .into_iter()
                .map(|(filter, _)| {
                    filter.map_or(0, |filter| {
                        FilterData::new(filter, Affine::IDENTITY)
                            .filter_padding
                            .right
                            .into()
                    })
                })
                .collect()
        };
        let layers = || {
            vec![
                (Some(shadow(500.0)), None),
                (None, Some(0.5)),
                (Some(blur_filter(4.0)), None),
            ]
        };
        // The blur leaves 124 px, which the shadow's 500 then widen.
        assert_eq!(kept(layers(), 124 + 500 + 12), [500, 0, 12]);
        assert_eq!(kept(layers(), 124 + 500 + 11), [0, 12]);
        assert_eq!(kept(layers(), 124 + 12), [0, 12]);
        assert_eq!(kept(layers(), 124 + 11), [0]);
    }
}
