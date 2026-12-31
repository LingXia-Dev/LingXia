//! Input policy for one presented View: pointer gestures, keyboard focus,
//! accessibility actions and presentation side effects. Adapters translate OS
//! events into these calls and execute the returned effects.
use crate::interaction::composite::Composite;
use crate::interaction::frame::{self, PresentedFrame};
use crate::interaction::reach::{ReachTracker, Reached};
use crate::interaction::scroll::ScrollModel;
use crate::interaction::slider::{self, Proposal, SliderInput};
use crate::scene::node::{Identity, NodeSnapshot, ScrollAxis};
use crate::semantics::ids::SemanticIds;
use crate::semantics::projection::{self, Projection};
use crate::session::lifecycle::{CommitTicket, PageTicket};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;

mod accessibility;
mod automation;
mod crossing;
mod file_drop;
mod scrub;
pub use automation::AutomationAct;
mod effects;
mod held_key;
mod keyboard;
pub use held_key::HeldKey;
mod number;
mod pinch;
mod pointer;
mod pointers;
mod reorder;
mod select_scroll;
pub(crate) use reorder::{handle_place, place_in};
mod wheel;
pub use wheel::{Magnify, NOTCH, WHEEL_IDLE, Wheel, WheelPhase};

pub use accessibility::AccessibilityAction;
use effects::press;
pub use effects::{
    AccessibilityEffect, ClickInfo, Dispatch, EditorTouch, Effect, HapticKind, PinchReport,
    PointerReport, Sample, WheelReport,
};
pub(crate) use keyboard::SCROLL_PAGE;
pub use keyboard::{CHAR_BASE, DEVICE_BASE, Key, MOD_BASE, MOD_SHIFT_BASE};
pub use pointer::{Modifiers, Pointer, PointerButton, PointerKind, PointerPhase};

/// What drove the last input. Core owns it so every platform agrees on when focus is visible:
/// only a pointer hides it. Focus a page moves itself (a dialog opening) keeps the last origin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FocusOrigin {
    #[default]
    Pointer,
    /// A key; switch control arrives as keys.
    Keyboard,
    /// A screen reader or other assistive tool acting on the semantics tree.
    Assistive,
}

/// A user activation that resolved to nothing; the host reports it, it is never silent.
#[derive(Clone, Debug, PartialEq)]
pub struct DroppedActivation {
    pub identity: String,
    pub reason: &'static str,
    /// The frame the activation was made on and the frame it was resolved against.
    pub commit: CommitTicket,
    pub frame: CommitTicket,
}

