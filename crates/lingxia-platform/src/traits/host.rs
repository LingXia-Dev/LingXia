//! The platform as one bound. [`Host`] gathers what every platform does;
//! what only a desktop, a handheld or a self-updating build has hangs off it
//! as an associated group that is [`Absent`] elsewhere, so code for a group
//! can only run where the platform hands the group out.
//!
//! Groups every platform has are assembled from the hidden `Native*` traits
//! each platform implements; the optional groups are implemented directly.

use std::future::Future;
use std::io::Read;
use std::path::{Path, PathBuf};

use lingxia_error::Error;
use lingxia_surface::LayoutPresentationPlan;

use super::app_runtime::{
    AnimationType, DesktopBannerPending, DesktopBannerShow, DesktopBannerSource,
    LocalNotificationShow, LocalNotificationStatus, LxAppRegionMoves, NativeHost, Region,
    ShowLxApp, TrayMenuItem,
};
use super::device::{NativeDevice, NativeHardware};
use super::gesture::{
    AppGestureRequest, AppGestureResult, ChromeElement, FlingDirection, GestureInput,
    GestureTarget, HostCapability, InputReceiver, NativeGesture, PullRefreshIndicator, WindowFrame,
};
use super::keyboard::{AppKeyboardRequest, AppKeyboardResult, NativeKeyboard};
use super::mouse::{AppMouseRequest, AppMouseResult, NativeMouse};
use super::pull_to_refresh::NativePullRefresh;
use super::screenshot::{
    EncodedScreenshot, NativeScreenshot, NativeWindowRaise, ScreenshotQuality, WindowInfo,
};
use super::stream_decoder::NativeStreamDecoders;
use super::ui::{
    LaunchHandoff, ManagedSurfaceFuture, ManagedSurfaceProviderDestroyRequest,
    ManagedSurfaceProviderRequest, NativeChrome, NativeLaunchFace, NativeSurfaces, SurfaceRequest,
};
use super::update::NativeUpdate;
use crate::AssetFileEntry;
use crate::{DeviceInfo, ScreenInfo};

/// Every platform, as one bound.
pub trait Host:
    HostEnv
    + Presenter
    + PageChrome
    + super::ui::Appearance
    + super::links::Links
    + Notifications
    + super::permissions::Permissions
    + super::file::Files
    + super::file_handle::FileHandles
    + super::clipboard::Clipboard
    + super::share::Share
    + super::location::Location
    + super::connectivity::Connectivity
    + super::secure_store::SecureStore
    + super::media_interaction::MediaPicker
    + super::media_runtime::MediaTools
    + super::audio::AudioBackend
    + NativeStreamDecoders
    + super::update::StoreUpdate
    + Automation
    + super::capabilities::HostCapabilities
    + Send
    + Sync
    + 'static
{
    /// Desktop shell chrome. [`Absent`] on phones and tablets.
    type Desktop: DesktopChrome + DesktopAutomation;
    /// What only a handheld has. [`Absent`] on desktop.
    type Handheld: HandheldDevice;
    /// Installing the host app's own update. [`Absent`] where a store owns updates.
    type Installer: SelfInstall;

    fn desktop(&self) -> Option<&Self::Desktop>;
    fn handheld(&self) -> Option<&Self::Handheld>;
    /// `None` also when this install cannot replace itself (a packaged build).
    fn installer(&self) -> Option<&Self::Installer>;

    /// The desktop group, or not-supported naming `what` was asked for.
    fn require_desktop(&self, what: &str) -> Result<&Self::Desktop, Error> {
        self.desktop().ok_or_else(|| unavailable(what))
    }

    fn require_handheld(&self, what: &str) -> Result<&Self::Handheld, Error> {
        self.handheld().ok_or_else(|| unavailable(what))
    }

    fn require_installer(&self, what: &str) -> Result<&Self::Installer, Error> {
        self.installer().ok_or_else(|| unavailable(what))
    }
}

fn unavailable(what: &str) -> Error {
    Error::not_supported(format!("{what} is not available on this platform"))
}

/// The group a platform does not have. No value of it exists, so nothing
/// typed against it can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Absent {}

