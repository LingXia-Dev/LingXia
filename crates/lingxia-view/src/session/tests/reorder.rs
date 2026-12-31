//! `onReorder` end to end: a lifted child follows the finger while its siblings make room, the
//! drop reaches the page once the child lands, and the page's new order replaces the offsets.
use crate::ViewSession;
use crate::interaction::frame::PresentedFrame;
use crate::interaction::view::{
    AccessibilityAction, Dispatch, Effect, Key, Pointer, PointerKind, PointerPhase, ViewInteraction,
};
use crate::scene::node::ReorderSnapshot;
use crate::semantics::projection::{Action, Role};
use crate::session::lifecycle::PageTicket;
use crate::session::tests::source;
use std::sync::Arc;
use std::time::Duration;

/// Three 40-high rows, each with a grip at its end; a drop reorders them. With `scroll`, a
/// 100-high scroll holds six rows.
fn page(scroll: bool) -> ViewSession {
    let (tag, keys, height) = if scroll {
        ("scroll", "['a','b','c','d','e','f']", ",height:100")
    } else {
        ("view", "['a','b','c']", "")
    };
    let module = source(&format!(
        "function render(){{const order=useLocal({keys});\
         return h('page',{{}},\
           h('{tag}',{{'data-testid':'list',onReorder(e){{const next=order.value.slice();const [m]=next.splice(e.fromIndex,1);next.splice(e.toIndex,0,m);order.set(next)}},style:{{width:100{height}}}}},\
             order.value.map(k=>h('view',{{key:k,'data-testid':'row-'+k,style:{{height:40,width:100,flexDirection:'row'}}}},\
               h('text',{{style:{{width:60}}}},k),\
               h('view',{{reorderHandle:true,'aria-label':'Reorder '+k,'data-testid':'grip-'+k,style:{{width:20,height:20}}}})))),\
           h('text',{{'data-testid':'order'}},order.value.join('')))}}"
    ));
    ViewSession::new(&module).unwrap()
}

struct Rig {
    session: ViewSession,
    interaction: ViewInteraction,
    page: PageTicket,
}

/// Forty 40-high rows in a 200-high `<List>`, each with a grip; a drop reorders the items. The
/// rows named in `fixed` are `reorderFixed`, without a grip; `more` appends ten rows.
fn list_page(fixed: &str) -> ViewSession {
    let module = source(&format!(
        "function render(){{const order=useLocal(Array.from({{length:40}},(_,i)=>'r'+i));const fixed=[{fixed}];\
         return h('page',{{}},\
           h(List,{{'data-testid':'list',items:order.value,getKey:k=>k,style:{{width:100,height:200}},\
             onReorder(e){{const next=order.value.slice();const [m]=next.splice(e.fromIndex,1);next.splice(e.toIndex,0,m);order.set(next)}},\
             renderItem:k=>fixed.includes(k)?h('view',{{reorderFixed:true,'data-testid':'row-'+k,style:{{height:40,width:100}}}},h('text',{{}},k)):\
               h('view',{{'data-testid':'row-'+k,style:{{height:40,width:100,flexDirection:'row'}}}},\
               h('text',{{style:{{width:60}}}},k),\
               h('view',{{reorderHandle:true,'aria-label':'Reorder '+k,'data-testid':'grip-'+k,style:{{width:20,height:20}}}}))}}),\
           h('button',{{'data-testid':'more',onClick(){{const n=order.value.length;order.set([...order.value,...Array.from({{length:10}},(_,i)=>'r'+(n+i))])}}}},'More'),\
           h('text',{{'data-testid':'order'}},order.value.join(',')))}}"
    ));
    ViewSession::new(&module).unwrap()
}

impl Rig {
    fn new(scroll: bool) -> Self {
        Self::with(page(scroll))
    }

    fn with(session: ViewSession) -> Self {
        let mut rig = Self {
            session,
            interaction: ViewInteraction::default(),
            page: PageTicket::new(1),
        };
        rig.present();
        rig
    }

    /// Lay out with the interaction's offsets and show the frame to it.
    fn present(&mut self) {
        self.session.set_pinned_rows(self.interaction.pinned_rows());
        let offsets = self.interaction.offsets();
        let revision = self.interaction.scroll().revision();
        let display = self
            .session
            .prepare_native(100, 400, 1.0, true, Some(&offsets), Ok)
            .unwrap();
        let frame = PresentedFrame::new(self.session.generation(), 1.0, display.nodes);
        let presented = self
            .interaction
            .presented(Arc::new(frame), revision, &offsets, self.page);
        drop(presented);
    }

    fn frame(&self) -> &PresentedFrame {
        self.interaction.frame().unwrap()
    }

