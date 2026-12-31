//! Input, scroll, reach, keyboard and accessibility policy against presented frames.
use super::frame::PresentedFrame;
use super::reach::ReachTracker;
use super::scroll::ScrollModel;
use super::slider::{self, SliderInput};
use super::view::*;
use crate::SliderSnapshot;
use crate::scene::node::{ClipSnapshot, InputSnapshot, NodeSnapshot, ScrollAxis, ScrollSnapshot};
use crate::semantics::ids::SemanticIds;
use crate::semantics::projection::{self, Action, Event, Projection, Role};
use crate::session::lifecycle::{CommitTicket, PageTicket};
use std::collections::HashMap;
use std::sync::Arc;

pub(crate) fn node(identity: &str, tag: &'static str, bounds: [f32; 4]) -> NodeSnapshot {
    NodeSnapshot {
        close_request: false,
        pointer_events_none: false,
        inert: false,
        modal: false,
        hint: None,
        close_after: None,
        drag_scrim: false,
        spotlight: None,
        keeps_focus: false,
        link: tag == "link",
        list_row: None,
        touch_target_none: false,
        panel: false,
        top_layer: false,
        unspoken: false,
        disabled: false,
        element_id: None,
        interest_for: None,
        interest_delay: [None; 2],
        aria_disabled: false,
        no_auto_focus: false,
        repeat: false,
        menu_trigger: false,
        read_only: false,
        on_pointer: [None; 2],
        on_drop: [None; 2],
        on_layout: None,
        intrinsic: None,
        truncated: false,
        on_pointer_event: None,
        middle_button: false,
        multi_pointer: false,
        pointer_hold: false,
        on_pinch_event: None,
        on_wheel_event: None,
        on_focus: [None; 2],
        key_map: None,
        on_held_space: None,
        active_descendant: None,
        content_box: [0.0, 0.0, bounds[2], bounds[3]],
        on_press: None,
        aria_actions: Vec::new(),
        described_by: Vec::new(),
        controls: Vec::new(),
        autocomplete: None,
        rtl: false,
        drag: None,
        reorder: None,
        reorder_handle: false,
        reorder_fixed: false,
        fixed: false,
        cursor: Default::default(),
        cursor_active: None,
        sticky: None,
        sticky_insets: [None; 4],
        tab_index: None,
        focus_request: None,
        identity: identity.into(),
        tag,
        test_id: String::new(),
        source: None,
        canvas: None,
        text: String::new(),
        content: None,
        bounds,
        visible_bounds: bounds,
        opacity: 1.0,
        hit_rects: Vec::new(),
        selectable: None,
        text_selection: None,
        selection_range: None,
        role: None,
        heading_level: None,
        aria_level: None,
        aria_current: None,
        aria_sort: None,
        live_region: None,
        states: [None; 7],
        progress: None,
        select: None,
        clips: Vec::new(),
        scroll: None,
        on_click: None,
        checked: None,
        mixed: false,
        on_context_menu: None,
        on_page: None,
        webview: None,
        range: None,
        scroll_parent: None,
        accessibility_label: None,
        accessibility_hidden: None,
        button_content: None,
        radii: None,
        radius: 0.0,
        resolved_style: None,
        content_clip: None,
        control_bounds: None,
        input: None,
        clips_children: false,
        pressed_style: false,
        hover_style: false,
        focus_style: false,
        focus_visible_style: false,
        order: 0,
        local_frame: None,
        data: None,
    }
}

pub(crate) fn region(id: &str, parent: Option<&str>, offset: f32, max: f32) -> ScrollSnapshot {
    ScrollSnapshot {
        rtl: false,
        contain: false,
        content_insets: [0.0; 4],
        content_size: [0.0; 2],
        axis: ScrollAxis::Vertical,
        on_scroll_edge: None,
        id: id.into(),
        parent: parent.map(str::to_owned),
        offset,
        max_offset: max,
        extent: max,
        snap: Vec::new(),
        snap_stop: false,
        snap_index: None,
        on_snap: None,
        on_visible: None,
        glide: None,
        placement: None,
        row_gap: 0.0,
    }
}

fn frame(nodes: Vec<NodeSnapshot>) -> PresentedFrame {
    PresentedFrame::new(CommitTicket::new(1), 1.0, nodes)
}

fn scrolls(inner_offset: f32, inner_max: f32) -> PresentedFrame {
    let mut outer = node("o", "scroll", [0.0, 0.0, 100.0, 100.0]);
    outer.scroll = Some(region("outer", None, 0.0, 200.0));
    let mut inner = node("i", "scroll", [0.0, 0.0, 100.0, 100.0]);
    inner.scroll = Some(region("inner", Some("outer"), inner_offset, inner_max));
    frame(vec![outer, inner])
}

#[test]
fn contained_overscroll_never_reaches_ancestors() {
    let mut scroll = ScrollModel::default();
    let mut frame = scrolls(0.0, 50.0);
    std::sync::Arc::make_mut(&mut frame.nodes)[1]
        .scroll
        .as_mut()
        .unwrap()
        .contain = true;
    scroll.accept(&frame, 0, &HashMap::new());
    assert!(scroll.scroll_by("inner", 75.0));
    assert_eq!(
        (scroll.offset("inner"), scroll.offset("outer")),
        (50.0, 0.0)
    );
    assert!(!scroll.can_scroll(Some("inner"), 1, ScrollAxis::Vertical));
    let mut flat = scrolls(0.0, 0.0);
    std::sync::Arc::make_mut(&mut flat.nodes)[1]
        .scroll
        .as_mut()
        .unwrap()
        .contain = true;
    scroll.accept(&flat, scroll.revision(), &scroll.snapshot());
    assert_eq!(
        scroll.target_for_axis(Some("inner"), ScrollAxis::Vertical),
        None
    );
}

#[test]
fn nested_scrolling_transfers_only_remaining_distance_on_one_axis() {
    let mut scroll = ScrollModel::default();
    scroll.accept(&scrolls(0.0, 50.0), 0, &HashMap::new());
    assert!(scroll.scroll_by("inner", 75.0));
    assert_eq!(
        (scroll.offset("inner"), scroll.offset("outer")),
        (50.0, 25.0)
    );
    assert!(scroll.scroll_by("inner", -100.0));
    assert_eq!((scroll.offset("inner"), scroll.offset("outer")), (0.0, 0.0));
    assert!(!scroll.scroll_by("inner", -1.0));
    assert!(!scroll.scroll_by("inner", f32::NAN));
    let mut horizontal = scrolls(0.0, 50.0);
    std::sync::Arc::make_mut(&mut horizontal.nodes)[1]
        .scroll
        .as_mut()
        .unwrap()
        .axis = ScrollAxis::Horizontal;
    scroll.accept(&horizontal, scroll.revision(), &scroll.snapshot());
    assert_eq!(
        scroll
            .target_for_axis(Some("inner"), ScrollAxis::Horizontal)
            .as_deref(),
        Some("inner")
    );
    assert_eq!(
        scroll
            .target_for_axis(Some("inner"), ScrollAxis::Vertical)
            .as_deref(),
        Some("outer")
    );
    assert!(scroll.scroll_by("inner", 75.0));
    assert_eq!(
        (scroll.offset("inner"), scroll.offset("outer")),
        (50.0, 0.0)
    );
    assert!(scroll.can_scroll(Some("inner"), 1, ScrollAxis::Vertical));
    assert!(!scroll.can_scroll(Some("missing"), -1, ScrollAxis::Vertical));
}

#[test]
fn late_frames_keep_newer_finger_movement_and_prune_removed_regions() {
    let mut scroll = ScrollModel::default();
    scroll.accept(&scrolls(0.0, 200.0), 0, &HashMap::new());
    scroll.scroll_by("inner", 25.0);
    let (revision, requested) = (scroll.revision(), scroll.snapshot());
    scroll.scroll_by("inner", 30.0);
    // Measurement moved the origin by 50 while 30 of finger movement was pending.
    scroll.accept(&scrolls(75.0, 200.0), revision, &requested);
    assert_eq!(scroll.offset("inner"), 105.0);
    scroll.accept(&scrolls(105.0, 40.0), revision, &requested);
    assert_eq!(scroll.offset("inner"), 40.0);
    scroll.accept(&frame(Vec::new()), scroll.revision(), &scroll.snapshot());
    assert!(scroll.snapshot().is_empty());
    assert!(!scroll.scroll_by("inner", 30.0));
}

#[test]
fn reveal_moves_every_ancestor_once_and_rejects_unreachable_targets_atomically() {
    let mut outer = node("o", "scroll", [0.0, 0.0, 100.0, 100.0]);
    outer.scroll = Some(region("outer", None, 0.0, 200.0));
    let mut inner = node("i", "scroll", [0.0, 120.0, 100.0, 60.0]);
    inner.visible_bounds = [0.0, 120.0, 100.0, 0.0];
    inner.scroll = Some(region("inner", Some("outer"), 0.0, 200.0));
    let presented = frame(vec![outer, inner]);
    let mut scroll = ScrollModel::default();
    scroll.accept(&presented, 0, &HashMap::new());
    let mut target = node("t", "button", [0.0, 320.0, 100.0, 40.0]);
    target.scroll_parent = Some("inner".into());
    assert!(scroll.reveal(&presented, &target));
    assert_eq!(
        (scroll.offset("inner"), scroll.offset("outer")),
        (180.0, 80.0)
    );
    let revision = scroll.revision();
    assert!(
        !scroll.reveal(&presented, &target),
        "pending offsets are not applied twice"
    );
    assert_eq!(revision, scroll.revision());
    let mut missing = target.clone();
    missing.scroll_parent = Some("missing".into());
    assert!(!scroll.can_reveal(&presented, &missing));
}