struct Activation {
    node: NodeSnapshot,
    commit: CommitTicket,
    scale: f32,
    point: Option<[f32; 2]>,
    word: bool,
    touch: Option<EditorTouch>,
    keyboard: bool,
    click: ClickInfo,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum TextClick {
    #[default]
    Single,
    Word,
    Paragraph,
    // Windows may report another double click on the fourth release.
    Restart,
}

#[derive(Default)]
struct Gesture {
    pressed: Option<usize>,
    pressed_commit: Option<CommitTicket>,
    down: [f32; 2],
    last: f32,
    axis: Option<ScrollAxis>,
    target: Option<String>,
    dragging: bool,
    moved: bool,
    long_pressed: bool,
    /// Held past the long press on an editor without the focus, which the release gives it.
    held_editor: bool,
    text_click: TextClick,
    /// The pointer stays put while the editor scrolls under it.
    editor_drag: Option<([f32; 2], [f32; 2])>,
    /// The innermost `onContextMenu` element under a finger: a long press asks for its menu.
    context: Option<usize>,
    /// Selectable text under the press, including an editor under a mouse.
    selectable: Option<usize>,
    /// A text or view `interestFor` under a finger: a long press shows its hint.
    hint: Option<usize>,
    /// A fine pointer is dragging a selection across `selectable` text.
    selecting: bool,
    /// The innermost `drag` element under the press, and whether the finger moves it.
    drag: Option<String>,
    holding: bool,
    /// The `onReorder` child under the press; a long press or a moved handle lifts it.
    reorder: Option<reorder::ReorderPress>,
    /// Where the scrolled region was when the finger took it, for `snap-always`.
    scroll_from: f32,
    /// Same-axis scrolls inside and around the held element, and the one that moved last.
    inner: Option<String>,
    outer: Option<String>,
    mover: Option<String>,
    /// A finger or button is down.
    touching: bool,
    /// The press opened a menu: it may slide onto an item and release there.
    menu: bool,
    /// The pointer that went down and the modifier keys then, for a long press's click.
    pointer: (PointerKind, Modifiers),
}

impl Gesture {
    /// A press, menu or text target held by index: unchanged frames keep the indices valid.
    fn holds_targets(&self) -> bool {
        self.pressed.is_some()
            || self.context.is_some()
            || self.selectable.is_some()
            || self.hint.is_some()
    }
}

struct PendingFocus {
    identity: String,
    activate: bool,
    page: PageTicket,
    visible: bool,
    /// Arrived by Tab: a text editor starts editing, as a click does.
    edit: bool,
    /// The reader's key or assistive tool moved it here: its reveal is their scroll.
    by_reader: bool,
}

#[derive(Default)]
pub struct ViewInteraction {
    space: held_key::Space,
    frame: Option<Arc<PresentedFrame>>,
    scroll: ScrollModel,
    drag: crate::interaction::drag::DragModel,
    reorder: crate::interaction::reorder::ReorderModel,
    /// When the host last stepped a reorder: the edge scroll moves by the time since.
    reorder_clock: Option<std::time::Duration>,
    /// A selection end dragged by a handle or the mouse, for the edge scroll it drives.
    select_scroll: Option<select_scroll::SelectDrag>,
    /// When the host last stepped that edge scroll.
    select_clock: Option<std::time::Duration>,
    /// The frame a key or assistive move was sent from: another waits for the new order.
    reorder_sent: Option<(CommitTicket, std::time::Instant)>,
    /// A key or assistive move under way: its grip is revealed and keeps focus at its new place.
    reorder_moving: Option<reorder::Moving>,
    reach: ReachTracker,
    ids: SemanticIds,
    slider: SliderInput,
    slider_release: Option<(String, u64, f64)>,
    /// The slider whose `onPressChange` last heard true: identity, handle and its commit.
    slider_press: Option<(String, u64, CommitTicket)>,
    /// The `repeat` button held past the long-press time: identity, `onClick` handle and commit.
    repeating: Option<(String, u64, CommitTicket)>,
    /// The last pointer click: when, where (logical), on which element, and how many in a row.
    clicks: Option<(std::time::Duration, [f32; 2], String, u32)>,
    next_text_click: Option<(std::time::Duration, [f32; 2], Identity, TextClick)>,
    gesture: Gesture,
    keyboard_focus: Option<usize>,
    /// Whether `keyboard_focus` shows its ring: false after a pointer moved focus.
    focus_visible: bool,
    pending_focus: Option<PendingFocus>,
    accessibility_focus: Option<u32>,
    hover: Option<u32>,
    exploring: Option<[f32; 2]>,
    /// The region a wheel or trackpad gesture scrolls, until the next one begins.
    wheel_target: Option<String>,
    activation: Option<Activation>,
    /// The control last activated, which a dialog or popover it opens returns focus to.
    invoker: Option<String>,
    dispatches: Vec<Dispatch>,
    inert: bool,
    /// Left the stack: the last frame stays readable for automation until the next one replaces it.
    parked: bool,
    /// Open dialogs and menus, innermost last, each with what had keyboard focus before it opened.
    dialogs: Vec<(String, Option<String>)>,
    /// Open top-layer popovers, innermost last, each with what had keyboard focus before it opened.
    popovers: Vec<(String, Option<String>)>,
    /// The item each composite (by identity) last had keyboard focus on.
    composite_focus: std::collections::HashMap<String, String>,
    /// A mouse or trackpad drives the pointer: drags select text instead of scrolling.
    fine_pointer: bool,
    /// The smallest box a finger press reaches, in logical px; 0 keeps presses to real boxes.
    touch_target: f32,
    /// What drove the last input; focus moves, their ring and `focus-visible:` follow it.
    origin: FocusOrigin,
    /// Activations that could not be resolved against the presented frame.
    dropped: Vec<DroppedActivation>,
    /// Geometry-only frames of one layout since the last content-changed event.
    moved_frames: u32,
    /// A geometry-only change not yet reported to accessibility.
    moved: bool,
    /// Elements with a crossing callback the fine pointer is over, outermost first.
    pointer_over: Vec<crossing::Over>,
    /// The `onDrop` element a file drag is over.
    drop_over: Option<file_drop::Over>,
    /// The `onPointer` element a pointer went down on.
    scrub: Option<scrub::Scrub>,
    /// The `onPointer` element the fine pointer is over, and where.
    hovering: Option<(String, [f32; 2])>,
    /// Every pointer that is down, in the order they went down.
    pointers: Vec<pointers::Down>,
    /// Platform ids in a pen and touch overlap, including touches with no page pointer.
    pen_claim: std::collections::HashSet<u64>,
    pinch: Option<pinch::Pinch>,
    /// The input clock (`PlatformAdapter::now`) of the event being handled.
    clock: std::time::Duration,
    /// The same event's time as epoch ms on the View's clock: reports' `timeStamp`.
    stamp: u64,
    taps: scrub::Taps,
    /// Counts wheel events; the open gesture's last one, until [`Self::wheel_idle`] ends it.
    wheel_serial: u64,
    wheel_open: Option<u64>,
    wheel_latch: Option<wheel::WheelLatch>,
    wheel_drag: Option<wheel::WheelDrag>,
    /// The open trackpad gesture has not moved yet.
    wheel_unaimed: bool,
    /// Role-contract violations this page already logged.
    #[cfg(feature = "dev")]
    contract_logged: std::collections::HashSet<(crate::semantics::contract::Rule, String, String)>,
    /// Last seen `focusRequest` counter per element identity, so each request fires once.
    focus_requests: std::collections::HashMap<String, u64>,
    /// The keys the page's `useKeyCommand`s bind, each with whether it runs on key repeat.
    key_commands: Vec<(Key, bool)>,
    /// The last command chord and when it arrived, to run a held one once.
    last_key_command: Option<(Key, std::time::Instant)>,
    /// A remote's OK held where it may open a context menu; `true` once it did.
    confirm_held: Option<bool>,
}

/// What a presentation produced besides pixels.
pub struct Presented {
    pub effects: Vec<Effect>,
    pub reach: Option<Dispatch>,
}

impl ViewInteraction {
    /// The identity of `node` when it is a `<select>` whose `focus:` delta the session paints.
    /// What drove the last input.
    pub fn focus_origin(&self) -> FocusOrigin {
        self.origin
    }

    /// The identity the session tracks focus on: a styled control, a link, or a control that
    /// hears `onFocus`/`onBlur`.
    pub fn styled_focus(&self, node: usize) -> Option<String> {
        let frame = self.frame.as_ref()?;
        let snapshot = frame.nodes.get(node)?;
        let hears = snapshot.input.is_none() && snapshot.on_focus != [None, None];
        ((snapshot.focus_style || snapshot.focus_visible_style || snapshot.tag == "link" || hears)
            .then(|| snapshot.identity.clone()))
        .map(String::from)
    }

