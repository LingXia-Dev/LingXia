import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderPage } from '../testing/harness.mjs';

const box = { width: 200, height: 100 };

/** A stage with a picture under `usePanZoom(options)`, its state as text, zoom buttons and a key to change. */
async function stage(options = '') {
  const screen = await renderPage(`
import { useLocal } from '@lingxia/view';
import { usePanZoom } from '@liulidesign/core/gestures';
export function render() {
  const key = useLocal(0);
  const log = useLocal<string[]>([]);
  const add = (line: string) => log.set(lines => [...lines, line]);
  const z = usePanZoom({ resetKey: key.value, onSettle: s => add(\`settle \${s.scale.toFixed(2)}\`), ${options} });
  const state = \`\${z.scale.toFixed(3)} \${z.x.toFixed(1)} \${z.y.toFixed(1)} \${z.zoomed ? 'zoomed' : 'whole'} \${z.settling ? 'settling' : 'still'}\`;
  return (
    <page>
      <view {...z.props} aria-label="Photo" data-testid="stage" className="w-50 h-25 overflow-hidden">
        <image src="a.png" alt="" style={{ scale: z.scale, translate: [z.x, z.y] }} className="size-full" />
      </view>
      <text data-testid="state">{state}</text>
      <text data-testid="log">{log.value.join('|') || '-'}</text>
      <button data-testid="in" onClick={() => z.zoomBy(2)}>In</button>
      <button data-testid="reset" onClick={() => z.reset()}>Whole</button>
      <button data-testid="key" onClick={() => key.set(key.value + 1)}>Next</button>
    </page>
  );
}`);
  const node = () => screen.getByTestId('stage');
  const read = () => {
    const [scale, x, y, zoomed, settling] = screen.getByTestId('state').text.split(' ');
    return { scale: Number(scale), x: Number(x), y: Number(y), zoomed, settling };
  };
  return {
    screen, node, read,
    log: () => screen.getByTestId('log').text.split('|').filter(line => line !== '-'),
    pinch: (phase, x, y, scale = 1, extra = {}) => screen.pinch(node(), { phase, x, y, scale, ...box, ...extra }),
    pointer: (phase, x, y, extra = {}) => screen.pointer(node(), { phase, x, y, ...box, ...extra }),
  };
}

// Where a content point (box coordinates at scale 1) lands on screen: transformed about the box centre.
const onScreen = ({ scale, x, y }, [px, py]) => [box.width / 2 + x + scale * (px - box.width / 2), box.height / 2 + y + scale * (py - box.height / 2)];

test('pinch: the content under the fingers stays under them, and their movement pans it', async () => {
  const z = await stage();
  z.pinch('start', 150, 50);
  z.pinch('move', 150, 50, 2);
  assert.deepEqual(z.read(), { scale: 2, x: -50, y: 0, zoomed: 'zoomed', settling: 'still' });
  assert.deepEqual(onScreen(z.read(), [150, 50]), [150, 50]);
  // The fingers spread again and move 10 pt left: the content they hold goes with them.
  const before = z.read();
  const held = [(150 - box.width / 2 - before.x) / before.scale + box.width / 2, 50];
  z.pinch('move', 140, 50, 1.5, { panX: -10 });
  assert.deepEqual(onScreen(z.read(), held).map(Math.round), [140, 50]);
});

test('pinch: past the limits it follows a fraction and springs back on release, inside the edges', async () => {
  const z = await stage();
  z.pinch('start', 100, 50);
  z.pinch('move', 100, 50, 8);
  assert.equal(z.read().scale, Number((4 * 2 ** 0.35).toFixed(3)), 'past 4, a third of the ratio');
  z.pinch('end', 100, 50);
  assert.deepEqual(z.read(), { scale: 4, x: 0, y: 0, zoomed: 'zoomed', settling: 'settling' });
  assert.deepEqual(z.log(), ['settle 4.00']);
  z.pinch('start', 100, 50);
  z.pinch('move', 100, 50, 1 / 8);
  assert.equal(z.read().settling, 'still', 'a new gesture moves it directly');
  assert.ok(z.read().scale < 1);
  z.pinch('end', 100, 50);
  assert.deepEqual(z.read(), { scale: 1, x: 0, y: 0, zoomed: 'whole', settling: 'settling' });
});

test('pinch end: a corner zoom is pulled back so no edge shows', async () => {
  const z = await stage();
  z.pinch('start', 0, 0);
  z.pinch('move', 0, 0, 2);
  z.pinch('move', 60, 40, 1, { panX: 60, panY: 40 });
  z.pinch('end', 60, 40);
  // At 2x the picture reaches half its size past each edge: 100 by 50.
  assert.deepEqual(z.read(), { scale: 2, x: 100, y: 50, zoomed: 'zoomed', settling: 'settling' });
});

