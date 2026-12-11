//! HarmonyOS hardware stream decoder for GPU `<video>` (`lx-stream://`).
//!
//! Creates an `OH_NativeImage`, exposes its surface ID to `lingxia-platform`'s existing
//! `OH_VideoDecoder` + `OH_AudioRenderer` / `OH_AudioDecoder` stream decoder, and latches
//! decoded frames into buffers Vulkan imports, through `lingxia-view-harmony`'s `imported::Frames`.

use super::StreamFrameSource;
use lingxia_error::Error;
use lingxia_media::bitstream::{Bitstream, sps_picture_size, strip_start_code};
use lingxia_media::stream_session::DecodedFrameObserver;
use lingxia_platform::traits::stream_decoder::{
    AudioFrame, AudioStreamConfig, NativeStreamDecoders, VideoFrame, VideoStreamConfig,
    VideoStreamDecoderHandle,
};
use lingxia_view_harmony::imported::{self, Frames};
use lingxia_view_harmony::lingxia_view::renderer::gpu::wgpu;
use lingxia_view_harmony::lingxia_view::renderer::render_thread;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const GL_TEXTURE_EXTERNAL_OES: u32 = 0x8D65;
/// Texture size until the stream's SPS (or its configured size) is known.
const FALLBACK_SIZE: [u16; 2] = [1280, 720];

#[repr(C)]
struct OHOnFrameAvailableListener {
    context: *mut c_void,
    on_frame_available: extern "C" fn(context: *mut c_void),
}

#[link(name = "native_image")]
unsafe extern "C" {
    fn OH_NativeImage_Create(texture_id: u32, texture_target: u32) -> *mut c_void;
    fn OH_NativeImage_GetSurfaceId(image: *mut c_void, surface_id: *mut u64) -> i32;
    fn OH_NativeImage_SetOnFrameAvailableListener(
        image: *mut c_void,
        listener: OHOnFrameAvailableListener,
    ) -> i32;
    fn OH_NativeImage_AttachContext(image: *mut c_void, texture_id: u32) -> i32;
    fn OH_NativeImage_DetachContext(image: *mut c_void) -> i32;
    fn OH_NativeImage_UpdateSurfaceImage(image: *mut c_void) -> i32;
    fn OH_NativeImage_GetTransformMatrixV2(image: *mut c_void, matrix: *mut f32) -> i32;
    fn OH_NativeImage_GetTimestamp(image: *mut c_void) -> i64;
    fn OH_NativeImage_Destroy(image: *mut *mut c_void);
}

struct FrameNotifyState {
    frames_ready: AtomicU32,
    /// Picture size of the decoded stream; `[0, 0]` until known.
    size: Mutex<[u16; 2]>,
    observer: Mutex<Option<DecodedFrameObserver>>,
}

impl FrameNotifyState {
    fn size(&self) -> [u16; 2] {
        *self.size.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn set_size(&self, size: [u16; 2]) {
        *self.size.lock().unwrap_or_else(|p| p.into_inner()) = size;
    }

    fn notify(&self, pts_ms: Option<u64>) {
        let [w, h] = self.size();
        if let Some(obs) = self
            .observer
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
        {
            obs.on_frame_decoded(w, h, pts_ms);
        }
    }
}

extern "C" fn on_frame_available(context: *mut c_void) {
    if !context.is_null() {
        let state = unsafe { &*(context as *const FrameNotifyState) };
        state.frames_ready.fetch_add(1, Ordering::Release);
        // The frame's own pts is only readable once latched; it is reported from `latch`.
        state.notify(None);
    }
}

struct NativeImageTarget<'a> {
    image: *mut c_void,
    state: &'a FrameNotifyState,
}

