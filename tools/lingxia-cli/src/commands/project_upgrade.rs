//! `lingxia upgrade` inside a project: after the CLI half, compare the
//! project's LingXia line (major.minor of npm / crate / SDK pins) with this
//! CLI. A newer line is printed and offered as a prompt; `--yes` applies
//! without asking. Exact View asset pins also follow SDK patches.
//!
//! Pins the project owns, rewritten string-level so formatting stays put:
//! `@lingxia/*` npm ranges, `@liulidesign/*` ones (to the Liuli line this CLI
//! scaffolds), managed LingXia crate requirements in local Cargo manifests
//! (inline or expanded dependency tables), the `lingxia-windows-sdk` +
//! `lingxia-windows-build` crate reqs, and the gradle `lingxia.sdkVersion`
//! fallback.
//!
//! SDK packages differ by platform and are fetched (or lock-refreshed) here
//! rather than waiting for the next `lingxia build`:
//! - Android: Maven zip into `~/.lingxia/sdk/android-maven/<ver>/`
//! - Apple: source zip into `~/.lingxia/sdk/apple/<ver>/`, then point
//!   `ios/` and `macos/` `Package.swift` at it
//! - Windows: `cargo update -p lingxia-windows-sdk` / `-p lingxia-windows-build`
//! - Harmony: HAR into `~/.lingxia/sdk/harmony/<ver>/`
//!
//! In-workspace checkouts already have the SDK as source paths; those are
//! left alone.

use crate::sdk_cache::{self, SdkPlatform};
use anyhow::{Context, Result};
use colored::Colorize;
use dialoguer::{Confirm, theme::ColorfulTheme};
use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::Command;

use lingxia_control_protocol::dev_session::compat::{
    SDK_CRATES, cargo_dependency_req, cargo_table_name, gradle_sdk_fallback, is_cargo_crate_table,
    is_cargo_dependency_table, walk_named,
};

/// Exit code for `--check` when the project is behind (mirrors the CLI
/// self-upgrade `--check` convention).
const EXIT_UPGRADE_AVAILABLE: i32 = 10;
const EXIT_CONFIRMATION_REQUIRED: i32 = 1;

/// The project root for upgrade purposes. A host ancestor owns any embedded
/// lxapp or plugin below it.
pub fn find_project_root() -> Option<PathBuf> {
    find_project_root_from(&std::env::current_dir().ok()?)
}

pub(crate) fn find_project_root_from(start: &Path) -> Option<PathBuf> {
    let mut standalone = None;
    for dir in start.ancestors() {
        if dir.join(crate::config::HOST_CONFIG_FILE).is_file() {
            return Some(dir.to_path_buf());
        }
        if standalone.is_none()
            && (dir.join("lxapp.json").is_file() || dir.join("lxplugin.json").is_file())
        {
            standalone = Some(dir.to_path_buf());
        }
    }
    standalone
}

/// One planned file rewrite, with human-readable change lines.
struct Edit {
    path: PathBuf,
    new_content: String,
    changes: Vec<String>,
    /// Re-run `npm install` in this file's directory after writing.
    refresh_npm: bool,
    /// `cargo update -p <name>` in this file's directory after writing.
    cargo_update: Vec<String>,
}

/// Platform SDK work that is not a source-file rewrite.
enum SdkStep {
    Fetch { platform: SdkPlatform, cached: bool },
    LinkApple { dir: PathBuf },
}

