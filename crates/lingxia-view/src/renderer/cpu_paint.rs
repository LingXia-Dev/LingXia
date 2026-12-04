//! Vello's rasterization of a display list: the reference the CPU raster is held to, and
//! the path for the frames it does not draw.
use crate::renderer::paint_common::{
    blur_filter, font_embolden, image_geometry, pixel_snapped, snapped_clip, text_clip_blend,
};
use crate::scene::display::*;
use crate::scene::node::*;
use crate::scene::paint::*;
use std::sync::Arc;
use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::{Affine, Rect as PaintRect, Shape};
use vello_cpu::{Pixmap, RenderContext, Resources};

/// A canvas drawing alone, `size` points at `scale` pixels a point, on a clear background:
/// what `toImage` writes and what flattening keeps.
pub(crate) fn rasterize_canvas(
    drawing: &crate::scene::canvas::Drawing,
    inks: &crate::scene::canvas::Inks,
    images: &std::collections::HashMap<String, crate::scene::image::Bitmap>,
    size: [f64; 2],
    scale: f64,
) -> Result<Pixmap, String> {
    let pixels = |points: f64| (points * scale).ceil();
    let (w, h) = (pixels(size[0]), pixels(size[1]));
    if !(w >= 1.0 && h >= 1.0 && w <= 8192.0 && h <= 8192.0) {
        return Err(format!(
            "VIEW_CANVAS: a picture is 1 to 8192 pixels a side, not {w}×{h}"
        ));
    }
    let (w, h) = (w as u16, h as u16);
    let mut context = RenderContext::new(w, h);
    let area = PaintRect::new(0.0, 0.0, f64::from(w), f64::from(h));
    context.push_clip_layer(&area.to_path(0.1));
    let image =
        |src: &str, sampler| crate::renderer::paint_common::bitmap_paint(images.get(src)?, sampler);
    crate::renderer::paint_common::paint_canvas!(
        &mut context,
        drawing,
        inks,
        Affine::scale(scale),
        area,
        image,
        crate::renderer::paint_common::bitmap_paint
    );
    context.pop_layer();
    context.flush();
    let mut output = Pixmap::new(w, h);
    context.render(&mut output, &mut Resources::new());
    Ok(output)
}

impl DisplayList {
    /// CPU reference execution of the multipass path; ordinary pages retain
    /// the single-context fast path until backdrop authoring is integrated.
    pub fn rasterize_composited(self) -> Result<Frame, String> {
        let plan = self.composition_plan()?;
        let mut backend = crate::renderer::cpu::Cpu::new(
            |span, context: &mut RenderContext, resources: &mut Resources| {
                let (background, paints) = self.composition_span(span)?;
                if background && !self.see_through {
                    context.set_paint(AlphaColor::<Srgb>::from_rgb8(246, 247, 251));
                    context.fill_rect(&PaintRect::new(
                        0.0,
                        0.0,
                        self.width as f64,
                        self.height as f64,
                    ));
                }
                self.paint_cpu(
                    context,
                    resources,
                    self.transform_before(paints.start),
                    self.commands[paints].iter().cloned(),
                    None,
                )
            },
        );
        let pixels = plan.render(&mut backend)?;
        drop(backend);
        let pixels = Arc::try_unwrap(pixels)
            .map_err(|_| "VIEW_COMPOSITE: output still borrowed".to_owned())?;
        Ok(Frame {
            pixels,
            nodes: self.nodes,
        })
    }

    /// Vello's frame, the reference every CPU frame is held to.
    pub fn rasterize(self) -> Result<Frame, String> {
        self.rasterize_vello(&mut crate::renderer::cpu::Scratch::default())
    }

    /// A device's frame: drawn by the CPU raster, or by vello when the raster cannot draw
    /// it, reusing what the page's previous frame left in `scratch`.
    pub fn rasterize_with(
        self,
        scratch: &mut crate::renderer::cpu::Scratch,
    ) -> Result<Frame, String> {
        if self.raster_draws() {
            return self.raster(scratch);
        }
        self.rasterize_vello(scratch)
    }

