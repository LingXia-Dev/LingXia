//! A popover's `spotlight`: its backdrop dims all but a hole around the anchor, which follows the
//! anchor through scrolling and lets presses through to it.
use crate::ViewSession;
use crate::interaction::frame::PresentedFrame;
use crate::scene::display::DisplayList;
use crate::scene::paint::Paint;
use crate::session::lifecycle::CommitTicket;
use std::collections::HashMap;

fn tour() -> ViewSession {
    let module = super::source(
        "function render(){return h('page',{},h('scroll',{'data-testid':'list',style:{height:200,overflowY:'auto'}},h('view',{style:{height:40}}),h('button',{id:'new','data-testid':'new',onClick(){},style:{marginLeft:20,width:60,height:30,borderRadius:6}},'New'),h('view',{style:{height:400}})),h('button',{'data-testid':'other',onClick(){},style:{height:40}},'Other'),h('popover',{id:'tip',mode:'manual',open:true,anchor:'new',spotlight:8,'data-testid':'tip',style:{width:100,height:40}},h('text',{},'Make a note')))}",
    );
    ViewSession::new(&module).unwrap()
}

fn node<'a>(display: &'a DisplayList, id: &str) -> (usize, &'a crate::scene::node::NodeSnapshot) {
    display
        .nodes
        .iter()
        .enumerate()
        .find(|(_, n)| n.test_id == id)
        .unwrap()
}

fn centre(bounds: [f32; 4]) -> [f32; 2] {
    [bounds[0] + bounds[2] / 2.0, bounds[1] + bounds[3] / 2.0]
}

#[test]
fn the_hole_rounds_around_the_anchor_and_presses_in_it_reach_the_page() {
    let mut session = tour();
    let display = session.layout(200, 400, 1.0).unwrap();
    let (target, new) = node(&display, "new");
    let (backdrop, scrim) = node(&display, "tip-backdrop");
    let hole = scrim.spotlight.as_ref().unwrap().hole.unwrap();
    let [x, y, w, h] = new.bounds;
    assert_eq!(hole.bounds, [x - 8.0, y - 8.0, w + 16.0, h + 16.0]);
    assert_eq!(hole.radius, 14.0, "concentric with the anchor's corners");
    let frame = PresentedFrame::new(CommitTicket::new(1), 1.0, display.nodes.clone());
    assert_eq!(frame.hit(centre(new.bounds)), Some(target));
    let (_, other) = node(&display, "other");
    assert_eq!(
        frame.hit(centre(other.bounds)),
        Some(backdrop),
        "the dimmed rest takes the press"
    );
    // A finger in the hole's padding ring, off the anchor, is not the backdrop's.
    assert_ne!(
        frame.press_hit([x - 4.0, y + h / 2.0], 44.0),
        Some(backdrop)
    );
    // The scrim is drawn as a path around the hole, not as a full rectangle.
    let cut = display.commands.iter().any(|paint| {
        matches!(paint, Paint::Vector { path, bounds, .. }
            if *bounds == scrim.bounds && path.elements().len() > 5)
    });
    assert!(cut, "the backdrop paints with a hole");
}

#[test]
fn the_hole_follows_its_anchor_as_the_page_scrolls() {
    let mut session = tour();
    let display = session.layout(200, 400, 1.0).unwrap();
    let scroll = node(&display, "list").1.scroll.clone().unwrap().id;
    let at = node(&display, "new").1.bounds;
    let offsets = HashMap::from([(scroll, 25.0)]);
    let moved = session
        .prepare_native(200, 400, 1.0, false, Some(&offsets), Ok)
        .unwrap();
    let hole = node(&moved, "tip-backdrop")
        .1
        .spotlight
        .as_ref()
        .unwrap()
        .hole
        .unwrap();
    assert_eq!(hole.bounds[1], at[1] - 25.0 - 8.0);
    let frame = PresentedFrame::new(CommitTicket::new(2), 1.0, moved.nodes.clone());
    let (target, new) = node(&moved, "new");
    assert_eq!(frame.hit(centre(new.bounds)), Some(target));
    // Scrolled out of its scroll's view, the anchor leaves no hole.
    let offsets = HashMap::from([(node(&display, "list").1.scroll.clone().unwrap().id, 300.0)]);
    let gone = session
        .prepare_native(200, 400, 1.0, false, Some(&offsets), Ok)
        .unwrap();
    assert_eq!(
        node(&gone, "tip-backdrop")
            .1
            .spotlight
            .as_ref()
            .unwrap()
            .hole,
        None
    );
}
