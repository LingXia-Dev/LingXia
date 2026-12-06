//! An lxapp's pages, read from its `pages/` directory.
//!
//! Every directory under `pages/` with an `index.tsx`, `index.jsx` or `index.html` is a page,
//! named by the directory; a directory without one only groups pages. The entry page comes first:
//! the manifest's `entry`, else its first tab, else `home`, else the only page.

use serde_json::{Value, json};
use std::fs;
use std::path::Path;

const VIEW_FILES: [&str; 3] = ["index.tsx", "index.jsx", "index.html"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub name: String,
    /// `pages/<directories>/index`, relative to the lxapp.
    pub path: String,
}

/// The manifest at `root/<manifest_name>` with its pages filled in as the runtime reads them:
/// `pages: [{ name, path }]`, entry first, and no `entry`.
pub fn read_manifest(root: &Path, manifest_name: &str) -> Result<Value, String> {
    let path = root.join(manifest_name);
    let text =
        fs::read_to_string(&path).map_err(|err| format!("read {}: {err}", path.display()))?;
    let mut manifest: Value =
        serde_json::from_str(&text).map_err(|err| format!("parse {}: {err}", path.display()))?;
    let pages = discover(root, &manifest, manifest_name)?;
    let Some(object) = manifest.as_object_mut() else {
        return Err(format!("{manifest_name} must be a JSON object"));
    };
    object.remove("entry");
    object.insert(
        "pages".to_string(),
        Value::Array(
            pages
                .into_iter()
                .map(|page| json!({ "name": page.name, "path": page.path }))
                .collect(),
        ),
    );
    Ok(manifest)
}

pub fn discover(root: &Path, manifest: &Value, manifest_name: &str) -> Result<Vec<Page>, String> {
    if manifest.get("pages").is_some() {
        return Err(format!(
            "{manifest_name} pages: remove it; every directory under pages/ with an index.tsx or index.html is a page, named by the directory"
        ));
    }
    let mut pages = Vec::new();
    collect(root, Path::new("pages"), &mut pages)?;
    pages.sort_by(|a, b| a.path.cmp(&b.path));
    for (index, page) in pages.iter().enumerate() {
        if let Some(other) = pages[..index].iter().find(|other| other.name == page.name) {
            return Err(format!(
                "{} and {} are both named {:?}: a page is named by its directory, so rename one",
                dir_of(&other.path),
                dir_of(&page.path),
                page.name
            ));
        }
    }
    if pages.is_empty() && manifest_name == "lxapp.json" {
        return Err(format!(
            "{manifest_name}: no pages; add pages/<name>/index.tsx (or index.html)"
        ));
    }
    if pages.is_empty() {
        return Ok(pages);
    }
    let entry = entry_name(manifest, &pages, manifest_name)?;
    if let Some(index) = entry.and_then(|entry| pages.iter().position(|page| page.name == entry)) {
        let page = pages.remove(index);
        pages.insert(0, page);
    }
    Ok(pages)
}

fn entry_name<'a>(
    manifest: &'a Value,
    pages: &'a [Page],
    manifest_name: &str,
) -> Result<Option<&'a str>, String> {
    let named = |name: &str| pages.iter().any(|page| page.name == name);
    if let Some(entry) = manifest.get("entry") {
        let entry = entry
            .as_str()
            .ok_or_else(|| format!("{manifest_name} entry: expected a page name"))?;
        if !named(entry) {
            return Err(format!(
                "{manifest_name} entry: {entry:?} is not a page (no pages/**/{entry}/index.tsx)"
            ));
        }
        return Ok(Some(entry));
    }
    let first_tab = manifest
        .pointer("/tabBar/items/0/page")
        .and_then(Value::as_str);
    if let Some(tab) = first_tab.filter(|tab| named(tab)) {
        return Ok(Some(tab));
    }
    if named("home") {
        return Ok(Some("home"));
    }
    if pages.len() == 1 || manifest_name != "lxapp.json" {
        return Ok(None);
    }
    Err(format!(
        "{manifest_name}: name the first page with \"entry\" (or give it a tabBar, or a page named home)"
    ))
}

