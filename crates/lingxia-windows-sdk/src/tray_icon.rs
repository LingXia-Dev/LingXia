//! Windows notification-area tray icon support.
//!
//! The CLI maps `surfaces[].tray` to a `menuBarItem` activator in `ui.json`.
//! This module is the Windows runtime consumer for that activator kind.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use lingxia_platform::WindowsTrayChange;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_STATE, NIF_TIP, NIIF_INFO, NIM_DELETE, NIM_MODIFY,
    NIN_BALLOONUSERCLICK, NIN_SELECT, NINF_KEY, NIS_HIDDEN, NOTIFY_ICON_STATE, NOTIFYICONDATAW,
    NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    self, AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, GetCursorPos, HICON, MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING,
    PostMessageW, RegisterWindowMessageW, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_TOPALIGN, TrackPopupMenu, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CONTEXTMENU, WM_NULL,
    WNDCLASSW,
};
use windows::core::{PCWSTR, w};

const TRAY_CALLBACK_MESSAGE: u32 = WM_APP + 0x5b1;
// Shell_NotifyIconW can dispatch taskbar and display messages while TRAY_STATE is locked.
const TRAY_RESTORE_MESSAGE: u32 = WM_APP + 0x5b2;
const TRAY_REFIT_MESSAGE: u32 = WM_APP + 0x5b3;
const TRAY_ICON_ID: u32 = 1;
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;
const UPDATE_READY_COMMAND: usize = 0x7002;

/// One entry in the JS-registered tray dropdown (`lx.control.tray.menu.replace`). The native
/// menu carries no default items; the developer supplies them (and their
/// click handlers) — mirroring the macOS tray contract.
#[derive(Debug, Clone, Default)]
struct TrayMenuItem {
    separator: bool,
    label: String,
    enabled: bool,
    checked: bool,
}

/// Empty menus get a fallback Quit only for exclusive tray hosts.
static TRAY_MENU: Mutex<Vec<TrayMenuItem>> = Mutex::new(Vec::new());

/// While set, a tray left-click is delivered to JS (`lx.control.tray.onClick`) instead
/// of running the tray's configured surface action.
static TRAY_CLICK_INTERCEPT: AtomicBool = AtomicBool::new(false);

/// Exclusive-tray host has a downloaded update waiting. The window callout
/// cannot be shown; the tray menu + balloon are the prompt.
static UPDATE_READY: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone)]
struct TrayItem {
    surface_id: String,
    app_id: String,
    page: Option<String>,
    query: Option<serde_json::Value>,
    action_kind: String,
    tooltip: String,
    icon_path: Option<PathBuf>,
    window_size: Option<(i32, i32)>,
    tray_root: bool,
}

#[derive(Debug)]
struct TrayState {
    hwnd: isize,
    icon: isize,
    owns_icon: bool,
    /// The pixels the icon and its count are drawn in.
    size: i32,
    count: Option<Count>,
    hidden: bool,
    item: TrayItem,
}

#[derive(Debug)]
struct Count {
    label: String,
    /// The tray's icon with the label on it; 0 when that could not be drawn.
    icon: isize,
}

impl Count {
    fn on(icon: isize, label: String, size: i32) -> Self {
        let icon = crate::tray_badge::icon_with_count(icon, &label, size).unwrap_or(0);
        Self { label, icon }
    }
}

impl Drop for Count {
    fn drop(&mut self) {
        destroy_icon(self.icon);
    }
}

impl TrayState {
    fn data(&self) -> NOTIFYICONDATAW {
        shown_data(
            self.hwnd,
            self.icon,
            self.count.as_ref(),
            &self.item.tooltip,
        )
    }

    /// Draws the icon and its count anew for a screen of another scale. Whether that was needed.
    fn fit(&mut self, size: i32) -> bool {
        if size == self.size {
            return false;
        }
        let Ok((icon, owns_icon)) = load_tray_icon(&self.item, size) else {
            return false;
        };
        if icon == 0 {
            return false;
        }
        let count = (self.count.as_ref()).map(|count| Count::on(icon, count.label.clone(), size));
        if self.owns_icon {
            destroy_icon(self.icon);
        }
        self.icon = icon;
        self.owns_icon = owns_icon;
        self.size = size;
        self.count = count;
        true
    }
}

/// The size the system shows a tray icon in, on the screen that has the taskbar.
fn tray_icon_size() -> i32 {
    use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi};

    unsafe {
        let taskbar = WindowsAndMessaging::FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null());
        let dpi = match taskbar.map(|taskbar| GetDpiForWindow(taskbar)) {
            Ok(dpi) if dpi != 0 => dpi,
            _ => GetDpiForSystem(),
        };
        GetSystemMetricsForDpi(WindowsAndMessaging::SM_CXSMICON, dpi).max(16)
    }
}

/// The count is in the tooltip too: a screen reader reads that, not the picture.
fn shown_data(hwnd: isize, icon: isize, count: Option<&Count>, tooltip: &str) -> NOTIFYICONDATAW {
    let icon = count
        .map(|count| count.icon)
        .filter(|icon| *icon != 0)
        .unwrap_or(icon);
    notify_icon_data(
        hwnd,
        icon,
        &counted_tip(tooltip, count.map(|count| count.label.as_str())),
    )
}

fn counted_tip(tooltip: &str, count: Option<&str>) -> String {
    match count {
        Some(count) => format!("{tooltip} ({count})"),
        None => tooltip.to_string(),
    }
}

static TRAY_STATE: OnceLock<Mutex<Option<TrayState>>> = OnceLock::new();

/// Changes the app made before the icon was up; `None` once they are applied.
static EARLY_CHANGES: Mutex<Option<Vec<WindowsTrayChange>>> = Mutex::new(None);

/// Whether this host declares a tray. From here on changes to it wait for the icon.
pub(crate) fn await_install(asset_dir: &Path) -> bool {
    let item = tray_item_from_ui(asset_dir).ok().flatten();
    let declared = item.is_some();
    if let Some(item) = item.filter(|item| item.tray_root) {
        let _ = POPOVER.set(item);
    }
    if declared {
        *early_changes() = Some(Vec::new());
    }
    declared
}

/// The icon is up, or failed to come: hands on what waited for it, in order.
pub(crate) fn apply_early_changes(asset_dir: &Path) {
    drain_early_changes(|change| {
        if let Err(error) = change_icon(asset_dir, change) {
            log::warn!("a tray change made during the start failed: {error}");
        }
    });
}

