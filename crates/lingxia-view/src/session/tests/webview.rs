//! `<webview>` layout, identity stability, semantics, hit-testing, and `WebHole` composition tests.
use crate::ViewSession;
use crate::interaction::frame::PresentedFrame;
use crate::semantics::ids::SemanticIds;
use crate::semantics::projection::{Projection, Role};
use crate::session::lifecycle::CommitTicket;
use crate::session::tests::source;

#[test]
fn webview_requires_aria_label_and_projects_semantics_and_replaced_layout() {
    let missing = source("function render(){return h('webview',{src:'https://example.com'})}");
    let mut broken = ViewSession::new(&missing).unwrap();
    let Err(err) = broken.layout(300, 200, 1.0) else {
        panic!("expected VIEW_WEBVIEW error");
    };
    assert!(err.contains("VIEW_WEBVIEW"), "unexpected error: {err}");

    let module = source(
        "globalThis.src='https://example.com/a';globalThis.sheet=false;globalThis.show=true;\
         function render(){const web=useWebView();return h('page',{},globalThis.show&&h('webview',{webView:web,'aria-label':'Article','data-testid':'wv',src:globalThis.src}),globalThis.show&&h('dialog',{open:globalThis.sheet,'aria-label':'Sheet','data-testid':'sheet',style:{width:'100%',height:'70%',marginTop:'auto',marginBottom:0,marginLeft:0,marginRight:0}},h('webview',{webView:web,'aria-label':'Article','data-testid':'wv-sheet',style:{width:'100%',height:'100%'}})))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(300, 400, 1.0).unwrap();
    let node = first.nodes.iter().find(|n| n.test_id == "wv").unwrap();
    // Default replaced sizing: width 100% (300), height 150.
    assert_eq!(node.bounds, [0.0, 0.0, 300.0, 150.0]);
    let wv1 = node.webview.as_ref().unwrap().clone();
    assert_eq!(wv1.web_id, "wv-1");
    assert_eq!(wv1.src, "https://example.com/a");
    assert!(wv1.active);
    assert!(!wv1.in_top_layer);
    assert!(!wv1.degraded);
    assert!(!first.top_layer_open());

    // Semantics projection exposes Role::WebView with its accessible name.
    let presented = PresentedFrame::new(CommitTicket::new(1), 1.0, first.nodes.clone());
    let mut ids = SemanticIds::default();
    ids.update(presented.nodes.iter().map(|n| n.identity.as_ref()));
    let projection = Projection {
        frame: &presented,
        ids: &ids,
        keyboard_focus: None,
        inert: false,
        drags: None,
        obscured: [0.0; 4],
        touch_target: 0.0,
    };
    let sem_id = projection
        .reading_order()
        .into_iter()
        .find(|id| projection.node(*id).is_some_and(|n| n.test_id == "wv"))
        .expect("webview semantic node");
    let sem = projection.node(sem_id).unwrap();
    assert_eq!(sem.role, Role::WebView);
    assert_eq!(sem.name, "Article");
    assert!(sem.focusable);

    // Opening a 70%-height `<dialog>` sheet hands the exact same `wv-1` session to the dialog slot!
    page.eval("globalThis.src='https://example.com/b';globalThis.sheet=true")
        .unwrap();
    let sheet = page.layout(300, 400, 1.0).unwrap();
    assert!(sheet.top_layer_open(), "dialog sheet lifts top layer");
    let inline_node = sheet.nodes.iter().find(|n| n.test_id == "wv").unwrap();
    assert!(!inline_node.webview.as_ref().unwrap().active);
    assert!(crate::scene::webview::mount_of(inline_node).is_none());

    let sheet_node = sheet
        .nodes
        .iter()
        .find(|n| n.test_id == "wv-sheet")
        .unwrap();
    assert_eq!(sheet_node.bounds, [0.0, 120.0, 300.0, 280.0]);
    let wv_sheet = sheet_node.webview.as_ref().unwrap();
    assert_eq!(wv_sheet.web_id, "wv-1");
    assert_eq!(wv_sheet.src, "https://example.com/b");
    assert!(wv_sheet.active);
    assert!(wv_sheet.in_top_layer);

    // Unmounting all `<webview>` nodes of the session and later remounting allocates a fresh `wv-2` id.
    page.eval("globalThis.show=false").unwrap();
    let empty = page.layout(300, 400, 1.0).unwrap();
    assert!(empty.nodes.iter().all(|n| n.webview.is_none()));
    page.eval("globalThis.show=true;globalThis.sheet=false")
        .unwrap();
    let remounted = page.layout(300, 400, 1.0).unwrap();
    let wv2 = remounted
        .nodes
        .iter()
        .find(|n| n.test_id == "wv")
        .unwrap()
        .webview
        .as_ref()
        .unwrap();
    assert_eq!(wv2.web_id, "wv-2");
}

#[test]
fn webview_at_respects_rounded_corners_scroll_clips_overlays_and_dialogs() {
    let module = source(
        "globalThis.modal=false;globalThis.faded=false;\
         function render(){return h('page',{},h('button',{'data-testid':'under',onClick(){},style:{position:'absolute',top:20,left:20,width:100,height:100}},'Under'),h('scroll',{style:{width:200,height:120,overflow:'hidden'}},h('view',{style:{opacity:globalThis.faded?0.5:1}},h('webview',{'aria-label':'Embed','data-testid':'wv',src:'https://example.com',style:{width:160,height:200,borderRadius:30}}))),h('button',{'data-testid':'fab',onClick(){},style:{position:'absolute',top:50,left:50,width:24,height:24}},'FAB'),globalThis.modal&&h('dialog',{open:true,'aria-label':'Confirm',style:{width:180,height:100}},h('button',{onClick(){}},'OK')))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let display = page.layout(300, 300, 1.0).unwrap();
    let frame = PresentedFrame::new(CommitTicket::new(1), 1.0, display.nodes.clone());

    // Inside the visible, non-covered interior of `<webview>` (and over `under` button, which is behind `<webview>`!):
    let hit = frame.webview_at([120.0, 80.0], 48.0);
    assert_eq!(hit.map(|(_, n)| n.test_id.as_str()), Some("wv"));
    // `under` button behind `<webview>` must NOT be hit through `<webview>`!
    assert_eq!(frame.press_hit([30.0, 80.0], 48.0), None);

    // Rounded corner exterior `(2, 2)` of `borderRadius: 30` is outside `<webview>`:
    assert!(frame.webview_at([2.0, 2.0], 48.0).is_none());

    // Below `<scroll>`'s 120px height (`y = 150`) is clipped away:
    assert!(frame.webview_at([80.0, 150.0], 48.0).is_none());

    // Directly on FAB `(62, 62)` AND inside FAB's 48px touch band `(42, 62)` -> FAB claims it, NOT `<webview>`!
    assert!(frame.webview_at([62.0, 62.0], 48.0).is_none());
    assert!(frame.webview_at([42.0, 62.0], 48.0).is_none());

    // Degraded (`opacity: 0.5` ancestor) disables live `<webview>` hit-testing:
    page.eval("globalThis.faded=true").unwrap();
    let faded_display = page.layout(300, 300, 1.0).unwrap();
    let faded_wv = faded_display
        .nodes
        .iter()
        .find(|n| n.test_id == "wv")
        .unwrap()
        .webview
        .as_ref()
        .unwrap();
    assert!(faded_wv.degraded);
    let faded_frame = PresentedFrame::new(CommitTicket::new(2), 1.0, faded_display.nodes);
    assert!(faded_frame.webview_at([120.0, 80.0], 48.0).is_none());

    // Open modal `<dialog>` blocks `<webview>` hit-testing and marks mount `accessibility_hidden`:
    page.eval("globalThis.faded=false;globalThis.modal=true")
        .unwrap();
    let modal_display = page.layout(300, 300, 1.0).unwrap();
    let modal_node = modal_display
        .nodes
        .iter()
        .find(|n| n.test_id == "wv")
        .unwrap();
    let mount = crate::scene::webview::mount_of(modal_node).unwrap();
    assert!(mount.accessibility_hidden);
    let modal_frame = PresentedFrame::new(CommitTicket::new(3), 1.0, modal_display.nodes);
    assert!(modal_frame.webview_at([120.0, 80.0], 48.0).is_none());
}

#[cfg(not(target_os = "android"))]
#[test]
fn webview_paints_surface_placeholder_until_ready_then_punches_dest_out_hole_preserving_overlays() {
    let module = source(
        "globalThis.faded=false;\
         function render(){return h('page',{style:{backgroundColor:'#ffffff'}},h('view',{style:{opacity:globalThis.faded?0.5:1}},h('webview',{'aria-label':'Doc','data-testid':'wv',src:'https://example.com',style:{width:100,height:100,borderRadius:24}})),h('button',{'aria-label':'Over',onClick(){},style:{position:'absolute',top:40,left:40,width:20,height:20,backgroundColor:'#ff0000'}}))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let unready = page.layout(120, 120, 1.0).unwrap();
    let wv = unready
        .nodes
        .iter()
        .find(|n| n.test_id == "wv")
        .unwrap()
        .webview
        .as_ref()
        .unwrap()
        .clone();

    let pixel = |frame: &crate::Frame, x: usize, y: usize| -> [u8; 4] {
        let data = frame.pixels.data_as_u8_slice();
        let offset = (y * usize::from(frame.pixels.width()) + x) * 4;
        [
            data[offset],
            data[offset + 1],
            data[offset + 2],
            data[offset + 3],
        ]
    };

    // 1. Before `set_ready`: `<webview>` interior `(20, 20)` is opaque `surface` placeholder (alpha == 255, NO black/transparent flash).
    let shot_unready = unready.rasterize().unwrap();
    assert_eq!(pixel(&shot_unready, 20, 20)[3], 255);

    // 2. Flip `set_ready(true)`: interior `(20, 20)` punches transparent hole `[0, 0, 0, 0]`,
    //    rounded corner exterior `(1, 1)` stays opaque white canvas `[255, 255, 255, 255]`,
    //    and red `<button>` painted above `<webview>` at `(50, 50)` stays opaque red `[255, 0, 0, 255]`!
    assert!(crate::scene::webview::set_ready(wv.scope, &wv.web_id, true));
    let ready = page.layout(120, 120, 1.0).unwrap();
    let shot_ready = ready.rasterize().unwrap();
    assert_eq!(pixel(&shot_ready, 20, 20), [0, 0, 0, 0]);
    assert_eq!(pixel(&shot_ready, 1, 1), [255, 255, 255, 255]);
    assert_eq!(pixel(&shot_ready, 50, 50), [255, 0, 0, 255]);

    // 3. Faded (`opacity: 0.5`) with no picture yet, it is held live: the hole still reaches the
    //    native view through the faded group instead of showing the page behind.
    page.eval("globalThis.faded=true").unwrap();
    let degraded = page.layout(120, 120, 1.0).unwrap();
    assert!(
        degraded.has_web_hole(),
        "the surface stays transparent for it"
    );
    let shot_degraded = degraded.rasterize().unwrap();
    assert_eq!(pixel(&shot_degraded, 20, 20), [0, 0, 0, 0]);
    assert_eq!(
        pixel(&shot_degraded, 50, 50),
        [255, 0, 0, 255],
        "what draws over it stays"
    );
}

#[cfg(not(target_os = "android"))]
#[test]
fn a_moved_web_view_stays_live_and_a_faded_one_or_a_capture_draws_its_picture() {
    let module = source(
        "globalThis.motion='none';\
         function render(){const m=globalThis.motion;return h('page',{style:{backgroundColor:'#ffffff'}},h('view',{style:m==='fade'?{opacity:0.5}:m==='gone'?{opacity:0}:m==='move'?{translate:[20,0]}:m==='turn'?{rotate:10}:{}},h('webview',{'aria-label':'Doc','data-testid':'wv',src:'https://example.com',style:{width:100,height:100}})))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let first = page.layout(140, 120, 1.0).unwrap();
    let wv = first
        .nodes
        .iter()
        .find(|n| n.test_id == "wv")
        .unwrap()
        .webview
        .clone()
        .unwrap();
    let key = crate::scene::webview::make_key(wv.scope, &wv.web_id);
    crate::scene::webview::set_ready(wv.scope, &wv.web_id, true);
    let mut green = crate::pixmap::Pixmap::new(50, 50);
    for pixel in green.data_as_u8_slice_mut().as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&[0, 255, 0, 255]);
    }
    assert!(page.bind_web_picture(&key, crate::scene::image::Bitmap::from_pixels(green)));
    let pixel = |frame: &crate::Frame, x: usize, y: usize| -> [u8; 4] {
        let offset = (y * usize::from(frame.pixels.width()) + x) * 4;
        frame.pixels.data_as_u8_slice()[offset..offset + 4]
            .try_into()
            .unwrap()
    };
    let webview = |display: &crate::DisplayList| {
        display
            .nodes
            .iter()
            .find(|n| n.test_id == "wv")
            .unwrap()
            .clone()
    };

    // Live: the hole shows the native view, wherever a translation moves it.
    let live = page.layout(140, 120, 1.0).unwrap();
    assert_eq!(
        pixel(&live.clone().rasterize().unwrap(), 50, 50),
        [0, 0, 0, 0]
    );
    page.eval("globalThis.motion='move'").unwrap();
    let moved = page.layout(140, 120, 1.0).unwrap();
    let node = webview(&moved);
    assert!(
        !node.webview.as_ref().unwrap().degraded,
        "a translation keeps the view live"
    );
    assert_eq!(
        crate::scene::webview::mount_of(&node).unwrap().bounds[0],
        20.0
    );
    let shot = moved.rasterize().unwrap();
    assert_eq!(pixel(&shot, 115, 50), [0, 0, 0, 0]);
    assert_eq!(pixel(&shot, 10, 50), [255, 255, 255, 255]);

    // Faded or rotated: the native view cannot follow, so the picture draws in its place.
    for motion in ["fade", "turn"] {
        page.eval(&format!("globalThis.motion='{motion}'")).unwrap();
        let display = page.layout(140, 120, 1.0).unwrap();
        assert!(
            webview(&display).webview.as_ref().unwrap().degraded,
            "{motion}"
        );
        let [r, g, b, a] = pixel(&display.rasterize().unwrap(), 50, 50);
        assert!(
            g > 120 && r < 140 && b < 140 && a == 255,
            "{motion}: {:?}",
            [r, g, b, a]
        );
    }

    // Transparent: the native view hides and nothing draws in its place.
    page.eval("globalThis.motion='gone'").unwrap();
    let display = page.layout(140, 120, 1.0).unwrap();
    let mount = crate::scene::webview::mount_of(&webview(&display)).unwrap();
    assert!(mount.degraded && mount.accessibility_hidden);
    assert_eq!(
        pixel(&display.rasterize().unwrap(), 50, 50),
        [255, 255, 255, 255]
    );

    // A capture of a live view draws the picture instead of a hole.
    page.eval("globalThis.motion='none'").unwrap();
    let mut capture = page.layout(140, 120, 1.0).unwrap();
    capture.web_pictures = true;
    assert_eq!(
        pixel(&capture.rasterize().unwrap(), 50, 50),
        [0, 255, 0, 255]
    );
    // The document left the screen: a box in motion does not show it once more.
    page.eval("globalThis.motion='fade'").unwrap();
    crate::scene::webview::set_ready(wv.scope, &wv.web_id, false);
    page.forget_web_picture(&key);
    let empty = page.layout(140, 120, 1.0).unwrap();
    let [r, g, b, _] = pixel(&empty.rasterize().unwrap(), 50, 50);
    assert!(r > 200 && g > 200 && b > 200, "{:?}", [r, g, b]);
    page.eval("globalThis.motion='none'").unwrap();
    // Not drawn yet (or cleared): the capture shows the box, not an older picture.
    crate::scene::webview::set_ready(wv.scope, &wv.web_id, false);
    let mut capture = page.layout(140, 120, 1.0).unwrap();
    capture.web_pictures = true;
    assert_ne!(
        pixel(&capture.rasterize().unwrap(), 50, 50),
        [0, 255, 0, 255]
    );

    // A page drawn from pictures redraws the box when a new picture comes under the same key.
    crate::scene::webview::set_ready(wv.scope, &wv.web_id, true);
    let mut before = page.layout(140, 120, 1.0).unwrap();
    before.web_pictures = true;
    let mut red = crate::pixmap::Pixmap::new(50, 50);
    for pixel in red.data_as_u8_slice_mut().as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&[255, 0, 0, 255]);
    }
    assert!(page.bind_web_picture(&key, crate::scene::image::Bitmap::from_pixels(red)));
    let mut after = page.layout(140, 120, 1.0).unwrap();
    after.web_pictures = true;
    assert_ne!(
        after.damage_since(&before, false),
        Some(Vec::new()),
        "a new picture left the frame unchanged"
    );
    assert_eq!(pixel(&after.rasterize().unwrap(), 50, 50), [255, 0, 0, 255]);

    // The paints do not say that the document came on screen: its hole is cut all the same.
    crate::scene::webview::set_ready(wv.scope, &wv.web_id, false);
    let mut kept = crate::renderer::cpu::Scratch::default();
    let waiting = page.layout(140, 120, 1.0).unwrap();
    let frame = waiting.rasterize_with(&mut kept).unwrap();
    assert_ne!(pixel(&frame, 50, 50), [0, 0, 0, 0]);
    kept.recycle(frame.pixels);
    crate::scene::webview::set_ready(wv.scope, &wv.web_id, true);
    let live = page.layout(140, 120, 1.0).unwrap();
    let frame = live.rasterize_with(&mut kept).unwrap();
    assert_eq!(pixel(&frame, 50, 50), [0, 0, 0, 0]);
}

