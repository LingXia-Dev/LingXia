//! Native Rust Oxc JSX/TS/ESM/CJS bundler driving the embedded GPU View compiler.
//!
//! Replaces `esbuild` in `packages/lingxia-view/compiler` with `oxc_parser`, `oxc_resolver`,
//! `oxc_transformer`, `oxc_codegen`, `oxc_minifier`, and `oxc_sourcemap`, using a non-reentrant
//! step state machine (`bundleStart` / `bundleStep` / `bundleResolve` / `bundleDrop`) so async
//! JS `onResolve` / `onLoad` plugins run natively on the engine's microtask loop.

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use oxc_allocator::{Allocator, CloneIn};
use oxc_ast::ast::{
    BindingPattern, Declaration, ExportDefaultDeclarationKind, Expression,
    ImportDeclarationSpecifier, ImportOrExportKind, ModuleExportName, Statement,
};
use oxc_ast_visit::{VisitMut, walk_mut};
use oxc_codegen::{Codegen, CodegenOptions};
use oxc_minifier::{CompressOptions, MangleOptions, Minifier, MinifierOptions};
use oxc_parser::Parser;
use oxc_resolver::{
    ResolveOptions, Resolver, TsconfigDiscovery, TsconfigOptions, TsconfigReferences,
};
use oxc_semantic::SemanticBuilder;
use oxc_sourcemap::{ConcatSourceMapBuilder, SourceMap};
use oxc_span::{GetSpan, SourceType};
use oxc_transformer::{JsxOptions, JsxRuntime, TransformOptions, Transformer};
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

type RewrittenEsmModule = (
    String,
    Vec<(String, String)>,
    Vec<String>,
    HashMap<String, String>,
);

const RUNTIME_PRELUDE: &str = r#"var __defProp = Object.defineProperty;
var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
var __getOwnPropNames = Object.getOwnPropertyNames;
var __hasOwnProp = Object.prototype.hasOwnProperty;
var __esm = (fn, res) => function __init() { return fn && (res = (0, fn[__getOwnPropNames(fn)[0]])(fn = 0)), res; };
var __commonJS = (cb, mod) => function __require() { return mod || (0, cb[__getOwnPropNames(cb)[0]])((mod = { exports: {} }).exports, mod), mod.exports; };
var __export = (target, all) => { for (var name in all) __defProp(target, name, { get: all[name], enumerable: true }); };
var __copyProps = (to, from, except, desc) => {
  if (from && typeof from === "object" || typeof from === "function") {
    for (let key of __getOwnPropNames(from))
      if (!__hasOwnProp.call(to, key) && key !== except)
        __defProp(to, key, { get: () => from[key], enumerable: !(desc = __getOwnPropDesc(from, key)) || desc.enumerable });
  }
  return to;
};
var __reExport = (target, mod, secondTarget) => (__copyProps(target, mod, "default"), secondTarget && __copyProps(secondTarget, mod, "default"));
var __toESM = (mod, isNodeMode, target) => (target = mod != null ? Object.create(Object.getPrototypeOf(mod)) : {}, __copyProps(isNodeMode || !mod || !mod.__esModule ? __defProp(target, "default", { value: mod, enumerable: true }) : target, mod));
"#;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BundleRequest {
    pub stdin: Option<StdinInput>,
    pub entry_points: Option<Vec<String>>,
    #[serde(default)]
    #[allow(dead_code)]
    pub bundle: bool,
    #[serde(default)]
    #[allow(dead_code)]
    pub splitting: bool,
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default)]
    pub minify: bool,
    #[serde(default)]
    pub metafile: bool,
    pub sourcemap: Option<String>,
    #[serde(default)]
    pub external: Vec<String>,
    #[serde(default = "default_jsx_factory")]
    pub jsx_factory: String,
    #[serde(default = "default_jsx_fragment")]
    pub jsx_fragment: String,
    #[serde(default)]
    pub inject: Vec<String>,
    #[allow(dead_code)]
    pub outdir: Option<String>,
    pub outfile: Option<String>,
    pub abs_working_dir: Option<String>,
    pub tsconfig_raw: Option<serde_json::Value>,
    #[serde(default)]
    pub has_resolve_plugins: bool,
    #[serde(default)]
    pub has_load_plugins: bool,
    #[serde(default)]
    pub resolve_filters: Option<Vec<RawPluginFilter>>,
    #[serde(default)]
    pub load_filters: Option<Vec<RawPluginFilter>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawPluginFilter {
    pub source: String,
    #[serde(default)]
    pub flags: String,
    #[serde(default)]
    pub namespace: String,
}

