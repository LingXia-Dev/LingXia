import { test } from 'node:test';
import assert from 'node:assert/strict';
import { stableCallbacks } from './stable.ts';

test('stableCallbacks: the same functions on every render, each calling the latest one', () => {
  const anchor = {};
  const calls = [];
  const first = stableCallbacks(anchor, { onA: x => calls.push(['first', x]), onB: undefined });
  const second = stableCallbacks(anchor, { onA: x => calls.push(['second', x]), onB: () => calls.push(['b']) });
  assert.equal(first.onA, second.onA, 'a block keeps its last render while only the closures changed');
  assert.ok(!('onB' in first), 'an absent callback stays absent');
  first.onA(1);
  second.onB();
  assert.deepEqual(calls, [['second', 1], ['b']]);
  assert.notEqual(stableCallbacks({}, { onA: () => {} }).onA, first.onA, 'each editor has its own');
});
