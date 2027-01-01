//! The check `lingxia dev`, `lingxia build`, and `lxdev test` run before they
//! start, and `lingxia doctor --project` prints.
//!
//! A project inside `[BUILD_TARGET_FLOOR, this CLI's base line]` builds.
//! Packages follow each lxapp's `minRuntime`, and a host's SDK pins follow
//! that same window. See [`lingxia_control_protocol::dev_session::compat`].

use anyhow::{Result, anyhow};
use colored::Colorize;
use lingxia_control_protocol::dev_session::compat::{self, Component, resolved_packages};
use std::path::{Path, PathBuf};

/// This CLI, with the commit it was built from. Shown by doctor; not a gate.
pub fn cli() -> Component {
    Component::new("CLI", env!("LINGXIA_BUILD_VERSION"))
}

fn tool_line() -> (u64, u64) {
    compat::line(env!("LINGXIA_RUST_CRATE_VERSION"))
        .expect("the CLI's base version is major.minor.patch")
}

/// Directories whose `node_modules/@lingxia` belong to the project: the root,
/// and each local lxapp a host project bundles.
pub fn package_roots(project_root: &Path) -> Vec<PathBuf> {
    let mut roots = vec![project_root.to_path_buf()];
    for dir in compat::host_bundle_dirs(project_root) {
        if !roots.contains(&dir) {
            roots.push(dir);
        }
    }
    roots
}

/// What of the project sits outside this CLI's window, or disagrees with the rest of it: one
/// message each.
pub fn project_errors(project_root: &Path) -> Vec<String> {
    let mut errors = compat::project_errors(project_root, tool_line());
    errors.extend(
        package_roots(project_root)
            .iter()
            .filter_map(|root| liuli_error(root)),
    );
    errors
}

/// Liuli releases on its own line and states the `@lingxia/view` it is built for as a peer
/// range, which npm passes over under `--legacy-peer-deps` or in a stale tree. A linked package
/// is its checkout's business.
fn liuli_error(root: &Path) -> Option<String> {
    if !root.join("lxapp.json").is_file() && !root.join("lxplugin.json").is_file() {
        return None;
    }
    let package = root
        .ancestors()
        .map(|dir| dir.join("node_modules").join(compat::VIEW_PACKAGE))
        .find(|package| package.join("package.json").is_file())?;
    let shown = compat::installed_manifest(&package)?["version"]
        .as_str()?
        .to_string();
    let view = semver::Version::parse(&shown).ok()?;
    let line = (view.major, view.minor);
    // Off the line of `minRuntime` the View moves, and Liuli with it.
    if target_line(root) != line {
        return None;
    }
    let liuli = compat::installed_liuli(root);
    let refused: Vec<String> = liuli
        .iter()
        .filter_map(|(name, package)| {
            let range = package["peerDependencies"][compat::VIEW_PACKAGE].as_str()?;
            let version = package["version"].as_str()?;
            (!npm_range_admits(range, &view)?).then(|| format!("{name} {version} needs {range}"))
        })
        .collect();
    if refused.is_empty() {
        return None;
    }
    let range = compat::liuli_range(line)?;
    let specs: Vec<_> = liuli
        .iter()
        .map(|(name, _)| format!("{name}@{range}"))
        .collect();
    Some(format!(
        "{}: @lingxia/view {shown} is installed, but {}. Run there: {} {}",
        root.display(),
        refused.join(", "),
        compat::package_manager(root).add(),
        specs.join(" ")
    ))
}

/// The line an lxapp or plugin builds for: its `minRuntime`, else this CLI's.
pub(crate) fn target_line(root: &Path) -> compat::Line {
    let declared = if root.join("lxapp.json").is_file() {
        compat::read_min_runtime(root).ok()
    } else {
        compat::read_plugin_min_runtime(root).ok().flatten()
    };
    declared
        .and_then(|version| compat::patch_line(&version))
        .unwrap_or_else(tool_line)
}

