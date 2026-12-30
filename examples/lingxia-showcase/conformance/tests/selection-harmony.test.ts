import { expect, test, type Fixture } from '@lingxia/test';
import { settledBox, surface } from './harmony-screen';
import { reveal } from './pixels';
import { openDemo } from './open-demo';
import { harmonyDevice, type HarmonyNode } from '@lingxia/test/showcase/helpers/harmony-device.js';

test.configure({ requires: { args: ['harmonyDevice'] } });

const centre = ({ bounds: [l, t, r, b] }: HarmonyNode): [number, number] => [Math.round((l + r) / 2), Math.round((t + b) / 2)];
const sum = (rgb: number[]) => rgb[0] + rgb[1] + rgb[2];

/** The topmost layout node whose text is one of `labels`, waiting up to `timeout` for one. */
async function waitForText(t: Fixture, labels: string[], timeout = 3000): Promise<HarmonyNode> {
  const device = harmonyDevice(t);
  for (const end = Date.now() + timeout; ;) {
    // Pages below the current one stay in the layout; the current page comes last.
    const found = (await device.nodes()).filter(node => labels.includes(node.text)).pop();
    if (found) return found;
    if (Date.now() > end) throw new Error(`none of ${labels.join(', ')} on screen`);
    await new Promise<void>(resolve => setTimeout(() => resolve(), 200));
  }
}

// The host draws the selection chrome a GPU surface cannot: handles and the floating menu, whose
// actions the core runs. Driven by a real finger, read from the ArkUI layout.
test('a long press selects a word, and the host menu selects the whole page and copies it', {
  id: 'SELECT-HARMONY-001', covers: ['view:text'],
  reason: 'long-presses through the Harmony device fixture and reads the host menu from the layout',
  start: openDemo('selecting'),
}, async (t) => {
  const view = t.app.view;
  const device = harmonyDevice(t);
  const text = view.testId('lab-select-text');
  const page = await surface(t);
  await text.scrollIntoView();
  // The handles after Select All must fit below the selected word.
  await reveal(t, text, 0.6);
  const box = await settledBox(t, text);
  // The first word, "Long".
  await device.longClick(Math.round(page.left + (box.x + 12) * page.scale), Math.round(page.top + (box.y + 10) * page.scale));
  const all = await waitForText(t, ['Select All', '全选']);
  // Knobs hang just below the selected lines; other circles (the tab bar's) sit elsewhere.
  const knobs = async () => (await device.nodes()).filter(node => node.type === 'Circle'
    && centre(node)[1] > page.top + box.y * page.scale && centre(node)[1] < page.top + (box.y + box.height + 30) * page.scale);
  const word = await knobs();
  expect(word.length, 'both ends of the word carry a handle').toBe(2);
  expect(centre(word[1])[1], 'one word stays on one line').toBe(centre(word[0])[1]);
  await device.click(...centre(all));
  // Select All takes the page, not this text: its root is the page outside every panel. The
  // word's handles leave the sentence, and the end lands on a selectable text below it.
  const wordLine = centre(word[0])[1];
  const below = page.top + (box.y + box.height) * page.scale;
  await expect.poll(async () => {
    const ends = (await device.nodes()).filter(node => node.type === 'Circle').map(node => centre(node)[1]);
    return { onWord: ends.includes(wordLine), pastSentence: ends.some(y => y > below) };
  }, { timeout: 8000 }).toEqual({ onWord: false, pastSentence: true });
  // Reading the pasteboard back needs an ACL permission apps do not get; the menu closing is
  // the host's evidence that the core ran the copy. Pages left below this one keep their own
  // menus in the layout, so count rather than look for none.
  const copies = async () => (await device.nodes()).filter(node => ['Copy', '复制'].includes(node.text)).length;
  const open = await copies();
  await device.click(...centre(await waitForText(t, ['Copy', '复制'])));
  await expect.poll(copies, { timeout: 8000 }).toBe(open - 1);
});

// Press feedback is host chrome over the surface: while a finger rests on a control, its box darkens.
test('a finger held on a control shows the press overlay until it lifts', {
  id: 'PRESS-HARMONY-001', covers: ['view:button'],
  reason: 'holds a finger through the Harmony device fixture and reads composited pixels',
  start: openDemo('jump'),
}, async (t) => {
  const view = t.app.view;
  const device = harmonyDevice(t);
  // A button whose click changes nothing here, so the pixels can settle back.
  const chip = view.testId('lab-reveal-first');
  await chip.click();
  const page = await surface(t);
  const box = await chip.boundingBox();
  // Inside the chip's fill, clear of its label.
  const point: [number, number] = [Math.round(page.left + (box.x + 6) * page.scale), Math.round(page.top + (box.y + box.height / 2) * page.scale)];
  const [before] = await device.pixels([point]);
  const [during] = await device.heldPixels(...point, [point]);
  await new Promise<void>(resolve => setTimeout(() => resolve(), 500));
  const [after] = await device.pixels([point]);
  expect(Math.abs(sum(during) - sum(before)), `pressed differs: ${before} -> ${during}`).toBeGreaterThan(15);
  expect(Math.abs(sum(after) - sum(before)), `released restores: ${before} -> ${after}`).toBeLessThan(10);
});
