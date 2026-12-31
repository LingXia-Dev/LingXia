//! Test automation over the presented frame: queries answer like a WebView DOM
//! query; actions run through the same accessibility paths as assistive input.
//! Failures use the WebView driver's message forms so both map to one error code.
use super::{AccessibilityAction, ClickInfo, Effect, ViewInteraction};
use crate::semantics::query;
use crate::session::lifecycle::PageTicket;

/// One locator action: `selector` + `index` (default the first match).
#[derive(Clone, Debug, PartialEq)]
pub enum AutomationAct {
    Click,
    /// Replace an editor's text.
    Fill(String),
    /// Append to an editor's text.
    Type(String),
    ScrollIntoView,
    /// A key by its DOM name (`Enter`, `Tab`, `Shift+Tab`, `ArrowUp`, `Home`, ` `, …),
    /// on the match or, with an empty selector, on what has focus.
    Press(String),
    HeldSpace(bool),
    /// Choose a `<select>` option by value, else by label.
    SelectOption(String),
    /// Select the word at the match's center (text and editors), as a long press or a
    /// desktop double click does; a click on anything else.
    DoubleClick,
    /// Take keyboard focus from the match when it holds it, as the DOM's `blur()` does.
    Blur,
    /// A semantic action by name: an `aria-actions` control's name, or `increment`,
    /// `decrement`, `dismiss`.
    Action(String),
}

/// Automation clicks as a mouse does, one click with no modifier keys.
const AUTOMATION_CLICK: ClickInfo = ClickInfo {
    source: "mouse",
    shift_key: false,
    alt_key: false,
    meta_key: false,
    ctrl_key: false,
    detail: 1,
};

fn key(name: &str) -> Result<(super::Key, bool), String> {
    use super::Key;
    if let Some(mod_key) = Key::from_editor_name(name)
        && (mod_key.chord() || matches!(mod_key, Key::Backspace | Key::Delete))
    {
        return Ok((mod_key, false));
    }
    if let Some(command) = Key::from_command_name(name) {
        return Ok((command, false));
    }
    match name {
        "Control+Home" | "Meta+Home" => return Ok((Key::ModHome, false)),
        "Control+End" | "Meta+End" => return Ok((Key::ModEnd, false)),
        "Mod+A" => return Ok((Key::Mod('A'), false)),
        "Mod+C" => return Ok((Key::Mod('C'), false)),
        "Mod+X" => return Ok((Key::Mod('X'), false)),
        _ => {}
    }
    let (shift, name) = match name.strip_prefix("Shift+") {
        Some(rest) => (true, rest),
        None => (false, name),
    };
    let key = match name {
        "Tab" => Key::Tab,
        "ArrowUp" => Key::Up,
        "ArrowDown" => Key::Down,
        "ArrowLeft" => Key::Left,
        "ArrowRight" => Key::Right,
        "Home" => Key::Home,
        "End" => Key::End,
        "Enter" => Key::Activate,
        " " | "Space" => Key::Space,
        "Escape" => Key::Escape,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "Backspace" => Key::Backspace,
        "ContextMenu" => Key::ContextMenu,
        "F10" if shift => Key::ContextMenu,
        // A printable character: a menu's or select's type-ahead.
        other if other.chars().count() == 1 && !other.starts_with(char::is_control) => {
            Key::Char(other.chars().next().unwrap())
        }
        other => return Err(format!("E_NOT_SUPPORTED: key {other:?} on a GPU page")),
    };
    Ok((key, shift))
}

/// The nearest control enclosing `node`, enabled or not.
fn control_ancestor(frame: &super::PresentedFrame, node: usize) -> Option<usize> {
    let target = &frame.nodes[node].identity;
    frame
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, candidate)| {
            matches!(
                candidate.tag,
                "button" | "checkbox" | "switch" | "radio" | "link" | "select"
            ) && target.starts_with(&format!("{}/", candidate.identity))
        })
        .max_by_key(|(_, candidate)| candidate.identity.len())
        .map(|(index, _)| index)
}

