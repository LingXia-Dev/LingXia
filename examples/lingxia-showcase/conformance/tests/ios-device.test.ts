import { expect, test, type Fixture } from '@lingxia/test';
import type { PageDefinition } from '@lingxia/logic/page';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { waitForCurrentPage } from '@lingxia/test/showcase/helpers/page.js';
import { turn } from '@lingxia/test/showcase/helpers/orientation.js';
import { tabIndex } from '@lingxia/test/showcase/helpers/tabs.js';
import { decodePng } from './png.js';
import { refreshStrip } from './refresh-strip.js';

function device(t: Fixture) {
  async function command(name: string) {
    const response = await fetch(t.arg('iosDevice') + '/' + name, { method: 'POST', signal: AbortSignal.timeout(50_000) });
    if (!response.ok) throw Error('XCUITest failed to perform ' + name + ' (' + response.status + ')');
  }
  return {
    tap: (tab: 'home' | 'api') => t.step('chrome.tap ' + tab, () => command(tab)),
    swipe: () => t.step('gesture.swipe pull', () => command('pull')),
  };
}

test('tapping the iOS tab buttons changes both the page and its native chrome', {
  id: 'IOS-TAB-GESTURE-001', app: SHOWCASE_APP_ID, start: { page: 'home' },
  covers: ['app:tabBar', 'app:tabBar.presentation=immersive', 'page:navigationBar=none'],
  requires: { args: ['iosDevice'] }, reason: 'requires the iPhone XCUITest fixture', timeout: 120_000,
}, async t => {
  const app = t.app;
  const input = device(t);
  await expect(app.view.testId('home-page')).toBeVisible();
  await expect.poll(async () => (await app.chrome.elements({ scope: 'navigationBar' })).length).toBe(0);
  await input.tap('api');
  await waitForCurrentPage(app, 'api');
  const api = await tabIndex(app, ['API', '接口']);
  await expect.poll(async () => (await app.info()).tabBar?.selectedIndex).toBe(api);
  await expect.poll(async () => (await app.info()).navigationBar?.title).toMatch(/^(API|接口)$/);
  await input.tap('home');
  await waitForCurrentPage(app, 'home');
  await expect.poll(async () => (await app.chrome.elements({ scope: 'navigationBar' })).length).toBe(0);
});

test('an iPhone pull reveals the spinner and delivers one refresh each time', {
  id: 'IOS-PULL-GESTURE-001', app: SHOWCASE_APP_ID, start: { page: 'pull-to-refresh' },
  covers: ['page:pullToRefresh', 'page.refresh', 'PageSetup.onRefresh'],
  requires: { args: ['iosDevice', 'orientationDevice'] }, reason: 'requires the iPhone XCUITest fixture', timeout: 150_000,
}, async t => {
  try {
    await turn(t, 'portrait');
    await expect.poll(async () => {
      const { width, height } = await t.app.view.viewport();
      return height > width;
    }).toBe(true);
    const page = await t.app.page<PageDefinition<{ refreshCount: number; isRefreshing: boolean }>>({ name: 'pull-to-refresh' });
    const view = page.view;
    await expect(view.testId('pull-refresh-page')).toBeVisible();
    const shot = () => t.automation.lxapps.screenshot();
    const strip = await refreshStrip(t, view, {
      async pixels(points) {
        const image = await decodePng((await shot()).base64, () => Math.max(...points.map(p => p[1])));
        return points.map(([x, y]) => image.at(x, y) as [number, number, number]);
      },
    }, (await shot()).width, { center: 40, radius: 7 });
    for (let i = 0; i < 2; i++) {
      const before = (await page.data()).refreshCount;
      await device(t).swipe();
      await expect.poll(async () => (await page.data()).refreshCount).toBe(before + 1);
      await expect(view.testId('pull-refresh-count')).toHaveText(String(before + 1));
      await strip.visible();
      await view.settled();
      await view.testId('pull-refresh-stop').scrollIntoView();
      await view.testId('pull-refresh-stop').click();
      await expect.poll(async () => (await page.data()).isRefreshing).toBe(false);
      await strip.restored();
      expect((await page.data()).refreshCount).toBe(before + 1);
    }
  } finally {
    await turn(t, 'restore');
  }
});
