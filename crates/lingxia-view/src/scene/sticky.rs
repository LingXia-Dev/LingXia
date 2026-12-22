//! `position: sticky` inside a scroll: composition, not layout, offsets the box,
//! so scrolling never reruns layout or the View.

/// A sticky box's scroll, insets (top, right, bottom, left) and containing block.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sticky {
    /// The nearest ancestor scrolling along x, and along y: a header in a sideways table
    /// sticks to the page's vertical scroll, not the table's. With none on an axis the box
    /// stays in its static place there, as in CSS.
    pub scroll: [Option<usize>; 2],
    pub insets: [Option<f32>; 4],
    /// The parent's content box in unscrolled coordinates.
    pub container: Option<[f32; 4]>,
    /// Per axis (x, y), whether the parent bounds it: not along an axis the parent scrolls,
    /// whose content bounds nothing.
    pub contained: [bool; 2],
}

/// How far to move along one axis so `[start, size]` keeps `before`/`after`
/// from the viewport edges without leaving `[low, high]`.
fn axis(
    [start, size]: [f32; 2],
    [view_start, view_size]: [f32; 2],
    before: Option<f32>,
    after: Option<f32>,
    container: Option<[f32; 2]>,
) -> f32 {
    let mut shift = 0.0f32;
    if let Some(inset) = before {
        shift = shift.max(view_start + inset - start);
    }
    if let Some(inset) = after {
        let end = start + size;
        let limit = view_start + view_size - inset;
        if end > limit && shift == 0.0 {
            shift = limit - end;
        }
    }
    match container {
        // Stick only while some of the containing block is still in view.
        Some([low, high]) => shift
            .min((high - start - size).max(0.0))
            .max((low - start).min(0.0)),
        None => shift,
    }
}

impl Sticky {
    /// The offset for a box at `natural` (already scrolled with its ancestors), against each
    /// axis's scroll viewport; an axis without one does not move.
    pub fn shift(
        &self,
        natural: [f32; 4],
        [x_view, y_view]: [Option<[f32; 4]>; 2],
        container: Option<[f32; 4]>,
    ) -> [f32; 2] {
        let [top, right, bottom, left] = self.insets;
        let [x_bound, y_bound] = self.contained;
        [
            x_view.map_or(0.0, |view| {
                axis(
                    [natural[0], natural[2]],
                    [view[0], view[2]],
                    left,
                    right,
                    container.filter(|_| x_bound).map(|c| [c[0], c[0] + c[2]]),
                )
            }),
            y_view.map_or(0.0, |view| {
                axis(
                    [natural[1], natural[3]],
                    [view[1], view[3]],
                    top,
                    bottom,
                    container.filter(|_| y_bound).map(|c| [c[1], c[1] + c[3]]),
                )
            }),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sticks_to_the_viewport_until_its_container_leaves() {
        let sticky = Sticky {
            scroll: [Some(0), Some(0)],
            insets: [Some(0.0), None, None, None],
            container: None,
            contained: [true, true],
        };
        let viewport = [Some([0.0, 100.0, 300.0, 400.0]); 2];
        assert_eq!(
            sticky.shift([0.0, 150.0, 300.0, 40.0], viewport, None),
            [0.0, 0.0]
        );
        assert_eq!(
            sticky.shift([0.0, 60.0, 300.0, 40.0], viewport, None),
            [0.0, 40.0]
        );
        // The container ends 20px below the header's top: it may move 20px only.
        assert_eq!(
            sticky.shift(
                [0.0, 60.0, 300.0, 40.0],
                viewport,
                Some([0.0, 0.0, 300.0, 120.0])
            ),
            [0.0, 20.0]
        );
        let bottom = Sticky {
            insets: [None, None, Some(10.0), None],
            ..sticky
        };
        assert_eq!(
            bottom.shift([0.0, 480.0, 300.0, 40.0], viewport, None),
            [0.0, -30.0]
        );
        // Nothing scrolls vertically: even a bottom inset past the edge leaves it in place.
        assert_eq!(
            bottom.shift([0.0, 480.0, 300.0, 40.0], [viewport[0], None], None),
            [0.0, 0.0]
        );
    }
}