fn default_format() -> String {
    "esm".to_string()
}
fn default_jsx_factory() -> String {
    "h".to_string()
}
fn default_jsx_fragment() -> String {
    "Fragment".to_string()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StdinInput {
    pub contents: String,
    pub resolve_dir: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PluginResolveReply {
    path: Option<String>,
    namespace: Option<String>,
    #[serde(default)]
    external: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PluginLoadReply {
    contents: Option<String>,
    loader: Option<String>,
    resolve_dir: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum StepOutput {
    OnResolve { args: OnResolveArgs },
    OnLoad { args: OnLoadArgs },
    Done { result: BundleResult },
    Error { message: String },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OnResolveArgs {
    pub path: String,
    pub importer: String,
    pub namespace: String,
    pub resolve_dir: String,
    pub kind: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OnLoadArgs {
    pub path: String,
    pub namespace: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BundleResult {
    pub output_files: Vec<OutputFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metafile: Option<Metafile>,
}

#[derive(Debug, Serialize)]
pub(crate) struct OutputFile {
    pub path: String,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct Metafile {
    pub inputs: BTreeMap<String, MetaInput>,
    pub outputs: BTreeMap<String, MetaOutput>,
}

#[derive(Debug, Serialize)]
pub(crate) struct MetaInput {
    pub bytes: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    pub imports: Vec<MetaImport>,
}

#[derive(Debug, Serialize)]
pub(crate) struct MetaImport {
    pub path: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub external: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MetaOutput {
    pub bytes: usize,
    pub inputs: BTreeMap<String, MetaOutputInput>,
    pub exports: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry_point: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MetaOutputInput {
    pub bytes_in_output: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ModuleKey {
    namespace: String,
    path: String,
}

#[derive(Debug, Clone)]
enum ResolvedDep {
    External(String),
    Module(ModuleKey),
}

#[derive(Debug, Clone)]
enum PendingOp {
    LoadModule {
        key: ModuleKey,
        resolve_dir: String,
    },
    ResolveImport {
        parent_idx: usize,
        import_idx: usize,
        specifier: String,
        resolve_dir: String,
        importer: String,
        namespace: String,
        kind: String,
    },
}

#[derive(Debug, Clone)]
struct ModuleImportSpec {
    specifier: String,
    kind: String,
    resolved: Option<ResolvedDep>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ModuleFormat {
    Esm,
    Cjs,
    Json,
    Empty,
}

#[derive(Debug, Clone)]
struct LoadedModule {
    key: ModuleKey,
    resolve_dir: String,
    loader: String,
    source: String,
    input_sourcemap_json: Option<String>,
    format: ModuleFormat,
    imports: Vec<ModuleImportSpec>,
    direct_exports: Vec<String>,
    star_export_indices: Vec<usize>,
    cjs_require_spans: Vec<(usize, usize, usize)>,
}

#[derive(Debug, Clone)]
enum FilterMatcher {
    Regex(Regex),
    AlwaysMatch,
}

impl FilterMatcher {
    fn is_match(&self, text: &str) -> bool {
        match self {
            Self::Regex(re) => re.is_match(text),
            Self::AlwaysMatch => true,
        }
    }
}

#[derive(Debug, Clone)]
struct CompiledPluginFilter {
    namespace: String,
    matcher: FilterMatcher,
}

fn compile_plugin_filter(raw: &RawPluginFilter) -> CompiledPluginFilter {
    // Fall back to JS evaluation for stateful flags (`g`, `y`), `v` sets, or negated character
    // classes / word boundaries whose ASCII vs Unicode semantics can differ without `/u`.
    let mut case_insensitive = false;
    let mut multi_line = false;
    let mut dot_matches_new_line = false;
    let mut unsupported_flag = false;
    for ch in raw.flags.chars() {
        match ch {
            'i' => case_insensitive = true,
            'm' => multi_line = true,
            's' => dot_matches_new_line = true,
            'u' => {}
            _ => {
                unsupported_flag = true;
                break;
            }
        }
    }
    let has_divergent_escape = ["\\D", "\\W", "\\S", "\\s", "\\b", "\\B"]
        .iter()
        .any(|needle| raw.source.contains(needle));
    let matcher = if unsupported_flag || has_divergent_escape || raw.source == ".*" {
        FilterMatcher::AlwaysMatch
    } else {
        let mut builder = RegexBuilder::new(&raw.source);
        builder
            .case_insensitive(case_insensitive)
            .multi_line(multi_line)
            .dot_matches_new_line(dot_matches_new_line);
        match builder.build() {
            Ok(re) => FilterMatcher::Regex(re),
            Err(_) => FilterMatcher::AlwaysMatch,
        }
    };
    CompiledPluginFilter {
        namespace: raw.namespace.clone(),
        matcher,
    }
}

#[derive(Debug, Clone)]
struct CachedParsedModule {
    source: String,
    input_sourcemap_json: Option<String>,
    format: ModuleFormat,
    imports: Vec<ModuleImportSpec>,
    direct_exports: Vec<String>,
    star_export_indices: Vec<usize>,
    cjs_require_spans: Vec<(usize, usize, usize)>,
}

type ResolutionKey = (PathBuf, String, String, String);

/// Ephemeral per-`buildPages` cache shared across all bundler sessions and `__lxHost` calls in a
/// single build run, then cleared on exit so subsequent `lingxia dev` rebuilds always see fresh files.
#[derive(Default)]
pub(crate) struct BuildCache {
    resolvers: HashMap<(PathBuf, String), Arc<Resolver>>,
    resolutions: HashMap<ResolutionKey, Option<String>>,
    disk_files: HashMap<String, String>,
    parsed_modules: HashMap<(String, String), CachedParsedModule>,
    transpiled: HashMap<[u8; 32], (String, Option<String>)>,
    pub(crate) estree_json: HashMap<(u8, [u8; 32]), String>,
}

impl BuildCache {
    pub(crate) fn clear(&mut self) {
        self.resolvers.clear();
        self.resolutions.clear();
        self.disk_files.clear();
        self.parsed_modules.clear();
        self.transpiled.clear();
        self.estree_json.clear();
    }

    pub(crate) fn read_file_utf8(&mut self, path: &Path) -> std::io::Result<String> {
        let key = path_cache_key(path);
        if let Some(cached) = self.disk_files.get(&key) {
            return Ok(cached.clone());
        }
        let content = fs::read_to_string(path)?;
        self.disk_files.insert(key, content.clone());
        Ok(content)
    }

    pub(crate) fn invalidate_path(&mut self, path: &Path) {
        let key = path_cache_key(path);
        let prefix = format!("{key}{}", std::path::MAIN_SEPARATOR);
        self.disk_files
            .retain(|k, _| k != &key && !k.starts_with(&prefix));
        self.parsed_modules
            .retain(|(k, _), _| k != &key && !k.starts_with(&prefix));
        // Keep positive resolutions pointing to unaffected source/package files so writing each
        // built page (`dist/pages/*.js`) does not wipe resolutions for subsequent pages.
        self.resolutions.retain(|_, resolved| {
            resolved.as_deref().is_some_and(|target| {
                let tk = path_cache_key(Path::new(target));
                tk != key && !tk.starts_with(&prefix)
            })
        });
        for resolver in self.resolvers.values() {
            resolver.clear_cache();
        }
    }

    fn resolver_for(
        &mut self,
        working_dir: &Path,
        tsconfig_key: &str,
        tsconfig_raw: Option<&serde_json::Value>,
    ) -> Arc<Resolver> {
        self.resolvers
            .entry((working_dir.to_path_buf(), tsconfig_key.to_string()))
            .or_insert_with(|| Arc::new(build_resolver(working_dir, tsconfig_raw)))
            .clone()
    }
}

pub(crate) fn path_cache_key(path: &Path) -> String {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let norm = normalize_path_lexically(&abs)
        .to_string_lossy()
        .into_owned();
    if cfg!(windows) {
        norm.to_lowercase()
    } else {
        norm
    }
}

fn normalize_path_lexically(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

enum State {
    Idle,
    WaitingLoad {
        key: ModuleKey,
        resolve_dir: String,
    },
    WaitingResolve {
        parent_idx: usize,
        import_idx: usize,
        specifier: String,
        resolve_dir: String,
    },
    Finished,
}

pub(crate) struct BundlerSession {
    req: BundleRequest,
    working_dir: PathBuf,
    tsconfig_key: String,
    resolver: Arc<Resolver>,
    resolve_filters: Option<Vec<CompiledPluginFilter>>,
    load_filters: Option<Vec<CompiledPluginFilter>>,
    state: State,
    queue: VecDeque<PendingOp>,
    modules: Vec<LoadedModule>,
    module_index: HashMap<ModuleKey, usize>,
    entry_indices: Vec<usize>,
    inject_indices: Vec<usize>,
    inject_bindings: Vec<(String, usize)>,
    meta_only: bool,
}

impl BundlerSession {
    pub(crate) fn new(req: BundleRequest, cache: &mut BuildCache) -> Result<Self> {
        let working_dir = req
            .abs_working_dir
            .as_deref()
            .map(PathBuf::from)
            .or_else(|| req.stdin.as_ref().map(|s| PathBuf::from(&s.resolve_dir)))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));

        let tsconfig_key = req
            .tsconfig_raw
            .as_ref()
            .and_then(|v| serde_json::to_string(v).ok())
            .unwrap_or_default();
        let resolver = cache.resolver_for(&working_dir, &tsconfig_key, req.tsconfig_raw.as_ref());
        let resolve_filters = req
            .resolve_filters
            .as_ref()
            .map(|list| list.iter().map(compile_plugin_filter).collect());
        let load_filters = req
            .load_filters
            .as_ref()
            .map(|list| list.iter().map(compile_plugin_filter).collect());
        // `discoverSharedPackages` (`scan` and `exportScan`) uses `entryPoints` + `metafile: true`
        // + `format: 'esm'` and never reads `outputFiles` — skip expensive codegen/minification.
        let meta_only = req.stdin.is_none() && req.entry_points.is_some() && req.metafile;

        let mut session = Self {
            req,
            working_dir,
            tsconfig_key,
            resolver,
            resolve_filters,
            load_filters,
            state: State::Idle,
            queue: VecDeque::new(),
            modules: Vec::new(),
            module_index: HashMap::new(),
            entry_indices: Vec::new(),
            inject_indices: Vec::new(),
            inject_bindings: Vec::new(),
            meta_only,
        };

        // Enqueue inject modules first so their exported names are known before codegen.
        let injects = session.req.inject.clone();
        for inj in injects {
            let abs = resolve_path_against(&session.working_dir, &inj);
            let dir = abs
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| session.working_dir.to_string_lossy().into_owned());
            let key = ModuleKey {
                namespace: "file".to_string(),
                path: abs.to_string_lossy().into_owned(),
            };
            let idx = session.ensure_module_slot(key.clone(), dir.clone());
            session.inject_indices.push(idx);
            session.queue.push_back(PendingOp::LoadModule {
                key,
                resolve_dir: dir,
            });
        }

        if let Some(stdin) = session.req.stdin.take() {
            let key = ModuleKey {
                namespace: "file".to_string(),
                path: "<stdin>".to_string(),
            };
            let idx = session.ensure_module_slot(key.clone(), stdin.resolve_dir.clone());
            session.entry_indices.push(idx);
            session.populate_module(idx, stdin.contents, "tsx".to_string(), stdin.resolve_dir)?;
        } else if let Some(entries) = session.req.entry_points.clone() {
            for ep in entries {
                let abs = resolve_path_against(&session.working_dir, &ep);
                let dir = abs
                    .parent()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|| session.working_dir.to_string_lossy().into_owned());
                let key = ModuleKey {
                    namespace: "file".to_string(),
                    path: abs.to_string_lossy().into_owned(),
                };
                let idx = session.ensure_module_slot(key.clone(), dir.clone());
                session.entry_indices.push(idx);
                session.queue.push_back(PendingOp::LoadModule {
                    key,
                    resolve_dir: dir,
                });
            }
        }

        Ok(session)
    }

    pub(crate) fn resolve_native(
        &self,
        specifier: &str,
        resolve_dir: &str,
        cache: &mut BuildCache,
    ) -> Result<Option<String>> {
        if self.is_external(specifier) {
            return Ok(None);
        }
        let dir_key = if resolve_dir.is_empty() {
            self.working_dir.to_string_lossy().into_owned()
        } else {
            resolve_dir.to_string()
        };
        let cache_key = (
            self.working_dir.clone(),
            self.tsconfig_key.clone(),
            dir_key,
            specifier.to_string(),
        );
        if let Some(cached) = cache.resolutions.get(&cache_key) {
            return Ok(cached.clone());
        }
        let dir = if resolve_dir.is_empty() {
            &self.working_dir
        } else {
            Path::new(resolve_dir)
        };
        let resolved = match self.resolver.resolve(dir, specifier) {
            Ok(res) => Some(res.path().to_string_lossy().into_owned()),
            Err(_) => {
                // Fallback for direct file paths or relative CSS/JSON files.
                if specifier.starts_with('.') || Path::new(specifier).is_absolute() {
                    let cand = resolve_path_against(dir, specifier);
                    cand.is_file().then(|| cand.to_string_lossy().into_owned())
                } else {
                    None
                }
            }
        };
        cache.resolutions.insert(cache_key, resolved.clone());
        Ok(resolved)
    }

    fn should_call_resolve_plugins(&self, specifier: &str, namespace: &str) -> bool {
        if !self.req.has_resolve_plugins {
            return false;
        }
        let Some(filters) = &self.resolve_filters else {
            return true;
        };
        let effective_ns = if namespace.is_empty() {
            "file"
        } else {
            namespace
        };
        filters.iter().any(|f| {
            (f.namespace.is_empty() || f.namespace == effective_ns) && f.matcher.is_match(specifier)
        })
    }

    fn should_call_load_plugins(&self, path: &str, namespace: &str) -> bool {
        if !self.req.has_load_plugins {
            return false;
        }
        let Some(filters) = &self.load_filters else {
            return true;
        };
        let effective_ns = if namespace.is_empty() {
            "file"
        } else {
            namespace
        };
        filters.iter().any(|f| {
            let ns_ok = if f.namespace.is_empty() {
                effective_ns == "file"
            } else {
                f.namespace == effective_ns
            };
            ns_ok && f.matcher.is_match(path)
        })
    }

    fn is_external(&self, specifier: &str) -> bool {
        for pat in &self.req.external {
            if pat == specifier {
                return true;
            }
            if let Some(prefix) = pat.strip_suffix('*')
                && specifier.starts_with(prefix)
            {
                return true;
            }
        }
        false
    }

    fn ensure_module_slot(&mut self, key: ModuleKey, resolve_dir: String) -> usize {
        if let Some(&idx) = self.module_index.get(&key) {
            return idx;
        }
        let idx = self.modules.len();
        self.modules.push(LoadedModule {
            key: key.clone(),
            resolve_dir,
            loader: String::new(),
            source: String::new(),
            input_sourcemap_json: None,
            format: ModuleFormat::Empty,
            imports: Vec::new(),
            direct_exports: Vec::new(),
            star_export_indices: Vec::new(),
            cjs_require_spans: Vec::new(),
        });
        self.module_index.insert(key, idx);
        idx
    }

    pub(crate) fn step(&mut self, reply_json: &str, cache: &mut BuildCache) -> StepOutput {
        match self.step_inner(reply_json, cache) {
            Ok(out) => out,
            Err(err) => {
                self.state = State::Finished;
                StepOutput::Error {
                    message: format!("{err:#}"),
                }
            }
        }
    }

    fn step_inner(&mut self, reply_json: &str, cache: &mut BuildCache) -> Result<StepOutput> {
        // 1. Handle reply from previous plugin call.
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Idle => {}
            State::Finished => {
                bail!("Bundler session already finished");
            }
            State::WaitingLoad { key, resolve_dir } => {
                let idx = *self
                    .module_index
                    .get(&key)
                    .ok_or_else(|| anyhow!("missing module slot for {}", key.path))?;
                let reply: Option<PluginLoadReply> = if reply_json.is_empty() {
                    None
                } else {
                    serde_json::from_str(reply_json).context("parse onLoad reply")?
                };
                if let Some(rep) = reply
                    && let Some(contents) = rep.contents
                {
                    let loader = rep.loader.unwrap_or_else(|| infer_loader(&key.path));
                    let rdir = rep.resolve_dir.unwrap_or(resolve_dir);
                    self.populate_module(idx, contents, loader, rdir)?;
                } else {
                    self.populate_module_from_disk(idx, &key.path, resolve_dir, cache)?;
                }
            }
            State::WaitingResolve {
                parent_idx,
                import_idx,
                specifier,
                resolve_dir,
            } => {
                let reply: Option<PluginResolveReply> = if reply_json.is_empty() {
                    None
                } else {
                    serde_json::from_str(reply_json).context("parse onResolve reply")?
                };
                if let Some(rep) = reply {
                    if rep.external {
                        let ext_path = rep.path.unwrap_or(specifier);
                        self.modules[parent_idx].imports[import_idx].resolved =
                            Some(ResolvedDep::External(ext_path));
                    } else if let Some(path) = rep.path {
                        let ns = rep.namespace.unwrap_or_else(|| "file".to_string());
                        let next_dir = if ns == "file" {
                            Path::new(&path)
                                .parent()
                                .map(|p| p.to_string_lossy().into_owned())
                                .unwrap_or_else(|| resolve_dir.clone())
                        } else {
                            resolve_dir.clone()
                        };
                        self.attach_resolved_module(parent_idx, import_idx, ns, path, next_dir);
                    } else {
                        self.resolve_import_natively(
                            parent_idx,
                            import_idx,
                            &specifier,
                            &resolve_dir,
                            cache,
                        )?;
                    }
                } else {
                    self.resolve_import_natively(
                        parent_idx,
                        import_idx,
                        &specifier,
                        &resolve_dir,
                        cache,
                    )?;
                }
            }
        }

        // 2. Drain queue until next plugin call or completion.
        while let Some(op) = self.queue.pop_front() {
            match op {
                PendingOp::LoadModule { key, resolve_dir } => {
                    let idx = *self
                        .module_index
                        .get(&key)
                        .ok_or_else(|| anyhow!("missing module slot"))?;
                    if !self.modules[idx].loader.is_empty() {
                        continue;
                    }
                    if self.should_call_load_plugins(&key.path, &key.namespace) {
                        self.state = State::WaitingLoad {
                            key: key.clone(),
                            resolve_dir,
                        };
                        return Ok(StepOutput::OnLoad {
                            args: OnLoadArgs {
                                path: key.path,
                                namespace: key.namespace,
                            },
                        });
                    }
                    self.populate_module_from_disk(idx, &key.path, resolve_dir, cache)?;
                }
                PendingOp::ResolveImport {
                    parent_idx,
                    import_idx,
                    specifier,
                    resolve_dir,
                    importer,
                    namespace,
                    kind,
                } => {
                    if self.is_external(&specifier) {
                        self.modules[parent_idx].imports[import_idx].resolved =
                            Some(ResolvedDep::External(specifier));
                        continue;
                    }
                    if self.should_call_resolve_plugins(&specifier, &namespace) {
                        self.state = State::WaitingResolve {
                            parent_idx,
                            import_idx,
                            specifier: specifier.clone(),
                            resolve_dir: resolve_dir.clone(),
                        };
                        return Ok(StepOutput::OnResolve {
                            args: OnResolveArgs {
                                path: specifier,
                                importer,
                                namespace,
                                resolve_dir,
                                kind,
                            },
                        });
                    }
                    self.resolve_import_natively(
                        parent_idx,
                        import_idx,
                        &specifier,
                        &resolve_dir,
                        cache,
                    )?;
                }
            }
        }

        // 3. All modules loaded and resolved — emit output + metafile!
        self.state = State::Finished;
        let result = self.finish(cache)?;
        Ok(StepOutput::Done { result })
    }

    fn populate_module_from_disk(
        &mut self,
        idx: usize,
        path: &str,
        fallback_resolve_dir: String,
        cache: &mut BuildCache,
    ) -> Result<()> {
        let disk_path = Path::new(path);
        let loader = infer_loader(path);
        let rdir = disk_path
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or(fallback_resolve_dir);
        let parsed_key = (path_cache_key(disk_path), loader.clone());
        if let Some(cached) = cache.parsed_modules.get(&parsed_key).cloned() {
            self.apply_cached_module(idx, cached, loader, rdir);
            return Ok(());
        }
        let contents = cache
            .read_file_utf8(disk_path)
            .with_context(|| format!("Could not read {path}"))?;
        self.populate_module(idx, contents, loader, rdir)?;
        cache.parsed_modules.insert(
            parsed_key,
            CachedParsedModule {
                source: self.modules[idx].source.clone(),
                input_sourcemap_json: self.modules[idx].input_sourcemap_json.clone(),
                format: self.modules[idx].format.clone(),
                imports: self.modules[idx].imports.clone(),
                direct_exports: self.modules[idx].direct_exports.clone(),
                star_export_indices: self.modules[idx].star_export_indices.clone(),
                cjs_require_spans: self.modules[idx].cjs_require_spans.clone(),
            },
        );
        Ok(())
    }

    fn apply_cached_module(
        &mut self,
        idx: usize,
        cached: CachedParsedModule,
        loader: String,
        resolve_dir: String,
    ) {
        self.modules[idx].loader = loader;
        self.modules[idx].resolve_dir = resolve_dir.clone();
        self.modules[idx].input_sourcemap_json = cached.input_sourcemap_json;
        self.modules[idx].format = cached.format;
        self.modules[idx].source = cached.source;
        self.modules[idx].direct_exports = cached.direct_exports;
        self.modules[idx].star_export_indices = cached.star_export_indices;
        self.modules[idx].cjs_require_spans = cached.cjs_require_spans;

        if self.inject_indices.contains(&idx) {
            for name in &self.modules[idx].direct_exports {
                if name != "default" {
                    self.inject_bindings.push((name.clone(), idx));
                }
            }
        }

        let importer = self.modules[idx].key.path.clone();
        let namespace = self.modules[idx].key.namespace.clone();
        for (import_idx, imp) in cached.imports.iter().enumerate() {
            self.queue.push_back(PendingOp::ResolveImport {
                parent_idx: idx,
                import_idx,
                specifier: imp.specifier.clone(),
                resolve_dir: resolve_dir.clone(),
                importer: importer.clone(),
                namespace: namespace.clone(),
                kind: imp.kind.clone(),
            });
        }
        self.modules[idx].imports = cached.imports;
    }

    fn resolve_import_natively(
        &mut self,
        parent_idx: usize,
        import_idx: usize,
        specifier: &str,
        resolve_dir: &str,
        cache: &mut BuildCache,
    ) -> Result<()> {
        if self.is_external(specifier) {
            self.modules[parent_idx].imports[import_idx].resolved =
                Some(ResolvedDep::External(specifier.to_string()));
            return Ok(());
        }
        let Some(resolved) = self.resolve_native(specifier, resolve_dir, cache)? else {
            // An `import()` the build cannot resolve stays in the code and rejects when it runs.
            if self.modules[parent_idx].imports[import_idx].kind == DYNAMIC_IMPORT {
                return Ok(());
            }
            let importer = &self.modules[parent_idx].key.path;
            bail!("Could not resolve {specifier:?} from {importer}");
        };
        let next_dir = Path::new(&resolved)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| resolve_dir.to_string());
        self.attach_resolved_module(
            parent_idx,
            import_idx,
            "file".to_string(),
            resolved,
            next_dir,
        );
        Ok(())
    }

    fn attach_resolved_module(
        &mut self,
        parent_idx: usize,
        import_idx: usize,
        namespace: String,
        path: String,
        resolve_dir: String,
    ) {
        let key = ModuleKey { namespace, path };
        let is_new = !self.module_index.contains_key(&key);
        let _child_idx = self.ensure_module_slot(key.clone(), resolve_dir.clone());
        self.modules[parent_idx].imports[import_idx].resolved =
            Some(ResolvedDep::Module(key.clone()));
        if is_new {
            self.queue
                .push_back(PendingOp::LoadModule { key, resolve_dir });
        }
    }

    fn populate_module(
        &mut self,
        idx: usize,
        raw_source: String,
        loader: String,
        resolve_dir: String,
    ) -> Result<()> {
        let (source, input_sourcemap_json) = extract_inline_sourcemap(raw_source);
        self.modules[idx].loader = loader.clone();
        self.modules[idx].resolve_dir = resolve_dir.clone();
        self.modules[idx].input_sourcemap_json = input_sourcemap_json;

        if loader == "json" {
            self.modules[idx].format = ModuleFormat::Json;
            self.modules[idx].source = source;
            return Ok(());
        }
        if loader == "css" || source.trim().is_empty() {
            self.modules[idx].format = ModuleFormat::Empty;
            self.modules[idx].source = source;
            return Ok(());
        }

        let source_type = source_type_for_loader(&loader);
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, &source, source_type).parse();
        if !parsed.diagnostics.is_empty() {
            let path = &self.modules[idx].key.path;
            let msgs: Vec<String> = parsed.diagnostics.iter().map(|d| d.to_string()).collect();
            bail!("{path}: {}", msgs.join("\n"));
        }

        let program = &parsed.program;
        let has_esm = program.body.iter().any(|stmt| {
            matches!(
                stmt,
                Statement::ImportDeclaration(_)
                    | Statement::ExportAllDeclaration(_)
                    | Statement::ExportDefaultDeclaration(_)
                    | Statement::ExportNamedDeclaration(_)
                    | Statement::ExportFromDeclaration(_)
                    | Statement::ExportDeclaration(_)
            )
        });

        let is_cjs = if has_esm {
            false
        } else if self.modules[idx].key.path.ends_with(".cjs") {
            true
        } else {
            source.contains("module.exports")
                || source.contains("exports.")
                || source.contains("require(")
        };

        let mut imports = Vec::new();
        let mut direct_exports = Vec::new();
        let mut star_export_indices = Vec::new();
        let mut cjs_require_spans = Vec::new();

        if !is_cjs {
            for stmt in &program.body {
                match stmt {
                    Statement::ImportDeclaration(decl) => {
                        let type_only = decl.import_kind == ImportOrExportKind::Type
                            || decl.specifiers.as_ref().is_some_and(|specs| {
                                !specs.is_empty()
                                    && specs.iter().all(|s| match s {
                                        ImportDeclarationSpecifier::ImportSpecifier(sp) => {
                                            sp.import_kind == ImportOrExportKind::Type
                                        }
                                        _ => false,
                                    })
                            });
                        if !type_only && let Some(specifier) = decl.source.value.as_str() {
                            imports.push(ModuleImportSpec {
                                specifier: specifier.to_string(),
                                kind: "import-statement".to_string(),
                                resolved: None,
                            });
                        }
                    }
                    Statement::ExportFromDeclaration(decl) => {
                        let has_val = decl.export_kind != ImportOrExportKind::Type
                            && decl
                                .specifiers
                                .iter()
                                .any(|s| s.export_kind != ImportOrExportKind::Type);
                        if has_val {
                            if let Some(specifier) = decl.source.value.as_str() {
                                imports.push(ModuleImportSpec {
                                    specifier: specifier.to_string(),
                                    kind: "import-statement".to_string(),
                                    resolved: None,
                                });
                            }
                            for s in &decl.specifiers {
                                if s.export_kind != ImportOrExportKind::Type
                                    && let Some(name) = export_name(&s.exported)
                                {
                                    push_unique(&mut direct_exports, name);
                                }
                            }
                        }
                    }
                    Statement::ExportAllDeclaration(decl) => {
                        if decl.export_kind != ImportOrExportKind::Type
                            && let Some(specifier) = decl.source.value.as_str()
                        {
                            let imp_idx = imports.len();
                            imports.push(ModuleImportSpec {
                                specifier: specifier.to_string(),
                                kind: "import-statement".to_string(),
                                resolved: None,
                            });
                            if let Some(exported) = &decl.exported {
                                if let Some(name) = export_name(exported) {
                                    push_unique(&mut direct_exports, name);
                                }
                            } else {
                                star_export_indices.push(imp_idx);
                            }
                        }
                    }
                    Statement::ExportDeclaration(decl) => {
                        collect_decl_export_names(&decl.declaration, &mut direct_exports);
                    }
                    Statement::ExportNamedDeclaration(decl) => {
                        if decl.export_kind != ImportOrExportKind::Type {
                            for s in &decl.specifiers {
                                if s.export_kind != ImportOrExportKind::Type
                                    && let Some(name) = export_name(&s.exported)
                                {
                                    push_unique(&mut direct_exports, name);
                                }
                            }
                        }
                    }
                    Statement::ExportDefaultDeclaration(_) => {
                        push_unique(&mut direct_exports, "default".to_string());
                    }
                    _ => {}
                }
            }
        } else {
            // Collect static `require("...")` calls for CJS modules.
            collect_cjs_requires(program, &mut imports, &mut cjs_require_spans);
        }
        // After the static imports, which the rewrite walks in statement order.
        collect_dynamic_imports(program, &mut imports);

        // If this is an inject module, record its exported bindings.
        if self.inject_indices.contains(&idx) {
            for name in &direct_exports {
                if name != "default" {
                    self.inject_bindings.push((name.clone(), idx));
                }
            }
        }

        let importer = self.modules[idx].key.path.clone();
        let namespace = self.modules[idx].key.namespace.clone();
        for (import_idx, imp) in imports.iter().enumerate() {
            self.queue.push_back(PendingOp::ResolveImport {
                parent_idx: idx,
                import_idx,
                specifier: imp.specifier.clone(),
                resolve_dir: resolve_dir.clone(),
                importer: importer.clone(),
                namespace: namespace.clone(),
                kind: imp.kind.clone(),
            });
        }

        self.modules[idx].format = if is_cjs {
            ModuleFormat::Cjs
        } else {
            ModuleFormat::Esm
        };
        self.modules[idx].source = source;
        self.modules[idx].imports = imports;
        self.modules[idx].direct_exports = direct_exports;
        self.modules[idx].star_export_indices = star_export_indices;
        self.modules[idx].cjs_require_spans = cjs_require_spans;
        Ok(())
    }

    fn finish(&self, cache: &mut BuildCache) -> Result<BundleResult> {
        let metafile = if self.req.metafile {
            Some(self.build_metafile())
        } else {
            None
        };

        if self.meta_only {
            return Ok(BundleResult {
                output_files: Vec::new(),
                metafile,
            });
        }

        let want_map = self.req.sourcemap.as_deref() == Some("external");
        let (code, map_json) = self.emit_bundle(want_map, cache)?;

        let out_path = self.req.outfile.clone().unwrap_or_else(|| {
            self.working_dir
                .join("out.js")
                .to_string_lossy()
                .into_owned()
        });

        let mut output_files = vec![OutputFile {
            path: out_path.clone(),
            text: code,
        }];
        if let Some(map_text) = map_json {
            output_files.push(OutputFile {
                path: format!("{out_path}.map"),
                text: map_text,
            });
        }

        Ok(BundleResult {
            output_files,
            metafile,
        })
    }

    fn build_metafile(&self) -> Metafile {
        let mut inputs = BTreeMap::new();
        for m in &self.modules {
            if m.key.namespace != "file" {
                continue;
            }
            let rel = meta_rel_path(&self.working_dir, &m.key.path);
            let format = match m.format {
                ModuleFormat::Esm => Some("esm".to_string()),
                ModuleFormat::Cjs => Some("cjs".to_string()),
                ModuleFormat::Json | ModuleFormat::Empty => None,
            };
            let mut meta_imports = Vec::new();
            for imp in &m.imports {
                match &imp.resolved {
                    Some(ResolvedDep::External(ext)) => meta_imports.push(MetaImport {
                        path: ext.clone(),
                        kind: imp.kind.clone(),
                        external: true,
                    }),
                    Some(ResolvedDep::Module(dep_key)) if dep_key.namespace == "file" => {
                        meta_imports.push(MetaImport {
                            path: meta_rel_path(&self.working_dir, &dep_key.path),
                            kind: imp.kind.clone(),
                            external: false,
                        });
                    }
                    Some(ResolvedDep::Module(_)) | None => {}
                }
            }
            inputs.insert(
                rel,
                MetaInput {
                    bytes: m.source.len(),
                    format,
                    imports: meta_imports,
                },
            );
        }

        let mut outputs = BTreeMap::new();
        for (i, &entry_idx) in self.entry_indices.iter().enumerate() {
            let reachable = self.collect_reachable(entry_idx);
            let mut out_inputs = BTreeMap::new();
            for r_idx in &reachable {
                let m = &self.modules[*r_idx];
                if m.key.namespace == "file" {
                    out_inputs.insert(
                        meta_rel_path(&self.working_dir, &m.key.path),
                        MetaOutputInput {
                            bytes_in_output: m.source.len(),
                        },
                    );
                }
            }
            let exports = self.collect_all_exports(entry_idx, &mut HashSet::new());
            let entry_point = if self.modules[entry_idx].key.path == "<stdin>" {
                None
            } else {
                Some(meta_rel_path(
                    &self.working_dir,
                    &self.modules[entry_idx].key.path,
                ))
            };
            let out_name = format!("out-{i}.js");
            outputs.insert(
                out_name,
                MetaOutput {
                    bytes: 0,
                    inputs: out_inputs,
                    exports,
                    entry_point,
                },
            );
        }

        Metafile { inputs, outputs }
    }

    fn collect_reachable(&self, start: usize) -> Vec<usize> {
        let mut visited = HashSet::new();
        let mut order = Vec::new();
        let mut stack = vec![start];
        while let Some(idx) = stack.pop() {
            if !visited.insert(idx) {
                continue;
            }
            order.push(idx);
            for imp in &self.modules[idx].imports {
                if let Some(ResolvedDep::Module(key)) = &imp.resolved
                    && let Some(&dep_idx) = self.module_index.get(key)
                {
                    stack.push(dep_idx);
                }
            }
        }
        order
    }

    fn collect_all_exports(&self, idx: usize, seen: &mut HashSet<usize>) -> Vec<String> {
        if !seen.insert(idx) {
            return Vec::new();
        }
        let m = &self.modules[idx];
        let mut names = m.direct_exports.clone();
        for &imp_idx in &m.star_export_indices {
            if let Some(ResolvedDep::Module(key)) = &m.imports[imp_idx].resolved
                && let Some(&dep_idx) = self.module_index.get(key)
            {
                for name in self.collect_all_exports(dep_idx, seen) {
                    if name != "default" {
                        push_unique(&mut names, name);
                    }
                }
            }
        }
        names
    }

    fn emit_bundle(
        &self,
        want_map: bool,
        cache: &mut BuildCache,
    ) -> Result<(String, Option<String>)> {
        let mut out = String::with_capacity(64 * 1024);
        let mut map_entries: Vec<(String, u32)> = Vec::new();

        // Topologically sort modules (dependencies before dependents), including inject modules.
        let mut order = Vec::new();
        let mut visited = HashSet::new();
        for &inj in &self.inject_indices {
            self.topo_visit(inj, &mut visited, &mut order);
        }
        for &entry in &self.entry_indices {
            self.topo_visit(entry, &mut visited, &mut order);
        }

        out.push_str(RUNTIME_PRELUDE);
        // Only scan newly emitted bytes when a source map needs its line offset.
        let mut mapped_through = 0;
        let mut current_line = 0;
        let mut record_map = |out: &str, map: String| {
            current_line += count_newlines(&out[mapped_through..]) as u32;
            mapped_through = out.len();
            map_entries.push((map, current_line));
        };

        // Pre-declare external requires once.
        let mut external_vars: BTreeMap<String, String> = BTreeMap::new();
        for &idx in &order {
            for imp in &self.modules[idx].imports {
                if let Some(ResolvedDep::External(spec)) = &imp.resolved
                    && imp.kind != DYNAMIC_IMPORT
                    && !external_vars.contains_key(spec)
                {
                    let var = format!("__ext_{}", external_vars.len());
                    external_vars.insert(spec.clone(), var);
                }
            }
        }
        for (spec, var) in &external_vars {
            let line = format!("var {var} = require({});\n", serde_json::to_string(spec)?);
            out.push_str(&line);
        }

        // Pre-declare module export objects for ESM modules so circular references work.
        for &idx in &order {
            if self.modules[idx].format == ModuleFormat::Esm {
                let line = format!("var __exp_{idx} = {{}};\n");
                out.push_str(&line);
            }
        }

        // Emit each module definition.
        for &idx in &order {
            let m = &self.modules[idx];
            match m.format {
                ModuleFormat::Empty => {
                    let line = format!(
                        "var __exp_{idx} = {{}};\nvar __init_{idx} = __esm({{ \"\"() {{}} }});\n"
                    );
                    out.push_str(&line);
                }
                ModuleFormat::Json => {
                    let trimmed = m.source.trim();
                    let json_expr = if trimmed.is_empty() { "{}" } else { trimmed };
                    let line = format!(
                        "var __exp_{idx} = {{ default: {json_expr} }};\nvar __init_{idx} = __esm({{ \"\"() {{}} }});\n"
                    );
                    out.push_str(&line);
                }
                ModuleFormat::Cjs => {
                    let label = meta_rel_path(&self.working_dir, &m.key.path);
                    let rewritten = self.rewrite_cjs_module(idx, &external_vars)?;
                    let header = format!(
                        "var __req_{idx} = __commonJS({{\n  {}(exports, module) {{\n",
                        serde_json::to_string(&label)?
                    );
                    out.push_str(&header);
                    let (js, maybe_map_json) = self.transpile_module(
                        m,
                        &rewritten,
                        want_map,
                        &HashMap::new(),
                        &self.dynamic_imports(idx),
                        cache,
                    )?;
                    if want_map && let Some(sm_json) = maybe_map_json {
                        let effective_json =
                            compose_sourcemap_json(&sm_json, m.input_sourcemap_json.as_deref());
                        record_map(&out, effective_json);
                    }
                    out.push_str(&js);
                    if !js.ends_with('\n') {
                        out.push('\n');
                    }
                    let footer = "  }\n});\n";
                    out.push_str(footer);
                }
                ModuleFormat::Esm => {
                    let label = meta_rel_path(&self.working_dir, &m.key.path);
                    let (rewritten, export_getters, star_reexports, bindings) =
                        self.rewrite_esm_module(idx, &external_vars)?;

                    let (js, maybe_map_json) = self.transpile_module(
                        m,
                        &rewritten,
                        want_map,
                        &bindings,
                        &self.dynamic_imports(idx),
                        cache,
                    )?;
                    let header = format!(
                        "var __init_{idx} = __esm({{\n  {}() {{\n",
                        serde_json::to_string(&label)?
                    );
                    out.push_str(&header);
                    // Getters must close over this initializer's local bindings.
                    if !export_getters.is_empty() {
                        let mut exp_line = format!("__export(__exp_{idx}, {{\n");
                        for (exported, local) in &export_getters {
                            exp_line.push_str(&format!(
                                "  {}: () => {local},\n",
                                serde_json::to_string(exported)?
                            ));
                        }
                        exp_line.push_str("});\n");
                        out.push_str(&exp_line);
                    }

                    if want_map && let Some(sm_json) = maybe_map_json {
                        let effective_json =
                            compose_sourcemap_json(&sm_json, m.input_sourcemap_json.as_deref());
                        record_map(&out, effective_json);
                    }
                    out.push_str(&js);
                    if !js.ends_with('\n') {
                        out.push('\n');
                    }
                    for line in &star_reexports {
                        out.push_str(line);
                        out.push('\n');
                    }
                    out.push_str("  }\n});\n");
                }
            }
        }

        // Invoke entry module(s) and attach exports to `module.exports` for CJS output.
        for &entry_idx in &self.entry_indices {
            match self.modules[entry_idx].format {
                ModuleFormat::Esm => {
                    out.push_str(&format!("__init_{entry_idx}();\n"));
                    if self.req.format == "cjs" {
                        out.push_str(&format!(
                            "__copyProps(module.exports, __exp_{entry_idx});\n"
                        ));
                    }
                }
                ModuleFormat::Cjs => {
                    if self.req.format == "cjs" {
                        out.push_str(&format!("module.exports = __req_{entry_idx}();\n"));
                    } else {
                        out.push_str(&format!("__req_{entry_idx}();\n"));
                    }
                }
                ModuleFormat::Json | ModuleFormat::Empty => {}
            }
        }

        let final_code = if self.req.minify && !want_map {
            minify_js(&out)?
        } else {
            out
        };

        let map_json = if want_map {
            let parsed_maps: Vec<(SourceMap<'_>, u32)> = map_entries
                .iter()
                .filter_map(|(json, offset)| {
                    SourceMap::from_json_string(json)
                        .ok()
                        .map(|sm| (sm, *offset))
                })
                .collect();
            let mut builder = ConcatSourceMapBuilder::default();
            for (sm, offset) in &parsed_maps {
                builder.add_sourcemap(sm, *offset);
            }
            Some(builder.into_sourcemap().to_json_string())
        } else {
            None
        };
        Ok((final_code, map_json))
    }

    fn topo_visit(&self, idx: usize, visited: &mut HashSet<usize>, order: &mut Vec<usize>) {
        if !visited.insert(idx) {
            return;
        }
        for imp in &self.modules[idx].imports {
            if let Some(ResolvedDep::Module(key)) = &imp.resolved
                && let Some(&dep_idx) = self.module_index.get(key)
            {
                self.topo_visit(dep_idx, visited, order);
            }
        }
        order.push(idx);
    }

    fn rewrite_cjs_module(
        &self,
        idx: usize,
        external_vars: &BTreeMap<String, String>,
    ) -> Result<String> {
        let m = &self.modules[idx];
        if m.cjs_require_spans.is_empty() {
            return Ok(m.source.clone());
        }
        let mut out = String::with_capacity(m.source.len() + 128);
        let mut cursor = 0usize;
        for &(start, end, imp_idx) in &m.cjs_require_spans {
            if start < cursor || end > m.source.len() {
                continue;
            }
            out.push_str(&m.source[cursor..start]);
            match &m.imports[imp_idx].resolved {
                Some(ResolvedDep::External(spec)) => {
                    out.push_str(&external_vars[spec]);
                }
                Some(ResolvedDep::Module(key)) => {
                    let dep_idx = self.module_index[key];
                    match self.modules[dep_idx].format {
                        ModuleFormat::Cjs => out.push_str(&format!("__req_{dep_idx}()")),
                        ModuleFormat::Esm | ModuleFormat::Json | ModuleFormat::Empty => {
                            out.push_str(&format!("(__init_{dep_idx}(), __exp_{dep_idx})"));
                        }
                    }
                }
                None => {
                    out.push_str(&m.source[start..end]);
                }
            }
            cursor = end;
        }
        out.push_str(&m.source[cursor..]);
        Ok(out)
    }

    fn rewrite_esm_module(
        &self,
        idx: usize,
        external_vars: &BTreeMap<String, String>,
    ) -> Result<RewrittenEsmModule> {
        let m = &self.modules[idx];
        let source_type = source_type_for_loader(&m.loader);
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, &m.source, source_type).parse();
        if !parsed.diagnostics.is_empty() {
            bail!("parse failed in {}", m.key.path);
        }
        let program = &parsed.program;

        // Collect all top-level locally declared identifiers so inject bindings don't shadow them.
        let mut top_locals = HashSet::new();
        for stmt in &program.body {
            collect_top_level_locals(stmt, &mut top_locals);
        }

        let mut prelude = String::new();
        // Inject bindings (h, Fragment, __lxFn, __lxIn, __lxOut) for non-inject modules.
        if !self.inject_indices.contains(&idx) && !self.inject_bindings.is_empty() {
            let mut needed_by_inj: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
            for (binding, inj_idx) in &self.inject_bindings {
                if top_locals.contains(binding.as_str()) {
                    continue;
                }
                // Include JSX factory/fragment if the file has JSX or references the symbol.
                let needed = m.source.contains(binding.as_str())
                    || (m.loader.ends_with('x')
                        && (binding == &self.req.jsx_factory || binding == &self.req.jsx_fragment));
                if needed {
                    needed_by_inj
                        .entry(*inj_idx)
                        .or_default()
                        .push(binding.as_str());
                }
            }
            for (inj_idx, names) in needed_by_inj {
                prelude.push_str(&format!("__init_{inj_idx}();\n"));
                for name in names {
                    prelude.push_str(&format!(
                        "var {name} = __exp_{inj_idx}[{}];\n",
                        serde_json::to_string(name)?
                    ));
                }
            }
        }

        let mut output = String::with_capacity(m.source.len() + prelude.len() + 256);
        output.push_str(&prelude);
        let mut cursor = 0usize;
        let mut imp_cursor = 0usize;
        let mut export_getters: Vec<(String, String)> = Vec::new();
        let mut star_reexports: Vec<String> = Vec::new();
        let mut local_bindings: HashMap<String, String> = HashMap::new();

        for stmt in &program.body {
            let span = stmt.span();
            let start = span.start as usize;
            let end = span.end as usize;
            output.push_str(&m.source[cursor..start]);

            match stmt {
                Statement::ImportDeclaration(decl) => {
                    let type_only = decl.import_kind == ImportOrExportKind::Type
                        || decl.specifiers.as_ref().is_some_and(|specs| {
                            !specs.is_empty()
                                && specs.iter().all(|s| match s {
                                    ImportDeclarationSpecifier::ImportSpecifier(sp) => {
                                        sp.import_kind == ImportOrExportKind::Type
                                    }
                                    _ => false,
                                })
                        });
                    if type_only {
                        // Preserve newline count for accurate line-level sourcemaps.
                        preserve_newlines(&m.source[start..end], &mut output);
                    } else {
                        let dep = m.imports[imp_cursor].resolved.as_ref();
                        imp_cursor += 1;
                        let dep_expr = self.render_dep_access(dep, external_vars, &mut output);
                        if let Some(specs) = &decl.specifiers {
                            for spec in specs {
                                match spec {
                                    ImportDeclarationSpecifier::ImportSpecifier(sp) => {
                                        if sp.import_kind == ImportOrExportKind::Type {
                                            continue;
                                        }
                                        let imported =
                                            export_name(&sp.imported).unwrap_or_default();
                                        let local = sp.local.name.as_str();
                                        let expr = format!(
                                            "{dep_expr}[{}]",
                                            serde_json::to_string(&imported)?
                                        );
                                        output.push_str(&format!("var {local};"));
                                        local_bindings.insert(local.to_string(), expr);
                                    }
                                    ImportDeclarationSpecifier::ImportDefaultSpecifier(sp) => {
                                        let local = sp.local.name.as_str();
                                        let expr = format!("{dep_expr}.default");
                                        output.push_str(&format!("var {local};"));
                                        local_bindings.insert(local.to_string(), expr);
                                    }
                                    ImportDeclarationSpecifier::ImportNamespaceSpecifier(sp) => {
                                        let local = sp.local.name.as_str();
                                        output.push_str(&format!("var {local};"));
                                        local_bindings.insert(local.to_string(), dep_expr.clone());
                                    }
                                }
                            }
                        }
                        preserve_newlines(&m.source[start..end], &mut output);
                    }
                }
                Statement::ExportFromDeclaration(decl) => {
                    let has_val = decl.export_kind != ImportOrExportKind::Type
                        && decl
                            .specifiers
                            .iter()
                            .any(|s| s.export_kind != ImportOrExportKind::Type);
                    if has_val {
                        let dep = m.imports[imp_cursor].resolved.as_ref();
                        imp_cursor += 1;
                        let dep_expr = self.render_dep_access(dep, external_vars, &mut output);
                        for sp in &decl.specifiers {
                            if sp.export_kind == ImportOrExportKind::Type {
                                continue;
                            }
                            let exported = export_name(&sp.exported).unwrap_or_default();
                            let local = export_name(&sp.local).unwrap_or_default();
                            export_getters.push((
                                exported,
                                format!("{dep_expr}[{}]", serde_json::to_string(&local)?),
                            ));
                        }
                    }
                    preserve_newlines(&m.source[start..end], &mut output);
                }
                Statement::ExportAllDeclaration(decl) => {
                    if decl.export_kind != ImportOrExportKind::Type {
                        let dep = m.imports[imp_cursor].resolved.as_ref();
                        imp_cursor += 1;
                        let dep_expr = self.render_dep_access(dep, external_vars, &mut output);
                        if let Some(exported) = &decl.exported {
                            if let Some(name) = export_name(exported) {
                                export_getters.push((name, dep_expr));
                            }
                        } else {
                            star_reexports.push(format!("__reExport(__exp_{idx}, {dep_expr});"));
                        }
                    }
                    preserve_newlines(&m.source[start..end], &mut output);
                }
                Statement::ExportDeclaration(decl) => {
                    let inner_span = decl.declaration.span();
                    output.push_str(&m.source[inner_span.start as usize..inner_span.end as usize]);
                    let mut names = Vec::new();
                    collect_decl_export_names(&decl.declaration, &mut names);
                    for name in names {
                        export_getters.push((name.clone(), name));
                    }
                }
                Statement::ExportNamedDeclaration(decl) => {
                    if decl.export_kind != ImportOrExportKind::Type {
                        for sp in &decl.specifiers {
                            if sp.export_kind == ImportOrExportKind::Type {
                                continue;
                            }
                            let exported = export_name(&sp.exported).unwrap_or_default();
                            let local = export_name(&sp.local).unwrap_or_default();
                            if top_locals.contains(local.as_str()) {
                                let rhs = local_bindings
                                    .get(&local)
                                    .cloned()
                                    .unwrap_or_else(|| local.clone());
                                export_getters.push((exported, rhs));
                            }
                        }
                    }
                    preserve_newlines(&m.source[start..end], &mut output);
                }
                Statement::ExportDefaultDeclaration(decl) => {
                    let (replacement, name) =
                        rewrite_default_export(&m.source, &decl.declaration, idx);
                    output.push_str(&replacement);
                    if !name.is_empty() {
                        export_getters.push(("default".to_string(), name));
                    }
                }
                _ => {
                    output.push_str(&m.source[start..end]);
                }
            }

            cursor = end;
        }
        output.push_str(&m.source[cursor..]);
        Ok((output, export_getters, star_reexports, local_bindings))
    }

    /// Each bundled `import("…")` of module `idx` and the expression it becomes: a promise of the
    /// module's namespace, initialized when the call runs, as esbuild bundles one.
    fn dynamic_imports(&self, idx: usize) -> HashMap<String, String> {
        let mut out = HashMap::new();
        for imp in &self.modules[idx].imports {
            if imp.kind != DYNAMIC_IMPORT {
                continue;
            }
            let namespace = match &imp.resolved {
                Some(ResolvedDep::External(spec)) => format!(
                    "__toESM(require({}), 1)",
                    serde_json::to_string(spec).unwrap_or_default()
                ),
                Some(ResolvedDep::Module(key)) => {
                    let dep_idx = self.module_index[key];
                    match self.modules[dep_idx].format {
                        ModuleFormat::Cjs => format!("__toESM(__req_{dep_idx}(), 1)"),
                        ModuleFormat::Esm | ModuleFormat::Json | ModuleFormat::Empty => {
                            format!("(__init_{dep_idx}(), __exp_{dep_idx})")
                        }
                    }
                }
                None => continue,
            };
            out.insert(
                imp.specifier.clone(),
                format!("Promise.resolve().then(() => {namespace})"),
            );
        }
        out
    }

    fn render_dep_access(
        &self,
        dep: Option<&ResolvedDep>,
        external_vars: &BTreeMap<String, String>,
        out: &mut String,
    ) -> String {
        match dep {
            Some(ResolvedDep::External(spec)) => external_vars[spec].clone(),
            Some(ResolvedDep::Module(key)) => {
                let dep_idx = self.module_index[key];
                match self.modules[dep_idx].format {
                    ModuleFormat::Cjs => {
                        let tmp = format!("__toESM(__req_{dep_idx}(), 1)");
                        let var = format!("__imp_{dep_idx}");
                        out.push_str(&format!("var {var} = {tmp};"));
                        var
                    }
                    ModuleFormat::Esm | ModuleFormat::Json | ModuleFormat::Empty => {
                        out.push_str(&format!("__init_{dep_idx}();"));
                        format!("__exp_{dep_idx}")
                    }
                }
            }
            None => "({})".to_string(),
        }
    }

    fn transpile_module(
        &self,
        m: &LoadedModule,
        source: &str,
        want_map: bool,
        bindings: &HashMap<String, String>,
        dynamic: &HashMap<String, String>,
        cache: &mut BuildCache,
    ) -> Result<(String, Option<String>)> {
        let transpile_key = {
            let mut h = Sha256::new();
            h.update(m.key.path.as_bytes());
            h.update([0]);
            h.update(m.loader.as_bytes());
            h.update([0, u8::from(want_map)]);
            if want_map {
                h.update(self.working_dir.to_string_lossy().as_bytes());
                h.update([0]);
            }
            h.update(self.req.jsx_factory.as_bytes());
            h.update([0]);
            h.update(self.req.jsx_fragment.as_bytes());
            h.update([0]);
            h.update((source.len() as u64).to_le_bytes());
            h.update(source.as_bytes());
            if !bindings.is_empty() {
                let mut sorted: Vec<(&str, &str)> = bindings
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str()))
                    .collect();
                sorted.sort_unstable_by_key(|&(k, _)| k);
                for (k, v) in sorted {
                    h.update([0]);
                    h.update(k.as_bytes());
                    h.update([1]);
                    h.update(v.as_bytes());
                }
            }
            // The import() rewrite changes the output, so the map is part of the key.
            let mut dynamic: Vec<(&str, &str)> = dynamic
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            dynamic.sort_unstable_by_key(|&(k, _)| k);
            for (k, v) in dynamic {
                h.update([2]);
                h.update(k.as_bytes());
                h.update([1]);
                h.update(v.as_bytes());
            }
            let digest = h.finalize();
            let mut arr = [0u8; 32];
            arr.copy_from_slice(&digest);
            arr
        };
        if let Some(cached) = cache.transpiled.get(&transpile_key) {
            return Ok(cached.clone());
        }

        let source_type = source_type_for_loader(&m.loader);
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, source, source_type).parse();
        if !parsed.diagnostics.is_empty() {
            let msgs: Vec<String> = parsed.diagnostics.iter().map(|d| d.to_string()).collect();
            bail!("{} (rewritten): {}", m.key.path, msgs.join("\n"));
        }
        let mut program = parsed.program;
        let semantic = SemanticBuilder::new().with_enum_eval(true).build(&program);
        let transform_opts = TransformOptions {
            jsx: JsxOptions {
                runtime: JsxRuntime::Classic,
                pragma: Some(self.req.jsx_factory.clone()),
                pragma_frag: Some(self.req.jsx_fragment.clone()),
                ..JsxOptions::default()
            },
            ..Default::default()
        };
        let virtual_path = Path::new(&m.key.path);
        let ret = Transformer::new(&allocator, virtual_path, &transform_opts)
            .build_with_scoping(semantic.semantic.into_scoping(), &mut program);
        if !ret.diagnostics.is_empty() {
            let msgs: Vec<String> = ret.diagnostics.iter().map(|d| d.to_string()).collect();
            bail!("{}: {}", m.key.path, msgs.join("\n"));
        }

        if !bindings.is_empty() {
            let mut reads = HashMap::new();
            for (name, access) in bindings {
                // A call through an imported binding must not receive the exports object as this.
                let text = allocator.alloc_str(&format!("(0, {access})"));
                let read = Parser::new(&allocator, text, SourceType::mjs())
                    .parse_expression()
                    .map_err(|_| anyhow!("invalid import access for {name}"))?;
                reads.insert(name.as_str(), read);
            }
            LiveImports {
                allocator: &allocator,
                scoping: &ret.scoping,
                reads,
            }
            .visit_program(&mut program);
        }

        if !dynamic.is_empty() {
            let mut loads = HashMap::new();
            for (specifier, load) in dynamic {
                let text = allocator.alloc_str(load);
                let load = Parser::new(&allocator, text, SourceType::mjs())
                    .parse_expression()
                    .map_err(|_| anyhow!("invalid dynamic import of {specifier}"))?;
                loads.insert(specifier.as_str(), load);
            }
            DynamicImports {
                allocator: &allocator,
                loads,
            }
            .visit_program(&mut program);
        }

        let mut codegen_opts = CodegenOptions::default();
        if want_map {
            let map_name = meta_rel_path(&self.working_dir, &m.key.path);
            codegen_opts.source_map_path = Some(PathBuf::from(map_name));
        }
        let built = Codegen::new().with_options(codegen_opts).build(&program);
        let out = (built.code, built.map.map(|sm| sm.to_json_string()));
        cache.transpiled.insert(transpile_key, out.clone());
        Ok(out)
    }
}

// Reading a snapshot during initialization breaks cycles and subsequent export mutations.
// Resolve references after JSX lowering so local shadows and component tags work alike.
struct LiveImports<'a, 's> {
    allocator: &'a Allocator,
    scoping: &'s oxc_semantic::Scoping,
    reads: HashMap<&'s str, Expression<'a>>,
}

impl<'a> VisitMut<'a> for LiveImports<'a, '_> {
    fn visit_expression(&mut self, expr: &mut Expression<'a>) {
        if let Expression::Identifier(id) = expr
            && let Some(read) = self.reads.get(id.name.as_str())
            && let Some(reference) = id.reference_id.get()
            && let Some(symbol) = self.scoping.get_reference(reference).symbol_id()
            && self.scoping.symbol_scope_id(symbol) == self.scoping.root_scope_id()
        {
            *expr = read.clone_in(self.allocator);
            return;
        }
        walk_mut::walk_expression(self, expr);
    }

    fn visit_object_property(&mut self, prop: &mut oxc_ast::ast::ObjectProperty<'a>) {
        walk_mut::walk_object_property(self, prop);
        if prop.shorthand && !matches!(prop.value, Expression::Identifier(_)) {
            prop.shorthand = false;
        }
    }
}

// The page runtime has no module loader: a bundled `import()` reads the bundle instead.
struct DynamicImports<'a, 's> {
    allocator: &'a Allocator,
    loads: HashMap<&'s str, Expression<'a>>,
}

impl<'a> VisitMut<'a> for DynamicImports<'a, '_> {
    fn visit_expression(&mut self, expr: &mut Expression<'a>) {
        if let Expression::ImportExpression(import) = expr
            && import.phase.is_none()
            && let Expression::StringLiteral(source) = &import.source
            && let Some(specifier) = source.value.as_str()
            && let Some(load) = self.loads.get(specifier)
        {
            *expr = load.clone_in(self.allocator);
            return;
        }
        walk_mut::walk_expression(self, expr);
    }
}

fn minify_js(code: &str) -> Result<String> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, code, SourceType::cjs()).parse();
    if !parsed.diagnostics.is_empty() {
        return Ok(code.to_string());
    }
    let mut program = parsed.program;
    let options = MinifierOptions {
        mangle: Some(MangleOptions::default()),
        compress: Some(CompressOptions::default()),
        ..MinifierOptions::default()
    };
    let ret = Minifier::new(options).minify(&allocator, &mut program);
    let out = Codegen::new()
        .with_options(CodegenOptions::minify())
        .with_scoping(ret.scoping)
        .build(&program);
    Ok(out.code)
}

fn build_resolver(working_dir: &Path, tsconfig_raw: Option<&serde_json::Value>) -> Resolver {
    let mut opts = ResolveOptions::default()
        .with_condition_names(&["import", "module", "default"])
        .with_builtin_modules(false);
    opts.module_type = true;
    opts.main_fields = vec!["module".into(), "main".into()];
    opts.extensions = vec![
        ".tsx".into(),
        ".ts".into(),
        ".mts".into(),
        ".cts".into(),
        ".jsx".into(),
        ".js".into(),
        ".mjs".into(),
        ".cjs".into(),
        ".json".into(),
        ".css".into(),
    ];
    opts.extension_alias = vec![
        (
            ".js".into(),
            vec![".ts".into(), ".tsx".into(), ".js".into(), ".jsx".into()],
        ),
        (".jsx".into(), vec![".tsx".into(), ".jsx".into()]),
        (".mjs".into(), vec![".mts".into(), ".mjs".into()]),
        (".cjs".into(), vec![".cts".into(), ".cjs".into()]),
    ];

    // Prefer `.lingxia/tsconfig.view.json` or `tsconfig.json` if present (or synthesize aliases from tsconfigRaw).
    let view_ts = working_dir.join(".lingxia/tsconfig.view.json");
    let root_ts = working_dir.join("tsconfig.json");
    if view_ts.is_file() {
        opts.tsconfig = Some(TsconfigDiscovery::Manual(TsconfigOptions {
            config_file: view_ts,
            references: TsconfigReferences::Auto,
        }));
    } else if root_ts.is_file() {
        opts.tsconfig = Some(TsconfigDiscovery::Manual(TsconfigOptions {
            config_file: root_ts,
            references: TsconfigReferences::Auto,
        }));
    }

    // Also honour `compilerOptions.paths` from `tsconfigRaw` when no tsconfig file exists on disk.
    if opts.tsconfig.is_none()
        && let Some(co) = tsconfig_raw.and_then(|v| v.get("compilerOptions"))
        && let Some(paths) = co.get("paths").and_then(|v| v.as_object())
    {
        let base_url = co
            .get("baseUrl")
            .and_then(|v| v.as_str())
            .map(|b| resolve_path_against(working_dir, b))
            .unwrap_or_else(|| working_dir.to_path_buf());
        for (alias_key, targets) in paths {
            if let Some(arr) = targets.as_array() {
                let vals: Vec<oxc_resolver::AliasValue> = arr
                    .iter()
                    .filter_map(|v| v.as_str())
                    .map(|t| {
                        let resolved = resolve_path_against(&base_url, t);
                        oxc_resolver::AliasValue::Path(resolved.to_string_lossy().into_owned())
                    })
                    .collect();
                if !vals.is_empty() {
                    opts.alias.push((alias_key.clone(), vals));
                }
            }
        }
    }

    Resolver::new(opts)
}

fn compose_sourcemap_json(generated_json: &str, input_json: Option<&str>) -> String {
    let Some(in_json) = input_json else {
        return generated_json.to_string();
    };
    let (Ok(gen_sm), Ok(in_sm)) = (
        SourceMap::from_json_string(generated_json),
        SourceMap::from_json_string(in_json),
    ) else {
        return generated_json.to_string();
    };
    if gen_sm.get_sources().count() > 1 {
        return generated_json.to_string();
    }
    gen_sm.compose(in_sm).to_json_string()
}

fn infer_loader(path: &str) -> String {
    if path.ends_with(".tsx") {
        "tsx".to_string()
    } else if path.ends_with(".ts") || path.ends_with(".mts") || path.ends_with(".cts") {
        "ts".to_string()
    } else if path.ends_with(".jsx") {
        "jsx".to_string()
    } else if path.ends_with(".json") {
        "json".to_string()
    } else if path.ends_with(".css") {
        "css".to_string()
    } else {
        "js".to_string()
    }
}

fn source_type_for_loader(loader: &str) -> SourceType {
    match loader {
        "tsx" => SourceType::tsx(),
        "ts" => SourceType::ts(),
        "jsx" => SourceType::jsx(),
        _ => SourceType::mjs(),
    }
}

fn extract_inline_sourcemap(source: String) -> (String, Option<String>) {
    const PREFIX: &str = "//# sourceMappingURL=data:application/json;base64,";
    let Some(pos) = source.rfind(PREFIX) else {
        return (source, None);
    };
    let tail = source[pos + PREFIX.len()..].trim();
    let b64 = tail.lines().next().unwrap_or("").trim();
    let map_json = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok());
    let stripped = source[..pos].to_string();
    (stripped, map_json)
}

