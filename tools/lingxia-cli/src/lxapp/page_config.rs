//! A page's configuration lives in its View: `export const config = { … }` in `index.tsx` (a GPU
//! or React page), or `<meta name="lingxia:…">` tags in `index.html`. The build writes it as
//! `<page>.json` beside the built page, which the runtime reads before Logic runs to draw the
//! first frame's chrome. This module is the only reader of the source form.

use anyhow::{Result, anyhow, bail};
use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Declaration, Expression, ModuleExportName, ObjectPropertyKind, PropertyKind, Statement, TSType,
};
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType};
use serde_json::{Map, Value};
use std::fs;
use std::path::Path;

const FIELDS: &str = "navigationBar, title, orientation, appearance, maxTextScale or pullToRefresh";

/// One page's config as the runtime reads it, and the View file it came from.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PageConfig {
    /// The View file, relative to the lxapp: `pages/home/index.tsx`.
    pub file: String,
    pub fields: Map<String, Value>,
}

impl PageConfig {
    pub(crate) fn title(&self) -> Option<&Value> {
        self.fields.get("title")
    }

    /// The catalogue key of a `{ message }` title.
    pub(crate) fn title_message(&self) -> Option<&str> {
        self.title()?.get("message")?.as_str()
    }

    pub(crate) fn orientation(&self) -> Option<&str> {
        self.fields.get("orientation")?.as_str()
    }

    pub(crate) fn pull_to_refresh(&self) -> bool {
        self.fields.get("pullToRefresh") == Some(&Value::Bool(true))
    }
}

/// The View file of `page` (a page path with or without its extension), relative to `root`.
fn view_file(root: &Path, page: &str) -> Option<String> {
    let page = page.replace('\\', "/");
    if matches!(
        Path::new(&page).extension().and_then(|ext| ext.to_str()),
        Some("tsx" | "jsx" | "html")
    ) {
        return root.join(&page).is_file().then_some(page);
    }
    let base = crate::lxapp::framework::page_base(&page);
    ["tsx", "jsx", "html"]
        .iter()
        .map(|ext| format!("{base}.{ext}"))
        .find(|candidate| root.join(candidate).is_file())
}

/// The config `page`'s View declares, or `None` for a page without one.
pub(crate) fn read(root: &Path, page: &str) -> Result<Option<PageConfig>> {
    let Some(file) = view_file(root, page) else {
        return Ok(None);
    };
    let source =
        fs::read_to_string(root.join(&file)).map_err(|error| anyhow!("{file}: {error}"))?;
    let fields = if file.ends_with(".html") {
        from_html(&file, &source)?
    } else {
        from_module(root, &file, &source)?
    };
    Ok(fields.map(|fields| PageConfig { file, fields }))
}

/// Write each page's config as `<page>.json` in `output`, and remove one a page no longer has.
/// `logic` is whether the lxapp runs Logic: a page without it cannot refresh.
pub(crate) fn write(root: &Path, output: &Path, pages: &[String], logic: bool) -> Result<()> {
    let mut problems = Vec::new();
    for page in pages {
        let target = output.join(format!("{}.json", crate::lxapp::framework::page_base(page)));
        match read(root, page) {
            Ok(Some(config)) if config.pull_to_refresh() && !logic => problems.push(format!(
                "{}: config.pullToRefresh: the lxapp sets \"logic\": false, so no onRefresh can run",
                config.file
            )),
            Ok(Some(config)) => {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&target, serde_json::to_vec(&config.fields)?)?;
            }
            Ok(None) => {
                if target.is_file() {
                    fs::remove_file(&target)?;
                }
            }
            Err(error) => problems.push(format!("{error:#}")),
        }
    }
    if !problems.is_empty() {
        bail!("{}", problems.join("\n"));
    }
    Ok(())
}

/// Whether the lxapp (or lxplugin) at `root` runs Logic: its manifest does not say `"logic": false`.
pub(crate) fn logic_enabled(root: &Path) -> bool {
    ["lxapp.json", "lxplugin.json"]
        .iter()
        .find_map(|name| fs::read_to_string(root.join(name)).ok())
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .is_none_or(|manifest| manifest.get("logic") != Some(&Value::Bool(false)))
}

