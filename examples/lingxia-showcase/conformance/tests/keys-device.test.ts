import { expect, test, type Fixture } from '@lingxia/test';
import { openDemo, rootOf } from './open-demo';
import { harmonyDevice } from '@lingxia/test/showcase/helpers/harmony-device.js';

test.configure({ requires: { args: ['harmonyDevice'] } });

// The same menu walk as the automation-driven menu spec, but with key presses through the
// system's input path, so it checks that hardware keys reach the page at all.
test('hardware keys move a menu focus and choose an item', {
  id: 'KEY-HARMONY-001', covers: ['view:popover', 'view:a11y'],
  reason: 'presses keys through the Harmony device fixture',
  start: openDemo('more'),
}, async (t) => {
  const view = t.app.view;
  const device = harmonyDevice(t);
  // A finger on the page gives it ArkUI focus, which keys need; automation clicks do not move it.
  const surface = (await device.nodes()).filter(node => node.type === 'XComponent')
    .reduce((a, b) => ((b.bounds[2] - b.bounds[0]) * (b.bounds[3] - b.bounds[1]) > (a.bounds[2] - a.bounds[0]) * (a.bounds[3] - a.bounds[1]) ? b : a));
  const scale = (surface.bounds[2] - surface.bounds[0]) / (await view.viewport()).width;
  // The layout dump clips the surface under the status bar; the page draws from its bottom edge up.
  const top = surface.bounds[3] - (await view.viewport()).height * scale;
  const last = await view.testId('lab-more-last').boundingBox();
  await device.click(Math.round(surface.bounds[0] + (last.x + last.width / 2) * scale),
    Math.round(top + (last.y + last.height / 2) * scale));
  // Keyboard only from here: Tab to the menu button; Enter opens the menu on its first item.
  const more = view.testId('lab-overlay-more');
  const tabTo = async (target: typeof more, what: string) => {
    for (let tab = 0; ; tab++) {
      if (tab === 30) throw new Error(`Tab never reached ${what}`);
      await device.key('tab');
      try { await expect(target).toBeFocused({ timeout: 400 }); return; } catch { /* not yet */ }
    }
  };
  await tabTo(more, 'the menu button');
  await device.key('enter');
  const item = (name: string) => view.getByRole('menuitem', { name });
  await expect(item('Rename')).toBeFocused();
  await device.key('end');
  await expect(item('Delete')).toBeFocused();
  await device.key('down');
  await expect(item('Rename')).toBeFocused();
  await device.key('s');
  await expect(item('Share')).toBeFocused();
  await device.key('home');
  await expect(item('Rename')).toBeFocused();
  await device.key('enter');
  await expect(view.testId('lab-more-last')).toHaveAttribute('data-state', 'last=Rename');
  await expect(more).toBeFocused();
});

test('a focused editor scrolled off screen keeps focus and the keyboard, and typing brings it back', {
  id: 'KEY-HARMONY-002', covers: ['view:textarea'],
  reason: 'taps the Huawei system keyboard through the Harmony device fixture',
  start: openDemo('controls'),
}, async (t) => {
  const view = t.app.view;
  const device = harmonyDevice(t);
  const notes = view.testId('lab-controls-notes');
  await notes.fill('');
  const surface = (await device.nodes()).filter(node => node.type === 'XComponent')
    .reduce((a, b) => ((b.bounds[2] - b.bounds[0]) * (b.bounds[3] - b.bounds[1]) > (a.bounds[2] - a.bounds[0]) * (a.bounds[3] - a.bounds[1]) ? b : a));
  const scale = (surface.bounds[2] - surface.bounds[0]) / (await view.viewport()).width;
  // The layout dump clips the surface under the status bar; the page draws from its bottom edge up.
  const top = surface.bounds[3] - (await view.viewport()).height * scale;
  const screen = (x: number, y: number) => [Math.round(surface.bounds[0] + x * scale), Math.round(top + y * scale)] as const;
  // A finger brings the editor on screen, then a tap focuses it and raises the keyboard.
  const area = await view.viewport();
  for (let swipe = 0; swipe < 6; swipe++) {
    const at = await notes.boundingBox();
    if (at.y + at.height <= area.top + area.height - 40) break;
    const [x, y1] = screen(area.left + area.width / 2, area.top + area.height - 40);
    const [, y2] = screen(0, area.top + area.height / 2);
    await device.swipe({ x1: x, y1, x2: x, y2, velocity: 600 });
  }
  const box = await notes.boundingBox();
  await device.click(...screen(box.x + box.width / 2, box.y + box.height / 2));
  await expect(notes).toBeFocused();
  const page = view.testId(rootOf('controls'));
  await expect.poll(async () => Number(await page.getAttribute('data-keyboard'))).toBeGreaterThan(0);
  // Finger swipes up until the editor leaves the top of the screen.
  for (let swipe = 0; swipe < 6; swipe++) {
    const at = await notes.boundingBox().catch(() => null);
    if (!at || at.y + at.height <= area.top) break;
    const [x, y1] = screen(area.left + area.width / 2, area.top + Math.min(area.height - 40, 400));
    const [, y2] = screen(0, area.top + 40);
    await device.swipe({ x1: x, y1, x2: x, y2, velocity: 1500 });
  }
  await expect(notes).not.toBeInViewport();
  await expect(notes).toBeFocused();
  expect(Number(await page.getAttribute('data-keyboard'))).toBeGreaterThan(0);
  // Injected key events bypass the system keyboard's editor binding, so a finger taps its Q key
  // (left end of the top letter row on the Huawei keyboard). In pinyin mode the tap only starts a
  // composition, so the keyboard must be in Latin mode.
  const keyboard = Number(await page.getAttribute('data-keyboard'));
  const bottom = Math.max(...(await device.nodes()).map(node => node.bounds[3]));
  await device.click(Math.round(surface.bounds[0] + (surface.bounds[2] - surface.bounds[0]) * 0.06), Math.round(bottom - keyboard * scale * 0.75));
  await expect(view.testId('lab-controls-values')).toHaveAttribute('data-state', /notes=1$/);
  await expect(notes).toBeInViewport({ timeout: 3_000 });
});

