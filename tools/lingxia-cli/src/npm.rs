use anyhow::{Context, Result, bail};
use colored::Colorize;
use lingxia_control_protocol::dev_session::compat::{self, PackageManager};
use std::path::Path;
use std::process::{Command, Stdio};

pub(crate) fn command() -> &'static str {
    if cfg!(windows) { "npm.cmd" } else { "npm" }
}

/// The command that installs the packages of `root`, for a message.
pub(crate) fn install_line(root: &Path) -> &'static str {
    compat::package_manager(root).install()
}

/// Installs the packages of `root` with its own package manager; `frozen` takes exactly what the
/// lockfile holds.
pub(crate) fn install(root: &Path, frozen: bool, reason: &str) -> Result<()> {
    let manager = compat::package_manager(root);
    let (mut command, args): (Command, &[&str]) = match manager {
        PackageManager::Npm if frozen && root.join("package-lock.json").is_file() => {
            (Command::new(command()), &["ci"])
        }
        PackageManager::Npm => (Command::new(command()), &["install"]),
        PackageManager::Pnpm if frozen => (pnpm(), &["install", "--frozen-lockfile"]),
        // pnpm takes the lockfile as it is under CI, unless told otherwise.
        PackageManager::Pnpm => (pnpm(), &["install", "--no-frozen-lockfile"]),
    };
    let name = match manager {
        PackageManager::Npm => "npm",
        PackageManager::Pnpm => "pnpm",
    };
    println!(
        "  {} {name} {} in {} ({reason})",
        "▸".cyan(),
        args.join(" "),
        root.display()
    );
    command.args(args);
    if manager == PackageManager::Npm {
        command.args(["--no-audit", "--no-fund"]);
    }
    // Captured: its progress output would interleave with the build's.
    let output = command
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("cannot start {name}; install it"))?;
    if output.status.success() {
        return Ok(());
    }
    // pnpm reports its errors on stdout.
    let mut said = match manager {
        PackageManager::Npm => Vec::new(),
        PackageManager::Pnpm => output.stdout,
    };
    said.extend_from_slice(&output.stderr);
    let said = String::from_utf8_lossy(&said);
    let shown = tail(&said, 6);
    match missing_view_hint(root, &said) {
        Some(hint) => bail!("{shown}\n{hint}"),
        None => bail!("{shown}"),
    }
}

/// On Windows pnpm is `pnpm.cmd` or `pnpm.exe`, by how it was installed; cmd finds either.
fn pnpm() -> Command {
    if cfg!(windows) {
        let mut command = Command::new("cmd");
        command.args(["/C", "pnpm"]);
        command
    } else {
        Command::new("pnpm")
    }
}

/// The last `lines` lines of `text` that say something.
pub(crate) fn tail(text: &str, lines: usize) -> String {
    let kept: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    kept[kept.len().saturating_sub(lines)..].join("\n")
}

/// What to run when the output `said` of an install in `root` tells that the registry has no such
/// `@lingxia/view`. With a package that peers on it in the project, npm reports that as a conflict
/// with an undefined version.
fn missing_view_hint(root: &Path, said: &str) -> Option<String> {
    let names_view = |line: &str| {
        line.contains(compat::VIEW_PACKAGE) || line.to_ascii_lowercase().contains("@lingxia%2fview")
    };
    let missing = said.lines().any(|line| {
        names_view(line)
            && (line.contains("No matching version found")
                || line.contains(" 404")
                || line.contains("Found: @lingxia/view@undefined"))
    });
    if !missing {
        return None;
    }
    let target = said
        .split("@lingxia/view@")
        .skip(1)
        .find_map(|rest| {
            let spec = rest.trim_start_matches('"');
            compat::line(spec.split(['"', '\'', ' ', '\n']).next()?)
        })
        .unwrap_or_else(|| crate::compat::target_line(root));
    let tool = compat::line(env!("LINGXIA_SDK_VERSION"))?;
    (compat::BUILD_TARGET_FLOOR..=tool)
        .contains(&target)
        .then(|| {
            format!(
                "If your registry has no @lingxia/view {}.{}, run there: {} {}",
                target.0,
                target.1,
                compat::package_manager(root).add(),
                compat::view_tarball_on(target)
            )
        })
}

#[cfg(test)]
mod tests {
    use super::{compat, install_line, missing_view_hint};

    #[test]
    fn only_a_registry_without_the_view_is_answered_with_its_copy() {
        let (major, minor) = compat::line(env!("LINGXIA_SDK_VERSION")).unwrap();
        let line = format!("{major}.{minor}");
        let dir = tempfile::tempdir().unwrap();
        let hint = |said: &str| missing_view_hint(dir.path(), said);
        let answer = |add: &str| {
            Some(format!(
                "If your registry has no @lingxia/view {line}, run there: {add} {}",
                compat::view_tarball(env!("LINGXIA_SDK_VERSION"))
            ))
        };
        for said in [
            format!(
                "npm error code ETARGET\nnpm error notarget No matching version found for @lingxia/view@~{line}.0.\n"
            ),
            "npm error code E404\nnpm error 404 Not Found - GET https://npm.example.com/@lingxia%2fview - Not found\n".to_string(),
            format!(
                "npm error code ERESOLVE\nnpm error Found: @lingxia/view@undefined\nnpm error node_modules/@lingxia/view\nnpm error   @lingxia/view@\"~{line}.0\" from the root project\n"
            ),
        ] {
            assert_eq!(hint(&said), answer("npm install"), "{said}");
        }
        for said in [
            "npm error code ERESOLVE\nnpm error Found: @lingxia/view@0.41.0\n",
            "npm error code E404\nnpm error 404 '@acme/thing@1' could not be found\n",
            "npm error code ENOTFOUND\nnpm error request to https://npm.example.com/@lingxia%2fview failed\n",
            "npm error code ETARGET\nnpm error notarget No matching version found for @lingxia/view@~0.9.0.\n",
        ] {
            assert_eq!(hint(said), None, "{said}");
        }

        std::fs::write(dir.path().join("pnpm-lock.yaml"), "").unwrap();
        for said in [
            format!(
                " ERR_PNPM_NO_MATCHING_VERSION  No matching version found for @lingxia/view@~{line}.0 while fetching it from https://npm.example.com/\n"
            ),
            " ERR_PNPM_FETCH_404  GET https://npm.example.com/@lingxia%2Fview: Not Found - 404\n"
                .to_string(),
        ] {
            assert_eq!(hint(&said), answer("pnpm add"), "{said}");
        }
    }

    #[test]
    fn the_nearest_lockfile_names_the_package_manager() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("apps/one");
        std::fs::create_dir_all(&app).unwrap();
        assert_eq!(install_line(&app), "npm install");
        std::fs::write(dir.path().join("pnpm-lock.yaml"), "").unwrap();
        assert_eq!(install_line(&app), "pnpm install");
        // A repository of its own inside that folder.
        std::fs::create_dir(app.join(".git")).unwrap();
        assert_eq!(install_line(&app), "npm install");
        std::fs::remove_dir(app.join(".git")).unwrap();
        std::fs::write(app.join("package-lock.json"), "{}").unwrap();
        assert_eq!(install_line(&app), "npm install");
    }

    #[test]
    fn resolves_platform_npm_command() {
        if cfg!(windows) {
            assert_eq!(super::command(), "npm.cmd");
        } else {
            assert_eq!(super::command(), "npm");
        }
    }
}
