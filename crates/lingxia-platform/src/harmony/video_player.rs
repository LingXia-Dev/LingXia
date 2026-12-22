//! HarmonyOS video: the `OH_AVPlayer` behind media preview and the `OH_VideoDecoder`
//! push-stream decoder behind GPU `<video>` streams.

use super::app::Platform;
use crate::traits::stream_decoder::{
    AudioCodec, AudioFrame, AudioStreamConfig, NativeStreamDecoders, VideoFrame, VideoStreamConfig,
    VideoStreamDecoderHandle,
};
use core::ffi::{c_char, c_void};
use lingxia_error::Error;
use std::collections::{HashMap, VecDeque};
use std::ffi::CString;
use std::fs::File;
use std::os::fd::AsRawFd;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_QUEUED_VIDEO_FRAMES: usize = 120;
const MAX_QUEUED_AUDIO_FRAMES: usize = 240;

const AV_ERR_OK: i32 = 0;
const AV_ERR_INVALID_STATE: i32 = 8;
const AVCODEC_BUFFER_FLAGS_CODEC_DATA: u32 = 1 << 3;
const AVCODEC_BUFFER_FLAGS_SYNC_FRAME: u32 = 1 << 1;
const AV_PIXEL_FORMAT_SURFACE_FORMAT: i32 = 4;
const AUDIOSTREAM_SUCCESS: i32 = 0;
const AUDIOSTREAM_TYPE_RENDERER: i32 = 1;
const AUDIOSTREAM_SAMPLE_S16LE: i32 = 1;
const AUDIOSTREAM_ENCODING_TYPE_RAW: i32 = 0;
const AUDIO_DATA_CALLBACK_RESULT_VALID: i32 = 0;
const AUDIO_CODEC_SAMPLE_FORMAT_S16LE: i32 = 1;
const AAC_IS_ADTS_FALSE: i32 = 0;
const AAC_IS_ADTS_TRUE: i32 = 1;
const AUDIOSTREAM_USAGE_MOVIE: i32 = 10;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn looks_like_annexb(data: &[u8]) -> bool {
    data.starts_with(&[0, 0, 0, 1]) || data.starts_with(&[0, 0, 1])
}

/// AVPlayer info callback types (avplayer_base.h)
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum AVPlayerOnInfoType {
    SeekDone = 0,
    SpeedDone = 1,
    BitrateDone = 2,
    Eos = 3,
    StateChange = 4,
    PositionUpdate = 5,
    Message = 6,
    VolumeChange = 7,
    ResolutionChange = 8,
    BufferingUpdate = 9,
    BitrateCollect = 10,
    InterruptEvent = 11,
    DurationUpdate = 12,
    IsLiveStream = 13,
    TrackChange = 14,
    TrackInfoUpdate = 15,
    SubtitleUpdate = 16,
    AudioOutputDeviceChange = 17,
    PlaybackRateDone = 18,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AVPlayerState {
    Idle = 0,
    Initialized = 1,
    Prepared = 2,
    Playing = 3,
    Paused = 4,
    Stopped = 5,
    Completed = 6,
    Released = 7,
    Error = 8,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy)]
pub enum AVPlayerSeekMode {
    NextSync = 0,
    PreviousSync = 1,
    Closest = 2,
}

// Opaque FFI types
#[repr(C)]
#[allow(non_camel_case_types)]
pub struct OH_AVPlayer {
    _private: [u8; 0],
}
#[repr(C)]
pub struct OHNativeWindow {
    _private: [u8; 0],
}
#[repr(C)]
#[allow(non_camel_case_types)]
pub struct OH_AVFormat {
    _private: [u8; 0],
}
#[repr(C)]
#[allow(non_camel_case_types)]
pub struct OH_AVCodec {
    _private: [u8; 0],
}
#[repr(C)]
#[allow(non_camel_case_types)]
pub struct OH_AVBuffer {
    _private: [u8; 0],
}
#[repr(C)]
pub struct OH_AudioStreamBuilder {
    _private: [u8; 0],
}
#[repr(C)]
pub struct OH_AudioRenderer {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct OH_AVCodecBufferAttr {
    pts: i64,
    size: i32,
    offset: i32,
    flags: u32,
}

struct InfoCallbackData {
    component_id: String,
    pending_play: AtomicBool,
    state_value: AtomicI32,
    buffering_status: AtomicI32,
}

/// (playing, silent) per component; the audio coordinator hears only changes in
/// audibility, so a muted video never takes focus.
static AUDIBILITY: OnceLock<Mutex<HashMap<String, (bool, bool)>>> = OnceLock::new();

fn update_audibility(component_id: &str, playing: Option<bool>, silent: Option<bool>) {
    let Ok(mut map) = AUDIBILITY.get_or_init(|| Mutex::new(HashMap::new())).lock() else {
        return;
    };
    let entry = map
        .entry(component_id.to_string())
        .or_insert((false, false));
    let before = entry.0 && !entry.1;
    if let Some(playing) = playing {
        entry.0 = playing;
    }
    if let Some(silent) = silent {
        entry.1 = silent;
    }
    let after = entry.0 && !entry.1;
    drop(map);
    if before != after {
        crate::traits::audio::notify_video_audible(component_id, after);
    }
}

fn forget_audibility(component_id: &str) {
    update_audibility(component_id, Some(false), None);
    if let Ok(mut map) = AUDIBILITY.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        map.remove(component_id);
    }
}

fn notify_arkts(component_id: &str, event: &str, payload: Option<&str>) {
    match event {
        "playing" => update_audibility(component_id, Some(true), None),
        "pause" | "ended" | "stop" | "error" => update_audibility(component_id, Some(false), None),
        _ => {}
    }
    let result = match payload {
        Some(payload) => lingxia_messaging::arkts::call_arkts(
            "videoPlayerEvent",
            &[component_id, event, payload],
        ),
        None => lingxia_messaging::arkts::call_arkts("videoPlayerEvent", &[component_id, event]),
    };

    if let Err(e) = result {
        log::error!(
            "[VideoPlayer] Failed to notify ArkTS: component_id={}, event={}, err={:?}",
            component_id,
            event,
            e
        );
    }
}

/// A Rust owner's handler for a stream decoder's codec error, by component id.
pub type StreamDecoderErrorHook = Arc<dyn Fn(String) + Send + Sync>;

static STREAM_DECODER_ERROR_HOOKS: OnceLock<Mutex<HashMap<String, StreamDecoderErrorHook>>> =
    OnceLock::new();

/// Routes the codec errors of stream decoder `component_id` to `hook`; `None` removes it.
pub fn set_stream_decoder_error_hook(component_id: &str, hook: Option<StreamDecoderErrorHook>) {
    let mut hooks = STREAM_DECODER_ERROR_HOOKS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    match hook {
        Some(hook) => hooks.insert(component_id.to_owned(), hook),
        None => hooks.remove(component_id),
    };
}

fn stream_decoder_error_hook(component_id: &str) -> Option<StreamDecoderErrorHook> {
    STREAM_DECODER_ERROR_HOOKS
        .get()?
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(component_id)
        .cloned()
}

extern "C" fn on_codec_error(_codec: *mut OH_AVCodec, error_code: i32, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let wrapper = unsafe { &*(user_data as *const StreamDecoderWrapper) };
    log::error!(
        "[Harmony.StreamDecoder] codec error for {}: {}",
        wrapper.component_id,
        error_code
    );
    if let Some(hook) = stream_decoder_error_hook(&wrapper.component_id) {
        hook(format!("codec error {error_code}"));
    }
}

extern "C" fn on_stream_changed(
    _codec: *mut OH_AVCodec,
    format: *mut OH_AVFormat,
    user_data: *mut c_void,
) {
    if user_data.is_null() || format.is_null() {
        return;
    }
    let wrapper = unsafe { &*(user_data as *const StreamDecoderWrapper) };
    // Always use try_lock to avoid deadlock
    let Ok(state) = wrapper.state.try_lock() else {
        return;
    };
    let mut width: i32 = 0;
    let mut height: i32 = 0;
    let width_ok = unsafe { OH_AVFormat_GetIntValue(format, OH_MD_KEY_WIDTH, &mut width) };
    let height_ok = unsafe { OH_AVFormat_GetIntValue(format, OH_MD_KEY_HEIGHT, &mut height) };
    log::info!(
        "[Harmony.StreamDecoder] stream changed for {}: width={}({}), height={}({})",
        state.component_id,
        width,
        width_ok,
        height,
        height_ok
    );
}

extern "C" fn on_need_input_buffer(
    _codec: *mut OH_AVCodec,
    index: u32,
    buffer: *mut OH_AVBuffer,
    user_data: *mut c_void,
) {
    if user_data.is_null() {
        return;
    }
    let wrapper = unsafe { &*(user_data as *const StreamDecoderWrapper) };
    if wrapper.is_destroying() {
        return;
    }
    if wrapper
        .logged_first_video_input
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        log::info!(
            "[Harmony.StreamDecoder] first video input buffer: index={} for {}",
            index,
            wrapper.component_id
        );
    }
    // NOTE: `buffer` is only valid for the duration of this callback. Never hold a mutex while
    // calling `OH_*` APIs, as some implementations may re-enter callbacks synchronously.
    // Harmony codecs may request input buffers in bursts. If we respond with "no data" immediately,
    // some devices appear to stall or end up showing only a still frame. Wait a short time for the
    // producer to enqueue a frame before declaring underflow.
    let mut frame = wrapper
        .video_queue
        .lock()
        .ok()
        .and_then(|mut q| q.pop_front());
    if frame.is_none() {
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(2));
            frame = wrapper
                .video_queue
                .lock()
                .ok()
                .and_then(|mut q| q.pop_front());
            if frame.is_some() {
                break;
            }
        }
    }
    let Some(frame) = frame else {
        if wrapper
            .logged_video_underflow
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            log::info!(
                "[Harmony.StreamDecoder] video input buffer requested but no pending frame for {} (index={})",
                wrapper.component_id,
                index
            );
        }
        // IMPORTANT: Return the input buffer to the codec even on underflow. Some Harmony codecs
        // stall permanently if we don't call `*_PushInputBuffer` for a requested buffer.
        // A zero-sized push releases the buffer so the codec can keep requesting later.
        if !_codec.is_null() && !buffer.is_null() {
            let pts = wrapper.last_video_pts.load(Ordering::Acquire);
            let attr = OH_AVCodecBufferAttr {
                pts,
                size: 0,
                offset: 0,
                flags: 0,
            };
            unsafe {
                let _ = OH_AVBuffer_SetBufferAttr(buffer, &attr);
                let result = OH_VideoDecoder_PushInputBuffer(_codec, index);
                if result != AV_ERR_OK {
                    log::warn!(
                        "[Harmony.StreamDecoder] underflow push empty video buffer failed for {}: {}",
                        wrapper.component_id,
                        result
                    );
                }
            }
        }
        return;
    };
    if let Err(err) = fill_input_buffer(_codec, index, buffer, frame) {
        log::warn!(
            "[Harmony.StreamDecoder] fill_input_buffer failed: {:?}",
            err
        );
    }
}

extern "C" fn on_new_output_buffer(
    codec: *mut OH_AVCodec,
    index: u32,
    buffer: *mut OH_AVBuffer,
    user_data: *mut c_void,
) {
    if user_data.is_null() {
        return;
    }
    if codec.is_null() {
        return;
    }
    let mut output_size: i32 = -1;
    let mut output_flags: u32 = 0;
    let mut output_pts: i64 = 0;
    if !buffer.is_null() {
        let mut attr = OH_AVCodecBufferAttr {
            pts: 0,
            size: 0,
            offset: 0,
            flags: 0,
        };
        if unsafe { OH_AVBuffer_GetBufferAttr(buffer, &mut attr) } == AV_ERR_OK {
            output_size = attr.size;
            output_flags = attr.flags;
            output_pts = attr.pts;
        }
    }
    let is_codec_data = (output_flags & AVCODEC_BUFFER_FLAGS_CODEC_DATA) != 0;
    let render_result = unsafe { OH_VideoDecoder_RenderOutputBuffer(codec, index) };
    let wrapper = unsafe { &*(user_data as *const StreamDecoderWrapper) };
    if render_result == AV_ERR_OK && !is_codec_data {
        let now = now_ms();
        wrapper.last_video_output_ms.store(now, Ordering::Release);
        if wrapper.video_started_at_ms.load(Ordering::Acquire) == 0 {
            wrapper.video_started_at_ms.store(now, Ordering::Release);
        }
        if output_pts > 0 {
            wrapper.last_video_pts.store(output_pts, Ordering::Release);
        }
        wrapper.video_received_frame.store(true, Ordering::Release);
    }
    if wrapper
        .logged_first_video_output_callback
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        log::info!(
            "[Harmony.StreamDecoder] on_new_output_buffer callback first for {}: index={} render_result={} size={} flags=0x{:x}",
            wrapper.component_id,
            index,
            render_result,
            output_size,
            output_flags
        );

        // Some devices only start showing video after a surface rebind that happens after the
        // decoder has produced output. Refresh the surface once in the background by recreating
        // the native window and calling SetSurface again.
        if wrapper
            .video_surface_refresh_scheduled
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            let component_id = wrapper.component_id.clone();
            let _ = crate::rt::spawn(async move {
                tokio::time::sleep(Duration::from_millis(60)).await;
                match refresh_stream_decoder_surface(&component_id) {
                    Ok(()) => log::info!(
                        "[Harmony.StreamDecoder] post-output surface refresh ok for {}",
                        component_id
                    ),
                    Err(err) => log::warn!(
                        "[Harmony.StreamDecoder] post-output surface refresh failed for {}: {}",
                        component_id,
                        err
                    ),
                }
            });
        }
    }
    if render_result != AV_ERR_OK {
        log::warn!(
            "[Harmony.StreamDecoder] render output buffer failed for {}: {}",
            wrapper.component_id,
            render_result
        );
    }
    // Always use try_lock to avoid deadlock. Rendering is done above without holding the lock.
    match wrapper.state.try_lock() {
        Ok(mut state) => state.on_new_output_buffer(index, render_result),
        Err(_) => {
            // State lock unavailable; we've already rendered the buffer.
        }
    };
}

