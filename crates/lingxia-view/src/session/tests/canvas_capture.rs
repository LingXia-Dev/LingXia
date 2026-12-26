//! A WebGPU canvas's frame reaches the frame the surface presents, and a page capture shows it.
use crate::ViewSession;
use crate::renderer::gpu::{MetalLayer, SurfaceSource};
use crate::renderer::{render_thread, surfaces};
use crate::scene::paint::Paint;
use crate::session::lifecycle::SurfaceTicket;
use std::ffi::{CStr, c_char, c_void};
use std::ptr::NonNull;
use std::sync::Arc;
use std::time::Duration;

#[allow(clippy::duplicated_attributes)]
#[link(name = "QuartzCore", kind = "framework")]
#[link(name = "objc")]
unsafe extern "C" {
    fn objc_msgSend();
    fn sel_registerName(name: *const c_char) -> *const c_void;
    fn objc_getClass(name: *const c_char) -> *mut c_void;
}

struct Layer(NonNull<c_void>);
unsafe impl Send for Layer {}
unsafe impl Sync for Layer {}
// SAFETY: the layer is held retained by this value.
unsafe impl MetalLayer for Layer {
    fn layer(&self) -> NonNull<c_void> {
        self.0
    }
}

fn send0(object: *const c_void, name: &CStr) -> *mut c_void {
    unsafe {
        let send: unsafe extern "C" fn(*const c_void, *const c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        send(object, sel_registerName(name.as_ptr()))
    }
}

fn show(id: u64, revision: u64, display: &crate::DisplayList) -> bool {
    let drawn = render_thread::draw(render_thread::SURFACES, id, revision, display.clone());
    let (tx, rx) = std::sync::mpsc::channel();
    render_thread::present(id, revision, drawn, true, move |shown, _| {
        let _ = tx.send(shown);
    });
    rx.recv().unwrap().unwrap()
}

/// Runs `read` on the render thread, as every host does. Another page's first video frame redraws
/// this page there, and until that ends its target holds no finished frame to read.
fn on_render_thread<T: Send + 'static>(read: impl FnOnce() -> T + Send + 'static) -> T {
    render_thread::run_now(read).unwrap()
}

fn readback(id: u64) -> (u32, u32, Vec<u8>) {
    let frame = on_render_thread(move || surfaces::readback(id));
    frame.unwrap().expect("a shown frame")
}

fn capture(id: u64) -> (u32, u32, Vec<u8>) {
    let frame = on_render_thread(move || surfaces::capture(id));
    frame.unwrap().expect("a capture")
}

/// The frame on screen and its capture, with no redraw between the two.
fn readback_and_capture(id: u64) -> [(u32, u32, Vec<u8>); 2] {
    on_render_thread(move || [readback(id), capture(id)])
}

fn refresh_held(id: u64) {
    on_render_thread(move || surfaces::refresh_held(id)).unwrap();
}

/// A page whose 100 pt canvas clears to green each animation frame, on a white page.
const GREEN: &str = "function render(){return h('view',{style:{flexGrow:1,backgroundColor:'#ffffff'}},h('canvas',{context:'webgpu','aria-label':'Green',style:{width:100,height:100},onContext:async e=>{\
const gpu=__lingxiaWebGPUTest.gpu;const d=await (await gpu.requestAdapter()).requestDevice();\
const c=e.canvas.getContext('webgpu');c.configure({device:d,format:gpu.getPreferredCanvasFormat(),alphaMode:'opaque'});\
const draw=()=>{const en=d.createCommandEncoder();en.beginRenderPass({colorAttachments:[{view:c.getCurrentTexture().createView(),loadOp:'clear',storeOp:'store',clearValue:{r:0,g:1,b:0,a:1}}]}).end();d.queue.submit([en.finish()]);requestAnimationFrame(draw)};\
requestAnimationFrame(draw)}}))}";

