mod anchor_center;
mod animation;
#[cfg(feature = "audio")]
mod audio;
mod canvas;
#[cfg(all(feature = "gpu", target_os = "macos"))]
mod canvas_capture;
mod chart_text;
mod checked_style;
mod decoration;
mod drag;
mod editor_caret;
mod editor_runs;
mod fetch;
mod flex_direction;
#[cfg(feature = "gpu")]
mod hello_webgpu;
mod host;
mod images;
mod inert;
mod invisible;
mod large_page;
mod list_append;
mod list_end_resize;
mod list_follow;
mod list_hold;
mod lowered;
mod offscreen2d;
mod popover_room;
mod refusal;
mod reorder;
mod retransform;
mod scroll_edge_extent;
mod side_style;
mod spotlight;
mod std_timers;
mod surface_lines;
mod task;
mod theme_fonts;
mod theme_preview;
#[cfg(feature = "gpu")]
mod video;
#[cfg(feature = "gpu")]
mod webgpu;
mod webview;
mod wire_patch;
mod worker_scope;

use super::*;
use crate::interaction::view::{ClickInfo, Modifiers, PointerKind};

#[test]
fn unchanged_geometry_rebinds_callbacks_and_failed_candidates_preserve_old_handles() {
    let module = source(
        "globalThis.rev=0;globalThis.observed=0;globalThis.size=16;function render(){const revision=++globalThis.rev;return h('button',{style:{fontSize:globalThis.size},onClick:()=>{globalThis.observed=revision}},'Stable label')}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(240, 100, 1.0).unwrap();
    let old = first.nodes[0].on_click.unwrap();
    let old_gen = page.generation();
    let next = page.layout(240, 100, 1.0).unwrap();
    let current = next.nodes[0].on_click.unwrap();
    assert_ne!(old, current);
    assert_eq!(page.frame_metrics().view_passes, 1);
    assert_eq!(page.frame_metrics().layout_passes, 0);
    assert_eq!(first.nodes[0].bounds, next.nodes[0].bounds);
    assert!(!page.click(old_gen, old).unwrap());
    assert!(page.click(page.generation(), current).unwrap());
    page.eval("if(globalThis.observed!==2)throw Error('stale callback')")
        .unwrap();
    let generation = page.generation();
    let failed: Result<(), String> = page.prepare_native(240, 100, 1.0, true, None, |_| {
        Err("candidate failure".into())
    });
    assert!(failed.is_err());
    assert_eq!(page.generation(), generation);
    assert!(page.click(generation, current).unwrap());
    page.eval("if(globalThis.observed!==2)throw Error('failed candidate leaked')")
        .unwrap();
    page.eval("globalThis.size=24").unwrap();
    page.layout(240, 100, 1.0).unwrap();
    assert_eq!(page.frame_metrics().layout_passes, 1);
    page.layout(300, 100, 1.0).unwrap();
    assert_eq!(page.frame_metrics().layout_passes, 1);
}

#[test]
fn a_reused_subtree_crosses_as_a_reference_and_decodes_the_same() {
    let module = source(
        "function Card(){return h('view',{},h('text',{},'a'),h('text',{},'b'),h('text',{},'c'))}\
         function render(){return h('view',{},h(Card),h('text',{},String(globalThis.n)))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let texts = |display: &crate::DisplayList| -> Vec<String> {
        display
            .nodes
            .iter()
            .map(|n| n.text.clone())
            .filter(|t| !t.is_empty())
            .collect()
    };
    page.eval("globalThis.n=1").unwrap();
    assert_eq!(
        texts(&page.layout(300, 200, 1.0).unwrap()),
        ["a", "b", "c", "1"]
    );
    let full = page.frame_metrics().wire_values;
    for n in 2..4 {
        page.eval(&format!("globalThis.n={n}")).unwrap();
        let display = page.layout(300, 200, 1.0).unwrap();
        assert_eq!(texts(&display), ["a", "b", "c", &n.to_string()]);
    }
    assert!(
        page.frame_metrics().wire_values < full,
        "the unchanged card goes as a reference"
    );
    // A host that lost the buffer it held starts again from full buffers.
    page.reset().unwrap();
    page.eval("globalThis.n=9").unwrap();
    assert_eq!(
        texts(&page.layout(300, 200, 1.0).unwrap()),
        ["a", "b", "c", "9"]
    );
}

#[test]
fn an_isolate_outside_a_dev_session_has_no_clock() {
    // Nothing in this test binary enables the dev globals, so every page here is a production one.
    let page = ViewSession::new(&source("function render(){return h('text',{},'x')}")).unwrap();
    let kind: String = page
        .context
        .eval(rong::Source::from_bytes("typeof __lingxiaClock"))
        .unwrap();
    assert_eq!(kind, "undefined");
}

#[test]
fn frame_metrics_distinguish_reuse_and_preserve_the_last_success() {
    let module = source("function render(){return h('view',{},h('text',{},'Measured frame'))}");
    let mut page = ViewSession::new(&module).unwrap();
    assert_eq!(page.frame_metrics(), &crate::FrameMetrics::default());
    let display = page.layout(300, 200, 1.0).unwrap();
    let measured = page.frame_metrics().clone();
    assert_eq!(measured.generation, page.generation().get());
    assert_eq!(measured.nodes, display.nodes.len());
    assert_eq!(measured.paints, display.paint_count());
    assert_eq!(measured.view_passes, 1);
    assert_eq!(measured.layout_passes, 1);
    // Two nodes of six values, the root's `textAutospace`, then the buffer's serial header.
    assert_eq!(measured.wire_values, 20);
    assert!(
        measured.view_eval_us + measured.view_transfer_us + measured.view_decode_us
            <= measured.view_us
    );
    assert!(measured.text_us <= measured.layout_us);
    assert!(
        measured.view_us + measured.layout_us + measured.compose_us + measured.build_us
            <= measured.total_us
    );
    let failed: Result<(), String> =
        page.prepare_native(300, 200, 1.0, true, None, |_| Err("build failed".into()));
    assert!(failed.is_err());
    assert_eq!(page.frame_metrics(), &measured);
    page.prepare_native(300, 200, 1.0, false, None, Ok).unwrap();
    let reused = page.frame_metrics();
    assert_eq!(
        (
            reused.view_eval_us,
            reused.view_transfer_us,
            reused.view_decode_us,
            reused.wire_values
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(reused.generation, measured.generation + 1);
    assert_eq!(
        (
            reused.view_passes,
            reused.layout_passes,
            reused.view_us,
            reused.layout_us,
            reused.text_us
        ),
        (0, 0, 0, 0, 0)
    );
    page.reset().unwrap();
    assert_eq!(page.frame_metrics(), &crate::FrameMetrics::default());
}

#[test]
fn list_windows_keep_root_render_and_offscreen_row_state() {
    let source = source(
        "globalThis.roots=0; globalThis.rows=0; \
         function Item({i}){const n=useLocal(0);return h('button',{'data-testid':'row-'+i,\
           ...(i===0?{ref:globalThis.firstRow,id:'first'}:{}),onClick:()=>n.set(n.value+1)},`${i}:${n.value}`)} \
         function render(){globalThis.roots++;globalThis.firstRow=useElement();\
           return h(listTag,{'data-testid':'feed',count:1000,height:()=>100,row:i=>{globalThis.rows++;return h(Item,{key:String(i),i})}})}",
    );
    let mut page = ViewSession::new(&source).unwrap();
    let first = page.layout(200, 300, 1.0).unwrap();
    assert!(first.nodes.len() < 50);
    assert!(page.frame_metrics().view_passes >= 2);
    assert_eq!(
        page.frame_metrics().view_passes,
        page.frame_metrics().layout_passes
    );
    let button = first.nodes.iter().find(|n| n.test_id == "row-0").unwrap();
    assert!(
        page.click(page.generation(), button.on_click.unwrap())
            .unwrap()
    );
    let first = page.layout(200, 300, 1.0).unwrap();
    assert_eq!(
        first
            .nodes
            .iter()
            .find(|n| n.test_id == "row-0")
            .unwrap()
            .text,
        "0:1"
    );
    let id = first.nodes[0].scroll.as_ref().unwrap().id.clone();
    let middle = page
        .prepare_native(
            200,
            300,
            1.0,
            false,
            Some(&HashMap::from([(id.clone(), 20_000.0)])),
            Ok,
        )
        .unwrap();
    assert!(middle.nodes.len() < 60);
    assert!(page.frame_metrics().view_passes > 0);
    assert!(page.frame_metrics().layout_passes > 0);
    assert!(!middle.nodes.iter().any(|n| n.test_id == "row-0"));
    page.eval("globalThis.firstRow.reveal()").unwrap();
    assert!(page.take_reveals().unwrap().is_empty());
    let roots: i32 = page
        .context
        .eval(Source::from_bytes(b"globalThis.roots"))
        .unwrap();
    assert_eq!(roots, 2);
    let back = page
        .prepare_native(200, 300, 1.0, false, Some(&HashMap::from([(id, 0.0)])), Ok)
        .unwrap();
    assert_eq!(
        back.nodes
            .iter()
            .find(|n| n.test_id == "row-0")
            .unwrap()
            .text,
        "0:1"
    );
    page.eval("globalThis.firstRow.reveal()").unwrap();
    assert_eq!(page.take_reveals().unwrap(), [("first".to_owned(), false)]);
    let rows: i32 = page
        .context
        .eval(Source::from_bytes(b"globalThis.rows"))
        .unwrap();
    assert!(rows < 60, "constructed {rows} of 1000 rows");
}

#[test]
fn a_list_grown_to_its_rows_inside_a_scroll_still_renders_a_window_and_says_why() {
    let source = source(
        "function render(){return h('page',{},h('scroll',{'data-testid':'outer',style:{height:300}},h(listTag,{key:'feed',count:1000,height:()=>40,row:i=>h('text',{'data-testid':'row-'+i,style:{height:40}},String(i))})))}",
    );
    let mut page = ViewSession::new(&source).unwrap();
    let first = page.layout(200, 300, 1.0).unwrap();
    let rows = |frame: &crate::DisplayList| {
        frame
            .nodes
            .iter()
            .filter(|n| n.test_id.starts_with("row-"))
            .count()
    };
    assert!(rows(&first) < 40, "realised {} of 1000 rows", rows(&first));
    let warnings = page.take_budget_warnings();
    assert!(
        warnings
            .iter()
            .any(|w| w.starts_with("VIEW_LIST_UNBOUNDED: <List key=\"feed\">")),
        "{warnings:?}"
    );
    // The outer scroll moves the window down the rows.
    let outer = first.nodes.iter().find(|n| n.test_id == "outer").unwrap();
    let id = outer.scroll.as_ref().unwrap().id.clone();
    let down = page
        .prepare_native(
            200,
            300,
            1.0,
            false,
            Some(&HashMap::from([(id, 20_000.0)])),
            Ok,
        )
        .unwrap();
    assert!(down.nodes.iter().any(|n| n.test_id == "row-505"));
    assert!(!down.nodes.iter().any(|n| n.test_id == "row-0"));
}

#[test]
fn a_bounded_list_gets_no_unbounded_hint() {
    let source = source(
        "function render(){return h('page',{},h(listTag,{count:1000,height:()=>40,style:{flexGrow:1},row:i=>h('text',{style:{height:40}},String(i))}))}",
    );
    let mut page = ViewSession::new(&source).unwrap();
    page.layout(200, 300, 1.0).unwrap();
    assert!(
        !page
            .take_budget_warnings()
            .iter()
            .any(|w| w.starts_with("VIEW_LIST_UNBOUNDED"))
    );
}

#[test]
fn nested_list_end_anchor_survives_sibling_removal() {
    let module = source(
        "globalThis.extra=true;function render(){return h('view',{style:{padding:12,gap:8}},globalThis.extra?h('text',{},'sibling'):null,h(listTag,{'data-testid':'list',count:100,anchor:'end',style:{height:100,paddingTop:7,paddingBottom:19,paddingLeft:23,paddingRight:11,borderWidth:3},row:i=>h('text',{'data-testid':'row-'+i,style:{height:40}},String(i))}))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    for extra in [true, true, false, false] {
        page.eval(&format!("globalThis.extra={extra}")).unwrap();
        let frame = page.layout(393, 800, 1.0).unwrap();
        let node = frame.nodes.iter().find(|n| n.test_id == "list").unwrap();
        let scroll = node.scroll.as_ref().unwrap();
        assert!(
            (scroll.offset - scroll.max_offset).abs() < 0.1,
            "extra={extra}: {} / {}",
            scroll.offset,
            scroll.max_offset
        );
    }
}

#[test]
fn list_end_anchors_use_resolved_edges_and_borders() {
    for style in [
        "padding:12",
        "paddingTop:12,paddingRight:12,paddingBottom:12,paddingLeft:12",
        "paddingTop:7,paddingBottom:19,paddingLeft:23,paddingRight:11,borderWidth:3",
    ] {
        let module = source(&format!(
            "function render(){{return h(listTag,{{count:100,anchor:'end',style:{{{style}}},row:i=>h('text',{{'data-testid':'row-'+i,style:{{height:40}}}},String(i))}})}}"
        ));
        let mut page = ViewSession::new(&module).unwrap();
        let frame = page.layout(200, 300, 1.0).unwrap();
        let scroll = frame.nodes[0].scroll.as_ref().unwrap();
        assert!(
            (scroll.offset - scroll.max_offset).abs() < 0.1,
            "{style}: {} / {}",
            scroll.offset,
            scroll.max_offset
        );
        let last = frame.nodes.iter().find(|n| n.test_id == "row-99").unwrap();
        assert!(
            (last.bounds[1] + last.bounds[3] - (300.0 - scroll.content_insets[2])).abs() < 0.1,
            "{style}: {:?}",
            last.bounds
        );
    }
}

#[test]
fn measured_list_anchors_padding_and_failed_windows_are_transactional() {
    let source = source(
        "globalThis.anchor={index:500,align:'start',seq:0};function render(){return h(listTag,{count:1000,anchor:globalThis.anchor,style:{padding:12,gap:8},row:i=>h('button',{'data-testid':'row-'+i,style:{height:40+(i%5)*10},onClick(){}},String(i))})}",
    );
    let mut page = ViewSession::new(&source).unwrap();
    let frame = page.layout(200, 300, 1.0).unwrap();
    let row = frame.nodes.iter().find(|n| n.test_id == "row-500").unwrap();
    assert!(row.visible_bounds[3] > 0.0);
    assert!(
        (row.bounds[1] - 12.0).abs() < 0.1,
        "anchor top {}",
        row.bounds[1]
    );
    let id = frame.nodes[0].scroll.as_ref().unwrap().id.clone();
    let generation = page.generation();
    // The host showed the anchored frame; from here the offsets are the reader's.
    page.animation_presented(
        crate::session::lifecycle::SurfaceTicket::new(1),
        generation,
        std::time::Duration::ZERO,
    )
    .unwrap();
    let old_offset = frame.nodes[0].scroll.as_ref().unwrap().offset;
    let old_handle = row.on_click.unwrap();
    let failed = page.prepare_native(
        200,
        300,
        1.0,
        false,
        Some(&HashMap::from([(id.clone(), 1000.0)])),
        |_| Err::<(), _>("device unavailable".into()),
    );
    assert!(failed.is_err());
    assert_eq!(page.generation(), generation);
    assert_eq!(page.scroll_offsets[&id], old_offset);
    assert!(page.click(generation, old_handle).unwrap());
    let moved = page
        .prepare_native(
            200,
            300,
            1.0,
            false,
            Some(&HashMap::from([(id.clone(), 1000.0)])),
            Ok,
        )
        .unwrap();
    assert!(moved.nodes[0].scroll.as_ref().unwrap().offset < 2000.0);
    let rebuilt = page.layout(200, 300, 1.0).unwrap();
    assert!(
        rebuilt.nodes[0].scroll.as_ref().unwrap().offset < 2000.0,
        "unchanged anchor stole user scroll"
    );
    page.eval("globalThis.anchor='end'").unwrap();
    let end = page.layout(200, 300, 1.0).unwrap();
    let last = end.nodes.iter().find(|n| n.test_id == "row-999").unwrap();
    assert!(last.visible_bounds[3] > 0.0);
    let scroll = end.nodes[0].scroll.as_ref().unwrap();
    assert!((scroll.offset - scroll.max_offset).abs() < 0.1);
}

#[test]
fn text_scaling_discards_offscreen_list_measurements() {
    let module = source(
        "globalThis.anchor={index:0,align:'start',seq:0};function render(){return h(listTag,{count:100,anchor:globalThis.anchor,row:i=>h('text',{'data-testid':'row-'+i,style:{fontSize:16,lineHeight:'24px'}},'A row with enough words to wrap over multiple lines')})}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    page.layout(200, 300, 1.0).unwrap();
    page.eval("globalThis.anchor={index:60,align:'start',seq:1}")
        .unwrap();
    page.layout(200, 300, 1.0).unwrap();
    let mut environment = page.environment.clone();
    environment["textScale"] = serde_json::json!([[0, 0], [16384, 32768]]);
    page.set_environment(environment.clone()).unwrap();
    let scaled = page.layout(200, 300, 1.0).unwrap();
    let mut fresh = ViewSession::new(&module).unwrap();
    fresh
        .eval("globalThis.anchor={index:60,align:'start',seq:1}")
        .unwrap();
    fresh.layout(200, 300, 1.0).unwrap();
    fresh.set_environment(environment).unwrap();
    let expected = fresh.layout(200, 300, 1.0).unwrap();
    let actual_scroll = scaled.nodes[0].scroll.as_ref().unwrap();
    let expected_scroll = expected.nodes[0].scroll.as_ref().unwrap();
    assert!((actual_scroll.max_offset - expected_scroll.max_offset).abs() < 0.1);
    assert!(
        scaled
            .nodes
            .iter()
            .any(|node| node.test_id == "row-60" && node.visible_bounds[3] > 0.0)
    );
}

#[test]
fn nearby_anchors_keep_the_measured_window_until_its_buffer_runs_low() {
    let module = source(
        "globalThis.at=500;function render(){return h(listTag,{count:1000,anchor:{index:globalThis.at,align:'start'},row:i=>h('text',{'data-testid':'row-'+i,style:{height:50}},String(i))})}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(200, 300, 1.0).unwrap();
    let rows = |frame: &crate::DisplayList| {
        frame
            .nodes
            .iter()
            .filter(|n| n.test_id.starts_with("row-"))
            .map(|n| n.test_id.to_string())
            .collect::<Vec<_>>()
    };
    let original = rows(&first);
    for index in [502, 500, 498, 504] {
        page.eval(&format!("globalThis.at={index}")).unwrap();
        let frame = page.layout(200, 300, 1.0).unwrap();
        let top = frame
            .nodes
            .iter()
            .find(|n| n.test_id == format!("row-{index}"))
            .unwrap();
        assert!((top.bounds[1] - frame.nodes[0].bounds[1]).abs() < 0.1);
        if index == 504 {
            assert_ne!(rows(&frame), original);
            assert_eq!(page.frame_metrics().layout_passes, 1);
        } else {
            assert_eq!(rows(&frame), original);
            assert_eq!(page.frame_metrics().layout_passes, 0);
        }
    }
}

#[test]
fn moving_anchors_keep_half_a_viewport_and_native_scrolling_refills_the_buffer() {
    let module = source(
        "globalThis.at=500;function render(){return h(listTag,{count:1000,anchor:{index:globalThis.at,align:'start'},row:i=>h('text',{'data-testid':'row-'+i,style:{height:50}},String(i))})}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(200, 300, 1.0).unwrap();
    let id = first.nodes[0].scroll.as_ref().unwrap().id.clone();
    let check = |frame: &crate::DisplayList, index: usize, slack: usize| {
        for row in index - slack..index + 6 + slack {
            let node = frame
                .nodes
                .iter()
                .find(|n| n.test_id == format!("row-{row}"))
                .unwrap();
            let y = (row as f32 - index as f32) * 50.0;
            let actual = node.bounds[1] - frame.nodes[0].bounds[1];
            assert!(
                (actual - y).abs() < 0.1,
                "index={index} row={row} y={y} actual={actual}"
            );
        }
    };
    for index in [504, 506, 508, 506, 504] {
        page.eval(&format!("globalThis.at={index}")).unwrap();
        let frame = page.layout(200, 300, 1.0).unwrap();
        check(&frame, index, 3);
        assert!(frame.nodes.len() < first.nodes.len());
        assert_eq!(page.frame_metrics().layout_passes, 1);
    }
    // Before presentation the anchor still owns the offset.
    page.animation_presented(
        crate::session::lifecycle::SurfaceTicket::new(1),
        page.generation(),
        std::time::Duration::ZERO,
    )
    .unwrap();
    let offsets = HashMap::from([(id, 508.0 * 50.0)]);
    let scrolled = page
        .prepare_native(200, 300, 1.0, false, Some(&offsets), Ok)
        .unwrap();
    check(&scrolled, 508, 6);
}

#[test]
fn a_moved_anchor_on_a_measured_list_takes_one_layout() {
    let module = source(
        "globalThis.anchor={index:0,align:'start',seq:0};function render(){return h('view',{},h('text',{},String(globalThis.anchor.seq)),h(listTag,{count:1000,anchor:globalThis.anchor,style:{height:300},row:i=>h('text',{'data-testid':'row-'+i,style:{height:40+(i%3)*10}},String(i))}))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    page.layout(200, 400, 1.0).unwrap();
    for (seq, index) in [(1, 2), (2, 4), (3, 600), (4, 602)] {
        page.eval(&format!(
            "globalThis.anchor={{index:{index},align:'start',seq:{seq}}}"
        ))
        .unwrap();
        let frame = page.layout(200, 400, 1.0).unwrap();
        let row = frame
            .nodes
            .iter()
            .find(|node| node.test_id == format!("row-{index}"))
            .unwrap();
        let list = frame
            .nodes
            .iter()
            .find(|node| node.scroll.is_some())
            .unwrap();
        assert!(
            (row.bounds[1] - list.bounds[1]).abs() < 0.1,
            "row {index} at the top"
        );
        let metrics = page.frame_metrics();
        let passes = (metrics.view_passes, metrics.layout_passes);
        if index == 600 {
            // Far past measured rows, it lands on estimates and measures again.
            assert!(passes.0 <= 3 && passes.1 <= 3, "anchor {index}: {passes:?}");
        } else {
            assert_eq!(passes, (1, 1), "anchor {index}");
        }
    }
}

#[test]
fn distant_list_anchor_skips_old_rows_and_preserves_failed_frame() {
    let module = source(
        "globalThis.anchor=undefined;globalThis.visited=[];function render(){return h(listTag,{count:1000,anchor:globalThis.anchor,row:i=>{globalThis.visited.push(i);return h('button',{'data-testid':'row-'+i,onClick(){},style:{height:40+(i%3)*20}},String(i))}})}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(200, 300, 1.0).unwrap();
    let old = first
        .nodes
        .iter()
        .find(|node| node.test_id == "row-0")
        .unwrap();
    let old_handle = old.on_click.unwrap();
    let generation = page.generation();
    page.eval("globalThis.anchor='end';globalThis.visited=[]")
        .unwrap();
    let failed = page.prepare_native(200, 300, 1.0, true, None, |_| {
        Err::<(), _>("presentation failed".into())
    });
    assert!(failed.is_err());
    assert_eq!(page.generation(), generation);
    assert!(page.click(generation, old_handle).unwrap());
    page.eval("if(visited.some(i=>i<900))throw Error('constructed obsolete rows')")
        .unwrap();
    let end = page.layout(200, 300, 1.0).unwrap();
    assert!(
        end.nodes
            .iter()
            .any(|node| node.test_id == "row-999" && node.visible_bounds[3] > 0.0)
    );
    let scroll = end.nodes[0].scroll.as_ref().unwrap();
    assert!((scroll.offset - scroll.max_offset).abs() < 0.1);
    page.eval("globalThis.anchor={index:0,align:'start'};globalThis.visited=[]")
        .unwrap();
    let start = page.layout(200, 300, 1.0).unwrap();
    assert!(
        start
            .nodes
            .iter()
            .any(|node| node.test_id == "row-0" && node.visible_bounds[3] > 0.0)
    );
    page.eval("if(visited.some(i=>i>100))throw Error('constructed obsolete end rows')")
        .unwrap();
    assert_eq!(page.frame_metrics().layout_passes, 1);
}

#[test]
fn frame_metrics_accumulate_every_list_description_transfer() {
    let module = source(
        "function render(){return h(listTag,{count:1000,anchor:'end',row:i=>h('text',{style:{height:50}},String(i))})}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    page.eval("globalThis.transferred=0;globalThis.passes=0;for(const name of ['__lingxiaPrepare','__lingxiaPrepareWindows']){const original=globalThis[name];globalThis[name]=(...args)=>{const result=original(...args);transferred+=result.length;passes++;return result}} ").unwrap();
    page.layout(200, 200, 1.0).unwrap();
    let measured = page.frame_metrics();
    assert!(measured.view_passes > 1);
    page.eval(&format!(
        "if(transferred!=={}||passes!=={})throw new Error('transfer accounting mismatch')",
        measured.wire_values, measured.view_passes
    ))
    .unwrap();
    assert!(
        measured.view_eval_us + measured.view_transfer_us + measured.view_decode_us
            <= measured.view_us
    );
}

#[test]
fn list_count_shrink_refines_old_native_window_and_rolls_back_failed_frames() {
    let module = source(
        "globalThis.count=1000;function render(){return h(listTag,{count:globalThis.count,anchor:'end',row:i=>h('text',{'data-testid':'row-'+i,style:{height:50}},String(i))})}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(200, 200, 1.0).unwrap();
    assert!(
        first
            .nodes
            .iter()
            .any(|n| n.test_id == "row-999" && n.visible_bounds[3] > 0.0)
    );
    let generation = page.generation();
    page.eval("globalThis.count=1").unwrap();
    assert!(
        page.prepare_native(200, 200, 1.0, true, None, |_| Err::<(), _>(
            "surface unavailable".into()
        ))
        .is_err()
    );
    assert_eq!(page.generation(), generation);
    let one = page.layout(200, 200, 1.0).unwrap();
    assert!(
        one.nodes
            .iter()
            .any(|n| n.test_id == "row-0" && n.visible_bounds[3] > 0.0)
    );
    assert!(!one.nodes.iter().any(|n| n.test_id == "row-999"));
    assert_eq!(one.nodes[0].scroll.as_ref().unwrap().offset, 0.0);
    page.eval("globalThis.count=0").unwrap();
    let empty = page.layout(200, 200, 1.0).unwrap();
    assert_eq!(empty.nodes.len(), 1);
    assert_eq!(empty.nodes[0].scroll.as_ref().unwrap().max_offset, 0.0);
    page.eval("globalThis.count=1000").unwrap();
    let restored = page.layout(200, 200, 1.0).unwrap();
    assert!(
        restored
            .nodes
            .iter()
            .any(|n| n.test_id.starts_with("row-") && n.visible_bounds[3] > 0.0)
    );
}

#[test]
fn image_completion_uses_retained_view_and_rejects_evicted_sources() {
    use ::image::ImageEncoder;
    let mut bytes = Vec::new();
    ::image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(&[255, 0, 0, 255], 1, 1, ::image::ExtendedColorType::Rgba8)
        .unwrap();
    let mut page = ViewSession::new(&source("let calls=0;function render(){calls++;return h('scroll',{},h('image',{src:'photo',style:{height:100,width:100}}),h('text',{style:{height:200}},String(calls)))}")).unwrap();
    assert!(!page.load_image("photo", &bytes).unwrap());
    page.layout(100, 100, 1.0).unwrap();
    assert!(page.load_image("photo", &bytes).unwrap());
    let display = page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    assert_eq!(display.loaded_image_count(), 1);
    assert_eq!(display.nodes[2].text, "1");
    let id = display.nodes[0].scroll.as_ref().unwrap().id.clone();
    page.prepare_native(100, 100, 1.0, false, Some(&HashMap::from([(id, 200.)])), Ok)
        .unwrap();
    assert!(page.images.is_empty());
    assert!(!page.load_image("photo", &bytes).unwrap());
}

#[test]
fn a_scroll_edge_payload_reaches_the_callback_as_edge_and_at() {
    let source = source(
        "function render(){const seen=useLocal('');return h('scroll',{scrollEdgeAction:({edge,at})=>seen.set(seen.value+edge+':'+at+';')},h('text',{},seen.value))}",
    );
    let mut page = ViewSession::new(&source).unwrap();
    let first = page.layout(100, 100, 1.0).unwrap();
    let handle = first.nodes[0]
        .scroll
        .as_ref()
        .unwrap()
        .on_scroll_edge
        .unwrap();
    let generation = page.generation();
    assert!(
        page.text_event(generation, handle, r#"{"edge":"end","at":false}"#)
            .unwrap()
    );
    assert_eq!(
        page.layout(100, 100, 1.0).unwrap().nodes[1].text,
        "end:false;"
    );
}

#[test]
fn a_styled_link_is_one_interest_trigger() {
    let source = source(
        "function render(){return h('page',{},h('text',{},'See ',h('link',{interestFor:'tip',onClick(){}},'the ',h('span',{style:{fontWeight:700}},'terms')),' here'),h('popover',{id:'tip',mode:'hint'},h('text',{},'Tip')))}",
    );
    let mut page = ViewSession::new(&source).unwrap();
    let display = page.layout(300, 200, 1.0).unwrap();
    let links = display.nodes.iter().filter(|n| n.tag == "link").count();
    assert!(links >= 2, "the styled link arrives as pieces");
    let triggers = display
        .nodes
        .iter()
        .filter(|n| n.interest_for.as_deref() == Some("tip"))
        .count();
    assert_eq!(triggers, 1);
}

#[test]
fn native_scroll_reuses_committed_description_and_preserves_click_handles() {
    let source = source(
        "let renders=0; function render(){renders++; const n=useLocal(0); return h('scroll',{'data-testid':'feed'},h('button',{style:{height:300},onClick:()=>n.set(n.value+1)},`${renders}:${n.value}`))}",
    );
    let mut page = ViewSession::new(&source).unwrap();
    let initial = page.layout(100, 100, 1.0).unwrap();
    let id = initial.nodes[0].scroll.as_ref().unwrap().id.clone();
    let offsets = HashMap::from([(id, 60.0)]);
    let scrolled = page
        .prepare_native(100, 100, 1.0, false, Some(&offsets), Ok)
        .unwrap();
    assert_eq!(scrolled.nodes[1].text, "1:0");
    assert_eq!(scrolled.nodes[0].scroll.as_ref().unwrap().offset, 60.0);
    // A tap on the frame before the scroll still names the same layout and handles.
    let before_scroll = crate::session::lifecycle::CommitTicket::new(1);
    assert!(
        page.click(before_scroll, scrolled.nodes[1].on_click.unwrap())
            .unwrap()
    );
    let changed = page.layout(100, 100, 1.0).unwrap();
    assert_eq!(changed.nodes[1].text, "2:1");
    // Once the View rebuilt, commits of the old layout are dead.
    assert!(
        !page
            .click(before_scroll, scrolled.nodes[1].on_click.unwrap())
            .unwrap()
    );
    assert_eq!(changed.nodes[0].scroll.as_ref().unwrap().offset, 60.0);
    page.reset().unwrap();
    let reset = page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    assert_eq!(reset.nodes[0].scroll.as_ref().unwrap().offset, 0.0);
    assert_eq!(reset.nodes[1].text, "3:0");
}

#[test]
fn failed_scroll_candidate_does_not_commit_offsets_or_generation() {
    let source = source("function render(){return h('scroll',{},h('view',{style:{height:300}}))}");
    let mut page = ViewSession::new(&source).unwrap();
    let initial = page.layout(100, 100, 1.0).unwrap();
    let id = initial.nodes[0].scroll.as_ref().unwrap().id.clone();
    let result = page.prepare_native(
        100,
        100,
        1.0,
        false,
        Some(&HashMap::from([(id, 100.0)])),
        |_| Err::<(), _>("surface lost".into()),
    );
    assert!(result.is_err());
    assert_eq!(page.generation().get(), 1);
    let next = page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    assert_eq!(next.nodes[0].scroll.as_ref().unwrap().offset, 0.0);
}

/// Action tests need an engine that can interrupt runaway continuations.
/// The typed write for the frame Logic once sent for it.
pub(crate) fn state_write(frame: &serde_json::Value) -> crate::session::state::StateWrite {
    use crate::session::state::{PatchOp, StateWrite};
    let rev = frame["rev"].as_u64().unwrap();
    if frame["kind"] == "state.snapshot" {
        return StateWrite::Snapshot {
            rev,
            state: frame["state"].clone(),
        };
    }
    let ops = frame["ops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|op| {
            let path = op["path"].as_str().unwrap().to_owned();
            let value = op.get("value").cloned().unwrap_or_default();
            match op["op"].as_str().unwrap() {
                "add" => PatchOp::Add { path, value },
                "replace" => PatchOp::Replace { path, value },
                _ => PatchOp::Remove { path },
            }
        })
        .collect();
    StateWrite::Patch {
        rev,
        ops,
        ack: frame["ack"] == true,
    }
}

/// Runs a spec that only the page interrupt ends on its own thread, so a broken interrupt
/// fails it instead of hanging the run.
pub(crate) fn hard_deadline(spec: impl FnOnce() + Send + 'static) {
    let (done, finished) = std::sync::mpsc::channel();
    let worker = std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            spec();
            let _ = done.send(());
        })
        .unwrap();
    match finished.recv_timeout(std::time::Duration::from_secs(30)) {
        Ok(()) => worker.join().unwrap(),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            std::panic::resume_unwind(worker.join().unwrap_err())
        }
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            panic!("the guest outlived its interrupt by 30 s")
        }
    }
}

/// The bundled runtime the page compiler links, published with `render` as the page.
pub(crate) fn source(render: &str) -> String {
    page(&format!(
        "{}\n{render}\n__lingxiaPublish(render);",
        include_str!("runtime.js")
    ))
}

/// A dev page as `lingxia dev` builds one, on the runtime chunk [`hot_chunks`] serves: a hot
/// swap runs the next such page in the same isolate.
#[cfg(feature = "hot-swap")]
pub(crate) fn hot_page(render: &str) -> String {
    let mut manifest = manifest();
    manifest["chunkBuildId"] = "test".into();
    script_module(
        &format!("require('lx:view/dev');\n{render}\n__lingxiaPublish(render);\nenableHotSwap();"),
        manifest,
    )
}

/// The runtime chunk of [`hot_page`]s.
#[cfg(feature = "hot-swap")]
pub(crate) fn hot_chunks() -> crate::ChunkLoader {
    let mut manifest = manifest();
    manifest["chunkBuildId"] = "test".into();
    let chunk = script_module(include_str!("runtime.js"), manifest);
    std::sync::Arc::new(move |path: &str| {
        (path == "_view/dev.js")
            .then(|| chunk.clone())
            .ok_or(crate::ChunkLoadError::NotFound)
    })
}

/// The checkpoint the compiler inserts at loop and function entries; specs that rely on
/// interruption without native preemption write it where the compiler would.
pub(crate) const CHECK: &str = "if(--__lx_b<0&&__lx_cp())throw __lx_abort;";

/// A page file as the compiler emits it, around the cjs `body`.
pub(crate) fn page(body: &str) -> String {
    script_module(body, manifest())
}

/// The manifest the compiler writes for this crate's View contract, holding no checkpoints.
pub(crate) fn manifest() -> serde_json::Value {
    serde_json::json!({
        "viewAbi": crate::protocol::VIEW_ABI,
        "contract": crate::protocol::VIEW_CONTRACT,
        "compiler": "test",
        "checkpoints": 0,
    })
}

/// `body` wrapped into a module function under `manifest`, which gains the checkpoint count.
pub(crate) fn script_module(body: &str, mut manifest: serde_json::Value) -> String {
    manifest["checkpoints"] = body.matches(CHECK).count().into();
    format!(
        "// LingXia View module; {manifest}\n(function (require, module, exports, __lx_abort) {{\"use strict\";\n{body}\n}})"
    )
}

#[test]
fn committed_channel_resource_opens_without_input_and_quiesces_after_redraw() {
    use serde_json::json;
    let module = source(
        &(String::from(
            "function render(view){const last=useLocal('waiting');const feed=useChannel(view.actions.ticker,{params:{},onData:v=>last.set(v)});return h('view',{},h('text',{},feed.status==='connected'?'connected':'waiting'),h('text',{},last.value));}",
        ) + "\nglobalThis.__lingxiaActionCatalog={__names:['ticker'],__modes:{ticker:'call'}};"),
    );
    let mut page = ViewSession::new_with_logic(&module, true).unwrap();
    page.begin_bridge().unwrap();
    page.write_state(state_write(
        &json!({"v":2,"kind":"state.snapshot","rev":0,"state":{}}),
    ))
    .unwrap();
    assert!(page.take_action_requests().unwrap().is_empty());
    page.layout(300, 500, 1.0).unwrap();
    let requests = page.take_action_requests().unwrap();
    assert_eq!(requests.len(), 1);
    let request: serde_json::Value = requests[0].frame();
    assert_eq!(request["kind"], "ch.open");
    assert!(page.has_local_updates());
    page.receive_frame(&json!({"v":2,"kind":"ch.ack","id":request["id"],"ok":true}))
        .unwrap();
    page.receive_frame(
        &json!({"v":2,"kind":"ch.data","id":request["id"],"seq":0,"payload":"tick"}),
    )
    .unwrap();
    let frame = page.layout(300, 500, 1.0).unwrap();
    assert_eq!(frame.nodes[1].text, "connected");
    assert_eq!(frame.nodes[2].text, "tick");
    assert!(!page.has_local_updates());
    page.layout(300, 500, 1.0).unwrap();
    assert!(page.take_action_requests().unwrap().is_empty());
    assert!(!page.has_local_updates());
}

#[test]
fn stream_bridge_events_render_and_cancel_through_the_page_endpoint() {
    use serde_json::json;
    let module = source(
        &(String::from(
            "let stream;function render({actions}){const value=useLocal('');return h('view',{},h('button',{onClick:()=>{stream=actions.watch();(async()=>{for await(const v of stream)value.set(v)})().catch(()=>{});}},'Start'),h('text',{},value.value),h('button',{onClick:()=>stream.cancel()},'Stop'))}",
        ) + "\nglobalThis.__lingxiaActionCatalog={__names:['watch'],__modes:{watch:'stream'}};"),
    );
    let mut page = ViewSession::new_with_logic(&module, true).unwrap();
    page.begin_bridge().unwrap();
    page.write_state(state_write(
        &json!({"v":2,"kind":"state.snapshot","rev":0,"state":{}}),
    ))
    .unwrap();
    let frame = page.layout(300, 500, 1.0).unwrap();
    page.click(page.generation(), frame.nodes[1].on_click.unwrap())
        .unwrap();
    let request: serde_json::Value = page.take_action_requests().unwrap()[0].frame();
    let event = json!({"v":2,"kind":"event","id":request["id"],"seq":0,"payload":"first"});
    assert!(page.receive_frame(&event).unwrap().changed);
    let frame = page.layout(300, 500, 1.0).unwrap();
    assert_eq!(frame.nodes[2].text, "first");
    page.click(page.generation(), frame.nodes[3].on_click.unwrap())
        .unwrap();
    let cancel: serde_json::Value = page.take_action_requests().unwrap()[0].frame();
    assert_eq!(cancel, json!({"v":2,"kind":"cancel","id":request["id"]}));
    assert!(!page.receive_frame(&event).unwrap().changed);
}

#[test]
fn channel_bridge_opens_delivers_and_sends_on_the_bound_endpoint() {
    use serde_json::json;
    let module = source(
        &(String::from(
            "let feed;function render(view){const value=useLocal('');feed=useChannel(view.actions.ticker,{onData:v=>{value.set(v);feed.send({symbol:'MSFT'})}});return h('view',{},h('text',{},value.value),h('button',{onClick:()=>feed.close()},'Close'))}",
        ) + "\nglobalThis.__lingxiaActionCatalog={__names:['ticker'],__modes:{ticker:'call'}};"),
    );
    let mut page = ViewSession::new_with_logic(&module, true).unwrap();
    page.begin_bridge().unwrap();
    page.write_state(state_write(
        &json!({"v":2,"kind":"state.snapshot","rev":0,"state":{}}),
    ))
    .unwrap();
    page.layout(300, 500, 1.0).unwrap();
    let request: serde_json::Value = page.take_action_requests().unwrap()[0].frame();
    assert_eq!(request["kind"], "ch.open");
    page.receive_frame(&json!({"v":2,"kind":"ch.ack","id":request["id"],"ok":true}))
        .unwrap();
    let message = json!({"v":2,"kind":"ch.data","id":request["id"],"seq":0,"payload":"first tick"});
    page.receive_frame(&message).unwrap();
    assert_eq!(
        page.take_action_requests().unwrap()[0].frame(),
        json!({"v":2,"kind":"ch.data","id":request["id"],"payload":{"symbol":"MSFT"}})
    );
    let frame = page.layout(300, 500, 1.0).unwrap();
    assert_eq!(frame.nodes[1].text, "first tick");
    page.click(page.generation(), frame.nodes[2].on_click.unwrap())
        .unwrap();
    let closed: serde_json::Value = page.take_action_requests().unwrap()[0].frame();
    assert_eq!(closed["kind"], "ch.close");
    // A clean close carries no `error`.
    assert!(closed.get("error").is_none(), "{closed}");
    assert!(!page.receive_frame(&message).unwrap().changed);
}

#[test]
fn composing_uses_native_layout_and_commits_back_to_local_state() {
    use crate::text::input::Edit;
    for search in [false, true] {
        let module = source(
            "let renders=0;function render(){renders++;const draft=useLocal(''),sent=useLocal('');return h('view',{},h('input',{key:'draft',bind:draft,autoFocus:true,onSubmit:e=>sent.set(e.value)}),h('text',{},draft.value+'|'+sent.value+'|'+renders))}",
        );
        let module = if search {
            module.replace("h('input',{", "h('input',{type:'search',")
        } else {
            module
        };
        let mut page = ViewSession::new(&module).unwrap();
        let first = page.layout(300, 300, 1.0).unwrap();
        let id = first.nodes[1].identity.clone();
        let token = first.nodes[1].input.as_ref().unwrap().edit_token.unwrap();
        let reply = page
            .edit_input(
                token,
                &id,
                &[Edit::Replace {
                    text: "ni".into(),
                    cursor: 1,
                    composing: true,
                }],
                false,
            )
            .unwrap()
            .unwrap();
        // A composition update is input, as on the Web: the View renders with it.
        assert!(reply.needs_view_render);
        let preedit = page.prepare_native(300, 300, 1.0, false, None, Ok).unwrap();
        assert_eq!(preedit.nodes[1].text, "ni");
        assert_eq!(preedit.nodes[2].text, "ni||2");
        assert_eq!(
            preedit.nodes[1]
                .input
                .as_ref()
                .unwrap()
                .edit
                .as_ref()
                .unwrap()
                .composition,
            Some([0, 2])
        );
        let reply = page
            .edit_input(
                token,
                &id,
                &[Edit::Replace {
                    text: "你".into(),
                    cursor: 1,
                    composing: false,
                }],
                true,
            )
            .unwrap()
            .unwrap();
        assert!(reply.needs_view_render);
        let committed = page.prepare_native(300, 300, 1.0, false, None, Ok).unwrap();
        // The word is in the page before `onSubmit` runs: one render for each.
        assert_eq!(committed.nodes[2].text, "你|你|4");
        assert_eq!(
            committed.nodes[1].input.as_ref().unwrap().edit_token,
            Some(token)
        );
        assert!(page.blur_input(token, &id).unwrap());
        assert!(page.edit_input(token, &id, &[], false).unwrap().is_none());
        let blurred = page.prepare_native(300, 300, 1.0, false, None, Ok).unwrap();
        assert_eq!(blurred.nodes[1].text, "你");
        assert!(
            !blurred.nodes[1]
                .input
                .as_ref()
                .unwrap()
                .edit
                .as_ref()
                .unwrap()
                .focused
        );
    }
}

#[test]
fn input_focus_tokens_survive_reorder_but_not_disable_removal_or_reset() {
    use crate::text::input::Edit;
    let module = source(
        "globalThis.show=true;globalThis.enabled=true;globalThis.insert=false;function render(){return h('view',{},insert?h('text',{key:'new'},'new'):null,show?h('input',{key:'a',value:'canonical',disabled:!enabled,autoFocus:true}):null,h('input',{key:'b',value:'second'}))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(300, 300, 1.0).unwrap();
    let id = first.nodes[1].identity.clone();
    let token = first.nodes[1].input.as_ref().unwrap().edit_token.unwrap();
    page.edit_input(
        token,
        &id,
        &[Edit::Replace {
            text: "pending".into(),
            cursor: 1,
            composing: true,
        }],
        false,
    )
    .unwrap();
    page.eval("insert=true").unwrap();
    let reordered = page.layout(300, 300, 1.0).unwrap();
    assert_eq!(
        reordered.nodes[2].input.as_ref().unwrap().edit_token,
        Some(token)
    );
    assert_eq!(reordered.nodes[2].text, "canonicalpending");
    page.eval("enabled=false").unwrap();
    let disabled = page.layout(300, 300, 1.0).unwrap();
    assert_eq!(disabled.nodes[2].text, "canonical");
    assert!(page.edit_input(token, &id, &[], false).unwrap().is_none());
    page.eval("enabled=true").unwrap();
    let enabled = page.layout(300, 300, 1.0).unwrap();
    assert_eq!(enabled.nodes[2].input.as_ref().unwrap().edit_token, None);
    let token2 = page
        .focus_input(page.generation(), &id)
        .unwrap()
        .unwrap()
        .token;
    assert_ne!(token, token2);
    page.eval("show=false").unwrap();
    page.layout(300, 300, 1.0).unwrap();
    assert!(page.edit_input(token2, &id, &[], false).unwrap().is_none());
    page.eval("show=true").unwrap();
    let restored = page.layout(300, 300, 1.0).unwrap();
    let token3 = restored.nodes[2]
        .input
        .as_ref()
        .unwrap()
        .edit_token
        .unwrap();
    page.reset().unwrap();
    let reset = page.layout(300, 300, 1.0).unwrap();
    assert_ne!(
        reset.nodes[2].input.as_ref().unwrap().edit_token,
        Some(token3)
    );
}

#[test]
fn failed_frames_and_callback_errors_do_not_commit_candidate_editors() {
    use crate::text::input::Edit;
    let module = source(
        "globalThis.show=false;function render(){return h('view',{},show?h('input',{key:'a',autoFocus:true,value:'old',onChange(){throw Error('handler failed')}}):null)}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    // Loud, so a throwing handler fails the call rather than being reported quietly.
    page.loud = true;
    page.layout(300, 300, 1.0).unwrap();
    page.eval("show=true").unwrap();
    assert!(
        page.prepare_native::<()>(300, 300, 1.0, true, None, |_| Err("failed build".into()))
            .is_err()
    );
    let frame = page.layout(300, 300, 1.0).unwrap();
    let id = frame.nodes[1].identity.clone();
    let token = frame.nodes[1].input.as_ref().unwrap().edit_token.unwrap();
    assert!(
        page.edit_input(
            token,
            &id,
            &[Edit::Replace {
                text: "new".into(),
                cursor: 1,
                composing: false
            }],
            false
        )
        .is_err()
    );
    let reply = page.edit_input(token, &id, &[], false).unwrap().unwrap();
    assert_eq!(reply.state.text, "old");
    assert!(
        page.edit_input(token, &id, &[Edit::Value("host override".into())], false)
            .is_err()
    );
    assert_eq!(
        page.edit_input(token, &id, &[], false)
            .unwrap()
            .unwrap()
            .state
            .text,
        "old"
    );
}

#[test]
fn viewport_reveal_preserves_editor_and_rolls_back_failed_frames() {
    for scale in [1.0, 2.0] {
        let module = source(
            "function render(){return h('scroll',{},h('view',{style:{height:300}}),h('input',{'data-testid':'editor',autoFocus:true,value:'draft',style:{height:44}}),h('view',{style:{height:200}}))}",
        );
        let mut page = ViewSession::new(&module).unwrap();
        let width = (300.0 * scale) as u16;
        let frame = page.layout(width, (600.0 * scale) as u16, scale).unwrap();
        let id = frame.nodes[2].identity.clone();
        let token = frame.nodes[2].input.as_ref().unwrap().edit_token.unwrap();
        let before = page.scroll_offsets.clone();
        assert!(
            page.prepare_native::<()>(width, (120.0 * scale) as u16, scale, false, None, |_| Err(
                "failed presentation".into()
            ))
            .is_err()
        );
        assert_eq!(page.scroll_offsets, before);
        assert!(page.input_state(token, &id).is_some());
        let frame = page
            .prepare_native(width, (120.0 * scale) as u16, scale, false, None, Ok)
            .unwrap();
        assert_eq!(frame.nodes[2].visible_bounds[3], 44.0);
        assert_eq!(
            frame.nodes[2].input.as_ref().unwrap().edit_token,
            Some(token)
        );
        // Revealed with the 12 pt room a focused field keeps from the keyboard.
        assert_eq!(frame.nodes[0].scroll.as_ref().unwrap().offset, 236.0);
        assert!(
            page.edit_input(
                token,
                &id,
                &[crate::text::input::Edit::Replace {
                    text: "!".into(),
                    cursor: 1,
                    composing: false
                }],
                false
            )
            .unwrap()
            .is_some()
        );
        let scroll = frame.nodes[0].scroll.as_ref().unwrap().id.clone();
        let away = page
            .prepare_native(
                width,
                (120.0 * scale) as u16,
                scale,
                false,
                Some(&HashMap::from([(scroll, 0.0)])),
                Ok,
            )
            .unwrap();
        // Scrolled away it keeps focus, without a caret rect; the next keystroke brings it back.
        let input = away.nodes[2].input.as_ref().unwrap();
        assert!(input.edit_token.is_some() && input.geometry.is_none());
        let token = input.edit_token.unwrap();
        assert!(
            page.edit_input(
                token,
                &id,
                &[crate::text::input::Edit::Replace {
                    text: "?".into(),
                    cursor: 1,
                    composing: false
                }],
                false
            )
            .unwrap()
            .is_some()
        );
        let back = page
            .prepare_native(width, (120.0 * scale) as u16, scale, false, None, Ok)
            .unwrap();
        assert_eq!(back.nodes[0].scroll.as_ref().unwrap().offset, 236.0);
        assert!(back.nodes[2].input.as_ref().unwrap().geometry.is_some());
    }
}

#[test]
fn viewport_reveal_walks_nested_scroll_regions() {
    let module = source(
        "function render(){return h('scroll',{},h('view',{style:{height:100}}),h('scroll',{style:{height:180}},h('view',{style:{height:140}}),h('input',{autoFocus:true,value:'nested',style:{height:44}}),h('view',{style:{height:100}})),h('view',{style:{height:200}}))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let frame = page.layout(300, 500, 1.0).unwrap();
    let token = frame.nodes[4].input.as_ref().unwrap().edit_token.unwrap();
    let frame = page.layout(300, 120, 1.0).unwrap();
    assert_eq!(
        frame.nodes[4].input.as_ref().unwrap().edit_token,
        Some(token)
    );
    assert_eq!(frame.nodes[4].visible_bounds[3], 44.0);
    assert!(frame.nodes[0].scroll.as_ref().unwrap().offset > 0.0);
    assert!(frame.nodes[2].scroll.as_ref().unwrap().offset > 0.0);
}

#[test]
fn keyboard_occlusion_reveals_without_surface_resize() {
    let module = source(
        "function render(){return h('view',{},h('scroll',{style:{flexGrow:1}},h('view',{style:{height:300}}),h('input',{autoFocus:true,value:'draft',style:{height:44}}),h('view',{style:{height:200}})),h('view',{style:{height:useEnv().keyboard.height}}))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let frame = page.layout(300, 500, 1.0).unwrap();
    let token = frame.nodes[3].input.as_ref().unwrap().edit_token.unwrap();
    let mut environment = page.environment.clone();
    environment["keyboard"]["height"] = serde_json::json!(380);
    page.set_environment(environment).unwrap();
    let frame = page.prepare_native(300, 500, 1.0, false, None, Ok).unwrap();
    assert_eq!(frame.nodes[3].visible_bounds[3], 44.0);
    assert_eq!(
        frame.nodes[3].input.as_ref().unwrap().edit_token,
        Some(token)
    );
    // Revealed with the 12 pt room a focused field keeps from the keyboard.
    assert_eq!(frame.nodes[1].scroll.as_ref().unwrap().offset, 236.0);
}

#[test]
fn a_tapped_low_field_clears_the_keyboard_whichever_comes_first() {
    // The page does not pad itself for the keyboard; the field sits where it will be covered.
    let module = source(
        "function render(){return h('page',{},h('scroll',{style:{flexGrow:1}},h('view',{style:{height:300}}),h('input',{value:'1',style:{height:44}}),h('view',{style:{height:60}})))}",
    );
    let keyboard = |page: &mut ViewSession, height: u32| {
        let mut environment = page.environment.clone();
        environment["keyboard"]["height"] = serde_json::json!(height);
        page.set_environment(environment).unwrap();
        page.prepare_native(300, 500, 1.0, false, None, Ok).unwrap()
    };
    // Focus, then the keyboard rises over the field.
    let mut page = ViewSession::new(&module).unwrap();
    let frame = page.prepare_native(300, 500, 1.0, false, None, Ok).unwrap();
    let id = frame.nodes[3].identity.to_string();
    page.focus_input(page.generation(), &id).unwrap().unwrap();
    let frame = page.prepare_native(300, 500, 1.0, false, None, Ok).unwrap();
    assert_eq!(
        frame.nodes[3].bounds[1], 300.0,
        "no keyboard yet: nothing moves"
    );
    let field = keyboard(&mut page, 320).nodes[3].bounds;
    assert!(
        field[1] + field[3] <= 180.0,
        "the field clears the keyboard: {field:?}"
    );
    // Another field holds the keyboard; a tap on this one, half under it, moves focus here.
    let mut page = ViewSession::new(&module).unwrap();
    page.prepare_native(300, 500, 1.0, false, None, Ok).unwrap();
    keyboard(&mut page, 180);
    page.focus_input(page.generation(), &id).unwrap().unwrap();
    let field = page
        .prepare_native(300, 500, 1.0, false, None, Ok)
        .unwrap()
        .nodes[3]
        .bounds;
    assert!(
        field[1] + field[3] <= 320.0,
        "the field clears a keyboard already up: {field:?}"
    );
}

#[test]
fn editor_focus_paint_tracks_autofocus_blur_disable_and_failed_frames() {
    let module = source(
        "configureClasses([{name:'base',when:{},style:{backgroundColor:'#ffffff'}},{name:'focused',when:{state:'focus'},style:{backgroundColor:'#0000ff'}}]);globalThis.__focusEnabled=true;function render(){return h('input',{className:'base focused',disabled:!globalThis.__focusEnabled,autoFocus:true,style:{width:100,height:40,borderRadius:0}})}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let display = page.layout(100, 40, 1.0).unwrap();
    let id = display.nodes[0].identity.clone();
    let token = display.nodes[0].input.as_ref().unwrap().edit_token.unwrap();
    let tint = |display: DisplayList| {
        let frame = display.rasterize().unwrap();
        frame.pixels.data_as_u8_slice()[404..408].to_vec()
    };
    assert_eq!(tint(display), vec![0, 0, 255, 255]);
    page.blur_input(token, &id).unwrap();
    assert_eq!(
        tint(page.prepare_native(100, 40, 1.0, false, None, Ok).unwrap()),
        vec![255; 4]
    );
    page.focus_input(page.generation(), &id).unwrap().unwrap();
    let failed: Result<(), String> =
        page.prepare_native(100, 40, 1.0, false, None, |_| Err("injected".into()));
    assert!(failed.is_err());
    assert_eq!(
        tint(page.prepare_native(100, 40, 1.0, false, None, Ok).unwrap()),
        vec![255; 4]
    );
    page.focus_input(page.generation(), &id).unwrap().unwrap();
    assert_eq!(
        tint(page.prepare_native(100, 40, 1.0, false, None, Ok).unwrap()),
        vec![0, 0, 255, 255]
    );
    page.eval("globalThis.__focusEnabled=false; 'ok'").unwrap();
    let disabled = page.layout(100, 40, 1.0).unwrap();
    assert!(
        disabled.nodes[0]
            .input
            .as_ref()
            .unwrap()
            .edit_token
            .is_none()
    );
    // A disabled editor drops focus paint and takes the disabled field roles.
    assert_eq!(
        tint(disabled),
        crate::theme::Palette::builtin(false)
            .role(lingxia_theme::Role::SurfaceSunken)
            .to_vec()
    );
}

#[test]
fn editor_focus_paint_recomputes_when_scrolling_changes_visibility() {
    let module = source(
        "configureClasses([{name:'base',when:{},style:{backgroundColor:'#ffffff'}},{name:'focused',when:{state:'focus'},style:{backgroundColor:'#0000ff'}}]);function render(){return h('scroll',{},h('view',{style:{height:200}}),h('input',{className:'base focused',autoFocus:true,style:{height:40,borderRadius:0}}),h('view',{style:{height:160}}))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(200, 100, 1.0).unwrap();
    let scroll = first.nodes[0].scroll.as_ref().unwrap().id.clone();
    // Scrolled out of view, the editor keeps focus; its focus style is back when it returns.
    for (offset, focused) in [(200.0, true), (0.0, true), (200.0, true)] {
        let display = page
            .prepare_native(
                200,
                100,
                1.0,
                false,
                Some(&HashMap::from([(scroll.clone(), offset)])),
                Ok,
            )
            .unwrap();
        assert_eq!(
            display.nodes[2]
                .input
                .as_ref()
                .unwrap()
                .edit_token
                .is_some(),
            focused
        );
        if offset == 200.0 {
            let frame = display.rasterize().unwrap();
            assert_eq!(
                &frame.pixels.data_as_u8_slice()[804..808],
                if focused {
                    &[0, 0, 255, 255]
                } else {
                    &[255; 4]
                }
            );
        }
    }
}

#[test]
fn autofocus_waits_for_visibility_and_does_not_repeat_after_blur() {
    let module = source(
        "function render(){return h('scroll',{},h('view',{style:{height:200}}),h('input',{key:'a',value:'draft',autoFocus:true}))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(200, 100, 1.0).unwrap();
    let id = first.nodes[2].identity.clone();
    let scroll = first.nodes[0].scroll.as_ref().unwrap().id.clone();
    assert_eq!(first.nodes[2].input.as_ref().unwrap().edit_token, None);
    let visible = page
        .prepare_native(
            200,
            100,
            1.0,
            false,
            Some(&HashMap::from([(scroll.clone(), 200.0)])),
            Ok,
        )
        .unwrap();
    let token = visible.nodes[2].input.as_ref().unwrap().edit_token.unwrap();
    assert!(page.blur_input(token, &id).unwrap());
    let blurred = page.prepare_native(200, 100, 1.0, false, None, Ok).unwrap();
    assert_eq!(blurred.nodes[2].input.as_ref().unwrap().edit_token, None);
    let focused = page.focus_input(page.generation(), &id).unwrap().unwrap();
    page.edit_input(
        focused.token,
        &id,
        &[crate::text::input::Edit::Replace {
            text: "pending".into(),
            cursor: 1,
            composing: true,
        }],
        false,
    )
    .unwrap();
    let preedit = page.prepare_native(200, 100, 1.0, false, None, Ok).unwrap();
    assert!(preedit.nodes[2].text.contains("pending"));
    page.prepare_native(
        200,
        100,
        1.0,
        false,
        Some(&HashMap::from([(scroll.clone(), 0.0)])),
        Ok,
    )
    .unwrap();
    // Off screen it keeps focus and the composition; a blur there ends both.
    assert!(page.input_state(focused.token, &id).is_some());
    assert!(page.blur_input(focused.token, &id).unwrap());
    page.prepare_native(200, 100, 1.0, false, None, Ok).unwrap();
    let visible = page
        .prepare_native(
            200,
            100,
            1.0,
            false,
            Some(&HashMap::from([(scroll, 200.0)])),
            Ok,
        )
        .unwrap();
    assert_eq!(visible.nodes[2].text, "draft");
    assert_eq!(visible.nodes[2].input.as_ref().unwrap().edit_token, None);
}

#[test]
fn editor_budget_failure_preserves_the_previous_input_connection() {
    let module = source(
        "globalThis.count=1;globalThis.large=false;function render(){return h('view',{},Array.from({length:count},(_,i)=>h('input',{key:String(i),value:large?'x'.repeat(4096):'',autoFocus:i===0})))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let frame = page.layout(200, 200, 1.0).unwrap();
    let id = frame.nodes[1].identity.clone();
    let token = frame.nodes[1].input.as_ref().unwrap().edit_token.unwrap();
    for change in ["count=129", "count=100;large=true"] {
        page.eval(change).unwrap();
        let error = page.layout(200, 200, 1.0).err().unwrap();
        assert!(error.contains("VIEW_INPUT:"), "{change}: {error}");
        assert_eq!(page.input_state(token, &id).unwrap().state.text, "");
    }
}

#[test]
fn failed_input_presentation_restores_buffer_and_invalidates_the_connection() {
    use crate::text::input::Edit;
    let module = source(
        "function render(){const draft=useLocal('old');return h('view',{},h('input',{bind:draft,autoFocus:true}),h('text',{},draft.value))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let frame = page.layout(200, 200, 1.0).unwrap();
    let id = frame.nodes[1].identity.clone();
    let token = frame.nodes[1].input.as_ref().unwrap().edit_token.unwrap();
    page.edit_input(
        token,
        &id,
        &[Edit::Replace {
            text: "x".into(),
            cursor: 1,
            composing: false,
        }],
        false,
    )
    .unwrap();
    assert!(
        page.prepare_native::<()>(200, 200, 1.0, false, None, |_| Err("surface failed".into()))
            .is_err()
    );
    assert!(page.input_state(token, &id).is_none());
    let restored = page.prepare_native(200, 200, 1.0, false, None, Ok).unwrap();
    assert_eq!(restored.nodes[1].text, "old");
    assert_eq!(restored.nodes[2].text, "old");
    assert_ne!(
        restored.nodes[1].input.as_ref().unwrap().edit_token,
        Some(token)
    );
}

#[test]
fn host_undo_redo_updates_bound_values_and_failed_frames_restore_history() {
    use serde_json::{Value, json};
    let module = source(
        "function render(){const draft=useLocal('');return h('input',{bind:draft,autoFocus:true})}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let frame = page.layout(200, 100, 1.0).unwrap();
    let id = &frame.nodes[0].identity;
    let token = frame.nodes[0].input.as_ref().unwrap().edit_token.unwrap();
    let mut request = json!({"op":"edit", "identity":id, "token":token, "submit":false,
        "edits":[{"op":"replace", "text":"hello", "cursor":1, "composing":false}]});
    page.input_request(&request.to_string()).unwrap();
    page.prepare_native(200, 100, 1.0, false, None, Ok).unwrap();
    request["edits"] = json!([{"op":"undo"}]);
    let reply: Value =
        serde_json::from_str(&page.input_request(&request.to_string()).unwrap()).unwrap();
    assert_eq!(reply["state"]["text"], "");
    assert_eq!(reply["state"]["canRedo"], true);
    assert_eq!(reply["needsViewRender"], true);
    let undone = page.prepare_native(200, 100, 1.0, false, None, Ok).unwrap();
    assert_eq!(undone.nodes[0].text, "");
    request["edits"] = json!([{"op":"redo"}]);
    page.input_request(&request.to_string()).unwrap();
    assert!(
        page.prepare_native::<()>(200, 100, 1.0, false, None, |_| Err("surface failed".into()))
            .is_err()
    );
    assert!(page.input_state(token, id).is_none());
    let restored = page.prepare_native(200, 100, 1.0, false, None, Ok).unwrap();
    let new_token = restored.nodes[0]
        .input
        .as_ref()
        .unwrap()
        .edit_token
        .unwrap();
    let state = page.input_state(new_token, id).unwrap().state;
    assert_eq!(state.text, "");
    assert!(state.can_redo);
    request["token"] = json!(new_token);
    page.input_request(&request.to_string()).unwrap();
    let redone = page.prepare_native(200, 100, 1.0, false, None, Ok).unwrap();
    assert_eq!(redone.nodes[0].text, "hello");
}

/// A controlled input whose Logic echo is late gets its fill re-sent, and the host mirror may
/// have been refreshed from a frame older than the first send: the re-send must replace.
#[test]
fn a_resent_fill_of_a_controlled_input_with_a_late_echo_never_duplicates() {
    use serde_json::{Value, json};
    // `value` stays '' for the whole test: the echo never arrives in time.
    let module =
        source("function render(){return h('input',{value:'',onChange(){},autoFocus:true})}");
    let mut page = ViewSession::new(&module).unwrap();
    let frame = page.layout(200, 100, 1.0).unwrap();
    let id = &frame.nodes[0].identity;
    let token = frame.nodes[0].input.as_ref().unwrap().edit_token.unwrap();
    // What a host sends for `fill('Gate N')`, whatever its mirror holds.
    let fill = json!({"op":"edit", "identity":id, "token":token, "submit":false, "edits":[
        {"op":"finishComposition"}, {"op":"selectAll"},
        {"op":"replace", "text":"Gate N", "cursor":1, "composing":false}]})
    .to_string();
    let first: Value = serde_json::from_str(&page.input_request(&fill).unwrap()).unwrap();
    assert_eq!(first["state"]["text"], "Gate N");
    page.prepare_native(200, 100, 1.0, false, None, Ok).unwrap();
    let resent: Value = serde_json::from_str(&page.input_request(&fill).unwrap()).unwrap();
    assert_eq!(resent["state"]["text"], "Gate N");
    assert_eq!(resent["state"]["selection"], json!([6, 6]));
    let shown = page.prepare_native(200, 100, 1.0, false, None, Ok).unwrap();
    assert_eq!(shown.nodes[0].text, "Gate N");
}

#[test]
fn host_input_messages_preserve_composition_and_reject_stale_connections() {
    use serde_json::{Value, json};
    let module =
        source("function render(){const draft=useLocal('');return h('input',{bind:draft})}");
    let mut page = ViewSession::new(&module).unwrap();
    let frame = page.layout(200, 100, 1.0).unwrap();
    let id = &frame.nodes[0].identity;
    let reply: Value = serde_json::from_str(
        &page
            .input_request(
                &json!({
                    "op":"focus", "identity":id, "generation":page.generation()
                })
                .to_string(),
            )
            .unwrap(),
    )
    .unwrap();
    let token = reply["token"].as_u64().unwrap();
    let mut request = json!({"op":"edit", "identity":id, "token":token, "submit":false,
        "edits":[{"op":"replace", "text":"\u{4f60}\u{1f600}", "cursor":1, "composing":true}]});
    let reply: Value =
        serde_json::from_str(&page.input_request(&request.to_string()).unwrap()).unwrap();
    assert_eq!(reply["state"]["selection"], json!([3, 3]));
    assert_eq!(reply["state"]["composition"], json!([0, 3]));
    assert_eq!(
        reply["needsViewRender"], true,
        "the composed value is input"
    );
    request["edits"] = json!([{"op":"finishComposition"}]);
    page.input_request(&request.to_string()).unwrap();
    page.prepare_native(200, 100, 1.0, false, None, Ok).unwrap();
    let query = json!({"op":"query","identity":id,"token":token});
    assert_eq!(
        serde_json::from_str::<Value>(&page.input_request(&query.to_string()).unwrap()).unwrap()["state"]
            ["text"],
        "\u{4f60}\u{1f600}"
    );
    request["edits"] = json!(vec![json!({"op":"finishComposition"}); 65]);
    assert!(
        page.input_request(&request.to_string())
            .unwrap_err()
            .contains("too many edits")
    );
    // Only a paste may pass the input budget.
    let padded = json!({"op":"blur","identity":id,"token":token}).to_string()
        + &" ".repeat(crate::session::input_protocol::MAX_REQUEST_BYTES);
    assert!(page.input_request(&padded).unwrap_err().contains("budget"));
    assert_eq!(
        page.input_request(&json!({"op":"blur","identity":id,"token":token}).to_string())
            .unwrap(),
        "true"
    );
    assert_eq!(page.input_request(&query.to_string()).unwrap(), "null");
    assert_eq!(
        page.input_request(&json!({"op":"focus","identity":id,"generation":0}).to_string())
            .unwrap(),
        "null"
    );
}

#[test]
fn slider_events_are_numeric_generation_bound_and_commit_transactionally() {
    let module = source(
        "function render(){const value=useLocal(0);return h('slider',{'aria-label':'Volume',bind:value,min:0,max:10,step:3})}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(200, 100, 1.0).unwrap();
    let handle = first.nodes[0].range.as_ref().unwrap().on_change.unwrap();
    let generation = page.generation();
    assert!(!page.click(generation, handle).unwrap());
    assert!(!page.text_event(generation, handle, "3").unwrap());
    assert!(page.number_event(generation, handle, f64::NAN).is_err());
    assert!(page.number_event(generation, handle, 9.6).unwrap());
    assert!(
        page.prepare_native(200, 100, 1.0, true, None, |_| Err::<(), _>(
            "surface unavailable".into()
        ))
        .is_err()
    );
    assert_eq!(page.generation(), generation);
    let restored = page.layout(200, 100, 1.0).unwrap();
    assert_eq!(restored.nodes[0].range.as_ref().unwrap().value, 0.0);
    assert!(!page.number_event(generation, handle, 3.0).unwrap());
    let handle = restored.nodes[0].range.as_ref().unwrap().on_change.unwrap();
    assert!(page.number_event(page.generation(), handle, 9.6).unwrap());
    let next = page.layout(200, 100, 1.0).unwrap();
    assert_eq!(next.nodes[0].range.as_ref().unwrap().value, 10.0);
}

#[test]
fn an_unbound_slider_keeps_its_dragged_value_and_reports_each_change_once() {
    let module = source(
        "function render(){const seen=useLocal('');return h('view',{},h('slider',{'aria-label':'Volume',min:0,max:10,step:3,onChange:v=>seen.set(seen.value+v+',')}),h('slider',{'aria-label':'Free',min:0,max:10}),h('text',{},seen.value))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let range = |frame: &crate::scene::display::DisplayList, index: usize| {
        frame.nodes[index].range.clone().unwrap()
    };
    let frame = page.layout(200, 200, 1.0).unwrap();
    assert_eq!(range(&frame, 1).value, 0.0);
    assert!(
        page.number_event(page.generation(), range(&frame, 1).on_change.unwrap(), 9.6)
            .unwrap()
    );
    let frame = page.layout(200, 200, 1.0).unwrap();
    assert_eq!(range(&frame, 1).value, 10.0);
    assert_eq!(frame.nodes[3].text, "10,");
    // Snapping to the value it holds is no change: no callback.
    assert!(
        !page
            .number_event(page.generation(), range(&frame, 1).on_change.unwrap(), 9.9)
            .unwrap()
    );
    assert!(
        page.number_event(page.generation(), range(&frame, 1).on_change.unwrap(), 4.0)
            .unwrap()
    );
    let frame = page.layout(200, 200, 1.0).unwrap();
    assert_eq!(range(&frame, 1).value, 3.0);
    assert_eq!(frame.nodes[3].text, "10,3,");
    // No binding and no callback: still operable.
    assert!(
        page.number_event(page.generation(), range(&frame, 2).on_change.unwrap(), 7.0)
            .unwrap()
    );
    let frame = page.layout(200, 200, 1.0).unwrap();
    assert_eq!(range(&frame, 2).value, 7.0);
    assert_eq!(range(&frame, 1).value, 3.0);
}

#[test]
fn text_events_are_typed_generation_bound_and_safely_encoded() {
    let module = source(
        "function render(){const draft=useLocal('');return h('view',{},h('input',{bind:draft}),h('text',{},draft.value))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let frame = page.prepare_native(300, 300, 1.0, true, None, Ok).unwrap();
    let handle = frame.nodes[1].input.as_ref().unwrap().on_input.unwrap();
    let generation = page.generation();
    assert!(!page.click(generation, handle).unwrap());
    let value = "你好😀\n\"quoted\"\\suffix";
    assert!(page.text_event(generation, handle, value).unwrap());
    let next = page.prepare_native(300, 300, 1.0, true, None, Ok).unwrap();
    assert_eq!(next.nodes[2].text, value);
    assert_eq!(next.nodes[1].input.as_ref().unwrap().value, value);
    assert!(!page.text_event(generation, handle, "stale").unwrap());
    let handle = next.nodes[1].input.as_ref().unwrap().on_input.unwrap();
    assert!(
        page.text_event(page.generation(), handle, &"x".repeat(65537))
            .is_err()
    );
}

#[test]
fn bridge_needs_a_connection_and_state_then_roundtrips_actions() {
    use serde_json::json;
    let source = source(
        &(String::from(
            "function render({data,actions}){const result=useLocal('');return h('button',{onClick:async()=>{result.set(await actions.increment({step:1}))}},`${data.count}/${result.value}`)}",
        ) + "\nglobalThis.__lingxiaActionCatalog={__names:['increment'],__modes:{increment:'call'}};"),
    );
    let mut page = ViewSession::new_with_logic(&source, true).unwrap();
    let early = json!({"v":2,"kind":"res","id":"x","ok":true,"result":1});
    assert!(page.receive_frame(&early).is_err());
    page.begin_bridge().unwrap();
    assert!(page.layout(300, 500, 1.0).is_err());
    let update = page
        .write_state(state_write(
            &json!({"v":2,"kind":"state.snapshot","rev":0,"state":{"count":0}}),
        ))
        .unwrap();
    assert!(update.changed);
    let frame = page.layout(300, 500, 1.0).unwrap();
    page.click(page.generation(), frame.nodes[0].on_click.unwrap())
        .unwrap();
    let request: serde_json::Value = page.take_action_requests().unwrap()[0].frame();
    let response = json!({"v":2,"kind":"res","id":request["id"],"ok":true,"result":"done"});
    assert!(page.receive_frame(&response).unwrap().changed);
    let patch = json!({"v":2,"kind":"state.patch","baseRev":0,"rev":1,"ack":true,"ops":[{"op":"replace","path":"/count","value":1}]});
    assert_eq!(page.write_state(state_write(&patch)).unwrap().ack, Some(1));
    assert_eq!(page.layout(300, 500, 1.0).unwrap().nodes[0].text, "1/done");
    page.begin_bridge().unwrap();
    assert!(!page.ready_to_render());
    // The earlier connection's reply finds no pending call.
    assert!(!page.receive_frame(&response).unwrap().changed);
}

#[test]
fn boolean_binding_updates_only_on_accepted_current_generation_activation() {
    let source = source(
        "function render(){const v=useLocal(false);return h('checkbox',{bind:v},'Preference')}",
    );
    let mut session = ViewSession::new(&source).unwrap();
    let first = session.layout(240, 100, 1.0).unwrap();
    let generation = session.generation();
    let handle = first.nodes[0].on_click.unwrap();
    assert_eq!(first.nodes[0].checked, Some(false));
    assert!(session.click(generation, handle).unwrap());
    let second = session.layout(240, 100, 1.0).unwrap();
    assert_eq!(second.nodes[0].checked, Some(true));
    assert!(!session.click(generation, handle).unwrap());
    assert!(
        session
            .click(session.generation(), second.nodes[0].on_click.unwrap())
            .unwrap()
    );
    assert_eq!(
        session.layout(240, 100, 1.0).unwrap().nodes[0].checked,
        Some(false)
    );
}

#[test]
fn an_unbound_checkbox_owns_its_state_and_reports_each_change_once() {
    let source = source(
        "function render(){const seen=useLocal('');const n=useLocal(0);return h('view',{},h('checkbox',{onChange:v=>seen.set(seen.value+(v?'1':'0'))},'Own'),h('switch',{'aria-label':'Free'}),h('checkbox',{value:false,onChange:()=>n.set(n.value+1)},'Fixed'),h('text',{},seen.value+'|'+n.value))}",
    );
    let mut session = ViewSession::new(&source).unwrap();
    let frame = session.layout(240, 300, 1.0).unwrap();
    let own = frame.nodes[1].on_click.unwrap();
    assert_eq!(frame.nodes[1].checked, Some(false));
    assert!(session.click(session.generation(), own).unwrap());
    let frame = session.layout(240, 300, 1.0).unwrap();
    assert_eq!(frame.nodes[1].checked, Some(true));
    assert_eq!(frame.nodes[4].text, "1|0");
    // The re-render the callback caused kept the value; the next press clears it.
    assert!(
        session
            .click(session.generation(), frame.nodes[1].on_click.unwrap())
            .unwrap()
    );
    let frame = session.layout(240, 300, 1.0).unwrap();
    assert_eq!(frame.nodes[1].checked, Some(false));
    assert_eq!(frame.nodes[4].text, "10|0");
    // No binding and no onChange: still operable, and repaints without a re-render.
    assert!(
        session
            .click(session.generation(), frame.nodes[2].on_click.unwrap())
            .unwrap()
    );
    let frame = session.layout(240, 300, 1.0).unwrap();
    assert_eq!(frame.nodes[2].checked, Some(true));
    // A controlled box stays as the page says.
    assert!(
        session
            .click(session.generation(), frame.nodes[3].on_click.unwrap())
            .unwrap()
    );
    let frame = session.layout(240, 300, 1.0).unwrap();
    assert_eq!(frame.nodes[3].checked, Some(false));
    assert_eq!(frame.nodes[4].text, "10|1");
}

#[test]
fn action_response_runs_async_continuation_on_view_worker() {
    let source = source(
        "function render({actions}){const n=useLocal(0);return h('button',{onClick:async()=>{const result=await actions.increment({step:1});n.set(result.count)}},n.value)}",
    );
    let mut session = ViewSession::new(&source).unwrap();
    session
        .configure_actions(
            &serde_json::json!({"__names":["increment"],"__modes":{"increment":"call"}}),
        )
        .unwrap();
    let frame = session.layout(300, 500, 1.0).unwrap();
    session
        .click(session.generation(), frame.nodes[0].on_click.unwrap())
        .unwrap();
    let requests = session.take_action_requests().unwrap();
    assert_eq!(requests.len(), 1);
    let request: serde_json::Value = requests[0].frame();
    assert_eq!(request["params"]["step"], 1);
    let response =
        serde_json::json!({"v":2,"kind":"res","id":request["id"],"ok":true,"result":{"count":7}});
    assert!(session.receive_action_response(&response).unwrap());
    assert!(!session.receive_action_response(&response).unwrap());
    assert_eq!(session.layout(300, 500, 1.0).unwrap().nodes[0].text, "7");
    assert!(session.take_action_errors().unwrap().is_empty());
}

#[test]
fn leave_request_updates_view_and_waits_for_explicit_confirmation() {
    use serde_json::{Value, json};
    let source = source(
        "function render(){const guard=useConfirmLeave({enabled:true});return h('button',{onClick:()=>guard.leave()},guard.leaving??'editing')}",
    );
    let mut session = ViewSession::new(&source).unwrap();
    session
        .configure_actions(&json!({"__names":[],"__modes":{}}))
        .unwrap();
    session.layout(300, 500, 1.0).unwrap();
    let requests = session.take_action_requests().unwrap();
    let registration: Value = requests[0].frame();
    assert_eq!(registration["method"], "host.navigation.setLeaveGuard");
    session
        .receive_action_response(
            &json!({"v":2,"kind":"res","id":registration["id"],"ok":true,"result":null}),
        )
        .unwrap();
    assert!(session.request_leave("invalid").is_err());
    session.request_leave("home").unwrap();
    assert!(session.has_local_updates());
    let frame = session.layout(300, 500, 1.0).unwrap();
    assert_eq!(frame.nodes[0].text, "home");
    assert!(session.take_action_requests().unwrap().is_empty());
    session
        .click(session.generation(), frame.nodes[0].on_click.unwrap())
        .unwrap();
    let requests = session.take_action_requests().unwrap();
    let leave: Value = requests[0].frame();
    assert_eq!(leave["method"], "host.navigation.leave");
    assert_eq!(leave["params"]["reason"], "home");
}

#[test]
fn environment_is_atomic_immutable_and_survives_reset() {
    let source = source(
        "function render(){const env=useEnv();if(!Object.isFrozen(env.insets))throw Error('mutable');return h('text',{},JSON.stringify(env))}",
    );
    let mut page = ViewSession::new(&source).unwrap();
    let environment = serde_json::json!({"appearance":"dark","insets":{"top":24,"right":0,"bottom":16,"left":0},"keyboard":{"height":0},"os":"android","canDock":false,"language":"zh-CN","viewport":{"width":999}});
    page.set_environment(environment.clone()).unwrap();
    let mut invalid = environment.clone();
    invalid["insets"]["top"] = serde_json::json!(-1);
    assert!(page.set_environment(invalid).is_err());
    page.reset().unwrap();
    let frame = page.layout(900, 1200, 3.0).unwrap();
    let actual: serde_json::Value = serde_json::from_str(&frame.nodes[0].text).unwrap();
    assert_eq!(actual["appearance"], "dark");
    assert_eq!(
        actual["insets"],
        serde_json::json!({"top":24,"right":0,"bottom":16,"left":0,"inlineStart":0,"inlineEnd":0})
    );
    assert_eq!(actual["language"], "zh-CN");
    assert_eq!(actual["viewport"]["width"], 300.0);
    assert_eq!(actual["sizeClass"], "compact");
    let frame = page.layout(1200, 900, 1.0).unwrap();
    let actual: serde_json::Value = serde_json::from_str(&frame.nodes[0].text).unwrap();
    assert_eq!(actual["sizeClass"], "regular");
    let mut host = environment.clone();
    host["sizeClass"] = serde_json::json!("compact");
    page.set_environment(host.clone()).unwrap();
    host["sizeClass"] = serde_json::json!("invalid");
    assert!(page.set_environment(host).is_err());
    let frame = page.layout(1200, 900, 1.0).unwrap();
    let actual: serde_json::Value = serde_json::from_str(&frame.nodes[0].text).unwrap();
    assert_eq!(actual["sizeClass"], "compact");
    assert_eq!(actual["viewport"]["width"], 1200.0);
    let mut other = ViewSession::new(&source).unwrap();
    let frame = other.layout(300, 500, 1.0).unwrap();
    let actual: serde_json::Value = serde_json::from_str(&frame.nodes[0].text).unwrap();
    assert_eq!(actual["appearance"], "light");
}

#[test]
fn session_retains_state_and_rejects_stale_frame_input() {
    let source = source(
        "function render(){const n=useLocal(0);return h('button',{'data-testid':'counter',onClick:()=>n.set(n.value+1)},n.value)}",
    );
    let mut session = ViewSession::new(&source).unwrap();
    let first = session.render(300, 500, 1.0).unwrap();
    assert_eq!(first.nodes[0].text, "0");
    assert!(
        session
            .click(
                crate::session::lifecycle::CommitTicket::new(1),
                first.nodes[0].on_click.unwrap()
            )
            .unwrap()
    );
    let second = session.render(300, 500, 1.0).unwrap();
    assert_eq!(second.nodes[0].text, "1");
    assert!(
        !session
            .click(
                crate::session::lifecycle::CommitTicket::new(1),
                first.nodes[0].on_click.unwrap()
            )
            .unwrap()
    );
    assert_eq!(session.render(500, 300, 1.0).unwrap().nodes[0].text, "1");
}

#[test]
fn snapshot_gates_first_render_and_ack_does_not_depend_on_render_success() {
    use serde_json::json;
    let source = source(
        "function render({data}){if(data.fail)throw Error('bad render');return h('text',{},data.count)}",
    );
    let mut session = ViewSession::new_with_logic(&source, true).unwrap();
    assert!(
        session
            .render(300, 500, 1.0)
            .err()
            .unwrap()
            .contains("waiting for first snapshot")
    );
    session
        .write_state(state_write(
            &json!({"v":2,"kind":"state.snapshot","rev":0,"state":{"count":0}}),
        ))
        .unwrap();
    assert_eq!(session.render(300, 500, 1.0).unwrap().nodes[0].text, "0");
    let update=session.write_state(state_write(&json!({"v":2,"kind":"state.patch","baseRev":0,"rev":1,"ack":true,"ops":[{"op":"add","path":"/fail","value":true}]}))).unwrap();
    assert_eq!(update.ack, Some(1));
    assert!(session.render(300, 500, 1.0).is_err());
    assert_eq!(session.generation().get(), 1);
    session.write_state(state_write(&json!({"v":2,"kind":"state.patch","baseRev":1,"rev":2,"ops":[{"op":"remove","path":"/fail"},{"op":"replace","path":"/count","value":2}]}))).unwrap();
    assert_eq!(session.render(300, 500, 1.0).unwrap().nodes[0].text, "2");
}

#[test]
fn native_validation_failure_does_not_commit_state_or_handlers() {
    let source = source(
        "let bad=false;function render(){const n=useLocal(0);return h('button',{style:bad?{bogus:1}:{fontSize:14},onClick:()=>{n.set(n.value+1);bad=!bad}},n.value)}",
    );
    let mut session = ViewSession::new(&source).unwrap();
    let first = session.render(300, 500, 1.0).unwrap();
    let handle = first.nodes[0].on_click.unwrap();
    session
        .click(crate::session::lifecycle::CommitTicket::new(1), handle)
        .unwrap();
    assert!(session.render(300, 500, 1.0).is_err());
    assert_eq!(session.generation().get(), 1);
    session
        .click(crate::session::lifecycle::CommitTicket::new(1), handle)
        .unwrap();
    assert_eq!(session.render(300, 500, 1.0).unwrap().nodes[0].text, "1");
}
#[cfg(feature = "hot-swap")]
mod data_text_side;
#[cfg(feature = "hot-swap")]
mod dialog_room;
#[path = "editor_focus.rs"]
mod editor_focus;
#[path = "editor_focus_events.rs"]
mod editor_focus_events;
#[path = "editor_rules.rs"]
mod editor_rules;
mod flip;
mod floating_page;
#[cfg(feature = "hot-swap")]
#[path = "hot_swap.rs"]
mod hot_swap;
#[path = "input_ellipsis.rs"]
mod input_ellipsis;
#[path = "motion.rs"]
mod motion;
mod presence;
#[path = "scales.rs"]
mod scales;
#[path = "select.rs"]
mod select;
#[path = "selection_reach.rs"]
mod selection_reach;
mod size_transition;
#[path = "text_selection.rs"]
mod text_selection;
#[path = "time_field.rs"]
mod time_field;
mod top_layer;
#[path = "transition.rs"]
mod transition;

#[test]
fn the_eval_budget_scales_only_in_debug_builds() {
    use crate::protocol::limits::{EVAL_BUDGET_DEBUG_MULTIPLIER, EVAL_BUDGET_MS};
    let expected = if cfg!(debug_assertions) {
        EVAL_BUDGET_MS * EVAL_BUDGET_DEBUG_MULTIPLIER
    } else {
        EVAL_BUDGET_MS
    };
    assert_eq!(super::eval_budget().as_millis() as usize, expected);
    assert_eq!((EVAL_BUDGET_MS, EVAL_BUDGET_DEBUG_MULTIPLIER), (100, 8));
}

#[test]
fn a_render_that_runs_out_of_time_names_the_element_it_was_building() {
    hard_deadline(|| {
        short_limit();
        let module = source(
            "function Spin(){if(--__lx_b<0&&__lx_cp())throw __lx_abort;for(;;){if(--__lx_b<0&&__lx_cp())throw __lx_abort;}}\nfunction render(){return h('view',{__loc:'page.tsx:2:10'},h(Spin,{__loc:'page.tsx:3:5'}))}",
        );
        let mut page = ViewSession::new(&module).unwrap();
        let error = page.layout(100, 100, 1.0).err().unwrap();
        assert!(error.starts_with("VIEW_TIMEOUT"), "{error}");
        // Whether a checkpoint or the engine stops it, the runtime's cleanup throws at its own
        // first checkpoint and keeps the site.
        assert!(
            error.ends_with("while rendering Spin (page.tsx:3:5)"),
            "{error}"
        );
    });
}

#[test]
fn a_loop_without_checkpoints_is_stopped_where_the_engine_preempts() {
    if !<crate::engine::Active as crate::engine::Engine>::PREEMPTIBLE {
        return;
    }
    hard_deadline(|| {
        short_limit();
        // Hand-written code no compiler reached: only a native interrupt can stop it.
        let module = source("function render(){for(;;){}}");
        let mut page = ViewSession::new(&module).unwrap();
        let error = page.layout(100, 100, 1.0).err().unwrap();
        assert!(error.starts_with("VIEW_TIMEOUT"), "{error}");
    });
}

#[test]
fn a_handler_that_throws_reports_its_own_message() {
    // The engine's ReferenceError must reach the host as written.
    let module = source(
        "function render(){return h('button',{onClick:()=>{missingHelper('x')},style:{height:40}},'run')}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    page.loud = true;
    let frame = page.layout(200, 200, 1.0).unwrap();
    let run = frame.nodes.iter().find_map(|n| n.on_click).unwrap();
    let error = page.click(page.generation(), run).unwrap_err();
    assert!(error.contains("missingHelper"), "{error}");
}

#[test]
fn a_value_handler_that_throws_reports_like_a_press() {
    let module = source(
        "function render(){return h('slider',{'aria-label':'Level',min:0,max:10,value:1,onChange:()=>{missingSelect()},style:{width:200,height:40}})}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    page.loud = true;
    let frame = page.layout(240, 160, 1.0).unwrap();
    let change = frame.nodes[0].range.as_ref().unwrap().on_change.unwrap();
    let error = page
        .number_event(page.generation(), change, 2.0)
        .unwrap_err();
    assert!(error.contains("missingSelect"), "{error}");
}

#[test]
fn console_lines_from_module_code_and_handlers_reach_the_host() {
    log::set_max_level(log::LevelFilter::Trace);
    let lines = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = {
        let lines = lines.clone();
        Arc::new(move |level, message: &str| {
            lines.lock().unwrap().push((level, message.to_owned()))
        }) as crate::engine::console::ConsoleSink
    };
    let module = source(
        "console.info('loaded');function render(){return h('button',{onClick:()=>{console.log('clicked',{n:1});console.error('oops')},style:{height:40}},'log')}",
    );
    let runtime = RongJS::runtime();
    let budget = crate::engine::budget::Budget::new(&runtime);
    let mut page =
        ViewSession::with_runtime(runtime, budget, &module, false, Some(sink), None).unwrap();
    let frame = page.layout(200, 200, 1.0).unwrap();
    let log = frame.nodes.iter().find_map(|n| n.on_click).unwrap();
    assert!(page.click(page.generation(), log).unwrap());
    assert_eq!(
        *lines.lock().unwrap(),
        [
            (log::Level::Info, "loaded".to_owned()),
            (log::Level::Info, "clicked {\"n\":1}".to_owned()),
            (log::Level::Error, "oops".to_owned()),
        ]
    );
}

#[test]
fn a_handler_that_runs_out_of_time_names_no_element() {
    hard_deadline(|| {
        short_limit();
        // List rows resolve while encoding, after the page's own elements: the last of them must
        // not be blamed for a handler that spins later.
        let module = source(
            "function render(){return h('view',{},h('button',{onClick:()=>{if(--__lx_b<0&&__lx_cp())throw __lx_abort;for(;;){if(--__lx_b<0&&__lx_cp())throw __lx_abort;}},style:{height:40}},'spin'),h(List,{style:{height:120},items:[1,2,3],getKey:i=>String(i),renderItem:i=>h('text',{__loc:'page.tsx:4:7',style:{height:40}},String(i))}))}",
        );
        let mut page = ViewSession::new(&module).unwrap();
        let frame = page.layout(200, 200, 1.0).unwrap();
        let spin = frame.nodes.iter().find_map(|n| n.on_click).unwrap();
        let error = page.click(page.generation(), spin).unwrap_err();
        assert!(error.starts_with("VIEW_TIMEOUT"), "{error}");
        assert!(!error.contains("while rendering"), "{error}");
    });
}

#[test]
fn a_button_paints_its_focus_visible_classes_only_while_it_has_visible_focus() {
    let module = source(
        "configureClasses([{name:'base',when:{},style:{backgroundColor:'#ffffff'}},{name:'ring',when:{state:'focusVisible'},style:{backgroundColor:'#0000ff'}}]);function render(){return h('button',{className:'base ring',onClick(){},style:{width:100,height:40,borderRadius:0}},'Go')}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let display = page.layout(100, 40, 1.0).unwrap();
    assert!(display.nodes[0].focus_visible_style && !display.nodes[0].focus_style);
    let id = display.nodes[0].identity.clone();
    let tint = |display: DisplayList| {
        display.rasterize().unwrap().pixels.data_as_u8_slice()[4..8].to_vec()
    };
    assert_eq!(tint(display), vec![255; 4]);
    assert!(page.set_control_focus(Some(&id)).unwrap());
    assert_eq!(
        tint(page.prepare_native(100, 40, 1.0, false, None, Ok).unwrap()),
        vec![0, 0, 255, 255]
    );
    assert!(page.set_control_focus(None).unwrap());
    assert_eq!(
        tint(page.prepare_native(100, 40, 1.0, false, None, Ok).unwrap()),
        vec![255; 4]
    );
}

#[test]
fn a_focused_link_rings_each_line_piece_in_the_scene_only_while_focus_is_visible() {
    let module = source(
        "function render(){return h('text',{style:{width:120,fontSize:16}},'Read the ',h('link',{onClick(){},'data-testid':'l'},'terms of service today'),' first')}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let display = page.layout(120, 200, 1.0).unwrap();
    let link = display.nodes.iter().find(|n| n.test_id == "l").unwrap();
    let id = link.identity.clone();
    let focus = crate::theme::Palette::builtin(false).role(lingxia_theme::Role::Focus);
    let rings = |display: &DisplayList| {
        display
            .commands
            .iter()
            .filter(|paint| matches!(paint, crate::scene::paint::Paint::Border { color, .. } if *color == focus))
            .count()
    };
    assert_eq!(rings(&display), 0);
    assert!(page.set_control_focus(Some(&id)).unwrap());
    let display = page.prepare_native(120, 200, 1.0, false, None, Ok).unwrap();
    assert!(
        rings(&display) >= 2,
        "the wrapped link rings each line piece"
    );
    // One ring per line hugs the link's glyphs: 1 pt clear inline, from the ascent to just
    // under the underline, the space that hangs at the break left out.
    let pieces = display
        .nodes
        .iter()
        .find(|n| n.test_id == "l")
        .unwrap()
        .hit_rects
        .clone();
    let small = crate::protocol::scales::Scales::builtin().control_radius();
    let mut boxes = Vec::new();
    for paint in &display.commands {
        if let crate::scene::paint::Paint::Border {
            color,
            bounds: [x, y, w, h],
            widths,
            radius,
            ..
        } = paint
            && *color == focus
        {
            assert_eq!((*widths, *radius), ([2.0; 4], small + 4.0));
            // The ring's inner edge: what it encloses.
            boxes.push([x + 2.0, y + 2.0, w - 4.0, h - 4.0]);
        }
    }
    assert_eq!(boxes.len(), 2, "one ring per line: {boxes:?}");
    // The exact boxes with macOS's system font (2px focus-ring offset on both axes): "terms of"
    // then "service today". Other platforms' fonts have other metrics; the checks below hold on all.
    let expected = [
        [67.38281, -2.0, 44.0, 19.210_938],
        [-2.0, 14.0, 116.05469, 19.210_938],
    ];
    for (inner, expected) in boxes.iter().zip(expected) {
        if !cfg!(target_os = "macos") {
            break;
        }
        assert!(
            inner
                .iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 0.01),
            "{boxes:?}"
        );
    }
    for (inner, piece) in boxes.iter().zip(&pieces) {
        assert_eq!(
            inner[0],
            piece[0] - 2.0,
            "2 pt clear at the start: {inner:?} {piece:?}"
        );
        assert!(
            inner[1] >= piece[1] - 2.0 && inner[1] + inner[3] <= piece[1] + piece[3] + 2.0,
            "2 pt clear on the block axis: {inner:?} {piece:?}"
        );
    }
    // "terms of␠" ends at the break: its ring stops at the "f", a space short of the piece.
    let first_end = boxes[0][0] + boxes[0][2];
    assert!(
        first_end < pieces[0][0] + pieces[0][2] - 2.0,
        "{boxes:?} {pieces:?}"
    );
    assert_eq!(
        boxes[1][0] + boxes[1][2],
        pieces[1][0] + pieces[1][2] + 2.0,
        "2 pt clear at the end of a line with no hanging space"
    );
    assert!(page.set_control_focus_visible(Some(&id), false).unwrap());
    let display = page.prepare_native(120, 200, 1.0, false, None, Ok).unwrap();
    assert_eq!(rings(&display), 0, "a pointer-moved focus shows no ring");
}

#[test]
fn focus_a_pointer_moved_paints_focus_classes_but_not_focus_visible_ones() {
    let module = source(
        "configureClasses([{name:'base',when:{},style:{backgroundColor:'#ffffff'}},{name:'focused',when:{state:'focus'},style:{backgroundColor:'#00ff00'}},{name:'ring',when:{state:'focusVisible'},style:{backgroundColor:'#0000ff'}}]);function render(){return h('select',{className:'base focused ring','aria-label':'Plan',options:[{value:'a',label:'A'}],value:'a',onChange(){},style:{width:100,height:40,borderRadius:0}})}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let display = page.layout(100, 40, 1.0).unwrap();
    let id = display.nodes[0].identity.clone();
    let tint = |display: DisplayList| {
        display.rasterize().unwrap().pixels.data_as_u8_slice()[4..8].to_vec()
    };
    assert!(page.set_control_focus_visible(Some(&id), false).unwrap());
    assert_eq!(
        tint(page.prepare_native(100, 40, 1.0, false, None, Ok).unwrap()),
        vec![0, 255, 0, 255],
        "focus: applies, focus-visible: does not"
    );
    assert!(page.set_control_focus_visible(Some(&id), true).unwrap());
    assert_eq!(
        tint(page.prepare_native(100, 40, 1.0, false, None, Ok).unwrap()),
        vec![0, 0, 255, 255]
    );
}

#[test]
fn a_focused_select_paints_its_focus_classes_without_the_view() {
    let module = source(
        "configureClasses([{name:'base',when:{},style:{backgroundColor:'#ffffff'}},{name:'focused',when:{state:'focus'},style:{backgroundColor:'#0000ff'}}]);function render(){return h('select',{className:'base focused','aria-label':'Plan',options:[{value:'a',label:'A'}],value:'a',onChange(){},style:{width:100,height:40,borderRadius:0}})}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let display = page.layout(100, 40, 1.0).unwrap();
    assert!(display.nodes[0].focus_style);
    let id = display.nodes[0].identity.clone();
    let tint = |display: DisplayList| {
        display.rasterize().unwrap().pixels.data_as_u8_slice()[4..8].to_vec()
    };
    assert_eq!(tint(display), vec![255; 4]);
    assert!(page.set_control_focus(Some(&id)).unwrap());
    assert_eq!(
        tint(page.prepare_native(100, 40, 1.0, false, None, Ok).unwrap()),
        vec![0, 0, 255, 255]
    );
    assert!(page.set_control_focus(None).unwrap());
    assert_eq!(
        tint(page.prepare_native(100, 40, 1.0, false, None, Ok).unwrap()),
        vec![255; 4]
    );
}

#[test]
fn a_page_near_a_limit_is_warned_once() {
    // One image box covering 13.4M device pixels: 80% of the visible image budget.
    let module = source(
        "function render(){return h('view',{},h('image',{src:'big.png',alt:'',style:{width:4000,height:3355}}))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    page.layout(7680, 4320, 1.0).unwrap();
    let warnings = page.take_budget_warnings();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].starts_with("VIEW_BUDGET: this page uses 80% of `visibleImageBytes`"),
        "{warnings:?}"
    );
    page.layout(7680, 4320, 1.0).unwrap();
    assert!(page.take_budget_warnings().is_empty(), "once per page");
    assert_eq!(page.frame_metrics().cost.images, 1);
}

/// A text that cannot break past its box is named where it was written, once per element.
#[test]
fn a_text_past_its_box_is_warned_once_where_it_was_written() {
    let module = source(
        "function render(){return h('view',{style:{width:80}},h('text',{__loc:'pages/home.tsx:12:7'},'PC-ID-e2b2d792-5e3e-419a-91b0-7c2e4d1a9f33'))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    page.layout(300, 300, 1.0).unwrap();
    let warnings = page.take_budget_warnings();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].starts_with("VIEW_TEXT_OVERFLOW: <text> at pages/home.tsx:12:7 paints ")
            && warnings[0].ends_with(
                "Let it break (wrap-break-word), cut it (truncate, line-clamp-2) or hide it \
                 (overflow-hidden)."
            ),
        "{warnings:?}"
    );
    page.layout(300, 300, 1.0).unwrap();
    assert!(page.take_budget_warnings().is_empty(), "once per element");
}

#[test]
fn a_click_refused_for_a_superseded_frame_is_recorded_for_the_host() {
    let module = source(
        "function render(){const n=useLocal(0);return h('button',{onClick:()=>n.set(n.value+1)},`n ${n.value}`)}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(100, 50, 1.0).unwrap();
    let (old, handle) = (page.generation(), first.nodes[0].on_click.unwrap());
    assert!(page.click(old, handle).unwrap());
    page.layout(100, 50, 1.0).unwrap();
    let ran = page.take_clicks();
    assert_eq!(
        (ran.len(), ran[0].reresolved, ran[0].outcome),
        (1, false, Ok(true))
    );
    assert!(!page.click(old, handle).unwrap());
    assert_eq!(
        page.take_clicks()[0].outcome,
        Err("its frame was superseded before the click ran")
    );
    assert!(page.take_clicks().is_empty());
    // By control, the same tap re-resolves to its current callback; a gone control drops it.
    let identity = first.nodes[0].identity.clone();
    assert!(
        page.click_control(old, handle, &identity, None, ClickInfo::default())
            .unwrap()
    );
    assert_eq!(page.layout(100, 50, 1.0).unwrap().nodes[0].text, "n 2");
    let clicks = page.take_clicks();
    assert_eq!((clicks[0].reresolved, clicks[0].outcome), (true, Ok(true)));
    assert!(
        !page
            .click_control(old, handle, "/gone", None, ClickInfo::default())
            .unwrap()
    );
    assert_eq!(page.take_clicks()[0].outcome, Err("the control is gone"));
}

#[test]
fn a_declined_frame_keeps_a_tap_and_a_rejected_one_reverts_it() {
    let module = source(
        "function render(){const n=useLocal(0);return h('button',{onClick:()=>n.set(n.value+1),style:n.value===2?{animation:{name:'x'}}:{}},`n ${n.value}`)}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(100, 50, 1.0).unwrap();
    assert!(
        page.click(page.generation(), first.nodes[0].on_click.unwrap())
            .unwrap()
    );
    // The presenter had no target free: the tap still shows in the next frame.
    let declined = page.prepare(100, 50, 1.0, |_| Err::<(), _>(FRAME_DECLINED.to_string()));
    assert_eq!(declined.unwrap_err(), FRAME_DECLINED);
    let after = page.layout(100, 50, 1.0).unwrap();
    assert_eq!(after.nodes[0].text, "n 1");
    // A tap whose View native rejects reverts; the last good frame stays.
    assert!(
        page.click(page.generation(), after.nodes[0].on_click.unwrap())
            .unwrap()
    );
    let rejected = page.layout(100, 50, 1.0).err().unwrap();
    assert!(rejected.starts_with("VIEW_"), "{rejected}");
    assert_eq!(page.layout(100, 50, 1.0).unwrap().nodes[0].text, "n 1");
}

/// Gboard composes every Latin word: the value must reach the page while composing, and a
/// blur must keep a composition the IME reopened.
#[test]
fn composed_text_reaches_the_page_and_survives_blur_through_input_requests() {
    let module = source(
        "function render(){const name=useLocal('');return h('view',{},h('input',{key:'name',bind:name}),h('button',{key:'go',disabled:!name.value,onClick(){}},'Say '+name.value))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let frame = page.layout(300, 200, 1.0).unwrap();
    let id = frame.nodes[1].identity.clone();
    let ask = |page: &mut ViewSession, request: serde_json::Value| -> serde_json::Value {
        serde_json::from_str(&page.input_request(&request.to_string()).unwrap()).unwrap()
    };
    let generation = page.generation();
    let token = ask(
        &mut page,
        serde_json::json!({"op":"focus","identity":id,"generation":generation}),
    )["token"]
        .clone();
    let edit = |edits: serde_json::Value| serde_json::json!({"op":"edit","identity":id,"token":token,"submit":false,"edits":edits});
    for word in ["y", "ye", "yey"] {
        let reply = ask(
            &mut page,
            edit(serde_json::json!([{"op":"replace","text":word,"cursor":1,"composing":true}])),
        );
        assert_eq!(reply["needsViewRender"], true, "{word}");
    }
    let shown = page.prepare_native(300, 200, 1.0, false, None, Ok).unwrap();
    let button = shown.nodes.iter().find(|n| n.tag == "button").unwrap();
    assert_eq!(
        button.text, "Say yey",
        "the composing value reached the page"
    );
    assert!(button.on_click.is_some(), "and enabled its button");
    // Commit "hellos", then backspaces reopen the word as a composition "hell"; blur keeps it.
    ask(
        &mut page,
        edit(
            serde_json::json!([{"op":"finishComposition"},{"op":"selection","anchor":0,"focus":3},
        {"op":"replace","text":"hellos","cursor":1,"composing":false}]),
        ),
    );
    page.prepare_native(300, 200, 1.0, false, None, Ok).unwrap();
    ask(
        &mut page,
        edit(serde_json::json!([{"op":"composition","start":0,"end":6},
        {"op":"replace","text":"hell","cursor":1,"composing":true}])),
    );
    ask(
        &mut page,
        serde_json::json!({"op":"blur","identity":id,"token":token}),
    );
    let blurred = page.prepare_native(300, 200, 1.0, false, None, Ok).unwrap();
    assert_eq!(blurred.nodes[1].text, "hell");
    assert_eq!(
        blurred
            .nodes
            .iter()
            .find(|n| n.tag == "button")
            .unwrap()
            .text,
        "Say hell"
    );
}

const BURNING: &str = "function render({data}){__burn(data.burn);if(data.hang)for(;;){if(--__lx_b<0&&__lx_cp())throw __lx_abort;}return h('text',{},String(data.label))}";

/// A page whose render burns `{data.burn}` ms of this thread's CPU time in a native call, so
/// a target is exact whatever the engine's speed (the JIT tiering up mid-spec, a loaded host),
/// and loops forever on `{data.hang}`, where only the interrupt stops it.
fn burning_page() -> Option<ViewSession> {
    crate::engine::thread_clock::ThreadClock::current()?;
    let session = ViewSession::new_with_logic(&source(BURNING), true).ok()?;
    let burn = crate::engine::JSFunc::new(&session.context, |ms: f64| {
        let clock = crate::engine::thread_clock::ThreadClock::current().unwrap();
        let until = clock.elapsed().unwrap() + std::time::Duration::from_secs_f64(ms / 1000.0);
        while clock.elapsed().unwrap() < until {
            std::hint::spin_loop();
        }
    })
    .ok()?;
    session.context.global().set("__burn", burn).ok()?;
    Some(session)
}

/// A burning page past its warm-up frame, at rev 0.
fn warm_burning_page() -> Option<ViewSession> {
    let mut session = burning_page()?;
    session
        .write_state(state_write(&serde_json::json!({"v":2,"kind":"state.snapshot","rev":0,"state":{"burn":0,"label":"warm"}})))
        .ok()?;
    session.render(300, 500, 1.0).ok()?;
    Some(session)
}

thread_local! {
    /// This thread's interrupt limit, so a spec of the interrupt does not spin to the real one.
    pub(crate) static LIMIT: std::cell::Cell<Option<std::time::Duration>> = const { std::cell::Cell::new(None) };
}

/// Lays the page out, reports its `onLayout` sizes (a canvas `paint` runs once sized) and
/// paints the drawings that queued, as the host's next frame would.
pub(crate) fn painted(
    page: &mut ViewSession,
    width: u16,
    height: u16,
) -> Result<crate::DisplayList, String> {
    page.layout(width, height, 1.0)?;
    page.report_frame_events()?;
    page.prepare_native(width, height, 1.0, false, None, Ok)
}

thread_local! {
    /// This thread's frame budget, so a spec can make every render overrun.
    pub(crate) static FRAME_BUDGET: std::cell::Cell<Option<std::time::Duration>> = const { std::cell::Cell::new(None) };
}

/// Interrupts this thread's runs at one budget, for specs that spin to the limit many times.
pub(crate) fn one_budget_limit() {
    LIMIT.set(Some(super::eval_budget()));
}

/// Interrupts this thread's runs at four budgets, the scale the interrupt specs spin to.
pub(crate) fn short_limit() {
    LIMIT.set(Some(super::eval_budget() * 4));
}

/// Render, burning `budgets` of the frame budget in CPU time.
fn burn_for(
    session: &mut ViewSession,
    budgets: f64,
    rev: u64,
    label: &str,
) -> Result<String, String> {
    let ms = super::eval_budget().as_secs_f64() * 1000.0 * budgets;
    session.write_state(state_write(
        &serde_json::json!({"v":2,"kind":"state.patch","baseRev":rev-1,"rev":rev,"ops":[
        {"op":"replace","path":"/burn","value":ms},
        {"op":"replace","path":"/label","value":label}]}),
    ))?;
    session
        .render(300, 500, 1.0)
        .map(|frame| frame.nodes[0].text.clone())
}

#[test]
fn a_frame_past_its_budget_is_kept_and_warned_about_however_often() {
    let mut page = ViewSession::new_with_logic(
        // A slow render spins: a thread clock that ticks only at the scheduler quantum
        // (Windows: ~15.6 ms) reads a quick render, or a short spin under load, as no time.
        &source("function render({data}){if(String(data.label).startsWith('slow')){const t=Date.now();while(Date.now()-t<100){}}return h('text',{},String(data.label))}"),
        true,
    )
    .unwrap();
    page.write_state(state_write(
        &serde_json::json!({"v":2,"kind":"state.snapshot","rev":0,"state":{"label":"first"}}),
    ))
    .unwrap();
    page.render(300, 500, 1.0).unwrap();
    assert_eq!(page.take_overrun(), None);
    // Every render from here runs past its budget, as a heavy page does on a slow machine.
    FRAME_BUDGET.set(Some(std::time::Duration::from_nanos(1)));
    for rev in 1..=5u64 {
        let label = format!("slow {rev}");
        page.write_state(state_write(&serde_json::json!({"v":2,"kind":"state.patch","baseRev":rev-1,"rev":rev,"ops":[{"op":"replace","path":"/label","value":label}]})))
            .unwrap();
        let committed = page.generation();
        assert_eq!(page.render(300, 500, 1.0).unwrap().nodes[0].text, label);
        assert!(page.generation() != committed, "the slow frame commits");
        let warning = page.take_overrun().expect("a slow frame is warned about");
        assert!(warning.starts_with(super::OVERRUN), "{warning}");
    }
    FRAME_BUDGET.set(None);
    page.render(300, 500, 1.0).unwrap();
    assert_eq!(page.take_overrun(), None);
}

#[test]
fn a_run_past_the_limit_is_interrupted_at_once_and_a_first_render_gets_the_warm_up_budget() {
    hard_deadline(|| {
        use crate::protocol::limits::{EVAL_LIMIT_MS, EVAL_WARMUP_MULTIPLIER};
        assert_eq!((EVAL_WARMUP_MULTIPLIER, EVAL_LIMIT_MS), (2, 3000));
        short_limit();
        // First render of a fresh module: past one budget, within the warm-up budget.
        let Some(mut fresh) = burning_page() else {
            return;
        };
        let ms = super::eval_budget().as_secs_f64() * 1000.0 * 1.3;
        fresh.write_state(state_write(&serde_json::json!({"v":2,"kind":"state.snapshot","rev":0,"state":{"burn":ms,"label":"warm"}}))).unwrap();
        assert_eq!(fresh.render(300, 500, 1.0).unwrap().nodes[0].text, "warm");
        // Steady state, one run past four budgets: interrupted, no second chance.
        fresh
            .write_state(state_write(
                &serde_json::json!({"v":2,"kind":"state.patch","baseRev":0,"rev":1,"ops":[
            {"op":"replace","path":"/burn","value":0},{"op":"add","path":"/hang","value":true}]}),
            ))
            .unwrap();
        let error = fresh.render(300, 500, 1.0).map(|_| ()).unwrap_err();
        assert!(
            error.starts_with("VIEW_TIMEOUT:") && error.contains("execution limit"),
            "{error}"
        );
    });
}

#[test]
fn microtasks_past_the_budget_finish_and_only_the_limit_stops_them() {
    let spin = super::eval_budget().as_millis() + 100;
    let module = source(&format!(
        "function render(){{Promise.resolve().then(()=>{{const t=Date.now();while(Date.now()-t<{spin}){{}}}});return h('text',{{}},'done')}}"
    ));
    let mut page = ViewSession::new(&module).unwrap();
    assert_eq!(page.layout(100, 100, 1.0).unwrap().nodes[0].text, "done");
    if !<crate::engine::Active as crate::engine::Engine>::PREEMPTIBLE {
        return;
    }
    hard_deadline(|| {
        short_limit();
        // No checkpoint and no branch: only the limit ends an endless chain of jobs.
        let module = source(
            "function render(){const f=()=>Promise.resolve().then(f);f();return h('text',{},'x')}",
        );
        let mut page = ViewSession::new(&module).unwrap();
        let error = page.layout(100, 100, 1.0).err().unwrap();
        assert!(error.starts_with("VIEW_TIMEOUT"), "{error}");
    });
}

#[test]
fn a_slow_render_far_past_its_budget_keeps_its_frame_and_the_page() {
    let Some(mut page) = warm_burning_page() else {
        return;
    };
    // Five budgets: what a slow phone takes for a long render. Only a runaway reaches the limit.
    assert_eq!(burn_for(&mut page, 5.0, 1, "slow").unwrap(), "slow");
    assert!(page.take_overrun().is_some());
    assert_eq!(burn_for(&mut page, 0.2, 2, "quick").unwrap(), "quick");
}

#[test]
fn a_render_an_environment_change_caused_gets_the_warm_up_budget_once() {
    let Some(mut page) = warm_burning_page() else {
        return;
    };
    let over = |page: &mut ViewSession, rev: u64| {
        let label = burn_for(page, 1.4, rev, "slow").map_err(|_| false)?;
        match page.take_overrun() {
            Some(_) => Err(true),
            None => Ok(label),
        }
    };
    assert_eq!(over(&mut page, 1), Err(true), "steady state");
    // Appearance: the whole page renders again by design.
    let mut environment = page.environment.clone();
    environment["appearance"] = "dark".into();
    page.set_environment(environment.clone()).unwrap();
    assert_eq!(over(&mut page, 2).as_deref(), Ok("slow"));
    assert_eq!(over(&mut page, 3), Err(true), "one render only");
    // The keyboard and the insets move every frame of an animation: no allowance.
    environment["keyboard"] = serde_json::json!({"height": 300});
    environment["insets"] = serde_json::json!({"top": 0, "right": 0, "bottom": 300, "left": 0});
    page.set_environment(environment.clone()).unwrap();
    assert_eq!(over(&mut page, 4), Err(true), "the keyboard rose");
    assert_eq!(burn_for(&mut page, 0.2, 5, "quick").unwrap(), "quick");
    // The same snapshot again changes nothing.
    page.set_environment(environment.clone()).unwrap();
    assert_eq!(over(&mut page, 6), Err(true), "nothing changed");
    // Language is a whole-page change too.
    environment["language"] = "fr".into();
    page.set_environment(environment).unwrap();
    assert_eq!(over(&mut page, 7).as_deref(), Ok("slow"));
}

#[test]
fn a_render_that_throws_and_then_passes_the_limit_fails_the_page() {
    short_limit();
    let Some(clock) = crate::engine::thread_clock::ThreadClock::current() else {
        return;
    };
    let module = source(
        "function render(){return h('view',{},h('text',{key:'a'},'x'),h('text',{key:'a'},'y'))}",
    );
    let mut session = ViewSession::new_with_logic(&module, true).unwrap();
    session
        .write_state(state_write(
            &serde_json::json!({"v":2,"kind":"state.snapshot","rev":0,"state":{}}),
        ))
        .unwrap();
    let ordinary = session.render(300, 500, 1.0).err().unwrap();
    assert!(ordinary.starts_with("VIEW_KEY"), "{ordinary}");
    // The same throw, with the time limit passing while it unwinds outside the render: the
    // watchdog set the page's flag, which script may have swallowed, so the page is failed.
    let limit = super::eval_limit();
    let late = session
        .execute_frame(|| {
            let thrown = session
                .context
                .eval::<()>(Source::from_bytes(
                    "__lingxiaPrepare(__lingxiaRender, __lingxiaCreateView({}, {}, 0), {}, true)",
                ))
                .map_err(|e| crate::engine::js_error(&session.context, e));
            let start = clock.elapsed().unwrap();
            while clock.elapsed().unwrap().saturating_sub(start) < limit * 2 {
                std::hint::black_box(0u64);
            }
            thrown
        })
        .unwrap_err();
    assert!(late.starts_with("VIEW_TIMEOUT:"), "{late}");
    assert!(session.poisoned.get());
}

#[test]
fn a_replayed_write_keeps_untouched_subtrees_the_same_objects() {
    use serde_json::json;
    let source = source(
        "let last;function render({data}){const same=last===data.keep;last=data.keep;return h('text',{},String(same))}",
    );
    let mut session = ViewSession::new_with_logic(&source, true).unwrap();
    let text =
        |session: &mut ViewSession| session.render(300, 500, 1.0).unwrap().nodes[0].text.clone();
    session
        .write_state(state_write(&json!({"v":2,"kind":"state.snapshot","rev":0,
            "state":{"keep":{"a":1},"n":0}})))
        .unwrap();
    assert_eq!(text(&mut session), "false");
    session
        .write_state(state_write(
            &json!({"v":2,"kind":"state.patch","baseRev":0,"rev":1,
            "ops":[{"op":"replace","path":"/n","value":1}]}),
        ))
        .unwrap();
    assert_eq!(
        text(&mut session),
        "true",
        "the write was replayed, not the whole tree"
    );
}

#[test]
fn the_view_isolate_replays_writes_into_its_own_data() {
    use serde_json::json;
    let source = source("function render({data}){return h('text',{},JSON.stringify(data))}");
    let mut session = ViewSession::new_with_logic(&source, true).unwrap();
    // The replayed copy iterates its keys as the replica's whole tree arrives in a fresh isolate,
    // whatever serde_json's `preserve_order`.
    let rendered = |session: &mut ViewSession| {
        let text = session.render(300, 500, 1.0).unwrap().nodes[0].text.clone();
        let mut whole = ViewSession::new_with_logic(&source, true).unwrap();
        whole
            .write_state(state_write(&json!({"v":2,"kind":"state.snapshot","rev":0,
                "state":session.state.data().unwrap()})))
            .unwrap();
        let fresh = whole.render(300, 500, 1.0).unwrap().nodes[0].text.clone();
        assert_eq!(text, fresh, "a replay and a whole tree iterate alike");
        serde_json::from_str::<serde_json::Value>(&text).unwrap()
    };
    session
        .write_state(state_write(&json!({"v":2,"kind":"state.snapshot","rev":0,
            "state":{"rows":[{"n":1},{"n":2}],"keep":{"a":1}}})))
        .unwrap();
    rendered(&mut session);
    let patches = [
        json!([{"op":"replace","path":"/rows/1/n","value":5}]),
        json!([{"op":"add","path":"/rows/-","value":{"n":3}},{"op":"add","path":"/fresh/0","value":"x"},{"op":"add","path":"/b","value":1}]),
        json!([{"op":"remove","path":"/keep"},{"op":"replace","path":"/rows/0","value":{"n":0}}]),
    ];
    // Two writes before one frame, then one write per frame.
    for (index, ops) in patches.iter().enumerate() {
        let rev = index as u64 + 1;
        session
            .write_state(state_write(
                &json!({"v":2,"kind":"state.patch","baseRev":rev-1,"rev":rev,"ops":ops}),
            ))
            .unwrap();
        if rev > 1 {
            rendered(&mut session);
        }
    }
    assert_eq!(
        rendered(&mut session),
        json!({"b":1,"fresh":["x"],"rows":[{"n":0},{"n":5},{"n":3}]})
    );
    session
        .write_state(state_write(
            &json!({"v":2,"kind":"state.snapshot","rev":9,"state":{"only":true}}),
        ))
        .unwrap();
    assert_eq!(rendered(&mut session), json!({"only":true}));
}

#[test]
fn stripping_animations_copies_only_animated_records() {
    use crate::protocol::{Fields, field};
    use crate::scene::test_prelude::node;
    use serde_json::json;
    let records = vec![
        node(0, None, "root", &[(6, json!("#ffffff"))]),
        node(
            0,
            Some(0),
            "moving",
            &[(1, json!(20)), (field::ANIMATION, json!("{}"))],
        ),
    ];
    let mut render = records.clone();
    super::prepare::strip_record_animations(&mut render);
    assert!(Fields::ptr_eq(&records[0].fields, &render[0].fields));
    assert!(!Fields::ptr_eq(&records[1].fields, &render[1].fields));
    assert_eq!(*render[1].fields, vec![(1, json!(20))]);
    assert_eq!(records[1].fields.len(), 2);
}

#[test]
fn element_ids_are_one_namespace_across_list_rows() {
    let page = |rows: &str| {
        ViewSession::new(&source(&format!(
            "function render(){{return h('view',{{}},h('text',{{id:'title'}},'t'),h(List,{{items:{rows},getKey:x=>x,renderItem:x=>h('text',{{id:x}},x)}}))}}"
        )))
        .unwrap()
    };
    assert!(page("['a','b']").layout(300, 400, 1.0).is_ok());
    let error = page("['title','a']").layout(300, 400, 1.0).err().unwrap();
    assert!(
        error.contains("VIEW_ID: two elements have the id \"title\""),
        "{error}"
    );
}

#[test]
fn a_list_at_its_end_that_shrinks_to_fit_is_at_both_edges() {
    let source = source(
        "function render(){const n=useLocal(6);return h('view',{},h('button',{onClick:()=>n.set(2)},'Two rows'),h('scroll',{style:{height:100}},...Array.from({length:n.value},(_,i)=>h('view',{key:String(i),style:{height:40}}))))}",
    );
    let mut page = ViewSession::new(&source).unwrap();
    let first = page.layout(100, 300, 1.0).unwrap();
    let scroll = first.nodes.iter().find(|n| n.scroll.is_some()).unwrap();
    let id = scroll.scroll.as_ref().unwrap().id.clone();
    let max = scroll.scroll.as_ref().unwrap().max_offset;
    assert_eq!(max, 140.0);
    // The host keeps passing the offset it scrolled to while the rows shrink.
    let offsets = HashMap::from([(id, max)]);
    let at_end = page
        .prepare_native(100, 300, 1.0, false, Some(&offsets), Ok)
        .unwrap();
    let button = at_end.nodes.iter().find(|n| n.on_click.is_some()).unwrap();
    assert!(
        page.click(page.generation(), button.on_click.unwrap())
            .unwrap()
    );
    let shrunk = page
        .prepare_native(100, 300, 1.0, true, Some(&offsets), Ok)
        .unwrap();
    let scroll = shrunk.nodes.iter().find_map(|n| n.scroll.as_ref()).unwrap();
    assert_eq!(
        (scroll.offset, scroll.max_offset),
        (0.0, 0.0),
        "the offset clamps with the content"
    );
}

/// The tracker tells each edge change once, so one from a frame a newer View superseded still
/// reaches the scroll's current callback (scrolling.test.ts "many": `end=true` stuck after the
/// rows grew back).
#[test]
fn a_scroll_edge_from_a_superseded_frame_reaches_the_current_callback() {
    let source = source(
        "function render(){const n=useLocal(2),end=useLocal('');return h('view',{},h('button',{onClick:()=>n.set(12)},end.value||'none'),h('scroll',{style:{height:100},scrollEdgeAction:(e)=>end.set(e.edge+'='+e.at)},...Array.from({length:n.value},(_,i)=>h('view',{key:String(i),style:{height:40}}))))}",
    );
    let mut page = ViewSession::new(&source).unwrap();
    let first = page.layout(100, 300, 1.0).unwrap();
    let seen = page.generation();
    let scroll = first.nodes.iter().find(|n| n.scroll.is_some()).unwrap();
    let edge = crate::interaction::reach::Edge {
        handle: scroll.scroll.as_ref().unwrap().on_scroll_edge.unwrap(),
        identity: scroll.identity.to_string(),
        payload: r#"{"edge":"end","at":false}"#.into(),
    };
    let button = first.nodes.iter().find(|n| n.on_click.is_some()).unwrap();
    assert!(page.click(seen, button.on_click.unwrap()).unwrap());
    page.layout(100, 300, 1.0).unwrap();
    assert!(
        !page.text_event(seen, edge.handle, &edge.payload).unwrap(),
        "a plain event from the superseded frame is dropped"
    );
    assert!(page.scroll_edge(seen, &edge).unwrap());
    let label = |frame: &crate::DisplayList| frame.nodes.iter().any(|n| n.text == "end=false");
    assert!(
        label(&page.layout(100, 300, 1.0).unwrap()),
        "the page heard the edge"
    );
}

/// An unbound field's text lives in the core: another field taking focus keeps it, committed
/// or still composing.
#[test]
fn an_unbound_field_keeps_its_text_when_another_field_takes_focus() {
    use crate::text::input::Edit;
    for composing in [false, true] {
        let module = source(
            "function render(){return h('view',{},h('input',{key:'name','aria-label':'Name',autoFocus:true}),h('input',{key:'code','aria-label':'Code'}))}",
        );
        let mut page = ViewSession::new(&module).unwrap();
        let first = page.layout(300, 300, 1.0).unwrap();
        let name = first.nodes[1].identity.clone();
        let code = first.nodes[2].identity.clone();
        let token = first.nodes[1].input.as_ref().unwrap().edit_token.unwrap();
        page.edit_input(
            token,
            &name,
            &[Edit::Replace {
                text: "Nm".into(),
                cursor: 1,
                composing,
            }],
            false,
        )
        .unwrap();
        page.prepare_native(300, 300, 1.0, false, None, Ok).unwrap();
        let shown = page.layout(300, 300, 1.0).unwrap();
        assert!(
            page.focus_input(page.generation(), &code)
                .unwrap()
                .is_some()
        );
        let _ = shown;
        let after = page.layout(300, 300, 1.0).unwrap();
        let value = &after.nodes[1].input.as_ref().unwrap().value;
        assert_eq!(value, "Nm", "composing={composing}");
        assert_eq!(after.nodes[1].text, "Nm", "composing={composing}");
    }
}

#[test]
fn an_unbound_date_field_shows_the_users_date_not_an_empty_display() {
    use crate::text::input::Edit;
    let module = source(
        "function render(){return h('view',{},h('input',{key:'day','aria-label':'Day',type:'date',autoFocus:true}),h('input',{key:'note','aria-label':'Note'}))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(300, 300, 1.0).unwrap();
    let day = first.nodes[1].identity.clone();
    let note = first.nodes[2].identity.clone();
    let token = first.nodes[1].input.as_ref().unwrap().edit_token.unwrap();
    page.edit_input(
        token,
        &day,
        &[Edit::Replace {
            text: "2026-11-19".into(),
            cursor: 1,
            composing: false,
        }],
        false,
    )
    .unwrap();
    page.prepare_native(300, 300, 1.0, false, None, Ok).unwrap();
    page.layout(300, 300, 1.0).unwrap();
    assert!(
        page.focus_input(page.generation(), &note)
            .unwrap()
            .is_some()
    );
    let after = page.layout(300, 300, 1.0).unwrap();
    let input = after.nodes[1].input.as_ref().unwrap();
    assert_eq!(input.value, "2026-11-19");
    assert_eq!(input.display.as_deref(), Some("Nov 19, 2026"));
}

/// A button with no `active:` style: an opaque fill pressed deepens (an accent solid to its
/// pressed role, any other toward black), never lightens; a clear one takes the press layer.
#[test]
fn a_pressed_opaque_fill_deepens_in_light_and_dark_and_a_clear_one_takes_the_layer() {
    use lingxia_theme::Role;
    for dark in [false, true] {
        let source = crate::session::tests::source(
            "function render(){return h('view',{},h('button',{'data-testid':'solid',onClick(){},style:{backgroundColor:'accent-solid'}},'Send'),h('button',{'data-testid':'opaque',onClick(){},style:{backgroundColor:'#336699'}},'Go'),h('button',{'data-testid':'clear',onClick(){}},'Skip'),h('input',{'data-testid':'field','aria-label':'Name',style:{backgroundColor:'surface'}}))}",
        );
        let mut page = crate::ViewSession::new(&source).unwrap();
        let mut environment = page.environment.clone();
        environment["appearance"] = serde_json::json!(if dark { "dark" } else { "light" });
        page.set_environment(environment).unwrap();
        let display = page.layout(300, 300, 1.0).unwrap();
        let node = |id: &str| {
            display
                .nodes
                .iter()
                .find(|n| n.test_id == id)
                .unwrap()
                .clone()
        };
        let palette = page.renderer.palette.clone();
        let rects = |page: &mut crate::ViewSession, pressed: &str| -> Vec<[u8; 4]> {
            page.set_pointer_state(Some(pressed), None);
            page.layout(300, 300, 1.0)
                .unwrap()
                .commands
                .iter()
                .filter_map(|paint| match paint {
                    crate::scene::paint::Paint::Rect { color, .. } => Some(*color),
                    _ => None,
                })
                .collect()
        };
        let solid = node("solid");
        assert!(
            solid.pressed_style,
            "dark={dark}: the core draws an opaque fill's press"
        );
        let painted = rects(&mut page, &solid.identity);
        assert!(
            painted.contains(&palette.role(Role::AccentSolidPressed)),
            "dark={dark}: an accent solid deepens to its pressed role"
        );
        let opaque = node("opaque");
        assert!(opaque.pressed_style);
        let painted = rects(&mut page, &opaque.identity);
        let deep = [0x33, 0x66, 0x99].map(|c: u8| (f32::from(c) * 0.86).round() as u8);
        assert!(
            painted.contains(&[deep[0], deep[1], deep[2], 255]),
            "dark={dark}: another opaque fill mixes toward black"
        );
        assert!(
            !node("clear").pressed_style,
            "dark={dark}: a clear button keeps the platform's press layer"
        );
        // A field is not a button: pressing it places a caret and repaints nothing.
        let field = node("field");
        assert!(!field.pressed_style, "dark={dark}: a field draws no press");
        page.set_pointer_state(None, None);
        let resting = rects(&mut page, "");
        assert_eq!(
            rects(&mut page, &field.identity),
            resting,
            "dark={dark}: a pressed bg-surface field keeps its fill"
        );
    }
}

#[test]
fn a_press_names_the_text_with_an_id_under_it_and_the_offset_there() {
    let module = source(
        "function render(){const at=useLocal('none');return h('view',{},h('button',{onClick:e=>at.set(e.text?`${e.text.id}:${e.text.offset}`:'none'),style:{width:300}},h('text',{id:'body'},'abcdefghij')),h('view',{},h('button',{onClick:e=>at.set(e.text?'leak':'apart')},'Other')),h('text',{},at.value))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let frame = page.layout(400, 200, 1.0).unwrap();
    let button = frame.nodes.iter().position(|n| n.tag == "button").unwrap();
    let text = frame
        .nodes
        .iter()
        .position(|n| n.tag == "text" && n.text == "abcdefghij")
        .unwrap();
    let [x, y, w, h] = frame.nodes[text].bounds;
    let (commit, handle, identity) = (
        page.generation(),
        frame.nodes[button].on_click.unwrap(),
        frame.nodes[button].identity.clone(),
    );
    let shown = |page: &mut ViewSession| {
        let frame = page.layout(400, 200, 1.0).unwrap();
        frame.nodes.last().unwrap().text.clone()
    };
    // Past the middle of the text: the caret there sits after half its letters.
    assert!(
        page.click_control(
            commit,
            handle,
            &identity,
            Some([x + w * 0.52, y + h / 2.0]),
            ClickInfo::default()
        )
        .unwrap()
    );
    let half = shown(&mut page);
    assert!(matches!(half.as_str(), "body:5" | "body:6"), "{half}");
    assert!(
        page.click_control(
            commit,
            handle,
            &identity,
            Some([x + w - 0.5, y + h / 2.0]),
            ClickInfo::default()
        )
        .unwrap()
    );
    assert_eq!(shown(&mut page), "body:10");
    assert!(
        page.click_control(commit, handle, &identity, None, ClickInfo::keyboard(false))
            .unwrap()
    );
    assert_eq!(shown(&mut page), "none", "a key press names no text");
    // A control elsewhere pressed at the same point names no text outside its own parent.
    let frame = page.layout(400, 200, 1.0).unwrap();
    let other = frame
        .nodes
        .iter()
        .filter(|n| n.tag == "button")
        .nth(1)
        .unwrap();
    let (handle, identity) = (other.on_click.unwrap(), other.identity.clone());
    assert!(
        page.click_control(
            page.generation(),
            handle,
            &identity,
            Some([x + 1.0, y + h / 2.0]),
            ClickInfo::default()
        )
        .unwrap()
    );
    assert_eq!(shown(&mut page), "apart");
}

#[test]
fn a_press_tells_its_source_modifier_keys_and_clicks_in_a_row() {
    let module = source(
        "function render(){const heard=useLocal('-');return h('view',{},h('button',{onClick:e=>heard.set([e.source,e.detail,e.shiftKey,e.altKey,e.metaKey,e.ctrlKey,Object.isFrozen(e)].join(' '))},'Go'),h('text',{},heard.value))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let frame = page.layout(400, 200, 1.0).unwrap();
    let button = frame.nodes.iter().position(|n| n.tag == "button").unwrap();
    let (commit, handle, identity) = (
        page.generation(),
        frame.nodes[button].on_click.unwrap(),
        frame.nodes[button].identity.clone(),
    );
    let mut heard = |click| {
        assert!(
            page.click_control(commit, handle, &identity, None, click)
                .unwrap()
        );
        let frame = page.layout(400, 200, 1.0).unwrap();
        frame.nodes.last().unwrap().text.clone()
    };
    let shift_meta = Modifiers {
        shift: true,
        meta: true,
        ..Modifiers::default()
    };
    assert_eq!(
        heard(ClickInfo::pointer(PointerKind::Mouse, shift_meta, 2)),
        "mouse 2 true false true false true"
    );
    assert_eq!(
        heard(ClickInfo::keyboard(true)),
        "keyboard 1 true false false false true"
    );
    assert_eq!(
        heard(ClickInfo::assistive()),
        "assistive 1 false false false false true"
    );
    assert_eq!(
        heard(ClickInfo::default()),
        "touch 1 false false false false true"
    );
}

#[test]
fn rows_loaded_above_a_scrolled_list_leave_the_row_the_reader_sees_in_place() {
    let module = source(
        "globalThis.items=Array.from({length:40},(_,i)=>'r'+i);function render(){return h(listTag,{style:{height:120},count:items.length,itemKeys:items,height:()=>40,row:i=>h('text',{key:items[i],'data-testid':items[i],style:{height:40}},items[i])})}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(200, 120, 1.0).unwrap();
    let scroll = first.nodes[0].scroll.as_ref().unwrap().id.clone();
    let at = |page: &mut ViewSession, rebuild: bool, offset: f32| {
        let display = page
            .prepare_native(
                200,
                120,
                1.0,
                rebuild,
                Some(&HashMap::from([(scroll.clone(), offset)])),
                Ok,
            )
            .unwrap();
        let top = display
            .nodes
            .iter()
            .find(|node| node.test_id == "r10")
            .map(|node| node.bounds[1]);
        (top, display.nodes[0].scroll.as_ref().unwrap().offset)
    };
    let (before, _) = at(&mut page, false, 410.0);
    page.eval("items.unshift('n0','n1','n2')").unwrap();
    // The failed candidate saw the new keys. The retry must still rekey from the old rows.
    let failed = page.prepare_native(
        200,
        120,
        1.0,
        true,
        Some(&HashMap::from([(scroll.clone(), 410.0)])),
        |_| Err::<(), _>("presentation failed".into()),
    );
    assert_eq!(failed.unwrap_err(), "presentation failed");
    let (after, offset) = at(&mut page, true, 410.0);
    assert_eq!(after, before, "r10 stays where the reader saw it");
    assert_eq!(offset, 410.0 + 3.0 * 40.0);
}

#[test]
fn a_runtime_built_for_another_contract_refuses_even_under_this_contracts_header() {
    // A warm dev compiler started before a regen writes the old contract into the header while
    // bundling the new runtime: the runtime's own field ids must still meet this host's.
    let runtime = include_str!("runtime.js");
    let own = format!("\"{}\"", crate::protocol::VIEW_CONTRACT);
    assert!(
        runtime.contains(&own),
        "the runtime carries the contract its field ids belong to"
    );
    let other = runtime.replace(&own, "\"0000000000000000\"");
    let stale = page(&format!(
        "{other}\nfunction render(){{return h('view',{{}})}}\n__lingxiaPublish(render);"
    ));
    let error = crate::ViewSession::new(&stale).err().unwrap();
    assert!(
        error.starts_with("VIEW_COMPAT:") && error.contains("0000000000000000"),
        "{error}"
    );
    // The runtime this crate was built with loads.
    crate::ViewSession::new(&source("function render(){return h('view',{})}")).unwrap();
}

#[test]
fn a_runtime_chunk_built_for_another_contract_refuses() {
    // The warm-compiler case proper: the page requires the runtime as a shared chunk.
    let own = format!("\"{}\"", crate::protocol::VIEW_CONTRACT);
    let mut chunk_manifest = manifest();
    chunk_manifest["chunkBuildId"] = "test".into();
    let chunk = script_module(
        &include_str!("runtime.js").replace(&own, "\"0000000000000000\""),
        chunk_manifest,
    );
    let loader: crate::ChunkLoader = std::sync::Arc::new(move |path: &str| {
        (path == "_view/dev.js")
            .then(|| chunk.clone())
            .ok_or(crate::ChunkLoadError::NotFound)
    });
    let mut page_manifest = manifest();
    page_manifest["chunkBuildId"] = "test".into();
    let module = script_module(
        "require('lx:view/dev');\nfunction render(){return h('view',{})}\n__lingxiaPublish(render);",
        page_manifest,
    );
    let error = crate::ViewSession::new_with_chunks(&module, false, loader)
        .err()
        .unwrap();
    assert!(
        error.starts_with("VIEW_COMPAT:") && error.contains("0000000000000000"),
        "{error}"
    );
}

pub(crate) fn large_display(width: u16, height: u16) -> DisplayList {
    use crate::interaction::frame::PresentedFrame;
    use crate::scene::image::Bitmap;

    let module = source(
        r##"function render() {
            const corner = {position:'absolute', bottom:0, width:40, height:40};
            return h('page',{style:{backgroundColor:'#ffffff'}},
                h('text',{},'Large display'),
                h('image',{src:'photo',alt:'',style:{...corner,right:48}}),
                h('view',{style:{position:'absolute',top:0,left:0,right:0,height:48,backdropFilter:'blur(1px)'}}),
                h('button',{'data-testid':'corner',onClick(){},style:{...corner,right:96}},'Hit'),
                h('canvas',{'aria-label':'Pad',style:{...corner,right:0},paint:c=>{
                    c.fillStyle='#ff0000';
                    c.fillRect(0,0,40,40);
                }}));
        }"##,
    );
    let mut page = ViewSession::new(&module).unwrap();
    let mut display = painted(&mut page, width, height).unwrap();
    assert_eq!((display.width, display.height), (width, height));
    assert!(display.cost().glyphs > 0);
    assert!(display.requires_composition());
    display
        .bind_images(&std::collections::HashMap::from([(
            "photo".into(),
            Bitmap::from_rgba(8, 8, &[0, 0, 255, 255].repeat(64)),
        )]))
        .unwrap();
    assert_eq!(display.loaded_image_count(), 1);
    let frame = PresentedFrame::new(page.generation(), display.scale, display.nodes.clone());
    let hit = frame
        .hit([f32::from(width) - 116.0, f32::from(height) - 20.0])
        .unwrap();
    assert_eq!(display.nodes[hit].test_id, "corner");
    display
}

pub(crate) fn check_large_pixels(width: u16, height: u16, pixels: &[u8]) {
    let (w, h) = (usize::from(width), usize::from(height));
    assert_eq!(pixels.len(), w * h * 4);
    for (right, expected) in [(20, [255u8, 0, 0, 255]), (68, [0, 0, 255, 255])] {
        let at = ((h - 20) * w + w - right) * 4;
        assert_eq!(&pixels[at..at + 4], &expected);
    }
}

#[test]
fn large_displays_draw_to_the_far_corner() {
    for (width, height) in [(5120, 2880), (7680, 4320)] {
        let display = large_display(width, height);
        let (plan, flattened) = display.composition_with_count().unwrap();
        assert_eq!(flattened, 0, "the 48 px bar filters in place");
        let (plan, removed) = plan.within(crate::scene::composite::plan_budget(width, height));
        assert_eq!(removed, 0);
        assert_eq!(plan.dimensions(), (width, height));
        assert!(plan.working_bytes() <= crate::protocol::limits::COMPOSITE_BYTES as u64);
        let frame = display.rasterize().unwrap();
        check_large_pixels(width, height, frame.pixels.data_as_u8_slice());
    }
}

#[test]
fn large_displays_check_each_device_pixel_dimension_before_layout() {
    let module = source("function render(){return h('page',{},h('text',{},'Edge'))}");
    let mut page = ViewSession::new(&module).unwrap();
    for (w, h) in [(6016, 3384), (4320, 7680), (8192, 8192)] {
        let display = page.layout(w, h, 2.0).unwrap();
        assert_eq!((display.width, display.height), (w, h));
        assert!(display.composition_plan().is_ok());
    }
    for (w, h) in [(8193, 4320), (40, 8193), (0, 40), (40, 0)] {
        let error = page.layout(w, h, 2.0).err().unwrap();
        assert_eq!(page.renderer.layout(&[], w, h, 2.0).err().unwrap(), error);
        assert_eq!(
            error,
            format!("VIEW_VIEWPORT: a page is 1 to 8192 pixels a side, not {w}x{h}")
        );
    }
}