/// The covered root edge (`obscured` is top, right, bottom, left) a drawn `node` lies wholly
/// under, with that edge's inset.
fn covering_edge(
    frame: &super::PresentedFrame,
    node: &crate::scene::node::NodeSnapshot,
    obscured: [f32; 4],
) -> Option<(&'static str, f32)> {
    let [x, y, w, h] = node.visible_bounds;
    let [width, height] = frame
        .nodes
        .first()
        .map(|root| [root.bounds[2], root.bounds[3]])?;
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let [top, right, bottom, left] = obscured;
    [
        ("top", top, y + h <= top),
        ("bottom", bottom, y >= height - bottom),
        ("left", left, x + w <= left),
        ("right", right, x >= width - right),
    ]
    .into_iter()
    .find(|(_, inset, under)| *inset > 0.0 && *under)
    .map(|(edge, inset, _)| (edge, inset))
}

impl ViewInteraction {
    /// The WebView query payload for `selector` over the presented frame.
    pub fn automation_query(
        &self,
        selector: &str,
        index: Option<usize>,
        all: bool,
        max_text: Option<usize>,
    ) -> Result<serde_json::Value, String> {
        self.automation_query_within(selector, None, index, all, max_text)
    }

    /// [`Self::automation_query`], optionally restricted to descendants of `(scope_css, scope_index)`.
    pub fn automation_query_within(
        &self,
        selector: &str,
        within: Option<(&str, usize)>,
        index: Option<usize>,
        all: bool,
        max_text: Option<usize>,
    ) -> Result<serde_json::Value, String> {
        let projection = self
            .semantics()
            .ok_or("E_PAGE_NOT_READY: no presented frame")?;
        query::query_within(&projection, selector, within, index, all, max_text)
    }

    /// Canvas `id`'s name in the presented frame: its `data-testid`, else its `aria-label`.
    pub fn canvas_name(&self, id: u64) -> Option<String> {
        let node = self
            .frame
            .as_ref()?
            .nodes
            .iter()
            .find(|node| node.canvas == Some(id))?;
        Some(node.test_id.clone())
            .filter(|name| !name.is_empty())
            .or_else(|| node.accessibility_label.clone())
    }

    /// The id of the `<canvas>` that is the `index`th match of `selector`.
    pub fn canvas_target(&self, selector: &str, index: Option<usize>) -> Result<u64, String> {
        let frame = self
            .frame
            .as_ref()
            .ok_or("E_PAGE_NOT_READY: no presented frame")?;
        let projection = self
            .semantics()
            .ok_or("E_PAGE_NOT_READY: no presented frame")?;
        let position = index.unwrap_or(0);
        let node = *query::select(&projection, selector)?
            .get(position)
            .ok_or_else(|| {
                format!("E_NOT_FOUND: Element not found: {selector} (index {position})")
            })?;
        frame.nodes[node].canvas.ok_or_else(|| {
            format!("E_INVALID_ARG: loseDevice takes a <canvas context=\"webgpu\">, not {selector}")
        })
    }

    /// What a pointer resting on the `index`th match of `selector` hovers: the nearest element
    /// with a `hover:` style and the nearest `interestFor` trigger, each the match or around it.
    pub fn hover_target(
        &self,
        selector: &str,
        index: Option<usize>,
    ) -> Result<(Option<String>, Option<String>), String> {
        if self.parked {
            return Err("E_PAGE_NOT_READY: the page is parked (it left the stack)".into());
        }
        let frame = self
            .frame
            .as_ref()
            .ok_or("E_PAGE_NOT_READY: no presented frame")?;
        let node = {
            let projection = self
                .semantics()
                .ok_or("E_PAGE_NOT_READY: no presented frame")?;
            let matches = query::select(&projection, selector)?;
            let position = index.unwrap_or(0);
            *matches
                .get(position)
                .ok_or_else(|| format!("Element not found: {selector} (index {position})"))?
        };
        let target = &*frame.nodes[node].identity;
        let nearest = |wanted: fn(&crate::scene::node::NodeSnapshot) -> bool| {
            frame
                .nodes
                .iter()
                .filter(|candidate| {
                    let own = &*candidate.identity;
                    wanted(candidate)
                        && (own == target
                            || target.len() > own.len()
                                && target.starts_with(own)
                                && target.as_bytes()[own.len()] == b'/')
                })
                .max_by_key(|candidate| candidate.identity.len())
                .map(|candidate| candidate.identity.to_string())
        };
        Ok((
            nearest(|node| node.hover_style),
            nearest(|node| node.interest_for.is_some() && !node.disabled),
        ))
    }

