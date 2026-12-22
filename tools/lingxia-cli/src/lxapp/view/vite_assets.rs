use crate::lxapp::framework::ProjectFramework;
use crate::lxapp::options::BuildOptions;
use crate::lxapp::project::{Project, ProjectKind};
use anyhow::{Context, Result, anyhow, bail};
use oxc_allocator::Allocator;
use oxc_ast::ast::{Expression, ObjectPropertyKind, PropertyKey, Statement};
use oxc_parser::Parser;
use oxc_span::SourceType;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
struct LxAppBuildConfig {
    static_dirs: Vec<String>,
    dev_static_dirs: Vec<String>,
    optional_static_dirs: BTreeSet<String>,
}

pub(super) fn write_root_manifest(project: &Project) -> Result<()> {
    match project.kind {
        ProjectKind::LxApp => {
            let mut value = crate::lxapp::project::source_manifest(&project.root, "lxapp.json")?;
            let page_map = project
                .pages
                .iter()
                .map(|page| {
                    (
                        crate::lxapp::framework::page_base(page),
                        crate::lxapp::framework::compiled_page_path(&project.root, page),
                    )
                })
                .collect::<std::collections::HashMap<_, _>>();

            rewrite_manifest_pages(value.get_mut("pages"), &page_map)?;
            if crate::lxapp::renderer::lxapp_renderer(&project.root)?
                == crate::lxapp::renderer::Renderer::Gpu
                && let Some(manifest) = value.as_object_mut()
            {
                manifest.insert("renderer".to_string(), Value::String("gpu".to_string()));
            }
            if let Some(manifest) = value.as_object_mut() {
                // Authoring keys; the runtime's manifest refuses unknown keys.
                manifest.remove("$schema");
                manifest.remove("framework");
            }
            crate::versions::check_native_extensions(&value)?;
            let min_runtime = crate::versions::lxapp_min_runtime(&value)?;
            crate::versions::ensure_build_target(&min_runtime)?;
            reject_npm_ahead_of_min_runtime(&project.root, &min_runtime)?;
            warn_liuli_peer_mismatches(&project.root);

            fs::write(
                project.output_dir.join("lxapp.json"),
                serde_json::to_string_pretty(&value)?,
            )?;
        }
        ProjectKind::LxPlugin => {
            let mut value = crate::lxapp::project::source_manifest(&project.root, "lxplugin.json")?;
            let page_map = project
                .pages
                .iter()
                .map(|page| {
                    (
                        crate::lxapp::framework::page_base(page),
                        crate::lxapp::framework::compiled_page_path(&project.root, page),
                    )
                })
                .collect::<std::collections::HashMap<_, _>>();

            rewrite_manifest_pages_for(value.get_mut("pages"), &page_map, "lxplugin.json")?;
            if crate::lxapp::renderer::lxapp_renderer(&project.root)?
                == crate::lxapp::renderer::Renderer::Gpu
                && let Some(manifest) = value.as_object_mut()
            {
                manifest.insert("renderer".to_string(), Value::String("gpu".to_string()));
            }
            if let Some(min_runtime) = crate::versions::lxplugin_min_runtime(&value)? {
                crate::versions::ensure_build_target(&min_runtime)?;
                reject_npm_ahead_of_min_runtime(&project.root, &min_runtime)?;
            }
            warn_liuli_peer_mismatches(&project.root);

            fs::write(
                project.output_dir.join("lxplugin.json"),
                serde_json::to_string_pretty(&value)?,
            )?;
        }
    }
    Ok(())
}

fn reject_npm_ahead_of_min_runtime(project_root: &Path, min_runtime: &str) -> Result<()> {
    let Some(npm) = crate::commands::project_upgrade::installed_lingxia_npm_version(project_root)
    else {
        return Ok(());
    };
    if version_line(&npm) > version_line(min_runtime) {
        bail!(
            "installed @lingxia/* {npm} is newer than lxapp.json minRuntime {min_runtime}; \
             run `lingxia upgrade` or raise minRuntime"
        );
    }
    Ok(())
}

/// Liuli releases on its own line and states the `@lingxia/view` it builds on
/// as a peer range. npm enforces that at install unless told not to, so this
/// only warns, for a tree installed with `--legacy-peer-deps` or left stale.
fn warn_liuli_peer_mismatches(project_root: &Path) {
    use colored::Colorize;
    for problem in liuli_peer_mismatches(project_root) {
        eprintln!("{} {problem}", "warning:".yellow());
    }
}

