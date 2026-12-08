use std::path::{Path, PathBuf};

use super::media_interaction::MediaKind;
use lingxia_error::Error;
use std::future::Future;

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

/// Media file work. The reads and the image work answer asynchronously; video
/// compression still reports through its request's callbacks.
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
    fn compress_video(&self, request: &CompressVideoRequest) -> Result<(), Error>;

    /// Cancel a running transcode by its completion `callback_id`. Native
    /// stops the job and SHOULD delete any partial output; it MUST NOT fire
    /// the completion callback afterwards (the caller already removed it).
    fn cancel_compress_video(&self, callback_id: u64) -> Result<(), Error>;

    fn video_info(&self, uri: &str) -> impl Future<Output = Result<VideoInfo, Error>> + Send;

    fn video_thumbnail(
        &self,
        request: &ExtractVideoThumbnailRequest,
    ) -> impl Future<Output = Result<VideoThumbnail, Error>> + Send;
}
