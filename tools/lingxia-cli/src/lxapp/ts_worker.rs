//! Shared TypeScript worker process for `typecheck` and `action_types`.
//!
//! Loading `typescript` in Node costs hundreds of milliseconds per cold start. This module keeps
//! one worker per `(project root, typescript package)` warm while a [`SessionGuard`] is live
//! (across a `lingxia dev` session or a single `lingxia build`), and runs one-shot calls in a
//! single Node process otherwise. Wrapper configs under `.lingxia/typecheck/` are updated only
//! when their content changes so incremental `.tsbuildinfo` survives across runs.

use anyhow::{Context, Result, anyhow, bail};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Newline-delimited JSON worker over stdin/stdout. Loads `typescript` once at startup and serves
/// both `typecheck` (wrapping tsconfigs + `ts.createSolutionBuilder`) and `action_types` requests.
const WORKER_SCRIPT: &str = r#"
const { createRequire } = await import('node:module');
const path = await import('node:path');
const fs = await import('node:fs');
const { createInterface } = await import('node:readline');

const typescriptDir = process.argv[1];
const ts = createRequire(path.join(typescriptDir, 'package.json'))('typescript');

function formatChain(msg, indent = '') {
  if (typeof msg === 'string') return indent + msg;
  let out = indent + msg.messageText;
  for (const next of msg.next ?? []) out += '\n' + formatChain(next, indent + '  ');
  return out;
}

function formatDiagnostic(d, root) {
  const body = `TS${d.code}: ${formatChain(d.messageText)}`;
  if (d.file && d.start !== undefined) {
    const { line, character } = d.file.getLineAndCharacterOfPosition(d.start);
    const file = path.relative(root, d.file.fileName).split(path.sep).join('/');
    return `${file}:${line + 1}:${character + 1}: ${body}`;
  }
  return body;
}

function writeIfChanged(file, content) {
  try {
    if (fs.readFileSync(file, 'utf8') === content) return;
  } catch {}
  fs.writeFileSync(file, content);
}

function handleTypecheck(root) {
  const out = path.join(root, '.lingxia', 'typecheck');
  fs.mkdirSync(out, { recursive: true });
  const rel = file => {
    const r = path.relative(out, file).split(path.sep).join('/');
    return r.startsWith('.') ? r : `./${r}`;
  };
  const wrappers = new Map();
  const kept = new Set();
  function normKey(p) {
    const s = path.resolve(p).replace(/\\/g, '/');
    return process.platform === 'win32' ? s.toLowerCase() : s;
  }
  function wrap(config) {
    const k = normKey(config);
    if (wrappers.has(k)) return wrappers.get(k);
    const name = `${wrappers.size}-${path.basename(config, '.json')}`;
    const wrapper = path.join(out, `${name}.json`);
    wrappers.set(k, wrapper);
    kept.add(`${name}.json`);
    const read = ts.readConfigFile(config, ts.sys.readFile);
    if (read.error) throw Error(ts.flattenDiagnosticMessageText(read.error.messageText, ' '));
    const parsed = ts.parseJsonConfigFileContent(read.config, ts.sys, path.dirname(config), undefined, config);
    const options = parsed.options;
    const compilerOptions = { tsBuildInfoFile: `./${name}.tsbuildinfo` };
    // Only where tsc has a root: a composite project's defaults to its config directory, which the
    // wrapper's location would otherwise move. Sources linked in from outside must stay legal.
    const rootDir = options.rootDir ?? (options.composite ? path.dirname(config) : undefined);
    if (rootDir) compilerOptions.rootDir = rel(rootDir);
    if (!options.noEmit) {
      compilerOptions.outDir = `./${name}.out`;
      if (options.declarationDir) compilerOptions.declarationDir = `./${name}.out`;
    }
    const references = (parsed.projectReferences ?? []).map(reference => ({
      path: rel(wrap(ts.resolveProjectReferencePath(reference))),
    }));
    const text = JSON.stringify({ extends: rel(config), compilerOptions, references }, null, 1);
    writeIfChanged(wrapper, text);
    return wrapper;
  }
  const entry = wrap(path.join(root, 'tsconfig.json'));
  // Remove obsolete wrapper configs so removed references do not linger, while preserving
  // `.tsbuildinfo` and `.out` for incremental builds.
  for (const existing of fs.readdirSync(out)) {
    if (existing.endsWith('.json') && !kept.has(existing)) {
      fs.rmSync(path.join(out, existing), { force: true });
    }
  }
  const problems = [];
  const host = ts.createSolutionBuilderHost(
    ts.sys,
    undefined,
    diagnostic => {
      if (diagnostic.category === ts.DiagnosticCategory.Error) {
        problems.push(formatDiagnostic(diagnostic, root));
      }
    },
    () => {},
  );
  const builder = ts.createSolutionBuilder(host, [entry], { pretty: false });
  const status = builder.build();
  if (status !== ts.ExitStatus.Success && problems.length === 0) {
    throw Error(`TypeScript exited with status ${status}`);
  }
  return { ok: true, problems };
}

