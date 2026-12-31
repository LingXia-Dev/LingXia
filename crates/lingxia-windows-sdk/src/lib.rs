//! Windows host SDK for LingXia.
//!
//! Two usage modes, selected by Cargo features:
//!
//! - **quick-start** (`standard` / `browser-shell`, the default): batteries
//!   included. [`quick_start`] boots the runtime via [`init_runtime`] and pumps
//!   the Win32 message loop until the app exits — a pure Rust Windows executable
//!   needs nothing else.
//! - **advanced** (`components`): the SDK provides only the embeddable view
//!   components + native capabilities. The host brings its own window and
//!   message loop, registers its own `WindowsHostBackend`, and drives the
//!   components itself. This tier does not pull the [`lingxia`] runtime facade.
//!
//! [`init_runtime`] and [`run_message_loop`] must be called on the same thread
//! for the default host: the message loop installs an exit handler that posts
//! `WM_QUIT` to the thread it runs on, and SDK-created webview windows are
//! serviced by that thread's message queue. [`quick_start`] performs both steps
//! in order on the calling thread.

#[cfg(all(target_os = "windows", feature = "runtime"))]
use std::path::Path;
#[cfg(feature = "runtime")]
use std::path::PathBuf;
#[cfg(all(target_os = "windows", feature = "host-api"))]
use std::sync::OnceLock;

#[cfg(all(target_os = "windows", feature = "host-api"))]
static HOST_MESSAGE_LOOP_THREAD: OnceLock<u32> = OnceLock::new();

/// The app is ending; its windows can stay until the process is gone.
#[cfg(all(target_os = "windows", feature = "host-api"))]
static ENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(all(target_os = "windows", feature = "host-api"))]
fn request_host_message_loop_exit() {
    use windows::Win32::UI::WindowsAndMessaging::{PostQuitMessage, PostThreadMessageW, WM_QUIT};

    ENDING.store(true, std::sync::atomic::Ordering::Release);
    if let Some(thread_id) = HOST_MESSAGE_LOOP_THREAD.get().copied() {
        unsafe {
            let _ = PostThreadMessageW(thread_id, WM_QUIT, Default::default(), Default::default());
        }
    } else {
        unsafe {
            PostQuitMessage(0);
        }
    }
}

/// Call before a native menu opens in any window of the host: its loop takes the keys.
#[cfg(all(target_os = "windows", feature = "host-api"))]
pub(crate) fn menu_opening() {
    #[cfg(feature = "runtime")]
    lingxia::windows::end_gpu_held_keys();
}

#[cfg(all(target_os = "windows", feature = "runtime"))]
mod app_icon;
#[cfg(all(target_os = "windows", feature = "components"))]
mod app_menu;
#[cfg(any(all(target_os = "windows", feature = "browser-shell"), test))]
mod browser_local_navigation;
#[cfg(all(target_os = "windows", feature = "components"))]
mod design_icons;
#[cfg(all(target_os = "windows", feature = "runtime"))]
mod dev_service_mark;
#[cfg(all(target_os = "windows", feature = "device-frame"))]
mod device_frame;
#[cfg(target_os = "windows")]
pub(crate) mod dpi;
#[cfg(all(target_os = "windows", feature = "shell-chrome"))]
mod drag_ghost;
#[cfg(all(target_os = "windows", feature = "components"))]
mod host_shell;
#[cfg(all(
    target_os = "windows",
    any(
        feature = "components",
        feature = "device-frame",
        feature = "shell-chrome"
    )
))]
mod layered_text;
#[cfg(all(target_os = "windows", feature = "components"))]
mod native_components;
#[cfg(all(
    target_os = "windows",
    any(feature = "components", feature = "shell-chrome")
))]
mod opaque_child;
#[cfg(all(target_os = "windows", feature = "components"))]
mod pull_to_refresh;
#[cfg(all(target_os = "windows", feature = "host-api"))]
mod refresh_bar;
#[cfg(all(target_os = "windows", feature = "runtime"))]
mod second_start;
#[cfg(all(target_os = "windows", feature = "shell-chrome"))]
mod shell;
#[cfg(feature = "shell-chrome")]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
mod static_settings;
#[cfg(all(target_os = "windows", feature = "runtime"))]
mod svg_icon;
#[cfg(all(target_os = "windows", feature = "components"))]
mod system_appearance;
#[cfg(all(target_os = "windows", feature = "terminal-runtime"))]
mod terminal_fonts;
#[cfg(all(target_os = "windows", feature = "runtime"))]
mod tray_badge;
#[cfg(all(target_os = "windows", feature = "runtime"))]
mod tray_icon;
#[cfg(all(target_os = "windows", feature = "host-api"))]
pub mod window_host;

