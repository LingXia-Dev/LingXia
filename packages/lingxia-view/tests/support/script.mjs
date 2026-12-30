// Evaluates compiled View scripts as the native loader does: each file's function is called with a
// `require` that loads `lx:view/*` from `dist` once per context, and a page is named `page.js`, a
// chunk by its specifier.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { runInContext, runInThisContext } from 'node:vm';

// The realm-global checkpoint budget module boot declares, once per realm; `abort` is the latest flag.
const BUDGET = `let __lx_b = 0, __lx_cp;
(set => set)((abort) => { __lx_cp = () => { if (Atomics.load(abort, 0) !== 0) { __lx_b = 0; return true; } __lx_b = 1000; return false; }; __lx_b = 0; })`;
const budgets = new WeakMap();
let thisRealm;

/** Declares the checkpoints' budget in `context` (this realm when none) for flag `abort`. */
export function installCheckpoints(context, abort) {
  let set = context ? budgets.get(context) : thisRealm;
  if (!set) {
    set = context ? runInContext(BUDGET, context) : runInThisContext(BUDGET);
    if (context) budgets.set(context, set); else thisRealm = set;
  }
  set(abort);
}

export function loadScripts(dist, context, abort = new Uint32Array(1)) {
  const run = (source, filename) => context ? runInContext(source, context, { filename }) : runInThisContext(source, { filename });
  installCheckpoints(context, abort);
  const cache = new Map();
  const call = (source, module = { exports: {} }, filename = 'page.js') => { run(source, filename)(require, module, module.exports, abort); return module.exports; };
  function require(specifier) {
    const sdk = specifier === 'lx:sdk-view/1';
    if (!sdk && !specifier.startsWith('lx:view/')) throw Error(`VIEW_MODULE: ${specifier} is not lx:view/*`);
    if (!cache.has(specifier)) {
      const module = { exports: {} };
      cache.set(specifier, module);
      const file = sdk ? new URL('../../../../crates/lingxia-view/src/engine/sdk-runtime.js', import.meta.url)
        : join(dist, '_view', `${specifier.slice('lx:view/'.length)}.js`);
      call(readFileSync(file, 'utf8'), module, specifier);
    }
    return cache.get(specifier).exports;
  }
  return { run: source => call(source), require };
}

export const manifestOf = text => JSON.parse(text.split('\n', 1)[0].replace('// LingXia View module; ', ''));
