use crate::lxapp::{LXAPP_OUTPUT, PLUGIN_OUTPUT};
use anyhow::{Context, Result, anyhow};
use colored::Colorize;
use flate2::read::GzDecoder;
use semver::{Version, VersionReq};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tar::Archive;

#[derive(Deserialize)]
struct NpmPackResult {
    filename: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum NpmViewVersions {
    One(String),
    Many(Vec<String>),
}

pub(super) fn resolve_lxapp_package(
    project_root: &Path,
    package: &str,
    version: &str,
    cache_kind: &str,
    config_key: &str,
) -> Result<PathBuf> {
    resolve_package(
        project_root,
        package,
        version,
        cache_kind,
        config_key,
        "lxapp.json",
        LXAPP_OUTPUT,
    )
}

/// An npm-published lxplugin: `lxplugin.json` at the package root beside a prebuilt `dist-plugin/`.
pub(super) fn resolve_lxplugin_package(
    project_root: &Path,
    package: &str,
    version: &str,
    cache_kind: &str,
    config_key: &str,
) -> Result<PathBuf> {
    resolve_package(
        project_root,
        package,
        version,
        cache_kind,
        config_key,
        "lxplugin.json",
        PLUGIN_OUTPUT,
    )
}

fn resolve_package(
    project_root: &Path,
    package: &str,
    version: &str,
    cache_kind: &str,
    config_key: &str,
    manifest: &str,
    built: &str,
) -> Result<PathBuf> {
    let package = package.trim();
    let version = version.trim();
    if package.is_empty() {
        return Err(anyhow!("{config_key}.package must not be empty"));
    }
    if version.is_empty() {
        return Err(anyhow!("{config_key}.version must not be empty"));
    }

    let cache_root = project_root
        .join(".lingxia")
        .join(cache_kind)
        .join(sanitize_package_name(package));
    let version = resolve_npm_version(
        project_root,
        &cache_root,
        package,
        version,
        config_key,
        manifest,
    )?;

    let package_dir = cache_root.join(&version).join("package");
    if package_dir.join(manifest).exists() {
        return Ok(package_dir);
    }

    let cache_dir = package_dir
        .parent()
        .ok_or_else(|| anyhow!("Invalid {config_key} cache path: {}", package_dir.display()))?;
    fs::create_dir_all(cache_dir)?;

    let temp_dir = tempfile::Builder::new()
        .prefix(&format!("{cache_kind}-"))
        .tempdir_in(cache_dir)
        .with_context(|| format!("Failed to create temp dir in {}", cache_dir.display()))?;
    let spec = format!("{package}@{version}");
    let output = Command::new(crate::npm::command())
        .arg("pack")
        .arg("--json")
        .arg(&spec)
        .arg("--pack-destination")
        .arg(temp_dir.path())
        .current_dir(project_root)
        .output()
        .with_context(|| format!("Failed to run npm pack {spec}"))?;
    if !output.status.success() {
        return Err(anyhow!(
            "npm pack {spec} failed with status {}\nstdout:\n{}\nstderr:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }

    let packed: Vec<NpmPackResult> =
        serde_json::from_slice(&output.stdout).context("Failed to parse npm pack --json output")?;
    let tarball = packed
        .first()
        .map(|info| temp_dir.path().join(&info.filename))
        .ok_or_else(|| anyhow!("npm pack {spec} returned no tarball"))?;
    if !tarball.is_file() {
        return Err(anyhow!(
            "npm pack {spec} did not create expected tarball: {}",
            tarball.display()
        ));
    }

    let extract_dir = temp_dir.path().join("extract");
    fs::create_dir_all(&extract_dir)?;
    let tar_gz = fs::File::open(&tarball)
        .with_context(|| format!("Failed to open {}", tarball.display()))?;
    Archive::new(GzDecoder::new(tar_gz))
        .unpack(&extract_dir)
        .with_context(|| format!("Failed to unpack {}", tarball.display()))?;

    let unpacked_package = extract_dir.join("package");
    check_package(&unpacked_package, &spec, manifest, built)?;

    if package_dir.exists() {
        fs::remove_dir_all(&package_dir)
            .with_context(|| format!("Failed to remove {}", package_dir.display()))?;
    }
    fs::rename(&unpacked_package, &package_dir).with_context(|| {
        format!(
            "Failed to move {config_key} package into cache: {}",
            package_dir.display()
        )
    })?;

    Ok(package_dir)
}

fn check_package(dir: &Path, spec: &str, manifest: &str, built: &str) -> Result<()> {
    if !dir.join(manifest).exists() {
        return Err(anyhow!(
            "package {spec} must contain {manifest} at package root"
        ));
    }
    if !dir.join(built).is_dir() {
        return Err(anyhow!("package {spec} must contain prebuilt {built}/"));
    }
    Ok(())
}

/// Exact versions stay as written. Ranges (`~0.11.0`) resolve to the latest
/// published match so a published patch is picked up without a CLI rebuild.
/// When the registry is unreachable the newest matching cached version wins, so
/// an offline build of an already-fetched package still succeeds.
fn resolve_npm_version(
    project_root: &Path,
    cache_root: &Path,
    package: &str,
    spec: &str,
    config_key: &str,
    manifest: &str,
) -> Result<String> {
    if Version::parse(spec).is_ok() {
        return Ok(spec.to_string());
    }

    let package_spec = format!("{package}@{spec}");
    match npm_view_version(project_root, &package_spec, config_key) {
        Ok(version) => Ok(version),
        Err(err) => match cached_version_matching(cache_root, spec, manifest) {
            Some(version) => {
                eprintln!(
                    "{}: {package_spec} is unresolvable right now, using cached {version}\n  {err:#}",
                    "warning".yellow().bold()
                );
                Ok(version)
            }
            None => Err(err),
        },
    }
}

fn npm_view_version(project_root: &Path, package_spec: &str, config_key: &str) -> Result<String> {
    let output = Command::new(crate::npm::command())
        .args(["view", package_spec, "version", "--json"])
        // npm reads .npmrc upward from the cwd, so registry and auth must be
        // resolved against the project — same as the npm pack above.
        .current_dir(project_root)
        .output()
        .with_context(|| format!("Failed to run npm view {package_spec}"))?;
    if !output.status.success() {
        return Err(anyhow!(
            "npm view {package_spec} failed with status {} (no published version matches, or the registry is unreachable)\nstdout:\n{}\nstderr:\n{}\nSet {config_key}.version to pin an exact published version.",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    latest_npm_version(&output.stdout, package_spec)
}

/// Newest fully unpacked `<cache_root>/<version>/package` satisfying `spec`.
fn cached_version_matching(cache_root: &Path, spec: &str, manifest: &str) -> Option<String> {
    let req = VersionReq::parse(spec).ok()?;
    fs::read_dir(cache_root)
        .ok()?
        .flatten()
        .filter(|entry| entry.path().join("package").join(manifest).exists())
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let parsed = Version::parse(&name).ok()?;
            req.matches(&parsed).then_some((parsed, name))
        })
        .max_by(|(left, _), (right, _)| left.cmp(right))
        .map(|(_, name)| name)
}

fn latest_npm_version(output: &[u8], package_spec: &str) -> Result<String> {
    let versions: NpmViewVersions = serde_json::from_slice(output)
        .with_context(|| format!("npm view {package_spec} returned invalid JSON"))?;
    let versions = match versions {
        NpmViewVersions::One(version) => vec![version],
        NpmViewVersions::Many(versions) => versions,
    };

    versions
        .into_iter()
        .map(|version| match Version::parse(&version) {
            Ok(parsed) => Ok((parsed, version)),
            Err(err) => Err(err).with_context(|| {
                format!("npm view {package_spec} returned a non-semver version: {version}")
            }),
        })
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .max_by(|(left, _), (right, _)| left.cmp(right))
        .map(|(_, version)| version)
        .ok_or_else(|| anyhow!("npm view {package_spec} returned an empty version list"))
}

fn sanitize_package_name(package: &str) -> String {
    package
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{cached_version_matching, check_package, latest_npm_version};
    use std::fs;

    #[test]
    fn a_plugin_package_brings_what_a_plugin_build_writes() {
        let package = tempfile::tempdir().unwrap();
        let check = || check_package(package.path(), "pay@1.0.0", "lxplugin.json", "dist-plugin");
        fs::write(package.path().join("lxplugin.json"), "{}").unwrap();
        fs::create_dir(package.path().join("dist")).unwrap();
        assert_eq!(
            check().unwrap_err().to_string(),
            "package pay@1.0.0 must contain prebuilt dist-plugin/"
        );
        fs::create_dir(package.path().join("dist-plugin")).unwrap();
        check().unwrap();
    }

    #[test]
    fn npm_view_single_version_is_accepted() {
        assert_eq!(
            latest_npm_version(br#""0.11.2""#, "@lingxia/example@latest").unwrap(),
            "0.11.2"
        );
    }

    #[test]
    fn npm_view_range_uses_highest_matching_version() {
        assert_eq!(
            latest_npm_version(
                br#"["0.11.0", "0.11.3", "0.11.2"]"#,
                "@lingxia/example@~0.11.0"
            )
            .unwrap(),
            "0.11.3"
        );
    }

    #[test]
    fn cached_fallback_picks_the_newest_unpacked_match() {
        let cache_root = tempfile::tempdir().unwrap();
        for version in ["0.10.9", "0.11.0", "0.11.1", "0.12.0"] {
            let dir = cache_root.path().join(version).join("package");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("lxapp.json"), "{}").unwrap();
        }
        // Present in the cache but never finished unpacking.
        fs::create_dir_all(cache_root.path().join("0.11.2").join("package")).unwrap();

        assert_eq!(
            cached_version_matching(cache_root.path(), "~0.11.0", "lxapp.json").as_deref(),
            Some("0.11.1")
        );
        assert_eq!(
            cached_version_matching(cache_root.path(), "~0.13.0", "lxapp.json"),
            None
        );
        // An lxplugin cache entry holds lxplugin.json, not lxapp.json.
        assert_eq!(
            cached_version_matching(cache_root.path(), "~0.11.0", "lxplugin.json"),
            None
        );
    }
}
