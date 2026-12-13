// The deny table: lib.webworker's globals a View isolate lacks, refused at build with a fix.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { build } from './support/build.mjs';
import { workerScope, deniedGlobal } from '../compiler/worker-scope.mjs';
import { webworkerGlobals } from '../scripts/webworker-globals.mjs';
import { DENIED_HINTS } from '../compiler/denied-hints.mjs';

test("the table's lib.webworker names are this TypeScript's (scripts/worker-scope.mjs regenerates them)", () => {
  assert.deepEqual(workerScope().webworker, webworkerGlobals());
});

test('every denied name is a lib.webworker global, and every hint names a denied global once', () => {
  const { webworker, denied } = workerScope();
  assert.deepEqual(denied.filter(name => !webworker.includes(name)), []);
  // What View pages do have stays allowed.
  for (const name of ['self', 'navigator', 'performance', 'fetch', 'requestAnimationFrame', 'OffscreenCanvas', 'console']) assert.ok(!denied.includes(name), name);
  const hinted = DENIED_HINTS.flatMap(([names]) => names);
  assert.deepEqual(hinted.filter(name => !denied.includes(name)), []);
  assert.equal(new Set(hinted).size, hinted.length);
  assert.equal(deniedGlobal('WebSocket'), 'VIEW_GLOBAL: View has no WebSocket; go through Logic with `lx.*` and reach it from the page with an action or `useChannel`; `fetch` reads files and granted URLs');
  assert.match(deniedGlobal('AudioDecoder'), /^VIEW_GLOBAL: View has no AudioDecoder; do it in Logic/);
  assert.equal(deniedGlobal('fetch'), undefined);
});

test('a page that uses a denied global fails the build with its fix; types, feature tests and locals do not', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-deny-'));
  try {
    await writeFile(join(root, 'page.tsx'), [
      "const socket = () => new WebSocket('wss://example.invalid');",
      'const later = () => structuredClone({});',
      'const db = () => indexedDB.open("x");',
      'importScripts("a.js");',
      "const hasSocket = typeof WebSocket !== 'undefined';",
      'let metrics: TextMetrics | undefined; let stream: ReadableStream<Uint8Array> | undefined;',
      'function own(name: string, close: () => void) { close(); return name; }',
      'export function render() { void socket; void later; void db; void metrics; void stream; return <view><text>{String(hasSocket) + own("a", () => {})}</text></view>; }',
    ].join('\n') + '\n');
    const failure = await build(root, ['page.tsx'], join(root, 'dist')).then(() => null, error => String(error.message));
    assert.ok(failure, 'the build fails');
    const found = failure.split('\n').filter(line => /VIEW_GLOBAL/.test(line)).map(line => line.match(/page\.tsx:(\d+):\d+: VIEW_GLOBAL: View has no (\w+)/)?.slice(1).join(' '));
    assert.deepEqual(found, ['1 WebSocket', '2 structuredClone', '3 indexedDB', '4 importScripts']);
    assert.match(failure, /View has no structuredClone; copy plain data with a spread or JSON/);
    assert.match(failure, /View has no importScripts; import the module; the build bundles it/);
  } finally { await rm(root, { recursive: true, force: true }); }
});
