import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLxMock, mount } from '@lingxia/logic/testing';
import page from '../../pages/__PAGE__/index.ts';

test('__PAGE__: a new document comes first, named and dated', async () => {
  const mounted = await mount(page, { lx: createLxMock() });
  try {
    const before = mounted.data.docs.length;
    const id = await mounted.actions.create({ title: 'Untitled' });
    assert.equal(mounted.data.docs.length, before + 1);
    assert.deepEqual([mounted.data.docs[0].id, mounted.data.docs[0].title], [id, 'Untitled']);
    assert.ok(mounted.data.docs[0].updated > 0);
  } finally {
    await mounted.unmount();
  }
});
