//! The accessibility tree an adapter publishes: roles, names, values, states,
//! actions, relations and geometry. Adapters map it to OS APIs and nothing else.
use super::ids::SemanticIds;
use crate::interaction::frame::{
    PresentedFrame, clickable, editable, slider_enabled, steppable, visible, zoomable,
};
use crate::scene::node::{NodeSnapshot, ScrollAxis};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    Button,
    CheckBox,
    Switch,
    RadioGroup,
    RadioButton,
    ComboBox,
    TextField,
    ScrollView,
    HorizontalScrollView,
    Image,
    Slider,
    Text,
    Link,
    Heading,
    List,
    ListItem,
    Dialog,
    Alert,
    Status,
    /// A two-dimensional set of cells (a date picker's month).
    Grid,
    /// One cell of a grid; actionable when it is a button.
    GridCell,
    /// A column header cell of a grid.
    ColumnHeader,
    /// A row header cell of a grid.
    RowHeader,
    /// A set of options to choose one from (a picker column).
    ListBox,
    /// One choice of a list box.
    Option,
    /// A popover of actions.
    Menu,
    /// One action of a menu; a button.
    MenuItem,
    /// A video player's picture; its media state rides on the node.
    Video,
    /// An amount done; its range is absent while indeterminate.
    ProgressBar,
    /// A dialog that interrupts with something to confirm or acknowledge.
    AlertDialog,
    /// Related content read as one named set.
    Group,
    /// A short description shown beside the control it describes.
    Tooltip,
    /// A row of tabs; one tab stop, arrows move between them.
    TabList,
    /// One tab of a tab list; a button.
    Tab,
    /// The content a tab shows.
    TabPanel,
    /// A row of controls sharing one tab stop.
    Toolbar,
    /// A hierarchy of items; `level` carries each item's depth.
    Tree,
    /// One item of a tree; a button, expandable when it states `expanded`.
    TreeItem,
    /// A row of a grid.
    Row,
    /// A menu item with a checked state.
    MenuItemCheckBox,
    /// One of a set of menu items, only one checked.
    MenuItemRadio,
    /// An embedded web document (`<webview>`).
    WebView,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Action {
    Click,
    ScrollForward,
    ScrollBackward,
    SetText,
    SetSelection,
    SetProgress,
    ShowOnScreen,
    /// Copy the selection: selected static text, or an editor's (not a secure one).
    Copy,
    /// Copy and delete an enabled, non-secure editor's selection.
    Cut,
    /// Replace an enabled, non-secure editor's selection with the clipboard.
    Paste,
    /// One of a node's `aria-actions`, by position, named by its control.
    Custom {
        index: usize,
        label: String,
    },
    /// Close the dialog, as Escape or back would.
    Dismiss,
    /// An `onPinch` element's zoom actions; platforms label them from the SDK catalogue.
    ZoomIn,
    ZoomOut,
    /// A `reorderHandle`'s child one place earlier or later; labelled from the SDK catalogue.
    MoveBackward,
    MoveForward,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Range {
    pub min: f64,
    pub max: f64,
    pub value: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TextField {
    /// Displayed text; secure values are masked.
    pub text: String,
    pub hint: String,
    pub secure: bool,
    pub multiline: bool,
    /// Logical UTF-16 selection while focused.
    pub selection: Option<[u32; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticNode {
    pub id: u32,
    pub index: usize,
    pub role: Role,
    /// Spoken text: label, image alternative or content text.
    pub name: String,
    /// Visible text content, distinct from an explicit label.
    pub text: String,
    pub test_id: String,
    /// Logical bounds in surface coordinates; empty when clipped away.
    pub bounds: [f32; 4],
    pub visible: bool,
    pub enabled: bool,
    pub focusable: bool,
    pub clickable: bool,
    pub focused: bool,
    pub checked: Option<bool>,
    /// Partly checked: assistive tech hears mixed.
    pub mixed: bool,
    pub scrollable: bool,
    pub range: Option<Range>,
    /// A slider whose track runs up, `aria-orientation="vertical"`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub vertical: bool,
    pub text_field: Option<TextField>,
    /// Virtual id of the containing container.
    pub parent: Option<u32>,
    pub children: Vec<u32>,
    /// Row within its composite or list and the item count.
    pub position: Option<(usize, usize)>,
    pub actions: Vec<Action>,
    /// 1..6 for headings.
    pub heading_level: Option<u8>,
    /// A tree item's depth, 1..32.
    pub level: Option<u8>,
    /// `page`, `step`, `location`, `date` or `true`: the current item of its set, for the adapters to speak.
    pub current: Option<String>,
    /// `polite` or `assertive`: announce text changes.
    pub live_region: Option<String>,
    /// Selected range of selectable static text, as UTF-16 offsets.
    pub text_selection: Option<[u32; 2]>,
    /// Authored states; `None` when the element has no such state.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expanded: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub busy: Option<bool>,
    /// A select's shown value: the chosen option's label, else its placeholder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// A scroll region's position and extent along its axis, in logical pixels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scroll: Option<ScrollPosition>,
    /// The text of the elements `aria-describedby` names, read after the name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The nodes `aria-controls` names that are mounted, in order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<u32>,
    /// `aria-autocomplete="list"`: the field offers suggestions in the list it controls.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autocomplete: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invalid: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    /// A header's `ascending` or `descending`; absent when unsorted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort: Option<String>,
    /// Focusable and shown, but presses and edits change nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read_only: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScrollPosition {
    pub offset: f32,
    pub max_offset: f32,
    pub horizontal: bool,
}

/// Nodes that convey information or accept input.
pub fn meaningful(node: &NodeSnapshot) -> bool {
    !node.accessibility_hidden.unwrap_or(false)
        && (!node.text.is_empty()
            || node.role.is_some()
            || node.scroll.is_some()
            || node.checked.is_some()
            || node.range.is_some()
            || node.input.is_some()
            || matches!(node.tag, "image" | "video" | "webview" | "canvas")
            || node.drag.is_some()
            || node.reorder_handle
            || !node.aria_actions.is_empty()
            || node.panel
            || node.tab_index == Some(-1)
            || steppable(node)
            || zoomable(node))
}

fn masked(input: &crate::scene::node::InputSnapshot) -> String {
    if let Some(display) = &input.display {
        return display.clone();
    }
    let value = input
        .edit
        .as_ref()
        .map(|edit| edit.text.as_str())
        .unwrap_or(&input.value);
    if input.secure {
        "\u{2022}".repeat(value.encode_utf16().count())
    } else {
        value.to_owned()
    }
}

/// The dev session's build-problems banner, outside the page's nodes. No page node gets this
/// id: [`crate::semantics::ids`] stops one short of it.
pub const PROBLEMS_ID: u32 = i32::MAX as u32;

pub struct Projection<'a> {
    pub frame: &'a PresentedFrame,
    pub ids: &'a SemanticIds,
    /// Keyboard focus ring, when the editor does not own focus.
    pub keyboard_focus: Option<usize>,
    /// An interrupted session leaves content readable but inert.
    pub inert: bool,
    /// Live snap points of `drag` elements, ahead of the frame once input moved them.
    pub drags: Option<&'a crate::interaction::drag::DragModel>,
    /// Host chrome, system bars and the keyboard over the root's edges (top, right, bottom,
    /// left): what lies under them is outside the viewport.
    pub obscured: [f32; 4],
    /// The smallest box a finger press reaches, logical pixels; 0 for a fine pointer.
    pub touch_target: f32,
}

impl Projection<'_> {
    /// Top-level semantic nodes; the rest are reached through their container.
    pub fn roots(&self) -> Vec<u32> {
        // The banner is drawn over everything, so it reads first.
        self.frame
            .problems
            .as_ref()
            .map(|_| PROBLEMS_ID)
            .into_iter()
            .chain(
                (0..self.frame.nodes.len())
                    .filter(|index| self.published(*index) && self.container_of(*index).is_none())
                    .filter_map(|index| self.ids.id(index)),
            )
            .collect()
    }

    /// The banner as a button: it names the build's problems, carries every diagnostic as its
    /// text and value (what native accessibility and tree dumps report), and activating or
    /// copying it copies them.
    fn problems_node(&self) -> Option<SemanticNode> {
        let banner = self.frame.problems.as_ref()?;
        let count = banner
            .report
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("");
        Some(SemanticNode {
            id: PROBLEMS_ID,
            index: usize::MAX,
            role: Role::Button,
            name: format!("{count}: copy every error"),
            text: banner.report.clone(),
            test_id: "lx-dev-problems".to_owned(),
            bounds: banner.bounds,
            visible: true,
            enabled: true,
            focusable: true,
            clickable: true,
            focused: false,
            checked: None,
            mixed: false,
            scrollable: false,
            range: None,
            vertical: false,
            text_field: None,
            parent: None,
            children: Vec::new(),
            position: None,
            actions: vec![Action::Click, Action::Copy],
            heading_level: None,
            level: None,
            current: None,
            live_region: Some("polite".to_owned()),
            text_selection: None,
            pressed: None,
            selected: None,
            expanded: None,
            busy: None,
            value: Some(banner.report.clone()),
            scroll: None,
            description: None,
            controls: Vec::new(),
            autocomplete: None,
            invalid: None,
            required: None,
            sort: None,
            read_only: None,
        })
    }

    /// Every node, a container before its children: the order a screen reader's swipe walks,
    /// as Android's virtual tree yields it.
    pub fn reading_order(&self) -> Vec<u32> {
        let mut order = Vec::new();
        let mut pending: Vec<u32> = self.roots();
        pending.reverse();
        while let Some(id) = pending.pop() {
            order.push(id);
            if let Some(node) = self.node(id) {
                pending.extend(node.children.iter().rev());
            }
        }
        order
    }

    fn published(&self, index: usize) -> bool {
        let node = &self.frame.nodes[index];
        meaningful(node) && visible(node) && !self.covered(node)
    }

    /// A control a swipe row names in `aria-actions` stays out of linear navigation while the
    /// row rests closed over it: the row offers it as an action instead.
    fn covered(&self, node: &NodeSnapshot) -> bool {
        let Some(id) = &node.element_id else {
            return false;
        };
        self.frame.action_rows().iter().any(|&row| {
            let row = &self.frame.nodes[row];
            row.aria_actions.contains(id)
                && row.drag.as_ref().is_some_and(|drag| {
                    let at = self
                        .drags
                        .and_then(|drags| drags.target(&row.identity))
                        .unwrap_or(drag.index);
                    drag.points.get(at).is_some_and(|point| point.abs() < 0.5)
                })
        })
    }

    /// The controls a node's `aria-actions` names, in order, that the frame holds.
    pub fn action_targets(&self, node: &NodeSnapshot) -> Vec<usize> {
        node.aria_actions
            .iter()
            .filter_map(|id| {
                self.frame
                    .nodes
                    .iter()
                    .position(|other| other.element_id.as_ref() == Some(id))
            })
            .collect()
    }

    /// A published layout node with a role (or a scroll) groups the published nodes
    /// below it; unrolled wrappers collapse, so their content joins the next container up.
    fn is_container(&self, index: usize) -> bool {
        matches!(self.frame.nodes[index].tag, "view" | "scroll" | "list") && self.published(index)
    }

    /// The nearest container ancestor. Nodes are in preorder and identities extend
    /// their parent's, so ancestors precede `index` with a prefix identity.
    fn container_of(&self, index: usize) -> Option<usize> {
        self.frame
            .enclosing(index, |candidate| self.is_container(candidate))
    }

    fn contained(&self, index: usize) -> Vec<u32> {
        let identity = &self.frame.nodes[index].identity;
        let subtree = |other: &NodeSnapshot| {
            other.identity.len() > identity.len()
                && other.identity.starts_with(&**identity)
                && other.identity.as_bytes()[identity.len()] == b'/'
        };
        (index + 1..self.frame.nodes.len())
            .take_while(|other| subtree(&self.frame.nodes[*other]))
            .filter(|other| self.published(*other) && self.container_of(*other) == Some(index))
            .filter_map(|other| self.ids.id(other))
            .collect()
    }

    /// The topmost meaningful, visible node under a logical point, or the small control a
    /// finger there presses (`minimum` as in `press_hit`) when it lies inside it.
    pub fn hit(&self, point: [f32; 2], minimum: f32) -> Option<u32> {
        let exact = self.frame.reachable(point).find(|(_, node)| {
            meaningful(node)
                && visible(node)
                && !self.covered(node)
                && crate::interaction::frame::contains(node, point, false)
        });
        let reached = self
            .frame
            .press_hit(point, minimum)
            .filter(|index| Some(*index) != self.frame.hit(point))
            .filter(|index| {
                let node = &self.frame.nodes[*index];
                meaningful(node)
                    && !self.covered(node)
                    && exact
                        .is_none_or(|(_, exact)| crate::interaction::frame::descends(node, exact))
            });
        reached
            .or(exact.map(|(index, _)| index))
            .and_then(|index| self.ids.id(index))
    }

    pub fn node(&self, id: u32) -> Option<SemanticNode> {
        if id == PROBLEMS_ID {
            return self.problems_node();
        }
        let index = self.ids.index(id)?;
        if self.covered(self.frame.node(index)?) {
            return None;
        }
        self.reachable_node(id)
    }

    /// [`Self::node`] as input sees it: `aria-hidden` keeps a control from assistive tech, not
    /// from a tap, so a test id that targets one acts on it.
    pub fn acting_node(&self, id: u32) -> Option<SemanticNode> {
        let index = self.ids.index(id)?;
        if self.covered(self.frame.node(index)?) {
            return None;
        }
        self.semantic_node(id, true)
    }

    /// [`Self::node`] for a control a closed swipe row covers too, to name the row's actions.
    fn reachable_node(&self, id: u32) -> Option<SemanticNode> {
        self.semantic_node(id, false)
    }

    fn semantic_node(&self, id: u32, hidden: bool) -> Option<SemanticNode> {
        let index = self.ids.index(id)?;
        let node = self.frame.node(index)?;
        if !hidden && node.accessibility_hidden.unwrap_or(false) {
            return None;
        }
        // Links act like buttons: focusable, named by their text, clicked to activate.
        let button = matches!(node.tag, "button" | "link");
        let check = node.checked.is_some();
        let input = node.input.as_ref();
        let select = node.select.as_ref();
        let spin = input.is_some() && node.role.as_deref() == Some("spinbutton");
        let role = if select.is_some() {
            Role::ComboBox
        } else if input.is_some() {
            // An editable combobox (a typeahead) keeps its text field; platforms read both.
            if node.role.as_deref() == Some("combobox") {
                Role::ComboBox
            } else {
                Role::TextField
            }
        } else if let Some(scroll) = &node.scroll {
            if (node.tag == "list" && node.role.is_none()) || node.role.as_deref() == Some("list") {
                Role::List
            } else if scroll.axis == ScrollAxis::Horizontal {
                Role::HorizontalScrollView
            } else {
                Role::ScrollView
            }
        } else if node.range.is_some() {
            Role::Slider
        } else if check {
            if node.tag == "switch" {
                Role::Switch
            } else {
                Role::CheckBox
            }
        // A link button in a menu is a navigation row: a menu item that follows its `to`.
        } else if node.link && node.role.as_deref() != Some("menuitem") {
            Role::Link
        } else if let Some(role) = node.role.as_deref().filter(|role| {
            !button
                || matches!(
                    *role,
                    "gridcell"
                        | "columnheader"
                        | "rowheader"
                        | "option"
                        | "menuitem"
                        | "tab"
                        | "radio"
                        | "treeitem"
                        | "menuitemcheckbox"
                        | "menuitemradio"
                        | "combobox"
                )
        }) {
            match role {
                "heading" => Role::Heading,
                "list" => Role::List,
                "listitem" => Role::ListItem,
                "dialog" => Role::Dialog,
                "alert" => Role::Alert,
                "grid" => Role::Grid,
                "gridcell" => Role::GridCell,
                "columnheader" => Role::ColumnHeader,
                "rowheader" => Role::RowHeader,
                "listbox" => Role::ListBox,
                "option" => Role::Option,
                "menu" => Role::Menu,
                "menuitem" => Role::MenuItem,
                "progressbar" => Role::ProgressBar,
                "combobox" => Role::ComboBox,
                "alertdialog" => Role::AlertDialog,
                "group" => Role::Group,
                "tooltip" => Role::Tooltip,
                "img" => Role::Image,
                "tablist" => Role::TabList,
                "tab" => Role::Tab,
                "tabpanel" => Role::TabPanel,
                "radiogroup" => Role::RadioGroup,
                "radio" => Role::RadioButton,
                "toolbar" => Role::Toolbar,
                "tree" => Role::Tree,
                "treeitem" => Role::TreeItem,
                "row" => Role::Row,
                "menuitemcheckbox" => Role::MenuItemCheckBox,
                "menuitemradio" => Role::MenuItemRadio,
                _ => Role::Status,
            }
        } else if button || node.reorder_handle {
            Role::Button
        } else if zoomable(node) {
            // A named group with the zoom actions: never adjustable, whose swipes would step it.
            Role::Group
        } else if node.drag.is_some() || steppable(node) {
            // Moved between its snap points, or stepped through its values, it adjusts like a slider.
            Role::Slider
        } else if node.tag == "video" {
            Role::Video
        } else if node.tag == "webview" {
            Role::WebView
        } else if matches!(node.tag, "image" | "canvas") {
            Role::Image
        } else if node.panel {
            Role::Group
        } else {
            Role::Text
        };
        let label = node.accessibility_label.clone().unwrap_or_default();
        let name = if matches!(
            role,
            Role::Image
                | Role::Video
                | Role::WebView
                | Role::ProgressBar
                | Role::Slider
                | Role::RadioGroup
                | Role::List
                // A named `<List>` keeps its scrolling role and says its name.
                | Role::ScrollView
                | Role::HorizontalScrollView
                | Role::Dialog
                | Role::AlertDialog
                | Role::Group
                | Role::ComboBox
                | Role::Grid
                | Role::ListBox
                | Role::Menu
                | Role::TabList
                | Role::TabPanel
                | Role::Toolbar
                | Role::Tree
                | Role::Row
        ) || (matches!(
            role,
            Role::Heading
                | Role::ListItem
                | Role::Alert
                | Role::Status
                | Role::Tooltip
                | Role::GridCell
                | Role::ColumnHeader
                | Role::RowHeader
                | Role::Option
                | Role::MenuItem
                | Role::Tab
                | Role::TreeItem
                | Role::MenuItemCheckBox
                | Role::MenuItemRadio
        ) && !label.is_empty())
            || ((input.is_some() || node.reorder_handle) && !label.is_empty())
        {
            label
        } else {
            node.text.clone()
        };
        // Enabled is what the author wrote: a control without a handler is enabled but does nothing.
        // `aria-disabled` reads disabled and stays a reader and Tab stop.
        let mut enabled = !node.disabled
            && !node.aria_disabled
            && !node.inert
            && input.is_none_or(|input| input.enabled);
        // A read-only editor is selected and copied but never written.
        let read_only = node.read_only || input.is_some_and(|input| input.attributes.read_only);
        let mut actions = Vec::new();
        let mut focusable = button
            || check
            || input.is_some()
            || select.is_some()
            || (node.tag == "webview" && !node.disabled);
        if let Some(range) = &node.range {
            focusable = true;
            if slider_enabled(node) {
                actions.push(Action::SetProgress);
                if range.value < range.limit[1] {
                    actions.push(Action::ScrollForward);
                }
                if range.value > range.limit[0] {
                    actions.push(Action::ScrollBackward);
                }
            }
        }
        let drag = node.drag.as_ref().map(|drag| {
            let at = self
                .drags
                .and_then(|drags| drags.target(&node.identity))
                .unwrap_or(drag.index);
            (at, drag.points.len())
        });
        if let Some((at, count)) = drag {
            focusable = true;
            if at + 1 < count {
                actions.push(Action::ScrollForward);
            }
            if at > 0 {
                actions.push(Action::ScrollBackward);
            }
        }
        // A spinbutton editor steps through the Up and Down handlers its page gave `keys`.
        if spin && let Some((_, keys)) = &node.key_map {
            use crate::interaction::view::Key;
            if keys.contains(&Key::Up) {
                actions.push(Action::ScrollForward);
            }
            if keys.contains(&Key::Down) {
                actions.push(Action::ScrollBackward);
            }
        }
        // An `onPointer` element with a value is adjusted in place.
        if steppable(node)
            && let Some(value) = &node.progress
        {
            focusable = true;
            let now = value.now.unwrap_or(value.min);
            if now < value.max {
                actions.push(Action::ScrollForward);
            }
            if now > value.min {
                actions.push(Action::ScrollBackward);
            }
        }
        let children = if self.is_container(index) {
            self.contained(index)
        } else {
            Vec::new()
        };
        let parent = self
            .container_of(index)
            .and_then(|container| self.ids.id(container));
        let mut position = None;
        if let Some((row, count)) = self.composite_position(index) {
            position = Some((row, count));
        } else if role == Role::List {
            position = Some((0, self.list_items(node).count()));
        } else if role == Role::ListItem {
            // Items belong to their nearest list ancestor, by identity prefix.
            if let Some(list) = self.owning_list(node) {
                let row = self
                    .list_items(list)
                    .take_while(|(_, item)| item.identity != node.identity)
                    .count();
                position = Some((row, 1));
            }
        }
        let mut clickable = (clickable(node) || editable(node)) && node.range.is_none();
        if let Some(scroll) = &node.scroll {
            if scroll.offset < scroll.max_offset {
                actions.push(Action::ScrollForward);
            }
            if scroll.offset > 0.0 {
                actions.push(Action::ScrollBackward);
            }
        }
        let text_field = input.map(|input| {
            let writable = input.enabled && !input.attributes.read_only;
            if writable {
                actions.push(Action::SetText);
            }
            if input.enabled {
                actions.push(Action::SetSelection);
            }
            let selected = input
                .edit
                .as_ref()
                .is_some_and(|edit| edit.selection[0] != edit.selection[1]);
            if !input.secure && !self.inert {
                if selected {
                    actions.push(Action::Copy);
                }
                if writable {
                    if selected {
                        actions.push(Action::Cut);
                    }
                    actions.push(Action::Paste);
                }
            }
            TextField {
                text: masked(input),
                hint: input.placeholder.clone(),
                secure: input.secure,
                multiline: node.tag == "textarea",
                selection: input
                    .edit_token
                    .filter(|_| input.display.is_none())
                    .filter(|token| *token > 0)
                    .and(input.edit.as_ref())
                    .map(|edit| edit.selection),
            }
        });
        if node.selectable.is_some() && !self.inert {
            actions.push(Action::SetSelection);
            if node.selection_range.is_some_and(|[a, b]| a != b) {
                actions.push(Action::Copy);
            }
        }
        // A pinch has no single-pointer form: a reader zooms through two actions instead.
        if zoomable(node) && !self.inert {
            focusable = true;
            actions.push(Action::ZoomIn);
            actions.push(Action::ZoomOut);
            // It pans by a reader's scroll when it hears `onWheel`, as Page keys pan it.
            if node.on_wheel_event.is_some() && !actions.contains(&Action::ScrollForward) {
                actions.push(Action::ScrollForward);
                actions.push(Action::ScrollBackward);
            }
        }
        if let Some((container, place)) = crate::interaction::view::handle_place(self.frame, index)
            && let Some((place, count)) =
                crate::interaction::view::place_in(self.frame, container, place)
        {
            focusable = true;
            if place > 0 {
                actions.push(Action::MoveBackward);
            }
            if place + 1 < count {
                actions.push(Action::MoveForward);
            }
        }
        for (position, target) in self.action_targets(node).into_iter().enumerate() {
            // A surface that offers actions is a reader stop, as a swipe row is.
            focusable = true;
            let label = self
                .ids
                .id(target)
                .and_then(|id| self.reachable_node(id))
                .map(|target| target.name)
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| self.frame.nodes[target].text.clone());
            actions.push(Action::Custom {
                index: position,
                label,
            });
        }
        if (node.modal && self.frame.nodes.iter().any(|node| node.close_request))
            || crate::interaction::frame::dismissable(&self.frame.nodes, node)
        {
            actions.push(Action::Dismiss);
        }
        if meaningful(node) {
            actions.push(Action::ShowOnScreen);
        }
        if self.inert {
            enabled = false;
            clickable = false;
        }
        if clickable {
            actions.push(Action::Click);
        }
        // A determinate progressbar reads its `aria-valuetext`, else its share as a percentage.
        let progress = node
            .progress
            .as_ref()
            .filter(|_| role == Role::ProgressBar || steppable(node) || spin)
            .and_then(|progress| {
                let now = progress.now?.clamp(progress.min, progress.max);
                let share = (now - progress.min) / (progress.max - progress.min);
                let text = progress
                    .text
                    .clone()
                    .unwrap_or_else(|| format!("{}%", (share * 100.0).round()));
                Some((
                    Range {
                        min: progress.min,
                        max: progress.max,
                        value: now,
                    },
                    text,
                ))
            });
        let focused = match input {
            Some(input) => input.edit_token.is_some_and(|token| token > 0),
            None => self.keyboard_focus == Some(index),
        };
        Some(SemanticNode {
            id,
            index,
            role,
            name,
            text: node.text.clone(),
            test_id: node.test_id.clone(),
            bounds: node.visible_bounds,
            visible: visible(node),
            enabled,
            focusable,
            clickable,
            focused,
            checked: node.checked.or(node.states[6]),
            mixed: node.mixed,
            scrollable: node
                .scroll
                .as_ref()
                .is_some_and(|scroll| scroll.max_offset > 0.0),
            range: node
                .range
                .as_ref()
                // A thumb that shares its track reports the values it can reach.
                .map(|range| Range {
                    min: range.limit[0],
                    max: range.limit[1],
                    value: range.value,
                })
                .or_else(|| progress.as_ref().map(|(range, _)| range.clone()))
                // Any drag element reports its point, whatever role it keeps (a sheet, a swipe row).
                .or_else(|| {
                    drag.map(|(at, count)| Range {
                        min: 1.0,
                        max: count as f64,
                        value: (at + 1) as f64,
                    })
                }),
            vertical: node.range.as_ref().is_some_and(|range| range.vertical),
            text_field,
            parent,
            children,
            position,
            actions,
            heading_level: node.heading_level.or((role == Role::Heading).then_some(2)),
            level: if role == Role::TreeItem {
                self.nested_tree(index)
                    .then(|| node.aria_level.unwrap_or(1))
            } else {
                node.aria_level
            },
            current: node.aria_current.clone(),
            live_region: node.live_region.clone(),
            text_selection: node.selection_range,
            pressed: node.states[0],
            selected: node.states[1],
            expanded: node.states[2],
            busy: node.states[3],
            value: select
                .map(|_| node.text.clone())
                .filter(|text| !text.is_empty())
                .or_else(|| progress.map(|(_, text)| text))
                // A combobox button says what is chosen.
                .or_else(|| {
                    node.progress
                        .as_ref()
                        .filter(|_| node.role.as_deref() == Some("combobox"))
                        .and_then(|value| value.text.clone())
                })
                .or_else(|| node.range.as_ref().and_then(|range| range.text.clone())),
            scroll: node.scroll.as_ref().map(|scroll| ScrollPosition {
                offset: scroll.offset,
                max_offset: scroll.max_offset,
                horizontal: scroll.axis == ScrollAxis::Horizontal,
            }),
            description: self.description(node),
            controls: self.controlled(node),
            autocomplete: node.autocomplete.clone(),
            invalid: node.states[4],
            required: node.states[5],
            sort: node.aria_sort.clone(),
            read_only: read_only.then_some(true),
        })
    }

    /// Whether tree item `index` sits in a tree with more than one level; a flat one speaks none.
    fn nested_tree(&self, index: usize) -> bool {
        use crate::interaction::composite::{Composite, Composites};
        let composites = Composites::new(self.frame);
        let Some((tree, Composite::Tree)) = composites.container_of(index) else {
            return self.frame.nodes[index]
                .aria_level
                .is_some_and(|level| level > 1);
        };
        (0..self.frame.nodes.len()).any(|item| {
            composites.container_of(item) == Some((tree, Composite::Tree))
                && self.frame.nodes[item]
                    .aria_level
                    .is_some_and(|level| level > 1)
        })
    }

    /// A composite's item count as `(0, n)`, or an item's place in it as `(row, 1)`, the way radio
    /// groups and lists carry theirs. Tree items count within their own level run.
    fn composite_position(&self, index: usize) -> Option<(usize, usize)> {
        use crate::interaction::composite::{Composite, Composites};
        let node = &self.frame.nodes[index];
        let item = matches!(
            node.role.as_deref(),
            Some(
                "tab"
                    | "radio"
                    | "option"
                    | "menuitem"
                    | "menuitemcheckbox"
                    | "menuitemradio"
                    | "treeitem"
            )
        );
        if !item && Composite::of(node).is_none_or(|kind| kind == Composite::Toolbar) {
            return None;
        }
        let composites = Composites::new(self.frame);
        if Composite::of(node).is_some() {
            let count = (0..self.frame.nodes.len())
                .filter(|item| {
                    composites
                        .container_of(*item)
                        .is_some_and(|(c, _)| c == index)
                })
                .count();
            return Some((0, count));
        }
        let (container, kind) = composites
            .container_of(index)
            .filter(|(_, kind)| *kind != Composite::Toolbar)?;
        let level = |item: usize| self.frame.nodes[item].aria_level.unwrap_or(1);
        let earlier = (0..index).rev().filter(|item| {
            composites
                .container_of(*item)
                .is_some_and(|(c, _)| c == container)
        });
        let row = if kind == Composite::Tree {
            // Siblings back to the parent: items one level deeper belong to an earlier sibling.
            earlier
                .take_while(|item| level(*item) >= level(index))
                .filter(|item| level(*item) == level(index))
                .count()
        } else {
            earlier.count()
        };
        Some((row, 1))
    }

    /// The semantic ids of the elements `node` controls; an id the frame lacks is dropped and
    /// logged once.
    fn controlled(&self, node: &NodeSnapshot) -> Vec<u32> {
        node.controls
            .iter()
            .filter_map(|id| {
                let found = self
                    .frame
                    .nodes
                    .iter()
                    .position(|other| other.element_id.as_ref() == Some(id))
                    .and_then(|at| self.ids.id(at));
                if found.is_none() {
                    missing_control(id);
                }
                found
            })
            .collect()
    }

    /// What `aria-describedby` names, in order: each element's label, else its text and its
    /// subtree's; ids the frame lacks are skipped.
    fn description(&self, node: &NodeSnapshot) -> Option<String> {
        let nodes = &self.frame.nodes;
        let parts: Vec<String> = node
            .described_by
            .iter()
            .filter_map(|id| {
                let at = nodes
                    .iter()
                    .position(|other| other.element_id.as_ref() == Some(id))?;
                let target = &nodes[at];
                if let Some(label) = target
                    .accessibility_label
                    .as_deref()
                    .filter(|l| !l.is_empty())
                {
                    return Some(label.to_owned());
                }
                // A text node's runs are in its text already.
                let mut covered: Option<String> = None;
                let blocks: Vec<&str> = std::iter::once(target)
                    .chain(readable_descendants(nodes, at))
                    .filter(|other| {
                        if covered
                            .as_ref()
                            .is_some_and(|under| other.identity.starts_with(under.as_str()))
                        {
                            return false;
                        }
                        let read = !other.text.trim().is_empty();
                        if read {
                            covered = Some(format!("{}/", other.identity));
                        }
                        read
                    })
                    .map(|other| other.text.trim())
                    .collect();
                (!blocks.is_empty()).then(|| join_blocks(blocks))
            })
            .collect();
        (!parts.is_empty()).then(|| join_blocks(parts.iter().map(String::as_str)))
    }

    /// The `list` whose identity is the longest ancestor path of `item`'s.
    fn owning_list(&self, item: &NodeSnapshot) -> Option<&NodeSnapshot> {
        let identity: &str = &item.identity;
        identity.rmatch_indices('/').find_map(|(cut, _)| {
            self.frame
                .indices_of(&identity[..cut])
                .iter()
                .rev()
                .map(|&at| &self.frame.nodes[at])
                .find(|list| list.role.as_deref() == Some("list"))
        })
    }

    fn list_items<'a>(
        &'a self,
        list: &'a NodeSnapshot,
    ) -> impl Iterator<Item = (usize, &'a NodeSnapshot)> + 'a {
        self.frame
            .nodes
            .iter()
            .enumerate()
            .filter(move |(_, item)| {
                item.role.as_deref() == Some("listitem")
                    && !item.accessibility_hidden.unwrap_or(false)
                    && self
                        .owning_list(item)
                        .is_some_and(|owner| owner.identity == list.identity)
            })
    }

    /// The node holding input focus: the active editor, else the keyboard focus ring.
    pub fn input_focus(&self) -> Option<u32> {
        self.frame
            .nodes
            .iter()
            .position(|node| {
                editable(node)
                    && visible(node)
                    && node
                        .input
                        .as_ref()
                        .is_some_and(|input| input.edit_token.is_some_and(|token| token > 0))
            })
            .or(self.keyboard_focus)
            .and_then(|index| self.ids.id(index))
    }
}

/// Announcements caused by moving from one presented frame to the next.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Event {
    TextChanged {
        id: u32,
        before: String,
        after: String,
        secure: bool,
    },
    SelectionChanged {
        id: u32,
        text: String,
        start: u32,
        end: u32,
        secure: bool,
    },
    ValueChanged {
        id: u32,
    },
    /// A live region's spoken text changed; `assertive` interrupts speech.
    Announce {
        id: u32,
        text: String,
        assertive: bool,
    },
    ContentChanged,
}

