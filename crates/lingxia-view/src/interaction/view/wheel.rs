use super::*;

/// Where a wheel or trackpad event sits in its gesture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelPhase {
    /// A mouse wheel notch: no gesture around it.
    Discrete,
    Began,
    Changed,
    Ended,
    /// The platform's inertia after the fingers lift.
    Momentum,
}

/// Device-pixel wheel input. `precise` deltas are pixels the content moves with, AppKit's sign:
/// positive moves the content down or right, scrolling toward the top or left. Otherwise they
/// count notches, with the same sign.
#[derive(Clone, Copy, Debug)]
pub struct Wheel {
    pub x: f32,
    pub y: f32,
    pub dx: f32,
    pub dy: f32,
    pub precise: bool,
    pub phase: WheelPhase,
    pub modifiers: Modifiers,
    /// The system turned a touchpad pinch into this Ctrl + wheel (Windows: the flag is set and
    /// the key is not held), so the pinch reports `trackpad`.
    pub touchpad_pinch: bool,
}

/// A trackpad pinch at a device-pixel point; `scale` is the factor since the previous event
/// (`1 + magnification` on AppKit). Only `Began`, `Changed` and `Ended` are meaningful.
#[derive(Clone, Copy, Debug)]
pub struct Magnify {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub phase: WheelPhase,
}

/// Logical pixels one wheel notch scrolls when the platform gives no pixel distance.
pub const NOTCH: f32 = 3.0 * 16.0;

/// How long after its last event a wheel gesture without phases (notches) ends.
pub const WHEEL_IDLE: std::time::Duration = std::time::Duration::from_millis(150);

/// An `onWheel` element holding the current wheel gesture.
#[derive(Clone, Debug)]
pub(super) struct WheelLatch {
    identity: String,
}

/// The least momentum speed, logical px/s, that carries a swiped `drag` element a point on.
const TRACKPAD_FLING: f32 = 50.0;
/// How far back a swipe's movement counts toward its speed.
const VELOCITY_WINDOW: std::time::Duration = std::time::Duration::from_millis(100);

/// A `drag` element a trackpad swipe holds.
#[derive(Clone, Debug)]
pub(super) struct WheelDrag {
    identity: String,
    axis: ScrollAxis,
    /// The fingers' speed when they lifted, logical px/s.
    lifted: Option<f32>,
    /// Let go: the rest of the gesture's momentum is the fling's and moves nothing.
    released: bool,
    /// Recent movement along the axis: input clock, logical px.
    samples: Vec<(std::time::Duration, f32)>,
}

impl WheelDrag {
    fn record(&mut self, at: std::time::Duration, delta: f32) {
        self.samples
            .retain(|(then, _)| at.saturating_sub(*then) <= VELOCITY_WINDOW);
        self.samples.push((at, delta));
    }

    /// Logical px/s over the samples at most [`VELOCITY_WINDOW`] before `now`.
    fn velocity(&self, now: std::time::Duration) -> f32 {
        let recent: Vec<_> = self
            .samples
            .iter()
            .filter(|(at, _)| now.saturating_sub(*at) <= VELOCITY_WINDOW)
            .collect();
        let [first, rest @ ..] = recent.as_slice() else {
            return 0.0;
        };
        let Some(last) = rest.last() else {
            return 0.0;
        };
        let span = last.0.saturating_sub(first.0).as_secs_f32();
        if span <= 0.0 {
            return 0.0;
        }
        rest.iter().map(|(_, delta)| delta).sum::<f32>() / span
    }
}

impl ViewInteraction {
    /// Whether something under a device-pixel point keeps vertical movement toward
    /// `direction`: a platform pull-to-refresh, touch or wheel, arms only when not.
    pub fn can_scroll_vertically_at(&self, x: f32, y: f32, direction: i32) -> bool {
        self.keeps_at(x, y, direction, ScrollAxis::Vertical)
    }

    /// Whether something under a device-pixel point keeps horizontal movement toward
    /// `direction`: a host back swipe outside the system's edge zone yields when so.
    pub fn can_scroll_horizontally_at(&self, x: f32, y: f32, direction: i32) -> bool {
        self.keeps_at(x, y, direction, ScrollAxis::Horizontal)
    }

    /// A pinch, or a pen down beside other contacts: no host gesture starts in the middle of one.
    pub fn holds_touches(&self) -> bool {
        self.touch_pinch() || !self.pen_claim.is_empty()
    }

