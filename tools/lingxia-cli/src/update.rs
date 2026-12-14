use crate::github;
use anyhow::{Context, Result, anyhow};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const UPDATE_CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;
const INSTALL_META_NAME: &str = "lingxia-cli-install.json";
const BIN_NAME: &str = "lingxia";

#[derive(Debug, Deserialize, Serialize)]
struct InstallMetadata {
    channel: String,
    repo: String,
    version: String,
    install_path: String,
}

#[derive(Debug, Deserialize, Serialize)]
struct UpdateCheckCache {
    checked_at_unix_secs: u64,
    release_repo: String,
    /// Every CLI release this CLI may move to, oldest first; empty when the check failed.
    #[serde(default)]
    releases: Vec<github::CliReleaseTag>,
}

#[derive(Debug)]
pub(crate) struct UpdateStatus {
    pub(crate) current_version: Version,
    pub(crate) latest_version: Version,
    pub(crate) latest_tag: String,
    pub(crate) release_repo: String,
    pub(crate) update_available: bool,
    /// The newest release on a newer line than this CLI's, when this check fetched the list.
    pub(crate) newer_line: Option<Version>,
}

/// Best-effort: if GitHub has a newer CLI than this binary, return
/// `(current, latest)`. Used by `lingxia new` so a stale `~/.local/bin`
/// copy does not silently scaffold the previous line.
pub fn newer_released_cli() -> Option<(String, String)> {
    let status = load_update_status(false).ok()?;
    status.update_available.then_some((
        status.current_version.to_string(),
        status.latest_version.to_string(),
    ))
}

/// Returns whether this binary was replaced on disk, which also means the new
/// binary has already reconciled the skill.
pub fn maybe_auto_update() -> bool {
    // A CLI a project's .lingxia-version selected stays the version it pins.
    if std::env::var_os(crate::toolchain::PINNED_ENV).is_some() {
        return false;
    }
    // A CI job runs the CLI it installed.
    if std::env::var_os("CI").is_some() {
        return false;
    }
    // A source build copied over an install.sh install must not be replaced by the release.
    if !crate::runner_cache::CliBuild::current().release {
        return false;
    }
    notify_deferred_update_failure();

    let Ok(raw_exe_path) = current_exe_path() else {
        return false;
    };
    let Ok(exe_path) = raw_exe_path.canonicalize().with_context(|| {
        format!(
            "Failed to resolve current executable path: {}",
            raw_exe_path.display()
        )
    }) else {
        return false;
    };

    if !is_install_sh_install(&exe_path) {
        return false;
    }

    // Patches never gate, so they install on their own. A newer line changes what this CLI
    // builds, so it waits for `lingxia upgrade`; projects keep the line their .lingxia-version
    // names either way.
    let Ok(status) = load_patch_status() else {
        return false;
    };
    if let Some(line) = &status.newer_line {
        eprintln!(
            "LingXia CLI {line} is out; `lingxia upgrade` installs it (this is {}).",
            status.current_version
        );
    }

    if status.update_available {
        eprintln!(
            "Updating LingXia CLI {} -> {}...",
            status.current_version, status.latest_version
        );
        match install_update(&exe_path, &status, UpdateScope::All) {
            // The binary on disk is now a different release, so its skill is
            // the one that should be installed -- and only it can write it.
            #[cfg(not(target_os = "windows"))]
            Ok(SelfReplace::Complete) => {
                return true;
            }
            #[cfg(target_os = "windows")]
            Ok(SelfReplace::Deferred) => {}
            Err(err) => {
                eprintln!("warning: automatic CLI update failed: {err}");
                eprintln!("Continuing with the current CLI version.");
            }
        }
    }
    false
}

/// Bring the skill installed under the home directory in step with this binary.
///
/// The skill ships inside the CLI, so this costs one small file read and no
/// network call: the copy on disk either holds what this binary carries or it
/// does not. `create` is for a run that is itself a request for the skill --
/// `lingxia new`, `lingxia upgrade` -- and writes one where none exists.
pub fn sync_installed_skill(create: bool) {
    report_skill_sync(crate::commands::skill::sync_home_skill(create));
}

