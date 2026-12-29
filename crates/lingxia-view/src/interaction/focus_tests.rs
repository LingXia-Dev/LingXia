//! Keyboard focus: dialogs trap it and give it back; pointers never move it.
use super::policy_tests::node;
use crate::interaction::frame::PresentedFrame;
use crate::interaction::view::{Effect, Key, Pointer, PointerPhase, ViewInteraction};
use crate::scene::node::{InputSnapshot, NodeSnapshot};
use crate::session::lifecycle::{CommitTicket, PageTicket};
use std::sync::Arc;

fn button(identity: &str, y: f32) -> NodeSnapshot {
    let mut node = node(identity, "button", [0.0, y, 100.0, 40.0]);
    node.on_click = Some(1);
    node
}

fn dialog(identity: &str) -> NodeSnapshot {
    let mut node = node(identity, "view", [0.0, 200.0, 300.0, 200.0]);
    node.role = Some("dialog".into());
    node.modal = true;
    node
}

fn present(
    interaction: &mut ViewInteraction,
    nodes: Vec<NodeSnapshot>,
    commit: u64,
) -> Vec<Effect> {
    interaction
        .presented(
            Arc::new(PresentedFrame::new(CommitTicket::new(commit), 1.0, nodes)),
            0,
            &Default::default(),
            PageTicket::new(1),
        )
        .effects
}

/// The last focus move: the node and whether its ring shows.
fn focused(effects: &[Effect]) -> Option<(usize, bool)> {
    effects.iter().rev().find_map(|effect| match effect {
        Effect::FocusRing { node, visible } => Some((*node, *visible)),
        _ => None,
    })
}

fn ring(effects: &[Effect]) -> Option<usize> {
    focused(effects)
        .filter(|(_, visible)| *visible)
        .map(|(node, _)| node)
}

fn tab(interaction: &mut ViewInteraction) -> Option<usize> {
    ring(
        &interaction
            .key(Key::Tab, false, false, PageTicket::new(1))
            .1,
    )
}

#[test]
fn an_open_dialog_keeps_tab_inside_and_returns_focus_when_it_closes() {
    let page = || vec![button("/a", 0.0), button("/open", 50.0)];
    let with_dialog = || {
        let mut nodes = page();
        nodes.extend([
            dialog("/d"),
            button("/d/ok", 220.0),
            button("/d/cancel", 270.0),
        ]);
        nodes
    };
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, page(), 1);
    assert_eq!(tab(&mut interaction), Some(0));
    assert_eq!(tab(&mut interaction), Some(1));
    // Enter on "open" shows the dialog: focus moves to its first control.
    assert_eq!(ring(&present(&mut interaction, with_dialog(), 2)), Some(3));
    assert_eq!(tab(&mut interaction), Some(4));
    assert_eq!(
        tab(&mut interaction),
        Some(3),
        "Tab wraps inside the dialog"
    );
    // Closing it returns focus to "open".
    assert_eq!(ring(&present(&mut interaction, page(), 3)), Some(1));
}

#[test]
fn a_reload_with_a_dialog_open_starts_the_fresh_page_with_no_focus() {
    let page = || vec![button("/a", 0.0), button("/open", 50.0)];
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, page(), 1);
    tab(&mut interaction);
    tab(&mut interaction);
    present(
        &mut interaction,
        [page(), vec![dialog("/d"), button("/d/ok", 220.0)]].concat(),
        2,
    );
    interaction.reset();
    // The same identities come back: nothing of the old dialog hands focus to its opener.
    let effects = present(&mut interaction, page(), 3);
    assert_eq!(focused(&effects), None);
    assert_eq!(interaction.keyboard_focus(), None);
    assert_eq!(tab(&mut interaction), Some(0), "Tab starts from the top");
}

#[test]
fn a_dialog_opened_by_pointer_focuses_inside_without_a_ring_and_returns_focus_on_close() {
    let page = || vec![button("/open", 0.0)];
    let with_dialog = || vec![button("/open", 0.0), dialog("/d"), button("/d/ok", 220.0)];
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, page(), 1);
    tap(&mut interaction, 10.0);
    let effects = present(&mut interaction, with_dialog(), 2);
    assert_eq!(focused(&effects), Some((2, false)), "focused, no ring");
    assert!(
        effects.iter().any(|effect| matches!(
            effect,
            Effect::Accessibility(
                crate::interaction::view::AccessibilityEffect::InputFocused { .. }
            )
        )),
        "assistive tech hears the focus move"
    );
    // A pointer close hands focus back to the control that opened it, still without a ring.
    tap(&mut interaction, 230.0);
    assert_eq!(
        focused(&present(&mut interaction, page(), 3)),
        Some((0, false))
    );
    // Opened and closed from the keyboard, the ring shows.
    let mut keyed = ViewInteraction::default();
    present(&mut keyed, page(), 1);
    assert_eq!(tab(&mut keyed), Some(0));
    assert_eq!(ring(&present(&mut keyed, with_dialog(), 2)), Some(2));
    keyed.key(Key::Escape, false, false, PageTicket::new(1));
    assert_eq!(ring(&present(&mut keyed, page(), 3)), Some(0));
}

