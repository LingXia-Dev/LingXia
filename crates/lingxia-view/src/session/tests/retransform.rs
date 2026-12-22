//! A frame that changes only transforms takes them without layout, and paints and hits as a
//! full layout of the same records would.
use super::*;
use crate::scene::paint::Paint;

/// Every paint a node's own range holds, one specimen each, under a wrapper `globalThis.t` styles.
const SPECIMENS: [&str; 11] = [
    "h('view',{style:{width:40,height:20,backgroundColor:'#ff0000',borderWidth:2,borderColor:'#000000',borderRadius:6}})",
    "h('view',{style:{width:40,height:20,boxShadow:[{offsetX:3,blur:4,color:'#00000080'}]}})",
    "h('view',{style:{width:40,height:20,borderRadius:8,boxShadow:[{offsetY:2,blur:6,color:'#00000080'}]}})",
    "h('view',{style:{width:40,height:20,backgroundImage:{direction:'right',stops:[{offset:0,color:'#ff0000'},{offset:1,color:'#0000ff'}]}}})",
    "h('view',{style:{width:40,height:20,backgroundColor:'#ffffff',ring:{outer:{width:2,offset:1,color:'#000000',offsetColor:'#00ff00'}}}})",
    "h('text',{style:{fontSize:14,color:'#202020'}},'Moved text')",
    "h('text',{style:{fontSize:14,backgroundClip:'text',backgroundImage:{direction:'right',stops:[{offset:0,color:'#ff0000'},{offset:1,color:'#0000ff'}]}}},'Clipped')",
    "h('vector',{viewBox:[0,0,20,20],paths:[{d:'M0 0L20 20',stroke:'#000000',strokeWidth:2},{d:'M0 20h20v-10z',fill:'url(#g)'}],gradients:{g:{type:'linear',units:'userSpaceOnUse',x1:0,x2:20,stops:[{offset:0,color:'#ff0000'},{offset:1,color:'#0000ff'}]}},style:{width:20,height:20}})",
    "h('checkbox',{'aria-label':'Done',value:true,readOnly:true})",
    "h('canvas',{paint:globalThis.pad??=ctx=>{ctx.fillStyle='#00ff00';ctx.fillRect(0,0,10,10)},'aria-label':'Pad',style:{width:20,height:20}})",
    "h('image',{src:'photo',alt:'Photo',style:{width:20,height:20}})",
];

fn render(inner: &str) -> String {
    source(&format!(
        "function render(){{return h('view',{{style:{{backgroundColor:'#ffffff'}}}},h('view',{{style:{{height:10}}}}),h('view',{{'data-testid':'moved',style:globalThis.t}},{inner}))}}"
    ))
}

fn laid_out(module: &str, style: &str) -> ViewSession {
    let mut page = ViewSession::new(module).unwrap();
    page.eval(&format!("globalThis.t={style}")).unwrap();
    // The second frame settles what the first reports back (a canvas's size).
    page.layout(320, 480, 2.0).unwrap();
    page.layout(320, 480, 2.0).unwrap();
    page
}

/// Flips the wrapper from `from` to `to`: whether layout ran, and the frame against a page that
/// laid `to` out from the start.
fn flip(inner: &str, from: &str, to: &str) -> (u32, crate::DisplayList, crate::DisplayList) {
    let module = render(inner);
    let mut page = laid_out(&module, from);
    page.eval(&format!("globalThis.t={to}")).unwrap();
    let flipped = page.layout(320, 480, 2.0).unwrap();
    let passes = page.frame_metrics().layout_passes;
    let mut fresh = laid_out(&module, to);
    (passes, flipped, fresh.layout(320, 480, 2.0).unwrap())
}

fn assert_same(flipped: &crate::DisplayList, full: &crate::DisplayList, case: &str) {
    assert_eq!(
        serde_json::to_value(&*flipped.nodes).unwrap(),
        serde_json::to_value(&*full.nodes).unwrap()
    );
    for (a, b) in flipped.nodes.iter().zip(full.nodes.iter()) {
        assert_eq!(a.content_clip, b.content_clip, "{}", a.identity);
        assert_eq!(a.control_bounds, b.control_bounds, "{}", a.identity);
    }
    same_paint(&flipped.commands, &full.commands, case);
    let (a, b) = (&flipped.retained, &full.retained);
    same_paint(&a.commands, &b.commands, case);
    assert_eq!(a.ranges, b.ranges);
    assert_eq!(a.transforms, b.transforms);
    assert_eq!(a.stickies, b.stickies);
    assert_eq!(
        format!("{:?}", a.paint_styles),
        format!("{:?}", b.paint_styles)
    );
    for (x, y) in a.paint_styles.iter().zip(b.paint_styles.iter()) {
        assert_eq!(
            x.text_gradient.as_ref().map(|t| t.1),
            y.text_gradient.as_ref().map(|t| t.1)
        );
        assert_eq!(
            x.vector.as_ref().map(|v| v.bounds),
            y.vector.as_ref().map(|v| v.bounds)
        );
    }
}

