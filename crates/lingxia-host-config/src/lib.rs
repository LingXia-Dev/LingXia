use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use thiserror::Error;

static APP_CONFIG: OnceLock<AppConfig> = OnceLock::new();
static RUNNER_HOST: AtomicBool = AtomicBool::new(false);
const APP_STATE_DIR: &str = "app_state";

/// Identify a Runner before SDK initialization, including direct launches.
/// Registration is process-wide and cannot be revoked by the environment.
pub fn register_runner_host() {
    RUNNER_HOST.store(true, Ordering::Release);
}

/// Whether this host is a Runner rather than a product app in a dev session.
pub fn runner_active() -> bool {
    runner_identity(
        is_registered_runner(),
        std::env::var("LINGXIA_RUNNER").ok().as_deref(),
    )
}

/// Whether the host registered itself, whatever its environment variables say.
pub(crate) fn is_registered_runner() -> bool {
    RUNNER_HOST.load(Ordering::Acquire)
}

fn runner_identity(registered: bool, marker: Option<&str>) -> bool {
    registered || marker.is_some_and(|value| !value.trim().is_empty())
}

pub mod network;
pub mod service_env;
pub mod update;
pub use service_env::{
    DevMark, DevPairingStatus, ServiceEnvError, ServiceEnvSnapshot, ServiceEnvSwitch,
    build_lingxia_server, can_toggle_service_env, dev_mark, dev_pairing_status, prepare_restore,
    prepare_switch, prepare_toggle, service_app_link_hosts, service_env, service_lingxia_server,
    set_dev_pairing_status, snapshot as service_env_snapshot, toggle_target,
};
pub use update::UpdateChannel;

#[derive(Debug, Error)]
pub enum AppContextError {
    #[error("invalid app.json: {0}")]
    InvalidJson(String),
    #[error("invalid app config: {0}")]
    InvalidConfig(String),
}

/// Host-app deployment environment baked into `app.json`.
///
/// This is the build-time axis (`dev` | `prod`): which server, package-id
/// suffix, publish token, and self-update endpoint the host uses. It is
/// **not** the lxapp publish channel (`release` | `draft`).
/// Defined locally here (rather than imported) to keep `lingxia-host-config`
/// free of additional crate dependencies; the JSON contract is what callers
/// rely on.
///
/// Missing `env` is [`AppEnv::Prod`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AppEnv {
    Dev,
    #[default]
    Prod,
}

impl AppEnv {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dev => "dev",
            Self::Prod => "prod",
        }
    }

    /// Parse a host env name. Unknown values are `None`.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "dev" => Some(Self::Dev),
            "prod" => Some(Self::Prod),
            _ => None,
        }
    }
}

impl std::fmt::Display for AppEnv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Light/dark as a choice: `auto` follows the system, `light` and `dark` pin
/// it. The product's setting, an lxapp manifest's pin, and `theme`'s default
/// all speak it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum AppearancePreference {
    #[default]
    Auto,
    Light,
    Dark,
}

impl AppearancePreference {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

impl std::str::FromStr for AppearancePreference {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "auto" => Ok(Self::Auto),
            "light" => Ok(Self::Light),
            "dark" => Ok(Self::Dark),
            other => Err(format!(
                "appearance: expected auto, light, or dark; received '{other}'"
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ThemeConfig {
    /// The product's appearance until the user picks one. A saved choice always
    /// wins, and an lxapp that pins a scheme in its manifest keeps it. Absent
    /// means `auto`: follow the system.
    #[serde(
        rename = "defaultAppearance",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub default_appearance: Option<AppearancePreference>,
    /// The host's theme, completed and checked by the build. Lxapps without a theme of their
    /// own render with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack: Option<serde_json::Value>,
    /// Merged before fitting, so a preference can replace a whole color family.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written: Option<serde_json::Value>,
}

impl ThemeConfig {
    pub fn normalized(mut self) -> Option<Self> {
        // `auto` is what an absent default already means.
        self.default_appearance = self
            .default_appearance
            .filter(|appearance| *appearance != AppearancePreference::Auto);
        (self.default_appearance.is_some() || self.pack.is_some() || self.written.is_some())
            .then_some(self)
    }
}

/// Static host configuration describing where a product's Settings affordance
/// should navigate. Resolution and opening remain platform responsibilities.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum SettingsDestination {
    ControlAppPage {
        #[serde(rename = "appId")]
        app_id: String,
        page: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        query: Option<BTreeMap<String, serde_json::Value>>,
    },
    BrowserControlPage {
        route: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        query: Option<BTreeMap<String, serde_json::Value>>,
    },
    NativeAction {
        #[serde(rename = "actionId")]
        action_id: String,
    },
}

impl SettingsDestination {
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::ControlAppPage {
                app_id,
                page,
                query,
            } => {
                validate_settings_destination_field("appId", app_id)?;
                validate_settings_destination_field("page", page)?;
                validate_settings_destination_query(query.as_ref())
            }
            Self::BrowserControlPage { route, query } => {
                validate_settings_destination_field("route", route)?;
                validate_settings_destination_query(query.as_ref())
            }
            Self::NativeAction { action_id } => {
                validate_settings_destination_field("actionId", action_id)
            }
        }
    }
}

fn validate_settings_destination_field(name: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("settingsDestination.{name} must not be empty"));
    }
    Ok(())
}