/// The host process and the device it runs on.
pub trait HostEnv: Send + Sync + 'static {
    fn read_asset<'a>(&'a self, path: &str) -> Result<Box<dyn Read + 'a>, Error>;
    /// The asset as a file of its own, where the platform unpacks the app package.
    fn asset_file(&self, path: &str) -> Option<PathBuf>;
    fn asset_dir_iter<'a>(
        &'a self,
        asset_dir: &str,
    ) -> Box<dyn Iterator<Item = Result<AssetFileEntry<'a>, Error>> + 'a>;
    fn app_data_dir(&self) -> PathBuf;
    fn app_cache_dir(&self) -> PathBuf;
    fn get_app_identifier(&self) -> Result<String, Error>;
    fn get_system_locale(&self) -> &str;
    fn preferred_languages(&self) -> Vec<String>;
    fn exit(&self) -> Result<(), Error>;
    fn device_info(&self) -> DeviceInfo;
    fn screen_info(&self) -> ScreenInfo;
    /// Total physical memory in bytes.
    fn get_memory_info(&self) -> Result<u64, Error>;
    fn get_cpu_count(&self) -> usize;
    /// Total storage in bytes.
    fn get_storage_total_bytes(&self) -> Result<u64, Error>;
    /// Installed by a platform store; such a build never self-updates.
    fn installed_from_store(&self) -> bool;
}

impl<P: NativeHost + NativeDevice + NativeHardware + NativeUpdate> HostEnv for P {
    fn read_asset<'a>(&'a self, path: &str) -> Result<Box<dyn Read + 'a>, Error> {
        NativeHost::read_asset(self, path)
    }
    fn asset_file(&self, path: &str) -> Option<PathBuf> {
        NativeHost::asset_file(self, path)
    }
    fn asset_dir_iter<'a>(
        &'a self,
        asset_dir: &str,
    ) -> Box<dyn Iterator<Item = Result<AssetFileEntry<'a>, Error>> + 'a> {
        NativeHost::asset_dir_iter(self, asset_dir)
    }
    fn app_data_dir(&self) -> PathBuf {
        NativeHost::app_data_dir(self)
    }
    fn app_cache_dir(&self) -> PathBuf {
        NativeHost::app_cache_dir(self)
    }
    fn get_app_identifier(&self) -> Result<String, Error> {
        NativeHost::get_app_identifier(self)
    }
    fn get_system_locale(&self) -> &str {
        NativeHost::get_system_locale(self)
    }
    fn preferred_languages(&self) -> Vec<String> {
        NativeHost::preferred_languages(self)
    }
    fn exit(&self) -> Result<(), Error> {
        NativeHost::exit(self)
    }
    fn device_info(&self) -> DeviceInfo {
        NativeDevice::device_info(self)
    }
    fn screen_info(&self) -> ScreenInfo {
        NativeDevice::screen_info(self)
    }
    fn get_memory_info(&self) -> Result<u64, Error> {
        NativeHardware::get_memory_info(self)
    }
    fn get_cpu_count(&self) -> usize {
        NativeHardware::get_cpu_count(self)
    }
    fn get_storage_total_bytes(&self) -> Result<u64, Error> {
        NativeHardware::get_storage_total_bytes(self)
    }
    fn installed_from_store(&self) -> bool {
        NativeUpdate::installed_from_store(self)
    }
}

/// Showing lxapps, their pages and surfaces.
pub trait Presenter: Send + Sync + 'static {
    fn show_lxapp(&self, request: ShowLxApp) -> Result<(), Error>;
    fn hide_lxapp(&self, appid: String, session_id: u64) -> Result<(), Error>;
    fn reports_sheet_presented(&self) -> bool {
        false
    }
    /// Present another page instance, `webtag`, of the lxapp.
    fn navigate(
        &self,
        appid: String,
        webtag: String,
        animation_type: AnimationType,
    ) -> Result<(), Error>;
    fn request_lxapp_main_activation(&self, appid: &str, newly_shown: bool);
    fn lxapp_region_moves(&self) -> LxAppRegionMoves;
    fn move_app_region(&self, appid: &str, to: Region) -> Result<(), Error>;
    fn present_layout(&self, window_id: &str, plan: &LayoutPresentationPlan) -> Result<(), Error>;
    fn present_surface(&self, request: SurfaceRequest) -> Result<(), Error>;
    fn close_surface(&self, app_id: &str, id: &str, reason: &str) -> Result<(), Error>;
    fn show_surface(&self, app_id: &str, id: &str) -> Result<(), Error>;
    fn hide_surface(&self, app_id: &str, id: &str) -> Result<(), Error>;
    fn ensure_managed_surface_provider(
        &self,
        request: ManagedSurfaceProviderRequest,
    ) -> ManagedSurfaceFuture;
    fn destroy_managed_surface_provider(
        &self,
        request: ManagedSurfaceProviderDestroyRequest,
    ) -> ManagedSurfaceFuture;
    /// The launch face has done its job; at most once per process.
    fn lift_launch_face(&self, handoff: LaunchHandoff);
}

