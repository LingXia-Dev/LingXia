use crate::config::{HOST_CONFIG_FILE, LingXiaConfig};
use crate::host_assets;
use crate::lxapp::{LXAPP_OUTPUT, PLUGIN_OUTPUT, Project};
use crate::platform::detector::PlatformType;
use crate::platform::{self, resolve_cargo_target_dir};
use crate::project_context::ProjectContext;
use anyhow::{Context, Result, anyhow};
use colored::Colorize;
use serde::Serialize;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Default)]
pub struct CleanOptions {
    pub deps: bool,
    pub global_cache: bool,
    pub json: bool,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct CleanReport {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_kind: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_root: Option<PathBuf>,
    pub cache_cleaned: bool,
    pub removed: Vec<PathBuf>,
    pub skipped: Vec<PathBuf>,
}

pub fn execute(options: CleanOptions) -> Result<()> {
    let current_dir = env::current_dir()?;
    let mut report = CleanReport::default();

    match ProjectContext::discover(&current_dir)? {
        Some(ctx) => {
            match ctx {
                ProjectContext::Host { root, .. } => {
                    report.project_kind = Some("host");
                    report.project_root = Some(root.clone());
                    clean_host_project(&root, options.deps, options.json, &mut report)?;
                }
                ProjectContext::LxApp { root } => {
                    report.project_kind = Some("lxapp");
                    report.project_root = Some(root.clone());
                    clean_lxapp_project(&root, options.deps, options.json, &mut report)?;
                }
                ProjectContext::StandaloneAppleSwiftPackage { root, .. } => {
                    report.project_kind = Some("swift-package");
                    report.project_root = Some(root.clone());
                    clean_standalone_swift_package(&root, options.json, &mut report)?;
                }
            }
            if options.global_cache {
                let state_dir = crate::state_root::lingxia_state_dir()?;
                clean_global_cache_with_report(&state_dir, options.json, &mut report)?;
            }
        }
        None if options.global_cache => {
            let state_dir = crate::state_root::lingxia_state_dir()?;
            clean_global_cache_with_report(&state_dir, options.json, &mut report)?;
        }
        None => {
            return Err(anyhow!(
                "No cleanable LingXia project found in {}.\n\
                 Run from a host project with {}, an lxapp/lxplugin project, a host platform subdirectory, or a standalone Apple Swift Package (or pass `--cache` to clean ~/.lingxia/cache).",
                current_dir.display(),
                HOST_CONFIG_FILE
            ));
        }
    }

    if options.json {
        println!("{}", serde_json::to_string(&report)?);
    }

    Ok(())
}

#[cfg(test)]
pub(crate) fn clean_global_cache_under(state_dir: &Path) -> Result<()> {
    let mut report = CleanReport::default();
    clean_global_cache_with_report(state_dir, false, &mut report)
}

fn clean_global_cache_with_report(
    state_dir: &Path,
    quiet: bool,
    report: &mut CleanReport,
) -> Result<()> {
    let cache_dir = state_dir.join("cache");
    if !quiet {
        println!("{}", "Cleaning shared LingXia CLI cache...".cyan());
        println!("  {} {}", "Cache".dimmed(), cache_dir.display());
    }
    let before = report.removed.len();
    remove_path(&cache_dir, quiet, &mut report.removed)?;
    report.cache_cleaned = true;
    if !quiet {
        print_done(report.removed.len() - before);
    }
    Ok(())
}

fn clean_host_project(
    project_root: &Path,
    remove_deps: bool,
    quiet: bool,
    report: &mut CleanReport,
) -> Result<()> {
    if !quiet {
        println!("{}", "Cleaning LingXia host project...".cyan());
        println!("  {} {}", "Project".dimmed(), project_root.display());
    }

    let config = LingXiaConfig::load(project_root).with_context(|| {
        format!(
            "Failed to read {}",
            project_root.join(HOST_CONFIG_FILE).display()
        )
    })?;
    let before = report.removed.len();

    for path in host_assets::clean_configured_host_assets(project_root)? {
        if !quiet {
            print_removed(&path);
        }
        report.removed.push(path);
    }

    remove_path(&project_root.join("dist"), quiet, &mut report.removed)?;
    clean_lingxia_state(project_root, quiet, &mut report.removed)?;
    clean_cargo_target(project_root, quiet, report)?;

    clean_resource_bundles(project_root, &config, remove_deps, quiet, report)?;
    clean_host_platform_dirs(project_root, &config, quiet, &mut report.removed)?;

    if !quiet {
        print_done(report.removed.len() - before);
    }
    Ok(())
}

fn clean_lxapp_project(
    project_root: &Path,
    remove_deps: bool,
    quiet: bool,
    report: &mut CleanReport,
) -> Result<()> {
    if !quiet {
        println!("{}", "Cleaning LingXia lxapp project...".cyan());
        println!("  {} {}", "Project".dimmed(), project_root.display());
    }

    let before = report.removed.len();
    if let Ok(project) = Project::discover(project_root) {
        remove_path(&project.output_dir, quiet, &mut report.removed)?;
    } else {
        if project_root.join("lxapp.json").exists() {
            remove_path(&project_root.join(LXAPP_OUTPUT), quiet, &mut report.removed)?;
        }
        if project_root.join("lxplugin.json").exists() {
            remove_path(
                &project_root.join(PLUGIN_OUTPUT),
                quiet,
                &mut report.removed,
            )?;
        }
    }

    let node_modules = project_root.join("node_modules");
    if remove_deps {
        remove_path(&node_modules, quiet, &mut report.removed)?;
    } else if node_modules.exists() {
        if !quiet {
            println!(
                "  {} {} (pass `--deps` to remove)",
                "skipped".dimmed(),
                node_modules.display()
            );
        }
        report.skipped.push(node_modules);
    }

    clean_lingxia_state(project_root, quiet, &mut report.removed)?;

    if !quiet {
        print_done(report.removed.len() - before);
    }
    Ok(())
}

fn clean_standalone_swift_package(
    project_root: &Path,
    quiet: bool,
    report: &mut CleanReport,
) -> Result<()> {
    if !quiet {
        println!("{}", "Cleaning standalone Apple Swift Package...".cyan());
        println!("  {} {}", "Project".dimmed(), project_root.display());
    }

    let before = report.removed.len();
    remove_path(&project_root.join(".build"), quiet, &mut report.removed)?;
    clean_lingxia_state(project_root, quiet, &mut report.removed)?;

    if !quiet {
        print_done(report.removed.len() - before);
    }
    Ok(())
}

fn clean_resource_bundles(
    project_root: &Path,
    config: &LingXiaConfig,
    remove_deps: bool,
    quiet: bool,
    report: &mut CleanReport,
) -> Result<()> {
    let Some(resources) = config.resources.as_ref() else {
        return Ok(());
    };
    for bundle in &resources.bundles {
        if let Some(path) = bundle
            .path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let bundle_dir = project_root.join(path);
            let output = if bundle.is_lxapp() {
                LXAPP_OUTPUT
            } else {
                PLUGIN_OUTPUT
            };
            remove_path(&bundle_dir.join(output), quiet, &mut report.removed)?;
            // Its caches: native routes, View compiles, i18n bundles.
            clean_lingxia_state(&bundle_dir, quiet, &mut report.removed)?;
            let node_modules = bundle_dir.join("node_modules");
            if remove_deps {
                remove_path(&node_modules, quiet, &mut report.removed)?;
            } else if node_modules.exists() {
                report.skipped.push(node_modules);
            }
        }
    }
    Ok(())
}

