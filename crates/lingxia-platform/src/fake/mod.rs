//! A platform for runtime tests: it records every call it receives and answers
//! with a success, a scripted failure, or — where no answer is sensible — a
//! not-supported error naming the method. Clones share one record.

#![allow(clippy::manual_async_fn)]

use std::collections::HashMap;
use std::future::Future;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::traits::app_runtime::{
    AnimationType, DesktopBannerPending, DesktopBannerShow, DesktopBannerSource,
    LocalNotificationShow, LocalNotificationStatus, LxAppOpenMode, LxAppRegionMoves, NativeHost,
    OpenUrlRequest, OpenUrlTarget, ShowLxApp,
};
use crate::traits::audio::{AudioDeviceCapabilities, NativeAudio};
use crate::traits::capabilities::{
    BadgeCapabilities, Capabilities, DesktopCapabilities, HandheldCapabilities, HostCapabilities,
    Os, PermissionKinds, PickerCapabilities,
};
use crate::traits::clipboard::{
    Clipboard, ClipboardContents, ClipboardKind, ClipboardRead, ClipboardWrite,
};
use crate::traits::device::{NativeDevice, NativeHardware};
use crate::traits::file::{Files, OpenFile, PickDirectory, PickFiles, PickedFiles, PickedPath};
use crate::traits::file_handle::{
    FileHandleGrant, FileHandleStamp, FileHandles, OpenFileHandle, OpenedFileHandle,
    SaveFileHandle, SavePayload,
};
use crate::traits::gesture::{
    AppGestureRequest, AppGestureResult, ChromeElement, FlingDirection, GestureInput,
    GestureTarget, HostCapability, InputReceiver, NativeGesture, PullRefreshIndicator, WindowFrame,
};
use crate::traits::keyboard::{AppKeyboardRequest, AppKeyboardResult, NativeKeyboard};
use crate::traits::location::{Location, LocationRequest, Position};
use crate::traits::media_interaction::{
    MediaKind, MediaPicker, PickMediaRequest, PreviewMediaRequest, SaveMediaRequest,
    ScanCodeRequest,
};
use crate::traits::media_runtime::{
    CompressImageRequest, CompressVideoRequest, ExtractVideoThumbnailRequest, ImageInfo,
    MediaTools, VideoInfo, VideoThumbnail,
};
use crate::traits::mouse::{AppMouseRequest, AppMouseResult, NativeMouse};
use crate::traits::network::NativeNetwork;
use crate::traits::pull_to_refresh::NativePullRefresh;
use crate::traits::screenshot::{NativeScreenshot, WindowInfo};
use crate::traits::secure_store::SecureStore;
use crate::traits::share::{Share, ShareOutcome, ShareRequest};
use crate::traits::stream_decoder::{NativeStreamDecoders, VideoStreamDecoderHandle};
use crate::traits::ui::{
    Appearance, LaunchHandoff, ManagedSurfaceFuture, ManagedSurfaceProviderDestroyRequest,
    ManagedSurfaceProviderRequest, NativeChrome, NativeLaunchFace, NativeSurfaces, SurfacePosition,
    SurfaceRequest,
};
use crate::traits::update::NativeUpdate;
use crate::traits::wifi::{NativeWifi, WifiConnectRequest, WifiGetConnectedRequest};
use crate::{AssetFileEntry, DeviceInfo, ScreenInfo};
use async_trait::async_trait;
use lingxia_error::Error;

/// How large a surface was asked to be; `None` where the request leaves it open.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceSize {
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub width_ratio: Option<f64>,
    pub height_ratio: Option<f64>,
}

/// One call the fake received, in the order received. Presentation and chrome
/// calls carry their arguments; the rest are named by `Other`.
#[derive(Debug, Clone, PartialEq)]
pub enum Call {
    ShowApp {
        app: String,
        page: String,
        mode: LxAppOpenMode,
    },
    HideApp {
        app: String,
        session: u64,
    },
    Navigate {
        app: String,
        page: String,
        animation: AnimationType,
    },
    ActivateMain {
        app: String,
        newly_shown: bool,
    },
    PresentLayout {
        window: String,
    },
    PresentSurface {
        app: String,
        id: String,
        /// What the request says, in points or as a part of the window.
        size: SurfaceSize,
        position: SurfacePosition,
        close_button: bool,
    },
    CloseSurface {
        app: String,
        id: String,
        reason: String,
    },
    ShowSurface {
        app: String,
        id: String,
    },
    HideSurface {
        app: String,
        id: String,
    },
    UpdateNavbar {
        app: String,
    },
    UpdateTabbar {
        app: String,
    },
    UpdateOrientation {
        app: String,
    },
    ApplyPageChrome {
        app: String,
        revision: u64,
    },
    ApplyAppearance {
        app: String,
        dark: bool,
    },
    ClearAppearance {
        app: String,
    },
    SetHostColorMode {
        dark: Option<bool>,
    },
    LiftLaunchFace(LaunchHandoff),
    OpenUrl {
        url: String,
        target: OpenUrlTarget,
    },
    Other {
        method: &'static str,
    },
}

impl Call {
    /// The trait method that produced this call.
    pub fn method(&self) -> &'static str {
        match self {
            Self::ShowApp { .. } => "show_lxapp",
            Self::HideApp { .. } => "hide_lxapp",
            Self::Navigate { .. } => "navigate",
            Self::ActivateMain { .. } => "request_lxapp_main_activation",
            Self::PresentLayout { .. } => "present_layout",
            Self::PresentSurface { .. } => "present_surface",
            Self::CloseSurface { .. } => "close_surface",
            Self::ShowSurface { .. } => "show_surface",
            Self::HideSurface { .. } => "hide_surface",
            Self::UpdateNavbar { .. } => "update_navbar_ui",
            Self::UpdateTabbar { .. } => "update_tabbar_ui",
            Self::UpdateOrientation { .. } => "update_orientation_ui",
            Self::ApplyPageChrome { .. } => "apply_page_chrome_revision",
            Self::ApplyAppearance { .. } => "apply_lxapp_appearance",
            Self::ClearAppearance { .. } => "clear_lxapp_appearance",
            Self::SetHostColorMode { .. } => "set_host_color_mode",
            Self::LiftLaunchFace(_) => "lift_launch_face",
            Self::OpenUrl { .. } => "open_url",
            Self::Other { method } => method,
        }
    }
}

/// An in-memory file entry for [`FakePlatform`]'s [`FileHandles`] implementation.
#[derive(Debug, Clone)]
pub struct FakeFileHandleEntry {
    pub name: String,
    pub mime_type: Option<String>,
    pub bytes: Vec<u8>,
    pub modified_ns: Option<i128>,
    pub file_id: Option<String>,
    pub writable: bool,
    pub location: Option<String>,
    pub revoked: bool,
    /// Reported on every stamp, as iOS does after re-minting a stale bookmark.
    pub refreshed_grant: Option<String>,
    /// Reported on open and save, as iOS does for a file whose every pick mints a new grant.
    pub identity: Option<String>,
    /// The mtime every write leaves, as a whole-second clock does for writes within one tick;
    /// `None` moves it 1 ms per write.
    pub write_mtime: Option<i128>,
}

