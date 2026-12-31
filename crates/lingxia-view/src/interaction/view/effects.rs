use super::*;

/// A haptic pulse, as `haptics(kind)` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HapticKind {
    /// The light tick for a value that snapped.
    Selection,
    /// A short vibration.
    Short,
    /// A long vibration.
    Long,
}

impl HapticKind {
    /// The runtime's word for it: `selection`, `short` or `long`.
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "selection" => Some(Self::Selection),
            "short" => Some(Self::Short),
            "long" => Some(Self::Long),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Selection => "selection",
            Self::Short => "short",
            Self::Long => "long",
        }
    }
}

#[cfg(test)]
#[test]
fn haptic_kinds_are_logics() {
    let ours = [HapticKind::Selection, HapticKind::Short, HapticKind::Long];
    // A new variant fails to compile here until it is listed above.
    for kind in ours {
        match kind {
            HapticKind::Selection | HapticKind::Short | HapticKind::Long => {}
        }
    }
    let words: Vec<_> = ours.iter().map(|kind| kind.as_str()).collect();
    assert_eq!(words, crate::protocol::HAPTIC_KINDS);
    assert!(
        ours.iter()
            .all(|&kind| HapticKind::parse(kind.as_str()) == Some(kind))
    );
}

/// Work the adapter performs with OS mechanics.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Effect {
    /// Pressed feedback: a styled node repaints through `set_pointer_state`,
    /// others get a platform overlay over the clipped shape.
    Press {
        node: usize,
        identity: String,
        styled: bool,
    },
    ClearPress,
    /// Keyboard focus moved to `node`; the ring and `focus-visible:` show only when `visible`
    /// (a pointer-opened dialog focuses its first control without one).
    FocusRing {
        node: usize,
        visible: bool,
    },
    ClearFocusRing,
    /// Offsets changed: present again without rerunning the View.
    Redraw,
    /// Keep (or release) the gesture from ancestor interception.
    Claim {
        exclusive: bool,
    },
    ArmLongPress,
    CancelLongPress,
    /// Continue a released drag with platform fling physics, feeding `scroll_by`.
    Fling {
        region: String,
        horizontal: bool,
        velocity: f32,
    },
    StopFling,
    /// A dispatch is queued; drain it with `take_dispatch` when the worker is idle.
    Dispatch,
    /// A slider value is queued; drain it with `take_number`.
    Number,
    /// A click landed; play feedback and announce it.
    Clicked,
    /// A haptic pulse: the engine's selection tick, or a page's `haptics(kind)`.
    Haptic {
        pulse: HapticKind,
    },
    /// Edit text on behalf of accessibility; the adapter forwards it to its input method.
    EditText {
        node: usize,
        text: Option<String>,
        start: i32,
        end: i32,
    },
    Accessibility(AccessibilityEffect),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
pub enum AccessibilityEffect {
    Focused { id: u32 },
    FocusCleared { id: u32 },
    InputFocused { id: u32 },
    HoverEnter { id: u32 },
    HoverExit { id: u32 },
    Change(projection::Event),
}

pub(super) fn press(frame: &PresentedFrame, node: usize) -> Effect {
    Effect::Press {
        node,
        identity: frame.nodes[node].identity.to_string(),
        styled: frame.nodes[node].pressed_style,
    }
}

/// What a finger or pen did in an editor; each may show the text menu once it is lifted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EditorTouch {
    /// Shows the menu only where the caret already was, and closes the one that is open.
    Tap,
    /// A long press that gives the editor the focus.
    Hold,
    /// A double tap, or a long press in the focused editor: selects the word under it, if any.
    Word,
}