fn drain_early_changes(mut apply: impl FnMut(WindowsTrayChange)) {
    loop {
        // Until nothing waits, later changes go behind these.
        let changes = match &mut *early_changes() {
            Some(waiting) if !waiting.is_empty() => std::mem::take(waiting),
            early => {
                *early = None;
                return;
            }
        };
        changes.into_iter().for_each(&mut apply);
    }
}

fn early_changes() -> std::sync::MutexGuard<'static, Option<Vec<WindowsTrayChange>>> {
    EARLY_CHANGES.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn install_from_ui(asset_dir: &Path) -> Result<(), String> {
    let Some(item) = tray_item_from_ui(asset_dir)? else {
        return Ok(());
    };

    uninstall();

    let hwnd = create_tray_window()?;
    let size = tray_icon_size();
    let (icon, owns_icon) = load_tray_icon(&item, size)?;
    if icon == 0 {
        unsafe {
            let _ = DestroyWindow(HWND(hwnd as *mut c_void));
        }
        return Err("no usable tray icon handle".to_string());
    }

    // Registered before the window can hear of it.
    taskbar_created();
    if !add_icon(notify_icon_data(hwnd, icon, &item.tooltip)) {
        unsafe {
            let _ = DestroyWindow(HWND(hwnd as *mut c_void));
        }
        if owns_icon {
            destroy_icon(icon);
        }
        return Err("Shell_NotifyIconW(NIM_ADD) failed".to_string());
    }

    let state = TRAY_STATE.get_or_init(|| Mutex::new(None));
    let mut state = state
        .lock()
        .map_err(|_| "Windows tray icon state is poisoned".to_string())?;
    *state = Some(TrayState {
        hwnd,
        icon,
        owns_icon,
        size,
        count: None,
        hidden: false,
        item,
    });
    Ok(())
}

#[cfg(not(test))]
fn add_icon(mut data: NOTIFYICONDATAW) -> bool {
    use windows::Win32::UI::Shell::{NIM_ADD, NIM_SETVERSION, NOTIFYICON_VERSION_4};

    let added = unsafe { Shell_NotifyIconW(NIM_ADD, &data).as_bool() };
    if added {
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let _ = unsafe { Shell_NotifyIconW(NIM_SETVERSION, &data) };
    }
    added
}

#[cfg(test)]
use tests::add_icon;

/// What the shell sends every window once its taskbar is up again after a restart.
fn taskbar_created() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

/// The new taskbar knows nothing of the icon: it gets it as it was, hidden if it was hidden.
fn restore_icon() {
    let Some(mut state) = TRAY_STATE.get().and_then(|state| state.lock().ok()) else {
        return;
    };
    let Some(state) = state.as_mut() else {
        return;
    };
    let redrawn = state.fit(tray_icon_size());
    let mut data = state.data();
    if state.hidden {
        data.uFlags |= NIF_STATE;
        data.dwStateMask = NIS_HIDDEN;
        data.dwState = NIS_HIDDEN;
    }
    // The shell sends the message after a change of scale too, with the icon still there.
    if !add_icon(data) {
        log::debug!("the taskbar did not take the tray icon again");
        if redrawn {
            let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
        }
    }
}

/// The taskbar's screen may have another scale now.
fn refit_icon() {
    let Some(mut state) = TRAY_STATE.get().and_then(|state| state.lock().ok()) else {
        return;
    };
    if let Some(state) = state.as_mut()
        && state.fit(tray_icon_size())
    {
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &state.data()) };
    }
}

pub(crate) fn uninstall() {
    let Some(state) = TRAY_STATE.get() else {
        return;
    };
    let Ok(mut state) = state.lock() else {
        return;
    };
    let Some(state) = state.take() else {
        return;
    };

    let data = state.data();
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        let _ = DestroyWindow(HWND(state.hwnd as *mut c_void));
    }
    if state.owns_icon {
        destroy_icon(state.icon);
    }
}

pub(crate) fn is_installed() -> bool {
    TRAY_STATE
        .get()
        .and_then(|state| state.lock().ok())
        .and_then(|state| state.as_ref().map(|_| ()))
        .is_some()
}

/// Replace the JS-registered tray dropdown. `items_json` is the array
/// `lx.control.tray.menu.replace` produced: each entry is `{ "separator": true }` or
/// `{ "label", "enabled", "checked" }`. Invoked via the platform tray-menu
/// handler; the menu is rebuilt on demand when the icon is right-clicked.
pub(crate) fn set_menu(items_json: &str) {
    let parsed: Vec<TrayMenuItem> = serde_json::from_str::<Vec<serde_json::Value>>(items_json)
        .unwrap_or_default()
        .into_iter()
        .map(|value| {
            if value
                .get("separator")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
            {
                return TrayMenuItem {
                    separator: true,
                    ..Default::default()
                };
            }
            TrayMenuItem {
                separator: false,
                label: value
                    .get("label")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                enabled: value
                    .get("enabled")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(true),
                checked: value
                    .get("checked")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
            }
        })
        .collect();
    if let Ok(mut menu) = TRAY_MENU.lock() {
        *menu = parsed;
    }
}

/// Apply `lx.control.tray.update` or a count to the installed icon, and answer whether that is in
/// sight. The title is the tooltip.
pub(crate) fn apply_change(
    asset_dir: &Path,
    change: WindowsTrayChange,
) -> Result<bool, lingxia_error::Error> {
    if let Some(waiting) = &mut *early_changes() {
        waiting.push(change);
        return Ok(true);
    }
    change_icon(asset_dir, change)
}

