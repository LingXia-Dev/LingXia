//! Sticky headers inside scrolls: composition offsets, containment, nesting.
use std::collections::HashMap;

fn display(render: &str) -> crate::DisplayList {
    let source = crate::session::tests::source(&format!("function render(){{return {render}}}"));
    crate::ViewSession::new(&source)
        .unwrap()
        .layout(200, 200, 1.0)
        .unwrap()
}

fn scrolled(display: &crate::DisplayList, offsets: &[(&str, f32)]) -> crate::DisplayList {
    let ids: HashMap<String, f32> = offsets
        .iter()
        .map(|(test_id, offset)| {
            let node = display
                .nodes
                .iter()
                .find(|n| n.test_id == *test_id)
                .unwrap();
            (node.scroll.as_ref().unwrap().id.clone(), *offset)
        })
        .collect();
    display.retained.compose(&ids).unwrap()
}

fn top(display: &crate::DisplayList, id: &str) -> f32 {
    display
        .nodes
        .iter()
        .find(|n| n.test_id == id)
        .unwrap()
        .bounds[1]
}

const SECTIONS: &str = "h('scroll',{'data-testid':'s',style:{height:200}},h('view',{'data-testid':'a'},h('text',{'data-testid':'ha',style:{position:'sticky',top:0,height:30,backgroundColor:'#ffffff'}},'A'),h('view',{style:{height:270}})),h('view',{'data-testid':'b'},h('text',{'data-testid':'hb',style:{position:'sticky',top:0,height:30}},'B'),h('view',{style:{height:470}})))";

#[test]
fn headers_stick_then_get_pushed_by_the_end_of_their_section() {
    let base = display(SECTIONS);
    assert_eq!(top(&base, "ha"), 0.0);
    // Scrolled 100px: section A's header stays at the viewport top.
    assert_eq!(top(&scrolled(&base, &[("s", 100.0)]), "ha"), 0.0);
    // Scrolled 290px: A ends at 10, so its header is pushed up to -20.
    let pushed = scrolled(&base, &[("s", 290.0)]);
    assert_eq!(top(&pushed, "ha"), -20.0);
    assert_eq!(top(&pushed, "hb"), 10.0);
    // Scrolled 400px: B's header has taken over the top.
    assert_eq!(top(&scrolled(&base, &[("s", 400.0)]), "hb"), 0.0);
    // Stuck headers paint and hit above the content they pass over.
    let stuck = scrolled(&base, &[("s", 400.0)]);
    let order = |id: &str| stuck.nodes.iter().find(|n| n.test_id == id).unwrap().order;
    assert!(order("hb") > order("b"));
}

#[test]
fn an_inner_scroll_owns_its_sticky_and_the_outer_scroll_only_carries_it() {
    let base = display(
        "h('scroll',{'data-testid':'outer',style:{height:200}},h('view',{style:{height:40}}),h('scroll',{'data-testid':'inner',style:{height:100}},h('text',{'data-testid':'h',style:{position:'sticky',top:0,height:20}},'H'),h('view',{style:{height:400}})),h('view',{style:{height:400}}))",
    );
    assert_eq!(top(&base, "h"), 40.0);
    // Scrolling the inner region keeps the header at the inner viewport top.
    assert_eq!(top(&scrolled(&base, &[("inner", 150.0)]), "h"), 40.0);
    // Scrolling only the outer region moves the inner scroll and its header together.
    assert_eq!(top(&scrolled(&base, &[("outer", 30.0)]), "h"), 10.0);
    assert_eq!(
        top(&scrolled(&base, &[("outer", 30.0), ("inner", 150.0)]), "h"),
        10.0
    );
}

#[test]
fn a_sticky_with_no_scroll_on_an_axis_stays_in_place_there() {
    // No scroll at all: laid out where a static box would be, every inset ignored.
    let alone = display(
        "h('view',{},h('view',{style:{height:150}}),h('text',{'data-testid':'h',style:{position:'sticky',top:0,bottom:0,left:20,height:30}},'x'))",
    );
    let h = alone.nodes.iter().find(|n| n.test_id == "h").unwrap();
    assert_eq!([h.bounds[0], h.bounds[1]], [0.0, 150.0]);
    assert_eq!(h.sticky, Some([None, None]));
    // A vertical scroll only: `left` holds nothing sideways, `top` still sticks.
    let base = display(
        "h('scroll',{'data-testid':'s',style:{height:100}},h('text',{'data-testid':'h',style:{position:'sticky',top:0,left:20,height:30}},'x'),h('view',{style:{height:400}}))",
    );
    let moved = scrolled(&base, &[("s", 50.0)]);
    let h = moved.nodes.iter().find(|n| n.test_id == "h").unwrap();
    assert_eq!([h.bounds[0], h.bounds[1]], [0.0, 0.0]);
    let scroll = base.nodes.iter().find(|n| n.test_id == "s").unwrap();
    assert_eq!(
        h.sticky,
        Some([None, Some(scroll.scroll.as_ref().unwrap().id.clone())])
    );
}

