//! `onPinch`: one zoom gesture from every source. Fingers, a trackpad's magnify, Ctrl + wheel,
//! the `+` and `-` keys and the assistive zoom actions all report `start`, `move`s, then `end`
//! or `cancel`; `scale` is the factor since the previous event.
use super::pointers::Role;
use super::*;

/// What drives a pinch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    Touch,
    /// A trackpad's magnify gesture.
    Magnify,
    /// Ctrl + wheel; `trackpad` when the system made it from a touchpad pinch.
    Wheel {
        trackpad: bool,
    },
}

impl Source {
    fn name(self) -> &'static str {
        match self {
            Self::Touch => "touch",
            Self::Magnify | Self::Wheel { trackpad: true } => "trackpad",
            Self::Wheel { trackpad: false } => "mouse",
        }
    }

    fn wheel(self) -> bool {
        matches!(self, Self::Wheel { .. })
    }
}

#[derive(Clone, Debug)]
pub(super) struct Pinch {
    pub(super) identity: String,
    source: Source,
    /// Fingers by platform id: where each joined, and where it is, in device pixels.
    fingers: Vec<(u64, [f32; 2], [f32; 2])>,
    /// `start` was sent: a finger passed the slop, or a wheel or trackpad began.
    started: bool,
    slop: f32,
    /// The logical centre and the fingers' mean device-pixel distance from it at the last report.
    centre: [f32; 2],
    span: f32,
}

/// The factor one zoom step sends: a `+` press, an assistive zoom action, or a Ctrl + wheel
/// notch (48 points) away from the user. `-` and a notch toward the user divide by it.
pub(super) const ZOOM_STEP: f32 = 1.2;

/// Whether Cmd + wheel zooms as Ctrl + wheel does: what Mac users try first.
pub(super) const META_WHEEL_ZOOMS: bool = cfg!(target_vendor = "apple");

/// The centre of device-pixel points and their mean distance from it.
fn shape(points: impl Iterator<Item = [f32; 2]> + Clone) -> ([f32; 2], f32) {
    let count = points.clone().count().max(1) as f32;
    let sum = points
        .clone()
        .fold([0.0, 0.0], |sum, p| [sum[0] + p[0], sum[1] + p[1]]);
    let centre = [sum[0] / count, sum[1] / count];
    let span = points
        .map(|p| (p[0] - centre[0]).hypot(p[1] - centre[1]))
        .sum::<f32>()
        / count;
    (centre, span)
}

impl ViewInteraction {
    /// Fingers are pinching.
    pub(super) fn touch_pinch(&self) -> bool {
        self.pinch
            .as_ref()
            .is_some_and(|pinch| pinch.source == Source::Touch)
    }

    /// Queues one `PinchEvent` on the pinch's element at logical `centre`.
    #[allow(clippy::too_many_arguments)]
    fn pinch_report(
        &mut self,
        identity: &str,
        phase: &'static str,
        centre: [f32; 2],
        previous: [f32; 2],
        scale: f32,
        pointer: &'static str,
        velocity: Option<[f32; 2]>,
    ) -> bool {
        let stamp = self.stamp;
        let Some(frame) = self.frame.as_ref() else {
            return false;
        };
        let Some(node) = frame.index_of(identity).map(|index| &frame.nodes[index]) else {
            return false;
        };
        let Some(handle) = node.on_pinch_event else {
            return false;
        };
        let [x, y] = node.content_point(centre);
        let [px, py] = node.content_point(previous);
        let [_, _, width, height] = node.content_box;
        let event = PinchReport {
            phase,
            x,
            y,
            page_x: centre[0],
            page_y: centre[1],
            width,
            height,
            scale: if phase == "move" { scale } else { 1.0 },
            dx: if phase == "move" { x - px } else { 0.0 },
            dy: if phase == "move" { y - py } else { 0.0 },
            pointer,
            velocity_x: velocity.map(|v| v[0]),
            velocity_y: velocity.map(|v| v[1]),
            time_stamp: stamp,
        };
        self.dispatches.push(Dispatch::PinchEvent {
            commit: frame.commit,
            handle,
            identity: identity.to_owned(),
            event,
        });
        true
    }

