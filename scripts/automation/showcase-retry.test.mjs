import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('./showcase-retry.mjs', import.meta.url));
const failed = { partial: false, total: 1, cases: [{ id: 'TODO-001', status: 'timeout' }] };

function fixture(t) {
  const dir = mkdtempSync(join(tmpdir(), 'showcase retry '));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const out = join(dir, 'windows');
  const first = out + '-attempt-1';
  const run = action => execFileSync(process.execPath, [script, action, out], { encoding: 'utf8' }).trim();
  return { dir, out, first, run };
}

test('both desktop wrappers can rerun failed cases with their first evidence intact', t => {
  const { dir, out, first, run } = fixture(t);
  run('prepare');
  mkdirSync(out);
  writeFileSync(join(out, 'frame.png'), 'first');
  writeFileSync(join(out, 'report.json'), JSON.stringify(failed));
  assert.equal(run('archive'), join(first, 'report.json'));
  mkdirSync(out);
  writeFileSync(join(out, 'frame.png'), 'second');
  assert.equal(readFileSync(join(first, 'frame.png'), 'utf8'), 'first');
  run('prepare');
  const [previous] = readdirSync(dir);
  assert.match(previous, /^windows-previous-/);
  assert.equal(readFileSync(join(dir, previous, 'final/frame.png'), 'utf8'), 'second');
  assert.equal(readFileSync(join(dir, previous, 'attempt-1/frame.png'), 'utf8'), 'first');
});

test('interrupted or run-level failures keep the journal and rerun the original selection', t => {
  for (const report of ['{', { ...failed, partial: true }, { ...failed, total: 2 },
    { ...failed, run_errors: [{ message: 'teardown' }] }, { ...failed, cases: [{ status: 'passed' }] }]) {
    const { out, first, run } = fixture(t);
    mkdirSync(out);
    writeFileSync(join(out, 'report.json'), typeof report === 'string' ? report : JSON.stringify(report));
    writeFileSync(join(out, 'events.jsonl'), 'start');
    assert.equal(run('archive'), '');
    assert.equal(readFileSync(join(first, 'events.jsonl'), 'utf8'), 'start');
    assert.equal(existsSync(out), false);
  }
  const { first, run } = fixture(t);
  assert.equal(run('archive'), '');
  assert.ok(existsSync(first));
});
