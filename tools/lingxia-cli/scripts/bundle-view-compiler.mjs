#!/usr/bin/env node
// Generates tools/lingxia-cli/assets/view-compiler/bundle.js — a zero-dependency pure-JS CJS
// bundle of packages/lingxia-view/compiler/index.mjs + tailwindcss@4.3.3 + postcss + regexpu-core,
// with all Node/esbuild/rolldown APIs bridged to Rust via globalThis.__lxHost.
//
// Run from repo root whenever packages/lingxia-view/compiler/ changes:
//   node tools/lingxia-cli/scripts/bundle-view-compiler.mjs

import { build } from '../../../packages/node_modules/esbuild/lib/main.js';
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(here, '../../..');
const entry = resolve(repoRoot, 'packages/lingxia-view/compiler/index.mjs');
const outFile = resolve(repoRoot, 'tools/lingxia-cli/assets/view-compiler/bundle.js');

const SHIMS = {
  'node:url': `
export function fileURLToPath(input) {
  const raw = typeof input === 'string' ? input : (input && input.href ? input.href : String(input));
  if (!raw.startsWith('file://')) return raw;
  let p = decodeURIComponent(raw.slice('file://'.length));
  if (/^\\/[A-Za-z]:/.test(p)) p = p.slice(1);
  return p;
}
export function pathToFileURL(p) {
  const normalized = String(p).replace(/\\\\/g, '/');
  const prefix = normalized.startsWith('/') ? 'file://' : 'file:///';
  return new URL(prefix + encodeURI(normalized));
}
`,

  'node:path': `
const isWin = globalThis.__lxHost?.platform === 'win32';
export const sep = isWin ? '\\\\' : '/';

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
  if (isWin && (/^[A-Za-z]:[\\\\/]/.test(p) || p.startsWith('\\\\\\\\'))) return true;
  return false;
}

export function normalize(p) {
  p = String(p);
  if (!p) return '.';
  const slash = p.replace(/\\\\/g, '/');
  let prefix = '';
  let body = slash;
  if (/^[A-Za-z]:\\//.test(body)) {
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
  return isWin ? out.replace(/\\//g, '\\\\') : out;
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
    const cwd = globalThis.__lxHost?.cwd ? globalThis.__lxHost.cwd() : '/';
    resolved = cwd + (resolved ? '/' + resolved : '');
  }
  let out = normalize(resolved);
  if (out.length > 1 && (out.endsWith('/') || out.endsWith('\\\\'))) out = out.slice(0, -1);
  return out;
}

export function dirname(p) {
  p = String(p);
  if (!p) return '.';
  const slash = p.replace(/\\\\/g, '/');
  let end = slash.length;
  while (end > 1 && slash.charCodeAt(end - 1) === 47) end--;
  const idx = slash.lastIndexOf('/', end - 1);
  if (idx < 0) return '.';
  if (idx === 0) return isWin ? '\\\\' : '/';
  const out = slash.slice(0, idx);
  return isWin ? out.replace(/\\//g, '\\\\') : out;
}

export function basename(p, ext) {
  p = String(p).replace(/\\\\/g, '/');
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
  from = resolve(from).replace(/\\\\/g, '/');
  to = resolve(to).replace(/\\\\/g, '/');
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
  return isWin ? joined.replace(/\\//g, '\\\\') : joined;
}

export default { sep, isAbsolute, normalize, join, resolve, dirname, basename, extname, relative };
`,

  'node:fs': `
import { fileURLToPath } from 'node:url';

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
  if (path === '/__lx_virtual__/tailwindcss/theme.css') return true;
  return Boolean(globalThis.__lxHost.existsSync(path));
}

export function readFileSync(p, options) {
  const path = toPath(p);
  if (path === '/__lx_virtual__/tailwindcss/theme.css') return globalThis.__twDefaultTheme;
  const enc = typeof options === 'string' ? options : options?.encoding;
  if (enc) {
    return globalThis.__lxHost.readFileUtf8(path);
  }
  const b64 = globalThis.__lxHost.readFileBase64(path);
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
  return JSON.parse(globalThis.__lxHost.readdirSync(toPath(p)));
}

export function realpathSync(p) {
  return globalThis.__lxHost.realpathSync(toPath(p));
}

export function statSync(p) {
  const s = JSON.parse(globalThis.__lxHost.statSync(toPath(p)));
  return {
    size: s.size,
    mtimeMs: s.mtimeMs,
    isFile: () => Boolean(s.isFile),
    isDirectory: () => Boolean(s.isDirectory),
  };
}

export default { existsSync, readFileSync, readdirSync, realpathSync, statSync };
`,

  'node:fs/promises': `
import { fileURLToPath } from 'node:url';
import { readFileSync, realpathSync, statSync } from 'node:fs';

function toPath(p) {
  if (p && typeof p === 'object' && p.href) return fileURLToPath(p);
  const s = String(p);
  return s.startsWith('file://') ? fileURLToPath(s) : s;
}

export async function readFile(p, options) {
  return readFileSync(p, options);
}
export async function mkdir(p, options) {
  globalThis.__lxHost.mkdirSync(toPath(p), Boolean(options?.recursive));
}
export async function writeFile(p, contents) {
  globalThis.__lxHost.writeFileUtf8(toPath(p), String(contents));
}
export async function realpath(p) {
  return realpathSync(p);
}
export async function rename(from, to) {
  globalThis.__lxHost.renameSync(toPath(from), toPath(to));
}
export async function rm(p, options) {
  globalThis.__lxHost.rmSync(toPath(p), Boolean(options?.recursive), Boolean(options?.force));
}
export async function stat(p) {
  return statSync(p);
}

export default { readFile, mkdir, writeFile, realpath, rename, rm, stat };
`,

  'node:crypto': `
export function createHash(alg) {
  if (alg !== 'sha256') throw new Error('Unsupported hash algorithm: ' + alg);
  const chunks = [];
  return {
    update(data) { chunks.push(String(data)); return this; },
    digest(enc) {
      if (enc && enc !== 'hex') throw new Error('Unsupported digest encoding: ' + enc);
      return globalThis.__lxHost.sha256Hex(chunks.join(''));
    },
  };
}
export function randomInt(min, max) {
  if (max === undefined) { max = min; min = 0; }
  return min + globalThis.__lxHost.randomInt(max - min);
}
export default { createHash, randomInt };
`,

  'node:module': `
import { dirname } from 'node:path';
export function createRequire(fromPath) {
  const dir = dirname(String(fromPath));
  const req = () => { throw new Error('Dynamic require() is not supported in embedded compiler'); };
  req.resolve = specifier => {
    const res = JSON.parse(globalThis.__lxHost.resolveSync('', dir, String(specifier)));
    if (res && res.path) return res.path;
    throw new Error("Cannot find module '" + specifier + "'");
  };
  return req;
}
export default { createRequire };
`,

  'rolldown/utils': `
export function parseSync(filename, source, options) {
  const lang = options?.lang ?? '';
  const raw = globalThis.__lxHost.parseSync(String(filename), String(source), String(lang));
  return JSON.parse(raw);
}
`,

  'rolldown/experimental': `
export class ResolverFactory {
  constructor(options = {}) {
    this._tsconfig = options?.tsconfig?.configFile ?? '';
  }
  sync(dir, specifier) {
    const raw = globalThis.__lxHost.resolveSync(this._tsconfig, String(dir), String(specifier));
    return JSON.parse(raw);
  }
}
`,

  'esbuild': `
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
      const raw = globalThis.__lxHost.bundleResolve(activeId, String(specifier), String(resolveDir));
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
    absWorkingDir: options.absWorkingDir ?? null,
    tsconfigRaw: options.tsconfigRaw ?? null,
    hasResolvePlugins: resolveHandlers.length > 0,
    hasLoadPlugins: loadHandlers.length > 0,
  };

  activeId = globalThis.__lxHost.bundleStart(JSON.stringify(serializable));
  let replyJson = '';
  try {
    while (true) {
      const step = JSON.parse(globalThis.__lxHost.bundleStep(activeId, replyJson));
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
    globalThis.__lxHost.bundleDrop(activeId);
  }
}
`,
};



