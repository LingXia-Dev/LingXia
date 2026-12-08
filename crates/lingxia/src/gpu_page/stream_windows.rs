//! Windows Media Foundation `IMFTransform` video + `waveOut` PCM audio stream decoder
//! for GPU `<video>` (`lx-stream://`).
//!
//! Video: decodes H.264 (`CLSID_CMSH264DecoderMFT`) and H.265/HEVC (via `MFTEnumEx`, returning
//! `VIDEO_DECODERS` when Microsoft HEVC Video Extensions are not installed) into NV12 frames,
//! handles `MF_E_TRANSFORM_STREAM_CHANGE` and macroblock-aligned strides, converts to BGRA8, and
//! uploads into `wgpu::Texture`.
//! Audio: plays PCM S16LE (including G.711 A-law/μ-law decoded in Rust) via WinMM `waveOut` with
//! software volume/mute scaling.

use super::StreamFrameSource;
use lingxia_error::Error;
use lingxia_media::stream_session::DecodedFrameObserver;
use lingxia_platform::traits::stream_decoder::{
    AudioCodec, AudioFrame, AudioStreamConfig, VideoCodec, VideoFormat, VideoFrame,
    VideoStreamConfig, VideoStreamDecoderHandle,
};
use lingxia_view_windows::lingxia_view::renderer::gpu::wgpu;
use std::collections::VecDeque;
use std::mem::{ManuallyDrop, size_of};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEOUT, WAVE_FORMAT_PCM, WAVEFORMATEX, WAVEHDR, WHDR_DONE, WHDR_PREPARED,
    waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader,
    waveOutWrite,
};
use windows::Win32::Media::MediaFoundation::{
    CLSID_CMSAACDecMFT, CLSID_CMSH264DecoderMFT, IMFActivate, IMFMediaBuffer, IMFSample,
    IMFTransform, MF_E_NOTACCEPTING, MF_E_TRANSFORM_NEED_MORE_INPUT, MF_E_TRANSFORM_STREAM_CHANGE,
    MF_MT_AAC_PAYLOAD_TYPE, MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_NUM_CHANNELS,
    MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE,
    MF_MT_SUBTYPE, MF_MT_USER_DATA, MF_VERSION, MFAudioFormat_AAC, MFAudioFormat_PCM,
    MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample, MFMediaType_Audio, MFMediaType_Video,
    MFSTARTUP_FULL, MFStartup, MFT_CATEGORY_VIDEO_DECODER, MFT_ENUM_FLAG_ALL,
    MFT_ENUM_FLAG_SORTANDFILTER, MFT_MESSAGE_COMMAND_FLUSH, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_OUTPUT_DATA_BUFFER, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
    MFT_REGISTER_TYPE_INFO, MFTEnumEx, MFVideoFormat_H264, MFVideoFormat_HEVC, MFVideoFormat_NV12,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};

fn ensure_mf_started() -> Result<(), String> {
    static STARTED: OnceLock<Result<(), String>> = OnceLock::new();
    STARTED
        .get_or_init(|| unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_FULL)
                .map_err(|e| format!("VIDEO_DECODE: MFStartup {e}"))
        })
        .clone()
}

struct LatestFrame {
    width: u32,
    height: u32,
    bgra: Vec<u8>,
}

struct MftVideoState {
    mft: Option<IMFTransform>,
    codec: VideoCodec,
    format: VideoFormat,
    nal_length_size: usize,
    vps: Vec<u8>,
    sps: Vec<u8>,
    pps: Vec<u8>,
    width: u32,
    height: u32,
    stride: usize,
    aligned_height: usize,
    provides_samples: bool,
    awaiting_keyframe: bool,
    output_buf_size: u32,
}

unsafe impl Send for MftVideoState {}

impl Default for MftVideoState {
    fn default() -> Self {
        Self {
            mft: None,
            codec: VideoCodec::H264,
            format: VideoFormat::AnnexB,
            nal_length_size: 4,
            vps: Vec::new(),
            sps: Vec::new(),
            pps: Vec::new(),
            width: 1280,
            height: 720,
            stride: 1280,
            aligned_height: 720,
            provides_samples: false,
            awaiting_keyframe: true,
            output_buf_size: 1280 * 720 * 3 / 2,
        }
    }
}

