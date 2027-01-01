//! `lingxia ui patterns` and `lingxia ui scaffold`: whole GPU pages built from Liuli parts, embedded
//! in the CLI. A pattern is a directory of `templates/ui-patterns/`: `pattern.json`, the View
//! (`index.tsx`), the Logic (`index.ts`), its source messages (`messages.json`), a device spec
//! (`page.test.ts`) and a Node Logic test (`logic.test.mjs`). `__PAGE__` becomes the page name and
//! `__KEY__` its message prefix.

use anyhow::{Context, Result, bail};
use include_dir::{Dir, include_dir};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};

static PATTERNS: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/templates/ui-patterns");

/// Version of the `patterns --json` output; bump when its shape changes.
const JSON_SCHEMA: u64 = 1;

/// A pattern file and where it lands; `{page}` is the page name.
const FILES: [(&str, &str); 4] = [
    ("index.tsx", "pages/{page}/index.tsx"),
    ("index.ts", "pages/{page}/index.ts"),
    ("page.test.ts", "tests/pages/{page}.test.ts"),
    ("logic.test.mjs", "tests/logic/{page}.test.mjs"),
];

/// The source language a project without `languages` is given.
const DEFAULT_LANGUAGE: &str = "en";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    summary: String,
    /// npm packages the View imports beyond `@lingxia/*`.
    packages: Vec<String>,
    /// The Liuli parts it is built from, for `lingxia ui info`.
    parts: Vec<String>,
}

#[derive(Debug)]
pub(crate) struct Pattern {
    name: &'static str,
    manifest: Manifest,
    dir: &'static Dir<'static>,
}

impl Pattern {
    fn file(&self, name: &str) -> Result<&'static str> {
        self.dir
            .get_file(self.dir.path().join(name))
            .and_then(|file| file.contents_utf8())
            .with_context(|| format!("pattern {} has no {name}", self.name))
    }
}

pub(crate) fn patterns() -> Result<Vec<Pattern>> {
    let mut found = Vec::new();
    for dir in PATTERNS.dirs() {
        let name = dir
            .path()
            .file_name()
            .and_then(|name| name.to_str())
            .context("pattern directory name")?;
        let manifest = dir
            .get_file(dir.path().join("pattern.json"))
            .and_then(|file| file.contents_utf8())
            .with_context(|| format!("pattern {name} has no pattern.json"))?;
        let manifest: Manifest = serde_json::from_str(manifest)
            .with_context(|| format!("pattern {name}: pattern.json"))?;
        found.push(Pattern {
            name,
            manifest,
            dir,
        });
    }
    found.sort_by_key(|pattern| pattern.name);
    Ok(found)
}

/// `lingxia ui patterns`: `name<TAB>summary<TAB>parts`, or `--json`.
pub(crate) fn list(json: bool, out: &mut dyn Write) -> Result<i32> {
    let patterns = patterns()?;
    if json {
        let entries: Vec<Value> = patterns
            .iter()
            .map(|pattern| {
                json!({
                    "name": pattern.name,
                    "summary": pattern.manifest.summary,
                    "parts": pattern.manifest.parts,
                    "packages": pattern.manifest.packages,
                })
            })
            .collect();
        let body = json!({ "schema": JSON_SCHEMA, "patterns": entries });
        writeln!(out, "{}", serde_json::to_string_pretty(&body)?)?;
    } else {
        for pattern in &patterns {
            writeln!(
                out,
                "{}\t{}\t{}",
                pattern.name,
                pattern.manifest.summary,
                pattern.manifest.parts.join(", ")
            )?;
        }
    }
    Ok(0)
}

/// `order-history` -> `orderHistory`: a page's message prefix.
fn message_prefix(page: &str) -> String {
    let mut out = String::new();
    for (index, part) in page.split('-').enumerate() {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            if index == 0 {
                out.push(first);
            } else {
                out.push(first.to_ascii_uppercase());
            }
            out.extend(chars);
        }
    }
    out
}

