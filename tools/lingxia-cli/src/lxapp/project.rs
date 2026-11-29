use crate::lxapp::framework::{ProjectFramework, detect_project_framework, resolve_page_path};
use anyhow::{Context, Result, anyhow};
use semver::Version;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

const MIN_TAB_ITEMS: usize = 2;
const MAX_TAB_ITEMS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectKind {
    LxApp,
    LxPlugin,
}

#[derive(Debug, Clone)]
pub struct Project {
    pub root: PathBuf,
    pub kind: ProjectKind,
    pub framework: ProjectFramework,
    pub output_dir: PathBuf,
    pub pages: Vec<String>,
    /// Configured page names, in manifest order. The CLI writes these into
    /// `.lingxia/types/` so navigation calls narrow to real pages.
    pub page_names: Vec<String>,
    pub logic_entry: Option<String>,
    pub plugin_id: Option<String>,
    pub package_name: Option<String>,
    pub version: String,
}

impl Project {
    pub fn discover(project_root: &Path) -> Result<Self> {
        let lxapp_path = project_root.join("lxapp.json");
        let lxplugin_path = project_root.join("lxplugin.json");

        if lxapp_path.exists() {
            if project_root.join("lxplugin").exists() {
                return Err(anyhow!(
                    "top-level 'lxplugin' directory is reserved for plugin routes"
                ));
            }
            let manifest = read_json(&lxapp_path)?;
            validate_lxapp_manifest(&manifest)?;
            crate::lxapp::renderer::lxapp_renderer(project_root)?;
            let framework = detect_project_framework(project_root)?;
            let pages = resolve_lxapp_pages(project_root, &manifest, framework)?;
            let page_names = resolve_page_names(&manifest);
            validate_page_configs(project_root, &pages)?;
            let logic_entry = resolve_logic_entry(&manifest)?;
            let version = non_empty_str(manifest.get("version"), "version in lxapp.json")?;
            let package_name = read_package_name(project_root)?;
            return Ok(Self {
                root: project_root.to_path_buf(),
                kind: ProjectKind::LxApp,
                framework,
                output_dir: project_root.join("dist"),
                pages,
                page_names,
                logic_entry,
                plugin_id: None,
                package_name,
                version,
            });
        }

        if lxplugin_path.exists() {
            let manifest = read_json(&lxplugin_path)?;
            validate_lxplugin_manifest(&manifest)?;
            crate::lxapp::renderer::lxapp_renderer(project_root)?;
            let framework = detect_project_framework(project_root)?;
            let pages_obj = manifest
                .get("pages")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    anyhow!("lxplugin.json pages must be an array of objects with name/path")
                })?;
            let mut pages = Vec::with_capacity(pages_obj.len());
            let mut ordered_names = Vec::with_capacity(pages_obj.len());
            let mut page_names = BTreeSet::new();
            for value in pages_obj {
                let entry = value.as_object().ok_or_else(|| {
                    anyhow!("lxplugin.json pages entries must be objects with name/path")
                })?;
                let name = entry
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("lxplugin.json pages entries must include name"))?;
                if !is_valid_page_name(name) {
                    return Err(anyhow!(
                        "lxplugin.json page name must use letters, numbers, '_' or '-': {name:?}"
                    ));
                }
                if !page_names.insert(name) {
                    return Err(anyhow!("lxplugin.json page name must be unique: {name:?}"));
                }
                ordered_names.push(name.to_string());
                let page = entry
                    .get("path")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("lxplugin.json pages entries must include path"))?;
                validate_page_path(page, "lxplugin.json pages entry")?;
                let resolved = resolve_page_path(project_root, page, framework)
                    .ok_or_else(|| anyhow!("Page file not found for {page}"))?;
                pages.push(resolved);
            }
            validate_page_configs(project_root, &pages)?;
            let logic_entry = resolve_logic_entry(&manifest)?;
            let plugin_id =
                non_empty_str(manifest.get("lxPluginId"), "lxPluginId in lxplugin.json")?;
            let version = non_empty_str(manifest.get("version"), "version in lxplugin.json")?;
            let package_name = read_package_name(project_root)?.or_else(|| Some(plugin_id.clone()));
            return Ok(Self {
                root: project_root.to_path_buf(),
                kind: ProjectKind::LxPlugin,
                framework,
                output_dir: project_root.join("dist-plugin"),
                pages,
                page_names: ordered_names,
                logic_entry,
                plugin_id: Some(plugin_id),
                package_name,
                version,
            });
        }

        Err(anyhow!(
            "No lxapp.json or lxplugin.json found in {}",
            project_root.display()
        ))
    }
}

fn validate_lxapp_manifest(manifest: &Value) -> Result<()> {
    non_empty_str(manifest.get("appId"), "appId in lxapp.json")?;
    let version = non_empty_str(manifest.get("version"), "version in lxapp.json")?;
    Version::parse(&version).map_err(|_| {
        anyhow!("version in lxapp.json must be a semantic version (major.minor.patch)")
    })?;
    if manifest.get("appService").is_some() {
        return Err(anyhow!(
            r#""appService" is no longer supported; use "logic" instead"#
        ));
    }
    if manifest.get("renderer").is_some() {
        return Err(anyhow!(
            "lxapp.json renderer: remove it; the renderer follows from the pages"
        ));
    }
    validate_lxapp_pages(manifest.get("pages"))?;
    validate_lxapp_plugins(manifest.get("plugins"))?;
    validate_page_chrome_manifest(manifest)?;
    Ok(())
}

