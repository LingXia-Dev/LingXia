//! Dev sessions: an edit that touches only GPU page View code recompiles those
//! pages and swaps them into the running app, keeping page and Logic state.
//! Anything else (Logic, config, a file no GPU page imports) rebuilds and restarts.

use crate::lxapp::view::compiler::ViewCompiler;
use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

type Inputs = BTreeMap<PathBuf, BTreeSet<String>>;
/// Each project's last record: when it was written, its length, and what it resolved to.
type ReadInputs = BTreeMap<PathBuf, (SystemTime, u64, Arc<Inputs>)>;

/// The files the session's last build of `dir` compiled its GPU pages from (`record`), resolved,
/// each with the pages it feeds. A linked package's files sit outside `dir` (`../kit/src/x.tsx`).
/// Resolving them costs a file-system call per input of every page, and the watcher asks on
/// every save: the answer is kept until the build writes the record again.
fn inputs(dir: &Path, record: &Path) -> Option<Arc<Inputs>> {
    static READ: Mutex<ReadInputs> = Mutex::new(BTreeMap::new());
    let written = std::fs::metadata(record)
        .and_then(|record| Ok((record.modified()?, record.len())))
        .ok()?;
    let mut read = READ.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((modified, len, inputs)) = read.get(record)
        && (*modified, *len) == written
    {
        return Some(inputs.clone());
    }
    let text = std::fs::read_to_string(record).ok()?;
    let pages: BTreeMap<String, Vec<String>> = serde_json::from_str(&text).ok()?;
    let mut by_file = Inputs::new();
    for (page, files) in pages {
        for file in files {
            by_file
                .entry(canonical(&dir.join(file)))
                .or_default()
                .insert(page.clone());
        }
    }
    let inputs = Arc::new(by_file);
    read.insert(record.to_path_buf(), (written.0, written.1, inputs.clone()));
    Some(inputs)
}

const CHUNK_KEY: &str = "lx:view";

/// A page deleted since its last build: the record outlives it until the next dev build.
fn built(dir: &Path, page: &str) -> bool {
    page == CHUNK_KEY || dir.join(page).is_file()
}

/// The inputs of `dir`'s GPU pages that lie outside it: linked packages' sources and token files.
pub(super) fn external_inputs(dir: &Path, record: &Path) -> BTreeSet<PathBuf> {
    let root = canonical(dir);
    let Some(inputs) = inputs(dir, record) else {
        return BTreeSet::new();
    };
    let mut pages: BTreeMap<&str, bool> = BTreeMap::new();
    inputs
        .iter()
        .filter(|(file, _)| !file.starts_with(&root))
        .filter(|(_, feeds)| {
            feeds
                .iter()
                .any(|page| *pages.entry(page).or_insert_with(|| built(dir, page)))
        })
        .map(|(file, _)| file.clone())
        .collect()
}

/// The files the session's last build bundled into Logic, resolved, from the record beside
/// `gpu_record`; `None` when there is none.
pub(super) fn logic_inputs(gpu_record: &Path) -> Option<BTreeSet<PathBuf>> {
    let text = std::fs::read_to_string(crate::lxapp::record_beside(gpu_record, "logic")).ok()?;
    let files: Vec<PathBuf> = serde_json::from_str(&text).ok()?;
    Some(files.iter().map(|file| canonical(file)).collect())
}

/// The GPU pages to recompile for `changed`, or `None` when the edit needs a full rebuild.
/// Inputs come from the session's last build of `dir` (`record`).
pub(crate) fn plan(dir: &Path, record: &Path, changed: &BTreeSet<PathBuf>) -> Option<Vec<String>> {
    let inputs = inputs(dir, record)?;
    let logic = logic_inputs(record)?;
    let mut pages = BTreeSet::new();
    for path in changed {
        // Editors save atomically: a temp file written, then renamed over the real one.
        // The temp path is gone by now and the rename's target is in `changed` too.
        let exists = path.exists();
        let path = canonical(path);
        // Configuration and Logic can change what the app is; those reopen it. A page's file is
        // Logic too when both import it.
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
            || logic.contains(&path)
        {
            return None;
        }
        match inputs.get(&path) {
            // A page's directory is the page: deleting its View removes the page.
            Some(touched)
                if !exists
                    && touched
                        .iter()
                        .any(|page| canonical(&dir.join(page)) == path) =>
            {
                return None;
            }
            Some(touched) => {
                if touched.contains(CHUNK_KEY) {
                    // A shared View chunk input changed: rebuild the chunk and swap all built GPU pages.
                    for feeds in inputs.values() {
                        pages.extend(
                            feeds
                                .iter()
                                .filter(|page| page.as_str() != CHUNK_KEY && built(dir, page))
                                .cloned(),
                        );
                    }
                } else {
                    pages.extend(touched.iter().filter(|page| built(dir, page)).cloned());
                }
            }
            None if !exists => continue,
            None => return None,
        }
    }
    (!pages.is_empty()).then(|| pages.into_iter().collect())
}

