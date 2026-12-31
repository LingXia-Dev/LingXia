import assert from 'node:assert/strict';
import test from 'node:test';
import { harmonyPlan } from './harmony-local.mjs';
import { allocation, checkGrid, checkRun, growth, reportSince } from './harmony-soak.mjs';

test('only a fresh native allocation report counts as a trim', () => {
  const log = { kind: 'log', origin: 'native', timestamp_ms: 10,
    data: { target: 'lingxia_view', message: 'VIEW_GPU_MEMORY live=1048576 reserved=2097152' } };
  assert.deepEqual(allocation(log, 9), { at: 10, live: 1048576, reserved: 2097152 });
  assert.equal(allocation(log, 10), undefined);
  const next = { ...log, timestamp_ms: 11 };
  assert.deepEqual(reportSince([next, log], 10), allocation(next, 10));
  assert.throws(() => reportSince([log, next], 9));
  assert.throws(() => reportSince([next, next], 10));
  assert.equal(allocation({ ...log, origin: 'logic' }, 0), undefined);
  assert.equal(allocation({ ...log, timestamp_ms: '10' }, 0), undefined);
  assert.equal(allocation({ ...log, data: { ...log.data, target: 'other' } }, 0), undefined);
  for (const message of ['VIEW_GPU_MEMORY live=0 reserved=1', 'VIEW_GPU_MEMORY live=3 reserved=2',
    'VIEW_GPU_MEMORY live=1 reserved=10000000000000000']) {
    assert.throws(() => allocation({ ...log, data: { ...log.data, message } }, 0));
  }
});

test('each child must complete the ordered replay without skips, incidents, restarts or source drift', () => {
  const host = { pid: '42', model: 'phone', sessionCheckout: 'host' };
  const plan = { ...harmonyPlan('head', 'graphics'), host };
  const first = { partial: false, cases: plan.selected.map(id => ({ id, status: 'passed' })) };
  const summary = { sha: 'head', platform: 'harmony', readiness: false, profile: 'graphics', first,
    total: plan.selected.length, skipped: 0, problems: [], incidents: [], hostKiB: { after: { pss: 42 } } };
  const run = (changes, overrides) => checkRun({ ...plan, ...overrides }, { ...summary, ...changes },
    host, 'head', 'graphics');
  run();
  for (const changes of [{ skipped: 1 }, { total: 0 }, { incidents: ['device lost'] }, { problems: ['invalid'] },
    { sha: 'other' }, { profile: 'resume' }, { hostKiB: null }, { first: { ...first, partial: true } },
    { first: { ...first, cases: first.cases.toReversed() } },
    { first: { ...first, cases: first.cases.map(c => ({ ...c, status: 'xfail' })) } }]) {
    assert.throws(() => run(changes));
  }
  assert.throws(() => run({}, { host: { ...host, pid: '43' } }));
  assert.throws(() => run({}, { selected: plan.selected.slice(1) }));
});

test('compare like post-pressure measurements in their original units, excluding driver reserve', () => {
  const sample = (n, reserve) => ({ gpu: { live: n * 1024 * 1024, reserved: reserve * 1024 * 1024 },
    hostKiB: { gl: n * 1024, native: n * 1024, pss: n * 1024 } });
  const series = n => [sample(1, 100), sample(5, 200), sample(n, 300)];
  assert.deepEqual(growth(series(9)), []);
  assert.deepEqual(growth(series(10)), ['retained growth in live']);
  assert.deepEqual(growth([sample(1, 100), sample(12, 120), sample(11, 120)]), ['retained growth in live']);
  assert.deepEqual(growth(series(66)), ['live', 'gl', 'native', 'pss'].map(key => 'retained growth in ' + key));
  assert.deepEqual(growth([sample(1, 100), sample(99, 120), sample(1, 200)]), []);
  assert.throws(() => growth(series(3).slice(1)));
  assert.throws(() => growth([...series(3).slice(1), {}]));
});

test('Canvas pressure needs all 14 real grid taps in order with a clean host', () => {
  const id = 'CANVAS-MORE-002';
  const report = { schema_version: 1, partial: false, total: 14,
    meta: { args: { showcaseSha: 'head' }, run: { platform: 'harmony', profile: 'isolated',
      id, repeatEach: '14', retries: '0' } },
    cases: Array.from({ length: 14 }, (_, i) => ({ id, repeat: i + 1, attempt: 0, app_id: 'lingxia-showcase',
      status: 'passed', renderers: ['gpu'], assertions: [{ passed: true }],
      steps: [{ name: 'page.click', status: 'passed', detail: '[data-testid="lab-calls-check"]' }] })) };
  checkGrid(report, 'head');
  assert.throws(() => checkGrid(report, 'other'));
  for (const patch of [{ status: 'skipped' }, { repeat: 1 }, { attempt: 1 }, { flaky: true },
    { renderers: ['webview'] }, { steps: [] }, { page_health: { events: [{ kind: 'frame_gap' }] } }]) {
    const bad = structuredClone(report);
    Object.assign(bad.cases[4], patch);
    assert.throws(() => checkGrid(bad, 'head'));
  }
  const sample = heapAlloc => ({ gpu: { live: 42 }, hostKiB: { gl: 7, native: 7, pss: 28, heapAlloc } });
  assert.deepEqual(growth([sample(10), sample(20), sample(70_000)], 'canvas'), ['retained growth in heapAlloc']);
  assert.throws(() => growth([sample(10), sample(), sample(10)], 'canvas'));
});