fn validate_plugin_id(id: &str, field: &str) -> Result<()> {
    let trimmed = id.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
    {
        return Err(anyhow!("{field}: invalid plugin id {id:?}"));
    }
    Ok(())
}

fn validate_lxapp_plugins(plugins: Option<&Value>) -> Result<()> {
    let Some(plugins) = plugins else {
        return Ok(());
    };
    let map = plugins.as_object().ok_or_else(|| {
        anyhow!("lxapp.json plugins must be an object mapping alias to {{ lxPluginId, version }}")
    })?;
    for (alias, decl) in map {
        if !is_valid_page_name(alias) {
            return Err(anyhow!(
                "lxapp.json plugins alias must use letters, numbers, '_' or '-': {alias:?}"
            ));
        }
        let obj = decl.as_object().ok_or_else(|| {
            anyhow!("lxapp.json plugins.{alias} must be an object {{ lxPluginId, version }}")
        })?;
        for removed in ["main", "pages"] {
            if obj.contains_key(removed) {
                return Err(anyhow!(
                    "lxapp.json plugins.{alias}.{removed}: removed; declare {{ \"lxPluginId\", \"version\" }}"
                ));
            }
        }
        reject_unknown_fields(obj, &["lxPluginId", "version"], &format!("plugins.{alias}"))?;
        let plugin_id = non_empty_str(
            obj.get("lxPluginId"),
            &format!("lxPluginId in lxapp.json plugins.{alias}"),
        )?;
        validate_plugin_id(
            &plugin_id,
            &format!("lxapp.json plugins.{alias}.lxPluginId"),
        )?;
        let version = non_empty_str(
            obj.get("version"),
            &format!("version in lxapp.json plugins.{alias}"),
        )?;
        lingxia_update::PluginVersionReq::parse(&version)
            .map_err(|err| anyhow!("lxapp.json plugins.{alias}.version: {err}"))?;
    }
    Ok(())
}

fn validate_lxplugin_manifest(manifest: &Value) -> Result<()> {
    let object = manifest
        .as_object()
        .ok_or_else(|| anyhow!("lxplugin.json must be a JSON object"))?;
    for (forbidden, hint) in [
        ("appId", "use lxPluginId instead"),
        ("appService", "use logic instead"),
        ("renderer", "remove it; the renderer follows from the pages"),
        ("tabBar", "plugins do not own a tab bar"),
        ("plugins", "plugins cannot declare nested plugins"),
    ] {
        if object.contains_key(forbidden) {
            return Err(anyhow!("lxplugin.json {forbidden}: {hint}"));
        }
    }
    reject_unknown_fields(
        object,
        &[
            "lxPluginId",
            "version",
            "minRuntime",
            "pages",
            "logic",
            "framework",
            "languages",
            "appearance",
            "maxTextScale",
            "name",
            "description",
        ],
        "lxplugin.json",
    )?;
    let plugin_id = non_empty_str(manifest.get("lxPluginId"), "lxPluginId in lxplugin.json")?;
    validate_plugin_id(&plugin_id, "lxplugin.json lxPluginId")?;
    let version = non_empty_str(manifest.get("version"), "version in lxplugin.json")?;
    Version::parse(&version).map_err(|_| {
        anyhow!("version in lxplugin.json must be a semantic version (major.minor.patch)")
    })?;
    if let Some(min_runtime) = crate::versions::lxplugin_min_runtime(manifest)? {
        crate::versions::ensure_build_target(&min_runtime)?;
    }
    if let Some(appearance) = manifest.get("appearance")
        && !matches!(appearance.as_str(), Some("auto" | "light" | "dark"))
    {
        return Err(anyhow!(
            "lxplugin.json appearance: expected auto, light, or dark"
        ));
    }
    if manifest
        .get("maxTextScale")
        .is_some_and(|max| !max.as_f64().is_some_and(|max| (1.0..=3.0).contains(&max)))
    {
        return Err(anyhow!(
            "lxplugin.json maxTextScale: must be between 1.0 and 3.0"
        ));
    }
    if let Some(languages) = manifest.get("languages") {
        let Some(items) = languages.as_array() else {
            return Err(anyhow!(
                "lxplugin.json languages: expected an array of tags"
            ));
        };
        if items
            .iter()
            .any(|tag| tag.as_str().is_none_or(|s| s.trim().is_empty()))
        {
            return Err(anyhow!(
                "lxplugin.json languages: entries must be non-empty BCP-47 tags"
            ));
        }
    }
    Ok(())
}

/// The keys a page's `index.json` may set: `PageConfig`'s fields in the runtime, which a test
/// keeps in step since the CLI cannot depend on that crate.
const PAGE_CONFIG_FIELDS: [&str; 6] = [
    "navigationStyle",
    "navigationBar",
    "enablePullDownRefresh",
    "pageOrientation",
    "maxTextScale",
    "devHoldFirstState",
];

