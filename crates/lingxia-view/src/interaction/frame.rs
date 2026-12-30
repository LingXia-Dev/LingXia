//! The immutable frame an adapter has presented, and geometric queries on it.
use crate::scene::node::{ClipSnapshot, NodeSnapshot};
use crate::session::lifecycle::CommitTicket;

/// What the user sees: published once per successful presentation and never mutated.
pub struct PresentedFrame {
    pub commit: CommitTicket,
    /// Device pixels per logical pixel.
    pub scale: f32,
    /// Shared with the display list the frame drew from.
    pub nodes: std::sync::Arc<Vec<NodeSnapshot>>,
    /// Frames with an equal key share one laid-out View: the same nodes at the same
    /// indices, differing only in presented (animated, scrolled, decorated) geometry.
    pub layout: Option<(u64, u64)>,
    /// Dev sessions: the build-problems banner drawn over the page.
    pub problems: Option<std::sync::Arc<ProblemsBanner>>,
    /// A hash of the serialized nodes: computed lazily on demand so 60-120Hz scroll/animation
    /// frames that never compare content skip serializing the full node tree.
    content: std::sync::OnceLock<u64>,
    hit_order: std::sync::OnceLock<Vec<usize>>,
    index: std::sync::OnceLock<Index>,
}

/// The dev session's build-problems banner as a frame drew it: the whole report, which a
/// press copies, and the banner's logical bounds.
#[derive(Debug, PartialEq)]
pub struct ProblemsBanner {
    pub report: String,
    pub bounds: [f32; 4],
}

impl ProblemsBanner {
    pub fn contains(&self, [x, y]: [f32; 2]) -> bool {
        let [left, top, width, height] = self.bounds;
        x >= left && y >= top && x < left + width && y < top + height
    }
}

/// Lookups built once per frame on first use, so per-node queries need not scan every node.
#[derive(Default)]
struct Index {
    /// Each identity's nodes, in order.
    by_identity: std::collections::HashMap<crate::scene::node::Identity, Vec<usize>>,
    /// Nodes that offer controls as `aria-actions` from a `drag` row.
    action_rows: Vec<usize>,
    /// Nodes with a `closeAfterMs` countdown.
    close_after: Vec<usize>,
}

impl PresentedFrame {
    pub fn new(
        commit: CommitTicket,
        scale: f32,
        nodes: impl Into<std::sync::Arc<Vec<NodeSnapshot>>>,
    ) -> Self {
        Self {
            commit,
            scale,
            nodes: nodes.into(),
            layout: None,
            problems: None,
            content: std::sync::OnceLock::new(),
            hit_order: std::sync::OnceLock::new(),
            index: std::sync::OnceLock::new(),
        }
    }

    fn index(&self) -> &Index {
        self.index.get_or_init(|| {
            let mut index = Index::default();
            for (at, node) in self.nodes.iter().enumerate() {
                index
                    .by_identity
                    .entry(node.identity.clone())
                    .or_default()
                    .push(at);
                if !node.aria_actions.is_empty() && node.drag.is_some() {
                    index.action_rows.push(at);
                }
                if node.close_after.is_some() {
                    index.close_after.push(at);
                }
            }
            index
        })
    }

    /// The nodes carrying `identity`, in order.
    pub(crate) fn indices_of(&self, identity: &str) -> &[usize] {
        self.index()
            .by_identity
            .get(identity)
            .map_or(&[], Vec::as_slice)
    }

    /// Nodes with both `aria-actions` and a `drag`, in order.
    pub(crate) fn action_rows(&self) -> &[usize] {
        &self.index().action_rows
    }

    /// Nodes with a `closeAfterMs` countdown, in order.
    pub(crate) fn close_after(&self) -> &[usize] {
        &self.index().close_after
    }

