//! The gap between Chinese or Japanese and the letters and digits beside it, as it is laid out,
//! broken, painted and selected.
use crate::scene::paint::Paint;

/// The gap at 16 px.
const GAP: f32 = 2.0;
const MIXED: &str = "使用iPhone拍照后，会自动同步到iCloud，占用约128MB空间，升级到4.2版后可通过support@example.com联系我们。";

fn page(render: &str) -> crate::ViewSession {
    crate::ViewSession::new(&crate::session::tests::source(&format!(
        "function render(){{return {render}}}"
    )))
    .unwrap()
}

fn node<'a>(display: &'a crate::DisplayList, id: &str) -> &'a crate::scene::node::NodeSnapshot {
    display.nodes.iter().find(|n| n.test_id == id).unwrap()
}

/// How much wider `child` lays out with gaps than without.
fn widened(child: &str) -> f32 {
    let row = |value: &str| {
        format!(
            "h('view',{{style:{{flexDirection:'row',alignItems:'flex-start',textAutospace:'{value}'}}}},{child})"
        )
    };
    let width = |value: &str| {
        let display = page(&row(value)).layout(2000, 200, 1.0).unwrap();
        node(&display, "p").bounds[2]
    };
    width("normal") - width("no-autospace")
}

#[test]
fn a_page_of_a_runtime_without_gaps_lays_out_as_it_did() {
    use crate::protocol::field::TEXT_AUTOSPACE;
    // What the 0.41.0 runtime writes for the page in the fixture.
    let recorded: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/text-autospace.0.41.json"
    ))
    .unwrap();
    let records = crate::protocol::decode_strict(recorded["wire"].as_array().unwrap()).unwrap();
    let drawn = |root: Option<&str>| {
        let mut records = records.clone();
        if let Some(value) = root {
            records[0].fields.set(TEXT_AUTOSPACE, value.into());
        }
        let display = crate::Renderer::default()
            .layout(&records, 400, 400, 1.0)
            .unwrap();
        let glyphs: Vec<_> = display
            .retained
            .commands
            .iter()
            .filter_map(|paint| match paint {
                Paint::Text { glyphs, .. } => Some(glyphs),
                _ => None,
            })
            .flatten()
            .map(|glyph| (glyph.id, glyph.x, glyph.y))
            .collect();
        let bounds: Vec<_> = display.nodes.iter().map(|node| node.bounds).collect();
        (bounds, glyphs)
    };
    let old = drawn(None);
    assert!(old == drawn(Some("no-autospace")), "{:?}", old.0);
    assert!(old != drawn(Some("normal")), "the page has borders");
}

#[test]
fn each_border_adds_an_eighth_of_its_own_size() {
    let text = |style: &str, children: &str| {
        widened(&format!(
            "h('text',{{'data-testid':'p',style:{{fontSize:16{style}}}}},{children})"
        ))
    };
    // Boxes are whole pixels wide.
    let near = |width: f32, gaps: f32| (width - gaps).abs() <= 1.0;
    assert!(near(text("", "'涨了20%的，约3个'"), 4.0 * GAP));
    assert!(near(text(",letterSpacing:3", "'中A中A中A'"), 5.0 * GAP));
    let large = "'中文',h('span',{style:{fontSize:32}},'ABC'),'中文'";
    assert!(near(text("", large), GAP + 2.0 * GAP));
    assert_eq!(text("", "'已有 3 个 A 型'"), 0.0);
    assert_eq!(text("", "'שלום 使用GPU渲染'"), 0.0);
    assert_eq!(text(",fontFamily:'monospace'", "'中A中A中A'"), 0.0);
}