    fn node(&self, id: &str) -> &crate::scene::node::NodeSnapshot {
        self.frame().nodes.iter().find(|n| n.test_id == id).unwrap()
    }

    fn pointer(&mut self, phase: PointerPhase, kind: PointerKind, y: f32) -> Vec<Effect> {
        let event = Pointer {
            phase,
            kind,
            x: 30.0,
            y,
            ..Default::default()
        };
        self.interaction.pointer(event, self.page).1
    }

    fn offset(&self, id: &str) -> f32 {
        let identity = self.node(id).identity.to_string();
        self.interaction
            .offsets()
            .get(&ReorderSnapshot::key(&identity))
            .copied()
            .unwrap_or(0.0)
    }

    /// Run the host's steps until nothing is left or `limit` passes, `dt` apart.
    fn step(&mut self, from: Duration, dt: Duration, count: u32) -> Vec<Dispatch> {
        let mut dispatches = Vec::new();
        for at in 0..count {
            let (effects, more) = self.interaction.reorder_step(from + dt * at, false);
            if effects.contains(&Effect::Dispatch) {
                dispatches.extend(self.interaction.take_dispatch());
            }
            if !more {
                break;
            }
        }
        dispatches
    }

    /// Deliver a drop to the session the way the host does, then show its next frame.
    fn deliver(&mut self, dispatch: Dispatch) {
        let Dispatch::Reorder {
            commit,
            handle,
            identity,
            order,
            payload,
        } = dispatch
        else {
            panic!("not a reorder: {dispatch:?}");
        };
        assert!(
            self.session
                .reorder_event(commit, handle, &identity, &order, &payload)
                .unwrap()
        );
        self.present();
    }

    fn order(&self) -> String {
        self.node("order").text.clone()
    }

    /// The built `<List>` row at item index `row`.
    fn row(&self, row: u32) -> Option<&crate::scene::node::NodeSnapshot> {
        let frame = self.frame();
        frame.nodes[frame.index_of(&self.node("list").identity)?]
            .reorder
            .as_ref()?
            .items
            .iter()
            .map(|item| &frame.nodes[*item])
            .find(|node| node.list_row == Some(row))
    }
}

#[test]
fn the_container_publishes_its_children_its_axis_and_its_handles() {
    let rig = Rig::new(false);
    let list = rig.node("list");
    let reorder = list.reorder.as_ref().unwrap();
    assert_eq!(reorder.axis, crate::scene::node::ScrollAxis::Vertical);
    let rows: Vec<&str> = reorder
        .items
        .iter()
        .map(|index| rig.frame().nodes[*index].test_id.as_str())
        .collect();
    assert_eq!(rows, ["row-a", "row-b", "row-c"]);
    assert!(rig.node("grip-b").reorder_handle);
}

#[test]
fn a_long_press_lifts_a_row_the_others_make_room_and_the_drop_lands_before_the_page_hears_it() {
    let mut rig = Rig::new(false);
    let effects = rig.pointer(PointerPhase::Down, PointerKind::Touch, 20.0);
    assert!(
        effects.contains(&Effect::ArmLongPress),
        "a touch on a row arms the lift"
    );
    let lifted = rig.interaction.long_press();
    assert!(
        lifted.contains(&Effect::Haptic {
            pulse: crate::interaction::view::HapticKind::Selection
        }) && lifted.contains(&Effect::Redraw)
    );
    rig.pointer(PointerPhase::Move, PointerKind::Touch, 110.0);
    assert_eq!(
        rig.offset("row-a"),
        90.0,
        "the lifted row follows the finger"
    );
    rig.step(Duration::ZERO, Duration::from_millis(16), 30);
    assert_eq!(
        (rig.offset("row-b"), rig.offset("row-c")),
        (-40.0, -40.0),
        "its siblings move up into its room"
    );
    rig.present();
    // Drawn over its siblings while lifted.
    assert!(rig.node("row-a").order > rig.node("row-c").order);
    assert_eq!(rig.node("row-a").bounds[1], 90.0);
    rig.pointer(PointerPhase::Up, PointerKind::Touch, 110.0);
    assert!(
        rig.interaction.take_dispatch().is_empty(),
        "nothing is reported before the row lands"
    );
    let dispatches = rig.step(Duration::from_secs(1), Duration::from_millis(16), 60);
    assert_eq!(rig.offset("row-a"), 80.0, "it lands in the last place");
    assert_eq!(dispatches.len(), 1);
    rig.deliver(dispatches.into_iter().next().unwrap());
    assert_eq!(rig.order(), "bca");
    assert!(
        !rig.interaction
            .offsets()
            .keys()
            .any(|key| key.starts_with("reorder")),
        "the new order places the rows; the offsets are gone"
    );
    assert!(!rig.interaction.reordering());
}

