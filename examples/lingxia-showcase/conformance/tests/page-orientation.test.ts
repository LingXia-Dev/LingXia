import { expect, test, type TestView } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { runtimePlatform } from '@lingxia/test/showcase/helpers/platform.js';

async function direction(view: TestView) {
  const { width, height } = await view.viewport();
  if (width <= 0 || height <= 0 || width === height) return 'pending';
  return width > height ? 'landscape' : 'portrait';
}

test('a phone applies the lock only to its owning page and restores the unlocked viewport', {
  id: 'PHONE-PAGE-LOCK-001', app: SHOWCASE_APP_ID, start: { page: 'home' },
  covers: ['page.orientation.lock', 'page.orientation.unlock'], timeout: 100_000,
}, async t => {
  const app = t.app;
  if (!['android', 'ios', 'harmony'].includes(await runtimePlatform(app))) t.skip('phone viewport contract');
  const home = await app.page({ name: 'home' });
  await expect(home.view.testId('home-page')).toBeVisible();
  await home.view.settled();
  const initial = await direction(home.view);
  expect(initial).not.toBe('pending');
  const opposite = initial === 'portrait' ? 'landscape' : 'portrait';
  const verify = async (view: TestView, expected: string) => {
    await expect.poll(() => direction(view), { timeout: 15_000 }).toBe(expected);
    await view.settled();
    expect(await direction(view)).toBe(expected);
  };
  const unlock = () => app.logic.eval(({ currentPage }) => {
    const page = currentPage();
    if (!page) throw Error('No active page to unlock');
    page.orientation.unlock();
  });
  t.defer(async () => {
    await app.nav.reset({ page: 'home' });
    await unlock();
  });

  await app.logic.eval(({ currentPage }, orientation: 'portrait' | 'landscape') => {
    const page = currentPage();
    if (!page) throw Error('No active page to lock');
    page.orientation.lock(orientation);
  }, opposite);
  await verify(home.view, opposite);
  await app.nav.go({ page: 'device' });
  await verify((await app.page({ name: 'device' })).view, initial);
  await app.nav.back();
  await expect(home.view.testId('home-page')).toBeVisible();
  await verify(home.view, opposite);
  // A reset would also drop the lock. Check unlock on the same page instance.
  await unlock();
  await verify(home.view, initial);
});
