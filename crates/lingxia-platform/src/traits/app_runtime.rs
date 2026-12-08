use std::io::Read;
use std::path::PathBuf;

use crate::AssetFileEntry;

use super::PlatformFuture;
use super::clipboard::Clipboard;
use super::device::{Device, DeviceHardware};
use super::file::Files;
use super::location::Location;
use super::media_interaction::MediaPicker;
use super::media_runtime::MediaTools;
use super::network::Network;
use super::secure_store::SecureStore;
use super::share::Share;
use super::ui::{Appearance, LaunchFace, SurfacePresenter, UIUpdate};
use super::update::UpdateService;
use super::wifi::Wifi;
use lingxia_error::Error;

/// The envelope an activation token travels in when the OS gives us one
/// opaque string and hands it back on tap: a Windows toast's `launch`, a
/// HarmonyOS reminder's `uri`, an Android tap Intent's data. Apple needs none
/// — a `userInfo` key is already unambiguous.
///
/// The prefix says "this payload is ours"; `v1` is what a later envelope
/// change branches on. Deliberately not `https`, so it can never reach the
/// App Link parser and demand a configured product host, and not a registered
/// URL scheme — nothing outside this process routes on it.
///
/// The Kotlin and ArkTS SDKs spell this out again; this is the normative form.
pub const ACTIVATION_ENVELOPE: &str = "lxnotify:v1:";

/// Wrap a token for a payload slot that only takes a string.
pub fn wrap_activation(token: &str) -> String {
    format!("{ACTIVATION_ENVELOPE}{token}")
}

/// The token a payload carries, or `None` when the payload is not ours.
pub fn unwrap_activation(payload: &str) -> Option<&str> {
    payload
        .trim()
        .strip_prefix(ACTIVATION_ENVELOPE)
        .filter(|token| !token.is_empty())
}

/// The user's preferred languages as an SDK hands them over: BCP-47 tags joined by `,`, most
/// preferred first (the form of Android's `LocaleList.toLanguageTags()`).
pub fn split_languages(list: &str) -> Vec<String> {
    list.split(',')
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(str::to_string)
        .collect()
}

/// The most preferred tag of a [`split_languages`] list.
pub fn first_language(list: &str) -> &str {
    list.split(',')
        .map(str::trim)
        .find(|tag| !tag.is_empty())
        .unwrap_or("en-US")
}

/// How a host moves a live lxapp between main and the side panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LxAppRegionMoves {
    /// The host cannot move a live lxapp; a move is refused before any state
    /// changes.
    Unsupported,
    /// The skin follows the layout plan, so the caller moves the surface graph.
    FromPlan,
    /// The shell runs its own move through `AppRuntime::move_lxapp_region`.
    Shell,
}

/// One local notification to post or replace.
#[derive(Debug, Clone)]
pub struct LocalNotificationShow {
    pub id: String,
    pub title: String,
    pub body: String,
    /// Opaque single-use token the OS payload carries and hands back on tap.
    /// The target itself lives in the host's intent store, so no platform's
    /// payload limit constrains it and no business parameter reaches a launch
    /// command line. Never empty — an `activate` target has one too.
    pub activation_token: String,
    pub deliver_at_ms: Option<u64>,
    pub silent: bool,
    /// Post an immediate notification even while the product is frontmost.
    /// Windows and Android honour it; Apple and HarmonyOS suppress regardless.
    pub post_when_frontmost: bool,
}

/// One button on a desktop banner.
#[derive(Debug, Clone)]
pub struct DesktopBannerAction {
    pub id: String,
    pub label: String,
    pub style: DesktopBannerActionStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopBannerActionStyle {
    Default,
    Primary,
    Destructive,
}

impl DesktopBannerActionStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Primary => "primary",
            Self::Destructive => "destructive",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "default" => Some(Self::Default),
            "primary" => Some(Self::Primary),
            "destructive" => Some(Self::Destructive),
            _ => None,
        }
    }
}

/// Card chrome. `System` follows the OS; a hex color is a solid fill.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum DesktopBannerBackground {
    #[default]
    System,
    Light,
    Dark,
    Color {
        r: u8,
        g: u8,
        b: u8,
        a: u8,
    },
}

