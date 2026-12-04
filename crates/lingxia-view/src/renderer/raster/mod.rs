//! The CPU renderer: draws a display list straight into premultiplied RGBA8, a row at a time,
//! with boxes, rounded corners and shadows in closed form, and glyphs cached as masks or, for
//! colour glyphs, as images.
mod backend;
mod blur;
mod canvas;
mod clip;
mod color_glyph;
mod coverage;
mod fill;
mod glyph;
mod paint;
mod painter;
mod shader;
mod shadow;

pub(crate) use painter::Buffers;

use crate::pixmap::Pixmap;
use crate::renderer::cpu::Scratch;
use crate::scene::display::DisplayList;
use crate::scene::node::Frame;
use canvas::IRect;
use kurbo::Affine;

/// The page background under every opaque frame.
const BACKGROUND: canvas::Px = [246, 247, 251, 255];

/// Memory pressure: drops the cached glyphs.
pub fn release() {
    glyph::release();
}

impl DisplayList {
    pub fn rasterize(self) -> Result<Frame, String> {
        self.rasterize_with(&mut Scratch::default())
    }

    /// Like [`Self::rasterize`], reusing what the page's previous frame left in `scratch`.
    pub fn rasterize_with(mut self, scratch: &mut Scratch) -> Result<Frame, String> {
        if self.requires_composition() {
            return self.composited(&mut scratch.raster);
        }
        let mut pixels = scratch.pixmap(self.width, self.height);
        let (width, height) = (self.width, self.height);
        let commands = std::mem::take(&mut self.commands);
        let px = backend::pixels(&mut pixels);
        px.fill(if self.see_through { [0; 4] } else { BACKGROUND });
        let mut painter = painter::Painter::new(px, width, height, &mut scratch.raster);
        self.paint_raster(&mut painter, Affine::IDENTITY, commands)?;
        painter.finish();
        let cleared = painter.cleared;
        drop(painter);
        pixels.set_may_have_transparency(self.see_through || cleared);
        Ok(Frame {
            pixels,
            nodes: self.nodes,
        })
    }

    /// The frame drawn group by group through the shared composition plan, as frames with
    /// backdrops are; for any frame, to hold the two paths to each other.
    pub fn rasterize_composited(self) -> Result<Frame, String> {
        self.composited(&mut Buffers::default())
    }

    fn composited(self, buffers: &mut Buffers) -> Result<Frame, String> {
        let plan = self.composition_plan()?;
        let mut backend = backend::RasterBackend::new(&self, buffers);
        let mut pixels = plan.render(&mut backend)?;
        pixels.recompute_may_have_transparency();
        Ok(Frame {
            pixels,
            nodes: self.nodes,
        })
    }
}

/// A box shadow with its own corner radii, `color` (unpremultiplied) blurred and outside its
/// owner, drawn under `transform` into a `width × height` mask.
pub(crate) fn corner_shadow(
    geometry: &crate::scene::shadow::CornerShadowGeometry,
    transform: Affine,
    width: u16,
    height: u16,
    color: [u8; 4],
) -> Pixmap {
    let mut pixels = Pixmap::new(width, height);
    let frame = IRect::frame(width, height);
    let (w, h) = (usize::from(width), usize::from(height));
    let px = backend::pixels(&mut pixels);
    let color = canvas::premultiply(color);
    if let Some(shape) = fill::fill(geometry.shape.path().iter(), transform, frame, 0) {
        for row in 0..shape.h {
            let start = (shape.y as usize + row) * w + shape.x as usize;
            for (p, c) in px[start..start + shape.w]
                .iter_mut()
                .zip(&shape.data[row * shape.w..(row + 1) * shape.w])
            {
                *p = canvas::scale(color, *c);
            }
        }
    }
    let sigma = geometry.sigma * transform.determinant().abs().sqrt() as f32;
    if sigma > 0.0 {
        blur::blur(px, w, h, sigma, &mut Vec::new());
    }
    let keep = fill::fill(geometry.knockout().iter(), transform, frame, 0).unwrap_or_default();
    let mut row = vec![0u8; w];
    for (y, line) in px.chunks_exact_mut(w).enumerate() {
        use coverage::Coverage;
        match keep.row(y as i32, 0, width.into(), &mut row) {
            coverage::Row::Empty => line.fill([0; 4]),
            coverage::Row::Full => {}
            coverage::Row::Partial => {
                for (p, c) in line.iter_mut().zip(&row) {
                    *p = canvas::scale(*p, *c);
                }
            }
        }
    }
    pixels
}

#[cfg(test)]
mod tests;
