//! The host crate declares none of LingXia's features. The CLI names its capability
//! features (`standard`, `control`, `devtools`, …) and turns each into the framework
//! crates' own features here: what every platform shares goes into the dependency lines
//! of `native/Cargo.toml`, so a plain `cargo check` and every editor compile the product's
//! set, and the rest (development, per ABI, per platform) is passed as `--features dep/x`.

use crate::config::LingXiaConfig;
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::Path;

/// The framework crates whose dependency lines the CLI keeps.
const MAINTAINED: [&str; 2] = ["lingxia", "lingxia-control-runtime"];
const PLATFORMS: [&str; 5] = ["android", "ios", "macos", "harmony", "windows"];

/// The Cargo features a capability feature turns on, for `platform`. A name this table
/// does not know is the app's own feature and passes through.
fn expand(feature: &str, platform: &str) -> Vec<String> {
    let windows_sdk =
        |name: &str| (platform == "windows").then(|| format!("lingxia-windows-sdk/{name}"));
    let mut out: Vec<String> = match feature {
        "standard" | "webview" | "terminal-runtime" | "webview-input" | "proxy" | "android-gpu"
        | "ios-gpu" | "harmony-gpu" | "macos-gpu" | "windows-gpu" | "jscore-interrupt"
        | "windows-jscore" => {
            vec![format!("lingxia/{feature}")]
        }
        "browser-shell" => vec![
            "lingxia/browser-shell".into(),
            "lingxia/webview-input".into(),
            "lingxia/standard".into(),
        ],
        "control" => vec![
            "lingxia-control-runtime/local-control".into(),
            "lingxia/product-cli".into(),
        ],
        "computer-use" => {
            let mut v = expand("control", platform);
            v.extend([
                "lingxia/computer-use".into(),
                "lingxia-control-runtime/computer-use".into(),
            ]);
            v
        }
        "browser-use" => {
            let mut v = expand("control", platform);
            v.push("lingxia-control-runtime/browser".into());
            v
        }
        "devtools" => vec![
            "lingxia/devtool".into(),
            "lingxia-control-runtime/dev-bridge".into(),
            "lingxia-control-runtime/test-runtime".into(),
        ],
        "realtime-capture" => vec!["lingxia/realtime-capture".into()],
        // The host-side provider stays an optional dependency of the host crate.
        "desktop-realtime-capture" => vec![
            "lingxia/realtime-capture".into(),
            "lingxia-device-io/realtime-capture-provider".into(),
        ],
        "android-capture" | "apple-capture" | "harmony-capture" => vec![
            "lingxia/realtime-capture".into(),
            format!("lingxia/{feature}"),
        ],
        other => return vec![other.to_string()],
    };
    if matches!(
        feature,
        "standard" | "webview" | "browser-shell" | "terminal-runtime" | "webview-input"
    ) {
        out.extend(windows_sdk(feature));
        // Desktop lxapp tabs live in the sidebar even without a browser or terminal.
        if feature == "standard" {
            out.extend(windows_sdk("shell-chrome"));
        }
        if feature == "browser-shell" {
            out.extend(
                ["webview", "webview-input", "standard"]
                    .iter()
                    .filter_map(|f| windows_sdk(f)),
            );
        }
    }
    out
}

/// Whether `feature` is one of LingXia's capability names rather than the app's own.
pub fn is_framework(feature: &str) -> bool {
    expand(feature, "macos") != [feature]
}

/// The `--features` list for a build of `platform` with the CLI's `features`.
pub fn cargo_features(features: &[String], platform: &str) -> Vec<String> {
    let mut out = Vec::new();
    for feature in features {
        for name in expand(feature.trim(), platform) {
            if !name.is_empty() && !out.contains(&name) {
                out.push(name);
            }
        }
    }
    // `lxdev browser` drives WebView tabs, and its half in the host links the engine: a dev build
    // of a host without WebView goes without it, as the product does.
    let dev_browser = "lingxia-control-runtime/browser";
    let on = |name: &str| out.iter().any(|feature| feature == name);
    if on("lingxia-control-runtime/dev-bridge")
        && (on("lingxia/webview") || on("lingxia/browser-shell"))
        && !on(dev_browser)
    {
        out.push(dev_browser.to_string());
    }
    out
}