function handleActionTypes(root, logics) {
  const key = file => path.resolve(file).toLowerCase();
  const seen = new Set();
  function project(config, logic) {
    const dedup = config + '\0' + logic;
    if (seen.has(dedup) || !ts.sys.fileExists(config)) return null;
    seen.add(dedup);
    const read = ts.readConfigFile(config, ts.sys.readFile);
    if (read.error) throw Error(ts.flattenDiagnosticMessageText(read.error.messageText, ' '));
    const parsed = ts.parseJsonConfigFileContent(read.config, ts.sys, path.dirname(config), undefined, config);
    if (parsed.fileNames.some(file => key(file) === key(logic))) return parsed;
    for (const reference of parsed.projectReferences ?? []) {
      const found = project(ts.resolveProjectReferencePath(reference), logic);
      if (found) return found;
    }
    return null;
  }
  const pages = {};
  const groups = new Map();
  for (const logic of logics) {
    const parsed = project(path.join(root, 'tsconfig.json'), logic);
    if (!parsed) { pages[logic] = { error: 'unprojected', files: [] }; continue; }
    const id = JSON.stringify(parsed.options) + parsed.fileNames.filter(f => f.endsWith('.d.ts')).join();
    if (!groups.has(id)) groups.set(id, { parsed, logics: [] });
    groups.get(id).logics.push(logic);
  }
  for (const { parsed, logics: groupLogics } of groups.values()) {
    // The modules and the project's ambient declarations; their imports resolve from there.
    const ambient = parsed.fileNames.filter(file => file.endsWith('.d.ts'));
    const options = { ...parsed.options, noEmit: true, composite: false, incremental: false, declaration: false, emitDeclarationOnly: false };
    const program = ts.createProgram({ rootNames: [...groupLogics, ...ambient], options });
    const checker = program.getTypeChecker();
    const byKey = new Map(program.getSourceFiles().map(file => [key(file.fileName), file]));
    const own = file => !file.fileName.split(/[\\/]/).includes('node_modules') && !program.isSourceFileDefaultLibrary(file);
    function graph(start) {
      const files = new Set(ambient.map(file => path.resolve(file)));
      const stack = [start];
      while (stack.length) {
        const file = stack.pop();
        if (!file || !own(file) || (files.has(path.resolve(file.fileName)) && file !== start)) continue;
        files.add(path.resolve(file.fileName));
        for (const specifier of file.imports ?? []) {
          const resolved = program.getResolvedModule?.(file, specifier.text, program.getModeForUsageLocation(file, specifier))?.resolvedModule;
          if (resolved) stack.push(byKey.get(key(resolved.resolvedFileName)));
        }
      }
      return [...files];
    }
    for (const logic of groupLogics) {
      const source = byKey.get(key(logic));
      const files = source ? graph(source) : [];
      const module = source && checker.getSymbolAtLocation(source);
      const exported = module && checker.tryGetMemberInModuleExports('default', module);
      const page = exported && checker.getTypeOfSymbol(exported).getProperty('__lxPage');
      const declared = page && checker.getTypeOfSymbol(page).getProperty('actions');
      if (!declared) { pages[logic] = { error: 'undefined', files }; continue; }
      const actions = checker.getTypeOfSymbol(declared);
      if (actions.flags & (ts.TypeFlags.Any | ts.TypeFlags.Unknown) || checker.getIndexInfosOfType(actions).length) {
        pages[logic] = { error: 'unknown', files };
        continue;
      }
      const found = [];
      let bad;
      for (const property of checker.getPropertiesOfType(actions)) {
        const signatures = checker.getSignaturesOfType(checker.getTypeOfSymbol(property), ts.SignatureKind.Call);
        if (!signatures.length) { bad = property.name; break; }
        // As `View<typeof page>` types it: an action returning an async iterable streams.
        const stream = signatures.some(signature => checker.getReturnTypeOfSignature(signature).getProperties()
          .some(member => String(member.escapedName).startsWith('__@asyncIterator')));
        found.push({ name: property.name, stream });
      }
      pages[logic] = bad ? { error: 'unknown', name: bad, files } : { actions: found, files };
    }
  }
  return { ok: true, pages };
}