impl MftVideoState {
    unsafe fn refresh_output_geometry(&mut self, mft: &IMFTransform) {
        if let Ok(cur_type) = unsafe { mft.GetOutputCurrentType(0) } {
            if let Ok(packed) = unsafe { cur_type.GetUINT64(&MF_MT_FRAME_SIZE) } {
                let w = (packed >> 32) as u32;
                let h = (packed & 0xFFFF_FFFF) as u32;
                if w > 0 && h > 0 {
                    self.width = w;
                    self.height = h;
                }
            }
            let raw_stride = unsafe { cur_type.GetUINT32(&MF_MT_DEFAULT_STRIDE) }
                .ok()
                .map(|v| (v as i32).unsigned_abs() as usize)
                .filter(|&s| s >= self.width as usize);
            self.stride = raw_stride.unwrap_or(((self.width as usize) + 15) & !15);
            self.aligned_height = ((self.height as usize) + 15) & !15;
        }
        if let Ok(out_info) = unsafe { mft.GetOutputStreamInfo(0) } {
            self.provides_samples =
                (out_info.dwFlags & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32)) != 0;
            let min_nv12 = (self.stride * self.aligned_height * 3 / 2) as u32;
            self.output_buf_size = out_info.cbSize.max(min_nv12);
        }
    }
}

struct InFlightWaveBlock {
    hdr: Box<WAVEHDR>,
    _pcm: Box<[u8]>,
}

struct WaveAudioState {
    hwo: Option<HWAVEOUT>,
    aac_mft: Option<IMFTransform>,
    aac_provides_samples: bool,
    aac_out_buf_size: u32,
    codec: AudioCodec,
    in_flight: VecDeque<InFlightWaveBlock>,
}

unsafe impl Send for WaveAudioState {}

impl Default for WaveAudioState {
    fn default() -> Self {
        Self {
            hwo: None,
            aac_mft: None,
            aac_provides_samples: false,
            aac_out_buf_size: 8192,
            codec: AudioCodec::PcmS16le,
            in_flight: VecDeque::new(),
        }
    }
}

impl WaveAudioState {
    fn reclaim_finished(&mut self) {
        let Some(hwo) = self.hwo else {
            return;
        };
        while let Some(front) = self.in_flight.front() {
            if (front.hdr.dwFlags & WHDR_DONE) == 0 {
                break;
            }
            if let Some(mut done) = self.in_flight.pop_front() {
                unsafe {
                    let _ =
                        waveOutUnprepareHeader(hwo, &mut *done.hdr, size_of::<WAVEHDR>() as u32);
                }
            }
        }
    }

    fn reset(&mut self) {
        if let Some(mft) = self.aac_mft.as_ref() {
            unsafe {
                let _ = mft.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
            }
        }
        if let Some(hwo) = self.hwo {
            unsafe {
                let _ = waveOutReset(hwo);
            }
            while let Some(mut block) = self.in_flight.pop_front() {
                if (block.hdr.dwFlags & WHDR_PREPARED) != 0 {
                    unsafe {
                        let _ = waveOutUnprepareHeader(
                            hwo,
                            &mut *block.hdr,
                            size_of::<WAVEHDR>() as u32,
                        );
                    }
                }
            }
        }
    }

    fn close(&mut self) {
        self.reset();
        self.aac_mft = None;
        if let Some(hwo) = self.hwo.take() {
            unsafe {
                let _ = waveOutClose(hwo);
            }
        }
    }
}

impl Drop for WaveAudioState {
    fn drop(&mut self) {
        self.close();
    }
}

pub(crate) struct WindowsStreamDecoder {
    video: Mutex<MftVideoState>,
    audio: Mutex<WaveAudioState>,
    latest: Mutex<Option<LatestFrame>>,
    has_new: AtomicBool,
    observer: Mutex<Option<DecodedFrameObserver>>,
    muted: AtomicBool,
    volume_bits: AtomicU32,
}