extern "C" fn on_audio_need_input_buffer(
    _codec: *mut OH_AVCodec,
    index: u32,
    buffer: *mut OH_AVBuffer,
    user_data: *mut c_void,
) {
    if user_data.is_null() {
        return;
    }
    let wrapper = unsafe { &*(user_data as *const StreamDecoderWrapper) };
    if wrapper.is_destroying() {
        return;
    }
    // Audio codec rejects zero-sized pushes on some devices (seen as error code 6). If we have no
    // pending AAC frame, return without pushing; the codec will request another input buffer.
    if wrapper
        .logged_first_audio_input
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        log::info!(
            "[Harmony.StreamDecoder] first audio input buffer: index={} for {}",
            index,
            wrapper.component_id
        );
    }
    // Like video: give the producer a short window to enqueue a frame to reduce startup underflow.
    let mut frame = wrapper
        .audio_queue
        .lock()
        .ok()
        .and_then(|mut q| q.pop_front());
    if frame.is_none() {
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(2));
            frame = wrapper
                .audio_queue
                .lock()
                .ok()
                .and_then(|mut q| q.pop_front());
            if frame.is_some() {
                break;
            }
        }
    }
    let Some(frame) = frame else {
        if wrapper
            .logged_audio_underflow
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            log::info!(
                "[Harmony.StreamDecoder] audio input buffer requested but no pending frame for {} (index={})",
                wrapper.component_id,
                index
            );
        }
        return;
    };
    if frame.data.is_empty() {
        return;
    }
    if let Err(err) = fill_audio_input_buffer(_codec, index, buffer, frame) {
        log::warn!(
            "[Harmony.StreamDecoder] fill_audio_input_buffer failed: {:?}",
            err
        );
    }
}

extern "C" fn on_audio_new_output_buffer(
    codec: *mut OH_AVCodec,
    index: u32,
    buffer: *mut OH_AVBuffer,
    user_data: *mut c_void,
) {
    if user_data.is_null() {
        return;
    }
    if codec.is_null() {
        return;
    }
    let wrapper = unsafe { &*(user_data as *const StreamDecoderWrapper) };
    // Always use try_lock to avoid deadlock.
    match wrapper.state.try_lock() {
        Ok(mut state) => {
            state.on_audio_new_output_buffer(codec, index, buffer);
        }
        Err(_) => {
            // Always free the output buffer, otherwise the codec may stall after exhausting buffers.
            unsafe {
                let _ = OH_AudioCodec_FreeOutputBuffer(codec, index);
            }
        }
    }
}

extern "C" fn on_audio_render_write(
    _renderer: *mut OH_AudioRenderer,
    user_data: *mut c_void,
    audio_data: *mut c_void,
    audio_data_size: i32,
) -> i32 {
    if user_data.is_null() || audio_data.is_null() || audio_data_size <= 0 {
        return AUDIO_DATA_CALLBACK_RESULT_VALID;
    }

    let output =
        unsafe { std::slice::from_raw_parts_mut(audio_data as *mut u8, audio_data_size as usize) };
    let wrapper = unsafe { &*(user_data as *const StreamDecoderWrapper) };
    // Always use try_lock to avoid deadlock. Fill with silence if lock unavailable.
    let filled = match wrapper.state.try_lock() {
        Ok(mut state) => state.on_audio_render_write(output),
        Err(_) => 0, // Return silence if lock unavailable
    };

    if filled < output.len() {
        output[filled..].fill(0);
    }
    AUDIO_DATA_CALLBACK_RESULT_VALID
}

extern "C" fn on_info_callback(
    _player: *mut OH_AVPlayer,
    info_type: i32,
    info_body: *mut OH_AVFormat,
    user_data: *mut c_void,
) {
    if user_data.is_null() {
        return;
    }

    // SAFETY: user_data is a leaked Box<InfoCallbackData> created in NativeVideoPlayer::new.
    let callback_data = unsafe { &*(user_data as *const InfoCallbackData) };
    let component_id = &callback_data.component_id;

    if info_type == AVPlayerOnInfoType::SeekDone as i32 {
        let mut seek_position: i32 = 0;

        if !info_body.is_null() {
            let key_ptr = unsafe { OH_PLAYER_SEEK_POSITION };
            if !key_ptr.is_null() {
                let got_value =
                    unsafe { OH_AVFormat_GetIntValue(info_body, key_ptr, &mut seek_position) };
                if got_value {
                    log::info!(
                        "[VideoPlayer] on_info_callback: SEEK_DONE component_id={}, position={}",
                        component_id,
                        seek_position
                    );
                } else {
                    log::warn!(
                        "[VideoPlayer] on_info_callback: SEEK_DONE but failed to get position for {}",
                        component_id
                    );
                }
            } else {
                log::warn!(
                    "[VideoPlayer] on_info_callback: SEEK_DONE but OH_PLAYER_SEEK_POSITION is null"
                );
            }
        }

        let position_str = seek_position.to_string();
        notify_arkts(component_id, "seekDone", Some(&position_str));
    } else if info_type == AVPlayerOnInfoType::BufferingUpdate as i32 {
        let mut buffering_type = 0;
        let mut buffering_value = 0;
        let mut has_value = false;
        if !info_body.is_null() {
            let key_ptr = unsafe { OH_PLAYER_BUFFERING_TYPE };
            if !key_ptr.is_null() {
                unsafe { OH_AVFormat_GetIntValue(info_body, key_ptr, &mut buffering_type) };
            }
            let value_ptr = unsafe { OH_PLAYER_BUFFERING_VALUE };
            if !value_ptr.is_null() {
                has_value =
                    unsafe { OH_AVFormat_GetIntValue(info_body, value_ptr, &mut buffering_value) };
            }
        }

        // On some devices, BufferingUpdate reports progress via BUFFERING_VALUE (0..100) instead
        // of emitting a distinct BUFFERING_END type. Support both encodings.
        // - AVPLAYER_BUFFERING_START = 1, AVPLAYER_BUFFERING_END = 2
        // - BUFFERING_VALUE: 0..99 => buffering, 100 => end
        let status_value = if buffering_type == 1 {
            Some(1)
        } else if buffering_type == 2 {
            Some(0)
        } else if has_value {
            Some(if buffering_value >= 100 { 0 } else { 1 })
        } else {
            None
        };

        if let Some(status_value) = status_value {
            let last_status = callback_data.buffering_status.load(Ordering::Acquire);
            if last_status == status_value {
                return;
            }
            callback_data
                .buffering_status
                .store(status_value, Ordering::Release);
            let status = if status_value == 1 { "1" } else { "0" };
            log::info!(
                "[VideoPlayer] on_info_callback: BUFFERING_UPDATE component_id={}, type={}, value={}({}), status={}",
                component_id,
                buffering_type,
                buffering_value,
                has_value,
                status
            );
            notify_arkts(component_id, "buffering", Some(status));
        }
    } else if info_type == AVPlayerOnInfoType::StateChange as i32 {
        let mut state_value: i32 = 0;
        if !info_body.is_null() {
            let key_ptr = unsafe { OH_PLAYER_STATE };
            if !key_ptr.is_null() {
                unsafe { OH_AVFormat_GetIntValue(info_body, key_ptr, &mut state_value) };
            }
        }

        callback_data
            .state_value
            .store(state_value, Ordering::Release);
        // Avoid taking the NativeVideoPlayer mutex here: callbacks may fire synchronously while the
        // caller holds the lock (e.g. Stop/Prepare), which would deadlock.
        if state_value == AVPlayerState::Prepared as i32
            && callback_data
                .pending_play
                .compare_exchange(true, false, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            let _ = unsafe { OH_AVPlayer_Play(_player) };
        }

        match state_value {
            x if x == AVPlayerState::Prepared as i32 => {
                notify_arkts(component_id, "prepared", None)
            }
            x if x == AVPlayerState::Playing as i32 => notify_arkts(component_id, "playing", None),
            x if x == AVPlayerState::Paused as i32 => notify_arkts(component_id, "pause", None),
            x if x == AVPlayerState::Completed as i32 => notify_arkts(component_id, "ended", None),
            x if x == AVPlayerState::Stopped as i32 => notify_arkts(component_id, "stop", None),
            // A source the decoders refuse fails prepare here; without this the player and a
            // preview waiting on its first frame never learn of it.
            x if x == AVPlayerState::Error as i32 => notify_arkts(
                component_id,
                "error",
                Some(
                    r#"{"code":"native_error","message":"the player could not play this source"}"#,
                ),
            ),
            _ => {}
        }
    }
}

#[allow(dead_code)]
pub struct NativeVideoPlayer {
    player: *mut OH_AVPlayer,
    component_id: String,
    window: *mut OHNativeWindow,
    state: AVPlayerState,
    volume: f32,
    is_looping: bool,
    info_callback_data: *mut InfoCallbackData,
    pending_play: bool,
    source_set: bool,
    current_source: Option<String>,
    source_file: Option<File>,
}

// SAFETY: Player accessed on main thread, protected by mutex
unsafe impl Send for NativeVideoPlayer {}
unsafe impl Sync for NativeVideoPlayer {}

impl NativeVideoPlayer {
    pub fn new(component_id: &str) -> Result<Self, Error> {
        let player = unsafe { OH_AVPlayer_Create() };
        if player.is_null() {
            return Err(Error::internal("Failed to create OH_AVPlayer".to_string()));
        }

        let callback_data = Box::new(InfoCallbackData {
            component_id: component_id.to_string(),
            pending_play: AtomicBool::new(false),
            state_value: AtomicI32::new(AVPlayerState::Idle as i32),
            buffering_status: AtomicI32::new(-1),
        });
        let callback_data_ptr = Box::into_raw(callback_data) as *mut c_void;
        let result = unsafe {
            OH_AVPlayer_SetOnInfoCallback(player, Some(on_info_callback), callback_data_ptr)
        };
        if result != AV_ERR_OK {
            log::warn!(
                "[VideoPlayer] Failed to set info callback for {}: {}",
                component_id,
                result
            );
            // Free the leaked Box to prevent memory leak
            unsafe {
                let _ = Box::from_raw(callback_data_ptr as *mut InfoCallbackData);
            }
            return Ok(Self {
                player,
                component_id: component_id.to_string(),
                window: ptr::null_mut(),
                state: AVPlayerState::Idle,
                volume: 1.0,
                is_looping: false,
                info_callback_data: ptr::null_mut(),
                pending_play: false,
                source_set: false,
                current_source: None,
                source_file: None,
            });
        }

        Ok(Self {
            player,
            component_id: component_id.to_string(),
            window: ptr::null_mut(),
            state: AVPlayerState::Idle,
            volume: 1.0,
            is_looping: false,
            info_callback_data: callback_data_ptr as *mut InfoCallbackData,
            pending_play: false,
            source_set: false,
            current_source: None,
            source_file: None,
        })
    }

    fn callback_state(&self) -> Option<AVPlayerState> {
        let ptr = self.info_callback_data;
        if ptr.is_null() {
            return None;
        }
        let state_value = unsafe { (*ptr).state_value.load(Ordering::Acquire) };
        Some(match state_value {
            0 => AVPlayerState::Idle,
            1 => AVPlayerState::Initialized,
            2 => AVPlayerState::Prepared,
            3 => AVPlayerState::Playing,
            4 => AVPlayerState::Paused,
            5 => AVPlayerState::Stopped,
            6 => AVPlayerState::Completed,
            7 => AVPlayerState::Released,
            8 => AVPlayerState::Error,
            _ => AVPlayerState::Idle,
        })
    }

    fn current_state(&self) -> AVPlayerState {
        self.callback_state().unwrap_or(self.state)
    }

    pub fn set_source(&mut self, source: &str) -> Result<(), Error> {
        // Same source can be sent again during component remount/rebind. In that case,
        // skip resetting AVPlayer source to avoid invalid-state failures.
        if self.source_set
            && let Some(existing) = self.current_source.as_deref()
            && existing == source
        {
            return Ok(());
        }

        let result = if source.starts_with("http://") || source.starts_with("https://") {
            self.set_url_source(source)
        } else if let Some(path) = source.strip_prefix("file://") {
            self.set_file_source(path)
        } else if source.starts_with("fd://") {
            self.set_url_source(source)
        } else if source.starts_with("/") {
            self.set_file_source(source)
        } else {
            self.set_url_source(source)
        };
        if result.is_ok() {
            self.source_set = true;
            self.current_source = Some(source.to_string());
        }
        result
    }

    fn set_url_source(&mut self, url: &str) -> Result<(), Error> {
        let c_url = CString::new(url)
            .map_err(|_| Error::internal("URL contains invalid characters".to_string()))?;
        check_av_result(
            unsafe { OH_AVPlayer_SetURLSource(self.player, c_url.as_ptr()) },
            "OH_AVPlayer_SetURLSource",
        )?;
        self.source_file = None;
        Ok(())
    }

    fn set_file_source(&mut self, path: &str) -> Result<(), Error> {
        let file = File::open(path)
            .map_err(|error| Error::internal(format!("Failed to open file {path}: {error}")))?;
        let size = i64::try_from(
            file.metadata()
                .map_err(|error| Error::internal(format!("Failed to stat file {path}: {error}")))?
                .len(),
        )
        .map_err(|_| Error::internal(format!("File is too large: {path}")))?;
        check_av_result(
            unsafe { OH_AVPlayer_SetFDSource(self.player, file.as_raw_fd(), 0, size) },
            "OH_AVPlayer_SetFDSource",
        )?;
        self.source_file = Some(file);
        Ok(())
    }

    pub fn set_video_surface(&mut self, window: *mut OHNativeWindow) -> Result<(), Error> {
        self.set_video_surface_internal(window)
    }

