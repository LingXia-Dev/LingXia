//! LingXia Platform
//!
//! This crate provides the platform-specific implementation for LingXia.

use std::io::Read;

/// Link-only Swift host substitutes, so a Rust test binary links on Apple targets.
#[cfg(all(feature = "testing", target_vendor = "apple"))]
#[doc(hidden)]
#[path = "../tests/support/apple_host_stubs.rs"]
pub mod apple_host_stubs;

/// Asset file entry with reader for streaming content
pub struct AssetFileEntry<'a> {
    pub path: String,
    pub reader: Box<dyn Read + 'a>,
}

/// Device information
#[derive(Debug, Clone)]
pub struct DeviceInfo {
    pub brand: String,
    pub model: String,
    pub market_name: String,
    pub os_name: String,
    pub os_version: String,
}

/// Screen information reported in logical pixels (dp/pt) and scale factor
#[derive(Debug, Clone, serde::Serialize)]
pub struct ScreenInfo {
    pub width: f64,
    pub height: f64,
    pub scale: f64,
}

mod banner_background;
pub mod control_session;
pub(crate) mod rt;
#[cfg(feature = "dev")]
pub mod system_answer;
pub mod traits;

/// Independent realtime capture contract. Not a `Host` supertrait.
#[cfg(feature = "capture-contract")]
pub mod capture;

#[cfg(target_os = "android")]
mod android;

#[cfg(any(target_os = "ios", target_os = "macos"))]
mod apple;

#[cfg(target_env = "ohos")]
pub mod harmony;

#[cfg(target_os = "windows")]
pub mod windows;

pub mod screen_session;
pub mod subscription;

#[cfg(not(any(
    target_os = "android",
    target_os = "ios",
    target_os = "macos",
    target_os = "windows",
    target_env = "ohos"
)))]
mod unsupported;

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub mod desktop;

/// The OS id (`ios`, `macos`, `android`, `windows`, `harmony`): `lx.host.info.os`
/// and the WebView bridge config both carry it, so the two never drift apart.
pub fn os_id() -> &'static str {
    os_id_for(os_label())
}

/// The OS id for a product name from [`os_label`]; `unknown` for anything else.
pub fn os_id_for(label: &str) -> &'static str {
    match label {
        "iOS" => "ios",
        "macOS" => "macos",
        "Android" => "android",
        "Windows" => "windows",
        "Harmony" => "harmony",
        _ => "unknown",
    }
}

/// The OS's product name (`macOS`, `iOS`, …), for display.
pub fn os_label() -> &'static str {
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    {
        if cfg!(target_os = "macos") {
            "macOS"
        } else {
            "iOS"
        }
    }
    #[cfg(target_os = "android")]
    {
        "Android"
    }
    #[cfg(target_os = "windows")]
    {
        "Windows"
    }
    #[cfg(all(target_os = "linux", target_env = "ohos"))]
    {
        "Harmony"
    }
    #[cfg(not(any(
        target_os = "ios",
        target_os = "macos",
        target_os = "android",
        target_os = "windows",
        all(target_os = "linux", target_env = "ohos"),
    )))]
    {
        "unknown"
    }
}

#[cfg(target_os = "android")]
pub use android::{
    CachedClass, get_android_id, get_api_level, get_system_property, has_telephony_feature,
    init_cached_class, initialize_jni, read_external_storage_text, write_external_storage_text,
};

pub use control_session::{
    ControlSessionStopHandler, request_control_session_stop, set_control_session_stop_handler,
};

#[cfg(any(target_os = "ios", target_os = "macos"))]
pub use apple::apply_staged_macos_update;

#[cfg(target_os = "windows")]
pub use windows::close_windows_url_surface_for_browser_tab;
#[cfg(target_os = "windows")]
pub use windows::{WindowsChromeProvider, set_windows_chrome_provider};
#[cfg(target_os = "windows")]
pub use windows::{
    WindowsMediaPreviewCancel, WindowsMediaPreviewOpen, WindowsTrayChange, WindowsUrlSurfaceWebTag,
    WindowsVideoCommandDispatcher, apply_staged_windows_update, ensure_toast_activator,
    install_windows_aside_panel_bridge, register_windows_media_preview_host,
    register_windows_video_command_dispatcher, remove_toast_registration,
    replay_windows_exclusive_update_ready, set_toast_activate_handler,
    set_windows_activate_browser_tab_handler, set_windows_app_exit_handler,
    set_windows_capsule_rect_provider, set_windows_close_browser_tab_handler,
    set_windows_exclusive_update_ready_handler, set_windows_home_first_ready_handler,
    set_windows_host_appearance_dark, set_windows_host_color_mode_handler,
    set_windows_layout_plan_handler, set_windows_lxapp_hidden_handler,
    set_windows_lxapp_main_activation_handler, set_windows_lxapp_region_move_handler,
    set_windows_managed_aside_event_handler, set_windows_managed_native_surface_open_handler,
    set_windows_managed_surface_close_handler, set_windows_managed_surface_visible_handler,
    set_windows_open_url_handler, set_windows_page_visibility_handler,
    set_windows_page_webview_awaiter, set_windows_pull_to_refresh_handler,
    set_windows_shell_pins_handler, set_windows_sidebar_actions_handler,
    set_windows_surface_closed_handler, set_windows_surface_dispose_handler,
    set_windows_tray_change_handler, set_windows_tray_click_intercept_handler,
    set_windows_tray_menu_handler, set_windows_ui_update_async_handler,
    set_windows_ui_update_handler, set_windows_url_surface_handler, sync_windows_ui,
};

/// This target's OS platform. Host entry points construct it and convert with
/// `Platform::from`, so they also type-check when `fake` replaces `Platform`.
pub mod os {
    #[cfg(target_os = "android")]
    pub use crate::android::Platform;
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    pub use crate::apple::Platform;
    #[cfg(target_env = "ohos")]
    pub use crate::harmony::Platform;
    #[cfg(not(any(
        target_os = "android",
        target_os = "ios",
        target_os = "macos",
        target_os = "windows",
        target_env = "ohos"
    )))]
    pub use crate::unsupported::Platform;
    #[cfg(target_os = "windows")]
    pub use crate::windows::Platform;
}

#[cfg(all(feature = "fake", not(debug_assertions)))]
compile_error!("lingxia-platform `fake` is for test builds; a release build must not enable it");

#[cfg(feature = "fake")]
pub mod fake;
#[cfg(feature = "fake")]
pub use fake::FakePlatform as Platform;
#[cfg(not(feature = "fake"))]
pub use os::Platform;

pub mod error;
pub use error::*;

mod volume;
pub use volume::{DiskSpace, disk_space, same_volume};

pub mod surface_wait;

pub mod i18n;

#[cfg(all(test, not(windows)))]
#[path = "windows/update/installer.rs"]
mod windows_update_installer_tests;
