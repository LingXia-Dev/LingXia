import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';

const compiler = new URL('../compiler/index.mjs', import.meta.url).href;

// Each compiler process draws its own bounded directive; the chunk's id must not carry it, or a
// release build names its chunk anew each run and a dev swap from another process is refused.
test('two compiler processes give the shared chunk one id, in a build and in dev', () => {
  const root = mkdtempSync(join(tmpdir(), 'lx-chunk-id-'));
  try {
    mkdirSync(join(root, 'pages/home'), { recursive: true });
    writeFileSync(join(root, 'lxapp.json'), JSON.stringify({ appId: 'chunk', appName: 'Chunk', version: '1.0.0', minRuntime: '0.32.0', logic: false }));
    writeFileSync(join(root, 'pages/home/index.tsx'), 'export function render() { return <page><text>Hi</text></page>; }\n');
    const ids = dev => [1, 2].map(run => {
      const out = join(root, `out-${dev}-${run}`);
      const script = `const { buildPages } = await import(${JSON.stringify(compiler)});
        await buildPages(${JSON.stringify(root)}, ['pages/home/index.tsx'], ${JSON.stringify(out)}, {}, { dev: ${dev}, messages: null, inputsRecord: ${JSON.stringify(join(out, 'rec.json'))} });`;
      execFileSync(process.execPath, ['--input-type=module', '--eval', script], { stdio: 'pipe' });
      const chunk = readdirSync(join(out, '_view')).find(name => name.endsWith('.js'));
      return dev ? /"chunkBuildId":"(\w+)"/.exec(readFileSync(join(out, '_view', chunk), 'utf8'))[1] : chunk;
    });
    const [built, rebuilt] = ids(false);
    assert.equal(built, rebuilt);
    const [dev, redev] = ids(true);
    assert.equal(dev, redev);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
