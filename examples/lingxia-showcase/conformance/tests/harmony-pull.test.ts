import { CONFORMANCE_APP_ID } from './conformance';
import { pullShowsFloor } from './refresh-floor';
import { refreshStrip } from './refresh-strip';
import { expect, test } from '@lingxia/test';
import type { PageDefinition } from '@lingxia/logic/page';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { harmonyDevice } from '@lingxia/test/showcase/helpers/harmony-device.js';
import { bindFixture } from '@lingxia/test/showcase/helpers/poll.js';

// A pull through the system's input path (`uitest uiInput swipe`), not injected touches: the
// GPU page must give up the drag at its top so the host's refresh takes it.
test('pull down from the screen to refresh, then refresh again', {
  id: 'HARMONY-PULL-GESTURE-001', app: SHOWCASE_APP_ID,
  covers: ['page:pullToRefresh', 'page.refresh', 'PageSetup.onRefresh'],
  requires: { args: ['harmonyDevice'] },
  reason: 'requires the Harmony device fixture',
  start: { page: 'pull-to-refresh' }, timeout: 60_000,
}, async (t) => {
  const { app } = bindFixture(t, 'HARMONY-PULL-GESTURE-001');
  const page = await app.page<PageDefinition<{ refreshCount: number; isRefreshing: boolean }>>({ name: 'pull-to-refresh' });
  const view = page.view;
  const device = harmonyDevice(t);
  const screen = (await device.nodes()).reduce((a, b) => (b.bounds[2] * b.bounds[3] > a.bounds[2] * a.bounds[3] ? b : a));
  const [, , width, height] = screen.bounds;
  await expect(view.testId('pull-refresh-page')).toBeVisible();
  const strip = await refreshStrip(t, view, device, width);
  for (let gesture = 0; gesture < 2; gesture++) {
    const before = (await page.data()).refreshCount;
    await t.step('gesture.swipe pull', () => device.swipe({ x1: Math.round(width / 2), x2: Math.round(width / 2),
      y1: Math.round(height * .22), y2: Math.round(height * .75), velocity: 1200 }));
    await expect.poll(async () => (await page.data()).refreshCount).toBe(before + 1);
    await expect(view.testId('pull-refresh-count')).toHaveText(String(before + 1));
    await strip.visible();
    await view.testId('pull-refresh-stop').click();
    await expect.poll(async () => (await page.data()).isRefreshing).toBe(false);
    await expect(view.testId('pull-refresh-status')).toContainText(/Idle|空闲/);
    await strip.restored();
    expect((await page.data()).refreshCount).toBe(before + 1);
  }
});

test('a pulled page without a navigation bar shows its floor up to the top of the screen', {
  id: 'HARMONY-PULL-FLOOR-001', app: CONFORMANCE_APP_ID,
  covers: ['page:pullToRefresh', 'page:navigationBar=none'],
  requires: { args: ['harmonyDevice'] },
  reason: 'requires the Harmony device fixture',
  start: { page: 'spec-pull' }, timeout: 150_000,
}, async (t) => {
  const device = harmonyDevice(t);
  const screen = (await device.nodes()).reduce((a, b) => (b.bounds[2] * b.bounds[3] > a.bounds[2] * a.bounds[3] ? b : a));
  const [, , width, height] = screen.bounds;
  await pullShowsFloor(t, {
    screen: device, width,
    swipe: () => t.step('gesture.swipe pull', () => device.swipe({ x1: Math.round(width / 2), x2: Math.round(width / 2),
      y1: Math.round(height * .22), y2: Math.round(height * .75), velocity: 1200 })),
  });
});
