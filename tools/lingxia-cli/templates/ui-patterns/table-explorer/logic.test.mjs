import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLxMock, mount } from '@lingxia/logic/testing';
import page from '../../pages/__PAGE__/index.ts';

const base = { search: '', status: null, sort: { field: 'name', direction: 'ascending' }, page: 1, pageSize: 10 };

test('__PAGE__: the query filters, sorts and pages', async () => {
  const mounted = await mount(page, { lx: createLxMock() });
  try {
    const all = await mounted.actions.query(base);
    assert.equal(all.rows.length, 10);
    const last = await mounted.actions.query({ ...base, page: Math.ceil(all.total / 10) });
    assert.ok(last.rows.length > 0 && last.rows.length <= 10);

    const paused = await mounted.actions.query({ ...base, status: 'paused', pageSize: 100 });
    assert.ok(paused.total > 0 && paused.rows.every(row => row.status === 'paused'));

    const found = await mounted.actions.query({ ...base, search: 'contoso' });
    assert.ok(found.total > 0 && found.rows.every(row => row.name.toLowerCase().includes('contoso')));

    const bySeats = await mounted.actions.query({ ...base, sort: { field: 'seats', direction: 'descending' }, pageSize: 100 });
    const seats = bySeats.rows.map(row => row.seats);
    assert.deepEqual(seats, [...seats].sort((a, b) => b - a));
  } finally {
    await mounted.unmount();
  }
});