struct UpgradePlan {
    /// Every pin, for a project on an older line; on this CLI's own, outdated View assets and Liuli ranges.
    edits: Vec<Edit>,
    /// App and plugin floors; pending even when the pins are already current.
    min_runtime_edits: Vec<Edit>,
    sdk_steps: Vec<SdkStep>,
    sdk_version: String,
    project_line: Option<(u64, u64)>,
    cli_line: Option<(u64, u64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProjectConfirmation {
    Accepted,
    Declined,
    Required,
}

impl UpgradePlan {
    /// Newer CLI major.minor than the oldest project pin. Same-line patches
    /// (and a project that is ahead) are not a new version.
    fn line_behind(&self) -> bool {
        is_line_behind(self.project_line, self.cli_line)
    }

    /// An SDK package the pins already name is missing from the cache, or an
    /// Apple manifest still has to be pointed at it.
    fn sdk_pending(&self) -> bool {
        self.sdk_steps
            .iter()
            .any(|step| step.is_pending(&self.sdk_version))
    }
}

pub fn execute(root: &Path, check: bool, yes: bool) -> Result<i32> {
    // A pinned project's line is the lock's: moving it to this CLI's line
    // would leave requirements the pinned crates no longer satisfy, and cargo
    // would quietly go back to crates.io.
    if let Some(lock) = crate::pin::read(root)? {
        let pinned = lock.lingxia;
        let release = match crate::pin::against_release(&pinned) {
            Ok(crate::pin::AgainstRelease::Superseded { release }) => release,
            Ok(crate::pin::AgainstRelease::Kept { reason }) => {
                println!(
                    "  lingxia.lock: kept at {} ({reason}); `lingxia pin <ref>` moves it",
                    pinned.short_commit()
                );
                return Ok(0);
            }
            Err(err) => {
                println!(
                    "  lingxia.lock: kept at {}; could not check it against this release: {err}",
                    pinned.short_commit()
                );
                return Ok(0);
            }
        };
        println!(
            "  lingxia.lock: {} is in {release}; the pin is no longer needed",
            pinned.short_commit()
        );
        if check {
            println!(
                "{} Run `lingxia upgrade` to drop the pin and follow the release.",
                "!".yellow()
            );
            return Ok(EXIT_UPGRADE_AVAILABLE);
        }
        // Declining keeps the pin: the project's own line may predate the
        // pinned commit, and dropping it alone would lose what it pinned.
        let question = format!("Drop the pin and follow {release}?");
        match confirm(
            yes,
            &format!("drop the pin and follow {release}"),
            &question,
        ) {
            ProjectConfirmation::Accepted => {}
            ProjectConfirmation::Declined => {
                println!("  Kept the pin.");
                return Ok(0);
            }
            ProjectConfirmation::Required => return Ok(EXIT_CONFIRMATION_REQUIRED),
        }
        crate::pin::clear(root)?;
        println!("  removed lingxia.lock, its Cargo.toml patches and .lingxia/lingxia-src");
        return execute(root, check, true);
    }
    let prepared = build_plan(root)?;
    report_plan(root, &prepared);
    let pin = pin_edit(root, prepared.cli_line);
    if let Some((from, to)) = &pin {
        println!(
            "  {}  {} -> {to}",
            crate::toolchain::PIN_FILE,
            from.as_deref().unwrap_or("none")
        );
    }

    if prepared.edits.is_empty() && !prepared.line_behind() {
        // The pins already follow this CLI: the pin file follows them, as minRuntime does.
        if let Some((_, to)) = &pin
            && !check
        {
            crate::toolchain::write_pin(root, to)?;
            println!(
                "{} {} set to {to}.",
                "✓".green(),
                crate::toolchain::PIN_FILE
            );
        }
        if !prepared.sdk_pending()
            && prepared.min_runtime_edits.is_empty()
            && (pin.is_none() || !check)
        {
            println!("  {}", "up to date".green());
            return Ok(0);
        }
        // The pins are current but the project is incomplete for its own line
        // (an SDK fetch never landed, or an lxapp has no floor yet). Finish
        // it: there is no version change here to report or confirm.
        if check {
            println!();
            println!(
                "{} The project is incomplete for its LingXia line; run `lingxia upgrade` to finish it.",
                "!".yellow()
            );
            return Ok(EXIT_UPGRADE_AVAILABLE);
        }
        write_edits(&prepared.min_runtime_edits)?;
        if !prepared.min_runtime_edits.is_empty() {
            println!();
            println!("{} minRuntime updated.", "✓".green());
        }
        let failures = apply_sdk_steps(root, &prepared.sdk_steps, &prepared.sdk_version);
        if !failures.is_empty() {
            anyhow::bail!("Project upgrade incomplete: {}", failures.join("; "));
        }
        return Ok(0);
    }

    if check {
        println!();
        println!(
            "{} Project dependencies have updates. Run `lingxia upgrade` and confirm to apply.",
            "!".yellow()
        );
        return Ok(EXIT_UPGRADE_AVAILABLE);
    }

    match confirm_project_upgrade(&prepared, yes) {
        ProjectConfirmation::Accepted => {}
        ProjectConfirmation::Declined => {
            println!("  Skipped project pins and SDK packages.");
            return Ok(0);
        }
        ProjectConfirmation::Required => {
            println!("  Skipped project pins and SDK packages.");
            return Ok(EXIT_CONFIRMATION_REQUIRED);
        }
    }

    apply_plan(root, &prepared)?;
    if let Some((_, to)) = &pin {
        crate::toolchain::write_pin(root, to)?;
        println!(
            "{} {} set to {to}.",
            "✓".green(),
            crate::toolchain::PIN_FILE
        );
    }
    Ok(0)
}

/// The project's `.lingxia-version` moved to `cli_line`: (what it says, the line pin), when it
/// names another line or is missing. An exact release on the same line is the user's and stays.
fn pin_edit(
    root: &Path,
    cli_line: Option<(u64, u64)>,
) -> Option<(Option<String>, crate::toolchain::Pin)> {
    let (major, minor) = cli_line?;
    let file = root.join(crate::toolchain::PIN_FILE);
    let current = file
        .is_file()
        .then(|| crate::toolchain::read_pin(&file).ok())
        .flatten();
    let same_line = match &current {
        Some(crate::toolchain::Pin::Line(a, b)) => (*a, *b) == (major, minor),
        Some(crate::toolchain::Pin::Exact(v)) => (v.major, v.minor) == (major, minor),
        None => false,
    };
    (!same_line).then(|| {
        (
            current.map(|pin| pin.to_string()),
            crate::toolchain::Pin::Line(major, minor),
        )
    })
}

fn build_plan(root: &Path) -> Result<UpgradePlan> {
    let sdk_version = crate::versions::current_versions().sdk;
    let in_workspace = crate::platform::is_inside_lingxia_workspace(root);
    let project_line = project_compat_line(root);
    let cli_line = cli_compat_line();
    Ok(UpgradePlan {
        edits: if is_line_behind(project_line, cli_line) {
            plan(root)?
        } else if project_line == cli_line {
            plan_npm(root, false)?
        } else {
            Vec::new()
        },
        min_runtime_edits: plan_min_runtime(root)?,
        sdk_steps: collect_sdk_steps(root, in_workspace, &sdk_version),
        sdk_version,
        project_line,
        cli_line,
    })
}

fn report_plan(root: &Path, prepared: &UpgradePlan) {
    println!();
    println!("{}", "LingXia project".bold());
    println!("  root       {}", root.display());
    match (prepared.project_line, prepared.cli_line) {
        (Some(project), Some(cli)) => {
            println!("  project    {}.{}", project.0, project.1);
            println!("  CLI        {}.{}", cli.0, cli.1);
        }
        (_, Some(cli)) => {
            println!("  CLI        {}.{}", cli.0, cli.1);
        }
        _ => {}
    }

    let pending_sdk = prepared.sdk_pending();
    let line_behind = prepared.line_behind();
    if !line_behind
        && !pending_sdk
        && prepared.edits.is_empty()
        && prepared.min_runtime_edits.is_empty()
    {
        return;
    }

    if !prepared.edits.is_empty() || !prepared.min_runtime_edits.is_empty() {
        println!();
        for edit in prepared.edits.iter().chain(&prepared.min_runtime_edits) {
            println!(
                "  {}",
                edit.path.strip_prefix(root).unwrap_or(&edit.path).display()
            );
            for change in &edit.changes {
                println!("    {change}");
            }
            if !edit.cargo_update.is_empty() {
                println!("    cargo update -p {}", edit.cargo_update.join(" -p "));
            }
        }
    }

    if pending_sdk {
        println!();
        println!("  {}", "SDK packages".bold());
        for step in &prepared.sdk_steps {
            if !step.is_pending(&prepared.sdk_version) {
                continue;
            }
            print_sdk_step(root, step, &prepared.sdk_version);
        }
    }
}

fn confirm_project_upgrade(prepared: &UpgradePlan, yes: bool) -> ProjectConfirmation {
    let (what, from, to) = match (prepared.project_line, prepared.cli_line) {
        (Some(project), Some(cli)) if prepared.line_behind() => (
            "pins and SDK packages",
            format!(" from {}.{}", project.0, project.1),
            format!("{}.{}", cli.0, cli.1),
        ),
        _ => {
            return confirm(
                yes,
                "upgrade project dependencies",
                "Apply the dependency updates listed above?",
            );
        }
    };
    confirm(
        yes,
        &format!("upgrade {what}{from} to {to}"),
        &format!("Upgrade this project's {what}{from} to {to}?"),
    )
}

/// Asks `question`; without a terminal to ask in, `--yes` is what does `action`.
fn confirm(yes: bool, action: &str, question: &str) -> ProjectConfirmation {
    if let Some(confirmation) = confirmation_without_prompt(yes, std::io::stdin().is_terminal()) {
        if confirmation == ProjectConfirmation::Required {
            println!(
                "  {} Re-run in a terminal or pass --yes to {action}.",
                "!".yellow()
            );
        }
        return confirmation;
    }
    if Confirm::with_theme(&ColorfulTheme::default())
        .with_prompt(question)
        .default(true)
        .interact()
        .unwrap_or(false)
    {
        ProjectConfirmation::Accepted
    } else {
        ProjectConfirmation::Declined
    }
}

fn confirmation_without_prompt(yes: bool, stdin_is_terminal: bool) -> Option<ProjectConfirmation> {
    if yes {
        Some(ProjectConfirmation::Accepted)
    } else if !stdin_is_terminal {
        Some(ProjectConfirmation::Required)
    } else {
        None
    }
}

fn apply_plan(root: &Path, prepared: &UpgradePlan) -> Result<()> {
    let mut npm_dirs = Vec::new();
    let mut cargo_dirs: Vec<(PathBuf, Vec<String>)> = Vec::new();
    let mut operation_failures = Vec::new();
    write_edits(&prepared.edits)?;
    write_edits(&prepared.min_runtime_edits)?;
    for edit in &prepared.edits {
        if edit.refresh_npm
            && let Some(dir) = edit.path.parent()
        {
            npm_dirs.push(dir.to_path_buf());
        }
        if !edit.cargo_update.is_empty()
            && let Some(dir) = edit.path.parent()
        {
            cargo_dirs.push((dir.to_path_buf(), edit.cargo_update.clone()));
        }
    }
    if !prepared.edits.is_empty() || !prepared.min_runtime_edits.is_empty() {
        println!();
        println!("{} Project pins updated.", "✓".green());
    }

    if npm_dirs.is_empty() && root.join("package.json").is_file() {
        npm_dirs.push(root.to_path_buf());
    }

    for dir in npm_dirs {
        println!("  refreshing lockfile in {} …", dir.display());
        let status = Command::new(crate::npm::command())
            .arg("install")
            .current_dir(&dir)
            .status();
        match status {
            Ok(status) if status.success() => {}
            Ok(status) => {
                println!(
                    "  {} `npm install` failed with {status} in {}; run it manually.",
                    "!".yellow(),
                    dir.display()
                );
                operation_failures.push(format!("npm install in {} ({status})", dir.display()));
            }
            Err(err) => {
                println!(
                    "  {} Could not run `npm install` in {}: {err}",
                    "!".yellow(),
                    dir.display()
                );
                operation_failures.push(format!("npm install in {} ({err})", dir.display()));
            }
        }
    }

    for (dir, packages) in cargo_dirs {
        let mut cmd = Command::new("cargo");
        cmd.arg("update");
        for package in &packages {
            cmd.arg("-p").arg(package);
        }
        println!(
            "  cargo update -p {} in {} …",
            packages.join(" -p "),
            dir.display()
        );
        match cmd.current_dir(&dir).status() {
            Ok(status) if status.success() => {}
            Ok(status) => {
                println!(
                    "  {} `cargo update` failed with {status} in {}; run it manually.",
                    "!".yellow(),
                    dir.display()
                );
                operation_failures.push(format!("cargo update in {} ({status})", dir.display()));
            }
            Err(err) => {
                println!(
                    "  {} Could not run `cargo update` in {}: {err}",
                    "!".yellow(),
                    dir.display()
                );
                operation_failures.push(format!("cargo update in {} ({err})", dir.display()));
            }
        }
    }

    operation_failures.extend(apply_sdk_steps(
        root,
        &prepared.sdk_steps,
        &prepared.sdk_version,
    ));
    if !operation_failures.is_empty() {
        anyhow::bail!(
            "Project upgrade incomplete: {}",
            operation_failures.join("; ")
        );
    }
    Ok(())
}

fn plan(root: &Path) -> Result<Vec<Edit>> {
    let mut edits = plan_npm(root, true)?;
    edits.extend(plan_native_pins(
        root,
        &crate::versions::cargo_compat_req(),
        &crate::versions::current_versions().sdk,
    )?);
    Ok(edits)
}

/// The npm ranges to move: with `lingxia` every `@lingxia/*` one, and always the Liuli ones on
/// an older line than this CLI scaffolds. Liuli peers on one LingXia line: left behind, the next
/// build refuses the pair.
fn plan_npm(root: &Path, lingxia: bool) -> Result<Vec<Edit>> {
    let liuli_range = crate::versions::liuli_range();
    let liuli_line = major_minor(&liuli_range);
    let mut edits = Vec::new();
    for package_json in find_package_jsons(root) {
        let content = fs::read_to_string(&package_json)
            .with_context(|| format!("read {}", package_json.display()))?;
        let (content, mut changes) = rewrite_npm_ranges(
            &content,
            LINGXIA,
            &crate::versions::npm_compat_range(),
            |_| lingxia,
        );
        let (new_content, liuli) = rewrite_npm_ranges(&content, LIULI, &liuli_range, |spec| {
            is_line_behind(major_minor(spec), liuli_line)
        });
        changes.extend(liuli);
        if !changes.is_empty() {
            edits.push(Edit {
                path: package_json,
                new_content,
                changes,
                refresh_npm: true,
                cargo_update: Vec::new(),
            });
        }
    }
    Ok(edits)
}

/// Crate requirements and the gradle SDK fallback set to `req` and
/// `sdk_version` (`lingxia pin` passes the pinned commit's line).
fn plan_native_pins(root: &Path, req: &str, sdk_version: &str) -> Result<Vec<Edit>> {
    let mut edits = Vec::new();
    for manifest in find_cargo_manifests(root) {
        let mut new_content = fs::read_to_string(&manifest)
            .with_context(|| format!("read {}", manifest.display()))?;
        let mut changes = Vec::new();
        let mut cargo_update = Vec::new();
        for crate_name in project_lingxia_crates() {
            let (rewritten, crate_changes) = rewrite_cargo_dep_req(&new_content, crate_name, req);
            if !crate_changes.is_empty() {
                cargo_update.push(crate_name.to_string());
                changes.extend(crate_changes);
            }
            new_content = rewritten;
        }
        if !changes.is_empty() {
            edits.push(Edit {
                path: manifest,
                new_content,
                changes,
                refresh_npm: false,
                cargo_update,
            });
        }
    }

    let gradle = root.join("android").join("app").join("build.gradle.kts");
    if gradle.is_file() {
        let content =
            fs::read_to_string(&gradle).with_context(|| format!("read {}", gradle.display()))?;
        let (new_content, changes) = rewrite_gradle_sdk_fallback(&content, sdk_version);
        if !changes.is_empty() {
            edits.push(Edit {
                path: gradle,
                new_content,
                changes,
                refresh_npm: false,
                cargo_update: Vec::new(),
            });
        }
    }

    Ok(edits)
}

/// Set the project's native pins to `version`'s line and return what
/// changed; with `dry_run`, only report.
pub(crate) fn set_native_pins(root: &Path, version: &str, dry_run: bool) -> Result<Vec<String>> {
    let edits = plan_native_pins(root, &format!("~{version}"), version)?;
    if !dry_run {
        write_edits(&edits)?;
    }
    Ok(edits
        .iter()
        .flat_map(|edit| {
            let path = edit
                .path
                .strip_prefix(root)
                .unwrap_or(&edit.path)
                .display()
                .to_string();
            edit.changes
                .iter()
                .map(move |change| format!("{path}: {change}"))
        })
        .collect())
}

fn write_edits(edits: &[Edit]) -> Result<()> {
    for edit in edits {
        fs::write(&edit.path, &edit.new_content)
            .with_context(|| format!("write {}", edit.path.display()))?;
    }
    Ok(())
}

fn plan_min_runtime(root: &Path) -> Result<Vec<Edit>> {
    let mut edits = Vec::new();
    let floor = crate::versions::min_runtime_floor();
    for lxapp_json in find_runtime_manifests(root) {
        let content = fs::read_to_string(&lxapp_json)
            .with_context(|| format!("read {}", lxapp_json.display()))?;
        // An omitted plugin target already follows the CLI base line.
        if lxapp_json.ends_with("lxplugin.json")
            && serde_json::from_str::<serde_json::Value>(&content)?
                .get("minRuntime")
                .is_none()
        {
            continue;
        }
        let (new_content, changes) = rewrite_lxapp_min_runtime(&content, &floor);
        if !changes.is_empty() {
            edits.push(Edit {
                path: lxapp_json,
                new_content,
                changes,
                refresh_npm: false,
                cargo_update: Vec::new(),
            });
        }
    }

    Ok(edits)
}

fn collect_sdk_steps(root: &Path, in_workspace: bool, version: &str) -> Vec<SdkStep> {
    if in_workspace {
        return Vec::new();
    }
    let mut steps = Vec::new();
    if root
        .join("android")
        .join("app")
        .join("build.gradle.kts")
        .is_file()
    {
        steps.push(SdkStep::Fetch {
            platform: SdkPlatform::Android,
            cached: sdk_cache::sdk_is_cached(SdkPlatform::Android, version),
        });
    }
    let mut apple_dirs = Vec::new();
    for name in ["ios", "macos"] {
        let dir = root.join(name);
        if dir.join("Package.swift").is_file()
            && !crate::platform::apple::sdk_package_is_hand_wired(&dir)
        {
            apple_dirs.push(dir);
        }
    }
    if !apple_dirs.is_empty() {
        steps.push(SdkStep::Fetch {
            platform: SdkPlatform::Apple,
            cached: sdk_cache::sdk_is_cached(SdkPlatform::Apple, version),
        });
        for dir in apple_dirs {
            steps.push(SdkStep::LinkApple { dir });
        }
    }
    if root
        .join("harmony")
        .join("entry")
        .join("oh-package.json5")
        .is_file()
    {
        steps.push(SdkStep::Fetch {
            platform: SdkPlatform::Harmony,
            cached: sdk_cache::sdk_is_cached(SdkPlatform::Harmony, version),
        });
    }
    steps
}

impl SdkStep {
    fn is_pending(&self, sdk_version: &str) -> bool {
        match self {
            SdkStep::Fetch { cached, .. } => !cached,
            SdkStep::LinkApple { dir } => apple_link_pending(dir, sdk_version),
        }
    }
}

fn apple_link_pending(dir: &Path, sdk_version: &str) -> bool {
    if crate::platform::apple::sdk_package_is_hand_wired(dir) {
        return false;
    }
    let Some(sdk_dir) = sdk_cache::cached_sdk_dir(SdkPlatform::Apple, sdk_version) else {
        return true;
    };
    !crate::platform::apple::sdk_package_points_at(dir, &sdk_dir)
}

fn sdk_label(platform: SdkPlatform) -> &'static str {
    match platform {
        SdkPlatform::Android => "Android Maven",
        SdkPlatform::Apple => "Apple source",
        SdkPlatform::Harmony => "Harmony HAR",
    }
}

fn print_sdk_step(root: &Path, step: &SdkStep, sdk_version: &str) {
    match step {
        SdkStep::Fetch { platform, .. } => {
            let asset = platform.asset_name(sdk_version);
            println!(
                "    {} {sdk_version} (download {asset})",
                sdk_label(*platform)
            );
        }
        SdkStep::LinkApple { dir } => {
            let rel = dir.strip_prefix(root).unwrap_or(dir);
            println!(
                "    .lingxia/sdk/apple -> cached Apple SDK {sdk_version} ({}/Package.swift)",
                rel.display()
            );
        }
    }
}

fn apply_sdk_steps(root: &Path, steps: &[SdkStep], sdk_version: &str) -> Vec<String> {
    let mut failures = Vec::new();
    if steps.is_empty() {
        return failures;
    }
    println!();
    println!("{}", "Refreshing platform SDKs".bold());
    for step in steps {
        match step {
            SdkStep::Fetch { platform, .. } => {
                println!("  fetching {} {} …", sdk_label(*platform), sdk_version);
                match sdk_cache::ensure_sdk(*platform, sdk_version) {
                    Ok(path) => println!("    {} {}", "✓".green(), path.display()),
                    Err(err) => {
                        println!(
                            "    {} {err}\n      Pins are updated; re-run `lingxia upgrade`, or `lingxia build`, to retry the fetch.",
                            "!".yellow()
                        );
                        failures.push(format!(
                            "fetch {} {} ({err:#})",
                            sdk_label(*platform),
                            sdk_version
                        ));
                    }
                }
            }
            SdkStep::LinkApple { dir } => {
                if crate::platform::apple::sdk_package_is_hand_wired(dir) {
                    println!(
                        "    keep hand-wired {}/Package.swift",
                        dir.strip_prefix(root).unwrap_or(dir).display()
                    );
                    continue;
                }
                let Some(sdk_dir) = sdk_cache::cached_sdk_dir(SdkPlatform::Apple, sdk_version)
                else {
                    continue;
                };
                if !sdk_cache::sdk_is_cached(SdkPlatform::Apple, sdk_version) {
                    println!(
                        "    {} skip {}/Package.swift (Apple SDK not in cache)",
                        "!".yellow(),
                        dir.strip_prefix(root).unwrap_or(dir).display()
                    );
                    continue;
                }
                let relative = dir.strip_prefix(root).unwrap_or(dir);
                match crate::platform::apple::prepare_sdk_package_link(dir, &sdk_dir) {
                    Ok(()) if crate::platform::apple::sdk_package_points_at(dir, &sdk_dir) => {
                        println!(
                            "    {} Apple SDK link for {}",
                            "✓".green(),
                            relative.display()
                        );
                    }
                    Ok(()) => {
                        let message =
                            format!("Apple SDK link for {} was not updated", relative.display());
                        println!("    {} {message}", "!".yellow());
                        failures.push(message);
                    }
                    Err(err) => {
                        println!("    {} {err}", "!".yellow());
                        failures.push(format!(
                            "prepare cached Apple SDK link for {} ({err:#})",
                            relative.display()
                        ));
                    }
                }
            }
        }
    }
    failures
}

fn find_runtime_manifests(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    walk_named(root, "lxapp.json", &mut found);
    walk_named(root, "lxplugin.json", &mut found);
    found.sort();
    found
}

fn rewrite_lxapp_min_runtime(content: &str, floor: &str) -> (String, Vec<String>) {
    let unchanged = || (content.to_string(), Vec::new());
    let Ok(value) = serde_json::from_str::<serde_json::Value>(content) else {
        return unchanged();
    };
    let Some(object) = value.as_object() else {
        return unchanged();
    };
    let current = object.get("minRuntime").and_then(|value| value.as_str());
    if !should_raise_min_runtime(current.map(str::trim).unwrap_or(""), floor) {
        return unchanged();
    }
    // Edit the text so the author's formatting and key order survive.
    let edited = match current {
        Some(current) => replace_min_runtime_value(content, current, floor),
        None if object.contains_key("minRuntime") => None,
        None => insert_min_runtime_line(content, floor),
    };
    let Some(edited) = edited else {
        return unchanged();
    };
    let from = current
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("(missing)");
    (edited, vec![format!("minRuntime: {from} -> {floor}")])
}

fn replace_min_runtime_value(content: &str, current: &str, floor: &str) -> Option<String> {
    let key = content.find("\"minRuntime\"")?;
    let old = format!("\"{current}\"");
    let at = key + content[key..].find(&old)?;
    Some(format!(
        "{}\"{floor}\"{}",
        &content[..at],
        &content[at + old.len()..]
    ))
}

/// After the top-level `version` line when there is one, else first in the object.
fn insert_min_runtime_line(content: &str, floor: &str) -> Option<String> {
    let version_line = content.split_inclusive('\n').find(|line| {
        line.trim_start().starts_with("\"version\"") && line.trim_end().ends_with(',')
    });
    if let Some(line) = version_line {
        let indent = &line[..line.len() - line.trim_start().len()];
        let at = content.find(line)? + line.len();
        return Some(format!(
            "{}{indent}\"minRuntime\": \"{floor}\",\n{}",
            &content[..at],
            &content[at..]
        ));
    }
    let brace = content.find('{')? + 1;
    let rest = &content[brace..];
    let separator = if rest.trim_start().starts_with('}') {
        ""
    } else {
        ","
    };
    Some(format!(
        "{}\"minRuntime\": \"{floor}\"{separator}{rest}",
        &content[..brace]
    ))
}

fn should_raise_min_runtime(current: &str, floor: &str) -> bool {
    if current.is_empty() {
        return true;
    }
    match (major_minor(current), major_minor(floor)) {
        (Some(current_line), Some(floor_line)) => current_line < floor_line,
        _ => true,
    }
}

/// All package.json files that belong to the project (root plus embedded
/// lxapps in a host project), skipping build/output directories.
fn find_package_jsons(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    walk_named(root, "package.json", &mut found);
    found.sort();
    found
}

fn find_cargo_manifests(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    walk_named(root, "Cargo.toml", &mut found);
    found.sort();
    found
}

fn project_lingxia_crates() -> impl Iterator<Item = &'static str> {
    SDK_CRATES.iter().copied()
}

