//! What an lxapp needs of a host that can leave it out. The WebView engine: its pages are
//! WebView pages, or a GPU View page, or a module it imports, shows a web page through
//! `<webview>`, `useWebView` or a kit's `WebView` component. The GPU renderer: a page draws with
//! WebGPU or plays a video.

use super::renderer::{Renderer, lxapp_renderer, page_views, resolve_relative};
use anyhow::Result;
use oxc_allocator::Allocator;
use oxc_ast::ast::{
    CallExpression, ExportAllDeclaration, ExportFromDeclaration, Expression, ImportDeclaration,
    ImportDeclarationSpecifier, ImportExpression, JSXAttributeItem, JSXAttributeName,
    JSXAttributeValue, JSXElementName, JSXOpeningElement, ModuleExportName, StaticMemberExpression,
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
    let mut place = None;
    walk_sources(pending, |path, scan| {
        place = scan.webview.map(|line| label(root, path, line));
        place.is_some()
    });
    Ok(place.map(|place| format!("{place} shows a web page")))
}

/// The first `file:line` of each use of what a host without the GPU renderer cannot show.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct GpuUse {
    /// A `<canvas context="webgpu">`, or code reading `navigator.gpu`.
    pub webgpu: Option<String>,
    /// A `<video>`, or a kit's `VideoPlayer`.
    pub video: Option<String>,
    /// A `page.videoStream()`, which a `<video>` plays.
    pub video_stream: Option<String>,
}

/// What the lxapp at `root` uses of the GPU renderer, read from its pages' View and Logic files
/// as in [`webview_use`]. A WebView page's `<video>` and `<canvas>` are the engine's own.
pub(crate) fn gpu_use(root: &Path) -> GpuUse {
    if !matches!(lxapp_renderer(root), Ok(Renderer::Gpu)) {
        return GpuUse::default();
    }
    let mut pending = Vec::new();
    for view in page_views(root) {
        let logic = ["ts", "js"].map(|ext| view.with_extension(ext));
        pending.push(view);
        pending.extend(logic.into_iter().find(|path| path.is_file()));
    }
    let mut found = GpuUse::default();
    walk_sources(pending, |path, scan| {
        for (place, line) in [
            (&mut found.webgpu, scan.webgpu),
            (&mut found.video, scan.video),
            (&mut found.video_stream, scan.video_stream),
        ] {
            if place.is_none() {
                *place = line.map(|line| label(root, path, line));
            }
        }
        false
    });
    found
}

fn label(root: &Path, path: &Path, line: usize) -> String {
    let path = path.strip_prefix(root).unwrap_or(path);
    format!("{}:{line}", path.to_string_lossy().replace('\\', "/"))
}