fn validate_settings_destination_query(
    query: Option<&BTreeMap<String, serde_json::Value>>,
) -> Result<(), String> {
    let Some(query) = query else {
        return Ok(());
    };
    for (key, value) in query {
        if key.trim().is_empty() {
            return Err("settingsDestination query keys must not be empty".to_string());
        }
        if !matches!(
            value,
            serde_json::Value::String(_)
                | serde_json::Value::Number(_)
                | serde_json::Value::Bool(_)
                | serde_json::Value::Null
        ) {
            return Err(format!(
                "settingsDestination query value for '{key}' must be a string, number, boolean, or null"
            ));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct AppConfig {
    #[serde(rename = "productName")]
    pub product_name: String,
    /// Locale-specific display names from `app.productNames`.
    #[serde(
        rename = "productNames",
        default,
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub product_names: BTreeMap<String, String>,
    /// The languages the product speaks, in preference order: the host's language is one of
    /// them. Empty reads as [`DEFAULT_LANGUAGES`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub languages: Vec<String>,
    /// The host project's own words for SDK strings: language → key → ICU text.
    #[serde(
        rename = "sdkText",
        default,
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub sdk_text: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(rename = "productVersion")]
    pub product_version: String,

    #[serde(rename = "lingxiaId", default)]
    pub lingxia_id: Option<String>,

    #[serde(rename = "lingxiaServer", default)]
    pub lingxia_server: Option<String>,

    /// Switchable service endpoints retained in every build. Keys are `dev` /
    /// `prod`. The build-selected default stays in [`Self::lingxia_server`].
    #[serde(
        rename = "lingxiaServers",
        default,
        skip_serializing_if = "LingxiaServers::is_empty"
    )]
    pub lingxia_servers: LingxiaServers,

    /// The environment this build was produced for. Defaults to [`AppEnv::Prod`]
    /// when the field is missing.
    #[serde(rename = "env", default)]
    pub env: AppEnv,

    #[serde(
        rename = "homeAppId",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub home_app_id: String,

    #[serde(
        rename = "homeAppVersion",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub home_app_version: String,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub splash: Option<SplashConfig>,

    #[serde(rename = "devWsUrl", default, skip_serializing_if = "Option::is_none")]
    pub dev_ws_url: Option<String>,

    #[serde(
        rename = "devBundleBaseUrl",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub dev_bundle_base_url: Option<String>,

    /// Mobile dev-bridge pairing configuration written by `lingxia dev` for
    /// physical iOS, Android, and HarmonyOS hosts. Absent in release builds.
    #[serde(
        rename = "devPairing",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub dev_pairing: Option<DevPairingConfig>,

    #[serde(rename = "appLinks", default, skip_serializing_if = "Option::is_none")]
    pub app_links: Option<AppLinksConfig>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<ThemeConfig>,

    #[serde(
        rename = "settingsDestination",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub settings_destination: Option<SettingsDestination>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<CapabilitiesConfig>,

    #[serde(default)]
    pub browser: BrowserChromeConfig,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panels: Option<PanelsConfig>,

    /// Declared surfaces `lingxia.yaml` lets any lxapp open (`guests: true`), by id; the
    /// Control app opens every declared surface. Filled from `ui.json`.
    #[serde(
        rename = "guestSurfaces",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub guest_surfaces: Vec<String>,

    /// Ed25519 public keys that may verify in-app update envelopes.
    /// Embedded from host `lingxia.yaml` at build time; never from check-update.
    /// Empty: `dev` still checks without verifying; `prod` skips.
    #[serde(
        rename = "updateTrustedPublicKeys",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub update_trusted_public_keys: Vec<String>,

    /// Default update channel for platforms not listed in [`Self::update_channels`].
    #[serde(
        rename = "updateChannel",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub update_channel: Option<UpdateChannel>,

    /// Per-platform update channel (`android` / `ios` / `macos` / `windows` /
    /// `harmony`). Overrides [`Self::update_channel`] for that platform.
    #[serde(
        rename = "updateChannels",
        default,
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub update_channels: BTreeMap<String, UpdateChannel>,

    /// `update.checkInterval` in seconds: how often a running process
    /// re-checks the host app and home lxapp. `None` checks once per process.
    #[serde(
        rename = "updateCheckIntervalSecs",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub update_check_interval_secs: Option<u64>,

    /// Numeric / store listing ids from `ios.store.appId`, `macos.store.appId`,
    /// `windows.store.appId`, and `harmony.store.appId`. Used to open the
    /// store page on a `store` update channel. Android Play uses the package
    /// name instead.
    #[serde(
        rename = "storeListingIds",
        default,
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub store_listing_ids: BTreeMap<String, String>,

    #[serde(rename = "privateNetwork", skip_serializing_if = "Option::is_none")]
    pub private_network: Option<network::PrivateNetwork>,

    /// The hosts each bundled guest lxapp may reach, from `resources.bundles[].permissions.network`.
    #[serde(
        rename = "guestNetwork",
        default,
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub guest_network: BTreeMap<String, Vec<String>>,
}

/// Mobile dev-bridge pairing metadata baked into `app.json` at build time.
///
/// Present only on mobile dev-bridge builds. For local `lingxia dev` builds
/// (Path A), `cli_id`, `cli_key`, and `bootstrap` pre-pair the build with the
/// building CLI using a single-use bootstrap token. For prebuilt / `--build-only`
/// / CI dev hosts (Paths B and C), only `host_id` is present.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DevPairingConfig {
    /// Host application/bundle identifier (e.g. `com.lingxia.showcase`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_id: Option<String>,
    /// Pre-paired CLI fingerprint (`cliId`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli_id: Option<String>,
    /// Pre-paired CLI Ed25519 public key (base64url, no pad).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli_key: Option<String>,
    /// Single-use 256-bit bootstrap token (base64url, no pad).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bootstrap: Option<String>,
}

impl DevPairingConfig {
    /// Whether this build carries a complete pre-paired bootstrap credential (Path A).
    pub fn has_prepaired_bootstrap(&self) -> bool {
        self.cli_id.as_deref().is_some_and(|s| !s.trim().is_empty())
            && self
                .cli_key
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
            && self
                .bootstrap
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
    }
}

/// Host-configured service addresses that a prod build may switch between.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize)]
pub struct LingxiaServers {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dev: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prod: Option<String>,
}

impl LingxiaServers {
    pub fn is_empty(&self) -> bool {
        self.get(AppEnv::Dev).is_none() && self.get(AppEnv::Prod).is_none()
    }

    pub fn get(&self, env: AppEnv) -> Option<&str> {
        let raw = match env {
            AppEnv::Dev => self.dev.as_deref(),
            AppEnv::Prod => self.prod.as_deref(),
        }?;
        let trimmed = raw.trim();
        (!trimmed.is_empty()).then_some(trimmed)
    }

    pub fn available(&self) -> Vec<AppEnv> {
        [AppEnv::Dev, AppEnv::Prod]
            .into_iter()
            .filter(|env| self.get(*env).is_some())
            .collect()
    }
}

/// `capabilities.audioRecord`: `true`, or a list of lxapp ids.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum AudioRecordConfig {
    Declared(bool),
    Lxapps(Vec<String>),
}

impl Default for AudioRecordConfig {
    fn default() -> Self {
        Self::Declared(false)
    }
}

impl AudioRecordConfig {
    pub fn is_off(&self) -> bool {
        match self {
            Self::Declared(on) => !on,
            Self::Lxapps(ids) => ids.is_empty(),
        }
    }

    pub fn lists(&self, appid: &str) -> bool {
        matches!(self, Self::Lxapps(ids) if ids.iter().any(|id| id == appid))
    }
}

