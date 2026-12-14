//! The CLI a project builds with. `.lingxia-version`, found from the working directory up,
//! names a line (`0.33`: its newest patch) or an exact release (`0.33.2`). A `lingxia` of another
//! version runs the pinned one instead, installed under `~/.lingxia/cli/versions/<version>/`
//! with its `lxdev`, so upgrading the global CLI never moves a project to another line: only
//! `lingxia upgrade` inside it does.

use crate::{github, update};
use anyhow::{Context, Result, anyhow, bail};
use semver::Version;
use std::fs;
use std::path::{Path, PathBuf};

pub use lingxia_control_protocol::dev_session::compat::{
    CLI_PIN_FILE as PIN_FILE, PINNED_CLI_ENV as PINNED_ENV,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pin {
    Line(u64, u64),
    Exact(Version),
}

impl std::fmt::Display for Pin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Pin::Line(major, minor) => write!(f, "{major}.{minor}"),
            Pin::Exact(version) => write!(f, "{version}"),
        }
    }
}

impl Pin {
    pub fn parse(text: &str) -> Result<Self> {
        let value = text
            .lines()
            .map(|line| line.split('#').next().unwrap_or("").trim())
            .find(|line| !line.is_empty())
            .ok_or_else(|| anyhow!("names no version"))?;
        if let Ok(version) = Version::parse(value) {
            return Ok(Pin::Exact(version));
        }
        let parts: Vec<&str> = value.split('.').collect();
        if let [major, minor] = parts.as_slice()
            && let (Ok(major), Ok(minor)) = (major.parse(), minor.parse())
        {
            return Ok(Pin::Line(major, minor));
        }
        bail!("\"{value}\" is not a line (0.33) or a release (0.33.2)")
    }

    /// Whether the running CLI is the one this pin asks for: on its line, or that release.
    fn admits(&self, version: &Version) -> bool {
        match self {
            Pin::Line(major, minor) => (version.major, version.minor) == (*major, *minor),
            Pin::Exact(exact) => exact == version,
        }
    }

    /// The pin for this CLI's line, as `lingxia new` and `lingxia upgrade` write it.
    pub fn line_of(version: &str) -> Option<Self> {
        let version = Version::parse(version).ok()?;
        Some(Pin::Line(version.major, version.minor))
    }
}

/// The nearest `.lingxia-version` at or above `start`.
pub fn find_pin_file(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .map(|dir| dir.join(PIN_FILE))
        .find(|file| file.is_file())
}

pub fn read_pin(file: &Path) -> Result<Pin> {
    let text = fs::read_to_string(file).with_context(|| format!("read {}", file.display()))?;
    Pin::parse(&text).with_context(|| format!("{}", file.display()))
}

/// Writes `pin` into the project at `root`, replacing what its own pin file said.
pub fn write_pin(root: &Path, pin: &Pin) -> Result<()> {
    let file = root.join(PIN_FILE);
    fs::write(&file, format!("{pin}\n")).with_context(|| format!("write {}", file.display()))
}

/// Commands the CLI that was started answers itself: `upgrade` moves the global CLI and the
/// project's pin, and the `__` helpers are its own.
fn runs_here(args: &[String]) -> bool {
    args.iter()
        .skip(1)
        .find(|arg| !arg.starts_with('-'))
        .is_some_and(|command| command == "upgrade" || command.starts_with("__"))
}

/// Runs the CLI the project's pin names in place of this one, and returns its exit code; `None`
/// when this CLI is the one to run.
pub fn delegate(args: &[String]) -> Result<Option<i32>> {
    if std::env::var_os(PINNED_ENV).is_some() || runs_here(args) {
        return Ok(None);
    }
    let Some(dir) = pinned_dir(&std::env::current_dir()?)? else {
        return Ok(None);
    };
    let (dir, file) = dir;
    let exe = dir.join(update::binary_file_name("lingxia"));
    run(&exe, &args[1..], &file).map(Some)
}