fn liuli_peer_mismatches(project_root: &Path) -> Vec<String> {
    let modules = project_root.join("node_modules");
    let read = |package: &str| -> Option<Value> {
        let path = modules.join(package).join("package.json");
        serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
    };
    let Some(view) = read("@lingxia/view")
        .and_then(|json| semver::Version::parse(json["version"].as_str()?).ok())
    else {
        return Vec::new();
    };
    let mut problems = Vec::new();
    for name in ["core", "charts", "jinshu"] {
        let package = format!("@liulidesign/{name}");
        let Some(json) = read(&package) else {
            continue;
        };
        let Some(range) = json["peerDependencies"]["@lingxia/view"].as_str() else {
            continue;
        };
        // npm separates comparators with spaces, the semver crate with commas;
        // a range in a form this cannot read (`||`) is left to npm.
        let Ok(req) =
            semver::VersionReq::parse(&range.split_whitespace().collect::<Vec<_>>().join(", "))
        else {
            continue;
        };
        if !req.matches(&view) {
            problems.push(format!(
                "{package} {} needs @lingxia/view {range}, but {view} is installed; \
                 install a {package} built for it",
                json["version"].as_str().unwrap_or("?"),
            ));
        }
    }
    problems
}

fn version_line(version: &str) -> (u32, u32) {
    let mut parts = version.split('.');
    (
        parts.next().and_then(|part| part.parse().ok()).unwrap_or(0),
        parts.next().and_then(|part| part.parse().ok()).unwrap_or(0),
    )
}

fn rewrite_manifest_pages(
    pages: Option<&mut Value>,
    page_map: &std::collections::HashMap<String, String>,
) -> Result<()> {
    rewrite_manifest_pages_for(pages, page_map, "lxapp.json")
}

fn rewrite_manifest_pages_for(
    pages: Option<&mut Value>,
    page_map: &std::collections::HashMap<String, String>,
    manifest_name: &str,
) -> Result<()> {
    let Some(pages) = pages else {
        bail!("{manifest_name} pages is required");
    };
    match pages {
        Value::Array(items) => {
            for page in items {
                rewrite_page_value(page, page_map, manifest_name)?;
            }
        }
        _ => bail!("{manifest_name} pages must be an array of objects with name/path"),
    }
    Ok(())
}

fn rewrite_page_value(
    page: &mut Value,
    page_map: &std::collections::HashMap<String, String>,
    manifest_name: &str,
) -> Result<()> {
    let raw = page
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("{manifest_name} pages entries must include path"))?;
    let Some(resolved) = page_map.get(&crate::lxapp::framework::page_base(raw)) else {
        bail!("Page file not found for {raw}");
    };
    page.as_object_mut()
        .ok_or_else(|| anyhow!("{manifest_name} pages entries must be objects with name/path"))?
        .insert("path".to_string(), Value::String(resolved.clone()));
    Ok(())
}

pub(super) fn copy_static_assets(project: &Project, options: &BuildOptions) -> Result<()> {
    let build_config = load_lxapp_build_config(project.root.as_path())?;
    copy_configured_static_dirs(
        project,
        &build_config.static_dirs,
        &build_config.optional_static_dirs,
        "staticDirs",
    )?;
    if options.dev_session {
        copy_configured_static_dirs(
            project,
            &build_config.dev_static_dirs,
            &BTreeSet::new(),
            "devStaticDirs",
        )?;
    }

    let pages_dir = project.root.join("pages");
    if pages_dir.exists() {
        for page_dir in fs::read_dir(&pages_dir)? {
            let page_dir = page_dir?;
            if !page_dir.file_type()?.is_dir() {
                continue;
            }
            let images_dir = page_dir.path().join("images");
            if images_dir.exists() {
                copy_dir_recursive(
                    &images_dir,
                    &project
                        .output_dir
                        .join("pages")
                        .join(page_dir.file_name())
                        .join("images"),
                )?;
            }
        }
    }
    copy_generated_native_client(project)?;
    Ok(())
}

fn copy_configured_static_dirs(
    project: &Project,
    static_dirs: &[String],
    optional_static_dirs: &BTreeSet<String>,
    config_key: &str,
) -> Result<()> {
    for relative_dir in static_dirs {
        if is_internal_lingxia_dir(relative_dir) {
            bail!(".lingxia is internal build state and cannot be copied as static assets");
        }
        if is_reserved_lxplugin_dir(relative_dir) {
            bail!("lxplugin is reserved for plugin routes and cannot be copied as static assets");
        }
        let source_dir = project.root.join(relative_dir);
        if !source_dir.exists() {
            if optional_static_dirs.contains(relative_dir) {
                continue;
            }
            bail!(
                "Configured {config_key} entry does not exist: {}",
                source_dir.display()
            );
        }
        if !source_dir.is_dir() {
            bail!(
                "Configured {config_key} entry is not a directory: {}",
                source_dir.display()
            );
        }
        copy_dir_recursive(&source_dir, &project.output_dir.join(relative_dir))?;
    }
    Ok(())
}