#[test]
fn a_pen_returns_the_fingers_lifted_row_then_lifts_its_own_by_holding() {
    let mut rig = Rig::new(false);
    rig.pointer(PointerPhase::Down, PointerKind::Touch, 20.0);
    rig.interaction.long_press();
    rig.pointer(PointerPhase::Move, PointerKind::Touch, 110.0);
    rig.step(Duration::ZERO, Duration::from_millis(16), 30);
    assert_eq!(rig.offset("row-a"), 90.0);
    let pen = Pointer {
        id: 2,
        kind: PointerKind::Pen,
        x: 30.0,
        y: 60.0,
        ..Pointer::default()
    };
    let (_, effects) = rig.interaction.pointer(pen, rig.page);
    rig.pointer(PointerPhase::Up, PointerKind::Touch, 110.0);
    let drops = rig.step(Duration::from_millis(480), Duration::from_millis(16), 60);
    assert!(drops.is_empty() && rig.interaction.take_dispatch().is_empty());
    assert!(!rig.interaction.reordering());
    assert_eq!((rig.offset("row-a"), rig.offset("row-b")), (0.0, 0.0));

    assert!(effects.contains(&Effect::ArmLongPress));
    rig.interaction.long_press();
    rig.interaction.pointer(
        Pointer {
            phase: PointerPhase::Move,
            y: 20.0,
            ..pen
        },
        rig.page,
    );
    assert_eq!(rig.offset("row-b"), -40.0);
}

#[test]
fn a_mouse_lifts_only_by_the_handle_and_a_cancel_puts_the_row_back() {
    let mut rig = Rig::new(false);
    let effects = rig.pointer(PointerPhase::Down, PointerKind::Mouse, 20.0);
    assert!(!effects.contains(&Effect::ArmLongPress));
    rig.pointer(PointerPhase::Move, PointerKind::Mouse, 60.0);
    rig.pointer(PointerPhase::Up, PointerKind::Mouse, 60.0);
    assert!(
        !rig.interaction.reordering(),
        "a row without its grip does not lift"
    );
    // The grip of row b sits at x 60..80, y 40..60.
    let grip = |y: f32| Pointer {
        phase: PointerPhase::Down,
        kind: PointerKind::Mouse,
        x: 70.0,
        y,
        ..Default::default()
    };
    rig.interaction.pointer(grip(50.0), rig.page);
    rig.interaction.pointer(
        Pointer {
            phase: PointerPhase::Move,
            ..grip(20.0)
        },
        rig.page,
    );
    assert!(
        rig.interaction.reordering(),
        "a moved grip lifts its row at once"
    );
    assert_eq!(rig.offset("row-b"), -30.0);
    rig.interaction.pointer(
        Pointer {
            phase: PointerPhase::Cancel,
            ..grip(20.0)
        },
        rig.page,
    );
    let dispatches = rig.step(Duration::ZERO, Duration::from_millis(16), 60);
    assert!(dispatches.is_empty(), "a cancelled lift reports nothing");
    assert_eq!((rig.offset("row-a"), rig.offset("row-b")), (0.0, 0.0));
    assert!(!rig.interaction.reordering());
}

#[test]
fn a_new_layout_during_the_hold_still_lifts_the_row() {
    let mut rig = Rig::new(false);
    rig.pointer(PointerPhase::Down, PointerKind::Touch, 60.0);
    // The page re-renders under the finger (a clock ticking beside the list).
    let mut nodes = (*rig.frame().nodes).clone();
    let label = nodes.iter().position(|n| n.test_id == "order").unwrap();
    nodes[label].text = "abc!".into();
    let offsets = rig.interaction.offsets();
    let revision = rig.interaction.scroll().revision();
    let frame = PresentedFrame::new(rig.session.generation(), 1.0, nodes);
    let effects = rig
        .interaction
        .presented(Arc::new(frame), revision, &offsets, rig.page)
        .effects;
    assert!(
        !effects.contains(&Effect::CancelLongPress),
        "the lift's timer keeps running: {effects:?}"
    );
    let lifted = rig.interaction.long_press();
    assert!(
        lifted.contains(&Effect::Haptic {
            pulse: crate::interaction::view::HapticKind::Selection
        }),
        "{lifted:?}"
    );
    rig.pointer(PointerPhase::Move, PointerKind::Touch, 140.0);
    rig.pointer(PointerPhase::Up, PointerKind::Touch, 140.0);
    let dispatches = rig.step(Duration::from_secs(2), Duration::from_millis(16), 60);
    let Some(Dispatch::Reorder { payload, .. }) = dispatches.first() else {
        panic!("no drop: {dispatches:?}");
    };
    let drop: serde_json::Value = serde_json::from_str(payload).unwrap();
    assert_eq!(
        (drop["fromIndex"].as_u64(), drop["toIndex"].as_u64()),
        (Some(1), Some(2))
    );
}