#[test]
fn a_reveal_stops_clear_of_the_scroll_padding_a_page_keeps_under_its_bars() {
    let mut page = node("p", "scroll", [0.0, 0.0, 100.0, 300.0]);
    let mut snapshot = region("page", None, 0.0, 400.0);
    snapshot.content_insets = [0.0, 0.0, 80.0, 0.0];
    page.scroll = Some(snapshot);
    let presented = frame(vec![page]);
    let mut scroll = ScrollModel::default();
    scroll.accept(&presented, 0, &HashMap::new());
    let mut target = node("t", "button", [0.0, 300.0, 100.0, 40.0]);
    target.scroll_parent = Some("page".into());
    assert!(scroll.reveal(&presented, &target));
    assert_eq!(
        scroll.offset("page"),
        120.0,
        "its bottom lands at the bars' top, 220"
    );
}

#[test]
fn scroll_edge_reports_each_change_of_being_at_an_edge() {
    let feed = |offset, max| {
        let mut feed = node("feed", "scroll", [0.0, 0.0, 100.0, 100.0]);
        let mut snapshot = region("feed", None, offset, max);
        snapshot.on_scroll_edge = Some(7);
        feed.scroll = Some(snapshot);
        feed
    };
    // `read`: the reader scrolled it since the last frame.
    let told = |reach: &mut ReachTracker, offset, max, read: bool| {
        reach
            .presented(&frame(vec![feed(offset, max)]), |_| read)
            .edges
            .into_iter()
            .map(|edge| {
                assert_eq!((edge.handle, edge.identity.as_str()), (7, "feed"));
                edge.payload
            })
            .collect::<Vec<_>>()
    };
    let mut reach = ReachTracker::default();
    assert_eq!(
        told(&mut reach, 0.0, 0.0, false),
        [
            r#"{"edge":"start","at":true,"reason":"layout"}"#,
            r#"{"edge":"end","at":true,"reason":"layout"}"#
        ],
        "content that fits is at both edges"
    );
    assert!(
        told(&mut reach, 0.0, 0.0, false).is_empty(),
        "once per change"
    );
    assert_eq!(
        told(&mut reach, 0.0, 200.0, false),
        [
            r#"{"edge":"start","at":true,"reason":"layout"}"#,
            r#"{"edge":"end","at":false,"reason":"layout"}"#
        ],
        "growing past the viewport leaves the end; the start it is still at reports again"
    );
    assert_eq!(
        told(&mut reach, 200.0, 200.0, true),
        [
            r#"{"edge":"start","at":false,"reason":"scroll"}"#,
            r#"{"edge":"end","at":true,"reason":"scroll"}"#
        ],
        "the reader scrolled to the end"
    );
    assert!(
        told(&mut reach, 199.995, 200.0, true).is_empty(),
        "within the tolerance"
    );
    assert_eq!(
        told(&mut reach, 200.0, 0.0, false),
        [
            r#"{"edge":"start","at":true,"reason":"layout"}"#,
            r#"{"edge":"end","at":true,"reason":"layout"}"#
        ],
        "content that shrank to fit, before any scroll clamps the offset, is at both edges"
    );
    assert_eq!(
        told(&mut reach, 0.0, 300.0, false),
        [
            r#"{"edge":"start","at":true,"reason":"layout"}"#,
            r#"{"edge":"end","at":false,"reason":"layout"}"#
        ],
        "content that grew with no scroll leaves the end"
    );
    assert_eq!(
        told(&mut reach, 150.0, 300.0, false),
        [r#"{"edge":"start","at":false,"reason":"layout"}"#],
        "the page scrolled it off its start"
    );
    assert!(
        told(&mut reach, 150.0, 400.0, false).is_empty(),
        "growth in mid-scroll reports nothing"
    );
    let mut reach = ReachTracker::default();
    assert_eq!(
        told(&mut reach, 0.0, 200.0, false),
        [
            r#"{"edge":"start","at":true,"reason":"layout"}"#,
            r#"{"edge":"end","at":false,"reason":"layout"}"#
        ],
        "a new scroll reports both edges it starts at: a remounted body corrects a stale end"
    );
}

/// A scroll `feed` at `offset` of `max`, with a scroll edge handle.
fn feed(offset: f32, max: f32) -> NodeSnapshot {
    let mut feed = node("feed", "scroll", [0.0, 0.0, 100.0, 100.0]);
    let mut snapshot = region("feed", None, offset, max);
    snapshot.on_scroll_edge = Some(7);
    feed.scroll = Some(snapshot);
    feed
}

/// The edge payloads a presentation delivered.
fn edges(presented: Presented) -> Vec<String> {
    let Some(Dispatch::Reach { edges, .. }) = presented.reach else {
        return Vec::new();
    };
    edges.into_iter().map(|edge| edge.payload).collect()
}

/// `nodes` with the feed at the interaction's own offset.
fn shown(interaction: &ViewInteraction, mut nodes: Vec<NodeSnapshot>) -> Vec<NodeSnapshot> {
    nodes[0].scroll.as_mut().unwrap().offset = interaction.scroll().offset("feed");
    nodes
}

const START_LEFT_BY_PAGE: &str = r#"{"edge":"start","at":false,"reason":"layout"}"#;
const END_BY_PAGE: &str = r#"{"edge":"end","at":true,"reason":"layout"}"#;
const START_BY_READER: &str = r#"{"edge":"start","at":true,"reason":"scroll"}"#;
const START_LEFT_BY_READER: &str = r#"{"edge":"start","at":false,"reason":"scroll"}"#;
const END_BY_READER: &str = r#"{"edge":"end","at":true,"reason":"scroll"}"#;

/// Only the reader's scrolling reports `reason: "scroll"`: a frame that shows their drag does,
/// one that moved the region itself does not, and a frame requested before the drag reports what
/// it shows (content grown past the end) as layout, leaving the drag to the frame that shows it.
#[test]
fn an_edge_the_reader_scrolled_to_is_a_scroll_and_one_the_page_moved_to_is_not() {
    let mut interaction = ViewInteraction::default();
    presented(&mut interaction, vec![feed(0.0, 200.0)], 1);
    assert_eq!(
        edges(presented(&mut interaction, vec![feed(200.0, 200.0)], 2)),
        [START_LEFT_BY_PAGE, END_BY_PAGE],
        "the page scrolled it to its end: an anchor, `scrollToIndex`"
    );
    // The reader drags it back to its start; a frame requested before the drag shows it where
    // it was, with content grown past the end.
    assert!(interaction.scroll_by("feed", -400.0));
    let stale = interaction.presented(
        Arc::new(PresentedFrame::new(
            CommitTicket::new(3),
            2.0,
            vec![feed(200.0, 300.0)],
        )),
        interaction.scroll().revision() - 1,
        &HashMap::from([("feed".to_owned(), 200.0)]),
        PageTicket::new(1),
    );
    assert_eq!(
        edges(stale),
        [r#"{"edge":"end","at":false,"reason":"layout"}"#]
    );
    assert_eq!(
        edges(presented(&mut interaction, vec![feed(0.0, 300.0)], 4)),
        [START_BY_READER],
        "the drag's own frame"
    );
    assert_eq!(
        edges(presented(&mut interaction, vec![feed(300.0, 300.0)], 5)),
        [START_LEFT_BY_PAGE, END_BY_PAGE],
        "shown, the drag is spent: the page's next move is its own"
    );
}

/// Every way the reader moves a scroll without dragging it reports `scroll`: a fling step,
/// automation, and a scroll given back to the first finger when a pinch takes over.
#[test]
fn a_fling_automation_and_a_scroll_a_pinch_undid_are_the_readers() {
    let mut interaction = ViewInteraction::default();
    let page = PageTicket::new(1);
    presented(&mut interaction, vec![feed(0.0, 200.0)], 1);
    // A fling step, in screen pixels at scale 2.
    assert!(interaction.scroll_by("feed", 400.0));
    let nodes = shown(&interaction, vec![feed(0.0, 200.0)]);
    assert_eq!(
        edges(presented(&mut interaction, nodes, 2)),
        [START_LEFT_BY_READER, END_BY_READER]
    );
    // Automation scrolls the list, as a test acting for the reader.
    assert!(interaction.scroll_list_to("feed", 0.0));
    let nodes = shown(&interaction, vec![feed(0.0, 200.0)]);
    assert_eq!(
        edges(presented(&mut interaction, nodes, 3)),
        [
            START_BY_READER,
            r#"{"edge":"end","at":false,"reason":"scroll"}"#
        ]
    );
    // A finger drags it, then a second finger lands on the zoomable content inside: the scroll
    // goes back to where the first finger found it.
    let mut zoom = node("zoom", "view", [0.0, 0.0, 100.0, 100.0]);
    zoom.scroll_parent = Some("feed".into());
    zoom.on_pinch_event = Some(5);
    let with_zoom =
        |interaction: &ViewInteraction| shown(interaction, vec![feed(0.0, 200.0), zoom.clone()]);
    let nodes = with_zoom(&interaction);
    presented(&mut interaction, nodes, 4);
    let at = |phase, id, x: f32, y: f32, ms| Pointer {
        id,
        time: Some(std::time::Duration::from_millis(ms)),
        ..press(phase, x, y)
    };
    interaction.pointer(at(PointerPhase::Down, 0, 100.0, 150.0, 0), page);
    interaction.pointer(at(PointerPhase::Move, 0, 100.0, 70.0, 20), page);
    let dragged = interaction.scroll().offset("feed");
    assert!(dragged > 0.0, "the finger scrolled it");
    assert_eq!(
        {
            let nodes = with_zoom(&interaction);
            edges(presented(&mut interaction, nodes, 5))
        },
        [START_LEFT_BY_READER]
    );
    interaction.pointer(at(PointerPhase::Down, 1, 120.0, 120.0, 60), page);
    assert_eq!(
        interaction.scroll().offset("feed"),
        0.0,
        "the pinch undid it"
    );
    assert_eq!(
        {
            let nodes = with_zoom(&interaction);
            edges(presented(&mut interaction, nodes, 6))
        },
        [START_BY_READER]
    );
}

/// A focus the reader moved by key reveals its target with the reader's scroll; a reveal the
/// page asked for (`reveal(id)`) is the page's.
#[test]
fn a_key_focus_reveal_is_the_readers_and_a_page_reveal_is_not() {
    let mut first = node("first", "button", [0.0, 0.0, 100.0, 40.0]);
    first.on_click = Some(1);
    first.scroll_parent = Some("feed".into());
    let mut far = node("far", "button", [0.0, 250.0, 100.0, 40.0]);
    far.visible_bounds = [0.0, 250.0, 100.0, 0.0];
    far.on_click = Some(2);
    far.element_id = Some("far".into());
    far.scroll_parent = Some("feed".into());
    let nodes = vec![feed(0.0, 300.0), first, far];
    let page = PageTicket::new(1);

    let mut interaction = ViewInteraction::default();
    presented(&mut interaction, nodes.clone(), 1);
    interaction.reveal_element("far");
    let moved = shown(&interaction, nodes.clone());
    assert_eq!(
        edges(presented(&mut interaction, moved, 2)),
        [START_LEFT_BY_PAGE]
    );

    let mut interaction = ViewInteraction::default();
    presented(&mut interaction, nodes.clone(), 1);
    interaction.key(Key::Tab, false, false, page);
    interaction.key(Key::Tab, false, false, page);
    assert!(interaction.scroll().offset("feed") > 0.0, "Tab revealed it");
    let moved = shown(&interaction, nodes);
    assert_eq!(
        edges(presented(&mut interaction, moved, 2)),
        [START_LEFT_BY_READER]
    );
}

/// A focus a closing dialog hands back reveals with the page's scroll, even when the last
/// input was a key.
#[test]
fn a_focus_a_closing_dialog_returns_reveals_with_the_pages_scroll() {
    // The feed at `offset` of 190: a button at its top, a marker, a button at its end, each
    // clipped to the 100pt view.
    let page = |offset: f32| {
        let child = |identity: &str, tag: &'static str, y: f32| {
            let mut child = node(identity, tag, [0.0, y - offset, 100.0, 40.0]);
            let top = (y - offset).clamp(0.0, 100.0);
            let bottom = (y - offset + 40.0).clamp(0.0, 100.0);
            child.visible_bounds = [0.0, top, 100.0, bottom - top];
            child.element_id = Some(identity.into());
            child.scroll_parent = Some("feed".into());
            child
        };
        let mut first = child("first", "button", 0.0);
        first.on_click = Some(1);
        let mut far = child("far", "button", 250.0);
        far.on_click = Some(2);
        vec![
            feed(offset, 190.0),
            first,
            child("middle", "view", 170.0),
            far,
        ]
    };
    let with_dialog = |offset: f32| {
        let mut dialog = node("dlg", "view", [0.0, 0.0, 100.0, 100.0]);
        dialog.role = Some("dialog".into());
        dialog.modal = true;
        let mut ok = node("dlg/ok", "button", [0.0, 0.0, 100.0, 40.0]);
        ok.on_click = Some(3);
        [page(offset), vec![dialog, ok]].concat()
    };
    let key = PageTicket::new(1);
    let mut interaction = ViewInteraction::default();
    presented(&mut interaction, page(0.0), 1);
    interaction.key(Key::Tab, false, false, key);
    interaction.key(Key::Tab, false, false, key);
    assert_eq!(
        interaction.scroll().offset("feed"),
        190.0,
        "Tab revealed the far button"
    );
    presented(&mut interaction, page(190.0), 2);
    // The page scrolls up to its marker, leaving the focused button half shown; then a dialog
    // opens and closes over it.
    interaction.reveal_element("middle");
    assert_eq!(interaction.scroll().offset("feed"), 170.0);
    presented(&mut interaction, page(170.0), 3);
    presented(&mut interaction, with_dialog(170.0), 4);
    presented(&mut interaction, page(170.0), 5);
    assert_eq!(
        interaction.scroll().offset("feed"),
        190.0,
        "the returned focus is revealed"
    );
    assert_eq!(
        edges(presented(&mut interaction, page(190.0), 6)),
        [END_BY_PAGE]
    );
}

/// A snap settle carries on the reader's drag; one toward a point the View set is the page's.
#[test]
fn a_snap_settle_after_a_drag_is_the_readers_and_one_to_the_views_point_is_not() {
    let snapping = |offset: f32, index: Option<usize>| {
        let mut node = feed(offset, 200.0);
        let scroll = node.scroll.as_mut().unwrap();
        scroll.snap = vec![0.0, 100.0, 200.0];
        scroll.snap_index = index;
        node
    };
    let mut interaction = ViewInteraction::default();
    presented(&mut interaction, vec![snapping(0.0, None)], 1);
    // The reader drags it most of the way; the drag's frame shows it before the settle runs.
    assert!(interaction.scroll_by("feed", 360.0));
    let at = interaction.scroll().offset("feed");
    assert_eq!(
        edges(presented(&mut interaction, vec![snapping(at, None)], 2)),
        [START_LEFT_BY_READER]
    );
    let to = interaction.scroll().snap_target("feed").unwrap();
    assert_eq!(to, 200.0);
    interaction.set_scroll_offset("feed", to);
    assert_eq!(
        edges(presented(&mut interaction, vec![snapping(to, None)], 3)),
        [END_BY_READER],
        "the settle the drag left"
    );
    interaction.snap_settled("feed");
    // The View binds it to its first point: the settle there is the page's.
    presented(&mut interaction, vec![snapping(200.0, Some(0))], 4);
    let goal = interaction.scroll().snap_target("feed").unwrap();
    assert_eq!(goal, 0.0);
    interaction.set_scroll_offset("feed", goal);
    assert_eq!(
        edges(presented(&mut interaction, vec![snapping(0.0, Some(0))], 5)),
        [
            r#"{"edge":"start","at":true,"reason":"layout"}"#,
            r#"{"edge":"end","at":false,"reason":"layout"}"#
        ]
    );
}

#[test]
fn hit_testing_obeys_rounded_ancestor_clips_and_own_shape() {
    let mut clipped = node("c", "button", [0.0, 0.0, 100.0, 200.0]);
    clipped.visible_bounds = [0.0, 0.0, 100.0, 100.0];
    clipped.clips = vec![ClipSnapshot {
        bounds: [0.0, 0.0, 100.0, 100.0],
        radius: 30.0,
        radii: None,
        transform: None,
    }];
    clipped.on_click = Some(4);
    let presented = frame(vec![clipped.clone()]);
    assert_eq!(
        presented.hit([1.0, 1.0]),
        None,
        "rounded corner masks the child"
    );
    assert_eq!(presented.hit([50.0, 1.0]), Some(0));
    assert_eq!(presented.hit([50.0, 150.0]), None, "clipped away");
    let mut capsule = node("s", "scroll", [10.0, 20.0, 100.0, 40.0]);
    capsule.radius = 1000.0;
    capsule.scroll = Some(region("s", None, 0.0, 10.0));
    let presented = frame(vec![capsule]);
    assert_eq!(
        presented.scroll_hit([11.0, 21.0]),
        None,
        "scroll hits use the own radius"
    );
    assert_eq!(presented.scroll_hit([60.0, 21.0]).as_deref(), Some("s"));
}

#[test]
fn rebinding_survives_only_callback_changes() {
    let mut before = node("stop", "button", [0.0, 0.0, 80.0, 40.0]);
    before.text = "Stop".into();
    before.on_click = Some(11);
    let mut after = before.clone();
    after.on_click = Some(29);
    let presented = frame(vec![node("tick", "text", [0.0; 4]), after.clone()]);
    assert_eq!(presented.rebind(&before), Some(1));
    for change in [
        |n: &mut NodeSnapshot| n.text = "Go".into(),
        |n: &mut NodeSnapshot| n.bounds[0] = 1.0,
        |n: &mut NodeSnapshot| n.on_click = None,
        |n: &mut NodeSnapshot| n.button_content = Some("x".into()),
    ] {
        let mut changed = after.clone();
        change(&mut changed);
        assert_eq!(frame(vec![changed]).rebind(&before), None);
    }
}

pub(super) fn slider_node() -> NodeSnapshot {
    let mut volume = node("volume", "slider", [10.0, 20.0, 200.0, 48.0]);
    volume.accessibility_label = Some("Volume".into());
    volume.range = Some(SliderSnapshot {
        min: 0.0,
        max: 10.0,
        step: 3.0,
        value: 3.0,
        inset: [24.0; 2],
        vertical: false,
        secondary: None,
        text: None,
        enabled: true,
        on_change: Some(7),
        limit: [0.0, 10.0],
        pair: None,
    });
    volume
}

#[test]
fn slider_values_snap_and_reach_both_endpoints() {
    let volume = slider_node();
    let range = volume.range.clone().unwrap();
    assert_eq!(slider::value_at(&volume, [0.0, 0.0]), Some(0.0));
    assert_eq!(slider::value_at(&volume, [300.0, 0.0]), Some(10.0));
    assert_eq!(slider::normalize(&range, 4.0), 3.0);
    assert_eq!(slider::normalize(&range, 9.6), 10.0);
    assert_eq!(slider::shift(&range, 10.0, -1), 9.0);
    assert_eq!(slider::shift(&range, 9.0, -1), 6.0);
    assert_eq!(slider::shift(&range, 9.0, 1), 10.0);
    let mut bordered = volume.clone();
    bordered.control_bounds = Some([30.0, 25.0, 120.0, 38.0]);
    assert_eq!(slider::value_at(&bordered, [54.0, 0.0]), Some(0.0));
    assert_eq!(slider::value_at(&bordered, [126.0, 0.0]), Some(10.0));
    // Turned up, with 30 more padding at the bottom than at the top: its start is the bottom end.
    let mut up = volume.clone();
    up.control_bounds = Some([10.0, 20.0, 48.0, 200.0]);
    let range = up.range.as_mut().unwrap();
    range.vertical = true;
    range.inset = [24.0 + 30.0, 24.0];
    assert_eq!(slider::value_at(&up, [0.0, 220.0 - 54.0]), Some(0.0));
    assert_eq!(slider::value_at(&up, [0.0, 20.0 + 24.0]), Some(10.0));
    assert!(slider::takes(&up, [0.0, 100.0]));
}

#[test]
fn slider_proposals_coalesce_and_drags_yield_to_vertical_motion() {
    let volume = slider_node();
    let mut input = SliderInput::default();
    let page = PageTicket::new(4);
    assert!(input.propose(&volume, 6.0, page));
    let flight = input.begin_flight().unwrap();
    assert_eq!(input.value(&volume), Some(6.0));
    assert!(input.propose(&volume, 10.0, page));
    assert_eq!(input.value(&volume), Some(10.0));
    assert!(!input.propose(&volume, f64::NAN, page));
    input.cancel();
    assert!(!input.is_current(&flight));
    assert_eq!(input.value(&volume), Some(3.0));
    assert!(input.begin(Some(&volume), [50.0, 40.0]));
    assert!(!input.moved([52.0, 41.0], 8.0));
    assert!(input.moved([80.0, 43.0], 8.0));
    let mut resized = volume.clone();
    resized.bounds[2] = 300.0;
    input.presented(&[resized], false);
    assert!(!input.has_gesture(), "changed geometry cancels the drag");
    input.begin(Some(&volume), [50.0, 40.0]);
    assert!(!input.moved([52.0, 70.0], 8.0));
    assert!(!input.has_gesture());
}

#[test]
fn projection_exposes_roles_ranges_masked_text_and_only_enabled_actions() {
    let volume = slider_node();
    let mut editor = node("editor", "textarea", [0.0, 50.0, 100.0, 40.0]);
    editor.accessibility_label = Some("Account password".into());
    editor.input = Some(InputSnapshot {
        display: None,
        attributes: Default::default(),
        value: String::new(),
        placeholder: "Secret".into(),
        secure: true,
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
        edit: Some(crate::text::input::Snapshot {
            text: "a😀b".into(),
            selection: [1, 3],
            composition: None,
            focused: true,
            can_undo: false,
            can_redo: false,
            can_copy: None,
            can_cut: None,
            line_end: false,
        }),
        edit_token: Some(7),
        geometry: None,
        scroll_offset: [0.0; 2],
        scrolled: false,
        ime: Default::default(),
        raise_keyboard: false,
        show_picker: false,
    });
    let presented = frame(vec![volume.clone(), editor.clone()]);
    let mut ids = SemanticIds::default();
    ids.update(presented.nodes.iter().map(|n| n.identity.as_ref()));
    let semantics = Projection {
        frame: &presented,
        ids: &ids,
        keyboard_focus: None,
        inert: false,
        drags: None,
        obscured: [0.0; 4],
        touch_target: 0.0,
    };
    let seek = semantics.node(ids.id(0).unwrap()).unwrap();
    assert_eq!(
        (seek.role, seek.name.as_str(), seek.clickable),
        (Role::Slider, "Volume", false)
    );
    assert!(
        seek.actions.contains(&Action::SetProgress)
            && seek.actions.contains(&Action::ScrollForward)
    );
    let field = semantics.node(ids.id(1).unwrap()).unwrap();
    let text = field.text_field.as_ref().unwrap();
    assert_eq!(
        (text.text.as_str(), text.selection, text.multiline),
        ("••••", Some([1, 3]), true)
    );
    assert_eq!(field.name, "Account password");
    assert!(field.focused && field.actions.contains(&Action::SetText));
    assert_eq!(semantics.input_focus(), ids.id(1));
    let mut disabled = volume;
    disabled.disabled = true;
    disabled.range.as_mut().unwrap().enabled = false;
    let presented = frame(vec![disabled]);
    let semantics = Projection {
        frame: &presented,
        ids: &ids,
        keyboard_focus: None,
        inert: false,
        drags: None,
        obscured: [0.0; 4],
        touch_target: 0.0,
    };
    let inert = semantics.node(ids.id(0).unwrap()).unwrap();
    assert!(!inert.enabled && !inert.actions.contains(&Action::SetProgress));
    let mut changed = editor.clone();
    changed.input.as_mut().unwrap().edit.as_mut().unwrap().text = "secret".into();
    changed
        .input
        .as_mut()
        .unwrap()
        .edit
        .as_mut()
        .unwrap()
        .selection = [6, 6];
    let before = frame(vec![node("x", "text", [0.0; 4]), editor]);
    let mut ids = SemanticIds::default();
    let after = frame(vec![node("x", "text", [0.0; 4]), changed]);
    ids.update(after.nodes.iter().map(|n| n.identity.as_ref()));
    let events = projection::changes(Some(&before), &after, &ids);
    assert!(
        matches!(&events[0], Event::TextChanged { before, after, secure: true, .. } if before == "••••" && after == "••••••")
    );
    assert!(matches!(events[1], Event::SelectionChanged { end: 6, .. }));
    assert!(events.contains(&Event::ContentChanged));
    assert_eq!(projection::changes(Some(&after), &after, &ids), Vec::new());
}

fn press(phase: PointerPhase, x: f32, y: f32) -> Pointer {
    Pointer {
        phase,
        x,
        y,
        slop: 8.0,
        velocity: [0.0; 2],
        min_fling: 50.0,
        ..Default::default()
    }
}

fn presented(
    interaction: &mut ViewInteraction,
    nodes: Vec<NodeSnapshot>,
    commit: u64,
) -> Presented {
    let page = PageTicket::new(1);
    let revision = interaction.scroll().revision();
    let offsets = interaction.scroll().snapshot();
    interaction.presented(
        Arc::new(PresentedFrame::new(CommitTicket::new(commit), 2.0, nodes)),
        revision,
        &offsets,
        page,
    )
}

#[test]
fn taps_dispatch_against_the_frame_they_started_on() {
    let mut button = node("go", "button", [0.0, 0.0, 50.0, 50.0]);
    button.on_click = Some(9);
    let mut interaction = ViewInteraction::default();
    let page = PageTicket::new(1);
    presented(&mut interaction, vec![button.clone()], 1);
    let (consumed, effects) = interaction.pointer(press(PointerPhase::Down, 20.0, 20.0), page);
    assert!(
        consumed
            && effects.contains(&Effect::Press {
                node: 0,
                identity: "go".into(),
                styled: false
            })
    );
    let (_, effects) = interaction.pointer(press(PointerPhase::Up, 22.0, 22.0), page);
    assert!(effects.contains(&Effect::Dispatch));
    assert_eq!(
        interaction.take_dispatch(),
        [Dispatch::Click {
            commit: CommitTicket::new(1),
            handle: 9,
            point: Some([11.0, 11.0]),
            click: ClickInfo::pointer(PointerKind::Touch, Modifiers::default(), 1),
        }]
    );
    // A press that outlives a frame with only a new handle still dispatches the new handle.
    interaction.pointer(press(PointerPhase::Down, 20.0, 20.0), page);
    button.on_click = Some(10);
    let rebound = presented(&mut interaction, vec![button.clone()], 2);
    assert!(rebound.effects.contains(&Effect::Press {
        node: 0,
        identity: "go".into(),
        styled: false
    }));
    interaction.pointer(press(PointerPhase::Up, 20.0, 20.0), page);
    assert_eq!(
        interaction.take_dispatch(),
        [Dispatch::Click {
            commit: CommitTicket::new(2),
            handle: 10,
            point: Some([10.0, 10.0]),
            // The same button again within the double-tap time: the second click in a row.
            click: ClickInfo::pointer(PointerKind::Touch, Modifiers::default(), 2),
        }]
    );
    // A press whose label changed underneath it (a toggle the previous tap flipped) stays on
    // that control and dispatches its current callback.
    interaction.pointer(press(PointerPhase::Down, 20.0, 20.0), page);
    button.text = "Changed".into();
    button.on_click = Some(11);
    presented(&mut interaction, vec![button.clone()], 3);
    interaction.pointer(press(PointerPhase::Up, 20.0, 20.0), page);
    assert_eq!(
        interaction.take_dispatch(),
        [Dispatch::Click {
            commit: CommitTicket::new(3),
            handle: 11,
            point: Some([10.0, 10.0]),
            click: ClickInfo::pointer(PointerKind::Touch, Modifiers::default(), 3),
        }]
    );
    // A press whose control went away is cancelled.
    interaction.pointer(press(PointerPhase::Down, 20.0, 20.0), page);
    button.identity = "other".into();
    presented(&mut interaction, vec![button], 4);
    interaction.pointer(press(PointerPhase::Up, 20.0, 20.0), page);
    assert!(interaction.take_dispatch().is_empty());
    let (consumed, _) = interaction.pointer(press(PointerPhase::Down, 500.0, 500.0), page);
    assert!(!consumed, "empty space is left to the host");
}

#[test]
fn drags_scroll_past_slop_and_release_into_a_fling() {
    let mut list = node("list", "scroll", [0.0, 0.0, 100.0, 100.0]);
    list.scroll = Some(region("list", None, 0.0, 300.0));
    let mut row = node("row", "button", [0.0, 0.0, 100.0, 40.0]);
    row.on_click = Some(3);
    row.scroll_parent = Some("list".into());
    let mut interaction = ViewInteraction::default();
    let page = PageTicket::new(1);
    presented(&mut interaction, vec![list, row], 1);
    let (_, effects) = interaction.pointer(press(PointerPhase::Down, 50.0, 150.0), page);
    assert!(effects.contains(&Effect::Claim { exclusive: true }));
    let (_, effects) = interaction.pointer(press(PointerPhase::Move, 50.0, 140.0), page);
    assert!(effects.contains(&Effect::Redraw) && effects.contains(&Effect::ClearPress));
    assert_eq!(
        interaction.scroll().offset("list"),
        1.0,
        "only distance past slop scrolls, in logical pixels"
    );
    let mut up = press(PointerPhase::Up, 50.0, 100.0);
    up.velocity = [0.0, -900.0];
    let (_, effects) = interaction.pointer(up, page);
    assert!(effects.contains(&Effect::Fling {
        region: "list".into(),
        horizontal: false,
        velocity: 900.0
    }));
    assert!(interaction.take_dispatch().is_empty());
}

#[test]
fn hover_finds_the_topmost_node_with_a_hover_delta() {
    let mut card = node("card", "view", [0.0, 0.0, 100.0, 100.0]);
    card.hover_style = true;
    let mut button = node("button", "button", [10.0, 10.0, 40.0, 20.0]);
    button.hover_style = true;
    button.order = 1;
    let plain = node("plain", "text", [60.0, 60.0, 20.0, 20.0]);
    let frame = frame(vec![card, button, plain]);
    assert_eq!(frame.hover_hit([20.0, 20.0]), Some(1));
    assert_eq!(
        frame.hover_hit([70.0, 70.0]),
        Some(0),
        "plain text has no delta"
    );
    assert_eq!(frame.hover_hit([200.0, 200.0]), None);
}

#[test]
fn a_wheel_gesture_stays_on_its_region_through_momentum() {
    use crate::interaction::view::{Wheel, WheelPhase};
    let mut list = node("list", "scroll", [0.0, 0.0, 100.0, 100.0]);
    list.scroll = Some(region("list", None, 0.0, 300.0));
    let mut interaction = ViewInteraction::default();
    presented(&mut interaction, vec![list], 1);
    let wheel = |phase, dy, precise| Wheel {
        x: 50.0,
        y: 50.0,
        dx: 0.0,
        dy,
        precise,
        phase,
        modifiers: Default::default(),
        touchpad_pinch: false,
    };
    // AppKit's deltas move content toward the end, so a negative delta advances the offset.
    let (moved, effects) = interaction.wheel(wheel(WheelPhase::Began, -10.0, true));
    assert!(moved && effects.contains(&Effect::Redraw));
    // Precise deltas are device pixels; the frame is at scale 2.
    assert_eq!(interaction.scroll().offset("list"), 5.0);
    interaction.wheel(wheel(WheelPhase::Ended, 0.0, true));
    // Momentum after the fingers lift follows the latched region even off it.
    let mut off = wheel(WheelPhase::Momentum, -20.0, true);
    off.x = 500.0;
    assert!(interaction.wheel(off).0);
    assert_eq!(interaction.scroll().offset("list"), 15.0);
    // A notch without a pixel distance scrolls three 16 px lines.
    assert!(
        interaction
            .wheel(wheel(WheelPhase::Discrete, -1.0, false))
            .0
    );
    assert_eq!(interaction.scroll().offset("list"), 63.0);
    // Nothing scrollable under a fresh gesture: nothing moves.
    let mut outside = wheel(WheelPhase::Began, -10.0, true);
    outside.y = 500.0;
    assert!(!interaction.wheel(outside).0);
}

#[test]
fn wheel_momentum_stops_at_the_end_of_a_nested_list() {
    use crate::interaction::view::{Wheel, WheelPhase};
    let mut page = node("page", "scroll", [0.0, 0.0, 200.0, 200.0]);
    page.scroll = Some(region("page", None, 0.0, 500.0));
    let mut list = node("list", "scroll", [0.0, 0.0, 100.0, 100.0]);
    list.scroll = Some(region("list", Some("page"), 0.0, 20.0));
    list.scroll_parent = Some("page".into());
    let mut interaction = ViewInteraction::default();
    presented(&mut interaction, vec![page, list], 1);
    let wheel = |phase, dy| Wheel {
        x: 50.0,
        y: 50.0,
        dx: 0.0,
        dy,
        precise: true,
        phase,
        modifiers: Default::default(),
        touchpad_pinch: false,
    };
    interaction.wheel(wheel(WheelPhase::Began, -10.0));
    interaction.wheel(wheel(WheelPhase::Ended, 0.0));
    assert!(interaction.wheel(wheel(WheelPhase::Momentum, -100.0)).0);
    assert_eq!(interaction.scroll().offset("list"), 20.0);
    assert!(!interaction.wheel(wheel(WheelPhase::Momentum, -100.0)).0);
    assert_eq!(interaction.scroll().offset("page"), 0.0);
    // The fingers' own scroll still chains once the list is spent.
    interaction.wheel(wheel(WheelPhase::Began, -10.0));
    assert_eq!(interaction.scroll().offset("page"), 5.0);
}

#[test]
fn a_wheel_pull_below_the_top_of_a_nested_list_can_still_scroll_up() {
    use crate::interaction::view::{Wheel, WheelPhase};
    let mut list = node("list", "scroll", [0.0, 0.0, 100.0, 100.0]);
    list.scroll = Some(region("list", None, 0.0, 300.0));
    let mut interaction = ViewInteraction::default();
    presented(&mut interaction, vec![list], 1);
    // No touch is down, so the point decides, not a gesture target.
    assert!(!interaction.can_scroll_vertically_at(100.0, 100.0, -1));
    assert!(interaction.can_scroll_vertically_at(100.0, 100.0, 1));
    interaction.wheel(Wheel {
        x: 100.0,
        y: 100.0,
        dx: 0.0,
        dy: -40.0,
        precise: true,
        phase: WheelPhase::Discrete,
        modifiers: Default::default(),
        touchpad_pinch: false,
    });
    assert!(interaction.can_scroll_vertically_at(100.0, 100.0, -1));
    assert!(!interaction.can_scroll_vertically_at(100.0, 500.0, -1));
}

#[test]
fn keyboard_tab_reveals_and_focuses_then_activates_on_enter() {
    let mut list = node("list", "scroll", [0.0, 0.0, 100.0, 100.0]);
    list.scroll = Some(region("list", None, 0.0, 300.0));
    let mut first = node("first", "button", [0.0, 0.0, 100.0, 40.0]);
    first.on_click = Some(1);
    first.scroll_parent = Some("list".into());
    let mut far = node("far", "button", [0.0, 250.0, 100.0, 40.0]);
    far.visible_bounds = [0.0, 250.0, 100.0, 0.0];
    far.on_click = Some(2);
    far.scroll_parent = Some("list".into());
    let nodes = vec![list, first, far];
    let mut interaction = ViewInteraction::default();
    let page = PageTicket::new(1);
    presented(&mut interaction, nodes.clone(), 1);
    let (consumed, effects) = interaction.key(Key::Tab, false, false, page);
    assert!(
        consumed
            && effects.contains(&Effect::FocusRing {
                node: 1,
                visible: true
            })
    );
    let (_, effects) = interaction.key(Key::Tab, false, false, page);
    assert!(
        effects.contains(&Effect::Redraw),
        "the offscreen target is revealed first"
    );
    let mut revealed = nodes.clone();
    revealed[0].scroll.as_mut().unwrap().offset = interaction.scroll().offset("list");
    revealed[2].visible_bounds = [0.0, 60.0, 100.0, 40.0];
    let after = presented(&mut interaction, revealed, 2);
    assert!(after.effects.contains(&Effect::FocusRing {
        node: 2,
        visible: true
    }));
    interaction.key(Key::Activate, false, false, page);
    assert_eq!(
        interaction.take_dispatch(),
        [Dispatch::Click {
            commit: CommitTicket::new(2),
            handle: 2,
            point: None,
            click: ClickInfo::keyboard(false),
        }]
    );
}

#[test]
fn accessibility_actions_route_through_the_same_policy() {
    let mut save = node("save", "button", [10.0, 20.0, 100.0, 40.0]);
    save.text = "Save".into();
    save.on_click = Some(7);
    let mut interaction = ViewInteraction::default();
    let page = PageTicket::new(1);
    presented(&mut interaction, vec![save], 1);
    let id = interaction.semantics().unwrap().roots()[0];
    assert!(
        interaction
            .accessibility(id, AccessibilityAction::Click, page)
            .0
    );
    assert_eq!(
        interaction.take_dispatch(),
        [Dispatch::Click {
            commit: CommitTicket::new(1),
            handle: 7,
            point: None,
            click: ClickInfo::assistive(),
        }]
    );
    let (focused, effects) = interaction.accessibility(id, AccessibilityAction::Focus, page);
    assert!(
        focused && effects.contains(&Effect::Accessibility(AccessibilityEffect::Focused { id }))
    );
    let hidden = presented(&mut interaction, Vec::new(), 2);
    assert!(
        hidden
            .effects
            .contains(&Effect::Accessibility(AccessibilityEffect::FocusCleared {
                id
            }))
    );
    interaction.set_inert(true);
    assert!(
        !interaction
            .accessibility(id, AccessibilityAction::Click, page)
            .0
    );
}

#[test]
fn long_press_on_selectable_text_selects_and_a_tap_clears() {
    let mut text = node("t", "text", [0.0, 0.0, 100.0, 20.0]);
    text.text = "hello".into();
    text.selectable = Some("text");
    let mut interaction = ViewInteraction::default();
    let page = PageTicket::new(1);
    presented(&mut interaction, vec![text.clone()], 1);
    let (consumed, effects) = interaction.pointer(press(PointerPhase::Down, 20.0, 20.0), page);
    assert!(consumed && effects.contains(&Effect::ArmLongPress));
    assert!(interaction.long_press().contains(&Effect::Dispatch));
    // Pointer coordinates are device pixels at scale 2.
    assert_eq!(
        interaction.take_dispatch(),
        [Dispatch::SelectText {
            commit: CommitTicket::new(1),
            identity: "t".into(),
            point: [10.0, 10.0],
        }]
    );
    interaction.pointer(press(PointerPhase::Up, 20.0, 20.0), page);
    assert!(interaction.take_dispatch().is_empty());
    text.text_selection = Some(crate::scene::node::InputGeometry {
        anchor: [0.0; 4],
        caret: [0.0; 4],
        content_bounds: [0.0, 0.0, 100.0, 20.0],
        selection: Vec::new(),
        composition: Vec::new(),
        line: [0, 1],
        end_clips: None,
    });
    presented(&mut interaction, vec![text], 2);
    interaction.pointer(press(PointerPhase::Down, 150.0, 150.0), page);
    interaction.pointer(press(PointerPhase::Up, 150.0, 150.0), page);
    assert_eq!(interaction.take_dispatch(), [Dispatch::ClearTextSelection]);
}

#[test]
fn rtl_horizontal_drags_advance_the_offset_the_other_way() {
    let mut scroll = ScrollModel::default();
    let mut frame = scrolls(0.0, 50.0);
    for node in std::sync::Arc::make_mut(&mut frame.nodes) {
        let region = node.scroll.as_mut().unwrap();
        region.axis = ScrollAxis::Horizontal;
        region.rtl = node.identity == "i";
    }
    scroll.accept(&frame, 0, &HashMap::new());
    // A drag that moves content right reveals more of an RTL region.
    assert!(scroll.drag_by("inner", -20.0));
    assert_eq!(scroll.offset("inner"), 20.0);
    // Semantic scrolling (accessibility) still counts toward the inline end.
    assert!(scroll.scroll_by("inner", 10.0));
    assert_eq!(scroll.offset("inner"), 30.0);
    // Leftover visual distance reaches an LTR ancestor in its own sense.
    assert!(scroll.drag_by("inner", -80.0));
    assert_eq!(
        (scroll.offset("inner"), scroll.offset("outer")),
        (50.0, 0.0)
    );
    assert!(scroll.drag_by("inner", 70.0));
    assert_eq!(
        (scroll.offset("inner"), scroll.offset("outer")),
        (0.0, 20.0)
    );
}

/// Rows with a context menu, each holding a button; `above` rows are inserted before `a`.
fn menu_rows(above: &[&str]) -> Vec<NodeSnapshot> {
    let mut nodes = Vec::new();
    for (slot, name) in above.iter().chain(&["a", "b"]).enumerate() {
        let y = slot as f32 * 40.0;
        let mut row = node(&format!("list/{name}"), "view", [0.0, y, 100.0, 40.0]);
        row.on_context_menu = Some(100 + slot as u64);
        let mut button = node(&format!("list/{name}/go"), "button", [0.0, y, 50.0, 40.0]);
        button.on_click = Some(200 + slot as u64);
        nodes.extend([row, button]);
    }
    nodes
}

#[test]
fn a_long_press_after_a_relayout_asks_the_row_still_under_the_finger() {
    let page = PageTicket::new(1);
    let mut interaction = ViewInteraction::default();
    presented(&mut interaction, menu_rows(&[]), 1);
    // On row b's button (device pixels at scale 2).
    interaction.pointer(press(PointerPhase::Down, 20.0, 100.0), page);
    // A row arrives above: b's row now sits where a's was in the old frame.
    presented(&mut interaction, menu_rows(&["new"]), 2);
    assert!(interaction.long_press().contains(&Effect::Dispatch));
    let asked: Vec<_> = interaction
        .take_dispatch()
        .into_iter()
        .filter_map(|dispatch| match dispatch {
            Dispatch::ContextMenu { identity, .. } => Some(identity),
            _ => None,
        })
        .collect();
    assert_eq!(asked, ["list/b"]);
    // Rows removed under a held menu press: the row is gone, so nothing is asked.
    interaction.pointer(press(PointerPhase::Up, 20.0, 100.0), page);
    interaction.take_dispatch();
    presented(&mut interaction, menu_rows(&["x", "y", "z"]), 3);
    interaction.pointer(press(PointerPhase::Down, 20.0, 340.0), page);
    let mut rows = menu_rows(&["x", "y", "z"]);
    rows.truncate(4);
    presented(&mut interaction, rows, 4);
    assert!(interaction.long_press().is_empty());
    assert!(interaction.take_dispatch().is_empty());
}

#[test]
fn a_long_press_after_rows_vanish_selects_the_text_it_started_on() {
    let page = PageTicket::new(1);
    let fillers = || {
        (0..3)
            .map(|i| node(&format!("f{i}"), "view", [0.0, 100.0, 10.0, 10.0]))
            .collect::<Vec<_>>()
    };
    let link_in_text = || {
        let mut text = node("t", "text", [0.0, 0.0, 100.0, 20.0]);
        text.text = "read terms".into();
        text.selectable = Some("text");
        let mut link = node("t/l", "link", [40.0, 0.0, 40.0, 20.0]);
        link.text = "terms".into();
        link.on_click = Some(7);
        vec![text, link]
    };
    let mut interaction = ViewInteraction::default();
    presented(&mut interaction, [fillers(), link_in_text()].concat(), 1);
    interaction.pointer(press(PointerPhase::Down, 100.0, 20.0), page);
    // The rows before the text go away; the held link rebinds and the text moves to slot 0.
    presented(&mut interaction, link_in_text(), 2);
    assert!(interaction.long_press().contains(&Effect::Dispatch));
    assert!(matches!(
        &interaction.take_dispatch()[..],
        [Dispatch::SelectText { identity, .. }] if identity == "t"
    ));
}

#[test]
fn a_long_press_on_a_link_selects_in_selectable_text_and_presses_otherwise() {
    let link_in = |selectable: Option<&'static str>| {
        let mut text = node("t", "text", [0.0, 0.0, 100.0, 20.0]);
        text.text = "read terms".into();
        text.selectable = selectable;
        let mut link = node("t/l", "link", [40.0, 0.0, 40.0, 20.0]);
        link.text = "terms".into();
        link.on_click = Some(7);
        vec![text, link]
    };
    let page = PageTicket::new(1);
    // Selectable: the long-press selects and the release does not press.
    let mut interaction = ViewInteraction::default();
    presented(&mut interaction, link_in(Some("text")), 1);
    let (_, effects) = interaction.pointer(press(PointerPhase::Down, 100.0, 20.0), page);
    assert!(effects.contains(&Effect::ArmLongPress));
    let effects = interaction.long_press();
    assert!(effects.contains(&Effect::ClearPress) && effects.contains(&Effect::Dispatch));
    assert!(matches!(
        interaction.take_dispatch()[..],
        [Dispatch::SelectText { .. }]
    ));
    let (_, effects) = interaction.pointer(press(PointerPhase::Up, 100.0, 20.0), page);
    assert!(!effects.contains(&Effect::Clicked));
    assert!(interaction.take_dispatch().is_empty());
    // Plain text: no long-press arms, so a long hold still presses the link.
    let mut interaction = ViewInteraction::default();
    presented(&mut interaction, link_in(None), 1);
    let (_, effects) = interaction.pointer(press(PointerPhase::Down, 100.0, 20.0), page);
    assert!(!effects.contains(&Effect::ArmLongPress));
    let (_, effects) = interaction.pointer(press(PointerPhase::Up, 100.0, 20.0), page);
    assert!(effects.contains(&Effect::Clicked));
}