#[test]
fn a_closed_popover_returns_focus_to_its_invoker_only_when_focus_was_inside_it() {
    let page = || vec![button("/a", 0.0), button("/more", 50.0)];
    let with_popover = || {
        let mut nodes = page();
        let mut panel = node("/layer/panel", "view", [0.0, 100.0, 200.0, 80.0]);
        panel.panel = true;
        nodes.extend([panel, button("/layer/panel/item", 110.0)]);
        nodes
    };
    // Enter opens it: focus stays on the invoker (HTML popovers take none); Tab goes in;
    // Escape closes it and focus returns to the invoker, visibly.
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, page(), 1);
    tab(&mut interaction);
    assert_eq!(tab(&mut interaction), Some(1));
    assert_eq!(ring(&present(&mut interaction, with_popover(), 2)), Some(1));
    assert_eq!(tab(&mut interaction), Some(3));
    interaction.key(Key::Escape, false, false, PageTicket::new(1));
    assert_eq!(ring(&present(&mut interaction, page(), 3)), Some(1));
    // Focus outside the popover when it closes stays where it is.
    let mut outside = ViewInteraction::default();
    present(&mut outside, page(), 1);
    assert_eq!(tab(&mut outside), Some(0));
    present(&mut outside, with_popover(), 2);
    assert_eq!(ring(&present(&mut outside, page(), 3)), Some(0));
}

#[test]
fn a_popover_that_closes_beside_an_edited_field_leaves_the_field_its_focus() {
    let edited = |identity: &str| {
        let mut field = node(identity, "textarea", [0.0, 50.0, 100.0, 40.0]);
        field.input = Some(edited_input());
        field
    };
    let popover = |inside: NodeSnapshot| {
        let mut panel = node("/layer/panel", "view", [0.0, 100.0, 200.0, 80.0]);
        panel.panel = true;
        [panel, inside]
    };
    // The page moves the focus from the pressed button to a field; the popover takes none.
    let page = || vec![button("/a", 0.0), edited("/field")];
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, vec![button("/a", 0.0)], 1);
    tap(&mut interaction, 10.0);
    present(&mut interaction, page(), 2);
    let mut open = page();
    open.extend(popover(button("/layer/panel/bold", 110.0)));
    present(&mut interaction, open, 3);
    let closed = present(&mut interaction, page(), 4);
    assert_eq!(focused(&closed), None, "the field is still edited");
    // A field edited inside the popover goes with it: the button that opened it is focused.
    let page = || vec![button("/a", 0.0)];
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, page(), 1);
    tap(&mut interaction, 10.0);
    let mut open = page();
    open.extend(popover(edited("/layer/panel/field")));
    present(&mut interaction, open, 2);
    let closed = present(&mut interaction, page(), 3);
    assert_eq!(focused(&closed), Some((0, false)));
}

fn edited_input() -> InputSnapshot {
    InputSnapshot {
        display: None,
        attributes: Default::default(),
        value: String::new(),
        placeholder: String::new(),
        secure: false,
        keyboard: "text".into(),
        input_filter: None,
        auto_focus: false,
        submit_on_enter: false,
        enabled: true,
        on_input: None,
        on_submit: None,
        on_paste: None,
        hears_history: false,
        hears_copy: [false; 2],
        hears_select_all: false,
        edit: None,
        edit_token: Some(1),
        geometry: None,
        scroll_offset: [0.0; 2],
        scrolled: false,
        ime: Default::default(),
        raise_keyboard: false,
        show_picker: false,
    }
}

fn field(identity: &str, top: f32) -> NodeSnapshot {
    let mut field = node(identity, "input", [0.0, top, 100.0, 40.0]);
    field.input = Some(InputSnapshot {
        value: "one two".into(),
        ..edited_input()
    });
    field
}

fn finger(phase: PointerPhase) -> Pointer {
    Pointer {
        phase,
        x: 16.0,
        y: 20.0,
        ..Default::default()
    }
}

