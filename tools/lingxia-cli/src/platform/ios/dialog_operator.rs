//! The iOS dialog operator's artifact: an XCUITest runner built from the
//! sources in this CLI, signed by the team that signed the app, cached per
//! (sources, team, Xcode, phone).

use crate::platform::apple::mobileprovision;
use anyhow::{Context, Result, bail};
use sha2::Digest;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SOURCE: &str =
    include_str!("../../../../../lingxia-sdk/apple/dialog-operator/DialogOperator.swift");
const PROJECT: &str =
    include_str!("../../../../../lingxia-sdk/apple/dialog-operator/project.pbxproj.tmpl");
const TARGET: &str = "LingXiaDialogOperator";
const BUILD_WITHIN: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Runner {
    pub xctestrun: PathBuf,
    /// Compiled into the runner, which reports it.
    pub build: String,
}

/// The process groups this session's `xcodebuild`s run in, so none outlives it.
#[derive(Default)]
pub(crate) struct Groups(Mutex<(bool, Vec<i32>)>);

impl Groups {
    /// Spawn `command` in a group of its own; refused once the session ends.
    pub(crate) fn spawn(&self, command: &mut Command) -> Result<Child> {
        let mut groups = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if groups.0 {
            bail!("the dev session is stopping");
        }
        let child = command
            .process_group(0)
            .stdin(Stdio::null())
            .spawn()
            .context("running xcodebuild")?;
        groups.1.push(child.id() as i32);
        Ok(child)
    }

    /// End `child` and what it started: by itself within `grace`, asked, then killed.
    pub(crate) fn end(&self, child: &mut Child, grace: Duration) {
        let group = child.id() as i32;
        if !exits_within(child, grace) {
            signal(group, libc::SIGTERM);
            exits_within(child, Duration::from_secs(1));
        }
        // What the leader left behind, too.
        signal(group, libc::SIGKILL);
        let _ = child.wait();
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .1
            .retain(|other| *other != group);
    }

    pub(crate) fn kill_all(&self) {
        let mut groups = self.0.lock().unwrap_or_else(|p| p.into_inner());
        groups.0 = true;
        for group in groups.1.drain(..) {
            signal(group, libc::SIGKILL);
        }
    }
}

fn signal(group: i32, signal: i32) {
    // SAFETY: plain syscall; a group that is gone answers ESRCH.
    unsafe { libc::kill(-group, signal) };
}

fn exits_within(child: &mut Child, within: Duration) -> bool {
    let deadline = Instant::now() + within;
    loop {
        match child.try_wait() {
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            Ok(None) => return false,
            _ => return true,
        }
    }
}

/// The runner's own bundle id; one per team, as App IDs are.
pub(crate) fn bundle_id(team: &str) -> String {
    format!("app.lingxia.dialog-operator.{}", team.to_ascii_lowercase())
}

/// Reuse the cached runner or build it; the caller runs this off any wait.
pub(crate) fn prepare(team: &str, udid: &str, groups: &Arc<Groups>) -> Result<Runner> {
    let build = build_id(team, udid)?;
    let root = crate::state_root::lingxia_state_dir()?
        .join("cache")
        .join("dialog-operator")
        .join("ios");
    let dir = root.join(&build);
    let runner = Runner {
        xctestrun: dir.join(format!("{TARGET}.xctestrun")),
        build: build.clone(),
    };
    fs::create_dir_all(&root)?;
    // Two sessions build once.
    let lock = fs::File::create(root.join("build.lock"))?;
    lock.lock().context("locking the dialog operator build")?;
    if runner.xctestrun.is_file() && signed_for(&dir, udid) {
        return Ok(runner);
    }
    let _ = fs::remove_dir_all(&dir);
    let work = tempfile::Builder::new()
        .prefix("build-")
        .tempdir_in(&root)
        .context("creating the build directory")?;
    let project = work.path().join("Operator.xcodeproj");
    fs::create_dir(&project)?;
    fs::write(
        work.path().join("DialogOperator.swift"),
        SOURCE.replace("{{BUILD}}", &build),
    )?;
    fs::write(
        project.join("project.pbxproj"),
        PROJECT
            .replace("{{DEVELOPMENT_TEAM}}", team)
            .replace("{{BUNDLE_ID}}", &bundle_id(team)),
    )?;
    let log_path = root.join("build.log");
    let log = fs::File::create(&log_path)?;
    let out = work.path().join("out");
    // `-target` with `-sdk` needs no simulator runtime.
    let mut child = groups.spawn(
        Command::new("xcodebuild")
            .arg("-project")
            .arg(&project)
            .args(["-target", TARGET, "-configuration", "Debug"])
            .args(["-sdk", "iphoneos", "-allowProvisioningUpdates"])
            .arg(format!("SYMROOT={}", out.display()))
            .arg(format!("OBJROOT={}", work.path().join("obj").display()))
            .arg("build")
            .stdout(log.try_clone()?)
            .stderr(log),
    )?;
    let done = exits_within(&mut child, BUILD_WITHIN);
    let status = child.try_wait().ok().flatten();
    groups.end(&mut child, Duration::ZERO);
    if !status.is_some_and(|status| status.success()) {
        let log = fs::read_to_string(&log_path).unwrap_or_default();
        let why = if done {
            build_failure(&log, team)
        } else {
            format!("xcodebuild took over {}s", BUILD_WITHIN.as_secs())
        };
        bail!("{why}\nlog: {}", log_path.display());
    }
    let products = out.join("Debug-iphoneos");
    if !products.join(format!("{TARGET}-Runner.app")).is_dir() {
        bail!("xcodebuild made no {TARGET}-Runner.app");
    }
    write_xctestrun(
        &products.join(format!("{TARGET}.xctestrun")),
        &bundle_id(team),
    )?;
    fs::rename(&products, &dir).with_context(|| format!("storing {}", dir.display()))?;
    Ok(runner)
}