// `lxapp`: the lxapp that takes the plugin from its folder. `files` are what the CLI generates for
// the plugin, read in place of those in its folder, and the plugin's own errors are reported too.
function handleEmitPluginDts(root, entry, outDir, lxapp) {
  const generated = new Map(Object.entries(lxapp?.files ?? {}).map(([file, text]) => [path.join(root, file), text]));
  const readFile = file => generated.get(path.resolve(file)) ?? ts.sys.readFile(file);
  let baseOptions = {
    target: ts.ScriptTarget.ES2020,
    module: ts.ModuleKind.ESNext,
    moduleResolution: ts.ModuleResolutionKind.Bundler,
    strict: true,
    skipLibCheck: true,
    esModuleInterop: true,
    allowSyntheticDefaultImports: true,
  };
  let ambient = [];
  for (const candidate of [
    path.join(root, 'tsconfig.logic.json'),
    path.join(root, '.lingxia', 'tsconfig.logic.json'),
    path.join(root, 'tsconfig.json'),
  ]) {
    if (!generated.has(candidate) && !ts.sys.fileExists(candidate)) continue;
    const read = ts.readConfigFile(candidate, readFile);
    if (read.error) continue;
    const parsed = ts.parseJsonConfigFileContent(read.config, ts.sys, path.dirname(candidate), undefined, candidate);
    if (parsed.fileNames.length > 0 || Object.keys(parsed.options).length > 0) {
      baseOptions = { ...baseOptions, ...parsed.options };
      ambient = parsed.fileNames.filter(f => f.endsWith('.d.ts') && !generated.has(path.resolve(f)));
      break;
    }
  }
  const typesDir = path.join(outDir, '_types');
  fs.mkdirSync(typesDir, { recursive: true });
  const options = {
    ...baseOptions,
    noEmit: false,
    declaration: true,
    emitDeclarationOnly: true,
    composite: false,
    incremental: false,
    noEmitOnError: false,
    rootDir: root,
    declarationDir: typesDir,
    outDir: typesDir,
  };
  ambient.push(...[...generated.keys()].filter(f => f.endsWith('.d.ts')));
  const host = ts.createCompilerHost(options);
  if (lxapp) {
    const { fileExists } = host;
    host.fileExists = file => generated.has(path.resolve(file)) || fileExists(file);
    host.readFile = readFile;
    // A plugin nobody ran `npm install` in takes the lxapp's packages.
    const beside = path.join(lxapp.root, 'lxapp.ts');
    const resolve = (name, file, mode) => ts.resolveModuleName(name, file, options, host, undefined, undefined, mode);
    host.resolveModuleNameLiterals = (literals, file, _redirect, _options, source) => literals.map(literal => {
      const mode = ts.getModeForUsageLocation(source, literal, options);
      const own = resolve(literal.text, file, mode);
      return own.resolvedModule ? own : resolve(literal.text, beside, mode);
    });
    // The packages `types` names are looked for beside the config file.
    if (!resolve('@lingxia/logic', entry).resolvedModule) options.configFilePath = beside;
  }
  const program = ts.createProgram({ rootNames: [entry, ...ambient], options, host });
  // An unchanged file keeps its time: the lxapp's own check stays up to date.
  const emitResult = program.emit(undefined, (file, text) => {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    writeIfChanged(file, text);
  });
  const found = [...emitResult.diagnostics];
  for (const file of lxapp ? program.getSourceFiles() : []) {
    if (file.isDeclarationFile || program.isSourceFileFromExternalLibrary(file)) continue;
    found.push(...program.getSyntacticDiagnostics(file), ...program.getSemanticDiagnostics(file));
  }
  const problems = [...new Set(found
    .filter(d => d.category === ts.DiagnosticCategory.Error)
    .map(d => formatDiagnostic(d, lxapp?.root ?? root)))];
  const relStem = path.relative(root, entry).replace(/\.[^.]+$/, '').split(path.sep).join('/');
  const dtsPath = path.join(typesDir, `${relStem}.d.ts`);
  if (!fs.existsSync(dtsPath)) {
    if (problems.length > 0 && !lxapp) {
      return { ok: false, error: problems.join('\n') };
    }
    fs.writeFileSync(path.join(outDir, 'api.d.ts'), 'declare const _api: Record<string, never>;\nexport default _api;\n');
    return { ok: true, problems };
  }
  const reexport = `export type * from "./_types/${relStem}";\nexport { default } from "./_types/${relStem}";\n`;
  writeIfChanged(path.join(outDir, 'api.d.ts'), reexport);
  return { ok: true, problems };
}

