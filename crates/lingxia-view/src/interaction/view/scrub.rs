//! `onPointer`: an element hears where a pointer is over it, in points from the top-left of its
//! content box. It observes: a button inside still gets its click, and a scroll still takes a
//! gesture on an axis the element does not keep (`pointerAxis`), which ends the report with
//! `cancel`. This file reports the first pointer; later ones are `pointers.rs`'.
use super::{
    Dispatch, Effect, Modifiers, Pointer, PointerButton, PointerKind, PointerPhase, PointerReport,
    ViewInteraction,
};
use crate::interaction::frame::{PresentedFrame, contains, hit_target};
use std::time::Duration;

/// A pointer down on an observing element.
#[derive(Clone, Debug)]
pub(super) struct Scrub {
    pub(super) identity: String,
    /// The page's id of the pointer.
    pub(super) id: u8,
    kind: PointerKind,
    /// The axes the element keeps from scrolls, horizontal then vertical.
    keeps: [bool; 2],
    /// Past the slop on a kept axis: scrolls no longer take the gesture.
    pub(super) owned: bool,
    /// Past the slop at all: the `up` is a drag's, not a tap's.
    pub(super) moved: bool,
    /// `pointerHold`, and no menu element inside it under the pointer.
    hold: bool,
    /// The hold fired: the gesture is the element's.
    pub(super) held: bool,
}

/// What a report says besides its phase and position.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Detail {
    pub id: u8,
    /// `None` for a keyboard or assistive step.
    pub kind: Option<PointerKind>,
    pub button: PointerButton,
    pub pressure: Option<f32>,
    pub modifiers: Modifiers,
    pub taps: Option<u32>,
    /// Points per second.
    pub velocity: Option<[f32; 2]>,
}

impl Detail {
    pub(super) fn of(event: &Pointer, id: u8) -> Self {
        Self {
            id,
            kind: Some(event.kind),
            button: event.button,
            pressure: event
                .pressure
                .filter(|_| event.kind == PointerKind::Pen)
                .map(|pressure| pressure.clamp(0.0, 1.0)),
            modifiers: event.modifiers,
            ..Self::default()
        }
    }
}

/// Taps that follow each other within this time and distance count up.
pub(super) const DOUBLE_TAP: Duration = Duration::from_millis(300);
pub(super) const DOUBLE_TAP_SLOP: f32 = 40.0;

/// The last tap's time, logical place and count.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Taps(Option<(Duration, [f32; 2], u32)>);

/// Whether identity `inner` sits inside `outer`.
fn inside(inner: &str, outer: &str) -> bool {
    inner.len() > outer.len() && inner.starts_with(outer) && inner.as_bytes()[outer.len()] == b'/'
}

/// The innermost element with `onPointer` that the topmost target at `point` is, or sits in.
pub(super) fn observer(frame: &PresentedFrame, point: [f32; 2]) -> Option<usize> {
    observer_for(frame, point, PointerButton::Primary)
}

pub(super) fn observer_for(
    frame: &PresentedFrame,
    point: [f32; 2],
    button: PointerButton,
) -> Option<usize> {
    let middle = button == PointerButton::Middle;
    let (_, target) = frame.hit_order().find(|(_, node)| {
        (node.on_pointer_event.is_some() || hit_target(node) || middle && node.webview.is_some())
            && contains(node, point, false)
    })?;
    if middle && target.webview.is_some() {
        return None;
    }
    let target = &*target.identity;
    frame
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.on_pointer_event.is_some() && !node.inert)
        .filter(|(_, node)| !middle || node.middle_button)
        .filter(|(_, node)| target == &*node.identity || inside(target, &node.identity))
        .max_by_key(|(_, node)| node.identity.len())
        .map(|(index, _)| index)
}

impl ViewInteraction {
    /// Queues `phase` for the element `identity`, if it is still in the frame.
    pub(super) fn pointer_report(
        &mut self,
        identity: &str,
        phase: &'static str,
        point: [f32; 2],
        detail: Detail,
    ) -> bool {
        let Some(frame) = self.frame.as_ref() else {
            return false;
        };
        let Some(node) = frame.index_of(identity).map(|index| &frame.nodes[index]) else {
            return false;
        };
        let Some((handle, _)) = node.on_pointer_event else {
            return false;
        };
        let [_, _, width, height] = node.content_box;
        // A step has no position.
        let ([x, y], [page_x, page_y]) = if detail.kind.is_none() {
            ([0.0, 0.0], [0.0, 0.0])
        } else {
            (node.content_point(point), point)
        };
        let Modifiers {
            shift,
            alt,
            meta,
            ctrl,
        } = detail.modifiers;
        let event = PointerReport {
            phase,
            pointer_id: detail.id,
            button: detail.button,
            x,
            y,
            page_x,
            page_y,
            width,
            height,
            pointer: detail.kind.map_or("keyboard", PointerKind::name),
            pressure: detail.pressure,
            taps: detail.taps,
            velocity_x: detail.velocity.map(|v| v[0]),
            velocity_y: detail.velocity.map(|v| v[1]),
            shift,
            alt,
            meta,
            ctrl,
            time_stamp: self.stamp,
            samples: Vec::new(),
        };
        self.dispatches.push(Dispatch::PointerEvent {
            commit: frame.commit,
            handle,
            identity: identity.to_owned(),
            event,
            latest: matches!(phase, "move" | "hover"),
        });
        true
    }