    /// Moves playback to a new surface (direct switch preferred, Stop/Prepare fallback).
    fn rebind_surface_and_resume(
        &mut self,
        window: *mut OHNativeWindow,
        position_ms: i32,
        should_play: bool,
    ) -> Result<(), Error> {
        log::info!(
            "[VideoPlayer] rebind_surface: pos={}, should_play={}, state={:?}",
            position_ms,
            should_play,
            self.current_state()
        );

        let direct_result = unsafe { OH_AVPlayer_SetVideoSurface(self.player, window) };

        if direct_result == AV_ERR_OK {
            log::info!("[VideoPlayer] rebind_surface: direct surface switch succeeded");
            // Update window reference
            if !self.window.is_null() && self.window != window {
                unsafe { OH_NativeWindow_DestroyNativeWindow(self.window) };
            }
            self.window = window;

            // Direct switch worked, just ensure correct playback state
            if should_play && self.current_state() != AVPlayerState::Playing {
                let play_result = unsafe { OH_AVPlayer_Play(self.player) };
                log::info!("[VideoPlayer] rebind_surface: play result={}", play_result);
                if play_result == AV_ERR_OK {
                    self.state = AVPlayerState::Playing;
                }
            } else if !should_play && self.current_state() == AVPlayerState::Playing {
                let pause_result = unsafe { OH_AVPlayer_Pause(self.player) };
                log::info!(
                    "[VideoPlayer] rebind_surface: pause result={}",
                    pause_result
                );
                if pause_result == AV_ERR_OK {
                    self.state = AVPlayerState::Paused;
                }
            }
            log::info!("[VideoPlayer] rebind_surface: done (direct)");
            return Ok(());
        }

        log::info!(
            "[VideoPlayer] rebind_surface: direct switch failed (err={}), fallback to Stop/Prepare",
            direct_result
        );

        if self.current_state() == AVPlayerState::Playing {
            unsafe { OH_AVPlayer_Pause(self.player) };
        }

        let stop_result = unsafe { OH_AVPlayer_Stop(self.player) };
        log::info!("[VideoPlayer] rebind_surface: stop={}", stop_result);
        self.state = AVPlayerState::Stopped;

        self.set_video_surface_internal(window)?;
        let prepare_result = unsafe { OH_AVPlayer_Prepare(self.player) };
        log::info!("[VideoPlayer] rebind_surface: prepare={}", prepare_result);

        // Brief yield for prepare to initialize (fallback path rarely executes)
        std::thread::sleep(std::time::Duration::from_millis(30));

        if position_ms > 0 {
            unsafe {
                OH_AVPlayer_Seek(
                    self.player,
                    position_ms,
                    AVPlayerSeekMode::PreviousSync as i32,
                )
            };
        }

        if should_play {
            let play_result = unsafe { OH_AVPlayer_Play(self.player) };
            if play_result == AV_ERR_OK {
                self.state = AVPlayerState::Playing;
            }
        } else {
            self.state = AVPlayerState::Paused;
        }

        log::info!("[VideoPlayer] rebind_surface: done (fallback)");
        Ok(())
    }

    pub fn prepare(&mut self) -> Result<(), Error> {
        match self.current_state() {
            AVPlayerState::Prepared
            | AVPlayerState::Playing
            | AVPlayerState::Paused
            | AVPlayerState::Completed => return Ok(()),
            _ => {}
        }
        check_av_result(
            unsafe { OH_AVPlayer_Prepare(self.player) },
            "OH_AVPlayer_Prepare",
        )
    }

    pub fn play(&mut self) -> Result<(), Error> {
        // Handle states that require prepare before playing
        match self.current_state() {
            AVPlayerState::Stopped | AVPlayerState::Idle | AVPlayerState::Initialized => {
                // For these states, we need to prepare first
                // Prepare is async - it will trigger a state change callback when done
                // For now, just initiate prepare and return success
                // The actual play will happen when state becomes Prepared (via callback or next play call)
                log::info!(
                    "[VideoPlayer] Preparing player before play (current state: {:?})",
                    self.current_state()
                );
                self.pending_play = true;
                if !self.info_callback_data.is_null() {
                    unsafe {
                        (*self.info_callback_data)
                            .pending_play
                            .store(true, Ordering::Release);
                    }
                }
                let result = check_av_result(
                    unsafe { OH_AVPlayer_Prepare(self.player) },
                    "OH_AVPlayer_Prepare",
                );
                if result.is_err() {
                    self.pending_play = false;
                    if !self.info_callback_data.is_null() {
                        unsafe {
                            (*self.info_callback_data)
                                .pending_play
                                .store(false, Ordering::Release);
                        }
                    }
                }
                result
            }
            AVPlayerState::Prepared | AVPlayerState::Paused | AVPlayerState::Completed => {
                // These states can transition to Playing directly
                self.pending_play = false;
                if !self.info_callback_data.is_null() {
                    unsafe {
                        (*self.info_callback_data)
                            .pending_play
                            .store(false, Ordering::Release);
                    }
                }
                let result =
                    check_av_result(unsafe { OH_AVPlayer_Play(self.player) }, "OH_AVPlayer_Play");
                // Don't manually set state - let the callback do it
                result
            }
            AVPlayerState::Playing => {
                self.pending_play = false;
                if !self.info_callback_data.is_null() {
                    unsafe {
                        (*self.info_callback_data)
                            .pending_play
                            .store(false, Ordering::Release);
                    }
                }
                // Already playing
                Ok(())
            }
            _ => Err(Error::internal(format!(
                "Cannot play from state: {:?}",
                self.state
            ))),
        }
    }

    pub fn pause(&mut self) -> Result<(), Error> {
        let result = check_av_result(
            unsafe { OH_AVPlayer_Pause(self.player) },
            "OH_AVPlayer_Pause",
        );
        if result.is_ok() {
            self.state = AVPlayerState::Paused;
        }
        result
    }

    pub fn seek(&mut self, position_ms: i32, mode: AVPlayerSeekMode) -> Result<(), Error> {
        unsafe { OH_AVPlayer_Seek(self.player, position_ms, mode as i32) };
        Ok(())
    }

    pub fn set_volume(&mut self, volume: f32) -> Result<(), Error> {
        self.volume = volume.clamp(0.0, 1.0);
        update_audibility(&self.component_id, None, Some(self.volume <= 0.0));
        check_av_result(
            unsafe { OH_AVPlayer_SetVolume(self.player, self.volume, self.volume) },
            "OH_AVPlayer_SetVolume",
        )
    }

    pub fn set_looping(&mut self, looping: bool) -> Result<(), Error> {
        self.is_looping = looping;
        check_av_result(
            unsafe { OH_AVPlayer_SetLooping(self.player, looping) },
            "OH_AVPlayer_SetLooping",
        )
    }

    pub fn get_current_time(&mut self) -> Result<i32, Error> {
        let mut position = 0i32;
        check_av_result(
            unsafe { OH_AVPlayer_GetCurrentTime(self.player, &mut position) },
            "OH_AVPlayer_GetCurrentTime",
        )?;
        Ok(position)
    }

    pub fn get_duration(&self) -> Result<i32, Error> {
        let mut duration = 0i32;
        check_av_result(
            unsafe { OH_AVPlayer_GetDuration(self.player, &mut duration) },
            "OH_AVPlayer_GetDuration",
        )?;
        Ok(duration)
    }

    pub fn get_video_size(&self) -> Result<(i32, i32), Error> {
        let mut width = 0i32;
        let mut height = 0i32;
        check_av_result(
            unsafe { OH_AVPlayer_GetVideoWidth(self.player, &mut width) },
            "OH_AVPlayer_GetVideoWidth",
        )?;
        check_av_result(
            unsafe { OH_AVPlayer_GetVideoHeight(self.player, &mut height) },
            "OH_AVPlayer_GetVideoHeight",
        )?;
        Ok((width, height))
    }

    pub fn release(&mut self) -> Result<(), Error> {
        let mut release_result = Ok(());
        if !self.player.is_null() {
            unsafe { OH_AVPlayer_SetOnInfoCallback(self.player, None, ptr::null_mut()) };
            let result = unsafe { OH_AVPlayer_Release(self.player) };
            self.player = ptr::null_mut();
            release_result = check_av_result(result, "OH_AVPlayer_Release");
        }
        self.source_file = None;
        if !self.window.is_null() {
            unsafe { OH_NativeWindow_DestroyNativeWindow(self.window) };
            self.window = ptr::null_mut();
        }
        // InfoCallbackData is intentionally leaked to keep callback pointers valid even if a late
        // callback arrives after release/switch.
        self.info_callback_data = ptr::null_mut();
        self.source_set = false;
        self.current_source = None;
        release_result
    }

    pub fn as_ptr(&self) -> *mut OH_AVPlayer {
        self.player
    }

    fn set_video_surface_internal(&mut self, window: *mut OHNativeWindow) -> Result<(), Error> {
        if !self.window.is_null() && self.window != window {
            unsafe { OH_NativeWindow_DestroyNativeWindow(self.window) };
            self.window = ptr::null_mut();
        }
        check_av_result(
            unsafe { OH_AVPlayer_SetVideoSurface(self.player, window) },
            "OH_AVPlayer_SetVideoSurface",
        )?;
        self.window = window;
        Ok(())
    }
}

impl Drop for NativeVideoPlayer {
    fn drop(&mut self) {
        let _ = self.release();
    }
}

static PLAYER_MANAGER: std::sync::OnceLock<RwLock<HashMap<String, Arc<Mutex<NativeVideoPlayer>>>>> =
    std::sync::OnceLock::new();

fn get_player_manager() -> &'static RwLock<HashMap<String, Arc<Mutex<NativeVideoPlayer>>>> {
    PLAYER_MANAGER.get_or_init(|| RwLock::new(HashMap::new()))
}

static SURFACE_REGISTRY: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

fn get_surface_registry() -> &'static Mutex<HashMap<String, String>> {
    SURFACE_REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lookup_surface_id(component_id: &str) -> Option<String> {
    let guard = get_surface_registry().lock().ok()?;
    guard.get(component_id).cloned()
}

/// Records the surface a stream decoder renders into; read when its video is configured.
pub fn store_surface_id_only(component_id: &str, surface_id: &str) {
    if let Ok(mut guard) = get_surface_registry().lock() {
        guard.insert(component_id.to_string(), surface_id.to_string());
    }
}

pub fn clear_surface_id(component_id: &str) {
    if let Ok(mut guard) = get_surface_registry().lock() {
        guard.remove(component_id);
    }
}

static STREAM_DECODER_REGISTRY: OnceLock<Mutex<HashMap<String, Arc<StreamDecoderWrapper>>>> =
    OnceLock::new();

fn get_stream_decoder_registry() -> &'static Mutex<HashMap<String, Arc<StreamDecoderWrapper>>> {
    STREAM_DECODER_REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn register_stream_decoder(component_id: &str, wrapper: Arc<StreamDecoderWrapper>) {
    if let Ok(mut guard) = get_stream_decoder_registry().lock() {
        guard.insert(component_id.to_string(), wrapper);
    }
}

fn lookup_stream_decoder(component_id: &str) -> Option<Arc<StreamDecoderWrapper>> {
    let guard = get_stream_decoder_registry().lock().ok()?;
    guard.get(component_id).cloned()
}

fn remove_stream_decoder_if_current(
    component_id: &str,
    wrapper: &Arc<StreamDecoderWrapper>,
) -> bool {
    if let Ok(mut guard) = get_stream_decoder_registry().lock()
        && let Some(current) = guard.get(component_id)
        && Arc::ptr_eq(current, wrapper)
    {
        guard.remove(component_id);
        return true;
    }
    false
}

pub fn set_stream_volume(component_id: &str, volume: f32) -> Result<(), Error> {
    let wrapper = lookup_stream_decoder(component_id)
        .ok_or_else(|| Error::internal(format!("Stream decoder not found: {}", component_id)))?;
    if let Ok(mut guard) = wrapper.state.lock() {
        guard.set_volume(volume)
    } else {
        Err(Error::internal("Stream decoder lock poisoned".to_string()))
    }
}

struct QueuedFrame {
    data: Vec<u8>,
    pts_us: i64,
    flags: u32,
}

/// Wrapper that holds both the destruction flag and the decoder state.
/// The destroying flag is checked by callbacks BEFORE acquiring the lock to avoid deadlock.
struct StreamDecoderWrapper {
    component_id: String,
    /// Counter > 0 when destruction is in progress. Callbacks check this first.
    destroying: AtomicUsize,
    /// When true, treat Avcc input as AnnexB by converting frames (fallback for devices that
    /// don't decode length-prefixed samples correctly).
    video_force_annexb: AtomicBool,
    /// Set once a video frame has rendered; ungates audio and quiets the no-output watchdog.
    video_received_frame: AtomicBool,
    /// Wall-clock ms when we started the video decoder (used to detect "no-output" starts).
    video_started_at_ms: AtomicI64,
    /// Ensures we only schedule one background surface refresh per start/reset cycle.
    video_surface_refresh_scheduled: AtomicBool,
    logged_first_video_input: AtomicBool,
    logged_first_audio_input: AtomicBool,
    logged_video_underflow: AtomicBool,
    logged_audio_underflow: AtomicBool,
    logged_first_video_output_callback: AtomicBool,
    /// Last seen video timestamp (ms). Used when releasing an empty input buffer on underflow.
    last_video_pts: AtomicI64,
    /// Wall-clock ms of the last enqueued video frame (best-effort, used for underflow recovery).
    last_video_enqueue_ms: AtomicI64,
    /// Wall-clock ms of the last enqueued audio frame (best-effort, used for underflow recovery).
    last_audio_enqueue_ms: AtomicI64,
    /// Wall-clock ms of the last rendered video output buffer (best-effort, used for stall recovery).
    last_video_output_ms: AtomicI64,
    /// Ensures we only spawn one watchdog thread per component.
    watchdog_started: AtomicBool,
    /// Prevent repeated underflow recovery from spawning many threads.
    underflow_recovery_in_flight: AtomicBool,
    video_queue: Mutex<VecDeque<QueuedFrame>>,
    audio_queue: Mutex<VecDeque<QueuedFrame>>,
    state: Mutex<StreamDecoderState>,
}

struct DestroyingGuard<'a> {
    counter: &'a AtomicUsize,
}

impl Drop for DestroyingGuard<'_> {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::Release);
    }
}

impl StreamDecoderWrapper {
    fn is_destroying(&self) -> bool {
        self.destroying.load(Ordering::Acquire) > 0
    }

