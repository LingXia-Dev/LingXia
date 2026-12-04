use super::*;
use crate::interaction::composite::{Composites, Move};
use crate::interaction::keyboard as navigation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Tab,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    Activate,
    /// Dismisses what the View raised over the page (Logic's modal, action sheet or toast).
    Escape,
    PageUp,
    PageDown,
    /// Presses the focused control as `Activate` does, except a link, which only Enter opens.
    Space,
    /// Backspace inside an editor with `onKeyDown.Backspace`.
    Backspace,
    /// Shift+Tab inside an editor with `onKeyDown['Shift+Tab']`.
    ShiftTab,
    /// Menu key or Shift+F10: opens the focused element's `onContextMenu`.
    ContextMenu,
    /// Ctrl+Home (Command on Apple): a grid's first cell; elsewhere what Home does.
    ModHome,
    /// Ctrl+End (Command on Apple): a grid's last cell; elsewhere what End does.
    ModEnd,
    /// Modifier shortcut (`Mod+B`, `Mod+I`, `Mod+K`, `Mod+1`…`Mod+4`, `Mod+0`, `Mod+/`).
    Mod(char),
    /// A printable character: digits into the time picker, letters to a select's type-ahead.
    Char(char),
}

/// Codes 0..=16 name the keys in declaration order, Tab to ModEnd; a printable character
/// travels as `CHAR_BASE + its code point`; a `Mod+<ch>` shortcut travels as `MOD_BASE + ch`.
pub const CHAR_BASE: i64 = 0x1_0000;
pub const MOD_BASE: i64 = 0x20_0000;

impl Key {
    /// A key of an editor's `onKeyDown` map, by its DOM name.
    pub fn from_editor_name(name: &str) -> Option<Key> {
        Some(match name {
            "ArrowUp" => Key::Up,
            "ArrowDown" => Key::Down,
            "Enter" => Key::Activate,
            "Escape" => Key::Escape,
            "Home" => Key::Home,
            "End" => Key::End,
            "PageUp" => Key::PageUp,
            "PageDown" => Key::PageDown,
            "Backspace" => Key::Backspace,
            "Tab" => Key::Tab,
            "Shift+Tab" => Key::ShiftTab,
            "Mod+B" => Key::Mod('B'),
            "Mod+I" => Key::Mod('I'),
            "Mod+K" => Key::Mod('K'),
            "Mod+1" => Key::Mod('1'),
            "Mod+2" => Key::Mod('2'),
            "Mod+3" => Key::Mod('3'),
            "Mod+4" => Key::Mod('4'),
            "Mod+0" => Key::Mod('0'),
            "Mod+/" => Key::Mod('/'),
            _ => return None,
        })
    }

    fn editor_name(self) -> Option<&'static str> {
        Some(match self {
            Key::Up => "ArrowUp",
            Key::Down => "ArrowDown",
            Key::Activate => "Enter",
            Key::Escape => "Escape",
            Key::Home => "Home",
            Key::End => "End",
            Key::PageUp => "PageUp",
            Key::PageDown => "PageDown",
            Key::Backspace => "Backspace",
            Key::Tab => "Tab",
            Key::ShiftTab => "Shift+Tab",
            Key::Mod('B') => "Mod+B",
            Key::Mod('I') => "Mod+I",
            Key::Mod('K') => "Mod+K",
            Key::Mod('1') => "Mod+1",
            Key::Mod('2') => "Mod+2",
            Key::Mod('3') => "Mod+3",
            Key::Mod('4') => "Mod+4",
            Key::Mod('0') => "Mod+0",
            Key::Mod('/') => "Mod+/",
            _ => return None,
        })
    }

    /// The key a platform adapter sends as `code`, or `None` for one the View does not use.
    pub fn from_code(code: i64) -> Option<Key> {
        Some(match code {
            0 => Key::Tab,
            1 => Key::Up,
            2 => Key::Down,
            3 => Key::Left,
            4 => Key::Right,
            5 => Key::Home,
            6 => Key::End,
            7 => Key::Activate,
            8 => Key::Escape,
            9 => Key::PageUp,
            10 => Key::PageDown,
            11 => Key::Space,
            12 => Key::Backspace,
            13 => Key::ShiftTab,
            14 => Key::ContextMenu,
            15 => Key::ModHome,
            16 => Key::ModEnd,
            _ if code >= MOD_BASE => Key::Mod(
                char::from_u32(u32::try_from(code.checked_sub(MOD_BASE)?).ok()?)
                    .filter(|c| !c.is_control())?,
            ),
            _ => Key::Char(
                char::from_u32(u32::try_from(code.checked_sub(CHAR_BASE)?).ok()?)
                    .filter(|c| !c.is_control())?,
            ),
        })
    }
}

