import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderPage } from './render-page.mjs';

test('Todo retries a failed load from the rendered banner without overwriting saved tasks', async t => {
  const saved = { todos: [{ id: 'old', text: 'Keep me', completed: false }], currentFilter: 'all' };
  const reads = [];
  const writes = [];
  const retry = Promise.withResolvers();
  const unavailable = new Error('read unavailable');
  const warn = t.mock.method(console, 'warn', () => {});
  const { screen, sync } = await renderPage(t, 'todo', { storage: {
    async get(key, options) {
      reads.push(key);
      if (reads.length === 1) throw unavailable;
      return options.decode(await retry.promise);
    },
    async set(key, value) {
      writes.push([key, structuredClone(value)]);
    },
  } });
  const input = () => screen.getByTestId('todo-input');
  await sync();
  assert.deepEqual(warn.mock.calls.map(call => call.arguments[1]), [unavailable]);
  warn.mock.restore();
  assert.ok(screen.getByTestId('todo-load-error'));
  assert.equal(input().disabled, true);
  screen.click(screen.getByRole('button', { name: 'Retry' }));
  await sync();
  assert.deepEqual(reads, ['todo:state', 'todo:state']);
  assert.ok(screen.getByTestId('todo-loading'));
  assert.equal(input().disabled, true);

  retry.resolve(structuredClone(saved));
  await sync();
  assert.equal(screen.queryByTestId('todo-load-error'), null);
  assert.equal(screen.queryByTestId('todo-loading'), null);
  assert.equal(input().disabled, false);
  // The native list asks for visible rows on device. The footer is always rendered.
  assert.equal(screen.getByTestId('todo-count').text, '1 item left');
  assert.deepEqual(writes, []);

  screen.click(screen.getByTestId('todo-toggle-all'));
  await sync();
  assert.equal(screen.getByTestId('todo-count').text, '0 items left');
  assert.deepEqual(writes, [['todo:state', {
    todos: [{ id: 'old', text: 'Keep me', completed: true }], currentFilter: 'all',
  }]]);
});