/// The `capabilities:` section, shared verbatim between the CLI (parsing
/// `lingxia.yaml`, writing `app.json`) and the runtime (reading `app.json`) —
/// one definition so a capability can never exist on one side only.
/// `deny_unknown_fields` gives lingxia.yaml typo errors; the runtime always
/// reads an app.json generated by the same CLI build, so it never sees fields
/// this struct lacks.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, Default)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CapabilitiesConfig {
    /// Voice recording, `lx.audio.record`: `true` for the Control app and the lxapps whose registry
    /// grant names the `microphone` privilege, or the ids of other lxapps that may record too.
    #[serde(default, skip_serializing_if = "AudioRecordConfig::is_off")]
    pub audio_record: AudioRecordConfig,
    #[serde(default)]
    pub notifications: bool,
    /// WebView pages and the View `<webview>` element. Off, the build links no WebView code.
    #[serde(default)]
    pub webview: bool,
    /// The product in-app browser, with its bookmarks / history / downloads / settings pages
    /// and browser shell runtime. Opt-in and cross-platform.
    #[serde(default)]
    pub browser: bool,
    #[serde(default)]
    pub terminal: bool,
    /// Opt-in HTTP proxy for the in-app browser (desktop). Requires browser.
    #[serde(default)]
    pub proxy: bool,
    /// Unlocks `lx.control.autostart` (launch at system startup). macOS/Windows
    /// only; enabling is always a runtime user decision, never automatic.
    #[serde(default)]
    pub autostart: bool,
    /// Lets a command line or agent skill on the same machine drive this
    /// product's own windows, and unlocks the product's command line. Desktop
    /// only. The local socket it needs is derived, not declared: which IPC
    /// carries this is plumbing, and a capability list says what a product can
    /// do.
    #[serde(default)]
    pub app_use: bool,
    /// Extends that to the whole machine: screenshots of any window, synthetic
    /// input, the accessibility tree. Named for what the user is granting,
    /// because they will be asked — macOS prompts for Accessibility and Screen
    /// Recording, and the entry they see in System Settings is this product.
    #[serde(default)]
    pub computer_use: bool,
    /// Extends it to the in-app browser. Requires `browser`.
    #[serde(default)]
    pub browser_use: bool,
    /// Realtime visual / system-audio / microphone capture. Independent of
    /// `computerUse`. Omit the key, or leave every track false, for no
    /// provider, services, or entitlements.
    #[serde(default, skip_serializing_if = "MediaCaptureConfig::is_empty")]
    pub media_capture: MediaCaptureConfig,
}

/// Declared realtime-capture tracks. Each track is independently optional.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, Default)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MediaCaptureConfig {
    #[serde(default)]
    pub visual: bool,
    #[serde(default)]
    pub system_audio: bool,
    #[serde(default)]
    pub microphone: bool,
}

impl MediaCaptureConfig {
    pub fn is_enabled(&self) -> bool {
        self.visual || self.system_audio || self.microphone
    }

    pub fn is_empty(&self) -> bool {
        !self.is_enabled()
    }
}

impl CapabilitiesConfig {
    /// Whether anything needs the local control socket. Derived rather than
    /// declared: no product should have to know the transport's name to say
    /// what it wants.
    pub fn needs_control_socket(&self) -> bool {
        self.app_use_effective() || self.browser_use
    }

    /// Whether this product's own windows may be driven.
    ///
    /// `computerUse` implies it. Not for symmetry — because it already
    /// contains it: an agent that may screenshot any window and post input to
    /// any window can reach this product's through the wider door. Requiring
    /// both would add no protection and one failure mode, where a product
    /// declares `computerUse`, forgets `appUse`, and `myapp computer
    /// screenshot` works while `myapp screenshot` is refused.
    ///
    /// `browserUse` does not imply it: driving browser tabs reaches no native
    /// window, and "open pages, don't touch my chrome" is a real choice.
    pub fn app_use_effective(&self) -> bool {
        self.app_use || self.computer_use
    }

    pub fn media_capture_enabled(&self) -> bool {
        self.media_capture.is_enabled()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, Default)]
pub struct AppLinksConfig {
    /// Build-env hosts. Install-time signing reads this list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<String>,
    /// Every configured env, so the next launch can follow the service env.
    #[serde(
        default,
        rename = "hostsByEnv",
        skip_serializing_if = "AppLinkHostsByEnv::is_empty"
    )]
    pub hosts_by_env: AppLinkHostsByEnv,
}

/// Per-env App Link hosts retained in the package, same shape as [`LingxiaServers`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize)]
pub struct AppLinkHostsByEnv {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dev: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prod: Option<Vec<String>>,
}

impl AppLinkHostsByEnv {
    pub fn is_empty(&self) -> bool {
        self.dev.as_ref().is_none_or(Vec::is_empty) && self.prod.as_ref().is_none_or(Vec::is_empty)
    }

    pub fn get(&self, env: AppEnv) -> Option<&[String]> {
        match env {
            AppEnv::Dev => self.dev.as_deref(),
            AppEnv::Prod => self.prod.as_deref(),
        }
    }
}

/// Runtime half of `splash:`. Images and colors are platform resources; only
/// the minimum hold time is a runtime decision, and the upper bound is a
/// framework constant that hosts deliberately cannot configure.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SplashConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_duration: Option<u32>,
}

/// Default minimum hold, in milliseconds. Long enough that a fast first render
/// does not flash the cover, short enough not to feel like a delay.
pub const DEFAULT_SPLASH_MIN_DURATION_MS: u32 = 600;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct PanelsConfig {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<PanelItem>,
}

/// A physical dock side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelPosition {
    Left,
    Right,
    Top,
    Bottom,
}

/// A declared dock edge; `start` and `end` follow the display language's direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelEdge {
    Start,
    End,
    Top,
    Bottom,
}

