// Dev builds only: a saved page module runs in the isolate of the one it replaces, against the
// same runtime, so hook state stays by reference. As in Fast Refresh, a component whose hook
// signature changed starts afresh, with what it renders.
import { render, page } from './state.js';
import { configureClasses, configuredClasses } from '../style/classes.js';
import { configureFonts, configuredFonts } from './fonts.js';
import { configureSourceMap, configuredSourceMap } from './errors.js';
import { takeComponentNames, restoreComponentNames } from './elements.js';

let enabled = false, saved = null;
const composed = new WeakMap();

// The compiler stamps a component or custom hook with `__lxsig`, its own hook calls, and
// `__lxhooks`, the custom hooks it calls, whose signatures join its own.
function compose(fn, seen) {
  if (seen.has(fn)) return '';
  seen.add(fn);
  let signature = fn.__lxsig;
  let hooks = [];
  try { hooks = typeof fn.__lxhooks === 'function' ? fn.__lxhooks() : []; } catch {}
  for (const hook of hooks) if (typeof hook === 'function' && typeof hook.__lxsig === 'string') signature += `\n${compose(hook, seen)}`;
  return signature;
}

/** `fn`'s hook signature, or undefined outside dev builds or for code the compiler did not see. */
export function signatureOf(fn) {
  if (!enabled || typeof fn !== 'function' || typeof fn.__lxsig !== 'string') return undefined;
  let signature = composed.get(fn);
  if (signature === undefined) composed.set(fn, signature = compose(fn, new Set()));
  return signature;
}

/** Entering `scope`, rendered by `fn`: its signature. After a swap, a changed one makes the scope fresh. */
export function enterScope(scope, fn) {
  const signature = signatureOf(fn);
  const before = signature === undefined ? undefined : page.swap?.signatures.get(scope);
  if (before !== undefined && before !== signature) (render.candidate.fresh ??= []).push(scope);
  return signature;
}

/** Whether `scope` is, or is inside, a scope this render remounts. */
export function freshScope(scope) {
  const fresh = render.candidate?.fresh;
  if (!fresh) return false;
  for (const prefix of fresh) if (scope === prefix || (scope.startsWith(prefix) && scope[prefix.length] === '/')) return true;
  return false;
}

// Before the new module runs: what it may replace, and each scope's signature by its cells.
function begin() {
  const signatures = new Map();
  for (const [key, cell] of page.locals) if (typeof cell.sig === 'string') signatures.set(JSON.parse(key)[0], cell.sig);
  saved = {
    globals: Reflect.ownKeys(globalThis).map(key => [key, Object.getOwnPropertyDescriptor(globalThis, key)]),
    classes: configuredClasses(), fonts: configuredFonts(), sourceMap: configuredSourceMap(),
    swap: page.swap, candidate: render.candidate, pending: page.pending, updates: new Map(page.updates),
    names: takeComponentNames(),
  };
  page.swap = { signatures };
}

const same = (a, b) => a.value === b.value && a.get === b.get && a.set === b.set &&
  a.writable === b.writable && a.enumerable === b.enumerable && a.configurable === b.configurable;

// The new module failed to load or render: the old one runs on as it was.
function rollback() {
  if (!saved) return;
  const { globals, classes, fonts, sourceMap, swap, candidate, pending, updates, names } = saved;
  saved = null;
  const before = new Map(globals);
  for (const key of Reflect.ownKeys(globalThis)) {
    if (before.has(key)) continue;
    try { delete globalThis[key]; } catch {}
  }
  for (const [key, descriptor] of globals) {
    const now = Object.getOwnPropertyDescriptor(globalThis, key);
    if (now && same(now, descriptor)) continue;
    try { Object.defineProperty(globalThis, key, descriptor); } catch {}
  }
  configureClasses(classes);
  configureFonts(...fonts);
  configureSourceMap(sourceMap);
  restoreComponentNames(names);
  page.swap = swap;
  render.candidate = candidate;
  page.pending = pending;
  page.updates.clear();
  for (const [cell, value] of updates) page.updates.set(cell, value);
}

// The new module rendered: nothing to put back.
function settle() { saved = null; }

export function enableHotSwap() {
  enabled = true;
  globalThis.__lingxiaHotSwap ??= Object.freeze({ begin, rollback, settle });
}
