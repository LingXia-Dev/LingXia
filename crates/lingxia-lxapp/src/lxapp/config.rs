use crate::lxapp::page_chrome::AppearancePreference;
use crate::lxapp::tabbar::TabBar;
use crate::lxapp::version::Version;
use serde::de::Error as DeError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

/// LxApp basic information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LxAppInfo {
    /// LxApp name
    pub app_name: String,
    /// LxApp version
    pub version: String,
    /// LxApp channel (release|draft)
    pub release_type: String,
}

/// Plugin definition embedded in `lxapp.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub(crate) struct LxPlugin {
    /// Plugin unique identifier - must match the plugin's lxPluginId.
    #[serde(default, rename = "lxPluginId")]
    pub lx_plugin_id: String,
    /// Plugin version requirement (`"^major.minor.patch"` or `"major.minor.patch"`).
    #[serde(default)]
    pub version: String,
}

impl LxPlugin {
    pub fn version_req(
        &self,
    ) -> Result<lingxia_update::PluginVersionReq, lingxia_update::VersionError> {
        lingxia_update::PluginVersionReq::parse(&self.version)
    }
}

/// App config from lxapp.json
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub(crate) enum LxAppLogicEntry {
    Enabled(bool),
    Entry(String),
}

/// A page route. Whether it renders natively is its page config's `renderer`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LxAppPageEntry {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[allow(non_snake_case)]
pub(crate) struct LxAppConfig {
    /// LingXia App ID
    #[serde(default)]
    pub appId: String,

    /// LingXia App name
    #[serde(default, alias = "name")]
    pub appName: String,

    /// LingXia App version
    #[serde(default)]
    pub version: String,

    /// Lowest host SDK runtime that may open this package.
    #[serde(default)]
    pub minRuntime: Option<String>,

    /// Logic entry configuration.
    ///
    /// - omitted => defaults to `logic.js`
    /// - false => disable logic/appservice entirely; page presentation config still applies
    /// - true => use default `logic.js`
    /// - "path/to/entry.js" => use a custom entry inside the lxapp package
    #[serde(default)]
    pub logic: Option<LxAppLogicEntry>,

    /// List of page paths (relative to app root)
    #[serde(default)]
    // The build writes `pages` and `renderer`; the schema describes the file an author writes.
    #[cfg_attr(feature = "schema", schemars(skip))]
    pub(crate) pages: Vec<LxAppPageEntry>,

    /// Tab bar configuration
    pub(crate) tabBar: Option<TabBar>,

    /// Lxapp-scoped palette preference. A saved user preference takes
    /// precedence over this manifest default.
    #[serde(default)]
    pub(crate) appearance: AppearancePreference,

    /// Plugin definitions.
    #[serde(default)]
    pub(crate) plugins: BTreeMap<String, LxPlugin>,

    /// How every page of the lxapp renders: `webview` (default) or `gpu`.
    #[serde(default)]
    #[cfg_attr(feature = "schema", schemars(skip))]
    pub(crate) renderer: crate::page::config::PageRenderer,

    /// The languages the lxapp's text is written in, the first being its fallback.
    #[serde(default)]
    pub(crate) languages: Vec<String>,

    /// The largest factor the system text size may scale this lxapp's GPU text by, `1.0`–`3.0`.
    #[serde(default)]
    pub(crate) maxTextScale: Option<f64>,

    /// How a downloaded update of this lxapp reaches the user.
    #[serde(default)]
    pub(crate) update: LxAppUpdateConfig,
}

/// lxapp.json `update`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct LxAppUpdateConfig {
    /// Whether LingXia asks the user to restart into a ready update when the lxapp registers
    /// no `lx.app.update.onReady`. `false` leaves the update for the next start.
    #[serde(default = "prompt_by_default")]
    pub(crate) prompt: bool,
}

fn prompt_by_default() -> bool {
    true
}

impl Default for LxAppUpdateConfig {
    fn default() -> Self {
        Self { prompt: true }
    }
}

