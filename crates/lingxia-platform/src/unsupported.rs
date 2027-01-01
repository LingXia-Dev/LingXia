#![allow(clippy::manual_async_fn)]

use std::future::Future;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::traits::app_runtime::{
    AnimationType, LocalNotificationShow, LocalNotificationStatus, LxAppRegionMoves, NativeHost,
    OpenUrlRequest, ShowLxApp,
};
use crate::traits::audio::{AudioDeviceCapabilities, NativeAudio};
use crate::traits::clipboard::{
    Clipboard, ClipboardContents, ClipboardKind, ClipboardRead, ClipboardWrite,
};
use crate::traits::device::{NativeDevice, NativeHardware};
use crate::traits::file::{Files, OpenFile, PickDirectory, PickFiles, PickedFiles, PickedPath};
use crate::traits::gesture::{
    AppGestureRequest, AppGestureResult, ChromeElement, FlingDirection, GestureInput,
    GestureTarget, HostCapability, NativeGesture, PullRefreshIndicator, WindowFrame,
};
use crate::traits::host::Absent;
use crate::traits::location::{Location, LocationRequest, Position};
use crate::traits::media_interaction::{
    MediaPicker, PickMediaRequest, PreviewMediaRequest, SaveMediaRequest, ScanCodeRequest,
};
use crate::traits::media_runtime::{
    CompressImageRequest, CompressVideoRequest, ExtractVideoThumbnailRequest, ImageInfo,
    MediaTools, VideoInfo, VideoThumbnail,
};
use crate::traits::network::NativeNetwork;
use crate::traits::pull_to_refresh::NativePullRefresh;
use crate::traits::screenshot::{NativeScreenshot, WindowInfo};
use crate::traits::secure_store::SecureStore;
use crate::traits::share::{Share, ShareOutcome, ShareRequest};
use crate::traits::stream_decoder::{NativeStreamDecoders, VideoStreamDecoderHandle};
use crate::traits::ui::{
    Appearance, LaunchHandoff, ManagedSurfaceFuture, ManagedSurfaceProviderDestroyRequest,
    ManagedSurfaceProviderRequest, NativeChrome, NativeLaunchFace, NativeSurfaces, SurfaceRequest,
};
use crate::traits::update::NativeUpdate;
use crate::traits::wifi::{NativeWifi, WifiConnectRequest, WifiGetConnectedRequest};
use crate::{AssetFileEntry, DeviceInfo, ScreenInfo};
use async_trait::async_trait;
use lingxia_error::Error;

#[derive(Debug, Clone)]
pub struct Platform {
    data_dir: PathBuf,
    cache_dir: PathBuf,
    locale: String,
}

impl Default for Platform {
    fn default() -> Self {
        let base = std::env::temp_dir().join("lingxia");
        Self {
            data_dir: base.join("data"),
            cache_dir: base.join("cache"),
            locale: "en-US".to_string(),
        }
    }
}

impl Platform {
    pub fn new(
        data_dir: impl Into<PathBuf>,
        cache_dir: impl Into<PathBuf>,
        locale: impl Into<String>,
    ) -> Result<Self, Error> {
        Ok(Self {
            data_dir: data_dir.into(),
            cache_dir: cache_dir.into(),
            locale: locale.into(),
        })
    }
}

fn not_supported<T>(name: &str) -> Result<T, Error> {
    Err(Error::not_supported(format!(
        "{name} is not supported on this platform"
    )))
}

impl NativeDevice for Platform {
    fn device_info(&self) -> DeviceInfo {
        DeviceInfo {
            brand: "unsupported".to_string(),
            model: std::env::consts::OS.to_string(),
            market_name: std::env::consts::OS.to_string(),
            os_name: crate::os_label().to_string(),
            os_version: String::new(),
        }
    }

    fn screen_info(&self) -> ScreenInfo {
        ScreenInfo {
            width: 0.0,
            height: 0.0,
            scale: 1.0,
        }
    }
}

impl NativeHardware for Platform {
    fn get_memory_info(&self) -> Result<u64, Error> {
        not_supported("get_memory_info")
    }

