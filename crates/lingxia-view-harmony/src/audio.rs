//! Web Audio output: an `OH_AudioRenderer` in fast-latency mode with game usage. The system may
//! pause it for a call or another app; it restarts when the system says resume.
use lingxia_view::audio::{Render, Stream};
use std::cell::UnsafeCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

const SUCCESS: i32 = 0;
const TYPE_RENDERER: i32 = 1;
const SAMPLE_F32LE: i32 = 4;
const ENCODING_RAW: i32 = 0;
const USAGE_GAME: i32 = 11;
const LATENCY_FAST: i32 = 1;
const HINT_RESUME: i32 = 1;
const HINT_STOP: i32 = 3;
const RATE: i32 = 48000;

#[repr(C)]
struct Renderer {
    _private: [u8; 0],
}
#[repr(C)]
struct Builder {
    _private: [u8; 0],
}

#[repr(C)]
struct Callbacks {
    write: Option<extern "C" fn(*mut Renderer, *mut c_void, *mut c_void, i32) -> i32>,
    stream_event: Option<extern "C" fn(*mut Renderer, *mut c_void, i32) -> i32>,
    interrupt: Option<extern "C" fn(*mut Renderer, *mut c_void, i32, i32) -> i32>,
    error: Option<extern "C" fn(*mut Renderer, *mut c_void, i32) -> i32>,
}

#[link(name = "ohaudio")]
unsafe extern "C" {
    fn OH_AudioStreamBuilder_Create(builder: *mut *mut Builder, kind: i32) -> i32;
    fn OH_AudioStreamBuilder_Destroy(builder: *mut Builder) -> i32;
    fn OH_AudioStreamBuilder_SetSamplingRate(builder: *mut Builder, rate: i32) -> i32;
    fn OH_AudioStreamBuilder_SetChannelCount(builder: *mut Builder, channels: i32) -> i32;
    fn OH_AudioStreamBuilder_SetSampleFormat(builder: *mut Builder, format: i32) -> i32;
    fn OH_AudioStreamBuilder_SetEncodingType(builder: *mut Builder, encoding: i32) -> i32;
    fn OH_AudioStreamBuilder_SetRendererInfo(builder: *mut Builder, usage: i32) -> i32;
    fn OH_AudioStreamBuilder_SetLatencyMode(builder: *mut Builder, mode: i32) -> i32;
    fn OH_AudioStreamBuilder_SetRendererCallback(
        builder: *mut Builder,
        callbacks: Callbacks,
        user: *mut c_void,
    ) -> i32;
    fn OH_AudioStreamBuilder_GenerateRenderer(
        builder: *mut Builder,
        renderer: *mut *mut Renderer,
    ) -> i32;
    fn OH_AudioRenderer_Start(renderer: *mut Renderer) -> i32;
    fn OH_AudioRenderer_Stop(renderer: *mut Renderer) -> i32;
    fn OH_AudioRenderer_Release(renderer: *mut Renderer) -> i32;
    fn OH_AudioRenderer_GetSamplingRate(renderer: *mut Renderer, rate: *mut i32) -> i32;
    fn OH_AudioRenderer_GetFrameSizeInCallback(renderer: *mut Renderer, frames: *mut i32) -> i32;
}

struct Callback {
    /// Touched only on the renderer's callback thread.
    render: UnsafeCell<Render>,
    failed: AtomicBool,
    /// Started by the engine; the system's resume hint restarts only a started stream.
    started: AtomicBool,
}

extern "C" fn write(_: *mut Renderer, user: *mut c_void, buffer: *mut c_void, bytes: i32) -> i32 {
    // SAFETY: `user` is the boxed `Callback` the renderer outlives; `buffer` holds `bytes` of
    // interleaved stereo f32.
    let callback = unsafe { &*user.cast::<Callback>() };
    let out =
        unsafe { std::slice::from_raw_parts_mut(buffer.cast::<f32>(), bytes.max(0) as usize / 4) };
    unsafe { (*callback.render.get())(out) };
    0
}

extern "C" fn stream_event(_: *mut Renderer, _: *mut c_void, _: i32) -> i32 {
    0
}

extern "C" fn interrupt(renderer: *mut Renderer, user: *mut c_void, _force: i32, hint: i32) -> i32 {
    let callback = unsafe { &*user.cast::<Callback>() };
    match hint {
        HINT_RESUME if callback.started.load(Ordering::Acquire) => {
            unsafe { OH_AudioRenderer_Start(renderer) };
        }
        // Stopped for good: the engine reopens it when a context plays again.
        HINT_STOP => callback.failed.store(true, Ordering::Release),
        _ => {}
    }
    0
}