    /// The nearest node before `index` whose identity is a proper ancestor path of its own
    /// and that `accept` takes.
    pub(crate) fn enclosing(&self, index: usize, accept: impl Fn(usize) -> bool) -> Option<usize> {
        let identity: &str = &self.nodes[index].identity;
        let mut best = None;
        for (cut, _) in identity.match_indices('/') {
            for &candidate in self.indices_of(&identity[..cut]).iter().rev() {
                if candidate < index
                    && best.is_none_or(|best| candidate > best)
                    && accept(candidate)
                {
                    best = Some(candidate);
                    break;
                }
            }
        }
        best
    }

    pub fn with_content(self, content: u64) -> Self {
        let _ = self.content.set(content);
        self
    }

    pub fn content_hash(&self) -> u64 {
        *self
            .content
            .get_or_init(|| crate::interaction::content_hash::hash(&self.nodes))
    }

    /// The same nodes with the same fields.
    pub(crate) fn same_content(&self, other: &Self) -> bool {
        self.content_hash() == other.content_hash()
    }

    pub fn with_layout(mut self, layout: (u64, u64)) -> Self {
        self.layout = Some(layout);
        self
    }

    pub fn with_problems(mut self, problems: Option<ProblemsBanner>) -> Self {
        self.problems = problems.map(std::sync::Arc::new);
        self
    }

    pub(crate) fn same_layout(&self, other: &Self) -> bool {
        self.layout.is_some()
            && self.layout == other.layout
            && self.nodes.len() == other.nodes.len()
    }

    pub fn node(&self, index: usize) -> Option<&NodeSnapshot> {
        self.nodes.get(index)
    }

    pub fn index_of(&self, identity: &str) -> Option<usize> {
        self.indices_of(identity).first().copied()
    }

    /// Nodes from topmost to bottommost paint order.
    pub fn hit_order(&self) -> impl Iterator<Item = (usize, &NodeSnapshot)> {
        let order = self.hit_order.get_or_init(|| {
            let mut order: Vec<usize> = (0..self.nodes.len()).collect();
            order.sort_by_key(|&index| {
                (
                    std::cmp::Reverse(self.nodes[index].order),
                    std::cmp::Reverse(index),
                )
            });
            order
        });
        order.iter().map(|&index| (index, &self.nodes[index]))
    }

    /// The topmost interactive node under a logical point; an open top-layer panel over the
    /// point keeps it from everything beneath, its own backdrop included.
    pub fn hit(&self, point: [f32; 2]) -> Option<usize> {
        for (index, node) in self.reachable(point) {
            if hit_target(node) && contains(node, point, false) && super::slider::takes(node, point)
            {
                return Some(index);
            }
            if node.webview.is_some()
                && contains(node, point, true)
                && contains_content(node, point)
            {
                return None;
            }
        }
        None
    }

    /// [`Self::hit_order`] as a point reaches it: below an open top-layer panel over `point`
    /// only that panel's own subtree remains.
    pub(crate) fn reachable(
        &self,
        point: [f32; 2],
    ) -> impl Iterator<Item = (usize, &NodeSnapshot)> {
        let mut panel: Option<&NodeSnapshot> = None;
        self.hit_order().filter(move |(_, node)| {
            if panel.is_some_and(|panel| !descends(node, panel)) {
                return false;
            }
            if node.panel && panel.is_none() && contains(node, point, false) {
                panel = Some(*node);
            }
            true
        })
    }

