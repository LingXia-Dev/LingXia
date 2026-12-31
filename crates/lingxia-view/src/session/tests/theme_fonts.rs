//! Text drawn in the font files of the page's theme, told apart by how wide each font is.
use super::{painted, source};
use crate::ViewSession;
use crate::protocol::scales::Scales;
use crate::scene::paint::Paint;
use crate::test_font::{Folder, TestFont};
use serde_json::{Value, json};
use std::path::Path;

fn list(folder: &Folder, names: &[&str]) -> Value {
    names
        .iter()
        .map(|name| folder.at(name).to_string_lossy().into_owned())
        .collect()
}

/// An environment whose theme draws `sans`, `serif` and `mono` in `families`.
fn dressed(revision: u64, families: Value) -> Value {
    let mut scales = Scales::builtin().push();
    scales["revision"] = revision.into();
    scales["families"] = families;
    json!({
        "appearance": "light",
        "insets": {"top": 0, "right": 0, "bottom": 0, "left": 0},
        "keyboard": {"height": 0},
        "pointer": "coarse",
        "os": "unknown",
        "language": "en",
        "canDock": false,
        "textScale": [[0.0, 0.0], [16384.0, 16384.0]],
        "scales": scales,
    })
}

fn width(frame: &crate::DisplayList, id: &str) -> f32 {
    frame.nodes.iter().find(|n| n.test_id == id).unwrap().bounds[2]
}

/// A page of texts of three characters in 10 points, each with its test id and style. It declares
/// `Brand` with `@font-face`.
fn page(texts: &[(&str, &str)]) -> ViewSession {
    let texts: String = texts
        .iter()
        .map(|(id, style)| {
            format!(",h('text',{{'data-testid':'{id}',style:{{fontSize:10,{style}}}}},'abc')")
        })
        .collect();
    ViewSession::new(&source(&format!(
        "configureFonts([{{family:'Brand',src:'brand.ttf'}}]);\
         function render(){{return h('view',{{style:{{alignItems:'flex-start'}}}}{texts})}}"
    )))
    .unwrap()
}

/// The id of the data each glyph run is drawn from, and whether it is made bolder than drawn.
fn runs(frame: &crate::DisplayList) -> Vec<(u64, bool)> {
    frame
        .commands
        .iter()
        .filter_map(|paint| match paint {
            Paint::Text { font, embolden, .. } => Some((font.data.id(), *embolden)),
            _ => None,
        })
        .collect()
}

/// How wide the text is that the page's first canvas fills.
fn filled_width(page: &ViewSession) -> f64 {
    use kurbo::Shape;
    let drawing = page.renderer.canvases.get(1).unwrap();
    let mut items = drawing.items();
    items
        .find_map(|item| match item {
            crate::scene::canvas::Item::Fill { path, .. } => Some(path.bounding_box().width()),
            _ => None,
        })
        .unwrap()
}

fn is_open(path: &Path) -> bool {
    crate::text::theme_fonts::is_open(path)
}

#[test]
fn the_first_frame_is_drawn_in_the_fonts_of_the_theme() {
    let folder = Folder::new(vec![
        ("sans.ttf", TestFont::new("Brand", "abc", 1000)),
        ("bold.ttf", TestFont::new("Brand", "abc", 2000).weight(700)),
        ("mono.ttf", TestFont::new("Code", "abc", 1500)),
    ]);
    let mut page = page(&[
        ("sans", ""),
        ("bold", "fontWeight:700"),
        ("mono", "fontFamily:'monospace'"),
        ("system", "fontFamily:'system-ui'"),
        ("own", "fontFamily:'Unknown, sans-serif'"),
    ]);
    let families = json!([
        list(&folder, &["sans.ttf", "bold.ttf"]),
        null,
        list(&folder, &["mono.ttf"])
    ]);
    page.set_environment(dressed(1, families)).unwrap();
    let frame = page.layout(300, 300, 1.0).unwrap();
    for (id, wide) in [
        ("sans", 30.0),
        ("bold", 60.0),
        ("mono", 45.0),
        ("own", 30.0),
    ] {
        assert_eq!(width(&frame, id), wide, "{id}");
    }
    assert!(
        width(&frame, "system") < 30.0,
        "system-ui stays the platform's"
    );
    assert!(runs(&frame).iter().all(|(_, embolden)| !embolden));
}

