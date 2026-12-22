//! Whether an lxapp needs the WebView engine: its pages are WebView pages, or a GPU View
//! page, or a module it imports, shows a web page through `<webview>`, `useWebView` or a
//! kit's `WebView` component.

use super::renderer::{Renderer, lxapp_renderer, page_views, resolve_relative};
use anyhow::Result;
use oxc_allocator::Allocator;
use oxc_ast::ast::{
    CallExpression, ExportAllDeclaration, ExportFromDeclaration, Expression, ImportDeclaration,
    ImportDeclarationSpecifier, ImportExpression, JSXElementName, JSXOpeningElement,
    ModuleExportName,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::SourceType;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Why the lxapp at `root` needs WebView, or `None` when it does not. Only the sources its
/// pages reach through relative imports are read: a file no page imports is not built, and a
/// prebuilt package's compiled pages are not read.
pub(crate) fn webview_use(root: &Path) -> Result<Option<String>> {
    if lxapp_renderer(root)? == Renderer::Webview {
        return Ok(Some("its pages are WebView pages".to_string()));
    }
    let mut pending = page_views(root);
    // Logic can make a View page's embedded documents optional. Only exempt
    // that page: an unguarded page importing the same component still needs it.
    pending.retain(|view| {
        let logic = view.with_extension("ts");
        let logic = if logic.is_file() {
            logic
        } else {
            view.with_extension("js")
        };
        !scan(&logic).checks_webview
    });
    pending.reverse();
    let mut seen = BTreeSet::new();
    while let Some(path) = pending.pop() {
        if !seen.insert(path.clone()) {
            continue;
        }
        let scan = scan(&path);
        if let Some(line) = scan.line {
            let label = path.strip_prefix(root).unwrap_or(&path);
            return Ok(Some(format!(
                "{}:{line} shows a web page",
                label.to_string_lossy().replace('\\', "/")
            )));
        }
        let mut probed = BTreeSet::new();
        for specifier in scan.imports.iter().rev() {
            if let Some(target) = resolve_relative(&path, specifier, &mut probed)
                && !target.to_string_lossy().ends_with(".d.ts")
            {
                pending.push(normalize(&target));
            }
        }
    }
    Ok(None)
}

/// `path` without `.` and `..` components, so one file has one name.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    out
}

#[derive(Default)]
struct Scan {
    checks_webview: bool,
    /// The 1-based line of the file's first WebView use.
    line: Option<usize>,
    /// Its relative module specifiers, in source order.
    imports: Vec<String>,
}

fn scan(path: &Path) -> Scan {
    let Ok(source) = fs::read_to_string(path) else {
        return Scan::default();
    };
    let Ok(source_type) = SourceType::from_path(path) else {
        return Scan::default();
    };
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, &source, source_type).parse();
    let mut finder = Finder::default();
    finder.visit_program(&parsed.program);
    Scan {
        line: finder.offset.map(|offset| {
            source[..(offset as usize).min(source.len())]
                .matches('\n')
                .count()
                + 1
        }),
        checks_webview: finder.checks_webview,
        imports: finder.imports,
    }
}

#[derive(Default)]
struct Finder {
    checks_webview: bool,
    offset: Option<u32>,
    imports: Vec<String>,
}

impl Finder {
    fn found(&mut self, offset: u32) {
        self.offset.get_or_insert(offset);
    }

    fn import(&mut self, specifier: &str) {
        if specifier.starts_with("./") || specifier.starts_with("../") {
            self.imports.push(specifier.to_owned());
        }
    }
}