fn is_internal_lingxia_dir(relative_dir: &str) -> bool {
    Path::new(relative_dir).components().next().is_some_and(
        |component| matches!(component, std::path::Component::Normal(name) if name == ".lingxia"),
    )
}

fn is_reserved_lxplugin_dir(relative_dir: &str) -> bool {
    Path::new(relative_dir).components().next().is_some_and(
        |component| matches!(component, std::path::Component::Normal(name) if name == "lxplugin"),
    )
}

/// The plugins an lxapp's dev build takes from local source, by alias: those its host project
/// bundles by `path` (`resources.bundles`, `type: lxplugin`), then `lxapp.config.ts`
/// `plugins: { alias: "../path" }`, which wins.
pub(crate) fn load_local_plugin_overrides(
    project_root: &Path,
) -> Result<std::collections::BTreeMap<String, PathBuf>> {
    let mut overrides = host_bundled_plugins(project_root);
    overrides.extend(config_plugin_overrides(project_root)?);
    Ok(overrides)
}

/// The plugins the enclosing host project bundles from source, for an lxapp it bundles too,
/// keyed by the alias the lxapp's `lxapp.json` declares them under. An unreadable host config or
/// manifest only warns: the lxapp still builds, with no plugin taken from the host.
fn host_bundled_plugins(project_root: &Path) -> std::collections::BTreeMap<String, PathBuf> {
    use colored::Colorize;
    let mut found = std::collections::BTreeMap::new();
    let Ok(lxapp_root) = dunce::canonicalize(project_root) else {
        return found;
    };
    let Some(host_root) = lxapp_root
        .ancestors()
        .skip(1)
        .find(|dir| dir.join(crate::config::HOST_CONFIG_FILE).is_file())
    else {
        return found;
    };
    let warn = |problem: String| {
        eprintln!(
            "{} {problem}; no plugin is taken from the host project's bundles",
            "warning:".yellow()
        );
    };
    let config = match crate::config::LingXiaConfig::load(host_root) {
        Ok(config) => config,
        Err(err) => {
            warn(format!(
                "the enclosing host project's config is unusable: {err:#}"
            ));
            return found;
        }
    };
    let Some(resources) = config.resources.as_ref() else {
        return found;
    };
    let local = |path: &Option<String>| {
        path.as_deref()
            .and_then(|path| dunce::canonicalize(host_root.join(path)).ok())
    };
    let bundled_here = resources.bundles.iter().any(|bundle| {
        bundle.bundle_type == crate::config::ResourceBundleType::Lxapp
            && local(&bundle.path).as_deref() == Some(lxapp_root.as_path())
    });
    if !bundled_here {
        return found;
    }
    let manifest_path = lxapp_root.join("lxapp.json");
    let manifest: Value = match fs::read_to_string(&manifest_path)
        .map_err(anyhow::Error::from)
        .and_then(|text| serde_json::from_str(&text).map_err(anyhow::Error::from))
    {
        Ok(manifest) => manifest,
        Err(err) => {
            warn(format!("{}: {err}", manifest_path.display()));
            return found;
        }
    };
    let Some(declared) = manifest.get("plugins").and_then(Value::as_object) else {
        return found;
    };
    for bundle in &resources.bundles {
        if bundle.bundle_type != crate::config::ResourceBundleType::Lxplugin {
            continue;
        }
        let (Some(plugin_id), Some(dir)) = (bundle.lx_plugin_id.as_deref(), local(&bundle.path))
        else {
            continue;
        };
        for (alias, decl) in declared {
            if decl.get("lxPluginId").and_then(Value::as_str) == Some(plugin_id) {
                found.insert(alias.clone(), dir.clone());
            }
        }
    }
    found
}