#[test]
fn a_web_view_is_masked_where_a_later_ready_web_view_shows_through() {
    use crate::scene::webview::{WebViewMount, make_key, occlude, set_ready};
    let mount = |web_id: &str, bounds: [f32; 4], degraded: bool| WebViewMount {
        scope: 9_100,
        web_id: web_id.into(),
        src: String::new(),
        in_top_layer: false,
        degraded,
        accessibility_hidden: false,
        handles_drags: false,
        heard: false,
        dark: false,
        bounds,
        size: [bounds[2], bounds[3]],
        visible_bounds: bounds,
        clips: Vec::new(),
        radius: 12.0,
        radii: None,
        occluders: Vec::new(),
    };
    let mut mounts = vec![
        mount("page", [0.0, 0.0, 300.0, 300.0], false),
        mount("sheet", [0.0, 100.0, 300.0, 300.0], false),
        mount("loading", [0.0, 0.0, 50.0, 50.0], false),
        mount("faded", [0.0, 0.0, 50.0, 50.0], true),
    ];
    for id in ["page", "sheet", "faded"] {
        set_ready(9_100, id, true);
    }
    assert!(!crate::scene::webview::is_ready_key(&make_key(
        9_100, "loading"
    )));
    occlude(&mut mounts);
    // Only the sheet's hole shows a native view over the page's; a loading or faded view
    // punches none.
    assert_eq!(mounts[0].occluders.len(), 1);
    assert_eq!(mounts[0].occluders[0].bounds, [0.0, 100.0, 300.0, 300.0]);
    assert_eq!(mounts[0].occluders[0].radius, 12.0);
    assert!(mounts[1].occluders.is_empty());
    crate::scene::webview::forget_scope(9_100);
}

