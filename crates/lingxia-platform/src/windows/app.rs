use std::fs::{self, File};
use std::future::Future;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use lingxia_shell::{ResolvedShellSidebarAction, ShellPin};
use lingxia_surface::WebTag;

use super::{file, not_supported, surface, ui_update};
use crate::AssetFileEntry;
use crate::traits::app_runtime::{
    AnimationType, DesktopBannerShow, LocalNotificationShow, LxAppOpenMode, NativeHost,
    OpenUrlRequest, Opened, ShowLxApp,
};
use crate::traits::share::{Share, ShareOutcome, ShareRequest};
use crate::traits::stream_decoder::{NativeStreamDecoders, VideoStreamDecoderHandle};
use lingxia_error::Error;

const DEFAULT_APP_IDENTIFIER: &str = "app.lingxia.windows";

type WindowsAppExitHandler = Arc<dyn Fn() + Send + Sync>;
static WINDOWS_APP_EXIT_HANDLER: Mutex<Option<WindowsAppExitHandler>> = Mutex::new(None);

pub type WindowsSidebarActionsHandler =
    Arc<dyn Fn(&[ResolvedShellSidebarAction]) -> bool + Send + Sync>;
static WINDOWS_SIDEBAR_ACTIONS_HANDLER: Mutex<Option<WindowsSidebarActionsHandler>> =
    Mutex::new(None);
pub type WindowsShellPinsHandler = Arc<dyn Fn(&[ShellPin]) -> bool + Send + Sync>;
static WINDOWS_SHELL_PINS_HANDLER: Mutex<Option<WindowsShellPinsHandler>> = Mutex::new(None);
pub type WindowsLxAppMainActivationHandler = Arc<dyn Fn(&str) + Send + Sync>;
/// `(appid, to_main, edge)`: the shell's own drag path, run for the API.
pub type WindowsLxAppRegionMoveHandler = Arc<dyn Fn(&str, bool, &str) -> bool + Send + Sync>;
static WINDOWS_LXAPP_REGION_MOVE_HANDLER: Mutex<Option<WindowsLxAppRegionMoveHandler>> =
    Mutex::new(None);
static WINDOWS_LXAPP_MAIN_ACTIVATION_HANDLER: Mutex<Option<WindowsLxAppMainActivationHandler>> =
    Mutex::new(None);
/// Fired after `hide_lxapp` has hidden that session's webtags. Windows has no
/// native close-ack (unlike Apple/Android/Harmony FFI), so the shell uses this
/// to call `on_lxapp_closed` and finish restart's Closed wait.
pub type WindowsLxAppHiddenHandler = Arc<dyn Fn(&str, u64) + Send + Sync>;
static WINDOWS_LXAPP_HIDDEN_HANDLER: Mutex<Option<WindowsLxAppHiddenHandler>> = Mutex::new(None);
pub fn set_windows_app_exit_handler(handler: WindowsAppExitHandler) {
    if let Ok(mut slot) = WINDOWS_APP_EXIT_HANDLER.lock() {
        *slot = Some(handler);
    }
}

pub fn set_windows_sidebar_actions_handler(handler: WindowsSidebarActionsHandler) {
    if let Ok(mut slot) = WINDOWS_SIDEBAR_ACTIONS_HANDLER.lock() {
        *slot = Some(handler);
    }
}

pub fn set_windows_shell_pins_handler(handler: WindowsShellPinsHandler) {
    if let Ok(mut slot) = WINDOWS_SHELL_PINS_HANDLER.lock() {
        *slot = Some(handler);
    }
}

pub fn set_windows_lxapp_main_activation_handler(handler: WindowsLxAppMainActivationHandler) {
    if let Ok(mut slot) = WINDOWS_LXAPP_MAIN_ACTIVATION_HANDLER.lock() {
        *slot = Some(handler);
    }
}

pub fn set_windows_lxapp_region_move_handler(handler: WindowsLxAppRegionMoveHandler) {
    if let Ok(mut slot) = WINDOWS_LXAPP_REGION_MOVE_HANDLER.lock() {
        *slot = Some(handler);
    }
}

pub fn set_windows_lxapp_hidden_handler(handler: WindowsLxAppHiddenHandler) {
    if let Ok(mut slot) = WINDOWS_LXAPP_HIDDEN_HANDLER.lock() {
        *slot = Some(handler);
    }
}

fn invoke_windows_sidebar_actions_handler(items: &[ResolvedShellSidebarAction]) -> bool {
    WINDOWS_SIDEBAR_ACTIONS_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .is_none_or(|handler| handler(items))
}

fn invoke_windows_shell_pins_handler(items: &[ShellPin]) -> bool {
    WINDOWS_SHELL_PINS_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .is_none_or(|handler| handler(items))
}

fn invoke_windows_lxapp_main_activation_handler(appid: &str) {
    if let Some(handler) = WINDOWS_LXAPP_MAIN_ACTIVATION_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
    {
        handler(appid);
    }
}

fn invoke_windows_lxapp_hidden_handler(appid: &str, session_id: u64) {
    if let Some(handler) = WINDOWS_LXAPP_HIDDEN_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
    {
        handler(appid, session_id);
    }
}

pub(crate) fn request_windows_app_exit() {
    let handler = WINDOWS_APP_EXIT_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone());
    if let Some(handler) = handler {
        handler();
    } else {
        std::process::exit(0);
    }
}

