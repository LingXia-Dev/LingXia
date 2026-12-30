import { expect, test } from '@lingxia/test';
import { hostDesktopWindow, notDesktop } from './only.js';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';

test('resizing the host updates the same window and restores the page viewport', {
  id: 'DESKTOP-WINDOW-BOUNDS', app: SHOWCASE_APP_ID, skip: notDesktop,
  covers: ['DesktopWindow.resize', 'DesktopWindow.moveTo', 'DesktopDriver.windows', 'view:environment'],
  start: { page: 'home' },
}, async t => {
  const desktop = t.automation.desktop;
  const host = await hostDesktopWindow(t.automation);
  if (!host) throw new Error('Showcase host window missing');
  const { id: window, bounds: original } = host;
  const viewport = () => t.app.view.viewport();
  const before = await viewport();
  const width = original.w - Math.round(64 * host.scale);
  const bounds = async () => (await desktop.windows()).find(w => w.id === window)?.bounds;
  try {
    await desktop.window.resize({ window, width, height: original.h });
    await expect.poll(async () => Math.abs((await bounds())!.w - width)).toBeLessThan(2);
    await expect.poll(async () => (await viewport()).width).toBeLessThan(before.width);
  } finally {
    await desktop.window.resize({ window, width: original.w, height: original.h });
    await desktop.window.moveTo({ window, to: [original.x, original.y] });
  }
  await expect.poll(async () => {
    const b = (await bounds())!;
    return Math.max(Math.abs(b.x - original.x), Math.abs(b.y - original.y),
      Math.abs(b.w - original.w), Math.abs(b.h - original.h));
  }).toBeLessThan(2);
  await expect.poll(async () => (await viewport()).width).toBe(before.width);
});
