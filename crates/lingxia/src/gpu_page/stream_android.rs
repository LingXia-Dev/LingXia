//! Android hardware stream decoder for GPU `<video>` (`lx-stream://`).
//!
//! Bridges `StreamSessionController` to `lingxia_view_android::video::FeedPlayer`
//! (`GpuVideo.openFeed()` -> `GpuStreamFeedDecoder` -> `SurfaceTexture` -> `wgpu::Texture`).

use super::StreamFrameSource;
use lingxia_error::Error;
use lingxia_media::stream_session::DecodedFrameObserver;
use lingxia_platform::traits::stream_decoder::{
    AudioCodec, AudioFrame, AudioStreamConfig, VideoCodec, VideoFormat, VideoFrame,
    VideoStreamConfig, VideoStreamDecoderHandle,
};
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

#[cfg(feature = "android-gpu")]
use lingxia_view_android::lingxia_view::renderer::gpu::wgpu;
#[cfg(feature = "android-gpu")]
use lingxia_view_android::video::{FeedEvent, FeedPlayer};

pub(crate) struct AndroidStreamDecoder {
    #[cfg(feature = "android-gpu")]
    feed: FeedPlayer,
    observer: Mutex<Option<DecodedFrameObserver>>,
    muted: AtomicBool,
    volume_bits: AtomicU32,
}

#[cfg(feature = "android-gpu")]
impl AndroidStreamDecoder {
    fn report(&self, event: FeedEvent) {
        let size = match &event {
            FeedEvent::Idle => return,
            FeedEvent::Frame { .. } => self.feed.video_size(),
            FeedEvent::Failed(_) => [0, 0],
        };
        let observer = self.observer.lock().unwrap_or_else(|p| p.into_inner());
        let Some(observer) = observer.as_ref() else {
            return;
        };
        match event {
            FeedEvent::Idle => {}
            FeedEvent::Frame { pts_ms } => {
                observer.on_frame_decoded(size[0], size[1], Some(pts_ms))
            }
            FeedEvent::Failed(message) => observer.on_decode_error(message),
        }
    }
}

pub(crate) fn create_decoder() -> Result<Arc<AndroidStreamDecoder>, String> {
    #[cfg(feature = "android-gpu")]
    {
        if lingxia_view_android::draws_on_cpu() {
            return Err("VIDEO_UNSUPPORTED: this device's GPU cannot draw pages, and a pushed stream plays only on it".into());
        }
        let feed = FeedPlayer::open()?;
        Ok(Arc::new(AndroidStreamDecoder {
            feed,
            observer: Mutex::new(None),
            muted: AtomicBool::new(false),
            volume_bits: AtomicU32::new(1.0f32.to_bits()),
        }))
    }
    #[cfg(not(feature = "android-gpu"))]
    {
        Err("VIDEO_UNSUPPORTED: this app was built without the GPU renderer, which plays a pushed stream (`android.gpu` in lingxia.yaml)".into())
    }
}

impl StreamFrameSource for AndroidStreamDecoder {
    fn bind_frame_observer(&self, observer: DecodedFrameObserver) {
        *self.observer.lock().unwrap_or_else(|p| p.into_inner()) = Some(observer);
    }

    fn has_new_frame(&self) -> bool {
        #[cfg(feature = "android-gpu")]
        {
            let fresh = self.feed.has_new();
            // Frames drained after the last push (a pause, the stream's end) are reported here.
            if fresh {
                self.report(self.feed.take_event());
            }
            fresh
        }
        #[cfg(not(feature = "android-gpu"))]
        {
            false
        }
    }