const unicodePropsRoot = resolve(repoRoot, 'packages/node_modules/regenerate-unicode-properties');
function buildUnicodePropsTable() {
  const entries = [];
  for (const cat of ['Binary_Property', 'General_Category', 'Property_of_Strings', 'Script', 'Script_Extensions']) {
    const dir = resolve(unicodePropsRoot, cat);
    for (const file of readdirSync(dir)) {
      if (!file.endsWith('.js')) continue;
      const key = `${cat}/${file.slice(0, -3)}`;
      entries.push(`  ${JSON.stringify(key)}: () => require(${JSON.stringify(`regenerate-unicode-properties/${key}.js`)}),`);
    }
  }
  return `const TABLE = {\n${entries.join('\n')}\n};\nmodule.exports = function(p) { const fn = TABLE[p]; if (!fn) throw new Error('Unknown unicode prop: ' + p); return fn(); };\n`;
}

const result = await build({
  write: false,
  entryPoints: [entry],
  outfile: outFile,
  bundle: true,
  minifyWhitespace: true,
  minifySyntax: true,
  format: 'cjs',
  platform: 'neutral',
  mainFields: ['module', 'main'],
  conditions: ['import', 'default'],
  target: 'es2020',
  // Resolve the compiler URL against the installed View package at runtime.
  define: {
    'import.meta.url': 'globalThis.__lxViewCompilerUrl',
  },
  plugins: [
    {
      name: 'lx-host-shims',
      setup(builder) {
        builder.onResolve({ filter: /^(?:node:)?(?:fs(?:\/promises)?|path|crypto|url|module)$|^rolldown\/|^esbuild$/ }, args => {
          const key = args.path.startsWith('node:') || args.path.startsWith('rolldown/') || args.path === 'esbuild'
            ? args.path
            : `node:${args.path}`;
          if (Object.prototype.hasOwnProperty.call(SHIMS, key)) {
            return { path: key, namespace: 'lx-shim' };
          }
          throw new Error(`Unshimmed external import in view compiler: ${args.path}`);
        });
        builder.onLoad({ filter: /.*/, namespace: 'lx-shim' }, args => ({
          contents: SHIMS[args.path],
          loader: 'js',
        }));
        builder.onResolve({ filter: /^__lx_unicode_props__$/ }, () => ({
          path: '__lx_unicode_props__',
          namespace: 'lx-unicode-props',
        }));
        builder.onLoad({ filter: /.*/, namespace: 'lx-unicode-props' }, () => ({
          contents: buildUnicodePropsTable(),
          loader: 'js',
          resolveDir: resolve(repoRoot, 'packages'),
        }));
        // Patch regexpu-core's dynamic require(`regenerate-unicode-properties/${path}.js`) to static dispatch.
        builder.onLoad({ filter: /regexpu-core[\\/]rewrite-pattern\.js$/ }, async args => {
          const { readFile } = await import('node:fs/promises');
          let text = await readFile(args.path, 'utf8');
          text = text.replace(
            /require\(`regenerate-unicode-properties\/\$\{\s*path\s*\}\.js`\)/,
            'require("__lx_unicode_props__")(path)',
          );
          return { contents: text, loader: 'js', resolveDir: dirname(args.path) };
        });
        // Replace import.meta.resolve('tailwindcss/theme.css') with virtual file URL.
        builder.onLoad({ filter: /(?:tailwind|suggest)\.mjs$/ }, async args => {
          const { readFile } = await import('node:fs/promises');
          let text = await readFile(args.path, 'utf8');
          text = text.replaceAll(
            "import.meta.resolve('tailwindcss/theme.css')",
            "'file:///__lx_virtual__/tailwindcss/theme.css'",
          );
          return { contents: text, loader: 'js', resolveDir: dirname(args.path) };
        });
      },
    },
  ],
});

const assets = [
  [outFile, result.outputFiles[0].contents],
  ...['dist/lib.js', 'theme.css'].map(file => [
    resolve(repoRoot, 'tools/lingxia-cli/assets/tailwindcss', file.split('/').pop()),
    readFileSync(resolve(repoRoot, 'packages/node_modules/tailwindcss', file)),
  ]),
];
for (const [path, contents] of assets) {
  if (process.argv.includes('--check')) {
    if (!readFileSync(path).equals(contents)) throw Error(`Stale compiler asset: ${path}; run node tools/lingxia-cli/scripts/bundle-view-compiler.mjs`);
  } else {
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, contents);
  }
}
