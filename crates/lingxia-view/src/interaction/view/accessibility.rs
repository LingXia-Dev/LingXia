use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum AccessibilityAction {
    Focus,
    ClearFocus,
    Click,
    ShowOnScreen,
    ScrollForward,
    ScrollBackward,
    SetProgress(f64),
    SetText(String),
    SetSelection(i32, i32),
    /// Copy the selection (static text or an editor's) to the clipboard.
    Copy,
    /// Copy an editor's selection, then delete it.
    Cut,
    /// Replace an editor's selection with this clipboard text.
    Paste(String),
    /// An `aria-actions` entry by position: its control is pressed.
    Custom(usize),
    /// A dialog's close request.
    Dismiss,
    /// An `onPinch` element's zoom, as the `+` and `-` keys send it.
    ZoomIn,
    ZoomOut,
    /// A `reorderHandle`'s child one place earlier or later.
    MoveBackward,
    MoveForward,
}

impl ViewInteraction {
    pub(super) fn hover_to(&mut self, target: Option<u32>) -> Vec<Effect> {
        if target == self.hover {
            return Vec::new();
        }
        let old = std::mem::replace(&mut self.hover, target);
        let mut effects = Vec::new();
        if let Some(id) = target {
            effects.push(Effect::Accessibility(AccessibilityEffect::HoverEnter {
                id,
            }));
        }
        if let Some(id) = old {
            effects.push(Effect::Accessibility(AccessibilityEffect::HoverExit { id }));
        }
        effects
    }

    /// Touch exploration at a device-pixel point; `None` ends exploration.
    pub fn explore(&mut self, point: Option<[f32; 2]>) -> (bool, Vec<Effect>) {
        self.exploring = point.map(|[x, y]| self.logical(x, y));
        let target = self.exploring.and_then(|point| {
            self.semantics()
                .and_then(|semantics| semantics.hit(point, self.touch_target))
        });
        let effects = self.hover_to(target);
        (self.hover.is_some(), effects)
    }

