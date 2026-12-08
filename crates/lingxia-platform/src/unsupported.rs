#![allow(clippy::manual_async_fn)]

use std::future::Future;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::traits::PlatformFuture;
use crate::traits::app_runtime::{
    AnimationType, AppRuntime, DesktopBannerOutcome, DesktopBannerPending, DesktopBannerShow,
    DesktopBannerSource, LocalNotificationShow, LocalNotificationStatus, LxAppRegionMoves,
    OpenUrlRequest, OpenUrlResult, ShowLxApp,
};
use crate::traits::audio::{AudioBackend, AudioDeviceCapabilities};
use crate::traits::clipboard::{
    Clipboard, ClipboardContents, ClipboardKind, ClipboardRead, ClipboardWrite,
};
use crate::traits::device::{Device, DeviceHardware};
use crate::traits::file::{Files, OpenFile, PickDirectory, PickFiles, PickedFiles, PickedPath};
use crate::traits::gesture::{
    AppGesture, AppGestureRequest, AppGestureResult, ChromeElement, FlingDirection, GestureInput,
    GestureTarget, HostCapability, PullRefreshIndicator, WindowFrame,
};
use crate::traits::keyboard::{AppKeyboard, AppKeyboardRequest, AppKeyboardResult};
use crate::traits::location::{Location, LocationRequest, Position};
use crate::traits::media_interaction::{
    MediaPicker, PickMediaRequest, PreviewMediaRequest, SaveMediaRequest, ScanCodeRequest,
};
use crate::traits::media_runtime::{
    CompressImageRequest, CompressVideoRequest, ExtractVideoThumbnailRequest, ImageInfo,
    MediaTools, VideoInfo, VideoThumbnail,
};
use crate::traits::mouse::{AppMouse, AppMouseRequest, AppMouseResult};
use crate::traits::network::Network;
use crate::traits::pull_to_refresh::PullToRefresh;
use crate::traits::screenshot::{AppScreenshot, WindowInfo};
use crate::traits::secure_store::SecureStore;
use crate::traits::share::{Share, ShareOutcome, ShareRequest};
use crate::traits::stream_decoder::{VideoStreamDecoderHandle, VideoStreamDecoderManager};
use crate::traits::ui::{
    Appearance, LaunchFace, LaunchHandoff, ManagedSurfaceFuture,
    ManagedSurfaceProviderDestroyRequest, ManagedSurfaceProviderRequest, SurfacePresenter,
    SurfaceRequest, UIUpdate,
};
use crate::traits::update::UpdateService;
use crate::traits::video_player::{VideoPlayerHandle, VideoPlayerManager};
use crate::traits::wifi::{Wifi, WifiConnectRequest, WifiGetConnectedRequest};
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

impl Device for Platform {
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

    fn vibrate(&self, _long: bool) -> Result<(), Error> {
        not_supported("vibrate")
    }

    fn make_phone_call(&self, _phone_number: &str) -> Result<(), Error> {
        not_supported("make_phone_call")
    }
}

impl DeviceHardware for Platform {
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

impl Network for Platform {
    fn get_network_info(&self) -> impl Future<Output = Result<String, Error>> + Send {
        async { not_supported("get_network_info") }
    }

    fn add_network_change_listener(&self, _callback_id: u64) -> Result<(), Error> {
        not_supported("network listener")
    }

    fn remove_network_change_listener(&self, _callback_id: u64) -> Result<(), Error> {
        not_supported("network listener")
    }
}

impl SurfacePresenter for Platform {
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

impl UpdateService for Platform {
    fn self_update_supported(&self) -> bool {
        false
    }

    fn installed_from_store(&self) -> bool {
        false
    }

    fn install_update(&self, _package_path: &Path, _info_json: &str) -> Result<(), Error> {
        not_supported("install_update")
    }
}

impl Wifi for Platform {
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

    fn remove_wifi_state_listener(&self, _callback_id: u64) -> Result<(), Error> {
        not_supported("wifi listener")
    }
}

impl AudioBackend for Platform {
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
impl AppScreenshot for Platform {
    async fn list_app_windows(&self) -> Result<Vec<WindowInfo>, Error> {
        not_supported("list_app_windows")
    }

    async fn resolve_app_window(&self, _window_id: Option<&str>) -> Result<WindowInfo, Error> {
        not_supported("resolve_app_window")
    }

    async fn take_app_screenshot(&self, _window_id: Option<&str>) -> Result<Vec<u8>, Error> {
        not_supported("app screenshot")
    }

    async fn bring_app_window_to_front(
        &self,
        _window_id: Option<&str>,
        _focus: bool,
    ) -> Result<WindowInfo, Error> {
        not_supported("raising an app window")
    }

    async fn raise_app_window_if_hidden(&self) -> Result<Option<&'static str>, Error> {
        not_supported("raising an app window")
    }
}

#[async_trait]
impl AppMouse for Platform {
    async fn perform_app_mouse(&self, _request: AppMouseRequest) -> Result<AppMouseResult, Error> {
        not_supported("app mouse input")
    }
}

#[async_trait]
impl AppKeyboard for Platform {
    async fn perform_app_keyboard(
        &self,
        _request: AppKeyboardRequest,
    ) -> Result<AppKeyboardResult, Error> {
        not_supported("app keyboard input")
    }
}

#[async_trait]
impl AppGesture for Platform {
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
    fn preview_media(&self, _request: PreviewMediaRequest) -> Result<(), Error> {
        not_supported("preview_media")
    }