fn clean_host_platform_dirs(
    project_root: &Path,
    config: &LingXiaConfig,
    quiet: bool,
    removed: &mut Vec<PathBuf>,
) -> Result<()> {
    for platform in configured_platforms(config) {
        match platform {
            PlatformType::Android => clean_android(project_root, quiet, removed)?,
            PlatformType::Ios => clean_ios(project_root, config, quiet, removed)?,
            PlatformType::MacOs => clean_macos(project_root, config, quiet, removed)?,
            PlatformType::Harmony => clean_harmony(project_root, config, quiet, removed)?,
            PlatformType::Windows => clean_windows(project_root, quiet, removed)?,
        }
    }
    Ok(())
}

fn clean_cargo_target(project_root: &Path, quiet: bool, report: &mut CleanReport) -> Result<()> {
    let target_dir = resolve_cargo_target_dir(project_root);
    if !target_dir.exists() {
        return Ok(());
    }
    if path_is_under_or_equal(project_root, &target_dir) {
        remove_path(&target_dir, quiet, &mut report.removed)?;
    } else {
        if !quiet {
            println!(
                "  {} shared Cargo target outside project root: {}",
                "skipped".dimmed(),
                target_dir.display()
            );
        }
        report.skipped.push(target_dir);
    }
    Ok(())
}

