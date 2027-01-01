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
    /// How showing an lxapp splits between the runtime and the host.
    pub presentation: PresentationContract,
    /// Windows ConPTY.
    pub pseudo_console: bool,
}

/// What the runtime does around `Presenter::show_lxapp` because the host does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PresentationContract {
    /// The runtime creates the first page instance before showing the lxapp
    /// and syncs its chrome after; the host only presents.
    pub runtime_creates_first_page: bool,
    /// When the runtime activates the shown main in the surface graph.
    pub runtime_activates_main: MainActivation,
    /// The host presents a surface's page before it mounts and never reports
    /// it visible, so the runtime does once the page is mounted.
    pub runtime_reports_page_visible: bool,
    /// The host draws a switcher that the surface graph drives.
    pub host_drives_switcher: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MainActivation {
    #[default]
    Never,
    /// Only a main the switcher already lists; the host brings up new ones.
    WhenAlreadyListed,
    Always,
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
    /// A tray item `lx.control.tray` can drive.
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
    pub microphone: bool,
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