impl imported::Image for NativeImageTarget<'_> {
    fn attach(&mut self, external: u32) -> Result<(), String> {
        // Created with texture 0, OH_NativeImage starts attached; detach before binding `external`.
        unsafe { OH_NativeImage_DetachContext(self.image) };
        match unsafe { OH_NativeImage_AttachContext(self.image, external) } {
            0 => Ok(()),
            rc => Err(format!("VIDEO_DECODE: OH_NativeImage_AttachContext {rc}")),
        }
    }

    fn detach(&mut self) {
        unsafe { OH_NativeImage_DetachContext(self.image) };
    }

    fn latch(&mut self) -> Result<Option<[f32; 16]>, String> {
        let queued = self.state.frames_ready.swap(0, Ordering::AcqRel);
        let updated = (0..queued).fold(false, |acc, _| {
            let ok = unsafe { OH_NativeImage_UpdateSurfaceImage(self.image) } == 0;
            ok || acc
        });
        if !updated {
            return Ok(None);
        }
        // The surface buffer carries the decoder's output pts (µs) of the frame just latched.
        let pts_us = unsafe { OH_NativeImage_GetTimestamp(self.image) };
        let pts_ms = (pts_us > 0).then_some(pts_us as u64 / 1000);
        self.state.notify(pts_ms);
        let mut matrix = [0.0f32; 16];
        match unsafe { OH_NativeImage_GetTransformMatrixV2(self.image, matrix.as_mut_ptr()) } {
            0 => Ok(Some(matrix)),
            rc => Err(format!(
                "VIDEO_DECODE: OH_NativeImage_GetTransformMatrixV2 {rc}"
            )),
        }
    }
}

pub(crate) struct HarmonyStreamDecoder {
    component_id: String,
    image: *mut c_void,
    notify_raw: *mut FrameNotifyState,
    frames: Mutex<Frames>,
    bitstream: Mutex<Bitstream>,
    inner: Box<dyn VideoStreamDecoderHandle>,
    muted: AtomicBool,
    volume_bits: AtomicU32,
}

unsafe impl Send for HarmonyStreamDecoder {}
unsafe impl Sync for HarmonyStreamDecoder {}

pub(crate) fn create_decoder() -> Result<Arc<HarmonyStreamDecoder>, String> {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let component_id = format!("gpu-stream-{}", SEQ.fetch_add(1, Ordering::Relaxed));

    let image = unsafe { OH_NativeImage_Create(0, GL_TEXTURE_EXTERNAL_OES) };
    if image.is_null() {
        return Err("VIDEO_DECODE: OH_NativeImage_Create failed".into());
    }

    let mut surface_id: u64 = 0;
    let rc = unsafe { OH_NativeImage_GetSurfaceId(image, &mut surface_id) };
    if rc != 0 || surface_id == 0 {
        let mut img = image;
        unsafe { OH_NativeImage_Destroy(&mut img) };
        return Err(format!(
            "VIDEO_DECODE: OH_NativeImage_GetSurfaceId failed ({rc})"
        ));
    }

    let notify_raw = Box::into_raw(Box::new(FrameNotifyState {
        frames_ready: AtomicU32::new(0),
        size: Mutex::new([0, 0]),
        observer: Mutex::new(None),
    }));
    let listener = OHOnFrameAvailableListener {
        context: notify_raw as *mut c_void,
        on_frame_available,
    };
    let _ = unsafe { OH_NativeImage_SetOnFrameAvailableListener(image, listener) };

    let surface_id_str = surface_id.to_string();
    lingxia_platform::harmony::video_player::store_surface_id_only(&component_id, &surface_id_str);

    let platform = crate::runtime::platform().map_err(|e| {
        lingxia_platform::harmony::video_player::clear_surface_id(&component_id);
        let mut img = image;
        unsafe {
            OH_NativeImage_Destroy(&mut img);
            drop(Box::from_raw(notify_raw));
        }
        format!("VIDEO_DECODE: {e}")
    })?;
    let inner = platform.create_stream_decoder(&component_id).map_err(|e| {
        lingxia_platform::harmony::video_player::clear_surface_id(&component_id);
        let mut img = image;
        unsafe {
            OH_NativeImage_Destroy(&mut img);
            drop(Box::from_raw(notify_raw));
        }
        format!("VIDEO_DECODE: {e}")
    })?;

    Ok(Arc::new(HarmonyStreamDecoder {
        component_id,
        image,
        notify_raw,
        frames: Mutex::new(Frames::default()),
        bitstream: Mutex::new(Bitstream::default()),
        inner,
        muted: AtomicBool::new(false),
        volume_bits: AtomicU32::new(1.0f32.to_bits()),
    }))
}

impl HarmonyStreamDecoder {
    fn notify_state(&self) -> &FrameNotifyState {
        unsafe { &*self.notify_raw }
    }