/// A `<page>.json` beside a page's View is the old hand-written config, which nothing reads.
pub(crate) fn reject_hand_written(root: &Path, pages: &[String]) -> Result<()> {
    for page in pages {
        let base = crate::lxapp::framework::page_base(page);
        let json = format!("{base}.json");
        if !root.join(&json).is_file() {
            continue;
        }
        let view = view_file(root, page).unwrap_or_else(|| format!("{base}.tsx"));
        let form = if view.ends_with(".html") {
            "a <meta name=\"lingxia:…\"> tag per field in its <head>"
        } else {
            "`export const config = { … } satisfies PageConfig` (PageConfig from '@lingxia/logic')"
        };
        bail!(
            "{json}: a page's config is written in its View now: {form} in {view}; delete {json}"
        );
    }
    Ok(())
}

fn line_at(source: &str, offset: u32) -> usize {
    source[..(offset as usize).min(source.len())]
        .matches('\n')
        .count()
        + 1
}

fn from_module(root: &Path, file: &str, source: &str) -> Result<Option<Map<String, Value>>> {
    let path = root.join(file);
    let source_type =
        SourceType::from_path(&path).map_err(|_| anyhow!("{file}: unsupported file type"))?;
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source, source_type).parse();
    // A View that does not parse is reported by its own build, with a better message.
    if !parsed.diagnostics.is_empty() {
        return Ok(None);
    }
    let at = |offset: u32| format!("{file}:{}", line_at(source, offset));
    let shape =
        "write it `export const config = { … }`: the build reads the literal where it is exported";
    for statement in &parsed.program.body {
        let specifiers = match statement {
            Statement::ExportDeclaration(export) => {
                let Declaration::VariableDeclaration(variables) = &export.declaration else {
                    continue;
                };
                for declarator in &variables.declarations {
                    if !declarator
                        .id
                        .get_binding_identifiers()
                        .iter()
                        .any(|id| id.name.as_str() == "config")
                    {
                        continue;
                    }
                    if !variables.kind.is_const() || variables.declare {
                        bail!("{}: config: {shape}", at(declarator.span.start));
                    }
                    let Some(init) = &declarator.init else {
                        bail!("{}: config: {shape}", at(declarator.span.start));
                    };
                    return config_object(init, &at).map(Some);
                }
                continue;
            }
            Statement::ExportNamedDeclaration(export) if !export.export_kind.is_type() => {
                &export.specifiers
            }
            Statement::ExportFromDeclaration(export) if !export.export_kind.is_type() => {
                &export.specifiers
            }
            _ => continue,
        };
        for specifier in specifiers {
            let name = match &specifier.exported {
                ModuleExportName::IdentifierName(id) => id.name.as_str(),
                ModuleExportName::IdentifierReference(id) => id.name.as_str(),
                ModuleExportName::StringLiteral(literal) => literal.value.as_str(),
            };
            if name == "config" && !specifier.export_kind.is_type() {
                bail!("{}: config: {shape}", at(specifier.span.start));
            }
        }
    }
    Ok(None)
}

fn config_object(init: &Expression<'_>, at: &dyn Fn(u32) -> String) -> Result<Map<String, Value>> {
    let Expression::ObjectExpression(object) = unwrap(init, at)? else {
        bail!(
            "{}: config: must be an object literal, `{{ navigationBar: 'none', … }}`",
            at(init.span().start)
        );
    };
    let mut fields = Map::new();
    for property in &object.properties {
        let ObjectPropertyKind::ObjectProperty(property) = property else {
            bail!(
                "{}: config: a spread hides which fields are set; write each field",
                at(property.span().start)
            );
        };
        let key = static_key(property, at)?;
        let value = literal(&property.value, at)?;
        let value = field(&key, value)
            .map_err(|reason| anyhow!("{}: config.{key}: {reason}", at(property.span.start)))?;
        if fields.insert(key.clone(), value).is_some() {
            bail!("{}: config.{key}: set twice", at(property.span.start));
        }
    }
    Ok(fields)
}

fn static_key(
    property: &oxc_ast::ast::ObjectProperty<'_>,
    at: &dyn Fn(u32) -> String,
) -> Result<String> {
    if property.computed || property.method || property.kind != PropertyKind::Init {
        bail!(
            "{}: config: write each field as `name: value`",
            at(property.span.start)
        );
    }
    property
        .key
        .static_name()
        .map(|name| name.into_owned())
        .ok_or_else(|| {
            anyhow!(
                "{}: config: write each field as `name: value`",
                at(property.span.start)
            )
        })
}