#[test]
fn an_editor_press_follows_the_field_across_a_redraw() {
    use crate::interaction::view::{Dispatch, EditorTouch, PointerPhase::*};
    let page = PageTicket::new(1);
    for (touch, read_only) in [
        (EditorTouch::Word, false),
        (EditorTouch::Word, true),
        (EditorTouch::Hold, false),
        (EditorTouch::Tap, false),
    ] {
        let mut interaction = ViewInteraction::default();
        let mut field = field("/field", 0.0);
        field.input.as_mut().unwrap().attributes.read_only = read_only;
        if touch == EditorTouch::Hold {
            field.input.as_mut().unwrap().edit_token = None;
        }
        present(&mut interaction, vec![field.clone()], 1);
        interaction.pointer(finger(Down), page);
        if touch == EditorTouch::Hold {
            interaction.long_press();
        }
        let effects = present(&mut interaction, vec![button("/other", 80.0), field], 2);
        assert!(!effects.contains(&Effect::CancelLongPress));
        if touch == EditorTouch::Word {
            assert!(interaction.long_press().contains(&Effect::Dispatch));
        }
        interaction.pointer(finger(Up), page);
        assert_eq!(
            interaction.take_dispatch(),
            [Dispatch::Editor {
                node: 1,
                commit: CommitTicket::new(2),
                point: Some([16.0, 20.0]),
                word: touch == EditorTouch::Word,
                touch: Some(touch),
                keyboard: false,
            }]
        );
    }
}

#[test]
fn a_long_press_misses_an_editor_that_moved_or_was_replaced_or_disabled() {
    use crate::interaction::view::PointerPhase::*;
    let page = PageTicket::new(1);
    let mut disabled = field("/field", 0.0);
    disabled.input.as_mut().unwrap().enabled = false;
    for next in [
        vec![field("/field", 80.0)],
        vec![field("/other", 0.0)],
        vec![disabled],
        vec![field("/field", 0.0), button("/cover", 0.0)],
        vec![],
    ] {
        let mut interaction = ViewInteraction::default();
        present(&mut interaction, vec![field("/field", 0.0)], 1);
        interaction.pointer(finger(Down), page);
        present(&mut interaction, next, 2);
        assert!(interaction.long_press().is_empty());
        interaction.pointer(finger(Up), page);
        assert!(interaction.take_dispatch().is_empty());
    }
}

#[test]
fn a_menu_opened_from_the_keyboard_focuses_its_first_item_and_returns_focus_on_close() {
    let page = || vec![button("/a", 0.0), button("/more", 50.0)];
    let with_menu = || {
        let mut nodes = page();
        // The popover's dismiss backdrop comes first in the layer and is hidden from assistive tech.
        let mut backdrop = button("/layer/backdrop", 0.0);
        backdrop.accessibility_hidden = Some(true);
        let mut menu = node("/layer/panel", "view", [0.0, 100.0, 100.0, 80.0]);
        menu.role = Some("menu".into());
        let mut rename = button("/layer/panel/rename", 100.0);
        rename.role = Some("menuitem".into());
        let mut delete = button("/layer/panel/delete", 140.0);
        delete.role = Some("menuitem".into());
        nodes.extend([backdrop, menu, rename, delete]);
        nodes
    };
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, page(), 1);
    assert_eq!(tab(&mut interaction), Some(0));
    assert_eq!(tab(&mut interaction), Some(1));
    // Enter on "more" opens the menu: focus lands on its first item, not the backdrop.
    assert_eq!(ring(&present(&mut interaction, with_menu(), 2)), Some(4));
    assert_eq!(tab(&mut interaction), Some(5));
    // Choosing an item closes the menu; focus returns to "more".
    assert_eq!(ring(&present(&mut interaction, page(), 3)), Some(1));
}

#[test]
fn a_dialog_popover_with_auto_focus_off_leaves_focus_on_its_invoker() {
    let page = || vec![button("/a", 0.0), button("/more", 50.0)];
    let with_panel = |auto_focus: bool| {
        let mut nodes = page();
        let mut panel = node("/layer/panel", "view", [0.0, 100.0, 200.0, 80.0]);
        panel.panel = true;
        panel.role = Some("dialog".into());
        panel.no_auto_focus = !auto_focus;
        nodes.extend([panel, button("/layer/panel/item", 110.0)]);
        nodes
    };
    // By default a dialog popover takes focus on its first control.
    let mut taken = ViewInteraction::default();
    present(&mut taken, page(), 1);
    tab(&mut taken);
    tab(&mut taken);
    assert_eq!(ring(&present(&mut taken, with_panel(true), 2)), Some(3));
    // With autoFocus off, focus stays on "more"; Tab goes in, and closing hands it back.
    let mut kept = ViewInteraction::default();
    present(&mut kept, page(), 1);
    tab(&mut kept);
    assert_eq!(tab(&mut kept), Some(1));
    assert_eq!(ring(&present(&mut kept, with_panel(false), 2)), Some(1));
    assert_eq!(tab(&mut kept), Some(3));
    assert_eq!(ring(&present(&mut kept, page(), 3)), Some(1));
    // Still open and later in node order, it does not hide a menu that opens under it.
    let mut both = ViewInteraction::default();
    present(&mut both, page(), 1);
    tab(&mut both);
    present(&mut both, with_panel(false), 2);
    let mut menu = node("/menu", "view", [0.0, 200.0, 200.0, 80.0]);
    menu.panel = true;
    menu.role = Some("menu".into());
    let mut nodes = page();
    nodes.extend([menu, button("/menu/item", 210.0)]);
    nodes.extend(with_panel(false).split_off(2));
    assert_eq!(ring(&present(&mut both, nodes, 3)), Some(3));
}

