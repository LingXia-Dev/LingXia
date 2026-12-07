use crate::lxapp::LxApp;
use crate::lxapp::navbar::{NavigationBarConfig, NavigationBarState, NavigationStyle};
use crate::lxapp::page_chrome::ResolvedAppearance;
use crate::warn;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// Rendering backend of every page of an lxapp: the build derives it from the pages' View
/// exports into the built `lxapp.json`. Presentation metadata, never caller authority.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PageRenderer {
    #[default]
    Webview,
    Gpu,
}

/// PageInstance orientation configuration
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[derive(Default)]
pub enum PageOrientation {
    /// Portrait orientation (vertical)
    Portrait,
    /// Landscape orientation (horizontal)
    Landscape,
    /// No orientation of its own: the host app's applies.
    #[default]
    Auto,
}

/// App-level orientation configuration with optional 180-degree rotation.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OrientationConfig {
    #[serde(default)]
    pub mode: PageOrientation,
    #[serde(default)]
    pub rotation: u16,
}

impl Default for OrientationConfig {
    fn default() -> Self {
        Self {
            mode: PageOrientation::Auto,
            rotation: 0,
        }
    }
}

impl OrientationConfig {
    pub fn normalize(mode: PageOrientation, rotation: u16) -> Self {
        let rotation = match rotation {
            0 | 180 => rotation,
            _ => 0,
        };
        let rotation = if matches!(mode, PageOrientation::Auto) {
            0
        } else {
            rotation
        };
        Self { mode, rotation }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        match label.trim().to_lowercase().as_str() {
            "auto" => Some(Self::normalize(PageOrientation::Auto, 0)),
            "portrait" => Some(Self::normalize(PageOrientation::Portrait, 0)),
            "landscape" => Some(Self::normalize(PageOrientation::Landscape, 0)),
            "reverse-portrait" => Some(Self::normalize(PageOrientation::Portrait, 180)),
            "reverse-landscape" => Some(Self::normalize(PageOrientation::Landscape, 180)),
            _ => None,
        }
    }

    pub fn to_label(self) -> &'static str {
        match (self.mode, self.rotation) {
            (PageOrientation::Auto, _) => "auto",
            (PageOrientation::Portrait, 180) => "reverse-portrait",
            (PageOrientation::Portrait, _) => "portrait",
            (PageOrientation::Landscape, 180) => "reverse-landscape",
            (PageOrientation::Landscape, _) => "landscape",
        }
    }
}

/// PageInstance-level orientation overrides. Missing fields inherit from app defaults.
#[derive(Debug, Clone, Copy, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OrientationOverride {
    #[serde(default)]
    pub mode: Option<PageOrientation>,
    #[serde(default)]
    pub rotation: Option<u16>,
}

impl OrientationOverride {
    pub fn apply(self, base: OrientationConfig) -> OrientationConfig {
        let mode = self.mode.unwrap_or(base.mode);
        let rotation = self.rotation.unwrap_or(base.rotation);
        OrientationConfig::normalize(mode, rotation)
    }
}

/// An explicit call beats declared configuration: a full-screen video lock,
/// then the current page's `page.orientation.lock`, then its
/// `pageOrientation`, then the app's.
pub(crate) fn resolve_orientation(
    video: Option<PageOrientation>,
    lock: Option<OrientationConfig>,
    page: OrientationOverride,
    app: OrientationConfig,
) -> OrientationConfig {
    if let Some(mode) = video {
        return OrientationConfig::normalize(mode, 0);
    }
    lock.unwrap_or_else(|| page.apply(app))
}

// Shared deserialization helper for orientation types
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OrientationObject {
    #[serde(default)]
    mode: Option<PageOrientation>,
    #[serde(default)]
    rotation: Option<u16>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum OrientationInput {
    Label(String),
    Object(OrientationObject),
}

fn deserialize_orientation<'de, D>(
    deserializer: D,
) -> Result<(Option<PageOrientation>, Option<u16>), D::Error>
where
    D: Deserializer<'de>,
{
    let input = OrientationInput::deserialize(deserializer)?;
    match input {
        OrientationInput::Label(label) => {
            let config = OrientationConfig::from_label(&label).ok_or_else(|| {
                serde::de::Error::custom(format!("invalid orientation: {}", label))
            })?;
            Ok((Some(config.mode), Some(config.rotation)))
        }
        OrientationInput::Object(obj) => Ok((obj.mode, obj.rotation)),
    }
}

