//! The CLI knows one compatibility line, not a catalog of package versions.
//!
//! What is baked into the binary:
//! - the workspace/base line (`LINGXIA_RUST_CRATE_VERSION`) — crates, SDK zip names
//! - the embedded bridge runtime from `@lingxia/webview` (the JS the CLI ships)
//! - Rong (a different product version)
//!
//! What is not: `@lingxia/webview|logic` or terminal-settings. Those resolve to
//! the latest published patch on this line (`~M.m.0`) at `lingxia new` / first fetch. Scaffolded crate deps use
//! the same idea with the base patch as the floor (`~M.m.P`).

use lingxia_control_protocol::dev_session::compat;

/// LingXia component versions used in project templates
#[derive(Debug, Clone)]
pub struct LingXiaVersions {
    /// Rong runtime product release version
    pub rong: String,
    /// lingxia Rust crate version (exact workspace line; SDK zips use this)
    pub lingxia_crate: String,
    /// Native SDK version (Android/iOS/HarmonyOS)
    pub sdk: String,
}

pub fn current_versions() -> LingXiaVersions {
    LingXiaVersions {
        rong: env!("LINGXIA_RONG_VERSION").to_string(),
        lingxia_crate: env!("LINGXIA_RUST_CRATE_VERSION").to_string(),
        sdk: env!("LINGXIA_SDK_VERSION").to_string(),
    }
}

/// Tilde range that tracks this CLI's npm line (`~0.11.0`, or
/// `~0.11.0-preview.1` on a preview). `npm install` / `npm pack` then pick up
/// the latest published patch.
pub fn npm_compat_range() -> String {
    minor_tilde_range(env!("LINGXIA_BRIDGE_VERSION"))
}

/// What a new or upgraded project names for `@lingxia/view`.
pub fn view_spec() -> String {
    compat::view_spec(sdk_line())
}

fn sdk_line() -> compat::Line {
    compat::line(env!("LINGXIA_SDK_VERSION")).expect("the SDK version is major.minor.patch")
}

/// Cargo requirement floored at this CLI's base patch (`~0.11.2`).
/// crates.io then supplies the latest published patch. Unlike npm, the whole
/// crate workspace publishes in lockstep, so nothing can lag the base — and the
/// floor keeps the crates from resolving older than the SDK zip they pair with.
pub fn cargo_compat_req() -> String {
    format!("~{}", env!("LINGXIA_RUST_CRATE_VERSION"))
}

/// `~M.m.0` from a full semver. Used by scaffolds so an older framework
/// patch still resolves after a base-only bump. A prerelease keeps its full
/// version: npm admits a prerelease only to a range naming that same
/// `M.m.P`, and `~0.11.0-preview.1` also admits later previews and `0.11.x`.
pub fn minor_tilde_range(version: &str) -> String {
    let version = version.split('+').next().unwrap_or(version);
    if version.contains('-') {
        return format!("~{version}");
    }
    let (major, minor) = major_minor(version);
    format!("~{major}.{minor}.0")
}

/// Liuli's line, which moves apart from LingXia's: the range `lingxia new` and
/// `lingxia ui scaffold` write for `@liulidesign/*`.
pub fn liuli_range() -> String {
    minor_tilde_range(LIULI_VERSION)
}

const LIULI_VERSION: &str = env!("LINGXIA_LIULI_VERSION");

/// Project-line floor written into `lxapp.json` `minRuntime`.
/// Patch is always `0`: a CLI patch must not raise the host gate.
pub fn min_runtime_floor() -> String {
    let (major, minor) = major_minor(env!("LINGXIA_RUST_CRATE_VERSION"));
    format!("{major}.{minor}.0")
}

/// The floor an `lxapp.json` declares; build and publish both refuse a
/// package without one.
pub fn lxapp_min_runtime(manifest: &serde_json::Value) -> anyhow::Result<String> {
    let raw = manifest
        .get("minRuntime")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if raw.is_empty() {
        anyhow::bail!("lxapp.json minRuntime is required; run `lingxia upgrade` to add it");
    }
    let parts: Vec<_> = raw.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|part| part.parse::<u32>().is_err()) {
        anyhow::bail!("lxapp.json minRuntime must be major.minor.patch, got \"{raw}\"");
    }
    Ok(raw.to_string())
}

