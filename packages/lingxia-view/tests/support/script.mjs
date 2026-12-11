// Evaluates compiled View scripts as the native loader does: each file's function is called with a
// `require` that loads `lx:view/*` from `dist` once per context, and a page is named `page.js`, a
// chunk by its specifier.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { runInContext, runInThisContext } from 'node:vm';

const load = Atomics.load;

export function loadScripts(dist, context, abort = new Uint32Array(1)) {
  const run = (source, filename) => context ? runInContext(source, context, { filename }) : runInThisContext(source, { filename });
  const cache = new Map();
  const call = (source, module = { exports: {} }, filename = 'page.js') => { run(source, filename)(require, module, module.exports, abort, load); return module.exports; };
  function require(specifier) {
    if (!specifier.startsWith('lx:view/')) throw Error(`VIEW_MODULE: ${specifier} is not lx:view/*`);
    if (!cache.has(specifier)) {
      const module = { exports: {} };
      cache.set(specifier, module);
      call(readFileSync(join(dist, '_view', `${specifier.slice('lx:view/'.length)}.js`), 'utf8'), module, specifier);
    }
    return cache.get(specifier).exports;
  }
  return { run: source => call(source), require };
}

export const manifestOf = text => JSON.parse(text.split('\n', 1)[0].replace('// LingXia View module; ', ''));
