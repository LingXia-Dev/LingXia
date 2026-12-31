//! A `<canvas>` picture reaches its canvas beside the frame: from `paint`, a handle or `paintFrame`.
use crate::ViewSession;
use crate::session::tests::{painted, source};

fn pixel(display: crate::DisplayList, x: usize, y: usize) -> Vec<u8> {
    let frame = display.rasterize().unwrap();
    let at = (y * 100 + x) * 4;
    frame.pixels.data_as_u8_slice()[at..at + 4].to_vec()
}

#[test]
fn a_drawing_outside_render_repaints_its_canvas_without_a_render_or_a_layout() {
    let mut page = ViewSession::new(&source(
        "globalThis.renders=0;function render(){globalThis.renders++;const c=useCanvas();globalThis.pad=c;return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{ref:c,'aria-label':'Pad',style:{width:40,height:40}}))}",
    ))
    .unwrap();
    let first = painted(&mut page, 100, 100).unwrap();
    assert_eq!(pixel(first, 20, 20), [255, 255, 255, 255]);
    page.eval("pad.draw(ctx=>{ctx.fillStyle='#ff0000';ctx.fillRect(0,0,40,40)})")
        .unwrap();
    assert!(page.canvas_due());
    let drawn = page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    assert_eq!(page.frame_metrics().view_passes, 0, "no render");
    assert_eq!(page.frame_metrics().layout_passes, 0, "no layout");
    assert!(!page.canvas_due());
    page.eval("if(renders!==1)throw Error('the page rendered again')")
        .unwrap();
    assert_eq!(pixel(drawn, 20, 20), [255, 0, 0, 255]);
    // A later render of the page keeps the drawing: the element carries only its canvas.
    page.eval("globalThis.unrelated=1").unwrap();
    let again = page.layout(100, 100, 1.0).unwrap();
    assert_eq!(pixel(again, 20, 20), [255, 0, 0, 255]);
}

#[test]
fn a_drawing_for_a_canvas_that_went_away_is_dropped_not_misrouted() {
    let mut page = ViewSession::new(&source(
        "function render(){const shown=useLocal(true);globalThis.shown=shown;const Pad=({name})=>{const c=useCanvas();globalThis[name]=c;return h('canvas',{ref:c,'aria-label':name,style:{width:40,height:40}})};return h('view',{style:{backgroundColor:'#ffffff'}},shown.value?h(Pad,{name:'a'}):null,h(Pad,{name:'b'}))}",
    ))
    .unwrap();
    painted(&mut page, 100, 100).unwrap();
    // Drawn, then unmounted before any frame took the drawing.
    page.eval("a.draw(ctx=>{ctx.fillStyle='#ff0000';ctx.fillRect(0,0,40,40)});shown.set(false)")
        .unwrap();
    let display = painted(&mut page, 100, 100).unwrap();
    assert!(
        page.canvas_reported.is_empty(),
        "{:?}",
        page.canvas_reported
    );
    assert!(
        page.renderer.canvases.get(1).is_none(),
        "the gone canvas keeps nothing"
    );
    assert!(
        page.renderer.canvases.get(2).is_none(),
        "the other canvas got nothing"
    );
    assert_eq!(pixel(display, 20, 20), [255, 255, 255, 255]);
}

#[test]
fn a_drawing_whose_canvas_never_shows_is_dropped_in_silence() {
    let mut page = ViewSession::new(&source(
        "function render(){const shown=useLocal(true);globalThis.shown=shown;return h('view',{},shown.value?h('canvas',{'aria-label':'Pad',style:{width:40,height:40},paint:c=>c.fillRect(0,0,10,10)}):null)}",
    ))
    .unwrap();
    painted(&mut page, 100, 100).unwrap();
    page.eval("__lingxiaCanvasRepaint(null);shown.set(false)")
        .unwrap();
    assert!(page.canvas_due());
    painted(&mut page, 100, 100).unwrap();
    assert!(
        page.canvas_reported.is_empty(),
        "{:?}",
        page.canvas_reported
    );
    // Taken before any frame showed its canvas, and the next commit has no such canvas.
    page.eval("globalThis.__lingxiaTakeCanvas=()=>[[99,0,new Float64Array(),[],[],[],new Float64Array(),[]]];__lingxiaCanvasQueued()").unwrap();
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    assert_eq!(page.canvas_deferred.len(), 1);
    page.eval("globalThis.__lingxiaTakeCanvas=()=>[]").unwrap();
    painted(&mut page, 100, 100).unwrap();
    assert!(page.canvas_deferred.is_empty());
    assert!(
        page.canvas_reported.is_empty(),
        "{:?}",
        page.canvas_reported
    );
}

#[test]
fn a_drawing_taken_before_its_canvas_is_mounted_shows_with_it() {
    let mut page = ViewSession::new(&source(
        "function render(){const a=useCanvas(),on=useLocal(false);globalThis.a=a;globalThis.on=on;const style={width:40,height:40};return h('view',{},h('canvas',{ref:a,'aria-label':'A',style}),on.value?h('canvas',{'aria-label':'B',style}):null)}",
    ))
    .unwrap();
    painted(&mut page, 100, 100).unwrap();
    // The drawing of B, whose id is the next one, reaches a frame of the layout before it.
    page.eval("globalThis.take=__lingxiaTakeCanvas;globalThis.__lingxiaTakeCanvas=()=>take().map(e=>[2,...e.slice(1)]);a.draw(c=>{c.fillStyle='#ff0000';c.fillRect(0,0,40,40)})")
        .unwrap();
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    page.eval("globalThis.__lingxiaTakeCanvas=take;on.set(true)")
        .unwrap();
    let display = painted(&mut page, 100, 100).unwrap();
    assert_eq!(pixel(display, 20, 60), [255, 0, 0, 255]);
    assert!(page.canvas_deferred.is_empty());
}

#[test]
fn an_append_adds_to_the_shown_drawing_and_a_draw_replaces_it() {
    let mut page = ViewSession::new(&source(
        "function render(){const c=useCanvas();globalThis.pad=c;return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{ref:c,'aria-label':'Pad',style:{width:40,height:40}}))}",
    ))
    .unwrap();
    painted(&mut page, 100, 100).unwrap();
    page.eval("pad.draw(ctx=>{ctx.fillStyle='#ff0000';ctx.fillRect(0,0,10,10)})")
        .unwrap();
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    page.eval("pad.append(ctx=>{ctx.fillStyle='#0000ff';ctx.fillRect(20,20,10,10)})")
        .unwrap();
    let both = page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    assert_eq!(page.frame_metrics().view_passes, 0);
    let frame = both.rasterize().unwrap();
    let at =
        |x: usize, y: usize| frame.pixels.data_as_u8_slice()[(y * 100 + x) * 4..][..4].to_vec();
    assert_eq!(at(5, 5), [255, 0, 0, 255], "the first drawing stays");
    assert_eq!(at(25, 25), [0, 0, 255, 255], "the append is on top");
    page.eval("pad.draw(ctx=>{})").unwrap();
    let cleared = page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    assert_eq!(pixel(cleared, 25, 25), [255, 255, 255, 255]);
}

#[test]
fn a_queue_that_is_not_the_runtime_s_shape_is_dropped_and_the_page_still_paints() {
    let mut page = ViewSession::new(&source(
        "function render(){const c=useCanvas();globalThis.pad=c;return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{ref:c,'aria-label':'Pad',style:{width:40,height:40}}))}",
    ))
    .unwrap();
    painted(&mut page, 100, 100).unwrap();
    // A plain array where a Float64Array belongs, then a stream cut off inside its command.
    for queue in [
        "[[1,0,[23,0,0,40,40],[],[]]]",
        "[[1,0,new Float64Array([23,0,0]),[],[]]]",
    ] {
        page.eval(&format!(
            "globalThis.__lingxiaTakeCanvas=()=>{queue};__lingxiaCanvasQueued()"
        ))
        .unwrap();
        let display = page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
        assert!(page.renderer.canvases.get(1).is_none(), "{queue}");
        assert_eq!(pixel(display, 20, 20), [255, 255, 255, 255], "{queue}");
    }
}

#[test]
fn clear_rect_erases_the_canvas_within_its_clips_and_shows_the_page_beneath() {
    let mut page = ViewSession::new(&source(
        "function render(){return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{paint:ctx=>{ctx.fillStyle='#ff0000';ctx.fillRect(0,0,40,40);ctx.clearRect(0,0,10,10);ctx.save();ctx.beginPath();ctx.rect(20,20,10,10);ctx.clip();ctx.clearRect(15,15,40,40);ctx.restore()},'aria-label':'Pad',style:{width:40,height:40}}))}",
    ))
    .unwrap();
    let display = painted(&mut page, 100, 100).unwrap();
    let frame = display.rasterize().unwrap();
    let at =
        |x: usize, y: usize| frame.pixels.data_as_u8_slice()[(y * 100 + x) * 4..][..4].to_vec();
    assert_eq!(at(5, 5), [255, 255, 255, 255], "cleared: the page shows");
    assert_eq!(at(25, 25), [255, 255, 255, 255], "cleared inside the clip");
    assert_eq!(at(17, 17), [255, 0, 0, 255], "kept outside the clip");
    assert_eq!(at(35, 35), [255, 0, 0, 255], "kept outside the clip");
}