fn collect(root: &Path, dir: &Path, pages: &mut Vec<Page>) -> Result<(), String> {
    let Ok(entries) = fs::read_dir(root.join(dir)) else {
        return Ok(());
    };
    let mut entries: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    entries.sort();
    for path in entries.into_iter().filter(|path| path.is_dir()) {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if name.starts_with('.') || name == "node_modules" {
            continue;
        }
        let relative = dir.join(name);
        if VIEW_FILES.iter().any(|file| path.join(file).is_file()) {
            if !valid_name(name) {
                return Err(format!(
                    "{}: a page is named by its directory, which must use letters, numbers, '_' or '-'",
                    slash(&relative)
                ));
            }
            // A page's own subdirectories hold its files, never other pages.
            pages.push(Page {
                name: name.to_string(),
                path: format!("{}/index", slash(&relative)),
            });
        } else if path.join("index.ts").is_file() {
            return Err(format!(
                "{}: index.ts is a page's Logic, but the page has no index.tsx or index.html",
                slash(&relative)
            ));
        } else {
            collect(root, &relative, pages)?;
        }
    }
    Ok(())
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn dir_of(path: &str) -> &str {
    path.strip_suffix("/index").unwrap_or(path)
}

fn slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(files: &[&str], manifest: Value) -> (tempfile::TempDir, Result<Vec<Page>, String>) {
        let temp = tempfile::tempdir().unwrap();
        for file in files {
            let path = temp.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        let pages = discover(temp.path(), &manifest, "lxapp.json");
        (temp, pages)
    }

    fn names(pages: &[Page]) -> Vec<&str> {
        pages.iter().map(|page| page.name.as_str()).collect()
    }

    #[test]
    fn each_directory_with_a_view_is_a_page_named_by_it_and_home_leads() {
        let (_temp, pages) = app(
            &[
                "pages/about/index.tsx",
                "pages/home/index.tsx",
                "pages/home/index.ts",
                "pages/home/parts/index.tsx",
                "pages/spec/flex/index.tsx",
                "pages/legacy/index.html",
                "pages/notes/README.md",
            ],
            json!({}),
        );
        let pages = pages.unwrap();
        assert_eq!(names(&pages), ["home", "about", "legacy", "flex"]);
        assert_eq!(pages[3].path, "pages/spec/flex/index");
    }

    #[test]
    fn the_entry_is_named_by_entry_then_the_first_tab() {
        let files = [
            "pages/a/index.tsx",
            "pages/b/index.tsx",
            "pages/home/index.tsx",
        ];
        let (_temp, pages) = app(&files, json!({ "entry": "b" }));
        assert_eq!(names(&pages.unwrap())[0], "b");
        let (_temp, pages) = app(&files, json!({ "tabBar": { "items": [{ "page": "a" }] } }));
        assert_eq!(names(&pages.unwrap())[0], "a");
        let (_temp, pages) = app(&files[..2], json!({}));
        assert!(pages.unwrap_err().contains("\"entry\""));
        let (_temp, pages) = app(&files, json!({ "entry": "gone" }));
        assert!(pages.unwrap_err().contains("\"gone\" is not a page"));
    }

    #[test]
    fn a_declared_list_two_pages_of_one_name_and_a_logic_only_page_are_refused() {
        let (_temp, pages) = app(&["pages/home/index.tsx"], json!({ "pages": [] }));
        assert!(
            pages
                .unwrap_err()
                .starts_with("lxapp.json pages: remove it")
        );
        let (_temp, pages) = app(
            &["pages/home/index.tsx", "pages/spec/home/index.tsx"],
            json!({}),
        );
        assert_eq!(
            pages.unwrap_err(),
            "pages/home and pages/spec/home are both named \"home\": a page is named by its directory, so rename one"
        );
        let (_temp, pages) = app(&["pages/home/index.tsx", "pages/cart/index.ts"], json!({}));
        assert!(
            pages
                .unwrap_err()
                .starts_with("pages/cart: index.ts is a page's Logic")
        );
        let (_temp, pages) = app(&["pages/my page/index.tsx"], json!({}));
        assert!(
            pages
                .unwrap_err()
                .starts_with("pages/my page: a page is named")
        );
    }

    #[test]
    fn the_manifest_reads_with_its_pages_filled_in() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join("pages/home")).unwrap();
        fs::write(temp.path().join("pages/home/index.tsx"), "").unwrap();
        fs::write(
            temp.path().join("lxapp.json"),
            r#"{ "appId": "a", "entry": "home" }"#,
        )
        .unwrap();
        let manifest = read_manifest(temp.path(), "lxapp.json").unwrap();
        assert_eq!(
            manifest,
            json!({ "appId": "a", "pages": [{ "name": "home", "path": "pages/home/index" }] })
        );
    }
}
