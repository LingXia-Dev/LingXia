import { expect, test } from '@lingxia/test';
import { openDemo } from './open-demo';

// Several pointers, pinch and wheel on the View lab's pointer page. The real touch path of iOS
// and the trackpad of a Mac or an iPad are checked by hand: automation enters them at the view.
const os = (t: { app: { logic: { eval<T>(fn: (scope: { lx: any }) => T): Promise<T> } } }) =>
  t.app.logic.eval(({ lx }) => String(lx.host.info.os || '').toLowerCase());
const desktop = (name: string) => name === 'macos' || name === 'windows';
// The zoom, to `digits` places.
const zoomOf = (state: string | null, digits = 1) =>
  Number(Number(/zoom=([\d.]+)/.exec(state ?? '')?.[1] ?? NaN).toFixed(digits));
const centre = (box: { x: number; y: number; width: number; height: number }): [number, number] =>
  [box.x + box.width / 2, box.y + box.height / 2];

test('a pinch zooms the stage by the scale it was asked for', {
  id: 'POINTER-PINCH-001', covers: ['view:pinch'], start: openDemo('pinch'),
}, async (t) => {
  const view = t.app.view;
  const state = view.testId('lab-pinch-state');
  await view.pinch(view.testId('lab-pinch-stage'), { scale: 2, durationMs: 400 });
  await expect.poll(async () => zoomOf(await state.getAttribute('data-state'))).toBe(2);
  // The last finger lifts without moving, so the pinch's end is the last thing heard.
  await expect(state).toHaveAttribute('data-state', /last=end /);
  await view.pinch(view.testId('lab-pinch-stage'), { scale: 0.5, durationMs: 400 });
  await expect.poll(async () => zoomOf(await state.getAttribute('data-state'))).toBe(1);
});

test('staggered fingers still pinch: the first lands 60 ms early and drifts 12 points', {
  id: 'POINTER-PINCH-002', covers: ['view:pinch'], start: openDemo('pinch'),
}, async (t) => {
  if (desktop(await os(t))) t.skip('needs a touch screen');
  const view = t.app.view;
  const stage = view.testId('lab-pinch-stage');
  await stage.scrollIntoView();
  const [x, y] = centre(await stage.boundingBox());
  const first = await view.touch([x - 30, y], { press: true });
  await first.moveTo([x - 30, y - 12], { durationMs: 60 });
  const second = await view.touch([x + 30, y], { press: true });
  await Promise.all([
    first.moveTo([x - 70, y - 12], { durationMs: 300 }),
    second.moveTo([x + 70, y], { durationMs: 300 }),
  ]);
  await second.up();
  await first.up();
  const state = view.testId('lab-pinch-state');
  await expect.poll(async () => zoomOf(await state.getAttribute('data-state'))).toBeGreaterThan(1.5);
});

test('the finger left from a pinch reports on its own', {
  id: 'POINTER-PINCH-003', covers: ['view:pinch', 'view:pointer'], start: openDemo('pinch'),
}, async (t) => {
  if (desktop(await os(t))) t.skip('needs a touch screen');
  const view = t.app.view;
  const stage = view.testId('lab-pinch-stage');
  await stage.scrollIntoView();
  const [x, y] = centre(await stage.boundingBox());
  const a = await view.touch([x - 20, y], { press: true });
  const b = await view.touch([x + 20, y], { press: true });
  await Promise.all([a.moveTo([x - 50, y], { durationMs: 200 }), b.moveTo([x + 50, y], { durationMs: 200 })]);
  await b.up();
  // The finger left reports only once it moves on its own.
  await expect(view.testId('lab-pinch-state')).toHaveAttribute('data-state', /last=end /);
  await a.moveTo([x - 50, y + 30], { durationMs: 200 });
  await expect(view.testId('lab-pinch-state')).toHaveAttribute('data-state', /last=pointer (down|move)/);
  await a.up();
  await expect(view.testId('lab-pinch-state')).toHaveAttribute('data-state', /last=pointer up/);
});