    /// Whether `node` draws its own keyboard focus ring (around a switch or checkbox
    /// indicator, or a link's line pieces), so the platform ring stays off.
    pub fn rings_itself(&self, node: usize) -> bool {
        self.frame
            .as_ref()
            .and_then(|frame| frame.nodes.get(node))
            .is_some_and(|snapshot| {
                snapshot.focus_visible_style
                    || snapshot.tag == "link"
                    || snapshot.focus_style && matches!(snapshot.tag, "checkbox" | "switch")
            })
    }

    /// The cursor a mouse or pen at logical `point` shows: a held press or drag keeps its
    /// element's, wherever the pointer goes. `None` off the page or over a `<webview>`.
    pub fn cursor(&self, point: Option<[f32; 2]>) -> Option<crate::interaction::cursor::Cursor> {
        use crate::interaction::cursor::Cursor;
        let frame = self.frame.as_ref()?;
        let node = |identity: &str| frame.index_of(identity).map(|index| &frame.nodes[index]);
        if self.reorder.lifted() {
            return Some(Cursor::Grabbing);
        }
        if self.gesture.touching {
            if self.gesture.holding
                && let Some(drag) = self.gesture.drag.as_deref()
            {
                return Some(
                    node(drag)
                        .and_then(|node| node.cursor_active)
                        .unwrap_or(Cursor::Grabbing),
                );
            }
            if self.gesture.selecting {
                return Some(Cursor::Text);
            }
            let held = self
                .scrub
                .as_ref()
                .and_then(|scrub| node(&scrub.identity))
                .or_else(|| {
                    self.gesture
                        .pressed
                        .and_then(|index| frame.nodes.get(index))
                });
            if let Some(held) = held {
                return Some(held.cursor_active.unwrap_or(held.cursor));
            }
        }
        frame.cursor_at(point?)
    }

    /// Scroll and drag offsets to request with the next frame.
    pub fn offsets(&self) -> HashMap<String, f32> {
        let mut offsets = self.scroll.snapshot();
        self.drag.snapshot_into(&mut offsets);
        self.reorder.snapshot_into(&mut offsets);
        offsets
    }

    /// Releases since the last call, for the host to spring to their snap points.
    pub fn take_drag_releases(&mut self) -> Vec<crate::interaction::drag::Release> {
        self.drag.take_released()
    }

    /// A release's spring step; `done` ends it.
    pub fn set_drag_offset(&mut self, identity: &str, offset: f32, done: bool) {
        self.drag.set(identity, offset, done);
    }

    /// A snapping region came to rest: a bound one tells the View its index.
    pub fn snap_settled(&mut self, id: &str) -> Vec<Effect> {
        let Some(commit) = self.frame.as_ref().map(|frame| frame.commit) else {
            return Vec::new();
        };
        match self.scroll.snap_settled(id) {
            Some((handle, index)) => {
                self.dispatches.push(Dispatch::SnapChange {
                    commit,
                    handle,
                    region: id.to_owned(),
                    index,
                });
                vec![Effect::Dispatch]
            }
            None => Vec::new(),
        }
    }

    /// Snapping regions input moved since the last call.
    pub fn take_moved_snaps(&mut self) -> Vec<String> {
        self.scroll.take_moved_snaps()
    }

    /// A snap settle step: the reader's unless it heads for a point the View set.
    pub fn set_scroll_offset(&mut self, id: &str, offset: f32) -> bool {
        self.scroll.settle_to(id, offset)
    }

    /// Regions whose list anchor began a glide with the last presented frame.
    pub fn take_started_glides(&mut self) -> Vec<String> {
        self.scroll.take_started_glides()
    }

    /// One step of region `id`'s glide (see [`ScrollModel::glide_step`]).
    pub fn glide_step(&mut self, id: &str, now: std::time::Duration, jump: bool) -> Option<bool> {
        if self.gesture.dragging {
            return None;
        }
        self.scroll.glide_step(id, now, jump)
    }

    /// The page's `reveal(id)`: the scrolls around that element move until it shows.
    pub fn reveal_element(&mut self, id: &str) -> Vec<Effect> {
        self.reveal_element_aligned(id, false)
    }

    pub fn reveal_element_aligned(&mut self, id: &str, block_start: bool) -> Vec<Effect> {
        let Some(frame) = self.frame.clone() else {
            return Vec::new();
        };
        let node = frame
            .nodes
            .iter()
            .find(|node| node.element_id.as_deref() == Some(id));
        if node.is_some_and(|node| self.scroll.reveal_aligned(&frame, node, 0.0, block_start)) {
            vec![Effect::StopFling, Effect::Redraw]
        } else {
            Vec::new()
        }
    }

    /// A finger is dragging a scroll region.
    pub fn holding_scroll(&self) -> bool {
        self.gesture.dragging
    }

    /// A finger or a trackpad swipe holds drag element `identity`: its spring stops where it is.
    pub fn drag_held(&self, identity: &str) -> bool {
        (self.gesture.touching && self.gesture.drag.as_deref() == Some(identity))
            || self.wheel_drag_held(identity)
    }

    fn drag_event(&mut self, phase: &str, index: usize, velocity: f32) {
        if let Some(identity) = self.gesture.drag.clone() {
            self.drag_dispatch(&identity, phase, index, velocity, None);
        }
    }

    pub fn set_presented_flight(&mut self, flight: u64) {
        self.drag.set_flight(flight);
    }

    /// A release's spring landed on point `index`: the View learns it (and its `bind`).
    pub fn drag_settled(&mut self, identity: &str, index: usize) -> Vec<Effect> {
        let hidden = self.frame.as_ref().is_some_and(|frame| {
            frame.index_of(identity).is_some_and(|node| {
                frame.nodes[node]
                    .drag
                    .as_ref()
                    .is_some_and(|drag| drag.hides.get(index) == Some(&true))
            })
        });
        self.drag_dispatch(identity, "settle", index, 0.0, Some(hidden));
        if self.dispatches.is_empty() {
            Vec::new()
        } else {
            vec![Effect::Dispatch]
        }
    }