function handleCheckPluginApiCompat(root, oldDts, newDts) {
  const checkDir = path.join(root, '.lingxia', 'compat-check');
  fs.mkdirSync(checkDir, { recursive: true });
  const toImport = target => {
    const rel = path.relative(checkDir, target).split(path.sep).join('/');
    return rel.startsWith('.') ? rel : `./${rel}`;
  };
  const checkFile = path.join(checkDir, 'compat.ts');
  const source = [
    `import type OldPlugin from ${JSON.stringify(toImport(oldDts))};`,
    `import type NewPlugin from ${JSON.stringify(toImport(newDts))};`,
    `declare const __candidate: typeof NewPlugin;`,
    `const __compat: typeof OldPlugin = __candidate;`,
    `void __compat;`,
    `export {};`,
  ].join('\n') + '\n';
  fs.writeFileSync(checkFile, source);
  try {
    const options = {
      target: ts.ScriptTarget.ES2020,
      module: ts.ModuleKind.ESNext,
      moduleResolution: ts.ModuleResolutionKind.Bundler,
      strict: true,
      noEmit: true,
      skipLibCheck: false,
    };
    const program = ts.createProgram([checkFile], options);
    const diagnostics = ts.getPreEmitDiagnostics(program, program.getSourceFile(checkFile));
    const problems = diagnostics
      .filter(d => d.category === ts.DiagnosticCategory.Error)
      .map(d => formatChain(d.messageText));
    return { ok: true, problems };
  } finally {
    try { fs.rmSync(checkDir, { recursive: true, force: true }); } catch {}
  }
}

for await (const line of createInterface({ input: process.stdin })) {
  if (!line.trim()) continue;
  let req;
  try {
    req = JSON.parse(line);
  } catch (error) {
    process.stdout.write(JSON.stringify({ ok: false, error: String(error?.message ?? error) }) + '\n');
    continue;
  }
  try {
    let reply;
    if (req.op === 'typecheck') {
      reply = handleTypecheck(req.root);
    } else if (req.op === 'action_types') {
      reply = handleActionTypes(req.root, req.logics);
    } else if (req.op === 'emit_plugin_dts') {
      reply = handleEmitPluginDts(req.root, req.entry, req.outDir, req.lxapp);
    } else if (req.op === 'check_plugin_api_compat') {
      reply = handleCheckPluginApiCompat(req.root, req.oldDts, req.newDts);
    } else {
      reply = { ok: false, error: `unknown op: ${req.op}` };
    }
    process.stdout.write(JSON.stringify(reply) + '\n');
  } catch (error) {
    process.stdout.write(JSON.stringify({ ok: false, error: String(error?.message ?? error) }) + '\n');
  }
}
"#;

struct Worker {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

fn worker_start_error(error: std::io::Error) -> anyhow::Error {
    let message = match error.raw_os_error() {
        #[cfg(unix)]
        Some(libc::EMFILE) => {
            "Failed to start Node.js: too many files are open in this process. Raise the limit in this shell (ulimit -n 10240) and start again."
        }
        #[cfg(unix)]
        Some(libc::ENFILE) => {
            "Failed to start Node.js: too many files are open on this system. Close some applications and start again."
        }
        _ => "Failed to start Node.js TypeScript worker; is Node.js installed?",
    };
    anyhow::Error::new(error).context(message)
}

impl Worker {
    fn spawn(root: &Path, typescript: &Path) -> Result<Self> {
        let mut child = Command::new("node")
            .args(["--input-type=module", "--eval", WORKER_SCRIPT])
            .arg(typescript)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(worker_start_error)?;
        let stdin = child.stdin.take().context("ts worker stdin")?;
        let stdout = BufReader::new(child.stdout.take().context("ts worker stdout")?);
        Ok(Self {
            child,
            stdin,
            stdout,
        })
    }

