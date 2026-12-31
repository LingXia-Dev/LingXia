//! Dedicated Oxc bundler for `lxdev test` entries.
//!
//! Bundles a `.js`/`.ts` entry and its static ESM import graph into one
//! ES2020 classic script: an async IIFE whose promise the test runtime
//! awaits. Unlike the lxapp Logic bundler there is no app or page
//! registration; dynamic `import()` and Node built-ins are rejected with a source
//! diagnostic. Statement rewrites preserve line counts so the inline source
//! map stays line-accurate against the original files.
//!
//! Two ESM semantics are intentionally not reproduced, both because faithful
//! support would require moving code off its original line and so break the
//! line-accurate source map (and both match the proven lxapp Logic bundler):
//! import bindings are rewritten in place rather than hoisted, so referencing
//! an imported binding textually *above* its `import` throws a TDZ error
//! instead of resolving; and exports are a value snapshot taken at module-body
//! end, so a mutated `export let` is not observed live by importers. Test
//! programs are linear scripts where neither pattern arises in practice.

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Declaration, ExportDefaultDeclarationKind, ImportDeclarationSpecifier, ImportOrExportKind,
    ModuleExportName, Statement,
};
use oxc_ast_visit::Visit;

use crate::test_eval_check::check_eval_functions;
use crate::test_spec_check::check_spec_usage;
use oxc_codegen::{Codegen, CodegenOptions};
use oxc_parser::Parser;
use oxc_resolver::{ModuleType, ResolveError, ResolveOptions, Resolver};
use oxc_semantic::SemanticBuilder;
use oxc_sourcemap::{ConcatSourceMapBuilder, SourceMap};
use oxc_span::{GetSpan, SourceType, Span};
use oxc_transformer::{TransformOptions, Transformer};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// The unencoded bundle limit shared with the runtime.
pub const MAX_BUNDLE_BYTES: usize = 8 * 1024 * 1024;

pub struct TestBundle {
    /// The complete classic script, inline source map included.
    pub code: String,
    /// Stable bundle name used as the engine source name; stack frames
    /// referencing it are remapped through the source map.
    pub bundle_name: String,
    /// The project's own script modules, in the order they execute.
    pub sources: Vec<PathBuf>,
    map: SourceMap<'static>,
}

/// A stack position mapped back to an original source file (1-based).
pub struct MappedPosition {
    pub source: String,
    pub line: u32,
    pub column: u32,
}

impl TestBundle {
    pub fn source_content(&self, source: &str) -> Option<&str> {
        self.map
            .get_sources()
            .zip(self.map.get_source_contents())
            .find_map(|(name, content)| (name == Some(source)).then_some(content).flatten())
    }

    /// Replace `<bundle_name>:line:column` occurrences with original
    /// positions. Returns the rewritten stack and the first mapped frame.
    pub fn remap_stack(&self, stack: &str) -> (String, Option<MappedPosition>) {
        let table = self.map.generate_lookup_table();
        let mut output = String::with_capacity(stack.len());
        let mut primary: Option<MappedPosition> = None;
        let mut rest = stack;
        while let Some(found) = rest.find(&self.bundle_name) {
            let after = &rest[found + self.bundle_name.len()..];
            let Some((line, column, consumed)) = parse_position_suffix(after) else {
                output.push_str(&rest[..found + self.bundle_name.len()]);
                rest = after;
                continue;
            };
            output.push_str(&rest[..found]);
            match self.map.lookup_source_view_token(
                &table,
                line.saturating_sub(1),
                column.saturating_sub(1),
            ) {
                Some(token) => {
                    let source = token.get_source().unwrap_or("<unknown>").to_string();
                    let mapped = MappedPosition {
                        source: source.clone(),
                        line: token.get_src_line() + 1,
                        column: token.get_src_col() + 1,
                    };
                    output.push_str(&format!("{source}:{}:{}", mapped.line, mapped.column));
                    if primary.is_none() {
                        primary = Some(mapped);
                    }
                }
                None => output.push_str(&rest[found..found + self.bundle_name.len() + consumed]),
            }
            rest = &after[consumed..];
        }
        output.push_str(rest);
        (output, primary)
    }
}

/// Parse a `:line:column` suffix; returns (line, column, bytes consumed).
fn parse_position_suffix(text: &str) -> Option<(u32, u32, usize)> {
    let mut chars = text.char_indices().peekable();
    let mut numbers = [0u32; 2];
    let mut consumed = 0usize;
    for slot in &mut numbers {
        let (_, ':') = chars.next()? else {
            return None;
        };
        let mut digits = 0usize;
        while let Some((_, ch)) = chars.peek() {
            let Some(digit) = ch.to_digit(10) else { break };
            *slot = slot.saturating_mul(10).saturating_add(digit);
            digits += 1;
            chars.next();
        }
        if digits == 0 {
            return None;
        }
        consumed = chars.peek().map_or(text.len(), |(index, _)| *index);
    }
    Some((numbers[0], numbers[1], consumed))
}

/// Collect `*.test.ts` files under `root`, sorted by stable relative path.
pub fn collect_test_files(root: &Path) -> Result<Vec<PathBuf>> {
    let root = normalize_path(root)?;
    if !root.is_dir() {
        bail!("{} is not a directory", root.display());
    }
    let mut files = Vec::new();
    collect_test_files_rec(&root, &mut files)?;
    files.sort_by(|left, right| {
        relative_display(left, &root)
            .replace('\\', "/")
            .cmp(&relative_display(right, &root).replace('\\', "/"))
    });
    if files.is_empty() {
        bail!("no *.test.ts files under {}", root.display());
    }
    Ok(files)
}

fn collect_test_files_rec(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let mut entries = fs::read_dir(dir)
        .with_context(|| format!("failed to read {}", dir.display()))?
        .collect::<std::io::Result<Vec<_>>>()
        .with_context(|| format!("failed to read {}", dir.display()))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name();
            if name == "node_modules" || name == ".git" || name == "dist" {
                continue;
            }
            collect_test_files_rec(&path, out)?;
            continue;
        }
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if name.ends_with(".test.ts") {
            out.push(normalize_path(&path)?);
        }
    }
    Ok(())
}

#[cfg(test)]
fn strip_verbatim(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    PathBuf::from(text.trim_start_matches(r"\\?\").trim_start_matches("//?/"))
}

#[cfg(test)]
fn bundle_test_entry(entry: &Path) -> Result<TestBundle> {
    let entry = normalize_path(entry)
        .with_context(|| format!("test entry not found: {}", entry.display()))?;
    bundle_test_files(std::slice::from_ref(&entry), &entry, Purpose::Run)
}

/// What a bundle asks the test framework for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Run the selected tests.
    Run,
    /// List the selected tests (`lxdev test list`).
    List,
}

/// Bundle test files into one run. `identity` names the bundle and, through
/// its project root, the files' source names.
pub fn bundle_test_files(
    entries: &[PathBuf],
    identity: &Path,
    purpose: Purpose,
) -> Result<TestBundle> {
    let root = find_project_root(identity);

    let mut bundler = TestBundler {
        root,
        modules: Vec::new(),
        module_vars: HashMap::new(),
        visiting: HashSet::new(),
        sources: Vec::new(),
    };
    // Share one graph so dependencies execute once across all directory entries.
    for entry in entries {
        bundler.compile_module(entry.clone())?;
    }

    let bundle_name = format!("lxdev-test://{}", source_name(identity, &bundler.root));
    let pages = declared_pages(identity);
    let mut bundle = assemble(bundler.modules, bundle_name, purpose, &pages);
    bundle.sources = bundler.sources;
    if bundle.code.len() > MAX_BUNDLE_BYTES {
        bail!(
            "bundled test is {} bytes; the limit is {MAX_BUNDLE_BYTES}",
            bundle.code.len()
        );
    }
    Ok(bundle)
}

/// `pages` of `@lingxia/test`: the nearest lxapp's, or `undefined` when there is none to read.
fn declared_pages(identity: &Path) -> String {
    identity
        .ancestors()
        .find(|dir| dir.join("lxapp.json").is_file())
        .and_then(|dir| lingxia_control_protocol::pages::read_manifest(dir, "lxapp.json").ok())
        .and_then(|manifest| manifest.get("pages").cloned())
        .map_or_else(|| "undefined".to_string(), |pages| pages.to_string())
}

struct CompiledModule {
    /// Rewritten + transpiled module body, trailing newline guaranteed.
    code: String,
    map: SourceMap<'static>,
    module_var: String,
}

struct TestBundler {
    root: PathBuf,
    modules: Vec<CompiledModule>,
    module_vars: HashMap<PathBuf, String>,
    visiting: HashSet<PathBuf>,
    sources: Vec<PathBuf>,
}

impl TestBundler {
    fn compile_module(&mut self, path: PathBuf) -> Result<String> {
        if let Some(module_var) = self.module_vars.get(&path) {
            return Ok(module_var.clone());
        }
        if is_json_module(&path) {
            return self.compile_json_module(path);
        }
        ensure_supported_test_module(&path)?;
        if !self.visiting.insert(path.clone()) {
            bail!("Circular test import detected at {}", path.display());
        }

        let source = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read test module {}", path.display()))?;
        let source_type = SourceType::from_path(&path)
            .map_err(|_| anyhow!("Unsupported test file {}", path.display()))?;
        let allocator = Allocator::default();
        let parse_result = Parser::new(&allocator, &source, source_type).parse();
        if !parse_result.diagnostics.is_empty() {
            bail!(
                "Failed to parse {}: {}",
                relative_display(&path, &self.root),
                format_diagnostics(&parse_result.diagnostics)
            );
        }
        let program = parse_result.program;

        reject_dynamic_imports(&program, &source, &path, &self.root)?;
        if !is_dependency(&path) {
            let display = relative_display(&path, &self.root);
            check_spec_usage(&program, &source, &display)?;
            check_eval_functions(&program, &source, &display)?;
        }

        let imports = collect_imports(&program, &path, &self.root)?;
        let export_dependencies = collect_export_dependencies(&program, &path, &self.root)?;

        let mut dependency_vars = BTreeMap::new();
        for local_path in
            dependency_paths_in_source_order(&program, &imports, &export_dependencies)?
        {
            let module_var = self.compile_module(local_path.clone())?;
            dependency_vars.insert(local_path, module_var);
        }

        let rewritten = rewrite_module_source(
            &program,
            &source,
            &path,
            &imports,
            &export_dependencies,
            &dependency_vars,
        )?;
        let (code, map) = transpile_module(&path, &rewritten, &source, &self.root)?;

        if !is_dependency(&path) {
            self.sources.push(path.clone());
        }
        let module_var = format!("__lx_mod_{}", self.modules.len());
        self.module_vars.insert(path.clone(), module_var.clone());
        self.modules.push(CompiledModule {
            code,
            map,
            module_var: module_var.clone(),
        });
        self.visiting.remove(&path);
        Ok(module_var)
    }
}

impl TestBundler {
    /// A JSON import (`import scenario from './outage.json'`) is its parsed
    /// value as the default export, like an ESM JSON module.
    fn compile_json_module(&mut self, path: PathBuf) -> Result<String> {
        let source = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read JSON module {}", path.display()))?;
        let value: serde_json::Value = serde_json::from_str(&source).map_err(|err| {
            anyhow!(
                "{} is not valid JSON (line {}, column {}): {err}",
                relative_display(&path, &self.root),
                err.line(),
                err.column()
            )
        })?;
        // `JSON.parse` rather than an object literal: a `__proto__` key in
        // the file is then an own property, never the value's prototype.
        let code = format!(
            "const __lx_module_exports = {{ \"default\": JSON.parse({}) }};\n",
            serde_json::to_string(&serde_json::to_string(&value)?)?
        );
        let display = source_name(&path, &self.root);
        let mut builder = oxc_sourcemap::SourceMapBuilder::default();
        builder.add_source_and_content(&display, &source);
        let map: SourceMap<'static> = builder.into_owned_sourcemap().into();
        let module_var = format!("__lx_mod_{}", self.modules.len());
        self.module_vars.insert(path, module_var.clone());
        self.modules.push(CompiledModule {
            code,
            map,
            module_var: module_var.clone(),
        });
        Ok(module_var)
    }
}

/// A package the project installed, not a file of its own.
fn is_dependency(path: &Path) -> bool {
    path.components()
        .any(|component| component.as_os_str() == "node_modules")
}

fn is_json_module(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
}

fn ensure_supported_test_module(path: &Path) -> Result<()> {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("js" | "ts" | "mjs" | "mts") => Ok(()),
        _ => bail!(
            "test modules must use .js, .ts, .mjs, or .mts; JSX/TSX is not available in the isolated runtime: {}",
            path.display()
        ),
    }
}