impl PanelEdge {
    /// The physical side to dock at now, for the current display direction.
    pub fn position(self, right_to_left: bool) -> PanelPosition {
        match (self, right_to_left) {
            (Self::Start, false) | (Self::End, true) => PanelPosition::Left,
            (Self::Start, true) | (Self::End, false) => PanelPosition::Right,
            (Self::Top, _) => PanelPosition::Top,
            (Self::Bottom, _) => PanelPosition::Bottom,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct PanelItem {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub edge: PanelEdge,
    pub content: PanelContent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PanelContentKind {
    #[default]
    LxApp,
    Terminal,
}

impl PanelContentKind {
    pub fn is_lxapp(self) -> bool {
        self == PanelContentKind::LxApp
    }
}

fn is_lxapp_panel_content_kind(kind: &PanelContentKind) -> bool {
    kind.is_lxapp()
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct PanelContent {
    #[serde(default, skip_serializing_if = "is_lxapp_panel_content_kind")]
    pub kind: PanelContentKind,
    #[serde(rename = "appId")]
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub app_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<serde_json::Value>,
}

impl AppConfig {
    pub fn parse_and_validate(content: &str) -> Result<Self, AppContextError> {
        let mut config: Self = serde_json::from_str(content).map_err(|e| {
            AppContextError::InvalidJson(format!("Failed to parse app.json: {}", e))
        })?;
        config.theme = config.theme.take().and_then(ThemeConfig::normalized);
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<(), AppContextError> {
        if self.product_name.is_empty() {
            return Err(AppContextError::InvalidConfig(
                "productName is mandatory and cannot be empty".to_string(),
            ));
        }
        if self.product_version.is_empty() {
            return Err(AppContextError::InvalidConfig(
                "productVersion is mandatory and cannot be empty".to_string(),
            ));
        }
        Version::parse(&self.product_version).map_err(|_| {
            AppContextError::InvalidConfig(
                "productVersion must be a semantic version (major.minor.patch)".to_string(),
            )
        })?;
        if self.home_app_id.is_empty() != self.home_app_version.is_empty() {
            return Err(AppContextError::InvalidConfig(
                "homeAppId and homeAppVersion must either both be set or both be omitted"
                    .to_string(),
            ));
        }
        if !self.home_app_version.is_empty() {
            Version::parse(&self.home_app_version).map_err(|_| {
                AppContextError::InvalidConfig(
                    "homeAppVersion must be a semantic version (major.minor.patch)".to_string(),
                )
            })?;
        }
        if let Some(destination) = self.settings_destination.as_ref() {
            destination
                .validate()
                .map_err(AppContextError::InvalidConfig)?;
        }
        if let Some(network) = &self.private_network {
            network.validate().map_err(AppContextError::InvalidConfig)?;
        }
        validate_panels(self.panels.as_ref())
    }

    /// Resolve the display name for a locale: exact tag, then language,
    /// then `productName`.
    pub fn localized_product_name(&self, locale: &str) -> &str {
        resolve_localized_product_name(&self.product_name, &self.product_names, locale)
    }
}

static PRODUCT_NAME_LOCALE: OnceLock<fn() -> String> = OnceLock::new();

/// Locale used to pick `productNames` translations. Typically the effective
/// display language (`auto` → system, otherwise the in-app preference).
pub fn set_product_name_locale(source: fn() -> String) {
    let _ = PRODUCT_NAME_LOCALE.set(source);
}

pub fn set_app_config(config: AppConfig) -> Result<(), AppContextError> {
    if let Some(existing) = APP_CONFIG.get() {
        if existing == &config {
            return Ok(());
        }
        return Err(AppContextError::InvalidConfig(
            "app config is already initialized with different values".to_string(),
        ));
    }

    APP_CONFIG
        .set(config)
        .map_err(|_| {
            AppContextError::InvalidConfig(
                "app config was initialized concurrently with different values".to_string(),
            )
        })
        .map(|_| ())
}

/// What a product speaks when `lingxia.yaml` names no `languages`.
pub const DEFAULT_LANGUAGES: [&str; 2] = ["en-US", "zh-CN"];

impl AppConfig {
    /// [`Self::languages`], or the default when none are named.
    pub fn product_languages(&self) -> Vec<String> {
        if self.languages.is_empty() {
            DEFAULT_LANGUAGES
                .iter()
                .map(|tag| tag.to_string())
                .collect()
        } else {
            self.languages.clone()
        }
    }
}

pub fn app_config() -> Option<&'static AppConfig> {
    APP_CONFIG.get()
}

pub fn theme() -> Option<&'static ThemeConfig> {
    APP_CONFIG.get().and_then(|config| config.theme.as_ref())
}

/// Wall-clock origin for cold-start timing. First touched while the runtime
/// loads `app.json`, which is early enough to stand in for process start.
static STARTUP: std::sync::LazyLock<std::time::Instant> =
    std::sync::LazyLock::new(std::time::Instant::now);

/// Start the cold-start clock. Idempotent; call as early as possible.
pub fn mark_startup() {
    let _ = *STARTUP;
}

pub fn since_startup() -> std::time::Duration {
    STARTUP.elapsed()
}

/// Whether this launch has a launch face. Its visible time starts at
/// [`STARTUP`], because the OS frame already carries the same art.
static SPLASH_VISIBLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Note that this launch has a launch face, so the hold applies to it.
///
/// The face has been on screen since process start, not since this call: the
/// OS frame carries the same art, so the user has been looking at it from the
/// first frame the system composed. Charging the hold from when the runtime
/// *learned* about it would hold a picture that is already several hundred
/// milliseconds old — which is the launch feeling slow for no reason.
///
/// Idempotent: a warm relaunch that marks a second time must not restart the
/// hold, or the face would outstay a launch the user is already past.
pub fn mark_splash_visible() {
    SPLASH_VISIBLE.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// How long the launch face has been on screen, or `None` when this launch
/// has no launch face at all.
///
/// `None` — a host with no splash configured, or a platform that never
/// consults the splash (desktop, where the home-ready signal reveals the
/// first window) — means there is nothing on screen for a hold to protect,
/// and delaying the signal would only postpone real content.
///
/// Where the OS frame cannot carry the art (Android, whose system splash
/// offers a colour and an icon slot and nothing else) the face really does
/// begin at the app's own first draw, and that platform's overlay measures
/// its own hold from there.
pub fn splash_visible_for() -> Option<std::time::Duration> {
    SPLASH_VISIBLE
        .load(std::sync::atomic::Ordering::Relaxed)
        .then(since_startup)
}

static HOME_PRESENTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The launch face lifted or the first window was revealed. A tray-only launch
/// reaches this point when its hidden page loads, before the first click.
pub fn mark_home_presented() {
    HOME_PRESENTED.store(true, std::sync::atomic::Ordering::Release);
}

/// Whether [`mark_home_presented`] has happened in this process.
pub fn home_presented() -> bool {
    HOME_PRESENTED.load(std::sync::atomic::Ordering::Acquire)
}

const SPLASH_HOLD_CAP_MS: u32 = 6_000;

/// How long the splash must stay up before a ready signal may dismiss it.
pub fn splash_min_duration() -> std::time::Duration {
    let ms = APP_CONFIG
        .get()
        .and_then(|config| config.splash.as_ref())
        .and_then(|splash| splash.min_duration)
        .unwrap_or(DEFAULT_SPLASH_MIN_DURATION_MS)
        // Config used to reach the platforms only through this crate's own
        // hold, which the dismissal timeout bounded anyway; now a platform can
        // read the number and wait on it itself, so the documented upper bound
        // has to be real here.
        .min(SPLASH_HOLD_CAP_MS);
    std::time::Duration::from_millis(u64::from(ms))
}

/// One-shot handoff between the host's campaign selector and home-first-ready.
struct CampaignHandoff {
    pending: Option<(String, u32)>,
    closed: bool,
}

impl CampaignHandoff {
    const fn new() -> Self {
        Self {
            pending: None,
            closed: false,
        }
    }

    fn offer(&mut self, image_path: String, duration_ms: u32) -> bool {
        if self.closed {
            return false;
        }
        self.pending = Some((image_path, duration_ms));
        true
    }

    fn take_and_close(&mut self) -> Option<(String, u32)> {
        self.closed = true;
        self.pending.take()
    }
}

static CAMPAIGN_HANDOFF: std::sync::Mutex<CampaignHandoff> =
    std::sync::Mutex::new(CampaignHandoff::new());

/// Hold a resolved campaign until the launch face is ready to hand over.
/// Returns `false` when home already crossed that boundary and the late answer
/// was dropped.
pub fn set_pending_campaign(image_path: String, duration_ms: u32) -> bool {
    CAMPAIGN_HANDOFF
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .offer(image_path, duration_ms)
}

/// Take the campaign, if one arrived in time. Taking rather than reading:
/// the launch face hands over exactly once, and a campaign that missed that
/// moment must not surface later over real content.
pub fn take_pending_campaign() -> Option<(String, u32)> {
    CAMPAIGN_HANDOFF
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .take_and_close()
}

static HOST_PACK: std::sync::RwLock<Option<Arc<str>>> = std::sync::RwLock::new(None);

/// Published before the first chrome read, then before each live push.
pub fn set_host_theme_pack(pack: Option<Arc<str>>) {
    *HOST_PACK.write().unwrap_or_else(|error| error.into_inner()) = pack;
}

pub fn host_theme_pack() -> Option<Arc<str>> {
    HOST_PACK
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

pub fn product_name() -> Option<&'static str> {
    let config = APP_CONFIG.get()?;
    let locale = PRODUCT_NAME_LOCALE
        .get()
        .map(|source| source())
        .unwrap_or_default();
    Some(config.localized_product_name(&locale))
}

pub fn resolve_localized_product_name<'a>(
    default: &'a str,
    names: &'a BTreeMap<String, String>,
    locale: &str,
) -> &'a str {
    if names.is_empty() {
        return default;
    }
    let Some(canonical) = canonical_system_locale(locale) else {
        return default;
    };
    for candidate in locale_lookup_candidates(&canonical) {
        if let Some(name) = names.get(&candidate) {
            return name;
        }
        if let Some((_, name)) = names
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(&candidate))
        {
            return name;
        }
    }
    default
}

fn canonical_system_locale(locale: &str) -> Option<String> {
    let base = locale
        .split(['@', '.'])
        .next()
        .unwrap_or_default()
        .replace('_', "-");
    let trimmed = base.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = language_tags::LanguageTag::parse(trimmed).ok()?;
    parsed.validate().ok()?;
    parsed.canonicalize().ok().map(|tag| tag.into_string())
}

fn locale_lookup_candidates(canonical: &str) -> Vec<String> {
    let mut out = vec![canonical.to_string()];
    let parts: Vec<&str> = canonical.split('-').collect();
    if let Some(lang) = parts.first()
        && let Some(region) = parts
            .iter()
            .rev()
            .find(|part| part.len() == 2 && part.bytes().all(|b| b.is_ascii_alphabetic()))
    {
        let language_region = format!("{lang}-{region}");
        if !out.iter().any(|candidate| candidate == &language_region) {
            out.push(language_region);
        }
    }
    let mut rest = canonical;
    while let Some((head, _)) = rest.rsplit_once('-') {
        if !out.iter().any(|candidate| candidate == head) {
            out.push(head.to_string());
        }
        rest = head;
    }
    out
}

pub fn home_app_id() -> Option<&'static str> {
    APP_CONFIG
        .get()
        .map(|c| c.home_app_id.as_str())
        .filter(|value| !value.is_empty())
}

/// The hosts the product lets bundled guest `appid` reach, when it declared them.
pub fn guest_network(appid: &str) -> Option<&'static [String]> {
    APP_CONFIG
        .get()
        .and_then(|c| c.guest_network.get(appid))
        .map(Vec::as_slice)
}

