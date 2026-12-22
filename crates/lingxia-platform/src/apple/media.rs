use super::app::Platform;
use super::ffi::cancel_preview_media;
use super::ffi::pick_media;
use super::ffi::preview_media;
use crate::traits::media_interaction::{CameraFacing, MediaSource, PickMediaMode};
use crate::traits::media_interaction::{
    MediaKind, MediaObjectFit, MediaPicker, PickMediaRequest, PreviewMediaRequest,
    SaveMediaRequest, ScanCodeRequest,
};
use crate::traits::media_runtime::{
    CompressImageRequest, CompressVideoRequest, ExtractVideoThumbnailRequest, ImageInfo,
    MediaTools, VideoInfo, VideoThumbnail,
};
use lingxia_error::Error;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
struct PreviewMediaPayload {
    path: String,
    media_type: i32,
    rotate: Option<u16>,
    object_fit: Option<String>,
    #[serde(rename = "durationMs")]
    duration_ms: Option<u64>,
}

#[derive(Serialize)]
struct PreviewMediaRequestPayload {
    sources: Vec<PreviewMediaPayload>,
    #[serde(rename = "startIndex")]
    start_index: i32,
    advance: &'static str,
    #[serde(rename = "showIndexIndicator")]
    show_index_indicator: bool,
}

impl MediaPicker for Platform {
    fn start_native_preview(&self, request: PreviewMediaRequest) -> Result<(), Error> {
        // The host draws the preview on its window overlay; nothing native is left to show it.
        if cfg!(target_os = "macos") {
            return Err(Error::not_supported(
                "media.preview on macOS needs the host's window overlay",
            ));
        }
        if request.items.is_empty() {
            return Err(Error::internal(
                "previewMedia requires at least one item".to_string(),
            ));
        }

        let payloads: Vec<PreviewMediaPayload> = request
            .items
            .into_iter()
            .map(|item| PreviewMediaPayload {
                path: item.path,
                media_type: match item.media_type {
                    MediaKind::Image => 0,
                    MediaKind::Video => 1,
                    MediaKind::Unknown => -1,
                },
                rotate: item.rotate,
                object_fit: item.object_fit.map(|fit| match fit {
                    MediaObjectFit::Cover => "cover".to_string(),
                    MediaObjectFit::Contain => "contain".to_string(),
                    MediaObjectFit::Fill => "fill".to_string(),
                    MediaObjectFit::Fit => "fit".to_string(),
                }),
                duration_ms: item.duration_ms,
            })
            .collect();

        let request_payload = PreviewMediaRequestPayload {
            sources: payloads,
            start_index: request.start_index,
            advance: request.advance.as_str(),
            show_index_indicator: request.show_index_indicator,
        };

        let items_json = serde_json::to_string(&request_payload)
            .map_err(|e| Error::internal(format!("Failed to serialize media items: {}", e)))?;

        if preview_media(&items_json, request.callback_id) {
            Ok(())
        } else {
            Err(Error::internal(
                "Failed to preview media on Apple platform".to_string(),
            ))
        }
    }

    fn close_native_preview(&self, callback_id: u64) -> Result<(), Error> {
        if cfg!(target_os = "macos") {
            return Err(Error::not_supported("no native media preview on macOS"));
        }
        if cancel_preview_media(callback_id) {
            Ok(())
        } else {
            Err(Error::internal(
                "Failed to cancel preview media on Apple platform".to_string(),
            ))
        }
    }

    async fn pick_media(
        &self,
        request: PickMediaRequest,
    ) -> Result<crate::traits::UserChoice<Vec<crate::traits::media_interaction::PickedMedia>>, Error>
    {
        let native: Result<String, Error> = async {
            #[cfg(feature = "dev")]
            if let Some(result) = crate::system_answer::try_pick_media(&request) {
                return result;
            }
            crate::rt::native_call(|callback_id| pick_media_impl(request, callback_id)).await
        }
        .await;
        crate::traits::media_interaction::picked_media(native)
    }

    async fn scan_code(
        &self,
        request: ScanCodeRequest,
    ) -> Result<crate::traits::UserChoice<crate::traits::media_interaction::ScannedCode>, Error>
    {
        let native: Result<String, Error> = async {
            #[cfg(feature = "dev")]
            if let Some(result) = crate::system_answer::try_scan_code(&request) {
                return result;
            }
            #[cfg(target_os = "ios")]
            {
                crate::rt::native_call(|callback_id| ios::scan_code_impl(request, callback_id))
                    .await
            }

            #[cfg(target_os = "macos")]
            {
                crate::desktop::scan::scan_code_desktop(request).await
            }
        }
        .await;
        crate::traits::media_interaction::scanned_code(native)
    }

