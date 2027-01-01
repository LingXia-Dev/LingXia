import { buildPages } from '../../../packages/lingxia-view/compiler/index.mjs';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('.', import.meta.url));
const target = new URL('../src/theme/sample.js', import.meta.url);
const entry = 'pages/home/index.tsx';
const out = await mkdtemp(join(tmpdir(), 'theme-preview-'));
try {
  await buildPages(root, [entry], out, { [entry]: { __names: [], __modes: {} } }, {
    chunks: false, minify: true, messages: null, inputsRecord: join(out, 'inputs.json'),
  });
  const built = await readFile(join(out, 'pages/home/index.js'), 'utf8');
  const current = await readFile(target, 'utf8').catch(() => null);
  if (current?.replace(/\r\n/g, '\n') !== built) {
    if (process.argv.includes('--check')) throw Error('Stale theme preview. Run node scripts/regen.mjs');
    await writeFile(target, built);
  }
} finally {
  await rm(out, { recursive: true, force: true });
}
