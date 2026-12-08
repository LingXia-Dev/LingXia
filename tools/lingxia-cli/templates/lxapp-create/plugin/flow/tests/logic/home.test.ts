import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLxMock, mount } from '@lingxia/logic/testing';
import homePage from '../../pages/home/index.ts';

// Logic unit tests run directly in Node with `npm test` — no host app or Runner needed.

test('the flow shows the prompt its opener passed', async () => {
  const mounted = await mount(homePage, { lx: createLxMock(), params: { prompt: 'Approve the transfer?' } });
  try {
    assert.equal(mounted.data.prompt, 'Approve the transfer?');
  } finally {
    await mounted.unmount();
  }
});
