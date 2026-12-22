import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLxMock, mount } from '@lingxia/logic/testing';
import page from '../../pages/__PAGE__/index.ts';

test('__PAGE__: the right password signs in, a wrong one is refused with a code', async () => {
  const mounted = await mount(page, { lx: createLxMock() });
  try {
    await assert.rejects(
      mounted.actions.signIn({ email: 'ana@example.com', password: 'nope', remember: true }),
      error => error.code === 'E_PERMISSION_DENIED',
    );
    assert.equal(mounted.data.user, null);
    await mounted.actions.signIn({ email: ' ana@example.com ', password: 'password123', remember: false });
    assert.deepEqual(mounted.data.user, { email: 'ana@example.com', remembered: false });
    mounted.actions.signOut();
    assert.equal(mounted.data.user, null);
  } finally {
    await mounted.unmount();
  }
});
