import { test } from 'node:test';
import assert from 'node:assert/strict';
import { boxAround, distance, middleOf, rotated } from '../geometry/box.ts';
import { meantBy } from './recognize.ts';

function generator(seed) {
  return () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 2 ** 32;
  };
}

const turn = 2 * Math.PI;
const mix = (a, b, t) => a.map((x, i) => x + (b[i] - x) * t);
const samples = (n, at) => Array.from({ length: n }, (_, i) => at(i / n));
const ring = (n, angle = 0) => samples(n, t => [Math.cos(angle + t * turn), Math.sin(angle + t * turn)]);

function rounded(vertices, share) {
  const n = vertices.length;
  return vertices.flatMap((v, i) => {
    const a = mix(v, vertices[(i + n - 1) % n], share);
    const b = mix(v, vertices[(i + 1) % n], share);
    return [...samples(8, t => mix(mix(a, v, t), mix(v, b, t), t)), b];
  });
}

function fit(path, { x, y, width, height }) {
  const bounds = boxAround(path);
  return path.map(([u, v]) => [
    x + width * (u - bounds.x) / (bounds.width || 1),
    y + height * (v - bounds.y) / (bounds.height || 1),
  ]);
}

function draw(random, path, size, loop = false) {
  const run = random() < 0.5 && loop ? [...path].reverse() : path;
  const points = loop ? [...run, run[0]] : run;
  const lengths = [0];
  for (let i = 1; i < points.length; i++) lengths.push(lengths.at(-1) + distance(points[i - 1], points[i]));
  const length = lengths.at(-1);
  const start = loop ? random() * length : 0;
  const end = start + length + (loop ? (random() - 0.5) * size / 3 : 0);
  function at(s) {
    const d = loop ? s % length : s;
    const i = lengths.findIndex((l, j) => j > 0 && l >= d);
    return mix(points[i - 1], points[i], (d - lengths[i - 1]) / (lengths[i] - lengths[i - 1] || 1));
  }
  const wobble = (p, amount) => p.map(x => x + size * amount * (2 * random() - 1));
  const ink = [wobble(at(start), 0.025)];
  const phase = random() * turn;
  for (let s = start; s < end;) {
    ink.push(wobble(at(s), 0.015));
    const speed = 1 + 0.8 * Math.sin(phase + 9 * s / size);
    s += size * speed * (0.002 + random() * 0.021);
  }
  const last = wobble(at(end), 0.015);
  return [...ink, last, ...samples(48, () => wobble(last, 0.002))];
}

function nearBox(got, want, tolerance) {
  return ['x', 'y', 'width', 'height'].every(key => Math.abs(got[key] - want[key]) <= tolerance);
}

function variant(random, kind, i) {
  const size = i % 8 === 0 ? 24 : i % 8 === 1 ? 1500 : 24 * 62.5 ** random();
  const small = size / (i % 7 === 0 ? 6 : 6 ** random());
  const [width, height] = random() < 0.5 ? [size, small] : [small, size];
  const box = { x: 417, y: -93, width, height };
  const center = middleOf(box);
  const tolerance = size * 0.05;
  if (kind === 'line' || kind === 'arrow') {
    const bend = kind === 'arrow' && i % 2 !== 0;
    const angle = random() * turn;
    const spanSize = Math.max(size, 24 / Math.max(Math.abs(Math.sin(angle)), Math.abs(Math.cos(angle))));
    const place = ([x, y]) => rotated([x * spanSize + 417, y * spanSize - 93], [417, -93], angle);
    const shaft = (bend ? [[0, 0.55], [0.32, 0], [1, 0]] : [[0, 0], [1, 0]]).map(place);
    const depth = 0.12 + random() * 0.17;
    const span = depth * (0.45 + random() * 0.5) * (random() < 0.5 ? 1 : -1);
    const path = [...shaft];
    if (kind === 'arrow') {
      path.push(place([1 - depth, span]));
      if (i % 4 < 2) path.push(shaft.at(-1));
      path.push(place([1 - depth, -span]));
    }
    const result = meantBy(draw(random, path, size));
    if (result?.kind !== kind) return result?.kind ?? 'ink';
    if (result.points.length !== shaft.length) return 'bend';
    if (!nearBox(boxAround(result.points), boxAround(shaft), tolerance)) return 'box';
    return result.points.every((p, j) => distance(p, shaft[j]) <= tolerance) ? 'ok' : 'shaft';
  }

  const polygon = typeof kind === 'number';
  const angle = (kind === 'rectangle' || kind === 'ellipse') ? (random() - 0.5) * 1.2 : 0;
  const vertices = polygon ? ring(kind, random() * turn) : kind === 'rectangle' ? ring(4, Math.PI / 4) : ring(kind === 'diamond' ? 4 : 256);
  const corners = fit(vertices, box);
  const path = (kind === 'ellipse' ? corners : rounded(corners, (polygon ? 0.04 : 0.12) * random())).map(p => rotated(p, center, angle));
  const result = meantBy(draw(random, path, size, true));
  if (!result) return 'ink';
  if (polygon) {
    if (result.kind !== 'polygon') return result.kind;
    if (result.points.length !== kind + 1) return result.points.length - 1;
    assert.deepEqual(result.points[0], result.points.at(-1));
    return nearBox(boxAround(result.points), box, tolerance) ? 'ok' : 'box';
  }
  if (result.kind !== kind) return result.kind;
  const side = (width + height) / 2;
  const want = kind !== 'diamond' && small >= size * 0.88
    ? { x: center[0] - side / 2, y: center[1] - side / 2, width: side, height: side } : box;
  if (!nearBox(result.box, want, tolerance)) return 'box';
  if (result.box.width !== result.box.height && Math.abs(result.angle - (Math.abs(angle) <= turn / 45 ? 0 : angle)) > 0.1) return 'angle';
  return 'ok';
}

