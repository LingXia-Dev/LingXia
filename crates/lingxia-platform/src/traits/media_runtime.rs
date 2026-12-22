use std::path::{Path, PathBuf};

use super::media_interaction::MediaKind;
use crate::subscription::Job;
use lingxia_error::Error;
use lingxia_messaging::CallbackResult;
use std::future::Future;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct ImageInfo {
    pub width: u32,
    pub height: u32,
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CompressImageRequest {
    pub source_uri: String,
    pub quality: u8,
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    pub output_path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoCompressQuality {
    Low,
    Medium,
    High,
}

/// A video transcode to run.
#[derive(Debug, Clone)]
pub struct CompressVideo {
    pub source_uri: String,
    pub quality: Option<VideoCompressQuality>,
    /// Target average bitrate in kbps.
    pub bitrate_kbps: Option<u32>,
    /// Target frame rate in fps.
    pub fps: Option<u32>,
    /// Scale ratio relative to source resolution in (0, 1].
    pub resolution_ratio: Option<f32>,
    pub output_path: PathBuf,
}

/// The native form of [`CompressVideo`], with the callbacks the platform reports through.
#[doc(hidden)]
#[derive(Debug, Clone)]
pub struct CompressVideoRequest {
    pub source_uri: String,
    pub quality: Option<VideoCompressQuality>,
    /// Target average bitrate in kbps.
    pub bitrate_kbps: Option<u32>,
    /// Target frame rate in fps.
    pub fps: Option<u32>,
    /// Scale ratio relative to source resolution in (0, 1].
    pub resolution_ratio: Option<f32>,
    pub output_path: PathBuf,
    /// Stream callback fired with `{"progress": N}` (N = 0..100) while the
    /// transcode runs. Native may fire at any cadence; consecutive
    /// duplicates are fine (the JS side dedupes).
    pub progress_callback_id: u64,
    /// Oneshot callback fired when the transcode finishes:
    /// `{"success":true,"path":...,"width":...,"height":...,"durationMs":...,
    /// "size":...,"mimeType":...}` or `{"success":false,"error":"..."}`.
    pub callback_id: u64,
}

#[derive(Debug, Clone)]
pub struct CompressedVideo {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub duration_ms: u64,
    pub size: u64,
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    pub duration_ms: u64,
    pub size: u64,
    pub rotation: Option<u16>,
    pub bitrate: Option<u64>,
    pub fps: Option<f32>,
    pub mime_type: Option<String>,
    pub video_codec: Option<String>,
    pub has_audio: Option<bool>,
    pub audio_codec: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ExtractVideoThumbnailRequest {
    pub source_uri: String,
    pub output_path: PathBuf,
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    pub time_ms: Option<u64>,
    pub quality: u8,
}

#[derive(Debug, Clone)]
pub struct VideoThumbnail {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub mime_type: Option<String>,
}

/// Media file work. Video compression is a [`Job`]: see [`compress_video`].
pub trait MediaTools: Send + Sync + 'static {
    /// Copy a picked library item identified by `uri` into a local file at
    /// `dest_path`, creating parent directories. `uri` is an opaque platform
    /// reference from a picker (`content://`, `ph://`, `file://media/...`) or a
    /// plain path.
    fn copy_library_item(
        &self,
        uri: &str,
        dest_path: &Path,
        kind: MediaKind,
    ) -> impl Future<Output = Result<(), Error>> + Send;

    fn image_info(&self, uri: &str) -> impl Future<Output = Result<ImageInfo, Error>> + Send;

    fn compress_image(
        &self,
        request: &CompressImageRequest,
    ) -> impl Future<Output = Result<PathBuf, Error>> + Send;

    /// Start a video transcode. Returns as soon as the job is accepted;
    /// progress and the final result arrive on the request's callbacks.
    #[doc(hidden)]
    fn start_native_compress_video(&self, request: &CompressVideoRequest) -> Result<(), Error>;

    /// Cancel a running transcode by its completion `callback_id`. Native
    /// stops the job and SHOULD delete any partial output; it MUST NOT fire
    /// the completion callback afterwards (the caller already removed it).
    #[doc(hidden)]
    fn cancel_native_compress_video(&self, callback_id: u64) -> Result<(), Error>;

    fn video_info(&self, uri: &str) -> impl Future<Output = Result<VideoInfo, Error>> + Send;

    fn video_thumbnail(
        &self,
        request: &ExtractVideoThumbnailRequest,
    ) -> impl Future<Output = Result<VideoThumbnail, Error>> + Send;
}

/// What a finished transcode reported, field by field.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompressReport {
    pub path: Option<PathBuf>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<u64>,
    pub size: Option<u64>,
    pub mime_type: Option<String>,
}

/// How a transcode ended. `Failed` carries the platform's own words; a
/// malformed report or a cancelled job is an error instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompressEnd {
    Done(CompressReport),
    Failed(String),
}

