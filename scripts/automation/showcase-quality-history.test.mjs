import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { owners } from './node-evidence.mjs';
import { reuseAttempts } from './showcase-quality-history.mjs';

const windows = 'automation-windows-showcase (2/3)';
const job = (name, run_attempt = 1, conclusion = 'success') => ({ name, run_id: 7, run_attempt, conclusion });
const target = { platform: 'windows', shard: '2/3' };
const plan = { sha: 'abc', targets: [target], ids: ['TODO-001'], suites: ['pages'], reasons: {} };
const source = n => join('7', 'showcase-quality-' + n, 'showcase-quality.json');
const old = { source: source(1), plan, suites: { pages: 'success' }, targets: [{ ...target, first: { cases: [] } }] };

test('reuse requires an unambiguous successful last job with the same run, plan, commit and shard', () => {
  const select = (jobs, history = [old], attempt = 3) =>
    reuseAttempts(plan, { records: [], suites: {}, files: new Map() }, history, jobs, '7', attempt);
  const first = job(windows);
  assert.deepEqual(select([first]), { 'windows-2.json': 1 });
  assert.deepEqual(select([job(windows, 2), first], [old, { ...old, source: source(2) }]), { 'windows-2.json': 2 });
  for (const jobs of [[], [job('automation-windows-showcase (1/3)')], [{ ...first, run_id: 8 }], [first, first],
    [first, job(windows, 3)], [first, job(windows, 3, 'failure')], [first, job(windows, 2, 'cancelled')],
    [first, job(windows, 2)]]) assert.deepEqual(select(jobs), {});
  for (const change of [{ source: join('8', 'showcase-quality-1', 'showcase-quality.json') },
    { plan: { ...plan, sha: 'other' } }, { plan: { ...plan, ids: ['TODO-002'] } }, { targets: [] }]) {
    assert.deepEqual(select([first], [{ ...old, ...change }]), {});
  }
  assert.deepEqual(select([first], [old], 1), {});
});

test('a rerun combines separate successful jobs and rechecks Node and Gallery receipts', t => {
  const dir = mkdtempSync(join(tmpdir(), 'quality-history-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const history = join(dir, 'history');
  const file = name => join(dir, name);
  const write = (name, value) => writeFileSync(file(name), JSON.stringify(value));
  const full = { ...plan, targets: [{ platform: 'macos', shard: '' }, { platform: 'windows', shard: '' }],
    suites: ['logic', 'pages', 'galleryHost'] };
  write('plan.json', full);
  const run = (attempt, ...suites) => {
    const output = join(history, source(attempt));
    mkdirSync(join(output, '..'), { recursive: true });
    execFileSync(process.execPath, ['scripts/automation/showcase-quality.mjs', 'summary', '--plan', file('plan.json'),
      '--history', history, '--dir', file(String(attempt)), '--json', output, '--require-node',
      ...suites.flatMap(pair => ['--suite', pair])],
    { env: { ...process.env, GITHUB_RUN_ID: '7', GITHUB_RUN_ATTEMPT: String(attempt) } });
    return JSON.parse(readFileSync(output, 'utf8'));
  };
  mkdirSync(file('history/8'), { recursive: true });
  writeFileSync(file('history/8/showcase-quality.json'), '{');
  mkdirSync(file('1'));
  mkdirSync(file('2'));
  const record = { sha: full.sha, shard: '', first: { cases: [{ id: 'TODO-001', app: 'lingxia-showcase', status: 'passed' }] } };
  write('1/windows-1.json', { ...record, platform: 'windows' });
  write('1/node-evidence.json', { version: 1, sha: full.sha, complete: true,
    tests: owners.map(([file, name]) => ({ file, name, status: 'passed' })) });
  write('1/gallery-evidence.json', { platform: 'runner', machine: 'macos', sha: full.sha, first: {
    cases: ['GALLERY-SEARCH-001', 'GALLERY-SLIDER-001'].map((id, i) => {
      const claims = [i ? 'view:slider' : 'view:input'];
      return { id, claims, reached: claims, app: 'liuli-gallery', status: 'passed', assertions: 1, renderers: ['gpu'] };
    }),
  } });
  assert.equal(run(1, 'pages=success', 'galleryHost=success', 'logic=failure').gate.passed, false);
  const jobs = [job('automation-windows-showcase'), job('Liuli'), job('automation-macos-showcase'), job('Packages (workspace build)', 2)];
  write('history/7/jobs.json', jobs);
  // The first Mac job cannot supply a missing desktop record even if its Gallery evidence passed.
  assert.ok(!run(2, 'logic=success').gate.passed);
  write('1/macos-1.json', { ...record, platform: 'macos' });
  run(1, 'pages=success', 'galleryHost=success', 'logic=failure');
  const ok = run(2, 'logic=success');
  assert.ok(ok.gate.passed, ok.gate.problems.join());
  assert.deepEqual(ok.reused, { 'windows-1.json': 1, 'macos-1.json': 1,
    pages: 1, 'node-evidence.json': 1, galleryHost: 1, 'gallery-evidence.json': 1 });
  assert.ok(!run(2, 'logic=success', 'pages=failure').gate.passed);
  write('2/windows-1.json', { ...record, platform: 'windows', first: { problem: 'no report' } });
  assert.ok(!run(2, 'logic=success').gate.passed);
  rmSync(file('2/windows-1.json'));
  write('2/node-evidence.json', { version: 1, sha: full.sha, complete: true, tests: [] });
  assert.ok(!run(2, 'logic=success').gate.passed);
  writeFileSync(file('2/node-evidence.json'), '{');
  assert.ok(!run(2, 'logic=success').gate.passed);
  rmSync(file('2/node-evidence.json'));
  write('2/macos-1.json', { ...record, platform: 'macos' });
  write('history/7/jobs.json', [...jobs, job('automation-macos-showcase', 2, 'failure')]);
  assert.ok(!run(2, 'logic=success', 'galleryHost=success').gate.passed);
});