    fn rasterize_vello(
        mut self,
        scratch: &mut crate::renderer::cpu::Scratch,
    ) -> Result<Frame, String> {
        if self.requires_composition() {
            return self.rasterize_composited();
        }
        let mut context = scratch.context(self.width, self.height);
        if !self.see_through {
            context.set_paint(AlphaColor::<Srgb>::from_rgb8(246, 247, 251));
            context.fill_rect(&PaintRect::new(
                0.0,
                0.0,
                self.width as f64,
                self.height as f64,
            ));
        }
        let commands = std::mem::take(&mut self.commands);
        let frame = PaintRect::new(0.0, 0.0, f64::from(self.width), f64::from(self.height));
        self.paint_cpu(
            &mut context,
            &mut scratch.resources,
            Affine::IDENTITY,
            commands,
            Some(frame),
        )?;
        context.flush();
        let mut pixels = scratch.pixmap(self.width, self.height);
        context.render(&mut pixels, &mut scratch.resources);
        scratch.context = Some(context);
        Ok(Frame {
            pixels,
            nodes: self.nodes,
        })
    }

    fn paint_cpu(
        &self,
        context: &mut RenderContext,
        resources: &mut Resources,
        initial_transform: Affine,
        commands: impl IntoIterator<Item = Paint>,
        cull: Option<PaintRect>,
    ) -> Result<(), String> {
        let device = Affine::scale(self.scale as f64);
        let mut logical = checked_paint_transform(initial_transform)?;
        let mut transform = device * logical;
        context.set_transform(transform);
        let mut commands: Vec<Paint> = commands.into_iter().collect();
        fold_opacity(&mut commands);
        let early = self.early_holes(initial_transform, &commands);
        for (index, command) in commands.into_iter().enumerate() {
            for (_, at, shape) in early.iter().filter(|(outer, ..)| *outer == index) {
                context.set_transform(
                    Affine::scale(self.scale as f64) * checked_paint_transform(*at)?,
                );
                cut_hole(context, &shape.path());
                context.set_transform(transform);
            }
            // Outside the device box `cull` it would draw nothing, yet vello would still
            // flatten its path: skip it.
            if let Some(area) = cull
                && let Ok(Some(Some([x, y, w, h]))) = self.paint_box(&command, logical)
            {
                let painted = device.transform_rect_bbox(PaintRect::new(
                    f64::from(x),
                    f64::from(y),
                    f64::from(x + w),
                    f64::from(y + h),
                ));
                if painted.intersect(area).is_zero_area() {
                    continue;
                }
            }
            match command {
                Paint::Transform(matrix) => {
                    logical = checked_paint_transform(matrix)?;
                    transform = device * logical;
                    context.set_transform(transform);
                }
                Paint::Vector {
                    path,
                    color: [r, g, b, a],
                    gradient,
                    bounds,
                } => {
                    let [x, y, w, h] = bounds.map(f64::from);
                    context.push_clip_rect(&PaintRect::new(x, y, x + w, y + h));
                    if let Some(brush) = gradient {
                        context.set_paint(brush.gradient.clone());
                        context.set_paint_transform(brush.transform);
                    } else {
                        context.set_paint(AlphaColor::<Srgb>::from_rgba8(r, g, b, a));
                    }
                    context.fill_path(&path);
                    context.reset_paint_transform();
                    context.pop_clip();
                }
                Paint::Canvas {
                    drawing,
                    inks,
                    origin,
                    bounds,
                    ..
                } => {
                    context.push_clip_layer(
                        &ClipSnapshot {
                            bounds,
                            radius: 0.0,
                            radii: None,
                            transform: None,
                        }
                        .path(),
                    );
                    let base =
                        transform * Affine::translate((f64::from(origin[0]), f64::from(origin[1])));
                    let image = |src: &str, sampler| {
                        crate::renderer::paint_common::bitmap_paint(self.images.get(src)?, sampler)
                    };
                    let [x, y, w, h] = bounds.map(f64::from);
                    let area = vello_cpu::kurbo::Rect::new(x, y, x + w, y + h);
                    let device = transform.transform_rect_bbox(area);
                    crate::renderer::paint_common::paint_canvas!(
                        context,
                        &drawing.0,
                        inks,
                        base,
                        device,
                        image,
                        crate::renderer::paint_common::bitmap_paint
                    );
                    context.set_transform(transform);
                    context.pop_layer();
                }
                Paint::RasterShadow { raster } => {
                    let (rect, transform, clip) = image_geometry(
                        &raster.bitmap,
                        raster.bounds,
                        0.0,
                        crate::scene::image::Fit::Fill,
                        [0.5, 0.5],
                    )?;
                    context.push_clip_path(&clip);
                    context.set_paint(vello_cpu::Image {
                        image: vello_cpu::ImageSource::Pixmap(raster.bitmap.pixels().clone()),
                        sampler: Default::default(),
                    });
                    context.set_paint_transform(transform);
                    context.fill_rect(&rect);
                    context.reset_paint_transform();
                    context.pop_clip();
                }
                Paint::Shadow {
                    shadow,
                    color: [r, g, b, a],
                    bounds,
                    radius,
                } => {
                    if let Some(shape) = shadow.geometry(bounds, radius) {
                        context.push_clip_path(&shape.knockout());
                        context.set_paint(AlphaColor::<Srgb>::from_rgba8(r, g, b, a));
                        if shape.sigma == 0.0 {
                            context.fill_path(&shape.shape().to_path(0.1));
                        } else {
                            context.fill_blurred_rounded_rect(
                                &shape.rect,
                                shape.radius,
                                shape.sigma,
                            );
                        }
                        context.pop_clip();
                    }
                }
                Paint::Area {
                    points,
                    range,
                    color,
                } => {
                    context.set_paint(area_gradient(range, color));
                    context.fill_path(&area_path(&points));
                }
                Paint::Stroke {
                    round,
                    color: [r, g, b, a],
                    points,
                    width,
                } => {
                    context.set_paint(AlphaColor::<Srgb>::from_rgba8(r, g, b, a));
                    context.set_stroke(check_stroke(width, round));
                    context.stroke_path(&check_path(&points));
                }
                Paint::Clip(shape) => push_clip(context, &snapped_clip(&shape, transform)),
                Paint::PopClip => context.pop_clip(),
                Paint::PopOpacity => context.pop_layer(),
                Paint::Mask { .. } => context.push_layer(None, None, None, None, None),
                Paint::Blur { radius, .. } => {
                    context.push_layer(None, None, None, None, Some(blur_filter(radius)))
                }
                Paint::PopBlur => context.pop_layer(),
                Paint::PopMask(mask) => {
                    logical = checked_paint_transform(mask.transform)?;
                    transform = device * logical;
                    context.set_transform(transform);
                    let [x, y, w, h] = mask.bounds.map(f64::from);
                    for layer in &mask.layers {
                        context.push_blend_layer(crate::scene::mask::blend());
                        context.set_paint(layer.gradient.clone());
                        context.set_paint_transform(layer.transform);
                        context.fill_rect(&PaintRect::new(x, y, x + w, y + h));
                        context.reset_paint_transform();
                        context.pop_layer();
                    }
                    context.pop_layer();
                }
                Paint::Opacity { alpha, .. } => context.push_opacity_layer(alpha),
                Paint::Backdrop { .. } | Paint::PopBackdrop => {
                    return Err("VIEW_COMPOSITE: backdrop requires composition".into());
                }
                Paint::Border {
                    corners,
                    color: [r, g, b, a],
                    bounds,
                    widths,
                    radius,
                    style,
                } => {
                    context.set_paint(AlphaColor::<Srgb>::from_rgba8(r, g, b, a));
                    context.fill_path(
                        &crate::scene::border::Border::with_radii(
                            pixel_snapped(bounds, transform),
                            widths,
                            corners.unwrap_or([[radius; 2]; 4]),
                        )
                        .styled_path(style),
                    );
                }
                Paint::Gradient {
                    corners,
                    gradient,
                    bounds: [x, y, w, h],
                    radius,
                } => {
                    let brush = gradient.brush([x, y, w, h]);
                    context.set_paint(brush.gradient);
                    context.set_paint_transform(brush.transform);
                    fill_box(
                        context,
                        pixel_snapped([x, y, w, h], transform),
                        radius,
                        corners,
                    );
                    context.reset_paint_transform();
                }
                Paint::Rect {
                    corners,
                    color: [r, g, b, a],
                    bounds,
                    radius,
                } => {
                    context.set_paint(AlphaColor::<Srgb>::from_rgba8(r, g, b, a));
                    fill_box(context, pixel_snapped(bounds, transform), radius, corners);
                }
                Paint::Image {
                    src,
                    bounds,
                    radius,
                    fit,
                    position,
                } => {
                    if let Some(bitmap) = self.images.get(&src) {
                        let (rect, image, clip) = image_geometry(
                            bitmap,
                            pixel_snapped(bounds, transform),
                            radius,
                            fit,
                            position,
                        )?;
                        context.push_clip_path(&clip);
                        context.set_paint(vello_cpu::Image {
                            image: vello_cpu::ImageSource::Pixmap(bitmap.pixels().clone()),
                            sampler: sampler(device * logical * image),
                        });
                        context.set_paint_transform(image);
                        context.fill_rect(&rect);
                        context.reset_paint_transform();
                        context.pop_clip();
                    }
                }
                // No decoder feeds the CPU renderer: the box's own background shows.
                Paint::Video { .. } => {}
                Paint::WebHole {
                    key,
                    picture,
                    bounds,
                    radius,
                    corners,
                    degraded,
                } => {
                    let shape = ClipSnapshot {
                        bounds,
                        radius,
                        radii: corners,
                        transform: None,
                    }
                    .path();
                    if (degraded
                        || (self.web_pictures && crate::scene::webview::is_ready_key(&key)))
                        && let Some(bitmap) = self.images.get(&picture)
                    {
                        let (rect, transform, clip) = image_geometry(
                            bitmap,
                            bounds,
                            0.0,
                            crate::scene::image::Fit::Fill,
                            [0.5, 0.5],
                        )?;
                        context.push_clip_path(&shape);
                        context.push_clip_path(&clip);
                        context.set_paint(vello_cpu::Image {
                            image: vello_cpu::ImageSource::Pixmap(bitmap.pixels().clone()),
                            sampler: Default::default(),
                        });
                        context.set_paint_transform(transform);
                        context.fill_rect(&rect);
                        context.reset_paint_transform();
                        context.pop_clip();
                        context.pop_clip();
                    } else if !self.web_pictures && crate::scene::webview::is_ready_key(&key) {
                        // Live, or held live: the native view shows through.
                        cut_hole(context, &shape);
                    }
                }
                Paint::Text {
                    color: [r, g, b, a],
                    font,
                    size,
                    coordinates,
                    skew,
                    embolden,
                    glyphs,
                    ink,
                    gradient,
                } => {
                    // `bg-clip-text`: the glyphs are a coverage mask the gradient is drawn through.
                    let clipped = gradient
                        .as_ref()
                        .zip(crate::scene::paint::clip_text_box(ink, &glyphs, size, skew));
                    if clipped.is_some() {
                        context.push_layer(None, None, None, None, None);
                        context.set_paint(AlphaColor::<Srgb>::from_rgba8(0, 0, 0, 255));
                    } else {
                        context.set_paint(AlphaColor::<Srgb>::from_rgba8(r, g, b, a));
                    }
                    if crate::text::outlines::external(&font) {
                        if let Some(path) = crate::text::outlines::run_path(
                            &font,
                            size,
                            &coordinates,
                            skew,
                            &glyphs,
                        ) {
                            context.fill_path(&path);
                        }
                    } else {
                        context
                            .glyph_run(resources, &font)
                            .font_size(size)
                            .font_embolden(font_embolden(size, embolden))
                            .glyph_transform(Affine::new([1.0, 0.0, -skew, 1.0, 0.0, 0.0]))
                            .normalized_coords(&coordinates)
                            .fill_glyphs(glyphs.into_iter())
                            .map_err(|e| e.to_string())?;
                    }
                    if let Some((brush, [x, y, w, h])) = clipped {
                        context.push_blend_layer(text_clip_blend());
                        context.set_paint(brush.gradient.clone());
                        context.set_paint_transform(brush.transform);
                        context.fill_rect(&PaintRect::new(
                            f64::from(x),
                            f64::from(y),
                            f64::from(x + w),
                            f64::from(y + h),
                        ));
                        context.reset_paint_transform();
                        context.pop_layer();
                        context.pop_layer();
                    }
                }
            }
        }
        Ok(())
    }
}

