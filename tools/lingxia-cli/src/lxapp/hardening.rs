use crate::lxapp::project::Project;
use anyhow::{Context, Result, anyhow, bail};
use oxc_allocator::Allocator;
use oxc_codegen::{Codegen, CodegenOptions};
use oxc_minifier::{
    CompressOptions, MangleOptions, MangleOptionsKeepNames, Minifier, MinifierOptions,
};
use oxc_parser::Parser;
use oxc_span::SourceType;
use oxc_transformer::ESTarget;
use serde::Serialize;
use sha2::Digest;
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const INTEGRITY_MANIFEST: &str = "lxapp.integrity.json";

pub(crate) fn harden_release_output(project: &Project) -> Result<()> {
    let view = crate::lxapp::view::read_view_build_config(&project.root)?;
    let preserve_view_js = view.plugins;
    harden_text_artifacts(project, preserve_view_js)?;
    audit_release_output(project)?;
    write_integrity_manifest(project)?;
    Ok(())
}

fn harden_javascript_source(path: &Path, source: &str, target: Option<ESTarget>) -> Result<String> {
    // A View script module ships as built: its completion value is an otherwise unused
    // function, and its checkpoints are counted in the manifest. It still has to parse.
    if source
        .lines()
        .next()
        .is_some_and(|line| line.starts_with(crate::lxapp::framework::VIEW_MODULE_HEADER))
    {
        let allocator = Allocator::default();
        parse_javascript(&allocator, path, source, SourceType::script())?;
        return Ok(source.to_owned());
    }
    let allocator = Allocator::default();
    minify_javascript_with_source_type(&allocator, path, source, source_type(path)?, target)
}

/// Oxc can undo the target a plugin View build chose, so that output
/// ships as built; it still has to parse.
fn check_javascript_source(path: &Path, source: &str) -> Result<()> {
    let allocator = Allocator::default();
    parse_javascript(&allocator, path, source, source_type(path)?).map(drop)
}

fn source_type(path: &Path) -> Result<SourceType> {
    SourceType::from_path(path)
        .map_err(|_| anyhow!("Unsupported JavaScript release artifact {}", path.display()))
}

pub(crate) fn harden_logic_bundle(source: &str) -> Result<String> {
    harden_script(source, None)
}

fn harden_script(source: &str, target: Option<ESTarget>) -> Result<String> {
    let allocator = Allocator::default();
    minify_javascript_with_source_type(
        &allocator,
        Path::new("script.js"),
        source,
        SourceType::script(),
        target,
    )
}

fn parse_javascript<'a>(
    allocator: &'a Allocator,
    path: &Path,
    source: &'a str,
    source_type: SourceType,
) -> Result<oxc_ast::ast::Program<'a>> {
    let parse_result = Parser::new(allocator, source, source_type).parse();
    if !parse_result.diagnostics.is_empty() {
        bail!(
            "Failed to parse release JavaScript artifact {}: {}",
            path.display(),
            format_diagnostics(&parse_result.diagnostics)
        );
    }
    Ok(parse_result.program)
}

/// What pages run as. The minifier otherwise writes newer syntax than they may use, `||=` for one.
const PAGE_TARGET: ESTarget = ESTarget::ES2020;

/// Compress passes at most. Dead code goes one layer of references per pass, and without a limit
/// of ours the minifier's debug build asserts past ten, so a deep unused chain in a bundle
/// would panic a debug CLI. At the limit it stops with what is left, as its release build does.
const COMPRESS_PASSES: u8 = 64;

fn minify_javascript_with_source_type<'a>(
    allocator: &'a Allocator,
    path: &Path,
    source: &'a str,
    source_type: SourceType,
    target: Option<ESTarget>,
) -> Result<String> {
    let mut program = parse_javascript(allocator, path, source, source_type)?;
    let minifier_return = Minifier::new(MinifierOptions {
        compress: Some(CompressOptions {
            drop_console: true,
            drop_debugger: true,
            max_iterations: Some(COMPRESS_PASSES),
            target: target.map(Into::into).unwrap_or_default(),
            ..CompressOptions::smallest()
        }),
        mangle: Some(MangleOptions {
            top_level: Some(true),
            keep_names: MangleOptionsKeepNames {
                function: false,
                class: false,
            },
            debug: false,
            ..MangleOptions::default()
        }),
        ..MinifierOptions::default()
    })
    .minify(allocator, &mut program);

    let output = Codegen::new()
        .with_options(CodegenOptions::minify())
        .with_scoping(minifier_return.scoping)
        .with_private_member_mappings(minifier_return.class_private_mappings)
        .build(&program)
        .code;
    Ok(output)
}