extern "C" fn error(_: *mut Renderer, user: *mut c_void, _: i32) -> i32 {
    unsafe { &*user.cast::<Callback>() }
        .failed
        .store(true, Ordering::Release);
    0
}

struct OhRenderer {
    renderer: *mut Renderer,
    callback: *mut Callback,
    rate: f64,
    latency: f64,
}

// SAFETY: the renderer is driven from one thread at a time, under the engine's output lock.
unsafe impl Send for OhRenderer {}

fn check(result: i32, what: &str) -> Result<(), String> {
    if result == SUCCESS {
        Ok(())
    } else {
        Err(format!("{what} failed: {result}"))
    }
}

pub(crate) fn open(render: Render) -> Result<Box<dyn Stream>, String> {
    let callback = Box::into_raw(Box::new(Callback {
        render: UnsafeCell::new(render),
        failed: AtomicBool::new(false),
        started: AtomicBool::new(false),
    }));
    let built = unsafe { build(callback) };
    match built {
        Ok(renderer) => {
            let (mut rate, mut frames) = (RATE, 0);
            unsafe {
                OH_AudioRenderer_GetSamplingRate(renderer, &mut rate);
                OH_AudioRenderer_GetFrameSizeInCallback(renderer, &mut frames);
            }
            let rate = f64::from(rate.max(1));
            // Two callbacks of buffering ahead of the speaker.
            let latency = f64::from(frames.max(0)) * 2.0 / rate;
            Ok(Box::new(OhRenderer {
                renderer,
                callback,
                rate,
                latency,
            }))
        }
        Err(error) => {
            drop(unsafe { Box::from_raw(callback) });
            Err(error)
        }
    }
}

unsafe fn build(callback: *mut Callback) -> Result<*mut Renderer, String> {
    let mut builder = std::ptr::null_mut();
    check(
        unsafe { OH_AudioStreamBuilder_Create(&mut builder, TYPE_RENDERER) },
        "OH_AudioStreamBuilder_Create",
    )?;
    let configured = (|| unsafe {
        check(
            OH_AudioStreamBuilder_SetSamplingRate(builder, RATE),
            "SetSamplingRate",
        )?;
        check(
            OH_AudioStreamBuilder_SetChannelCount(builder, 2),
            "SetChannelCount",
        )?;
        check(
            OH_AudioStreamBuilder_SetSampleFormat(builder, SAMPLE_F32LE),
            "SetSampleFormat",
        )?;
        check(
            OH_AudioStreamBuilder_SetEncodingType(builder, ENCODING_RAW),
            "SetEncodingType",
        )?;
        check(
            OH_AudioStreamBuilder_SetRendererInfo(builder, USAGE_GAME),
            "SetRendererInfo",
        )?;
        // Fast mode is a request: a device without it plays at normal latency.
        let _ = OH_AudioStreamBuilder_SetLatencyMode(builder, LATENCY_FAST);
        let callbacks = Callbacks {
            write: Some(write),
            stream_event: Some(stream_event),
            interrupt: Some(interrupt),
            error: Some(error),
        };
        check(
            OH_AudioStreamBuilder_SetRendererCallback(builder, callbacks, callback.cast()),
            "SetRendererCallback",
        )?;
        let mut renderer = std::ptr::null_mut();
        check(
            OH_AudioStreamBuilder_GenerateRenderer(builder, &mut renderer),
            "GenerateRenderer",
        )?;
        Ok(renderer)
    })();
    unsafe { OH_AudioStreamBuilder_Destroy(builder) };
    configured
}

impl Stream for OhRenderer {
    fn rate(&self) -> f64 {
        self.rate
    }
    fn latency(&self) -> f64 {
        self.latency
    }
    fn start(&mut self) -> Result<(), String> {
        unsafe { &*self.callback }
            .started
            .store(true, Ordering::Release);
        check(
            unsafe { OH_AudioRenderer_Start(self.renderer) },
            "OH_AudioRenderer_Start",
        )
    }
    fn stop(&mut self) {
        unsafe { &*self.callback }
            .started
            .store(false, Ordering::Release);
        unsafe { OH_AudioRenderer_Stop(self.renderer) };
    }
    fn failed(&self) -> bool {
        unsafe { &*self.callback }.failed.load(Ordering::Acquire)
    }
}

impl Drop for OhRenderer {
    fn drop(&mut self) {
        unsafe {
            OH_AudioRenderer_Stop(self.renderer);
            OH_AudioRenderer_Release(self.renderer);
            drop(Box::from_raw(self.callback));
        }
    }
}