/// Lowercase words joined by `-`, starting with a letter: a page directory, a message prefix and a
/// test id stem all at once.
fn valid_page_name(page: &str) -> bool {
    page.starts_with(|c: char| c.is_ascii_lowercase())
        && page.split('-').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

fn substitute(text: &str, page: &str, prefix: &str) -> String {
    text.replace("__PAGE__", page).replace("__KEY__", prefix)
}

/// The lxapp a scaffold writes into: the nearest `lxapp.json` at or above `cwd`, or a host project's
/// `lxapp/`.
fn lxapp_root(cwd: &Path) -> Option<PathBuf> {
    cwd.ancestors().find_map(|dir| {
        [dir.to_path_buf(), dir.join("lxapp")]
            .into_iter()
            .find(|candidate| candidate.join("lxapp.json").is_file())
    })
}

fn read_json(path: &Path) -> Result<Value> {
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("{} is not JSON", path.display()))
}

fn write_json(path: &Path, value: &Value) -> Result<()> {
    std::fs::write(path, format!("{}\n", serde_json::to_string_pretty(value)?))
        .with_context(|| format!("write {}", path.display()))
}

/// Everything a scaffold will write, worked out before the first write so a refusal leaves the
/// project as it was.
struct Plan {
    root: PathBuf,
    files: Vec<(PathBuf, String)>,
    manifest: Value,
    /// The source catalogue's path and its content with the page's keys added.
    source: (PathBuf, Value),
    /// Declared languages besides the source: their catalogues now lack the page's keys.
    translations: Vec<String>,
    declared_source: bool,
    package: Option<(PathBuf, Value)>,
    added_packages: Vec<String>,
}

