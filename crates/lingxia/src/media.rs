//! Media, camera, scanner, and media-preview APIs for native Rust code.
//!
//! In addition to the interaction helpers (choose/preview/scan/save), this
//! module exposes the platform [`MediaTools`] processing APIs (image/video
//! info, compression, thumbnails) through typed Rust request and response
//! structs. Processing APIs operate on already-resolved filesystem paths;
//! callers that start from an `lx://` URI must resolve it first.

use std::path::{Path, PathBuf};

use lingxia_error::Error;
use lingxia_platform::traits::media_runtime::{
    CompressImageRequest as PlatformCompressImageRequest,
    CompressVideoRequest as PlatformCompressVideoRequest,
    ExtractVideoThumbnailRequest as PlatformExtractVideoThumbnailRequest, MediaTools,
    VideoCompressQuality as PlatformVideoCompressQuality,
};
use serde::{Deserialize, Serialize};

pub use lingxia_service::media::{
    CameraFacing, MediaKind, MediaObjectFit, MediaQuality, MediaSource, PickMediaMode,
    PickMediaRequest, PreviewMediaAdvance, PreviewMediaItem, PreviewMediaRequest, SaveMediaRequest,
    ScanCodeRequest, ScanType,
};
pub use lingxia_service::media::{ScannedCode, UserChoice};

/// Runtime-neutral playback provider and decoded-frame contracts.
pub mod playback {
    pub use lingxia_media::playback::{
        FrameSink, StreamError, StreamProvider, StreamSession, get_stream_provider,
        register_stream_provider, register_stream_seek_callback, seek_stream_session,
        unregister_stream_seek_callback,
    };
}

/// Selection returned by the native media picker, without a JS runtime.
#[derive(Debug)]
pub struct PickedMedia {
    pub uri: String,
    pub file_type: String,
    pub is_original: bool,
}

#[derive(Debug)]
pub enum MediaSelection {
    Canceled,
    Selected(Vec<PickedMedia>),
}

/// Presents the media picker and distinguishes user cancellation from a failure.
pub async fn pick_with_status(request: PickMediaRequest) -> crate::Result<MediaSelection> {
    let runtime = crate::runtime::platform()?;
    decode_media_selection(lingxia_service::media::pick_media(&*runtime, request).await)
}

fn decode_media_selection(
    result: Result<UserChoice<Vec<lingxia_service::media::PickedMedia>>, Error>,
) -> crate::Result<MediaSelection> {
    let picked = match result? {
        UserChoice::Dismissed => return Ok(MediaSelection::Canceled),
        UserChoice::Chosen(picked) => picked,
    };
    // Some hosts report a dismissal as an empty selection.
    if picked.is_empty() {
        return Ok(MediaSelection::Canceled);
    }
    let entries = picked
        .into_iter()
        .map(|entry| match entry.file_type {
            Some(file_type)
                if !entry.uri.trim().is_empty()
                    && matches!(file_type.as_str(), "image" | "video") =>
            {
                Ok(PickedMedia {
                    uri: entry.uri,
                    file_type,
                    is_original: entry.is_original.unwrap_or(false),
                })
            }
            _ => Err(crate::Error::internal("invalid media selection entries")),
        })
        .collect::<crate::Result<Vec<_>>>()?;
    Ok(MediaSelection::Selected(entries))
}

/// Copies an opaque system-picker reference into a host-owned local file.
/// This accepts the path returned by the media picker; callers do not decode it.
pub async fn copy_picked_media_to_file(
    media: &PickedMedia,
    destination: &Path,
) -> crate::Result<()> {
    let kind = match media.file_type.as_str() {
        "image" => MediaKind::Image,
        "video" => MediaKind::Video,
        _ => {
            return Err(crate::Error::invalid_arg("unsupported picked media type"));
        }
    };
    crate::runtime::platform()?
        .copy_library_item(&media.uri, destination, kind)
        .await
}

/// Opens LingXia's native media preview UI.
pub fn preview(request: PreviewMediaRequest) -> crate::Result<()> {
    let runtime = crate::runtime::platform()?;
    lingxia_service::media::preview_media(&*runtime, request)
}

/// Cancels an active media preview callback sequence.
pub fn cancel_preview(callback_id: u64) -> crate::Result<()> {
    let runtime = crate::runtime::platform()?;
    lingxia_service::media::cancel_preview(&*runtime, callback_id)
}

/// Opens a scanner; `Dismissed` when the person closes it.
pub async fn scan(request: ScanCodeRequest) -> crate::Result<UserChoice<ScannedCode>> {
    let runtime = crate::runtime::platform()?;
    lingxia_service::media::scan_code(&*runtime, request).await
}

