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
            let readback = surfaces::readback(id).unwrap().expect("a shown frame");
            let capture = surfaces::capture(id).unwrap().expect("a capture");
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