    /// Two fingers landed in the `onPinch` element `index`: the pinch is recognised. The first
    /// finger's press, long press, slider, drag and report end; nothing scrolls under it.
    pub(super) fn pinch_begin(
        &mut self,
        frame: &PresentedFrame,
        index: usize,
        fingers: [(u64, [f32; 2]); 2],
        slop: f32,
    ) -> Vec<Effect> {
        let mut effects = self.cancel_press();
        self.slider.cancel();
        effects.extend(self.sync_slider_press());
        if let Some(identity) = self.gesture.drag.clone()
            && !self.gesture.holding
        {
            self.drag.resume(&identity);
        }
        let identity = frame.nodes[index].identity.to_string();
        let mut reported = self.scrub_cancel();
        // Reports inside the content that moves end; one elsewhere keeps its finger.
        let inside = |own: &str| {
            own == identity
                || (own.len() > identity.len()
                    && own.starts_with(&*identity)
                    && own.as_bytes()[identity.len()] == b'/')
        };
        let ended: Vec<(String, u8, [f32; 2])> = self
            .pointers
            .iter_mut()
            .filter_map(|down| match &down.role {
                Role::Report { identity: own, .. } if inside(own) => {
                    let report = (own.clone(), down.id, down.at);
                    down.role = Role::Ignored;
                    Some(report)
                }
                _ => None,
            })
            .collect();
        for (own, id, at) in ended {
            let point = self.logical(at[0], at[1]);
            let detail = super::scrub::Detail {
                id,
                kind: Some(PointerKind::Touch),
                ..Default::default()
            };
            reported |= self.pointer_report(&own, "cancel", point, detail);
        }
        if reported {
            effects.push(Effect::Dispatch);
        }
        let down = self.gesture.down;
        self.gesture = Gesture {
            down,
            touching: true,
            moved: true,
            ..Gesture::default()
        };
        for down in &mut self.pointers {
            if down.role == Role::Primary {
                down.role = Role::Pinch;
            }
        }
        let (centre, span) = shape(fingers.iter().map(|(_, at)| *at));
        self.pinch = Some(Pinch {
            identity,
            source: Source::Touch,
            fingers: fingers.iter().map(|&(id, at)| (id, at, at)).collect(),
            started: false,
            slop,
            centre: self.logical(centre[0], centre[1]),
            span,
        });
        effects.push(Effect::Claim { exclusive: true });
        effects
    }

    /// Re-measures from the fingers as they are, so a finger arriving or leaving moves nothing.
    fn pinch_rebase(&mut self) {
        let scale = self.scale();
        if let Some(pinch) = self.pinch.as_mut() {
            let (centre, span) = shape(pinch.fingers.iter().map(|finger| finger.2));
            pinch.centre = [centre[0] / scale, centre[1] / scale];
            pinch.span = if pinch.fingers.len() > 1 { span } else { 0.0 };
        }
    }

    /// Reports the fingers' movement since the last report, once the pinch started. Nothing is
    /// dropped: the product of the scales is the last span over the first, the sum of `dx` the
    /// centre's whole travel.
    fn pinch_move(&mut self) -> bool {
        let scale = self.scale();
        let Some(pinch) = self.pinch.as_mut().filter(|pinch| pinch.started) else {
            return false;
        };
        let (centre, span) = shape(pinch.fingers.iter().map(|finger| finger.2));
        let centre = [centre[0] / scale, centre[1] / scale];
        let factor = if pinch.span > 0.0 && span > 0.0 {
            span / pinch.span
        } else {
            1.0
        };
        let previous = pinch.centre;
        if factor == 1.0 && previous == centre {
            return false;
        }
        pinch.centre = centre;
        pinch.span = span;
        let identity = pinch.identity.clone();
        self.pinch_report(&identity, "move", centre, previous, factor, "touch", None)
    }

    /// A further finger joins the pinch: what moved so far is reported, then it re-bases.
    pub(super) fn pinch_join(&mut self, event: Pointer) -> Vec<Effect> {
        let reported = self.pinch_move();
        let Some(pinch) = self.pinch.as_mut() else {
            return Vec::new();
        };
        let at = [event.x, event.y];
        pinch.fingers.push((event.id, at, at));
        self.pinch_rebase();
        if reported {
            vec![Effect::Dispatch]
        } else {
            Vec::new()
        }
    }