pub(crate) fn create_decoder() -> Result<Arc<WindowsStreamDecoder>, String> {
    ensure_mf_started()?;
    Ok(Arc::new(WindowsStreamDecoder {
        video: Mutex::new(MftVideoState::default()),
        audio: Mutex::new(WaveAudioState::default()),
        latest: Mutex::new(None),
        has_new: AtomicBool::new(false),
        observer: Mutex::new(None),
        muted: AtomicBool::new(false),
        volume_bits: AtomicU32::new(1.0f32.to_bits()),
    }))
}

impl Drop for WindowsStreamDecoder {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

impl StreamFrameSource for WindowsStreamDecoder {
    fn bind_frame_observer(&self, observer: DecodedFrameObserver) {
        *self.observer.lock().unwrap_or_else(|p| p.into_inner()) = Some(observer);
    }

    fn has_new_frame(&self) -> bool {
        self.has_new.load(Ordering::Acquire)
    }

    fn next_gpu_frame(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Option<(wgpu::Texture, [u16; 2])>, String> {
        let frame = {
            let mut lock = self.latest.lock().unwrap_or_else(|p| p.into_inner());
            self.has_new.store(false, Ordering::Release);
            lock.take()
        };
        let Some(frame) = frame else {
            return Ok(None);
        };
        if frame.width == 0 || frame.height == 0 {
            return Ok(None);
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("LingXia Windows stream video frame"),
            size: wgpu::Extent3d {
                width: frame.width,
                height: frame.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &frame.bgra,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(frame.width * 4),
                rows_per_image: Some(frame.height),
            },
            wgpu::Extent3d {
                width: frame.width,
                height: frame.height,
                depth_or_array_layers: 1,
            },
        );
        Ok(Some((
            texture,
            [
                frame.width.min(u16::MAX as u32) as u16,
                frame.height.min(u16::MAX as u32) as u16,
            ],
        )))
    }

    fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Release);
    }

    fn set_volume(&self, volume: f32) {
        self.volume_bits
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Release);
    }

    fn muted(&self) -> bool {
        self.muted.load(Ordering::Acquire)
    }

    fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Acquire))
    }
}

impl VideoStreamDecoderHandle for WindowsStreamDecoder {
    fn supports_soft_reset(&self) -> bool {
        true
    }

    fn reset_stream(&self, hard: bool) -> Result<(), Error> {
        {
            let mut video = self.video.lock().unwrap_or_else(|p| p.into_inner());
            video.awaiting_keyframe = true;
            if let Some(mft) = video.mft.as_ref() {
                unsafe {
                    let _ = mft.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
                }
            }
            if hard {
                video.mft = None;
                *self.latest.lock().unwrap_or_else(|p| p.into_inner()) = None;
                self.has_new.store(false, Ordering::Release);
            }
        }
        self.audio.lock().unwrap_or_else(|p| p.into_inner()).reset();
        Ok(())
    }

