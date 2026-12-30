//! Slider value math and drag ownership. One proposal is in flight; newer
//! input replaces the pending one, and identities survive presented frames.
use super::frame::slider_enabled;
use crate::SliderSnapshot;
use crate::scene::node::NodeSnapshot;
use crate::session::lifecycle::PageTicket;

pub fn normalize(range: &SliderSnapshot, value: f64) -> f64 {
    let (min, max, step) = (range.min, range.max, range.step);
    let value = value.clamp(min, max);
    let snapped = (min + ((value - min) / step + 0.5).floor() * step).clamp(min, max);
    let snapped = if (max - value).abs() < (snapped - value).abs() {
        max
    } else {
        snapped
    };
    snapped.clamp(range.limit[0], range.limit[1])
}

/// Whether a press at a logical point is this slider's. Two thumbs on one track split it half
/// way between them, so the nearer thumb takes the press.
pub fn takes(node: &NodeSnapshot, point: [f32; 2]) -> bool {
    let Some((range, (other, upper))) = node
        .range
        .as_ref()
        .and_then(|range| Some((range, range.pair?)))
    else {
        return true;
    };
    let ([left, width], x) = along(node, point);
    let width = width - range.inset[0] - range.inset[1];
    let at = |value: f64| {
        left + range.inset[0] + width * ((value - range.min) / (range.max - range.min)) as f32
    };
    let middle = (at(range.value) + at(other)) / 2.0;
    if upper { x > middle } else { x <= middle }
}

fn track(node: &NodeSnapshot) -> [f32; 4] {
    node.control_bounds.unwrap_or(node.bounds)
}

/// The track's start and length and the point's place on it, as on a horizontal slider: a
/// vertical one is that slider turned a quarter, its start at the bottom.
fn along(node: &NodeSnapshot, [x, y]: [f32; 2]) -> ([f32; 2], f32) {
    let [left, top, width, height] = track(node);
    if node.range.as_ref().is_some_and(|range| range.vertical) {
        ([top, height], 2.0 * top + height - y)
    } else {
        ([left, width], x)
    }
}

/// The value under a logical point along the track.
pub fn value_at(node: &NodeSnapshot, point: [f32; 2]) -> Option<f64> {
    let range = node.range.as_ref()?;
    let ([left, width], x) = along(node, point);
    let width = f64::from(width - range.inset[0] - range.inset[1]);
    if width <= 0.0 {
        return Some(range.value);
    }
    let fraction = f64::from(x - left - range.inset[0]) / width;
    Some(normalize(
        range,
        range.min + (range.max - range.min) * fraction,
    ))
}

/// One keyboard or accessibility step; the last step down from max lands on the final grid value.
pub fn shift(range: &SliderSnapshot, value: f64, direction: i32) -> f64 {
    if direction < 0 && value == range.max {
        let last = range.min + ((range.max - range.min) / range.step).floor() * range.step;
        if last < range.max {
            return normalize(range, last);
        }
    }
    normalize(range, value + f64::from(direction) * range.step)
}

fn definition(range: &SliderSnapshot) -> [f64; 3] {
    [range.min, range.max, range.step]
}

#[derive(Clone)]
pub struct Proposal {
    pub(crate) continuous: bool,
    pub identity: String,
    definition: [f64; 3],
    pub value: f64,
    pub page: PageTicket,
    epoch: u64,
}

impl Proposal {
    pub fn matches(&self, node: &NodeSnapshot) -> bool {
        slider_enabled(node)
            && node.identity == self.identity
            && node
                .range
                .as_ref()
                .is_some_and(|range| definition(range) == self.definition)
    }
}

struct Gesture {
    node: NodeSnapshot,
    down: [f32; 2],
    claimed: bool,
}

#[derive(Default)]
pub struct SliderInput {
    epoch: u64,
    pub pending: Option<Proposal>,
    pub flight: Option<Proposal>,
    gesture: Option<Gesture>,
}

impl SliderInput {
    /// Drop pending input and any drag; in-flight proposals become stale.
    pub fn cancel(&mut self) {
        self.epoch += 1;
        self.pending = None;
        self.gesture = None;
    }

