//! Windows Media Foundation `IMFTransform` video + WASAPI PCM audio stream decoder for GPU
//! `<video>` (`lx-stream://`).
//!
//! Video: decodes H.264 (`CLSID_MSH264DecoderMFT`) and H.265/HEVC (a synchronous MFT from
//! `MFTEnumEx`; `VIDEO_DECODERS` when HEVC Video Extensions are not installed) into NV12, which
//! the GPU converts to BGRA in textures kept across frames.
//! Audio: AAC through `CLSID_MSAACDecMFT`, or PCM S16LE (G.711 is decoded in Rust), played
//! through a shared-mode WASAPI stream whose own volume carries mute and volume.

use super::StreamFrameSource;
use lingxia_error::Error;
use lingxia_media::bitstream::{AacFormat, sps_picture_size, strip_start_code};
use lingxia_media::stream_session::DecodedFrameObserver;
use lingxia_platform::traits::stream_decoder::{
    AudioCodec, AudioFrame, AudioStreamConfig, VideoCodec, VideoFormat, VideoFrame,
    VideoStreamConfig, VideoStreamDecoderHandle,
};
use lingxia_view_windows::lingxia_view::renderer::gpu::{create_texture, wgpu};
use std::mem::{ManuallyDrop, size_of};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioClient, IAudioRenderClient, IAudioStreamVolume,
    IMMDeviceEnumerator, MMDeviceEnumerator, WAVE_FORMAT_PCM, WAVEFORMATEX, eConsole, eRender,
};
use windows::Win32::Media::MediaFoundation::{
    CLSID_MSAACDecMFT, CLSID_MSH264DecoderMFT, IMFActivate, IMFMediaType, IMFSample, IMFTransform,
    MF_E_NOTACCEPTING, MF_E_TRANSFORM_NEED_MORE_INPUT, MF_E_TRANSFORM_STREAM_CHANGE,
    MF_LOW_LATENCY, MF_MT_AAC_PAYLOAD_TYPE, MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_NUM_CHANNELS,
    MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE,
    MF_MT_GEOMETRIC_APERTURE, MF_MT_MAJOR_TYPE, MF_MT_MINIMUM_DISPLAY_APERTURE, MF_MT_SUBTYPE,
    MF_MT_USER_DATA, MF_MT_YUV_MATRIX, MF_VERSION, MFAudioFormat_AAC, MFAudioFormat_PCM,
    MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample, MFMediaType_Audio, MFMediaType_Video,
    MFSTARTUP_FULL, MFStartup, MFT_CATEGORY_VIDEO_DECODER, MFT_ENUM_FLAG_LOCALMFT,
    MFT_ENUM_FLAG_SORTANDFILTER, MFT_ENUM_FLAG_SYNCMFT, MFT_ENUM_FLAG_UNTRUSTED_STOREMFT,
    MFT_MESSAGE_COMMAND_DRAIN, MFT_MESSAGE_COMMAND_FLUSH, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_OUTPUT_DATA_BUFFER, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
    MFT_REGISTER_TYPE_INFO, MFTEnumEx, MFVideoArea, MFVideoFormat_H264, MFVideoFormat_HEVC,
    MFVideoFormat_NV12, MFVideoTransferMatrix_BT709,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree,
};
use windows::core::GUID;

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

/// Media Foundation and WASAPI objects are free-threaded once the calling thread is in the MTA.
fn join_mta() {
    // SAFETY: joining the MTA has no preconditions; a thread already in it gets S_FALSE.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

/// One decoded picture as NV12 bytes, waiting for the render thread.
struct Nv12Frame {
    data: Vec<u8>,
    /// Bytes per row of both planes.
    stride: u32,
    /// Coded picture size: the luma plane's rows and columns.
    coded: [u32; 2],
    uv_offset: usize,
    /// The visible area in the coded picture: `[x, y, width, height]`.
    crop: [u32; 4],
    bt709: bool,
}

struct MftVideoState {
    mft: Option<IMFTransform>,
    codec: VideoCodec,
    format: VideoFormat,
    nal_length_size: usize,
    vps: Vec<u8>,
    sps: Vec<u8>,
    pps: Vec<u8>,
    coded: [u32; 2],
    crop: [u32; 4],
    default_stride: Option<u32>,
    bt709: bool,
    provides_samples: bool,
    awaiting_keyframe: bool,
    output_buf_size: u32,
    /// Output format changes since the decoder last gave a frame or asked for input.
    format_changes: u8,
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
            coded: [1280, 720],
            crop: [0, 0, 1280, 720],
            default_stride: None,
            bt709: true,
            provides_samples: false,
            awaiting_keyframe: true,
            output_buf_size: 1280 * 720 * 3 / 2,
            format_changes: 0,
        }
    }
}