#[cfg(not(target_os = "android"))]
#[test]
fn a_web_view_box_that_hands_its_view_to_a_dialog_shows_its_picture() {
    use crate::scene::paint::Paint;
    let module = source(
        "globalThis.full=false;\
         function render(){const web=useWebView();return h('page',{},h('webview',{webView:web,'aria-label':'Article','data-testid':'inline',src:'https://example.com',style:{width:120,height:80}}),h('dialog',{open:globalThis.full,'aria-label':'Full','data-testid':'full',style:{width:200,height:200}},h('webview',{webView:web,'aria-label':'Article','data-testid':'wv-full',style:{width:'100%',height:'100%'}})))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let pictures = |display: &crate::DisplayList| -> Vec<[f32; 4]> {
        display
            .commands
            .iter()
            .filter_map(|paint| match paint {
                Paint::Image { src, bounds, .. } if crate::scene::webview::is_picture_src(src) => {
                    Some(*bounds)
                }
                _ => None,
            })
            .collect()
    };
    let inline = page.layout(300, 300, 1.0).unwrap();
    assert!(pictures(&inline).is_empty(), "the live view shows inline");
    page.eval("globalThis.full=true").unwrap();
    let full = page.layout(300, 300, 1.0).unwrap();
    let node = |id: &str| full.nodes.iter().find(|n| n.test_id == id).unwrap();
    assert!(node("wv-full").webview.as_ref().unwrap().active);
    assert!(!node("inline").webview.as_ref().unwrap().active);
    assert_eq!(
        pictures(&full),
        vec![node("inline").bounds],
        "the inline box keeps the picture while the dialog holds the view"
    );
}

