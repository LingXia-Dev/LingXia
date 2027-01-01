//! CPU-side shelf-packed glyph and sprite atlas.
//!
//! Kept in BGRA8 premultiplied memory and uploaded by dirty horizontal row
//! strips (`take_dirty_rows`) so adding a handful of glyphs never re-uploads
//! the entire 16 MiB texture. If the atlas fills mid-frame, `overflowed` is
//! recorded without wiping sprites already referenced by the in-flight frame,
//! and `prepare_frame()` resets cleanly at the next frame boundary.

use std::collections::HashMap;
use std::ops::Range;

use super::RasterizedGlyph;

/// Atlas texture side in texels (2048x2048 holds Retina 2x/3x CJK + Nerd Font sets).
pub const ATLAS_SIDE: u32 = 2048;

/// Texel rows a new atlas holds. A full atlas is 16 MB twice over (here and on the GPU) for
/// every terminal, and most show a few hundred glyphs.
const INITIAL_ROWS: u32 = 256;

/// Atlas style namespace reserved for procedurally drawn sprites, chosen past
/// the four font face slots (`0..4`) so sprite keys never collide with glyphs.
pub const SPRITE_STYLE: usize = 4;

/// Packs a Unicode codepoint (`0..=0x10FFFF`) and cell column span (`1..=8`)
/// into a single `u32` atlas key.
pub fn sprite_atlas_key(scalar: u32, columns: u8) -> u32 {
    (scalar & 0x1F_FFFF) | (u32::from(columns.max(1)) << 21)
}

/// Where a rasterized glyph or sprite landed in the atlas, and how to place it
/// relative to the pen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtlasSprite {
    /// Carries its own premultiplied sRGB color (e.g. emoji) and must not be tinted.
    pub colored: bool,
    pub uv: [f32; 4],
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

pub struct GlyphAtlas {
    pixels: Vec<u8>,
    dirty_rows: Option<(u32, u32)>,
    overflowed: bool,
    shelf_x: u32,
    shelf_y: u32,
    shelf_height: u32,
    sprites: HashMap<(u32, usize), Option<AtlasSprite>>,
    solid_uv: [f32; 4],
}

impl Default for GlyphAtlas {
    fn default() -> Self {
        Self::new()
    }
}

impl GlyphAtlas {
    pub fn new() -> Self {
        let mut atlas = Self {
            pixels: vec![0; (ATLAS_SIDE * INITIAL_ROWS * 4) as usize],
            dirty_rows: Some((0, INITIAL_ROWS)),
            overflowed: false,
            shelf_x: 0,
            shelf_y: 0,
            shelf_height: 0,
            sprites: HashMap::new(),
            solid_uv: [0.0; 4],
        };
        atlas.reserve_solid();
        atlas
    }

    /// UV of the reserved opaque white texel, so solid rectangles share the
    /// branchless glyph shader.
    pub fn solid_uv(&self) -> [f32; 4] {
        self.solid_uv
    }

    /// Texel rows the atlas holds now, at most [`ATLAS_SIDE`]. UVs stay relative to
    /// `ATLAS_SIDE`, so quads built before it grows remain right.
    pub fn rows(&self) -> u32 {
        (self.pixels.len() / (ATLAS_SIDE * 4) as usize) as u32
    }

    /// Premultiplied BGRA8 texel buffer (`ATLAS_SIDE * rows() * 4` bytes).
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Contiguous BGRA8 byte slice covering `rows` (`rows.start..rows.end`).
    pub fn row_slice(&self, rows: Range<u32>) -> &[u8] {
        let start = (rows.start * ATLAS_SIDE * 4) as usize;
        let end = (rows.end * ATLAS_SIDE * 4) as usize;
        &self.pixels[start..end]
    }

    /// Returns the dirty vertical row span `[start..end)` modified since the
    /// last GPU upload, clearing the dirty state.
    pub fn take_dirty_rows(&mut self) -> Option<Range<u32>> {
        self.dirty_rows
            .take()
            .filter(|(start, end)| end > start)
            .map(|(start, end)| start..end)
    }

    /// Called at the start of a frame before building quads. If the previous
    /// frame overflowed the atlas, resets cleanly now (when no in-flight quads
    /// hold stale UVs) and returns `true`.
    pub fn prepare_frame(&mut self) -> bool {
        if self.overflowed {
            self.reset();
            true
        } else {
            false
        }
    }

    /// Drop every cached sprite — called when font metrics/family change or on
    /// frame-boundary overflow recovery.
    pub fn reset(&mut self) {
        self.pixels = vec![0; (ATLAS_SIDE * INITIAL_ROWS * 4) as usize];
        self.sprites.clear();
        self.shelf_x = 0;
        self.shelf_y = 0;
        self.shelf_height = 0;
        self.overflowed = false;
        self.dirty_rows = Some((0, INITIAL_ROWS));
        self.reserve_solid();
    }

    fn reserve_solid(&mut self) {
        self.upload_region(0, 0, 1, 1, &[0xff, 0xff, 0xff, 0xff]);
        let half = 0.5 / ATLAS_SIDE as f32;
        self.solid_uv = [half, half, half, half];
        self.shelf_x = 2;
        self.shelf_height = 2;
    }

    pub fn sprite(&self, glyph: u32, style: usize) -> Option<Option<AtlasSprite>> {
        self.sprites.get(&(glyph, style)).copied()
    }

