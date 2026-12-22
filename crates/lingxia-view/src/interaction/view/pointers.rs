//! The pointers that are down and what each does. The first drives the gesture machine; a
//! later one joins a pinch, reports to an `onPointer` element of its own, or is ignored. Every
//! rule is here, so adapters forward every pointer and decide nothing about a second finger.
use super::scrub::{Detail, observer};
use super::*;

/// Pointers a page follows at once; an eleventh is ignored.
const MAX_POINTERS: u8 = 10;

/// A scroll started by a finger on an `onPinch` element yields to a second finger landing on
/// that element this soon after the first: real pinches land tens of milliseconds apart.
const PINCH_GRACE: std::time::Duration = std::time::Duration::from_millis(150);

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Role {
    /// Drives the gesture machine and `scrub`.
    Primary,
    /// Reports to the `onPointer` element `identity` on its own; `moved` once past the slop.
    Report { identity: String, moved: bool },
    /// A finger of the pinch.
    Pinch,
    /// The finger a pinch left: reports `down` to `identity` once it moves past the slop; one
    /// that lifts before then (the fingers of a pinch rarely lift together) reports nothing.
    Handoff { identity: String },
    /// Down without effect until it lifts.
    Ignored,
}

#[derive(Clone, Debug)]
pub(super) struct Down {
    /// The platform's identifier.
    pub source: u64,
    /// The page's id.
    pub id: u8,
    pub role: Role,
    /// Device pixels where it went down, and where it last was.
    pub down: [f32; 2],
    pub at: [f32; 2],
    /// The input clock when it went down.
    pub time: std::time::Duration,
}

impl ViewInteraction {
    /// A finger, pen or mouse button: routed by the table of pointers that are down.
    pub fn pointer(&mut self, event: Pointer, page: PageTicket) -> (bool, Vec<Effect>) {
        if !(event.x.is_finite() && event.y.is_finite()) {
            return (false, Vec::new());
        }
        let index = self
            .pointers
            .iter()
            .position(|down| down.source == event.id);
        let (handled, mut effects) = match (event.phase, index) {
            // A down for a pointer still down: the platform lost its end; end it first.
            (PointerPhase::Down, Some(_)) => {
                let (_, mut effects) = self.pointer(
                    Pointer {
                        phase: PointerPhase::Cancel,
                        ..event
                    },
                    page,
                );
                let (handled, more) = self.pointer(event, page);
                effects.extend(more);
                return (handled, effects);
            }
            (PointerPhase::Down, None) => self.pointer_down(event, page),
            (_, None) => (false, Vec::new()),
            (phase, Some(index)) => {
                let down = &mut self.pointers[index];
                down.at = [event.x, event.y];
                if let Role::Report { moved, .. } = &mut down.role
                    && (event.x - down.down[0])
                        .abs()
                        .max((event.y - down.down[1]).abs())
                        > event.slop
                {
                    *moved = true;
                }
                let past_slop = (event.x - down.down[0])
                    .abs()
                    .max((event.y - down.down[1]).abs())
                    > event.slop;
                let mut role = down.role.clone();
                let mut effects = Vec::new();
                if let Role::Handoff { identity } = &role
                    && phase == PointerPhase::Move
                    && past_slop
                {
                    let identity = identity.clone();
                    down.role = Role::Report {
                        identity: identity.clone(),
                        moved: true,
                    };
                    let (id, point) = (down.id, self.logical(event.x, event.y));
                    let detail = Detail {
                        id,
                        kind: Some(PointerKind::Touch),
                        ..Detail::default()
                    };
                    if self.pointer_report(&identity, "down", point, detail) {
                        effects.push(Effect::Dispatch);
                    }
                    role = Role::Report {
                        identity,
                        moved: true,
                    };
                }
                let id = self.pointers[index].id;
                if matches!(phase, PointerPhase::Up | PointerPhase::Cancel) {
                    self.pointers.remove(index);
                }
                let (handled, more) = match role {
                    Role::Primary => self.primary(event, id, page),
                    Role::Report { identity, moved } => {
                        (true, self.report_pointer(event, id, &identity, moved))
                    }
                    Role::Pinch => (true, self.pinch_pointer(event)),
                    Role::Handoff { .. } | Role::Ignored => (true, Vec::new()),
                };
                effects.extend(more);
                (handled, effects)
            }
        };
        // Fingers still reporting or pinching keep the gesture from the views around the page.
        if self.pointers.iter().any(|down| {
            matches!(
                down.role,
                Role::Report { .. } | Role::Pinch | Role::Handoff { .. }
            )
        }) {
            effects.retain(|effect| *effect != Effect::Claim { exclusive: false });
        }
        (handled, effects)
    }

