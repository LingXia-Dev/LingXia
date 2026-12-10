import { test } from 'node:test';
import assert from 'node:assert/strict';
import { scheduler, runYields, setPageTasks, inPageTask } from '../src/runtime/task.js';
import { FallbackDOMException } from '../src/runtime/events.js';

test('scheduler.yield asks the host once per task and resolves on it, in order', async () => {
  let asked = 0;
  globalThis.__lingxiaYield = () => asked++;
  const order = [];
  const first = scheduler.yield().then(() => order.push('first'));
  const second = scheduler.yield().then(() => order.push('second'));
  assert.equal(asked, 1, 'one ask covers every yield before the task');
  await Promise.resolve();
  assert.deepEqual(order, [], 'nothing resolves before the task');
  assert.equal(runYields(), 2);
  await Promise.all([first, second]);
  assert.deepEqual(order, ['first', 'second']);
  scheduler.yield();
  assert.equal(asked, 2, 'the next task is asked for again');
  runYields();
  delete globalThis.__lingxiaYield;
});

test('page tasks begin once the module has evaluated', () => {
  setPageTasks(false);
  assert.equal(inPageTask(), false);
  setPageTasks(true);
  assert.equal(inPageTask(), true);
});

test('the fallback DOMException is an Error told apart by name, with the legacy code', () => {
  const error = new FallbackDOMException('gone', 'AbortError');
  assert.ok(error instanceof Error);
  assert.equal(error.name, 'AbortError');
  assert.equal(error.message, 'gone');
  assert.equal(error.code, 20);
  assert.equal(new FallbackDOMException('x').code, 0);
});
