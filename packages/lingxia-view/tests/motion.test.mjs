// The motion guard: timer and frame callbacks that change state over 10 times a second for a
// second warn VIEW_PERF once per call site; slower changes and callbacks that change nothing do not.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { watchMotion, resetMotion } from '../src/runtime/motion.js';
import { page } from '../src/runtime/state.js';

function harness(t) {
  const warnings = [];
  let now = 0;
  const { performance: real } = globalThis;
  Object.defineProperty(globalThis, 'performance', { value: { now: () => now }, configurable: true, writable: true });
  globalThis.__lingxiaWarn = message => warnings.push(message);
  t.after(() => {
    Object.defineProperty(globalThis, 'performance', { value: real, configurable: true, writable: true });
    delete globalThis.__lingxiaWarn;
    page.updates.clear();
    resetMotion();
  });
  const cell = {};
  const tick = (ms, site, write = true) => { now += ms; watchMotion('timer', site, () => { if (write) page.updates.set(cell, now); }); };
  return { warnings, tick };
}

test('state changed by a timer at 60 Hz for a second warns once, naming the call site', t => {
  const { warnings, tick } = harness(t);
  for (let i = 0; i < 120; i++) tick(16, 'at spin (page.tsx:3:5)');
  assert.equal(warnings.length, 1);
  assert.match(warnings[0], /^VIEW_PERF: timer callbacks changed state over 10 times a second for a second: for motion use the animation API/);
  assert.match(warnings[0], /page\.tsx:3:5/);
});

test('a burst under a second, a 5 Hz ticker and callbacks that change nothing stay quiet', t => {
  const { warnings, tick } = harness(t);
  for (let i = 0; i < 40; i++) tick(16, 'burst');
  tick(1000, 'burst');
  for (let i = 0; i < 20; i++) tick(200, 'clock');
  for (let i = 0; i < 120; i++) tick(16, 'idle', false);
  assert.deepEqual(warnings, []);
});
