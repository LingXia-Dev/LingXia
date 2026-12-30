//! Static-text selection: long-press word, select-all, handles, copy, clearing.
use crate::ViewSession;

fn page(render: &str) -> ViewSession {
    ViewSession::new(&super::source(&format!(
        "function render(){{const t=useLocal('hello brave new world');return {render}}}"
    )))
    .unwrap()
}

fn node<'a>(display: &'a crate::DisplayList, id: &str) -> &'a crate::scene::node::NodeSnapshot {
    display.nodes.iter().find(|n| n.test_id == id).unwrap()
}

#[test]
fn long_press_selects_a_word_and_handles_extend_it() {
    let mut session = page(
        "h('view',{},h('text',{'data-testid':'p',style:{userSelect:'text',fontSize:16,width:300}},t.value),h('text',{'data-testid':'q'},'plain'))",
    );
    let display = session.layout(320, 200, 1.0).unwrap();
    let text = node(&display, "p");
    assert_eq!(text.selectable, Some("text"));
    assert_eq!(node(&display, "q").selectable, None);
    let identity = text.identity.clone();
    // A point inside "brave": about a third of the way along a 21-character line.
    let y = text.bounds[1] + text.bounds[3] / 2.0;
    let x = text.bounds[0] + 60.0;
    assert!(
        session
            .select_text(session.generation(), &identity, [x, y])
            .unwrap()
    );
    assert_eq!(session.selected_text().as_deref(), Some("brave"));
    let selected = session.layout(320, 200, 1.0).unwrap();
    let geometry = node(&selected, "p").text_selection.clone().unwrap();
    assert!(!geometry.selection.is_empty());
    assert_eq!(node(&selected, "p").selection_range, Some([6, 11]));
    // Dragging the focus handle to the end of the line extends the selection.
    let end = [text.bounds[0] + 290.0, y];
    assert!(session.move_text_selection(&identity, 1, end).unwrap());
    assert_eq!(session.selected_text().as_deref(), Some("brave new world"));
    assert!(session.clear_text_selection());
    assert_eq!(session.selected_text(), None);
    assert!(
        node(&session.layout(320, 200, 1.0).unwrap(), "p")
            .text_selection
            .is_none()
    );
}

#[test]
fn select_all_takes_the_whole_text_and_changes_drop_the_selection() {
    let mut session = page(
        "h('view',{},h('text',{'data-testid':'p',style:{userSelect:'all'}},t.value),h('button',{'data-testid':'b',onClick:()=>t.set('changed')},'Change'))",
    );
    let display = session.layout(320, 200, 1.0).unwrap();
    let text = node(&display, "p").clone();
    session
        .select_text(
            session.generation(),
            &text.identity,
            [text.bounds[0] + 1.0, text.bounds[1] + 1.0],
        )
        .unwrap();
    assert_eq!(
        session.selected_text().as_deref(),
        Some("hello brave new world")
    );
    let button = node(&session.layout(320, 200, 1.0).unwrap(), "b")
        .on_click
        .unwrap();
    session.click(session.generation(), button).unwrap();
    let changed = session.layout(320, 200, 1.0).unwrap();
    assert!(node(&changed, "p").text_selection.is_none());
    assert_eq!(session.selected_text(), None);
}

#[test]
fn selectable_text_projects_selection_actions() {
    use crate::interaction::frame::PresentedFrame;
    use crate::semantics::{
        ids::SemanticIds,
        projection::{Action, Projection},
    };
    let mut session = page("h('text',{'data-testid':'p',style:{userSelect:'text'}},t.value)");
    let display = session.layout(320, 200, 1.0).unwrap();
    let identity = display.nodes[0].identity.clone();
    session.set_text_selection(&identity, 0, 5).unwrap();
    assert_eq!(session.selected_text().as_deref(), Some("hello"));
    let display = session.layout(320, 200, 1.0).unwrap();
    let frame = PresentedFrame::new(
        crate::session::lifecycle::CommitTicket::new(1),
        1.0,
        display.nodes,
    );
    let mut ids = SemanticIds::default();
    ids.update(frame.nodes.iter().map(|n| n.identity.as_ref()));
    let semantic = Projection {
        frame: &frame,
        ids: &ids,
        keyboard_focus: None,
        inert: false,
        drags: None,
        obscured: [0.0; 4],
        touch_target: 0.0,
    }
    .node(ids.id(0).unwrap())
    .unwrap();
    assert!(
        semantic.actions.contains(&Action::Copy)
            && semantic.actions.contains(&Action::SetSelection)
    );
    assert_eq!(semantic.text_selection, Some([0, 5]));
}

