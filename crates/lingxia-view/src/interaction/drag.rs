//! `drag` elements: offsets owned by the input thread, like scroll offsets. A finger moves an
//! element between its snap points; on release the host springs it to one (`Release`).
use super::frame::PresentedFrame;
use crate::scene::node::{DragSnapshot, ScrollAxis};
use std::collections::{HashMap, HashSet};

/// How far past its last point a finger pulls an element, as a share of the distance.
const ELASTIC: f32 = 0.35;
/// How far a release velocity carries an element before it picks a point, seconds.
const PROJECTION: f32 = 0.15;
/// Offsets kept for elements gone from the frame: an exit plays from where they were.
const KEPT: usize = 256;

/// A released drag: spring `identity` from `from` to `to` (snap point `index`) with `velocity`.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub identity: String,
    pub from: f32,
    pub to: f32,
    pub velocity: f32,
    pub index: usize,
    pub handle: u64,
    pub duration: std::time::Duration,
    pub bounce: f64,
}

#[derive(Default)]
pub struct DragModel {
    offsets: HashMap<String, f32>,
    regions: HashMap<String, DragSnapshot>,
    /// Elements a finger holds or a release still springs: frames keep their offsets.
    moving: HashSet<String>,
    /// Elements under a finger: a snap index the View sets meanwhile waits for the release.
    held: HashSet<String>,
    released: Vec<Release>,
    /// The snap point each element rests on or springs to, once input moved it.
    targets: HashMap<String, usize>,
    /// The newest flight that may lack the View's answer to where each element came to rest:
    /// a later one reflects it, even if an intermediate hold frame was superseded.
    settled_flight: HashMap<String, u64>,
    /// Flight of the frame currently being accepted.
    flight: u64,
}

impl DragModel {
    pub fn set_flight(&mut self, flight: u64) {
        self.flight = flight;
    }

    /// The View heard that `identity` rests on `index`; frames after `flight` carry its answer.
    pub fn settle_heard(&mut self, identity: &str, index: usize, flight: u64) {
        // Taken up again or sent elsewhere meanwhile, it has a settle of its own to come.
        if !self.moving.contains(identity) && self.targets.get(identity) == Some(&index) {
            self.settled_flight.insert(identity.to_owned(), flight);
        }
    }
    /// A frame keeps each element where the finger or its spring left it. One that enters sits
    /// at its resting point; one whose snap index the View changed springs there. True when an
    /// entering element was drawn at an offset kept from before, so the next frame must redraw.
    pub fn accept(&mut self, frame: &PresentedFrame) -> bool {
        let previous = std::mem::take(&mut self.regions);
        let mut stale = false;
        for node in frame.nodes.iter() {
            // A ghost is the element gone: one that enters again starts from rest.
            let Some(drag) = node.drag.as_ref().filter(|drag| !drag.ghost) else {
                continue;
            };
            match previous.get(&*node.identity) {
                None => {
                    if !self.moving.contains(&*node.identity) {
                        let rest = drag.rest();
                        let kept = self.offsets.insert(node.identity.to_string(), rest);
                        stale |= kept.is_some_and(|kept| kept != rest);
                        self.targets.remove(&*node.identity);
                    }
                }
                Some(before) => {
                    let answered = self
                        .settled_flight
                        .get(&*node.identity)
                        .is_some_and(|&after| self.flight > after);
                    if answered {
                        self.settled_flight.remove(&*node.identity);
                    }
                    if (before.index != drag.index || answered)
                        && !self.held.contains(&*node.identity)
                        && self.targets.get(&*node.identity) != Some(&drag.index)
                    {
                        let from = self.offset(&node.identity);
                        self.regions.insert(node.identity.to_string(), drag.clone());
                        self.spring_to(&node.identity, from, drag.index, 0.0);
                    } else if before.points != drag.points && !self.moving.contains(&*node.identity)
                    {
                        // Points that moved (a resize resolving `%` anew) carry an element at rest along.
                        let index = self
                            .targets
                            .get(&*node.identity)
                            .copied()
                            .filter(|index| *index < drag.points.len())
                            .unwrap_or(drag.index);
                        self.offsets
                            .insert(node.identity.to_string(), drag.points[index]);
                    }
                }
            }
            self.regions.insert(node.identity.to_string(), drag.clone());
        }
        // A finger or spring on an element that left cannot hold the one that enters in its place.
        let regions = &self.regions;
        self.moving.retain(|id| regions.contains_key(id));
        self.held.retain(|id| regions.contains_key(id));
        self.settled_flight.retain(|id, _| regions.contains_key(id));
        if self.offsets.len() > KEPT {
            let regions = &self.regions;
            self.offsets.retain(|id, _| regions.contains_key(id));
            self.targets.retain(|id, _| regions.contains_key(id));
        }
        stale
    }