/// Work the View worker runs against the frame it was resolved from.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Dispatch {
    /// The adapter's input method focuses or places the caret in an editor.
    Editor {
        node: usize,
        commit: CommitTicket,
        point: Option<[f32; 2]>,
        word: bool,
        touch: Option<EditorTouch>,
        /// Reached by keyboard focus: the session selects a single-line editor's text, or puts
        /// a multiline one's caret at the end, as a browser does on Tab.
        keyboard: bool,
    },
    /// Mouse selection starts at the press, or keeps the current anchor.
    SelectEditor {
        commit: CommitTicket,
        identity: String,
        from: Option<[f32; 2]>,
        to: [f32; 2],
    },
    Click {
        commit: CommitTicket,
        handle: u64,
        /// Where the finger landed, logical: a press names the text under it.
        point: Option<[f32; 2]>,
        click: ClickInfo,
    },
    /// A finger held on a text or view `interestFor`: its hint shows at once.
    ShowHint { identity: String },
    /// Long-press on selectable text: the session selects there (`select_text`).
    SelectText {
        commit: CommitTicket,
        identity: String,
        point: [f32; 2],
    },
    /// A mouse drag over selectable text: the session selects `from..to` (`drag_select_text`).
    /// Past its first move (`fresh` false) the drag keeps the anchor it set, wherever a
    /// scroll has since taken the text under `from`.
    DragSelectText {
        commit: CommitTicket,
        identity: String,
        from: [f32; 2],
        to: [f32; 2],
        fresh: bool,
    },
    /// An edge scroll moved `region` to `offset` under a held selection end: the session
    /// moves the anchor (0) or focus (1) end to the text now at `point`
    /// (`extend_text_selection_scrolled`), ahead of the frame that brings it the offset.
    ExtendTextSelection {
        which: u8,
        point: [f32; 2],
        region: String,
        offset: f32,
    },
    /// A `<select>` chose option `index` without its picker (arrow keys, automation).
    Select {
        commit: CommitTicket,
        identity: String,
        index: usize,
        /// The chosen option's value, to find it again in a View rendered since.
        value: String,
    },
    /// A close request: the View asks its innermost overlay to close. `reason` is the
    /// `CloseRequestEvent.reason` the page hears: `escape`, `back` or `dismiss`.
    Escape { reason: &'static str },
    /// A bound snapping scroll came to rest on snap point `index`.
    SnapChange {
        commit: CommitTicket,
        handle: u64,
        /// The scroll region's id, to find its callback in a newer View.
        region: String,
        index: usize,
    },
    /// A finger went down on a slider or left it: its `onPressChange`.
    SliderPress {
        commit: CommitTicket,
        handle: u64,
        /// The slider, to find its callback in a newer View.
        identity: String,
        pressed: bool,
    },
    /// A `repeat` button was held past the long-press time by `held`'s press, or let go after (`None`).
    RepeatPress {
        commit: CommitTicket,
        handle: u64,
        /// The button, to find its `onClick` in a newer View.
        identity: String,
        held: Option<ClickInfo>,
    },
    /// Space went down or was let go, for an editor whose `heldKeys` lists it.
    HeldSpace {
        identity: String,
        handle: u64,
        held: bool,
    },
    /// A key an editor's `keys` lists.
    EditorKey {
        commit: CommitTicket,
        handle: u64,
        /// The editor, to find its callback in a newer View.
        identity: String,
        key: super::Key,
        /// The platform's auto-repeat flag, for what the key does should the page let it pass.
        repeat: Option<bool>,
        /// A page command binds the key, so let pass it is that command's, not the caret's.
        commanded: bool,
    },
    /// A key that scrolls and leaves the caret: the editor, or what is around it.
    ScrollEditor { identity: String, key: super::Key },
    /// `onContextMenu`: a long press, a secondary click or the Menu key on an element.
    ContextMenu {
        commit: CommitTicket,
        handle: u64,
        /// The element, to find its callback in a newer View.
        identity: String,
        payload: String,
    },
    /// PageUp or PageDown in a grid with `onPageTurn`.
    GridPage {
        commit: CommitTicket,
        handle: u64,
        identity: String,
        next: bool,
    },
    /// `onPointer`: where a pointer is over an element.
    PointerEvent {
        commit: CommitTicket,
        handle: u64,
        /// The element, to find its callback in a newer View.
        identity: String,
        event: PointerReport,
        /// A `move` or `hover`: a newer one of this pointer folds it into its `samples`.
        latest: bool,
    },
    /// `onPinch`: a zoom gesture on an element.
    PinchEvent {
        commit: CommitTicket,
        handle: u64,
        identity: String,
        event: PinchReport,
    },
    /// `onWheel`: a wheel or trackpad scroll over an element.
    WheelEvent {
        commit: CommitTicket,
        handle: u64,
        identity: String,
        event: WheelReport,
    },
    /// A fine pointer crossed an element's box: its `onPointerEnter` or `onPointerLeave`.
    PointerCrossing {
        commit: CommitTicket,
        handle: u64,
        /// The element, to find its callback in a newer View.
        identity: String,
        enter: bool,
    },
    /// A file drag on an `onDrop` element: its `onDropOver` with `over`, or with `over` absent
    /// its `onDrop` with `payload`, the page's `DropEvent` JSON.
    FileDrop {
        commit: CommitTicket,
        handle: u64,
        /// The element, to find its callback in a newer View.
        identity: String,
        over: Option<bool>,
        payload: String,
    },
    /// An `onReorder` container's drop: `{fromIndex, toIndex}`.
    Reorder {
        commit: CommitTicket,
        handle: u64,
        /// The container, to find its callback in a newer View.
        identity: String,
        /// Its children's identities as the drop counted places in them.
        order: Vec<String>,
        payload: String,
    },
    /// A `drag` element's `onDragEvent`: `{phase: start|end|settle, index, velocity}`.
    DragEvent {
        commit: CommitTicket,
        handle: u64,
        identity: String,
        payload: String,
        /// The point the element came to rest on: the page's answer to this may be another.
        settled: Option<usize>,
    },
    /// A key a page's `useKeyCommand` binds, by name (`Mod+K`); `repeat` for a held one's repeat.
    KeyCommand { key: String, repeat: bool },
    /// A key for the View's open picker (`ArrowUp`, `Enter`, `Escape`, a character, ...).
    PickerKey { key: String },
    /// A tap or activation of a `<select>`: the View opens its picker.
    OpenSelect {
        commit: CommitTicket,
        identity: String,
    },
    /// An unfocused automation target has no connection yet.
    SubmitEditor {
        commit: CommitTicket,
        identity: String,
        token: Option<u64>,
        key: Key,
    },
    /// Automation's undo, redo, copy or cut in a text editor.
    EditorCommand {
        commit: CommitTicket,
        identity: String,
        key: Key,
    },
    /// Automation's `blur()`, or keyboard focus moving off the editor: the session blurs it
    /// when it holds focus.
    BlurEditor { identity: String },
    /// A tap outside the selection: the session drops it (`clear_text_selection`).
    ClearTextSelection,
    /// Edges reached by a presented frame.
    Reach {
        commit: CommitTicket,
        /// `scrollEdgeAction` callbacks with their JSON payloads.
        edges: Vec<crate::interaction::reach::Edge>,
        more: bool,
    },
}

