//! An editor whose shorthand hides away from the caret: what it draws, what re-shapes, and
//! what the page and a screen reader hear.
use crate::ViewSession;
use crate::text::input::Edit;
use rong::Source;

const VALUE: &str = "a **bold** and [docs](https://x.y) end";

fn open(value: &str, runs: &str, props: &str) -> (ViewSession, String, u64) {
    let module = super::source(&format!(
        "function render(){{const s=t=>h('span',{{shorthand:true}},t);const v=useLocal({value:?});return h('view',{{}},h('textarea',{{key:'e',bind:v,autoFocus:true,'aria-label':'B',{props}style:{{width:600,height:80,fontSize:16}}}},{runs}))}}"
    ));
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(700, 200, 1.0).unwrap();
    let input = first.nodes[1].input.as_ref().unwrap();
    let id = first.nodes[1].identity.to_string();
    (page, id, input.edit_token.unwrap())
}

fn marked() -> (ViewSession, String, u64) {
    open(
        VALUE,
        "'a ',h('span',{},s('**'),'bold',s('**')),' and ',h('span',{},s('['),'docs',s('](https://x.y)')),' end'",
        "",
    )
}

/// Selects `[anchor, focus]` and lays out: the text drawn, and the texts shaped for it. The
/// reveal lands in that frame: the next one has nothing to lay out again.
fn select(page: &mut ViewSession, id: &str, token: u64, range: [u32; 2]) -> (String, usize) {
    let select = Edit::Selection {
        anchor: range[0],
        focus: range[1],
    };
    page.edit_input(token, id, &[select], false)
        .unwrap()
        .unwrap();
    page.renderer.text_cache.shaped = 0;
    let display = page.layout(700, 200, 1.0).unwrap();
    let shapes = page.renderer.text_cache.shaped;
    assert_eq!(page.frame_metrics().layout_passes, 1);
    let input = display.nodes[1].input.as_ref().unwrap();
    let shaped = display.retained.inputs[1].as_ref().unwrap();
    let shown = shaped.shown.shown_text(&input.value).into_owned();
    page.layout(700, 200, 1.0).unwrap();
    assert_eq!(
        page.frame_metrics().layout_passes,
        0,
        "settled at {range:?}"
    );
    (shown, shapes)
}

#[test]
fn the_caret_reveals_the_group_it_touches_in_the_frame_it_moves() {
    let (mut page, id, token) = marked();
    let hidden = "a bold and docs end";
    // Moving the caret without changing the reveal set hits the shape cache; entering a new group
    // shapes once.
    assert_eq!(select(&mut page, &id, token, [38, 38]), (hidden.into(), 0));
    assert_eq!(select(&mut page, &id, token, [36, 36]), (hidden.into(), 0));
    // Into the link: its whole destination shows; the bold stays hidden.
    let link = "a bold and [docs](https://x.y) end";
    assert_eq!(select(&mut page, &id, token, [17, 17]), (link.into(), 1));
    assert_eq!(select(&mut page, &id, token, [18, 18]), (link.into(), 0));
    // At a group's edge it still shows.
    assert_eq!(select(&mut page, &id, token, [15, 15]).0, link);
    assert_eq!(select(&mut page, &id, token, [14, 14]).0, hidden);
    assert_eq!(
        select(&mut page, &id, token, [6, 6]).0,
        "a **bold** and docs end"
    );
    // A range shows every group it touches.
    assert_eq!(select(&mut page, &id, token, [5, 20]).0, VALUE);
    // Blurred, all of it hides.
    page.blur_input(token, &id).unwrap();
    let display = page.layout(700, 200, 1.0).unwrap();
    let shaped = display.retained.inputs[1].as_ref().unwrap();
    assert_eq!(shaped.shown.shown_text(VALUE), "a bold and docs end");
}

#[test]
fn a_caret_between_two_marks_that_meet_shows_both() {
    let (mut page, id, token) = open(
        "**a**`b` c",
        "h('span',{},s('**'),'a',s('**')),h('span',{},s('`'),'b',s('`')),' c'",
        "",
    );
    assert_eq!(select(&mut page, &id, token, [10, 10]).0, "ab c");
    assert_eq!(select(&mut page, &id, token, [5, 5]).0, "**a**`b` c");
    assert_eq!(select(&mut page, &id, token, [6, 6]).0, "a`b` c");
}

