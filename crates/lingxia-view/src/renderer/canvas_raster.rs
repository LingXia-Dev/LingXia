//! `<canvas>` drawings on the CPU: their blend modes, filter layers and clip paths need a
//! rasterizer with layers, so they draw through `vello_cpu`, as SVG images do, and the page
//! raster places the pixels.
use crate::pixmap::Pixmap;
use crate::scene::canvas::{Drawing, Inks};
use crate::scene::image::Bitmap;
use kurbo::{Affine, Rect, Shape};
use std::collections::HashMap;
use vello_cpu::{RenderContext, Resources};

/// A canvas drawing alone, `size` points at `scale` pixels a point, on a clear background:
/// what `toImage` writes and what flattening keeps.
pub(crate) fn rasterize_canvas(
    drawing: &Drawing,
    inks: &Inks,
    images: &HashMap<String, Bitmap>,
    size: [f64; 2],
    scale: f64,
) -> Result<Pixmap, String> {
    let pixels = |points: f64| (points * scale).ceil();
    let (w, h) = (pixels(size[0]), pixels(size[1]));
    let limit = f64::from(crate::viewport::MAX_SIDE);
    if !(w >= 1.0 && h >= 1.0 && w <= limit && h <= limit) {
        return Err(format!(
            "VIEW_CANVAS: a picture is 1 to {limit} pixels a side, not {w}x{h}"
        ));
    }
    let (w, h) = (w as u16, h as u16);
    let area = Rect::new(0.0, 0.0, f64::from(w), f64::from(h));
    Ok(region(
        drawing,
        inks,
        images,
        Affine::scale(scale),
        &area.to_path(0.1),
        [w, h],
    ))
}

/// The part of a page's canvas that falls in a `size` pixel region: `base` maps the content
/// box's origin into the region and `clip`, in region pixels, is the canvas's box.
pub(crate) fn region(
    drawing: &Drawing,
    inks: &Inks,
    images: &HashMap<String, Bitmap>,
    base: Affine,
    clip: &kurbo::BezPath,
    [w, h]: [u16; 2],
) -> Pixmap {
    let mut context = RenderContext::new(w, h);
    let area = Rect::new(0.0, 0.0, f64::from(w), f64::from(h));
    context.push_clip_layer(clip);
    let image = |src: &str, sampler| bitmap_paint(images.get(src)?, sampler);
    crate::renderer::paint_common::paint_canvas!(
        &mut context,
        drawing,
        inks,
        base,
        area,
        image,
        bitmap_paint,
        None
    );
    context.pop_layer();
    context.flush();
    let mut output = Pixmap::new(w, h);
    context.render(&mut output, &mut Resources::new());
    output
}

/// A bitmap as the CPU rasterizer's image paint, its decoded size and its source's own size.
fn bitmap_paint(
    bitmap: &crate::scene::image::Bitmap,
    sampler: peniko::ImageSampler,
) -> Option<(vello_cpu::Image, [f64; 2], [f64; 2])> {
    let pixels = bitmap.pixels();
    let paint = vello_cpu::Image {
        image: vello_cpu::ImageSource::Pixmap(pixels.clone()),
        sampler,
    };
    let decoded = [f64::from(pixels.width()), f64::from(pixels.height())];
    Some((paint, decoded, bitmap.source_size()))
}