    fn reset_flow_state(&self) {
        self.logged_first_video_input
            .store(false, Ordering::Release);
        self.logged_first_audio_input
            .store(false, Ordering::Release);
        self.logged_video_underflow.store(false, Ordering::Release);
        self.logged_audio_underflow.store(false, Ordering::Release);
        self.logged_first_video_output_callback
            .store(false, Ordering::Release);
        self.video_received_frame.store(false, Ordering::Release);
        self.video_started_at_ms.store(0, Ordering::Release);
        self.last_video_pts.store(0, Ordering::Release);
        // Treat the decoder as "no upstream yet" until we actually enqueue a new frame. This
        // prevents underflow recovery from firing based on stale timestamps after
        // soft resets (which would otherwise thrash the decoder before the first keyframe arrives).
        self.last_video_enqueue_ms.store(0, Ordering::Release);
        self.last_audio_enqueue_ms.store(0, Ordering::Release);
        self.video_surface_refresh_scheduled
            .store(false, Ordering::Release);
        if let Ok(mut q) = self.video_queue.lock() {
            q.clear();
        }
        if let Ok(mut q) = self.audio_queue.lock() {
            q.clear();
        }
    }

    fn destroying_guard(&self) -> DestroyingGuard<'_> {
        self.destroying.fetch_add(1, Ordering::Release);
        DestroyingGuard {
            counter: &self.destroying,
        }
    }
}

struct StreamDecoderState {
    component_id: String,
    need_video_keyframe: bool,
    video_codec_prefix_sent: bool,
    gate_audio_until_video: bool,
    gate_audio_deadline: Option<Instant>,
    last_surface_id: Option<String>,
    user_data: *mut c_void,
    volume: f32,
    video: Option<VideoDecoderState>,
    audio: Option<AudioDecoderState>,
    last_video_config: Option<VideoStreamConfig>,
    last_audio_config: Option<AudioStreamConfig>,
}

struct VideoDecoderState {
    codec: *mut OH_AVCodec,
    window: *mut OHNativeWindow,
    logged_output: bool,
    started: bool,
}

struct AudioDecoderState {
    codec: *mut OH_AVCodec,
    renderer: *mut OH_AudioRenderer,
    pcm_queue: VecDeque<Vec<u8>>,
    pcm_offset: usize,
    logged_output: bool,
    logged_render: bool,
    pcm_only: bool,
    started: bool,
    warmup_drop_buffers: u8,
}

unsafe impl Send for StreamDecoderState {}
unsafe impl Sync for StreamDecoderState {}

impl StreamDecoderState {
    fn new(component_id: String) -> Self {
        Self {
            component_id,
            need_video_keyframe: true,
            video_codec_prefix_sent: false,
            gate_audio_until_video: true,
            gate_audio_deadline: Some(Instant::now() + Duration::from_secs(2)),
            last_surface_id: None,
            user_data: ptr::null_mut(),
            volume: 1.0,
            video: None,
            audio: None,
            last_video_config: None,
            last_audio_config: None,
        }
    }

    fn wrapper(&self) -> Option<&StreamDecoderWrapper> {
        if self.user_data.is_null() {
            return None;
        }
        Some(unsafe { &*(self.user_data as *const StreamDecoderWrapper) })
    }

    fn reset_soft(&mut self) {
        let video_config = self.last_video_config.clone();
        let audio_config = self.last_audio_config.clone();
        let user_data = self.user_data;

        if let Some(mut video_state) = self.video.take() {
            // Reset the codec pipeline (workaround for devices that wedge after underflow).
            video_state.stop();
        }
        if let Some(mut audio_state) = self.audio.take() {
            audio_state.stop();
        }

        if let Some(video_state) = self.video.as_mut() {
            video_state.logged_output = false;
        }
        if let Some(audio_state) = self.audio.as_mut() {
            audio_state.pcm_queue.clear();
            audio_state.pcm_offset = 0;
            audio_state.logged_output = false;
            audio_state.logged_render = false;
        }
        self.need_video_keyframe = true;
        self.video_codec_prefix_sent = false;
        self.gate_audio_until_video = true;
        self.gate_audio_deadline = Some(Instant::now() + Duration::from_secs(2));
        if let Some(wrapper) = self.wrapper() {
            wrapper.reset_flow_state();
        }

        // Attempt to reconfigure decoders in-place using the last known configs. If the surface is
        // not ready yet, configure_video() will just store the config and return Ok(()).
        if let Some(config) = video_config {
            let _ = self.configure_video(config, user_data);
        }
        if let Some(config) = audio_config {
            let _ = self.configure_audio(config, user_data);
        }
    }

    fn set_volume(&mut self, volume: f32) -> Result<(), Error> {
        let volume = volume.clamp(0.0, 1.0);
        self.volume = volume;
        if let Some(audio_state) = self.audio.as_mut()
            && !audio_state.renderer.is_null()
        {
            let result = unsafe { OH_AudioRenderer_SetVolume(audio_state.renderer, volume) };
            if result != AUDIOSTREAM_SUCCESS {
                return Err(Error::internal(format!(
                    "OH_AudioRenderer_SetVolume failed: {}",
                    result
                )));
            }
        }
        Ok(())
    }

    fn configure_video(
        &mut self,
        config: VideoStreamConfig,
        user_data: *mut c_void,
    ) -> Result<(), Error> {
        self.user_data = user_data;
        let config_is_unchanged = self
            .last_video_config
            .as_ref()
            .is_some_and(|prev| self.video.is_some() && prev == &config);
        // Persist the most recent config even if we cannot configure immediately (e.g. surface not
        // ready yet). This allows us to retry configuration when the surface arrives.
        self.last_video_config = Some(config.clone());
        // After any (re)configuration we must wait for a fresh keyframe; surface rebinds and
        // decoder resets can drop frames mid-GOP and otherwise lead to a persistent black screen.
        self.need_video_keyframe = true;
        self.video_codec_prefix_sent = false;
        self.gate_audio_until_video = true;
        self.gate_audio_deadline = Some(Instant::now() + Duration::from_secs(2));
        if !matches!(
            config.format,
            crate::traits::stream_decoder::VideoFormat::AnnexB
                | crate::traits::stream_decoder::VideoFormat::Avcc
        ) {
            return Err(Error::internal(
                "Harmony decoder expects AnnexB/Avcc format".to_string(),
            ));
        }

        let Some(surface_id) = lookup_surface_id(&self.component_id) else {
            // Surface may not exist yet when the stream provider starts (e.g. first render pass).
            // Treat this as "pending" rather than an error, otherwise stream providers may stop
            // the sink and the UI will get stuck in a permanent loading state.
            log::info!(
                "[Harmony.StreamDecoder] surface not ready yet for {}, delaying video configure",
                self.component_id
            );
            return Ok(());
        };
        let surface_changed = match self.last_surface_id.as_deref() {
            Some(prev) => prev != surface_id.as_str(),
            None => true,
        };
        if config_is_unchanged && !surface_changed {
            return Ok(());
        }
        self.last_surface_id = Some(surface_id.clone());
        if let Some(wrapper) = self.wrapper() {
            wrapper.reset_flow_state();
        }
        if let Some(mut existing) = self.video.take() {
            log::info!(
                "[Harmony.StreamDecoder] reconfiguring video decoder for {}",
                self.component_id
            );
            let _destroying_guard = if self.user_data.is_null() {
                None
            } else {
                Some(
                    unsafe { &*(self.user_data as *const StreamDecoderWrapper) }.destroying_guard(),
                )
            };
            existing.stop();
        }
        let window = create_native_window_from_surface_id(&surface_id)?;

        let codec = unsafe { OH_VideoDecoder_CreateByMime(video_mime(config.codec)) };
        if codec.is_null() {
            unsafe { OH_NativeWindow_DestroyNativeWindow(window) };
            return Err(Error::internal(
                "Failed to create video decoder".to_string(),
            ));
        }

        let callback = OH_AVCodecCallback {
            onError: Some(on_codec_error),
            onStreamChanged: Some(on_stream_changed),
            onNeedInputBuffer: Some(on_need_input_buffer),
            onNewOutputBuffer: Some(on_new_output_buffer),
        };
        if let Err(err) = check_av_result(
            unsafe { OH_VideoDecoder_RegisterCallback(codec, callback, user_data) },
            "OH_VideoDecoder_RegisterCallback",
        ) {
            cleanup_decoder(codec, window);
            return Err(err);
        }

        let width = config.width.unwrap_or(0) as i32;
        let height = config.height.unwrap_or(0) as i32;
        if width <= 0 || height <= 0 {
            log::warn!(
                "[Harmony.StreamDecoder] width/height missing for {}, decoder may fail",
                self.component_id
            );
        }
        let format =
            unsafe { OH_AVFormat_CreateVideoFormat(video_mime(config.codec), width, height) };
        if format.is_null() {
            unsafe {
                OH_VideoDecoder_Destroy(codec);
                OH_NativeWindow_DestroyNativeWindow(window);
            }
            return Err(Error::internal("Failed to create video format".to_string()));
        }

        let pixel_format_set = unsafe {
            OH_AVFormat_SetIntValue(
                format,
                OH_MD_KEY_PIXEL_FORMAT,
                AV_PIXEL_FORMAT_SURFACE_FORMAT,
            )
        };
        if !pixel_format_set {
            log::warn!("[Harmony.StreamDecoder] Failed to set pixel format");
        }

        // Harmony codec-config: for AVCC input, prefer avcC; for AnnexB input, use start-code SPS/PPS(/VPS).
        // Some devices fail to decode AVCC samples in raw decoder mode; for those, we fall back
        // to AnnexB by converting frames and providing AnnexB CSD.
        let force_annexb = self
            .wrapper()
            .is_some_and(|wrapper| wrapper.video_force_annexb.load(Ordering::Acquire));
        let (codec_config_kind, codec_config) = if force_annexb {
            ("annexb_csd(forced)", build_codec_config(&config))
        } else if matches!(
            config.format,
            crate::traits::stream_decoder::VideoFormat::Avcc
        ) && matches!(
            config.codec,
            crate::traits::stream_decoder::VideoCodec::H264
        ) {
            ("avcC", build_avcc_config(&config))
        } else {
            ("annexb_csd", build_codec_config(&config))
        };
        if codec_config.is_empty() {
            log::warn!(
                "[Harmony.StreamDecoder] codec config missing for {} (sps/pps/vps empty?)",
                self.component_id
            );
        }
        let config_set = if !codec_config.is_empty() {
            unsafe {
                OH_AVFormat_SetBuffer(
                    format,
                    OH_MD_KEY_CODEC_CONFIG,
                    codec_config.as_ptr(),
                    codec_config.len(),
                )
            }
        } else {
            false
        };
        log::info!(
            "[Harmony.StreamDecoder] codec config set: kind={} format={:?} codec={:?} len={} set={}",
            codec_config_kind,
            config.format,
            config.codec,
            codec_config.len(),
            config_set
        );

        let configure_result = check_av_result(
            unsafe { OH_VideoDecoder_Configure(codec, format) },
            "OH_VideoDecoder_Configure",
        );
        unsafe { OH_AVFormat_Destroy(format) };
        if let Err(err) = configure_result {
            cleanup_decoder(codec, window);
            return Err(err);
        }

        if let Err(err) = set_decoder_surface_with_retry(codec, window, &self.component_id) {
            cleanup_decoder(codec, window);
            return Err(err);
        }

        if let Err(err) = check_av_result(
            unsafe { OH_VideoDecoder_Prepare(codec) },
            "OH_VideoDecoder_Prepare",
        ) {
            cleanup_decoder(codec, window);
            return Err(err);
        }

        let video_state = VideoDecoderState {
            codec,
            window,
            logged_output: false,
            started: false,
        };

        self.video = Some(video_state);
        Ok(())
    }