#[cfg(all(target_os = "windows", feature = "components"))]
pub use app_menu::{
    WindowsAppMenu, WindowsAppMenuCommandHandler, WindowsAppMenuEntry, WindowsAppMenuItem,
    set_windows_app_menu, set_windows_app_menu_command_handler,
};
#[cfg(all(target_os = "windows", feature = "components"))]
pub use design_icons::{
    WindowsDesignIcon, draw_windows_design_icon, draw_windows_design_icon_with_color,
    set_windows_design_icon_dir,
};
#[cfg(all(
    target_os = "windows",
    feature = "device-frame",
    feature = "shell-chrome"
))]
pub use device_frame::set_app_window_device_frame_and_tabbar_position;
#[cfg(all(target_os = "windows", feature = "device-frame"))]
pub use device_frame::{
    WindowsBrowserEmulationProfile, WindowsDeviceFrame, WindowsDeviceFrameBadge,
    WindowsDeviceFrameCutout, WindowsDeviceFrameHinge, WindowsDeviceFrameInfoSheet,
    WindowsDeviceFrameSelectorEntry, WindowsDeviceFrameSheetAction, WindowsDeviceFrameSheetIcon,
    WindowsDeviceFrameStatusBar, WindowsDeviceFrameTabBar, WindowsDeviceFrameToolbar,
    WindowsPreferredColorScheme, app_window_has_capsule, app_window_has_device_frame,
    open_current_page_devtools, set_app_window_device_frame, set_initial_app_window_device_frame,
    set_windows_browser_emulation_profile, set_windows_preferred_color_scheme,
    set_windows_simulated_host_appearance, show_device_frame_info_sheet,
};
#[cfg(feature = "runtime")]
pub use lingxia::RuntimeInfo;
/// A native extension's Windows platform side: register each module on the UI thread before
/// [`start_default_host`] or [`init_runtime`].
#[cfg(all(target_os = "windows", feature = "runtime"))]
pub use lingxia_platform::{
    NativeExtensionModule, NativeExtensionReply, register_native_extension,
};
#[cfg(all(target_os = "windows", feature = "shell-chrome"))]
pub use shell::{
    WindowsShellTabBarPosition, set_windows_default_shell_tabbar_position,
    set_windows_shell_tabbar_position, windows_shell_background_color, windows_system_dark_mode,
};
/// Host process description used to initialize the LingXia runtime.
///
/// Construct it with [`WindowsApp::from_env`] before passing it to
/// [`init_runtime`]. App identity comes from generated assets, not from host
/// entry code.
#[derive(Debug, Clone)]
#[cfg(feature = "runtime")]
pub struct WindowsApp {
    pub(crate) window_size: Option<(i32, i32)>,
    pub(crate) asset_dir: Option<PathBuf>,
    pub(crate) content: WindowsContent,
    pub(crate) headless: bool,
}

/// Primary content mounted by the SDK-managed Windows host.
#[derive(Debug, Clone, Default)]
#[cfg(feature = "runtime")]
pub enum WindowsContent {
    /// Open the lxapp declared by the generated host configuration.
    #[default]
    LxApp,
    /// Mount the managed browser at the URL.
    Browser(String),
}

#[cfg(feature = "runtime")]
impl WindowsApp {
    /// Creates an app description for the current process.
    ///
    /// App identity and state directories are resolved by the platform layer
    /// from `assets/app.json` beside the executable, which is derived from
    /// `lingxia.toml`.
    pub fn from_env() -> Self {
        Self {
            window_size: None,
            asset_dir: None,
            content: WindowsContent::LxApp,
            headless: false,
        }
    }

    /// Sets the initial outer size, in pixels, of the app's webview windows,
    /// in particular the main window opened for the configured lxapp.
    ///
    /// When unset, windows open at the runtime default (1024x768). Users can
    /// still resize the window afterwards; non-positive dimensions are
    /// ignored by the runtime.
    pub fn with_window_size(mut self, width: i32, height: i32) -> Self {
        self.window_size = Some((width, height));
        self
    }

    /// Overrides the generated assets directory.
    ///
    /// Normal host apps should not call this: `lingxia build` places `assets/`
    /// beside the executable so Explorer double-click works. The Windows dev
    /// runner uses this because one installed runner executable can host many
    /// transient lxapp asset roots.
    pub fn with_asset_dir(mut self, asset_dir: impl Into<PathBuf>) -> Self {
        self.asset_dir = Some(asset_dir.into());
        self
    }

    /// Selects the primary content mounted by the host container.
    pub fn with_content(mut self, content: WindowsContent) -> Self {
        self.content = content;
        self
    }

    /// Mounts the managed browser instead of the configured lxapp. The browser
    /// owns editable URL chrome, history, and tab state.
    pub fn with_browser(mut self, url: impl Into<String>) -> Self {
        self.content = WindowsContent::Browser(url.into());
        self
    }

    /// Hosts SDK-managed WebView2 controllers in message-only windows.
    /// Intended for automated browser sessions without desktop UI.
    pub fn with_headless(mut self, headless: bool) -> Self {
        self.headless = headless;
        self
    }

    #[cfg(target_os = "windows")]
    fn platform(&self) -> Result<lingxia::windows::Platform> {
        match &self.asset_dir {
            Some(asset_dir) => Ok(lingxia::windows::Platform::from_asset_dir(asset_dir)?),
            None => Ok(lingxia::windows::Platform::from_env()?),
        }
    }
}

/// Errors surfaced while bootstrapping the Windows host.
#[derive(Debug, thiserror::Error)]
#[cfg(feature = "runtime")]
pub enum WindowsHostError {
    /// The host crate was built for a target other than Windows.
    #[cfg(not(target_os = "windows"))]
    #[error("{0}")]
    Platform(String),
    /// The LingXia platform layer or the shared runtime failed to initialize.
    #[error(transparent)]
    Runtime(#[from] lingxia::Error),
    /// A caller that requires an lxapp was started without one.
    #[error("LingXia host does not define an lxapp")]
    MissingLxApp,
    /// The configured lxapp could not be opened.
    #[error("failed to open lxapp: {0}")]
    OpenLxApp(String),
    /// The managed browser could not be opened.
    #[error("failed to open browser: {0}")]
    OpenBrowser(String),
    /// The native terminal could not be opened.
    #[error("failed to open terminal: {0}")]
    OpenTerminal(String),
    /// The generated Windows UI configuration is invalid or unsupported.
    #[error("invalid Windows UI configuration: {0}")]
    InvalidUi(String),
    /// The mounted primary content could not be controlled.
    #[error("failed to control primary content: {0}")]
    ControlContent(String),
    /// The window icon could not be loaded from the resolved path.
    #[error("failed to set Windows app icon from {path:?}: {message}")]
    AppIcon { path: PathBuf, message: String },
}

/// Convenience alias for results produced by this crate.
#[cfg(feature = "runtime")]
pub type Result<T> = std::result::Result<T, WindowsHostError>;

/// Handle returned after the SDK-managed Windows host has started.
#[derive(Debug, Clone)]
#[cfg(feature = "runtime")]
pub struct WindowsHost {
    runtime: RuntimeInfo,
    #[cfg_attr(
        not(all(target_os = "windows", feature = "device-frame")),
        allow(dead_code)
    )]
    content: Option<MountedContent>,
}