pub fn home_app_version() -> Option<&'static str> {
    APP_CONFIG
        .get()
        .map(|c| c.home_app_version.as_str())
        .filter(|value| !value.is_empty())
}

pub fn product_version() -> Option<&'static str> {
    APP_CONFIG.get().map(|c| c.product_version.as_str())
}

pub fn lingxia_id() -> Option<&'static str> {
    APP_CONFIG
        .get()
        .and_then(|c| c.lingxia_id.as_deref())
        .filter(|s| !s.is_empty())
}

/// Active host env baked into the running build. Defaults to [`AppEnv::Prod`]
/// before [`set_app_config`] is called and when `app.json` omits `env`.
pub fn env() -> AppEnv {
    APP_CONFIG.get().map(|c| c.env).unwrap_or_default()
}

pub fn notifications_enabled() -> bool {
    APP_CONFIG
        .get()
        .and_then(|c| c.capabilities.as_ref())
        .map(|capabilities| capabilities.notifications)
        .unwrap_or(false)
}

pub fn browser_enabled() -> bool {
    APP_CONFIG
        .get()
        .and_then(|config| config.capabilities.as_ref())
        .map(|capabilities| capabilities.browser)
        .unwrap_or(false)
}

/// The declared capability block, when this product shipped one.
fn capabilities_config() -> Option<&'static CapabilitiesConfig> {
    APP_CONFIG
        .get()
        .and_then(|config| config.capabilities.as_ref())
}

pub fn proxy_enabled() -> bool {
    APP_CONFIG
        .get()
        .and_then(|config| config.capabilities.as_ref())
        .map(|capabilities| capabilities.proxy)
        .unwrap_or(false)
}

pub fn autostart_enabled() -> bool {
    APP_CONFIG
        .get()
        .and_then(|c| c.capabilities.as_ref())
        .map(|capabilities| capabilities.autostart)
        .unwrap_or(false)
}

pub fn terminal_enabled() -> bool {
    APP_CONFIG
        .get()
        .and_then(|c| c.capabilities.as_ref())
        .map(|capabilities| capabilities.terminal)
        .unwrap_or(false)
}

/// What the host *binary* was compiled with, recorded once at boot.
///
/// A capability is available only when the build carries it and the app
/// declares it in `lingxia.yaml`; the declaration accessors above answer the
/// second half. Defaults to all-false so a host that never records its build
/// (tests, tools) reports nothing rather than over-promising.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HostBuild {
    pub webview: bool,
    pub browser: bool,
    pub terminal: bool,
    pub proxy: bool,
    /// `lx.automation`, a development capability.
    pub automation: bool,
}

static HOST_BUILD: OnceLock<HostBuild> = OnceLock::new();

/// Records the host build's capabilities. Idempotent; the first call wins.
pub fn set_host_build(build: HostBuild) {
    let _ = HOST_BUILD.set(build);
}

pub fn host_build() -> HostBuild {
    HOST_BUILD.get().copied().unwrap_or_default()
}

/// Whether the boot recorded the build yet. Lets a consumer assert it is not
/// reading the all-false default before `set_host_build` ran.
pub fn host_build_recorded() -> bool {
    HOST_BUILD.get().is_some()
}

