// The globals `lib.webworker` types that a View page does not have: the deny table. `webworker`
// comes from TypeScript's own lib (scripts/worker-scope.mjs); `denied` from a real View isolate
// (lingxia-view's `worker_scope` test). Neither is written by hand.
import ts from 'typescript';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { DENIED_HINTS } from './denied-hints.mjs';

export const WORKER_SCOPE = fileURLToPath(new URL('./worker-scope.json', import.meta.url));
const LIBS = ['lib.webworker.d.ts', 'lib.webworker.importscripts.d.ts'];

/** Every global value `lib.webworker` declares, sorted: its `var`s, functions and namespaces. */
export function webworkerGlobals() {
  const dir = dirname(createRequire(import.meta.url).resolve('typescript'));
  const names = new Set();
  for (const lib of LIBS) {
    const file = ts.createSourceFile(lib, readFileSync(join(dir, lib), 'utf8'), ts.ScriptTarget.Latest);
    for (const statement of file.statements) {
      if (ts.isVariableStatement(statement)) for (const declaration of statement.declarationList.declarations) names.add(declaration.name.getText(file));
      else if ((ts.isFunctionDeclaration(statement) || ts.isModuleDeclaration(statement)) && statement.name) names.add(statement.name.getText(file));
    }
  }
  return [...names].sort();
}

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
