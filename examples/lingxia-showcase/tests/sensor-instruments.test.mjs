import assert from 'node:assert/strict';
import { test } from 'node:test';
import { downhill, drawCompass, LightTrail, relativeTilt } from '../lxapp/pages/device/instruments.ts';

const sample = (timeStamp, rollDeg = 0, pitchDeg = 0) => ({ timeStamp, tilt: { pitchDeg, rollDeg } });

test('a raised top edge and a lowered right edge lead down and right, inside the rim', () => {
  const zero = { pitchDeg: -20, rollDeg: 10 };
  assert.deepEqual(relativeTilt(zero, zero), { pitchDeg: 0, rollDeg: 0 });
  assert.deepEqual(downhill({ pitchDeg: 10, rollDeg: 0 }), { x: 0, y: 0.5 });
  assert.deepEqual(downhill({ pitchDeg: 0, rollDeg: -10 }), { x: -0.5, y: 0 });
  const { x, y } = downhill(relativeTilt({ pitchDeg: 40, rollDeg: 70 }, zero));
  assert.ok(x > 0 && y > 0);
  assert.ok(Math.abs(Math.hypot(x, y) - 1) < 1e-6);
});

test('an east heading puts east at the top, north at the left, and no needle labels without a sample', () => {
  const labels = new Map();
  const ctx = new Proxy({ fillText: (label, x, y) => labels.set(label, { x, y }) }, {
    get: (target, key) => target[key] ?? (() => {}),
  });
  const size = { width: 320, height: 288 };
  drawCompass(ctx, size, undefined);
  assert.equal(labels.size, 0);
  drawCompass(ctx, size, 90);
  assert.ok(labels.get('N').x < -90 && labels.get('E').y < -90);
  drawCompass(ctx, size, 359.9);
  assert.ok(labels.has('0°'));
});

test('trail ignores repeat frames and recenters after a gap and on request', () => {
  const trail = new LightTrail();
  trail.update(sample(0, 2));
  trail.update(sample(16, 3));
  trail.update(sample(16, 3));
  assert.equal(trail.points.length, 2);
  assert.ok(trail.points[1].x > 0);
  for (const next of [sample(900, 4, 1), sample(1800, 5, 1)]) {
    trail.update(next);
    assert.equal(trail.points.length, 1);
    assert.equal(trail.points[0].x, 0);
    trail.update({ ...next, timeStamp: next.timeStamp + 16 });
  }
  trail.update(null);
  assert.equal(trail.points.length, 0);
  for (let i = 0; i < 300; i++) trail.update(sample(i * 16));
  assert.ok(trail.points.length <= 120 && trail.points[0].time >= 299 * 16 - 1800);
});