    /// The accessibility tree of the presented frame (`semantics::query::tree`).
    pub fn automation_tree(&self) -> Result<serde_json::Value, String> {
        let projection = self
            .semantics()
            .ok_or("E_PAGE_NOT_READY: no presented frame")?;
        Ok(query::tree(&projection))
    }

    /// Run `act` on a match; `force` skips the visibility check, never the enabled one.
    /// What a press at logical `point` reaches, against the `selector`/`index` match: the node
    /// a finger's down picks there (`node`), and whether it is the match or inside it (`inside`).
    /// With no selector, only `node`.
    pub fn hit_check(
        &self,
        selector: &str,
        index: Option<usize>,
        point: [f32; 2],
    ) -> Result<serde_json::Value, String> {
        if self.parked {
            return Err("E_PAGE_NOT_READY: the page is parked (it left the stack); queries read its last frame".into());
        }
        let frame = self
            .frame
            .clone()
            .ok_or("E_PAGE_NOT_READY: no presented frame")?;
        // A selectable text takes the press a selection starts with, or a double click's word.
        let hit = frame
            .press_hit(point, self.touch_target)
            .or_else(|| frame.selectable_hit(point));
        let node = hit.map(|index| {
            let node = &frame.nodes[index];
            serde_json::json!({
                "identity": node.identity.to_string(),
                "testId": (!node.test_id.is_empty()).then(|| node.test_id.clone()),
                "tag": node.tag,
            })
        });
        if selector.is_empty() {
            return Ok(serde_json::json!({ "node": node }));
        }
        let target = {
            let projection = self
                .semantics()
                .ok_or("E_PAGE_NOT_READY: no presented frame")?;
            let matches = query::select(&projection, selector)?;
            let position = index.unwrap_or(0);
            *matches
                .get(position)
                .ok_or_else(|| format!("Element not found: {selector} (index {position})"))?
        };
        // A press on content inside a control lands on the control, so either counts.
        let control = control_ancestor(&frame, target);
        let inside = hit.is_some_and(|hit| {
            [Some(target), control]
                .into_iter()
                .flatten()
                .any(|reached| {
                    hit == reached
                        || crate::interaction::frame::descends(
                            &frame.nodes[hit],
                            &frame.nodes[reached],
                        )
                })
        });
        Ok(serde_json::json!({ "node": node, "inside": inside }))
    }

