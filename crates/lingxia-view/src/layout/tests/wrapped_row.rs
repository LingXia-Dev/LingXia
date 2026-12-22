//! A list row whose label wraps: the row is as tall as the lines its label paints.

use crate::scene::paint::Paint;

const LABEL: &str = "h('text',{'data-testid':'label',style:{fontSize:17,lineHeight:'22px',overflowWrap:'break-word'}},'Router address')";

fn bounds(display: &crate::DisplayList, id: &str) -> [f32; 4] {
    display
        .nodes
        .iter()
        .find(|node| node.test_id == id)
        .unwrap_or_else(|| panic!("{id}"))
        .bounds
}

/// The distinct baselines the page's text paints on.
fn painted_lines(display: &crate::DisplayList) -> usize {
    let mut baselines: Vec<f32> = display
        .commands
        .iter()
        .filter_map(|paint| match paint {
            Paint::Text { glyphs, .. } => Some(glyphs.iter().map(|glyph| glyph.y)),
            _ => None,
        })
        .flatten()
        .collect();
    baselines.sort_by(f32::total_cmp);
    baselines.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    baselines.len()
}

/// A 361pt row: a 40.5pt tile, a `grow shrink basis-0 min-w-0` label column, then a fixed end
/// box. The half-point tile puts the column on a half point, so rounding its edges makes it
/// up to a point narrower than the width flex gave it.
#[test]
fn a_row_grows_to_the_lines_its_label_paints() {
    // The label's one-line width, rounded up to a whole point.
    let one_line = bounds(
        &crate::ViewSession::new(&crate::session::tests::source(&format!(
            "function render(){{return h('view',{{style:{{alignItems:'flex-start'}}}},{LABEL})}}"
        )))
        .unwrap()
        .layout(393, 852, 1.0)
        .unwrap(),
        "label",
    )[2];
    // Columns just under that whole point fit the label on one line while their rounded
    // box is a point narrower.
    for under in [0.001, 0.01, 0.05, 0.1, 0.2] {
        let end = 361.0 - 32.0 - 40.5 - 24.0 - (one_line - under);
        let source = crate::session::tests::source(&format!(
            "function render(){{return h('view',{{style:{{paddingLeft:16,paddingRight:16}}}},
                h('view',{{'data-testid':'row',style:{{flexDirection:'row',alignItems:'center',columnGap:12,paddingLeft:16,paddingRight:16,paddingTop:10,paddingBottom:10,minHeight:52}}}},
                    h('view',{{style:{{width:40.5,height:40,flexShrink:0}}}}),
                    h('view',{{style:{{flexGrow:1,flexShrink:1,flexBasis:0,minWidth:0}}}},{LABEL}),
                    h('view',{{style:{{width:{end},height:24,flexShrink:0}}}})))}}"
        ));
        let mut page = crate::ViewSession::new(&source).unwrap();
        for scale in [1.0, 3.0] {
            let display = page
                .layout((393.0 * scale) as u16, (852.0 * scale) as u16, scale)
                .unwrap();
            let lines = painted_lines(&display);
            let (row, label) = (bounds(&display, "row"), bounds(&display, "label"));
            assert!(
                row[3] >= lines as f32 * 22.0 + 20.0 - 0.5 && label[3] >= lines as f32 * 22.0 - 0.5,
                "{under} under {one_line}pt at scale {scale}: {lines} painted lines, row {row:?}, label {label:?}"
            );
            assert_eq!(
                lines, 1,
                "{under} under {one_line}pt at scale {scale}: one line, as measured"
            );
        }
    }
}

/// The label of [`a_row_grows_to_the_lines_its_label_paints`], `style` added, in a column a
/// hair under its one-line width on a half point; the page at `scale`.
fn hair_under(style: &str, scale: f32) -> crate::DisplayList {
    let one_line = bounds(
        &crate::ViewSession::new(&crate::session::tests::source(&format!(
            "function render(){{return h('view',{{style:{{alignItems:'flex-start'}}}},{LABEL})}}"
        )))
        .unwrap()
        .layout(393, 852, 1.0)
        .unwrap(),
        "label",
    )[2];
    let label = LABEL
        .replace(
            "overflowWrap:'break-word'",
            &format!("overflowWrap:'break-word',{style}"),
        )
        .replace(
            "'Router address'",
            "h('span',{'data-testid':'run'},'Router address')",
        );
    let source = crate::session::tests::source(&format!(
        "function render(){{return h('view',{{style:{{flexDirection:'row',paddingLeft:40.5}}}},
            h('view',{{style:{{width:{},minWidth:0}}}},{label}))}}",
        one_line - 0.01
    ));
    crate::ViewSession::new(&source)
        .unwrap()
        .layout((393.0 * scale) as u16, (852.0 * scale) as u16, scale)
        .unwrap()
}