    /// A scroll that can move, an `onWheel` or `onPointer` element that keeps the axis, or a
    /// pinch or overlapping pen and touch contacts.
    fn keeps_at(&self, x: f32, y: f32, direction: i32, axis: ScrollAxis) -> bool {
        let Some(frame) = self.frame.as_ref() else {
            return false;
        };
        let point = self.logical(x, y);
        let horizontal = axis == ScrollAxis::Horizontal;
        let hit = frame.scroll_hit(point);
        self.scroll.can_scroll(hit.as_deref(), direction, axis)
            || frame.wheel_hit(point, horizontal).is_some()
            || super::scrub::observer(frame, point).is_some_and(|index| {
                frame.nodes[index]
                    .on_pointer_event
                    .is_some_and(|(_, keeps)| keeps[usize::from(!horizontal)])
            })
            || self.holds_touches()
    }

    /// Scrolls the region under the gesture's start, or reports to the `onWheel` element there;
    /// the whole gesture, momentum included, stays where it began. Ctrl + wheel over an `onPinch`
    /// element is a pinch. Returns whether anything took it.
    pub fn wheel(&mut self, mut event: Wheel) -> (bool, Vec<Effect>) {
        // Shift turns a plain wheel sideways where the platform did not.
        if event.modifiers.shift && !event.precise && event.dx == 0.0 {
            (event.dx, event.dy) = (event.dy, 0.0);
        }
        if self.inert
            || ![event.x, event.y, event.dx, event.dy]
                .iter()
                .all(|v| v.is_finite())
        {
            return (false, Vec::new());
        }
        let Some(frame) = self.frame.clone() else {
            return (false, Vec::new());
        };
        let scale = self.scale();
        let points = |delta: f32| {
            if event.precise {
                delta / scale
            } else {
                delta * NOTCH
            }
        };
        let zoomed = self.wheel_zoom(&event, points(event.dy));
        let (taken, effects) = if zoomed {
            (true, vec![Effect::Dispatch])
        } else {
            self.wheel_gesture(&frame, event, points)
        };
        // Every event keeps the gesture open, a lift's too, since a glide may follow;
        // [`Self::wheel_idle`] ends it once quiet.
        self.wheel_serial += 1;
        self.wheel_open = Some(self.wheel_serial);
        (taken, effects)
    }

    fn wheel_gesture(
        &mut self,
        frame: &PresentedFrame,
        mut event: Wheel,
        points: impl Fn(f32) -> f32,
    ) -> (bool, Vec<Effect>) {
        // Fingers resting on a trackpad (AppKit's mayBegin) begin without movement, so without
        // an axis or a direction: the swipe's first movement chooses what takes it.
        let still = event.dx == 0.0 && event.dy == 0.0;
        if event.phase == WheelPhase::Began && still {
            let effects = self.wheel_end();
            self.wheel_target = None;
            self.wheel_unaimed = true;
            return (false, effects);
        }
        if self.wheel_unaimed && !still {
            self.wheel_unaimed = false;
            if event.phase == WheelPhase::Changed {
                event.phase = WheelPhase::Began;
            }
        }
        let axis = if event.dx.abs() > event.dy.abs() {
            ScrollAxis::Horizontal
        } else {
            ScrollAxis::Vertical
        };
        // A notch continues an open notch gesture; a trackpad's Began always starts afresh.
        let fresh = event.phase == WheelPhase::Began
            || (event.phase == WheelPhase::Discrete && self.wheel_open.is_none());
        if fresh
            || (self.wheel_target.is_none()
                && self.wheel_latch.is_none()
                && self.wheel_drag.is_none())
        {
            let mut effects = self.wheel_end();
            let point = self.logical(event.x, event.y);
            let hit = frame.scroll_hit(point);
            self.wheel_target = self.scroll.target_for_axis(hit.as_deref(), axis);
            // The innermost of the scroll on the axis and an `onWheel` element keeping it wins.
            let element = frame
                .wheel_hit(point, axis == ScrollAxis::Horizontal)
                .filter(|&index| {
                    let region = self.wheel_target.as_deref().and_then(|region| {
                        frame
                            .nodes
                            .iter()
                            .find(|node| node.scroll.as_ref().is_some_and(|s| s.id == region))
                    });
                    region.is_none_or(|region| frame::descends(&frame.nodes[index], region))
                });
            if let Some(identity) = self.swipe_drag(frame, &event, axis, point, hit.as_deref()) {
                self.wheel_target = None;
                self.drag.hold(&identity);
                self.drag_dispatch(&identity, "start", 0, 0.0, None);
                self.wheel_drag = Some(WheelDrag {
                    identity,
                    axis,
                    lifted: None,
                    released: false,
                    samples: Vec::new(),
                });
                effects.push(Effect::Dispatch);
                let (taken, more) = self.wheel_drag_event(event, points);
                effects.extend(more);
                return (taken, effects);
            }
            if let Some(index) = element {
                self.wheel_target = None;
                let identity = frame.nodes[index].identity.to_string();
                self.wheel_latch = Some(WheelLatch {
                    identity: identity.clone(),
                });
                self.wheel_report(&identity, "start", &event, [0.0; 2]);
                effects.push(Effect::Dispatch);
            }
            let (taken, more) = if self.wheel_latch.is_some() {
                self.wheel_element(event, [points(event.dx), points(event.dy)])
            } else {
                self.wheel_scroll(event)
            };
            effects.extend(more);
            return (taken, effects);
        }
        if self.wheel_drag.is_some() {
            return self.wheel_drag_event(event, points);
        }
        if self.wheel_latch.is_some() {
            return self.wheel_element(event, [points(event.dx), points(event.dy)]);
        }
        self.wheel_scroll(event)
    }