/// Features a released 0.41.0 crate does not have: it always builds what they turn on.
const SWITCHES: [(&str, &str); 5] = [
    ("lingxia", "ios-gpu"),
    ("lingxia", "macos-gpu"),
    ("lingxia", "harmony-gpu"),
    ("lingxia", "windows-gpu"),
    ("lingxia-windows-sdk", "webview"),
];

/// Whether `feature` turns on a platform's GPU renderer. It is a platform's own, so it never goes
/// into the shared dependency line, and it changes no route.
pub fn is_gpu_switch(feature: &str) -> bool {
    SWITCHES
        .iter()
        .any(|(krate, name)| name.ends_with("-gpu") && feature == format!("{krate}/{name}"))
}

/// Whether a build with `features` must know its crates first: one of them may lack a switch.
pub fn needs_crates(features: &[String], without_gpu: bool) -> bool {
    without_gpu
        || SWITCHES
            .iter()
            .any(|(krate, name)| features.contains(&format!("{krate}/{name}")))
}

/// The version of `krate` in `metadata` when it does not have the feature `name`.
fn lacking(metadata: &serde_json::Value, krate: &str, name: &str) -> Option<String> {
    let packages = metadata["packages"].as_array()?;
    let package = packages.iter().find(|package| package["name"] == krate)?;
    let has = package["features"].get(name).is_some();
    (!has).then(|| package["version"].as_str().unwrap_or("?").to_string())
}

/// The release in `metadata` that links WebView on `platform` whatever the project asks for, as
/// 0.41.0 does: its package then carries what WebView needs.
pub fn always_links_webview(metadata: &serde_json::Value, platform: &str) -> Option<String> {
    match platform {
        "windows" => lacking(metadata, "lingxia-windows-sdk", "webview"),
        "harmony" => lacking(metadata, "lingxia", "harmony-gpu"),
        _ => None,
    }
}

/// `features` less the switches the crates in `metadata` do not have, so a project on an older
/// release in the build window still builds. What such a crate cannot leave out is refused.
pub fn fit_to_crates(
    mut features: Vec<String>,
    metadata: &serde_json::Value,
    platform: &str,
    without_gpu: bool,
) -> Result<Vec<String>> {
    let lacking = |krate: &str, name: &str| lacking(metadata, krate, name);
    if without_gpu && let Some(version) = lacking("lingxia", &format!("{platform}-gpu")) {
        bail!(
            "{platform}.gpu: false needs a newer `lingxia` crate: {version} always builds the GPU \
             renderer on {platform}; update the project (`lingxia upgrade`) or remove the setting"
        );
    }
    for (krate, name) in SWITCHES {
        if lacking(krate, name).is_some() {
            let switch = format!("{krate}/{name}");
            features.retain(|feature| *feature != switch);
        }
    }
    let webview = "lingxia/webview";
    if platform == "harmony"
        && !features.iter().any(|feature| feature == webview)
        && let Some(version) = always_links_webview(metadata, platform)
    {
        eprintln!(
            "note: `lingxia` {version} does not compile for HarmonyOS without WebView, so this \
             build links it; `lingxia upgrade` moves to one that leaves it out"
        );
        features.push(webview.to_string());
    }
    Ok(features)
}