fn change_icon(asset_dir: &Path, change: WindowsTrayChange) -> Result<bool, lingxia_error::Error> {
    use lingxia_error::Error;

    let missing = || match change {
        // Declared, but the system did not take it: the taskbar may show the count.
        WindowsTrayChange::Badge(_) => Ok(false),
        _ => Err(Error::not_supported(
            "no Windows tray is installed".to_string(),
        )),
    };
    let Some(state) = TRAY_STATE.get() else {
        return missing();
    };
    let mut state = state
        .lock()
        .map_err(|_| Error::internal("Windows tray icon state is poisoned".to_string()))?;
    let Some(state) = state.as_mut() else {
        return missing();
    };
    let mut data = state.data();
    match change {
        WindowsTrayChange::Icon(icon) => {
            let path = resolve_asset_path(asset_dir, &icon);
            let size = tray_icon_size();
            let handle = path
                .is_file()
                .then(|| crate::app_icon::create_tray_icon_handle_from_path(&path, size as u32))
                .flatten()
                .ok_or_else(|| Error::not_found(format!("tray icon not found: {icon}")))?;
            let count =
                (state.count.as_ref()).map(|count| Count::on(handle, count.label.clone(), size));
            data = shown_data(state.hwnd, handle, count.as_ref(), &state.item.tooltip);
            if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() } {
                destroy_icon(handle);
                return Err(Error::internal("Failed to set tray icon".to_string()));
            }
            if state.owns_icon {
                destroy_icon(state.icon);
            }
            state.icon = handle;
            state.size = size;
            state.count = count;
            state.owns_icon = true;
            state.item.icon_path = Some(path);
        }
        WindowsTrayChange::Tooltip(text) => {
            let text = if text.is_empty() {
                product_name_tooltip().unwrap_or_default().to_string()
            } else {
                text
            };
            data = shown_data(state.hwnd, state.icon, state.count.as_ref(), &text);
            if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() } {
                return Err(Error::internal("Failed to set tray title".to_string()));
            }
            state.item.tooltip = text;
        }
        WindowsTrayChange::Visible(visible) => {
            data.uFlags = NIF_STATE;
            data.dwStateMask = NIS_HIDDEN;
            data.dwState = if visible {
                NOTIFY_ICON_STATE(0)
            } else {
                NIS_HIDDEN
            };
            if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() } {
                return Err(Error::internal("Failed to set tray visibility".to_string()));
            }
            state.hidden = !visible;
        }
        WindowsTrayChange::Badge(label) => {
            let count = label.map(|label| Count::on(state.icon, label, state.size));
            data = shown_data(state.hwnd, state.icon, count.as_ref(), &state.item.tooltip);
            let taken = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() };
            let drawn = count.as_ref().is_none_or(|count| count.icon != 0);
            state.count = count;
            return Ok(taken && drawn && !state.hidden);
        }
    }
    Ok(!state.hidden)
}

/// Toggle whether a tray left-click is delivered to JS (`lx.control.tray.onClick`)
/// instead of running the tray's configured surface action.
pub(crate) fn set_click_intercept(intercept: bool) {
    TRAY_CLICK_INTERCEPT.store(intercept, Ordering::Relaxed);
}

/// Take the post-download prompt for an exclusive-tray host. Returns `false`
/// when this process is not exclusive, so the window callout can still run.
///
/// Exclusive hosts own the prompt even before `NIM_ADD` succeeds: returning
/// `true` here stops the window callout. The balloon is shown now if the
/// icon is up, or replayed after the tray icon is installed.
pub(crate) fn present_update_ready() -> bool {
    if !crate::window_host::is_exclusive_tray_host() {
        return false;
    }
    UPDATE_READY.store(true, Ordering::Relaxed);
    if is_installed() {
        show_update_balloon();
    }
    true
}

fn show_update_balloon() {
    let Some((hwnd, icon, tooltip)) = current_icon() else {
        return;
    };
    let zh = tray_update_zh();
    let store = lingxia_platform::windows::windows_update_opens_store();
    let title = if store {
        if zh {
            "有可用更新"
        } else {
            "Update available"
        }
    } else if zh {
        "更新已就绪"
    } else {
        "Update ready"
    };
    let body = if store {
        if zh {
            "从托盘菜单打开商店以更新。"
        } else {
            "Open the store from the tray menu to update."
        }
    } else if zh {
        "从托盘菜单重启以安装。"
    } else {
        "Restart from the tray menu to install."
    };
    let tip = if store {
        if zh {
            format!("{tooltip} — 有可用更新")
        } else {
            format!("{tooltip} — update available")
        }
    } else if zh {
        format!("{tooltip} — 更新已就绪")
    } else {
        format!("{tooltip} — update ready")
    };
    let mut data = notify_icon_data(hwnd, icon, &tip);
    data.uFlags |= NIF_INFO;
    data.dwInfoFlags = NIIF_INFO;
    write_tray_tip_sized(&mut data.szInfoTitle, title);
    write_tray_tip_sized(&mut data.szInfo, body);
    let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
}

fn current_icon() -> Option<(isize, isize, String)> {
    let state = TRAY_STATE.get()?.lock().ok()?;
    let state = state.as_ref()?;
    let count = state.count.as_ref().map(|count| count.label.as_str());
    let tooltip = counted_tip(&state.item.tooltip, count);
    Some((state.hwnd, state.data().hIcon.0 as isize, tooltip))
}

fn write_tray_tip_sized<const N: usize>(target: &mut [u16; N], text: &str) {
    target.fill(0);
    let max_len = target.len().saturating_sub(1);
    for (slot, ch) in target.iter_mut().take(max_len).zip(text.encode_utf16()) {
        *slot = ch;
    }
}

fn tray_item_from_ui(asset_dir: &Path) -> Result<Option<TrayItem>, String> {
    let ui_path = asset_dir.join("ui.json");
    let text = std::fs::read_to_string(&ui_path)
        .map_err(|err| format!("failed to read {}: {err}", ui_path.display()))?;
    let ui: serde_json::Value = serde_json::from_str(&text)
        .map_err(|err| format!("failed to parse {}: {err}", ui_path.display()))?;

    let Some(activators) = ui.get("activators").and_then(serde_json::Value::as_array) else {
        return Ok(None);
    };

    for activator in activators {
        if activator.get("kind").and_then(serde_json::Value::as_str) != Some("menuBarItem") {
            continue;
        }
        let Some(action) = activator
            .get("action")
            .and_then(serde_json::Value::as_object)
        else {
            continue;
        };
        let Some(surface_id) = action
            .get("surface")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            continue;
        };
        // Menu / left-click events route to the lxapp backing the tray's
        // surface. Resolve it from `surfaces[].content.appId`, falling back to
        // the surface id (they coincide for a single-app tray surface).
        let target = resolve_surface_lxapp_target(&ui, surface_id);
        let app_id = target
            .as_ref()
            .map(|target| target.app_id.clone())
            .unwrap_or_else(|| surface_id.to_string());
        let action_kind = action
            .get("kind")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("toggleSurface");
        let icon_path = activator
            .get("icon")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| resolve_asset_path(asset_dir, value));
        let tooltip = activator
            .get("label")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .or(product_name_tooltip())
            .unwrap_or(surface_id)
            .to_string();
        let window_size = surface_window_size(&ui, surface_id);

        return Ok(Some(TrayItem {
            surface_id: surface_id.to_string(),
            app_id,
            page: target.as_ref().and_then(|target| target.page.clone()),
            query: target.and_then(|target| target.query),
            action_kind: action_kind.to_string(),
            tooltip,
            icon_path,
            window_size,
            tray_root: is_tray_root(&ui, surface_id),
        }));
    }

    Ok(None)
}