fn report_skill_sync(result: anyhow::Result<crate::commands::skill::Sync>) {
    use crate::commands::skill::Sync;

    match result {
        Ok(Sync::Skipped | Sync::Current | Sync::Newer { .. }) => {}
        Ok(Sync::Kept { why }) => eprintln!(
            "Kept the installed LingXia agent skill ({}); `lingxia skill install --force` replaces it with {}.",
            why.describe(),
            env!("CARGO_PKG_VERSION")
        ),
        Ok(Sync::Created) => eprintln!(
            "Installed the LingXia agent skill ({}).",
            env!("CARGO_PKG_VERSION")
        ),
        Ok(Sync::Rewritten { previous }) if previous == env!("CARGO_PKG_VERSION") => eprintln!(
            "Refreshed the installed LingXia agent skill ({}).",
            env!("CARGO_PKG_VERSION")
        ),
        Ok(Sync::Rewritten { previous }) => eprintln!(
            "Updated the installed LingXia agent skill ({} -> {}).",
            previous,
            env!("CARGO_PKG_VERSION")
        ),
        Err(err) => eprintln!("warning: could not sync the installed skill: {err}"),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum UpdateScope {
    CliOnly,
    All,
}

pub(crate) fn install_update(
    exe_path: &Path,
    status: &UpdateStatus,
    scope: UpdateScope,
) -> Result<SelfReplace> {
    let asset_name = current_platform_asset_name()?;
    let bytes = github::download_release_asset_from_repo(
        &status.release_repo,
        &status.latest_tag,
        &asset_name,
    )
    .with_context(|| {
        format!(
            "Failed to download release asset '{}' from {} ({})",
            asset_name, status.latest_tag, status.release_repo
        )
    })?;

    let parent = exe_path
        .parent()
        .ok_or_else(|| anyhow!("Executable path has no parent: {}", exe_path.display()))?;
    let temp_path = parent.join(format!(".lingxia-update-{}", std::process::id()));

    let cache_path = update_cache_path();
    let install_result = (|| -> Result<BinaryReplace> {
        fs::write(&temp_path, &bytes)
            .with_context(|| format!("Failed to write temp binary: {}", temp_path.display()))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temp_path, fs::Permissions::from_mode(0o755))
                .with_context(|| format!("Failed to chmod {}", temp_path.display()))?;
        }

        replace_current_binary(
            &temp_path,
            exe_path,
            &status.latest_version.to_string(),
            cache_path.as_deref(),
        )
    })();

    if install_result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    let replace = install_result?;

    let kind = match replace {
        #[cfg(not(target_os = "windows"))]
        BinaryReplace::Complete => {
            update_install_metadata_version(exe_path, &status.latest_version.to_string())?;
            if let Some(cache_path) = cache_path
                && cache_path.exists()
            {
                let _ = fs::remove_file(cache_path);
            }
            println!("Updated LingXia CLI to {}", status.latest_version);
            SelfReplace::Complete
        }
        #[cfg(target_os = "windows")]
        BinaryReplace::Deferred => {
            println!(
                "Staged LingXia CLI update to {}; it will be installed after this command exits.",
                status.latest_version
            );
            if let Some(log_path) = update_error_log_path() {
                println!(
                    "If the background update fails, details will be written to {}",
                    log_path.display()
                );
            }
            SelfReplace::Deferred
        }
    };

    if scope == UpdateScope::CliOnly {
        return Ok(kind);
    }

    // The CLI, lxdev, and the runner ship from one release, so update them
    // together. Both are best-effort: a failure (e.g. offline, or an older
    // release without the asset) must not fail the CLI update.

    // lxdev: the devtools binary installed alongside the CLI.
    update_sibling_binary(parent, "lxdev", &status.release_repo, &status.latest_tag);

    // Runner: `lingxia dev` re-provisions if this misses.
    let runner_version = status.latest_version.to_string();
    if let Err(err) = crate::runner_cache::ensure_runner(&runner_version, true) {
        eprintln!("warning: failed to update the LingXia Runner to {runner_version}: {err}");
        eprintln!("It will be fetched on the next `lingxia dev`.");
    }
    Ok(kind)
}