    fn request<Req: Serialize, Res: DeserializeOwned>(&mut self, req: &Req) -> Result<Res> {
        serde_json::to_writer(&mut self.stdin, req)?;
        self.stdin.write_all(b"\n")?;
        self.stdin.flush()?;
        let mut line = String::new();
        let bytes = self.stdout.read_line(&mut line)?;
        if bytes == 0 {
            bail!("TypeScript worker exited unexpectedly");
        }
        serde_json::from_str(&line).context("unreadable TypeScript worker reply")
    }

    fn shutdown(mut self) {
        drop(self.stdin);
        let _ = self.child.wait();
    }
}

type WorkerKey = (PathBuf, PathBuf);
static SESSIONS: AtomicUsize = AtomicUsize::new(0);
static POOL: Mutex<BTreeMap<WorkerKey, Arc<Mutex<Option<Worker>>>>> = Mutex::new(BTreeMap::new());

/// Keeps TypeScript workers alive across calls until every active guard is dropped.
pub(crate) struct SessionGuard;

pub(crate) fn keep_alive() -> SessionGuard {
    SESSIONS.fetch_add(1, Ordering::AcqRel);
    SessionGuard
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        if SESSIONS.fetch_sub(1, Ordering::AcqRel) == 1 {
            shutdown_all();
        }
    }
}

pub(crate) fn shutdown_all() {
    let entries: Vec<Arc<Mutex<Option<Worker>>>> = {
        let mut pool = POOL.lock().unwrap_or_else(|p| p.into_inner());
        std::mem::take(&mut *pool).into_values().collect()
    };
    for slot in entries {
        if let Some(worker) = slot.lock().unwrap_or_else(|p| p.into_inner()).take() {
            worker.shutdown();
        }
    }
}

fn canonical(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn call<Req: Serialize, Res: DeserializeOwned>(
    root: &Path,
    typescript: &Path,
    req: &Req,
) -> Result<Res> {
    if SESSIONS.load(Ordering::Acquire) == 0 {
        let mut worker = Worker::spawn(root, typescript)?;
        let res = worker.request(req);
        worker.shutdown();
        return res;
    }
    let key = (canonical(root), canonical(typescript));
    let slot = {
        let mut pool = POOL.lock().unwrap_or_else(|p| p.into_inner());
        if SESSIONS.load(Ordering::Acquire) == 0 {
            drop(pool);
            let mut worker = Worker::spawn(root, typescript)?;
            let res = worker.request(req);
            worker.shutdown();
            return res;
        }
        pool.entry(key)
            .or_insert_with(|| Arc::new(Mutex::new(None)))
            .clone()
    };
    let mut guard = slot.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(worker) = guard.as_mut() {
        match worker.request(req) {
            Ok(res) => return Ok(res),
            Err(_) => {
                if let Some(dead) = guard.take() {
                    dead.shutdown();
                }
            }
        }
    }
    let mut worker = Worker::spawn(root, typescript)?;
    let res = worker.request(req);
    if res.is_ok() && SESSIONS.load(Ordering::Acquire) > 0 {
        *guard = Some(worker);
    } else {
        worker.shutdown();
    }
    res
}

#[derive(Serialize)]
struct TypecheckReq<'a> {
    op: &'static str,
    root: &'a Path,
}

#[derive(Deserialize)]
struct TypecheckRes {
    ok: bool,
    #[serde(default)]
    problems: Vec<String>,
    #[serde(default)]
    error: Option<String>,
}

/// Runs `tsc -b` via the shared TypeScript worker, preserving `.tsbuildinfo` when wrapper configs
/// are unchanged.
pub(crate) fn typecheck(root: &Path, typescript: &Path) -> Result<Vec<String>> {
    let reply: TypecheckRes = call(
        root,
        typescript,
        &TypecheckReq {
            op: "typecheck",
            root,
        },
    )?;
    if !reply.ok {
        let message = reply.error.unwrap_or_else(|| "unknown error".into());
        bail!("Type check failed:\n{message}");
    }
    Ok(reply.problems)
}

#[derive(Serialize)]
struct ActionTypesReq<'a> {
    op: &'static str,
    root: &'a Path,
    logics: &'a [&'a Path],
}

#[derive(Deserialize)]
struct ActionTypesRes {
    ok: bool,
    #[serde(default)]
    pages: serde_json::Value,
    #[serde(default)]
    error: Option<String>,
}