#[test]
fn a_variable_font_draws_each_weight_itself() {
    let folder = Folder::new(vec![
        ("plain.ttf", TestFont::new("Brand", "abc", 1000)),
        (
            "every.ttf",
            TestFont::new("Brand", "abc", 1000).weights(100, 900),
        ),
    ]);
    // At 700 the second is 1.3 times as wide as at 400; its outlines stay as they are.
    for (file, made_bold, text, ink) in [
        ("plain.ttf", true, 30.0, 29.0 + 2.0 * 10.0 / 48.0),
        ("every.ttf", false, 39.0, 35.0),
    ] {
        let mut page = page(&[("bold", "fontWeight:700")]);
        let families = json!([list(&folder, &[file]), null, null]);
        page.set_environment(dressed(1, families)).unwrap();
        let frame = page.layout(300, 300, 1.0).unwrap();
        assert_eq!(width(&frame, "bold"), text, "{file}");
        let bold: Vec<bool> = runs(&frame).into_iter().map(|(_, bold)| bold).collect();
        assert_eq!(bold, [made_bold], "{file}");

        let mut page = ViewSession::new(&source(
            "function render(){return h('canvas',{'aria-label':'Pad',style:{width:90,height:40},\
             paint:ctx=>{ctx.font='bold 10px sans-serif';ctx.fillText('abc',0,20)}})}",
        ))
        .unwrap();
        let families = json!([list(&folder, &[file]), null, null]);
        page.set_environment(dressed(1, families)).unwrap();
        painted(&mut page, 100, 100).unwrap();
        let wide = filled_width(&page);
        assert!((wide - ink).abs() < 0.01, "{file} on a canvas: {wide}");
    }
}

#[test]
fn a_font_of_the_page_and_one_of_the_theme_may_have_one_name() {
    let folder = Folder::new(vec![("theme.ttf", TestFont::new("Brand", "abc", 1000))]);
    let mut page = page(&[("theme", ""), ("page", "fontFamily:'Brand, serif'")]);
    page.register_font("Brand", TestFont::new("Brand", "abc", 2000).bytes())
        .unwrap();
    let families = json!([list(&folder, &["theme.ttf"]), null, null]);
    page.set_environment(dressed(1, families)).unwrap();
    let frame = page.layout(300, 300, 1.0).unwrap();
    assert_eq!(
        (width(&frame, "theme"), width(&frame, "page")),
        (30.0, 60.0)
    );
}

#[test]
fn a_slot_with_a_font_of_no_use_is_wholly_the_systems() {
    let folder = Folder::new(vec![
        ("good.ttf", TestFont::new("Brand", "abc", 1000)),
        ("mono.ttf", TestFont::new("Code", "abc", 1500)),
    ]);
    folder.put("cut.ttf", &TestFont::new("Cut", "abc", 1000).bytes()[..200]);
    let texts = [("sans", ""), ("mono", "fontFamily:'monospace'")];
    let mut plain = page(&texts);
    plain
        .set_environment(dressed(1, json!([null, null, null])))
        .unwrap();
    let system = width(&plain.layout(300, 300, 1.0).unwrap(), "sans");
    assert_ne!(system, 30.0);
    for bad in ["cut.ttf", "none.ttf"] {
        let mut page = page(&texts);
        let families = json!([
            list(&folder, &["good.ttf", bad]),
            null,
            list(&folder, &["mono.ttf"])
        ]);
        page.set_environment(dressed(1, families)).unwrap();
        let frame = page.layout(300, 300, 1.0).unwrap();
        assert_eq!(
            (width(&frame, "sans"), width(&frame, "mono")),
            (system, 45.0),
            "{bad}"
        );
    }
}

