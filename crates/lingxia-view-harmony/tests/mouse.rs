#[path = "../src/mouse.rs"]
mod mouse;

use lingxia_view::interaction::view::PointerPhase::*;
use mouse::{Mouse, Route::*};

#[test]
fn moves_with_no_changed_button_follow_middle_until_its_own_release() {
    let mut mouse = Mouse::default();
    assert_eq!(mouse.route(1, 3), Middle(Down));
    assert_eq!(mouse.route(1, 1), Ignore);
    assert_eq!(mouse.route(3, 0), Middle(Move));
    assert_eq!(mouse.route(2, 1), Ignore);
    assert_eq!(mouse.route(2, 3), Middle(Up));
    assert_eq!(mouse.route(3, 0), Hover);
}

#[test]
fn cancel_without_a_button_ends_the_drag_once() {
    let mut mouse = Mouse::default();
    mouse.route(1, 3);
    assert_eq!(mouse.route(13, 0), Middle(Cancel));
    assert_eq!(mouse.route(13, 0), Leave);
    assert_eq!(mouse.route(3, 0), Hover);
}

#[test]
fn a_middle_press_nobody_takes_leaves_hover_and_the_other_button_alone() {
    let mut mouse = Mouse::default();
    mouse.route(1, 3);
    mouse.refused();
    assert!(!mouse.middle());
    assert_eq!(mouse.route(3, 0), Hover);
    assert!(mouse.over(false), "leaving ends hover at once");
    assert_eq!(mouse.route(1, 1), Hover);
    assert_eq!(mouse.route(2, 3), Hover);
    assert_eq!(mouse.route(1, 3), Ignore, "the left button drags");
}

#[test]
fn a_press_the_system_no_longer_holds_ends_and_frees_the_other_button() {
    let mut mouse = Mouse::default();
    mouse.route(1, 3);
    assert!(!mouse.lost(3, &[1, 3]));
    assert!(!mouse.lost(2, &[]), "its own release says so itself");
    assert!(mouse.lost(3, &[]));
    assert!(!mouse.lost(3, &[]));
    assert_eq!(mouse.route(1, 1), Hover);
    assert!(!mouse.lost(3, &[]), "a primary press is no middle drag");
    assert_eq!(mouse.route(1, 3), Middle(Down));
}

#[test]
fn leaving_the_node_during_a_middle_drag_ends_hover_after_its_release() {
    let mut mouse = Mouse::default();
    assert!(mouse.over(false));
    mouse.route(1, 3);
    assert!(!mouse.over(false));
    assert!(!mouse.ended_outside());
    mouse.route(2, 3);
    assert!(mouse.ended_outside());
    assert!(!mouse.ended_outside());
    mouse.route(1, 3);
    mouse.over(false);
    mouse.over(true);
    mouse.route(2, 3);
    assert!(!mouse.ended_outside(), "it came back");
}

#[test]
fn middle_cannot_take_over_a_primary_drag() {
    let mut mouse = Mouse::default();
    mouse.route(1, 1);
    assert_eq!(mouse.route(1, 3), Ignore);
    assert_eq!(mouse.route(3, 0), Hover);
    mouse.route(2, 1);
    assert_eq!(mouse.route(1, 3), Middle(Down));
}
