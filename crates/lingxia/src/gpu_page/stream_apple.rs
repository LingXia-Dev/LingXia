//! Apple (iOS & macOS) hardware stream decoder for GPU `<video>` (`lx-stream://`).
//!
//! Video: `VTDecompressionSession` decodes H.264 / H.265 (Annex-B or AVCC) directly into
//! Metal-compatible BGRA8 `CVPixelBuffer`s, imported zero-copy via `MetalPixelBufferImporter`.
//! Audio: `AudioQueue` with a reusable buffer pool plays PCM S16LE (including G.711 decoded in
//! Rust) and AAC (raw ASC via `kAudioQueueProperty_MagicCookie` or multi-frame ADTS).

use super::StreamFrameSource;
use lingxia_error::Error;
use lingxia_media::stream_session::DecodedFrameObserver;
use lingxia_platform::traits::stream_decoder::{
    AudioCodec, AudioFrame, AudioStreamConfig, VideoCodec, VideoFormat, VideoFrame,
    VideoStreamConfig, VideoStreamDecoderHandle,
};
use lingxia_view_apple::lingxia_view::renderer::gpu::wgpu;
use lingxia_view_apple::lingxia_view::renderer::video::MetalPixelBufferImporter;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

const K_CV_PIXEL_FORMAT_32BGRA: i32 = 0x4247_5241; // 'BGRA'
const K_CF_NUMBER_SINT32_TYPE: isize = 3;
const K_VT_INVALID_SESSION_ERR: i32 = -12903;
const K_VT_DECODE_FRAME_ENABLE_ASYNC: u32 = 1 << 0;
const K_VT_DECODE_FRAME_ENABLE_TEMPORAL_PROCESSING: u32 = 1 << 3;
const K_VT_DECODE_INFO_FRAME_DROPPED: u32 = 1 << 1;
const K_CM_BLOCK_BUFFER_ASSURE_MEMORY_NOW: u32 = 1 << 0;
const MAX_CONSECUTIVE_VT_ERRORS: u8 = 8;

const K_AUDIO_FORMAT_LINEAR_PCM: u32 = 0x6C70_636D; // 'lpcm'
const K_AUDIO_FORMAT_MPEG4_AAC: u32 = 0x6161_6320; // 'aac '
const K_AUDIO_FORMAT_FLAG_IS_SIGNED_INTEGER: u32 = 1 << 2;
const K_AUDIO_FORMAT_FLAG_IS_PACKED: u32 = 1 << 3;
const K_AUDIO_QUEUE_PARAM_VOLUME: u32 = 1;
const K_AUDIO_QUEUE_PROPERTY_MAGIC_COOKIE: u32 = 0x6171_6D63; // 'aqmc'
const AUDIO_POOL_COUNT: usize = 64;
const AUDIO_POOL_BUF_BYTES: u32 = 16 * 1024;
const AUDIO_POOL_PKT_CAP: u32 = 32;

#[repr(C)]
#[derive(Copy, Clone)]
struct CMTime {
    value: i64,
    timescale: i32,
    flags: u32,
    epoch: i64,
}

impl CMTime {
    const INVALID: Self = Self {
        value: 0,
        timescale: 0,
        flags: 0,
        epoch: 0,
    };

