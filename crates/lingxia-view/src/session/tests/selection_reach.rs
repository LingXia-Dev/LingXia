//! A static selection's reach: Select All across a page's or a dialog's texts, ends in
//! different scrolls, and a held end scrolling the scroll it is at the edge of.
use crate::ViewSession;
use crate::interaction::chrome::{ChromeNode, endpoint};
use crate::interaction::frame::PresentedFrame;
use crate::interaction::view::{Dispatch, Pointer, PointerKind, PointerPhase, ViewInteraction};
use crate::scene::node::NodeSnapshot;
use crate::session::lifecycle::PageTicket;
use crate::session::tests::source;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

fn node<'a>(nodes: &'a [NodeSnapshot], id: &str) -> &'a NodeSnapshot {
    nodes
        .iter()
        .find(|n| n.test_id == id)
        .unwrap_or_else(|| panic!("{id}"))
}

/// The point at a monospace column of a one-line text.
fn at(node: &NodeSnapshot, column: f32) -> [f32; 2] {
    let advance = node.bounds[2] / node.text.chars().count() as f32;
    [
        node.bounds[0] + advance * column,
        node.bounds[1] + node.bounds[3] / 2.0,
    ]
}

const LINE: &str = "userSelect:'text',fontFamily:'monospace',fontSize:16,height:20,flexShrink:0,alignSelf:'flex-start'";

#[test]
fn select_all_takes_every_text_of_the_page_or_of_the_dialog_it_is_in() {
    let mut session = ViewSession::new(&source(&format!(
        "function render(){{return h('page',{{}},\
           h('text',{{'data-testid':'a',style:{{{LINE}}}}},'alpha'),\
           h('view',{{}},h('text',{{'data-testid':'b',style:{{{LINE}}}}},'beta'),h('text',{{}},'plain')),\
           h('text',{{'data-testid':'c',style:{{{LINE}}}}},'gamma'),\
           h('dialog',{{open:true,onOpenChange(){{}},'aria-label':'Over'}},\
             h('text',{{'data-testid':'d',style:{{{LINE}}}}},'delta'),\
             h('text',{{'data-testid':'e',style:{{{LINE}}}}},'epsilon')))}}"
    )))
    .unwrap();
    let display = session.layout(320, 400, 1.0).unwrap();
    let (b, d) = (
        node(&display.nodes, "b").clone(),
        node(&display.nodes, "d").clone(),
    );
    assert!(
        session
            .select_text(session.generation(), &b.identity, at(&b, 1.0))
            .unwrap()
    );
    assert_eq!(session.selected_text().as_deref(), Some("beta"));
    assert!(session.select_all_texts(&b.identity).unwrap());
    // The page's texts in tree order; the plain text and the dialog's are left out.
    assert_eq!(
        session.selected_text().as_deref(),
        Some("alpha\nbeta\ngamma")
    );
    let selected = session.layout(320, 400, 1.0).unwrap();
    assert_eq!(node(&selected.nodes, "a").selection_range, Some([0, 5]));
    assert_eq!(node(&selected.nodes, "c").selection_range, Some([0, 5]));
    assert_eq!(node(&selected.nodes, "d").selection_range, None);
    // From inside the dialog, only the dialog's.
    assert!(
        session
            .select_text(session.generation(), &d.identity, at(&d, 1.0))
            .unwrap()
    );
    assert!(session.select_all_texts(&d.identity).unwrap());
    assert_eq!(session.selected_text().as_deref(), Some("delta\nepsilon"));
}

/// Two 100-high scrolls, one above the other, each of ten 20-high selectable lines.
fn scrolls() -> ViewSession {
    let lines = |prefix: &str| {
        format!(
            "[0,1,2,3,4,5,6,7,8,9].map(i=>h('text',{{key:String(i),'data-testid':'{prefix}'+i,style:{{{LINE}}}}},'{prefix}'+i+' word'))"
        )
    };
    ViewSession::new(&source(&format!(
        "function render(){{return h('page',{{}},\
           h('scroll',{{'data-testid':'top',style:{{height:100,width:300}}}},{}),\
           h('scroll',{{'data-testid':'bottom',style:{{height:100,width:300}}}},{}))}}",
        lines("a"),
        lines("b"),
    )))
    .unwrap()
}

fn layout(session: &mut ViewSession, offsets: &HashMap<String, f32>) -> crate::DisplayList {
    session
        .prepare_native(300, 400, 1.0, true, Some(offsets), Ok)
        .unwrap()
}

fn region(nodes: &[NodeSnapshot], id: &str) -> String {
    node(nodes, id).scroll.as_ref().unwrap().id.clone()
}