    fn configure_video(&self, config: VideoStreamConfig) -> Result<(), Error> {
        let mut video = self.video.lock().unwrap_or_else(|p| p.into_inner());
        video.mft = None;
        video.codec = config.codec;
        video.format = config.format;
        video.nal_length_size = config.nal_length_size.unwrap_or(4).clamp(1, 4) as usize;
        video.vps = with_start_code_if_nonempty(&config.vps);
        video.sps = with_start_code_if_nonempty(&config.sps);
        video.pps = with_start_code_if_nonempty(&config.pps);
        video.width = u32::from(config.width.unwrap_or(1280).max(16));
        video.height = u32::from(config.height.unwrap_or(720).max(16));
        video.stride = ((video.width as usize) + 15) & !15;
        video.aligned_height = ((video.height as usize) + 15) & !15;
        video.awaiting_keyframe = true;

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let mft: IMFTransform = match config.codec {
                VideoCodec::H264 => {
                    CoCreateInstance(&CLSID_CMSH264DecoderMFT, None, CLSCTX_INPROC_SERVER).map_err(
                        |e| Error::internal(format!("VIDEO_DECODERS: H.264 MFT unavailable: {e}")),
                    )?
                }
                VideoCodec::H265 => create_hevc_mft()?,
            };

            let in_type = MFCreateMediaType().map_err(|e| Error::internal(e.to_string()))?;
            in_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|e| Error::internal(e.to_string()))?;
            let subtype = match config.codec {
                VideoCodec::H264 => MFVideoFormat_H264,
                VideoCodec::H265 => MFVideoFormat_HEVC,
            };
            in_type
                .SetGUID(&MF_MT_SUBTYPE, &subtype)
                .map_err(|e| Error::internal(e.to_string()))?;
            let packed_size = ((video.width as u64) << 32) | (video.height as u64);
            in_type
                .SetUINT64(&MF_MT_FRAME_SIZE, packed_size)
                .map_err(|e| Error::internal(e.to_string()))?;
            mft.SetInputType(0, &in_type, 0)
                .map_err(|e| Error::internal(format!("VIDEO_DECODE: SetInputType {e}")))?;

            negotiate_nv12_output(&mft)?;
            video.refresh_output_geometry(&mft);