/// What a live region says: its own text, else its visible descendants' text in order.
fn missing_control(id: &str) {
    static LOGGED: std::sync::Mutex<Option<std::collections::HashSet<String>>> =
        std::sync::Mutex::new(None);
    let mut logged = LOGGED.lock().unwrap_or_else(|p| p.into_inner());
    let logged = logged.get_or_insert_with(Default::default);
    // Bounded: a page that renames ids forever stops logging rather than growing.
    if logged.len() < 256 && logged.insert(id.to_owned()) {
        log::warn!(target: "lingxia_view", "aria-controls names \"{id}\", which is not mounted");
    }
}

fn spoken(frame: &PresentedFrame, at: usize) -> String {
    let node = &frame.nodes[at];
    if !node.text.is_empty() {
        return node.text.clone();
    }
    readable_descendants(&frame.nodes, at)
        .filter(|other| !other.text.is_empty())
        .map(|other| other.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The nodes under `nodes[at]`, in order, without any `aria-hidden` subtree: hidden text is
/// never read into another node's name or description.
/// Blocks read with a pause: ", " between them, or one space after a block that already ends in
/// terminal punctuation, so a reader never hears doubled punctuation.
fn join_blocks<'a>(blocks: impl IntoIterator<Item = &'a str>) -> String {
    let mut out = String::new();
    for block in blocks {
        if let Some(last) = out.chars().last() {
            let ended = matches!(
                last,
                '.' | '!' | '?' | ':' | ';' | '。' | '！' | '？' | '：' | '；'
            );
            out.push_str(if ended { " " } else { ", " });
        }
        out.push_str(block);
    }
    out
}

fn readable_descendants(nodes: &[NodeSnapshot], at: usize) -> impl Iterator<Item = &NodeSnapshot> {
    let prefix = format!("{}/", nodes[at].identity);
    let mut hidden: Option<String> = None;
    nodes[at + 1..]
        .iter()
        .take_while(move |other| other.identity.starts_with(&prefix))
        .filter(move |other| {
            if let Some(under) = &hidden
                && other.identity.starts_with(under.as_str())
            {
                return false;
            }
            if other.accessibility_hidden.unwrap_or(false) {
                hidden = Some(format!("{}/", other.identity));
                return false;
            }
            true
        })
}

pub fn changes(
    previous: Option<&PresentedFrame>,
    next: &PresentedFrame,
    ids: &SemanticIds,
) -> Vec<Event> {
    let mut events = semantic_changes(previous, next, ids);
    let changed = previous.is_none_or(|previous| !previous.same_content(next));
    if changed {
        events.push(Event::ContentChanged);
    }
    events
}

/// Text, value, selection and live-region changes, without the whole-frame content compare.
pub fn semantic_changes(
    previous: Option<&PresentedFrame>,
    next: &PresentedFrame,
    ids: &SemanticIds,
) -> Vec<Event> {
    let same_layout = previous.is_some_and(|frame| frame.same_layout(next));
    let before: std::collections::HashMap<&str, usize> = if same_layout {
        std::collections::HashMap::new()
    } else {
        previous
            .map(|frame| {
                frame
                    .nodes
                    .iter()
                    .enumerate()
                    .map(|(index, node)| (node.identity.as_ref(), index))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut events = Vec::new();
    for (index, node) in next.nodes.iter().enumerate() {
        // An alert speaks when it appears, not only when it changes; a status waits for a change.
        if !same_layout
            && previous.is_some()
            && !before.contains_key(node.identity.as_ref())
            && node.role.as_deref() == Some("alert")
            && let Some(kind) = &node.live_region
            && !node.accessibility_hidden.unwrap_or(false)
            && let Some(id) = ids.id(index)
        {
            let text = spoken(next, index);
            if !text.is_empty() {
                events.push(Event::Announce {
                    id,
                    text,
                    assertive: kind == "assertive",
                });
            }
        }
        let prior_at = if same_layout {
            Some(index)
        } else {
            before.get(node.identity.as_ref()).copied()
        };
        let prior = prior_at.and_then(|at| previous?.nodes.get(at));
        let (Some(id), Some(prior), Some(prior_at)) = (ids.id(index), prior, prior_at) else {
            continue;
        };
        if let (Some(input), Some(old)) = (&node.input, &prior.input) {
            let selection = |input: &crate::scene::node::InputSnapshot| {
                input
                    .edit_token
                    .filter(|t| *t > 0)
                    .and(input.edit.as_ref())
                    .map(|edit| edit.selection)
            };
            fn raw_text(input: &crate::scene::node::InputSnapshot) -> &str {
                input
                    .edit
                    .as_ref()
                    .map_or(input.value.as_str(), |edit| edit.text.as_str())
            }
            let text_same = input.display == old.display
                && input.secure == old.secure
                && raw_text(input) == raw_text(old);
            let sel_next = selection(input);
            let sel_changed = sel_next.is_some() && selection(old) != sel_next;
            if !text_same || sel_changed {
                let (value, was) = (masked(input), masked(old));
                if value != was {
                    events.push(Event::TextChanged {
                        id,
                        before: was.clone(),
                        after: value.clone(),
                        secure: input.secure,
                    });
                }
                if let Some([start, end]) = sel_next
                    && (sel_changed || value != was)
                {
                    events.push(Event::SelectionChanged {
                        id,
                        text: value,
                        start,
                        end,
                        secure: input.secure,
                    });
                }
            }
        }
        if let (Some(range), Some(old)) = (&node.range, &prior.range)
            && range.value != old.value
        {
            events.push(Event::ValueChanged { id });
        }
        // A stepped element or spinbutton moved to another value.
        if let (Some(value), Some(old)) = (&node.progress, &prior.progress)
            && node.role.as_deref() != Some("progressbar")
            && value.now != old.now
        {
            events.push(Event::ValueChanged { id });
        }
        // The option an editor's keys point at changed: it is spoken while focus stays in the text.
        if node.active_descendant != prior.active_descendant
            && let Some(active) = &node.active_descendant
            && let Some(option) = next
                .nodes
                .iter()
                .position(|other| other.element_id.as_deref() == Some(active))
        {
            let text = next.nodes[option]
                .accessibility_label
                .clone()
                .filter(|label| !label.is_empty())
                .unwrap_or_else(|| spoken(next, option));
            if !text.is_empty() {
                events.push(Event::Announce {
                    id,
                    text,
                    assertive: false,
                });
            }
        }
        if let (Some(kind), Some(previous)) = (&node.live_region, previous)
            && !node.accessibility_hidden.unwrap_or(false)
        {
            let text = spoken(next, index);
            if !text.is_empty() && text != spoken(previous, prior_at) {
                events.push(Event::Announce {
                    id,
                    text,
                    assertive: kind == "assertive",
                });
            }
        }
    }
    events
}

#[cfg(test)]
mod index_tests {
    use super::*;

    fn frame(render: &str) -> PresentedFrame {
        let source =
            crate::session::tests::source(&format!("function render(){{return {render}}}"));
        let mut page = crate::ViewSession::new(&source).unwrap();
        let display = page.layout(300, 400, 1.0).unwrap();
        PresentedFrame::new(
            crate::session::lifecycle::CommitTicket::new(1),
            1.0,
            display.nodes,
        )
    }

    /// Nested lists, groups, scrolls, radio groups and wrappers: `rows` rows.
    fn page(rows: usize) -> String {
        format!(
            "h('page',{{}},h('scroll',{{}},h('view',{{role:'list','aria-label':'Feed'}},...Array.from({{length:{rows}}},(_,i)=>h('view',{{key:String(i),role:i%3?'listitem':'group','aria-label':'Row '+i}},h('view',{{}},h('text',{{}},'Title '+i),h('view',{{role:'list'}},h('button',{{onClick(){{}}}},'Open '+i),h('view',{{role:'listitem'}},h('text',{{}},'Note '+i)))),h('checkbox',{{value:i%2==0,'aria-label':'Pick '+i,onChange(){{}}}}))))),h('view',{{role:'radiogroup','aria-label':'Size'}},h('button',{{role:'radio','aria-checked':true,onClick(){{}}}},'S'),h('button',{{role:'radio','aria-checked':false,onClick(){{}}}},'M')))"
        )
    }

    fn projection<'a>(frame: &'a PresentedFrame, ids: &'a SemanticIds) -> Projection<'a> {
        Projection {
            frame,
            ids,
            keyboard_focus: None,
            inert: false,
            drags: None,
            obscured: [0.0; 4],
            touch_target: 0.0,
        }
    }

    #[test]
    fn containers_and_lists_found_through_the_frame_index_match_a_scan_of_every_node() {
        let frame = frame(&page(40));
        let mut ids = SemanticIds::default();
        ids.update(frame.nodes.iter().map(|n| n.identity.as_ref()));
        let projection = projection(&frame, &ids);
        let scanned = |index: usize| {
            let node = &frame.nodes[index];
            (0..index).rev().find(|&candidate| {
                let ancestor = &frame.nodes[candidate].identity;
                node.identity.len() > ancestor.len()
                    && node.identity.starts_with(&**ancestor)
                    && node.identity.as_bytes()[ancestor.len()] == b'/'
                    && projection.is_container(candidate)
            })
        };
        let owner = |item: &NodeSnapshot| {
            frame
                .nodes
                .iter()
                .filter(|list| {
                    list.role.as_deref() == Some("list")
                        && item.identity.starts_with(&format!("{}/", list.identity))
                })
                .max_by_key(|list| list.identity.len())
                .map(|list| list.identity.clone())
        };
        let mut contained = 0;
        for index in 0..frame.nodes.len() {
            let node = &frame.nodes[index];
            assert_eq!(
                projection
                    .owning_list(node)
                    .map(|list| list.identity.clone()),
                owner(node),
                "node {index}"
            );
            assert_eq!(
                projection.container_of(index),
                scanned(index),
                "node {index}"
            );
            contained += usize::from(scanned(index).is_some());
        }
        assert!(contained > 200, "{contained} nodes inside a container");
    }

    // The tree of a 2,000-node page as Android fetches it: the reading order, then each node.
    #[test]
    #[ignore = "measurement: cargo test -p lingxia-view --lib accessibility_tree -- --ignored --nocapture"]
    fn accessibility_tree_cost() {
        let frame = frame(&page(240));
        let mut ids = SemanticIds::default();
        ids.update(frame.nodes.iter().map(|n| n.identity.as_ref()));
        let projection = projection(&frame, &ids);
        let started = std::time::Instant::now();
        let order = projection.reading_order();
        let nodes = order.iter().filter_map(|id| projection.node(*id)).count();
        println!(
            "{}-node page, {nodes} semantic nodes, reading order and every node: {} us",
            frame.nodes.len(),
            started.elapsed().as_micros()
        );
    }
}
