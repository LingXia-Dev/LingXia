//! Nested clips: their bounding box cuts every draw, their shapes only the rows they reach.
use super::canvas::{IRect, div255};
use super::coverage::{Coverage, Mask, RRectCov, Row};
use std::cell::RefCell;
use std::sync::Arc;

pub(crate) enum ClipShape {
    /// An axis-aligned box, with rounded corners or without.
    Box(RRectCov),
    /// Any other shape, rasterized.
    Mask(Arc<Mask>),
}

impl ClipShape {
    fn bounds(&self) -> IRect {
        match self {
            Self::Box(shape) => shape.bounds(),
            Self::Mask(mask) => mask.bounds(),
        }
    }

    fn row(&self, y: i32, x0: i32, x1: i32, out: &mut [u8]) -> Row {
        match self {
            Self::Box(shape) => shape.row(y, x0, x1, out),
            Self::Mask(mask) => mask.row(y, x0, x1, out),
        }
    }

    fn full_span(&self, y: i32) -> Option<(i32, i32)> {
        match self {
            Self::Box(shape) => shape.full_span(y),
            Self::Mask(mask) => mask.full_span(y),
        }
    }
}

struct Entry {
    shape: ClipShape,
    /// The clip box before this entry.
    saved: IRect,
}

pub(crate) struct ClipStack {
    entries: Vec<Entry>,
    /// Every draw stays inside this box.
    pub rect: IRect,
    scratch: RefCell<Vec<u8>>,
}

impl ClipStack {
    pub fn new(frame: IRect) -> Self {
        Self {
            entries: Vec::new(),
            rect: frame,
            scratch: Default::default(),
        }
    }

    pub fn push(&mut self, shape: ClipShape) {
        let saved = self.rect;
        self.rect = self.rect.intersect(&shape.bounds());
        self.entries.push(Entry { shape, saved });
    }

    pub fn pop(&mut self) {
        if let Some(entry) = self.entries.pop() {
            self.rect = entry.saved;
        }
    }

    /// Columns of row `y` that every clip covers fully, when they are known.
    pub fn full_span(&self, y: i32) -> Option<(i32, i32)> {
        let mut span = (i32::MIN, i32::MAX);
        for entry in &self.entries {
            let (l, r) = entry.shape.full_span(y)?;
            span = (span.0.max(l), span.1.min(r));
        }
        (span.0 < span.1).then_some(span)
    }

    /// Clip coverage of `x0..x1` on row `y`, inside [`Self::rect`].
    pub fn row(&self, y: i32, x0: i32, x1: i32, out: &mut [u8]) -> Row {
        let mut result = Row::Full;
        let mut scratch = self.scratch.borrow_mut();
        for entry in &self.entries {
            let buffer: &mut [u8] = if result == Row::Full {
                &mut *out
            } else {
                scratch.clear();
                scratch.resize(out.len(), 0);
                &mut scratch[..]
            };
            match entry.shape.row(y, x0, x1, buffer) {
                Row::Empty => return Row::Empty,
                Row::Full => {}
                Row::Partial if result == Row::Full => result = Row::Partial,
                Row::Partial => {
                    for (o, s) in out.iter_mut().zip(scratch.iter()) {
                        *o = div255(u32::from(*o) * u32::from(*s)) as u8;
                    }
                }
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::raster::coverage::RectCov;

    #[test]
    fn nested_clips_intersect_their_boxes_and_multiply_their_edges() {
        let mut clips = ClipStack::new(IRect::new(0, 0, 10, 10));
        clips.push(ClipShape::Box(RRectCov::new(
            RectCov::new(0.5, 0.0, 10.0, 10.0),
            [[0.0; 2]; 4],
        )));
        clips.push(ClipShape::Box(RRectCov::new(
            RectCov::new(0.0, 0.0, 2.5, 10.0),
            [[0.0; 2]; 4],
        )));
        assert_eq!(clips.rect, IRect::new(0, 0, 3, 10));
        let mut out = [0u8; 3];
        assert_eq!(clips.row(0, 0, 3, &mut out), Row::Partial);
        assert_eq!(out, [128, 255, 128]);
        clips.pop();
        assert_eq!(clips.rect, IRect::new(0, 0, 10, 10));
        clips.pop();
        assert_eq!(clips.row(0, 2, 5, &mut out), Row::Full);
    }
}
