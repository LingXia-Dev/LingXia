//! In-process GPU View compiler powered by `rong` and native Rust
//! Oxc (`oxc_parser`, `oxc_resolver`, `oxc_transformer`, `oxc_codegen`, `oxc_minifier`,
//! `oxc_sourcemap`).
//!
//! Replaces spawning external `node` processes in `lxapp/view/gpu.rs` and
//! `commands/dev/gpu_swap.rs`.

use super::bundler::{BuildCache, BundleRequest, BundlerSession, path_cache_key};
use super::engine::{JSContext, JSFunc, JSObject, JSRuntime};
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_resolver::{
    ResolveOptions, Resolver, TsconfigDiscovery, TsconfigOptions, TsconfigReferences,
};
use oxc_span::SourceType;
use rong::{HostError, JSResult, Source};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The `ENGINE_ABI` values this CLI serves: its `__lxHost` calls and its `buildPages` call. A minor
/// line freezes the set an engine may require; a CLI keeps serving every ABI its build window holds.
const ENGINE_ABIS: std::ops::RangeInclusive<u32> = 1..=1;

const HOST_POLYFILLS_JS: &str = r#"
(() => {
  if (typeof globalThis.process === 'undefined') {
    globalThis.process = {
      platform: globalThis.__lxHost.platform,
      pid: globalThis.__lxHost.pid,
      cwd: () => globalThis.__lxHost.cwd(),
      env: {},
    };
  }
  if (typeof globalThis.setTimeout === 'undefined') {
    globalThis.setTimeout = (fn) => { fn(); return 0; };
  }
  if (typeof globalThis.clearTimeout === 'undefined') {
    globalThis.clearTimeout = () => {};
  }
  if (typeof globalThis.console === 'undefined') {
    globalThis.console = {
      log: (...args) => globalThis.__lxHost.warn(args.map(String).join(' ')),
      warn: (...args) => globalThis.__lxHost.warn(args.map(String).join(' ')),
      error: (...args) => globalThis.__lxHost.warn(args.map(String).join(' ')),
    };
  } else {
    globalThis.console.warn = (...args) => globalThis.__lxHost.warn(args.map(String).join(' '));
  }
  if (typeof globalThis.URL === 'undefined') {
    class SimpleURL {
      constructor(input, base) {
        let s = String(input);
        if (base !== undefined) {
          const b = typeof base === 'string' ? base : base.href;
          if (!/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(s)) {
            const stripped = b.replace(/^file:\/\//, '');
            const idx = stripped.lastIndexOf('/');
            const dir = idx >= 0 ? stripped.slice(0, idx) : '';
            const parts = (dir + '/' + s).split('/');
            const norm = [];
            for (const p of parts) {
              if (!p || p === '.') continue;
              if (p === '..') { if (norm.length) norm.pop(); }
              else norm.push(p);
            }
            s = 'file:///' + norm.join('/');
          }
        }
        this.href = s;
        this.protocol = s.startsWith('file:') ? 'file:' : '';
        this.pathname = s.startsWith('file://') ? s.slice('file://'.length) : s;
      }
      toString() { return this.href; }
    }
    globalThis.URL = SimpleURL;
  }
  if (typeof globalThis.Buffer === 'undefined') {
    class SimpleBuffer {
      constructor(str) { this._str = String(str); }
      toString(enc = 'utf8') {
        const e = String(enc).toLowerCase();
        if (e === 'base64') return globalThis.__lxHost.utf8ToBase64(this._str);
        return this._str;
      }
      static from(input, enc = 'utf8') {
        if (input instanceof SimpleBuffer) return new SimpleBuffer(input._str);
        const e = String(enc).toLowerCase();
        if (e === 'base64') return new SimpleBuffer(globalThis.__lxHost.base64ToUtf8(String(input)));
        return new SimpleBuffer(String(input));
      }
      static isBuffer(x) { return x instanceof SimpleBuffer; }
      static byteLength(str) { return globalThis.__lxHost.utf8ByteLength(String(str)); }
    }
    globalThis.Buffer = SimpleBuffer;
  }
})();
"#;

const DRIVER_JS: &str = r#"
globalThis.__lxRunBuildPages = function(reqJson) {
  const req = JSON.parse(reqJson);
  globalThis.__lxCompiler.buildPages(req.root, req.pages, req.output, req.catalogs, req.options)
    .then(res => {
      globalThis.__lxHost.reportBuildResult(JSON.stringify({
        ok: true,
        warm: Boolean(res.warm),
        analyzed: Number(res.analysed ?? res.analyzed ?? 0),
        pages: Array.isArray(res.pages) ? res.pages : [],
      }));
    })
    .catch(err => {
      globalThis.__lxHost.reportBuildResult(JSON.stringify({
        ok: false,
        error: String(err && (err.message || err)),
      }));
    });
};
"#;

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct BuildPagesOutcome {
    pub warm: bool,
    pub analyzed: u64,
    pub pages: Vec<String>,
}

#[derive(Deserialize)]
struct RawOutcome {
    ok: bool,
    #[serde(default)]
    warm: bool,
    #[serde(default)]
    analyzed: u64,
    #[serde(default)]
    pages: Vec<String>,
    #[serde(default)]
    error: String,
}

#[derive(Serialize)]
struct ParseErrorLabel {
    start: u32,
    end: u32,
}

#[derive(Serialize)]
struct ParseErrorItem {
    message: String,
    labels: Vec<ParseErrorLabel>,
}

struct HostState {
    cwd: PathBuf,
    /// The directories this build may change: its output and its inputs record's. The engine is
    /// the project's dependency, so the host lets it write nowhere else.
    writable: Vec<PathBuf>,
    resolvers: HashMap<String, Resolver>,
    resolve_sync_cache: HashMap<(String, String, String), String>,
    bundles: HashMap<i64, BundlerSession>,
    next_bundle_id: i64,
    build_active: bool,
    build_result: Option<String>,
    build_cache: BuildCache,
}

impl HostState {
    fn new(cwd: PathBuf) -> Self {
        Self {
            cwd,
            writable: Vec::new(),
            resolvers: HashMap::new(),
            resolve_sync_cache: HashMap::new(),
            bundles: HashMap::new(),
            next_bundle_id: 1,
            build_active: false,
            build_result: None,
            build_cache: BuildCache::default(),
        }
    }

    /// `path` made absolute and lexically normal, when it lies in a writable directory.
    fn writable_path(&self, path: &str) -> JSResult<PathBuf> {
        let absolute = normalize_lexically(&self.cwd.join(path));
        if self.writable.iter().any(|root| absolute.starts_with(root)) {
            Ok(absolute)
        } else {
            Err(host_err(format!(
                "EACCES: {path}: the View compiler may change only its output and inputs record directories"
            )))
        }
    }

    fn invalidate_path(&mut self, path: &Path) {
        self.build_cache.invalidate_path(path);
        let key = path_cache_key(path);
        let prefix = format!("{key}{}", std::path::MAIN_SEPARATOR);
        self.resolve_sync_cache.retain(|_, out| {
            if out == "{}" {
                return false;
            }
            serde_json::from_str::<serde_json::Value>(out)
                .ok()
                .and_then(|v| v.get("path").and_then(|p| p.as_str()).map(PathBuf::from))
                .is_some_and(|target| {
                    let tk = path_cache_key(&target);
                    tk != key && !tk.starts_with(&prefix)
                })
        });
        for resolver in self.resolvers.values() {
            resolver.clear_cache();
        }
    }

    fn resolver_for(&mut self, tsconfig: &str) -> &Resolver {
        self.resolvers
            .entry(tsconfig.to_string())
            .or_insert_with(|| {
                let mut opts =
                    ResolveOptions::default().with_condition_names(&["types", "import", "default"]);
                opts.extensions = vec![
                    ".tsx".into(),
                    ".ts".into(),
                    ".mts".into(),
                    ".cts".into(),
                    ".d.ts".into(),
                    ".d.mts".into(),
                    ".d.cts".into(),
                    ".jsx".into(),
                    ".js".into(),
                    ".mjs".into(),
                    ".cjs".into(),
                    ".json".into(),
                ];
                opts.extension_alias = vec![
                    (
                        ".js".into(),
                        vec![".ts".into(), ".tsx".into(), ".d.ts".into(), ".js".into()],
                    ),
                    (".jsx".into(), vec![".tsx".into(), ".jsx".into()]),
                    (
                        ".mjs".into(),
                        vec![".mts".into(), ".d.mts".into(), ".mjs".into()],
                    ),
                    (
                        ".cjs".into(),
                        vec![".cts".into(), ".d.cts".into(), ".cjs".into()],
                    ),
                ];
                if !tsconfig.is_empty() && Path::new(tsconfig).is_file() {
                    opts.tsconfig = Some(TsconfigDiscovery::Manual(TsconfigOptions {
                        config_file: PathBuf::from(tsconfig),
                        references: TsconfigReferences::Auto,
                    }));
                }
                Resolver::new(opts)
            })
    }
}

enum WorkerReq {
    BuildPages {
        root: PathBuf,
        pages: Vec<String>,
        output: PathBuf,
        catalogs: serde_json::Value,
        options: serde_json::Value,
        reply: std::sync::mpsc::Sender<Result<BuildPagesOutcome>>,
    },
}

/// Thread-safe (`Send`) handle to a reusable in-process GPU View compiler backed by a dedicated
/// worker thread running `rong` and native Oxc.
pub(crate) struct ViewCompiler {
    tx: Option<std::sync::mpsc::Sender<WorkerReq>>,
    worker: Option<std::thread::JoinHandle<()>>,
    /// The `engine/manifest.json` fingerprint of the engine it loaded.
    fingerprint: String,
}

struct LocalViewCompiler {
    fingerprint: String,
    runtime: JSRuntime,
    context: JSContext,
    state: Arc<Mutex<HostState>>,
}

impl ViewCompiler {
    /// Boots the embedded GPU View compiler for an lxapp rooted at `project_root`.
    pub(crate) fn new(project_root: &Path) -> Result<Self> {
        let project_root = project_root.to_path_buf();
        let (tx, rx) = std::sync::mpsc::channel::<WorkerReq>();
        let (init_tx, init_rx) = std::sync::mpsc::channel::<Result<String>>();

        let worker = std::thread::Builder::new()
            .name("lingxia-view-compiler".to_string())
            .stack_size(super::engine::WORKER_STACK_SIZE)
            .spawn(move || {
                let mut local = match LocalViewCompiler::new(&project_root) {
                    Ok(c) => {
                        let _ = init_tx.send(Ok(c.fingerprint.clone()));
                        c
                    }
                    Err(err) => {
                        let _ = init_tx.send(Err(err));
                        return;
                    }
                };
                let mut next_timer = local.runtime.run_engine_timers();
                loop {
                    let req = if let Some(delay) =
                        next_timer.filter(|d| *d < Duration::from_secs(3600))
                    {
                        match rx.recv_timeout(delay) {
                            Ok(req) => req,
                            Err(RecvTimeoutError::Timeout) => {
                                next_timer = local.runtime.run_engine_timers();
                                continue;
                            }
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    } else {
                        match rx.recv() {
                            Ok(req) => req,
                            Err(_) => break,
                        }
                    };
                    match req {
                        WorkerReq::BuildPages {
                            root,
                            pages,
                            output,
                            catalogs,
                            options,
                            reply,
                        } => {
                            let res =
                                local.build_pages(&root, &pages, &output, &catalogs, &options);
                            next_timer = local.runtime.run_engine_timers();
                            let _ = reply.send(res);
                        }
                    }
                }
            })
            .context("spawn lingxia-view-compiler worker thread")?;

        let fingerprint = init_rx
            .recv()
            .map_err(|_| anyhow!("view compiler worker exited during startup"))??;

        Ok(Self {
            tx: Some(tx),
            worker: Some(worker),
            fingerprint,
        })
    }

    pub(crate) fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// Runs `buildPages(root, pages, output, catalogs, options)` in-process.
    pub(crate) fn build_pages(
        &mut self,
        root: &Path,
        pages: &[String],
        output: &Path,
        catalogs: &serde_json::Value,
        options: &serde_json::Value,
    ) -> Result<BuildPagesOutcome> {
        let (reply_tx, reply_rx) = std::sync::mpsc::channel();
        let tx = self
            .tx
            .as_ref()
            .ok_or_else(|| anyhow!("view compiler worker closed"))?;
        tx.send(WorkerReq::BuildPages {
            root: root.to_path_buf(),
            pages: pages.to_vec(),
            output: output.to_path_buf(),
            catalogs: catalogs.clone(),
            options: options.clone(),
            reply: reply_tx,
        })
        .map_err(|_| anyhow!("view compiler worker exited"))?;
        reply_rx
            .recv()
            .map_err(|_| anyhow!("view compiler worker dropped response"))?
    }
}

impl Drop for ViewCompiler {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

static ENGINE_SOURCE_CACHE: Mutex<Option<(String, Source)>> = Mutex::new(None);
static SHARED_BUILD_COMPILER: Mutex<Option<(PathBuf, String, ViewCompiler)>> = Mutex::new(None);

/// Runs a non-dev `buildPages` call against a process-wide cached `ViewCompiler` keyed by the
/// verified `@lingxia/view` package directory and `engine/manifest.json` fingerprint, preserving
/// warmed JIT code and Tailwind theme caches across multi-lxapp host builds.
pub(crate) fn build_pages_cached(
    root: &Path,
    pages: &[String],
    output: &Path,
    catalogs: &serde_json::Value,
    options: &serde_json::Value,
) -> Result<BuildPagesOutcome> {
    let view_pkg = resolve_view_package_dir(root)?;
    let manifest = verify_engine_manifest(&view_pkg)?;
    let mut slot = SHARED_BUILD_COMPILER
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let matches = slot
        .as_ref()
        .is_some_and(|(pkg, fp, _)| pkg == &view_pkg && fp == &manifest.fingerprint);
    if !matches {
        *slot = None;
        let compiler = ViewCompiler::new(root)?;
        *slot = Some((view_pkg, manifest.fingerprint, compiler));
    }
    let (_, _, compiler) = slot.as_mut().expect("shared ViewCompiler initialized");
    compiler.build_pages(root, pages, output, catalogs, options)
}

struct BuildScopeGuard<'a>(&'a Mutex<HostState>);

const MAX_CACHED_ENGINE_BYTECODE_FILES: usize = 2;

fn engine_bytecode_cache_dir() -> Option<PathBuf> {
    crate::state_root::lingxia_state_dir()
        .ok()
        .map(|root| root.join("cache").join("view-engine"))
}

/// The script the engine bundle runs as: its bytecode is what the disk cache holds.
fn engine_bootstrap(engine: &LoadedEngine) -> String {
    format!(
        "var __lx_mod = {{ exports: {{}} }};\n\
         (function(module, exports) {{\n{}\n}})(__lx_mod, __lx_mod.exports);\n\
         globalThis.__lxCompiler = __lx_mod.exports;\n",
        engine.code
    )
}

/// Keyed by the script itself and the build that compiles it: a rebuilt `engine.js` or a CLI
/// built against another engine at the same version gets its own file.
fn engine_bytecode_cache_key(script: &str) -> String {
    use rong::JSEngine;
    let mut h = Sha256::new();
    h.update(b"lx-view-engine-bc-v2\0");
    h.update(super::engine::RongJS::name().as_bytes());
    h.update([0]);
    h.update(super::engine::RongJS::version().as_bytes());
    h.update([0]);
    h.update(std::env::consts::OS.as_bytes());
    h.update([0]);
    h.update(std::env::consts::ARCH.as_bytes());
    h.update([0]);
    h.update(env!("LINGXIA_BUILD_VERSION").as_bytes());
    h.update([0]);
    h.update(script.as_bytes());
    let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    hex[..32].to_string()
}

fn block_on_bytecode_io<F: std::future::Future>(fut: F) -> Option<F::Output> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()
        .map(|rt| rt.block_on(fut))
}

fn prune_engine_bytecode_cache(dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut rong_files: Vec<(SystemTime, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.contains(".tmp-") {
            // Another process may still be writing a recent one.
            let abandoned = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|mtime| SystemTime::now().duration_since(mtime).ok())
                .is_some_and(|age| age > std::time::Duration::from_secs(600));
            if abandoned {
                let _ = fs::remove_file(&path);
            }
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) == Some("rong") {
            let mtime = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(UNIX_EPOCH);
            rong_files.push((mtime, path));
        }
    }
    if rong_files.len() <= keep {
        return;
    }
    rong_files.sort_by_key(|(mtime, _)| std::cmp::Reverse(*mtime));
    for (_, stale) in rong_files.into_iter().skip(keep) {
        let _ = fs::remove_file(stale);
    }
}

