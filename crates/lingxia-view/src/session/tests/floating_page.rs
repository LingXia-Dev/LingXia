//! What lies on `surface-overlay`: the floor of a page shown as a float, sheet or drawer, a dialog, a menu.
use crate::scene::paint::Paint;
use crate::{DisplayList, ViewSession};
use lingxia_theme::{Rgba, Role, contrast};
use serde_json::json;

fn page(body: &str) -> ViewSession {
    ViewSession::new(&super::source(&format!(
        "function render(){{const b=(w,style,...c)=>h('view',{{style:{{width:w,height:10,...style}}}},...c);{body}}}"
    )))
    .unwrap()
}

fn show(page: &mut ViewSession, dark: bool, more: bool, floats: bool) -> DisplayList {
    page.set_environment(json!({"appearance": if dark {"dark"} else {"light"}, "highContrast": more, "insets":{"top":0,"right":0,"bottom":0,"left":0},"keyboard":{"height":0},"os":"android","language":"en","canDock":false}))
        .unwrap();
    page.set_floats(floats);
    page.layout(400, 400, 1.0).unwrap()
}

/// The fill and the edge of the box `width` wide.
fn drawn(display: &DisplayList, width: f32) -> ([u8; 4], Option<[u8; 4]>) {
    let mut fill = None;
    let mut edge = None;
    for paint in &display.commands {
        match paint {
            Paint::Rect { color, bounds, .. } if bounds[2] == width => fill = Some(*color),
            Paint::Border { color, bounds, .. } if bounds[2] == width => edge = Some(*color),
            _ => {}
        }
    }
    (fill.expect("a fill"), edge)
}

const LOOKS: [(bool, bool); 4] = [(false, false), (true, false), (false, true), (true, true)];

#[test]
fn a_card_on_a_floating_page_is_no_hole_and_its_edge_shows() {
    let mut page = page(
        "const card={backgroundColor:'surface',borderWidth:1,borderColor:'line'};\
         return h('page',{},b(200,card,b(180,card)),b(170,{...card,backgroundColor:'surface-raised'}),h('button',{style:{width:60,height:20,...card}}),h('input',{style:{width:70,height:20,borderWidth:1}}))",
    );
    for (dark, more) in LOOKS {
        for floats in [true, false, true] {
            let display = show(&mut page, dark, more, floats);
            let role = |role| page.renderer.palette.role(role);
            let (floor, surface, line, strong) = if floats {
                (
                    Role::SurfaceOverlay,
                    Role::SurfaceOverlay,
                    Role::LineOnOverlay,
                    Role::LineStrongOnOverlay,
                )
            } else {
                (Role::Canvas, Role::Surface, Role::Line, Role::LineStrong)
            };
            let at = format!("dark={dark} more={more} floats={floats}");
            for (width, surface, line) in [
                (200.0, surface, line),
                (180.0, surface, line),
                (60.0, surface, line),
                if floats {
                    (170.0, surface, line)
                } else {
                    (170.0, Role::SurfaceRaised, Role::LineOnRaised)
                },
            ] {
                let (fill, edge) = drawn(&display, width);
                assert_eq!(fill, role(surface), "{width} {at}");
                assert_eq!(edge, Some(role(line)), "{width} {at}");
                if floats {
                    let [floor, fill, edge] = [role(floor), fill, edge.unwrap()].map(Rgba);
                    assert!(fill.luminance() >= floor.luminance(), "{width} {at}");
                    assert!(contrast(edge, floor) >= 1.3, "{width} {at}");
                }
            }
            assert_eq!(
                drawn(&display, 70.0),
                (role(surface), Some(role(strong))),
                "a field that writes no color, {at}"
            );
        }
    }
}