impl<P: NativeHost + NativeSurfaces + NativeLaunchFace> Presenter for P {
    fn show_lxapp(&self, request: ShowLxApp) -> Result<(), Error> {
        NativeHost::show_lxapp(self, request)
    }
    fn hide_lxapp(&self, appid: String, session_id: u64) -> Result<(), Error> {
        NativeHost::hide_lxapp(self, appid, session_id)
    }
    fn reports_sheet_presented(&self) -> bool {
        NativeHost::reports_sheet_presented(self)
    }
    fn navigate(
        &self,
        appid: String,
        webtag: String,
        animation_type: AnimationType,
    ) -> Result<(), Error> {
        NativeHost::navigate(self, appid, webtag, animation_type)
    }
    fn request_lxapp_main_activation(&self, appid: &str, newly_shown: bool) {
        NativeHost::request_lxapp_main_activation(self, appid, newly_shown)
    }
    fn lxapp_region_moves(&self) -> LxAppRegionMoves {
        NativeHost::lxapp_region_moves(self)
    }
    fn move_app_region(&self, appid: &str, to: Region) -> Result<(), Error> {
        NativeHost::move_app_region(self, appid, to)
    }
    fn present_layout(&self, window_id: &str, plan: &LayoutPresentationPlan) -> Result<(), Error> {
        NativeSurfaces::present_layout(self, window_id, plan)
    }
    fn present_surface(&self, request: SurfaceRequest) -> Result<(), Error> {
        NativeSurfaces::present_surface(self, request)
    }
    fn close_surface(&self, app_id: &str, id: &str, reason: &str) -> Result<(), Error> {
        NativeSurfaces::close_surface(self, app_id, id, reason)
    }
    fn show_surface(&self, app_id: &str, id: &str) -> Result<(), Error> {
        NativeSurfaces::show_surface(self, app_id, id)
    }
    fn hide_surface(&self, app_id: &str, id: &str) -> Result<(), Error> {
        NativeSurfaces::hide_surface(self, app_id, id)
    }
    fn ensure_managed_surface_provider(
        &self,
        request: ManagedSurfaceProviderRequest,
    ) -> ManagedSurfaceFuture {
        NativeSurfaces::ensure_managed_surface_provider(self, request)
    }
    fn destroy_managed_surface_provider(
        &self,
        request: ManagedSurfaceProviderDestroyRequest,
    ) -> ManagedSurfaceFuture {
        NativeSurfaces::destroy_managed_surface_provider(self, request)
    }
    fn lift_launch_face(&self, handoff: LaunchHandoff) {
        NativeLaunchFace::lift_launch_face(self, handoff)
    }
}

/// Whether native painted a chrome update now or will read it when a
/// presenter mounts. Both are success: the state is already kept in Rust.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromeApplied {
    Painted,
    /// No presenter is mounted yet.
    Deferred,
}

/// A chrome measurement, or `Deferred` when no presenter is mounted to measure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChromeReading<T> {
    Measured(T),
    Deferred,
}

/// The capsule's frame in the page, logical units.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChromeRect {
    pub width: f64,
    pub height: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