/// Per-user launch-at-startup entries; HKCU needs no elevation. The value name
/// is the app identifier so renamed product titles keep pointing at one entry.
const AUTOSTART_RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn autostart_command(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

fn read_autostart_run_entry(name: &str) -> Option<String> {
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;

    super::registry::read_string(HKEY_CURRENT_USER, AUTOSTART_RUN_KEY, name)
}

fn write_autostart_run_entry(name: &str, exe: &Path) -> Result<(), Error> {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
        RegCreateKeyExW, RegSetValueExW,
    };
    use windows::core::{HSTRING, PCWSTR};

    let subkey = HSTRING::from(AUTOSTART_RUN_KEY);
    let value = HSTRING::from(name);
    let data: Vec<u8> = autostart_command(exe)
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect();

    unsafe {
        let mut key = HKEY::default();
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &subkey,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
        .ok()
        .map_err(|err| Error::internal(format!("cannot open Run key: {err}")))?;
        let status = RegSetValueExW(key, &value, None, REG_SZ, Some(&data));
        let _ = RegCloseKey(key);
        status
            .ok()
            .map_err(|err| Error::internal(format!("cannot write Run entry: {err}")))
    }
}

fn remove_autostart_run_entry(name: &str) -> Result<(), Error> {
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
    };
    use windows::core::HSTRING;

    let subkey = HSTRING::from(AUTOSTART_RUN_KEY);
    let value = HSTRING::from(name);
    unsafe {
        let mut key = HKEY::default();
        let open = RegOpenKeyExW(HKEY_CURRENT_USER, &subkey, None, KEY_SET_VALUE, &mut key);
        if open == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        open.ok()
            .map_err(|err| Error::internal(format!("cannot open Run key: {err}")))?;
        let status = RegDeleteValueW(key, &value);
        let _ = RegCloseKey(key);
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        status
            .ok()
            .map_err(|err| Error::internal(format!("cannot delete Run entry: {err}")))
    }
}

/// Process-wide interceptor for `Links::open_url` requests, called on the
/// executor. Returns `Some` when the request was handled (e.g. routed into an
/// in-app browser tab); `None` falls back to the OS shell handler.
type WindowsOpenUrlHandler =
    Arc<dyn Fn(&OpenUrlRequest) -> Result<Option<Opened>, Error> + Send + Sync>;
static WINDOWS_OPEN_URL_HANDLER: Mutex<Option<WindowsOpenUrlHandler>> = Mutex::new(None);
type WindowsBrowserTabHandler = Arc<dyn Fn(&str) -> bool + Send + Sync>;
static WINDOWS_CLOSE_BROWSER_TAB_HANDLER: Mutex<Option<WindowsBrowserTabHandler>> =
    Mutex::new(None);
type WindowsActivateBrowserTabHandler =
    Arc<dyn Fn(String) -> crate::traits::PlatformFuture + Send + Sync>;
static WINDOWS_ACTIVATE_BROWSER_TAB_HANDLER: Mutex<Option<WindowsActivateBrowserTabHandler>> =
    Mutex::new(None);

/// Registers the open-url interceptor. Product shells (the `lingxia`
/// facade) use this to keep in-app targets (`SelfTarget`,
/// `NewBrowserTab`) inside the app instead of launching the system
/// default browser; the previous handler (if any) is replaced.
pub fn set_windows_open_url_handler(handler: WindowsOpenUrlHandler) {
    if let Ok(mut slot) = WINDOWS_OPEN_URL_HANDLER.lock() {
        *slot = Some(handler);
    }
}

fn invoke_windows_open_url_handler(req: &OpenUrlRequest) -> Result<Option<Opened>, Error> {
    let Some(handler) = WINDOWS_OPEN_URL_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
    else {
        return Ok(None);
    };
    handler(req)
}

/// Registers the close-tab interceptor used by `Links::close_tab`.
pub fn set_windows_close_browser_tab_handler(handler: WindowsBrowserTabHandler) {
    if let Ok(mut slot) = WINDOWS_CLOSE_BROWSER_TAB_HANDLER.lock() {
        *slot = Some(handler);
    }
}

/// Registers the activate-tab interceptor used by `Links::activate_tab`.
pub fn set_windows_activate_browser_tab_handler(handler: WindowsActivateBrowserTabHandler) {
    if let Ok(mut slot) = WINDOWS_ACTIVATE_BROWSER_TAB_HANDLER.lock() {
        *slot = Some(handler);
    }
}

fn invoke_windows_activate_browser_tab_handler(tab_id: String) -> crate::traits::PlatformFuture {
    let handler = WINDOWS_ACTIVATE_BROWSER_TAB_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone());
    match handler {
        Some(handler) => handler(tab_id),
        None => Box::pin(async { Err(Error::not_supported("browser tab".to_string())) }),
    }
}

fn invoke_windows_close_browser_tab_handler(tab_id: &str) -> bool {
    let handler = WINDOWS_CLOSE_BROWSER_TAB_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone());
    handler.map(|handler| handler(tab_id)).unwrap_or(false)
}

/// Process-wide handler that pushes the JS-registered tray menu spec
/// (`items_json`, the array `lx.host.tray.menu.replace` produced) to the native
/// system-tray icon. Registered by the Windows host SDK; a host without it has
/// no tray.
type WindowsTrayMenuHandler = Arc<dyn Fn(&str) + Send + Sync>;
static WINDOWS_TRAY_MENU_HANDLER: Mutex<Option<WindowsTrayMenuHandler>> = Mutex::new(None);

pub fn set_windows_tray_menu_handler(handler: WindowsTrayMenuHandler) {
    if let Ok(mut slot) = WINDOWS_TRAY_MENU_HANDLER.lock() {
        *slot = Some(handler);
    }
}

/// Whether the host SDK installed its tray.
pub fn windows_tray_installed() -> bool {
    WINDOWS_TRAY_MENU_HANDLER
        .lock()
        .is_ok_and(|slot| slot.is_some())
}

