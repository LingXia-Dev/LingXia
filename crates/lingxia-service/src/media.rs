use lingxia_error::Error;
pub use lingxia_platform::traits::UserChoice;
pub use lingxia_platform::traits::media_interaction::{
    CameraFacing, MediaKind, MediaObjectFit, MediaPicker, MediaQuality, MediaSource, PickMediaMode,
    PickMediaRequest, PickedMedia, PreviewMediaAdvance, PreviewMediaItem, PreviewMediaRequest,
    SaveMediaRequest, ScanCodeRequest, ScanType, ScannedCode,
};

pub type Result<T> = std::result::Result<T, Error>;

pub async fn pick_media(
    runtime: &(impl MediaPicker + ?Sized),
    request: PickMediaRequest,
) -> Result<UserChoice<Vec<PickedMedia>>> {
    runtime.pick_media(request).await
}

pub fn preview_media(
    runtime: &(impl MediaPicker + ?Sized),
    request: PreviewMediaRequest,
) -> Result<()> {
    runtime.preview_media(request)
}

pub fn cancel_preview(runtime: &(impl MediaPicker + ?Sized), callback_id: u64) -> Result<()> {
    runtime.cancel_preview(callback_id)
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