const LINGXIA: &str = "@lingxia/";
const LIULI: &str = "@liulidesign/";

struct NpmEntry<'a> {
    name: String,
    spec: &'a str,
    start: usize,
    peer: bool,
}

// Borrow the raw JSON values so a version edit preserves formatting and field order.
// Only the direct dependency maps own install specs. Overrides and metadata are user-owned.
fn npm_entries<'a>(content: &'a str, scope: &str) -> Vec<NpmEntry<'a>> {
    type Object<'a> = std::collections::BTreeMap<String, &'a serde_json::value::RawValue>;
    let Ok(root) = serde_json::from_str::<Object>(content) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for section in [
        "dependencies",
        "devDependencies",
        "optionalDependencies",
        "peerDependencies",
    ] {
        let Some(raw) = root.get(section) else {
            continue;
        };
        let Ok(deps) = serde_json::from_str::<Object>(raw.get()) else {
            continue;
        };
        for (name, value) in deps {
            if !name.starts_with(scope) {
                continue;
            }
            let Ok(spec) = serde_json::from_str::<&str>(value.get()) else {
                continue;
            };
            entries.push(NpmEntry {
                name,
                spec,
                start: spec.as_ptr() as usize - content.as_ptr() as usize,
                peer: section == "peerDependencies",
            });
        }
    }
    entries.sort_unstable_by_key(|entry| entry.start);
    entries
}