impl FakeFileHandleEntry {
    pub fn new(name: impl Into<String>, bytes: Vec<u8>) -> Self {
        Self {
            name: name.into(),
            mime_type: Some("text/markdown".to_string()),
            bytes,
            modified_ns: Some(1_700_000_000_000_000_000),
            file_id: Some("1:1".to_string()),
            writable: true,
            location: Some("/fake/docs".to_string()),
            revoked: false,
            refreshed_grant: None,
            identity: None,
            write_mtime: None,
        }
    }

    fn to_stamp(&self) -> FileHandleStamp {
        let digest = if self.modified_ns.is_none() {
            Some(fake_digest_hex(&self.bytes))
        } else {
            None
        };
        FileHandleStamp {
            name: self.name.clone(),
            size: self.bytes.len() as u64,
            modified_ns: self.modified_ns,
            file_id: self.file_id.clone(),
            digest,
            writable: self.writable,
            location: self.location.clone(),
            refreshed_grant: self.refreshed_grant.clone().map(FileHandleGrant),
        }
    }
}

fn fake_digest_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

#[derive(Default)]
struct State {
    calls: Vec<Call>,
    failures: HashMap<&'static str, Error>,
    before: HashMap<&'static str, Box<dyn FnOnce() + Send>>,
    assets: HashMap<String, Vec<u8>>,
    secure: HashMap<String, Vec<u8>>,
    file_references: HashMap<String, Vec<u8>>,
    file_handles: HashMap<String, FakeFileHandleEntry>,
    next_open_handle: Option<String>,
    next_save_handle: Option<String>,
    file_handle_reads: usize,
    retained_file_handles: Vec<String>,
    dark: bool,
    /// What `input_receiver` answers; not-supported while unset.
    input_receiver: Option<crate::traits::gesture::InputReceiver>,
}

/// The test platform. Construct it like the OS platform; inspect it with
/// [`FakePlatform::calls`], script it with [`FakePlatform::fail`].
#[derive(Clone)]
pub struct FakePlatform {
    data_dir: PathBuf,
    cache_dir: PathBuf,
    asset_dir: PathBuf,
    locale: String,
    caps: Capabilities,
    state: Arc<Mutex<State>>,
}

impl Default for FakePlatform {
    fn default() -> Self {
        let base = std::env::temp_dir().join(format!("lingxia-fake-{}", std::process::id()));
        Self::with_dirs(base.join("data"), base.join("cache"), "en-US")
    }
}

impl std::fmt::Debug for FakePlatform {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FakePlatform")
            .field("data_dir", &self.data_dir)
            .field("cache_dir", &self.cache_dir)
            .finish_non_exhaustive()
    }
}

impl FakePlatform {
    /// Same shape as the Apple and unsupported OS constructors, so test code
    /// written against either keeps compiling.
    pub fn new(
        data_dir: impl Into<PathBuf>,
        cache_dir: impl Into<PathBuf>,
        locale: impl Into<String>,
    ) -> Result<Self, Error> {
        Ok(Self::with_dirs(data_dir, cache_dir, locale))
    }

    pub fn with_dirs(
        data_dir: impl Into<PathBuf>,
        cache_dir: impl Into<PathBuf>,
        locale: impl Into<String>,
    ) -> Self {
        let data_dir = data_dir.into();
        Self {
            asset_dir: data_dir.join("assets"),
            data_dir,
            cache_dir: cache_dir.into(),
            locale: locale.into(),
            caps: Self::phone_capabilities(),
            state: Arc::default(),
        }
    }

    /// The on-disk asset root the Windows host exposes. The fake serves
    /// assets from memory, so this directory holds none of them.
    pub fn asset_dir(&self) -> &Path {
        &self.asset_dir
    }

    /// A phone: no desktop chrome. This is the default.
    pub fn phone() -> Self {
        Self::default()
    }

    /// A desktop with every desktop capability.
    pub fn desktop() -> Self {
        Self::default().with_capabilities(Capabilities {
            os: Os::Other,
            desktop: Some(DesktopCapabilities {
                tray: true,
                banner: true,
                autostart: true,
                windows: true,
                full_chrome: true,
            }),
            handheld: None,
            badge: BadgeCapabilities {
                app_icon: true,
                app_icon_text: true,
                tray: true,
            },
            permissions: PermissionKinds {
                location: true,
                camera: true,
                photos: true,
            },
            pickers: PickerCapabilities {
                directory: true,
                camera: true,
            },
            tabs: crate::traits::capabilities::TabControl::None,
            presentation: crate::traits::capabilities::PresentationContract {
                runtime_creates_first_page: false,
                runtime_activates_main:
                    crate::traits::capabilities::MainActivation::WhenAlreadyListed,
                runtime_reports_page_visible: false,
                host_drives_switcher: true,
            },
            pseudo_console: false,
        })
    }

    /// Registers bytes for a simulated platform file reference (`content://`, `datashare://`).
    pub fn register_file_reference(&self, reference: impl Into<String>, bytes: Vec<u8>) {
        self.state().file_references.insert(reference.into(), bytes);
    }

    /// Registers a simulated external file handle entry under `grant`.
    pub fn insert_file_handle(&self, grant: impl Into<String>, entry: FakeFileHandleEntry) {
        self.state().file_handles.insert(grant.into(), entry);
    }

    /// Removes a simulated external file handle entry (simulating deletion on disk).
    pub fn remove_file_handle(&self, grant: &str) {
        self.state().file_handles.remove(grant);
    }

    /// Scripts the grant returned by the next `open_file_handle` call.
    pub fn set_next_open_file_handle(&self, grant: Option<String>) {
        self.state().next_open_handle = grant;
    }

    /// Scripts the grant created/updated by the next `save_file_handle` call.
    pub fn set_next_save_file_handle(&self, grant: Option<String>) {
        self.state().next_save_handle = grant;
    }

    /// Grants currently retained across restarts, in retain order.
    pub fn retained_file_handle_grants(&self) -> Vec<String> {
        self.state().retained_file_handles.clone()
    }

    /// Number of `read_file_handle` calls executed on this fake.
    pub fn file_handle_read_count(&self) -> usize {
        self.state().file_handle_reads
    }

    /// Answer `capabilities()` with `caps`; the gated calls follow it.
    pub fn with_capabilities(mut self, caps: Capabilities) -> Self {
        self.caps = caps;
        self
    }