    fn from_ms(ms: u64) -> Self {
        Self {
            value: ms as i64,
            timescale: 1000,
            flags: 1, // kCMTimeFlags_Valid
            epoch: 0,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct CMSampleTimingInfo {
    duration: CMTime,
    presentation_time_stamp: CMTime,
    decode_time_stamp: CMTime,
}

#[repr(C)]
struct VTDecompressionOutputCallbackRecord {
    decompression_output_callback: extern "C" fn(
        decompression_output_ref_con: *mut c_void,
        source_frame_ref_con: *mut c_void,
        status: i32,
        info_flags: u32,
        image_buffer: *mut c_void,
        presentation_time_stamp: CMTime,
        presentation_duration: CMTime,
    ),
    decompression_output_ref_con: *mut c_void,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct AudioStreamBasicDescription {
    sample_rate: f64,
    format_id: u32,
    format_flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels_per_frame: u32,
    bits_per_channel: u32,
    reserved: u32,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct AudioStreamPacketDescription {
    start_offset: i64,
    variable_frames_in_packet: u32,
    data_byte_size: u32,
}

#[repr(C)]
struct AudioQueueBuffer {
    audio_data_bytes_capacity: u32,
    audio_data: *mut u8,
    audio_data_byte_size: u32,
    user_data: *mut c_void,
    packet_description_capacity: u32,
    packet_descriptions: *mut AudioStreamPacketDescription,
    packet_description_count: u32,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: *const c_void;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFNumberCreate(
        allocator: *const c_void,
        the_type: isize,
        value_ptr: *const c_void,
    ) -> *const c_void;
    fn CFDictionaryCreate(
        allocator: *const c_void,
        keys: *const *const c_void,
        values: *const *const c_void,
        num_values: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> *const c_void;
    fn CFRelease(cf: *const c_void);
}

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    static kCVPixelBufferPixelFormatTypeKey: *const c_void;
    static kCVPixelBufferMetalCompatibilityKey: *const c_void;
    fn CVBufferRetain(buffer: *mut c_void) -> *mut c_void;
    fn CVBufferRelease(buffer: *mut c_void);
    fn CVPixelBufferGetWidth(buffer: *mut c_void) -> usize;
    fn CVPixelBufferGetHeight(buffer: *mut c_void) -> usize;
}

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMVideoFormatDescriptionCreateFromH264ParameterSets(
        allocator: *const c_void,
        parameter_set_count: usize,
        parameter_set_pointers: *const *const u8,
        parameter_set_sizes: *const usize,
        nal_unit_header_length: i32,
        format_description_out: *mut *mut c_void,
    ) -> i32;
    fn CMVideoFormatDescriptionCreateFromHEVCParameterSets(
        allocator: *const c_void,
        parameter_set_count: usize,
        parameter_set_pointers: *const *const u8,
        parameter_set_sizes: *const usize,
        nal_unit_header_length: i32,
        extensions: *const c_void,
        format_description_out: *mut *mut c_void,
    ) -> i32;
    fn CMBlockBufferCreateWithMemoryBlock(
        structure_allocator: *const c_void,
        memory_block: *mut c_void,
        block_length: usize,
        block_allocator: *const c_void,
        custom_block_source: *const c_void,
        offset_to_data: usize,
        data_length: usize,
        flags: u32,
        block_buffer_out: *mut *mut c_void,
    ) -> i32;
    fn CMBlockBufferReplaceDataBytes(
        source_bytes: *const c_void,
        destination_buffer: *mut c_void,
        offset_into_destination: usize,
        data_length: usize,
    ) -> i32;
    fn CMSampleBufferCreateReady(
        allocator: *const c_void,
        data_buffer: *mut c_void,
        format_description: *mut c_void,
        num_samples: isize,
        num_sample_timing_entries: isize,
        sample_timing_array: *const CMSampleTimingInfo,
        num_sample_size_entries: isize,
        sample_size_array: *const usize,
        sample_buffer_out: *mut *mut c_void,
    ) -> i32;
}

#[link(name = "VideoToolbox", kind = "framework")]
unsafe extern "C" {
    fn VTDecompressionSessionCreate(
        allocator: *const c_void,
        video_format_description: *mut c_void,
        video_decoder_specification: *const c_void,
        destination_image_buffer_attributes: *const c_void,
        output_callback: *const VTDecompressionOutputCallbackRecord,
        decompression_session_out: *mut *mut c_void,
    ) -> i32;
    fn VTDecompressionSessionDecodeFrame(
        session: *mut c_void,
        sample_buffer: *mut c_void,
        decode_flags: u32,
        source_frame_ref_con: *mut c_void,
        info_flags_out: *mut u32,
    ) -> i32;
    fn VTDecompressionSessionWaitForAsynchronousFrames(session: *mut c_void) -> i32;
    fn VTDecompressionSessionInvalidate(session: *mut c_void);
}

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioQueueNewOutput(
        in_format: *const AudioStreamBasicDescription,
        in_callback_proc: extern "C" fn(*mut c_void, *mut c_void, *mut AudioQueueBuffer),
        in_user_data: *mut c_void,
        in_callback_run_loop: *mut c_void,
        in_callback_run_loop_mode: *const c_void,
        in_flags: u32,
        out_aq: *mut *mut c_void,
    ) -> i32;
    fn AudioQueueAllocateBufferWithPacketDescriptions(
        in_aq: *mut c_void,
        in_buffer_byte_size: u32,
        in_number_packet_descriptions: u32,
        out_buffer: *mut *mut AudioQueueBuffer,
    ) -> i32;
    fn AudioQueueEnqueueBuffer(
        in_aq: *mut c_void,
        in_buffer: *mut AudioQueueBuffer,
        in_num_packet_descs: u32,
        in_packet_descs: *const AudioStreamPacketDescription,
    ) -> i32;
    fn AudioQueueSetProperty(
        in_aq: *mut c_void,
        in_id: u32,
        in_data: *const c_void,
        in_data_size: u32,
    ) -> i32;
    fn AudioQueueStart(in_aq: *mut c_void, in_start_time: *const c_void) -> i32;
    fn AudioQueueStop(in_aq: *mut c_void, in_immediate: u8) -> i32;
    fn AudioQueueReset(in_aq: *mut c_void) -> i32;
    fn AudioQueueDispose(in_aq: *mut c_void, in_immediate: u8) -> i32;
    fn AudioQueueSetParameter(in_aq: *mut c_void, in_param_id: u32, in_value: f32) -> i32;
}

/// Shared latest-frame slot written by the VideoToolbox callback and consumed on the render thread.
struct FrameSlot {
    pixel_buffer: Mutex<*mut c_void>,
    has_new: AtomicBool,
    observer: Mutex<Option<DecodedFrameObserver>>,
    /// Consecutive failures reported by the decode callback; reset on output and on a new epoch.
    async_errors: AtomicU8,
    error_reported: AtomicBool,
}

unsafe impl Send for FrameSlot {}
unsafe impl Sync for FrameSlot {}

impl FrameSlot {
    fn new() -> Self {
        Self {
            pixel_buffer: Mutex::new(ptr::null_mut()),
            has_new: AtomicBool::new(false),
            observer: Mutex::new(None),
            async_errors: AtomicU8::new(0),
            error_reported: AtomicBool::new(false),
        }
    }

    fn reset_errors(&self) {
        self.async_errors.store(0, Ordering::Release);
        self.error_reported.store(false, Ordering::Release);
    }

    fn note_decode_failure(&self, status: i32) {
        let count = self
            .async_errors
            .fetch_add(1, Ordering::AcqRel)
            .saturating_add(1);
        if count < MAX_CONSECUTIVE_VT_ERRORS || self.error_reported.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Some(obs) = self
            .observer
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
        {
            obs.on_decode_error(format!("VideoToolbox decode failed ({status})"));
        }
    }

    fn set_observer(&self, observer: DecodedFrameObserver) {
        *self.observer.lock().unwrap_or_else(|p| p.into_inner()) = Some(observer);
    }

    fn store(&self, pixel_buffer: *mut c_void, pts_ms: Option<u64>) {
        if pixel_buffer.is_null() {
            return;
        }
        self.async_errors.store(0, Ordering::Release);
        let width = unsafe { CVPixelBufferGetWidth(pixel_buffer) }.min(u16::MAX as usize) as u16;
        let height = unsafe { CVPixelBufferGetHeight(pixel_buffer) }.min(u16::MAX as usize) as u16;
        unsafe { CVBufferRetain(pixel_buffer) };
        let old = {
            let mut slot = self.pixel_buffer.lock().unwrap_or_else(|p| p.into_inner());
            let prev = *slot;
            *slot = pixel_buffer;
            self.has_new.store(true, Ordering::Release);
            prev
        };
        if !old.is_null() {
            unsafe { CVBufferRelease(old) };
        }
        if let Some(obs) = self
            .observer
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
        {
            obs.on_frame_decoded(width, height, pts_ms);
        }
    }

    fn take(&self) -> *mut c_void {
        let mut slot = self.pixel_buffer.lock().unwrap_or_else(|p| p.into_inner());
        let buf = *slot;
        *slot = ptr::null_mut();
        self.has_new.store(false, Ordering::Release);
        buf
    }

    fn clear(&self) {
        let buf = self.take();
        if !buf.is_null() {
            unsafe { CVBufferRelease(buf) };
        }
    }
}

impl Drop for FrameSlot {
    fn drop(&mut self) {
        self.clear();
    }
}

extern "C" fn vt_output_callback(
    ref_con: *mut c_void,
    _source_frame_ref_con: *mut c_void,
    status: i32,
    info_flags: u32,
    image_buffer: *mut c_void,
    pts: CMTime,
    _duration: CMTime,
) {
    if ref_con.is_null() {
        return;
    }
    let slot = unsafe { &*(ref_con as *const FrameSlot) };
    if status != 0 || image_buffer.is_null() {
        // A frame dropped without an error status (kVTDecodeInfo_FrameDropped) is not a failure.
        if status != 0 || info_flags & K_VT_DECODE_INFO_FRAME_DROPPED == 0 {
            slot.note_decode_failure(status);
        }
        return;
    }
    // `pts` is this output frame's own timestamp; temporal processing emits frames in
    // presentation order.
    let pts_ms = if (pts.flags & 1) != 0 && pts.timescale > 0 && pts.value >= 0 {
        Some((pts.value as u128 * 1000 / pts.timescale as u128) as u64)
    } else {
        None
    };
    slot.store(image_buffer, pts_ms);
}

struct AudioBufferPool {
    free: Mutex<VecDeque<*mut AudioQueueBuffer>>,
}

unsafe impl Send for AudioBufferPool {}
unsafe impl Sync for AudioBufferPool {}

extern "C" fn audio_queue_output_callback(
    user_data: *mut c_void,
    _aq: *mut c_void,
    buffer: *mut AudioQueueBuffer,
) {
    if user_data.is_null() || buffer.is_null() {
        return;
    }
    let pool = unsafe { &*(user_data as *const AudioBufferPool) };
    pool.free
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .push_back(buffer);
}

struct VideoState {
    codec: VideoCodec,
    format: VideoFormat,
    nal_length_size: usize,
    vps: Option<Vec<u8>>,
    sps: Option<Vec<u8>>,
    pps: Option<Vec<u8>>,
    format_desc: *mut c_void,
    session: *mut c_void,
    /// Retained `Arc::into_raw(slot)` owned by `session` until `VTDecompressionSessionInvalidate` completes.
    session_refcon: *const FrameSlot,
    awaiting_keyframe: bool,
    consecutive_errors: u8,
}

unsafe impl Send for VideoState {}

impl Default for VideoState {
    fn default() -> Self {
        Self {
            codec: VideoCodec::H264,
            format: VideoFormat::AnnexB,
            nal_length_size: 4,
            vps: None,
            sps: None,
            pps: None,
            format_desc: ptr::null_mut(),
            session: ptr::null_mut(),
            session_refcon: ptr::null(),
            awaiting_keyframe: true,
            consecutive_errors: 0,
        }
    }
}

impl VideoState {
    fn teardown_session(&mut self) {
        if !self.session.is_null() {
            unsafe {
                VTDecompressionSessionWaitForAsynchronousFrames(self.session);
                VTDecompressionSessionInvalidate(self.session);
                CFRelease(self.session);
            }
            self.session = ptr::null_mut();
        }
        // Safe to release the callback's strong reference only after VT session invalidation.
        if !self.session_refcon.is_null() {
            unsafe {
                drop(Arc::from_raw(self.session_refcon));
            }
            self.session_refcon = ptr::null();
        }
        if !self.format_desc.is_null() {
            unsafe { CFRelease(self.format_desc) };
            self.format_desc = ptr::null_mut();
        }
    }

    fn ensure_session(&mut self, slot: &Arc<FrameSlot>) -> Result<bool, Error> {
        if !self.session.is_null() && !self.format_desc.is_null() {
            return Ok(true);
        }
        let (Some(sps), Some(pps)) = (self.sps.as_ref(), self.pps.as_ref()) else {
            return Ok(false);
        };
        if sps.is_empty() || pps.is_empty() {
            return Ok(false);
        }
        let mut fmt_desc: *mut c_void = ptr::null_mut();
        let status = match self.codec {
            VideoCodec::H264 => {
                let ptrs = [sps.as_ptr(), pps.as_ptr()];
                let sizes = [sps.len(), pps.len()];
                unsafe {
                    CMVideoFormatDescriptionCreateFromH264ParameterSets(
                        ptr::null(),
                        2,
                        ptrs.as_ptr(),
                        sizes.as_ptr(),
                        4,
                        &mut fmt_desc,
                    )
                }
            }
            VideoCodec::H265 => {
                let Some(vps) = self.vps.as_ref().filter(|v| !v.is_empty()) else {
                    return Ok(false);
                };
                let ptrs = [vps.as_ptr(), sps.as_ptr(), pps.as_ptr()];
                let sizes = [vps.len(), sps.len(), pps.len()];
                unsafe {
                    CMVideoFormatDescriptionCreateFromHEVCParameterSets(
                        ptr::null(),
                        3,
                        ptrs.as_ptr(),
                        sizes.as_ptr(),
                        4,
                        ptr::null(),
                        &mut fmt_desc,
                    )
                }
            }
        };
        if status != 0 || fmt_desc.is_null() {
            return Err(Error::internal(format!(
                "VIDEO_DECODE: CMVideoFormatDescriptionCreate failed ({status})"
            )));
        }

        let pixel_format_num = unsafe {
            CFNumberCreate(
                ptr::null(),
                K_CF_NUMBER_SINT32_TYPE,
                (&K_CV_PIXEL_FORMAT_32BGRA as *const i32).cast(),
            )
        };
        let keys = unsafe {
            [
                kCVPixelBufferPixelFormatTypeKey,
                kCVPixelBufferMetalCompatibilityKey,
            ]
        };
        let values = unsafe { [pixel_format_num, kCFBooleanTrue] };
        let attrs = unsafe {
            CFDictionaryCreate(
                ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                2,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            )
        };
        unsafe { CFRelease(pixel_format_num) };

        let refcon_ptr = Arc::into_raw(Arc::clone(slot));
        let callback = VTDecompressionOutputCallbackRecord {
            decompression_output_callback: vt_output_callback,
            decompression_output_ref_con: refcon_ptr as *mut c_void,
        };
        let mut session: *mut c_void = ptr::null_mut();
        let status = unsafe {
            VTDecompressionSessionCreate(
                ptr::null(),
                fmt_desc,
                ptr::null(),
                attrs,
                &callback,
                &mut session,
            )
        };
        unsafe { CFRelease(attrs) };
        if status != 0 || session.is_null() {
            unsafe {
                drop(Arc::from_raw(refcon_ptr));
                CFRelease(fmt_desc);
            }
            return Err(Error::internal(format!(
                "VIDEO_DECODE: VTDecompressionSessionCreate failed ({status})"
            )));
        }
        self.format_desc = fmt_desc;
        self.session = session;
        self.session_refcon = refcon_ptr;
        self.consecutive_errors = 0;
        Ok(true)
    }
}

impl Drop for VideoState {
    fn drop(&mut self) {
        self.teardown_session();
    }
}

struct AudioState {
    queue: *mut c_void,
    pool_refcon: *const AudioBufferPool,
    codec: AudioCodec,
    aac_is_adts: bool,
    cookie_installed: bool,
    started: bool,
}

unsafe impl Send for AudioState {}

impl Default for AudioState {
    fn default() -> Self {
        Self {
            queue: ptr::null_mut(),
            pool_refcon: ptr::null(),
            codec: AudioCodec::PcmS16le,
            aac_is_adts: false,
            cookie_installed: false,
            started: false,
        }
    }
}

impl AudioState {
    fn install_magic_cookie(&mut self, asc: &[u8]) {
        if self.queue.is_null() || self.cookie_installed || asc.is_empty() {
            return;
        }
        let cookie = build_esds_magic_cookie(asc);
        let status = unsafe {
            AudioQueueSetProperty(
                self.queue,
                K_AUDIO_QUEUE_PROPERTY_MAGIC_COOKIE,
                cookie.as_ptr().cast(),
                cookie.len() as u32,
            )
        };
        if status == 0 {
            self.cookie_installed = true;
        } else {
            log::debug!("AudioQueueSetProperty(MagicCookie) returned {status}");
        }
    }

    fn teardown(&mut self) {
        if !self.queue.is_null() {
            unsafe {
                AudioQueueStop(self.queue, 1);
                // AudioQueueDispose synchronously finishes callbacks and frees all pool buffers.
                AudioQueueDispose(self.queue, 1);
            }
            self.queue = ptr::null_mut();
            self.cookie_installed = false;
            self.started = false;
        }
        if !self.pool_refcon.is_null() {
            unsafe {
                drop(Arc::from_raw(self.pool_refcon));
            }
            self.pool_refcon = ptr::null();
        }
    }

    fn apply_gain(&self, muted: bool, volume: f32) {
        if !self.queue.is_null() {
            let gain = if muted { 0.0 } else { volume.clamp(0.0, 1.0) };
            unsafe { AudioQueueSetParameter(self.queue, K_AUDIO_QUEUE_PARAM_VOLUME, gain) };
        }
    }
}

impl Drop for AudioState {
    fn drop(&mut self) {
        self.teardown();
    }
}

pub(crate) struct AppleStreamDecoder {
    video: Mutex<VideoState>,
    audio: Mutex<AudioState>,
    importer: Mutex<MetalPixelBufferImporter>,
    slot: Arc<FrameSlot>,
    muted: AtomicBool,
    volume_bits: AtomicU32,
}

pub(crate) fn create_decoder() -> Result<Arc<AppleStreamDecoder>, String> {
    Ok(Arc::new(AppleStreamDecoder {
        video: Mutex::new(VideoState::default()),
        audio: Mutex::new(AudioState::default()),
        importer: Mutex::new(MetalPixelBufferImporter::new()),
        slot: Arc::new(FrameSlot::new()),
        muted: AtomicBool::new(false),
        volume_bits: AtomicU32::new(1.0f32.to_bits()),
    }))
}

impl Drop for AppleStreamDecoder {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

impl AppleStreamDecoder {
    fn effective_volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Acquire))
    }
}

impl StreamFrameSource for AppleStreamDecoder {
    fn bind_frame_observer(&self, observer: DecodedFrameObserver) {
        self.slot.set_observer(observer);
    }