    fn get_cpu_count(&self) -> usize {
        std::thread::available_parallelism().map_or(1, |count| count.get())
    }

    fn get_storage_total_bytes(&self) -> Result<u64, Error> {
        not_supported("get_storage_total_bytes")
    }
}

impl SecureStore for Platform {
    fn secure_read(&self, _key: &str) -> Result<Option<Vec<u8>>, Error> {
        not_supported("secure store")
    }

    fn secure_write(&self, _key: &str, _value: &[u8]) -> Result<(), Error> {
        not_supported("secure store")
    }

    fn secure_delete(&self, _key: &str) -> Result<(), Error> {
        not_supported("secure store")
    }
}

impl NativeNetwork for Platform {
    fn get_network_info(&self) -> impl Future<Output = Result<String, Error>> + Send {
        async { not_supported("get_network_info") }
    }

    fn add_network_change_listener(&self, _callback_id: u64) -> Result<(), Error> {
        not_supported("network listener")
    }

    fn remove_network_change_listener(_callback_id: u64) -> Result<(), Error> {
        not_supported("network listener")
    }
}

impl NativeSurfaces for Platform {
    fn present_layout(
        &self,
        _window_id: &str,
        _plan: &lingxia_surface::LayoutPresentationPlan,
    ) -> Result<(), Error> {
        not_supported("present_layout")
    }

    fn present_surface(&self, _request: SurfaceRequest) -> Result<(), Error> {
        not_supported("surface")
    }

    fn close_surface(&self, _app_id: &str, _id: &str, _reason: &str) -> Result<(), Error> {
        not_supported("surface")
    }

    fn show_surface(&self, _app_id: &str, _id: &str) -> Result<(), Error> {
        not_supported("surface")
    }

    fn hide_surface(&self, _app_id: &str, _id: &str) -> Result<(), Error> {
        not_supported("surface")
    }

    fn ensure_managed_surface_provider(
        &self,
        _request: ManagedSurfaceProviderRequest,
    ) -> ManagedSurfaceFuture {
        Box::pin(async { not_supported("managed surface providers") })
    }

    fn destroy_managed_surface_provider(
        &self,
        _request: ManagedSurfaceProviderDestroyRequest,
    ) -> ManagedSurfaceFuture {
        Box::pin(async { not_supported("managed surface providers") })
    }
}

impl crate::traits::update::StoreUpdate for Platform {
    async fn open_store_listing(
        &self,
        _update: &crate::traits::update::StoreUpdateInfo,
    ) -> Result<(), Error> {
        not_supported("open_store_listing")
    }

    async fn present_store_prompt(
        &self,
        _update: &crate::traits::update::StoreUpdateInfo,
    ) -> Result<crate::traits::update::StorePrompt, Error> {
        not_supported("present_store_prompt")
    }
}

impl NativeUpdate for Platform {
    fn self_update_supported(&self) -> bool {
        false
    }

    fn installed_from_store(&self) -> bool {
        false
    }
}

impl NativeWifi for Platform {
    fn start_wifi(&self, _callback_id: u64) -> Result<(), Error> {
        not_supported("wifi")
    }

    fn connect_wifi(&self, _request: WifiConnectRequest) -> Result<(), Error> {
        not_supported("wifi")
    }

    fn get_wifi_list(&self, _callback_id: u64) -> Result<(), Error> {
        not_supported("wifi")
    }

    fn get_connected_wifi(&self, _request: WifiGetConnectedRequest) -> Result<(), Error> {
        not_supported("wifi")
    }

    fn is_wifi_enabled(&self) -> Result<bool, Error> {
        not_supported("wifi")
    }

    fn add_wifi_state_listener(&self, _callback_id: u64) -> Result<(), Error> {
        not_supported("wifi listener")
    }

    fn remove_wifi_state_listener(_callback_id: u64) -> Result<(), Error> {
        not_supported("wifi listener")
    }
}

impl NativeAudio for Platform {
    fn audio_capabilities(&self) -> AudioDeviceCapabilities {
        AudioDeviceCapabilities {
            earpiece: false,
            proximity: false,
        }
    }

