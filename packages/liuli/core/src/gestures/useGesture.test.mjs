import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderPage } from '../testing/harness.mjs';
import { zone, zoomAbout } from './zone.ts';

const box = { width: 200, height: 200 };
const handlers = {
  onTap: "e => add(`tap ${e.x},${e.y}`)",
  onDoubleTap: "e => add(`double ${e.x},${e.y}`)",
  onHold: "e => add(`hold ${e.x},${e.y}`)",
  onHoldMove: "e => add(`holdmove ${e.totalX},${e.totalY}`)",
  onHoldEnd: "e => add(`holdend ${e.totalX},${e.totalY} ${e.canceled}`)",
  onPan: "e => add(`pan ${e.phase} ${e.panX},${e.panY} ${e.totalX},${e.totalY}${e.velocityX === undefined ? '' : ` v${e.velocityX},${e.velocityY}`}`)",
  onSwipe: "e => add(`swipe ${e.direction} ${e.inline} ${e.velocity} from ${e.fromX},${e.fromY}`)",
  onAdjust: 'e => add(`adjust ${e.direction}`)',
};

/** A page with one gesture surface, its callbacks named in `given`, writing what they hear to a log. */
async function surface(given, { axis, enabled, env } = {}) {
  const options = [
    ...(axis ? [`axis: '${axis}'`] : []),
    ...(enabled === undefined ? [] : [`enabled: ${enabled}`]),
    ...given.map(name => `${name}: ${handlers[name]}`),
  ].join(', ');
  const screen = await renderPage(`
import { useLocal } from '@lingxia/view';
import { useGesture } from '@liulidesign/core/gestures';
export function render() {
  const log = useLocal<string[]>([]);
  const add = (line: string) => log.set(lines => [...lines, line]);
  const g = useGesture({ ${options} });
  return (
    <page>
      <view {...g.props} data-testid="surface" className="size-50" />
      <text data-testid="log">{log.value.join('|') || '-'}</text>
      <text data-testid="holding">{g.holding ? 'holding' : 'idle'}</text>
    </page>
  );
}`, env ? { env } : {});
  const send = (phase, x, y, extra = {}) => screen.pointer(screen.getByTestId('surface'), { phase, x, y, ...box, ...extra });
  const log = () => { const text = screen.getByTestId('log').text ?? screen.getByTestId('log').children.map(c => c.text).join(''); return text === '-' ? [] : text.split('|'); };
  return { screen, send, log, holding: () => screen.getByTestId('holding').text };
}

const swipeAfter = async (axis, [dx, dy], [vx, vy] = [0, 0], env) => {
  const { send, log } = await surface(['onSwipe'], { axis, env });
  send('down', 100, 100);
  send('up', 100 + dx, 100 + dy, { velocityX: vx, velocityY: vy });
  return log();
};

test('props: pointerHold only with a hold callback, the axis as given, nothing when disabled', async () => {
  const plain = await surface(['onTap']);
  const node = plain.screen.getByTestId('surface');
  assert.equal(node.props.pointerHold, undefined);
  assert.equal(node.props.pointerAxis, undefined, '`both` is the default and travels as nothing');
  const held = await surface(['onHoldEnd'], { axis: 'none' });
  assert.equal(held.screen.getByTestId('surface').props.pointerHold, 1);
  assert.equal(held.screen.getByTestId('surface').props.pointerAxis, 'none');
  const off = await surface(['onTap', 'onHold'], { enabled: false });
  assert.equal(off.screen.getByTestId('surface').props.onPointer, undefined);
  assert.equal(off.screen.getByTestId('surface').props.pointerHold, undefined);
});

test('tap: at once without onDoubleTap, a second tap is another tap', async () => {
  const { send, log } = await surface(['onTap']);
  send('down', 10, 20);
  send('up', 10, 20, { taps: 1 });
  assert.deepEqual(log(), ['tap 10,20']);
  send('down', 10, 20);
  send('up', 10, 20, { taps: 2 });
  assert.deepEqual(log(), ['tap 10,20', 'tap 10,20']);
});

