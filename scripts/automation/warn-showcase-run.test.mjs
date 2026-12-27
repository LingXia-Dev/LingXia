import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('./warn-showcase-run.mjs', import.meta.url));
const dir = mkdtempSync(join(tmpdir(), 'warn-showcase-'));
after(() => rmSync(dir, { recursive: true, force: true }));

function warnings(report, ...flags) {
  const path = join(dir, 'report.json');
  writeFileSync(path, typeof report === 'string' ? report : JSON.stringify(report));
  return execFileSync(process.execPath, [script, 'Showcase', path, ...flags], { encoding: 'utf8' }).split('\n').filter(Boolean);
}
const red = (name) => ({ full_name: name, status: 'failed', error: { message: 'broke' } });

test('a red try names its cases, the cut and how many it leaves out', () => {
  const cases = Array.from({ length: 12 }, (_, n) => red(`case ${n}`));
  const [line, ...rest] = warnings({ partial: true, cases }, '--retry');
  assert.deepEqual(rest, []);
  assert.match(line, /^::warning title=Showcase%3A red at first%2C retrying::the run was cut off%0Acase 0: broke%0A/);
  assert.match(line, /%0Aand 3 more$/);
});

test('a red between two tests has its reason', () => {
  const [line] = warnings({ cases: [], page_health: { outside: [{ after: 'first', event: { message: 'no frame' } }] } }, '--retry');
  assert.match(line, /::between tests, after "first": no frame$/);
});

test('a broken report is said, and stays one line', () => {
  assert.match(warnings('{', '--retry')[0], /without a readable report$/);
  assert.deepEqual(warnings({ cases: [red('a%\n::error::b')] }, '--retry').length, 1);
});

test('a green run warns of late gaps only', () => {
  assert.deepEqual(warnings({ cases: [] }), []);
  const [line] = warnings({ cases: [], page_health: { outside: [], late: [{ test: 'asks', event: { page: 'pages/home', message: 'no frame' } }] } });
  assert.match(line, /had ended::asks: pages\/home: no frame$/);
});
