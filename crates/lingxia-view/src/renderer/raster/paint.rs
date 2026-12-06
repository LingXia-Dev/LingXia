//! A display list's paints drawn by the raster: the one place it reads the scene.
use super::canvas::{IRect, premultiply};
use super::clip::ClipShape;
use super::coverage::{Coverage, Mask, Minus, RRectCov, RectCov, Row};
use super::fill::fill;
use super::glyph;
use super::painter::{BlurOpened, Group, MaskFade, Painter, Source};
use super::resampled::{CopyShader, Resampled};
use super::shader::{GradientShader, ImageShader, SurfaceShader};
use super::shadow::ShadowCov;
use crate::pixmap::Pixmap;
use crate::renderer::paint_common::{image_geometry, pixel_snapped, snapped_clip};
use crate::scene::border::{Border, LineStyle, RoundedBox};
use crate::scene::display::DisplayList;
use crate::scene::node::ClipSnapshot;
use crate::scene::paint::*;
use kurbo::{Affine, Rect, Shape, StrokeOpts};
use std::sync::Arc;

/// Device pixels of flattening error for strokes, before the transform.
const STROKE_TOLERANCE: f64 = 0.1;

impl DisplayList {
    /// Draws `commands`, which start under `initial_transform` and have been through
    /// [`fold_opacity`], with `painter`.
    pub(crate) fn paint_raster(
        &self,
        painter: &mut Painter,
        initial_transform: Affine,
        commands: &[Paint],
    ) -> Result<(), String> {
        let device = Affine::scale(f64::from(self.scale));
        let mut logical = checked_paint_transform(initial_transform)?;
        let mut transform = device * logical;
        let early = self.early_holes(initial_transform, commands);
        let (hidden, opacity_bounds) = if early.is_empty() {
            (
                // A blur reads past what the painter shows, as far as the whole frame when
                // blurred once for every band: nothing it reads is culled.
                self.hidden(
                    logical,
                    commands,
                    if self.has_blur(commands) {
                        IRect::frame(self.width, self.height)
                    } else {
                        painter.visible()
                    },
                )?,
                self.opacity_bounds(logical, commands)?,
            )
        } else {
            (Vec::new(), Vec::new())
        };
        // Open blur groups another band blurred: their content is skipped, but for the
        // transforms that hold after them.
        let mut skipping = 0usize;
        for (index, command) in commands.iter().enumerate() {
            if skipping > 0 {
                match command {
                    Paint::Transform(matrix) => logical = checked_paint_transform(*matrix)?,
                    Paint::PopMask(mask) => logical = checked_paint_transform(mask.transform)?,
                    Paint::Blur { .. } => skipping += 1,
                    Paint::PopBlur => skipping -= 1,
                    _ => {}
                }
                transform = device * logical;
                continue;
            }
            if hidden.get(index) == Some(&true) {
                continue;
            }
            for (_, at, shape) in early.iter().filter(|(outer, ..)| *outer == index) {
                let at = device * checked_paint_transform(*at)?;
                if let Some(area) = area(at, &shape.rounded_box(), painter.visible()) {
                    painter.draw(&area, Source::Clear);
                }
            }
            if draws(command)
                && let Ok(Some(Some([x, y, w, h]))) = self.paint_box(command, logical)
            {
                let painted = device.transform_rect_bbox(Rect::new(
                    f64::from(x),
                    f64::from(y),
                    f64::from(x + w),
                    f64::from(y + h),
                ));
                if device_rect(painted)
                    .intersect(&painter.visible())
                    .is_empty()
                {
                    continue;
                }
            }
            match command {
                Paint::Transform(matrix) => {
                    logical = checked_paint_transform(*matrix)?;
                    transform = device * logical;
                }
                Paint::Vector {
                    path,
                    color,
                    gradient,
                    bounds,
                } => {
                    painter.clips.push(clip_box(
                        transform,
                        &rounded(*bounds, 0.0, None),
                        painter.visible(),
                    ));
                    if let Some(mask) = fill(path.iter(), transform, painter.visible(), 0) {
                        match gradient {
                            Some(brush) => {
                                if let Some(shader) = GradientShader::new(
                                    &brush.gradient,
                                    transform * brush.transform,
                                ) {
                                    painter.draw(&mask, Source::Shade(&shader));
                                }
                            }
                            None => painter.draw(&mask, Source::Solid(premultiply(*color))),
                        }
                    }
                    painter.clips.pop();
                }
                Paint::RasterShadow { raster } => {
                    let (rect, image, _) = image_geometry(
                        &raster.bitmap,
                        raster.bounds,
                        0.0,
                        crate::scene::image::Fit::Fill,
                        [0.5, 0.5],
                    )?;
                    let clip = rounded(raster.bounds, 0.0, None);
                    draw_image(
                        painter,
                        raster.bitmap.pixels(),
                        rect,
                        image,
                        transform,
                        Some(&clip),
                    );
                }
                Paint::Shadow {
                    shadow,
                    color,
                    bounds,
                    radius,
                } => {
                    if let Some(g) = shadow.corner_geometry(*bounds, [*radius; 4]) {
                        let visible = painter.visible();
                        let owner = area(transform, &g.owner, visible);
                        let owner = owner.as_ref().map(|o| o as &dyn Coverage);
                        let color = Source::Solid(premultiply(*color));
                        if g.sigma == 0.0 {
                            if let Some(shape) = area(transform, &g.shape, visible) {
                                painter.draw(&Minus::new(&shape, owner), color);
                            }
                        } else {
                            let [x, y, w, h] = g.shape.bounds.map(|v| v as f32);
                            let [ex, ey, ew, eh] = g.extent.map(f64::from);
                            let blurred = ShadowCov::new(
                                [x, y, x + w, y + h],
                                g.shape.radii[0][0] as f32,
                                g.sigma,
                                transform.inverse(),
                                device_rect(transform.transform_rect_bbox(Rect::new(
                                    ex,
                                    ey,
                                    ex + ew,
                                    ey + eh,
                                ))),
                            );
                            painter.draw(&Minus::new(&blurred, owner), color);
                        }
                    }
                }
                Paint::Area {
                    points,
                    range,
                    color,
                } => {
                    if let Some(shader) =
                        GradientShader::new(&area_gradient(*range, *color), transform)
                        && let Some(mask) =
                            fill(area_path(points).iter(), transform, painter.visible(), 0)
                    {
                        painter.draw(&mask, Source::Shade(&shader));
                    }
                }
                Paint::Stroke {
                    round,
                    color,
                    points,
                    width,
                } => {
                    let scale = transform.determinant().abs().sqrt().max(1e-6);
                    let outline = kurbo::stroke(
                        check_path(points).iter(),
                        &check_stroke(*width, *round),
                        &StrokeOpts::default(),
                        STROKE_TOLERANCE / scale,
                    );
                    if let Some(mask) = fill(outline.iter(), transform, painter.visible(), 0) {
                        painter.draw(&mask, Source::Solid(premultiply(*color)));
                    }
                }
                Paint::Clip(shape) => {
                    let shape = clip_shape(
                        &snapped_clip(shape, transform),
                        transform,
                        painter.visible(),
                    );
                    painter.clips.push(shape);
                }
                Paint::PopClip => painter.clips.pop(),
                Paint::Opacity { alpha, .. } => painter.push_within(
                    Group::Opacity((alpha.clamp(0.0, 1.0) * 255.0).round() as u8),
                    opacity_bounds.get(index).copied().flatten(),
                ),
                Paint::Mask { .. } => painter.push(Group::Mask),
                Paint::Blur { radius, .. } => {
                    let sigma = self.blur_sigma(*radius, logical);
                    let within = opacity_bounds.get(index).copied().flatten();
                    if let BlurOpened::Drawn = painter.push_blur(sigma, within, index) {
                        skipping = 1;
                    }
                }
                Paint::PopOpacity | Paint::PopBlur => painter.pop(&[], None),
                Paint::PopMask(mask) => {
                    logical = checked_paint_transform(mask.transform)?;
                    transform = device * logical;
                    let fades: Vec<GradientShader> = mask
                        .layers
                        .iter()
                        .filter_map(|b| GradientShader::new(&b.gradient, transform * b.transform))
                        .collect();
                    let fades: Vec<&dyn MaskFade> =
                        fades.iter().map(|f| f as &dyn MaskFade).collect();
                    let keep = area(
                        transform,
                        &rounded(mask.bounds, 0.0, None),
                        painter.target_rect(),
                    );
                    let empty = Mask::default();
                    let keep: &dyn Coverage = match &keep {
                        Some(keep) => keep,
                        None => &empty,
                    };
                    painter.pop(&fades, Some(keep));
                }
                Paint::Backdrop { .. } | Paint::PopBackdrop => {
                    return Err("VIEW_COMPOSITE: backdrop requires composition".into());
                }
                Paint::Border {
                    corners,
                    color,
                    bounds,
                    widths,
                    radius,
                    style,
                } => {
                    let border = Border::with_radii(
                        pixel_snapped(*bounds, transform),
                        *widths,
                        corners.unwrap_or([[*radius; 2]; 4]),
                    );
                    let color = Source::Solid(premultiply(*color));
                    match (style, device_box(transform, &border.outer)) {
                        (LineStyle::Solid, Some(outer)) => {
                            let [.., iw, ih] = border.inner.bounds;
                            let inner = (iw > 0.0 && ih > 0.0)
                                .then(|| device_box(transform, &border.inner))
                                .flatten();
                            let inner = inner.as_ref().map(|i| i as &dyn Coverage);
                            painter.draw(&Minus::new(&outer, inner), color);
                        }
                        _ => {
                            if let Some(mask) = fill(
                                border.styled_path(*style).iter(),
                                transform,
                                painter.visible(),
                                0,
                            ) {
                                painter.draw(&mask, color);
                            }
                        }
                    }
                }
                Paint::Gradient {
                    corners,
                    gradient,
                    bounds,
                    radius,
                } => {
                    let brush = gradient.brush(*bounds);
                    if let Some(shader) =
                        GradientShader::new(&brush.gradient, transform * brush.transform)
                        && let Some(area) = area(
                            transform,
                            &rounded(pixel_snapped(*bounds, transform), *radius, *corners),
                            painter.visible(),
                        )
                    {
                        painter.draw(&area, Source::Shade(&shader));
                    }
                }
                Paint::Rect {
                    corners,
                    color,
                    bounds,
                    radius,
                } => {
                    if let Some(area) = area(
                        transform,
                        &rounded(pixel_snapped(*bounds, transform), *radius, *corners),
                        painter.visible(),
                    ) {
                        painter.draw(&area, Source::Solid(premultiply(*color)));
                    }
                }
                Paint::Image {
                    src,
                    bounds,
                    radius,
                    fit,
                    position,
                } => {
                    if let Some(bitmap) = self.images.get(src) {
                        let snapped = pixel_snapped(*bounds, transform);
                        let (rect, image, _) =
                            image_geometry(bitmap, snapped, *radius, *fit, *position)?;
                        let clip = rounded(snapped, *radius, None);
                        let frame = IRect {
                            x0: 0,
                            y0: 0,
                            x1: i32::from(self.width),
                            y1: i32::from(self.height),
                        };
                        let copy = Resampled::of(
                            bitmap.pixels(),
                            transform * image,
                            frame,
                            frame,
                            painter.makes_copies(),
                        );
                        draw_image_with(
                            painter,
                            bitmap.pixels(),
                            rect,
                            image,
                            transform,
                            Some(&clip),
                            copy.as_deref(),
                        );
                    }
                }
                Paint::Canvas {
                    drawing,
                    inks,
                    origin,
                    bounds,
                    ..
                } => {
                    let [x, y, w, h] = bounds.map(f64::from);
                    let canvas = Rect::new(x, y, x + w, y + h);
                    if device_rect(transform.transform_rect_bbox(canvas))
                        .intersect(&painter.visible())
                        .is_empty()
                    {
                        continue;
                    }
                    let origin = [f64::from(origin[0]), f64::from(origin[1])];
                    if let Some(kept) =
                        self.kept_canvas(painter, transform, drawing, inks, canvas, origin)
                    {
                        let (kept, at) = kept;
                        let draw = |y0: i32, rows: i32| {
                            let up = Affine::translate((0.0, -f64::from(y0)));
                            let [w, h] = kept.extent;
                            crate::renderer::canvas_raster::region(
                                &drawing.0,
                                inks,
                                &self.images,
                                up * kept.map,
                                &(up * Rect::new(0.0, 0.0, w, h).to_path(0.1)),
                                [kept.size[0] as u16, rows as u16],
                            )
                        };
                        let shader = super::kept_canvas::KeptShader {
                            kept: &kept,
                            at,
                            draw: &draw,
                        };
                        painter.draw(
                            &RectCov::from(IRect {
                                x0: at[0],
                                y0: at[1],
                                x1: at[0] + kept.size[0],
                                y1: at[1] + kept.size[1],
                            }),
                            Source::Shade(&shader),
                        );
                        continue;
                    }
                    let shown = device_rect(transform.transform_rect_bbox(canvas))
                        .intersect(&painter.visible());
                    let (left, top) = (f64::from(shown.x0), f64::from(shown.y0));
                    let at = Affine::translate((-left, -top)) * transform;
                    let pixels = crate::renderer::canvas_raster::region(
                        &drawing.0,
                        inks,
                        &self.images,
                        at * Affine::translate((origin[0], origin[1])),
                        &(at * canvas.to_path(0.1)),
                        [shown.width() as u16, shown.height() as u16],
                    );
                    let size = Rect::new(
                        0.0,
                        0.0,
                        f64::from(pixels.width()),
                        f64::from(pixels.height()),
                    );
                    draw_image(
                        painter,
                        &pixels,
                        size,
                        Affine::IDENTITY,
                        Affine::translate((left, top)),
                        None,
                    );
                }
                // A player on a platform layer under the page shows through its cleared picture;
                // until its first frame, and for any other player, the box's background shows.
                Paint::Video {
                    player,
                    bounds,
                    radius,
                    fit,
                    position,
                } => {
                    let picture = crate::renderer::video::is_web_player(player)
                        .then(|| self.images.get(&crate::scene::webview::picture_src(player)))
                        .flatten();
                    if let Some(bitmap) = picture {
                        // A web view has no texture on the CPU: its last capture, at its own
                        // size from the top-left, clipped by the box.
                        let pixels = bitmap.pixels();
                        let (rect, image, _) = crate::renderer::paint_common::texel_image_geometry(
                            [pixels.width(), pixels.height()],
                            *bounds,
                            *radius,
                            *fit,
                            *position,
                            self.scale,
                        )?;
                        let shape = rounded(*bounds, *radius, None);
                        draw_image(painter, pixels, rect, image, transform, Some(&shape));
                    } else if let Some(size) = crate::renderer::video::layer_size(player) {
                        let picture =
                            crate::scene::image::placement(size, *bounds, *fit, *position)
                                .unwrap_or(*bounds);
                        let shape = rounded(*bounds, *radius, None);
                        painter
                            .clips
                            .push(clip_box(transform, &shape, painter.visible()));
                        if let Some(area) =
                            area(transform, &rounded(picture, 0.0, None), painter.visible())
                        {
                            painter.draw(&area, Source::Clear);
                        }
                        painter.clips.pop();
                    }
                }
                Paint::WebHole {
                    key,
                    picture,
                    bounds,
                    radius,
                    corners,
                    degraded,
                } => {
                    let shape = rounded(*bounds, *radius, *corners);
                    let ready = crate::scene::webview::is_ready_key(key);
                    if (*degraded || (self.web_pictures && ready))
                        && let Some(bitmap) = self.images.get(picture)
                    {
                        let (rect, image, _) = image_geometry(
                            bitmap,
                            *bounds,
                            0.0,
                            crate::scene::image::Fit::Fill,
                            [0.5, 0.5],
                        )?;
                        let frame = rounded(*bounds, 0.0, None);
                        painter
                            .clips
                            .push(clip_box(transform, &shape, painter.visible()));
                        draw_image(
                            painter,
                            bitmap.pixels(),
                            rect,
                            image,
                            transform,
                            Some(&frame),
                        );
                        painter.clips.pop();
                    } else if !self.web_pictures
                        && ready
                        && let Some(area) = area(transform, &shape, painter.visible())
                    {
                        // Live, or held live: the native view shows through.
                        painter.draw(&area, Source::Clear);
                    }
                }
                Paint::Text {
                    color,
                    font,
                    size,
                    coordinates,
                    skew,
                    embolden,
                    glyphs,
                    ink,
                    gradient,
                } => draw_text(
                    painter,
                    transform,
                    Text {
                        color: *color,
                        font,
                        size: *size,
                        coords: coordinates,
                        skew: *skew,
                        embolden: *embolden,
                        glyphs,
                        ink: *ink,
                        gradient: gradient.as_deref(),
                    },
                ),
            }
        }
        Ok(())
    }
}