for (const [index, kind] of ['rectangle', 'diamond', 'ellipse', 'line', 'arrow', 3, 5, 6].entries()) {
  test(`uneven and shaky strokes, ${typeof kind === 'number' ? kind + ' corners' : kind}`, () => {
    const random = generator(7845 + index);
    const counts = {};
    for (let i = 0; i < 300; i++) {
      const outcome = variant(random, kind, i);
      counts[outcome] = (counts[outcome] ?? 0) + 1;
    }
    assert.ok(counts.ok >= 291, JSON.stringify(counts));
  });
}

function curve(a, b, c, d) {
  return [...samples(32, t => {
    const mid = mix(b, c, t);
    return mix(mix(mix(a, b, t), mid, t), mix(mid, mix(c, d, t), t), t);
  }), d];
}

const loop = curve([7, 4], [-2, 1], [-2, 13], [7, 9]);
const ink = {
  a: [...loop, [7, 3], [7, 10], [9, 9]],
  b: [[1, 0], [1, 10], ...curve([1, 8], [10, 14], [10, 1], [1, 5])],
  C: curve([8, 1], [-2, -4], [-2, 14], [8, 9]),
  d: [...loop, [7, 0], [7, 10]],
  e: [[1, 5], [8, 5], ...curve([8, 5], [7, -3], [0, 0], [1, 6]), ...curve([1, 6], [2, 11], [6, 11], [8, 8])],
  G: [...curve([8, 1], [-2, -4], [-2, 14], [8, 9]), [8, 6], [5, 6]],
  S: [...curve([8, 1], [0, -3], [-1, 4], [4, 5]), ...curve([4, 5], [10, 6], [8, 13], [0, 9])],
  U: [[0, 0], ...curve([0, 6], [0, 12], [8, 12], [8, 6]), [8, 0]],
  V: [[0, 0], [4, 10], [8, 0]],
  W: [[0, 0], [2, 10], [4, 3], [6, 10], [8, 0]],
  Z: [[0, 0], [8, 0], [0, 10], [8, 10]],
  L: [[0, 0], [0, 10], [8, 10]],
  2: [...curve([0, 2], [3, -3], [11, 1], [6, 5]), [0, 10], [8, 10]],
  3: [...curve([0, 1], [8, -2], [9, 4], [3, 5]), ...curve([3, 5], [10, 5], [9, 13], [0, 9])],
  5: [[8, 0], [1, 0], [1, 5], ...curve([1, 5], [10, 0], [10, 13], [0, 9])],
  6: [...curve([7, 0], [3, 0], [-2, 8], [3, 10]), ...curve([3, 10], [10, 12], [9, 1], [1, 6])],
  8: samples(161, t => [Math.sin(2 * turn * t), Math.cos(turn * t)]),
  9: [...curve([7, 4], [7, -2], [-2, 0], [1, 5]), ...curve([1, 5], [3, 9], [8, 4], [7, 2]), [6, 10]],
  check: [[0, 6], [3, 10], [10, 0]],
  squiggle: samples(128, t => [t, Math.sin(3 * turn * t)]),
  spiral: samples(200, t => [t * Math.cos(3 * turn * t), t * Math.sin(3 * turn * t)]),
  scribble: samples(80, t => [Math.sin(13 * turn * t), Math.sin(7 * turn * t)]),
  heart: [...curve([5, 3], [2, -4], [-4, 3], [5, 10]), ...curve([5, 10], [14, 3], [8, -4], [5, 3])],
  cloud: ring(192).map(([x, y], i) => [x, y].map(v => v * (1 + 0.12 * Math.cos(8 * turn * i / 192)))),
};

for (const [name, path] of Object.entries(ink)) {
  test(`keeps the ink for ${name}`, () => {
    const random = generator(231 + name.charCodeAt(0));
    const guesses = [];
    for (let i = 0; i < 100; i++) {
      const size = 24 * 62.5 ** random();
      const width = size * (0.45 + random() * 0.55);
      const angle = random() - 0.5;
      const outline = fit(path, { x: 0, y: 0, width, height: size }).map(p => rotated(p, [0, 0], angle));
      const result = meantBy(draw(random, i % 2 ? outline : outline.reverse(), size));
      if (result) guesses.push(result.kind);
    }
    assert.ok(guesses.length <= 2, guesses.join(', '));
  });
}