fn compress_progress(json: String) -> Option<u8> {
    #[derive(serde::Deserialize)]
    struct Raw {
        progress: u8,
    }
    serde_json::from_str::<Raw>(&json)
        .ok()
        .map(|raw| raw.progress)
}

fn compress_end(result: Option<CallbackResult>) -> Result<CompressEnd, Error> {
    #[derive(serde::Deserialize)]
    struct Raw {
        success: bool,
        error: Option<String>,
        path: Option<String>,
        width: Option<u32>,
        height: Option<u32>,
        #[serde(rename = "durationMs")]
        duration_ms: Option<u64>,
        size: Option<u64>,
        #[serde(rename = "mimeType")]
        mime_type: Option<String>,
    }
    let json = match result {
        Some(CallbackResult::Success(json)) => json,
        Some(CallbackResult::Error(code)) => {
            return Ok(CompressEnd::Failed(format!(
                "compressVideo failed with code {code}"
            )));
        }
        None => return Err(Error::aborted("compressVideo canceled")),
    };
    let raw: Raw = serde_json::from_str(&json)
        .map_err(|err| Error::internal(format!("compressVideo returned invalid payload: {err}")))?;
    if !raw.success {
        return Ok(CompressEnd::Failed(
            raw.error
                .unwrap_or_else(|| "compressVideo failed".to_string()),
        ));
    }
    Ok(CompressEnd::Done(CompressReport {
        path: raw.path.map(PathBuf::from),
        width: raw.width,
        height: raw.height,
        duration_ms: raw.duration_ms,
        size: raw.size,
        mime_type: raw.mime_type,
    }))
}

/// Transcode a video. Progress is the percent done as the platform reports it
/// (repeats included); cancelling the job stops the native transcode.
pub fn compress_video<P: MediaTools>(
    platform: Arc<P>,
    request: CompressVideo,
) -> Result<Job<u8, CompressEnd>, Error> {
    let starter = platform.clone();
    crate::subscription::native_job(
        compress_progress,
        compress_end,
        move |progress_callback_id, callback_id| {
            starter.start_native_compress_video(&CompressVideoRequest {
                source_uri: request.source_uri,
                quality: request.quality,
                bitrate_kbps: request.bitrate_kbps,
                fps: request.fps,
                resolution_ratio: request.resolution_ratio,
                output_path: request.output_path,
                progress_callback_id,
                callback_id,
            })
        },
        move |callback_id| {
            if let Err(error) = platform.cancel_native_compress_video(callback_id) {
                log::debug!("cancelling the transcode: {error}");
            }
        },
    )
}

#[cfg(test)]
mod compress_tests {
    use super::*;

    #[test]
    fn transcode_reports_parse_as_before() {
        assert_eq!(compress_progress(r#"{"progress":40}"#.into()), Some(40));
        assert_eq!(compress_progress("x".into()), None);
        assert_eq!(
            compress_end(Some(CallbackResult::Error(7))).unwrap(),
            CompressEnd::Failed("compressVideo failed with code 7".into())
        );
        assert_eq!(
            compress_end(Some(CallbackResult::Success(r#"{"success":false}"#.into()))).unwrap(),
            CompressEnd::Failed("compressVideo failed".into())
        );
        let CompressEnd::Done(report) = compress_end(Some(CallbackResult::Success(
            r#"{"success":true,"path":"/v.mp4","width":4}"#.into(),
        )))
        .unwrap() else {
            panic!("done");
        };
        assert_eq!(report.path, Some(PathBuf::from("/v.mp4")));
        assert_eq!(report.width, Some(4));
        assert!(
            compress_end(None)
                .unwrap_err()
                .is(lingxia_error::code::ABORT)
        );
        assert!(compress_end(Some(CallbackResult::Success("{".into()))).is_err());
    }
}