#[test]
fn a_gradient_fill_runs_between_its_stops_in_the_transform_it_was_filled_under() {
    let mut page = ViewSession::new(&source(
        "function render(){return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{paint:ctx=>{const g=ctx.createLinearGradient(0,0,40,0);g.addColorStop(0,'#ff0000');g.addColorStop(1,'#0000ff');ctx.fillStyle=g;ctx.translate(0,20);ctx.fillRect(0,0,40,20)},'aria-label':'Pad',style:{width:40,height:40}}))}",
    ))
    .unwrap();
    let display = painted(&mut page, 100, 100).unwrap();
    let frame = display.rasterize().unwrap();
    let at =
        |x: usize, y: usize| frame.pixels.data_as_u8_slice()[(y * 100 + x) * 4..][..4].to_vec();
    assert_eq!(
        at(20, 10),
        [255, 255, 255, 255],
        "above the translated fill"
    );
    let (left, right) = (at(2, 30), at(37, 30));
    assert!(left[0] > 200 && left[2] < 60, "{left:?}");
    assert!(right[2] > 200 && right[0] < 60, "{right:?}");
}

#[test]
fn fill_text_draws_glyph_outlines_where_it_is_aligned() {
    let mut page = ViewSession::new(&source(
        "function render(){return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{paint:ctx=>{ctx.fillStyle='#ff0000';ctx.font='bold 30px sans-serif';ctx.textAlign='right';ctx.textBaseline='middle';ctx.fillText('MM',80,20)},'aria-label':'Pad',style:{width:80,height:40}}))}",
    ))
    .unwrap();
    let display = painted(&mut page, 100, 100).unwrap();
    let frame = display.rasterize().unwrap();
    let red = |x0: usize, x1: usize| {
        (5..35)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let at = (y * 100 + x) * 4;
                let pixel = &frame.pixels.data_as_u8_slice()[at..at + 4];
                pixel[0] > 200 && pixel[1] < 80
            })
            .count()
    };
    assert!(red(40, 80) > 50, "the glyphs end at the right edge");
    assert_eq!(red(0, 15), 0, "nothing far left of a right-aligned line");
}

#[test]
fn a_drawn_image_loads_through_the_image_pipeline_and_shows_once_bound() {
    use ::image::ImageEncoder;
    let mut png = Vec::new();
    ::image::codecs::png::PngEncoder::new(&mut png)
        .write_image(&[255, 0, 0, 255], 1, 1, ::image::ExtendedColorType::Rgba8)
        .unwrap();
    let mut page = ViewSession::new(&source(
        "function render(){return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{paint:ctx=>{ctx.imageSmoothingEnabled=false;ctx.drawImage('public/p.png',0,0,40,40)},'aria-label':'Pad',style:{width:40,height:40}}))}",
    ))
    .unwrap();
    let display = painted(&mut page, 100, 100).unwrap();
    assert!(display.image_sources().any(|src| src == "public/p.png"));
    assert!(
        page.image_requests()
            .iter()
            .any(|request| request.source == "public/p.png"),
        "the host is asked to load it"
    );
    assert_eq!(
        pixel(display.clone(), 20, 20),
        [255, 255, 255, 255],
        "nothing before it loads"
    );
    let mut display = display;
    let images = std::collections::HashMap::from([(
        "public/p.png".to_string(),
        crate::scene::image::Bitmap::decode(&png).unwrap(),
    )]);
    let mut scratch = crate::renderer::cpu::Scratch::default();
    let before = display.clone().rasterize_with(&mut scratch).unwrap();
    scratch.recycle(before.pixels);
    display.bind_images(&images).unwrap();
    assert_eq!(pixel(display.clone(), 20, 20), [255, 0, 0, 255]);
    // Drawn over the frame before it loaded: the same drawing, but its image now has pixels.
    let over = display.rasterize_with(&mut scratch).unwrap();
    assert_eq!(
        &over.pixels.data_as_u8_slice()[(20 * 100 + 20) * 4..][..4],
        [255, 0, 0, 255]
    );
}

#[test]
fn a_theme_change_recolours_a_drawing_natively_without_a_new_drawing_or_a_render() {
    let env = |appearance: &str| serde_json::json!({"appearance":appearance,"insets":{"top":0,"right":0,"bottom":0,"left":0},"keyboard":{"height":0},"os":"android","language":"en","canDock":false,"reducedMotion":true});
    let mut page = ViewSession::new(&source(
        "globalThis.renders=0;function render(){globalThis.renders++;return h('canvas',{paint:ctx=>{ctx.fillStyle='accent';ctx.fillRect(0,0,40,40)},'aria-label':'Pad',style:{width:40,height:40}})}",
    ))
    .unwrap();
    page.set_environment(env("light")).unwrap();
    let light = pixel(painted(&mut page, 100, 100).unwrap(), 20, 20);
    let drawing = std::sync::Arc::clone(page.renderer.canvases.get(1).unwrap());
    page.set_environment(env("dark")).unwrap();
    assert!(!page.canvas_due(), "the View queued no drawing");
    let dark = pixel(
        page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap(),
        20,
        20,
    );
    assert_ne!(light, dark, "the accent role resolves in the dark palette");
    assert!(
        std::sync::Arc::ptr_eq(&drawing, page.renderer.canvases.get(1).unwrap()),
        "the same decoded drawing paints"
    );
    page.eval("if(renders!==1)throw Error('the page rendered again')")
        .unwrap();
}

#[test]
fn css_colours_paint_inline_and_a_live_mix_of_roles_follows_the_appearance() {
    let env = |appearance: &str| serde_json::json!({"appearance":appearance,"insets":{"top":0,"right":0,"bottom":0,"left":0},"keyboard":{"height":0},"os":"android","language":"en","canDock":false,"reducedMotion":true});
    let mut page = ViewSession::new(&source(
        "globalThis.failures=[];globalThis.__lingxiaCanvasFailed=m=>failures.push(m);function render(){return h('canvas',{paint:ctx=>{\
         ctx.fillStyle='#f00';ctx.fillRect(0,0,10,40);ctx.fillStyle='rgb(0 0 255)';ctx.fillRect(10,0,10,40);\
         ctx.fillStyle='nope';ctx.fillRect(20,0,10,40);\
         ctx.fillStyle='color-mix(in srgb, accent 50%, canvas)';ctx.fillRect(30,0,10,40)},'aria-label':'Pad',style:{width:40,height:40}})}",
    ))
    .unwrap();
    page.set_environment(env("light")).unwrap();
    let light = painted(&mut page, 100, 100).unwrap();
    assert_eq!(pixel(light.clone(), 5, 20), [255, 0, 0, 255]);
    assert_eq!(pixel(light.clone(), 15, 20), [0, 0, 255, 255]);
    assert_eq!(
        pixel(light.clone(), 25, 20),
        [0, 0, 255, 255],
        "an ignored colour keeps the previous one"
    );
    let styles = page.renderer.canvases.get(1).unwrap().styles.clone();
    assert_eq!(
        styles,
        ["color-mix(in srgb, accent 50%, canvas 50%)"],
        "fixed colours never reach the table"
    );
    page.eval("if(failures.length!==1||!/fillStyle = \"nope\" was ignored \\(invalid\\)/.test(failures[0]))throw Error(JSON.stringify(failures))")
        .unwrap();
    let mixed_light = pixel(light, 35, 20);
    page.set_environment(env("dark")).unwrap();
    let dark = page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    assert_eq!(
        pixel(dark.clone(), 15, 20),
        [0, 0, 255, 255],
        "a fixed colour stays"
    );
    assert_ne!(
        pixel(dark, 35, 20),
        mixed_light,
        "the mix resolves its roles in the dark palette"
    );
}