/// Each maintained crate's features that every enabled platform builds with.
pub fn stable_line(config: &LingXiaConfig) -> Vec<(&'static str, Vec<String>)> {
    let platforms: Vec<&str> = PLATFORMS
        .into_iter()
        .filter(|platform| config.platform_enabled(platform))
        .collect();
    let per_platform: Vec<Vec<String>> = platforms
        .iter()
        .map(|platform| cargo_features(&config.native_features_for_platform(platform), platform))
        .collect();
    MAINTAINED
        .into_iter()
        .map(|krate| {
            let prefix = format!("{krate}/");
            let mut shared: Vec<String> = per_platform
                .first()
                .map(|first| {
                    first
                        .iter()
                        .filter(|f| per_platform.iter().all(|other| other.contains(f)))
                        .filter(|f| !is_gpu_switch(f))
                        .filter_map(|f| f.strip_prefix(&prefix).map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            shared.sort();
            shared.dedup();
            (krate, shared)
        })
        .collect()
}

/// Writes the stable line into `native/Cargo.toml` under `root` when it differs. A manifest
/// that does not name the crates (an older project, one laid out by hand) is left alone.
pub fn sync_manifest(root: &Path, config: &LingXiaConfig) -> Result<()> {
    let path = root.join("native/Cargo.toml");
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok(());
    };
    let mut next = text.clone();
    for (krate, features) in stable_line(config) {
        next = set_dependency_features(&next, krate, &features);
    }
    if next != text {
        fs::write(&path, next).with_context(|| format!("Failed to write {}", path.display()))?;
    }
    Ok(())
}

/// Sets `features = [...]` on `krate`'s one-line entry in `[dependencies]`.
fn set_dependency_features(manifest: &str, krate: &str, features: &[String]) -> String {
    let list = features
        .iter()
        .map(|f| format!("\"{f}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let mut section = String::new();
    let mut out = String::with_capacity(manifest.len());
    for line in manifest.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            section = trimmed.to_string();
        }
        let entry = trimmed
            .strip_prefix(krate)
            .map(str::trim_start)
            .and_then(|rest| rest.strip_prefix('='))
            .map(str::trim);
        match entry {
            Some(table)
                if section == "[dependencies]"
                    && table.starts_with('{')
                    && table.ends_with('}') =>
            {
                let inner = table[1..table.len() - 1].trim();
                let mut keys: Vec<String> = split_top_level(inner)
                    .into_iter()
                    .filter(|key| !key.trim_start().starts_with("features"))
                    .collect();
                keys.push(format!("features = [{list}]"));
                let newline = if line.ends_with('\n') { "\n" } else { "" };
                out.push_str(&format!("{krate} = {{ {} }}{newline}", keys.join(", ")));
            }
            _ => out.push_str(line),
        }
    }
    out
}

/// Splits `a = 1, b = [x, y]` at the commas outside brackets.
fn split_top_level(inner: &str) -> Vec<String> {
    let (mut depth, mut start, mut parts) = (0i32, 0usize, Vec::new());
    for (i, c) in inner.char_indices() {
        match c {
            '[' | '{' => depth += 1,
            ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(inner[start..i].trim().to_string());
                start = i + 1;
            }
            _ => {}
        }
    }
    let last = inner[start..].trim();
    if !last.is_empty() {
        parts.push(last.to_string());
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The workspace crates' feature graph, resolved the way Cargo unifies a
    /// build: optional dependencies, `dep/feature`, weak `dep?/feature` and the
    /// features dependency lines name. Every target's dependencies count, so
    /// the answer covers all platforms at once.
    struct Graph {
        manifests: std::collections::HashMap<String, toml::Table>,
        /// A workspace dependency key to the package it names (`lxapp` is `lingxia-lxapp`).
        packages: std::collections::HashMap<String, String>,
    }

    impl Graph {
        fn load() -> Self {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let workspace: toml::Table =
                toml::from_str(&fs::read_to_string(root.join("Cargo.toml")).unwrap()).unwrap();
            let mut manifests = std::collections::HashMap::new();
            let mut packages = std::collections::HashMap::new();
            for (name, dep) in workspace["workspace"]["dependencies"].as_table().unwrap() {
                let Some(path) = dep.get("path").and_then(|p| p.as_str()) else {
                    continue;
                };
                let text = fs::read_to_string(root.join(path).join("Cargo.toml")).unwrap();
                let package = dep.get("package").and_then(|p| p.as_str()).unwrap_or(name);
                packages.insert(name.clone(), package.to_string());
                manifests.insert(name.clone(), toml::from_str(&text).unwrap());
            }
            Self {
                manifests,
                packages,
            }
        }

        /// `key/feature` as `package/feature`.
        fn by_package(&self, feature: &str) -> String {
            let (key, rest) = feature.split_once('/').unwrap_or((feature, ""));
            let package = self.packages.get(key).map_or(key, String::as_str);
            format!("{package}/{rest}")
        }

        /// Whether `package/feature` names a feature some workspace crate declares.
        fn declares(&self, feature: &str) -> bool {
            let Some((package, name)) = feature.split_once('/') else {
                return false;
            };
            self.packages.iter().any(|(key, p)| {
                p == package
                    && self.manifests[key]
                        .get("features")
                        .and_then(|f| f.as_table())
                        .is_some_and(|f| f.contains_key(name))
            })
        }

        /// Every dependency line of `krate`: (name, optional, features, default).
        fn deps(&self, krate: &str) -> Vec<(String, bool, Vec<String>, bool)> {
            let manifest = &self.manifests[krate];
            let mut tables = vec![manifest.get("dependencies")];
            if let Some(targets) = manifest.get("target").and_then(|t| t.as_table()) {
                tables.extend(targets.values().map(|target| target.get("dependencies")));
            }
            let mut out = Vec::new();
            for table in tables.into_iter().flatten().filter_map(|t| t.as_table()) {
                for (name, dep) in table {
                    let get = |key: &str| dep.as_table().and_then(|t| t.get(key));
                    let features = get("features")
                        .and_then(|f| f.as_array())
                        .map(|f| {
                            f.iter()
                                .filter_map(|f| f.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    out.push((
                        name.clone(),
                        get("optional").and_then(|o| o.as_bool()).unwrap_or(false),
                        features,
                        get("default-features")
                            .and_then(|d| d.as_bool())
                            .unwrap_or(true),
                    ));
                }
            }
            out
        }

        /// Every `crate/feature` a build that asks for `roots` turns on.
        fn resolve(&self, roots: &[String]) -> std::collections::BTreeSet<String> {
            use std::collections::BTreeSet;
            let mut on: BTreeSet<String> = BTreeSet::new();
            let mut crates: BTreeSet<String> = BTreeSet::new();
            let mut weak: Vec<(String, String, String)> = Vec::new();
            let mut queue: Vec<String> = roots.to_vec();
            loop {
                while let Some(item) = queue.pop() {
                    let (krate, feature) = item.split_once('/').unwrap_or((&item, ""));
                    if !self.manifests.contains_key(krate) {
                        continue;
                    }
                    if crates.insert(krate.to_string()) {
                        for (dep, optional, features, default) in self.deps(krate) {
                            if !optional {
                                queue.push(dep.clone());
                                queue.extend(features.iter().map(|f| format!("{dep}/{f}")));
                                if default {
                                    queue.push(format!("{dep}/default"));
                                }
                            }
                        }
                    }
                    if feature.is_empty() || !on.insert(item.clone()) {
                        continue;
                    }
                    let table = self.manifests[krate]
                        .get("features")
                        .and_then(|f| f.as_table());
                    let Some(list) = table
                        .and_then(|t| t.get(feature))
                        .and_then(|l| l.as_array())
                    else {
                        continue;
                    };
                    for entry in list.iter().filter_map(|e| e.as_str()) {
                        let activate = |dep: &str, queue: &mut Vec<String>| {
                            for (name, _, features, default) in self.deps(krate) {
                                if name == dep {
                                    queue.push(name.clone());
                                    queue.extend(features.iter().map(|f| format!("{name}/{f}")));
                                    if default {
                                        queue.push(format!("{name}/default"));
                                    }
                                }
                            }
                        };
                        if let Some(dep) = entry.strip_prefix("dep:") {
                            activate(dep, &mut queue);
                        } else if let Some((dep, sub)) = entry.split_once("?/") {
                            weak.push((krate.to_string(), dep.to_string(), sub.to_string()));
                        } else if let Some((dep, sub)) = entry.split_once('/') {
                            activate(dep, &mut queue);
                            queue.push(format!("{dep}/{sub}"));
                        } else {
                            queue.push(format!("{krate}/{entry}"));
                            // A feature named like an optional dependency turns it on.
                            activate(entry, &mut queue);
                        }
                    }
                }
                let before = on.len();
                for (_, dep, sub) in &weak {
                    if crates.contains(dep) && !on.contains(&format!("{dep}/{sub}")) {
                        queue.push(format!("{dep}/{sub}"));
                    }
                }
                if queue.is_empty() && on.len() == before {
                    return on;
                }
            }
        }
    }

    #[test]
    fn a_build_leaves_out_what_its_older_crates_cannot_switch() {
        let crates = |gpu: bool, webview: bool| {
            let table = |name: &str, on: bool| {
                let mut table = serde_json::json!({ "standard": [] });
                if on {
                    table[name] = serde_json::json!([]);
                }
                table
            };
            serde_json::json!({ "packages": [
                { "name": "lingxia", "version": "0.41.0", "features": table("windows-gpu", gpu) },
                { "name": "lingxia-windows-sdk", "version": "0.41.0",
                  "features": table("webview", webview) },
            ] })
        };
        let asked = cargo_features(
            &["standard", "webview", "windows-gpu"].map(String::from),
            "windows",
        );
        let current = fit_to_crates(asked.clone(), &crates(true, true), "windows", false).unwrap();
        assert_eq!(current, asked);
        let older = fit_to_crates(asked.clone(), &crates(false, false), "windows", false).unwrap();
        assert!(!older.iter().any(|f| f == "lingxia/windows-gpu"));
        assert!(!older.iter().any(|f| f == "lingxia-windows-sdk/webview"));
        assert!(older.iter().any(|f| f == "lingxia/webview"), "{older:?}");

        let anyway = |crates, platform| always_links_webview(&crates, platform).is_some();
        assert!(anyway(crates(true, false), "windows"));
        assert!(!anyway(crates(true, true), "windows"));
        assert!(!anyway(serde_json::json!({ "packages": [] }), "windows"));
        assert!(anyway(crates(false, false), "harmony"));
        assert!(!anyway(crates(false, false), "android"));

        // 0.41.0 names WebView where HarmonyOS builds without it.
        let view_only = cargo_features(&["standard", "harmony-gpu"].map(String::from), "harmony");
        let webview = "lingxia/webview".to_string();
        let older = crates(false, false);
        let fitted = fit_to_crates(view_only.clone(), &older, "harmony", false).unwrap();
        assert!(fitted.contains(&webview), "{fitted:?}");
        let mut current = older.clone();
        current["packages"][0]["features"]["harmony-gpu"] = serde_json::json!([]);
        let fitted = fit_to_crates(view_only.clone(), &current, "harmony", false).unwrap();
        assert_eq!(fitted, view_only);

        assert!(needs_crates(&asked, false) && needs_crates(&[], true));
        assert!(!needs_crates(&["lingxia/standard".to_string()], false));
        assert!(fit_to_crates(Vec::new(), &crates(true, true), "windows", true).is_ok());
        let refused = fit_to_crates(Vec::new(), &crates(false, true), "windows", true);
        let refused = refused.unwrap_err().to_string();
        assert!(refused.contains("windows.gpu: false") && refused.contains("0.41.0"));
    }

    /// No capability a release build can ask for reaches the dev session's
    /// code: the dialog operator, shown answers or `lxdev`'s command table.
    #[test]
    fn a_product_feature_set_never_reaches_development_code() {
        const DEVELOPMENT: &[&str] = &[
            "lingxia-control-commands/dev",
            "lingxia-control-runtime/dev-bridge",
            "lingxia-control-runtime/test-runtime",
            "lingxia/devtool",
            "lingxia-automation/system-answer",
            "lingxia-platform/dev",
            "lingxia-logic/dev",
            "lingxia-lxapp/dev",
            // The glass tier lock benchmarks use.
            "lingxia-view/dev",
        ];
        const PRODUCT: &[&str] = &[
            "standard",
            "webview",
            "terminal-runtime",
            "webview-input",
            "proxy",
            "android-gpu",
            "jscore-interrupt",
            "windows-jscore",
            "browser-shell",
            "control",
            "computer-use",
            "browser-use",
            "realtime-capture",
            "desktop-realtime-capture",
            "android-capture",
            "apple-capture",
            "harmony-capture",
        ];
        let graph = Graph::load();
        // A name the graph cannot see would make the check pass without looking.
        for feature in DEVELOPMENT {
            assert!(graph.declares(feature), "{feature} is a declared feature");
        }
        let base = [
            "lingxia/default".to_string(),
            "lingxia-control-runtime".to_string(),
        ];
        for platform in PLATFORMS {
            let mut roots = base.to_vec();
            for feature in PRODUCT {
                roots.extend(expand(feature, platform));
            }
            let on: std::collections::BTreeSet<String> = graph
                .resolve(&roots)
                .iter()
                .map(|f| graph.by_package(f))
                .collect();
            assert!(
                on.contains("lingxia/product-cli"),
                "{platform}: the check reaches the product CLI"
            );
            let leaked: Vec<_> = DEVELOPMENT.iter().filter(|f| on.contains(**f)).collect();
            assert!(
                leaked.is_empty(),
                "{platform}: a product build turns on {leaked:?}"
            );

            // The resolver is not vacuous: `devtools` reaches all of it.
            roots.extend(expand("devtools", platform));
            let dev: std::collections::BTreeSet<String> = graph
                .resolve(&roots)
                .iter()
                .map(|f| graph.by_package(f))
                .collect();
            for feature in [
                "lingxia-control-runtime/test-runtime",
                "lingxia-automation/system-answer",
                "lingxia-lxapp/dev",
                "lingxia-view/dev",
            ] {
                assert!(
                    dev.contains(feature),
                    "{platform}: devtools reaches {feature}"
                );
            }
        }
    }

    #[test]
    fn capability_names_become_framework_features_and_app_features_pass_through() {
        let features = cargo_features(
            &["standard".into(), "browser-use".into(), "cloud".into()],
            "macos",
        );
        assert_eq!(
            features,
            [
                "lingxia/standard",
                "lingxia-control-runtime/local-control",
                "lingxia/product-cli",
                "lingxia-control-runtime/browser",
                "cloud",
            ]
        );
        let windows = cargo_features(&["browser-shell".into()], "windows");
        assert!(windows.contains(&"lingxia-windows-sdk/browser-shell".to_string()));
        assert!(windows.contains(&"lingxia-windows-sdk/standard".to_string()));
        assert!(windows.contains(&"lingxia-windows-sdk/webview".to_string()));

        let windows_no_webview = cargo_features(&["standard".into()], "windows");
        assert!(windows_no_webview.contains(&"lingxia-windows-sdk/shell-chrome".to_string()));
        assert!(!windows_no_webview.contains(&"lingxia/webview".to_string()));
        assert!(!windows_no_webview.contains(&"lingxia-windows-sdk/webview".to_string()));

        let windows_with_webview =
            cargo_features(&["standard".into(), "webview".into()], "windows");
        assert!(windows_with_webview.contains(&"lingxia/webview".to_string()));
        assert!(windows_with_webview.contains(&"lingxia-windows-sdk/webview".to_string()));
    }

    #[test]
    fn a_dev_build_links_the_browser_automation_only_with_webview() {
        let browser = "lingxia-control-runtime/browser".to_string();
        for platform in PLATFORMS {
            let without = cargo_features(&["standard".into(), "devtools".into()], platform);
            assert!(!without.contains(&browser), "{platform}: {without:?}");
            for order in [["webview", "devtools"], ["devtools", "webview"]] {
                let with = cargo_features(&order.map(String::from), platform);
                assert_eq!(
                    with.iter().filter(|f| **f == browser).count(),
                    1,
                    "{platform}: {with:?}"
                );
            }
        }
    }

    /// One declared capability turns on both halves; forgetting the second builds a host
    /// whose `computer` commands work while `lx.automation().desktop` throws.
    #[test]
    fn computer_use_takes_the_sdk_feature_and_the_host_provider() {
        let features = cargo_features(&["computer-use".into()], "macos");
        assert!(features.contains(&"lingxia/computer-use".to_string()));
        assert!(features.contains(&"lingxia-control-runtime/computer-use".to_string()));
    }

    #[test]
    fn platform_gpu_features_expand_to_lingxia_crate() {
        assert_eq!(
            cargo_features(&["ios-gpu".into()], "ios"),
            ["lingxia/ios-gpu"]
        );
        assert_eq!(
            cargo_features(&["harmony-gpu".into()], "harmony"),
            ["lingxia/harmony-gpu"]
        );
        assert_eq!(
            cargo_features(&["macos-gpu".into()], "macos"),
            ["lingxia/macos-gpu"]
        );
        assert_eq!(
            cargo_features(&["windows-gpu".into()], "windows"),
            ["lingxia/windows-gpu"]
        );
    }

    #[test]
    fn only_the_line_entry_of_a_dependency_is_rewritten() {
        let manifest = "[features]\nlingxia = []\n\n[dependencies]\nlingxia = { workspace = true }\nlingxia-control-runtime = { workspace = true, features = [\"old\"] }\nlog = \"0.4\"\n\n[dev-dependencies]\nlingxia = { workspace = true, features = [\"testing\"] }\n";
        let once = set_dependency_features(manifest, "lingxia", &["standard".into()]);
        let both = set_dependency_features(&once, "lingxia-control-runtime", &[]);
        assert_eq!(
            both,
            "[features]\nlingxia = []\n\n[dependencies]\nlingxia = { workspace = true, features = [\"standard\"] }\nlingxia-control-runtime = { workspace = true, features = [] }\nlog = \"0.4\"\n\n[dev-dependencies]\nlingxia = { workspace = true, features = [\"testing\"] }\n"
        );
        assert_eq!(
            set_dependency_features(&both, "lingxia", &["standard".into()]),
            both
        );
    }
}