/// The text scale an lxapp that names none is held to.
pub(crate) const DEFAULT_MAX_TEXT_SCALE: f64 = 2.0;
pub(crate) const TEXT_SCALE_LIMITS: std::ops::RangeInclusive<f64> = 1.0..=3.0;

impl LxAppConfig {
    /// Business code 6002 when `runtime_version` is below `minRuntime`.
    pub(crate) fn ensure_runtime_satisfies(
        &self,
        appid: &str,
        runtime_version: &str,
    ) -> Result<(), lingxia_error::Error> {
        let Some(required) = self.minRuntime.as_deref() else {
            return Ok(());
        };
        lingxia_update::ensure_runtime_satisfies(required, runtime_version, appid, &self.version)
            .map_err(|error| crate::error::requires_runtime_upgrade(error.to_string()))
    }

    /// Create AppConfig from serde_json::Value
    pub fn from_value(value: Value) -> Result<Self, serde_json::Error> {
        if let Some(object) = value.as_object() {
            if object.contains_key("appService") {
                return Err(serde_json::Error::custom(
                    r#""appService" is no longer supported; use "logic" instead"#,
                ));
            }
            validate_removed_tabbar_fields(object)?;
            validate_plugin_declarations(object)?;
        }

        let mut config: Self = serde_json::from_value(value)?;
        config.validate()?;
        Ok(config)
    }

    /// Get the initial route (first page in the pages array)
    pub fn get_initial_route(&self) -> String {
        self.pages
            .first()
            .map(|page| page.path.clone())
            .unwrap_or_default()
    }

    pub fn page_paths(&self) -> Vec<String> {
        self.pages.iter().map(|page| page.path.clone()).collect()
    }

    pub fn page_entries(&self) -> Vec<LxAppPageEntry> {
        self.pages.clone()
    }

    /// The configured name of the page at `path`, with or without the
    /// renderer's file extension.
    pub fn page_name_by_path(&self, path: &str) -> Option<String> {
        fn stem(path: &str) -> &str {
            let file_start = path.rfind('/').map_or(0, |slash| slash + 1);
            match path[file_start..].rfind('.') {
                Some(dot) => &path[..file_start + dot],
                None => path,
            }
        }
        let path = stem(path);
        self.pages
            .iter()
            .find(|page| stem(&page.path) == path)
            .map(|page| page.name.clone())
    }

    pub fn page_path_by_name(&self, name: &str) -> Option<String> {
        self.pages
            .iter()
            .find(|page| page.name == name)
            .map(|page| page.path.clone())
    }

    pub(crate) fn max_text_scale(&self) -> f64 {
        self.maxTextScale.unwrap_or(DEFAULT_MAX_TEXT_SCALE)
    }

    pub(crate) fn update_prompt(&self) -> bool {
        self.update.prompt
    }

    pub fn logic_entry(&self) -> Option<String> {
        match &self.logic {
            Some(LxAppLogicEntry::Enabled(false)) => None,
            Some(LxAppLogicEntry::Enabled(true)) => Some("logic.js".to_string()),
            Some(LxAppLogicEntry::Entry(entry)) => Some(entry.clone()),
            None => Some("logic.js".to_string()),
        }
    }

    /// Get LxApp basic information for FFI
    pub fn get_lxapp_info(&self, release_type: &str) -> LxAppInfo {
        LxAppInfo {
            app_name: self.appName.clone(),
            version: self.version.clone(),
            release_type: release_type.to_string(),
        }
    }