            let _ = mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0);
            let _ = mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0);
            video.mft = Some(mft);
        }
        Ok(())
    }

    fn configure_audio(&self, config: AudioStreamConfig) -> Result<(), Error> {
        let mut audio = self.audio.lock().unwrap_or_else(|p| p.into_inner());
        audio.close();
        audio.codec = config.codec;
        let channels = u16::from(config.channels.unwrap_or(1).clamp(1, 2));
        let sample_rate = config.sample_rate.unwrap_or(8000).max(8000);

        if config.codec == AudioCodec::Aac {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                if let Ok(mft) = CoCreateInstance::<_, IMFTransform>(
                    &CLSID_CMSAACDecMFT,
                    None,
                    CLSCTX_INPROC_SERVER,
                ) && let Ok(in_type) = MFCreateMediaType()
                {
                    let _ = in_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio);
                    let _ = in_type.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC);
                    let _ = in_type.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, u32::from(channels));
                    let _ = in_type.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, sample_rate);
                    // Payload type: 1 = ADTS, 0 = raw AAC
                    let payload_type = if config.aac_is_adts { 1u32 } else { 0u32 };
                    let _ = in_type.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, payload_type);
                    // HEAACWAVEINFO trailing user data: 12 zero bytes + AudioSpecificConfig
                    let mut user_data = vec![0u8; 12];
                    user_data[0] = payload_type as u8;
                    if !config.audio_specific_config.is_empty() {
                        user_data.extend_from_slice(&config.audio_specific_config);
                    }
                    let _ = in_type.SetBlob(&MF_MT_USER_DATA, &user_data);
                    if mft.SetInputType(0, &in_type, 0).is_ok()
                        && let Ok(out_type) = MFCreateMediaType()
                    {
                        let _ = out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio);
                        let _ = out_type.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM);
                        let _ = out_type.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, u32::from(channels));
                        let _ = out_type.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, sample_rate);
                        let _ = out_type.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16);
                        if mft.SetOutputType(0, &out_type, 0).is_ok() {
                            if let Ok(info) = mft.GetOutputStreamInfo(0) {
                                audio.aac_provides_samples = (info.dwFlags
                                    & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32))
                                    != 0;
                                audio.aac_out_buf_size = info.cbSize.max(8192);
                            }
                            let _ = mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0);
                            let _ = mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0);
                            audio.aac_mft = Some(mft);
                        }
                    }
                }
            }
        }

        let block_align = channels * 2;
        let wfx = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: channels,
            nSamplesPerSec: sample_rate,
            nAvgBytesPerSec: sample_rate * u32::from(block_align),
            nBlockAlign: block_align,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut hwo = HWAVEOUT::default();
        let rc = unsafe { waveOutOpen(Some(&mut hwo), u32::MAX, &wfx, None, None, CALLBACK_NULL) };
        if rc == 0 {
            audio.hwo = Some(hwo);
        }
        Ok(())
    }

    fn push_video(&self, frame: VideoFrame) -> Result<(), Error> {
        if frame.data.is_empty() {
            return Ok(());
        }
        let mut video = self.video.lock().unwrap_or_else(|p| p.into_inner());
        if video.mft.is_none() {
            return Ok(());
        }
        let mut annex_b = match video.format {
            VideoFormat::AnnexB => frame.data,
            VideoFormat::Avcc => avcc_to_annex_b(&frame.data, video.nal_length_size),
        };
        let is_keyframe = frame.keyframe || contains_idr(&annex_b, video.codec);
        if video.awaiting_keyframe {
            if !is_keyframe {
                return Ok(());
            }
            if !video.vps.is_empty() || !video.sps.is_empty() || !video.pps.is_empty() {
                let mut prefixed = Vec::with_capacity(
                    video.vps.len() + video.sps.len() + video.pps.len() + annex_b.len(),
                );
                prefixed.extend_from_slice(&video.vps);
                prefixed.extend_from_slice(&video.sps);
                prefixed.extend_from_slice(&video.pps);
                prefixed.extend_from_slice(&annex_b);
                annex_b = prefixed;
            }
        }
        let drain_outputs = |video: &mut MftVideoState| unsafe {
            loop {
                let mft = video.mft.as_ref().unwrap().clone();
                let alloc_sample = if video.provides_samples {
                    None
                } else {
                    let Ok(s) = MFCreateSample() else { break };
                    let Ok(b) = MFCreateMemoryBuffer(video.output_buf_size) else {
                        break;
                    };
                    if s.AddBuffer(&b).is_err() {
                        break;
                    }
                    Some(s)
                };
                let mut out_data = [MFT_OUTPUT_DATA_BUFFER {
                    dwStreamID: 0,
                    pSample: ManuallyDrop::new(alloc_sample),
                    dwStatus: 0,
                    pEvents: ManuallyDrop::new(None),
                }];
                let mut status = 0u32;
                let hr = mft.ProcessOutput(0, &mut out_data, &mut status);
                let produced_sample = ManuallyDrop::take(&mut out_data[0].pSample);
                let _ = ManuallyDrop::take(&mut out_data[0].pEvents);

                match hr {
                    Ok(()) => {
                        if let Some(out_sample) = produced_sample
                            && let Ok(out_buf) = out_sample.ConvertToContiguousBuffer()
                        {
                            let mut raw = std::ptr::null_mut();
                            let mut cur_len = 0u32;
                            if out_buf.Lock(&mut raw, None, Some(&mut cur_len)).is_ok() {
                                let nv12 = std::slice::from_raw_parts(raw, cur_len as usize);
                                let bgra = nv12_to_bgra(
                                    nv12,
                                    video.width as usize,
                                    video.height as usize,
                                    video.stride,
                                    video.aligned_height,
                                );
                                let _ = out_buf.Unlock();
                                let w = video.width;
                                let h = video.height;
                                {
                                    let mut latest =
                                        self.latest.lock().unwrap_or_else(|p| p.into_inner());
                                    *latest = Some(LatestFrame {
                                        width: w,
                                        height: h,
                                        bgra,
                                    });
                                    self.has_new.store(true, Ordering::Release);
                                }
                                if let Some(obs) = self
                                    .observer
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner())
                                    .as_ref()
                                {
                                    obs.on_frame_decoded(
                                        w.min(u16::MAX as u32) as u16,
                                        h.min(u16::MAX as u32) as u16,
                                        Some(frame.pts_ms),
                                    );
                                }
                            }
                        }
                    }
                    Err(err) if err.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                        let _ = negotiate_nv12_output(&mft);
                        video.refresh_output_geometry(&mft);
                    }
                    Err(err) if err.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => break,
                    Err(_) => break,
                }
            }
        };

        unsafe {
            let sample: IMFSample = MFCreateSample().map_err(|e| Error::internal(e.to_string()))?;
            let buffer: IMFMediaBuffer = MFCreateMemoryBuffer(annex_b.len() as u32)
                .map_err(|e| Error::internal(e.to_string()))?;
            let mut ptr = std::ptr::null_mut();
            buffer
                .Lock(&mut ptr, None, None)
                .map_err(|e| Error::internal(e.to_string()))?;
            std::ptr::copy_nonoverlapping(annex_b.as_ptr(), ptr, annex_b.len());
            let _ = buffer.Unlock();
            buffer
                .SetCurrentLength(annex_b.len() as u32)
                .map_err(|e| Error::internal(e.to_string()))?;
            sample
                .AddBuffer(&buffer)
                .map_err(|e| Error::internal(e.to_string()))?;
            let _ = sample.SetSampleTime((frame.pts_ms as i64) * 10_000);

            match video.mft.as_ref().unwrap().ProcessInput(0, &sample, 0) {
                Ok(()) => {}
                Err(err) if err.code() == MF_E_NOTACCEPTING => {
                    drain_outputs(&mut video);
                    if video
                        .mft
                        .as_ref()
                        .unwrap()
                        .ProcessInput(0, &sample, 0)
                        .is_err()
                    {
                        return Ok(());
                    }
                }
                Err(_) => return Ok(()),
            }
            video.awaiting_keyframe = false;
            drain_outputs(&mut video);
        }
        Ok(())
    }

    fn push_audio(&self, frame: AudioFrame) -> Result<(), Error> {
        if frame.data.is_empty() {
            return Ok(());
        }
        let mut audio = self.audio.lock().unwrap_or_else(|p| p.into_inner());
        audio.reclaim_finished();
        let Some(hwo) = audio.hwo else {
            return Ok(());
        };
        let pcm_blocks: Vec<Vec<u8>> = match audio.codec {
            AudioCodec::PcmS16le => vec![frame.data],
            AudioCodec::Aac => decode_aac_mft(&mut audio, &frame.data),
        };
        let gain = if self.muted.load(Ordering::Acquire) {
            0.0
        } else {
            f32::from_bits(self.volume_bits.load(Ordering::Acquire))
        };
        for raw_pcm in pcm_blocks {
            if raw_pcm.is_empty() || audio.in_flight.len() >= 32 {
                break;
            }
            let mut pcm = raw_pcm.into_boxed_slice();
            if (gain - 1.0).abs() > 1e-3 {
                for sample_bytes in pcm.chunks_exact_mut(2) {
                    let s = i16::from_le_bytes([sample_bytes[0], sample_bytes[1]]);
                    let scaled = (f32::from(s) * gain)
                        .clamp(f32::from(i16::MIN), f32::from(i16::MAX))
                        as i16;
                    let le = scaled.to_le_bytes();
                    sample_bytes[0] = le[0];
                    sample_bytes[1] = le[1];
                }
            }
            let mut hdr = Box::new(WAVEHDR {
                lpData: windows::core::PSTR(pcm.as_mut_ptr()),
                dwBufferLength: pcm.len() as u32,
                ..Default::default()
            });
            unsafe {
                if waveOutPrepareHeader(hwo, &mut *hdr, size_of::<WAVEHDR>() as u32) == 0 {
                    if waveOutWrite(hwo, &mut *hdr, size_of::<WAVEHDR>() as u32) == 0 {
                        audio
                            .in_flight
                            .push_back(InFlightWaveBlock { hdr, _pcm: pcm });
                    } else {
                        let _ = waveOutUnprepareHeader(hwo, &mut *hdr, size_of::<WAVEHDR>() as u32);
                    }
                }
            }
        }
        Ok(())
    }

    fn stop(&self) -> Result<(), Error> {
        self.video.lock().unwrap_or_else(|p| p.into_inner()).mft = None;
        self.audio.lock().unwrap_or_else(|p| p.into_inner()).close();
        Ok(())
    }
}