#[test]
fn long_press_between_words_selects_the_nearest_word() {
    let mut session = page(
        "h('view',{},h('text',{'data-testid':'p',style:{userSelect:'text',whiteSpace:'pre',fontFamily:'monospace',fontSize:16,alignSelf:'flex-start'}},'ab        cd'))",
    );
    let display = session.layout(320, 200, 1.0).unwrap();
    let text = node(&display, "p");
    let identity = text.identity.clone();
    let y = text.bounds[1] + text.bounds[3] / 2.0;
    let advance = text.bounds[2] / 12.0;
    for (column, word) in [(3.0, "ab"), (8.5, "cd")] {
        let x = text.bounds[0] + advance * column;
        assert!(
            session
                .select_text(session.generation(), &identity, [x, y])
                .unwrap()
        );
        assert_eq!(
            session.selected_text().as_deref(),
            Some(word),
            "column {column}"
        );
    }
}

/// Every selectable text realizes, however many: one scrolled into view without a re-render
/// selects a word.
#[test]
fn a_selectable_far_down_a_long_page_selects_after_a_scroll() {
    let mut session = ViewSession::new(&super::source(
        "function render(){return h('scroll',{style:{height:200}},...Array.from({length:200},(_,i)=>h('text',{'data-testid':'p'+i,style:{userSelect:'text',fontSize:16,height:20}},'word'+i+' tail')))}",
    ))
    .unwrap();
    let display = session.layout(320, 200, 1.0).unwrap();
    let scroll = display.nodes[0].scroll.as_ref().unwrap().id.clone();
    let offsets = std::collections::HashMap::from([(scroll, 3000.0)]);
    let scrolled = session
        .prepare_native(320, 200, 1.0, false, Some(&offsets), Ok)
        .unwrap();
    let text = node(&scrolled, "p150").clone();
    assert_eq!(text.selectable, Some("text"));
    let y = text.bounds[1] + text.bounds[3] / 2.0;
    assert!((0.0..200.0).contains(&y), "on screen: {:?}", text.bounds);
    assert!(
        session
            .select_text(
                session.generation(),
                &text.identity,
                [text.bounds[0] + 8.0, y]
            )
            .unwrap()
    );
    assert_eq!(session.selected_text().as_deref(), Some("word150"));
}

/// Realizing selectables copies no paragraph: 2,000 of them take one layout per distinct text,
/// and eight times the paragraphs take about eight times the build.
#[test]
fn selectables_share_their_layouts_and_scale_linearly() {
    let page = |count: usize| {
        ViewSession::new(&super::source(&format!(
            "function render(){{return h('scroll',{{}},...Array.from({{length:{count}}},(_,i)=>h('text',{{style:{{userSelect:'text',fontSize:14}}}},'paragraph '+(i%10)+' of a long reader page')))}}"
        )))
        .unwrap()
    };
    let build = |count: usize| {
        let mut session = page(count);
        let started = std::time::Instant::now();
        let display = session.layout(320, 640, 1.0).unwrap();
        (started.elapsed(), display)
    };
    let (mut few, _) = build(250);
    let (mut many, display) = build(2000);
    // A pause of the machine only ever adds: the smallest of several is the work itself.
    for _ in 0..4 {
        few = few.min(build(250).0);
        many = many.min(build(2000).0);
    }
    let selectables: Vec<_> = display.retained.selectables.iter().flatten().collect();
    assert_eq!(selectables.len(), 2000, "no cap");
    let distinct: std::collections::HashSet<_> = selectables
        .iter()
        .map(|text| std::sync::Arc::as_ptr(&text.layout))
        .collect();
    assert!(
        distinct.len() <= 10,
        "{} layouts for 10 texts",
        distinct.len()
    );
    // Quadratic work would take 64 times as long; a busy or slowed core at most a few times 8.
    assert!(
        many.as_secs_f64() < few.as_secs_f64() * 32.0,
        "250: {few:?}, 2000: {many:?}"
    );
}

fn blocks() -> ViewSession {
    // Three selectable paragraphs in separate blocks, a plain text between the last two.
    let text = |id: &str, body: &str, select: bool| {
        format!(
            "h('text',{{'data-testid':'{id}',style:{{{}fontFamily:'monospace',fontSize:16,alignSelf:'flex-start'}}}},'{body}')",
            if select { "userSelect:'text'," } else { "" }
        )
    };
    ViewSession::new(&super::source(&format!(
        "function render(){{return h('view',{{}},h('view',{{}},{}),h('view',{{}},{},{}),{})}}",
        text("a", "alpha beta", true),
        text("b", "gamma delta", true),
        text("n", "plain", false),
        text("c", "epsilon zeta", true),
    )))
    .unwrap()
}