fn harden_text_artifacts(project: &Project, preserve_view_js: bool) -> Result<()> {
    // Logic runs in the native JS runtime and may have a custom entry path.
    let logic_path = project
        .logic_entry
        .as_ref()
        .map(|entry| project.output_dir.join(entry));
    for path in collect_files(&project.output_dir)? {
        match extension(&path).as_deref() {
            Some("js") | Some("mjs") | Some("cjs") => {
                let source = fs::read_to_string(&path)
                    .with_context(|| format!("Failed to read {}", path.display()))?;
                let is_logic = logic_path.as_ref() == Some(&path);
                if preserve_view_js && !is_logic {
                    check_javascript_source(&path, &source)?;
                    continue;
                }
                let hardened =
                    harden_javascript_source(&path, &source, (!is_logic).then_some(PAGE_TARGET))?;
                fs::write(&path, hardened)
                    .with_context(|| format!("Failed to write {}", path.display()))?;
            }
            Some("html") | Some("htm") => {
                let source = fs::read_to_string(&path)
                    .with_context(|| format!("Failed to read {}", path.display()))?;
                fs::write(&path, minify_html(&source, preserve_view_js))
                    .with_context(|| format!("Failed to write {}", path.display()))?;
            }
            Some("ts") | Some("tsx") => {
                let source = fs::read_to_string(&path)
                    .with_context(|| format!("Failed to read {}", path.display()))?;
                if is_html_document(&source) {
                    fs::write(&path, minify_html(&source, preserve_view_js))
                        .with_context(|| format!("Failed to write {}", path.display()))?;
                }
            }
            Some("css") => {
                let source = fs::read_to_string(&path)
                    .with_context(|| format!("Failed to read {}", path.display()))?;
                fs::write(&path, minify_css(&source))
                    .with_context(|| format!("Failed to write {}", path.display()))?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn audit_release_output(project: &Project) -> Result<()> {
    let mut violations = Vec::new();
    let project_root = project.root.to_string_lossy().replace('\\', "/");
    for path in collect_files(&project.output_dir)? {
        let rel = relative_path(&project.output_dir, &path);
        match extension(&path).as_deref() {
            Some("map") => {
                violations.push(format!("{rel}: sourcemap files are not allowed in release"));
                continue;
            }
            Some("ts") | Some("tsx") => {
                if project.kind == super::project::ProjectKind::LxPlugin
                    && (rel == "api.d.ts" || (rel.starts_with("_types/") && rel.ends_with(".d.ts")))
                {
                    continue;
                }
                let Ok(source) = fs::read_to_string(&path) else {
                    violations.push(format!("{rel}: source files are not allowed in release"));
                    continue;
                };
                if !is_html_document(&source) {
                    violations.push(format!("{rel}: source files are not allowed in release"));
                    continue;
                }
            }
            _ => {}
        }

        if matches!(extension(&path).as_deref(), Some("ts" | "tsx")) {
            if let Ok(source) = fs::read_to_string(&path) {
                audit_text_artifact(&rel, &source, &project_root, &mut violations);
            }
            continue;
        }

        if !is_text_artifact(&path) {
            continue;
        }
        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        audit_text_artifact(&rel, &source, &project_root, &mut violations);
    }

    if violations.is_empty() {
        Ok(())
    } else {
        bail!(
            "Release hardening audit failed:\n{}",
            violations
                .into_iter()
                .map(|item| format!("  - {item}"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    }
}

fn audit_text_artifact(rel: &str, source: &str, project_root: &str, violations: &mut Vec<String>) {
    for pattern in ["sourceMappingURL", "//# sourceMappingURL", "//#region"] {
        if source.contains(pattern) {
            violations.push(format!(
                "{rel}: contains forbidden release marker {pattern:?}"
            ));
        }
    }
    if !project_root.is_empty() && source.replace('\\', "/").contains(project_root) {
        violations.push(format!("{rel}: contains the project root path"));
    }
}

fn is_html_document(source: &str) -> bool {
    let trimmed = source.trim_start();
    let lower = trimmed
        .chars()
        .take(128)
        .collect::<String>()
        .to_ascii_lowercase();
    lower.starts_with("<!doctype html")
        || lower.starts_with("<html")
        || (lower.contains("<head") && lower.contains("<body"))
}

pub(crate) fn write_integrity_manifest(project: &Project) -> Result<()> {
    let mut files = Vec::new();
    for path in collect_files(&project.output_dir)? {
        let rel = relative_path(&project.output_dir, &path);
        if rel == INTEGRITY_MANIFEST {
            continue;
        }
        let bytes =
            fs::read(&path).with_context(|| format!("Failed to read {}", path.display()))?;
        files.push(IntegrityFile {
            path: rel,
            size: bytes.len() as u64,
            sha256: sha256_hex(&bytes),
        });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));

    let manifest = IntegrityManifest {
        version: 1,
        algorithm: "sha256",
        files,
    };
    let json = serde_json::to_string_pretty(&manifest)?;
    fs::write(project.output_dir.join(INTEGRITY_MANIFEST), json).with_context(|| {
        format!(
            "Failed to write {}",
            project.output_dir.join(INTEGRITY_MANIFEST).display()
        )
    })?;
    Ok(())
}

#[derive(Serialize)]
struct IntegrityManifest<'a> {
    version: u8,
    algorithm: &'a str,
    files: Vec<IntegrityFile>,
}

#[derive(Serialize)]
struct IntegrityFile {
    path: String,
    size: u64,
    sha256: String,
}

fn collect_files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    collect_files_inner(root, &mut files)?;
    files.sort();
    Ok(files)
}

fn collect_files_inner(path: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(path).with_context(|| format!("Failed to read {}", path.display()))? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            collect_files_inner(&path, files)?;
        } else if path.is_file() {
            files.push(path);
        }
    }
    Ok(())
}

fn is_text_artifact(path: &Path) -> bool {
    matches!(
        extension(path).as_deref(),
        Some("js" | "mjs" | "cjs" | "html" | "htm" | "css" | "json" | "txt" | "svg" | "xml")
    )
}

fn extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
}

fn relative_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// `<script>` and `<style>` bodies are not markup: the HTML pass below reads
/// `'` and `"` as attribute quotes and drops whitespace between tokens, which
/// joins two ASI-separated statements into one and silently kills the whole
/// element. Hand each body to the minifier for its own language, and never let
/// the markup scanner see it.
fn minify_html(source: &str, preserve_js: bool) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some((element, open_at)) = next_embedded_element(rest) {
        let Some(body_at) = rest[open_at..].find('>').map(|i| open_at + i + 1) else {
            break;
        };
        let close = format!("</{element}");
        let Some(close_at) = find_ascii_case_insensitive(&rest[body_at..], &close) else {
            break;
        };
        let close_at = body_at + close_at;
        out.push_str(&minify_markup(&rest[..body_at]));
        out.push_str(&minify_embedded_body(
            element,
            &rest[body_at..close_at],
            preserve_js,
        ));
        rest = &rest[close_at..];
    }
    out.push_str(&minify_markup(rest));
    out
}