fn dependency_paths_in_source_order(
    program: &oxc_ast::ast::Program<'_>,
    imports: &[ImportRecord],
    export_dependencies: &[ExportDependencyRecord],
) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    let mut seen = HashSet::new();
    for statement in &program.body {
        let path = match statement {
            Statement::ImportDeclaration(declaration) => imports
                .iter()
                .find(|record| record.statement_span == declaration.span)
                .ok_or_else(|| anyhow!("Internal import bookkeeping mismatch"))?
                .resolved_local
                .as_ref(),
            Statement::ExportFromDeclaration(declaration) => export_dependencies
                .iter()
                .find(|record| record.statement_span == declaration.span)
                .ok_or_else(|| anyhow!("Internal export bookkeeping mismatch"))?
                .resolved_local
                .as_ref(),
            Statement::ExportAllDeclaration(declaration) => export_dependencies
                .iter()
                .find(|record| record.statement_span == declaration.span)
                .ok_or_else(|| anyhow!("Internal export bookkeeping mismatch"))?
                .resolved_local
                .as_ref(),
            _ => None,
        };
        if let Some(path) = path
            && seen.insert(path.clone())
        {
            paths.push(path.clone());
        }
    }
    Ok(paths)
}

/// Bundle line (1-based) of the `new Error()` whose reported line tells how
/// far the engine shifted the script; see [`assemble`].
const LINE_PROBE_LINE: u32 = 3;

/// Every module — the entry included — becomes an awaited async IIFE inside
/// one outer async IIFE, so top-level `await` works everywhere and each
/// module keeps its own scope. The outer IIFE's promise is the run's result.
///
/// An engine may evaluate the script behind lines of its own: Rong's
/// JavaScriptCore backend prepends `"use strict";\n`, so every frame it
/// reports is one line below the bundle line that produced it. Looking such a
/// frame up in the map reads the *next* bundle line, which is another
/// statement, a comment (no mapping at all) or the next file. The bundle
/// therefore measures the shift on its first lines, prepends that many empty
/// lines to the map it installs for `@lingxia/test`, and moves a thrown
/// error's frames back to bundle lines, which is what lxdev's own map reads.
fn assemble(
    modules: Vec<CompiledModule>,
    bundle_name: String,
    purpose: Purpose,
    pages: &str,
) -> TestBundle {
    let mut code = String::new();
    let mut concat = ConcatSourceMapBuilder::default();
    let mut line = 0u32;
    let name = json_string_literal(&bundle_name);

    code.push_str(&format!(
        "(async () => {{\n\"use strict\";\n\
const __lx_line_offset = __lx_measure_line_offset(String(new Error().stack || \"\"));\n\
function __lx_measure_line_offset(stack) {{ const at = stack.indexOf({name} + \":\"); if (at < 0) return 0; const reported = parseInt(stack.slice(at + {name}.length + 1), 10); const offset = reported - {LINE_PROBE_LINE}; return Number.isInteger(offset) && offset > 0 && offset <= 64 ? offset : 0; }}\n\
function __lx_bundle_lines(error) {{ if (__lx_line_offset === 0) return error; const seen = new Set(); for (let item = error; item !== null && typeof item === \"object\" && !seen.has(item); item = item.cause) {{ seen.add(item); try {{ if (typeof item.stack === \"string\") item.stack = item.stack.split({name} + \":\").map((part, index) => index === 0 ? part : part.replace(/^\\d+/, (digits) => String(Math.max(1, Number(digits) - __lx_line_offset)))).join({name} + \":\"); }} catch {{}} }} return error; }}\n\
function __lx_shift_map(map) {{ if (__lx_line_offset > 0 && typeof map.mappings === \"string\") map.mappings = \";\".repeat(__lx_line_offset) + map.mappings; return map; }}\n\
try {{\n\
const __lx_automation_host = globalThis.__LINGXIA_AUTOMATION_HOST__;\n\
globalThis.__LINGXIA_CLI_VERSION__ = {}; globalThis.__LINGXIA_TEST_PAGES__ = {pages};\n\
globalThis.__RONG_TEST_HOST__ = {{\n\
  args: Object.assign({{}}, __lx_automation_host.args, __lx_automation_host.control),\n\
  attach: __lx_automation_host.attach,\n\
  report: (event) => __lx_automation_host.emit(event),\n\
}};\n",
        json_string_literal(env!("CARGO_PKG_VERSION")),
    ));
    line += 14;

    for module in &modules {
        code.push_str(&format!(
            "const {} = await (async () => {{\n",
            module.module_var
        ));
        line += 1;
        concat.add_sourcemap(&module.map, line);
        code.push_str(&module.code);
        line += u32::try_from(module.code.matches('\n').count()).unwrap_or(u32::MAX);
        code.push_str("return __lx_module_exports;\n})();\n");
        line += 2;
    }
    let map: SourceMap<'static> = concat.into_owned_sourcemap().into();
    // lxdev remaps stacks from `map` itself, so the bundle carries no source
    // text: with it, a large suite overran MAX_BUNDLE_BYTES on its map alone.
    let (shipped_map, checkpoints) = map_without_sources(&map);
    code.push_str(&format!(
        "globalThis.__LINGXIA_TEST_SOURCE_MAP__ = __lx_shift_map({shipped_map});\n"
    ));
    let index_at = code.len();
    code.push_str(
        "const __lx_test_framework = globalThis.__LINGXIA_TEST__ && typeof globalThis.__LINGXIA_TEST__.run === \"function\"\n\
  ? globalThis.__LINGXIA_TEST__\n\
  : globalThis.__RONG_TEST__;\n\
if (!__lx_test_framework || typeof __lx_test_framework.run !== \"function\") {\n\
  throw new Error('No test framework was registered. Import test from \"@lingxia/test\" (or from \"@rongjs/test\").');\n\
}\n\
",
    );
    code.push_str(match purpose {
        Purpose::Run => "return await __lx_test_framework.run();\n",
        // A framework without `list` would run the specs instead.
        Purpose::List => {
            "if (typeof __lx_test_framework.list !== \"function\") {\n\
  throw new Error('This @lingxia/test cannot list tests; install the version that matches lxdev.');\n\
}\n\
return await __lx_test_framework.list();\n"
        }
    });
    code.push_str(
        "} catch (__lx_error) {\n\
  throw __lx_bundle_lines(__lx_error);\n\
}\n\
})()\n",
    );

    code.push_str(&format!(
        "//# sourceMappingURL=data:application/json;charset=utf-8;base64,{}\n",
        BASE64.encode(&shipped_map)
    ));
    code.push_str(&format!("//# sourceURL={bundle_name}\n"));

    // Keep the standard inline source map unchanged and never make a fitting
    // bundle exceed its wire budget for the optional lookup accelerator.
    if checkpoints.len() > 1 {
        let index = format!(
            "globalThis.__LINGXIA_TEST_SOURCE_MAP__.x_lx = {{stride:{MAP_STRIDE},offset:__lx_line_offset,blocks:{}}};\n",
            serde_json::json!(checkpoints)
        );
        if code.len() + index.len() <= MAX_BUNDLE_BYTES {
            code.insert_str(index_at, &index);
        }
    }

    TestBundle {
        code,
        bundle_name,
        sources: Vec::new(),
        map,
    }
}

#[derive(Debug, Clone)]
struct ImportBinding {
    imported: Option<String>,
    local: String,
    namespace: bool,
    type_only: bool,
}

#[derive(Debug, Clone)]
struct ImportRecord {
    statement_span: Span,
    resolved_local: Option<PathBuf>,
    bindings: Vec<ImportBinding>,
}

#[derive(Debug, Clone)]
struct ExportDependencyRecord {
    statement_span: Span,
    resolved_local: Option<PathBuf>,
    export_all: bool,
}

fn collect_imports(
    program: &oxc_ast::ast::Program<'_>,
    module_path: &Path,
    project_root: &Path,
) -> Result<Vec<ImportRecord>> {
    let mut imports = Vec::new();
    for statement in &program.body {
        let Statement::ImportDeclaration(import_decl) = statement else {
            continue;
        };

        let import_source = import_decl
            .source
            .value
            .as_str()
            .ok_or_else(|| invalid_specifier(module_path))?
            .to_string();
        let bindings = import_decl
            .specifiers
            .as_ref()
            .map(|specifiers| {
                specifiers
                    .iter()
                    .map(|specifier| match specifier {
                        ImportDeclarationSpecifier::ImportSpecifier(spec) => Ok(ImportBinding {
                            imported: Some(module_export_name(&spec.imported).ok_or_else(
                                || anyhow!("Unsupported import name in {}", module_path.display()),
                            )?),
                            local: spec.local.name.as_str().to_string(),
                            namespace: false,
                            type_only: import_decl.import_kind == ImportOrExportKind::Type
                                || spec.import_kind == ImportOrExportKind::Type,
                        }),
                        ImportDeclarationSpecifier::ImportDefaultSpecifier(spec) => {
                            Ok(ImportBinding {
                                imported: Some("default".to_string()),
                                local: spec.local.name.as_str().to_string(),
                                namespace: false,
                                type_only: import_decl.import_kind == ImportOrExportKind::Type,
                            })
                        }
                        ImportDeclarationSpecifier::ImportNamespaceSpecifier(spec) => {
                            Ok(ImportBinding {
                                imported: None,
                                local: spec.local.name.as_str().to_string(),
                                namespace: true,
                                type_only: import_decl.import_kind == ImportOrExportKind::Type,
                            })
                        }
                    })
                    .collect::<Result<Vec<_>>>()
            })
            .transpose()?
            .unwrap_or_default();

        // Unlike the Logic bundler, a side-effect import — bare `import
        // './setup'` or an empty list `import {} from './setup'` — is compiled
        // and executed in dependency order (ESM runs the module for its side
        // effects either way).
        let side_effect_only = import_decl
            .specifiers
            .as_ref()
            .is_none_or(|specifiers| specifiers.is_empty());
        let has_runtime_bindings = bindings.iter().any(|binding| !binding.type_only);
        let resolved_local = if import_decl.import_kind == ImportOrExportKind::Type
            || (!has_runtime_bindings && !side_effect_only)
        {
            None
        } else {
            Some(resolve_import_specifier(
                module_path,
                &import_source,
                project_root,
                import_decl.source.span,
            )?)
        };

        imports.push(ImportRecord {
            statement_span: import_decl.span,
            resolved_local,
            bindings,
        });
    }
    Ok(imports)
}

