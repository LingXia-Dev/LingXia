//! Web Audio output: an AAudio low-latency stream. AAudio arrives in Android 8.0 (API 26) and the
//! minimum is 21, so it is opened through `dlopen`; below 26 contexts keep time silently.
use lingxia_view::audio::{Render, Stream};
use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

const RTLD_NOW: c_int = 2;
const PERFORMANCE_MODE_LOW_LATENCY: i32 = 12;
const SHARING_MODE_SHARED: i32 = 1;
const FORMAT_PCM_FLOAT: i32 = 2;
const USAGE_GAME: i32 = 14;
const CALLBACK_RESULT_CONTINUE: i32 = 0;
const STATE_STOPPING: i32 = 9;
const STOP_TIMEOUT_NS: i64 = 50_000_000;
const RATE: i32 = 48000;

unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

type Builder = c_void;
type AStream = c_void;
type DataCallback = extern "C" fn(*mut AStream, *mut c_void, *mut c_void, i32) -> i32;
type ErrorCallback = extern "C" fn(*mut AStream, *mut c_void, i32);

struct Api {
    create_builder: unsafe extern "C" fn(*mut *mut Builder) -> i32,
    set_performance_mode: unsafe extern "C" fn(*mut Builder, i32),
    set_sharing_mode: unsafe extern "C" fn(*mut Builder, i32),
    set_format: unsafe extern "C" fn(*mut Builder, i32),
    set_channel_count: unsafe extern "C" fn(*mut Builder, i32),
    set_sample_rate: unsafe extern "C" fn(*mut Builder, i32),
    /// API 28.
    set_usage: Option<unsafe extern "C" fn(*mut Builder, i32)>,
    set_data_callback: unsafe extern "C" fn(*mut Builder, DataCallback, *mut c_void),
    set_error_callback: unsafe extern "C" fn(*mut Builder, ErrorCallback, *mut c_void),
    open: unsafe extern "C" fn(*mut Builder, *mut *mut AStream) -> i32,
    delete_builder: unsafe extern "C" fn(*mut Builder) -> i32,
    start: unsafe extern "C" fn(*mut AStream) -> i32,
    stop: unsafe extern "C" fn(*mut AStream) -> i32,
    wait_for_state_change: unsafe extern "C" fn(*mut AStream, i32, *mut i32, i64) -> i32,
    close: unsafe extern "C" fn(*mut AStream) -> i32,
    sample_rate: unsafe extern "C" fn(*mut AStream) -> i32,
    burst: unsafe extern "C" fn(*mut AStream) -> i32,
    set_buffer_size: unsafe extern "C" fn(*mut AStream, i32) -> i32,
    to_text: unsafe extern "C" fn(i32) -> *const c_char,
}

// Each symbol takes the type of the `Api` field it fills.
#[allow(clippy::missing_transmute_annotations)]
fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| unsafe {
        let library = dlopen(c"libaaudio.so".as_ptr(), RTLD_NOW);
        if library.is_null() {
            return None;
        }
        let symbol = |name: &CStr| {
            let found = dlsym(library, name.as_ptr());
            (!found.is_null()).then_some(found)
        };
        macro_rules! load {
            ($name:literal) => {
                std::mem::transmute::<*mut c_void, _>(symbol($name)?)
            };
        }
        Some(Api {
            create_builder: load!(c"AAudio_createStreamBuilder"),
            set_performance_mode: load!(c"AAudioStreamBuilder_setPerformanceMode"),
            set_sharing_mode: load!(c"AAudioStreamBuilder_setSharingMode"),
            set_format: load!(c"AAudioStreamBuilder_setFormat"),
            set_channel_count: load!(c"AAudioStreamBuilder_setChannelCount"),
            set_sample_rate: load!(c"AAudioStreamBuilder_setSampleRate"),
            set_usage: symbol(c"AAudioStreamBuilder_setUsage").map(|f| {
                std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut Builder, i32)>(f)
            }),
            set_data_callback: load!(c"AAudioStreamBuilder_setDataCallback"),
            set_error_callback: load!(c"AAudioStreamBuilder_setErrorCallback"),
            open: load!(c"AAudioStreamBuilder_openStream"),
            delete_builder: load!(c"AAudioStreamBuilder_delete"),
            start: load!(c"AAudioStream_requestStart"),
            stop: load!(c"AAudioStream_requestStop"),
            wait_for_state_change: load!(c"AAudioStream_waitForStateChange"),
            close: load!(c"AAudioStream_close"),
            sample_rate: load!(c"AAudioStream_getSampleRate"),
            burst: load!(c"AAudioStream_getFramesPerBurst"),
            set_buffer_size: load!(c"AAudioStream_setBufferSizeInFrames"),
            to_text: load!(c"AAudio_convertResultToText"),
        })
    })
    .as_ref()
}