/// Native page chrome: navigation bar, tab bar, orientation, pull to refresh.
/// `webtag` is the page instance's full webview tag.
pub trait PageChrome: Send + Sync + 'static {
    fn update_navbar_ui(&self, appid: String) -> Result<ChromeApplied, Error>;
    fn update_tabbar_ui(&self, appid: String) -> Result<ChromeApplied, Error>;
    fn update_tabbar_ui_async(
        &self,
        appid: String,
    ) -> impl Future<Output = Result<ChromeApplied, Error>> + Send;
    fn update_orientation_ui(&self, appid: String) -> Result<(), Error>;
    /// The visible capsule once native chrome has laid out; `None` when there is none.
    fn measure_page_chrome_capsule(
        &self,
        appid: String,
    ) -> impl Future<Output = Result<ChromeReading<Option<ChromeRect>>, Error>> + Send;
    /// The bottom inset an immersive tab bar takes; `None` when native does not say.
    fn measure_page_chrome_tabbar_inset(
        &self,
        appid: String,
    ) -> impl Future<Output = Result<ChromeReading<Option<f64>>, Error>> + Send;
    /// Apply one chrome revision and resolve once native has laid it out.
    fn apply_page_chrome_revision(
        &self,
        appid: String,
        revision: u64,
    ) -> impl Future<Output = Result<ChromeApplied, Error>> + Send;
    /// Show the refresh indicator and run the page's `onRefresh`.
    fn start_pull_down_refresh(&self, app_id: &str, webtag: &str) -> Result<(), Error>;
    fn stop_pull_down_refresh(&self, app_id: &str, webtag: &str) -> Result<(), Error>;
}

fn applied(result: Result<(), Error>) -> Result<ChromeApplied, Error> {
    match result {
        Ok(()) => Ok(ChromeApplied::Painted),
        Err(error) if crate::error::is_presenter_unavailable(&error) => Ok(ChromeApplied::Deferred),
        Err(error) => Err(error),
    }
}

fn reading<T>(result: Result<T, Error>) -> Result<ChromeReading<T>, Error> {
    match result {
        Ok(value) => Ok(ChromeReading::Measured(value)),
        Err(error) if crate::error::is_presenter_unavailable(&error) => Ok(ChromeReading::Deferred),
        Err(error) => Err(error),
    }
}

impl<P: NativeChrome + NativePullRefresh> PageChrome for P {
    fn update_navbar_ui(&self, appid: String) -> Result<ChromeApplied, Error> {
        applied(NativeChrome::update_navbar_ui(self, appid))
    }
    fn update_tabbar_ui(&self, appid: String) -> Result<ChromeApplied, Error> {
        applied(NativeChrome::update_tabbar_ui(self, appid))
    }
    async fn update_tabbar_ui_async(&self, appid: String) -> Result<ChromeApplied, Error> {
        applied(NativeChrome::update_tabbar_ui_async(self, appid).await)
    }
    fn update_orientation_ui(&self, appid: String) -> Result<(), Error> {
        NativeChrome::update_orientation_ui(self, appid)
    }
    async fn measure_page_chrome_capsule(
        &self,
        appid: String,
    ) -> Result<ChromeReading<Option<ChromeRect>>, Error> {
        let measured = reading(NativeChrome::measure_page_chrome_capsule(self, appid).await)?;
        Ok(match measured {
            ChromeReading::Measured(Some(json)) => ChromeReading::Measured(Some(
                serde_json::from_str(&json).map_err(|error| Error::internal(error.to_string()))?,
            )),
            ChromeReading::Measured(None) => ChromeReading::Measured(None),
            ChromeReading::Deferred => ChromeReading::Deferred,
        })
    }
    async fn measure_page_chrome_tabbar_inset(
        &self,
        appid: String,
    ) -> Result<ChromeReading<Option<f64>>, Error> {
        reading(NativeChrome::measure_page_chrome_tabbar_inset(self, appid).await)
    }
    async fn apply_page_chrome_revision(
        &self,
        appid: String,
        revision: u64,
    ) -> Result<ChromeApplied, Error> {
        applied(NativeChrome::apply_page_chrome_revision(self, appid, revision).await)
    }
    fn start_pull_down_refresh(&self, app_id: &str, webtag: &str) -> Result<(), Error> {
        NativePullRefresh::start_pull_down_refresh(self, app_id, webtag)
    }
    fn stop_pull_down_refresh(&self, app_id: &str, webtag: &str) -> Result<(), Error> {
        NativePullRefresh::stop_pull_down_refresh(self, app_id, webtag)
    }
}

