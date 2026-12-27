#![allow(clippy::manual_async_fn)]

//! Windows platform implementation for LingXia.

use lingxia_error::Error;
mod app;
mod audio;
mod badge;
pub(crate) mod banner;
mod clipboard;
mod control_session_indicator;
mod device;
mod extension;
pub(crate) mod file;
mod file_dialog;
mod gesture;
mod keyboard;
mod location;
mod media;
mod mouse;
mod network;
mod notification;
mod pull_to_refresh;
mod registry;
mod screenshot;
mod secure_store;
mod session;
mod share;
mod shell;
mod surface;
mod toast_activator;
mod ui_update;
mod update;
mod update_callout;
mod update_card;
mod video_compress;
mod video_info;
mod wifi;

pub(crate) use app::request_windows_app_exit;
pub use app::{
    Platform, WindowsTrayChange, current_languages, current_locale, windows_tray_installed,
};
pub use badge::taskbar_button_created;
pub use extension::{
    NativeExtensionModule, NativeExtensionReply, bind_native_extension_thread,
    register_native_extension,
};
#[cfg_attr(any(test, feature = "fake"), allow(unused_imports))]
pub(crate) use extension::{cancel_extension_call, deliver_extension_call};
pub use notification::{ensure_toast_activator, remove_toast_registration};
pub use pull_to_refresh::{PagePull, report_windows_page_pull, windows_pull_refresh_indicator};
pub use session::{DisplayAwake, automation_holds_screen, keep_display_awake, screen_locked};
pub use shell::{
    PageWebViewOutcome, WindowsAutomationProbe, WindowsManagedSurfaces, WindowsNativeComponents,
    WindowsRuntimeEvents, WindowsShell, WindowsSwitcher, WindowsTray,
    install_windows_runtime_events, install_windows_shell,
};
pub use surface::{WindowsUrlSurfaceWebTag, install_windows_aside_panel_bridge};
pub use surface::{
    adopt_windows_lxapp_main_as_aside, close_windows_url_surface_for_browser_tab,
    release_windows_aside_browser_surface, release_windows_lxapp_aside,
    restore_windows_lxapp_aside, windows_active_aside_browser_tab_id, windows_aside_browser_tab_id,
    windows_float_surface_id,
};
pub use ui_update::{
    refresh_windows_system_appearance, set_windows_host_appearance_override, sync_windows_ui,
    windows_system_is_dark,
};
pub use update::apply_staged_windows_update;
pub use update_card::{
    open_ready_card as open_windows_update_ready_card,
    open_ready_prompt as open_windows_update_ready_prompt,
    pending_update_opens_store as windows_update_opens_store,
    replay_exclusive_tray_prompt as replay_windows_exclusive_update_ready,
};

pub(crate) fn not_supported<T>(name: &str) -> Result<T, Error> {
    Err(Error::not_supported(format!(
        "{name} is not supported on Windows yet"
    )))
}
