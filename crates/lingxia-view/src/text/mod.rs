//! Text shaping caches, system text scaling and editor buffers.
/// Parley brush: the 1-based run a glyph belongs to, or 0 outside rich text.
pub type RunBrush = u16;

/// A shaped glyph: the face's glyph `id`, its origin in the run's space.
#[derive(Copy, Clone, Default, Debug, PartialEq)]
pub struct Glyph {
    pub id: u32,
    pub x: f32,
    pub y: f32,
}

#[cfg(feature = "gpu")]
impl From<Glyph> for glifo::Glyph {
    fn from(g: Glyph) -> Self {
        Self {
            id: g.id,
            x: g.x,
            y: g.y,
        }
    }
}

pub(crate) mod autospace;
pub(crate) mod breaks;
pub(crate) mod cache;
pub mod caret;
pub(crate) mod editing;
pub mod fonts;
pub mod input;
pub(crate) mod lines;
pub(crate) mod marks;
pub mod outlines;
pub(crate) mod runs;
pub(crate) mod scale;
pub(crate) mod shape;
pub(crate) mod style;
#[cfg(test)]
mod tests;
pub(crate) mod theme_fonts;
pub(crate) mod words;