#[derive(Debug, Clone)]
#[cfg(feature = "runtime")]
#[cfg_attr(
    not(all(target_os = "windows", feature = "device-frame")),
    allow(dead_code)
)]
enum MountedContent {
    LxApp(String),
    Browser,
    Terminal,
}

#[cfg(feature = "runtime")]
impl WindowsHost {
    /// Runtime initialization details, including the optional configured lxapp.
    pub fn runtime(&self) -> &RuntimeInfo {
        &self.runtime
    }

    /// Consumes the host handle and returns its runtime initialization details.
    pub fn into_runtime(self) -> RuntimeInfo {
        self.runtime
    }

    /// Applies runner presentation to the mounted lxapp or browser.
    #[cfg(all(
        target_os = "windows",
        feature = "device-frame",
        feature = "shell-chrome"
    ))]
    pub fn set_primary_device_frame(
        &self,
        frame: WindowsDeviceFrame,
        tabbar_position: WindowsShellTabBarPosition,
    ) -> Result<()> {
        match self.content.as_ref() {
            Some(MountedContent::LxApp(appid)) => {
                device_frame::set_app_window_device_frame_and_tabbar_position(
                    appid,
                    frame,
                    tabbar_position,
                )
            }
            #[cfg(feature = "browser-runtime")]
            Some(MountedContent::Browser) => {
                device_frame::set_browser_device_frame_and_tabbar_position(frame, tabbar_position)
            }
            #[cfg(not(feature = "browser-runtime"))]
            Some(MountedContent::Browser) => {
                Err("managed browser is not enabled in this host".to_string())
            }
            Some(MountedContent::Terminal) => {
                Err("the native terminal does not use a device frame".to_string())
            }
            None => Err("host has no mounted primary content".to_string()),
        }
        .map_err(WindowsHostError::ControlContent)
    }

    /// Opens DevTools for the mounted lxapp page or browser tab.
    #[cfg(all(target_os = "windows", feature = "device-frame"))]
    pub fn open_primary_devtools(&self) -> Result<()> {
        match self.content.as_ref() {
            Some(MountedContent::LxApp(appid)) => device_frame::open_current_page_devtools(appid),
            #[cfg(feature = "browser-runtime")]
            Some(MountedContent::Browser) => device_frame::open_browser_devtools(),
            #[cfg(not(feature = "browser-runtime"))]
            Some(MountedContent::Browser) => {
                Err("managed browser is not enabled in this host".to_string())
            }
            Some(MountedContent::Terminal) => {
                Err("the native terminal has no WebView DevTools".to_string())
            }
            None => Err("host has no mounted primary content".to_string()),
        }
        .map_err(WindowsHostError::ControlContent)
    }
}

/// Boots the LingXia runtime and returns its initialization snapshot.
/// **Host-agnostic**: it
/// installs no Windows host backend and presents no window.
///
/// For the batteries-included host call [`start_default_host`] (or
/// [`quick_start`]). For a custom host, register your own
/// `lingxia_windows_contract::WindowsHostBackend`, optionally call
/// [`install_windows_components`], then drive your own Win32 message loop.
///
/// Must run on the thread that will later pump messages.
#[cfg(all(target_os = "windows", feature = "runtime"))]
pub fn init_runtime(app: WindowsApp) -> Result<RuntimeInfo> {
    if let Some((width, height)) = app.window_size {
        lingxia::windows::set_default_window_size(width, height);
    }
    window_host::set_nav_slide_hold(
        lingxia::windows::gpu_page_settling,
        lingxia::windows::gpu_page_shown,
    );
    window_host::floor::install();
    lxapp::set_relaunch_observer(window_host::cover_relaunch);
    #[cfg(all(feature = "browser-runtime", feature = "shell-chrome"))]
    shell::install_start_page();
    system_appearance::refresh();
    let platform = app.platform()?;
    // Before any window exists: stamp the process's per-app taskbar identity
    // (AppUserModelID) so two apps hosted by the same exe — e.g. two dev
    // runners for different projects — get separate taskbar buttons.
    platform.install_taskbar_identity();
    let runtime = lingxia::windows::init(platform)?;
    // This thread pumps the message loop, so native extension modules run on it.
    if let Err(err) = lingxia_platform::windows::bind_native_extension_thread() {
        log::error!("native extension modules are unavailable: {err}");
    }
    #[cfg(feature = "shell-chrome")]
    shell::configure_static_settings_source(lingxia::static_settings_destination(), &runtime);
    #[cfg(feature = "terminal-runtime")]
    if !shell::install_terminal_automation_authority(runtime.terminal_automation_authority()) {
        return Err(WindowsHostError::OpenTerminal(
            "native terminal automation authority was already installed".to_string(),
        ));
    }
    Ok(runtime)
}

/// Installs the SDK-managed native component integrations:
/// input/textarea overlays, media preview, and pull-to-refresh support.
/// Call this before the first page mounts a component.
///
/// Custom hosts can call this after registering their own
/// `lingxia_windows_contract::WindowsHostBackend`. The default host calls it for
/// you.
#[cfg(all(target_os = "windows", feature = "components"))]
pub fn install_windows_components() {
    native_components::install();
    host_shell::enable_components();
}

/// Installs the SDK's default Windows host: the built-in WebView parent-window
/// host, `WindowsHostBackend`, native components, app menu, and — under
/// `browser-shell` — the native shell. Registrations must happen before the
/// first page mounts a component.
///
/// Call this for the batteries-included host; skip it and register your own
/// `WindowsHostBackend` for a custom host. [`start_default_host`] /
/// [`quick_start`] call it for you.
#[cfg(all(target_os = "windows", feature = "runtime"))]
pub fn install_default_windows_host() {
    window_host::install_default_windows_backend();
    host_shell::enable_default_host();
    lingxia::navigation::install_activate_handler(window_host::come_forward_if_free);
    install_windows_components();
    #[cfg(feature = "shell-chrome")]
    shell::install();
    app_menu::install_host_window_menu_support();
}