fn build_id(team: &str, udid: &str) -> Result<String> {
    let xcode = Command::new("xcodebuild")
        .arg("-version")
        .stdin(Stdio::null())
        .output()
        .context("running xcodebuild")?;
    if !xcode.status.success() {
        bail!("the dialog operator needs full Xcode: `xcodebuild -version` failed");
    }
    let mut hasher = sha2::Sha256::new();
    for part in [
        SOURCE.as_bytes(),
        PROJECT.as_bytes(),
        team.as_bytes(),
        udid.as_bytes(),
        &xcode.stdout,
    ] {
        hasher.update((part.len() as u64).to_be_bytes());
        hasher.update(part);
    }
    Ok(crate::commands::dev::operator::frame::hex(
        &hasher.finalize(),
    ))
}

/// The cached runner's profile still covers the phone; a free team's lasts a week.
fn signed_for(dir: &Path, udid: &str) -> bool {
    let profile = dir.join(format!("{TARGET}-Runner.app/embedded.mobileprovision"));
    fs::read(profile)
        .ok()
        .and_then(|data| mobileprovision::decode_plist(&data).ok())
        .is_some_and(|profile| profile_covers(&profile, udid, std::time::SystemTime::now()))
}

fn profile_covers(profile: &plist::Value, udid: &str, now: std::time::SystemTime) -> bool {
    let Some(profile) = profile.as_dictionary() else {
        return false;
    };
    let live = profile
        .get("ExpirationDate")
        .and_then(plist::Value::as_date)
        .is_some_and(|date| std::time::SystemTime::from(date) > now);
    let named = profile
        .get("ProvisionedDevices")
        .and_then(plist::Value::as_array)
        .is_some_and(|devices| {
            devices
                .iter()
                .any(|device| device.as_string() == Some(udid))
        });
    live && named
}

fn build_failure(log: &str, team: &str) -> String {
    let account = [
        "No Account",
        "No profiles for",
        "requires a provisioning profile",
        "No signing certificate",
    ];
    if account.iter().any(|text| log.contains(text)) {
        return format!(
            "Xcode cannot sign for team {team}: add its account in Xcode > Settings > Accounts, \
             and connect the iPhone once with Xcode open"
        );
    }
    let errors: Vec<&str> = log
        .lines()
        .filter(|line| line.contains("error:"))
        .take(5)
        .collect();
    format!("xcodebuild failed: {}", errors.join("\n"))
}

fn write_xctestrun(path: &Path, bundle_id: &str) -> Result<()> {
    use plist::{Dictionary, Value};
    let mut target = Dictionary::new();
    for (key, value) in [
        ("BlueprintName", TARGET.to_string()),
        ("ProductModuleName", TARGET.to_string()),
        (
            "TestBundlePath",
            format!("__TESTHOST__/PlugIns/{TARGET}.xctest"),
        ),
        ("TestHostBundleIdentifier", format!("{bundle_id}.xctrunner")),
        ("TestHostPath", format!("__TESTROOT__/{TARGET}-Runner.app")),
        ("SystemAttachmentLifetime", "deleteAlways".to_string()),
        ("UserAttachmentLifetime", "deleteAlways".to_string()),
    ] {
        target.insert(key.into(), value.into());
    }
    target.insert("IsUITestBundle".into(), true.into());
    target.insert("UseUITargetAppProvidedByTests".into(), true.into());
    let mut root = Dictionary::new();
    root.insert(TARGET.into(), Value::Dictionary(target));
    Value::Dictionary(root)
        .to_file_xml(path)
        .with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_ends_with_what_it_started_and_none_starts_after() {
        let groups = Groups::default();
        // The leader ignores SIGTERM and leaves a child of its own.
        let mut command = Command::new("sh");
        command.args(["-c", "trap '' TERM; sleep 60 & wait; sleep 60"]);
        let mut child = groups.spawn(&mut command).unwrap();
        let group = child.id() as i32;
        std::thread::sleep(Duration::from_millis(200));
        groups.end(&mut child, Duration::ZERO);
        let deadline = Instant::now() + Duration::from_secs(5);
        // SAFETY: signal 0 only asks whether the group exists.
        while unsafe { libc::kill(-group, 0) } == 0 {
            assert!(Instant::now() < deadline, "the group outlived its end");
            std::thread::sleep(Duration::from_millis(20));
        }
        groups.kill_all();
        assert!(groups.spawn(&mut Command::new("true")).is_err());
    }

    #[test]
    fn a_profile_covers_a_named_phone_until_it_expires() {
        let at = |secs| std::time::UNIX_EPOCH + Duration::from_secs(secs);
        let mut profile = plist::Dictionary::new();
        profile.insert("ExpirationDate".into(), plist::Value::Date(at(1000).into()));
        profile.insert(
            "ProvisionedDevices".into(),
            vec![plist::Value::from("A")].into(),
        );
        let profile = plist::Value::Dictionary(profile);
        assert!(profile_covers(&profile, "A", at(999)));
        assert!(!profile_covers(&profile, "A", at(1001)));
        assert!(!profile_covers(&profile, "B", at(999)));
    }
}