/// Local notifications and the app-icon badge.
pub trait Notifications: Send + Sync + 'static {
    /// Upsert a local notification: anything under `id` is replaced first.
    /// `deliver_at_ms` in the past or `None` means now.
    fn show_notification(
        &self,
        request: &LocalNotificationShow,
    ) -> impl Future<Output = Result<LocalNotificationStatus, Error>> + Send;
    fn cancel_notification(&self, id: &str) -> impl Future<Output = Result<(), Error>> + Send;
    fn cancel_all_notifications(&self) -> impl Future<Output = Result<(), Error>> + Send;
    /// Dock (macOS), taskbar (Windows), launcher icon (iOS, HarmonyOS).
    /// `Ok(false)` means there was nothing to paint on.
    fn set_app_badge(&self, text: &str) -> Result<bool, Error>;
}

impl<P: NativeHost> Notifications for P {
    fn show_notification(
        &self,
        request: &LocalNotificationShow,
    ) -> impl Future<Output = Result<LocalNotificationStatus, Error>> + Send {
        NativeHost::show_notification(self, request)
    }
    fn cancel_notification(&self, id: &str) -> impl Future<Output = Result<(), Error>> + Send {
        NativeHost::cancel_notification(self, id)
    }
    fn cancel_all_notifications(&self) -> impl Future<Output = Result<(), Error>> + Send {
        NativeHost::cancel_all_notifications(self)
    }
    fn set_app_badge(&self, text: &str) -> Result<bool, Error> {
        NativeHost::set_app_badge(self, text)
    }
}

/// Driving the app from tests and tools: windows, pictures, gestures.
pub trait Automation: Send + Sync + 'static {
    fn list_app_windows(&self) -> impl Future<Output = Result<Vec<WindowInfo>, Error>> + Send;
    fn resolve_app_window(
        &self,
        window_id: Option<&str>,
    ) -> impl Future<Output = Result<WindowInfo, Error>> + Send;
    /// PNG bytes.
    fn take_app_screenshot(
        &self,
        window_id: Option<&str>,
    ) -> impl Future<Output = Result<Vec<u8>, Error>> + Send;
    /// Screenshot encoded with a [`ScreenshotQuality`] preset.
    fn take_app_screenshot_with_quality(
        &self,
        window_id: Option<&str>,
        quality: ScreenshotQuality,
    ) -> impl Future<Output = Result<EncodedScreenshot, Error>> + Send;
    fn gesture_inputs(&self) -> Vec<GestureInput>;
    fn webview_page_gestures(&self) -> bool;
    fn host_capabilities(&self) -> Vec<HostCapability>;
    fn perform_app_gesture(
        &self,
        request: AppGestureRequest,
    ) -> impl Future<Output = Result<AppGestureResult, Error>> + Send;
    fn gesture_viewport(
        &self,
        target: GestureTarget,
    ) -> impl Future<Output = Result<[f64; 4], Error>> + Send;
    fn gesture_window_frame(
        &self,
        target: GestureTarget,
    ) -> impl Future<Output = Result<WindowFrame, Error>> + Send;
    fn input_receiver(
        &self,
        target: GestureTarget,
        at: [f64; 2],
    ) -> impl Future<Output = Result<InputReceiver, Error>> + Send;
    fn feedback_frame(
        &self,
        target: GestureTarget,
    ) -> impl Future<Output = Result<WindowFrame, Error>> + Send;
    fn orient_window(
        &self,
        landscape: bool,
    ) -> impl Future<Output = Result<[f64; 2], Error>> + Send;
    fn chrome_elements(
        &self,
        scope: Option<String>,
    ) -> impl Future<Output = Result<Vec<ChromeElement>, Error>> + Send;
    fn pull_refresh_indicator(
        &self,
        app_id: &str,
        webtag: &str,
    ) -> impl Future<Output = Result<Option<PullRefreshIndicator>, Error>> + Send;
    fn perform_edge_back(
        &self,
        window_id: Option<String>,
        edge: FlingDirection,
    ) -> impl Future<Output = Result<AppGestureResult, Error>> + Send;
}