    fn has_new_frame(&self) -> bool {
        self.slot.has_new.load(Ordering::Acquire)
    }

    fn next_gpu_frame(
        &self,
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
    ) -> Result<Option<(wgpu::Texture, [u16; 2])>, String> {
        let buffer = self.slot.take();
        if buffer.is_null() {
            return Ok(None);
        }
        let mut importer = self.importer.lock().unwrap_or_else(|p| p.into_inner());
        let result = unsafe { importer.import(device, buffer) };
        unsafe { CVBufferRelease(buffer) };
        result.map(Some)
    }

    fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Release);
        let audio = self.audio.lock().unwrap_or_else(|p| p.into_inner());
        audio.apply_gain(muted, self.effective_volume());
    }

    fn set_volume(&self, volume: f32) {
        let clamped = volume.clamp(0.0, 1.0);
        self.volume_bits.store(clamped.to_bits(), Ordering::Release);
        let audio = self.audio.lock().unwrap_or_else(|p| p.into_inner());
        audio.apply_gain(self.muted.load(Ordering::Acquire), clamped);
    }

    fn muted(&self) -> bool {
        self.muted.load(Ordering::Acquire)
    }

    fn volume(&self) -> f32 {
        self.effective_volume()
    }
}

impl VideoStreamDecoderHandle for AppleStreamDecoder {
    fn supports_soft_reset(&self) -> bool {
        true
    }