    /// The View ran that settle; frames after `flight` carry its answer.
    pub fn drag_settle_heard(&mut self, identity: &str, index: usize, flight: u64) {
        self.drag.settle_heard(identity, index, flight);
    }

    /// `settled` says the element rests there, and whether that hides it.
    fn drag_dispatch(
        &mut self,
        identity: &str,
        phase: &str,
        index: usize,
        velocity: f32,
        settled: Option<bool>,
    ) {
        let Some(frame) = self.frame.as_ref() else {
            return;
        };
        let Some(handle) = self
            .drag
            .region(identity)
            .map(|drag| drag.handle)
            .filter(|h| *h != 0)
        else {
            return;
        };
        self.dispatches.push(Dispatch::DragEvent {
            commit: frame.commit,
            handle,
            identity: identity.to_owned(),
            payload: serde_json::json!({"phase": phase, "index": index, "velocity": velocity, "hidden": settled == Some(true)})
                .to_string(),
            settled: settled.map(|_| index),
        });
    }

    /// Automation: scroll a list to an off-screen row's offset, and the list itself on screen;
    /// a list below the fold mounts no rows.
    pub fn scroll_list_to(&mut self, id: &str, offset: f32) -> bool {
        let moved = self.scroll.scroll_to_by_reader(id, offset);
        let Some(frame) = self.frame.clone() else {
            return moved;
        };
        let list = frame
            .nodes
            .iter()
            .find(|node| node.scroll.as_ref().is_some_and(|scroll| scroll.id == id));
        list.is_some_and(|list| self.scroll.reveal_by_reader(&frame, list, 0.0)) || moved
    }

    pub fn frame(&self) -> Option<&Arc<PresentedFrame>> {
        self.frame.as_ref()
    }

    fn scale(&self) -> f32 {
        self.frame
            .as_ref()
            .map(|frame| frame.scale)
            .filter(|scale| *scale > 0.0)
            .unwrap_or(1.0)
    }

    fn logical(&self, x: f32, y: f32) -> [f32; 2] {
        let scale = self.scale();
        [x / scale, y / scale]
    }

    pub fn scroll(&self) -> &ScrollModel {
        &self.scroll
    }

    /// A fling step in screen pixels; RTL horizontal regions advance the other way.
    pub fn scroll_by(&mut self, region: &str, delta_px: f32) -> bool {
        let scale = self.scale();
        self.scroll.drag_by(region, delta_px / scale)
    }

    /// Only an interrupted session sets this; content stays readable, input stops.
    pub fn set_inert(&mut self, inert: bool) {
        self.inert = inert;
    }

    pub fn inert(&self) -> bool {
        self.inert
    }

    pub fn set_fine_pointer(&mut self, fine: bool) {
        self.fine_pointer = fine;
    }

    pub fn set_touch_target(&mut self, minimum: f32) {
        self.touch_target = minimum;
    }

    pub fn touch_target(&self) -> f32 {
        self.touch_target
    }

    /// Edges covered by all bars and the keyboard, and by system bars and the keyboard alone.
    pub fn set_obscured(&mut self, [bars, system]: [[f32; 4]; 2]) {
        self.scroll.set_obscured(bars, system);
    }

    /// A native double click, reported before the mouse release.
    pub fn select_word_at(&mut self, x: f32, y: f32) -> Vec<Effect> {
        let Some(frame) = self.frame.clone().filter(|_| !self.inert) else {
            return Vec::new();
        };
        let point = self.logical(x, y);
        // The release must send just one hit test, with the system's click count.
        if self.gesture.touching && self.gesture.pointer.0 == PointerKind::Mouse {
            if self.gesture.text_click == TextClick::Single {
                self.gesture.text_click = TextClick::Word;
            }
            return Vec::new();
        }
        let Some(index) = frame.selectable_hit(point) else {
            return Vec::new();
        };
        self.dispatches.push(Dispatch::SelectText {
            commit: frame.commit,
            identity: frame.nodes[index].identity.to_string(),
            point,
        });
        vec![Effect::Dispatch]
    }

    /// A parked page keeps its last frame and ids so read-only automation still answers
    /// from them; input stops, and the next presented frame starts afresh.
    pub fn park(&mut self) -> Vec<Effect> {
        let mut effects = self.cancel_all();
        self.keyboard_focus = None;
        self.accessibility_focus = None;
        self.dispatches.clear();
        self.parked = true;
        effects.push(Effect::ClearFocusRing);
        effects
    }

    pub fn parked(&self) -> bool {
        self.parked
    }

    /// Forget page-scoped state after reload or park; ids are never reused.
    pub fn reset(&mut self) -> Vec<Effect> {
        let mut effects = self.cancel_all();
        // Only what belongs to the host's input or must stay monotonic survives; every other
        // field, including one added later, starts fresh with the page.
        let mut scroll = std::mem::take(&mut self.scroll);
        scroll.clear();
        let mut ids = std::mem::take(&mut self.ids);
        ids.clear();
        *self = Self {
            scroll,
            ids,
            fine_pointer: self.fine_pointer,
            touch_target: self.touch_target,
            inert: self.inert,
            dropped: std::mem::take(&mut self.dropped),
            clock: self.clock,
            stamp: self.stamp,
            wheel_serial: self.wheel_serial,
            ..Self::default()
        };
        effects.push(Effect::ClearFocusRing);
        effects
    }