/// Saves an image into the platform photo library.
pub async fn save_image_to_photo_library(request: SaveMediaRequest) -> crate::Result<()> {
    let runtime = crate::runtime::platform()?;
    lingxia_service::media::save_image_to_photos_album(&*runtime, request).await
}

/// Saves a video into the platform photo library.
pub async fn save_video_to_photo_library(request: SaveMediaRequest) -> crate::Result<()> {
    let runtime = crate::runtime::platform()?;
    lingxia_service::media::save_video_to_photos_album(&*runtime, request).await
}

// MediaTools processing APIs. Inputs are already-resolved filesystem paths.

/// Image dimensions and MIME type.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImageInfo {
    pub width: u32,
    pub height: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
}

/// Request for [`compress_image`].
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressImage {
    /// Source image path.
    pub source_path: String,
    /// JPEG-style quality in `0..=100`.
    pub quality: u8,
    #[serde(default)]
    pub max_width: Option<u32>,
    #[serde(default)]
    pub max_height: Option<u32>,
    /// Destination path for the compressed image.
    pub output_path: String,
}

/// Result of [`compress_image`]: the written file path.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CompressedImage {
    pub path: PathBuf,
}

/// Video dimensions, duration, and codec metadata.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    pub duration_ms: u64,
    pub size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bitrate: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video_codec: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_audio: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_codec: Option<String>,
}

/// Request for [`extract_video_thumbnail`].
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractVideoThumbnail {
    /// Source video path.
    pub source_path: String,
    /// Destination path for the extracted thumbnail.
    pub output_path: String,
    #[serde(default)]
    pub max_width: Option<u32>,
    #[serde(default)]
    pub max_height: Option<u32>,
    /// Frame timestamp in milliseconds; defaults to the platform default.
    #[serde(default)]
    pub time_ms: Option<u64>,
    /// JPEG-style quality in `0..=100`.
    pub quality: u8,
}

/// Result of [`extract_video_thumbnail`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VideoThumbnail {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
}

/// Target quality preset for [`compress_video`].
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum VideoQuality {
    Low,
    Medium,
    High,
}

impl From<VideoQuality> for PlatformVideoCompressQuality {
    fn from(value: VideoQuality) -> Self {
        match value {
            VideoQuality::Low => PlatformVideoCompressQuality::Low,
            VideoQuality::Medium => PlatformVideoCompressQuality::Medium,
            VideoQuality::High => PlatformVideoCompressQuality::High,
        }
    }
}

/// Request for [`compress_video`].
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressVideo {
    /// Source video path.
    pub source_path: String,
    #[serde(default)]
    pub quality: Option<VideoQuality>,
    /// Target average bitrate in kbps.
    #[serde(default)]
    pub bitrate_kbps: Option<u32>,
    /// Target frame rate in fps.
    #[serde(default)]
    pub fps: Option<u32>,
    /// Scale ratio relative to source resolution in `(0, 1]`.
    #[serde(default)]
    pub resolution_ratio: Option<f32>,
    /// Destination path for the compressed video.
    pub output_path: String,
}

/// Result of [`compress_video`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CompressedVideo {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub duration_ms: u64,
    pub size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
}

/// Reads width/height/MIME for an image file.
pub async fn image_info(path: &str) -> crate::Result<ImageInfo> {
    let info = crate::runtime::platform()?.image_info(path).await?;
    Ok(ImageInfo {
        width: info.width,
        height: info.height,
        mime_type: info.mime_type,
    })
}

/// Compresses an image to `output_path` and returns the written path.
pub async fn compress_image(input: CompressImage) -> crate::Result<CompressedImage> {
    let request = PlatformCompressImageRequest {
        source_uri: input.source_path,
        quality: input.quality,
        max_width: input.max_width,
        max_height: input.max_height,
        output_path: PathBuf::from(input.output_path),
    };
    let path = crate::runtime::platform()?.compress_image(&request).await?;
    Ok(CompressedImage { path })
}

/// Reads size, dimensions, duration, and track codec metadata for a video file.
pub async fn video_info(path: &str) -> crate::Result<VideoInfo> {
    let info = crate::runtime::platform()?.video_info(path).await?;
    Ok(VideoInfo {
        width: info.width,
        height: info.height,
        duration_ms: info.duration_ms,
        size: info.size,
        rotation: info.rotation,
        bitrate: info.bitrate,
        fps: info.fps,
        mime_type: info.mime_type,
        video_codec: info.video_codec,
        has_audio: info.has_audio,
        audio_codec: info.audio_codec,
    })
}