/// The selection fill rectangles, each with the innermost clip it is painted under.
fn highlights(display: &crate::DisplayList) -> Vec<([f32; 4], Option<[f32; 4]>)> {
    use crate::scene::paint::Paint;
    let fill = display.retained.selection_fill;
    let mut clips = Vec::new();
    let mut found = Vec::new();
    for paint in &display.commands {
        match paint {
            Paint::Clip(clip) => clips.push(clip.bounds),
            Paint::PopClip => {
                clips.pop();
            }
            Paint::Rect { color, bounds, .. } if *color == fill => {
                found.push((*bounds, clips.last().copied()));
            }
            _ => {}
        }
    }
    found
}

#[test]
fn a_selection_from_one_scroll_into_another_draws_each_part_in_its_own_and_copies_in_order() {
    let mut session = scrolls();
    let display = layout(&mut session, &HashMap::new());
    let offsets = HashMap::from([(region(&display.nodes, "bottom"), 60.0)]);
    let display = layout(&mut session, &offsets);
    let (a3, b5) = (
        node(&display.nodes, "a3").clone(),
        node(&display.nodes, "b5").clone(),
    );
    assert!(
        session
            .drag_select_text(
                session.generation(),
                &a3.identity,
                at(&a3, 0.0),
                at(&b5, 2.0)
            )
            .unwrap()
    );
    // Lines scrolled out of either scroll are selected and copied too, in tree order.
    assert_eq!(
        session.selected_text().as_deref(),
        Some(
            "a3 word\na4 word\na5 word\na6 word\na7 word\na8 word\na9 word\n\
             b0 word\nb1 word\nb2 word\nb3 word\nb4 word\nb5"
        )
    );
    let selected = layout(&mut session, &offsets);
    let [top, bottom] = ["top", "bottom"].map(|id| node(&selected.nodes, id).visible_bounds);
    // Each part is painted under its own scroll's clip: the upper scroll's two shown lines and
    // the lower one's three. The lower one's scrolled-out lines, though they lie where the
    // upper scroll is, are not painted there.
    let parts = highlights(&selected);
    let under = |scroll: [f32; 4]| {
        parts
            .iter()
            .filter(|(_, clip)| clip.is_some_and(|c| (c[1] - scroll[1]).abs() < 1.0))
            .count()
    };
    assert_eq!((under(top), under(bottom)), (2, 3), "{parts:?}");
    assert_eq!(parts.len(), 5, "{parts:?}");
    // The caret handle, in the lower scroll, shows through that scroll's clips rather than
    // the upper one's, which carries the geometry.
    let carrier = node(&selected.nodes, "a3");
    let ends = carrier
        .text_selection
        .as_ref()
        .unwrap()
        .end_clips
        .clone()
        .unwrap();
    assert_ne!(ends[0], ends[1]);
    let chrome = ChromeNode::parse(&serde_json::to_string(carrier).unwrap()).unwrap();
    let caret = endpoint(&chrome, 1).expect("the caret handle shows in the lower scroll");
    let [low, high] = [bottom[1], bottom[1] + bottom[3]].map(f64::from);
    assert!(caret[1] > low && caret[1] <= high, "{caret:?} {bottom:?}");
    assert!(endpoint(&chrome, 0).is_some());
    // Scrolled out of its own scroll, the caret handle hides, though where it went is inside
    // the upper scroll.
    let open = layout(&mut session, &HashMap::new());
    let b2 = node(&open.nodes, "b2").clone();
    assert!(
        session
            .drag_select_text(
                session.generation(),
                &a3.identity,
                at(&a3, 0.0),
                at(&b2, 2.0)
            )
            .unwrap()
    );
    let hidden = HashMap::from([(region(&display.nodes, "bottom"), 100.0)]);
    let scrolled = layout(&mut session, &hidden);
    let caret = node(&scrolled.nodes, "a3")
        .text_selection
        .as_ref()
        .unwrap()
        .caret;
    assert!(caret[1] + caret[3] < top[1] + top[3], "{caret:?}");
    let chrome =
        ChromeNode::parse(&serde_json::to_string(node(&scrolled.nodes, "a3")).unwrap()).unwrap();
    assert!(endpoint(&chrome, 1).is_none());
    assert!(endpoint(&chrome, 0).is_some());
}

/// A session and its input policy, the frames between them as the host passes them.
struct Rig {
    session: ViewSession,
    interaction: ViewInteraction,
    page: PageTicket,
}

impl Rig {
    fn new() -> Self {
        let mut rig = Self {
            session: scrolls(),
            interaction: ViewInteraction::default(),
            page: PageTicket::new(1),
        };
        rig.interaction.set_fine_pointer(true);
        rig.present();
        rig
    }

    fn present(&mut self) {
        let offsets = self.interaction.offsets();
        let revision = self.interaction.scroll().revision();
        let display = layout(&mut self.session, &offsets);
        let frame = PresentedFrame::new(self.session.generation(), 1.0, display.nodes);
        drop(
            self.interaction
                .presented(Arc::new(frame), revision, &offsets, self.page),
        );
    }

