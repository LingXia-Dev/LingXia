import { test } from 'node:test';
import assert from 'node:assert/strict';
import { LASER_MS, shone, widthAt } from './laser.ts';

const beam = (x, time) => ({ at: [x, 0], time });
const placesOf = trails => trails.map(trail => trail.map(({ at: [x] }) => x));

test('a trail grows by the places the laser goes to, and each is gone a second after it was there', () => {
  let trails = shone([], beam(0, 0), 1, true);
  for (const time of [100, 200, 300]) trails = shone(trails, beam(time, time), 1);
  assert.deepEqual(placesOf(trails), [[0, 100, 200, 300]]);
  trails = shone(trails, beam(300.5, 400), 1);
  assert.deepEqual(placesOf(trails), [[0, 100, 200, 300]], 'a hand that trembles adds nothing');
  trails = shone(trails, beam(900, LASER_MS + 150), 1);
  assert.deepEqual(placesOf(trails), [[200, 300, 900]]);
});

test('a second stroke has a trail of its own while the first still fades', () => {
  let trails = shone(shone([], beam(0, 0), 1, true), beam(10, 50), 1);
  trails = shone(trails, beam(500, 600), 1, true);
  trails = shone(trails, beam(510, 650), 1);
  assert.deepEqual(placesOf(trails), [[0, 10], [500, 510]]);
  trails = shone(trails, beam(520, LASER_MS + 100), 1);
  assert.deepEqual(placesOf(trails), [[500, 510, 520]]);
});

test('a place closes with its age, down to nothing', () => {
  const widths = [0, 250, 500, 999, LASER_MS, 5 * LASER_MS].map(now => widthAt(beam(0, 0), now));
  for (let i = 1; i < 4; i++) assert.ok(widths[i] < widths[i - 1] && widths[i] > 0);
  assert.deepEqual(widths.slice(4), [0, 0]);
  assert.equal(widthAt(beam(0, 100), 60), widths[0], 'one from ahead of the clock is a new one');
});