impl<P: NativeScreenshot + NativeGesture + Send + Sync + 'static> Automation for P {
    fn list_app_windows(&self) -> impl Future<Output = Result<Vec<WindowInfo>, Error>> + Send {
        NativeScreenshot::list_app_windows(self)
    }
    async fn resolve_app_window(&self, window_id: Option<&str>) -> Result<WindowInfo, Error> {
        NativeScreenshot::resolve_app_window(self, window_id).await
    }
    async fn take_app_screenshot(&self, window_id: Option<&str>) -> Result<Vec<u8>, Error> {
        NativeScreenshot::take_app_screenshot(self, window_id).await
    }
    async fn take_app_screenshot_with_quality(
        &self,
        window_id: Option<&str>,
        quality: ScreenshotQuality,
    ) -> Result<EncodedScreenshot, Error> {
        NativeScreenshot::take_app_screenshot_with_quality(self, window_id, quality).await
    }
    fn gesture_inputs(&self) -> Vec<GestureInput> {
        NativeGesture::gesture_inputs(self)
    }
    fn webview_page_gestures(&self) -> bool {
        NativeGesture::webview_page_gestures(self)
    }
    fn host_capabilities(&self) -> Vec<HostCapability> {
        NativeGesture::host_capabilities(self)
    }
    async fn perform_app_gesture(
        &self,
        mut request: AppGestureRequest,
    ) -> Result<AppGestureResult, Error> {
        if request.button != super::mouse::AppMouseButton::Left {
            request.require_mouse(&NativeGesture::gesture_inputs(self))?;
        }
        NativeGesture::perform_app_gesture(self, request).await
    }
    fn gesture_viewport(
        &self,
        target: GestureTarget,
    ) -> impl Future<Output = Result<[f64; 4], Error>> + Send {
        NativeGesture::gesture_viewport(self, target)
    }
    fn gesture_window_frame(
        &self,
        target: GestureTarget,
    ) -> impl Future<Output = Result<WindowFrame, Error>> + Send {
        NativeGesture::gesture_window_frame(self, target)
    }
    fn input_receiver(
        &self,
        target: GestureTarget,
        at: [f64; 2],
    ) -> impl Future<Output = Result<InputReceiver, Error>> + Send {
        NativeGesture::input_receiver(self, target, at)
    }
    fn feedback_frame(
        &self,
        target: GestureTarget,
    ) -> impl Future<Output = Result<WindowFrame, Error>> + Send {
        NativeGesture::feedback_frame(self, target)
    }
    fn orient_window(
        &self,
        landscape: bool,
    ) -> impl Future<Output = Result<[f64; 2], Error>> + Send {
        NativeGesture::orient_window(self, landscape)
    }
    fn chrome_elements(
        &self,
        scope: Option<String>,
    ) -> impl Future<Output = Result<Vec<ChromeElement>, Error>> + Send {
        NativeGesture::chrome_elements(self, scope)
    }
    async fn pull_refresh_indicator(
        &self,
        app_id: &str,
        webtag: &str,
    ) -> Result<Option<PullRefreshIndicator>, Error> {
        NativeGesture::pull_refresh_indicator(self, app_id, webtag).await
    }
    fn perform_edge_back(
        &self,
        window_id: Option<String>,
        edge: FlingDirection,
    ) -> impl Future<Output = Result<AppGestureResult, Error>> + Send {
        NativeGesture::perform_edge_back(self, window_id, edge)
    }
}

