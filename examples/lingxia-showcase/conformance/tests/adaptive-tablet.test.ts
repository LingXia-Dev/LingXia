import { expect, test, type Fixture } from '@lingxia/test';
import { androidDevice } from '@lingxia/test/showcase/helpers/android-device.js';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { turn } from '@lingxia/test/showcase/helpers/orientation.js';
import { CONFORMANCE_APP_ID } from './conformance.js';

test.configure({ app: SHOWCASE_APP_ID, requires: { args: ['androidDevice'] }, timeout: 120_000 });

/** What the page is told of its room, once it holds still. */
async function room(t: Fixture): Promise<{ sizeClass: string; width: number; height: number }> {
  await t.app.view.settled();
  const status = t.app.view.testId('adaptive-size-class');
  const [, sizeClass, width, height] = (await status.textContent() ?? '').match(/sizeClass=(\w+) · viewport=(\d+)×(\d+)/) ?? [];
  return { sizeClass, width: Number(width), height: Number(height) };
}

const isWide = async (t: Fixture) => {
  const { width, height } = await t.app.view.viewport();
  return width > height;
};

/** Upright, whatever the tablet was before; its own settings come back at the end. */
async function upright(t: Fixture): Promise<void> {
  const { width, height } = await t.app.view.viewport();
  if (Math.min(width, height) < 560) t.skip('needs a tablet');
  t.defer(() => turn(t, 'restore'));
  await turn(t, 'portrait');
  await expect.poll(() => isWide(t), { timeout: 15_000 }).toBe(false);
}

test('a tablet that is turned and turned back has the layout it began with, and keeps what was picked', {
  id: 'TABLET-TURN-001', start: { page: 'list-and-detail' },
}, async t => {
  await upright(t);
  await t.app.nav.reset({ page: 'list-and-detail' });
  const { view } = t.app;
  const first = view.testId('adaptive-item-ord-101');
  await first.click();
  await expect(view.testId('adaptive-detail-body')).toBeVisible();
  const words = await view.testId('adaptive-detail-body').textContent();
  const before = await room(t);
  for (let round = 0; round < 2; round++) {
    await turn(t, 'landscape');
    await expect.poll(() => isWide(t), { timeout: 15_000 }).toBe(true);
    expect((await room(t)).sizeClass).toBe('regular');
    // On its side the list and what is picked from it stand beside each other.
    await expect(first).toBeVisible();
    await expect(view.testId('adaptive-detail-body')).toHaveText(words ?? '');
    const [list, detail] = [await first.boundingBox(), await view.testId('adaptive-detail-body').boundingBox()];
    expect(list.x + list.width).toBeLessThanOrEqual(detail.x);
    await turn(t, 'portrait');
    await expect.poll(() => isWide(t), { timeout: 15_000 }).toBe(false);
    expect(await room(t)).toEqual(before);
    await expect(view.testId('adaptive-detail-body')).toHaveText(words ?? '');
  }
});

test('a page opened while the keyboard is up has the whole height', {
  id: 'TABLET-KEYBOARD-PAGE-001', start: { page: 'list-and-detail' },
}, async t => {
  await upright(t);
  await t.app.nav.reset({ page: 'list-and-detail' });
  const whole = await room(t);
  const device = androidDevice(t);
  for (const how of ['go', 'reset'] as const) {
    await t.app.nav.reset({ page: 'todo' });
    const { view } = t.app;
    await view.tap(view.testId('todo-input'));
    await expect.poll(() => device.keyboardIsUp(), { timeout: 10_000, message: 'the keyboard is up' }).toBe(true);
    await t.app.nav[how]({ page: 'list-and-detail' });
    await expect.poll(() => room(t), { timeout: 5_000, message: `the page has its room after ${how}` }).toEqual(whole);
  }
});

test('larger system text leaves the app in front there, with its page and what was typed, and another can be opened', {
  id: 'TABLET-TEXT-SIZE-001', start: { page: 'home' },
}, async t => {
  const device = androidDevice(t);
  const apps = t.automation.lxapps;
  const front = async () => (await apps.current()).appId;
  t.defer(async () => {
    await device.textSize('restore');
    await apps.open({ appId: SHOWCASE_APP_ID });
  });
  await apps.open({ appId: CONFORMANCE_APP_ID });
  await expect.poll(front).toBe(CONFORMANCE_APP_ID);
  await apps.open({ appId: SHOWCASE_APP_ID });
  await t.app.nav.reset({ page: 'todo' });
  await t.app.view.testId('todo-input').fill('Not yet added');
  const small = await t.app.view.testId('todo-input').boundingBox();
  await device.textSize(1.3);
  await expect.poll(async () => (await t.app.view.testId('todo-input').boundingBox()).height, { timeout: 15_000, message: 'the text is larger' }).toBeGreaterThan(small.height);
  expect(await front()).toBe(SHOWCASE_APP_ID);
  await expect(t.app.view.testId('todo-input')).toHaveValue('Not yet added');
  for (const appId of [CONFORMANCE_APP_ID, SHOWCASE_APP_ID]) {
    await apps.open({ appId });
    await expect.poll(front, { timeout: 15_000 }).toBe(appId);
  }
});