    async fn save_image_to_photos_album(&self, request: SaveMediaRequest) -> Result<(), Error> {
        #[cfg(target_os = "ios")]
        {
            ios::save_image_to_album(&request.file_uri).await
        }

        #[cfg(not(target_os = "ios"))]
        {
            let _ = request;
            Err(Error::not_supported(
                "save_image_to_photos_album is only supported on iOS".to_string(),
            ))
        }
    }

    async fn save_video_to_photos_album(&self, request: SaveMediaRequest) -> Result<(), Error> {
        #[cfg(target_os = "ios")]
        {
            ios::save_video_to_album(&request.file_uri).await
        }

        #[cfg(not(target_os = "ios"))]
        {
            let _ = request;
            Err(Error::not_supported(
                "save_video_to_photos_album is only supported on iOS".to_string(),
            ))
        }
    }
}

impl MediaTools for Platform {
    async fn copy_library_item(
        &self,
        uri: &str,
        dest_path: &Path,
        kind: MediaKind,
    ) -> Result<(), Error> {
        #[cfg(target_os = "ios")]
        {
            let kind_code = match kind {
                MediaKind::Video => 1,
                _ => 0,
            };
            let dest_str = dest_path
                .to_str()
                .ok_or_else(|| {
                    Error::internal(format!(
                        "Destination path contains invalid UTF-8: {}",
                        dest_path.display()
                    ))
                })?
                .to_string();

            if super::ffi::copy_album_media_to_file(uri, &dest_str, kind_code) {
                Ok(())
            } else {
                Err(Error::internal(format!(
                    "Failed to copy media to {}",
                    dest_path.display()
                )))
            }
        }

        #[cfg(not(target_os = "ios"))]
        {
            let _ = uri;
            let _ = dest_path;
            let _ = kind;
            Err(Error::internal(
                "copy_album_media_to_file is only supported on iOS".to_string(),
            ))
        }
    }

    async fn image_info(&self, uri: &str) -> Result<ImageInfo, Error> {
        #[cfg(target_os = "ios")]
        {
            let info = super::ffi::get_image_info(uri);
            if !info.success {
                return Err(info_failure(
                    info.invalid_data,
                    info.error,
                    "get_image_info",
                ));
            }
            Ok(ImageInfo {
                width: info.width,
                height: info.height,
                mime_type: if info.mime_type.is_empty() {
                    None
                } else {
                    Some(info.mime_type)
                },
            })
        }

        #[cfg(target_os = "macos")]
        {
            crate::desktop::image::get_image_info_desktop(uri)
        }
    }

    async fn compress_image(&self, request: &CompressImageRequest) -> Result<PathBuf, Error> {
        #[cfg(target_os = "ios")]
        {
            let output_path = request.output_path.to_string_lossy();
            let result = super::ffi::compress_image(
                &request.source_uri,
                request.quality as i32,
                request.max_width.unwrap_or(0) as i32,
                request.max_height.unwrap_or(0) as i32,
                output_path.as_ref(),
            );
            if !result.success || result.path.is_empty() {
                return Err(Error::internal(if result.error.is_empty() {
                    "compress_image failed".to_string()
                } else {
                    result.error
                }));
            }
            Ok(PathBuf::from(result.path))
        }

        #[cfg(target_os = "macos")]
        {
            crate::desktop::image::compress_image_desktop(request)
        }
    }

    async fn video_info(&self, uri: &str) -> Result<VideoInfo, Error> {
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        {
            let info = super::ffi::get_video_info(uri);
            if !info.success {
                return Err(info_failure(
                    info.invalid_data,
                    info.error,
                    "get_video_info",
                ));
            }
            Ok(VideoInfo {
                width: info.width,
                height: info.height,
                duration_ms: info.duration_ms,
                size: info.size,
                rotation: if info.has_rotation && info.rotation >= 0 {
                    Some(info.rotation as u16)
                } else {
                    None
                },
                bitrate: if info.has_bitrate {
                    Some(info.bitrate)
                } else {
                    None
                },
                fps: if info.has_fps { Some(info.fps) } else { None },
                mime_type: if info.mime_type.is_empty() {
                    None
                } else {
                    Some(info.mime_type)
                },
                video_codec: if info.video_codec.is_empty() {
                    None
                } else {
                    Some(info.video_codec)
                },
                has_audio: Some(info.has_audio),
                audio_codec: if info.audio_codec.is_empty() {
                    None
                } else {
                    Some(info.audio_codec)
                },
            })
        }
    }