/// One desktop banner to present. The caller waits until it resolves.
#[derive(Debug, Clone)]
pub struct DesktopBannerShow {
    pub id: String,
    pub title: String,
    pub body: String,
    pub actions: Vec<DesktopBannerAction>,
    /// `None` means wait until a button, dismiss, or replace.
    pub timeout_ms: Option<u64>,
    pub background: DesktopBannerBackground,
}

/// The guest lxapp a banner speaks for. The card names it so a guest cannot
/// pass its banner off as the product's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopBannerSource {
    pub app_id: String,
    pub name: String,
    /// Absolute path of the lxapp's icon; `None` keeps the product icon.
    pub icon_path: Option<String>,
}

/// How a desktop banner finished. Failures to present are errors, not this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopBannerOutcome {
    Action { id: String, action: String },
    Dismissed { id: String },
    TimedOut { id: String },
    Replaced { id: String },
}

impl DesktopBannerOutcome {
    pub fn id(&self) -> &str {
        match self {
            Self::Action { id, .. }
            | Self::Dismissed { id }
            | Self::TimedOut { id }
            | Self::Replaced { id } => id,
        }
    }

    pub fn reason(&self) -> Option<&'static str> {
        match self {
            Self::Action { .. } => None,
            Self::Dismissed { .. } => Some("dismissed"),
            Self::TimedOut { .. } => Some("timeout"),
            Self::Replaced { .. } => Some("replaced"),
        }
    }
}

/// A banner already queued or on screen, waiting for its outcome.
///
/// Returned by [`AppRuntime::banner_enqueue`]: once it exists, a later
/// `banner_dismiss` for the same id finds the banner.
#[derive(Debug)]
pub struct DesktopBannerPending {
    outcome: std::sync::mpsc::Receiver<Result<DesktopBannerOutcome, Error>>,
}

impl DesktopBannerPending {
    #[cfg_attr(
        not(any(test, target_os = "macos", target_os = "windows")),
        allow(dead_code)
    )]
    pub(crate) fn new(
        outcome: std::sync::mpsc::Receiver<Result<DesktopBannerOutcome, Error>>,
    ) -> Self {
        Self { outcome }
    }

    /// Block until the banner is answered, dismissed, timed out, or replaced.
    pub fn wait(self) -> Result<DesktopBannerOutcome, Error> {
        self.outcome
            .recv()
            .map_err(|_| Error::internal("banner waiter dropped"))?
    }
}

/// What `notification_show` did with the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalNotificationStatus {
    /// Handed to the OS for display now. Not a receipt that anyone read it.
    Posted,
    /// Queued with the OS for `deliver_at_ms`.
    Scheduled,
    /// Immediate show while the product is frontmost: nothing was posted.
    Suppressed,
}

