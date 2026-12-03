//! A `<canvas>` drawing made outside render reaches its canvas beside the frame.
use crate::ViewSession;
use crate::session::tests::source;

fn pixel(display: crate::DisplayList, x: usize, y: usize) -> Vec<u8> {
    let frame = display.rasterize().unwrap();
    let at = (y * 100 + x) * 4;
    frame.pixels.data_as_u8_slice()[at..at + 4].to_vec()
}

#[test]
fn a_drawing_outside_render_repaints_its_canvas_without_a_render_or_a_layout() {
    let mut page = ViewSession::new(&source(
        "globalThis.renders=0;function render(){globalThis.renders++;const c=useCanvas('c');globalThis.pad=c;return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{canvas:c,'aria-label':'Pad',style:{width:40,height:40}}))}",
    ))
    .unwrap();
    let first = page.layout(100, 100, 1.0).unwrap();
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
        "function render(){const shown=useLocal('shown',true);globalThis.shown=shown;const Pad=({name})=>{const c=useCanvas(name);globalThis[name]=c;return h('canvas',{canvas:c,'aria-label':name,style:{width:40,height:40}})};return h('view',{style:{backgroundColor:'#ffffff'}},shown.value?h(Pad,{name:'a'}):null,h(Pad,{name:'b'}))}",
    ))
    .unwrap();
    page.layout(100, 100, 1.0).unwrap();
    // Drawn, then unmounted before any frame took the drawing.
    page.eval("a.draw(ctx=>{ctx.fillStyle='#ff0000';ctx.fillRect(0,0,40,40)});shown.set(false)")
        .unwrap();
    let display = page.layout(100, 100, 1.0).unwrap();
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
        "function render(){const c=useCanvas('c');globalThis.pad=c;return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{canvas:c,'aria-label':'Pad',style:{width:40,height:40}}))}",
    ))
    .unwrap();
    page.layout(100, 100, 1.0).unwrap();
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
        "function render(){const c=useCanvas('c');globalThis.pad=c;return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{canvas:c,'aria-label':'Pad',style:{width:40,height:40}}))}",
    ))
    .unwrap();
    page.layout(100, 100, 1.0).unwrap();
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
        "function render(){const c=useCanvas('c');c.draw(ctx=>{ctx.fillStyle='#ff0000';ctx.fillRect(0,0,40,40);ctx.clearRect(0,0,10,10);ctx.save();ctx.beginPath();ctx.rect(20,20,10,10);ctx.clip();ctx.clearRect(15,15,40,40);ctx.restore()});return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{canvas:c,'aria-label':'Pad',style:{width:40,height:40}}))}",
    ))
    .unwrap();
    let display = page.layout(100, 100, 1.0).unwrap();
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
        "function render(){const c=useCanvas('c');c.draw(ctx=>{const g=ctx.createLinearGradient(0,0,40,0);g.addColorStop(0,'#ff0000');g.addColorStop(1,'#0000ff');ctx.fillStyle=g;ctx.translate(0,20);ctx.fillRect(0,0,40,20)});return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{canvas:c,'aria-label':'Pad',style:{width:40,height:40}}))}",
    ))
    .unwrap();
    let display = page.layout(100, 100, 1.0).unwrap();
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
        "function render(){const c=useCanvas('c');c.draw(ctx=>{ctx.fillStyle='#ff0000';ctx.font='bold 30px sans-serif';ctx.textAlign='right';ctx.textBaseline='middle';ctx.fillText('MM',80,20)});return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{canvas:c,'aria-label':'Pad',style:{width:80,height:40}}))}",
    ))
    .unwrap();
    let display = page.layout(100, 100, 1.0).unwrap();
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
        "function render(){const c=useCanvas('c');c.draw(ctx=>{ctx.imageSmoothingEnabled=false;ctx.drawImage('public/p.png',0,0,40,40)});return h('view',{style:{backgroundColor:'#ffffff'}},h('canvas',{canvas:c,'aria-label':'Pad',style:{width:40,height:40}}))}",
    ))
    .unwrap();
    let display = page.layout(100, 100, 1.0).unwrap();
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
        "globalThis.renders=0;function render(){globalThis.renders++;const c=useCanvas('c');c.draw(ctx=>{ctx.fillStyle='accent';ctx.fillRect(0,0,40,40)});return h('canvas',{canvas:c,'aria-label':'Pad',style:{width:40,height:40}})}",
    ))
    .unwrap();
    page.set_environment(env("light")).unwrap();
    let light = pixel(page.layout(100, 100, 1.0).unwrap(), 20, 20);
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