    fn phone_capabilities() -> Capabilities {
        Capabilities {
            os: Os::Other,
            desktop: None,
            handheld: Some(HandheldCapabilities {
                haptics: true,
                save_to_photo_library: true,
                immersive_tabbar_inset: 64.0,
            }),
            badge: BadgeCapabilities {
                app_icon: true,
                app_icon_text: false,
                tray: false,
            },
            permissions: PermissionKinds {
                location: true,
                camera: true,
                photos: true,
            },
            pickers: PickerCapabilities {
                directory: false,
                camera: true,
            },
            tabs: crate::traits::capabilities::TabControl::None,
            presentation: crate::traits::capabilities::PresentationContract::default(),
            pseudo_console: false,
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Every call so far, in order.
    pub fn calls(&self) -> Vec<Call> {
        self.state().calls.clone()
    }

    /// Every call so far, clearing the record.
    pub fn take_calls(&self) -> Vec<Call> {
        std::mem::take(&mut self.state().calls)
    }

    /// The calls to one trait method, in order.
    pub fn calls_to(&self, method: &str) -> Vec<Call> {
        self.state()
            .calls
            .iter()
            .filter(|call| call.method() == method)
            .cloned()
            .collect()
    }

    /// Make every later call to `method` fail with `error` until [`Self::succeed`].
    pub fn fail(&self, method: &'static str, error: Error) {
        self.state().failures.insert(method, error);
    }

    pub fn succeed(&self, method: &'static str) {
        self.state().failures.remove(method);
    }

    /// What every later `input_receiver` answers, wherever it is asked.
    pub fn answer_input_receiver(&self, receiver: InputReceiver) {
        self.state().input_receiver = Some(receiver);
    }

    /// Run `hook` once, inside the next call to `method` and before it is recorded: what
    /// else happens while that call is on its way. Only `navigate`,
    /// `update_navbar_ui`, `present_layout` and `present_surface` take one.
    pub fn before(&self, method: &'static str, hook: impl FnOnce() + Send + 'static) {
        self.state().before.insert(method, Box::new(hook));
    }

    fn meanwhile(&self, method: &'static str) {
        let hook = self.state().before.remove(method);
        if let Some(hook) = hook {
            hook();
        }
    }

    /// An asset `read_asset` and `asset_dir_iter` will find.
    pub fn put_asset(&self, path: impl Into<String>, bytes: impl Into<Vec<u8>>) {
        self.state().assets.insert(path.into(), bytes.into());
    }

    /// The scheme `host_appearance_dark` reports.
    pub fn set_system_dark(&self, dark: bool) {
        self.state().dark = dark;
    }

    /// Record `call`; a scripted failure for its method is returned instead of
    /// letting the call succeed.
    fn record(&self, call: Call) -> Result<(), Error> {
        let mut state = self.state();
        let failure = state.failures.get(call.method()).cloned();
        state.calls.push(call);
        failure.map_or(Ok(()), Err)
    }

    fn other(&self, method: &'static str) -> Result<(), Error> {
        self.record(Call::Other { method })
    }

    /// Record `method`; not-supported unless `present`, as on a platform without it.
    fn gated(&self, method: &'static str, present: bool) -> Result<(), Error> {
        self.other(method)?;
        if present {
            Ok(())
        } else {
            Err(Error::not_supported(format!(
                "{method}: absent from the fake's capabilities"
            )))
        }
    }

    fn desktop_has(&self, pick: impl Fn(&DesktopCapabilities) -> bool) -> bool {
        self.caps.desktop.as_ref().is_some_and(pick)
    }

    /// For methods whose answer is a value no default can stand for.
    fn unanswered<T>(&self, method: &'static str) -> Result<T, Error> {
        self.other(method)?;
        Err(Error::not_supported(format!(
            "FakePlatform has no answer for {method}"
        )))
    }
}

/// With `fake` on, the OS value is dropped: the whole build runs on the fake.
impl From<crate::os::Platform> for FakePlatform {
    fn from(_: crate::os::Platform) -> Self {
        log::error!("lingxia-platform `fake` is on: the OS platform is replaced by FakePlatform");
        Self::default()
    }
}

impl HostCapabilities for FakePlatform {
    fn capabilities(&self) -> Capabilities {
        self.caps.clone()
    }
}

impl NativeDevice for FakePlatform {
    fn device_info(&self) -> DeviceInfo {
        DeviceInfo {
            brand: "fake".to_string(),
            model: "fake".to_string(),
            market_name: "Fake".to_string(),
            os_name: "Fake".to_string(),
            os_version: "1.0".to_string(),
        }
    }

    fn screen_info(&self) -> ScreenInfo {
        ScreenInfo {
            width: 390.0,
            height: 844.0,
            scale: 3.0,
        }
    }
}

impl NativeHardware for FakePlatform {
    fn get_memory_info(&self) -> Result<u64, Error> {
        self.other("get_memory_info")?;
        Ok(8 << 30)
    }

    fn get_cpu_count(&self) -> usize {
        4
    }

    fn get_storage_total_bytes(&self) -> Result<u64, Error> {
        self.other("get_storage_total_bytes")?;
        Ok(128 << 30)
    }
}

impl SecureStore for FakePlatform {
    fn secure_read(&self, key: &str) -> Result<Option<Vec<u8>>, Error> {
        self.other("secure_store_read")?;
        Ok(self.state().secure.get(key).cloned())
    }

    fn secure_write(&self, key: &str, value: &[u8]) -> Result<(), Error> {
        self.other("secure_store_write")?;
        self.state().secure.insert(key.to_string(), value.to_vec());
        Ok(())
    }

    fn secure_delete(&self, key: &str) -> Result<(), Error> {
        self.other("secure_store_delete")?;
        self.state().secure.remove(key);
        Ok(())
    }
}

impl NativeNetwork for FakePlatform {
    fn get_network_info(&self) -> impl Future<Output = Result<String, Error>> + Send {
        let result = self.other("get_network_info");
        async move {
            result?;
            Ok(r#"{"isConnected":true,"networkType":"wifi"}"#.to_string())
        }
    }

    fn add_network_change_listener(&self, _callback_id: u64) -> Result<(), Error> {
        self.other("add_network_change_listener")
    }

    // Removal needs no answer: the fake starts nothing.
    fn remove_network_change_listener(_callback_id: u64) -> Result<(), Error> {
        Ok(())
    }
}

impl NativeSurfaces for FakePlatform {
    fn present_layout(
        &self,
        window_id: &str,
        _plan: &lingxia_surface::LayoutPresentationPlan,
    ) -> Result<(), Error> {
        self.meanwhile("present_layout");
        self.record(Call::PresentLayout {
            window: window_id.to_string(),
        })
    }

    fn present_surface(&self, request: SurfaceRequest) -> Result<(), Error> {
        self.meanwhile("present_surface");
        let given = |value: f64| value.is_finite().then_some(value);
        self.record(Call::PresentSurface {
            app: request.app_id,
            id: request.id,
            size: SurfaceSize {
                width: given(request.width),
                height: given(request.height),
                width_ratio: given(request.width_ratio),
                height_ratio: given(request.height_ratio),
            },
            position: request.position,
            close_button: request.interaction.close_button,
        })
    }

    fn close_surface(&self, app_id: &str, id: &str, reason: &str) -> Result<(), Error> {
        self.record(Call::CloseSurface {
            app: app_id.to_string(),
            id: id.to_string(),
            reason: reason.to_string(),
        })
    }

    fn show_surface(&self, app_id: &str, id: &str) -> Result<(), Error> {
        self.record(Call::ShowSurface {
            app: app_id.to_string(),
            id: id.to_string(),
        })
    }

    fn hide_surface(&self, app_id: &str, id: &str) -> Result<(), Error> {
        self.record(Call::HideSurface {
            app: app_id.to_string(),
            id: id.to_string(),
        })
    }

    fn ensure_managed_surface_provider(
        &self,
        _request: ManagedSurfaceProviderRequest,
    ) -> ManagedSurfaceFuture {
        let result = self.other("ensure_managed_surface_provider");
        Box::pin(async move { result })
    }

    fn destroy_managed_surface_provider(
        &self,
        _request: ManagedSurfaceProviderDestroyRequest,
    ) -> ManagedSurfaceFuture {
        let result = self.other("destroy_managed_surface_provider");
        Box::pin(async move { result })
    }
}

impl crate::traits::update::StoreUpdate for FakePlatform {
    async fn open_store_listing(
        &self,
        _update: &crate::traits::update::StoreUpdateInfo,
    ) -> Result<(), Error> {
        self.other("open_store_listing")
    }

    async fn present_store_prompt(
        &self,
        _update: &crate::traits::update::StoreUpdateInfo,
    ) -> Result<crate::traits::update::StorePrompt, Error> {
        self.other("present_store_prompt")?;
        Ok(crate::traits::update::StorePrompt::Shown)
    }
}

impl NativeUpdate for FakePlatform {
    fn self_update_supported(&self) -> bool {
        false
    }

    fn installed_from_store(&self) -> bool {
        false
    }
}

impl NativeWifi for FakePlatform {
    fn start_wifi(&self, _callback_id: u64) -> Result<(), Error> {
        self.other("start_wifi")
    }

    fn connect_wifi(&self, _request: WifiConnectRequest) -> Result<(), Error> {
        self.other("connect_wifi")
    }

    fn get_wifi_list(&self, _callback_id: u64) -> Result<(), Error> {
        self.other("get_wifi_list")
    }

    fn get_connected_wifi(&self, _request: WifiGetConnectedRequest) -> Result<(), Error> {
        self.other("get_connected_wifi")
    }

    fn is_wifi_enabled(&self) -> Result<bool, Error> {
        self.other("is_wifi_enabled")?;
        Ok(true)
    }

    fn add_wifi_state_listener(&self, _callback_id: u64) -> Result<(), Error> {
        self.other("add_wifi_state_listener")
    }

    fn remove_wifi_state_listener(_callback_id: u64) -> Result<(), Error> {
        Ok(())
    }
}

impl NativeAudio for FakePlatform {
    fn audio_capabilities(&self) -> AudioDeviceCapabilities {
        AudioDeviceCapabilities {
            earpiece: false,
            proximity: false,
        }
    }

    fn audio_attach(&self, _event_callback_id: u64) -> Result<(), Error> {
        self.other("audio_attach")
    }

    fn audio_send(&self, _command_json: &str) -> Result<(), Error> {
        self.other("audio_send")
    }
}

#[async_trait]
impl NativeScreenshot for FakePlatform {
    async fn list_app_windows(&self) -> Result<Vec<WindowInfo>, Error> {
        self.other("list_app_windows")?;
        Ok(vec![WindowInfo {
            id: "main".to_string(),
            title: String::new(),
            focused: true,
            main: true,
            visible: true,
            width: 390,
            height: 844,
        }])
    }

    async fn resolve_app_window(&self, window_id: Option<&str>) -> Result<WindowInfo, Error> {
        crate::traits::screenshot::pick_app_window(self.list_app_windows().await?, window_id)
    }

    async fn take_app_screenshot(&self, _window_id: Option<&str>) -> Result<Vec<u8>, Error> {
        self.unanswered("take_app_screenshot")
    }
}

#[async_trait]
impl NativeMouse for FakePlatform {
    async fn perform_app_mouse(&self, _request: AppMouseRequest) -> Result<AppMouseResult, Error> {
        self.unanswered("perform_app_mouse")
    }
}

#[async_trait]
impl NativeKeyboard for FakePlatform {
    async fn perform_app_keyboard(
        &self,
        _request: AppKeyboardRequest,
    ) -> Result<AppKeyboardResult, Error> {
        self.unanswered("perform_app_keyboard")
    }
}

#[async_trait]
impl NativeGesture for FakePlatform {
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
        self.unanswered("perform_app_gesture")
    }

    async fn gesture_viewport(&self, _target: GestureTarget) -> Result<[f64; 4], Error> {
        self.other("gesture_viewport")?;
        Ok([0.0, 0.0, 390.0, 844.0])
    }

    async fn gesture_window_frame(&self, _target: GestureTarget) -> Result<WindowFrame, Error> {
        self.other("gesture_window_frame")?;
        Ok(WindowFrame {
            window_id: "main".to_string(),
            origin: [0.0, 0.0],
            scale: [1.0, 1.0],
        })
    }

    async fn input_receiver(
        &self,
        _target: GestureTarget,
        _at: [f64; 2],
    ) -> Result<InputReceiver, Error> {
        self.other("input_receiver")?;
        self.state()
            .input_receiver
            .clone()
            .ok_or_else(|| Error::not_supported("FakePlatform has no answer for input_receiver"))
    }

    async fn orient_window(&self, landscape: bool) -> Result<[f64; 2], Error> {
        self.other("orient_window")?;
        Ok(if landscape {
            [844.0, 390.0]
        } else {
            [390.0, 844.0]
        })
    }

    async fn chrome_elements(&self, _scope: Option<String>) -> Result<Vec<ChromeElement>, Error> {
        self.other("chrome_elements")?;
        Ok(Vec::new())
    }

    async fn pull_refresh_indicator(
        &self,
        _app_id: &str,
        _webtag: &str,
    ) -> Result<Option<PullRefreshIndicator>, Error> {
        self.other("pull_refresh_indicator")?;
        Ok(None)
    }

    async fn perform_edge_back(
        &self,
        _window_id: Option<String>,
        _edge: FlingDirection,
    ) -> Result<AppGestureResult, Error> {
        self.unanswered("perform_edge_back")
    }
}

impl Files for FakePlatform {
    fn preview_file(&self, _request: OpenFile) -> impl Future<Output = Result<(), Error>> + Send {
        let result = self.other("preview_file");
        async move { result }
    }

    fn open_in_other_app(
        &self,
        _request: OpenFile,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let result = self.other("open_in_other_app");
        async move { result }
    }

    fn reveal_in_file_manager(
        &self,
        _path: &std::path::Path,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let result = self.other("reveal_in_file_manager");
        async move { result }
    }

    fn pick_files(
        &self,
        _request: PickFiles,
    ) -> impl Future<Output = Result<PickedFiles, Error>> + Send {
        let result = self.other("pick_files");
        async move { result.map(|()| PickedFiles::Dismissed) }
    }

    fn pick_directory(
        &self,
        _request: PickDirectory,
    ) -> impl Future<Output = Result<crate::traits::UserChoice<PickedPath>, Error>> + Send {
        let result = self.gated("pick_directory", self.caps.pickers.directory);
        async move { result.map(|()| crate::traits::UserChoice::Dismissed) }
    }

    fn read_file_reference(
        &self,
        reference: &str,
        dest: &std::path::Path,
        max_bytes: Option<u64>,
    ) -> impl Future<Output = Result<u64, Error>> + Send {
        let result = self.other("read_file_reference").and_then(|()| {
            let bytes = self
                .state()
                .file_references
                .get(reference)
                .cloned()
                .ok_or_else(|| {
                    Error::not_found(format!("platform file reference not found: {reference}"))
                })?;
            if let Some(limit) = max_bytes
                && bytes.len() as u64 > limit
            {
                return Err(Error::new(
                    lingxia_error::code::QUOTA,
                    format!("file exceeds the {limit} byte limit"),
                ));
            }
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|err| Error::io(format!("create scratch dir failed: {err}")))?;
            }
            std::fs::write(dest, &bytes)
                .map_err(|err| Error::io(format!("write scratch file failed: {err}")))?;
            Ok(bytes.len() as u64)
        });
        async move { result }
    }
}

