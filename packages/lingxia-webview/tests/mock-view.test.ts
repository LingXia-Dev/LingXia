import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mockView } from '../dist/testing.js';
import { getPageActions, getPageSnapshot, isPageReady, subscribePageSnapshot } from '../dist/runtime/shared/runtime.js';

test('mockView stands in for the page state and records each action', async () => {
  const view = mockView<{ add(item: { title: string }): void; clear(): void }, { items: string[] }>({
    data: { items: ['milk'] },
    actions: { add: async (item: { title: string }) => `added ${item.title}` },
  });
  try {
    assert.equal(isPageReady(), true);
    assert.deepEqual(getPageSnapshot(), { items: ['milk'] });
    const actions = getPageActions<{ add(item: { title: string }): void; clear(): void }>();
    assert.equal(actions.add, actions.add, 'one function per action');
    assert.equal(await actions.add({ title: 'eggs' }), 'added eggs');
    assert.equal(await actions.clear(), undefined);
    assert.deepEqual(view.calls, [
      { action: 'add', payload: { title: 'eggs' } },
      { action: 'clear', payload: undefined },
    ]);

    let changes = 0;
    const off = subscribePageSnapshot(() => { changes += 1; });
    const before = getPageSnapshot();
    view.set({ items: ['milk', 'eggs'] });
    off();
    assert.equal(changes, 1);
    assert.notEqual(getPageSnapshot(), before, 'a new snapshot, so React re-renders');
    assert.deepEqual(getPageSnapshot(), { items: ['milk', 'eggs'] });
  } finally {
    view.restore();
  }
});

test('a restored mockView refuses set and re-renders nothing still mounted', () => {
  const view = mockView<Record<string, never>, { n: number }>({ data: { n: 1 } });
  let changes = 0;
  const off = subscribePageSnapshot(() => { changes += 1; });
  view.restore();
  off();
  assert.equal(changes, 0, 'a component left mounted would read a page the test does not have');
  assert.throws(() => view.set({ n: 2 }), /set\(\) after restore\(\)/);
});