#[test]
fn a_new_font_reaches_text_and_canvases_without_running_the_view() {
    let folder = Folder::new(vec![
        ("one.ttf", TestFont::new("Brand", "abc", 1000)),
        ("two.ttf", TestFont::new("Brand", "abc", 2000)),
    ]);
    let mut page = ViewSession::new(&source(
        "function render(){const c=useCanvas();globalThis.pad=c;return h('view',{style:{alignItems:'flex-start'}},\
         h('text',{'data-testid':'t',style:{fontSize:10}},'abc'),\
         h('canvas',{ref:c,'aria-label':'Pad',style:{width:90,height:40}}),\
         h('canvas',{'aria-label':'Measured',paint:ctx=>{ctx.font='10px sans-serif';globalThis.measured=ctx.measureText('abc').width},style:{width:90,height:40}}))}",
    ))
    .unwrap();
    let font = |name: &str| json!([list(&folder, &[name]), null, null]);
    page.set_environment(dressed(1, font("one.ttf"))).unwrap();
    painted(&mut page, 100, 100).unwrap();
    page.eval("pad.draw(ctx=>{ctx.font='10px sans-serif';ctx.fillText('abc',0,20)})")
        .unwrap();
    let frame = page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    assert_eq!(width(&frame, "t"), 30.0);
    // A box ends 5 % of the size before its advance does, on either side.
    assert_eq!(filled_width(&page).round(), 29.0);
    page.eval("if(measured!==30)throw Error('measured '+measured)")
        .unwrap();

    drop(frame);
    page.set_environment(dressed(2, font("two.ttf"))).unwrap();
    let frame = page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    assert_eq!(page.frame_metrics().view_passes, 0, "the View does not run");
    assert_eq!(width(&frame, "t"), 60.0);
    assert_eq!(filled_width(&page).round(), 59.0);
    page.eval("if(measured!==60)throw Error('measured '+measured)")
        .unwrap();
    assert!(is_open(&folder.at("two.ttf")) && !is_open(&folder.at("one.ttf")));
}

#[test]
fn pages_share_one_font_and_the_last_one_closed_frees_it() {
    let folder = Folder::new(vec![("ten-pages.ttf", TestFont::new("Brand", "abc", 1000))]);
    let file = folder.at("ten-pages.ttf");
    let mut pages: Vec<ViewSession> = Vec::new();
    let mut drawn = std::collections::HashSet::new();
    for _ in 0..10 {
        let mut page = page(&[("t", "")]);
        let families = json!([list(&folder, &["ten-pages.ttf"]), null, null]);
        page.set_environment(dressed(1, families)).unwrap();
        let frame = page.layout(100, 100, 1.0).unwrap();
        drawn.extend(runs(&frame).into_iter().map(|(data, _)| data));
        pages.push(page);
    }
    assert_eq!(drawn.len(), 1, "one copy of the data for all: {drawn:?}");
    while let Some(page) = pages.pop() {
        assert!(is_open(&file));
        drop(page);
    }
    assert!(!is_open(&file));
}

const MARKS: &str = "“”‘’…—";

/// A page whose `sans` is a Latin font 5 wide in 10 points, its `i` 2, then a Chinese one 10 wide that stands
/// taller. Both have the marks.
fn bilingual(module: &str) -> (ViewSession, Folder) {
    let latin = TestFont::new("Latin", "ab1 ", 500)
        .also("i", 200)
        .also(MARKS, 500);
    let chinese = TestFont::new("Chinese", "中文。", 1000)
        .also(MARKS, 1000)
        .line(1000, 400);
    let folder = Folder::new(vec![("latin.ttf", latin), ("chinese.ttf", chinese)]);
    let mut page = ViewSession::new(&source(module)).unwrap();
    let families = json!([list(&folder, &["latin.ttf", "chinese.ttf"]), null, null]);
    page.set_environment(dressed(1, families)).unwrap();
    (page, folder)
}

