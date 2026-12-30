import { expect, test } from '@lingxia/test';
import { harmonyDevice } from '@lingxia/test/showcase/helpers/harmony-device.js';
import { waitForCurrentPage } from '@lingxia/test/showcase/helpers/page.js';

test('Harmony releases the landscape request after swiping back to an auto page', {
  id: 'HARMONY-PAGE-ORIENTATION-001', start: { page: 'nav-lab' },
  covers: ['page:orientation=auto', 'page:orientation=landscape'],
  requires: { args: ['harmonyDevice'] }, reason: 'reads the focused Harmony window orientation and swipes the system back edge',
  timeout: 90_000,
}, async t => {
  const { app } = t;
  const device = harmonyDevice(t);
  // The Showcase host declares auto_rotation_restricted. A portrait lock would
  // leave the same viewport shape on an upright phone after going back.
  const autoRotationRestricted = 8;
  const landscape = 2;
  const wide = async () => {
    const { width, height } = await app.view.viewport();
    return width > height;
  };
  await expect(app.view.testId('nav-lab')).toBeVisible();
  await expect.poll(wide).toBe(false);
  await expect.poll(device.requestedOrientation).toBe(autoRotationRestricted);
  await app.nav.go({ page: 'wifi' });
  await waitForCurrentPage(app, 'wifi');
  await expect.poll(wide, { timeout: 20_000 }).toBe(true);
  await expect.poll(device.requestedOrientation).toBe(landscape);
  await expect(app.view.testId('wifi-current')).toBeVisible();
  await t.step('gesture.swipe back', () => device.edgeBack());
  await waitForCurrentPage(app, 'nav-lab');
  await expect.poll(wide, { timeout: 20_000 }).toBe(false);
  await expect.poll(device.requestedOrientation).toBe(autoRotationRestricted);
  await expect(app.view.testId('nav-lab')).toBeVisible();
});