#[test]
fn fields_of_a_fixed_width_and_hidden_text_have_no_gap() {
    for field in [
        "h('input',{'data-testid':'p','aria-label':'Day',type:'date',value:'2026-10-29'})",
        "h('input',{'data-testid':'p','aria-label':'Time',type:'time',value:'09:30'})",
        "h('select',{'data-testid':'p','aria-label':'Kind',value:'a',options:[{value:'a',label:'第3种A型'}]})",
    ] {
        assert_eq!(widened(field), 0.0, "{field}");
    }
    let advance = |props: &str| {
        let mut page = page(&format!(
            "h('view',{{}},h('input',{{'aria-label':'Code',value:'中A中A'{props}}}))"
        ));
        let display = page.layout(400, 100, 1.0).unwrap();
        let input = display.retained.inputs.iter().flatten().next().unwrap();
        input.layout.full_width()
    };
    let off = ",style:{textAutospace:'no-autospace'}";
    assert!(advance("") > advance(off) + 3.0);
    assert_eq!(
        advance(",type:'password'"),
        advance(&format!(",type:'password'{off}"))
    );
}

#[test]
fn a_line_ends_at_its_last_character_in_text_and_editor_alike() {
    for align in ["start", "center", "right"] {
        let style = format!(
            "width:'100%',fontSize:16,padding:0,borderWidth:0,userSelect:'text',textAlign:'{align}'"
        );
        let editor = style.replace("userSelect:'text',", "");
        let mut page = page(&format!(
            "h('view',{{}},h('text',{{style:{{{style}}}}},'{MIXED}'),h('textarea',{{'aria-label':'Note',value:'{MIXED}',style:{{{editor}}}}}))"
        ));
        let mut at_gap = 0;
        for width in 170..420 {
            let display = page.layout(width, 900, 1.0).unwrap();
            let text = display
                .retained
                .selectables
                .iter()
                .flatten()
                .next()
                .unwrap();
            let editor = display.retained.inputs.iter().flatten().next().unwrap();
            let places = text.places.as_ref().unwrap();
            let mut ends = Vec::new();
            for line in text.layout.lines() {
                let metrics = line.metrics();
                let gap = places.gap_at(line.text_range().end);
                at_gap += usize::from(gap > 0.0);
                let content = metrics.advance - metrics.hanging_advance - gap;
                let free = f32::from(width) - content;
                assert!(free >= -0.1, "{width}: {free}");
                let start = match align {
                    "center" => free / 2.0,
                    "right" => free,
                    _ => 0.0,
                };
                assert!((metrics.offset - start).abs() < 0.1, "{align} {width}");
                let shown = &MIXED[line.text_range()];
                assert!(!shown.starts_with(['，', '。']), "{width}: {shown}");
                assert!(
                    shown.contains("support@example.com")
                        || !(shown.contains("support") || shown.contains("example")),
                    "{width}: {shown}"
                );
                ends.push(line.text_range().end);
            }
            let typed: Vec<_> = editor.layout.lines().map(|l| l.text_range().end).collect();
            assert_eq!(ends, typed, "{width}");
        }
        assert!(at_gap > 20, "{at_gap}");
    }
}

#[test]
fn a_box_that_shrinks_to_mixed_text_keeps_its_lines() {
    let text = |style: &str| {
        format!(
            "h('text',{{style:{{fontSize:16,lineHeight:'20px',userSelect:'text'{style}}}}},'{MIXED}')"
        )
    };
    let mut page = page(&format!(
        "h('view',{{}},{},{})",
        text(""),
        text(",alignSelf:'flex-start'")
    ));
    for width in 150..500 {
        let display = page.layout(width, 900, 1.0).unwrap();
        let [column, shrunk] = [1, 2].map(|index| {
            let layout = &display.retained.selectables[index].as_ref().unwrap().layout;
            assert_eq!(
                display.nodes[index].bounds[3],
                layout.len() as f32 * 20.0,
                "{width}"
            );
            layout
                .lines()
                .map(|line| line.text_range().end)
                .collect::<Vec<_>>()
        });
        assert_eq!(column, shrunk, "{width}");
    }
}