#[derive(Debug, Clone, PartialEq)]
struct SurfaceLxappTarget {
    app_id: String,
    page: Option<String>,
    query: Option<serde_json::Value>,
}

/// Resolve the lxapp target that backs `surface_id` from `ui.surfaces[].content`.
fn resolve_surface_lxapp_target(
    ui: &serde_json::Value,
    surface_id: &str,
) -> Option<SurfaceLxappTarget> {
    let content = ui
        .get("surfaces")
        .and_then(serde_json::Value::as_array)?
        .iter()
        .find(|surface| surface.get("id").and_then(serde_json::Value::as_str) == Some(surface_id))
        .and_then(|surface| surface.get("content"))
        .and_then(serde_json::Value::as_object)?;
    let app_id = content
        .get("appId")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)?;
    let page = content
        .get("page")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let query = content.get("query").cloned();
    Some(SurfaceLxappTarget {
        app_id,
        page,
        query,
    })
}

fn product_name_tooltip() -> Option<&'static str> {
    #[cfg(feature = "shell-chrome")]
    {
        lingxia_host_config::product_name()
            .map(str::trim)
            .filter(|value| !value.is_empty())
    }
    #[cfg(not(feature = "shell-chrome"))]
    {
        None
    }
}

fn is_tray_root(ui: &serde_json::Value, id: &str) -> bool {
    ui["launch"]["initialSurface"] == id
        && ui["surfaces"].as_array().is_some_and(|surfaces| {
            surfaces
                .iter()
                .any(|surface| surface["id"] == id && surface["role"] == "float")
        })
}

fn surface_window_size(ui: &serde_json::Value, surface_id: &str) -> Option<(i32, i32)> {
    let size = ui
        .get("surfaces")
        .and_then(serde_json::Value::as_array)?
        .iter()
        .find(|surface| surface.get("id").and_then(serde_json::Value::as_str) == Some(surface_id))?
        .get("size")?;
    let width = size.get("width").and_then(serde_json::Value::as_i64)? as i32;
    let height = size.get("height").and_then(serde_json::Value::as_i64)? as i32;
    if width > 0 && height > 0 {
        Some((width, height))
    } else {
        None
    }
}

fn resolve_asset_path(asset_dir: &Path, value: &str) -> PathBuf {
    let path = PathBuf::from(value);
    if path.is_absolute() {
        path
    } else {
        asset_dir.join(path)
    }
}

fn create_tray_window() -> Result<isize, String> {
    let class_name = tray_window_class();
    let hinstance = unsafe { GetModuleHandleW(None) }
        .map(|module| windows::Win32::Foundation::HINSTANCE(module.0))
        .unwrap_or_default();
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            w!(""),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance),
            None,
        )
    }
    .map_err(|err| format!("failed to create tray window: {err}"))?;
    Ok(hwnd.0 as isize)
}

fn tray_window_class() -> PCWSTR {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(|| {
        let class = WNDCLASSW {
            lpfnWndProc: Some(tray_window_proc),
            hInstance: unsafe { GetModuleHandleW(None) }
                .map(|module| windows::Win32::Foundation::HINSTANCE(module.0))
                .unwrap_or_default(),
            lpszClassName: w!("LingXiaTrayIconHost"),
            ..Default::default()
        };
        unsafe {
            WindowsAndMessaging::RegisterClassW(&class);
        }
    });
    w!("LingXiaTrayIconHost")
}

fn load_tray_icon(item: &TrayItem, size: i32) -> Result<(isize, bool), String> {
    if let Some(path) = item.icon_path.as_ref()
        && path.is_file()
        && let Some(icon) = crate::app_icon::create_tray_icon_handle_from_path(path, size as u32)
    {
        return Ok((icon, true));
    }
    if let Some(path) = crate::app_icon::current_app_icon_path()
        && path.is_file()
        && let Some(icon) = crate::app_icon::create_tray_icon_handle_from_path(&path, size as u32)
    {
        return Ok((icon, true));
    }
    Ok((
        crate::app_icon::current_large_icon_handle().unwrap_or(0),
        false,
    ))
}

fn notify_icon_data(hwnd: isize, icon: isize, tooltip: &str) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: HWND(hwnd as *mut c_void),
        uID: TRAY_ICON_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: TRAY_CALLBACK_MESSAGE,
        hIcon: HICON(icon as *mut c_void),
        ..Default::default()
    };
    write_tray_tip(&mut data.szTip, tooltip);
    data
}

fn write_tray_tip(target: &mut [u16; 128], tooltip: &str) {
    let max_len = target.len().saturating_sub(1);
    for (slot, ch) in target.iter_mut().take(max_len).zip(tooltip.encode_utf16()) {
        *slot = ch;
    }
}