/// Default-host post-boot wiring: design-icon directory, window icon, taskbar
/// policy, shell ownership, and the system-tray icon from `ui.json`.
#[cfg(all(target_os = "windows", feature = "runtime"))]
fn present_default_host(lxapp_id: Option<&str>, asset_dir: &Path) -> Result<()> {
    #[cfg(feature = "shell-chrome")]
    if let Some(lxapp_id) = lxapp_id {
        shell::set_shell_owner_app_id(lxapp_id);
    }
    if let Some(icon_path) = resolve_app_icon_path(asset_dir, lxapp_id) {
        app_icon::set_app_icon_from_path(&icon_path).map_err(|message| {
            WindowsHostError::AppIcon {
                path: icon_path,
                message,
            }
        })?;
    } else {
        // The CLI stages a root AppIcon.png (or a home lxapp ships its public
        // icon), so a miss means broken assets rather than an optional icon.
        log::warn!(
            "no host launcher icon found under {}; windows fall back to the executable icon",
            asset_dir.display()
        );
    }
    // Tray-exclusive apps live only in the system tray, so their windows
    // must be created without a taskbar button. Apply before any window opens.
    window_host::set_hide_from_taskbar(should_hide_taskbar(asset_dir));
    // Tray lives on the host runtime, not the browser shell. Exclusive tray
    // hosts declare `surfaces[].tray` without `capabilities.browser`.
    if let Err(message) = tray_icon::install_from_ui(asset_dir) {
        log::warn!("failed to install Windows tray icon: {message}");
    } else {
        lingxia_platform::windows::replay_windows_exclusive_update_ready();
    }
    tray_icon::apply_early_changes(asset_dir);
    Ok(())
}

/// Brings up the batteries-included default Windows host *without* pumping the
/// message loop: installs the default host, boots the runtime, and opens the
/// configured [`WindowsContent`]. Returns a [`WindowsHost`] handle for setup
/// (menus, device frame, …) before calling [`run_message_loop`] itself.
/// [`quick_start`] wraps this.
#[cfg(all(target_os = "windows", feature = "runtime"))]
pub fn start_default_host(app: WindowsApp) -> Result<WindowsHost> {
    use lingxia_platform::traits::host::HostEnv;

    let content = app.content.clone();
    let platform = app.platform()?;
    if !app.headless
        && second_start::is_taken_over(&platform.app_data_dir(), window_host::come_forward)
    {
        std::process::exit(0);
    }
    window_host::set_default_host_headless(app.headless);
    install_default_windows_host();
    // Own a message queue before any page can request exit from a WebView UI thread.
    install_current_thread_exit_handler();
    let asset_dir = platform.asset_dir().to_path_buf();
    // `init_runtime` may create and paint the first shell window. Register
    // generated SVG-derived icons before that first paint so native chrome
    // never starts with invisible icon-only controls.
    set_windows_design_icon_dir(asset_dir.join("icons").join("design"));
    host_shell::enable_tray(&asset_dir);
    let runtime = init_runtime(app)?;
    let configured_lxapp = runtime.lxapp_id();
    present_default_host(configured_lxapp, &asset_dir)?;
    let content = match content {
        WindowsContent::LxApp => {
            let mains = generated_main_surfaces(&asset_dir, configured_lxapp)?;
            let owner = match configured_lxapp {
                Some(owner) => owner.to_string(),
                None => lxapp::ensure_host_surface_owner()
                    .map_err(|error| WindowsHostError::InvalidUi(error.to_string()))?
                    .appid
                    .clone(),
            };
            #[cfg(feature = "shell-chrome")]
            shell::set_shell_owner_app_id(&owner);
            register_generated_native_asides(&asset_dir, &owner)?;
            register_generated_mains(&owner, &mains.items)?;
            match mains
                .initial_surface_id
                .as_deref()
                .and_then(|initial_id| mains.items.iter().find(|surface| surface.id == initial_id))
            {
                Some(main) => {
                    let mounted = match &main.content {
                        lingxia_surface::SurfaceContent::Lxapp { app_id, .. } => {
                            if configured_lxapp.is_none() {
                                return Err(WindowsHostError::InvalidUi(
                                    "an lxapp main requires app.homeAppId".to_string(),
                                ));
                            }
                            open_home_app_target(app_id, main.page.as_deref(), main.query.as_ref())
                                .map_err(WindowsHostError::OpenLxApp)?;
                            if configured_lxapp.is_some_and(|home| app_id != home) {
                                lingxia::windows::launch_home_control_logic()?;
                            }
                            MountedContent::LxApp(app_id.clone())
                        }
                        lingxia_surface::SurfaceContent::Browser { initial_url, .. } => {
                            open_declared_browser(&owner, &main.id, initial_url)
                                .map_err(WindowsHostError::OpenBrowser)?;
                            if configured_lxapp.is_some() {
                                lingxia::windows::launch_home_control_logic()?;
                            }
                            MountedContent::Browser
                        }
                        lingxia_surface::SurfaceContent::Native { capability, .. }
                            if capability == "terminal" =>
                        {
                            open_declared_terminal(&owner, &main.id)
                                .map_err(WindowsHostError::OpenTerminal)?;
                            if configured_lxapp.is_some() {
                                lingxia::windows::launch_home_control_logic()?;
                            }
                            MountedContent::Terminal
                        }
                        lingxia_surface::SurfaceContent::Native { capability, .. }
                            if capability == "browser" =>
                        {
                            open_declared_browser(&owner, &main.id, "about:blank")
                                .map_err(WindowsHostError::OpenBrowser)?;
                            if configured_lxapp.is_some() {
                                lingxia::windows::launch_home_control_logic()?;
                            }
                            MountedContent::Browser
                        }
                        other => {
                            return Err(WindowsHostError::InvalidUi(format!(
                                "unsupported main surface content: {other:?}"
                            )));
                        }
                    };
                    Some(mounted)
                }
                None => match open_exclusive_tray_float(&asset_dir, configured_lxapp) {
                    Ok(Some(app_id)) => Some(MountedContent::LxApp(app_id)),
                    Ok(None) => {
                        if configured_lxapp.is_some() {
                            lingxia::windows::launch_home_control_logic()?;
                        }
                        None
                    }
                    Err(error) => return Err(WindowsHostError::OpenLxApp(error)),
                },
            }
        }
        WindowsContent::Browser(url) => {
            open_browser(&url).map_err(WindowsHostError::OpenBrowser)?;
            Some(MountedContent::Browser)
        }
    };
    Ok(WindowsHost { runtime, content })
}