fn eval_engine_bundle(
    context: &JSContext,
    engine: &LoadedEngine,
    cache_dir: Option<&Path>,
) -> Result<()> {
    if let Some(cached) = {
        let guard = ENGINE_SOURCE_CACHE
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        guard
            .as_ref()
            .and_then(|(fp, src)| (fp == &engine.fingerprint).then(|| src.clone()))
    } {
        return context
            .eval::<()>(cached)
            .map_err(|e| anyhow!("eval view compiler bundle: {e:?}"));
    }

    let script = engine_bootstrap(engine);
    let key = engine_bytecode_cache_key(&script);
    let disk_file = cache_dir.map(|dir| dir.join(format!("{key}.rong")));
    if let Some(path) = disk_file.as_ref().filter(|p| p.is_file())
        && let Some(Ok(disk_source)) = block_on_bytecode_io(Source::from_path(context, path))
    {
        if context.eval::<()>(disk_source.clone()).is_ok() {
            let mut guard = ENGINE_SOURCE_CACHE
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            *guard = Some((engine.fingerprint.clone(), disk_source));
            return Ok(());
        }
        // Self-heal truncated or corrupt disk bytecode.
        let _ = fs::remove_file(path);
    }

    let source = match context.compile_to_bytecode(&script) {
        Ok(compiled) => {
            if let Some(final_path) = &disk_file
                && let Some(dir) = final_path.parent()
                && fs::create_dir_all(dir).is_ok()
            {
                static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let tmp_path = dir.join(format!(
                    "{key}.tmp-{}-{}.rong",
                    std::process::id(),
                    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                ));
                if block_on_bytecode_io(compiled.save_bytecode(context, &tmp_path))
                    .is_some_and(|r| r.is_ok())
                {
                    if fs::rename(&tmp_path, final_path).is_err() {
                        let _ = fs::remove_file(final_path);
                        if fs::rename(&tmp_path, final_path).is_err() {
                            let _ = fs::remove_file(&tmp_path);
                        }
                    }
                    prune_engine_bytecode_cache(dir, MAX_CACHED_ENGINE_BYTECODE_FILES);
                } else {
                    let _ = fs::remove_file(&tmp_path);
                }
            }
            compiled
        }
        Err(_) => Source::from_bytes(script),
    };
    context
        .eval::<()>(source.clone())
        .map_err(|e| anyhow!("eval view compiler bundle: {e:?}"))?;
    let mut guard = ENGINE_SOURCE_CACHE
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    *guard = Some((engine.fingerprint.clone(), source));
    Ok(())
}

