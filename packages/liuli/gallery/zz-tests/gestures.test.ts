import { expect, test } from '@lingxia/test';
import { drag, pause, reveal, type Box } from './finger.js';

// useGesture and usePanZoom on the Gestures page and in Lightbox. Assertions read semantics and
// data-state, not pixels; the feel of the thresholds and the hold's tick are checked by hand.
const os = (t: { app: { logic: { eval<T>(fn: (scope: { lx: any }) => T): Promise<T> } } }) =>
  t.app.logic.eval(({ lx }) => String(lx.host.info.os || '').toLowerCase());
const desktop = (name: string) => name === 'macos' || name === 'windows';
const center = (box: Box): [number, number] => [box.x + box.width / 2, box.y + box.height / 2];
// Past every platform's long-press time.
const HOLD_MS = 900;

test('a swipe steps the deck and a slow short drag does not; keys and adjust step it too', {
  id: 'GESTURES-SWIPE-001', start: { page: 'gestures' }, timeout: 90_000,
}, async (t) => {
  const view = t.app.view;
  const deck = view.testId('deck');
  const box = await reveal(view, deck);
  const [x, y] = center(box);
  await drag(view, [x + box.width / 3, y], [x - box.width / 3, y], 150);
  await expect(deck).toHaveAttribute('data-state', 'card=2');
  await drag(view, [x, y], [x - 16, y], 600);
  await expect(deck).toHaveAttribute('data-state', 'card=2');
  if (desktop(await os(t))) {
    // A two-finger trackpad swipe steps it once; a swipe up over it still scrolls the page.
    await view.swipe({ from: [x + box.width / 3, y], to: [x - box.width / 3, y], durationMs: 150 });
    await expect(deck).toHaveAttribute('data-state', 'card=3');
    await view.swipe({ from: [x - box.width / 3, y], to: [x + box.width / 3, y], durationMs: 150 });
    await expect(deck).toHaveAttribute('data-state', 'card=2');
    const before = (await deck.boundingBox()).y;
    await view.swipe({ from: [x, y], to: [x, y - 120], durationMs: 200 });
    await expect.poll(async () => (await deck.boundingBox()).y).toBeLessThan(before);
    await reveal(view, deck);
  }
  await deck.performAction('increment');
  await expect(deck).toHaveAttribute('aria-valuetext', /, 3 of 8$/);
  await deck.performAction('decrement');
  await expect(deck).toHaveAttribute('aria-valuetext', /, 2 of 8$/);
  await view.getByRole('button', { name: 'Next' }).click();
  await expect(deck).toHaveAttribute('aria-valuetext', /, 3 of 8$/);
});

test('a held record button records without clicking; the release sends, a press toggles', {
  id: 'GESTURES-HOLD-001', start: { page: 'gestures' }, timeout: 90_000,
}, async (t) => {
  const view = t.app.view;
  const record = view.testId('record');
  const at = center(await reveal(view, record));
  const finger = await view.touch(at, { press: true });
  await finger.hold(HOLD_MS);
  await expect(record).toHaveAttribute('aria-pressed', 'true');
  await finger.up();
  await expect(record).toHaveAttribute('data-state', 'recording=false outcome=Sent');
  await record.click();
  await expect(record).toHaveAttribute('aria-pressed', 'true');
  await record.click();
  await expect(record).toHaveAttribute('data-state', 'recording=false outcome=Sent');
});

test('a held record button slid up discards, and the page under it does not scroll', {
  id: 'GESTURES-HOLD-002', start: { page: 'gestures' }, timeout: 90_000,
}, async (t) => {
  if (desktop(await os(t))) t.skip('needs a touch screen');
  const view = t.app.view;
  const record = view.testId('record');
  const before = await reveal(view, record);
  const [x, y] = center(before);
  const finger = await view.touch([x, y], { press: true });
  await finger.hold(HOLD_MS);
  await finger.moveTo([x, y - 120], { durationMs: 300 });
  expect((await record.boundingBox()).y).toBe(before.y);
  await finger.up();
  await expect(record).toHaveAttribute('data-state', 'recording=false outcome=Discarded');
});

