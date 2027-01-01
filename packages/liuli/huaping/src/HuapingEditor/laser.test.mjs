// The laser: what it shows, for how long, and that the drawing knows nothing of it.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { drawn } from '../testing/harness.mjs';
import { at, broad, drag, keysOf, middleOf, open, seeded, surface, tap, wide } from '../testing/board.mjs';

const isThere = (screen, testId) => screen.queryAll(node => node.testId === testId).length > 0;
const isOn = (screen, tool) => screen.getByTestId(`board-tool-${tool}`).props.background === 'accent-soft';
const picked = source => [...source.getState().selectedIds];
const send = (screen, phase, [x, y], more = {}) => screen.pointer(surface(screen), { phase, x, y, pointerType: 'mouse', ...at, ...more });
const pinch = (screen, phase, more = {}) => screen.pinch(surface(screen), { phase, x: 300, y: 300, source: 'touch', ...at, ...more });

/** How many numbers follow each of the calls a laser makes. */
const ARGS = { 5: 1, 6: 1, 7: 1, 8: 1, 11: 0, 12: 2, 13: 2, 14: 4, 16: 6, 20: 1, 21: 0 };
/** The dots, widths and starts of what a frame painted, in its order. */
function read([, , ops, styles]) {
  const list = Object.values(ops);
  const seen = { dots: [], widths: [], starts: [], colors: [...styles] };
  for (let i = 0, width = 0; i < list.length; ) {
    const [call, ...args] = list.slice(i, i + 1 + (ARGS[list[i]] ?? assert.fail(`call ${list[i]}`)));
    if (call === 7) [width] = args;
    if (call === 12) seen.starts.push(args);
    if (call === 16) seen.dots.push(args.slice(0, 3));
    if (call === 21) seen.widths.push(width);
    i += 1 + args.length;
  }
  return seen;
}

/** A board with the laser in hand; `after` lets time pass, with its frames, and gives what the last one painted. */
async function pointing(env = wide, actions, props) {
  const source = await seeded();
  const screen = await open(source, env, actions, props);
  // Of those over the drawing, the one that comes after the selection's.
  const lit = () => screen.queryAll(node => node.tag === 'canvas' && node.props.pointerEvents === 'none')[1]?.props.canvasDrawing;
  let time = 0;
  let painted = null;
  const after = ms => {
    for (let left = ms; left >= 0; left -= 50) {
      const id = lit();
      if (id !== undefined) {
        drawn(screen);
        // Two frames are never at one time.
        time += 0.1;
        screen.host.__lingxiaCanvasFrame(time, [id]);
        const frame = screen.host.__lingxiaTakeCanvas().find(([each]) => each === id);
        // What is as it was is not painted again.
        if (frame) painted = read(frame);
      } else painted = null;
      if (left < 50) break;
      time += 50;
      screen.advance(50);
    }
    return painted;
  };
  return { source, screen, after, lit };
}

test('the laser leaves a trail that thins toward its old end and is gone in a second; where the pointer is held stays lit', async () => {
  const { source, screen, after, lit } = await pointing();
  keysOf(screen).letter('k');
  assert.ok(isOn(screen, 'laser') && lit() === undefined, 'nothing is painted before it points');
  send(screen, 'down', [300, 300]);
  for (const x of [340, 380, 420]) {
    after(100);
    send(screen, 'move', [x, 300]);
  }
  const { widths, colors } = after(0);
  assert.equal(widths.length, 4);
  for (let i = 1; i < 4; i++) assert.ok(widths[i] > widths[i - 1], String(widths));
  assert.deepEqual(colors, ['danger']);
  const later = after(500).widths;
  assert.ok(later.slice(0, 3).every((width, i) => width < widths[i]) && later[3] === widths[3]);
  for (const wait of [1100, 1500]) {
    const { dots, widths: rest } = after(wait);
    assert.deepEqual([dots.map(([x]) => Math.round(x)), rest.length], [[420], 0]);
  }
  send(screen, 'move', [500, 300]);
  assert.ok(after(0).widths.length > 0, 'and goes on from there');
  send(screen, 'up', [500, 300], { taps: 0 });
  assert.ok(after(300).widths.length > 0, 'it fades from when it was let go');
  after(1100);
  assert.equal(lit(), undefined);
  source.close();
});