#[test]
fn sticky_insets_are_pixels_and_a_sticky_box_takes_no_transform() {
    let fails = |render: &str| {
        let source =
            crate::session::tests::source(&format!("function render(){{return {render}}}"));
        crate::ViewSession::new(&source)
            .unwrap()
            .layout(100, 100, 1.0)
            .err()
            .unwrap()
    };
    assert!(
        fails("h('scroll',{},h('text',{style:{position:'sticky',top:'10%'}},'x'))")
            .contains("pixel insets")
    );
}

/// A table scrolling sideways around a vertical list of rows: each row's first cell holds
/// the left edge while the rest of the row passes under it, and moves with its row.
const TABLE: &str = "h('scroll',{'data-testid':'x',dir:DIR,style:{overflowX:'auto',height:200}},h('view',{style:{width:600}},h(listTag,{'data-testid':'y',count:20,height:()=>40,style:{height:200},row:(i)=>h('view',{style:{flexDirection:'row',height:40,width:600}},h('text',{'data-testid':'lead'+i,style:{position:'sticky',insetInlineStart:0,width:100,height:40,backgroundColor:'#ffffff'}},'Name '+i),h('text',{'data-testid':'rest'+i,style:{width:500,height:40}},'Figures '+i))})))";

fn table(direction: &str) -> crate::DisplayList {
    display(&TABLE.replace("DIR", &format!("'{direction}'")))
}

fn left(display: &crate::DisplayList, id: &str) -> f32 {
    display
        .nodes
        .iter()
        .find(|n| n.test_id == id)
        .unwrap()
        .bounds[0]
}

#[test]
fn a_tables_first_column_holds_its_edge_over_a_nested_list() {
    let base = table("ltr");
    assert_eq!((left(&base, "lead0"), left(&base, "rest0")), (0.0, 100.0));
    let sideways = scrolled(&base, &[("x", 100.0)]);
    assert_eq!(
        (left(&sideways, "lead0"), left(&sideways, "rest0")),
        (0.0, 0.0)
    );
    assert_eq!(
        left(&sideways, "lead1"),
        0.0,
        "every built row's cell holds"
    );
    // The list scrolls its rows; each cell moves with its row and keeps the edge.
    let both = scrolled(&base, &[("x", 100.0), ("y", 60.0)]);
    assert_eq!((left(&both, "lead1"), top(&both, "lead1")), (0.0, -20.0));
    assert_eq!(top(&both, "rest1"), -20.0);
    // Stuck, the cell paints over the row's figures that pass under it.
    let order = |id: &str| {
        sideways
            .nodes
            .iter()
            .find(|n| n.test_id == id)
            .unwrap()
            .order
    };
    assert!(order("lead0") > order("rest0"));
}

#[test]
fn right_to_left_the_first_column_holds_the_right_edge() {
    let base = table("rtl");
    // The row starts at the right: its first cell is at 100..200 in a 200-wide viewport.
    assert_eq!(left(&base, "lead0"), 100.0);
    let sideways = scrolled(&base, &[("x", 100.0)]);
    assert_eq!(left(&sideways, "lead0"), 100.0);
    // The figures (500 wide) moved right by 100 and now pass under it: they span -300..200.
    assert_eq!(left(&base, "rest0"), -400.0);
    assert_eq!(left(&sideways, "rest0"), -300.0);
}

#[test]
fn a_pinned_header_pushes_the_previous_one_fully_out() {
    // The view-lab shape: a bordered, rounded scroll; headers with padding over bordered rows.
    let group = |id: &str, rows: usize| {
        format!(
            "h('view',{{}},h('text',{{'data-testid':'{id}',style:{{position:'sticky',top:0,paddingTop:6,paddingBottom:6,fontSize:12,lineHeight:'16px',backgroundColor:'#eeeeee'}}}},'{id}'){})",
            (0..rows)
                .map(|row| format!(",h('text',{{style:{{paddingTop:12,paddingBottom:12,borderBottomWidth:1,borderColor:'#cccccc'}}}},'row {row}')"))
                .collect::<String>()
        )
    };
    let base = display(&format!(
        "h('view',{{style:{{padding:16}}}},h('scroll',{{'data-testid':'s',style:{{height:192,borderWidth:1,borderColor:'#cccccc',borderRadius:12}}}},{},{},{}))",
        group("today", 2),
        group("yesterday", 3),
        group("week", 2)
    ));
    let rect = |d: &crate::DisplayList, id: &str| {
        let n = d.nodes.iter().find(|n| n.test_id == id).unwrap();
        (n.bounds, n.visible_bounds)
    };
    for offset in 0..300 {
        let d = scrolled(&base, &[("s", offset as f32)]);
        for (earlier, later) in [("today", "yesterday"), ("yesterday", "week")] {
            let (_, shown) = rect(&d, earlier);
            let (next, _) = rect(&d, later);
            if shown[3] > 0.0 {
                let (scroll, _) = rect(&d, "s");
                assert!(
                    shown[1] >= scroll[1] + 1.0,
                    "offset {offset}: {earlier} above the scroll {shown:?}"
                );
                assert!(
                    shown[1] + shown[3] <= next[1] + 0.01,
                    "offset {offset}: {earlier} shows {shown:?} below {later} at {next:?}"
                );
            }
        }
    }
}