    /// Stop gestures, pending navigation and slider input: pause, focus loss or failure.
    pub fn cancel_all(&mut self) -> Vec<Effect> {
        self.slider.cancel();
        self.pending_focus = None;
        self.activation = None;
        let mut effects = self.cancel_press();
        self.end_repeat(&mut effects);
        effects.push(Effect::StopFling);
        let mut reported = self.scrub_cancel();
        // A held drag element is let go where it is, as a cancelled finger lets it go.
        if let Some(identity) = self.gesture.drag.clone() {
            if self.gesture.holding {
                if let Some(release) = self.drag.release(&identity, 0.0, f32::INFINITY) {
                    self.drag_event("end", release.index, 0.0);
                    reported = true;
                }
            } else {
                self.drag.resume(&identity);
            }
        }
        self.select_scroll = None;
        // A lifted reorder child goes back to its place; no drop is reported.
        if self.reorder.lifted() {
            self.reorder.cancel();
            effects.push(Effect::Redraw);
        }
        reported |= self.pinch_cancel();
        if !self.pen_claim.is_empty() || self.pen_down() {
            self.pen_claim.clear();
            effects.push(Effect::Claim { exclusive: false });
        }
        reported |= self.cancel_pointers();
        if reported {
            effects.push(Effect::Dispatch);
        }
        // An interrupted wheel gesture still ends with `end`.
        effects.extend(self.wheel_end());
        self.gesture = Gesture::default();
        self.next_text_click = None;
        if self.hover.take().is_some() || self.exploring.take().is_some() {
            effects.extend(self.hover_to(None));
        }
        effects.extend(self.sync_slider_press());
        effects
    }

    /// Tell `onPressChange` what the slider gesture became: a false for the slider let go,
    /// then a true for the one now held. Every entry that can change the gesture calls this.
    fn sync_slider_press(&mut self) -> Option<Effect> {
        let held = self
            .slider
            .gesture_node()
            .and_then(|node| Some((node.identity.to_string(), node.on_press?)));
        if self.slider_press.as_ref().map(|(identity, ..)| identity)
            == held.as_ref().map(|(identity, _)| identity)
        {
            return None;
        }
        let commit = self.frame.as_ref().map(|frame| frame.commit);
        if let Some((identity, handle, at)) = self.slider_press.take() {
            self.dispatches.push(Dispatch::SliderPress {
                commit: commit.unwrap_or(at),
                handle,
                identity,
                pressed: false,
            });
        }
        if let (Some((identity, handle)), Some(commit)) = (held, commit) {
            self.slider_press = Some((identity.clone(), handle, commit));
            self.dispatches.push(Dispatch::SliderPress {
                commit,
                handle,
                identity,
                pressed: true,
            });
        }
        Some(Effect::Dispatch)
    }

    fn cancel_press(&mut self) -> Vec<Effect> {
        self.gesture.pressed = None;
        vec![Effect::CancelLongPress, Effect::ClearPress]
    }

    pub fn semantics(&self) -> Option<Projection<'_>> {
        Some(Projection {
            frame: self.frame.as_deref()?,
            ids: &self.ids,
            keyboard_focus: self.keyboard_focus,
            inert: self.inert,
            drags: Some(&self.drag),
            obscured: self
                .frame
                .as_deref()
                .map(|frame| self.scroll.obscured(frame))?,
            touch_target: self.touch_target,
        })
    }

    pub fn accessibility_focus(&self) -> Option<u32> {
        self.accessibility_focus
    }

    pub fn keyboard_focus(&self) -> Option<usize> {
        self.keyboard_focus
    }

    /// Whether keyboard or accessibility focus rests on the element `identity` or inside it.
    pub fn focus_within(&self, identity: &str) -> bool {
        let Some(frame) = self.frame.as_deref() else {
            return false;
        };
        let assistive = self.accessibility_focus.and_then(|id| self.ids.index(id));
        [self.keyboard_focus, assistive]
            .into_iter()
            .flatten()
            .filter_map(|index| frame.node(index))
            .any(|node| {
                let own = &*node.identity;
                own == identity
                    || (own.len() > identity.len()
                        && own.starts_with(identity)
                        && own.as_bytes()[identity.len()] == b'/')
            })
    }

