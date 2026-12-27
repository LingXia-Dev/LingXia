//! `.lingxia/theme/tokens.css`: the lxapp theme's numeric scales as Tailwind tokens, for a WebView
//! page's Tailwind build and editor completion. GPU pages resolve the steps on the device;
//! colours stay roles everywhere.

use anyhow::{Context, Result, bail};
use lingxia_theme::Pack;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::{THEME_PATH, load_lxapp};

/// Where the build writes the tokens, relative to the lxapp.
pub const TOKENS_PATH: &str = ".lingxia/theme/tokens.css";

/// What the lxapp's theme makes of each color in each look, for a page built outside the CLI: a
/// unit test of `@lingxia/view`.
pub const LOOKS_PATH: &str = ".lingxia/theme/looks.json";

/// A design system's own names for steps: a type name → type step, a radius name → radius
/// step, a control size → spacing units.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Names {
    #[serde(default, rename = "type")]
    pub typography: BTreeMap<String, String>,
    #[serde(default)]
    pub radius: BTreeMap<String, String>,
    #[serde(default)]
    pub control_height: BTreeMap<String, f32>,
}

/// Writes the tokens of the lxapp at `root` from its `theme.json` (else the built-in theme) and
/// the names its design system gives the steps. Leaves an unchanged file alone, so a watcher
/// sees no edit.
pub fn write(root: &Path) -> Result<()> {
    write_changed(root).map(|_| ())
}

/// Like [`write`], returning whether `.lingxia/theme/tokens.css` actually changed on disk.
pub fn write_changed(root: &Path) -> Result<bool> {
    let theme = root.join(THEME_PATH);
    let theme = theme.is_file().then_some(theme);
    let pack = load_lxapp(theme.as_deref())?;
    let looks = root.join(LOOKS_PATH);
    if theme.is_some() {
        let text = serde_json::to_string(&super::looks(&pack))? + "\n";
        write_new(&looks, &text)?;
    } else if looks.is_file() {
        fs::remove_file(&looks).with_context(|| format!("remove {}", looks.display()))?;
    }
    let css = stylesheet(&pack, names_of(root)?.as_ref())?;
    write_new(&root.join(TOKENS_PATH), &css)
}

/// Writes `text` unless the file has it already; whether it wrote.
fn write_new(path: &Path, text: &str) -> Result<bool> {
    if fs::read_to_string(path).is_ok_and(|current| current == text) {
        return Ok(false);
    }
    fs::create_dir_all(path.parent().context("generated directory")?)?;
    fs::write(path, text).with_context(|| format!("write {}", path.display()))?;
    Ok(true)
}

/// The names the packages in the lxapp's package.json give the steps: each one that declares
/// `"lingxia": { "names": … }`.
fn names_of(root: &Path) -> Result<Option<Names>> {
    let manifest = root.join("package.json");
    let Ok(text) = fs::read_to_string(&manifest) else {
        return Ok(None);
    };
    let manifest: serde_json::Value = serde_json::from_str(&text)
        .with_context(|| format!("{} is not JSON", manifest.display()))?;
    let packages: std::collections::BTreeSet<&String> = ["dependencies", "devDependencies"]
        .iter()
        .filter_map(|key| manifest.get(key)?.as_object())
        .flat_map(|packages| packages.keys())
        .collect();
    let mut all: Option<Names> = None;
    let mut owners: BTreeMap<String, &String> = BTreeMap::new();
    for package in packages {
        let Some(file) = package_names(root, package) else {
            continue;
        };
        let names = load_names(&file).with_context(|| format!("the names of {package}"))?;
        let all = all.get_or_insert_default();
        let types = add(&mut all.typography, names.typography);
        let radii = add(&mut all.radius, names.radius);
        let heights = add(&mut all.control_height, names.control_height);
        for (kind, added) in [("text", types), ("radius", radii), ("control", heights)] {
            for (name, differs) in added {
                let key = format!("{kind}-{name}");
                match owners.get(&key) {
                    Some(other) if differs => bail!(
                        "{other} and {package} both name {key}, for different steps; an lxapp takes the names of one"
                    ),
                    Some(_) => {}
                    None => {
                        owners.insert(key, package);
                    }
                }
            }
        }
    }
    Ok(all)
}