fn invoke_windows_tray_menu_handler(items_json: &str) -> bool {
    let handler = WINDOWS_TRAY_MENU_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone());
    let Some(handler) = handler else {
        return false;
    };
    handler(items_json);
    true
}

/// A change to the tray item itself, applied by the host SDK's tray.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowsTrayChange {
    /// A bundled resource path, or an absolute file.
    Icon(String),
    Tooltip(String),
    Visible(bool),
}

type WindowsTrayChangeHandler = Arc<dyn Fn(WindowsTrayChange) -> Result<(), Error> + Send + Sync>;
static WINDOWS_TRAY_CHANGE_HANDLER: Mutex<Option<WindowsTrayChangeHandler>> = Mutex::new(None);

pub fn set_windows_tray_change_handler(handler: WindowsTrayChangeHandler) {
    if let Ok(mut slot) = WINDOWS_TRAY_CHANGE_HANDLER.lock() {
        *slot = Some(handler);
    }
}

fn change_windows_tray(change: WindowsTrayChange) -> Result<(), Error> {
    let handler = WINDOWS_TRAY_CHANGE_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone());
    match handler {
        Some(handler) => handler(change),
        None => Err(Error::not_supported(
            "no Windows tray is installed".to_string(),
        )),
    }
}

/// Process-wide handler toggling whether a tray left-click is delivered to JS
/// (`lx.host.tray.onClick`) instead of running the tray's configured surface action.
type WindowsTrayClickInterceptHandler = Arc<dyn Fn(bool) + Send + Sync>;
static WINDOWS_TRAY_CLICK_INTERCEPT_HANDLER: Mutex<Option<WindowsTrayClickInterceptHandler>> =
    Mutex::new(None);

pub fn set_windows_tray_click_intercept_handler(handler: WindowsTrayClickInterceptHandler) {
    if let Ok(mut slot) = WINDOWS_TRAY_CLICK_INTERCEPT_HANDLER.lock() {
        *slot = Some(handler);
    }
}

fn invoke_windows_tray_click_intercept_handler(intercept: bool) -> bool {
    let handler = WINDOWS_TRAY_CLICK_INTERCEPT_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone());
    let Some(handler) = handler else {
        return false;
    };
    handler(intercept);
    true
}

/// Exclusive-tray hosts have no persistent main window for the post-download
/// callout. The Windows SDK registers this to take the prompt (tray menu +
/// balloon). Returns `true` when the tray handled it.
type WindowsExclusiveUpdateReadyHandler = Arc<dyn Fn() -> bool + Send + Sync>;
static WINDOWS_EXCLUSIVE_UPDATE_READY_HANDLER: Mutex<Option<WindowsExclusiveUpdateReadyHandler>> =
    Mutex::new(None);

pub fn set_windows_exclusive_update_ready_handler(handler: WindowsExclusiveUpdateReadyHandler) {
    if let Ok(mut slot) = WINDOWS_EXCLUSIVE_UPDATE_READY_HANDLER.lock() {
        *slot = Some(handler);
    }
}

pub(crate) fn invoke_windows_exclusive_update_ready() -> bool {
    let handler = WINDOWS_EXCLUSIVE_UPDATE_READY_HANDLER
        .lock()
        .ok()
        .and_then(|slot| slot.clone());
    handler.map(|handler| handler()).unwrap_or(false)
}

#[derive(Debug, Clone)]
pub struct Platform {
    data_dir: PathBuf,
    cache_dir: PathBuf,
    asset_dir: PathBuf,
    /// Preferred languages, `,`-joined, most preferred first.
    languages: String,
    app_identifier: String,
    product_name: String,
}

impl Default for Platform {
    fn default() -> Self {
        Self::from_env().unwrap_or_else(|_| {
            let base = default_state_root();
            Self {
                data_dir: base.join("data"),
                cache_dir: base.join("cache"),
                asset_dir: default_asset_dir(),
                languages: current_languages(),
                app_identifier: DEFAULT_APP_IDENTIFIER.to_string(),
                product_name: "LingXia".to_string(),
            }
        })
    }
}

impl Platform {
    /// Test/host helper matching the Apple constructor. Production Windows
    /// hosts use [`from_env`] / [`from_asset_dir`].
    pub fn new(data_dir: String, cache_dir: String, languages: String) -> Result<Self, Error> {
        Ok(Self {
            data_dir: PathBuf::from(data_dir),
            cache_dir: PathBuf::from(cache_dir),
            asset_dir: default_asset_dir(),
            languages,
            app_identifier: DEFAULT_APP_IDENTIFIER.to_string(),
            product_name: "LingXia".to_string(),
        })
    }

    pub fn from_env() -> Result<Self, Error> {
        Self::from_asset_dir(default_asset_dir())
    }

    pub fn from_asset_dir(asset_dir: impl Into<PathBuf>) -> Result<Self, Error> {
        let asset_dir = asset_dir.into();
        let config = GeneratedAppConfig::read_from_assets(&asset_dir);
        let product_name = config.product_name.unwrap_or_else(|| "LingXia".to_string());
        let app_identifier = config
            .windows_app_id
            .unwrap_or_else(|| DEFAULT_APP_IDENTIFIER.to_string());
        let root = state_root_override()
            .unwrap_or_else(|| app_state_root(&local_app_data(), &app_identifier, &product_name));
        Ok(Self {
            data_dir: root.join("data"),
            cache_dir: root.join("cache"),
            asset_dir,
            languages: current_languages(),
            app_identifier,
            product_name,
        })
    }

    pub fn asset_dir(&self) -> &Path {
        &self.asset_dir
    }

    pub(super) fn app_identifier(&self) -> &str {
        &self.app_identifier
    }

