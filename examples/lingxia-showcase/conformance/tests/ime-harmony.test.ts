import { expect, test } from '@lingxia/test';
import { settledBox, surface, typeLetter } from './harmony-screen';
import { harmonyDevice } from '@lingxia/test/showcase/helpers/harmony-device.js';

test.configure({ requires: { args: ['harmonyDevice'] } });

// Typed text keeps reaching a text field after a numeric one held the input method: each
// focus attaches afresh with that field's keyboard, through real taps on the system keyboard.
// Injected key events bypass the keyboard's editor binding, so a finger taps the letter keys.
test('a text field after a numeric one still takes typed letters', {
  id: 'IME-HARMONY-001', covers: ['view:input'],
  reason: 'taps the Huawei system keyboard through the Harmony device fixture',
  start: { page: 'view-input' }, timeout: 60_000,
}, async (t) => {
  const view = t.app.view;
  const device = harmonyDevice(t);
  const screen = await surface(t);
  const { left, top, scale } = screen;
  const page = view.testId('view-group-input');
  const scroll = view.testId('page-scroll');
  const keyboardHeight = async () => Number(await page.getAttribute('data-keyboard'));
  const band = async () => {
    const area = await view.viewport();
    const content = (await t.app.metrics()).contentArea?.area;
    if (!content) throw new Error('no unobscured page area');
    const keyboard = await keyboardHeight();
    const bottom = Math.min(content.top + content.height, area.top + area.height - keyboard);
    return { top: content.top, bottom, keyboard };
  };
  const tap = async (testId: string) => {
    const target = view.testId(testId);
    await target.scrollIntoView();
    let box = await settledBox(t, target);
    let shown = await band();
    // A fling can carry the field right across the short gap between the title and keyboard.
    // Scroll the page by the measured distance, leaving the current editor attached.
    // Leave room for the keyboard to rise on the first tap.
    const aim = shown.top + (shown.bottom - shown.top) * (shown.keyboard ? 0.5 : 0.25);
    const deltaY = box.y + box.height / 2 - aim;
    if (Math.abs(deltaY) > box.height / 2) {
      const region = await scroll.boundingBox();
      await view.wheel(scroll, { at: [28, aim - region.y], deltaY });
      box = await settledBox(t, target);
      shown = await band();
    }
    expect(box.y).toBeGreaterThanOrEqual(shown.top);
    expect(box.y + box.height).toBeLessThanOrEqual(shown.bottom);
    await expect(target).toBeInViewport();
    await device.click(Math.round(left + (box.x + box.width / 2) * scale),
      Math.round(top + (box.y + box.height / 2) * scale));
    await expect(target).toBeFocused();
    await expect.poll(keyboardHeight).toBeGreaterThan(0);
  };
  const name = view.testId('lab-input-name');
  // Q, W and E: the first three keys of the top letter row, which spans the screen in ten keys.
  let typed = '';
  for (const [letter, column] of [['q', 0], ['w', 1], ['e', 2]] as const) {
    await tap('lab-key-numeric');
    await tap('lab-input-name');
    typed += letter;
    // The keyboard capitalises the start of a field.
    const value = new RegExp(`^${typed}$`, 'i');
    await typeLetter(t, column, await keyboardHeight(), async () => value.test(await name.inputValue()));
    await expect(name).toHaveValue(value);
  }
});
