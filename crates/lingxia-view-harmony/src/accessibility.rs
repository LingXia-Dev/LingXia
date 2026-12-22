//! The XComponent's accessibility provider over the shared semantic projection:
//! ScreenReader and the UI test framework read the same nodes lxdev drives, so this
//! is where automation on HarmonyOS stands or falls. No role or state inference here.
use crate::{pages, sys};
use lingxia_view::interaction::view::{AccessibilityAction, AccessibilityEffect};
use lingxia_view::semantics::projection::{Action, Event, Role, SemanticNode};
use std::ffi::{CStr, CString, c_char};

/// The element id ArkUI asks for when it wants the provider's root.
const ROOT: i64 = -1;
/// The provider's own root element, parent of the projection's roots; semantic ids start at 1.
const VIRTUAL_ROOT: i32 = 0;
/// ArkUI's parent id for a provider root: it hangs under the XComponent itself.
const HOST_PARENT: i32 = -2_100_000;

/// Spoken phrases in the current language, which ArkTS sets from its resources, for the states
/// ArkUI has no field for. An empty phrase is left unsaid.
#[derive(Clone, Default)]
pub(crate) struct Phrases {
    /// The hint of a field driving a suggestion list.
    pub suggestions: String,
    /// The level template, `%1$s` the depth.
    pub level: String,
    pub mixed: String,
    pub expanded: String,
    pub collapsed: String,
    pub sorted_ascending: String,
    pub sorted_descending: String,
    pub current_page: String,
    pub current_step: String,
    pub current_location: String,
    pub current_date: String,
    pub current: String,
    pub read_only: String,
}

impl Phrases {
    /// From ArkTS's JSON object of phrases by name; a name it lacks stays empty.
    pub(crate) fn from_json(json: &str) -> Self {
        let value: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
        let get = |name: &str| value[name].as_str().unwrap_or_default().to_owned();
        Self {
            suggestions: get("suggestions"),
            level: get("level"),
            mixed: get("mixed"),
            expanded: get("expanded"),
            collapsed: get("collapsed"),
            sorted_ascending: get("sortedAscending"),
            sorted_descending: get("sortedDescending"),
            current_page: get("currentPage"),
            current_step: get("currentStep"),
            current_location: get("currentLocation"),
            current_date: get("currentDate"),
            current: get("current"),
            read_only: get("readOnly"),
        }
    }

    /// The states spoken before the description, in order: partly checked, value (a select's
    /// chosen label), expanded, level, sort, current, read-only.
    fn states(&self, node: &SemanticNode) -> Vec<String> {
        let current = node.current.as_deref().map(|current| match current {
            "page" => &self.current_page,
            "step" => &self.current_step,
            "location" => &self.current_location,
            "date" => &self.current_date,
            _ => &self.current,
        });
        let sort = match node.sort.as_deref() {
            Some("ascending") => Some(&self.sorted_ascending),
            Some("descending") => Some(&self.sorted_descending),
            _ => None,
        };
        let level = node
            .level
            .map(|depth| self.level.replace("%1$s", &depth.to_string()));
        [
            node.mixed.then(|| self.mixed.clone()),
            node.value.clone(),
            node.expanded.map(|open| {
                if open {
                    self.expanded.clone()
                } else {
                    self.collapsed.clone()
                }
            }),
            level,
            sort.cloned(),
            current.cloned(),
            (node.read_only == Some(true)).then(|| self.read_only.clone()),
        ]
        .into_iter()
        .flatten()
        .filter(|phrase| !phrase.is_empty())
        .collect()
    }
}

static STRINGS: std::sync::Mutex<Option<Phrases>> = std::sync::Mutex::new(None);

pub(crate) fn set_strings(phrases: Phrases) {
    *STRINGS.lock().unwrap_or_else(|p| p.into_inner()) = Some(phrases);
}