/// Whether the session's last build of `dir` compiled a GPU page from `path`.
pub(super) fn feeds_gpu(dir: &Path, record: &Path, path: &Path) -> bool {
    inputs(dir, record).is_some_and(|inputs| inputs.contains_key(&canonical(path)))
}

/// `path` with symlinks resolved; a vanished file resolves through its directory.
pub(super) fn canonical(path: &Path) -> PathBuf {
    // `dunce`: std's canonical Windows paths are verbatim (`\\?\C:\…`) and never equal the
    // plain ones the watcher and project discovery hold.
    dunce::canonicalize(path).unwrap_or_else(|_| match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => canonical(parent).join(name),
        _ => path.to_path_buf(),
    })
}

/// A page compiler kept warm for the session: loading it once keeps Tailwind & analysis caches hot.
pub(super) struct Compiler {
    dir: PathBuf,
    output: PathBuf,
    /// The session build's inputs record, which each compile updates.
    record: PathBuf,
    inner: ViewCompiler,
}

/// How a compile ran: warm Tailwind, how many files it analysed afresh, and the pages compiled
/// (which expands to every page when the shared View chunk's build id changes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Compiled {
    pub warm: bool,
    pub analysed: u64,
    pub pages: Vec<String>,
}

impl Compiler {
    /// A compiler for the lxapp at `dir` that writes into `output`, the session's build of it.
    pub(super) fn spawn(dir: &Path, output: &Path) -> Result<Self> {
        let record = crate::lxapp::session_inputs_record(output);
        crate::lxapp::view::compiler::current_engine(dir)?;
        let inner = ViewCompiler::new(dir)?;
        Ok(Self {
            dir: dir.to_path_buf(),
            output: output.to_path_buf(),
            record,
            inner,
        })
    }

    /// Compile every GPU page of the last dev build into a scratch directory and wait for it, so
    /// the first save of the session compiles warm.
    pub(super) fn prime(&mut self) {
        let pages = self.recorded_pages();
        if pages.is_empty() || self.current().is_err() {
            return;
        }
        let Ok(catalogs) = crate::lxapp::gpu_dev_inputs(&self.dir, &pages) else {
            return;
        };
        let Ok(scratch) = tempfile::tempdir() else {
            return;
        };
        let options = serde_json::json!({
            "dev": true,
            "messages": crate::lxapp::dev_messages(&self.dir),
            "inputsRecord": scratch.path().join("gpu-inputs.json"),
        });
        let _ = self
            .inner
            .build_pages(&self.dir, &pages, scratch.path(), &catalogs, &options);
    }

    /// The GPU pages the session build's inputs record holds.
    fn recorded_pages(&self) -> Vec<String> {
        std::fs::read_to_string(&self.record)
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .and_then(|inputs| {
                inputs.as_object().map(|pages| {
                    pages
                        .keys()
                        .filter(|page| page.as_str() != CHUNK_KEY && self.dir.join(page).exists())
                        .cloned()
                        .collect()
                })
            })
            .unwrap_or_default()
    }

    /// The pages a compile of `pages` passes catalogs for: a changed shared chunk rebuilds every
    /// recorded page, each with its own catalog.
    fn catalog_pages(&self, pages: &[String]) -> Vec<String> {
        let mut every: BTreeSet<String> = self.recorded_pages().into_iter().collect();
        every.extend(pages.iter().cloned());
        every.into_iter().collect()
    }

