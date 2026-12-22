//! Scroll edge events. Only presented frames deliver them: `scrollEdgeAction` once per change of
//! being at an edge, and again for an edge it is still at when the content's extent changes.
//! `reason` is `scroll` only for a change the reader's scrolling made (including a reveal of a
//! focus they moved by key); a mount, a content change or the page's own scrolling (an anchor,
//! `scrollToIndex`, a reveal it asked for) is `layout`.
use super::frame::{PresentedFrame, visible};
use std::collections::HashMap;

// One worker batch; remaining edges are delivered with a later presented frame.
const BATCH: usize = 32;
// Extent changes below this are layout rounding, not new content.
const EXTENT_EPSILON: f32 = 0.5;

#[derive(Default)]
pub struct ReachTracker {
    told: HashMap<String, Told>,
}

#[derive(Default)]
struct Told {
    /// What `scrollEdgeAction` last told the page, per edge; `None` until told, so a new scroll
    /// reports both edges it starts at.
    at: [Option<bool>; 2],
    /// The content's extent on the scroll axis in the last frame.
    extent: Option<f32>,
    /// Edges owed a repeat report since the extent changed.
    owed: [bool; 2],
}

/// An `scrollEdgeAction` call, with the scroll it came from so a newer View can rebind it.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Edge {
    pub handle: u64,
    pub identity: String,
    pub payload: String,
}

pub struct Reached {
    pub edges: Vec<Edge>,
    /// More edges are waiting for the next presentation.
    pub more: bool,
}

impl ReachTracker {
    pub fn clear(&mut self) {
        self.told.clear();
    }

    /// `by_reader` names the scrolls this frame shows the reader's moves of.
    pub fn presented(
        &mut self,
        frame: &PresentedFrame,
        by_reader: impl Fn(&str) -> bool,
    ) -> Reached {
        let mut edges = Vec::new();
        let mut more = false;
        let mut alive_told = Vec::new();
        for node in frame.nodes.iter() {
            let Some(scroll) = &node.scroll else { continue };
            // Content that shrank under a scrolled region is at its start before the frame
            // that clamps the offset: no further frame may come to say so.
            let max = scroll.max_offset.max(0.0);
            let offset = scroll.offset.clamp(0.0, max);
            let at = [offset <= 0.01, offset >= max - 0.01];
            if let Some(handle) = scroll.on_scroll_edge.filter(|handle| *handle != 0)
                && visible(node)
            {
                alive_told.push(scroll.id.clone());
                let told = self.told.entry(scroll.id.clone()).or_default();
                // A load that changed nothing reports nothing, so it cannot loop.
                if told
                    .extent
                    .is_none_or(|last| (last - scroll.extent).abs() >= EXTENT_EPSILON)
                {
                    told.owed = [told.extent.is_some(); 2];
                    told.extent = Some(scroll.extent);
                }
                for (edge, name) in ["start", "end"].into_iter().enumerate() {
                    if told.at[edge] == Some(at[edge]) && !(told.owed[edge] && at[edge]) {
                        told.owed[edge] = false;
                        continue;
                    }
                    if edges.len() == BATCH {
                        more = true;
                        continue;
                    }
                    told.owed[edge] = false;
                    // Told again for an edge it is still at, or moved there by anything but
                    // the reader.
                    let reason = if told.at[edge] != Some(at[edge]) && by_reader(&scroll.id) {
                        "scroll"
                    } else {
                        "layout"
                    };
                    edges.push(Edge {
                        handle,
                        identity: node.identity.to_string(),
                        payload: format!(
                            r#"{{"edge":"{name}","at":{},"reason":"{reason}"}}"#,
                            at[edge]
                        ),
                    });
                    told.at[edge] = Some(at[edge]);
                }
            }
        }
        self.told.retain(|id, _| alive_told.contains(id));
        Reached { edges, more }
    }
}