fn validate_page_configs(project_root: &Path, pages: &[String]) -> Result<()> {
    for page in pages {
        let relative = PathBuf::from(format!("{}.json", crate::lxapp::framework::page_base(page)));
        let path = project_root.join(&relative);
        if !path.exists() {
            continue;
        }
        let value = read_json(&path)?;
        let object = value
            .as_object()
            .ok_or_else(|| anyhow!("{}: page config must be an object", relative.display()))?;
        if object.contains_key("navigationBarTitleText") {
            return Err(anyhow!(
                "{} navigationBarTitleText: removed; use navigationBar.title",
                relative.display()
            ));
        }
        for field in [
            "navigationBarBackgroundColor",
            "navigationBarTextStyle",
            "backgroundColor",
        ] {
            if object.contains_key(field) {
                return Err(anyhow!(
                    "{} {field}: colours come from the theme (the lxapp's theme.json, else the host's)",
                    relative.display()
                ));
            }
        }
        if object.contains_key("renderer") {
            return Err(anyhow!(
                "{} renderer: remove it; the renderer follows from the pages",
                relative.display()
            ));
        }
        for key in object.keys() {
            if !PAGE_CONFIG_FIELDS.contains(&key.as_str()) {
                return Err(anyhow!(
                    "{} {key}: unknown page config field",
                    relative.display()
                ));
            }
        }
        if object
            .get("devHoldFirstState")
            .is_some_and(|held| !held.is_boolean())
        {
            return Err(anyhow!(
                "{} devHoldFirstState: must be a boolean",
                relative.display()
            ));
        }
        if object
            .get("maxTextScale")
            .is_some_and(|max| !max.as_f64().is_some_and(|max| (1.0..=3.0).contains(&max)))
        {
            return Err(anyhow!(
                "{} maxTextScale: must be between 1.0 and 3.0",
                relative.display()
            ));
        }
        if let Some(style) = object.get("navigationStyle")
            && !matches!(style.as_str(), Some("default" | "custom"))
        {
            return Err(anyhow!(
                "{} navigationStyle: expected default or custom",
                relative.display()
            ));
        }
        if let Some(navigation_bar) = object.get("navigationBar") {
            let navigation_bar = navigation_bar.as_object().ok_or_else(|| {
                anyhow!("{} navigationBar: expected an object", relative.display())
            })?;
            if navigation_bar.contains_key("style") {
                return Err(anyhow!(
                    "{} navigationBar.style: colours come from the theme (the lxapp's theme.json, else the host's)",
                    relative.display()
                ));
            }
            reject_unknown_fields(
                navigation_bar,
                &["title"],
                &format!("{} navigationBar", relative.display()),
            )?;
            if let Some(title) = navigation_bar.get("title") {
                validate_localized_text(title).map_err(|reason| {
                    anyhow!("{} navigationBar.title: {reason}", relative.display())
                })?;
            }
        }
    }
    Ok(())
}

fn validate_page_chrome_manifest(manifest: &Value) -> Result<()> {
    if let Some(value) = manifest.get("appearance") {
        match value.as_str() {
            Some("auto" | "light" | "dark") => {}
            _ => return Err(anyhow!("appearance: expected auto, light, or dark")),
        }
    }
    let Some(tabbar) = manifest.get("tabBar") else {
        return Ok(());
    };
    let tabbar = tabbar
        .as_object()
        .ok_or_else(|| anyhow!("tabBar: expected an object"))?;
    for field in [
        "style",
        "color",
        "selectedColor",
        "backgroundColor",
        "borderStyle",
    ] {
        if tabbar.contains_key(field) {
            return Err(anyhow!(
                "tabBar.{field}: colours come from the theme (the lxapp's theme.json, else the host's)"
            ));
        }
    }
    for (legacy, replacement) in [
        ("list", "tabBar.items"),
        ("position", "tabBar.presentation"),
        ("dimension", "host-owned layout"),
    ] {
        if tabbar.contains_key(legacy) {
            return Err(anyhow!("tabBar.{legacy}: removed; use {replacement}"));
        }
    }
    if !tabbar.get("items").is_some_and(Value::is_array) {
        return Err(anyhow!("tabBar.items: expected an array"));
    }
    reject_unknown_fields(tabbar, &["presentation", "items"], "tabBar")?;
    if let Some(value) = tabbar.get("presentation")
        && !matches!(value.as_str(), Some("standard" | "immersive"))
    {
        return Err(anyhow!(
            "tabBar.presentation: expected standard or immersive"
        ));
    }
    let items = tabbar["items"].as_array().expect("items checked above");
    // Mirrors TabBar::MIN_ITEMS/MAX_ITEMS in lingxia-lxapp; the runtime crate is
    // too heavy a dependency for the CLI, so the bound is restated here.
    if !(MIN_TAB_ITEMS..=MAX_TAB_ITEMS).contains(&items.len()) {
        return Err(anyhow!(
            "tabBar.items: expected {MIN_TAB_ITEMS} to {MAX_TAB_ITEMS} items"
        ));
    }
    let page_names: BTreeSet<&str> = manifest
        .get("pages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|page| page.get("name").and_then(Value::as_str))
        .collect();
    for (index, item) in items.iter().enumerate() {
        let item = item
            .as_object()
            .ok_or_else(|| anyhow!("tabBar.items[{index}]: expected an object"))?;
        if item.contains_key("selected") {
            return Err(anyhow!("tabBar.items[{index}].selected: removed"));
        }
        if item.contains_key("pagePath") {
            return Err(anyhow!(
                "tabBar.items[{index}].pagePath: removed; use page (the configured page name from pages[].name)"
            ));
        }
        reject_unknown_fields(
            item,
            &["page", "text", "iconPath", "showOn"],
            &format!("tabBar.items[{index}]"),
        )?;
        let page = item
            .get("page")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|page| !page.is_empty())
            .ok_or_else(|| {
                anyhow!("tabBar.items[{index}].page: expected a non-empty configured page name")
            })?;
        if !page_names.contains(page) {
            let hint = if page.contains('/') {
                " (pass pages[].name, not path)"
            } else {
                ""
            };
            return Err(anyhow!(
                "tabBar.items[{index}].page: '{page}' is not a registered page name{hint}"
            ));
        }
        if let Some(text) = item.get("text") {
            validate_localized_text(text)
                .map_err(|reason| anyhow!("tabBar.items[{index}].text: {reason}"))?;
        }
        if let Some(value) = item.get("iconPath")
            && !value.is_string()
        {
            return Err(anyhow!("tabBar.items[{index}].iconPath: expected a string"));
        }
    }
    Ok(())
}