/// The installed directory of the CLI the pin above `cwd` names, with the pin file; `None` when
/// there is no pin, it admits this CLI, or this CLI is a checkout build, which always runs as is.
pub fn pinned_dir(cwd: &Path) -> Result<Option<(PathBuf, PathBuf)>> {
    let Some(file) = find_pin_file(cwd) else {
        return Ok(None);
    };
    let pin = read_pin(&file)?;
    let current = Version::parse(env!("CARGO_PKG_VERSION")).context("parse the CLI version")?;
    if pin.admits(&current) || !crate::runner_cache::CliBuild::current().release {
        return Ok(None);
    }
    let version = resolve(&pin, &file)?;
    Ok(Some((ensure_installed(&version)?, file)))
}

fn versions_root() -> Result<PathBuf> {
    Ok(crate::state_root::lingxia_dir()?
        .join("cli")
        .join("versions"))
}

fn installed(root: &Path) -> Vec<Version> {
    let mut found: Vec<Version> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            entry
                .path()
                .join(update::binary_file_name("lingxia"))
                .is_file()
        })
        .filter_map(|entry| Version::parse(entry.file_name().to_str()?).ok())
        .collect();
    found.sort();
    found
}

/// The release a pin runs: an exact pin is itself; a line is its newest patch, checked once a
/// day, falling back to the newest one installed when the check fails.
fn resolve(pin: &Pin, file: &Path) -> Result<Version> {
    let (major, minor) = match pin {
        Pin::Exact(version) => return Ok(version.clone()),
        Pin::Line(major, minor) => (*major, *minor),
    };
    let have = installed(&versions_root()?)
        .into_iter()
        .rev()
        .find(|v| (v.major, v.minor) == (major, minor));
    let on_line = |releases: &[github::CliReleaseTag]| {
        update::latest_on_line(releases, (major, minor))
            .and_then(|release| Version::parse(&release.version).ok())
    };
    // A day-old list may predate the line, or be what an offline check left: ask again once.
    let newest = match update::cli_releases(false) {
        Ok((releases, false)) if have.is_none() && on_line(&releases).is_none() => {
            update::cli_releases(true).map(|(releases, _)| on_line(&releases))
        }
        other => other.map(|(releases, _)| on_line(&releases)),
    };
    match (newest, have) {
        (Ok(Some(newest)), Some(have)) => Ok(newest.max(have)),
        (Ok(Some(newest)), None) => Ok(newest),
        (_, Some(have)) => Ok(have),
        (Ok(None), None) => bail!(
            "{}: no lingxia release is on the {major}.{minor} line; name a released line, or \
             run `lingxia upgrade` in the project to move it to this CLI's",
            file.display()
        ),
        (Err(err), None) => Err(err).with_context(|| {
            format!(
                "{} pins lingxia {major}.{minor}, which is not installed",
                file.display()
            )
        }),
    }
}

