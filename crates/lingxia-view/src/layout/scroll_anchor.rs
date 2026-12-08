//! Scroll anchoring for scrolls that are not lists, as in CSS: the first box the reader sees
//! is found again by identity after a relayout, and the scroll moves by however far layout
//! moved it, so a scroll resting at its end stays there as content above it grows. Unkeyed
//! siblings are found by position: an insert above them anchors to the box now in that slot.
use crate::DisplayList;
use crate::interaction::frame::descends;
use crate::protocol::{Record, field, tag};
use crate::scene::node::{Identity, NodeSnapshot, ScrollSnapshot};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub(crate) struct Anchor {
    /// The identity of the first box the reader saw.
    node: Identity,
    /// Its start in the viewport when captured.
    at: f32,
    /// The scroll's offset when captured. Only the part of a move layout made is corrected;
    /// what the reader or the host scrolled since stays.
    scrolled: f32,
    at_end: bool,
}

pub(crate) type Anchors = HashMap<String, Anchor>;

fn viewport(scroll: &ScrollSnapshot, owner: &NodeSnapshot) -> [f32; 4] {
    if scroll.parent.is_none() {
        owner.visible_bounds
    } else {
        owner.bounds
    }
}

/// The scrolls of `records` that are not lists and that anchor: a sideways right-to-left
/// scroll runs its content backwards and keeps no anchor.
fn plain<'a>(
    records: &'a [Record],
    display: &'a DisplayList,
) -> impl Iterator<Item = (&'a NodeSnapshot, &'a ScrollSnapshot)> + 'a {
    records
        .iter()
        .zip(display.nodes.iter())
        .filter(|(record, _)| record.tag != tag::LIST)
        .filter_map(|(_, node)| Some((node, node.scroll.as_ref()?)))
        .filter(|(_, scroll)| !(scroll.rtl && scroll.axis.index() == 0))
}

/// Whether the scroll holds `node` sticky on its axis: it and its subtree stay put.
fn held_by(scroll: &ScrollSnapshot, node: &NodeSnapshot) -> bool {
    node.sticky
        .as_ref()
        .is_some_and(|held| held[scroll.axis.index()].as_deref() == Some(scroll.id.as_str()))
}

/// What each plain scroll of a committed frame shows first. A scroll at its start has none,
/// as in CSS: content growing at the top pushes down what follows.
pub(crate) fn capture(records: &[Record], display: &DisplayList) -> Anchors {
    let mut anchors = Anchors::new();
    for (owner, scroll) in plain(records, display) {
        if scroll.offset <= 0.0 {
            continue;
        }
        let axis = scroll.axis.index();
        let top = viewport(scroll, owner)[axis];
        let mut stuck: Vec<&NodeSnapshot> = Vec::new();
        // Depth first, the first box reaching past the viewport's start, then its first such
        // child: a growing column never wins over the paragraph the reader sees.
        let mut chosen: Option<usize> = None;
        for (index, node) in display.nodes.iter().enumerate() {
            // A positioned box is placed against its container, not by what precedes it.
            if node.scroll_parent.as_deref() != Some(scroll.id.as_str())
                || matches!(
                    records[index].string(field::POSITION),
                    Some("absolute" | "fixed")
                )
            {
                continue;
            }
            if held_by(scroll, node) {
                stuck.push(node);
                continue;
            }
            if node.bounds[axis + 2] <= 0.0
                || node.bounds[axis] + node.bounds[axis + 2] <= top
                || stuck.iter().any(|held| descends(node, held))
            {
                continue;
            }
            match chosen {
                Some(parent) if !descends(node, &display.nodes[parent]) => break,
                _ => chosen = Some(index),
            }
        }
        let Some(node) = chosen.map(|index| &display.nodes[index]) else {
            continue;
        };
        anchors.insert(
            scroll.id.clone(),
            Anchor {
                node: node.identity.clone(),
                at: node.bounds[axis] - top,
                scrolled: scroll.offset,
                at_end: scroll.max_offset > 0.0 && scroll.offset >= scroll.max_offset - 1.0,
            },
        );
    }
    anchors
}

/// The offsets that keep each anchor of the last committed frame in place in `display`,
/// skipping scrolls `held` already moves this frame (a reveal wins). `requested` are the
/// offsets asked for, before composing clamped them to the new extent.
pub(crate) fn apply(
    anchors: &Anchors,
    records: &[Record],
    display: &DisplayList,
    requested: &HashMap<String, f32>,
    held: impl Fn(&str) -> bool,
) -> HashMap<String, f32> {
    let mut moved = HashMap::new();
    if anchors.is_empty() {
        return moved;
    }
    for (owner, scroll) in plain(records, display) {
        let Some(anchor) = anchors.get(&scroll.id).filter(|_| !held(&scroll.id)) else {
            continue;
        };
        let asked = requested.get(&scroll.id).copied().unwrap_or(scroll.offset);
        let axis = scroll.axis.index();
        let found = display
            .nodes
            .iter()
            .find(|node| *node.identity == *anchor.node);
        let target = match found {
            Some(node) => {
                // How far layout moved it in the content; what the reader scrolled stays.
                let now = node.bounds[axis] - viewport(scroll, owner)[axis] + scroll.offset;
                asked + now - (anchor.at + anchor.scrolled)
            }
            // Gone, the end is all that is left to hold.
            None if anchor.at_end && (asked - anchor.scrolled).abs() <= 0.5 => scroll.max_offset,
            None => continue,
        }
        .clamp(0.0, scroll.max_offset.max(0.0));
        if (target - scroll.offset).abs() > 0.5 {
            moved.insert(scroll.id.clone(), target);
        }
    }
    moved
}