    #[cfg(feature = "android-gpu")]
    fn next_gpu_frame(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Option<(wgpu::Texture, [u16; 2])>, String> {
        self.feed.next_frame(device, queue)
    }

    fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Release);
        #[cfg(feature = "android-gpu")]
        self.feed.set_muted(muted);
    }

    fn set_volume(&self, volume: f32) {
        let clamped = volume.clamp(0.0, 1.0);
        self.volume_bits.store(clamped.to_bits(), Ordering::Release);
        #[cfg(feature = "android-gpu")]
        self.feed.set_volume(clamped);
    }

    fn muted(&self) -> bool {
        self.muted.load(Ordering::Acquire)
    }

    fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Acquire))
    }
}

impl VideoStreamDecoderHandle for AndroidStreamDecoder {
    fn supports_soft_reset(&self) -> bool {
        true
    }

    fn reset_stream(&self, hard: bool) -> Result<(), Error> {
        #[cfg(feature = "android-gpu")]
        {
            self.feed.reset_stream(hard).map_err(Error::internal)
        }
        #[cfg(not(feature = "android-gpu"))]
        {
            let _ = hard;
            Ok(())
        }
    }

    fn configure_video(&self, config: VideoStreamConfig) -> Result<(), Error> {
        let codec = match config.codec {
            VideoCodec::H264 => "h264",
            VideoCodec::H265 => "h265",
        };
        let format = match config.format {
            VideoFormat::AnnexB => "annexb",
            VideoFormat::Avcc => "avcc",
        };
        let payload = json!({
            "codec": codec,
            "format": format,
            "sps": config.sps,
            "pps": config.pps,
            "vps": config.vps,
            "nalLengthSize": config.nal_length_size,
            "width": config.width,
            "height": config.height,
        })
        .to_string();
        #[cfg(feature = "android-gpu")]
        {
            self.feed.configure_video(&payload).map_err(Error::internal)
        }
        #[cfg(not(feature = "android-gpu"))]
        {
            let _ = payload;
            Ok(())
        }
    }

    fn configure_audio(&self, config: AudioStreamConfig) -> Result<(), Error> {
        let codec = match config.codec {
            AudioCodec::Aac => "aac",
            AudioCodec::PcmS16le => "pcm_s16le",
        };
        let payload = json!({
            "codec": codec,
            "audioSpecificConfig": config.audio_specific_config,
            "sampleRate": config.sample_rate,
            "channels": config.channels,
            "aacIsAdts": config.aac_is_adts,
        })
        .to_string();
        #[cfg(feature = "android-gpu")]
        {
            self.feed.configure_audio(&payload).map_err(Error::internal)
        }
        #[cfg(not(feature = "android-gpu"))]
        {
            let _ = payload;
            Ok(())
        }
    }

    fn push_video(&self, frame: VideoFrame) -> Result<(), Error> {
        #[cfg(feature = "android-gpu")]
        {
            let event = self
                .feed
                .push_video(
                    &frame.data,
                    frame.dts_ms as i64,
                    frame.pts_ms as i64,
                    frame.keyframe,
                )
                .map_err(Error::internal)?;
            self.report(event);
            Ok(())
        }
        #[cfg(not(feature = "android-gpu"))]
        {
            let _ = frame;
            Ok(())
        }
    }

    fn push_audio(&self, frame: AudioFrame) -> Result<(), Error> {
        #[cfg(feature = "android-gpu")]
        {
            let event = self
                .feed
                .push_audio(&frame.data, frame.dts_ms as i64, frame.pts_ms as i64)
                .map_err(Error::internal)?;
            self.report(event);
            Ok(())
        }
        #[cfg(not(feature = "android-gpu"))]
        {
            let _ = frame;
            Ok(())
        }
    }

    fn flush(&self) -> Result<(), Error> {
        #[cfg(feature = "android-gpu")]
        {
            self.feed.flush_audio().map_err(Error::internal)
        }
        #[cfg(not(feature = "android-gpu"))]
        {
            Ok(())
        }
    }

    fn stop(&self) -> Result<(), Error> {
        #[cfg(feature = "android-gpu")]
        {
            self.feed.stop().map_err(Error::internal)
        }
        #[cfg(not(feature = "android-gpu"))]
        {
            Ok(())
        }
    }
}