    /// Run-entry value name. `app_identifier` falls back to a constant shared
    /// by every LingXia app without an explicit `windows_app_id`, so two such
    /// apps would clobber each other's entry — disambiguate with the product
    /// name (the same fallback key `app_state_root` uses).
    pub(super) fn autostart_value_name(&self) -> String {
        if self.app_identifier != DEFAULT_APP_IDENTIFIER {
            self.app_identifier.clone()
        } else {
            format!("{DEFAULT_APP_IDENTIFIER}.{}", self.product_name)
        }
    }

    pub(super) fn product_name(&self) -> &str {
        &self.product_name
    }

    /// Stamps this process's explicit AppUserModelID from the app identity so
    /// the taskbar groups windows per app, not per executable. Without it two
    /// apps served by the same exe (e.g. two dev runners for different
    /// projects) collapse into one taskbar button. Must run before the first
    /// window is created — Windows samples the id at window registration.
    pub fn install_taskbar_identity(&self) {
        use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
        use windows::core::PCWSTR;

        // Same disambiguation rule as `autostart_value_name`: an explicit
        // `windows_app_id` is authoritative; the shared default identifier is
        // qualified by product name so distinct products don't collide. AUMIDs
        // must contain no spaces and stay under 128 characters.
        let id = self.autostart_value_name();
        let id: String = id
            .chars()
            .map(|c| if c.is_whitespace() { '.' } else { c })
            .take(127)
            .collect();
        let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
        if let Err(err) = unsafe { SetCurrentProcessExplicitAppUserModelID(PCWSTR(wide.as_ptr())) }
        {
            log::warn!("failed to set process AppUserModelID {id:?}: {err}");
        }
    }

    pub(super) fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    fn resolve_asset_path(&self, path: &str) -> Result<PathBuf, Error> {
        let normalized = normalize_relative_path(path)?;
        Ok(self.asset_dir.join(normalized))
    }

    fn collect_files_recursively<'a>(
        &'a self,
        asset_dir: &str,
    ) -> Vec<Result<AssetFileEntry<'a>, Error>> {
        let root = match self.resolve_asset_path(asset_dir) {
            Ok(path) => path,
            Err(err) => return vec![Err(err)],
        };
        let base = self.asset_dir.clone();
        let mut out = Vec::new();
        collect_asset_files(&base, &root, &mut out);
        out
    }
}

impl NativeHost for Platform {
    fn read_asset<'a>(&'a self, path: &str) -> Result<Box<dyn Read + 'a>, Error> {
        let path = self.resolve_asset_path(path)?;
        let file = File::open(&path).map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                Error::not_found(path.display().to_string())
            } else {
                Error::internal(format!("failed to open asset {}: {err}", path.display()))
            }
        })?;
        Ok(Box::new(file))
    }

    fn asset_dir_iter<'a>(
        &'a self,
        asset_dir: &str,
    ) -> Box<dyn Iterator<Item = Result<AssetFileEntry<'a>, Error>> + 'a> {
        Box::new(self.collect_files_recursively(asset_dir).into_iter())
    }

    fn app_data_dir(&self) -> PathBuf {
        self.data_dir.clone()
    }

    fn app_cache_dir(&self) -> PathBuf {
        self.cache_dir.clone()
    }

    fn get_app_identifier(&self) -> Result<String, Error> {
        Ok(self.app_identifier.clone())
    }

    fn get_system_locale(&self) -> &str {
        crate::traits::app_runtime::first_language(&self.languages)
    }

    fn preferred_languages(&self) -> Vec<String> {
        crate::traits::app_runtime::split_languages(&self.languages)
    }

    fn show_lxapp(&self, request: ShowLxApp) -> Result<(), Error> {
        let ShowLxApp {
            appid,
            title,
            webtag,
            open_mode,
            panel_id,
            ..
        } = request;
        if open_mode == LxAppOpenMode::Sheet {
            return Err(Error::not_supported(
                "presentation: 'sheet' is only supported on mobile hosts".to_string(),
            ));
        }
        // Page webtags are per-instance; the runtime hands us the exact tag
        // instead of a route to reconstruct.
        let webtag = WebTag::from(webtag.as_str());
        if !matches!(open_mode, LxAppOpenMode::Panel) {
            ui_update::sync_windows_ui(&appid);
        }
        surface::show_webtag_window(
            webtag,
            self.product_name.clone(),
            title,
            true,
            open_mode,
            panel_id,
        );
        Ok(())
    }

    fn request_lxapp_main_activation(&self, appid: &str) {
        invoke_windows_lxapp_main_activation_handler(appid);
    }

    fn lxapp_region_moves(&self) -> crate::traits::app_runtime::LxAppRegionMoves {
        let installed = WINDOWS_LXAPP_REGION_MOVE_HANDLER
            .lock()
            .is_ok_and(|slot| slot.is_some());
        if installed {
            crate::traits::app_runtime::LxAppRegionMoves::Shell
        } else {
            crate::traits::app_runtime::LxAppRegionMoves::Unsupported
        }
    }

    fn move_app_region(
        &self,
        appid: &str,
        to: crate::traits::app_runtime::Region,
    ) -> Result<(), Error> {
        let handler = WINDOWS_LXAPP_REGION_MOVE_HANDLER
            .lock()
            .ok()
            .and_then(|slot| slot.clone());
        let (to_main, edge) = match &to {
            crate::traits::app_runtime::Region::Main => (true, ""),
            crate::traits::app_runtime::Region::Aside { edge } => {
                (false, edge.as_deref().unwrap_or(""))
            }
        };
        if handler.is_some_and(|handler| handler(appid, to_main, edge)) {
            Ok(())
        } else {
            Err(Error::internal(format!(
                "the shell could not move lxapp '{appid}' to {to:?}"
            )))
        }
    }

    fn hide_lxapp(&self, appid: String, session_id: u64) -> Result<(), Error> {
        surface::hide_lxapp_window(&appid, session_id);
        invoke_windows_lxapp_hidden_handler(&appid, session_id);
        Ok(())
    }

    fn exit(&self) -> Result<(), Error> {
        request_windows_app_exit();
        Ok(())
    }

    async fn show_notification(
        &self,
        request: &LocalNotificationShow,
    ) -> Result<crate::traits::app_runtime::LocalNotificationStatus, Error> {
        let platform = self.clone();
        let request = request.clone();
        crate::rt::blocking(move || super::notification::show(&platform, &request)).await
    }

    async fn cancel_notification(&self, id: &str) -> Result<(), Error> {
        let platform = self.clone();
        let id = id.to_string();
        crate::rt::blocking(move || super::notification::cancel(&platform, &id)).await
    }

    async fn cancel_all_notifications(&self) -> Result<(), Error> {
        let platform = self.clone();
        crate::rt::blocking(move || super::notification::cancel_all(&platform)).await
    }

    // Tray chrome. The system-tray icon and its menu live in the host SDK
    // (lingxia-windows-sdk), which registers handlers this layer forwards to;
    // no registered handler means no tray.

    fn set_app_badge(&self, text: &str) -> Result<bool, Error> {
        super::badge::set_app_badge(text)
    }

    fn navigate(
        &self,
        appid: String,
        webtag: String,
        animation_type: AnimationType,
    ) -> Result<(), Error> {
        // Page webtags are per-instance; the runtime hands us the exact
        // destination tag instead of a route to reconstruct.
        let webtag = WebTag::from(webtag.as_str());
        ui_update::sync_windows_ui(&appid);
        surface::navigate_webtag_window(webtag, self.product_name.clone(), animation_type);
        Ok(())
    }
}