    /// The live `<webview>` that owns a pointer gesture starting at logical `point`, or `None`
    /// when a View control (including its `minimum` touch band), dialog, or covering box claims
    /// `point`, or the `<webview>` is disabled, degraded, or clipped away at `point`.
    pub fn webview_at(&self, point: [f32; 2], minimum: f32) -> Option<(usize, &NodeSnapshot)> {
        if point.iter().any(|value| !value.is_finite()) {
            return None;
        }
        let order: Vec<_> = self.hit_order().collect();
        let pressed = self.press_hit(point, minimum);
        let pressed_rank = pressed.and_then(|target| order.iter().position(|&(i, _)| i == target));
        let boxes = boxes_at(&self.nodes, &order, point);
        let mut panel: Option<&NodeSnapshot> = None;
        for (rank, &(index, node)) in order.iter().enumerate() {
            if panel.is_some_and(|panel| !descends(node, panel)) {
                continue;
            }
            if pressed_rank.is_some_and(|pr| pr < rank) {
                return None;
            }
            if let Some(wv) = &node.webview
                && wv.active
            {
                if !node.disabled
                    && !wv.degraded
                    && contains(node, point, true)
                    && contains_content(node, point)
                    && !covered(&boxes, rank, node)
                {
                    return Some((index, node));
                }
                if contains(node, point, true) && contains_content(node, point) {
                    return None;
                }
            }
            if node.panel && panel.is_none() && contains(node, point, false) {
                panel = Some(node);
            }
        }
        None
    }

    /// What a finger at `point` presses: the exact hit, else a small target whose box grown to
    /// `minimum` (logical px; 0 for a fine pointer) reaches the point. Only targets inside the
    /// exact hit compete, the nearest edge winning and a tie going to the one painted higher.
    pub fn press_hit(&self, point: [f32; 2], minimum: f32) -> Option<usize> {
        let exact = self.hit(point);
        if minimum <= 0.0 || point.iter().any(|value| !value.is_finite()) {
            return exact;
        }
        let scope = exact.map(|index| &self.nodes[index]);
        let order: Vec<_> = self.hit_order().collect();
        let boxes = boxes_at(&self.nodes, &order, point);
        let mut best: Option<(f32, usize)> = None;
        for (rank, &(index, node)) in order.iter().enumerate() {
            if Some(index) == exact
                || node.touch_target_none
                || !hit_target(node)
                || scope.is_some_and(|scope| !descends(node, scope))
            {
                continue;
            }
            let Some(distance) = reach(node, point, minimum) else {
                continue;
            };
            if !covered(&boxes, rank, node) && best.is_none_or(|(nearest, _)| distance < nearest) {
                best = Some((distance, index));
            }
        }
        best.map(|(_, index)| index).or(exact)
    }