/// The first runtime that reads `font` in an lxapp's compiled theme; an earlier one refuses the
/// whole theme.
pub const THEME_FONTS_RUNTIME: &str = "0.42.0";

/// Whether a host of the line of `min_runtime` reads [`THEME_FONTS_RUNTIME`]'s theme.
pub fn carries_theme_fonts(min_runtime: &str) -> bool {
    use lingxia_control_protocol::dev_session::compat::patch_line;
    // What is no version is said where the manifest is read.
    patch_line(min_runtime.trim()).is_none_or(|line| Some(line) >= patch_line(THEME_FONTS_RUNTIME))
}

/// Checks a built `lxapp.json`'s `nativeExtensions` as the runtime will. Every runtime the CLI
/// builds for checks the field.
pub fn check_native_extensions(manifest: &serde_json::Value) -> anyhow::Result<()> {
    match manifest.get("nativeExtensions") {
        None => Ok(()),
        Some(serde_json::Value::Object(entries)) => {
            for (id, entry) in entries {
                lingxia_native_codegen::extension::requirement_entry(id, entry)
                    .map_err(|err| anyhow::anyhow!("lxapp.json nativeExtensions: {err}"))?;
            }
            Ok(())
        }
        Some(_) => anyhow::bail!(
            "lxapp.json nativeExtensions must map each extension id to \"major.minor\" or {{ \"version\": \"major.minor\", \"on\": [..] }}"
        ),
    }
}

/// Optional `minRuntime` floor an `lxplugin.json` may declare.
pub fn lxplugin_min_runtime(manifest: &serde_json::Value) -> anyhow::Result<Option<String>> {
    let Some(value) = manifest.get("minRuntime") else {
        return Ok(None);
    };
    if value.is_null() {
        return Ok(None);
    }
    let raw = value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("lxplugin.json minRuntime must be major.minor.patch"))?;
    let parts: Vec<_> = raw.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|part| part.parse::<u32>().is_err()) {
        anyhow::bail!("lxplugin.json minRuntime must be major.minor.patch, got \"{raw}\"");
    }
    Ok(Some(raw.to_string()))
}

/// A plugin without a source floor still ships the runtime contract built into this CLI.
pub fn plugin_build_target(manifest: &serde_json::Value) -> anyhow::Result<String> {
    let target = lxplugin_min_runtime(manifest)?.unwrap_or_else(min_runtime_floor);
    ensure_build_target(&target)?;
    Ok(target)
}

/// Defaults belong to the source build. Never infer a target for existing bytes.
pub fn packaged_plugin_target(manifest: &serde_json::Value) -> anyhow::Result<String> {
    lxplugin_min_runtime(manifest)?
        .ok_or_else(|| anyhow::anyhow!("packaged lxplugin.json requires minRuntime"))
}

pub fn check_package_version(raw: &str) -> anyhow::Result<()> {
    if !lingxia_update::Version::parse(raw).is_ok_and(|v| v.to_string() == raw) {
        anyhow::bail!("expected a canonical major.minor.patch version, got {raw:?}");
    }
    Ok(())
}

/// Refuses a `minRuntime` outside the host lines this CLI can build for:
/// below `compat::BUILD_TARGET_FLOOR` or above the CLI's own line.
pub fn ensure_build_target(min_runtime: &str) -> anyhow::Result<()> {
    use lingxia_control_protocol::dev_session::compat;
    check_package_version(min_runtime).map_err(|e| anyhow::anyhow!("minRuntime: {e}"))?;
    let Some(target) = compat::patch_line(min_runtime) else {
        anyhow::bail!("lxapp.json minRuntime must be major.minor.patch, got \"{min_runtime}\"");
    };
    let cli = compat::line(env!("LINGXIA_RUST_CRATE_VERSION"))
        .expect("the CLI's base version is major.minor.patch");
    compat::check_target_line(
        compat::BUILD_TARGET_FLOOR,
        cli,
        target,
        "lxapp.json minRuntime",
        min_runtime,
    )?;
    Ok(())
}