#[test]
fn a_runs_background_and_underline_end_at_its_last_letter() {
    let paint = |autospace: &str| {
        let display = page(&format!(
            "h('text',{{style:{{fontSize:16,color:'#000000',textAutospace:'{autospace}'}}}},'运行',h('span',{{style:{{backgroundColor:'#ffff00',fontFamily:'monospace'}}}},'npm'),'之后打开',h('link',{{'data-testid':'l',onClick(){{}}}},'Help'),'查看')"
        ))
        .layout(600, 100, 1.0)
        .unwrap();
        let rects: Vec<_> = display
            .retained
            .commands
            .iter()
            .filter_map(|paint| match paint {
                // Not the page's own.
                Paint::Rect { bounds, .. } if bounds[2] < 600.0 => Some(bounds[2]),
                _ => None,
            })
            .collect();
        let hit = node(&display, "l").hit_rects[0][2];
        (rects, hit)
    };
    let (gapped, plain) = (paint("normal"), paint("no-autospace"));
    assert_eq!(gapped.0.len(), 2, "{:?}", gapped.0);
    for (gapped, plain) in gapped.0.iter().zip(&plain.0) {
        assert!((gapped - plain).abs() < 0.05, "{gapped} {plain}");
    }
    assert!((gapped.1 - plain.1).abs() < 0.05);
}

#[test]
fn a_background_and_an_underline_go_on_across_a_gap() {
    let rects = |autospace: &str| -> Vec<[f32; 4]> {
        page(&format!(
            "h('text',{{style:{{fontSize:16,color:'#000000',textAutospace:'{autospace}'}}}},'请',h('span',{{style:{{backgroundColor:'#ffff00',textDecorationLine:'underline'}}}},'查看Help文档'),'后')"
        ))
        .layout(600, 100, 1.0)
        .unwrap()
        .retained
        .commands
        .iter()
        .filter_map(|paint| match paint {
            // Not the page's own.
            Paint::Rect { bounds, .. } if bounds[2] < 600.0 => Some(*bounds),
            _ => None,
        })
        .collect()
    };
    let (gapped, plain) = (rects("normal"), rects("no-autospace"));
    // A font of its own for Chinese has its own underline, so the line has a piece a font.
    assert_eq!(gapped.len(), plain.len(), "{gapped:?} {plain:?}");
    let ends = |[x, _, width, _]: [f32; 4]| (x, x + width);
    for (gapped, plain) in [
        (&gapped[..1], &plain[..1]), // the background
        (&gapped[1..], &plain[1..]), // the underline
    ] {
        for pair in gapped.windows(2) {
            let (end, start) = (ends(pair[0]).1, pair[1][0]);
            assert!((end - start).abs() < 0.01, "a hole at {end}: {gapped:?}");
        }
        let across = |rects: &[[f32; 4]]| (rects[0][0], ends(rects[rects.len() - 1]).1);
        let ((from, to), (plain_from, plain_to)) = (across(gapped), across(plain));
        assert_eq!(from, plain_from);
        let wider = to - plain_to;
        assert!((wider - 2.0 * GAP).abs() < 0.05, "{wider}");
    }
}

#[test]
fn a_caret_beside_a_gap_keeps_its_offset_and_a_selection_stays_in_its_line() {
    let mut session = page(&format!(
        "h('view',{{}},h('text',{{'data-testid':'p',style:{{width:'100%',fontSize:16,userSelect:'all'}}}},'{MIXED}'))"
    ));
    for width in 170..260 {
        let display = session.layout(width, 900, 1.0).unwrap();
        let text = node(&display, "p").clone();
        session
            .select_text(
                session.generation(),
                &text.identity,
                [text.bounds[0] + 1.0, text.bounds[1] + 1.0],
            )
            .unwrap();
        assert_eq!(session.selected_text().as_deref(), Some(MIXED));
        let selected = session.layout(width, 900, 1.0).unwrap();
        for rect in &node(&selected, "p")
            .text_selection
            .as_ref()
            .unwrap()
            .selection
        {
            assert!(rect[0] + rect[2] <= f32::from(width) + 0.1, "{width}");
        }
    }

    let carets = |autospace: &str| {
        let display = page(&format!(
            "h('input',{{'aria-label':'Name',value:'中A文',style:{{fontSize:16,textAutospace:'{autospace}'}}}})"
        ))
        .layout(300, 60, 1.0)
        .unwrap();
        let layout = &display.retained.inputs[0].as_ref().unwrap().layout;
        [0, 3, 4, 7].map(|byte| {
            let caret = parley::editing::Cursor::from_byte_index(
                layout,
                byte,
                parley::Affinity::Downstream,
            );
            caret.geometry(layout, 0.0).x0 as f32
        })
    };
    let (gapped, plain) = (carets("normal"), carets("no-autospace"));
    for (at, shift) in [0.0, GAP, 2.0 * GAP, 2.0 * GAP].into_iter().enumerate() {
        let moved = gapped[at] - plain[at];
        assert!((moved - shift).abs() < 0.1, "{at}: {gapped:?} {plain:?}");
    }
}