    /// Why an accessibility action on `id` would be refused, for diagnostics.
    pub fn accessibility_refusal(&self, id: u32) -> &'static str {
        let Some(frame) = &self.frame else {
            return "no frame";
        };
        let Some(index) = self.ids.index(id) else {
            return "unknown id";
        };
        if frame.nodes[index].accessibility_hidden.unwrap_or(false) {
            return "hidden";
        }
        if self.inert {
            return "inert";
        }
        if self.accessibility_focus == Some(id) {
            return "already focused";
        }
        "not applicable"
    }

    pub fn accessibility(
        &mut self,
        id: u32,
        action: AccessibilityAction,
        page: PageTicket,
    ) -> (bool, Vec<Effect>) {
        self.accessibility_clicking(id, action, page, ClickInfo::assistive())
    }

    /// As [`Self::accessibility`], with `click` for what a `Click` action tells the page.
    pub(super) fn accessibility_clicking(
        &mut self,
        id: u32,
        action: AccessibilityAction,
        page: PageTicket,
        click: ClickInfo,
    ) -> (bool, Vec<Effect>) {
        let (handled, mut effects) = self.accessibility_action(id, action, page, click);
        effects.extend(self.sync_slider_press());
        (handled, effects)
    }

    fn accessibility_action(
        &mut self,
        id: u32,
        action: AccessibilityAction,
        page: PageTicket,
        click: ClickInfo,
    ) -> (bool, Vec<Effect>) {
        if self.inert
            && !matches!(
                action,
                AccessibilityAction::Focus | AccessibilityAction::ClearFocus
            )
        {
            return (false, Vec::new());
        }
        let Some(frame) = self.frame.clone() else {
            return (false, Vec::new());
        };
        let Some(index) = self.ids.index(id) else {
            return (false, Vec::new());
        };
        let node = &frame.nodes[index];
        if node.accessibility_hidden.unwrap_or(false) {
            return (false, Vec::new());
        }
        self.pending_focus = None;
        self.slider.end();
        // An activation acts like a tap: focus it moves (a dialog opening) shows no ring.
        self.origin = if action == AccessibilityAction::Click {
            super::FocusOrigin::Pointer
        } else {
            super::FocusOrigin::Assistive
        };
        let visible = frame::visible(node);
        match action {
            AccessibilityAction::Focus | AccessibilityAction::ClearFocus => {
                let focus = action == AccessibilityAction::Focus;
                if focus == (self.accessibility_focus == Some(id)) {
                    return (false, Vec::new());
                }
                let mut effects = Vec::new();
                if focus && let Some(old) = self.accessibility_focus {
                    effects.push(Effect::Accessibility(AccessibilityEffect::FocusCleared {
                        id: old,
                    }));
                }
                self.accessibility_focus = focus.then_some(id);
                effects.push(Effect::Accessibility(if focus {
                    AccessibilityEffect::Focused { id }
                } else {
                    AccessibilityEffect::FocusCleared { id }
                }));
                (true, effects)
            }
            AccessibilityAction::ShowOnScreen if projection::meaningful(node) => {
                let moved = self.scroll.reveal_by_reader(&frame, node, 0.0);
                let mut effects = vec![Effect::StopFling];
                if moved {
                    effects.push(Effect::Redraw);
                }
                (moved || visible, effects)
            }
            _ if !visible => (false, Vec::new()),
            AccessibilityAction::SetProgress(value) if node.range.is_some() => {
                let effects = self.propose_number(index, value, page);
                (!effects.is_empty(), effects)
            }
            AccessibilityAction::ScrollForward | AccessibilityAction::ScrollBackward
                if node.range.is_some() =>
            {
                let range = node.range.clone().unwrap();
                let value = self.slider.value(node).unwrap_or(range.value);
                let direction = if action == AccessibilityAction::ScrollForward {
                    1
                } else {
                    -1
                };
                let effects =
                    self.propose_number(index, slider::shift(&range, value, direction), page);
                (!effects.is_empty(), effects)
            }
            AccessibilityAction::Custom(position) => {
                let target = self
                    .semantics()
                    .and_then(|semantics| semantics.action_targets(node).get(position).copied());
                match target {
                    Some(target) => (
                        true,
                        self.activate(target, None, false, ClickInfo::assistive()),
                    ),
                    None => (false, Vec::new()),
                }
            }
            AccessibilityAction::Dismiss
                if node.modal || frame::dismissable(&frame.nodes, node) =>
            {
                match self.close_request("dismiss") {
                    Some(effects) => (true, effects),
                    None => (false, Vec::new()),
                }
            }
            AccessibilityAction::ScrollForward | AccessibilityAction::ScrollBackward
                if frame::draggable(node) =>
            {
                let direction = if action == AccessibilityAction::ScrollForward {
                    1
                } else {
                    -1
                };
                let moved = self.drag.step(&node.identity, direction).is_some();
                (
                    moved,
                    if moved {
                        vec![Effect::Redraw]
                    } else {
                        Vec::new()
                    },
                )
            }
            AccessibilityAction::ScrollForward | AccessibilityAction::ScrollBackward
                if node.input.is_some() && node.role.as_deref() == Some("spinbutton") =>
            {
                // A spinbutton steps through the Up and Down handlers of its key map.
                let key = if action == AccessibilityAction::ScrollForward {
                    super::Key::Up
                } else {
                    super::Key::Down
                };
                let stepped = self.editor_key_dispatch(&frame, node, key, Some(false));
                (
                    stepped,
                    if stepped {
                        vec![Effect::Dispatch]
                    } else {
                        Vec::new()
                    },
                )
            }
            AccessibilityAction::ScrollForward | AccessibilityAction::ScrollBackward
                if frame::steppable(node) =>
            {
                let identity = node.identity.to_string();
                let effects =
                    self.pointer_step(&identity, action == AccessibilityAction::ScrollForward);
                (!effects.is_empty(), effects)
            }
            AccessibilityAction::MoveBackward | AccessibilityAction::MoveForward
                if node.reorder_handle =>
            {
                let step = if action == AccessibilityAction::MoveForward {
                    1
                } else {
                    -1
                };
                let effects = self
                    .reorder_move(index, super::reorder::Place::By(step), true)
                    .unwrap_or_default();
                (!effects.is_empty(), effects)
            }
            AccessibilityAction::ZoomIn | AccessibilityAction::ZoomOut if frame::zoomable(node) => {
                let effects = self.zoom_step(index, action == AccessibilityAction::ZoomIn);
                (!effects.is_empty(), effects)
            }
            // A reader's scroll pans a zoomable `onWheel` element by its height, as Page keys do.
            AccessibilityAction::ScrollForward | AccessibilityAction::ScrollBackward
                if frame::zoomable(node) && node.on_wheel_event.is_some() =>
            {
                let key = if action == AccessibilityAction::ScrollForward {
                    super::Key::PageDown
                } else {
                    super::Key::PageUp
                };
                let effects = self
                    .wheel_key_delta(index, key)
                    .map(|delta| self.wheel_step(index, delta))
                    .unwrap_or_default();
                (!effects.is_empty(), effects)
            }
            AccessibilityAction::SetText(text) if frame::editable(node) => {
                if text.len() > crate::text::input::MAX_TEXT_BYTES {
                    return (false, Vec::new());
                }
                (
                    true,
                    vec![Effect::EditText {
                        node: index,
                        text: Some(text),
                        start: -1,
                        end: -1,
                    }],
                )
            }
            AccessibilityAction::SetSelection(start, end) if frame::editable(node) => (
                true,
                vec![Effect::EditText {
                    node: index,
                    text: None,
                    start,
                    end,
                }],
            ),
            AccessibilityAction::ScrollForward | AccessibilityAction::ScrollBackward
                if node.scroll.is_some() =>
            {
                let scroll = node.scroll.as_ref().unwrap();
                if !scroll.snap.is_empty() {
                    // A pager steps one page, as a screen reader's scroll means there.
                    let direction = if action == AccessibilityAction::ScrollForward {
                        1
                    } else {
                        -1
                    };
                    let moved = self.scroll.snap_step(&scroll.id, direction);
                    return (
                        moved,
                        if moved {
                            vec![Effect::StopFling, Effect::Redraw]
                        } else {
                            Vec::new()
                        },
                    );
                }
                let length = match scroll.axis {
                    ScrollAxis::Horizontal => node.visible_bounds[2],
                    ScrollAxis::Vertical => node.visible_bounds[3],
                } * super::SCROLL_PAGE;
                let distance = if action == AccessibilityAction::ScrollForward {
                    length
                } else {
                    -length
                };
                let moved = self.scroll.scroll_by(&scroll.id, distance);
                let mut effects = vec![Effect::StopFling];
                if moved {
                    effects.push(Effect::Redraw);
                }
                (moved, effects)
            }
            AccessibilityAction::Click if frame::hit_target(node) && node.range.is_none() => {
                // As a tap: the keyboard focus and its ring leave whatever had them.
                let mut effects = Vec::new();
                if self.keyboard_focus.take().is_some() {
                    effects.push(Effect::ClearFocusRing);
                }
                effects.extend(self.activate(index, None, false, click));
                (true, effects)
            }
            _ => (false, Vec::new()),
        }
    }
}
