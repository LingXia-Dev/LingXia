//! Scenario files on disk: named ones under a project's `tests/scenarios/`,
//! and the file a `name[:variant]` or a path stands for.

use super::ScenarioFile;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// Where named scenarios live, relative to a project directory.
pub const SCENARIO_DIR: &str = "tests/scenarios";

/// A scenario file as written, and parsed.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub value: Value,
    pub file: ScenarioFile,
}

pub fn parse_text(path: &Path, text: &str) -> Result<Loaded, String> {
    let value: Value = serde_json::from_str(text).map_err(|err| {
        format!(
            "{} is not valid JSON (line {}, column {}): {err}",
            path.display(),
            err.line(),
            err.column()
        )
    })?;
    let file = super::parse_file(&value).map_err(|err| format!("{}: {err}", path.display()))?;
    Ok(Loaded { value, file })
}

pub fn read_file(path: &Path) -> Result<Loaded, String> {
    parse_text(path, &read_text(path)?)
}

pub fn read_text(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path)
        .map_err(|err| format!("cannot read scenario {}: {err}", path.display()))
}

/// The scenario directories of project directories, in order, each once.
pub fn roots(bases: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for base in bases {
        let root = base.join(SCENARIO_DIR);
        let key = root.canonicalize().unwrap_or_else(|_| root.clone());
        if !roots
            .iter()
            .any(|seen| seen.canonicalize().unwrap_or_else(|_| seen.clone()) == key)
        {
            roots.push(root);
        }
    }
    roots
}

/// One scenario file found under a root.
#[derive(Debug)]
pub struct Found {
    /// Relative path without `.json`, `/`-separated.
    pub name: String,
    pub path: PathBuf,
    pub file: Result<ScenarioFile, String>,
}

impl Found {
    /// What `use` takes for this file: `name` when it has shared rules,
    /// and `name:variant` per variant.
    pub fn usable(&self) -> Vec<String> {
        let Ok(file) = &self.file else {
            return vec![self.name.clone()];
        };
        file.usable_without_variant()
            .then(|| self.name.clone())
            .into_iter()
            .chain(
                file.variant_names()
                    .map(|variant| format!("{}:{variant}", self.name)),
            )
            .collect()
    }

    /// How a list of scenarios shows it to a program.
    pub fn to_json(&self) -> Value {
        // A name that is not UTF-8 has no JSON of its own.
        let path = self.path.to_string_lossy();
        match &self.file {
            Ok(file) => json!({
                "name": self.name,
                "path": path,
                "title": file.name,
                "entries": file.entries,
                "preview": file.preview(None),
                "description": file.description,
                "use": self.usable(),
                "variants": file.variants.iter().map(|(name, variant)| json!({
                    "name": name,
                    "description": variant.description,
                    "entries": variant.entries,
                    "preview": file.preview(Some(variant)),
                    "rules": variant.rules.len(),
                })).collect::<Vec<_>>(),
                "rules": file.rules.len(),
            }),
            Err(err) => json!({ "name": self.name, "path": path, "error": err }),
        }
    }
}

/// Every `*.json` under `roots`, by name; an earlier root shadows a later
/// one.
pub fn discover(roots: &[PathBuf]) -> Vec<Found> {
    let mut found: BTreeMap<String, Found> = BTreeMap::new();
    for root in roots {
        let mut files = Vec::new();
        walk(root, &mut files);
        for path in files {
            let Some(name) = scenario_name(root, &path) else {
                continue;
            };
            found.entry(name.clone()).or_insert_with(|| Found {
                file: read_file(&path).map(|loaded| loaded.file),
                name,
                path,
            });
        }
    }
    found.into_values().collect()
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if path.is_dir() {
            walk(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "json") {
            out.push(path);
        }
    }
}