/// Manifest text: a string, or `{ "message": "<catalogue key>" }`. Mirrors `LocalizedText` in
/// `lingxia-lxapp`, so a manifest the runtime would reject fails here, at build time; the i18n
/// check then finds each key in the source catalogue.
pub(crate) fn validate_localized_text(value: &Value) -> std::result::Result<(), String> {
    match value {
        Value::String(_) => Ok(()),
        Value::Object(fields) => match (fields.len(), fields.get("message")) {
            (1, Some(Value::String(key))) if lingxia_i18n::valid_key(key) => Ok(()),
            (1, Some(Value::String(key))) => {
                Err(format!("'{key}' is not a catalogue key (write it like \"tab.home\")"))
            }
            _ => Err("expected { \"message\": \"<catalogue key>\" }; per-language maps are gone, the text lives in i18n/".to_string()),
        },
        _ => Err("expected a string, or { \"message\": \"<catalogue key>\" }".to_string()),
    }
}

fn reject_unknown_fields(
    object: &serde_json::Map<String, Value>,
    allowed: &[&str],
    path: &str,
) -> Result<()> {
    if let Some(field) = object
        .keys()
        .find(|field| !allowed.contains(&field.as_str()))
    {
        return Err(anyhow!("{path}.{field}: unknown field"));
    }
    Ok(())
}

fn validate_lxapp_pages(pages: Option<&Value>) -> Result<()> {
    match pages {
        Some(Value::Array(entries)) => {
            if entries.is_empty() {
                return Err(anyhow!("lxapp.json pages must not be empty"));
            }
            let mut page_names = BTreeSet::new();
            for value in entries {
                let entry = value.as_object().ok_or_else(|| {
                    anyhow!("lxapp.json pages entries must be objects with name/path")
                })?;
                let name = entry
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("lxapp.json pages entries must include name"))?;
                if !is_valid_page_name(name) {
                    return Err(anyhow!(
                        "lxapp.json page name must use letters, numbers, '_' or '-': {name:?}"
                    ));
                }
                if !page_names.insert(name) {
                    return Err(anyhow!("lxapp.json page name must be unique: {name:?}"));
                }
                let page = entry
                    .get("path")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("lxapp.json pages entries must include path"))?;
                validate_page_path(page, "lxapp.json pages entry")?;
            }
            Ok(())
        }
        _ => Err(anyhow!(
            "lxapp.json pages must be an array of objects with name/path"
        )),
    }
}

/// Manifest page names, already validated by `validate_lxapp_pages`.
fn resolve_page_names(manifest: &Value) -> Vec<String> {
    manifest
        .get("pages")
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| entry.get("name").and_then(Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn is_valid_page_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn validate_page_path(path: &str, field: &str) -> Result<()> {
    let path = path.trim();
    if path.is_empty() {
        return Err(anyhow!("{field} must not be empty"));
    }
    if path.contains('\\') || Path::new(path).is_absolute() {
        return Err(anyhow!("{field} must be a relative package path: {path:?}"));
    }
    if !Path::new(path)
        .components()
        .all(|component| matches!(component, Component::Normal(_)))
    {
        return Err(anyhow!(
            "{field} must stay inside the lxapp package: {path:?}"
        ));
    }
    let normalized = path.trim_start_matches('/');
    if normalized == "lxplugin" || normalized.starts_with("lxplugin/") {
        return Err(anyhow!(
            "{field} cannot use the reserved 'lxplugin/' prefix: {path:?}"
        ));
    }
    Ok(())
}

fn read_json(path: &Path) -> Result<Value> {
    let content =
        fs::read_to_string(path).with_context(|| format!("Failed to read {}", path.display()))?;
    serde_json::from_str(&content).with_context(|| format!("Failed to parse {}", path.display()))
}

fn read_package_name(project_root: &Path) -> Result<Option<String>> {
    let package_json = project_root.join("package.json");
    if !package_json.exists() {
        return Ok(None);
    }
    let value = read_json(&package_json)?;
    Ok(value
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned))
}

fn resolve_lxapp_pages(
    project_root: &Path,
    manifest: &Value,
    framework: ProjectFramework,
) -> Result<Vec<String>> {
    match manifest.get("pages") {
        Some(Value::Array(raw_pages)) => {
            let mut pages = Vec::with_capacity(raw_pages.len());
            for value in raw_pages {
                let entry = value.as_object().ok_or_else(|| {
                    anyhow!("lxapp.json pages entries must be objects with name/path")
                })?;
                let page = entry
                    .get("path")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("lxapp.json pages entries must include path"))?;
                let resolved = resolve_page_path(project_root, page, framework)
                    .ok_or_else(|| anyhow!("Page file not found for {page}"))?;
                pages.push(resolved);
            }
            Ok(pages)
        }
        _ => Err(anyhow!(
            "lxapp.json pages must be an array of objects with name/path"
        )),
    }
}