    /// Counts a tap at a logical point: 2 right after a 1 there, else 1; a third starts over,
    /// so a page never waits to tell a double tap from a triple.
    pub(super) fn count_tap(&mut self, point: [f32; 2]) -> u32 {
        let now = self.clock;
        let count = match self.taps.0 {
            Some((at, place, 1))
                if now.saturating_sub(at) <= DOUBLE_TAP
                    && (place[0] - point[0]).hypot(place[1] - point[1]) <= DOUBLE_TAP_SLOP =>
            {
                2
            }
            _ => 1,
        };
        self.taps = Taps(Some((now, point, count)));
        count
    }

    /// `up`'s taps and release velocity: taps after a tap, velocity after a drag that was moving.
    pub(super) fn release(
        &mut self,
        event: &Pointer,
        moved: bool,
        point: [f32; 2],
        detail: &mut Detail,
    ) {
        if moved {
            self.taps = Taps::default();
            let scale = self.scale();
            let [vx, vy] = event.velocity;
            if vx.is_finite() && vy.is_finite() && (vx != 0.0 || vy != 0.0) {
                detail.velocity = Some([vx / scale, vy / scale]);
            }
        } else if event.button == PointerButton::Primary {
            detail.taps = Some(self.count_tap(point));
        }
    }

    /// Whether `identity` already follows a pointer, the first or a later one.
    pub(super) fn followed(&self, identity: &str) -> bool {
        self.scrub
            .as_ref()
            .is_some_and(|scrub| scrub.identity == identity)
            || self.pointers.iter().any(|down| {
                matches!(&down.role, super::pointers::Role::Report { identity: own, .. } if own == identity)
            })
    }

    /// Before the gesture machine sees `event`: a movement on an axis the element keeps is the
    /// element's, so no scroll or drag element starts on it.
    pub(super) fn scrub_before(&mut self, event: Pointer) -> Vec<Effect> {
        let Some(scrub) = self.scrub.as_mut().filter(|scrub| !scrub.owned) else {
            return Vec::new();
        };
        if event.phase != PointerPhase::Move {
            return Vec::new();
        }
        let dx = (event.x - self.gesture.down[0]).abs();
        let dy = (event.y - self.gesture.down[1]).abs();
        if dx.max(dy) <= event.slop || !scrub.keeps[usize::from(dy > dx)] {
            return Vec::new();
        }
        scrub.owned = true;
        self.gesture.target = None;
        self.gesture.drag = None;
        vec![Effect::Claim { exclusive: true }]
    }

    /// After the gesture machine: report the phase, or `cancel` once a scroll took the gesture.
    /// True when an observing element took the event.
    pub(super) fn scrub_after(&mut self, event: Pointer, id: u8) -> bool {
        let point = self.logical(event.x, event.y);
        let mut detail = Detail::of(&event, id);
        if event.phase == PointerPhase::Down {
            self.scrub = None;
            let Some(frame) = self.frame.clone().filter(|_| !self.inert) else {
                return false;
            };
            let Some(index) = observer(&frame, point) else {
                return false;
            };
            let node = &frame.nodes[index];
            // One pointer at a time, unless the element asks for every finger.
            if !node.multi_pointer && self.followed(&node.identity) {
                return false;
            }
            let keeps = node.on_pointer_event.map_or([true; 2], |(_, keeps)| keeps);
            let identity = node.identity.to_string();
            // The innermost of a hold and a menu under the pointer takes the long press.
            let hold = node.pointer_hold
                && self.gesture.context.is_none_or(|menu| {
                    !frame
                        .nodes
                        .get(menu)
                        .is_some_and(|menu| inside(&menu.identity, &identity))
                });
            self.hovering = None;
            self.scrub = Some(Scrub {
                owned: false,
                moved: false,
                hold,
                held: false,
                keeps,
                identity: identity.clone(),
                id,
                kind: event.kind,
            });
            return self.pointer_report(&identity, "down", point, detail);
        }
        let Some(scrub) = self.scrub.as_mut() else {
            return false;
        };
        if (event.x - self.gesture.down[0])
            .abs()
            .max((event.y - self.gesture.down[1]).abs())
            > event.slop
        {
            scrub.moved = true;
        }
        let scrub = scrub.clone();
        let taken = self.gesture.dragging || self.gesture.holding;
        // On one axis the gesture is undecided until it passes the slop: its moves wait, so the
        // element hears moves or one `cancel`, never moves and then `cancel`.
        if event.phase == PointerPhase::Move && !taken && !scrub.owned && scrub.keeps != [true; 2] {
            return false;
        }
        let phase = match event.phase {
            PointerPhase::Move if !taken => "move",
            PointerPhase::Up if !taken => "up",
            _ => "cancel",
        };
        if phase != "move" {
            self.scrub = None;
        }
        // A long press is no tap; a hold's release keeps its velocity.
        if phase == "up" && (!self.gesture.long_pressed || scrub.held) {
            self.release(&event, scrub.moved, point, &mut detail);
        }
        self.pointer_report(&scrub.identity, phase, point, detail)
    }