fn resolve_path_against(base: &Path, target: &str) -> PathBuf {
    let p = Path::new(target);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        base.join(p)
    }
}

fn meta_rel_path(working_dir: &Path, path: &str) -> String {
    if path == "<stdin>" {
        return "<stdin>".to_string();
    }
    let p = Path::new(path);
    if let Ok(rel) = p.strip_prefix(working_dir) {
        return rel.to_string_lossy().replace('\\', "/");
    }
    if let Some(rel) = pathdiff(working_dir, p) {
        return rel.to_string_lossy().replace('\\', "/");
    }
    path.replace('\\', "/")
}

fn pathdiff(from: &Path, to: &Path) -> Option<PathBuf> {
    let from_comps: Vec<_> = from.components().collect();
    let to_comps: Vec<_> = to.components().collect();
    if from_comps.first() != to_comps.first() {
        return None;
    }
    let mut common = 0;
    while common < from_comps.len()
        && common < to_comps.len()
        && from_comps[common] == to_comps[common]
    {
        common += 1;
    }
    let mut out = PathBuf::new();
    for _ in common..from_comps.len() {
        out.push("..");
    }
    for comp in &to_comps[common..] {
        out.push(comp.as_os_str());
    }
    Some(out)
}

fn export_name(name: &ModuleExportName<'_>) -> Option<String> {
    match name {
        ModuleExportName::IdentifierName(id) => Some(id.name.as_str().to_string()),
        ModuleExportName::IdentifierReference(id) => Some(id.name.as_str().to_string()),
        ModuleExportName::StringLiteral(s) => s.value.as_str().map(str::to_owned),
    }
}