/// What a build or a playground says when no `@lingxia/view` resolves from `root`.
pub fn view_not_installed(root: &Path) -> String {
    let liuli: Vec<_> = compat::installed_liuli(root)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    format!(
        "{}: @lingxia/view is not installed. Run there: {}",
        root.display(),
        compat::install_command(
            compat::package_manager(root),
            target_line(root),
            &[compat::VIEW_PACKAGE],
            &liuli
        )
    )
}

/// Whether an npm peer range admits `version`, a preview as the release it leads up to. `None`
/// for a range the semver crate cannot read (`||`).
pub fn npm_range_admits(range: &str, version: &semver::Version) -> Option<bool> {
    // npm puts spaces between comparators, the semver crate commas.
    let comparators: Vec<_> = range.split_whitespace().collect();
    let req = semver::VersionReq::parse(&comparators.join(", ")).ok()?;
    let release = semver::Version::new(version.major, version.minor, version.patch);
    Some(req.matches(&release))
}

/// Fail on any of [`project_errors`].
pub fn ensure_project(project_root: &Path) -> Result<()> {
    refuse(project_errors(project_root))
}

/// [`ensure_project`] before an install: what the installed packages cannot change.
pub fn ensure_target(project_root: &Path) -> Result<()> {
    refuse(compat::target_errors(project_root, tool_line()))
}

fn refuse(errors: Vec<String>) -> Result<()> {
    if errors.is_empty() {
        return Ok(());
    }
    Err(anyhow!("{}", errors.join("\n")))
}

fn project_target(root: PathBuf) -> Option<serde_json::Value> {
    let (kind, floor, inherited) = if root.join("lxapp.json").is_file() {
        ("lxapp", compat::read_min_runtime(&root).ok(), false)
    } else if root.join("lxplugin.json").is_file() {
        let declared = compat::read_plugin_min_runtime(&root);
        let inherited = matches!(declared, Ok(None));
        (
            "lxplugin",
            declared
                .ok()
                .map(|v| v.unwrap_or_else(crate::versions::min_runtime_floor)),
            inherited,
        )
    } else {
        return None;
    };
    let packages: Vec<_> = resolved_packages(&root).iter().map(describe).collect();
    Some(serde_json::json!({
        "root": root, "kind": kind, "minRuntime": floor,
        "fromCli": inherited, "packages": packages
    }))
}

/// `lingxia doctor --project`: runs the exact same compatibility + Runner checks
/// for both text and `--json` output so the two modes never disagree.
pub fn project_report_json(project_root: &Path) -> (bool, serde_json::Value) {
    let cli = cli();
    let (tool_major, tool_minor) = tool_line();
    let (floor_major, floor_minor) = compat::BUILD_TARGET_FLOOR;
    let mut errors = project_errors(project_root);
    let mut runner: Option<String> = None;
    if project_root.join("lxapp.json").is_file() && !crate::config::has_host_config(project_root) {
        let (label, verdict) = crate::runner_cache::installed_report();
        runner = Some(label);
        if let Err(reason) = verdict {
            errors.push(reason);
        }
    }
    let targets: Vec<_> = package_roots(project_root)
        .into_iter()
        .filter_map(project_target)
        .collect();
    let ok = errors.is_empty();
    let payload = serde_json::json!({
        "ok": ok,
        "cli": describe(&cli),
        "buildWindow": format!("{floor_major}.{floor_minor}..{tool_major}.{tool_minor}"),
        "targets":targets,
        "runner": runner,
        "errors": errors,
    });
    (ok, payload)
}

