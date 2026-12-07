//! A growing name beside a figure in a wrapping row, at large text: the figure keeps the line
//! while the name's longest word fits beside it, and goes under it once that word does not.

/// Text at 1.5× its authored size.
const LARGE: [[u32; 2]; 2] = [[0, 0], [16384, 24576]];

fn laid_out(width: u32, cell: &str, name: &str, word: &str) -> crate::DisplayList {
    let mut page = crate::ViewSession::new(&crate::session::tests::source(&format!(
        "function render(){{return h('view',{{}},
            h('view',{{'data-testid':'line',style:{{flexDirection:'row',flexWrap:'wrap',alignItems:'baseline',columnGap:12,width:{width}}}}},
                h('view',{{'data-testid':'cell',style:{{{cell}}}}},h('text',{{'data-testid':'name',style:{{fontSize:17}}}},'{name}')),
                h('view',{{'data-testid':'figure',style:{{flexShrink:0}}}},h('text',{{style:{{fontSize:17,whiteSpace:'nowrap'}}}},'$3,150.00'))),
            h('view',{{style:{{flexDirection:'row'}}}},h('text',{{'data-testid':'word',style:{{fontSize:17,whiteSpace:'nowrap'}}}},'{word}')))}}"
    )))
    .unwrap();
    page.set_environment(serde_json::json!({"appearance":"light","insets":{"top":0,"right":0,"bottom":0,"left":0},"keyboard":{"height":0},"os":"ios","language":"en","canDock":false,"textScale":LARGE}))
        .unwrap();
    page.layout(400, 800, 1.0).unwrap()
}

fn bounds(display: &crate::DisplayList, id: &str) -> [f32; 4] {
    display
        .nodes
        .iter()
        .find(|node| node.test_id == id)
        .unwrap_or_else(|| panic!("{id}"))
        .bounds
}

/// `flex-1`: grow, shrink, a zero basis, and the automatic minimum a row keeps.
const FLEX_1: &str = "flexGrow:1,flexShrink:1,flexBasis:'0%'";

/// The other spellings of a growing name with a min-content floor: `grow basis-0`, and
/// `grow basis-0 min-w-min`. No `basis-min` is needed.
const FROM_NOTHING: [&str; 3] = [
    FLEX_1,
    "flexGrow:1,flexBasis:0",
    "flexGrow:1,flexBasis:0,minWidth:'min-content'",
];

#[test]
fn a_flex_1_name_lets_the_figure_share_its_line_while_its_longest_word_fits() {
    for (cell, name, word) in FROM_NOTHING.into_iter().flat_map(|cell| {
        [
            (cell, "Kestrel & Co", "Kestrel"),
            (cell, "Atlas Freight Logistics", "Logistics"),
        ]
    }) {
        for width in (140..=420).step_by(10) {
            let display = laid_out(width, cell, name, word);
            let [_, cell_top, cell_width, cell_height] = bounds(&display, "cell");
            let [_, figure_top, figure_width, _] = bounds(&display, "figure");
            let longest = bounds(&display, "word")[2];
            let fits = longest + 12.0 + figure_width <= width as f32 + 0.5;
            let shares = figure_top < cell_top + cell_height - 0.5;
            assert_eq!(
                shares, fits,
                "{cell} {name} at {width}: word {longest}, figure {figure_width}, cell {cell_width}"
            );
            // The name never breaks inside its longest word while the line has room for it.
            if longest <= width as f32 {
                assert!(
                    bounds(&display, "name")[2] >= longest - 0.5,
                    "{cell} {name} at {width}: {cell_width} < {longest}"
                );
            }
        }
    }
}

/// The control: `min-w-0` takes the automatic minimum away, so the figure never leaves the line
/// and the name breaks inside its word instead.
#[test]
fn with_min_w_0_the_figure_never_wraps_and_the_word_breaks() {
    let tight = (140..=420).step_by(10).find(|&width| {
        let display = laid_out(
            width,
            &format!("{FLEX_1},minWidth:0"),
            "Atlas Freight Logistics",
            "Logistics",
        );
        let [_, cell_top, _, cell_height] = bounds(&display, "cell");
        let longest = bounds(&display, "word")[2];
        let [_, figure_top, figure_width, _] = bounds(&display, "figure");
        longest + 12.0 + figure_width > width as f32 && figure_top < cell_top + cell_height - 0.5
    });
    assert!(
        tight.is_some(),
        "some width keeps the figure beside a name too narrow for its word"
    );
}