/// How a control was pressed, as its `ClickEvent` tells it; serialized as the page's fields.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClickInfo {
    /// `touch`, `mouse`, `pen`, `keyboard` or `assistive`.
    pub source: &'static str,
    pub shift_key: bool,
    pub alt_key: bool,
    pub meta_key: bool,
    pub ctrl_key: bool,
    /// The clicks in a row on the same element; a key or assistive press is 1.
    pub detail: u32,
}

impl ClickInfo {
    /// A pointer's press, the `detail`th in a row.
    pub fn pointer(kind: PointerKind, modifiers: Modifiers, detail: u32) -> Self {
        Self {
            source: kind.name(),
            shift_key: modifiers.shift,
            alt_key: modifiers.alt,
            meta_key: modifiers.meta,
            ctrl_key: modifiers.ctrl,
            detail,
        }
    }

    /// Enter or Space; a key event carries Shift only.
    pub fn keyboard(shift: bool) -> Self {
        Self {
            shift_key: shift,
            ..Self::bare("keyboard")
        }
    }

    /// A screen reader's, switch access' or automation's accessibility activation.
    pub fn assistive() -> Self {
        Self::bare("assistive")
    }

    fn bare(source: &'static str) -> Self {
        Self {
            source,
            shift_key: false,
            alt_key: false,
            meta_key: false,
            ctrl_key: false,
            detail: 1,
        }
    }
}