/// One text in 10 points, with its frame.
fn mixed(text: &str, style: &str) -> crate::DisplayList {
    let text = format!("h('text',{{'data-testid':'t',style:{{fontSize:10,{style}}}}},{text:?})");
    let (mut page, _folder) = bilingual(&format!(
        "function render(){{return h('view',{{style:{{alignItems:'flex-start'}}}},{text})}}"
    ));
    page.layout(300, 300, 1.0).unwrap()
}

/// Where each glyph is drawn.
fn glyphs(frame: &crate::DisplayList) -> Vec<[f32; 2]> {
    let mut glyphs: Vec<[f32; 2]> = Vec::new();
    for paint in frame.commands.iter() {
        if let Paint::Text { glyphs: run, .. } = paint {
            glyphs.extend(run.iter().map(|glyph| [glyph.x, glyph.y]));
        }
    }
    glyphs
}

/// The baselines of the glyphs, each once.
fn baselines(frame: &crate::DisplayList) -> Vec<f32> {
    let mut lines: Vec<f32> = glyphs(frame).into_iter().map(|[_, y]| y).collect();
    lines.dedup();
    lines
}

fn height(frame: &crate::DisplayList) -> f32 {
    frame
        .nodes
        .iter()
        .find(|n| n.test_id == "t")
        .unwrap()
        .bounds[3]
}

#[test]
fn latin_and_chinese_stand_on_one_baseline() {
    let text = "a中“文”b";
    // The first font alone places the baseline of a line whose height is written.
    let written = mixed(text, "lineHeight:'20px'");
    assert_eq!(height(&written), 20.0);
    assert_eq!(
        baselines(&written),
        baselines(&mixed("ab", "lineHeight:'20px'"))
    );
    // Otherwise the taller font makes room for itself.
    let natural = mixed(text, "");
    assert_eq!(baselines(&natural).len(), 1);
    assert_eq!((height(&mixed("ab", "")), height(&natural)), (10.0, 14.0));
}

#[test]
fn a_mark_against_chinese_is_drawn_in_the_chinese_font() {
    for (text, wide) in [
        ("“中”", 30.0),
        ("中。”", 30.0),
        ("中……", 30.0),
        ("a——中", 35.0),
        // A pair of quotes is of one font, whichever of the two stands against Chinese.
        ("“a”中", 35.0),
        ("中“a” b", 45.0),
        ("“a‘b’”中", 60.0),
        ("“a” “中”", 50.0),
        // An apostrophe closes nothing, and a quote on its own follows its neighbours.
        ("‘a’b’中", 45.0),
        ("“a 中", 25.0),
        ("a”中", 25.0),
        ("“‘a”中", 40.0),
        // Against Latin, and digits everywhere, the first font draws.
        ("“a”", 15.0),
        ("a—b…", 20.0),
        ("中1文", 25.0),
    ] {
        let drawn = mixed(text, "textAutospace:'no-autospace'");
        assert_eq!(width(&drawn, "t"), wide, "{text}");
        let (mut page, _folder) = bilingual(&format!(
            "function render(){{return h('canvas',{{'aria-label':'Pad',paint:ctx=>{{ctx.font='10px sans-serif';\
             globalThis.wide=ctx.measureText({text:?}).width}},style:{{width:90,height:40}}}})}}"
        ));
        painted(&mut page, 100, 100).unwrap();
        page.eval(&format!("if(wide!=={wide})throw Error('{text} '+wide)"))
            .unwrap();
    }
}

#[test]
fn a_mark_in_a_run_of_its_own_is_drawn_as_beside_it() {
    let (mut page, _folder) = bilingual(
        "function render(){return h('view',{style:{alignItems:'flex-start'}},\
         h('text',{'data-testid':'t',style:{fontSize:10}},'中',h('span',{style:{fontWeight:700}},'”a'),'”'))}",
    );
    let frame = page.layout(300, 300, 1.0).unwrap();
    assert_eq!(width(&frame, "t"), 30.0);
}

