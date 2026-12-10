import test from 'node:test';
import assert from 'node:assert/strict';
import { performance } from '../src/runtime/web.js';

test('performance.now never runs backwards', () => {
  const real = Date.now;
  try {
    let wall = real();
    Date.now = () => wall;
    wall += 50;
    const before = performance.now();
    wall -= 10_000;
    assert.equal(performance.now(), before);
    wall += 20_000;
    assert.ok(performance.now() > before);
  } finally {
    Date.now = real;
  }
});

test('performance.now reads the host clock at sub-millisecond resolution, never backwards', () => {
  let host = 1000.25;
  globalThis.__lingxiaNow = () => host;
  try {
    performance.now();
    // Past whatever an earlier reading held, so this one moves with the host clock.
    host += 1e6;
    const first = performance.now();
    host += 0.5;
    const second = performance.now();
    assert.ok(Math.abs(second - first - 0.5) < 1e-9, `${second - first}`);
    host -= 10;
    assert.equal(performance.now(), second);
  } finally {
    delete globalThis.__lingxiaNow;
  }
});