    /// Any pointer of the page is down.
    pub fn pointers_down(&self) -> bool {
        !self.pointers.is_empty()
    }

    /// The input clock (`PlatformAdapter::now`) and the input's time as epoch ms on the View's
    /// clock; the host sets both before each input event.
    pub fn set_clock(&mut self, now: std::time::Duration, stamp: u64) {
        self.clock = now;
        self.stamp = stamp;
    }

    fn free_id(&self) -> Option<u8> {
        (0..MAX_POINTERS).find(|id| self.pointers.iter().all(|down| down.id != *id))
    }

    /// A scroll, a drag element, a slider, a long press or a text selection has the first finger.
    fn recognised(&self) -> bool {
        self.gesture.dragging
            || self.gesture.holding
            || self.gesture.long_pressed
            || self.gesture.selecting
            || self.slider.dragging()
    }

    fn pointer_down(&mut self, event: Pointer, page: PageTicket) -> (bool, Vec<Effect>) {
        let Some(id) = self.free_id() else {
            return (false, Vec::new());
        };
        let mut down = Down {
            source: event.id,
            id,
            role: Role::Primary,
            down: [event.x, event.y],
            at: [event.x, event.y],
            time: self.clock,
        };
        // A finger left over from a pinch keeps scrolls and drags off until every finger lifts.
        if self.pointers.is_empty() {
            self.pointers.push(down);
            return self.primary(event, id, page);
        }
        let mut effects = Vec::new();
        // A second finger before the long-press timer fires stops it.
        if !self.gesture.long_pressed {
            effects.push(Effect::CancelLongPress);
        }
        down.role = Role::Ignored;
        let frame = self.frame.clone().filter(|_| !self.inert);
        if self.pinch.is_some() {
            down.role = Role::Pinch;
            self.pointers.push(down);
            effects.extend(self.pinch_join(event));
            return (true, effects);
        }
        if let Some(frame) = frame {
            let point = self.logical(event.x, event.y);
            let primary = self
                .pointers
                .iter()
                .find(|down| down.role == Role::Primary)
                .map(|down| {
                    (
                        down.source,
                        down.at,
                        self.logical(down.down[0], down.down[1]),
                        down.time,
                    )
                });
            let hit = primary
                .filter(|_| event.kind != PointerKind::Mouse)
                .and_then(|(source, at, origin, time)| {
                    let index = frame.pinch_hit(origin, point)?;
                    Some((source, at, time, index))
                });
            let pinch = hit.filter(|&(_, _, time, index)| {
                // An element's own pinch overrides its own report, not one inside it.
                let report = self.scrub.as_ref().is_none_or(|scrub| {
                    !scrub.owned || scrub.identity == *frame.nodes[index].identity
                });
                report && (!self.recognised() || self.scroll_yields(time))
            });
            // Two fingers on an `onPinch` element are a pinch or nothing: one that cannot
            // join is ignored.
            if hit.is_some() && pinch.is_none() {
                self.pointers.push(down);
                return (true, effects);
            }
            if let Some((source, at, _, index)) = pinch {
                effects.extend(self.scroll_undo());
                down.role = Role::Pinch;
                self.pointers.push(down);
                effects.extend(self.pinch_begin(
                    &frame,
                    index,
                    [(source, at), (event.id, [event.x, event.y])],
                    event.slop,
                ));
                return (true, effects);
            }
        }
        if let Some(frame) = self
            .frame
            .clone()
            .filter(|_| !self.inert && !self.recognised())
        {
            let point = self.logical(event.x, event.y);
            if let Some(index) = observer(&frame, point)
                && (frame.nodes[index].multi_pointer
                    || !self.followed(&frame.nodes[index].identity))
            {
                let identity = frame.nodes[index].identity.to_string();
                down.role = Role::Report {
                    identity: identity.clone(),
                    moved: false,
                };
                self.pointers.push(down);
                if self.pointer_report(&identity, "down", point, Detail::of(&event, id)) {
                    effects.push(Effect::Dispatch);
                }
                effects.push(Effect::Claim { exclusive: true });
                return (true, effects);
            }
        }
        self.pointers.push(down);
        (true, effects)
    }

    /// A scroll, and only a scroll, that the first finger started within [`PINCH_GRACE`] of
    /// going down gives way to a pinch.
    fn scroll_yields(&self, down: std::time::Duration) -> bool {
        self.gesture.dragging
            && !self.gesture.holding
            && !self.gesture.long_pressed
            && !self.gesture.selecting
            && !self.slider.dragging()
            && self.gesture.target.is_some()
            && self.clock.saturating_sub(down) <= PINCH_GRACE
    }

