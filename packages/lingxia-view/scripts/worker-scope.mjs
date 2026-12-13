// Regenerates compiler/worker-scope.json: `webworker` from TypeScript's lib, then `denied` from a
// View isolate through lingxia-view's `worker_scope` test. `--check` fails when `webworker` is
// stale (the Rust test itself fails when `denied` is).
import { readFileSync, writeFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { WORKER_SCOPE } from '../compiler/worker-scope.mjs';
import { webworkerGlobals } from './webworker-globals.mjs';

const current = JSON.parse(readFileSync(WORKER_SCOPE, 'utf8'));
const webworker = webworkerGlobals();
if (process.argv.includes('--check')) {
  if (JSON.stringify(current.webworker) !== JSON.stringify(webworker)) {
    console.error('compiler/worker-scope.json: lib.webworker changed; run node packages/lingxia-view/scripts/worker-scope.mjs');
    process.exit(1);
  }
  process.exit(0);
}
// Keys in serde_json's order, so the Rust test rewrites the file byte for byte.
writeFileSync(WORKER_SCOPE, JSON.stringify({ denied: current.denied, webworker }, null, 2) + '\n');
const root = fileURLToPath(new URL('../../..', import.meta.url));
const run = spawnSync('cargo', ['test', '-p', 'lingxia-view', '--lib', 'worker_scope'], {
  cwd: root, stdio: 'inherit', env: { ...process.env, LINGXIA_WRITE_WORKER_SCOPE: '1' },
});
process.exit(run.status ?? 1);