    pub fn region(&self, identity: &str) -> Option<&DragSnapshot> {
        self.regions.get(identity)
    }

    pub fn offset(&self, identity: &str) -> f32 {
        self.offsets
            .get(identity)
            .copied()
            .or_else(|| self.regions.get(identity).map(DragSnapshot::rest))
            .unwrap_or(0.0)
    }

    /// Offsets for the next frame, keyed as composition reads them.
    pub fn snapshot_into(&self, offsets: &mut HashMap<String, f32>) {
        for (identity, offset) in &self.offsets {
            offsets.insert(DragSnapshot::key(identity), *offset);
        }
    }

    /// The innermost drag element under `point` on `axis`, by paint order.
    pub fn hit(&self, frame: &PresentedFrame, point: [f32; 2]) -> Option<String> {
        frame
            .reachable(point)
            .find(|(_, node)| {
                node.drag.as_ref().is_some_and(|drag| !drag.ghost)
                    && super::frame::contains(node, point, false)
            })
            .map(|(_, node)| node.identity.to_string())
    }

    /// The innermost drag element on `axis` under `point`, by paint order.
    pub fn hit_on(
        &self,
        frame: &PresentedFrame,
        point: [f32; 2],
        axis: ScrollAxis,
    ) -> Option<String> {
        frame
            .reachable(point)
            .find(|(_, node)| {
                node.drag
                    .as_ref()
                    .is_some_and(|drag| !drag.ghost && drag.axis == axis)
                    && super::frame::contains(node, point, false)
            })
            .map(|(_, node)| node.identity.to_string())
    }

    pub fn axis(&self, identity: &str) -> Option<ScrollAxis> {
        self.regions.get(identity).map(|drag| drag.axis)
    }

    /// A finger takes hold: a release in flight stops where it is.
    pub fn hold(&mut self, identity: &str) {
        self.moving.insert(identity.to_owned());
        self.held.insert(identity.to_owned());
        self.settled_flight.remove(identity);
        self.released.retain(|release| release.identity != identity);
    }

    /// Move by a finger `delta`; past the ends the element follows only part of it,
    /// or none where it stops at the page's edge.
    pub fn drag_by(&mut self, identity: &str, delta: f32) -> bool {
        let Some(drag) = self.regions.get(identity) else {
            return false;
        };
        if !delta.is_finite() || delta == 0.0 {
            return false;
        }
        let (min, max) = drag.range();
        let offset = self.offset(identity);
        // Where the finger alone would put it; only the stretch beyond the points resists.
        let inside = offset.clamp(min, max);
        let raw = inside + (offset - inside) / ELASTIC + delta;
        let resting = raw.clamp(min, max);
        let to = drag.stopped(resting + (raw - resting) * ELASTIC);
        self.offsets.insert(identity.to_owned(), to);
        true
    }

    /// Move by `delta` without leaving the points; returns what is left over.
    pub fn move_within(&mut self, identity: &str, delta: f32) -> f32 {
        let Some(drag) = self.regions.get(identity) else {
            return delta;
        };
        let (min, max) = drag.range();
        let offset = self.offset(identity);
        if !delta.is_finite() || offset < min - 0.01 || offset > max + 0.01 {
            // Already stretched past an end: the stretch is the element's alone.
            self.drag_by(identity, delta);
            return 0.0;
        }
        let after = (offset + delta).clamp(min, max);
        self.offsets.insert(identity.to_owned(), after);
        delta - (after - offset)
    }