impl<'de> Deserialize<'de> for OrientationConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let (mode, rotation) = deserialize_orientation(deserializer)?;
        Ok(Self::normalize(
            mode.unwrap_or_default(),
            rotation.unwrap_or_default(),
        ))
    }
}

impl<'de> Deserialize<'de> for OrientationOverride {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let (mode, rotation) = deserialize_orientation(deserializer)?;
        Ok(Self { mode, rotation })
    }
}

/// PageInstance configuration loaded from page.json (immutable)
/// This is the single source of truth for page configuration.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PageConfig {
    #[serde(default)]
    pub navigation_style: NavigationStyle,

    #[serde(default)]
    pub navigation_bar: NavigationBarConfig,

    /// Enable pull-to-refresh
    #[serde(default)]
    pub enable_pull_down_refresh: bool,

    /// PageInstance orientation override
    #[serde(default)]
    pub page_orientation: Option<PageOrientation>,

    /// Lowers the lxapp's `maxTextScale` for this page; a higher value has no effect.
    #[serde(default)]
    pub max_text_scale: Option<f64>,

    /// Pins the page light or dark whatever the host's appearance; absent follows it.
    #[serde(default)]
    pub appearance: Option<ResolvedAppearance>,

    /// Dev sessions only: Logic never sends this page its first state, so the View shows the
    /// slow-load recovery panel. Ignored outside `lingxia dev`.
    #[serde(default)]
    pub dev_hold_first_state: bool,
}

impl PageConfig {
    fn validate_removed_fields(path: &str, value: &Value) -> Result<(), serde_json::Error> {
        let Some(object) = value.as_object() else {
            return Ok(());
        };
        if object.contains_key("navigationBarTitleText") {
            return Err(serde_json::Error::custom(format!(
                "{path}.navigationBarTitleText: removed; use navigationBar.title"
            )));
        }
        let bar_style = object
            .get("navigationBar")
            .and_then(Value::as_object)
            .is_some_and(|bar| bar.contains_key("style"));
        for (field, present) in [
            (
                "navigationBarBackgroundColor",
                object.contains_key("navigationBarBackgroundColor"),
            ),
            (
                "navigationBarTextStyle",
                object.contains_key("navigationBarTextStyle"),
            ),
            ("backgroundColor", object.contains_key("backgroundColor")),
            ("navigationBar.style", bar_style),
        ] {
            if present {
                return Err(serde_json::Error::custom(format!(
                    "{path}.{field}: colours come from the theme (the lxapp's theme.json, else the host's)"
                )));
            }
        }
        if object.contains_key("renderer") {
            return Err(serde_json::Error::custom(format!(
                "{path}.renderer: removed; the renderer follows from the pages' View exports"
            )));
        }
        Ok(())
    }

