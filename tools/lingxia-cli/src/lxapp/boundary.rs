//! Which side of an lxapp a source directory belongs to: `logic/` is Logic's, `components/`
//! the View's, and `shared/` both sides', so it imports neither.
//!
//! The type check alone misses a crossing: the View reads a Logic module through its
//! declarations and type-checks, and the module's code then ships in the wrong bundle.

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    ExportAllDeclaration, ExportFromDeclaration, Expression, ImportDeclaration,
    ImportDeclarationSpecifier, ImportExpression,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::SourceType;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Logic,
    View,
    Shared,
}

impl Side {
    fn of(relative: &Path) -> Option<Self> {
        let top = relative.components().next()?.as_os_str().to_str()?;
        let tsx = relative.extension().is_some_and(|ext| ext == "tsx");
        match top {
            "components" => Some(Self::View),
            "shared" => Some(Self::Shared),
            "logic" | "lxapp.ts" | "lxplugin.ts" => Some(Self::Logic),
            // A page's View is `.tsx` (or WebView's `entry.ts`); its `index.ts` and `.ts` helpers default to Logic.
            "pages" if tsx || relative.extension().is_some_and(|ext| ext == "css") => {
                Some(Self::View)
            }
            "pages" if relative.file_name().is_some_and(|name| name == "entry.ts") => {
                Some(Self::View)
            }
            "pages" => Some(Self::Logic),
            _ if tsx => Some(Self::View),
            _ => None,
        }
    }

    fn reaches(self, target: Self) -> bool {
        matches!(
            (self, target),
            (_, Self::Shared) | (Self::Logic, Self::Logic) | (Self::View, Self::View)
        )
    }
}

#[derive(Clone)]
struct ImportEdge {
    offset: u32,
    specifier: String,
    target_relative: PathBuf,
    type_only: bool,
}

/// Directories at the project root that are build outputs, dependencies, or test suites rather
/// than app modules bundled into View or Logic.
fn ignored_top_dir(name: &str) -> bool {
    name.starts_with('.')
        || matches!(
            name,
            "node_modules"
                | "dist"
                | "target"
                | "tests"
                | "test"
                | "e2e"
                | "mocks"
                | "i18n"
                | "theme"
        )
}

/// Generated per-page bridge types (`./$types`) carry no runtime side.
fn is_generated_types(relative: &Path) -> bool {
    relative
        .file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem == "$types" || stem == "$types.d")
}

/// Whether `a` and `b` sit inside the same `pages/<page>` directory (nested page groups included:
/// the page directory is the parent of `index.{ts,tsx}`, or the immediate `pages/<name>` folder).
fn same_page_dir(a: &Path, b: &Path) -> bool {
    a.starts_with("pages")
        && b.starts_with("pages")
        && a.parent().is_some()
        && a.parent() == b.parent()
}

/// Whether `relative` is a page's own Logic entry (`pages/**/index.ts`).
fn is_page_logic_entry(relative: &Path) -> bool {
    relative.starts_with("pages") && relative.file_name().is_some_and(|name| name == "index.ts")
}

/// Where the Logic entry of the page a View file belongs to sits: `index.ts` in the nearest
/// directory above it holding a page entry (`index.ts` or `index.tsx`). A page without Logic has
/// no such file, so its Views type against none.
fn own_page_entry(relative: &Path, sources: &BTreeMap<PathBuf, String>) -> Option<PathBuf> {
    relative
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with("pages") && *dir != Path::new("pages"))
        .find(|dir| {
            sources.contains_key(&dir.join("index.ts"))
                || sources.contains_key(&dir.join("index.tsx"))
        })
        .map(|dir| dir.join("index.ts"))
}

