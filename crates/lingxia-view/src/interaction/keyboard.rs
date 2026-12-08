//! Hardware keyboard focus order. Composites take one tab stop each.
use super::composite::Composites;
use super::frame::PresentedFrame;
use crate::scene::node::NodeSnapshot;

/// Can receive keyboard focus now or after revealing it through scroll ancestors.
/// A control hidden from assistive technology, such as a popover's dismiss backdrop, is no stop.
pub fn candidate(
    frame: &PresentedFrame,
    index: usize,
    revealable: impl Fn(&NodeSnapshot) -> bool,
) -> bool {
    let Some(node) = frame.nodes.get(index) else {
        return false;
    };
    super::frame::focusable(node)
        && node.accessibility_hidden != Some(true)
        && node.bounds[2] > 0.0
        && node.bounds[3] > 0.0
        && (super::frame::visible(node) || revealable(node))
}

/// The open dialog keyboard focus stays inside: the last visible modal one.
pub fn active_dialog(frame: &PresentedFrame) -> Option<usize> {
    frame
        .nodes
        .iter()
        .rposition(|node| node.modal && super::frame::visible(node))
}

/// The topmost open dialog or menu that takes focus: opening one moves focus into it.
pub fn active_overlay(frame: &PresentedFrame) -> Option<usize> {
    frame.nodes.iter().rposition(|node| {
        matches!(node.role.as_deref(), Some("dialog" | "menu"))
            && !node.no_auto_focus
            && super::frame::visible(node)
    })
}

/// The first focus target inside `container`, in focus order. `remembered` names the item a
/// composite last had focused.
pub fn first_inside(
    frame: &PresentedFrame,
    container: usize,
    revealable: impl Fn(&NodeSnapshot) -> bool,
    remembered: impl Fn(usize) -> Option<usize>,
) -> Option<usize> {
    let composites = Composites::new(frame);
    (container + 1..frame.nodes.len()).find(|index| {
        inside(frame, Some(container), *index)
            && candidate(frame, *index, &revealable)
            && composites.tab_stop(frame, *index, &remembered, &revealable)
    })
}

fn inside(frame: &PresentedFrame, scope: Option<usize>, index: usize) -> bool {
    scope.is_none_or(|scope| {
        let container = &frame.nodes[scope].identity;
        let node = &frame.nodes[index].identity;
        node.len() > container.len()
            && node.starts_with(&**container)
            && node.as_bytes()[container.len()] == b'/'
    })
}

/// The next focus target from `current` in `direction`, skipping the current composite. With a dialog open the order wraps inside it.
pub fn next(
    frame: &PresentedFrame,
    current: Option<usize>,
    direction: i32,
    revealable: impl Fn(&NodeSnapshot) -> bool,
    remembered: impl Fn(usize) -> Option<usize>,
) -> Option<usize> {
    let count = frame.nodes.len() as i64;
    if count == 0 {
        return None;
    }
    let origin = current
        .map(|i| i as i64)
        .unwrap_or(if direction > 0 { -1 } else { count });
    let scope = active_dialog(frame);
    let composites = Composites::new(frame);
    let current_composite = current
        .and_then(|index| composites.container_of(index))
        .filter(|(_, kind)| *kind != super::composite::Composite::Menu)
        .map(|(container, _)| container);
    (1..=count)
        .map(|step| (origin + i64::from(direction) * step).rem_euclid(count) as usize)
        .find(|index| {
            (current_composite.is_none()
                || composites.container_of(*index).map(|(c, _)| c) != current_composite)
                && inside(frame, scope, *index)
                && candidate(frame, *index, &revealable)
                && composites.tab_stop(frame, *index, &remembered, &revealable)
        })
}
