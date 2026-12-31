//! The pen or first contact drives the gesture machine. A later finger joins a pinch,
//! reports to an `onPointer` element or is ignored. Adapters forward every pointer.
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
    pub kind: PointerKind,
    pub button: PointerButton,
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
    pub(crate) fn middle_down(&self) -> bool {
        self.pointers
            .iter()
            .any(|down| down.button == PointerButton::Middle)
    }

    /// Ends the mouse button's press where it last was; fingers and pens go on.
    pub(crate) fn cancel_mouse(&mut self, page: PageTicket) -> Vec<Effect> {
        let mouse = self
            .pointers
            .iter()
            .find(|down| down.kind == PointerKind::Mouse);
        let Some(cancel) = mouse.map(|down| Pointer {
            phase: PointerPhase::Cancel,
            id: down.source,
            kind: down.kind,
            button: down.button,
            x: down.at[0],
            y: down.at[1],
            ..Pointer::default()
        }) else {
            return Vec::new();
        };
        self.pointer(cancel, page).1
    }

    /// A finger, pen or mouse button: routed by the table of pointers that are down.
    pub fn pointer(&mut self, event: Pointer, page: PageTicket) -> (bool, Vec<Effect>) {
        if !(event.x.is_finite() && event.y.is_finite()) {
            return (false, Vec::new());
        }
        if event.kind == PointerKind::Mouse
            && self
                .pointers
                .iter()
                .any(|down| down.kind == PointerKind::Mouse && down.button != event.button)
        {
            return (false, Vec::new());
        }
        let event = if event.kind == PointerKind::Mouse {
            event
        } else {
            Pointer {
                button: PointerButton::Primary,
                ..event
            }
        };
        let index = self
            .pointers
            .iter()
            .position(|down| down.source == event.id);
        let claimed = self.pen_overlap();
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
            (PointerPhase::Down, None) => {
                self.pen_claim.remove(&event.id);
                self.pointer_down(event, page)
            }
            (_, None) => (self.pen_claim.contains(&event.id), Vec::new()),
            (phase, Some(index)) => {
                let down = &mut self.pointers[index];
                let event = Pointer {
                    kind: down.kind,
                    button: down.button,
                    ..event
                };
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
                        kind: Some(event.kind),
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
        if matches!(event.phase, PointerPhase::Up | PointerPhase::Cancel) {
            self.pen_claim.remove(&event.id);
        }
        let exclusive = self.pen_overlap();
        if claimed != exclusive && !effects.contains(&Effect::Claim { exclusive }) {
            // A new primary can own the gesture before the last palm lifts.
            let owned = self.pointers.iter().any(|down| down.role == Role::Primary)
                && (self.recognised()
                    || self.gesture.target.is_some()
                    || self.gesture.menu
                    || self.gesture.reorder.is_some_and(|press| press.handle)
                    || self.scrub.as_ref().is_some_and(|scrub| scrub.owned));
            if exclusive || !owned {
                effects.push(Effect::Claim { exclusive });
            }
        }
        // Neither a cancelled primary nor the first contact to lift gives the host the gesture.
        if exclusive
            || self.pointers.iter().any(|down| {
                matches!(
                    down.role,
                    Role::Report { .. } | Role::Pinch | Role::Handoff { .. }
                )
            })
        {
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

    pub(crate) fn pen_down(&self) -> bool {
        self.pointers
            .iter()
            .any(|down| down.kind == PointerKind::Pen)
    }

    pub(crate) fn touch_down(&self) -> bool {
        self.pointers
            .iter()
            .any(|down| down.kind == PointerKind::Touch)
    }

    pub(crate) fn pen_overlap(&self) -> bool {
        !self.pen_claim.is_empty()
    }

    /// Check before the host changes press feedback, hints or the selection menu.
    pub(crate) fn ignores_touch(&self, event: &Pointer) -> bool {
        if event.kind != PointerKind::Touch {
            return false;
        }
        if event.phase != PointerPhase::Down {
            return self.pen_claim.contains(&event.id)
                && !self.pointers.iter().any(|down| down.source == event.id);
        }
        self.pointers
            .iter()
            .any(|down| down.kind == PointerKind::Pen && down.source != event.id)
            && self.shared_pen_pad(event).is_none()
    }

    fn shared_pen_pad(&self, event: &Pointer) -> Option<String> {
        let identity = self.multi_at(event)?;
        self.pointers
            .iter()
            .any(|down| {
                down.kind == PointerKind::Pen
                    && match &down.role {
                        Role::Primary => {
                            self.scrub.as_ref().is_some_and(|s| s.identity == identity)
                        }
                        Role::Report { identity: own, .. } => *own == identity,
                        _ => false,
                    }
            })
            .then_some(identity)
    }

    fn multi_at(&self, event: &Pointer) -> Option<String> {
        let frame = self.frame.as_ref().filter(|_| !self.inert)?;
        let index = observer(frame, self.logical(event.x, event.y))?;
        let node = &frame.nodes[index];
        node.multi_pointer.then(|| node.identity.to_string())
    }

    fn pen_takeover(&mut self, event: &Pointer, page: PageTicket) -> Vec<Effect> {
        let mut effects = Vec::new();
        self.select_scroll = None;
        self.select_clock = None;
        if self.touch_pinch() && self.pinch_cancel() {
            effects.push(Effect::Dispatch);
        }
        if !self.touch_down() {
            return effects;
        }
        let shared = self.multi_at(event);
        // Removed contacts have no route for a later move or up, even after the pen lifts.
        for mut down in std::mem::take(&mut self.pointers) {
            if down.kind != PointerKind::Touch {
                self.pointers.push(down);
                continue;
            }
            if down.role == Role::Primary {
                // Only the report survives on a shared pad. The pen drives the gesture.
                if let Some(scrub) = self.scrub.as_ref()
                    && Some(&scrub.identity) == shared.as_ref()
                {
                    down.role = Role::Report {
                        identity: scrub.identity.clone(),
                        moved: scrub.moved,
                    };
                    self.scrub = None;
                }
                if self.gesture.holding {
                    // End at the previous detent, even if the finger reached a dismissal point.
                    if let Some(identity) = self.gesture.drag.take()
                        && let Some(release) = self.drag.resume(&identity)
                    {
                        self.drag_dispatch(&identity, "end", release.index, 0.0, None);
                        effects.push(Effect::Dispatch);
                    }
                    self.gesture.holding = false;
                }
                let cancel = Pointer {
                    phase: PointerPhase::Cancel,
                    id: down.source,
                    kind: down.kind,
                    x: down.at[0],
                    y: down.at[1],
                    ..Pointer::default()
                };
                effects.extend(self.primary(cancel, down.id, page).1);
                self.gesture = Gesture::default();
            }
            if let Role::Report { identity, .. } = &down.role {
                if Some(identity) == shared.as_ref() {
                    self.pointers.push(down);
                } else if self.cancel_report(&down) {
                    effects.push(Effect::Dispatch);
                }
            }
        }
        effects
    }

    fn pointer_down(&mut self, event: Pointer, page: PageTicket) -> (bool, Vec<Effect>) {
        let pen = event.kind == PointerKind::Pen;
        let pen_down = self.pen_down();
        // Remember both sides before takeover removes the finger from the page.
        if pen || (event.kind == PointerKind::Touch && pen_down) {
            let other = if pen {
                PointerKind::Touch
            } else {
                PointerKind::Pen
            };
            self.pen_claim.extend(
                self.pointers
                    .iter()
                    .filter(|down| down.kind == other)
                    .map(|down| down.source),
            );
            if !self.pen_claim.is_empty() {
                self.pen_claim.insert(event.id);
            }
        }
        let mut effects = if pen && !pen_down {
            self.pen_takeover(&event, page)
        } else {
            Vec::new()
        };
        let Some(id) = self.free_id() else {
            return (false, effects);
        };
        let mut down = Down {
            source: event.id,
            kind: event.kind,
            button: event.button,
            id,
            role: Role::Primary,
            down: [event.x, event.y],
            at: [event.x, event.y],
            time: self.clock,
        };
        if event.button == PointerButton::Middle {
            let Some(frame) = self.frame.as_ref().filter(|_| !self.inert) else {
                return (false, effects);
            };
            let point = self.logical(event.x, event.y);
            let Some(index) = scrub::observer_for(frame, point, event.button) else {
                return (false, effects);
            };
            let node = &frame.nodes[index];
            if !node.multi_pointer && self.followed(&node.identity) {
                return (false, effects);
            }
            let identity = node.identity.to_string();
            down.role = Role::Report {
                identity: identity.clone(),
                moved: false,
            };
            self.pointers.push(down);
            if self.pointer_report(&identity, "down", point, Detail::of(&event, id)) {
                effects.push(Effect::Dispatch);
            }
            return (true, effects);
        }
        // A finger left over from a pinch keeps scrolls and drags off until every finger lifts.
        if self.pointers.is_empty()
            || (pen && !self.pointers.iter().any(|down| down.role == Role::Primary))
        {
            self.pointers.push(down);
            let (handled, more) = self.primary(event, id, page);
            effects.extend(more);
            return (pen || handled, effects);
        }
        if event.kind == PointerKind::Touch && pen_down {
            if let Some(identity) = self.shared_pen_pad(&event) {
                down.role = Role::Report {
                    identity: identity.clone(),
                    moved: false,
                };
                self.pointers.push(down);
                let point = self.logical(event.x, event.y);
                if self.pointer_report(&identity, "down", point, Detail::of(&event, id)) {
                    effects.push(Effect::Dispatch);
                }
            }
            return (true, effects);
        }
        // A second finger before the long-press timer fires stops it.
        if !self.gesture.long_pressed {
            effects.push(Effect::CancelLongPress);
        }
        down.role = Role::Ignored;
        let frame = self.frame.clone().filter(|_| !self.inert);
        if !pen && self.pinch.is_some() {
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
                .find(|down| down.role == Role::Primary && down.kind != PointerKind::Pen)
                .map(|down| {
                    (
                        down.source,
                        down.at,
                        self.logical(down.down[0], down.down[1]),
                        down.time,
                    )
                });
            let hit = primary
                .filter(|_| event.kind == PointerKind::Touch)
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
            && event.kind != PointerKind::Pen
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

    pub(super) fn cancel_report(&mut self, down: &Down) -> bool {
        let Role::Report { identity, .. } = &down.role else {
            return false;
        };
        let point = self.logical(down.at[0], down.at[1]);
        let detail = Detail {
            id: down.id,
            kind: Some(down.kind),
            button: down.button,
            ..Detail::default()
        };
        self.pointer_report(identity, "cancel", point, detail)
    }

    /// Every later pointer's report ends with `cancel` and the table empties.
    pub(super) fn cancel_pointers(&mut self) -> bool {
        let mut reported = false;
        for down in std::mem::take(&mut self.pointers) {
            reported |= self.cancel_report(&down);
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
            let middle = self.pointers[index].button == PointerButton::Middle;
            if keeps(identity, |node| node.on_pointer_event.is_some())
                && (!middle || keeps(identity, |node| node.middle_button))
            {
                continue;
            }
            let down = self.pointers[index].clone();
            self.pointers[index].role = Role::Ignored;
            reported |= self.cancel_report(&down);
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