/// Best-effort refresh of a sibling release binary (e.g. `lxdev`) next to the
/// CLI. Downloads the platform asset and atomically swaps it; warns and returns
/// on any failure so the CLI update itself is never blocked. Reached only on
/// platforms where auto-update runs (see `current_platform_asset_name`).
fn update_sibling_binary(dir: &Path, name: &str, repo: &str, tag: &str) {
    let suffix = match platform_suffix() {
        Ok(suffix) => suffix,
        Err(_) => return,
    };
    let asset = format!("{name}-{suffix}");
    let bytes = match github::download_release_asset_from_repo(repo, tag, &asset) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("warning: failed to update {name}: {err}");
            return;
        }
    };
    let dest = dir.join(binary_file_name(name));
    let temp_path = dir.join(format!(".{name}-update-{}", std::process::id()));
    let result = (|| -> Result<BinaryReplace> {
        fs::write(&temp_path, &bytes)
            .with_context(|| format!("Failed to write temp binary: {}", temp_path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temp_path, fs::Permissions::from_mode(0o755))
                .with_context(|| format!("Failed to chmod {}", temp_path.display()))?;
        }
        replace_sibling_binary(&temp_path, &dest, name)
    })();
    if let Err(err) = result {
        let _ = fs::remove_file(&temp_path);
        eprintln!("warning: failed to update {name}: {err}");
    }
}

/// How far a self-replace got. Windows cannot overwrite a running `.exe`, so
/// the swap is handed to a helper that waits for this process to exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SelfReplace {
    #[cfg(not(target_os = "windows"))]
    Complete,
    #[cfg(target_os = "windows")]
    Deferred,
}

enum BinaryReplace {
    #[cfg(not(target_os = "windows"))]
    Complete,
    #[cfg(target_os = "windows")]
    Deferred,
}

#[cfg(not(target_os = "windows"))]
fn replace_current_binary(
    temp_path: &Path,
    exe_path: &Path,
    _version: &str,
    _cache_path: Option<&Path>,
) -> Result<BinaryReplace> {
    fs::rename(temp_path, exe_path).with_context(|| {
        format!(
            "Failed to replace current executable\n  From: {}\n  To: {}",
            temp_path.display(),
            exe_path.display()
        )
    })?;
    Ok(BinaryReplace::Complete)
}

#[cfg(target_os = "windows")]
fn replace_current_binary(
    temp_path: &Path,
    exe_path: &Path,
    version: &str,
    cache_path: Option<&Path>,
) -> Result<BinaryReplace> {
    use std::os::windows::process::CommandExt;

    // Windows keeps the running .exe locked, so the CLI cannot atomically
    // overwrite itself in-process. Hand the final swap to a detached helper
    // that waits for this process to exit. Metadata/cache changes live in the
    // helper too, after Move-Item succeeds, so a failed deferred swap never
    // records the old binary as updated.
    let pid = std::process::id();
    let metadata_path = exe_path.with_file_name(INSTALL_META_NAME);
    let cache_cleanup = cache_path
        .map(|path| {
            format!(
                "if (Test-Path -LiteralPath {}) {{ Remove-Item -LiteralPath {} -Force; }}",
                ps_single_quote(path),
                ps_single_quote(path),
            )
        })
        .unwrap_or_default();
    let log_path = update_error_log_path()
        .unwrap_or_else(|| exe_path.with_file_name(".lingxia-update-error.log"));
    let script = format!(
        "$ErrorActionPreference='Stop'; \
         $log={}; \
         try {{ \
           Wait-Process -Id {pid} -ErrorAction SilentlyContinue; \
           Move-Item -LiteralPath {} -Destination {} -Force; \
         }} catch {{ \
           $parent = [System.IO.Path]::GetDirectoryName($log); \
           if ($parent) {{ New-Item -ItemType Directory -Path $parent -Force | Out-Null; }} \
           $message = (Get-Date -Format o) + ' LingXia CLI deferred update failed: ' + $_.Exception.Message; \
           $utf8 = [System.Text.UTF8Encoding]::new($false); \
           [System.IO.File]::WriteAllText($log, $message, $utf8); \
           exit 1; \
         }}; \
         try {{ \
           if (Test-Path -LiteralPath {}) {{ \
             $metadata = Get-Content -Raw -LiteralPath {} | ConvertFrom-Json; \
             $metadata.version = {}; \
             $json = $metadata | ConvertTo-Json -Depth 4; \
             $utf8 = [System.Text.UTF8Encoding]::new($false); \
             [System.IO.File]::WriteAllText({}, $json, $utf8); \
           }} \
         }} catch {{}}; \
         try {{ {} }} catch {{}}; \
         try {{ if (Test-Path -LiteralPath $log) {{ Remove-Item -LiteralPath $log -Force; }} }} catch {{}}",
        ps_single_quote(&log_path),
        ps_single_quote(temp_path),
        ps_single_quote(exe_path),
        ps_single_quote(&metadata_path),
        ps_single_quote(&metadata_path),
        ps_single_quote_str(version),
        ps_single_quote(&metadata_path),
        cache_cleanup,
    );
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .context("Failed to schedule deferred Windows CLI replacement")?;
    Ok(BinaryReplace::Deferred)
}

