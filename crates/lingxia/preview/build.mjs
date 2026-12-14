// Builds the desktop media preview page into `src/preview/page.js`. `--check` fails on drift instead of writing.
import { buildPages } from '../../../packages/lingxia-view/compiler/index.mjs';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('.', import.meta.url));
const target = fileURLToPath(new URL('../src/preview/page.js', import.meta.url));
const names = ['go', 'loaded', 'ended', 'failed', 'close'];
const catalog = { __names: names, __modes: Object.fromEntries(names.map(name => [name, 'call'])) };

const out = await mkdtemp(join(tmpdir(), 'lx-preview-'));
try {
  await buildPages(root, ['pages/preview/index.tsx'], out, { 'pages/preview/index.tsx': catalog },
    { chunks: false, minify: true, messages: null, inputsRecord: join(out, 'gpu-inputs.json') });
  const built = await readFile(join(out, 'pages/preview/index.js'), 'utf8');
  const current = await readFile(target, 'utf8').catch(() => null);
  if (process.argv.includes('--check')) {
    if (current?.replace(/\r\n/g, '\n') !== built) {
      console.error('crates/lingxia/src/preview/page.js is stale; run node crates/lingxia/preview/build.mjs');
      process.exitCode = 1;
    }
  } else if (current !== built) {
    await writeFile(target, built);
    console.log('wrote crates/lingxia/src/preview/page.js');
  }
} finally {
  await rm(out, { recursive: true, force: true });
}