/// `lxapp.config.ts` `plugins: { alias: "../path" }`.
fn config_plugin_overrides(
    project_root: &Path,
) -> Result<std::collections::BTreeMap<String, PathBuf>> {
    let mut overrides = std::collections::BTreeMap::new();
    let config_path = project_root.join("lxapp.config.ts");
    if !config_path.exists() {
        return Ok(overrides);
    }
    let source = fs::read_to_string(&config_path)
        .with_context(|| format!("Failed to read {}", config_path.display()))?;
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(&config_path)
        .map_err(|_| anyhow!("Unsupported lxapp build config {}", config_path.display()))?;
    let parse_result = Parser::new(&allocator, &source, source_type).parse();
    if !parse_result.diagnostics.is_empty() {
        return Ok(overrides);
    }
    let mut object_expr = None;
    for statement in &parse_result.program.body {
        let Statement::ExportDefaultDeclaration(export_default) = statement else {
            continue;
        };
        object_expr = export_default
            .declaration
            .as_expression()
            .and_then(extract_config_object_expression);
        if object_expr.is_some() {
            break;
        }
    }
    let Some(config_object) = object_expr else {
        return Ok(overrides);
    };
    for property in &config_object.properties {
        let ObjectPropertyKind::ObjectProperty(property) = property else {
            continue;
        };
        if property_name(&property.key).as_deref() != Some("plugins") {
            continue;
        }
        let Expression::ObjectExpression(plugins_obj) = unwrap_expression(&property.value) else {
            bail!(
                "lxapp.config.ts plugins must be an object mapping alias to a local directory path"
            );
        };
        for entry in &plugins_obj.properties {
            let ObjectPropertyKind::ObjectProperty(entry) = entry else {
                bail!("lxapp.config.ts plugins entries must be explicit alias: path pairs");
            };
            let Some(alias) = property_name(&entry.key) else {
                bail!("lxapp.config.ts plugins alias must be an identifier or string literal");
            };
            let Expression::StringLiteral(rel_path) = unwrap_expression(&entry.value) else {
                bail!("lxapp.config.ts plugins.{alias} must be a local directory path string");
            };
            let raw = rel_path
                .value
                .as_str()
                .ok_or_else(|| anyhow!("lxapp.config.ts plugins.{alias} must be valid UTF-8"))?
                .trim();
            if raw.is_empty() {
                bail!("lxapp.config.ts plugins.{alias} cannot be empty");
            }
            let resolved = if Path::new(raw).is_absolute() {
                PathBuf::from(raw)
            } else {
                project_root.join(raw)
            };
            overrides.insert(alias, resolved);
        }
    }
    Ok(overrides)
}

/// A plain HTML page loads its native client as a script; a React page has it bundled.
fn copy_generated_native_client(project: &Project) -> Result<()> {
    const HTML_CLIENT: &str = ".lingxia/native.js";
    if project.framework != ProjectFramework::Html {
        return Ok(());
    }
    let source = project.root.join(HTML_CLIENT);
    if !source.exists() {
        return Ok(());
    }
    let target = project.output_dir.join(HTML_CLIENT);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(&source, &target).with_context(|| {
        format!(
            "Failed to copy generated native client {} -> {}",
            source.display(),
            target.display()
        )
    })?;
    Ok(())
}

pub(super) fn copy_dir_recursive(source: &Path, destination: &Path) -> Result<()> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let source_path = entry.path();
        let destination_path = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_recursive(&source_path, &destination_path)?;
        } else {
            if let Some(parent) = destination_path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&source_path, &destination_path).with_context(|| {
                format!(
                    "Failed to copy {} -> {}",
                    source_path.display(),
                    destination_path.display()
                )
            })?;
        }
    }
    Ok(())
}