impl Drop for BuildScopeGuard<'_> {
    fn drop(&mut self) {
        let mut st = lock(self.0);
        st.build_active = false;
        st.build_result = None;
        st.build_cache.clear();
        st.resolve_sync_cache.clear();
        st.bundles.clear();
    }
}

impl LocalViewCompiler {
    fn new(project_root: &Path) -> Result<Self> {
        let view_pkg = resolve_view_package_dir(project_root)?;
        let engine = load_engine(&view_pkg)?;

        let (runtime, context) = super::engine::runtime();
        let cache_dir = engine_bytecode_cache_dir();

        let state = Arc::new(Mutex::new(HostState::new(project_root.to_path_buf())));
        context.handle_scope(|| -> Result<()> {
            install_host_bindings(&context, &state, &view_pkg)?;

            context
                .eval::<()>(Source::from_bytes(HOST_POLYFILLS_JS))
                .map_err(|e| anyhow!("eval host polyfills: {e:?}"))?;

            eval_engine_bundle(&context, &engine, cache_dir.as_deref())?;
            context
                .eval::<()>(Source::from_bytes(DRIVER_JS))
                .map_err(|e| anyhow!("eval view compiler driver: {e:?}"))?;
            Ok(())
        })?;
        let _ = runtime.run_engine_timers();

        Ok(Self {
            fingerprint: engine.fingerprint,
            runtime,
            context,
            state,
        })
    }

    fn build_pages(
        &mut self,
        root: &Path,
        pages: &[String],
        output: &Path,
        catalogs: &serde_json::Value,
        options: &serde_json::Value,
    ) -> Result<BuildPagesOutcome> {
        {
            let mut st = lock(&self.state);
            st.cwd = root.to_path_buf();
            st.writable = vec![normalize_lexically(&root.join(output))];
            if let Some(record) = options.get("inputsRecord").and_then(|v| v.as_str()) {
                let record = normalize_lexically(&root.join(record));
                if let Some(dir) = record.parent() {
                    st.writable.push(dir.to_path_buf());
                }
            }
            st.build_cache.clear();
            st.resolve_sync_cache.clear();
            st.bundles.clear();
            st.build_result = None;
            st.build_active = true;
        }
        let _scope_guard = BuildScopeGuard(&self.state);

        let request = serde_json::json!({
            "root": root.to_string_lossy(),
            "pages": pages,
            "output": output.to_string_lossy(),
            "catalogs": catalogs,
            "options": options,
        })
        .to_string();

        // Closing `handle_scope` drains queued Promise microtasks on JSC in one VM entry.
        self.context.handle_scope(|| -> Result<()> {
            let global = self.context.global();
            global
                .set("__lxBuildReq", request.as_str())
                .map_err(|e| anyhow!("set __lxBuildReq: {e:?}"))?;
            self.context
                .eval::<()>(Source::from_bytes(
                    "globalThis.__lxRunBuildPages(globalThis.__lxBuildReq); globalThis.__lxBuildReq = null;",
                ))
                .map_err(|e| anyhow!("invoke __lxRunBuildPages: {e:?}"))?;
            Ok(())
        })?;

        let raw = self.drain_result();
        let _ = self.runtime.run_engine_timers();
        let raw = raw?;
        let parsed: RawOutcome =
            serde_json::from_str(&raw).context("parse view compiler response")?;
        if !parsed.ok {
            bail!("{}", parsed.error);
        }
        Ok(BuildPagesOutcome {
            warm: parsed.warm,
            analyzed: parsed.analyzed,
            pages: parsed.pages,
        })
    }