#[test]
fn a_menu_takes_home_end_wrapping_arrows_and_type_ahead() {
    use super::policy_tests::node;
    use super::view::*;
    use crate::session::lifecycle::{CommitTicket, PageTicket};
    let mut menu = node("m", "view", [0.0, 0.0, 100.0, 120.0]);
    menu.role = Some("menu".into());
    menu.accessibility_label = Some("Actions".into());
    let items = ["Rename", "Share", "Delete"]
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let mut item = node(
                &format!("m/{i}"),
                "button",
                [0.0, 40.0 * i as f32, 100.0, 40.0],
            );
            item.role = Some("menuitem".into());
            item.text = (*name).into();
            item.test_id = format!("item-{i}");
            item.on_click = Some(10 + i as u64);
            item
        });
    let nodes: Vec<_> = std::iter::once(menu).chain(items).collect();
    let mut interaction = ViewInteraction::default();
    let page = PageTicket::new(1);
    let offsets = interaction.offsets();
    interaction.presented(
        std::sync::Arc::new(super::frame::PresentedFrame::new(
            CommitTicket::new(1),
            1.0,
            nodes,
        )),
        interaction.scroll().revision(),
        &offsets,
        page,
    );
    let press = |interaction: &mut ViewInteraction, on: &str, key: &str| {
        interaction
            .automate(
                &format!("[data-testid=\"{on}\"]"),
                None,
                AutomationAct::Press(key.into()),
                false,
                page,
            )
            .unwrap();
        interaction.keyboard_focus()
    };
    assert_eq!(press(&mut interaction, "item-0", "End"), Some(3));
    assert_eq!(
        press(&mut interaction, "item-2", "ArrowDown"),
        Some(1),
        "arrows wrap inside a menu"
    );
    assert_eq!(press(&mut interaction, "item-0", "Home"), Some(1));
    assert_eq!(
        press(&mut interaction, "item-0", "d"),
        Some(3),
        "a letter jumps to the next item it starts"
    );
    assert_eq!(press(&mut interaction, "item-2", "S"), Some(2));
    assert_eq!(press(&mut interaction, "item-1", "ArrowUp"), Some(1));
}

fn composite(identity: &str, role: &str, y: f32) -> NodeSnapshot {
    let mut node = node(identity, "view", [0.0, y, 300.0, 40.0]);
    node.role = Some(role.into());
    node
}

/// Item `i` of `container`: a button with `role`, test id `<container>-<i>`, handle 100 + i.
fn item(container: &str, i: usize, role: &str, y: f32) -> NodeSnapshot {
    let mut node = button(&format!("{container}/{i}"), y);
    node.bounds = [40.0 * i as f32, y, 40.0, 40.0];
    node.visible_bounds = node.bounds;
    node.role = Some(role.into());
    node.test_id = format!("{container}-{i}");
    node.text = format!("{container} {i}");
    node.on_click = Some(100 + i as u64);
    node
}

fn press(interaction: &mut ViewInteraction, on: &str, key: &str) -> Option<usize> {
    use crate::interaction::view::AutomationAct;
    interaction
        .automate(
            &format!("[data-testid=\"{on}\"]"),
            None,
            AutomationAct::Press(key.into()),
            false,
            PageTicket::new(1),
        )
        .unwrap();
    interaction.keyboard_focus()
}

fn clicks(interaction: &mut ViewInteraction) -> Vec<u64> {
    interaction
        .take_dispatch()
        .into_iter()
        .filter_map(|dispatch| match dispatch {
            crate::interaction::view::Dispatch::Click { handle, .. } => Some(handle),
            _ => None,
        })
        .collect()
}