/// Whether `relative` is a sibling `.ts` helper inside `pages/**` (not `index.ts` or `entry.ts`),
/// which may serve whichever side of that page imports it unless it transitively imports Logic/View.
fn is_page_neutral_helper(relative: &Path) -> bool {
    relative.starts_with("pages")
        && relative.extension().is_some_and(|ext| ext == "ts")
        && !relative
            .file_name()
            .is_some_and(|name| name == "index.ts" || name == "entry.ts")
}

/// One problem per import that crosses sides, as `file:line:col: message`.
pub(crate) fn problems(root: &Path) -> Vec<String> {
    let aliases = Aliases::read(root);
    let mut files = Vec::new();
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if path.is_dir() && ignored_top_dir(name) {
                continue;
            }
            collect(&path, &mut files);
        }
    }
    files.sort();
    files.dedup();

    // Parse every source file once and resolve its local / aliased edges.
    let mut sources: BTreeMap<PathBuf, String> = BTreeMap::new();
    let mut edges_by_file: BTreeMap<PathBuf, Vec<ImportEdge>> = BTreeMap::new();
    let mut inferred_sides: BTreeMap<PathBuf, Side> = BTreeMap::new();
    // Value imports of the View runtime, which resolve outside the project.
    let mut view_imports: BTreeMap<PathBuf, Vec<(u32, String)>> = BTreeMap::new();

    for file in &files {
        let Ok(relative) = file.strip_prefix(root).map(Path::to_path_buf) else {
            continue;
        };
        // Same-page `.ts` helpers start unclassified so a View helper in `pages/foo/helper.ts`
        // can belong to `pages/foo/index.tsx` unless it transitively pulls in Logic.
        if !is_page_neutral_helper(&relative)
            && let Some(side) = Side::of(&relative)
        {
            inferred_sides.insert(relative.clone(), side);
        }
        let Ok(source) = fs::read_to_string(file) else {
            continue;
        };
        let mut edges = Vec::new();
        for (offset, specifier, type_only) in specifiers(file, &source) {
            if is_view_package(&specifier) {
                if !type_only {
                    view_imports
                        .entry(relative.clone())
                        .or_default()
                        .push((offset, specifier));
                }
                continue;
            }
            let Some(target) = resolve_import(root, file, &specifier, &aliases) else {
                continue;
            };
            let Ok(target_relative) = target.strip_prefix(root).map(Path::to_path_buf) else {
                continue;
            };
            if is_generated_types(&target_relative) {
                continue;
            }
            edges.push(ImportEdge {
                offset,
                specifier,
                target_relative,
                type_only,
            });
        }
        sources.insert(relative.clone(), source);
        edges_by_file.insert(relative, edges);
    }

    // A module that runs `@lingxia/view` is the View's, like one that imports `components/`.
    for file_rel in view_imports.keys() {
        inferred_sides.entry(file_rel.clone()).or_insert(Side::View);
    }

    // Propagate Logic/View sides backwards through unclassified `.ts` modules (custom top-level
    // folders like `services/api.ts` or page-local `.ts` helpers): if an unclassified module
    // reaches a Logic-only (or View-only) module, it belongs to that side too.
    loop {
        let mut changed = false;
        for (file_rel, edges) in &edges_by_file {
            if inferred_sides.contains_key(file_rel) {
                continue;
            }
            for edge in edges {
                let target_side =
                    inferred_sides
                        .get(&edge.target_relative)
                        .copied()
                        .or_else(|| {
                            if is_page_neutral_helper(&edge.target_relative) {
                                None
                            } else {
                                Side::of(&edge.target_relative)
                            }
                        });
                if let Some(side @ (Side::Logic | Side::View)) = target_side {
                    inferred_sides.insert(file_rel.clone(), side);
                    changed = true;
                    break;
                }
            }
        }
        if !changed {
            break;
        }
    }

    let mut problems = Vec::new();
    for (relative, imports) in &view_imports {
        let Some(side @ (Side::Logic | Side::Shared)) = inferred_sides.get(relative).copied()
        else {
            continue;
        };
        let Some(source) = sources.get(relative) else {
            continue;
        };
        for (offset, specifier) in imports {
            let (line, column) = position(source, *offset);
            problems.push(format!(
                "{}:{line}:{column}: {}",
                slash(relative),
                message(side, specifier, Side::View)
            ));
        }
    }
    for (relative, edges) in &edges_by_file {
        let Some(&side) = inferred_sides.get(relative) else {
            continue;
        };
        let Some(source) = sources.get(relative) else {
            continue;
        };
        for edge in edges {
            let target_rel = &edge.target_relative;
            // `shared/` is imported by both sides and must never reach into `pages/`.
            if side == Side::Shared && target_rel.starts_with("pages") {
                let target_side = inferred_sides
                    .get(target_rel)
                    .copied()
                    .or_else(|| Side::of(target_rel))
                    .unwrap_or(Side::Logic);
                let (line, column) = position(source, edge.offset);
                problems.push(format!(
                    "{}:{line}:{column}: {}",
                    slash(relative),
                    message(side, &edge.specifier, target_side)
                ));
                continue;
            }

            // A View takes its page's type with `import type page from './index'` (or `'../index'`
            // from a subfolder); only a value import bundles Logic into the View.
            if side == Side::View
                && is_page_logic_entry(target_rel)
                && let Some(own) = own_page_entry(relative, &sources)
            {
                let text = match (&own == target_rel, edge.type_only) {
                    (true, true) => continue,
                    (true, false) => format!(
                        "`{0}` is this page's Logic; a View takes only its type: `import type page from '{0}'`.",
                        edge.specifier
                    ),
                    (false, true) if !sources.contains_key(&own) => format!(
                        "`{}` is another page's Logic; this page has no Logic, so its Views type against none; pass what the component needs as props.",
                        edge.specifier
                    ),
                    (false, true) => format!(
                        "`{}` is another page's Logic; a View types only against its own page (`{}`). Pass what the component needs as props.",
                        edge.specifier,
                        slash(&own)
                    ),
                    (false, false) => message(side, &edge.specifier, Side::Logic),
                };
                let (line, column) = position(source, edge.offset);
                problems.push(format!("{}:{line}:{column}: {text}", slash(relative)));
                continue;
            }
            if same_page_dir(relative, target_rel) {
                // A neutral helper `.ts` in the same page directory that never pulled in the
                // opposite side may serve its sibling View or Logic.
                if is_page_neutral_helper(target_rel) && !inferred_sides.contains_key(target_rel) {
                    continue;
                }
            }

            let target_side = inferred_sides.get(target_rel).copied().or_else(|| {
                if is_page_neutral_helper(target_rel) {
                    // Across pages or from `components/`, an untainted `pages/<other>/*.ts`
                    // file is still that other page's Logic helper unless shared in `shared/`.
                    Some(Side::Logic)
                } else {
                    Side::of(target_rel)
                }
            });
            let Some(target_side) = target_side else {
                continue;
            };
            if side.reaches(target_side) {
                continue;
            }
            let (line, column) = position(source, edge.offset);
            problems.push(format!(
                "{}:{line}:{column}: {}",
                slash(relative),
                message(side, &edge.specifier, target_side)
            ));
        }
    }
    problems
}

