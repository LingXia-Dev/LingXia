// The View's own runtime meets the deny table too: a global the isolate lacks fails at run time
// (`setTimeout` once broke requestAdapter on phones), so the runtime reaches none unguarded. Nor
// does it wait on the page's timers, which a hidden page throttles: its waits are `hostWait`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import ts from 'typescript';
import { workerScope } from '../compiler/worker-scope.mjs';

const SRC = fileURLToPath(new URL('../src', import.meta.url));

function files(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap(entry => {
    const path = join(dir, entry.name);
    // `testing/` runs under Node, not in a View isolate.
    if (entry.isDirectory()) return entry.name === 'generated' || entry.name === 'testing' ? [] : files(path);
    return entry.name.endsWith('.js') ? [path] : [];
  });
}

/** Free references to `denied` names in `source`: not declared in the file, not a property, not under `typeof`. */
export function deniedUses(source, denied) {
  const file = ts.createSourceFile('x.js', source, ts.ScriptTarget.Latest, true, ts.ScriptKind.JS);
  const declared = new Set();
  const uses = [];
  const visit = node => {
    if ((ts.isVariableDeclaration(node) || ts.isFunctionDeclaration(node) || ts.isClassDeclaration(node) || ts.isParameter(node) || ts.isImportSpecifier(node) || ts.isImportClause(node) || ts.isNamespaceImport(node) || ts.isBindingElement(node)) && node.name && ts.isIdentifier(node.name)) declared.add(node.name.text);
    if (ts.isIdentifier(node) && denied.has(node.text)) {
      const parent = node.parent;
      const property = (ts.isPropertyAccessExpression(parent) && parent.name === node) || (ts.isPropertyAssignment(parent) && parent.name === node)
        || ((ts.isMethodDeclaration(parent) || ts.isPropertyDeclaration(parent) || ts.isGetAccessor(parent) || ts.isSetAccessor(parent)) && parent.name === node)
        || ts.isExportSpecifier(parent);
      if (!property && !ts.isTypeOfExpression(parent)) uses.push({ name: node.text, line: file.getLineAndCharacterOfPosition(node.getStart()).line + 1 });
    }
    ts.forEachChild(node, visit);
  };
  visit(file);
  return uses.filter(use => !declared.has(use.name));
}

test("the runtime uses no global a View isolate lacks, except behind typeof or globalThis's optional reads", () => {
  const denied = new Set(workerScope().denied);
  const found = files(SRC).flatMap(path => deniedUses(readFileSync(path, 'utf8'), denied).map(use => `${relative(SRC, path)}:${use.line} ${use.name}`));
  assert.deepEqual(found, []);
});

test('a bare setTimeout is found; a typeof test, a globalThis read and a local are not', () => {
  const denied = new Set(['setTimeout']);
  assert.deepEqual(deniedUses('await new Promise(r => setTimeout(r, 1));', denied).map(use => use.name), ['setTimeout']);
  assert.deepEqual(deniedUses("typeof setTimeout === 'function'; globalThis.setTimeout?.(f); const o = { setTimeout: 1 };", denied), []);
  assert.deepEqual(deniedUses('function setTimeout() {} setTimeout();', denied), []);
});

test("the runtime's own waits never use the page's timers", () => {
  const timers = new Set(['setTimeout', 'setInterval']);
  const found = files(SRC).flatMap(path => {
    const source = readFileSync(path, 'utf8').replace(/globalThis\.(setTimeout|setInterval)\b/g, '$1');
    return deniedUses(source, timers).map(use => `${relative(SRC, path)}:${use.line} ${use.name}`);
  });
  assert.deepEqual(found, []);
});