#[test]
fn near_the_scrolls_edge_the_lifted_row_scrolls_it_and_its_place_follows() {
    let mut rig = Rig::new(true);
    let region = rig.node("list").scroll.as_ref().unwrap().id.clone();
    rig.pointer(PointerPhase::Down, PointerKind::Touch, 20.0);
    rig.interaction.long_press();
    rig.pointer(PointerPhase::Move, PointerKind::Touch, 95.0);
    rig.step(Duration::ZERO, Duration::from_millis(16), 20);
    let scrolled = rig.interaction.scroll().offset(&region);
    assert!(scrolled > 50.0, "the scroll moved on: {scrolled}");
    rig.present();
    // The row stays under the finger while the content scrolls beneath it.
    assert!((rig.node("row-a").bounds[1] - 75.0).abs() < 0.5);
    rig.pointer(PointerPhase::Up, PointerKind::Touch, 95.0);
    let dispatches = rig.step(Duration::from_secs(2), Duration::from_millis(16), 60);
    let Some(Dispatch::Reorder { payload, .. }) = dispatches.first() else {
        panic!("no drop: {dispatches:?}");
    };
    let drop: serde_json::Value = serde_json::from_str(payload).unwrap();
    assert_eq!(drop["fromIndex"], 0);
    assert!(drop["toIndex"].as_u64().unwrap() >= 2, "{drop}");
}

#[test]
fn a_focused_handle_moves_its_row_with_arrows_home_and_end() {
    let mut rig = Rig::new(false);
    let (_, effects) = rig.interaction.key(Key::Tab, false, false, rig.page);
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::FocusRing { node, .. } if rig.frame().nodes[*node].test_id == "grip-a")),
        "the grip is a Tab stop: {effects:?}"
    );
    let (consumed, _) = rig.interaction.key(Key::Up, false, false, rig.page);
    assert!(
        consumed,
        "the first row cannot go up, but the key is the grip's"
    );
    assert!(rig.interaction.take_dispatch().is_empty());
    rig.interaction.key(Key::Down, false, false, rig.page);
    let dispatch = rig.interaction.take_dispatch().pop().unwrap();
    // A second press before a frame shows the new order would count places in the old one.
    rig.interaction.key(Key::Down, false, false, rig.page);
    assert!(rig.interaction.take_dispatch().is_empty());
    rig.deliver(dispatch);
    assert_eq!(rig.order(), "bac");
    // Focus followed the grip to its new place.
    rig.interaction.key(Key::End, false, false, rig.page);
    let dispatch = rig.interaction.take_dispatch().pop().unwrap();
    rig.deliver(dispatch);
    assert_eq!(rig.order(), "bca");
}

#[test]
fn a_move_the_page_refuses_does_not_hold_the_keys() {
    let mut rig = Rig::new(false);
    rig.interaction.key(Key::Tab, false, false, rig.page);
    rig.interaction.key(Key::Down, false, false, rig.page);
    // The handler declines: no commit follows.
    assert_eq!(rig.interaction.take_dispatch().len(), 1);
    std::thread::sleep(Duration::from_millis(450));
    rig.interaction.key(Key::Down, false, false, rig.page);
    let dispatch = rig.interaction.take_dispatch().pop();
    assert!(
        dispatch.is_some(),
        "the next move is sent once the wait ends"
    );
    rig.deliver(dispatch.unwrap());
    assert_eq!(rig.order(), "bac");
}

#[test]
fn a_screen_reader_meets_the_handle_as_a_button_with_move_actions() {
    let mut rig = Rig::new(false);
    let projection = rig.interaction.semantics().unwrap();
    let grip = |id: &str| {
        let index = rig
            .frame()
            .nodes
            .iter()
            .position(|n| n.test_id == id)
            .unwrap();
        projection.ids.id(index).unwrap()
    };
    let first = projection.node(grip("grip-a")).unwrap();
    assert_eq!(
        (first.role, first.name.as_str()),
        (Role::Button, "Reorder a")
    );
    assert!(first.actions.contains(&Action::MoveForward));
    assert!(!first.actions.contains(&Action::MoveBackward));
    let middle = projection.node(grip("grip-b")).unwrap();
    assert!(
        middle.actions.contains(&Action::MoveBackward)
            && middle.actions.contains(&Action::MoveForward)
    );
    let last = projection.node(grip("grip-c")).unwrap();
    assert!(!last.actions.contains(&Action::MoveForward));
    let id = grip("grip-c");
    let (handled, _) =
        rig.interaction
            .accessibility(id, AccessibilityAction::MoveBackward, rig.page);
    assert!(handled);
    let dispatch = rig.interaction.take_dispatch().pop().unwrap();
    rig.deliver(dispatch);
    assert_eq!(rig.order(), "acb");
}

