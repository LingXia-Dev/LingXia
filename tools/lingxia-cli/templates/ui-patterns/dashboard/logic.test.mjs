import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLxMock, mount } from '@lingxia/logic/testing';
import page from '../../pages/__PAGE__/index.ts';

test('__PAGE__: a period loads one point a day and a figure to compare with', async () => {
  const mounted = await mount(page, { lx: createLxMock() });
  try {
    const week = await mounted.actions.load({ period: 'week' });
    const month = await mounted.actions.load({ period: 'month' });
    assert.equal(week.days.length, 7);
    assert.equal(month.days.length, 30);
    assert.equal(week.days.at(-1).day, month.days.at(-1).day, 'both end today');
    assert.ok(month.previous.revenue > week.previous.revenue);
    assert.ok(week.top.length > 0);
  } finally {
    await mounted.unmount();
  }
});
