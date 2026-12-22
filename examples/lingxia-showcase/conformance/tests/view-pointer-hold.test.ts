import { expect, test } from '@lingxia/test';
import { openDemo } from './open-demo';

// `pointerHold` and `pointerAxis="none"` on the View lab's hold demo. Hold timing, the haptic and
// the feel are checked by hand with a real finger: automation enters touches at the view.
const os = (t: { app: { logic: { eval<T>(fn: (scope: { lx: any }) => T): Promise<T> } } }) =>
  t.app.logic.eval(({ lx }) => String(lx.host.info.os || '').toLowerCase());
const desktop = (name: string) => name === 'macos' || name === 'windows';
const centre = (box: { x: number; y: number; width: number; height: number }): [number, number] =>
  [box.x + box.width / 2, box.y + box.height / 2];
// Past every platform's long-press time.
const HOLD_MS = 900;

test('a held button hears hold, and its release is no click', {
  id: 'POINTER-HOLD-001', covers: ['view:pointer'], start: openDemo('hold'),
}, async (t) => {
  const view = t.app.view;
  const button = view.testId('lab-hold-button');
  const state = view.testId('lab-hold-state');
  await button.scrollIntoView();
  const finger = await view.touch(centre(await button.boundingBox()), { press: true });
  await finger.hold(HOLD_MS);
  await expect(state).toHaveAttribute('data-state', /held=true clicks=0 .*last=hold/);
  await finger.up();
  await expect(state).toHaveAttribute('data-state', /held=false clicks=0 .*last=up/);
  // A press-once click still toggles.
  await button.click();
  await expect(state).toHaveAttribute('data-state', /clicks=1 /);
});

test('a held page of a pager keeps the finger: sliding it does not page', {
  id: 'POINTER-HOLD-002', covers: ['view:pointer', 'view:scroll'], start: openDemo('hold'),
}, async (t) => {
  if (desktop(await os(t))) t.skip('needs a touch screen');
  const view = t.app.view;
  const pager = view.testId('lab-hold-pager');
  const state = view.testId('lab-hold-state');
  await pager.scrollIntoView();
  const box = await pager.boundingBox();
  const [x, y] = centre(box);
  const finger = await view.touch([x + box.width / 4, y], { press: true });
  await finger.hold(HOLD_MS);
  await expect(state).toHaveAttribute('data-state', /held=true .*page=0 last=hold/);
  await finger.moveTo([x - box.width / 4, y], { durationMs: 300 });
  await finger.up();
  await expect(state).toHaveAttribute('data-state', /held=false .*page=0 last=up/);
});

test('a page that keeps no axis still pages on a swipe and hears cancel', {
  id: 'POINTER-AXIS-NONE-001', covers: ['view:pointer', 'view:scroll'], start: openDemo('hold'),
}, async (t) => {
  if (desktop(await os(t))) t.skip('needs a touch screen');
  const view = t.app.view;
  const pager = view.testId('lab-hold-pager');
  const state = view.testId('lab-hold-state');
  await pager.scrollIntoView();
  const box = await pager.boundingBox();
  const y = box.y + box.height / 2;
  await view.swipe({ from: [box.x + box.width - 24, y], to: [box.x + 24, y], durationMs: 300 });
  await expect(state).toHaveAttribute('data-state', /held=false .*page=1 last=cancel/);
});