/// The one place each host capability is decided. `lx.supports()`, the FFI
/// capability bitmask, and the optional `lx.*` members all read these, so they
/// cannot drift apart.
pub mod capability {
    /// What the binary carries, independent of what an app declared. The
    /// native SDKs' capability bitmask reports this.
    pub mod build {
        pub fn browser() -> bool {
            super::super::host_build().browser
        }

        pub fn terminal() -> bool {
            super::super::host_build().terminal
        }

        pub fn proxy() -> bool {
            super::super::host_build().proxy
        }

        pub fn automation() -> bool {
            super::super::host_build().automation
        }

        /// Local notification API (`lx.host.notification`). Every host that
        /// implements the trait; iOS/Harmony still also use the yaml flag for
        /// their existing remote-push bootstrap.
        pub fn notifications() -> bool {
            cfg!(any(
                target_os = "macos",
                target_os = "windows",
                target_os = "ios",
                target_os = "android",
                all(target_os = "linux", target_env = "ohos"),
            ))
        }
    }

    /// The Runner has no capability block and uses its built-in backend.
    pub fn webview() -> bool {
        super::host_build().webview && super::capabilities_config().is_none_or(|c| c.webview)
    }

    /// Managed browser tabs and the browser shell.
    pub fn browser() -> bool {
        build::browser() && super::browser_enabled()
    }

    /// Local notification API. Presence also requires the yaml flag; iOS/Harmony
    /// push bootstrap still reads [`super::notifications_enabled`] directly.
    pub fn notifications() -> bool {
        build::notifications() && super::notifications_enabled()
    }

    /// Driving this product's own windows and its command line. `computerUse`
    /// already contains it, so it answers for both — the same rule the local
    /// control surface enforces.
    pub fn app_use() -> bool {
        super::capabilities_config()
            .map(|capabilities| capabilities.app_use_effective())
            .unwrap_or(false)
    }

    /// Driving the whole machine: screenshots, synthetic input, the a11y tree.
    pub fn computer_use() -> bool {
        super::capabilities_config()
            .map(|capabilities| capabilities.computer_use)
            .unwrap_or(false)
    }

    /// Driving the in-app browser's tabs. `capabilities.browser` is the
    /// prerequisite — there is nothing to drive without the engine — so both
    /// have to be on. The declared flag alone would let `lx.supports` lie.
    pub fn browser_use() -> bool {
        browser()
            && super::capabilities_config()
                .map(|capabilities| capabilities.browser_use)
                .unwrap_or(false)
    }

    /// Whether `appid` may record; `granted` is whether it is home or holds the `microphone`
    /// privilege by name.
    pub fn audio_record(appid: &str, granted: bool) -> bool {
        super::is_registered_runner()
            || super::capabilities_config().is_some_and(|caps| {
                !caps.audio_record.is_off() && (granted || caps.audio_record.lists(appid))
            })
    }

    /// Realtime capture tracks declared by the host.
    pub fn media_capture() -> bool {
        super::capabilities_config()
            .map(|capabilities| capabilities.media_capture_enabled())
            .unwrap_or(false)
    }

    /// The in-app browser's HTTP proxy. `capabilities.proxy` declares it and
    /// `capabilities.browser` is its prerequisite — a proxy with nothing to
    /// proxy is not a capability — so both have to be on.
    pub fn proxy() -> bool {
        build::proxy() && super::proxy_enabled() && super::browser_enabled()
    }
}

pub fn app_state_dir(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(APP_STATE_DIR)
}

pub fn app_state_file(app_data_dir: &Path, name: &str) -> PathBuf {
    app_state_dir(app_data_dir).join(name)
}

fn validate_panels(panels: Option<&PanelsConfig>) -> Result<(), AppContextError> {
    let Some(panels) = panels else {
        return Ok(());
    };

    let mut ids = HashSet::new();
    let mut app_ids = HashSet::new();

    for item in &panels.items {
        if item.id.is_empty() {
            return Err(AppContextError::InvalidConfig(
                "panels.items[].id cannot be empty".to_string(),
            ));
        }
        if item.label.is_empty() {
            return Err(AppContextError::InvalidConfig(format!(
                "panel '{}' label cannot be empty",
                item.id
            )));
        }
        if item.content.kind == PanelContentKind::LxApp && item.content.app_id.is_empty() {
            return Err(AppContextError::InvalidConfig(format!(
                "panel '{}' content.appId cannot be empty",
                item.id
            )));
        }
        if !ids.insert(item.id.clone()) {
            return Err(AppContextError::InvalidConfig(format!(
                "duplicate panel id '{}'",
                item.id
            )));
        }
        if item.content.kind == PanelContentKind::LxApp
            && !app_ids.insert(item.content.app_id.clone())
        {
            return Err(AppContextError::InvalidConfig(format!(
                "panel appId '{}' must be unique",
                item.content.app_id
            )));
        }
    }

    Ok(())
}

/// Browser chrome preferences, independent of capability grants.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserChromeConfig {
    /// The host bundles `app.lingxia.browser` (`browser.webui`); without it the chrome hides
    /// History, Bookmarks, Downloads and the browser's own Settings.
    #[serde(rename = "systemPages", default)]
    pub system_pages: bool,
}
pub fn browser_system_pages_enabled() -> bool {
    app_config().is_some_and(|config| config.browser.system_pages)
}

#[cfg(test)]
mod browser_chrome_tests {
    use super::*;

    #[test]
    fn system_pages_default_off_and_explicit_true_roundtrips() {
        let default: BrowserChromeConfig = serde_json::from_str("{}").unwrap();
        assert!(!default.system_pages);
        let bundled: BrowserChromeConfig = serde_json::from_str(r#"{"systemPages":true}"#).unwrap();
        assert!(bundled.system_pages);
        assert_eq!(serde_json::to_value(bundled).unwrap()["systemPages"], true);
    }
}

#[cfg(test)]
mod runner_identity_tests {
    use super::runner_identity;

    #[test]
    fn native_runner_identity_survives_missing_or_empty_environment() {
        assert!(runner_identity(true, None));
        assert!(runner_identity(true, Some("")));
        assert!(runner_identity(true, Some("  ")));
        assert!(runner_identity(false, Some("1")));
        assert!(!runner_identity(false, None));
        assert!(!runner_identity(false, Some("")));
        assert!(!runner_identity(false, Some("  ")));
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AppConfig, AppContextError, AudioRecordConfig, CampaignHandoff, CapabilitiesConfig,
        PanelEdge, PanelPosition, SettingsDestination, ThemeConfig, set_app_config,
    };

