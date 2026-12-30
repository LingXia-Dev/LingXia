import { readFileSync, readdirSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import ts from 'typescript';
import { behavioral, logic } from './public-surface.mjs';

const root = resolve(import.meta.dirname, '..');
const shared = JSON.parse(readFileSync(join(root, 'shared-specs.json')));
const source = resolve(root, shared.source);
function hasCheck(node) {
  if (ts.isThrowStatement(node)) {
    for (let parent = node.parent; parent; parent = parent.parent) {
      if (ts.isFunctionLike(parent)) return parent.parent?.expression?.getText() === 'test';
    }
  }
  if (ts.isCallExpression(node) && /^expect(?:\.|$)/.test(node.expression.getText())) return true;
  return ts.forEachChild(node, hasCheck);
}

const claims = new Set();
for (const dir of [root, join(source, 'pages')]) {
  for (const name of readdirSync(dir, { recursive: true })) {
    const file = join(dir, name);
    if (!name.endsWith('.test.ts') || name.split(/[\\/]/).includes('fixtures')
        || relative(source, file).replaceAll('\\', '/') in shared.skip) continue;
    const ast = ts.createSourceFile(file, readFileSync(file, 'utf8'), ts.ScriptTarget.Latest, true);
    for (const stmt of ast.statements) {
      if (!ts.isExpressionStatement(stmt) || !ts.isCallExpression(stmt.expression)) continue;
      const call = stmt.expression;
      const [, options, body] = call.arguments;
      if (call.expression.getText() !== 'test' || !options || !ts.isObjectLiteralExpression(options)
          || !body || !hasCheck(body)) continue;
      const prop = key => options.properties.find(p => p.name?.getText() === key)?.initializer;
      const id = prop('id');
      const tags = prop('covers');
      if (!id || !ts.isStringLiteral(id) || !behavioral(id.text)
          || prop('skip')?.kind === ts.SyntaxKind.TrueKeyword || (prop('skip') && ts.isStringLiteral(prop('skip')))
          || !tags || !ts.isArrayLiteralExpression(tags)) continue;
      for (const tag of tags.elements) if (ts.isStringLiteral(tag)) claims.add(tag.text);
    }
  }
}
const missing = logic.filter(name => !claims.has(name));
console.log('Public lx members with a named assertion spec: ' + (logic.length - missing.length) + '/' + logic.length);
const gaps = JSON.parse(readFileSync(join(root, 'public-gaps.json')));
for (const api of missing) {
  if (!gaps[api]?.trim()) { console.error('No assertion spec: ' + api); process.exitCode = 1; }
}
for (const api of Object.keys(gaps)) {
  if (!missing.includes(api)) { console.error('Remove obsolete gap: ' + api); process.exitCode = 1; }
}