    pub fn automate(
        &mut self,
        selector: &str,
        index: Option<usize>,
        act: AutomationAct,
        force: bool,
        page: PageTicket,
    ) -> Result<Vec<Effect>, String> {
        if act == AutomationAct::HeldSpace(false) {
            let (_, report) = self.held_key(super::HeldKey::SpaceUp);
            return Ok(if report {
                vec![Effect::Dispatch]
            } else {
                Vec::new()
            });
        }
        if self.parked {
            return Err("E_PAGE_NOT_READY: the page is parked (it left the stack); queries read its last frame".into());
        }
        if act == AutomationAct::HeldSpace(true) {
            if !selector.is_empty() {
                let projection = self
                    .semantics()
                    .ok_or("E_PAGE_NOT_READY: no presented frame")?;
                let matches = query::select(&projection, selector)?;
                let position = index.unwrap_or(0);
                let node = *matches
                    .get(position)
                    .ok_or_else(|| format!("Element not found: {selector} (index {position})"))?;
                let target = &projection.frame.nodes[node];
                if target
                    .input
                    .as_ref()
                    .and_then(|input| input.edit_token)
                    .is_none()
                {
                    return Err("E_NOT_SUPPORTED: holdKey needs the focused editor".into());
                }
            }
            let (taken, report) = self.held_key(super::HeldKey::SpaceDown {
                repeat: false,
                modifiers: Default::default(),
            });
            if !taken {
                return Err(
                    "E_NOT_SUPPORTED: the focused editor does not list Space in heldKeys".into(),
                );
            }
            return Ok(if report {
                vec![Effect::Dispatch]
            } else {
                Vec::new()
            });
        }
        if let AutomationAct::Press(name) = &act {
            return self.press(selector, index, name, page);
        }
        if let AutomationAct::SelectOption(choice) = &act {
            return self.select_option(selector, index, choice);
        }
        if act == AutomationAct::Blur {
            let frame = self
                .frame
                .clone()
                .ok_or("E_PAGE_NOT_READY: no presented frame")?;
            let node = {
                let projection = self
                    .semantics()
                    .ok_or("E_PAGE_NOT_READY: no presented frame")?;
                let matches = query::select(&projection, selector)?;
                let position = index.unwrap_or(0);
                *matches
                    .get(position)
                    .ok_or_else(|| format!("Element not found: {selector} (index {position})"))?
            };
            // Only an editor holds the input method; the session checks it is the focused one.
            if frame.nodes[node].input.is_none() {
                return Ok(Vec::new());
            }
            self.dispatches.push(super::Dispatch::BlurEditor {
                identity: frame.nodes[node].identity.to_string(),
            });
            return Ok(vec![Effect::Dispatch]);
        }
        // Typing with no selector goes to the editor that holds the input method.
        let held = (selector.is_empty() && matches!(act, AutomationAct::Type(_))).then(|| {
            self.frame.as_ref().and_then(|frame| {
                frame.nodes.iter().position(|node| {
                    node.input
                        .as_ref()
                        .is_some_and(|input| input.edit_token.is_some_and(|token| token > 0))
                })
            })
        });
        let (id, value, enabled, editable, visible, in_viewport) = {
            let projection = self
                .semantics()
                .ok_or("E_PAGE_NOT_READY: no presented frame")?;
            let matches = match held {
                Some(editor) => vec![editor.ok_or("Element not found: no editor has focus")?],
                None => query::select(&projection, selector)?,
            };
            let position = index.unwrap_or(0);
            let mut node = *matches
                .get(position)
                .ok_or_else(|| format!("Element not found: {selector} (index {position})"))?;
            // A click on content inside a control lands on that control, as a finger's does.
            if matches!(act, AutomationAct::Click | AutomationAct::DoubleClick)
                && let Some(frame) = &self.frame
                && !crate::interaction::frame::hit_target(&frame.nodes[node])
                && !(act == AutomationAct::DoubleClick && frame.nodes[node].selectable.is_some())
                && let Some(control) = control_ancestor(frame, node)
            {
                node = control;
            }
            let id = projection
                .ids
                .id(node)
                .ok_or_else(|| format!("Element not interactable: {selector} is hidden"))?;
            let described = query::describe(&projection, node, position, matches.len(), None);
            let semantic = projection.acting_node(id);
            (
                id,
                described["value"].as_str().unwrap_or_default().to_owned(),
                semantic.as_ref().is_some_and(|s| s.enabled),
                described["editable"].as_bool().unwrap_or(false),
                described["visible"].as_bool().unwrap_or(false),
                described["inViewport"].as_bool().unwrap_or(false),
            )
        };
        if !force && !visible {
            return Err(format!("Element not interactable: {selector} is hidden"));
        }
        // `fill` sets text without the pointer: it brings the field fully into view itself, with
        // room around it, also when only an edge is cut off. A test acts for the reader, so its
        // scrolls are theirs.
        let mut revealed = Vec::new();
        if matches!(act, AutomationAct::Fill(_))
            && let Some(frame) = self.frame.clone()
            && let Some(node) = self.ids.index(id).map(|index| &frame.nodes[index])
            && self.scroll.reveal_by_reader(
                &frame,
                node,
                crate::interaction::scroll::FIELD_REVEAL_MARGIN,
            )
        {
            revealed = vec![Effect::StopFling, Effect::Redraw];
        }
        // Input reaches only what the presented frame shows; bring the match on screen first.
        if !in_viewport && revealed.is_empty() && act != AutomationAct::ScrollIntoView {
            return Err(format!(
                "Element not interactable: {selector} is outside the viewport"
            ));
        }
        if !enabled && act != AutomationAct::ScrollIntoView {
            return Err(format!(
                "Element not interactable: {selector} is not enabled"
            ));
        }
        // The presented frame still shows the field off screen: set its text as SetText would.
        if !revealed.is_empty()
            && let AutomationAct::Fill(text) = &act
            && let Some(index) = self.ids.index(id)
            && self
                .frame
                .as_ref()
                .is_some_and(|frame| crate::interaction::frame::editable(&frame.nodes[index]))
        {
            if !editable {
                return Err(format!(
                    "Element not interactable: {selector} is not editable"
                ));
            }
            if text.len() > crate::text::input::MAX_TEXT_BYTES {
                return Err(format!(
                    "Element not interactable: {selector}: the text is too long"
                ));
            }
            revealed.push(Effect::EditText {
                node: index,
                text: Some(text.clone()),
                start: -1,
                end: -1,
            });
            return Ok(revealed);
        }
        if act == AutomationAct::ScrollIntoView {
            // Any match can be revealed, published to assistive input or not.
            let frame = self
                .frame
                .clone()
                .ok_or("E_PAGE_NOT_READY: no presented frame")?;
            let node = self.ids.index(id).map(|index| &frame.nodes[index]);
            let moved = node.is_some_and(|node| {
                self.scroll.reveal_by_reader(
                    &frame,
                    node,
                    crate::interaction::scroll::FIELD_REVEAL_MARGIN,
                )
            });
            if !moved && !in_viewport {
                let under =
                    node.and_then(|node| covering_edge(&frame, node, self.scroll.obscured(&frame)));
                return Err(match under {
                    Some((edge, inset)) => format!(
                        "Element not interactable: no scroll brings {selector} on screen: it lies under the {edge} inset ({} px covered); lay it out with `fixed`, which stays inside the bars",
                        inset.round()
                    ),
                    None => {
                        format!("Element not interactable: no scroll brings {selector} on screen")
                    }
                });
            }
            return Ok(if moved {
                vec![Effect::StopFling, Effect::Redraw]
            } else {
                Vec::new()
            });
        }
        if act == AutomationAct::DoubleClick
            && let Some(effects) = self.select_word(id)
        {
            return Ok(effects);
        }
        let click = matches!(act, AutomationAct::Click | AutomationAct::DoubleClick);
        let mut caret_after = None;
        let action = match act {
            AutomationAct::Click | AutomationAct::DoubleClick => AccessibilityAction::Click,
            AutomationAct::ScrollIntoView
            | AutomationAct::Press(_)
            | AutomationAct::HeldSpace(_)
            | AutomationAct::Blur
            | AutomationAct::SelectOption(_) => {
                unreachable!("handled above")
            }
            AutomationAct::Action(name) if name.eq_ignore_ascii_case("contextmenu") => {
                // As the Menu key on the element: the nearest `onContextMenu` at or above it.
                let frame = self
                    .frame
                    .clone()
                    .ok_or("E_PAGE_NOT_READY: no presented frame")?;
                let node = self
                    .semantics()
                    .and_then(|projection| projection.ids.index(id))
                    .ok_or_else(|| format!("Element not found: {selector}"))?;
                let [x, y, w, h] = frame.nodes[node].bounds;
                let identity = frame.nodes[node].identity.to_string();
                let target = (0..frame.nodes.len()).rev().find(|&index| {
                    let other = &frame.nodes[index];
                    other.on_context_menu.is_some()
                        && (index == node || identity.starts_with(&format!("{}/", other.identity)))
                });
                return match target {
                    Some(index)
                        if self.context_menu_dispatch(
                            &frame,
                            index,
                            [x + w / 2.0, y + h / 2.0],
                            "keyboard",
                        ) =>
                    {
                        Ok(vec![Effect::Dispatch])
                    }
                    _ => Err(format!(
                        "Element not interactable: {selector} has no action {name:?}"
                    )),
                };
            }
            AutomationAct::Action(name) => {
                let projection = self
                    .semantics()
                    .ok_or("E_PAGE_NOT_READY: no presented frame")?;
                let actions = projection
                    .node(id)
                    .map(|node| node.actions)
                    .unwrap_or_default();
                let wanted = name.to_lowercase();
                let action = actions
                    .iter()
                    .find_map(|action| match (action, wanted.as_str()) {
                        (crate::semantics::projection::Action::Custom { index, label }, _)
                            if label.to_lowercase() == wanted =>
                        {
                            Some(AccessibilityAction::Custom(*index))
                        }
                        (crate::semantics::projection::Action::Click, "activate") => {
                            Some(AccessibilityAction::Click)
                        }
                        (crate::semantics::projection::Action::ScrollForward, "increment") => {
                            Some(AccessibilityAction::ScrollForward)
                        }
                        (crate::semantics::projection::Action::ScrollBackward, "decrement") => {
                            Some(AccessibilityAction::ScrollBackward)
                        }
                        (crate::semantics::projection::Action::Dismiss, "dismiss") => {
                            Some(AccessibilityAction::Dismiss)
                        }
                        (crate::semantics::projection::Action::ZoomIn, "zoomin") => {
                            Some(AccessibilityAction::ZoomIn)
                        }
                        (crate::semantics::projection::Action::ZoomOut, "zoomout") => {
                            Some(AccessibilityAction::ZoomOut)
                        }
                        (crate::semantics::projection::Action::MoveBackward, "movebackward") => {
                            Some(AccessibilityAction::MoveBackward)
                        }
                        (crate::semantics::projection::Action::MoveForward, "moveforward") => {
                            Some(AccessibilityAction::MoveForward)
                        }
                        _ => None,
                    });
                match action {
                    Some(action) => action,
                    None => {
                        return Err(format!(
                            "Element not interactable: {selector} has no action {name:?}"
                        ));
                    }
                }
            }
            AutomationAct::Fill(_) | AutomationAct::Type(_) if !editable => {
                return Err(format!(
                    "Element not interactable: {selector} is not editable"
                ));
            }
            AutomationAct::Fill(text) => AccessibilityAction::SetText(text),
            AutomationAct::Type(text) => {
                let input = self
                    .frame
                    .as_ref()
                    .zip(self.ids.index(id))
                    .and_then(|(frame, index)| frame.nodes[index].input.clone());
                let keyboard = input
                    .as_ref()
                    .map(|input| input.keyboard.clone())
                    .unwrap_or_default();
                let input_filter = input.as_ref().and_then(|input| input.input_filter.clone());
                // Keys replace a focused editor's selection and leave the caret after them;
                // an unfocused field takes them at its end.
                let units: Vec<u16> = value.encode_utf16().collect();
                let [start, end] = input
                    .as_ref()
                    .and_then(|input| input.edit.as_ref())
                    .filter(|edit| edit.text == value)
                    .map(|edit| {
                        let [a, b] = edit.selection.map(|v| (v as usize).min(units.len()));
                        [a.min(b), a.max(b)]
                    })
                    .unwrap_or([units.len(); 2]);
                let focused = input.as_ref().is_some_and(|input| input.edit.is_some());
                let before = String::from_utf16_lossy(&units[..start]);
                let after = String::from_utf16_lossy(&units[end..]);
                // A key the field's keyboard has no place for would wait out the edit's
                // patience and fail late; it fails now, naming what the field takes.
                match crate::interaction::input_rules::typed(
                    &keyboard,
                    input_filter.as_deref(),
                    &before,
                    &after,
                    &text,
                ) {
                    Some(kept) => {
                        if focused {
                            let caret = (start + kept.encode_utf16().count()) as i32;
                            caret_after = Some(caret);
                        }
                        AccessibilityAction::SetText(format!("{before}{kept}{after}"))
                    }
                    None => {
                        return Err(format!(
                            "E_EDIT_REFUSED: {selector} is a {keyboard} field; it takes no part of {text:?} at {start} in {value:?}"
                        ));
                    }
                }
            }
        };
        let inert = self.inert;
        // Assistive input never reaches an `aria-hidden` control; a click lands as a tap does.
        let hidden = self
            .ids
            .index(id)
            .zip(self.frame.clone())
            .filter(|(index, frame)| frame.nodes[*index].accessibility_hidden.unwrap_or(false));
        let (handled, effects) = match hidden {
            Some((index, _)) if click && !inert => {
                let effects = self.activate(index, None, false, AUTOMATION_CLICK);
                (!effects.is_empty(), effects)
            }
            _ => self.accessibility_clicking(id, action, page, AUTOMATION_CLICK),
        };
        let mut effects = effects;
        if handled {
            effects.extend(revealed);
        }
        if handled && let (Some(caret), Some(index)) = (caret_after, self.ids.index(id)) {
            effects.push(Effect::EditText {
                node: index,
                text: None,
                start: caret,
                end: caret,
            });
        }
        if !handled {
            let reason = if inert {
                "the page is behind an open dialog; act inside the dialog or close it"
            } else if click {
                "it is not a control and no control holds it; click a button, link or other control"
            } else {
                "it did not take the input"
            };
            return Err(format!("Element not interactable: {selector}: {reason}"));
        }
        Ok(effects)
    }

