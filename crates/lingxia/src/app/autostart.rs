//! Launch-at-login registration for native hosts, including those without JS Logic.
//!
//! Requires `capabilities.autostart: true` in `lingxia.yaml`. Declaring the
//! capability never registers the app; only [`set_enabled`](crate::app::autostart::set_enabled)
//! does. Supported on Windows and macOS 13+; other hosts report unsupported.
//! Queries and updates can block on the OS. From an async route or a UI thread,
//! run them through [`crate::task::spawn_blocking`].

use lingxia_platform::traits::prelude::*;

/// Whether this host declared the capability and its OS supports it; `false`
/// until the runtime is initialized. Does not read the live registration or
/// change any system setting.
pub fn is_supported() -> bool {
    use lingxia_platform::traits::capabilities::HostCapabilities;
    lingxia_host_config::autostart_enabled()
        && crate::runtime::platform()
            .is_ok_and(|platform| platform.capabilities().desktop.is_some_and(|d| d.autostart))
}

fn require_support() -> crate::Result<()> {
    if !lingxia_host_config::autostart_enabled() {
        return Err(crate::Error::invalid_arg(
            "this host did not declare capabilities.autostart",
        ));
    }
    if !is_supported() {
        return Err(crate::Error::invalid_arg(
            "autostart is not supported on this host",
        ));
    }
    Ok(())
}

/// Read the current OS registration, including changes made outside the app.
/// Unsupported hosts return an error, not a cached or assumed disabled state.
pub fn is_enabled() -> crate::Result<bool> {
    require_support()?;
    crate::runtime::platform()?
        .require_desktop("autostart")?
        .autostart_is_enabled()
}

/// Register or unregister this host as a per-user startup item. Idempotent.
/// The OS may still require user approval; read [`is_enabled`] afterwards
/// to display the effective state instead of assuming the requested value.
pub fn set_enabled(enabled: bool) -> crate::Result<()> {
    require_support()?;
    crate::runtime::platform()?
        .require_desktop("autostart")?
        .autostart_set_enabled(enabled)
}