/// Desktop shell chrome: tray, banners, sidebar, pins, launch at login.
pub trait DesktopChrome: Send + Sync + 'static {
    /// Set the tray (menu-bar / system-tray) badge. `Ok(false)` means a tray
    /// exists but has no visible status item to paint on.
    fn set_tray_badge(&self, text: &str) -> Result<bool, Error>;
    /// Apply the fields that are set, in order icon, title, visible; the
    /// first that fails stops the rest.
    fn set_tray(&self, patch: &TrayPatch) -> Result<(), Error>;
    /// Replace the tray dropdown menu. Item clicks reach JS by index.
    fn set_tray_menu(&self, items: &[TrayMenuItem]) -> Result<(), Error>;
    /// When intercepting, a left click on the tray item reaches only JS.
    fn set_tray_click_intercept(&self, intercept: bool) -> Result<(), Error>;
    /// Replace the resolved shell sidebar action render list. Skins render
    /// presentation metadata only and report stable ids.
    fn set_shell_sidebar_actions(
        &self,
        items: &[lingxia_shell::ResolvedShellSidebarAction],
    ) -> Result<(), Error>;
    /// Replace the ordered user Pin list. Target identity and the item limit
    /// are shell-owned.
    fn set_shell_pins(&self, items: &[lingxia_shell::ShellPin]) -> Result<(), Error>;
    /// Show or hide the "an AI assistant is in control" indicator. Its Stop
    /// button calls [`crate::request_control_session_stop`].
    fn set_control_session_indicator(&self, active: bool) -> Result<(), Error>;
    /// Whether the app is registered to launch at login.
    fn autostart_is_enabled(&self) -> Result<bool, Error>;
    /// Register or unregister the app as a per-user startup item.
    fn autostart_set_enabled(&self, enabled: bool) -> Result<(), Error>;
    /// Queue a banner. Resolves once it is visible or queued, so a later
    /// `dismiss_banner` finds it; the handle then awaits its outcome. A guest
    /// lxapp's banner names its `source` instead of the product.
    fn show_banner(
        &self,
        request: &DesktopBannerShow,
        source: Option<&DesktopBannerSource>,
    ) -> impl Future<Output = Result<DesktopBannerPending, Error>> + Send;
    /// Dismiss a visible or queued banner. Unknown ids are fine.
    fn dismiss_banner(&self, id: &str) -> Result<(), Error>;
}

/// A change to the tray item; unset fields stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrayPatch {
    /// An absolute path to an image file.
    pub icon: Option<String>,
    /// Text beside the icon on macOS, the tooltip on Windows; empty clears it.
    pub title: Option<String>,
    pub visible: Option<bool>,
}

/// Synthetic input and window raising, for tools that drive a desktop app.
pub trait DesktopAutomation: Send + Sync + 'static {
    fn perform_app_mouse(
        &self,
        request: AppMouseRequest,
    ) -> impl Future<Output = Result<AppMouseResult, Error>> + Send;
    fn perform_app_keyboard(
        &self,
        request: AppKeyboardRequest,
    ) -> impl Future<Output = Result<AppKeyboardResult, Error>> + Send;
    /// Bring one of the app's own windows (default: the main one) forward.
    /// The app acts on its own windows, so no accessibility permission is involved.
    fn raise_window(
        &self,
        window_id: Option<&str>,
        mode: RaiseMode,
    ) -> impl Future<Output = Result<Raised, Error>> + Send;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaiseMode {
    /// Only a minimized or unseen page window, without activating the app.
    IfHidden,
    /// In front of other apps' windows; keyboard focus stays where it was.
    Front,
    /// In front, with the app activated and the window key.
    FrontAndFocus,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Raised {
    /// `IfHidden` found the window already visible.
    AlreadyVisible,
    /// `IfHidden` raised it; `was` says how it was hidden.
    FromHidden { was: &'static str },
    /// `Front`/`FrontAndFocus`: the window as it is afterwards.
    Front(WindowInfo),
}

impl<P: NativeMouse + NativeKeyboard + NativeWindowRaise + Send + Sync + 'static> DesktopAutomation
    for P
{
    fn perform_app_mouse(
        &self,
        request: AppMouseRequest,
    ) -> impl Future<Output = Result<AppMouseResult, Error>> + Send {
        NativeMouse::perform_app_mouse(self, request)
    }
    fn perform_app_keyboard(
        &self,
        request: AppKeyboardRequest,
    ) -> impl Future<Output = Result<AppKeyboardResult, Error>> + Send {
        NativeKeyboard::perform_app_keyboard(self, request)
    }
    async fn raise_window(
        &self,
        window_id: Option<&str>,
        mode: RaiseMode,
    ) -> Result<Raised, Error> {
        match mode {
            RaiseMode::IfHidden => Ok(
                match NativeWindowRaise::raise_app_window_if_hidden(self).await? {
                    Some(was) => Raised::FromHidden { was },
                    None => Raised::AlreadyVisible,
                },
            ),
            RaiseMode::Front | RaiseMode::FrontAndFocus => {
                let focus = mode == RaiseMode::FrontAndFocus;
                NativeWindowRaise::bring_app_window_to_front(self, window_id, focus)
                    .await
                    .map(Raised::Front)
            }
        }
    }
}

/// What only a phone or tablet has.
pub trait HandheldDevice: Send + Sync + 'static {
    fn haptics(&self, kind: crate::HapticKind) -> Result<(), Error>;
    fn make_phone_call(&self, phone_number: &str) -> Result<(), Error>;
}

/// Installing a downloaded update of the host app itself.
pub trait SelfInstall: Send + Sync + 'static {
    /// Hand a verified package to the platform installer and show its
    /// "ready to update" prompt; `info_json` is `{version, releaseNotes}`.
    fn install_update(&self, package_path: &Path, info_json: &str) -> Result<(), Error>;
}