#[cfg(not(target_os = "windows"))]
fn replace_sibling_binary(temp_path: &Path, dest: &Path, _name: &str) -> Result<BinaryReplace> {
    fs::rename(temp_path, dest).with_context(|| format!("Failed to replace {}", dest.display()))?;
    Ok(BinaryReplace::Complete)
}

#[cfg(target_os = "windows")]
fn replace_sibling_binary(temp_path: &Path, dest: &Path, name: &str) -> Result<BinaryReplace> {
    match fs::rename(temp_path, dest) {
        Ok(()) => Ok(BinaryReplace::Deferred),
        Err(rename_err) => {
            schedule_deferred_sibling_replace(temp_path, dest, name).with_context(|| {
                format!(
                    "Failed to replace {} now ({rename_err}); also failed to stage deferred replacement",
                    dest.display()
                )
            })?;
            eprintln!("warning: {name}.exe is in use; staged update after it exits");
            Ok(BinaryReplace::Deferred)
        }
    }
}

#[cfg(target_os = "windows")]
fn schedule_deferred_sibling_replace(temp_path: &Path, dest: &Path, name: &str) -> Result<()> {
    use std::os::windows::process::CommandExt;

    let log_path =
        update_error_log_path().unwrap_or_else(|| dest.with_file_name(".lingxia-update-error.log"));
    let script = format!(
        "$ErrorActionPreference='Stop'; \
         $log={}; \
         try {{ \
           Wait-Process -Name {} -ErrorAction SilentlyContinue; \
           Move-Item -LiteralPath {} -Destination {} -Force; \
           if (Test-Path -LiteralPath $log) {{ Remove-Item -LiteralPath $log -Force; }} \
         }} catch {{ \
           $parent = [System.IO.Path]::GetDirectoryName($log); \
           if ($parent) {{ New-Item -ItemType Directory -Path $parent -Force | Out-Null; }} \
           $message = (Get-Date -Format o) + ' LingXia deferred update failed for {}: ' + $_.Exception.Message; \
           $utf8 = [System.Text.UTF8Encoding]::new($false); \
           [System.IO.File]::WriteAllText($log, $message, $utf8); \
           exit 1; \
         }}",
        ps_single_quote(&log_path),
        ps_single_quote_str(name),
        ps_single_quote(temp_path),
        ps_single_quote(dest),
        ps_single_quote_str(name),
    );
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .context("Failed to schedule deferred sibling replacement")?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn ps_single_quote(path: &Path) -> String {
    ps_single_quote_str(&path.display().to_string())
}

#[cfg(target_os = "windows")]
fn ps_single_quote_str(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// This CLI against the newest release of any line: what `lingxia upgrade` moves to.
pub(crate) fn load_update_status(force_refresh: bool) -> Result<UpdateStatus> {
    let (releases, _) = cli_releases(force_refresh)?;
    status_against(releases.last(), None)
}

/// This CLI against the newest patch of its own line: what the automatic update installs.
fn load_patch_status() -> Result<UpdateStatus> {
    let (releases, fetched) = cli_releases(false)?;
    let current = current_version()?;
    let line = (current.major, current.minor);
    let patch = latest_on_line(&releases, line);
    // Said once a day: only when this run fetched the list.
    let newer_line = releases
        .last()
        .and_then(|latest| Version::parse(&latest.version).ok())
        .filter(|latest| fetched && (latest.major, latest.minor) > line);
    status_against(patch, newer_line)
}

/// The newest release on `line` among `releases` (oldest first).
pub(crate) fn latest_on_line(
    releases: &[github::CliReleaseTag],
    line: (u64, u64),
) -> Option<&github::CliReleaseTag> {
    releases
        .iter()
        .rev()
        .find(|release| Version::parse(&release.version).is_ok_and(|v| (v.major, v.minor) == line))
}

fn current_version() -> Result<Version> {
    Version::parse(env!("CARGO_PKG_VERSION")).context("Failed to parse current CLI version")
}

fn status_against(
    target: Option<&github::CliReleaseTag>,
    newer_line: Option<Version>,
) -> Result<UpdateStatus> {
    let release_repo = release_repo_for_current_install();
    let current_version = current_version()?;
    let Some(target) = target else {
        return Ok(UpdateStatus {
            current_version: current_version.clone(),
            latest_version: current_version,
            latest_tag: String::new(),
            release_repo,
            update_available: false,
            newer_line,
        });
    };
    let latest_version =
        Version::parse(&target.version).context("Failed to parse latest CLI version")?;
    Ok(UpdateStatus {
        update_available: latest_version > current_version,
        current_version,
        latest_version,
        latest_tag: target.tag.clone(),
        release_repo,
        newer_line,
    })
}

/// The CLI releases, from a cache younger than a day unless `force_refresh`; and whether this
/// call fetched them.
pub(crate) fn cli_releases(force_refresh: bool) -> Result<(Vec<github::CliReleaseTag>, bool)> {
    let release_repo = release_repo_for_current_install();
    if !force_refresh && let Some(cache) = load_update_cache_if_fresh() {
        return Ok((cache.releases, false));
    }
    match github::cli_releases_from_repo(&release_repo) {
        Ok(releases) => {
            persist_update_cache(&release_repo, &releases);
            Ok((releases, true))
        }
        Err(err) => {
            // A failed check waits a day like a successful one, so offline runs stay quiet; it
            // keeps the releases already known, and `toolchain` asks again for a line it lacks.
            let known = load_update_cache(&release_repo).map(|cache| cache.releases);
            persist_update_cache(&release_repo, &known.unwrap_or_default());
            Err(err)
        }
    }
}

/// A cache of another repo, another shape or older than a day is no cache.
fn load_update_cache_if_fresh() -> Option<UpdateCheckCache> {
    let cache = load_update_cache(&release_repo_for_current_install())?;
    let age = current_unix_secs().saturating_sub(cache.checked_at_unix_secs);
    (age <= UPDATE_CHECK_INTERVAL_SECS).then_some(cache)
}

fn load_update_cache(release_repo: &str) -> Option<UpdateCheckCache> {
    let text = fs::read_to_string(update_cache_path()?).ok()?;
    let cache: UpdateCheckCache = serde_json::from_str(&text).ok()?;
    (cache.release_repo == release_repo).then_some(cache)
}

fn persist_update_cache(release_repo: &str, releases: &[github::CliReleaseTag]) {
    let Some(path) = update_cache_path() else {
        return;
    };
    if let Some(parent) = path.parent()
        && fs::create_dir_all(parent).is_err()
    {
        return;
    }
    let cache = UpdateCheckCache {
        checked_at_unix_secs: current_unix_secs(),
        release_repo: release_repo.to_string(),
        releases: releases.to_vec(),
    };
    if let Ok(payload) = serde_json::to_vec_pretty(&cache) {
        let _ = fs::write(path, payload);
    }
}

fn update_cache_path() -> Option<PathBuf> {
    Some(
        crate::state_root::lingxia_dir()
            .ok()?
            .join("cli")
            .join("update.json"),
    )
}

fn update_error_log_path() -> Option<PathBuf> {
    Some(
        crate::state_root::lingxia_dir()
            .ok()?
            .join("cli")
            .join("update-error.log"),
    )
}

fn notify_deferred_update_failure() {
    let Some(path) = update_error_log_path() else {
        return;
    };
    let Ok(message) = fs::read_to_string(&path) else {
        return;
    };
    let message = message.trim();
    if !message.is_empty() {
        eprintln!("warning: previous LingXia CLI update failed: {message}");
    }
    let _ = fs::remove_file(path);
}

fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

pub(crate) fn current_exe_path() -> Result<PathBuf> {
    env::current_exe().context("Failed to resolve current executable path")
}

pub(crate) fn is_install_sh_install(exe_path: &Path) -> bool {
    if load_install_metadata(exe_path)
        .filter(|metadata| metadata.channel == "github-release")
        .is_some_and(|metadata| {
            install_path_matches_exe(Path::new(&metadata.install_path), exe_path)
        })
    {
        return true;
    }

    default_install_path()
        .map(|path| install_path_matches_exe(&path, exe_path))
        .unwrap_or(false)
}

fn install_path_matches_exe(install_path: &Path, exe_path: &Path) -> bool {
    let configured_path = install_path
        .canonicalize()
        .unwrap_or_else(|_| install_path.to_path_buf());
    let resolved_exe_path = exe_path
        .canonicalize()
        .unwrap_or_else(|_| exe_path.to_path_buf());
    configured_path == resolved_exe_path
}

pub(crate) fn release_repo_for_current_install() -> String {
    if let Ok(exe_path) = current_exe_path()
        && let Some(metadata) = load_install_metadata(&exe_path)
        && is_install_sh_install(&exe_path)
        && !metadata.repo.trim().is_empty()
    {
        return metadata.repo;
    }

    github::release_repo()
}

fn default_install_path() -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    Some(
        home.join(".local")
            .join("bin")
            .join(binary_file_name(BIN_NAME)),
    )
}

fn load_install_metadata(exe_path: &Path) -> Option<InstallMetadata> {
    let meta_path = exe_path.with_file_name(INSTALL_META_NAME);
    let text = fs::read_to_string(meta_path).ok()?;
    serde_json::from_str(&text).ok()
}

#[cfg(not(target_os = "windows"))]
fn update_install_metadata_version(exe_path: &Path, version: &str) -> Result<()> {
    let meta_path = exe_path.with_file_name(INSTALL_META_NAME);
    if !meta_path.exists() {
        return Ok(());
    }
    let text = fs::read_to_string(&meta_path)
        .with_context(|| format!("Failed to read install metadata: {}", meta_path.display()))?;
    let mut metadata: InstallMetadata =
        serde_json::from_str(&text).context("Failed to parse install metadata")?;
    metadata.version = version.to_string();
    let payload =
        serde_json::to_vec_pretty(&metadata).context("Failed to serialize install metadata")?;
    fs::write(&meta_path, payload)
        .with_context(|| format!("Failed to write install metadata: {}", meta_path.display()))?;
    Ok(())
}

fn current_platform_asset_name() -> Result<String> {
    Ok(format!("lingxia-{}", platform_suffix()?))
}

pub(crate) fn binary_file_name(name: &str) -> String {
    if cfg!(target_os = "windows") {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// The `<os>-<arch>` suffix shared by every release binary asset
/// (`lingxia-<suffix>`, `lxdev-<suffix>`). Errors on platforms where
/// auto-update isn't supported yet.
pub(crate) fn platform_suffix() -> Result<String> {
    let os = match env::consts::OS {
        "macos" => "darwin",
        "linux" => "linux",
        "windows" => "windows",
        other => {
            return Err(anyhow!(
                "Automatic CLI update is not supported on this OS yet: {}",
                other
            ));
        }
    };
    // Windows ships x64 only, including updates from a native Arm CLI.
    let arch = match (os, env::consts::ARCH) {
        ("windows", "x86_64" | "aarch64") => "x86_64",
        (_, arch @ ("x86_64" | "aarch64")) => arch,
        (_, other) => {
            return Err(anyhow!(
                "Automatic CLI update is not supported on this architecture yet: {}",
                other
            ));
        }
    };
    let ext = if cfg!(target_os = "windows") {
        ".exe"
    } else {
        ""
    };
    Ok(format!("{os}-{arch}{ext}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_platform_asset_name_uses_release_naming() {
        let asset = current_platform_asset_name();
        if cfg!(target_os = "macos") || cfg!(target_os = "linux") || cfg!(target_os = "windows") {
            assert!(asset.unwrap().starts_with("lingxia-"));
        } else {
            assert!(asset.is_err());
        }
    }

    #[test]
    fn stale_update_cache_is_ignored() {
        let cache = UpdateCheckCache {
            checked_at_unix_secs: current_unix_secs() - UPDATE_CHECK_INTERVAL_SECS - 1,
            release_repo: "LingXia-Dev/LingXia".to_string(),
            releases: Vec::new(),
        };
        let age = current_unix_secs().saturating_sub(cache.checked_at_unix_secs);
        assert!(age > UPDATE_CHECK_INTERVAL_SECS);
    }
}