#[test]
fn a_line_wraps_by_the_width_it_is_drawn_in() {
    let lines = |text: &str, wide: u32| {
        let frame = mixed(text, &format!("lineHeight:'20px',width:{wide}"));
        let glyphs = glyphs(&frame);
        baselines(&frame)
            .into_iter()
            .map(|line| glyphs.iter().filter(|[_, y]| *y == line).count())
            .collect::<Vec<_>>()
    };
    assert_eq!(lines("ab中文中文", 35), [4, 2]);
    // The marks are as wide as the characters they are with.
    assert_eq!(lines("中”文中", 40), [4]);
    assert_eq!(lines("中”文中", 35), [3, 1]);
}

#[test]
fn a_cut_keeps_all_that_fits_whichever_font_the_ellipsis_is_in() {
    let text = "中i文i中i文iab";
    let wide = |c: char| match c {
        'i' => 2.0,
        'a' | 'b' => 5.0,
        _ => 10.0,
    };
    let chinese = |c: char| "中文".contains(c);
    // `中i…` is 18.25 wide and `中…` is 20: a longer cut can be the one that fits.
    let cut = |count: usize| {
        let kept: Vec<char> = text.chars().take(count).collect();
        // None before the ellipsis, whatever the whole text has there.
        let gaps = (kept.windows(2))
            .filter(|pair| chinese(pair[0]) != chinese(pair[1]))
            .count() as f32
            * 1.25;
        let dots = if chinese(kept[count - 1]) { 10.0 } else { 5.0 };
        kept.into_iter().map(wide).sum::<f32>() + gaps + dots
    };
    for room in 7..57 {
        let fits = |count: &usize| cut(*count) <= room as f32 + 0.5;
        let kept = (1..text.chars().count()).rev().find(fits).unwrap_or(0);
        let style = format!("width:{room},whiteSpace:'nowrap',textOverflow:'ellipsis'");
        assert_eq!(glyphs(&mixed(text, &style)).len(), kept + 1, "in {room}");
    }
}

#[test]
fn the_caret_and_the_selection_stand_where_the_glyphs_do() {
    let text = "a中“文”b";
    let (mut page, _folder) = bilingual(&format!(
        "function render(){{return h('view',{{}},h('textarea',{{value:{text:?},autoFocus:true,'aria-label':'B',\
         style:{{width:200,height:100,fontSize:10}}}}))}}"
    ));
    let first = page.layout(300, 300, 1.0).unwrap();
    let field = &first.nodes[1];
    let id = field.identity.to_string();
    let token = field.input.as_ref().unwrap().edit_token.unwrap();
    let mut select = |anchor: u32, focus: u32| {
        let edit = crate::text::input::Edit::Selection { anchor, focus };
        page.edit_input(token, &id, &[edit], false)
            .unwrap()
            .unwrap();
        let frame = page.layout(300, 300, 1.0).unwrap();
        let input = frame.nodes[1].input.as_ref().unwrap();
        (input.geometry.clone().unwrap(), glyphs(&frame))
    };
    let start = select(0, 0).0.caret[0];
    // The gap after the a is 1.25, and the caret stands past it, at the character it is before.
    for (at, x) in [0.0, 6.25, 16.25, 26.25, 36.25, 46.25]
        .into_iter()
        .enumerate()
    {
        let (geometry, glyphs) = select(at as u32, at as u32);
        assert_eq!(geometry.caret[0] - start, x, "the caret before {at}");
        assert_eq!(glyphs[at][0] - glyphs[0][0], x, "the glyph {at}");
    }
    let (geometry, _) = select(1, 5);
    let left = |[x, ..]: &[f32; 4]| *x;
    let right = |[x, _, wide, _]: &[f32; 4]| x + wide;
    let selected = &geometry.selection;
    let from = selected.iter().map(left).fold(f32::MAX, f32::min);
    let to = selected.iter().map(right).fold(f32::MIN, f32::max);
    assert_eq!([from - start, to - start], [6.25, 46.25]);
}