impl DisplayList {
    /// Which of `commands` a later opaque image covers whole within `visible`, with only draws
    /// between them: a page's background under a full-screen photo. Drawn, they would change
    /// no pixel.
    pub(super) fn hidden(
        &self,
        initial: Affine,
        commands: &[Paint],
        visible: IRect,
    ) -> Result<Vec<bool>, String> {
        if !commands
            .iter()
            .any(|c| matches!(c, Paint::Image { radius, .. } if *radius == 0.0))
        {
            return Ok(Vec::new());
        }
        let device = Affine::scale(f64::from(self.scale));
        let under = transforms(initial, commands)?;
        let mut hidden = vec![false; commands.len()];
        // The device pixels an image later in the run replaces whole.
        let mut cover: Option<IRect> = None;
        for (index, command) in commands.iter().enumerate().rev() {
            if !draws(command) {
                cover = None;
                continue;
            }
            if let Some(cover) = cover
                && let Ok(Some(Some([x, y, w, h]))) = self.paint_box(command, under[index])
            {
                // Only the pixels this painter can reach.
                let painted = device_rect(device.transform_rect_bbox(Rect::new(
                    f64::from(x),
                    f64::from(y),
                    f64::from(x + w),
                    f64::from(y + h),
                )))
                .intersect(&visible);
                if !painted.is_empty() && cover.intersect(&painted) == painted {
                    hidden[index] = true;
                    continue;
                }
            }
            if let Some(full) = self.replaced(command, device * under[index])
                && cover.is_none_or(|c| full.area() > c.area())
            {
                cover = Some(full);
            }
        }
        Ok(hidden)
    }