#[test]
fn a_drop_for_a_superseded_frame_runs_only_while_the_children_stand_as_it_counted() {
    let mut session = page(false);
    let display = session
        .prepare_native(100, 400, 1.0, true, None, Ok)
        .unwrap();
    let list = display.nodes.iter().find(|n| n.test_id == "list").unwrap();
    let (identity, handle) = (
        list.identity.to_string(),
        list.reorder.as_ref().unwrap().handle,
    );
    let order: Vec<String> = list
        .reorder
        .as_ref()
        .unwrap()
        .items
        .iter()
        .map(|item| display.nodes[*item].identity.to_string())
        .collect();
    let old = session.generation();
    let text = |session: &mut ViewSession| {
        let display = session
            .prepare_native(100, 400, 1.0, true, None, Ok)
            .unwrap();
        display
            .nodes
            .iter()
            .find(|n| n.test_id == "order")
            .unwrap()
            .text
            .clone()
    };
    let drop = r#"{"fromIndex":0,"toIndex":2}"#;
    // A first drop lands; a second for the same, now superseded, frame counts places in an
    // order that is gone: it would move other rows.
    assert!(
        session
            .reorder_event(old, handle, &identity, &order, drop)
            .unwrap()
    );
    assert_eq!(text(&mut session), "bca");
    assert!(
        !session
            .reorder_event(old, handle, &identity, &order, drop)
            .unwrap()
    );
    assert_eq!(text(&mut session), "bca");
}

#[test]
fn a_list_row_dragged_past_the_rows_built_scrolls_the_list_and_drops_by_item_index() {
    let mut rig = Rig::with(list_page(""));
    let list = rig.node("list").reorder.clone().unwrap();
    assert_eq!(list.rows, Some(40));
    assert!(list.items.len() < 40, "only rows near the screen are built");
    let region = rig.node("list").scroll.as_ref().unwrap().id.clone();
    rig.pointer(PointerPhase::Down, PointerKind::Touch, 20.0);
    assert!(rig.interaction.long_press().contains(&Effect::Haptic {
        pulse: crate::interaction::view::HapticKind::Selection
    }));
    // Held in the list's bottom edge band: it scrolls on while the finger stays.
    rig.pointer(PointerPhase::Move, PointerKind::Touch, 195.0);
    let start = Duration::from_secs(1);
    for at in 0..120 {
        rig.interaction
            .reorder_step(start + Duration::from_millis(16 * at), false);
        rig.present();
    }
    let scrolled = rig.interaction.scroll().offset(&region);
    assert!(scrolled > 800.0, "the list scrolled on: {scrolled}");
    // Out of the band the scroll stops and the rows passed settle.
    rig.pointer(PointerPhase::Move, PointerKind::Touch, 100.0);
    for at in 0..30 {
        rig.interaction.reorder_step(
            Duration::from_secs(3) + Duration::from_millis(16 * at),
            false,
        );
        rig.present();
    }
    assert!(rig.row(1).is_none(), "the rows it left are no longer built");
    let lifted = rig.row(0).expect("the lifted row stays built");
    assert!(
        (lifted.bounds[1] - 80.0).abs() < 0.5,
        "it stays under the finger: {:?}",
        lifted.bounds
    );
    // The rows built stand at their own places, the rows between them and the kept row as one
    // spacer.
    let offset = rig.node("list").scroll.as_ref().unwrap().offset;
    let shown = rig.row(place_shown(&rig)).unwrap();
    let moved = rig
        .interaction
        .offsets()
        .get(&ReorderSnapshot::key(&shown.identity))
        .copied()
        .unwrap_or(0.0);
    assert!(
        (shown.bounds[1] + offset - moved - shown.list_row.unwrap() as f32 * 40.0).abs() < 0.5,
        "{:?} at offset {offset}",
        shown.bounds
    );
    let place = rig.interaction.reorder_target().unwrap();
    assert!(place > 20, "its place counts the rows passed: {place}");
    // The rows it passed that are built moved up into its room.
    let passed = rig.row(place as u32).unwrap().identity.to_string();
    assert_eq!(
        rig.interaction
            .offsets()
            .get(&ReorderSnapshot::key(&passed))
            .copied(),
        Some(-40.0)
    );
    rig.pointer(PointerPhase::Up, PointerKind::Touch, 100.0);
    let mut dispatches = Vec::new();
    for at in 0..60 {
        let (effects, _) = rig.interaction.reorder_step(
            Duration::from_secs(5) + Duration::from_millis(16 * at),
            false,
        );
        if effects.contains(&Effect::Dispatch) {
            dispatches.extend(rig.interaction.take_dispatch());
        }
        rig.present();
    }
    assert_eq!(dispatches.len(), 1);
    let Some(Dispatch::Reorder { payload, .. }) = dispatches.first() else {
        panic!("no drop: {dispatches:?}");
    };
    let drop: serde_json::Value = serde_json::from_str(payload).unwrap();
    assert_eq!(
        (drop["fromIndex"].as_u64(), drop["toIndex"].as_u64()),
        (Some(0), Some(place as u64))
    );
    rig.deliver(dispatches.pop().unwrap());
    let order = rig.order();
    let order: Vec<&str> = order.split(',').collect();
    assert_eq!((order[0], order[place]), ("r1", "r0"));
    rig.present();
    assert!(!rig.interaction.reordering());
    assert!(
        !rig.interaction
            .offsets()
            .keys()
            .any(|key| key.starts_with("reorder")),
        "the new order places the rows; the offsets and the kept row are gone"
    );
    assert!(rig.row(0).is_none(), "row 0 is off screen again, unbuilt");
}