fn push_unique(list: &mut Vec<String>, item: String) {
    if !list.contains(&item) {
        list.push(item);
    }
}

fn collect_decl_export_names(decl: &Declaration<'_>, out: &mut Vec<String>) {
    match decl {
        Declaration::FunctionDeclaration(f) => {
            if let Some(id) = &f.id {
                push_unique(out, id.name.as_str().to_string());
            }
        }
        Declaration::ClassDeclaration(c) => {
            if let Some(id) = &c.id {
                push_unique(out, id.name.as_str().to_string());
            }
        }
        Declaration::VariableDeclaration(v) => {
            for d in &v.declarations {
                collect_pattern_names(&d.id, out);
            }
        }
        Declaration::TSEnumDeclaration(e) if !e.r#const => {
            push_unique(out, e.id.name.as_str().to_string());
        }
        _ => {}
    }
}

fn collect_pattern_names(pat: &BindingPattern<'_>, out: &mut Vec<String>) {
    match pat {
        BindingPattern::BindingIdentifier(id) => push_unique(out, id.name.as_str().to_string()),
        BindingPattern::ObjectPattern(obj) => {
            for prop in &obj.properties {
                collect_pattern_names(&prop.value, out);
            }
            if let Some(rest) = &obj.rest {
                collect_pattern_names(&rest.argument, out);
            }
        }
        BindingPattern::ArrayPattern(arr) => {
            for elem in arr
                .elements
                .iter()
                .filter_map(|elem| elem.as_binding_pattern())
            {
                collect_pattern_names(elem, out);
            }
            if let Some(rest) = &arr.rest {
                collect_pattern_names(&rest.argument, out);
            }
        }
        BindingPattern::AssignmentPattern(a) => collect_pattern_names(&a.left, out),
    }
}

