import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLxMock, mount } from '@lingxia/logic/testing';
import homePage from '../../pages/home/index.ts';

// Logic unit tests run directly in Node with `npm test` — no host app or Runner needed.
// Node strips the types and runs no JSX: test a View through `npm run test:device`.

test('home greet increments count and formats greeting', async () => {
  const mounted = await mount(homePage, { lx: createLxMock() });
  try {
    assert.equal(mounted.data.greetCount, 0);
    await mounted.actions.greet({ name: 'Ada' });
    assert.equal(mounted.data.greetCount, 1);
    assert.equal(mounted.data.greeting, 'Hello, Ada! (#1)');
  } finally {
    await mounted.unmount();
  }
});