impl LocalNotificationStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Posted => "posted",
            Self::Scheduled => "scheduled",
            Self::Suppressed => "suppressed",
        }
    }

    /// Parse the status word a native bridge returned.
    pub fn from_native(value: &str) -> Option<Self> {
        match value {
            "posted" => Some(Self::Posted),
            "scheduled" => Some(Self::Scheduled),
            "suppressed" => Some(Self::Suppressed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationType {
    None = 0,
    Forward = 1,
    Backward = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LxAppOpenMode {
    #[default]
    Normal = 0,
    Panel = 1,
    /// Mobile-only bottom sheet presentation (default 70% viewport height).
    Sheet = 2,
}

/// Configuration for [`LxAppOpenMode::Sheet`] on mobile hosts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetPresentation {
    /// Initial sheet height as a fraction of viewport height (`0.4..=0.9`, default `0.7`).
    pub height_ratio: f32,
    /// Whether the user can drag or tap to expand the sheet to full screen.
    pub expandable: bool,
    /// Whether the user can dismiss the sheet by dragging it down or tapping above it.
    pub dismissible: bool,
}

impl SheetPresentation {
    pub const DEFAULT_HEIGHT_RATIO: f32 = 0.7;
    pub const MIN_HEIGHT_RATIO: f32 = 0.4;
    pub const MAX_HEIGHT_RATIO: f32 = 0.9;

    /// Compact JSON payload carried in the FFI mode-payload string slot for `Sheet` mode.
    pub fn to_wire_json(self) -> String {
        format!(
            r#"{{"heightRatio":{:.4},"expandable":{},"dismissible":{}}}"#,
            self.height_ratio
                .clamp(Self::MIN_HEIGHT_RATIO, Self::MAX_HEIGHT_RATIO),
            self.expandable,
            self.dismissible
        )
    }
}

impl Default for SheetPresentation {
    fn default() -> Self {
        Self {
            height_ratio: Self::DEFAULT_HEIGHT_RATIO,
            expandable: true,
            dismissible: true,
        }
    }
}

/// One lxapp to put on screen, and the page instance to present in it.
#[derive(Debug, Clone)]
pub struct ShowLxApp {
    pub appid: String,
    /// Listing name, for shells that title a window with it.
    pub title: String,
    /// The page instance's full webview tag (see [`AppRuntime::navigate`]).
    pub webtag: String,
    pub session_id: u64,
    pub open_mode: LxAppOpenMode,
    /// Target panel when `open_mode` is [`LxAppOpenMode::Panel`], else empty.
    pub panel_id: String,
    /// Sheet configuration when `open_mode` is [`LxAppOpenMode::Sheet`].
    pub sheet: Option<SheetPresentation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenUrlTarget {
    External = 0,
    SelfTarget = 1,
    /// Open a new browser tab unconditionally (skips "navigate current tab" heuristic).
    NewBrowserTab = 2,
    /// Open in the compact in-app browser as an API-managed aside tab. It uses
    /// the one-row toolbar without address editing or user tab creation.
    AsideBrowser = 3,
}

impl OpenUrlTarget {
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(|v| v.trim().to_ascii_lowercase()) {
            Some(v) if v == "self" => Self::SelfTarget,
            Some(v) if v == "new_browser_tab" => Self::NewBrowserTab,
            Some(v) if v == "aside" => Self::AsideBrowser,
            Some(v) if v == "external" => Self::External,
            Some(v) => {
                log::warn!("Invalid openURL target='{}', fallback to external", v);
                Self::External
            }
            None => Self::External,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OpenUrlRequest {
    pub owner_appid: String,
    pub owner_session_id: u64,
    pub url: String,
    pub target: OpenUrlTarget,
    /// When true, the host should create the in-app tab before returning and
    /// report its id. Fire-and-forget callers (new-window, navigation) leave
    /// this false so the work can hop off a WebView UI thread.
    pub want_tab_id: bool,
}

/// Outcome of [`AppRuntime::open_url`]. `tab_id` is set when the host named
/// the tab it opened; `None` means the browser chrome owns the strip.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenUrlResult {
    pub tab_id: Option<String>,
}

impl From<i32> for AnimationType {
    fn from(value: i32) -> Self {
        match value {
            1 => AnimationType::Forward,
            2 => AnimationType::Backward,
            _ => AnimationType::None,
        }
    }
}

/// One row of the tray dropdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayMenuItem {
    Separator,
    Item {
        label: String,
        enabled: bool,
        checked: bool,
    },
}

impl TrayMenuItem {
    /// The JSON array the native trays take.
    pub fn native_json(items: &[Self]) -> String {
        let items: Vec<serde_json::Value> = items
            .iter()
            .map(|item| match item {
                Self::Separator => serde_json::json!({ "separator": true }),
                Self::Item {
                    label,
                    enabled,
                    checked,
                } => serde_json::json!({
                    "label": label,
                    "enabled": enabled,
                    "checked": checked,
                }),
            })
            .collect();
        serde_json::to_string(&items).unwrap_or_else(|_| "[]".to_string())
    }
}

pub trait AppRuntime:
    Send
    + Sync
    + Appearance
    + crate::traits::capabilities::HostCapabilities
    + crate::traits::permissions::Permissions
    + LaunchFace
    + MediaPicker
    + MediaTools
    + Network
    + SurfacePresenter
    + Clipboard
    + Device
    + DeviceHardware
    + SecureStore
    + Share
    + Files
    + Location
    + UIUpdate
    + UpdateService
    + super::update::StoreUpdate
    + Wifi
    + 'static
{
    /// Reads an asset file as a streaming reader.
    fn read_asset<'a>(&'a self, path: &str) -> Result<Box<dyn Read + 'a>, Error>;

    /// Iterates over files in an asset directory.
    fn asset_dir_iter<'a>(
        &'a self,
        asset_dir: &str,
    ) -> Box<dyn Iterator<Item = Result<AssetFileEntry<'a>, Error>> + 'a>;

    /// Returns the app's data directory path.
    fn app_data_dir(&self) -> PathBuf;

    /// Returns the app's cache directory path.
    fn app_cache_dir(&self) -> PathBuf;

    /// Obtains the application identifier.
    fn get_app_identifier(&self) -> Result<String, Error>;

    /// Returns the user's most preferred language.
    fn get_system_locale(&self) -> &str;

    /// The user's preferred languages, most preferred first.
    fn preferred_languages(&self) -> Vec<String>;

    /// Show the UI container for an lxapp, presenting the page `request` names.
    fn show_lxapp(&self, request: ShowLxApp) -> Result<(), Error>;

    /// Notify the desktop skin that the next layout publication is an explicit
    /// request to put this lxapp in front. Most skins reconcile directly from
    /// the layout plan; Windows uses the intent to replace a browser cover
    /// without treating unrelated resize/aside publications as activations.
    fn request_lxapp_main_activation(&self, appid: &str);

    /// Whether and how this host moves a live lxapp between main and the side
    /// panel without restarting it.
    fn lxapp_region_moves(&self) -> LxAppRegionMoves;

    /// Re-host a live lxapp between main (`to_main`) and the side panel at
    /// `edge`. Called only when [`Self::lxapp_region_moves`] is `Shell`;
    /// returns whether it moved.
    fn move_lxapp_region(&self, appid: &str, to_main: bool, edge: &str) -> bool;

    /// Hide the UI container for the given LxApp (does not destroy its runtime state).
    fn hide_lxapp(&self, appid: String, session_id: u64) -> Result<(), Error>;

    /// Exits the host app.
    fn exit(&self) -> Result<(), Error>;

    // Tray / badge / shell chrome. A platform without the chrome returns
    // not-supported; callers gate on `lx.supports` or decide what absence means.

    /// Set the tray (menu-bar / system-tray) badge. `Ok(false)` means a tray
    /// exists but has no visible status item to paint on.
    fn set_tray_badge(&self, text: &str) -> Result<bool, Error>;

    /// Set the tray icon (a resource path).
    fn set_tray_icon(&self, icon: &str) -> Result<(), Error>;

    /// Replace the resolved shell sidebar action render list. Desktop skins only
    /// render presentation metadata and report stable ids.
    fn set_shell_sidebar_actions(
        &self,
        items: &[lingxia_shell::ResolvedShellSidebarAction],
    ) -> Result<(), Error>;

    /// Replace the ordered mixed user Pin list. Platform skins resolve visual
    /// metadata only; target identity and the eight-item limit are shell-owned.
    fn set_shell_pins(&self, items: &[lingxia_shell::ShellPin]) -> Result<(), Error>;

    /// Show or hide the shell's "an AI assistant is in control" indicator.
    /// Its Stop button calls [`crate::request_control_session_stop`].
    fn set_control_session_indicator(&self, active: bool) -> Result<(), Error>;

    /// Set the tray title (text beside the icon, macOS).
    fn set_tray_title(&self, text: &str) -> Result<(), Error>;

    /// Set the app-icon badge: dock (macOS) / taskbar (Windows) / launcher icon
    /// (iOS, HarmonyOS). `Ok(false)` means there was nothing to paint on.
    fn set_app_badge(&self, text: &str) -> Result<bool, Error>;

    /// Whether the app is registered to launch at system startup.
    fn autostart_is_enabled(&self) -> Result<bool, Error>;

    /// Register or unregister the app as a per-user startup item.
    fn autostart_set_enabled(&self, enabled: bool) -> Result<(), Error>;

    /// Upsert a local notification: anything pending or delivered under `id`
    /// is replaced first, on every path. `deliver_at_ms` is epoch
    /// milliseconds; `None` or a time that is not in the future means now.
    ///
    /// A deployment shape that cannot hand `activation_token` back on tap
    /// fails here instead of posting a notification whose tap loses its
    /// target.
    fn notification_show(
        &self,
        request: &LocalNotificationShow,
    ) -> Result<LocalNotificationStatus, Error>;

    fn notification_cancel(&self, id: &str) -> Result<(), Error>;

    fn notification_cancel_all(&self) -> Result<(), Error>;

    /// Present a desktop banner and block until it resolves. Desktop only.
    fn banner_show(&self, request: &DesktopBannerShow) -> Result<DesktopBannerOutcome, Error>;

    /// Queue a desktop banner and return without waiting for it. When this
    /// returns the banner is visible or queued, so a `banner_dismiss` issued
    /// afterwards finds it. Desktop only.
    fn banner_enqueue(&self, request: &DesktopBannerShow) -> Result<DesktopBannerPending, Error>;

    /// [`Self::banner_enqueue`] for a banner a guest lxapp posted; the card
    /// shows `source` instead of the product. Desktop only.
    fn banner_enqueue_from(
        &self,
        request: &DesktopBannerShow,
        source: &DesktopBannerSource,
    ) -> Result<DesktopBannerPending, Error>;

    /// Dismiss a visible or queued banner. Unknown ids are fine.
    fn banner_dismiss(&self, id: &str) -> Result<(), Error>;

    /// Replace the tray dropdown menu. Item clicks are delivered back to JS by
    /// index.
    fn set_tray_menu(&self, items: &[TrayMenuItem]) -> Result<(), Error>;

    /// Show or hide the tray status item itself.
    fn set_tray_visible(&self, visible: bool) -> Result<(), Error>;

    /// When intercepting, a left-click on the tray is delivered only to JS
    /// (`lx.host.tray.onClick`) and does not run the tray's configured surface action.
    fn set_tray_click_intercept(&self, intercept: bool) -> Result<(), Error>;

    /// Present another page of the given lxapp, with an animation.
    /// `webtag` is the destination page instance's full webview tag and the
    /// only identity of what to present: page tags are per-instance, so two
    /// instances of one route differ only by it. The page's WebView may not
    /// exist yet when this is called; containers wait for that exact instance.
    fn navigate(
        &self,
        appid: String,
        webtag: String,
        animation_type: AnimationType,
    ) -> Result<(), Error>;

    /// Opens the given URL according to the host policy for the requested target.
    fn open_url(&self, req: OpenUrlRequest) -> Result<OpenUrlResult, Error>;

    /// Close a tab previously named by [`Self::open_url`]. A platform that
    /// cannot name tabs never names one, so the JS handle reports
    /// `scope: 'group'` and does not call this.
    fn close_browser_tab(&self, tab_id: &str) -> Result<(), Error>;

    /// Hand `req.url` to the app the OS picks for its scheme (`req.target` is
    /// [`OpenUrlTarget::External`]), and settle once the OS has answered: business code 1006
    /// (`noAppForUrl`) when no app on the device opens it.
    fn open_external(&self, req: OpenUrlRequest) -> PlatformFuture;

    /// Bring a tab previously named by [`Self::open_url`] to the front.
    fn activate_browser_tab(&self, tab_id: String) -> PlatformFuture;
}

#[cfg(test)]
mod envelope_tests {
    use super::{ACTIVATION_ENVELOPE, unwrap_activation, wrap_activation};

    #[test]
    fn the_envelope_round_trips_and_rejects_anything_else() {
        assert_eq!(unwrap_activation(&wrap_activation("abc")), Some("abc"));
        assert_eq!(unwrap_activation("https://example.com/x"), None);
        assert_eq!(unwrap_activation(ACTIVATION_ENVELOPE), None);
        assert_eq!(unwrap_activation(""), None);
    }
}

#[cfg(test)]
mod tests {
    use super::{OpenUrlTarget, TrayMenuItem};

    #[test]
    fn parse_supports_new_browser_tab() {
        assert_eq!(
            OpenUrlTarget::parse(Some("new_browser_tab")),
            OpenUrlTarget::NewBrowserTab
        );
    }

    #[test]
    fn parse_unknown_falls_back_to_external() {
        assert_eq!(
            OpenUrlTarget::parse(Some("foobar")),
            OpenUrlTarget::External
        );
    }

    #[test]
    fn tray_menu_items_keep_their_native_json() {
        let json = TrayMenuItem::native_json(&[
            TrayMenuItem::Item {
                label: "Open".into(),
                enabled: false,
                checked: true,
            },
            TrayMenuItem::Separator,
        ]);
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            value,
            serde_json::json!([
                { "label": "Open", "enabled": false, "checked": true },
                { "separator": true },
            ])
        );
    }
}