fn collect_top_level_locals(stmt: &Statement<'_>, out: &mut HashSet<String>) {
    let mut tmp = Vec::new();
    match stmt {
        Statement::ImportDeclaration(decl) => {
            if let Some(specs) = &decl.specifiers {
                for s in specs {
                    match s {
                        ImportDeclarationSpecifier::ImportSpecifier(sp)
                            if decl.import_kind != ImportOrExportKind::Type
                                && sp.import_kind != ImportOrExportKind::Type =>
                        {
                            out.insert(sp.local.name.as_str().to_string());
                        }
                        ImportDeclarationSpecifier::ImportDefaultSpecifier(sp)
                            if decl.import_kind != ImportOrExportKind::Type =>
                        {
                            out.insert(sp.local.name.as_str().to_string());
                        }
                        ImportDeclarationSpecifier::ImportNamespaceSpecifier(sp)
                            if decl.import_kind != ImportOrExportKind::Type =>
                        {
                            out.insert(sp.local.name.as_str().to_string());
                        }
                        _ => {}
                    }
                }
            }
        }
        Statement::FunctionDeclaration(f) => {
            if let Some(id) = &f.id {
                out.insert(id.name.as_str().to_string());
            }
        }
        Statement::ClassDeclaration(c) => {
            if let Some(id) = &c.id {
                out.insert(id.name.as_str().to_string());
            }
        }
        Statement::VariableDeclaration(v) => {
            for d in &v.declarations {
                collect_pattern_names(&d.id, &mut tmp);
            }
        }
        Statement::ExportDeclaration(e) => collect_decl_export_names(&e.declaration, &mut tmp),
        Statement::ExportDefaultDeclaration(e) => match &e.declaration {
            ExportDefaultDeclarationKind::FunctionDeclaration(f) => {
                if let Some(id) = &f.id {
                    out.insert(id.name.as_str().to_string());
                }
            }
            ExportDefaultDeclarationKind::ClassDeclaration(c) => {
                if let Some(id) = &c.id {
                    out.insert(id.name.as_str().to_string());
                }
            }
            _ => {}
        },
        _ => {}
    }
    for n in tmp {
        out.insert(n);
    }
}