/// Hands `each` the `pending` files and every source they reach through relative imports, in
/// import order, until it returns true.
fn walk_sources(mut pending: Vec<PathBuf>, mut each: impl FnMut(&Path, &Scan) -> bool) {
    pending.reverse();
    let mut seen = BTreeSet::new();
    while let Some(path) = pending.pop() {
        if !seen.insert(path.clone()) {
            continue;
        }
        let scan = scan(&path);
        if each(&path, &scan) {
            return;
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
    /// The 1-based line of the file's first WebView use, and of the others below.
    webview: Option<usize>,
    webgpu: Option<usize>,
    video: Option<usize>,
    video_stream: Option<usize>,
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
    let line = |offset: Option<u32>| {
        offset.map(|offset| {
            source[..(offset as usize).min(source.len())]
                .matches('\n')
                .count()
                + 1
        })
    };
    Scan {
        webview: line(finder.webview),
        webgpu: line(finder.webgpu),
        video: line(finder.video),
        video_stream: line(finder.video_stream),
        checks_webview: finder.checks_webview,
        imports: finder.imports,
    }
}

#[derive(Default)]
struct Finder {
    checks_webview: bool,
    webview: Option<u32>,
    webgpu: Option<u32>,
    video: Option<u32>,
    video_stream: Option<u32>,
    imports: Vec<String>,
}

impl Finder {
    fn import(&mut self, specifier: &str) {
        if specifier.starts_with("./") || specifier.starts_with("../") {
            self.imports.push(specifier.to_owned());
        }
    }
}

/// `context="webgpu"` or `context={'webgpu'}`.
fn is_webgpu_context(item: &JSXAttributeItem<'_>) -> bool {
    let JSXAttributeItem::Attribute(attribute) = item else {
        return false;
    };
    let value = match &attribute.value {
        Some(JSXAttributeValue::StringLiteral(text)) => text.value.as_str(),
        Some(JSXAttributeValue::ExpressionContainer(container)) => {
            match container.expression.as_expression() {
                Some(Expression::StringLiteral(text)) => text.value.as_str(),
                _ => None,
            }
        }
        _ => None,
    };
    matches!(&attribute.name, JSXAttributeName::Identifier(name) if name.name == "context")
        && value == Some("webgpu")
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
        if let Expression::StaticMemberExpression(member) = &call.callee
            && member.property.name == "videoStream"
        {
            self.video_stream.get_or_insert(call.span.start);
        }
        walk::walk_call_expression(self, call);
    }

    fn visit_static_member_expression(&mut self, it: &StaticMemberExpression<'a>) {
        if it.property.name == "gpu"
            && matches!(&it.object, Expression::Identifier(object) if object.name == "navigator")
        {
            self.webgpu.get_or_insert(it.span.start);
        }
        walk::walk_static_member_expression(self, it);
    }

    fn visit_jsx_opening_element(&mut self, it: &JSXOpeningElement<'a>) {
        if let JSXElementName::Identifier(name) = &it.name {
            let found = match name.name.as_str() {
                "webview" => Some(&mut self.webview),
                "video" => Some(&mut self.video),
                "canvas" if it.attributes.iter().any(is_webgpu_context) => Some(&mut self.webgpu),
                _ => None,
            };
            if let Some(found) = found {
                found.get_or_insert(it.span.start);
            }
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
            // `import { type Props }` is gone from the built page, and what it names with it.
            let mut names = it.specifiers.iter().flatten().peekable();
            let only_types = names.peek().is_some()
                && names.all(|name| {
                    matches!(name, ImportDeclarationSpecifier::ImportSpecifier(name)
                        if name.import_kind.is_type())
                });
            if !it.import_kind.is_type() && !only_types {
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
                        self.webview.get_or_insert(specifier.span.start);
                    }
                    if imported == "useVideo" || imported == "VideoPlayer" {
                        self.video.get_or_insert(specifier.span.start);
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
    fn the_pages_of_a_source_lxapp_are_discovered() {
        let dir = lxapp(&[
            ("lxapp.json", r#"{"appId":"demo"}"#),
            (
                "pages/home/index.tsx",
                "export function render() {\n  return <page><canvas context=\"webgpu\"/></page>;\n}",
            ),
        ]);
        let used = gpu_use(dir.path());
        assert_eq!(used.webgpu.as_deref(), Some("pages/home/index.tsx:2"));
    }

    #[test]
    fn a_page_shows_nothing_of_a_module_it_takes_only_types_from() {
        let uses = |import: &str| {
            let page = format!("{import}\nexport function render() {{ return <page/>; }}");
            let dir = lxapp(&[
                ("lxapp.json", r#"{"appId":"demo"}"#),
                ("pages/home/index.tsx", &page),
                (
                    "shared/card.tsx",
                    "export type Props = {};\nexport function Card() { return <webview src=\"https://a.example\"/>; }",
                ),
            ]);
            webview_use(dir.path()).unwrap().is_some()
        };
        assert!(!uses("import { type Props } from '../../shared/card';"));
        assert!(!uses("import type { Props } from '../../shared/card';"));
        assert!(uses(
            "import { Card, type Props } from '../../shared/card';"
        ));
        assert!(uses("import '../../shared/card';"));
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

    #[test]
    fn what_needs_the_gpu_renderer_is_found_in_view_and_logic() {
        let dir = lxapp(&[
            MANIFEST,
            (
                "pages/home/index.tsx",
                "import { Scene } from './scene';\nexport function render() { return <page><canvas context=\"2d\"/><Scene/></page>; }",
            ),
            (
                "pages/home/scene.tsx",
                "export const Scene = () => (\n  <canvas context={'webgpu'} aria-label=\"Scene\"/>\n);",
            ),
            ("pages/home/index.ts", "import { open } from './camera';"),
            (
                "pages/home/camera.ts",
                "export const open = (page) =>\n  page.videoStream({ provider: 'cam' });",
            ),
        ]);
        assert_eq!(
            gpu_use(dir.path()),
            GpuUse {
                webgpu: Some("pages/home/scene.tsx:2".to_string()),
                video: None,
                video_stream: Some("pages/home/camera.ts:2".to_string()),
            }
        );

        let dir = lxapp(&[
            MANIFEST,
            (
                "pages/home/index.tsx",
                "// context=\"webgpu\"\nexport function render() { return <page><canvas/><video src=\"a.mp4\"/></page>; }",
            ),
        ]);
        assert_eq!(
            gpu_use(dir.path()),
            GpuUse {
                video: Some("pages/home/index.tsx:2".to_string()),
                ..GpuUse::default()
            }
        );

        let dir = lxapp(&[
            MANIFEST,
            (
                "pages/home/index.tsx",
                "export default function Page() { return <video src=\"a.mp4\"/>; }",
            ),
        ]);
        assert_eq!(gpu_use(dir.path()), GpuUse::default(), "a WebView page");

        let dir = lxapp(&[
            MANIFEST,
            (
                "pages/home/index.tsx",
                "import { VideoPlayer } from 'liuli';\nimport { draw } from './draw';\nexport function render() { return <page><VideoPlayer src=\"a.mp4\"/></page>; }",
            ),
            (
                "pages/home/draw.ts",
                "export const draw = () => navigator.gpu.requestAdapter();",
            ),
        ]);
        assert_eq!(
            gpu_use(dir.path()),
            GpuUse {
                webgpu: Some("pages/home/draw.ts:1".to_string()),
                video: Some("pages/home/index.tsx:1".to_string()),
                video_stream: None,
            }
        );
    }
}
