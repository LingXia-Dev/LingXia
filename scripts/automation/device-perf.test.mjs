import { timedCases } from './showcase-plan.mjs';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { devicePerf } from './device-perf.mjs';

function fixture(t, id = 'PERF-DATA-001') {
  const root = mkdtempSync(join(tmpdir(), 'device-perf-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const item = { id, app_id: 'lingxia-showcase', renderers: ['gpu'], attempt: 0, status: 'passed',
    assertions: [{ passed: true }], attachments: [] };
  const report = { cases: [item] };
  const dir = 'attachments/' + id + '/attempt-0/';
  mkdirSync(join(root, dir), { recursive: true });
  function put(name, data) {
    if (!item.attachments.some(a => a.name === name)) item.attachments.push({ name, path: dir + name });
    writeFileSync(join(root, dir, name), JSON.stringify(data));
  }
  return { item, report, put, row: () => devicePerf(report, root).find(row => row.id === id) };
}

const metrics = { profile: 'release', samples: 287, dropped: 16, refreshMs: 16.68, windowMs: 5069, frameTimeMs: { p95: 33.34 } };
const ticks = { scene: 'data', tick: 283, samples: 287, windowMs: 5069 };

test('Nova DATA rejects idle Logic and repeated frames even with a passing verdict and acceptable frame times', t => {
  const { put, row } = fixture(t);
  put('metrics', metrics);
  put('data-progress', { pass: true });
  put('ticks-and-frames', ticks);
  assert.deepEqual(row().problems, []);
  for (const tick of [260, 198]) {
    put('ticks-and-frames', { ...ticks, tick });
    assert.deepEqual(row().problems, ['DATA progress']);
  }
  for (const change of [{ scene: 'state' }, { windowMs: 5000 }, { samples: 286 }, { tick: '283' }]) {
    put('ticks-and-frames', { ...ticks, ...change });
    assert.ok(row().problems.includes('inconsistent Logic sample'));
  }
  put('ticks-and-frames', ticks);
  put('metrics', { ...metrics, stagesMs: { byRevision: { changed: { frames: 240 }, repeated: { frames: 46 } } } });
  assert.deepEqual(row().problems, ['DATA progress']);
});

test('replay retains failed Pixel measurements and rejects missing, skipped or mismatched evidence', t => {
  const { put, row, item, report } = fixture(t, 'PERF-ANIM-001');
  assert.equal(devicePerf({ cases: [] }, '.').filter(r => r.problems.length).length, timedCases.length);
  assert.ok(row().problems.length);
  put('metrics', metrics);
  assert.deepEqual(row().problems, []);
  for (const change of [{ status: 'skipped' }, { flaky: true }, { app_id: 'other' }, { act_dropped: 1 }, { renderers: [] }]) {
    report.cases[0] = { ...item, ...change };
    assert.ok(row().problems.length);
    report.cases[0] = item;
  }
  put('metrics', { ...metrics, samples: 140, dropped: 170, stagesMs: { gpuEncode: 34.063 } });
  item.status = 'failed';
  assert.equal(row().gpuEncode, 34.063);
  assert.ok(row().problems.includes('frame budget or invalid samples'));
  item.status = 'passed';
  put('metrics', { ...metrics, profile: 'debug' });
  assert.ok(row().problems.includes('expected release core'));
  item.attachments[0].path = item.attachments[0].path.replace('ANIM', 'DATA');
  assert.ok(row().problems.includes('missing or invalid measurements'));
});

test('a cached return may present immediately but requires actual reveal and push samples', t => {
  const { put, row } = fixture(t, 'PERF-NAV-001');
  put('pop-metrics', { profile: 'release', reveals: 8, revealMs: { p95: 0 } });
  put('push-first-present-ms', [128, 129, 68]);
  assert.deepEqual(row().problems, []);
  for (const pushes of [[], [128, 129], [128, 129, 251]]) {
    put('push-first-present-ms', pushes);
    assert.deepEqual(row().problems, ['reveal budget']);
  }
});

test('FILL rejects missing or flattened blur layers and a growing cache even at a passing FPS', t => {
  const { put, row } = fixture(t, 'PERF-FILL-001');
  const composite = { flattened: 0, backdropHits: 0, backdropMisses: 3, lookupUs: 50 };
  const backdropCache = { filtered: 792, cached: 6, cachedBytes: 291600 };
  const fill = { ...metrics, composite, backdropCache };
  put('metrics', fill);
  assert.deepEqual(row().problems, []);
  assert.equal(row().lookupUs, 50);
  for (const change of [{ flattened: 1 }, { backdropMisses: 2 }, { backdropHits: -1, backdropMisses: 4 }]) {
    put('metrics', { ...fill, composite: { ...composite, ...change } });
    assert.deepEqual(row().problems, ['FILL backdrop layers']);
  }
  for (const cache of [null, { filtered: 6, cached: 3 }, { ...backdropCache, cached: 0 },
    { ...backdropCache, cached: 307 }]) {
    put('metrics', { ...fill, backdropCache: cache });
    assert.deepEqual(row().problems, ['FILL backdrop history']);
  }
});