    fn apply_gain(&self) {
        let gain = if self.muted.load(Ordering::Acquire) {
            0.0
        } else {
            f32::from_bits(self.volume_bits.load(Ordering::Acquire))
        };
        let _ =
            lingxia_platform::harmony::video_player::set_stream_volume(&self.component_id, gain);
    }
}

impl Drop for HarmonyStreamDecoder {
    fn drop(&mut self) {
        lingxia_platform::harmony::video_player::set_stream_decoder_error_hook(
            &self.component_id,
            None,
        );
        let _ = self.inner.stop();
        lingxia_platform::harmony::video_player::clear_surface_id(&self.component_id);
        let mut frames =
            std::mem::take(&mut *self.frames.lock().unwrap_or_else(|p| p.into_inner()));
        let image_addr = self.image as usize;
        let notify_addr = self.notify_raw as usize;
        self.image = std::ptr::null_mut();
        self.notify_raw = std::ptr::null_mut();
        if image_addr != 0 && notify_addr != 0 {
            render_thread::run(move || unsafe {
                let mut img = image_addr as *mut c_void;
                let state = Box::from_raw(notify_addr as *mut FrameNotifyState);
                frames.release(&mut NativeImageTarget {
                    image: img,
                    state: &state,
                });
                OH_NativeImage_Destroy(&mut img);
            });
        }
    }
}

impl StreamFrameSource for HarmonyStreamDecoder {
    fn bind_frame_observer(&self, observer: DecodedFrameObserver) {
        let on_error = observer.clone();
        lingxia_platform::harmony::video_player::set_stream_decoder_error_hook(
            &self.component_id,
            Some(Arc::new(move |message| on_error.on_decode_error(message))),
        );
        *self
            .notify_state()
            .observer
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = Some(observer);
    }

    fn has_new_frame(&self) -> bool {
        self.notify_state().frames_ready.load(Ordering::Acquire) > 0
            || self
                .frames
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .pending()
    }

    fn next_gpu_frame(
        &self,
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
    ) -> Result<Option<(wgpu::Texture, [u16; 2])>, String> {
        if !self.has_new_frame() {
            return Ok(None);
        }
        let state = self.notify_state();
        let [w, h] = match state.size() {
            [0, _] | [_, 0] => FALLBACK_SIZE,
            size => size,
        };
        let size = [u32::from(w), u32::from(h)];
        let mut target = NativeImageTarget {
            image: self.image,
            state,
        };
        let mut frames = self.frames.lock().unwrap_or_else(|p| p.into_inner());
        frames.next(device, &mut target, size)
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

impl VideoStreamDecoderHandle for HarmonyStreamDecoder {
    fn supports_soft_reset(&self) -> bool {
        self.inner.supports_soft_reset()
    }

    fn supports_in_place_hard_reset(&self) -> bool {
        self.inner.supports_in_place_hard_reset()
    }

    fn reset_stream(&self, hard: bool) -> Result<(), Error> {
        self.inner.reset_stream(hard)
    }

    fn configure_video(&self, config: VideoStreamConfig) -> Result<(), Error> {
        *self.bitstream.lock().unwrap_or_else(|p| p.into_inner()) = Bitstream::of(&config);
        let configured = match (config.width, config.height) {
            (Some(w), Some(h)) if w > 0 && h > 0 => Some([w, h]),
            _ => None,
        };
        let size = sps_picture_size(config.codec, strip_start_code(&config.sps)).or(configured);
        self.notify_state().set_size(size.unwrap_or([0, 0]));
        self.inner.configure_video(config)
    }

    fn configure_audio(&self, config: AudioStreamConfig) -> Result<(), Error> {
        let res = self.inner.configure_audio(config);
        self.apply_gain();
        res
    }

    fn push_video(&self, frame: VideoFrame) -> Result<(), Error> {
        // An in-band SPS, which can change the size, comes with a keyframe.
        if frame.keyframe {
            let bitstream = *self.bitstream.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(size) = bitstream.picture_size(&frame.data) {
                self.notify_state().set_size(size);
            }
        }
        self.inner.push_video(frame)
    }

    fn push_audio(&self, frame: AudioFrame) -> Result<(), Error> {
        self.inner.push_audio(frame)
    }

    fn stop(&self) -> Result<(), Error> {
        self.inner.stop()
    }
}