    /// The word at a text or editor node's center, as the pointer's long press selects it;
    /// `None` for nodes without text to select.
    fn select_word(&mut self, id: u32) -> Option<Vec<Effect>> {
        let frame = self.frame.clone()?;
        let index = self.ids.index(id)?;
        let node = &frame.nodes[index];
        let [x, y, w, h] = node.visible_bounds;
        let center = [x + w / 2.0, y + h / 2.0];
        if node.input.as_ref().is_some_and(|input| input.enabled) {
            return Some(self.activate(index, Some(center), true, AUTOMATION_CLICK));
        }
        node.selectable?;
        self.dispatches.push(super::Dispatch::SelectText {
            commit: frame.commit,
            identity: node.identity.to_string(),
            point: center,
        });
        Some(vec![Effect::Dispatch])
    }

    /// A key on the match (focused first) or on whatever holds focus.
    fn press(
        &mut self,
        selector: &str,
        index: Option<usize>,
        name: &str,
        page: PageTicket,
    ) -> Result<Vec<Effect>, String> {
        let frame = self
            .frame
            .clone()
            .ok_or("E_PAGE_NOT_READY: no presented frame")?;
        if matches!(name, "Shift" | "Control" | "Alt" | "Meta") {
            if !selector.is_empty() {
                let projection = self
                    .semantics()
                    .ok_or("E_PAGE_NOT_READY: no presented frame")?;
                let matches = query::select(&projection, selector)?;
                let position = index.unwrap_or(0);
                matches
                    .get(position)
                    .ok_or_else(|| format!("Element not found: {selector} (index {position})"))?;
            }
            return Ok(Vec::new());
        }
        let (key, shift) = key(name)?;
        if !selector.is_empty() {
            let node = {
                let projection = self
                    .semantics()
                    .ok_or("E_PAGE_NOT_READY: no presented frame")?;
                let matches = query::select(&projection, selector)?;
                let position = index.unwrap_or(0);
                *matches
                    .get(position)
                    .ok_or_else(|| format!("Element not found: {selector} (index {position})"))?
            };
            let target = &frame.nodes[node];
            if target.input.is_some() {
                // A key its `keys` lists goes to the page, as from a hardware keyboard.
                let editor_key = if shift { key.shifted() } else { Some(key) };
                if editor_key
                    .is_some_and(|key| self.editor_key_dispatch(&frame, target, key, Some(false)))
                {
                    return Ok(vec![Effect::Dispatch]);
                }
                if key == super::Key::Escape
                    && let Some(effects) = self.close_request("escape")
                {
                    return Ok(effects);
                }
                if self.editor_command(&frame, target, key) {
                    return Ok(vec![Effect::Dispatch]);
                }
                if let Some(effects) = self.key_command(&frame, key, Some(false)) {
                    return Ok(effects);
                }
                if key == super::Key::Space {
                    return self.automate(
                        selector,
                        index,
                        AutomationAct::Type(" ".to_string()),
                        false,
                        page,
                    );
                }
                if key != super::Key::Activate {
                    return Err(format!(
                        "E_NOT_SUPPORTED: {name} in an editor; use type or fill"
                    ));
                }
                self.press_return(&frame, target, editor_key.unwrap_or(key));
                return Ok(vec![Effect::Dispatch]);
            }
            self.keyboard_focus = Some(node);
        } else if let Some(editor) = frame
            .nodes
            .iter()
            .find(|node| node.input.as_ref().is_some_and(|i| i.edit_token.is_some()))
        {
            // Selectorless key presses (such as `lxdev host key press return`) reach the focused
            // editor's `keys` map and submit path, matching hardware keyboard input.
            let editor_key = if shift { key.shifted() } else { Some(key) };
            if editor_key
                .is_some_and(|key| self.editor_key_dispatch(&frame, editor, key, Some(false)))
            {
                return Ok(vec![Effect::Dispatch]);
            }
            if self.editor_command(&frame, editor, key) {
                return Ok(vec![Effect::Dispatch]);
            }
            // As from a hardware keyboard: a chord the editor does not list goes to the page's
            // key commands, which `key` refuses while an editor is focused.
            let composing = editor
                .input
                .as_ref()
                .and_then(|input| input.edit.as_ref())
                .is_some_and(|edit| edit.composition.is_some());
            if key.chord()
                && !composing
                && let Some(effects) = self.key_command(&frame, key, Some(false))
            {
                return Ok(effects);
            }
            if key == super::Key::Activate {
                self.press_return(&frame, editor, editor_key.unwrap_or(key));
                return Ok(vec![Effect::Dispatch]);
            }
        }
        let (handled, effects) = self.key(key, shift, false, page);
        if !handled {
            return Err(format!("Element not interactable: {name} had no effect"));
        }
        Ok(effects)
    }