    /// A finger of the pinch moved, lifted or was cancelled.
    pub(super) fn pinch_pointer(&mut self, event: Pointer) -> Vec<Effect> {
        let Some(pinch) = self.pinch.as_mut() else {
            return Vec::new();
        };
        if let Some(finger) = pinch.fingers.iter_mut().find(|finger| finger.0 == event.id) {
            finger.2 = [event.x, event.y];
        }
        let mut effects = Vec::new();
        match event.phase {
            PointerPhase::Down | PointerPhase::Move => {
                if !pinch.started {
                    let past = pinch.fingers.iter().any(|(_, from, now)| {
                        (now[0] - from[0]).abs().max((now[1] - from[1]).abs()) > pinch.slop
                    });
                    if !past {
                        return effects;
                    }
                    // The baseline stays where the fingers landed, so the slop is not lost.
                    pinch.started = true;
                    let (identity, centre) = (pinch.identity.clone(), pinch.centre);
                    if self.pinch_report(&identity, "start", centre, centre, 1.0, "touch", None) {
                        effects.push(Effect::Dispatch);
                    }
                }
                if self.pinch_move() {
                    effects.push(Effect::Dispatch);
                }
            }
            PointerPhase::Up => {
                if self.pinch_move() {
                    effects.push(Effect::Dispatch);
                }
                let Some(pinch) = self.pinch.as_mut() else {
                    return effects;
                };
                pinch.fingers.retain(|finger| finger.0 != event.id);
                if pinch.fingers.len() >= 2 {
                    self.pinch_rebase();
                    return effects;
                }
                // `onPinch` is two fingers or more: the pinch ends, and a finger that stays is
                // one pointer again.
                effects.extend(self.pinch_end(&event));
            }
            PointerPhase::Cancel => {
                if self.pinch_cancel() {
                    effects.push(Effect::Dispatch);
                }
                effects.push(Effect::Claim { exclusive: false });
            }
        }
        effects
    }

    /// Fewer than two fingers are left: `end` with the release speed of the finger that lifted.
    /// The one that stays owns its gesture at once and reports to the element's `onPointer`
    /// from where it next moves past the slop, or is ignored until it lifts.
    fn pinch_end(&mut self, lifted: &Pointer) -> Vec<Effect> {
        let Some(pinch) = self.pinch.take() else {
            return Vec::new();
        };
        let mut effects = Vec::new();
        let scale = self.scale();
        let [vx, vy] = lifted.velocity;
        let velocity = (vx.is_finite() && vy.is_finite() && (vx != 0.0 || vy != 0.0))
            .then(|| [vx / scale, vy / scale]);
        if pinch.started
            && self.pinch_report(
                &pinch.identity,
                "end",
                pinch.centre,
                pinch.centre,
                1.0,
                "touch",
                velocity,
            )
        {
            effects.push(Effect::Dispatch);
        }
        self.gesture = Gesture::default();
        let reports = self.frame.as_ref().is_some_and(|frame| {
            frame
                .index_of(&pinch.identity)
                .is_some_and(|index| frame.nodes[index].on_pointer_event.is_some())
        });
        let stayed = self
            .pointers
            .iter_mut()
            .find(|down| down.role == Role::Pinch && down.source != lifted.id);
        if let Some(down) = stayed {
            if reports {
                down.role = Role::Handoff {
                    identity: pinch.identity.clone(),
                };
                down.down = down.at;
                return effects;
            }
            down.role = Role::Ignored;
        }
        effects.push(Effect::Claim { exclusive: false });
        effects
    }

    /// The pinch ends without a release: `cancel` if it started; its other fingers are ignored
    /// until they lift.
    pub(super) fn pinch_cancel(&mut self) -> bool {
        let Some(pinch) = self.pinch.take() else {
            return false;
        };
        for down in &mut self.pointers {
            if down.role == Role::Pinch {
                down.role = Role::Ignored;
            }
        }
        if pinch.source == Source::Touch {
            self.gesture = Gesture::default();
        }
        pinch.started
            && self.pinch_report(
                &pinch.identity,
                "cancel",
                pinch.centre,
                pinch.centre,
                1.0,
                pinch.source.name(),
                None,
            )
    }

    /// One step of a pinch with no fingers (trackpad or wheel) at logical `point`: opens it on the
    /// innermost `onPinch` element there when none is open. False when there is no such element.
    pub(super) fn pinch_step(&mut self, point: [f32; 2], factor: f32, source: Source) -> bool {
        let open = self.pinch.as_ref().is_some_and(|pinch| {
            pinch.source.wheel() == source.wheel() && pinch.source != Source::Touch
        });
        if !open {
            if self.pinch.is_some() {
                return false;
            }
            let Some(frame) = self.frame.clone() else {
                return false;
            };
            let Some(index) = frame.pinch_hit(point, point) else {
                return false;
            };
            let identity = frame.nodes[index].identity.to_string();
            self.pinch = Some(Pinch {
                identity: identity.clone(),
                source,
                fingers: Vec::new(),
                started: true,
                slop: 0.0,
                centre: point,
                span: 0.0,
            });
            self.pinch_report(&identity, "start", point, point, 1.0, source.name(), None);
        }
        let Some(pinch) = self.pinch.as_mut() else {
            return false;
        };
        let (identity, previous) = (pinch.identity.clone(), pinch.centre);
        pinch.centre = point;
        self.pinch_report(
            &identity,
            "move",
            point,
            previous,
            factor,
            source.name(),
            None,
        );
        true
    }