impl DesktopChrome for Absent {
    fn set_tray_badge(&self, _: &str) -> Result<bool, Error> {
        match *self {}
    }
    fn set_tray(&self, _: &TrayPatch) -> Result<(), Error> {
        match *self {}
    }
    fn set_tray_menu(&self, _: &[TrayMenuItem]) -> Result<(), Error> {
        match *self {}
    }
    fn set_tray_click_intercept(&self, _: bool) -> Result<(), Error> {
        match *self {}
    }
    fn set_shell_sidebar_actions(
        &self,
        _: &[lingxia_shell::ResolvedShellSidebarAction],
    ) -> Result<(), Error> {
        match *self {}
    }
    fn set_shell_pins(&self, _: &[lingxia_shell::ShellPin]) -> Result<(), Error> {
        match *self {}
    }
    fn set_control_session_indicator(&self, _: bool) -> Result<(), Error> {
        match *self {}
    }
    fn autostart_is_enabled(&self) -> Result<bool, Error> {
        match *self {}
    }
    fn autostart_set_enabled(&self, _: bool) -> Result<(), Error> {
        match *self {}
    }
    async fn show_banner(
        &self,
        _: &DesktopBannerShow,
        _: Option<&DesktopBannerSource>,
    ) -> Result<DesktopBannerPending, Error> {
        match *self {}
    }
    fn dismiss_banner(&self, _: &str) -> Result<(), Error> {
        match *self {}
    }
}

impl DesktopAutomation for Absent {
    async fn perform_app_mouse(&self, _: AppMouseRequest) -> Result<AppMouseResult, Error> {
        match *self {}
    }
    async fn perform_app_keyboard(
        &self,
        _: AppKeyboardRequest,
    ) -> Result<AppKeyboardResult, Error> {
        match *self {}
    }
    async fn raise_window(&self, _: Option<&str>, _: RaiseMode) -> Result<Raised, Error> {
        match *self {}
    }
}

impl HandheldDevice for Absent {
    fn haptics(&self, _: crate::HapticKind) -> Result<(), Error> {
        match *self {}
    }
    fn make_phone_call(&self, _: &str) -> Result<(), Error> {
        match *self {}
    }
}

impl SelfInstall for Absent {
    fn install_update(&self, _: &Path, _: &str) -> Result<(), Error> {
        match *self {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrome_answers_keep_a_missing_presenter_a_success() {
        assert_eq!(applied(Ok(())).unwrap(), ChromeApplied::Painted);
        assert_eq!(
            applied(Err(crate::error::presenter_unavailable())).unwrap(),
            ChromeApplied::Deferred
        );
        assert!(applied(Err(Error::internal("x"))).is_err());
        assert_eq!(
            reading::<Option<f64>>(Err(crate::error::presenter_unavailable())).unwrap(),
            ChromeReading::Deferred
        );
        let rect: ChromeRect = serde_json::from_str(
            r#"{"width":80,"height":32,"top":8,"right":372,"bottom":40,"left":292}"#,
        )
        .unwrap();
        assert_eq!(rect.left, 292.0);
    }
}
