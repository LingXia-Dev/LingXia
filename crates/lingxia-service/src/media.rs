use lingxia_error::Error;
pub use lingxia_platform::traits::UserChoice;
pub use lingxia_platform::traits::media_interaction::{
    CameraFacing, MediaKind, MediaObjectFit, MediaPicker, MediaQuality, MediaSource, PickMediaMode,
    PickMediaRequest, PickedMedia, PreviewEnd, PreviewEnding, PreviewMedia, PreviewMediaAdvance,
    PreviewMediaItem, PreviewSession, SaveMediaRequest, ScanCodeRequest, ScanType, ScannedCode,
};

pub type Result<T> = std::result::Result<T, Error>;

pub async fn pick_media(
    runtime: &(impl MediaPicker + ?Sized),
    request: PickMediaRequest,
) -> Result<UserChoice<Vec<PickedMedia>>> {
    runtime.pick_media(request).await
}

pub fn preview_media<P: MediaPicker>(
    runtime: std::sync::Arc<P>,
    request: PreviewMedia,
) -> Result<PreviewSession> {
    lingxia_platform::traits::media_interaction::preview_media(runtime, request)
}

pub async fn scan_code(
    runtime: &(impl MediaPicker + ?Sized),
    request: ScanCodeRequest,
) -> Result<UserChoice<ScannedCode>> {
    runtime.scan_code(request).await
}

pub async fn save_image_to_photos_album(
    runtime: &(impl MediaPicker + ?Sized),
    request: SaveMediaRequest,
) -> Result<()> {
    runtime.save_image_to_photos_album(request).await
}

pub async fn save_video_to_photos_album(
    runtime: &(impl MediaPicker + ?Sized),
    request: SaveMediaRequest,
) -> Result<()> {
    runtime.save_video_to_photos_album(request).await
}
