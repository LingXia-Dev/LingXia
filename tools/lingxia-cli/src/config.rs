use anyhow::{Context, Result, anyhow};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use serde_yaml_ng as yaml;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;

pub const HOST_CONFIG_FILE: &str = "lingxia.yaml";
/// Where a host project keeps the lingxia.yaml schema; the scaffold's first line names it.
pub const EDITOR_SCHEMA: &str = ".lingxia/lingxia.schema.json";

/// The schema of lingxia.yaml as this CLI reads it.
pub fn schema() -> serde_json::Value {
    let mut schema = schemars::schema_for!(LingXiaConfig);
    schema.insert("title".into(), "lingxia.yaml".into());
    let mut schema = serde_json::to_value(schema).expect("a schema is JSON");
    let surface = &mut schema["$defs"]["SurfaceDecl"];
    surface["if"] = json!({ "required": ["url"], "properties": { "url": { "type": "string" } } });
    surface["then"] = json!({ "properties": { "role": { "const": "main" } } });
    schema
}

/// Writes [`EDITOR_SCHEMA`] and the one of `themes/` under `root` when they differ, so the editor
/// checks the files against the CLI that builds them.
pub fn write_editor_schema(root: &Path) -> Result<()> {
    crate::theme::write_schema(root)?;
    let text = serde_json::to_string_pretty(&schema())? + "\n";
    write_schema_file(root, EDITOR_SCHEMA, &text)
}

/// Writes `text` to `file` under `root` unless it is there already.
pub(crate) fn write_schema_file(root: &Path, file: &str, text: &str) -> Result<()> {
    let path = root.join(file);
    if fs::read_to_string(&path).is_ok_and(|current| current == text) {
        return Ok(());
    }
    fs::create_dir_all(path.parent().expect("a relative path with a parent"))?;
    fs::write(&path, text).with_context(|| format!("Failed to write {}", path.display()))
}
const AUTHORING_PLATFORMS: &[&str] = &["macos", "windows", "ios", "android", "harmony"];
const DESKTOP_SURFACE_PLATFORMS: &[&str] = &["macos", "windows"];
const CONTENT_AGNOSTIC_MAIN_PLATFORMS: &[&str] = &["macos", "windows"];

/// Host project configuration (native app project)
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LingXiaConfig {
    /// Host app settings used to generate `app.json` at build time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<HostAppConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub android: Option<AndroidConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ios: Option<IosConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub macos: Option<MacosConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub harmony: Option<HarmonyConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub windows: Option<WindowsConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub features: Option<FeaturesConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<CapabilitiesConfig>,
    /// The product's theme (`themes/<id>.json`) and default appearance.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<ProductTheme>,
    /// Static destination used by host-owned Settings affordances.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings_destination: Option<SettingsDestination>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub browser: Option<BrowserConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal: Option<TerminalConfig>,
    /// Generated UI structure (`ui.json`). Built from `surfaces` at load time;
    /// never authored directly.
    #[serde(skip)]
    pub generated_ui: Option<Value>,
    /// Top-level `surfaces:` — the UI authoring format. Mapped into `ui` during
    /// `load`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surfaces: Option<Vec<SurfaceDecl>>,
    #[serde(rename = "appLinks", skip_serializing_if = "Option::is_none")]
    pub app_links: Option<AppLinksConfig>,
    #[serde(rename = "webCredentials", skip_serializing_if = "Option::is_none")]
    pub web_credentials: Option<WebCredentialsConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resources: Option<ResourcesConfig>,
    /// Launch screen: a static platform splash generated at build time plus a
    /// runtime overlay the SDK keeps up until the home page's first render.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub splash: Option<SplashConfig>,
    /// Directory of host assets (relative to the project root), packaged
    /// into every platform build and readable at runtime through
    /// `lingxia::assets`. Rides each platform's asset pipeline — store
    /// thinning, lazy loading — where bytes embedded in the native library
    /// cannot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assets: Option<String>,
    /// In-app update trust and distribution channel. Production direct updates
    /// require 1 or 2 `trustedPublicKeys`; a store-only version signal without
    /// a package does not need them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update: Option<UpdateSigningConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateSigningConfig {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trusted_public_keys: Vec<String>,
    /// Default channel for platforms not listed in `platforms`.
    /// Omit to keep each platform's compile default (`direct` except
    /// iOS / HarmonyOS, which are `store`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<lingxia_host_config::UpdateChannel>,
    /// Per-platform `store` | `direct`. Locks this *build*, not the product:
    /// flip Android to `store` on the Play-signed package after listing.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub platforms: BTreeMap<String, lingxia_host_config::UpdateChannel>,
    /// How often a running process re-checks the host app and home lxapp,
    /// such as `30m`, `6h` or `1d`. A failed check also waits this long.
    /// Omit to check once per process.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_interval: Option<String>,
}

/// Shortest `update.checkInterval`, so a fleet cannot poll the feed every minute.
const MIN_UPDATE_CHECK_INTERVAL_SECS: u64 = 15 * 60;

impl UpdateSigningConfig {
    /// `checkInterval` in seconds, or `None` when omitted.
    pub fn check_interval_secs(&self) -> Result<Option<u64>> {
        let Some(raw) = self.check_interval.as_deref() else {
            return Ok(None);
        };
        let invalid = || {
            anyhow!(
                "update.checkInterval `{raw}` must be a number with m, h or d, such as 30m, 6h or 1d"
            )
        };
        let text = raw.trim();
        let unit = text.chars().last().ok_or_else(invalid)?;
        let scale = match unit {
            'm' => 60,
            'h' => 60 * 60,
            'd' => 24 * 60 * 60,
            _ => return Err(invalid()),
        };
        let count: u64 = text[..text.len() - 1].parse().map_err(|_| invalid())?;
        let secs = count.checked_mul(scale).ok_or_else(invalid)?;
        if secs < MIN_UPDATE_CHECK_INTERVAL_SECS {
            return Err(anyhow!(
                "update.checkInterval `{raw}` is below the 15m minimum"
            ));
        }
        Ok(Some(secs))
    }