fn collect_export_dependencies(
    program: &oxc_ast::ast::Program<'_>,
    module_path: &Path,
    project_root: &Path,
) -> Result<Vec<ExportDependencyRecord>> {
    let mut exports = Vec::new();
    for statement in &program.body {
        match statement {
            // `export { a }` and `export const a = 1` name no module, so only
            // the `from` forms below carry a dependency to record.
            Statement::ExportFromDeclaration(export_decl) => {
                let has_runtime_specifiers = export_decl.export_kind != ImportOrExportKind::Type
                    && export_decl
                        .specifiers
                        .iter()
                        .any(|specifier| specifier.export_kind != ImportOrExportKind::Type);
                let resolved_local = if has_runtime_specifiers {
                    Some(resolve_import_specifier(
                        module_path,
                        export_decl
                            .source
                            .value
                            .as_str()
                            .ok_or_else(|| invalid_specifier(module_path))?,
                        project_root,
                        export_decl.source.span,
                    )?)
                } else {
                    None
                };
                exports.push(ExportDependencyRecord {
                    statement_span: export_decl.span,
                    resolved_local,
                    export_all: false,
                });
            }
            Statement::ExportAllDeclaration(export_decl) => {
                let resolved_local = if export_decl.export_kind == ImportOrExportKind::Type {
                    None
                } else {
                    Some(resolve_import_specifier(
                        module_path,
                        export_decl
                            .source
                            .value
                            .as_str()
                            .ok_or_else(|| invalid_specifier(module_path))?,
                        project_root,
                        export_decl.source.span,
                    )?)
                };
                exports.push(ExportDependencyRecord {
                    statement_span: export_decl.span,
                    resolved_local,
                    export_all: export_decl.exported.is_none(),
                });
            }
            _ => {}
        }
    }
    Ok(exports)
}

/// Splice statements while preserving line counts, so generated line numbers
/// stay aligned with the original file for everything the map touches. The
/// export table is appended after the last original line.
fn rewrite_module_source(
    program: &oxc_ast::ast::Program<'_>,
    source: &str,
    module_path: &Path,
    imports: &[ImportRecord],
    export_dependencies: &[ExportDependencyRecord],
    dependency_vars: &BTreeMap<PathBuf, String>,
) -> Result<String> {
    let mut output = String::new();
    let mut cursor = 0usize;
    let mut exports = Vec::<(String, String)>::new();
    let mut star_exports = Vec::<String>::new();

    for statement in &program.body {
        let span = statement.span();
        let start = span.start as usize;
        let end = span.end as usize;
        output.push_str(&source[cursor..start]);
        let original = slice(source, span)?;

        match statement {
            Statement::ImportDeclaration(import_decl) => {
                let import = imports
                    .iter()
                    .find(|record| record.statement_span == import_decl.span)
                    .ok_or_else(|| anyhow!("Internal import bookkeeping mismatch"))?;
                let stub = render_import_stub(import, dependency_vars)?;
                output.push_str(&pad_to_line_count(&stub, original));
            }
            Statement::ExportFromDeclaration(export_decl) => {
                if export_decl.export_kind != ImportOrExportKind::Type {
                    let export = export_dependencies
                        .iter()
                        .find(|record| record.statement_span == export_decl.span)
                        .ok_or_else(|| anyhow!("Internal export bookkeeping mismatch"))?;
                    if let Some(local_path) = &export.resolved_local {
                        let module_var = dependency_vars.get(local_path).ok_or_else(|| {
                            anyhow!("Missing dependency module for {}", local_path.display())
                        })?;
                        for specifier in &export_decl.specifiers {
                            if specifier.export_kind == ImportOrExportKind::Type {
                                continue;
                            }
                            let exported = module_export_name(&specifier.exported)
                                .ok_or_else(|| unsupported_name(module_path))?;
                            let local = module_export_name(&specifier.local)
                                .ok_or_else(|| unsupported_name(module_path))?;
                            exports.push((
                                exported,
                                format!("{module_var}[{}]", json_string_literal(&local)),
                            ));
                        }
                    }
                }
                output.push_str(&pad_to_line_count("", original));
            }
            Statement::ExportDeclaration(export_decl) => {
                // Drop the `export ` prefix, keep the declaration text.
                let declaration = &export_decl.declaration;
                let decl_text = slice(source, declaration.span())?;
                output.push_str(&pad_to_line_count(decl_text, original));
                collect_exports_from_declaration(declaration, &mut exports)?;
            }
            Statement::ExportNamedDeclaration(export_decl) => {
                for specifier in &export_decl.specifiers {
                    if specifier.export_kind == ImportOrExportKind::Type {
                        continue;
                    }
                    exports.push((
                        module_export_name(&specifier.exported)
                            .ok_or_else(|| unsupported_name(module_path))?,
                        module_export_name(&specifier.local)
                            .ok_or_else(|| unsupported_name(module_path))?,
                    ));
                }
                output.push_str(&pad_to_line_count("", original));
            }
            Statement::ExportAllDeclaration(export_all) => {
                if export_all.export_kind != ImportOrExportKind::Type {
                    let export = export_dependencies
                        .iter()
                        .find(|record| record.statement_span == export_all.span)
                        .ok_or_else(|| anyhow!("Internal export bookkeeping mismatch"))?;
                    if let Some(local_path) = &export.resolved_local {
                        let module_var = dependency_vars.get(local_path).ok_or_else(|| {
                            anyhow!("Missing dependency module for {}", local_path.display())
                        })?;
                        if export.export_all {
                            star_exports.push(module_var.clone());
                        } else if let Some(exported) = &export_all.exported {
                            exports.push((
                                module_export_name(exported)
                                    .ok_or_else(|| unsupported_name(module_path))?,
                                module_var.clone(),
                            ));
                        }
                    }
                }
                output.push_str(&pad_to_line_count("", original));
            }
            Statement::ExportDefaultDeclaration(export_default) => {
                let (replacement, export_name) =
                    rewrite_export_default(source, &export_default.declaration)?;
                output.push_str(&pad_to_line_count(&replacement, original));
                exports.push(("default".to_string(), export_name));
            }
            _ => {
                output.push_str(original);
            }
        }

        cursor = end;
    }

    output.push_str(&source[cursor..]);
    output.push_str(
        "\nconst __lx_module_exports = {};\nconst __lx_star_export_names = new Set();\nconst __lx_ambiguous_star_exports = new Set();\n",
    );
    for module_var in &star_exports {
        output.push_str(&format!(
            "for (const __lx_export_name of Object.keys({module_var})) {{\n  if (__lx_export_name === \"default\") continue;\n  if (__lx_ambiguous_star_exports.has(__lx_export_name)) continue;\n  if (__lx_star_export_names.has(__lx_export_name)) {{\n    __lx_ambiguous_star_exports.add(__lx_export_name);\n    delete __lx_module_exports[__lx_export_name];\n    continue;\n  }}\n  __lx_star_export_names.add(__lx_export_name);\n  __lx_module_exports[__lx_export_name] = {module_var}[__lx_export_name];\n}}\n"
        ));
    }
    for (exported, local) in &exports {
        output.push_str(&format!(
            "__lx_module_exports[{}] = {local};\n",
            json_string_literal(exported)
        ));
    }
    Ok(output)
}

/// Pad `replacement` with newlines to occupy exactly as many lines as
/// `original` did, keeping later lines aligned for the source map.
fn pad_to_line_count(replacement: &str, original: &str) -> String {
    let original_newlines = original.matches('\n').count();
    let replacement_newlines = replacement.matches('\n').count();
    let mut output = replacement.to_string();
    for _ in replacement_newlines..original_newlines {
        output.push('\n');
    }
    output
}

fn render_import_stub(
    import: &ImportRecord,
    dependency_vars: &BTreeMap<PathBuf, String>,
) -> Result<String> {
    let Some(local_path) = &import.resolved_local else {
        return Ok(String::new());
    };
    let module_var = dependency_vars
        .get(local_path)
        .ok_or_else(|| anyhow!("Missing dependency module for {}", local_path.display()))?;

    if import.bindings.is_empty() {
        return Ok(format!("void {module_var};"));
    }

    let mut lines = Vec::new();
    let mut named_parts = Vec::new();
    for binding in &import.bindings {
        if binding.type_only {
            continue;
        }
        if binding.namespace {
            lines.push(format!("const {} = {};", binding.local, module_var));
            continue;
        }
        let imported = binding
            .imported
            .as_deref()
            .ok_or_else(|| anyhow!("Missing imported binding"))?;
        if imported == binding.local {
            named_parts.push(imported.to_string());
        } else {
            named_parts.push(format!("{imported}: {}", binding.local));
        }
    }
    if !named_parts.is_empty() {
        lines.push(format!(
            "const {{ {} }} = {};",
            named_parts.join(", "),
            module_var
        ));
    }
    Ok(lines.join(" "))
}

fn rewrite_export_default(
    source: &str,
    declaration: &ExportDefaultDeclarationKind<'_>,
) -> Result<(String, String)> {
    match declaration {
        ExportDefaultDeclarationKind::FunctionDeclaration(function) => {
            let name = function
                .id
                .as_ref()
                .map(|id| id.name.as_str().to_string())
                .unwrap_or_else(|| "__lx_default__".to_string());
            let mut text = slice(source, declaration.span())?.to_string();
            if function.id.is_none() {
                text = format!("const {name} = {text};");
            }
            Ok((text, name))
        }
        ExportDefaultDeclarationKind::ClassDeclaration(class) => {
            let name = class
                .id
                .as_ref()
                .map(|id| id.name.as_str().to_string())
                .unwrap_or_else(|| "__lx_default__".to_string());
            let mut text = slice(source, declaration.span())?.to_string();
            if class.id.is_none() {
                text = format!("const {name} = {text};");
            }
            Ok((text, name))
        }
        ExportDefaultDeclarationKind::TSInterfaceDeclaration(_) => {
            Ok((String::new(), "__lx_default__".to_string()))
        }
        _ => {
            let expr = slice(source, declaration.span())?;
            Ok((
                format!("const __lx_default__ = {expr};"),
                "__lx_default__".to_string(),
            ))
        }
    }
}