#[test]
fn offsets_stay_in_the_source_while_the_caret_rect_follows_what_is_drawn() {
    let (mut page, id, token) = open(
        VALUE,
        "'a ',h('span',{},s('**'),'bold',s('**')),' and ',h('span',{},s('['),'docs',s('](https://x.y)')),' end'",
        "onSelectionChange:e=>{globalThis.sel=e},",
    );
    let caret = Edit::Selection {
        anchor: 36,
        focus: 36,
    };
    page.edit_input(token, &id, &[caret], false).unwrap();
    let display = page.layout(700, 200, 1.0).unwrap();
    let node = &display.nodes[1];
    let input = node.input.as_ref().unwrap();
    // A screen reader reads the source: the projection's value is the editor's text.
    assert_eq!(input.value, VALUE);
    assert_eq!(input.edit.as_ref().unwrap().text, VALUE);
    assert_eq!(input.edit.as_ref().unwrap().selection, [36, 36]);
    page.report_frame_events().unwrap();
    let reported = page
        .context
        .eval::<i32>(Source::from_bytes("globalThis.sel?globalThis.sel.start:-1"))
        .unwrap();
    assert_eq!(reported, 36, "onSelectionChange speaks source offsets");
    let caret = input.geometry.as_ref().unwrap().caret;
    // The same caret in a plain editor holding what is drawn.
    let (mut plain, plain_id, plain_token) =
        open("a bold and docs end", "'a bold and docs end'", "");
    select(&mut plain, &plain_id, plain_token, [17, 17]);
    let other = plain.layout(700, 200, 1.0).unwrap();
    let expected = other.nodes[1]
        .input
        .as_ref()
        .unwrap()
        .geometry
        .as_ref()
        .unwrap()
        .caret;
    assert!(
        (caret[0] - node.bounds[0] - (expected[0] - other.nodes[1].bounds[0])).abs() < 0.01,
        "{caret:?} vs {expected:?}"
    );
}

/// The reference paragraph: about 2,000 characters and 100 bold marks, runs rebuilt each render.
fn reference(marked: bool) -> (ViewSession, String, u64) {
    let runs = if marked {
        "...v.value.split(/(\\*\\*[^*]+\\*\\*)/).filter(Boolean).map(t=>/^\\*\\*[^*]+\\*\\*$/.test(t)?h('span',{style:{fontWeight:700}},s('**'),t.slice(2,-2),s('**')):t)"
    } else {
        ""
    };
    let value: String = (0..100).map(|_| "alpha **beta** gamma ").collect();
    let module = super::source(&format!(
        "function render(){{const s=t=>h('span',{{shorthand:true}},t);const v=useLocal({value:?});return h('view',{{}},h('textarea',{{key:'e',bind:v,autoFocus:true,'aria-label':'B',style:{{width:390,height:700,fontSize:16}}}},{runs}))}}"
    ));
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.prepare_native(400, 800, 1.0, false, None, Ok).unwrap();
    let id = first.nodes[1].identity.to_string();
    let token = first.nodes[1].input.as_ref().unwrap().edit_token.unwrap();
    (page, id, token)
}

#[test]
#[ignore = "measurement: cargo test -p lingxia-view --lib editor_runs_cost -- --ignored --nocapture"]
fn editor_runs_cost() {
    let median = |mut v: Vec<u64>| {
        v.sort_unstable();
        v[v.len() / 2]
    };
    for marked in [false, true] {
        let (mut page, id, token) = reference(marked);
        // Inside the 50th `beta`: its group shows while typing.
        let at = 50 * 21 + 10;
        let caret = Edit::Selection {
            anchor: at,
            focus: at,
        };
        page.edit_input(token, &id, &[caret], false).unwrap();
        page.prepare_native(400, 800, 1.0, false, None, Ok).unwrap();
        let (mut total, mut view, mut layout, mut text, mut shapes) =
            (vec![], vec![], vec![], vec![], vec![]);
        for _ in 0..40 {
            let typed = Edit::Replace {
                text: "x".into(),
                cursor: 1,
                composing: false,
            };
            page.edit_input(token, &id, &[typed], false).unwrap();
            page.renderer.text_cache.shaped = 0;
            page.prepare_native(400, 800, 1.0, false, None, Ok).unwrap();
            let m = page.frame_metrics();
            total.push(m.total_us);
            view.push(m.view_us);
            layout.push(m.layout_us);
            text.push(m.text_us);
            shapes.push(page.renderer.text_cache.shaped as u64);
        }
        println!(
            "keystroke, {}: total {} us, view {} us, layout {} us (text {} us), shapes {}",
            if marked { "100 marks" } else { "plain" },
            median(total),
            median(view),
            median(layout),
            median(text),
            median(shapes),
        );
        // Caret moves past the typed text: out of a group, into the next, then within it.
        let (mut within, mut across, mut within_shapes, mut across_shapes) =
            (vec![], vec![], vec![], vec![]);
        let (mut caret_view, mut caret_layout) = (vec![], vec![]);
        for step in 0..20u32 {
            let base = (60 + step) * 21 + 40;
            for offset in [3, 10, 11] {
                let caret = Edit::Selection {
                    anchor: base + offset,
                    focus: base + offset,
                };
                page.edit_input(token, &id, &[caret], false).unwrap();
                page.renderer.text_cache.shaped = 0;
                page.prepare_native(400, 800, 1.0, false, None, Ok).unwrap();
                let (time, shaped) = (
                    page.frame_metrics().total_us,
                    page.renderer.text_cache.shaped as u64,
                );
                caret_view.push(page.frame_metrics().view_us);
                caret_layout.push(page.frame_metrics().layout_us);
                if offset == 11 {
                    within.push(time);
                    within_shapes.push(shaped);
                } else {
                    across.push(time);
                    across_shapes.push(shaped);
                }
            }
        }
        println!(
            "caret, {}: within a group {} us ({} shapes), into or out of one {} us ({} shapes); view {} us, layout {} us",
            if marked { "100 marks" } else { "plain" },
            median(within),
            median(within_shapes),
            median(across),
            median(across_shapes),
            median(caret_view),
            median(caret_layout),
        );
    }
}