#[test]
fn a_web_view_takes_the_page_appearance_live() {
    let module = source(
        "function render(){const web=useWebView();return h('page',{},h('webview',{webView:web,'aria-label':'Article',src:'https://example.com',style:{width:120,height:80}}))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let dark = |page: &mut ViewSession| {
        let display = page.layout(300, 300, 1.0).unwrap();
        let node = display.nodes.iter().find(|n| n.webview.is_some()).unwrap();
        crate::scene::webview::mount_of(node).unwrap().dark
    };
    assert!(!dark(&mut page));
    let mut environment = page.environment.clone();
    environment["appearance"] = serde_json::json!("dark");
    page.set_environment(environment).unwrap();
    assert!(
        dark(&mut page),
        "the mount carries the page's new appearance"
    );
}

#[test]
fn a_scaled_web_view_mounts_at_its_own_size() {
    let module = source(
        "globalThis.s=1;\
         function render(){return h('page',{},h('view',{style:{scale:globalThis.s}},h('webview',{'aria-label':'Doc','data-testid':'wv',src:'https://example.com',style:{width:160,height:100}})))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let mount = |page: &mut ViewSession| {
        let display = page.layout(300, 300, 1.0).unwrap();
        let node = display
            .nodes
            .iter()
            .find(|n| n.test_id == "wv")
            .unwrap()
            .clone();
        crate::scene::webview::mount_of(&node).unwrap()
    };
    assert_eq!(mount(&mut page).size, [160.0, 100.0]);
    // A sheet scaling in: the box on screen shrinks, the page the web view lays out does not.
    page.eval("globalThis.s=0.5").unwrap();
    let scaled = mount(&mut page);
    assert!(scaled.degraded);
    assert_eq!([scaled.bounds[2], scaled.bounds[3]], [80.0, 50.0]);
    assert_eq!(scaled.size, [160.0, 100.0]);
}

/// A `<webview>` under a 100 x 100 box with `cover` style.
fn covered_webview(cover: &str) -> String {
    format!(
        "function render(){{return h('page',{{}},h('webview',{{'aria-label':'Embed','data-testid':'wv',src:'https://example.com',style:{{width:200,height:200}}}}),h('view',{{style:{{position:'absolute',top:0,left:0,width:100,height:100,backgroundColor:'#ff000080',{cover}}}}}))}}"
    )
}

#[test]
fn a_pointer_events_none_box_passes_the_gesture_to_the_webview_beneath() {
    let frame = |cover: &str| {
        let mut page = ViewSession::new(&source(&covered_webview(cover))).unwrap();
        let display = page.layout(300, 300, 1.0).unwrap();
        PresentedFrame::new(CommitTicket::new(1), 1.0, display.nodes)
    };
    assert!(
        frame("").webview_at([50.0, 50.0], 48.0).is_none(),
        "a painted box over the web view claims the gesture"
    );
    let through = frame("pointerEvents:'none'");
    let hit = through.webview_at([50.0, 50.0], 48.0);
    assert_eq!(hit.map(|(_, n)| n.test_id.as_str()), Some("wv"));
}