impl MftVideoState {
    /// The output type's coded size, stride, visible area and colour matrix.
    unsafe fn refresh_output_geometry(&mut self, mft: &IMFTransform) {
        if let Ok(current) = unsafe { mft.GetOutputCurrentType(0) } {
            if let Ok(packed) = unsafe { current.GetUINT64(&MF_MT_FRAME_SIZE) } {
                let [w, h] = [(packed >> 32) as u32, packed as u32];
                if w > 0 && h > 0 {
                    self.coded = [w, h];
                }
            }
            let [w, h] = self.coded;
            self.default_stride = unsafe { current.GetUINT32(&MF_MT_DEFAULT_STRIDE) }
                .ok()
                .map(|v| (v as i32).unsigned_abs())
                .filter(|&s| s >= w);
            // A 1080p H.264 picture is coded 1088 high; the aperture is what is meant to be seen.
            self.crop = unsafe { aperture(&current, &MF_MT_MINIMUM_DISPLAY_APERTURE) }
                .or_else(|| unsafe { aperture(&current, &MF_MT_GEOMETRIC_APERTURE) })
                .filter(|&[x, y, cw, ch]| x + cw <= w && y + ch <= h)
                .or_else(|| self.sps_crop())
                .unwrap_or([0, 0, w, h]);
            self.bt709 = match unsafe { current.GetUINT32(&MF_MT_YUV_MATRIX) } {
                Ok(matrix) => matrix == MFVideoTransferMatrix_BT709.0 as u32,
                Err(_) => h >= 720,
            };
        }
        if let Ok(info) = unsafe { mft.GetOutputStreamInfo(0) } {
            self.provides_samples =
                (info.dwFlags & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32)) != 0;
            let [w, h] = self.coded;
            let min_nv12 = round16(w) * round16(h) * 3 / 2;
            self.output_buf_size = info.cbSize.max(min_nv12);
        }
    }

    /// The SPS's cropped size from the top-left, when the output type gives no aperture.
    fn sps_crop(&self) -> Option<[u32; 4]> {
        let [w, h] = sps_picture_size(self.codec, strip_start_code(&self.sps))?;
        let [w, h] = [u32::from(w), u32::from(h)];
        (w > 0 && h > 0 && w <= self.coded[0] && h <= self.coded[1]).then_some([0, 0, w, h])
    }

    /// Where the chroma plane starts in a contiguous NV12 buffer of `len` bytes, and its stride.
    fn layout(&self, len: usize) -> Option<(u32, usize)> {
        let [w, h] = self.coded;
        let fits = |stride: u32, rows: u32| {
            let luma = stride as usize * rows as usize;
            (luma + stride as usize * h.div_ceil(2) as usize <= len).then_some((stride, luma))
        };
        if let Some(stride) = self.default_stride {
            return fits(stride, round16(h)).or_else(|| fits(stride, h));
        }
        // No stride in the type: the buffer's length says which padding the decoder used.
        [h, round16(h)].into_iter().find_map(|rows| {
            let stride = (len * 2 / (rows as usize * 3)) as u32;
            (stride >= w && stride as usize * rows as usize * 3 / 2 == len)
                .then(|| fits(stride, rows))
                .flatten()
        })
    }
}

fn round16(v: u32) -> u32 {
    (v + 15) & !15
}

/// A video area attribute as `[x, y, width, height]`.
unsafe fn aperture(media_type: &IMFMediaType, key: &GUID) -> Option<[u32; 4]> {
    // SAFETY: `MFVideoArea` is plain data; the blob is copied into it whole or not at all.
    let mut area: MFVideoArea = unsafe { std::mem::zeroed() };
    let bytes = unsafe {
        std::slice::from_raw_parts_mut(
            (&mut area as *mut MFVideoArea).cast::<u8>(),
            size_of::<MFVideoArea>(),
        )
    };
    let mut size = 0u32;
    unsafe { media_type.GetBlob(key, bytes, Some(&mut size)) }.ok()?;
    let [x, y] = [area.OffsetX.value, area.OffsetY.value];
    let [w, h] = [area.Area.cx, area.Area.cy];
    (size as usize == size_of::<MFVideoArea>() && x >= 0 && y >= 0 && w > 0 && h > 0)
        .then_some([x as u32, y as u32, w as u32, h as u32])
}

