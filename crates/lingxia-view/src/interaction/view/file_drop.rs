//! A drop target for files dragged in from the desktop: `onDrop`, and `onDropOver` while a drag
//! is over it. The innermost target around what a press there would hit takes the drag.
use super::{Dispatch, Effect, ViewInteraction};
use crate::interaction::frame::{PresentedFrame, contains, hit_target};

/// The element a file drag is over and its `onDropOver`, so it hears `over: false` once left.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Over {
    identity: crate::scene::node::Identity,
    handle: Option<u64>,
}

fn takes(node: &crate::scene::node::NodeSnapshot) -> bool {
    node.on_drop[0].is_some() && !node.inert && !node.pointer_events_none
}

/// The `onDrop` element under `point`: a control, a dialog's backdrop or another target over it
/// decides, as for a press; a box that only paints does not.
fn target(frame: &PresentedFrame, point: [f32; 2]) -> Option<usize> {
    let (index, node) = frame
        .reachable(point)
        .find(|(_, node)| (hit_target(node) || takes(node)) && contains(node, point, false))?;
    if takes(node) {
        return Some(index);
    }
    frame.enclosing(index, |at| takes(&frame.nodes[at]))
}

impl ViewInteraction {
    /// A file drag moved to a logical point, or left the page (`None`). True when an `onDrop`
    /// element there takes a drop.
    pub fn file_drag(&mut self, point: Option<[f32; 2]>) -> (bool, Vec<Effect>) {
        let frame = self.frame.clone();
        let now = frame.as_ref().and_then(|frame| {
            let index = target(frame, point?)?;
            let node = &frame.nodes[index];
            Some(Over {
                identity: node.identity.clone(),
                handle: node.on_drop[1],
            })
        });
        let accepted = now.is_some();
        if self.drop_over.as_ref().map(|over| &over.identity) == now.as_ref().map(|o| &o.identity) {
            return (accepted, Vec::new());
        }
        let Some(commit) = frame.map(|frame| frame.commit) else {
            self.drop_over = None;
            return (false, Vec::new());
        };
        let mut crossed = false;
        for (over, entered) in [(self.drop_over.take(), false), (now.clone(), true)] {
            if let Some(Over {
                identity,
                handle: Some(handle),
            }) = over
            {
                self.dispatches.push(Dispatch::FileDrop {
                    commit,
                    handle,
                    identity: identity.to_string(),
                    over: Some(entered),
                    payload: String::new(),
                });
                crossed = true;
            }
        }
        self.drop_over = now;
        (
            accepted,
            if crossed {
                vec![Effect::Dispatch]
            } else {
                Vec::new()
            },
        )
    }

    /// Files dropped at a logical point, `payload` the page's `DropEvent` JSON. The target the
    /// drag was over hears `over: false` first. True when an `onDrop` element took them.
    pub fn file_drop(&mut self, point: [f32; 2], payload: String) -> (bool, Vec<Effect>) {
        let (_, mut effects) = self.file_drag(None);
        let Some(frame) = self.frame.clone() else {
            return (false, effects);
        };
        let Some(index) = target(&frame, point) else {
            return (false, effects);
        };
        let node = &frame.nodes[index];
        if let Some(handle) = node.on_drop[0] {
            self.dispatches.push(Dispatch::FileDrop {
                commit: frame.commit,
                handle,
                identity: node.identity.to_string(),
                over: None,
                payload,
            });
            effects = vec![Effect::Dispatch];
        }
        (true, effects)
    }
}
