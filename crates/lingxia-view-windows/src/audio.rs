//! Web Audio output on Windows: a shared-mode, event-driven WASAPI stereo float32 stream.
//!
//! All COM/WASAPI objects are created and driven on one dedicated audio thread so no COM
//! interface ever crosses apartments. Device removal (`AUDCLNT_E_DEVICE_INVALIDATED`) sets
//! `failed` so `lingxia_view::audio` reopens on the new default endpoint.
use lingxia_view::audio::{Render, Stream};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioClient,
    IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX,
    WAVEFORMATEXTENSIBLE, WAVEFORMATEXTENSIBLE_0, eConsole, eRender,
};
use windows::Win32::Media::KernelStreaming::{
    SPEAKER_FRONT_LEFT, SPEAKER_FRONT_RIGHT, WAVE_FORMAT_EXTENSIBLE,
};
use windows::Win32::Media::Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentThread, INFINITE, SetEvent, SetThreadPriority,
    THREAD_PRIORITY_TIME_CRITICAL, WaitForMultipleObjects,
};

const STATE_STOPPED: u8 = 0;
const STATE_RUNNING: u8 = 1;
const STATE_QUIT: u8 = 2;

struct Shared {
    state: AtomicU8,
    failed: AtomicBool,
    wake: SendHandle,
}

/// An owned Win32 event `HANDLE` that may be signaled from any thread.
struct SendHandle(HANDLE);

// SAFETY: Win32 event handles may be signaled and closed from any thread.
unsafe impl Send for SendHandle {}
unsafe impl Sync for SendHandle {}