test('a press alone is a dot that fades, and several may be fading at once', async () => {
  const { source, screen, after } = await pointing();
  keysOf(screen).letter('k');
  tap(screen, [300, 300]);
  const [[x, y, first]] = after(0).dots;
  assert.deepEqual([Math.round(x), Math.round(y)], [300, 300]);
  after(400);
  tap(screen, [500, 200]);
  const both = after(0).dots;
  assert.deepEqual(both.map(([left, top]) => [Math.round(left), Math.round(top)]), [[300, 300], [500, 200]]);
  assert.ok(both[0][2] < first && Math.abs(both[1][2] - first) < 0.01);
  after(700);
  assert.deepEqual(after(0).dots.filter(([, , width]) => width > 0).length, 1);
  source.close();
});

test('pointing changes nothing: no step, no draft, the same selection, and the tool stays until Escape', async () => {
  const { source, screen } = await pointing(broad);
  tap(screen, middleOf(screen, 'login'));
  await screen.settle();
  const before = source.getState();
  const heard = [];
  const stop = source.subscribe?.(() => heard.push(source.getState().revision));
  keysOf(screen).letter('k');
  drag(screen, middleOf(screen, 'session'), [600, 500]);
  tap(screen, middleOf(screen, 'login'), 2);
  await screen.settle();
  const now = source.getState();
  assert.equal(now.drawing, before.drawing);
  assert.deepEqual([now.revision, now.canUndo, now.saveStatus, picked(source)], [before.revision, false, before.saveStatus, ['login']]);
  assert.ok(heard.every(revision => revision === before.revision));
  assert.ok(isOn(screen, 'laser') && !isThere(screen, 'board-text'), 'a double press opens no words');
  assert.ok(!isThere(screen, 'board-style-panel') && !isThere(screen, 'board-selection'), 'what is for the selection is out of the way');
  send(screen, 'down', [300, 300]);
  send(screen, 'move', [340, 300]);
  keysOf(screen).press('Escape');
  await screen.settle();
  assert.ok(isOn(screen, 'select'), 'also in the middle of a stroke');
  send(screen, 'move', [400, 300]);
  send(screen, 'up', [400, 300], { taps: 0 });
  await screen.settle();
  assert.deepEqual(picked(source), ['login']);
  assert.ok(isThere(screen, 'board-style-panel') && isThere(screen, 'board-selection'));
  stop?.();
  source.close();
});

test('with the laser in hand a key that slips changes nothing, and undo and the tools still work', async () => {
  const { source, screen } = await pointing(broad);
  tap(screen, middleOf(screen, 'login'));
  await screen.settle();
  const keys = keysOf(screen);
  keys.press('ArrowRight');
  await screen.settle();
  const drawn = () => JSON.stringify(source.getState().drawing.elements);
  const before = drawn();
  keys.letter('k');
  for (const key of ['Backspace', 'Delete', 'ArrowLeft', 'Shift+ArrowDown', 'Tab', 'Enter', 'Shift+Enter']) keys.press(key);
  for (const letter of ['i', 'I', 's', 'g', 'H', 'V', '[', ']']) keys.letter(letter);
  keys.cut();
  keys.paste({ text: 'hello there' });
  keys.selectAll();
  for (const chord of ['Mod+D', 'Mod+Shift+L', 'Mod+Shift+.', 'Mod+Shift+V', 'Mod+Enter', 'Mod+K']) screen.command(chord);
  await screen.settle();
  assert.equal(drawn(), before);
  assert.deepEqual([...source.getState().selectedIds], ['login']);
  assert.ok(!isThere(screen, 'board-link'));
  const [x, y] = middleOf(screen, 'login');
  keys.press('ArrowRight');
  await screen.settle();
  assert.ok(middleOf(screen, 'login')[0] < x && middleOf(screen, 'login')[1] === y, 'the arrow keys move the paper');
  assert.equal(drawn(), before);
  assert.ok(isOn(screen, 'laser') && !isThere(screen, 'board-text'));
  tap(screen, middleOf(screen, 'session'));
  await screen.settle();
  assert.equal(drawn(), before, 'and the press after takes no color');
  keys.undo();
  await screen.settle();
  assert.notEqual(drawn(), before);
  keys.letter('r');
  assert.ok(isOn(screen, 'rectangle'));
  source.close();
});

test('a board that only shows has the laser beside the zoom', async () => {
  const { source, screen, after } = await pointing(broad, {}, 'readOnly');
  const button = () => screen.getByTestId('board-zoom-laser');
  const where = middleOf(screen, 'login');
  screen.press(button());
  await screen.settle();
  assert.ok(button().props.ariaPressed);
  drag(screen, [300, 300], [420, 360]);
  assert.ok(after(0).widths.length > 0);
  assert.deepEqual(middleOf(screen, 'login'), where);
  screen.press(button());
  await screen.settle();
  drag(screen, [300, 300], [420, 360]);
  await screen.settle();
  assert.notDeepEqual(middleOf(screen, 'login'), where, 'put away, a drag moves the paper again');
  source.close();
  const without = await pointing(broad, {}, 'readOnly tools={["select", "pen"]}');
  assert.ok(!isThere(without.screen, 'board-zoom-laser'));
  without.source.close();
});

