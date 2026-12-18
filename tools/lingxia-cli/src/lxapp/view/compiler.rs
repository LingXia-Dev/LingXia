//! In-process GPU View compiler powered by `rong` and native Rust
//! Oxc (`oxc_parser`, `oxc_resolver`, `oxc_transformer`, `oxc_codegen`, `oxc_minifier`,
//! `oxc_sourcemap`).
//!
//! Replaces spawning external `node` processes in `lxapp/view/gpu.rs` and
//! `commands/dev/gpu_swap.rs`.

use super::bundler::{BundleRequest, BundlerSession};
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
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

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
  globalThis.__lxBuildResult = null;
  const req = JSON.parse(reqJson);
  globalThis.__lxCompiler.buildPages(req.root, req.pages, req.output, req.catalogs, req.options)
    .then(res => {
      globalThis.__lxBuildResult = JSON.stringify({
        ok: true,
        warm: Boolean(res.warm),
        analyzed: Number(res.analysed ?? res.analyzed ?? 0),
        pages: Array.isArray(res.pages) ? res.pages : [],
      });
    })
    .catch(err => {
      globalThis.__lxBuildResult = JSON.stringify({
        ok: false,
        error: String(err && (err.message || err)),
      });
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
    bundles: HashMap<i64, BundlerSession>,
    next_bundle_id: i64,
}

impl HostState {
    fn new(cwd: PathBuf) -> Self {
        Self {
            cwd,
            writable: Vec::new(),
            resolvers: HashMap::new(),
            bundles: HashMap::new(),
            next_bundle_id: 1,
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
}

struct LocalViewCompiler {
    runtime: JSRuntime,
    context: JSContext,
    state: Arc<Mutex<HostState>>,
}

impl ViewCompiler {
    /// Boots the embedded GPU View compiler for an lxapp rooted at `project_root`.
    pub(crate) fn new(project_root: &Path) -> Result<Self> {
        let project_root = project_root.to_path_buf();
        let (tx, rx) = std::sync::mpsc::channel::<WorkerReq>();
        let (init_tx, init_rx) = std::sync::mpsc::channel::<Result<()>>();

        let worker = std::thread::Builder::new()
            .name("lingxia-view-compiler".to_string())
            .stack_size(super::engine::WORKER_STACK_SIZE)
            .spawn(move || {
                let mut local = match LocalViewCompiler::new(&project_root) {
                    Ok(c) => {
                        let _ = init_tx.send(Ok(()));
                        c
                    }
                    Err(err) => {
                        let _ = init_tx.send(Err(err));
                        return;
                    }
                };
                while let Ok(req) = rx.recv() {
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
                            let _ = reply.send(res);
                        }
                    }
                }
            })
            .context("spawn lingxia-view-compiler worker thread")?;

        init_rx
            .recv()
            .map_err(|_| anyhow!("view compiler worker exited during startup"))??;

        Ok(Self {
            tx: Some(tx),
            worker: Some(worker),
        })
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

impl LocalViewCompiler {
    fn new(project_root: &Path) -> Result<Self> {
        let view_pkg = resolve_view_package_dir(project_root)?;
        let engine = load_engine(&view_pkg)?;

        let (runtime, context) = super::engine::runtime();

        let state = Arc::new(Mutex::new(HostState::new(project_root.to_path_buf())));
        context.handle_scope(|| -> Result<()> {
            install_host_bindings(&context, &state, &view_pkg)?;

            context
                .eval::<()>(Source::from_bytes(HOST_POLYFILLS_JS))
                .map_err(|e| anyhow!("eval host polyfills: {e:?}"))?;

            let bootstrap = format!(
                "var __lx_mod = {{ exports: {{}} }};\n\
                 (function(module, exports) {{\n{engine}\n}})(__lx_mod, __lx_mod.exports);\n\
                 globalThis.__lxCompiler = __lx_mod.exports;\n"
            );
            context
                .eval::<()>(Source::from_bytes(bootstrap))
                .map_err(|e| anyhow!("eval view compiler bundle: {e:?}"))?;
            context
                .eval::<()>(Source::from_bytes(DRIVER_JS))
                .map_err(|e| anyhow!("eval view compiler driver: {e:?}"))?;
            Ok(())
        })?;
        let _ = runtime.run_engine_timers();

        Ok(Self {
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
            let mut st = self.state.lock().unwrap_or_else(|p| p.into_inner());
            st.cwd = root.to_path_buf();
            st.writable = vec![normalize_lexically(&root.join(output))];
            if let Some(record) = options.get("inputsRecord").and_then(|v| v.as_str()) {
                let record = normalize_lexically(&root.join(record));
                if let Some(dir) = record.parent() {
                    st.writable.push(dir.to_path_buf());
                }
            }
        }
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
        for _ in 0..100_000 {
            let _ = self.runtime.run_pending_jobs();
            let result: Option<String> = self
                .context
                .eval(Source::from_bytes(
                    "(() => { const r = globalThis.__lxBuildResult; if (r != null) globalThis.__lxBuildResult = null; return r; })()",
                ))
                .map_err(|e| anyhow!("poll __lxBuildResult: {e:?}"))?;
            if let Some(raw) = result {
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

/// The compiler engine `@lingxia/view` ships (`engine/`), so the compiler, its contract and the
/// runtime it bundles are always one release. Refuses an engine this CLI cannot serve, and one
/// older than the package sources it was built from.
fn load_engine(view_pkg: &Path) -> Result<String> {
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
    let engine_path = view_pkg.join("engine/engine.js");
    fs::read_to_string(&engine_path).with_context(|| format!("read {}", engine_path.display()))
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
    let mut hash = Sha256::new();
    for file in &manifest.files {
        // A file the package lacks means other sources too.
        let Some(bytes) = read(file) else {
            return Some(EngineProblem::Stale);
        };
        hash.update(file.as_bytes());
        hash.update([0]);
        hash.update(bytes);
        hash.update([0]);
    }
    let fingerprint: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    (fingerprint != manifest.fingerprint).then_some(EngineProblem::Stale)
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
        let f = JSFunc::new(ctx, |p: String| -> JSResult<String> {
            fs::read_to_string(&p).map_err(|e| host_err(format!("ENOENT: {p}: {e}")))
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
            fs::write(path, content).map_err(|e| host_err(format!("writeFile {p}: {e}")))
        })
        .map_err(|e| anyhow!("writeFileUtf8: {e:?}"))?;
        host.set("writeFileUtf8", f)
            .map_err(|e| anyhow!("bind writeFileUtf8: {e:?}"))?;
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
            fs::rename(source, target).map_err(|e| host_err(format!("rename {from} -> {to}: {e}")))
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
                let path = lock(&st).writable_path(&p)?;
                let path = path.as_path();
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
                    Ok(()) => Ok(()),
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
        let f = JSFunc::new(
            ctx,
            |filename: String, source: String, lang: String| -> JSResult<String> {
                let source_type = match lang.as_str() {
                    "tsx" => SourceType::tsx(),
                    "ts" => SourceType::ts(),
                    "jsx" => SourceType::jsx(),
                    "js" => SourceType::mjs(),
                    _ => SourceType::from_path(&filename).unwrap_or_else(|_| SourceType::tsx()),
                };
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
                Ok(format!(
                    "{{\"program\":{program_json},\"errors\":{errors_json},\"comments\":[],\"module\":{{}}}}"
                ))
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
                let mut guard = st.lock().unwrap_or_else(|p| p.into_inner());
                let resolver = guard.resolver_for(&tsconfig);
                match resolver.resolve(Path::new(&dir), &specifier) {
                    Ok(res) => Ok(serde_json::json!({
                        "path": res.path().to_string_lossy()
                    })
                    .to_string()),
                    Err(_) => Ok("{}".to_string()),
                }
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
            let req: BundleRequest = serde_json::from_str(&options_json)
                .map_err(|e| host_err(format!("parse bundle options: {e}")))?;
            let session = BundlerSession::new(req)
                .map_err(|e| host_err(format!("init bundler session: {e:#}")))?;
            let mut guard = st.lock().unwrap_or_else(|p| p.into_inner());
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
                let mut guard = st.lock().unwrap_or_else(|p| p.into_inner());
                let session = guard
                    .bundles
                    .get_mut(&id)
                    .ok_or_else(|| host_err(format!("unknown bundle session {id}")))?;
                let step = session.step(&reply_json);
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
                let guard = st.lock().unwrap_or_else(|p| p.into_inner());
                let session = guard
                    .bundles
                    .get(&id)
                    .ok_or_else(|| host_err(format!("unknown bundle session {id}")))?;
                match session.resolve_native(&specifier, &resolve_dir) {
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
    fn the_repo_engine_matches_its_sources() {
        let view_pkg = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/lingxia-view");
        if let Err(err) = load_engine(&view_pkg) {
            panic!("{err:#}");
        }
    }
}
