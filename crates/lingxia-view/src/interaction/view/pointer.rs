use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerPhase {
    Down,
    Move,
    Up,
    Cancel,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerKind {
    #[default]
    Touch,
    Pen,
    Mouse,
}

impl PointerKind {
    /// The adapters' wire code: 0 touch, 1 pen, 2 mouse.
    pub fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Pen,
            2 => Self::Mouse,
            _ => Self::Touch,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Touch => "touch",
            Self::Pen => "pen",
            Self::Mouse => "mouse",
        }
    }
}

/// Modifier keys held with a pointer or wheel event. `meta` is Command on Apple, the Windows key
/// elsewhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub alt: bool,
    pub meta: bool,
    pub ctrl: bool,
}

impl Modifiers {
    /// The adapters' wire bits: 1 shift, 2 alt, 4 meta, 8 ctrl.
    pub fn from_bits(bits: u8) -> Self {
        Self {
            shift: bits & 1 != 0,
            alt: bits & 2 != 0,
            meta: bits & 4 != 0,
            ctrl: bits & 8 != 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PointerButton {
    #[default]
    Primary,
    Middle,
}

/// Device-pixel pointer input; velocity is px/s along each axis on release.
#[derive(Clone, Copy, Debug)]
pub struct Pointer {
    pub phase: PointerPhase,
    /// The platform's identifier, stable from this pointer's down to its up or cancel. The core
    /// gives the page its own id (the lowest free of 0 to 9).
    pub id: u64,
    pub kind: PointerKind,
    /// Report the mouse button on every phase. Use Primary for touch, pen or an unknown button.
    pub button: PointerButton,
    pub x: f32,
    pub y: f32,
    /// A pen's pressure in `[0, 1]`; `None` for a finger or a mouse.
    pub pressure: Option<f32>,
    pub modifiers: Modifiers,
    pub slop: f32,
    pub velocity: [f32; 2],
    pub min_fling: f32,
    /// When the platform saw it, on the clock of `PlatformAdapter::now`; `None` stamps it on
    /// arrival. A coalesced sample carries its own time.
    pub time: Option<std::time::Duration>,
}

impl Default for Pointer {
    fn default() -> Self {
        Self {
            phase: PointerPhase::Down,
            id: 0,
            kind: PointerKind::Touch,
            button: PointerButton::Primary,
            x: 0.0,
            y: 0.0,
            pressure: None,
            modifiers: Modifiers::default(),
            slop: 8.0,
            velocity: [0.0; 2],
            min_fling: 50.0,
            time: None,
        }
    }
}

impl ViewInteraction {
    pub(crate) fn selecting_paragraph(&self) -> bool {
        self.gesture.text_click == TextClick::Paragraph
    }

    pub(super) fn select_editor(
        &mut self,
        frame: &PresentedFrame,
        node: &NodeSnapshot,
        to: [f32; 2],
        fresh: bool,
    ) {
        let Some(input) = node.input.as_ref() else {
            return;
        };
        if self.gesture.touching {
            self.gesture.editor_drag = Some((to, input.scroll_offset));
        }
        let extend = self.gesture.pointer.1.shift && input.edit_token.is_some();
        self.dispatches.push(Dispatch::SelectEditor {
            commit: frame.commit,
            identity: node.identity.to_string(),
            from: (fresh && !extend)
                .then(|| self.logical(self.gesture.down[0], self.gesture.down[1])),
            to,
        });
    }

    /// The gesture machine on the first pointer; a gesture it does not consume returns no
    /// effects and `false`.
    pub(super) fn pointer_event(
        &mut self,
        event: Pointer,
        page: PageTicket,
    ) -> (bool, Vec<Effect>) {
        if self.inert {
            return (false, Vec::new());
        }
        let Some(frame) = self.frame.clone() else {
            return (false, Vec::new());
        };
        let point = self.logical(event.x, event.y);
        let mut effects = Vec::new();
        match event.phase {
            PointerPhase::Down => {
                let next_click = self.next_text_click.take();
                self.origin = super::FocusOrigin::Pointer;
                self.slider.cancel();
                self.pending_focus = None;
                // A repetition whose release never arrived ends before a new press starts.
                self.end_repeat(&mut effects);
                effects.extend(self.cancel_press());
                effects.push(Effect::StopFling);
                effects.push(Effect::ClearFocusRing);
                self.keyboard_focus = None;
                let pressed = frame.press_hit(point, self.touch_target);
                // A drag element reached through its touch target takes the drag from there.
                let reached_drag = pressed
                    .filter(|index| !frame::contains(&frame.nodes[*index], point, false))
                    .map(|index| &frame.nodes[index])
                    .filter(|node| node.drag.as_ref().is_some_and(|drag| !drag.ghost))
                    .map(|node| node.identity.to_string());
                self.gesture = Gesture {
                    pressed,
                    pressed_commit: Some(frame.commit),
                    pointer: (event.kind, event.modifiers),
                    down: [event.x, event.y],
                    last: event.y,
                    target: frame.scroll_hit(point),
                    drag: reached_drag.or_else(|| self.drag.hit(&frame, point)),
                    touching: true,
                    reorder: Self::reorder_press(&frame, point),
                    // A mouse asks with its secondary button instead.
                    context: (!self.fine_pointer)
                        .then(|| frame.context_menu_hit(point))
                        .flatten(),
                    ..Default::default()
                };
                // Under a mouse a menu opens on the press, so the pointer can slide onto an item
                // and release; a finger keeps open-on-release, so a scroll may start there.
                if event.kind == PointerKind::Mouse
                    && let Some(index) = self.gesture.pressed
                    && frame.node(index).is_some_and(|node| {
                        node.menu_trigger && node.on_click.is_some() && !node.aria_disabled
                    })
                {
                    self.gesture.menu = true;
                    effects.push(press(&frame, index));
                    effects.push(Effect::Clicked);
                    let click = self.pointer_click(index, point, event.kind, event.modifiers);
                    effects.extend(self.activate(index, Some(point), false, click));
                    effects.push(Effect::Claim { exclusive: true });
                    return (true, effects);
                }
                // Touch has no hover: a held finger shows a text or view hint, unless the
                // finger selects text or asks for a menu there.
                if !self.fine_pointer
                    && self.gesture.pressed.is_none()
                    && self.gesture.context.is_none()
                    && frame.selectable_hit(point).is_none()
                {
                    self.gesture.hint = frame
                        .interest_hit(point, None)
                        .filter(|index| frame::acts(&frame.nodes[*index]).any(frame::Acts::HINT));
                }
                let pressed = self.gesture.pressed;
                self.slider
                    .begin(pressed.and_then(|index| frame.node(index)), point);
                // A mouse needs the handle. A pen or finger can also hold the child.
                let reorder = self
                    .gesture
                    .reorder
                    .filter(|press| press.handle || event.kind != PointerKind::Mouse);
                if let Some(press) = reorder {
                    effects.push(if press.handle {
                        Effect::Claim { exclusive: true }
                    } else {
                        Effect::ArmLongPress
                    });
                }
                if pressed.is_none()
                    && reorder.is_none()
                    && self.gesture.target.is_none()
                    && self.gesture.drag.is_none()
                    && frame.selectable_hit(point).is_none()
                    && !frame.has_text_selection()
                    && self.gesture.context.is_none()
                    && self.gesture.hint.is_none()
                {
                    return (false, effects);
                }
                if self.gesture.context.is_some() || self.gesture.hint.is_some() {
                    effects.push(Effect::ArmLongPress);
                }
                if self.gesture.target.is_some() {
                    effects.push(Effect::Claim { exclusive: true });
                }
                if let Some(index) = pressed {
                    // A field shows no press unless its page styles one (`active:`).
                    if frame.node(index).is_some_and(|node| {
                        node.pressed_style || !matches!(node.tag, "input" | "textarea" | "select")
                    }) {
                        effects.push(press(&frame, index));
                    }
                    if event.kind == PointerKind::Mouse
                        && let Some(node) = frame.node(index)
                        && !node.aria_disabled
                        && node
                            .input
                            .as_ref()
                            .is_some_and(|input| input.enabled && input.ime.picker.is_none())
                    {
                        self.gesture.selectable = Some(index);
                    } else if frame.node(index).is_some_and(|node| {
                        frame::editable(node) || (node.repeat && node.on_click.is_some())
                    }) {
                        effects.push(Effect::ArmLongPress);
                    } else if frame.node(index).is_some_and(|node| node.tag == "link")
                        && let Some(text) = frame.selectable_hit(point)
                    {
                        // In selectable text a long-press selects instead of pressing the link;
                        // a mouse drags a selection instead.
                        self.gesture.selectable = Some(text);
                        if !self.fine_pointer {
                            effects.push(Effect::ArmLongPress);
                        }
                    }
                } else if let Some(index) = frame.selectable_hit(point) {
                    self.gesture.selectable = Some(index);
                    if !self.fine_pointer {
                        effects.push(Effect::ArmLongPress);
                    }
                }
                // Native double clicks arrive at release. Recognise the third press here so
                // its drag can keep the paragraph even before the button comes up.
                if event.kind == PointerKind::Mouse
                    && !event.modifiers.shift
                    && let Some((at, last, identity, next)) = next_click
                    && self.clock.saturating_sub(at) <= scrub::DOUBLE_TAP
                    && (event.x - last[0]).hypot(event.y - last[1]) <= event.slop
                    && let Some(node) = self.gesture.selectable.and_then(|i| frame.node(i))
                    && node.identity == identity
                {
                    self.gesture.text_click = next;
                    if next == TextClick::Paragraph {
                        self.gesture.selecting = true;
                        if frame::editable(node) {
                            effects.extend(self.cancel_press());
                            self.select_editor(&frame, node, point, true);
                        } else {
                            self.dispatches.push(Dispatch::DragSelectText {
                                commit: frame.commit,
                                identity: identity.to_string(),
                                from: point,
                                to: point,
                                fresh: true,
                            });
                        }
                        effects.push(Effect::Dispatch);
                    }
                }
            }
            PointerPhase::Move => {
                if self.gesture.menu {
                    if (event.x - self.gesture.down[0]).abs() > event.slop
                        || (event.y - self.gesture.down[1]).abs() > event.slop
                    {
                        self.gesture.moved = true;
                    }
                    if self.gesture.moved {
                        let item = menu_item(&frame, point, self.touch_target);
                        if item != self.gesture.pressed {
                            effects.extend(self.cancel_press());
                            if let Some(index) = item {
                                effects.push(press(&frame, index));
                                self.gesture.pressed_commit = Some(frame.commit);
                            }
                            self.gesture.pressed = item;
                        }
                    }
                    return (true, effects);
                }
                if self.reorder.lifted() {
                    return (true, self.reorder_follow(point));
                }
                if self.gesture.reorder.is_some_and(|press| press.handle)
                    && !self.gesture.long_pressed
                    && !self.gesture.dragging
                    && ((event.x - self.gesture.down[0]).abs() > event.slop
                        || (event.y - self.gesture.down[1]).abs() > event.slop)
                {
                    let lifted = self.reorder_lift(point);
                    if !lifted.is_empty() {
                        effects.extend(lifted);
                        effects.extend(self.reorder_follow(point));
                        return (true, effects);
                    }
                }
                if self.gesture.long_pressed {
                    // A held repeat button stops when the pointer slides off it.
                    if self.repeating.is_some()
                        && frame.press_hit(point, self.touch_target) != self.gesture.pressed
                    {
                        self.end_repeat(&mut effects);
                        effects.extend(self.cancel_press());
                    }
                    return (true, effects);
                }
                let scale = frame.scale;
                if self.slider.moved(point, event.slop / scale) {
                    // A dragged slider stays pressed, so `active:thumb:` holds until release.
                    effects.push(Effect::CancelLongPress);
                    if let Some(node) = self.slider.gesture_node().cloned()
                        && let Some(value) = slider::value_at(&node, point)
                    {
                        effects.extend(self.propose_number_node(&node, value, page));
                    }
                    return (true, effects);
                }
                let dx = event.x - self.gesture.down[0];
                let dy = event.y - self.gesture.down[1];
                if dx.abs() > event.slop || dy.abs() > event.slop {
                    self.gesture.moved = true;
                }
                // A mouse drag that starts in selectable text selects it rather than scrolling.
                if self.gesture.moved
                    && !self.gesture.dragging
                    && event.kind == PointerKind::Mouse
                    && let Some(node) = self.gesture.selectable.and_then(|i| frame.node(i))
                    && frame::editable(node)
                    && !node.aria_disabled
                {
                    let fresh = !self.gesture.selecting;
                    if fresh {
                        self.gesture.selecting = true;
                        effects.extend(self.cancel_press());
                    }
                    self.select_editor(&frame, node, point, fresh);
                    effects.push(Effect::Dispatch);
                    return (true, effects);
                }
                if self.fine_pointer
                    && self.gesture.moved
                    && !self.gesture.dragging
                    && let Some(index) = self.gesture.selectable
                    && frame.nodes.get(index).is_some_and(|node| {
                        node.selectable.is_some()
                            && (self.gesture.pressed_commit == Some(frame.commit)
                                || node.selection_range.is_some())
                    })
                {
                    // Selection repaints present new frames; the text stays where it was.
                    let commit = frame.commit;
                    let fresh = !self.gesture.selecting;
                    if fresh || self.gesture.pressed.is_some() {
                        self.gesture.selecting = true;
                        effects.extend(self.cancel_press());
                    }
                    let identity = frame.nodes[index].identity.to_string();
                    let to =
                        self.select_drag_moved(select_scroll::End::Mouse(identity.clone()), point);
                    self.dispatches.push(Dispatch::DragSelectText {
                        commit,
                        identity,
                        from: self.logical(self.gesture.down[0], self.gesture.down[1]),
                        to,
                        fresh,
                    });
                    effects.push(Effect::Dispatch);
                    return (true, effects);
                }
                // A drag element on the finger's axis takes the gesture.
                if !self.gesture.dragging
                    && self.gesture.moved
                    && let Some(identity) = self.gesture.drag.clone()
                {
                    let axis = if dx.abs() > dy.abs() {
                        ScrollAxis::Horizontal
                    } else {
                        ScrollAxis::Vertical
                    };
                    let prefix = format!("{identity}/");
                    let inner = self
                        .scroll
                        .target_for_axis(self.gesture.target.as_deref(), axis)
                        .filter(|region| {
                            frame.nodes.iter().any(|node| {
                                node.scroll.as_ref().is_some_and(|s| &s.id == region)
                                    && node.identity.starts_with(&prefix)
                            })
                        });
                    // An `overscroll-contain` scroll inside keeps the gesture to itself.
                    let contained = inner
                        .as_deref()
                        .is_some_and(|region| self.scroll.contains_region(region));
                    if self.drag.axis(&identity) == Some(axis) && !contained {
                        let outer = frame
                            .index_of(&identity)
                            .and_then(|index| frame.nodes[index].scroll_parent.clone())
                            .and_then(|parent| self.scroll.target_for_axis(Some(&parent), axis));
                        self.gesture.inner = inner;
                        self.gesture.outer = outer;
                        self.gesture.axis = Some(axis);
                        self.gesture.target = None;
                        self.gesture.dragging = true;
                        self.gesture.holding = true;
                        self.drag.hold(&identity);
                        effects.extend(self.cancel_press());
                        effects.push(Effect::Claim { exclusive: true });
                        let (start, distance) = match axis {
                            ScrollAxis::Horizontal => (self.gesture.down[0], dx),
                            ScrollAxis::Vertical => (self.gesture.down[1], dy),
                        };
                        self.gesture.last = start + event.slop.copysign(distance);
                        self.drag_event("start", 0, 0.0);
                        effects.push(Effect::Dispatch);
                    }
                }
                if !self.gesture.dragging && self.gesture.moved && self.gesture.target.is_some() {
                    let axis = if dx.abs() > dy.abs() {
                        ScrollAxis::Horizontal
                    } else {
                        ScrollAxis::Vertical
                    };
                    if let Some(target) = self
                        .scroll
                        .target_for_axis(self.gesture.target.as_deref(), axis)
                    {
                        self.gesture.scroll_from = self.scroll.offset(&target);
                        self.gesture.axis = Some(axis);
                        self.gesture.target = Some(target);
                        self.gesture.dragging = true;
                        effects.extend(self.cancel_press());
                        let (start, distance) = match axis {
                            ScrollAxis::Horizontal => (self.gesture.down[0], dx),
                            ScrollAxis::Vertical => (self.gesture.down[1], dy),
                        };
                        self.gesture.last = start + event.slop.copysign(distance);
                    }
                }
                if self.gesture.holding
                    && let Some(identity) = self.gesture.drag.clone()
                {
                    let axis = self.gesture.axis.unwrap_or(ScrollAxis::Vertical);
                    let position = match axis {
                        ScrollAxis::Horizontal => event.x,
                        ScrollAxis::Vertical => event.y,
                    };
                    let finger = (position - self.gesture.last) / scale;
                    self.gesture.last = position;
                    self.chain(&identity, finger);
                    effects.push(Effect::Redraw);
                    return (true, effects);
                }
                if self.gesture.dragging {
                    let position = if self.gesture.axis == Some(ScrollAxis::Horizontal) {
                        event.x
                    } else {
                        event.y
                    };
                    let delta = self.gesture.last - position;
                    self.gesture.last = position;
                    let target = self.gesture.target.clone().unwrap_or_default();
                    if self.scroll.drag_by(&target, delta / scale) {
                        effects.push(Effect::Redraw);
                    } else {
                        effects.push(Effect::Claim { exclusive: false });
                    }
                } else if self.gesture.moved {
                    effects.extend(self.cancel_press());
                }
            }
            PointerPhase::Up => {
                if self.gesture.menu {
                    // Released on an item after sliding: that item runs; anywhere else, or
                    // without a slide, the menu stays open.
                    self.gesture.menu = false;
                    self.gesture.touching = false;
                    effects.extend(self.cancel_press());
                    if self.gesture.moved
                        && let Some(index) = menu_item(&frame, point, self.touch_target)
                    {
                        effects.push(Effect::Clicked);
                        let click = self.pointer_click(index, point, event.kind, event.modifiers);
                        effects.extend(self.activate(index, Some(point), false, click));
                    }
                    effects.push(Effect::Claim { exclusive: false });
                    return (true, effects);
                }
                if self.reorder.lifted() {
                    self.reorder.release();
                    self.gesture.touching = false;
                    effects.extend(self.cancel_press());
                    effects.extend([Effect::Redraw, Effect::Claim { exclusive: false }]);
                    return (true, effects);
                }
                if self.slider.has_gesture() {
                    let node = self.slider.end();
                    effects.extend(self.cancel_press());
                    effects.push(Effect::StopFling);
                    if let Some(node) = node
                        && let Some(value) = slider::value_at(&node, point)
                    {
                        // The release must run behind any in-flight move, ahead of press(false).
                        if self.slider_press.is_some()
                            && let Some(handle) =
                                node.range.as_ref().and_then(|range| range.on_change)
                        {
                            if self
                                .slider
                                .pending
                                .as_ref()
                                .is_some_and(|p| p.matches(&node))
                            {
                                self.slider.pending = None;
                            }
                            self.slider_release = Some((node.identity.to_string(), handle, value));
                        } else {
                            effects.extend(self.propose_number_node(&node, value, page));
                        }
                    }
                    effects.push(Effect::Claim { exclusive: false });
                    return (true, effects);
                }
                if !self.gesture.moved
                    && !event.modifiers.shift
                    && let Some(node) = self.gesture.selectable.and_then(|i| frame.node(i))
                {
                    let next = match self.gesture.text_click {
                        TextClick::Word => Some(TextClick::Paragraph),
                        TextClick::Paragraph => Some(TextClick::Restart),
                        TextClick::Restart => Some(TextClick::Word),
                        TextClick::Single => None,
                    };
                    self.next_text_click = next
                        .map(|next| (self.clock, [event.x, event.y], node.identity.clone(), next));
                }
                // Its repetition was the press: the release adds none.
                let repeated = self.end_repeat(&mut effects);
                let target = self.gesture.pressed.filter(|_| !repeated);
                let same_frame = self.gesture.pressed_commit == Some(frame.commit);
                effects.extend(self.cancel_press());
                self.gesture.touching = false;
                // A finger that caught a spring and let go without dragging lets it finish.
                if !self.gesture.holding
                    && let Some(identity) = self.gesture.drag.clone()
                {
                    self.drag.resume(&identity);
                }
                if self.gesture.holding
                    && let Some(identity) = self.gesture.drag.clone()
                {
                    let scale = frame.scale;
                    let velocity = match self.gesture.axis {
                        Some(ScrollAxis::Horizontal) => event.velocity[0],
                        _ => event.velocity[1],
                    } / scale;
                    // A flick while a scroll moved last is that scroll's; the element rests.
                    let flung = self
                        .gesture
                        .mover
                        .clone()
                        .filter(|_| velocity.abs() >= event.min_fling / scale);
                    if let Some(region) = flung.clone() {
                        effects.push(Effect::Fling {
                            region,
                            horizontal: self.gesture.axis == Some(ScrollAxis::Horizontal),
                            velocity: -velocity * scale,
                        });
                    }
                    let (velocity, fling) = if flung.is_some() {
                        (0.0, f32::INFINITY)
                    } else {
                        (velocity, event.min_fling / scale)
                    };
                    if let Some(release) = self.drag.release(&identity, velocity, fling) {
                        self.drag_event("end", release.index, velocity);
                        effects.push(Effect::Dispatch);
                    }
                    self.gesture.holding = false;
                    self.gesture.dragging = false;
                    effects.push(Effect::Claim { exclusive: false });
                    return (true, effects);
                }
                if let Some((last, _)) = self.gesture.editor_drag.take() {
                    if last != point
                        && let Some(node) = self.gesture.selectable.and_then(|i| frame.node(i))
                    {
                        self.select_editor(&frame, node, point, false);
                        effects.push(Effect::Dispatch);
                    }
                } else if self.gesture.dragging {
                    let axis = self.gesture.axis.unwrap_or(ScrollAxis::Vertical);
                    let speed = -match axis {
                        ScrollAxis::Horizontal => event.velocity[0],
                        ScrollAxis::Vertical => event.velocity[1],
                    };
                    let region = self.gesture.target.clone();
                    if let Some(region) = region.as_deref().filter(|r| self.scroll.snap_stop(r)) {
                        // `snap-always` releases into the spring toward the next point, no fling.
                        let fling = speed.abs() >= event.min_fling;
                        let sign = if axis == ScrollAxis::Horizontal && self.scroll.rtl(region) {
                            -1.0
                        } else {
                            1.0
                        };
                        let direction = if fling { speed.signum() * sign } else { 0.0 };
                        self.scroll
                            .snap_fling(region, self.gesture.scroll_from, direction);
                    } else if speed.abs() >= event.min_fling
                        && let Some(region) = region
                    {
                        effects.push(Effect::Fling {
                            region,
                            horizontal: axis == ScrollAxis::Horizontal,
                            velocity: speed,
                        });
                    }
                } else if let Some(index) = target.filter(|index| {
                    same_frame && frame.press_hit(point, self.touch_target) == Some(*index)
                }) {
                    effects.push(Effect::Clicked);
                    let click = self.pointer_click(index, point, event.kind, event.modifiers);
                    let touch = if self.gesture.held_editor {
                        EditorTouch::Hold
                    } else if click.detail > 1 {
                        EditorTouch::Word
                    } else {
                        EditorTouch::Tap
                    };
                    let activated = if self.gesture.selectable == Some(index)
                        && self.gesture.pointer.1.shift
                        && frame.nodes[index]
                            .input
                            .as_ref()
                            .is_some_and(|i| i.edit_token.is_some())
                    {
                        self.select_editor(&frame, &frame.nodes[index], point, false);
                        vec![Effect::Dispatch]
                    } else {
                        self.activate(
                            index,
                            Some(point),
                            self.gesture.text_click == TextClick::Word,
                            click,
                        )
                    };
                    self.touched(touch, event.kind);
                    // A switch a finger flips ticks as the platform's own does; a key, a reader or
                    // a mouse flips it silently.
                    if event.kind == PointerKind::Touch
                        && activated.contains(&Effect::Dispatch)
                        && frame.node(index).is_some_and(|node| node.tag == "switch")
                    {
                        effects.push(Effect::Haptic {
                            pulse: crate::interaction::view::HapticKind::Selection,
                        });
                    }
                    effects.extend(activated);
                } else if !self.gesture.moved
                    && !self.gesture.long_pressed
                    && !self.gesture.selecting
                    && frame.has_text_selection()
                {
                    // Any tap that is not a long-press ends the static-text selection.
                    self.dispatches.push(Dispatch::ClearTextSelection);
                    effects.push(Effect::Dispatch);
                } else if target.is_none()
                    && same_frame
                    && !self.gesture.moved
                    && !self.gesture.long_pressed
                    && frame.press_hit(point, self.touch_target).is_none()
                {
                    effects.push(Effect::Clicked);
                }
                self.gesture.dragging = false;
                if self.gesture.text_click == TextClick::Word
                    && !self.gesture.moved
                    && !target.is_some_and(|i| frame::editable(&frame.nodes[i]))
                {
                    effects.extend(self.select_word_at(event.x, event.y));
                }
                effects.push(Effect::Claim { exclusive: false });
            }
            PointerPhase::Cancel => {
                self.gesture.touching = false;
                self.gesture.menu = false;
                if self.reorder.lifted() {
                    self.reorder.cancel();
                    effects.push(Effect::Redraw);
                }
                self.end_repeat(&mut effects);
                self.gesture.dragging = false;
                if let Some(identity) = self.gesture.drag.clone() {
                    if self.gesture.holding {
                        self.gesture.holding = false;
                        if let Some(release) = self.drag.release(&identity, 0.0, f32::INFINITY) {
                            self.drag_event("end", release.index, 0.0);
                            effects.push(Effect::Dispatch);
                        }
                    } else {
                        self.drag.resume(&identity);
                    }
                }
                self.gesture.moved = true;
                self.slider.cancel();
                effects.extend(self.cancel_press());
                effects.push(Effect::StopFling);
                effects.push(Effect::Claim { exclusive: false });
            }
        }
        (true, effects)
    }

    /// Ends a held repeat button's repetition; true when one was repeating.
    pub(super) fn end_repeat(&mut self, effects: &mut Vec<Effect>) -> bool {
        let Some((identity, handle, commit)) = self.repeating.take() else {
            return false;
        };
        self.dispatches.push(Dispatch::RepeatPress {
            commit,
            handle,
            identity,
            held: None,
        });
        effects.push(Effect::Dispatch);
        true
    }

    /// Queues `onContextMenu` for node `index`; false when it has no handler.
    pub(super) fn context_menu_dispatch(
        &mut self,
        frame: &crate::interaction::frame::PresentedFrame,
        index: usize,
        point: [f32; 2],
        pointer: &str,
    ) -> bool {
        let Some(node) = frame.nodes.get(index) else {
            return false;
        };
        let Some(handle) = node.on_context_menu else {
            return false;
        };
        let [x, y] = node.content_point(point);
        self.dispatches.push(Dispatch::ContextMenu {
            commit: frame.commit,
            handle,
            identity: node.identity.to_string(),
            payload: serde_json::json!({
                "x": x,
                "y": y,
                "pageX": point[0],
                "pageY": point[1],
                "pointer": pointer,
            })
            .to_string(),
        });
        true
    }

    /// A secondary click at a logical point: the innermost `onContextMenu` element there.
    pub fn context_menu(&mut self, point: [f32; 2]) -> Option<Vec<Effect>> {
        if self.inert || self.middle_down() {
            return None;
        }
        let frame = self.frame.clone()?;
        let index = frame.context_menu_hit(point)?;
        self.context_menu_dispatch(&frame, index, point, "mouse")
            .then(|| vec![Effect::Dispatch])
    }

    /// The long-press timer fired: a hold, a menu request, a selection or the pressed editor.
    pub fn long_press(&mut self) -> Vec<Effect> {
        let Some(frame) = self.frame.clone() else {
            return Vec::new();
        };
        if let Some(effects) = self.hold() {
            return effects;
        }
        if let Some(effects) = self.reorder_long_press(&frame) {
            return effects;
        }
        let mut effects = self.long_press_taken(&frame);
        // A recognised long press takes the finger: an `onPointer` report under it ends.
        if self.gesture.long_pressed && self.scrub_cancel() {
            effects.push(Effect::Dispatch);
        }
        effects
    }

    fn long_press_taken(
        &mut self,
        frame: &crate::interaction::frame::PresentedFrame,
    ) -> Vec<Effect> {
        // A held repeat button presses now and then again until it lifts; its own press wins
        // over a menu or hint an ancestor offers, not over an ancestor's `pointerHold`.
        if let (Some(index), Some(commit)) = (self.gesture.pressed, self.gesture.pressed_commit)
            && commit == frame.commit
            && !self.gesture.moved
            && let Some(node) = frame.nodes.get(index).filter(|node| node.repeat)
            && let Some(handle) = node.on_click
        {
            self.gesture.long_pressed = true;
            let identity = node.identity.to_string();
            self.repeating = Some((identity.clone(), handle, commit));
            let (kind, modifiers) = self.gesture.pointer;
            self.dispatches.push(Dispatch::RepeatPress {
                commit,
                handle,
                identity,
                held: Some(ClickInfo::pointer(kind, modifiers, 1)),
            });
            return vec![
                Effect::Clicked,
                Effect::Dispatch,
                Effect::Claim { exclusive: true },
            ];
        }
        // A held finger asks for the element's menu: the press does not click, and what the
        // finger does next neither scrolls nor drags.
        if let Some(index) = self.gesture.context
            && self.gesture.touching
            && !self.gesture.moved
            && !self.gesture.dragging
            && self.gesture.pressed_commit == Some(frame.commit)
        {
            self.gesture.long_pressed = true;
            let mut effects = self.cancel_press();
            let point = self.logical(self.gesture.down[0], self.gesture.down[1]);
            if self.context_menu_dispatch(frame, index, point, "touch") {
                effects.extend([
                    Effect::Haptic {
                        pulse: crate::interaction::view::HapticKind::Selection,
                    },
                    Effect::Dispatch,
                ]);
            }
            return effects;
        }
        if let Some(index) = self.gesture.hint
            && self.gesture.touching
            && !self.gesture.moved
            && !self.gesture.dragging
            && self.gesture.pressed_commit == Some(frame.commit)
        {
            self.gesture.long_pressed = true;
            self.dispatches.push(Dispatch::ShowHint {
                identity: frame.nodes[index].identity.to_string(),
            });
            return vec![
                Effect::Haptic {
                    pulse: crate::interaction::view::HapticKind::Selection,
                },
                Effect::Dispatch,
            ];
        }
        let link = self
            .gesture
            .pressed
            .is_some_and(|pressed| frame.nodes[pressed].tag == "link");
        if let (true, Some(index), Some(commit)) = (
            self.gesture.pressed.is_none() || link,
            self.gesture.selectable,
            self.gesture.pressed_commit,
        ) && commit == frame.commit
        {
            self.gesture.long_pressed = true;
            let mut effects = if link {
                self.cancel_press()
            } else {
                Vec::new()
            };
            let point = self.logical(self.gesture.down[0], self.gesture.down[1]);
            self.dispatches.push(Dispatch::SelectText {
                commit,
                identity: frame.nodes[index].identity.to_string(),
                point,
            });
            effects.extend([
                Effect::Haptic {
                    pulse: crate::interaction::view::HapticKind::Selection,
                },
                Effect::Dispatch,
            ]);
            return effects;
        }
        let (Some(index), Some(commit)) = (self.gesture.pressed, self.gesture.pressed_commit)
        else {
            return Vec::new();
        };
        if commit != frame.commit {
            return Vec::new();
        }
        let point = self.logical(self.gesture.down[0], self.gesture.down[1]);
        if frame::editable(&frame.nodes[index])
            && frame.press_hit(point, self.touch_target) != Some(index)
        {
            return self.cancel_press();
        }
        // A field focuses on a completed tap only: held on an unfocused one, the press stays
        // and its release focuses it (sliding off or a cancel does not). A focused one selects.
        if frame.node(index).is_some_and(|node| {
            frame::editable(node)
                && node
                    .input
                    .as_ref()
                    .is_none_or(|input| input.edit_token.is_none())
        }) {
            self.gesture.held_editor = true;
            return Vec::new();
        }
        self.gesture.long_pressed = true;
        let mut effects = self.cancel_press();
        effects.push(Effect::Haptic {
            pulse: crate::interaction::view::HapticKind::Selection,
        });
        let (kind, modifiers) = self.gesture.pointer;
        effects.extend(self.activate(
            index,
            Some(point),
            true,
            ClickInfo::pointer(kind, modifiers, 1),
        ));
        self.touched(EditorTouch::Word, kind);
        effects
    }

    /// One finger step through the chain: toward expansion (a lower offset) the element moves
    /// first and its inner scroll takes the rest; toward collapse the inner scroll goes first.
    /// Distance past the points passes to an enclosing scroll, else the element stretches.
    fn chain(&mut self, identity: &str, finger: f32) {
        let mut rest = finger;
        let inner = self.gesture.inner.clone();
        let scroll = |model: &mut ScrollModel, region: &Option<String>, rest: &mut f32| {
            let Some(region) = region else { return None };
            let took = -model.drag_region(region, -*rest);
            *rest -= took;
            (took != 0.0).then(|| region.clone())
        };
        let mut mover = None;
        if rest > 0.0 {
            mover = scroll(&mut self.scroll, &inner, &mut rest);
        }
        let left = self.drag.move_within(identity, rest);
        if left != rest {
            mover = None;
        }
        rest = left;
        if rest < 0.0
            && let Some(region) = scroll(&mut self.scroll, &inner, &mut rest)
        {
            mover = Some(region);
        }
        if rest.abs() > 0.001 {
            let outer = self.gesture.outer.clone();
            if let Some(region) = scroll(&mut self.scroll, &outer, &mut rest) {
                mover = Some(region);
            }
        }
        if rest.abs() > 0.001 {
            self.drag.drag_by(identity, rest);
            mover = None;
        }
        if finger != 0.0 {
            self.gesture.mover = mover;
        }
    }

    /// Whether a vertical gesture can still scroll content, for host pull-to-refresh arbitration.
    pub fn can_scroll_vertically(&self, direction: i32) -> bool {
        self.gesture.long_pressed
            || self.gesture.holding
            || self.slider.dragging()
            || self.scroll.can_scroll(
                self.gesture.target.as_deref(),
                direction,
                ScrollAxis::Vertical,
            )
    }

    // ---- activation ----------------------------------------------------
}

/// The menu item under `point` that a slid press may release on.
fn menu_item(frame: &PresentedFrame, point: [f32; 2], touch_target: f32) -> Option<usize> {
    frame.press_hit(point, touch_target).filter(|index| {
        frame.node(*index).is_some_and(|node| {
            node.on_click.is_some()
                && node
                    .role
                    .as_deref()
                    .is_some_and(|role| role.starts_with("menuitem"))
        })
    })
}