    /// Place a rasterized glyph in the atlas. Never wipes existing entries
    /// mid-frame: if the atlas is full, marks `overflowed` for the next
    /// `prepare_frame()` and returns `None` without caching the failure.
    pub fn insert_sprite(
        &mut self,
        glyph: u32,
        style: usize,
        raster: Option<&RasterizedGlyph>,
    ) -> Option<AtlasSprite> {
        let Some(raster) = raster else {
            self.sprites.insert((glyph, style), None);
            return None;
        };
        if raster.width == 0
            || raster.height == 0
            || raster.width > ATLAS_SIDE
            || raster.height > ATLAS_SIDE
        {
            self.sprites.insert((glyph, style), None);
            return None;
        }
        let mut next_x = self.shelf_x;
        let mut next_y = self.shelf_y;
        let mut next_height = self.shelf_height;
        if next_x + raster.width > ATLAS_SIDE {
            next_x = 0;
            next_y += next_height;
            next_height = 0;
        }
        if next_y + raster.height > ATLAS_SIDE {
            self.overflowed = true;
            return None;
        }
        let bottom = next_y + raster.height;
        if bottom > self.rows() {
            let rows = bottom.next_power_of_two().min(ATLAS_SIDE);
            self.pixels.resize((ATLAS_SIDE * rows * 4) as usize, 0);
            // The larger texture starts out empty.
            self.dirty_rows = Some((0, rows));
        }
        self.shelf_x = next_x + raster.width + 1;
        self.shelf_y = next_y;
        self.shelf_height = next_height.max(raster.height + 1);
        self.upload_region(next_x, next_y, raster.width, raster.height, &raster.pixels);

        let side = ATLAS_SIDE as f32;
        let sprite = AtlasSprite {
            colored: raster.colored,
            uv: [
                next_x as f32 / side,
                next_y as f32 / side,
                (next_x + raster.width) as f32 / side,
                (next_y + raster.height) as f32 / side,
            ],
            left: raster.left as f32,
            top: raster.top as f32,
            width: raster.width as f32,
            height: raster.height as f32,
        };
        self.sprites.insert((glyph, style), Some(sprite));
        Some(sprite)
    }

    fn upload_region(&mut self, x: u32, y: u32, width: u32, height: u32, pixels: &[u8]) {
        let stride = width as usize * 4;
        for row in 0..height {
            let source = row as usize * stride;
            let target = (((y + row) * ATLAS_SIDE + x) * 4) as usize;
            self.pixels[target..target + stride].copy_from_slice(&pixels[source..source + stride]);
        }
        let end_y = (y + height).min(ATLAS_SIDE);
        self.dirty_rows = Some(match self.dirty_rows {
            Some((min_y, max_y)) => (min_y.min(y), max_y.max(end_y)),
            None => (y, end_y),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserves_opaque_solid_texel_at_origin() {
        let mut atlas = GlyphAtlas::new();
        assert_eq!(atlas.take_dirty_rows(), Some(0..INITIAL_ROWS));
        assert_eq!(atlas.take_dirty_rows(), None);
        assert_eq!(&atlas.pixels()[..4], &[0xff, 0xff, 0xff, 0xff]);
        let uv = atlas.solid_uv();
        assert_eq!(uv[0], uv[2]);
        assert_eq!(uv[1], uv[3]);
    }

    #[test]
    fn packs_sprites_and_tracks_minimal_dirty_row_strip() {
        let mut atlas = GlyphAtlas::new();
        let _ = atlas.take_dirty_rows();
        let raster = RasterizedGlyph {
            width: 8,
            height: 12,
            left: 1,
            top: -10,
            colored: false,
            pixels: vec![0xff; 8 * 12 * 4],
        };
        let sprite = atlas
            .insert_sprite(42, 0, Some(&raster))
            .expect("inserted sprite");
        assert_eq!(atlas.sprite(42, 0), Some(Some(sprite)));
        assert_eq!(atlas.sprite(42, 1), None);
        assert_eq!(atlas.take_dirty_rows(), Some(0..12));
    }

    #[test]
    fn grows_when_the_glyphs_need_it_and_keeps_those_it_has() {
        let mut atlas = GlyphAtlas::new();
        let raster = RasterizedGlyph {
            width: 1000,
            height: 200,
            left: 0,
            top: 0,
            colored: false,
            pixels: vec![0xaa; 1000 * 200 * 4],
        };
        let first = atlas.insert_sprite(1, 0, Some(&raster)).expect("fits");
        assert_eq!(atlas.rows(), INITIAL_ROWS);
        let _ = atlas.take_dirty_rows();
        for glyph in 2..=3 {
            atlas.insert_sprite(glyph, 0, Some(&raster)).expect("fits");
        }
        assert_eq!(atlas.rows(), 512);
        assert_eq!(atlas.take_dirty_rows(), Some(0..512));
        assert_eq!(atlas.sprite(1, 0), Some(Some(first)));
        assert_eq!(atlas.pixels()[(2 * 4) + 3], 0xaa);
        atlas.reset();
        assert_eq!(atlas.rows(), INITIAL_ROWS);
    }

    #[test]
    fn overflow_defers_reset_until_prepare_frame() {
        let mut atlas = GlyphAtlas::new();
        let first = RasterizedGlyph {
            width: 16,
            height: 16,
            left: 0,
            top: 0,
            colored: false,
            pixels: vec![0xaa; 16 * 16 * 4],
        };
        let keep = atlas.insert_sprite(1, 0, Some(&first)).expect("fits");
        // Force shelf near bottom so next tall glyph overflows.
        atlas.shelf_y = ATLAS_SIDE - 8;
        assert!(atlas.insert_sprite(2, 0, Some(&first)).is_none());
        // Earlier sprite in the same frame MUST still be intact!
        assert_eq!(atlas.sprite(1, 0), Some(Some(keep)));
        assert_eq!(atlas.pixels()[(2 * 4) + 3], 0xaa);
        // Next frame boundary resets cleanly.
        assert!(atlas.prepare_frame());
        assert_eq!(atlas.sprite(1, 0), None);
        assert!(!atlas.prepare_frame());
    }
}