    /// Undo, redo, copy, cut or select all pressed in an editor, as its platform's key would ask for it.
    fn editor_command(
        &mut self,
        frame: &super::PresentedFrame,
        editor: &crate::scene::node::NodeSnapshot,
        key: super::Key,
    ) -> bool {
        let Some(input) = editor.input.as_ref().filter(|input| input.enabled) else {
            return false;
        };
        let keeps = matches!(key, super::Key::Mod('C' | 'A'));
        let asked = key.editor_command().is_some() && (keeps || !input.attributes.read_only);
        if asked {
            self.dispatches.push(super::Dispatch::EditorCommand {
                commit: frame.commit,
                identity: editor.identity.to_string(),
                key,
            });
        }
        asked
    }

    fn select_option(
        &mut self,
        selector: &str,
        index: Option<usize>,
        choice: &str,
    ) -> Result<Vec<Effect>, String> {
        let frame = self
            .frame
            .clone()
            .ok_or("E_PAGE_NOT_READY: no presented frame")?;
        let node = {
            let projection = self
                .semantics()
                .ok_or("E_PAGE_NOT_READY: no presented frame")?;
            let matches = query::select(&projection, selector)?;
            let position = index.unwrap_or(0);
            *matches
                .get(position)
                .ok_or_else(|| format!("Element not found: {selector} (index {position})"))?
        };
        let target = &frame.nodes[node];
        let select = target
            .select
            .as_ref()
            .ok_or_else(|| format!("Element not interactable: {selector} is not a select"))?;
        if select.on_select.is_none() {
            return Err(format!(
                "Element not interactable: {selector} is not enabled"
            ));
        }
        let option = select
            .options
            .iter()
            .position(|option| option.value == choice)
            .or_else(|| {
                select
                    .options
                    .iter()
                    .position(|option| option.label == choice)
            })
            .ok_or_else(|| {
                format!("Element not interactable: {selector} has no option {choice:?}")
            })?;
        // Waiting cannot enable an option, so this fails at once instead of being retried.
        if !select.options[option].enabled {
            return Err(format!("option {choice:?} of {selector} is disabled"));
        }
        self.dispatches.push(super::Dispatch::Select {
            commit: frame.commit,
            identity: target.identity.to_string(),
            index: option,
            value: select.options[option].value.clone(),
        });
        Ok(vec![Effect::Dispatch])
    }
}