impl crate::traits::host::Host for Platform {
    type Desktop = Platform;
    type Handheld = crate::traits::host::Absent;
    type Installer = Platform;

    fn desktop(&self) -> Option<&Self::Desktop> {
        Some(self)
    }

    fn handheld(&self) -> Option<&Self::Handheld> {
        None
    }

    fn installer(&self) -> Option<&Self::Installer> {
        crate::traits::update::NativeUpdate::self_update_supported(self).then_some(self)
    }
}

impl crate::traits::links::Links for Platform {
    async fn open_url(&self, req: OpenUrlRequest) -> Result<Opened, Error> {
        #[cfg(feature = "dev")]
        if req.target == crate::traits::links::OpenUrlTarget::External
            && let Some(result) = crate::system_answer::try_open_external(&req)
        {
            return result.map(|()| Opened::External);
        }
        // In-app targets (browser tabs) are owned by the registered product
        // shell handler; only unhandled requests reach the OS shell.
        if let Some(opened) = invoke_windows_open_url_handler(&req)? {
            return Ok(opened);
        }
        let url = req.url;
        if req.target == crate::traits::links::OpenUrlTarget::External {
            crate::rt::blocking(move || file::open_url_with_shell(&url)).await?;
        } else {
            file::open_with_shell_detached(&url)?;
        }
        Ok(Opened::External)
    }

    async fn close_tab(&self, tab_id: &str) -> Result<(), Error> {
        if invoke_windows_close_browser_tab_handler(tab_id) {
            Ok(())
        } else {
            Err(Error::not_supported("browser tab".to_string()))
        }
    }

    async fn activate_tab(&self, tab_id: &str) -> Result<(), Error> {
        invoke_windows_activate_browser_tab_handler(tab_id.to_string()).await
    }
}

// Surfaces: the surface's content webview is created by lxapp; the
// presenter shows it as a desktop window and reports closes back to the logic
// layer through the callback the `lingxia` facade registers (see
// surface::set_windows_surface_closed_handler).
impl crate::traits::ui::NativeSurfaces for Platform {
    fn present_layout(
        &self,
        window_id: &str,
        plan: &lingxia_surface::LayoutPresentationPlan,
    ) -> Result<(), Error> {
        surface::present_layout(window_id, plan, &self.product_name)
    }

    fn present_surface(&self, request: crate::traits::ui::SurfaceRequest) -> Result<(), Error> {
        surface::present_surface(request, &self.product_name)
    }

    fn close_surface(&self, app_id: &str, id: &str, reason: &str) -> Result<(), Error> {
        surface::close_surface(app_id, id, reason)
    }

    fn show_surface(&self, app_id: &str, id: &str) -> Result<(), Error> {
        surface::show_surface(app_id, id)
    }

    fn hide_surface(&self, app_id: &str, id: &str) -> Result<(), Error> {
        surface::hide_surface(app_id, id)
    }

    fn ensure_managed_surface_provider(
        &self,
        request: crate::traits::ui::ManagedSurfaceProviderRequest,
    ) -> crate::traits::PlatformFuture {
        surface::ensure_managed_surface_provider(request)
    }

    fn destroy_managed_surface_provider(
        &self,
        request: crate::traits::ui::ManagedSurfaceProviderDestroyRequest,
    ) -> crate::traits::PlatformFuture {
        surface::destroy_managed_surface_provider(request)
    }
}
impl Share for Platform {
    // Stubbed: the Windows share sheet (DataTransferManager) must be obtained
    // through IDataTransferManagerInterop with an owning HWND, and the
    // platform layer deliberately has no access to shell window handles.
    fn share(
        &self,
        request: ShareRequest,
    ) -> impl Future<Output = Result<ShareOutcome, Error>> + Send {
        #[cfg(feature = "dev")]
        let answered = crate::system_answer::try_share(&request);
        #[cfg(not(feature = "dev"))]
        let answered = {
            let _ = request;
            None
        };
        async move { answered.unwrap_or_else(|| not_supported("share")) }
    }
}

