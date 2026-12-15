//! Dev sessions: an edit that touches only WebView page View code rebuilds those pages and
//! reloads just their WebViews; Logic, its `data` and the other pages keep running. Anything
//! else (Logic, config, a file a GPU page or no page imports) takes the other paths.

use super::gpu_swap::{canonical, feeds_gpu};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The WebView pages (`pages/x/index.tsx`) to rebuild for `changed`, or `None` when the edit
/// needs more than that. `build` is the session's build of the lxapp at `dir`; its last full
/// build recorded what each page and the Logic bundle compiled.
pub(super) fn plan(dir: &Path, build: &Path, changed: &BTreeSet<PathBuf>) -> Option<Vec<String>> {
    let read = |kind: &str| std::fs::read_to_string(crate::lxapp::session_record(build, kind)).ok();
    let pages: BTreeMap<String, Vec<String>> = serde_json::from_str(&read("webview")?).ok()?;
    let logic: Vec<String> = serde_json::from_str(&read("logic")?).ok()?;
    let logic: BTreeSet<PathBuf> = logic
        .iter()
        .map(|file| canonical(Path::new(file)))
        .collect();
    let mut feeds: BTreeMap<PathBuf, BTreeSet<&str>> = BTreeMap::new();
    for (page, files) in &pages {
        for file in files {
            feeds
                .entry(canonical(&dir.join(file)))
                .or_default()
                .insert(page.as_str());
        }
    }
    let gpu_record = crate::lxapp::session_inputs_record(build);
    let mut chosen = BTreeSet::new();
    for path in changed {
        // Editors save atomically: the temp file is gone by now, its rename target is here too.
        let exists = path.exists();
        let path = canonical(path);
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
            || logic.contains(&path)
            || feeds_gpu(dir, &gpu_record, &path)
        {
            return None;
        }
        match feeds.get(&path) {
            // Deleting a page's own file removes the page.
            Some(pages)
                if !exists && pages.iter().any(|page| canonical(&dir.join(page)) == path) =>
            {
                return None;
            }
            Some(pages) => chosen.extend(
                pages
                    .iter()
                    .filter(|page| dir.join(page).is_file())
                    .map(|page| page.to_string()),
            ),
            None if !exists => continue,
            None => return None,
        }
    }
    (!chosen.is_empty()).then(|| chosen.into_iter().collect())
}

/// Every WebView page (`pages/x/index.tsx`) recorded by the session's last full build of `dir`.
pub(super) fn all_pages(dir: &Path, build: &Path) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(crate::lxapp::session_record(build, "webview")).ok()?;
    let pages: BTreeMap<String, Vec<String>> = serde_json::from_str(&text).ok()?;
    let existing: Vec<String> = pages
        .into_keys()
        .filter(|page| dir.join(page).is_file())
        .collect();
    (!existing.is_empty()).then_some(existing)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct App {
        _dir: tempfile::TempDir,
        root: PathBuf,
        build: PathBuf,
    }

    impl App {
        fn write(&self, path: &str) -> PathBuf {
            let path = self.root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "x").unwrap();
            path
        }

        fn changed(&self, paths: &[&str]) -> BTreeSet<PathBuf> {
            paths.iter().map(|path| self.root.join(path)).collect()
        }
    }

    /// Two React pages sharing `shared/button.tsx`; Logic imports `shared/format.ts`.
    fn app() -> App {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("app");
        let build = dir.path().join("build").join("demo");
        std::fs::create_dir_all(&build).unwrap();
        let app = App {
            _dir: dir,
            root: root.clone(),
            build: build.clone(),
        };
        for file in [
            "pages/home/index.tsx",
            "pages/home/index.ts",
            "pages/cart/index.tsx",
            "shared/button.tsx",
            "shared/format.ts",
            "lxapp.ts",
        ] {
            app.write(file);
        }
        let abs = |path: &str| root.join(path).to_string_lossy().into_owned();
        let pages = serde_json::json!({
            "pages/home/index.tsx": [abs("pages/home/index.tsx"), abs("shared/button.tsx"), abs("shared/format.ts")],
            "pages/cart/index.tsx": [abs("pages/cart/index.tsx"), abs("shared/button.tsx")],
        });
        let logic = serde_json::json!([
            abs("lxapp.ts"),
            abs("pages/home/index.ts"),
            abs("shared/format.ts")
        ]);
        std::fs::write(
            crate::lxapp::session_record(&build, "webview"),
            pages.to_string(),
        )
        .unwrap();
        std::fs::write(
            crate::lxapp::session_record(&build, "logic"),
            logic.to_string(),
        )
        .unwrap();
        app
    }

    #[test]
    fn a_view_only_edit_rebuilds_the_pages_that_bundle_it() {
        let app = app();
        assert_eq!(
            plan(
                &app.root,
                &app.build,
                &app.changed(&["pages/cart/index.tsx"])
            ),
            Some(vec!["pages/cart/index.tsx".to_string()])
        );
        assert_eq!(
            plan(&app.root, &app.build, &app.changed(&["shared/button.tsx"])),
            Some(vec![
                "pages/cart/index.tsx".to_string(),
                "pages/home/index.tsx".to_string()
            ])
        );
        // A temp file an editor renamed away is no edit.
        assert_eq!(
            plan(
                &app.root,
                &app.build,
                &app.changed(&["pages/cart/index.tsx", "pages/cart/.index.tsx.swp"])
            ),
            Some(vec!["pages/cart/index.tsx".to_string()])
        );
    }

    #[test]
    fn logic_config_unknown_files_and_deleted_pages_need_more() {
        let app = app();
        // Logic bundles it too, even though a View imports it.
        assert_eq!(
            plan(&app.root, &app.build, &app.changed(&["shared/format.ts"])),
            None
        );
        assert_eq!(
            plan(
                &app.root,
                &app.build,
                &app.changed(&["pages/home/index.ts"])
            ),
            None
        );
        app.write("shared/new.tsx");
        assert_eq!(
            plan(&app.root, &app.build, &app.changed(&["shared/new.tsx"])),
            None
        );
        std::fs::remove_file(app.root.join("pages/cart/index.tsx")).unwrap();
        assert_eq!(
            plan(
                &app.root,
                &app.build,
                &app.changed(&["pages/cart/index.tsx"])
            ),
            None
        );
    }

    #[test]
    fn a_build_without_records_needs_a_full_rebuild() {
        let app = app();
        std::fs::remove_file(crate::lxapp::session_record(&app.build, "logic")).unwrap();
        assert_eq!(
            plan(
                &app.root,
                &app.build,
                &app.changed(&["pages/cart/index.tsx"])
            ),
            None
        );
    }

    #[test]
    fn a_file_a_gpu_page_compiles_needs_more() {
        let app = app();
        std::fs::write(
            crate::lxapp::session_inputs_record(&app.build),
            serde_json::json!({ "pages/gpu/index.tsx": ["shared/button.tsx"] }).to_string(),
        )
        .unwrap();
        assert_eq!(
            plan(&app.root, &app.build, &app.changed(&["shared/button.tsx"])),
            None
        );
    }

    #[test]
    fn all_pages_lists_every_recorded_webview_page_still_on_disk() {
        let app = app();
        assert_eq!(
            all_pages(&app.root, &app.build),
            Some(vec![
                "pages/cart/index.tsx".to_string(),
                "pages/home/index.tsx".to_string(),
            ])
        );
    }
}