    /// The input elements the topmost target at `point` is, or sits in, innermost first: those
    /// `has` accepts. Targets are what `onPointer` reports find, so the two agree.
    fn input_chain(&self, point: [f32; 2], has: impl Fn(&NodeSnapshot) -> bool) -> Vec<usize> {
        let Some((_, target)) = self.reachable(point).find(|(_, node)| {
            (has(node) || node.on_pointer_event.is_some() || hit_target(node))
                && !node.inert
                && contains(node, point, false)
        }) else {
            return Vec::new();
        };
        let mut chain: Vec<usize> = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| {
                !node.inert
                    && has(node)
                    && (node.identity == target.identity || descends(target, node))
            })
            .map(|(index, _)| index)
            .collect();
        chain.sort_by_key(|&index| std::cmp::Reverse(self.nodes[index].identity.len()));
        chain
    }

    /// The innermost `onPinch` element holding the places two fingers went down (logical points).
    pub fn pinch_hit(&self, a: [f32; 2], b: [f32; 2]) -> Option<usize> {
        let other = self.input_chain(b, zoomable);
        self.input_chain(a, zoomable)
            .into_iter()
            .find(|index| other.contains(index))
    }

    /// The innermost `onWheel` element under `point` that keeps `horizontal` or vertical wheel
    /// movement.
    pub fn wheel_hit(&self, point: [f32; 2], horizontal: bool) -> Option<usize> {
        self.input_chain(point, |node| {
            node.on_wheel_event
                .is_some_and(|(_, keeps)| keeps[usize::from(!horizontal)])
        })
        .into_iter()
        .next()
    }

    /// The topmost node with a `hover:` delta under a logical point.
    pub fn hover_hit(&self, point: [f32; 2]) -> Option<usize> {
        self.reachable(point)
            .find(|(_, node)| node.hover_style && contains(node, point, false))
            .map(|(index, _)| index)
    }

    /// The cursor over a logical point: the topmost box there's, or `None` over a `<webview>`'s
    /// content, which shows its own. Boxes passing the pointer through, and the full-surface
    /// box holding a top layer's panel, are not what it rests on.
    pub fn cursor_at(&self, point: [f32; 2]) -> Option<crate::interaction::cursor::Cursor> {
        let layers: Vec<&str> = self
            .nodes
            .iter()
            .filter(|node| node.panel)
            .filter_map(|node| node.identity.rsplit_once('/').map(|(layer, _)| layer))
            .collect();
        for (_, node) in self.reachable(point) {
            if node.webview.is_some()
                && contains(node, point, true)
                && contains_content(node, point)
            {
                return None;
            }
            if node.pointer_events_none
                || layers.contains(&&*node.identity)
                || !contains(node, point, false)
            {
                continue;
            }
            return Some(node.cursor);
        }
        Some(crate::interaction::cursor::Cursor::Default)
    }

    /// The topmost `interestFor` trigger under a logical point, or the popover with id `hint`.
    pub fn interest_hit(&self, point: [f32; 2], hint: Option<&str>) -> Option<usize> {
        // The hint's top layer may span the page; only its panel descendants count as the hint.
        let hint_layer = hint.and_then(|id| {
            self.nodes
                .iter()
                .find(|node| node.hint.as_ref().is_some_and(|(h, _)| h == id))
                .map(|node| &*node.identity)
        });
        self.reachable(point)
            .find(|(_, node)| {
                let on_hint = match hint_layer {
                    Some(layer) => {
                        let own = &*node.identity;
                        own.len() > layer.len()
                            && own.starts_with(layer)
                            && own.as_bytes()[layer.len()] == b'/'
                    }
                    None => hint.is_some() && node.element_id.as_deref() == hint,
                };
                (node.interest_for.is_some() || on_hint) && contains(node, point, false)
            })
            .map(|(index, _)| index)
    }

    /// The topmost selectable static text under a logical point.
    pub fn selectable_hit(&self, point: [f32; 2]) -> Option<usize> {
        self.reachable(point)
            .find(|(_, node)| {
                !node.pointer_events_none
                    && !node.inert
                    && node.selectable.is_some()
                    && contains(node, point, false)
            })
            .map(|(index, _)| index)
    }

    /// The innermost element with `onContextMenu` under a logical point.
    pub fn context_menu_hit(&self, point: [f32; 2]) -> Option<usize> {
        self.reachable(point)
            .find(|(_, node)| {
                !node.pointer_events_none
                    && !node.inert
                    && node.on_context_menu.is_some()
                    && contains(node, point, false)
            })
            .map(|(index, _)| index)
    }

    pub fn has_text_selection(&self) -> bool {
        self.nodes.iter().any(|node| node.text_selection.is_some())
    }

    /// The topmost scroll region that can move under a logical point.
    pub fn scroll_hit(&self, point: [f32; 2]) -> Option<String> {
        // The scrim owns taps outside the sheet, but is not itself a scroller.
        // Stop at the visible modal in paint order, after its own scroll children.
        self.reachable(point)
            .take_while(|(_, node)| !node.modal || !visible(node) || contains(node, point, false))
            .find(|(_, node)| {
                !node.pointer_events_none
                    && !node.inert
                    && node.scroll.as_ref().is_some_and(|s| s.max_offset > 0.0)
                    && contains(node, point, true)
            })
            .and_then(|(_, node)| node.scroll.as_ref().map(|s| s.id.clone()))
    }

    /// The control with `previous`'s identity, if it can still be activated and is visible.
    pub fn press_target(&self, previous: &NodeSnapshot) -> Option<usize> {
        if editable(previous) || previous.identity.is_empty() {
            return None;
        }
        self.index_of(&previous.identity).filter(|index| {
            let node = &self.nodes[*index];
            clickable(node) && !editable(node) && visible(node)
        })
    }

    /// The same control in this frame, when only its callback handles changed.
    pub fn rebind(&self, previous: &NodeSnapshot) -> Option<usize> {
        if editable(previous) || !clickable(previous) || previous.identity.is_empty() {
            return None;
        }
        let key = stable_content(previous);
        self.nodes.iter().position(|node| {
            clickable(node) && node.identity == previous.identity && stable_content(node) == key
        })
    }
}