    /// Each opacity or blur group's device box, at the index that opens it: what all its
    /// content can draw, a pixel past for antialiasing, and a blur's reach past that. `None`
    /// where that cannot be told: a paint with no box, or a mask or backdrop inside, which
    /// reach past what they hold.
    pub(super) fn opacity_bounds(
        &self,
        initial: Affine,
        commands: &[Paint],
    ) -> Result<Vec<Option<IRect>>, String> {
        #[cfg(test)]
        if UNBOUNDED_GROUPS.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(Vec::new());
        }
        if !commands
            .iter()
            .any(|c| matches!(c, Paint::Opacity { .. } | Paint::Blur { .. }))
        {
            return Ok(Vec::new());
        }
        let device = Affine::scale(f64::from(self.scale));
        let under = transforms(initial, commands)?;
        let mut bounds = vec![None; commands.len()];
        // Per open group: the index that opened it and what its content draws so far.
        let mut open: Vec<(usize, Option<IRect>)> = Vec::new();
        for (index, command) in commands.iter().enumerate() {
            let reach = match command {
                Paint::Transform(_) => continue,
                Paint::Clip(_)
                | Paint::Opacity { .. }
                | Paint::Mask { .. }
                | Paint::Blur { .. }
                | Paint::Backdrop { .. } => {
                    open.push((index, Some(IRect::EMPTY)));
                    continue;
                }
                Paint::PopClip
                | Paint::PopOpacity
                | Paint::PopMask(_)
                | Paint::PopBlur
                | Paint::PopBackdrop => {
                    let Some((opened, drawn)) = open.pop() else {
                        break;
                    };
                    match commands[opened] {
                        Paint::Opacity { .. } => {
                            bounds[opened] = drawn;
                            drawn
                        }
                        Paint::Blur { radius, .. } => {
                            let sigma = self.blur_sigma(radius, under[opened]);
                            let spread =
                                drawn.map(|d| d.inflate(super::painter::blur_reach(sigma)));
                            bounds[opened] = spread;
                            spread
                        }
                        Paint::Clip(_) => drawn,
                        _ => None,
                    }
                }
                _ => match self.paint_box(command, under[index]) {
                    Ok(Some(Some([x, y, w, h]))) => Some(
                        device_rect(device.transform_rect_bbox(Rect::new(
                            f64::from(x),
                            f64::from(y),
                            f64::from(x + w),
                            f64::from(y + h),
                        )))
                        .inflate(1),
                    ),
                    Ok(Some(None)) => Some(IRect::EMPTY),
                    _ => None,
                },
            };
            if let Some(top) = open.last_mut() {
                top.1 = top.1.zip(reach).map(|(a, b)| a.union(&b));
            }
        }
        Ok(bounds)
    }

    /// A blur of `radius` under `logical`, in device pixels.
    fn blur_sigma(&self, radius: f32, logical: Affine) -> f32 {
        let [sx, _, _, sy, _, _] = logical.as_coeffs();
        radius * self.scale * ((sx * sy).abs().sqrt() as f32)
    }

    /// The device pixels `command` replaces whatever is under them: an opaque, upright,
    /// unrounded image's, inside both its placed box and its clip.
    fn replaced(&self, command: &Paint, transform: Affine) -> Option<IRect> {
        let Paint::Image {
            src,
            bounds,
            radius: 0.0,
            fit,
            position,
        } = command
        else {
            return None;
        };
        let [_, b, c, ..] = transform.as_coeffs();
        let bitmap = self.images.get(src)?;
        if b != 0.0 || c != 0.0 || bitmap.pixels().may_have_transparency() {
            return None;
        }
        let snapped = pixel_snapped(*bounds, transform);
        let (rect, image, _) = image_geometry(bitmap, snapped, 0.0, *fit, *position).ok()?;
        ImageShader::new(bitmap.pixels(), transform * image)?;
        let [x, y, w, h] = snapped.map(f64::from);
        let inner = |r: Rect| {
            let r = transform.transform_rect_bbox(r);
            IRect {
                x0: r.x0.ceil() as i32,
                y0: r.y0.ceil() as i32,
                x1: r.x1.floor() as i32,
                y1: r.y1.floor() as i32,
            }
        };
        let full = inner(rect).intersect(&inner(Rect::new(x, y, x + w, y + h)));
        (!full.is_empty()).then_some(full)
    }

    /// Whether a paint drawn straight into the frame, in no clip or group, replaces every pixel
    /// of `area` with opaque colour: the frame's background under it never shows.
    pub(super) fn covers(&self, area: IRect) -> bool {
        let device = Affine::scale(f64::from(self.scale));
        let Ok(under) = transforms(Affine::IDENTITY, &self.commands) else {
            return false;
        };
        let mut depth = 0usize;
        for (command, logical) in self.commands.iter().zip(under) {
            match command {
                Paint::Clip(_)
                | Paint::Opacity { .. }
                | Paint::Backdrop { .. }
                | Paint::Mask { .. }
                | Paint::Blur { .. } => depth += 1,
                Paint::PopClip
                | Paint::PopOpacity
                | Paint::PopBackdrop
                | Paint::PopMask(_)
                | Paint::PopBlur => depth = depth.saturating_sub(1),
                _ if depth > 0 => {}
                _ => {
                    let t = device * logical;
                    let full = match command {
                        Paint::Image { .. } => self.replaced(command, t),
                        Paint::Rect {
                            color: [.., 255],
                            bounds,
                            radius,
                            corners,
                        } if *radius == 0.0
                            && corners.is_none_or(|c| c.iter().flatten().all(|r| *r == 0.0))
                            && upright(t).is_some() =>
                        {
                            let [x, y, w, h] = pixel_snapped(*bounds, t).map(f64::from);
                            let r = t.transform_rect_bbox(Rect::new(x, y, x + w, y + h));
                            Some(IRect {
                                x0: r.x0.ceil() as i32,
                                y0: r.y0.ceil() as i32,
                                x1: r.x1.floor() as i32,
                                y1: r.y1.floor() as i32,
                            })
                        }
                        _ => None,
                    };
                    if full.is_some_and(|full| full.intersect(&area) == area) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// The logical transform each of `commands` draws under, as [`DisplayList::paint_raster`]
/// tracks it from `initial`: a transform command sets it, and so does closing a mask.
/// Tests draw a reference with every opacity group over the whole visible area.
#[cfg(test)]
pub(super) static UNBOUNDED_GROUPS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn transforms(initial: Affine, commands: &[Paint]) -> Result<Vec<Affine>, String> {
    let mut logical = checked_paint_transform(initial)?;
    commands
        .iter()
        .map(|command| {
            match command {
                Paint::Transform(matrix) => logical = checked_paint_transform(*matrix)?,
                Paint::PopMask(mask) => logical = checked_paint_transform(mask.transform)?,
                _ => {}
            }
            Ok(logical)
        })
        .collect()
}

/// Paints that draw pixels, as opposed to opening or closing a clip or group.
fn draws(paint: &Paint) -> bool {
    matches!(
        paint,
        Paint::Rect { .. }
            | Paint::Border { .. }
            | Paint::Gradient { .. }
            | Paint::Image { .. }
            | Paint::Text { .. }
            | Paint::Vector { .. }
            | Paint::Shadow { .. }
            | Paint::RasterShadow { .. }
            | Paint::Area { .. }
            | Paint::Stroke { .. }
            | Paint::Canvas { .. }
    )
}

impl DisplayList {
    /// The kept pixels of an upright canvas whose box is `canvas` and content corner `origin`
    /// under `transform`, with the device pixel its box's corner lands on; `None` to draw it
    /// for this band alone.
    fn kept_canvas(
        &self,
        painter: &Painter,
        transform: Affine,
        drawing: &crate::scene::canvas::Shared,
        inks: &std::sync::Arc<crate::scene::canvas::Inks>,
        canvas: Rect,
        origin: [f64; 2],
    ) -> Option<(std::sync::Arc<super::kept_canvas::Kept>, [i32; 2])> {
        if drawing.0.awaits_loads() {
            return None;
        }
        let [sx, sy, tx, ty] = upright(transform)?;
        // On whole pixels: a scroll moves it without drawing it again. The content's offset
        // in its box is snapped to 1/256 pixel, so a box that moves keeps the same map.
        let snap = |v: f64| (v * 256.0).round() / 256.0;
        let map = Affine::new([
            sx,
            0.0,
            0.0,
            sy,
            snap(sx * (origin[0] - canvas.x0)),
            snap(sy * (origin[1] - canvas.y0)),
        ]);
        let extent = [snap(sx * canvas.width()), snap(sy * canvas.height())];
        let at = [
            (sx * canvas.x0 + tx).round() as i32,
            (sy * canvas.y0 + ty).round() as i32,
        ];
        let frame = i64::from(self.width) * i64::from(self.height);
        let kept = super::kept_canvas::Kept::of(
            &drawing.0,
            inks,
            map,
            extent,
            frame,
            painter.makes_copies(),
        )?;
        Some((kept, at))
    }
}

fn device_rect(r: Rect) -> IRect {
    IRect::covering(r.x0, r.y0, r.x1, r.y1)
}

fn rounded(bounds: [f32; 4], radius: f32, corners: Option<[[f32; 2]; 4]>) -> RoundedBox {
    ClipSnapshot {
        bounds,
        radius,
        radii: corners,
        transform: None,
    }
    .rounded_box()
}

/// `[sx, sy, tx, ty]` of a transform that keeps boxes upright and unflipped.
fn upright(t: Affine) -> Option<[f64; 4]> {
    let [a, b, c, d, e, f] = t.as_coeffs();
    (b == 0.0 && c == 0.0 && a > 0.0 && d > 0.0).then_some([a, d, e, f])
}

/// `b` in device pixels, when `t` keeps it an upright box.
fn device_box(t: Affine, b: &RoundedBox) -> Option<RRectCov> {
    let [a, d, e, f] = upright(t)?;
    let [x, y, w, h] = b.bounds;
    Some(RRectCov::new(
        RectCov::new(
            (a * x + e) as f32,
            (d * y + f) as f32,
            (a * (x + w) + e) as f32,
            (d * (y + h) + f) as f32,
        ),
        b.radii.map(|[rx, ry]| [(rx * a) as f32, (ry * d) as f32]),
    ))
}

/// A box as coverage: in closed form while upright, else filled.
enum Area {
    Box(RRectCov),
    Mask(Mask),
}

impl Coverage for Area {
    fn bounds(&self) -> IRect {
        match self {
            Self::Box(b) => b.bounds(),
            Self::Mask(m) => m.bounds(),
        }
    }
    fn row(&self, y: i32, x0: i32, x1: i32, out: &mut [u8]) -> Row {
        match self {
            Self::Box(b) => b.row(y, x0, x1, out),
            Self::Mask(m) => m.row(y, x0, x1, out),
        }
    }
    fn full_span(&self, y: i32) -> Option<(i32, i32)> {
        match self {
            Self::Box(b) => b.full_span(y),
            Self::Mask(_) => None,
        }
    }
}

fn area(t: Affine, b: &RoundedBox, limit: IRect) -> Option<Area> {
    if let Some(shape) = device_box(t, b) {
        return Some(Area::Box(shape));
    }
    fill(b.path().iter(), t, limit, 0).map(Area::Mask)
}

/// A clip nothing passes.
fn closed() -> ClipShape {
    ClipShape::Box(RRectCov::new(
        RectCov::new(0.0, 0.0, 0.0, 0.0),
        [[0.0; 2]; 4],
    ))
}

fn clip_box(t: Affine, b: &RoundedBox, limit: IRect) -> ClipShape {
    match area(t, b, limit) {
        Some(Area::Box(shape)) => ClipShape::Box(shape),
        Some(Area::Mask(mask)) => ClipShape::Mask(Arc::new(mask)),
        None => closed(),
    }
}

pub(super) fn clip_shape(shape: &ClipSnapshot, t: Affine, limit: IRect) -> ClipShape {
    if shape.transform.is_none() {
        return clip_box(t, &shape.rounded_box(), limit);
    }
    match fill(shape.path().iter(), t, limit, 0) {
        Some(mask) => ClipShape::Mask(Arc::new(mask)),
        None => closed(),
    }
}

/// `pixels` over `rect` (texels placed by `image`), inside `clip`.
fn draw_image(
    painter: &mut Painter,
    pixels: &Pixmap,
    rect: Rect,
    image: Affine,
    t: Affine,
    clip: Option<&RoundedBox>,
) {
    draw_image_with(painter, pixels, rect, image, t, clip, None);
}

/// [`draw_image`], read through `copy` where it covers the image at device pixels.
fn draw_image_with(
    painter: &mut Painter,
    pixels: &Pixmap,
    rect: Rect,
    image: Affine,
    t: Affine,
    clip: Option<&RoundedBox>,
    copy: Option<&Resampled>,
) {
    let Some(shader) = ImageShader::new(pixels, t * image) else {
        return;
    };
    let placed = RoundedBox::normalized(
        [rect.x0, rect.y0, rect.width(), rect.height()],
        [[0.0; 2]; 4],
    );
    if let Some(clip) = clip {
        painter.clips.push(clip_box(t, clip, painter.visible()));
    }
    if let Some(area) = area(t, &placed, painter.visible()) {
        // Rows are filtered across only the columns drawn: a cover-fit photo's box can be
        // several screens wide. A copy fills its rows whole, so it takes the copy's columns.
        let columns = area.bounds().intersect(&match copy {
            Some(copy) => copy.rect(),
            None => painter.visible(),
        });
        let shader = shader.over_columns(columns.x0, columns.x1);
        match copy {
            Some(copy) => painter.draw(
                &area,
                Source::Shade(&CopyShader {
                    copy,
                    image: shader,
                }),
            ),
            None => painter.draw(&area, Source::Shade(&shader)),
        }
    }
    if clip.is_some() {
        painter.clips.pop();
    }
}

struct Text<'a> {
    color: [u8; 4],
    font: &'a parley::FontData,
    size: f32,
    coords: &'a [i16],
    skew: f64,
    embolden: bool,
    glyphs: &'a [crate::text::Glyph],
    ink: Option<[f32; 4]>,
    gradient: Option<&'a crate::scene::gradient::GradientBrush>,
}

fn draw_text(painter: &mut Painter, transform: Affine, text: Text) {
    let Text {
        color,
        font,
        size,
        coords,
        skew,
        embolden,
        glyphs,
        ink,
        gradient,
    } = text;
    // `bg-clip-text`: the glyphs are a coverage mask the gradient is drawn through.
    let clipped = gradient.zip(clip_text_box(ink, glyphs, size, skew));
    let external = crate::text::outlines::external(font);
    let even = upright(transform).filter(|[a, d, ..]| (a - d).abs() < 1e-4 * a.max(*d));
    let visible = painter.visible();
    let mask: Option<Mask> = match even {
        Some([a, _, e, f]) if !external => {
            let reach = if embolden { embolden_reach(size) } else { 0.0 };
            let run = glyph::Run {
                font,
                size: size * a as f32,
                coords,
                skew,
                embolden: reach * a as f32,
                foreground: color,
            };
            let placed = run.glyphs(glyphs.iter().map(|g| {
                (
                    g.id,
                    (a * f64::from(g.x) + e) as f32,
                    (a * f64::from(g.y) + f) as f32,
                )
            }));
            if clipped.is_none() {
                let color = premultiply(color);
                for p in &placed {
                    match &p.ink {
                        glyph::Ink::Mask(mask) => {
                            painter.draw(&mask.moved(p.dx, p.dy), Source::Solid(color))
                        }
                        glyph::Ink::Image(image) => {
                            let rect = moved(image.rect, p.dx, p.dy);
                            let shader = SurfaceShader {
                                px: &image.px,
                                rect,
                                alpha: 255,
                            };
                            painter.draw(&RectCov::from(rect), Source::Shade(&shader));
                        }
                    }
                }
                return;
            }
            let reach = placed
                .iter()
                .fold(IRect::EMPTY, |r, p| r.union(&ink_rect(p)));
            Some(union_masks(&placed, reach.intersect(&visible)))
        }
        _ => {
            let path = if external {
                crate::text::outlines::run_path(font, size, coords, skew, glyphs)
            } else {
                glyph::run_path(
                    font,
                    size,
                    coords,
                    skew,
                    glyphs.iter().map(|g| (g.id, g.x, g.y)),
                )
            };
            path.and_then(|path| fill(path.iter(), transform, visible, 0))
        }
    };
    let Some(mask) = mask else {
        return;
    };
    match clipped {
        None => painter.draw(&mask, Source::Solid(premultiply(color))),
        Some((brush, [x, y, w, h])) => {
            let Some(shader) = GradientShader::new(&brush.gradient, transform * brush.transform)
            else {
                return;
            };
            let text_box = rounded([x, y, w, h], 0.0, None);
            painter.clips.push(clip_box(transform, &text_box, visible));
            painter.draw(&mask, Source::Shade(&shader));
            painter.clips.pop();
        }
    }
}

fn moved(r: IRect, dx: i32, dy: i32) -> IRect {
    IRect::new(r.x0 + dx, r.y0 + dy, r.x1 + dx, r.y1 + dy)
}

/// The device pixels a placed glyph's ink covers.
fn ink_rect(p: &glyph::Placed) -> IRect {
    match &p.ink {
        glyph::Ink::Mask(m) => m.moved(p.dx, p.dy).bounds(),
        glyph::Ink::Image(i) => moved(i.rect, p.dx, p.dy),
    }
}

/// Glyph coverage summed into one mask over `region`; a colour glyph covers by its alpha.
fn union_masks(placed: &[glyph::Placed], region: IRect) -> Mask {
    let mut out = Mask {
        x: region.x0,
        y: region.y0,
        w: region.width(),
        h: region.height(),
        data: vec![0; region.area()],
    };
    for p in placed {
        let r = ink_rect(p);
        let w = r.width();
        let area = r.intersect(&region);
        for y in area.y0..area.y1 {
            for x in area.x0..area.x1 {
                let i = (y - r.y0) as usize * w + (x - r.x0) as usize;
                let c = match &p.ink {
                    glyph::Ink::Mask(m) => m.data[i],
                    glyph::Ink::Image(image) => image.px[i][3],
                };
                let o = &mut out.data[(y - region.y0) as usize * out.w + (x - region.x0) as usize];
                *o = o.saturating_add(c);
            }
        }
    }
    out
}

/// An opacity group around one solid-colour paint becomes that paint at the product alpha:
/// one shape blends once either way, and the group's layer buffer and composite go.
pub(super) fn fold_opacity(commands: &mut Vec<Paint>) {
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
