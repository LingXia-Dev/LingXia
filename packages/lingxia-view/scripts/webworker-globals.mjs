// `lib.webworker`'s global names from this TypeScript's lib. Generation and tests only: the
// compiler reads the checked-in compiler/worker-scope.json, so it never loads TypeScript.
import ts from 'typescript';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';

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