/// An open modal dialog: every host lifts the page above its bars while one shows.
pub fn has_open_dialog(frame: &PresentedFrame) -> bool {
    frame.nodes.iter().any(|node| node.modal && visible(node))
}

pub fn visible(node: &NodeSnapshot) -> bool {
    node.visible_bounds[2] > 0.0 && node.visible_bounds[3] > 0.0
}

pub fn editable(node: &NodeSnapshot) -> bool {
    node.input.as_ref().is_some_and(|input| input.enabled)
}

pub fn slider_enabled(node: &NodeSnapshot) -> bool {
    node.range
        .as_ref()
        .is_some_and(|range| range.enabled && range.on_change.is_some_and(|handle| handle > 0))
}

/// What a node can do, decided once here so every input path agrees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Acts(u16);

impl Acts {
    /// A control kind HTML focuses whatever its handlers: enabled unless authored disabled.
    pub const CONTROL: Self = Self(1);
    /// A click or a choice runs a callback.
    pub const ACTIVATE: Self = Self(1 << 1);
    pub const EDIT: Self = Self(1 << 2);
    /// A slider takes new values.
    pub const ADJUST: Self = Self(1 << 3);
    pub const DRAG: Self = Self(1 << 4);
    /// An `interestFor` trigger shows its hint.
    pub const INTEREST: Self = Self(1 << 5);
    /// A pointer crossing it is reported; it takes no focus and no hit.
    pub const CROSSING: Self = Self(1 << 6);
    /// An `onPointer` element with a value steps it from keys and assistive input.
    pub const STEP: Self = Self(1 << 7);
    /// An `onPinch` element: zoom keys and the assistive zoom actions reach it.
    pub const ZOOM: Self = Self(1 << 8);
    /// A text or view `interestFor`: a resting pointer or a long press shows its hint; no Tab stop.
    pub const HINT: Self = Self(1 << 9);
    /// `aria-disabled`, or a read-only checkbox or switch: it takes a press, which does nothing,
    /// so the press never reaches what lies beneath.
    pub const STILL: Self = Self(1 << 10);
    /// A `reorderHandle`: it takes the press that lifts its child, and keys move the child.
    pub const REORDER: Self = Self(1 << 11);

    const FOCUS: Self = Self(
        Self::CONTROL.0
            | Self::ACTIVATE.0
            | Self::EDIT.0
            | Self::ADJUST.0
            | Self::DRAG.0
            | Self::INTEREST.0
            | Self::STEP.0
            | Self::ZOOM.0
            | Self::STILL.0
            | Self::REORDER.0,
    );
    const HIT: Self = Self(
        Self::ACTIVATE.0
            | Self::EDIT.0
            | Self::ADJUST.0
            | Self::DRAG.0
            | Self::STILL.0
            | Self::REORDER.0,
    );

    pub fn any(self, of: Self) -> bool {
        self.0 & of.0 != 0
    }
}