/// A shared-mode WASAPI stream. Mute and volume live on the stream, so they reach audio
/// already queued; a pause drops what is queued.
struct AudioOut {
    client: IAudioClient,
    render: IAudioRenderClient,
    volume: IAudioStreamVolume,
    channels: u16,
    block_align: usize,
    buffer_frames: u32,
    running: bool,
}

/// How much audio the stream may queue ahead.
const AUDIO_BUFFER_HNS: i64 = 5_000_000;

impl AudioOut {
    fn open(sample_rate: u32, channels: u16, gain: f32) -> Result<Self, String> {
        join_mta();
        let block_align = channels * 2;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: channels,
            nSamplesPerSec: sample_rate,
            nAvgBytesPerSec: sample_rate * u32::from(block_align),
            nBlockAlign: block_align,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let fail = |what: &str, e: windows::core::Error| format!("VIDEO_DECODE: audio {what}: {e}");
        // SAFETY: COM creation and calls on interfaces this function owns.
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| fail("devices", e))?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(|e| fail("default output", e))?;
            let client: IAudioClient = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| fail("client", e))?;
            // The engine converts the stream's rate and channels to the device's mix format.
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                    AUDIO_BUFFER_HNS,
                    0,
                    &format,
                    None,
                )
                .map_err(|e| fail("format", e))?;
            let out = Self {
                buffer_frames: client.GetBufferSize().map_err(|e| fail("buffer", e))?,
                render: client.GetService().map_err(|e| fail("render", e))?,
                volume: client.GetService().map_err(|e| fail("volume", e))?,
                client,
                channels,
                block_align: usize::from(block_align),
                running: false,
            };
            out.set_gain(gain);
            Ok(out)
        }
    }

    /// Queues what fits of `pcm`; audio pushed faster than it plays is dropped.
    fn write(&mut self, pcm: &[u8]) {
        // SAFETY: the render buffer holds `frames` frames until released.
        unsafe {
            let Ok(padding) = self.client.GetCurrentPadding() else {
                return;
            };
            let free = self.buffer_frames.saturating_sub(padding) as usize;
            let frames = free.min(pcm.len() / self.block_align);
            if frames > 0
                && let Ok(target) = self.render.GetBuffer(frames as u32)
            {
                std::ptr::copy_nonoverlapping(pcm.as_ptr(), target, frames * self.block_align);
                let _ = self.render.ReleaseBuffer(frames as u32, 0);
            }
            if !self.running && padding as usize + frames > 0 {
                self.running = self.client.Start().is_ok();
            }
        }
    }

    fn discard(&mut self) {
        // SAFETY: plain calls on this stream's client.
        unsafe {
            let _ = self.client.Stop();
            let _ = self.client.Reset();
        }
        self.running = false;
    }

    fn set_gain(&self, gain: f32) {
        let volumes = vec![gain; usize::from(self.channels)];
        // SAFETY: one volume per channel of this stream.
        let _ = unsafe { self.volume.SetAllVolumes(&volumes) };
    }
}

impl Drop for AudioOut {
    fn drop(&mut self) {
        // SAFETY: stopping this stream's own client.
        let _ = unsafe { self.client.Stop() };
    }
}

struct AacDecoder {
    mft: IMFTransform,
    provides_samples: bool,
    out_buf_size: u32,
}

#[derive(Default)]
struct WaveAudioState {
    codec: Option<AudioCodec>,
    out: Option<AudioOut>,
    aac: Option<AacDecoder>,
    /// ADTS framing, and the `AudioSpecificConfig` raw AAC came with.
    adts: bool,
    asc: Vec<u8>,
}

unsafe impl Send for WaveAudioState {}