    #[test]
    fn audio_record_is_a_switch_or_the_guests_it_lists() {
        let read = |json: &str| serde_json::from_str::<CapabilitiesConfig>(json).unwrap();
        for off in ["{}", r#"{"audioRecord":false}"#, r#"{"audioRecord":[]}"#] {
            assert!(read(off).audio_record.is_off(), "{off}");
        }
        let on = read(r#"{"audioRecord":true}"#);
        assert!(!on.audio_record.is_off() && !on.audio_record.lists("guest"));
        let listed = read(r#"{"audioRecord":["guest"]}"#);
        assert!(listed.audio_record.lists("guest") && !listed.audio_record.lists("other"));
        assert_eq!(
            AudioRecordConfig::default(),
            AudioRecordConfig::Declared(false)
        );
        assert!(serde_json::from_str::<CapabilitiesConfig>(r#"{"audioRecord":"guest"}"#).is_err());
    }

    #[test]
    fn panel_start_and_end_follow_the_display_direction() {
        assert_eq!(PanelEdge::Start.position(false), PanelPosition::Left);
        assert_eq!(PanelEdge::End.position(false), PanelPosition::Right);
        assert_eq!(PanelEdge::Start.position(true), PanelPosition::Right);
        assert_eq!(PanelEdge::End.position(true), PanelPosition::Left);
        assert_eq!(PanelEdge::Top.position(true), PanelPosition::Top);
    }
    use std::collections::BTreeMap;

    fn test_config(product_name: &str) -> AppConfig {
        AppConfig {
            product_name: product_name.to_string(),
            product_names: Default::default(),
            languages: Vec::new(),
            sdk_text: Default::default(),
            product_version: "1.0.0".to_string(),
            lingxia_id: Some("lingxia".to_string()),
            lingxia_server: None,
            lingxia_servers: Default::default(),
            env: super::AppEnv::Prod,
            home_app_id: "home".to_string(),
            home_app_version: "1.0.0".to_string(),
            splash: None,
            dev_ws_url: None,
            dev_bundle_base_url: None,
            dev_pairing: None,
            app_links: None,
            theme: None,
            settings_destination: None,
            browser: Default::default(),
            capabilities: None,
            panels: None,
            guest_surfaces: Vec::new(),
            update_trusted_public_keys: Vec::new(),
            update_channel: None,
            update_channels: BTreeMap::new(),
            update_check_interval_secs: None,
            store_listing_ids: BTreeMap::new(),
            private_network: None,
            guest_network: BTreeMap::new(),
        }
    }

    #[test]
    fn set_app_config_rejects_mismatched_value_after_initialization() {
        let cfg = test_config("LingXia");
        assert!(set_app_config(cfg.clone()).is_ok());
        assert!(set_app_config(cfg).is_ok());
        let err = set_app_config(test_config("Other")).unwrap_err();
        assert!(matches!(err, AppContextError::InvalidConfig(_)));
    }

    #[test]
    fn parse_and_validate_reads_lingxia_servers() {
        let config = AppConfig::parse_and_validate(
            r#"{
                "productName": "Demo",
                "productVersion": "1.0.0",
                "env": "prod",
                "lingxiaServer": "https://prod.example",
                "lingxiaServers": {
                    "dev": "https://dev.example",
                    "prod": "https://prod.example"
                }
            }"#,
        )
        .expect("app.json with lingxiaServers");
        assert_eq!(config.env, super::AppEnv::Prod);
        assert_eq!(
            config.lingxia_server.as_deref(),
            Some("https://prod.example")
        );
        assert_eq!(
            config.lingxia_servers.get(super::AppEnv::Dev),
            Some("https://dev.example")
        );
        assert_eq!(
            config.lingxia_servers.get(super::AppEnv::Prod),
            Some("https://prod.example")
        );
    }

    #[test]
    fn parse_and_validate_reads_update_trusted_public_keys() {
        let config = AppConfig::parse_and_validate(
            r#"{
                "productName": "Demo",
                "productVersion": "1.0.0",
                "updateTrustedPublicKeys": ["6kpsY-KcUgq-9VB7Ey7F-ZVHdq6-vnuSQh7qaRRG0iw"]
            }"#,
        )
        .expect("app.json with update keys");
        assert_eq!(
            config.update_trusted_public_keys,
            vec!["6kpsY-KcUgq-9VB7Ey7F-ZVHdq6-vnuSQh7qaRRG0iw".to_string()]
        );
    }

    #[test]
    fn parse_and_validate_reads_update_check_interval() {
        let parse = |extra: &str| {
            AppConfig::parse_and_validate(&format!(
                r#"{{ "productName": "Demo", "productVersion": "1.0.0"{extra} }}"#
            ))
            .expect("app.json")
        };
        assert_eq!(parse("").update_check_interval(), None);
        assert_eq!(
            parse(r#", "updateCheckIntervalSecs": 21600"#).update_check_interval(),
            Some(std::time::Duration::from_secs(21_600))
        );
        assert_eq!(
            parse(r#", "updateCheckIntervalSecs": 0"#).update_check_interval(),
            None
        );
    }

    #[test]
    fn parse_and_validate_reads_update_channels() {
        let config = AppConfig::parse_and_validate(
            r#"{
                "productName": "Demo",
                "productVersion": "1.0.0",
                "updateChannel": "direct",
                "updateChannels": { "ios": "store", "android": "direct" }
            }"#,
        )
        .expect("app.json with update channels");
        assert_eq!(config.update_channel, Some(super::UpdateChannel::Direct));
        assert_eq!(
            config.update_channels.get("ios").copied(),
            Some(super::UpdateChannel::Store)
        );
    }

    #[test]
    fn parse_and_validate_reads_store_listing_ids() {
        let config = AppConfig::parse_and_validate(
            r#"{
                "productName": "Demo",
                "productVersion": "1.0.0",
                "storeListingIds": { "ios": "1234567890", "macos": "987" }
            }"#,
        )
        .expect("app.json with store listing ids");
        assert_eq!(
            config.store_listing_ids.get("ios").map(String::as_str),
            Some("1234567890")
        );
        assert_eq!(
            config.store_listing_ids.get("macos").map(String::as_str),
            Some("987")
        );
    }

    #[test]
    fn host_without_home_lxapp_is_valid() {
        let mut config = test_config("Web Host");
        config.home_app_id.clear();
        config.home_app_version.clear();

        let json = serde_json::to_string(&config).unwrap();
        assert!(!json.contains("homeAppId"));
        assert!(!json.contains("homeAppVersion"));
        assert!(AppConfig::parse_and_validate(&json).is_ok());
    }

    #[test]
    fn home_lxapp_identity_must_be_complete() {
        let mut config = test_config("Broken Host");
        config.home_app_version.clear();

        let error = config.validate().unwrap_err();
        assert!(matches!(error, AppContextError::InvalidConfig(_)));
    }

    #[test]
    fn theme_rejects_colour_keys() {
        for theme in [
            r##"{ "light": { "accentColor": "#A1B2C3" } }"##,
            r##"{ "dark": { "separatorColor": "#343840" } }"##,
        ] {
            let json = format!(
                r#"{{ "productName": "Theme Test", "productVersion": "1.0.0", "theme": {theme} }}"#
            );
            assert!(AppConfig::parse_and_validate(&json).is_err(), "{theme}");
        }
    }

    #[test]
    fn missing_env_defaults_to_prod() {
        let config = AppConfig::parse_and_validate(
            r#"{
                "productName": "Env Test",
                "productVersion": "1.0.0"
            }"#,
        )
        .expect("valid app.json");
        assert_eq!(config.env, super::AppEnv::Prod);
    }

    #[test]
    fn env_version_is_not_an_alias_for_env() {
        let config = AppConfig::parse_and_validate(
            r#"{
                "productName": "Env Test",
                "productVersion": "1.0.0",
                "envVersion": "developer"
            }"#,
        )
        .expect("unknown fields are ignored; missing env is prod");
        assert_eq!(config.env, super::AppEnv::Prod);
    }