/// Images are decoded at their display size, so most land near 1:1 on device pixels: those
/// sample the nearest texel rather than filtering four.
fn sampler(to_device: Affine) -> vello_cpu::peniko::ImageSampler {
    let [a, b, c, d, _, _] = to_device.as_coeffs();
    let unit = b.abs() < 1e-6 && c.abs() < 1e-6 && (a - 1.0).abs() < 0.01 && (d - 1.0).abs() < 0.01;
    let sampler = vello_cpu::peniko::ImageSampler::default();
    if unit {
        sampler.with_quality(vello_cpu::peniko::ImageQuality::Low)
    } else {
        sampler
    }
}

/// An opacity group around one solid-colour paint becomes that paint at the product alpha:
/// one shape blends once either way, and the group's layer buffer and composite go.
pub(crate) fn fold_opacity(commands: &mut Vec<Paint>) {
    let mut folded = Vec::new();
    let mut i = 0;
    while i + 2 < commands.len() {
        if let Paint::Opacity { alpha, .. } = commands[i]
            && matches!(commands[i + 2], Paint::PopOpacity)
            && let Some(color) = solid_color(&mut commands[i + 1])
        {
            color[3] = (f32::from(color[3]) * alpha.clamp(0.0, 1.0)).round() as u8;
            folded.extend([i, i + 2]);
            i += 3;
        } else {
            i += 1;
        }
    }
    if folded.is_empty() {
        return;
    }
    let mut index = 0;
    commands.retain(|_| {
        let keep = folded.binary_search(&index).is_err();
        index += 1;
        keep
    });
}