test('double tap: to 2x at the point, then back to whole', async () => {
  const z = await stage();
  z.pointer('down', 150, 50);
  z.pointer('up', 150, 50, { taps: 1 });
  z.pointer('down', 150, 50);
  z.pointer('up', 150, 50, { taps: 2 });
  assert.deepEqual(z.read(), { scale: 2, x: -50, y: 0, zoomed: 'zoomed', settling: 'settling' });
  z.pointer('down', 20, 20);
  z.pointer('up', 20, 20, { taps: 1 });
  z.pointer('down', 20, 20);
  z.pointer('up', 20, 20, { taps: 2 });
  assert.deepEqual(z.read(), { scale: 1, x: 0, y: 0, zoomed: 'whole', settling: 'settling' });
});

test('whole: taps only, no axis kept, the wheel left to the page; zoomed: both axes and the wheel', async () => {
  const z = await stage();
  assert.equal(z.node().props.pointerAxis, 'none');
  assert.equal(z.node().props.onWheel, undefined);
  z.screen.press(z.screen.getByTestId('in'));
  assert.equal(z.node().props.pointerAxis, undefined, 'both, the default');
  assert.ok(z.node().props.onWheel);
});

test('pan: one finger moves it while zoomed, rubber-bands past the edge, and glides then clamps on release', async () => {
  const z = await stage();
  z.screen.press(z.screen.getByTestId('in'));
  z.pointer('down', 100, 50);
  z.pointer('move', 130, 60);
  assert.deepEqual([z.read().x, z.read().y], [30, 10]);
  z.pointer('move', 300, 60);
  // 100 is the edge at 2x; the 100 past it follows at 0.35.
  assert.equal(z.read().x, 135);
  z.pointer('up', 300, 60, { velocityX: 0, velocityY: 0 });
  assert.deepEqual([z.read().x, z.read().y, z.read().settling], [100, 10, 'settling']);
  z.pointer('down', 100, 50);
  z.pointer('move', 80, 50);
  z.pointer('up', 70, 50, { velocityX: -400, velocityY: 0 });
  // 80 after the drag, then 0.15 s of -400 pt/s.
  assert.equal(z.read().x, 20);
});

test('wheel: a scroll down moves the picture up, never past the edge', async () => {
  const z = await stage();
  z.screen.press(z.screen.getByTestId('in'));
  z.screen.wheel(z.node(), { phase: 'start', x: 100, y: 50, ...box, deltaY: 0 });
  z.screen.wheel(z.node(), { phase: 'move', x: 100, y: 50, ...box, deltaY: 20, deltaX: -10 });
  assert.deepEqual([z.read().x, z.read().y], [10, -20]);
  z.screen.wheel(z.node(), { phase: 'move', x: 100, y: 50, ...box, deltaY: 500 });
  assert.equal(z.read().y, -50);
});

test('buttons: zoomBy keeps the picture inside its edges and reset returns to whole', async () => {
  const z = await stage();
  z.screen.press(z.screen.getByTestId('in'));
  z.screen.press(z.screen.getByTestId('in'));
  assert.deepEqual(z.read(), { scale: 4, x: 0, y: 0, zoomed: 'zoomed', settling: 'settling' });
  z.screen.press(z.screen.getByTestId('in'));
  assert.equal(z.read().scale, 4, 'no further than max');
  z.screen.press(z.screen.getByTestId('reset'));
  assert.deepEqual(z.read(), { scale: 1, x: 0, y: 0, zoomed: 'whole', settling: 'settling' });
  assert.deepEqual(z.log(), ['settle 2.00', 'settle 4.00', 'settle 4.00', 'settle 1.00']);
});

test('resetKey: a new key shows it whole', async () => {
  const z = await stage();
  z.pinch('start', 150, 50);
  z.pinch('move', 150, 50, 3);
  z.screen.press(z.screen.getByTestId('key'));
  assert.deepEqual(z.read(), { scale: 1, x: 0, y: 0, zoomed: 'whole', settling: 'still' });
  assert.equal(z.node().props.pointerAxis, 'none');
});

test('onSwipe and onTap: whole, the vertical axis is kept for a swipe and a tap waits for a double tap', async () => {
  const z = await stage("onSwipe: e => add(`swipe ${e.direction}`), onTap: () => add('tap')");
  assert.equal(z.node().props.pointerAxis, 'y');
  z.pointer('down', 100, 20);
  z.pointer('up', 100, 80, { velocityY: 900 });
  z.pointer('down', 100, 20);
  z.pointer('up', 100, 20, { taps: 1 });
  z.screen.advance(300);
  assert.deepEqual(z.log(), ['swipe down', 'tap']);
  z.screen.press(z.screen.getByTestId('in'));
  z.pointer('down', 100, 20);
  z.pointer('up', 100, 80, { velocityY: 900 });
  assert.deepEqual(z.log().slice(-1), ['settle 2.00'], 'zoomed, the same drag pans instead');
});