/// Exclusive tray apps have no `role: main`. Still mount the float so the
/// host has a page (devtools / native routes) and then hide the window.
#[cfg(all(target_os = "windows", feature = "runtime"))]
fn open_exclusive_tray_float(
    asset_dir: &Path,
    configured_lxapp: Option<&str>,
) -> std::result::Result<Option<String>, String> {
    let ui_path = asset_dir.join("ui.json");
    let Ok(text) = std::fs::read_to_string(&ui_path) else {
        return Ok(None);
    };
    let ui: serde_json::Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let Some(surface) = ui
        .get("surfaces")
        .and_then(serde_json::Value::as_array)
        .and_then(|surfaces| {
            surfaces.iter().find(|surface| {
                surface.get("role").and_then(serde_json::Value::as_str) == Some("float")
                    && surface.get("anchor").and_then(serde_json::Value::as_str)
                        == Some("activator")
            })
        })
    else {
        return Ok(None);
    };
    let content = surface
        .get("content")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| "tray float has no content".to_string())?;
    let app_id = content
        .get("appId")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or(configured_lxapp)
        .ok_or_else(|| "tray float has no lxapp".to_string())?
        .to_string();
    let page = content
        .get("page")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let query = content.get("query");
    if let Some(size) = surface.get("size")
        && let (Some(width), Some(height)) = (
            size.get("width").and_then(serde_json::Value::as_i64),
            size.get("height").and_then(serde_json::Value::as_i64),
        )
        && width > 0
        && height > 0
    {
        lingxia::windows::set_default_window_size(width as i32, height as i32);
    }
    open_home_app_target(&app_id, page, query)?;
    if let Some(window) = window_host::primary_host_window_handle() {
        let _ = window_host::hide_host_window(window);
    }
    Ok(Some(app_id))
}

#[cfg(all(target_os = "windows", feature = "shell-chrome"))]
fn open_home_app_target(
    appid: &str,
    page: Option<&str>,
    query: Option<&serde_json::Value>,
) -> std::result::Result<(), String> {
    shell::open_home_app_with_target(appid, page, query)
}

#[cfg(all(
    target_os = "windows",
    feature = "runtime",
    not(feature = "shell-chrome")
))]
fn open_home_app_target(
    appid: &str,
    page: Option<&str>,
    query: Option<&serde_json::Value>,
) -> std::result::Result<(), String> {
    let options = lxapp::LxAppStartupOptions::for_page(page, query)?.start_only();
    lxapp::open_lxapp(appid, options)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(all(target_os = "windows", feature = "shell-chrome"))]
fn open_browser(url: &str) -> std::result::Result<(), String> {
    shell::open_self_browser(url)
}

#[cfg(all(
    target_os = "windows",
    feature = "runtime",
    not(feature = "shell-chrome")
))]
fn open_browser(_url: &str) -> std::result::Result<(), String> {
    Err("managed browser requires the browser-runtime feature".to_string())
}

#[cfg(all(target_os = "windows", feature = "browser-runtime"))]
fn open_declared_browser(
    owner_app_id: &str,
    surface_id: &str,
    url: &str,
) -> std::result::Result<(), String> {
    shell::open_declared_browser(owner_app_id, surface_id, url, None)
}

#[cfg(all(
    target_os = "windows",
    feature = "runtime",
    not(feature = "browser-runtime")
))]
fn open_declared_browser(
    _owner_app_id: &str,
    _surface_id: &str,
    _url: &str,
) -> std::result::Result<(), String> {
    Err("declared browser main requires the browser-runtime feature".to_string())
}

#[cfg(all(target_os = "windows", feature = "terminal-runtime"))]
fn open_declared_terminal(owner_app_id: &str, surface_id: &str) -> std::result::Result<(), String> {
    shell::open_declared_terminal(owner_app_id, surface_id)
}

#[cfg(all(
    target_os = "windows",
    feature = "runtime",
    not(feature = "terminal-runtime")
))]
fn open_declared_terminal(
    _owner_app_id: &str,
    _surface_id: &str,
) -> std::result::Result<(), String> {
    Err("declared terminal main requires the terminal-runtime feature".to_string())
}

/// Boots the LingXia runtime and returns its initialization snapshot.
///
/// This non-Windows stub always fails with [`WindowsHostError::Platform`].
#[cfg(all(not(target_os = "windows"), feature = "runtime"))]
pub fn init_runtime(_app: WindowsApp) -> Result<RuntimeInfo> {
    Err(WindowsHostError::Platform(
        "lingxia-windows-sdk can only initialize on target_os = \"windows\"".to_string(),
    ))
}

/// Brings up the default Windows host.
///
/// This non-Windows stub always fails with [`WindowsHostError::Platform`].
#[cfg(all(not(target_os = "windows"), feature = "runtime"))]
pub fn start_default_host(_app: WindowsApp) -> Result<WindowsHost> {
    Err(WindowsHostError::Platform(
        "lingxia-windows-sdk can only initialize on target_os = \"windows\"".to_string(),
    ))
}

