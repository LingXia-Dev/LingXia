//! The reorder model's geometry: where siblings go and where a dropped child lands, for
//! children of unequal sizes and for children that run against the axis.
use super::frame::PresentedFrame;
use super::policy_tests::node;
use super::reorder::ReorderModel;
use crate::scene::node::{NodeSnapshot, ReorderSnapshot, ScrollAxis};
use crate::session::lifecycle::CommitTicket;
use std::time::Duration;

/// A container whose children start at `starts` with `sizes`, along y.
fn frame(starts: &[f32], sizes: &[f32]) -> PresentedFrame {
    let mut container = node("list", "view", [0.0, 0.0, 100.0, 400.0]);
    container.reorder = Some(ReorderSnapshot {
        handle: 3,
        axis: ScrollAxis::Vertical,
        items: (1..=starts.len()).collect(),
        rows: None,
    });
    let mut nodes: Vec<NodeSnapshot> = vec![container];
    for (at, (start, size)) in starts.iter().zip(sizes).enumerate() {
        nodes.push(node(
            &format!("list/{at}"),
            "view",
            [0.0, *start, 100.0, *size],
        ));
    }
    PresentedFrame::new(CommitTicket::new(1), 1.0, nodes)
}

/// Step until the drop lands (or nothing is left), as the host does each refresh.
fn settle(model: &mut ReorderModel) -> Option<(usize, usize)> {
    for step in 0..100 {
        if let Some(drop) = model.step(Duration::from_millis(16 * step), false).dropped {
            return Some((drop.from, drop.to));
        }
        if !model.active() {
            break;
        }
    }
    None
}

#[test]
fn siblings_close_the_lifted_childs_room_gap_included_and_it_lands_after_the_last() {
    // Rows of 30, 50 and 20 with gaps of 10.
    let frame = frame(&[0.0, 40.0, 100.0], &[30.0, 50.0, 20.0]);
    let mut model = ReorderModel::default();
    assert!(model.lift(&frame, 0, 0, 10.0, 0.0));
    model.follow(120.0, 0.0);
    assert_eq!(model.target(), Some(2));
    model.release();
    assert_eq!(settle(&mut model), Some((0, 2)));
    assert_eq!(model.offset("list/1"), -40.0);
    assert_eq!(model.offset("list/2"), -40.0);
    // Its end meets where the last child ended.
    assert_eq!(model.offset("list/0"), 90.0);
}

#[test]
fn moving_up_pushes_the_passed_children_down_by_its_room() {
    let frame = frame(&[0.0, 40.0, 100.0], &[30.0, 50.0, 20.0]);
    let mut model = ReorderModel::default();
    assert!(model.lift(&frame, 0, 2, 110.0, 0.0));
    model.follow(15.0, 0.0);
    assert_eq!(model.target(), Some(0));
    model.release();
    assert_eq!(settle(&mut model), Some((2, 0)));
    // The last child's room: its end less the previous end.
    assert_eq!(model.offset("list/0"), 30.0);
    assert_eq!(model.offset("list/1"), 30.0);
    assert_eq!(model.offset("list/2"), -100.0);
}

#[test]
fn children_that_run_against_the_axis_count_places_in_their_own_order() {
    // column-reverse: the first child is at the bottom.
    let frame = frame(&[160.0, 80.0, 0.0], &[40.0, 40.0, 40.0]);
    let mut model = ReorderModel::default();
    assert!(model.lift(&frame, 0, 0, 180.0, 0.0));
    model.follow(90.0, 0.0);
    assert_eq!(model.target(), Some(1), "up the screen is later in order");
    model.release();
    assert_eq!(settle(&mut model), Some((0, 1)));
    assert_eq!(model.offset("list/1"), 80.0);
    assert_eq!(model.offset("list/0"), -80.0);
}

#[test]
fn a_drop_nobody_answers_goes_back_and_a_drop_in_place_reports_nothing() {
    let frame = frame(&[0.0, 50.0], &[40.0, 40.0]);
    let mut model = ReorderModel::default();
    model.lift(&frame, 0, 0, 10.0, 0.0);
    model.follow(70.0, 0.0);
    model.release();
    assert_eq!(settle(&mut model), Some((0, 1)));
    assert!(model.active(), "it waits for the page's order");
    model.step(Duration::from_secs(10), false);
    for step in 0..100 {
        model.step(
            Duration::from_secs(10) + Duration::from_millis(16 * step),
            false,
        );
    }
    assert!(!model.active());
    assert_eq!((model.offset("list/0"), model.offset("list/1")), (0.0, 0.0));
    model.lift(&frame, 0, 1, 60.0, 0.0);
    model.follow(62.0, 0.0);
    model.release();
    assert_eq!(settle(&mut model), None);
    assert!(!model.active());
}

