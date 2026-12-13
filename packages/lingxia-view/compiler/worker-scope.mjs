// The globals `lib.webworker` types that a View page does not have: the deny table. `webworker`
// comes from TypeScript's own lib (scripts/webworker-globals.mjs, run at generation only:
// the published compiler must not load TypeScript); `denied` from a real View isolate
// (lingxia-view's `worker_scope` test). Neither is written by hand.
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { DENIED_HINTS } from './denied-hints.mjs';

export const WORKER_SCOPE = fileURLToPath(new URL('./worker-scope.json', import.meta.url));

let table;
/** `{ webworker, denied }` as checked in. */
export function workerScope() {
  return table ??= JSON.parse(readFileSync(WORKER_SCOPE, 'utf8'));
}

const denied = () => new Set(workerScope().denied);

/** The build error for a reference to `name`, a global `lib.webworker` types and View lacks; or undefined. */
export function deniedGlobal(name) {
  if (!denied().has(name)) return undefined;
  const hint = DENIED_HINTS.find(([names]) => names.includes(name))?.[1] ?? 'do it in Logic and reach it through an action';
  return `VIEW_GLOBAL: View has no ${name}; ${hint}`;
}