/// The point at a monospace column of a text's line.
fn middle(node: &crate::scene::node::NodeSnapshot, column: f32) -> [f32; 2] {
    let advance = node.bounds[2] / node.text.chars().count() as f32;
    [
        node.bounds[0] + advance * column,
        node.bounds[1] + node.bounds[3] / 2.0,
    ]
}

fn highlights(display: &crate::DisplayList) -> usize {
    let fill = display.retained.selection_fill;
    display
        .commands
        .iter()
        .filter(|paint| matches!(paint, crate::scene::paint::Paint::Rect { color, .. } if *color == fill))
        .count()
}

#[test]
fn a_handle_dragged_into_a_later_text_selects_every_text_between() {
    let mut session = blocks();
    let display = session.layout(320, 300, 1.0).unwrap();
    let (a, c) = (node(&display, "a").clone(), node(&display, "c").clone());
    assert!(
        session
            .select_text(session.generation(), &a.identity, middle(&a, 7.5))
            .unwrap()
    );
    assert_eq!(session.selected_text().as_deref(), Some("beta"));
    let unselected = highlights(&session.layout(320, 300, 1.0).unwrap());
    assert!(
        session
            .move_text_selection(&a.identity, 1, middle(&c, 2.0))
            .unwrap()
    );
    // The plain text between is skipped; paragraphs join with newlines.
    assert_eq!(
        session.selected_text().as_deref(),
        Some("beta\ngamma delta\nep")
    );
    let selected = session.layout(320, 300, 1.0).unwrap();
    let geometry = node(&selected, "a").text_selection.clone().unwrap();
    assert!(node(&selected, "b").text_selection.is_none());
    assert!(node(&selected, "c").text_selection.is_none());
    assert_eq!(node(&selected, "b").selection_range, Some([0, 11]));
    assert_eq!(node(&selected, "c").selection_range, Some([0, 2]));
    assert_eq!(node(&selected, "n").selection_range, None);
    // The caret handle sits in the last text; the content covers all three.
    assert!(geometry.caret[1] >= c.bounds[1]);
    assert!(geometry.content_bounds[1] + geometry.content_bounds[3] >= c.bounds[1] + 1.0);
    assert!(highlights(&selected) >= unselected + 2);
    // The anchor handle, driven through the first text, moves into the middle one.
    let b = node(&selected, "b").clone();
    assert!(
        session
            .move_text_selection(&a.identity, 0, middle(&b, 6.0))
            .unwrap()
    );
    assert_eq!(session.selected_text().as_deref(), Some("delta\nep"));
    let moved = session.layout(320, 300, 1.0).unwrap();
    assert!(node(&moved, "a").selection_range.is_none());
    assert!(node(&moved, "b").text_selection.is_some());
    // Back into one text, the selection is a plain single-text one.
    assert!(
        session
            .move_text_selection(&b.identity, 1, middle(&b, 11.0))
            .unwrap()
    );
    assert_eq!(session.selected_text().as_deref(), Some("delta"));
    assert!(session.clear_text_selection());
    assert!(
        session
            .layout(320, 300, 1.0)
            .unwrap()
            .nodes
            .iter()
            .all(|n| n.selection_range.is_none())
    );
}

#[test]
fn a_mouse_drag_up_across_texts_selects_in_document_order() {
    let mut session = blocks();
    let display = session.layout(320, 300, 1.0).unwrap();
    let (a, c) = (node(&display, "a").clone(), node(&display, "c").clone());
    assert!(
        session
            .drag_select_text(
                session.generation(),
                &c.identity,
                middle(&c, 2.0),
                middle(&a, 6.0)
            )
            .unwrap()
    );
    assert_eq!(
        session.selected_text().as_deref(),
        Some("beta\ngamma delta\nep")
    );
    let selected = session.layout(320, 300, 1.0).unwrap();
    // Geometry rides on the first text in tree order; ranges keep the drag's direction.
    assert!(node(&selected, "a").text_selection.is_some());
    assert_eq!(node(&selected, "c").selection_range, Some([2, 0]));
    // A point past a text's line end, beside no other text, belongs to it.
    let beside = [a.bounds[0] + a.bounds[2] + 40.0, middle(&a, 0.0)[1]];
    assert!(
        session
            .drag_select_text(session.generation(), &a.identity, middle(&a, 0.0), beside)
            .unwrap()
    );
    assert_eq!(session.selected_text().as_deref(), Some("alpha beta"));
}

