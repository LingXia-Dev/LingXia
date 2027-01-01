//! Shared GPU renderer core for desktop terminals (Windows and macOS).
//!
//! Owns everything platform-independent about drawing a terminal grid:
//! - procedural box-drawing, block-element, and powerline sprites (`sprites`)
//! - CPU-side shelf-packed glyph atlas (`atlas`)
//! - `FrameCell` -> instanced `Quad` + `DrawBatch` builder and Kitty image layout (`scene`)
//! - `wgpu` + WGSL instanced quad pipeline, surface presentation, and offscreen capture (`pipeline`)
//!
//! Platform hosts stay thin: each supplies a [`FontRasterizer`] (DirectWrite on
//! Windows, CoreText on macOS) and binds its native composition layer
//! (`IDCompositionVisual` or `CAMetalLayer`) to [`GpuSurface`].

pub mod atlas;
pub mod host;
pub mod pipeline;
pub mod scene;
pub mod sprites;

pub use atlas::{ATLAS_SIDE, AtlasSprite, GlyphAtlas, SPRITE_STYLE, sprite_atlas_key};
pub use pipeline::{GpuContext, GpuSurface, TerminalPipeline};
pub use scene::{
    DrawBatch, GridPoint, ImageDraw, LinkUnderline, PaneBuilder, PaneChrome, PaneView, Quad, Rect,
    SearchHighlight, Selection, TextureId, blend_rgb, clip_image,
    decode_png_premultiplied_bgra_srgb, image_draws, image_id_at, solid_quad, srgb_to_linear,
    srgb_to_linear_alpha,
};

/// Style variants a cell can ask for, as an index into the host's face table.
pub const REGULAR: usize = 0;
pub const BOLD: usize = 1;
pub const ITALIC: usize = 2;
pub const BOLD_ITALIC: usize = 3;

/// One shaped glyph and the cell column it belongs to, counted from the run's first cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapedGlyph {
    pub index: u16,
    pub cell: u16,
    /// Face slot this glyph index belongs to (`0..4` for regular/bold/italic/bold-italic,
    /// `4+` for platform fallback faces).
    pub slot: usize,
}

/// A rasterized glyph or sprite bitmap ready for atlas upload: premultiplied BGRA8.
///
/// Coverage glyphs fill only the alpha channel and take the run's color at draw time;
/// colored glyphs (e.g. emoji) carry premultiplied linear-sRGB color and are drawn as-is.
#[derive(Debug, Clone)]
pub struct RasterizedGlyph {
    pub width: u32,
    pub height: u32,
    /// Offset from the pen position to the sprite's top-left, in pixels.
    pub left: i32,
    pub top: i32,
    pub colored: bool,
    pub pixels: Vec<u8>,
}

/// Cell metrics the terminal grid is laid out on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontMetrics {
    pub cell_width: f32,
    pub line_height: f32,
    pub baseline: f32,
    pub underline_offset: f32,
    pub underline_thickness: f32,
    pub strike_offset: f32,
}

/// Platform font shaping and glyph rasterization contract (DirectWrite / CoreText).
pub trait FontRasterizer {
    fn metrics(&self) -> FontMetrics;
    fn shape(&mut self, run: &str, cell_of: &[u16], columns: u16, style: usize) -> &[ShapedGlyph];
    fn rasterize(&mut self, glyph_index: u16, slot: usize) -> Option<RasterizedGlyph>;
}