unsafe extern "system" fn tray_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == taskbar_created() {
        let _ = unsafe { PostMessageW(Some(hwnd), TRAY_RESTORE_MESSAGE, WPARAM(0), LPARAM(0)) };
        return LRESULT(0);
    }
    if message == TRAY_RESTORE_MESSAGE {
        restore_icon();
        return LRESULT(0);
    }
    if matches!(
        message,
        WindowsAndMessaging::WM_DPICHANGED | WindowsAndMessaging::WM_DISPLAYCHANGE
    ) {
        let _ = unsafe { PostMessageW(Some(hwnd), TRAY_REFIT_MESSAGE, WPARAM(0), LPARAM(0)) };
        return LRESULT(0);
    }
    if message == TRAY_REFIT_MESSAGE {
        refit_icon();
        return LRESULT(0);
    }
    if message == TRAY_CALLBACK_MESSAGE {
        let notification = (lparam.0 as u32) & 0xffff;
        let now = unsafe { WindowsAndMessaging::GetMessageTime() } as u32;
        if let Some(act) = tray_act(notification, now, &LAST_KEY) {
            act(hwnd);
            return LRESULT(0);
        }
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// When Enter or Space last chose the icon, in message time.
static LAST_KEY: Mutex<Option<u32>> = Mutex::new(None);

/// Enter reports its choice twice. Counted from the last report, so a held key acts once.
const KEY_REPEAT_MS: u32 = 200;

/// Version 4 reports a click twice: the raw mouse message, then the selection or menu request
/// it means. Only the second counts.
fn tray_act(notification: u32, now: u32, last_key: &Mutex<Option<u32>>) -> Option<fn(HWND)> {
    match notification {
        NIN_SELECT => Some(|_| activate_tray_item()),
        NIN_KEYSELECT => {
            let last = last_key
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .replace(now);
            let repeats = last.is_some_and(|last| now.wrapping_sub(last) < KEY_REPEAT_MS);
            (!repeats).then_some(|_| activate_tray_item())
        }
        NIN_BALLOONUSERCLICK => Some(|_| open_pending_update_card()),
        WM_CONTEXTMENU => Some(show_tray_menu),
        _ => None,
    }
}

fn activate_tray_item() {
    let Some(item) = current_item() else {
        return;
    };
    crate::window_host::user_acted_outside();
    // While a JS `lx.control.tray.onClick` handler is registered, the left-click is the
    // app's to handle: deliver it to that app and suppress the surface action.
    if TRAY_CLICK_INTERCEPT.load(Ordering::Relaxed) {
        lxapp::publish_app_event(&item.app_id, "lx.host.tray.click", None);
        return;
    }
    if !activate_tray_surface(&item) {
        log::warn!(
            "Windows tray activator could not handle {} for surface {}",
            item.action_kind,
            item.surface_id
        );
    }
}

fn activate_tray_surface(item: &TrayItem) -> bool {
    if item.tray_root {
        return toggle_runtime_tray_window(item);
    }
    #[cfg(feature = "browser-shell")]
    {
        crate::shell::handle_menu_bar_surface_action(
            &item.surface_id,
            &item.action_kind,
            item.page.as_deref(),
            item.query.as_ref(),
        )
    }
    #[cfg(not(feature = "browser-shell"))]
    {
        toggle_runtime_tray_window(item)
    }
}

static POPOVER: OnceLock<TrayItem> = OnceLock::new();

pub(crate) fn popover_app_id() -> Option<&'static str> {
    POPOVER.get().map(|item| item.app_id.as_str())
}

impl TrayItem {
    fn popover_size_for(&self, appid: &str) -> Option<(i32, i32)> {
        (self.tray_root && self.app_id == appid).then_some(self.window_size.unwrap_or((360, 420)))
    }
}

fn has_main(app: &lxapp::LxApp) -> bool {
    app.surface_switcher_snapshot().items.iter().any(|item| {
        matches!(&item.content, lingxia_surface::SwitcherContentKind::Lxapp { app_id } if app_id == &app.appid)
    })
}

pub(crate) fn owns_popover(appid: &str) -> bool {
    POPOVER
        .get()
        .and_then(|item| item.popover_size_for(appid))
        .is_some()
        && !lxapp::try_get(appid).is_some_and(|app| has_main(&app))
}

#[derive(Default)]
struct Popover {
    pending: bool,
    ready: Option<(isize, String)>,
}

impl Popover {
    fn request(&mut self, action: &str, visible: bool) {
        self.pending = match action {
            "closeSurface" => false,
            "toggleSurface" => !visible && !self.pending,
            _ => true,
        };
    }

    fn take_show(&mut self, window: isize, current: &str) -> bool {
        self.ready
            .as_ref()
            .is_some_and(|(hwnd, page)| *hwnd == window && page == current)
            && std::mem::take(&mut self.pending)
    }
}

static PRESENTATION: std::sync::LazyLock<Mutex<Popover>> =
    std::sync::LazyLock::new(Default::default);

/// The native parent exists before the controller has been attached and laid out.
pub(crate) fn popover_ready(window: isize, page: &str) {
    PRESENTATION.lock().unwrap().ready = Some((window, page.into()));
    show_if_ready();
}

fn show_if_ready() {
    if !PRESENTATION.lock().unwrap().pending {
        return;
    }
    if let Some(window) = crate::window_host::tray_popover_window_handle() {
        crate::window_host::post_to_window_thread(
            window,
            Box::new(move || {
                let Some(app) = POPOVER.get().and_then(|item| lxapp::try_get(&item.app_id)) else {
                    return;
                };
                let Ok(page) = app.current_page() else { return };
                if has_main(&app) {
                    return;
                }
                let Some(frame) = popover_frame_at_icon() else {
                    return;
                };
                let show = PRESENTATION
                    .lock()
                    .unwrap()
                    .take_show(window, page.webtag().key());
                if show {
                    crate::window_host::show_popover_at_icon(window, frame);
                }
            }),
        );
    }
}

fn request_popover(action: &str) -> bool {
    if let Some(app) = POPOVER.get().and_then(|item| lxapp::try_get(&item.app_id))
        && has_main(&app)
    {
        *PRESENTATION.lock().unwrap() = Popover::default();
        crate::window_host::hide_exclusive_tray_popover();
        if action != "closeSurface" {
            app.activate_main();
        }
        return true;
    }
    // The open at launch may have failed, or the lxapp was closed since.
    if action != "closeSurface"
        && let Some(appid) = popover_app_id()
        && !lxapp::try_get(appid).is_some_and(|app| app.is_opened())
    {
        request_panel("openSurface");
        if let Err(error) = super::open_home_app_target(appid, None, None) {
            *PRESENTATION.lock().unwrap() = Popover::default();
            log::error!("Failed to open tray app {appid}: {error}");
            return false;
        }
        return true;
    }
    request_panel(action)
}

// A restore can itself be answering the tray click that activated a main.
pub(crate) fn restore_popover(appid: &str) -> bool {
    owns_popover(appid) && request_panel("openSurface")
}

fn request_panel(action: &str) -> bool {
    let visible = crate::window_host::tray_popover_window_handle()
        .filter(|window| crate::window_host::host_window_is_visible(*window));
    PRESENTATION
        .lock()
        .unwrap()
        .request(action, visible.is_some());
    if let Some(window) = visible
        && matches!(action, "toggleSurface" | "closeSurface")
    {
        return crate::window_host::hide_host_window(window);
    }
    show_if_ready();
    true
}

fn toggle_runtime_tray_window(item: &TrayItem) -> bool {
    if item.tray_root {
        return request_popover(&item.action_kind);
    }
    if let Some(window) = crate::window_host::primary_host_window_handle() {
        if item.action_kind == "closeSurface"
            || item.action_kind == "toggleSurface"
                && crate::window_host::host_window_is_visible(window)
        {
            return crate::window_host::hide_host_window(window);
        }
        return crate::window_host::restore_and_focus_host_window(window);
    }
    if item.action_kind == "closeSurface" {
        return true;
    }
    match super::open_home_app_target(&item.app_id, item.page.as_deref(), item.query.as_ref()) {
        Ok(()) => true,
        Err(error) => {
            log::warn!("Windows tray could not open {}: {error}", item.app_id);
            false
        }
    }
}