#[test]
fn modal_scrim_blocks_page_scrolling_but_the_sheet_can_scroll() {
    let mut page = node("page", "scroll", [0.0, 0.0, 100.0, 100.0]);
    page.scroll = Some(region("page", None, 0.0, 50.0));
    let mut sheet = node("layer/d", "dialog", [0.0, 60.0, 100.0, 40.0]);
    sheet.panel = true;
    sheet.modal = true;
    let mut list = node("layer/d/list", "scroll", sheet.bounds);
    list.scroll = Some(region("list", None, 0.0, 100.0));
    let open = frame(vec![page.clone(), sheet.clone(), list]);
    assert_eq!(open.scroll_hit([50.0, 20.0]), None);
    assert_eq!(open.scroll_hit([50.0, 80.0]).as_deref(), Some("list"));
    sheet.modal = false;
    assert_eq!(
        frame(vec![page, sheet]).scroll_hit([50.0, 20.0]).as_deref(),
        Some("page")
    );
}

#[test]
fn an_open_panel_keeps_pointer_queries_from_what_lies_beneath() {
    let mut below = node("page/b", "view", [0.0, 0.0, 100.0, 100.0]);
    below.hover_style = true;
    below.interest_for = Some("tip".into());
    below.selectable = Some("text");
    below.on_context_menu = Some(3);
    below.scroll = Some(region("s", None, 0.0, 50.0));
    let mut dialog = node("layer/d", "view", [0.0, 0.0, 100.0, 100.0]);
    dialog.panel = true;
    let open = frame(vec![below.clone(), dialog]);
    let point = [50.0, 50.0];
    assert_eq!(open.hover_hit(point), None);
    assert_eq!(open.interest_hit(point, None), None);
    assert_eq!(open.selectable_hit(point), None);
    assert_eq!(open.context_menu_hit(point), None);
    assert_eq!(open.scroll_hit(point), None);
    let mut ids = SemanticIds::default();
    ids.update(open.nodes.iter().map(|n| n.identity.as_ref()));
    let semantics = Projection {
        frame: &open,
        ids: &ids,
        keyboard_focus: None,
        inert: false,
        drags: None,
        obscured: [0.0; 4],
        touch_target: 0.0,
    };
    // Roleless panels are exposed as Group in semantics, so hit-testing lands
    // on the open panel itself (index 1) rather than leaking through to `below` (index 0).
    assert_eq!(semantics.hit(point, 0.0), ids.id(1));
    assert_ne!(semantics.hit(point, 0.0), ids.id(0));
    let closed = frame(vec![below]);
    assert_eq!(closed.hover_hit(point), Some(0));
    assert_eq!(closed.scroll_hit(point).as_deref(), Some("s"));
}