/// `lingxia doctor --project`: the window, the project's pins, and the verdict.
pub fn print_project_report(project_root: &Path) -> bool {
    let cli = cli();
    println!("{}", "[project]".bold().cyan());
    let (tool_major, tool_minor) = tool_line();
    let (floor_major, floor_minor) = compat::BUILD_TARGET_FLOOR;
    println!(
        "  CLI       {}  builds {floor_major}.{floor_minor}..{tool_major}.{tool_minor}",
        describe(&cli)
    );
    if crate::config::has_host_config(project_root) {
        let pins = compat::host_sdk_pins(project_root);
        match compat::agreed_host_line(&pins) {
            Ok(Some(((major, minor), _))) => println!("  host SDK  {major}.{minor}"),
            Ok(None) => println!("  host SDK  source checkout"),
            Err(_) => println!("  host SDK  pins differ"),
        }
    }
    for root in package_roots(project_root) {
        if root.join("lxapp.json").is_file()
            && let Ok(min_runtime) = compat::read_min_runtime(&root)
        {
            println!("  {}  minRuntime {min_runtime}", root.display());
        }
        if root.join("lxplugin.json").is_file()
            && let Ok(floor) = compat::read_plugin_min_runtime(&root)
        {
            let floor = floor.unwrap_or_else(|| {
                format!("{} (CLI default)", crate::versions::min_runtime_floor())
            });
            println!("  {}  minRuntime {floor}", root.display());
        }
        for package in resolved_packages(&root) {
            println!("  {} [{}]", describe(&package), root.display());
        }
    }
    let errors = project_errors(project_root);
    let mut ok = if errors.is_empty() {
        println!("  {} compatible", "✓".green());
        true
    } else {
        for error in &errors {
            println!("  {} {error}", "✗".red());
        }
        false
    };
    // A standalone lxapp runs in the desktop Runner. A release Runner of this
    // CLI version is the one `lingxia dev` launches.
    if project_root.join("lxapp.json").is_file() && !crate::config::has_host_config(project_root) {
        let (runner, verdict) = crate::runner_cache::installed_report();
        println!("  Runner    {runner}");
        if let Err(reason) = verdict {
            println!("  {} {reason}", "✗".red());
            ok = false;
        }
    }
    ok
}

