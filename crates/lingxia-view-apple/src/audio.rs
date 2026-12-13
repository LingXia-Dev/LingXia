//! Web Audio output: the system output AudioUnit (RemoteIO on iOS, the default output on macOS)
//! rendering interleaved stereo float. The host's audio session decides mixing and the silent switch.
use lingxia_view::audio::{Render, Stream};
use std::cell::UnsafeCell;
use std::ffi::c_void;

type OSStatus = i32;
type AudioUnit = *mut c_void;
type AudioComponent = *mut c_void;

const fn four(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}
const OUTPUT: u32 = four(b"auou");
#[cfg(target_os = "ios")]
const SUBTYPE: u32 = four(b"rioc");
#[cfg(not(target_os = "ios"))]
const SUBTYPE: u32 = four(b"def ");
const APPLE: u32 = four(b"appl");
const LINEAR_PCM: u32 = four(b"lpcm");
const FLOAT_PACKED: u32 = 1 | 8;
const STREAM_FORMAT: u32 = 8;
const RENDER_CALLBACK: u32 = 23;
const SCOPE_INPUT: u32 = 1;
const RATE: f64 = 48000.0;

#[repr(C)]
struct ComponentDescription {
    kind: u32,
    subtype: u32,
    manufacturer: u32,
    flags: u32,
    mask: u32,
}

#[repr(C)]
struct StreamDescription {
    rate: f64,
    format: u32,
    flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels: u32,
    bits: u32,
    reserved: u32,
}

#[repr(C)]
struct Buffer {
    channels: u32,
    bytes: u32,
    data: *mut c_void,
}

#[repr(C)]
struct BufferList {
    count: u32,
    buffers: [Buffer; 1],
}

type RenderProc =
    extern "C" fn(*mut c_void, *mut u32, *const c_void, u32, u32, *mut BufferList) -> OSStatus;

#[repr(C)]
struct RenderCallback {
    proc_: RenderProc,
    user: *mut c_void,
}

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioComponentFindNext(
        after: AudioComponent,
        description: *const ComponentDescription,
    ) -> AudioComponent;
    fn AudioComponentInstanceNew(component: AudioComponent, unit: *mut AudioUnit) -> OSStatus;
    fn AudioComponentInstanceDispose(unit: AudioUnit) -> OSStatus;
    fn AudioUnitSetProperty(
        unit: AudioUnit,
        id: u32,
        scope: u32,
        element: u32,
        data: *const c_void,
        size: u32,
    ) -> OSStatus;
    fn AudioUnitInitialize(unit: AudioUnit) -> OSStatus;
    fn AudioUnitUninitialize(unit: AudioUnit) -> OSStatus;
    fn AudioOutputUnitStart(unit: AudioUnit) -> OSStatus;
    fn AudioOutputUnitStop(unit: AudioUnit) -> OSStatus;
}

struct Callback {
    /// Touched only on the unit's render thread.
    render: UnsafeCell<Render>,
}

extern "C" fn render(
    user: *mut c_void,
    _: *mut u32,
    _: *const c_void,
    _: u32,
    frames: u32,
    data: *mut BufferList,
) -> OSStatus {
    // SAFETY: `user` is the boxed `Callback` the unit outlives; one interleaved buffer was asked for.
    let callback = unsafe { &*user.cast::<Callback>() };
    let list = unsafe { &mut *data };
    let buffer = &mut list.buffers[0];
    let samples = (buffer.bytes as usize / 4).min(frames as usize * 2);
    let out = unsafe { std::slice::from_raw_parts_mut(buffer.data.cast::<f32>(), samples) };
    unsafe { (*callback.render.get())(out) };
    0
}

struct OutputUnit {
    unit: AudioUnit,
    callback: *mut Callback,
}

// SAFETY: the unit is driven from one thread at a time, under the engine's output lock.
unsafe impl Send for OutputUnit {}

fn check(status: OSStatus, what: &str) -> Result<(), String> {
    if status == 0 {
        Ok(())
    } else {
        Err(format!("{what} failed: {status}"))
    }
}

pub(crate) fn open(render_fn: Render) -> Result<Box<dyn Stream>, String> {
    let description = ComponentDescription {
        kind: OUTPUT,
        subtype: SUBTYPE,
        manufacturer: APPLE,
        flags: 0,
        mask: 0,
    };
    let component = unsafe { AudioComponentFindNext(std::ptr::null_mut(), &description) };
    if component.is_null() {
        return Err("no output AudioUnit".into());
    }
    let mut unit = std::ptr::null_mut();
    check(
        unsafe { AudioComponentInstanceNew(component, &mut unit) },
        "AudioComponentInstanceNew",
    )?;
    let callback = Box::into_raw(Box::new(Callback {
        render: UnsafeCell::new(render_fn),
    }));
    let output = OutputUnit { unit, callback };
    let format = StreamDescription {
        rate: RATE,
        format: LINEAR_PCM,
        flags: FLOAT_PACKED,
        bytes_per_packet: 8,
        frames_per_packet: 1,
        bytes_per_frame: 8,
        channels: 2,
        bits: 32,
        reserved: 0,
    };
    let render_callback = RenderCallback {
        proc_: render,
        user: callback.cast(),
    };
    unsafe {
        check(
            AudioUnitSetProperty(
                unit,
                STREAM_FORMAT,
                SCOPE_INPUT,
                0,
                (&format as *const StreamDescription).cast(),
                size_of::<StreamDescription>() as u32,
            ),
            "setting the output format",
        )?;
        check(
            AudioUnitSetProperty(
                unit,
                RENDER_CALLBACK,
                SCOPE_INPUT,
                0,
                (&render_callback as *const RenderCallback).cast(),
                size_of::<RenderCallback>() as u32,
            ),
            "setting the render callback",
        )?;
        check(AudioUnitInitialize(unit), "AudioUnitInitialize")?;
    }
    Ok(Box::new(output))
}

impl Stream for OutputUnit {
    fn rate(&self) -> f64 {
        RATE
    }
    fn latency(&self) -> f64 {
        // The unit's I/O buffer, about 10 ms on both systems by default.
        0.01
    }
    fn start(&mut self) -> Result<(), String> {
        check(
            unsafe { AudioOutputUnitStart(self.unit) },
            "AudioOutputUnitStart",
        )
    }
    fn stop(&mut self) {
        unsafe { AudioOutputUnitStop(self.unit) };
    }
}

impl Drop for OutputUnit {
    fn drop(&mut self) {
        unsafe {
            AudioOutputUnitStop(self.unit);
            AudioUnitUninitialize(self.unit);
            AudioComponentInstanceDispose(self.unit);
            drop(Box::from_raw(self.callback));
        }
    }
}