/// `satisfies T`, `as const` and parentheses are syntax only; any other `as` changes nothing the
/// build could check, so it is refused.
fn unwrap<'a>(
    expression: &'a Expression<'a>,
    at: &dyn Fn(u32) -> String,
) -> Result<&'a Expression<'a>> {
    match expression {
        Expression::ParenthesizedExpression(inner) => unwrap(&inner.expression, at),
        Expression::TSSatisfiesExpression(inner) => unwrap(&inner.expression, at),
        Expression::TSAsExpression(inner) => match &inner.type_annotation {
            TSType::TSTypeReference(reference) if reference.type_name.is_const() => {
                unwrap(&inner.expression, at)
            }
            _ => bail!(
                "{}: config: only `satisfies` and `as const` may follow a value",
                at(inner.span.start)
            ),
        },
        _ => Ok(expression),
    }
}

/// A literal as JSON: strings, numbers, booleans and objects of them.
fn literal(expression: &Expression<'_>, at: &dyn Fn(u32) -> String) -> Result<Value> {
    let expression = unwrap(expression, at)?;
    let refuse = || {
        anyhow!(
            "{}: config: write a literal value; the build reads it without running the page",
            at(expression.span().start)
        )
    };
    Ok(match expression {
        Expression::StringLiteral(literal) => Value::String(literal.value.as_str().to_owned()),
        Expression::TemplateLiteral(template) if template.expressions.is_empty() => {
            let cooked = template
                .quasis
                .first()
                .and_then(|quasi| quasi.value.cooked.as_ref())
                .ok_or_else(refuse)?;
            Value::String(cooked.as_str().to_owned())
        }
        Expression::NumericLiteral(number) => serde_json::Number::from_f64(number.value)
            .map(Value::Number)
            .ok_or_else(refuse)?,
        Expression::BooleanLiteral(boolean) => Value::Bool(boolean.value),
        Expression::ObjectExpression(object) => {
            let mut map = Map::new();
            for property in &object.properties {
                let ObjectPropertyKind::ObjectProperty(property) = property else {
                    return Err(refuse());
                };
                let key = static_key(property, at)?;
                map.insert(key, literal(&property.value, at)?);
            }
            Value::Object(map)
        }
        _ => return Err(refuse()),
    })
}

/// A field's value checked against what the runtime reads.
fn field(key: &str, value: Value) -> std::result::Result<Value, String> {
    match key {
        "navigationBar" => one_of(&value, &["native", "none"])?,
        "orientation" => one_of(&value, &["portrait", "landscape", "auto"])?,
        "appearance" => one_of(&value, &["light", "dark"])?,
        "title" => {
            let message = value
                .as_object()
                .filter(|object| object.len() == 1)
                .and_then(|object| object.get("message")?.as_str())
                .is_some_and(|key| !key.trim().is_empty());
            if !value.is_string() && !message {
                return Err("expected a string, or { message: 'catalogue.key' }".into());
            }
        }
        "maxTextScale" => {
            if !value.as_f64().is_some_and(|max| (1.0..=3.0).contains(&max)) {
                return Err("must be a number between 1.0 and 3.0".into());
            }
        }
        "pullToRefresh" => {
            if !value.is_boolean() {
                return Err("expected true or false".into());
            }
        }
        _ => return Err(format!("unknown field; a page config sets {FIELDS}")),
    }
    Ok(value)
}

fn one_of(value: &Value, allowed: &[&str]) -> std::result::Result<(), String> {
    if value.as_str().is_some_and(|text| allowed.contains(&text)) {
        return Ok(());
    }
    let names: Vec<String> = allowed.iter().map(|item| format!("'{item}'")).collect();
    Err(format!("expected {}, not {value}", names.join(" or ")))
}