#[test]
fn a_selection_across_texts_stays_out_of_panels_and_inert_text() {
    let text = |id: &str, body: &str, extra: &str| {
        format!(
            "h('text',{{'data-testid':'{id}',{extra}style:{{userSelect:'text',fontFamily:'monospace',fontSize:16,alignSelf:'flex-start'}}}},'{body}')"
        )
    };
    let mut session = ViewSession::new(&super::source(&format!(
        "function render(){{return h('page',{{}},{},h('popover',{{id:'tip',mode:'manual',open:true}},{}),h('view',{{inert:true}},{}),{})}}",
        text("a", "alpha", ""),
        text("p", "inside", ""),
        text("i", "inert", ""),
        text("b", "omega", ""),
    )))
    .unwrap();
    let display = session.layout(320, 400, 1.0).unwrap();
    let (a, p, b) = (
        node(&display, "a").clone(),
        node(&display, "p").clone(),
        node(&display, "b").clone(),
    );
    // From the page to the page: the popover and the inert text between are not part of it.
    assert!(
        session
            .drag_select_text(
                session.generation(),
                &a.identity,
                middle(&a, 0.0),
                middle(&b, 5.0)
            )
            .unwrap()
    );
    assert_eq!(
        session.selected_text().as_deref(),
        Some(
            "alpha
omega"
        )
    );
    // From inside the popover, an end over page text (above it here) stays in the popover.
    assert!(
        session
            .drag_select_text(
                session.generation(),
                &p.identity,
                middle(&p, 6.0),
                middle(&b, 5.0)
            )
            .unwrap()
    );
    assert_eq!(session.selected_text().as_deref(), Some("inside"));
}

#[test]
fn a_page_change_to_an_end_text_drops_a_selection_across_texts() {
    let mut session = ViewSession::new(&super::source(
        "function render(){const t=useLocal('two');return h('view',{},h('text',{'data-testid':'a',style:{userSelect:'text'}},'one'),h('text',{'data-testid':'b',style:{userSelect:'text'}},t.value),h('button',{'data-testid':'x',onClick:()=>t.set('changed')},'Change'))}",
    ))
    .unwrap();
    let display = session.layout(320, 200, 1.0).unwrap();
    let (a, b) = (node(&display, "a").clone(), node(&display, "b").clone());
    session
        .drag_select_text(
            session.generation(),
            &a.identity,
            middle(&a, 0.0),
            middle(&b, 3.0),
        )
        .unwrap();
    assert_eq!(session.selected_text().as_deref(), Some("one\ntwo"));
    let button = node(&session.layout(320, 200, 1.0).unwrap(), "x")
        .on_click
        .unwrap();
    session.click(session.generation(), button).unwrap();
    let changed = session.layout(320, 200, 1.0).unwrap();
    assert!(changed.nodes.iter().all(|n| n.selection_range.is_none()));
    assert_eq!(session.selected_text(), None);
}

/// Right-aligned text in a box on a fraction of a point: what it selects is where it paints.
#[test]
fn a_right_aligned_text_selects_under_its_glyphs() {
    for align in ["right", "center"] {
        let mut session = page(&format!(
            "h('view',{{style:{{flexDirection:'row',paddingLeft:40.5}}}},h('text',{{'data-testid':'p',style:{{userSelect:'text',fontSize:16,width:100.3,textAlign:'{align}'}}}},'hello'))"
        ));
        let display = session.layout(320, 200, 1.0).unwrap();
        let first = display
            .commands
            .iter()
            .find_map(|paint| match paint {
                crate::scene::paint::Paint::Text { glyphs, .. } => glyphs.first().map(|g| g.x),
                _ => None,
            })
            .unwrap();
        let text = node(&display, "p").clone();
        let y = text.bounds[1] + text.bounds[3] / 2.0;
        assert!(
            session
                .select_text(session.generation(), &text.identity, [first + 4.0, y])
                .unwrap()
        );
        assert_eq!(session.selected_text().as_deref(), Some("hello"));
        let selected = session.layout(320, 200, 1.0).unwrap();
        let start = node(&selected, "p")
            .text_selection
            .as_ref()
            .unwrap()
            .selection[0][0];
        assert!(
            (start - first).abs() < 0.05,
            "{align}: the selection starts at {start}, its first glyph at {first}"
        );
    }
}
