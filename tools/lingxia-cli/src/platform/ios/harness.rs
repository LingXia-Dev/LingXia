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
    _destination: &str,
) -> Result<PathBuf> {
    let mut hasher = DefaultHasher::new();
    HARNESS_SWIFT.hash(&mut hasher);
    PBXPROJ_TMPL.hash(&mut hasher);
    team_id.hash(&mut hasher);
    bundle_id.hash(&mut hasher);
    let key = format!("{:016x}", hasher.finish());

    let work_dir = cache_root.join("ios-harness").join(&key);
    let build_dir = work_dir.join("build");
    let products_dir = build_dir.join("Debug-iphoneos");
    let xctestrun = products_dir.join("LingXiaHarness.xctestrun");
    if xctestrun.is_file()
        && products_dir
            .join("LingXiaHarnessUITests-Runner.app")
            .is_dir()
    {
        return Ok(xctestrun);
    }

    let proj_dir = work_dir.join("LingXiaHarness.xcodeproj");
    fs::create_dir_all(&proj_dir)
        .with_context(|| format!("failed to create {}", proj_dir.display()))?;
    fs::write(work_dir.join("HarnessUITests.swift"), HARNESS_SWIFT)?;
    let pbxproj = PBXPROJ_TMPL
        .replace("{{DEVELOPMENT_TEAM}}", team_id)
        .replace("{{BUNDLE_ID}}", bundle_id);
    fs::write(proj_dir.join("project.pbxproj"), pbxproj)?;

    // Build with `-target` + `-sdk iphoneos` so Xcode uses the bundled iPhoneOS SDK
    // without requiring the multi-gigabyte downloadable Simulator runtime.
    let status = Command::new("xcodebuild")
        .arg("-project")
        .arg(&proj_dir)
        .arg("-target")
        .arg("LingXiaHarnessUITests")
        .arg("-configuration")
        .arg("Debug")
        .arg("-sdk")
        .arg("iphoneos")
        .arg(format!("SYMROOT={}", build_dir.display()))
        .arg("-allowProvisioningUpdates")
        .arg("build")
        .status()
        .context("failed to invoke xcodebuild for iOS XCUITest harness")?;
    if !status.success() {
        bail!("xcodebuild failed for iOS XCUITest harness with status {status}");
    }

    let runner_app = products_dir.join("LingXiaHarnessUITests-Runner.app");
    if !runner_app.is_dir() {
        bail!(
            "xcodebuild succeeded but {} was not produced",
            runner_app.display()
        );
    }

    let xctestrun_plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>LingXiaHarnessUITests</key>
  <dict>
    <key>BlueprintName</key>
    <string>LingXiaHarnessUITests</string>
    <key>IsUITestBundle</key>
    <true/>
    <key>ProductModuleName</key>
    <string>LingXiaHarnessUITests</string>
    <key>RunOrder</key>
    <integer>0</integer>
    <key>SystemAttachmentLifetime</key>
    <string>deleteOnSuccess</string>
    <key>TestBundlePath</key>
    <string>__TESTHOST__/PlugIns/LingXiaHarnessUITests.xctest</string>
    <key>TestHostBundleIdentifier</key>
    <string>{bundle_id}.xctrunner</string>
    <key>TestHostPath</key>
    <string>__TESTROOT__/LingXiaHarnessUITests-Runner.app</string>
    <key>TestingEnvironmentVariables</key>
    <dict>
      <key>LINGXIA_HARNESS_PORT</key>
      <string>8100</string>
    </dict>
    <key>UseUITargetAppProvidedByTests</key>
    <true/>
    <key>UserAttachmentLifetime</key>
    <string>deleteOnSuccess</string>
  </dict>
</dict>
</plist>
"#
    );
    fs::write(&xctestrun, xctestrun_plist)?;
    Ok(xctestrun)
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