    /// Restart on the engine `@lingxia/view` holds now: the one loaded at spawn carries the
    /// contract its sources declared then, and would stamp it on pages whose runtime declares another.
    fn current(&mut self) -> Result<()> {
        if crate::lxapp::view::compiler::current_engine(&self.dir)? != self.inner.fingerprint() {
            self.inner = ViewCompiler::new(&self.dir)?;
            println!("  · page compiler restarted on the rebuilt View engine");
        }
        Ok(())
    }

    pub(super) fn dir(&self) -> &Path {
        &self.dir
    }

    /// Recompile `pages` (`pages/x/index.tsx`) into the lxapp's build output.
    pub(super) fn compile(&mut self, pages: &[String]) -> Result<Compiled> {
        self.current()?;
        let catalogs = crate::lxapp::gpu_dev_inputs(&self.dir, &self.catalog_pages(pages))?;
        let options = serde_json::json!({
            "dev": true,
            "messages": crate::lxapp::dev_messages(&self.dir),
            "inputsRecord": self.record,
            "looks": crate::theme::project_looks(&self.dir),
            "languages": crate::lxapp::declared_languages(&self.dir),
        });
        let outcome =
            self.inner
                .build_pages(&self.dir, pages, &self.output, &catalogs, &options)?;
        let built_pages = if outcome.pages.is_empty() {
            pages.to_vec()
        } else {
            outcome.pages
        };
        // The swap carries the View's `config` too; the runtime applies it to the open pages.
        crate::lxapp::page_config::write(
            &self.dir,
            &self.output,
            &built_pages,
            crate::lxapp::page_config::logic_enabled(&self.dir),
        )?;
        Ok(Compiled {
            warm: outcome.warm,
            analysed: outcome.analyzed,
            pages: built_pages,
        })
    }
}

/// What [`Compiler::compile_each`] built.
pub(super) struct Batch {
    /// The last successful compile, if any page built.
    pub compiled: Option<Compiled>,
    pub built: Vec<String>,
    pub failed: Vec<(String, anyhow::Error)>,
}

impl Batch {
    /// What each failed page says. Compiled alone, each names every problem of the files it shares
    /// with the others; here a problem is said under the first of them.
    pub(super) fn reports(&self) -> Vec<(&str, String)> {
        let mut told = BTreeSet::new();
        let mut reports = Vec::new();
        for (page, err) in &self.failed {
            let text = format!("{err:#}");
            let (heading, problems) = match text.split_once('\n') {
                Some((heading, problems)) if heading.contains(" authoring problem") => {
                    (true, problems)
                }
                _ => (false, text.as_str()),
            };
            // A line that names no file is its page's own.
            let new: Vec<&str> = problems
                .lines()
                .filter(|line| line.starts_with("VIEW_") || !told.contains(*line))
                .collect();
            let report = match new.len() {
                0 => format!("{page}: see the problems above"),
                count if heading => format!(
                    "{page}: {count} authoring problem{}\n{}",
                    if count == 1 { "" } else { "s" },
                    new.join("\n")
                ),
                _ => text.clone(),
            };
            reports.push((page.as_str(), report));
            told.extend(problems.lines().map(str::to_owned));
        }
        reports
    }
}

impl Compiler {
    /// Compile `pages` together; when that fails and there are several, each alone, so one
    /// page that does not build does not hold the others back.
    pub(super) fn compile_each(&mut self, pages: Vec<String>) -> Result<Batch> {
        match self.compile(&pages) {
            Ok(compiled) => {
                let built = compiled.pages.clone();
                Ok(Batch {
                    compiled: Some(compiled),
                    built,
                    failed: Vec::new(),
                })
            }
            Err(err) if pages.len() < 2 => Err(err),
            Err(_) => {
                let mut batch = Batch {
                    compiled: None,
                    built: Vec::new(),
                    failed: Vec::new(),
                };
                for page in pages {
                    match self.compile(std::slice::from_ref(&page)) {
                        Ok(compiled) => {
                            for built_page in &compiled.pages {
                                if !batch.built.contains(built_page) {
                                    batch.built.push(built_page.clone());
                                }
                            }
                            batch.compiled = Some(compiled);
                        }
                        Err(err) => batch.failed.push((page, err)),
                    }
                }
                Ok(batch)
            }
        }
    }
}