    fn drain_result(&self) -> Result<String> {
        if let Some(raw) = lock(&self.state).build_result.take() {
            return Ok(raw);
        }
        for _ in 0..100_000 {
            self.context.handle_scope(|| {
                let _ = self.runtime.run_pending_jobs();
            });
            if let Some(raw) = lock(&self.state).build_result.take() {
                return Ok(raw);
            }
        }
        bail!("GPU View compiler promise did not settle")
    }
}

fn lock(state: &Mutex<HostState>) -> std::sync::MutexGuard<'_, HostState> {
    state.lock().unwrap_or_else(|p| p.into_inner())
}

/// `..` and `.` folded away without touching the file system: the path may not exist yet.
fn normalize_lexically(path: &Path) -> PathBuf {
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

fn host_err(msg: impl Into<String>) -> rong::RongJSError {
    HostError::new(rong::error::E_INTERNAL, msg.into()).into()
}

#[derive(Deserialize)]
struct EngineManifest {
    abi: u32,
    fingerprint: String,
    files: Vec<String>,
}

struct LoadedEngine {
    fingerprint: String,
    code: String,
}

fn verify_engine_manifest(view_pkg: &Path) -> Result<EngineManifest> {
    let checkout = view_pkg.join("scripts/build-engine.mjs").is_file();
    let rebuild = if checkout {
        format!("run `npm run prepare` in {}", view_pkg.display())
    } else {
        "reinstall it (`npm install`)".to_string()
    };
    let manifest_path = view_pkg.join("engine/manifest.json");
    let Ok(manifest) = fs::read_to_string(&manifest_path) else {
        if checkout {
            bail!(
                "{}: the View compiler engine is not built; {rebuild}",
                view_pkg.display()
            );
        }
        bail!(
            "{}: this @lingxia/view ships no compiler engine (engine/manifest.json), so it predates this CLI; \
             install @lingxia/view ~{}.0",
            view_pkg.display(),
            cli_line()
        );
    };
    let manifest: EngineManifest = serde_json::from_str(&manifest)
        .with_context(|| format!("parse {}", manifest_path.display()))?;
    if let Some(problem) = engine_problem(&manifest, |file| fs::read(view_pkg.join(file)).ok()) {
        let fix = match problem {
            EngineProblem::NewerAbi => "update the CLI: `lingxia upgrade`".to_string(),
            EngineProblem::OlderAbi => format!("install @lingxia/view ~{}.0", cli_line()),
            EngineProblem::Stale => rebuild,
        };
        bail!(
            "{}: {}; {fix}",
            view_pkg.display(),
            problem.describe(manifest.abi)
        );
    }
    Ok(manifest)
}

/// The compiler engine `@lingxia/view` ships (`engine/`), so the compiler, its contract and the
/// runtime it bundles are always one release. Refuses an engine this CLI cannot serve, and one
/// older than the package sources it was built from.
fn load_engine(view_pkg: &Path) -> Result<LoadedEngine> {
    let manifest = verify_engine_manifest(view_pkg)?;
    let engine_path = view_pkg.join("engine/engine.js");
    let code = fs::read_to_string(&engine_path)
        .with_context(|| format!("read {}", engine_path.display()))?;
    Ok(LoadedEngine {
        fingerprint: manifest.fingerprint,
        code,
    })
}

/// The fingerprint of the engine a compiler for `project_root` would load now. A checkout's
/// engine older than its sources (a regenerated contract) is rebuilt first, as `prepare` does.
pub(crate) fn current_engine(project_root: &Path) -> Result<String> {
    // Held across the check and the rebuild: a second caller would read a half-written engine.
    static REBUILD: Mutex<()> = Mutex::new(());
    let _rebuild = REBUILD.lock().unwrap_or_else(|p| p.into_inner());
    let view_pkg = resolve_view_package_dir(project_root)?;
    let script = view_pkg.join("scripts/build-engine.mjs");
    let stale = || {
        fs::read_to_string(view_pkg.join("engine/manifest.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<EngineManifest>(&text).ok())
            .is_none_or(|manifest| {
                engine_problem(&manifest, |file| fs::read(view_pkg.join(file)).ok())
                    == Some(EngineProblem::Stale)
            })
    };
    if script.is_file() && stale() {
        println!("  ▸ rebuilding the View compiler engine (its sources changed)");
        let output = std::process::Command::new("node")
            .arg(&script)
            .current_dir(&view_pkg)
            .stdin(std::process::Stdio::null())
            .output()
            .context("cannot start node; install Node.js")?;
        if !output.status.success() {
            bail!(
                "{}: rebuilding the View compiler engine failed:\n{}",
                view_pkg.display(),
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
    }
    Ok(verify_engine_manifest(&view_pkg)?.fingerprint)
}

fn cli_line() -> String {
    let version = env!("CARGO_PKG_VERSION");
    version
        .rsplit_once('.')
        .map_or(version, |(line, _)| line)
        .to_string()
}

#[derive(Debug, PartialEq)]
enum EngineProblem {
    NewerAbi,
    OlderAbi,
    Stale,
}

impl EngineProblem {
    fn describe(&self, abi: u32) -> String {
        let (lo, hi) = (ENGINE_ABIS.start(), ENGINE_ABIS.end());
        match self {
            Self::NewerAbi => format!(
                "its View compiler engine speaks ABI {abi}, newer than this CLI serves ({lo}..={hi})"
            ),
            Self::OlderAbi => format!(
                "its View compiler engine speaks ABI {abi}, older than this CLI serves ({lo}..={hi})"
            ),
            Self::Stale => "its View compiler engine is older than the package sources".to_string(),
        }
    }
}

fn engine_problem(
    manifest: &EngineManifest,
    read: impl Fn(&str) -> Option<Vec<u8>>,
) -> Option<EngineProblem> {
    if manifest.abi > *ENGINE_ABIS.end() {
        return Some(EngineProblem::NewerAbi);
    }
    if manifest.abi < *ENGINE_ABIS.start() {
        return Some(EngineProblem::OlderAbi);
    }
    // Same hash as scripts/build-engine.mjs: `${path}\0${bytes}\0` in the manifest's order.
    // Normalize CRLF -> LF as well so a Windows `core.autocrlf=true` checkout matches an LF manifest.
    let mut raw_hash = Sha256::new();
    let mut lf_hash = Sha256::new();
    for file in &manifest.files {
        // A file the package lacks means other sources too.
        let Some(bytes) = read(file) else {
            return Some(EngineProblem::Stale);
        };
        raw_hash.update(file.as_bytes());
        raw_hash.update([0]);
        raw_hash.update(&bytes);
        raw_hash.update([0]);

        lf_hash.update(file.as_bytes());
        lf_hash.update([0]);
        for (i, &b) in bytes.iter().enumerate() {
            if b == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                continue;
            }
            lf_hash.update([b]);
        }
        lf_hash.update([0]);
    }
    let raw_fp: String = raw_hash
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if raw_fp == manifest.fingerprint {
        return None;
    }
    let lf_fp: String = lf_hash
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    (lf_fp != manifest.fingerprint).then_some(EngineProblem::Stale)
}

fn install_host_bindings(
    ctx: &JSContext,
    state: &Arc<Mutex<HostState>>,
    view_pkg: &Path,
) -> Result<()> {
    ctx.eval::<()>(Source::from_bytes("globalThis.__lxHost = {};"))
        .map_err(|e| anyhow!("init __lxHost: {e:?}"))?;
    let host = ctx
        .global()
        .get::<_, JSObject>("__lxHost")
        .map_err(|e| anyhow!("get __lxHost: {e:?}"))?;

    let platform = if cfg!(windows) {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    };
    host.set("platform", platform)
        .map_err(|e| anyhow!("set platform: {e:?}"))?;
    host.set("pid", std::process::id() as i64)
        .map_err(|e| anyhow!("set pid: {e:?}"))?;
    host.set("packageDir", view_pkg.to_string_lossy().into_owned())
        .map_err(|e| anyhow!("set packageDir: {e:?}"))?;

    // cwd()
    {
        let st = state.clone();
        let f = JSFunc::new(ctx, move || -> JSResult<String> {
            let guard = st.lock().unwrap_or_else(|p| p.into_inner());
            Ok(guard.cwd.to_string_lossy().into_owned())
        })
        .map_err(|e| anyhow!("cwd: {e:?}"))?;
        host.set("cwd", f).map_err(|e| anyhow!("bind cwd: {e:?}"))?;
    }

    // warn(msg)
    {
        let f = JSFunc::new(ctx, |msg: String| -> JSResult<()> {
            eprintln!("{msg}");
            Ok(())
        })
        .map_err(|e| anyhow!("warn: {e:?}"))?;
        host.set("warn", f)
            .map_err(|e| anyhow!("bind warn: {e:?}"))?;
    }

    // reportBuildResult(json)
    {
        let st = state.clone();
        let f = JSFunc::new(ctx, move |json: String| -> JSResult<()> {
            lock(&st).build_result = Some(json);
            Ok(())
        })
        .map_err(|e| anyhow!("reportBuildResult: {e:?}"))?;
        host.set("reportBuildResult", f)
            .map_err(|e| anyhow!("bind reportBuildResult: {e:?}"))?;
    }

    // existsSync(path)
    {
        let f = JSFunc::new(ctx, |p: String| -> JSResult<bool> {
            Ok(Path::new(&p).exists())
        })
        .map_err(|e| anyhow!("existsSync: {e:?}"))?;
        host.set("existsSync", f)
            .map_err(|e| anyhow!("bind existsSync: {e:?}"))?;
    }

    // readFileUtf8(path)
    {
        let st = state.clone();
        let f = JSFunc::new(ctx, move |p: String| -> JSResult<String> {
            let mut guard = lock(&st);
            let res = if guard.build_active {
                guard.build_cache.read_file_utf8(Path::new(&p))
            } else {
                fs::read_to_string(&p)
            };
            res.map_err(|e| host_err(format!("ENOENT: {p}: {e}")))
        })
        .map_err(|e| anyhow!("readFileUtf8: {e:?}"))?;
        host.set("readFileUtf8", f)
            .map_err(|e| anyhow!("bind readFileUtf8: {e:?}"))?;
    }

    // readFileBase64(path)
    {
        let f = JSFunc::new(ctx, |p: String| -> JSResult<String> {
            let bytes = fs::read(&p).map_err(|e| host_err(format!("ENOENT: {p}: {e}")))?;
            Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
        })
        .map_err(|e| anyhow!("readFileBase64: {e:?}"))?;
        host.set("readFileBase64", f)
            .map_err(|e| anyhow!("bind readFileBase64: {e:?}"))?;
    }

    // writeFileUtf8(path, content)
    {
        let st = state.clone();
        let f = JSFunc::new(ctx, move |p: String, content: String| -> JSResult<()> {
            let path = lock(&st).writable_path(&p)?;
            fs::write(&path, content).map_err(|e| host_err(format!("writeFile {p}: {e}")))?;
            let mut guard = lock(&st);
            if guard.build_active {
                guard.invalidate_path(&path);
            }
            Ok(())
        })
        .map_err(|e| anyhow!("writeFileUtf8: {e:?}"))?;
        host.set("writeFileUtf8", f)
            .map_err(|e| anyhow!("bind writeFileUtf8: {e:?}"))?;
    }

    // copyFileSync(from, to)
    {
        let st = state.clone();
        let f = JSFunc::new(ctx, move |from: String, to: String| -> JSResult<()> {
            let (source, target) = {
                let guard = lock(&st);
                (
                    normalize_lexically(&guard.cwd.join(&from)),
                    guard.writable_path(&to)?,
                )
            };
            fs::copy(&source, &target)
                .map_err(|e| host_err(format!("copyFile {from} -> {to}: {e}")))?;
            let mut guard = lock(&st);
            if guard.build_active {
                guard.invalidate_path(&target);
            }
            Ok(())
        })
        .map_err(|e| anyhow!("copyFileSync: {e:?}"))?;
        host.set("copyFileSync", f)
            .map_err(|e| anyhow!("bind copyFileSync: {e:?}"))?;
    }

    // mkdirSync(path, recursive)
    {
        let st = state.clone();
        let f = JSFunc::new(ctx, move |p: String, recursive: bool| -> JSResult<()> {
            let path = lock(&st).writable_path(&p)?;
            let res = if recursive {
                fs::create_dir_all(path)
            } else {
                fs::create_dir(path)
            };
            res.map_err(|e| host_err(format!("mkdir {p}: {e}")))
        })
        .map_err(|e| anyhow!("mkdirSync: {e:?}"))?;
        host.set("mkdirSync", f)
            .map_err(|e| anyhow!("bind mkdirSync: {e:?}"))?;
    }

    // renameSync(from, to)
    {
        let st = state.clone();
        let f = JSFunc::new(ctx, move |from: String, to: String| -> JSResult<()> {
            let (source, target) = {
                let guard = lock(&st);
                (guard.writable_path(&from)?, guard.writable_path(&to)?)
            };
            fs::rename(&source, &target)
                .map_err(|e| host_err(format!("rename {from} -> {to}: {e}")))?;
            let mut guard = lock(&st);
            if guard.build_active {
                guard.invalidate_path(&source);
                guard.invalidate_path(&target);
            }
            Ok(())
        })
        .map_err(|e| anyhow!("renameSync: {e:?}"))?;
        host.set("renameSync", f)
            .map_err(|e| anyhow!("bind renameSync: {e:?}"))?;
    }

    // rmSync(path, recursive, force)
    {
        let st = state.clone();
        let f = JSFunc::new(
            ctx,
            move |p: String, recursive: bool, force: bool| -> JSResult<()> {
                let path_buf = lock(&st).writable_path(&p)?;
                let path = path_buf.as_path();
                if !path.exists() {
                    if force {
                        return Ok(());
                    }
                    return Err(host_err(format!("ENOENT: {p}")));
                }
                let res = if path.is_dir() && recursive {
                    fs::remove_dir_all(path)
                } else if path.is_dir() {
                    fs::remove_dir(path)
                } else {
                    fs::remove_file(path)
                };
                match res {
                    Ok(()) => {
                        let mut guard = lock(&st);
                        if guard.build_active {
                            guard.invalidate_path(&path_buf);
                        }
                        Ok(())
                    }
                    Err(_) if force => Ok(()),
                    Err(e) => Err(host_err(format!("rm {p}: {e}"))),
                }
            },
        )
        .map_err(|e| anyhow!("rmSync: {e:?}"))?;
        host.set("rmSync", f)
            .map_err(|e| anyhow!("bind rmSync: {e:?}"))?;
    }

    // readdirSync(path) -> JSON array of entry names
    {
        let f = JSFunc::new(ctx, |p: String| -> JSResult<String> {
            let mut names = Vec::new();
            let entries = fs::read_dir(&p).map_err(|e| host_err(format!("readdir {p}: {e}")))?;
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    names.push(name.to_string());
                }
            }
            serde_json::to_string(&names).map_err(|e| host_err(e.to_string()))
        })
        .map_err(|e| anyhow!("readdirSync: {e:?}"))?;
        host.set("readdirSync", f)
            .map_err(|e| anyhow!("bind readdirSync: {e:?}"))?;
    }

    // realpathSync(path)
    {
        let f = JSFunc::new(ctx, |p: String| -> JSResult<String> {
            let real =
                dunce::canonicalize(&p).map_err(|e| host_err(format!("realpath {p}: {e}")))?;
            Ok(real.to_string_lossy().into_owned())
        })
        .map_err(|e| anyhow!("realpathSync: {e:?}"))?;
        host.set("realpathSync", f)
            .map_err(|e| anyhow!("bind realpathSync: {e:?}"))?;
    }

    // statSync(path) -> JSON { size, mtimeMs, isFile, isDirectory }
    {
        let f = JSFunc::new(ctx, |p: String| -> JSResult<String> {
            let meta = fs::metadata(&p).map_err(|e| host_err(format!("stat {p}: {e}")))?;
            let mtime_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs_f64() * 1000.0)
                .unwrap_or(0.0);
            Ok(serde_json::json!({
                "size": meta.len(),
                "mtimeMs": mtime_ms,
                "isFile": meta.is_file(),
                "isDirectory": meta.is_dir(),
            })
            .to_string())
        })
        .map_err(|e| anyhow!("statSync: {e:?}"))?;
        host.set("statSync", f)
            .map_err(|e| anyhow!("bind statSync: {e:?}"))?;
    }

    // sha256Hex(text)
    {
        let f = JSFunc::new(ctx, |text: String| -> JSResult<String> {
            let digest: String = Sha256::digest(text.as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            Ok(digest)
        })
        .map_err(|e| anyhow!("sha256Hex: {e:?}"))?;
        host.set("sha256Hex", f)
            .map_err(|e| anyhow!("bind sha256Hex: {e:?}"))?;
    }

    // randomInt(max): `node:crypto`'s, from the OS generator, for values page code must not guess.
    {
        let f = JSFunc::new(ctx, |max: f64| -> JSResult<f64> {
            if !(max >= 1.0 && max <= u32::MAX as f64) || max.fract() != 0.0 {
                return Err(host_err(format!(
                    "randomInt: max must be a whole number from 1, got {max}"
                )));
            }
            let mut bytes = [0u8; 8];
            rand::Rng::fill_bytes(&mut rand::rng(), &mut bytes);
            // A 64-bit draw folded into at most 32 bits leaves no bias worth counting.
            Ok((u64::from_le_bytes(bytes) % max as u64) as f64)
        })
        .map_err(|e| anyhow!("randomInt: {e:?}"))?;
        host.set("randomInt", f)
            .map_err(|e| anyhow!("bind randomInt: {e:?}"))?;
    }

    // utf8ToBase64(text) / base64ToUtf8(b64) / utf8ByteLength(text)
    {
        let f = JSFunc::new(ctx, |text: String| -> JSResult<String> {
            Ok(base64::engine::general_purpose::STANDARD.encode(text.as_bytes()))
        })
        .map_err(|e| anyhow!("utf8ToBase64: {e:?}"))?;
        host.set("utf8ToBase64", f)
            .map_err(|e| anyhow!("bind utf8ToBase64: {e:?}"))?;
    }
    {
        let f = JSFunc::new(ctx, |b64: String| -> JSResult<String> {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(b64.trim())
                .map_err(|e| host_err(format!("base64 decode: {e}")))?;
            Ok(String::from_utf8_lossy(&bytes).into_owned())
        })
        .map_err(|e| anyhow!("base64ToUtf8: {e:?}"))?;
        host.set("base64ToUtf8", f)
            .map_err(|e| anyhow!("bind base64ToUtf8: {e:?}"))?;
    }
    {
        let f = JSFunc::new(ctx, |text: String| -> JSResult<i64> {
            Ok(text.len() as i64)
        })
        .map_err(|e| anyhow!("utf8ByteLength: {e:?}"))?;
        host.set("utf8ByteLength", f)
            .map_err(|e| anyhow!("bind utf8ByteLength: {e:?}"))?;
    }

    // parseSync(filename, source, lang) -> ESTree JSON matching rolldown/utils parseSync (UTF-16 spans)
    {
        let st = state.clone();
        let f = JSFunc::new(
            ctx,
            move |filename: String, source: String, lang: String| -> JSResult<String> {
                let source_type = match lang.as_str() {
                    "tsx" => SourceType::tsx(),
                    "ts" => SourceType::ts(),
                    "jsx" => SourceType::jsx(),
                    "js" => SourceType::mjs(),
                    _ => SourceType::from_path(&filename).unwrap_or_else(|_| SourceType::tsx()),
                };
                let type_tag = u8::from(source_type.is_typescript())
                    | (u8::from(source_type.is_jsx()) << 1)
                    | (u8::from(source_type.is_module()) << 2)
                    | (u8::from(source_type.is_typescript_definition()) << 3);
                let source_hash: [u8; 32] = Sha256::digest(source.as_bytes()).into();
                let cache_key = (type_tag, source_hash);
                {
                    let guard = lock(&st);
                    if guard.build_active
                        && let Some(cached) = guard.build_cache.estree_json.get(&cache_key)
                    {
                        return Ok(cached.clone());
                    }
                }
                let allocator = Allocator::default();
                let mut ret = Parser::new(&allocator, &source, source_type).parse();
                let utf16_map = (!source.is_ascii()).then(|| build_utf8_to_utf16_map(&source));
                if let Some(map) = &utf16_map {
                    convert_program_spans_to_utf16(&mut ret.program, map);
                }
                let program_json = ret
                    .program
                    .to_estree_json(source_type.is_typescript(), false);
                let errors: Vec<ParseErrorItem> = ret
                    .diagnostics
                    .iter()
                    .map(|e| ParseErrorItem {
                        message: e.message.to_string(),
                        labels: e
                            .labels
                            .iter()
                            .map(|l| {
                                let s = l.offset();
                                let e_off = s + l.len();
                                let (start, end) = if let Some(map) = &utf16_map {
                                    (
                                        map.get(s as usize).copied().unwrap_or(s),
                                        map.get(e_off as usize).copied().unwrap_or(e_off),
                                    )
                                } else {
                                    (s, e_off)
                                };
                                ParseErrorLabel { start, end }
                            })
                            .collect(),
                    })
                    .collect();
                let errors_json =
                    serde_json::to_string(&errors).unwrap_or_else(|_| "[]".to_string());
                let serialized = format!(
                    "{{\"program\":{program_json},\"errors\":{errors_json},\"comments\":[],\"module\":{{}}}}"
                );
                {
                    let mut guard = lock(&st);
                    if guard.build_active {
                        guard
                            .build_cache
                            .estree_json
                            .insert(cache_key, serialized.clone());
                    }
                }
                Ok(serialized)
            },
        )
        .map_err(|e| anyhow!("parseSync: {e:?}"))?;
        host.set("parseSync", f)
            .map_err(|e| anyhow!("bind parseSync: {e:?}"))?;
    }

    // resolveSync(tsconfig, dir, specifier) -> JSON { path?: string }
    {
        let st = state.clone();
        let f = JSFunc::new(
            ctx,
            move |tsconfig: String, dir: String, specifier: String| -> JSResult<String> {
                let mut guard = lock(&st);
                let cache_key = (tsconfig.clone(), dir.clone(), specifier.clone());
                if guard.build_active
                    && let Some(cached) = guard.resolve_sync_cache.get(&cache_key)
                {
                    return Ok(cached.clone());
                }
                let resolver = guard.resolver_for(&tsconfig);
                let out = match resolver.resolve(Path::new(&dir), &specifier) {
                    Ok(res) => serde_json::json!({
                        "path": res.path().to_string_lossy()
                    })
                    .to_string(),
                    Err(_) => "{}".to_string(),
                };
                if guard.build_active {
                    guard.resolve_sync_cache.insert(cache_key, out.clone());
                }
                Ok(out)
            },
        )
        .map_err(|e| anyhow!("resolveSync: {e:?}"))?;
        host.set("resolveSync", f)
            .map_err(|e| anyhow!("bind resolveSync: {e:?}"))?;
    }

    // bundleStart(optionsJson) -> sessionId
    {
        let st = state.clone();
        let f = JSFunc::new(ctx, move |options_json: String| -> JSResult<i64> {
            let mut req: BundleRequest = serde_json::from_str(&options_json)
                .map_err(|e| host_err(format!("parse bundle options: {e}")))?;
            let mut guard = lock(&st);
            if req.abs_working_dir.is_none() {
                req.abs_working_dir = Some(guard.cwd.to_string_lossy().into_owned());
            }
            let session = BundlerSession::new(req, &mut guard.build_cache)
                .map_err(|e| host_err(format!("init bundler session: {e:#}")))?;
            let id = guard.next_bundle_id;
            guard.next_bundle_id += 1;
            guard.bundles.insert(id, session);
            Ok(id)
        })
        .map_err(|e| anyhow!("bundleStart: {e:?}"))?;
        host.set("bundleStart", f)
            .map_err(|e| anyhow!("bind bundleStart: {e:?}"))?;
    }

    // bundleStep(id, replyJson) -> StepOutput JSON
    {
        let st = state.clone();
        let f = JSFunc::new(
            ctx,
            move |id: i64, reply_json: String| -> JSResult<String> {
                let mut guard = lock(&st);
                let HostState {
                    bundles,
                    build_cache,
                    ..
                } = &mut *guard;
                let session = bundles
                    .get_mut(&id)
                    .ok_or_else(|| host_err(format!("unknown bundle session {id}")))?;
                let step = session.step(&reply_json, build_cache);
                serde_json::to_string(&step).map_err(|e| host_err(e.to_string()))
            },
        )
        .map_err(|e| anyhow!("bundleStep: {e:?}"))?;
        host.set("bundleStep", f)
            .map_err(|e| anyhow!("bind bundleStep: {e:?}"))?;
    }

    // bundleResolve(id, specifier, resolveDir) -> JSON { path?: string }
    {
        let st = state.clone();
        let f = JSFunc::new(
            ctx,
            move |id: i64, specifier: String, resolve_dir: String| -> JSResult<String> {
                let mut guard = lock(&st);
                let HostState {
                    bundles,
                    build_cache,
                    ..
                } = &mut *guard;
                let session = bundles
                    .get(&id)
                    .ok_or_else(|| host_err(format!("unknown bundle session {id}")))?;
                match session.resolve_native(&specifier, &resolve_dir, build_cache) {
                    Ok(Some(path)) => Ok(serde_json::json!({ "path": path }).to_string()),
                    _ => Ok("{}".to_string()),
                }
            },
        )
        .map_err(|e| anyhow!("bundleResolve: {e:?}"))?;
        host.set("bundleResolve", f)
            .map_err(|e| anyhow!("bind bundleResolve: {e:?}"))?;
    }

    // bundleDrop(id)
    {
        let st = state.clone();
        let f = JSFunc::new(ctx, move |id: i64| -> JSResult<()> {
            let mut guard = st.lock().unwrap_or_else(|p| p.into_inner());
            guard.bundles.remove(&id);
            Ok(())
        })
        .map_err(|e| anyhow!("bundleDrop: {e:?}"))?;
        host.set("bundleDrop", f)
            .map_err(|e| anyhow!("bind bundleDrop: {e:?}"))?;
    }

    Ok(())
}

/// Resolves the `@lingxia/view` package directory for `project_root` (walking up `node_modules`,
/// then falling back to a monorepo `packages/lingxia-view` checkout).
pub(crate) fn resolve_view_package_dir(project_root: &Path) -> Result<PathBuf> {
    let start = dunce::canonicalize(project_root).unwrap_or_else(|_| project_root.to_path_buf());
    for dir in start.ancestors() {
        let candidate = dir.join("node_modules/@lingxia/view");
        if candidate.join("package.json").is_file() {
            return Ok(dunce::canonicalize(&candidate).unwrap_or(candidate));
        }
        let repo_candidate = dir.join("packages/lingxia-view");
        if repo_candidate.join("package.json").is_file() {
            return Ok(dunce::canonicalize(&repo_candidate).unwrap_or(repo_candidate));
        }
    }
    bail!(
        "{}: `@lingxia/view` is not installed; add it to package.json and run `npm install` there",
        project_root.display()
    )
}

fn build_utf8_to_utf16_map(source: &str) -> Vec<u32> {
    let mut map = vec![0u32; source.len() + 1];
    let mut utf16 = 0u32;
    for (byte_idx, ch) in source.char_indices() {
        let ch_len = ch.len_utf8();
        for slot in &mut map[byte_idx..byte_idx + ch_len] {
            *slot = utf16;
        }
        utf16 += ch.len_utf16() as u32;
    }
    map[source.len()] = utf16;
    map
}

fn convert_program_spans_to_utf16(program: &mut oxc_ast::ast::Program<'_>, map: &[u32]) {
    use oxc_ast_visit::VisitMut;
    struct SpanConverter<'a> {
        map: &'a [u32],
    }
    impl<'a> VisitMut<'a> for SpanConverter<'_> {
        fn visit_span(&mut self, span: &mut oxc_span::Span) {
            if let Some(&s) = self.map.get(span.start as usize) {
                span.start = s;
            }
            if let Some(&e) = self.map.get(span.end as usize) {
                span.end = e;
            }
        }
    }
    let mut conv = SpanConverter { map };
    conv.visit_program(program);
}