fn scenario_name(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?.with_extension("");
    let parts: Vec<String> = relative
        .components()
        .map(|part| match part {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Option<_>>()?;
    Some(parts.join("/"))
}

/// What a `use` argument names.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub path: PathBuf,
    /// The name (or path, as given) the host logs it by.
    pub source: String,
    pub variant: Option<String>,
}

/// A scenario argument: a file that exists (optionally `file:variant`),
/// else `name[:variant]` under `roots`.
pub fn resolve(arg: &str, roots: &[PathBuf], cwd: &Path) -> Result<Target, String> {
    // An explicit path still wins. Pair it with an Inspector row only when
    // discovery would choose this exact file, including root precedence.
    let source = |path: &Path, fallback: &str| {
        let named = || {
            let canonical = path.canonicalize().ok()?;
            for root in roots {
                let Some(name) = root
                    .canonicalize()
                    .ok()
                    .and_then(|r| scenario_name(&r, &canonical))
                else {
                    continue;
                };
                if find(&name, None, roots)
                    .and_then(|t| t.path.canonicalize().ok())
                    .as_ref()
                    == Some(&canonical)
                {
                    return Some(name);
                }
            }
            None
        };
        named().unwrap_or_else(|| fallback.to_owned())
    };
    let as_path = cwd.join(arg);
    if as_path.is_file() {
        return Ok(Target {
            source: source(&as_path, arg),
            path: as_path,
            variant: None,
        });
    }
    let (base, variant) = super::split_variant(arg);
    let variant = variant.map(str::to_string);
    let as_path = cwd.join(base);
    if variant.is_some() && as_path.is_file() {
        return Ok(Target {
            source: source(&as_path, base),
            path: as_path,
            variant,
        });
    }
    find(base, variant, roots)
        .ok_or_else(|| missing(arg, roots, "it is not a file, nor a name under"))
}

/// `name[:variant]` under `roots`; never a path.
pub fn resolve_name(arg: &str, roots: &[PathBuf]) -> Result<Target, String> {
    let (name, variant) = super::split_variant(arg);
    find(name, variant.map(str::to_string), roots)
        .ok_or_else(|| missing(arg, roots, "it is not a name under"))
}

fn find(name: &str, variant: Option<String>, roots: &[PathBuf]) -> Option<Target> {
    let name = name.replace('\\', "/");
    let name = name.strip_suffix(".json").unwrap_or(&name);
    let valid = !name.is_empty()
        && Path::new(name)
            .components()
            // As `discover` leaves them out.
            .all(|part| matches!(part, Component::Normal(name) if !name.to_string_lossy().starts_with('.')));
    if valid {
        for root in roots {
            let candidate = root.join(format!("{name}.json"));
            if candidate.is_file() {
                return Some(Target {
                    path: candidate,
                    source: name.to_string(),
                    variant,
                });
            }
        }
    }
    None
}

fn missing(arg: &str, roots: &[PathBuf], why: &str) -> String {
    let names: Vec<String> = discover(roots).iter().flat_map(Found::usable).collect();
    let looked = roots
        .iter()
        .map(|root| root.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let available = if names.is_empty() {
        "none".to_string()
    } else {
        names.join(", ")
    };
    format!("no scenario '{arg}': {why} {looked} (available: {available})")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn a_bad_scenario_file_names_where_it_broke() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("bad.json");
        std::fs::write(&file, "{\n  \"rules\": [,]\n}").unwrap();
        let err = read_file(&file).unwrap_err();
        assert!(err.contains("line 2"), "{err}");
        std::fs::write(&file, r#"{ "http": { "routes": [] } }"#).unwrap();
        let err = read_file(&file).unwrap_err();
        assert!(err.contains("unknown scenario field 'http'"), "{err}");
    }

    const WIFI: &str = r#"{
        "name": "Wi-Fi",
        "rules": [{ "http": "GET **/wifi/clients", "json": [] }],
        "variants": {
            "a": { "rules": [{ "http": "GET **/wifi/main", "json": { "ssid": "A" } }] },
            "b": { "description": "the B network", "rules": [{ "http": "GET **/wifi/main", "json": { "ssid": "B" } }] }
        }
    }"#;

    #[test]
    fn names_and_variants_resolve_against_the_roots_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let content = dir.path().join("app/tests/scenarios");
        let project = dir.path().join("tests/scenarios");
        write(
            &content.join("qoe/offline.json"),
            r#"{ "name": "content offline", "rules": [{ "http": "* **", "status": 503 }] }"#,
        );
        write(
            &project.join("qoe/offline.json"),
            r#"{ "name": "project offline", "rules": [{ "http": "* **", "status": 503 }] }"#,
        );
        write(&project.join("wifi.json"), WIFI);
        write(
            &project.join("only-variants.json"),
            r#"{ "variants": { "x": { "rules": [{ "http": "GET y", "status": 200 }] } } }"#,
        );
        write(&project.join("broken.json"), "{");
        write(&project.join(".hidden.json"), "{}");
        write(&project.join("notes.txt"), "x");
        let roots = vec![content.clone(), project.clone()];

        let found = discover(&roots);
        let names: Vec<&str> = found.iter().map(|found| found.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["broken", "only-variants", "qoe/offline", "wifi"]
        );
        // The content directory shadows the project root.
        assert_eq!(
            found[2].file.as_ref().unwrap().name.as_deref(),
            Some("content offline")
        );
        assert!(found[0].file.is_err());
        let usable: Vec<String> = found.iter().flat_map(Found::usable).collect();
        assert_eq!(
            usable,
            [
                "broken",
                "only-variants:x",
                "qoe/offline",
                "wifi",
                "wifi:a",
                "wifi:b"
            ]
        );

        let cwd = dir.path();
        let target = resolve("qoe/offline", &roots, cwd).unwrap();
        assert_eq!(target.path, content.join("qoe/offline.json"));
        assert_eq!(target.source, "qoe/offline");
        assert_eq!(target.variant, None);
        let target = resolve("wifi:b", &roots, cwd).unwrap();
        assert_eq!(target.path, project.join("wifi.json"));
        assert_eq!(
            (target.source.as_str(), target.variant.as_deref()),
            ("wifi", Some("b"))
        );
        // A path only takes the public name when it wins discovery.
        let target = resolve("tests/scenarios/wifi.json:a", &roots, cwd).unwrap();
        assert_eq!(target.path, cwd.join("tests/scenarios/wifi.json"));
        assert_eq!(target.source, "wifi");
        let shadowed = resolve("tests/scenarios/qoe/offline.json", &roots, cwd).unwrap();
        assert_eq!(shadowed.source, "tests/scenarios/qoe/offline.json");
        assert_eq!(target.variant.as_deref(), Some("a"));

        let err = resolve("qoe/online", &roots, cwd).unwrap_err();
        assert!(
            err.contains("available: broken, only-variants:x, qoe/offline, wifi, wifi:a, wifi:b"),
            "{err}"
        );
        assert!(resolve("../scenarios/wifi", &roots, &content).is_err());

        // A name alone never reaches a file outside the roots.
        assert_eq!(resolve_name("wifi:b", &roots).unwrap().source, "wifi");
        // `discover` lists no such file.
        std::fs::write(roots[0].join(".draft.json"), "{}").unwrap();
        for path in [
            ".draft",
            "tests/scenarios/wifi.json",
            "../scenarios/wifi",
            "/etc/x",
            "",
        ] {
            assert!(resolve_name(path, &roots).is_err(), "{path}");
        }
    }
}