impl WaveAudioState {
    fn discard(&mut self) {
        if let Some(aac) = self.aac.as_ref() {
            // SAFETY: a message to this state's own decoder.
            let _ = unsafe { aac.mft.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0) };
        }
        if let Some(out) = self.out.as_mut() {
            out.discard();
        }
    }

    fn close(&mut self) {
        self.out = None;
        self.aac = None;
        self.codec = None;
    }

    /// Opens the AAC decoder and the output for `format`, at the PCM rate and channels the
    /// decoder gives (HE-AAC decodes at twice its core rate).
    fn open_aac(&mut self, format: AacFormat, gain: f32) -> Result<(), String> {
        join_mta();
        let fail = |what: &str, e: windows::core::Error| format!("VIDEO_DECODE: AAC {what}: {e}");
        // SAFETY: COM creation and calls on the transform made here.
        unsafe {
            let mft: IMFTransform =
                CoCreateInstance(&CLSID_MSAACDecMFT, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| fail("decoder", e))?;
            let input = MFCreateMediaType().map_err(|e| fail("type", e))?;
            let payload = u32::from(self.adts);
            let _ = input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio);
            let _ = input.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC);
            let _ = input.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, u32::from(format.channels));
            let _ = input.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, format.sample_rate);
            let _ = input.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, payload);
            // `HEAACWAVEINFO` past its `WAVEFORMATEX`: payload type, profile 0xFE (unspecified),
            // then the `AudioSpecificConfig` raw AAC needs.
            let mut user_data = vec![0u8; 12];
            user_data[0] = payload as u8;
            user_data[2] = 0xFE;
            if !self.adts {
                user_data.extend_from_slice(&self.asc);
            }
            let _ = input.SetBlob(&MF_MT_USER_DATA, &user_data);
            mft.SetInputType(0, &input, 0)
                .map_err(|e| fail("input type", e))?;
            let mut index = 0;
            let output = loop {
                let candidate = mft
                    .GetOutputAvailableType(0, index)
                    .map_err(|e| fail("PCM output", e))?;
                if candidate.GetGUID(&MF_MT_SUBTYPE).ok() == Some(MFAudioFormat_PCM)
                    && candidate.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE).ok() == Some(16)
                {
                    break candidate;
                }
                index += 1;
            };
            mft.SetOutputType(0, &output, 0)
                .map_err(|e| fail("output type", e))?;
            let rate = output
                .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
                .unwrap_or(format.sample_rate);
            let channels = output
                .GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)
                .map_or(u16::from(format.channels), |c| c as u16);
            let info = mft
                .GetOutputStreamInfo(0)
                .map_err(|e| fail("output info", e))?;
            let _ = mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0);
            let _ = mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0);
            self.out = match AudioOut::open(rate, channels, gain) {
                Ok(out) => Some(out),
                Err(error) => {
                    log::warn!(
                        "Windows pushed stream audio unavailable, playing video silently: {error}"
                    );
                    None
                }
            };
            self.aac = Some(AacDecoder {
                mft,
                provides_samples: (info.dwFlags & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32))
                    != 0,
                out_buf_size: info.cbSize.max(8192),
            });
        }
        Ok(())
    }
}

/// The GPU side: NV12 planes uploaded into textures that last, converted into one BGRA texture.
struct Nv12Converter {
    device: wgpu::Device,
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    params: wgpu::Buffer,
    /// Luma, chroma and output textures for the current sizes, with their bind group.
    textures: Option<Nv12Textures>,
}

struct Nv12Textures {
    coded: [u32; 2],
    size: [u32; 2],
    luma: wgpu::Texture,
    chroma: wgpu::Texture,
    output: wgpu::Texture,
    bindings: wgpu::BindGroup,
}