test('tap and double tap: a single tap waits out the double-tap window; a double tap is never a tap', async () => {
  const { screen, send, log } = await surface(['onTap', 'onDoubleTap']);
  send('down', 30, 40);
  send('up', 30, 40, { taps: 1 });
  screen.advance(299);
  assert.deepEqual(log(), []);
  screen.advance(1);
  assert.deepEqual(log(), ['tap 30,40']);
  send('down', 50, 60);
  send('up', 50, 60, { taps: 1 });
  send('down', 52, 61);
  send('up', 52, 61, { taps: 2 });
  screen.advance(1000);
  assert.deepEqual(log(), ['tap 30,40', 'double 52,61']);
});

test('double tap alone: a single tap waits for nothing and does nothing', async () => {
  const { screen, send, log } = await surface(['onDoubleTap']);
  send('down', 5, 5);
  send('up', 5, 5, { taps: 1 });
  screen.advance(1000);
  assert.deepEqual(log(), []);
});

test('hold: moves report from the hold point, the release is no tap or swipe, and holding follows', async () => {
  const { send, log, holding } = await surface(['onTap', 'onHold', 'onHoldMove', 'onHoldEnd', 'onSwipe', 'onPan'], { axis: 'y' });
  send('down', 100, 100);
  send('hold', 100, 100);
  assert.equal(holding(), 'holding');
  send('move', 100, 40);
  send('up', 100, 0, { velocityX: 0, velocityY: -2000 });
  assert.deepEqual(log(), ['hold 100,100', 'holdmove 0,-60', 'holdend 0,-100 false']);
  assert.equal(holding(), 'idle');
});

test('hold: a cancel ends it canceled; a cancel before the hold reports nothing', async () => {
  const { send, log, holding } = await surface(['onHold', 'onHoldEnd', 'onTap']);
  send('down', 10, 10);
  send('cancel', 10, 10);
  send('down', 10, 10);
  send('hold', 10, 10);
  send('cancel', 12, 10);
  assert.deepEqual(log(), ['hold 10,10', 'holdend 2,0 true']);
  assert.equal(holding(), 'idle');
});

test('pan: starts past 8 pt on a kept axis with the distance so far, then deltas, then the release speed', async () => {
  const { send, log } = await surface(['onPan', 'onTap'], { axis: 'x' });
  send('down', 100, 100);
  send('move', 108, 130);
  assert.deepEqual(log(), [], '8 pt across, and the other axis does not count');
  send('move', 109, 100);
  send('move', 120, 104);
  send('up', 130, 104, { velocityX: 250, velocityY: 0 });
  assert.deepEqual(log(), ['pan start 0,0 9,0', 'pan move 9,0 9,0', 'pan move 11,4 20,4', 'pan end 0,0 30,4 v250,0']);
});

test('pan: a cancel after it started is reported; with axis none moves never pan', async () => {
  const both = await surface(['onPan']);
  both.send('down', 0, 0);
  both.send('move', 5, 5);
  both.send('cancel', 5, 5);
  both.send('down', 0, 0);
  both.send('move', 0, 20);
  both.send('cancel', 0, 20);
  assert.deepEqual(both.log(), ['pan start 0,0 0,20', 'pan move 0,20 0,20', 'pan cancel 0,0 0,20']);
  const none = await surface(['onPan', 'onSwipe'], { axis: 'none' });
  none.send('down', 0, 0);
  none.send('move', 0, 200);
  none.send('up', 0, 200, { velocityY: 3000 });
  assert.deepEqual(none.log(), []);
});

test('swipe: 24 pt at 400 pt/s, or 96 pt at any speed not against it', async () => {
  assert.deepEqual(await swipeAfter('y', [0, 23], [0, 2000]), [], '23 pt is too short however fast');
  assert.deepEqual(await swipeAfter('y', [0, 24], [0, 400]), ['swipe down null 400 from 100,100']);
  assert.deepEqual(await swipeAfter('y', [0, 24], [0, 399]), [], '399 pt/s is a placed drag');
  assert.deepEqual(await swipeAfter('y', [0, -95], [0, 0]), []);
  assert.deepEqual(await swipeAfter('y', [0, -96], [0, 0]), ['swipe up null 0 from 100,100']);
  assert.deepEqual(await swipeAfter('y', [0, -120], [0, 50]), [], 'moving back at release');
  assert.deepEqual(await swipeAfter('y', [0, 40], [0, -900]), [], 'speed against the displacement');
  assert.deepEqual(await swipeAfter('y', [200, 0], [3000, 0]), [], 'a kept y axis hears no horizontal swipe');
});

