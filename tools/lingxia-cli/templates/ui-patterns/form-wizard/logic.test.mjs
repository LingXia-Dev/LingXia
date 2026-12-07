import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLxMock, mount } from '@lingxia/logic/testing';
import page from '../../pages/__PAGE__/index.ts';

const application = { company: 'Northwind', email: 'ops@northwind.example', plan: 'team', seats: 5, terms: true };

test('__PAGE__: a whole application is accepted, an incomplete one refused', async () => {
  const mounted = await mount(page, { lx: createLxMock() });
  try {
    await assert.rejects(mounted.actions.submit({ ...application, terms: false }), error => error.code === 'E_INVALID_ARGUMENT');
    await assert.rejects(mounted.actions.submit({ ...application, seats: 0 }), error => error.code === 'E_INVALID_ARGUMENT');
    assert.equal(mounted.data.submitted, null);
    const reference = await mounted.actions.submit(application);
    assert.match(reference, /^APP-\d{6}$/);
    assert.deepEqual(mounted.data.submitted, { reference });
    mounted.actions.restart();
    assert.equal(mounted.data.submitted, null);
  } finally {
    await mounted.unmount();
  }
});