    fn configure_audio(
        &mut self,
        config: AudioStreamConfig,
        user_data: *mut c_void,
    ) -> Result<(), Error> {
        self.user_data = user_data;
        if let Some(prev) = self.last_audio_config.as_ref()
            && self.audio.is_some()
            && prev == &config
        {
            return Ok(());
        }
        if let Some(wrapper) = self.wrapper() {
            wrapper
                .logged_first_audio_input
                .store(false, Ordering::Release);
            wrapper
                .logged_audio_underflow
                .store(false, Ordering::Release);
            if let Ok(mut q) = wrapper.audio_queue.lock() {
                q.clear();
            }
        }
        if let Some(mut existing) = self.audio.take() {
            log::info!(
                "[Harmony.StreamDecoder] reconfiguring audio decoder for {}",
                self.component_id
            );
            let _destroying_guard = if self.user_data.is_null() {
                None
            } else {
                Some(
                    unsafe { &*(self.user_data as *const StreamDecoderWrapper) }.destroying_guard(),
                )
            };
            existing.stop();
        }

        let sample_rate = match config.sample_rate {
            Some(rate) if rate > 0 => rate as i32,
            _ => {
                log::warn!(
                    "[Harmony.StreamDecoder] sample_rate missing for {}, defaulting to 44100",
                    self.component_id
                );
                44_100
            }
        };
        let channels = match config.channels {
            Some(ch) if ch > 0 => ch as i32,
            _ => {
                log::warn!(
                    "[Harmony.StreamDecoder] channels missing for {}, defaulting to 2",
                    self.component_id
                );
                2
            }
        };

        if matches!(config.codec, AudioCodec::PcmS16le) {
            log::info!(
                "[Harmony.StreamDecoder] configuring PCM audio: sample_rate={}, channels={}",
                sample_rate,
                channels
            );
            let renderer = create_audio_renderer(sample_rate, channels, user_data)?;
            if let Err(err) = check_audio_result(
                unsafe { OH_AudioRenderer_Start(renderer) },
                "OH_AudioRenderer_Start",
            ) {
                unsafe {
                    let _ = OH_AudioRenderer_Release(renderer);
                }
                return Err(err);
            }
            let audio_state = AudioDecoderState {
                codec: ptr::null_mut(),
                renderer,
                pcm_queue: VecDeque::new(),
                pcm_offset: 0,
                logged_output: false,
                logged_render: false,
                pcm_only: true,
                started: true,
                warmup_drop_buffers: 0,
            };
            self.audio = Some(audio_state);
            self.last_audio_config = Some(config);
            let _ = self.set_volume(self.volume);
            return Ok(());
        }

        let codec = unsafe { OH_AudioCodec_CreateByMime(OH_AVCODEC_MIMETYPE_AUDIO_AAC, false) };
        if codec.is_null() {
            return Err(Error::internal(
                "Failed to create audio decoder".to_string(),
            ));
        }

        let callback = OH_AVCodecCallback {
            onError: Some(on_codec_error),
            onStreamChanged: Some(on_stream_changed),
            onNeedInputBuffer: Some(on_audio_need_input_buffer),
            onNewOutputBuffer: Some(on_audio_new_output_buffer),
        };
        if let Err(err) = check_av_result(
            unsafe { OH_AudioCodec_RegisterCallback(codec, callback, user_data) },
            "OH_AudioCodec_RegisterCallback",
        ) {
            unsafe {
                let _ = OH_AudioCodec_Destroy(codec);
            }
            return Err(err);
        }

        let format = unsafe {
            OH_AVFormat_CreateAudioFormat(OH_AVCODEC_MIMETYPE_AUDIO_AAC, sample_rate, channels)
        };
        if format.is_null() {
            unsafe {
                let _ = OH_AudioCodec_Destroy(codec);
            }
            return Err(Error::internal("Failed to create audio format".to_string()));
        }

        let adts_flag = if config.aac_is_adts {
            AAC_IS_ADTS_TRUE
        } else {
            AAC_IS_ADTS_FALSE
        };
        let adts_set = unsafe { OH_AVFormat_SetIntValue(format, OH_MD_KEY_AAC_IS_ADTS, adts_flag) };
        if !adts_set {
            log::warn!("[Harmony.StreamDecoder] Failed to set AAC_IS_ADTS flag");
        }

        let sample_format_set = unsafe {
            OH_AVFormat_SetIntValue(
                format,
                OH_MD_KEY_AUDIO_SAMPLE_FORMAT,
                AUDIO_CODEC_SAMPLE_FORMAT_S16LE,
            )
        };
        if !sample_format_set {
            log::warn!("[Harmony.StreamDecoder] Failed to set audio sample format");
        }

        let codec_config = config.audio_specific_config.clone();
        if !config.aac_is_adts && !codec_config.is_empty() {
            let config_set = unsafe {
                OH_AVFormat_SetBuffer(
                    format,
                    OH_MD_KEY_CODEC_CONFIG,
                    codec_config.as_ptr(),
                    codec_config.len(),
                )
            };
            if !config_set {
                log::warn!("[Harmony.StreamDecoder] Failed to set audio codec config");
            }
        }

        let configure_result = check_av_result(
            unsafe { OH_AudioCodec_Configure(codec, format) },
            "OH_AudioCodec_Configure",
        );
        unsafe { OH_AVFormat_Destroy(format) };
        if let Err(err) = configure_result {
            unsafe {
                let _ = OH_AudioCodec_Destroy(codec);
            }
            return Err(err);
        }
        log::info!(
            "[Harmony.StreamDecoder] audio config: sample_rate={}, channels={}, adts={}, asc_len={}",
            sample_rate,
            channels,
            config.aac_is_adts,
            config.audio_specific_config.len()
        );

        if let Err(err) = check_av_result(
            unsafe { OH_AudioCodec_Prepare(codec) },
            "OH_AudioCodec_Prepare",
        ) {
            unsafe {
                let _ = OH_AudioCodec_Destroy(codec);
            }
            return Err(err);
        }

        let renderer = match create_audio_renderer(sample_rate, channels, user_data) {
            Ok(renderer) => renderer,
            Err(err) => {
                unsafe {
                    let _ = OH_AudioCodec_Destroy(codec);
                }
                return Err(err);
            }
        };
        if let Err(err) = check_audio_result(
            unsafe { OH_AudioRenderer_Start(renderer) },
            "OH_AudioRenderer_Start",
        ) {
            unsafe {
                let _ = OH_AudioRenderer_Release(renderer);
                let _ = OH_AudioCodec_Stop(codec);
                let _ = OH_AudioCodec_Destroy(codec);
            }
            return Err(err);
        }

        let audio_state = AudioDecoderState {
            codec,
            renderer,
            pcm_queue: VecDeque::new(),
            pcm_offset: 0,
            logged_output: false,
            logged_render: false,
            pcm_only: false,
            started: false,
            // Some cameras/devices emit a brief noisy burst right after decoder start or stream
            // switch. Drop the first couple of decoded PCM buffers to avoid an audible squeal.
            warmup_drop_buffers: 2,
        };

        self.audio = Some(audio_state);
        self.last_audio_config = Some(config);
        let _ = self.set_volume(self.volume);
        Ok(())
    }

    fn enqueue_video(&mut self, frame: VideoFrame) -> Result<Option<*mut OH_AVCodec>, Error> {
        if frame.data.is_empty() {
            return Ok(None);
        }
        let mut is_keyframe = frame.keyframe;
        if !is_keyframe && let Some(config) = self.last_video_config.as_ref() {
            is_keyframe = detect_keyframe(config, &frame.data);
        }
        let wrapper_ptr = self.user_data as *const StreamDecoderWrapper;
        if wrapper_ptr.is_null() {
            return Ok(None);
        }
        // SAFETY: user_data is an Arc<StreamDecoderWrapper> pointer stored by the decoder handle.
        let wrapper = unsafe { &*wrapper_ptr };
        let Some(video_state) = self.video.as_mut() else {
            // Video decoder can legitimately be unconfigured if the surface isn't ready yet.
            // Drop frames until we can configure (a future surface bind will retry).
            self.need_video_keyframe = true;
            self.gate_audio_until_video = true;
            return Ok(None);
        };

        if self.need_video_keyframe {
            if !is_keyframe {
                return Ok(None);
            }
            self.need_video_keyframe = false;
            // Keep audio gated until we actually render a video frame (not just receive a keyframe),
            // otherwise camera/quality switches can briefly become "audio-only".
        }

        let mut flags = 0u32;
        if is_keyframe {
            flags |= AVCODEC_BUFFER_FLAGS_SYNC_FRAME;
        }

        let mut data = frame.data;
        let mut data_is_annexb = looks_like_annexb(&data);
        let force_annexb = wrapper.video_force_annexb.load(Ordering::Acquire);
        if force_annexb && let Some(config) = self.last_video_config.as_ref() {
            if matches!(
                config.format,
                crate::traits::stream_decoder::VideoFormat::Avcc
            ) && !data_is_annexb
            {
                let nal_length_size = config.nal_length_size.unwrap_or(4);
                if let Some(converted) = avcc_to_annexb(nal_length_size, &data) {
                    data = converted;
                    data_is_annexb = true;
                }
            }
            if is_keyframe && !self.video_codec_prefix_sent && data_is_annexb {
                let prefix = build_codec_config(config);
                if !prefix.is_empty() {
                    let mut combined = Vec::with_capacity(prefix.len() + data.len());
                    combined.extend_from_slice(&prefix);
                    combined.extend_from_slice(&data);
                    data = combined;
                }
                self.video_codec_prefix_sent = true;
            }
        }

        let queued_len = match wrapper.video_queue.lock() {
            Ok(mut q) => {
                let now = now_ms();
                wrapper.last_video_enqueue_ms.store(now, Ordering::Release);
                if wrapper.video_started_at_ms.load(Ordering::Acquire) == 0 {
                    wrapper.video_started_at_ms.store(now, Ordering::Release);
                }
                q.push_back(QueuedFrame {
                    data,
                    // Harmony codec buffer timestamps are in microseconds. Use normalized `dts_ms`
                    // from the provider and convert to micros to keep values small and monotonic.
                    pts_us: (frame.dts_ms as i64).saturating_mul(1000),
                    flags,
                });
                let timeline_ms = if frame.pts_ms > 0 {
                    frame.pts_ms
                } else {
                    frame.dts_ms
                };
                let timeline_us = (timeline_ms as i64).saturating_mul(1000);
                wrapper.last_video_pts.store(timeline_us, Ordering::Release);
                q.len()
            }
            Err(_) => {
                return Err(Error::internal(
                    "Stream decoder video queue lock poisoned".to_string(),
                ));
            }
        };
        // Clear underflow log flag only after we rebuild a small backlog, to avoid log spam when
        // the codec requests buffers in bursts.
        if queued_len >= 8 {
            wrapper
                .logged_video_underflow
                .store(false, Ordering::Release);
        }
        if queued_len > MAX_QUEUED_VIDEO_FRAMES {
            wrapper.reset_flow_state();
            self.need_video_keyframe = true;
            self.gate_audio_until_video = true;
            self.gate_audio_deadline = Some(Instant::now() + Duration::from_secs(2));
            return Ok(None);
        }

        // Harmony codecs often request multiple input buffers immediately after `Start`. If we
        // start too early, we underflow and some devices never recover to a steady decode/output.
        // Start after a modest prebuffer; additional protections exist for bursty callbacks and
        // underflow recovery (wait-before-underflow, empty buffer release, watchdog reset).
        //
        // NOTE: Keep this relatively small to reduce "first frame" latency compared to other
        // platforms; the underflow recovery logic is designed to handle occasional jitter.
        const VIDEO_START_THRESHOLD: usize = 12;
        if !video_state.started && queued_len >= VIDEO_START_THRESHOLD {
            video_state.started = true;
            return Ok(Some(video_state.codec));
        }
        Ok(None)
    }

    fn enqueue_audio(&mut self, frame: AudioFrame) -> Result<Option<*mut OH_AVCodec>, Error> {
        if frame.data.is_empty() {
            return Ok(None);
        }
        let wrapper_ptr = self.user_data as *const StreamDecoderWrapper;
        if wrapper_ptr.is_null() {
            return Ok(None);
        }
        // SAFETY: user_data is an Arc<StreamDecoderWrapper> pointer stored by the decoder handle.
        let wrapper = unsafe { &*wrapper_ptr };
        if self.gate_audio_until_video {
            // Avoid "audio-only" playback when the video surface/decoder isn't ready yet (switching
            // cameras, surface rebind, etc.). Audio resumes once we actually render a video frame.
            if wrapper.video_received_frame.load(Ordering::Acquire) {
                self.gate_audio_until_video = false;
                self.gate_audio_deadline = None;
            } else if let Some(deadline) = self.gate_audio_deadline {
                if Instant::now() < deadline {
                    return Ok(None);
                }
                // If video is taking too long (unsupported codec / no keyframe), prefer audio-only
                // over permanent silence.
                self.gate_audio_until_video = false;
                self.gate_audio_deadline = None;
            } else {
                return Ok(None);
            }
        }
        let Some(audio_state) = self.audio.as_mut() else {
            // Audio decoder may not be configured yet (e.g. during initial probe). Drop until ready.
            return Ok(None);
        };

        if audio_state.pcm_only {
            audio_state.pcm_queue.push_back(frame.data);
            return Ok(None);
        }
        if audio_state.codec.is_null() {
            return Ok(None);
        }
        let queued_len = match wrapper.audio_queue.lock() {
            Ok(mut q) => {
                wrapper
                    .last_audio_enqueue_ms
                    .store(now_ms(), Ordering::Release);
                q.push_back(QueuedFrame {
                    data: frame.data,
                    pts_us: (frame.dts_ms as i64).saturating_mul(1000),
                    flags: 0,
                });
                q.len()
            }
            Err(_) => {
                return Err(Error::internal(
                    "Stream decoder audio queue lock poisoned".to_string(),
                ));
            }
        };
        if queued_len >= 4 {
            wrapper
                .logged_audio_underflow
                .store(false, Ordering::Release);
        }
        if queued_len > MAX_QUEUED_AUDIO_FRAMES {
            if let Ok(mut q) = wrapper.audio_queue.lock() {
                q.clear();
            }
            return Ok(None);
        }
        // Same rationale as video: prebuffer enough AAC frames to satisfy the initial burst of
        // input-buffer callbacks, otherwise some devices stall.
        const AUDIO_START_THRESHOLD: usize = 8;
        if !audio_state.started && queued_len >= AUDIO_START_THRESHOLD {
            audio_state.started = true;
            return Ok(Some(audio_state.codec));
        }
        Ok(None)
    }

    fn on_new_output_buffer(&mut self, index: u32, render_result: i32) {
        if let Some(video_state) = self.video.as_mut()
            && !video_state.logged_output
        {
            video_state.logged_output = true;
            log::info!(
                "[Harmony.StreamDecoder] first video output buffer: index={} for {} (result={})",
                index,
                self.component_id,
                render_result
            );
        }
        if render_result != AV_ERR_OK {
            log::warn!(
                "[Harmony.StreamDecoder] render output buffer failed for {}: {}",
                self.component_id,
                render_result
            );
        }
    }

    fn on_audio_new_output_buffer(
        &mut self,
        codec: *mut OH_AVCodec,
        index: u32,
        buffer: *mut OH_AVBuffer,
    ) {
        if buffer.is_null() {
            return;
        }
        let audio_state = match self.audio.as_mut() {
            Some(state) => state,
            None => {
                unsafe {
                    let _ = OH_AudioCodec_FreeOutputBuffer(codec, index);
                }
                return;
            }
        };
        if audio_state.codec.is_null() {
            unsafe {
                let _ = OH_AudioCodec_FreeOutputBuffer(codec, index);
            }
            return;
        }

        let mut attr = OH_AVCodecBufferAttr {
            pts: 0,
            size: 0,
            offset: 0,
            flags: 0,
        };
        let attr_result = check_av_result(
            unsafe { OH_AVBuffer_GetBufferAttr(buffer, &mut attr) },
            "OH_AVBuffer_GetBufferAttr",
        );
        if attr_result.is_err() {
            unsafe {
                let _ = OH_AudioCodec_FreeOutputBuffer(codec, index);
            }
            return;
        }
        if attr.size <= 0 {
            unsafe {
                let _ = OH_AudioCodec_FreeOutputBuffer(codec, index);
            }
            return;
        }
        if audio_state.warmup_drop_buffers > 0 {
            audio_state.warmup_drop_buffers = audio_state.warmup_drop_buffers.saturating_sub(1);
            unsafe {
                let _ = OH_AudioCodec_FreeOutputBuffer(codec, index);
            }
            return;
        }

        let addr = unsafe { OH_AVBuffer_GetAddr(buffer) };
        if !addr.is_null() {
            let offset = attr.offset.max(0) as usize;
            let size = attr.size as usize;
            unsafe {
                let slice = std::slice::from_raw_parts(addr.add(offset), size);
                audio_state.pcm_queue.push_back(slice.to_vec());
            }
            if !audio_state.logged_output {
                audio_state.logged_output = true;
                log::info!(
                    "[Harmony.StreamDecoder] first audio output buffer: index={} size={} for {}",
                    index,
                    size,
                    self.component_id
                );
            }
        }

        unsafe {
            let _ = OH_AudioCodec_FreeOutputBuffer(codec, index);
        }
    }