#[test]
fn the_edge_band_scrolls_faster_the_deeper_the_pointer() {
    let frame = frame(&[0.0, 50.0], &[40.0, 40.0]);
    let mut model = ReorderModel::default();
    model.lift(&frame, 0, 0, 10.0, 0.0);
    model.follow(200.0, 0.0);
    assert_eq!(model.edge_speed((0.0, 400.0)), 0.0);
    model.follow(390.0, 0.0);
    let shallow = model.edge_speed((0.0, 400.0));
    model.follow(399.0, 0.0);
    let deep = model.edge_speed((0.0, 400.0));
    assert!(0.0 < shallow && shallow < deep);
    model.follow(2.0, 0.0);
    assert!(model.edge_speed((0.0, 400.0)) < 0.0);
}

/// A `<List>` of `count` 40-high rows whose window builds rows `built`, scrolled by `scroll`.
fn list(count: usize, built: std::ops::Range<usize>, scroll: f32) -> PresentedFrame {
    let mut container = node("list", "list", [0.0, 0.0, 100.0, 200.0]);
    container.scroll = Some(super::policy_tests::region("list", None, scroll, 3800.0));
    container.reorder = Some(ReorderSnapshot {
        handle: 3,
        axis: ScrollAxis::Vertical,
        items: (1..=built.len()).collect(),
        rows: Some(count),
    });
    let mut nodes: Vec<NodeSnapshot> = vec![container];
    for row in built {
        let mut child = node(
            &format!("list/{row}"),
            "view",
            [0.0, row as f32 * 40.0 - scroll, 100.0, 40.0],
        );
        child.list_row = Some(row as u32);
        nodes.push(child);
    }
    PresentedFrame::new(CommitTicket::new(1), 1.0, nodes)
}

#[test]
fn a_list_counts_the_rows_before_its_window_as_passed_and_lands_on_a_row_built_later() {
    let mut model = ReorderModel::default();
    // Rows 10..15 built, scrolled by 400: row 11 is at the top of the screen.
    assert!(model.lift(&list(100, 10..15, 400.0), 0, 1, 50.0, 400.0));
    // Its centre at 550 has passed rows 10, 12 and 13, and rows 0..10 before the window.
    model.follow(140.0, 400.0);
    assert_eq!(model.target(), Some(13), "places are row indices");
    // The list scrolled on to rows 30..35; row 11 is kept built, apart from them.
    let mut frame = list(100, 30..35, 1200.0);
    let mut nodes = (*frame.nodes).clone();
    let mut kept = node("list/11", "view", [0.0, 440.0 - 1200.0, 100.0, 40.0]);
    kept.list_row = Some(11);
    nodes.insert(1, kept);
    let built = (1..nodes.len()).collect();
    if let Some(reorder) = nodes[0].reorder.as_mut() {
        reorder.items = built;
    }
    frame = PresentedFrame::new(CommitTicket::new(1), 1.0, nodes);
    model.follow(90.0, 1200.0);
    assert!(model.accept(&frame, &Default::default()));
    assert!(
        model.active(),
        "the same rows at the same places: the lift goes on"
    );
    // Its centre at 1300 has passed rows 30 and 31 (centres 1220 and 1260).
    assert_eq!(model.target(), Some(31));
    assert_eq!(
        model.offset("list/31"),
        -40.0,
        "a row new to the window takes its place at once"
    );
    model.release();
    assert_eq!(settle(&mut model), Some((11, 31)));
    assert_eq!(
        model.offset("list/11"),
        1280.0 - 480.0,
        "its end meets row 31's end"
    );
    // The page's order arrives: row 11's identity is seen at another place.
    let mut moved = list(100, 30..35, 1200.0);
    let mut nodes = (*moved.nodes).clone();
    nodes[2].identity = "list/11".to_string().into();
    moved = PresentedFrame::new(CommitTicket::new(2), 1.0, nodes);
    assert!(model.accept(&moved, &Default::default()));
    assert!(!model.active());
}