impl NativeStreamDecoders for Platform {
    // Stubbed: requires a Media Foundation decode pipeline; see bind_player.
    fn create_stream_decoder(
        &self,
        _component_id: &str,
    ) -> Result<Box<dyn VideoStreamDecoderHandle>, Error> {
        not_supported("create_stream_decoder")
    }
}

fn normalize_relative_path(path: &str) -> Result<PathBuf, Error> {
    let mut out = PathBuf::new();
    for component in Path::new(path.trim_start_matches(['/', '\\'])).components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) | Component::ParentDir => {
                return Err(Error::invalid_arg(format!(
                    "asset path must be relative and stay inside assets: {path}"
                )));
            }
        }
    }
    Ok(out)
}

fn collect_asset_files<'a>(
    base: &Path,
    dir: &Path,
    out: &mut Vec<Result<AssetFileEntry<'a>, Error>>,
) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) => {
            out.push(Err(Error::internal(format!(
                "failed to read asset directory {}: {err}",
                dir.display()
            ))));
            return;
        }
    };

    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) => {
                out.push(Err(Error::internal(format!(
                    "failed to read asset directory entry: {err}"
                ))));
                continue;
            }
        };
        let path = entry.path();
        if path.is_dir() {
            collect_asset_files(base, &path, out);
            continue;
        }
        if !path.is_file() {
            continue;
        }
        let relative = path
            .strip_prefix(base)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        match File::open(&path) {
            Ok(file) => out.push(Ok(AssetFileEntry {
                path: relative,
                reader: Box::new(file),
            })),
            Err(err) => out.push(Err(Error::internal(format!(
                "failed to open asset {}: {err}",
                path.display()
            )))),
        }
    }
}

/// An explicit state root, when `LINGXIA_STATE_ROOT` is set. This isolates a
/// process's data/cache from the default per-product location — the dev runner
/// sets it per lxapp so two runners (different projects) don't collide on the
/// single per-product metadata database (redb takes an exclusive file lock) or
/// the shared WebView2 profile, which is what blocks running two at once.
fn state_root_override() -> Option<PathBuf> {
    std::env::var_os("LINGXIA_STATE_ROOT")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
}

fn default_state_root() -> PathBuf {
    state_root_override().unwrap_or_else(|| {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("LingXia")
    })
}

fn local_app_data() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

/// File only a LingXia state root holds: the app registry database under its
/// data dir. Guards the one-time move so an unrelated program's folder that
/// happens to share the product name is never taken.
const LEGACY_STATE_MARKER: &str = "data/lingxia/lxapps.redb";

/// Per-app state root under `base`, keyed by the stable app identity, never
/// the display name, so renaming the product keeps its data. Apps without an
/// explicit `windowsAppId` keep the per-product folder (the shared default id
/// cannot tell them apart). State left at the per-product folder by earlier
/// versions moves once; if it cannot (e.g. files in use), it stays in use.
fn app_state_root(base: &Path, app_identifier: &str, product_name: &str) -> PathBuf {
    let legacy = base.join(product_name);
    if app_identifier == DEFAULT_APP_IDENTIFIER {
        return legacy;
    }
    let root = base.join(app_identifier);
    if root.exists() || legacy == root || !legacy.join(LEGACY_STATE_MARKER).is_file() {
        return root;
    }
    match fs::rename(&legacy, &root) {
        Ok(()) => {
            log::info!(
                "moved app state from {} to {}",
                legacy.display(),
                root.display()
            );
            root
        }
        Err(err) => {
            log::warn!(
                "keeping app state at {}; could not move it to {}: {err}",
                legacy.display(),
                root.display()
            );
            legacy
        }
    }
}

/// Persist registrations against the portable launcher, never its extracted host.
pub(super) fn launch_executable() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let portable = exe.parent().is_some_and(|dir| {
        fs::read_to_string(dir.join(".lingxia-distribution"))
            .ok()
            .as_deref()
            == Some("portable")
    });
    resolve_launch_executable(
        &exe,
        portable,
        std::env::var_os("LINGXIA_PORTABLE_EXECUTABLE")
            .map(PathBuf::from)
            .as_deref(),
    )
}

fn resolve_launch_executable(
    exe: &Path,
    portable: bool,
    launcher: Option<&Path>,
) -> std::io::Result<PathBuf> {
    if !portable {
        return Ok(exe.to_path_buf());
    }
    launcher
        .filter(|path| path.is_absolute() && path.is_file())
        .map(Path::to_path_buf)
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "Portable launcher path is unavailable",
            )
        })
}

fn default_asset_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .map(|dir| dir.join("assets"))
        .unwrap_or_else(|| PathBuf::from("assets"))
}

/// The user's most preferred Windows display language.
pub fn current_locale() -> String {
    crate::traits::app_runtime::first_language(&current_languages()).to_string()
}