    /// The `drag` element a trackpad swipe starting here takes: one on the swipe's axis, unless
    /// a scroll that can still move that way or an `onWheel` element lies inside it. A notch
    /// never drags.
    fn swipe_drag(
        &self,
        frame: &PresentedFrame,
        event: &Wheel,
        axis: ScrollAxis,
        point: [f32; 2],
        hit: Option<&str>,
    ) -> Option<String> {
        let along = match axis {
            ScrollAxis::Horizontal => event.dx,
            ScrollAxis::Vertical => event.dy,
        };
        if !event.precise
            || !matches!(event.phase, WheelPhase::Began | WheelPhase::Changed)
            || along == 0.0
        {
            return None;
        }
        let identity = self.drag.hit_on(frame, point, axis)?;
        let element = &frame.nodes[frame.index_of(&identity)?];
        let inside = |index: usize| frame::descends(&frame.nodes[index], element);
        let region_node = |region: &str| {
            frame
                .nodes
                .iter()
                .position(|node| node.scroll.as_ref().is_some_and(|s| s.id == region))
        };
        // A positive delta moves the content down or right: a scroll toward its start.
        let direction = if along > 0.0 { -1 } else { 1 };
        let scrolls = self
            .scroll
            .movable_toward(hit, direction, axis)
            .and_then(region_node)
            .is_some_and(inside);
        // An `overscroll-contain` scroll inside keeps the swipe even at its edge, as for a finger.
        let contained = self
            .scroll
            .target_for_axis(hit, axis)
            .filter(|region| self.scroll.contains_region(region))
            .and_then(|region| region_node(&region))
            .is_some_and(inside);
        let wheels = frame
            .wheel_hit(point, axis == ScrollAxis::Horizontal)
            .is_some_and(inside);
        (!scrolls && !contained && !wheels).then_some(identity)
    }

    /// One event of a swipe holding a `drag` element. The fingers move it; the first momentum
    /// event lets it go with the swipe's speed as its fling, and swallows the rest.
    fn wheel_drag_event(
        &mut self,
        event: Wheel,
        points: impl Fn(f32) -> f32,
    ) -> (bool, Vec<Effect>) {
        let now = self.clock;
        let Some(drag) = self.wheel_drag.as_mut() else {
            return (false, Vec::new());
        };
        if drag.released {
            return (true, Vec::new());
        }
        let delta = points(match drag.axis {
            ScrollAxis::Horizontal => event.dx,
            ScrollAxis::Vertical => event.dy,
        });
        match event.phase {
            WheelPhase::Ended => {
                if drag.lifted.is_none() {
                    drag.lifted = Some(drag.velocity(now));
                }
                (true, Vec::new())
            }
            WheelPhase::Momentum => {
                drag.record(now, delta);
                let velocity = drag.velocity(now);
                let effects = if self.wheel_drag_release(velocity, TRACKPAD_FLING) {
                    vec![Effect::Dispatch]
                } else {
                    Vec::new()
                };
                (true, effects)
            }
            _ => {
                drag.record(now, delta);
                let identity = drag.identity.clone();
                let effects = if self.drag.drag_by(&identity, delta) {
                    vec![Effect::Redraw]
                } else {
                    Vec::new()
                };
                (true, effects)
            }
        }
    }

    /// Lets the swiped `drag` element go once; true when its `end` was reported.
    fn wheel_drag_release(&mut self, velocity: f32, fling: f32) -> bool {
        let Some(drag) = self.wheel_drag.as_mut().filter(|drag| !drag.released) else {
            return false;
        };
        drag.released = true;
        let identity = drag.identity.clone();
        let Some(release) = self.drag.release(&identity, velocity, fling) else {
            return false;
        };
        self.drag_dispatch(&identity, "end", release.index, velocity, None);
        true
    }