const DEFAULT_QUIT_COMMAND: usize = 0x7001;

fn tray_update_zh() -> bool {
    lingxia_platform::windows::current_locale()
        .to_ascii_lowercase()
        .starts_with("zh")
}

fn update_ready_menu_label() -> &'static str {
    if lingxia_platform::windows::windows_update_opens_store() {
        if tray_update_zh() {
            "打开商店更新"
        } else {
            "Open store to update"
        }
    } else if tray_update_zh() {
        "立即重启并更新"
    } else {
        "Restart to update"
    }
}

fn open_pending_update_card() {
    lingxia_platform::windows::open_windows_update_ready_prompt();
}

fn show_tray_menu(hwnd: HWND) {
    // A context menu replaces the flyout; leave only one surface up.
    crate::window_host::hide_exclusive_tray_popover();
    // JS `lx.control.tray.menu.replace` owns the dropdown when the app registered one.
    // Exclusive tray hosts still need a way out: an empty menu gets Quit.
    let items = TRAY_MENU
        .lock()
        .map(|menu| menu.clone())
        .unwrap_or_default();
    let default_quit = items.is_empty();
    if default_quit && !crate::window_host::is_exclusive_tray_host() {
        return;
    }
    let Some(item) = current_item() else {
        return;
    };

    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        if UPDATE_READY.load(Ordering::Relaxed) {
            let label = to_wide(update_ready_menu_label());
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                UPDATE_READY_COMMAND,
                PCWSTR(label.as_ptr()),
            );
            if !items.is_empty() || default_quit {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            }
        }
        for (index, entry) in items.iter().enumerate() {
            if entry.separator {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                continue;
            }
            // Command id is the 1-based JS array index so the selection maps
            // back to the handler registered at `lx.control.tray.menu:{index}`.
            // AppendMenuW copies the label, so a local buffer is fine.
            let mut flags = MF_STRING;
            if entry.checked {
                flags |= MF_CHECKED;
            }
            if !entry.enabled {
                flags |= MF_GRAYED;
            }
            let label = to_wide(&entry.label);
            let _ = AppendMenuW(menu, flags, index + 1, PCWSTR(label.as_ptr()));
        }
        if default_quit {
            let label = to_wide("Quit");
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                DEFAULT_QUIT_COMMAND,
                PCWSTR(label.as_ptr()),
            );
        }

        let mut point = POINT::default();
        if GetCursorPos(&mut point).is_err() {
            let _ = DestroyMenu(menu);
            return;
        }
        crate::menu_opening();
        let _ = SetForegroundWindow(hwnd);
        let selected = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_TOPALIGN,
            point.x,
            point.y,
            None,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));

        let command = selected.0 as usize;
        if default_quit && command == DEFAULT_QUIT_COMMAND {
            #[cfg(feature = "runtime")]
            {
                let _ = lingxia::app::exit();
            }
            return;
        }
        if command == UPDATE_READY_COMMAND {
            open_pending_update_card();
            return;
        }
        if command >= 1 && command != DEFAULT_QUIT_COMMAND {
            crate::window_host::user_acted_outside();
            // Deliver to the owning app's handler for that menu index.
            let event = format!("lx.host.tray.menu:{}", command - 1);
            lxapp::publish_app_event(&item.app_id, &event, None);
        }
    }
}

pub(crate) fn popover_frame_at_icon() -> Option<(i32, i32, i32, i32)> {
    let anchor = icon_screen_rect().or_else(cursor_anchor_rect)?;
    let item = POPOVER.get()?;
    let size = item.popover_size_for(&item.app_id)?;
    let monitor = unsafe { MonitorFromRect(&anchor, MONITOR_DEFAULTTONEAREST) };
    let work = work_area_for_rect(anchor)?;
    Some(frame_at_icon(
        anchor,
        work,
        crate::window_host::monitor_dpi(monitor),
        size,
    ))
}

fn frame_at_icon(anchor: RECT, work: RECT, dpi: u32, size: (i32, i32)) -> (i32, i32, i32, i32) {
    let pixels = |n| (f64::from(n) * f64::from(dpi) / 96.).round() as i32;
    let (width, height) = fit_popover_size(work, pixels(size.0), pixels(size.1));
    let (x, y) = popover_origin(anchor, work, width, height, pixels(8));
    (x, y, width, height)
}

/// Place and show the exclusive-tray flyout next to the notify icon.
pub(crate) fn show_tray_popover() -> bool {
    if POPOVER.get().is_some() {
        return request_popover("openSurface");
    }
    if !crate::window_host::is_exclusive_tray_host() {
        return false;
    }
    let Some(mut item) = current_item() else {
        return false;
    };
    item.action_kind = "openSurface".into();
    toggle_runtime_tray_window(&item)
}

/// True when the cursor is on (or a few pixels around) the notify icon.
/// The pad covers DPI rounding so a tray click is not treated as click-outside.
pub(crate) fn cursor_over_icon() -> bool {
    let Some(rect) = icon_screen_rect() else {
        return false;
    };
    let mut point = POINT::default();
    if unsafe { GetCursorPos(&mut point) }.is_err() {
        return false;
    }
    point_in_padded_rect(point, rect, 4)
}

fn point_in_padded_rect(point: POINT, rect: RECT, pad: i32) -> bool {
    point.x >= rect.left - pad
        && point.x < rect.right + pad
        && point.y >= rect.top - pad
        && point.y < rect.bottom + pad
}

fn icon_screen_rect() -> Option<RECT> {
    let hwnd = current_tray_hwnd()?;
    let ident = NOTIFYICONIDENTIFIER {
        cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: HWND(hwnd as *mut c_void),
        uID: TRAY_ICON_ID,
        guidItem: windows::core::GUID::default(),
    };
    let rect = unsafe { Shell_NotifyIconGetRect(&ident).ok()? };
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return None;
    }
    Some(rect)
}

fn cursor_anchor_rect() -> Option<RECT> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point).ok()? };
    Some(RECT {
        left: point.x - 8,
        top: point.y - 8,
        right: point.x + 8,
        bottom: point.y + 8,
    })
}

fn current_tray_hwnd() -> Option<isize> {
    TRAY_STATE
        .get()
        .and_then(|state| state.lock().ok())
        .and_then(|state| state.as_ref().map(|state| state.hwnd))
}