unsafe fn negotiate_nv12_output(mft: &IMFTransform) -> Result<(), Error> {
    let mut idx = 0u32;
    while let Ok(avail) = unsafe { mft.GetOutputAvailableType(0, idx) } {
        if let Ok(sub) = unsafe { avail.GetGUID(&MF_MT_SUBTYPE) }
            && sub == MFVideoFormat_NV12
        {
            unsafe {
                mft.SetOutputType(0, &avail, 0).map_err(|e| {
                    Error::internal(format!("VIDEO_DECODE: SetOutputType NV12 {e}"))
                })?;
            }
            return Ok(());
        }
        idx += 1;
    }
    let out_type = unsafe { MFCreateMediaType().map_err(|e| Error::internal(e.to_string()))? };
    unsafe {
        out_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| Error::internal(e.to_string()))?;
        out_type
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)
            .map_err(|e| Error::internal(e.to_string()))?;
        mft.SetOutputType(0, &out_type, 0)
            .map_err(|e| Error::internal(format!("VIDEO_DECODE: SetOutputType NV12 {e}")))?;
    }
    Ok(())
}

unsafe fn create_hevc_mft() -> Result<IMFTransform, Error> {
    let input_info = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_HEVC,
    };
    let mut activates: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;
    unsafe {
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_DECODER,
            MFT_ENUM_FLAG_ALL | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&input_info),
            None,
            &mut activates,
            &mut count,
        )
        .map_err(|e| {
            Error::internal(format!(
                "VIDEO_DECODERS: HEVC decoder unavailable (install HEVC Video Extensions): {e}"
            ))
        })?;
    }
    if count == 0 || activates.is_null() {
        if !activates.is_null() {
            unsafe { CoTaskMemFree(Some(activates.cast())) };
        }
        return Err(Error::internal(
            "VIDEO_DECODERS: HEVC decoder unavailable (install HEVC Video Extensions)",
        ));
    }
    let slice = unsafe { std::slice::from_raw_parts(activates, count as usize) };
    let mut found = None;
    for act in slice.iter().flatten() {
        if let Ok(mft) = unsafe { act.ActivateObject::<IMFTransform>() } {
            found = Some(mft);
            break;
        }
    }
    for i in 0..count as usize {
        unsafe { std::ptr::drop_in_place(activates.add(i)) };
    }
    unsafe { CoTaskMemFree(Some(activates.cast())) };
    found.ok_or_else(|| {
        Error::internal("VIDEO_DECODERS: failed to activate HEVC Media Foundation decoder")
    })
}