impl Nv12Converter {
    fn new(device: &wgpu::Device) -> Self {
        let plane = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("LingXia NV12 bindings"),
            entries: &[
                plane(0),
                plane(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(16),
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("LingXia NV12 layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("stream_windows_nv12.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("LingXia NV12 to BGRA"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Bgra8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("LingXia NV12 parameters"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            device: device.clone(),
            layout,
            pipeline,
            params,
            textures: None,
        }
    }

    fn ensure_textures(&mut self, coded: [u32; 2], size: [u32; 2]) {
        if self
            .textures
            .as_ref()
            .is_none_or(|t| t.coded != coded || t.size != size)
        {
            let texture = |label, [width, height]: [u32; 2], format, usage| {
                create_texture(
                    &self.device,
                    &wgpu::TextureDescriptor {
                        label: Some(label),
                        size: wgpu::Extent3d {
                            width,
                            height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    },
                )
            };
            let upload = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
            let luma = texture(
                "LingXia stream luma",
                coded,
                wgpu::TextureFormat::R8Unorm,
                upload,
            );
            let chroma = texture(
                "LingXia stream chroma",
                coded.map(|v| v.div_ceil(2)),
                wgpu::TextureFormat::Rg8Unorm,
                upload,
            );
            let output = texture(
                "LingXia Windows stream video frame",
                size,
                wgpu::TextureFormat::Bgra8Unorm,
                wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            );
            let luma_view = luma.create_view(&Default::default());
            let chroma_view = chroma.create_view(&Default::default());
            let bindings = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("LingXia NV12 planes"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&luma_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&chroma_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.params.as_entire_binding(),
                    },
                ],
            });
            self.textures = Some(Nv12Textures {
                coded,
                size,
                luma,
                chroma,
                output,
                bindings,
            });
        }
    }

    /// Converts `frame` into the output texture, which is rewritten each frame: wgpu orders the
    /// write after draws that read the last one.
    fn convert(&mut self, queue: &wgpu::Queue, frame: &Nv12Frame) -> wgpu::Texture {
        let [x, y, width, height] = frame.crop;
        let coded = frame.coded;
        let chroma_size = coded.map(|v| v.div_ceil(2));
        let mut params = [0u8; 16];
        params[0..4].copy_from_slice(&x.to_ne_bytes());
        params[4..8].copy_from_slice(&y.to_ne_bytes());
        params[8..12].copy_from_slice(&u32::from(frame.bt709).to_ne_bytes());
        queue.write_buffer(&self.params, 0, &params);
        self.ensure_textures(coded, [width, height]);
        let textures = self.textures.as_ref().expect("made above");
        let plane = |texture: &wgpu::Texture, data: &[u8], [w, h]: [u32; 2]| {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(frame.stride),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
        };
        plane(&textures.luma, &frame.data[..frame.uv_offset], coded);
        plane(
            &textures.chroma,
            &frame.data[frame.uv_offset..],
            chroma_size,
        );
        let target = textures.output.create_view(&Default::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("LingXia NV12 conversion"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("LingXia NV12 conversion pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &textures.bindings, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit([encoder.finish()]);
        textures.output.clone()
    }
}

pub(crate) struct WindowsStreamDecoder {
    video: Mutex<MftVideoState>,
    audio: Mutex<WaveAudioState>,
    latest: Mutex<Option<Nv12Frame>>,
    /// A frame's bytes back from the render thread, reused for the next one.
    spare: Mutex<Vec<u8>>,
    converter: Mutex<Option<Nv12Converter>>,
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
        spare: Mutex::new(Vec::new()),
        converter: Mutex::new(None),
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

impl WindowsStreamDecoder {
    fn gain(&self) -> f32 {
        if self.muted.load(Ordering::Acquire) {
            0.0
        } else {
            f32::from_bits(self.volume_bits.load(Ordering::Acquire))
        }
    }

    fn apply_gain(&self) {
        let gain = self.gain();
        if let Some(out) = self
            .audio
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .out
            .as_ref()
        {
            out.set_gain(gain);
        }
    }

    /// Takes every frame the decoder has ready. Stops at a failure, which it returns.
    fn drain(&self, video: &mut MftVideoState) -> Result<(), String> {
        loop {
            let Some(mft) = video.mft.clone() else {
                return Ok(());
            };
            // SAFETY: the output buffer and sample are released whatever the call returns.
            let (hr, produced) = unsafe {
                let sample = if video.provides_samples {
                    None
                } else {
                    let sample = MFCreateSample().map_err(|e| format!("VIDEO_DECODE: {e}"))?;
                    let buffer = MFCreateMemoryBuffer(video.output_buf_size)
                        .map_err(|e| format!("VIDEO_DECODE: {e}"))?;
                    sample
                        .AddBuffer(&buffer)
                        .map_err(|e| format!("VIDEO_DECODE: {e}"))?;
                    Some(sample)
                };
                let mut out = [MFT_OUTPUT_DATA_BUFFER {
                    dwStreamID: 0,
                    pSample: ManuallyDrop::new(sample),
                    dwStatus: 0,
                    pEvents: ManuallyDrop::new(None),
                }];
                let mut status = 0u32;
                let hr = mft.ProcessOutput(0, &mut out, &mut status);
                let produced = ManuallyDrop::take(&mut out[0].pSample);
                let _ = ManuallyDrop::take(&mut out[0].pEvents);
                (hr, produced)
            };
            match hr {
                Ok(()) => {
                    video.format_changes = 0;
                    if let Some(sample) = produced {
                        self.publish(video, &sample);
                    }
                }
                Err(err) if err.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                    video.format_changes += 1;
                    if video.format_changes > 1 {
                        return Err(
                            "VIDEO_DECODE: decoder changed its output format again without a frame"
                                .into(),
                        );
                    }
                    // SAFETY: renegotiating this decoder's own output.
                    unsafe {
                        negotiate_nv12_output(&mft).map_err(|e| e.to_string())?;
                        video.refresh_output_geometry(&mft);
                    }
                }
                Err(err) if err.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => {
                    video.format_changes = 0;
                    return Ok(());
                }
                Err(err) => return Err(format!("VIDEO_DECODE: ProcessOutput {err}")),
            }
        }
    }

    /// Hands a decoded picture to the render thread and reports it at its own time.
    fn publish(&self, video: &MftVideoState, sample: &IMFSample) {
        // SAFETY: the buffer's bytes are copied out while it is locked.
        let frame = unsafe {
            let Ok(buffer) = sample.ConvertToContiguousBuffer() else {
                return;
            };
            let mut raw = std::ptr::null_mut();
            let mut len = 0u32;
            if buffer.Lock(&mut raw, None, Some(&mut len)).is_err() {
                return;
            }
            let bytes = std::slice::from_raw_parts(raw, len as usize);
            let frame = video.layout(bytes.len()).map(|(stride, uv_offset)| {
                let mut data =
                    std::mem::take(&mut *self.spare.lock().unwrap_or_else(|p| p.into_inner()));
                data.clear();
                data.extend_from_slice(bytes);
                Nv12Frame {
                    data,
                    stride,
                    coded: video.coded,
                    uv_offset,
                    crop: video.crop,
                    bt709: video.bt709,
                }
            });
            let _ = buffer.Unlock();
            frame
        };
        let Some(frame) = frame else {
            return;
        };
        let [w, h] = [frame.crop[2], frame.crop[3]];
        let replaced = self
            .latest
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .replace(frame);
        self.has_new.store(true, Ordering::Release);
        if let Some(old) = replaced {
            *self.spare.lock().unwrap_or_else(|p| p.into_inner()) = old.data;
        }
        // SAFETY: a plain getter on a sample of this decoder.
        let pts_ms = unsafe { sample.GetSampleTime() }
            .ok()
            .filter(|&t| t >= 0)
            .map(|t| (t / 10_000) as u64);
        if let Some(observer) = self
            .observer
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
        {
            observer.on_frame_decoded(
                w.min(u32::from(u16::MAX)) as u16,
                h.min(u32::from(u16::MAX)) as u16,
                pts_ms,
            );
        }
    }

    fn report_error(&self, message: String) {
        if let Some(observer) = self
            .observer
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
        {
            observer.on_decode_error(message);
        }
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
            let mut latest = self.latest.lock().unwrap_or_else(|p| p.into_inner());
            self.has_new.store(false, Ordering::Release);
            latest.take()
        };
        let Some(frame) = frame else {
            return Ok(None);
        };
        let [_, _, width, height] = frame.crop;
        if width == 0 || height == 0 || width > u32::from(u16::MAX) || height > u32::from(u16::MAX)
        {
            return Ok(None);
        }
        let texture = {
            let mut converter = self.converter.lock().unwrap_or_else(|p| p.into_inner());
            if converter.as_ref().is_none_or(|c| c.device != *device) {
                *converter = Some(Nv12Converter::new(device));
            }
            converter
                .as_mut()
                .expect("made above")
                .convert(queue, &frame)
        };
        *self.spare.lock().unwrap_or_else(|p| p.into_inner()) = frame.data;
        Ok(Some((texture, [width as u16, height as u16])))
    }

    fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Release);
        self.apply_gain();
    }

    fn set_volume(&self, volume: f32) {
        self.volume_bits
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Release);
        self.apply_gain();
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
            video.format_changes = 0;
            if let Some(mft) = video.mft.as_ref() {
                // SAFETY: a message to this decoder.
                let _ = unsafe { mft.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0) };
            }
            if hard {
                video.mft = None;
                *self.latest.lock().unwrap_or_else(|p| p.into_inner()) = None;
                self.has_new.store(false, Ordering::Release);
            }
        }
        self.audio
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .discard();
        Ok(())
    }

    fn configure_video(&self, config: VideoStreamConfig) -> Result<(), Error> {
        join_mta();
        let mut video = self.video.lock().unwrap_or_else(|p| p.into_inner());
        video.mft = None;
        video.codec = config.codec;
        video.format = config.format;
        video.nal_length_size = config.nal_length_size.unwrap_or(4).clamp(1, 4) as usize;
        video.vps = with_start_code_if_nonempty(&config.vps);
        video.sps = with_start_code_if_nonempty(&config.sps);
        video.pps = with_start_code_if_nonempty(&config.pps);
        let size = [
            u32::from(config.width.unwrap_or(1280).max(16)),
            u32::from(config.height.unwrap_or(720).max(16)),
        ];
        video.coded = size;
        video.crop = [0, 0, size[0], size[1]];
        video.default_stride = None;
        video.awaiting_keyframe = true;
        video.format_changes = 0;

        // SAFETY: COM creation and calls on the transform made here.
        unsafe {
            let mft: IMFTransform = match config.codec {
                VideoCodec::H264 => {
                    CoCreateInstance(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER).map_err(
                        |e| Error::internal(format!("VIDEO_DECODERS: H.264 MFT unavailable: {e}")),
                    )?
                }
                VideoCodec::H265 => create_hevc_mft()?,
            };
            // A frame out per frame in, rather than held back for a reorder window.
            if let Ok(attributes) = mft.GetAttributes() {
                let _ = attributes.SetUINT32(&MF_LOW_LATENCY, 1);
            }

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
            let packed_size = (u64::from(size[0]) << 32) | u64::from(size[1]);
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
        let gain = self.gain();
        let mut audio = self.audio.lock().unwrap_or_else(|p| p.into_inner());
        audio.close();
        audio.codec = Some(config.codec);
        audio.adts = config.aac_is_adts;
        audio.asc = config.audio_specific_config.clone();
        let declared = |rate: u32, channels: u8| AacFormat {
            sample_rate: config.sample_rate.unwrap_or(rate),
            channels: config.channels.unwrap_or(channels).max(1),
        };
        match config.codec {
            AudioCodec::PcmS16le => {
                let format = declared(8000, 1);
                audio.out = match AudioOut::open(
                    format.sample_rate,
                    u16::from(format.channels),
                    gain,
                ) {
                    Ok(out) => Some(out),
                    Err(error) => {
                        log::warn!(
                            "Windows pushed stream audio unavailable, playing video silently: {error}"
                        );
                        None
                    }
                };
            }
            // The stream's own header wins over what the provider declared; ADTS without a
            // config opens at its first frame's header.
            AudioCodec::Aac => match AacFormat::from_asc(&config.audio_specific_config) {
                Some(format) => audio.open_aac(format, gain).map_err(Error::internal)?,
                None if config.aac_is_adts => {}
                None => {
                    let format = declared(44100, 2);
                    audio.open_aac(format, gain).map_err(Error::internal)?;
                }
            },
        }
        Ok(())
    }

    fn push_video(&self, frame: VideoFrame) -> Result<(), Error> {
        if frame.data.is_empty() {
            return Ok(());
        }
        join_mta();
        let mut video = self.video.lock().unwrap_or_else(|p| p.into_inner());
        let Some(mft) = video.mft.clone() else {
            return Ok(());
        };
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
        let sample = media_sample(&annex_b, Some(frame.pts_ms)).map_err(Error::internal)?;
        // SAFETY: input to this decoder; a refusal drains its output and retries once.
        let accepted = unsafe {
            match mft.ProcessInput(0, &sample, 0) {
                Err(err) if err.code() == MF_E_NOTACCEPTING => {
                    self.drain(&mut video).map_err(Error::internal)?;
                    mft.ProcessInput(0, &sample, 0)
                }
                other => other,
            }
        };
        accepted.map_err(|e| Error::internal(format!("VIDEO_DECODE: ProcessInput {e}")))?;
        video.awaiting_keyframe = false;
        self.drain(&mut video).map_err(Error::internal)
    }

    fn push_audio(&self, frame: AudioFrame) -> Result<(), Error> {
        if frame.data.is_empty() {
            return Ok(());
        }
        join_mta();
        let mut audio = self.audio.lock().unwrap_or_else(|p| p.into_inner());
        match audio.codec {
            Some(AudioCodec::PcmS16le) => {
                if let Some(out) = audio.out.as_mut() {
                    out.write(&frame.data);
                }
            }
            Some(AudioCodec::Aac) => {
                if audio.aac.is_none() {
                    let format = AacFormat::from_adts(&frame.data).ok_or_else(|| {
                        Error::internal("VIDEO_DECODE: AAC frame without a readable ADTS header")
                    })?;
                    audio
                        .open_aac(format, self.gain())
                        .map_err(Error::internal)?;
                }
                for pcm in decode_aac(&audio, &frame.data).map_err(Error::internal)? {
                    if let Some(out) = audio.out.as_mut() {
                        out.write(&pcm);
                    }
                }
            }
            None => {}
        }
        Ok(())
    }

    fn flush(&self) -> Result<(), Error> {
        self.audio
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .discard();
        Ok(())
    }

    fn end_of_stream(&self) -> Result<(), Error> {
        join_mta();
        let mut video = self.video.lock().unwrap_or_else(|p| p.into_inner());
        let Some(mft) = video.mft.clone() else {
            return Ok(());
        };
        // SAFETY: a message to this decoder; it then gives up what it holds until it needs input.
        let _ = unsafe { mft.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0) };
        if let Err(message) = self.drain(&mut video) {
            drop(video);
            self.report_error(message);
        }
        Ok(())
    }

    fn stop(&self) -> Result<(), Error> {
        self.video.lock().unwrap_or_else(|p| p.into_inner()).mft = None;
        self.audio.lock().unwrap_or_else(|p| p.into_inner()).close();
        Ok(())
    }
}