test('in the feed a swipe pages, a hold does not, a tap pauses and a double tap on the end half skips on', {
  id: 'GESTURES-FEED-001', start: { page: 'gestures' }, timeout: 90_000,
}, async (t) => {
  if (desktop(await os(t))) t.skip('needs a touch screen');
  const view = t.app.view;
  const first = view.testId('feed-0');
  const box = await reveal(view, view.testId('feed'));
  const [x, y] = center(box);
  const held = await view.touch([x, y], { press: true });
  await held.hold(HOLD_MS);
  await expect(first).toHaveAttribute('data-state', /fast=true/);
  await held.moveTo([x, y - box.height / 3], { durationMs: 300 });
  await held.up();
  await expect(first).toHaveAttribute('data-state', /fast=false/);
  expect((await first.boundingBox()).y).toBe(box.y);
  const tapAt = async (at: [number, number]) => { const f = await view.touch(at); await pause(50); await f.up(); };
  await tapAt([x, y]);
  await expect(first).toHaveAttribute('data-state', /paused=true at=30 /);
  const end: [number, number] = [box.x + box.width * 0.8, y];
  await tapAt(end);
  await pause(80);
  await tapAt(end);
  await expect(first).toHaveAttribute('data-state', /paused=true at=40 /);
  await view.swipe({ from: [x, y + box.height / 3], to: [x, y - box.height / 3], durationMs: 150 });
  await expect.poll(async () => (await view.testId('feed-1').boundingBox()).y).toBe(box.y);
});

test('the picture zooms by pinch and by the zoom action; the buttons bring it back whole', {
  id: 'GESTURES-ZOOM-001', start: { page: 'gestures' }, timeout: 90_000,
}, async (t) => {
  const view = t.app.view;
  const picture = view.testId('picture');
  await reveal(view, picture);
  await view.pinch(picture, { scale: 2, durationMs: 400 });
  await expect.poll(async () => Number(/zoom=([\d.]+)/.exec((await picture.getAttribute('data-state')) ?? '')?.[1])).toBeGreaterThan(1.5);
  await view.testId('picture-reset').click();
  await expect(picture).toHaveAttribute('data-state', 'zoom=1.00');
  await picture.performAction('zoomin');
  await expect.poll(async () => Number(/zoom=([\d.]+)/.exec((await picture.getAttribute('data-state')) ?? '')?.[1])).toBeGreaterThan(1);
  await view.testId('picture-reset').click();
  await expect(picture).toHaveAttribute('data-state', 'zoom=1.00');
});

test('Lightbox: a pinch zooms the picture in view, the pager does not page while zoomed, and a swipe down closes it whole', {
  id: 'GESTURES-LIGHTBOX-001', start: { page: 'lightbox' }, timeout: 90_000,
}, async (t) => {
  if (desktop(await os(t))) t.skip('needs a touch screen');
  const view = t.app.view;
  await view.testId('open-0').click();
  const stage = view.testId('viewer-stage');
  await expect(stage).toBeVisible();
  await view.pinch(stage, { scale: 2, durationMs: 400 });
  await expect(view.getByRole('button', { name: 'Zoom out' })).toBeVisible();
  const box = await stage.boundingBox();
  const [x, y] = center(box);
  await view.swipe({ from: [x - box.width / 4, y], to: [x + box.width / 3, y], durationMs: 150 });
  await expect(stage).toHaveAttribute('aria-label', 'The bay at sunrise');
  await view.getByRole('button', { name: 'Zoom out' }).click();
  await view.swipe({ from: [x, y - box.height / 4], to: [x, y + box.height / 4], durationMs: 150 });
  await expect(view.testId('viewer')).toBeHidden();
});
