// D10: a library that takes its DOM path in a View page fails with the engine's ReferenceError,
// unchanged; a dev build adds a VIEW_DOM warning that names the package and its frames.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, writeFile, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import vm from 'node:vm';
import { build } from './support/build.mjs';
import { viewAbi, viewContract } from '../src/generated/wire.js';
import { loadScripts } from './support/script.mjs';
import { configureSourceMap, explainDom } from '../src/runtime/errors.js';

// A main-thread library: its canvas comes from the DOM, unguarded.
const engine = [
  'export function surface() {',
  "  const canvas = document.createElement('canvas');",
  '  return canvas;',
  '}',
  "export function guarded() { return typeof window !== 'undefined' ? window.innerWidth : 0; }",
].join('\n') + '\n';

const files = {
  'node_modules/dom-engine/package.json': JSON.stringify({ name: 'dom-engine', type: 'module', exports: { '.': './engine.js' } }),
  'node_modules/dom-engine/engine.js': engine,
  'page.tsx': "import { surface, guarded } from 'dom-engine';\nexport function render() {\n  return <view><text>{String(guarded())}</text><text>{String(surface())}</text></view>;\n}\n",
  'other.tsx': "import { surface } from 'dom-engine';\nexport function render() { return <view><text>{String(surface())}</text></view>; }\n",
};

async function app(run) {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-dom-'));
  try {
    for (const [name, contents] of Object.entries(files)) {
      await mkdir(dirname(join(root, name)), { recursive: true });
      await writeFile(join(root, name), contents);
    }
    await run(root);
  } finally { await rm(root, { recursive: true, force: true }); }
}

// Renders `page` once in a fresh context; answers the render's error and the warnings.
async function render(dist, page) {
  const warnings = [];
  const context = vm.createContext({ __lingxiaViewHost: { viewAbi, contract: viewContract }, __lingxiaWarn: message => warnings.push(message), console });
  loadScripts(dist, context).run(await readFile(join(dist, page), 'utf8'));
  let error;
  try { context.__lingxiaDescribe(context.__lingxiaRender, { data: {}, env: {} }); } catch (thrown) { error = thrown; }
  return { error, warnings };
}

for (const chunks of [false, true]) {
  test(`a dev build names the package whose DOM read threw${chunks ? ', from the shared chunk' : ''}`, async () => {
    await app(async root => {
      const dist = join(root, 'dist');
      await build(root, ['page.tsx', 'other.tsx'], dist, {}, { dev: true, chunks });
      const shared = await readFile(join(dist, '_view/dev.js'), 'utf8').catch(() => '');
      assert.equal(shared.includes("createElement(\"canvas\")"), chunks, 'the library sits in the chunk when two pages share it');
      const { error, warnings } = await render(dist, 'page.js');
      assert.equal(error?.name, 'ReferenceError', 'the engine\'s error, unchanged');
      assert.match(error.message, /^document is not defined/);
      const dom = warnings.filter(message => message.startsWith('VIEW_DOM'));
      assert.equal(dom.length, 1, warnings.join('\n'));
      assert.match(dom[0], /^VIEW_DOM: document is not defined in package dom-engine: View pages are a worker scope; use the library's worker build\/adapter\n  at dom-engine\/engine\.js:2:\d+\n  at page\.tsx:3:\d+/);
    });
  });
}

test('a release build keeps the error and adds no warning', async () => {
  await app(async root => {
    const dist = join(root, 'dist');
    await build(root, ['page.tsx', 'other.tsx'], dist, {}, { chunks: true });
    const { error, warnings } = await render(dist, 'page.js');
    assert.equal(error?.name, 'ReferenceError');
    assert.deepEqual(warnings.filter(message => message.startsWith('VIEW_DOM')), []);
  });
});

test("each engine's wording of the error is explained once; other errors are not", t => {
  const warnings = [];
  globalThis.__lingxiaWarn = message => warnings.push(message);
  configureSourceMap({ sources: [], packages: [], mappings: '' });
  t.after(() => { delete globalThis.__lingxiaWarn; configureSourceMap(null); });
  const quickjs = new ReferenceError("'document' is not defined");
  for (const error of [quickjs, quickjs, new ReferenceError("Can't find variable: window"), new ReferenceError('window is not defined'),
    new ReferenceError('documents is not defined'), new TypeError('document is not defined'), 'document is not defined']) explainDom(error);
  assert.deepEqual(warnings.map(message => message.split(':', 2).join(':')), ['VIEW_DOM: document is not defined', 'VIEW_DOM: window is not defined', 'VIEW_DOM: window is not defined']);
});