impl FileHandles for FakePlatform {
    fn open_file_handle(
        &self,
        _req: OpenFileHandle,
    ) -> impl Future<Output = Result<crate::traits::UserChoice<OpenedFileHandle>, Error>> + Send
    {
        let result = self.other("open_file_handle").and_then(|()| {
            let mut state = self.state();
            let Some(grant) = state.next_open_handle.take() else {
                return Ok(crate::traits::UserChoice::Dismissed);
            };
            let entry = state
                .file_handles
                .get(&grant)
                .ok_or_else(|| Error::not_found(format!("fake file handle not found: {grant}")))?;
            Ok(crate::traits::UserChoice::Chosen(OpenedFileHandle {
                grant: FileHandleGrant(grant),
                name: entry.name.clone(),
                mime_type: entry.mime_type.clone(),
                identity: entry.identity.clone(),
            }))
        });
        async move { result }
    }

    fn save_file_handle(
        &self,
        req: SaveFileHandle,
    ) -> impl Future<
        Output = Result<crate::traits::UserChoice<(OpenedFileHandle, FileHandleStamp)>, Error>,
    > + Send {
        let result = self.other("save_file_handle").and_then(|()| {
            let mut state = self.state();
            let Some(grant) = state.next_save_handle.take() else {
                return Ok(crate::traits::UserChoice::Dismissed);
            };
            let bytes = match req.payload {
                SavePayload::Bytes(b) => b,
                SavePayload::StreamFrom(path) => std::fs::read(&path)
                    .map_err(|err| Error::io(format!("read save source failed: {err}")))?,
            };
            // Saving over a file keeps its identity.
            let identity = state
                .file_handles
                .get(&grant)
                .and_then(|e| e.identity.clone());
            let entry = FakeFileHandleEntry {
                identity,
                ..FakeFileHandleEntry::new(req.suggested_name, bytes)
            };
            let stamp = entry.to_stamp();
            let opened = OpenedFileHandle {
                grant: FileHandleGrant(grant.clone()),
                name: entry.name.clone(),
                mime_type: entry.mime_type.clone(),
                identity: entry.identity.clone(),
            };
            state.file_handles.insert(grant, entry);
            Ok(crate::traits::UserChoice::Chosen((opened, stamp)))
        });
        async move { result }
    }

