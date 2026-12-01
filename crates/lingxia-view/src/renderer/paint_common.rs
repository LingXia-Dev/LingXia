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