/// Rewrite each `"<scope>…": "<range>"` entry that `moves` to `range`, leaving
/// non-version specs (`file:`, `link:`, `workspace:`, git/URLs) untouched.
fn rewrite_npm_ranges(
    content: &str,
    scope: &str,
    range: &str,
    moves: impl Fn(&str) -> bool,
) -> (String, Vec<String>) {
    rewrite_npm_specs(
        content,
        scope,
        range,
        &crate::versions::current_versions().sdk,
        moves,
    )
}

fn rewrite_npm_specs(
    content: &str,
    scope: &str,
    range: &str,
    sdk: &str,
    moves: impl Fn(&str) -> bool,
) -> (String, Vec<String>) {
    let mut changes = Vec::new();
    let view_spec = crate::versions::view_spec(sdk);
    let mut out = String::with_capacity(content.len());
    let mut copied = 0;
    let mut migrated_peer = false;
    for NpmEntry {
        name,
        spec,
        start,
        peer,
    } in npm_entries(content, scope)
    {
        let view = name == "@lingxia/view" && !peer;
        let range = if view { view_spec.as_str() } else { range };
        // An SDK tarball is an exact pin. Even on the same line it needs
        // an explicit upgrade, and a CLI hotfix must never roll it back.
        let update = if view && let Some(version) = view_tarball_version(spec) {
            matches!((semver::Version::parse(version), semver::Version::parse(sdk)),
                (Ok(current), Ok(target)) if current < target)
        } else {
            is_version_range(spec) && (view || !spec.starts_with('>')) && moves(spec)
        };
        if update && spec != range {
            migrated_peer |= peer && name == "@lingxia/view";
            out.push_str(&content[copied..start]);
            out.push_str(range);
            copied = start + spec.len();
            changes.push(format!("{name}: {spec} -> {range}"));
        }
    }
    out.push_str(&content[copied..]);
    if migrated_peer
        && crate::versions::sdk_supplies_view(sdk)
        && install_view_peer(&mut out, &view_spec)
    {
        changes.push(format!(
            "devDependencies: add @lingxia/view from {view_spec}"
        ));
    }
    (out, changes)
}