test('on a tablet a finger points too, also once a pen has drawn', async () => {
  const { source, screen, after } = await pointing({ ...wide, pointer: 'coarse' });
  screen.press(screen.getByTestId('board-tool-pen'));
  await screen.settle();
  drag(screen, [300, 500], [400, 550], { pointerType: 'pen', pressure: 0.5, timeStamp: 1_000 });
  await screen.settle();
  screen.press(screen.getByTestId('board-tool-more'));
  screen.press(screen.getByTestId('board-tool-laser'));
  await screen.settle();
  const where = middleOf(screen, 'login');
  drag(screen, [300, 300], [420, 360], { pointerType: 'touch', timeStamp: 60_000 });
  assert.ok(after(0)?.widths.length > 0);
  assert.deepEqual(middleOf(screen, 'login'), where);
  source.close();
});

test('while the paper is moved and zoomed a trail stays on its place in the drawing', async () => {
  const { source, screen, after } = await pointing();
  keysOf(screen).letter('k');
  tap(screen, middleOf(screen, 'session'));
  const onIt = () => {
    const [[x, y]] = after(0).dots;
    const [left, top] = middleOf(screen, 'session');
    assert.ok(Math.hypot(x - left, y - top) < 1, `${x}, ${y} is not ${left}, ${top}`);
  };
  onIt();
  const [x] = middleOf(screen, 'session');
  screen.wheel(surface(screen), { x: 400, y: 300, ...at, deltaX: 60, deltaY: 40 });
  assert.ok(Math.abs(middleOf(screen, 'session')[0] - x) > 20);
  onIt();
  const width = after(0).dots[0][2];
  pinch(screen, 'start');
  pinch(screen, 'move', { scale: 0.5 });
  pinch(screen, 'end', { scale: 0.5 });
  await screen.settle();
  onIt();
  assert.ok(Math.abs(after(0).dots[0][2] - width) < 0.05, 'as wide as before');
  source.close();
});

test('the first finger of a pinch leaves no dot, and what the system takes away was a stroke only when it came some way', async () => {
  const { source, screen, after } = await pointing();
  const finger = { pointerType: 'touch' };
  keysOf(screen).letter('k');
  send(screen, 'down', [300, 300], finger);
  pinch(screen, 'start');
  pinch(screen, 'end');
  assert.equal(after(0)?.dots.length ?? 0, 0);
  screen.advance(1000);
  send(screen, 'down', [300, 300], finger);
  send(screen, 'cancel', [300, 300], finger);
  assert.equal(after(0)?.dots.length ?? 0, 0);
  send(screen, 'down', [300, 300], finger);
  for (const x of [340, 380, 420]) send(screen, 'move', [x, 300], finger);
  send(screen, 'cancel', [300, 300], finger);
  assert.equal(after(0).widths.length, 4);
  assert.deepEqual(source.getState().canUndo, false);
  source.close();
});

test('the laser is last among the tools without a digit, behind More for fingers, and left out like any other', async () => {
  const source = await seeded();
  const phone = { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 700 } };
  const tablet = { sizeClass: 'regular', pointer: 'coarse', viewport: { width: 820, height: 1106 } };
  for (const env of [phone, tablet]) {
    const screen = await open(source, env);
    assert.ok(!isThere(screen, 'board-tool-laser') && isThere(screen, 'board-tool-more'));
    screen.press(screen.getByTestId('board-tool-more'));
    screen.press(screen.getByTestId('board-tool-laser'));
    await screen.settle();
    drag(screen, [200, 300], [260, 360], { pointerType: 'touch', ...env.viewport });
    await screen.settle();
    assert.match(JSON.stringify(screen.getByTestId('board-tool-more').props), /Laser pointer/);
    assert.equal(source.getState().canUndo, false);
  }
  const some = await open(source, broad, {}, "tools={['select', 'rectangle']}");
  keysOf(some).letter('k');
  assert.ok(!isThere(some, 'board-tool-laser') && isOn(some, 'select'));
  const all = await open(source, broad);
  const order = all.queryAll(({ testId }) => /^board-tool-[a-z]+$/.test(testId ?? '')).map(({ testId }) => testId.slice(11));
  assert.equal(order.indexOf('laser'), order.indexOf('hand') + 1);
  keysOf(all).letter('0');
  assert.ok(!isOn(all, 'laser'));
  source.close();
});
