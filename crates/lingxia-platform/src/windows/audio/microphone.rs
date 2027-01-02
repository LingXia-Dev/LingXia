//! WASAPI shared capture, with conversion to a known interleaved format.
use super::*;
use windows::Devices::Enumeration::{DeviceAccessInformation, DeviceAccessStatus, DeviceClass};
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, IAudioCaptureClient, IAudioClient, WAVE_FORMAT_PCM,
    WAVEFORMATEX, eCapture,
};
use windows::Win32::System::Com::CoUninitialize;

static ROUTE: AtomicU64 = AtomicU64::new(0);

pub(super) fn route_changed() {
    ROUTE.fetch_add(1, Ordering::Release);
}

static ACTIVE: AtomicU64 = AtomicU64::new(0);

pub(super) fn start(id: u64) {
    ACTIVE.store(id, Ordering::Release);
    if std::thread::Builder::new()
        .name("lx-wasapi".into())
        .spawn(move || {
            let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
            let mut opened = false;
            let result = loop {
                let route = ROUTE.load(Ordering::Acquire);
                let result = capture(id, &mut opened, route);
                if ACTIVE.load(Ordering::Acquire) != id {
                    break result;
                }
                // An unplugged input fails before Windows announces the next default one.
                if opened
                    && matches!(&result, Err(error) if error.code() == AUDCLNT_E_DEVICE_INVALIDATED)
                {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                }
                if ROUTE.load(Ordering::Acquire) == route {
                    break result;
                }
            };
            if initialized {
                unsafe { CoUninitialize() }
            }
            if let Err(error) = result {
                post(id, status(error.code()));
            }
        })
        .is_err()
    {
        post(id, "failed");
    }
}

/// A `RecordStatus` word: only an absent endpoint is a missing microphone.
fn status(code: windows::core::HRESULT) -> &'static str {
    if code == windows::Win32::Foundation::E_ACCESSDENIED {
        "denied"
    } else if code == ERROR_NOT_FOUND.to_hresult() {
        "missing"
    } else {
        "failed"
    }
}

pub(super) fn stop(id: u64) {
    let _ = ACTIVE.compare_exchange(id, 0, Ordering::AcqRel, Ordering::Acquire);
}
fn post(id: u64, value: &str) -> bool {
    lingxia_messaging::invoke_callback(id, Ok(value.to_owned()))
}

fn capture(id: u64, opened: &mut bool, route: u64) -> windows::core::Result<()> {
    let access = DeviceAccessInformation::CreateFromDeviceClass(DeviceClass::AudioCapture)?;
    let denied = || {
        matches!(
            access.CurrentStatus(),
            Ok(DeviceAccessStatus::DeniedBySystem | DeviceAccessStatus::DeniedByUser)
        )
    };
    if denied() {
        post(id, "denied");
        return Ok(());
    }
    if !*opened {
        post(id, "opening");
    }
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 1,
        nSamplesPerSec: 48000,
        nAvgBytesPerSec: 96000,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eCapture, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
            1_000_000,
            0,
            &format,
            None,
        )?;
        let input: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        while ACTIVE.load(Ordering::Acquire) == id && ROUTE.load(Ordering::Acquire) == route {
            if denied() {
                post(id, "denied");
                break;
            }
            if input.GetNextPacketSize()? == 0 {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            let mut ptr = std::ptr::null_mut();
            let mut frames = 0;
            let mut flags = 0;
            input.GetBuffer(&mut ptr, &mut frames, &mut flags, None, None)?;
            let len = frames as usize * 2;
            let pcm = if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || ptr.is_null() {
                vec![0; len]
            } else {
                std::slice::from_raw_parts(ptr, len).to_vec()
            };
            input.ReleaseBuffer(frames)?;
            if !pcm.is_empty() {
                *opened = true;
                if !crate::traits::audio::deliver_pcm(id, 48000, 1, pcm) {
                    break;
                }
            }
        }
        client.Stop()?;
    }
    Ok(())
}
