import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLxMock, mount } from '@lingxia/logic/testing';
import homePage from '../../pages/home/index.ts';

// Logic unit tests run directly in Node with `npm test` — no host app or Runner needed.
// Node strips the types and runs no JSX: test a View through `npm run test:device`.

test('home greet streams words and reset clears count', async () => {
  const mounted = await mount(homePage, { lx: createLxMock() });
  try {
    assert.equal(mounted.data.greetCount, 0);
    const words: string[] = [];
    for await (const word of mounted.actions.greet({ name: 'Ada' })) {
      words.push(word);
    }
    assert.equal(mounted.data.greetCount, 1);
    assert.equal(words.join(' '), 'Hello, Ada! Greeting number 1.');

    mounted.actions.reset();
    assert.equal(mounted.data.greetCount, 0);
  } finally {
    await mounted.unmount();
  }
});