    fn parse_page_orientation_value(value: &Value) -> Option<PageOrientation> {
        let raw = value.as_str()?;
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(PageOrientation::Auto),
            "portrait" => Some(PageOrientation::Portrait),
            "landscape" => Some(PageOrientation::Landscape),
            _ => None,
        }
    }

    fn sanitize_page_orientation(path: &str, json_value: &mut Value) {
        let Some(obj) = json_value.as_object_mut() else {
            return;
        };

        let Some(raw_orientation) = obj.get("pageOrientation").cloned() else {
            return;
        };

        if Self::parse_page_orientation_value(&raw_orientation).is_none() {
            warn!(
                "Ignoring invalid pageOrientation for {}: {:?}",
                path, raw_orientation
            );
            obj.remove("pageOrientation");
        }
    }

    pub(crate) fn from_value(path: &str, mut value: Value) -> Result<Self, serde_json::Error> {
        Self::validate_removed_fields(path, &value)?;
        Self::sanitize_page_orientation(path, &mut value);
        if let Some(appearance) = value.get("appearance")
            && !matches!(appearance.as_str(), Some("light" | "dark"))
        {
            return Err(serde_json::Error::custom(format!(
                "{path}.appearance: must be \"light\" or \"dark\", not {appearance}"
            )));
        }
        let config = serde_json::from_value::<PageConfig>(value)?;
        if config
            .max_text_scale
            .is_some_and(|max| !crate::lxapp::config::TEXT_SCALE_LIMITS.contains(&max))
        {
            return Err(serde_json::Error::custom(format!(
                "{path}.maxTextScale: must be between 1.0 and 3.0"
            )));
        }
        Ok(config)
    }

    /// Create PageConfig from JSON config file path.
    /// Missing files use defaults; malformed files are hard page-load errors.
    pub fn from_json(lxapp: &LxApp, path: &str) -> Result<Self, lingxia_error::Error> {
        if path.trim().is_empty() {
            return Ok(Self::default());
        }

        let json_path = path_to_json_path(path);
        let config = match lxapp.read_json(&json_path) {
            Ok(value) => Self::from_value(&json_path, value).map_err(|error| {
                let detail = error.to_string();
                let detail = if detail.starts_with(&json_path) {
                    detail
                } else {
                    format!("{json_path}: {detail}")
                };
                lingxia_error::Error::invalid_data(detail)
            }),
            Err(error) if error.is(lingxia_error::code::NOT_FOUND) => Ok(Self::default()),
            Err(error) => Err(error),
        }?;
        let mut config = config;
        if let Some((plugin_id, _)) = crate::plugin::parse_plugin_page_path(path) {
            lxapp.bind_plugin_text(&plugin_id, &mut config.navigation_bar.title);
        } else {
            lxapp.bind_text(&mut config.navigation_bar.title);
        }
        Ok(config)
    }

    /// Create NavigationBarState from this config
    /// This converts immutable config to mutable runtime state.
    pub fn create_navbar_state(&self) -> NavigationBarState {
        NavigationBarState::from_config(self.navigation_style, &self.navigation_bar)
    }

    /// Check if pull-to-refresh is enabled
    pub fn is_pull_down_refresh_enabled(&self) -> bool {
        self.enable_pull_down_refresh
    }

    /// Get page-level orientation overrides
    pub fn get_orientation_override(&self) -> OrientationOverride {
        match self.page_orientation {
            Some(mode) => OrientationOverride {
                mode: Some(mode),
                rotation: Some(0),
            },
            None => OrientationOverride::default(),
        }
    }
}

/// Convert a page path to its corresponding JSON config path
fn path_to_json_path(path: &str) -> String {
    if path.is_empty() || path == "/" {
        return "pages/index/index.json".to_string();
    }

    let mut trimmed = path.trim_start_matches('/').to_string();
    if trimmed.is_empty() {
        return "pages/index/index.json".to_string();
    }

    // Remove any extension on the last path segment
    if let Some(dot_pos) = trimmed.rfind('.') {
        let last_slash = trimmed.rfind('/');
        if last_slash.is_none_or(|slash| dot_pos > slash) {
            trimmed.truncate(dot_pos);
        }
    }

    format!("{}.json", trimmed)
}

#[cfg(test)]
mod tests {
    mod orientation_order {
        use super::super::{
            OrientationConfig, OrientationOverride, PageOrientation, resolve_orientation,
        };

        fn page(mode: PageOrientation) -> OrientationOverride {
            OrientationOverride {
                mode: Some(mode),
                rotation: Some(0),
            }
        }
        fn lock(label: &str) -> Option<OrientationConfig> {
            OrientationConfig::from_label(label)
        }

        #[test]
        fn a_full_screen_video_beats_the_runtime_lock() {
            let resolved = resolve_orientation(
                Some(PageOrientation::Landscape),
                lock("portrait"),
                page(PageOrientation::Portrait),
                OrientationConfig::default(),
            );
            assert_eq!(resolved.mode, PageOrientation::Landscape);
        }