/// The next `<script`/`<style` open tag, and where it starts.
fn next_embedded_element(source: &str) -> Option<(&'static str, usize)> {
    ["script", "style"]
        .into_iter()
        .filter_map(|element| {
            find_ascii_case_insensitive(source, &format!("<{element}")).map(|at| (element, at))
        })
        .min_by_key(|(_, at)| *at)
}

fn find_ascii_case_insensitive(haystack: &str, needle: &str) -> Option<usize> {
    let haystack = haystack.to_ascii_lowercase();
    haystack.find(&needle.to_ascii_lowercase())
}

/// A body the minifier for that language could not parse is kept verbatim:
/// shrinking a page is never worth breaking it.
fn minify_embedded_body(element: &str, body: &str, preserve_js: bool) -> String {
    if body.trim().is_empty() {
        return body.to_string();
    }
    match element {
        "style" => minify_css(body),
        _ if preserve_js => body.to_string(),
        _ => harden_script(body, Some(PAGE_TARGET)).unwrap_or_else(|_| body.to_string()),
    }
}

fn minify_markup(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut in_quote = None;
    let mut pending_space = false;
    for ch in source.chars() {
        if matches!(in_quote, Some(q) if q == ch) {
            in_quote = None;
            out.push(ch);
            pending_space = false;
            continue;
        }
        if in_quote.is_none() && matches!(ch, '"' | '\'') {
            in_quote = Some(ch);
            if pending_space && needs_space_before(out.chars().last(), Some(ch)) {
                out.push(' ');
            }
            out.push(ch);
            pending_space = false;
            continue;
        }
        if in_quote.is_none() && ch.is_whitespace() {
            pending_space = true;
            continue;
        }
        if pending_space && needs_space_before(out.chars().last(), Some(ch)) {
            out.push(' ');
        }
        out.push(ch);
        pending_space = false;
    }
    out
}