    fn supports_in_place_hard_reset(&self) -> bool {
        true
    }

    fn reset_stream(&self, hard: bool) -> Result<(), Error> {
        {
            let mut video = self.video.lock().unwrap_or_else(|p| p.into_inner());
            video.awaiting_keyframe = true;
            video.consecutive_errors = 0;
            if hard {
                video.teardown_session();
            } else if !video.session.is_null() {
                unsafe { VTDecompressionSessionWaitForAsynchronousFrames(video.session) };
            }
        }
        // After the drain: failures of frames still in flight belong to the old epoch.
        self.slot.reset_errors();
        {
            let audio = self.audio.lock().unwrap_or_else(|p| p.into_inner());
            if !audio.queue.is_null() {
                unsafe { AudioQueueReset(audio.queue) };
            }
        }
        if hard {
            self.slot.clear();
        }
        Ok(())
    }

    fn configure_video(&self, config: VideoStreamConfig) -> Result<(), Error> {
        let mut video = self.video.lock().unwrap_or_else(|p| p.into_inner());
        video.teardown_session();
        video.codec = config.codec;
        video.format = config.format;
        video.nal_length_size = config.nal_length_size.unwrap_or(4).clamp(1, 4) as usize;
        video.vps = strip_optional_param_set(&config.vps);
        video.sps = strip_optional_param_set(&config.sps);
        video.pps = strip_optional_param_set(&config.pps);
        video.awaiting_keyframe = true;
        video.consecutive_errors = 0;
        self.slot.reset_errors();
        let _ = video.ensure_session(&self.slot)?;
        Ok(())
    }