pub(crate) fn fit_popover_size(work: RECT, width: i32, height: i32) -> (i32, i32) {
    (
        width.min((work.right - work.left).max(1)).max(1),
        height.min((work.bottom - work.top).max(1)).max(1),
    )
}

/// Place a popover next to `anchor` (the tray icon), clamped to that
/// monitor's work area — the same rule Steam / Discord / Clash use.
pub(crate) fn popover_origin(
    anchor: RECT,
    work: RECT,
    width: i32,
    height: i32,
    gap: i32,
) -> (i32, i32) {
    let space_above = anchor.top - work.top;
    let space_below = work.bottom - anchor.bottom;
    let y = if space_above >= height + gap || space_above >= space_below {
        anchor.top - height - gap
    } else {
        anchor.bottom + gap
    };
    let icon_width = (anchor.right - anchor.left).max(1);
    let x = anchor.left + (icon_width - width) / 2;
    let max_x = (work.right - width).max(work.left);
    let max_y = (work.bottom - height).max(work.top);
    (x.clamp(work.left, max_x), y.clamp(work.top, max_y))
}

pub(crate) fn work_area_for_rect(rect: RECT) -> Option<RECT> {
    let monitor = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(monitor, &mut info).as_bool() } {
        return None;
    }
    Some(info.rcWork)
}

fn current_item() -> Option<TrayItem> {
    TRAY_STATE
        .get()
        .and_then(|state| state.lock().ok())
        .and_then(|state| state.as_ref().map(|state| state.item.clone()))
}

fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn destroy_icon(handle: isize) {
    if handle == 0 {
        return;
    }
    unsafe {
        let _ = WindowsAndMessaging::DestroyIcon(HICON(handle as *mut c_void));
    }
}

#[cfg(test)]
mod tests {
    use super::{
        SurfaceLxappTarget, WindowsTrayChange, apply_change, await_install, drain_early_changes,
        resolve_surface_lxapp_target,
    };
    use serde_json::json;
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
    use windows::Win32::UI::Shell::{NIF_STATE, NIS_HIDDEN, NOTIFYICONDATAW};
    use windows::Win32::UI::WindowsAndMessaging::{
        DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SendMessageW,
    };

    /// Held by the tests that look at the one tray of the process.
    static TRAY: std::sync::Mutex<()> = std::sync::Mutex::new(());
    static ADDED: std::sync::Mutex<Vec<(isize, String, bool)>> = std::sync::Mutex::new(Vec::new());

    pub(super) fn add_icon(data: NOTIFYICONDATAW) -> bool {
        let tip = String::from_utf16_lossy(&data.szTip);
        let hidden = data.uFlags.contains(NIF_STATE) && data.dwState == NIS_HIDDEN;
        ADDED.lock().unwrap().push((
            data.hWnd.0 as isize,
            tip.trim_end_matches('\0').to_string(),
            hidden,
        ));
        true
    }