#[test]
fn touch_exploration_skips_actions_a_swipe_row_covers() {
    let mut row = node("row", "view", [0.0, 0.0, 100.0, 40.0]);
    row.text = "Message".into();
    row.aria_actions = vec!["del".into()];
    row.drag = Some(crate::scene::node::DragSnapshot {
        axis: ScrollAxis::Horizontal,
        points: vec![0.0, -40.0],
        index: 0,
        handle: 1,
        duration: std::time::Duration::from_millis(200),
        bounce: 0.0,
        hides: Vec::new(),
        stops: [false; 2],
        ghost: false,
    });
    let mut delete = node("actions/del", "button", [60.0, 0.0, 40.0, 40.0]);
    delete.text = "Delete".into();
    delete.element_id = Some("del".into());
    let presented = frame(vec![row, delete]);
    let mut ids = SemanticIds::default();
    ids.update(presented.nodes.iter().map(|n| n.identity.as_ref()));
    let semantics = Projection {
        frame: &presented,
        ids: &ids,
        keyboard_focus: None,
        inert: false,
        drags: None,
        obscured: [0.0; 4],
        touch_target: 0.0,
    };
    assert_eq!(semantics.hit([80.0, 20.0], 0.0), ids.id(0));
}

#[test]
fn a_tapped_switch_ticks_and_a_tapped_button_or_clicked_switch_does_not() {
    for (tag, kind, ticks) in [
        ("switch", PointerKind::Touch, true),
        ("button", PointerKind::Touch, false),
        ("switch", PointerKind::Mouse, false),
    ] {
        let mut control = node("c", tag, [0.0, 0.0, 50.0, 50.0]);
        control.on_click = Some(3);
        let mut interaction = ViewInteraction::default();
        let page = PageTicket::new(1);
        presented(&mut interaction, vec![control], 1);
        let at = |phase| Pointer {
            kind,
            ..press(phase, 20.0, 20.0)
        };
        interaction.pointer(at(PointerPhase::Down), page);
        let (_, effects) = interaction.pointer(at(PointerPhase::Up), page);
        assert!(effects.contains(&Effect::Dispatch), "{tag} {kind:?}");
        assert_eq!(
            effects.contains(&Effect::Haptic {
                pulse: crate::interaction::view::HapticKind::Selection
            }),
            ticks,
            "{tag} {kind:?}"
        );
    }
}