fn rewrite_default_export(
    source: &str,
    decl: &ExportDefaultDeclarationKind<'_>,
    idx: usize,
) -> (String, String) {
    let span = decl.span();
    let slice = &source[span.start as usize..span.end as usize];
    match decl {
        ExportDefaultDeclarationKind::FunctionDeclaration(f) => {
            if let Some(id) = &f.id {
                (slice.to_string(), id.name.as_str().to_string())
            } else {
                let name = format!("__default_{idx}");
                (format!("var {name} = {slice};"), name)
            }
        }
        ExportDefaultDeclarationKind::ClassDeclaration(c) => {
            if let Some(id) = &c.id {
                (slice.to_string(), id.name.as_str().to_string())
            } else {
                let name = format!("__default_{idx}");
                (format!("var {name} = {slice};"), name)
            }
        }
        ExportDefaultDeclarationKind::TSInterfaceDeclaration(_) => {
            let mut empty = String::new();
            preserve_newlines(slice, &mut empty);
            (empty, String::new())
        }
        _ => {
            let name = format!("__default_{idx}");
            (format!("var {name} = {slice};"), name)
        }
    }
}

const DYNAMIC_IMPORT: &str = "dynamic-import";

/// `import("…")` calls with a literal specifier, anywhere in the module.
fn collect_dynamic_imports(
    program: &oxc_ast::ast::Program<'_>,
    imports: &mut Vec<ModuleImportSpec>,
) {
    use oxc_ast_visit::{Visit, walk};
    struct Finder<'a> {
        imports: &'a mut Vec<ModuleImportSpec>,
    }
    impl<'a> Visit<'a> for Finder<'_> {
        fn visit_import_expression(&mut self, import: &oxc_ast::ast::ImportExpression<'a>) {
            if import.phase.is_none()
                && let Expression::StringLiteral(lit) = &import.source
                && let Some(specifier) = lit.value.as_str()
                && !self
                    .imports
                    .iter()
                    .any(|imp| imp.kind == DYNAMIC_IMPORT && imp.specifier == specifier)
            {
                self.imports.push(ModuleImportSpec {
                    specifier: specifier.to_string(),
                    kind: DYNAMIC_IMPORT.to_string(),
                    resolved: None,
                });
            }
            walk::walk_import_expression(self, import);
        }
    }
    Finder { imports }.visit_program(program);
}

