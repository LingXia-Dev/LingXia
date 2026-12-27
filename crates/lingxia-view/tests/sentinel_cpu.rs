//! A GPU driver the crash sentinel blocks leaves the page on the CPU renderer, and the window
//! is never bound to the blocked backend, so the CPU path can draw into it.
//! Its own test binary: the sentinel is installed once per process.
#![cfg(all(feature = "gpu", target_os = "macos"))]

use lingxia_view::renderer::gpu::{
    DRIVER_BLOCKED, MetalLayer, SurfaceSource, adapter_record, wgpu,
};
use lingxia_view::renderer::sentinel::{self, Fallback, SentinelStore};
use lingxia_view::renderer::surfaces;
use std::ffi::{CStr, c_char, c_void};
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};

// One `#[link]` per framework: clippy reads the repeated `kind` as a duplicate.
#[allow(clippy::duplicated_attributes)]
#[link(name = "QuartzCore", kind = "framework")]
#[link(name = "Metal", kind = "framework")]
#[link(name = "objc")]
unsafe extern "C" {
    fn objc_msgSend();
    fn sel_registerName(name: *const c_char) -> *const c_void;
    fn objc_getClass(name: *const c_char) -> *const c_void;
    fn MTLCreateSystemDefaultDevice() -> *mut c_void;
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

/// The record a previous process left after the driver crashed it twice.
struct Record(Mutex<Option<String>>);

impl SentinelStore for Record {
    fn read(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }
    fn write(&self, record: &str) -> Result<(), String> {
        *self.0.lock().unwrap() = Some(record.into());
        Ok(())
    }
    fn clear(&self) {
        *self.0.lock().unwrap() = None;
    }
}

#[test]
fn a_blocked_driver_sends_the_page_to_the_cpu_without_touching_its_window() {
    if unsafe { MTLCreateSystemDefaultDevice() }.is_null() {
        return;
    }
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let blocked: String = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()))
        .iter()
        .map(|adapter| format!("blocked {}\n", adapter_record(&adapter.get_info())))
        .collect();
    sentinel::install(Box::new(Record(Mutex::new(Some(blocked)))));

    let layer = send0(unsafe { objc_getClass(c"CAMetalLayer".as_ptr()) }, c"new");
    let source = SurfaceSource::Layer(Arc::new(Layer(NonNull::new(layer).unwrap())));
    let error = surfaces::attach(source, 390, 844, 0).expect_err("no GPU presenter");
    assert!(error.starts_with(DRIVER_BLOCKED), "{error}");
    assert_eq!(
        surfaces::route(0, surfaces::Target::Unavailable),
        surfaces::Route::Cpu
    );
    assert_eq!(sentinel::fallback(), Some(Fallback::Driver));
    let webgpu = lingxia_view::webgpu::adapter::published().err();
    assert!(
        webgpu.is_some_and(|why| why.contains("known to crash")),
        "requestAdapter() resolves at once, with the reason"
    );
    assert!(
        send0(layer, c"device").is_null(),
        "the window was never bound to the blocked backend"
    );
}