/// `<meta name="lingxia:<field>" content="…">` in an HTML page; the field names are kebab-case.
fn from_html(file: &str, source: &str) -> Result<Option<Map<String, Value>>> {
    let mut fields = Map::new();
    let lower = source.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find("<meta") {
        let start = from + found;
        let end = lower[start..]
            .find('>')
            .map_or(source.len(), |end| start + end);
        from = end;
        let attrs = attributes(&source[start + 5..end]);
        let Some(name) = attrs
            .iter()
            .find(|(name, _)| name == "name")
            .map(|(_, value)| value.as_str())
        else {
            continue;
        };
        let Some(meta) = name.strip_prefix("lingxia:") else {
            continue;
        };
        let at = format!("{file}:{}", line_at(source, start as u32));
        let content = attrs
            .iter()
            .find(|(name, _)| name == "content")
            .map(|(_, value)| value.clone())
            .ok_or_else(|| anyhow!("{at}: <meta name=\"{name}\"> needs a content"))?;
        let (key, value) = match meta {
            "navigation-bar" => ("navigationBar", Value::String(content)),
            "title" => ("title", Value::String(content)),
            "title-message" => ("title", serde_json::json!({ "message": content })),
            "orientation" => ("orientation", Value::String(content)),
            "appearance" => ("appearance", Value::String(content)),
            "max-text-scale" => (
                "maxTextScale",
                content
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .and_then(serde_json::Number::from_f64)
                    .map_or(Value::String(content), Value::Number),
            ),
            "pull-to-refresh" => {
                let flag = match content.trim() {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => None,
                };
                (
                    "pullToRefresh",
                    flag.map_or(Value::String(content), Value::Bool),
                )
            }
            _ => bail!(
                "{at}: <meta name=\"{name}\">: unknown; a page sets lingxia:navigation-bar, \
                 lingxia:title (or lingxia:title-message), lingxia:orientation, \
                 lingxia:appearance, lingxia:max-text-scale or lingxia:pull-to-refresh"
            ),
        };
        let value = field(key, value).map_err(|reason| anyhow!("{at}: {name}: {reason}"))?;
        if fields.insert(key.to_owned(), value).is_some() {
            bail!("{at}: {name}: the page's {key} is set twice");
        }
    }
    Ok((!fields.is_empty()).then_some(fields))
}

