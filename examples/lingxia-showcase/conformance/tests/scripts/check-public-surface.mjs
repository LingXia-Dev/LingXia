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

const claims = new Map();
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
      for (const tag of tags.elements) if (ts.isStringLiteral(tag)) {
        if (!claims.has(tag.text)) claims.set(tag.text, new Set());
        claims.get(tag.text).add(id.text);
      }
    }
  }
}
const missing = logic.filter(name => !claims.has(name));
console.log('Public lx members with a named assertion spec: ' + (logic.length - missing.length) + '/' + logic.length);
const gaps = JSON.parse(readFileSync(join(root, 'public-gaps.json')));
const platforms = ['android', 'ios', 'harmony', 'macos', 'windows'];
function fail(message) {
  console.error(message);
  process.exitCode = 1;
}
for (const api of missing) {
  if (!gaps[api]) fail('No assertion spec: ' + api);
}
for (const [api, gap] of Object.entries(gaps)) {
  if (!logic.includes(api) || !gap.reason?.trim() || !gap.pendingOn?.length
      || gap.pendingOn.some(platform => !platforms.includes(platform))) fail('Invalid gap: ' + api);
  if (gap.owner) {
    if (!claims.get(api)?.has(gap.owner) || !['denial', 'platform', 'booked'].includes(gap.coverage)) {
      fail('Missing partial coverage owner or kind: ' + api);
    }
  } else if (claims.has(api)) fail('Classify the new assertion or remove the resolved gap: ' + api);
}
console.log('Known gaps by member: ' + missing.length + ' without a named assertion, '
  + Object.values(gaps).filter(gap => gap.owner).length + ' partially covered');
