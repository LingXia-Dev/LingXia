//! Minimal iOS XCUITest companion harness builder, cache, and launcher.
//!
//! Generates a minimal `.xcodeproj` in a cache directory from the embedded
//! Swift source and `project.pbxproj.tmpl`, builds it once with
//! `xcodebuild build-for-testing -allowProvisioningUpdates`, and caches the
//! resulting `.xctestrun` + `*-Runner.app` by `(source, team_id, bundle_id)`
//! hash so app rebuilds never trigger a harness rebuild.

use anyhow::{Context, Result, bail};
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const HARNESS_SWIFT: &str =
    include_str!("../../../../../lingxia-sdk/apple/harness/HarnessUITests.swift");
const PBXPROJ_TMPL: &str =
    include_str!("../../../../../lingxia-sdk/apple/harness/project.pbxproj.tmpl");

/// Build (or reuse cached) iOS XCUITest companion runner and return the `.xctestrun` path.
pub fn ensure_built(
    cache_root: &Path,
    team_id: &str,
    bundle_id: &str,
    destination: &str,
) -> Result<PathBuf> {
    let mut hasher = DefaultHasher::new();
    HARNESS_SWIFT.hash(&mut hasher);
    PBXPROJ_TMPL.hash(&mut hasher);
    team_id.hash(&mut hasher);
    bundle_id.hash(&mut hasher);
    destination.hash(&mut hasher);
    let key = format!("{:016x}", hasher.finish());

    let work_dir = cache_root.join("ios-harness").join(&key);
    let derived = work_dir.join("derived");
    if let Some(existing) = find_xctestrun(&derived) {
        return Ok(existing);
    }

    let proj_dir = work_dir.join("LingXiaHarness.xcodeproj");
    fs::create_dir_all(&proj_dir)
        .with_context(|| format!("failed to create {}", proj_dir.display()))?;
    fs::write(work_dir.join("HarnessUITests.swift"), HARNESS_SWIFT)?;
    let pbxproj = PBXPROJ_TMPL
        .replace("{{DEVELOPMENT_TEAM}}", team_id)
        .replace("{{BUNDLE_ID}}", bundle_id);
    fs::write(proj_dir.join("project.pbxproj"), pbxproj)?;

    let status = Command::new("xcodebuild")
        .arg("build-for-testing")
        .arg("-project")
        .arg(&proj_dir)
        .arg("-target")
        .arg("LingXiaHarnessUITests")
        .arg("-configuration")
        .arg("Debug")
        .arg("-destination")
        .arg(destination)
        .arg("-derivedDataPath")
        .arg(&derived)
        .arg("-allowProvisioningUpdates")
        .status()
        .context("failed to invoke xcodebuild build-for-testing")?;
    if !status.success() {
        bail!("xcodebuild build-for-testing failed with status {status}");
    }

    find_xctestrun(&derived)
        .context("xcodebuild build-for-testing succeeded but produced no .xctestrun file")
}

/// Launch the cached XCUITest companion runner on `udid` without rebuilding.
pub fn spawn_runner(xctestrun: &Path, udid: &str) -> Result<Child> {
    Command::new("xcodebuild")
        .arg("test-without-building")
        .arg("-xctestrun")
        .arg(xctestrun)
        .arg("-destination")
        .arg(format!("id={udid}"))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .context("failed to launch iOS XCUITest companion runner")
}

/// Bring a suspended or backgrounded iOS app back to the foreground via `xcrun devicectl`.
pub fn focus_app(udid: &str, bundle_id: &str) -> Result<()> {
    let status = Command::new("xcrun")
        .args([
            "devicectl",
            "device",
            "process",
            "launch",
            "--device",
            udid,
            bundle_id,
        ])
        .status()
        .context("failed to invoke xcrun devicectl")?;
    if !status.success() {
        bail!("xcrun devicectl process launch failed for {bundle_id} on {udid}");
    }
    Ok(())
}

fn find_xctestrun(derived: &Path) -> Option<PathBuf> {
    let products = derived.join("Build").join("Products");
    let entries = fs::read_dir(products).ok()?;
    entries.flatten().find_map(|entry| {
        let path = entry.path();
        (path.extension().and_then(|e| e.to_str()) == Some("xctestrun")).then_some(path)
    })
}