/// Reads composed page actions through the shared TypeScript worker.
pub(crate) fn action_types(
    root: &Path,
    typescript: &Path,
    logics: &[&Path],
) -> Result<serde_json::Value> {
    let reply: ActionTypesRes = call(
        root,
        typescript,
        &ActionTypesReq {
            op: "action_types",
            root,
            logics,
        },
    )?;
    if !reply.ok {
        let message = reply.error.unwrap_or_else(|| "unknown error".into());
        return Err(anyhow!(message));
    }
    Ok(reply.pages)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EmitPluginDtsReq<'a> {
    op: &'static str,
    root: &'a Path,
    entry: &'a Path,
    out_dir: &'a Path,
    lxapp: Option<PluginLxApp<'a>>,
}

/// The lxapp that takes a plugin from its folder.
#[derive(Serialize)]
pub(crate) struct PluginLxApp<'a> {
    pub root: &'a Path,
    /// What the CLI generates for the plugin, by path in its folder; nothing is written there.
    pub files: BTreeMap<&'a str, String>,
}

/// Emits `api.d.ts` (and transitive `_types/*.d.ts`) from an `lxplugin.ts` entry.
/// For an lxapp it returns the plugin's own errors too, with paths from the lxapp.
pub(crate) fn emit_plugin_dts(
    root: &Path,
    typescript: &Path,
    entry: &Path,
    out_dir: &Path,
    lxapp: Option<PluginLxApp>,
) -> Result<Vec<String>> {
    let reply: TypecheckRes = call(
        root,
        typescript,
        &EmitPluginDtsReq {
            op: "emit_plugin_dts",
            root,
            entry,
            out_dir,
            lxapp,
        },
    )?;
    if !reply.ok {
        let message = reply.error.unwrap_or_else(|| "unknown error".into());
        bail!("Failed to emit plugin api.d.ts:\n{message}");
    }
    Ok(reply.problems)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CheckPluginApiCompatReq<'a> {
    op: &'static str,
    root: &'a Path,
    old_dts: &'a Path,
    new_dts: &'a Path,
}

/// Verifies that `new_dts` is assignable to `old_dts` (SemVer minor/patch backward compatibility).
pub(crate) fn check_plugin_api_compat(
    root: &Path,
    typescript: &Path,
    old_dts: &Path,
    new_dts: &Path,
) -> Result<Vec<String>> {
    let reply: TypecheckRes = call(
        root,
        typescript,
        &CheckPluginApiCompatReq {
            op: "check_plugin_api_compat",
            root,
            old_dts,
            new_dts,
        },
    )?;
    if !reply.ok {
        let message = reply.error.unwrap_or_else(|| "unknown error".into());
        bail!("Failed to check plugin API compatibility:\n{message}");
    }
    Ok(reply.problems)
}