/// The runtime page path of a page source: `pages/x/index.tsx` is `pages/x/index`.
pub(super) fn page_path(page: &str) -> String {
    page.rsplit_once('.')
        .map_or(page, |(base, _)| base)
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the last build of the session bundled into Logic, beside its GPU record.
    fn write_logic_record(gpu_record: &Path, files: &[PathBuf]) {
        std::fs::write(
            crate::lxapp::record_beside(gpu_record, "logic"),
            serde_json::to_string(files).unwrap(),
        )
        .unwrap();
    }

    /// An lxapp with one GPU page that resolves `@lingxia/view` from this repository.
    #[cfg(unix)]
    fn gpu_lxapp() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "lxapp.json",
            r#"{"appId":"prime-test","appName":"Prime","version":"1.0.0","entry":"a"}"#,
        );
        write("package.json", r#"{"name":"prime-test","private":true}"#);
        write(
            "pages/a/index.tsx",
            "export function render() { return <view className=\"p-4 gap-2\"><text className=\"text-sm\">Hello</text></view>; }\n",
        );
        // The session's record of its last build into `out`.
        write(
            "out.gpu-inputs.json",
            r#"{"pages/a/index.tsx":["pages/a/index.tsx"]}"#,
        );
        let packages = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/lingxia-view");
        std::fs::create_dir_all(root.join("node_modules/@lingxia")).unwrap();
        std::os::unix::fs::symlink(
            packages.canonicalize().unwrap(),
            root.join("node_modules/@lingxia/view"),
        )
        .unwrap();
        dir
    }

    #[cfg(unix)]
    #[test]
    fn a_primed_compiler_compiles_the_first_save_warm() {
        let lxapp = gpu_lxapp();
        let mut compiler = Compiler::spawn(lxapp.path(), &lxapp.path().join("out")).unwrap();
        compiler.prime();
        let first = compiler.compile(&["pages/a/index.tsx".to_owned()]).unwrap();
        assert_eq!(
            first,
            Compiled {
                warm: true,
                analysed: 0,
                pages: vec!["pages/a/index.tsx".to_owned()],
            },
            "the first save finds warm caches"
        );
        assert!(
            lxapp.path().join("out/pages/a/index.js").is_file(),
            "the compile still writes its output"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_warm_compiler_writes_the_contract_the_view_package_declares_now() {
        let base = tempfile::tempdir().unwrap();
        let view = crate::lxapp::view::compiler::testing::editable_view(base.path());
        let lxapp = gpu_lxapp();
        let linked = lxapp.path().join("node_modules/@lingxia/view");
        std::fs::remove_file(&linked).unwrap();
        std::os::unix::fs::symlink(&view, &linked).unwrap();
        let mut compiler = Compiler::spawn(lxapp.path(), &lxapp.path().join("out")).unwrap();
        let page = ["pages/a/index.tsx".to_owned()];
        compiler.compile(&page).unwrap();

        // The session regenerates the contract, as `node scripts/regen.mjs` does.
        let wire = view.join("src/generated/wire.js");
        let text = std::fs::read_to_string(&wire).unwrap();
        let declared = text
            .lines()
            .find_map(|line| line.strip_prefix("export const viewContract = \""))
            .and_then(|rest| rest.split('"').next())
            .unwrap()
            .to_owned();
        std::fs::write(&wire, text.replace(&declared, "0123456789abcdef")).unwrap();

        compiler.compile(&page).unwrap();
        let built = std::fs::read_to_string(lxapp.path().join("out/pages/a/index.js")).unwrap();
        assert!(
            built.contains("\"0123456789abcdef\"") && !built.contains(&format!("\"{declared}\"")),
            "the page names the contract its runtime was built for"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_compile_passes_the_catalog_of_every_recorded_page() {
        let lxapp = gpu_lxapp();
        std::fs::create_dir_all(lxapp.path().join("pages/b")).unwrap();
        std::fs::write(
            lxapp.path().join("pages/b/index.tsx"),
            "export function render() { return <view />; }\n",
        )
        .unwrap();
        // b was built earlier in the session; c's source is gone; the chunk is not a page.
        std::fs::write(
            lxapp.path().join("out.gpu-inputs.json"),
            r#"{"pages/a/index.tsx":["pages/a/index.tsx"],"pages/b/index.tsx":["pages/b/index.tsx"],"pages/c/index.tsx":["pages/c/index.tsx"],"lx:view":["shared/x.ts"]}"#,
        )
        .unwrap();
        let compiler = Compiler::spawn(lxapp.path(), &lxapp.path().join("out")).unwrap();
        // A save of a alone may move the shared chunk, which rebuilds b too: b's actions go along.
        assert_eq!(
            compiler.catalog_pages(&["pages/a/index.tsx".to_owned()]),
            ["pages/a/index.tsx", "pages/b/index.tsx"]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_page_that_does_not_build_leaves_the_others_to_swap() {
        let lxapp = gpu_lxapp();
        std::fs::create_dir_all(lxapp.path().join("pages/b")).unwrap();
        std::fs::write(
            lxapp.path().join("pages/b/index.tsx"),
            "export function render() { return <view>missing</view; }\n",
        )
        .unwrap();
        let mut compiler = Compiler::spawn(lxapp.path(), &lxapp.path().join("out")).unwrap();
        let batch = compiler
            .compile_each(vec![
                "pages/a/index.tsx".to_owned(),
                "pages/b/index.tsx".to_owned(),
            ])
            .unwrap();
        assert!(batch.compiled.is_some());
        assert_eq!(batch.built, ["pages/a/index.tsx"]);
        assert_eq!(batch.failed.len(), 1);
        assert_eq!(batch.failed[0].0, "pages/b/index.tsx");
        assert!(
            format!("{:#}", batch.failed[0].1).contains("pages/b/index.tsx"),
            "{:#}",
            batch.failed[0].1
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_mistake_in_a_component_that_pages_share_is_said_once() {
        let lxapp = gpu_lxapp();
        let write = |file: &str, text: &str| {
            let path = lxapp.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "components/bar.tsx",
            "export function Bar() { return <text onPress={() => {}}>A</text>; }\n",
        );
        let page = |class: &str| {
            format!(
                "import {{ Bar }} from '../../components/bar';\nexport function render() {{ return <view className=\"{class}\"><Bar /></view>; }}\n"
            )
        };
        write("pages/a/index.tsx", &page("p-4"));
        write("pages/b/index.tsx", &page("no-such"));
        write("pages/c/index.tsx", &page("p-4"));
        let pages = ["a", "b", "c"].map(|page| format!("pages/{page}/index.tsx"));
        let batch = Compiler::spawn(lxapp.path(), &lxapp.path().join("out"))
            .unwrap()
            .compile_each(pages.to_vec())
            .unwrap();
        let reports = batch.reports();
        let said = |page: usize| reports[page].1.as_str();
        assert!(
            said(0).starts_with(
                "pages/a/index.tsx: 1 authoring problem\ncomponents/bar.tsx:1:38: VIEW_PROP: onPress"
            ),
            "{}",
            said(0)
        );
        assert!(
            said(1).starts_with(
                "pages/b/index.tsx: 1 authoring problem\npages/b/index.tsx:2:51: VIEW_CLASS_UNKNOWN: no-such"
            ),
            "{}",
            said(1)
        );
        assert_eq!(said(2), "pages/c/index.tsx: see the problems above");
    }

    #[test]
    fn a_linked_package_edit_swaps_the_pages_that_import_it() {
        let base = tempfile::tempdir().unwrap();
        let app = base.path().join("app");
        let write = |path: &Path| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        };
        for file in [
            "kit/src/chip.tsx",
            "kit/tokens.css",
            "kit/README.md",
            "app/pages/a/index.tsx",
        ] {
            write(&base.path().join(file));
        }
        std::fs::create_dir_all(app.join(".lingxia")).unwrap();
        std::fs::write(
            app.join(".lingxia/gpu-inputs.json"),
            r#"{"pages/a/index.tsx":["pages/a/index.tsx","../kit/src/chip.tsx","../kit/tokens.css"],"pages/b/index.tsx":["pages/b/index.tsx"]}"#,
        )
        .unwrap();
        write_logic_record(&app.join(".lingxia/gpu-inputs.json"), &[]);
        let kit = canonical(&base.path().join("kit"));
        assert_eq!(
            external_inputs(&app, &app.join(".lingxia/gpu-inputs.json")),
            BTreeSet::from([kit.join("src/chip.tsx"), kit.join("tokens.css")])
        );
        for file in ["kit/src/chip.tsx", "kit/tokens.css"] {
            assert_eq!(
                plan(
                    &app,
                    &app.join(".lingxia/gpu-inputs.json"),
                    &BTreeSet::from([base.path().join(file)])
                ),
                Some(vec!["pages/a/index.tsx".to_owned()]),
                "{file}"
            );
        }
        // Another file of the package is no page input: it rebuilds.
        assert_eq!(
            plan(
                &app,
                &app.join(".lingxia/gpu-inputs.json"),
                &BTreeSet::from([base.path().join("kit/README.md")])
            ),
            None
        );
    }

    #[test]
    fn view_edits_name_their_pages_and_anything_else_rebuilds() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".lingxia")).unwrap();
        std::fs::write(
            dir.path().join(".lingxia/gpu-inputs.json"),
            r#"{"pages/a/index.tsx":["pages/a/index.tsx","shared/ui.tsx","theme/index.css"],"pages/b/index.tsx":["pages/b/index.tsx","shared/ui.tsx"],"pages/gone/index.tsx":["pages/gone/index.tsx","shared/ui.tsx"]}"#,
        )
        .unwrap();
        write_logic_record(&dir.path().join(".lingxia/gpu-inputs.json"), &[]);
        for page in ["pages/a/index.tsx", "pages/b/index.tsx"] {
            std::fs::create_dir_all(dir.path().join(page).parent().unwrap()).unwrap();
            std::fs::write(dir.path().join(page), "").unwrap();
        }
        let changed = |paths: &[&str]| -> BTreeSet<PathBuf> {
            paths.iter().map(|path| dir.path().join(path)).collect()
        };
        assert_eq!(
            plan(
                dir.path(),
                &dir.path().join(".lingxia/gpu-inputs.json"),
                &changed(&["pages/a/index.tsx"])
            ),
            Some(vec!["pages/a/index.tsx".to_owned()])
        );
        // `pages/gone` was deleted after its last build: a shared edit no longer plans it.
        assert_eq!(
            plan(
                dir.path(),
                &dir.path().join(".lingxia/gpu-inputs.json"),
                &changed(&["shared/ui.tsx"])
            ),
            Some(vec![
                "pages/a/index.tsx".to_owned(),
                "pages/b/index.tsx".to_owned()
            ])
        );
        assert_eq!(
            plan(
                dir.path(),
                &dir.path().join(".lingxia/gpu-inputs.json"),
                &changed(&["theme/index.css", "pages/a/index.tsx"])
            ),
            Some(vec!["pages/a/index.tsx".to_owned()])
        );
        // Logic and files no GPU page imports rebuild everything.
        for other in ["pages/a/index.ts", "lxapp.json", "pages/web/index.tsx"] {
            assert_eq!(
                plan(
                    dir.path(),
                    &dir.path().join(".lingxia/gpu-inputs.json"),
                    &changed(&[other])
                ),
                None,
                "{other}"
            );
        }
        // A page's directory is the page: deleting its View removes it, which rebuilds even
        // beside an edit the other pages would swap for.
        assert_eq!(
            plan(
                dir.path(),
                &dir.path().join(".lingxia/gpu-inputs.json"),
                &changed(&["pages/gone/index.tsx", "shared/ui.tsx"])
            ),
            None
        );
        // An atomic save: the vanished temp file is skipped, the renamed-to page swaps.
        std::fs::create_dir_all(dir.path().join("pages/a")).unwrap();
        std::fs::write(dir.path().join("pages/a/index.tsx"), "").unwrap();
        assert_eq!(
            plan(
                dir.path(),
                &dir.path().join(".lingxia/gpu-inputs.json"),
                &changed(&[
                    "pages/a/.index.tsx.swp",
                    "pages/a/index.tsx~tmp",
                    "pages/a/index.tsx"
                ])
            ),
            Some(vec!["pages/a/index.tsx".to_owned()])
        );
        assert_eq!(page_path("pages/a/index.tsx"), "pages/a/index");
        assert_eq!(
            plan(
                tempfile::tempdir().unwrap().path(),
                &dir.path().join("none.json"),
                &changed(&["pages/a/index.tsx"])
            ),
            None
        );
    }

    #[test]
    fn a_file_a_page_shares_with_logic_rebuilds_and_one_of_types_alone_swaps() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for file in [
            "pages/a/index.tsx",
            "logic/messages.ts",
            "shared/card.ts",
            ".lingxia/gpu-inputs.json",
        ] {
            std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
            std::fs::write(root.join(file), "").unwrap();
        }
        let record = root.join(".lingxia/gpu-inputs.json");
        std::fs::write(
            &record,
            r#"{"pages/a/index.tsx":["pages/a/index.tsx","logic/messages.ts","shared/card.ts"]}"#,
        )
        .unwrap();
        let saved = |file: &str| plan(root, &record, &BTreeSet::from([root.join(file)]));
        assert_eq!(
            saved("shared/card.ts"),
            None,
            "without a record any file may be one of Logic's"
        );
        write_logic_record(&record, &[root.join("logic/messages.ts")]);
        assert_eq!(saved("logic/messages.ts"), None);
        for file in ["shared/card.ts", "pages/a/index.tsx"] {
            assert_eq!(saved(file), Some(vec!["pages/a/index.tsx".to_owned()]));
        }
    }

    #[test]
    fn asking_again_for_an_unchanged_record_resolves_no_input_twice() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // A gallery's worth: a hundred pages that each compile from the same kit files.
        let kit: Vec<String> = (0..120)
            .map(|i| format!("../kit/src/part{i}.tsx"))
            .collect();
        let mut record = BTreeMap::new();
        for page in 0..100 {
            let source = format!("pages/p{page}/index.tsx");
            std::fs::create_dir_all(root.join(format!("pages/p{page}"))).unwrap();
            std::fs::write(root.join(&source), "").unwrap();
            let mut files = kit.clone();
            files.push(source.clone());
            record.insert(source, files);
        }
        std::fs::create_dir_all(root.join(".lingxia")).unwrap();
        std::fs::write(
            root.join(".lingxia/gpu-inputs.json"),
            serde_json::to_string(&record).unwrap(),
        )
        .unwrap();
        write_logic_record(&root.join(".lingxia/gpu-inputs.json"), &[]);
        let first = inputs(root, &root.join(".lingxia/gpu-inputs.json")).unwrap();
        let edit = BTreeSet::from([root.join("pages/p7/index.tsx")]);
        for _ in 0..50 {
            assert!(Arc::ptr_eq(
                &first,
                &inputs(root, &root.join(".lingxia/gpu-inputs.json")).unwrap()
            ));
            assert_eq!(
                plan(root, &root.join(".lingxia/gpu-inputs.json"), &edit),
                Some(vec!["pages/p7/index.tsx".to_owned()])
            );
        }
        // The next build writes the record again, and the answer follows it.
        record.remove("pages/p7/index.tsx");
        std::fs::write(
            root.join(".lingxia/gpu-inputs.json"),
            serde_json::to_string(&record).unwrap(),
        )
        .unwrap();
        assert_eq!(
            plan(root, &root.join(".lingxia/gpu-inputs.json"), &edit),
            None
        );
    }

    #[test]
    fn editing_a_shared_view_chunk_input_plans_all_built_gpu_pages() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".lingxia")).unwrap();
        std::fs::create_dir_all(root.join("pages/a")).unwrap();
        std::fs::create_dir_all(root.join("pages/b")).unwrap();
        std::fs::create_dir_all(root.join("kit")).unwrap();
        std::fs::write(root.join("pages/a/index.tsx"), "").unwrap();
        std::fs::write(root.join("pages/b/index.tsx"), "").unwrap();
        std::fs::write(root.join("kit/button.tsx"), "").unwrap();
        std::fs::write(
            root.join(".lingxia/gpu-inputs.json"),
            r#"{"lx:view":["kit/button.tsx"],"pages/a/index.tsx":["pages/a/index.tsx"],"pages/b/index.tsx":["pages/b/index.tsx"]}"#,
        )
        .unwrap();
        write_logic_record(&root.join(".lingxia/gpu-inputs.json"), &[]);
        let changed = BTreeSet::from([root.join("kit/button.tsx")]);
        assert_eq!(
            plan(root, &root.join(".lingxia/gpu-inputs.json"), &changed),
            Some(vec![
                "pages/a/index.tsx".to_owned(),
                "pages/b/index.tsx".to_owned(),
            ])
        );
    }
}
