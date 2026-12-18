// The engine build's host: host.mjs's names, served by the lingxia CLI through `globalThis.__lxHost`.
// scripts/build-engine.mjs swaps this file in for host.mjs; nothing else imports it.
// ENGINE_ABI versions this file's `__lxHost` calls and the CLI's `buildPages` call into the engine.
// A minor line freezes it; a patch may add only a call the engine can do without.
import theme from 'tailwindcss/theme.css';

export const ENGINE_ABI = 1;

const host = globalThis.__lxHost;

// node:url
export function fileURLToPath(input) {
  const raw = typeof input === 'string' ? input : (input && input.href ? input.href : String(input));
  if (!raw.startsWith('file://')) return raw;
  let p = decodeURIComponent(raw.slice('file://'.length));
  if (/^\/[A-Za-z]:/.test(p)) p = p.slice(1);
  return p;
}
export function pathToFileURL(p) {
  const normalized = String(p).replace(/\\/g, '/');
  const prefix = normalized.startsWith('/') ? 'file://' : 'file:///';
  return new URL(prefix + encodeURI(normalized));
}

// node:path
const isWin = host.platform === 'win32';
export const sep = isWin ? '\\' : '/';

function normParts(parts, allowAboveRoot) {
  const res = [];
  for (let i = 0; i < parts.length; i++) {
    const p = parts[i];
    if (!p || p === '.') continue;
    if (p === '..') {
      if (res.length && res[res.length - 1] !== '..') res.pop();
      else if (allowAboveRoot) res.push('..');
    } else {
      res.push(p);
    }
  }
  return res;
}

export function isAbsolute(p) {
  p = String(p);
  if (!p) return false;
  if (p.startsWith('/')) return true;
  if (isWin && (/^[A-Za-z]:[\\/]/.test(p) || p.startsWith('\\\\'))) return true;
  return false;
}

