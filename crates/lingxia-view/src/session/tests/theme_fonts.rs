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