/// A row built at the window's start.
fn place_shown(rig: &Rig) -> u32 {
    let list = rig.node("list").reorder.as_ref().unwrap();
    list.items
        .iter()
        .filter_map(|item| rig.frame().nodes[*item].list_row)
        .filter(|row| *row > 0)
        .min()
        .unwrap()
}

#[test]
fn a_list_rows_grip_moves_it_by_item_index_to_the_end_of_the_items() {
    let mut rig = Rig::with(list_page(""));
    rig.interaction.key(Key::Tab, false, false, rig.page);
    rig.interaction.key(Key::Down, false, false, rig.page);
    let dispatch = rig.interaction.take_dispatch().pop().unwrap();
    rig.deliver(dispatch);
    assert!(rig.order().starts_with("r1,r0,r2"), "{}", rig.order());
    // The last row built still offers Move later: the list goes on past it.
    let projection = rig.interaction.semantics().unwrap();
    let last = rig.node("list").reorder.as_ref().unwrap().items.len() - 1;
    let grip = rig
        .frame()
        .nodes
        .iter()
        .position(|n| n.test_id == format!("grip-r{last}"))
        .unwrap();
    let node = projection.node(projection.ids.id(grip).unwrap()).unwrap();
    assert!(node.actions.contains(&Action::MoveForward));
    rig.interaction.key(Key::End, false, false, rig.page);
    assert!(
        rig.interaction.take_dispatch().is_empty(),
        "the last row is built first, to see whether it is a wall"
    );
    rig.present();
    let dispatch = rig.interaction.take_dispatch().pop().unwrap();
    let Dispatch::Reorder { payload, .. } = &dispatch else {
        panic!("not a reorder: {dispatch:?}");
    };
    assert_eq!(payload, r#"{"fromIndex":1,"toIndex":39}"#);
    rig.deliver(dispatch);
    assert!(rig.order().ends_with(",r39,r0"), "{}", rig.order());
    // The moved row is scrolled into view and its grip keeps focus.
    rig.present();
    rig.present();
    let grip = rig.node("grip-r0");
    assert!(grip.visible_bounds[3] > 0.0, "{:?}", grip.visible_bounds);
    let focused = rig.interaction.keyboard_focus().unwrap();
    assert_eq!(rig.frame().nodes[focused].test_id, "grip-r0");
    assert_eq!(
        rig.row(39).map(|row| row.identity.contains("r0")),
        Some(true)
    );
}

#[test]
fn a_moved_row_in_a_scroll_is_revealed_and_its_grip_keeps_focus() {
    let mut rig = Rig::new(true);
    let region = rig.node("list").scroll.as_ref().unwrap().id.clone();
    rig.interaction.key(Key::Tab, false, false, rig.page);
    rig.interaction.key(Key::End, false, false, rig.page);
    let dispatch = rig.interaction.take_dispatch().pop().unwrap();
    rig.deliver(dispatch);
    assert_eq!(rig.order(), "bcdefa");
    assert!(
        rig.interaction.scroll().offset(&region) > 100.0,
        "the scroll moved to the row at its end"
    );
    rig.present();
    let focused = rig.interaction.keyboard_focus().unwrap();
    assert_eq!(rig.frame().nodes[focused].test_id, "grip-a");
    assert!(rig.node("grip-a").visible_bounds[3] > 0.0);
}

#[test]
fn a_reader_move_keeps_the_reader_on_the_grip() {
    let mut rig = Rig::with(list_page(""));
    let grip = |rig: &Rig, id: &str| {
        let index = rig
            .frame()
            .nodes
            .iter()
            .position(|n| n.test_id == id)
            .unwrap();
        rig.interaction.semantics().unwrap().ids.id(index).unwrap()
    };
    let id = grip(&rig, "grip-r1");
    let (handled, _) =
        rig.interaction
            .accessibility(id, AccessibilityAction::MoveForward, rig.page);
    assert!(handled);
    let dispatch = rig.interaction.take_dispatch().pop().unwrap();
    rig.deliver(dispatch);
    assert!(rig.order().starts_with("r0,r2,r1"), "{}", rig.order());
    assert_eq!(
        rig.interaction.accessibility_focus(),
        Some(grip(&rig, "grip-r1"))
    );
}

#[test]
fn a_drag_survives_rows_loaded_at_the_end_and_its_drop_lands() {
    let mut rig = Rig::with(list_page(""));
    let region = rig.node("list").scroll.as_ref().unwrap().id.clone();
    rig.pointer(PointerPhase::Down, PointerKind::Touch, 20.0);
    rig.interaction.long_press();
    rig.pointer(PointerPhase::Move, PointerKind::Touch, 195.0);
    for at in 0..200 {
        rig.interaction.reorder_step(
            Duration::from_secs(1) + Duration::from_millis(16 * at),
            false,
        );
        rig.present();
    }
    let end = rig.interaction.scroll().offset(&region);
    assert!(end > 1350.0, "at the end: {end}");
    // More rows arrive, as an end-of-list load brings them.
    let more = rig.node("more").on_click.unwrap();
    assert!(rig.session.click(rig.session.generation(), more).unwrap());
    rig.present();
    assert_eq!(rig.node("list").reorder.as_ref().unwrap().rows, Some(50));
    assert!(rig.interaction.reordering(), "the lift goes on");
    rig.pointer(PointerPhase::Move, PointerKind::Touch, 100.0);
    for at in 0..30 {
        rig.interaction.reorder_step(
            Duration::from_secs(5) + Duration::from_millis(16 * at),
            false,
        );
        rig.present();
    }
    let place = rig.interaction.reorder_target().unwrap();
    rig.pointer(PointerPhase::Up, PointerKind::Touch, 100.0);
    let mut dispatches = Vec::new();
    for at in 0..60 {
        let (effects, _) = rig.interaction.reorder_step(
            Duration::from_secs(8) + Duration::from_millis(16 * at),
            false,
        );
        if effects.contains(&Effect::Dispatch) {
            dispatches.extend(rig.interaction.take_dispatch());
        }
        rig.present();
    }
    assert_eq!(dispatches.len(), 1, "the drop lands");
    rig.deliver(dispatches.pop().unwrap());
    let order = rig.order();
    let order: Vec<&str> = order.split(',').collect();
    assert_eq!((order.len(), order[place]), (50, "r0"));
}

#[test]
fn a_fixed_row_never_lifts_and_no_row_crosses_it() {
    // In a `<view>`: c is fixed; a dragged past it stops before it.
    let module = source(
        "function render(){const order=useLocal(['a','b','c','d']);\
         return h('page',{},\
           h('view',{'data-testid':'list',onReorder(e){const next=order.value.slice();const [m]=next.splice(e.fromIndex,1);next.splice(e.toIndex,0,m);order.set(next)},style:{width:100}},\
             order.value.map(k=>h('view',{key:k,reorderFixed:k==='c','data-testid':'row-'+k,style:{height:40,width:100,flexDirection:'row'}},\
               h('text',{style:{width:60}},k),\
               k==='c'?null:h('view',{reorderHandle:true,'aria-label':'Reorder '+k,'data-testid':'grip-'+k,style:{width:20,height:20}})))),\
           h('text',{'data-testid':'order'},order.value.join('')))}",
    );
    let mut rig = Rig::with(ViewSession::new(&module).unwrap());
    rig.pointer(PointerPhase::Down, PointerKind::Touch, 100.0);
    assert!(
        !rig.interaction.long_press().contains(&Effect::Haptic {
            pulse: crate::interaction::view::HapticKind::Selection
        }),
        "the fixed row does not lift"
    );
    rig.pointer(PointerPhase::Up, PointerKind::Touch, 100.0);
    rig.pointer(PointerPhase::Down, PointerKind::Touch, 20.0);
    rig.interaction.long_press();
    rig.pointer(PointerPhase::Move, PointerKind::Touch, 150.0);
    assert_eq!(
        rig.interaction.reorder_target(),
        Some(1),
        "it stops before c"
    );
    rig.pointer(PointerPhase::Up, PointerKind::Touch, 150.0);
    let dispatches = rig.step(Duration::ZERO, Duration::from_millis(16), 60);
    rig.deliver(dispatches.into_iter().next().unwrap());
    assert_eq!(rig.order(), "bacd");
    // Keys stop at the wall too: a, just before it, goes no further down, but up it goes.
    rig.interaction.key(Key::Tab, false, false, rig.page);
    let focused = rig.interaction.keyboard_focus().unwrap();
    assert_eq!(rig.frame().nodes[focused].test_id, "grip-a");
    rig.interaction.key(Key::End, false, false, rig.page);
    assert!(rig.interaction.take_dispatch().is_empty());
    rig.interaction.key(Key::Home, false, false, rig.page);
    let dispatch = rig.interaction.take_dispatch().pop().unwrap();
    rig.deliver(dispatch);
    assert_eq!(rig.order(), "abcd");
}

#[test]
fn a_fixed_row_in_a_scroll_bounds_the_moves_after_it() {
    let module = source(
        "function render(){const order=useLocal(['a','b','c','d','e','f']);\
         return h('page',{},\
           h('scroll',{'data-testid':'list',onReorder(e){const next=order.value.slice();const [m]=next.splice(e.fromIndex,1);next.splice(e.toIndex,0,m);order.set(next)},style:{width:100,height:100}},\
             order.value.map(k=>h('view',{key:k,reorderFixed:k==='a','data-testid':'row-'+k,style:{height:40,width:100,flexDirection:'row'}},\
               h('text',{style:{width:60}},k),\
               k==='a'?null:h('view',{reorderHandle:true,'aria-label':'Reorder '+k,'data-testid':'grip-'+k,style:{width:20,height:20}})))),\
           h('text',{'data-testid':'order'},order.value.join('')))}",
    );
    let mut rig = Rig::with(ViewSession::new(&module).unwrap());
    rig.interaction.key(Key::Tab, false, false, rig.page);
    let (consumed, _) = rig.interaction.key(Key::Up, false, false, rig.page);
    assert!(consumed);
    assert!(
        rig.interaction.take_dispatch().is_empty(),
        "b cannot go above the fixed first row"
    );
    rig.interaction.key(Key::Home, false, false, rig.page);
    assert!(rig.interaction.take_dispatch().is_empty());
}

#[test]
fn a_lists_end_stops_before_a_fixed_last_row_it_had_to_build_to_see() {
    let mut rig = Rig::with(list_page("'r39'"));
    rig.interaction.key(Key::Tab, false, false, rig.page);
    rig.interaction.key(Key::End, false, false, rig.page);
    let mut dispatch = None;
    for _ in 0..4 {
        rig.present();
        if let Some(sent) = rig.interaction.take_dispatch().pop() {
            dispatch = Some(sent);
            break;
        }
    }
    let dispatch = dispatch.expect("the move is sent once the wall is seen");
    let Dispatch::Reorder { payload, .. } = &dispatch else {
        panic!("not a reorder: {dispatch:?}");
    };
    assert_eq!(payload, r#"{"fromIndex":0,"toIndex":38}"#);
    rig.deliver(dispatch);
    assert!(rig.order().ends_with(",r0,r39"), "{}", rig.order());
}

/// A keyboard can leave a list no height at all: the row being typed in stays built, else its
/// field goes, the keyboard with it, and the height comes back.
#[test]
fn a_pinned_row_stays_built_in_a_list_without_height() {
    let module = source(
        "function render(){return h('page',{},\
           h('view',{style:{height:100}}),\
           h(List,{'data-testid':'list',items:Array.from({length:40},(_,i)=>'r'+i),getKey:k=>k,\
             style:{flexGrow:1,flexBasis:0,minHeight:0},\
             renderItem:k=>h('input',{value:k,'aria-label':k,'data-testid':k,style:{height:40}})}))}",
    );
    let mut session = ViewSession::new(&module).unwrap();
    let mut rows = |pins: &[usize], height: u16| {
        let frame = session
            .prepare_native(100, 300, 1.0, true, None, Ok)
            .unwrap();
        let list = frame.nodes.iter().find(|node| node.test_id == "list");
        let list = list.unwrap().scroll.as_ref().unwrap().id.to_string();
        session.set_pinned_rows([(list, pins.to_vec())].into());
        let frame = session
            .prepare_native(100, height, 1.0, true, None, Ok)
            .unwrap();
        (frame.nodes.iter())
            .filter(|node| node.input.is_some())
            .map(|node| node.test_id.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(rows(&[3], 100), ["r3"]);
    assert_eq!(rows(&[3, 7], 100), ["r3", "r7"]);
    assert!(rows(&[3], 300).contains(&"r3".to_owned()));
}