/// Runs the Win32 message loop until the application quits.
///
/// Installs the LingXia app exit handler for the calling thread and pumps
/// messages until `WM_QUIT`, returning the loop exit code. Must run on the
/// same thread that called [`init_runtime`] / [`start_default_host`].
#[cfg(all(target_os = "windows", feature = "runtime"))]
pub fn run_message_loop() -> i32 {
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, MSG, TranslateMessage,
    };

    install_current_thread_exit_handler();

    let mut msg = MSG::default();
    loop {
        let result = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        match result.0 {
            -1 => {
                tray_icon::uninstall();
                return 1;
            }
            0 => {
                tray_icon::uninstall();
                return msg.wParam.0 as i32;
            }
            _ => unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            },
        }
    }
}

/// Runs the Win32 message loop until the application quits.
///
/// This non-Windows stub returns immediately with exit code `0`.
#[cfg(all(not(target_os = "windows"), feature = "runtime"))]
pub fn run_message_loop() -> i32 {
    0
}

#[cfg(all(target_os = "windows", feature = "runtime"))]
fn install_current_thread_exit_handler() {
    use windows::Win32::UI::WindowsAndMessaging::{MSG, PM_NOREMOVE, PeekMessageW};

    // Ensure this thread owns a message queue before page code can request
    // exit from a WebView UI thread.
    let mut msg = MSG::default();
    unsafe {
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
    }

    let main_thread_id = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
    // The SDK shell's `exit` posts WM_QUIT to this thread from here on.
    let _ = HOST_MESSAGE_LOOP_THREAD.set(main_thread_id);
}

/// Boots the default host from the environment and blocks until the app exits.
///
/// Equivalent to [`start_default_host`] with [`WindowsApp::from_env`] followed
/// by [`run_message_loop`] on the calling thread. Returns the message-loop exit
/// code once the application quits.
#[cfg(feature = "runtime")]
pub fn quick_start() -> Result<i32> {
    start_default_host(WindowsApp::from_env())?;
    Ok(run_message_loop())
}

#[cfg(all(target_os = "windows", feature = "runtime"))]
fn resolve_app_icon_path(asset_dir: &Path, home_app_id: Option<&str>) -> Option<PathBuf> {
    // `lingxia dev` stages a badged copy of the launcher icon and points this
    // env var at it, so a `dev` build shows the env badge without the CLI
    // mutating the prepared assets dir. Takes priority over the asset lookup.
    if let Some(path) = std::env::var_os("LINGXIA_APP_ICON_PATH").map(PathBuf::from)
        && path.is_file()
    {
        return Some(path);
    }
    let host_icon = asset_dir.join("AppIcon.png");
    if host_icon.is_file() {
        return Some(host_icon);
    }
    home_app_id
        .map(|home_app_id| {
            asset_dir
                .join(home_app_id)
                .join("public")
                .join("AppIcon.png")
        })
        .filter(|path| path.is_file())
}

#[cfg(all(target_os = "windows", feature = "runtime"))]
fn should_hide_taskbar(asset_dir: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(asset_dir.join("ui.json")) else {
        return false;
    };
    let Ok(ui) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    ui.get("launch")
        .and_then(|launch| launch.get("hideDockIcon"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
}

#[cfg(all(target_os = "windows", feature = "runtime"))]
#[derive(Debug, Clone, PartialEq)]
struct GeneratedMainSurface {
    id: String,
    content: lingxia_surface::SurfaceContent,
    page: Option<String>,
    query: Option<serde_json::Value>,
}

#[cfg(all(target_os = "windows", feature = "runtime"))]
#[derive(Debug, Clone, PartialEq)]
struct GeneratedMainSurfaces {
    initial_surface_id: Option<String>,
    items: Vec<GeneratedMainSurface>,
}

#[cfg(all(target_os = "windows", feature = "runtime"))]
fn generated_main_surfaces(
    asset_dir: &Path,
    fallback_lxapp_id: Option<&str>,
) -> Result<GeneratedMainSurfaces> {
    let path = asset_dir.join("ui.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(match fallback_lxapp_id {
            Some(app_id) => GeneratedMainSurfaces {
                initial_surface_id: Some(app_id.to_string()),
                items: vec![GeneratedMainSurface {
                    id: app_id.to_string(),
                    content: lingxia_surface::SurfaceContent::Lxapp {
                        app_id: app_id.to_string(),
                        path: None,
                    },
                    page: None,
                    query: None,
                }],
            },
            None => GeneratedMainSurfaces {
                initial_surface_id: None,
                items: Vec::new(),
            },
        });
    };
    let ui: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| WindowsHostError::InvalidUi(error.to_string()))?;
    generated_main_surfaces_from_ui(&ui)
}

#[cfg(all(target_os = "windows", feature = "runtime"))]
fn generated_main_surfaces_from_ui(ui: &serde_json::Value) -> Result<GeneratedMainSurfaces> {
    let launch = ui
        .get("launch")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| WindowsHostError::InvalidUi("launch is missing".to_string()))?;
    let open_on_launch = launch
        .get("openOnLaunch")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let initial_surface_id = launch
        .get("initialSurface")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    if open_on_launch && initial_surface_id.is_none() {
        return Err(WindowsHostError::InvalidUi(
            "launch.initialSurface is missing".to_string(),
        ));
    }
    let surfaces = ui
        .get("surfaces")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| WindowsHostError::InvalidUi("surfaces is missing".to_string()))?;
    let mut items = surfaces
        .iter()
        .filter(|surface| surface.get("role").and_then(serde_json::Value::as_str) == Some("main"))
        .map(generated_main_surface_from_value)
        .collect::<Result<Vec<_>>>()?;
    if let Some(initial_surface_id) = initial_surface_id.as_deref() {
        if let Some(initial_index) = items
            .iter()
            .position(|surface| surface.id == initial_surface_id)
        {
            if initial_index != 0 {
                let initial = items.remove(initial_index);
                items.insert(0, initial);
            }
        } else if open_on_launch {
            return Err(WindowsHostError::InvalidUi(format!(
                "launch.initialSurface references unknown main surface '{initial_surface_id}'"
            )));
        }
        // Exclusive tray apps launch into a float, not a main. Keep the
        // declared id for the activator; do not treat it as a missing main.
    }
    Ok(GeneratedMainSurfaces {
        initial_surface_id: open_on_launch.then_some(initial_surface_id).flatten(),
        items,
    })
}

