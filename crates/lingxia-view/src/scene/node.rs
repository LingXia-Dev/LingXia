//! Per-node geometry snapshots published with each frame.
use serde::Serialize;
use vello_cpu::Pixmap;
use vello_cpu::kurbo::{Affine, RoundedRect, Shape};

/// A node's stable identity: shared, since every frame carries it for every node.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize)]
#[serde(transparent)]
pub struct Identity(std::sync::Arc<str>);

impl std::ops::Deref for Identity {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}
impl std::borrow::Borrow<str> for Identity {
    fn borrow(&self) -> &str {
        &self.0
    }
}
impl AsRef<str> for Identity {
    fn as_ref(&self) -> &str {
        &self.0
    }
}
impl std::fmt::Display for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&*self.0, f)
    }
}
impl From<String> for Identity {
    fn from(value: String) -> Self {
        Self(value.into())
    }
}
impl From<&str> for Identity {
    fn from(value: &str) -> Self {
        Self(value.into())
    }
}
impl From<&String> for Identity {
    fn from(value: &String) -> Self {
        Self(value.as_str().into())
    }
}
impl From<Identity> for String {
    fn from(value: Identity) -> Self {
        value.0.to_string()
    }
}
impl PartialEq<str> for Identity {
    fn eq(&self, other: &str) -> bool {
        &*self.0 == other
    }
}
impl PartialEq<&str> for Identity {
    fn eq(&self, other: &&str) -> bool {
        &*self.0 == *other
    }
}
impl PartialEq<String> for Identity {
    fn eq(&self, other: &String) -> bool {
        *self.0 == **other
    }
}
impl PartialEq<Identity> for str {
    fn eq(&self, other: &Identity) -> bool {
        self == &*other.0
    }
}
impl PartialEq<Identity> for &str {
    fn eq(&self, other: &Identity) -> bool {
        *self == &*other.0
    }
}
impl PartialEq<Identity> for String {
    fn eq(&self, other: &Identity) -> bool {
        **self == *other.0
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
    pub enabled: bool,
}

/// A progressbar's amount: `now` within `min` and `max`, `None` while indeterminate, and
/// the authored `aria-valuetext`.
#[derive(Clone, Debug, PartialEq)]
pub struct ProgressSnapshot {
    pub now: Option<f64>,
    pub min: f64,
    pub max: f64,
    pub text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectSnapshot {
    pub options: Vec<SelectOption>,
    pub selected: Option<usize>,
    /// Absent when the select is disabled.
    pub on_select: Option<u64>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeSnapshot {
    /// A top-layer box that takes close requests (a dialog, an auto popover).
    #[serde(skip)]
    pub close_request: bool,
    /// A modal dialog: an open `<dialog>`, or a popover dialog with `aria-modal`. Focus stays
    /// inside, the rest of the page leaves semantics, and the host lifts the page over its bars.
    #[serde(skip)]
    pub modal: bool,
    /// A dialog backdrop whose opacity follows how much of its dragged panel is on screen.
    #[serde(skip)]
    pub drag_scrim: bool,
    /// A `keepsFocus` button: its press leaves the focused editor editing.
    #[serde(skip)]
    pub keeps_focus: bool,
    /// A `List` row's index, which `onVisibleChange` reports it by.
    #[serde(skip)]
    pub list_row: Option<u32>,
    /// A shown top layer's panel (a dialog's or popover's box): presses over it never reach
    /// what lies beneath, its backdrop included.
    #[serde(skip)]
    pub panel: bool,
    /// `touch-target-none`: a finger reaches it only inside its own box.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub touch_target_none: bool,
    /// Authored `disabled`, its own or its radio group's: the element takes no input at all.
    #[serde(skip)]
    pub disabled: bool,
    /// A control's `id`, which a swipe row's `aria-actions` names.
    #[serde(skip)]
    pub element_id: Option<String>,
    /// An open hint's top layer: the hint's id and the identity of the control it sits against.
    #[serde(skip)]
    pub hint: Option<(String, Option<std::sync::Arc<str>>)>,
    /// An open manual popover's top layer that closes itself: the popover's id and its ms.
    #[serde(skip)]
    pub close_after: Option<(String, u32)>,
    /// The hint popover a pointer resting on this button or a key focusing it shows.
    #[serde(skip)]
    pub interest_for: Option<String>,
    /// `onPointerEnter` and `onPointerLeave` handles: a fine pointer crossing the box.
    #[serde(skip)]
    pub on_pointer: [Option<u64>; 2],
    /// `aria-activedescendant`: the id of the option an editor's keys point at.
    #[serde(skip)]
    pub active_descendant: Option<String>,
    /// An editor's `onKeyDown`: its handle and the keys the page takes from the editor.
    #[serde(skip)]
    pub key_map: Option<(u64, Vec<crate::interaction::view::Key>)>,
    /// An editor's `onFocus` and `onBlur` handles.
    #[serde(skip)]
    pub on_focus: [Option<u64>; 2],
    /// A grid's `onPage` handle: PageUp and PageDown ask the page for the previous or next page.
    #[serde(skip)]
    pub on_page: Option<u64>,
    /// `onContextMenu`'s handle: a long press, a secondary click or the Menu key asks for it.
    #[serde(skip)]
    pub on_context_menu: Option<u64>,
    /// `<webview>` state and callback handle; never serialized into FrameSnapshot JSON.
    #[serde(skip)]
    pub webview: Option<crate::scene::webview::WebViewNode>,
    /// `onPointer`'s handle, and whether the element keeps horizontal and vertical movement
    /// from scrolls.
    #[serde(skip)]
    pub on_pointer_event: Option<(u64, [bool; 2])>,
    /// `multiPointer`: every finger on the element is reported, not only the first.
    #[serde(skip)]
    pub multi_pointer: bool,
    /// `onPinch`'s handle: the element takes zoom gestures.
    #[serde(skip)]
    pub on_pinch_event: Option<u64>,
    /// `onWheel`'s handle, and the wheel axes the element keeps (horizontal, vertical).
    #[serde(skip)]
    pub on_wheel_event: Option<(u64, [bool; 2])>,
    /// `onLayout`'s handle: the element reports its content box.
    #[serde(skip)]
    pub on_layout: Option<u64>,
    /// With `on_layout`: the content's min- and max-content widths.
    #[serde(skip)]
    pub intrinsic: Option<[f32; 2]>,
    /// The content box, inside padding and border: its offset in `bounds`, then its size.
    #[serde(skip)]
    pub content_box: [f32; 4],
    /// A slider's `onPressChange` handle.
    #[serde(skip)]
    pub on_press: Option<u64>,
    /// The ids of the controls behind a swipe row, offered as its own actions.
    #[serde(skip)]
    pub aria_actions: Vec<String>,
    /// `pointer-events: none` inherited from self or ancestor (overridden by `pointer-events: auto`).
    #[serde(skip)]
    pub pointer_events_none: bool,
    /// `inert` subtree: non-interactive, non-focusable, excluded from hit-testing and semantics.
    #[serde(skip)]
    pub inert: bool,
    /// The ids of the elements whose text describes this one (`aria-describedby`).
    #[serde(skip)]
    pub described_by: Vec<String>,
    /// The ids of the elements this one controls (`aria-controls`).
    #[serde(skip)]
    pub controls: Vec<String>,
    /// `aria-autocomplete="list"`: the field offers suggestions in the list it controls.
    #[serde(skip)]
    pub autocomplete: Option<String>,
    /// Laid out right to left: a composite's Left and Right swap.
    #[serde(skip)]
    pub rtl: bool,
    pub identity: Identity,
    pub tag: &'static str,
    pub test_id: String,
    pub text: String,
    /// A labelled leaf control's own content text, which `text` (its accessible name) replaces;
    /// `textContent` reads it, as the DOM does.
    #[serde(skip)]
    pub content: Option<String>,
    pub bounds: [f32; 4],
    pub visible_bounds: [f32; 4],
    /// The opacity it is drawn at, its ancestors' and running transitions' included.
    #[serde(skip)]
    pub opacity: f32,
    /// `text` or `all` when the text may be selected by long press.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selectable: Option<&'static str>,
    /// The current static-text selection, in the shape chrome reads from editors.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_selection: Option<InputGeometry>,
    /// The selection as UTF-16 offsets into the node text, for accessibility.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection_range: Option<[u32; 2]>,
    /// Line pieces of a text run; hits must land in one of them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hit_rects: Vec<[f32; 4]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<ClipSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scroll: Option<ScrollSnapshot>,
    pub on_click: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    /// Partly checked (a checkbox's `indeterminate`, `aria-checked="mixed"`): announced as mixed.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mixed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<crate::SliderSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plot: Option<crate::scene::plot::PlotSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radio_group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scroll_parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accessibility_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accessibility_hidden: Option<bool>,
    /// Authored semantic role (`heading`, `list`, …); controls keep their own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading_level: Option<u8>,
    /// A tree item's depth, 1..32.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aria_level: Option<u8>,
    /// `page`, `step` or `true`: the current item of its set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aria_current: Option<String>,
    /// `polite` or `assertive`; alerts and statuses imply one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live_region: Option<String>,
    /// Authored `aria-pressed`/`-selected`/`-expanded`/`-busy`/`-invalid`/`-required`/`-checked`;
    /// absent ones are `None`.
    #[serde(skip)]
    pub states: [Option<bool>; 7],
    #[serde(skip)]
    pub progress: Option<ProgressSnapshot>,
    /// A `<select>`: its options, the chosen one and the handle that reports a choice.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub select: Option<SelectSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button_content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radii: Option<[[f32; 2]; 4]>,
    pub radius: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_clip: Option<ClipSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control_bounds: Option<[f32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<InputSnapshot>,
    /// Children are clipped to this node's padding box (`overflow: hidden`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub clips_children: bool,
    /// An `active:` paint delta exists; the session repaints it while pressed.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pressed_style: bool,
    /// A `hover:` paint delta exists; the session repaints it under a fine pointer. In-process
    /// only: the platform never needs it.
    #[serde(skip)]
    pub hover_style: bool,
    /// A `<select>` with a `focus:` paint delta; the session repaints it while it holds focus.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub focus_style: bool,
    /// A `focus-visible:` paint delta exists; the session repaints it while focus is visible.
    /// The node then draws its own ring, so the platform ring stays off. In-process only.
    #[serde(skip)]
    pub focus_visible_style: bool,
    /// Position in paint order; later nodes draw above and receive hits first.
    pub order: u32,
    /// A transformed plot or input element: its untransformed box and the transform, so a point
    /// maps back into the space it draws in.
    #[serde(skip)]
    pub(crate) local_frame: Option<([f32; 4], Affine)>,
    /// Authored `data-*` props, for automation only: no semantics, no adapter payload.
    #[serde(skip)]
    pub(crate) data: Option<std::sync::Arc<std::collections::BTreeMap<String, String>>>,
    /// A `drag` element: the host moves it between its snap points.
    #[serde(skip)]
    pub drag: Option<DragSnapshot>,
    /// `-1` marks a non-interactive element as programmatically focusable outside Tab order.
    #[serde(skip)]
    pub tab_index: Option<i8>,
    /// Monotonic focus request counter from `focus()` on a text cell or an element handle; in-process only.
    #[serde(skip)]
    pub focus_request: Option<u64>,
    /// Renderer-resolved style snapshot for automation/DevTools inspection (`resolvedStyle`).
    #[serde(skip)]
    pub resolved_style: Option<ResolvedStyle>,
}

/// Renderer-resolved style values for automation and `lxdev lxapp page` inspection.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
}

/// Snap points of a `drag` element, in logical pixels from where layout put it along `axis`
/// (positive is down, or right on screen); it rests on `points[index]`.
#[derive(Clone, Debug, PartialEq)]
pub struct DragSnapshot {
    pub axis: ScrollAxis,
    pub points: Vec<f32>,
    pub index: usize,
    /// `onDragEvent`, or 0.
    pub handle: u64,
    /// The release spring: the element's `duration-*` and `ease-spring*` bounce.
    pub duration: std::time::Duration,
    pub bounce: f64,
    /// Per point: resting there leaves no part of the element in the viewport (set by composition).
    pub hides: Vec<bool>,
    /// An exit ghost's copy: drawn at the element's offset, but it takes no input.
    pub ghost: bool,
}

impl DragSnapshot {
    pub fn rest(&self) -> f32 {
        self.points[self.index]
    }

    pub fn range(&self) -> (f32, f32) {
        let min = self.points.iter().copied().fold(f32::INFINITY, f32::min);
        let max = self
            .points
            .iter()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max);
        (min, max)
    }

    /// The offset `identity`'s drag takes from a frame's offsets.
    pub fn key(identity: &str) -> String {
        format!("drag:{identity}")
    }
}

impl NodeSnapshot {
    /// A logical page point in this element's content box, its transform undone: the space
    /// `onPointer`, `onPinch` and `onWheel` report and a canvas draws in.
    pub fn content_point(&self, point: [f32; 2]) -> [f32; 2] {
        let (bounds, point) = match self.local_frame {
            Some((bounds, transform)) => {
                let local = transform.inverse()
                    * vello_cpu::kurbo::Point::new(point[0] as f64, point[1] as f64);
                (bounds, [local.x as f32, local.y as f32])
            }
            None => (self.bounds, point),
        };
        [
            point[0] - bounds[0] - self.content_box[0],
            point[1] - bounds[1] - self.content_box[1],
        ]
    }