    fn configure_audio(&self, config: AudioStreamConfig) -> Result<(), Error> {
        let mut audio = self.audio.lock().unwrap_or_else(|p| p.into_inner());
        audio.teardown();
        audio.codec = config.codec;
        audio.aac_is_adts = config.aac_is_adts;
        let channels = u32::from(config.channels.unwrap_or(1).max(1));
        let sample_rate = f64::from(config.sample_rate.unwrap_or(8000).max(8000));
        let asbd = match config.codec {
            AudioCodec::PcmS16le => AudioStreamBasicDescription {
                sample_rate,
                format_id: K_AUDIO_FORMAT_LINEAR_PCM,
                format_flags: K_AUDIO_FORMAT_FLAG_IS_SIGNED_INTEGER | K_AUDIO_FORMAT_FLAG_IS_PACKED,
                bytes_per_packet: channels * 2,
                frames_per_packet: 1,
                bytes_per_frame: channels * 2,
                channels_per_frame: channels,
                bits_per_channel: 16,
                reserved: 0,
            },
            AudioCodec::Aac => AudioStreamBasicDescription {
                sample_rate,
                format_id: K_AUDIO_FORMAT_MPEG4_AAC,
                format_flags: 0,
                bytes_per_packet: 0,
                frames_per_packet: 1024,
                bytes_per_frame: 0,
                channels_per_frame: channels,
                bits_per_channel: 0,
                reserved: 0,
            },
        };
        let pool = Arc::new(AudioBufferPool {
            free: Mutex::new(VecDeque::with_capacity(AUDIO_POOL_COUNT)),
        });
        let pool_ptr = Arc::into_raw(Arc::clone(&pool));
        let mut queue: *mut c_void = ptr::null_mut();
        let status = unsafe {
            AudioQueueNewOutput(
                &asbd,
                audio_queue_output_callback,
                pool_ptr as *mut c_void,
                ptr::null_mut(),
                ptr::null(),
                0,
                &mut queue,
            )
        };
        if status != 0 || queue.is_null() {
            unsafe { drop(Arc::from_raw(pool_ptr)) };
            return Err(Error::internal(format!(
                "VIDEO_DECODE: AudioQueueNewOutput failed ({status})"
            )));
        }

        let pkt_cap = if config.codec == AudioCodec::Aac {
            AUDIO_POOL_PKT_CAP
        } else {
            0
        };
        {
            let mut free = pool.free.lock().unwrap_or_else(|p| p.into_inner());
            for _ in 0..AUDIO_POOL_COUNT {
                let mut buf: *mut AudioQueueBuffer = ptr::null_mut();
                let rc = unsafe {
                    AudioQueueAllocateBufferWithPacketDescriptions(
                        queue,
                        AUDIO_POOL_BUF_BYTES,
                        pkt_cap,
                        &mut buf,
                    )
                };
                if rc == 0 && !buf.is_null() {
                    free.push_back(buf);
                }
            }
        }

        audio.queue = queue;
        audio.pool_refcon = pool_ptr;
        if config.codec == AudioCodec::Aac && !config.audio_specific_config.is_empty() {
            audio.install_magic_cookie(&config.audio_specific_config);
        }
        audio.apply_gain(self.muted.load(Ordering::Acquire), self.effective_volume());
        Ok(())
    }

