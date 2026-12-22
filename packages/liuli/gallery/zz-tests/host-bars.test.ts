import { expect, test } from '@lingxia/test';
import { rawAutomation } from '@lingxia/test/runner';
import { decodePng } from './png';

// The navigation bar is a UIKit view over the page: it takes the page's palette, so a dark page
// has a dark bar and status band, whatever the system appearance is.
const sum = (rgb: number[]) => rgb[0] + rgb[1] + rgb[2];

test('the navigation bar and status band take the page palette, light and dark', { start: { page: 'button' } }, async (tc) => {
  const app = tc.app;
  const view = app.view;
  const os = await app.logic.eval(({ lx }) => String(lx.host.info.os || '').toLowerCase());
  if (os !== 'ios') tc.skip('reads the UIKit navigation bar from the iOS window capture');
  for (const theme of ['light', 'dark'] as const) {
    await view.environment({ appearance: theme, still: true });
    await expect(view.testId(`page-appearance-${theme}`)).toBeAttached();
    await new Promise<void>(resolve => setTimeout(resolve, 400));
    const shot = await decodePng((await rawAutomation().lxapps.screenshot()).base64);
    // The page runs under the bars; its top inset is the status band and the bar.
    const { width } = await view.viewport();
    const scale = shot.width / width;
    const top = (await view.testId('safe-area-top').boundingBox()).height - 1;
    expect(top, 'a navigation bar over the page').toBeGreaterThan(44);
    // Across the bar, capsule included, under the title and the glyphs: the bar's foot and the band's top edge.
    const row = (y: number) => Array.from({ length: 24 }, (_, i) =>
      shot.at(Math.round(width * (0.05 + 0.9 * i / 23) * scale), Math.round(y * scale)));
    for (const [what, samples] of [['bar', row(top - 6)], ['status band', row(3)]] as const) {
      const bad = samples.map((rgb, i) => [i, rgb] as const).filter(([, rgb]) => theme === 'dark' ? sum(rgb) > 3 * 90 : sum(rgb) < 3 * 170);
      expect(bad.length, `${theme}: the ${what} is ${theme === 'dark' ? 'lit' : 'dark'} at ${bad.map(([i, rgb]) => `${i}:${rgb}`).join(' ')}`).toBe(0);
    }
    // Through the capsule's middle, at the bar's end: its plate is the bar's, only its glyphs differ.
    const capsule = Array.from({ length: 16 }, (_, i) =>
      shot.at(Math.round(width * (0.72 + 0.24 * i / 15) * scale), Math.round((top - 22) * scale)));
    const lit = capsule.filter(rgb => theme === 'dark' ? sum(rgb) > 3 * 90 : sum(rgb) < 3 * 170);
    expect(lit.length, `${theme}: the capsule's plate is off the palette: ${lit.join(' ')}`).toBeLessThanOrEqual(4);
  }
});