fn configured_platforms(config: &LingXiaConfig) -> Vec<PlatformType> {
    config
        .app
        .as_ref()
        .map(|app| {
            app.platforms
                .iter()
                .filter_map(|platform| platform.parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

fn clean_android(project_root: &Path, quiet: bool, removed: &mut Vec<PathBuf>) -> Result<()> {
    let android_dir = platform::detector::resolve_android_dir(project_root);
    remove_path(&android_dir.join("build"), quiet, removed)?;
    remove_path(&android_dir.join("app/build"), quiet, removed)?;
    remove_path(&android_dir.join("app/src/main/jniLibs"), quiet, removed)?;
    remove_path(
        &platform::resolve_lingxia_target_dir(project_root).join("android"),
        quiet,
        removed,
    )?;
    Ok(())
}

fn clean_ios(
    project_root: &Path,
    config: &LingXiaConfig,
    quiet: bool,
    removed: &mut Vec<PathBuf>,
) -> Result<()> {
    if let Ok(ios_dir) = platform::ios::resolve_ios_dir(project_root, config.ios.as_ref()) {
        remove_path(&ios_dir.join(".build"), quiet, removed)?;
        remove_path(&ios_dir.join(".lingxia"), quiet, removed)?;
    }
    remove_path(
        &platform::resolve_lingxia_target_dir(project_root).join("ios"),
        quiet,
        removed,
    )?;
    Ok(())
}

fn clean_macos(
    project_root: &Path,
    config: &LingXiaConfig,
    quiet: bool,
    removed: &mut Vec<PathBuf>,
) -> Result<()> {
    if let Ok(macos_dir) = platform::macos::resolve_macos_dir(project_root, config.macos.as_ref()) {
        remove_path(&macos_dir.join(".build"), quiet, removed)?;
        remove_path(&macos_dir.join(".lingxia"), quiet, removed)?;
    }
    remove_path(
        &platform::resolve_lingxia_target_dir(project_root).join("macos"),
        quiet,
        removed,
    )?;
    Ok(())
}

fn clean_harmony(
    project_root: &Path,
    config: &LingXiaConfig,
    quiet: bool,
    removed: &mut Vec<PathBuf>,
) -> Result<()> {
    if let Ok(harmony_dir) =
        platform::harmony::resolve_harmony_dir(project_root, config.harmony.as_ref())
    {
        remove_path(&harmony_dir.join("build"), quiet, removed)?;
        remove_path(&harmony_dir.join("entry/build"), quiet, removed)?;
        let native_lib = harmony_dir.join("entry/libs/arm64-v8a/liblingxia.so");
        remove_path(&native_lib, quiet, removed)?;
        remove_empty_parent_dirs_until(&harmony_dir, native_lib.parent());
        remove_path(&harmony_dir.join(".lingxia"), quiet, removed)?;
    }
    remove_path(
        &platform::resolve_lingxia_target_dir(project_root).join("harmony"),
        quiet,
        removed,
    )?;
    Ok(())
}

fn clean_windows(project_root: &Path, quiet: bool, removed: &mut Vec<PathBuf>) -> Result<()> {
    if platform::windows::resolve_windows_dir(project_root).is_ok() {
        remove_path(
            &platform::windows::resolve_windows_build_dir(project_root)?,
            quiet,
            removed,
        )?;
    }
    Ok(())
}

fn remove_path(path: &Path, quiet: bool, removed: &mut Vec<PathBuf>) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    if path.is_dir() {
        fs::remove_dir_all(path).with_context(|| format!("Failed to remove {}", path.display()))?;
    } else {
        fs::remove_file(path).with_context(|| format!("Failed to remove {}", path.display()))?;
    }
    if !quiet {
        print_removed(path);
    }
    removed.push(path.to_path_buf());
    Ok(())
}

fn remove_empty_parent_dirs_until(root: &Path, start: Option<&Path>) {
    let Ok(root) = root.canonicalize() else {
        return;
    };
    let mut current = start.map(Path::to_path_buf);
    while let Some(dir) = current {
        let Ok(canonical) = dir.canonicalize() else {
            break;
        };
        if canonical == root || !canonical.starts_with(&root) {
            break;
        }
        let is_empty = fs::read_dir(&canonical)
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false);
        if !is_empty || fs::remove_dir(&canonical).is_err() {
            break;
        }
        current = canonical.parent().map(Path::to_path_buf);
    }
}

fn path_is_under_or_equal(root: &Path, path: &Path) -> bool {
    let Ok(root) = root.canonicalize() else {
        return false;
    };
    let Ok(path) = path.canonicalize() else {
        return false;
    };
    path == root || path.starts_with(root)
}

fn print_removed(path: &Path) {
    println!("  {} {}", "removed".green(), path.display());
}

fn print_done(removed_count: usize) {
    if removed_count == 0 {
        println!("  {}", "Already clean".dimmed());
    } else {
        println!("  {} removed {} paths", "✓".green(), removed_count);
    }
}

fn clean_lingxia_state(project_root: &Path, quiet: bool, removed: &mut Vec<PathBuf>) -> Result<()> {
    let directory = project_root.join(".lingxia");
    if !directory.is_dir() {
        return remove_path(&directory, quiet, removed);
    }
    for entry in fs::read_dir(&directory)? {
        let entry = entry?;
        // The template lock and a local LingXia source are settings, not state.
        let name = entry.file_name();
        if name != crate::commands::template_provider::PROJECT_LOCK_FILE
            && name != crate::pin::overrides::LOCAL_FILE
        {
            remove_path(&entry.path(), quiet, removed)?;
        }
    }
    if fs::read_dir(&directory)?.next().is_none() {
        remove_path(&directory, quiet, removed)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn write(path: &Path, content: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }

    #[test]
    fn a_host_clean_clears_each_bundles_caches_and_lists_its_kept_deps() {
        let temp = TempDir::new().unwrap();
        write(
            &temp.path().join("lingxia.yaml"),
            concat!(
                "app:\n  projectName: host\n  productName: Host\n  productVersion: 1.0.0\n",
                "  packageId: com.example.host\n  platforms: [android]\n  controlAppId: home\nandroid: {}\n",
                "resources:\n  bundles:\n    - type: lxapp\n      appId: home\n      path: apps/home\n",
                "    - type: lxplugin\n      lxPluginId: com.example.account\n      path: apps/account\n",
            ),
        );
        let bundle = temp.path().join("apps/home");
        let plugin = temp.path().join("apps/account");
        write(&plugin.join("dist-plugin/lxplugin.json"), "{}");
        write(&bundle.join("dist/index.js"), "");
        write(&bundle.join(".lingxia/native-client-cache.json"), "{}");
        write(&bundle.join("node_modules/pkg/index.js"), "");
        let config = LingXiaConfig::load(temp.path()).unwrap();

        let mut report = CleanReport::default();
        clean_resource_bundles(temp.path(), &config, false, true, &mut report).unwrap();

        assert!(!bundle.join("dist").exists());
        assert!(!plugin.join("dist-plugin").exists());
        assert!(!bundle.join(".lingxia").exists());
        assert!(bundle.join("node_modules/pkg/index.js").is_file());
        assert_eq!(report.skipped, vec![bundle.join("node_modules")]);
    }

    #[test]
    fn clean_global_cache_preserves_credentials_and_cli_config() {
        let temp = TempDir::new().unwrap();
        write(&temp.path().join("cache/view-engine/a.rong"), "bytecode");
        write(&temp.path().join("cache/webkit/x64/JavaScript.h"), "hdr");
        write(
            &temp.path().join("credentials/apple/team/asc.json"),
            "secret",
        );
        write(&temp.path().join("cli/config.toml"), "[publish]\n");

        clean_global_cache_under(temp.path()).unwrap();

        assert!(!temp.path().join("cache").exists());
        assert!(
            temp.path()
                .join("credentials/apple/team/asc.json")
                .is_file()
        );
        assert!(temp.path().join("cli/config.toml").is_file());
    }

    #[test]
    fn clean_lxapp_preserves_node_modules_by_default_and_removes_with_deps() {
        let temp = TempDir::new().unwrap();
        write(
            &temp.path().join("lxapp.json"),
            r#"{"version":"1.0.0","logic":false,"pages":[{"name":"home","path":"pages/home/index"}]}"#,
        );
        write(&temp.path().join("pages/home/index.html"), "");
        write(&temp.path().join("dist/file.js"), "");
        write(&temp.path().join("node_modules/pkg/index.js"), "");
        write(&temp.path().join(".lingxia/view-build/html/file"), "");

        let mut default_report = CleanReport {
            project_kind: Some("lxapp"),
            project_root: Some(temp.path().to_path_buf()),
            ..Default::default()
        };
        clean_lxapp_project(temp.path(), false, true, &mut default_report).unwrap();

        assert!(!temp.path().join("dist").exists());
        assert!(!temp.path().join(".lingxia").exists());
        assert!(temp.path().join("node_modules/pkg/index.js").is_file());
        assert_eq!(
            default_report.skipped,
            vec![temp.path().join("node_modules")]
        );

        // Now pass `remove_deps = true` (--deps) and verify node_modules is removed too.
        let mut deps_report = CleanReport::default();
        clean_lxapp_project(temp.path(), true, true, &mut deps_report).unwrap();
        assert!(!temp.path().join("node_modules").exists());
        assert_eq!(deps_report.removed, vec![temp.path().join("node_modules")]);
    }

    #[test]
    fn clean_preserves_template_configuration_but_removes_cache() {
        let temp = TempDir::new().unwrap();
        let lock = temp
            .path()
            .join(".lingxia")
            .join(crate::commands::template_provider::PROJECT_LOCK_FILE);
        write(&lock, "persistent");
        let local = temp.path().join(".lingxia/source.local");
        write(&local, "/src/LingXia");
        write(&temp.path().join(".lingxia/cache/deep/file"), "cache");
        write(&temp.path().join(".lingxia/lingxia-src/target/x"), "build");
        let mut removed = Vec::new();
        clean_lingxia_state(temp.path(), false, &mut removed).unwrap();
        assert_eq!(fs::read_to_string(&lock).unwrap(), "persistent");
        assert_eq!(fs::read_to_string(&local).unwrap(), "/src/LingXia");
        assert!(!temp.path().join(".lingxia/cache").exists());
        assert!(!temp.path().join(".lingxia/lingxia-src").exists());
    }

    #[test]
    fn host_clean_skips_workspace_target_outside_project_root() {
        let temp = TempDir::new().unwrap();
        write(
            &temp.path().join("Cargo.toml"),
            "[workspace]\nmembers = []\n",
        );
        write(&temp.path().join("target/debug/.keep"), "");
        let project = temp.path().join("examples");
        write(
            &project.join("lingxia.yaml"),
            "app:\n  projectName: host\n  productName: Host\n  productVersion: 1.0.0\n  platforms: []\n",
        );

        let mut report = CleanReport::default();
        clean_cargo_target(&project, true, &mut report).unwrap();

        assert!(temp.path().join("target/debug/.keep").exists());
        assert!(report.removed.is_empty());
        assert_eq!(report.skipped.len(), 1);
    }
}