    fn stat_file_handle(
        &self,
        grant: &FileHandleGrant,
    ) -> impl Future<Output = Result<FileHandleStamp, Error>> + Send {
        let result = self.other("stat_file_handle").and_then(|()| {
            let state = self.state();
            let entry = state
                .file_handles
                .get(&grant.0)
                .ok_or_else(|| Error::not_found(format!("file not found: {}", grant.0)))?;
            if entry.revoked {
                return Err(Error::permission_denied("access revoked").with_reason("accessRevoked"));
            }
            Ok(entry.to_stamp())
        });
        async move { result }
    }

    fn read_file_handle(
        &self,
        grant: &FileHandleGrant,
        max_bytes: u64,
    ) -> impl Future<Output = Result<(Vec<u8>, FileHandleStamp), Error>> + Send {
        let result = self.other("read_file_handle").and_then(|()| {
            let mut state = self.state();
            state.file_handle_reads += 1;
            let entry = state
                .file_handles
                .get(&grant.0)
                .ok_or_else(|| Error::not_found(format!("file not found: {}", grant.0)))?;
            if entry.revoked {
                return Err(Error::permission_denied("access revoked").with_reason("accessRevoked"));
            }
            if entry.bytes.len() as u64 > max_bytes {
                return Err(Error::new(
                    lingxia_error::code::QUOTA,
                    format!("file exceeds {max_bytes} byte limit"),
                )
                .with_reason("fileTooLarge"));
            }
            Ok((entry.bytes.clone(), entry.to_stamp()))
        });
        async move { result }
    }

    fn replace_file_handle(
        &self,
        grant: &FileHandleGrant,
        data: Vec<u8>,
    ) -> impl Future<Output = Result<FileHandleStamp, Error>> + Send {
        let result = self.other("replace_file_handle").and_then(|()| {
            let mut state = self.state();
            let entry = state
                .file_handles
                .get_mut(&grant.0)
                .ok_or_else(|| Error::not_found(format!("file not found: {}", grant.0)))?;
            if entry.revoked {
                return Err(Error::permission_denied("access revoked").with_reason("accessRevoked"));
            }
            if !entry.writable {
                return Err(
                    Error::permission_denied("file is read-only").with_reason("fileReadOnly")
                );
            }
            entry.bytes = data;
            if entry.write_mtime.is_some() {
                entry.modified_ns = entry.write_mtime;
            } else if let Some(ns) = entry.modified_ns.as_mut() {
                *ns += 1_000_000;
            }
            Ok(entry.to_stamp())
        });
        async move { result }
    }

    fn retain_file_handle(
        &self,
        grant: &FileHandleGrant,
    ) -> impl Future<Output = Result<FileHandleGrant, Error>> + Send {
        let result = self.other("retain_file_handle").map(|()| {
            let mut state = self.state();
            if !state.retained_file_handles.contains(&grant.0) {
                state.retained_file_handles.push(grant.0.clone());
            }
            grant.clone()
        });
        async move { result }
    }

