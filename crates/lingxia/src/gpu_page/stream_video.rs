//! Pushed-stream (`lx-stream://`) GPU `<video>` player wired at the facade layer.
//!
//! `lingxia-view` and its platform adapters deliberately cannot depend on `lingxia-media` or
//! `lingxia-platform` (`docs/internal/crate-layout.md` Rule 5). This module bridges them by
//! installing a `STREAM_OPENER` into `lingxia_view::renderer::video` backed by
//! [`lingxia_media::stream_session::StreamSessionController`] and each platform's hardware decoder.

#[cfg(target_os = "android")]
use lingxia_view_android::lingxia_view as view;
#[cfg(any(target_os = "ios", target_os = "macos"))]
use lingxia_view_apple::lingxia_view as view;
#[cfg(target_env = "ohos")]
use lingxia_view_harmony::lingxia_view as view;
#[cfg(windows)]
use lingxia_view_windows::lingxia_view as view;

use lingxia_media::playback::{StreamError, set_stream_resume_position};
use lingxia_media::stream_session::{DecodedFrameObserver, StreamSessionController};
use lingxia_platform::traits::stream_decoder::VideoStreamDecoderHandle;
use std::sync::Arc;
use view::renderer::video::{Player, install_stream_opener, install_stream_position_transfer};
use view::scene::video::{Settings, Status, VideoError, VideoOp};

#[cfg(any(
    all(target_os = "ios", feature = "ios-gpu"),
    all(target_os = "macos", feature = "macos-gpu")
))]
#[path = "stream_apple.rs"]
mod platform;

#[cfg(target_os = "android")]
#[path = "stream_android.rs"]
mod platform;

#[cfg(all(target_env = "ohos", feature = "harmony-gpu"))]
#[path = "stream_harmony.rs"]
mod platform;

#[cfg(all(windows, feature = "windows-gpu"))]
#[path = "stream_windows.rs"]
mod platform;

#[cfg(any(
    all(target_os = "ios", not(feature = "ios-gpu")),
    all(target_os = "macos", not(feature = "macos-gpu")),
    all(target_env = "ohos", not(feature = "harmony-gpu")),
    all(windows, not(feature = "windows-gpu"))
))]
mod platform {
    use super::StreamFrameSource;
    use lingxia_error::Error;
    use lingxia_media::stream_session::DecodedFrameObserver;
    use lingxia_platform::traits::stream_decoder::{
        AudioFrame, AudioStreamConfig, VideoFrame, VideoStreamConfig, VideoStreamDecoderHandle,
    };
    use std::sync::Arc;

    pub(crate) struct UnsupportedStreamDecoder;

    pub(crate) fn create_decoder() -> Result<Arc<UnsupportedStreamDecoder>, String> {
        #[cfg(target_os = "ios")]
        {
            Err("VIDEO_UNSUPPORTED: this app was built without the GPU renderer, which plays a pushed stream (`ios.gpu` in lingxia.yaml)".into())
        }
        #[cfg(target_os = "macos")]
        {
            Err("VIDEO_UNSUPPORTED: this app was built without the GPU renderer, which plays a pushed stream (`macos.gpu` in lingxia.yaml)".into())
        }
        #[cfg(target_env = "ohos")]
        {
            Err("VIDEO_UNSUPPORTED: this app was built without the GPU renderer, which plays a pushed stream (`harmony.gpu` in lingxia.yaml)".into())
        }
        #[cfg(windows)]
        {
            Err("VIDEO_UNSUPPORTED: this app was built without the GPU renderer, which plays a pushed stream (`windows.gpu` in lingxia.yaml)".into())
        }
    }

    impl StreamFrameSource for UnsupportedStreamDecoder {
        fn bind_frame_observer(&self, _observer: DecodedFrameObserver) {}
        fn has_new_frame(&self) -> bool {
            false
        }
        fn set_muted(&self, _muted: bool) {}
        fn set_volume(&self, _volume: f32) {}
        fn muted(&self) -> bool {
            false
        }
        fn volume(&self) -> f32 {
            1.0
        }
    }

    impl VideoStreamDecoderHandle for UnsupportedStreamDecoder {
        fn reset_stream(&self, _hard: bool) -> Result<(), Error> {
            Ok(())
        }
        fn configure_video(&self, _config: VideoStreamConfig) -> Result<(), Error> {
            Ok(())
        }
        fn configure_audio(&self, _config: AudioStreamConfig) -> Result<(), Error> {
            Ok(())
        }
        fn push_video(&self, _frame: VideoFrame) -> Result<(), Error> {
            Ok(())
        }
        fn push_audio(&self, _frame: AudioFrame) -> Result<(), Error> {
            Ok(())
        }
        fn stop(&self) -> Result<(), Error> {
            Ok(())
        }
    }
}

/// Platform hardware decoder backing a [`StreamVideoPlayer`].
pub(crate) trait StreamFrameSource:
    VideoStreamDecoderHandle + Send + Sync + 'static
{
    fn bind_frame_observer(&self, observer: DecodedFrameObserver);
    fn has_new_frame(&self) -> bool;

    #[cfg(any(
        all(target_os = "ios", feature = "ios-gpu"),
        all(target_os = "macos", feature = "macos-gpu"),
        all(target_env = "ohos", feature = "harmony-gpu"),
        all(windows, feature = "windows-gpu"),
        all(target_os = "android", feature = "android-gpu")
    ))]
    fn next_gpu_frame(
        &self,
        device: &view::renderer::gpu::wgpu::Device,
        queue: &view::renderer::gpu::wgpu::Queue,
    ) -> Result<Option<(view::renderer::gpu::wgpu::Texture, [u16; 2])>, String>;

    fn set_muted(&self, muted: bool);
    fn set_volume(&self, volume: f32);
    fn muted(&self) -> bool;
    fn volume(&self) -> f32;
}

