import assert from 'node:assert/strict';
import { test } from 'node:test';
import { advance, snap, startRun, stops } from '../../components/coaster/photos.ts';

test('the shutter takes one shot per stop and counts missed stops', () => {
  const start = startRun();
  assert.equal(snap(start), start);
  const { centre, radius } = stops[0];
  const early = snap(advance(start, centre - radius));
  assert.deepEqual(early.marks, [1]);
  assert.equal(advance(early, centre), early);
  assert.deepEqual(snap(early).marks, [1]);
  const perfect = snap(advance(start, centre + radius / 4));
  assert.deepEqual(perfect.marks, [2]);
  const end = advance(perfect, 1150);
  assert.deepEqual(end.marks, [2, 0, 0, 0, 0, 0]);
  assert.equal(snap(end), end);
  assert.deepEqual(startRun().marks, []);
});

test('each gold window lasts at least seven HUD ticks on the actual ride', async () => {
  const base = '../../components/coaster/';
  const { buildTrack } = await import(base + 'track/curve.js');
  const { createRide } = await import(base + 'ride/physics.js');
  const ride = createRide(buildTrack());
  ride.holdAtTop(2);
  let run = startRun();
  const ticks = stops.map(() => 0);
  for (let i = 0; i < 500 && run.index < stops.length; i++) {
    ride.update(0.05);
    ride.update(0.05);
    run = advance(run, ride.state.s);
    if (Math.abs(run.offset) <= 0.25) ticks[run.index]++;
  }
  assert.equal(run.index, stops.length);
  assert.ok(ticks.every(n => n >= 7), JSON.stringify(ticks));
});