fn collect_cjs_requires(
    program: &oxc_ast::ast::Program<'_>,
    imports: &mut Vec<ModuleImportSpec>,
    spans: &mut Vec<(usize, usize, usize)>,
) {
    use oxc_ast_visit::{Visit, walk};
    struct ReqFinder<'a> {
        imports: &'a mut Vec<ModuleImportSpec>,
        spans: &'a mut Vec<(usize, usize, usize)>,
    }
    impl<'a> Visit<'a> for ReqFinder<'_> {
        fn visit_call_expression(&mut self, call: &oxc_ast::ast::CallExpression<'a>) {
            if let Expression::Identifier(id) = &call.callee
                && id.name == "require"
                && call.arguments.len() == 1
                && let Some(Expression::StringLiteral(lit)) = call.arguments[0].as_expression()
                && let Some(specifier) = lit.value.as_str()
            {
                let imp_idx = self.imports.len();
                self.imports.push(ModuleImportSpec {
                    specifier: specifier.to_string(),
                    kind: "require-call".to_string(),
                    resolved: None,
                });
                self.spans
                    .push((call.span.start as usize, call.span.end as usize, imp_idx));
                return;
            }
            walk::walk_call_expression(self, call);
        }
    }
    let mut finder = ReqFinder { imports, spans };
    finder.visit_program(program);
    spans.sort_by_key(|(s, _, _)| *s);
}

