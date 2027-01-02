import { expect, test } from '@lingxia/test';
import { surface } from './harmony-screen';
import { openUnderTabs } from './open-demo';
import { harmonyDevice, type HarmonyNode } from '@lingxia/test/showcase/helpers/harmony-device.js';

const centre = ({ bounds: [l, t, r, b] }: HarmonyNode): [number, number] => [Math.round((l + r) / 2), Math.round((t + b) / 2)];
const sum = (rgb: number[]) => rgb[0] + rgb[1] + rgb[2];

test.configure({ requires: { args: ['harmonyDevice'] } });

// Around a GPU page the nav bar takes the page palette's surface colour, which a card on the page
// also uses, in either scheme; the page config names no colour, so its defaults would differ in dark.
test('the nav bar takes the GPU page palette in light and in dark', {
  id: 'CHROME-NAV-PALETTE-001', covers: ['lx.control.preferences.appearance.set'],
  reason: 'reads the composited screen through the Harmony device fixture',
  start: openUnderTabs('dialog'),
}, async (t) => {
  const app = t.app;
  const device = harmonyDevice(t);
  const previous = await app.logic.eval(({ lx }) => lx.control.preferences.appearance.get() ?? null);
  if (previous === null) t.skip('only the Control app sets the appearance');
  // The View tab titles its bar after the group it shows.
  const shown = (await app.info()).navigationBar?.title ?? '';
  const colours = async () => {
    const { layout, left, top, scale } = await surface(t);
    const title = layout.filter(node => node.text === shown).sort((a, b) => a.bounds[1] - b.bounds[1])[0];
    if (!title) throw new Error('no nav title on screen');
    const card = await app.view.testId('lab-dialog-demo').boundingBox();
    // The status text can span the row. Sample inside the card's trailing padding.
    const [nav, own] = await device.pixels([
      [Math.round(left + (card.x + card.width / 4) * scale), centre(title)[1]],
      [Math.round(left + (card.x + card.width - 9) * scale), Math.round(top + (card.y + card.height / 2) * scale)],
    ]);
    return { nav, surface: own };
  };
  try {
    for (const scheme of ['dark', 'light'] as const) {
      await app.logic.eval(async ({ lx }, scheme) => { await lx.control.preferences.appearance.set(scheme); }, scheme);
      let last = { nav: [0, 0, 0], surface: [0, 0, 0] };
      await expect.poll(async () => {
        last = await colours();
        return (scheme === 'dark') === (sum(last.surface) < 200) && last.nav.every((v, i) => Math.abs(v - last.surface[i]) <= 6)
          ? 'match' : `nav ${last.nav} surface ${last.surface}`;
      }, { timeout: 10_000, message: `in ${scheme} the nav bar is the page's surface colour` }).toBe('match');
    }
  } finally {
    if (previous !== null) await app.logic.eval(async ({ lx }, previous) => { await lx.control.preferences.appearance.set(previous); }, previous);
  }
});
