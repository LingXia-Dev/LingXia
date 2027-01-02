import { CONFORMANCE_APP_ID } from './conformance';
import { pullShowsFloor } from './refresh-floor';
import { refreshStrip } from './refresh-strip';
import { expect, test } from '@lingxia/test';
import type { PageDefinition } from '@lingxia/logic/page';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { androidDevice } from '@lingxia/test/showcase/helpers/android-device.js';
import { bindFixture } from '@lingxia/test/showcase/helpers/poll.js';

// A pull through the OS input dispatcher (`adb shell input swipe`), not the injected touches
// the other pull specs use: the path a finger takes, system touch slop and batching included.
test('pull down from the screen to refresh, then refresh again', {
  id: 'ANDROID-PULL-GESTURE-001', app: SHOWCASE_APP_ID,
  covers: ['page.refresh', 'PageSetup.onRefresh'],
  requires: { args: ['androidDevice'] },
  reason: 'requires the Android OS input fixture',
  start: { page: 'pull-to-refresh' }, timeout: 60_000,
}, async (t) => {
  const { app } = bindFixture(t, 'ANDROID-PULL-GESTURE-001');
  const page = await app.page<PageDefinition<{ refreshCount: number; isRefreshing: boolean }>>({ name: 'pull-to-refresh' });
  const view = page.view;
  const device = androidDevice(t);
  const { width, height } = await device.size();
  await expect(view.testId('pull-refresh-page')).toBeVisible();
  const strip = await refreshStrip(t, view, device, width);
  for (let gesture = 0; gesture < 2; gesture++) {
    const before = (await page.data()).refreshCount;
    await device.swipe({ x1: Math.round(width / 2), x2: Math.round(width / 2),
      y1: Math.round(height * .22), y2: Math.round(height * .75), duration: 650 });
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
  id: 'ANDROID-PULL-FLOOR-001', app: CONFORMANCE_APP_ID,
  covers: ['page:pullToRefresh', 'page:navigationBar=none'],
  requires: { args: ['androidDevice'] },
  reason: 'requires the Android OS input fixture',
  start: { page: 'spec-pull' }, timeout: 150_000,
}, async (t) => {
  const device = androidDevice(t);
  const { width, height } = await device.size();
  await pullShowsFloor(t, {
    screen: device, width,
    swipe: () => device.swipe({ x1: Math.round(width / 2), x2: Math.round(width / 2),
      y1: Math.round(height * .22), y2: Math.round(height * .75), duration: 650 }),
  });
});