#[test]
fn an_em_font_follows_the_canvas_font_size_and_the_system_text_scale() {
    let env = |scale: f64| serde_json::json!({"appearance":"light","insets":{"top":0,"right":0,"bottom":0,"left":0},"keyboard":{"height":0},"os":"android","language":"en","canDock":false,"reducedMotion":true,"textScale":[[0,0],[16384,16384.0*scale]]});
    let mut page = ViewSession::new(&source(
        "function render(){return h('view',{style:{backgroundColor:'#ffffff',fontSize:20}},\
         h('canvas',{paint:ctx=>{ctx.fillStyle='#ff0000';ctx.font='1em sans-serif';ctx.textBaseline='top';ctx.fillText('M',0,0)},'aria-label':'Pad',style:{width:100,height:80}}),\
         h('canvas',{paint:ctx=>{ctx.fillStyle='#ff0000';ctx.font='20px sans-serif';ctx.textBaseline='top';ctx.fillText('M',0,0)},'aria-label':'Fixed',style:{width:100,height:80}}))}",
    ))
    .unwrap();
    // Rows of red, top canvas then the fixed one below it.
    let rows = |display: crate::DisplayList| {
        let frame = display.rasterize().unwrap();
        let data = frame.pixels.data_as_u8_slice();
        let red = |y: usize| {
            (0..100).any(|x| {
                let p = &data[(y * 100 + x) * 4..][..4];
                p[0] > 200 && p[1] < 80
            })
        };
        (
            (0..80).filter(|&y| red(y)).count(),
            (80..160).filter(|&y| red(y)).count(),
        )
    };
    page.set_environment(env(1.0)).unwrap();
    let (em, px) = rows(painted(&mut page, 100, 160).unwrap());
    assert!(
        em > 8 && em.abs_diff(px) <= 1,
        "1em of a 20px element is 20px: {em} vs {px}"
    );
    page.set_environment(env(1.5)).unwrap();
    let display = painted(&mut page, 100, 160).unwrap();
    let (scaled, fixed) = rows(display);
    assert_eq!(fixed, px, "a px font ignores the text scale");
    assert!(
        scaled as f32 >= em as f32 * 1.35,
        "1em grows with the text scale: {em} -> {scaled}"
    );
}

/// A white page with one 40×40 canvas that `paint` draws; the pixel reader for it.
fn drawn(paint: &str) -> impl Fn(usize, usize) -> Vec<u8> {
    let mut page = ViewSession::new(&source(&format!(
        "function render(){{return h('view',{{style:{{backgroundColor:'#ffffff'}}}},h('canvas',{{paint:ctx=>{{{paint}}},'aria-label':'Pad',style:{{width:40,height:40}}}}))}}"
    )))
    .unwrap();
    let frame = painted(&mut page, 100, 100).unwrap().rasterize().unwrap();
    let data = frame.pixels.data_as_u8_slice().to_vec();
    move |x, y| data[(y * 100 + x) * 4..][..4].to_vec()
}

#[test]
fn composite_operations_compose_with_what_the_canvas_holds_within_its_clips() {
    // destination-out erases to the page; multiply darkens only where it draws.
    let at = drawn(
        "ctx.fillStyle='#ff0000';ctx.fillRect(0,0,40,40);ctx.globalCompositeOperation='destination-out';\
         ctx.fillRect(0,0,10,10);ctx.fillRect(5,5,10,10);ctx.globalCompositeOperation='multiply';\
         ctx.fillStyle='#808080';ctx.fillRect(20,20,10,10)",
    );
    assert_eq!(at(2, 2), [255, 255, 255, 255], "erased");
    assert_eq!(
        at(12, 12),
        [255, 255, 255, 255],
        "the overlapping eraser too"
    );
    assert_eq!(at(25, 25)[..3], [128, 0, 0], "red times grey");
    assert_eq!(at(35, 35), [255, 0, 0, 255], "untouched");
    // source-in reaches the whole canvas, but only inside the clip.
    let at = drawn(
        "ctx.fillStyle='#ff0000';ctx.fillRect(0,0,40,40);ctx.beginPath();ctx.rect(0,0,20,40);ctx.clip();\
         ctx.globalCompositeOperation='source-in';ctx.fillStyle='#0000ff';ctx.fillRect(0,0,10,10)",
    );
    assert_eq!(at(5, 5), [0, 0, 255, 255], "drawn where both are");
    assert_eq!(
        at(15, 25),
        [255, 255, 255, 255],
        "cleared in the clip outside the shape"
    );
    assert_eq!(at(30, 25), [255, 0, 0, 255], "kept outside the clip");
    // destination-over draws under; a stroke composes as a fill does.
    let at = drawn(
        "ctx.fillStyle='#ff0000';ctx.fillRect(0,0,20,40);ctx.globalCompositeOperation='destination-over';\
         ctx.strokeStyle='#0000ff';ctx.lineWidth=10;ctx.beginPath();ctx.moveTo(0,20);ctx.lineTo(40,20);ctx.stroke()",
    );
    assert_eq!(at(10, 20), [255, 0, 0, 255], "under the red");
    assert_eq!(at(30, 20), [0, 0, 255, 255], "where the canvas was empty");
}

#[test]
fn a_path2d_fills_and_clips_by_its_rule_and_lines_stroke_one_polyline() {
    let at = drawn(
        "const ring=new Path2D('M0 0h20v20H0z M5 5h10v10H5z');ctx.fillStyle='#ff0000';ctx.fill(ring,'evenodd');\
         ctx.save();ctx.translate(20,0);ctx.clip(new Path2D('M0 0h10v10H0z'));ctx.fillRect(0,0,20,20);ctx.restore();\
         ctx.strokeStyle='#0000ff';ctx.lineWidth=4;ctx.lines([0,30,20,30,20,38])",
    );
    assert_eq!(at(2, 2), [255, 0, 0, 255], "the ring");
    assert_eq!(at(10, 10), [255, 255, 255, 255], "its even-odd hole");
    assert_eq!(at(25, 5), [255, 0, 0, 255], "inside the translated clip");
    assert_eq!(at(35, 15), [255, 255, 255, 255], "outside it");
    assert_eq!(at(10, 30), [0, 0, 255, 255], "the polyline's first leg");
    assert_eq!(at(20, 36), [0, 0, 255, 255], "its second");
    assert_eq!(at(10, 36), [255, 255, 255, 255], "no closing leg");
}

#[test]
fn measure_text_agrees_with_the_drawn_text_and_letter_spacing_widens_it() {
    let mut page = ViewSession::new(&source(
        "globalThis.widths=[];function render(){return h('view',{style:{backgroundColor:'#ffffff',fontSize:20}},\
         h('canvas',{paint:ctx=>{ctx.font='bold 30px sans-serif';const m=ctx.measureText('MM');globalThis.m=m;\
         ctx.fillStyle='#ff0000';ctx.fillText('MM',0,35);ctx.letterSpacing='10px';globalThis.spaced=ctx.measureText('MM').width;\
         ctx.letterSpacing='0px';ctx.font='bold 1em sans-serif';widths.push(ctx.measureText('MM').width)},'aria-label':'Pad',style:{width:100,height:50}}))}",
    ))
    .unwrap();
    let frame = painted(&mut page, 100, 100).unwrap().rasterize().unwrap();
    let data = frame.pixels.data_as_u8_slice();
    let red = |x: usize, y: usize| {
        let p = &data[(y * 100 + x) * 4..][..4];
        p[0] > 128 && p[1] < 128
    };
    let columns: Vec<usize> = (0..100).filter(|&x| (0..50).any(|y| red(x, y))).collect();
    let rows: Vec<usize> = (0..50).filter(|&y| (0..100).any(|x| red(x, y))).collect();
    let (left, right) = (columns[0] as f64, *columns.last().unwrap() as f64 + 1.0);
    let top = rows[0] as f64;
    page.eval(&format!(
        "const d=(a,b)=>Math.abs(a-b)<=1.5;\
         if(!d(-m.actualBoundingBoxLeft,{left})||!d(m.actualBoundingBoxRight,{right}))throw Error('ink x '+JSON.stringify(m));\
         if(!d(35-m.actualBoundingBoxAscent,{top})||m.actualBoundingBoxDescent>1)throw Error('ink y '+JSON.stringify(m));\
         if(!(m.width>=m.actualBoundingBoxRight-1&&m.fontBoundingBoxAscent>m.actualBoundingBoxAscent-1))throw Error('box '+JSON.stringify(m));\
         if(!d(m.emHeightAscent+m.emHeightDescent,30)||m.alphabeticBaseline!==0)throw Error('em '+JSON.stringify(m));\
         if(!d(spaced,m.width+20))throw Error('spacing '+spaced)"
    ))
    .unwrap();
    // `1em` was measured before the canvas's base was known; paint ran again with 20px.
    page.eval("if(widths.length<2||!(widths.at(-1)>widths[0]))throw Error('widths '+widths)")
        .unwrap();
    page.eval("if(Math.abs(widths.at(-1)/m.width-20/30)>0.02)throw Error('1em is 20px: '+widths)")
        .unwrap();
}

