//! The CPU rasterizer: draws a display list straight into premultiplied RGBA8, a row at a
//! time, with boxes, rounded corners, shadows and glyphs in closed form or cached. Frames it
//! cannot draw (colour glyphs, two-point radial gradients) go to vello.
mod backend;
mod blur;
mod canvas;
mod clip;
mod coverage;
mod fill;
mod glyph;
mod paint;
mod painter;
mod shader;
mod shadow;

pub(crate) use painter::Buffers;

use crate::scene::display::DisplayList;
use crate::scene::node::Frame;
use std::sync::atomic::{AtomicBool, Ordering};
use vello_cpu::kurbo::Affine;

/// The page background under every opaque frame.
const BACKGROUND: canvas::Px = [246, 247, 251, 255];

static ENABLED: AtomicBool = AtomicBool::new(true);

/// Draws CPU frames with vello instead, to compare the two.
pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

/// Memory pressure: drops the cached glyphs.
pub fn release() {
    glyph::release();
}

impl DisplayList {
    /// Whether [`Self::raster`] draws this frame.
    pub(crate) fn raster_draws(&self) -> bool {
        ENABLED.load(Ordering::Relaxed) && self.raster_supports(&self.commands)
    }

    /// The frame, drawn by the raster into `scratch`'s pixels.
    pub(crate) fn raster(
        mut self,
        scratch: &mut crate::renderer::cpu::Scratch,
    ) -> Result<Frame, String> {
        if self.requires_composition() {
            let plan = self.composition_plan()?;
            let mut backend = backend::RasterBackend::new(&self, &mut scratch.raster);
            let mut pixels = plan.render(&mut backend)?;
            pixels.recompute_may_have_transparency();
            return Ok(Frame {
                pixels,
                nodes: self.nodes,
            });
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
}

