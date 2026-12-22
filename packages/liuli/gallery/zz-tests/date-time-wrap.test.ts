import { expect, test, type TestView } from '@lingxia/test';
import { reveal, type Box } from './finger.js';

// A DateInput's parts with a time have no least width of their own; the View keeps each editor as wide as its
// widest value, so a part that is drawn whole inside its container shows its whole value.
const inside = (part: Box, box: Box, inset: number) => {
  expect(part.x).toBeGreaterThanOrEqual(box.x + inset);
  expect(part.x + part.width).toBeLessThanOrEqual(box.x + box.width - inset);
};
const parts = async (view: TestView, id: string) =>
  [await view.testId(`${id}-date`).boundingBox(), await view.testId(`${id}-time`).boundingBox()];

test('date-input: with a time, side by side from 280 pt, the time under the date below it', {
  id: 'DATE-TIME-WRAP-001', start: { page: 'date-input' }, timeout: 60_000,
}, async (t) => {
  const view = t.app.view;
  await reveal(view, view.testId('remind'));
  // Reminder fills the page's width, 280 pt or more on every preset: one row.
  const [date, time] = await parts(view, 'remind');
  expect(time.y, 'the pair shares a row').toBe(date.y);
  expect(time.x).toBeGreaterThan(date.x + date.width);
  // Narrow is 224 pt wide: two rows, each part inside the column.
  const column = await reveal(view, view.testId('due-at'));
  const [due, at] = await parts(view, 'due-at');
  expect(at.y, 'the time goes under the date').toBeGreaterThan(due.y + due.height);
  for (const part of [due, at]) inside(part, column, 0);
});