    fn audio_attach(&self, _event_callback_id: u64) -> Result<(), Error> {
        not_supported("audio")
    }

    fn audio_send(&self, _command_json: &str) -> Result<(), Error> {
        not_supported("audio")
    }
}

#[async_trait]
impl NativeScreenshot for Platform {
    async fn list_app_windows(&self) -> Result<Vec<WindowInfo>, Error> {
        not_supported("list_app_windows")
    }

    async fn resolve_app_window(&self, _window_id: Option<&str>) -> Result<WindowInfo, Error> {
        not_supported("resolve_app_window")
    }

    async fn take_app_screenshot(&self, _window_id: Option<&str>) -> Result<Vec<u8>, Error> {
        not_supported("app screenshot")
    }
}

#[async_trait]
impl NativeGesture for Platform {
    fn gesture_inputs(&self) -> Vec<GestureInput> {
        Vec::new()
    }

    fn webview_page_gestures(&self) -> bool {
        false
    }

    fn host_capabilities(&self) -> Vec<HostCapability> {
        Vec::new()
    }

    async fn perform_app_gesture(
        &self,
        _request: AppGestureRequest,
    ) -> Result<AppGestureResult, Error> {
        not_supported("gestures")
    }

    async fn gesture_viewport(&self, _target: GestureTarget) -> Result<[f64; 4], Error> {
        not_supported("gestures")
    }

    async fn gesture_window_frame(&self, _target: GestureTarget) -> Result<WindowFrame, Error> {
        not_supported("gestures")
    }

    async fn orient_window(&self, _landscape: bool) -> Result<[f64; 2], Error> {
        not_supported("window orientation")
    }

    async fn chrome_elements(&self, _scope: Option<String>) -> Result<Vec<ChromeElement>, Error> {
        not_supported("host chrome")
    }

    async fn pull_refresh_indicator(
        &self,
        _app_id: &str,
        _webtag: &str,
    ) -> Result<Option<PullRefreshIndicator>, Error> {
        not_supported("pull-to-refresh indicator")
    }

    async fn perform_edge_back(
        &self,
        _window_id: Option<String>,
        _edge: FlingDirection,
    ) -> Result<AppGestureResult, Error> {
        not_supported("edge back")
    }
}

impl Files for Platform {
    fn preview_file(&self, _request: OpenFile) -> impl Future<Output = Result<(), Error>> + Send {
        async { not_supported("preview_file") }
    }

    fn open_in_other_app(
        &self,
        _request: OpenFile,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        async { not_supported("open_in_other_app") }
    }

    fn reveal_in_file_manager(
        &self,
        _path: &std::path::Path,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        async { not_supported("reveal_in_file_manager") }
    }

    fn pick_files(
        &self,
        _request: PickFiles,
    ) -> impl Future<Output = Result<PickedFiles, Error>> + Send {
        async { not_supported("pick_files") }
    }

    fn pick_directory(
        &self,
        _request: PickDirectory,
    ) -> impl Future<Output = Result<crate::traits::UserChoice<PickedPath>, Error>> + Send {
        async { not_supported("pick_directory") }
    }
}

impl crate::traits::file_handle::FileHandles for Platform {
    fn open_file_handle(
        &self,
        _req: crate::traits::file_handle::OpenFileHandle,
    ) -> impl Future<
        Output = Result<
            crate::traits::UserChoice<crate::traits::file_handle::OpenedFileHandle>,
            Error,
        >,
    > + Send {
        async { not_supported("open_file_handle") }
    }

    fn save_file_handle(
        &self,
        _req: crate::traits::file_handle::SaveFileHandle,
    ) -> impl Future<
        Output = Result<
            crate::traits::UserChoice<(
                crate::traits::file_handle::OpenedFileHandle,
                crate::traits::file_handle::FileHandleStamp,
            )>,
            Error,
        >,
    > + Send {
        async { not_supported("save_file_handle") }
    }

    fn stat_file_handle(
        &self,
        _grant: &crate::traits::file_handle::FileHandleGrant,
    ) -> impl Future<Output = Result<crate::traits::file_handle::FileHandleStamp, Error>> + Send
    {
        async { not_supported("stat_file_handle") }
    }