#[cfg(all(target_os = "windows", feature = "runtime"))]
fn generated_main_surface_from_value(surface: &serde_json::Value) -> Result<GeneratedMainSurface> {
    let surface_id = surface
        .get("id")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| WindowsHostError::InvalidUi("main surface has no id".to_string()))?;
    let content = surface
        .get("content")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| {
            WindowsHostError::InvalidUi(format!("surface '{surface_id}' has no content"))
        })?;
    let mut page = None;
    let mut query = None;
    let content = match content.get("kind").and_then(serde_json::Value::as_str) {
        Some("lxapp") => {
            let app_id = required_content_string(content, "appId", surface_id)?;
            page = content
                .get("page")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string);
            query = content.get("query").cloned();
            lingxia_surface::SurfaceContent::Lxapp { app_id, path: None }
        }
        Some("url") => lingxia_surface::SurfaceContent::Browser {
            initial_url: required_content_string(content, "url", surface_id)?,
            reuse_by_url: true,
        },
        Some("native") => lingxia_surface::SurfaceContent::Native {
            capability: required_content_string(content, "name", surface_id)?,
            instance_key: content
                .get("instanceKey")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string),
        },
        Some(kind) => {
            return Err(WindowsHostError::InvalidUi(format!(
                "surface '{surface_id}' uses unsupported content kind '{kind}'"
            )));
        }
        None => {
            return Err(WindowsHostError::InvalidUi(format!(
                "surface '{surface_id}' has no content kind"
            )));
        }
    };
    Ok(GeneratedMainSurface {
        id: surface_id.to_string(),
        content,
        page,
        query,
    })
}

#[cfg(all(target_os = "windows", feature = "runtime"))]
fn required_content_string(
    content: &serde_json::Map<String, serde_json::Value>,
    field: &str,
    surface_id: &str,
) -> Result<String> {
    content
        .get(field)
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            WindowsHostError::InvalidUi(format!("surface '{surface_id}' has no content.{field}"))
        })
}