fn collect_exports_from_declaration(
    declaration: &Declaration<'_>,
    exports: &mut Vec<(String, String)>,
) -> Result<()> {
    match declaration {
        Declaration::FunctionDeclaration(function) => {
            let name = function
                .id
                .as_ref()
                .ok_or_else(|| anyhow!("Anonymous exported function is unsupported"))?
                .name
                .as_str()
                .to_string();
            exports.push((name.clone(), name));
        }
        Declaration::ClassDeclaration(class) => {
            let name = class
                .id
                .as_ref()
                .ok_or_else(|| anyhow!("Anonymous exported class is unsupported"))?
                .name
                .as_str()
                .to_string();
            exports.push((name.clone(), name));
        }
        Declaration::VariableDeclaration(declaration) => {
            let mut names = Vec::new();
            for declarator in &declaration.declarations {
                collect_binding_names(&declarator.id, &mut names);
            }
            for name in names {
                exports.push((name.clone(), name));
            }
        }
        // A TS `enum` is a runtime value (the transformer emits an object), so
        // an exported enum must reach the export table. A `const enum` is
        // erased and correctly falls through.
        Declaration::TSEnumDeclaration(enum_decl) if !enum_decl.r#const => {
            let name = enum_decl.id.name.as_str().to_string();
            exports.push((name.clone(), name));
        }
        // Type-only declarations (type alias, interface, const enum, ambient
        // namespace) are erased and contribute no runtime export.
        _ => {}
    }
    Ok(())
}

fn collect_binding_names(pattern: &oxc_ast::ast::BindingPattern<'_>, output: &mut Vec<String>) {
    match pattern {
        oxc_ast::ast::BindingPattern::BindingIdentifier(identifier) => {
            output.push(identifier.name.as_str().to_string());
        }
        oxc_ast::ast::BindingPattern::ObjectPattern(pattern) => {
            for property in &pattern.properties {
                collect_binding_names(&property.value, output);
            }
            if let Some(rest) = &pattern.rest {
                collect_binding_names(&rest.argument, output);
            }
        }
        oxc_ast::ast::BindingPattern::ArrayPattern(pattern) => {
            for element in pattern
                .elements
                .iter()
                .filter_map(|e| e.as_binding_pattern())
            {
                collect_binding_names(element, output);
            }
            if let Some(rest) = &pattern.rest {
                collect_binding_names(&rest.argument, output);
            }
        }
        oxc_ast::ast::BindingPattern::AssignmentPattern(pattern) => {
            collect_binding_names(&pattern.left, output);
        }
    }
}

struct DynamicImportFinder {
    spans: Vec<Span>,
}

impl<'a> Visit<'a> for DynamicImportFinder {
    fn visit_import_expression(&mut self, expr: &oxc_ast::ast::ImportExpression<'a>) {
        self.spans.push(expr.span);
    }
}

fn reject_dynamic_imports(
    program: &oxc_ast::ast::Program<'_>,
    source: &str,
    module_path: &Path,
    project_root: &Path,
) -> Result<()> {
    let mut finder = DynamicImportFinder { spans: Vec::new() };
    finder.visit_program(program);
    if let Some(span) = finder.spans.first() {
        let (line, column) = line_column(source, span.start as usize);
        bail!(
            "Dynamic import() is not supported in tests ({}:{line}:{column}); use a static import",
            relative_display(module_path, project_root)
        );
    }
    Ok(())
}

fn resolve_import_specifier(
    from_module: &Path,
    specifier: &str,
    project_root: &Path,
    span: Span,
) -> Result<PathBuf> {
    if specifier.starts_with("node:") || is_node_builtin(specifier) {
        bail!(
            "Node built-in module {specifier:?} is not available in the test runtime ({})",
            relative_display(from_module, project_root)
        );
    }
    let _ = span;
    if is_local_specifier(specifier) {
        resolve_local_import(from_module, specifier, project_root)
    } else {
        resolve_bare_import(from_module, specifier, project_root)
    }
}

fn resolve_local_import(
    from_module: &Path,
    specifier: &str,
    project_root: &Path,
) -> Result<PathBuf> {
    let base_dir = from_module
        .parent()
        .ok_or_else(|| anyhow!("Missing parent directory for {}", from_module.display()))?;
    let candidate_base = if specifier.starts_with('/') {
        project_root.join(specifier.trim_start_matches('/'))
    } else {
        base_dir.join(specifier)
    };

    for candidate in local_candidates(&candidate_base) {
        if candidate.exists() {
            return normalize_path(&candidate);
        }
    }
    Err(anyhow!(
        "Failed to resolve test import {:?} from {}",
        specifier,
        relative_display(from_module, project_root)
    ))
}

fn resolve_bare_import(
    from_module: &Path,
    specifier: &str,
    project_root: &Path,
) -> Result<PathBuf> {
    let mut options = ResolveOptions::default()
        .with_condition_names(&["import", "module", "default"])
        .with_builtin_modules(true);
    options.module_type = true;
    options.main_fields = vec!["module".into(), "main".into()];
    options.extensions = vec![
        ".ts".into(),
        ".mts".into(),
        ".js".into(),
        ".mjs".into(),
        ".json".into(),
    ];
    options.extension_alias = vec![
        (
            ".js".into(),
            vec![".ts".into(), ".js".into(), ".mjs".into()],
        ),
        (
            ".mjs".into(),
            vec![".mts".into(), ".mjs".into(), ".js".into()],
        ),
    ];

    let resolver = Resolver::new(options);
    let resolution = match resolver.resolve_file(from_module, specifier) {
        Ok(resolution) => resolution,
        Err(ResolveError::Builtin { resolved, .. }) => bail!(
            "Node built-in module {resolved:?} is not available in the test runtime ({})",
            relative_display(from_module, project_root)
        ),
        Err(err) => {
            return Err(anyhow!(err)).with_context(|| {
                format!(
                    "Failed to resolve test import {specifier:?} from {}. \
Run npm install in the project root if this package is missing.",
                    relative_display(from_module, project_root)
                )
            });
        }
    };

    if matches!(resolution.module_type(), Some(ModuleType::CommonJs)) {
        bail!(
            "Unsupported CommonJS test import {specifier:?} from {} -> {}. \
Use an ESM package or ESM entrypoint.",
            relative_display(from_module, project_root),
            relative_display(resolution.path(), project_root)
        );
    }
    stale_package_build(resolution.path())?;
    normalize_path(resolution.path())
}

