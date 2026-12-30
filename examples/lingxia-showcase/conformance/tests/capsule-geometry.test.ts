import { expect, test, type Fixture } from '@lingxia/test';
import { turn } from '@lingxia/test/showcase/helpers/orientation.js';
import { CONFORMANCE_APP_ID } from './conformance.js';

test('the capsule rect a page gets holds the capsule buttons automation presses', {
  covers: ['view:environment'], app: CONFORMANCE_APP_ID, start: { page: 'spec-capsule' },
}, async t => checkCapsule(t, false));

test('the iPhone capsule stays within its reported rectangle beside a landscape cutout', {
  id: 'IOS-CAPSULE-LANDSCAPE-001', app: CONFORMANCE_APP_ID, start: { page: 'spec-capsule' },
  covers: ['view:environment'], timeout: 120_000,
  requires: { args: ['iosDevice', 'orientationDevice'] }, reason: 'requires the iPhone XCUITest fixture',
}, async t => {
  try {
    await turn(t, 'landscape');
    await expect.poll(async () => {
      const { width, height } = await t.app.view.viewport();
      return width > height;
    }, { timeout: 10_000 }).toBe(true);
    await t.app.view.settled();
    const rect = t.app.view.testId('spec-capsule-rect');
    const { width } = await t.app.view.viewport();
    await expect.poll(async () => Number((await rect.getAttribute('data-state'))?.split(',')[0]),
      { timeout: 10_000 }).toBeGreaterThan(width / 2);
    await checkCapsule(t, true);
  } finally {
    await turn(t, 'restore');
  }
});

async function checkCapsule(t: Fixture, required: boolean) {
  const rect = t.app.view.testId('spec-capsule-rect');
  const state = await t.waitFor(async () => (await rect.getAttribute('data-state')) ?? '', {
    until: (value) => value !== '',
  });
  if (required) expect(state).not.toBe('none');
  if (state === 'none') t.skip('this host shows no capsule over a page without a navigation bar');
  const buttons = await t.app.chrome.elements({ scope: 'capsule' });
  if (required) expect(buttons.length).toBe(2);
  if (buttons.length === 0) t.skip('this host does not expose its capsule buttons to automation');
  const [x, y, w, h] = state.split(',').map(Number);
  // Page coordinates to window ones: the page fills the window under no navigation bar.
  const page = await t.app.view.testId('spec-capsule').boundingBox();
  const pill = { left: page.x + x, top: page.y + y, right: page.x + x + w, bottom: page.y + y + h };
  const left = Math.min(...buttons.map((b) => b.bounds[0]));
  const top = Math.min(...buttons.map((b) => b.bounds[1]));
  const right = Math.max(...buttons.map((b) => b.bounds[0] + b.bounds[2]));
  const bottom = Math.max(...buttons.map((b) => b.bounds[1] + b.bounds[3]));
  // The buttons sit inside the pill, a few points in from its rounded ends.
  const inside = (low: number, high: number, from: number, to: number) =>
    low >= from - 1 && high <= to + 1 && high - low >= to - from - 12;
  expect(inside(left, right, pill.left, pill.right), `capsule x ${pill.left}..${pill.right}, its buttons ${left}..${right}`).toBe(true);
  expect(inside(top, bottom, pill.top, pill.bottom), `capsule y ${pill.top}..${pill.bottom}, its buttons ${top}..${bottom}`).toBe(true);
}
