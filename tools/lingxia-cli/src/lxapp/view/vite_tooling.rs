use super::{ProjectFramework, ViewProgress};
use crate::lxapp::project::Project;
use anyhow::{Context, Result, anyhow};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) fn prepare_view_build_root(
    project_root: &Path,
    framework: ProjectFramework,
) -> Result<PathBuf> {
    let build_root = project_root
        .join(".lingxia")
        .join("view-build")
        .join(framework.as_str());
    if build_root.exists() {
        fs::remove_dir_all(&build_root)?;
    }
    fs::create_dir_all(&build_root)?;
    Ok(build_root)
}

pub(super) fn run_vite_build(
    project_root: &Path,
    config_path: &Path,
    working_dir: &Path,
) -> Result<()> {
    let vite_bin = project_vite_bin(project_root);
    let status = Command::new("node")
        .arg(vite_bin)
        .arg("build")
        .arg("--config")
        .arg(config_path)
        .current_dir(working_dir)
        .status()
        .with_context(|| format!("Failed to start Vite build in {}", working_dir.display()))?;

    if status.success() {
        Ok(())
    } else {
        Err(anyhow!("Vite build failed"))
    }
}

/// The build tools a WebView page build runs from the lxapp's own `node_modules`, which
/// preflight installed.
pub(super) fn ensure_component_view_tooling(
    project: &Project,
    framework: ProjectFramework,
    progress: Option<&ViewProgress>,
) -> Result<()> {
    if let Some(progress) = progress {
        progress.ensuring_tooling();
    }

    let vite_bin = project_vite_bin(project.root.as_path());
    if !vite_bin.exists() {
        return Err(anyhow!(
            "Missing project Vite dependency: {}.\nAdd \"vite\" to devDependencies and run npm install.",
            vite_bin.display()
        ));
    }

    let framework_plugin = match framework {
        ProjectFramework::React => Some((
            "@vitejs/plugin-react",
            project
                .root
                .join("node_modules")
                .join("@vitejs")
                .join("plugin-react")
                .join("package.json"),
        )),
        ProjectFramework::Html => None,
    };

    if let Some((package_name, package_json)) = framework_plugin
        && !package_json.exists()
    {
        return Err(anyhow!(
            "Missing project framework plugin: {}.\nAdd \"{}\" to devDependencies and run npm install.",
            package_json.display(),
            package_name
        ));
    }

    Ok(())
}

fn project_vite_bin(project_root: &Path) -> PathBuf {
    project_root
        .join("node_modules")
        .join("vite")
        .join("bin")
        .join("vite.js")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lxapp::project::{Project, ProjectKind};
    use tempfile::tempdir;

    fn write_file(root: &Path, relative: &str, content: &str) {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }

    fn make_project(root: &Path, framework: ProjectFramework) -> Project {
        Project {
            root: root.to_path_buf(),
            kind: ProjectKind::LxApp,
            framework,
            output_dir: root.join("dist"),
            pages: vec!["pages/home/index".to_string()],
            page_names: Vec::new(),
            logic_entry: Some("logic.js".to_string()),
            plugin_id: None,
            package_name: Some("demo".to_string()),
            version: "1.0.0".to_string(),
        }
    }

    #[test]
    fn project_vite_bin_points_to_project_node_modules() {
        let temp = tempdir().unwrap();
        assert_eq!(
            project_vite_bin(temp.path()),
            temp.path()
                .join("node_modules")
                .join("vite")
                .join("bin")
                .join("vite.js")
        );
    }

    #[test]
    fn react_view_tooling_requires_project_vite_dependency() {
        let temp = tempdir().unwrap();
        write_file(temp.path(), "package.json", r#"{ "name": "demo" }"#);
        fs::create_dir_all(temp.path().join("node_modules")).unwrap();

        let error = ensure_component_view_tooling(
            &make_project(temp.path(), ProjectFramework::React),
            ProjectFramework::React,
            None,
        )
        .unwrap_err()
        .to_string();

        assert!(error.contains("Missing project Vite dependency"));
    }

    #[test]
    fn react_view_tooling_accepts_project_scoped_vite_setup() {
        let temp = tempdir().unwrap();
        write_file(temp.path(), "package.json", r#"{ "name": "demo" }"#);
        write_file(
            temp.path(),
            "node_modules/vite/bin/vite.js",
            "console.log('vite');",
        );
        write_file(
            temp.path(),
            "node_modules/@vitejs/plugin-react/package.json",
            r#"{ "name": "@vitejs/plugin-react" }"#,
        );

        ensure_component_view_tooling(
            &make_project(temp.path(), ProjectFramework::React),
            ProjectFramework::React,
            None,
        )
        .unwrap();
    }
}