/// The user's Windows display languages, `,`-joined, most preferred first; the regional format
/// locale when the list is unavailable.
pub fn current_languages() -> String {
    use windows::Win32::Globalization::{
        GetUserDefaultLocaleName, GetUserPreferredUILanguages, MUI_LANGUAGE_NAME,
    };

    let mut num_languages: u32 = 0;
    let mut buf_len: u32 = 0;
    if unsafe {
        GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut num_languages, None, &mut buf_len)
    }
    .is_ok()
        && buf_len > 1
    {
        let mut buf = vec![0u16; buf_len as usize];
        if unsafe {
            GetUserPreferredUILanguages(
                MUI_LANGUAGE_NAME,
                &mut num_languages,
                Some(windows::core::PWSTR(buf.as_mut_ptr())),
                &mut buf_len,
            )
        }
        .is_ok()
        {
            // A NUL-separated list ending in two NULs.
            let languages: Vec<String> = buf
                .split(|&c| c == 0)
                .filter(|name| !name.is_empty())
                .map(String::from_utf16_lossy)
                .collect();
            if !languages.is_empty() {
                return languages.join(",");
            }
        }
    }

    // LOCALE_NAME_MAX_LENGTH (85); windows 0.62 does not export the constant.
    let mut buffer = [0u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(&mut buffer) };
    if len > 1 {
        // Returned length includes the terminating NUL; the name is already BCP-47.
        String::from_utf16_lossy(&buffer[..len as usize - 1])
    } else {
        "en-US".to_string()
    }
}

#[derive(Debug, Default)]
struct GeneratedAppConfig {
    product_name: Option<String>,
    windows_app_id: Option<String>,
}

impl GeneratedAppConfig {
    fn read_from_assets(asset_dir: &Path) -> Self {
        let Ok(content) = std::fs::read_to_string(asset_dir.join("app.json")) else {
            return Self::default();
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) else {
            return Self::default();
        };
        Self {
            product_name: json
                .get("productName")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string),
            windows_app_id: json
                .get("windowsAppId")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string),
        }
    }
}

fn windows_location_permission(prompt: bool) -> Result<String, Error> {
    use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator, PositionStatus};

    if !prompt {
        let geolocator =
            Geolocator::new().map_err(|err| Error::internal(format!("Geolocator::new: {err}")))?;
        let status = geolocator
            .LocationStatus()
            .map_err(|err| Error::internal(format!("Geolocator::LocationStatus: {err}")))?;
        let word = match status {
            PositionStatus::Disabled => "denied",
            PositionStatus::Ready | PositionStatus::Initializing | PositionStatus::NoData => {
                "granted"
            }
            _ => "default",
        };
        return Ok(word.to_string());
    }

    let status = tokio::runtime::Handle::current().block_on(async {
        let op = Geolocator::RequestAccessAsync()
            .map_err(|err| Error::internal(format!("Geolocator::RequestAccessAsync: {err}")))?;
        op.await
            .map_err(|err| Error::internal(format!("Geolocator::RequestAccessAsync await: {err}")))
    })?;
    let word = match status {
        GeolocationAccessStatus::Allowed => "granted",
        _ => "denied",
    };
    Ok(word.to_string())
}

impl crate::traits::host::DesktopChrome for Platform {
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

    fn autostart_is_enabled(&self) -> Result<bool, Error> {
        let exe = launch_executable()
            .map_err(|err| Error::internal(format!("cannot resolve app executable: {err}")))?;
        // Enabled means the entry points at *this* executable: after a
        // reinstall to a new path the stale entry no longer launches the app,
        // so it must read as disabled (re-enabling then rewrites the path).
        Ok(read_autostart_run_entry(&self.autostart_value_name())
            .is_some_and(|cmd| cmd.eq_ignore_ascii_case(&autostart_command(&exe))))
    }

    async fn show_banner(
        &self,
        request: &DesktopBannerShow,
        source: Option<&crate::traits::app_runtime::DesktopBannerSource>,
    ) -> Result<crate::traits::app_runtime::DesktopBannerPending, Error> {
        let request = request.clone();
        let source = source.cloned();
        crate::rt::blocking(move || crate::desktop::banner::enqueue_show_from(request, source))
            .await
    }

    fn dismiss_banner(&self, id: &str) -> Result<(), Error> {
        crate::desktop::banner::dismiss(id);
        Ok(())
    }

    fn autostart_set_enabled(&self, enabled: bool) -> Result<(), Error> {
        let name = self.autostart_value_name();
        if enabled {
            let exe = launch_executable()
                .map_err(|err| Error::internal(format!("cannot resolve app executable: {err}")))?;
            write_autostart_run_entry(&name, &exe)
        } else {
            remove_autostart_run_entry(&name)
        }
    }

    fn set_tray_badge(&self, _text: &str) -> Result<bool, Error> {
        Err(Error::not_supported("tray badge on Windows".to_string()))
    }

    fn set_tray_menu(
        &self,
        items: &[crate::traits::app_runtime::TrayMenuItem],
    ) -> Result<(), Error> {
        let items_json = &crate::traits::app_runtime::TrayMenuItem::native_json(items);
        if invoke_windows_tray_menu_handler(items_json) {
            Ok(())
        } else {
            Err(Error::not_supported(
                "no Windows tray is installed".to_string(),
            ))
        }
    }

    fn set_shell_sidebar_actions(&self, items: &[ResolvedShellSidebarAction]) -> Result<(), Error> {
        if invoke_windows_sidebar_actions_handler(items) {
            Ok(())
        } else {
            Err(Error::internal(
                "Windows shell rejected resolved sidebar actions".to_string(),
            ))
        }
    }

    fn set_shell_pins(&self, items: &[ShellPin]) -> Result<(), Error> {
        if invoke_windows_shell_pins_handler(items) {
            Ok(())
        } else {
            Err(Error::internal("Windows shell rejected Pins".to_string()))
        }
    }

    fn set_tray_click_intercept(&self, intercept: bool) -> Result<(), Error> {
        if invoke_windows_tray_click_intercept_handler(intercept) {
            Ok(())
        } else {
            Err(Error::not_supported(
                "no Windows tray is installed".to_string(),
            ))
        }
    }