/** No control on the page holds keyboard focus, once a focus the system moved has had time to land. */
async function expectNothingFocused(view: Fixture['app']['view']) {
  await new Promise<void>(resolve => setTimeout(() => resolve(), 800));
  for (const tag of ['button', 'a', 'input']) {
    const controls = view.css(tag);
    const count = Math.min(await controls.count(), 24);
    for (let i = 0; i < count; i++) await expect(controls.nth(i), `${tag} ${i} after a touch`).not.toBeFocused();
  }
}

// A finger focuses the page's node in ArkUI, as a key does; only the key may show a ring.
test('a finger on the page leaves no control focused, and Tab then focuses one', {
  id: 'FOCUS-HARMONY-001', covers: ['view:a11y'],
  reason: 'touches and presses Tab through the Harmony device fixture',
  start: openDemo('more'),
}, async (t) => {
  const view = t.app.view;
  const device = harmonyDevice(t);
  const surface = (await device.nodes()).filter(node => node.type === 'XComponent')
    .reduce((a, b) => ((b.bounds[2] - b.bounds[0]) * (b.bounds[3] - b.bounds[1]) > (a.bounds[2] - a.bounds[0]) * (a.bounds[3] - a.bounds[1]) ? b : a));
  const scale = (surface.bounds[2] - surface.bounds[0]) / (await view.viewport()).width;
  // The layout dump clips the surface under the status bar; the page draws from its bottom edge up.
  const top = surface.bounds[3] - (await view.viewport()).height * scale;
  const last = await view.testId('lab-more-last').boundingBox();
  await device.click(Math.round(surface.bounds[0] + (last.x + last.width / 2) * scale),
    Math.round(top + (last.y + last.height / 2) * scale));
  await expectNothingFocused(view);
  const more = view.testId('lab-overlay-more');
  for (let tab = 0; ; tab++) {
    if (tab === 30) throw new Error('Tab never reached the menu button');
    await device.key('tab');
    try { await expect(more).toBeFocused({ timeout: 400 }); break; } catch { /* not yet */ }
  }
});

test('a finger on a tab shows its page with no control focused', {
  id: 'FOCUS-HARMONY-002', covers: ['view:a11y'],
  reason: 'taps the host tab bar through the Harmony device fixture',
  start: { page: 'home' },
}, async (t) => {
  const device = harmonyDevice(t);
  // The tab label is the lowest node with this text.
  const tab = (await device.nodes()).filter(node => ['View Lab', '实验室'].includes(node.text))
    .sort((a, b) => b.bounds[1] - a.bounds[1])[0];
  if (!tab) throw new Error('no View Lab tab on screen');
  await device.click(Math.round((tab.bounds[0] + tab.bounds[2]) / 2), Math.round((tab.bounds[1] + tab.bounds[3]) / 2));
  const view = t.app.view;
  await expect(view.testId('view-index')).toBeVisible();
  await expectNothingFocused(view);
});
