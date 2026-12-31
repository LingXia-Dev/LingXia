//! `text-wrap: balance` and `text-wrap: pretty`.
use super::lines_with;

const TITLES: [&str; 3] = [
    "全国多地气温骤降，气象部门提醒市民及时添衣保暖",
    "A quieter way to follow the news you care about",
    "新版本 3.2 发布：同步更快，离线也能阅读",
];

const PARAGRAPHS: [&str; 2] = [
    "修改保存以后会同步到你的其他设备，通常只需要几秒钟，没有网络时会在恢复连接后继续。",
    "Changes are saved as you make them and reach your other devices within a few seconds.",
];

fn width_of(line: &str) -> f32 {
    let source = crate::session::tests::source(&format!(
        "function render(){{return h('view',{{style:{{alignItems:'flex-start'}}}},h('text',{{style:{{fontSize:16,whiteSpace:'pre'}}}},{}))}}",
        serde_json::to_string(line.trim_end()).unwrap()
    ));
    let mut page = crate::ViewSession::new(&source).unwrap();
    page.layout(4000, 100, 1.0).unwrap().nodes[1].bounds[2]
}

/// The widest and the narrowest line.
fn spread(lines: &[String]) -> (f32, f32) {
    lines.iter().fold((0.0, f32::MAX), |(wide, narrow), line| {
        let width = width_of(line);
        (width.max(wide), width.min(narrow))
    })
}

#[test]
fn balance_evens_out_a_title_in_as_many_lines() {
    let mut evened = 0;
    for title in TITLES {
        for width in (130..360).step_by(23) {
            let plain = lines_with(title, width as f32, "");
            let balanced = lines_with(title, width as f32, ",textWrap:'balance'");
            assert_eq!(balanced.concat(), title);
            assert_eq!(balanced.len(), plain.len(), "{width}: {balanced:?}");
            let ((plain_wide, plain_narrow), (wide, narrow)) = (spread(&plain), spread(&balanced));
            assert!(wide <= plain_wide + 0.1, "{width}: {balanced:?}");
            evened += usize::from(wide - narrow < plain_wide - plain_narrow - 8.0);
        }
    }
    assert!(evened > 5, "{evened}");
}

#[test]
fn balance_leaves_long_and_clamped_text_and_whole_addresses_alone() {
    let long = TITLES[0].repeat(6);
    let plain = lines_with(&long, 200.0, "");
    assert!(plain.len() > 6);
    assert_eq!(lines_with(&long, 200.0, ",textWrap:'balance'"), plain);

    // Cut text keeps no layout to read, so by where its glyphs are drawn.
    let clamped = |style: &str| {
        let source = crate::session::tests::source(&format!(
            "function render(){{return h('view',{{}},h('text',{{style:{{fontSize:16,width:130,lineClamp:2{style}}}}},'{}'))}}",
            TITLES[0]
        ));
        let mut page = crate::ViewSession::new(&source).unwrap();
        let display = page.layout(400, 400, 1.0).unwrap();
        let mut glyphs = Vec::new();
        for paint in display.commands.iter() {
            if let crate::scene::paint::Paint::Text { glyphs: run, .. } = paint {
                glyphs.extend(run.iter().map(|glyph| [glyph.x, glyph.y]));
            }
        }
        glyphs
    };
    let cut = clamped("");
    assert!(cut.len() > 8);
    assert_eq!(clamped(",textWrap:'balance'"), cut);

    for link in ["support@example.com", "https://example.com/help/start"] {
        let title = format!("如有任何疑问请写信或访问 {link} 联系我们");
        for width in (250..420).step_by(17) {
            let whole = |lines: &[String]| lines.iter().any(|line| line.contains(link));
            let lines = lines_with(&title, width as f32, ",textWrap:'balance'");
            assert!(
                whole(&lines) || !whole(&lines_with(&title, width as f32, "")),
                "{width}: {lines:?}"
            );
        }
    }
}

/// Whether a paragraph ends in one character or one word.
fn ends_alone(lines: &[String]) -> bool {
    let last = lines.last().unwrap().trim();
    if last.is_ascii() {
        !last.contains(' ')
    } else {
        last.chars().filter(|c| c.is_alphanumeric()).count() == 1
    }
}