    async fn video_thumbnail(
        &self,
        request: &ExtractVideoThumbnailRequest,
    ) -> Result<VideoThumbnail, Error> {
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        {
            let output_path = request.output_path.to_string_lossy();
            let result = super::ffi::extract_video_thumbnail(
                &request.source_uri,
                request.quality as i32,
                request.max_width.unwrap_or(0) as i32,
                request.max_height.unwrap_or(0) as i32,
                request.time_ms.map(|v| v as i64).unwrap_or(-1),
                output_path.as_ref(),
            );
            if !result.success || result.path.is_empty() {
                return Err(Error::internal(if result.error.is_empty() {
                    "extract_video_thumbnail failed".to_string()
                } else {
                    result.error
                }));
            }

            Ok(VideoThumbnail {
                path: PathBuf::from(result.path),
                width: result.width,
                height: result.height,
                mime_type: if result.mime_type.is_empty() {
                    None
                } else {
                    Some(result.mime_type)
                },
            })
        }
    }

    fn start_native_compress_video(&self, request: &CompressVideoRequest) -> Result<(), Error> {
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        {
            let output_path = request.output_path.to_string_lossy();
            let quality = request.quality.map(|v| match v {
                crate::traits::media_runtime::VideoCompressQuality::Low => "low",
                crate::traits::media_runtime::VideoCompressQuality::Medium => "medium",
                crate::traits::media_runtime::VideoCompressQuality::High => "high",
            });

            if super::ffi::compress_video(
                &request.source_uri,
                quality,
                request.bitrate_kbps.unwrap_or(0),
                request.fps.unwrap_or(0),
                request.resolution_ratio.unwrap_or(0.0f32),
                output_path.as_ref(),
                request.progress_callback_id,
                request.callback_id,
            ) {
                Ok(())
            } else {
                Err(Error::internal(
                    "compress_video failed to start".to_string(),
                ))
            }
        }
    }

    fn cancel_native_compress_video(&self, callback_id: u64) -> Result<(), Error> {
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        {
            if super::ffi::cancel_compress_video(callback_id) {
                Ok(())
            } else {
                Err(Error::internal(
                    "cancel_compress_video: no running job".to_string(),
                ))
            }
        }
    }
}

fn pick_media_impl(request: PickMediaRequest, callback_id: u64) -> Result<(), Error> {
    let max_count = request.max_count;
    let mode = match request.mode {
        PickMediaMode::Images => "image",
        PickMediaMode::Videos => "video",
        PickMediaMode::Mix => "mix",
    };
    let source_types: Vec<String> = request
        .source_types
        .iter()
        .map(|s| match s {
            MediaSource::Album => "album".to_string(),
            MediaSource::Camera => "camera".to_string(),
        })
        .collect();
    let camera_facing = request.camera_facing.map(|c| match c {
        CameraFacing::Front => "front",
        CameraFacing::Back => "back",
    });
    let max_duration = request.max_duration_seconds;

    let source_types_json = serde_json::to_string(&source_types)
        .map_err(|e| Error::internal(format!("Failed to serialize source types: {}", e)))?;

    let camera_facing_str = camera_facing.unwrap_or("back");

    let success = pick_media(
        max_count,
        mode,
        &source_types_json,
        camera_facing_str,
        max_duration,
        callback_id,
    );
    if success {
        Ok(())
    } else {
        Err(Error::internal(
            "Failed to start media selection on Apple platform".to_string(),
        ))
    }
}

#[cfg(target_os = "ios")]
mod ios {
    use super::*;
    use crate::apple::ffi::scan_code;
    use crate::traits::media_interaction::ScanType;
    use block2::RcBlock;
    use dispatch2::{dispatch_block_t, run_on_main};
    use objc2::runtime::Bool;
    use objc2_foundation::{NSError, NSString, NSURL};
    use objc2_photos::{
        PHAccessLevel, PHAssetCreationRequest, PHAuthorizationStatus, PHPhotoLibrary,
    };
    use std::sync::{Arc, Mutex};
    use tokio::sync::oneshot;

    const PHOTOS_PERMISSION_DENIED: &str = "Photos permission denied";

    pub(super) async fn save_image_to_album(file_uri: &str) -> Result<(), Error> {
        let path = resolve_file_uri(file_uri)?;
        ensure_photo_authorization().await?;
        perform_photo_library_change(path, false).await
    }