test('swipe: with both axes the main one is at least twice the other', async () => {
  assert.deepEqual(await swipeAfter('both', [31, 16], [800, 0]), [], 'a diagonal');
  assert.deepEqual(await swipeAfter('both', [32, 16], [800, 0]), ['swipe right end 800 from 100,100']);
  assert.deepEqual(await swipeAfter('both', [-10, -50], [0, -600]), ['swipe up null 600 from 100,100']);
});

test('swipe: inline follows the reading direction; a pan release can swipe too', async () => {
  assert.deepEqual(await swipeAfter('x', [-60, 0], [-700, 0]), ['swipe left start 700 from 100,100']);
  assert.deepEqual(await swipeAfter('x', [-60, 0], [-700, 0], { direction: 'rtl' }), ['swipe left end 700 from 100,100']);
  assert.deepEqual(await swipeAfter('x', [60, 0], [700, 0], { direction: 'rtl' }), ['swipe right start 700 from 100,100']);
  const { send, log } = await surface(['onPan', 'onSwipe'], { axis: 'x' });
  send('down', 0, 0);
  send('move', 40, 0);
  send('up', 50, 0, { velocityX: 900 });
  assert.deepEqual(log().slice(-2), ['pan end 0,0 50,0 v900,0', 'swipe right end 900 from 0,0']);
});

test('adjust: increments and decrements from keys and screen readers', async () => {
  const { screen, log } = await surface(['onAdjust']);
  screen.adjust(screen.getByTestId('surface'), 'increment');
  screen.adjust(screen.getByTestId('surface'), 'decrement');
  assert.deepEqual(log(), ['adjust increment', 'adjust decrement']);
});

test('zone: columns from the reading side, clamped at the edges', () => {
  const at = (x, y) => ({ x, y, width: 300, height: 200 });
  assert.deepEqual(zone(at(10, 10), { columns: 2 }), { column: 0, row: 0 });
  assert.deepEqual(zone(at(10, 10), { columns: 2, direction: 'rtl' }), { column: 1, row: 0 });
  assert.deepEqual(zone(at(150, 199), { columns: 3, rows: 2 }), { column: 1, row: 1 });
  assert.deepEqual(zone(at(-20, 500), { columns: 3, rows: 2 }), { column: 0, row: 1 });
  assert.deepEqual(zone(at(300, 0), { columns: 3, direction: 'rtl' }), { column: 0, row: 0 });
});

test('zoomAbout: the point at the fraction stays, and the range stays inside the whole', () => {
  const start = zoomAbout(0.25, 0.2, 2, 4);
  // The content under a quarter of the view, before and after.
  assert.equal(start + 0.25 / 4, 0.2 + 0.25 / 2);
  assert.equal(zoomAbout(0, 0, 1, 2), 0);
  assert.equal(zoomAbout(1, 0.5, 2, 2), 0.5);
  assert.equal(zoomAbout(0.5, 0.5, 2, 1), 0, 'back to whole');
});

test('trackpad: a sideways swipe is one swipe, judged when the fingers lift; a short one or the glide is none', async () => {
  const { screen, log } = await surface(['onSwipe'], { axis: 'x' });
  const wheel = (phase, deltaX, timeStamp, momentum = false) =>
    screen.wheel(screen.getByTestId('surface'), { phase, x: 100, y: 100, ...box, deltaX, timeStamp, momentum });
  // Fingers move the content left 60 points and lift at 120 ms, 500 points a second: a swipe pushing it left.
  wheel('start', 20, 0); wheel('move', 20, 50); wheel('move', 20, 100);
  wheel('move', 30, 120, true); wheel('move', 30, 140, true); wheel('end', 0, 300, true);
  assert.deepEqual(log(), ['swipe left start 500 from 100,100']);
  // A nudge of 10 points ending without a glide is no swipe.
  wheel('start', 5, 1000); wheel('move', 5, 1050); wheel('end', 0, 1200);
  assert.equal(log().length, 1);
  // Nothing without onSwipe, nor on axis none.
  const plain = await surface(['onTap']);
  assert.equal(plain.screen.getByTestId('surface').props.onWheel, undefined);
});