fn preserve_newlines(slice: &str, out: &mut String) {
    for b in slice.bytes() {
        if b == b'\n' {
            out.push('\n');
        }
    }
}

fn count_newlines(s: &str) -> usize {
    s.bytes().filter(|&b| b == b'\n').count()
}

#[cfg(test)]
mod tests {
    use super::super::engine::runtime;
    use super::*;
    use rong::Source;

    #[test]
    fn minified_dependencies_do_not_leak_source_map_directives() {
        let code = minify_js("module.exports = 42;\n//# sourceMappingURL=dep.js.map").unwrap();
        assert!(!code.contains("sourceMappingURL"));
    }

    #[test]
    fn export_getters_capture_initializer_bindings() {
        for minify in [false, true] {
            let request = serde_json::from_value(serde_json::json!({
                "stdin": {
                    "contents": "export let count = 1; export default function increment() { count++; }",
                    "resolveDir": "."
                },
                "format": "cjs",
                "minify": minify
            })).unwrap();
            let mut cache = BuildCache::default();
            let mut session = BundlerSession::new(request, &mut cache).unwrap();
            let StepOutput::Done { result } = session.step("", &mut cache) else {
                panic!("expected a self-contained bundle");
            };
            let script = format!(
                "var module = {{exports: {{}}}};\n{}\nmodule.exports.default(); module.exports.count",
                result.output_files[0].text
            );
            let (_runtime, context) = runtime();
            assert_eq!(context.eval::<i32>(Source::from_bytes(script)).unwrap(), 2);
        }
    }

    #[test]
    fn cyclic_imports_observe_updates_and_respect_shadowing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::write(
            root.join("a.js"),
            r#"
            import { read } from "./b.js";
            export let value = 1;
            value++;
            export const result = read();
        "#,
        )
        .unwrap();
        fs::write(
            root.join("b.js"),
            r#"
            import { value } from "./a.js";
            export function read() {
                return ({ value }).value + ((value) => value)(10);
            }
        "#,
        )
        .unwrap();
        for minify in [false, true] {
            let request = serde_json::from_value(serde_json::json!({
                "entryPoints": [root.join("a.js")],
                "absWorkingDir": root,
                "format": "cjs",
                "minify": minify
            }))
            .unwrap();
            let mut cache = BuildCache::default();
            let mut session = BundlerSession::new(request, &mut cache).unwrap();
            let StepOutput::Done { result } = session.step("", &mut cache) else {
                panic!("expected a self-contained bundle");
            };
            let script = format!(
                "var module = {{exports: {{}}}};\n{}\nmodule.exports.result",
                result.output_files[0].text
            );
            let (_runtime, context) = runtime();
            assert_eq!(context.eval::<i32>(Source::from_bytes(script)).unwrap(), 12);
        }
    }

    #[test]
    fn plugin_filters_skip_unmatched_steps_and_preserve_namespace_rules() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::write(
            root.join("entry.js"),
            r#"
            import { x } from "./helper.js";
            import virtualVal from "virtual:val";
            export const total = x + virtualVal;
        "#,
        )
        .unwrap();
        fs::write(root.join("helper.js"), "export const x = 40;").unwrap();

        let mut cache = BuildCache::default();
        let request: BundleRequest = serde_json::from_value(serde_json::json!({
            "entryPoints": [root.join("entry.js")],
            "absWorkingDir": root,
            "format": "cjs",
            "hasResolvePlugins": true,
            "hasLoadPlugins": true,
            "resolveFilters": [{ "source": "^virtual:", "flags": "", "namespace": "" }],
            "loadFilters": [
                { "source": "\\.css$", "flags": "", "namespace": "" },
                { "source": ".*", "flags": "", "namespace": "lx-virt" }
            ],
        }))
        .unwrap();

        let mut session = BundlerSession::new(request, &mut cache).unwrap();
        // `entry.js` and `./helper.js` do not match `^virtual:` or `\.css$`, so the first step
        // emitted must be `onResolve` for `virtual:val` directly.
        let StepOutput::OnResolve { args } = session.step("", &mut cache) else {
            panic!("expected onResolve only for virtual:val");
        };
        assert_eq!(args.path, "virtual:val");

        // Redirect `virtual:val` into namespace `lx-virt`; `loadFilters` matches `lx-virt`.
        let StepOutput::OnLoad { args: load_args } =
            session.step(r#"{"path":"val","namespace":"lx-virt"}"#, &mut cache)
        else {
            panic!("expected onLoad for lx-virt namespace");
        };
        assert_eq!(load_args.namespace, "lx-virt");
        assert_eq!(load_args.path, "val");

        let StepOutput::Done { result } = session.step(
            r#"{"contents":"export default 2;","loader":"js"}"#,
            &mut cache,
        ) else {
            panic!("expected bundle completion");
        };
        let script = format!(
            "var module = {{exports: {{}}}};\n{}\nmodule.exports.total",
            result.output_files[0].text
        );
        let (_runtime, context) = runtime();
        assert_eq!(context.eval::<i32>(Source::from_bytes(script)).unwrap(), 42);
    }

    #[test]
    fn build_cache_invalidates_modified_disk_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("mod.js");
        fs::write(&file, "export const v = 1;").unwrap();

        let mut cache = BuildCache::default();
        assert_eq!(cache.read_file_utf8(&file).unwrap(), "export const v = 1;");

        fs::write(&file, "export const v = 2;").unwrap();
        // Still cached before invalidation.
        assert_eq!(cache.read_file_utf8(&file).unwrap(), "export const v = 1;");

        cache.invalidate_path(&file);
        assert_eq!(cache.read_file_utf8(&file).unwrap(), "export const v = 2;");
    }

    #[test]
    fn build_cache_preserves_unrelated_resolutions_and_evicts_negative_entries() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let existing = root.join("existing.js");
        let generated = root.join("generated.js");
        let output = root.join("dist").join("page.js");
        fs::create_dir_all(output.parent().unwrap()).unwrap();
        fs::write(&existing, "export const a = 1;").unwrap();

        let mut cache = BuildCache::default();
        let req: BundleRequest = serde_json::from_value(serde_json::json!({
            "absWorkingDir": root,
        }))
        .unwrap();
        let session = BundlerSession::new(req, &mut cache).unwrap();
        let root_str = root.to_string_lossy().into_owned();

        assert!(
            session
                .resolve_native("./existing.js", &root_str, &mut cache)
                .unwrap()
                .is_some()
        );
        assert!(
            session
                .resolve_native("./generated.js", &root_str, &mut cache)
                .unwrap()
                .is_none()
        );
        assert_eq!(cache.resolutions.len(), 2);

        fs::write(&output, "// built page").unwrap();
        fs::write(&generated, "export const b = 2;").unwrap();
        cache.invalidate_path(&output);
        cache.invalidate_path(&generated);

        // Positive resolution for `./existing.js` stays cached, while `./generated.js` resolves freshly.
        assert_eq!(cache.resolutions.len(), 1);
        assert!(
            session
                .resolve_native("./generated.js", &root_str, &mut cache)
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn dynamic_imports_load_from_the_bundle_when_called() {
        // As Pixi's renderer loads its environment: the page runtime has no module loader.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::write(
            root.join("a.js"),
            r#"
            globalThis.log = ["a"];
            export const loaded = Promise.all([import("./b.js"), import("./c.cjs")])
                .then(([b, c]) => log.push(b.name, c.default.name));
            import("./absent.js").then(() => { globalThis.missing = "loaded"; }, () => { globalThis.missing = "rejected"; });
        "#,
        )
        .unwrap();
        fs::write(
            root.join("b.js"),
            r#"log.push("init b"); export const name = "b";"#,
        )
        .unwrap();
        fs::write(
            root.join("c.cjs"),
            r#"log.push("init c"); module.exports = { name: "c" };"#,
        )
        .unwrap();
        for minify in [false, true] {
            let request = serde_json::from_value(serde_json::json!({
                "entryPoints": [root.join("a.js")],
                "absWorkingDir": root,
                "format": "cjs",
                "minify": minify
            }))
            .unwrap();
            let mut cache = BuildCache::default();
            let mut session = BundlerSession::new(request, &mut cache).unwrap();
            let StepOutput::Done { result } = session.step("", &mut cache) else {
                panic!("expected a self-contained bundle");
            };
            let bundle = &result.output_files[0].text;
            assert!(
                bundle.contains("./absent.js"),
                "an unresolved import() stays"
            );
            let (runtime, context) = runtime();
            let script = format!("var module = {{exports: {{}}}};\n{bundle}\nlog.join()");
            // Neither module runs before its import() does.
            assert_eq!(
                context.eval::<String>(Source::from_bytes(script)).unwrap(),
                "a"
            );
            for _ in 0..4 {
                let _ = runtime.run_pending_jobs();
            }
            assert_eq!(
                context
                    .eval::<String>(Source::from_bytes("log.join() + ' ' + missing"))
                    .unwrap(),
                "a,init b,init c,b,c rejected"
            );
        }
    }
}
