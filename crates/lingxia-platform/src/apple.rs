//! Apple platform implementation for LingXia
//!
//! This module provides Swift FFI interfaces for iOS and macOS platforms.

mod app;
mod audio;
#[cfg(all(target_os = "macos", not(test)))]
pub(crate) mod banner;
mod clipboard;
#[cfg(any(target_os = "ios", target_os = "macos"))]
mod dev_service_mark;
mod device;
#[cfg(not(any(test, feature = "fake")))]
mod extension;
mod ffi;
#[cfg(all(target_os = "ios", not(feature = "fake")))]
pub(crate) use ffi::{sensor_available, sensor_read, sensor_set, sensor_turns};

/// True when the shell can use SMAppService (macOS 13+). Capability discovery
/// must not query live login-item state: that first ServiceManagement call can
/// block while macOS initializes its helper connection.
#[cfg(target_os = "macos")]
pub(crate) fn autostart_probe_supported() -> bool {
    ffi::autostart_is_supported()
}
mod file;
mod gesture;
#[cfg(target_os = "macos")]
mod keyboard;
mod location;
mod media;
#[cfg(target_os = "macos")]
mod mouse;
mod network;
mod pull_to_refresh;
mod resources;
#[cfg(target_os = "macos")]
pub(crate) mod screen_session;
mod screenshot;
mod surface;
mod ui_update;
mod video_player;
mod wifi;

// Re-export Platform
pub use app::Platform;
pub use app::apply_staged_macos_update;
#[cfg(not(any(test, feature = "fake")))]
pub(crate) use extension::{cancel_extension_call, deliver_extension_call};
#[cfg(target_os = "macos")]
pub use ffi::bring_app_forward;