impl Drop for SendHandle {
    fn drop(&mut self) {
        // SAFETY: owned event handle created by `CreateEventW`.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

struct Wasapi {
    rate: f64,
    latency: f64,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Stream for Wasapi {
    fn rate(&self) -> f64 {
        self.rate
    }

    fn latency(&self) -> f64 {
        self.latency
    }

    fn start(&mut self) -> Result<(), String> {
        if self.failed() {
            return Err("WASAPI audio device went away".into());
        }
        self.shared.state.store(STATE_RUNNING, Ordering::Release);
        // SAFETY: `self.shared.wake.0` is a live event handle.
        unsafe {
            let _ = SetEvent(self.shared.wake.0);
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.shared.state.store(STATE_STOPPED, Ordering::Release);
        // SAFETY: `self.shared.wake.0` is a live event handle.
        unsafe {
            let _ = SetEvent(self.shared.wake.0);
        }
    }

    fn failed(&self) -> bool {
        self.shared.failed.load(Ordering::Acquire)
    }
}

impl Drop for Wasapi {
    fn drop(&mut self) {
        self.shared.state.store(STATE_QUIT, Ordering::Release);
        // SAFETY: `self.shared.wake.0` is a live event handle.
        unsafe {
            let _ = SetEvent(self.shared.wake.0);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Opens a WASAPI shared-mode float32 stereo stream on the default render endpoint.
pub(crate) fn open(render: Render) -> Result<Box<dyn Stream>, String> {
    // SAFETY: plain auto-reset event creation.
    let wake = unsafe { CreateEventW(None, false, false, None) }
        .map_err(|err| format!("CreateEventW failed: {err}"))?;
    let shared = Arc::new(Shared {
        state: AtomicU8::new(STATE_STOPPED),
        failed: AtomicBool::new(false),
        wake: SendHandle(wake),
    });
    let (tx, rx) = mpsc::sync_channel::<Result<(f64, f64), String>>(1);
    let thread_shared = Arc::clone(&shared);
    let thread = std::thread::Builder::new()
        .name("lingxia-view-audio-wasapi".into())
        .spawn(move || audio_thread(render, thread_shared, tx))
        .map_err(|err| format!("failed to spawn WASAPI audio thread: {err}"))?;
    match rx.recv() {
        Ok(Ok((rate, latency))) => Ok(Box::new(Wasapi {
            rate,
            latency,
            shared,
            thread: Some(thread),
        })),
        Ok(Err(err)) => {
            let _ = thread.join();
            Err(err)
        }
        Err(_) => {
            let _ = thread.join();
            Err("WASAPI audio thread exited during open".into())
        }
    }
}

fn stereo_float_format(sample_rate: u32) -> WAVEFORMATEXTENSIBLE {
    const CHANNELS: u16 = 2;
    const BITS: u16 = 32;
    let block_align = CHANNELS * (BITS / 8);
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_EXTENSIBLE as u16,
            nChannels: CHANNELS,
            nSamplesPerSec: sample_rate,
            nAvgBytesPerSec: sample_rate * u32::from(block_align),
            nBlockAlign: block_align,
            wBitsPerSample: BITS,
            cbSize: (std::mem::size_of::<WAVEFORMATEXTENSIBLE>()
                - std::mem::size_of::<WAVEFORMATEX>()) as u16,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 {
            wValidBitsPerSample: BITS,
        },
        dwChannelMask: SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT,
        SubFormat: KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
    }
}

struct Opened {
    client: IAudioClient,
    render_client: IAudioRenderClient,
    audio_event: SendHandle,
    buffer_frames: u32,
    rate: f64,
    latency: f64,
}

unsafe fn open_client() -> Result<Opened, String> {
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
            .map_err(|err| format!("CoCreateInstance(MMDeviceEnumerator) failed: {err}"))?;
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
        .map_err(|err| format!("GetDefaultAudioEndpoint failed: {err}"))?;
    let client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }
        .map_err(|err| format!("IMMDevice::Activate(IAudioClient) failed: {err}"))?;

    let mix_ptr = unsafe { client.GetMixFormat() }
        .map_err(|err| format!("IAudioClient::GetMixFormat failed: {err}"))?;
    let sample_rate = unsafe { (*mix_ptr).nSamplesPerSec };
    unsafe { CoTaskMemFree(Some(mix_ptr.cast())) };
    let sample_rate = if sample_rate == 0 {
        48_000
    } else {
        sample_rate
    };

    let mut default_period: i64 = 0;
    let mut min_period: i64 = 0;
    let _ = unsafe { client.GetDevicePeriod(Some(&mut default_period), Some(&mut min_period)) };
    let duration = if default_period > 0 {
        default_period
    } else {
        100_000 // 10 ms in 100 ns units
    };

    let format = stereo_float_format(sample_rate);
    let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK
        | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
        | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            flags,
            duration,
            0,
            (&raw const format).cast::<WAVEFORMATEX>(),
            None,
        )
    }
    .map_err(|err| format!("IAudioClient::Initialize failed: {err}"))?;

    let audio_event = unsafe { CreateEventW(None, false, false, None) }
        .map_err(|err| format!("CreateEventW(audio) failed: {err}"))?;
    let audio_event = SendHandle(audio_event);
    unsafe { client.SetEventHandle(audio_event.0) }
        .map_err(|err| format!("IAudioClient::SetEventHandle failed: {err}"))?;

    let buffer_frames = unsafe { client.GetBufferSize() }
        .map_err(|err| format!("IAudioClient::GetBufferSize failed: {err}"))?;
    let stream_latency = unsafe { client.GetStreamLatency() }.unwrap_or(0);
    let render_client: IAudioRenderClient = unsafe { client.GetService() }
        .map_err(|err| format!("IAudioClient::GetService(IAudioRenderClient) failed: {err}"))?;

    let rate = f64::from(sample_rate);
    let latency = (stream_latency as f64 / 10_000_000.0).max(f64::from(buffer_frames) / rate);
    Ok(Opened {
        client,
        render_client,
        audio_event,
        buffer_frames,
        rate,
        latency,
    })
}

fn fill_available(
    client: &IAudioClient,
    render_client: &IAudioRenderClient,
    buffer_frames: u32,
    render: &mut Render,
) -> Result<(), windows::core::Error> {
    let padding = unsafe { client.GetCurrentPadding()? };
    let available = buffer_frames.saturating_sub(padding);
    if available == 0 {
        return Ok(());
    }
    let ptr = unsafe { render_client.GetBuffer(available)? };
    // SAFETY: WASAPI gave us `available` stereo f32 frames (`available * 2` samples).
    let out = unsafe { std::slice::from_raw_parts_mut(ptr.cast::<f32>(), available as usize * 2) };
    render(out);
    unsafe { render_client.ReleaseBuffer(available, 0)? };
    Ok(())
}

fn audio_thread(
    mut render: Render,
    shared: Arc<Shared>,
    ready: mpsc::SyncSender<Result<(f64, f64), String>>,
) {
    // SAFETY: initialize MTA COM for this thread; balanced by `CoUninitialize` below.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if com.is_err() {
        let _ = ready.send(Err(format!("CoInitializeEx failed: {com:?}")));
        return;
    }
    // SAFETY: best-effort priority boost for real-time audio rendering.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
    }

    let opened = match unsafe { open_client() } {
        Ok(opened) => opened,
        Err(err) => {
            let _ = ready.send(Err(err));
            unsafe { CoUninitialize() };
            return;
        }
    };
    let _ = ready.send(Ok((opened.rate, opened.latency)));

    let handles = [opened.audio_event.0, shared.wake.0];
    let mut started = false;
    loop {
        match shared.state.load(Ordering::Acquire) {
            STATE_QUIT => break,
            STATE_RUNNING if !started => {
                if let Err(err) = fill_available(
                    &opened.client,
                    &opened.render_client,
                    opened.buffer_frames,
                    &mut render,
                )
                .and_then(|()| unsafe { opened.client.Start() })
                {
                    log::warn!(target: "lingxia_view", "VIEW_AUDIO: WASAPI start failed: {err}");
                    shared.failed.store(true, Ordering::Release);
                    break;
                }
                started = true;
            }
            STATE_STOPPED if started => {
                unsafe {
                    let _ = opened.client.Stop();
                    let _ = opened.client.Reset();
                }
                started = false;
            }
            _ => {}
        }

        // SAFETY: both handles stay live for the loop's lifetime.
        let wait = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
        if wait == WAIT_OBJECT_0 && started {
            if let Err(err) = fill_available(
                &opened.client,
                &opened.render_client,
                opened.buffer_frames,
                &mut render,
            ) {
                log::warn!(target: "lingxia_view", "VIEW_AUDIO: WASAPI render failed: {err}");
                shared.failed.store(true, Ordering::Release);
                break;
            }
        }
    }

    if started {
        unsafe {
            let _ = opened.client.Stop();
        }
    }
    drop(opened);
    // SAFETY: balanced with `CoInitializeEx` above.
    unsafe { CoUninitialize() };
}