impl<'a> Visit<'a> for Finder {
    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        if let Expression::StaticMemberExpression(member) = &call.callee
            && let Expression::Identifier(object) = &member.object
            && object.name == "lx"
            && member.property.name == "supports"
            && call.arguments.len() == 1
            && let Some(Expression::StringLiteral(key)) = call.arguments[0].as_expression()
            && key.value == "webview"
        {
            self.checks_webview = true;
        }
        walk::walk_call_expression(self, call);
    }

    fn visit_jsx_opening_element(&mut self, it: &JSXOpeningElement<'a>) {
        if let JSXElementName::Identifier(name) = &it.name
            && name.name == "webview"
        {
            self.found(it.span.start);
        }
        walk::walk_jsx_opening_element(self, it);
    }

    fn visit_export_from_declaration(&mut self, it: &ExportFromDeclaration<'a>) {
        if !it.export_kind.is_type()
            && let Some(specifier) = it.source.value.as_str()
        {
            self.import(specifier);
        }
        walk::walk_export_from_declaration(self, it);
    }

    fn visit_export_all_declaration(&mut self, it: &ExportAllDeclaration<'a>) {
        if !it.export_kind.is_type()
            && let Some(specifier) = it.source.value.as_str()
        {
            self.import(specifier);
        }
        walk::walk_export_all_declaration(self, it);
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        if let Expression::StringLiteral(literal) = &it.source
            && let Some(specifier) = literal.value.as_str()
        {
            self.import(specifier);
        }
        walk::walk_import_expression(self, it);
    }

    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        if let Some(from) = it.source.value.as_str() {
            if !it.import_kind.is_type() {
                self.import(from);
            }
            let bare = !from.starts_with('.') && !from.starts_with('/');
            if bare && !it.import_kind.is_type() {
                for specifier in it.specifiers.iter().flatten() {
                    let ImportDeclarationSpecifier::ImportSpecifier(specifier) = specifier else {
                        continue;
                    };
                    if specifier.import_kind.is_type() {
                        continue;
                    }
                    let imported = match &specifier.imported {
                        ModuleExportName::IdentifierName(name) => name.name.as_str(),
                        ModuleExportName::IdentifierReference(name) => name.name.as_str(),
                        ModuleExportName::StringLiteral(literal) => {
                            literal.value.as_str().unwrap_or_default()
                        }
                    };
                    // `WebView` from `@lingxia/view` is the handle's type; a kit exports a component.
                    let shows = imported == "useWebView"
                        || (imported == "WebView" && from != "@lingxia/view");
                    if shows {
                        self.found(specifier.span.start);
                    }
                }
            }
        }
        walk::walk_import_declaration(self, it);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lxapp(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = dir.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    const MANIFEST: (&str, &str) = (
        "lxapp.json",
        r#"{"appId":"demo","pages":[{"name":"home","path":"pages/home/index.tsx"}]}"#,
    );

    #[test]
    fn a_webview_lxapp_needs_webview() {
        let dir = lxapp(&[
            MANIFEST,
            ("pages/home/index.ts", "lx.supports('webview')"),
            (
                "pages/home/index.tsx",
                "export default function Page() { return <div/>; }",
            ),
        ]);
        assert_eq!(
            webview_use(dir.path()).unwrap().as_deref(),
            Some("its pages are WebView pages")
        );
    }

    #[test]
    fn optional_embeds_are_scoped_to_the_page_that_checks_support() {
        let dir = lxapp(&[
            MANIFEST,
            (
                "pages/home/index.tsx",
                "export function render() { return <webview/>; }",
            ),
            (
                "pages/home/index.ts",
                "const canShow = lx.supports('webview');",
            ),
        ]);
        assert_eq!(webview_use(dir.path()).unwrap(), None);
        fs::write(
            dir.path().join("pages/home/index.ts"),
            "// lx.supports('webview')",
        )
        .unwrap();
        assert!(webview_use(dir.path()).unwrap().is_some());
    }

    #[test]
    fn a_check_on_one_page_does_not_exempt_a_shared_embed_on_another() {
        let dir = lxapp(&[
            (
                "lxapp.json",
                r#"{"appId":"demo","pages":[{"name":"home","path":"home.tsx"},{"name":"other","path":"other.tsx"}]}"#,
            ),
            ("home.ts", "lx.supports('webview')"),
            (
                "home.tsx",
                "import './card'; export function render() { return <page/>; }",
            ),
            (
                "other.tsx",
                "import './card'; export function render() { return <page/>; }",
            ),
            ("card.tsx", "export const Card = () => <webview/>;"),
        ]);
        assert!(webview_use(dir.path()).unwrap().is_some());
    }

    #[test]
    fn a_gpu_lxapp_without_web_content_does_not() {
        let dir = lxapp(&[
            MANIFEST,
            (
                "pages/home/index.tsx",
                "import type { WebView } from '@lingxia/view';\n// <webview> in a comment\nexport function render() { return <page><text>webview</text></page>; }",
            ),
            // Built output and dependencies are not the lxapp's sources.
            ("dist/pages/home/index.js", "h('webview', {});"),
            (
                "node_modules/kit/index.tsx",
                "export const A = () => <webview/>;",
            ),
        ]);
        assert_eq!(webview_use(dir.path()).unwrap(), None);
    }

    #[test]
    fn each_gpu_form_of_a_web_page_is_found_with_its_line() {
        for (source, line) in [
            (
                "export function render() {\n  return <page><webview src=\"https://a.b\" aria-label=\"A\"/></page>;\n}",
                2,
            ),
            (
                "import { useWebView } from '@lingxia/view';\nexport function render() { return <page/>; }",
                1,
            ),
            (
                "\nimport { Button, WebView } from '@liulidesign/core';\nexport function render() { return <page/>; }",
                2,
            ),
        ] {
            let dir = lxapp(&[MANIFEST, ("pages/home/index.tsx", source)]);
            assert_eq!(
                webview_use(dir.path()).unwrap(),
                Some(format!("pages/home/index.tsx:{line} shows a web page")),
                "{source}"
            );
        }
    }

    #[test]
    fn only_modules_a_page_imports_count() {
        let page = "import { Card } from '../../shared/card';\nexport function render() { return <page><Card/></page>; }";
        let card = "export * from './inner';";
        let inner = "export const Card = () => (\n  <webview src=\"https://a.b\"/>\n);";
        let dir = lxapp(&[
            MANIFEST,
            ("pages/home/index.tsx", page),
            ("shared/card.ts", card),
            ("shared/inner.tsx", inner),
        ]);
        assert_eq!(
            webview_use(dir.path()).unwrap(),
            Some("shared/inner.tsx:2 shows a web page".to_string())
        );

        // The same use in a file no page imports, such as an unlisted page or a demo, is not built.
        let dir = lxapp(&[
            MANIFEST,
            (
                "pages/home/index.tsx",
                "export function render() { return <page/>; }",
            ),
            ("pages/old/index.tsx", inner),
            ("shared/inner.tsx", inner),
        ]);
        assert_eq!(webview_use(dir.path()).unwrap(), None);
    }
}