    #[test]
    fn env_rejects_channel_names() {
        for env in ["developer", "preview", "release"] {
            let json = format!(
                r#"{{ "productName": "Env Test", "productVersion": "1.0.0", "env": "{env}" }}"#
            );
            assert!(
                AppConfig::parse_and_validate(&json).is_err(),
                "env={env} must not parse"
            );
        }
    }

    #[test]
    fn default_appearance_parses_and_round_trips() {
        let config = AppConfig::parse_and_validate(
            r#"{
                "productName": "Theme Test",
                "productVersion": "1.0.0",
                "theme": { "defaultAppearance": "dark" }
            }"#,
        )
        .expect("valid default appearance");
        let theme = config
            .theme
            .as_ref()
            .expect("a theme with only a default is kept");
        assert_eq!(
            theme.default_appearance,
            Some(super::AppearancePreference::Dark)
        );

        let json = serde_json::to_value(&config).expect("serialize app config");
        assert_eq!(json["theme"]["defaultAppearance"], "dark");
    }

    #[test]
    fn default_appearance_rejects_values_outside_auto_light_dark() {
        let json = r#"{
            "productName": "Theme Test",
            "productVersion": "1.0.0",
            "theme": { "defaultAppearance": "black" }
        }"#;
        assert!(AppConfig::parse_and_validate(json).is_err());
    }

    #[test]
    fn an_explicit_auto_default_normalizes_like_no_default() {
        let theme: ThemeConfig =
            serde_json::from_str(r#"{ "defaultAppearance": "auto" }"#).expect("parse theme");
        assert!(theme.normalized().is_none());
        let written: ThemeConfig = serde_json::from_str(r#"{ "written": {} }"#).unwrap();
        assert!(written.normalized().unwrap().written.is_some());

        let theme: ThemeConfig = serde_json::from_str(
            r##"{ "defaultAppearance": "auto", "pack": { "name": "ocean", "version": 1 } }"##,
        )
        .expect("parse theme");
        let theme = theme.normalized().expect("a pack keeps the theme");
        assert_eq!(theme.default_appearance, None);
    }

    #[test]
    fn settings_destination_is_optional_and_round_trips_all_variants() {
        let config = test_config("Settings Test");
        let json = serde_json::to_value(&config).expect("serialize config without destination");
        assert!(json.get("settingsDestination").is_none());

        let variants = [
            serde_json::json!({
                "kind": "controlAppPage",
                "appId": "com.example.control",
                "page": "settings",
                "query": { "tab": "general", "enabled": true, "count": 2, "empty": null }
            }),
            serde_json::json!({
                "kind": "browserControlPage",
                "route": "/settings/privacy",
                "query": { "source": "menu" }
            }),
            serde_json::json!({ "kind": "nativeAction", "actionId": "openPreferences" }),
        ];

        for destination_json in variants {
            let destination: SettingsDestination =
                serde_json::from_value(destination_json.clone()).expect("decode destination");
            destination.validate().expect("valid destination");
            assert_eq!(
                serde_json::to_value(destination).expect("encode destination"),
                destination_json
            );
        }
    }

    #[test]
    fn settings_destination_schema_and_values_are_strict() {
        for destination in [
            serde_json::json!({
                "kind": "controlAppPage",
                "appId": "control",
                "page": "settings",
                "extra": true
            }),
            serde_json::json!({ "kind": "browserControlPage", "route": "/settings", "appId": "wrong" }),
            serde_json::json!({ "kind": "nativeAction", "actionId": "open", "query": {} }),
        ] {
            assert!(
                serde_json::from_value::<SettingsDestination>(destination).is_err(),
                "unknown fields must be rejected"
            );
        }

        for destination in [
            serde_json::json!({ "kind": "controlAppPage", "appId": " ", "page": "settings" }),
            serde_json::json!({ "kind": "controlAppPage", "appId": "control", "page": "" }),
            serde_json::json!({ "kind": "browserControlPage", "route": " " }),
            serde_json::json!({ "kind": "nativeAction", "actionId": "" }),
            serde_json::json!({
                "kind": "browserControlPage",
                "route": "/settings",
                "query": { " ": "value" }
            }),
            serde_json::json!({
                "kind": "browserControlPage",
                "route": "/settings",
                "query": { "nested": { "not": "scalar" } }
            }),
        ] {
            let app_json = serde_json::json!({
                "productName": "Settings Test",
                "productVersion": "1.0.0",
                "settingsDestination": destination
            });
            let error = AppConfig::parse_and_validate(&app_json.to_string())
                .expect_err("invalid settings destination");
            assert!(matches!(error, AppContextError::InvalidConfig(_)));
        }
    }

    #[test]
    fn campaign_handoff_drops_an_answer_after_home_is_ready() {
        let mut handoff = CampaignHandoff::new();
        assert!(handoff.offer("first.png".to_string(), 1_500));
        assert_eq!(
            handoff.take_and_close(),
            Some(("first.png".to_string(), 1_500))
        );
        assert!(!handoff.offer("late.png".to_string(), 3_000));
        assert_eq!(handoff.take_and_close(), None);
    }

    #[test]
    fn localized_product_name_matches_exact_then_language_then_default() {
        let mut names = std::collections::BTreeMap::new();
        names.insert("zh-CN".to_string(), "我的应用".to_string());
        names.insert("en-US".to_string(), "My App".to_string());
        assert_eq!(
            super::resolve_localized_product_name("My App", &names, "zh-CN"),
            "我的应用"
        );
        assert_eq!(
            super::resolve_localized_product_name("My App", &names, "zh_CN.UTF-8"),
            "我的应用"
        );
        assert_eq!(
            super::resolve_localized_product_name("My App", &names, "zh-Hans-CN"),
            "我的应用"
        );
        assert_eq!(
            super::resolve_localized_product_name("My App", &names, "en-US"),
            "My App"
        );
        assert_eq!(
            super::resolve_localized_product_name("My App", &names, "fr-FR"),
            "My App"
        );
    }
}