    fn push_video(&self, frame: VideoFrame) -> Result<(), Error> {
        if frame.data.is_empty() {
            return Ok(());
        }
        let mut video = self.video.lock().unwrap_or_else(|p| p.into_inner());
        let mut avcc_payload = Vec::with_capacity(frame.data.len() + 16);
        let mut params_changed = false;
        let mut is_keyframe = frame.keyframe;

        let nals: Vec<&[u8]> = match video.format {
            VideoFormat::AnnexB => split_annex_b(&frame.data),
            VideoFormat::Avcc => split_avcc(&frame.data, video.nal_length_size),
        };

        for nal in nals {
            if nal.is_empty() {
                continue;
            }
            match video.codec {
                VideoCodec::H264 => {
                    let nal_type = nal[0] & 0x1F;
                    match nal_type {
                        7 => {
                            if video.sps.as_deref() != Some(nal) {
                                video.sps = Some(nal.to_vec());
                                params_changed = true;
                            }
                            continue;
                        }
                        8 => {
                            if video.pps.as_deref() != Some(nal) {
                                video.pps = Some(nal.to_vec());
                                params_changed = true;
                            }
                            continue;
                        }
                        5 => is_keyframe = true,
                        _ => {}
                    }
                }
                VideoCodec::H265 => {
                    let nal_type = (nal[0] >> 1) & 0x3F;
                    match nal_type {
                        32 => {
                            if video.vps.as_deref() != Some(nal) {
                                video.vps = Some(nal.to_vec());
                                params_changed = true;
                            }
                            continue;
                        }
                        33 => {
                            if video.sps.as_deref() != Some(nal) {
                                video.sps = Some(nal.to_vec());
                                params_changed = true;
                            }
                            continue;
                        }
                        34 => {
                            if video.pps.as_deref() != Some(nal) {
                                video.pps = Some(nal.to_vec());
                                params_changed = true;
                            }
                            continue;
                        }
                        19..=21 => is_keyframe = true,
                        _ => {}
                    }
                }
            }
            avcc_payload.extend_from_slice(&(nal.len() as u32).to_be_bytes());
            avcc_payload.extend_from_slice(nal);
        }

        if params_changed {
            video.teardown_session();
            video.awaiting_keyframe = true;
        }
        if avcc_payload.is_empty() {
            return Ok(());
        }
        if video.awaiting_keyframe {
            if !is_keyframe {
                return Ok(());
            }
            video.awaiting_keyframe = false;
        }
        if !video.ensure_session(&self.slot)? {
            return Ok(());
        }

        let decode_once = |session: *mut c_void, fmt_desc: *mut c_void| -> i32 {
            let mut block_buf: *mut c_void = ptr::null_mut();
            let status = unsafe {
                CMBlockBufferCreateWithMemoryBlock(
                    ptr::null(),
                    ptr::null_mut(),
                    avcc_payload.len(),
                    ptr::null(),
                    ptr::null(),
                    0,
                    avcc_payload.len(),
                    K_CM_BLOCK_BUFFER_ASSURE_MEMORY_NOW,
                    &mut block_buf,
                )
            };
            if status != 0 || block_buf.is_null() {
                return status;
            }
            let status = unsafe {
                CMBlockBufferReplaceDataBytes(
                    avcc_payload.as_ptr().cast(),
                    block_buf,
                    0,
                    avcc_payload.len(),
                )
            };
            if status != 0 {
                unsafe { CFRelease(block_buf) };
                return status;
            }
            let timing = CMSampleTimingInfo {
                duration: CMTime::INVALID,
                presentation_time_stamp: CMTime::from_ms(frame.pts_ms),
                decode_time_stamp: CMTime::from_ms(frame.dts_ms),
            };
            let sample_size = avcc_payload.len();
            let mut sample_buf: *mut c_void = ptr::null_mut();
            let status = unsafe {
                CMSampleBufferCreateReady(
                    ptr::null(),
                    block_buf,
                    fmt_desc,
                    1,
                    1,
                    &timing,
                    1,
                    &sample_size,
                    &mut sample_buf,
                )
            };
            unsafe { CFRelease(block_buf) };
            if status != 0 || sample_buf.is_null() {
                return status;
            }
            let mut info_flags: u32 = 0;
            let status = unsafe {
                VTDecompressionSessionDecodeFrame(
                    session,
                    sample_buf,
                    K_VT_DECODE_FRAME_ENABLE_ASYNC | K_VT_DECODE_FRAME_ENABLE_TEMPORAL_PROCESSING,
                    ptr::null_mut(),
                    &mut info_flags,
                )
            };
            unsafe { CFRelease(sample_buf) };
            status
        };

        let mut status = decode_once(video.session, video.format_desc);
        if status == K_VT_INVALID_SESSION_ERR {
            // iOS invalidates hardware VT sessions across background transitions; rebuild once.
            video.teardown_session();
            if video.ensure_session(&self.slot)? {
                status = decode_once(video.session, video.format_desc);
            }
        }
        if status != 0 {
            video.consecutive_errors = video.consecutive_errors.saturating_add(1);
            video.awaiting_keyframe = true;
            if video.consecutive_errors >= MAX_CONSECUTIVE_VT_ERRORS {
                return Err(Error::internal(format!(
                    "VIDEO_DECODE: VTDecompressionSessionDecodeFrame failed ({status})"
                )));
            }
        } else {
            video.consecutive_errors = 0;
        }
        Ok(())
    }