#[test]
fn a_cut_text_has_no_gap_before_its_ellipsis() {
    // Where each character of the one line stands.
    let line = |text: &str, autospace: &str, width: u32| -> Vec<f32> {
        let display = page(&format!(
            "h('view',{{}},h('text',{{style:{{width:{width},fontSize:16,whiteSpace:'nowrap',textOverflow:'ellipsis',textAutospace:'{autospace}'}}}},'{text}'))"
        ))
        .layout(600, 100, 1.0)
        .unwrap();
        let mut places: Vec<f32> = (display.retained.commands.iter())
            .filter_map(|paint| match paint {
                Paint::Text { glyphs, .. } => Some(glyphs.iter().map(|glyph| glyph.x)),
                _ => None,
            })
            .flatten()
            .collect();
        places.sort_by(f32::total_cmp);
        places
    };
    let whole = line("查看Help文档", "normal", 500);
    assert_eq!(whole.len(), 8);
    let mut cuts = std::collections::BTreeSet::new();
    for width in 30..110 {
        let cut = line("查看Help文档", "normal", width);
        let kept = cut.len() - 1;
        if cut.len() == whole.len() || kept == 0 {
            continue;
        }
        for (at, (cut, whole)) in cut.iter().zip(&whole).enumerate() {
            // The ellipsis stands where the next character would, were there no gap before it.
            let gap = if at == kept && [2, 6].contains(&at) {
                GAP
            } else {
                0.0
            };
            assert!(
                (whole - gap - cut).abs() < 0.3,
                "{width}, {at}: {cut} {whole}"
            );
        }
        cuts.insert(kept);
    }
    assert!(cuts.contains(&2) && cuts.contains(&6), "{cuts:?}");

    // Hebrew leaves the whole text without gaps, so the part before it has none either.
    for width in 40..110 {
        let text = "查看Help文档שלום";
        assert_eq!(
            line(text, "normal", width),
            line(text, "no-autospace", width)
        );
    }
}

#[test]
fn a_gap_leaves_the_height_of_lines_as_it_is() {
    // Lines of 24.375.
    let height = |autospace: &str, clamp: &str| {
        let display = page(&format!(
            "h('view',{{}},h('text',{{'data-testid':'p',style:{{width:200,fontSize:15,lineHeight:1.625,textAutospace:'{autospace}'{clamp}}}}},'第一行文字使用GPU渲染，每一步都会自动保存下来'))"
        ))
        .layout(300, 300, 1.0)
        .unwrap();
        node(&display, "p").bounds[3]
    };
    for clamp in ["", ",lineClamp:2", ",lineClamp:4"] {
        let plain = height("no-autospace", clamp);
        assert!(plain > 40.0);
        assert_eq!(height("normal", clamp), plain, "{clamp}");
    }
}