    fn validate(&mut self) -> Result<(), serde_json::Error> {
        if self
            .maxTextScale
            .is_some_and(|max| !TEXT_SCALE_LIMITS.contains(&max))
        {
            return Err(serde_json::Error::custom(
                r#""maxTextScale" must be between 1.0 and 3.0"#,
            ));
        }
        if self.version.trim().is_empty() {
            return Err(serde_json::Error::custom(r#""version" must not be empty"#));
        }
        Version::parse(self.version.trim()).map_err(|_| {
            serde_json::Error::custom(r#""version" must be a semantic version (major.minor.patch)"#)
        })?;
        self.version = self.version.trim().to_string();

        if let Some(min_runtime) = self.minRuntime.as_mut() {
            let trimmed = min_runtime.trim();
            if trimmed.is_empty() {
                self.minRuntime = None;
            } else {
                Version::parse(trimmed).map_err(|_| {
                    serde_json::Error::custom(
                        r#""minRuntime" must be a semantic version (major.minor.patch)"#,
                    )
                })?;
                *min_runtime = trimmed.to_string();
            }
        }

        if let Some(LxAppLogicEntry::Entry(entry)) = &mut self.logic {
            let trimmed = entry.trim();
            if trimmed.is_empty() {
                return Err(serde_json::Error::custom(
                    r#""logic" entry must not be empty"#,
                ));
            }
            if !is_safe_logic_entry(trimmed) {
                return Err(serde_json::Error::custom(format!(
                    r#""logic" entry must stay within the lxapp package: {:?}"#,
                    entry
                )));
            }
            *entry = trimmed.to_string();
        }

        if self.pages.is_empty() {
            return Err(serde_json::Error::custom(r#""pages" must not be empty"#));
        }

        let mut page_names = BTreeSet::new();
        for page in &self.pages {
            if !is_valid_page_name(&page.name) {
                return Err(serde_json::Error::custom(format!(
                    r#""pages" entry name must use letters, numbers, '_' or '-': {:?}"#,
                    page.name
                )));
            }
            if !page_names.insert(page.name.as_str()) {
                return Err(serde_json::Error::custom(format!(
                    r#""pages" entry name must be unique: {:?}"#,
                    page.name
                )));
            }
            if !is_safe_page_path(&page.path) {
                return Err(serde_json::Error::custom(format!(
                    r#""pages" entry path must stay within the lxapp package: {:?}"#,
                    page.path
                )));
            }
            if !lingxia_surface::WebTag::is_page_path(&page.path) {
                return Err(serde_json::Error::custom(format!(
                    r#""pages" entry path must not contain {:?}: {:?}"#,
                    lingxia_surface::WebTag::CHILD_MARKER,
                    page.path
                )));
            }
            if is_reserved_plugin_prefix(&page.name) || is_reserved_plugin_prefix(&page.path) {
                return Err(serde_json::Error::custom(format!(
                    r#""pages" entry must not use the reserved "lxplugin/" prefix: {:?} ({:?})"#,
                    page.name, page.path
                )));
            }
        }

        for (plugin_name, plugin) in &mut self.plugins {
            if !is_safe_plugin_component(plugin_name) {
                return Err(serde_json::Error::custom(format!(
                    r#""plugins" names must be safe path components: {:?}"#,
                    plugin_name
                )));
            }
            let plugin_id = plugin.lx_plugin_id.trim();
            if !is_safe_plugin_component(plugin_id) {
                return Err(serde_json::Error::custom(format!(
                    r#""plugins.{}.lxPluginId" must be a non-empty safe path component: {:?}"#,
                    plugin_name, plugin.lx_plugin_id
                )));
            }
            plugin.lx_plugin_id = plugin_id.to_string();

            let version = plugin.version.trim();
            lingxia_update::PluginVersionReq::parse(version).map_err(|_| {
                serde_json::Error::custom(format!(
                    r#""plugins.{}.version" must be "major.minor.patch" or "^major.minor.patch": {:?}"#,
                    plugin_name, plugin.version
                ))
            })?;
            plugin.version = version.to_string();
        }

        let pages: Vec<(&str, &str)> = self
            .pages
            .iter()
            .map(|page| (page.name.as_str(), page.path.as_str()))
            .collect();
        if let Some(tabbar) = &mut self.tabBar {
            tabbar.validate(&pages).map_err(serde_json::Error::custom)?;
        }

        Ok(())
    }
}

fn validate_removed_tabbar_fields(
    object: &serde_json::Map<String, Value>,
) -> Result<(), serde_json::Error> {
    let Some(tabbar) = object.get("tabBar").and_then(Value::as_object) else {
        return Ok(());
    };
    for field in [
        "style",
        "color",
        "selectedColor",
        "backgroundColor",
        "borderStyle",
    ] {
        if tabbar.contains_key(field) {
            return Err(serde_json::Error::custom(format!(
                "tabBar.{field}: colours come from the theme (the lxapp's theme.json, else the host's)"
            )));
        }
    }
    for (field, replacement) in [
        ("list", "tabBar.items"),
        ("position", "remove it; the host owns tabbar placement"),
        ("dimension", "remove it; the host owns tabbar size"),
    ] {
        if tabbar.contains_key(field) {
            return Err(serde_json::Error::custom(format!(
                "tabBar.{field}: removed; use {replacement}"
            )));
        }
    }
    if let Some(items) = tabbar.get("items").and_then(Value::as_array) {
        for (index, item) in items.iter().enumerate() {
            if item.get("pagePath").is_some() {
                return Err(serde_json::Error::custom(format!(
                    "tabBar.items[{index}].pagePath: removed; use page (the configured page name from pages[].name)"
                )));
            }
        }
    }
    Ok(())
}

fn is_valid_page_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn is_safe_page_path(path: &str) -> bool {
    let path = path.trim();
    !path.is_empty()
        && !path.contains('\\')
        && !Path::new(path).is_absolute()
        && Path::new(path)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

fn is_safe_logic_entry(entry: &str) -> bool {
    if entry.contains('\\') {
        return false;
    }

    Path::new(entry)
        .components()
        .all(|component| matches!(component, Component::Normal(_)))
}

fn validate_plugin_declarations(
    object: &serde_json::Map<String, Value>,
) -> Result<(), serde_json::Error> {
    let Some(plugins_val) = object.get("plugins") else {
        return Ok(());
    };
    let Some(plugins) = plugins_val.as_object() else {
        return Err(serde_json::Error::custom(
            r#""plugins" must be an object mapping alias to { lxPluginId, version }"#,
        ));
    };
    for (alias, entry_val) in plugins {
        let Some(entry) = entry_val.as_object() else {
            return Err(serde_json::Error::custom(format!(
                r#"plugins.{alias}: expected an object with "lxPluginId" and "version""#
            )));
        };
        if entry.contains_key("main") {
            return Err(serde_json::Error::custom(format!(
                "plugins.{alias}.main: removed; the plugin's own lxplugin.json owns its logic entry"
            )));
        }
        if entry.contains_key("pages") {
            return Err(serde_json::Error::custom(format!(
                "plugins.{alias}.pages: removed; plugin pages are private and opened via lx.plugin.open"
            )));
        }
        for key in entry.keys() {
            if key != "lxPluginId" && key != "version" {
                return Err(serde_json::Error::custom(format!(
                    r#"plugins.{alias}.{key}: unknown field; only "lxPluginId" and "version" are allowed"#
                )));
            }
        }
    }
    Ok(())
}

pub(crate) fn is_reserved_plugin_prefix(value: &str) -> bool {
    let trimmed = value.trim().trim_start_matches('/');
    trimmed == "lxplugin" || trimmed.starts_with("lxplugin/")
}

pub(crate) fn is_safe_plugin_component(value: &str) -> bool {
    !value.is_empty()
        && !value.contains('/')
        && !value.contains('\\')
        && !value.contains(':')
        && Path::new(value)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

#[cfg(test)]
mod tests {
    use super::LxAppConfig;

    #[test]
    fn page_entries_carry_no_renderer_metadata() {
        let manifest = serde_json::json!({
            "appId":"gpu", "version":"1.0.0", "logic":false,
            "pages":[{"name":"home", "path":"pages/home/index.js", "renderer":"gpu"}]
        });
        assert!(
            LxAppConfig::from_value(manifest).is_err(),
            "renderer belongs to the manifest, not a page entry"
        );
        let gpu = serde_json::json!({
            "appId":"gpu", "version":"1.0.0", "logic":false, "renderer":"gpu",
            "pages":[{"name":"home", "path":"pages/home/index.js"}]
        });
        assert_eq!(
            LxAppConfig::from_value(gpu).unwrap().renderer,
            crate::page::config::PageRenderer::Gpu
        );
        let mut outside = serde_json::json!({
            "appId":"gpu", "version":"1.0.0", "logic":false,
            "pages":[{"name":"home", "path":"pages/home/index.js"}]
        });
        assert!(LxAppConfig::from_value(outside.clone()).is_ok());
        outside["pages"][0]["path"] = serde_json::json!("../outside.js");
        assert!(LxAppConfig::from_value(outside.clone()).is_err());
        // Reserved for the WebViews a page owns.
        outside["pages"][0]["path"] = serde_json::json!("pages/~child~/index.js");
        assert!(LxAppConfig::from_value(outside).is_err());
    }

    #[test]
    fn initial_route_is_empty_when_pages_are_empty() {
        let config = LxAppConfig::default();
        assert_eq!(config.get_initial_route(), "");
    }

    #[test]
    fn accepts_omitted_security_config() {
        let config = LxAppConfig::from_value(serde_json::json!({
            "appId": "demo",
            "appName": "Demo",
            "version": "1.0.0",
            "pages": [{"name":"home","path":"pages/home/index"}]
        }))
        .unwrap();

        let value = serde_json::to_value(&config).unwrap();
        assert!(value.get("security").is_none());
    }

    #[test]
    fn a_leftover_security_key_is_ignored() {
        // Permissions live in the registry record. A package that still carries
        // the old key must keep loading — an unopenable installed app is worse
        // than a field that no longer does anything.
        let config = LxAppConfig::from_value(serde_json::json!({
            "appId": "demo",
            "appName": "Demo",
            "version": "1.0.0",
            "security": { "network": { "trustedDomains": ["api.example.com"] } },
            "pages": [{"name":"home","path":"pages/home/index"}]
        }))
        .unwrap();

        assert_eq!(config.get_initial_route(), "pages/home/index");
        let value = serde_json::to_value(&config).unwrap();
        assert!(value.get("security").is_none());
    }

    #[test]
    fn rejects_removed_tab_item_page_path() {
        let err = LxAppConfig::from_value(serde_json::json!({
            "appId": "demo",
            "appName": "Demo",
            "version": "1.0.0",
            "pages": [
                {"name":"home","path":"pages/home/index"},
                {"name":"profile","path":"pages/profile/index"}
            ],
            "tabBar": {
                "items": [
                    {"pagePath":"pages/home/index"},
                    {"pagePath":"pages/profile/index"}
                ]
            }
        }))
        .unwrap_err();

        assert!(
            err.to_string()
                .contains("tabBar.items[0].pagePath: removed; use page"),
            "{err}"
        );
    }

    fn tabbar_config(pages: serde_json::Value, items: serde_json::Value) -> serde_json::Value {
        serde_json::json!({
            "appId": "demo",
            "appName": "Demo",
            "version": "1.0.0",
            "pages": pages,
            "tabBar": { "items": items }
        })
    }

    #[test]
    fn tab_item_page_resolves_to_the_catalog_path() {
        let config = LxAppConfig::from_value(tabbar_config(
            serde_json::json!([
                {"name":"home","path":"pages/home/index.tsx"},
                {"name":"settings","path":"pages/settings/index"}
            ]),
            serde_json::json!([{ "page": "home" }, { "page": "settings" }]),
        ))
        .unwrap();
        let tabbar = config.tabBar.as_ref().unwrap();
        assert_eq!(tabbar.items[0].page, "home");
        assert_eq!(tabbar.items[0].page_path, "pages/home/index.tsx");
        assert_eq!(tabbar.items[1].page, "settings");
        assert_eq!(tabbar.items[1].page_path, "pages/settings/index");
    }

    #[test]
    fn tab_item_page_must_be_a_configured_name() {
        let err = LxAppConfig::from_value(tabbar_config(
            serde_json::json!([
                {"name":"home","path":"pages/home/index"},
                {"name":"profile","path":"pages/profile/index"}
            ]),
            serde_json::json!([{ "page": "pages/home/index" }, { "page": "profile" }]),
        ))
        .unwrap_err()
        .to_string();
        assert!(err.contains("not a registered page name"), "{err}");
        assert!(
            !err.contains("pages[].name, not path"),
            "path hint is CLI-only: {err}"
        );
    }

    #[test]
    fn the_update_prompt_is_on_unless_update_prompt_is_false() {
        let config = |update: Option<serde_json::Value>| {
            let mut value = serde_json::json!({
                "appId": "demo",
                "version": "1.0.0",
                "pages": [{"name":"home","path":"pages/home/index"}]
            });
            if let Some(update) = update {
                value["update"] = update;
            }
            LxAppConfig::from_value(value)
        };
        assert!(config(None).unwrap().update_prompt());
        assert!(config(Some(serde_json::json!({}))).unwrap().update_prompt());
        assert!(
            !config(Some(serde_json::json!({ "prompt": false })))
                .unwrap()
                .update_prompt()
        );
        assert!(config(Some(serde_json::json!({ "prompt": "no" }))).is_err());
        assert!(config(Some(serde_json::json!({ "promt": false }))).is_err());
    }

    #[test]
    fn max_text_scale_defaults_to_two_and_stays_between_one_and_three() {
        let config = |max: serde_json::Value| {
            let mut value = serde_json::json!({
                "appId": "demo",
                "version": "1.0.0",
                "pages": [{"name":"home","path":"pages/home/index"}]
            });
            if !max.is_null() {
                value["maxTextScale"] = max;
            }
            LxAppConfig::from_value(value)
        };
        assert_eq!(
            config(serde_json::Value::Null).unwrap().max_text_scale(),
            2.0
        );
        assert_eq!(
            config(serde_json::json!(1.3)).unwrap().max_text_scale(),
            1.3
        );
        for out in [0.9, 3.1] {
            assert!(config(serde_json::json!(out)).is_err());
        }
    }

    #[test]
    fn min_runtime_is_optional_and_must_be_semver_when_set() {
        LxAppConfig::from_value(serde_json::json!({
            "appId": "demo",
            "appName": "Demo",
            "version": "1.0.0",
            "pages": [{"name":"home","path":"pages/home/index"}]
        }))
        .unwrap();

        let config = LxAppConfig::from_value(serde_json::json!({
            "appId": "demo",
            "appName": "Demo",
            "version": "1.0.0",
            "minRuntime": "0.17.0",
            "pages": [{"name":"home","path":"pages/home/index"}]
        }))
        .unwrap();
        assert_eq!(config.minRuntime.as_deref(), Some("0.17.0"));

        let err = LxAppConfig::from_value(serde_json::json!({
            "appId": "demo",
            "appName": "Demo",
            "version": "1.0.0",
            "minRuntime": "seventeen",
            "pages": [{"name":"home","path":"pages/home/index"}]
        }))
        .unwrap_err();
        assert!(err.to_string().contains("minRuntime"), "{err}");
    }

    #[test]
    fn runtime_floor_refuses_only_an_older_host() {
        let config = |min_runtime: Option<&str>| {
            let mut value = serde_json::json!({
                "appId": "demo",
                "appName": "Demo",
                "version": "1.0.0",
                "pages": [{"name":"home","path":"pages/home/index"}]
            });
            if let Some(min_runtime) = min_runtime {
                value["minRuntime"] = min_runtime.into();
            }
            LxAppConfig::from_value(value).unwrap()
        };
        assert!(
            config(None)
                .ensure_runtime_satisfies("demo", "0.1.0")
                .is_ok()
        );
        assert!(
            config(Some("0.17.0"))
                .ensure_runtime_satisfies("demo", "0.17.2")
                .is_ok()
        );
        let error = config(Some("0.18.0"))
            .ensure_runtime_satisfies("demo", "0.17.2")
            .unwrap_err();
        assert!(crate::error::is_requires_runtime_upgrade(&error), "{error}");
    }

    #[test]
    fn rejects_plugin_name_id_or_version_violations() {
        for plugins in [
            serde_json::json!({ "../evil": { "lxPluginId": "com.example.pay", "version": "1.0.0" } }),
            serde_json::json!({ "pay": { "lxPluginId": "../evil", "version": "1.0.0" } }),
            serde_json::json!({ "pay": { "lxPluginId": "", "version": "1.0.0" } }),
            serde_json::json!({ "pay": { "lxPluginId": "com.example.pay", "version": "~1.0.0" } }),
            serde_json::json!({ "pay": { "lxPluginId": "com.example.pay", "version": "C:\\Users\\victim" } }),
            serde_json::json!({ "pay": { "lxPluginId": "com.example.pay", "version": "^1.0.0", "main": "a.js" } }),
            serde_json::json!({ "pay": { "lxPluginId": "com.example.pay", "version": "^1.0.0", "pages": {} } }),
        ] {
            assert!(
                LxAppConfig::from_value(serde_json::json!({
                    "appId": "demo",
                    "appName": "Demo",
                    "version": "1.0.0",
                    "pages": [{"name":"home","path":"pages/home/index"}],
                    "plugins": plugins
                }))
                .is_err(),
                "expected {plugins} to be rejected"
            );
        }

        let valid = LxAppConfig::from_value(serde_json::json!({
            "appId": "demo",
            "appName": "Demo",
            "version": "1.0.0",
            "pages": [{"name":"home","path":"pages/home/index"}],
            "plugins": {
                "pay": { "lxPluginId": "com.example.pay", "version": "^1.2.0" },
                "auth": { "lxPluginId": "com.example.auth", "version": "2.0.1" }
            }
        }))
        .unwrap();
        assert_eq!(valid.plugins["pay"].lx_plugin_id, "com.example.pay");
        assert_eq!(valid.plugins["pay"].version, "^1.2.0");

        let reserved_page = LxAppConfig::from_value(serde_json::json!({
            "appId": "demo",
            "version": "1.0.0",
            "pages": [{"name":"home","path":"lxplugin/com.example.pay/index"}]
        }));
        assert!(reserved_page.is_err());
    }
}

#[cfg(all(test, feature = "schema"))]
mod schema {
    /// The committed schema matches the types; `scripts/schemas.sh` rewrites it.
    #[test]
    fn lxapp_json_schema_is_current() {
        let mut schema = schemars::schema_for!(super::LxAppConfig);
        schema.insert("title".into(), "lxapp.json".into());
        // The runtime defaults both so its own errors name them; an author must write them.
        schema.insert("required".into(), serde_json::json!(["appId", "version"]));
        // Fields only the build reads, which the runtime's type never sees.
        let properties = schema
            .get_mut("properties")
            .and_then(serde_json::Value::as_object_mut)
            .unwrap();
        properties.insert(
            "entry".into(),
            serde_json::json!({
                "description": "The page the lxapp opens first, by name; else the first tab, else `home`.",
                "type": "string"
            }),
        );
        properties.insert(
            "framework".into(),
            serde_json::json!({
                "description": "How the WebView pages are written. Omitted, the build tells from the pages.",
                "enum": ["react", "html"]
            }),
        );
        let text = serde_json::to_string_pretty(&schema).unwrap() + "\n";
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../packages/lingxia-logic/schemas/lxapp.schema.json");
        if std::env::var_os("LINGXIA_WRITE_SCHEMAS").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            return;
        }
        let committed = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            committed == text,
            "{} is out of date: run scripts/schemas.sh",
            path.display()
        );
    }
}