    fn on_audio_render_write(&mut self, output: &mut [u8]) -> usize {
        if let Some(audio_state) = self.audio.as_mut() {
            let written = audio_state.fill_output(output);
            if written > 0 && !audio_state.logged_render {
                audio_state.logged_render = true;
                log::info!(
                    "[Harmony.StreamDecoder] first audio render write: {} bytes for {}",
                    written,
                    self.component_id
                );
            }
            return written;
        }
        0
    }

    fn stop(&mut self) {
        if let Some(wrapper) = self.wrapper() {
            wrapper.reset_flow_state();
        }
        let _destroying_guard = if self.user_data.is_null() {
            None
        } else {
            Some(unsafe { &*(self.user_data as *const StreamDecoderWrapper) }.destroying_guard())
        };
        if let Some(mut video_state) = self.video.take() {
            video_state.stop();
        }
        if let Some(mut audio_state) = self.audio.take() {
            audio_state.stop();
        }
        self.last_surface_id = None;
        self.last_video_config = None;
        self.last_audio_config = None;
        self.video_codec_prefix_sent = false;
    }
}

fn detect_keyframe(config: &VideoStreamConfig, data: &[u8]) -> bool {
    match config.format {
        crate::traits::stream_decoder::VideoFormat::AnnexB => {
            detect_keyframe_annexb(config.codec, data)
        }
        crate::traits::stream_decoder::VideoFormat::Avcc => {
            let nal_length_size = config.nal_length_size.unwrap_or(4);
            detect_keyframe_avcc(config.codec, nal_length_size, data)
        }
    }
}

fn detect_keyframe_annexb(codec: crate::traits::stream_decoder::VideoCodec, data: &[u8]) -> bool {
    let mut i = 0usize;
    while i + 3 < data.len() {
        let (start, header_offset) = if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            (i, 3)
        } else if i + 4 < data.len()
            && data[i] == 0
            && data[i + 1] == 0
            && data[i + 2] == 0
            && data[i + 3] == 1
        {
            (i, 4)
        } else {
            i += 1;
            continue;
        };

        let header_index = start + header_offset;
        if header_index >= data.len() {
            break;
        }
        if is_keyframe_nal(codec, data[header_index]) {
            return true;
        }
        i = header_index;
    }
    false
}

fn detect_keyframe_avcc(
    codec: crate::traits::stream_decoder::VideoCodec,
    nal_length_size: u8,
    data: &[u8],
) -> bool {
    let len_size = match nal_length_size {
        1..=4 => nal_length_size as usize,
        _ => 4,
    };
    let mut pos = 0usize;
    while pos + len_size <= data.len() {
        let mut nal_len: usize = 0;
        for _ in 0..len_size {
            nal_len = (nal_len << 8) | data[pos] as usize;
            pos += 1;
        }
        if nal_len == 0 {
            continue;
        }
        if pos + nal_len > data.len() {
            break;
        }
        if is_keyframe_nal(codec, data[pos]) {
            return true;
        }
        pos += nal_len;
    }
    false
}

fn avcc_to_annexb(nal_length_size: u8, data: &[u8]) -> Option<Vec<u8>> {
    let len_size = match nal_length_size {
        1..=4 => nal_length_size as usize,
        _ => 4,
    };
    let mut pos = 0usize;
    let mut out = Vec::with_capacity(data.len().saturating_add(64));
    while pos + len_size <= data.len() {
        let mut nal_len: usize = 0;
        for _ in 0..len_size {
            nal_len = (nal_len << 8) | data[pos] as usize;
            pos += 1;
        }
        if nal_len == 0 {
            continue;
        }
        if pos + nal_len > data.len() {
            return None;
        }
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(&data[pos..pos + nal_len]);
        pos += nal_len;
    }
    if out.is_empty() { None } else { Some(out) }
}

fn is_keyframe_nal(codec: crate::traits::stream_decoder::VideoCodec, nal_header: u8) -> bool {
    match codec {
        crate::traits::stream_decoder::VideoCodec::H264 => (nal_header & 0x1F) == 5,
        crate::traits::stream_decoder::VideoCodec::H265 => {
            let nal_type = (nal_header >> 1) & 0x3F;
            matches!(nal_type, 16..=21)
        }
    }
}

impl VideoDecoderState {
    fn stop(&mut self) {
        unsafe {
            let _ = OH_VideoDecoder_Stop(self.codec);
            let _ = OH_VideoDecoder_Destroy(self.codec);
            if !self.window.is_null() {
                OH_NativeWindow_DestroyNativeWindow(self.window);
            }
        }
        self.codec = ptr::null_mut();
        self.window = ptr::null_mut();
    }
}

impl AudioDecoderState {
    fn fill_output(&mut self, output: &mut [u8]) -> usize {
        let mut written = 0;
        while written < output.len() {
            let (chunk_len, offset) = match self.pcm_queue.front() {
                Some(chunk) => (chunk.len(), self.pcm_offset),
                None => break,
            };
            if offset >= chunk_len {
                self.pcm_queue.pop_front();
                self.pcm_offset = 0;
                continue;
            }

            let available = chunk_len - offset;
            let to_copy = std::cmp::min(available, output.len() - written);
            if let Some(chunk) = self.pcm_queue.front() {
                output[written..written + to_copy]
                    .copy_from_slice(&chunk[offset..offset + to_copy]);
            }
            written += to_copy;
            self.pcm_offset += to_copy;

            if self.pcm_offset >= chunk_len {
                self.pcm_queue.pop_front();
                self.pcm_offset = 0;
            }
        }
        written
    }

    fn stop(&mut self) {
        unsafe {
            if !self.renderer.is_null() {
                let _ = OH_AudioRenderer_Stop(self.renderer);
                let _ = OH_AudioRenderer_Release(self.renderer);
            }
            if !self.codec.is_null() {
                let _ = OH_AudioCodec_Stop(self.codec);
                let _ = OH_AudioCodec_Destroy(self.codec);
            }
        }
        self.codec = ptr::null_mut();
        self.renderer = ptr::null_mut();
        self.pcm_queue.clear();
        self.pcm_offset = 0;
    }
}

fn fill_input_buffer(
    codec: *mut OH_AVCodec,
    index: u32,
    buffer: *mut OH_AVBuffer,
    frame: QueuedFrame,
) -> Result<(), Error> {
    if buffer.is_null() {
        return Err(Error::internal("Input buffer is null".to_string()));
    }
    let capacity = unsafe { OH_AVBuffer_GetCapacity(buffer) };
    if capacity <= 0 || frame.data.len() > capacity as usize {
        return Err(Error::internal(format!(
            "Input buffer too small: {} < {}",
            capacity,
            frame.data.len()
        )));
    }
    let addr = unsafe { OH_AVBuffer_GetAddr(buffer) };
    if addr.is_null() {
        return Err(Error::internal("Input buffer addr is null".to_string()));
    }

    unsafe {
        ptr::copy_nonoverlapping(frame.data.as_ptr(), addr, frame.data.len());
    }

    let attr = OH_AVCodecBufferAttr {
        pts: frame.pts_us,
        size: frame.data.len() as i32,
        offset: 0,
        flags: frame.flags,
    };
    check_av_result(
        unsafe { OH_AVBuffer_SetBufferAttr(buffer, &attr) },
        "OH_AVBuffer_SetBufferAttr",
    )?;
    check_av_result(
        unsafe { OH_VideoDecoder_PushInputBuffer(codec, index) },
        "OH_VideoDecoder_PushInputBuffer",
    )?;
    Ok(())
}

fn fill_audio_input_buffer(
    codec: *mut OH_AVCodec,
    index: u32,
    buffer: *mut OH_AVBuffer,
    frame: QueuedFrame,
) -> Result<(), Error> {
    if buffer.is_null() {
        return Err(Error::internal("Audio input buffer is null".to_string()));
    }
    let capacity = unsafe { OH_AVBuffer_GetCapacity(buffer) };
    if capacity <= 0 || frame.data.len() > capacity as usize {
        return Err(Error::internal(format!(
            "Audio input buffer too small: {} < {}",
            capacity,
            frame.data.len()
        )));
    }
    let addr = unsafe { OH_AVBuffer_GetAddr(buffer) };
    if addr.is_null() {
        return Err(Error::internal(
            "Audio input buffer addr is null".to_string(),
        ));
    }

    unsafe {
        ptr::copy_nonoverlapping(frame.data.as_ptr(), addr, frame.data.len());
    }

    let attr = OH_AVCodecBufferAttr {
        pts: frame.pts_us,
        size: frame.data.len() as i32,
        offset: 0,
        flags: frame.flags,
    };
    check_av_result(
        unsafe { OH_AVBuffer_SetBufferAttr(buffer, &attr) },
        "OH_AVBuffer_SetBufferAttr(audio)",
    )?;
    check_av_result(
        unsafe { OH_AudioCodec_PushInputBuffer(codec, index) },
        "OH_AudioCodec_PushInputBuffer",
    )?;
    Ok(())
}

fn cleanup_decoder(codec: *mut OH_AVCodec, window: *mut OHNativeWindow) {
    unsafe {
        if !codec.is_null() {
            let _ = OH_VideoDecoder_Destroy(codec);
        }
        if !window.is_null() {
            OH_NativeWindow_DestroyNativeWindow(window);
        }
    }
}

fn build_codec_config(config: &VideoStreamConfig) -> Vec<u8> {
    let mut data = Vec::new();
    let mut push_nal = |nal: &[u8]| {
        if !nal.is_empty() {
            data.extend_from_slice(&[0, 0, 0, 1]);
            data.extend_from_slice(nal);
        }
    };
    push_nal(&config.vps);
    push_nal(&config.sps);
    push_nal(&config.pps);
    data
}

fn build_avcc_config(config: &VideoStreamConfig) -> Vec<u8> {
    if !matches!(
        config.codec,
        crate::traits::stream_decoder::VideoCodec::H264
    ) {
        return Vec::new();
    }
    if config.sps.len() < 4 || config.pps.is_empty() {
        return Vec::new();
    }
    let nal_length_size = config.nal_length_size.unwrap_or(4).clamp(1, 4);
    let mut data = vec![
        1,             // configurationVersion
        config.sps[1], // AVCProfileIndication
        config.sps[2], // profile_compatibility
        config.sps[3], // AVCLevelIndication
    ];
    data.push(0xFC | (nal_length_size - 1)); // lengthSizeMinusOne
    data.push(0xE1); // numOfSequenceParameterSets (1)
    data.extend_from_slice(&(config.sps.len() as u16).to_be_bytes());
    data.extend_from_slice(&config.sps);
    data.push(1); // numOfPictureParameterSets
    data.extend_from_slice(&(config.pps.len() as u16).to_be_bytes());
    data.extend_from_slice(&config.pps);
    data
}

fn video_mime(codec: crate::traits::stream_decoder::VideoCodec) -> *const c_char {
    match codec {
        crate::traits::stream_decoder::VideoCodec::H264 => unsafe { OH_AVCODEC_MIMETYPE_VIDEO_AVC },
        crate::traits::stream_decoder::VideoCodec::H265 => unsafe {
            OH_AVCODEC_MIMETYPE_VIDEO_HEVC
        },
    }
}

pub fn create_player(component_id: &str) -> Result<i64, Error> {
    if let Some(existing) = get_player(component_id)
        && let Ok(p) = existing.lock()
    {
        return Ok(p.as_ptr() as i64);
    }

    let player = NativeVideoPlayer::new(component_id)?;
    let ptr = player.as_ptr() as i64;
    let manager = get_player_manager();
    let mut players = manager
        .write()
        .map_err(|_| Error::internal("Failed to acquire player manager lock".to_string()))?;
    players.insert(component_id.to_string(), Arc::new(Mutex::new(player)));
    Ok(ptr)
}

pub fn get_player(component_id: &str) -> Option<Arc<Mutex<NativeVideoPlayer>>> {
    let manager = get_player_manager();
    let players = manager.read().ok()?;
    players.get(component_id).cloned()
}

pub fn destroy_player(component_id: &str) -> Result<(), Error> {
    let manager = get_player_manager();
    let mut players = manager
        .write()
        .map_err(|_| Error::internal("Failed to acquire player manager lock".to_string()))?;
    if let Some(player) = players.remove(component_id)
        && let Ok(mut p) = player.lock()
    {
        p.release()?;
    }
    drop(players);
    forget_audibility(component_id);
    Ok(())
}

/// Pauses a preview player, e.g. when another participant takes audio focus.
pub fn pause_player(component_id: &str) -> Result<(), Error> {
    let player = get_player(component_id)
        .ok_or_else(|| Error::internal(format!("Player not found: {}", component_id)))?;
    let mut p = player
        .lock()
        .map_err(|_| Error::internal("Failed to acquire player lock".to_string()))?;
    p.pause()
}

fn check_av_result(code: i32, context: &str) -> Result<(), Error> {
    if code == AV_ERR_OK {
        Ok(())
    } else {
        Err(Error::internal(format!("{} failed: {}", context, code)))
    }
}