    /// Adopt a presented frame and compute its side effects.
    pub fn presented(
        &mut self,
        next: Arc<PresentedFrame>,
        requested_revision: u64,
        requested_offsets: &HashMap<String, f32>,
        page: PageTicket,
    ) -> Presented {
        let mut effects = if self.parked {
            self.reset()
        } else {
            Vec::new()
        };
        if self.space.reconcile(&next, &mut self.dispatches) {
            effects.push(Effect::Dispatch);
        }
        if self.orphaned_reports(&next) {
            effects.push(Effect::Dispatch);
        }
        let previous = self.frame.take();
        let scale_changed = previous
            .as_ref()
            .is_none_or(|previous| previous.scale != next.scale);
        self.slider.presented(&next.nodes, scale_changed);
        let same_layout = !scale_changed
            && previous
                .as_ref()
                .is_some_and(|previous| previous.same_layout(&next));
        let same = !same_layout
            && !scale_changed
            && previous
                .as_ref()
                .is_some_and(|previous| previous.same_content(&next));
        if same_layout {
            // Animation and scroll repaint one layout: indices still name the same nodes,
            // so press and focus stay, and moving bounds are reported at a quarter rate.
            if self.gesture.holds_targets() {
                self.gesture.pressed_commit = Some(next.commit);
            }
            if let Some(id) = self.accessibility_focus
                && self
                    .ids
                    .index(id)
                    .and_then(|index| next.node(index))
                    .is_none_or(|node| !frame::visible(node))
            {
                self.accessibility_focus = None;
                effects.push(Effect::Accessibility(AccessibilityEffect::FocusCleared {
                    id,
                }));
            }
            for event in projection::semantic_changes(previous.as_deref(), &next, &self.ids) {
                effects.push(Effect::Accessibility(AccessibilityEffect::Change(event)));
            }
            // Within one layout only presented geometry moves; compare that, not whole frames.
            // Decoration a reader never sees, like a spinner's arc, must not stream changes.
            let moved = previous.as_ref().is_some_and(|previous| {
                previous.nodes.iter().zip(next.nodes.iter()).any(|(a, b)| {
                    (a.bounds != b.bounds || a.visible_bounds != b.visible_bounds)
                        && projection::meaningful(b)
                })
            });
            if moved {
                self.moved_frames += 1;
                self.moved = !self.moved_frames.is_multiple_of(4);
                if !self.moved {
                    effects.push(Effect::Accessibility(AccessibilityEffect::Change(
                        projection::Event::ContentChanged,
                    )));
                }
            }
        } else if same {
            if self.gesture.holds_targets() {
                self.gesture.pressed_commit = Some(next.commit);
            }
        } else {
            let focused = previous
                .as_ref()
                .and_then(|frame| self.keyboard_focus.and_then(|index| frame.node(index)))
                .map(|node| node.identity.clone());
            let rebound = if scale_changed {
                None
            } else {
                // A press holds onto its control when a newer View changed it (a label that
                // flipped under the finger): releasing it still activates that control.
                previous
                    .as_ref()
                    .and_then(|frame| self.gesture.pressed.and_then(|index| frame.node(index)))
                    .and_then(|node| {
                        if frame::editable(node) && !node.identity.is_empty() {
                            let point = self.gesture.down.map(|coord| coord / next.scale);
                            return next.press_hit(point, self.touch_target).filter(|&index| {
                                let editor = &next.nodes[index];
                                editor.identity == node.identity
                                    && frame::editable(editor)
                                    && !editor.disabled
                                    && !editor.aria_disabled
                            });
                        }
                        next.rebind(node)
                            .or_else(|| next.press_target(node))
                            // A slider still under its drag stays pressed as its value changes.
                            .or_else(|| {
                                self.slider
                                    .gesture_node()
                                    .filter(|held| held.identity == node.identity)
                                    .and_then(|held| next.index_of(&held.identity))
                            })
                    })
            };
            // The held menu and text targets are indices into the old frame: follow them by
            // identity, or drop them, so a long press never acts on whatever took their slot.
            let refind = |index: Option<usize>| {
                let identity = &previous.as_ref()?.node(index?)?.identity;
                next.index_of(identity)
            };
            self.gesture.context = refind(self.gesture.context);
            self.gesture.selectable = refind(self.gesture.selectable);
            // A press waiting to lift follows its container and child by identity, so a page that
            // re-renders during the hold (a clock, a streaming reply) still lifts the row.
            self.gesture.reorder = self.gesture.reorder.take().and_then(|press| {
                let old = previous.as_ref()?;
                let item = *old.nodes[press.container]
                    .reorder
                    .as_ref()?
                    .items
                    .get(press.place)?;
                let container = next.index_of(&old.nodes[press.container].identity)?;
                let held = &old.nodes[item].identity;
                let place = next.nodes[container]
                    .reorder
                    .as_ref()?
                    .items
                    .iter()
                    .position(|each| next.nodes[*each].identity == *held)?;
                Some(reorder::ReorderPress {
                    container,
                    place,
                    handle: press.handle,
                })
            });
            if rebound.is_none() {
                self.gesture.pressed = None;
                effects.push(Effect::ClearPress);
                self.end_repeat(&mut effects);
                // The timer still serves a menu, a selection or a hold that followed the relayout.
                if self.gesture.context.is_none()
                    && self.gesture.selectable.is_none()
                    && self.gesture.reorder.is_none()
                    && !self.hold_armed()
                {
                    effects.push(Effect::CancelLongPress);
                }
            }
            if rebound.is_some()
                || self.gesture.context.is_some()
                || self.gesture.selectable.is_some()
                || self.gesture.reorder.is_some()
            {
                self.gesture.pressed_commit = Some(next.commit);
            }
            effects.push(Effect::ClearFocusRing);
            self.keyboard_focus = None;
            self.ids
                .update(next.nodes.iter().map(|node| node.identity.as_ref()));
            if let Some(rebound) = rebound {
                self.gesture.pressed = Some(rebound);
                let node = &next.nodes[rebound];
                if !frame::editable(node) || node.pressed_style {
                    effects.push(press(&next, rebound));
                }
            }
            if let Some(id) = self.accessibility_focus {
                let gone = self
                    .ids
                    .index(id)
                    .and_then(|index| next.node(index))
                    .is_none_or(|node| !frame::visible(node));
                if gone {
                    self.accessibility_focus = None;
                    effects.push(Effect::Accessibility(AccessibilityEffect::FocusCleared {
                        id,
                    }));
                }
            }
            if let Some(identity) = focused
                && let Some(index) = next.nodes.iter().position(|node| {
                    node.identity == identity
                        && (frame::focusable(node) || node.tab_index == Some(-1))
                        && frame::visible(node)
                })
            {
                self.keyboard_focus = Some(index);
                effects.push(Effect::FocusRing {
                    node: index,
                    visible: self.focus_visible,
                });
            }
            self.moved_frames = 0;
            self.moved = false;
            for event in projection::changes(previous.as_deref(), &next, &self.ids) {
                effects.push(Effect::Accessibility(AccessibilityEffect::Change(event)));
            }
        }
        self.scroll
            .accept(&next, requested_revision, requested_offsets);
        if self.drag.accept(&next) {
            effects.push(Effect::Redraw);
        }
        if self.reorder.accept(&next, requested_offsets) {
            effects.push(Effect::Redraw);
        }
        let moved = self.reorder_moved(&next);
        effects.extend(moved);
        let moved = self.scroll.take_reader_moved(requested_revision);
        let Reached { edges, more } = self.reach.presented(&next, |id| moved.contains(id));
        let reach = (!edges.is_empty() || more).then(|| Dispatch::Reach {
            commit: next.commit,
            edges,
            more,
        });
        let new_commit = previous
            .as_ref()
            .is_none_or(|previous| previous.commit != next.commit);
        // A frame answering `showPicker()` opens the picker through the editor dispatch a tap
        // takes; only the first presentation of its commit does, not its repaints.
        if new_commit {
            let mut requested_focus: Option<usize> = None;
            for (node, snapshot) in next.nodes.iter().enumerate() {
                if snapshot
                    .input
                    .as_ref()
                    .is_some_and(|input| input.show_picker)
                {
                    self.dispatches.push(Dispatch::Editor {
                        node,
                        commit: next.commit,
                        point: None,
                        word: false,
                        touch: None,
                        keyboard: false,
                    });
                }
                if let Some(request) = snapshot.focus_request {
                    let seen = self
                        .focus_requests
                        .get(&*snapshot.identity)
                        .copied()
                        .unwrap_or(0);
                    if request > seen {
                        self.focus_requests
                            .insert(snapshot.identity.to_string(), request);
                        // A composite (a tab list, a radio group) passes the focus to its stop below.
                        let eligible = frame::focusable(snapshot)
                            || snapshot.tab_index == Some(-1)
                            || Composite::of(snapshot).is_some();
                        if !eligible {
                            #[cfg(feature = "dev")]
                            log::warn!(
                                target: "lingxia_view",
                                "VIEW_FOCUS: focusRequest on non-focusable element {} (add tabIndex={{-1}})",
                                snapshot.identity
                            );
                        } else if frame::visible(snapshot) {
                            #[cfg(feature = "dev")]
                            if snapshot.tab_index == Some(-1)
                                && snapshot
                                    .accessibility_label
                                    .as_deref()
                                    .unwrap_or("")
                                    .is_empty()
                                && snapshot.text.is_empty()
                            {
                                log::warn!(
                                    target: "lingxia_view",
                                    "VIEW_FOCUS: tabIndex={{-1}} element {} has no accessible name",
                                    snapshot.identity
                                );
                            }
                            if requested_focus.is_none() {
                                requested_focus = Some(node);
                            }
                        }
                    }
                }
            }
            // Prune unmounted identities so a remounted handle's focus counter starting at 1 fires again.
            if !self.focus_requests.is_empty() {
                let alive: std::collections::HashSet<&str> = next
                    .nodes
                    .iter()
                    .filter(|n| n.focus_request.is_some())
                    .map(|n| &*n.identity)
                    .collect();
                self.focus_requests
                    .retain(|id, _| alive.contains(id.as_str()));
            }
            let requested_focus = requested_focus.and_then(|node| {
                let snapshot = &next.nodes[node];
                if frame::focusable(snapshot) || Composite::of(snapshot).is_none() {
                    return Some(node);
                }
                crate::interaction::keyboard::first_inside(
                    &next,
                    node,
                    self.revealable(&next),
                    self.remembered(&next),
                )
            });
            if let Some(node) = requested_focus {
                let snapshot = &next.nodes[node];
                if snapshot.input.is_none() {
                    // Focusing a non-editor target blurs any active editor (keyboard down; no caret).
                    if let Some(editor) = next.nodes.iter().find(|n| {
                        n.identity != snapshot.identity
                            && n.input.as_ref().is_some_and(|i| i.edit_token.is_some())
                    }) {
                        self.dispatches.push(Dispatch::BlurEditor {
                            identity: editor.identity.to_string(),
                        });
                    }
                    self.keyboard_focus = Some(node);
                    self.focus_visible = self.origin == FocusOrigin::Keyboard;
                    effects.push(Effect::FocusRing {
                        node,
                        visible: self.focus_visible,
                    });
                } else {
                    self.keyboard_focus = Some(node);
                }
                if let Some(id) = self.ids.id(node) {
                    self.accessibility_focus = Some(id);
                    effects.push(Effect::Accessibility(AccessibilityEffect::Focused { id }));
                    effects.push(Effect::Accessibility(AccessibilityEffect::InputFocused {
                        id,
                    }));
                }
            }
        }
        if self.gesture.touching
            && let Some((point, offset)) = self.gesture.editor_drag
            && let Some(node) = self.gesture.selectable.and_then(|i| next.node(i))
            && node
                .input
                .as_ref()
                .is_some_and(|input| input.edit_token.is_some() && input.scroll_offset != offset)
        {
            self.select_editor(&next, node, point, false);
        }
        self.frame = Some(next);
        #[cfg(feature = "dev")]
        if new_commit {
            let mut logged = std::mem::take(&mut self.contract_logged);
            if let Some(semantics) = self.semantics() {
                crate::semantics::contract::warn(&semantics, &mut logged);
            }
            self.contract_logged = logged;
        }
        if let Some(point) = self.exploring {
            let target = self
                .semantics()
                .and_then(|semantics| semantics.hit(point, self.touch_target));
            effects.extend(self.hover_to(target));
        }
        effects.extend(self.finish_keyboard(page));
        if self.activation.is_some() || !self.dispatches.is_empty() {
            effects.push(Effect::Dispatch);
        }
        if self.slider.pending.is_some() {
            effects.push(Effect::Number);
        }
        effects.extend(self.sync_slider_press());
        Presented { effects, reach }
    }