    /// The finger let go with `velocity` (logical px/s, screen direction); `fling` is the
    /// least speed that carries it at least one point on.
    pub fn release(&mut self, identity: &str, velocity: f32, fling: f32) -> Option<Release> {
        let drag = self.regions.get(identity)?;
        let from = self.offset(identity);
        let velocity = if velocity.is_finite() { velocity } else { 0.0 };
        let projected = from + velocity * PROJECTION;
        let nearest = |at: f32| {
            (0..drag.points.len())
                .min_by(|a, b| {
                    (drag.points[*a] - at)
                        .abs()
                        .total_cmp(&(drag.points[*b] - at).abs())
                })
                .unwrap_or(0)
        };
        let mut index = nearest(projected);
        if velocity.abs() >= fling && index == nearest(from) {
            // A flick moves on to the next point in its direction.
            let next = (0..drag.points.len())
                .filter(|i| {
                    let point = drag.points[*i];
                    if velocity > 0.0 {
                        point > from + 0.5
                    } else {
                        point < from - 0.5
                    }
                })
                .min_by(|a, b| {
                    (drag.points[*a] - from)
                        .abs()
                        .total_cmp(&(drag.points[*b] - from).abs())
                });
            if let Some(next) = next {
                index = next;
            }
        }
        Some(self.spring_to(identity, from, index, velocity))
    }

    /// Spring `identity` from `from` to snap point `index`.
    fn spring_to(&mut self, identity: &str, from: f32, index: usize, velocity: f32) -> Release {
        self.held.remove(identity);
        self.settled_flight.remove(identity);
        let drag = &self.regions[identity];
        let release = Release {
            identity: identity.to_owned(),
            from,
            to: drag.points[index],
            velocity,
            index,
            handle: drag.handle,
            duration: drag.duration,
            bounce: drag.bounce,
        };
        self.moving.insert(identity.to_owned());
        self.targets.insert(identity.to_owned(), index);
        self.released.retain(|other| other.identity != identity);
        self.released.push(release.clone());
        release
    }

    /// The snap point `identity` rests on or springs to.
    pub fn target(&self, identity: &str) -> Option<usize> {
        let drag = self.regions.get(identity)?;
        Some(
            self.targets
                .get(identity)
                .copied()
                .filter(|index| *index < drag.points.len())
                .unwrap_or(drag.index),
        )
    }

    /// Step to the neighbouring snap point by index, for keys and assistive input.
    pub fn step(&mut self, identity: &str, direction: i32) -> Option<Release> {
        let count = self.regions.get(identity)?.points.len();
        let index = self.target(identity)?;
        let next = match direction {
            d if d > 0 && index + 1 < count => index + 1,
            d if d < 0 && index > 0 => index - 1,
            _ => return None,
        };
        let from = self.offset(identity);
        Some(self.spring_to(identity, from, next, 0.0))
    }

    /// Spring to snap point `index` directly (Home, End).
    pub fn go(&mut self, identity: &str, index: usize) -> Option<Release> {
        let count = self.regions.get(identity)?.points.len();
        if index >= count || self.target(identity) == Some(index) {
            return None;
        }
        let from = self.offset(identity);
        Some(self.spring_to(identity, from, index, 0.0))
    }

    /// A finger let go of, or never moved, an element whose spring it stopped.
    pub fn resume(&mut self, identity: &str) -> Option<Release> {
        if !self.moving.contains(identity) {
            return None;
        }
        let index = self.target(identity)?;
        let from = self.offset(identity);
        Some(self.spring_to(identity, from, index, 0.0))
    }

    pub fn take_released(&mut self) -> Vec<Release> {
        std::mem::take(&mut self.released)
    }

    /// A release's spring places the element; `done` ends its hold on the frame's offset.
    pub fn set(&mut self, identity: &str, offset: f32, done: bool) {
        if offset.is_finite() {
            let offset = (self.regions.get(identity)).map_or(offset, |drag| drag.stopped(offset));
            self.offsets.insert(identity.to_owned(), offset);
        }
        if done {
            self.moving.remove(identity);
        }
    }
}