/// Registers the pushed-stream opener (`lx-stream://`) with `lingxia-view`.
pub(crate) fn install() {
    install_stream_opener(open_stream_player);
    install_stream_position_transfer(|url, time_secs| {
        if time_secs.is_finite() && time_secs >= 0.0 {
            set_stream_resume_position(url, (time_secs * 1000.0) as u64);
        }
    });
}

fn open_stream_player(url: &str) -> Result<Box<dyn Player>, String> {
    let decoder = platform::create_decoder()?;
    let controller = StreamSessionController::new(
        url,
        Arc::clone(&decoder) as Arc<dyn VideoStreamDecoderHandle>,
    )
    .map_err(|e| e.formatted())?;
    decoder.bind_frame_observer(controller.frame_observer());
    Ok(Box::new(StreamVideoPlayer {
        controller,
        decoder,
        rate: 1.0,
    }))
}

fn stream_err_to_video_err(err: StreamError) -> VideoError {
    VideoError::with_recoverable(err.code, err.message, err.recoverable)
}

struct StreamVideoPlayer<D: StreamFrameSource> {
    controller: StreamSessionController,
    decoder: Arc<D>,
    rate: f32,
}

impl<D: StreamFrameSource> StreamVideoPlayer<D> {
    fn pause(&self) {
        self.controller.pause();
        // Ending the session stops new packets; audio the decoder already queued would play on.
        if let Err(err) = self.decoder.flush() {
            log::debug!("stream decoder flush failed: {err}");
        }
    }
}

impl<D: StreamFrameSource> Player for StreamVideoPlayer<D> {
    fn release_resources(&mut self) {
        self.pause();
    }

    fn has_new(&self) -> bool {
        self.decoder.has_new_frame()
    }

    #[cfg(any(
        all(target_os = "ios", feature = "ios-gpu"),
        all(target_os = "macos", feature = "macos-gpu"),
        all(target_env = "ohos", feature = "harmony-gpu"),
        all(windows, feature = "windows-gpu"),
        all(target_os = "android", feature = "android-gpu")
    ))]
    fn next_frame(
        &mut self,
        device: &view::renderer::gpu::wgpu::Device,
        queue: &view::renderer::gpu::wgpu::Queue,
    ) -> Result<Option<(view::renderer::gpu::wgpu::Texture, [u16; 2])>, String> {
        self.decoder.next_gpu_frame(device, queue)
    }

    fn apply(&mut self, settings: &Settings, previous: Option<&Settings>) {
        let first = previous.is_none();
        if first || previous.is_some_and(|p| p.muted != settings.muted) {
            self.decoder.set_muted(settings.muted);
        }
        if first || previous.is_some_and(|p| (p.volume - settings.volume).abs() > f32::EPSILON) {
            self.decoder.set_volume(settings.volume);
        }
        if (first || previous.is_some_and(|p| (p.rate - settings.rate).abs() > f32::EPSILON))
            && self
                .controller
                .set_playback_rate(f64::from(settings.rate))
                .is_ok()
        {
            self.rate = settings.rate;
        }
        if first {
            if !settings.paused {
                let _ = self.controller.play();
            }
        } else if let Some(prev) = previous
            && prev.paused != settings.paused
        {
            if settings.paused {
                self.pause();
            } else {
                let _ = self.controller.play();
            }
        }
    }

    fn command(&mut self, op: &VideoOp) -> Result<(), VideoError> {
        match op {
            VideoOp::Play => self.controller.play().map_err(stream_err_to_video_err),
            VideoOp::Pause => {
                self.pause();
                Ok(())
            }
            VideoOp::Seek(seconds) => {
                let ms = (seconds.max(0.0) * 1000.0) as u64;
                self.controller.seek(ms).map_err(|error| {
                    if error.code == "VIDEO_UNSUPPORTED" {
                        VideoError::no_seek()
                    } else {
                        stream_err_to_video_err(error)
                    }
                })
            }
            VideoOp::SetMuted(muted) => {
                self.decoder.set_muted(*muted);
                Ok(())
            }
            VideoOp::SetVolume(volume) => {
                self.decoder.set_volume(*volume);
                Ok(())
            }
            VideoOp::SetRate(rate) => {
                self.controller
                    .set_playback_rate(f64::from(*rate))
                    .map_err(stream_err_to_video_err)?;
                self.rate = *rate;
                Ok(())
            }
            VideoOp::Retry => self.controller.retry().map_err(stream_err_to_video_err),
            VideoOp::SetQuality(_) => Err(VideoError::new(
                "VIDEO_UNSUPPORTED",
                "pushed stream quality is selected via sources",
            )),
        }
    }

    fn status(&self) -> Status {
        let snap = self.controller.snapshot();
        Status {
            load_state: if snap.has_frame { "ready" } else { "empty" },
            paused: snap.paused,
            buffering: snap.buffering,
            ended: snap.ended,
            // A seek opens a new connection at its place, which has landed once it delivers.
            seeking: snap.buffering,
            muted: self.decoder.muted(),
            volume: self.decoder.volume(),
            playback_rate: self.rate,
            video_width: u32::from(snap.video_width),
            video_height: u32::from(snap.video_height),
            current_time: snap.current_time_secs,
            duration: if snap.live {
                Some(f64::INFINITY)
            } else {
                snap.duration_secs
            },
            seekable: (snap.live || snap.duration_secs.is_some()).then_some(!snap.live),
            error: snap.error.map(stream_err_to_video_err),
            ..Status::default()
        }
    }
}
