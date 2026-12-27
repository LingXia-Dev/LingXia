//! WebView pages may not name a role only the host's theme sets. A View page's compiler refuses one
//! as a color; in a browser its variable is unset and its class unknown, and both say nothing.

use super::line_col_for_offset;
use anyhow::{Result, bail};
use std::fs;
use std::path::{Path, PathBuf};

/// The import that gives the theme's roles their Tailwind classes.
const PRESET: &str = "@lingxia/webview/tailwind.css";

/// Fails naming each place in the sources of the lxapp at `root`.
pub(super) fn check(root: &Path, output: &Path) -> Result<()> {
    let mut files = Vec::new();
    collect(root, output, &mut files);
    let sources: Vec<(PathBuf, String)> = files
        .into_iter()
        .filter_map(|path| fs::read_to_string(&path).ok().map(|text| (path, text)))
        .collect();
    let classes = sources.iter().any(|(_, text)| text.contains(PRESET))
        && !sources.iter().any(|(path, text)| owns_a_class(path, text));
    let problems: Vec<String> = sources
        .iter()
        .filter_map(|(path, text)| {
            let found = lingxia_theme::host_role_use(text, classes)?;
            let (line, column) = line_col_for_offset(text, found.offset);
            let path = path.strip_prefix(root).unwrap_or(path);
            Some(format!("{}:{line}:{column}: {found}", path.display()))
        })
        .collect();
    if !problems.is_empty() {
        bail!("{}", problems.join("\n"));
    }
    Ok(())
}

/// Whether a stylesheet or Tailwind config writes the role's word itself: its `bg-shell` is then its own.
fn owns_a_class(path: &Path, text: &str) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    let defines = name.is_some_and(|name| {
        name.ends_with("css") || name.ends_with(".less") || name.contains(".config.")
    });
    defines
        && lingxia_theme::Role::ALL
            .into_iter()
            .filter(|role| role.host_only())
            .any(|role| {
                let variable = format!("--lx-{}", role.name());
                text.replace(&variable, "").contains(role.name())
            })
}

fn collect(dir: &Path, output: &Path, files: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().and_then(|name| name.to_str());
        if name.is_none_or(|name| {
            name.starts_with('.') || name == "node_modules" || crate::lxapp::is_output_dir(name)
        }) || path == output
        {
            continue;
        }
        if path.is_dir() {
            collect(&path, output, files);
        } else if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                ["css", "scss", "less", "html", "tsx", "ts", "jsx", "js"].contains(&extension)
            })
        {
            files.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(files: &[(&str, &str)]) -> Result<()> {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = dir.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        check(dir.path(), &dir.path().join("out"))
    }

    #[test]
    fn a_webview_page_naming_the_hosts_ground_fails_at_the_place() {
        let error = checked(&[(
            "pages/home/index.css",
            "main {\n  background: var(--lx-shell);\n}\n",
        )])
        .unwrap_err()
        .to_string();
        assert!(
            error.starts_with(&format!(
                "{}:2:19: --lx-shell paints nothing",
                Path::new("pages").join("home").join("index.css").display()
            )),
            "{error}"
        );
        assert!(error.contains("--lx-canvas"), "{error}");
        // What is installed or built is not the author's to change.
        for path in ["node_modules/kit/a.css", "dist/a.css", "out/a.css"] {
            checked(&[(path, "a { color: var(--lx-shell) }")]).unwrap();
        }
    }

    #[test]
    fn a_class_fails_only_where_the_roles_have_classes_and_the_name_is_not_the_lxapps_own() {
        let page = (
            "pages/home/index.tsx",
            "export default () => <main className=\"bg-shell\" />;",
        );
        let preset = "@import \"@lingxia/webview/tailwind.css\";";
        let error = checked(&[page, ("app.css", preset)])
            .unwrap_err()
            .to_string();
        assert!(error.contains("bg-shell paints nothing"), "{error}");
        checked(&[page]).unwrap();
        let own = format!("{preset} @theme {{ --color-shell: #123456; }}");
        checked(&[page, ("app.css", &own)]).unwrap();
    }
}
