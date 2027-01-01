#!/usr/bin/env node
// Regenerates every committed artifact CI checks for drift; `--check` only reports what is stale.
// `--all` adds the generators that need cargo and the `lingxia` CLI (lxapp.json schema, i18n).
import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const check = process.argv.includes('--check');
const all = process.argv.includes('--all');
const flag = check ? ['--check'] : [];

const node = script => [process.execPath, [script, ...flag]];
const generators = [
  ['View contract', node('contracts/view/generate.mjs')],
  ['SDK View runtime', node('packages/lingxia-view/scripts/sdk-runtime.mjs')],
  ['window feedback page', node('crates/lingxia/feedback/build.mjs')],
  ['desktop media preview page', node('crates/lingxia/preview/build.mjs')],
  ['theme preview sample', node('tools/lingxia-cli/theme-preview/build.mjs')],
  ['Runner Inspector page', node('crates/lingxia/inspector/build.mjs')],
];
if (all) {
  const built = join(root, 'target', 'debug', process.platform === 'win32' ? 'lingxia.exe' : 'lingxia');
  generators.push(
    ['lxapp.json schema', ['bash', ['scripts/schemas.sh', ...flag]]],
    ['i18n outputs', [existsSync(built) ? built : 'lingxia', ['gen', 'i18n', ...flag]]],
  );
}

const failed = [];
for (const [name, [command, args]] of generators) {
  console.log(`${check ? 'checking' : 'generating'} ${name}`);
  const { status, error } = spawnSync(command, args, { cwd: root, stdio: 'inherit' });
  if (error || status !== 0) failed.push(name);
}
if (failed.length) {
  console.error(`${check ? 'stale' : 'failed'}: ${failed.join(', ')}${check ? ' — run node scripts/regen.mjs' + (all ? ' --all' : '') : ''}`);
  process.exit(1);
}