    #[cfg(feature = "dev")]
    fn delete_file_handle_document(
        &self,
        grant: &FileHandleGrant,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let result = self.other("delete_file_handle_document").and_then(|()| {
            self.state()
                .file_handles
                .remove(&grant.0)
                .map(drop)
                .ok_or_else(|| Error::not_found("file not found"))
        });
        async move { result }
    }

    fn release_file_handle(
        &self,
        grant: &FileHandleGrant,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let result = self.other("release_file_handle").map(|()| {
            self.state().retained_file_handles.retain(|g| g != &grant.0);
        });
        async move { result }
    }

    fn retained_file_handles(
        &self,
    ) -> impl Future<Output = Result<Vec<FileHandleGrant>, Error>> + Send {
        let result = self.other("retained_file_handles").map(|()| {
            self.state()
                .retained_file_handles
                .iter()
                .cloned()
                .map(FileHandleGrant)
                .collect()
        });
        async move { result }
    }
}

impl Location for FakePlatform {
    fn location_services_enabled(&self) -> Result<bool, Error> {
        self.other("location_services_enabled")?;
        Ok(true)
    }

    fn current_location(
        &self,
        _config: LocationRequest,
    ) -> impl Future<Output = Result<Position, Error>> + Send {
        let result = self.other("current_location");
        async move {
            result?;
            Position::from_native(r#"{"latitude":12.5,"longitude":-45.25}"#)
        }
    }
}

impl MediaPicker for FakePlatform {
    fn start_native_preview(&self, _request: PreviewMediaRequest) -> Result<(), Error> {
        self.other("preview_media")
    }

    fn close_native_preview(&self, _callback_id: u64) -> Result<(), Error> {
        self.other("cancel_preview")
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
        let native = {
            let result = self.unanswered("pick_media");
            async move { result }
        };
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
        let native = {
            let result = self.unanswered("scan_code");
            async move { result }
        };
        async move { crate::traits::media_interaction::scanned_code(native.await) }
    }

    fn save_image_to_photos_album(
        &self,
        _request: SaveMediaRequest,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let result = self.other("save_image_to_photos_album");
        async move { result }
    }

    fn save_video_to_photos_album(
        &self,
        _request: SaveMediaRequest,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let result = self.other("save_video_to_photos_album");
        async move { result }
    }
}

impl MediaTools for FakePlatform {
    async fn copy_library_item(
        &self,
        _uri: &str,
        _dest_path: &Path,
        _kind: MediaKind,
    ) -> Result<(), Error> {
        self.unanswered("copy_library_item")
    }

    async fn image_info(&self, _uri: &str) -> Result<ImageInfo, Error> {
        self.unanswered("image_info")
    }

    async fn compress_image(&self, _request: &CompressImageRequest) -> Result<PathBuf, Error> {
        self.unanswered("compress_image")
    }

    fn start_native_compress_video(&self, _request: &CompressVideoRequest) -> Result<(), Error> {
        self.unanswered("compress_video")
    }

    fn cancel_native_compress_video(&self, _callback_id: u64) -> Result<(), Error> {
        self.other("cancel_compress_video")
    }

    async fn video_info(&self, _uri: &str) -> Result<VideoInfo, Error> {
        self.unanswered("video_info")
    }

    async fn video_thumbnail(
        &self,
        _request: &ExtractVideoThumbnailRequest,
    ) -> Result<VideoThumbnail, Error> {
        self.unanswered("video_thumbnail")
    }
}

impl Clipboard for FakePlatform {
    fn write_clipboard(
        &self,
        _item: ClipboardWrite,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let result = self.other("clipboard_write");
        async move { result }
    }

    fn read_clipboard(
        &self,
        _request: ClipboardRead,
    ) -> impl Future<Output = Result<crate::traits::UserChoice<ClipboardContents>, Error>> + Send
    {
        let result = self.other("clipboard_read");
        async move { result.map(|()| crate::traits::UserChoice::Chosen(ClipboardContents::default())) }
    }

    fn clear_clipboard(&self) -> impl Future<Output = Result<(), Error>> + Send {
        let result = self.other("clipboard_clear");
        async move { result }
    }

    fn clipboard_kinds(
        &self,
    ) -> impl Future<Output = Result<crate::traits::UserChoice<Vec<ClipboardKind>>, Error>> + Send
    {
        let result = self.other("clipboard_types");
        async move { result.map(|()| crate::traits::UserChoice::Chosen(Vec::new())) }
    }
}

impl Share for FakePlatform {
    fn share(
        &self,
        _request: ShareRequest,
    ) -> impl Future<Output = Result<ShareOutcome, Error>> + Send {
        let result = self.other("share");
        async move { result.map(|()| ShareOutcome::Unknown) }
    }
}

impl Appearance for FakePlatform {
    fn host_appearance_dark(&self) -> bool {
        self.state().dark
    }

    fn apply_lxapp_appearance(&self, appid: &str, dark: bool) -> Result<(), Error> {
        self.record(Call::ApplyAppearance {
            app: appid.to_string(),
            dark,
        })
    }

    fn clear_lxapp_appearance(&self, appid: &str) {
        let _ = self.record(Call::ClearAppearance {
            app: appid.to_string(),
        });
    }

    fn set_host_color_mode(&self, dark: Option<bool>) {
        let _ = self.record(Call::SetHostColorMode { dark });
    }
}

impl NativeLaunchFace for FakePlatform {
    fn lift_launch_face(&self, handoff: LaunchHandoff) {
        let _ = self.record(Call::LiftLaunchFace(handoff));
    }
}

impl NativeChrome for FakePlatform {
    fn update_navbar_ui(&self, appid: String) -> Result<(), Error> {
        self.meanwhile("update_navbar_ui");
        self.record(Call::UpdateNavbar { app: appid })
    }

    fn update_tabbar_ui(&self, appid: String) -> Result<(), Error> {
        self.record(Call::UpdateTabbar { app: appid })
    }

    fn update_tabbar_ui_async(
        &self,
        appid: String,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let result = self.update_tabbar_ui(appid);
        async move { result }
    }

    fn update_orientation_ui(&self, appid: String) -> Result<(), Error> {
        self.record(Call::UpdateOrientation { app: appid })
    }

    fn measure_page_chrome_capsule(
        &self,
        _appid: String,
    ) -> impl Future<Output = Result<Option<String>, Error>> + Send {
        let result = self.other("measure_page_chrome_capsule");
        async move { result.map(|()| None) }
    }

    fn measure_page_chrome_tabbar_inset(
        &self,
        _appid: String,
    ) -> impl Future<Output = Result<Option<f64>, Error>> + Send {
        let result = self.other("measure_page_chrome_tabbar_inset");
        async move { result.map(|()| None) }
    }

