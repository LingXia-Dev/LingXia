import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLxMock, mount } from '@lingxia/logic/testing';
import page from '../../pages/__PAGE__/index.ts';

// lx.storage as a map, so a change can be read back after the page is gone.
function memoryStorage(stored = new Map()) {
  return {
    stored,
    storage: {
      get: async (key, options) => (stored.has(key) ? (options?.decode ? options.decode(stored.get(key)) : stored.get(key)) : undefined),
      set: async (key, value) => { stored.set(key, structuredClone(value)); },
      delete: async key => { stored.delete(key); },
    },
  };
}

test('__PAGE__: a change is saved and read back on the next visit', async () => {
  const { stored, storage } = memoryStorage();
  const first = await mount(page, { lx: createLxMock({ storage }) });
  try {
    await first.actions.setAppearance({ appearance: 'dark' });
    await first.actions.setNotifications({ on: false });
    assert.equal(first.data.settings.appearance, 'dark');
  } finally {
    await first.unmount();
  }
  const again = await mount(page, { lx: createLxMock({ storage: memoryStorage(stored).storage }) });
  try {
    assert.deepEqual(again.data.settings, { appearance: 'dark', notifications: false, digest: 'weekly' });
  } finally {
    await again.unmount();
  }
});

test('__PAGE__: a change the store refuses is not shown as taken', async () => {
  const storage = { get: async () => undefined, set: async () => { throw Object.assign(new Error('full'), { code: 'E_OUT_OF_RANGE' }); } };
  const mounted = await mount(page, { lx: createLxMock({ storage }) });
  try {
    await assert.rejects(mounted.actions.setDigest({ digest: 'daily' }));
    assert.equal(mounted.data.settings.digest, 'weekly');
  } finally {
    await mounted.unmount();
  }
});

test('__PAGE__: signing out forgets the account and the stored settings', async () => {
  const { stored, storage } = memoryStorage();
  const mounted = await mount(page, { lx: createLxMock({ storage }) });
  try {
    await mounted.actions.setDigest({ digest: 'never' });
    await mounted.actions.signOut();
    assert.equal(mounted.data.account, null);
    assert.equal(stored.size, 0);
  } finally {
    await mounted.unmount();
  }
});