fn minify_css(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    let mut in_comment = false;
    let mut in_quote: Option<char> = None;
    let mut pending_space = false;
    while let Some(ch) = chars.next() {
        if in_comment {
            if ch == '*' && chars.peek() == Some(&'/') {
                chars.next();
                in_comment = false;
            }
            continue;
        }
        if let Some(quote) = in_quote {
            out.push(ch);
            if ch == quote {
                in_quote = None;
            }
            continue;
        }
        if ch == '/' && chars.peek() == Some(&'*') {
            chars.next();
            in_comment = true;
            continue;
        }
        if ch.is_whitespace() {
            pending_space = true;
            continue;
        }
        // Whitespace between tokens is semantic in CSS (descendant
        // combinators, calc() operators, multi-part shorthands); a collapsed
        // run is only droppable next to structural punctuation.
        const GLUE: &[char] = &['{', '}', ';', ','];
        if pending_space && !out.is_empty() && !out.ends_with(GLUE) && !GLUE.contains(&ch) {
            out.push(' ');
        }
        if matches!(ch, '"' | '\'') {
            in_quote = Some(ch);
        }
        out.push(ch);
        pending_space = false;
    }
    out
}

/// Whether a collapsed whitespace run must survive HTML minification.
/// Dropping is only safe next to markup structure; between two token
/// characters it is semantic — embedded `<style>` descendant combinators
/// and calc() operators, and the boundary after a quoted attribute value
/// (`<meta name="a" content="b">`).
fn needs_space_before(prev: Option<char>, next: Option<char>) -> bool {
    let (Some(prev), Some(next)) = (prev, next) else {
        return false;
    };
    let token_end = |c: char| {
        c.is_ascii_alphanumeric()
            || matches!(c, '_' | '-' | '+' | '"' | '\'' | ')' | ']' | '%' | '*')
    };
    let token_start = |c: char| {
        c.is_ascii_alphanumeric()
            || matches!(c, '_' | '-' | '+' | '.' | '#' | '(' | '[' | '*' | ':')
    };
    token_end(prev) && token_start(next)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = sha2::Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn format_diagnostics<T: std::fmt::Debug>(diagnostics: &[T]) -> String {
    diagnostics
        .iter()
        .map(|error| format!("{error:?}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lxapp::framework::ProjectFramework;
    use crate::lxapp::project::{Project, ProjectKind};
    use tempfile::tempdir;

    fn project(root: &Path) -> Project {
        Project {
            root: root.to_path_buf(),
            kind: ProjectKind::LxApp,
            framework: ProjectFramework::Html,
            output_dir: root.join("dist"),
            pages: Vec::new(),
            page_names: Vec::new(),
            logic_entry: Some("logic.js".to_string()),
            plugin_id: None,
            package_name: Some("demo".to_string()),
            version: "1.0.0".to_string(),
        }
    }

    #[test]
    fn hardens_javascript_and_drops_console() {
        let source = "function verboseName(value) { console.log(value); return value + 1; }\nverboseName(1);";
        let output = harden_javascript_source(Path::new("app.js"), source, None).unwrap();
        assert!(!output.contains("verboseName"));
        assert!(!output.contains("console.log"));
        assert!(!output.contains('\n'));
    }

    // The View compiler stamps each component (`Name.__lxid = …`), so an unused one stays in the
    // bundle with all it references, and each compress pass frees one layer of that chain.
    #[test]
    fn a_deep_chain_of_unused_stamped_components_is_removed_without_the_minifiers_pass_assertion() {
        let chain: String = (0..20)
            .map(|i| {
                format!(
                    "function L{i}(p) {{ return h(L{}, {{ a: p.a }}); }}\nL{i}.__lxid = \"m#L{i}\";\n",
                    i + 1
                )
            })
            .collect();
        let source = format!(
            "{chain}function L20() {{ return 'unreachable-marker'; }}\nL20.__lxid = \"m#L20\";\nfunction h(t, p) {{ return [t, p]; }}\nexport function render() {{ return 'kept-marker'; }}\n"
        );
        let output = harden_javascript_source(Path::new("page.mjs"), &source, None).unwrap();
        assert!(output.contains("kept-marker"), "{output}");
        assert!(!output.contains("unreachable-marker"), "{output}");
    }

    // The spread helper's lazy array initialization was recompressed to ||=,
    // preventing the entire View bundle from parsing in older WebViews.
    const LEGACY_VIEW: &str = r#"
        window.copy = function (to, from) {
            for (var i = 0, length = from.length, copy; i < length; i++) {
                if (copy || !(i in from)) {
                    copy || (copy = Array.prototype.slice.call(from, 0, i));
                    copy[i] = from[i];
                }
            }
            console.log("copied");
            debugger;
            return to.concat(copy || Array.prototype.slice.call(from));
        };
        window.update = function (item, value) {
            item.a || (item.a = value);
            item.b && (item.b = value);
            item.c != null ? item.c : (item.c = value);
        };
        window.read = function (item) { return item == null ? void 0 : item.value; };
        window.fallback = function (item, value) { return item == null ? value : item; };
        window.power = function (a, b) { return Math.pow(a, b); };
        window.label = function (value) { return 'value:'.concat(value); };
        window.globals = { Map: Map };
        window.attempt = function () { try { window.run(); } catch (error) { window.recover(); } };
    "#;

    fn assert_legacy_view(source: &str) {
        for syntax in ["||=", "&&=", "??", "?.", "**", "`", "catch{"] {
            assert!(!source.contains(syntax), "introduced {syntax}: {source}");
        }
        assert!(source.contains("window.copy"), "{source}");
    }

    #[test]
    fn preserving_view_javascript_still_rejects_parse_errors() {
        let error = check_javascript_source(Path::new("view.js"), "function {")
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("Failed to parse release JavaScript"),
            "{error}"
        );
    }

    const VIEW_SCRIPT: &str = "// LingXia View module; {\"viewAbi\":2,\"contract\":\"a1b2\",\"compiler\":\"0.32.0\",\"checkpoints\":2}\n(function (require, module, exports, __lx_abort) {\"use strict\";\n// kept comment\nfunction unused() {if(--__lx_b<0&&__lx_cp())throw __lx_abort; console.log(1); }\nfor (;;) {if(--__lx_b<0&&__lx_cp())throw __lx_abort; break; }\n})\n";

    #[test]
    fn gpu_release_ships_view_script_modules_as_built() {
        let output =
            harden_javascript_source(Path::new("pages/home/index.js"), VIEW_SCRIPT, None).unwrap();
        assert_eq!(output, VIEW_SCRIPT);
        let broken = VIEW_SCRIPT.replace("})\n", "}\n");
        let error = harden_javascript_source(Path::new("pages/home/index.js"), &broken, None)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("Failed to parse release JavaScript"),
            "{error}"
        );
        let plain = "// ordinary comment\nexport const logic = 1;";
        assert!(
            !harden_javascript_source(Path::new("logic.js"), plain, None)
                .unwrap()
                .contains("comment")
        );
    }

    #[test]
    fn release_preserves_view_targets_and_inline_scripts_but_not_native_logic() {
        for config in [
            "export default { view: { plugins: [] } };",
            "export default { view: { target: 'es2020', plugins: [] } };",
            "const view = { plugins: [] }; const config = { view }; export default { ...config };",
        ] {
            assert_release_view_target(config);
        }
    }

    fn assert_release_view_target(config: &str) {
        let temp = tempdir().unwrap();
        let mut project = project(temp.path());
        project.logic_entry = Some("native/app.js".to_string());
        fs::write(project.root.join("lxapp.config.ts"), config).unwrap();
        let scripts = [
            "pages/home/view.js",
            "static/helper.js",
            "pages/widget/logic.js",
        ];
        for rel in scripts.iter().copied().chain(["native/app.js"]) {
            let path = project.output_dir.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, LEGACY_VIEW).unwrap();
        }
        for rel in ["pages/home/index.html", "pages/home/index.tsx"] {
            fs::write(
                project.output_dir.join(rel),
                format!("<!doctype html><html><body><script>{LEGACY_VIEW}</script></body></html>"),
            )
            .unwrap();
        }

        harden_release_output(&project).unwrap();

        for rel in scripts
            .iter()
            .copied()
            .chain(["pages/home/index.html", "pages/home/index.tsx"])
        {
            assert_legacy_view(&fs::read_to_string(project.output_dir.join(rel)).unwrap());
        }
        for rel in scripts {
            assert_eq!(
                fs::read_to_string(project.output_dir.join(rel)).unwrap(),
                LEGACY_VIEW
            );
        }
        let logic = fs::read_to_string(project.output_dir.join("native/app.js")).unwrap();
        assert!(
            logic.contains("||="),
            "native Logic must keep its own target: {logic}"
        );
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(project.output_dir.join(INTEGRITY_MANIFEST)).unwrap())
                .unwrap();
        for file in manifest["files"].as_array().unwrap() {
            let bytes = fs::read(project.output_dir.join(file["path"].as_str().unwrap())).unwrap();
            assert_eq!(file["sha256"].as_str().unwrap(), sha256_hex(&bytes));
            assert_eq!(file["size"].as_u64().unwrap(), bytes.len() as u64);
        }
    }

    #[test]
    fn pages_stay_es2020_without_a_view_target() {
        let temp = tempdir().unwrap();
        let project = project(temp.path());
        fs::create_dir_all(&project.output_dir).unwrap();
        fs::write(project.output_dir.join("view.js"), LEGACY_VIEW).unwrap();
        fs::write(
            project.output_dir.join("index.html"),
            format!("<!doctype html><html><body><script>{LEGACY_VIEW}</script></body></html>"),
        )
        .unwrap();
        harden_release_output(&project).unwrap();
        for file in ["view.js", "index.html"] {
            let output = fs::read_to_string(project.output_dir.join(file)).unwrap();
            for newer in ["||=", "&&=", "??="] {
                assert!(!output.contains(newer), "{file}: {output}");
            }
        }
    }

    #[test]
    fn css_minify_preserves_semantic_whitespace() {
        let out = minify_css(
            ".settings-content .section { background: #fff; }\n\
             @media screen and (min-width: 10px) {\n\
               .c { width: calc(100% - 8px); margin: 0 .5em; content: \"a  b\"; }\n\
             }",
        );
        assert!(out.contains(".settings-content .section{"), "{out}");
        assert!(out.contains("and (min-width: 10px)"), "{out}");
        assert!(out.contains("calc(100% - 8px)"), "{out}");
        assert!(out.contains("margin: 0 .5em"), "{out}");
        assert!(out.contains("content: \"a  b\""), "{out}");
    }

    #[test]
    fn html_minify_preserves_attribute_and_style_whitespace() {
        let out = minify_html(
            "<meta name=\"viewport\" content=\"width=device-width\">\n\
             <style>\n  .a .b { color: red; }\n  .a :hover { width: calc(1em + 2px); }\n</style>",
            false,
        );
        assert!(out.contains("name=\"viewport\" content="), "{out}");
        assert!(out.contains(".a .b{"), "{out}");
        assert!(out.contains(".a :hover{"), "{out}");
        assert!(out.contains("calc(1em + 2px)"), "{out}");
    }

    /// The markup pass reads `'` and `"` as attribute quotes and drops
    /// whitespace between tokens. Let it near an inline script and a regex
    /// holding a quote opens a fake attribute, two ASI-separated statements
    /// become one, and the element dies with no error anyone sees.
    #[test]
    fn html_minify_leaves_an_inline_script_parseable() {
        let out = minify_html(
            "<div>x</div>\n<script>\n  (function () {\n    var s = String(1)\n      .replace(/\"/g, '&quot;')\n      .replace(/</g, '&lt;');\n    window.marker = s\n    window.other = 2\n  })();\n</script>",
            false,
        );
        let body = out
            .split_once("<script>")
            .and_then(|(_, rest)| rest.split_once("</script>"))
            .map(|(body, _)| body)
            .expect("script element survives");
        assert!(body.contains("window.marker"), "{out}");
        assert!(!body.contains("window.marker=s window.other"), "{out}");
        assert!(out.contains("<div>x</div>"), "{out}");
    }

    #[test]
    fn html_minify_keeps_an_unparseable_script_verbatim() {
        let source = "<script>\n  this is not javascript(\n</script>";
        assert_eq!(minify_html(source, false), source);
    }

    #[test]
    fn release_audit_rejects_sourcemaps_and_source_markers() {
        let temp = tempdir().unwrap();
        let project = project(temp.path());
        fs::create_dir_all(&project.output_dir).unwrap();
        fs::write(
            project.output_dir.join("view.js"),
            "console.log(1)\n//# sourceMappingURL=view.js.map",
        )
        .unwrap();
        fs::write(project.output_dir.join("view.js.map"), "{}").unwrap();

        let err = audit_release_output(&project).unwrap_err().to_string();
        assert!(err.contains("sourcemap"));
        assert!(err.contains("sourceMappingURL"));
    }

    #[test]
    fn release_allows_generated_react_page_documents() {
        let temp = tempdir().unwrap();
        let project = project(temp.path());
        fs::create_dir_all(project.output_dir.join("pages/home")).unwrap();
        fs::write(
            project.output_dir.join("pages/home/index.tsx"),
            "<!doctype html>\n<html>\n  <head></head>\n  <body>\n    <div id=\"root\"></div>\n  </body>\n</html>\n",
        )
        .unwrap();
        fs::write(
            project.output_dir.join("logic.js"),
            "console.log('debug'); Page({});",
        )
        .unwrap();

        harden_release_output(&project).unwrap();

        let page = fs::read_to_string(project.output_dir.join("pages/home/index.tsx")).unwrap();
        let logic = fs::read_to_string(project.output_dir.join("logic.js")).unwrap();
        assert!(page.starts_with("<!doctype html><html>"));
        assert!(!logic.contains("console.log"));
        assert!(project.output_dir.join(INTEGRITY_MANIFEST).is_file());
    }

    #[test]
    fn release_rejects_real_tsx_source_files() {
        let temp = tempdir().unwrap();
        let project = project(temp.path());
        fs::create_dir_all(project.output_dir.join("pages/home")).unwrap();
        fs::write(
            project.output_dir.join("pages/home/index.tsx"),
            "export default function Home() { return <div />; }",
        )
        .unwrap();

        let err = harden_release_output(&project).unwrap_err().to_string();
        assert!(err.contains("source files are not allowed in release"));
    }

    #[test]
    fn writes_integrity_manifest_with_hashes() {
        let temp = tempdir().unwrap();
        let project = project(temp.path());
        fs::create_dir_all(&project.output_dir).unwrap();
        fs::write(project.output_dir.join("logic.js"), "(()=>{})();").unwrap();

        write_integrity_manifest(&project).unwrap();

        let manifest = fs::read_to_string(project.output_dir.join(INTEGRITY_MANIFEST)).unwrap();
        assert!(manifest.contains("\"algorithm\": \"sha256\""));
        assert!(manifest.contains("\"path\": \"logic.js\""));
    }
}
