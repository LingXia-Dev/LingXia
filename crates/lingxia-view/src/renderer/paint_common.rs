//! Geometry snapping and paint helpers shared by the CPU and GPU rasterizers.
use crate::scene::node::ClipSnapshot;
use vello_cpu::kurbo::{Affine, Rect as PaintRect, RoundedRect, Shape};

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
) -> Result<(PaintRect, Affine, vello_cpu::kurbo::BezPath), String> {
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
) -> Result<(PaintRect, Affine, vello_cpu::kurbo::BezPath), String> {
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
) -> Result<(PaintRect, Affine, vello_cpu::kurbo::BezPath), String> {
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
pub(crate) fn text_clip_blend() -> vello_cpu::peniko::BlendMode {
    vello_cpu::peniko::BlendMode::new(
        vello_cpu::peniko::Mix::Normal,
        vello_cpu::peniko::Compose::SrcIn,
    )
}

/// A Gaussian blur whose standard deviation is `radius` in the layer's own units.
pub(crate) fn blur_filter(radius: f32) -> vello_common::filter_effects::Filter {
    vello_common::filter_effects::Filter::from_function(
        vello_common::filter_effects::FilterFunction::Blur { radius },
    )
}

/// Paints a `<canvas>` drawing's items under `base`, the content-box origin's transform. Both
/// rasterizers offer the same calls, so one walk serves them; `image` finds a source's bound
/// pixels as the rasterizer's image paint, their size and the source's own size; `area` is the
/// canvas in device pixels. The context must be isolated in its own layer when the drawing
/// isolates: a clear or a composite works on what that layer holds.
macro_rules! paint_canvas {
    ($context:expr, $drawing:expr, $inks:expr, $base:expr, $area:expr, $image:expr) => {{
        use crate::scene::canvas::{Item, Paint as CanvasPaint};
        use vello_cpu::color::{AlphaColor, Srgb};
        use vello_cpu::peniko::{BlendMode, Compose, Fill, Mix};
        let context = &mut *$context;
        let drawing: &crate::scene::canvas::Drawing = $drawing;
        let inks: &crate::scene::canvas::Inks = &$inks;
        let base: vello_cpu::kurbo::Affine = $base;
        let kept_stroke = context.stroke().clone();
        let items: Vec<&Item> = drawing.items().collect();
        let mut index = 0;
        // The composite items draw with, and where its open layer ends.
        let (mut mode, mut layer_end) = (0u8, None::<usize>);
        while index < items.len() || layer_end.is_some() {
            if layer_end == Some(index) {
                context.pop_layer();
                layer_end = None;
                if index == items.len() {
                    break;
                }
            }
            if let Item::Composite(next) = items[index] {
                mode = *next;
                index += 1;
                continue;
            }
            if mode != 0
                && layer_end.is_none()
                && matches!(
                    items[index],
                    Item::Fill { .. } | Item::Stroke { .. } | Item::Image { .. }
                )
            {
                // One layer per run, bounded to what it draws: a full-canvas layer costs a pass.
                let (end, bounds) = crate::scene::canvas::composite_run(&items, index, mode);
                let (blend, _) = crate::scene::canvas::composite(mode);
                let rect = bounds.map_or($area, |bounds| {
                    base.transform_rect_bbox(bounds).intersect($area)
                });
                context.set_transform(vello_cpu::kurbo::Affine::IDENTITY);
                context.push_layer(
                    Some(&vello_cpu::kurbo::Shape::to_path(&rect, 0.1)),
                    Some(blend),
                    None,
                    None,
                    None,
                );
                layer_end = Some(end);
            }
            if let Some(end) = crate::scene::canvas::clear_run(&items, index) {
                let run = &items[index..end];
                index = end;
                let bounds = run
                    .iter()
                    .filter_map(|item| match item {
                        Item::Clear { path, transform } => {
                            use vello_cpu::kurbo::Shape;
                            Some((base * *transform).transform_rect_bbox(path.bounding_box()))
                        }
                        _ => None,
                    })
                    .reduce(|a, b| a.union(b))
                    .unwrap_or_default();
                // Black over the run's shapes, composed once to erase what lies under them.
                context.set_transform(vello_cpu::kurbo::Affine::IDENTITY);
                context.push_layer(
                    Some(&vello_cpu::kurbo::Shape::to_path(&bounds, 0.1)),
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
                    continue;
                }
                Item::Unclip => {
                    context.pop_clip();
                    continue;
                }
                Item::Composite(_) => continue,
                // Always inside a run.
                Item::Clear { .. } => continue,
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
                    let Some(name) = drawing.image_sources().get(*src) else {
                        continue;
                    };
                    let sampler = vello_cpu::peniko::ImageSampler {
                        quality: match smooth {
                            0 => vello_cpu::peniko::ImageQuality::Low,
                            3 => vello_cpu::peniko::ImageQuality::High,
                            _ => vello_cpu::peniko::ImageQuality::Medium,
                        },
                        alpha: alpha.clamp(0.0, 1.0),
                        ..Default::default()
                    };
                    let Some((paint, decoded, natural)) = ($image)(name.as_str(), sampler) else {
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
            match paint {
                CanvasPaint::Color(color) => context.set_paint(color),
                CanvasPaint::Gradient(gradient, placed) => {
                    context.set_paint(gradient);
                    context.set_paint_transform(placed);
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
            context.reset_paint_transform();
        }
        context.set_fill_rule(Fill::NonZero);
        context.set_stroke(kept_stroke);
    }};
}
pub(crate) use paint_canvas;