/// A tag's attributes, names lower-cased, values unquoted.
fn attributes(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut rest = text.trim_start_matches('/');
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        if rest.is_empty() {
            return found;
        }
        let name_end = rest
            .find(|c: char| c.is_whitespace() || c == '=' || c == '/')
            .unwrap_or(rest.len());
        let name = rest[..name_end].to_ascii_lowercase();
        rest = rest[name_end..].trim_start();
        let Some(after) = rest.strip_prefix('=') else {
            found.push((name, String::new()));
            continue;
        };
        let after = after.trim_start();
        let (value, tail) = match after.chars().next() {
            Some(quote @ ('"' | '\'')) => {
                let body = &after[1..];
                let close = body.find(quote).unwrap_or(body.len());
                (&body[..close], body.get(close + 1..).unwrap_or(""))
            }
            _ => {
                let close = after
                    .find(|c: char| c.is_whitespace())
                    .unwrap_or(after.len());
                (&after[..close], &after[close..])
            }
        };
        found.push((name, value.to_owned()));
        rest = tail;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(file: &str, source: &str) -> (tempfile::TempDir, Result<Option<PageConfig>>) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, source).unwrap();
        let read = read(dir.path(), file);
        (dir, read)
    }

    #[test]
    fn a_view_exports_its_config_as_a_literal() {
        let (_dir, config) = page(
            "pages/player/index.tsx",
            "import type { PageConfig } from '@lingxia/logic';\n\
             export const config = {\n  navigationBar: 'none',\n  title: { message: 'title.player' },\n  \
             orientation: 'landscape' as const,\n  maxTextScale: 1.3,\n  pullToRefresh: true,\n} satisfies PageConfig;\n\
             export function render() { return null; }\n",
        );
        let config = config.unwrap().unwrap();
        assert_eq!(config.file, "pages/player/index.tsx");
        assert_eq!(
            Value::Object(config.fields.clone()),
            serde_json::json!({
                "navigationBar": "none",
                "title": { "message": "title.player" },
                "orientation": "landscape",
                "maxTextScale": 1.3,
                "pullToRefresh": true,
            })
        );
        assert_eq!(config.title_message(), Some("title.player"));
        assert!(config.pull_to_refresh());
    }

    #[test]
    fn a_page_without_a_config_has_none() {
        let (_dir, config) = page("pages/home/index.tsx", "export function render() {}\n");
        assert!(config.unwrap().is_none());
        let (_dir, config) = page(
            "pages/home/index.html",
            "<html><head><title>x</title></head></html>",
        );
        assert!(config.unwrap().is_none());
    }

    #[test]
    fn anything_but_a_literal_names_the_file_line_and_field() {
        for (source, expect) in [
            (
                "const t = 'x';\nexport const config = { title: t };\n",
                "pages/a/index.tsx:2: config: write a literal value",
            ),
            (
                "export const config = {\n  navigationBar: 'custom',\n};\n",
                "pages/a/index.tsx:2: config.navigationBar: expected 'native' or 'none'",
            ),
            (
                "export const config = { pageOrientation: 'auto' };\n",
                "config.pageOrientation: unknown field",
            ),
            (
                "export let config = {};\n",
                "pages/a/index.tsx:1: config: write it `export const config",
            ),
            (
                "const config = {};\nexport { config };\n",
                "pages/a/index.tsx:2: config: write it `export const config",
            ),
            (
                "const base = {};\nexport const config = { ...base };\n",
                "config: a spread hides",
            ),
            (
                "export const config = { maxTextScale: 4 };\n",
                "config.maxTextScale: must be a number between 1.0 and 3.0",
            ),
            (
                "export const config = { title: 'x' } as PageConfig;\n",
                "only `satisfies` and `as const`",
            ),
            (
                "export const config = makeConfig();\n",
                "config: must be an object literal",
            ),
        ] {
            let (_dir, config) = page("pages/a/index.tsx", source);
            let error = format!("{:#}", config.unwrap_err());
            assert!(error.contains(expect), "{source}\n=> {error}");
        }
    }

    #[test]
    fn an_html_page_sets_its_config_with_lingxia_meta_tags() {
        let (_dir, config) = page(
            "pages/home/index.html",
            "<html><head>\n<meta charset=\"utf-8\">\n<meta name=\"color-scheme\" content=\"light dark\">\n\
             <meta name=\"lingxia:navigation-bar\" content=\"none\">\n\
             <META NAME='lingxia:title-message' CONTENT='title.home' />\n\
             <meta name=\"lingxia:max-text-scale\" content=\"1.5\">\n</head></html>",
        );
        assert_eq!(
            Value::Object(config.unwrap().unwrap().fields),
            serde_json::json!({
                "navigationBar": "none",
                "title": { "message": "title.home" },
                "maxTextScale": 1.5,
            })
        );
        let (_dir, config) = page(
            "pages/home/index.html",
            "<head>\n\n<meta name=\"lingxia:orientation\" content=\"sideways\"></head>",
        );
        let error = format!("{:#}", config.unwrap_err());
        assert!(
            error.starts_with("pages/home/index.html:3: lingxia:orientation: expected 'portrait'"),
            "{error}"
        );
    }

    #[test]
    fn the_build_writes_each_config_beside_its_page_and_drops_a_stale_one() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("app");
        let out = dir.path().join("dist");
        fs::create_dir_all(root.join("pages/a")).unwrap();
        fs::create_dir_all(root.join("pages/b")).unwrap();
        fs::write(
            root.join("pages/a/index.tsx"),
            "export const config = { title: 'A' };\nexport function render() {}\n",
        )
        .unwrap();
        fs::write(
            root.join("pages/b/index.tsx"),
            "export function render() {}\n",
        )
        .unwrap();
        fs::create_dir_all(out.join("pages/b")).unwrap();
        fs::write(out.join("pages/b/index.json"), "{}").unwrap();
        let pages = vec![
            "pages/a/index.tsx".to_owned(),
            "pages/b/index.tsx".to_owned(),
        ];
        write(&root, &out, &pages, true).unwrap();
        assert_eq!(
            fs::read_to_string(out.join("pages/a/index.json")).unwrap(),
            r#"{"title":"A"}"#
        );
        assert!(!out.join("pages/b/index.json").exists());

        fs::write(
            root.join("pages/a/index.tsx"),
            "export const config = { pullToRefresh: true };\nexport function render() {}\n",
        )
        .unwrap();
        let error = write(&root, &out, &pages, false).unwrap_err().to_string();
        assert!(error.contains("\"logic\": false"), "{error}");
    }

    #[test]
    fn a_hand_written_page_json_says_where_its_config_goes() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("pages/home")).unwrap();
        fs::write(dir.path().join("pages/home/index.tsx"), "").unwrap();
        fs::write(dir.path().join("pages/home/index.json"), "{}").unwrap();
        let error = reject_hand_written(dir.path(), &["pages/home/index.tsx".to_owned()])
            .unwrap_err()
            .to_string();
        assert!(error.contains("export const config"), "{error}");
        assert!(error.contains("delete pages/home/index.json"), "{error}");
    }
}