    fn apply_page_chrome_revision(
        &self,
        appid: String,
        revision: u64,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let result = self.record(Call::ApplyPageChrome {
            app: appid,
            revision,
        });
        async move { result }
    }
}

impl NativePullRefresh for FakePlatform {
    fn start_pull_down_refresh(&self, _app_id: &str, _webtag: &str) -> Result<(), Error> {
        self.other("start_pull_down_refresh")
    }

    fn stop_pull_down_refresh(&self, _app_id: &str, _webtag: &str) -> Result<(), Error> {
        self.other("stop_pull_down_refresh")
    }
}

impl NativeStreamDecoders for FakePlatform {
    fn create_stream_decoder(
        &self,
        _component_id: &str,
    ) -> Result<Box<dyn VideoStreamDecoderHandle>, Error> {
        self.unanswered("create_stream_decoder")
    }
}

impl NativeHost for FakePlatform {
    fn read_asset<'a>(&'a self, path: &str) -> Result<Box<dyn Read + 'a>, Error> {
        match self.state().assets.get(path) {
            Some(bytes) => Ok(Box::new(Cursor::new(bytes.clone()))),
            None => Err(Error::not_found(path.to_string())),
        }
    }

    fn asset_dir_iter<'a>(
        &'a self,
        asset_dir: &str,
    ) -> Box<dyn Iterator<Item = Result<AssetFileEntry<'a>, Error>> + 'a> {
        let prefix = format!("{}/", asset_dir.trim_end_matches('/'));
        let mut entries: Vec<(String, Vec<u8>)> = self
            .state()
            .assets
            .iter()
            .filter_map(|(path, bytes)| {
                path.strip_prefix(&prefix)
                    .map(|rest| (rest.to_string(), bytes.clone()))
            })
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        Box::new(entries.into_iter().map(|(path, bytes)| {
            Ok(AssetFileEntry {
                path,
                reader: Box::new(Cursor::new(bytes)) as Box<dyn Read>,
            })
        }))
    }

    fn app_data_dir(&self) -> PathBuf {
        self.data_dir.clone()
    }

    fn app_cache_dir(&self) -> PathBuf {
        self.cache_dir.clone()
    }

    fn get_app_identifier(&self) -> Result<String, Error> {
        Ok("app.lingxia.fake".to_string())
    }

    fn get_system_locale(&self) -> &str {
        &self.locale
    }

    fn preferred_languages(&self) -> Vec<String> {
        vec![self.locale.clone()]
    }

    fn show_lxapp(&self, request: ShowLxApp) -> Result<(), Error> {
        self.record(Call::ShowApp {
            app: request.appid,
            page: request.webtag,
            mode: request.open_mode,
        })
    }

    fn hide_lxapp(&self, appid: String, session_id: u64) -> Result<(), Error> {
        self.record(Call::HideApp {
            app: appid,
            session: session_id,
        })
    }

    fn exit(&self) -> Result<(), Error> {
        self.other("exit")
    }

    fn navigate(
        &self,
        appid: String,
        webtag: String,
        animation_type: AnimationType,
    ) -> Result<(), Error> {
        self.meanwhile("navigate");
        self.record(Call::Navigate {
            app: appid,
            page: webtag,
            animation: animation_type,
        })
    }

    fn request_lxapp_main_activation(&self, appid: &str, newly_shown: bool) {
        let _ = self.record(Call::ActivateMain {
            app: appid.to_string(),
            newly_shown,
        });
    }

    fn lxapp_region_moves(&self) -> LxAppRegionMoves {
        LxAppRegionMoves::FromPlan
    }

    // Not called: region moves are `FromPlan`.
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
        self.gated("set_app_badge", self.caps.badge.app_icon)?;
        Ok(true)
    }

    async fn show_notification(
        &self,
        request: &LocalNotificationShow,
    ) -> Result<LocalNotificationStatus, Error> {
        self.other("show_notification")?;
        Ok(if request.deliver_at_ms.is_some() {
            LocalNotificationStatus::Scheduled
        } else {
            LocalNotificationStatus::Posted
        })
    }

    async fn cancel_notification(&self, _id: &str) -> Result<(), Error> {
        self.other("cancel_notification")
    }

    async fn cancel_all_notifications(&self) -> Result<(), Error> {
        self.other("cancel_all_notifications")
    }
}

impl crate::traits::host::Host for FakePlatform {
    type Desktop = FakePlatform;
    type Handheld = FakePlatform;
    type Installer = FakePlatform;

    fn desktop(&self) -> Option<&Self::Desktop> {
        self.capabilities().desktop.is_some().then_some(self)
    }

    fn handheld(&self) -> Option<&Self::Handheld> {
        self.capabilities().desktop.is_none().then_some(self)
    }

    fn installer(&self) -> Option<&Self::Installer> {
        crate::traits::update::NativeUpdate::self_update_supported(self).then_some(self)
    }
}

impl crate::traits::links::Links for FakePlatform {
    async fn open_url(&self, req: OpenUrlRequest) -> Result<crate::traits::links::Opened, Error> {
        let external = req.target == crate::traits::links::OpenUrlTarget::External;
        self.record(Call::OpenUrl {
            url: req.url,
            target: req.target,
        })?;
        Ok(if external {
            crate::traits::links::Opened::External
        } else {
            crate::traits::links::Opened::InApp { tab: None }
        })
    }

    async fn close_tab(&self, _tab_id: &str) -> Result<(), Error> {
        self.other("close_browser_tab")
    }

    async fn activate_tab(&self, _tab_id: &str) -> Result<(), Error> {
        self.other("activate_browser_tab")
    }
}

use crate::traits::permissions::{PermissionKind, PermissionState, Permissions};

impl Permissions for FakePlatform {
    async fn notification_permission(&self) -> Result<PermissionState, Error> {
        self.other("notification_permission")?;
        Ok(PermissionState::Granted)
    }

    async fn request_notification_permission(&self) -> Result<PermissionState, Error> {
        self.other("request_notification_permission")?;
        Ok(PermissionState::Granted)
    }

    async fn permission(&self, _kind: PermissionKind) -> Result<PermissionState, Error> {
        self.other("permission")?;
        Ok(PermissionState::Granted)
    }

    async fn request_permission(&self, _kind: PermissionKind) -> Result<PermissionState, Error> {
        self.other("request_permission")?;
        Ok(PermissionState::Granted)
    }
}

impl crate::traits::host::DesktopChrome for FakePlatform {
    fn set_tray(&self, patch: &crate::traits::host::TrayPatch) -> Result<(), Error> {
        if let Some(icon) = &patch.icon {
            self.set_tray_icon(icon)?;
        }
        if let Some(title) = &patch.title {
            self.set_tray_title(title)?;
        }
        if let Some(visible) = patch.visible {
            self.set_tray_visible(visible)?;
        }
        Ok(())
    }

    fn set_tray_badge(&self, _text: &str) -> Result<bool, Error> {
        self.gated("set_tray_badge", self.caps.badge.tray)?;
        Ok(true)
    }