    /// The long-press timer fired over a `pointerHold` element: it hears `hold` at the down point,
    /// the press under the pointer is cancelled and the gesture is the element's on both axes.
    /// `None` when no hold is armed, so a menu or a selection may take the long press.
    pub(super) fn hold(&mut self) -> Option<Vec<Effect>> {
        let scrub = self.scrub.as_mut().filter(|scrub| scrub.hold)?;
        if scrub.held
            || !self.gesture.touching
            || self.gesture.moved
            || self.gesture.dragging
            || self.gesture.selecting
            || self.pinch.is_some()
            || self.pointers.len() > 1
        {
            return Some(Vec::new());
        }
        scrub.held = true;
        scrub.owned = true;
        scrub.moved = true;
        let (identity, detail) = (
            scrub.identity.clone(),
            Detail {
                id: scrub.id,
                kind: Some(scrub.kind),
                ..Detail::default()
            },
        );
        self.gesture.long_pressed = true;
        self.slider.cancel();
        let mut effects = self.cancel_press();
        effects.extend(self.sync_slider_press());
        let point = self.logical(self.gesture.down[0], self.gesture.down[1]);
        if self.pointer_report(&identity, "hold", point, detail) {
            effects.extend([
                Effect::Haptic {
                    pulse: crate::interaction::view::HapticKind::Selection,
                },
                Effect::Dispatch,
            ]);
        }
        effects.push(Effect::Claim { exclusive: true });
        Some(effects)
    }

    /// Whether the first pointer's report arms the long-press timer for a hold.
    pub(super) fn hold_armed(&self) -> bool {
        self.scrub.as_ref().is_some_and(|scrub| scrub.hold)
    }

    /// A fine pointer with no button down moved to a logical point, or left the page (`None`).
    pub fn pointer_hover(&mut self, point: Option<[f32; 2]>) -> Vec<Effect> {
        if self.scrub.is_some() || self.inert || self.middle_down() {
            return Vec::new();
        }
        let over = self.frame.clone().zip(point).and_then(|(frame, point)| {
            observer(&frame, point).map(|index| frame.nodes[index].identity.to_string())
        });
        let hover = Detail {
            kind: Some(PointerKind::Mouse),
            ..Detail::default()
        };
        let mut reported = false;
        if let Some((left, last)) = self
            .hovering
            .take()
            .filter(|(was, _)| Some(was) != over.as_ref())
        {
            reported |= self.pointer_report(&left, "leave", point.unwrap_or(last), hover);
        }
        if let (Some(identity), Some(point)) = (over, point) {
            reported |= self.pointer_report(&identity, "hover", point, hover);
            self.hovering = Some((identity, point));
        }
        if reported {
            vec![Effect::Dispatch]
        } else {
            Vec::new()
        }
    }

    /// A key or assistive input stepped a value-reporting element: its handler hears
    /// `increment` or `decrement`.
    pub(super) fn pointer_step(&mut self, identity: &str, forward: bool) -> Vec<Effect> {
        let phase = if forward { "increment" } else { "decrement" };
        if self.pointer_report(identity, phase, [0.0; 2], Detail::default()) {
            vec![Effect::Dispatch]
        } else {
            Vec::new()
        }
    }

    /// The gesture ended without a release (pause, focus loss, failure): the element hears `cancel`.
    pub(super) fn scrub_cancel(&mut self) -> bool {
        self.hovering = None;
        let Some(scrub) = self.scrub.take() else {
            return false;
        };
        let point = self.logical(self.gesture.down[0], self.gesture.down[1]);
        let detail = Detail {
            id: scrub.id,
            kind: Some(scrub.kind),
            ..Detail::default()
        };
        self.pointer_report(&scrub.identity, "cancel", point, detail)
    }
}
