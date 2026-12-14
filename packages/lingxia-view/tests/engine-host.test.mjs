import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import test from 'node:test';
import * as node from '../compiler/host.mjs';

const compiler = new URL('../compiler/', import.meta.url);
const read = file => readFileSync(new URL(file, compiler), 'utf8');

test('the engine host exports every name the Node host does', () => {
  const engine = new Set([...read('host-engine.mjs').matchAll(/^export (?:async )?(?:function|const|class) (\w+)/gm)].map(m => m[1]));
  const missing = Object.keys(node).filter(name => !engine.has(name));
  assert.deepEqual(missing, []);
  assert.ok(engine.has('ENGINE_ABI'));
});

test('compiler modules reach Node, esbuild and rolldown only through host.mjs', () => {
  const own = new Set(['host.mjs', 'host-engine.mjs', 'dependencies.mjs']);
  const offenders = readdirSync(compiler)
    .filter(file => file.endsWith('.mjs') && !own.has(file))
    .flatMap(file => [...read(file).matchAll(/from '((?:node:|esbuild|rolldown)[^']*)'|import\.meta/g)].map(m => `${file}: ${m[1] ?? 'import.meta'}`));
  assert.deepEqual(offenders, []);
});