test('two fingers held on the pads are two pointers', {
  id: 'POINTER-MULTI-001', covers: ['view:pointer'], start: openDemo('pads'),
}, async (t) => {
  if (desktop(await os(t))) t.skip('needs a touch screen');
  const view = t.app.view;
  const pads = view.testId('lab-pads');
  await pads.scrollIntoView();
  const box = await pads.boundingBox();
  const y = box.y + box.height / 2;
  const left = await view.touch([box.x + box.width / 4, y], { press: true });
  const right = await view.touch([box.x + box.width * 3 / 4, y], { press: true });
  await expect(view.testId('lab-pads-state')).toHaveAttribute('data-state', 'held=0,1');
  await left.up();
  await expect(view.testId('lab-pads-state')).toHaveAttribute('data-state', 'held=1');
  await right.up();
  await expect(view.testId('lab-pads-state')).toHaveAttribute('data-state', 'held=none');
});

test('a second finger during a page scroll leaves the scroll running', {
  id: 'POINTER-MULTI-002', covers: ['view:pointer', 'view:scroll'], start: openDemo('pads'),
}, async (t) => {
  if (desktop(await os(t))) t.skip('needs a touch screen');
  const view = t.app.view;
  const title = view.testId('lab-pads-state');
  await title.scrollIntoView();
  const before = (await title.boundingBox()).y;
  const [x, y] = centre(await title.boundingBox());
  const finger = await view.touch([x, y], { press: true });
  await finger.moveTo([x, y - 60], { durationMs: 200 });
  // It lands on the pads, which follow every finger, but a running scroll leaves it ignored.
  const stray = await view.touch([x + 60, y - 140], { press: true });
  await finger.moveTo([x, y - 160], { durationMs: 200 });
  await stray.up();
  await finger.up();
  expect((await title.boundingBox()).y).toBeLessThan(before - 80);
});

test('the wheel box takes the wheel and ends after the last notch', {
  id: 'POINTER-WHEEL-001', covers: ['view:wheel'], start: openDemo('wheel'),
}, async (t) => {
  const view = t.app.view;
  const state = view.testId('lab-wheel-state');
  await view.wheel(view.testId('lab-wheel-box'), { deltaY: 96 });
  await expect(state).toHaveAttribute('data-state', 'moved=96 last=end');
});

test('Ctrl + wheel zooms the stage in when rolled away from the user', {
  id: 'POINTER-WHEEL-002', covers: ['view:pinch', 'view:wheel'], start: openDemo('pinch'),
}, async (t) => {
  if (!desktop(await os(t))) t.skip('needs a mouse');
  const view = t.app.view;
  const state = view.testId('lab-pinch-state');
  await view.wheel(view.testId('lab-pinch-stage'), { deltaY: -48, ctrlKey: true });
  await expect.poll(async () => zoomOf(await state.getAttribute('data-state'), 2)).toBe(1.2);
  await expect(state).toHaveAttribute('data-state', /last=end mouse/);
});

test('keys and screen-reader actions zoom the stage', {
  id: 'POINTER-PINCH-A11Y-001', covers: ['view:pinch', 'view:a11y'], start: openDemo('pinch'),
}, async (t) => {
  const view = t.app.view;
  const stage = view.getByRole('group', { name: 'Photo' });
  const state = view.testId('lab-pinch-state');
  await stage.performAction('zoomin');
  await expect.poll(async () => zoomOf(await state.getAttribute('data-state'), 2)).toBe(1.2);
  await stage.performAction('zoomout');
  await expect.poll(async () => zoomOf(await state.getAttribute('data-state'), 2)).toBe(1);
  await stage.press('+');
  await expect(state).toHaveAttribute('data-state', /zoom=1\.20 last=end keyboard/);
});