#[test]
fn an_editors_caret_at_a_line_end_and_its_scroll_ignore_the_gap_there() {
    use crate::text::input::Edit;
    // The first line ends at the border: 64 px of text, and a gap past it.
    let walked = |autospace: &str, width: u16| {
        let mut page = page(&format!(
            "h('view',{{}},h('textarea',{{'aria-label':'Note',value:'中文中文Hello',autoFocus:true,style:{{width:'100%',height:100,fontSize:16,padding:0,borderWidth:0,textAutospace:'{autospace}'}}}}))"
        ));
        let first = page.layout(width, 200, 1.0).unwrap();
        let id = first.nodes[1].identity.clone();
        let token = first.nodes[1].input.as_ref().unwrap().edit_token.unwrap();
        [(4, true), (2, false)].map(|(at, line_end)| {
            let edit = Edit::Caret {
                anchor: at,
                focus: at,
                line_end,
                column: None,
            };
            page.edit_input(token, &id, &[edit], false)
                .unwrap()
                .unwrap();
            let display = page.layout(width, 200, 1.0).unwrap();
            let input = display.nodes[1].input.as_ref().unwrap();
            let geometry = input.geometry.as_ref().unwrap();
            assert_eq!(geometry.line[0], 0, "{width}");
            (geometry.caret, input.scroll_offset)
        })
    };
    for width in 64..=68 {
        let gapped = walked("normal", width);
        assert_eq!(gapped, walked("no-autospace", width), "{width}");
        assert_eq!(gapped[1].1, [0.0; 2], "back from the end at {width}");
    }
}

#[test]
fn what_an_input_method_composes_has_no_gap_at_its_edges() {
    use crate::text::input::Edit;
    let typed = |autospace: &str, composing: bool, text: &str| {
        let mut page = crate::ViewSession::new(&crate::session::tests::source(&format!(
            "function render(){{const name=useLocal('用A字文');return h('view',{{}},h('input',{{'aria-label':'Name',bind:name,autoFocus:true,style:{{fontSize:16,textAutospace:'{autospace}'}}}}))}}"
        )))
        .unwrap();
        let first = page.layout(300, 100, 1.0).unwrap();
        let id = first.nodes[1].identity.clone();
        let token = first.nodes[1].input.as_ref().unwrap().edit_token.unwrap();
        let edits = [
            Edit::Selection {
                anchor: 3,
                focus: 3,
            },
            Edit::Replace {
                text: text.into(),
                cursor: 1,
                composing,
            },
        ];
        page.edit_input(token, &id, &edits, false).unwrap().unwrap();
        let display = page.prepare_native(300, 100, 1.0, false, None, Ok).unwrap();
        display.retained.inputs[1]
            .as_ref()
            .unwrap()
            .layout
            .full_width()
    };
    let gaps =
        |composing, text| typed("normal", composing, text) - typed("no-autospace", composing, text);
    // The two around the A stay.
    for (composing, text, expected) in [(true, "ni", 2.0), (false, "你", 2.0), (false, "ni", 4.0)]
    {
        let width = gaps(composing, text);
        assert!((width - expected * GAP).abs() < 0.1, "{text}: {width}");
    }
}

#[test]
fn a_long_chat_of_mixed_text_stacks_rows_as_high_as_their_lines() {
    let mut page = page(&format!(
        "h('view',{{style:{{height:600}}}},h(listTag,{{count:1000,style:{{height:600}},row:i=>h('text',{{style:{{fontSize:16,flexShrink:0,lineHeight:'20px',userSelect:'text',textWrap:'pretty'}}}},'第'+i+'条：{MIXED}')}}))"
    ));
    for width in [240, 337, 375] {
        let display = page.layout(width, 600, 1.0).unwrap();
        let rows: Vec<_> = display
            .retained
            .selectables
            .iter()
            .zip(display.nodes.iter())
            .filter_map(|(text, node)| Some((text.as_ref()?.layout.len(), node.bounds)))
            .collect();
        assert!(rows.len() > 2);
        for (lines, bounds) in &rows {
            assert!((bounds[3] - *lines as f32 * 20.0).abs() < 1.0, "{width}");
        }
        for pair in rows.windows(2) {
            let bottom = pair[0].1[1] + pair[0].1[3];
            assert!((pair[1].1[1] - bottom).abs() < 1.0, "{width}");
        }
    }
}