    /// A trackpad swipe holds `identity`: its spring waits for the release.
    pub(super) fn wheel_drag_held(&self, identity: &str) -> bool {
        self.wheel_drag
            .as_ref()
            .is_some_and(|drag| !drag.released && drag.identity == identity)
    }

    /// One event of a latched `onWheel` gesture; its end comes from [`Self::wheel_idle`].
    fn wheel_element(&mut self, event: Wheel, [dx, dy]: [f32; 2]) -> (bool, Vec<Effect>) {
        let Some(identity) = self
            .wheel_latch
            .as_ref()
            .map(|latch| latch.identity.clone())
        else {
            return (false, Vec::new());
        };
        if event.phase == WheelPhase::Ended || (dx == 0.0 && dy == 0.0) {
            return (true, Vec::new());
        }
        // The page hears where a scroll would move: positive toward the bottom and the right.
        let reported = self.wheel_report(&identity, "move", &event, [-dx, -dy]);
        (
            true,
            if reported {
                vec![Effect::Dispatch]
            } else {
                Vec::new()
            },
        )
    }

    /// Queues one `WheelEvent` for the element `identity`.
    fn wheel_report(
        &mut self,
        identity: &str,
        phase: &'static str,
        event: &Wheel,
        delta: [f32; 2],
    ) -> bool {
        let point = self.logical(event.x, event.y);
        let stamp = self.stamp;
        let Some(frame) = self.frame.as_ref() else {
            return false;
        };
        let Some(node) = frame.index_of(identity).map(|index| &frame.nodes[index]) else {
            return false;
        };
        let Some((handle, keeps)) = node.on_wheel_event else {
            return false;
        };
        let [x, y] = node.content_point(point);
        let [_, _, width, height] = node.content_box;
        self.dispatches.push(Dispatch::WheelEvent {
            commit: frame.commit,
            handle,
            identity: identity.to_owned(),
            event: WheelReport {
                phase,
                x,
                y,
                page_x: point[0],
                page_y: point[1],
                width,
                height,
                // An axis the element does not keep is left to the page.
                dx: if keeps[0] { delta[0] } else { 0.0 },
                dy: if keeps[1] { delta[1] } else { 0.0 },
                momentum: event.phase == WheelPhase::Momentum,
                shift: event.modifiers.shift,
                alt: event.modifiers.alt,
                meta: event.modifiers.meta,
                ctrl: event.modifiers.ctrl,
                time_stamp: stamp,
            },
        });
        true
    }

    /// Ends the open `onWheel` gesture or wheel pinch, if any.
    pub(super) fn wheel_end(&mut self) -> Vec<Effect> {
        self.wheel_open = None;
        let mut ended = self.pinch_finish(true);
        // A swipe that ends without momentum has no fling: the element settles where it points.
        if let Some(drag) = self.wheel_drag.as_ref() {
            let velocity = drag.lifted.unwrap_or_else(|| drag.velocity(self.clock));
            ended |= self.wheel_drag_release(velocity, f32::INFINITY);
            self.wheel_drag = None;
        }
        if let Some(latch) = self.wheel_latch.take() {
            let at = Wheel {
                x: 0.0,
                y: 0.0,
                dx: 0.0,
                dy: 0.0,
                precise: true,
                phase: WheelPhase::Ended,
                modifiers: Modifiers::default(),
                touchpad_pinch: false,
            };
            ended |= self.wheel_end_report(&latch.identity, &at);
        }
        if ended {
            vec![Effect::Dispatch]
        } else {
            Vec::new()
        }
    }

    /// `end` at the element's last reported place: the element's centre is good enough, since
    /// an `end` carries no movement.
    fn wheel_end_report(&mut self, identity: &str, at: &Wheel) -> bool {
        let Some(frame) = self.frame.clone() else {
            return false;
        };
        let Some(node) = frame.index_of(identity).map(|index| &frame.nodes[index]) else {
            return false;
        };
        let scale = self.scale();
        let centre = Wheel {
            x: (node.bounds[0] + node.bounds[2] / 2.0) * scale,
            y: (node.bounds[1] + node.bounds[3] / 2.0) * scale,
            ..*at
        };
        self.wheel_report(identity, "end", &centre, [0.0; 2])
    }

