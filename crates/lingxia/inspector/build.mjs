// Builds the standalone Runner Inspector GPU page into `src/inspector/page.js`.
// `--check` fails on drift instead of writing.
import { buildPages } from '../../../packages/lingxia-view/compiler/index.mjs';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('.', import.meta.url));
const pageFile = fileURLToPath(new URL('./pages/inspector/index.tsx', import.meta.url));
const target = fileURLToPath(new URL('../src/inspector/page.js', import.meta.url));

const actionNames = [
  'setTab',
  'setNetFilter',
  'setLogFilter',
  'selectRequest',
  'setDetailTab',
  'setPayloadMode',
  'setResponseMode',
  'setSplitRatio',
  'setPreserveLog',
  'toggleAutoScroll',
  'clearNetwork',
  'clearLogs',
  'clearActive',
  'copyText',
  'copyUrl',
  'copyCurl',
  'copyPayload',
  'copyResponse',
  'copyForAgent',
  'replayRequest',
  'selectMock',
  'useScenario',
  'reloadMockApp',
  'openScenarioEntry',
  'clearScenario',
  'resetMocks',
  'setMockRestart',
  'dismissMockError',
];

const mockFile = fileURLToPath(new URL('./pages/inspector/mock.tsx', import.meta.url));
const source = (await Promise.all([pageFile, mockFile].map((file) => readFile(file, 'utf8')))).join('\n');
const actionSet = new Set(actionNames);
for (const match of source.matchAll(/\bactions\.([A-Za-z0-9_]+)\s*\(/g)) {
  const used = match[1];
  if (!actionSet.has(used)) {
    throw new Error(`Inspector page uses unregistered action "${used}"; add it to build.mjs actionNames`);
  }
}

const catalog = {
  __names: actionNames,
  __modes: Object.fromEntries(actionNames.map((name) => [name, 'call'])),
};

const out = await mkdtemp(join(tmpdir(), 'lx-inspector-'));
try {
  await buildPages(
    root,
    ['pages/inspector/index.tsx'],
    out,
    { 'pages/inspector/index.tsx': catalog },
    {
      chunks: false,
      minify: true,
      messages: null,
      inputsRecord: join(out, 'gpu-inputs.json'),
    },
  );
  const built = await readFile(join(out, 'pages/inspector/index.js'), 'utf8');
  const current = await readFile(target, 'utf8').catch(() => null);
  if (process.argv.includes('--check')) {
    if (current?.replace(/\r\n/g, '\n') !== built) {
      console.error(
        'crates/lingxia/src/inspector/page.js is stale; run node crates/lingxia/inspector/build.mjs',
      );
      process.exitCode = 1;
    }
  } else if (current !== built) {
    await writeFile(target, built);
    console.log('wrote crates/lingxia/src/inspector/page.js');
  }
} finally {
  await rm(out, { recursive: true, force: true });
}