#[cfg(all(target_os = "windows", feature = "runtime"))]
fn register_generated_mains(owner_app_id: &str, mains: &[GeneratedMainSurface]) -> Result<()> {
    let app = lxapp::try_get(owner_app_id).ok_or_else(|| {
        WindowsHostError::InvalidUi(format!("home control lxapp is not ready: {owner_app_id}"))
    })?;
    let registrations = mains
        .iter()
        .map(|main| {
            let content = match &main.content {
                lingxia_surface::SurfaceContent::Lxapp { app_id, .. }
                    if main.page.is_some() || main.query.is_some() =>
                {
                    if app_id != owner_app_id {
                        return Err(WindowsHostError::InvalidUi(format!(
                            "lxapp main '{app_id}' must match the ready home app '{owner_app_id}' before its page can be resolved"
                        )));
                    }
                    let options = lxapp::LxAppStartupOptions::for_page(
                        main.page.as_deref(),
                        main.query.as_ref(),
                    )
                    .map_err(WindowsHostError::InvalidUi)?;
                    let path = options
                        .start_only()
                        .resolved_url(&app)
                        .map_err(|error| WindowsHostError::InvalidUi(error.to_string()))?;
                    lingxia_surface::SurfaceContent::Lxapp {
                        app_id: app_id.clone(),
                        path: Some(path),
                    }
                }
                _ => main.content.clone(),
            };
            let mut presentation = lingxia_surface::SurfacePresentation::for_content(&content);
            if let lingxia_surface::SurfaceContent::Native { capability, .. } = &main.content {
                presentation.automatic_title = Some(match capability.as_str() {
                    "terminal" => "Terminal".to_string(),
                    "browser" => "Browser".to_string(),
                    _ => capability.clone(),
                });
                presentation.capabilities.rename = true;
            } else if matches!(
                main.content,
                lingxia_surface::SurfaceContent::Browser { .. }
            ) {
                presentation.capabilities.rename = true;
            }
            Ok(lxapp::HostMainSurfaceRegistration {
                id: main.id.clone(),
                content,
                presentation,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    app.replace_host_mains(registrations)
        .map_err(|error| WindowsHostError::InvalidUi(error.to_string()))?;
    Ok(())
}

#[cfg(all(target_os = "windows", feature = "runtime"))]
fn register_generated_native_asides(asset_dir: &Path, owner_app_id: &str) -> Result<()> {
    let path = asset_dir.join("ui.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    let ui: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| WindowsHostError::InvalidUi(error.to_string()))?;
    let Some(surfaces) = ui.get("surfaces").and_then(serde_json::Value::as_array) else {
        return Ok(());
    };
    let app = lxapp::try_get(owner_app_id).ok_or_else(|| {
        WindowsHostError::InvalidUi(format!("home control lxapp is not ready: {owner_app_id}"))
    })?;
    for surface in surfaces {
        if surface.get("role").and_then(serde_json::Value::as_str) != Some("aside") {
            continue;
        }
        let Some(content) = surface
            .get("content")
            .and_then(serde_json::Value::as_object)
        else {
            continue;
        };
        if content.get("kind").and_then(serde_json::Value::as_str) != Some("native") {
            continue;
        }
        let id = surface
            .get("id")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        let capability = content
            .get("name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        if id.trim().is_empty() || capability.trim().is_empty() {
            return Err(WindowsHostError::InvalidUi(
                "native aside is missing id or content.name".to_string(),
            ));
        }
        let edge = surface
            .get("edge")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("bottom");
        app.register_host_native_aside_declaration(id, capability, edge);
    }
    Ok(())
}

/// Ctrl+Shift+T reopens a closed tab; Ctrl plus a letter presses the address-bar action
/// that letter is the key of.
#[cfg(all(target_os = "windows", feature = "browser-runtime"))]
fn browser_shortcut_key(key: u32) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
    let (control, shift, alt) = unsafe {
        (
            GetKeyState(VK_CONTROL.0 as i32) < 0,
            GetKeyState(VK_SHIFT.0 as i32) < 0,
            GetKeyState(VK_MENU.0 as i32) < 0,
        )
    };
    #[cfg(feature = "browser-shell")]
    if control
        && !shift
        && !alt
        && (0x41..=0x5a).contains(&key)
        && shell::press_presented_address_action_key(char::from(key as u8).to_ascii_lowercase())
    {
        return true;
    }
    if key != 0x54 || !(control && shift && !alt) || lingxia_browser::recently_closed().is_empty() {
        return false;
    }
    // WebView2 accelerator callbacks are synchronous; do not create a controller in one.
    std::thread::Builder::new()
        .name("browser-reopen".into())
        .spawn(|| {
            if let Err(error) = lingxia_browser::reopen_closed(None) {
                log::warn!("reopen tab: {error}");
            }
        })
        .is_ok()
}

#[cfg(all(test, target_os = "windows", feature = "runtime"))]
mod tests {
    use super::{GeneratedMainSurface, GeneratedMainSurfaces, generated_main_surfaces_from_ui};
    use lingxia_surface::SurfaceContent;
    use serde_json::json;

    #[test]
    fn generated_url_main_resolves_to_browser_content() {
        let ui = json!({
            "launch": { "initialSurface": "docs", "openOnLaunch": true },
            "surfaces": [{
                "id": "docs",
                "role": "main",
                "content": { "kind": "url", "url": "https://example.com/docs" }
            }]
        });
        assert_eq!(
            generated_main_surfaces_from_ui(&ui).unwrap(),
            GeneratedMainSurfaces {
                initial_surface_id: Some("docs".to_string()),
                items: vec![GeneratedMainSurface {
                    id: "docs".to_string(),
                    content: SurfaceContent::Browser {
                        initial_url: "https://example.com/docs".to_string(),
                        reuse_by_url: true,
                    },
                    page: None,
                    query: None,
                }],
            }
        );
    }

    #[test]
    fn generated_native_main_keeps_surface_identity() {
        let ui = json!({
            "launch": { "initialSurface": "workspace" },
            "surfaces": [{
                "id": "workspace",
                "role": "main",
                "content": { "kind": "native", "name": "terminal" }
            }]
        });
        assert_eq!(
            generated_main_surfaces_from_ui(&ui).unwrap(),
            GeneratedMainSurfaces {
                initial_surface_id: Some("workspace".to_string()),
                items: vec![GeneratedMainSurface {
                    id: "workspace".to_string(),
                    content: SurfaceContent::Native {
                        capability: "terminal".to_string(),
                        instance_key: None,
                    },
                    page: None,
                    query: None,
                }],
            }
        );
    }

    #[test]
    fn generated_launch_can_keep_the_host_headless() {
        let ui = json!({
            "launch": { "initialSurface": "home", "openOnLaunch": false },
            "surfaces": [{
                "id": "home",
                "role": "main",
                "content": { "kind": "lxapp", "appId": "home" }
            }]
        });
        assert_eq!(
            generated_main_surfaces_from_ui(&ui).unwrap(),
            GeneratedMainSurfaces {
                initial_surface_id: None,
                items: vec![GeneratedMainSurface {
                    id: "home".to_string(),
                    content: SurfaceContent::Lxapp {
                        app_id: "home".to_string(),
                        path: None,
                    },
                    page: None,
                    query: None,
                }],
            }
        );
    }

    #[test]
    fn tray_float_root_is_not_required_to_be_a_main() {
        let ui = json!({
            "launch": {
                "initialSurface": "lingxia.lxapp.farshore",
                "openOnLaunch": false,
                "hideDockIcon": true
            },
            "surfaces": [{
                "id": "lingxia.lxapp.farshore",
                "role": "float",
                "anchor": "activator",
                "content": {
                    "kind": "lxapp",
                    "appId": "lingxia.lxapp.farshore",
                    "page": "tray"
                }
            }]
        });
        assert_eq!(
            generated_main_surfaces_from_ui(&ui).unwrap(),
            GeneratedMainSurfaces {
                initial_surface_id: None,
                items: vec![],
            }
        );
    }

    #[test]
    fn generated_mains_put_initial_surface_first_for_stable_root() {
        let ui = json!({
            "launch": { "initialSurface": "terminal", "openOnLaunch": true },
            "surfaces": [
                {
                    "id": "home",
                    "role": "main",
                    "content": { "kind": "lxapp", "appId": "home" }
                },
                {
                    "id": "terminal",
                    "role": "main",
                    "content": { "kind": "native", "name": "terminal" }
                },
                {
                    "id": "chat",
                    "role": "aside",
                    "content": { "kind": "lxapp", "appId": "chat" }
                }
            ]
        });
        let mains = generated_main_surfaces_from_ui(&ui).unwrap();
        assert_eq!(mains.initial_surface_id.as_deref(), Some("terminal"));
        assert_eq!(
            mains
                .items
                .iter()
                .map(|surface| surface.id.as_str())
                .collect::<Vec<_>>(),
            ["terminal", "home"]
        );
    }

    #[test]
    fn generated_lxapp_main_keeps_page_name_and_query_until_runtime_resolution() {
        let ui = json!({
            "launch": { "initialSurface": "home", "openOnLaunch": true },
            "surfaces": [{
                "id": "home",
                "role": "main",
                "content": {
                    "kind": "lxapp",
                    "appId": "home",
                    "page": "tray",
                    "query": { "source": "tray" }
                }
            }]
        });

        let mains = generated_main_surfaces_from_ui(&ui).unwrap();
        assert_eq!(mains.items[0].page.as_deref(), Some("tray"));
        assert_eq!(mains.items[0].query, Some(json!({ "source": "tray" })));
        assert_eq!(
            mains.items[0].content,
            SurfaceContent::Lxapp {
                app_id: "home".to_string(),
                path: None,
            }
        );
    }
}
