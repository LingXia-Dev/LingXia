import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { logic, view } from '../../examples/lingxia-showcase/conformance/tests/scripts/public-surface.mjs';
import { owners } from './node-evidence.mjs';
import { buildMatrix, matrixMarkdown } from './showcase-matrix.mjs';
import { collect } from './showcase-results.mjs';

const receipt = { version: 1, sha: 'abc', complete: true, tests: owners.map(([file, name]) => ({ file, name, status: 'passed' })) };
const cell = (matrix, name = 'lx.storage.set') => matrix.rows.find(row => row.member === name).cells;

test('Node evidence requires the exact test and revision and never fills host cells', () => {
  const matrix = buildMatrix('abc', [], receipt);
  assert.deepEqual(matrix.rows.map(r => r.member).sort(), [...logic, ...view].sort());
  for (const col of ['unitMock', 'pageMock', 'mountedMock']) assert.equal(cell(matrix)[col][0].status, 'passed');
  assert.deepEqual(matrix.rows.filter(r => r.cells.wire.length).map(r => r.member).sort(), [...view].sort());
  for (const col of matrix.columns.slice(4)) assert.ok(matrix.rows.every(row => !row.cells[col].length));
  assert.match(matrixMarkdown(matrix), /lx.storage.set \| passed/);
  assert.throws(() => buildMatrix('stale', [], receipt));
  for (const [status, patch] of [['duplicate', { tests: receipt.tests.concat(receipt.tests) }],
    ['missing', { tests: [] }], ['incomplete', { complete: false }]]) {
    assert.equal(cell(buildMatrix('abc', [], { ...receipt, ...patch })).unitMock[0].status, status);
  }
});

const covers = ['lx.storage.set', 'lx.storage.get', 'lx.storage.delete'];
const sample = { id: 'LOGIC-003', status: 'passed', app_id: 'lingxia-showcase', covers, observed: covers,
  steps: [{ assertions: [{ passed: true }] }] };

function record(t, ...cases) {
  const dir = mkdtempSync(join(tmpdir(), 'matrix-'));
  t.after(() => rmSync(dir, { recursive: true }));
  mkdirSync(join(dir, 'macos'));
  writeFileSync(join(dir, 'macos/report.json'), JSON.stringify({
    schema_version: 1, partial: false, filtered: false, total: cases.length, cases,
    meta: { platform: 'macos', args: { showcaseSha: 'abc' }, run: { profile: 'isolated' } },
  }));
  return collect(dir, 'abc', 'macos');
}

test('require the entire behavior, correct app and assertions and preserve failures on retry', t => {
  for (const [status, patch] of [['passed', {}], ['no assertion', { steps: [] }], ['invalid', { app_id: 'other' }],
    ['unobserved', { observed: covers.slice(0, 1) }], ['retry', { flaky: true }], ['skipped', { status: 'skipped' }]]) {
    const item = cell(buildMatrix('abc', [record(t, { ...sample, ...patch })])).macos[0];
    assert.equal(item.status, status);
    assert.equal(item.kind, 'behavior');
  }
  const rec = record(t, { ...sample, status: 'failed' });
  rec.retry = record(t, sample).first;
  assert.deepEqual(cell(buildMatrix('abc', [rec])).macos.map(c => c.status), ['failed', 'retry']);
  assert.throws(() => buildMatrix('other', [rec]));
});

test('separate arguments, guest refusal and UI actions from functional passes', t => {
  const guest = ['lx.control.exit', 'lx.control.update.claim'];
  const args = { ...sample, id: 'ARGS-STORAGE-SET', covers: ['args:lx.storage.set'], observed: [] };
  const rec = record(t, args, { ...sample, id: 'LOGIC-GUEST-CONTROL', app_id: 'lingxia-conformance', covers: guest, observed: guest },
    { ...sample, id: 'VIEW-INPUT-001', covers: ['view:input'], observed: ['view:input'] });
  const matrix = buildMatrix('abc', [rec]);
  assert.equal(cell(matrix).macos[0].kind, 'arguments');
  assert.equal(cell(matrix).macos[0].status, 'passed');
  assert.equal(cell(matrix, guest[0]).macos[0].kind, 'denial');
  assert.equal(cell(matrix, 'view:input').macos[0].status, 'unobserved');
  assert.equal(cell(buildMatrix('abc', [record(t, { ...args, covers: [] })])).macos[0].status, 'unobserved');
});

test('summary gates the Node receipt even if the CI suite says success', async t => {
  const { spawnSync } = await import('node:child_process');
  const { head } = await import('./showcase-plan.mjs');
  const sha = head();
  const dir = mkdtempSync(join(tmpdir(), 'matrix-cli-'));
  t.after(() => rmSync(dir, { recursive: true }));
  const plan = join(dir, 'plan.json');
  writeFileSync(plan, JSON.stringify({ sha, targets: [], reasons: {}, ids: [], suites: ['pages'], local: [] }));
  for (const code of [1, 0]) {
    if (!code) writeFileSync(join(dir, 'node-evidence.json'), JSON.stringify({ ...receipt, sha }));
    const result = spawnSync(process.execPath, ['scripts/automation/showcase-quality.mjs', 'summary', '--plan', plan,
      '--gate', '--require-node', '--dir', dir, '--matrix', join(dir, 'matrix'), '--suite', 'pages=success'], { encoding: 'utf8' });
    assert.equal(result.status, code, result.stderr);
    assert.match(result.stdout, code ? /Node evidence missing/ : /wire — Logic 0, View 21/);
  }
});

test('distinguish startup refusal and idempotent writes from a real setting transition', t => {
  const member = 'lx.control.autostart.enable';
  const startup = record(t, { ...sample, id: 'HOSTAPP-AUTOSTART-001', covers: [member], observed: [member] });
  const matrix = buildMatrix('abc', [startup, { ...startup, platform: 'android' }]);
  assert.equal(cell(matrix, member).macos[0].kind, 'idempotent');
  assert.equal(cell(matrix, member).android[0].kind, 'denial');
  assert.match(matrix.rows.find(r => r.member === member).gap.reason, /disposable login item/);
});