fn set_decoder_surface_with_retry(
    codec: *mut OH_AVCodec,
    window: *mut OHNativeWindow,
    component_id: &str,
) -> Result<(), Error> {
    let mut attempt = 0u32;
    loop {
        let result = unsafe { OH_VideoDecoder_SetSurface(codec, window) };
        if result == AV_ERR_OK {
            if attempt > 0 {
                log::info!(
                    "[Harmony.StreamDecoder] SetSurface succeeded after {} retries for {}",
                    attempt,
                    component_id
                );
            }
            log::info!(
                "[Harmony.StreamDecoder] SetSurface ok for {} codec={:?} window={:?}",
                component_id,
                codec,
                window
            );
            return Ok(());
        }
        if result != AV_ERR_INVALID_STATE || attempt >= 5 {
            return Err(Error::internal(format!(
                "OH_VideoDecoder_SetSurface failed: {}",
                result
            )));
        }
        attempt += 1;
        log::warn!(
            "[Harmony.StreamDecoder] SetSurface retry {} for {} (err={})",
            attempt,
            component_id,
            result
        );
        std::thread::sleep(std::time::Duration::from_millis(50 * attempt as u64));
    }
}

fn refresh_stream_decoder_surface(component_id: &str) -> Result<(), Error> {
    let Some(wrapper) = lookup_stream_decoder(component_id) else {
        return Ok(());
    };
    let Some(surface_id) = lookup_surface_id(component_id) else {
        return Ok(());
    };

    let (codec, old_window) = {
        let state = wrapper
            .state
            .lock()
            .map_err(|_| Error::internal("Stream decoder lock poisoned".to_string()))?;
        let Some(video_state) = state.video.as_ref() else {
            return Ok(());
        };
        (video_state.codec, video_state.window)
    };

    if codec.is_null() {
        return Ok(());
    }
    let new_window = create_native_window_from_surface_id(&surface_id)?;
    if let Err(err) = set_decoder_surface_with_retry(codec, new_window, component_id) {
        unsafe { OH_NativeWindow_DestroyNativeWindow(new_window) };
        return Err(err);
    }

    let mut state = wrapper
        .state
        .lock()
        .map_err(|_| Error::internal("Stream decoder lock poisoned".to_string()))?;
    let Some(video_state) = state.video.as_mut() else {
        unsafe { OH_NativeWindow_DestroyNativeWindow(new_window) };
        return Ok(());
    };
    if video_state.codec != codec {
        unsafe { OH_NativeWindow_DestroyNativeWindow(new_window) };
        return Ok(());
    }
    if !old_window.is_null() && old_window != new_window {
        unsafe { OH_NativeWindow_DestroyNativeWindow(old_window) };
    }
    video_state.window = new_window;
    Ok(())
}

fn check_audio_result(code: i32, context: &str) -> Result<(), Error> {
    if code == AUDIOSTREAM_SUCCESS {
        Ok(())
    } else {
        Err(Error::internal(format!("{} failed: {}", context, code)))
    }
}

fn create_audio_renderer(
    sample_rate: i32,
    channels: i32,
    user_data: *mut c_void,
) -> Result<*mut OH_AudioRenderer, Error> {
    let mut builder: *mut OH_AudioStreamBuilder = ptr::null_mut();
    check_audio_result(
        unsafe { OH_AudioStreamBuilder_Create(&mut builder, AUDIOSTREAM_TYPE_RENDERER) },
        "OH_AudioStreamBuilder_Create",
    )?;
    if builder.is_null() {
        return Err(Error::internal("Audio stream builder is null".to_string()));
    }

    if let Err(err) = check_audio_result(
        unsafe { OH_AudioStreamBuilder_SetSamplingRate(builder, sample_rate) },
        "OH_AudioStreamBuilder_SetSamplingRate",
    ) {
        unsafe { OH_AudioStreamBuilder_Destroy(builder) };
        return Err(err);
    }
    if let Err(err) = check_audio_result(
        unsafe { OH_AudioStreamBuilder_SetChannelCount(builder, channels) },
        "OH_AudioStreamBuilder_SetChannelCount",
    ) {
        unsafe { OH_AudioStreamBuilder_Destroy(builder) };
        return Err(err);
    }
    if let Err(err) = check_audio_result(
        unsafe { OH_AudioStreamBuilder_SetSampleFormat(builder, AUDIOSTREAM_SAMPLE_S16LE) },
        "OH_AudioStreamBuilder_SetSampleFormat",
    ) {
        unsafe { OH_AudioStreamBuilder_Destroy(builder) };
        return Err(err);
    }
    if let Err(err) = check_audio_result(
        unsafe { OH_AudioStreamBuilder_SetRendererInfo(builder, AUDIOSTREAM_USAGE_MOVIE) },
        "OH_AudioStreamBuilder_SetRendererInfo",
    ) {
        unsafe { OH_AudioStreamBuilder_Destroy(builder) };
        return Err(err);
    }
    if let Err(err) = check_audio_result(
        unsafe { OH_AudioStreamBuilder_SetEncodingType(builder, AUDIOSTREAM_ENCODING_TYPE_RAW) },
        "OH_AudioStreamBuilder_SetEncodingType",
    ) {
        unsafe { OH_AudioStreamBuilder_Destroy(builder) };
        return Err(err);
    }
    if let Err(err) = check_audio_result(
        unsafe {
            OH_AudioStreamBuilder_SetRendererWriteDataCallback(
                builder,
                Some(on_audio_render_write),
                user_data,
            )
        },
        "OH_AudioStreamBuilder_SetRendererWriteDataCallback",
    ) {
        unsafe { OH_AudioStreamBuilder_Destroy(builder) };
        return Err(err);
    }

    let mut renderer: *mut OH_AudioRenderer = ptr::null_mut();
    let result = unsafe { OH_AudioStreamBuilder_GenerateRenderer(builder, &mut renderer) };
    unsafe { OH_AudioStreamBuilder_Destroy(builder) };
    check_audio_result(result, "OH_AudioStreamBuilder_GenerateRenderer")?;
    if renderer.is_null() {
        return Err(Error::internal("Audio renderer not created".to_string()));
    }
    let volume_result = unsafe { OH_AudioRenderer_SetVolume(renderer, 1.0) };
    if volume_result != AUDIOSTREAM_SUCCESS {
        log::warn!(
            "[Harmony.StreamDecoder] Failed to set renderer volume: {}",
            volume_result
        );
    }
    Ok(renderer)
}

type OhAvPlayerOnInfoCallback = Option<
    extern "C" fn(
        player: *mut OH_AVPlayer,
        info_type: i32,
        info_body: *mut OH_AVFormat,
        user_data: *mut c_void,
    ),
>;

#[repr(C)]
#[allow(non_snake_case)]
struct OH_AVCodecCallback {
    onError: Option<extern "C" fn(*mut OH_AVCodec, i32, *mut c_void)>,
    onStreamChanged: Option<extern "C" fn(*mut OH_AVCodec, *mut OH_AVFormat, *mut c_void)>,
    onNeedInputBuffer: Option<extern "C" fn(*mut OH_AVCodec, u32, *mut OH_AVBuffer, *mut c_void)>,
    onNewOutputBuffer: Option<extern "C" fn(*mut OH_AVCodec, u32, *mut OH_AVBuffer, *mut c_void)>,
}

#[link(name = "avplayer")]
unsafe extern "C" {
    fn OH_AVPlayer_Create() -> *mut OH_AVPlayer;
    fn OH_AVPlayer_SetURLSource(player: *mut OH_AVPlayer, url: *const c_char) -> i32;
    fn OH_AVPlayer_SetFDSource(player: *mut OH_AVPlayer, fd: i32, offset: i64, size: i64) -> i32;
    fn OH_AVPlayer_SetVideoSurface(player: *mut OH_AVPlayer, window: *mut OHNativeWindow) -> i32;
    fn OH_AVPlayer_Prepare(player: *mut OH_AVPlayer) -> i32;
    fn OH_AVPlayer_Play(player: *mut OH_AVPlayer) -> i32;
    fn OH_AVPlayer_Pause(player: *mut OH_AVPlayer) -> i32;
    fn OH_AVPlayer_Stop(player: *mut OH_AVPlayer) -> i32;
    fn OH_AVPlayer_Seek(player: *mut OH_AVPlayer, ms: i32, mode: i32) -> i32;
    fn OH_AVPlayer_SetVolume(player: *mut OH_AVPlayer, left: f32, right: f32) -> i32;
    fn OH_AVPlayer_SetLooping(player: *mut OH_AVPlayer, looping: bool) -> i32;
    fn OH_AVPlayer_GetCurrentTime(player: *mut OH_AVPlayer, time: *mut i32) -> i32;
    fn OH_AVPlayer_GetDuration(player: *mut OH_AVPlayer, duration: *mut i32) -> i32;
    fn OH_AVPlayer_GetVideoWidth(player: *mut OH_AVPlayer, width: *mut i32) -> i32;
    fn OH_AVPlayer_GetVideoHeight(player: *mut OH_AVPlayer, height: *mut i32) -> i32;
    fn OH_AVPlayer_Release(player: *mut OH_AVPlayer) -> i32;
    fn OH_AVPlayer_SetOnInfoCallback(
        player: *mut OH_AVPlayer,
        callback: OhAvPlayerOnInfoCallback,
        user_data: *mut c_void,
    ) -> i32;
}

#[link(name = "native_media_core")]
unsafe extern "C" {
    fn OH_AVFormat_GetIntValue(format: *mut OH_AVFormat, key: *const c_char, out: *mut i32)
    -> bool;
    fn OH_AVFormat_CreateAudioFormat(
        mime: *const c_char,
        sample_rate: i32,
        channel_count: i32,
    ) -> *mut OH_AVFormat;
    fn OH_AVFormat_CreateVideoFormat(
        mime: *const c_char,
        width: i32,
        height: i32,
    ) -> *mut OH_AVFormat;
    fn OH_AVFormat_Destroy(format: *mut OH_AVFormat);
    fn OH_AVFormat_SetIntValue(format: *mut OH_AVFormat, key: *const c_char, value: i32) -> bool;
    fn OH_AVFormat_SetBuffer(
        format: *mut OH_AVFormat,
        key: *const c_char,
        addr: *const u8,
        size: usize,
    ) -> bool;

    fn OH_AVBuffer_GetAddr(buffer: *mut OH_AVBuffer) -> *mut u8;
    fn OH_AVBuffer_GetCapacity(buffer: *mut OH_AVBuffer) -> i32;
    fn OH_AVBuffer_GetBufferAttr(buffer: *mut OH_AVBuffer, attr: *mut OH_AVCodecBufferAttr) -> i32;
    fn OH_AVBuffer_SetBufferAttr(
        buffer: *mut OH_AVBuffer,
        attr: *const OH_AVCodecBufferAttr,
    ) -> i32;
}

#[link(name = "native_media_vdec")]
unsafe extern "C" {
    fn OH_VideoDecoder_CreateByMime(mime: *const c_char) -> *mut OH_AVCodec;
    fn OH_VideoDecoder_RegisterCallback(
        codec: *mut OH_AVCodec,
        callback: OH_AVCodecCallback,
        user_data: *mut c_void,
    ) -> i32;
    fn OH_VideoDecoder_SetSurface(codec: *mut OH_AVCodec, window: *mut OHNativeWindow) -> i32;
    fn OH_VideoDecoder_Configure(codec: *mut OH_AVCodec, format: *mut OH_AVFormat) -> i32;
    fn OH_VideoDecoder_Prepare(codec: *mut OH_AVCodec) -> i32;
    fn OH_VideoDecoder_Start(codec: *mut OH_AVCodec) -> i32;
    fn OH_VideoDecoder_Stop(codec: *mut OH_AVCodec) -> i32;
    fn OH_VideoDecoder_Destroy(codec: *mut OH_AVCodec) -> i32;
    fn OH_VideoDecoder_PushInputBuffer(codec: *mut OH_AVCodec, index: u32) -> i32;
    fn OH_VideoDecoder_RenderOutputBuffer(codec: *mut OH_AVCodec, index: u32) -> i32;
}

#[link(name = "native_media_acodec")]
unsafe extern "C" {
    fn OH_AudioCodec_CreateByMime(mime: *const c_char, is_encoder: bool) -> *mut OH_AVCodec;
    fn OH_AudioCodec_RegisterCallback(
        codec: *mut OH_AVCodec,
        callback: OH_AVCodecCallback,
        user_data: *mut c_void,
    ) -> i32;
    fn OH_AudioCodec_Configure(codec: *mut OH_AVCodec, format: *mut OH_AVFormat) -> i32;
    fn OH_AudioCodec_Prepare(codec: *mut OH_AVCodec) -> i32;
    fn OH_AudioCodec_Start(codec: *mut OH_AVCodec) -> i32;
    fn OH_AudioCodec_Stop(codec: *mut OH_AVCodec) -> i32;
    fn OH_AudioCodec_Destroy(codec: *mut OH_AVCodec) -> i32;
    fn OH_AudioCodec_PushInputBuffer(codec: *mut OH_AVCodec, index: u32) -> i32;
    fn OH_AudioCodec_FreeOutputBuffer(codec: *mut OH_AVCodec, index: u32) -> i32;
}

#[link(name = "native_media_codecbase")]
unsafe extern "C" {
    static OH_AVCODEC_MIMETYPE_VIDEO_AVC: *const c_char;
    static OH_AVCODEC_MIMETYPE_VIDEO_HEVC: *const c_char;
    static OH_AVCODEC_MIMETYPE_AUDIO_AAC: *const c_char;
    static OH_MD_KEY_PIXEL_FORMAT: *const c_char;
    static OH_MD_KEY_CODEC_CONFIG: *const c_char;
    static OH_MD_KEY_AUDIO_SAMPLE_FORMAT: *const c_char;
    static OH_MD_KEY_AAC_IS_ADTS: *const c_char;
    static OH_MD_KEY_WIDTH: *const c_char;
    static OH_MD_KEY_HEIGHT: *const c_char;
}