#[cfg(test)]
fn active_worker_pid(root: &Path, typescript: &Path) -> Option<u32> {
    let key = (canonical(root), canonical(typescript));
    let slot = POOL.lock().unwrap().get(&key)?.clone();
    let guard = slot.lock().unwrap();
    guard.as_ref().map(|worker| worker.child.id())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn exhausting_descriptors_is_distinct_from_a_missing_node_binary() {
        for code in [libc::EMFILE, libc::ENFILE] {
            let error = worker_start_error(std::io::Error::from_raw_os_error(code));
            let message = error.to_string();
            assert_eq!(message.contains("ulimit -n 10240"), code == libc::EMFILE);
            assert!(!message.contains("installed"));
            assert!(!message.contains("ENFILE") && !message.contains("RLIMIT"));
            let cause = error.downcast_ref::<std::io::Error>().unwrap();
            assert_eq!(cause.raw_os_error(), Some(code));
        }
        let missing = worker_start_error(std::io::Error::from_raw_os_error(libc::ENOENT));
        assert!(missing.to_string().contains("is Node.js installed?"));
    }

    fn repo_typescript() -> Option<PathBuf> {
        let dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/node_modules/typescript");
        dir.is_dir().then_some(dir)
    }

    #[test]
    fn resident_worker_reuses_process_preserves_tsbuildinfo_and_reports_persistent_errors() {
        let Some(ts_dir) = repo_typescript() else {
            return;
        };
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::write(
            root.join("tsconfig.json"),
            r#"{ "compilerOptions": { "strict": true, "noEmit": true, "incremental": true, "target": "ES2020", "module": "ESNext" }, "include": ["src/**/*.ts"] }"#,
        )
        .unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        let file = root.join("src/a.ts");
        std::fs::write(&file, "export const n: number = 'bad';\n").unwrap();

        let guard = keep_alive();
        let first = typecheck(root, &ts_dir).unwrap();
        assert_eq!(first.len(), 1, "{first:?}");
        assert!(first[0].contains("TS2322"), "{first:?}");
        let pid1 = active_worker_pid(root, &ts_dir).expect("resident worker should stay alive");
        let build_info = root.join(".lingxia/typecheck/0-tsconfig.tsbuildinfo");
        assert!(build_info.is_file(), "expected incremental tsbuildinfo");

        // Second run without editing must reuse the same worker PID and still report the error.
        let second = typecheck(root, &ts_dir).unwrap();
        assert_eq!(second.len(), 1, "{second:?}");
        assert!(second[0].contains("TS2322"), "{second:?}");
        let pid2 = active_worker_pid(root, &ts_dir).expect("resident worker should stay alive");
        assert_eq!(pid1, pid2, "resident worker should reuse the same Node PID");

        // Fixing the file clears the error on the same worker.
        std::fs::write(&file, "export const n: number = 42;\n").unwrap();
        let third = typecheck(root, &ts_dir).unwrap();
        assert!(third.is_empty(), "{third:?}");
        assert_eq!(active_worker_pid(root, &ts_dir), Some(pid1));

        drop(guard);
        assert_eq!(active_worker_pid(root, &ts_dir), None);
    }

    #[test]
    fn emit_plugin_dts_and_semver_compat_check_detect_breaking_api_changes() {
        let Some(ts_dir) = repo_typescript() else {
            return;
        };
        let temp = tempfile::tempdir().unwrap();
        let v1_root = temp.path().join("v1");
        let v2_compat_root = temp.path().join("v2-compat");
        let v2_break_root = temp.path().join("v2-break");
        for dir in [&v1_root, &v2_compat_root, &v2_break_root] {
            std::fs::create_dir_all(dir.join("out")).unwrap();
        }
        std::fs::write(
            v1_root.join("lxplugin.ts"),
            "export interface PayResult { ok: boolean }\nconst api = { async pay(orderId: string): Promise<PayResult> { return { ok: Boolean(orderId) }; } };\nexport default api;\n",
        )
        .unwrap();
        std::fs::write(
            v2_compat_root.join("lxplugin.ts"),
            "export interface PayResult { ok: boolean; txId?: string }\nconst api = { async pay(orderId: string, memo?: string): Promise<PayResult> { void memo; return { ok: Boolean(orderId) }; }, async refund(txId: string): Promise<void> { void txId; } };\nexport default api;\n",
        )
        .unwrap();
        std::fs::write(
            v2_break_root.join("lxplugin.ts"),
            "export interface PayResult { ok: boolean }\nconst api = { async pay(orderId: number): Promise<PayResult> { return { ok: orderId > 0 }; } };\nexport default api;\n",
        )
        .unwrap();

        emit_plugin_dts(
            &v1_root,
            &ts_dir,
            &v1_root.join("lxplugin.ts"),
            &v1_root.join("out"),
            None,
        )
        .unwrap();
        emit_plugin_dts(
            &v2_compat_root,
            &ts_dir,
            &v2_compat_root.join("lxplugin.ts"),
            &v2_compat_root.join("out"),
            None,
        )
        .unwrap();
        emit_plugin_dts(
            &v2_break_root,
            &ts_dir,
            &v2_break_root.join("lxplugin.ts"),
            &v2_break_root.join("out"),
            None,
        )
        .unwrap();

        let compat_problems = check_plugin_api_compat(
            temp.path(),
            &ts_dir,
            &v1_root.join("out/api.d.ts"),
            &v2_compat_root.join("out/api.d.ts"),
        )
        .unwrap();
        assert!(
            compat_problems.is_empty(),
            "additive API change must pass: {compat_problems:?}"
        );

        let break_problems = check_plugin_api_compat(
            temp.path(),
            &ts_dir,
            &v1_root.join("out/api.d.ts"),
            &v2_break_root.join("out/api.d.ts"),
        )
        .unwrap();
        assert!(
            !break_problems.is_empty(),
            "breaking parameter change must fail"
        );
    }
}