// npm otherwise tries to auto-install a peer from the registry. Keep the
// consumer's peer range and supply the SDK asset only for local development.
fn install_view_peer(content: &mut String, spec: &str) -> bool {
    type Object<'a> = std::collections::BTreeMap<String, &'a serde_json::value::RawValue>;
    let Ok(root) = serde_json::from_str::<Object>(content) else {
        return false;
    };
    let mut field = format!(r#""@lingxia/view": "{spec}""#);
    let mut at = content.find('{').unwrap() + 1;
    for section in ["dependencies", "optionalDependencies", "devDependencies"] {
        let Some(raw) = root.get(section) else {
            continue;
        };
        let Ok(deps) = serde_json::from_str::<Object>(raw.get()) else {
            return false;
        };
        if deps.contains_key("@lingxia/view") {
            return false;
        }
        if section == "devDependencies" {
            at = raw.get().as_ptr() as usize - content.as_ptr() as usize + 1;
        }
    }
    if !root.contains_key("devDependencies") {
        field = format!(r#""devDependencies": {{{field}}}"#);
    }
    if !content[at..].trim_start().starts_with('}') {
        field.push(',');
    }
    content.insert_str(at, &field);
    true
}

/// Whether an npm dependency spec is a plain version range (as opposed to a
/// path, workspace, or URL spec, which the project owns deliberately).
fn is_version_range(spec: &str) -> bool {
    spec.chars()
        .next()
        .is_some_and(|c| c.is_ascii_digit() || matches!(c, '^' | '~' | '>' | '<' | '='))
}

/// Rewrite `crate_name = "req"` / `{ version = "req", … }` in a Cargo.toml.
/// Path-only tables have no `version =` and are left untouched.
fn rewrite_cargo_dep_req(content: &str, crate_name: &str, req: &str) -> (String, Vec<String>) {
    let mut changes = Vec::new();
    let mut out = String::with_capacity(content.len());
    let prefix = format!("{crate_name} =");
    let prefix_nospace = format!("{crate_name}=");
    let mut in_dependencies = false;
    let mut in_crate_table = false;
    for line in content.split_inclusive('\n') {
        if let Some(table) = cargo_table_name(line) {
            in_dependencies = is_cargo_dependency_table(table);
            in_crate_table = is_cargo_crate_table(table, crate_name);
            out.push_str(line);
            continue;
        }
        let trimmed = line.trim_start();
        let is_dep = (in_dependencies
            && (trimmed.starts_with(&prefix) || trimmed.starts_with(&prefix_nospace)))
            || (in_crate_table
                && (trimmed.starts_with("version =") || trimmed.starts_with("version=")));
        if !is_dep {
            out.push_str(line);
            continue;
        }
        let rewritten = if in_crate_table || trimmed.contains('{') {
            rewrite_quoted_after(line, "version = ", req)
                .or_else(|| rewrite_quoted_after(line, "version=", req))
        } else {
            rewrite_quoted_after(line, &format!("{crate_name} = "), req)
                .or_else(|| rewrite_quoted_after(line, &format!("{crate_name}="), req))
        };
        match rewritten {
            Some((new_line, old)) if old != req => {
                changes.push(format!("{crate_name}: {old} -> {req}"));
                out.push_str(&new_line);
            }
            _ => out.push_str(line),
        }
    }
    (out, changes)
}

/// Rewrite the scaffolded `?: "<version>"` fallback on the
/// `lingxia.sdkVersion` gradle property (only used when gradle runs without
/// the CLI, which passes the live value).
fn rewrite_gradle_sdk_fallback(content: &str, sdk_version: &str) -> (String, Vec<String>) {
    let mut changes = Vec::new();
    let mut out = String::with_capacity(content.len());
    for line in content.split_inclusive('\n') {
        if !line.contains("lingxia.sdkVersion") || !line.contains("?:") {
            out.push_str(line);
            continue;
        }
        match rewrite_quoted_after(line, "?: ", sdk_version) {
            Some((new_line, old)) if old != sdk_version => {
                changes.push(format!(
                    "lingxia.sdkVersion fallback: {old} -> {sdk_version}"
                ));
                out.push_str(&new_line);
            }
            _ => out.push_str(line),
        }
    }
    (out, changes)
}

/// Replace the first quoted string after `marker` on `line` with `value`.
/// Returns the new line and the old value.
fn rewrite_quoted_after(line: &str, marker: &str, value: &str) -> Option<(String, String)> {
    let marker_at = line.find(marker)?;
    let open = line[marker_at..].find('"')? + marker_at + 1;
    let close = line[open..].find('"')? + open;
    let old = line[open..close].to_string();
    Some((format!("{}{value}{}", &line[..open], &line[close..]), old))
}

/// The `@lingxia/webview` version actually installed in the project —
/// the code that gets compiled into every page bundle.
pub fn installed_lingxia_npm_version(project_root: &Path) -> Option<String> {
    for name in ["webview", "types"] {
        let manifest = project_root
            .join("node_modules")
            .join("@lingxia")
            .join(name)
            .join("package.json");
        let Ok(content) = fs::read_to_string(&manifest) else {
            continue;
        };
        if let Some(version) = serde_json::from_str::<serde_json::Value>(&content)
            .ok()
            .and_then(|v| {
                v.get("version")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
            })
        {
            return Some(version);
        }
    }
    None
}

fn major_minor(version: &str) -> Option<(u64, u64)> {
    let version = version.trim_start_matches(['^', '~', '=', '>', '<', ' ']);
    let mut parts = version.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

fn cli_compat_line() -> Option<(u64, u64)> {
    major_minor(env!("LINGXIA_RUST_CRATE_VERSION"))
}

/// Oldest major.minor among the project's LingXia pins (installed npm, npm
/// ranges, native crate, Android SDK fallback, Windows crates tag / build crate).
fn project_compat_line(root: &Path) -> Option<(u64, u64)> {
    collect_project_versions(root)
        .into_iter()
        .filter_map(|v| major_minor(&v))
        .min()
}

fn is_line_behind(project: Option<(u64, u64)>, cli: Option<(u64, u64)>) -> bool {
    matches!((project, cli), (Some(p), Some(c)) if p < c)
}

fn collect_project_versions(root: &Path) -> Vec<String> {
    let mut versions = Vec::new();
    if let Some(version) = installed_lingxia_npm_version(root) {
        versions.push(version);
    }
    for package_json in find_package_jsons(root) {
        if let Ok(content) = fs::read_to_string(&package_json) {
            versions.extend(npm_range_specs(&content));
        }
    }
    versions.extend(pinned_native_crate_reqs(root));
    if let Some(version) = gradle_sdk_fallback(root) {
        versions.push(version);
    }
    if let Some(version) = pinned_windows_sdk_version(root) {
        versions.push(version);
    }
    if let Some(version) = pinned_windows_build_req(root) {
        versions.push(version);
    }
    versions
}

fn view_tarball_version(spec: &str) -> Option<&str> {
    let (_, asset) = spec.split_once("/releases/download/lingxia-sdk-v")?;
    let (version, _) = asset.split_once('/')?;
    semver::Version::parse(version).ok()?;
    (crate::versions::view_spec(version) == spec).then_some(version)
}

fn npm_range_specs(content: &str) -> Vec<String> {
    npm_entries(content, LINGXIA)
        .into_iter()
        .filter_map(|entry| {
            if entry.name == "@lingxia/view"
                && !entry.peer
                && let Some(version) = view_tarball_version(entry.spec)
            {
                return Some(version.to_owned());
            }
            is_version_range(entry.spec).then(|| entry.spec.to_owned())
        })
        .collect()
}

fn pinned_windows_sdk_version(root: &Path) -> Option<String> {
    let content = fs::read_to_string(root.join("windows").join("Cargo.toml")).ok()?;
    cargo_dependency_req(&content, "lingxia-windows-sdk")
}

fn pinned_windows_build_req(root: &Path) -> Option<String> {
    let content = fs::read_to_string(root.join("windows").join("Cargo.toml")).ok()?;
    cargo_dependency_req(&content, "lingxia-windows-build")
}

/// Requirements shared with planning, including local host support crates.
fn pinned_native_crate_reqs(project_root: &Path) -> Vec<String> {
    let mut requirements = Vec::new();
    for manifest in find_cargo_manifests(project_root) {
        if let Ok(content) = fs::read_to_string(manifest) {
            requirements.extend(
                project_lingxia_crates().filter_map(|name| cargo_dependency_req(&content, name)),
            );
        }
    }
    requirements
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// The crates `lingxia new` scaffolds into `native/Cargo.toml`.
    const NATIVE_LINGXIA_CRATES: &[&str] = &[
        "lingxia",
        "lingxia-control-runtime",
        "lingxia-device-io",
        "lingxia-native-codegen",
    ];

    #[test]
    fn sdk_tarballs_participate_in_upgrade_detection_but_custom_urls_stay_put() {
        let url = crate::versions::view_spec("0.41.2");
        let json = format!(r#"{{"dependencies":{{"@lingxia/view":"{url}"}}}}"#);
        assert_eq!(npm_range_specs(&json), ["0.41.2"]);
        let custom = json.replace("lingxia-view-0.41.2.tgz", "custom.tgz");
        assert!(npm_range_specs(&custom).is_empty());
        assert_eq!(
            rewrite_npm_ranges(&custom, LINGXIA, "~0.42.0", |_| true).0,
            custom
        );
    }

    #[test]
    fn view_peer_upgrade_supplies_a_local_install_without_replacing_an_existing_one() {
        for extra in [
            "",
            r#""devDependencies":{},"#,
            r#""devDependencies":{"other":"1"},"#,
            r#""devDependencies":{"@lingxia/view":"file:../view"},"#,
        ] {
            let json = format!(r#"{{{extra}"peerDependencies":{{"@lingxia/view":"~0.40.0"}}}}"#);
            let upgrade =
                |text: &str| rewrite_npm_specs(text, LINGXIA, "~0.41.0", "0.41.2", |_| true);
            let (out, _) = upgrade(&json);
            let pkg: serde_json::Value = serde_json::from_str(&out).unwrap();
            assert_eq!(pkg["peerDependencies"]["@lingxia/view"], "~0.41.0");
            let expected = if extra.contains("file:") {
                "file:../view".to_owned()
            } else {
                crate::versions::view_spec("0.41.2")
            };
            assert_eq!(pkg["devDependencies"]["@lingxia/view"], expected);
            assert_eq!(upgrade(&out).0, out);
        }
    }

    #[test]
    fn view_patch_upgrades_only_older_managed_assets() {
        let old = crate::versions::view_spec("0.41.1");
        let json = format!(
            r#"{{"overrides":{{"@lingxia/view":"~0.1.0"}},
          "devDependencies":{{"@lingxia/view":
            "{old}"}}}}"#
        );
        assert_eq!(npm_range_specs(&json), ["0.41.1"]);
        let (new, edits) = rewrite_npm_specs(&json, LINGXIA, "~0.41.0", "0.41.2", |_| false);
        assert_eq!(edits.len(), 1);
        assert_eq!(
            new,
            json.replace(&old, &crate::versions::view_spec("0.41.2"))
        );
        assert_eq!(
            rewrite_npm_specs(&new, LINGXIA, "~0.41.0", "0.41.1", |_| true).0,
            new
        );
    }

    #[test]
    fn view_upgrade_migrates_installs_and_preserves_peer_ranges() {
        let json = r#"{"dependencies":{"@lingxia/view":">=0.40.0"},
            "peerDependencies": {"@lingxia/view":"~0.40.0"}}"#;
        let (out, _) = rewrite_npm_specs(json, LINGXIA, "~0.41.0", "0.41.2", |_| true);
        assert!(out.contains(&crate::versions::view_spec("0.41.2")));
        assert!(out.contains(r#""peerDependencies": {"@lingxia/view":"~0.41.0"}"#));
        let (next, _) =
            rewrite_npm_specs(&out, LINGXIA, "~0.42.0", "0.42.0", |spec| spec == "0.41.2");
        assert!(next.contains(&crate::versions::view_spec("0.42.0")));
    }

    #[test]
    fn npm_ranges_are_rewritten_and_paths_kept() {
        let content = r#"{
  "dependencies": {
    "@lingxia/webview": "~0.11.0",
    "@lingxia/logic": "^0.11.2",
    "@lingxia/view": "file:../../../packages/lingxia-view",
    "react": "^19.0.0"
  },
  "devDependencies": {
    "@lingxia/test": "~0.11.0"
  },
  "peerDependencies": {
    "@lingxia/view": ">=0.11.0"
  }
}
"#;
        let (out, changes) = rewrite_npm_ranges(content, LINGXIA, "~0.12.0", |_| true);
        assert_eq!(changes.len(), 3);
        assert!(out.contains(r#""@lingxia/webview": "~0.12.0""#));
        assert!(out.contains(r#""@lingxia/logic": "~0.12.0""#));
        assert!(out.contains(r#""@lingxia/test": "~0.12.0""#));
        // Path specs and third-party deps stay untouched.
        assert!(out.contains("file:../../../packages/lingxia-view"));
        assert!(out.contains(r#""react": "^19.0.0""#));
        assert!(out.contains(r#""@lingxia/view": ">=0.11.0""#));

        // Idempotent: a second pass changes nothing.
        let (again, changes) = rewrite_npm_ranges(&out, LINGXIA, "~0.12.0", |_| true);
        assert!(changes.is_empty());
        assert_eq!(again, out);
    }

    #[test]
    fn minified_npm_manifest_rewrites_and_reads_every_lingxia_range() {
        let content = r#"{"dependencies":{"@lingxia/webview":"~0.11.0","@lingxia/logic":"^0.11.2","@lingxia/view":"file:../view"}}"#;
        let (out, changes) = rewrite_npm_ranges(content, LINGXIA, "~0.13.0", |_| true);
        assert_eq!(changes.len(), 2);
        assert!(out.contains(r#""@lingxia/webview":"~0.13.0""#));
        assert!(out.contains(r#""@lingxia/logic":"~0.13.0""#));
        assert!(out.contains(r#""@lingxia/view":"file:../view""#));
        assert_eq!(
            npm_range_specs(content),
            vec!["~0.11.0".to_string(), "^0.11.2".to_string()]
        );
    }

    fn planned(root: &Path) -> BTreeMap<String, Edit> {
        let name = |edit: &Edit| {
            let path = edit.path.strip_prefix(root).unwrap();
            path.to_string_lossy().replace('\\', "/")
        };
        plan(root)
            .unwrap()
            .into_iter()
            .map(|edit| (name(&edit), edit))
            .collect()
    }

    #[test]
    fn a_project_whose_liuli_alone_is_behind_is_moved_too() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (npm, liuli) = (
            crate::versions::npm_compat_range(),
            crate::versions::liuli_range(),
        );
        let planned = |view: &str, core: &str| {
            let package = serde_json::json!({
                "dependencies": { "@lingxia/view": view, "@liulidesign/core": core }
            });
            fs::write(root.join("package.json"), package.to_string()).unwrap();
            let plan = build_plan(root).unwrap();
            assert!(!plan.line_behind());
            let changes = plan.edits.into_iter().flat_map(|edit| edit.changes);
            changes.collect::<Vec<_>>()
        };
        assert_eq!(
            planned(&npm, "~0.0.1"),
            [format!("@liulidesign/core: ~0.0.1 -> {liuli}")]
        );
        // On the line already, by its author's own floor; or ahead of this CLI.
        assert!(planned(&npm, &liuli.replace('~', "^")).is_empty());
        assert!(planned(&npm, "~99.0.0").is_empty());
        // A project ahead of this CLI needs a Liuli this CLI does not know.
        assert!(planned("~99.0.0", "~0.0.1").is_empty());
    }

    #[test]
    fn an_upgrade_moves_the_liuli_packages_a_project_names_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write("lxapp/lxapp.json", "{}");
        write(
            "lxapp/package.json",
            r#"{
  "dependencies": {
    "@lingxia/view": "~0.1.0",
    "@liulidesign/core": "~0.0.1",
    "@liulidesign/charts": "file:../charts"
  },
  "devDependencies": {
    "@liulidesign/jinshu": "^0.0.1"
  }
}
"#,
        );
        write(
            "extension/package.json",
            r#"{ "peerDependencies": { "@lingxia/logic": "~0.1.0", "@liulidesign/core": "~0.0.1" } }"#,
        );
        write(
            "plain/package.json",
            r#"{ "dependencies": { "@lingxia/logic": "~0.1.0" } }"#,
        );

        let edits = planned(root);
        let npm = crate::versions::npm_compat_range();
        let liuli = crate::versions::liuli_range();
        let view = crate::versions::view_spec(&crate::versions::current_versions().sdk);
        let app = &edits["lxapp/package.json"];
        assert!(app.new_content.contains(&view));
        assert_eq!(
            app.changes,
            [
                format!("@lingxia/view: ~0.1.0 -> {view}"),
                format!("@liulidesign/core: ~0.0.1 -> {liuli}"),
                format!("@liulidesign/jinshu: ^0.0.1 -> {liuli}"),
            ]
        );
        // A linked package is the project's own business.
        assert!(
            app.new_content
                .contains(r#""@liulidesign/charts": "file:../charts""#),
            "{}",
            app.new_content
        );
        let extension: serde_json::Value =
            serde_json::from_str(&edits["extension/package.json"].new_content).unwrap();
        assert_eq!(
            extension["peerDependencies"],
            serde_json::json!({ "@lingxia/logic": npm, "@liulidesign/core": liuli })
        );
        // A project without Liuli gets none.
        assert!(
            !edits["plain/package.json"]
                .new_content
                .contains("@liulidesign")
        );
    }

    #[test]
    fn npm_scanner_requires_an_object_key() {
        let content = r#"{"keywords":["@lingxia/webview","0.11.0"],"dependencies":{"@lingxia/webview":"0.11.0"}}"#;
        let (out, changes) = rewrite_npm_ranges(content, LINGXIA, "~0.13.0", |_| true);
        assert_eq!(changes, vec!["@lingxia/webview: 0.11.0 -> ~0.13.0"]);
        assert!(out.contains(r#""keywords":["@lingxia/webview","0.11.0"]"#));
        assert_eq!(npm_range_specs(content), vec!["0.11.0".to_string()]);
    }

    #[test]
    fn cargo_req_is_rewritten_in_both_forms() {
        let content = "[dependencies]\nlingxia = { version = \"0.11.2\", default-features = false, features = [\"standard\"] }\nserde = \"1\"\n";
        let (out, changes) = rewrite_cargo_dep_req(content, "lingxia", "~0.12.0");
        assert_eq!(changes, vec!["lingxia: 0.11.2 -> ~0.12.0"]);
        assert!(out.contains("lingxia = { version = \"~0.12.0\", default-features = false"));
        assert!(out.contains("serde = \"1\""));

        let simple = "[dependencies]\nlingxia = \"0.11\"\n";
        let (out, changes) = rewrite_cargo_dep_req(simple, "lingxia", "~0.12.0");
        assert_eq!(changes.len(), 1);
        assert_eq!(out, "[dependencies]\nlingxia = \"~0.12.0\"\n");

        let path_only = "[dependencies]\nlingxia = { path = \"../../../crates/lingxia\" }\n";
        let (out, changes) = rewrite_cargo_dep_req(path_only, "lingxia", "~0.12.0");
        assert!(changes.is_empty());
        assert_eq!(out, path_only);

        let compact = "[dependencies]\nlingxia={version=\"0.11.2\",default-features=false}\n";
        let (out, changes) = rewrite_cargo_dep_req(compact, "lingxia", "~0.13.0");
        assert_eq!(changes, vec!["lingxia: 0.11.2 -> ~0.13.0"]);
        assert_eq!(
            out,
            "[dependencies]\nlingxia={version=\"~0.13.0\",default-features=false}\n"
        );

        let compact_simple = "[dependencies]\nlingxia=\"0.11\"\n";
        let (out, changes) = rewrite_cargo_dep_req(compact_simple, "lingxia", "~0.13.0");
        assert_eq!(changes, vec!["lingxia: 0.11 -> ~0.13.0"]);
        assert_eq!(out, "[dependencies]\nlingxia=\"~0.13.0\"\n");
    }

    #[test]
    fn cargo_rewrites_only_dependency_tables() {
        let content = "[features]\nlingxia = [\"dep:lingxia\"]\n\n[package.metadata.dependencies]\nlingxia = \"metadata\"\n\n[target.'cfg(windows)'.dependencies]\nlingxia = { version = \"0.11.2\" }\n\n[[example]]\nlingxia = [\"metadata\"]\n";
        let (out, changes) = rewrite_cargo_dep_req(content, "lingxia", "~0.13.0");
        assert_eq!(changes, vec!["lingxia: 0.11.2 -> ~0.13.0"]);
        assert!(out.contains("[features]\nlingxia = [\"dep:lingxia\"]"));
        assert!(out.contains("[package.metadata.dependencies]\nlingxia = \"metadata\""));
        assert!(out.contains("[[example]]\nlingxia = [\"metadata\"]"));
        assert!(out.contains("lingxia = { version = \"~0.13.0\" }"));
        assert_eq!(
            cargo_dependency_req(content, "lingxia").as_deref(),
            Some("0.11.2")
        );
    }

    #[test]
    fn native_plan_updates_and_diagnoses_every_scaffolded_crate() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("native")).unwrap();
        fs::write(
            root.join("native/Cargo.toml"),
            "[features]\nlingxia = [\"dep:lingxia\"]\n\n[dependencies]\nlingxia = { version = \"0.11.2\" }\nlingxia-control-runtime = { version = \"0.10.0\", optional = true }\nlingxia-device-io = { version = \"0.12.0\", optional = true }\n\n[build-dependencies]\nlingxia-native-codegen = { version = \"0.11.0\" }\n",
        )
        .unwrap();

        let edits = plan(root).unwrap();
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].changes.len(), NATIVE_LINGXIA_CRATES.len());
        assert_eq!(
            edits[0].cargo_update,
            NATIVE_LINGXIA_CRATES
                .iter()
                .map(|name| (*name).to_string())
                .collect::<Vec<_>>()
        );
        assert!(
            edits[0]
                .new_content
                .contains("[features]\nlingxia = [\"dep:lingxia\"]")
        );
        assert_eq!(
            pinned_native_crate_reqs(root),
            vec!["0.11.2", "0.10.0", "0.12.0", "0.11.0"]
        );
        assert_eq!(project_compat_line(root), Some((0, 10)));
    }

    #[test]
    fn expanded_cargo_dependency_tables_are_read_and_rewritten() {
        let content = r#"[dependencies.lingxia]
version = "~0.19.0"
default-features = false
features = ["standard"]

[build-dependencies.lingxia-native-codegen]
version="~0.19.0"

[target.'cfg(windows)'.dependencies.lingxia-control-runtime]
version = "~0.19.0"

[package.metadata.lingxia]
version = "metadata"
"#;
        let mut out = content.to_string();
        for name in [
            "lingxia",
            "lingxia-native-codegen",
            "lingxia-control-runtime",
        ] {
            assert_eq!(
                cargo_dependency_req(content, name).as_deref(),
                Some("~0.19.0")
            );
            let (rewritten, changes) = rewrite_cargo_dep_req(&out, name, "~0.20.0");
            assert_eq!(changes, vec![format!("{name}: ~0.19.0 -> ~0.20.0")]);
            assert_eq!(
                cargo_dependency_req(&rewritten, name).as_deref(),
                Some("~0.20.0")
            );
            out = rewritten;
        }
        assert!(out.contains("default-features = false"));
        assert!(out.contains("features = [\"standard\"]"));
        assert!(out.contains("version = \"metadata\""));
        let (again, changes) = rewrite_cargo_dep_req(&out, "lingxia", "~0.20.0");
        assert_eq!(again, out);
        assert!(changes.is_empty());
    }

    #[test]
    fn mixed_host_workspace_cannot_report_up_to_date() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("native")).unwrap();
        fs::create_dir_all(root.join("crates/product-commands")).unwrap();
        fs::create_dir_all(root.join("target/stale")).unwrap();
        let range = crate::versions::cargo_compat_req();
        fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers = [\"native\", \"crates/product-commands\"]\n",
        )
        .unwrap();
        fs::write(
            root.join("native/Cargo.toml"),
            format!("[dependencies.lingxia]\nversion = \"{range}\"\n"),
        )
        .unwrap();
        let old = "[dependencies]\nlingxia-control-runtime = \"~0.10.0\"\nlingxia-control-commands = \"~0.10.0\"\n";
        fs::write(root.join("crates/product-commands/Cargo.toml"), old).unwrap();
        fs::write(
            root.join("target/stale/Cargo.toml"),
            "[dependencies]\nlingxia = \"0.1.0\"\n",
        )
        .unwrap();
        let prepared = build_plan(root).unwrap();
        assert!(prepared.line_behind());
        assert_eq!(prepared.project_line, Some((0, 10)));
        assert_eq!(prepared.edits.len(), 1);
        assert_eq!(
            prepared.edits[0].path,
            root.join("crates/product-commands/Cargo.toml")
        );
        assert_eq!(
            prepared.edits[0].cargo_update,
            vec!["lingxia-control-commands", "lingxia-control-runtime"]
        );
        write_edits(&prepared.edits).unwrap();
        assert_eq!(project_compat_line(root), cli_compat_line());
        assert!(plan(root).unwrap().is_empty());
    }

    #[test]
    fn windows_manifest_managed_crates_are_planned_with_the_sdk() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("windows")).unwrap();
        fs::write(
            root.join("windows/Cargo.toml"),
            "[dependencies]\nlingxia-windows-sdk = { version = \"~0.10.0\" }\nlingxia = \"~0.10.0\"\n\n[build-dependencies.lingxia-windows-build]\nversion = \"~0.10.0\"\n",
        )
        .unwrap();
        let edits = plan(root).unwrap();
        assert_eq!(edits.len(), 1);
        assert_eq!(
            edits[0].cargo_update,
            vec!["lingxia", "lingxia-windows-build", "lingxia-windows-sdk"]
        );
        write_edits(&edits).unwrap();
        assert_eq!(project_compat_line(root), cli_compat_line());
        assert!(plan(root).unwrap().is_empty());
    }

    #[test]
    fn windows_workspace_dependencies_upgrade_at_the_project_root() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("windows")).unwrap();
        let member = "[dependencies]\nlingxia-windows-sdk = { workspace = true }\n\n[build-dependencies]\nlingxia-windows-build = { workspace = true }\n";
        fs::write(root.join("windows/Cargo.toml"), member).unwrap();
        fs::write(root.join("Cargo.toml"),
            "[workspace]\nmembers = [\"windows\"]\n\n[workspace.dependencies]\nlingxia-windows-sdk = { version = \"~0.10.0\", default-features = false }\n\n[workspace.dependencies.lingxia-windows-build]\nversion = \"~0.10.0\"\n").unwrap();
        let prepared = build_plan(root).unwrap();
        assert_eq!(prepared.project_line, Some((0, 10)));
        assert_eq!(prepared.edits.len(), 1);
        assert_eq!(prepared.edits[0].path, root.join("Cargo.toml"));
        assert_eq!(
            prepared.edits[0].cargo_update,
            vec!["lingxia-windows-build", "lingxia-windows-sdk"]
        );
        write_edits(&prepared.edits).unwrap();
        assert_eq!(
            fs::read_to_string(root.join("windows/Cargo.toml")).unwrap(),
            member
        );
        assert_eq!(project_compat_line(root), cli_compat_line());
        assert!(plan(root).unwrap().is_empty());
    }

    #[test]
    fn native_upgrade_allow_list_matches_the_scaffold_template() {
        let template = include_str!("../../templates/Cargo.toml.template");
        let scaffolded = template
            .lines()
            .filter(|line| line.contains("version = \"{{LINGXIA_VERSION}}\""))
            .filter_map(|line| line.split_once('=').map(|(name, _)| name.trim()))
            .collect::<Vec<_>>();
        assert_eq!(scaffolded, NATIVE_LINGXIA_CRATES);
    }

    #[test]
    fn host_root_wins_over_an_embedded_lxapp() {
        let tmp = tempfile::tempdir().unwrap();
        let host = tmp.path().join("host");
        let embedded = host.join("lxapp");
        let nested = embedded.join("pages/home");
        fs::create_dir_all(&nested).unwrap();
        fs::write(host.join(crate::config::HOST_CONFIG_FILE), "app: {}\n").unwrap();
        fs::write(embedded.join("lxapp.json"), "{}\n").unwrap();

        assert_eq!(
            find_project_root_from(&nested).as_deref(),
            Some(host.as_path())
        );

        let standalone = tmp.path().join("standalone");
        let standalone_nested = standalone.join("pages/home");
        fs::create_dir_all(&standalone_nested).unwrap();
        fs::write(standalone.join("lxapp.json"), "{}\n").unwrap();
        assert_eq!(
            find_project_root_from(&standalone_nested).as_deref(),
            Some(standalone.as_path())
        );
    }

    #[test]
    fn upgrade_moves_explicit_plugin_targets_and_keeps_implicit_ones() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let plugin = root.join("plugin");
        fs::create_dir_all(&plugin).unwrap();
        let manifest = plugin.join("lxplugin.json");
        fs::write(&manifest, r#"{"minRuntime":"0.1.0"}"#).unwrap();
        fs::write(
            plugin.join("package.json"),
            r#"{"dependencies":{"@lingxia/view":"~0.1.0"}}"#,
        )
        .unwrap();
        assert_eq!(find_project_root_from(&plugin).as_ref(), Some(&plugin));
        assert_eq!(plan_min_runtime(&plugin).unwrap().len(), 1);
        assert_eq!(plan_npm(&plugin, true).unwrap().len(), 1);
        fs::write(root.join(crate::config::HOST_CONFIG_FILE), "app: {}").unwrap();
        assert_eq!(find_project_root_from(&plugin).as_deref(), Some(root));
        let edits = plan_min_runtime(root).unwrap();
        assert_eq!(edits[0].path, manifest);
        assert!(
            edits[0]
                .new_content
                .contains(&crate::versions::min_runtime_floor())
        );
        fs::write(&manifest, "{}").unwrap();
        assert!(plan_min_runtime(root).unwrap().is_empty());
    }

    #[test]
    fn non_interactive_upgrade_requires_yes() {
        assert_eq!(
            confirmation_without_prompt(false, false),
            Some(ProjectConfirmation::Required)
        );
        assert_eq!(
            confirmation_without_prompt(true, false),
            Some(ProjectConfirmation::Accepted)
        );
        assert_eq!(confirmation_without_prompt(false, true), None);
    }

    #[test]
    fn windows_build_crate_req_is_rewritten() {
        let content = "[build-dependencies]\nlingxia-windows-build = { version = \"0.11.2\" }\n";
        let (out, changes) = rewrite_cargo_dep_req(content, "lingxia-windows-build", "~0.12.0");
        assert_eq!(changes, vec!["lingxia-windows-build: 0.11.2 -> ~0.12.0"]);
        assert_eq!(
            out,
            "[build-dependencies]\nlingxia-windows-build = { version = \"~0.12.0\" }\n"
        );
    }

    #[test]
    fn gradle_fallback_is_rewritten() {
        let content = "    val lingxiaSdkVersion = (findProperty(\"lingxia.sdkVersion\") as String?) ?: \"0.11.0\"\n";
        let (out, changes) = rewrite_gradle_sdk_fallback(content, "0.12.0");
        assert_eq!(changes.len(), 1);
        assert!(out.contains("?: \"0.12.0\""));
    }

    #[test]
    fn embedded_package_jsons_are_found_and_outputs_skipped() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::write(root.join("package.json"), "{}").unwrap();
        fs::create_dir_all(root.join("lxapp")).unwrap();
        fs::write(root.join("lxapp/package.json"), "{}").unwrap();
        fs::create_dir_all(root.join("node_modules/dep")).unwrap();
        fs::write(root.join("node_modules/dep/package.json"), "{}").unwrap();
        fs::create_dir_all(root.join("dist")).unwrap();
        fs::write(root.join("dist/package.json"), "{}").unwrap();

        let found = find_package_jsons(root);
        assert_eq!(found.len(), 2);
        assert!(
            found
                .iter()
                .all(|p| !p.to_string_lossy().contains("node_modules"))
        );
    }

    #[test]
    fn line_comparison_reads_ranges_and_versions() {
        assert_eq!(major_minor("~0.12.0"), Some((0, 12)));
        assert_eq!(major_minor("0.11.2"), Some((0, 11)));
        assert_eq!(major_minor("^1.2.3"), Some((1, 2)));
        assert_eq!(major_minor("garbage"), None);
    }

    #[test]
    fn a_current_project_still_has_work_while_an_sdk_is_uncached() {
        let plan = |cached| UpgradePlan {
            edits: Vec::new(),
            min_runtime_edits: Vec::new(),
            sdk_steps: vec![SdkStep::Fetch {
                platform: SdkPlatform::Android,
                cached,
            }],
            sdk_version: "0.14.0".to_string(),
            project_line: Some((0, 14)),
            cli_line: Some((0, 14)),
        };
        assert!(!plan(true).line_behind());
        assert!(!plan(true).sdk_pending());
        // Same pins, but the fetch never landed: upgrade has to run it.
        assert!(plan(false).sdk_pending());
    }

    #[test]
    fn sdk_steps_cover_each_platform_and_skip_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("android/app")).unwrap();
        fs::write(root.join("android/app/build.gradle.kts"), "").unwrap();
        fs::create_dir_all(root.join("ios")).unwrap();
        fs::write(
            root.join("ios/Package.swift"),
            "// swift-tools-version: 6.0\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("macos")).unwrap();
        fs::write(
            root.join("macos/Package.swift"),
            "// swift-tools-version: 6.0\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("harmony/entry")).unwrap();
        fs::write(root.join("harmony/entry/oh-package.json5"), "{}\n").unwrap();

        let steps = collect_sdk_steps(root, false, "0.12.0");
        let fetches: Vec<_> = steps
            .iter()
            .filter_map(|s| match s {
                SdkStep::Fetch { platform, .. } => Some(*platform),
                _ => None,
            })
            .collect();
        assert_eq!(
            fetches,
            vec![
                SdkPlatform::Android,
                SdkPlatform::Apple,
                SdkPlatform::Harmony
            ]
        );
        let links = steps
            .iter()
            .filter(|s| matches!(s, SdkStep::LinkApple { .. }))
            .count();
        assert_eq!(links, 2);

        assert!(collect_sdk_steps(root, true, "0.12.0").is_empty());
    }

    #[test]
    fn hand_wired_apple_package_needs_no_sdk_step() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("ios")).unwrap();
        fs::write(
            root.join("ios/Package.swift"),
            ".package(name: \"lingxia\", path: \"../vendor/lingxia\"),\n.product(name: \"lingxia\", package: \"lingxia\"),\n",
        )
        .unwrap();

        assert!(crate::platform::apple::sdk_package_is_hand_wired(
            &root.join("ios")
        ));
        assert!(collect_sdk_steps(root, false, "0.12.0").is_empty());
        assert!(!apple_link_pending(&root.join("ios"), "0.12.0"));
    }

    #[test]
    fn major_minor_line_is_the_safe_behind_check() {
        assert!(is_line_behind(Some((0, 11)), Some((0, 12))));
        assert!(!is_line_behind(Some((0, 12)), Some((0, 12))));
        assert!(!is_line_behind(Some((0, 13)), Some((0, 12))));
        assert!(!is_line_behind(None, Some((0, 12))));
        assert!(!is_line_behind(Some((0, 11)), None));
    }

    #[test]
    fn npm_range_specs_skip_path_deps() {
        let content = r#"{
  "dependencies": {
    "@lingxia/webview": "~0.11.0",
    "@lingxia/view": "file:../../../packages/lingxia-view"
  }
}
"#;
        assert_eq!(npm_range_specs(content), vec!["~0.11.0".to_string()]);
    }

    #[test]
    fn oldest_pin_wins_the_project_line() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::write(
            root.join("package.json"),
            r#"{ "dependencies": { "@lingxia/webview": "~0.12.0" } }"#,
        )
        .unwrap();
        fs::create_dir_all(root.join("native")).unwrap();
        fs::write(
            root.join("native/Cargo.toml"),
            "[dependencies]\nlingxia = { version = \"0.11.2\" }\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("android/app")).unwrap();
        fs::write(
            root.join("android/app/build.gradle.kts"),
            "val lingxiaSdkVersion = (findProperty(\"lingxia.sdkVersion\") as String?) ?: \"0.12.0\"\n",
        )
        .unwrap();
        assert_eq!(project_compat_line(root), Some((0, 11)));
    }

    #[test]
    fn upgrade_inserts_or_raises_min_runtime_but_never_lowers_it() {
        let floor = crate::versions::min_runtime_floor();
        let (missing, changes) = rewrite_lxapp_min_runtime("{}", &floor);
        assert_eq!(changes, vec![format!("minRuntime: (missing) -> {floor}")]);
        assert_eq!(missing, format!("{{\"minRuntime\": \"{floor}\"}}"));

        // Formatting and key order are the author's; only the floor line lands.
        let source = "{\n  \"appId\": \"demo\",\n  \"version\": \"1.0.0\",\n  \"pages\": [\"a\", \"b\"]\n}\n";
        let (inserted, changes) = rewrite_lxapp_min_runtime(source, &floor);
        assert_eq!(changes.len(), 1);
        assert_eq!(
            inserted,
            format!(
                "{{\n  \"appId\": \"demo\",\n  \"version\": \"1.0.0\",\n  \"minRuntime\": \"{floor}\",\n  \"pages\": [\"a\", \"b\"]\n}}\n"
            )
        );

        let (raised, changes) =
            rewrite_lxapp_min_runtime(r#"{ "appId": "demo", "minRuntime": "0.1.0" }"#, &floor);
        assert_eq!(changes, vec![format!("minRuntime: 0.1.0 -> {floor}")]);
        assert_eq!(
            raised,
            format!(r#"{{ "appId": "demo", "minRuntime": "{floor}" }}"#)
        );

        let source = r#"{ "appId": "demo", "minRuntime": "9.9.0" }"#;
        let (kept, changes) = rewrite_lxapp_min_runtime(source, "0.17.0");
        assert!(changes.is_empty());
        assert_eq!(kept, source);
    }

    #[test]
    fn a_current_project_without_a_floor_still_gets_one() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let range = crate::versions::npm_compat_range();
        fs::write(
            root.join("package.json"),
            format!("{{\n  \"dependencies\": {{\n    \"@lingxia/logic\": \"{range}\"\n  }}\n}}\n"),
        )
        .unwrap();
        fs::write(
            root.join("lxapp.json"),
            "{\n  \"appId\": \"demo\",\n  \"version\": \"1.0.0\"\n}\n",
        )
        .unwrap();

        let prepared = build_plan(root).unwrap();
        assert!(!prepared.line_behind());
        assert!(prepared.edits.is_empty());
        assert_eq!(prepared.min_runtime_edits.len(), 1);

        let plan_for = |min_runtime: &str| {
            fs::write(
                root.join("lxapp.json"),
                format!("{{\n  \"version\": \"1.0.0\",\n  \"minRuntime\": \"{min_runtime}\"\n}}\n"),
            )
            .unwrap();
            build_plan(root).unwrap().min_runtime_edits
        };
        let floor = crate::versions::min_runtime_floor();
        let raised = plan_for("0.1.0");
        assert_eq!(
            raised[0].changes,
            vec![format!("minRuntime: 0.1.0 -> {floor}")]
        );
        assert!(plan_for("99.0.0").is_empty());
        assert!(plan_for(&floor).is_empty());
    }
}