    /// Resolve a plot item using the same rounded clips as rendering.
    pub fn hit_test_plot(&self, point: [f32; 2]) -> Option<usize> {
        if point.iter().any(|value| !value.is_finite())
            || !(ClipSnapshot {
                bounds: self.visible_bounds,
                radius: 0.0,
                radii: None,
                transform: None,
            })
            .contains(point)
            || self.clips.iter().any(|clip| !clip.contains(point))
            || self.content_clip.is_some_and(|clip| !clip.contains(point))
        {
            return None;
        }
        let (bounds, point) = if let Some((bounds, transform)) = self.local_frame {
            let point = transform.inverse()
                * vello_cpu::kurbo::Point::new(point[0] as f64, point[1] as f64);
            (bounds, [point.x as f32, point.y as f32])
        } else {
            (self.control_bounds.unwrap_or(self.bounds), point)
        };
        self.plot.as_ref()?.hit_test(bounds, point)
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InputSnapshot {
    pub value: String,
    /// What a date or time field paints and reads aloud in place of its ISO value.
    #[serde(skip)]
    pub display: Option<String>,
    pub placeholder: String,
    pub secure: bool,
    pub keyboard: String,
    #[serde(skip)]
    pub input_filter: Option<String>,
    pub auto_focus: bool,
    pub submit_on_enter: bool,
    pub enabled: bool,
    pub on_input: Option<u64>,
    pub on_submit: Option<u64>,
    /// `onPaste`: the platform sends a paste with its flavours instead of inserting the text.
    pub on_paste: Option<u64>,
    /// Attributes the platform input connection maps onto its IME and autofill.
    #[serde(flatten)]
    pub attributes: EditorAttributes,
    pub edit: Option<crate::text::input::Snapshot>,
    pub edit_token: Option<u64>,
    pub geometry: Option<InputGeometry>,
    pub scroll_offset: [f32; 2],
    /// The platform keyboard's configuration, decided from the fields above.
    pub ime: crate::interaction::ime::ImeConfig,
    /// The focused editor should bring up the keyboard; false for a focus the page
    /// made itself after the user ended editing.
    pub raise_keyboard: bool,
    /// This frame answers a `showPicker()`: the host opens the editor's picker as a tap would.
    #[serde(skip)]
    pub show_picker: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorAttributes {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_complete: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enter_key_hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_capitalize: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spell_check: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    /// Focusable and selectable; takes no edits and raises no keyboard.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub read_only: bool,
    /// `date` or `time`: the platform opens its picker instead of a keyboard.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picker: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InputGeometry {
    /// Logical selection anchor, in surface dp; caret is the logical focus.
    pub anchor: [f32; 4],
    pub caret: [f32; 4],
    /// Content viewport; endpoint rectangles are not clamped to it.
    pub content_bounds: [f32; 4],
    pub selection: Vec<[f32; 4]>,
    pub composition: Vec<[f32; 4]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ClipSnapshot {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radii: Option<[[f32; 2]; 4]>,
    pub bounds: [f32; 4],
    pub radius: f32,
    /// A rotating, skewing or mirroring affine applied to the rounded box;
    /// axis-aligned scales fold into `bounds` instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transform: Option<[f64; 6]>,
}
impl ClipSnapshot {
    pub(crate) fn rounded_box(self) -> crate::scene::border::RoundedBox {
        let radius = self
            .radius
            .max(0.0)
            .min(self.bounds[2].min(self.bounds[3]) / 2.0);
        crate::scene::border::RoundedBox::normalized(
            self.bounds.map(f64::from),
            self.radii
                .unwrap_or([[radius; 2]; 4])
                .map(|pair| pair.map(f64::from)),
        )
    }
    pub(crate) fn affine(self) -> Option<Affine> {
        self.transform.map(Affine::new)
    }
    /// The axis-aligned box the clip shape covers.
    pub(crate) fn extent(self) -> [f32; 4] {
        let Some(transform) = self.affine() else {
            return self.bounds;
        };
        let [x, y, w, h] = self.bounds.map(f64::from);
        let b = transform.transform_rect_bbox(vello_cpu::kurbo::Rect::new(x, y, x + w, y + h));
        [b.x0, b.y0, b.width(), b.height()].map(|v| v as f32)
    }
    pub(crate) fn contains(self, point: [f32; 2]) -> bool {
        let point = match self.affine() {
            Some(transform) => {
                let local = transform.inverse()
                    * vello_cpu::kurbo::Point::new(f64::from(point[0]), f64::from(point[1]));
                [local.x as f32, local.y as f32]
            }
            None => point,
        };
        self.rounded_box().contains(point.map(f64::from))
    }
    pub(crate) fn intersects(self, bounds: [f32; 4]) -> bool {
        // Transformed shapes cull by their extent; paint clips them exactly.
        if self.transform.is_some() {
            let [_, _, w, h] = intersect(self.extent(), bounds);
            return w > 0.0 && h > 0.0;
        }
        if self.radii.is_some() {
            return self.rounded_box().intersects(bounds.map(f64::from));
        }
        let [x, y, w, h] = intersect(self.bounds, bounds);
        if w <= 0.0 || h <= 0.0 {
            return false;
        }
        let [left, top, width, height] = self.bounds;
        let r = self.radius.min(width.min(height) / 2.0).max(0.0);
        let px = (left + width / 2.0).clamp(x, x + w);
        let py = (top + height / 2.0).clamp(y, y + h);
        // A side of exactly two radii leaves the far bound an ulp under the near one.
        let dx = px - px.max(left + r).min(left + width - r);
        let dy = py - py.max(top + r).min(top + height - r);
        dx * dx + dy * dy <= r * r
    }
    pub(crate) fn path(self) -> vello_cpu::kurbo::BezPath {
        let path = if self.radii.is_some() {
            self.rounded_box().path()
        } else {
            let [x, y, w, h] = self.bounds;
            RoundedRect::new(
                x as f64,
                y as f64,
                (x + w) as f64,
                (y + h) as f64,
                self.radius as f64,
            )
            .to_path(0.1)
        };
        match self.affine() {
            Some(transform) => transform * path,
            None => path,
        }
    }
    /// The clip in device pixels.
    pub(crate) fn scaled(mut self, scale: f32) -> Self {
        if let Some(transform) = self.affine() {
            self.transform = Some((Affine::scale(f64::from(scale)) * transform).as_coeffs());
            return self;
        }
        self.bounds = self.bounds.map(|value| value * scale);
        self.radius *= scale;
        self.radii = self
            .radii
            .map(|radii| radii.map(|pair| pair.map(|value| value * scale)));
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScrollAxis {
    Horizontal,
    Vertical,
}

impl ScrollAxis {
    pub(crate) fn index(self) -> usize {
        match self {
            Self::Horizontal => 0,
            Self::Vertical => 1,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScrollSnapshot {
    /// A right-to-left horizontal scroll: offsets grow toward the left.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rtl: bool,
    /// `overscroll-behavior: contain`: leftover distance never reaches ancestors.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub contain: bool,
    /// Resolved layout edges, including borders, in top/right/bottom/left order.
    #[serde(skip)]
    pub(crate) content_insets: [f32; 4],
    #[serde(skip)]
    pub(crate) content_size: [f32; 2],
    pub axis: ScrollAxis,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_reach_start: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_reach_end: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_scroll_edge: Option<u64>,
    pub id: String,
    pub parent: Option<String>,
    pub offset: f32,
    pub max_offset: f32,
    /// Offsets a `scroll-snap-type` region settles on, ascending.
    #[serde(skip)]
    pub(crate) snap: Vec<f32>,
    /// `snap-always`: a fling stops at the next snap point.
    #[serde(skip)]
    pub(crate) snap_stop: bool,
    /// `bind`: the snap point the View wants it on, and where to report the one it lands on.
    #[serde(skip)]
    pub(crate) snap_index: Option<usize>,
    #[serde(skip)]
    pub(crate) on_snap: Option<u64>,
    #[serde(skip)]
    pub(crate) on_visible: Option<u64>,
    /// A list anchor with a `duration`: where its row sits now, for the host to scroll to.
    #[serde(skip)]
    pub(crate) glide: Option<Glide>,
    /// A list's gap between rows, resolved (an `em` step in px).
    #[serde(skip)]
    pub(crate) row_gap: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Glide {
    /// The encoded anchor, which later frames re-aim by.
    pub key: String,
    /// The anchor changed with this frame: a glide starts from where the region is.
    pub start: bool,
    pub to: f32,
    pub duration_ms: f32,
}

pub struct Frame {
    pub pixels: Pixmap,
    pub nodes: Vec<NodeSnapshot>,
}

pub(crate) fn intersect(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let x = a[0].max(b[0]);
    let y = a[1].max(b[1]);
    [
        x,
        y,
        (a[0] + a[2]).min(b[0] + b[2]).max(x) - x,
        (a[1] + a[3]).min(b[1] + b[3]).max(y) - y,
    ]
}