/// Each page loads its own font blobs: glyph runs match by face, not by blob.
fn same_paint(a: &[Paint], b: &[Paint], case: &str) {
    assert_eq!(a.len(), b.len());
    for (index, (a, b)) in a.iter().zip(b).enumerate() {
        let same = match (a, b) {
            (
                Paint::Text {
                    color,
                    font,
                    size,
                    coordinates,
                    skew,
                    embolden,
                    glyphs,
                    ink,
                    gradient,
                },
                Paint::Text {
                    color: c,
                    font: f,
                    size: s,
                    coordinates: k,
                    skew: w,
                    embolden: e,
                    glyphs: g,
                    ink: i,
                    gradient: r,
                },
            ) => {
                font.index == f.index
                    && font.data.as_ref() == f.data.as_ref()
                    && (color, size, coordinates, skew, embolden, ink, gradient)
                        == (c, s, k, w, e, i, r)
                    && glyphs.len() == g.len()
                    && glyphs
                        .iter()
                        .zip(g)
                        .all(|(a, b)| (a.id, a.x, a.y) == (b.id, b.x, b.y))
            }
            // Each page records its own drawing: canvases match by where they draw.
            (
                Paint::Canvas {
                    id, origin, bounds, ..
                },
                Paint::Canvas {
                    id: i,
                    origin: o,
                    bounds: b,
                    ..
                },
            ) => (id, origin, bounds) == (i, o, b),
            _ => a == b,
        };
        assert!(same, "{case}: paint {index} differs");
    }
}

#[test]
fn a_transform_flip_moves_and_scales_every_paint_as_layout_would() {
    for (from, to) in [
        ("{translate:[0,0]}", "{translate:[12,-7]}"),
        ("{}", "{translate:['50%',8]}"),
        ("{translate:[12,-7]}", "{}"),
        (
            "{translate:[0,32],scale:[1,1]}",
            "{translate:[0,0],scale:[1.5,1.5]}",
        ),
        ("{scale:[1,1]}", "{scale:[2,0.5],rotate:30}"),
    ] {
        for specimen in SPECIMENS {
            let (passes, flipped, full) = flip(specimen, from, to);
            assert_eq!(passes, 0, "{specimen}: {from} -> {to} laid out again");
            assert_same(&flipped, &full, &format!("{specimen}: {from} -> {to}"));
        }
    }
}

#[test]
fn a_nested_flip_adds_to_its_moved_ancestor() {
    let inner = "h('view',{'data-testid':'leaf',style:globalThis.leaf},h('text',{},'Leaf'))";
    let module = render(inner);
    let mut page = laid_out(&module, "{translate:[4,4]}");
    page.eval(
        "globalThis.t={translate:[10,20]};globalThis.leaf={translate:[-3,5],scale:[1.5,1.5]}",
    )
    .unwrap();
    let flipped = page.layout(320, 480, 2.0).unwrap();
    assert_eq!(page.frame_metrics().layout_passes, 0);
    let mut fresh = ViewSession::new(&module).unwrap();
    fresh
        .eval("globalThis.t={translate:[10,20]};globalThis.leaf={translate:[-3,5],scale:[1.5,1.5]}")
        .unwrap();
    assert_same(&flipped, &fresh.layout(320, 480, 2.0).unwrap(), inner);
}

#[test]
fn what_only_layout_places_lays_out_again() {
    for (inner, from, to) in [
        (
            "h('input',{'aria-label':'Name'})",
            "{}",
            "{translate:[0,8]}",
        ),
        (
            "h('scroll',{style:{height:40}},h('view',{style:{height:90}}))",
            "{}",
            "{translate:[0,8]}",
        ),
        ("h('text',{},'Gone')", "{scale:[1,1]}", "{scale:[0,0]}"),
        ("h('text',{},'Back')", "{scale:[0,0]}", "{scale:[1,1]}"),
    ] {
        let (passes, flipped, full) = flip(inner, from, to);
        assert_eq!(passes, 1, "{inner}: {from} -> {to}");
        assert_same(&flipped, &full, inner);
    }
}
