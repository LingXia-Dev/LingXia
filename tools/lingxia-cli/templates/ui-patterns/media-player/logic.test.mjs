import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLxMock, mount } from '@lingxia/logic/testing';
import page from '../../pages/__PAGE__/index.ts';

test('__PAGE__: an episode played to the end is remembered once', async () => {
  const mounted = await mount(page, { lx: createLxMock() });
  try {
    const [first] = mounted.data.episodes;
    mounted.actions.markWatched({ id: first.id });
    mounted.actions.markWatched({ id: first.id });
    assert.deepEqual(mounted.data.watched, [first.id]);
    assert.throws(() => mounted.actions.markWatched({ id: 'missing' }), error => error.code === 'E_NOT_FOUND');
  } finally {
    await mounted.unmount();
  }
});