    /// Ends the open wheel pinch (`wheel`) or magnify pinch, if one is.
    pub(super) fn pinch_finish(&mut self, wheel: bool) -> bool {
        if self
            .pinch
            .as_ref()
            .is_none_or(|pinch| pinch.source == Source::Touch || pinch.source.wheel() != wheel)
        {
            return false;
        }
        let pinch = self.pinch.take().unwrap();
        self.pinch_report(
            &pinch.identity,
            "end",
            pinch.centre,
            pinch.centre,
            1.0,
            pinch.source.name(),
            None,
        )
    }

    /// A trackpad pinch at a device-pixel point: a pinch on the innermost `onPinch` element.
    pub fn magnify(&mut self, event: Magnify) -> (bool, Vec<Effect>) {
        if self.inert
            || ![event.x, event.y, event.scale]
                .iter()
                .all(|v| v.is_finite())
            || event.scale <= 0.0
        {
            return (false, Vec::new());
        }
        let point = self.logical(event.x, event.y);
        let taken = match event.phase {
            WheelPhase::Ended => self.pinch_finish(false),
            WheelPhase::Momentum => false,
            WheelPhase::Began => {
                self.pinch_finish(false);
                self.pinch_step(point, event.scale, Source::Magnify)
            }
            WheelPhase::Changed | WheelPhase::Discrete => {
                self.pinch_step(point, event.scale, Source::Magnify)
            }
        };
        let effects = if self.dispatches.is_empty() {
            Vec::new()
        } else {
            vec![Effect::Dispatch]
        };
        (taken, effects)
    }

    /// Ctrl + wheel (Cmd + wheel on Apple) over an `onPinch` element: a pinch at the cursor,
    /// zooming in away from the user. Classified when the wheel gesture starts and held to its
    /// end; it does not coast. False when it is not a zoom, so the wheel scrolls.
    pub(super) fn wheel_zoom(&mut self, event: &Wheel, distance: f32) -> bool {
        let mut open = self
            .pinch
            .as_ref()
            .is_some_and(|pinch| pinch.source.wheel());
        if open && event.phase == WheelPhase::Began {
            self.pinch_finish(true);
            open = false;
        }
        if !open {
            let starts = event.phase == WheelPhase::Began
                || (event.phase == WheelPhase::Discrete && self.wheel_open.is_none());
            let zoom = event.modifiers.ctrl || (META_WHEEL_ZOOMS && event.modifiers.meta);
            if !(starts && zoom) {
                return false;
            }
        }
        match event.phase {
            WheelPhase::Momentum => return true,
            WheelPhase::Ended => {
                self.pinch_finish(true);
                self.wheel_open = None;
                return true;
            }
            _ => {}
        }
        let point = self.logical(event.x, event.y);
        let factor = ZOOM_STEP.powf(distance / wheel::NOTCH);
        let source = Source::Wheel {
            trackpad: event.touchpad_pinch,
        };
        self.pinch_step(point, factor, source)
    }

    /// `+` (or `=`) and `-` on a focused `onPinch` element, or a reader's zoom action: one
    /// `start`, `move`, `end` at the element's centre.
    pub(super) fn zoom_step(&mut self, index: usize, zoom_in: bool) -> Vec<Effect> {
        if self.pinch.is_some() {
            return Vec::new();
        }
        let Some(frame) = self.frame.clone() else {
            return Vec::new();
        };
        let Some(node) = frame.node(index).filter(|node| frame::zoomable(node)) else {
            return Vec::new();
        };
        let identity = node.identity.to_string();
        let centre = [
            node.bounds[0] + node.bounds[2] / 2.0,
            node.bounds[1] + node.bounds[3] / 2.0,
        ];
        let factor = if zoom_in { ZOOM_STEP } else { 1.0 / ZOOM_STEP };
        let mut sent = self.pinch_report(&identity, "start", centre, centre, 1.0, "keyboard", None);
        sent &= self.pinch_report(&identity, "move", centre, centre, factor, "keyboard", None);
        sent &= self.pinch_report(&identity, "end", centre, centre, 1.0, "keyboard", None);
        if sent {
            vec![Effect::Dispatch]
        } else {
            Vec::new()
        }
    }

    /// The focused element or its nearest ancestor with `onPinch`: `+` and `-` bubble to it.
    pub(super) fn zoom_target(frame: &PresentedFrame, index: usize) -> Option<usize> {
        let focused = &*frame.node(index)?.identity;
        frame
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| frame::zoomable(node) && !node.inert)
            .filter(|(_, node)| {
                let own = &*node.identity;
                focused == own
                    || (focused.len() > own.len()
                        && focused.starts_with(own)
                        && focused.as_bytes()[own.len()] == b'/')
            })
            .max_by_key(|(_, node)| node.identity.len())
            .map(|(index, _)| index)
    }
}