    pub fn validate(&self) -> Result<()> {
        self.check_interval_secs()?;
        for platform in self.platforms.keys() {
            if !AUTHORING_PLATFORMS.contains(&platform.as_str()) {
                return Err(anyhow!(
                    "update.platforms.{platform} is not a host platform; expected {}",
                    AUTHORING_PLATFORMS.join(", ")
                ));
            }
        }
        match self.trusted_public_keys.len() {
            0..=2 => Ok(()),
            _ => Err(anyhow!("update.trustedPublicKeys allows at most two keys")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SplashConfig {
    /// The launch art (PNG), path relative to the project root. Rendered
    /// full-screen (aspect-fill) as the app's first frame on every cold
    /// start, and carried by the OS launch frame itself where the platform
    /// allows it (HarmonyOS start window, iOS launch storyboard) — so the
    /// launch reads as "tap the icon, see the art", with no handoff to see.
    /// Omit for a placeholder-only launch. One image, drawn in every
    /// appearance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// The brand mark (PNG) shown centered on the launch placeholder, at the
    /// pixel size it should occupy on screen, path relative to the project
    /// root. OS launch frames draw small images unscaled — the one form
    /// their compositors keep sharp, where any full-bleed bitmap goes soft.
    /// Used where the frame accepts a custom image (HarmonyOS
    /// `startWindowIcon`, iOS `UILaunchScreen`); Android 12+ keeps the real
    /// app icon, whose launcher-zoom morph must not be broken.
    ///
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
    /// Minimum time the launch face stays on screen, in milliseconds
    /// (default 600), measured from process start — the OS frame is already
    /// showing the same art, so the user has been looking at it since before
    /// this process could count.
    /// The hard upper bound is a framework constant and deliberately not
    /// configurable — a splash that can be configured to never leave is a
    /// failure mode, not a feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_duration: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FeaturesConfig {
    #[serde(default = "default_true")]
    pub app_service: bool,
    #[serde(default)]
    pub devtools: bool,
    /// Release builds compile the View's per-frame crates for speed rather than size:
    /// smoother GPU pages for about 1.6 MB more library.
    #[serde(default)]
    pub fast_view: bool,
}

impl Default for FeaturesConfig {
    fn default() -> Self {
        Self {
            app_service: true,
            devtools: false,
            fast_view: false,
        }
    }
}

// One shared definition with the runtime (which reads it back from app.json),
// so a capability can never exist on one side only.
pub use lingxia_host_config::{CapabilitiesConfig, SettingsDestination, ThemeConfig};

/// `theme` in lingxia.yaml: a theme id (`theme: ocean`), or a map with `id` and
/// `defaultAppearance`. The id may be left out when `themes/` holds one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProductThemeFields {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_appearance: Option<lingxia_host_config::AppearancePreference>,
    #[serde(default, skip_serializing)]
    #[schemars(skip)]
    pub light: Option<ColoursInThemeFiles>,
    #[serde(default, skip_serializing)]
    #[schemars(skip)]
    pub dark: Option<ColoursInThemeFiles>,
}

/// `theme.light` / `theme.dark`: always an error naming where colours live.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColoursInThemeFiles;

impl<'de> Deserialize<'de> for ColoursInThemeFiles {
    fn deserialize<D: serde::Deserializer<'de>>(_: D) -> Result<Self, D::Error> {
        Err(serde::de::Error::custom(
            "theme colours come from themes/<id>.json (`lingxia theme new themes/<id>.json`)",
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
#[serde(transparent)]
pub struct ProductTheme(pub ProductThemeFields);

impl<'de> Deserialize<'de> for ProductTheme {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = ProductTheme;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a theme id, or a map with id and defaultAppearance")
            }
            fn visit_str<E: serde::de::Error>(self, id: &str) -> Result<ProductTheme, E> {
                Ok(ProductTheme(ProductThemeFields {
                    id: Some(id.to_owned()),
                    ..Default::default()
                }))
            }
            fn visit_map<M: serde::de::MapAccess<'de>>(
                self,
                map: M,
            ) -> Result<ProductTheme, M::Error> {
                ProductThemeFields::deserialize(serde::de::value::MapAccessDeserializer::new(map))
                    .map(ProductTheme)
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

impl schemars::JsonSchema for ProductTheme {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "ProductTheme".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let fields = generator.subschema_for::<ProductThemeFields>();
        schemars::json_schema!({
            "description": "A theme id (`themes/<id>.json`), or a map with `id` and `defaultAppearance`.",
            "anyOf": [{ "type": "string" }, fields]
        })
    }
}

impl ProductTheme {
    pub fn id(&self) -> Option<&str> {
        self.0.id.as_deref()
    }

    /// The runtime's half: colours and the default appearance; the pack is added at build.
    pub fn runtime(&self) -> Option<ThemeConfig> {
        ThemeConfig {
            default_appearance: self.0.default_appearance,
            pack: None,
            written: None,
        }
        .normalized()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BrowserConfig {
    /// Empty enables every target; a phone-only browser must not pull its
    /// native runtime into desktop builds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platforms: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webui: Option<LxappSourceConfig>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TerminalConfig {
    /// The `app.lingxia.terminal-settings` lxapp; without it the host has no settings screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<LxappSourceConfig>,
}

/// Where a host-supplied system lxapp comes from: a project-relative `path`, or a prebuilt npm `package`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LxappSourceConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppLinksConfig {
    /// DNS hosts accepted as App Links. A list applies to every env; a
    /// `{dev?, prod?}` map selects per env, matching `app.lingxiaServer`.
    #[serde(default, skip_serializing_if = "AppLinkHosts::is_empty")]
    pub hosts: AppLinkHosts,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WebCredentialsConfig {
    /// DNS hosts whose saved passwords the system password manager offers in
    /// this app. Same shape as `appLinks.hosts`.
    #[serde(default, skip_serializing_if = "AppLinkHosts::is_empty")]
    pub hosts: AppLinkHosts,
}

/// App-link hosts. `Single` applies the same list to every env; `PerEnv`
/// selects per-env lists. Same untagged shape as [`LingxiaServer`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(untagged)]
pub enum AppLinkHosts {
    Single(Vec<String>),
    PerEnv(PerEnvHosts),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PerEnvHosts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dev: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prod: Option<Vec<String>>,
}

impl Default for AppLinkHosts {
    fn default() -> Self {
        Self::Single(Vec::new())
    }
}

impl AppLinkHosts {
    /// Hosts that apply to `version`. `Single` always returns the same list;
    /// `PerEnv` returns that env's list, or empty if it was omitted.
    pub fn for_env(&self, version: AppEnv) -> &[String] {
        match self {
            AppLinkHosts::Single(hosts) => hosts.as_slice(),
            AppLinkHosts::PerEnv(per) => match version {
                AppEnv::Dev => per.dev.as_deref().unwrap_or(&[]),
                AppEnv::Prod => per.prod.as_deref().unwrap_or(&[]),
            },
        }
    }

    pub fn is_empty(&self) -> bool {
        match self {
            AppLinkHosts::Single(hosts) => hosts.is_empty(),
            AppLinkHosts::PerEnv(per) => {
                per.dev.as_ref().is_none_or(Vec::is_empty)
                    && per.prod.as_ref().is_none_or(Vec::is_empty)
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResourcesConfig {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bundles: Vec<ResourceBundleConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResourceBundleConfig {
    #[serde(rename = "type", default)]
    pub bundle_type: ResourceBundleType,
    /// The lxapp's `appId`; `type: lxapp` only.
    #[serde(rename = "appId", default, skip_serializing_if = "String::is_empty")]
    pub app_id: String,
    /// The plugin's `lxPluginId`; `type: lxplugin` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lx_plugin_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// What the product lets this guest do; absent leaves it to the registry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permissions: Option<BundlePermissions>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BundlePermissions {
    /// The only hosts the guest may reach (`api.example.com`, `*.example.com`). Loopback
    /// addresses count only in a `lingxia dev` session.
    pub network: Vec<String>,
}

#[derive(
    Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum ResourceBundleType {
    #[default]
    Lxapp,
    Lxplugin,
}

impl ResourceBundleConfig {
    pub fn is_lxapp(&self) -> bool {
        self.bundle_type == ResourceBundleType::Lxapp
    }

    /// The `lxPluginId` of a `type: lxplugin` bundle.
    pub fn plugin_id(&self) -> Option<&str> {
        match self.bundle_type {
            ResourceBundleType::Lxplugin => self.lx_plugin_id.as_deref().map(str::trim),
            ResourceBundleType::Lxapp => None,
        }
    }
}

impl ResourcesConfig {
    pub fn lxapp_bundles(&self) -> impl Iterator<Item = &ResourceBundleConfig> {
        self.bundles.iter().filter(|bundle| bundle.is_lxapp())
    }
}

// ---------------------------------------------------------------------------
// Top-level `surfaces:` authoring format.
//
// This is INPUT schema only. `surfaces_to_ui` maps it into the internal
// generated `ui.json` structure (`launch`/`surfaces`/`activators`) consumed by
// native runtimes.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum SurfaceRole {
    Main,
    Aside,
    Float,
}

/// One `surfaces:` entry, keyed by content: exactly one of `lxapp` / `url` /
/// `native` names the content, and that key doubles as the surface's
/// identity — there is no separate `id` and no `render` discriminator.
///
/// Admission is target-aware. Desktop targets accept content-agnostic mains;
/// mobile targets keep the home-lxapp startup contract.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SurfaceDecl {
    /// Content key: an lxapp, by appId.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lxapp: Option<String>,
    /// Optional configured page name for lxapp content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// Optional query passed to the selected lxapp page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<BTreeMap<String, Value>>,
    /// A browser URL requires `role: main` on macOS or Windows and `capabilities.browser`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Content key: a host-registered native capability (e.g. `terminal`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native: Option<String>,
    pub role: SurfaceRole,
    /// At most one `role: main` may set `launch: true` (the initial surface).
    #[serde(default)]
    pub launch: bool,
    /// Aside docking edge, one of start|end|top|bottom; `start` and `end` follow the
    /// display language's direction. Optional: asides default to `end`; a native
    /// capability may carry its own default (terminal: `bottom`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<String>,
    /// Preferred aside size hint (points). The shell clamps it at admission.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<SurfaceSize>,
    /// Inline tray/menubar entry. Required on a declared float.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tray: Option<SurfaceTray>,
    /// Availability filter. Omitted = follows `app.platforms`. When present,
    /// it must be a non-empty subset of `app.platforms` using canonical tokens:
    /// `macos`, `windows`, `ios`, `android`, `harmony`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platforms: Option<Vec<String>>,
    /// Lets any lxapp open it with `lx.nav.go({ declared })`; otherwise only the Control app.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub guests: bool,
}

/// A surface declaration's resolved content key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceContent<'a> {
    Lxapp(&'a str),
    Url(&'a str),
    Native(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeSurfaceName {
    Terminal,
    Browser,
}

impl NativeSurfaceName {
    fn parse(value: &str) -> Result<Self> {
        match value.trim() {
            "terminal" => Ok(Self::Terminal),
            "browser" => Ok(Self::Browser),
            other => Err(anyhow!(
                "native surface '{other}' is not supported; expected terminal or browser"
            )),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Terminal => "terminal",
            Self::Browser => "browser",
        }
    }
}

impl<'a> SurfaceContent<'a> {
    fn kind(self) -> &'static str {
        match self {
            SurfaceContent::Lxapp(_) => "lxapp",
            SurfaceContent::Url(_) => "url",
            SurfaceContent::Native(_) => "native",
        }
    }

    fn name(self) -> &'a str {
        match self {
            SurfaceContent::Lxapp(name)
            | SurfaceContent::Url(name)
            | SurfaceContent::Native(name) => name,
        }
    }

    fn trimmed(self) -> Self {
        match self {
            SurfaceContent::Lxapp(name) => SurfaceContent::Lxapp(name.trim()),
            SurfaceContent::Url(name) => SurfaceContent::Url(name.trim()),
            SurfaceContent::Native(name) => SurfaceContent::Native(name.trim()),
        }
    }

    fn native_name(self) -> Result<Option<NativeSurfaceName>> {
        match self {
            SurfaceContent::Native(value) => NativeSurfaceName::parse(value).map(Some),
            _ => Ok(None),
        }
    }
}

impl SurfaceDecl {
    /// Resolve the content key. Exactly one of `lxapp` / `url` / `native` must
    /// be set to a non-empty value.
    pub fn content(&self) -> Result<SurfaceContent<'_>> {
        let keys = [
            self.lxapp.as_deref().map(SurfaceContent::Lxapp),
            self.url.as_deref().map(SurfaceContent::Url),
            self.native.as_deref().map(SurfaceContent::Native),
        ];
        // An empty value is diagnosed before the exactly-one count so that
        // e.g. `lxapp: ""` + `url: ...` names the real problem.
        for key in keys.iter().flatten() {
            if key.name().trim().is_empty() {
                return Err(anyhow!(
                    "surfaces[]: the {} content key must not be empty",
                    key.kind()
                ));
            }
        }
        let mut set = keys.iter().flatten();
        match (set.next(), set.next()) {
            (Some(one), None) => Ok(one.trimmed()),
            (None, _) => Err(anyhow!(
                "surfaces[]: each entry must set exactly one content key (lxapp | url | native)"
            )),
            (Some(_), Some(_)) => Err(anyhow!(
                "surfaces[]: entry sets more than one content key; use exactly one of lxapp | url | native"
            )),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SurfaceTray {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<SurfaceTrayAction>,
    /// When true the app lives only in the menu bar (macOS) / system tray
    /// (Windows) with no dock / taskbar icon (tray-only). Default false keeps
    /// the dock / taskbar icon alongside the tray.
    #[serde(default)]
    pub exclusive: bool,
    /// Size of the popover this tray opens (its content area, in points). Applies
    /// when the surface is a tray-anchored popover (`role: float`). Omit for the
    /// default size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<SurfaceSize>,
}

/// Content-area size in points. On a tray popover it is the popover size.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SurfaceSize {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

#[derive(
    Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum SurfaceTrayAction {
    #[default]
    Toggle,
    Activate,
}

/// Map the `surfaces:` declaration into the internal `ui.json` structure
/// consumed by native runtimes.
///
/// Mapping:
/// - `lxapp` + `role: main` -> surface `role: main`, content
///   `{ kind: lxapp, appId }`. `launch: true` -> `launch.initialSurface`.
/// - `lxapp` + `role: aside` -> surface `role: aside`,
///   `attachTo: <launch surface>`, edge defaulting to `end`.
/// - `native: terminal` + `role: aside` -> the built-in terminal surface,
///   edge defaulting to `bottom`. `capabilities.terminal` does not invent a
///   terminal surface.
/// - `url` + `role: main` -> content `{ kind: url, url }` (requires the browser capability).
/// - `native` -> content `{ kind: native, name }`.
/// - `tray` -> a `menuBarItem` activator (closest existing kind).
///
/// There is no `sidebar:` entry field: persistent entries are declared at
/// runtime through the shell activator API, never in YAML.
#[cfg(test)]
fn surfaces_to_ui(
    surfaces: &[SurfaceDecl],
    terminal_enabled: bool,
    browser_enabled: bool,
) -> Result<Value> {
    let home_app_id = surfaces
        .iter()
        .find_map(|surface| {
            (surface.role == SurfaceRole::Main)
                .then(|| surface.content().ok())
                .flatten()
                .and_then(|content| match content {
                    SurfaceContent::Lxapp(app_id) => Some(app_id),
                    _ => None,
                })
        })
        .unwrap_or_default();
    surfaces_to_ui_for_target(
        surfaces,
        terminal_enabled,
        browser_enabled,
        "macos",
        home_app_id,
    )
}

fn surfaces_to_ui_for_target(
    surfaces: &[SurfaceDecl],
    terminal_enabled: bool,
    browser_enabled: bool,
    platform: &str,
    home_app_id: &str,
) -> Result<Value> {
    let desktop = DESKTOP_SURFACE_PLATFORMS.contains(&platform);
    let content_agnostic_main = CONTENT_AGNOSTIC_MAIN_PLATFORMS.contains(&platform);
    let mut resolved: Vec<(SurfaceContent<'_>, &SurfaceDecl)> = Vec::new();
    for surface in surfaces {
        let content = surface.content()?;
        content.native_name()?;
        resolved.push((content, surface));
    }

    for (content, surface) in &resolved {
        let name = content.name();
        if let SurfaceContent::Url(url) = *content {
            validate_declared_surface_url(url)?;
        }
        if surface.launch && surface.role != SurfaceRole::Main {
            return Err(anyhow!(
                "surface '{name}': launch: true is only valid on a main surface"
            ));
        }
        if surface.edge.is_some() && surface.role != SurfaceRole::Aside {
            return Err(anyhow!(
                "surface '{name}': edge is only valid on an aside surface"
            ));
        }
        if let Some(page) = surface.page.as_deref() {
            if !matches!(content, SurfaceContent::Lxapp(_)) {
                return Err(anyhow!(
                    "surface '{name}': page is only valid for lxapp content"
                ));
            }
            if page.trim().is_empty() {
                return Err(anyhow!("surface '{name}': page must not be empty"));
            }
        }
        if let Some(query) = surface.query.as_ref() {
            if !matches!(content, SurfaceContent::Lxapp(_)) {
                return Err(anyhow!(
                    "surface '{name}': query is only valid for lxapp content"
                ));
            }
            validate_surface_query(name, query)?;
        }
        if surface.size.is_some() && surface.role != SurfaceRole::Aside {
            return Err(anyhow!(
                "surface '{name}': size is only valid on an aside surface (a float popover's size lives under tray.size)"
            ));
        }
        if surface.guests && surface.role == SurfaceRole::Float {
            return Err(anyhow!(
                "surface '{name}': guests is only valid on a main or aside surface; a float opens from its tray"
            ));
        }
        if surface.role == SurfaceRole::Float && surface.tray.is_none() {
            return Err(anyhow!(
                "surface '{name}' uses role: float, which is only supported as a tray-anchored popover (add a tray:)"
            ));
        }
    }

    let effective = resolved
        .iter()
        .copied()
        .filter(|(_, surface)| surface_available_for_target(surface, platform))
        .collect::<Vec<_>>();
    if effective
        .iter()
        .filter(|(_, surface)| surface.tray.is_some())
        .count()
        > 1
    {
        return Err(anyhow!(
            "surfaces: at most one surface may declare tray on {platform}"
        ));
    }
    // The same content may legitimately be the mobile main and the desktop
    // tray float. Platform filters make those declarations mutually exclusive,
    // so enforce the surface-id namespace after target admission, not before it.
    let mut seen_names = HashSet::new();
    for (content, _) in &effective {
        if !seen_names.insert(content.name().to_string()) {
            return Err(anyhow!(
                "surfaces: duplicate declaration for '{}' on {platform} (surface ids share one namespace across content kinds)",
                content.name()
            ));
        }
    }
    if effective.is_empty() {
        return Err(anyhow!(
            "surfaces: no surface is available on target {platform}"
        ));
    }

    for (content, surface) in &effective {
        let name = content.name();
        match (*content, surface.role) {
            (SurfaceContent::Lxapp(_), _) => {}
            (SurfaceContent::Url(_), SurfaceRole::Main) if !content_agnostic_main => {
                return Err(anyhow!(
                    "surface '{name}': url main surfaces are currently supported only on macOS and Windows"
                ));
            }
            (SurfaceContent::Url(_), SurfaceRole::Aside) => {
                return Err(anyhow!(
                    "surface '{name}': a url cannot be declared with role: aside; open it at runtime with lx.nav.open({{ url }}, {{ placement: 'aside' }})"
                ));
            }
            (SurfaceContent::Url(_), SurfaceRole::Main) => {
                if !browser_enabled {
                    return Err(anyhow!(
                        "surface '{name}': a url surface requires the browser capability"
                    ));
                }
            }
            (SurfaceContent::Url(_), SurfaceRole::Float) => {
                return Err(anyhow!(
                    "surface '{name}': a url surface only supports role: main"
                ));
            }
            (SurfaceContent::Native(native), SurfaceRole::Main) => {
                if !content_agnostic_main {
                    return Err(anyhow!(
                        "surface '{name}': native main surfaces are currently supported only on macOS and Windows"
                    ));
                }
                match NativeSurfaceName::parse(native)? {
                    NativeSurfaceName::Terminal if !terminal_enabled => {
                        return Err(anyhow!(
                            "surface '{name}' uses the native terminal but capabilities.terminal is not enabled"
                        ));
                    }
                    NativeSurfaceName::Browser if !browser_enabled => {
                        return Err(anyhow!(
                            "surface '{name}' uses the native browser but capabilities.browser is not enabled"
                        ));
                    }
                    _ => {}
                }
            }
            (SurfaceContent::Native(native), SurfaceRole::Aside) => {
                if NativeSurfaceName::parse(native)? != NativeSurfaceName::Terminal {
                    return Err(anyhow!(
                        "surface '{name}': native browser only supports role: main"
                    ));
                }
                if !desktop {
                    return Err(anyhow!(
                        "surface '{name}': native terminal asides are supported only on macOS and Windows"
                    ));
                }
                if !terminal_enabled {
                    return Err(anyhow!(
                        "surface '{name}' uses the native terminal but capabilities.terminal is not enabled"
                    ));
                }
            }
            (SurfaceContent::Native(_), SurfaceRole::Float) => {
                return Err(anyhow!(
                    "surface '{name}': native surfaces do not support role: float"
                ));
            }
        }
    }

    let launch_mains: Vec<_> = effective
        .iter()
        .filter(|(_, surface)| surface.role == SurfaceRole::Main && surface.launch)
        .collect();
    if launch_mains.len() > 1 {
        return Err(anyhow!(
            "surfaces: at most one main surface may set launch: true on {platform}"
        ));
    }

    let mains = effective
        .iter()
        .copied()
        .filter(|(_, surface)| surface.role == SurfaceRole::Main)
        .collect::<Vec<_>>();
    let floats = effective
        .iter()
        .copied()
        .filter(|(_, surface)| surface.role == SurfaceRole::Float)
        .collect::<Vec<_>>();

    let (launch_content, open_on_launch) = if content_agnostic_main {
        if !mains.is_empty() {
            if !floats.is_empty() {
                return Err(anyhow!(
                    "surfaces: {platform} cannot combine main surfaces with a tray float root"
                ));
            }
            if mains.len() != 1 {
                return Err(anyhow!(
                    "surfaces: {platform} requires exactly one declared main surface"
                ));
            }
            let explicit = launch_mains.first().map(|(content, _)| *content);
            if explicit.is_none() && !effective.iter().any(|(_, surface)| surface.tray.is_some()) {
                return Err(anyhow!(
                    "surfaces: {platform} mains without launch: true require a tray activator"
                ));
            }
            (explicit.unwrap_or(mains[0].0), explicit.is_some())
        } else {
            if floats.len() != 1 || floats[0].1.tray.is_none() {
                return Err(anyhow!(
                    "surfaces: {platform} requires at least one main or one tray-anchored float"
                ));
            }
            if effective
                .iter()
                .any(|(_, surface)| surface.role == SurfaceRole::Aside)
            {
                return Err(anyhow!(
                    "surfaces: a pure tray float configuration cannot contain asides"
                ));
            }
            (floats[0].0, false)
        }
    } else if desktop {
        if !mains.is_empty() {
            if !floats.is_empty() {
                return Err(anyhow!(
                    "surfaces: {platform} cannot combine main surfaces with a tray float root"
                ));
            }
            if mains.len() != 1 {
                return Err(anyhow!(
                    "surfaces: {platform} currently requires exactly one control lxapp main"
                ));
            }
            let SurfaceContent::Lxapp(initial_app_id) = mains[0].0 else {
                return Err(anyhow!(
                    "surfaces: {platform} initial surface must be the control lxapp '{home_app_id}'"
                ));
            };
            if initial_app_id != home_app_id {
                return Err(anyhow!(
                    "surfaces: {platform} initial surface must be the control lxapp '{home_app_id}', got '{initial_app_id}'"
                ));
            }
            let explicit = launch_mains.first().map(|(content, _)| *content);
            if explicit.is_none() && !effective.iter().any(|(_, surface)| surface.tray.is_some()) {
                return Err(anyhow!(
                    "surfaces: {platform} mains without launch: true require a tray activator"
                ));
            }
            (mains[0].0, explicit.is_some())
        } else {
            if floats.len() != 1 || floats[0].1.tray.is_none() {
                return Err(anyhow!(
                    "surfaces: {platform} requires one control lxapp main or one tray-anchored float"
                ));
            }
            if effective
                .iter()
                .any(|(_, surface)| surface.role == SurfaceRole::Aside)
            {
                return Err(anyhow!(
                    "surfaces: a pure tray float configuration cannot contain asides"
                ));
            }
            (floats[0].0, false)
        }
    } else {
        if mains.len() != 1 {
            return Err(anyhow!(
                "surfaces: {platform} requires exactly one control lxapp main"
            ));
        }
        let SurfaceContent::Lxapp(initial_app_id) = mains[0].0 else {
            return Err(anyhow!(
                "surfaces: {platform} initial surface must be the control lxapp '{home_app_id}'"
            ));
        };
        if initial_app_id != home_app_id {
            return Err(anyhow!(
                "surfaces: {platform} initial surface must be the control lxapp '{home_app_id}', got '{initial_app_id}'"
            ));
        }
        if let Some((launch_content, _)) = launch_mains.first()
            && launch_content.name() != home_app_id
        {
            return Err(anyhow!(
                "surfaces: {platform} launch: true is only valid on the control lxapp '{home_app_id}'"
            ));
        }
        (mains[0].0, true)
    };
    let launch_id = launch_content.name().to_string();

    let mut out_surfaces: Vec<Value> = Vec::new();
    let mut out_activators: Vec<Value> = Vec::new();

    for (content, surface) in &effective {
        let name = content.name();
        let mut out = Map::new();
        out.insert("id".into(), json!(name));
        match surface.role {
            SurfaceRole::Float => {
                // Tray-anchored popover (float always carries tray, checked
                // above). Emit it anchored to the tray activator so the runtime
                // presents it as an auto-dismissing panel under the icon.
                out.insert("role".into(), json!("float"));
                out.insert("anchor".into(), json!("activator"));
                out.insert(
                    "content".into(),
                    surface_content_json(
                        *content,
                        surface.page.as_deref(),
                        surface.query.as_ref(),
                    )?,
                );
                if let Some(size) = surface
                    .tray
                    .as_ref()
                    .and_then(|t| t.size.as_ref())
                    .and_then(size_to_json)
                {
                    out.insert("size".into(), size);
                }
            }
            SurfaceRole::Main => {
                out.insert("role".into(), json!("main"));
                out.insert(
                    "content".into(),
                    surface_content_json(
                        *content,
                        surface.page.as_deref(),
                        surface.query.as_ref(),
                    )?,
                );
            }
            SurfaceRole::Aside => {
                let default_edge = match content {
                    SurfaceContent::Native(_) => "bottom",
                    _ => "end",
                };
                let edge = surface
                    .edge
                    .as_deref()
                    .map(str::trim)
                    .filter(|e| !e.is_empty())
                    .unwrap_or(default_edge);
                let edge = map_edge(edge, name)?;
                if matches!(content.native_name()?, Some(NativeSurfaceName::Terminal))
                    && edge != "bottom"
                    && edge != "top"
                {
                    return Err(anyhow!(
                        "terminal surface '{name}' must use edge 'top' or 'bottom'"
                    ));
                }
                out.insert("role".into(), json!("aside"));
                out.insert("attachTo".into(), json!(launch_id));
                out.insert("edge".into(), json!(edge));
                let mut size = surface.size.as_ref().and_then(size_to_json);
                if matches!(content.native_name()?, Some(NativeSurfaceName::Terminal)) {
                    // The terminal keeps its historical default height, also
                    // when a size hint sets only the width.
                    let obj = size
                        .get_or_insert_with(|| json!({}))
                        .as_object_mut()
                        .expect("size_to_json emits an object");
                    obj.entry("height").or_insert(json!(320));
                }
                if let Some(size) = size {
                    out.insert("size".into(), size);
                }
                out.insert(
                    "content".into(),
                    surface_content_json(
                        *content,
                        surface.page.as_deref(),
                        surface.query.as_ref(),
                    )?,
                );
            }
        }
        if surface.guests {
            out.insert("guests".into(), json!(true));
        }
        out_surfaces.push(Value::Object(out));

        if let Some(tray) = &surface.tray {
            // The internal schema's closest existing kind is `menuBarItem`.
            // (There is no dedicated status/tray runtime kind today.)
            let mut activator = Map::new();
            activator.insert("id".into(), json!(format!("{name}Tray")));
            activator.insert("kind".into(), json!("menuBarItem"));
            if let Some(icon) = tray
                .icon
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                activator.insert("icon".into(), json!(icon));
            }
            if let Some(label) = tray
                .label
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                activator.insert("label".into(), json!(label));
            }
            let action_kind = match tray.action.unwrap_or_default() {
                SurfaceTrayAction::Toggle => "toggleSurface",
                SurfaceTrayAction::Activate => "openSurface",
            };
            activator.insert(
                "action".into(),
                json!({ "kind": action_kind, "surface": name }),
            );
            out_activators.push(Value::Object(activator));
        }
    }

    let mut launch = Map::new();
    launch.insert("initialSurface".into(), json!(launch_id));
    launch.insert("openOnLaunch".into(), json!(open_on_launch));
    // An exclusive tray hides the dock / taskbar icon. Drives LSUIElement +
    // .accessory on macOS and WS_EX_TOOLWINDOW on Windows.
    let hide_dock_icon = effective
        .iter()
        .any(|(_, surface)| surface.tray.as_ref().is_some_and(|tray| tray.exclusive));
    if hide_dock_icon {
        launch.insert("hideDockIcon".into(), json!(true));
    }

    Ok(json!({
        "launch": launch,
        "surfaces": out_surfaces,
        "activators": out_activators
    }))
}

pub(crate) fn surface_available_for_target(surface: &SurfaceDecl, platform: &str) -> bool {
    surface
        .platforms
        .as_ref()
        .is_none_or(|platforms| platforms.iter().any(|candidate| candidate == platform))
}

fn validate_declared_surface_url(url: &str) -> Result<()> {
    let (scheme, rest) = url
        .split_once(':')
        .ok_or_else(|| anyhow!("surface '{url}': url must be absolute"))?;
    let scheme = scheme.to_ascii_lowercase();
    if !matches!(scheme.as_str(), "https" | "file") {
        return Err(anyhow!(
            "surface '{url}': url scheme must be https or a host-authorized file"
        ));
    }
    if !rest.starts_with("//") {
        return Err(anyhow!("surface '{url}': url must use {scheme}:// syntax"));
    }
    Ok(())
}

fn validate_surface_query(name: &str, query: &BTreeMap<String, Value>) -> Result<()> {
    for (key, value) in query {
        if key.trim().is_empty() {
            return Err(anyhow!("surface '{name}': query keys must not be empty"));
        }
        if !matches!(
            value,
            Value::String(_) | Value::Number(_) | Value::Bool(_) | Value::Null
        ) {
            return Err(anyhow!(
                "surface '{name}': query value for '{key}' must be a string, number, boolean, or null"
            ));
        }
    }
    Ok(())
}

fn surface_content_json(
    content: SurfaceContent<'_>,
    page: Option<&str>,
    query: Option<&BTreeMap<String, Value>>,
) -> Result<Value> {
    Ok(match content {
        SurfaceContent::Lxapp(app_id) => {
            let mut value = json!({ "kind": "lxapp", "appId": app_id });
            if let Some(page) = page {
                value["page"] = json!(page.trim());
            }
            if let Some(query) = query {
                value["query"] = json!(query);
            }
            value
        }
        SurfaceContent::Url(url) => json!({ "kind": "url", "url": url }),
        SurfaceContent::Native(capability) => {
            let name = NativeSurfaceName::parse(capability)?.as_str();
            json!({ "kind": "native", "name": name })
        }
    })
}

fn size_to_json(size: &SurfaceSize) -> Option<Value> {
    let mut obj = Map::new();
    if let Some(width) = size.width {
        obj.insert("width".into(), json!(width));
    }
    if let Some(height) = size.height {
        obj.insert("height".into(), json!(height));
    }
    if obj.is_empty() {
        None
    } else {
        Some(Value::Object(obj))
    }
}

fn map_edge(edge: &str, id: &str) -> Result<&'static str> {
    Ok(match edge {
        "start" => "start",
        "end" => "end",
        "top" => "top",
        "bottom" => "bottom",
        other => {
            return Err(anyhow!(
                "aside surface '{id}' has invalid edge '{other}'; expected start|end|top|bottom"
            ));
        }
    })
}

fn is_authoring_platform(value: &str) -> bool {
    AUTHORING_PLATFORMS.contains(&value)
}

/// Capabilities that only mean something alongside another.
///
/// Deriving the feature independently turns a typo into a build that
/// contradicts what was declared — every browser command answering "feature
/// unavailable" in a product whose configuration says it drives the browser.
/// Better to refuse with a sentence naming the missing line.
fn validate_capability_dependencies(capabilities: Option<&CapabilitiesConfig>) -> Result<()> {
    let Some(capabilities) = capabilities else {
        return Ok(());
    };
    if capabilities.browser && !capabilities.webview {
        return Err(anyhow!(
            "capabilities.browser shows web pages, which this product cannot render; \
             add `webview: true` or remove `browser`"
        ));
    }
    if capabilities.browser_use && !capabilities.browser {
        return Err(anyhow!(
            "capabilities.browserUse drives the in-app browser, which this product does not have; \
             add `browser: true` or remove `browserUse`"
        ));
    }
    Ok(())
}

fn validate_app_platforms(app: &HostAppConfig) -> Result<Vec<String>> {
    if app.platforms.is_empty() {
        return Err(anyhow!("app.platforms must include at least one platform"));
    }

    let mut seen = HashSet::new();
    let mut platforms = Vec::new();
    for (index, raw) in app.platforms.iter().enumerate() {
        let platform = raw.as_str();
        if !is_authoring_platform(platform) {
            return Err(anyhow!(
                "app.platforms[{index}] has unsupported platform '{raw}'; expected one of: {}",
                AUTHORING_PLATFORMS.join(", ")
            ));
        }
        if !seen.insert(platform.to_string()) {
            return Err(anyhow!(
                "app.platforms contains duplicate platform '{platform}'"
            ));
        }
        platforms.push(platform.to_string());
    }
    Ok(platforms)
}

fn validate_host_without_home_lxapp(
    config: &LingXiaConfig,
    app_platforms: &[String],
) -> Result<()> {
    if let Some(platform) = app_platforms
        .iter()
        .find(|platform| !DESKTOP_SURFACE_PLATFORMS.contains(&platform.as_str()))
    {
        return Err(anyhow!(
            "app.controlAppId is required for {platform}; hosts without a control lxapp are currently supported only on macOS and Windows"
        ));
    }
    if config.app_service_enabled() {
        return Err(anyhow!(
            "features.appService must be false when app.controlAppId is omitted"
        ));
    }
    let surfaces = config.surfaces.as_deref().ok_or_else(|| {
        anyhow!(
            "surfaces is required when app.controlAppId is omitted; declare native: terminal or native: browser as the main surface"
        )
    })?;
    for platform in app_platforms {
        let mains = surfaces
            .iter()
            .filter(|surface| {
                surface.role == SurfaceRole::Main && surface_available_for_target(surface, platform)
            })
            .collect::<Vec<_>>();
        if mains.len() != 1 {
            return Err(anyhow!(
                "surfaces: {platform} requires exactly one native main when app.controlAppId is omitted"
            ));
        }
        let SurfaceContent::Native(name) = mains[0].content()? else {
            return Err(anyhow!(
                "surfaces: {platform} main must be native: terminal or native: browser when app.controlAppId is omitted"
            ));
        };
        NativeSurfaceName::parse(name)?;
    }
    Ok(())
}

fn validate_surface_platforms(surfaces: &[SurfaceDecl], app_platforms: &[String]) -> Result<()> {
    let app_platform_set: HashSet<&str> = app_platforms.iter().map(String::as_str).collect();

    for surface in surfaces {
        let content = surface.content()?;
        let id = content.name();
        let Some(platforms) = surface.platforms.as_ref() else {
            validate_surface_intrinsic_platforms(surface, id, app_platforms)?;
            continue;
        };

        if platforms.is_empty() {
            return Err(anyhow!(
                "surface '{id}': platforms must not be empty; omit platforms to follow app.platforms"
            ));
        }

        let mut seen = HashSet::new();
        let mut effective = Vec::new();
        for (index, raw) in platforms.iter().enumerate() {
            let platform = raw.as_str();
            if !is_authoring_platform(platform) {
                return Err(anyhow!(
                    "surface '{id}': platforms[{index}] has unsupported platform '{raw}'; expected one of: {}",
                    AUTHORING_PLATFORMS.join(", ")
                ));
            }
            if !app_platform_set.contains(platform) {
                return Err(anyhow!(
                    "surface '{id}': platform '{platform}' is not listed in app.platforms"
                ));
            }
            if !seen.insert(platform.to_string()) {
                return Err(anyhow!(
                    "surface '{id}': platforms contains duplicate platform '{platform}'"
                ));
            }
            effective.push(platform.to_string());
        }
        validate_surface_intrinsic_platforms(surface, id, &effective)?;
    }
    Ok(())
}

fn validate_surface_intrinsic_platforms(
    surface: &SurfaceDecl,
    id: &str,
    effective_platforms: &[String],
) -> Result<()> {
    if matches!(
        surface.content()?.native_name()?,
        Some(NativeSurfaceName::Terminal | NativeSurfaceName::Browser)
    ) {
        for platform in effective_platforms {
            if !DESKTOP_SURFACE_PLATFORMS.contains(&platform.as_str()) {
                return Err(anyhow!(
                    "surface '{id}' is a native surface and only supports platforms: {}",
                    DESKTOP_SURFACE_PLATFORMS.join(", ")
                ));
            }
        }
    }
    Ok(())
}

/// Host app settings (checked into git via `lingxia.yaml`).
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HostAppConfig {
    /// Project name (technical identifier, used for native build paths, the
    /// Swift target name, the default package-id base, etc.).
    pub project_name: String,

    /// Directory name of the native Rust library crate, relative to the project
    /// root. Defaults to `native`.
    #[serde(default)]
    #[serde(rename = "rustLibDir")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rust_lib_dir: Option<String>,

    /// Required OS package / bundle id for every platform. Platform blocks may
    /// override with `android.packageId`, `ios.bundleId`, `macos.bundleId`,
    /// `windows.appId`, or `harmony.bundleName` only when that store listing
    /// already owns a different id.
    #[serde(default)]
    #[serde(rename = "packageId")]
    pub package_id: String,

    /// User-facing display name. Localized variants live in `productNames`.
    pub product_name: String,
    /// Locale → name map. `productName` is the default; do not repeat it here.
    #[serde(default)]
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub product_names: BTreeMap<String, String>,
    /// The languages the product speaks, in preference order (first = fallback); the host's
    /// language is one of them. Omitted: en-US and zh-CN.
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub languages: Vec<String>,
    pub product_version: String,

    /// Optional cloud server. Single string applies to all envs; per-env map
    /// lets you point `dev` / `prod` at different backends. Apps with
    /// no cloud component simply omit this field.
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lingxia_server: Option<LingxiaServer>,

    #[serde(default)]
    #[serde(rename = "lingxiaId")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lingxia_id: Option<String>,

    /// Platforms to build for this app (e.g. ["android"]).
    pub platforms: Vec<String>,

    /// Product control lxapp. Desktop hosts whose main surface is fully native
    /// may omit it; mobile hosts still require one.
    #[serde(default)]
    #[serde(rename = "controlAppId")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_app_id: Option<String>,
}

impl HostAppConfig {
    /// [`Self::languages`], or en-US and zh-CN when none are named.
    pub fn product_languages(&self) -> Vec<String> {
        if self.languages.is_empty() {
            vec!["en-US".into(), "zh-CN".into()]
        } else {
            self.languages.clone()
        }
    }

    pub fn display_name(&self) -> crate::host_identity::ProductName<'_> {
        crate::host_identity::ProductName {
            default: &self.product_name,
            translations: &self.product_names,
        }
    }
}

/// Cloud server config. `Single("...")` applies the same URL to every env;
/// `PerEnv {...}` selects per-env URLs.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum LingxiaServer {
    Single(String),
    PerEnv(PerEnvServer),
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PerEnvServer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dev: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prod: Option<String>,
}

impl LingxiaServer {
    /// Return the URL that applies to `version`, or `None` if not configured
    /// for that env. `Single` always returns the same value.
    pub fn for_env(&self, version: AppEnv) -> Option<&str> {
        match self {
            LingxiaServer::Single(url) => Some(url.as_str()),
            LingxiaServer::PerEnv(per) => match version {
                AppEnv::Dev => per.dev.as_deref(),
                AppEnv::Prod => per.prod.as_deref(),
            },
        }
    }
}

/// Host-app deployment environment: `dev` | `prod`.
///
/// This is the build-time axis (server, package-id suffix, publish token,
/// self-update). It is not the lxapp publish channel
/// (`release` | `draft`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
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

    /// Parse the user-facing CLI `--env` value. Case-sensitive on purpose —
    /// clap's `value_parser` already restricts inputs to `dev` | `prod`.
    /// `release` and `draft` are lxapp channels, not host envs.
    pub fn parse_cli(value: &str) -> Result<Self> {
        match value.trim() {
            "dev" => Ok(Self::Dev),
            "prod" => Ok(Self::Prod),
            "release" => Err(anyhow!(
                "'release' is an lxapp channel, not a host env; use --env prod"
            )),
            "preview" => Err(anyhow!(
                "'preview' is not a host env; use --env prod, \
                 or --env dev for a staging server"
            )),
            "developer" | "draft" => Err(anyhow!(
                "'{value}' is not a host env; use --env dev. \
                 lxapp channels are release and draft"
            )),
            other => Err(anyhow!("unknown env '{other}'; valid: dev, prod")),
        }
    }

    /// Built-in package-id suffix: `dev` → `.dev`, `prod` → none.
    pub fn default_package_id_suffix(self) -> Option<&'static str> {
        match self {
            Self::Dev => Some(".dev"),
            Self::Prod => None,
        }
    }
}

impl std::fmt::Display for AppEnv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Resolved per-build environment context, single source of truth threaded
/// through the build pipeline (asset generation + each platform builder).
#[derive(Debug, Clone)]
pub struct ResolvedEnv {
    pub version: AppEnv,
    pub lingxia_server: String,
    /// `None` means "do not append a suffix". `Some` always means "append
    /// this exact string" — `effective_package_id_suffix()` already filters
    /// out empty strings.
    pub package_id_suffix: Option<String>,
    /// Hosts this build accepts as App Links. Empty when AppLinks are off
    /// for this env.
    pub app_link_hosts: Vec<String>,
    /// Hosts whose saved passwords this build offers. Empty when off for this env.
    pub web_credential_hosts: Vec<String>,
}

impl ResolvedEnv {
    /// Suffix to apply to package/bundle IDs, or `None` when no suffix
    /// should be appended. Empty strings are treated as no-suffix.
    pub fn effective_package_id_suffix(&self) -> Option<&str> {
        self.package_id_suffix
            .as_deref()
            .filter(|suffix| !suffix.is_empty())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AndroidConfig {
    /// Override for `app.packageId`. Omit to inherit the host default.
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_sdk: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_sdk: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compile_sdk: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ndk_version: Option<String>,
    /// API level for NDK toolchain (e.g., 21 for android21-clang)
    /// If not specified, will be derived from minSdk, then targetSdk
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_level: Option<u32>,
    /// Google Play Console identity for `lingxia store --platform googleplay`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub google_play_store: Option<GooglePlayConfig>,
    /// OPPO open-platform identity for `lingxia store --platform oppo`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oppo_store: Option<OppoStoreConfig>,
    /// Honor AppGallery identity for `lingxia store --platform honor`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub honor_store: Option<HonorStoreConfig>,
    /// Whether the GPU renderer is built in: `true` (the default), `false`, or the ABIs that
    /// carry it. Without it pages draw on the CPU and the library is much smaller.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<AndroidGpu>,
}

/// `android.gpu`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(untagged)]
pub enum AndroidGpu {
    All(bool),
    Abis(Vec<String>),
}

impl AndroidGpu {
    pub fn built_for(&self, abi: &str) -> bool {
        match self {
            Self::All(on) => *on,
            Self::Abis(abis) => abis.iter().any(|a| a == abi),
        }
    }
}

/// Google Play submission identity. Lives in `lingxia.yaml` under
/// `android.googlePlayStore`. The package name comes from
/// `android.packageId`; only Play-specific settings live here.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GooglePlayConfig {
    /// Default release track when `--track` is omitted (e.g. `internal`,
    /// `alpha`, `beta`, `production`). Defaults to `internal`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_track: Option<String>,
}

/// OPPO software-store settings. Lives in `lingxia.yaml` under
/// `android.oppoStore`; the package name comes from `android.packageId`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OppoStoreConfig {
    /// OPPO numeric app id, if the open-platform API requires it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_id: Option<String>,
}

/// Honor AppGallery record settings. Lives in `lingxia.yaml` under
/// `android.honorStore`; the package name comes from `android.packageId`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HonorStoreConfig {
    /// Honor Developer numeric app id.
    pub app_id: String,
}

impl AndroidConfig {
    /// Get the API level to use for NDK toolchain
    pub fn get_api_level(&self) -> u32 {
        // 1. Explicit API level takes priority
        if let Some(api) = self.api_level {
            return api;
        }

        // 2. Derive from minSdk (keeps native ABI compatible with oldest supported Android)
        if let Some(min) = self.min_sdk {
            return min;
        }

        // 3. Fallback to targetSdk, up to the newest level NDK r28 has a compiler for
        if let Some(target) = self.target_sdk {
            return target.min(35);
        }

        // 4. Default to 33
        33
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IosConfig {
    /// Override for `app.packageId`. Omit to inherit the host default.
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bundle_id: Option<String>,
    /// Optional Apple Team constraint. When present it is hard: only
    /// credentials proven to belong to this team may be used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deployment_target: Option<String>, // e.g., "17.0"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub swift_version: Option<String>,
    /// SwiftPM target name for resources lookup.
    /// If omitted, CLI will try app.projectName or infer from Sources/ when unambiguous.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_name: Option<String>,
    /// App Store Connect identity for `lingxia store`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub store: Option<AppStoreConfig>,
    /// Whether the GPU renderer is built in: `true` (the default) or `false`.
    /// Without it pages draw on the CPU and the library carries no GPU code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<bool>,
}

/// App Store Connect record settings. Lives in `lingxia.yaml` under
/// `ios.store` / `macos.store`; the bundle identifier comes from the platform
/// block, credentials from the wallet.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppStoreConfig {
    /// The App Store Connect numeric app id (the "Apple ID" of the app).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MacosConfig {
    /// Bundle identifier (e.g., "app.lingxia.example")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bundle_id: Option<String>,

    /// Optional Apple Team constraint. When present it is hard: only
    /// credentials proven to belong to this team may be used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_id: Option<String>,

    /// Deployment target (e.g., "14.0")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deployment_target: Option<String>,

    /// SwiftPM executable product override; inferred for a single executable.
    /// Never used as the product display name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub executable_name: Option<String>,

    /// SwiftPM target name for resources lookup.
    /// If omitted, CLI will try app.projectName or infer from Sources/ when unambiguous.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_name: Option<String>,

    /// Architectures a packaged app supports: `arm64` (default), `x86_64`, or
    /// `universal`. `lingxia publish` holds every package to it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arch: Option<String>,

    /// App Store Connect identity for `lingxia store`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub store: Option<AppStoreConfig>,

    /// Look of the `--dmg` install window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dmg: Option<MacosDmgConfig>,

    /// Terminate a runaway View script in place through JavaScriptCore's private
    /// SPI, not only at its checkpoints. Off by default: App Store review can
    /// reject private SPI.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub script_interrupt: bool,

    /// Whether the GPU renderer is built in: `true` (the default) or `false`.
    /// Without it pages draw on the CPU and the library carries no GPU code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<bool>,
}

/// The DMG install window: the app on the left, an Applications link on the
/// right, over a background that shows the drag between them.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MacosDmgConfig {
    /// A 660×400 PNG, relative to the project root, replacing the built-in
    /// arrow. A `@2x` sibling (1320×800) is used on Retina when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HarmonyConfig {
    /// Override for `app.packageId`. Omit to inherit the host default.
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bundle_name: Option<String>,
    /// Minimum supported SDK version (e.g., "6.1.0(23)", the lowest LingXia supports)
    /// Equivalent to iOS deploymentTarget / Android minSdk
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compatible_sdk_version: Option<String>,
    /// Target SDK version (e.g., "6.1.0(23)")
    /// Equivalent to Android targetSdk
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_sdk_version: Option<String>,
    /// The developer named by `AppScope/app.json5` `vendor`. Written at build
    /// time; omitted leaves `vendor` empty, never a placeholder or the app name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vendor: Option<String>,
    /// Huawei AppGallery Connect identity for `lingxia store`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub store: Option<AppGalleryConfig>,
    /// Whether the GPU renderer is built in: `true` (the default) or `false`.
    /// Without it pages draw on the CPU and the library carries no GPU code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<bool>,
}

/// Huawei AppGallery Connect record settings. Lives in `lingxia.yaml` under
/// `harmony.store`; credentials come from `lingxia account login harmony`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppGalleryConfig {
    /// AppGallery Connect app id.
    pub app_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WindowsConfig {
    /// Keep portable user data beside the launcher under data/<appId>.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub portable_data: bool,
    /// Additional runtime files/directories copied beside the host executable.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_files: Vec<String>,
    /// Windows host application identifier. Env suffixes are applied the same
    /// way as package/bundle identifiers on other platforms.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_id: Option<String>,
    /// Cargo binary override; inferred from default-run or a single binary.
    /// Never used as the product display name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub executable_name: Option<String>,
    /// MSIX package Identity `Publisher` (a distinguished name such as
    /// `CN=Contoso`). Must match the signing certificate's subject. Required to
    /// build an MSIX, except a `--self-signed` local test package.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    /// The publisher's human-readable name: MSIX `PublisherDisplayName`, the
    /// uninstall entry's Publisher and the executable's CompanyName. The Store
    /// requires it to equal the Partner Center publisher display name. Defaults
    /// to the `O=` (else `CN=`) value of `publisher`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher_display_name: Option<String>,
    /// Microsoft Store (Partner Center) identity for `lingxia store`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub store: Option<MsStoreConfig>,
    /// The engine Logic and View run on.
    #[serde(default, skip_serializing_if = "WindowsJsEngine::is_default")]
    pub js_engine: WindowsJsEngine,
    /// Whether the GPU renderer is built in: `true` (the default) or `false`.
    /// Without it pages draw on the CPU and the library carries no GPU code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<bool>,
}

/// `windows.jsEngine`: QuickJS with its JIT, or JavaScriptCore built from source.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum WindowsJsEngine {
    #[default]
    Quickjs,
    Jscore,
}

impl WindowsJsEngine {
    fn is_default(&self) -> bool {
        *self == Self::Quickjs
    }
}

impl WindowsConfig {
    /// The configured MSIX Identity `Publisher`, if any.
    pub fn publisher(&self) -> Option<&str> {
        non_empty(self.publisher.as_deref())
    }

    /// The publisher's name: `publisherDisplayName`, else the owner named by
    /// `publisher`. Never derived from the product name.
    pub fn publisher_name(&self) -> Option<String> {
        non_empty(self.publisher_display_name.as_deref())
            .map(str::to_string)
            .or_else(|| self.publisher().map(distinguished_name_owner))
    }
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

/// The owner a distinguished name identifies: `O=`, else `CN=`, else the raw
/// string (e.g. `CN=Contoso Ltd, O=Contoso, C=US` -> `Contoso`).
pub fn distinguished_name_owner(dn: &str) -> String {
    let mut parts = Vec::new();
    let (mut current, mut quoted, mut escaped) = (String::new(), false, false);
    for c in dn.chars() {
        match c {
            _ if escaped => {
                current.push(c);
                escaped = false;
            }
            '\\' => escaped = true,
            '"' => quoted = !quoted,
            ',' | ';' | '+' if !quoted => parts.push(std::mem::take(&mut current)),
            _ => current.push(c),
        }
    }
    parts.push(current);
    let attribute = |key: &str| {
        parts.iter().find_map(|part| {
            let (name, value) = part.split_once('=')?;
            let value = value.trim();
            (name.trim().eq_ignore_ascii_case(key) && !value.is_empty()).then(|| value.to_string())
        })
    };
    attribute("O")
        .or_else(|| attribute("CN"))
        .unwrap_or_else(|| dn.trim().to_string())
}

/// Microsoft Store (Partner Center) record settings. Lives in `lingxia.yaml`
/// under `windows.store`; credentials come from `lingxia account login windows`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MsStoreConfig {
    /// Partner-Center-reserved Store ID (app id) for the application.
    pub app_id: String,
    /// Partner Center's Package/Identity/Name (e.g. `12345Contoso.App`), the
    /// MSIX Identity Name only. NSIS, update feeds and the taskbar identity
    /// keep `windows.appId`. Omitted uses the sanitized Windows package id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity_name: Option<String>,
}

impl LingXiaConfig {
    /// The native Rust library directory: `app.rustLibDir`, else `native`.
    pub fn get_rust_lib_name(&self) -> Option<String> {
        let app = self.app.as_ref()?;
        let dir = app
            .rust_lib_dir
            .as_deref()
            .map(str::trim)
            .filter(|dir| !dir.is_empty())
            .unwrap_or("native");
        Some(dir.to_string())
    }

    /// Package / bundle id for `platform`: `app.packageId`, unless that
    /// platform block overrides it.
    pub fn resolved_package_id(&self, platform: &str) -> Result<String> {
        let base = crate::host_identity::non_empty_opt(
            self.app.as_ref().map(|app| app.package_id.as_str()),
        )
        .ok_or_else(crate::host_identity::missing_app_package_id_error)?;
        crate::host_identity::validate_package_id_field("app.packageId", base)?;
        let override_id = match platform {
            "android" => crate::host_identity::non_empty_opt(
                self.android
                    .as_ref()
                    .and_then(|config| config.package_id.as_deref()),
            ),
            "ios" => crate::host_identity::non_empty_opt(
                self.ios
                    .as_ref()
                    .and_then(|config| config.bundle_id.as_deref()),
            ),
            "macos" => crate::host_identity::non_empty_opt(
                self.macos
                    .as_ref()
                    .and_then(|config| config.bundle_id.as_deref()),
            ),
            "windows" => crate::host_identity::non_empty_opt(
                self.windows
                    .as_ref()
                    .and_then(|config| config.app_id.as_deref()),
            ),
            "harmony" => crate::host_identity::non_empty_opt(
                self.harmony
                    .as_ref()
                    .and_then(|config| config.bundle_name.as_deref()),
            ),
            other => {
                return Err(anyhow!(
                    "unknown platform '{other}' when resolving package id"
                ));
            }
        };
        if let Some(id) = override_id {
            // The override is read in its own platform's style: an Apple
            // listing may own a dashed bundle id that Android could not use.
            crate::host_identity::validate_package_id_styled(
                crate::host_identity::platform_package_id_field(platform),
                id,
                crate::host_identity::platform_id_style(platform),
            )?;
            return Ok(id.to_string());
        }
        Ok(base.to_string())
    }

    pub(crate) fn platform_enabled(&self, platform: &str) -> bool {
        self.app.as_ref().is_some_and(|app| {
            app.platforms
                .iter()
                .any(|enabled| enabled.as_str() == platform)
        })
    }

    /// `windowsAppId` for `app.json` when Windows is an enabled platform.
    pub fn resolved_windows_app_id(&self, resolved_env: &ResolvedEnv) -> Result<Option<String>> {
        if !self.platform_enabled("windows") {
            return Ok(None);
        }
        self.resolved_package_id_with_suffix("windows", resolved_env)
            .map(Some)
    }

    /// `resolved_package_id` plus the active env suffix (`.dev` or none).
    pub fn resolved_package_id_with_suffix(
        &self,
        platform: &str,
        resolved_env: &ResolvedEnv,
    ) -> Result<String> {
        let base = self.resolved_package_id(platform)?;
        Ok(match resolved_env.effective_package_id_suffix() {
            Some(suffix) => format!("{base}{suffix}"),
            None => base,
        })
    }

    pub fn app_service_enabled(&self) -> bool {
        self.features
            .as_ref()
            .map(|features| features.app_service)
            .unwrap_or(true)
    }

    /// The adaptive-layout host shell (window + sidebar chrome) and webview input
    /// are the desktop baseline — always present on macOS and Windows. The
    /// browser it can dock is a separate opt-in capability (`browser_enabled`).
    pub fn desktop_runtime_enabled(&self, platform: &str) -> bool {
        matches!(platform, "macos" | "windows")
    }

    /// WebView pages and the View `<webview>` element; off, the build links no WebView code.
    pub fn webview_enabled(&self) -> bool {
        self.capabilities
            .as_ref()
            .is_some_and(|capabilities| capabilities.webview)
    }

    /// The in-app browser capability — cross-platform and opt-in. Gates the
    /// browser runtime/feature everywhere.
    pub fn browser_enabled(&self) -> bool {
        self.capabilities
            .as_ref()
            .map(|capabilities| capabilities.browser)
            .unwrap_or(false)
    }

    fn desktop_gpu_enabled(&self, platform: &str) -> bool {
        match platform {
            "macos" => self.macos.as_ref().and_then(|c| c.gpu).unwrap_or(true),
            "windows" => self.windows.as_ref().and_then(|c| c.gpu).unwrap_or(true),
            _ => false,
        }
    }

    /// Whether `<platform>.gpu` leaves the GPU renderer out, on Android for any ABI.
    pub fn leaves_out_gpu(&self, platform: &str) -> bool {
        let gpu = match platform {
            "android" => {
                let gpu = self.android.as_ref().and_then(|c| c.gpu.as_ref());
                return gpu.is_some_and(|gpu| *gpu != AndroidGpu::All(true));
            }
            "ios" => self.ios.as_ref().and_then(|c| c.gpu),
            "harmony" => self.harmony.as_ref().and_then(|c| c.gpu),
            "macos" | "windows" => Some(self.desktop_gpu_enabled(platform)),
            _ => None,
        };
        gpu == Some(false)
    }

    pub fn terminal_enabled(&self, platform: &str) -> bool {
        let terminal_requested = self
            .capabilities
            .as_ref()
            .map(|capabilities| capabilities.terminal)
            .unwrap_or(false);
        terminal_requested && self.desktop_gpu_enabled(platform)
    }

    pub fn proxy_enabled(&self, platform: &str) -> bool {
        let proxy_requested = self
            .capabilities
            .as_ref()
            .map(|capabilities| capabilities.proxy)
            .unwrap_or(false);
        proxy_requested
            && self.browser_enabled_for(platform)
            && matches!(platform, "macos" | "windows")
    }

    /// The local control socket, derived from whatever the product actually
    /// asked for. Desktop only — a phone has no command line to drive the
    /// product from, and no per-user IPC namespace to scope it to.
    pub fn control_enabled(&self, platform: &str) -> bool {
        let requested = self
            .capabilities
            .as_ref()
            .map(CapabilitiesConfig::needs_control_socket)
            .unwrap_or(false);
        requested && matches!(platform, "macos" | "windows")
    }

    /// Machine-wide automation. Rides the control socket, which its own
    /// presence turns on.
    pub fn computer_use_enabled(&self, platform: &str) -> bool {
        let requested = self
            .capabilities
            .as_ref()
            .map(|capabilities| capabilities.computer_use)
            .unwrap_or(false);
        requested && matches!(platform, "macos" | "windows")
    }

    pub fn media_capture_enabled(&self) -> bool {
        self.capabilities
            .as_ref()
            .map(|capabilities| capabilities.media_capture_enabled())
            .unwrap_or(false)
    }

    /// Driving the in-app browser. The handlers live behind their own devtool
    /// feature, so a product that declared `browserUse` and did not get it
    /// would answer every browser command with "feature unavailable" — a
    /// capability the user granted and the build silently dropped.
    pub fn browser_use_enabled(&self, platform: &str) -> bool {
        let requested = self
            .capabilities
            .as_ref()
            .map(|capabilities| capabilities.browser_use)
            .unwrap_or(false);
        requested && matches!(platform, "macos" | "windows")
    }

    pub fn devtools_enabled(&self) -> bool {
        self.features
            .as_ref()
            .map(|features| features.devtools)
            .unwrap_or(false)
    }

    /// The host bundles `app.lingxia.browser` from `browser.webui`; a browser without it has no
    /// system pages, and its chrome hides them.
    pub fn browser_system_pages_enabled(&self) -> bool {
        self.browser_enabled()
            && self
                .browser
                .as_ref()
                .is_some_and(|browser| browser.webui.is_some())
    }

    /// `browser_enabled` narrowed by `browser.platforms`; an empty list keeps
    /// every target.
    pub fn browser_enabled_for(&self, platform: &str) -> bool {
        self.browser_enabled()
            && self.browser.as_ref().is_none_or(|browser| {
                browser.platforms.is_empty() || browser.platforms.iter().any(|p| p == platform)
            })
    }

    pub fn native_features_for_platform(&self, platform: &str) -> Vec<String> {
        let mut features = Vec::new();
        if self.app_service_enabled() {
            features.push("standard".to_string());
        }
        if self.webview_enabled() {
            features.push("webview".to_string());
        }
        // The browser capability brings its runtime on every platform it is enabled for.
        if self.browser_enabled_for(platform) {
            features.push("browser-shell".to_string());
        }
        if self.terminal_enabled(platform) {
            features.push("terminal-runtime".to_string());
        }
        if self.webview_enabled() && self.desktop_runtime_enabled(platform) {
            features.push("webview-input".to_string());
        }
        if self.proxy_enabled(platform) {
            features.push("proxy".to_string());
        }
        if self.control_enabled(platform) {
            features.push("control".to_string());
        }
        if self.computer_use_enabled(platform) {
            features.push("computer-use".to_string());
        }
        if self.media_capture_enabled() {
            match platform {
                "macos" | "windows" => features.push("desktop-realtime-capture".to_string()),
                "android" => features.push("android-capture".to_string()),
                "ios" => features.push("apple-capture".to_string()),
                "harmony" => features.push("harmony-capture".to_string()),
                _ => {}
            }
        }
        if self.browser_use_enabled(platform) {
            features.push("browser-use".to_string());
        }
        if self.devtools_enabled() {
            features.push("devtools".to_string());
        }
        if platform == "macos"
            && self
                .macos
                .as_ref()
                .is_some_and(|macos| macos.script_interrupt)
        {
            features.push("jscore-interrupt".to_string());
        }
        if platform == "ios" && self.ios.as_ref().and_then(|ios| ios.gpu).unwrap_or(true) {
            features.push("ios-gpu".to_string());
        }
        if platform == "harmony"
            && self
                .harmony
                .as_ref()
                .and_then(|harmony| harmony.gpu)
                .unwrap_or(true)
        {
            features.push("harmony-gpu".to_string());
        }
        if platform == "macos" && self.desktop_gpu_enabled(platform) {
            features.push("macos-gpu".to_string());
        }
        if platform == "windows"
            && self
                .windows
                .as_ref()
                .is_some_and(|windows| windows.js_engine == WindowsJsEngine::Jscore)
        {
            features.push("windows-jscore".to_string());
        }
        if platform == "windows" && self.desktop_gpu_enabled(platform) {
            features.push("windows-gpu".to_string());
        }
        features
    }

    pub fn native_features_for_platform_with_extra(
        &self,
        platform: &str,
        extra_features: &[String],
    ) -> Vec<String> {
        let mut features = self.native_features_for_platform(platform);
        append_native_features(&mut features, extra_features);
        if matches!(platform, "macos" | "windows") && !self.desktop_gpu_enabled(platform) {
            features.retain(|feature| feature != "terminal-runtime");
        }
        features
    }

    /// Load config from `lingxia.yaml` in the given directory.
    pub fn load(project_root: &Path) -> Result<Self> {
        let config_path = project_root.join(HOST_CONFIG_FILE);
        if !config_path.exists() {
            anyhow::bail!(
                "{} not found in {}. Run 'lingxia new' to create a new project.",
                HOST_CONFIG_FILE,
                project_root.display()
            );
        }

        let content = fs::read_to_string(&config_path)
            .with_context(|| format!("Failed to read {}", config_path.display()))?;

        let mut config: LingXiaConfig = yaml::from_str(&content)
            .with_context(|| format!("Failed to parse {}", config_path.display()))?;
        config.apply_surfaces()?;
        config.validate()?;

        Ok(config)
    }

    #[allow(dead_code)]
    /// Save config to `lingxia.yaml` in the given directory.
    pub fn save(&self, project_root: &Path) -> Result<()> {
        let config_path = project_root.join(HOST_CONFIG_FILE);

        let content = yaml::to_string(self).context("Failed to serialize config")?;

        fs::write(&config_path, content)
            .with_context(|| format!("Failed to write {}", HOST_CONFIG_FILE))?;

        Ok(())
    }

    /// Create a default Android config
    #[allow(dead_code)] // Used in tests
    pub fn new_android(project_name: &str, package_id: &str, home_app_id: &str) -> Self {
        Self {
            app: Some(HostAppConfig {
                project_name: project_name.to_string(),
                rust_lib_dir: None,
                package_id: package_id.to_string(),
                product_name: project_name.to_string(),
                product_names: BTreeMap::new(),
                languages: Vec::new(),
                product_version: "0.0.1".to_string(),
                lingxia_server: Some(LingxiaServer::Single("https://api.example.com".to_string())),
                lingxia_id: None,
                platforms: vec!["android".to_string()],
                home_app_id: Some(home_app_id.to_string()),
            }),
            android: Some(AndroidConfig {
                package_id: None,
                min_sdk: Some(28),
                target_sdk: Some(36),
                compile_sdk: Some(36),
                ndk_version: None, // Auto-detect
                api_level: None,   // Derive from minSdk/targetSdk
                google_play_store: None,
                oppo_store: None,
                honor_store: None,
                gpu: None,
            }),
            ios: None,
            macos: None,
            harmony: None,
            windows: None,
            features: Some(FeaturesConfig::default()),
            capabilities: Some(CapabilitiesConfig::default()),
            theme: None,
            settings_destination: None,
            browser: None,
            terminal: None,
            generated_ui: None,
            surfaces: None,
            app_links: None,
            web_credentials: None,
            resources: Some(ResourcesConfig {
                bundles: vec![ResourceBundleConfig {
                    bundle_type: ResourceBundleType::Lxapp,
                    app_id: home_app_id.to_string(),
                    lx_plugin_id: None,
                    path: Some(home_app_id.to_string()),
                    package: None,
                    version: None,
                    permissions: None,
                }],
            }),
            splash: None,
            assets: None,
            update: None,
        }
    }

    /// Map the top-level `surfaces:` block into the generated `ui` structure
    /// consumed by the runtime.
    fn apply_surfaces(&mut self) -> Result<()> {
        let Some(surfaces) = self.surfaces.as_ref() else {
            return Ok(());
        };
        if surfaces.is_empty() {
            return Err(anyhow!("surfaces: must contain at least one surface"));
        }
        let app = self
            .app
            .as_ref()
            .ok_or_else(|| anyhow!("surfaces requires app.platforms"))?;
        let app_platforms = validate_app_platforms(app)?;
        validate_surface_platforms(surfaces, &app_platforms)?;
        let first_platform = app_platforms
            .first()
            .ok_or_else(|| anyhow!("app.platforms must not be empty"))?;
        self.generated_ui = self.resolved_ui_for_platform(first_platform)?;
        Ok(())
    }

    pub(crate) fn resolved_ui_for_platform(&self, platform: &str) -> Result<Option<Value>> {
        let Some(surfaces) = self.surfaces.as_ref() else {
            return Ok(self.generated_ui.clone());
        };
        let app = self
            .app
            .as_ref()
            .ok_or_else(|| anyhow!("surfaces requires app.platforms"))?;
        // Terminal surfaces require wgpu even when the page renderer does not.
        let mut filtered;
        let surfaces = if matches!(platform, "macos" | "windows")
            && !self.desktop_gpu_enabled(platform)
        {
            filtered = surfaces.clone();
            filtered.retain(|s| s.native.as_deref().map(str::trim) != Some("terminal"));
            if !filtered
                .iter()
                .any(|s| surface_available_for_target(s, platform))
            {
                return Err(anyhow!(
                    "{platform}.gpu: false disables terminal; provide a non-terminal root surface"
                ));
            }
            &filtered
        } else {
            surfaces
        };
        surfaces_to_ui_for_target(
            surfaces,
            self.terminal_enabled(platform),
            self.browser_enabled_for(platform),
            platform,
            app.home_app_id.as_deref().unwrap_or_default().trim(),
        )
        .map(Some)
    }

    pub(crate) fn validate(&self) -> Result<()> {
        if let Some(browser) = &self.browser {
            for platform in &browser.platforms {
                if !matches!(
                    platform.as_str(),
                    "ios" | "android" | "macos" | "windows" | "harmony"
                ) {
                    return Err(anyhow!("unsupported browser.platforms entry: {platform}"));
                }
            }
        }
        if let Some(update) = self.update.as_ref() {
            update.validate()?;
        }
        validate_capability_dependencies(self.capabilities.as_ref())?;
        if let Some(AndroidGpu::Abis(abis)) = self.android.as_ref().and_then(|a| a.gpu.as_ref()) {
            for abi in abis {
                if !matches!(abi.as_str(), "arm64-v8a" | "armeabi-v7a") {
                    return Err(anyhow!(
                        "android.gpu lists `{abi}`; the ABIs are arm64-v8a and armeabi-v7a"
                    ));
                }
            }
        }
        if let Some(destination) = self.settings_destination.as_ref() {
            destination.validate().map_err(|message| anyhow!(message))?;
            if matches!(destination, SettingsDestination::BrowserControlPage { .. })
                && !self.browser_system_pages_enabled()
            {
                return Err(anyhow!(
                    "settingsDestination `browserControlPage` opens a browser system page, \
                     but browser.webui is not set (or capabilities.browser is off). Set \
                     browser.webui, or use `controlAppPage` or `nativeAction`."
                ));
            }
        }
        if let Some(app) = &self.app {
            if app.project_name.trim().is_empty() {
                return Err(anyhow!("app.projectName must not be empty"));
            }
            crate::host_identity::validate_product_name(&app.product_name)?;
            crate::host_identity::validate_product_names(&app.product_names)?;
            crate::host_identity::validate_languages(&app.languages)?;
            if crate::host_identity::non_empty_opt(Some(app.package_id.as_str())).is_none() {
                return Err(crate::host_identity::missing_app_package_id_error());
            }
            crate::host_identity::validate_package_id_field("app.packageId", &app.package_id)?;
            let app_platforms = validate_app_platforms(app)?;
            if let Some(update) = self.update.as_ref()
                && update.trusted_public_keys.is_empty()
                && app_platforms.iter().any(|platform| {
                    lingxia_host_config::update::resolve_update_channel(
                        update.channel,
                        &update.platforms,
                        platform,
                    ) == lingxia_host_config::UpdateChannel::Direct
                })
            {
                return Err(anyhow!(
                    "update.trustedPublicKeys is required for direct host updates"
                ));
            }
            for platform in &app_platforms {
                self.resolved_package_id(platform)?;
            }
            Version::parse(app.product_version.trim()).map_err(|_| {
                anyhow!("app.productVersion must be a semantic version (major.minor.patch)")
            })?;
            let home_app_id = app.home_app_id.as_deref().map(str::trim);
            if home_app_id.is_some_and(str::is_empty) {
                return Err(anyhow!("app.controlAppId must not be empty when set"));
            }
            if let Some(home_app_id) = home_app_id
                && is_home_forbidden_app_id(home_app_id)
            {
                return Err(anyhow!(
                    "app.controlAppId '{home_app_id}' is an SDK-reserved appId. Pick a different id \
                     for your control app (e.g. the project's reverse-domain identifier)."
                ));
            }
            if home_app_id.is_none() {
                validate_host_without_home_lxapp(self, &app_platforms)?;
            }
            if let Some(server) = app.lingxia_server.as_ref() {
                validate_lingxia_server(server)?;
            }
            for platform in &app_platforms {
                let Some(ui) = self.resolved_ui_for_platform(platform)? else {
                    if platform == "macos" {
                        return Err(anyhow!(
                            "surfaces is required for macOS host app projects; define top-level surfaces:"
                        ));
                    }
                    continue;
                };
                if platform == "macos" {
                    validate_macos_ui_config(
                        &ui,
                        self.terminal_enabled("macos"),
                        self.browser_enabled_for("macos"),
                    )?;
                }
            }
        }
        if let Some(android) = &self.android
            && android
                .package_id
                .as_deref()
                .is_some_and(|value| value.trim().is_empty())
        {
            return Err(anyhow!("android.packageId must not be empty"));
        }
        if let Some(ios) = &self.ios
            && ios
                .bundle_id
                .as_deref()
                .is_some_and(|value| value.trim().is_empty())
        {
            return Err(anyhow!("ios.bundleId must not be empty"));
        }
        if let Some(macos) = &self.macos
            && macos
                .bundle_id
                .as_deref()
                .is_some_and(|value| value.trim().is_empty())
        {
            return Err(anyhow!("macos.bundleId must not be empty"));
        }
        if let Some(harmony) = &self.harmony
            && harmony
                .bundle_name
                .as_deref()
                .is_some_and(|value| value.trim().is_empty())
        {
            return Err(anyhow!("harmony.bundleName must not be empty"));
        }
        if let Some(windows) = &self.windows {
            if windows
                .app_id
                .as_deref()
                .is_some_and(|value| value.trim().is_empty())
            {
                return Err(anyhow!("windows.appId must not be empty"));
            }
            if windows
                .executable_name
                .as_deref()
                .is_some_and(|value| value.trim().is_empty())
            {
                return Err(anyhow!("windows.executableName must not be empty"));
            }
        }
        if let Some(app_links) = &self.app_links {
            validate_associated_hosts(&app_links.hosts, "appLinks.hosts")?;
        }
        if let Some(web_credentials) = &self.web_credentials {
            validate_associated_hosts(&web_credentials.hosts, "webCredentials.hosts")?;
        }
        if let Some(resources) = &self.resources {
            let mut app_ids = HashSet::new();
            let mut plugin_ids = HashSet::new();
            for bundle in &resources.bundles {
                let id = match bundle.bundle_type {
                    ResourceBundleType::Lxapp => {
                        validate_lxapp_bundle_id(bundle, &mut app_ids)?;
                        bundle.app_id.trim()
                    }
                    ResourceBundleType::Lxplugin => {
                        validate_lxplugin_bundle(bundle, &mut plugin_ids)?
                    }
                };
                let has_path = bundle
                    .path
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|value| !value.is_empty());
                let has_package = bundle
                    .package
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|value| !value.is_empty());
                if has_path && has_package {
                    return Err(anyhow!(
                        "resources.bundles[{id}] must not set both path and package"
                    ));
                }
                if !bundle.is_lxapp() && !has_path && !has_package {
                    return Err(anyhow!(
                        "resources.bundles[{id}] (type: lxplugin) must set path or package"
                    ));
                }
                if bundle
                    .version
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|value| value.is_empty())
                {
                    return Err(anyhow!("resources.bundles[{id}].version must not be empty"));
                }
                if let Some(permissions) = &bundle.permissions {
                    let hosts = &permissions.network;
                    if hosts.iter().any(|host| host.trim().is_empty()) {
                        return Err(anyhow!(
                            "resources.bundles[{id}].permissions.network has an empty host"
                        ));
                    }
                    if hosts.len() > 1 && hosts.iter().any(|host| host == "*") {
                        return Err(anyhow!(
                            "resources.bundles[{id}].permissions.network: `*` cannot be combined with other hosts"
                        ));
                    }
                }
            }
        }
        let browser_webui = self
            .browser
            .as_ref()
            .and_then(|browser| browser.webui.as_ref());
        validate_lxapp_source("browser.webui", browser_webui)?;
        let terminal_settings = self
            .terminal
            .as_ref()
            .and_then(|terminal| terminal.settings.as_ref());
        validate_lxapp_source("terminal.settings", terminal_settings)?;
        if let Some(ui) = &self.generated_ui
            && !ui.is_object()
        {
            return Err(anyhow!("ui must be a JSON object"));
        }
        Ok(())
    }
}

pub fn append_native_features(features: &mut Vec<String>, extra_features: &[String]) {
    for feature in extra_features {
        let feature = feature.trim();
        if feature.is_empty() || features.iter().any(|existing| existing == feature) {
            continue;
        }
        features.push(feature.to_string());
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MacosUiSurfaceRole {
    Main,
    Aside,
    Float,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MacosUiContentKind {
    Lxapp,
    Url,
    NativeTerminal,
    NativeBrowser,
}

#[derive(Debug, Clone)]
struct MacosUiSurface {
    role: MacosUiSurfaceRole,
    content_kind: MacosUiContentKind,
    attach_to: Option<String>,
    edge: Option<String>,
}

fn non_empty_str<'a>(value: Option<&'a Value>, field: &str) -> Result<&'a str> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("{field} must be a non-empty string"))
}

fn optional_non_empty_str(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

/// App IDs whose assets are owned by SDK-internal hosts rather than resource bundles.
///
/// Source of truth for each entry (kept in sync manually to avoid pulling the
/// full browser runtime into the CLI build):
/// - the browser webui's id mirrors `lingxia_browser::BUILTIN_BROWSER_APPID`;
/// - the terminal settings' id mirrors `lingxia_terminal_config::SETTINGS_APP_ID`.
const RESOURCE_FORBIDDEN_APP_IDS: &[&str] = &[
    crate::host_assets::BROWSER_WEBUI.app_id,
    crate::host_assets::TERMINAL_SETTINGS.app_id,
    "app.lingxia.host-surface-owner",
];

fn validate_lxapp_source(key: &str, source: Option<&LxappSourceConfig>) -> Result<()> {
    let Some(source) = source else {
        return Ok(());
    };
    let set = |value: &Option<String>| {
        value
            .as_deref()
            .map(str::trim)
            .is_some_and(|v| !v.is_empty())
    };
    if set(&source.path) && set(&source.package) {
        return Err(anyhow!("{key} must use either path or package, not both"));
    }
    if source
        .version
        .as_deref()
        .map(str::trim)
        .is_some_and(str::is_empty)
    {
        return Err(anyhow!("{key}.version must not be empty"));
    }
    Ok(())
}

fn is_resource_forbidden_app_id(app_id: &str) -> bool {
    RESOURCE_FORBIDDEN_APP_IDS.contains(&app_id)
}

fn is_home_forbidden_app_id(app_id: &str) -> bool {
    RESOURCE_FORBIDDEN_APP_IDS.contains(&app_id)
}

fn validate_lxapp_bundle_id(
    bundle: &ResourceBundleConfig,
    app_ids: &mut HashSet<String>,
) -> Result<()> {
    let app_id = bundle.app_id.trim();
    if app_id.is_empty() {
        return Err(anyhow!("resources.bundles[].appId must not be empty"));
    }
    if bundle.lx_plugin_id.is_some() {
        return Err(anyhow!(
            "resources.bundles[{app_id}] sets lxPluginId; only `type: lxplugin` bundles name a plugin"
        ));
    }
    if let Some(system) = crate::host_assets::system_lxapp(app_id) {
        let key = system.key;
        return Err(anyhow!(
            "resources.bundles[{app_id}] uses an SDK-reserved appId. \
             Supply it with `{key}.path` (or `{key}.package`) \
             instead of declaring `{app_id}` as a resource bundle."
        ));
    }
    if is_resource_forbidden_app_id(app_id) {
        return Err(anyhow!(
            "resources.bundles[{app_id}] uses an SDK-reserved appId"
        ));
    }
    // Bundles land in the asset root as a directory named by appId, where
    // `hostassets/` is the `assets:` namespace, `lxplugin/` holds bundled plugins and
    // `theme-fonts/` the fonts of the theme. Most file systems do not tell case apart.
    let reserved = ["hostassets", "lxplugin", lingxia_theme::FONTS_DIR];
    if (reserved.iter()).any(|name| app_id.eq_ignore_ascii_case(name)) {
        return Err(anyhow!(
            "resources.bundles appId '{app_id}' collides with a reserved asset directory"
        ));
    }
    if !app_ids.insert(app_id.to_string()) {
        return Err(anyhow!("resources.bundles appId must be unique: {app_id}"));
    }
    Ok(())
}

/// Checks a `type: lxplugin` bundle's identity and returns its `lxPluginId`.
fn validate_lxplugin_bundle<'a>(
    bundle: &'a ResourceBundleConfig,
    plugin_ids: &mut HashSet<String>,
) -> Result<&'a str> {
    let plugin_id = bundle.plugin_id().unwrap_or_default();
    if plugin_id.is_empty() {
        return Err(anyhow!(
            "resources.bundles[].lxPluginId must not be empty for `type: lxplugin`"
        ));
    }
    if !bundle.app_id.trim().is_empty() {
        return Err(anyhow!(
            "resources.bundles[{plugin_id}] (type: lxplugin) names its plugin with lxPluginId, not appId"
        ));
    }
    if matches!(plugin_id, "." | "..") || plugin_id.contains(['/', '\\', '\0']) {
        return Err(anyhow!(
            "resources.bundles lxPluginId is not a valid plugin id: {plugin_id:?}"
        ));
    }
    if bundle.permissions.is_some() {
        return Err(anyhow!(
            "resources.bundles[{plugin_id}].permissions applies only to `type: lxapp` bundles"
        ));
    }
    if !plugin_ids.insert(plugin_id.to_string()) {
        return Err(anyhow!(
            "resources.bundles lxPluginId must be unique: {plugin_id}"
        ));
    }
    Ok(plugin_id)
}

fn validate_associated_hosts(hosts: &AppLinkHosts, context: &str) -> Result<()> {
    match hosts {
        AppLinkHosts::Single(hosts) => {
            for host in hosts {
                validate_applink_host(host, context)?;
            }
        }
        AppLinkHosts::PerEnv(per) => {
            let entries = [("dev", per.dev.as_deref()), ("prod", per.prod.as_deref())];
            if entries.iter().all(|(_, hosts)| hosts.is_none()) {
                return Err(anyhow!(
                    "{context} must configure at least one of dev or prod"
                ));
            }
            for (name, hosts) in entries {
                if let Some(hosts) = hosts {
                    for host in hosts {
                        validate_applink_host(host, &format!("{context}.{name}"))?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn validate_applink_host(host: &str, context: &str) -> Result<()> {
    let raw_host = host;
    let host = raw_host.trim();
    if host.is_empty() {
        return Err(anyhow!("{context} entries must not be empty"));
    }
    if host.len() != raw_host.len() {
        return Err(anyhow!(
            "{context} entries must not contain surrounding whitespace"
        ));
    }
    if host.len() > 253 {
        return Err(anyhow!(
            "{context} entries must be DNS host names, got '{host}'"
        ));
    }
    let labels = host.split('.').collect::<Vec<_>>();
    if labels.len() < 2
        || labels.iter().any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
    {
        return Err(anyhow!(
            "{context} entries must be DNS host names, got '{host}'"
        ));
    }

    Ok(())
}

fn validate_macos_ui_config(
    ui: &Value,
    terminal_enabled: bool,
    browser_enabled: bool,
) -> Result<()> {
    let ui_obj = ui
        .as_object()
        .ok_or_else(|| anyhow!("ui must be a JSON object"))?;
    let launch = ui_obj
        .get("launch")
        .and_then(Value::as_object)
        .ok_or_else(|| anyhow!("ui.launch must be an object"))?;
    let initial_surface = non_empty_str(launch.get("initialSurface"), "ui.launch.initialSurface")?;
    if let Some(open_on_launch) = launch.get("openOnLaunch")
        && open_on_launch.as_bool().is_none()
    {
        return Err(anyhow!("ui.launch.openOnLaunch must be a boolean"));
    }
    let surfaces = ui_obj
        .get("surfaces")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("ui.surfaces must be an array"))?;
    if surfaces.is_empty() {
        return Err(anyhow!("ui.surfaces must contain at least one surface"));
    }
    let activators = ui_obj
        .get("activators")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("ui.activators must be an array"));
    let activators = activators?;

    let mut all_surface_ids = HashSet::<String>::new();
    let mut surface_by_id = HashMap::<String, MacosUiSurface>::new();
    let mut skipped_surface_ids = HashSet::<String>::new();
    let mut seen_app_ids = HashSet::<String>::new();

    for (index, surface) in surfaces.iter().enumerate() {
        let obj = surface
            .as_object()
            .ok_or_else(|| anyhow!("ui.surfaces[{index}] must be an object"))?;
        let id = non_empty_str(obj.get("id"), &format!("ui.surfaces[{index}].id"))?;
        if !all_surface_ids.insert(id.to_string()) {
            return Err(anyhow!("duplicate ui surface id '{id}'"));
        }
        if !ui_surface_available_on_platform(obj, "macos", &format!("ui.surfaces[{index}]"))? {
            skipped_surface_ids.insert(id.to_string());
            continue;
        }

        let role = non_empty_str(obj.get("role"), &format!("ui.surfaces[{index}].role"))?;
        let role = match role {
            "main" => MacosUiSurfaceRole::Main,
            "aside" => MacosUiSurfaceRole::Aside,
            "float" => MacosUiSurfaceRole::Float,
            other => {
                return Err(anyhow!("ui surface '{id}' has unknown role '{other}'"));
            }
        };
        let content = obj
            .get("content")
            .and_then(Value::as_object)
            .ok_or_else(|| anyhow!("ui.surfaces[{index}].content must be an object"))?;
        let kind = non_empty_str(
            content.get("kind"),
            &format!("ui.surfaces[{index}].content.kind"),
        )?;
        let content_kind = match kind {
            "lxapp" => {
                let app_id = non_empty_str(
                    content.get("appId"),
                    &format!("ui.surfaces[{index}].content.appId"),
                )?;
                if !seen_app_ids.insert(app_id.to_string()) {
                    return Err(anyhow!(
                        "macOS app UI currently requires unique lxapp content.appId values; duplicate '{app_id}'"
                    ));
                }
                MacosUiContentKind::Lxapp
            }
            "page" => {
                non_empty_str(
                    content.get("page"),
                    &format!("ui.surfaces[{index}].content.page"),
                )?;
                return Err(anyhow!(
                    "ui surface '{id}' uses declarative page content, which is not admitted on macOS"
                ));
            }
            "url" => {
                non_empty_str(
                    content.get("url"),
                    &format!("ui.surfaces[{index}].content.url"),
                )?;
                if !browser_enabled {
                    return Err(anyhow!(
                        "ui surface '{id}' uses url content but capabilities.browser is not enabled"
                    ));
                }
                MacosUiContentKind::Url
            }
            "native" => {
                let name = non_empty_str(
                    content.get("name"),
                    &format!("ui.surfaces[{index}].content.name"),
                )?;
                if content.contains_key("backend") {
                    return Err(anyhow!(
                        "ui surface '{id}' must not set content.backend; native runtime is selected internally"
                    ));
                }
                match NativeSurfaceName::parse(name)? {
                    NativeSurfaceName::Terminal => {
                        if !terminal_enabled {
                            return Err(anyhow!(
                                "ui surface '{id}' uses terminal content but capabilities.terminal is not enabled"
                            ));
                        }
                        MacosUiContentKind::NativeTerminal
                    }
                    NativeSurfaceName::Browser => {
                        if !browser_enabled {
                            return Err(anyhow!(
                                "ui surface '{id}' uses browser content but capabilities.browser is not enabled"
                            ));
                        }
                        MacosUiContentKind::NativeBrowser
                    }
                }
            }
            _ => {
                return Err(anyhow!(
                    "ui surface '{id}' uses unsupported macOS content.kind '{kind}'"
                ));
            }
        };

        surface_by_id.insert(
            id.to_string(),
            MacosUiSurface {
                role,
                content_kind,
                attach_to: optional_non_empty_str(obj.get("attachTo")),
                edge: optional_non_empty_str(obj.get("edge")),
            },
        );
    }

    if surface_by_id.is_empty() {
        return Err(anyhow!(
            "ui.surfaces must contain at least one surface available on macOS"
        ));
    }

    let Some(initial) = surface_by_id.get(initial_surface) else {
        if skipped_surface_ids.contains(initial_surface) {
            return Err(anyhow!(
                "ui.launch.initialSurface '{initial_surface}' is not available on macOS"
            ));
        }
        return Err(anyhow!(
            "ui.launch.initialSurface references unknown surface '{initial_surface}'"
        ));
    };
    if !matches!(
        initial.role,
        MacosUiSurfaceRole::Main | MacosUiSurfaceRole::Float
    ) {
        return Err(anyhow!(
            "ui.launch.initialSurface must reference a supported macOS surface"
        ));
    }

    let main_ids = surface_by_id
        .iter()
        .filter_map(|(id, surface)| {
            (surface.role == MacosUiSurfaceRole::Main).then_some(id.as_str())
        })
        .collect::<Vec<_>>();
    let float_ids = surface_by_id
        .iter()
        .filter_map(|(id, surface)| {
            (surface.role == MacosUiSurfaceRole::Float).then_some(id.as_str())
        })
        .collect::<Vec<_>>();
    if main_ids.is_empty() && float_ids.len() != 1 {
        return Err(anyhow!(
            "macOS app UI requires at least one main or one tray float root"
        ));
    }
    if main_ids.len() > 1 {
        return Err(anyhow!(
            "macOS app UI requires exactly one declared main surface"
        ));
    }
    if !main_ids.is_empty() && !float_ids.is_empty() {
        return Err(anyhow!(
            "macOS app UI cannot combine main surfaces with a tray float root"
        ));
    }

    for (id, surface) in &surface_by_id {
        if surface.content_kind == MacosUiContentKind::NativeTerminal
            && surface.role == MacosUiSurfaceRole::Aside
        {
            let edge = surface
                .edge
                .as_deref()
                .ok_or_else(|| anyhow!("terminal ui surface '{id}' requires edge"))?;
            if edge != "bottom" && edge != "top" {
                return Err(anyhow!(
                    "terminal ui surface '{id}' must use edge 'top' or 'bottom'"
                ));
            }
        }
        if surface.content_kind == MacosUiContentKind::NativeBrowser
            && surface.role != MacosUiSurfaceRole::Main
        {
            return Err(anyhow!(
                "native browser ui surface '{id}' must use role 'main'"
            ));
        }
        if surface.content_kind == MacosUiContentKind::Url
            && surface.role != MacosUiSurfaceRole::Main
        {
            return Err(anyhow!(
                "url ui surface '{id}' must use role 'main' on macOS"
            ));
        }

        match surface.role {
            MacosUiSurfaceRole::Main | MacosUiSurfaceRole::Float => {
                if surface.attach_to.is_some() {
                    return Err(anyhow!("root ui surface '{id}' cannot set attachTo"));
                }
            }
            MacosUiSurfaceRole::Aside => {
                let parent_id = surface
                    .attach_to
                    .as_deref()
                    .ok_or_else(|| anyhow!("aside ui surface '{id}' requires attachTo"))?;
                let parent = surface_by_id.get(parent_id).ok_or_else(|| {
                    anyhow!("ui surface '{id}' attaches to unknown surface '{parent_id}'")
                })?;
                if parent.role != MacosUiSurfaceRole::Main {
                    return Err(anyhow!(
                        "macOS app UI currently does not support aside -> aside; surface '{id}' attaches to '{parent_id}'"
                    ));
                }
                if parent_id != initial_surface {
                    return Err(anyhow!(
                        "macOS app UI requires asides to attach to launch.initialSurface"
                    ));
                }
                let edge = surface
                    .edge
                    .as_deref()
                    .ok_or_else(|| anyhow!("aside ui surface '{id}' requires edge"))?;
                match edge {
                    "start" | "end" | "bottom" | "top" => {}
                    other => {
                        return Err(anyhow!(
                            "aside ui surface '{id}' has unknown edge '{other}'"
                        ));
                    }
                }
            }
        }
    }

    let mut seen_activator_ids = HashSet::<String>::new();
    for (index, activator) in activators.iter().enumerate() {
        let obj = activator
            .as_object()
            .ok_or_else(|| anyhow!("ui.activators[{index}] must be an object"))?;
        let id = non_empty_str(obj.get("id"), &format!("ui.activators[{index}].id"))?;
        let kind = non_empty_str(obj.get("kind"), &format!("ui.activators[{index}].kind"))?;
        let action = obj
            .get("action")
            .and_then(Value::as_object)
            .ok_or_else(|| anyhow!("ui.activators[{index}].action must be an object"))?;
        let action_kind = non_empty_str(
            action.get("kind"),
            &format!("ui.activators[{index}].action.kind"),
        )?;
        match action_kind {
            "toggleSurface" | "openSurface" => {}
            other => {
                return Err(anyhow!(
                    "ui activator '{id}' has unknown action.kind '{other}'"
                ));
            }
        }
        let action_surface = non_empty_str(
            action.get("surface"),
            &format!("ui.activators[{index}].action.surface"),
        )?;
        if skipped_surface_ids.contains(action_surface) {
            continue;
        }
        if !surface_by_id.contains_key(action_surface) {
            return Err(anyhow!(
                "ui activator '{id}' references unknown surface '{action_surface}'"
            ));
        }

        let mut keep_activator = true;
        match kind {
            "menuBarItem" | "appActivation" => {
                if obj.get("hostSurface").is_some() {
                    return Err(anyhow!(
                        "ui activator '{id}' with kind '{kind}' cannot set hostSurface"
                    ));
                }
            }
            "sidebarItem" | "toolbarItem" | "titlebarItem" => {
                let host_surface = non_empty_str(
                    obj.get("hostSurface"),
                    &format!("ui.activators[{index}].hostSurface"),
                )?;
                if skipped_surface_ids.contains(host_surface) {
                    keep_activator = false;
                } else if !surface_by_id.contains_key(host_surface) {
                    return Err(anyhow!(
                        "ui activator '{id}' references unknown hostSurface '{host_surface}'"
                    ));
                }
            }
            other => {
                return Err(anyhow!("ui activator '{id}' has unknown kind '{other}'"));
            }
        }
        if !keep_activator {
            continue;
        }
        if !seen_activator_ids.insert(id.to_string()) {
            return Err(anyhow!("duplicate ui activator id '{id}'"));
        }
    }

    Ok(())
}

fn ui_surface_available_on_platform(
    surface: &Map<String, Value>,
    platform: &str,
    context: &str,
) -> Result<bool> {
    let Some(platforms) = surface.get("platforms") else {
        return Ok(true);
    };
    let platforms = platforms
        .as_array()
        .ok_or_else(|| anyhow!("{context}.platforms must be an array"))?;
    if platforms.is_empty() {
        return Ok(true);
    }
    for (index, platform_value) in platforms.iter().enumerate() {
        let value = platform_value
            .as_str()
            .ok_or_else(|| anyhow!("{context}.platforms[{index}] must be a string"))?;
        if value.eq_ignore_ascii_case(platform) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn has_host_config(project_root: &Path) -> bool {
    project_root.join(HOST_CONFIG_FILE).exists()
}

fn validate_lingxia_server(cfg: &LingxiaServer) -> Result<()> {
    match cfg {
        LingxiaServer::Single(url) => {
            if url.trim().is_empty() {
                return Err(anyhow!("app.lingxiaServer must not be empty"));
            }
        }
        LingxiaServer::PerEnv(per) => {
            let entries = [("dev", per.dev.as_deref()), ("prod", per.prod.as_deref())];
            if entries.iter().all(|(_, url)| url.is_none()) {
                return Err(anyhow!(
                    "app.lingxiaServer must configure at least one of dev or prod"
                ));
            }
            for (name, url) in entries {
                if let Some(url) = url
                    && url.trim().is_empty()
                {
                    return Err(anyhow!("app.lingxiaServer.{name} must not be empty"));
                }
            }
        }
    }
    Ok(())
}

impl LingXiaConfig {
    /// Resolve the active environment for this build.
    ///
    /// Env is a build-time property with built-in package-id suffixes
    /// (`dev`=".dev", `prod`=none). YAML only overrides server and app-link
    /// hosts.
    ///
    /// - `lingxia_server`: `app.lingxiaServer` is queried; `Single` applies
    ///   everywhere, `PerEnv` selects by env. Empty string if not configured.
    /// - `package_id_suffix`: the env's built-in suffix.
    /// - `app_link_hosts`: `appLinks.hosts` is queried the same way; `Single`
    ///   applies everywhere, `PerEnv` selects by env. Empty if AppLinks are
    ///   off for this env.
    /// - `web_credential_hosts`: `webCredentials.hosts`, selected the same way.
    pub fn resolve_env(&self, version: AppEnv) -> Result<ResolvedEnv> {
        let app = self
            .app
            .as_ref()
            .ok_or_else(|| anyhow!("Missing app section in {}", HOST_CONFIG_FILE))?;

        let lingxia_server = app
            .lingxia_server
            .as_ref()
            .and_then(|cfg| cfg.for_env(version))
            .map(str::to_string)
            .unwrap_or_default();

        let package_id_suffix = version.default_package_id_suffix().map(str::to_string);

        let app_link_hosts = self
            .app_links
            .as_ref()
            .map(|links| links.hosts.for_env(version).to_vec())
            .unwrap_or_default();

        let web_credential_hosts = self
            .web_credentials
            .as_ref()
            .map(|credentials| credentials.hosts.for_env(version).to_vec())
            .unwrap_or_default();

        Ok(ResolvedEnv {
            version,
            lingxia_server,
            package_id_suffix,
            app_link_hosts,
            web_credential_hosts,
        })
    }
}

pub fn dir_matches_host_config(dir: &Path, requested_name: &str) -> bool {
    dir.join(requested_name).exists()
}

#[cfg(test)]
mod tests;