    fn read_file_handle(
        &self,
        _grant: &crate::traits::file_handle::FileHandleGrant,
        _max_bytes: u64,
    ) -> impl Future<Output = Result<(Vec<u8>, crate::traits::file_handle::FileHandleStamp), Error>> + Send
    {
        async { not_supported("read_file_handle") }
    }

    fn replace_file_handle(
        &self,
        _grant: &crate::traits::file_handle::FileHandleGrant,
        _data: Vec<u8>,
    ) -> impl Future<Output = Result<crate::traits::file_handle::FileHandleStamp, Error>> + Send
    {
        async { not_supported("replace_file_handle") }
    }

    fn retain_file_handle(
        &self,
        _grant: &crate::traits::file_handle::FileHandleGrant,
    ) -> impl Future<Output = Result<crate::traits::file_handle::FileHandleGrant, Error>> + Send
    {
        async { not_supported("retain_file_handle") }
    }

    fn release_file_handle(
        &self,
        _grant: &crate::traits::file_handle::FileHandleGrant,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        async { not_supported("release_file_handle") }
    }

    fn retained_file_handles(
        &self,
    ) -> impl Future<Output = Result<Vec<crate::traits::file_handle::FileHandleGrant>, Error>> + Send
    {
        async { Ok(Vec::new()) }
    }
}

impl Location for Platform {
    fn location_services_enabled(&self) -> Result<bool, Error> {
        not_supported("location_services_enabled")
    }

    fn current_location(
        &self,
        _config: LocationRequest,
    ) -> impl Future<Output = Result<Position, Error>> + Send {
        async { not_supported("current_location") }
    }
}

impl MediaPicker for Platform {
    fn start_native_preview(&self, _request: PreviewMediaRequest) -> Result<(), Error> {
        not_supported("preview_media")
    }

    fn close_native_preview(&self, _callback_id: u64) -> Result<(), Error> {
        not_supported("cancel_preview")
    }

    fn pick_media(
        &self,
        _request: PickMediaRequest,
    ) -> impl Future<
        Output = Result<
            crate::traits::UserChoice<Vec<crate::traits::media_interaction::PickedMedia>>,
            Error,
        >,
    > + Send {
        let native = { async { not_supported("pick_media") } };
        async move { crate::traits::media_interaction::picked_media(native.await) }
    }

    fn scan_code(
        &self,
        _request: ScanCodeRequest,
    ) -> impl Future<
        Output = Result<
            crate::traits::UserChoice<crate::traits::media_interaction::ScannedCode>,
            Error,
        >,
    > + Send {
        let native = { async { not_supported("scan_code") } };
        async move { crate::traits::media_interaction::scanned_code(native.await) }
    }

    fn save_image_to_photos_album(
        &self,
        _request: SaveMediaRequest,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        async { not_supported("save_image_to_photos_album") }
    }

    fn save_video_to_photos_album(
        &self,
        _request: SaveMediaRequest,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        async { not_supported("save_video_to_photos_album") }
    }
}

impl MediaTools for Platform {
    async fn copy_library_item(
        &self,
        _uri: &str,
        _dest_path: &Path,
        _kind: crate::traits::media_interaction::MediaKind,
    ) -> Result<(), Error> {
        not_supported("copy_album_media_to_file")
    }

    async fn image_info(&self, _uri: &str) -> Result<ImageInfo, Error> {
        not_supported("get_image_info")
    }

    async fn compress_image(&self, _request: &CompressImageRequest) -> Result<PathBuf, Error> {
        not_supported("compress_image")
    }

    fn start_native_compress_video(&self, _request: &CompressVideoRequest) -> Result<(), Error> {
        not_supported("compress_video")
    }

    fn cancel_native_compress_video(&self, _callback_id: u64) -> Result<(), Error> {
        not_supported("cancel_compress_video")
    }

    async fn video_info(&self, _uri: &str) -> Result<VideoInfo, Error> {
        not_supported("get_video_info")
    }