    /// The yielding scroll goes back to where it was when the first finger went down.
    fn scroll_undo(&mut self) -> Vec<Effect> {
        if !self.gesture.dragging || self.gesture.holding {
            return Vec::new();
        }
        self.gesture.dragging = false;
        match self.gesture.target.clone() {
            Some(region)
                if self
                    .scroll
                    .scroll_to_by_reader(&region, self.gesture.scroll_from) =>
            {
                vec![Effect::Redraw]
            }
            _ => Vec::new(),
        }
    }

    /// The first pointer: the gesture machine, then its `onPointer` report.
    fn primary(&mut self, event: Pointer, id: u8, page: PageTicket) -> (bool, Vec<Effect>) {
        let mut effects = self.scrub_before(event);
        let (consumed, rest) = self.pointer_event(event, page);
        effects.extend(rest);
        let observed = self.scrub_after(event, id);
        if observed {
            effects.push(Effect::Dispatch);
        }
        if event.phase == PointerPhase::Down
            && self.hold_armed()
            && !effects.contains(&Effect::ArmLongPress)
        {
            effects.push(Effect::ArmLongPress);
        }
        effects.extend(self.sync_slider_press());
        // A finger on an `onPinch` element is kept, so a second can make the two a pinch.
        let pinchable = event.phase == PointerPhase::Down
            && !self.inert
            && self.frame.as_ref().is_some_and(|frame| {
                let point = self.logical(event.x, event.y);
                frame.pinch_hit(point, point).is_some()
            });
        (consumed || observed || pinchable, effects)
    }

    /// A later pointer reporting to an element of its own: it never scrolls, so it reports at once.
    fn report_pointer(
        &mut self,
        event: Pointer,
        id: u8,
        identity: &str,
        moved: bool,
    ) -> Vec<Effect> {
        let point = self.logical(event.x, event.y);
        let mut detail = Detail::of(&event, id);
        let phase = match event.phase {
            PointerPhase::Down | PointerPhase::Move => "move",
            PointerPhase::Up => {
                self.release(&event, moved, point, &mut detail);
                "up"
            }
            PointerPhase::Cancel => "cancel",
        };
        let mut effects = Vec::new();
        if self.pointer_report(identity, phase, point, detail) {
            effects.push(Effect::Dispatch);
        }
        if phase != "move" && self.pointers.is_empty() {
            effects.push(Effect::Claim { exclusive: false });
        }
        effects
    }

    /// Every later pointer's report ends with `cancel` and the table empties.
    pub(super) fn cancel_pointers(&mut self) -> bool {
        let mut reported = false;
        for down in std::mem::take(&mut self.pointers) {
            if let Role::Report { identity, .. } = down.role {
                let point = self.logical(down.at[0], down.at[1]);
                let detail = Detail {
                    id: down.id,
                    kind: Some(PointerKind::Touch),
                    ..Detail::default()
                };
                reported |= self.pointer_report(&identity, "cancel", point, detail);
            }
        }
        reported
    }

    /// A newer frame dropped the element a report or pinch follows, or its handler: it hears
    /// `cancel` through the frame it was on, and the pointer stops reporting.
    pub(super) fn orphaned_reports(&mut self, next: &frame::PresentedFrame) -> bool {
        let keeps = |identity: &str, has: fn(&NodeSnapshot) -> bool| {
            next.index_of(identity)
                .is_some_and(|index| !next.nodes[index].inert && has(&next.nodes[index]))
        };
        let mut reported = false;
        for index in 0..self.pointers.len() {
            let Role::Report { identity, .. } = &self.pointers[index].role else {
                continue;
            };
            if keeps(identity, |node| node.on_pointer_event.is_some()) {
                continue;
            }
            let identity = identity.clone();
            let down = &mut self.pointers[index];
            down.role = Role::Ignored;
            let (id, at) = (down.id, down.at);
            let point = self.logical(at[0], at[1]);
            let detail = Detail {
                id,
                kind: Some(PointerKind::Touch),
                ..Detail::default()
            };
            reported |= self.pointer_report(&identity, "cancel", point, detail);
        }
        if let Some(identity) = self.scrub.as_ref().map(|scrub| scrub.identity.clone())
            && !keeps(&identity, |node| node.on_pointer_event.is_some())
        {
            reported |= self.scrub_cancel();
        }
        if let Some(identity) = self.pinch.as_ref().map(|pinch| pinch.identity.clone())
            && !keeps(&identity, frame::zoomable)
        {
            reported |= self.pinch_cancel();
        }
        reported
    }
}