fn contains_idr(annex_b: &[u8], codec: VideoCodec) -> bool {
    let len = annex_b.len();
    let mut i = 0;
    while i + 3 < len {
        let sc = if annex_b[i] == 0 && annex_b[i + 1] == 0 && annex_b[i + 2] == 1 {
            Some(3)
        } else if i + 4 < len
            && annex_b[i] == 0
            && annex_b[i + 1] == 0
            && annex_b[i + 2] == 0
            && annex_b[i + 3] == 1
        {
            Some(4)
        } else {
            None
        };
        if let Some(sc_len) = sc {
            let hdr = annex_b[i + sc_len];
            let is_idr = match codec {
                VideoCodec::H264 => (hdr & 0x1F) == 5,
                VideoCodec::H265 => matches!((hdr >> 1) & 0x3F, 19..=21),
            };
            if is_idr {
                return true;
            }
            i += sc_len + 1;
        } else {
            i += 1;
        }
    }
    false
}

fn avcc_to_annex_b(data: &[u8], len_size: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 16);
    let mut pos = 0;
    while pos + len_size <= data.len() {
        let mut nal_len = 0usize;
        for &b in &data[pos..pos + len_size] {
            nal_len = (nal_len << 8) | (b as usize);
        }
        pos += len_size;
        if nal_len == 0 || pos + nal_len > data.len() {
            break;
        }
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(&data[pos..pos + nal_len]);
        pos += nal_len;
    }
    out
}