mod frames {
    use super::pixel;
    use crate::ViewSession;
    use crate::animation::Wakeup;
    use crate::session::lifecycle::SurfaceTicket;
    use crate::session::tests::source;
    use std::collections::HashMap;
    use std::time::Duration;

    /// A page whose `Pad` runs `paintFrame` red before 50 ms of its clock and blue after, below a
    /// `gap`, and throws at `boom` ms; failures land in `failures` rather than the log.
    fn page() -> ViewSession {
        let mut page = ViewSession::new(&source(
            "globalThis.calls=[];globalThis.failures=[];globalThis.padRuns=0;globalThis.__lingxiaCanvasFailed=m=>failures.push(m);\
             function Pad(){padRuns++;const on=useLocal(true);const n=useLocal(0);globalThis.on=on;globalThis.n=n;n.value;\
             const tick=(ctx,f)=>{calls.push(f.timeMs);if(globalThis.boom!=null&&f.timeMs>=boom)throw Error('boom');ctx.fillStyle=f.timeMs<50?'#ff0000':'#0000ff';ctx.fillRect(0,0,f.width,f.height)};\
             return h('canvas',{paint:ctx=>{ctx.fillStyle='#00ff00';ctx.fillRect(0,0,40,40)},paintFrame:on.value?tick:undefined,frameRate:globalThis.rate,'aria-label':'Pad',style:{width:40,height:40,flexShrink:0}})}\
             function render(){const label=useLocal(0);const shown=useLocal(true);globalThis.label=label;globalThis.shown=shown;\
             return h('scroll',{style:{height:100,backgroundColor:'#ffffff'}},h('text',{style:{height:10,flexShrink:0}},'label '+label.value),h('view',{style:{height:globalThis.gap??0,flexShrink:0}}),shown.value?h(Pad,{}):null)}",
        ))
        .unwrap();
        page.set_animation_surface(Some(SurfaceTicket::new(1)), ms(0))
            .unwrap();
        frame(&mut page, 0, true, 0.0);
        page
    }

    fn ms(time: u64) -> Duration {
        Duration::from_millis(time)
    }

    /// Prepares and presents one frame at `at` ms, the root scrolled to `offset`.
    fn frame(page: &mut ViewSession, at: u64, rebuild: bool, offset: f32) -> crate::DisplayList {
        let scroll = page.scroll_offsets.keys().next().cloned();
        let offsets = scroll.map(|id| HashMap::from([(id, offset)]));
        let display = page
            .prepare_view_animated(100, 100, 1.0, rebuild, offsets.as_ref(), ms(at), Ok)
            .unwrap();
        page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(at))
            .unwrap();
        page.report_frame_events().unwrap();
        display
    }

    fn calls(page: &ViewSession, expected: &str) {
        page.eval(&format!(
            "if(JSON.stringify(calls)!=={expected:?})throw Error('calls '+JSON.stringify(calls))"
        ))
        .unwrap();
    }

    fn wakeup(page: &ViewSession, at: u64) -> Wakeup {
        page.view_animation_wakeup(ms(at)).unwrap()
    }

    const RED: [u8; 4] = [255, 0, 0, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];

    #[test]
    fn frames_run_on_the_canvas_clock_once_per_frame_and_show_in_that_frame_without_a_render() {
        let mut page = page();
        assert_eq!(wakeup(&page, 0), Wakeup::NextFrame);
        let first = frame(&mut page, 16, false, 0.0);
        assert_eq!(page.frame_metrics().view_passes, 0, "no render");
        calls(&page, "[0]");
        assert_eq!(pixel(first, 20, 20), RED, "time starts at 0");
        let late = frame(&mut page, 90, false, 0.0);
        assert_eq!(pixel(late, 20, 20), BLUE, "drawn in the frame it ran for");
        // A long gap counts 100 ms.
        frame(&mut page, 1000, false, 0.0);
        calls(&page, "[0,74,174]");
        assert_eq!(wakeup(&page, 1000), Wakeup::NextFrame);
        page.eval("if(padRuns!==1)throw Error('runs '+padRuns)")
            .unwrap();
    }

    #[test]
    fn a_frame_rate_cap_wakes_when_the_next_frame_is_due() {
        let mut page = page();
        page.eval("globalThis.rate=20;n.set(1)").unwrap();
        frame(&mut page, 8, true, 0.0);
        frame(&mut page, 16, false, 0.0);
        calls(&page, "[0]");
        // 50 ms after the frame at 8, less a couple of ms of slack for vsync jitter.
        let Wakeup::After(wait) = wakeup(&page, 16) else {
            panic!("a capped canvas waits for its next frame");
        };
        assert!(wait >= ms(38) && wait <= ms(42), "{wait:?}");
        frame(&mut page, 33, false, 0.0);
        frame(&mut page, 66, false, 0.0);
        calls(&page, "[0,58]");
    }

    #[test]
    fn removing_on_frame_keeps_the_last_frame_and_unmounting_stops_it() {
        let mut page = page();
        frame(&mut page, 16, false, 0.0);
        frame(&mut page, 100, false, 0.0);
        page.eval("on.set(false)").unwrap();
        // The frame that renders the removal still runs the old paintFrame, before the render.
        let stopped = frame(&mut page, 116, true, 0.0);
        assert_eq!(wakeup(&page, 116), Wakeup::None, "no frame owed");
        let kept = frame(&mut page, 133, false, 0.0);
        calls(&page, "[0,84,100]");
        // With `paint` too, `paint` shows once no frame runs.
        assert_eq!(pixel(stopped, 20, 20), GREEN);
        assert_eq!(pixel(kept, 20, 20), GREEN);

        // Running again starts its clock over; then unmounted.
        page.eval("on.set(true);calls.length=0").unwrap();
        frame(&mut page, 150, true, 0.0);
        frame(&mut page, 166, false, 0.0);
        calls(&page, "[0]");
        page.eval("shown.set(false);calls.length=0").unwrap();
        frame(&mut page, 183, true, 0.0);
        frame(&mut page, 200, false, 0.0);
        assert_eq!(wakeup(&page, 200), Wakeup::None);
        calls(&page, "[17]");
    }

    #[test]
    fn a_recalled_subtree_keeps_its_frames() {
        let mut page = page();
        frame(&mut page, 16, false, 0.0);
        page.eval("padRuns=0;label.set(1)").unwrap();
        frame(&mut page, 33, true, 0.0);
        page.eval("if(padRuns!==0)throw Error('Pad ran again')")
            .unwrap();
        assert_eq!(wakeup(&page, 33), Wakeup::NextFrame);
        frame(&mut page, 50, false, 0.0);
        calls(&page, "[0,17,34]");
    }

    #[test]
    fn an_offscreen_canvas_gets_no_frames_and_resumes_when_scrolled_back() {
        let mut page = page();
        page.eval("globalThis.gap=200;label.set(1)").unwrap();
        // The frame that moves it off screen runs it once more, at time 0.
        frame(&mut page, 8, true, 0.0);
        frame(&mut page, 16, false, 0.0);
        frame(&mut page, 33, false, 0.0);
        calls(&page, "[0]");
        assert_eq!(wakeup(&page, 33), Wakeup::None, "nothing wakes for it");
        // The frame that scrolls it in shows paint; the next one runs its first frame.
        frame(&mut page, 50, false, 150.0);
        assert_eq!(wakeup(&page, 50), Wakeup::NextFrame);
        frame(&mut page, 66, false, 150.0);
        frame(&mut page, 83, false, 0.0);
        frame(&mut page, 100, false, 0.0);
        // Its clock stood while off screen; the gap counts at most 100 ms.
        calls(&page, "[0,58,75]");
        assert_eq!(wakeup(&page, 100), Wakeup::None);
    }

    #[test]
    fn a_hidden_page_parks_its_canvases_and_their_clocks() {
        let mut page = page();
        frame(&mut page, 16, false, 0.0);
        page.set_animation_target(Some(SurfaceTicket::new(1)), false, ms(16))
            .unwrap();
        assert_eq!(wakeup(&page, 16), Wakeup::None);
        frame(&mut page, 500, false, 0.0);
        calls(&page, "[0]");
        page.set_animation_target(Some(SurfaceTicket::new(1)), true, ms(1100))
            .unwrap();
        assert_eq!(wakeup(&page, 1100), Wakeup::NextFrame);
        frame(&mut page, 1116, false, 0.0);
        calls(&page, "[0,16]");
    }

    #[test]
    fn a_throwing_on_frame_is_reported_shows_paint_and_stops_until_a_render_passes_a_new_one() {
        let mut page = page();
        page.eval("globalThis.boom=50").unwrap();
        frame(&mut page, 16, false, 0.0);
        let failed = frame(&mut page, 66, false, 0.0);
        page.eval("if(failures.length!==1||!failures[0].startsWith('VIEW_CANVAS: paintFrame of a canvas threw'))throw Error(JSON.stringify(failures))")
            .unwrap();
        assert_eq!(
            pixel(failed, 20, 20),
            GREEN,
            "paint shows once no frame runs"
        );
        assert_eq!(wakeup(&page, 66), Wakeup::None);
        frame(&mut page, 83, false, 0.0);
        calls(&page, "[0,50]");
        // A render passes a new paintFrame.
        page.eval("boom=null;n.set(1)").unwrap();
        frame(&mut page, 100, true, 0.0);
        assert_eq!(wakeup(&page, 100), Wakeup::NextFrame);
        let resumed = frame(&mut page, 116, false, 0.0);
        assert_eq!(pixel(resumed, 20, 20), BLUE);
    }

    #[test]
    fn a_still_page_runs_the_first_frame_then_only_steps() {
        let mut page = page();
        page.set_canvas_still(true);
        frame(&mut page, 16, false, 0.0);
        assert_eq!(
            wakeup(&page, 16),
            Wakeup::None,
            "nothing owed after the first frame"
        );
        frame(&mut page, 33, false, 0.0);
        calls(&page, "[0]");
        page.step_canvas_frames(60.0);
        let stepped = frame(&mut page, 40, false, 0.0);
        assert!(page.take_canvas_stepped());
        assert_eq!(pixel(stepped, 20, 20), BLUE);
        frame(&mut page, 50, false, 0.0);
        assert!(!page.take_canvas_stepped());
        calls(&page, "[0,60]");
    }

    #[test]
    fn an_on_frame_past_its_budget_is_counted_each_frame_and_warned_once_a_second() {
        let mut page = page();
        frame(&mut page, 16, false, 0.0);
        let _ = (page.take_overrun(), page.take_canvas_overruns());
        crate::session::tests::FRAME_BUDGET.set(Some(Duration::from_nanos(1)));
        frame(&mut page, 33, false, 0.0);
        let warning = page.take_overrun().expect("an overrun is warned about");
        assert!(warning.starts_with(crate::session::OVERRUN), "{warning}");
        frame(&mut page, 50, false, 0.0);
        crate::session::tests::FRAME_BUDGET.set(None);
        assert_eq!(page.take_overrun(), None, "said at most once a second");
        assert_eq!(page.take_canvas_overruns(), 2, "each overrun counts");
        calls(&page, "[0,17,34]");
    }
}

fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    use ::image::ImageEncoder;
    let mut png = Vec::new();
    ::image::codecs::png::PngEncoder::new(&mut png)
        .write_image(rgba, width, height, ::image::ExtendedColorType::Rgba8)
        .unwrap();
    png
}

/// A white page with one 40×40 canvas `pad` draws through; frames are prepared at scale 1.
fn pad_page() -> ViewSession {
    let mut page = ViewSession::new(&source(
        "function render(){const c=useCanvas();globalThis.pad=c;return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{ref:c,'aria-label':'Pad',style:{width:40,height:40}}))}",
    ))
    .unwrap();
    painted(&mut page, 100, 100).unwrap();
    page
}

fn near<const N: usize>(actual: &[u8], expected: [u8; N], within: u8) -> bool {
    actual
        .iter()
        .zip(expected)
        .all(|(a, e)| a.abs_diff(e) <= within)
}

#[test]
fn a_shadow_falls_by_its_offset_in_canvas_points_whatever_the_transform() {
    let at = drawn(
        "ctx.shadowColor='#0000ff';ctx.shadowOffsetX=20;ctx.fillStyle='#ff0000';ctx.scale(2,2);ctx.fillRect(0,0,5,5)",
    );
    assert_eq!(at(5, 5), [255, 0, 0, 255], "the shape");
    assert_eq!(at(25, 5), [0, 0, 255, 255], "its shadow, 20 points on");
    assert_eq!(at(15, 5), [255, 255, 255, 255], "between them");
    // A blurred shadow fades at its edge; one without offset or blur draws nothing.
    let blurred = drawn(
        "ctx.shadowColor='#0000ff';ctx.shadowBlur=8;ctx.shadowOffsetY=20;ctx.fillRect(10,0,20,10)",
    );
    let edge = blurred(20, 30);
    assert!(edge[2] == 255 && edge[0] > 60 && edge[0] < 200, "{edge:?}");
    let none = drawn("ctx.shadowColor='#0000ff';ctx.fillStyle='#ff0000';ctx.fillRect(0,0,10,10)");
    assert_eq!(none(5, 15), [255, 255, 255, 255]);
    // An open clip does not move a blurred shadow: both edges fade alike.
    let clipped = drawn(
        "ctx.beginPath();ctx.rect(0,0,40,40);ctx.clip();ctx.shadowColor='#0000ff';ctx.shadowBlur=8;ctx.fillStyle='#ff0000';ctx.fillRect(12,12,16,16)",
    );
    let (left, right) = (clipped(10, 20)[0], clipped(29, 20)[0]);
    assert!(left < 200 && left.abs_diff(right) <= 16, "{left} {right}");
}

#[test]
fn filter_blurs_fades_and_drops_a_shadow_as_css_does() {
    let blurred = drawn("ctx.filter='blur(4px)';ctx.fillStyle='#ff0000';ctx.fillRect(10,10,20,20)");
    // 2.5 deviations from each edge: within a percent of the colour.
    assert!(
        near(&blurred(20, 20), [255, 0, 0, 255], 8),
        "{:?}",
        blurred(20, 20)
    );
    let edge = blurred(10, 20);
    assert!(
        edge[1] > 90 && edge[1] < 170,
        "half way at the edge: {edge:?}"
    );
    assert!(
        near(&blurred(2, 20), [255, 255, 255, 255], 8),
        "{:?}",
        blurred(2, 20)
    );
    let faded = drawn("ctx.filter='opacity(50%)';ctx.fillStyle='#ff0000';ctx.fillRect(0,0,40,40)");
    assert!(
        near(&faded(20, 20), [255, 128, 128, 255], 2),
        "{:?}",
        faded(20, 20)
    );
    let dropped = drawn(
        "ctx.filter='drop-shadow(20px 0 #0000ff)';ctx.fillStyle='#ff0000';ctx.fillRect(0,0,10,10)",
    );
    assert_eq!(dropped(5, 5), [255, 0, 0, 255]);
    assert_eq!(dropped(25, 5), [0, 0, 255, 255]);
}

#[test]
fn put_image_data_replaces_pixels_outside_the_clip_transform_and_alpha() {
    let at = drawn(
        "ctx.fillStyle='#ff0000';ctx.fillRect(0,0,40,40);ctx.beginPath();ctx.rect(0,0,5,5);ctx.clip();\
         ctx.translate(30,30);ctx.globalAlpha=0.2;const d=ctx.createImageData(10,10);\
         for(let i=0;i<50;i++)d.data.set([0,0,255,255],i*4);ctx.putImageData(d,10,10)",
    );
    assert_eq!(
        at(12, 12),
        [0, 0, 255, 255],
        "opaque pixels land at canvas points"
    );
    assert_eq!(
        at(12, 17),
        [255, 255, 255, 255],
        "transparent ones erase to the page"
    );
    assert_eq!(at(35, 35), [255, 0, 0, 255]);
}

#[test]
fn bitmaps_and_canvases_draw_at_once_as_they_were_at_the_call() {
    let mut page = ViewSession::new(&source(
        "function render(){return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{paint:ctx=>{globalThis.paints=(globalThis.paints||0)+1;\
         const s=new OffscreenCanvas(4,4).getContext('2d');s.fillStyle='#ff0000';s.fillRect(0,0,4,4);\
         ctx.drawImage(s.canvas,0,0);s.fillStyle='#0000ff';s.fillRect(0,0,4,4);ctx.drawImage(s.canvas,10,0,8,8);\
         const b=s.canvas.transferToImageBitmap();ctx.drawImage(b,20,0);ctx.drawImage(b,24,0);b.close();\
         const t=new OffscreenCanvas(2,1).getContext('2d');t.fillStyle='#ff0000';t.fillRect(0,0,1,1);t.fillStyle='#0000ff';t.fillRect(1,0,1,1);\
         ctx.fillStyle=ctx.createPattern(t.canvas,'repeat');t.fillStyle='#00ff00';t.fillRect(0,0,2,1);ctx.fillRect(0,30,40,10)},\
         'aria-label':'Pad',style:{width:40,height:40}}))}",
    ))
    .unwrap();
    let frame = painted(&mut page, 100, 100).unwrap().rasterize().unwrap();
    let at =
        |x: usize, y: usize| frame.pixels.data_as_u8_slice()[(y * 100 + x) * 4..][..4].to_vec();
    assert_eq!(
        at(1, 1),
        [255, 0, 0, 255],
        "the first frame, drawn red as at the call"
    );
    assert_eq!(
        at(5, 5),
        [255, 255, 255, 255],
        "three arguments: its pixel size"
    );
    assert_eq!(
        at(15, 5),
        [0, 0, 255, 255],
        "the later call draws blue, scaled"
    );
    assert_eq!(
        at(21, 1),
        [0, 0, 255, 255],
        "a bitmap closed after the call"
    );
    assert_eq!(at(25, 1), [0, 0, 255, 255], "drawn twice from one hold");
    assert_eq!(
        at(0, 35),
        [255, 0, 0, 255],
        "the pattern as at createPattern"
    );
    assert_eq!(at(1, 35), [0, 0, 255, 255]);
    // The drawing crossed: only each paint's pattern, until collected, holds pixels. QuickJS
    // collects it as the paint returns; JavaScriptCore later.
    let paints = page
        .execute(|| {
            page.context
                .eval::<f64>(rong::Source::from_bytes("globalThis.paints"))
                .map_err(|e| crate::engine::js_error(&page.context, e))
        })
        .unwrap();
    assert!(page.bitmaps.lock().unwrap().holding() <= paints as usize);
}

