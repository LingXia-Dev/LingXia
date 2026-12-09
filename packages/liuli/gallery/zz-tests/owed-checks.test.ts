import { expect, test } from '@lingxia/test';
import { reveal } from './finger.js';

test('button with to: Enter follows the link, Space does not', { id: 'BUTTON-TO-KEYS-001', start: { page: 'button' }, timeout: 60_000 }, async (t) => {
  const view = t.app.view;
  const link = view.testId('to-settings');
  await reveal(view, link);
  await expect(view.getByRole('link', { name: 'Open settings' })).toBeVisible();
  // A link takes Enter only: Space finds nothing to do, and the press says so.
  const spaced = await link.press('Space').then(() => 'handled', (error: unknown) => String(error));
  expect(spaced).toContain('had no effect');
  expect((await t.app.nav.current()).name).toBe('button');
  await link.press('Enter');
  await expect.poll(async () => (await t.app.nav.current()).name).toBe('settings');
});

test('tour: Escape closes the callout, a manual popover that takes close requests', { id: 'TOUR-ESCAPE-001', start: { page: 'tour' }, timeout: 60_000 }, async (t) => {
  const view = t.app.view;
  await view.testId('tour-start').click();
  const next = view.getByRole('button', { name: 'Next' });
  await expect(next).toBeVisible();
  await next.press('Escape');
  await expect(next).toHaveCount(0);
});

test('checkbox info: the info button sits beside the box, light and dark', { id: 'CHECKBOX-INFO-001', start: { page: 'checkbox' }, timeout: 60_000 }, async (t) => {
  const view = t.app.view;
  const sync = view.testId('sync');
  await reveal(view, sync);
  const info = view.getByRole('button', { name: 'About mobile data' });
  await expect(info).toBeVisible();
  const [box, button] = [await sync.boundingBox(), await info.boundingBox()];
  // A lone label is centered in the checkbox, and the info button with it.
  expect(Math.abs((box.y + box.height / 2) - (button.y + button.height / 2))).toBeLessThan(1);
  await expect(view.getByRole('button', { name: 'About originals' })).toBeVisible();
  for (const theme of ['light', 'dark'] as const) {
    await view.environment({ appearance: theme, still: true });
    await expect(view.testId(`page-appearance-${theme}`)).toBeAttached();
    await t.attach(`checkbox-info-${theme}.png`, await view.screenshot());
  }
});

test('video bar: an unreachable source says so and offers Retry, light and dark', { id: 'VIDEO-RETRY-001', start: { page: 'video-player' }, timeout: 90_000 }, async (t) => {
  const view = t.app.view;
  // The source fails as it loads, before any play.
  await reveal(view, view.testId('unreachable'));
  const retry = view.testId('unreachable-controls-retry');
  await expect(retry).toBeVisible({ timeout: 30_000 });
  await reveal(view, retry);
  for (const theme of ['light', 'dark'] as const) {
    await view.environment({ appearance: theme, still: true });
    await expect(view.testId(`page-appearance-${theme}`)).toBeAttached();
    await t.attach(`video-retry-${theme}.png`, await view.screenshot());
  }
});

test('TEXT-SCALE-CAP-001 | a video time code grows with system text only to 1.3x', { start: { page: 'video-player' }, timeout: 90_000 }, async (t) => {
  const view = t.app.view;
  const time = view.testId('unreachable-controls-time');
  await reveal(view, view.testId('unreachable'));
  await view.environment({ textScale: 1, still: true });
  await view.settled();
  const plain = await time.boundingBox();
  await view.environment({ textScale: 2, still: true });
  await view.settled();
  const large = await time.boundingBox();
  expect(large.height / plain.height).toBeLessThan(1.4);
  await t.attach('video-time-200.png', await view.screenshot());
});