    async fn video_thumbnail(
        &self,
        _request: &ExtractVideoThumbnailRequest,
    ) -> Result<VideoThumbnail, Error> {
        not_supported("extract_video_thumbnail")
    }
}

impl Clipboard for Platform {
    fn write_clipboard(
        &self,
        _item: ClipboardWrite,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        async { not_supported("clipboard.write") }
    }

    fn read_clipboard(
        &self,
        _request: ClipboardRead,
    ) -> impl Future<Output = Result<crate::traits::UserChoice<ClipboardContents>, Error>> + Send
    {
        async { not_supported("clipboard.read") }
    }

    fn clear_clipboard(&self) -> impl Future<Output = Result<(), Error>> + Send {
        async { not_supported("clipboard.clear") }
    }

    fn clipboard_kinds(
        &self,
    ) -> impl Future<Output = Result<crate::traits::UserChoice<Vec<ClipboardKind>>, Error>> + Send
    {
        async { not_supported("clipboard.kinds") }
    }
}

impl Share for Platform {
    fn share(
        &self,
        _request: ShareRequest,
    ) -> impl Future<Output = Result<ShareOutcome, Error>> + Send {
        async { not_supported("share") }
    }
}

impl Appearance for Platform {
    fn host_appearance_dark(&self) -> bool {
        false
    }

    fn apply_lxapp_appearance(&self, _appid: &str, _dark: bool) -> Result<(), Error> {
        not_supported("apply_lxapp_appearance")
    }

    fn clear_lxapp_appearance(&self, _appid: &str) {}

    fn set_host_color_mode(&self, _dark: Option<bool>) {}
}

// No launch face is ever shown here.
impl NativeLaunchFace for Platform {
    fn lift_launch_face(&self, _handoff: LaunchHandoff) {}
}

impl NativeChrome for Platform {
    fn update_navbar_ui(&self, _appid: String) -> Result<(), Error> {
        not_supported("update_navbar_ui")
    }

    fn update_tabbar_ui(&self, _appid: String) -> Result<(), Error> {
        not_supported("update_tabbar_ui")
    }

    fn update_tabbar_ui_async(
        &self,
        _appid: String,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        async { not_supported("update_tabbar_ui") }
    }

    fn update_orientation_ui(&self, _appid: String) -> Result<(), Error> {
        not_supported("update_orientation_ui")
    }

    fn measure_page_chrome_capsule(
        &self,
        _appid: String,
    ) -> impl Future<Output = Result<Option<String>, Error>> + Send {
        async { not_supported("page chrome") }
    }

    fn measure_page_chrome_tabbar_inset(
        &self,
        _appid: String,
    ) -> impl Future<Output = Result<Option<f64>, Error>> + Send {
        async { not_supported("page chrome") }
    }

    fn apply_page_chrome_revision(
        &self,
        _appid: String,
        _revision: u64,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        async { not_supported("page chrome") }
    }
}

impl NativePullRefresh for Platform {
    fn start_pull_down_refresh(&self, _app_id: &str, _webtag: &str) -> Result<(), Error> {
        not_supported("start_pull_down_refresh")
    }

    fn stop_pull_down_refresh(&self, _app_id: &str, _webtag: &str) -> Result<(), Error> {
        not_supported("stop_pull_down_refresh")
    }
}

impl NativeStreamDecoders for Platform {
    fn create_stream_decoder(
        &self,
        _component_id: &str,
    ) -> Result<Box<dyn VideoStreamDecoderHandle>, Error> {
        not_supported("create_stream_decoder")
    }
}

