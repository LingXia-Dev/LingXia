import { expect, test } from '@lingxia/test';
import { CONFORMANCE_APP_ID } from './conformance.js';

// View timers on a device: real time drives them while the page shows; under `still` they hold
// and `advanceTime` steps them, with a `closeAfterMs` toast and the page clock.
const pause = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
const start = { page: 'spec-timers' };
test.configure({ app: CONFORMANCE_APP_ID });

test('a useTimer flash ends on its own in real time', {
  id: 'VIEW-TIMER-001', covers: ['view:button'], start,
}, async (t) => {
  const view = t.app.view;
  await view.testId('spec-timers-copy').click();
  await expect(view.testId('spec-timers-copy')).toHaveText('Copied');
  await expect(view.testId('spec-timers-copy')).toHaveText('Copy', { timeout: 4000 });
});

test('under still a timer holds, and advanceTime runs it at its own time', {
  id: 'VIEW-TIMER-002', covers: ['view:button'], start,
}, async (t) => {
  const view = t.app.view;
  await view.environment({ still: true });
  const copy = view.testId('spec-timers-copy');
  await copy.click();
  await expect(copy).toHaveText('Copied');
  await pause(2000);
  await expect(copy).toHaveText('Copied');
  await view.advanceTime(1499);
  await expect(copy).toHaveText('Copied');
  await view.advanceTime(1);
  await expect(copy).toHaveText('Copy');
});

test('useEvery ticks once per interval under advanceTime and stops while disabled', {
  id: 'VIEW-TIMER-003', covers: ['view:button'], start,
}, async (t) => {
  const view = t.app.view;
  await view.environment({ still: true });
  const ticks = view.testId('spec-timers-ticks');
  const before = Number(await ticks.textContent());
  await view.advanceTime(3000);
  await expect(ticks).toHaveText(String(before + 3));
  await view.testId('spec-timers-pause').click();
  await view.advanceTime(5000);
  await expect(ticks).toHaveText(String(before + 3));
  // Enabled again: one full interval before the next tick.
  await view.testId('spec-timers-pause').click();
  await view.advanceTime(999);
  await expect(ticks).toHaveText(String(before + 3));
  await view.advanceTime(1);
  await expect(ticks).toHaveText(String(before + 4));
});

test('a closeAfterMs toast holds under still and closes when advanceTime passes its time', {
  id: 'VIEW-TIMER-004', covers: ['view:popover'], start,
}, async (t) => {
  const view = t.app.view;
  await view.environment({ still: true });
  await view.testId('spec-timers-toast-open').click();
  const toast = view.testId('spec-timers-toast');
  await expect(toast).toBeVisible();
  await pause(3000);
  await expect(toast).toBeVisible();
  // A device whose reading-time setting is longer holds it that long; test devices leave it unset.
  await view.advanceTime(2000);
  await expect(toast).toBeHidden();
});

test('advanceTime refuses a page that is not still and a duration past ten minutes', {
  id: 'VIEW-TIMER-005', covers: ['view:button'], start,
}, async (t) => {
  const view = t.app.view;
  const refusal = (ms: number) => view.advanceTime(ms).then(() => '', (error: Error) => error.message);
  expect(await refusal(10)).toMatch(/still/);
  await view.environment({ still: true });
  expect(await refusal(600_001)).toMatch(/600000/);
});