#[test]
fn a_one_line_label_a_hair_under_its_width_is_not_cut() {
    for scale in [1.0, 3.0] {
        let display = hair_under("whiteSpace:'nowrap',textOverflow:'ellipsis'", scale);
        let label = display
            .nodes
            .iter()
            .find(|node| node.test_id == "label")
            .unwrap();
        assert!(
            !label.truncated,
            "at scale {scale}: no ellipsis on a label that fits as measured"
        );
    }
}

#[test]
fn a_right_aligned_label_ends_on_its_painted_edge() {
    for scale in [1.0, 3.0] {
        let display = hair_under("textAlign:'right'", scale);
        let [x, _, width, _] = bounds(&display, "label");
        let [run_x, _, run_width, _] = bounds(&display, "run");
        let (edge, ink) = (x + width, run_x + run_width);
        assert!(
            (ink - edge).abs() < 0.05,
            "at scale {scale}: its last glyph ends at {ink}, its box at {edge}"
        );
    }
}

/// The border counts once: a bordered box's centred label sits in its middle, and a right-aligned
/// one ends inside its right border.
#[test]
fn a_bordered_box_aligns_its_label_inside_its_border() {
    let source = crate::session::tests::source(
        "function box(id,textAlign){return h('text',{'data-testid':id,style:{width:80,borderWidth:4,textAlign}},
            h('span',{'data-testid':id+'-run'},'29'))}
        function render(){return h('view',{style:{alignItems:'flex-start'}},box('left','left'),box('center','center'),box('right','right'))}",
    );
    let mut page = crate::ViewSession::new(&source).unwrap();
    for scale in [1.0, 3.0] {
        let display = page
            .layout((393.0 * scale) as u16, (852.0 * scale) as u16, scale)
            .unwrap();
        for (id, share) in [("left", 0.0), ("center", 0.5), ("right", 1.0)] {
            let [x, _, width, _] = bounds(&display, id);
            let [run_x, _, run_width, _] = bounds(&display, &format!("{id}-run"));
            let wanted = x + 4.0 + (width - 8.0 - run_width) * share;
            assert!(
                (run_x - wanted).abs() < 0.05,
                "at scale {scale}: the {id} label starts at {run_x}, not {wanted}"
            );
        }
    }
}

/// A centred button whose centred label wraps: each line sits in the middle of the content box.
#[test]
fn a_wrapped_centred_label_centres_each_line() {
    let source = crate::session::tests::source(
        "function render(){return h('view',{style:{alignItems:'flex-start'}},
            h('button',{'data-testid':'button',style:{width:120,flexDirection:'row',justifyContent:'center',alignItems:'center',paddingLeft:16,paddingRight:16,borderWidth:1}},
                h('text',{style:{fontSize:17,lineHeight:'22px',textAlign:'center'}},
                    h('span',{'data-testid':'first'},'Change'),' ',h('span',{'data-testid':'second'},'address'))))}",
    );
    let mut page = crate::ViewSession::new(&source).unwrap();
    for scale in [1.0, 3.0] {
        let display = page
            .layout((393.0 * scale) as u16, (852.0 * scale) as u16, scale)
            .unwrap();
        let [x, _, width, _] = bounds(&display, "button");
        let middle = x + width / 2.0;
        let (first, second) = (bounds(&display, "first"), bounds(&display, "second"));
        assert!(
            second[1] > first[1],
            "at scale {scale}: two lines, {first:?} {second:?}"
        );
        for (name, [line_x, _, line_width, _]) in [("Change", first), ("address", second)] {
            let centre = line_x + line_width / 2.0;
            assert!(
                (centre - middle).abs() <= 0.5,
                "at scale {scale}: \"{name}\" is centred on {centre}, the button's content on {middle}"
            );
        }
    }
}