#[test]
fn a_canvas_frame_shows_in_the_presented_frame_and_in_a_capture() {
    if crate::webgpu::adapter::publish_for_tests().is_none() {
        return;
    }
    let mut page = ViewSession::new(&super::source(GREEN)).unwrap();
    page.set_animation_surface(Some(SurfaceTicket::new(1)), Duration::ZERO)
        .unwrap();
    page.eval("__lingxiaGpuCanvasVisible(true)").unwrap();
    let layer = send0(unsafe { objc_getClass(c"CAMetalLayer".as_ptr()) }, c"new");
    let source = SurfaceSource::Layer(Arc::new(Layer(NonNull::new(layer).unwrap())));
    let id = surfaces::attach(source, 400, 400, 0).unwrap();
    let mut seen = None;
    for n in 0..600u64 {
        let display = page
            .prepare_view_animated(200, 200, 2.0, true, None, Duration::from_millis(16 * n), Ok)
            .unwrap();
        page.report_frame_events().unwrap();
        while page.take_yield() {
            page.run_yields().unwrap();
        }
        page.eval("__lingxiaWebGPUTest.raw.poll()").unwrap();
        if display
            .commands
            .iter()
            .any(|paint| matches!(paint, Paint::Video { .. }))
            && show(id, n + 1, &display)
        {
            // Read back and captured, as `lxdev page screenshot` captures: the canvas's centre.
            let [readback, capture] = readback_and_capture(id);
            let at = |(width, _, pixels): &(u32, u32, Vec<u8>)| {
                let i = ((100 * width + 100) * 4) as usize;
                [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
            };
            seen = Some((at(&readback), at(&capture)));
            if seen == Some(([0, 255, 0, 255], [0, 255, 0, 255])) {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    surfaces::suspend(id);
    surfaces::detach(id);
    send0(layer, c"release");
    assert_eq!(
        seen,
        Some(([0, 255, 0, 255], [0, 255, 0, 255])),
        "the canvas's green in the presented frame and in its capture"
    );
}

/// A page shown on a Metal layer, frame by frame.
struct Shown {
    page: ViewSession,
    id: u64,
    layer: *mut c_void,
}

impl Shown {
    fn open(source: &str) -> Option<Self> {
        crate::webgpu::adapter::publish_for_tests()?;
        let mut page = ViewSession::new(&super::source(source)).unwrap();
        page.set_animation_surface(Some(SurfaceTicket::new(1)), Duration::ZERO)
            .unwrap();
        page.eval("__lingxiaGpuCanvasVisible(true)").unwrap();
        let layer = send0(unsafe { objc_getClass(c"CAMetalLayer".as_ptr()) }, c"new");
        let source = SurfaceSource::Layer(Arc::new(Layer(NonNull::new(layer).unwrap())));
        let id = surfaces::attach(source, 400, 400, 0).unwrap();
        Some(Self { page, id, layer })
    }

    /// Frame `n` at 200×200 pt and scale 2, its animation frames and canvas work run.
    fn frame(&mut self, n: u64) -> crate::DisplayList {
        let display = self
            .page
            .prepare_view_animated(200, 200, 2.0, true, None, Duration::from_millis(16 * n), Ok)
            .unwrap();
        self.page.report_frame_events().unwrap();
        while self.page.take_yield() {
            self.page.run_yields().unwrap();
        }
        self.page.eval("__lingxiaWebGPUTest.raw.poll()").unwrap();
        std::thread::sleep(Duration::from_millis(4));
        display
    }

    fn draw(&self, revision: u64, display: &crate::DisplayList) -> Arc<render_thread::Drawn> {
        render_thread::draw(render_thread::SURFACES, self.id, revision, display.clone())
    }

    /// Presents a drawn `revision`: whether it reached the surface and drew as video quads.
    fn present(&self, revision: u64, drawn: Arc<render_thread::Drawn>) -> (bool, bool) {
        let (tx, rx) = std::sync::mpsc::channel();
        render_thread::present(self.id, revision, drawn, true, move |shown, stats| {
            let quads = stats
                .presenter
                .and_then(|presenter| presenter.get("videoQuads")?.as_bool())
                .unwrap_or(false);
            let _ = tx.send((shown, quads));
        });
        let (shown, quads) = rx.recv().unwrap();
        (shown.unwrap(), quads)
    }

    /// Shows frames until one draws as quads (or, with `quads` false, until the canvas shows):
    /// the first frames draw whole while the canvas starts and the quad pipelines build.
    fn settle(&mut self, quads: bool) -> u64 {
        for revision in 1..600 {
            let display = self.frame(revision);
            if !display
                .commands
                .iter()
                .any(|paint| matches!(paint, Paint::Video { .. }))
            {
                continue;
            }
            let (shown, drew_quads) = self.present(revision, self.draw(revision, &display));
            if shown && (drew_quads || !quads && self.pixel(40, 30)[0] > 60) {
                return revision;
            }
        }
        panic!("the canvas never showed");
    }

    /// The red, green and blue at each (x, y) pt of `points` in the frame on screen: one frame
    /// for all of them, since a redraw between two reads can bring the canvas's next one.
    fn pixels<const N: usize>(&self, points: [(u32, u32); N]) -> [[u8; 3]; N] {
        let (width, _, pixels) = readback(self.id);
        points.map(|(x, y)| {
            let i = ((2 * y * width + 2 * x) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        })
    }

    fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        self.pixels([(x, y)])[0]
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        surfaces::suspend(self.id);
        surfaces::detach(self.id);
        send0(self.layer, c"release");
    }
}

/// A 100 pt canvas that clears to the next shade of red each animation frame, with `over`
/// (children of the page) drawn after it.
fn shades(over: &str) -> String {
    format!(
        "function render(){{return h('view',{{style:{{flexGrow:1,backgroundColor:'#ffffff'}}}},h('canvas',{{context:'webgpu','aria-label':'Shades',style:{{width:100,height:100}},onContext:async e=>{{\
const gpu=__lingxiaWebGPUTest.gpu;const d=await (await gpu.requestAdapter()).requestDevice();\
const c=e.canvas.getContext('webgpu');c.configure({{device:d,format:gpu.getPreferredCanvasFormat(),alphaMode:'opaque'}});\
let n=0;const draw=()=>{{n=(n+1)%8;const en=d.createCommandEncoder();en.beginRenderPass({{colorAttachments:[{{view:c.getCurrentTexture().createView(),loadOp:'clear',storeOp:'store',clearValue:{{r:0.3+n*0.1,g:0,b:0,a:1}}}}]}}).end();d.queue.submit([en.finish()]);requestAnimationFrame(draw)}};\
requestAnimationFrame(draw)}}}}){over})}}"
    )
}

/// Over the canvas: an opaque blue badge at (10, 10), a blurred green one at (10, 60) and a
/// white square at half alpha at (50, 50).
const OVER: &str = ",h('view',{style:{position:'absolute',left:10,top:10,width:20,height:20,backgroundColor:'#0000ff'}}),\
h('view',{style:{position:'absolute',left:10,top:60,width:20,height:20,backgroundColor:'#00ff00',filter:'blur(1px)'}}),\
h('view',{style:{position:'absolute',left:50,top:50,width:30,height:30,backgroundColor:'rgba(255,255,255,0.5)'}})";

/// The half-alpha white square over a canvas shade of `red`.
fn veiled(red: u8) -> [u8; 3] {
    [((u32::from(red) + 255) / 2) as u8, 128, 128]
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3)
}

#[test]
fn page_frames_that_change_only_the_canvas_draw_it_as_quads_under_the_paints_above_it() {
    let Some(mut shown) = Shown::open(&shades(OVER)) else {
        return;
    };
    let mut revision = shown.settle(true);
    // Each frame on screen holds a newer shade, the paints above it composed over it.
    let mut seen = std::collections::HashSet::new();
    for _ in 0..8 {
        revision += 1;
        let display = shown.frame(revision);
        let drawn = shown.draw(revision, &display);
        assert_eq!(shown.present(revision, drawn), (true, true));
        let [canvas, opaque, blurred, veil] =
            shown.pixels([(40, 30), (20, 20), (20, 70), (65, 65)]);
        let [red, green, blue] = canvas;
        assert!(red > 60 && green == 0 && blue == 0, "{red},{green},{blue}");
        seen.insert(red);
        assert_eq!(opaque, [0, 0, 255], "the opaque badge");
        assert!(near(blurred, [0, 255, 0]), "the blurred badge");
        assert!(near(veil, veiled(red)), "{veil:?} over {red}");
    }
    assert!(seen.len() > 1, "the canvas's frames reach the screen");
    // A frame drawn while the one before waits to present leaves that one's target alone.
    let (first, second) = (revision + 1, revision + 2);
    let display = shown.frame(first);
    let drawn_first = shown.draw(first, &display);
    let display = shown.frame(second);
    let drawn_second = shown.draw(second, &display);
    let (tx, rx) = std::sync::mpsc::channel();
    render_thread::run(move || {
        let _ = tx.send(());
    });
    rx.recv().unwrap();
    assert_eq!(shown.present(first, drawn_first), (true, true));
    assert_eq!(shown.present(second, drawn_second), (true, true));
    let [canvas, opaque, veil] = shown.pixels([(40, 30), (20, 20), (65, 65)]);
    assert_eq!(opaque, [0, 0, 255]);
    assert!(near(veil, veiled(canvas[0])));
}

/// The shades canvas under a static blue badge at (10, 10) and, at (10, 70), a blue label whose
/// count the canvas's animation frames bump every third frame.
const COUNTED: &str = "function render(){const k=useLocal(0);globalThis.__bump=()=>k.set(k.value+1);\
return h('view',{style:{flexGrow:1,backgroundColor:'#ffffff'}},h('canvas',{context:'webgpu','aria-label':'Shades',style:{width:100,height:100},onContext:async e=>{\
const gpu=__lingxiaWebGPUTest.gpu;const d=await (await gpu.requestAdapter()).requestDevice();\
const c=e.canvas.getContext('webgpu');c.configure({device:d,format:gpu.getPreferredCanvasFormat(),alphaMode:'opaque'});\
let n=0,f=0;const draw=()=>{n=(n+1)%8;if(++f%3===0)globalThis.__bump();const en=d.createCommandEncoder();en.beginRenderPass({colorAttachments:[{view:c.getCurrentTexture().createView(),loadOp:'clear',storeOp:'store',clearValue:{r:0.3+n*0.1,g:0,b:0,a:1}}]}).end();d.queue.submit([en.finish()]);requestAnimationFrame(draw)};\
requestAnimationFrame(draw)}}),\
h('view',{style:{position:'absolute',left:10,top:10,width:20,height:20,backgroundColor:'#0000ff'}}),\
h('view',{style:{position:'absolute',left:10,top:70,width:70,height:24,backgroundColor:'#0000ff'}},h('text',{style:{color:'#ffffff',fontSize:14}},'Count '+k.value)))}";

/// The red, green, blue and alpha of the device box `[x, y, w, h]` of a `width`-wide frame.
fn region(frame: &(u32, u32, Vec<u8>), [x, y, w, h]: [u32; 4]) -> Vec<u8> {
    let (width, _, pixels) = frame;
    (y..y + h)
        .flat_map(|row| {
            let at = ((row * width + x) * 4) as usize;
            pixels[at..at + (w * 4) as usize].to_vec()
        })
        .collect()
}

#[test]
fn a_label_over_the_canvas_changes_into_the_quads_layers_and_draws_as_drawn_whole() {
    label_over_canvas(COUNTED);
}

/// A game's clock: no frame but the first differs from the one before in its canvas alone.
#[test]
fn a_label_that_changes_with_every_canvas_frame_draws_with_the_quads_too() {
    let every = COUNTED.replace("if(++f%3===0)", "");
    assert_ne!(every, COUNTED);
    label_over_canvas(&every);
}

fn label_over_canvas(source: &str) {
    let Some(mut shown) = Shown::open(source) else {
        return;
    };
    let mut revision = shown.settle(true);
    let label = [20, 140, 140, 48];
    let (mut labels, mut shades) = (
        std::collections::HashSet::new(),
        std::collections::HashSet::new(),
    );
    for frame in 0..12 {
        if frame == 6 {
            // A `<webview>` of another page gets ready, which makes every quad out of date.
            crate::scene::webview::set_ready(u64::MAX, &format!("{:p}", &shown), true);
        }
        revision += 1;
        let mut display = shown.frame(revision);
        // A capture draws such a frame again; it reads any other back from the screen.
        display.device_raster = Some((display.width, display.height, display.scale));
        let drawn = shown.draw(revision, &display);
        assert_eq!(
            shown.present(revision, drawn),
            (true, true),
            "drawn as quads"
        );
        let [red, green, blue] = shown.pixel(40, 30);
        assert!(red > 60 && green == 0 && blue == 0, "{red},{green},{blue}");
        shades.insert(red);
        assert_eq!(shown.pixel(20, 20), [0, 0, 255], "the badge");
        // The label as on screen matches it drawn whole, pixel for pixel.
        let [on_screen, whole] = readback_and_capture(shown.id).map(|frame| region(&frame, label));
        let worst = on_screen
            .iter()
            .zip(&whole)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(worst <= 1, "the label is off by {worst}");
        labels.insert(on_screen);
    }
    assert!(labels.len() >= 3, "the label's count changed on screen");
    assert!(shades.len() > 1, "the canvas's frames reach the screen");
}

#[test]
fn a_backdrop_over_the_canvas_draws_whole_with_each_canvas_frame() {
    let over = ",h('view',{style:{position:'absolute',left:50,top:50,width:30,height:30,backgroundColor:'rgba(255,255,255,0.5)',backdropFilter:'blur(4px)'}})";
    let Some(mut shown) = Shown::open(&shades(over)) else {
        return;
    };
    let mut revision = shown.settle(false);
    let mut seen = std::collections::HashSet::new();
    for _ in 0..8 {
        revision += 1;
        let display = shown.frame(revision);
        let drawn = shown.draw(revision, &display);
        assert_eq!(shown.present(revision, drawn), (true, false));
        let [[red, ..], veil] = shown.pixels([(40, 30), (65, 65)]);
        seen.insert(red);
        // Blurred inside its box, the canvas's one shade stays that shade under the veil.
        assert!(near(veil, veiled(red)), "{veil:?} over {red}");
    }
    assert!(seen.len() > 1, "the canvas's frames reach the screen");
}

/// A canvas a page fills with the red `__paint` is called with, and nothing else draws; `over`
/// as in [`shades`].
fn painted(over: &str) -> String {
    format!(
        "function render(){{return h('view',{{style:{{flexGrow:1,backgroundColor:'#ffffff'}}}},h('canvas',{{context:'webgpu','aria-label':'Painted',style:{{width:100,height:100}},onContext:async e=>{{\
const gpu=__lingxiaWebGPUTest.gpu;const d=await (await gpu.requestAdapter()).requestDevice();\
const c=e.canvas.getContext('webgpu');c.configure({{device:d,format:gpu.getPreferredCanvasFormat(),alphaMode:'opaque'}});\
globalThis.__paint=red=>{{const en=d.createCommandEncoder();en.beginRenderPass({{colorAttachments:[{{view:c.getCurrentTexture().createView(),loadOp:'clear',storeOp:'store',clearValue:{{r:red/255,g:0,b:0,a:1}}}}]}}).end();d.queue.submit([en.finish()])}};\
__paint(80)}}}}){over})}}"
    )
}

impl Shown {
    /// Paints a [`painted`] canvas and leaves the page's device alone, as a page at rest does;
    /// long enough for the GPU to have done it.
    fn paint(&self, red: u8) {
        self.page.eval(&format!("__paint({red})")).unwrap();
        std::thread::sleep(Duration::from_millis(100));
    }

    fn captured(&self, x: u32, y: u32) -> [u8; 3] {
        let (width, _, pixels) = capture(self.id);
        let i = ((2 * y * width + 2 * x) * 4) as usize;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    }
}

/// Waits for the render thread to finish what is queued.
fn drain() {
    let (tx, rx) = std::sync::mpsc::channel();
    render_thread::run(move || {
        let _ = tx.send(());
    });
    rx.recv().unwrap();
}

#[test]
fn a_canvas_painted_once_shows_at_the_next_refresh_of_a_page_at_rest() {
    let Some(mut shown) = Shown::open(&painted("")) else {
        return;
    };
    shown.settle(false);
    for red in [120, 160, 200] {
        shown.paint(red);
        render_thread::rebind(shown.id);
        drain();
        assert_eq!(shown.pixel(40, 30), [red, 0, 0]);
    }
}

/// A covered window's page completes its frames without presenting them, and no refresh follows.
#[test]
fn a_capture_of_a_covered_page_shows_what_its_canvas_painted_last() {
    // Drawn as quads, and composited, where each canvas frame draws the page whole.
    let blurred = ",h('view',{style:{position:'absolute',left:50,top:50,width:30,height:30,backdropFilter:'blur(4px)'}})";
    for over in ["", blurred] {
        let Some(mut shown) = Shown::open(&painted(over)) else {
            return;
        };
        let mut revision = shown.settle(false);
        // Covered with its last frame presented.
        shown.paint(110);
        refresh_held(shown.id);
        assert_eq!(shown.pixel(40, 30), [110, 0, 0]);
        for red in [120, 160, 200, 240] {
            revision += 1;
            let display = shown.frame(revision);
            // Held while its draw still waits for the render thread.
            let (go, wait) = std::sync::mpsc::channel::<()>();
            render_thread::run(move || {
                let _ = wait.recv();
            });
            shown.draw(revision, &display);
            surfaces::mark_held(shown.id, revision);
            go.send(()).unwrap();
            drain();
            shown.paint(red);
            refresh_held(shown.id);
            assert_eq!(shown.pixel(40, 30), [red, 0, 0], "read back");
            assert_eq!(shown.captured(40, 30), [red, 0, 0], "captured");
        }
    }
}