#[test]
fn a_pattern_repeats_its_image_along_the_axes_it_names_once_bound() {
    let mut page = ViewSession::new(&source(
        "function render(){return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{paint:ctx=>{\
         ctx.fillStyle=ctx.createPattern('public/t.png','repeat');ctx.fillRect(0,0,40,10);\
         const once=ctx.createPattern('public/t.png','no-repeat');once.setTransform({e:0,f:20});ctx.fillStyle=once;ctx.fillRect(0,20,40,10)},\
         'aria-label':'Pad',style:{width:40,height:40}}))}",
    ))
    .unwrap();
    let before = painted(&mut page, 100, 100).unwrap();
    assert_eq!(
        pixel(before, 0, 0),
        [255, 255, 255, 255],
        "nothing before it loads"
    );
    let tile = png(2, 1, &[255, 0, 0, 255, 0, 0, 255, 255]);
    assert!(page.load_image("public/t.png", &tile).unwrap());
    let frame = page
        .prepare_native(100, 100, 1.0, true, None, Ok)
        .unwrap()
        .rasterize()
        .unwrap();
    let at =
        |x: usize, y: usize| frame.pixels.data_as_u8_slice()[(y * 100 + x) * 4..][..4].to_vec();
    assert_eq!(at(0, 5), [255, 0, 0, 255]);
    assert_eq!(at(1, 5), [0, 0, 255, 255]);
    assert_eq!(at(30, 5), [255, 0, 0, 255], "repeated");
    assert_eq!(at(0, 20), [255, 0, 0, 255], "placed by its transform");
    assert_eq!(at(30, 20), [255, 255, 255, 255], "not repeated");
    assert_eq!(
        at(0, 25),
        [255, 255, 255, 255],
        "one row, not repeated down"
    );
}

#[test]
fn an_append_chain_flattens_so_limits_bound_one_append_not_the_history() {
    let mut page = pad_page();
    page.eval("pad.draw(ctx=>{ctx.fillStyle='#ff0000';ctx.fillRect(0,0,10,10)})")
        .unwrap();
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    page.eval("for(let i=0;i<300;i++)pad.append(ctx=>{ctx.fillStyle='#0000ff';ctx.fillRect(i%40,20,1,1)})")
        .unwrap();
    let display = page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    let drawing = page.renderer.canvases.get(1).unwrap();
    assert!(drawing.chunks() < 256, "{} chunks", drawing.chunks());
    assert!(matches!(
        drawing.items().next(),
        Some(crate::scene::canvas::Item::Raster { .. })
    ));
    let frame = display.rasterize().unwrap();
    let at =
        |x: usize, y: usize| frame.pixels.data_as_u8_slice()[(y * 100 + x) * 4..][..4].to_vec();
    assert_eq!(at(5, 5), [255, 0, 0, 255], "the flattened draw stays");
    assert_eq!(at(0, 20), [0, 0, 255, 255], "the flattened appends stay");
    assert_eq!(at(39, 20), [0, 0, 255, 255], "the latest appends show");
    // Two appends each near the mark limit: the second goes on top of the first, flattened.
    let marks = crate::protocol::limits::CANVAS_MARKS - 1;
    page.eval(&format!(
        "const xy=n=>{{const a=[];for(let i=0;i<n;i++)a.push(30,30);return a}};\
         pad.append(ctx=>{{ctx.fillStyle='#00ff00';ctx.points(xy({marks}),2)}});\
         pad.append(ctx=>{{ctx.fillStyle='#000000';ctx.points(xy({marks}),1)}})"
    ))
    .unwrap();
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    page.eval("1").unwrap();
    let display = page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    let frame = display.rasterize().unwrap();
    let at =
        |x: usize, y: usize| frame.pixels.data_as_u8_slice()[(y * 100 + x) * 4..][..4].to_vec();
    assert_eq!(at(31, 31), [0, 255, 0, 255], "the first, flattened");
    assert_eq!(at(30, 30), [0, 0, 0, 255], "the second on top");
    assert_eq!(at(5, 5), [255, 0, 0, 255]);
}

#[test]
fn to_image_writes_the_picture_once_its_images_load_and_rejects_when_one_fails() {
    use std::sync::{Arc, Mutex};
    type Written = Vec<(Vec<u8>, String)>;
    let written: Arc<Mutex<Written>> = Arc::default();
    let mut page = pad_page();
    let sink = Arc::clone(&written);
    page.set_picture_writer(Arc::new(move |bytes: &[u8], extension: &str| {
        let mut sink = sink.lock().unwrap();
        sink.push((bytes.to_vec(), extension.to_owned()));
        Ok(format!("lx://temp/canvas/{}.{extension}", sink.len()))
    }));
    page.eval(
        "pad.draw(ctx=>{ctx.fillStyle='accent';ctx.fillRect(0,0,20,40);ctx.drawImage('public/p.png',20,0,20,20)});\
         pad.toImage({scale:2}).then(p=>globalThis.path=p,e=>globalThis.path=String(e))",
    )
    .unwrap();
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    page.eval("if(globalThis.path!==undefined)throw Error('answered before the image loaded')")
        .unwrap();
    assert!(
        page.load_image("public/p.png", &png(1, 1, &[0, 0, 255, 255]))
            .unwrap()
    );
    page.prepare_native(100, 100, 1.0, true, None, Ok).unwrap();
    // The answer reaches the page before the next frame's render.
    assert_eq!(page.canvas_picture_poll(), Some(std::time::Duration::ZERO));
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    page.eval("if(globalThis.path!=='lx://temp/canvas/1.png')throw Error(String(globalThis.path))")
        .unwrap();
    let (bytes, extension) = written.lock().unwrap()[0].clone();
    assert_eq!(extension, "png");
    let picture = ::image::load_from_memory(&bytes).unwrap().to_rgba8();
    assert_eq!(picture.dimensions(), (80, 80), "the canvas at scale 2");
    let accent = page.renderer.palette.role(lingxia_theme::Role::Accent);
    assert_eq!(
        picture.get_pixel(10, 10).0,
        accent,
        "theme roles resolve in this appearance"
    );
    assert_eq!(
        picture.get_pixel(60, 10).0,
        [0, 0, 255, 255],
        "the loaded image"
    );
    assert_eq!(
        picture.get_pixel(60, 60).0[3],
        0,
        "transparent where nothing drew"
    );
    // A failed image rejects; a JPEG composes over black.
    page.eval(
        "pad.draw(ctx=>ctx.drawImage('public/gone.png',0,0));\
         pad.toImage().then(p=>globalThis.gone=p,e=>globalThis.gone=e.code+' '+e.message)",
    )
    .unwrap();
    page.prepare_native(100, 100, 1.0, true, None, Ok).unwrap();
    page.image_completed(
        crate::ImageSource {
            source: "public/gone.png".into(),
            retry_key: String::new(),
        },
        Err(crate::scene::image::ImageError::new(
            crate::scene::image::ImageErrorCode::NotFound,
            "gone",
        )),
    );
    page.prepare_native(100, 100, 1.0, true, None, Ok).unwrap();
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    page.eval("if(!/^VIEW_CANVAS .*public\\/gone.png.* failed to load/.test(globalThis.gone))throw Error(String(globalThis.gone))")
        .unwrap();
    page.eval("pad.draw(ctx=>{ctx.fillStyle='#ffffff';ctx.fillRect(0,0,10,10)});pad.toImage({type:'jpeg',quality:1})")
        .unwrap();
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    let (bytes, extension) = written.lock().unwrap()[1].clone();
    assert_eq!(extension, "jpg");
    let picture = ::image::load_from_memory(&bytes).unwrap().to_rgb8();
    assert_eq!(
        picture.dimensions(),
        (40, 40),
        "the device scale by default"
    );
    assert!(near(&picture.get_pixel(5, 5).0, [255, 255, 255], 4));
    assert!(near(&picture.get_pixel(30, 30).0, [0, 0, 0], 4));
}