impl ViewInteraction {
    pub(super) fn revealable<'a>(
        &'a self,
        frame: &'a PresentedFrame,
    ) -> impl Fn(&NodeSnapshot) -> bool + 'a {
        move |node| self.scroll.can_reveal(frame, node)
    }

    /// The item a composite at `container` last had focused, if the frame still shows it.
    pub(super) fn remembered<'a>(
        &'a self,
        frame: &'a PresentedFrame,
    ) -> impl Fn(usize) -> Option<usize> + 'a {
        move |container| {
            self.composite_focus
                .get(&*frame.nodes[container].identity)
                .and_then(|item| frame.index_of(item))
        }
    }

    pub(super) fn keyboard_origin(&self) -> Option<usize> {
        let frame = self.frame.as_ref()?;
        match &self.pending_focus {
            Some(pending) => frame.index_of(&pending.identity),
            None => self.keyboard_focus,
        }
    }

    /// Navigate to `index`; reveal it first if needed, then optionally activate it.
    pub(super) fn navigate(
        &mut self,
        index: usize,
        activate: bool,
        page: PageTicket,
    ) -> Vec<Effect> {
        self.navigate_to(index, activate, false, true, page)
    }

    /// Like `navigate`; `edit` starts editing a text editor it lands on (Tab, not arrows),
    /// and `reveal` scrolls the target into view (skipped on initial dialog mount so a sheet
    /// with a bottom control opens at its top instead of scrolled to its end).
    fn navigate_to(
        &mut self,
        index: usize,
        activate: bool,
        edit: bool,
        reveal: bool,
        page: PageTicket,
    ) -> Vec<Effect> {
        let Some(frame) = self.frame.clone() else {
            return Vec::new();
        };
        if !navigation::candidate(&frame, index, self.revealable(&frame)) {
            return Vec::new();
        }
        // A focus the pointer moved shows no ring and leaves the scroll alone: a dialog closing
        // after the window turned would scroll its invoker into the layout the window leaves.
        let visible = self.origin != super::FocusOrigin::Pointer;
        self.pending_focus = Some(PendingFocus {
            identity: frame.nodes[index].identity.to_string(),
            activate,
            page,
            visible,
            edit,
        });
        let mut effects = vec![Effect::StopFling];
        if reveal && visible && self.scroll.reveal(&frame, &frame.nodes[index]) {
            effects.push(Effect::Redraw);
            return effects;
        }
        effects.extend(self.finish_keyboard(page));
        effects
    }

    /// A dialog or menu that opened takes keyboard focus on its first control; one that closed
    /// returns it to what had it before. A pointer moves that focus too, without a ring.
    /// A top-layer popover takes no focus on open; on close it returns focus to its invoker
    /// when focus was inside it or is gone, as HTML does.
    fn track_dialogs(&mut self, page: PageTicket) -> Vec<Effect> {
        let Some(frame) = self.frame.clone() else {
            return Vec::new();
        };
        let overlay = navigation::active_overlay(&frame);
        let open = overlay.map(|index| frame.nodes[index].identity.clone());
        let shown = |identity: &str| {
            frame
                .index_of(identity)
                .is_some_and(|index| frame::visible(&frame.nodes[index]))
        };
        let before = self
            .keyboard_origin()
            .map(|index| frame.nodes[index].identity.to_string())
            .or_else(|| self.invoker.clone());
        let mut effects = Vec::new();
        // Dialogs no longer shown hand focus back, innermost first.
        while let Some((dialog, _)) = self.dialogs.last() {
            if shown(dialog) {
                break;
            }
            let (_, restore) = self.dialogs.pop().unwrap();
            if let Some(index) = restore.and_then(|identity| frame.index_of(&identity)) {
                effects.extend(self.navigate(index, false, page));
            }
        }
        while let Some((popover, _)) = self.popovers.last() {
            if shown(popover) {
                break;
            }
            let (popover, restore) = self.popovers.pop().unwrap();
            let focus = self
                .keyboard_focus
                .map(|index| frame.nodes[index].identity.to_string());
            let lost = focus.as_deref().is_none_or(|focus| {
                focus.starts_with(&*popover) && focus.as_bytes().get(popover.len()) == Some(&b'/')
            });
            if lost && let Some(index) = restore.and_then(|identity| frame.index_of(&identity)) {
                effects.extend(self.navigate(index, false, page));
            }
        }
        for node in &frame.nodes {
            let popover = node.panel
                && !node.modal
                && node.role.as_deref() != Some("menu")
                && frame::visible(node);
            if popover
                && !self
                    .popovers
                    .iter()
                    .any(|(open, _)| *open == *node.identity)
            {
                self.popovers
                    .push((node.identity.to_string(), before.clone()));
            }
        }
        if let Some(dialog) = open
            && self.dialogs.last().is_none_or(|(top, _)| *top != dialog)
        {
            // A menu returns focus to the control that opened it, wherever focus was: a tap on
            // a menu item opens its submenu while focus still rests on the menu's first item.
            let opener = self.invoker.clone().filter(|identity| {
                overlay.is_some_and(|index| frame.nodes[index].role.as_deref() == Some("menu"))
                    && frame
                        .index_of(identity)
                        .is_some_and(|index| frame.nodes[index].states[2] == Some(true))
            });
            self.dialogs.push((dialog.to_string(), opener.or(before)));
            if let Some(first) = overlay.and_then(|overlay| {
                navigation::first_inside(
                    &frame,
                    overlay,
                    self.revealable(&frame),
                    self.remembered(&frame),
                )
            }) {
                effects.extend(self.navigate_to(first, false, false, false, page));
            }
        }
        effects
    }

    /// A close request reaches the View while the frame shows a box that takes one.
    pub fn close_request(&mut self) -> Option<Vec<Effect>> {
        let frame = self.frame.as_ref()?;
        if !frame.nodes.iter().any(|node| node.close_request) {
            return None;
        }
        self.dispatches.push(super::Dispatch::Escape);
        Some(vec![Effect::Dispatch])
    }

    pub(super) fn finish_keyboard(&mut self, page: PageTicket) -> Vec<Effect> {
        let mut effects = self.track_dialogs(page);
        effects.extend(self.finish_pending(page));
        effects
    }

    fn finish_pending(&mut self, page: PageTicket) -> Vec<Effect> {
        let Some(pending) = self.pending_focus.take() else {
            return Vec::new();
        };
        let Some(frame) = self.frame.clone() else {
            return Vec::new();
        };
        if pending.page != page {
            return Vec::new();
        }
        let Some(index) = frame.index_of(&pending.identity) else {
            return Vec::new();
        };
        if !navigation::candidate(&frame, index, self.revealable(&frame)) {
            return Vec::new();
        }
        if pending.visible && self.scroll.reveal(&frame, &frame.nodes[index]) {
            self.pending_focus = Some(pending);
            return vec![Effect::Redraw];
        }
        if !frame::visible(&frame.nodes[index]) {
            return Vec::new();
        }
        let changed = self.keyboard_focus != Some(index);
        self.keyboard_focus = Some(index);
        if let Some((container, _)) = Composites::new(&frame).container_of(index) {
            self.composite_focus.insert(
                frame.nodes[container].identity.to_string(),
                frame.nodes[index].identity.to_string(),
            );
        }
        self.focus_visible = pending.visible;
        let mut effects = vec![Effect::FocusRing {
            node: index,
            visible: pending.visible,
        }];
        // Focus has one owner: an editor it leaves stops editing, unless the target starts
        // editing itself (the input method then moves straight to it, keyboard up).
        let target = &frame.nodes[index];
        let edits =
            (pending.activate && frame::editable(target)) || (pending.edit && text_editor(target));
        if !edits
            && let Some(editor) = frame.nodes.iter().find(|node| {
                node.identity != target.identity
                    && node
                        .input
                        .as_ref()
                        .is_some_and(|input| input.edit_token.is_some())
            })
        {
            self.dispatches.push(super::Dispatch::BlurEditor {
                identity: editor.identity.to_string(),
            });
            effects.push(Effect::Dispatch);
        }
        if changed && let Some(id) = self.ids.id(index) {
            effects.push(Effect::Accessibility(AccessibilityEffect::InputFocused {
                id,
            }));
        }
        if pending.activate {
            effects.extend(self.activate(index, None, false, None));
        } else if pending.edit && text_editor(&frame.nodes[index]) {
            // Tab onto a text editor starts editing, as a click does: caret, IME and
            // the focused styles. A date or time editor keeps its picker for a deliberate press.
            effects.extend(self.activate(index, None, false, None));
            if let Some(activation) = &mut self.activation {
                activation.keyboard = true;
            }
        }
        effects
    }

    /// A hardware key while an editor owns focus, offered before the editor and its input method
    /// see it. Taken when the editor's `onKeyDown` lists it and nothing is being composed; an
    /// Escape the page did not list closes the topmost overlay. Otherwise the editor keeps it.
    pub fn editor_key(&mut self, key: Key) -> (bool, Vec<Effect>) {
        if self.inert {
            return (false, Vec::new());
        }
        let Some(frame) = self.frame.clone() else {
            return (false, Vec::new());
        };
        let Some(editor) = frame.nodes.iter().find(|node| {
            node.input
                .as_ref()
                .is_some_and(|input| input.edit_token.is_some())
        }) else {
            return (false, Vec::new());
        };
        let composing = editor
            .input
            .as_ref()
            .and_then(|input| input.edit.as_ref())
            .is_some_and(|edit| edit.composition.is_some());
        if composing {
            return (false, Vec::new());
        }
        if self.editor_key_dispatch(&frame, editor, key) {
            return (true, vec![Effect::Dispatch]);
        }
        if key == Key::Escape
            && let Some(effects) = self.close_request()
        {
            return (true, effects);
        }
        (false, Vec::new())
    }

    /// Queues `key` for `editor`'s `onKeyDown` when its map lists it.
    pub(super) fn editor_key_dispatch(
        &mut self,
        frame: &PresentedFrame,
        editor: &crate::scene::node::NodeSnapshot,
        key: Key,
    ) -> bool {
        let Some((handle, keys)) = &editor.key_map else {
            return false;
        };
        let Some(name) = key.editor_name().filter(|_| keys.contains(&key)) else {
            return false;
        };
        self.dispatches.push(super::Dispatch::EditorKey {
            commit: frame.commit,
            handle: *handle,
            identity: editor.identity.to_string(),
            key: name,
        });
        true
    }

    /// Hardware keys while no editor owns focus. Returns whether the key was consumed.
    pub fn key(
        &mut self,
        key: Key,
        shift: bool,
        repeat: bool,
        page: PageTicket,
    ) -> (bool, Vec<Effect>) {
        if self.inert {
            return (false, Vec::new());
        }
        let Some(frame) = self.frame.clone() else {
            return (false, Vec::new());
        };
        // As on the web, Space on a link is the platform's (it scrolls), not a press; in an
        // editor it is text, which reaches the editor through the input method.
        let key = match key {
            Key::Space
                if frame.nodes.iter().any(|node| {
                    node.input
                        .as_ref()
                        .is_some_and(|input| input.edit_token.is_some())
                }) || self
                    .keyboard_origin()
                    .and_then(|index| frame.node(index))
                    .is_some_and(|node| {
                        matches!(node.tag, "link" | "link-box") || node.input.is_some()
                    }) =>
            {
                return (false, Vec::new());
            }
            Key::Space => Key::Activate,
            key => key,
        };
        self.origin = super::FocusOrigin::Keyboard;
        // The View's picker takes the keys while it is open: arrows, pages, Return, Escape, digits.
        if frame.nodes.iter().any(|node| node.test_id == "lx-picker") {
            let name = match key {
                Key::Up => Some("ArrowUp".to_owned()),
                Key::Down => Some("ArrowDown".to_owned()),
                Key::Left => Some("ArrowLeft".to_owned()),
                Key::Right => Some("ArrowRight".to_owned()),
                Key::PageUp => Some("PageUp".to_owned()),
                Key::PageDown => Some("PageDown".to_owned()),
                Key::Activate => Some("Enter".to_owned()),
                Key::Escape => Some("Escape".to_owned()),
                Key::Char(character) if !character.is_control() => Some(character.to_string()),
                _ => None,
            };
            if let Some(key) = name {
                self.dispatches.push(super::Dispatch::PickerKey { key });
                return (true, vec![Effect::Dispatch]);
            }
        }
        if key == Key::Escape {
            // Consumed only while a dialog, menu or light-dismiss popover is open; otherwise the
            // platform may use it too.
            let open =
                !self.dialogs.is_empty() || frame.nodes.iter().any(|node| node.close_request);
            self.dispatches.push(super::Dispatch::Escape);
            return (open, vec![Effect::Dispatch]);
        }
        // A tap focuses an editor without moving keyboard focus; keys start from it, or Tab
        // would land on the first field again when the tapped one is first.
        let origin = self.keyboard_origin().or_else(|| {
            frame.nodes.iter().position(|node| {
                node.input
                    .as_ref()
                    .is_some_and(|input| input.edit_token.is_some())
            })
        });
        // Ctrl+Home and Ctrl+End mean more than Home and End only in a grid.
        let key = match key {
            Key::ModHome | Key::ModEnd
                if !origin.is_some_and(|index| {
                    matches!(
                        Composites::new(&frame).container_of(index),
                        Some((_, crate::interaction::composite::Composite::Grid))
                    )
                }) =>
            {
                if key == Key::ModHome {
                    Key::Home
                } else {
                    Key::End
                }
            }
            key => key,
        };
        if key == Key::ContextMenu {
            if let Some(origin_index) = origin
                && let Some(origin_node) = frame.node(origin_index)
            {
                let identity = origin_node.identity.to_string();
                let target = (0..frame.nodes.len()).rev().find(|&index| {
                    let other = &frame.nodes[index];
                    other.on_context_menu.is_some()
                        && (index == origin_index
                            || identity.starts_with(&format!("{}/", other.identity)))
                });
                if let Some(index) = target {
                    let [x, y, w, h] = origin_node.bounds;
                    if self.context_menu_dispatch(
                        &frame,
                        index,
                        [x + w * 0.5, y + h * 0.5],
                        "keyboard",
                    ) {
                        return (true, vec![Effect::Dispatch]);
                    }
                }
            }
            return (false, Vec::new());
        }
        if let Some(index) = origin
            && let Some(node) = frame.node(index).filter(|node| frame::slider_enabled(node))
        {
            let range = node.range.clone().unwrap();
            let value = self.slider.value(node).unwrap_or(range.value);
            let next = match key {
                Key::Left | Key::Down => Some(slider::shift(&range, value, -1)),
                Key::Right | Key::Up => Some(slider::shift(&range, value, 1)),
                Key::Home => Some(range.min),
                Key::End => Some(range.max),
                _ => None,
            };
            if let Some(next) = next {
                return (true, self.propose_number(index, next, page));
            }
            if key == Key::Activate {
                return (true, Vec::new());
            }
        }
        // In a composite (menu, tab list, radio group, toolbar, list box, tree) arrows move between
        // its items, Home and End go to the ends and, where ARIA's pattern has it, a character jumps
        // to the next item whose name starts with it.
        // In a menu the arrow pointing forward opens the focused item's submenu; the arrow pointing
        // back closes the submenu focus is in.
        if let Some(index) = origin
            && matches!(key, Key::Left | Key::Right)
            && let Some((container, crate::interaction::composite::Composite::Menu)) =
                Composites::new(&frame).container_of(index)
        {
            let forward = (key == Key::Right) != frame.nodes[container].rtl;
            if forward && frame.nodes[index].states[2] == Some(false) {
                return (true, self.activate(index, None, false, None));
            }
            if !forward && self.in_submenu(&frame, index) {
                self.dispatches.push(super::Dispatch::Escape);
                return (true, vec![Effect::Dispatch]);
            }
        }
        // In a tree the arrow pointing forward opens a closed branch and the arrow pointing back
        // closes an open one; on any other item they move to its first child and to its parent.
        if let Some(index) = origin
            && matches!(key, Key::Left | Key::Right)
            && let Some((container, crate::interaction::composite::Composite::Tree)) =
                Composites::new(&frame).container_of(index)
        {
            let forward = (key == Key::Right) != frame.nodes[container].rtl;
            if frame.nodes[index].states[2] == Some(!forward)
                && frame::clickable(&frame.nodes[index])
            {
                return (true, self.activate(index, None, false, None));
            }
        }
        // A grid that pages (a calendar's months) hears PageUp and PageDown itself.
        if let Some(index) = origin
            && matches!(key, Key::PageUp | Key::PageDown)
            && let Some((container, crate::interaction::composite::Composite::Grid)) =
                Composites::new(&frame).container_of(index)
            && let Some(handle) = frame.nodes[container].on_page
        {
            self.dispatches.push(super::Dispatch::GridPage {
                commit: frame.commit,
                handle,
                identity: frame.nodes[container].identity.to_string(),
                next: key == Key::PageDown,
            });
            return (true, vec![Effect::Dispatch]);
        }
        if let Some(index) = origin
            && let Some((target, activate)) = self.composite_key(&frame, index, key)
        {
            return (
                true,
                target
                    .map(|next| self.navigate(next, activate, page))
                    .unwrap_or_default(),
            );
        }
        // Arrows on its own axis, Home and End step a drag element through its points in order.
        if let Some(index) = origin
            && let Some(node) = frame.node(index).filter(|node| frame::draggable(node))
        {
            let drag = node.drag.as_ref().unwrap();
            let horizontal = drag.axis == ScrollAxis::Horizontal;
            let release = match key {
                Key::Right if horizontal => self.drag.step(&node.identity, 1),
                Key::Left if horizontal => self.drag.step(&node.identity, -1),
                Key::Down if !horizontal => self.drag.step(&node.identity, 1),
                Key::Up if !horizontal => self.drag.step(&node.identity, -1),
                Key::Home => self.drag.go(&node.identity, 0),
                Key::End => self.drag.go(&node.identity, drag.points.len() - 1),
                Key::Activate if !frame::hit_target(node) => return (true, Vec::new()),
                _ => None,
            };
            if release.is_some() {
                return (true, vec![Effect::Redraw]);
            }
            if matches!(key, Key::Home | Key::End)
                || (horizontal && matches!(key, Key::Left | Key::Right))
                || (!horizontal && matches!(key, Key::Up | Key::Down))
            {
                return (true, Vec::new());
            }
        }
        // Arrows on its axis step an `onPointer` element that reports a value; Up is more.
        if let Some(index) = origin
            && let Some(node) = frame.node(index).filter(|node| frame::steppable(node))
        {
            let vertical = node.on_pointer_event.is_some_and(|(_, keeps)| !keeps[0]);
            let forward = match key {
                Key::Right if !vertical => Some(true),
                Key::Left if !vertical => Some(false),
                Key::Up if vertical => Some(true),
                Key::Down if vertical => Some(false),
                _ => None,
            };
            if let Some(forward) = forward {
                let identity = node.identity.to_string();
                return (true, self.pointer_step(&identity, forward));
            }
        }
        // `+` (or `=`) and `-` zoom the nearest `onPinch` element, from anywhere inside it.
        if let Some(index) = origin
            && let Key::Char(character @ ('+' | '=' | '-')) = key
            && let Some(target) = Self::zoom_target(&frame, index)
        {
            return (true, self.zoom_step(target, character != '-'));
        }
        // Arrows and pages pan a focused `onPinch` element that hears `onWheel`.
        if let Some(index) = origin
            && frame.node(index).is_some_and(frame::zoomable)
            && let Some(delta) = self.wheel_key_delta(index, key)
        {
            let effects = self.wheel_step(index, delta);
            return (!effects.is_empty(), effects);
        }
        // Arrows change a select's choice without opening its picker, as on the Web.
        if matches!(key, Key::Left | Key::Right | Key::Up | Key::Down)
            && let Some(index) = origin
            && let Some(select) = frame.nodes[index]
                .select
                .as_ref()
                .filter(|s| s.on_select.is_some())
        {
            let forward = matches!(key, Key::Right | Key::Down);
            let count = select.options.len();
            let start =
                select
                    .selected
                    .unwrap_or(if forward { count.saturating_sub(1) } else { 0 });
            let next = (1..count)
                .map(|step| {
                    if forward {
                        (start + step) % count
                    } else {
                        (start + count - step) % count
                    }
                })
                .find(|candidate| select.options[*candidate].enabled);
            if let Some(next) = next {
                self.dispatches.push(Dispatch::Select {
                    commit: frame.commit,
                    identity: frame.nodes[index].identity.to_string(),
                    index: next,
                    value: select.options[next].value.clone(),
                });
                return (true, vec![Effect::Dispatch]);
            }
            return (true, Vec::new());
        }
        if matches!(key, Key::Left | Key::Right | Key::Up | Key::Down)
            && let Some(index) = origin.filter(|index| navigation::is_option(&frame, *index))
        {
            let direction = if matches!(key, Key::Left | Key::Up) {
                -1
            } else {
                1
            };
            let effects = navigation::adjacent_option(&frame, index, direction)
                .map(|next| self.navigate(next, true, page))
                .unwrap_or_default();
            return (true, effects);
        }
        if matches!(key, Key::Tab | Key::Up | Key::Down) {
            let direction = if shift || key == Key::Up { -1 } else { 1 };
            if let Some(next) = navigation::next(
                &frame,
                origin,
                direction,
                self.revealable(&frame),
                self.remembered(&frame),
            ) {
                return (
                    true,
                    self.navigate_to(next, false, key == Key::Tab, true, page),
                );
            }
        }
        if key == Key::Activate {
            if let Some(pending) = &mut self.pending_focus {
                if !repeat {
                    pending.activate = true;
                }
                return (true, Vec::new());
            }
            if let Some(index) = self.keyboard_focus {
                return (
                    true,
                    if repeat {
                        Vec::new()
                    } else {
                        self.activate(index, None, false, None)
                    },
                );
            }
        }
        (false, Vec::new())
    }

    /// Whether the menu holding `index` is the open one on top and opened from a menu item.
    fn in_submenu(&self, frame: &PresentedFrame, index: usize) -> bool {
        let focus: &str = &frame.nodes[index].identity;
        self.dialogs.last().is_some_and(|(menu, opener)| {
            focus.starts_with(menu.as_str())
                && focus.as_bytes().get(menu.len()) == Some(&b'/')
                && opener
                    .as_deref()
                    .and_then(|opener| frame.index_of(opener))
                    .is_some_and(|opener| frame.nodes[opener].role.as_deref() == Some("menuitem"))
        })
    }

    /// A composite key on item `index`: `None` when the key is not one, else the item to focus
    /// (`None` when there is none) and whether arriving activates it.
    fn composite_key(
        &self,
        frame: &PresentedFrame,
        index: usize,
        key: Key,
    ) -> Option<(Option<usize>, bool)> {
        let composites = Composites::new(frame);
        let (container, kind) = composites.container_of(index)?;
        let revealable = self.revealable(frame);
        if let Key::Char(character) = key {
            if !kind.types_ahead() || character.is_whitespace() {
                return None;
            }
            let items = composites.items(frame, container, &revealable);
            let at = items.iter().position(|item| *item == index)?;
            let name = |i: usize| {
                self.semantics()
                    .and_then(|semantics| semantics.ids.id(i).and_then(|id| semantics.node(id)))
                    .map(|node| node.name.to_lowercase())
                    .unwrap_or_default()
            };
            let wanted = character.to_lowercase().to_string();
            let target = (1..=items.len())
                .map(|step| items[(at + step) % items.len()])
                .find(|i| name(*i).starts_with(&wanted));
            return Some((target, false));
        }
        let movement = kind.movement(key, frame.nodes[container].rtl)?;
        let target = composites.step(frame, index, movement, &revealable);
        // A tree's Left and Right reach nothing on a leaf or a closed item; they stay consumed.
        let activate = kind.activates() && !matches!(movement, Move::Child | Move::Parent);
        Some((target, activate))
    }

    /// The host view gained keyboard focus from the system focus search.
    pub fn focus_entered(&mut self, backward: bool, page: PageTicket) -> Vec<Effect> {
        let Some(frame) = self.frame.clone() else {
            return Vec::new();
        };
        self.origin = super::FocusOrigin::Keyboard;
        match navigation::next(
            &frame,
            self.keyboard_origin(),
            if backward { -1 } else { 1 },
            self.revealable(&frame),
            self.remembered(&frame),
        ) {
            Some(next) => self.navigate_to(next, false, true, true, page),
            None => Vec::new(),
        }
    }

    pub fn focus_left(&mut self) -> Vec<Effect> {
        self.slider.cancel();
        self.pending_focus = None;
        self.keyboard_focus = None;
        let mut effects = vec![Effect::ClearFocusRing];
        effects.extend(self.sync_slider_press());
        effects
    }

    // ---- accessibility -------------------------------------------------
}

fn text_editor(node: &NodeSnapshot) -> bool {
    frame::editable(node)
        && node
            .input
            .as_ref()
            .is_some_and(|input| input.attributes.picker.is_none())
}