    fn set_tray_menu(
        &self,
        _items: &[crate::traits::app_runtime::TrayMenuItem],
    ) -> Result<(), Error> {
        self.gated("set_tray_menu", self.desktop_has(|d| d.tray))
    }

    fn set_tray_click_intercept(&self, _intercept: bool) -> Result<(), Error> {
        self.gated("set_tray_click_intercept", self.desktop_has(|d| d.tray))
    }

    fn set_shell_sidebar_actions(
        &self,
        _items: &[lingxia_shell::ResolvedShellSidebarAction],
    ) -> Result<(), Error> {
        self.other("set_shell_sidebar_actions")
    }

    fn set_shell_pins(&self, _items: &[lingxia_shell::ShellPin]) -> Result<(), Error> {
        self.other("set_shell_pins")
    }

    fn set_control_session_indicator(&self, _active: bool) -> Result<(), Error> {
        self.other("set_control_session_indicator")
    }

    fn autostart_is_enabled(&self) -> Result<bool, Error> {
        self.gated("autostart_is_enabled", self.desktop_has(|d| d.autostart))?;
        Ok(false)
    }

    fn autostart_set_enabled(&self, _enabled: bool) -> Result<(), Error> {
        self.gated("autostart_set_enabled", self.desktop_has(|d| d.autostart))
    }

    async fn show_banner(
        &self,
        _request: &DesktopBannerShow,
        _source: Option<&DesktopBannerSource>,
    ) -> Result<DesktopBannerPending, Error> {
        self.unanswered("show_banner")
    }

    fn dismiss_banner(&self, _id: &str) -> Result<(), Error> {
        self.gated("dismiss_banner", self.desktop_has(|d| d.banner))
    }
}

impl crate::traits::host::HandheldDevice for FakePlatform {
    fn haptics(&self, _kind: crate::HapticKind) -> Result<(), Error> {
        self.other("haptics")
    }

    fn make_phone_call(&self, _phone_number: &str) -> Result<(), Error> {
        self.other("make_phone_call")
    }
}

impl crate::traits::host::SelfInstall for FakePlatform {
    fn install_update(&self, _package_path: &Path, _info_json: &str) -> Result<(), Error> {
        self.other("install_update")
    }
}

#[async_trait]
impl crate::traits::screenshot::NativeWindowRaise for FakePlatform {
    async fn bring_app_window_to_front(
        &self,
        window_id: Option<&str>,
        _focus: bool,
    ) -> Result<WindowInfo, Error> {
        self.other("bring_app_window_to_front")?;
        self.resolve_app_window(window_id).await
    }

    async fn raise_app_window_if_hidden(&self) -> Result<Option<&'static str>, Error> {
        self.other("raise_app_window_if_hidden")?;
        Ok(None)
    }
}

impl FakePlatform {
    fn set_tray_icon(&self, _icon: &str) -> Result<(), Error> {
        self.gated("set_tray_icon", self.desktop_has(|d| d.tray))
    }

    fn set_tray_title(&self, _text: &str) -> Result<(), Error> {
        self.gated("set_tray_title", self.desktop_has(|d| d.tray))
    }

    fn set_tray_visible(&self, _visible: bool) -> Result<(), Error> {
        self.gated("set_tray_visible", self.desktop_has(|d| d.tray))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traits::host::DesktopChrome;

    #[test]
    fn records_in_order_and_fails_on_script() {
        let fake = FakePlatform::default();
        let clone = fake.clone();
        clone.update_navbar_ui("a".into()).unwrap();
        fake.fail("navigate", Error::internal("boom"));
        assert!(
            fake.navigate("a".into(), "a/p".into(), AnimationType::None)
                .is_err()
        );
        assert_eq!(
            fake.take_calls(),
            [
                Call::UpdateNavbar { app: "a".into() },
                Call::Navigate {
                    app: "a".into(),
                    page: "a/p".into(),
                    animation: AnimationType::None,
                },
            ]
        );
        assert!(fake.calls().is_empty());
    }

    /// Every capability that says "no" makes its call not-supported, and every "yes" lets it through.
    #[test]
    fn calls_follow_capabilities() {
        fn absent<T>(result: Result<T, Error>) -> bool {
            result.is_err_and(|e| e.is(lingxia_error::code::NOT_SUPPORTED))
        }
        for fake in [FakePlatform::phone(), FakePlatform::desktop()] {
            let caps = fake.capabilities();
            let desktop = caps.desktop.unwrap_or_default();
            assert_eq!(absent(fake.set_tray_icon("i")), !desktop.tray);
            assert_eq!(absent(fake.set_tray_menu(&[])), !desktop.tray);
            assert_eq!(absent(fake.autostart_is_enabled()), !desktop.autostart);
            assert_eq!(absent(fake.dismiss_banner("b")), !desktop.banner);
            assert_eq!(absent(fake.set_app_badge("1")), !caps.badge.app_icon);
            assert_eq!(absent(fake.set_tray_badge("1")), !caps.badge.tray);
            let request = PickDirectory {
                title: None,
                start_in: None,
                owner: None,
            };
            let picked = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap()
                .block_on(fake.pick_directory(request));
            assert_eq!(absent(picked), !caps.pickers.directory);
        }
    }

    #[test]
    fn assets_come_from_the_in_memory_map() {
        let fake = FakePlatform::default();
        fake.put_asset("lxapps/a/lxapp.json", b"{}".to_vec());
        let mut text = String::new();
        fake.read_asset("lxapps/a/lxapp.json")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, "{}");
        let listed: Vec<String> = fake
            .asset_dir_iter("lxapps")
            .map(|entry| entry.unwrap().path)
            .collect();
        assert_eq!(listed, ["a/lxapp.json"]);
        assert!(fake.read_asset("missing").is_err());
    }

    /// Unscripted, the fake cannot tell who takes a press; scripted, it answers that everywhere,
    /// in the shape a host's answer reaches the test driver.
    #[test]
    fn input_receiver_answers_what_it_is_given() {
        use crate::traits::gesture::Receiver;
        let fake = FakePlatform::phone();
        let ask = || {
            tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap()
                .block_on(NativeGesture::input_receiver(
                    &fake,
                    GestureTarget::Window { window_id: None },
                    [10.0, 20.0],
                ))
        };
        assert!(ask().is_err_and(|e| e.is(lingxia_error::code::NOT_SUPPORTED)));
        let answer = InputReceiver {
            window_point: [10.0, 20.0],
            receiver: Receiver::Feedback {
                app_id: Some("app".into()),
                label: "toast".into(),
            },
            local_point: Some([10.0, 20.0]),
        };
        fake.answer_input_receiver(answer.clone());
        assert_eq!(ask().unwrap(), answer);
        assert_eq!(
            serde_json::to_value(&answer).unwrap(),
            serde_json::json!({
                "window_point": [10.0, 20.0],
                "receiver": {"kind": "feedback", "app_id": "app", "label": "toast"},
                "local_point": [10.0, 20.0],
            })
        );
    }
}