export function normalize(p) {
  p = String(p);
  if (!p) return '.';
  const slash = p.replace(/\\/g, '/');
  let prefix = '';
  let body = slash;
  if (/^[A-Za-z]:\//.test(body)) {
    prefix = body.slice(0, 3);
    body = body.slice(3);
  } else if (body.startsWith('/')) {
    prefix = '/';
    body = body.slice(1);
  }
  const trailing = body.length > 0 && body.endsWith('/');
  const parts = normParts(body.split('/'), !prefix);
  let out = prefix + parts.join('/');
  if (!out) out = '.';
  else if (trailing && !out.endsWith('/')) out += '/';
  return isWin ? out.replace(/\//g, '\\') : out;
}

export function join(...args) {
  const filtered = args.filter(a => a !== undefined && a !== null && String(a).length > 0).map(String);
  if (!filtered.length) return '.';
  return normalize(filtered.join('/'));
}

export function resolve(...args) {
  let resolved = '';
  for (let i = args.length - 1; i >= 0; i--) {
    const p = args[i];
    if (!p) continue;
    const s = String(p);
    resolved = resolved ? s + '/' + resolved : s;
    if (isAbsolute(s)) break;
  }
  if (!isAbsolute(resolved)) {
    const cwd = host.cwd ? host.cwd() : '/';
    resolved = cwd + (resolved ? '/' + resolved : '');
  }
  let out = normalize(resolved);
  if (out.length > 1 && (out.endsWith('/') || out.endsWith('\\'))) out = out.slice(0, -1);
  return out;
}

export function dirname(p) {
  p = String(p);
  if (!p) return '.';
  const slash = p.replace(/\\/g, '/');
  let end = slash.length;
  while (end > 1 && slash.charCodeAt(end - 1) === 47) end--;
  const idx = slash.lastIndexOf('/', end - 1);
  if (idx < 0) return '.';
  if (idx === 0) return isWin ? '\\' : '/';
  const out = slash.slice(0, idx);
  return isWin ? out.replace(/\//g, '\\') : out;
}

export function basename(p, ext) {
  p = String(p).replace(/\\/g, '/');
  let end = p.length;
  while (end > 1 && p.charCodeAt(end - 1) === 47) end--;
  const idx = p.lastIndexOf('/', end - 1);
  let base = p.slice(idx + 1, end);
  if (ext && base.endsWith(ext)) base = base.slice(0, -ext.length);
  return base;
}

export function extname(p) {
  const base = basename(p);
  const idx = base.lastIndexOf('.');
  return idx <= 0 ? '' : base.slice(idx);
}

export function relative(from, to) {
  from = resolve(from).replace(/\\/g, '/');
  to = resolve(to).replace(/\\/g, '/');
  const fromCmp = isWin ? from.toLowerCase() : from;
  const toCmp = isWin ? to.toLowerCase() : to;
  if (fromCmp === toCmp) return '';
  const fromParts = from.split('/').filter(Boolean);
  const toParts = to.split('/').filter(Boolean);
  const fromCmpParts = fromCmp.split('/').filter(Boolean);
  const toCmpParts = toCmp.split('/').filter(Boolean);
  let common = 0;
  const max = Math.min(fromCmpParts.length, toCmpParts.length);
  while (common < max && fromCmpParts[common] === toCmpParts[common]) common++;
  const up = [];
  for (let i = common; i < fromParts.length; i++) up.push('..');
  const down = toParts.slice(common);
  const joined = up.concat(down).join('/');
  return isWin ? joined.replace(/\//g, '\\') : joined;
}

// node:fs
function toPath(p) {
  if (p && typeof p === 'object' && p.href) return fileURLToPath(p);
  const s = String(p);
  return s.startsWith('file://') ? fileURLToPath(s) : s;
}

function decodeBase64(b64) {
  const chars = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  const lookup = new Uint8Array(128);
  for (let i = 0; i < chars.length; i++) lookup[chars.charCodeAt(i)] = i;
  let len = b64.length;
  while (len > 0 && b64.charCodeAt(len - 1) === 61) len--;
  const out = new Uint8Array((len * 3) >> 2);
  let p = 0;
  for (let i = 0; i < len; i += 4) {
    const a = lookup[b64.charCodeAt(i)];
    const b = lookup[b64.charCodeAt(i + 1)];
    const c = i + 2 < len ? lookup[b64.charCodeAt(i + 2)] : 0;
    const d = i + 3 < len ? lookup[b64.charCodeAt(i + 3)] : 0;
    out[p++] = (a << 2) | (b >> 4);
    if (i + 2 < len) out[p++] = ((b & 15) << 4) | (c >> 2);
    if (i + 3 < len) out[p++] = ((c & 3) << 6) | d;
  }
  return out;
}

export function existsSync(p) {
  const path = toPath(p);
  return Boolean(host.existsSync(path));
}

export function readFileSync(p, options) {
  const path = toPath(p);
  const enc = typeof options === 'string' ? options : options?.encoding;
  if (enc) {
    return host.readFileUtf8(path);
  }
  const b64 = host.readFileBase64(path);
  const bytes = decodeBase64(b64);
  bytes.readUInt16BE = off => (bytes[off] << 8) | bytes[off + 1];
  bytes.readUInt16LE = off => bytes[off] | (bytes[off + 1] << 8);
  bytes.readUInt32BE = off => ((bytes[off] << 24) >>> 0) + (bytes[off + 1] << 16) + (bytes[off + 2] << 8) + bytes[off + 3];
  bytes.readUInt32LE = off => (bytes[off] + (bytes[off + 1] << 8) + (bytes[off + 2] << 16) + ((bytes[off + 3] << 24) >>> 0));
  bytes.toString = (e, start = 0, end = bytes.length) => {
    let s = '';
    for (let i = start; i < Math.min(end, bytes.length); i++) s += String.fromCharCode(bytes[i]);
    return s;
  };
  return bytes;
}

export function readdirSync(p) {
  return JSON.parse(host.readdirSync(toPath(p)));
}

export function realpathSync(p) {
  return host.realpathSync(toPath(p));
}

export function statSync(p) {
  const s = JSON.parse(host.statSync(toPath(p)));
  return {
    size: s.size,
    mtimeMs: s.mtimeMs,
    isFile: () => Boolean(s.isFile),
    isDirectory: () => Boolean(s.isDirectory),
  };
}

// node:fs/promises
export async function readFile(p, options) {
  return readFileSync(p, options);
}
export async function mkdir(p, options) {
  host.mkdirSync(toPath(p), Boolean(options?.recursive));
}
export async function writeFile(p, contents) {
  host.writeFileUtf8(toPath(p), String(contents));
}
export async function copyFile(src, dest) {
  const from = toPath(src), to = toPath(dest);
  if (typeof host.copyFileSync === 'function') host.copyFileSync(from, to);
  else host.writeFileUtf8(to, host.readFileUtf8(from));
}
export async function realpath(p) {
  return realpathSync(p);
}
export async function rename(from, to) {
  host.renameSync(toPath(from), toPath(to));
}
export async function rm(p, options) {
  host.rmSync(toPath(p), Boolean(options?.recursive), Boolean(options?.force));
}
export async function stat(p) {
  return statSync(p);
}

// node:crypto
export function createHash(alg) {
  if (alg !== 'sha256') throw new Error('Unsupported hash algorithm: ' + alg);
  const chunks = [];
  return {
    update(data) { chunks.push(String(data)); return this; },
    digest(enc) {
      if (enc && enc !== 'hex') throw new Error('Unsupported digest encoding: ' + enc);
      return host.sha256Hex(chunks.join(''));
    },
  };
}
export function randomInt(min, max) {
  if (max === undefined) { max = min; min = 0; }
  return min + host.randomInt(max - min);
}

// node:module
export function createRequire(fromPath) {
  const dir = dirname(String(fromPath));
  const req = () => { throw new Error('Dynamic require() is not supported in embedded compiler'); };
  req.resolve = specifier => {
    const res = JSON.parse(host.resolveSync('', dir, String(specifier)));
    if (res && res.path) return res.path;
    throw new Error("Cannot find module '" + specifier + "'");
  };
  return req;
}

// rolldown
export function parseSync(filename, source, options) {
  const lang = options?.lang ?? '';
  const raw = host.parseSync(String(filename), String(source), String(lang));
  return JSON.parse(raw);
}

export class ResolverFactory {
  constructor(options = {}) {
    this._tsconfig = options?.tsconfig?.configFile ?? '';
  }
  sync(dir, specifier) {
    const raw = host.resolveSync(this._tsconfig, String(dir), String(specifier));
    return JSON.parse(raw);
  }
}

// esbuild
export async function build(options) {
  const resolveHandlers = [];
  const loadHandlers = [];
  let activeId = -1;

  const builderApi = {
    onResolve(opts, cb) {
      resolveHandlers.push({ filter: opts.filter, namespace: opts.namespace || '', cb });
    },
    onLoad(opts, cb) {
      loadHandlers.push({ filter: opts.filter, namespace: opts.namespace || '', cb });
    },
    async resolve(specifier, opts = {}) {
      // Run matching onResolve plugins first (respecting pluginData), then fall back to Rust resolver.
      const resolveDir = opts.resolveDir || '';
      const kind = opts.kind || 'import-statement';
      const pluginData = opts.pluginData;
      for (const h of resolveHandlers) {
        if (h.namespace && h.namespace !== 'file') continue;
        if (!h.filter.test(specifier)) continue;
        const out = await h.cb({
          path: specifier,
          importer: opts.importer || '',
          namespace: 'file',
          resolveDir,
          kind,
          pluginData,
        });
        if (out) return out;
      }
      const raw = host.bundleResolve(activeId, String(specifier), String(resolveDir));
      return JSON.parse(raw);
    },
  };

  for (const plugin of options.plugins ?? []) {
    if (plugin && typeof plugin.setup === 'function') {
      await plugin.setup(builderApi);
    }
  }

  const serializable = {
    stdin: options.stdin ?? null,
    entryPoints: options.entryPoints ?? null,
    bundle: Boolean(options.bundle),
    splitting: Boolean(options.splitting),
    format: options.format ?? 'esm',
    minify: Boolean(options.minify),
    metafile: Boolean(options.metafile),
    sourcemap: options.sourcemap ?? null,
    external: options.external ?? [],
    jsxFactory: options.jsxFactory ?? 'h',
    jsxFragment: options.jsxFragment ?? 'Fragment',
    inject: options.inject ?? [],
    outdir: options.outdir ?? null,
    outfile: options.outfile ?? null,
    absWorkingDir: options.absWorkingDir ?? host.cwd(),
    tsconfigRaw: options.tsconfigRaw ?? null,
    hasResolvePlugins: resolveHandlers.length > 0,
    hasLoadPlugins: loadHandlers.length > 0,
    resolveFilters: resolveHandlers.map(h => ({
      source: h.filter.source,
      flags: h.filter.flags,
      namespace: h.namespace,
    })),
    loadFilters: loadHandlers.map(h => ({
      source: h.filter.source,
      flags: h.filter.flags,
      namespace: h.namespace,
    })),
  };

  activeId = host.bundleStart(JSON.stringify(serializable));
  let replyJson = '';
  try {
    while (true) {
      const step = JSON.parse(host.bundleStep(activeId, replyJson));
      if (step.kind === 'done') return step.result;
      if (step.kind === 'error') throw new Error(step.message);
      if (step.kind === 'onResolve') {
        let matched = null;
        for (const h of resolveHandlers) {
          if (h.namespace && h.namespace !== (step.args.namespace || 'file')) continue;
          if (!h.filter.test(step.args.path)) continue;
          const out = await h.cb(step.args);
          if (out) { matched = out; break; }
        }
        replyJson = JSON.stringify(matched);
      } else if (step.kind === 'onLoad') {
        let matched = null;
        for (const h of loadHandlers) {
          if (h.namespace) {
            if (h.namespace !== (step.args.namespace || 'file')) continue;
          } else if (step.args.namespace && step.args.namespace !== 'file') {
            continue;
          }
          if (!h.filter.test(step.args.path)) continue;
          const out = await h.cb(step.args);
          if (out) { matched = out; break; }
        }
        replyJson = JSON.stringify(matched);
      } else {
        throw new Error('Unknown bundler step: ' + step.kind);
      }
    }
  } finally {
    host.bundleDrop(activeId);
  }
}

export const packagePath = file => join(host.packageDir, file);

export const tailwindTheme = async () => theme;