#[test]
fn a_picture_path_set_as_state_shows_in_the_next_render() {
    let mut page = ViewSession::new(&source(
        "function render(){const c=useCanvas();const shown=useLocal('none');globalThis.pad=c;globalThis.shown=shown;\
         return h('view',{},h('canvas',{ref:c,'aria-label':'Pad',style:{width:40,height:40}}),h('view',{'data-testid':shown.value,style:{width:4,height:4}}))}",
    ))
    .unwrap();
    painted(&mut page, 100, 100).unwrap();
    page.set_picture_writer(std::sync::Arc::new(|_: &[u8], _: &str| {
        Ok("lx://temp/a.png".into())
    }));
    page.eval("pad.draw(ctx=>ctx.fillRect(0,0,4,4));pad.toImage().then(p=>shown.set(p))")
        .unwrap();
    page.prepare_native(100, 100, 1.0, true, None, Ok).unwrap();
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    assert!(page.has_local_updates(), "the path waits for a render");
    let display = page.prepare_native(100, 100, 1.0, true, None, Ok).unwrap();
    assert!(
        display
            .nodes
            .iter()
            .any(|node| node.test_id == "lx://temp/a.png")
    );
}

#[test]
fn a_picture_whose_image_never_answers_rejects_once_its_wait_runs_out() {
    let mut page = pad_page();
    page.set_picture_writer(std::sync::Arc::new(|_: &[u8], _: &str| Ok(String::new())));
    page.eval(
        "pad.draw(ctx=>ctx.drawImage('public/slow.png',0,0));\
         pad.toImage().then(p=>globalThis.slow=p,e=>globalThis.slow=e.code+' '+e.message)",
    )
    .unwrap();
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    assert!(page.canvas_picture_poll().is_some(), "the host looks again");
    std::thread::sleep(crate::session::canvas::PICTURE_WAIT);
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    page.eval(
        "if(!/^VIEW_CANVAS .*not ready/.test(globalThis.slow))throw Error(String(globalThis.slow))",
    )
    .unwrap();
    assert!(page.canvas_picture_poll().is_none());
}

#[test]
fn a_font_that_loads_reshapes_text_a_handle_drew() {
    let mut page = pad_page();
    page.eval("pad.draw(ctx=>{ctx.font='20px Wide';ctx.fillText('mm',0,20)})")
        .unwrap();
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    let width = |page: &ViewSession| {
        use kurbo::Shape;
        page.renderer
            .canvases
            .get(1)
            .unwrap()
            .items()
            .find_map(|item| match item {
                crate::scene::canvas::Item::Fill { path, .. } => Some(path.bounding_box().width()),
                _ => None,
            })
            .unwrap()
    };
    let before = width(&page);
    page.register_font("Wide", include_bytes!("wide.ttf").to_vec())
        .unwrap();
    assert!(
        (width(&page) - before).abs() > 1.0,
        "{before} → {}",
        width(&page)
    );
}

/// Filled, stroked, measured and drawn off screen, a weight the face lacks grows its outlines by
/// as much as a text's.
#[test]
fn a_bold_the_face_lacks_is_drawn_bolder_wherever_a_canvas_has_text() {
    use kurbo::Shape;
    const SIZE: f32 = 48.0;
    let drawn = |weight: &str| {
        let mut page = ViewSession::new(&source(
            "function render(){const c=useCanvas();globalThis.pad=c;return h('canvas',{ref:c,'aria-label':'Pad',style:{width:100,height:100}})}",
        ))
        .unwrap();
        page.register_font("Wide", include_bytes!("wide.ttf").to_vec())
            .unwrap();
        painted(&mut page, 100, 100).unwrap();
        page.eval(&format!(
            "const font='{weight} {SIZE}px Wide';\
             pad.draw(ctx=>{{ctx.font=font;ctx.fillText('m',0,60);ctx.strokeText('m',0,60);globalThis.m=ctx.measureText('m')}});\
             const off=new OffscreenCanvas(100,100).getContext('2d');off.font=font;off.fillText('m',0,60);\
             globalThis.dark=off.getImageData(0,0,100,100).data.reduce((sum,value)=>sum+value,0)"
        ))
        .unwrap();
        let frame = page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
        let shown = frame.rasterize().unwrap();
        let shown: u64 = (shown.pixels.data_as_u8_slice().iter())
            .map(|value| u64::from(*value))
            .sum();
        let (mut filled, mut stroked) = (None, None);
        for item in page.renderer.canvases.get(1).unwrap().items() {
            match item {
                crate::scene::canvas::Item::Fill { path, .. } => filled = Some(path.bounding_box()),
                crate::scene::canvas::Item::Stroke { path, .. } => {
                    stroked = Some(path.bounding_box())
                }
                _ => {}
            }
        }
        let filled = filled.unwrap();
        assert_eq!(Some(filled), stroked, "{weight}");
        page.eval(&format!(
            "const same=(a,b)=>{{if(Math.abs(a-b)>1e-3)throw Error(a+' is not '+b)}};\
             same(-m.actualBoundingBoxLeft,{});same(m.actualBoundingBoxRight,{});\
             same(-m.actualBoundingBoxAscent,{});same(m.actualBoundingBoxDescent,{})",
            filled.x0, filled.x1, filled.y0, filled.y1
        ))
        .unwrap();
        let number = |code: &str| {
            page.execute(|| {
                page.context
                    .eval::<f64>(rong::Source::from_bytes(code))
                    .map_err(|e| crate::engine::js_error(&page.context, e))
            })
            .unwrap()
        };
        (filled, shown, number("dark"), number("m.width"))
    };
    let (regular, bold) = (drawn("normal"), drawn("bold"));
    let reach = f64::from(crate::scene::paint::embolden_reach(SIZE));
    let grown = regular.0.inflate(reach, reach);
    for (is, wanted) in [
        (bold.0.x0, grown.x0),
        (bold.0.y0, grown.y0),
        (bold.0.x1, grown.x1),
        (bold.0.y1, grown.y1),
    ] {
        assert!((is - wanted).abs() < 0.05, "{:?}, not {grown:?}", bold.0);
    }
    assert!(bold.1 != regular.1, "the frame shows it");
    assert!(bold.2 > regular.2, "off screen: {} {}", bold.2, regular.2);
    assert_eq!(bold.3, regular.3, "the advance stays, as a text's does");
}

/// Scratch-card cost: a foil card erased by 400 brush dabs, prepared and rasterized; run with
/// `--ignored --nocapture` before and after a paint-path change.
#[test]
#[ignore]
fn scratch_card_cost() {
    let mut page = ViewSession::new(&source(
        "function render(){return h('canvas',{paint:ctx=>{ctx.fillStyle='#8d949e';ctx.fillRect(0,0,320,140);\
         for(let i=0;i<400;i++){const x=(i*37)%320,y=(i*53)%140;ctx.save();ctx.beginPath();ctx.arc(x,y,16,0,6.3);ctx.clip();ctx.clearRect(x-16,y-16,32,32);ctx.restore()}},\
         'aria-label':'Card',style:{width:320,height:140}})}",
    ))
    .unwrap();
    painted(&mut page, 320, 160).unwrap();
    let started = std::time::Instant::now();
    for _ in 0..20 {
        let display = page.prepare_native(320, 160, 1.0, true, None, Ok).unwrap();
        display.rasterize().unwrap();
    }
    println!("scratch card: {:?} per frame", started.elapsed() / 20);
    // The same card erased with destination-out dabs: one layer for the whole run.
    let mut page = ViewSession::new(&source(
        "function render(){return h('canvas',{paint:ctx=>{ctx.fillStyle='#8d949e';ctx.fillRect(0,0,320,140);\
         ctx.globalCompositeOperation='destination-out';\
         for(let i=0;i<400;i++){const x=(i*37)%320,y=(i*53)%140;ctx.beginPath();ctx.arc(x,y,16,0,6.3);ctx.fill()}},\
         'aria-label':'Card',style:{width:320,height:140}})}",
    ))
    .unwrap();
    painted(&mut page, 320, 160).unwrap();
    let started = std::time::Instant::now();
    for _ in 0..20 {
        let display = page.prepare_native(320, 160, 1.0, true, None, Ok).unwrap();
        display.rasterize().unwrap();
    }
    println!(
        "destination-out card: {:?} per frame",
        started.elapsed() / 20
    );
}

