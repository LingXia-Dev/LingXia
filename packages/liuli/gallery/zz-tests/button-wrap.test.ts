import { expect, test } from '@lingxia/test';
import { reveal } from './finger.js';

// A wrapped label keeps a one-line button's room above its first line and below its last: the
// border plus that gap, (height − 2 × lines × line height − 2 pt of border) / 2, is the same as
// a one-line button's. The one-line heights stay 32, 40 and 48 pt.
test('button: a two-line label has a one-line button\'s gap above and below, and one-line heights stay', {
  id: 'BUTTON-WRAP-001', start: { page: 'button' }, timeout: 60_000,
}, async (t) => {
  const view = t.app.view;
  const oneLine: number[] = [];
  for (const name of ['Small', 'Medium', 'Large']) oneLine.push(Math.round((await reveal(view, view.getByRole('button', { name }))).height));
  expect(oneLine).toEqual([32, 40, 48]);
  // Small: 18 pt lines and 6 pt above and below; medium: 22 pt and 8 pt; large: 24 pt and 11 pt.
  const gap = (height: number, line: number) => (height - 2 * line - 2) / 2;
  const sm = await reveal(view, view.testId('wrapped-sm'));
  const md = await reveal(view, view.testId('wrapped-md'));
  const lg = await reveal(view, view.testId('wrapped-lg'));
  expect([gap(Math.round(sm.height), 18), gap(Math.round(md.height), 22), gap(Math.round(lg.height), 24)]).toEqual([6, 8, 11]);
  await t.attach('button-wrapped.png', await view.screenshot());
});