    /// Presentation went quiet: report geometry still owed to accessibility.
    pub fn settled(&mut self) -> Vec<Effect> {
        self.moved_frames = 0;
        if std::mem::take(&mut self.moved) {
            vec![Effect::Accessibility(AccessibilityEffect::Change(
                projection::Event::ContentChanged,
            ))]
        } else {
            Vec::new()
        }
    }

    // ---- pointer -------------------------------------------------------

    fn activate(
        &mut self,
        index: usize,
        point: Option<[f32; 2]>,
        word: bool,
        click: ClickInfo,
    ) -> Vec<Effect> {
        self.slider.cancel();
        let released = self.sync_slider_press();
        let mut effects = self.activate_target(index, point, word, click);
        effects.extend(released);
        effects
    }

    /// A pointer's click on node `index` at logical `point`: the next in a row when it lands on
    /// the same element within the double-tap time and slop of the one before, else the first.
    fn pointer_click(
        &mut self,
        index: usize,
        point: [f32; 2],
        kind: PointerKind,
        modifiers: Modifiers,
    ) -> ClickInfo {
        let identity = self
            .frame
            .as_ref()
            .and_then(|frame| frame.node(index))
            .map(|node| node.identity.to_string())
            .unwrap_or_default();
        let now = self.clock;
        let detail = match &self.clicks {
            Some((at, place, last, count))
                if *last == identity
                    && now.saturating_sub(*at) <= scrub::DOUBLE_TAP
                    && (place[0] - point[0]).hypot(place[1] - point[1])
                        <= scrub::DOUBLE_TAP_SLOP =>
            {
                count + 1
            }
            _ => 1,
        };
        self.clicks = Some((now, point, identity, detail));
        ClickInfo::pointer(kind, modifiers, detail)
    }

