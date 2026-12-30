import { expect, test } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '../helpers/app.js';
import { bindFixture } from '../helpers/poll.js';
import { requirePhone, requireTurn, turn } from '../helpers/orientation.js';

const wide = async (view: { viewport(): Promise<{ width: number; height: number }> }) => {
  const { width, height } = await view.viewport();
  return width > height;
};

test('a page that follows the device turns with it', {
  id: 'ORIENT-AUTO-001',
  covers: ['page:orientation=auto'],
  app: SHOWCASE_APP_ID,
  timeout: 120_000,
  requires: { input: ['touch', 'mouse'] },
}, async (t) => {
  const { app } = bindFixture(t, 'ORIENT-AUTO-001');
  await app.nav.reset({ page: 'home' });
  const view = app.view;
  await view.testId('home-page').waitFor({ timeout: 30_000 });
  const start = await wide(view);
  // Leave the device or window as the spec found it.
  await requireTurn(t);
  try {
    await turn(t, 'landscape');
    await expect.poll(() => wide(view), { timeout: 10_000 }).toBe(true);
    await expect(view.testId('home-page')).toBeVisible();
    await turn(t, 'portrait');
    await expect.poll(() => wide(view), { timeout: 10_000 }).toBe(false);
    await expect(view.testId('home-page')).toBeVisible();
  } finally {
    if (!t.arg('iosDevice', { required: false })) await turn(t, start ? 'landscape' : 'portrait');
    await turn(t, 'restore');
  }
});

test('a landscape page lies down while the phone is upright, and the next page stands up again', {
  id: 'ORIENT-LANDSCAPE-001',
  covers: ['page:orientation=landscape'],
  app: SHOWCASE_APP_ID,
  timeout: 120_000,
  requires: { input: ['touch'] },
}, async (t) => {
  const { app } = bindFixture(t, 'ORIENT-LANDSCAPE-001');
  await requirePhone(t);
  await requireTurn(t);
  try {
    await turn(t, 'portrait');
    await app.nav.reset({ page: 'home' });
    await expect.poll(() => wide(app.view), { timeout: 10_000 }).toBe(false);
    await app.nav.go({ page: 'wifi' });
    // Turning the window relays the page out; a read can wait on that.
    const wifi = (await app.page({ name: 'wifi' }, { timeout: 30_000 })).view;
    await expect.poll(() => wide(wifi), { timeout: 20_000 }).toBe(true);
    await app.nav.back();
    await expect.poll(() => wide(app.view), { timeout: 20_000 }).toBe(false);
  } finally {
    await turn(t, 'restore');
  }
});