#[test]
fn what_lies_on_an_overlay_has_its_color_on_every_page() {
    // What a box, a dialog and a popover of the author's own hold; each has widths of its own.
    let mut page = page(
        "const on={backgroundColor:'surface-overlay',width:300,height:100},line={borderWidth:1,borderColor:'line'};\
         const parts=w=>[b(w,{backgroundColor:'surface',...line}),h('input',{style:{width:w+1,height:20,borderWidth:1}}),b(w+2,{backgroundColor:'surface-raised',...line},b(w-9,{backgroundColor:'surface'})),b(w+3,{backgroundColor:'surface-sunken',...line},b(w-8,{backgroundColor:'surface',...line}))];\
         return h('page',{},h('view',{style:on},...parts(100)),h('dialog',{open:true,'aria-label':'Dialog',onOpenChange(){},style:on},...parts(140)),h('popover',{id:'menu',mode:'manual',open:true,onOpenChange(){},style:on},...parts(180)))",
    );
    for (dark, more) in LOOKS {
        for floats in [false, true] {
            let display = show(&mut page, dark, more, floats);
            let role = |role| page.renderer.palette.role(role);
            for (place, width) in [("a box", 100.0), ("a dialog", 140.0), ("a popover", 180.0)] {
                for (offset, fill, edge, what) in [
                    (
                        0.0,
                        Role::SurfaceOverlay,
                        Some(Role::LineOnOverlay),
                        "a card",
                    ),
                    (
                        1.0,
                        Role::SurfaceOverlay,
                        Some(Role::LineStrongOnOverlay),
                        "a bare field",
                    ),
                    (
                        2.0,
                        Role::SurfaceOverlay,
                        Some(Role::LineOnOverlay),
                        "a raised card",
                    ),
                    (
                        -9.0,
                        Role::SurfaceOverlay,
                        None,
                        "a surface in a raised card",
                    ),
                    (3.0, Role::SurfaceSunken, Some(Role::Line), "a well"),
                    (-8.0, Role::Surface, Some(Role::Line), "a surface in a well"),
                ] {
                    assert_eq!(
                        drawn(&display, width + offset),
                        (role(fill), edge.map(role)),
                        "{what} in {place}, dark={dark} more={more} floats={floats}"
                    );
                }
            }
        }
    }
}

#[test]
fn only_what_lies_on_the_floor_follows_it() {
    let mut page = page(
        "return h('page',{},b(200,{backgroundColor:'surface-sunken'},b(190,{backgroundColor:'surface',borderWidth:1,borderColor:'line'}),b(185,{backgroundColor:'surface-raised'})),b(180,{backgroundColor:'surface-raised'},b(170,{backgroundColor:'surface'})),b(160,{backgroundColor:'canvas'},b(150,{backgroundColor:'surface'})),b(140,{backgroundColor:'#181d28'}),b(130,{backgroundColor:'surface/50'}),b(120,{backgroundColor:'accent-soft'},b(110,{backgroundColor:'surface'})),b(100,{backgroundColor:'light-dark(#ffffff, surface)'}))",
    );
    let display = show(&mut page, true, false, true);
    let role = |role| page.renderer.palette.role(role);
    let overlay = role(Role::SurfaceOverlay);
    let half = [overlay[0], overlay[1], overlay[2], 128];
    for (width, expected, what) in [
        (200.0, role(Role::SurfaceSunken), "a well"),
        (190.0, role(Role::Surface), "a surface in a well"),
        (185.0, role(Role::SurfaceRaised), "a raised thumb in a well"),
        (180.0, overlay, "a raised card"),
        (170.0, overlay, "a surface in a raised card"),
        (160.0, role(Role::Canvas), "a written canvas"),
        (150.0, role(Role::Surface), "a surface on a written canvas"),
        (140.0, [0x18, 0x1d, 0x28, 255], "a fixed color"),
        (130.0, half, "a translucent surface keeps its share"),
        (110.0, overlay, "a surface on a tint, which is no ground"),
        (100.0, overlay, "a surface for one look"),
    ] {
        assert_eq!(drawn(&display, width).0, expected, "{what}");
    }
    assert_eq!(drawn(&display, 190.0).1, Some(role(Role::Line)));
}

#[test]
fn a_page_background_of_its_own_is_taken_as_written() {
    for (background, follows) in [
        ("backgroundColor:'canvas'", false),
        ("backgroundColor:'surface'", false),
        ("backgroundColor:'surface/50'", false),
        ("backgroundColor:'surface-overlay'", false),
        ("backgroundColor:'#101010'", false),
        ("backgroundColor:'#00000000'", true),
    ] {
        let mut page = page(&format!(
            "return h('page',{{style:{{{background}}}}},b(100,{{backgroundColor:'surface'}}))"
        ));
        let mut fills = |floats| {
            let display = show(&mut page, true, false, floats);
            (drawn(&display, 400.0).0, drawn(&display, 100.0).0)
        };
        let (main, float) = (fills(false), fills(true));
        assert_eq!(main.0, float.0, "{background}: the page");
        assert_eq!(main.1 != float.1, follows, "{background}: what lies on it");
    }
}