#[test]
fn a_tab_list_takes_one_stop_on_its_selected_tab_and_arrows_activate_mirrored_in_rtl() {
    let tabs = |rtl: bool| {
        let mut list = composite("t", "tablist", 0.0);
        list.rtl = rtl;
        let mut nodes = vec![button("/before", 100.0), list];
        for i in 0..3 {
            let mut tab = item("t", i, "tab", 0.0);
            tab.states[1] = Some(i == 1);
            nodes.push(tab);
        }
        nodes.push(button("/after", 200.0));
        nodes
    };
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, tabs(false), 1);
    assert_eq!(tab(&mut interaction), Some(0));
    assert_eq!(
        tab(&mut interaction),
        Some(3),
        "the selected tab is the stop"
    );
    assert_eq!(tab(&mut interaction), Some(5), "Tab leaves the list");
    clicks(&mut interaction);
    assert_eq!(press(&mut interaction, "t-1", "ArrowRight"), Some(4));
    assert_eq!(
        clicks(&mut interaction),
        [102],
        "arriving activates the tab"
    );
    assert_eq!(
        press(&mut interaction, "t-2", "ArrowRight"),
        Some(2),
        "arrows wrap"
    );
    assert_eq!(press(&mut interaction, "t-0", "End"), Some(4));
    present(&mut interaction, tabs(true), 2);
    assert_eq!(
        press(&mut interaction, "t-1", "ArrowRight"),
        Some(2),
        "right goes back in RTL"
    );
}

#[test]
fn a_radio_group_stops_on_its_checked_radio_and_a_toolbar_on_its_last_focused_control() {
    let nodes = || {
        let mut nodes = vec![composite("r", "radiogroup", 0.0)];
        for i in 0..3 {
            let mut radio = item("r", i, "radio", 0.0);
            radio.states[6] = Some(i == 2);
            nodes.push(radio);
        }
        nodes.push(composite("b", "toolbar", 100.0));
        nodes.extend((0..3).map(|i| item("b", i, "", 100.0)));
        nodes
            .iter_mut()
            .filter(|n| n.role.as_deref() == Some(""))
            .for_each(|n| n.role = None);
        nodes.push(button("/after", 200.0));
        nodes
    };
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, nodes(), 1);
    assert_eq!(
        tab(&mut interaction),
        Some(3),
        "the checked radio is the stop"
    );
    assert_eq!(
        press(&mut interaction, "r-2", "ArrowDown"),
        Some(1),
        "down wraps to the first"
    );
    assert_eq!(
        tab(&mut interaction),
        Some(5),
        "the toolbar's first control"
    );
    assert_eq!(press(&mut interaction, "b-0", "ArrowRight"), Some(6));
    clicks(&mut interaction);
    assert_eq!(press(&mut interaction, "b-1", "Home"), Some(5));
    assert!(
        clicks(&mut interaction).is_empty(),
        "a toolbar only moves focus"
    );
    assert_eq!(
        press(&mut interaction, "b-0", "ArrowDown"),
        Some(6),
        "down moves on, for a toolbar laid out as a column"
    );
    assert_eq!(press(&mut interaction, "b-1", "ArrowUp"), Some(5));
    assert_eq!(press(&mut interaction, "b-0", "ArrowRight"), Some(6));
    assert_eq!(tab(&mut interaction), Some(8));
    let back = interaction.key(Key::Tab, true, false, PageTicket::new(1)).1;
    assert_eq!(
        ring(&back),
        Some(6),
        "Shift+Tab returns to the control focused last"
    );
}