    fn set_control_session_indicator(&self, active: bool) -> Result<(), Error> {
        if active {
            super::control_session_indicator::show(self.get_system_locale());
        } else {
            super::control_session_indicator::hide();
        }
        Ok(())
    }
}

impl Platform {
    // Icon, title and visibility need a native path in the host SDK's tray.
    fn set_tray_icon(&self, icon: &str) -> Result<(), Error> {
        change_windows_tray(WindowsTrayChange::Icon(icon.to_string()))
    }

    fn set_tray_title(&self, text: &str) -> Result<(), Error> {
        change_windows_tray(WindowsTrayChange::Tooltip(text.to_string()))
    }

    fn set_tray_visible(&self, visible: bool) -> Result<(), Error> {
        change_windows_tray(WindowsTrayChange::Visible(visible))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn app_state_is_keyed_by_app_id_and_moves_once_from_the_product_folder() {
        use super::{DEFAULT_APP_IDENTIFIER, LEGACY_STATE_MARKER, app_state_root};

        let base = std::env::temp_dir().join(format!("lingxia-state-root-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let base = base.as_path();
        let marker = |dir: &std::path::Path| {
            let file = dir.join(LEGACY_STATE_MARKER);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"db").unwrap();
        };

        // Fresh install: the app id, whatever the display name.
        assert_eq!(
            app_state_root(base, "com.example.app", "Example"),
            base.join("com.example.app")
        );

        // State from an earlier version moves once, then the old folder is gone.
        marker(&base.join("Old Name"));
        let root = app_state_root(base, "com.example.moved", "Old Name");
        assert_eq!(root, base.join("com.example.moved"));
        assert!(root.join(LEGACY_STATE_MARKER).is_file());
        assert!(!base.join("Old Name").exists());

        // An unrelated folder sharing the product name is never taken.
        std::fs::create_dir_all(base.join("Notes/data")).unwrap();
        assert_eq!(
            app_state_root(base, "com.example.notes", "Notes"),
            base.join("com.example.notes")
        );
        assert!(base.join("Notes/data").is_dir());

        // Existing app-id state wins over a leftover product folder.
        marker(&base.join("Kept"));
        std::fs::create_dir_all(base.join("com.example.kept")).unwrap();
        assert_eq!(
            app_state_root(base, "com.example.kept", "Kept"),
            base.join("com.example.kept")
        );
        assert!(base.join("Kept").exists());

        // Without an explicit app id, apps stay apart by product name.
        assert_eq!(
            app_state_root(base, DEFAULT_APP_IDENTIFIER, "Shared"),
            base.join("Shared")
        );
        std::fs::remove_dir_all(base).unwrap();
    }

    use super::*;

    #[test]
    fn registrations_never_use_extracted_portable_path() {
        let current = std::env::current_exe().unwrap();
        assert_eq!(launch_executable().unwrap(), current);
        let extracted = Path::new("extracted/app.exe");
        assert_eq!(
            resolve_launch_executable(extracted, true, Some(&current)).unwrap(),
            current
        );
        assert!(resolve_launch_executable(extracted, true, None).is_err());
        assert!(
            resolve_launch_executable(extracted, true, Some(Path::new("relative.exe"))).is_err()
        );
        assert_eq!(
            resolve_launch_executable(extracted, false, Some(&current)).unwrap(),
            extracted
        );
    }
}

use crate::traits::capabilities::{
    BadgeCapabilities, Capabilities, DesktopCapabilities, HostCapabilities, Os, PermissionKinds,
    PickerCapabilities,
};

impl HostCapabilities for Platform {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            os: Os::Windows,
            desktop: Some(DesktopCapabilities {
                // The tray lives in the host SDK, which registers it at startup.
                tray: windows_tray_installed(),
                banner: true,
                autostart: true,
                windows: true,
                full_chrome: true,
            }),
            handheld: None,
            // Taskbar overlay only, and it takes a count.
            badge: BadgeCapabilities {
                app_icon: true,
                app_icon_text: false,
                tray: false,
            },
            permissions: PermissionKinds {
                location: true,
                camera: false,
                photos: false,
            },
            pickers: PickerCapabilities {
                directory: true,
                camera: false,
            },
            tabs: crate::traits::capabilities::TabControl::Named,
            presentation: crate::traits::capabilities::PresentationContract {
                runtime_creates_first_page: true,
                runtime_activates_main: crate::traits::capabilities::MainActivation::Always,
                runtime_reports_page_visible: true,
                host_drives_switcher: true,
            },
            pseudo_console: true,
        }
    }
}

use crate::traits::permissions::{PermissionKind, PermissionState, Permissions};

impl Permissions for Platform {
    async fn notification_permission(&self) -> Result<PermissionState, Error> {
        let this = self.clone();
        let word = crate::rt::blocking(move || super::notification::permission(&this)).await?;
        PermissionState::from_native(&word)
    }

    // Windows has no prompt: the Settings toggle is the answer.
    async fn request_notification_permission(&self) -> Result<PermissionState, Error> {
        self.notification_permission().await
    }

    async fn permission(&self, kind: PermissionKind) -> Result<PermissionState, Error> {
        if kind != PermissionKind::Location {
            return Err(Error::not_supported(format!(
                "permission.{}",
                kind.as_str()
            )));
        }
        let word = crate::rt::blocking(|| windows_location_permission(false)).await?;
        PermissionState::from_native(&word)
    }

    async fn request_permission(&self, kind: PermissionKind) -> Result<PermissionState, Error> {
        if kind != PermissionKind::Location {
            return Err(Error::not_supported(format!(
                "permission.{}",
                kind.as_str()
            )));
        }
        let word = crate::rt::blocking(|| windows_location_permission(true)).await?;
        PermissionState::from_native(&word)
    }
}