#[link(name = "ohaudio")]
unsafe extern "C" {
    fn OH_AudioStreamBuilder_Create(
        builder: *mut *mut OH_AudioStreamBuilder,
        stream_type: i32,
    ) -> i32;
    fn OH_AudioStreamBuilder_Destroy(builder: *mut OH_AudioStreamBuilder) -> i32;
    fn OH_AudioStreamBuilder_SetSamplingRate(builder: *mut OH_AudioStreamBuilder, rate: i32)
    -> i32;
    fn OH_AudioStreamBuilder_SetChannelCount(
        builder: *mut OH_AudioStreamBuilder,
        channel_count: i32,
    ) -> i32;
    fn OH_AudioStreamBuilder_SetSampleFormat(
        builder: *mut OH_AudioStreamBuilder,
        sample_format: i32,
    ) -> i32;
    fn OH_AudioStreamBuilder_SetEncodingType(
        builder: *mut OH_AudioStreamBuilder,
        encoding_type: i32,
    ) -> i32;
    fn OH_AudioStreamBuilder_SetRendererInfo(
        builder: *mut OH_AudioStreamBuilder,
        usage: i32,
    ) -> i32;
    fn OH_AudioStreamBuilder_SetRendererWriteDataCallback(
        builder: *mut OH_AudioStreamBuilder,
        callback: Option<
            extern "C" fn(
                renderer: *mut OH_AudioRenderer,
                user_data: *mut c_void,
                audio_data: *mut c_void,
                audio_data_size: i32,
            ) -> i32,
        >,
        user_data: *mut c_void,
    ) -> i32;
    fn OH_AudioStreamBuilder_GenerateRenderer(
        builder: *mut OH_AudioStreamBuilder,
        renderer: *mut *mut OH_AudioRenderer,
    ) -> i32;

    fn OH_AudioRenderer_Start(renderer: *mut OH_AudioRenderer) -> i32;
    fn OH_AudioRenderer_Stop(renderer: *mut OH_AudioRenderer) -> i32;
    fn OH_AudioRenderer_Release(renderer: *mut OH_AudioRenderer) -> i32;
    fn OH_AudioRenderer_SetVolume(renderer: *mut OH_AudioRenderer, volume: f32) -> i32;
}

#[link(name = "avplayer")]
unsafe extern "C" {
    static OH_PLAYER_SEEK_POSITION: *const c_char;
    static OH_PLAYER_BUFFERING_TYPE: *const c_char;
    #[allow(dead_code)]
    static OH_PLAYER_BUFFERING_VALUE: *const c_char;
    static OH_PLAYER_STATE: *const c_char;
}

#[link(name = "native_window")]
unsafe extern "C" {
    fn OH_NativeWindow_CreateNativeWindowFromSurfaceId(
        surface_id: u64,
        window: *mut *mut OHNativeWindow,
    ) -> i32;
    fn OH_NativeWindow_DestroyNativeWindow(window: *mut OHNativeWindow);
}

pub fn create_native_window_from_surface_id(
    surface_id: &str,
) -> Result<*mut OHNativeWindow, Error> {
    let surface_id_u64: u64 = surface_id
        .parse()
        .map_err(|_| Error::internal(format!("Invalid surface ID: {}", surface_id)))?;
    let mut window: *mut OHNativeWindow = ptr::null_mut();
    let result =
        unsafe { OH_NativeWindow_CreateNativeWindowFromSurfaceId(surface_id_u64, &mut window) };
    if result != 0 || window.is_null() {
        return Err(Error::internal(format!(
            "Failed to create native window: {}, error: {}",
            surface_id, result
        )));
    }
    log::info!(
        "[Harmony.StreamDecoder] created native window for surface_id={} ptr={:?}",
        surface_id,
        window
    );
    Ok(window)
}

pub fn set_video_surface_from_id(component_id: &str, surface_id: &str) -> Result<(), Error> {
    let mut result = Ok(());
    if let Some(player) = get_player(component_id) {
        let window = create_native_window_from_surface_id(surface_id)?;
        match player.lock() {
            Ok(mut p) => {
                if p.source_set {
                    let position_ms = p.get_current_time().unwrap_or(0);
                    let should_play = matches!(p.current_state(), AVPlayerState::Playing);
                    result = p.rebind_surface_and_resume(window, position_ms.max(0), should_play);
                } else {
                    result = p.set_video_surface(window);
                }
            }
            Err(_) => {
                unsafe { OH_NativeWindow_DestroyNativeWindow(window) };
                result = Err(Error::internal(format!(
                    "Failed to acquire player lock: {}",
                    component_id
                )));
            }
        }
    }
    result
}

struct HarmonyStreamDecoderHandle {
    component_id: String,
    wrapper: Arc<StreamDecoderWrapper>,
    reset_in_flight: Arc<AtomicBool>,
}

impl VideoStreamDecoderHandle for HarmonyStreamDecoderHandle {
    fn supports_soft_reset(&self) -> bool {
        true
    }

    fn supports_in_place_hard_reset(&self) -> bool {
        false
    }

    fn flush(&self) -> Result<(), Error> {
        let mut state = self
            .wrapper
            .state
            .lock()
            .map_err(|_| Error::internal("Stream decoder lock poisoned".to_string()))?;
        state.reset_soft();
        Ok(())
    }

    fn reset_stream(&self, hard: bool) -> Result<(), Error> {
        match self.wrapper.state.try_lock() {
            Ok(mut state) => {
                if hard {
                    state.stop();
                    drop(state);
                    remove_stream_decoder_if_current(&self.component_id, &self.wrapper);
                    return Ok(());
                }
                state.reset_soft();
                Ok(())
            }
            Err(std::sync::TryLockError::Poisoned(_)) => {
                Err(Error::internal("Stream decoder lock poisoned".to_string()))
            }
            Err(std::sync::TryLockError::WouldBlock) => {
                // Don't block the JS worker thread. Schedule the reset in the background so that
                // stream switching (live/playback/camera) can proceed without view call timeouts,
                // while still guaranteeing that pending buffers will be flushed.
                if self
                    .reset_in_flight
                    .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
                {
                    let wrapper = self.wrapper.clone();
                    let component_id = self.component_id.clone();
                    let in_flight = self.reset_in_flight.clone();
                    let _ = crate::rt::spawn_blocking(move || {
                        let result = (|| {
                            let mut guard = wrapper.state.lock().map_err(|_| {
                                Error::internal("Stream decoder lock poisoned".to_string())
                            })?;
                            if hard {
                                guard.stop();
                                drop(guard);
                                remove_stream_decoder_if_current(&component_id, &wrapper);
                            } else {
                                guard.reset_soft();
                            }
                            Ok::<(), Error>(())
                        })();

                        if let Err(err) = result {
                            log::warn!(
                                "[Harmony.StreamDecoder] reset_stream async failed for {}: {}",
                                component_id,
                                err
                            );
                        }
                        in_flight.store(false, Ordering::SeqCst);
                    });
                } else {
                    log::debug!(
                        "[Harmony.StreamDecoder] reset_stream already in flight for {}",
                        self.component_id
                    );
                }
                Ok(())
            }
        }
    }

    fn configure_video(&self, config: VideoStreamConfig) -> Result<(), Error> {
        let user_data = Arc::as_ptr(&self.wrapper) as *mut c_void;
        let mut state = self
            .wrapper
            .state
            .lock()
            .map_err(|_| Error::internal("Stream decoder lock poisoned".to_string()))?;
        state.configure_video(config, user_data)?;
        Ok(())
    }

    fn configure_audio(&self, config: AudioStreamConfig) -> Result<(), Error> {
        let user_data = Arc::as_ptr(&self.wrapper) as *mut c_void;
        let mut state = self
            .wrapper
            .state
            .lock()
            .map_err(|_| Error::internal("Stream decoder lock poisoned".to_string()))?;
        state.configure_audio(config, user_data)
    }

    fn push_video(&self, frame: VideoFrame) -> Result<(), Error> {
        let codec_to_start = {
            let mut state = self
                .wrapper
                .state
                .lock()
                .map_err(|_| Error::internal("Stream decoder lock poisoned".to_string()))?;
            state.enqueue_video(frame)?
        };
        if let Some(codec) = codec_to_start {
            log::info!(
                "[Harmony.StreamDecoder] starting video decoder on first frame for {} (codec={:?})",
                self.component_id,
                codec
            );
            if let Err(err) = check_av_result(
                unsafe { OH_VideoDecoder_Start(codec) },
                "OH_VideoDecoder_Start",
            ) {
                log::error!(
                    "[Harmony.StreamDecoder] failed to start video decoder for {}: {:?}",
                    self.component_id,
                    err
                );
                return Err(err);
            }
            self.wrapper
                .video_started_at_ms
                .store(now_ms(), Ordering::Release);

            // Spawn a watchdog that can recover from "no output" starts and "first frame then
            // freeze" stalls even if the codec stops invoking callbacks.
            if self
                .wrapper
                .watchdog_started
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                let component_id = self.component_id.clone();
                let _ = crate::rt::spawn(async move {
                    let mut interval = tokio::time::interval(Duration::from_millis(500));
                    interval.tick().await; // first tick completes immediately
                    loop {
                        interval.tick().await;
                        let Some(decoder) = lookup_stream_decoder(&component_id) else {
                            break;
                        };
                        if decoder.is_destroying() {
                            break;
                        }

                        let now = now_ms();
                        let last_enqueue = decoder.last_video_enqueue_ms.load(Ordering::Acquire);
                        let enqueue_idle_ms = if last_enqueue > 0 {
                            now.saturating_sub(last_enqueue)
                        } else {
                            i64::MAX
                        };
                        let upstream_active = enqueue_idle_ms < 800;

                        let has_frame = decoder.video_received_frame.load(Ordering::Acquire);
                        let started_at = decoder.video_started_at_ms.load(Ordering::Acquire);
                        if !has_frame
                            && started_at > 0
                            && upstream_active
                            && now.saturating_sub(started_at) >= 1500
                            && decoder
                                .video_force_annexb
                                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                                .is_ok()
                        {
                            log::warn!(
                                "[Harmony.StreamDecoder] no video output after start ({}ms), enabling AVCC->AnnexB fallback and soft reset for {}",
                                now.saturating_sub(started_at),
                                component_id
                            );
                            if let Ok(mut state) = decoder.state.lock() {
                                state.reset_soft();
                            }
                            decoder
                                .underflow_recovery_in_flight
                                .store(false, Ordering::Release);
                            continue;
                        }

                        if !has_frame {
                            continue;
                        }

                        let last_output = decoder.last_video_output_ms.load(Ordering::Acquire);
                        if last_output <= 0 {
                            continue;
                        }

                        let output_idle_ms = now.saturating_sub(last_output);
                        if output_idle_ms < 1500 || !upstream_active {
                            continue;
                        }

                        if decoder
                            .underflow_recovery_in_flight
                            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                            .is_err()
                        {
                            continue;
                        }

                        log::warn!(
                            "[Harmony.StreamDecoder] video output stalled (output_idle={}ms enqueue_idle={}ms), soft reset for {}",
                            output_idle_ms,
                            enqueue_idle_ms,
                            component_id
                        );

                        if let Ok(mut state) = decoder.state.lock() {
                            state.reset_soft();
                        }
                        decoder
                            .last_video_output_ms
                            .store(now_ms(), Ordering::Release);
                        decoder
                            .underflow_recovery_in_flight
                            .store(false, Ordering::Release);
                    }
                });
            }
        }
        Ok(())
    }

    fn push_audio(&self, frame: AudioFrame) -> Result<(), Error> {
        let codec_to_start = {
            let mut state = self
                .wrapper
                .state
                .lock()
                .map_err(|_| Error::internal("Stream decoder lock poisoned".to_string()))?;
            state.enqueue_audio(frame)?
        };
        if let Some(codec) = codec_to_start {
            log::info!(
                "[Harmony.StreamDecoder] starting audio decoder on first frame for {} (codec={:?})",
                self.component_id,
                codec
            );
            if let Err(err) =
                check_av_result(unsafe { OH_AudioCodec_Start(codec) }, "OH_AudioCodec_Start")
            {
                log::error!(
                    "[Harmony.StreamDecoder] failed to start audio decoder for {}: {:?}",
                    self.component_id,
                    err
                );
                return Err(err);
            }
        }
        Ok(())
    }

    fn stop(&self) -> Result<(), Error> {
        let mut state = self
            .wrapper
            .state
            .lock()
            .map_err(|_| Error::internal("Stream decoder lock poisoned".to_string()))?;
        state.stop();
        drop(state);
        remove_stream_decoder_if_current(&self.component_id, &self.wrapper);
        Ok(())
    }
}

impl NativeStreamDecoders for Platform {
    fn create_stream_decoder(
        &self,
        component_id: &str,
    ) -> Result<Box<dyn VideoStreamDecoderHandle>, Error> {
        log::info!(
            "[Harmony.StreamDecoder] create_stream_decoder component_id={}",
            component_id
        );
        let wrapper = Arc::new(StreamDecoderWrapper {
            component_id: component_id.to_string(),
            destroying: AtomicUsize::new(0),
            video_force_annexb: AtomicBool::new(false),
            video_received_frame: AtomicBool::new(false),
            video_started_at_ms: AtomicI64::new(0),
            video_surface_refresh_scheduled: AtomicBool::new(false),
            logged_first_video_input: AtomicBool::new(false),
            logged_first_audio_input: AtomicBool::new(false),
            logged_video_underflow: AtomicBool::new(false),
            logged_audio_underflow: AtomicBool::new(false),
            logged_first_video_output_callback: AtomicBool::new(false),
            last_video_pts: AtomicI64::new(0),
            last_video_enqueue_ms: AtomicI64::new(0),
            last_audio_enqueue_ms: AtomicI64::new(0),
            last_video_output_ms: AtomicI64::new(0),
            watchdog_started: AtomicBool::new(false),
            underflow_recovery_in_flight: AtomicBool::new(false),
            video_queue: Mutex::new(VecDeque::new()),
            audio_queue: Mutex::new(VecDeque::new()),
            state: Mutex::new(StreamDecoderState::new(component_id.to_string())),
        });
        register_stream_decoder(component_id, wrapper.clone());
        Ok(Box::new(HarmonyStreamDecoderHandle {
            component_id: component_id.to_string(),
            wrapper,
            reset_in_flight: Arc::new(AtomicBool::new(false)),
        }))
    }
}