impl NativeHost for Platform {
    fn read_asset<'a>(&'a self, _path: &str) -> Result<Box<dyn Read + 'a>, Error> {
        not_supported("read_asset")
    }

    fn asset_dir_iter<'a>(
        &'a self,
        _asset_dir: &str,
    ) -> Box<dyn Iterator<Item = Result<AssetFileEntry<'a>, Error>> + 'a> {
        Box::new(std::iter::once(not_supported("asset_dir_iter")))
    }

    fn app_data_dir(&self) -> PathBuf {
        self.data_dir.clone()
    }

    fn app_cache_dir(&self) -> PathBuf {
        self.cache_dir.clone()
    }

    fn get_app_identifier(&self) -> Result<String, Error> {
        not_supported("get_app_identifier")
    }

    fn get_system_locale(&self) -> &str {
        &self.locale
    }

    fn preferred_languages(&self) -> Vec<String> {
        vec![self.locale.clone()]
    }

    fn show_lxapp(&self, _request: ShowLxApp) -> Result<(), Error> {
        not_supported("show_lxapp")
    }

    fn hide_lxapp(&self, _appid: String, _session_id: u64) -> Result<(), Error> {
        not_supported("hide_lxapp")
    }

    fn exit(&self) -> Result<(), Error> {
        not_supported("exit")
    }

    fn navigate(
        &self,
        _appid: String,
        _webtag: String,
        _animation_type: AnimationType,
    ) -> Result<(), Error> {
        not_supported("navigate")
    }

    fn request_lxapp_main_activation(&self, _appid: &str, _newly_shown: bool) {}

    fn lxapp_region_moves(&self) -> LxAppRegionMoves {
        LxAppRegionMoves::Unsupported
    }

    fn move_app_region(
        &self,
        _appid: &str,
        _to: crate::traits::app_runtime::Region,
    ) -> Result<(), Error> {
        Err(Error::not_supported(
            "moving an lxapp between regions in the shell".to_string(),
        ))
    }

    fn set_app_badge(&self, _text: &str) -> Result<bool, Error> {
        not_supported("app badge")
    }

    async fn show_notification(
        &self,
        _request: &LocalNotificationShow,
    ) -> Result<LocalNotificationStatus, Error> {
        not_supported("notification")
    }

    async fn cancel_notification(&self, _id: &str) -> Result<(), Error> {
        not_supported("notification")
    }

    async fn cancel_all_notifications(&self) -> Result<(), Error> {
        not_supported("notification")
    }
}

impl crate::traits::host::Host for Platform {
    type Desktop = Absent;
    type Handheld = Absent;
    type Installer = Absent;

    fn desktop(&self) -> Option<&Self::Desktop> {
        None
    }

    fn handheld(&self) -> Option<&Self::Handheld> {
        None
    }

    fn installer(&self) -> Option<&Self::Installer> {
        None
    }
}

impl crate::traits::links::Links for Platform {
    async fn open_url(&self, _req: OpenUrlRequest) -> Result<crate::traits::links::Opened, Error> {
        not_supported("open_url")
    }

    async fn close_tab(&self, _tab_id: &str) -> Result<(), Error> {
        not_supported("browser tab")
    }

    async fn activate_tab(&self, _tab_id: &str) -> Result<(), Error> {
        not_supported("browser tab")
    }
}

use crate::traits::capabilities::{Capabilities, DesktopCapabilities, HostCapabilities, Os};

impl HostCapabilities for Platform {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            os: Os::Other,
            desktop: Some(DesktopCapabilities::default()),
            handheld: None,
            badge: Default::default(),
            permissions: Default::default(),
            pickers: Default::default(),
            tabs: crate::traits::capabilities::TabControl::None,
            presentation: crate::traits::capabilities::PresentationContract::default(),
            pseudo_console: false,
        }
    }
}

use crate::traits::permissions::{PermissionKind, PermissionState, Permissions};

impl Permissions for Platform {
    async fn notification_permission(&self) -> Result<PermissionState, Error> {
        not_supported("notification permission")
    }

    async fn request_notification_permission(&self) -> Result<PermissionState, Error> {
        not_supported("notification permission")
    }

    async fn permission(&self, kind: PermissionKind) -> Result<PermissionState, Error> {
        not_supported(&format!("permission.{}", kind.as_str()))
    }

    async fn request_permission(&self, kind: PermissionKind) -> Result<PermissionState, Error> {
        not_supported(&format!("permission.{}", kind.as_str()))
    }

    async fn open_permission_settings(&self, _name: &'static str) -> Result<(), Error> {
        not_supported("permission settings")
    }
}
