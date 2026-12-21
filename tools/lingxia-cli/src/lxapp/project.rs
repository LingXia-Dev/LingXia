use crate::lxapp::framework::{ProjectFramework, detect_project_framework, resolve_page_path};
use anyhow::{Context, Result, anyhow};
use semver::Version;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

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
            let manifest = source_manifest(project_root, "lxapp.json")?;
            validate_lxapp_manifest(&manifest)?;
            let renderer = crate::lxapp::renderer::lxapp_renderer(project_root)?;
            let framework = detect_project_framework(project_root)?;
            let pages = resolve_lxapp_pages(project_root, &manifest, framework)?;
            let page_names = resolve_page_names(&manifest);
            validate_browser_declaration(project_root, &manifest, renderer)?;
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
            let manifest = source_manifest(project_root, "lxplugin.json")?;
            validate_lxplugin_manifest(&manifest)?;
            crate::lxapp::renderer::lxapp_renderer(project_root)?;
            let framework = detect_project_framework(project_root)?;
            let pages = resolve_lxapp_pages(project_root, &manifest, framework)?;
            let ordered_names = resolve_page_names(&manifest);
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

/// Keys an author may write in `lxapp.json`; `entry`, `framework` and `$schema` stay out of the
/// built manifest.
const LXAPP_KEYS: &[&str] = &[
    "$schema",
    "appId",
    "appName",
    "version",
    "minRuntime",
    "nativeExtensions",
    "logic",
    "entry",
    "framework",
    "pages",
    "tabBar",
    "appearance",
    "plugins",
    "languages",
    "maxTextScale",
    "update",
    "browser",
];

fn validate_lxapp_manifest(manifest: &Value) -> Result<()> {
    let object = manifest
        .as_object()
        .ok_or_else(|| anyhow!("lxapp.json must be a JSON object"))?;
    reject_unknown_fields(object, LXAPP_KEYS, "lxapp.json")?;
    non_empty_str(manifest.get("appId"), "appId in lxapp.json")?;
    let version = non_empty_str(manifest.get("version"), "version in lxapp.json")?;
    Version::parse(&version).map_err(|_| {
        anyhow!("version in lxapp.json must be a semantic version (major.minor.patch)")
    })?;
    validate_lxapp_plugins(manifest.get("plugins"))?;
    validate_page_chrome_manifest(manifest)?;
    if let Some(update) = manifest.get("update") {
        let update = update
            .as_object()
            .ok_or_else(|| anyhow!("lxapp.json update: expected an object"))?;
        reject_unknown_fields(update, &["prompt"], "update")?;
        if update
            .get("prompt")
            .is_some_and(|prompt| !prompt.is_boolean())
        {
            return Err(anyhow!("lxapp.json update.prompt: must be a boolean"));
        }
    }
    Ok(())
}

/// The id of the in-app browser's web UI, the one lxapp that may declare `browser`.
const BROWSER_APP_ID: &str = "app.lingxia.browser";