/// ArkUI component types; the screen reader speaks the role from these.
fn component_type(role: Role) -> &'static CStr {
    match role {
        Role::Button
        | Role::MenuItem
        | Role::GridCell
        | Role::Tab
        | Role::MenuItemCheckBox
        | Role::MenuItemRadio => c"Button",
        Role::TabList => c"Tabs",
        Role::Toolbar | Role::Row => c"Row",
        Role::CheckBox => c"Checkbox",
        Role::Switch => c"Toggle",
        Role::RadioGroup | Role::Group | Role::TabPanel => c"Column",
        Role::RadioButton => c"Radio",
        Role::ComboBox => c"Select",
        Role::TextField => c"TextInput",
        Role::ScrollView | Role::HorizontalScrollView => c"Scroll",
        Role::Image => c"Image",
        Role::Video => c"Video",
        Role::WebView => c"Web",
        Role::Slider => c"Slider",
        Role::ProgressBar => c"Progress",
        Role::List | Role::ListBox | Role::Menu | Role::Tree => c"List",
        Role::ListItem | Role::Option | Role::TreeItem => c"ListItem",
        Role::Grid => c"Grid",
        Role::Dialog | Role::AlertDialog => c"Dialog",
        Role::Text
        | Role::Link
        | Role::Heading
        | Role::Alert
        | Role::Status
        | Role::Tooltip
        | Role::ColumnHeader
        | Role::RowHeader => c"Text",
    }
}