fn plan(cwd: &Path, pattern: &Pattern, page: &str) -> Result<Plan> {
    if !valid_page_name(page) {
        bail!(
            "page name \"{page}\": use lowercase words joined by '-', starting with a letter (order-history)"
        );
    }
    let Some(root) = lxapp_root(cwd) else {
        bail!(
            "no lxapp.json at or above {}: run this inside an lxapp",
            cwd.display()
        );
    };
    let manifest_path = root.join("lxapp.json");
    let mut manifest = read_json(&manifest_path)?;
    if let Some(framework) = manifest.get("framework").and_then(Value::as_str)
        && !framework.eq_ignore_ascii_case("gpu")
    {
        bail!(
            "lxapp.json has \"framework\": \"{framework}\"; patterns are GPU View pages, and every page of an lxapp is one kind"
        );
    }
    if manifest.get("logic") == Some(&Value::Bool(false)) {
        bail!("lxapp.json has \"logic\": false; a pattern's page has Logic");
    }
    // Pages are found under pages/, so the directory is the page.
    if root.join("pages").join(page).exists() {
        bail!("pages/{page} already exists");
    }

    let prefix = message_prefix(page);
    let mut files = Vec::new();
    for (from, to) in FILES {
        let path = root.join(to.replace("{page}", page));
        if path.exists() {
            bail!("{} already exists", path.display());
        }
        files.push((path, substitute(pattern.file(from)?, page, &prefix)));
    }

    let messages: Map<String, Value> =
        serde_json::from_str(&substitute(pattern.file("messages.json")?, page, &prefix))
            .with_context(|| format!("pattern {}: messages.json", pattern.name))?;
    let mut declared_source = false;
    let languages: Vec<String> = match manifest.get("languages").and_then(Value::as_array) {
        Some(tags) if !tags.is_empty() => tags
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        _ => {
            declared_source = true;
            manifest["languages"] = json!([DEFAULT_LANGUAGE]);
            vec![DEFAULT_LANGUAGE.to_string()]
        }
    };
    let source_path = root.join("i18n").join(format!("{}.json", languages[0]));
    let mut source = if source_path.is_file() {
        read_json(&source_path)?
    } else {
        json!({})
    };
    let entries = source
        .as_object_mut()
        .with_context(|| format!("{} is not a JSON object", source_path.display()))?;
    let taken: Vec<&String> = messages
        .keys()
        .filter(|key| entries.contains_key(*key))
        .collect();
    if !taken.is_empty() {
        bail!(
            "{} already has {}: pick another page name",
            source_path.display(),
            taken
                .iter()
                .map(|key| key.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    entries.extend(messages);

    let package_path = root.join("package.json");
    let mut package = None;
    let mut added_packages = Vec::new();
    if package_path.is_file() {
        let mut json = read_json(&package_path)?;
        let have = super::ui::direct_dependencies(&json);
        for name in &pattern.manifest.packages {
            if !have.contains(name) {
                added_packages.push(name.clone());
            }
        }
        if !added_packages.is_empty() {
            let dependencies = json
                .as_object_mut()
                .context("package.json is not a JSON object")?
                .entry("dependencies")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .context("package.json \"dependencies\" is not an object")?;
            for name in &added_packages {
                dependencies.insert(name.clone(), json!(crate::versions::liuli_range()));
            }
            package = Some((package_path, json));
        }
    }

    Ok(Plan {
        root,
        files,
        manifest,
        source: (source_path, source),
        translations: languages[1..].to_vec(),
        declared_source,
        package,
        added_packages,
    })
}

/// `lingxia ui scaffold <pattern> <page>`: writes the page and prints each path it wrote or changed.
pub(crate) fn scaffold(
    cwd: &Path,
    pattern: &str,
    page: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<i32> {
    let all = patterns()?;
    let Some(found) = all.iter().find(|candidate| candidate.name == pattern) else {
        let names: Vec<&str> = all.iter().map(|candidate| candidate.name).collect();
        bail!(
            "no pattern \"{pattern}\"; `lingxia ui patterns` lists them: {}",
            names.join(", ")
        );
    };
    let plan = plan(cwd, found, page)?;
    let shown = |path: &Path| {
        path.strip_prefix(&plan.root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    };
    for (path, text) in &plan.files {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, text).with_context(|| format!("write {}", path.display()))?;
        writeln!(out, "{}", shown(path))?;
    }
    let (source_path, source) = &plan.source;
    std::fs::create_dir_all(source_path.parent().unwrap_or(&plan.root))?;
    write_json(source_path, source)?;
    writeln!(out, "{}", shown(source_path))?;
    if plan.declared_source {
        write_json(&plan.root.join("lxapp.json"), &plan.manifest)?;
        writeln!(out, "lxapp.json")?;
    }
    if let Some((path, json)) = &plan.package {
        write_json(path, json)?;
        writeln!(out, "package.json")?;
    }

    if plan.declared_source {
        writeln!(
            err,
            "lxapp.json declared no languages: \"{DEFAULT_LANGUAGE}\" is now its source language"
        )?;
    }
    for tag in &plan.translations {
        writeln!(
            err,
            "i18n/{tag}.json: translate the new {} keys (`lingxia check` lists them)",
            message_prefix(page)
        )?;
    }
    if !plan.added_packages.is_empty() {
        writeln!(
            err,
            "package.json: added {}; run {}",
            plan.added_packages.join(", "),
            crate::npm::install_line(&plan.root)
        )?;
    }
    writeln!(
        err,
        "Built from {}: `lingxia ui info <Part>` for each. Check with `lingxia check` and `npm test`; open it with `lxdev app nav go {page}`.",
        found.manifest.parts.join(", ")
    )?;
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// A GPU lxapp as `lingxia new` writes it, with an `en` source and a `de` translation.
    fn lxapp() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let r = root.path();
        write(
            &r.join("lxapp.json"),
            r#"{
  "appId": "demo",
  "appName": "Demo",
  "version": "0.0.1",
  "minRuntime": "0.41.0",
  "languages": ["en", "de"]
}
"#,
        );
        write(&r.join("pages/home/index.tsx"), "");
        write(
            &r.join("i18n/en.json"),
            r#"{ "home.title": { "defaultMessage": "Home", "description": "Title." } }"#,
        );
        write(
            &r.join("i18n/de.json"),
            r#"{ "home.title": { "defaultMessage": "Start" } }"#,
        );
        write(
            &r.join("package.json"),
            r#"{ "name": "demo", "dependencies": { "@lingxia/view": "~0.41.0", "@liulidesign/core": "~0.2.0" } }"#,
        );
        root
    }

    fn run(cwd: &Path, pattern: &str, page: &str) -> (Result<i32>, String, String) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let result = scaffold(cwd, pattern, page, &mut out, &mut err);
        (
            result,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    /// Every file under `dir`, with its content.
    fn snapshot(dir: &Path) -> Vec<(PathBuf, String)> {
        let mut found = Vec::new();
        let mut pending = vec![dir.to_path_buf()];
        while let Some(next) = pending.pop() {
            for entry in fs::read_dir(next).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    let text = fs::read_to_string(&path).unwrap();
                    found.push((path, text));
                }
            }
        }
        found.sort();
        found
    }

    /// The keys a source passes to `t('…')` or `lx.app.t('…')` as literals.
    fn keys_named(source: &str) -> Vec<String> {
        source
            .match_indices("t('")
            .filter(|(at, _)| {
                !source[..*at]
                    .ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$')
            })
            .filter_map(|(at, _)| source[at + 3..].split('\'').next())
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn every_pattern_is_whole_and_built_from_liuli() {
        let all = patterns().unwrap();
        assert!(all.len() >= 6, "{} patterns", all.len());
        for pattern in &all {
            let view = pattern.file("index.tsx").unwrap();
            assert!(view.contains("@liulidesign/core/"), "{}", pattern.name);
            assert!(view.contains("export function render"), "{}", pattern.name);
            for (file, _) in FILES {
                pattern.file(file).unwrap();
            }
            let messages: Map<String, Value> =
                serde_json::from_str(pattern.file("messages.json").unwrap()).unwrap();
            for (key, entry) in &messages {
                assert!(key.starts_with("__KEY__."), "{}: {key}", pattern.name);
                assert!(
                    entry.get("description").is_some(),
                    "{}: {key}",
                    pattern.name
                );
            }
            for key in keys_named(view)
                .into_iter()
                .chain(keys_named(pattern.file("index.ts").unwrap()))
            {
                assert!(
                    messages.contains_key(&key),
                    "{}: {key} is not in messages.json",
                    pattern.name
                );
            }
            for part in &pattern.manifest.parts {
                assert!(
                    view.contains(&format!("<{part}")),
                    "{}: {part} is not used",
                    pattern.name
                );
            }
        }
    }

    #[test]
    fn patterns_lists_each_by_name_and_summary() {
        let mut out = Vec::new();
        assert_eq!(list(false, &mut out).unwrap(), 0);
        let text = String::from_utf8(out).unwrap();
        for name in [
            "settings",
            "sign-in",
            "dashboard",
            "list-detail",
            "chat",
            "table-explorer",
        ] {
            assert!(
                text.lines()
                    .any(|line| line.starts_with(&format!("{name}\t"))),
                "{text}"
            );
        }
        let mut out = Vec::new();
        list(true, &mut out).unwrap();
        let json: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(json["schema"], JSON_SCHEMA);
        assert_eq!(
            json["patterns"].as_array().unwrap().len(),
            patterns().unwrap().len()
        );
    }

    #[test]
    fn a_scaffold_writes_the_page_its_keys_and_its_tests() {
        let app = lxapp();
        let r = app.path();
        let (result, out, err) = run(&r.join("pages"), "settings", "account-settings");
        assert_eq!(result.unwrap(), 0, "{err}");
        for path in [
            "pages/account-settings/index.tsx",
            "pages/account-settings/index.ts",
            "tests/pages/account-settings.test.ts",
            "tests/logic/account-settings.test.mjs",
        ] {
            let text = fs::read_to_string(r.join(path)).unwrap();
            assert!(
                !text.contains("__PAGE__") && !text.contains("__KEY__"),
                "{path}"
            );
            assert!(out.lines().any(|line| line == path), "{out}");
        }
        let view = fs::read_to_string(r.join("pages/account-settings/index.tsx")).unwrap();
        assert!(view.contains("t('accountSettings."), "{view}");
        assert!(view.contains("account-settings-"), "{view}");

        // The page is found under pages/; a manifest with its languages is left alone.
        assert!(!out.lines().any(|line| line == "lxapp.json"), "{out}");

        // Keys join the source catalogue after its own; the translation is left to translate.
        let source = fs::read_to_string(r.join("i18n/en.json")).unwrap();
        let json: Value = serde_json::from_str(&source).unwrap();
        for key in keys_named(&view) {
            assert!(json.get(&key).is_some(), "{key}");
        }
        assert!(source.find("home.title").unwrap() < source.find("accountSettings.").unwrap());
        assert!(
            !fs::read_to_string(r.join("i18n/de.json"))
                .unwrap()
                .contains("accountSettings")
        );
        assert!(err.contains("i18n/de.json: translate"), "{err}");
        // Liuli core is already a dependency.
        assert!(!out.contains("package.json"), "{out}");
    }

    #[test]
    fn a_pattern_needing_charts_adds_the_dependency() {
        let app = lxapp();
        let (result, out, err) = run(app.path(), "dashboard", "sales");
        assert_eq!(result.unwrap(), 0, "{err}");
        let package = read_json(&app.path().join("package.json")).unwrap();
        assert_eq!(
            package["dependencies"]["@liulidesign/charts"],
            crate::versions::liuli_range().as_str()
        );
        assert!(out.lines().any(|line| line == "package.json"), "{out}");
        assert!(err.contains("run npm install"), "{err}");
    }

    #[test]
    fn a_project_without_languages_gets_a_source_catalogue() {
        let root = tempfile::tempdir().unwrap();
        write(&root.path().join("lxapp.json"), r#"{ "appId": "demo" }"#);
        let (result, _, err) = run(root.path(), "sign-in", "login");
        assert_eq!(result.unwrap(), 0, "{err}");
        let manifest = read_json(&root.path().join("lxapp.json")).unwrap();
        assert_eq!(manifest["languages"], json!(["en"]));
        let source = read_json(&root.path().join("i18n/en.json")).unwrap();
        assert!(source.get("login.title").is_some(), "{source}");
        assert!(err.contains("\"en\" is now its source language"), "{err}");
    }

    #[test]
    fn a_refused_scaffold_writes_nothing() {
        let app = lxapp();
        let r = app.path();
        let before = snapshot(r);
        // A page by that name, a key the catalogue already has, a name that is no page name, a
        // pattern that does not exist.
        let cases = [
            ("settings", "home", "pages/home already exists"),
            ("settings", "Settings", "lowercase words"),
            ("settings", "2fa", "lowercase words"),
            ("nope", "nope", "no pattern \"nope\""),
        ];
        for (pattern, page, expected) in cases {
            let (result, out, _) = run(r, pattern, page);
            let error = format!("{:#}", result.unwrap_err());
            assert!(error.contains(expected), "{error}");
            assert!(out.is_empty(), "{out}");
            assert_eq!(snapshot(r), before, "{pattern} {page}");
        }
        write(
            &r.join("i18n/en.json"),
            r#"{ "chat.title": { "defaultMessage": "Chat", "description": "Title." } }"#,
        );
        let before = snapshot(r);
        let error = format!("{:#}", run(r, "chat", "chat").0.unwrap_err());
        assert!(error.contains("already has chat.title"), "{error}");
        assert_eq!(snapshot(r), before);
        write(&r.join("tests/pages/inbox.test.ts"), "// mine\n");
        let before = snapshot(r);
        let error = format!("{:#}", run(r, "chat", "inbox").0.unwrap_err());
        assert!(error.contains("inbox.test.ts already exists"), "{error}");
        assert_eq!(snapshot(r), before);
    }

    #[test]
    fn a_webview_or_logicless_lxapp_is_refused() {
        for (field, expected) in [
            (r#""framework": "react","#, "\"framework\": \"react\""),
            (r#""logic": false,"#, "\"logic\": false"),
        ] {
            let root = tempfile::tempdir().unwrap();
            write(
                &root.path().join("lxapp.json"),
                &format!(r#"{{ {field} "appId": "demo" }}"#),
            );
            let error = format!("{:#}", run(root.path(), "settings", "prefs").0.unwrap_err());
            assert!(error.contains(expected), "{error}");
        }
    }

    #[test]
    fn a_host_project_scaffolds_into_its_lxapp() {
        let host = tempfile::tempdir().unwrap();
        write(&host.path().join("lingxia.yaml"), "app: {}\n");
        write(
            &host.path().join("lxapp/lxapp.json"),
            r#"{ "appId": "demo", "languages": ["en"] }"#,
        );
        let (result, _, err) = run(host.path(), "chat", "support");
        assert_eq!(result.unwrap(), 0, "{err}");
        assert!(host.path().join("lxapp/pages/support/index.tsx").is_file());
    }

    #[test]
    fn page_names_become_message_prefixes() {
        assert_eq!(message_prefix("settings"), "settings");
        assert_eq!(message_prefix("order-history"), "orderHistory");
        assert_eq!(message_prefix("step-2-review"), "step2Review");
        assert!(valid_page_name("order-history") && valid_page_name("v2"));
        for bad in ["", "-a", "a-", "a--b", "A", "a_b", "1a", "a/b"] {
            assert!(!valid_page_name(bad), "{bad}");
        }
    }
}