/// `@lingxia/view` and its subpaths: the View's runtime, which Logic never bundles.
fn is_view_package(specifier: &str) -> bool {
    specifier == "@lingxia/view" || specifier.starts_with("@lingxia/view/")
}

/// Resolves a relative or aliased module specifier to an existing source path when present on disk,
/// else its lexical path (so tests that omit target files still classify directory-fenced paths).
fn resolve_import(
    root: &Path,
    importer: &Path,
    specifier: &str,
    aliases: &Aliases,
) -> Option<PathBuf> {
    if specifier.starts_with('.') {
        let raw = lexical(&importer.parent().unwrap_or(root).join(specifier));
        return Some(resolve_candidate(&raw));
    }
    let candidates = aliases.targets(specifier);
    if candidates.is_empty() {
        return None;
    }
    for candidate in &candidates {
        if let Some(existing) = find_existing(candidate) {
            return Some(existing);
        }
    }
    Some(resolve_candidate(&candidates[0]))
}

fn find_existing(base: &Path) -> Option<PathBuf> {
    if base.is_file() {
        return Some(base.to_path_buf());
    }
    // Strip `.js` / `.jsx` TS ESM specifier extensions before probing `.ts` / `.tsx`.
    let stem = match base.extension().and_then(|e| e.to_str()) {
        Some("js") => Some(base.with_extension("")),
        Some("jsx") => Some(base.with_extension("")),
        _ => None,
    };
    let roots: Vec<&Path> = match stem.as_deref() {
        Some(stripped) => vec![stripped, base],
        None => vec![base],
    };
    for candidate_root in roots {
        for ext in ["ts", "tsx"] {
            let mut with_ext = candidate_root.as_os_str().to_os_string();
            with_ext.push(".");
            with_ext.push(ext);
            let path = PathBuf::from(with_ext);
            if path.is_file() {
                return Some(path);
            }
        }
        for index in ["index.ts", "index.tsx"] {
            let path = candidate_root.join(index);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

fn resolve_candidate(base: &Path) -> PathBuf {
    find_existing(base).unwrap_or_else(|| base.to_path_buf())
}

/// The root tsconfig's `paths`, which a View can use to reach Logic as easily as `../logic`.
struct Aliases {
    base: PathBuf,
    paths: Vec<(String, Vec<String>)>,
}

impl Aliases {
    fn read(root: &Path) -> Self {
        let options = fs::read_to_string(root.join("tsconfig.json"))
            .ok()
            .and_then(|source| json5::from_str::<serde_json::Value>(&source).ok())
            .and_then(|config| config.get("compilerOptions").cloned())
            .unwrap_or_default();
        let base = options
            .get("baseUrl")
            .and_then(serde_json::Value::as_str)
            .map_or_else(|| root.to_path_buf(), |base| lexical(&root.join(base)));
        let paths = options
            .get("paths")
            .and_then(serde_json::Value::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(alias, targets)| {
                let list: Vec<String> = targets
                    .as_array()?
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect();
                (!list.is_empty()).then(|| (alias.clone(), list))
            })
            .collect();
        Self { base, paths }
    }

    fn targets(&self, specifier: &str) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for (alias, targets) in &self.paths {
            let rest = match alias.split_once('*') {
                Some((prefix, suffix)) => match specifier
                    .strip_prefix(prefix)
                    .and_then(|s| s.strip_suffix(suffix))
                {
                    Some(matched) => matched.to_string(),
                    None => continue,
                },
                None if specifier == alias => String::new(),
                None => continue,
            };
            for target in targets {
                out.push(lexical(&self.base.join(target.replacen('*', &rest, 1))));
            }
        }
        out
    }
}

fn message(side: Side, specifier: &str, target: Side) -> String {
    match (side, target) {
        (Side::View, _) => format!(
            "`{specifier}` is only available in Logic. Move what the View needs into shared/ (types and pure functions)."
        ),
        (Side::Logic, _) => format!(
            "`{specifier}` is only available in the View. Move what Logic needs into shared/ (types and pure functions)."
        ),
        (Side::Shared, Side::Logic) => format!(
            "`{specifier}` is only available in Logic; shared/ is imported by both sides, so it imports only shared/."
        ),
        (Side::Shared, _) => format!(
            "`{specifier}` is only available in the View; shared/ is imported by both sides, so it imports only shared/."
        ),
    }
}

fn collect(path: &Path, files: &mut Vec<PathBuf>) {
    if path.is_file() {
        if path
            .extension()
            .is_some_and(|ext| ext == "ts" || ext == "tsx")
            && !path.to_string_lossy().ends_with(".d.ts")
        {
            files.push(path.to_path_buf());
        }
        return;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name == "node_modules" || name.starts_with('.'))
        {
            continue;
        }
        collect(&path, files);
    }
}

#[derive(Default)]
struct SpecifierCollector {
    found: Vec<(u32, String, bool)>,
    seen_offsets: BTreeSet<u32>,
}

impl SpecifierCollector {
    fn push(&mut self, offset: u32, specifier: &str, type_only: bool) {
        if self.seen_offsets.insert(offset) {
            self.found.push((offset, specifier.to_string(), type_only));
        }
    }
}

impl<'a> Visit<'a> for SpecifierCollector {
    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        let all_named_types = it.specifiers.as_ref().is_some_and(|specs| {
            !specs.is_empty()
                && specs.iter().all(|spec| {
                    matches!(
                        spec,
                        ImportDeclarationSpecifier::ImportSpecifier(named)
                            if named.import_kind.is_type()
                    )
                })
        });
        let type_only = it.import_kind.is_type() || all_named_types;
        if let Some(specifier) = it.source.value.as_str() {
            self.push(it.source.span.start, specifier, type_only);
        }
        walk::walk_import_declaration(self, it);
    }

    fn visit_export_from_declaration(&mut self, it: &ExportFromDeclaration<'a>) {
        let all_specs_types = !it.specifiers.is_empty()
            && it.specifiers.iter().all(|spec| spec.export_kind.is_type());
        let type_only = it.export_kind.is_type() || all_specs_types;
        if let Some(specifier) = it.source.value.as_str() {
            self.push(it.source.span.start, specifier, type_only);
        }
        walk::walk_export_from_declaration(self, it);
    }

    fn visit_export_all_declaration(&mut self, it: &ExportAllDeclaration<'a>) {
        if let Some(specifier) = it.source.value.as_str() {
            self.push(it.source.span.start, specifier, it.export_kind.is_type());
        }
        walk::walk_export_all_declaration(self, it);
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        if let Expression::StringLiteral(literal) = &it.source
            && let Some(specifier) = literal.value.as_str()
        {
            self.push(literal.span.start, specifier, false);
        }
        walk::walk_import_expression(self, it);
    }
}