    /// The open wheel gesture that `serial` named had no event for [`WHEEL_IDLE`]: it ends.
    pub fn wheel_idle(&mut self, serial: u64) -> Vec<Effect> {
        if self.wheel_open != Some(serial) {
            return Vec::new();
        }
        self.wheel_end()
    }

    /// The serial of an open wheel gesture that ends after [`WHEEL_IDLE`] without events.
    pub fn wheel_open(&self) -> Option<u64> {
        self.wheel_open
    }

    /// The scroll path: the region under the gesture's start moves.
    fn wheel_scroll(&mut self, event: Wheel) -> (bool, Vec<Effect>) {
        let axis = if event.dx.abs() > event.dy.abs() {
            ScrollAxis::Horizontal
        } else {
            ScrollAxis::Vertical
        };
        if event.phase == WheelPhase::Discrete || self.wheel_target.is_none() {
            let Some(frame) = self.frame.clone() else {
                return (false, Vec::new());
            };
            let point = self.logical(event.x, event.y);
            let hit = frame.scroll_hit(point);
            self.wheel_target = self.scroll.target_for_axis(hit.as_deref(), axis);
        }
        let fresh = matches!(event.phase, WheelPhase::Began | WheelPhase::Discrete);
        let Some(target) = self.wheel_target.clone() else {
            return (false, Vec::new());
        };
        let along = match self.scroll.axis(&target) {
            ScrollAxis::Horizontal => event.dx,
            ScrollAxis::Vertical => event.dy,
        };
        let scale = self.scale();
        let distance = if event.precise {
            along / scale
        } else {
            along * NOTCH
        };
        if event.phase == WheelPhase::Ended {
            // Momentum may follow and keeps the latch; a new Began replaces it.
            return (true, Vec::new());
        }
        if fresh {
            self.scroll.wheel_began(&target);
        }
        // A paging region moves one page per swipe, as a platform pager does.
        if event.phase == WheelPhase::Momentum && self.scroll.snap_stop(&target) {
            return (true, Vec::new());
        }
        // Momentum stays on the latched region, as a platform scroll view's does: a list
        // that reaches its end stops there instead of handing the glide to the page.
        let moved = distance != 0.0
            && if event.phase == WheelPhase::Momentum {
                self.scroll.drag_region(&target, -distance) != 0.0
            } else {
                self.scroll.drag_by(&target, -distance)
            };
        let mut effects = Vec::new();
        if moved {
            effects.push(Effect::Redraw);
        }
        if event.phase == WheelPhase::Discrete {
            self.wheel_target = None;
        }
        (moved, effects)
    }

    /// Arrows (a notch) and Page Up/Down (the element's height) on a focused element with
    /// `onPinch` and `onWheel`, or a reader's scroll action: one `start`, `move`, `end`.
    /// `delta` is in the page's sign, positive toward the bottom and the right.
    pub(super) fn wheel_step(&mut self, index: usize, delta: [f32; 2]) -> Vec<Effect> {
        let Some(node) = self.frame.as_ref().and_then(|frame| frame.node(index)) else {
            return Vec::new();
        };
        if node.on_wheel_event.is_none() || self.wheel_latch.is_some() {
            return Vec::new();
        }
        let identity = node.identity.to_string();
        let scale = self.scale();
        // At the element's centre, in device pixels as a wheel event is.
        let at = Wheel {
            x: (node.bounds[0] + node.bounds[2] / 2.0) * scale,
            y: (node.bounds[1] + node.bounds[3] / 2.0) * scale,
            dx: 0.0,
            dy: 0.0,
            precise: true,
            phase: WheelPhase::Discrete,
            modifiers: Modifiers::default(),
            touchpad_pinch: false,
        };
        let mut sent = self.wheel_report(&identity, "start", &at, [0.0; 2]);
        sent &= self.wheel_report(&identity, "move", &at, delta);
        sent &= self.wheel_end_report(&identity, &at);
        if sent {
            vec![Effect::Dispatch]
        } else {
            Vec::new()
        }
    }

    /// The step a key or reader action scrolls a focused `onWheel` element by.
    pub(super) fn wheel_key_delta(&self, index: usize, key: super::Key) -> Option<[f32; 2]> {
        let node = self.frame.as_ref()?.node(index)?;
        let height = node.content_box[3];
        Some(match key {
            super::Key::Up => [0.0, -NOTCH],
            super::Key::Down => [0.0, NOTCH],
            super::Key::Left => [-NOTCH, 0.0],
            super::Key::Right => [NOTCH, 0.0],
            super::Key::PageUp => [0.0, -height],
            super::Key::PageDown => [0.0, height],
            _ => return None,
        })
    }
}