#[test]
fn a_list_box_stops_at_its_ends_and_a_tree_walks_levels() {
    let nodes = || {
        let mut nodes = vec![composite("l", "listbox", 0.0)];
        nodes.extend((0..3).map(|i| item("l", i, "option", 0.0)));
        nodes.push(composite("t", "tree", 100.0));
        // Fruit (expanded) > Apple, Pear; Nuts (collapsed).
        for (i, level, expanded) in [
            (0, 1, Some(true)),
            (1, 2, None),
            (2, 2, None),
            (3, 1, Some(false)),
        ] {
            let mut tree_item = item("t", i, "treeitem", 100.0 + 40.0 * i as f32);
            tree_item.aria_level = Some(level);
            tree_item.states[2] = expanded;
            nodes.push(tree_item);
        }
        nodes
    };
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, nodes(), 1);
    assert_eq!(press(&mut interaction, "l-0", "End"), Some(3));
    assert_eq!(
        press(&mut interaction, "l-2", "ArrowDown"),
        Some(3),
        "a list box does not wrap"
    );
    assert_eq!(
        press(&mut interaction, "t-0", "ArrowRight"),
        Some(6),
        "into an expanded item"
    );
    assert_eq!(
        press(&mut interaction, "t-2", "ArrowLeft"),
        Some(5),
        "up to the parent"
    );
    assert!(
        clicks(&mut interaction).is_empty(),
        "moving presses nothing"
    );
    assert_eq!(
        press(&mut interaction, "t-3", "ArrowRight"),
        Some(8),
        "a closed branch keeps focus"
    );
    assert_eq!(clicks(&mut interaction), [103], "and is pressed open");
    assert_eq!(press(&mut interaction, "t-0", "ArrowLeft"), Some(5));
    assert_eq!(
        clicks(&mut interaction),
        [100],
        "an open branch is pressed shut"
    );
    assert_eq!(
        press(&mut interaction, "t-3", "ArrowLeft"),
        Some(8),
        "a closed top-level branch has nowhere to go"
    );
    assert_eq!(
        press(&mut interaction, "t-1", "ArrowRight"),
        Some(6),
        "a leaf stays"
    );
    assert!(clicks(&mut interaction).is_empty());
    assert_eq!(press(&mut interaction, "t-3", "ArrowUp"), Some(7));
    // Right to left the arrows swap.
    let mut mirrored = nodes();
    mirrored[4].rtl = true;
    present(&mut interaction, mirrored, 2);
    press(&mut interaction, "t-3", "ArrowLeft");
    assert_eq!(clicks(&mut interaction), [103], "Left opens");
    press(&mut interaction, "t-0", "ArrowRight");
    assert_eq!(clicks(&mut interaction), [100], "Right closes");
    assert_eq!(
        press(&mut interaction, "t-0", "ArrowLeft"),
        Some(6),
        "Left moves into an open branch"
    );
    assert_eq!(
        press(&mut interaction, "t-2", "ArrowRight"),
        Some(5),
        "Right moves to the parent"
    );
}

fn tap(interaction: &mut ViewInteraction, y: f32) {
    let at = |phase| Pointer {
        phase,
        x: 10.0,
        y,
        slop: 8.0,
        velocity: [0.0; 2],
        min_fling: 50.0,
        ..Default::default()
    };
    interaction.pointer(at(PointerPhase::Down), PageTicket::new(1));
    interaction.pointer(at(PointerPhase::Up), PageTicket::new(1));
}

#[test]
fn focus_origin_follows_the_last_input_and_only_a_pointer_hides_focus() {
    use crate::interaction::view::AccessibilityAction;
    use crate::interaction::view::FocusOrigin;
    let mut interaction = ViewInteraction::default();
    present(
        &mut interaction,
        vec![button("/a", 0.0), button("/b", 50.0)],
        1,
    );
    assert_eq!(interaction.focus_origin(), FocusOrigin::Pointer);
    assert_eq!(tab(&mut interaction), Some(0));
    assert_eq!(interaction.focus_origin(), FocusOrigin::Keyboard);
    tap(&mut interaction, 60.0);
    assert_eq!(interaction.focus_origin(), FocusOrigin::Pointer);
    let id = interaction.semantics().unwrap().ids.id(0).unwrap();
    interaction.accessibility(id, AccessibilityAction::Focus, PageTicket::new(1));
    assert_eq!(interaction.focus_origin(), FocusOrigin::Assistive);
}

#[test]
fn focus_the_page_moves_itself_keeps_the_last_origin_visible_after_keys_hidden_after_a_pointer() {
    use crate::interaction::view::AccessibilityAction;
    let page = || vec![button("/open", 0.0)];
    let with_dialog = || vec![button("/open", 0.0), dialog("/d"), button("/d/ok", 220.0)];
    // After a key: the dialog's first control takes focus, visibly.
    let mut keyed = ViewInteraction::default();
    present(&mut keyed, page(), 1);
    tab(&mut keyed);
    assert_eq!(ring(&present(&mut keyed, with_dialog(), 2)), Some(2));
    // After a pointer: focus moves in, but nothing shows.
    let mut tapped = ViewInteraction::default();
    present(&mut tapped, page(), 1);
    tap(&mut tapped, 10.0);
    assert_eq!(
        focused(&present(&mut tapped, with_dialog(), 2)),
        Some((2, false))
    );
    // An activation through assistive tech or automation is a tap: no ring either.
    let mut clicked = ViewInteraction::default();
    present(&mut clicked, page(), 1);
    let id = clicked.semantics().unwrap().ids.id(0).unwrap();
    clicked.accessibility(id, AccessibilityAction::Click, PageTicket::new(1));
    assert_eq!(
        focused(&present(&mut clicked, with_dialog(), 2)),
        Some((2, false))
    );
    // After an assistive action: visible, as after a key.
    let mut assisted = ViewInteraction::default();
    present(&mut assisted, page(), 1);
    let id = assisted.semantics().unwrap().ids.id(0).unwrap();
    assisted.accessibility(id, AccessibilityAction::Focus, PageTicket::new(1));
    assert_eq!(ring(&present(&mut assisted, with_dialog(), 2)), Some(2));
}