    fn cancel_preview(&self, _callback_id: u64) -> Result<(), Error> {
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

    fn compress_video(&self, _request: &CompressVideoRequest) -> Result<(), Error> {
        not_supported("compress_video")
    }

    fn cancel_compress_video(&self, _callback_id: u64) -> Result<(), Error> {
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
        async { not_supported("clipboard.types") }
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
impl LaunchFace for Platform {
    fn lift_launch_face(&self, _handoff: LaunchHandoff) {}
}

impl UIUpdate for Platform {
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

impl PullToRefresh for Platform {
    fn start_pull_down_refresh(&self, _app_id: &str, _webtag: &str) -> Result<(), Error> {
        not_supported("start_pull_down_refresh")
    }

    fn stop_pull_down_refresh(&self, _app_id: &str, _webtag: &str) -> Result<(), Error> {
        not_supported("stop_pull_down_refresh")
    }
}

impl VideoPlayerManager for Platform {
    fn bind_player(&self, _component_id: &str) -> Result<Box<dyn VideoPlayerHandle>, Error> {
        not_supported("bind_player")
    }

    fn set_player_callback(&self, _component_id: &str, _callback_id: u64) -> Result<(), Error> {
        not_supported("video player events")
    }
}

impl VideoStreamDecoderManager for Platform {
    fn create_stream_decoder(
        &self,
        _component_id: &str,
    ) -> Result<Box<dyn VideoStreamDecoderHandle>, Error> {
        not_supported("create_stream_decoder")
    }
}

impl AppRuntime for Platform {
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

    fn open_url(&self, _req: OpenUrlRequest) -> Result<OpenUrlResult, Error> {
        not_supported("open_url")
    }

    fn request_lxapp_main_activation(&self, _appid: &str) {}

    fn lxapp_region_moves(&self) -> LxAppRegionMoves {
        LxAppRegionMoves::Unsupported
    }

    fn move_lxapp_region(&self, _appid: &str, _to_main: bool, _edge: &str) -> bool {
        false
    }

    fn set_tray_badge(&self, _text: &str) -> Result<bool, Error> {
        not_supported("tray")
    }

    fn set_tray_icon(&self, _icon: &str) -> Result<(), Error> {
        not_supported("tray")
    }

    fn set_tray_title(&self, _text: &str) -> Result<(), Error> {
        not_supported("tray")
    }

    fn set_tray_menu(
        &self,
        _items: &[crate::traits::app_runtime::TrayMenuItem],
    ) -> Result<(), Error> {
        not_supported("tray")
    }

    fn set_tray_visible(&self, _visible: bool) -> Result<(), Error> {
        not_supported("tray")
    }

    fn set_tray_click_intercept(&self, _intercept: bool) -> Result<(), Error> {
        not_supported("tray")
    }

    fn set_shell_sidebar_actions(
        &self,
        _items: &[lingxia_shell::ResolvedShellSidebarAction],
    ) -> Result<(), Error> {
        not_supported("shell sidebar")
    }

    fn set_shell_pins(&self, _items: &[lingxia_shell::ShellPin]) -> Result<(), Error> {
        not_supported("shell pins")
    }

    fn set_control_session_indicator(&self, _active: bool) -> Result<(), Error> {
        not_supported("control session indicator")
    }

    fn set_app_badge(&self, _text: &str) -> Result<bool, Error> {
        not_supported("app badge")
    }

    fn autostart_is_enabled(&self) -> Result<bool, Error> {
        not_supported("autostart")
    }

    fn autostart_set_enabled(&self, _enabled: bool) -> Result<(), Error> {
        not_supported("autostart")
    }

    fn notification_show(
        &self,
        _request: &LocalNotificationShow,
    ) -> Result<LocalNotificationStatus, Error> {
        not_supported("notification")
    }

    fn notification_cancel(&self, _id: &str) -> Result<(), Error> {
        not_supported("notification")
    }

    fn notification_cancel_all(&self) -> Result<(), Error> {
        not_supported("notification")
    }

    fn banner_show(&self, _request: &DesktopBannerShow) -> Result<DesktopBannerOutcome, Error> {
        not_supported("banner")
    }

    fn banner_enqueue(&self, _request: &DesktopBannerShow) -> Result<DesktopBannerPending, Error> {
        not_supported("banner")
    }

    fn banner_enqueue_from(
        &self,
        _request: &DesktopBannerShow,
        _source: &DesktopBannerSource,
    ) -> Result<DesktopBannerPending, Error> {
        not_supported("banner")
    }

    fn banner_dismiss(&self, _id: &str) -> Result<(), Error> {
        not_supported("banner")
    }

    fn close_browser_tab(&self, _tab_id: &str) -> Result<(), Error> {
        not_supported("browser tab")
    }

    fn open_external(&self, _req: OpenUrlRequest) -> PlatformFuture {
        Box::pin(async { not_supported("open_external") })
    }

    fn activate_browser_tab(&self, _tab_id: String) -> PlatformFuture {
        Box::pin(async { not_supported("browser tab") })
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
}