fn with_start_code_if_nonempty(nal: &[u8]) -> Vec<u8> {
    if nal.is_empty() {
        return Vec::new();
    }
    if nal.starts_with(&[0, 0, 0, 1]) || nal.starts_with(&[0, 0, 1]) {
        return nal.to_vec();
    }
    let mut out = Vec::with_capacity(nal.len() + 4);
    out.extend_from_slice(&[0, 0, 0, 1]);
    out.extend_from_slice(nal);
    out
}

fn decode_aac_mft(audio: &mut WaveAudioState, aac_bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let Some(mft) = audio.aac_mft.as_ref().cloned() else {
        return out;
    };
    unsafe {
        let Ok(sample) = MFCreateSample() else {
            return out;
        };
        let Ok(buffer) = MFCreateMemoryBuffer(aac_bytes.len() as u32) else {
            return out;
        };
        let mut ptr = std::ptr::null_mut();
        if buffer.Lock(&mut ptr, None, None).is_ok() {
            std::ptr::copy_nonoverlapping(aac_bytes.as_ptr(), ptr, aac_bytes.len());
            let _ = buffer.Unlock();
            let _ = buffer.SetCurrentLength(aac_bytes.len() as u32);
            let _ = sample.AddBuffer(&buffer);
            if mft.ProcessInput(0, &sample, 0).is_err() {
                return out;
            }
        }
        loop {
            let alloc_sample = if audio.aac_provides_samples {
                None
            } else {
                let Ok(s) = MFCreateSample() else { break };
                let Ok(b) = MFCreateMemoryBuffer(audio.aac_out_buf_size) else {
                    break;
                };
                if s.AddBuffer(&b).is_err() {
                    break;
                }
                Some(s)
            };
            let mut out_data = [MFT_OUTPUT_DATA_BUFFER {
                dwStreamID: 0,
                pSample: ManuallyDrop::new(alloc_sample),
                dwStatus: 0,
                pEvents: ManuallyDrop::new(None),
            }];
            let mut status = 0u32;
            let hr = mft.ProcessOutput(0, &mut out_data, &mut status);
            let produced = ManuallyDrop::take(&mut out_data[0].pSample);
            let _ = ManuallyDrop::take(&mut out_data[0].pEvents);
            match hr {
                Ok(()) => {
                    if let Some(s) = produced
                        && let Ok(buf) = s.ConvertToContiguousBuffer()
                    {
                        let mut raw = std::ptr::null_mut();
                        let mut len = 0u32;
                        if buf.Lock(&mut raw, None, Some(&mut len)).is_ok() {
                            if len > 0 {
                                out.push(std::slice::from_raw_parts(raw, len as usize).to_vec());
                            }
                            let _ = buf.Unlock();
                        }
                    }
                }
                Err(_) => break,
            }
        }
    }
    out
}

fn nv12_to_bgra(
    nv12: &[u8],
    width: usize,
    height: usize,
    stride: usize,
    aligned_height: usize,
) -> Vec<u8> {
    let stride = stride.max(width);
    let uv_offset = if nv12.len() >= stride * aligned_height + stride * (height / 2) {
        stride * aligned_height
    } else {
        stride * height
    };
    let mut out = vec![255u8; width * height * 4];
    if nv12.len() < uv_offset + stride * ((height + 1) / 2) {
        return out;
    }
    let uv_plane = &nv12[uv_offset..];
    for y in 0..height {
        let y_row = y * stride;
        let uv_row = (y / 2) * stride;
        for x in 0..width {
            let y_val = nv12[y_row + x] as i32;
            let uv_idx = uv_row + (x & !1);
            let u = uv_plane[uv_idx] as i32 - 128;
            let v = uv_plane[uv_idx + 1] as i32 - 128;
            let c = (y_val - 16).max(0) * 298;
            let r = ((c + 409 * v + 128) >> 8).clamp(0, 255) as u8;
            let g = ((c - 100 * u - 208 * v + 128) >> 8).clamp(0, 255) as u8;
            let b = ((c + 516 * u + 128) >> 8).clamp(0, 255) as u8;
            let dst = (y * width + x) * 4;
            out[dst] = b;
            out[dst + 1] = g;
            out[dst + 2] = r;
            out[dst + 3] = 255;
        }
    }
    out
}