    pub fn propose(&mut self, node: &NodeSnapshot, value: f64, page: PageTicket) -> bool {
        let Some(range) = node.range.as_ref().filter(|_| slider_enabled(node)) else {
            return false;
        };
        if !value.is_finite() || value.abs() > 1e9 {
            return false;
        }
        self.pending = Some(Proposal {
            // Release ends the gesture before proposing its final value.
            continuous: self.dragging()
                && self
                    .gesture_node()
                    .is_some_and(|n| n.identity == node.identity),
            identity: node.identity.to_string(),
            definition: definition(range),
            value: normalize(range, value),
            page,
            epoch: self.epoch,
        });
        true
    }

    /// The value the user currently sees for a slider, including unacknowledged input.
    pub fn value(&self, node: &NodeSnapshot) -> Option<f64> {
        if let Some(pending) = self.pending.as_ref().filter(|p| p.matches(node)) {
            return Some(pending.value);
        }
        if let Some(flight) = self
            .flight
            .as_ref()
            .filter(|p| p.epoch == self.epoch && p.matches(node))
        {
            return Some(flight.value);
        }
        node.range.as_ref().map(|range| range.value)
    }

    /// Take the pending proposal for dispatch; it is current only while its epoch holds.
    pub fn begin_flight(&mut self) -> Option<Proposal> {
        let proposal = self.pending.take()?;
        (proposal.epoch == self.epoch).then(|| {
            self.flight = Some(proposal.clone());
            proposal
        })
    }

    pub fn end_flight(&mut self) {
        self.flight = None;
    }

    pub fn is_current(&self, proposal: &Proposal) -> bool {
        proposal.epoch == self.epoch
    }

    pub fn begin(&mut self, node: Option<&NodeSnapshot>, point: [f32; 2]) -> bool {
        match node.filter(|node| slider_enabled(node)) {
            Some(node) => {
                self.gesture = Some(Gesture {
                    node: node.clone(),
                    down: point,
                    claimed: false,
                });
                true
            }
            None => false,
        }
    }

    pub fn has_gesture(&self) -> bool {
        self.gesture.is_some()
    }

    pub fn dragging(&self) -> bool {
        self.gesture.as_ref().is_some_and(|gesture| gesture.claimed)
    }

    pub fn gesture_node(&self) -> Option<&NodeSnapshot> {
        self.gesture.as_ref().map(|gesture| &gesture.node)
    }

    /// Movement along the track past slop claims the drag; across it yields to scrolling.
    pub fn moved(&mut self, point: [f32; 2], slop: f32) -> bool {
        let Some(gesture) = &mut self.gesture else {
            return false;
        };
        let vertical = gesture
            .node
            .range
            .as_ref()
            .is_some_and(|range| range.vertical);
        let [dx, dy] = [0, 1].map(|axis| (point[axis] - gesture.down[axis]).abs());
        let [dx, dy] = if vertical { [dy, dx] } else { [dx, dy] };
        if !gesture.claimed && dy > slop && dy > dx {
            self.cancel();
            return false;
        }
        if dx > slop && dx >= dy {
            gesture.claimed = true;
        }
        gesture.claimed
    }

    pub fn end(&mut self) -> Option<NodeSnapshot> {
        self.gesture.take().map(|gesture| gesture.node)
    }

    /// Keep a drag only while its slider is unchanged in the new frame.
    pub fn presented(&mut self, nodes: &[NodeSnapshot], scale_changed: bool) {
        let Some(gesture) = &self.gesture else { return };
        let current = nodes
            .iter()
            .find(|node| node.identity == gesture.node.identity);
        let keep = current.is_some_and(|current| {
            slider_enabled(current)
                && !scale_changed
                && current.visible_bounds[2] > 0.0
                && current.visible_bounds[3] > 0.0
                && current.range.as_ref().map(definition)
                    == gesture.node.range.as_ref().map(definition)
                && current.bounds == gesture.node.bounds
                && track(current) == track(&gesture.node)
        });
        match current.filter(|_| keep) {
            Some(current) => self.gesture.as_mut().unwrap().node = current.clone(),
            None => self.cancel(),
        }
    }
}