/// Adds `names`, saying of each whether `all` had it with another value.
fn add<T: PartialEq>(
    all: &mut BTreeMap<String, T>,
    names: BTreeMap<String, T>,
) -> Vec<(String, bool)> {
    let mut added = Vec::new();
    for (name, value) in names {
        added.push((
            name.clone(),
            all.get(&name).is_some_and(|other| *other != value),
        ));
        all.entry(name).or_insert(value);
    }
    added
}

/// The names map of package `name`, found in the nearest node_modules above `dir`.
fn package_names(dir: &Path, name: &str) -> Option<PathBuf> {
    dir.ancestors().find_map(|ancestor| {
        let package = ancestor.join("node_modules").join(name);
        let manifest: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(package.join("package.json")).ok()?).ok()?;
        let names = manifest.get("lingxia")?.get("names")?.as_str()?;
        Some(package.join(names))
    })
}

pub fn load_names(path: &Path) -> Result<Names> {
    let text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("{} is not a names map", path.display()))
}

fn px(value: f32) -> String {
    format!("{}px", value)
}

pub fn stylesheet(pack: &Pack, names: Option<&Names>) -> Result<String> {
    let mut lines = vec![
        "/* Generated by LingXia from the lxapp's theme; do not edit. */".to_string(),
        "@theme {".to_string(),
        format!("  --spacing: {};", px(pack.space.unit)),
    ];
    for (step, size) in &pack.typography.scale {
        lines.push(format!("  --text-{step}: {};", px(*size)));
        if let Some(leading) = pack.typography.leading.get(step) {
            lines.push(format!("  --text-{step}--line-height: {};", px(*leading)));
        }
    }
    let radius = |step: &str| match step {
        "DEFAULT" => "--radius".to_string(),
        _ => format!("--radius-{step}"),
    };
    for (step, value) in &pack.shape.radius {
        lines.push(format!("  {}: {};", radius(step), px(*value)));
    }
    // A design system's names point at the steps, so they follow the theme wherever it resolves.
    if let Some(names) = names {
        let mut unknown = Vec::new();
        for (name, step) in &names.typography {
            if !pack.typography.scale.contains_key(step) {
                unknown.push(format!("type.{name}: no type step {step}"));
                continue;
            }
            lines.push(format!("  --text-{name}: var(--text-{step});"));
            lines.push(format!(
                "  --text-{name}--line-height: var(--text-{step}--line-height);"
            ));
        }
        for (name, step) in &names.radius {
            if !pack.shape.radius.contains_key(step) {
                unknown.push(format!("radius.{name}: no radius step {step}"));
                continue;
            }
            lines.push(format!("  --radius-{name}: var({});", radius(step)));
        }
        for (size, units) in &names.control_height {
            lines.push(format!(
                "  --spacing-control-{size}: calc(var(--spacing) * {units});"
            ));
        }
        if !unknown.is_empty() {
            bail!(
                "the names map names steps the theme lacks:\n  {}",
                unknown.join("\n  ")
            );
        }
    }
    // `duration-fast` and `ease-enter` in a page are these.
    let motion = &pack.motion;
    for (step, duration) in [
        ("fast", motion.fast),
        ("base", motion.base),
        ("slow", motion.slow),
    ] {
        lines.push(format!("  --transition-duration-{step}: {duration}ms;"));
    }
    for (name, easing) in [
        ("standard", &motion.easing),
        ("enter", &motion.enter),
        ("exit", &motion.exit),
    ] {
        lines.push(format!("  --ease-{name}: {easing};"));
    }
    lines.push("}".into());
    Ok(lines.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn liuli_names() -> Names {
        load_names(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../packages/liuli/core/tokens.names.json"),
        )
        .unwrap()
    }

    #[test]
    fn the_default_theme_writes_scales_and_no_colours() {
        let css = stylesheet(&load_lxapp(None).unwrap(), None).unwrap();
        assert!(css.contains("  --text-sm: 13px;\n  --text-sm--line-height: 18px;"));
        assert!(css.contains("  --radius: 8px;") && css.contains("  --radius-lg: 10px;"));
        assert!(!css.contains("--color") && !css.contains("--radius-full"));
        assert!(!css.contains("--radius-control") && !css.contains("--spacing-control"));
        assert!(css.contains(
            "  --transition-duration-fast: 150ms;\n  --transition-duration-base: 200ms;\n  --transition-duration-slow: 300ms;\n  --ease-standard: cubic-bezier(0, 0, 0.2, 1);\n  --ease-enter: cubic-bezier(0, 0, 0.2, 1);\n  --ease-exit: cubic-bezier(0.4, 0, 1, 1);\n}"
        ));
    }

    #[test]
    fn a_names_map_writes_aliases_of_the_steps_never_lengths() {
        let css = stylesheet(&load_lxapp(None).unwrap(), Some(&liuli_names())).unwrap();
        for line in [
            "  --text-footnote: var(--text-sm);\n  --text-footnote--line-height: var(--text-sm--line-height);",
            "  --text-display: var(--text-3xl);",
            "  --radius-control: var(--radius-lg);",
            "  --radius-dialog: var(--radius-2xl);",
            "  --spacing-control-sm: calc(var(--spacing) * 8);",
            "  --spacing-control-md: calc(var(--spacing) * 10);",
            "  --spacing-control-lg: calc(var(--spacing) * 12);",
        ] {
            assert!(css.contains(line), "{line} in\n{css}");
        }
    }

    #[test]
    fn a_name_for_a_step_the_theme_lacks_fails() {
        let mut pack = lingxia_theme::default_pack();
        pack.typography.scale.remove("xs");
        let error = stylesheet(&pack, Some(&liuli_names()))
            .unwrap_err()
            .to_string();
        assert!(error.contains("type.caption: no type step xs"), "{error}");
    }

    #[test]
    fn the_tokens_carry_the_theme_and_the_names_of_the_packages_in_use() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("app");
        let package = |name: &str, names: &str| {
            let package = dir.path().join("node_modules").join(name);
            fs::create_dir_all(&package).unwrap();
            fs::write(
                package.join("package.json"),
                format!(r#"{{ "name": "{name}", "lingxia": {{ "names": "./names.json" }} }}"#),
            )
            .unwrap();
            fs::write(package.join("names.json"), names).unwrap();
        };
        let uses = |list: &str| {
            fs::write(
                root.join("package.json"),
                format!(r#"{{ "dependencies": {{ {list} }} }}"#),
            )
            .unwrap();
        };
        let css = || {
            write(&root).unwrap();
            fs::read_to_string(root.join(TOKENS_PATH)).unwrap()
        };
        fs::create_dir_all(&root).unwrap();
        package(
            "@liulidesign/core",
            include_str!("../../../../packages/liuli/core/tokens.names.json"),
        );
        // A package nobody lists has no say.
        assert!(!css().contains("--radius-control"));
        assert!(!root.join(LOOKS_PATH).exists());
        uses(r#""@liulidesign/core": "*", "plain": "*""#);
        assert!(css().contains("  --radius-control: var(--radius-lg);"));

        fs::write(
            root.join(THEME_PATH),
            r##"{ "radius": { "lg": 12 }, "colors": { "route": { "light": "#0f766e", "use": "graphic" } } }"##,
        )
        .unwrap();
        let written = css();
        assert!(written.contains("  --radius-lg: 12px;"), "{written}");
        let looks = fs::read_to_string(root.join(LOOKS_PATH)).unwrap();
        assert!(looks.contains(r##""app.route":"#0f766e""##), "{looks}");

        package("other", r#"{ "radius": { "control": "md" } }"#);
        uses(r#""@liulidesign/core": "*", "other": "*""#);
        let error = format!("{:#}", write(&root).unwrap_err());
        assert!(
            error.contains("@liulidesign/core and other both name radius-control"),
            "{error}"
        );
        package("other", r#"{ "radius": { "pill": "full" } }"#);
        uses(r#""other": "*""#);
        let error = format!("{:#}", write(&root).unwrap_err());
        assert!(
            error.contains("radius.pill: no radius step full"),
            "{error}"
        );
    }
}