#[cfg(all(test, unix))]
pub(crate) mod testing {
    use std::path::{Path, PathBuf};

    /// An lxapp at `root` with one GPU page, `pages/a`, that resolves `@lingxia/view` from this
    /// repository.
    pub(crate) fn gpu_lxapp(root: &Path) {
        let manifest = serde_json::json!({
            "appId": "gpu-test", "appName": "GPU", "version": "1.0.0", "entry": "a",
            "minRuntime": crate::versions::min_runtime_floor(),
        })
        .to_string();
        for (path, text) in [
            ("lxapp.json", manifest.as_str()),
            ("package.json", r#"{"name":"gpu-test","private":true}"#),
            (
                "pages/a/index.tsx",
                "export function render() { return <view className=\"p-4 gap-2\"><text className=\"text-sm\">Hello</text></view>; }\n",
            ),
        ] {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let view = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/lingxia-view");
        std::fs::create_dir_all(root.join("node_modules/@lingxia")).unwrap();
        std::os::unix::fs::symlink(
            view.canonicalize().unwrap(),
            root.join("node_modules/@lingxia/view"),
        )
        .unwrap();
    }

    /// A copy of this repository's `@lingxia/view` the test may edit, beside the workspace's
    /// `node_modules` its engine build resolves from.
    pub(crate) fn editable_view(base: &Path) -> PathBuf {
        fn copy(from: &Path, to: &Path) {
            std::fs::create_dir_all(to).unwrap();
            for entry in std::fs::read_dir(from).unwrap().flatten() {
                let (name, path) = (entry.file_name(), entry.path());
                if ["corpus", "tests", "node_modules"].contains(&name.to_str().unwrap()) {
                    continue;
                }
                if path.is_dir() {
                    copy(&path, &to.join(&name));
                } else {
                    std::fs::copy(&path, to.join(&name)).unwrap();
                }
            }
        }
        let packages = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../packages")
            .canonicalize()
            .unwrap();
        let view = base.join("view");
        copy(&packages.join("lingxia-view"), &view);
        std::os::unix::fs::symlink(packages.join("node_modules"), base.join("node_modules"))
            .unwrap();
        view
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(abi: u32, files: &[(&str, &[u8])]) -> EngineManifest {
        let mut hash = Sha256::new();
        for (file, bytes) in files {
            hash.update(file.as_bytes());
            hash.update([0]);
            hash.update(bytes);
            hash.update([0]);
        }
        EngineManifest {
            abi,
            fingerprint: hash.finalize().iter().map(|b| format!("{b:02x}")).collect(),
            files: files.iter().map(|(file, _)| (*file).to_owned()).collect(),
        }
    }

    #[test]
    fn an_engine_built_from_the_sources_beside_it_loads() {
        let built = manifest(
            1,
            &[
                ("compiler/index.mjs", b"one"),
                ("src/generated/contract.js", b"two"),
            ],
        );
        let same = |file: &str| {
            Some(if file == "compiler/index.mjs" {
                b"one".to_vec()
            } else {
                b"two".to_vec()
            })
        };
        assert_eq!(engine_problem(&built, same), None);
    }

    #[test]
    fn a_windows_crlf_checkout_matches_an_lf_engine_manifest() {
        let built = manifest(
            1,
            &[
                ("compiler/index.mjs", b"line1\nline2\n"),
                ("src/generated/contract.js", b"export const x = 1;\n"),
            ],
        );
        let crlf = |file: &str| {
            Some(if file == "compiler/index.mjs" {
                b"line1\r\nline2\r\n".to_vec()
            } else {
                b"export const x = 1;\r\n".to_vec()
            })
        };
        assert_eq!(engine_problem(&built, crlf), None);
    }

    #[test]
    fn an_engine_older_than_its_sources_is_refused() {
        let built = manifest(
            1,
            &[
                ("compiler/index.mjs", b"one"),
                ("src/generated/contract.js", b"two"),
            ],
        );
        let edited = |file: &str| {
            Some(if file == "compiler/index.mjs" {
                b"edited".to_vec()
            } else {
                b"two".to_vec()
            })
        };
        assert_eq!(engine_problem(&built, edited), Some(EngineProblem::Stale));
        let missing = |file: &str| (file == "compiler/index.mjs").then(|| b"one".to_vec());
        assert_eq!(engine_problem(&built, missing), Some(EngineProblem::Stale));
    }

    #[test]
    fn an_engine_outside_the_served_abis_is_refused() {
        let read = |_: &str| Some(Vec::new());
        let newer = manifest(ENGINE_ABIS.end() + 1, &[]);
        assert_eq!(engine_problem(&newer, read), Some(EngineProblem::NewerAbi));
        let older = manifest(ENGINE_ABIS.start() - 1, &[]);
        assert_eq!(engine_problem(&older, read), Some(EngineProblem::OlderAbi));
    }

    #[test]
    fn the_host_changes_only_the_build_directories() {
        let mut state = HostState::new(PathBuf::from("/app"));
        state.writable = vec![PathBuf::from("/app/dist"), PathBuf::from("/app/.lingxia")];
        assert_eq!(
            state.writable_path("dist/pages/a.js").ok(),
            Some(PathBuf::from("/app/dist/pages/a.js"))
        );
        assert!(state.writable_path("/app/.lingxia/gpu-inputs.json").is_ok());
        assert!(state.writable_path("/app/dist").is_ok());
        assert!(state.writable_path("pages/index.tsx").is_err());
        assert!(state.writable_path("dist/../pages/index.tsx").is_err());
        assert!(state.writable_path("/app/dist-other/a.js").is_err());
        assert!(state.writable_path("/etc/passwd").is_err());
    }

    #[test]
    fn engine_bytecode_cache_keeps_top_two_and_self_heals_corrupt_files() {
        let dir = tempfile::tempdir().unwrap();
        let t0 = filetime::FileTime::from_unix_time(1_700_000_000, 0);
        let t1 = filetime::FileTime::from_unix_time(1_700_000_100, 0);
        let t2 = filetime::FileTime::from_unix_time(1_700_000_200, 0);
        for (name, ft) in [
            ("oldest.rong", t0),
            ("middle.rong", t1),
            ("newest.rong", t2),
            ("stale.tmp-99.rong", t2),
        ] {
            let p = dir.path().join(name);
            fs::write(&p, b"stub").unwrap();
            filetime::set_file_mtime(&p, ft).unwrap();
        }
        fs::write(dir.path().join("writing.tmp-7-0.rong"), b"partial").unwrap();
        prune_engine_bytecode_cache(dir.path(), 2);
        assert!(!dir.path().join("oldest.rong").exists());
        assert!(!dir.path().join("stale.tmp-99.rong").exists());
        assert!(dir.path().join("writing.tmp-7-0.rong").is_file());
        assert!(dir.path().join("middle.rong").is_file());
        assert!(dir.path().join("newest.rong").is_file());

        // Verify `eval_engine_bundle` persists bytecode (where supported) and self-heals a corrupt `.rong` file.
        let engine = LoadedEngine {
            fingerprint: "unit-test-fp-v1".to_string(),
            code: "exports.answer = 42;".to_string(),
        };
        let bc_dir = dir.path().join("bc");
        fs::create_dir_all(&bc_dir).unwrap();
        let key = engine_bytecode_cache_key(&engine_bootstrap(&engine));
        let disk_path = bc_dir.join(format!("{key}.rong"));
        let corrupt = b"RONGJavaScriptCore\0corrupt-payload";
        fs::write(&disk_path, corrupt).unwrap();
        {
            let mut guard = ENGINE_SOURCE_CACHE
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            *guard = None;
        }
        let (_rt, ctx) = super::super::engine::runtime();
        ctx.handle_scope(|| {
            eval_engine_bundle(&ctx, &engine, Some(&bc_dir)).unwrap();
            let val: i32 = ctx
                .eval(Source::from_bytes("globalThis.__lxCompiler.answer"))
                .unwrap();
            assert_eq!(val, 42);
            // An engine that compiles bytecode replaces the corrupt file with a good one.
            if ctx.compile_to_bytecode("1").is_ok() {
                assert_ne!(fs::read(&disk_path).unwrap(), corrupt);
            }
        });
        // Clear in-process cache and verify the regenerated disk `.rong` (if engine supports bytecode) loads cleanly.
        {
            let mut guard = ENGINE_SOURCE_CACHE
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            *guard = None;
        }
        let (_rt2, ctx2) = super::super::engine::runtime();
        ctx2.handle_scope(|| {
            eval_engine_bundle(&ctx2, &engine, Some(&bc_dir)).unwrap();
            let val: i32 = ctx2
                .eval(Source::from_bytes("globalThis.__lxCompiler.answer"))
                .unwrap();
            assert_eq!(val, 42);
        });
    }

    #[test]
    fn the_repo_engine_matches_its_sources() {
        let view_pkg = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/lingxia-view");
        if let Err(err) = load_engine(&view_pkg) {
            panic!("{err:#}");
        }
    }
}