#[test]
fn clicks_in_a_row_count_on_one_element_within_the_double_tap_time() {
    let mut go = node("go", "button", [0.0, 0.0, 100.0, 40.0]);
    go.on_click = Some(1);
    let mut other = node("other", "button", [0.0, 50.0, 100.0, 40.0]);
    other.on_click = Some(2);
    let mut interaction = ViewInteraction::default();
    let page = PageTicket::new(1);
    presented(&mut interaction, vec![go, other], 1);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    // A shift-click of the mouse at `ms`, on `go` (device y 20) or `other` (y 140).
    let mut click = |ms: u64, y: f32| {
        interaction.set_clock(std::time::Duration::from_millis(ms), ms);
        for phase in [PointerPhase::Down, PointerPhase::Up] {
            let event = Pointer {
                kind: PointerKind::Mouse,
                modifiers: shift,
                ..press(phase, 20.0, y)
            };
            interaction.pointer(event, page);
        }
        match interaction.take_dispatch().as_slice() {
            [Dispatch::Click { click, .. }] => (click.source, click.shift_key, click.detail),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(click(0, 20.0), ("mouse", true, 1));
    assert_eq!(click(200, 20.0), ("mouse", true, 2));
    assert_eq!(click(400, 22.0), ("mouse", true, 3));
    // Past the double-tap time the count starts again, and on another element too.
    assert_eq!(click(1000, 20.0), ("mouse", true, 1));
    assert_eq!(click(1100, 140.0), ("mouse", true, 1));
}

mod middle {
    use super::*;
    use PointerButton::{Middle, Primary};
    use PointerPhase::{Down, Move, Up};

    fn mouse(button: PointerButton, phase: PointerPhase) -> Pointer {
        Pointer {
            kind: PointerKind::Mouse,
            button,
            ..press(phase, 30.0, 90.0)
        }
    }

    fn pad() -> NodeSnapshot {
        let mut pad = node("pad", "view", [0.0, 0.0, 100.0, 100.0]);
        pad.on_pointer_event = Some((7, [false; 2]));
        pad.middle_button = true;
        pad.pointer_hold = true;
        pad
    }

    fn reports(view: &mut ViewInteraction) -> Vec<(u64, &'static str, PointerButton)> {
        view.take_dispatch()
            .into_iter()
            .map(|dispatch| {
                let Dispatch::PointerEvent { handle, event, .. } = dispatch else {
                    panic!("only a report was expected");
                };
                if event.button == Middle {
                    assert_eq!(event.pointer, "mouse");
                    assert_eq!(event.taps, None);
                }
                (handle, event.phase, event.button)
            })
            .collect()
    }

    #[test]
    fn middle_reports_through_controls_on_both_axes_and_only_the_wheel_scrolls() {
        let page = PageTicket::new(1);
        let mut view = ViewInteraction::default();
        let mut list = node("list", "scroll", [0.0, 0.0, 100.0, 100.0]);
        list.scroll = Some(region("list", None, 0.0, 300.0));
        let mut inner = node("pad/inner", "view", [0.0, 0.0, 80.0, 80.0]);
        inner.on_pointer_event = Some((8, [true; 2]));
        let mut button = node("pad/inner/go", "button", [0.0, 0.0, 60.0, 60.0]);
        button.on_click = Some(9);
        button.on_context_menu = Some(10);
        presented(&mut view, vec![list, pad(), inner, button], 1);
        let (_, effects) = view.pointer(mouse(Middle, Down), page);
        assert_eq!(effects, [Effect::Dispatch]);
        assert!(view.pointer_hover(Some([15.0, 45.0])).is_empty());
        assert!(view.context_menu([15.0, 45.0]).is_none());
        view.long_press();
        view.pointer(mouse(Middle, Up), page);
        view.pointer(mouse(Middle, Down), page);
        for (x, y) in [(140.0, 90.0), (140.0, 10.0)] {
            view.pointer(
                Pointer {
                    x,
                    y,
                    ..mouse(Middle, Move)
                },
                page,
            );
        }
        assert_eq!(view.scroll().offset("list"), 0.0);
        assert!(
            view.wheel(Wheel {
                x: 190.0,
                y: 190.0,
                dx: 0.0,
                dy: -1.0,
                precise: false,
                phase: WheelPhase::Discrete,
                modifiers: Modifiers::default(),
                touchpad_pinch: false,
            })
            .0
        );
        assert!(view.scroll().offset("list") > 0.0);
        view.pointer(mouse(Middle, Up), page);
        assert_eq!(view.keyboard_focus(), None);
        assert_eq!(
            reports(&mut view),
            ["down", "up", "down", "move", "move", "up"].map(|phase| (7, phase, Middle))
        );
    }

    #[test]
    fn mouse_buttons_cannot_replace_or_release_each_other_even_with_one_platform_id() {
        let page = PageTicket::new(1);
        for (first, other) in [(Middle, Primary), (Primary, Middle)] {
            let mut view = ViewInteraction::default();
            presented(&mut view, vec![pad()], 1);
            view.pointer(mouse(first, Down), page);
            for phase in [Down, Move, Up] {
                assert_eq!(view.pointer(mouse(other, phase), page), (false, vec![]));
            }
            view.pointer(mouse(first, Up), page);
            assert_eq!(reports(&mut view), [(7, "down", first), (7, "up", first)]);
        }
    }

    #[test]
    fn middle_survives_a_pen_and_shares_its_pad_only_with_multi_pointer() {
        let page = PageTicket::new(1);
        for multi in [false, true] {
            let mut view = ViewInteraction::default();
            let mut target = pad();
            target.multi_pointer = multi;
            presented(&mut view, vec![target], 1);
            view.pointer(mouse(Middle, Down), page);
            let mut expected = vec![(7, "down", Middle)];
            for kind in [PointerKind::Touch, PointerKind::Pen] {
                for phase in [Down, Up] {
                    view.pointer(
                        Pointer {
                            kind,
                            id: 5,
                            ..press(phase, 30.0, 90.0)
                        },
                        page,
                    );
                }
                if multi {
                    expected.extend([(7, "down", Primary), (7, "up", Primary)]);
                }
            }
            view.pointer(mouse(Middle, Move), page);
            view.cancel_all();
            expected.extend([(7, "move", Middle), (7, "cancel", Middle)]);
            assert_eq!(reports(&mut view), expected);
        }
    }

    #[test]
    fn an_unrequested_middle_press_has_no_target_or_gesture() {
        let mut view = ViewInteraction::default();
        let mut target = pad();
        target.middle_button = false;
        target.on_click = Some(9);
        presented(&mut view, vec![target], 1);
        for phase in [Down, Move, Up] {
            assert_eq!(
                view.pointer(mouse(Middle, phase), PageTicket::new(1)),
                (false, vec![])
            );
            assert!(!view.pointers_down());
        }
        assert!(view.take_dispatch().is_empty());
    }
}

mod pen {
    use super::*;
    use PointerKind::{Mouse, Pen, Touch};
    use PointerPhase::{Cancel, Down, Move, Up};

    fn contact(id: u64, kind: PointerKind, phase: PointerPhase, x: f32) -> Pointer {
        Pointer {
            id,
            kind,
            ..press(phase, x, 50.0)
        }
    }

    fn pad() -> NodeSnapshot {
        let mut pad = node("pad", "view", [0.0, 0.0, 100.0, 100.0]);
        pad.on_pointer_event = Some((7, [true; 2]));
        pad.on_pinch_event = Some(8);
        pad
    }

    fn reports(view: &mut ViewInteraction) -> Vec<(&'static str, &'static str, u64)> {
        view.take_dispatch()
            .into_iter()
            .map(|dispatch| match dispatch {
                Dispatch::PointerEvent { event, .. } => {
                    (event.pointer, event.phase, event.time_stamp)
                }
                Dispatch::PinchEvent { event, .. } => ("pinch", event.phase, event.time_stamp),
                other => panic!("unexpected dispatch {other:?}"),
            })
            .collect()
    }

    #[test]
    fn palms_lifting_on_either_side_of_pen_up_never_take_the_stroke_or_block_a_new_press() {
        let mut view = ViewInteraction::default();
        let page = PageTicket::new(1);
        let mut button = node("go", "button", [100.0, 0.0, 60.0, 60.0]);
        button.on_click = Some(9);
        let mut canvas = pad();
        canvas.pointer_hold = true;
        presented(&mut view, vec![canvas, button], 1);
        view.pointer(contact(5, Pen, Down, 40.0), page);
        assert!(view.can_scroll_horizontally_at(40.0, 50.0, -1));
        assert!(!view.can_scroll_horizontally_at(250.0, 50.0, -1));
        view.pointer(contact(7, Touch, Down, 120.0), page);
        assert!(
            view.pointer(contact(8, Touch, Down, 250.0), page)
                .1
                .is_empty()
        );
        view.long_press();
        view.pointer(contact(7, Touch, Up, 120.0), page);
        view.pointer(contact(5, Pen, Move, 100.0), page);
        view.pointer(contact(5, Pen, Up, 100.0), page);
        assert_eq!(
            reports(&mut view),
            [
                ("pen", "down", 0),
                ("pen", "hold", 0),
                ("pen", "move", 0),
                ("pen", "up", 0),
            ]
        );
        assert!(!view.pointers_down());
        assert!(view.can_scroll_horizontally_at(250.0, 50.0, -1));
        assert!(view.can_scroll_vertically_at(250.0, 50.0, -1));
        view.pointer(contact(7, Touch, Down, 250.0), page);
        view.pointer(contact(8, Touch, Move, 20.0), page);
        view.pointer(contact(8, Touch, Up, 20.0), page);
        view.pointer(contact(7, Touch, Up, 250.0), page);
        assert!(matches!(
            view.take_dispatch().as_slice(),
            [Dispatch::Click { handle: 9, .. }]
        ));
    }

    #[test]
    fn a_second_pen_does_not_take_a_press_or_form_a_pinch() {
        let page = PageTicket::new(1);
        let mut view = ViewInteraction::default();
        let mut area = pad();
        area.on_pointer_event = None;
        let mut button = node("pad/go", "button", [0.0, 0.0, 40.0, 40.0]);
        button.on_click = Some(3);
        presented(&mut view, vec![area, button], 1);
        for (id, phase, x) in [(1, Down, 40.0), (2, Down, 100.0), (2, Move, 160.0)] {
            let (_, effects) = view.pointer(contact(id, Pen, phase, x), page);
            assert!(!effects.contains(&Effect::Claim { exclusive: true }));
        }
        view.pointer(contact(1, Pen, Up, 40.0), page);
        assert!(matches!(
            view.take_dispatch().as_slice(),
            [Dispatch::Click {
                handle: 3,
                click: ClickInfo { source: "pen", .. },
                ..
            }]
        ));
        view.pointer(contact(3, Touch, Down, 40.0), page);
        view.pointer(contact(3, Touch, Up, 40.0), page);
        let (_, end) = view.pointer(contact(2, Pen, Up, 160.0), page);
        assert!(end.contains(&Effect::Claim { exclusive: false }));
        assert!(view.take_dispatch().is_empty());
    }

    #[test]
    fn the_last_palm_does_not_release_a_new_fingers_scroll() {
        let page = PageTicket::new(1);
        let mut view = ViewInteraction::default();
        let mut scroll = node("s", "scroll", [0.0, 0.0, 100.0, 100.0]);
        scroll.scroll = Some(region("s", None, 0.0, 100.0));
        presented(&mut view, vec![scroll], 1);
        view.pointer(contact(1, Pen, Down, 40.0), page);
        view.pointer(contact(2, Touch, Down, 80.0), page);
        view.pointer(contact(1, Pen, Up, 40.0), page);
        let finger = |phase, y| Pointer {
            y,
            ..contact(3, Touch, phase, 40.0)
        };
        let (_, start) = view.pointer(finger(Down, 50.0), page);
        assert!(start.contains(&Effect::Claim { exclusive: true }));
        view.pointer(finger(Move, 10.0), page);
        assert!(view.scroll().offset("s") > 0.0);
        let (_, palm) = view.pointer(contact(2, Touch, Up, 80.0), page);
        let (_, end) = view.pointer(finger(Up, 10.0), page);
        let release = Effect::Claim { exclusive: false };
        assert!(!palm.contains(&release));
        assert!(end.contains(&release));
    }

    #[test]
    fn a_lone_pen_scrolls_over_a_pinch_target_and_yields_at_the_boundary() {
        let page = PageTicket::new(1);
        let mut view = ViewInteraction::default();
        let mut scroll = node("s", "scroll", [0.0, 0.0, 100.0, 100.0]);
        scroll.scroll = Some(region("s", None, 0.0, 100.0));
        let mut area = node("s/map", "view", [0.0, 0.0, 100.0, 100.0]);
        area.on_pinch_event = Some(8);
        area.scroll_parent = Some("s".into());
        presented(&mut view, vec![scroll, area], 1);
        let pen = contact(1, Pen, Down, 40.0);
        let (_, start) = view.pointer(pen, page);
        assert!(start.contains(&Effect::Claim { exclusive: true }));
        let drag = |y| Pointer {
            phase: Move,
            y,
            ..pen
        };
        view.pointer(drag(10.0), page);
        assert_eq!(view.scroll().offset("s"), 16.0);
        view.pointer(drag(60.0), page);
        assert_eq!(view.scroll().offset("s"), 0.0);
        let (_, boundary) = view.pointer(drag(90.0), page);
        assert!(boundary.contains(&Effect::Claim { exclusive: false }));
        assert!(view.take_dispatch().is_empty());
    }

    #[test]
    fn pen_cancels_a_press_before_its_down_and_system_cancel_frees_the_pad() {
        let mut view = ViewInteraction::default();
        let page = PageTicket::new(1);
        let mut button = node("pad/go", "button", [0.0, 0.0, 40.0, 40.0]);
        button.on_click = Some(3);
        presented(&mut view, vec![pad(), button], 1);
        let (_, press) = view.pointer(contact(3, Touch, Down, 40.0), page);
        assert!(press.iter().any(|e| matches!(e, Effect::Press { .. })));
        view.set_clock(std::time::Duration::from_millis(12), 456);
        let (_, effects) = view.pointer(contact(4, Pen, Down, 150.0), page);
        assert!(
            effects.contains(&Effect::ClearPress) && effects.contains(&Effect::CancelLongPress)
        );
        assert_eq!(
            reports(&mut view),
            [
                ("touch", "down", 0),
                ("touch", "cancel", 456),
                ("pen", "down", 456),
            ]
        );
        view.pointer(contact(3, Touch, Up, 40.0), page);
        // An adapter may no longer have the tool type on cancellation.
        view.pointer(contact(4, Touch, Cancel, 150.0), page);
        view.pointer(contact(5, Touch, Down, 150.0), page);
        assert_eq!(
            reports(&mut view),
            [("pen", "cancel", 456), ("touch", "down", 456)]
        );
    }

    #[test]
    fn a_held_touch_gives_up_both_axes_to_the_pen() {
        let mut view = ViewInteraction::default();
        let page = PageTicket::new(1);
        let mut canvas = pad();
        canvas.pointer_hold = true;
        presented(&mut view, vec![canvas], 1);
        view.pointer(contact(1, Touch, Down, 40.0), page);
        view.long_press();
        view.pointer(contact(2, Pen, Down, 80.0), page);
        view.pointer(contact(1, Touch, Move, 100.0), page);
        view.pointer(contact(2, Pen, Move, 120.0), page);
        assert_eq!(
            reports(&mut view),
            [
                ("touch", "down", 0),
                ("touch", "hold", 0),
                ("touch", "cancel", 0),
                ("pen", "down", 0),
                ("pen", "move", 0),
            ]
        );
    }

    #[test]
    fn a_pen_interrupts_a_running_pinch_without_handing_off_to_either_finger() {
        let mut view = ViewInteraction::default();
        let page = PageTicket::new(1);
        presented(&mut view, vec![pad()], 1);
        view.pointer(contact(1, Touch, Down, 20.0), page);
        view.pointer(contact(2, Touch, Down, 110.0), page);
        view.pointer(contact(2, Touch, Move, 160.0), page);
        assert!(reports(&mut view).contains(&("pinch", "start", 0)));
        view.set_clock(std::time::Duration::from_millis(80), 123);
        view.pointer(contact(3, Pen, Down, 90.0), page);
        view.pointer(contact(1, Touch, Up, 20.0), page);
        view.pointer(contact(2, Touch, Move, 80.0), page);
        view.pointer(contact(3, Pen, Move, 120.0), page);
        assert_eq!(
            reports(&mut view),
            [
                ("pinch", "cancel", 123),
                ("pen", "down", 123),
                ("pen", "move", 123),
            ]
        );
    }

    #[test]
    fn only_the_same_multi_pointer_pad_keeps_both_reports_in_either_order() {
        let page = PageTicket::new(1);
        for (first, second) in [(Touch, Pen), (Pen, Touch)] {
            let mut view = ViewInteraction::default();
            let mut left = pad();
            left.multi_pointer = true;
            left.on_pinch_event = None;
            let mut right = node("other", "view", [100.0, 0.0, 100.0, 100.0]);
            right.multi_pointer = true;
            right.on_pointer_event = Some((9, [true; 2]));
            presented(&mut view, vec![left, right], 1);
            view.pointer(contact(1, first, Down, 20.0), page);
            view.pointer(contact(2, second, Down, 110.0), page);
            view.pointer(contact(3, Touch, Down, 250.0), page);
            view.pointer(contact(1, first, Move, 60.0), page);
            view.pointer(contact(2, second, Up, 110.0), page);
            view.pointer(contact(1, first, Up, 60.0), page);
            let (a, b) = if first == Pen {
                ("pen", "touch")
            } else {
                ("touch", "pen")
            };
            assert_eq!(
                reports(&mut view),
                [
                    (a, "down", 0),
                    (b, "down", 0),
                    (a, "move", 0),
                    (b, "up", 0),
                    (a, "up", 0),
                ]
            );
        }
    }

    #[test]
    fn pen_cancels_the_slider_press_and_its_queued_value() {
        let page = PageTicket::new(1);
        let mut view = ViewInteraction::default();
        let mut slider = slider_node();
        slider.on_press = Some(11);
        presented(&mut view, vec![slider], 1);
        view.pointer(contact(1, Touch, Down, 80.0), page);
        let (_, moved) = view.pointer(contact(1, Touch, Move, 360.0), page);
        assert!(moved.contains(&Effect::Number));
        view.pointer(contact(2, Pen, Down, 480.0), page);
        view.pointer(contact(1, Touch, Up, 360.0), page);
        assert!(view.take_number().is_none());
        assert!(matches!(
            view.take_dispatch().as_slice(),
            [
                Dispatch::SliderPress { pressed: true, .. },
                Dispatch::SliderPress { pressed: false, .. }
            ]
        ));
    }

    #[test]
    fn a_secondary_report_keeps_its_kind_when_the_page_loses_focus() {
        let mut view = ViewInteraction::default();
        let page = PageTicket::new(1);
        presented(&mut view, vec![pad()], 1);
        view.pointer(contact(1, Touch, Down, 250.0), page);
        view.pointer(contact(2, Mouse, Down, 50.0), page);
        view.cancel_all();
        assert_eq!(
            reports(&mut view),
            [("mouse", "down", 0), ("mouse", "cancel", 0)]
        );
    }
}