/// A sample holding a copy of `data`, at `pts_ms` when given.
fn media_sample(data: &[u8], pts_ms: Option<u64>) -> Result<IMFSample, String> {
    let fail = |e: windows::core::Error| format!("VIDEO_DECODE: {e}");
    // SAFETY: the buffer is `data.len()` bytes and written while locked.
    unsafe {
        let sample = MFCreateSample().map_err(fail)?;
        let buffer = MFCreateMemoryBuffer(data.len() as u32).map_err(fail)?;
        let mut ptr = std::ptr::null_mut();
        buffer.Lock(&mut ptr, None, None).map_err(fail)?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
        let _ = buffer.Unlock();
        buffer.SetCurrentLength(data.len() as u32).map_err(fail)?;
        sample.AddBuffer(&buffer).map_err(fail)?;
        if let Some(pts_ms) = pts_ms {
            let _ = sample.SetSampleTime(pts_ms as i64 * 10_000);
        }
        Ok(sample)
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

/// A synchronous, in-process HEVC decoder: an asynchronous hardware MFT needs the event model
/// this decoder does not run, and takes input it never decodes.
unsafe fn create_hevc_mft() -> Result<IMFTransform, Error> {
    let input_info = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_HEVC,
    };
    let mut activates: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;
    let unavailable = "VIDEO_DECODERS: HEVC decoder unavailable (install HEVC Video Extensions)";
    unsafe {
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_DECODER,
            // HEVC Video Extensions is a Store package: its decoder enumerates only with that flag.
            MFT_ENUM_FLAG_SYNCMFT
                | MFT_ENUM_FLAG_LOCALMFT
                | MFT_ENUM_FLAG_UNTRUSTED_STOREMFT
                | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&input_info),
            None,
            &mut activates,
            &mut count,
        )
        .map_err(|e| Error::internal(format!("{unavailable}: {e}")))?;
    }
    if count == 0 || activates.is_null() {
        if !activates.is_null() {
            unsafe { CoTaskMemFree(Some(activates.cast())) };
        }
        return Err(Error::internal(unavailable));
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

/// Decodes one AAC packet into PCM blocks; a decoder failure is returned.
fn decode_aac(audio: &WaveAudioState, aac_bytes: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let mut out = Vec::new();
    let Some(aac) = audio.aac.as_ref() else {
        return Ok(out);
    };
    let sample = media_sample(aac_bytes, None)?;
    // SAFETY: input to and output from this state's own decoder.
    unsafe {
        aac.mft
            .ProcessInput(0, &sample, 0)
            .map_err(|e| format!("VIDEO_DECODE: AAC ProcessInput {e}"))?;
        loop {
            let sample = if aac.provides_samples {
                None
            } else {
                let sample = MFCreateSample().map_err(|e| format!("VIDEO_DECODE: {e}"))?;
                let buffer = MFCreateMemoryBuffer(aac.out_buf_size)
                    .map_err(|e| format!("VIDEO_DECODE: {e}"))?;
                sample
                    .AddBuffer(&buffer)
                    .map_err(|e| format!("VIDEO_DECODE: {e}"))?;
                Some(sample)
            };
            let mut data = [MFT_OUTPUT_DATA_BUFFER {
                dwStreamID: 0,
                pSample: ManuallyDrop::new(sample),
                dwStatus: 0,
                pEvents: ManuallyDrop::new(None),
            }];
            let mut status = 0u32;
            let hr = aac.mft.ProcessOutput(0, &mut data, &mut status);
            let produced = ManuallyDrop::take(&mut data[0].pSample);
            let _ = ManuallyDrop::take(&mut data[0].pEvents);
            match hr {
                Ok(()) => {
                    if let Some(sample) = produced
                        && let Ok(buffer) = sample.ConvertToContiguousBuffer()
                    {
                        let mut raw = std::ptr::null_mut();
                        let mut len = 0u32;
                        if buffer.Lock(&mut raw, None, Some(&mut len)).is_ok() {
                            if len > 0 {
                                out.push(std::slice::from_raw_parts(raw, len as usize).to_vec());
                            }
                            let _ = buffer.Unlock();
                        }
                    }
                }
                Err(err) if err.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(out),
                Err(err) => return Err(format!("VIDEO_DECODE: AAC ProcessOutput {err}")),
            }
        }
    }
}
