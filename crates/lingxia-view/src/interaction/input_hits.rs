//! Editor hit testing against presented, shaped geometry.
use crate::scene::display::*;
use crate::scene::node::*;
use crate::scene::retained::*;
use std::sync::Arc;

/// Interactive geometry from a successfully built frame; shares its shaped layout.
pub(crate) struct InputHitMap {
    pub(crate) retained: Arc<RetainedLayout>,
    pub(crate) nodes: Vec<(usize, NodeSnapshot)>,
}

impl InputHitMap {
    pub(crate) fn capture(display: &DisplayList) -> Self {
        Self {
            retained: Arc::clone(&display.retained),
            nodes: display
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, node)| node.input.as_ref().is_some_and(|input| input.enabled))
                .map(|(index, node)| (index, node.clone()))
                .collect(),
        }
    }

    /// Every editor sits and shapes as in `other`: a repaint (a press, a hover) left
    /// their geometry alone, so hit tests made against `other`'s frame still hold.
    pub(crate) fn same_geometry(&self, other: &Self) -> bool {
        let shaped = |map: &Self, index: usize| {
            map.retained
                .inputs
                .get(index)
                .and_then(Option::as_ref)
                .map(|shaped| {
                    (
                        shaped.padding,
                        shaped.text_offset_y,
                        shaped.content_size,
                        shaped.layout.width(),
                        shaped.layout.height(),
                    )
                })
        };
        self.nodes.len() == other.nodes.len()
            && self.nodes.iter().zip(&other.nodes).all(|((i, a), (j, b))| {
                i == j
                    && a.identity == b.identity
                    && a.bounds == b.bounds
                    && a.visible_bounds == b.visible_bounds
                    && a.radii == b.radii
                    && a.radius == b.radius
                    && a.clips == b.clips
                    && a.input
                        .as_ref()
                        .map(|input| (&input.value, input.scroll_offset))
                        == b.input
                            .as_ref()
                            .map(|input| (&input.value, input.scroll_offset))
                    && shaped(self, *i) == shaped(other, *j)
            })
    }

    /// Editor `identity`'s node and the layout it is drawn with.
    pub(crate) fn shaped(&self, identity: &str) -> Option<(&NodeSnapshot, &InputLayout)> {
        let (index, node) = self
            .nodes
            .iter()
            .find(|(_, node)| node.identity == identity)?;
        Some((node, self.retained.inputs.get(*index)?.as_ref()?))
    }

    pub(crate) fn hit(&self, identity: &str, point: [f32; 2], word: bool) -> Option<[u32; 2]> {
        self.hit_with_edge(identity, point, word, [0, 0])
    }

    pub(crate) fn drag_hit(
        &self,
        identity: &str,
        point: [f32; 2],
        edge: [i8; 2],
    ) -> Option<[u32; 2]> {
        self.hit_with_edge(identity, point, false, edge)
    }

    /// Whether `point` is on editor `identity`'s text, not beside or below it.
    pub(crate) fn on_text(&self, identity: &str, point: [f32; 2]) -> bool {
        let Some((node, shaped)) = self.shaped(identity) else {
            return false;
        };
        let Some(input) = node.input.as_ref().filter(|input| !input.value.is_empty()) else {
            return false;
        };
        let [x, y] = shaped.local(node, input, point);
        // The one line of a single-line editor is meant wherever in its box the finger lands.
        let line = shaped
            .layout
            .lines()
            .map(|line| *line.metrics())
            .find(|line| !input.ime.multiline || y < line.block_max_coord);
        line.is_some_and(|line| (line.offset..line.offset + line.advance).contains(&x))
    }

    fn hit_with_edge(
        &self,
        identity: &str,
        point: [f32; 2],
        word: bool,
        edge: [i8; 2],
    ) -> Option<[u32; 2]> {
        use parley::editing::Selection;
        if !point.iter().all(|value| value.is_finite())
            || edge.iter().any(|value| !(-1..=1).contains(value))
        {
            return None;
        }
        let (index, node) = self
            .nodes
            .iter()
            .find(|(_, node)| node.identity == identity)?;
        let contains = |clip: ClipSnapshot| clip.contains(point);
        if !contains(ClipSnapshot {
            radii: None,
            bounds: node.visible_bounds,
            radius: 0.0,
            transform: None,
        }) || !contains(ClipSnapshot {
            radii: node.radii,
            bounds: node.bounds,
            radius: node.radius,
            transform: None,
        }) || !node.clips.iter().copied().all(contains)
        {
            return None;
        }
        let input = node.input.as_ref()?;
        if input.value.is_empty() {
            return Some([0, 0]);
        }
        let shaped = self.retained.inputs[*index].as_ref()?;
        let [x, y] = shaped.local(node, input, point);
        // Masked glyphs must not reveal the underlying password's word boundaries.
        if word && input.secure {
            return Some([0, input.value.encode_utf16().count() as u32]);
        }
        let mut selection = if word {
            let hit = Selection::word_from_point(&shaped.layout, x, y).text_range();
            let at = parley::editing::Cursor::from_point(&shaped.layout, x, y).index();
            // The layout's byte offsets index the drawn text: line breaks of a single-line
            // editor as spaces, hidden shorthand left out.
            let shown = shaped.shown.shown_text(&input.value);
            let range = crate::text::words::snap(&shown, hit, at);
            Selection::new(
                parley::editing::Cursor::from_byte_index(
                    &shaped.layout,
                    range.start,
                    parley::Affinity::Downstream,
                ),
                parley::editing::Cursor::from_byte_index(
                    &shaped.layout,
                    range.end,
                    parley::Affinity::Upstream,
                ),
            )
        } else {
            Selection::from_point(&shaped.layout, x, y)
        };
        // A point at the viewport edge can keep snapping to the same large glyph.
        // Advance through shaped cursors only while there is more text to reveal.
        let can_step = |axis: usize, extent: f32| match edge[axis] {
            -1 => input.scroll_offset[axis] > 0.01,
            1 => input.scroll_offset[axis] + shaped.content_size[axis] < extent - 0.01,
            _ => false,
        };
        if can_step(1, shaped.layout.height()) {
            selection = if edge[1] < 0 {
                selection.previous_line(&shaped.layout, false)
            } else {
                selection.next_line(&shaped.layout, false)
            };
        } else if can_step(0, shaped.layout.width()) {
            selection = if edge[0] < 0 {
                selection.previous_visual(&shaped.layout, false)
            } else {
                selection.next_visual(&shaped.layout, false)
            };
        }
        // Hidden text at a drawn offset has two source offsets: the cursor's affinity names the
        // character the point is on, and the offset beside that character is taken. A word
        // reaches past the hidden text at both its ends.
        let logical = |cursor: parley::editing::Cursor, after: Option<bool>| {
            let after = after.unwrap_or(cursor.affinity() == parley::Affinity::Downstream);
            shaped
                .shown
                .display_offset(&input.value, cursor.index(), after)
        };
        let [anchor_after, focus_after] = if word {
            let forward = selection.anchor().index() <= selection.focus().index();
            [Some(!forward), Some(forward)]
        } else {
            [None, None]
        };
        Some([
            logical(selection.anchor(), anchor_after)?,
            logical(selection.focus(), focus_after)?,
        ])
    }
}