impl std::ops::BitOr for Acts {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// The element kinds that stay focusable and enabled without a handler, as in HTML.
const CONTROLS: &[&str] = &[
    "button", "checkbox", "switch", "select", "input", "textarea", "slider", "webview",
];

pub fn acts(node: &NodeSnapshot) -> Acts {
    if node.inert {
        return Acts::default();
    }
    let mut acts = Acts::default();
    let mut add = |on: bool, act: Acts| {
        if on {
            acts = acts | act;
        }
    };
    // `aria-disabled` keeps the Tab stop (a link has none without a press) and drops the press.
    add(
        !node.disabled && (CONTROLS.contains(&node.tag) || node.aria_disabled),
        Acts::CONTROL,
    );
    add(
        !node.aria_disabled
            && !node.read_only
            && (node.on_click.is_some_and(|handle| handle != 0)
                || node
                    .select
                    .as_ref()
                    .is_some_and(|select| select.on_select.is_some())),
        Acts::ACTIVATE,
    );
    add(editable(node), Acts::EDIT);
    add(slider_enabled(node), Acts::ADJUST);
    add(draggable(node), Acts::DRAG);
    let hover_only = matches!(node.tag, "text" | "view");
    add(
        !node.disabled && !hover_only && node.interest_for.is_some(),
        Acts::INTEREST,
    );
    add(hover_only && node.interest_for.is_some(), Acts::HINT);
    add(
        !node.disabled && (node.aria_disabled || node.read_only),
        Acts::STILL,
    );
    add(node.on_pointer.iter().any(Option::is_some), Acts::CROSSING);
    add(steppable(node), Acts::STEP);
    add(zoomable(node), Acts::ZOOM);
    add(node.reorder_handle && !node.disabled, Acts::REORDER);
    acts
}

/// A click, keyboard Activate or accessibility Click runs something here.
pub fn clickable(node: &NodeSnapshot) -> bool {
    acts(node).any(Acts::ACTIVATE)
}

/// A drag element with somewhere to go: keys and assistive input step it between points.
pub fn draggable(node: &NodeSnapshot) -> bool {
    node.drag
        .as_ref()
        .is_some_and(|drag| !drag.ghost && drag.points.len() > 1)
}

/// An `onPointer` element that reports a value (`aria-valuenow`): arrows on its axis and assistive
/// increment and decrement reach its handler, as a pointer's position does.
pub fn steppable(node: &NodeSnapshot) -> bool {
    !node.disabled
        && node.on_pointer_event.is_some()
        && node
            .progress
            .as_ref()
            .is_some_and(|value| value.now.is_some())
}

/// An `onPinch` element: a keyboard stop whose `+` and `-` keys and assistive actions zoom it.
pub fn zoomable(node: &NodeSnapshot) -> bool {
    !node.disabled && node.on_pinch_event.is_some()
}

/// Targets of pointer presses and hover.
pub fn hit_target(node: &NodeSnapshot) -> bool {
    !node.pointer_events_none && !node.inert && acts(node).any(Acts::HIT)
}

/// Keyboard focus may rest here.
pub fn focusable(node: &NodeSnapshot) -> bool {
    acts(node).any(Acts::FOCUS)
}

/// Inside the visible box, optionally the node's own rounded shape, and every ancestor clip.
pub fn contains(node: &NodeSnapshot, point: [f32; 2], own_shape: bool) -> bool {
    if point.iter().any(|value| !value.is_finite()) || !inside_rect(node.visible_bounds, point) {
        return false;
    }
    let shape = ClipSnapshot {
        bounds: node.bounds,
        radius: node.radius,
        radii: node.radii,
        transform: None,
    };
    if own_shape && !shape.contains(point) {
        return false;
    }
    if !node.hit_rects.is_empty() && !node.hit_rects.iter().any(|rect| inside_rect(*rect, point)) {
        return false;
    }
    // A spotlight's hole lets the point through to what lies beneath.
    if node
        .spotlight
        .as_ref()
        .and_then(|spotlight| spotlight.hole)
        .is_some_and(|hole| hole.contains(point))
    {
        return false;
    }
    node.clips.iter().all(|clip| clip.contains(point))
}

/// The boxes that keep a touch band off `point`, by rank in `order`: controls and laid-out
/// boxes; text, images and the full-surface box holding a top layer's panel let it through.
fn boxes_at<'a>(
    nodes: &[NodeSnapshot],
    order: &[(usize, &'a NodeSnapshot)],
    point: [f32; 2],
) -> Vec<(usize, &'a NodeSnapshot)> {
    let layers: Vec<&str> = nodes
        .iter()
        .filter(|node| node.panel)
        .filter_map(|node| node.identity.rsplit_once('/').map(|(layer, _)| layer))
        .collect();
    order
        .iter()
        .enumerate()
        .filter(|(_, (_, node))| {
            // A `pointer-events: none` box passes the gesture through to what is beneath it.
            !node.pointer_events_none
                && (hit_target(node)
                    || !(matches!(node.tag, "text" | "span" | "image" | "vector" | "canvas")
                        || layers.contains(&&*node.identity)))
                && contains(node, point, false)
        })
        .map(|(rank, &(_, node))| (rank, node))
        .collect()
}

/// A box painted above `node` (at a lower rank) that is neither its ancestor nor its content.
fn covered(boxes: &[(usize, &NodeSnapshot)], rank: usize, node: &NodeSnapshot) -> bool {
    boxes
        .iter()
        .take_while(|(above, _)| *above < rank)
        .any(|(_, above)| !descends(node, above) && !descends(above, node))
}

/// How far `point` lies outside `node`'s box when that box, grown on each axis to `minimum`
/// about its centre, reaches it through every clip; a link's lines grow only vertically.
fn reach(node: &NodeSnapshot, point: [f32; 2], minimum: f32) -> Option<f32> {
    if !visible(node) || !node.clips.iter().all(|clip| clip.contains(point)) {
        return None;
    }
    // A finger in a spotlight's hole is for the page, however near the backdrop's box.
    if node
        .spotlight
        .as_ref()
        .and_then(|spotlight| spotlight.hole)
        .is_some_and(|hole| hole.contains(point))
    {
        return None;
    }
    let grow = |start: f32, size: f32| {
        let size_to = size.max(minimum);
        (start - (size_to - size) / 2.0, size_to)
    };
    let rects: &[[f32; 4]] = if node.hit_rects.is_empty() {
        std::slice::from_ref(&node.bounds)
    } else {
        &node.hit_rects
    };
    rects
        .iter()
        .filter(|rect| rect[2] > 0.0 && rect[3] > 0.0)
        .filter_map(|&[x, y, w, h]| {
            let (gx, gw) = if node.hit_rects.is_empty() {
                grow(x, w)
            } else {
                (x, w)
            };
            let (gy, gh) = grow(y, h);
            inside_rect([gx, gy, gw, gh], point).then(|| {
                let dx = (x - point[0]).max(point[0] - (x + w)).max(0.0);
                let dy = (y - point[1]).max(point[1] - (y + h)).max(0.0);
                dx.hypot(dy)
            })
        })
        .min_by(f32::total_cmp)
}

/// `node` sits inside `ancestor`'s subtree.
pub fn descends(node: &NodeSnapshot, ancestor: &NodeSnapshot) -> bool {
    node.identity.len() > ancestor.identity.len()
        && node.identity.starts_with(&*ancestor.identity)
        && node.identity.as_bytes()[ancestor.identity.len()] == b'/'
}

/// A shown popover's or dialog's panel whose layer takes a close request: assistive tech may
/// dismiss it, whatever role it has.
pub fn dismissable(nodes: &[NodeSnapshot], node: &NodeSnapshot) -> bool {
    node.panel
        && nodes
            .iter()
            .any(|layer| layer.close_request && descends(node, layer))
}

pub fn contains_content(node: &NodeSnapshot, point: [f32; 2]) -> bool {
    node.content_clip.is_none_or(|clip| clip.contains(point))
}

fn inside_rect([x, y, w, h]: [f32; 4], [px, py]: [f32; 2]) -> bool {
    w > 0.0 && h > 0.0 && px >= x && py >= y && px < x + w && py < y + h
}

/// Geometry, clipping, label and control state, without per-commit callback handles.
fn stable_content(node: &NodeSnapshot) -> String {
    let mut node = node.clone();
    node.on_click = None;
    serde_json::to_string(&node).unwrap_or_default()
}