#[test]
fn a_node_with_a_focus_visible_style_paints_its_own_ring() {
    let mut styled = button("/a", 0.0);
    styled.focus_visible_style = true;
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, vec![styled, button("/b", 50.0)], 1);
    assert!(interaction.rings_itself(0) && !interaction.rings_itself(1));
    assert_eq!(interaction.styled_focus(0).as_deref(), Some("/a"));
    assert_eq!(interaction.styled_focus(1), None);
}

#[test]
fn a_control_that_hears_focus_events_is_tracked_like_a_styled_one_but_rings_on_the_platform() {
    let mut hears = button("/a", 0.0);
    hears.on_focus = [Some(7), None];
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, vec![hears, button("/b", 50.0)], 1);
    assert_eq!(interaction.styled_focus(0).as_deref(), Some("/a"));
    assert!(!interaction.rings_itself(0));
    assert_eq!(interaction.styled_focus(1), None);
}

#[test]
fn a_dragged_slider_stays_pressed_until_release() {
    let mut volume = super::policy_tests::slider_node();
    volume.pressed_style = true;
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, vec![volume], 1);
    let mut at = |phase, x| {
        interaction
            .pointer(
                Pointer {
                    phase,
                    x,
                    y: 44.0,
                    slop: 8.0,
                    velocity: [0.0; 2],
                    min_fling: 50.0,
                    ..Default::default()
                },
                PageTicket::new(1),
            )
            .1
    };
    let down = at(PointerPhase::Down, 60.0);
    assert!(down.iter().any(|e| matches!(e, Effect::Press { .. })));
    let moved = at(PointerPhase::Move, 120.0);
    assert!(!moved.contains(&Effect::ClearPress), "{moved:?}");
    assert!(at(PointerPhase::Up, 120.0).contains(&Effect::ClearPress));
}

#[test]
fn tab_index_minus_one_takes_programmatic_focus_outside_tab_order() {
    // VIEW_FOCUS: tabIndex={-1} accepts focusRequest without entering the Tab order.
    let mut heading = super::policy_tests::node("/heading", "text", [0.0, 0.0, 200.0, 32.0]);
    heading.role = Some("heading".into());
    heading.heading_level = Some(2);
    heading.text = "Step 2".into();
    heading.tab_index = Some(-1);
    heading.focus_request = Some(1);
    let after = button("/next", 60.0);
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, vec![heading, after], 1);
    assert_eq!(interaction.keyboard_focus(), Some(0));
    assert_eq!(
        tab(&mut interaction),
        Some(1),
        "Tab advances to the next focusable"
    );
}

#[test]
fn arrows_on_a_select_left_with_no_options_do_nothing() {
    let mut select = node("/s", "select", [0.0, 0.0, 100.0, 40.0]);
    select.accessibility_label = Some("Size".into());
    select.select = Some(crate::scene::node::SelectSnapshot {
        options: Vec::new(),
        selected: None,
        on_select: Some(5),
    });
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, vec![select], 1);
    assert_eq!(tab(&mut interaction), Some(0));
    for key in [Key::Down, Key::Up] {
        let (handled, effects) = interaction.key(key, false, false, PageTicket::new(1));
        assert!(handled && effects.is_empty());
    }
    assert!(interaction.take_dispatch().is_empty());
}

#[test]
fn a_focus_request_inside_an_opening_dialog_wins_over_its_first_control() {
    let panel = || {
        let mut node = dialog("/d");
        node.panel = true;
        node.modal = false;
        node
    };
    let open = |request: Option<u64>| {
        let mut slider = button("/d/slider", 270.0);
        slider.focus_request = request;
        vec![
            button("/open", 0.0),
            panel(),
            button("/d/heading-action", 220.0),
            slider,
        ]
    };
    // Asked for in the commit that opens it, as a trigger's own handler would.
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, vec![button("/open", 0.0)], 1);
    tap(&mut interaction, 10.0);
    present(&mut interaction, open(Some(1)), 2);
    assert_eq!(interaction.keyboard_focus(), Some(3), "same commit");
    present(&mut interaction, vec![button("/open", 0.0)], 3);
    assert_eq!(
        interaction.keyboard_focus(),
        Some(0),
        "closing returns focus to the opener"
    );
    // Asked for once it is open, as onOpenChange would.
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, vec![button("/open", 0.0)], 1);
    tap(&mut interaction, 10.0);
    present(&mut interaction, open(None), 2);
    assert_eq!(interaction.keyboard_focus(), Some(2));
    present(&mut interaction, open(Some(1)), 3);
    assert_eq!(interaction.keyboard_focus(), Some(3), "next commit");
}