    fn push_audio(&self, frame: AudioFrame) -> Result<(), Error> {
        if frame.data.is_empty() {
            return Ok(());
        }
        let mut audio = self.audio.lock().unwrap_or_else(|p| p.into_inner());
        if audio.queue.is_null() || audio.pool_refcon.is_null() {
            return Ok(());
        }
        let pool = unsafe { &*audio.pool_refcon };

        match audio.codec {
            AudioCodec::PcmS16le => {
                for chunk in frame.data.chunks(AUDIO_POOL_BUF_BYTES as usize) {
                    let Some(buf) = pool
                        .free
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .pop_front()
                    else {
                        break;
                    };
                    unsafe {
                        ptr::copy_nonoverlapping(chunk.as_ptr(), (*buf).audio_data, chunk.len());
                        (*buf).audio_data_byte_size = chunk.len() as u32;
                        (*buf).packet_description_count = 0;
                    }
                    let rc = unsafe { AudioQueueEnqueueBuffer(audio.queue, buf, 0, ptr::null()) };
                    if rc != 0 {
                        pool.free
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .push_front(buf);
                        break;
                    }
                }
            }
            AudioCodec::Aac => {
                if !audio.cookie_installed
                    && audio.aac_is_adts
                    && let Some(asc) = extract_asc_from_adts(&frame.data)
                {
                    audio.install_magic_cookie(&asc);
                }
                let pool = unsafe { &*audio.pool_refcon };
                let packets: Vec<&[u8]> = if audio.aac_is_adts {
                    split_adts_frames(&frame.data)
                } else {
                    vec![&frame.data[..]]
                };
                for pkt in packets {
                    if pkt.is_empty() || pkt.len() > AUDIO_POOL_BUF_BYTES as usize {
                        continue;
                    }
                    let Some(buf) = pool
                        .free
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .pop_front()
                    else {
                        break;
                    };
                    let desc = AudioStreamPacketDescription {
                        start_offset: 0,
                        variable_frames_in_packet: 0,
                        data_byte_size: pkt.len() as u32,
                    };
                    unsafe {
                        ptr::copy_nonoverlapping(pkt.as_ptr(), (*buf).audio_data, pkt.len());
                        (*buf).audio_data_byte_size = pkt.len() as u32;
                        if !(*buf).packet_descriptions.is_null()
                            && (*buf).packet_description_capacity >= 1
                        {
                            *(*buf).packet_descriptions = desc;
                            (*buf).packet_description_count = 1;
                        }
                    }
                    let rc = unsafe { AudioQueueEnqueueBuffer(audio.queue, buf, 1, &desc) };
                    if rc != 0 {
                        pool.free
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .push_front(buf);
                        break;
                    }
                }
            }
        }

        if !audio.started {
            let status = unsafe { AudioQueueStart(audio.queue, ptr::null()) };
            if status == 0 {
                audio.started = true;
            }
        }
        Ok(())
    }

    fn stop(&self) -> Result<(), Error> {
        {
            let mut video = self.video.lock().unwrap_or_else(|p| p.into_inner());
            video.teardown_session();
        }
        {
            let mut audio = self.audio.lock().unwrap_or_else(|p| p.into_inner());
            audio.teardown();
        }
        Ok(())
    }
}