        #[test]
        fn the_runtime_lock_beats_a_page_that_says_auto() {
            let resolved = resolve_orientation(
                None,
                lock("landscape"),
                page(PageOrientation::Auto),
                OrientationConfig::default(),
            );
            assert_eq!(resolved.mode, PageOrientation::Landscape);
        }

        #[test]
        fn with_no_lock_the_page_beats_the_app() {
            let resolved = resolve_orientation(
                None,
                None,
                page(PageOrientation::Portrait),
                OrientationConfig::default(),
            );
            assert_eq!(resolved.mode, PageOrientation::Portrait);
        }

        #[test]
        fn a_page_without_pageorientation_takes_the_app() {
            let app = lock("landscape").unwrap();
            let resolved = resolve_orientation(None, None, OrientationOverride::default(), app);
            assert_eq!(resolved, app);
        }
    }

    use super::*;

    #[test]
    fn page_configs_sit_beside_any_module_and_carry_no_renderer() {
        assert_eq!(
            path_to_json_path("/pages/home/index.js"),
            "pages/home/index.json"
        );
        assert_eq!(
            path_to_json_path("pages/v1.2/index.html"),
            "pages/v1.2/index.json"
        );
        let error = PageConfig::from_value("page.json", serde_json::json!({"renderer":"gpu"}))
            .unwrap_err()
            .to_string();
        assert!(error.contains("View exports"), "{error}");
    }

    #[test]
    fn a_page_may_ask_a_dev_session_to_hold_its_first_state() {
        let held = PageConfig::from_value(
            "pages/fault/index.json",
            serde_json::json!({"devHoldFirstState": true}),
        )
        .unwrap();
        assert!(held.dev_hold_first_state);
        assert!(!PageConfig::default().dev_hold_first_state);
    }

    #[test]
    fn rejects_removed_page_fields_with_actionable_diagnostics() {
        let value = serde_json::json!({
            "navigationStyle": "custom",
            "navigationBarTitleText": "Legacy"
        });
        let error = PageConfig::from_value("pages/home/index.json", value).unwrap_err();
        assert!(error.to_string().contains(
            "pages/home/index.json.navigationBarTitleText: removed; use navigationBar.title"
        ));

        let error = PageConfig::from_value(
            "pages/home/index.json",
            serde_json::json!({"backgroundColor": "#FFFFFF"}),
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("pages/home/index.json.backgroundColor: colours come from the theme")
        );

        let error = PageConfig::from_value(
            "pages/home/index.json",
            serde_json::json!({"navigationBar": {"style": {"backgroundColor": "#FFFFFF"}}}),
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("pages/home/index.json.navigationBar.style: colours come from the theme")
        );
    }

    #[test]
    fn a_page_pins_light_or_dark_and_any_other_value_names_the_field() {
        let parse = |value| PageConfig::from_value("pages/game/index.json", value);
        assert_eq!(
            parse(serde_json::json!({"appearance": "dark"}))
                .unwrap()
                .appearance,
            Some(ResolvedAppearance::Dark)
        );
        assert_eq!(
            parse(serde_json::json!({"appearance": "light"}))
                .unwrap()
                .appearance,
            Some(ResolvedAppearance::Light)
        );
        assert_eq!(parse(serde_json::json!({})).unwrap().appearance, None);
        for bad in [
            serde_json::json!("auto"),
            serde_json::json!("Dark"),
            serde_json::json!(null),
            serde_json::json!(true),
        ] {
            let error = parse(serde_json::json!({"appearance": bad}))
                .unwrap_err()
                .to_string();
            assert!(
                error
                    .starts_with("pages/game/index.json.appearance: must be \"light\" or \"dark\""),
                "{error}"
            );
        }
    }

    #[test]
    fn keeps_custom_navigation_when_valid() {
        let config = PageConfig::from_value(
            "pages/home/index.json",
            serde_json::json!({
                "navigationStyle": "custom",
                "navigationBar": {"title": "Home"}
            }),
        )
        .unwrap();
        assert_eq!(config.navigation_style, NavigationStyle::Custom);
        assert_eq!(
            config.navigation_bar.title,
            crate::lxapp::localized_text::LocalizedText::from("Home")
        );
    }
}
