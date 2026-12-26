import { existsSync, readFileSync, dirname, join, relative, isAbsolute, resolve } from './host.mjs';

const found = new Map();

/** The nearest package.json above `file` that names a package: `{ dir, name, tokens, catalog }`, or undefined.
 * `tokens` and `catalog` are the token stylesheet and the component catalogue it declares
 * (`"lingxia": { "tokens": "./tokens.css", "catalog": "./catalog.json" }`). */
export function packageOf(file) {
  let dir = dirname(file);
  const seen = [];
  for (;;) {
    if (found.has(dir)) break;
    seen.push(dir);
    const manifest = join(dir, 'package.json');
    if (existsSync(manifest)) {
      let json;
      try { json = JSON.parse(readFileSync(manifest, 'utf8')); } catch {}
      const name = json?.name;
      if (typeof name === 'string' && name) { found.set(dir, { dir, name, tokens: json.lingxia?.tokens, catalog: json.lingxia?.catalog }); break; }
    }
    const up = dirname(dir);
    if (up === dir) { found.set(dir, undefined); break; }
    dir = up;
  }
  const result = found.get(dir);
  for (const each of seen) found.set(each, result);
  return result;
}

const posix = path => path.split('\\').join('/');

const builtOnView = new Map();

/**
 * Whether the package in `dir` is written against `@lingxia/view` (it names it among its
 * dependencies): its modules get the View's authoring checks. Any other package (three.js, a
 * physics engine) is plain JavaScript and bundles as it is.
 */
export function viewPackage(dir) {
  if (builtOnView.has(dir)) return builtOnView.get(dir);
  let json;
  try { json = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8')); } catch {}
  const names = ['dependencies', 'peerDependencies', 'devDependencies', 'optionalDependencies']
    .flatMap(field => Object.keys(json?.[field] ?? {}));
  const result = json?.name === '@lingxia/view' || names.includes('@lingxia/view');
  builtOnView.set(dir, result);
  return result;
}

/** Whether `file` is the lxapp's own source: under `root` and not in a node_modules. */
export function authored(root, file) {
  const rel = relative(root, file);
  return !rel.startsWith('..') && !isAbsolute(rel) && !posix(rel).split('/').includes('node_modules');
}

/**
 * How a file is named in ids and source positions: the lxapp's own files by their path in the
 * lxapp; another package's by its package name and path inside it, the same whether it is a
 * workspace link or an installed copy.
 */
export function sourceLabel(root, file) {
  if (authored(root, file)) return posix(relative(root, file));
  const owner = packageOf(file);
  return owner ? `${owner.name}/${posix(relative(owner.dir, file))}` : posix(relative(root, file));
}

/**
 * A dev source map's `sources`, named as in build problems, with each one's package (`null` for the
 * lxapp's own); the View runtime's (under `runtimeRoot`, lower-cased) stay anonymous as `null`.
 */
export function namedSources(root, runtimeRoot, sources) {
  const named = [], packages = [];
  for (const path of sources) {
    const file = resolve(root, path);
    const runtime = path === '<stdin>' || file.toLowerCase().startsWith(runtimeRoot);
    named.push(runtime ? null : sourceLabel(root, file));
    packages.push(runtime || authored(root, file) ? null : packageOf(file)?.name ?? null);
  }
  return { sources: named, packages };
}

/** The lxapp's own View build settings, from `"lingxia"` in its `package.json`. */
/** Whether the lxapp at `root` has Logic: only `"logic": false` in its lxapp.json turns it off. */
export function appLogic(root) {
  let json;
  try { json = JSON.parse(readFileSync(join(root, 'lxapp.json'), 'utf8')); } catch { return true; }
  return json?.logic !== false;
}

export function appSettings(root) {
  let json;
  try { json = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8')); } catch { return { strictClasses: true }; }
  const strictClasses = json?.lingxia?.strictClasses ?? true;
  if (typeof strictClasses !== 'boolean') throw Error(`package.json: lingxia.strictClasses is true or false, not ${JSON.stringify(strictClasses)}`);
  return { strictClasses };
}

function readPackage(dir) {
  let json;
  try { json = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8')); } catch { return undefined; }
  if (typeof json?.name !== 'string' || !json.name) return undefined;
  const peers = Object.keys(json.peerDependencies ?? {}).sort();
  const optionalPeers = new Set(Object.entries(json.peerDependenciesMeta ?? {})
    .filter(([, meta]) => meta?.optional)
    .map(([name]) => name));
  return { dir, name: json.name, tokens: json.lingxia?.tokens, peers, optionalPeers };
}

function findInstalled(name, fromDirs) {
  const parts = name.split('/');
  for (const start of fromDirs) {
    let dir = start;
    for (;;) {
      const candidate = join(dir, 'node_modules', ...parts);
      if (existsSync(join(candidate, 'package.json'))) return readPackage(candidate);
      const up = dirname(dir);
      if (up === dir) break;
      dir = up;
    }
  }
  return undefined;
}

/**
 * Expand `bundled` packages transitively across `peerDependencies`, returning a map of every
 * package that declares `lingxia.tokens`. Missing non-optional peers are recorded in `problems`.
 */
export function peerTokenPackages(root, bundled, problems) {
  const visited = new Map();
  const queue = [...bundled.values()].sort((a, b) => a.name < b.name ? -1 : 1);
  for (const pkg of queue) visited.set(pkg.name, readPackage(pkg.dir) ?? { ...pkg, peers: [], optionalPeers: new Set() });
  const order = [...visited.values()];
  for (let i = 0; i < order.length; i++) {
    const pkg = order[i];
    for (const peerName of pkg.peers) {
      // @lingxia/view is always supplied by the compiler itself and carries no tokens.
      if (peerName === '@lingxia/view') continue;
      if (visited.has(peerName)) continue;
      const peer = findInstalled(peerName, [root, pkg.dir]);
      if (!peer) {
        if (!pkg.optionalPeers.has(peerName))
          problems.push(`${pkg.name}/package.json: VIEW_MODULE: peer dependency ${peerName} of ${pkg.name} is not installed; install ${peerName}`);
        continue;
      }
      visited.set(peer.name, peer);
      order.push(peer);
    }
  }
  // Order peers before the packages that peer on them; break ties by package name.
  const sorted = [];
  const state = new Map();
  const visit = name => {
    if (state.get(name) === 2 || state.get(name) === 1) return;
    state.set(name, 1);
    const pkg = visited.get(name);
    if (pkg) {
      for (const peerName of [...pkg.peers].sort()) {
        if (visited.has(peerName)) visit(peerName);
      }
      sorted.push(pkg);
    }
    state.set(name, 2);
  };
  for (const name of [...visited.keys()].sort()) visit(name);
  const tokens = new Map();
  for (const pkg of sorted) if (pkg.tokens !== undefined) tokens.set(pkg.name, pkg);
  return tokens;
}
