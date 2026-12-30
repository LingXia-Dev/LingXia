import { expect, test } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { decodePng } from '../../png.js';

const platform = globalThis.__LINGXIA_AUTOMATION_HOST__?.control?.platform?.toLowerCase();

test('the docked glass sidebar leaves no dark seam across the page margins', {
  id: 'MACOS-SIDEBAR-GLASS-001', app: SHOWCASE_APP_ID, start: { page: 'home' },
  skip: platform && platform !== 'macos' ? 'macOS only' : undefined,
}, async t => {
  const pref = await t.app.logic.eval(({ lx }) => lx.control.preferences.appearance.get());
  t.defer(() => t.app.logic.eval(({ lx }, look) => lx.control.preferences.appearance.set(look), pref));
  await t.app.logic.eval(({ lx }) => lx.control.preferences.appearance.set('light'));
  await t.waitFor(() => t.app.logic.eval(({ lx }) => lx.app.appearance.get()), { until: look => look === 'light' });
  const window = await t.app.chrome.viewport();
  const page = await t.app.view.viewport();
  // The card keeps six points of padding on the other three sides. The remaining
  // width includes the dock and up to two points of inner viewport inset.
  const dock = window.width - page.width - 6;
  expect(dock, 'the sidebar must be on screen').toBeGreaterThan(40);
  const shot = await t.automation.lxapps.screenshot();
  const scale = shot.width / window.width;
  const { at, height } = await decodePng(shot.base64);
  const light = (x: number, y: number) => {
    const [r, g, b] = at(x, y);
    return (r + g + b) / 3;
  };
  // Compare only with the shell side of the boundary. Tinted glass on the left
  // can itself be darker than the rim. Both gutters must show the same defect.
  const edge = Math.round(dock * scale);
  const radius = Math.ceil(2 * scale);
  const inset = Math.round(3 * scale);
  let contrast = 0;
  for (let x = edge - radius; x <= edge + radius; x++) {
    const trough = (y: number) => light(edge + 2 * radius, y) - light(x, y);
    contrast = Math.max(contrast, Math.min(trough(inset), trough(height - 1 - inset)));
  }
  if (contrast > 30) await t.attach('sidebar.png', { mimeType: 'image/png', base64: shot.base64 });
  expect(contrast, 'glass darkens the shell above and below the card').toBeLessThanOrEqual(30);
});
