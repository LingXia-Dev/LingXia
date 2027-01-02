import { expect, test, type Fixture } from '@lingxia/test';
import type { PageDefinition } from '@lingxia/logic/page';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { waitForCurrentPage } from '@lingxia/test/showcase/helpers/page.js';
import { turn } from '@lingxia/test/showcase/helpers/orientation.js';
import { tabIndex } from '@lingxia/test/showcase/helpers/tabs.js';
import { decodePng } from './png.js';
import { CONFORMANCE_APP_ID } from './conformance.js';
import { pullShowsFloor } from './refresh-floor.js';
import { refreshStrip, type Screen } from './refresh-strip.js';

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

// The app's windows over black, as the phone composes them: a clear window reads black here too.
// The system's status bar glyphs are not in it.
const shot = (t: Fixture) => t.automation.lxapps.screenshot();
const screen = (t: Fixture): Screen => ({
  async pixels(points) {
    const image = await decodePng((await shot(t)).base64, () => Math.max(...points.map(p => p[1])));
    return points.map(([x, y]) => image.at(x, y) as [number, number, number]);
  },
});
const spinner = { center: 40, radius: 7 };

async function portrait(t: Fixture) {
  await turn(t, 'portrait');
  await expect.poll(async () => {
    const { width, height } = await t.app.view.viewport();
    return height > width;
  }).toBe(true);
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
    await portrait(t);
    const page = await t.app.page<PageDefinition<{ refreshCount: number; isRefreshing: boolean }>>({ name: 'pull-to-refresh' });
    const view = page.view;
    await expect(view.testId('pull-refresh-page')).toBeVisible();
    const strip = await refreshStrip(t, view, screen(t), (await shot(t)).width, spinner);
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

test('a pulled iPhone page without a navigation bar shows its floor up to the top of the screen', {
  id: 'IOS-PULL-FLOOR-001', app: CONFORMANCE_APP_ID, start: { page: 'spec-pull' },
  covers: ['page:pullToRefresh', 'page:navigationBar=none'],
  requires: { args: ['iosDevice', 'orientationDevice'] }, reason: 'requires the iPhone XCUITest fixture', timeout: 240_000,
}, async t => {
  try {
    await portrait(t);
    await pullShowsFloor(t, {
      screen: screen(t), width: (await shot(t)).width, batch: Infinity, spinner,
      swipe: () => device(t).swipe(),
    });
  } finally {
    await turn(t, 'restore');
  }
});