/// A workspace package resolved into its `dist/` must not predate its `src/`: a stale build
/// runs old matchers against the new runtime and fails in confusing ways.
fn stale_package_build(entry: &Path) -> Result<()> {
    let Some(root) = entry.ancestors().find(|dir| {
        dir.file_name().is_some_and(|name| name == "dist")
            && dir.parent().is_some_and(|root| {
                root.join("package.json").is_file() && root.join("src").is_dir()
            })
    }) else {
        return Ok(());
    };
    let root = root.parent().expect("dist has a parent");
    // An installed copy is not a build: npm writes its files in order and keeps no
    // times, so its `src/` can land just after its `dist/`. A linked workspace package
    // resolves to its own checkout, outside `node_modules`.
    if root
        .components()
        .any(|part| part.as_os_str() == "node_modules")
    {
        return Ok(());
    }
    let built = fs::metadata(entry).and_then(|meta| meta.modified())?;
    let mut newest = None;
    let mut pending = vec![root.join("src")];
    while let Some(dir) = pending.pop() {
        for item in fs::read_dir(&dir)?.flatten() {
            let path = item.path();
            let meta = item.metadata()?;
            if meta.is_dir() {
                pending.push(path);
            } else if let Ok(modified) = meta.modified() {
                newest = newest.max(Some(modified));
            }
        }
    }
    if newest.is_some_and(|newest| newest > built) {
        let name = fs::read_to_string(root.join("package.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .and_then(|json| json["name"].as_str().map(str::to_owned))
            .unwrap_or_else(|| "the package".into());
        bail!(
            "E_TEST_PACKAGE_STALE: {name} at {} was built before its src changed; run npm run build there",
            root.display()
        );
    }
    Ok(())
}

fn is_node_builtin(specifier: &str) -> bool {
    const BUILTINS: [&str; 27] = [
        "assert",
        "buffer",
        "child_process",
        "cluster",
        "crypto",
        "dgram",
        "dns",
        "events",
        "fs",
        "http",
        "http2",
        "https",
        "module",
        "net",
        "os",
        "path",
        "perf_hooks",
        "process",
        "querystring",
        "readline",
        "stream",
        "tls",
        "tty",
        "url",
        "util",
        "worker_threads",
        "zlib",
    ];
    let root = specifier.split('/').next().unwrap_or(specifier);
    BUILTINS.contains(&root)
}

/// Transpile the rewritten module and produce its source map, with the map's
/// source name and content pointing at the *original* file.
fn transpile_module(
    path: &Path,
    rewritten: &str,
    original_source: &str,
    project_root: &Path,
) -> Result<(String, SourceMap<'static>)> {
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(path)
        .map_err(|_| anyhow!("Unsupported test file {}", path.display()))?;
    let parse_result = Parser::new(&allocator, rewritten, source_type).parse();
    if !parse_result.diagnostics.is_empty() {
        bail!(
            "Failed to parse rewritten test module {}: {}",
            relative_display(path, project_root),
            format_diagnostics(&parse_result.diagnostics)
        );
    }

    let mut program = parse_result.program;
    // `with_enum_eval` is required for the transformer to lower TS `enum`
    // (it evaluates member initializers); without it the transformer panics
    // on any enum.
    let semantic = SemanticBuilder::new()
        .with_check_syntax_error(true)
        .with_enum_eval(true)
        .build(&program);
    if !semantic.diagnostics.is_empty() {
        bail!(
            "Semantic analysis failed for {}: {}",
            relative_display(path, project_root),
            format_diagnostics(&semantic.diagnostics)
        );
    }

    let transformer_return = Transformer::new(&allocator, path, &TransformOptions::default())
        .build_with_scoping(semantic.semantic.into_scoping(), &mut program);
    if !transformer_return.diagnostics.is_empty() {
        bail!(
            "Failed to transform {}: {}",
            relative_display(path, project_root),
            format_diagnostics(&transformer_return.diagnostics)
        );
    }

    let ret = Codegen::new()
        .with_options(CodegenOptions {
            source_map_path: Some(path.to_path_buf()),
            ..CodegenOptions::default()
        })
        .build(&program);

    let mut code = ret.code;
    // HarmonyOS's engine rejects `\p{…}`, and one such pattern fails the whole bundle.
    let (lowered, _) = crate::regex_lowering::lower(&code, SourceType::mjs())
        .with_context(|| format!("Failed to lower patterns in {}", path.display()))?;
    // The map was made before: a pattern that would move the lines after it stays as written.
    if lowered.matches('\n').count() == code.matches('\n').count() {
        code = lowered;
    }
    if !code.ends_with('\n') {
        code.push('\n');
    }
    let mut map = ret
        .map
        .ok_or_else(|| anyhow!("Codegen produced no source map for {}", path.display()))?;
    let display = source_name(path, project_root);
    map.set_sources([Some(display.as_str())]);
    map.set_source_contents(vec![Some(original_source)]);
    Ok((code, map.into_owned()))
}

fn local_candidates(base: &Path) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    match base.extension().and_then(|ext| ext.to_str()) {
        // TypeScript NodeNext/ESM writes the *output* extension in the
        // specifier (`./x.js`) even when the file on disk is `x.ts`. Try the
        // literal path first, then the TypeScript sibling — matching the
        // bare-import resolver's extension_alias.
        Some("js") => {
            candidates.push(base.to_path_buf());
            candidates.push(base.with_extension("ts"));
        }
        Some("mjs") => {
            candidates.push(base.to_path_buf());
            candidates.push(base.with_extension("mts"));
        }
        // A dotted name (`./catalog.generated`) is a file without its extension too.
        Some(ext) if ["ts", "mts", "json"].contains(&ext) => candidates.push(base.to_path_buf()),
        other => {
            if other.is_some() {
                candidates.push(base.to_path_buf());
            }
            for ext in ["ts", "js", "mts", "mjs"] {
                let mut file = base.as_os_str().to_owned();
                file.push(format!(".{ext}"));
                candidates.push(PathBuf::from(file));
            }
            for index in ["index.ts", "index.js", "index.mts", "index.mjs"] {
                candidates.push(base.join(index));
            }
        }
    }
    candidates
}

fn is_local_specifier(specifier: &str) -> bool {
    specifier.starts_with("./") || specifier.starts_with("../") || specifier.starts_with('/')
}

pub(crate) fn module_export_name(name: &ModuleExportName<'_>) -> Option<String> {
    match name {
        ModuleExportName::IdentifierName(identifier) => Some(identifier.name.as_str().to_string()),
        ModuleExportName::IdentifierReference(identifier) => {
            Some(identifier.name.as_str().to_string())
        }
        ModuleExportName::StringLiteral(literal) => literal.value.as_str().map(str::to_owned),
    }
}

fn invalid_specifier(module_path: &Path) -> anyhow::Error {
    anyhow!(
        "Module specifier with a lone surrogate in {}",
        module_path.display()
    )
}

fn unsupported_name(module_path: &Path) -> anyhow::Error {
    anyhow!("Unsupported export name in {}", module_path.display())
}

fn slice(source: &str, span: Span) -> Result<&str> {
    source
        .get(span.start as usize..span.end as usize)
        .ok_or_else(|| anyhow!("Invalid source span"))
}

const MAP_STRIDE: usize = 16;

// Generated columns reset on each line, but source coordinates are deltas
// from the last mapped token, even across empty and unmapped lines.
fn map_checkpoints(map: &SourceMap<'_>, mappings: &str) -> Vec<[u32; 4]> {
    let mut checkpoints = Vec::new();
    let mut tokens = map.get_tokens().peekable();
    let mut previous = [0; 3];
    let mut offset = 0;
    for (line, encoded) in mappings.split(';').enumerate() {
        if line % MAP_STRIDE == 0 {
            checkpoints.push([offset, previous[0], previous[1], previous[2]]);
        }
        offset += encoded.len() as u32 + 1;
        while let Some(token) = tokens.next_if(|token| token.get_dst_line() as usize == line) {
            if let Some(id) = token.get_source_id() {
                previous = [id, token.get_src_line(), token.get_src_col()];
            }
        }
    }
    checkpoints
}

fn map_without_sources(map: &SourceMap<'_>) -> (String, Vec<[u32; 4]>) {
    let raw = map.to_json_string();
    match serde_json::from_str::<serde_json::Value>(&raw) {
        Ok(serde_json::Value::Object(mut object)) => {
            object.remove("sourcesContent");
            let checkpoints = object
                .get("mappings")
                .and_then(|m| m.as_str())
                .map(|m| map_checkpoints(map, m))
                .unwrap_or_default();
            (serde_json::Value::Object(object).to_string(), checkpoints)
        }
        _ => (raw, Vec::new()),
    }
}

fn json_string_literal(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string())
}

pub(crate) fn line_column(source: &str, offset: usize) -> (usize, usize) {
    let prefix = &source[..offset.min(source.len())];
    let line = prefix.matches('\n').count() + 1;
    let column = prefix
        .rsplit_once('\n')
        .map_or(prefix.len(), |(_, tail)| tail.len())
        + 1;
    (line, column)
}

fn format_diagnostics<T: std::fmt::Debug>(diagnostics: &[T]) -> String {
    diagnostics
        .iter()
        .map(|diagnostic| format!("{diagnostic:?}"))
        .collect::<Vec<_>>()
        .join("; ")
}

fn normalize_path(path: &Path) -> Result<PathBuf> {
    fs::canonicalize(path).with_context(|| format!("Failed to resolve path {}", path.display()))
}

/// The nearest ancestor with a project marker anchors display names and
/// `/`-prefixed local imports; the entry's directory otherwise.
pub(crate) fn find_project_root(entry: &Path) -> PathBuf {
    let directory = if entry.is_dir() {
        Some(entry)
    } else {
        entry.parent()
    };
    let fallback = directory
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let mut current = directory;
    while let Some(dir) = current {
        for marker in ["package.json", "lxapp.json", "lingxia.yaml"] {
            if dir.join(marker).exists() {
                return dir.to_path_buf();
            }
        }
        current = dir.parent();
    }
    fallback
}

/// A file's name in the bundle's source map, and so in reports:
/// `/`-separated, relative to the project root (`.` for the root itself).
pub(crate) fn source_name(path: &Path, root: &Path) -> String {
    match relative_display(path, root).replace('\\', "/") {
        name if name.is_empty() => ".".to_string(),
        name => name,
    }
}