    fn node(&self, id: &str) -> NodeSnapshot {
        node(&self.interaction.frame().unwrap().nodes, id).clone()
    }

    fn offset(&self, id: &str) -> f32 {
        let region = self.node(id).scroll.unwrap().id;
        self.interaction.scroll().offset(&region)
    }

    fn mouse(&mut self, phase: PointerPhase, [x, y]: [f32; 2]) {
        let event = Pointer {
            phase,
            kind: PointerKind::Mouse,
            x,
            y,
            slop: 4.0,
            ..Default::default()
        };
        self.interaction.pointer(event, self.page);
        self.run();
    }

    /// Run what the policy dispatched on the session as the host does, then present.
    fn run(&mut self) {
        for dispatch in self.interaction.take_dispatch() {
            match dispatch {
                Dispatch::DragSelectText {
                    commit,
                    identity,
                    from,
                    to,
                    fresh,
                } => {
                    if fresh || !self.session.extend_text_selection(1, to).unwrap() {
                        self.session
                            .drag_select_text(commit, &identity, from, to)
                            .unwrap();
                    }
                }
                Dispatch::ExtendTextSelection {
                    which,
                    point,
                    region,
                    offset,
                } => {
                    self.session
                        .extend_text_selection_scrolled(usize::from(which), point, &region, offset)
                        .unwrap();
                }
                _ => {}
            }
        }
        self.present();
    }

    /// Step the edge scroll `count` times, 16 ms apart; false once it stopped.
    fn step(&mut self, count: u32) -> bool {
        for at in 0..count {
            let (_, more) = self
                .interaction
                .selection_scroll_step(Duration::from_millis(16) * at);
            self.run();
            if !more {
                return false;
            }
        }
        true
    }
}

#[test]
fn a_mouse_drag_past_a_scrolls_edge_scrolls_it_and_selects_what_comes_in() {
    let mut rig = Rig::new();
    let a1 = rig.node("a1");
    let top = rig.node("top").visible_bounds;
    rig.mouse(PointerPhase::Down, at(&a1, 0.0));
    rig.mouse(PointerPhase::Move, at(&a1, 4.0));
    assert_eq!(rig.session.selected_text().as_deref(), Some("a1 w"));
    // Past the upper scroll's bottom, over the lower scroll: the upper one scrolls on.
    let below = [40.0, top[1] + top[3] + 30.0];
    rig.mouse(PointerPhase::Move, below);
    assert!(
        !rig.session.selected_text().unwrap().contains('b'),
        "the drag stays in its scroll while that can move: {:?}",
        rig.session.selected_text()
    );
    assert!(rig.step(4));
    let scrolled = rig.offset("top");
    assert!(scrolled > 50.0, "the scroll moved on: {scrolled}");
    let selected = rig.session.selected_text().unwrap();
    assert!(selected.starts_with("a1 word\n"), "{selected}");
    assert!(
        selected.contains("a7"),
        "the end follows the content: {selected}"
    );
    assert!(!selected.contains('b'), "{selected}");
    // At the scroll's end the stepping stops, and the drag goes on into the lower scroll.
    assert!(!rig.step(100));
    assert_eq!(rig.offset("top"), 100.0);
    rig.mouse(PointerPhase::Move, [below[0], below[1] + 1.0]);
    assert!(rig.session.selected_text().unwrap().contains("b1"));
    rig.mouse(PointerPhase::Up, below);
    assert!(!rig.interaction.selection_scrolling() || !rig.step(1));
}

/// Hold the focus handle of a word selected in `a2` at `inset` above the upper scroll's
/// bottom for `steps` steps; how far the scroll moved.
fn held_handle(inset: f32, steps: u32) -> (f32, String) {
    let mut rig = Rig::new();
    let a2 = rig.node("a2");
    assert!(
        rig.session
            .select_text(rig.session.generation(), &a2.identity, at(&a2, 4.0))
            .unwrap()
    );
    rig.present();
    let top = rig.node("top").visible_bounds;
    rig.interaction
        .text_handle_moved(1, [40.0, top[1] + top[3] - inset]);
    rig.step(steps);
    let moved = rig.offset("top");
    rig.interaction.text_handle_released();
    assert!(!rig.step(1), "a released handle stops the scroll");
    (moved, rig.session.selected_text().unwrap())
}

#[test]
fn a_handle_held_at_a_scrolls_edge_scrolls_it_faster_the_closer_it_is() {
    let (deep, selected) = held_handle(2.0, 6);
    let (shallow, _) = held_handle(15.0, 6);
    let (away, _) = held_handle(40.0, 6);
    assert!(deep > shallow && shallow > 0.0, "{deep} vs {shallow}");
    assert_eq!(away, 0.0);
    // The focus end follows the lines the scroll brings in.
    assert!(selected.starts_with("word\na3 word\n"), "{selected}");
}