fn load_lxapp_build_config(project_root: &Path) -> Result<LxAppBuildConfig> {
    let mut static_dirs = BTreeSet::new();
    let mut dev_static_dirs = BTreeSet::new();
    let mut optional_static_dirs = BTreeSet::new();
    for default_dir in ["public", "assets"] {
        if project_root.join(default_dir).is_dir() {
            static_dirs.insert(default_dir.to_string());
        } else {
            optional_static_dirs.insert(default_dir.to_string());
        }
    }

    let config_path = project_root.join("lxapp.config.ts");
    if !config_path.exists() {
        return Ok(LxAppBuildConfig {
            static_dirs: static_dirs.into_iter().collect(),
            dev_static_dirs: Vec::new(),
            optional_static_dirs,
        });
    }

    let source = fs::read_to_string(&config_path)
        .with_context(|| format!("Failed to read {}", config_path.display()))?;
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(&config_path)
        .map_err(|_| anyhow!("Unsupported lxapp build config {}", config_path.display()))?;
    let parse_result = Parser::new(&allocator, &source, source_type).parse();
    if !parse_result.diagnostics.is_empty() {
        bail!(
            "Failed to parse {}: {}",
            config_path.display(),
            parse_result
                .diagnostics
                .iter()
                .map(|error| format!("{error:?}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }

    let mut object_expr = None;
    for statement in &parse_result.program.body {
        let Statement::ExportDefaultDeclaration(export_default) = statement else {
            continue;
        };
        object_expr = export_default
            .declaration
            .as_expression()
            .and_then(extract_config_object_expression);
        if object_expr.is_some() {
            break;
        }
    }

    let Some(config_object) = object_expr else {
        return Ok(LxAppBuildConfig {
            static_dirs: static_dirs.into_iter().collect(),
            dev_static_dirs: Vec::new(),
            optional_static_dirs,
        });
    };

    for property in &config_object.properties {
        let ObjectPropertyKind::ObjectProperty(property) = property else {
            continue;
        };
        let Some(name) = property_name(&property.key) else {
            continue;
        };
        if matches!(name.as_str(), "staticDirs" | "devStaticDirs") {
            let config_key = name.as_str();
            let Expression::ArrayExpression(array) = unwrap_expression(&property.value) else {
                bail!(
                    "lxapp.config.ts {config_key} must be an array of root-relative directory strings"
                );
            };
            for element in &array.elements {
                let expression = match element {
                    oxc_ast::ast::ArrayExpressionElement::SpreadElement(_)
                    | oxc_ast::ast::ArrayExpressionElement::Elision(_) => {
                        bail!(
                            "lxapp.config.ts {config_key} must contain only root-relative directory strings"
                        );
                    }
                    _ => unwrap_expression(element.to_expression()),
                };
                let Expression::StringLiteral(value) = expression else {
                    bail!(
                        "lxapp.config.ts {config_key} must contain only root-relative directory strings"
                    );
                };
                let normalized = value
                    .value
                    .as_str()
                    .and_then(normalize_static_dir_entry)
                    .ok_or_else(|| {
                        anyhow!(
                            "Invalid {config_key} entry in {}: {:?}",
                            config_path.display(),
                            value.value
                        )
                    })?;
                if config_key == "staticDirs" {
                    optional_static_dirs.remove(&normalized);
                    static_dirs.insert(normalized);
                } else {
                    dev_static_dirs.insert(normalized);
                }
            }
        }
    }

    Ok(LxAppBuildConfig {
        static_dirs: static_dirs.into_iter().collect(),
        dev_static_dirs: dev_static_dirs.into_iter().collect(),
        optional_static_dirs,
    })
}

fn extract_config_object_expression<'a>(
    expression: &'a Expression<'a>,
) -> Option<&'a oxc_ast::ast::ObjectExpression<'a>> {
    match unwrap_expression(expression) {
        Expression::ObjectExpression(object) => Some(object),
        Expression::CallExpression(call) => call
            .arguments
            .first()
            .and_then(|arg| arg.as_expression())
            .and_then(extract_config_object_expression),
        _ => None,
    }
}

fn normalize_static_dir_entry(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.starts_with("../")
        || trimmed.contains("/../")
        || trimmed.starts_with("//")
        || Path::new(trimmed).is_absolute()
    {
        return None;
    }
    let normalized = trimmed
        .trim_start_matches("./")
        .trim_start_matches('/')
        .trim_end_matches('/')
        .to_string();
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

fn unwrap_expression<'a>(expression: &'a Expression<'a>) -> &'a Expression<'a> {
    match expression {
        Expression::ParenthesizedExpression(expr) => unwrap_expression(&expr.expression),
        Expression::TSAsExpression(expr) => unwrap_expression(&expr.expression),
        Expression::TSSatisfiesExpression(expr) => unwrap_expression(&expr.expression),
        Expression::TSTypeAssertion(expr) => unwrap_expression(&expr.expression),
        Expression::TSNonNullExpression(expr) => unwrap_expression(&expr.expression),
        _ => expression,
    }
}

fn property_name(key: &PropertyKey<'_>) -> Option<String> {
    match key {
        PropertyKey::StaticIdentifier(identifier) => Some(identifier.name.as_str().to_string()),
        PropertyKey::StaticStringLiteral(literal) | PropertyKey::StringLiteral(literal) => {
            literal.value.as_str().map(str::to_owned)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lxapp::framework::ProjectFramework;
    use tempfile::tempdir;

    fn write_file(root: &Path, relative: &str, content: &str) {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }

    fn make_project(root: &Path) -> Project {
        Project {
            root: root.to_path_buf(),
            kind: ProjectKind::LxApp,
            framework: ProjectFramework::Html,
            output_dir: root.join("dist"),
            pages: vec!["pages/home/index.html".to_string()],
            page_names: Vec::new(),
            logic_entry: Some("logic.js".to_string()),
            plugin_id: None,
            package_name: Some("demo".to_string()),
            version: "1.0.0".to_string(),
        }
    }

    fn build_options(dev_session: bool) -> BuildOptions {
        BuildOptions {
            dev_session,
            release: false,
            package: false,
            typecheck: false,
            progress: crate::lxapp::options::ProgressMode::Task,
            inputs_record: None,
            messages: None,
        }
    }

    #[test]
    fn write_root_manifest_rewrites_named_pages() {
        let temp = tempdir().unwrap();
        let mut project = make_project(temp.path());
        project.framework = ProjectFramework::React;
        project.pages = vec![
            "pages/home/index.tsx".to_string(),
            "pages/settings/index.tsx".to_string(),
        ];
        for page in ["home", "settings"] {
            write_file(
                temp.path(),
                &format!("pages/{page}/index.tsx"),
                "export default function Page() { return null; }",
            );
        }
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{
  "appId": "demo",
  "appName": "Demo",
  "version": "1.0.0",
  "minRuntime": "0.40.0",
  "tabBar": {
    "items": [
      { "page": "home", "label": "Home" }
    ]
  }
}"#,
        );
        fs::create_dir_all(&project.output_dir).unwrap();

        write_root_manifest(&project).unwrap();

        let manifest: Value = serde_json::from_str(
            &fs::read_to_string(project.output_dir.join("lxapp.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            manifest["pages"][0]["path"].as_str(),
            Some("pages/home/index.tsx")
        );
        assert_eq!(
            manifest["pages"][1]["path"].as_str(),
            Some("pages/settings/index.tsx")
        );
        assert_eq!(
            manifest["tabBar"]["items"][0]["page"].as_str(),
            Some("home")
        );
        assert!(manifest["tabBar"]["items"][0].get("pagePath").is_none());
        assert_eq!(manifest["minRuntime"].as_str(), Some("0.40.0"));
        assert!(manifest.get("renderer").is_none(), "WebView is the default");
    }

    #[test]
    fn write_root_manifest_names_the_gpu_renderer_its_pages_export() {
        let temp = tempdir().unwrap();
        let mut project = make_project(temp.path());
        project.pages = vec!["pages/home/index.tsx".to_string()];
        write_file(
            temp.path(),
            "pages/home/index.tsx",
            "export { render } from './view';",
        );
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{ "appId": "demo", "version": "1.0.0", "minRuntime": "0.40.0" }"#,
        );
        fs::create_dir_all(&project.output_dir).unwrap();

        write_root_manifest(&project).unwrap();

        let manifest: Value = serde_json::from_str(
            &fs::read_to_string(project.output_dir.join("lxapp.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(manifest["renderer"].as_str(), Some("gpu"));
        assert_eq!(
            manifest["pages"][0]["path"].as_str(),
            Some("pages/home/index.js")
        );
    }

    #[test]
    fn write_root_manifest_leaves_html_pages_on_the_default_renderer() {
        let temp = tempdir().unwrap();
        let project = make_project(temp.path());
        write_file(temp.path(), "pages/home/index.html", "<!doctype html>");
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{ "appId": "demo", "version": "1.0.0", "minRuntime": "0.40.0" }"#,
        );
        fs::create_dir_all(&project.output_dir).unwrap();

        write_root_manifest(&project).unwrap();

        let manifest: Value = serde_json::from_str(
            &fs::read_to_string(project.output_dir.join("lxapp.json")).unwrap(),
        )
        .unwrap();
        assert!(manifest.get("renderer").is_none());
        assert_eq!(
            manifest["pages"][0]["path"].as_str(),
            Some("pages/home/index.html")
        );
    }

    #[test]
    fn write_root_manifest_rejects_npm_newer_than_min_runtime() {
        let temp = tempdir().unwrap();
        let mut project = make_project(temp.path());
        project.framework = ProjectFramework::React;
        project.pages = vec!["pages/home/index.tsx".to_string()];
        write_file(
            temp.path(),
            "lxapp.json",
            r#"{ "appId": "demo", "minRuntime": "0.40.0" }"#,
        );
        write_file(
            temp.path(),
            "pages/home/index.tsx",
            "export default function Page() { return null; }",
        );
        write_file(
            temp.path(),
            "node_modules/@lingxia/webview/package.json",
            r#"{ "name": "@lingxia/webview", "version": "0.41.1" }"#,
        );
        fs::create_dir_all(&project.output_dir).unwrap();

        let err = write_root_manifest(&project).unwrap_err();
        assert!(
            err.to_string().contains("newer than lxapp.json minRuntime"),
            "{err}"
        );
    }

    #[test]
    fn a_host_bundled_plugin_is_local_to_the_lxapp_that_declares_it() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "lingxia.yaml",
            r#"
app:
  projectName: demo
  packageId: app.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [macos]
  controlAppId: home
surfaces:
  - lxapp: home
    role: main
    launch: true
macos: {}
resources:
  bundles:
    - type: lxapp
      appId: home
      path: home
    - type: lxplugin
      lxPluginId: com.example.account
      path: account
"#,
        );
        write_file(
            temp.path(),
            "home/lxapp.json",
            r#"{ "appId": "home", "version": "1.0.0", "pages": [], "plugins": { "account": { "lxPluginId": "com.example.account", "version": "^1.0.0" } } }"#,
        );
        write_file(
            temp.path(),
            "account/lxplugin.json",
            r#"{ "lxPluginId": "com.example.account", "version": "1.0.0" }"#,
        );
        write_file(
            temp.path(),
            "other/lxapp.json",
            r#"{ "appId": "other", "version": "1.0.0", "pages": [], "plugins": { "account": { "lxPluginId": "com.example.account", "version": "^1.0.0" } } }"#,
        );

        let home = load_local_plugin_overrides(&temp.path().join("home")).unwrap();
        assert_eq!(
            home.get("account"),
            Some(&dunce::canonicalize(temp.path().join("account")).unwrap())
        );
        // Not a bundle of this host: nothing is taken from source for it.
        assert!(
            load_local_plugin_overrides(&temp.path().join("other"))
                .unwrap()
                .is_empty()
        );

        // lxapp.config.ts names another checkout, which wins.
        write_file(
            temp.path(),
            "home/lxapp.config.ts",
            r#"export default { plugins: { account: "../fork" } };"#,
        );
        let home = load_local_plugin_overrides(&temp.path().join("home")).unwrap();
        assert_eq!(
            home.get("account"),
            Some(&temp.path().join("home").join("../fork"))
        );

        // A broken host config or manifest only warns: the nested lxapp still builds.
        fs::remove_file(temp.path().join("home/lxapp.config.ts")).unwrap();
        write_file(temp.path(), "home/lxapp.json", "{ not json");
        assert!(
            load_local_plugin_overrides(&temp.path().join("home"))
                .unwrap()
                .is_empty()
        );
        write_file(temp.path(), "lingxia.yaml", "app: [unclosed\n");
        assert!(
            load_local_plugin_overrides(&temp.path().join("other"))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn liuli_peer_range_is_checked_against_the_installed_view() {
        let temp = tempdir().unwrap();
        write_file(
            temp.path(),
            "node_modules/@lingxia/view/package.json",
            r#"{ "name": "@lingxia/view", "version": "0.41.1" }"#,
        );
        write_file(
            temp.path(),
            "node_modules/@liulidesign/core/package.json",
            r#"{ "name": "@liulidesign/core", "version": "0.2.0", "peerDependencies": { "@lingxia/view": ">=0.41.0 <0.42.0" } }"#,
        );
        assert!(liuli_peer_mismatches(temp.path()).is_empty());

        write_file(
            temp.path(),
            "node_modules/@liulidesign/charts/package.json",
            r#"{ "name": "@liulidesign/charts", "version": "0.1.0", "peerDependencies": { "@lingxia/view": ">=0.40.0 <0.41.0" } }"#,
        );
        let problems = liuli_peer_mismatches(temp.path());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains("@liulidesign/charts 0.1.0 needs @lingxia/view >=0.40.0 <0.41.0"),
            "{}",
            problems[0]
        );
    }

    #[test]
    fn a_built_manifest_checks_its_native_extensions() {
        let build = |manifest: &str| {
            let temp = tempdir().unwrap();
            let project = make_project(temp.path());
            write_file(temp.path(), "pages/home/index.html", "<!doctype html>");
            write_file(temp.path(), "lxapp.json", manifest);
            fs::create_dir_all(&project.output_dir).unwrap();
            write_root_manifest(&project).map_err(|err| err.to_string())
        };
        build(
            r#"{ "appId": "demo", "version": "1.0.0", "minRuntime": "0.40.0", "nativeExtensions": { "com.foo.scanner": "1.2" } }"#,
        )
        .unwrap();
        let err = build(
            r#"{ "appId": "demo", "version": "1.0.0", "minRuntime": "0.40.0", "nativeExtensions": { "com.foo.scanner": "1.2.beta" } }"#,
        )
        .unwrap_err();
        assert!(
            err.contains("nativeExtensions") && err.contains("1.2.beta"),
            "{err}"
        );
    }

    #[test]
    fn copy_static_assets_preserves_public_dir_in_dist() {
        let temp = tempdir().unwrap();
        let project = make_project(temp.path());
        write_file(
            temp.path(),
            "public/runtime-extra.js",
            "console.log('extra');",
        );

        copy_static_assets(&project, &build_options(false)).unwrap();

        assert!(project.output_dir.join("public/runtime-extra.js").exists());
        assert!(!project.output_dir.join("runtime-extra.js").exists());
    }

    #[test]
    fn copy_static_assets_preserves_assets_dir_in_dist_by_default() {
        let temp = tempdir().unwrap();
        let project = make_project(temp.path());
        write_file(temp.path(), "assets/logo.svg", "<svg />");

        copy_static_assets(&project, &build_options(false)).unwrap();

        assert!(project.output_dir.join("assets/logo.svg").exists());
    }

    #[test]
    fn copy_static_assets_respects_configured_static_dirs() {
        let temp = tempdir().unwrap();
        let project = make_project(temp.path());
        write_file(
            temp.path(),
            "lxapp.config.ts",
            r#"export default {
  staticDirs: ['view', 'assets']
};"#,
        );
        write_file(temp.path(), "public/home.png", "home");
        write_file(temp.path(), "view/info-panel.js", "console.log('info');");
        write_file(temp.path(), "assets/logo.svg", "<svg />");

        copy_static_assets(&project, &build_options(false)).unwrap();

        assert!(project.output_dir.join("public/home.png").exists());
        assert!(project.output_dir.join("view/info-panel.js").exists());
        assert!(project.output_dir.join("assets/logo.svg").exists());
    }

    #[test]
    fn copy_static_assets_copies_generated_html_native_client() {
        let temp = tempdir().unwrap();
        let project = make_project(temp.path());
        write_file(temp.path(), ".lingxia/native.js", "window.native = {};");

        copy_static_assets(&project, &build_options(false)).unwrap();

        let generated = fs::read_to_string(project.output_dir.join(".lingxia/native.js")).unwrap();
        assert_eq!(generated, "window.native = {};");
    }

    #[test]
    fn copy_static_assets_copies_generated_native_module() {
        let temp = tempdir().unwrap();
        let mut project = make_project(temp.path());
        project.framework = ProjectFramework::React;
        write_file(
            temp.path(),
            ".lingxia/native.view.ts",
            "export const native = {};",
        );

        copy_static_assets(&project, &build_options(false)).unwrap();

        assert!(!project.output_dir.join(".lingxia/native.view.ts").exists());
    }

    #[test]
    fn copy_static_assets_rejects_internal_lingxia_dir() {
        let temp = tempdir().unwrap();
        let project = make_project(temp.path());
        write_file(
            temp.path(),
            "lxapp.config.ts",
            r#"export default {
  staticDirs: ['.lingxia']
};"#,
        );

        let error = copy_static_assets(&project, &build_options(false))
            .unwrap_err()
            .to_string();
        assert!(error.contains(".lingxia is internal build state"));
    }

    #[test]
    fn copy_static_assets_rejects_internal_lingxia_child_dir() {
        let temp = tempdir().unwrap();
        let project = make_project(temp.path());
        write_file(temp.path(), ".lingxia/cache/file.txt", "private");
        write_file(
            temp.path(),
            "lxapp.config.ts",
            r#"export default {
  staticDirs: ['.lingxia/cache']
};"#,
        );

        let error = copy_static_assets(&project, &build_options(false))
            .unwrap_err()
            .to_string();
        assert!(error.contains(".lingxia is internal build state"));
    }

    #[test]
    fn copy_static_assets_errors_when_configured_dir_is_missing() {
        let temp = tempdir().unwrap();
        let project = make_project(temp.path());
        write_file(
            temp.path(),
            "lxapp.config.ts",
            r#"export default {
  staticDirs: ['assets']
};"#,
        );

        let error = copy_static_assets(&project, &build_options(false))
            .unwrap_err()
            .to_string();
        assert!(error.contains("Configured staticDirs entry does not exist"));
        assert!(error.contains("assets"));
    }

    #[test]
    fn copy_static_assets_includes_dev_static_dirs_only_for_dev_builds() {
        let temp = tempdir().unwrap();
        let project = make_project(temp.path());
        write_file(
            temp.path(),
            "lxapp.config.ts",
            r#"export default {
  devStaticDirs: ['mock']
};"#,
        );
        write_file(temp.path(), "mock/assets/test.png", "mock-image");

        copy_static_assets(&project, &build_options(false)).unwrap();
        assert!(!project.output_dir.join("mock/assets/test.png").exists());

        if project.output_dir.exists() {
            fs::remove_dir_all(&project.output_dir).unwrap();
        }
        copy_static_assets(&project, &build_options(true)).unwrap();
        assert!(project.output_dir.join("mock/assets/test.png").exists());
    }

    #[test]
    fn copy_static_assets_requires_dev_static_dirs_only_for_dev_builds() {
        let temp = tempdir().unwrap();
        let project = make_project(temp.path());
        write_file(
            temp.path(),
            "lxapp.config.ts",
            r#"export default {
  devStaticDirs: ['mock']
};"#,
        );

        copy_static_assets(&project, &build_options(false)).unwrap();
        let error = copy_static_assets(&project, &build_options(true))
            .unwrap_err()
            .to_string();
        assert!(error.contains("Configured devStaticDirs entry does not exist"));
        assert!(error.contains("mock"));
    }
}