/// A file outside the root (a spec another project shares) is named with
/// `../` from the root, so reports stay the same on every machine.
fn relative_display(path: &Path, root: &Path) -> String {
    if let Ok(relative) = path.strip_prefix(root) {
        return relative.display().to_string();
    }
    if !(path.is_absolute() && root.is_absolute()) {
        return path.display().to_string();
    }
    let path: Vec<_> = path.components().collect();
    let root: Vec<_> = root.components().collect();
    let common = path.iter().zip(&root).take_while(|(a, b)| a == b).count();
    // Only the filesystem root in common: not one tree, keep it absolute.
    if common <= 1 {
        return path.iter().collect::<PathBuf>().display().to_string();
    }
    let mut relative = PathBuf::new();
    for _ in common..root.len() {
        relative.push("..");
    }
    relative.extend(&path[common..]);
    relative.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dotted_module_name_resolves_to_its_typescript_file() {
        let root = std::env::temp_dir().join(format!("lxdev-dotted-{}", std::process::id()));
        std::fs::create_dir_all(root.join("tests")).unwrap();
        std::fs::create_dir_all(root.join("components")).unwrap();
        std::fs::write(
            root.join("components/catalog.generated.ts"),
            "export const a = 1;",
        )
        .unwrap();
        let from = root.join("tests/a.test.ts");
        let found = resolve_local_import(&from, "../components/catalog.generated", &root).unwrap();
        assert!(
            found.ends_with("components/catalog.generated.ts"),
            "{found:?}"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_file_outside_the_root_is_named_from_the_root() {
        let root = Path::new("/w/examples/gpu/lxapp");
        assert_eq!(
            source_name(Path::new("/w/examples/gpu/lxapp/tests/a.test.ts"), root),
            "tests/a.test.ts"
        );
        assert_eq!(
            source_name(
                Path::new("/w/examples/react/lxapp/tests/pages/b.test.ts"),
                root
            ),
            "../../react/lxapp/tests/pages/b.test.ts"
        );
        assert_eq!(
            source_name(Path::new("/other/c.test.ts"), root),
            "/other/c.test.ts"
        );
    }

    #[test]
    fn a_package_built_before_its_src_changed_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let package = dir.path().join("pkg");
        fs::create_dir_all(package.join("src")).unwrap();
        fs::create_dir_all(package.join("dist")).unwrap();
        fs::write(package.join("package.json"), r#"{"name":"@lingxia/test"}"#).unwrap();
        let entry = package.join("dist/index.js");
        let source = package.join("src/index.ts");
        let at = |secs| std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs);
        let touch = |path: &Path, secs| {
            fs::write(path, "").unwrap();
            fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(at(secs))
                .unwrap();
        };
        touch(&source, 100);
        touch(&entry, 200);
        assert!(stale_package_build(&entry).is_ok());
        touch(&source, 300);
        let error = stale_package_build(&entry).unwrap_err().to_string();
        assert!(
            error.starts_with("E_TEST_PACKAGE_STALE: @lingxia/test at "),
            "{error}"
        );
        assert!(stale_package_build(&source).is_ok());

        let installed = dir.path().join("node_modules/@lingxia/test");
        fs::create_dir_all(installed.join("src")).unwrap();
        fs::create_dir_all(installed.join("dist")).unwrap();
        fs::write(
            installed.join("package.json"),
            r#"{"name":"@lingxia/test"}"#,
        )
        .unwrap();
        touch(&installed.join("dist/index.js"), 200);
        touch(&installed.join("src/index.ts"), 300);
        assert!(stale_package_build(&installed.join("dist/index.js")).is_ok());
    }

    fn bundle_dir(dir: &Path) -> Result<TestBundle> {
        bundle_test_files(
            &collect_test_files(dir)?,
            &normalize_path(dir)?,
            Purpose::Run,
        )
    }
    use std::fs;

    #[test]
    fn map_checkpoints_resume_after_empty_lines_and_unmapped_columns() {
        let mappings = format!("ACGE,C{}ADEF", ";".repeat(MAP_STRIDE));
        let json = serde_json::json!({
            "version":3, "names":[], "sources":["a.ts", "b.ts"], "mappings":mappings
        })
        .to_string();
        let map = SourceMap::from_json_string(&json).unwrap();
        let (_, blocks) = map_without_sources(&map);
        assert_eq!(blocks, [[0, 0, 0, 0], [22, 1, 3, 2]]);
    }

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join("package.json"), "{}").unwrap();
        dir
    }

    fn write(dir: &tempfile::TempDir, name: &str, source: &str) -> PathBuf {
        let path = dir.path().join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&path, source).unwrap();
        path
    }

    #[test]
    fn bundles_imports_exports_and_types() {
        let dir = project();
        write(
            &dir,
            "lib/helpers.ts",
            "export interface Opts { x: number }\nexport const helper = (x: number): number => x + 1;\nexport default function base(): number { return 41; }\n",
        );
        write(
            &dir,
            "lib/extra.ts",
            "export * from './helpers';\nexport { helper as aliased } from './helpers';\n",
        );
        let entry = write(
            &dir,
            "flow.ts",
            "import base, { helper } from './lib/helpers';\nimport * as extra from './lib/extra';\nimport type { Opts } from './lib/helpers';\nconst opts: Opts = { x: base() };\nif (helper(opts.x) !== 42 || extra.aliased(1) !== 2) {\n  throw new Error('math failed');\n}\nconsole.log('ok');\n",
        );

        let bundle = bundle_test_entry(&entry).expect("bundle");
        assert!(bundle.code.starts_with("(async () => {"));
        assert!(bundle.code.contains("__lx_mod_0"));
        assert!(
            bundle
                .code
                .contains("//# sourceMappingURL=data:application/json")
        );
        assert!(bundle.code.contains("//# sourceURL=lxdev-test://flow.ts"));
        assert_eq!(bundle.bundle_name, "lxdev-test://flow.ts");
        // TS types are erased.
        assert!(!bundle.code.contains("interface"));
        assert!(!bundle.code.contains(": number"));
        // The map carries original names and contents.
        let sources: Vec<&str> = bundle.map.get_sources().flatten().collect();
        assert!(sources.contains(&"flow.ts"));
        assert!(sources.iter().any(|source| source.contains("helpers.ts")));
        assert!(
            bundle
                .map
                .get_source_contents()
                .all(|content| content.is_some())
        );
        // ...but the bundle sent to the app carries none of that source text.
        let inline = bundle
            .code
            .split("base64,")
            .nth(1)
            .and_then(|rest| rest.lines().next())
            .expect("inline map");
        let inline = String::from_utf8(BASE64.decode(inline).expect("base64")).expect("utf-8");
        assert!(inline.contains("\"mappings\""));
        assert!(!inline.contains("sourcesContent"));
    }

    #[test]
    fn json_imports_are_their_default_export() {
        let dir = project();
        write(
            &dir,
            "scenarios/outage.json",
            "{\n  \"name\": \"outage\",\n  \"routes\": [{ \"url\": \"**/status\", \"status\": 503 }]\n}\n",
        );
        write(
            &dir,
            "shared.ts",
            "import outage from './scenarios/outage.json';\nexport const again = outage;\n",
        );
        let entry = write(
            &dir,
            "flow.test.ts",
            "import outage from './scenarios/outage.json' with { type: 'json' };\nimport { again } from './shared';\n(globalThis as any).__scenario = [outage.name, again === outage];\n",
        );
        let bundle = bundle_test_entry(&entry).unwrap();
        assert!(
            bundle.code.contains(
                r#"{ "default": JSON.parse("{\"name\":\"outage\",\"routes\":[{\"url\":\"**/status\",\"status\":503}]}") }"#
            ),
            "{}",
            bundle.code
        );
        // One module, shared by both importers.
        assert_eq!(bundle.code.matches(r#"\"name\":\"outage\""#).count(), 1);
        assert!(
            bundle
                .map
                .get_sources()
                .flatten()
                .any(|s| s.contains("outage.json"))
        );

        // A `__proto__` key stays data: never an object literal's prototype.
        write(
            &dir,
            "proto.json",
            "{ \"__proto__\": { \"polluted\": true } }",
        );
        let proto = write(
            &dir,
            "proto.test.ts",
            "import proto from './proto.json';\n(globalThis as any).__proto_json = proto;\n",
        );
        let bundle = bundle_test_entry(&proto).unwrap();
        assert!(
            bundle
                .code
                .contains(r#"JSON.parse("{\"__proto__\":{\"polluted\":true}}")"#),
            "{}",
            bundle.code
        );

        // A JSON import is the file as written: an lxapp.json lists no pages.
        write(&dir, "lxapp.json", "{ \"appId\": \"demo\" }");
        write(
            &dir,
            "pages/home/index.tsx",
            "export function render() {}\n",
        );
        let app = write(
            &dir,
            "app.test.ts",
            "import app from './lxapp.json';\n(globalThis as any).__app = app;\n",
        );
        let bundle = bundle_test_entry(&app).unwrap();
        assert!(
            bundle
                .code
                .contains(r#"JSON.parse("{\"appId\":\"demo\"}")"#),
            "{}",
            bundle.code
        );
        // `pages` of @lingxia/test: the lxapp's, discovered.
        assert!(
            bundle.code.contains(
                r#"globalThis.__LINGXIA_TEST_PAGES__ = [{"name":"home","path":"pages/home/index"}];"#
            ),
            "{}",
            bundle.code
        );

        write(&dir, "broken.json", "{ \"routes\": [, ] }");
        let bad = write(
            &dir,
            "bad.test.ts",
            "import broken from './broken.json';\nvoid broken;\n",
        );
        let err = match bundle_test_entry(&bad) {
            Ok(_) => panic!("a broken JSON import must not bundle"),
            Err(err) => format!("{err:#}"),
        };
        assert!(
            err.contains("broken.json is not valid JSON (line 1"),
            "{err}"
        );
    }

    #[test]
    fn rejects_jsx_and_tsx_modules_before_transforming() {
        let dir = project();
        for extension in ["jsx", "tsx"] {
            let entry = write(
                &dir,
                &format!("flow.{extension}"),
                "export const view = <div>unsupported</div>;\n",
            );
            let error = bundle_test_entry(&entry)
                .err()
                .expect("JSX entry must be rejected")
                .to_string();
            assert!(error.contains("JSX/TSX is not available"), "{error}");
            assert!(error.contains(".js, .ts, .mjs, or .mts"), "{error}");
        }

        write(
            &dir,
            "component.tsx",
            "export const view = <div>unsupported</div>;\n",
        );
        let entry = write(&dir, "imports-tsx.ts", "import './component.tsx';\n");
        let error = bundle_test_entry(&entry)
            .err()
            .expect("imported TSX module must be rejected")
            .to_string();
        assert!(error.contains("component.tsx"), "{error}");
        assert!(error.contains("JSX/TSX is not available"), "{error}");
    }

    #[test]
    fn side_effect_imports_execute() {
        let dir = project();
        write(&dir, "setup.ts", "(globalThis as any).__ready = true;\n");
        let entry = write(&dir, "flow.ts", "import './setup';\nconsole.log('ok');\n");
        let bundle = bundle_test_entry(&entry).expect("bundle");
        assert!(bundle.code.contains("void __lx_mod_0;"));
    }

    #[test]
    fn a_setup_entry_runs_before_the_imports_of_later_entries() {
        let dir = project();
        let setup = write(&dir, "tests/setup.ts", "globalThis.__app = 'gpu';\n");
        write(
            &dir,
            "helpers/app.ts",
            "export const APP = globalThis.__app ?? 'web';\n",
        );
        let spec = write(
            &dir,
            "tests/a.test.ts",
            "import { APP } from '../helpers/app';\nconsole.log(APP);\n",
        );
        let bundle =
            bundle_test_files(&[setup, spec.clone()], &spec, Purpose::Run).expect("bundle");
        assert!(
            bundle.code.find("globalThis.__app = \"gpu\"").unwrap()
                < bundle.code.find("globalThis.__app ?? \"web\"").unwrap()
        );
    }

    #[test]
    fn dependencies_follow_source_order_not_path_order() {
        let dir = project();
        write(&dir, "z-first.ts", "globalThis.__order.push('first');\n");
        write(&dir, "a-second.ts", "globalThis.__order.push('second');\n");
        let entry = write(
            &dir,
            "flow.ts",
            "globalThis.__order = [];\nimport './z-first';\nexport * from './a-second';\n",
        );

        let bundle = bundle_test_entry(&entry).expect("bundle");
        assert!(
            bundle.code.find("__order.push(\"first\")").unwrap()
                < bundle.code.find("__order.push(\"second\")").unwrap()
        );
    }

    #[test]
    fn bundles_rong_test_package_from_node_modules() {
        let dir = project();
        write(
            &dir,
            "node_modules/@rongjs/test/package.json",
            r#"{
              "name": "@rongjs/test",
              "type": "module",
              "exports": { ".": { "import": "./src/index.js" } }
            }"#,
        );
        write(
            &dir,
            "node_modules/@rongjs/test/src/runtime.js",
            "globalThis.__RONG_TEST__ = { run: async () => ({ total: 0, passed: 0, failed: 0, skipped: 0, duration_ms: 0, cases: [] }) };\n",
        );
        write(
            &dir,
            "node_modules/@rongjs/test/src/index.js",
            "import './runtime.js';\nexport const test = (name, run) => void [name, run];\n",
        );
        let entry = write(
            &dir,
            "flow.ts",
            "import { test } from '@rongjs/test';\ntest('works', async () => {});\n",
        );

        let bundle = bundle_test_entry(&entry).expect("bundle @rongjs/test");
        assert!(bundle.code.contains("__RONG_TEST__"));
        assert!(bundle.code.contains("const { test }"));
        assert!(
            bundle.code.find("__RONG_TEST_HOST__").unwrap()
                < bundle.code.find("globalThis.__RONG_TEST__ =").unwrap()
        );
        assert!(
            bundle
                .code
                .contains("return await __lx_test_framework.run();")
        );
        assert!(
            bundle
                .map
                .get_sources()
                .flatten()
                .any(|source| source.ends_with("@rongjs/test/src/runtime.js"))
        );
    }

    #[test]
    fn empty_specifier_import_still_executes_for_side_effects() {
        let dir = project();
        write(&dir, "setup.ts", "(globalThis as any).__ready = true;\n");
        // `import {} from './setup'` must run the module, like a bare import.
        let entry = write(
            &dir,
            "flow.ts",
            "import {} from './setup';\nconsole.log('ok');\n",
        );
        let bundle = bundle_test_entry(&entry).expect("bundle");
        assert!(
            bundle.code.contains("__lx_mod_0"),
            "empty-specifier module was dropped: {}",
            bundle.code
        );
    }

    #[test]
    fn resolves_js_specifier_to_ts_file() {
        let dir = project();
        // NodeNext convention: the file is helper.ts, the import writes .js.
        write(&dir, "helper.ts", "export const value = 7;\n");
        let entry = write(
            &dir,
            "flow.ts",
            "import { value } from './helper.js';\nif (value !== 7) throw new Error('x');\n",
        );
        let bundle = bundle_test_entry(&entry).expect("bundle must resolve .js -> .ts");
        assert!(
            bundle
                .map
                .get_sources()
                .flatten()
                .any(|s| s.contains("helper.ts"))
        );
    }

    #[test]
    fn sources_are_the_project_modules_in_execution_order() {
        let dir = project();
        write(&dir, "helper.ts", "export const value = 7;\n");
        write(
            &dir,
            "a.test.ts",
            "import { value } from './helper.js';\nexport const a = value;\n",
        );
        write(&dir, "data.json", "{}\n");
        let entry = write(
            &dir,
            "all.test.ts",
            "import './a.test.js';\nimport data from './data.json';\nvoid data;\n",
        );
        let bundle = bundle_test_entry(&entry).expect("bundle");
        let names: Vec<_> = bundle
            .sources
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["helper.ts", "a.test.ts", "all.test.ts"]);
    }

    #[test]
    fn exports_runtime_enum() {
        let dir = project();
        write(
            &dir,
            "colors.ts",
            "export enum Color { Red, Green }\nexport const enum Erased { A }\n",
        );
        let entry = write(
            &dir,
            "flow.ts",
            "import { Color } from './colors';\nif (Color.Green !== 1) throw new Error('x');\n",
        );
        let bundle = bundle_test_entry(&entry).expect("bundle");
        // The runtime enum reaches the export table; the const enum is erased.
        assert!(
            bundle.code.contains("__lx_module_exports[\"Color\"]"),
            "runtime enum missing from exports: {}",
            bundle.code
        );
        assert!(!bundle.code.contains("\"Erased\""));
    }

    #[test]
    fn remaps_generated_positions_to_original_lines() {
        let dir = project();
        let entry = write(
            &dir,
            "flow.ts",
            "const pad: number = 1;\nconst again: number = pad + 1;\nthrow new Error('boom-' + again);\n",
        );
        let bundle = bundle_test_entry(&entry).expect("bundle");

        let throw_line_zero_based = bundle
            .code
            .lines()
            .position(|line| line.contains("boom-"))
            .expect("throw line in bundle");
        let column = bundle
            .code
            .lines()
            .nth(throw_line_zero_based)
            .unwrap()
            .find("throw")
            .unwrap_or(0);
        let stack = format!(
            "Error: boom\n    at {}:{}:{}",
            bundle.bundle_name,
            throw_line_zero_based + 1,
            column + 1
        );
        let (mapped, primary) = bundle.remap_stack(&stack);
        let primary = primary.expect("mapped frame");
        assert_eq!(primary.source, "flow.ts");
        assert_eq!(primary.line, 3, "mapped stack: {mapped}");
        assert!(mapped.contains("flow.ts:3:"));
        assert!(!mapped.contains("lxdev-test://"));
    }

    #[test]
    fn line_probe_sits_on_the_line_it_measures_from() {
        let dir = project();
        let entry = write(&dir, "flow.ts", "export {};\n");
        let bundle = bundle_test_entry(&entry).expect("bundle");
        let probe = bundle
            .code
            .lines()
            .position(|line| line.starts_with("const __lx_line_offset ="))
            .expect("probe line");
        assert_eq!(probe + 1, LINE_PROBE_LINE as usize);
    }

    /// Test files whose `test`, `test.configure` and hook calls are followed by
    /// comments, blank lines and banners, and sit at file boundaries: the shape
    /// that lost its file when the engine ran the bundle a line lower.
    fn commented_spec_files(dir: &tempfile::TempDir) {
        write(
            dir,
            "node_modules/@lingxia/test/package.json",
            r#"{ "name": "@lingxia/test", "type": "module", "exports": { ".": "./index.js" } }"#,
        );
        write(
            dir,
            "node_modules/@lingxia/test/index.js",
            "export function test(title) { globalThis.__frames.push([title, new Error().stack]); }\n\
             test.configure = (options) => { globalThis.__frames.push(['configure:' + options.tags.join(), new Error().stack]); };\n\
             test.beforeEach = () => { globalThis.__frames.push(['beforeEach', new Error().stack]); };\n",
        );
        write(
            dir,
            "tests/a.test.ts",
            "/* Banner.\n *\n * Run: lxdev test tests/a.test.ts\n */\n\nimport { test } from '@lingxia/test';\n\n\
             test.configure({ tags: ['a'] });\n\n// ── section ──\n\n\
             test.beforeEach(async () => {\n  // hook body\n});\n// after hook\n\
             test('a1', async () => {\n  // body comment first\n  const n: number = 1;\n});\n// after test\n/* block */\n\
             test('a2', async () => {});\n// last line of the file is a comment\n",
        );
        write(
            dir,
            "tests/b.test.ts",
            "import { test } from '@lingxia/test';\ntest.configure({\n  tags: ['b'],\n});\n// right after configure\n\
             test('b1', () => {\n}); // same-line comment\n// comment\n",
        );
    }

    #[test]
    fn property_escapes_are_spelled_out_and_lines_still_map() {
        let dir = project();
        write(
            &dir,
            "words.ts",
            "await Promise.resolve();\nexport const OGHAM = /^\\p{Script=Ogham}+$/u;\n",
        );
        // Spelled out, this one would take a second line.
        write(
            &dir,
            "lines.ts",
            "export const LINES = new RegExp(`\\\\p{sc=Ogham}\\n`, 'u');\n",
        );
        let entry = write(
            &dir,
            "flow.ts",
            "import { OGHAM } from './words';\nimport { LINES } from './lines';\nconst own: RegExp = new RegExp('[x\\\\p{sc=Ogham}]', 'u');\nthrow new Error('boom-' + own.test('y') + OGHAM.test('y') + LINES);\n",
        );
        let bundle = bundle_test_entry(&entry).expect("bundle");
        let range = "\\u{1680}-\\u{169C}";
        assert!(bundle.code.contains(&format!("/^[{range}]+$/u")));
        assert!(
            bundle
                .code
                .contains(&format!("[x{}]", range.replace('\\', "\\\\")))
        );

        let line = bundle
            .code
            .lines()
            .position(|line| line.contains("boom-"))
            .expect("throw line in bundle");
        let (_, primary) = bundle.remap_stack(&format!("at {}:{}:1", bundle.bundle_name, line + 1));
        let primary = primary.expect("mapped frame");
        assert_eq!((primary.source.as_str(), primary.line), ("flow.ts", 4));
    }

    fn node_available() -> bool {
        std::process::Command::new("node")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
    }

    /// Runs `code` under Node with `shift` engine lines prepended (Rong's
    /// JavaScriptCore backend prepends one) and returns the script's JSON line.
    fn run_under_node(
        dir: &tempfile::TempDir,
        bundle: &TestBundle,
        shift: usize,
    ) -> serde_json::Value {
        let bundle_path = dir.path().join("bundle.js");
        fs::write(&bundle_path, &bundle.code).unwrap();
        let script = r#"
const vm = require("node:vm");
const code = require("node:fs").readFileSync(process.argv[1], "utf8");
globalThis.__frames = [];
globalThis.__LINGXIA_AUTOMATION_HOST__ = { args: {}, control: {}, emit() {} };
globalThis.__LINGXIA_TEST__ = { run: async () => "done" };
const run = vm.runInThisContext("\"use strict\";\n".repeat(Number(process.argv[3])) + code, { filename: process.argv[2] });
run.then(
  () => console.log(JSON.stringify({ map: globalThis.__LINGXIA_TEST_SOURCE_MAP__, frames: globalThis.__frames })),
  (error) => console.log(JSON.stringify({ error: String(error && error.stack) })),
);
"#;
        let output = std::process::Command::new("node")
            .arg("-e")
            .arg(script)
            .arg(&bundle_path)
            .arg(&bundle.bundle_name)
            .arg(shift.to_string())
            .output()
            .expect("run node");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).expect("node output")
    }

    #[test]
    fn a_list_bundle_asks_the_framework_to_list_and_never_to_run() {
        if !node_available() {
            eprintln!("skipped: node is not installed");
            return;
        }
        let dir = project();
        let entry = write(&dir, "a.test.ts", "globalThis.__loaded = true;\n");
        let bundle = bundle_test_files(
            std::slice::from_ref(&normalize_path(&entry).unwrap()),
            &entry,
            Purpose::List,
        )
        .unwrap();
        let bundle_path = dir.path().join("bundle.js");
        fs::write(&bundle_path, &bundle.code).unwrap();
        let outcome = |framework: &str| {
            let script = format!(
                r#"
globalThis.__LINGXIA_AUTOMATION_HOST__ = {{ args: {{}}, control: {{}}, emit() {{}} }};
globalThis.__LINGXIA_TEST__ = {framework};
require("node:vm").runInThisContext(require("node:fs").readFileSync(process.argv[1], "utf8")).then(
  (value) => console.log(JSON.stringify({{ value }})),
  (error) => console.log(JSON.stringify({{ error: String(error.message) }})),
);
"#
            );
            let output = std::process::Command::new("node")
                .arg("-e")
                .arg(script)
                .arg(&bundle_path)
                .output()
                .expect("run node");
            serde_json::from_slice::<serde_json::Value>(&output.stdout).expect("node output")
        };
        assert_eq!(
            outcome(r#"{ run: async () => "ran", list: async () => "listed" }"#)["value"],
            "listed"
        );
        // A framework that cannot list is not asked to run instead.
        let old = outcome(r#"{ run: async () => "ran" }"#);
        assert!(
            old["error"].as_str().unwrap().contains("cannot list"),
            "{old}"
        );
    }

    /// `name:line:column` of the n-th frame in `stack` that points into the bundle.
    fn bundle_frame(stack: &str, name: &str, nth: usize) -> (u32, u32) {
        let rest = stack
            .split(&format!("{name}:"))
            .nth(nth + 1)
            .expect("bundle frame");
        let mut numbers = rest
            .split(|ch: char| !ch.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .map(|part| part.parse::<u32>().unwrap());
        (numbers.next().unwrap(), numbers.next().unwrap())
    }

    #[test]
    fn calls_followed_by_comments_keep_their_file_whatever_the_engine_prepends() {
        if !node_available() {
            eprintln!("skipped: node is not installed");
            return;
        }
        let dir = project();
        commented_spec_files(&dir);
        let bundle = bundle_dir(&dir.path().join("tests")).expect("bundle");
        for shift in 0..=2 {
            let result = run_under_node(&dir, &bundle, shift);
            assert!(result.get("error").is_none(), "shift {shift}: {result}");
            let map_json = result["map"].to_string();
            let installed = SourceMap::from_json_string(&map_json).expect("installed map");
            let table = installed.generate_lookup_table();
            let mut seen = Vec::new();
            for frame in result["frames"].as_array().unwrap() {
                let label = frame[0].as_str().unwrap();
                // Frame 0 is the stub itself; frame 1 is the spec file's call.
                let (line, column) =
                    bundle_frame(frame[1].as_str().unwrap(), &bundle.bundle_name, 1);
                let token = installed
                    .lookup_source_view_token(&table, line - 1, column - 1)
                    .unwrap_or_else(|| {
                        panic!("shift {shift}: {label} at {line}:{column} has no mapping")
                    });
                seen.push((
                    label.to_string(),
                    token.get_source().unwrap().to_string(),
                    token.get_src_line() + 1,
                ));
            }
            let expected = [
                ("configure:a", "tests/a.test.ts", 8),
                ("beforeEach", "tests/a.test.ts", 12),
                ("a1", "tests/a.test.ts", 16),
                ("a2", "tests/a.test.ts", 22),
                ("configure:b", "tests/b.test.ts", 2),
                ("b1", "tests/b.test.ts", 6),
            ]
            .map(|(label, file, line)| (label.to_string(), file.to_string(), line));
            assert_eq!(seen, expected, "shift {shift}");
        }
    }

    #[test]
    fn a_thrown_error_comes_back_on_bundle_lines() {
        if !node_available() {
            eprintln!("skipped: node is not installed");
            return;
        }
        let dir = project();
        let entry = write(
            &dir,
            "flow.test.ts",
            "// a comment first\nconst n: number = 1;\n// and another\nthrow new Error('boom ' + n);\n",
        );
        let bundle = bundle_test_entry(&entry).expect("bundle");
        for shift in 0..=2 {
            let result = run_under_node(&dir, &bundle, shift);
            let stack = result["error"]
                .as_str()
                .unwrap_or_else(|| panic!("shift {shift}: {result}"));
            let (_, primary) = bundle.remap_stack(stack);
            let primary = primary.unwrap_or_else(|| panic!("shift {shift}: unmapped {stack}"));
            assert_eq!(
                (primary.source.as_str(), primary.line),
                ("flow.test.ts", 4),
                "shift {shift}"
            );
        }
    }

    #[test]
    fn rejects_an_eval_function_that_closes_over_the_spec() {
        let dir = project();
        write(
            &dir,
            "tests/helper.ts",
            "import type { Fixture } from '@lingxia/test';\nexport const label = 'x';\nexport const read = (t: Fixture) => t.app.view.eval(() => label);\n",
        );
        let entry = write(
            &dir,
            "tests/a.test.ts",
            "import { read } from './helper';\nconst name = 'Ada';\nconst t: any = {};\nread(t);\nt.app.logic.eval(() => name);\n",
        );
        let error = format!(
            "{:#}",
            bundle_test_entry(&entry).err().expect("expected error")
        );
        assert!(error.contains("closes over `"), "{error}");
        // Imported helpers are checked in their own file, dependencies are not.
        write(
            &dir,
            "node_modules/pkg/index.js",
            "const label = 'x';\nexport const read = (view) => view.eval(() => label);\n",
        );
        write(
            &dir,
            "node_modules/pkg/package.json",
            r#"{ "name": "pkg", "type": "module", "exports": { ".": "./index.js" } }"#,
        );
        let clean = write(
            &dir,
            "tests/b.test.ts",
            "import { read } from 'pkg';\nvoid read;\n",
        );
        bundle_test_entry(&clean).expect("a dependency's evals are its own business");
    }

    #[test]
    fn rejects_dynamic_import() {
        let dir = project();
        let entry = write(&dir, "flow.ts", "const x = 1;\nawait import('./other');\n");
        let error = bundle_test_entry(&entry)
            .err()
            .expect("expected error")
            .to_string();
        assert!(error.contains("Dynamic import()"), "{error}");
        assert!(error.contains("flow.ts:2:"), "{error}");
    }

    #[test]
    fn rejects_node_builtins() {
        let dir = project();
        let entry = write(&dir, "flow.ts", "import { readFileSync } from 'node:fs';\n");
        let error = bundle_test_entry(&entry)
            .err()
            .expect("expected error")
            .to_string();
        assert!(error.contains("built-in"), "{error}");

        let entry = write(&dir, "flow2.ts", "import * as path from 'path';\n");
        let error = bundle_test_entry(&entry)
            .err()
            .expect("expected error")
            .to_string();
        assert!(error.contains("built-in"), "{error}");
    }

    #[test]
    fn rejects_circular_imports() {
        let dir = project();
        write(&dir, "a.ts", "import './b';\nexport const a = 1;\n");
        write(&dir, "b.ts", "import './a';\nexport const b = 2;\n");
        let entry = write(&dir, "flow.ts", "import './a';\n");
        let error = bundle_test_entry(&entry)
            .err()
            .expect("expected error")
            .to_string();
        assert!(error.contains("Circular"), "{error}");
    }

    #[test]
    fn rejects_oversized_bundles() {
        let dir = project();
        let big = format!("const s = \"{}\";\n", "x".repeat(MAX_BUNDLE_BYTES));
        let entry = write(&dir, "flow.ts", &big);
        let error = bundle_test_entry(&entry)
            .err()
            .expect("expected error")
            .to_string();
        assert!(error.contains("limit"), "{error}");
    }

    #[test]
    fn line_counts_survive_multiline_imports() {
        let dir = project();
        write(
            &dir,
            "dep.ts",
            "export const one = 1;\nexport const two = 2;\n",
        );
        let entry = write(
            &dir,
            "flow.ts",
            "import {\n  one,\n  two,\n} from './dep';\nthrow new Error('after-imports:' + one + two);\n",
        );
        let bundle = bundle_test_entry(&entry).expect("bundle");
        let throw_line_zero_based = bundle
            .code
            .lines()
            .position(|line| line.contains("after-imports"))
            .expect("throw line");
        let stack = format!("at {}:{}:1", bundle.bundle_name, throw_line_zero_based + 1);
        let (_, primary) = bundle.remap_stack(&stack);
        // The multi-line import collapsed to one stub line + padding, so the
        // throw on original line 5 must still map to line 5.
        assert_eq!(primary.expect("mapped").line, 5);
    }

    #[test]
    fn directory_lists_test_files_in_stable_relative_order() {
        let dir = project();
        write(&dir, "z.test.ts", "export {};\n");
        write(&dir, "a.test.ts", "export {};\n");
        write(&dir, "nested/b.test.ts", "export {};\n");
        write(&dir, "skip.ts", "export {};\n");
        write(&dir, "notes.test.js", "export {};\n");

        let files = collect_test_files(dir.path()).expect("collect");
        let root = strip_verbatim(&normalize_path(dir.path()).expect("root"));
        let names = files
            .iter()
            .map(|path| relative_display(&strip_verbatim(path), &root).replace('\\', "/"))
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["a.test.ts", "nested/b.test.ts", "z.test.ts"]);
    }

    #[test]
    fn prefers_lingxia_test_and_falls_back_to_rong() {
        let dir = project();
        let entry = write(&dir, "flow.ts", "export {};\n");
        let bundle = bundle_test_entry(&entry).expect("bundle");
        assert!(bundle.code.contains("__LINGXIA_TEST__"));
        assert!(bundle.code.contains("__RONG_TEST__"));
        assert!(bundle.code.contains("__LINGXIA_TEST_SOURCE_MAP__"));
        assert!(bundle.code.contains("__LINGXIA_CLI_VERSION__"));
        let lingxia = bundle.code.find("__LINGXIA_TEST__ &&").unwrap();
        let rong = bundle.code.find(": globalThis.__RONG_TEST__").unwrap();
        assert!(lingxia < rong);
    }

    #[test]
    fn directory_bundle_imports_every_test_file() {
        let dir = project();
        write(&dir, "one.test.ts", "globalThis.__one = true;\n");
        write(&dir, "two.test.ts", "globalThis.__two = true;\n");
        let bundle = bundle_dir(dir.path()).expect("bundle dir");
        assert!(bundle.code.contains("__one = true"));
        assert!(bundle.code.contains("__two = true"));
        assert!(!dir.path().join(".lxdev-synthetic-entry.ts").exists());
    }

    #[test]
    fn directory_bundle_never_touches_the_former_entry_path() {
        let dir = project();
        write(&dir, "one.test.ts", "globalThis.__one = true;\n");
        // A directory at the old filename makes even a transient write fail.
        let reserved = dir.path().join(".lxdev-synthetic-entry.ts");
        fs::create_dir(&reserved).unwrap();
        fs::write(reserved.join("keep"), "user data").unwrap();
        bundle_dir(dir.path()).expect("bundle without writing an entry");
        write(&dir, "bad.test.ts", "await import('./missing');\n");
        assert!(bundle_dir(dir.path()).is_err());
        assert_eq!(
            fs::read_to_string(reserved.join("keep")).unwrap(),
            "user data"
        );
    }

    #[test]
    fn directory_entries_share_dependencies_and_preserve_source_locations() {
        let dir = project();
        write(
            &dir,
            "helpers/shared.ts",
            "globalThis.__sharedOnce = true;\nexport const value = 7;\n",
        );
        write(
            &dir,
            "tests/a.test.ts",
            "import { value } from '../helpers/shared';\nglobalThis.__first = value;\n",
        );
        write(
            &dir,
            "tests/nested/z.test.ts",
            "import { value } from '../../helpers/shared';\nthrow new Error('nested-' + value);\n",
        );
        let bundle = bundle_dir(&dir.path().join("tests")).expect("bundle directory");
        assert_eq!(bundle.code.matches("__sharedOnce = true").count(), 1);
        assert!(
            bundle.code.find("__sharedOnce = true").unwrap()
                < bundle.code.find("__first =").unwrap()
        );
        assert!(bundle.code.find("__first =").unwrap() < bundle.code.find("nested-").unwrap());
        let line = bundle
            .code
            .lines()
            .position(|line| line.contains("nested-"))
            .unwrap();
        let (_, frame) = bundle.remap_stack(&format!("at {}:{}:1", bundle.bundle_name, line + 1));
        let frame = frame.expect("original source position");
        assert_eq!(frame.source, "tests/nested/z.test.ts");
        assert_eq!(frame.line, 2);
    }

    #[test]
    fn concurrent_directory_bundles_are_identical() {
        let dir = project();
        write(&dir, "one.test.ts", "globalThis.__one = true;\n");
        let bundles = std::thread::scope(|scope| {
            let first = scope.spawn(|| bundle_dir(dir.path()).unwrap().code);
            let second = scope.spawn(|| bundle_dir(dir.path()).unwrap().code);
            (first.join().unwrap(), second.join().unwrap())
        });
        assert_eq!(bundles.0, bundles.1);
    }

    #[test]
    fn still_bundles_rong_fallback_registration() {
        let dir = project();
        write(
            &dir,
            "node_modules/@rongjs/test/package.json",
            r#"{
              "name": "@rongjs/test",
              "type": "module",
              "exports": { ".": { "import": "./src/index.js" } }
            }"#,
        );
        write(
            &dir,
            "node_modules/@rongjs/test/src/runtime.js",
            "globalThis.__RONG_TEST__ = { run: async () => ({ total: 0, passed: 0, failed: 0, skipped: 0, duration_ms: 0, cases: [] }) };\n",
        );
        write(
            &dir,
            "node_modules/@rongjs/test/src/index.js",
            "import './runtime.js';\nexport const test = (name, run) => void [name, run];\n",
        );
        let entry = write(
            &dir,
            "flow.ts",
            "import { test } from '@rongjs/test';\ntest('works', async () => {});\n",
        );
        let bundle = bundle_test_entry(&entry).expect("bundle rong");
        assert!(
            bundle.code.find("__RONG_TEST_HOST__").unwrap()
                < bundle.code.find("globalThis.__RONG_TEST__ =").unwrap()
        );
    }
}