fn actions(node: &SemanticNode, focused: bool) -> Vec<u32> {
    let mut out = vec![if focused {
        sys::ACTION_CLEAR_ACCESSIBILITY_FOCUS
    } else {
        sys::ACTION_GAIN_ACCESSIBILITY_FOCUS
    }];
    for action in &node.actions {
        out.push(match action {
            Action::Click => sys::ACTION_CLICK,
            Action::ScrollForward => sys::ACTION_SCROLL_FORWARD,
            Action::ScrollBackward => sys::ACTION_SCROLL_BACKWARD,
            Action::SetText => sys::ACTION_SET_TEXT,
            Action::SetSelection => sys::ACTION_SELECT_TEXT,
            Action::Copy => sys::ACTION_COPY,
            Action::Cut => sys::ACTION_CUT,
            Action::Paste => sys::ACTION_PASTE,
            // ArkUI has no progress or item actions: a slider steps by scroll actions and a
            // list box's items are elements of their own.
            Action::SetProgress if node.role == Role::Slider => sys::ACTION_SCROLL_FORWARD,
            Action::SetProgress | Action::ShowOnScreen => continue,
            // ArkUI action types are a closed set with no custom or dismiss action.
            Action::Custom { .. } | Action::Dismiss => continue,
            // Nor zoom: an `onPinch` element offers its reader only its `+`/`-` keys.
            Action::ZoomIn | Action::ZoomOut => continue,
            // Nor a move: a reorder handle moves its item by its arrow keys.
            Action::MoveBackward | Action::MoveForward => continue,
        });
    }
    if node.role == Role::Slider && out.contains(&sys::ACTION_SCROLL_FORWARD) {
        out.push(sys::ACTION_SCROLL_BACKWARD);
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Fills `info` for `node`; `scale` turns logical bounds into device pixels and `origin`
/// is the XComponent's top-left on screen.
///
/// # Safety
/// `info` must be a live element info ArkUI handed to a provider callback.
unsafe fn populate(
    info: *mut sys::ArkUI_AccessibilityElementInfo,
    node: &SemanticNode,
    accessibility_focused: bool,
    scale: f32,
    origin: [f32; 2],
) {
    let c = |text: &str| CString::new(text.replace('\0', "")).unwrap_or_default();
    let contents = c(node
        .text_field
        .as_ref()
        .map_or(node.text.as_str(), |field| field.text.as_str()));
    let name = c(&node.name);
    let [x, y, w, h] = node.bounds;
    let mut rect = sys::ArkUI_AccessibleRect {
        left_top_x: (origin[0] + x * scale) as i32,
        left_top_y: (origin[1] + y * scale) as i32,
        right_bottom_x: (origin[0] + (x + w) * scale) as i32,
        right_bottom_y: (origin[1] + (y + h) * scale) as i32,
    };
    let mut children: Vec<i64> = node.children.iter().map(|&id| i64::from(id)).collect();
    let kinds = actions(node, accessibility_focused);
    let mut actions: Vec<sys::ArkUI_AccessibleAction> = kinds
        .iter()
        .map(|&kind| sys::ArkUI_AccessibleAction {
            kind,
            description: std::ptr::null(),
        })
        .collect();
    // SAFETY: `info` is live for the callback; every pointer outlives its call.
    unsafe {
        sys::OH_ArkUI_AccessibilityElementInfoSetElementId(info, node.id as i32);
        sys::OH_ArkUI_AccessibilityElementInfoSetParentId(
            info,
            node.parent.map_or(VIRTUAL_ROOT, |p| p as i32),
        );
        sys::OH_ArkUI_AccessibilityElementInfoSetComponentType(
            info,
            // ArkUI's Select is a button: an editable combobox stays a text input.
            component_type(
                if node.text_field.is_some() && node.role == Role::ComboBox {
                    Role::TextField
                } else {
                    node.role
                },
            )
            .as_ptr(),
        );
        sys::OH_ArkUI_AccessibilityElementInfoSetContents(info, contents.as_ptr());
        if !node.name.is_empty() {
            sys::OH_ArkUI_AccessibilityElementInfoSetAccessibilityText(info, name.as_ptr());
        }
        // ArkUI has no invalid or required state: an error reaches the reader through the
        // description the field's `aria-describedby` names. Nor has it an `aria-controls`
        // relation: a field driving a suggestion list says so there too.
        let suggests = matches!(node.autocomplete.as_deref(), Some("list" | "both"))
            && !node.controls.is_empty();
        let phrases = STRINGS
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
            .unwrap_or_default();
        // Nor has it a mixed, expanded, level, sort, current or read-only state: those lead.
        let mut parts = phrases.states(node);
        parts.extend(node.description.clone());
        if suggests && !phrases.suggestions.is_empty() {
            parts.push(phrases.suggestions);
        }
        let description = (!parts.is_empty()).then(|| parts.join(", "));
        if let Some(description) = &description {
            let description = c(description);
            sys::OH_ArkUI_AccessibilityElementInfoSetAccessibilityDescription(
                info,
                description.as_ptr(),
            );
        }
        if let Some(field) = &node.text_field {
            let hint = c(&field.hint);
            sys::OH_ArkUI_AccessibilityElementInfoSetHintText(info, hint.as_ptr());
            sys::OH_ArkUI_AccessibilityElementInfoSetEditable(info, node.read_only != Some(true));
            sys::OH_ArkUI_AccessibilityElementInfoSetIsPassword(info, field.secure);
            if let Some([start, end]) = field.selection {
                sys::OH_ArkUI_AccessibilityElementInfoSetSelectedTextStart(info, start as i32);
                sys::OH_ArkUI_AccessibilityElementInfoSetSelectedTextEnd(info, end as i32);
            }
        }
        sys::OH_ArkUI_AccessibilityElementInfoSetScreenRect(info, &mut rect);
        sys::OH_ArkUI_AccessibilityElementInfoSetVisible(info, node.visible);
        sys::OH_ArkUI_AccessibilityElementInfoSetEnabled(info, node.enabled);
        sys::OH_ArkUI_AccessibilityElementInfoSetFocusable(info, node.focusable);
        sys::OH_ArkUI_AccessibilityElementInfoSetFocused(info, node.focused);
        sys::OH_ArkUI_AccessibilityElementInfoSetClickable(info, node.clickable);
        sys::OH_ArkUI_AccessibilityElementInfoSetScrollable(
            info,
            node.scrollable || node.scroll.is_some(),
        );
        sys::OH_ArkUI_AccessibilityElementInfoSetAccessibilityFocused(info, accessibility_focused);
        let checked = node.checked.or(node.pressed);
        sys::OH_ArkUI_AccessibilityElementInfoSetCheckable(info, checked.is_some());
        sys::OH_ArkUI_AccessibilityElementInfoSetChecked(info, checked.unwrap_or(false));
        sys::OH_ArkUI_AccessibilityElementInfoSetSelected(info, node.selected.unwrap_or(false));
        if let Some(range) = &node.range {
            let mut range = sys::ArkUI_AccessibleRangeInfo {
                min: range.min,
                max: range.max,
                current: range.value,
            };
            sys::OH_ArkUI_AccessibilityElementInfoSetRangeInfo(info, &mut range);
        }
        if let Some((index, count)) = node.position {
            sys::OH_ArkUI_AccessibilityElementInfoSetCurrentItemIndex(info, index as i32);
            sys::OH_ArkUI_AccessibilityElementInfoSetItemCount(info, count as i32);
        }
        sys::OH_ArkUI_AccessibilityElementInfoSetChildNodeIds(
            info,
            children.len() as i32,
            children.as_mut_ptr(),
        );
        sys::OH_ArkUI_AccessibilityElementInfoSetOperationActions(
            info,
            actions.len() as i32,
            actions.as_mut_ptr(),
        );
    }
    // The test id is the UI test framework's `By.id`; the setter is newer than API 23.
    if !node.test_id.is_empty()
        && let Some(set) = sys::optional(c"OH_ArkUI_AccessibilityElementInfoSetComponentIdentifier")
    {
        let set: unsafe extern "C" fn(
            *mut sys::ArkUI_AccessibilityElementInfo,
            *const c_char,
        ) -> i32 = unsafe { std::mem::transmute(set) };
        let id = c(&node.test_id);
        unsafe { set(info, id.as_ptr()) };
    }
}

/// The provider root: the XComponent's area, holding the projection's roots.
///
/// # Safety
/// `info` must be a live element info ArkUI handed to a provider callback.
unsafe fn populate_root(
    info: *mut sys::ArkUI_AccessibilityElementInfo,
    roots: &[u32],
    (width, height): (f32, f32),
    origin: [f32; 2],
) {
    let mut children: Vec<i64> = roots.iter().map(|&id| i64::from(id)).collect();
    let mut rect = sys::ArkUI_AccessibleRect {
        left_top_x: origin[0] as i32,
        left_top_y: origin[1] as i32,
        right_bottom_x: (origin[0] + width) as i32,
        right_bottom_y: (origin[1] + height) as i32,
    };
    // SAFETY: `info` is live for the callback; every pointer outlives its call.
    unsafe {
        sys::OH_ArkUI_AccessibilityElementInfoSetElementId(info, VIRTUAL_ROOT);
        sys::OH_ArkUI_AccessibilityElementInfoSetParentId(info, HOST_PARENT);
        sys::OH_ArkUI_AccessibilityElementInfoSetComponentType(info, c"root".as_ptr());
        sys::OH_ArkUI_AccessibilityElementInfoSetScreenRect(info, &mut rect);
        sys::OH_ArkUI_AccessibilityElementInfoSetVisible(info, true);
        sys::OH_ArkUI_AccessibilityElementInfoSetEnabled(info, true);
        sys::OH_ArkUI_AccessibilityElementInfoSetChildNodeIds(
            info,
            children.len() as i32,
            children.as_mut_ptr(),
        );
    }
}

/// The page a provider callback's instance id names.
fn token(instance: *const c_char) -> Option<i64> {
    // SAFETY: ArkUI passes back the NUL-terminated id it was registered with.
    unsafe { CStr::from_ptr(instance) }
        .to_str()
        .ok()?
        .parse()
        .ok()
}

unsafe fn find_by_id_main(
    instance: *const c_char,
    id: i64,
    mode: i32,
    _request: i32,
    list: *mut sys::ArkUI_AccessibilityElementInfoList,
) -> i32 {
    let Some(token) = token(instance) else {
        return sys::RESULT_FAILED;
    };
    pages::with(token, |page| {
        let (scale, origin) = page.adapter().placement();
        page.semantics(|projection, focus| {
            let Some(projection) = projection else {
                return sys::RESULT_FAILED;
            };
            let root = id == ROOT || id == i64::from(VIRTUAL_ROOT);
            let children = mode
                & (sys::SEARCH_PREFETCH_CHILDREN | sys::SEARCH_PREFETCH_RECURSIVE_CHILDREN)
                != 0;
            let recursive = mode & sys::SEARCH_PREFETCH_RECURSIVE_CHILDREN != 0;
            let roots = projection.roots();
            // The provider root comes first when asked for, or as the last predecessor.
            let mut with_root = root;
            let mut wanted: Vec<u32> = Vec::new();
            // Nodes whose children the prefetch adds: the provider root's are the roots.
            let mut below: Vec<u32>;
            if root {
                below = roots.clone();
            } else {
                let Some(node) = projection.node(id as u32) else {
                    return sys::RESULT_FAILED;
                };
                wanted.push(node.id);
                if mode & sys::SEARCH_PREFETCH_PREDECESSORS != 0 {
                    let mut parent = node.parent;
                    while let Some(id) = parent {
                        wanted.push(id);
                        parent = projection.node(id).and_then(|n| n.parent);
                    }
                    with_root = true;
                }
                if mode & sys::SEARCH_PREFETCH_SIBLINGS != 0 {
                    let siblings = match node.parent {
                        Some(parent) => projection
                            .node(parent)
                            .map(|n| n.children)
                            .unwrap_or_default(),
                        None => roots.clone(),
                    };
                    wanted.extend(siblings.into_iter().filter(|&s| s != node.id));
                }
                below = node.children;
            }
            if children {
                let mut i = 0;
                while i < below.len() {
                    wanted.push(below[i]);
                    if recursive && let Some(node) = projection.node(below[i]) {
                        below.extend(node.children);
                    }
                    i += 1;
                }
            }
            if with_root {
                // SAFETY: the list is live for this callback.
                unsafe {
                    populate_root(
                        sys::OH_ArkUI_AddAndGetAccessibilityElementInfo(list),
                        &roots,
                        page.adapter().extent(),
                        origin,
                    )
                };
            }
            for id in wanted {
                let Some(node) = projection.node(id) else {
                    continue;
                };
                // SAFETY: the list is live for this callback.
                unsafe {
                    let info = sys::OH_ArkUI_AddAndGetAccessibilityElementInfo(list);
                    populate(info, &node, focus == Some(id), scale, origin);
                }
            }
            sys::RESULT_SUCCESSFUL
        })
    })
    .unwrap_or(sys::RESULT_FAILED)
}

unsafe fn find_by_text_main(
    instance: *const c_char,
    _: i64,
    text: *const c_char,
    _request: i32,
    list: *mut sys::ArkUI_AccessibilityElementInfoList,
) -> i32 {
    let (Some(token), false) = (token(instance), text.is_null()) else {
        return sys::RESULT_FAILED;
    };
    // SAFETY: ArkUI's NUL-terminated query for this call.
    let query = unsafe { CStr::from_ptr(text) }
        .to_string_lossy()
        .into_owned();
    pages::with(token, |page| {
        let (scale, origin) = page.adapter().placement();
        page.semantics(|projection, focus| {
            let Some(projection) = projection else {
                return sys::RESULT_FAILED;
            };
            let mut pending = projection.roots();
            while let Some(id) = pending.pop() {
                let Some(node) = projection.node(id) else {
                    continue;
                };
                if node.name.contains(&query) || node.text.contains(&query) {
                    // SAFETY: the list is live for this callback.
                    unsafe {
                        let info = sys::OH_ArkUI_AddAndGetAccessibilityElementInfo(list);
                        populate(info, &node, focus == Some(id), scale, origin);
                    }
                }
                pending.extend(node.children.iter().copied());
            }
            sys::RESULT_SUCCESSFUL
        })
    })
    .unwrap_or(sys::RESULT_FAILED)
}

unsafe fn find_focused_main(
    instance: *const c_char,
    _: i64,
    kind: i32,
    _request: i32,
    info: *mut sys::ArkUI_AccessibilityElementInfo,
) -> i32 {
    let Some(token) = token(instance) else {
        return sys::RESULT_FAILED;
    };
    pages::with(token, |page| {
        let (scale, origin) = page.adapter().placement();
        page.semantics(|projection, focus| {
            let projection = projection?;
            let id = if kind == sys::FOCUS_TYPE_INPUT {
                projection.input_focus()
            } else {
                focus
            }?;
            let node = projection.node(id)?;
            // SAFETY: ArkUI's live element info for this callback.
            unsafe { populate(info, &node, focus == Some(id), scale, origin) };
            Some(())
        })
    })
    .flatten()
    .map_or(sys::RESULT_FAILED, |()| sys::RESULT_SUCCESSFUL)
}

unsafe fn find_next_focus_main(
    instance: *const c_char,
    id: i64,
    direction: i32,
    _request: i32,
    info: *mut sys::ArkUI_AccessibilityElementInfo,
) -> i32 {
    let Some(token) = token(instance) else {
        return sys::RESULT_FAILED;
    };
    let forward = match direction {
        sys::DIRECTION_FORWARD | sys::DIRECTION_DOWN | sys::DIRECTION_RIGHT => true,
        sys::DIRECTION_BACKWARD | sys::DIRECTION_UP | sys::DIRECTION_LEFT => false,
        _ => return sys::RESULT_FAILED,
    };
    pages::with(token, |page| {
        let (scale, origin) = page.adapter().placement();
        page.semantics(|projection, focus| {
            let projection = projection?;
            // Containers with nothing to say and nothing to do are walked through, not stopped on.
            let stops: Vec<_> = projection
                .reading_order()
                .into_iter()
                .filter_map(|id| projection.node(id))
                .filter(|n| {
                    n.visible
                        && (n.focusable
                            || n.clickable
                            || !n.name.is_empty()
                            || !n.text.is_empty()
                            || n.text_field.is_some()
                            || n.range.is_some()
                            || n.checked.is_some())
                })
                .collect();
            let at = stops.iter().position(|n| i64::from(n.id) == id);
            let next = match (at, forward) {
                (Some(at), true) => stops.get(at + 1),
                (Some(at), false) => at.checked_sub(1).and_then(|at| stops.get(at)),
                // From the provider root or a node that is not a stop: the first or last stop.
                (None, true) => stops.first(),
                (None, false) => stops.last(),
            }?;
            // SAFETY: ArkUI's live element info for this callback.
            unsafe { populate(info, next, focus == Some(next.id), scale, origin) };
            Some(())
        })
    })
    .flatten()
    .map_or(sys::RESULT_FAILED, |()| sys::RESULT_SUCCESSFUL)
}

unsafe fn execute_action_main(
    instance: *const c_char,
    id: i64,
    action: u32,
    arguments: *mut sys::ArkUI_AccessibilityActionArguments,
    _request: i32,
) -> i32 {
    let Some(token) = token(instance) else {
        return sys::RESULT_FAILED;
    };
    let argument = |key: &CStr| {
        let mut value = std::ptr::null_mut();
        // SAFETY: ArkUI owns the arguments and the returned string for this callback.
        unsafe {
            sys::OH_ArkUI_FindAccessibilityActionArgumentByKey(arguments, key.as_ptr(), &mut value)
        };
        (!value.is_null()).then(|| {
            unsafe { CStr::from_ptr(value) }
                .to_string_lossy()
                .into_owned()
        })
    };
    let action = match action {
        sys::ACTION_CLICK => AccessibilityAction::Click,
        sys::ACTION_GAIN_ACCESSIBILITY_FOCUS => AccessibilityAction::Focus,
        sys::ACTION_CLEAR_ACCESSIBILITY_FOCUS => AccessibilityAction::ClearFocus,
        sys::ACTION_SCROLL_FORWARD => AccessibilityAction::ScrollForward,
        sys::ACTION_SCROLL_BACKWARD => AccessibilityAction::ScrollBackward,
        sys::ACTION_COPY => AccessibilityAction::Copy,
        sys::ACTION_CUT => AccessibilityAction::Cut,
        sys::ACTION_SET_TEXT => {
            AccessibilityAction::SetText(argument(c"setText").unwrap_or_default())
        }
        sys::ACTION_SELECT_TEXT => {
            let bound = |key| argument(key).and_then(|v| v.parse().ok()).unwrap_or(-1);
            AccessibilityAction::SetSelection(bound(c"selectTextBegin"), bound(c"selectTextEnd"))
        }
        sys::ACTION_SET_CURSOR_POSITION => {
            let at = argument(c"offset")
                .and_then(|v| v.parse().ok())
                .unwrap_or(-1);
            AccessibilityAction::SetSelection(at, at)
        }
        // Paste needs the clipboard, which ArkTS reads asynchronously.
        sys::ACTION_PASTE => return pages::paste(token, id as u32),
        _ => return sys::RESULT_FAILED,
    };
    pages::with(token, |page| page.accessibility(id as u32, action)).map_or(
        sys::RESULT_FAILED,
        |done| {
            if done {
                sys::RESULT_SUCCESSFUL
            } else {
                sys::RESULT_FAILED
            }
        },
    )
}

unsafe fn clear_focused_main(instance: *const c_char) -> i32 {
    let Some(token) = token(instance) else {
        return sys::RESULT_FAILED;
    };
    pages::with(token, |page| {
        let focus = page.semantics(|_, focus| focus);
        if let Some(id) = focus {
            page.accessibility(id, AccessibilityAction::ClearFocus);
        }
    });
    sys::RESULT_SUCCESSFUL
}

unsafe fn cursor_position_main(instance: *const c_char, id: i64, _: i32, index: *mut i32) -> i32 {
    let Some(token) = token(instance) else {
        return sys::RESULT_FAILED;
    };
    let caret = pages::with(token, |page| {
        page.semantics(|projection, _| {
            let field = projection?.node(id as u32)?.text_field?;
            field.selection.map(|[_, end]| end as i32)
        })
    })
    .flatten();
    match caret {
        Some(caret) => {
            // SAFETY: ArkUI's out parameter for this call.
            unsafe { *index = caret };
            sys::RESULT_SUCCESSFUL
        }
        None => sys::RESULT_FAILED,
    }
}

/// Registers the provider of the page `token`'s XComponent node.
pub(crate) fn attach(
    token: i64,
    provider: *mut sys::ArkUI_AccessibilityProvider,
) -> Result<(), String> {
    static mut CALLBACKS: sys::ArkUI_AccessibilityProviderCallbacksWithInstance =
        sys::ArkUI_AccessibilityProviderCallbacksWithInstance {
            find_by_id,
            find_by_text,
            find_focused,
            find_next_focus,
            execute_action,
            clear_focused,
            cursor_position,
        };
    let instance = CString::new(token.to_string()).expect("digits");
    // SAFETY: ArkUI copies the id and keeps the static callback table.
    let code = unsafe {
        sys::OH_ArkUI_AccessibilityProviderRegisterCallbackWithInstance(
            instance.as_ptr(),
            provider,
            std::ptr::addr_of_mut!(CALLBACKS),
        )
    };
    (code == sys::RESULT_SUCCESSFUL)
        .then_some(())
        .ok_or_else(|| format!("VIEW_ACCESSIBILITY: provider registration failed ({code})"))
}

/// Publishes the core's accessibility events to the screen reader.
pub(crate) fn announce(
    provider: *mut sys::ArkUI_AccessibilityProvider,
    events: &[AccessibilityEffect],
) {
    for event in events {
        let (kind, id, text) = match event {
            AccessibilityEffect::Focused { id } => (sys::EVENT_ACCESSIBILITY_FOCUSED, *id, None),
            AccessibilityEffect::FocusCleared { id } => {
                (sys::EVENT_ACCESSIBILITY_FOCUS_CLEARED, *id, None)
            }
            AccessibilityEffect::InputFocused { id } => (sys::EVENT_FOCUS_NODE_UPDATE, *id, None),
            AccessibilityEffect::Change(Event::ValueChanged { id }) => {
                (sys::EVENT_SELECTED, *id, None)
            }
            AccessibilityEffect::Change(Event::TextChanged { id, .. }) => {
                (sys::EVENT_TEXT_UPDATE, *id, None)
            }
            AccessibilityEffect::Change(Event::ContentChanged) => {
                (sys::EVENT_PAGE_CONTENT_UPDATE, 0, None)
            }
            AccessibilityEffect::Change(Event::Announce { id, text, .. }) => (
                sys::EVENT_ANNOUNCE_FOR_ACCESSIBILITY,
                *id,
                Some(text.as_str()),
            ),
            _ => continue,
        };
        // SAFETY: the event and its element info live until the send copies them.
        unsafe {
            let info = sys::OH_ArkUI_CreateAccessibilityEventInfo();
            let element = sys::OH_ArkUI_CreateAccessibilityElementInfo();
            sys::OH_ArkUI_AccessibilityElementInfoSetElementId(element, id as i32);
            sys::OH_ArkUI_AccessibilityEventSetEventType(info, kind);
            sys::OH_ArkUI_AccessibilityEventSetElementInfo(info, element);
            let text = text.map(|t| CString::new(t.replace('\0', "")).unwrap_or_default());
            if let Some(text) = &text {
                sys::OH_ArkUI_AccessibilityEventSetTextAnnouncedForAccessibility(
                    info,
                    text.as_ptr(),
                );
            }
            sys::OH_ArkUI_SendAccessibilityAsyncEvent(provider, info, None);
            sys::OH_ArkUI_DestoryAccessibilityElementInfo(element);
            sys::OH_ArkUI_DestoryAccessibilityEventInfo(info);
        }
    }
}

/// Raw pointers ArkUI hands a provider callback, valid until it returns: the calling thread
/// waits while the main thread fills them.
#[derive(Clone, Copy)]
struct Raw(usize);
unsafe impl Send for Raw {}

macro_rules! on_main {
    ($body:expr) => {
        crate::dispatch::run_on_main(move || unsafe { $body }).unwrap_or(sys::RESULT_FAILED)
    };
}

unsafe extern "C" fn find_by_id(
    instance: *const c_char,
    id: i64,
    mode: i32,
    request: i32,
    list: *mut sys::ArkUI_AccessibilityElementInfoList,
) -> i32 {
    let (i, l) = (Raw(instance as usize), Raw(list as usize));
    on_main!(find_by_id_main(i.0 as _, id, mode, request, l.0 as _))
}

unsafe extern "C" fn find_by_text(
    instance: *const c_char,
    id: i64,
    text: *const c_char,
    request: i32,
    list: *mut sys::ArkUI_AccessibilityElementInfoList,
) -> i32 {
    let (i, t, l) = (
        Raw(instance as usize),
        Raw(text as usize),
        Raw(list as usize),
    );
    on_main!(find_by_text_main(i.0 as _, id, t.0 as _, request, l.0 as _))
}

unsafe extern "C" fn find_focused(
    instance: *const c_char,
    id: i64,
    kind: i32,
    request: i32,
    info: *mut sys::ArkUI_AccessibilityElementInfo,
) -> i32 {
    let (i, o) = (Raw(instance as usize), Raw(info as usize));
    on_main!(find_focused_main(i.0 as _, id, kind, request, o.0 as _))
}

unsafe extern "C" fn find_next_focus(
    instance: *const c_char,
    id: i64,
    direction: i32,
    request: i32,
    info: *mut sys::ArkUI_AccessibilityElementInfo,
) -> i32 {
    let (i, o) = (Raw(instance as usize), Raw(info as usize));
    on_main!(find_next_focus_main(
        i.0 as _, id, direction, request, o.0 as _
    ))
}

unsafe extern "C" fn execute_action(
    instance: *const c_char,
    id: i64,
    action: u32,
    arguments: *mut sys::ArkUI_AccessibilityActionArguments,
    request: i32,
) -> i32 {
    let (i, a) = (Raw(instance as usize), Raw(arguments as usize));
    on_main!(execute_action_main(i.0 as _, id, action, a.0 as _, request))
}

unsafe extern "C" fn clear_focused(instance: *const c_char) -> i32 {
    let i = Raw(instance as usize);
    on_main!(clear_focused_main(i.0 as _))
}

unsafe extern "C" fn cursor_position(
    instance: *const c_char,
    id: i64,
    request: i32,
    index: *mut i32,
) -> i32 {
    let (i, x) = (Raw(instance as usize), Raw(index as usize));
    on_main!(cursor_position_main(i.0 as _, id, request, x.0 as _))
}