struct Callback {
    /// Touched only on the stream's callback thread.
    render: std::cell::UnsafeCell<Render>,
    failed: AtomicBool,
}

extern "C" fn data(_: *mut AStream, user: *mut c_void, audio: *mut c_void, frames: i32) -> i32 {
    // SAFETY: `user` is the boxed `Callback` the stream outlives; `audio` holds `frames` stereo
    // float frames.
    let callback = unsafe { &*user.cast::<Callback>() };
    let out =
        unsafe { std::slice::from_raw_parts_mut(audio.cast::<f32>(), frames.max(0) as usize * 2) };
    unsafe { (*callback.render.get())(out) };
    CALLBACK_RESULT_CONTINUE
}

extern "C" fn error(_: *mut AStream, user: *mut c_void, _: i32) {
    // A disconnected device: the engine reopens on the new one. The stream is closed off this thread.
    let callback = unsafe { &*user.cast::<Callback>() };
    callback.failed.store(true, Ordering::Release);
}

struct AAudio {
    api: &'static Api,
    stream: *mut AStream,
    callback: *mut Callback,
    rate: f64,
    latency: f64,
}

// SAFETY: the stream handle is used from one thread at a time, under the engine's output lock.
unsafe impl Send for AAudio {}

fn text(api: &Api, result: i32) -> String {
    let text = unsafe { (api.to_text)(result) };
    if text.is_null() {
        return result.to_string();
    }
    unsafe { CStr::from_ptr(text) }
        .to_string_lossy()
        .into_owned()
}

pub(crate) fn open(render: Render) -> Result<Box<dyn Stream>, String> {
    let Some(api) = api() else {
        return Err(
            "AAudio needs Android 8.0 (API 26); this device plays View audio silently".into(),
        );
    };
    let callback = Box::into_raw(Box::new(Callback {
        render: render.into(),
        failed: AtomicBool::new(false),
    }));
    unsafe {
        let mut builder = std::ptr::null_mut();
        let result = (api.create_builder)(&mut builder);
        if result != 0 {
            drop(Box::from_raw(callback));
            return Err(format!("AAudio builder: {}", text(api, result)));
        }
        (api.set_performance_mode)(builder, PERFORMANCE_MODE_LOW_LATENCY);
        (api.set_sharing_mode)(builder, SHARING_MODE_SHARED);
        (api.set_format)(builder, FORMAT_PCM_FLOAT);
        (api.set_channel_count)(builder, 2);
        (api.set_sample_rate)(builder, RATE);
        if let Some(set_usage) = api.set_usage {
            set_usage(builder, USAGE_GAME);
        }
        (api.set_data_callback)(builder, data, callback.cast());
        (api.set_error_callback)(builder, error, callback.cast());
        let mut stream = std::ptr::null_mut();
        let result = (api.open)(builder, &mut stream);
        (api.delete_builder)(builder);
        if result != 0 || stream.is_null() {
            drop(Box::from_raw(callback));
            return Err(format!("AAudio open: {}", text(api, result)));
        }
        let rate = (api.sample_rate)(stream).max(1) as f64;
        // Two bursts: the shortest buffer that does not glitch on a busy device.
        let burst = (api.burst)(stream).max(1);
        let frames = (api.set_buffer_size)(stream, burst * 2);
        let latency = f64::from(frames.max(burst * 2)) / rate;
        Ok(Box::new(AAudio {
            api,
            stream,
            callback,
            rate,
            latency,
        }))
    }
}

impl Stream for AAudio {
    fn rate(&self) -> f64 {
        self.rate
    }
    fn latency(&self) -> f64 {
        self.latency
    }
    fn start(&mut self) -> Result<(), String> {
        match unsafe { (self.api.start)(self.stream) } {
            0 => Ok(()),
            result => Err(format!("AAudio start: {}", text(self.api, result))),
        }
    }
    fn stop(&mut self) {
        unsafe {
            if (self.api.stop)(self.stream) == 0 {
                let mut next = 0;
                let _ = (self.api.wait_for_state_change)(
                    self.stream,
                    STATE_STOPPING,
                    &mut next,
                    STOP_TIMEOUT_NS,
                );
            }
        }
    }
    fn failed(&self) -> bool {
        unsafe { &*self.callback }.failed.load(Ordering::Acquire)
    }
}

impl Drop for AAudio {
    fn drop(&mut self) {
        unsafe {
            (self.api.stop)(self.stream);
            (self.api.close)(self.stream);
            drop(Box::from_raw(self.callback));
        }
    }
}