test('levels small tilts around the middle and keeps larger turns with the unturned box', () => {
  const box = { x: -40, y: 80, width: 200, height: 75 };
  const center = middleOf(box);
  for (const shape of [ring(4, Math.PI / 4), ring(180)]) {
    const outline = fit([...shape, shape[0]], box);
    for (const degrees of [-19, -8, 6, 8, 10, 28]) {
      const angle = degrees * Math.PI / 180;
      const result = meantBy(outline.map(p => rotated(p, center, angle)));
      assert.equal(result?.kind, shape.length === 4 ? 'rectangle' : 'ellipse');
      assert.ok(nearBox(result.box, box, 1));
      if (Math.abs(degrees) <= 8) assert.equal(result.angle, 0);
      else assert.ok(Math.abs(result.angle - angle) < 0.01);
    }
  }
});

test('squares and circles keep their center, clearly unequal sides keep their proportions', () => {
  for (const shape of [ring(4, Math.PI / 4), ring(128)]) {
    for (const height of [90, 84]) {
      const box = { x: 30, y: 5, width: 100, height };
      const result = meantBy(fit([...shape, shape[0]], box));
      assert.ok(distance(middleOf(result.box), middleOf(box)) < 1);
      if (height === 90) assert.equal(result.box.width, result.box.height);
      else assert.ok(nearBox(result.box, box, 1));
    }
  }
});

test('a line snaps near either axis, preserving the direction it was drawn', () => {
  for (const degrees of [4, 87, 177, 274, 5, 84]) {
    const end = rotated([100, 0], [0, 0], degrees * Math.PI / 180);
    const result = meantBy([end, [0, 0]]);
    assert.equal(result?.kind, 'line');
    const [a, b] = result.points;
    assert.ok(distance(a, end) < 4 && distance(b, [0, 0]) < 4);
    if (degrees === 4 || degrees === 177) assert.equal(a[1], b[1]);
    else if (degrees === 87 || degrees === 274) assert.equal(a[0], b[0]);
    else assert.ok(distance(a, end) < 0.01);
  }
});

test('the head follows the last leg and a single barb stays ink', () => {
  const shaft = [[0, 0], [100, 0], [100, -80]];
  const half = [...shaft, [90, -60]];
  assert.equal(meantBy(half), null);
  assert.equal(meantBy([...half, [80, -65]]), null);
  for (const path of [[...half, [110, -60]], [...half, shaft[2], [110, -60]]]) {
    const result = meantBy(path);
    assert.equal(result?.kind, 'arrow');
    assert.equal(result.points.length, shaft.length);
    assert.ok(result.points.every((p, i) => distance(p, shaft[i]) < 1));
  }
});

test('a polygon keeps shallow corners and corners that turn inward', () => {
  for (const outline of [
    [[0, 0], [100, 0], [110, 50], [100, 100], [0, 100], [-10, 50]],
    [[0, 0], [100, 0], [100, 100], [50, 50], [0, 100]],
    [[0, 0], [100, 0], [100, 50], [50, 50], [50, 100], [0, 100]],
  ]) {
    for (const path of [outline, [...outline].reverse()]) {
      const result = meantBy([...path, path[0]]);
      assert.equal(result?.kind, 'polygon');
      assert.equal(result.points.length, path.length + 1);
      assert.ok(path.every(corner => result.points.some(p => distance(p, corner) < 1)));
    }
  }
});

test('a gap across a corner and an overlap along a side give the same box', () => {
  const path = [[10, 0], [120, 0], [120, 80], [0, 80]];
  for (const stroke of [[...path, [0, 10]], [...path, [0, 0], [30, 0]]]) {
    const result = meantBy(stroke);
    assert.equal(result?.kind, 'rectangle');
    assert.ok(nearBox(result.box, { x: 0, y: 0, width: 120, height: 80 }, 1));
  }
});

test('retracing a line, circling twice and crossing the middle all stay ink', () => {
  const box = [[0, 0], [100, 0], [100, 100], [0, 100], [0, 0]];
  assert.equal(meantBy([[0, 0], [80, 0], [20, 0], [100, 0]]), null);
  assert.equal(meantBy([...box, ...box]), null);
  assert.equal(meantBy([...box, [30, 0], [0, 0]]), null);
  assert.equal(meantBy([[0, 0], [100, 100], [100, 0], [0, 100], [0, 0]]), null);
});

test('small strokes stay ink even when the path is long', () => {
  const random = generator(947);
  for (let i = 0; i < 100; i++) {
    const size = 1 + random() * 17;
    const shape = fit(ring(i % 2 ? 4 : 48), { x: 0, y: 0, width: size, height: size });
    assert.equal(meantBy(draw(random, shape, size, true)), null);
  }
  assert.equal(meantBy([[0, 0], [19, 19]]), null);
  assert.equal(meantBy([[0, 0], [0, 20]])?.kind, 'line');
});