    #[test]
    fn a_new_taskbar_gets_the_icon_back_as_it_was() {
        let _tray = TRAY.lock().unwrap_or_else(|e| e.into_inner());
        let hwnd = super::create_tray_window().unwrap();
        let window = HWND(hwnd as *mut _);
        let put = |label: Option<&str>, hidden| {
            let state = super::TrayState {
                hwnd,
                icon: 0,
                owns_icon: false,
                size: super::tray_icon_size(),
                count: label.map(|label| super::Count {
                    label: label.into(),
                    icon: 0,
                }),
                hidden,
                item: super::TrayItem {
                    surface_id: "main".into(),
                    app_id: "main".into(),
                    page: None,
                    query: None,
                    action_kind: "toggleSurface".into(),
                    tooltip: "App".into(),
                    icon_path: None,
                    window_size: None,
                    tray_root: false,
                },
            };
            *(super::TRAY_STATE.get_or_init(Default::default).lock()).unwrap() = Some(state);
        };
        let taskbar_restarts = || unsafe {
            SendMessageW(
                window,
                super::taskbar_created(),
                Some(WPARAM(0)),
                Some(LPARAM(0)),
            );
            let mut message = MSG::default();
            while PeekMessageW(&mut message, Some(window), 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
            std::mem::take(&mut *ADDED.lock().unwrap())
        };
        put(Some("3"), false);
        assert_eq!(taskbar_restarts(), [(hwnd, "App (3)".to_string(), false)]);
        put(None, true);
        assert_eq!(taskbar_restarts(), [(hwnd, "App".to_string(), true)]);
        *(super::TRAY_STATE.get().unwrap().lock()).unwrap() = None;
        assert_eq!(taskbar_restarts(), []);
        let _ = unsafe { DestroyWindow(window) };
    }

    #[test]
    fn a_screen_of_another_scale_gets_the_icon_and_its_count_in_its_size() {
        let path = std::env::temp_dir().join(format!("lingxia-tray-{}.png", std::process::id()));
        let blue = image::Rgba([20, 40, 220, 255]);
        image::RgbaImage::from_pixel(64, 64, blue)
            .save(&path)
            .unwrap();
        let mut state = super::TrayState {
            hwnd: 0,
            icon: 0,
            owns_icon: false,
            size: 0,
            count: Some(super::Count {
                label: "99+".into(),
                icon: 0,
            }),
            hidden: false,
            item: super::TrayItem {
                surface_id: "main".into(),
                app_id: "main".into(),
                page: None,
                query: None,
                action_kind: "toggleSurface".into(),
                tooltip: "App".into(),
                icon_path: Some(path.clone()),
                window_size: None,
                tray_root: false,
            },
        };
        for size in [16, 24] {
            assert!(state.fit(size));
            for icon in [state.icon, state.count.as_ref().unwrap().icon] {
                let drawn = crate::tray_badge::icon_image(icon).unwrap();
                assert_eq!(drawn.dimensions(), (size as u32, size as u32));
            }
            assert!(!state.fit(size), "it has that size");
        }
        super::destroy_icon(state.icon);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn only_the_launch_float_owns_the_popover() {
        let mut ui = json!({
            "launch":{"initialSurface":"flyout", "openOnLaunch":false},
            "surfaces":[{"id":"flyout","role":"float"},{"id":"other","role":"float"}]
        });
        assert!(super::is_tray_root(&ui, "flyout"));
        assert!(!super::is_tray_root(&ui, "other"));
        ui["surfaces"][0]["role"] = json!("main");
        assert!(!super::is_tray_root(&ui, "flyout"));
    }

    #[test]
    fn only_the_tray_app_gets_the_popover_size() {
        let mut item = super::TrayItem {
            surface_id: "float".into(),
            app_id: "owner".into(),
            page: None,
            query: None,
            action_kind: "toggleSurface".into(),
            tooltip: String::new(),
            icon_path: None,
            window_size: Some((320, 420)),
            tray_root: true,
        };
        assert_eq!(item.popover_size_for("guest"), None);
        assert_eq!(item.popover_size_for("owner"), Some((320, 420)));
        assert_eq!(item.popover_size_for("guest"), None);
        item.tray_root = false;
        assert_eq!(item.popover_size_for("owner"), None);
    }

    #[test]
    fn one_press_on_the_icon_acts_once() {
        use super::{NIN_KEYSELECT, NIN_SELECT, WM_CONTEXTMENU, WindowsAndMessaging as wm};
        let last = std::sync::Mutex::new(None);
        let acts = |sent: &[u32], now: u32| {
            let act = |&n: &u32| super::tray_act(n, now, &last).is_some();
            sent.iter().filter(|n| act(n)).count()
        };
        let left = [wm::WM_LBUTTONDOWN, wm::WM_LBUTTONUP, NIN_SELECT];
        let right = [wm::WM_RBUTTONDOWN, wm::WM_RBUTTONUP, WM_CONTEXTMENU];
        let enter = [NIN_KEYSELECT, NIN_KEYSELECT];
        assert_eq!(acts(&left, 0), 1);
        assert_eq!(acts(&left, 1), 1, "a second click is the user's");
        assert_eq!(acts(&right, 2), 1);
        assert_eq!(acts(&enter, u32::MAX - 10), 1);
        assert_eq!(acts(&enter, 100), 0, "the key is still held");
        assert_eq!(acts(&enter, 400), 1);
    }

    #[test]
    fn clicks_wait_for_the_current_page_and_never_show_from_readiness_alone() {
        let mut popover = super::Popover::default();
        popover.request("toggleSurface", false);
        assert!(!popover.take_show(5, "tray"));
        popover.ready = Some((5, "tray".into()));
        assert!(!popover.take_show(5, "redirect"));
        popover.ready = Some((5, "redirect".into()));
        assert!(popover.take_show(5, "redirect"));
        assert!(!popover.take_show(5, "redirect"));
        popover.request("toggleSurface", false);
        assert!(popover.take_show(5, "redirect"));
        popover.request("toggleSurface", false);
        popover.request("toggleSurface", false);
        assert!(!popover.take_show(5, "redirect"));
    }

    #[test]
    fn a_popover_uses_the_icons_monitor_and_rescales_from_the_declaration() {
        let work = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        let icon = RECT {
            left: -64,
            top: 1040,
            right: -32,
            bottom: 1080,
        };
        assert_eq!(
            super::frame_at_icon(icon, work, 144, (320, 420)),
            (-480, 398, 480, 630)
        );
        assert_eq!(
            super::frame_at_icon(icon, work, 96, (320, 420)),
            (-320, 612, 320, 420)
        );
    }

    #[test]
    fn tray_surface_reads_declared_popover_size() {
        let ui = json!({
            "surfaces": [{
                "id": "home",
                "size": { "width": 320, "height": 420 }
            }]
        });
        assert_eq!(super::surface_window_size(&ui, "home"), Some((320, 420)));
    }

    #[test]
    fn a_change_made_before_the_icon_is_up_waits_for_it() {
        let _tray = TRAY.lock().unwrap_or_else(|e| e.into_inner());
        let title = |text: &str| WindowsTrayChange::Tooltip(text.into());
        let assets = std::env::temp_dir().join(format!("lingxia-tray-{}", std::process::id()));
        std::fs::create_dir_all(&assets).unwrap();
        let declare = |ui: serde_json::Value| {
            std::fs::write(assets.join("ui.json"), ui.to_string()).unwrap();
            await_install(&assets)
        };
        assert!(!declare(json!({ "surfaces": [] })));
        assert!(apply_change(&assets, title("no tray")).is_err());

        assert!(declare(json!({ "activators": [{
            "kind": "menuBarItem",
            "action": { "kind": "activateSurface", "surface": "main" },
        }] })));
        apply_change(&assets, title("first")).unwrap();
        apply_change(&assets, title("second")).unwrap();
        let mut applied = Vec::new();
        drain_early_changes(|change| {
            if applied.is_empty() {
                apply_change(&assets, title("made meanwhile")).unwrap();
            }
            applied.push(change);
        });
        assert_eq!(applied, ["first", "second", "made meanwhile"].map(title));
        assert!(apply_change(&assets, title("no icon came")).is_err());
        let count = WindowsTrayChange::Badge(Some("3".into()));
        assert!(!apply_change(&assets, count).unwrap());
        let _ = std::fs::remove_dir_all(&assets);
    }

    #[test]
    fn padded_icon_rect_counts_as_over_icon() {
        let icon = RECT {
            left: 100,
            top: 100,
            right: 140,
            bottom: 140,
        };
        assert!(super::point_in_padded_rect(
            POINT { x: 138, y: 102 },
            icon,
            4
        ));
        assert!(super::point_in_padded_rect(
            POINT { x: 97, y: 138 },
            icon,
            4
        ));
        assert!(!super::point_in_padded_rect(
            POINT { x: 90, y: 90 },
            icon,
            4
        ));
    }

    #[test]
    fn popover_shrinks_to_a_short_work_area() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 800,
            bottom: 400,
        };
        assert_eq!(super::fit_popover_size(work, 320, 520), (320, 400));
    }

    #[test]
    fn popover_sits_above_a_bottom_taskbar_icon() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        let icon = RECT {
            left: 1860,
            top: 1048,
            right: 1900,
            bottom: 1080,
        };
        let (x, y) = super::popover_origin(icon, work, 320, 420, 8);
        assert_eq!(y, 1048 - 420 - 8);
        assert!(x + 320 <= work.right);
        assert!(x >= work.left);
    }

    #[test]
    fn tray_target_keeps_page_name_and_structured_query() {
        let ui = json!({
            "surfaces": [{
                "id": "home",
                "content": {
                    "kind": "lxapp",
                    "appId": "home",
                    "page": "tray",
                    "query": { "source": "tray", "compact": true }
                }
            }]
        });

        assert_eq!(
            resolve_surface_lxapp_target(&ui, "home"),
            Some(SurfaceLxappTarget {
                app_id: "home".to_string(),
                page: Some("tray".to_string()),
                query: Some(json!({ "source": "tray", "compact": true })),
            })
        );
    }
}