#[test]
fn a_pinned_header_and_its_scroll_edge_share_a_device_pixel_row() {
    let scale = 2.75;
    let source = crate::session::tests::source(
        "function render(){return h('view',{style:{paddingTop:10.3}},h('scroll',{'data-testid':'s',style:{height:100,borderWidth:1,borderColor:'#cccccc',borderRadius:11}},h('view',{},h('text',{'data-testid':'a',style:{position:'sticky',top:0,height:28,backgroundColor:'#eeeeee'}},'Today'),h('view',{style:{height:90}})),h('view',{},h('text',{'data-testid':'b',style:{position:'sticky',top:0,height:28,backgroundColor:'#eeeeee'}},'Yesterday'),h('view',{style:{height:300}}))))}",
    );
    let base = crate::ViewSession::new(&source)
        .unwrap()
        .layout(330, 600, scale)
        .unwrap();
    for offset in [118.0f32, 153.6, 209.0] {
        let d = scrolled(&base, &[("s", offset)]);
        let pinned = d.nodes.iter().find(|n| n.test_id == "b").unwrap();
        let edge = pinned.clips[0].bounds[1];
        let device = pinned.bounds[1] * scale;
        assert!(
            (device - device.round()).abs() < 1e-3,
            "offset {offset}: {device}"
        );
        assert!(
            (pinned.bounds[1] - edge).abs() < 1e-4,
            "offset {offset}: {} vs {edge}",
            pinned.bounds[1]
        );
    }
}

#[test]
fn a_header_inside_a_list_row_pins_while_its_row_is_in_view() {
    let base = display(
        "h(listTag,{'data-testid':'l',count:3,height:()=>150,style:{height:200},row:(i)=>h('view',{'data-testid':'row'+i,style:{height:150}},h('text',{'data-testid':'h'+i,style:{position:'sticky',top:0,height:30}},'Group '+i),h('view',{style:{height:120}}))})",
    );
    assert_eq!(top(&base, "h0"), 0.0);
    // Row 0 spans 0..150: scrolled 60, its header stays at the top.
    assert_eq!(top(&scrolled(&base, &[("l", 60.0)]), "h0"), 0.0);
    // Scrolled 140: row 0 ends at 10, so its header is pushed up to -20.
    let pushed = scrolled(&base, &[("l", 140.0)]);
    assert_eq!(top(&pushed, "h0"), -20.0);
    assert_eq!(top(&pushed, "h1"), 10.0);
}

/// A table scrolling sideways inside a page: its `top` header binds to the page's vertical
/// scroll, the nearest on that axis, while the table still carries it sideways.
#[test]
fn a_sticky_binds_per_axis_to_the_nearest_scroll_on_that_axis() {
    // Sized: in a column a scroll without a height shrinks, here to nothing.
    let base = display(
        "h('scroll',{'data-testid':'page',style:{height:200}},h('view',{style:{height:40}}),h('scroll',{'data-testid':'table',style:{overflowX:'auto',height:400}},h('view',{style:{width:600}},h('text',{'data-testid':'h',style:{position:'sticky',top:0,height:30}},'Head'),h('view',{style:{height:370}}))),h('view',{style:{height:400}}))",
    );
    assert_eq!(top(&base, "h"), 40.0);
    // The page scrolled past the table's top: the header stays at the page's viewport top.
    assert_eq!(top(&scrolled(&base, &[("page", 100.0)]), "h"), 0.0);
    // Past the table's end it leaves with the table.
    assert_eq!(top(&scrolled(&base, &[("page", 420.0)]), "h"), -10.0);
    // Sideways, the table's scroll moves it; no left inset holds it.
    let left = |display: &crate::DisplayList| {
        display
            .nodes
            .iter()
            .find(|n| n.test_id == "h")
            .unwrap()
            .bounds[0]
    };
    assert_eq!(left(&scrolled(&base, &[("table", 100.0)])), -100.0);
    assert_eq!(
        top(&scrolled(&base, &[("table", 100.0), ("page", 100.0)]), "h"),
        0.0
    );
}