/// Strips any leading Annex-B start code (`00 00 01` or `00 00 00 01`) from a parameter set.
fn strip_optional_param_set(raw: &[u8]) -> Option<Vec<u8>> {
    if raw.is_empty() {
        return None;
    }
    let stripped = if let Some(rest) = raw.strip_prefix(&[0, 0, 0, 1]) {
        rest
    } else if let Some(rest) = raw.strip_prefix(&[0, 0, 1]) {
        rest
    } else {
        raw
    };
    (!stripped.is_empty()).then(|| stripped.to_vec())
}

/// Splits an Annex-B byte stream into individual NAL slices (without start codes).
fn split_annex_b(data: &[u8]) -> Vec<&[u8]> {
    let mut nals = Vec::new();
    let len = data.len();
    let mut i = 0;
    let mut nal_start: Option<usize> = None;
    while i + 2 < len {
        let sc_len = if data[i] == 0 && data[i + 1] == 0 {
            if data[i + 2] == 1 {
                Some(3)
            } else if i + 3 < len && data[i + 2] == 0 && data[i + 3] == 1 {
                Some(4)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(sc) = sc_len {
            if let Some(start) = nal_start
                && start < i
            {
                nals.push(&data[start..i]);
            }
            i += sc;
            nal_start = Some(i);
        } else {
            i += 1;
        }
    }
    if let Some(start) = nal_start {
        if start < len {
            nals.push(&data[start..len]);
        }
    } else if !data.is_empty() {
        nals.push(data);
    }
    nals
}

/// Splits length-prefixed AVCC/HVCC packets into individual NAL slices.
fn split_avcc(data: &[u8], len_size: usize) -> Vec<&[u8]> {
    let mut nals = Vec::new();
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
        nals.push(&data[pos..pos + nal_len]);
        pos += nal_len;
    }
    nals
}

/// Splits one or more concatenated ADTS AAC frames into raw AAC payloads (stripping 7/9-byte ADTS headers).
fn split_adts_frames(data: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos + 7 <= data.len() {
        if data[pos] != 0xFF || (data[pos + 1] & 0xF0) != 0xF0 {
            if pos == 0 {
                out.push(data);
            }
            break;
        }
        let protection_absent = (data[pos + 1] & 0x01) != 0;
        let header_len = if protection_absent { 7 } else { 9 };
        let frame_len = (((data[pos + 3] & 0x03) as usize) << 11)
            | ((data[pos + 4] as usize) << 3)
            | (((data[pos + 5] >> 5) & 0x07) as usize);
        if frame_len <= header_len || pos + frame_len > data.len() {
            if pos + header_len < data.len() {
                out.push(&data[pos + header_len..]);
            }
            break;
        }
        out.push(&data[pos + header_len..pos + frame_len]);
        pos += frame_len;
    }
    out
}

/// Extracts a 2-byte ISO 14496-3 `AudioSpecificConfig` from the first 7-byte ADTS header.
fn extract_asc_from_adts(data: &[u8]) -> Option<[u8; 2]> {
    if data.len() < 7 || data[0] != 0xFF || (data[1] & 0xF0) != 0xF0 {
        return None;
    }
    let audio_object_type = ((data[2] >> 6) & 0x03) + 1;
    let freq_idx = (data[2] >> 2) & 0x0F;
    if freq_idx == 0x0F {
        return None;
    }
    let chan_cfg = ((data[2] & 0x01) << 2) | ((data[3] >> 6) & 0x03);
    let b0 = (audio_object_type << 3) | (freq_idx >> 1);
    let b1 = ((freq_idx & 0x01) << 7) | (chan_cfg << 3);
    Some([b0, b1])
}

/// Wraps a bare `AudioSpecificConfig` (e.g. `[0x12, 0x10]`) in an MPEG-4 `esds` descriptor
/// as expected by CoreAudio `kAudioQueueProperty_MagicCookie` for `kAudioFormatMPEG4AAC`.
fn build_esds_magic_cookie(asc: &[u8]) -> Vec<u8> {
    // If caller already supplied an esds box or ES_Descriptor tag (0x03), pass through unchanged.
    if asc.len() > 8 && (asc[0] == 0x03 || &asc[4..8] == b"esds") {
        return asc.to_vec();
    }
    let dsi_len = asc.len();
    let dcd_len = 13 + 2 + dsi_len;
    let esd_len = 3 + 2 + dcd_len + 3;
    let mut out = Vec::with_capacity(2 + esd_len);
    // ES_Descriptor (tag 0x03)
    out.push(0x03);
    out.push(esd_len as u8);
    out.extend_from_slice(&[0x00, 0x00]); // ES_ID = 0
    out.push(0x00); // flags = 0
    // DecoderConfigDescriptor (tag 0x04)
    out.push(0x04);
    out.push(dcd_len as u8);
    out.push(0x40); // objectTypeIndication = Audio ISO/IEC 14496-3
    out.push(0x15); // streamType = AudioStream (0x05 << 2 | 1)
    out.extend_from_slice(&[0x00, 0x00, 0x00]); // bufferSizeDB
    out.extend_from_slice(&[0x00, 0x01, 0xF4, 0x00]); // maxBitrate
    out.extend_from_slice(&[0x00, 0x01, 0xF4, 0x00]); // avgBitrate
    // DecoderSpecificInfo (tag 0x05)
    out.push(0x05);
    out.push(dsi_len as u8);
    out.extend_from_slice(asc);
    // SLConfigDescriptor (tag 0x06, predefined = 2)
    out.extend_from_slice(&[0x06, 0x01, 0x02]);
    out
}
