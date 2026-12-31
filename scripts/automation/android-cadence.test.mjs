import assert from 'node:assert/strict';
import { test } from 'node:test';
import { cadence, surface } from './android-cadence.mjs';

const packageId = 'com.lingxia.example.lxapp.quality.dev';
const layer = 'SurfaceView[' + packageId + '/com.lingxia.lxapp.LxAppActivity](BLAST)#1';
const snapshot = (...frames) => ({ layer, raw: ['16666666', '0 0 0',
  ...frames.map(i => '1\t' + (9007199254740993n + BigInt(i) * 16666666n) + '\t2'),
  '0 9223372036854775807 0'].join('\r\n') });
const trace = { serial: 'phone', packageId, before: snapshot(1, 2),
  after: snapshot(1, 2, 10, 13, 14, 15, 16, 17, 18, 19, 20, 23) };

test('uses fresh actual presents, excluding the interval across the capture boundary', () => {
  const result = cadence(trace);
  assert.deepEqual(result.refreshes, [3, 1, 1, 1, 1, 1, 1, 1, 3]);
  assert.deepEqual(result.framesBetweenLongIntervals, [8]);
  assert.equal(result.intervals, 9);
  assert.equal(result.diagnosticOnly, true);
});

test('requires an explicit device and a unique matching app surface', () => {
  assert.equal(surface('SurfaceView[other/app](BLAST)#1\n' + layer, packageId), layer);
  const variant = layer.replace('](BLAST)', ']@1a2b3c(BLAST)');
  assert.equal(surface(variant, packageId), variant);
  assert.throws(() => surface(layer + '\n' + layer, packageId));
  assert.throws(() => cadence({ ...trace, serial: '' }));
  assert.throws(() => cadence({ ...trace, packageId: 'com.lingxia.example.lxapp.dev' }));
  assert.throws(() => cadence({ ...trace, after: { ...trace.after, layer: layer + '2' } }));
});

test('rejects stale, duplicate, disjoint and malformed samples', () => {
  for (const after of [trace.before, snapshot(2, 3, 3, 4), snapshot(2, 5, 4, 6), snapshot(3, 4, 5),
    { layer, raw: '16666666\nunknown' }, { layer, raw: trace.after.raw.replace('16666666', '8333333') }]) {
    assert.throws(() => cadence({ ...trace, after }));
  }
});
