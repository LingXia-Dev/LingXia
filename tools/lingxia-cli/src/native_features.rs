//! The host crate declares none of LingXia's features. The CLI names its capability
//! features (`standard`, `control`, `devtools`, …) and turns each into the framework
//! crates' own features here: what every platform shares goes into the dependency lines
//! of `native/Cargo.toml`, so a plain `cargo check` and every editor compile the product's
//! set, and the rest (development, per ABI, per platform) is passed as `--features dep/x`.

use crate::config::LingXiaConfig;
use anyhow::{Context, Result};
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
        | "jscore-interrupt" | "windows-jscore" => {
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
            "lingxia-control-runtime/browser".into(),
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
        "standard" | "browser-shell" | "terminal-runtime" | "webview-input"
    ) {
        out.extend(windows_sdk(feature));
        if feature == "browser-shell" {
            out.extend(
                ["webview-input", "standard"]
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
    out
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