    /// The activation just queued came from a finger or pen. A mouse, and a desktop's touch
    /// screen, open no menu by pressing.
    fn touched(&mut self, touch: EditorTouch, kind: PointerKind) {
        if !self.fine_pointer
            && kind != PointerKind::Mouse
            && let Some(activation) = &mut self.activation
        {
            activation.touch = Some(touch);
        }
    }

    fn activate_target(
        &mut self,
        index: usize,
        point: Option<[f32; 2]>,
        word: bool,
        click: ClickInfo,
    ) -> Vec<Effect> {
        let Some(frame) = self.frame.clone() else {
            return Vec::new();
        };
        let Some(node) = frame.node(index).filter(|node| frame::visible(node)) else {
            return Vec::new();
        };
        // Enter, Space, a tab's arrival or a reader's Click on one of these does nothing.
        if node.aria_disabled || node.read_only || node.reorder_handle {
            return Vec::new();
        }
        self.pending_focus = None;
        self.slider.cancel();
        // A select opens the View's picker; the choice returns as the select's own choice.
        if node
            .select
            .as_ref()
            .is_some_and(|select| select.on_select.is_some())
        {
            self.dispatches.push(Dispatch::OpenSelect {
                commit: frame.commit,
                identity: node.identity.to_string(),
            });
            return vec![Effect::Dispatch];
        }
        self.invoker = Some(node.identity.to_string());
        // A finger in an editor's touch band lands outside its box; the caret goes to the nearest point inside.
        let point = if frame::editable(node) {
            point.map(|point| inside(node.visible_bounds, point))
        } else {
            point
        };
        self.activation = Some(Activation {
            node: node.clone(),
            commit: frame.commit,
            scale: frame.scale,
            point,
            word,
            touch: None,
            keyboard: false,
            click,
        });
        vec![Effect::Dispatch]
    }

    /// Activations, dispatches or slider numbers wait for the host.
    pub fn waiting(&self) -> bool {
        self.activation.is_some() || !self.dispatches.is_empty() || self.slider.pending.is_some()
    }

    /// Resolve queued work against the current frame, rebinding a control whose callbacks changed.
    pub fn take_dispatch(&mut self) -> Vec<Dispatch> {
        let mut dispatches = std::mem::take(&mut self.dispatches);
        let Some(frame) = self.frame.clone() else {
            return Vec::new();
        };
        if let Some(activation) = self.activation.take() {
            // The same control by identity when its content changed since the tap (a toggle's
            // label, say): a newer frame must not cost the user the input.
            let index = if activation.commit == frame.commit && activation.scale == frame.scale {
                frame.index_of(&activation.node.identity)
            } else if activation.scale == frame.scale {
                frame
                    .rebind(&activation.node)
                    .or_else(|| frame.index_of(&activation.node.identity))
            } else {
                None
            };
            if let Some(node) = index.and_then(|index| frame.node(index).map(|node| (index, node)))
            {
                let (index, node) = node;
                if frame::editable(node) {
                    dispatches.push(Dispatch::Editor {
                        node: index,
                        commit: frame.commit,
                        point: activation.point,
                        word: activation.word,
                        touch: activation.touch,
                        keyboard: activation.keyboard,
                    });
                } else if let Some(handle) = node.on_click.filter(|handle| *handle != 0) {
                    dispatches.push(Dispatch::Click {
                        commit: frame.commit,
                        handle,
                        point: activation.point,
                        click: activation.click,
                    });
                } else {
                    self.dropped.push(DroppedActivation {
                        identity: activation.node.identity.to_string(),
                        reason: "no longer clickable",
                        commit: activation.commit,
                        frame: frame.commit,
                    });
                }
            } else {
                self.dropped.push(DroppedActivation {
                    identity: activation.node.identity.to_string(),
                    reason: if activation.scale != frame.scale {
                        "display scale changed"
                    } else {
                        "the control is gone"
                    },
                    commit: activation.commit,
                    frame: frame.commit,
                });
            }
        }
        dispatches
    }

    /// Activations dropped since the last call.
    pub fn take_dropped(&mut self) -> Vec<DroppedActivation> {
        std::mem::take(&mut self.dropped)
    }

    // ---- sliders -------------------------------------------------------
}

/// `point` moved the least to lie inside `[x, y, w, h]`, half a point in from its edges.
pub(crate) fn inside([x, y, w, h]: [f32; 4], [px, py]: [f32; 2]) -> [f32; 2] {
    let clamp = |value: f32, start: f32, size: f32| {
        let inset = (size / 2.0).min(0.5);
        value.clamp(start + inset, start + size - inset)
    };
    [clamp(px, x, w), clamp(py, y, h)]
}