fn describe(component: &Component) -> String {
    match &component.commit {
        Some(commit) => format!("{} {} ({commit})", component.name, component.version),
        None => format!("{} {}", component.name, component.version),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn install(dir: &Path, name: &str, version: &str) {
        let package = dir.join("node_modules/@lingxia").join(name);
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(
            package.join("package.json"),
            format!(r#"{{"name":"@lingxia/{name}","version":"{version}"}}"#),
        )
        .unwrap();
    }

    fn write_lxapp(dir: &Path, min_runtime: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join("lxapp.json"),
            format!(r#"{{"appId":"demo","minRuntime":"{min_runtime}","pages":[]}}"#),
        )
        .unwrap();
    }

    #[test]
    fn hoisted_packages_are_checked_and_nearest_copies_win() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("apps/demo");
        std::fs::create_dir_all(&app).unwrap();
        install(dir.path(), "webview", "0.1.0");
        assert!(
            resolved_packages(&app)
                .iter()
                .any(|p| p.name == "@lingxia/webview" && p.version == "0.1.0")
        );
        install(&app, "webview", "0.2.0");
        let packages = resolved_packages(&app);
        assert_eq!(
            packages
                .iter()
                .filter(|p| p.name == "@lingxia/webview")
                .count(),
            1
        );
        assert!(
            packages
                .iter()
                .any(|p| p.name == "@lingxia/webview" && p.version == "0.2.0")
        );
    }

    #[test]
    fn an_older_project_inside_the_window_builds() {
        let (floor_major, floor_minor) = compat::BUILD_TARGET_FLOOR;
        let dir = tempfile::tempdir().unwrap();
        let min_runtime = format!("{floor_major}.{floor_minor}.0");
        write_lxapp(dir.path(), &min_runtime);
        install(
            dir.path(),
            "webview",
            &format!("{floor_major}.{floor_minor}.4"),
        );
        assert!(
            ensure_project(dir.path()).is_ok(),
            "a project on the floor builds with a newer CLI"
        );
    }

    #[test]
    fn a_host_project_checks_its_sdk_and_each_lxapp() {
        let (tool_major, tool_minor) = tool_line();
        let (floor_major, floor_minor) = compat::BUILD_TARGET_FLOOR;
        let dir = tempfile::tempdir().unwrap();
        let min_runtime = format!("{floor_major}.{floor_minor}.0");
        std::fs::write(
            dir.path().join("lingxia.yaml"),
            "app:\n  projectName: demo-host\n  packageId: app.example.demohost\n  productName: Demo Host\n  productVersion: 1.0.0\n  platforms: [windows]\n  controlAppId: demo\nresources:\n  bundles:\n    - type: lxapp\n      appId: demo\n      path: lxapp\n",
        )
        .unwrap();
        std::fs::create_dir_all(dir.path().join("native")).unwrap();
        std::fs::write(
            dir.path().join("native/Cargo.toml"),
            format!("[dependencies]\nlingxia = \"~{tool_major}.{tool_minor}.0\"\n"),
        )
        .unwrap();
        write_lxapp(&dir.path().join("lxapp"), &min_runtime);
        install(
            &dir.path().join("lxapp"),
            "webview",
            &format!("{floor_major}.{floor_minor}.7"),
        );
        assert_eq!(package_roots(dir.path()).len(), 2);
        assert!(ensure_project(dir.path()).is_ok());

        // A current copy at the host root must not conceal the bundled lxapp.
        install(
            dir.path(),
            "webview",
            &format!("{tool_major}.{tool_minor}.7"),
        );
        install(&dir.path().join("lxapp"), "webview", "0.1.0");
        let err = ensure_project(dir.path()).unwrap_err().to_string();
        assert!(err.contains("@lingxia/webview 0.1.0"), "{err}");
        assert!(
            err.contains(&dir.path().join("lxapp").display().to_string()),
            "{err}"
        );

        if (floor_major, floor_minor) < (tool_major, tool_minor) {
            install(
                &dir.path().join("lxapp"),
                "webview",
                &format!("{tool_major}.{tool_minor}.1"),
            );
            // Inside the tool window, above the host pin.
            std::fs::write(
                dir.path().join("native/Cargo.toml"),
                format!("[dependencies]\nlingxia = \"~{floor_major}.{floor_minor}.0\"\n"),
            )
            .unwrap();
            write_lxapp(
                &dir.path().join("lxapp"),
                &format!("{tool_major}.{tool_minor}.0"),
            );
            let err = ensure_project(dir.path()).unwrap_err().to_string();
            assert!(err.contains("newer than the host SDK"), "{err}");
            assert!(!print_project_report(dir.path()));
        }
    }

    fn install_liuli(dir: &Path, name: &str, version: &str, view: &str) {
        let package = dir.join("node_modules/@liulidesign").join(name);
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(
            package.join("package.json"),
            format!(r#"{{"name":"@liulidesign/{name}","version":"{version}","peerDependencies":{{"@lingxia/view":"{view}"}}}}"#),
        )
        .unwrap();
    }

    #[test]
    fn liuli_outside_the_view_range_it_names_is_refused_with_the_install_that_fixes_it() {
        let (major, minor) = tool_line();
        let dir = tempfile::tempdir().unwrap();
        write_lxapp(dir.path(), &format!("{major}.{minor}.0"));
        install(dir.path(), "view", &format!("{major}.{minor}.1"));
        let this_line = format!(">={major}.{minor}.0 <{major}.{}.0", minor + 1);
        install_liuli(dir.path(), "core", "0.2.0", &this_line);
        ensure_project(dir.path()).unwrap();

        install_liuli(dir.path(), "charts", "0.0.9", ">=0.1.0 <0.2.0");
        let error = ensure_project(dir.path()).unwrap_err().to_string();
        let range = crate::versions::liuli_range();
        // charts peers on core: npm takes the two together.
        assert!(
            error.contains(&format!(
                "@lingxia/view {major}.{minor}.1 is installed, but @liulidesign/charts 0.0.9 needs >=0.1.0 <0.2.0. Run there: npm install @liulidesign/charts@{range} @liulidesign/core@{range}"
            )),
            "{error}"
        );
        assert!(!print_project_report(dir.path()));
        assert!(!project_report_json(dir.path()).0);
    }

    #[test]
    fn a_view_off_min_runtime_is_one_error_that_moves_liuli_too() {
        let (major, minor) = tool_line();
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app");
        write_lxapp(&app, &format!("{major}.{minor}.0"));
        // Hoisted to the workspace root.
        install(dir.path(), "view", "0.1.0");
        install_liuli(dir.path(), "core", "0.0.9", ">=0.2.0 <0.3.0");
        let errors = project_errors(&app);
        assert_eq!(errors.len(), 1, "{errors:?}");
        let liuli = crate::versions::liuli_range();
        assert!(
            errors[0].contains("@lingxia/view 0.1.0 is installed, but minRuntime is")
                && errors[0].ends_with(&format!("@liulidesign/core@{liuli}")),
            "{errors:?}"
        );
    }

    #[test]
    fn stale_packages_wait_for_the_install_and_a_target_out_of_the_window_does_not() {
        let (major, minor) = tool_line();
        let dir = tempfile::tempdir().unwrap();
        write_lxapp(dir.path(), &format!("{major}.{minor}.0"));
        install(dir.path(), "view", "0.1.0");
        ensure_target(dir.path()).unwrap();
        assert!(ensure_project(dir.path()).is_err());
        write_lxapp(dir.path(), &format!("{major}.{}.0", minor + 1));
        let error = ensure_target(dir.path()).unwrap_err().to_string();
        assert!(error.contains("newer than this CLI"), "{error}");
    }

    #[test]
    fn a_missing_view_names_the_install_for_min_runtime() {
        let dir = tempfile::tempdir().unwrap();
        write_lxapp(dir.path(), "0.41.0");
        install_liuli(dir.path(), "core", "0.2.0", ">=0.41.0 <0.42.0");
        assert_eq!(
            view_not_installed(dir.path()),
            format!(
                "{}: @lingxia/view is not installed. Run there: npm install {} @liulidesign/core@~0.2.0",
                dir.path().display(),
                compat::view_tarball_on((0, 41))
            )
        );
    }

    #[test]
    fn a_preview_of_the_line_liuli_names_is_that_line() {
        let (major, minor) = tool_line();
        let dir = tempfile::tempdir().unwrap();
        write_lxapp(dir.path(), &format!("{major}.{minor}.0"));
        let this_line = format!(">={major}.{minor}.0 <{major}.{}.0", minor + 1);
        install_liuli(dir.path(), "core", "0.2.0", &this_line);
        install(dir.path(), "view", &format!("{major}.{minor}.0-preview.2"));
        ensure_project(dir.path()).unwrap();
        let next = format!(">={major}.{}.0 <{major}.{}.0", minor + 1, minor + 2);
        install_liuli(dir.path(), "core", "0.3.0", &next);
        assert!(ensure_project(dir.path()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_liuli_or_view_is_not_held_to_a_range() {
        use std::os::unix::fs::symlink;
        let (major, minor) = tool_line();
        let current = format!("{major}.{minor}.0");
        for linked in ["@liulidesign/core", "@lingxia/view"] {
            let dir = tempfile::tempdir().unwrap();
            let app = dir.path().join("app");
            write_lxapp(&app, &current);
            install(&app, "view", &current);
            install_liuli(&app, "core", "0.0.9", ">=0.1.0 <0.2.0");
            assert!(ensure_project(&app).is_err());
            let checkout = dir.path().join("checkout");
            std::fs::rename(app.join("node_modules").join(linked), &checkout).unwrap();
            symlink(&checkout, app.join("node_modules").join(linked)).unwrap();
            ensure_project(&app).unwrap_or_else(|error| panic!("{linked}: {error}"));
        }
        // A store that links every installed package is still an install.
        let dir = tempfile::tempdir().unwrap();
        write_lxapp(dir.path(), &current);
        install(dir.path(), "view", &current);
        install_liuli(dir.path(), "core", "0.0.9", ">=0.1.0 <0.2.0");
        let package = dir.path().join("node_modules/@liulidesign/core");
        let store = dir.path().join("node_modules/.store");
        std::fs::rename(&package, &store).unwrap();
        symlink(&store, &package).unwrap();
        assert!(ensure_project(dir.path()).is_err());
    }
}
