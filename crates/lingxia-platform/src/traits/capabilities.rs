//! What this platform can do, as one value. `lx.supports` and runtime decisions
//! read it instead of the build target, so a fake platform can answer for any OS.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Ios,
    Macos,
    Android,
    Windows,
    Harmony,
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Capabilities {
    pub os: Os,
    /// `Some` on a desktop host.
    pub desktop: Option<DesktopCapabilities>,
    /// `Some` on a phone or tablet.
    pub handheld: Option<HandheldCapabilities>,
    pub badge: BadgeCapabilities,
    pub permissions: PermissionKinds,
    pub pickers: PickerCapabilities,
    /// Whether `Links::open_url` names the in-app tabs it opens.
    pub tabs: TabControl,
    /// Windows ConPTY.
    pub pseudo_console: bool,
}

/// `Named`: in-app tabs come back with an id that `close_tab` and
/// `activate_tab` address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TabControl {
    Named,
    #[default]
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DesktopCapabilities {
    /// A tray item `lx.host.tray` can drive.
    pub tray: bool,
    /// The product-drawn banner overlay.
    pub banner: bool,
    /// Launch-at-login registration.
    pub autostart: bool,
    /// A second top-level window.
    pub windows: bool,
    /// `chrome: 'full'` keeps the system window controls over an edge-to-edge page.
    pub full_chrome: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HandheldCapabilities {
    pub haptics: bool,
    pub save_to_photo_library: bool,
    /// Bottom inset of an immersive tab bar when the native side reports none.
    pub immersive_tabbar_inset: f64,
}

/// The product-owned chrome this platform can paint a count on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BadgeCapabilities {
    /// Dock (macOS), taskbar (Windows), home-screen icon (iOS, HarmonyOS).
    pub app_icon: bool,
    /// The app icon badge takes text, not only a count.
    pub app_icon_text: bool,
    /// Menu-bar (macOS) / notification-area (Windows) status item.
    pub tray: bool,
}

/// Runtime permissions the platform asks the user for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PermissionKinds {
    pub location: bool,
    pub camera: bool,
    pub photos: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PickerCapabilities {
    /// A system folder picker.
    pub directory: bool,
    /// Taking a photo or video from the media picker.
    pub camera: bool,
}

pub trait HostCapabilities: Send + Sync + 'static {
    fn capabilities(&self) -> Capabilities;
}