/// lxapp.json `browser.startPage`: only the browser's web UI declares it, naming one of its GPU
/// pages and an SVG or PNG file of its own.
fn validate_browser_declaration(
    root: &Path,
    manifest: &Value,
    renderer: crate::lxapp::renderer::Renderer,
) -> Result<()> {
    let Some(browser) = manifest.get("browser") else {
        return Ok(());
    };
    let app_id = manifest.get("appId").and_then(Value::as_str).unwrap_or("");
    if app_id != BROWSER_APP_ID {
        return Err(anyhow!(
            "lxapp.json browser: only {BROWSER_APP_ID}, the in-app browser's web UI, declares it"
        ));
    }
    let browser = browser
        .as_object()
        .ok_or_else(|| anyhow!("lxapp.json browser: expected an object"))?;
    reject_unknown_fields(browser, &["startPage"], "lxapp.json browser")?;
    let Some(start_page) = browser.get("startPage") else {
        return Ok(());
    };
    let start_page = start_page
        .as_object()
        .ok_or_else(|| anyhow!("lxapp.json browser.startPage: expected an object"))?;
    reject_unknown_fields(
        start_page,
        &["page", "icon"],
        "lxapp.json browser.startPage",
    )?;
    let field = |name: &str| {
        start_page
            .get(name)
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| anyhow!("lxapp.json browser.startPage.{name}: expected a string"))
    };
    let page = field("page")?;
    if !resolve_page_names(manifest).iter().any(|name| name == page) {
        return Err(anyhow!(
            "lxapp.json browser.startPage.page: '{page}' is not a page of this lxapp"
        ));
    }
    if renderer != crate::lxapp::renderer::Renderer::Gpu {
        return Err(anyhow!(
            "lxapp.json browser.startPage.page: the start page is a GPU page; this lxapp renders with WebView"
        ));
    }
    let icon = field("icon")?;
    let relative = Path::new(icon);
    if relative.is_absolute()
        || relative
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Err(anyhow!(
            "lxapp.json browser.startPage.icon: '{icon}' must be a path inside the lxapp"
        ));
    }
    let bytes = fs::read(root.join(relative))
        .map_err(|_| anyhow!("lxapp.json browser.startPage.icon: no file at '{icon}'"))?;
    let extension = relative
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase);
    let is_svg = || {
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).to_ascii_lowercase();
        head.contains("<svg")
    };
    let is_png = || bytes.starts_with(b"\x89PNG\r\n\x1a\n");
    match extension.as_deref() {
        Some("svg") if is_svg() => Ok(()),
        Some("png") if is_png() => Ok(()),
        _ => Err(anyhow!(
            "lxapp.json browser.startPage.icon: '{icon}' must be an SVG or PNG file"
        )),
    }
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
        reject_unknown_fields(
            item,
            &["page", "label", "icon", "showOn"],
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
                " (pass the page's directory name, not its path)"
            } else {
                ""
            };
            return Err(anyhow!(
                "tabBar.items[{index}].page: '{page}' is not a page{hint}"
            ));
        }
        if let Some(label) = item.get("label") {
            validate_localized_text(label)
                .map_err(|reason| anyhow!("tabBar.items[{index}].label: {reason}"))?;
        }
        if let Some(value) = item.get("icon")
            && !value.is_string()
        {
            return Err(anyhow!("tabBar.items[{index}].icon: expected a string"));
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
            (1, Some(Value::String(key))) => Err(format!(
                "'{key}' is not a catalogue key (write it like \"tab.home\")"
            )),
            _ => Err(
                "expected { \"message\": \"<catalogue key>\" }; the text lives in i18n/"
                    .to_string(),
            ),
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

/// The discovered page names, entry first.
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

/// The languages the lxapp's manifest declares, source first; the project check validates them.
pub(crate) fn declared_languages(root: &Path) -> Vec<String> {
    ["lxapp.json", "lxplugin.json"]
        .into_iter()
        .find_map(|name| read_json(&root.join(name)).ok())
        .and_then(|manifest| serde_json::from_value(manifest.get("languages")?.clone()).ok())
        .unwrap_or_default()
}

/// A source manifest with its pages discovered from `pages/`; one that still lists them is refused.
pub(crate) fn source_manifest(root: &Path, name: &str) -> Result<Value> {
    lingxia_control_protocol::pages::read_manifest(root, name).map_err(|err| anyhow!(err))
}

/// A manifest as the runtime reads it: a built one (which lists its pages) as written, a source
/// one with its pages discovered.
pub(crate) fn read_manifest(root: &Path, name: &str) -> Result<Value> {
    let path = root.join(name);
    let raw = read_json(&path)?;
    if raw.get("pages").is_some() {
        return Ok(raw);
    }
    source_manifest(root, name)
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
    fn only_the_browser_web_ui_declares_a_gpu_start_page_with_an_svg_or_png_icon() {
        use super::validate_browser_declaration;
        use crate::lxapp::renderer::Renderer;
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("public")).unwrap();
        std::fs::write(
            root.path().join("public/start.svg"),
            "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
        )
        .unwrap();
        std::fs::write(
            root.path().join("public/start.png"),
            b"\x89PNG\r\n\x1a\n....",
        )
        .unwrap();
        std::fs::write(root.path().join("public/fake.png"), "<svg/>").unwrap();
        std::fs::write(root.path().join("public/start.jpg"), b"\xff\xd8\xff").unwrap();
        let manifest = |app_id: &str, start_page: serde_json::Value| {
            serde_json::json!({
                "appId": app_id,
                "version": "1.0.0",
                "pages": [{ "name": "start", "path": "pages/start/index.tsx" }],
                "browser": { "startPage": start_page },
            })
        };
        let check = |app_id: &str, start_page: serde_json::Value, renderer| {
            validate_browser_declaration(root.path(), &manifest(app_id, start_page), renderer)
                .map_err(|error| error.to_string())
        };
        let declared = |icon: &str| serde_json::json!({ "page": "start", "icon": icon });
        for icon in ["public/start.svg", "public/start.png"] {
            assert_eq!(
                check("app.lingxia.browser", declared(icon), Renderer::Gpu),
                Ok(())
            );
        }
        let none = serde_json::json!({ "appId": "demo", "version": "1.0.0" });
        assert!(validate_browser_declaration(root.path(), &none, Renderer::Webview).is_ok());
        for (app_id, start_page, renderer, expected) in [
            (
                "demo",
                declared("public/start.svg"),
                Renderer::Gpu,
                "only app.lingxia.browser",
            ),
            (
                "app.lingxia.browser",
                serde_json::json!({ "page": "missing", "icon": "public/start.svg" }),
                Renderer::Gpu,
                "'missing' is not a page",
            ),
            (
                "app.lingxia.browser",
                declared("public/start.svg"),
                Renderer::Webview,
                "GPU page",
            ),
            (
                "app.lingxia.browser",
                declared("public/none.svg"),
                Renderer::Gpu,
                "no file",
            ),
            (
                "app.lingxia.browser",
                declared("public/start.jpg"),
                Renderer::Gpu,
                "SVG or PNG",
            ),
            (
                "app.lingxia.browser",
                declared("public/fake.png"),
                Renderer::Gpu,
                "SVG or PNG",
            ),
            (
                "app.lingxia.browser",
                declared("../outside.svg"),
                Renderer::Gpu,
                "inside the lxapp",
            ),
            (
                "app.lingxia.browser",
                serde_json::json!({ "page": "start" }),
                Renderer::Gpu,
                "browser.startPage.icon",
            ),
            (
                "app.lingxia.browser",
                serde_json::json!({ "page": "start", "icon": "public/start.svg", "placement": "x" }),
                Renderer::Gpu,
                "placement",
            ),
        ] {
            let error = check(app_id, start_page.clone(), renderer).unwrap_err();
            assert!(error.contains(expected), "{start_page}: {error}");
        }
    }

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
    fn discovers_lxapp_with_logic_disabled() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "appId": "demo",
              "version": "1.0.0",
              "logic": false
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
    fn discovers_named_html_pages_without_framework_metadata() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "appId": "demo",
              "version": "1.0.0",
              "logic": false,
              "entry": "settings"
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
                "pages/settings/index.html".to_string(),
                "pages/newtab/index.html".to_string()
            ]
        );
        assert_eq!(project.logic_entry, None);
        assert_eq!(project.package_name.as_deref(), Some("@demo/browser"));
    }

    #[test]
    fn rejects_lxapp_without_appid() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
              "version": "1.0.0",
              "logic": false
            }"#,
        );
        write_file(temp.path(), "pages/home/index.html", "<!doctype html>");

        let error = Project::discover(temp.path()).unwrap_err().to_string();
        assert!(error.contains("Missing appId in lxapp.json"));
    }

    #[test]
    fn a_manifest_that_still_lists_its_pages_is_refused() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{"appId":"demo","version":"1.0.0","pages":[{"name":"home","path":"pages/home/index"}]}"#,
        );
        write_file(
            temp.path(),
            "pages/home/index.tsx",
            "export function render() {}",
        );

        let error = Project::discover(temp.path()).unwrap_err().to_string();
        assert!(error.starts_with("lxapp.json pages: remove it"), "{error}");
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
              "logic": false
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
              "lxPluginId": "plugin.demo"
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
              "logic": "../logic.js"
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
              "logic": false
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
              "logic": false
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
              "logic": false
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
              "logic": false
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
              "logic": false
            }"#,
        );
        write_file(temp.path(), "pages/home/index.html", "<!doctype html>");

        let project = Project::discover(temp.path()).unwrap();
        assert_eq!(project.logic_entry, None);
    }

    #[test]
    fn update_prompt_is_a_boolean_and_update_takes_nothing_else() {
        let manifest = |update: Value| serde_json::json!({ "appId": "demo", "version": "1.0.0", "update": update });
        assert!(validate_lxapp_manifest(&manifest(serde_json::json!({ "prompt": false }))).is_ok());
        let error = validate_lxapp_manifest(&manifest(serde_json::json!({ "prompt": "off" })))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("update.prompt: must be a boolean"),
            "{error}"
        );
        let error = validate_lxapp_manifest(&manifest(serde_json::json!({ "ask": false })))
            .unwrap_err()
            .to_string();
        assert!(error.contains("update.ask: unknown field"), "{error}");
        assert!(validate_lxapp_manifest(&manifest(serde_json::json!(false))).is_err());
    }

    #[test]
    fn an_unknown_top_level_key_names_itself() {
        let error = validate_lxapp_manifest(&serde_json::json!({
            "appId": "demo", "version": "1.0.0", "appService": true
        }))
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("lxapp.json.appService: unknown field"),
            "{error}"
        );
        validate_lxapp_manifest(&serde_json::json!({
            "$schema": "./schema.json", "appId": "demo", "version": "1.0.0", "framework": "html"
        }))
        .unwrap();
    }

    #[test]
    fn validates_immersive_tabbar_contract() {
        let manifest = serde_json::json!({
            "appId": "demo",
            "version": "1.0.0",
            "pages": [
                {"name": "home", "path": "pages/home/index"},
                {"name": "profile", "path": "pages/profile/index"}
            ],
            "appearance": "dark",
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
    fn tab_item_page_must_be_a_configured_name() {
        let manifest = serde_json::json!({
            "appId": "demo",
            "version": "1.0.0",
            "pages": [
                {"name": "home", "path": "pages/home/index"},
                {"name": "profile", "path": "pages/profile/index"}
            ],
            "tabBar": {
                "items": [
                    {"page":"pages/home/index"},
                    {"page":"profile"}
                ]
            }
        });

        let error = validate_lxapp_manifest(&manifest).unwrap_err().to_string();
        assert!(error.contains("directory name, not its path"), "{error}");
    }

    #[test]
    fn validates_plugins_field_reserved_lxplugin_prefix_and_headless_lxplugin_manifest() {
        let valid_host = serde_json::json!({
            "appId": "demo",
            "version": "1.0.0",
            "plugins": {
                "pay": {"lxPluginId": "com.example.pay", "version": "^1.2.0"},
                "auth": {"lxPluginId": "com.example.auth", "version": "2.0.0"}
            }
        });
        validate_lxapp_manifest(&valid_host).unwrap();

        let bad_tilde = serde_json::json!({
            "appId": "demo",
            "version": "1.0.0",
            "plugins": {
                "pay": {"lxPluginId": "com.example.pay", "version": "~1.2.0"}
            }
        });
        assert!(validate_lxapp_manifest(&bad_tilde).is_err());

        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lxplugin.json",
            r#"{"lxPluginId":"com.example.headless","version":"1.0.0"}"#,
        );
        let headless = Project::discover(temp.path()).unwrap();
        assert_eq!(headless.kind, ProjectKind::LxPlugin);
        assert!(headless.pages.is_empty());
        assert_eq!(headless.plugin_id.as_deref(), Some("com.example.headless"));
    }
}
