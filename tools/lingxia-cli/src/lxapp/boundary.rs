//! Which side of an lxapp a source directory belongs to: `logic/` is Logic's, `components/`
//! the View's, and `shared/` both sides', so it imports neither.
//!
//! The type check alone misses a crossing: the View reads a Logic module through its
//! declarations and type-checks, and the module's code then ships in the wrong bundle.

use oxc_allocator::Allocator;
use oxc_ast::ast::Statement;
use oxc_parser::Parser;
use oxc_span::SourceType;
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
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
            // A page's Logic is its `.ts`; a WebView page's `entry.ts` is View code.
            "pages" if tsx => Some(Self::View),
            "pages" if relative.file_name().is_some_and(|name| name == "entry.ts") => None,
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

/// One problem per import that crosses sides, as `file:line:col: message`.
pub(crate) fn problems(root: &Path) -> Vec<String> {
    let aliases = Aliases::read(root);
    let mut files = Vec::new();
    for top in [
        "lxapp.ts",
        "lxplugin.ts",
        "logic",
        "pages",
        "shared",
        "components",
    ] {
        collect(&root.join(top), &mut files);
    }
    files.sort();
    let mut problems = Vec::new();
    for file in files {
        let Ok(relative) = file.strip_prefix(root) else {
            continue;
        };
        let Some(side) = Side::of(relative) else {
            continue;
        };
        let Ok(source) = fs::read_to_string(&file) else {
            continue;
        };
        for (offset, specifier) in specifiers(&file, &source) {
            // An alias crosses as surely as a relative path does.
            let target = if specifier.starts_with('.') {
                lexical(&file.parent().unwrap_or(root).join(&specifier))
            } else if let Some(target) = aliases.target(&specifier) {
                target
            } else {
                continue;
            };
            let Ok(target_relative) = target.strip_prefix(root) else {
                continue;
            };
            // Only the three directories are fenced; a page's own files decide nothing.
            if target_relative.starts_with("pages") {
                continue;
            }
            let Some(target_side) = Side::of(target_relative) else {
                continue;
            };
            if side.reaches(target_side) {
                continue;
            }
            let (line, column) = position(&source, offset);
            problems.push(format!(
                "{}:{line}:{column}: {}",
                slash(relative),
                message(side, &specifier, target_side)
            ));
        }
    }
    problems
}

/// The root tsconfig's `paths`, which a View can use to reach Logic as easily as `../logic`.
struct Aliases {
    base: PathBuf,
    paths: Vec<(String, String)>,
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
                let target = targets.as_array()?.first()?.as_str()?;
                Some((alias.clone(), target.to_string()))
            })
            .collect();
        Self { base, paths }
    }

    fn target(&self, specifier: &str) -> Option<PathBuf> {
        self.paths.iter().find_map(|(alias, target)| {
            let rest = match alias.split_once('*') {
                Some((prefix, suffix)) => specifier
                    .strip_prefix(prefix)?
                    .strip_suffix(suffix)?
                    .to_string(),
                None if specifier == alias => String::new(),
                None => return None,
            };
            Some(lexical(&self.base.join(target.replacen('*', &rest, 1))))
        })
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
        if path.file_name().is_some_and(|name| name == "node_modules") {
            continue;
        }
        collect(&path, files);
    }
}

/// Every `import … from` / `export … from` specifier with its offset, type-only ones included.
fn specifiers(file: &Path, source: &str) -> Vec<(u32, String)> {
    let allocator = Allocator::default();
    let Ok(source_type) = SourceType::from_path(file) else {
        return Vec::new();
    };
    let parsed = Parser::new(&allocator, source, source_type).parse();
    parsed
        .program
        .body
        .iter()
        .filter_map(|statement| match statement {
            Statement::ImportDeclaration(declaration) => Some(&declaration.source),
            Statement::ExportFromDeclaration(declaration) => Some(&declaration.source),
            Statement::ExportAllDeclaration(declaration) => Some(&declaration.source),
            _ => None,
        })
        .map(|literal| (literal.span.start, literal.value.to_string()))
        .collect()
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
                "import { Card } from '../../components/Card';\nimport type { View } from './$types';\n",
            ),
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
    fn an_alias_crosses_like_a_relative_path() {
        let temp = project(&[
            (
                "tsconfig.json",
                r#"{ "compilerOptions": { "paths": { "@/*": ["./*"], "@store": ["./logic/store.ts"] } } }"#,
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