/// `~/.lingxia/cli/versions/<version>/` with that release's `lingxia` and `lxdev`, each
/// checked against the release's SHA-256 list.
fn ensure_installed(version: &Version) -> Result<PathBuf> {
    let root = versions_root()?;
    let dir = root.join(version.to_string());
    if dir.join(update::binary_file_name("lingxia")).is_file() {
        return Ok(dir);
    }
    eprintln!("Installing lingxia {version}, which this project pins...");
    let repo = update::release_repo_for_current_install();
    let tag = format!("lingxia-cli-v{version}");
    let shasums_name = format!("SHASUMS256-{version}.txt");
    let shasums = github::download_release_asset_from_repo(&repo, &tag, &shasums_name)
        .with_context(|| format!("download {shasums_name} from {repo} ({tag})"))?;
    let shasums = String::from_utf8_lossy(&shasums);
    let suffix = update::platform_suffix()?;
    let staging = root.join(format!(".{version}-{}", std::process::id()));
    fs::create_dir_all(&staging).with_context(|| format!("create {}", staging.display()))?;
    let result = (|| -> Result<()> {
        for name in ["lingxia", "lxdev"] {
            let asset = format!("{name}-{suffix}");
            let bytes = github::download_release_asset_from_repo(&repo, &tag, &asset)
                .with_context(|| format!("download {asset} from {repo} ({tag})"))?;
            let expected = crate::sdk_cache::shasum_for(&shasums, &asset)
                .ok_or_else(|| anyhow!("{shasums_name} has no entry for {asset}"))?;
            let actual = crate::sdk_cache::sha256_hex(&bytes);
            if actual != expected {
                bail!("{asset}: SHA-256 {actual} is not the release's {expected}");
            }
            let path = staging.join(update::binary_file_name(name));
            fs::write(&path, bytes).with_context(|| format!("write {}", path.display()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
            }
        }
        // Another run may have installed it meanwhile: its copy is as good as this one.
        match fs::rename(&staging, &dir) {
            Ok(()) => Ok(()),
            Err(_) if dir.join(update::binary_file_name("lingxia")).is_file() => Ok(()),
            Err(err) => Err(err).with_context(|| format!("install {}", dir.display())),
        }
    })();
    let _ = fs::remove_dir_all(&staging);
    result?;
    Ok(dir)
}

/// Runs `exe` with `args` for the pin in `file`; replaces this process where the OS can.
pub fn run(exe: &Path, args: &[String], file: &Path) -> Result<i32> {
    let mut command = std::process::Command::new(exe);
    command.args(args).env(PINNED_ENV, file);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = command.exec();
        Err(err).with_context(|| format!("run {}", exe.display()))
    }
    #[cfg(not(unix))]
    {
        let status = command
            .status()
            .with_context(|| format!("run {}", exe.display()))?;
        Ok(status.code().unwrap_or(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pin_is_a_line_or_a_release() {
        assert_eq!(Pin::parse("0.33\n").unwrap(), Pin::Line(0, 33));
        assert_eq!(
            Pin::parse("# the CLI this app builds with\n0.33.2\n").unwrap(),
            Pin::Exact(Version::new(0, 33, 2))
        );
        assert!(Pin::parse("latest").is_err());
        assert!(Pin::parse("\n").is_err());
        assert_eq!(Pin::Line(0, 33).to_string(), "0.33");
    }

    #[test]
    fn a_line_admits_its_patches_and_a_release_only_itself() {
        let v = |s: &str| Version::parse(s).unwrap();
        assert!(Pin::Line(0, 33).admits(&v("0.33.7")));
        assert!(!Pin::Line(0, 33).admits(&v("0.34.0")));
        assert!(Pin::Exact(v("0.33.2")).admits(&v("0.33.2")));
        assert!(!Pin::Exact(v("0.33.2")).admits(&v("0.33.3")));
    }

    #[test]
    fn upgrade_and_internal_helpers_run_in_the_started_cli() {
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(runs_here(&args(&["lingxia", "upgrade", "--yes"])));
        assert!(runs_here(&args(&["lingxia", "__sync-skill"])));
        assert!(!runs_here(&args(&["lingxia", "build", "--release"])));
        assert!(!runs_here(&args(&["lingxia"])));
    }

    #[test]
    fn the_nearest_pin_file_wins() {
        let root = tempfile::tempdir().unwrap();
        let app = root.path().join("host/lxapp");
        fs::create_dir_all(&app).unwrap();
        fs::write(root.path().join("host").join(PIN_FILE), "0.33\n").unwrap();
        assert_eq!(
            find_pin_file(&app),
            Some(root.path().join("host").join(PIN_FILE))
        );
        fs::write(app.join(PIN_FILE), "0.34\n").unwrap();
        assert_eq!(find_pin_file(&app), Some(app.join(PIN_FILE)));
    }
}