#[test]
fn a_held_key_repeats_only_a_repeat_buttons_press() {
    let mut plus = button("/plus", 50.0);
    plus.repeat = true;
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, vec![button("/once", 0.0), plus], 1);
    let held = |interaction: &mut ViewInteraction| {
        let (_, effects) = interaction.key(Key::Activate, false, true, PageTicket::new(1));
        effects.contains(&Effect::Dispatch)
    };
    assert_eq!(tab(&mut interaction), Some(0));
    assert!(
        !held(&mut interaction),
        "a plain button presses once per key"
    );
    assert_eq!(tab(&mut interaction), Some(1));
    assert!(
        held(&mut interaction),
        "a repeat button presses on each repeat"
    );
}

#[test]
fn a_focus_request_on_a_radio_group_lands_on_its_checked_radio() {
    let nodes = |request: Option<u64>| {
        let mut group = composite("r", "radiogroup", 0.0);
        group.focus_request = request;
        let mut nodes = vec![group];
        for i in 0..3 {
            let mut radio = item("r", i, "radio", 0.0);
            radio.states[6] = Some(i == 1);
            nodes.push(radio);
        }
        nodes
    };
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, nodes(None), 1);
    present(&mut interaction, nodes(Some(1)), 2);
    assert_eq!(interaction.keyboard_focus(), Some(2));
}

#[test]
fn a_focus_the_page_asks_for_as_a_dialog_closes_wins_over_the_return_to_its_invoker() {
    let popover = || {
        let mut node = dialog("/d");
        node.panel = true;
        node.modal = false;
        node
    };
    let page = |request: Option<u64>| {
        let mut composer = button("/composer", 100.0);
        composer.focus_request = request;
        vec![button("/open", 0.0), composer]
    };
    let open = || [page(None), vec![popover(), button("/d/item", 220.0)]].concat();
    // An item's handler closes the dialog and focuses the composer, in one commit.
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, page(None), 1);
    tap(&mut interaction, 10.0);
    present(&mut interaction, open(), 2);
    assert_eq!(
        interaction.keyboard_focus(),
        Some(3),
        "the dialog took focus"
    );
    tap(&mut interaction, 230.0);
    present(&mut interaction, page(Some(1)), 3);
    assert_eq!(interaction.keyboard_focus(), Some(1), "same commit");
    // The dialog is still on screen when the focus lands (an exit), and leaves later.
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, page(None), 1);
    tap(&mut interaction, 10.0);
    present(&mut interaction, open(), 2);
    let mut exiting = open();
    exiting[1].focus_request = Some(1);
    present(&mut interaction, exiting, 3);
    assert_eq!(interaction.keyboard_focus(), Some(1));
    present(&mut interaction, page(Some(1)), 4);
    assert_eq!(interaction.keyboard_focus(), Some(1), "after the close");
}

/// The same, with a plain modal dialog: what the close changed for dialogs alone.
#[test]
fn a_focus_the_page_asks_for_as_a_modal_dialog_closes_wins_over_the_return_to_its_invoker() {
    let page = |request: Option<u64>| {
        let mut composer = button("/composer", 100.0);
        composer.focus_request = request;
        vec![button("/open", 0.0), composer]
    };
    let open = || [page(None), vec![dialog("/d"), button("/d/item", 220.0)]].concat();
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, page(None), 1);
    tap(&mut interaction, 10.0);
    present(&mut interaction, open(), 2);
    assert_eq!(
        interaction.keyboard_focus(),
        Some(3),
        "the dialog took focus"
    );
    tap(&mut interaction, 230.0);
    present(&mut interaction, page(Some(1)), 3);
    assert_eq!(interaction.keyboard_focus(), Some(1), "same commit");
    let mut interaction = ViewInteraction::default();
    present(&mut interaction, page(None), 1);
    tap(&mut interaction, 10.0);
    present(&mut interaction, open(), 2);
    let mut exiting = open();
    exiting[1].focus_request = Some(1);
    present(&mut interaction, exiting, 3);
    assert_eq!(interaction.keyboard_focus(), Some(1));
    present(&mut interaction, page(Some(1)), 4);
    assert_eq!(interaction.keyboard_focus(), Some(1), "after the close");
}