/// Extracts a still thumbnail from a video into `output_path`.
pub async fn extract_video_thumbnail(
    input: ExtractVideoThumbnail,
) -> crate::Result<VideoThumbnail> {
    let request = PlatformExtractVideoThumbnailRequest {
        source_uri: input.source_path,
        output_path: PathBuf::from(input.output_path),
        max_width: input.max_width,
        max_height: input.max_height,
        time_ms: input.time_ms,
        quality: input.quality,
    };
    let thumb = crate::runtime::platform()?
        .video_thumbnail(&request)
        .await?;
    Ok(VideoThumbnail {
        path: thumb.path,
        width: thumb.width,
        height: thumb.height,
        mime_type: thumb.mime_type,
    })
}

/// Completion payload sent by the platform natives.
#[derive(Deserialize)]
struct NativeCompressVideoResult {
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

/// Compresses a video to `output_path` and returns its resulting metadata.
///
/// Blocks the calling thread until the transcode finishes.
pub fn compress_video(input: CompressVideo) -> crate::Result<CompressedVideo> {
    let (tx, rx) = std::sync::mpsc::channel();
    let callback_id = lingxia_messaging::register_handler(move |result| {
        let _ = tx.send(result);
    });

    let request = PlatformCompressVideoRequest {
        source_uri: input.source_path,
        quality: input.quality.map(Into::into),
        bitrate_kbps: input.bitrate_kbps,
        fps: input.fps,
        resolution_ratio: input.resolution_ratio,
        output_path: PathBuf::from(input.output_path),
        progress_callback_id: 0,
        callback_id,
    };

    let platform = crate::runtime::platform()?;
    if let Err(err) = platform.compress_video(&request) {
        lingxia_messaging::remove_callback(callback_id);
        return Err(err);
    }

    let completion = rx.recv().map_err(|_| {
        crate::Error::internal("compressVideo completion channel closed unexpectedly")
    })?;
    let json = match completion {
        lingxia_messaging::CallbackResult::Success(json) => json,
        lingxia_messaging::CallbackResult::Error(code) => {
            return Err(crate::Error::internal(format!(
                "compressVideo failed with code {code}"
            )));
        }
    };
    let parsed: NativeCompressVideoResult = serde_json::from_str(&json).map_err(|err| {
        crate::Error::internal(format!("compressVideo returned invalid payload: {err}"))
    })?;
    if !parsed.success {
        return Err(crate::Error::internal(
            parsed
                .error
                .unwrap_or_else(|| "compressVideo failed".to_string()),
        ));
    }
    Ok(CompressedVideo {
        path: PathBuf::from(parsed.path.unwrap_or_default()),
        width: parsed.width.unwrap_or(0),
        height: parsed.height.unwrap_or(0),
        duration_ms: parsed.duration_ms.unwrap_or(0),
        size: parsed.size.unwrap_or(0),
        mime_type: parsed.mime_type.filter(|m| !m.is_empty()),
    })
}

#[cfg(test)]
mod selection_tests {
    use super::*;
    use lingxia_service::media::PickedMedia as Picked;

    fn picked(uri: &str, file_type: Option<&str>) -> Picked {
        Picked {
            uri: uri.to_string(),
            file_type: file_type.map(str::to_string),
            is_original: None,
            file_ext: None,
            file_name: None,
        }
    }

    #[test]
    fn cancellation_is_distinct_from_permissions_and_invalid_payloads() {
        assert!(matches!(
            decode_media_selection(Ok(UserChoice::Dismissed)).unwrap(),
            MediaSelection::Canceled
        ));
        assert!(matches!(
            decode_media_selection(Ok(UserChoice::Chosen(vec![]))).unwrap(),
            MediaSelection::Canceled
        ));
        assert!(decode_media_selection(Err(Error::business(3001, "denied"))).is_err());
        for bad in [picked("", Some("image")), picked("phasset:x", None)] {
            assert!(decode_media_selection(Ok(UserChoice::Chosen(vec![bad]))).is_err());
        }
        let result = decode_media_selection(Ok(UserChoice::Chosen(vec![picked(
            "phasset:example",
            Some("image"),
        )])))
        .unwrap();
        let MediaSelection::Selected(entries) = result else {
            panic!("selection expected")
        };
        assert_eq!(entries[0].uri, "phasset:example");
        assert!(!entries[0].is_original);
    }
}
