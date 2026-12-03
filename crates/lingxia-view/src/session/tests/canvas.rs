//! A `<canvas>` picture reaches its canvas beside the frame: from `paint`, a handle or `onFrame`.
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
        "globalThis.renders=0;function render(){globalThis.renders++;const c=useCanvas('c');globalThis.pad=c;return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{ref:c,'aria-label':'Pad',style:{width:40,height:40}}))}",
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
        "function render(){const shown=useLocal('shown',true);globalThis.shown=shown;const Pad=({name})=>{const c=useCanvas(name);globalThis[name]=c;return h('canvas',{ref:c,'aria-label':name,style:{width:40,height:40}})};return h('view',{style:{backgroundColor:'#ffffff'}},shown.value?h(Pad,{name:'a'}):null,h(Pad,{name:'b'}))}",
    ))
    .unwrap();
    painted(&mut page, 100, 100).unwrap();
    // Drawn, then unmounted before any frame took the drawing.
    page.eval("a.draw(ctx=>{ctx.fillStyle='#ff0000';ctx.fillRect(0,0,40,40)});shown.set(false)")
        .unwrap();
    let display = painted(&mut page, 100, 100).unwrap();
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
fn an_append_adds_to_the_shown_drawing_and_a_draw_replaces_it() {
    let mut page = ViewSession::new(&source(
        "function render(){const c=useCanvas('c');globalThis.pad=c;return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{ref:c,'aria-label':'Pad',style:{width:40,height:40}}))}",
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
        "function render(){const c=useCanvas('c');globalThis.pad=c;return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{ref:c,'aria-label':'Pad',style:{width:40,height:40}}))}",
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
    display.bind_images(&images).unwrap();
    assert_eq!(pixel(display, 20, 20), [255, 0, 0, 255]);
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

    /// A page whose `Pad` runs `onFrame` red before 50 ms of its clock and blue after, below a
    /// `gap`, and throws at `boom` ms; failures land in `failures` rather than the log.
    fn page() -> ViewSession {
        let mut page = ViewSession::new(&source(
            "globalThis.calls=[];globalThis.failures=[];globalThis.padRuns=0;globalThis.__lingxiaCanvasFailed=m=>failures.push(m);\
             function Pad(){padRuns++;const on=useLocal('on',true);const n=useLocal('n',0);globalThis.on=on;globalThis.n=n;n.value;\
             const tick=(ctx,f)=>{calls.push(f.time);if(globalThis.boom!=null&&f.time>=boom)throw Error('boom');ctx.fillStyle=f.time<50?'#ff0000':'#0000ff';ctx.fillRect(0,0,f.width,f.height)};\
             return h('canvas',{paint:ctx=>{ctx.fillStyle='#00ff00';ctx.fillRect(0,0,40,40)},onFrame:on.value?tick:undefined,frameRate:globalThis.rate,'aria-label':'Pad',style:{width:40,height:40,flexShrink:0}})}\
             function render(){const label=useLocal('label',0);const shown=useLocal('shown',true);globalThis.label=label;globalThis.shown=shown;\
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
        // The frame that renders the removal still runs the old onFrame, before the render.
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
        page.eval("if(failures.length!==1||!failures[0].startsWith('UI_CANVAS: onFrame of a canvas threw'))throw Error(JSON.stringify(failures))")
            .unwrap();
        assert_eq!(
            pixel(failed, 20, 20),
            GREEN,
            "paint shows once no frame runs"
        );
        assert_eq!(wakeup(&page, 66), Wakeup::None);
        frame(&mut page, 83, false, 0.0);
        calls(&page, "[0,50]");
        // A render passes a new onFrame.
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