/// The colour of a paint that draws a single shape in it. Not text: bitmap and colour glyphs
/// ignore the paint colour, and overlapping glyphs would blend twice.
fn solid_color(paint: &mut Paint) -> Option<&mut [u8; 4]> {
    match paint {
        Paint::Rect { color, .. }
        | Paint::Border { color, .. }
        | Paint::Stroke { color, .. }
        | Paint::Shadow { color, .. }
        | Paint::Vector {
            color,
            gradient: None,
            ..
        } => Some(color),
        _ => None,
    }
}

/// Clips without an isolated layer: a layer costs a buffer and a composite per clip.
fn push_clip(context: &mut RenderContext, shape: &ClipSnapshot) {
    if shape.radius == 0.0 && shape.radii.is_none() && shape.transform.is_none() {
        let [x, y, w, h] = shape.bounds.map(f64::from);
        context.push_clip_rect(&PaintRect::new(x, y, x + w, y + h));
    } else {
        context.push_clip_path(&shape.path());
    }
}

/// A plain rectangle takes vello's rect fast path instead of a flattened path.
fn fill_box(
    context: &mut RenderContext,
    bounds: [f32; 4],
    radius: f32,
    corners: Option<[[f32; 2]; 4]>,
) {
    if radius == 0.0 && corners.is_none() {
        let [x, y, w, h] = bounds.map(f64::from);
        context.fill_rect(&PaintRect::new(x, y, x + w, y + h));
    } else {
        context.fill_path(
            &ClipSnapshot {
                bounds,
                radius,
                radii: corners,
                transform: None,
            }
            .path(),
        );
    }
}

/// Clears `shape` from what is drawn beneath it, so the native view under the surface shows.
fn cut_hole(context: &mut RenderContext, shape: &vello_cpu::kurbo::BezPath) {
    context.push_layer(
        None,
        Some(vello_cpu::peniko::BlendMode::new(
            vello_cpu::peniko::Mix::Normal,
            vello_cpu::peniko::Compose::DestOut,
        )),
        None,
        None,
        None,
    );
    context.set_paint(AlphaColor::<Srgb>::from_rgba8(0, 0, 0, 255));
    context.fill_path(shape);
    context.pop_layer();
}