impl Default for ClickInfo {
    /// One touch with no modifier keys, as the page hears a press nothing else describes.
    fn default() -> Self {
        Self::bare("touch")
    }
}

/// Positions a move keeps between frames: past this the oldest are dropped.
const MAX_SAMPLES: usize = 64;

/// One `PointerEvent`, as the page hears it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PointerReport {
    pub phase: &'static str,
    pub pointer_id: u8,
    pub button: super::PointerButton,
    pub x: f32,
    pub y: f32,
    /// The point on the page, as the web's `clientX`/`clientY`: the page itself never scrolls.
    pub page_x: f32,
    pub page_y: f32,
    pub width: f32,
    pub height: f32,
    pub pointer: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressure: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taps: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub velocity_x: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub velocity_y: Option<f32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shift: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub alt: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub meta: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ctrl: bool,
    /// When the input happened, epoch ms on the View's clock.
    pub time_stamp: u64,
    /// On a `move` that folded others in: every position since the previous one, oldest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub samples: Vec<Sample>,
}

/// One position of a coalesced `move`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    pub x: f32,
    pub y: f32,
    pub page_x: f32,
    pub page_y: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressure: Option<f32>,
    pub time_stamp: u64,
}

impl PointerReport {
    fn samples_or_own(&self) -> Vec<Sample> {
        if self.samples.is_empty() {
            vec![Sample {
                x: self.x,
                y: self.y,
                page_x: self.page_x,
                page_y: self.page_y,
                pressure: self.pressure,
                time_stamp: self.time_stamp,
            }]
        } else {
            self.samples.clone()
        }
    }

    /// A `move` that waited, folded into the next: its positions lead the next one's `samples`.
    pub fn merge(&mut self, next: &Self) {
        let mut samples = self.samples_or_own();
        samples.extend(next.samples_or_own());
        let drop = samples.len().saturating_sub(MAX_SAMPLES);
        samples.drain(..drop);
        *self = next.clone();
        self.samples = samples;
    }
}

/// One `PinchEvent`, as the page hears it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PinchReport {
    pub phase: &'static str,
    pub x: f32,
    pub y: f32,
    pub page_x: f32,
    pub page_y: f32,
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub dx: f32,
    pub dy: f32,
    pub pointer: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub velocity_x: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub velocity_y: Option<f32>,
    pub time_stamp: u64,
}

/// One `WheelEvent`, as the page hears it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WheelReport {
    pub phase: &'static str,
    pub x: f32,
    pub y: f32,
    pub page_x: f32,
    pub page_y: f32,
    pub width: f32,
    pub height: f32,
    pub dx: f32,
    pub dy: f32,
    pub momentum: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shift: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub alt: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub meta: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ctrl: bool,
    pub time_stamp: u64,
}

impl PinchReport {
    /// A `move` that waited, folded into the next: factors multiply and distances add.
    pub fn merge(&mut self, next: &Self) {
        self.scale *= next.scale;
        self.dx += next.dx;
        self.dy += next.dy;
        self.x = next.x;
        self.y = next.y;
        self.page_x = next.page_x;
        self.page_y = next.page_y;
        self.width = next.width;
        self.height = next.height;
        self.time_stamp = next.time_stamp;
    }
}

impl WheelReport {
    /// A `move` that waited, folded into the next: distances add.
    pub fn merge(&mut self, next: &Self) {
        self.dx += next.dx;
        self.dy += next.dy;
        self.x = next.x;
        self.y = next.y;
        self.page_x = next.page_x;
        self.page_y = next.page_y;
        self.width = next.width;
        self.height = next.height;
        self.momentum = next.momentum;
        self.time_stamp = next.time_stamp;
    }
}