/// Every static or dynamic import/re-export specifier with its offset and whether it is type-only.
fn specifiers(file: &Path, source: &str) -> Vec<(u32, String, bool)> {
    let allocator = Allocator::default();
    let Ok(source_type) = SourceType::from_path(file) else {
        return Vec::new();
    };
    let parsed = Parser::new(&allocator, source, source_type).parse();
    let mut collector = SpecifierCollector::default();
    collector.visit_program(&parsed.program);
    collector.found
}

fn position(source: &str, offset: u32) -> (usize, usize) {
    let before = &source[..(offset as usize).min(source.len())];
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .map_or(0, |last| last.chars().count())
        + 1;
    (line, column)
}

fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

fn slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
        let temp = tempfile::tempdir().unwrap();
        for (path, source) in files {
            let path = temp.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, source).unwrap();
        }
        temp
    }

    #[test]
    fn logic_and_shared_never_run_the_view_package() {
        let temp = project(&[
            (
                "pages/home/index.ts",
                "import { cx } from '@lingxia/view';\nimport type { ReadonlyData } from '@lingxia/view';\nimport { label } from './label';",
            ),
            (
                "pages/home/label.ts",
                "import { t } from '@lingxia/view';\nexport const label = t;",
            ),
            (
                "pages/home/index.tsx",
                "import { useLocal } from '@lingxia/view';",
            ),
            ("shared/util.ts", "export * from '@lingxia/view/theme';"),
            ("components/Row.tsx", "import { cx } from '@lingxia/view';"),
        ]);
        let mut errors = problems(temp.path());
        errors.sort();
        assert_eq!(
            errors,
            vec![
                "pages/home/index.ts:1:20: `@lingxia/view` is only available in the View. Move what Logic needs into shared/ (types and pure functions).".to_string(),
                "pages/home/index.ts:3:23: `./label` is only available in the View. Move what Logic needs into shared/ (types and pure functions).".to_string(),
                "shared/util.ts:1:15: `@lingxia/view/theme` is only available in the View; shared/ is imported by both sides, so it imports only shared/.".to_string(),
            ]
        );
    }

    #[test]
    fn webview_page_styles_belong_to_the_view() {
        let temp = project(&[
            ("pages/home/index.tsx", "import './home.css';"),
            ("pages/home/home.css", ".home { display: flex; }"),
        ]);
        assert!(problems(temp.path()).is_empty());
        fs::write(
            temp.path().join("pages/home/index.ts"),
            "import './home.css';",
        )
        .unwrap();
        let errors = problems(temp.path());
        assert_eq!(errors.len(), 1);
        assert!(errors[0].starts_with("pages/home/index.ts:"));
    }

    #[test]
    fn each_side_reaches_its_own_directory_and_shared() {
        let temp = project(&[
            (
                "logic/api.ts",
                "import type { Order } from '../shared/order';\n",
            ),
            ("shared/order.ts", "export interface Order { id: string }\n"),
            (
                "components/Card.tsx",
                "import { format } from '../shared/order';\n",
            ),
            (
                "pages/home/index.tsx",
                "import { Card } from '../../components/Card';\nimport type { View } from './$types';\nimport type page from './index.ts';\nimport { draw } from './helper';\n",
            ),
            ("pages/home/helper.ts", "export const draw = () => 1;\n"),
            (
                "pages/home/index.ts",
                "import { load } from '../../logic/api';\n",
            ),
            ("lxapp.ts", "import { load } from './logic/api';\n"),
        ]);
        assert!(
            problems(temp.path()).is_empty(),
            "{:?}",
            problems(temp.path())
        );
    }

    #[test]
    fn a_crossing_names_the_file_and_where_it_belongs() {
        let temp = project(&[
            ("logic/api.ts", "export const load = () => 1;\n"),
            ("components/Card.tsx", "export const Card = () => null;\n"),
            (
                "pages/home/index.tsx",
                "import { h } from '@lingxia/view';\nimport type { Api } from '../../logic/api';\n",
            ),
            (
                "pages/home/index.ts",
                "export { Card } from '../../components/Card';\n",
            ),
            ("shared/util.ts", "import { load } from '../logic/api';\n"),
        ]);
        assert_eq!(
            problems(temp.path()),
            [
                "pages/home/index.ts:1:22: `../../components/Card` is only available in the View. Move what Logic needs into shared/ (types and pure functions).",
                "pages/home/index.tsx:2:26: `../../logic/api` is only available in Logic. Move what the View needs into shared/ (types and pure functions).",
                "shared/util.ts:1:22: `../logic/api` is only available in Logic; shared/ is imported by both sides, so it imports only shared/.",
            ]
        );
    }

    #[test]
    fn page_value_imports_cross_page_leaks_and_dynamic_imports_are_fenced() {
        let temp = project(&[
            ("logic/secret.ts", "export const secret = 1;\n"),
            (
                "services/bridge.ts",
                "import { secret } from '../logic/secret';\nexport const s = secret;\n",
            ),
            ("pages/other/index.ts", "export const otherLogic = 1;\n"),
            ("pages/other/helper.ts", "export const otherHelper = 1;\n"),
            ("pages/home/index.ts", "export default { ok: true };\n"),
            (
                "pages/home/index.tsx",
                "import page from './index';\nimport { otherHelper } from '../other/helper';\nconst lazy = () => import('../../logic/secret');\nimport { s } from '../../services/bridge';\n",
            ),
            (
                "shared/leak.ts",
                "import { otherHelper } from '../pages/other/helper';\nexport const x = otherHelper;\n",
            ),
        ]);
        assert_eq!(
            problems(temp.path()),
            [
                "pages/home/index.tsx:1:18: `./index` is this page's Logic; a View takes only its type: `import type page from './index'`.",
                "pages/home/index.tsx:2:29: `../other/helper` is only available in Logic. Move what the View needs into shared/ (types and pure functions).",
                "pages/home/index.tsx:3:27: `../../logic/secret` is only available in Logic. Move what the View needs into shared/ (types and pure functions).",
                "pages/home/index.tsx:4:19: `../../services/bridge` is only available in Logic. Move what the View needs into shared/ (types and pure functions).",
                "shared/leak.ts:1:29: `../pages/other/helper` is only available in Logic; shared/ is imported by both sides, so it imports only shared/.",
            ]
        );
    }

    #[test]
    fn a_view_in_a_page_subfolder_types_against_its_own_page_only() {
        let temp = project(&[
            ("pages/chat/index.ts", "export default { ok: true };\n"),
            ("pages/chat/index.tsx", "import type page from './index';\n"),
            (
                "pages/chat/parts/list.tsx",
                "import type page from '../index';\n",
            ),
            (
                "pages/chat/parts/deep/row.tsx",
                "import type page from '../../index.ts';\n",
            ),
            (
                "pages/chat/parts/value.tsx",
                "import page from '../index';\n",
            ),
            (
                "pages/chat/settings/index.ts",
                "export default { ok: true };\n",
            ),
            (
                "pages/chat/settings/form.tsx",
                "import type page from '../index';\n",
            ),
            ("pages/other/index.ts", "export default { ok: true };\n"),
            (
                "pages/chat/parts/cross.tsx",
                "import type other from '../../other/index';\n",
            ),
            // A page with no Logic of its own is still a page: its parent's entry is not its own.
            (
                "pages/chat/about/index.tsx",
                "import type page from '../index';\n",
            ),
            (
                "pages/chat/about/card.tsx",
                "import type page from '../index';\n",
            ),
        ]);
        assert_eq!(
            problems(temp.path()),
            [
                "pages/chat/about/card.tsx:1:23: `../index` is another page's Logic; this page has no Logic, so its Views type against none; pass what the component needs as props.",
                "pages/chat/about/index.tsx:1:23: `../index` is another page's Logic; this page has no Logic, so its Views type against none; pass what the component needs as props.",
                "pages/chat/parts/cross.tsx:1:24: `../../other/index` is another page's Logic; a View types only against its own page (`pages/chat/index.ts`). Pass what the component needs as props.",
                "pages/chat/parts/value.tsx:1:18: `../index` is this page's Logic; a View takes only its type: `import type page from '../index'`.",
                "pages/chat/settings/form.tsx:1:23: `../index` is another page's Logic; a View types only against its own page (`pages/chat/settings/index.ts`). Pass what the component needs as props.",
            ]
        );
    }

    #[test]
    fn an_alias_crosses_like_a_relative_path_including_fallback_targets() {
        let temp = project(&[
            (
                "tsconfig.json",
                r#"{ "compilerOptions": { "paths": { "@/*": ["./missing/*", "./*"], "@store": ["./logic/store.ts"] } } }"#,
            ),
            ("logic/store.ts", "export const store = 1;\n"),
            ("shared/order.ts", "export interface Order { id: string }\n"),
            (
                "pages/home/index.tsx",
                "import { store } from '@/logic/store';\nimport { store as again } from '@store';\nimport type { Order } from '@/shared/order';\nimport { h } from '@lingxia/view';\n",
            ),
        ]);
        assert_eq!(
            problems(temp.path()),
            [
                "pages/home/index.tsx:1:23: `@/logic/store` is only available in Logic. Move what the View needs into shared/ (types and pure functions).",
                "pages/home/index.tsx:2:32: `@store` is only available in Logic. Move what the View needs into shared/ (types and pure functions).",
            ]
        );
    }
}