#[test]
fn pretty_leaves_no_character_or_short_word_alone_on_the_last_line() {
    let mut helped = 0;
    for text in PARAGRAPHS {
        for width in 220..330 {
            let plain = lines_with(text, width as f32, "");
            let pretty = lines_with(text, width as f32, ",textWrap:'pretty'");
            assert_eq!(pretty.concat(), text);
            assert_eq!(pretty.len(), plain.len(), "{width}: {pretty:?}");
            if ends_alone(&plain) {
                helped += 1;
                assert!(!ends_alone(&pretty), "{width}: {pretty:?}");
                let kept = plain.len() - 2;
                assert_eq!(pretty[..kept], plain[..kept], "{width}");
            } else {
                assert_eq!(pretty, plain, "{width}");
            }
        }
    }
    assert!(helped > 3, "{helped}");
}

#[test]
fn a_box_that_shrinks_to_its_text_is_as_high_as_the_lines_it_draws() {
    for wrap in ["balance", "pretty"] {
        for text in TITLES.into_iter().chain(PARAGRAPHS) {
            let source = crate::session::tests::source(&format!(
                "function render(){{return h('view',{{}},h('text',{{style:{{userSelect:'text',alignSelf:'flex-start',fontSize:16,lineHeight:'20px',textWrap:'{wrap}'}}}},'{text}'))}}"
            ));
            let mut page = crate::ViewSession::new(&source).unwrap();
            for width in (120..400).step_by(7) {
                let display = page.layout(width, 900, 1.0).unwrap();
                let layout = &display.retained.selectables[1].as_ref().unwrap().layout;
                let bounds = display.nodes[1].bounds;
                assert_eq!(bounds[3], layout.len() as f32 * 20.0, "{wrap} {width}");
                for line in layout.lines() {
                    let metrics = line.metrics();
                    assert!(
                        metrics.advance - metrics.hanging_advance <= bounds[2] + 0.1,
                        "{wrap} {width}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_box_that_shrinks_to_its_text_keeps_the_last_lines_of_its_column() {
    let word = "responsibilities";
    let least = width_of(word) / 0.4;
    let filler =
        "we all read a few more of the notes about how the work is going and what is on our";
    let mut disputed = 0;
    for skipped in 0..12 {
        let words: Vec<_> = filler.split(' ').skip(skipped).chain([word]).collect();
        let text = words.join(" ");
        let source = crate::session::tests::source(&format!(
            "function render(){{const t=s=>h('text',{{style:{{fontSize:16,userSelect:'text',textWrap:'pretty',...s}}}},'{text}');return h('view',{{}},t({{}}),t({{alignSelf:'flex-start'}}))}}"
        ));
        let mut page = crate::ViewSession::new(&source).unwrap();
        for width in least as u16 - 4..least as u16 + 30 {
            let display = page.layout(width, 900, 1.0).unwrap();
            let [column, shrunk] = [1, 2].map(|index| {
                let layout = &display.retained.selectables[index].as_ref().unwrap().layout;
                let ends = layout.lines().map(|line| line.text_range().end);
                ends.collect::<Vec<_>>()
            });
            assert_eq!(column, shrunk, "{skipped} {width}");
            let plain = lines_with(&text, f32::from(width), "");
            disputed += usize::from(
                f32::from(width) > least
                    && plain.last().unwrap() == word
                    && spread(&plain).0 <= least,
            );
        }
    }
    assert!(disputed > 0);
}

#[test]
fn an_editor_wraps_plainly_and_one_text_keeps_each_way_apart() {
    let title = TITLES[1];
    let source = crate::session::tests::source(&format!(
        "function render(){{const box={{width:260,padding:0,borderWidth:0,fontSize:16}};return h('view',{{}},h('text',{{style:{{...box,userSelect:'text'}}}},'{title}'),h('view',{{style:{{textWrap:'balance'}}}},h('text',{{style:{{...box,userSelect:'text'}}}},'{title}'),h('textarea',{{value:'{title}','aria-label':'Title',style:box}})))}}"
    ));
    let mut page = crate::ViewSession::new(&source).unwrap();
    let display = page.layout(400, 400, 1.0).unwrap();
    let ends = |layout: &parley::Layout<crate::text::RunBrush>| -> Vec<usize> {
        layout.lines().map(|line| line.text_range().end).collect()
    };
    let texts: Vec<_> = display.retained.selectables.iter().flatten().collect();
    let editor = display.retained.inputs.iter().flatten().next().unwrap();
    assert_ne!(ends(&texts[0].layout), ends(&texts[1].layout));
    assert_eq!(ends(&texts[0].layout), ends(&editor.layout));
}