    pub(super) async fn save_video_to_album(file_uri: &str) -> Result<(), Error> {
        let path = resolve_file_uri(file_uri)?;
        ensure_photo_authorization().await?;
        perform_photo_library_change(path, true).await
    }

    async fn ensure_photo_authorization() -> Result<(), Error> {
        let access_level = PHAccessLevel::AddOnly;
        let initial_status = run_on_main(move |_| unsafe {
            PHPhotoLibrary::authorizationStatusForAccessLevel(access_level)
        });
        if is_authorized(initial_status) {
            return Ok(());
        }

        // The host's permission gate runs in Swift around the system prompt.
        let (tx, rx) = oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::apple::ffi::request_photo_add_access());
        });
        let granted = rx
            .await
            .map_err(|_| Error::internal("Photos permission request was canceled".to_string()))?;

        if granted {
            Ok(())
        } else {
            Err(Error::internal(PHOTOS_PERMISSION_DENIED.to_string()))
        }
    }

    fn is_authorized(status: PHAuthorizationStatus) -> bool {
        matches!(
            status,
            PHAuthorizationStatus::Authorized | PHAuthorizationStatus::Limited
        )
    }

    fn resolve_file_uri(input: &str) -> Result<String, Error> {
        if let Some(stripped) = input.strip_prefix("file://") {
            Ok(stripped.to_string())
        } else {
            Ok(input.to_string())
        }
    }

    async fn perform_photo_library_change(path: String, is_video: bool) -> Result<(), Error> {
        let (tx, rx) = oneshot::channel();
        let sender = Arc::new(Mutex::new(Some(tx)));
        run_on_main(move |_| {
            let ns_path = NSString::from_str(&path);
            let file_url = NSURL::fileURLWithPath(&ns_path);
            let creation_error = Arc::new(Mutex::new(None::<String>));
            let creation_error_for_change = Arc::clone(&creation_error);
            let change_block = RcBlock::<dyn Fn()>::new(move || {
                let created = if is_video {
                    unsafe {
                        PHAssetCreationRequest::creationRequestForAssetFromVideoAtFileURL(&file_url)
                    }
                } else {
                    unsafe {
                        PHAssetCreationRequest::creationRequestForAssetFromImageAtFileURL(&file_url)
                    }
                };
                if created.is_none()
                    && let Ok(mut guard) = creation_error_for_change.lock()
                {
                    *guard = Some(format!(
                        "Failed to create photo asset from {} file",
                        if is_video { "video" } else { "image" }
                    ));
                }
            });

            let sender = Arc::clone(&sender);
            let completion = RcBlock::new(move |success: Bool, error: *mut NSError| {
                let result = if let Some(message) =
                    creation_error.lock().ok().and_then(|guard| guard.clone())
                {
                    Err(message)
                } else if success.as_bool() {
                    Ok(())
                } else if error.is_null() {
                    Err("Photo library change failed".to_string())
                } else {
                    let message = unsafe { ns_error_to_string(&*error) };
                    Err(format!("Photo library change failed: {message}"))
                };
                if let Some(tx) = sender.lock().ok().and_then(|mut guard| guard.take()) {
                    let _ = tx.send(result);
                }
            });

            let library = unsafe { PHPhotoLibrary::sharedPhotoLibrary() };
            let block_ptr = RcBlock::as_ptr(&change_block) as dispatch_block_t;
            unsafe {
                library.performChanges_completionHandler(block_ptr, Some(&completion));
            }
        });

        rx.await
            .map_err(|_| Error::internal("Photo library change was canceled".to_string()))?
            .map_err(Error::internal)
    }

    fn ns_error_to_string(error: &NSError) -> String {
        error.localizedDescription().to_string()
    }

    pub(super) fn scan_code_impl(request: ScanCodeRequest, callback_id: u64) -> Result<(), Error> {
        let type_codes: Vec<i32> = request.scan_types.iter().map(|t| t.wire_code()).collect();

        let types_json = serde_json::to_string(&type_codes)
            .map_err(|e| Error::internal(format!("Failed to encode scan types: {}", e)))?;

        let started = scan_code(&types_json, request.only_from_camera, callback_id);
        if started {
            Ok(())
        } else {
            Err(Error::internal(
                "Failed to initiate scanCode on Apple platform".to_string(),
            ))
        }
    }
}

/// `invalid_data` marks a file that is not that kind of media.
fn info_failure(invalid_data: bool, error: String, op: &str) -> Error {
    let message = if error.is_empty() {
        format!("{op} failed")
    } else {
        error
    };
    if invalid_data {
        Error::invalid_data(message)
    } else {
        Error::internal(message)
    }
}