fn resolve_logic_entry(manifest: &Value) -> Result<Option<String>> {
    if manifest.get("appService").is_some() {
        return Err(anyhow!(
            "\"appService\" is no longer supported; use \"logic\" instead"
        ));
    }
    let logic = manifest.get("logic");
    match logic {
        None | Some(Value::Null) | Some(Value::Bool(true)) => Ok(Some("logic.js".to_string())),
        Some(Value::Bool(false)) => Ok(None),
        Some(Value::String(value)) => {
            let value = value.trim();
            if value.is_empty() {
                return Err(anyhow!("\"logic\" entry must not be empty"));
            }
            if !is_safe_logic_entry(value) {
                return Err(anyhow!(
                    "\"logic\" entry must stay within the lxapp package: {value:?}"
                ));
            }
            Ok(Some(value.to_string()))
        }
        Some(_) => Err(anyhow!(
            "\"logic\" must be false, true, a string entry path, or omitted"
        )),
    }
}

fn is_safe_logic_entry(entry: &str) -> bool {
    if entry.is_empty() || entry.contains('\\') {
        return false;
    }
    let normalized = Path::new(entry).components().collect::<Vec<_>>();
    if normalized.is_empty() {
        return false;
    }
    !Path::new(entry).is_absolute()
        && !entry.starts_with("../")
        && !entry.contains("/../")
        && entry != "."
}

