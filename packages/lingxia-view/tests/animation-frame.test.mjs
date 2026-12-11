// requestAnimationFrame's queue: once per frame, one timestamp, cancel, a throw isolated.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { requestAnimationFrame, cancelAnimationFrame, animationFrame, resetAnimationFrames } from '../src/runtime/animation-frame.js';

test('callbacks run once at the next frame, with one timestamp, and a throw does not stop the rest', t => {
  t.after(resetAnimationFrames);
  const seen = [];
  const a = requestAnimationFrame(time => { seen.push(['a', time]); requestAnimationFrame(() => seen.push(['inner'])); });
  const b = requestAnimationFrame(() => { throw Error('boom'); });
  const c = requestAnimationFrame(time => seen.push(['c', time]));
  assert.ok(a > 0 && b > a && c > b, 'ids are positive and increasing');
  cancelAnimationFrame(requestAnimationFrame(() => seen.push(['cancelled'])));
  assert.equal(animationFrame(), 1, 'the one queued inside waits');
  assert.deepEqual(seen.map(([name]) => name), ['a', 'c']);
  assert.equal(seen[0][1], seen[1][1], 'one timestamp a frame');
  assert.equal(animationFrame(), 0);
  assert.deepEqual(seen.map(([name]) => name), ['a', 'c', 'inner']);
  assert.throws(() => requestAnimationFrame(5), TypeError);
});

test('the timestamp is on the performance.now() clock: not before the request, not after the run', t => {
  t.after(resetAnimationFrames);
  const before = performance.now();
  let time;
  requestAnimationFrame(at => { time = at; });
  animationFrame();
  assert.ok(time >= before && time <= performance.now(), `${before} <= ${time} <= now`);
});
