import assert from 'node:assert/strict';
import { existsSync, mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { buildPages } from '../compiler/index.mjs';

const png = (width, height) => {
  const bytes = Buffer.alloc(33);
  bytes.writeUInt32BE(0x89504e47, 0);
  bytes.writeUInt32BE(width, 16);
  bytes.writeUInt32BE(height, 20);
  return bytes;
};

test('compile-cache replays debug and release builds, rebuilds only edited pages and tracks image assets', async () => {
  const root = mkdtempSync(join(tmpdir(), 'lx-compile-cache-'));
  try {
    mkdirSync(join(root, 'pages/a'), { recursive: true });
    mkdirSync(join(root, 'pages/b'), { recursive: true });
    writeFileSync(join(root, 'lxapp.json'), JSON.stringify({
      appId: 'cache.app',
      appName: 'Cache',
      version: '1.0.0',
      minRuntime: '0.32.0',
      logic: false,
    }));
    writeFileSync(join(root, 'huge.png'), png(4000, 3000));
    writeFileSync(
      join(root, 'pages/a/index.tsx'),
      'export function render() { return <page><image src="huge.png" alt="" className="w-10 h-10" /><text className="p-4">Alpha</text></page>; }\n',
    );
    writeFileSync(
      join(root, 'pages/b/index.tsx'),
      'export function render() { return <page><text className="p-2">Beta</text></page>; }\n',
    );

    const out = join(root, 'dist');
    const inputsRecord = join(root, '.lingxia/view/build/gpu-inputs.json');
    const cacheFile = join(root, '.lingxia/view/build/compile-cache.json');
    const pages = ['pages/a/index.tsx', 'pages/b/index.tsx'];

    for (const dev of [false, true]) {
      const cold = await buildPages(root, pages, out, {}, { dev, messages: null, inputsRecord });
      assert.ok(existsSync(cacheFile));
      assert.equal(cold.warnings.length, 1);
      assert.match(cold.warnings[0], /VIEW_PERF: huge\.png is 4000×3000/);
      const firstA = readFileSync(join(out, 'pages/a/index.js'), 'utf8');
      const firstB = readFileSync(join(out, 'pages/b/index.js'), 'utf8');

      // Clean `dist/` (and corrupt `gpu-inputs.json` in dev): warm cache restores outputs, record and warnings.
      rmSync(out, { recursive: true, force: true });
      if (dev) writeFileSync(inputsRecord, '{"corrupt":\n');
      const warm = await buildPages(root, pages, out, {}, { dev, messages: null, inputsRecord });
      assert.equal(warm.analyzed, 0);
      assert.equal(warm.warm, true);
      assert.deepEqual(warm.warnings, cold.warnings);
      assert.equal(readFileSync(join(out, 'pages/a/index.js'), 'utf8'), firstA);
      assert.equal(readFileSync(join(out, 'pages/b/index.js'), 'utf8'), firstB);
      if (dev) {
        const rec = JSON.parse(readFileSync(inputsRecord, 'utf8'));
        assert.ok(Array.isArray(rec['pages/a/index.tsx']) && Array.isArray(rec['pages/b/index.tsx']));
      }
    }

    // Edit only `pages/b/index.tsx` in debug mode: `pages/a/index.tsx` stays cached and only 1 file is analyzed.
    const beforeA = readFileSync(join(out, 'pages/a/index.js'), 'utf8');
    const beforeB = readFileSync(join(out, 'pages/b/index.js'), 'utf8');
    writeFileSync(
      join(root, 'pages/b/index.tsx'),
      'export function render() { return <page><text className="p-4">Beta v2</text></page>; }\n',
    );
    const partial = await buildPages(root, pages, out, {}, { dev: true, messages: null, inputsRecord });
    assert.equal(partial.analyzed, 1);
    assert.equal(readFileSync(join(out, 'pages/a/index.js'), 'utf8'), beforeA);
    assert.notEqual(readFileSync(join(out, 'pages/b/index.js'), 'utf8'), beforeB);

    // Resize `huge.png` in place without editing TSX: `pages/a/index.tsx` invalidates and drops the VIEW_PERF warning.
    writeFileSync(join(root, 'huge.png'), png(512, 512));
    const resized = await buildPages(root, pages, out, {}, { dev: true, messages: null, inputsRecord });
    assert.deepEqual(resized.warnings, []);

    // If a cached output file under `.lingxia/view/build/outputs/` is deleted manually, the build self-heals.
    const cachedPageA = join(root, '.lingxia/view/build/outputs/dev/pages/a/index.js');
    rmSync(cachedPageA, { force: true });
    rmSync(out, { recursive: true, force: true });
    await buildPages(root, pages, out, {}, { dev: true, messages: null, inputsRecord });
    assert.ok(existsSync(join(out, 'pages/a/index.js')));
    assert.ok(existsSync(cachedPageA));

    // A cached output another build overwrote is not replayed for this page's sources.
    writeFileSync(cachedPageA, 'export const stale = true;\n');
    rmSync(out, { recursive: true, force: true });
    await buildPages(root, pages, out, {}, { dev: true, messages: null, inputsRecord });
    assert.doesNotMatch(readFileSync(join(out, 'pages/a/index.js'), 'utf8'), /stale/);

    // Remove `pages/b/index.tsx` and edit `pages/a/index.tsx`: stale deleted page entry AND cached JS file are pruned.
    rmSync(join(root, 'pages/b'), { recursive: true, force: true });
    writeFileSync(
      join(root, 'pages/a/index.tsx'),
      'export function render() { return <page><text className="p-4">Alpha only</text></page>; }\n',
    );
    await buildPages(root, ['pages/a/index.tsx'], out, {}, { dev: true, messages: null, inputsRecord });
    const saved = JSON.parse(readFileSync(cacheFile, 'utf8'));
    assert.deepEqual(Object.keys(saved.builds.dev.pages), ['pages/a/index.tsx']);
    assert.equal(saved.builds.dev.pages['pages/a/index.tsx'].code, undefined);
    assert.equal(saved.builds.dev.chunk.outputs, undefined);
    assert.equal(existsSync(join(root, '.lingxia/view/build/outputs/dev/pages/b/index.js')), false);

    // Non-`.lingxia` inputsRecord never writes `compile-cache.json`.
    const plainOut = join(root, 'plain-out');
    await buildPages(root, ['pages/a/index.tsx'], plainOut, {}, { messages: null, inputsRecord: join(plainOut, 'rec.json') });
    assert.equal(existsSync(join(plainOut, 'compile-cache.json')), false);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
