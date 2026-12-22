import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLxMock, mount } from '@lingxia/logic/testing';
import page from '../../pages/__PAGE__/index.ts';

test('__PAGE__: a decision changes that record only; an unknown one is refused', async () => {
  const mounted = await mount(page, { lx: createLxMock() });
  try {
    const [first, second] = mounted.data.requests;
    await mounted.actions.decide({ id: first.id, status: 'approved' });
    assert.equal(mounted.data.requests[0].status, 'approved');
    assert.equal(mounted.data.requests[1].status, second.status);
    await assert.rejects(mounted.actions.decide({ id: 'missing', status: 'approved' }), error => error.code === 'E_NOT_FOUND');
  } finally {
    await mounted.unmount();
  }
});