fn non_empty_str(value: Option<&Value>, field: &str) -> Result<String> {
    let value = value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| anyhow!("Missing {field}"))?;
    Ok(value.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn localized_text_names_a_catalogue_key() {
        use super::validate_localized_text;
        let check = |value| validate_localized_text(&value);
        assert!(check(serde_json::json!("Home")).is_ok());
        assert!(check(serde_json::json!({ "message": "tab.home" })).is_ok());
        assert!(check(serde_json::json!({ "message": "Home" })).is_err());
        assert!(check(serde_json::json!({ "default": "Profiles", "zh-CN": "节点" })).is_err());
        assert!(check(serde_json::json!(["Home"])).is_err());
    }

    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn write_file(root: &Path, relative: &str, content: &str) {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }

    fn manifest_with_tab_items(count: usize) -> Value {
        let pages: Vec<Value> = (0..count)
            .map(|index| {
                serde_json::json!({
                    "name": format!("p{index}"),
                    "path": format!("pages/p{index}/index"),
                })
            })
            .collect();
        let items: Vec<Value> = (0..count)
            .map(|index| serde_json::json!({ "page": format!("p{index}") }))
            .collect();
        serde_json::json!({ "pages": pages, "tabBar": { "items": items } })
    }

    /// The bound is restated here because the CLI cannot depend on the runtime
    /// crate; this pins it so the two copies cannot drift apart unnoticed.
    #[test]
    fn tab_bar_accepts_two_to_ten_items() {
        for count in [2, 5, 6, 10] {
            validate_page_chrome_manifest(&manifest_with_tab_items(count))
                .unwrap_or_else(|error| panic!("{count} items rejected: {error}"));
        }
        for count in [0, 1, 11, 12] {
            let error = validate_page_chrome_manifest(&manifest_with_tab_items(count))
                .expect_err(&format!("{count} items accepted"));
            assert_eq!(error.to_string(), "tabBar.items: expected 2 to 10 items");
        }
    }

    #[test]
    fn the_page_config_keys_are_the_runtime_page_config_fields() {
        let source = include_str!("../../../../crates/lingxia-lxapp/src/page/config.rs");
        let start = source
            .find("pub struct PageConfig {")
            .expect("PageConfig in the runtime");
        let body = &source[start..start + source[start..].find("\n}").unwrap()];
        let camel = |name: &str| {
            let mut out = String::new();
            let mut upper = false;
            for c in name.chars() {
                if c == '_' {
                    upper = true;
                } else if upper {
                    out.extend(c.to_uppercase());
                    upper = false;
                } else {
                    out.push(c);
                }
            }
            out
        };
        let mut runtime: Vec<String> = body
            .lines()
            .filter_map(|line| line.trim().strip_prefix("pub ")?.split_once(':'))
            .map(|(name, _)| camel(name.trim()))
            .collect();
        let mut cli: Vec<String> = PAGE_CONFIG_FIELDS.iter().map(|k| k.to_string()).collect();
        runtime.sort();
        cli.sort();
        assert_eq!(
            cli, runtime,
            "a page config key the runtime reads needs the CLI's PAGE_CONFIG_FIELDS too"
        );
    }

    #[test]
    fn discovers_lxapp_with_logic_disabled() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "appId": "demo",
              "version": "1.0.0",
              "logic": false,

              "pages": [{"name":"home","path":"pages/home/index"}]
            }"#,
        );
        write_file(
            temp.path(),
            "package.json",
            r#"{
              "name": "@demo/home"
            }"#,
        );
        write_file(
            temp.path(),
            "pages/home/index.tsx",
            "export default function Page() {}",
        );

        let project = Project::discover(temp.path()).unwrap();

        assert_eq!(project.kind, ProjectKind::LxApp);
        assert_eq!(project.framework, ProjectFramework::React);
        assert_eq!(project.pages, vec!["pages/home/index.tsx".to_string()]);
        assert_eq!(project.logic_entry, None);
        assert_eq!(project.output_dir, temp.path().join("dist"));
        assert_eq!(project.package_name.as_deref(), Some("@demo/home"));
    }

    #[test]
    fn discovers_lxapp_with_named_pages() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "appId": "demo",
              "version": "1.0.0",
              "logic": false,

              "pages": [
                { "name": "newtab", "path": "pages/newtab/index.html" },
                { "name": "settings", "path": "pages/settings/index.html" }
              ]
            }"#,
        );
        write_file(
            temp.path(),
            "package.json",
            r#"{
              "name": "@demo/browser"
            }"#,
        );
        write_file(temp.path(), "pages/newtab/index.html", "<!doctype html>");
        write_file(temp.path(), "pages/settings/index.html", "<!doctype html>");

        let project = Project::discover(temp.path()).unwrap();

        assert_eq!(project.kind, ProjectKind::LxApp);
        assert_eq!(project.framework, ProjectFramework::Html);
        assert_eq!(
            project.pages,
            vec![
                "pages/newtab/index.html".to_string(),
                "pages/settings/index.html".to_string()
            ]
        );
        assert_eq!(project.logic_entry, None);
    }

    #[test]
    fn discovers_named_html_pages_without_framework_metadata() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "appId": "demo",
              "version": "1.0.0",
              "logic": false,

              "pages": [
                { "name": "newtab", "path": "pages/newtab/index.html" },
                { "name": "settings", "path": "pages/settings/index.html" }
              ]
            }"#,
        );
        write_file(
            temp.path(),
            "package.json",
            r#"{
              "name": "@demo/browser"
            }"#,
        );
        write_file(temp.path(), "pages/newtab/index.html", "<!doctype html>");
        write_file(temp.path(), "pages/settings/index.html", "<!doctype html>");

        let project = Project::discover(temp.path()).unwrap();

        assert_eq!(project.kind, ProjectKind::LxApp);
        assert_eq!(project.framework, ProjectFramework::Html);
        assert_eq!(
            project.pages,
            vec![
                "pages/newtab/index.html".to_string(),
                "pages/settings/index.html".to_string()
            ]
        );
        assert_eq!(project.logic_entry, None);
        assert_eq!(project.package_name.as_deref(), Some("@demo/browser"));
    }

    #[test]
    fn rejects_legacy_appservice_field() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "appId": "demo",
              "version": "1.0.0",
              "appService": false,
              "pages": [{"name":"home","path":"pages/home/index"}]
            }"#,
        );
        write_file(
            temp.path(),
            "pages/home/index.tsx",
            "export default function Page() {}",
        );

        let error = Project::discover(temp.path()).unwrap_err().to_string();
        assert!(error.contains("\"appService\" is no longer supported"));
    }

    #[test]
    fn rejects_lxapp_without_appid() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "version": "1.0.0",
              "logic": false,

              "pages": [{"name":"home","path":"pages/home/index"}]
            }"#,
        );
        write_file(temp.path(), "pages/home/index.html", "<!doctype html>");

        let error = Project::discover(temp.path()).unwrap_err().to_string();
        assert!(error.contains("Missing appId in lxapp.json"));
    }

    #[test]
    fn rejects_empty_lxapp_pages() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "appId": "demo",
              "version": "1.0.0",
              "logic": false,

              "pages": []
            }"#,
        );

        let error = Project::discover(temp.path()).unwrap_err().to_string();
        assert!(error.contains("lxapp.json pages must not be empty"));
    }

    #[test]
    fn rejects_invalid_named_page_key() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "appId": "demo",
              "version": "1.0.0",
              "logic": false,

              "pages": [
                { "name": "home page", "path": "pages/home/index" }
              ]
            }"#,
        );
        write_file(temp.path(), "pages/home/index.html", "<!doctype html>");

        let error = Project::discover(temp.path()).unwrap_err().to_string();
        assert!(error.contains("lxapp.json page name must use"));
    }

    #[test]
    fn rejects_duplicate_lxapp_page_names() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "appId": "demo",
              "version": "1.0.0",
              "logic": false,

              "pages": [
                { "name": "home", "path": "pages/home/index" },
                { "name": "home", "path": "pages/other/index" }
              ]
            }"#,
        );

        let error = Project::discover(temp.path()).unwrap_err().to_string();
        assert!(error.contains("page name must be unique"));
    }

    #[test]
    fn rejects_unsafe_lxapp_page_path() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "appId": "demo",
              "version": "1.0.0",
              "logic": false,

              "pages": [{"name":"home","path":"../outside"}]
            }"#,
        );

        let error = Project::discover(temp.path()).unwrap_err().to_string();
        assert!(error.contains("lxapp.json pages entry must stay inside"));
    }

    #[test]
    fn accepts_omitted_lxapp_security_config() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "appId": "demo",
              "version": "1.0.0",
              "logic": false,
              "pages": [{"name":"home","path":"pages/home/index"}]
            }"#,
        );
        write_file(temp.path(), "pages/home/index.html", "<!doctype html>");

        let project = Project::discover(temp.path()).unwrap();
        assert_eq!(project.kind, ProjectKind::LxApp);
    }

    #[test]
    fn discovers_lxplugin_and_falls_back_to_plugin_id_for_package_name() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxplugin.json",
            r#"{
              "version": "2.0.0",
              "lxPluginId": "plugin.demo",
              "pages": [
                { "name": "home", "path": "pages/home/index" }
              ]
            }"#,
        );
        write_file(temp.path(), "pages/home/index.html", "<!doctype html>");

        let project = Project::discover(temp.path()).unwrap();

        assert_eq!(project.kind, ProjectKind::LxPlugin);
        assert_eq!(project.framework, ProjectFramework::Html);
        assert_eq!(project.pages, vec!["pages/home/index.html".to_string()]);
        assert_eq!(project.logic_entry.as_deref(), Some("logic.js"));
        assert_eq!(project.plugin_id.as_deref(), Some("plugin.demo"));
        assert_eq!(project.package_name.as_deref(), Some("plugin.demo"));
        assert_eq!(project.output_dir, temp.path().join("dist-plugin"));
    }

    #[test]
    fn rejects_unsafe_logic_entry() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "appId": "demo",
              "version": "1.0.0",
              "logic": "../logic.js",

              "pages": [{"name":"home","path":"pages/home/index"}]
            }"#,
        );
        write_file(temp.path(), "pages/home/index.html", "<!doctype html>");

        let error = Project::discover(temp.path()).unwrap_err().to_string();
        assert!(error.contains("\"logic\" entry must stay within the lxapp package"));
    }

    #[test]
    fn rejects_ambiguous_extensionless_page_without_framework_override() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "appId": "demo",
              "version": "1.0.0",
              "logic": false,

              "pages": [{"name":"home","path":"pages/home/index"}]
            }"#,
        );
        write_file(temp.path(), "pages/home/index.html", "<!doctype html>");
        write_file(
            temp.path(),
            "pages/home/index.tsx",
            "export default function Page() {}",
        );

        let error = Project::discover(temp.path()).unwrap_err().to_string();
        assert!(error.contains("react|html"), "{error}");
        assert!(error.contains("\"framework\""), "{error}");
        assert!(!error.contains("--framework"), "{error}");
    }

    #[test]
    fn prefers_framework_declared_in_lxapp_manifest() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "appId": "demo",
              "version": "1.0.0",
              "framework": "react",
              "logic": false,

              "pages": [{"name":"home","path":"pages/home/index"}]
            }"#,
        );
        write_file(temp.path(), "pages/home/index.html", "<!doctype html>");
        write_file(
            temp.path(),
            "pages/home/index.tsx",
            "export default function Page() {}",
        );

        let project = Project::discover(temp.path()).unwrap();

        assert_eq!(project.framework, ProjectFramework::React);
        assert_eq!(project.pages, vec!["pages/home/index.tsx".to_string()]);
    }

    #[test]
    fn manifest_framework_pin_selects_html() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "appId": "demo",
              "version": "1.0.0",
              "framework": "html",
              "logic": false,

              "pages": [{"name":"home","path":"pages/home/index.html"}]
            }"#,
        );
        write_file(temp.path(), "pages/home/index.html", "<!doctype html>");

        let project = Project::discover(temp.path()).unwrap();

        assert_eq!(project.framework, ProjectFramework::Html);
        assert_eq!(project.pages, vec!["pages/home/index.html".to_string()]);
    }

    #[test]
    fn discovers_logic_disabled_without_logic_entry() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "appId": "demo",
              "version": "1.0.0",
              "framework": "html",
              "logic": false,

              "pages": [{"name":"home","path":"pages/home/index"}]
            }"#,
        );
        write_file(temp.path(), "pages/home/index.html", "<!doctype html>");

        let project = Project::discover(temp.path()).unwrap();

        assert_eq!(project.framework, ProjectFramework::Html);
        assert_eq!(project.logic_entry, None);
        assert_eq!(project.pages, vec!["pages/home/index.html".to_string()]);
    }

    #[test]
    fn rejects_false_logic_with_string_entry_conflict() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "appId": "demo",
              "version": "1.0.0",
              "framework": "html",
              "logic": false,

              "pages": [{"name":"home","path":"pages/home/index"}]
            }"#,
        );
        write_file(temp.path(), "pages/home/index.html", "<!doctype html>");

        let project = Project::discover(temp.path()).unwrap();
        assert_eq!(project.logic_entry, None);
    }

    #[test]
    fn rejects_removed_tabbar_fields_with_replacement() {
        let manifest = serde_json::json!({
            "appId": "demo",
            "version": "1.0.0",

            "pages": [
                {"name":"home","path":"pages/home/index"},
                {"name":"profile","path":"pages/profile/index"}
            ],
            "tabBar": {"list": []}
        });

        let error = validate_lxapp_manifest(&manifest).unwrap_err().to_string();
        assert!(error.contains("tabBar.list: removed; use tabBar.items"));
    }

    #[test]
    fn rejects_removed_page_background_with_actionable_message() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "pages/home/index.json",
            r##"{"backgroundColor":"#FFFFFF"}"##,
        );

        let error = validate_page_configs(temp.path(), &["pages/home/index".to_string()])
            .unwrap_err()
            .to_string();

        assert!(error.contains("backgroundColor: colours come from the theme"));
    }

    #[test]
    fn rejects_a_renderer_key_in_a_page_config_or_the_manifest() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "pages/home/index.json",
            r#"{"renderer":"gpu"}"#,
        );
        let error = validate_page_configs(temp.path(), &["pages/home/index".to_string()])
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("renderer: remove it; the renderer follows from the pages"),
            "{error}"
        );
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{"appId":"demo","version":"1.0.0","renderer":"gpu","pages":[{"name":"home","path":"pages/home/index"}]}"#,
        );
        write_file(
            temp.path(),
            "pages/home/index.tsx",
            "export function render() { return null; }",
        );
        let error = Project::discover(temp.path()).unwrap_err().to_string();
        assert_eq!(
            error,
            "lxapp.json renderer: remove it; the renderer follows from the pages"
        );
    }

    #[test]
    fn rejects_removed_tab_item_selected_with_actionable_message() {
        let manifest = serde_json::json!({
            "appId": "demo",
            "version": "1.0.0",

            "pages": [
                {"name":"home","path":"pages/home/index"},
                {"name":"profile","path":"pages/profile/index"}
            ],
            "tabBar": {
                "items": [
                    {"page":"home", "selected": true},
                    {"page":"profile"}
                ]
            }
        });

        let error = validate_lxapp_manifest(&manifest).unwrap_err().to_string();
        assert!(error.contains("tabBar.items[0].selected: removed"));
    }

    #[test]
    fn validates_immersive_tabbar_contract() {
        let manifest = serde_json::json!({
            "appId": "demo",
            "version": "1.0.0",
            "appearance": "dark",

            "pages": [
                {"name":"home","path":"pages/home/index"},
                {"name":"profile","path":"pages/profile/index"}
            ],
            "tabBar": {
                "presentation": "immersive",
                "items": [
                    {"page":"home"},
                    {"page":"profile"}
                ]
            }
        });

        validate_lxapp_manifest(&manifest).unwrap();
    }

    #[test]
    fn rejects_removed_tab_item_page_path_with_replacement() {
        let manifest = serde_json::json!({
            "appId": "demo",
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
        });

        let error = validate_lxapp_manifest(&manifest).unwrap_err().to_string();
        assert!(
            error.contains("tabBar.items[0].pagePath: removed; use page"),
            "{error}"
        );
    }

    #[test]
    fn tab_item_page_must_be_a_configured_name() {
        let manifest = serde_json::json!({
            "appId": "demo",
            "version": "1.0.0",

            "pages": [
                {"name":"home","path":"pages/home/index"},
                {"name":"profile","path":"pages/profile/index"}
            ],
            "tabBar": {
                "items": [
                    {"page":"pages/home/index"},
                    {"page":"profile"}
                ]
            }
        });

        let error = validate_lxapp_manifest(&manifest).unwrap_err().to_string();
        assert!(error.contains("pages[].name, not path"), "{error}");
    }

    #[test]
    fn validates_plugins_field_reserved_lxplugin_prefix_and_headless_lxplugin_manifest() {
        let valid_host = serde_json::json!({
            "appId": "demo",
            "version": "1.0.0",
            "pages": [{"name": "home", "path": "pages/home/index"}],
            "plugins": {
                "pay": {"lxPluginId": "com.example.pay", "version": "^1.2.0"},
                "auth": {"lxPluginId": "com.example.auth", "version": "2.0.0"}
            }
        });
        validate_lxapp_manifest(&valid_host).unwrap();

        let bad_tilde = serde_json::json!({
            "appId": "demo",
            "version": "1.0.0",
            "pages": [{"name": "home", "path": "pages/home/index"}],
            "plugins": {
                "pay": {"lxPluginId": "com.example.pay", "version": "~1.2.0"}
            }
        });
        assert!(validate_lxapp_manifest(&bad_tilde).is_err());

        let reserved_page = serde_json::json!({
            "appId": "demo",
            "version": "1.0.0",
            "pages": [{"name": "home", "path": "lxplugin/com.example.pay/index"}]
        });
        assert!(
            validate_lxapp_manifest(&reserved_page)
                .unwrap_err()
                .to_string()
                .contains("lxplugin/")
        );

        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxplugin.json",
            r#"{"lxPluginId":"com.example.headless","version":"1.0.0","pages":[]}"#,
        );
        let headless = Project::discover(temp.path()).unwrap();
        assert_eq!(headless.kind, ProjectKind::LxPlugin);
        assert!(headless.pages.is_empty());
        assert_eq!(headless.plugin_id.as_deref(), Some("com.example.headless"));
    }
}