fn major_minor(version: &str) -> (&str, &str) {
    let mut parts = version.split('.');
    (
        parts.next().filter(|part| !part.is_empty()).unwrap_or("0"),
        parts.next().filter(|part| !part.is_empty()).unwrap_or("0"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_liuli_range_admits_the_packages_in_the_repository() {
        let packages =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/liuli");
        for package in ["core", "charts", "jinshu", "huaping"] {
            let manifest: serde_json::Value = serde_json::from_str(
                &std::fs::read_to_string(packages.join(package).join("package.json")).unwrap(),
            )
            .unwrap();
            assert_eq!(manifest["version"], LIULI_VERSION, "@liulidesign/{package}");
        }
        let readme = std::fs::read_to_string(packages.join("core/README.md")).unwrap();
        let install = format!("npm install @liulidesign/core@{}", liuli_range());
        assert!(
            readme.lines().any(|line| line == install),
            "core/README.md: {install}"
        );
        assert_eq!(liuli_range(), minor_tilde_range(LIULI_VERSION));
    }

    /// Nothing that raises the LingXia version moves Liuli, and a project scaffolded with the pair
    /// would be refused by its first build.
    #[test]
    fn the_liuli_in_the_repository_is_for_the_lingxia_line_of_this_cli() {
        let line = semver::Version::parse(env!("LINGXIA_BRIDGE_VERSION")).unwrap();
        let packages =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/liuli");
        for package in ["core", "charts", "jinshu", "huaping"] {
            let manifest: serde_json::Value = serde_json::from_str(
                &std::fs::read_to_string(packages.join(package).join("package.json")).unwrap(),
            )
            .unwrap();
            let peers = manifest["peerDependencies"].as_object().unwrap();
            assert!(peers.contains_key("@lingxia/view"), "{package}");
            for (name, range) in peers
                .iter()
                .filter(|(name, _)| name.starts_with("@lingxia/"))
            {
                assert_eq!(
                    crate::compat::npm_range_admits(range.as_str().unwrap(), &line),
                    Some(true),
                    "packages/liuli/{package} peers on {name} {range}, and this tree is {line}: \
                     raise the version of every Liuli package and move its peer ranges in this release"
                );
            }
        }
    }

    #[test]
    fn current_versions_use_configured_component_versions() {
        let versions = current_versions();
        assert_eq!(versions.sdk, env!("LINGXIA_SDK_VERSION"));
        assert_eq!(versions.rong, env!("LINGXIA_RONG_VERSION"));
        assert_eq!(versions.lingxia_crate, env!("LINGXIA_RUST_CRATE_VERSION"));
    }

    /// The reported Rong version drifted a full minor behind the workspace for
    /// a month while it was a hand-kept key in the CLI manifest. It is derived
    /// now; this fails if anything reintroduces a copy.
    #[test]
    fn rong_version_matches_the_workspace_dependency() {
        let manifest = concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.toml");
        let workspace = std::fs::read_to_string(manifest).expect("read the workspace manifest");
        let declared = workspace
            .lines()
            .find_map(|line| line.strip_prefix("rong = "))
            .expect("workspace declares a rong dependency");
        assert!(
            declared.contains(env!("LINGXIA_RONG_VERSION")),
            "CLI reports rong {}, workspace declares {declared}",
            env!("LINGXIA_RONG_VERSION"),
        );
    }

    #[test]
    fn published_versions_have_one_spelling() {
        for bad in ["1.0", "1.02.0", "+1.2.3", "1.0.0-beta", "4294967296.0.0"] {
            assert!(super::check_package_version(bad).is_err());
        }
        assert!(super::check_package_version("0.10.1").is_ok());
    }

    #[test]
    fn min_runtime_floor_is_the_compat_line_patch_zero() {
        let (major, minor) = major_minor(env!("LINGXIA_RUST_CRATE_VERSION"));
        assert_eq!(min_runtime_floor(), format!("{major}.{minor}.0"));
        assert_eq!(
            super::plugin_build_target(&serde_json::json!({})).unwrap(),
            super::min_runtime_floor()
        );
    }

    #[test]
    fn build_target_window_spans_floor_to_cli_line() {
        let (floor_major, floor_minor) =
            lingxia_control_protocol::dev_session::compat::BUILD_TARGET_FLOOR;
        let (major, minor) =
            lingxia_control_protocol::dev_session::compat::line(env!("LINGXIA_RUST_CRATE_VERSION"))
                .unwrap();
        assert!(ensure_build_target(&format!("{floor_major}.{floor_minor}.0")).is_ok());
        assert!(ensure_build_target(&format!("{floor_major}.{floor_minor}.9")).is_ok());
        assert!(ensure_build_target(&format!("{major}.{minor}.99")).is_ok());
        let below = ensure_build_target("0.0.0").unwrap_err().to_string();
        assert!(below.contains("--version 0.0.0"), "{below}");
        let above = ensure_build_target(&format!("{major}.{}.0", minor + 1));
        assert!(above.unwrap_err().to_string().contains("lingxia upgrade"));
        assert!(ensure_build_target("x.y.z").is_err());
    }

    #[test]
    fn lxapp_min_runtime_is_required_and_numeric() {
        let read = |json: &str| lxapp_min_runtime(&serde_json::from_str(json).unwrap());
        assert_eq!(read(r#"{"minRuntime":" 0.17.0 "}"#).unwrap(), "0.17.0");
        assert!(
            read("{}")
                .unwrap_err()
                .to_string()
                .contains("lingxia upgrade")
        );
        for bad in ["0.17", "0.17.x", "0.17.0-beta.1"] {
            assert!(
                read(&format!(r#"{{"minRuntime":"{bad}"}}"#)).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn minor_tilde_range_floors_to_the_compat_line() {
        assert_eq!(minor_tilde_range("0.11.2"), "~0.11.0");
        assert_eq!(minor_tilde_range("1.2.3"), "~1.2.0");
        assert_eq!(minor_tilde_range("0.31.0-preview.1"), "~0.31.0-preview.1");
        assert_eq!(
            minor_tilde_range("0.31.0-preview.1+abc"),
            "~0.31.0-preview.1"
        );
        assert_eq!(
            npm_compat_range(),
            minor_tilde_range(env!("LINGXIA_BRIDGE_VERSION"))
        );
    }

    /// The version train: every `@lingxia/*` npm package publishes on the
    /// workspace's major.minor line. A package left behind here would make
    /// `~M.m.0` project ranges resolve a stale line.
    #[test]
    fn npm_packages_stay_on_the_workspace_line() {
        let packages = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packages");
        let line = {
            let mut parts = env!("LINGXIA_RUST_CRATE_VERSION").split('.');
            (
                parts.next().unwrap().to_string(),
                parts.next().unwrap().to_string(),
            )
        };
        let mut checked = Vec::new();
        for entry in std::fs::read_dir(packages).expect("packages dir exists") {
            let manifest = entry.expect("dir entry").path().join("package.json");
            let Ok(content) = std::fs::read_to_string(&manifest) else {
                continue;
            };
            let json: serde_json::Value = serde_json::from_str(&content).expect("valid json");
            let Some(name) = json.get("name").and_then(|v| v.as_str()) else {
                continue;
            };
            if !name.starts_with("@lingxia/") {
                continue;
            }
            let version = json
                .get("version")
                .and_then(|v| v.as_str())
                .expect("package has a version");
            let mut parts = version.split('.');
            let package_line = (
                parts.next().unwrap_or("").to_string(),
                parts.next().unwrap_or("").to_string(),
            );
            assert_eq!(
                package_line, line,
                "{name} is on {version}, off the workspace {}.{} line",
                line.0, line.1
            );
            checked.push(name.to_string());
        }
    }

    /// An error names the Liuli of the project's own line, which outlives this tree's.
    #[test]
    fn every_line_of_the_build_window_names_its_liuli() {
        let (major, minor) = sdk_line();
        let (floor_major, floor_minor) = compat::BUILD_TARGET_FLOOR;
        let first = if major == floor_major { floor_minor } else { 0 };
        for minor in first..=minor {
            assert!(
                compat::liuli_range((major, minor)).is_some(),
                "add {major}.{minor} to LIULI_LINES"
            );
        }
        let liuli = semver::Version::parse(LIULI_VERSION).unwrap();
        assert_eq!(
            compat::liuli_range((major, minor)),
            Some(format!("~{}.{}.0", liuli.major, liuli.minor)),
            "LIULI_LINES"
        );
        // The crate that names the View's copy is of the SDK this CLI pins.
        assert_eq!(
            compat::view_tarball_on(sdk_line()),
            compat::view_tarball(env!("LINGXIA_SDK_VERSION"))
        );
    }

    #[test]
    fn cargo_compat_req_floors_at_the_base_patch() {
        assert_eq!(
            cargo_compat_req(),
            format!("~{}", env!("LINGXIA_RUST_CRATE_VERSION"))
        );
    }
}