/// Shadow and flatten costs; run with `--ignored --nocapture` before and after a change.
#[test]
#[ignore]
fn canvas_effect_costs() {
    let frame = |paint: &str| {
        let mut page = ViewSession::new(&source(&format!(
            "function render(){{return h('canvas',{{paint:ctx=>{{{paint}}},'aria-label':'Card',style:{{width:320,height:140}}}})}}"
        )))
        .unwrap();
        painted(&mut page, 320, 160).unwrap();
        let started = std::time::Instant::now();
        for _ in 0..20 {
            let display = page.prepare_native(320, 160, 1.0, true, None, Ok).unwrap();
            display.rasterize().unwrap();
        }
        started.elapsed() / 20
    };
    let dots = "for(let i=0;i<400;i++){const x=(i*37)%320,y=(i*53)%140;ctx.beginPath();ctx.arc(x,y,6,0,6.3);ctx.fill()}";
    println!("400 dots: {:?} per frame", frame(dots));
    println!(
        "400 dots, shadowed: {:?} per frame",
        frame(&format!(
            "ctx.shadowColor='#0008';ctx.shadowBlur=6;ctx.shadowOffsetY=3;{dots}"
        ))
    );
    println!(
        "400 dots, blurred: {:?} per frame",
        frame(&format!("ctx.filter='blur(3px)';{dots}"))
    );
    // 2000 appends of one segment each: a flatten every 256.
    let mut page = ViewSession::new(&source(
        "function render(){const c=useCanvas();globalThis.pad=c;return h('canvas',{ref:c,'aria-label':'Pad',style:{width:320,height:140}})}",
    ))
    .unwrap();
    painted(&mut page, 320, 160).unwrap();
    let (mut worst, started) = (std::time::Duration::ZERO, std::time::Instant::now());
    for i in 0..2000 {
        page.eval(&format!(
            "pad.append(ctx=>{{ctx.lineWidth=3;ctx.beginPath();ctx.moveTo({x},{y});ctx.lineTo({x}+4,{y}+3);ctx.stroke()}})",
            x = (i * 7) % 300,
            y = (i * 3) % 130
        ))
        .unwrap();
        let one = std::time::Instant::now();
        page.prepare_native(320, 160, 1.0, false, None, Ok).unwrap();
        worst = worst.max(one.elapsed());
    }
    println!(
        "2000 appends: {:?} per append frame (prepare only), worst {worst:?}",
        started.elapsed() / 2000
    );
}

#[test]
fn a_soft_eraser_inside_a_clip_erases_what_the_canvas_holds() {
    let at = drawn(
        "ctx.fillStyle='#ff0000';ctx.fillRect(0,0,40,40);ctx.beginPath();ctx.rect(0,0,40,40);ctx.clip();\
         ctx.globalCompositeOperation='destination-out';ctx.filter='blur(1px)';ctx.fillRect(10,10,20,20)",
    );
    assert_eq!(at(20, 20), [255, 255, 255, 255], "erased to the page");
    assert_eq!(at(2, 2), [255, 0, 0, 255], "kept outside the eraser");
}

#[test]
fn a_pattern_follows_the_transform_a_path_and_text_fill_under() {
    let mut page = ViewSession::new(&source(
        "function render(){return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{paint:ctx=>{\
         const once=ctx.createPattern('public/t.png','no-repeat');once.setTransform({a:10,d:10});ctx.fillStyle=once;\
         ctx.translate(20,20);ctx.beginPath();ctx.rect(0,0,20,10);ctx.fill()},\
         'aria-label':'Pad',style:{width:60,height:60}}))}",
    ))
    .unwrap();
    painted(&mut page, 100, 100).unwrap();
    let tile = png(2, 1, &[255, 0, 0, 255, 0, 0, 255, 255]);
    assert!(page.load_image("public/t.png", &tile).unwrap());
    let frame = page
        .prepare_native(100, 100, 1.0, true, None, Ok)
        .unwrap()
        .rasterize()
        .unwrap();
    let at =
        |x: usize, y: usize| frame.pixels.data_as_u8_slice()[(y * 100 + x) * 4..][..4].to_vec();
    // Sampled between the two texels' centres, so within a filtering margin.
    assert!(
        near(&at(25, 25), [255, 0, 0, 255], 24),
        "the tile moved with the path: {:?}",
        at(25, 25)
    );
    assert!(near(&at(35, 25), [0, 0, 255, 255], 24), "{:?}", at(35, 25));
    assert_eq!(at(45, 25), [255, 255, 255, 255], "not repeated");
}

#[test]
fn a_chain_waits_to_flatten_until_the_images_it_draws_have_loaded() {
    let mut page = pad_page();
    page.eval("pad.draw(ctx=>ctx.drawImage('public/late.png',0,0,10,10))")
        .unwrap();
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    page.eval("for(let i=0;i<300;i++)pad.append(ctx=>{ctx.fillStyle='#00ff00';ctx.fillRect(i%40,20,1,1)})")
        .unwrap();
    for _ in 0..4 {
        page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    }
    assert!(
        page.load_image("public/late.png", &png(1, 1, &[0, 0, 255, 255]))
            .unwrap()
    );
    let display = page.prepare_native(100, 100, 1.0, true, None, Ok).unwrap();
    assert_eq!(
        pixel(display, 5, 5),
        [0, 0, 255, 255],
        "the image still draws"
    );
}

#[test]
fn to_image_on_a_canvas_its_handler_mounts_waits_for_the_layout_that_shows_it() {
    let mut page = ViewSession::new(&source(
        "function render(){const pad=useCanvas();const on=useLocal(false);globalThis.pad=pad;globalThis.on=on;\
         return h('view',{},on.value&&h('canvas',{ref:pad,paint:ctx=>ctx.fillRect(0,0,4,4),'aria-label':'Pad',style:{width:20,height:20}}))}",
    ))
    .unwrap();
    painted(&mut page, 100, 100).unwrap();
    page.set_picture_writer(std::sync::Arc::new(|_: &[u8], _: &str| {
        Ok("lx://temp/a".into())
    }));
    page.eval(
        "on.set(true);pad.toImage().then(p=>globalThis.path=p,e=>globalThis.path='E '+e.message)",
    )
    .unwrap();
    page.prepare_native(100, 100, 1.0, true, None, Ok).unwrap();
    page.prepare_native(100, 100, 1.0, false, None, Ok).unwrap();
    page.eval("if(globalThis.path!=='lx://temp/a')throw Error(String(globalThis.path))")
        .unwrap();
}

#[test]
fn a_full_report_set_stays_silent_instead_of_reporting_every_frame() {
    let mut page = pad_page();
    for n in 0..256 {
        assert!(page.canvas_report(format!("VIEW_CANVAS: report {n}")));
    }
    assert!(!page.canvas_report("VIEW_CANVAS: report 0".into()));
    assert!(!page.canvas_report("VIEW_CANVAS: one more".into()));
    assert!(!page.canvas_report("VIEW_CANVAS: one more".into()));
}

/// Static chart paths against a ticking label: what re-encoding unchanged paths each frame
/// costs. Run with `--release --ignored --nocapture`.
#[test]
#[ignore]
fn static_chart_path_cost() {
    let page = |charts: usize| {
        ViewSession::new(&source(&format!(
            "const line=Array.from({{length:200}},(_,i)=>`${{i?'L':'M'}}${{i*1.6}} ${{80+60*Math.sin(i/9)}}`).join(' ');\
             function render(){{const n=useLocal(0);globalThis.tick=()=>n.set(n.value+1);\
             return h('view',{{}},h('text',{{}},String(n.value)),\
             ...Array.from({{length:{charts}}},(_,c)=>h('vector',{{key:c,'aria-hidden':true,style:{{width:320,height:160}},\
             viewBox:[0,0,320,160],paths:[{{d:line,stroke:'#2563eb',strokeWidth:2}},{{d:line+' L318 160 L0 160 Z',fill:'#2563eb22'}}]}})))}}"
        )))
        .unwrap()
    };
    for charts in [0, 4, 16] {
        let mut page = page(charts);
        page.layout(360, 3000, 2.0).unwrap();
        let frames = 30;
        let (mut prepare, mut raster) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
        for _ in 0..frames {
            page.eval("tick()").unwrap();
            let started = std::time::Instant::now();
            let display = page.prepare_native(360, 3000, 2.0, true, None, Ok).unwrap();
            prepare += started.elapsed();
            let started = std::time::Instant::now();
            display.rasterize().unwrap();
            raster += started.elapsed();
        }
        println!(
            "{charts} charts: prepare {:?}, rasterize {:?} per frame",
            prepare / frames,
            raster / frames
        );
    }
}
